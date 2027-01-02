//! What a mod keeps, what a step takes back, and what a package is.

use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
    sync::{Arc, Mutex, MutexGuard},
    time::{Duration, Instant},
};

use bevy::{
    asset::{AssetPlugin, RecursiveDependencyLoadState, UntypedAssetId},
    ecs::system::RunSystemOnce,
    state::app::StatesPlugin,
};
use nova_assets::{
    mod_cache::{self, prelude::read_mod_file},
    mod_refs::prelude::prototype_refs,
    prelude::*,
};
use nova_gameplay::prelude::{AssetRef, GameStates};
use nova_modding::prelude::{
    parse_content, BundleAsset, ContentDeclarationType, InstalledCatalog, NovaModdingPlugin,
};
use nova_scenario::prelude::{EventConfig, GameScenarios, GameShipDesigns, ScenarioObjectKind};

use super::{
    package::{
        adopt_package, bumped, import_over, import_package, manifest_findings, other_files,
        package_files, package_name, play_faults, shown_size, unzip_bytes, zip_bytes,
        VersionBumpType,
    },
    store::{
        file_bytes, local_ids, manifest_of, project_of, read_project, renamed_copy, write_copy,
        write_project,
    },
    verbs::{
        add_dependency, add_scenario, delete_scenario, duplicate_scenario, lower_open_document,
        name_project, open_asset, open_project_document, remove_dependency, rename_scenario,
        save_project,
    },
    SCENARIO_KIND, *,
};
use crate::{
    bundle::FileWindowRequest,
    config::EditorViewType,
    event::{place_new, BlockItemType, BlockSlotType, EventNode, FilterChoice, FilterNode},
    history::{
        commit_edit_now,
        tests::{depth, first_with, history_app, redo, undo},
        EditHistory,
    },
    node::{teardown_document, EditContext, NodeId, ScenarioNode, ShipNode},
    problems::ProblemSeverityType,
    project::ids::{design_id, is_nova_kind, owned_node},
    ui::hub::HubForm,
};

static ENV_LOCK: Mutex<()> = Mutex::new(());

thread_local! {
    /// Whether this test holds [`disk`]. A founded mod writes the store at once,
    /// and with no [`disk`] that store is the developer's real profile.
    static HOLDS_DISK: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Everything a save writes, in a fresh directory. The cache root, the data dir
/// and the config dir are process-wide, so disk tests take this one lock, and
/// none of them can reach a developer's own mods or settings.
pub(crate) struct DiskGuard {
    _lock: MutexGuard<'static, ()>,
    _root: tempfile::TempDir,
}

impl Drop for DiskGuard {
    fn drop(&mut self) {
        HOLDS_DISK.set(false);
    }
}

pub(crate) fn disk() -> DiskGuard {
    let lock = ENV_LOCK.lock().unwrap_or_else(|poison| poison.into_inner());
    HOLDS_DISK.set(true);
    let root = tempfile::tempdir().expect("a temp root");
    std::env::set_var("NOVA_MODDING_CACHE_ROOT", root.path());
    std::env::set_var("XDG_DATA_HOME", root.path().join("data"));
    std::env::set_var("XDG_CONFIG_HOME", root.path().join("config"));
    DiskGuard {
        _lock: lock,
        _root: root,
    }
}

/// The history rig, with what the file verbs write.
pub(crate) fn project_app() -> App {
    let mut app = history_app();
    app.init_resource::<FileWindowRequest>();
    app
}

/// Close whatever is open and stand `project` up in the document.
pub(crate) fn open(app: &mut App, project: ModProject) {
    assert!(
        project.id.is_none() || project.seed.is_none() || HOLDS_DISK.get(),
        "founding a mod writes the store: take disk() first"
    );
    let world = app.world_mut();
    world
        .run_system_once(teardown_document)
        .expect("it tears down");
    world.insert_resource(project);
    open_project_document(world);
    app.update();
}

/// A new mod on disk, founded on the stock range.
pub(crate) fn new_mod(app: &mut App, id: &str) {
    let project = ModProject::new(
        Some(id.to_string()),
        "Red Run",
        "tester",
        ScenarioTemplate::Range,
    );
    open(app, project);
}

pub(crate) fn data(app: &App) -> Arc<ProjectData> {
    Arc::clone(&app.world().resource::<ModProject>().data)
}

fn open_id(app: &App) -> String {
    data(app).open.clone().expect("a scenario is open").id
}

/// The whole mod, as the text a save writes, by file.
pub(crate) fn written(data: &ProjectData) -> BTreeMap<String, String> {
    data.files
        .iter()
        .map(|file| {
            let bytes = store::file_bytes(data, file).expect("the file writes");
            (
                file.path.clone(),
                String::from_utf8(bytes).expect("a content file is text"),
            )
        })
        .collect()
}

/// Rename the open scenario's root and commit it, as an inspector row does.
fn edit_name(app: &mut App, name: &str) {
    let root = app
        .world()
        .resource::<EditContext>()
        .scenario()
        .expect("a document stands");
    app.world_mut()
        .get_mut::<ScenarioNode>(root)
        .expect("the root is a scenario")
        .name = name.to_string();
    commit_edit_now(app.world_mut(), "Edit Name");
    app.update();
}

fn document_name(app: &App) -> String {
    let root = app
        .world()
        .resource::<EditContext>()
        .scenario()
        .expect("a document stands");
    app.world()
        .get::<ScenarioNode>(root)
        .expect("the root is a scenario")
        .name
        .clone()
}

/// Every `AssetDraft` kind but a scenario, read from the shipped content, one each.
pub(crate) fn one_of_every_other_kind() -> Vec<AssetDraft> {
    fn walk(dir: &Path, found: &mut BTreeMap<&'static str, AssetDraft>) {
        for entry in std::fs::read_dir(dir).expect("the base content is here") {
            let path = entry.expect("an entry").path();
            if path.is_dir() {
                walk(&path, found);
            } else if nova_mod_format::is_presentation_path(&path.to_string_lossy()) {
                let bytes = std::fs::read(&path).expect("a content file reads");
                for item in parse_content(&bytes).expect("a shipped file parses") {
                    let item = AssetDraft::from(item);
                    // A presentation rides with its `.nova` declaration.
                    if KINDS.iter().any(|row| row.kind == item.kind()) {
                        found.entry(item.kind()).or_insert(item);
                    }
                }
            } else if is_nova_file(&path.to_string_lossy()) {
                let text = std::fs::read_to_string(&path).expect("a .nova file reads");
                let parsed = nova_lang::prelude::parse_nova(&text).expect("a shipped file parses");
                let paired = path.with_extension("content.nova");
                let presentations = std::fs::read(&paired)
                    .map(|bytes| parse_content(&bytes).expect("a shipped file parses"))
                    .unwrap_or_default();
                let mut lifted = nova_assets::lift_nova_file(&parsed);
                nova_assets::lift_nova_sections(&mut lifted, |id| {
                    presentations.iter().find_map(|item| match item {
                        ContentDeclarationType::SectionPresentation(presentation)
                            if presentation.id == id =>
                        {
                            Some(&**presentation)
                        }
                        _ => None,
                    })
                });
                nova_assets::lift_nova_ships(&mut lifted, |id| {
                    presentations.iter().find_map(|item| match item {
                        ContentDeclarationType::ShipPresentation(presentation)
                            if presentation.id == id =>
                        {
                            Some(&**presentation)
                        }
                        _ => None,
                    })
                });
                for item in lifted.content {
                    found.entry(item.kind()).or_insert(item);
                }
            }
        }
    }
    let mut found = BTreeMap::new();
    walk(Path::new("../../assets/base"), &mut found);
    assert_eq!(
        found.len(),
        KINDS
            .iter()
            .filter(|row| !matches!(row.kind, "hull repair" | "consumable"))
            .count(),
        "the shipped content holds every lifted kind the table names"
    );
    found.remove("scenario");
    found.into_values().collect()
}

/// `items` as the files a save writes, a `.nova` file for each `.nova` kind
/// and its paired presentation file for the rest and the presentations, then what a
/// load reads back from those bytes. The text is both files, `.nova` first.
pub(crate) fn saved_and_read(items: &[AssetDraft]) -> (String, Vec<AssetDraft>) {
    let (nova, presentation): (Vec<_>, Vec<_>) = items
        .iter()
        .cloned()
        .map(Arc::new)
        .partition(|item| is_nova_kind(item.kind()));
    let data = ProjectData {
        meta: ModMeta::default(),
        resources: vec![],
        new_game_scenario: None,
        training_scenario: None,
        rock_designs: None,
        files: vec![
            ContentFile {
                path: "kept.nova".to_string(),
                items: nova,
                kept: Arc::default(),
            },
            ContentFile {
                path: "kept.content.nova".to_string(),
                items: presentation,
                kept: Arc::default(),
            },
        ],
        open: None,
    };
    let bytes: HashMap<String, Vec<u8>> = data
        .files
        .iter()
        .map(|file| {
            let written = file_bytes(&data, file).unwrap_or_else(|fault| panic!("{fault}"));
            (file.path.clone(), written)
        })
        .collect();
    let text = ["kept.nova", "kept.content.nova"]
        .map(|path| String::from_utf8(bytes[path].clone()).expect("a content file is text"))
        .concat();
    let read = project_of(manifest_of(&data), |path| bytes.get(path).cloned())
        .unwrap_or_else(|fault| panic!("{fault}\n{text}"));
    let items = read
        .files
        .iter()
        .flat_map(|file| file.items.iter().map(|item| (**item).clone()))
        .collect();
    (text, items)
}

#[test]
fn a_generated_scenario_keeps_its_loot_table_on_editor_save() {
    use nova_events::prelude::WorldExtentType;
    use nova_scenario::prelude::{GeneratedWorldConfig, ScenarioConfig, ScenarioWorldType};

    let scenario = ScenarioConfig::new(
        "kept/loot_range",
        "Loot range",
        AssetRef::from("dep://base/textures/cubemap.png"),
        ScenarioWorldType::Generated(GeneratedWorldConfig {
            seed: Some(1729),
            bounds: None,
            extent: WorldExtentType::Unbounded,
            interface: Vec::new(),
            loot_table: Some("base/open_world_loot".into()),
        }),
    );
    let (source, items) = saved_and_read(&[AssetDraft::Scenario(scenario)]);
    assert!(source.contains(r#"loot_table = "base/open_world_loot""#));
    let [AssetDraft::Scenario(read)] = items.as_slice() else {
        panic!("one saved scenario comes back into the editor");
    };
    let ScenarioWorldType::Generated(config) = &read.world else {
        panic!("the saved scenario keeps a generated world");
    };
    assert_eq!(
        config.loot_table.as_ref().map(|id| id.as_str()),
        Some("base/open_world_loot")
    );
}

/// A new item is a `.nova` item in the publish namespace, saved to the mod's
/// `.nova` file, and the index record names that namespace for the load.
#[test]
fn a_new_item_saves_as_nova_in_its_publish_namespace_and_reads_back() {
    let _disk = disk();
    let mut app = project_app();
    new_mod(&mut app, "editor_red-run");
    crate::asset::verbs::add_asset(app.world_mut(), "item", None);
    app.update();
    let id = data(&app)
        .items()
        .find(|item| item.kind() == "item")
        .expect("an item was added")
        .id()
        .to_string();
    assert!(id.starts_with("red_run/"), "{id}");
    write_project(app.world().resource::<ModProject>()).expect("the mod writes");

    let source = read_mod_file("editor_red-run", "editor_red-run.nova").expect("the .nova file");
    let source = String::from_utf8(source).expect("a .nova file is text");
    assert!(source.contains(&format!("item {id} {{")), "{source}");
    let record = mod_cache::read_index()
        .unwrap_or_default()
        .into_iter()
        .find(|record| record.id == "editor_red-run")
        .expect("the record");
    assert_eq!(record.namespace.as_deref(), Some("red_run"));
    let back = read_project("editor_red-run").expect("the mod reads back");
    assert_eq!(written(&back.data), written(&data(&app)));
}

/// A faction profile whose roles name cargo pools lifts as a palette. Each pool
/// rides unchanged through a palette edit, a cargo table rename, a save and a
/// read, though no editor control shows it. A profile with role blueprints
/// still stays a kept declaration.
#[test]
fn a_palette_keeps_its_role_cargo_pools_through_lift_edit_rename_save_and_read() {
    let role = |style: &str, blueprints: &str, cargo: &str| {
        format!(
            "{{ colors = {{ top = (\"#3A1C1B\", 0.6, 0.5), wall = (\"#130909\", 0.65, 0.5) }} \
             style = {style} blueprints = [{blueprints}] cargo = [{cargo}] }}"
        )
    };
    let profile = |id: &str, blueprints: &str| {
        format!(
            "faction_profile {id} {{ name = \"Dune\" roles {{ armored = {} civilian = {} \
             industrial = {} scavenger = {} station = {} }} }}\n",
            role("base/armoured", "", "red_run/armored_hold"),
            role("base/civilian", "", "red_run/civilian_hold"),
            role("base/industrial", blueprints, "red_run/industrial_hold"),
            role("base/salvage", "", ""),
            role("base/station", "", "red_run/ring, red_run/yard"),
        )
    };
    let text = profile("red_run/dune", "") + &profile("red_run/fleet", "red_run/hull");
    let parsed = nova_lang::prelude::parse_nova(&text).expect("the profiles parse");
    let lifted = nova_assets::lift_nova_file(&parsed);
    let [AssetDraft::Palette(draft)] = lifted.content.as_slice() else {
        panic!("one palette lifts: {:?}", lifted.content);
    };
    assert!(
        matches!(lifted.kept.as_slice(), [nova_lang::ast::Decl::FactionProfile(kept)] if kept.id.as_str() == "red_run/fleet"),
        "a profile with role blueprints stays kept: {:?}",
        lifted.kept
    );
    let ids = |ids: &[&str]| ids.iter().map(|id| (*id).into()).collect::<Vec<_>>();
    assert_eq!(
        draft.cargo,
        nova_assets::draft::prelude::RoleCargoPools {
            civilian: ids(&["red_run/civilian_hold"]),
            industrial: ids(&["red_run/industrial_hold"]),
            scavenger: ids(&[]),
            armored: ids(&["red_run/armored_hold"]),
            station: ids(&["red_run/ring", "red_run/yard"]),
        }
    );

    let mut edited = draft.clone();
    edited.palette.name = "Dune Reach".to_string();
    let item = AssetDraft::Palette(edited);
    assert!(
        nova_assets::mod_refs::names_string(&item, "red_run/yard"),
        "a pool names its table, so the table is in use"
    );
    let renamed = nova_assets::mod_refs::map_string_leaves(&item, &|leaf| {
        (leaf == "red_run/ring").then(|| "red_run/ring_hold".to_string())
    })
    .expect("the rename walks the draft");
    let AssetDraft::Palette(renamed_draft) = &renamed else {
        panic!("a palette stays a palette");
    };
    let mut expected = draft.cargo.clone();
    expected.station = ids(&["red_run/ring_hold", "red_run/yard"]);
    assert_eq!(
        renamed_draft.cargo, expected,
        "the rename follows into the pool"
    );

    let (saved, read) = saved_and_read(&[renamed]);
    assert!(
        saved.contains("cargo = [red_run/ring_hold, red_run/yard]"),
        "{saved}"
    );
    let [AssetDraft::Palette(back)] = read.as_slice() else {
        panic!("one palette reads back: {read:?}");
    };
    assert_eq!(back.palette.name, "Dune Reach");
    assert_eq!(back.cargo, expected);
}

/// Kinds the editor cannot edit ride through a save untouched: a mod holding one
/// of each comes back with all of them, and the file nothing edited keeps its
/// bytes, hand-written comments included.
#[test]
fn a_project_round_trip_keeps_every_content_kind() {
    let _disk = disk();
    let mut app = project_app();
    new_mod(&mut app, "editor_kept");
    let (nova, presentation): (Vec<_>, Vec<_>) = one_of_every_other_kind()
        .into_iter()
        .map(Arc::new)
        .partition(|item| is_nova_kind(item.kind()));
    {
        let mut project = app.world_mut().resource_mut::<ModProject>();
        project.edit().files.push(ContentFile {
            path: "packs/kept.nova".to_string(),
            items: nova,
            kept: Arc::new(
                nova_lang::prelude::parse_nova(
                    "hull_repair * { item = base/RepairKit health = 12 duration = 1s }
                     world { on OnItemUsed { filter item(id = base/RepairKit) repair_section(target = most_damaged, health = 40) } }",
                )
                .expect("the repair rule parses")
                .decls,
            ),
        });
        project.edit().files.push(ContentFile {
            path: "packs/kept.content.nova".to_string(),
            items: presentation,
            kept: Default::default(),
        });
    }
    let before = written(&data(&app));
    write_project(app.world().resource::<ModProject>()).expect("the mod writes");
    let saved =
        read_mod_file("editor_kept", "packs/kept.content.nova").expect("the presentation file");
    let bytes = format!(
        "// written by hand\n{}",
        String::from_utf8(saved).expect("a presentation file is text")
    );
    mod_cache::install_local(
        "editor_kept",
        "0.1.0",
        "editor_kept.bundle.nova",
        &[(
            "packs/kept.content.nova".to_string(),
            bytes.clone().into_bytes(),
        )],
    )
    .expect("the hand edit lands");

    let project = read_project("editor_kept").expect("the mod reads back");
    assert_eq!(written(&project.data), before, "nothing was dropped");
    assert_eq!(
        project
            .data
            .users_of("item", "base/RepairKit")
            .iter()
            .filter(|user| user.as_str() == "hull repair *")
            .count(),
        1
    );
    assert_eq!(
        project.data.kind_counts().len(),
        KINDS.len(),
        "every kind is held"
    );

    open(&mut app, project);
    edit_name(&mut app, "Edited");
    save_project(app.world_mut());

    let saved = read_project("editor_kept").expect("the mod reads back");
    let open = saved.data.open.clone().expect("a scenario is open");
    assert_eq!(
        saved.data.scenario(&open.id).expect("it stands").name,
        "Edited"
    );
    assert_eq!(
        read_mod_file("editor_kept", "packs/kept.content.nova"),
        Some(bytes.into_bytes()),
        "a save leaves a file nothing touched alone"
    );
}

/// Moving to another asset lowers the open one first, so nothing typed into it
/// is lost, and it comes back as it was left.
#[test]
fn switching_asset_keeps_edits() {
    let mut app = project_app();
    let first = open_id(&app);
    edit_name(&mut app, "Edited First");

    add_scenario(app.world_mut());
    app.update();
    let second = open_id(&app);
    assert_ne!(first, second);
    edit_name(&mut app, "Edited Second");

    open_asset(app.world_mut(), SCENARIO_KIND, &first);
    app.update();

    assert_eq!(document_name(&app), "Edited First");
    assert_eq!(
        data(&app).scenario(&second).expect("it stands").name,
        "Edited Second",
        "the one left behind was lowered"
    );
}

/// A switch is not a step, and a step taken back after one walks back into the
/// asset it was made in.
#[test]
fn undo_after_a_switch_returns_to_the_asset_of_the_step() {
    let mut app = project_app();
    let first = open_id(&app);
    add_scenario(app.world_mut());
    app.update();
    let second = open_id(&app);
    open_asset(app.world_mut(), SCENARIO_KIND, &first);
    app.update();
    edit_name(&mut app, "Edited First");
    let steps = depth(&app);

    open_asset(app.world_mut(), SCENARIO_KIND, &second);
    app.update();
    assert_eq!(depth(&app), steps, "opening is not a step");

    undo(&mut app);

    assert_eq!(open_id(&app), first, "the step's asset is open again");
    assert_ne!(document_name(&app), "Edited First");
}

/// A ship tile opens the ship alone at identity: no other node of its scenario
/// stands. Back returns to the scenario with its view and selection. Neither
/// is a step, and neither marks anything.
#[test]
fn a_ship_tile_opens_the_ship_alone_and_back_returns() {
    let mut app = project_app();
    app.init_resource::<EditorViewType>();
    let range = open_id(&app);
    lower_open_document(app.world_mut());
    let design = data(&app)
        .items()
        .find(|item| item.kind() == "ship")
        .map(|item| item.id().to_string())
        .expect("the range places a ship");
    let rock = first_with::<crate::node::ObjectNode>(&mut app);
    let rock_id = app.world().get::<NodeId>(rock).cloned();
    app.world_mut()
        .resource_mut::<crate::config::SelectedNode>()
        .set(Some(rock));
    *app.world_mut().resource_mut::<EditorViewType>() = EditorViewType::Events;
    let steps = depth(&app);
    let dirty = is_dirty(&app);

    open_asset(app.world_mut(), "ship", &design);
    app.update();

    assert_eq!(open_id(&app), design, "the ship is open");
    let ship = app
        .world()
        .resource::<EditContext>()
        .ship()
        .expect("the ship stands entered");
    let node = app.world().get::<NodeId>(ship).expect("it has an id");
    assert_eq!(design, design_id(&range, &node.0));
    let others = app
        .world_mut()
        .query_filtered::<Entity, Or<(With<ShipNode>, With<crate::node::ObjectNode>)>>()
        .iter(app.world())
        .filter(|other| *other != ship)
        .count();
    assert_eq!(others, 0, "no other node of the scenario stands");
    assert_eq!(
        *app.world().resource::<EditorViewType>(),
        EditorViewType::Ship
    );
    assert_eq!(depth(&app), steps, "opening is not a step");
    assert_eq!(is_dirty(&app), dirty, "and marks nothing");

    app.world_mut().commands().queue(super::verbs::go_back);
    app.update();

    assert_eq!(open_id(&app), range, "Back opens the scenario again");
    assert_eq!(app.world().resource::<EditContext>().ship(), None);
    assert_eq!(
        *app.world().resource::<EditorViewType>(),
        EditorViewType::Events,
        "with the view it was left on"
    );
    let marked = app
        .world()
        .resource::<crate::config::SelectedNode>()
        .primary()
        .and_then(|node| app.world().get::<NodeId>(node).cloned());
    assert_eq!(marked, rock_id, "and the selection");
    assert_eq!(depth(&app), steps, "Back is not a step");
    assert_eq!(is_dirty(&app), dirty, "and marks nothing");
}

/// An edit in an ad-hoc ship's document is one step, and Back finds it in the
/// scenario: the ship's design is the scenario's.
#[test]
fn an_edit_in_a_ship_document_writes_back_to_its_scenario() {
    let mut app = project_app();
    app.init_resource::<EditorViewType>();
    lower_open_document(app.world_mut());
    let design = data(&app)
        .items()
        .find(|item| item.kind() == "ship")
        .map(|item| item.id().to_string())
        .expect("the range places a ship");
    open_asset(app.world_mut(), "ship", &design);
    app.update();
    let ship = app
        .world()
        .resource::<EditContext>()
        .ship()
        .expect("the ship is open");
    let steps = depth(&app);

    app.world_mut()
        .get_mut::<ShipNode>(ship)
        .expect("a ship")
        .name = "Renamed Hull".to_string();
    commit_edit_now(app.world_mut(), "Edit Name");
    app.update();
    assert_eq!(depth(&app), steps + 1, "one edit, one step");

    app.world_mut().commands().queue(super::verbs::go_back);
    app.update();
    let named = app
        .world_mut()
        .query::<&ShipNode>()
        .iter(app.world())
        .any(|ship| ship.name == "Renamed Hull");
    assert!(named, "the scenario's ship carries the edit");

    undo(&mut app);
    let named = app
        .world_mut()
        .query::<&ShipNode>()
        .iter(app.world())
        .any(|ship| ship.name == "Renamed Hull");
    assert!(!named, "and one undo takes it back");
}

/// A shipped ship design, opened on its own and lowered with no edit, is the
/// item it was: the document drops nothing it cannot show.
#[test]
fn an_unedited_ship_design_writes_back_unchanged() {
    let mut app = project_app();
    app.init_resource::<EditorViewType>();
    let design = one_of_every_other_kind()
        .into_iter()
        .find(|item| item.kind() == "ship")
        .expect("the shipped content holds a ship design");
    let id = design.id().to_string();
    app.world_mut()
        .resource_mut::<ModProject>()
        .edit()
        .add_item(design.clone(), "kept.content.nova");

    open_asset(app.world_mut(), "ship", &id);
    app.update();
    assert_eq!(open_id(&app), id, "the design is open");
    super::verbs::lower_open_document(app.world_mut());

    let held = data(&app)
        .items()
        .find(|item| item.kind() == "ship" && item.id() == id)
        .map(|item| format!("{item:?}"));
    assert_eq!(held, Some(format!("{design:?}")));
}

/// A design placed in a scenario is one step, names the design by reference,
/// and stays a reference after the scenario is lowered and lifted again. A
/// double click on it opens the design.
#[test]
fn a_placed_design_stays_a_reference_to_the_design() {
    let mut app = project_app();
    app.init_resource::<EditorViewType>();
    let range = open_id(&app);
    let design = one_of_every_other_kind()
        .into_iter()
        .find(|item| item.kind() == "ship")
        .expect("the shipped content holds a ship design");
    let id = design.id().to_string();
    app.world_mut()
        .resource_mut::<ModProject>()
        .edit()
        .add_item(design, "kept.content.nova");
    let steps = depth(&app);

    crate::placement::place_design(app.world_mut(), &id, Some(Vec3::new(40.0, 0.0, 0.0)));
    app.update();
    assert_eq!(depth(&app), steps + 1, "a placement is one step");

    let placed = |app: &mut App| {
        app.world_mut()
            .query::<(Entity, &crate::node::ObjectNode)>()
            .iter(app.world())
            .find(|(_, object)| super::ship::placed_design(object) == Some(id.as_str()))
            .map(|(node, _)| node)
    };
    let node = placed(&mut app).expect("the scenario holds the placement");

    // Open the design through the placement, then come back: the scenario is
    // lowered on the way out and lifted on the way in.
    super::ship::open_ship_node(app.world_mut(), node, None);
    app.update();
    assert_eq!(open_id(&app), id, "the placement opens its design");
    app.world_mut().commands().queue(super::verbs::go_back);
    app.update();
    assert_eq!(open_id(&app), range);
    assert!(
        placed(&mut app).is_some(),
        "the lifted scenario still names the design"
    );
    assert!(
        data(&app).item("ship", &design_id(&range, &id)).is_none(),
        "and wrote no copy of it"
    );
}

fn is_dirty(app: &App) -> bool {
    app.world().resource::<EditHistory>().dirty()
}

/// A save clears the unsaved mark whichever way the document reached this state.
#[test]
fn a_save_clears_the_unsaved_mark() {
    let _disk = disk();
    let mut app = project_app();
    new_mod(&mut app, "editor_marks");
    edit_name(&mut app, "One");
    assert!(is_dirty(&app));
    save_project(app.world_mut());
    assert!(!is_dirty(&app), "after an edit");

    edit_name(&mut app, "Two");
    edit_name(&mut app, "Three");
    undo(&mut app);
    assert!(is_dirty(&app));
    save_project(app.world_mut());
    assert!(!is_dirty(&app), "after an undo");
}

/// The first save of a mod with no id clears the mark too, on the seeded range.
#[test]
fn naming_a_scratch_mod_clears_the_unsaved_mark() {
    let _disk = disk();
    let mut app = project_app();
    open(
        &mut app,
        ModProject::new(None, "Scratch Mod", "", ScenarioTemplate::default()),
    );
    edit_name(&mut app, "One");
    edit_name(&mut app, "Two");
    undo(&mut app);
    assert!(is_dirty(&app));

    name_project(app.world_mut(), "Scratch Mod");

    assert!(!is_dirty(&app));
}

/// A mod founded with no id and named by its first save.
fn named_scratch_mod(app: &mut App) {
    open(
        app,
        ModProject::new(None, "Scratch Mod", "", ScenarioTemplate::Range),
    );
    name_project(app.world_mut(), "Scratch Mod");
}

/// Open the mod on disk `id` in the editor, as the hub does.
fn reopen(app: &mut App, id: &str) {
    let project = read_project(id).expect("the mod reads back");
    open(app, project);
}

/// Every id the mod on disk `id` holds.
fn ids_on_disk(id: &str) -> Vec<String> {
    let held = read_project(id).expect("the mod reads back");
    let held = held.on_disk.expect("it was read from disk");
    held.items().map(|item| item.id().to_string()).collect()
}

/// The production merge takes `enabled` and refuses nothing, `scenarios`
/// included.
fn assert_loads(enabled: &str, scenarios: usize) {
    let game = merged(&[enabled]);
    let quarantine = game.world().resource::<ModQuarantine>();
    assert!(
        quarantine.disabled.is_empty(),
        "the merge refused it: {:?}",
        quarantine.disabled
    );
    let held = read_project(enabled).expect("the mod reads back");
    let ids: Vec<String> = held.data.scenarios().map(|item| item.id.clone()).collect();
    assert_eq!(ids.len(), scenarios);
    let game = game.world().resource::<GameScenarios>();
    for id in ids {
        assert!(game.contains_key(id.as_str()), "{id} merged");
    }
}

/// A mod named after it was founded, closed, opened and saved again still loads,
/// with what the second session added.
#[test]
fn a_mod_named_late_still_loads_after_it_is_reopened_and_saved() {
    let _disk = disk();
    let mut app = project_app();
    named_scratch_mod(&mut app);

    reopen(&mut app, "editor_scratch-mod");
    add_scenario(app.world_mut());
    app.update();
    save_project(app.world_mut());

    assert_loads("editor_scratch-mod", 2);
}

/// v0.19.0 wrote the wrong namespace to the record on that second save. Such a
/// mod opens, and a save makes it load again.
#[test]
fn a_mod_the_second_save_broke_loads_again_after_a_save() {
    let _disk = disk();
    let mut app = project_app();
    named_scratch_mod(&mut app);
    let held = data(&app);
    let files: Vec<_> = held
        .files
        .iter()
        .map(|file| {
            (
                file.path.clone(),
                file_bytes(&held, file).expect("it writes"),
            )
        })
        .collect();
    let record = mod_cache::read_index()
        .unwrap_or_default()
        .into_iter()
        .find(|record| record.id == "editor_scratch-mod")
        .expect("the record");
    mod_cache::prelude::install_editor_project(
        "editor_scratch-mod",
        "scratch_mod",
        "0.1.0",
        &record.bundle,
        &files,
    )
    .expect("the broken record lands");
    let refused = merged(&["editor_scratch-mod"]);
    assert_eq!(
        refused.world().resource::<ModQuarantine>().disabled.len(),
        1
    );

    reopen(&mut app, "editor_scratch-mod");
    assert!(is_dirty(&app), "the repair waits for a save");
    save_project(app.world_mut());

    assert_loads("editor_scratch-mod", 1);
    for id in ids_on_disk("editor_scratch-mod") {
        assert!(id.starts_with("scratch_mod/"), "{id}");
    }
}

/// A copy and a package carry no install record of the old namespace, so neither
/// may hold an id under it.
#[test]
fn a_copy_and_a_package_of_a_mod_named_late_both_load() {
    let _disk = disk();
    let mut app = project_app();
    named_scratch_mod(&mut app);
    crate::project::verbs::save_copy(app.world_mut(), "Second");
    assert_loads("editor_second", 1);
    for id in ids_on_disk("editor_second") {
        assert!(id.starts_with("second/"), "{id}");
    }

    let files = package_files("editor_scratch-mod", &data(&app), vec![]).expect("it packages");
    mod_cache::install_local("scratch-mod", "0.1.0", "scratch-mod.bundle.nova", &files)
        .expect("the package installs");
    let game = merged(&["scratch-mod"]);
    let quarantine = game.world().resource::<ModQuarantine>();
    assert!(
        quarantine.disabled.is_empty(),
        "the merge refused it: {:?}",
        quarantine.disabled
    );
}

/// Deleting a scenario is undoable: Ctrl+Z restores it equal, ships and all, and
/// redo deletes it again.
#[test]
fn delete_scenario_then_undo_restores_it_equal() {
    let mut app = project_app();
    let first = open_id(&app);
    add_scenario(app.world_mut());
    app.update();
    lower_open_document(app.world_mut());
    let before = written(&data(&app));

    delete_scenario(app.world_mut(), &first);
    app.update();
    assert!(data(&app).scenario(&first).is_none());

    undo(&mut app);
    assert_eq!(written(&data(&app)), before);

    redo(&mut app);
    assert!(data(&app).scenario(&first).is_none());
}

/// A copy owns its designs, or the two would share a hull through one id.
#[test]
fn a_duplicated_scenario_owns_its_designs() {
    let mut app = project_app();
    lower_open_document(app.world_mut());
    let first = open_id(&app);

    duplicate_scenario(app.world_mut(), &first);
    app.update();
    lower_open_document(app.world_mut());

    let held = data(&app);
    assert_eq!(held.scenarios().count(), 2);
    let copy = held
        .scenarios()
        .map(|scenario| scenario.id.clone())
        .find(|id| *id != first)
        .expect("the copy has its own id");
    let designs: Vec<&str> = held
        .items()
        .filter(|item| item.kind() == "ship")
        .map(AssetDraft::id)
        .collect();
    assert_eq!(
        designs.len(),
        designs
            .iter()
            .collect::<std::collections::HashSet<_>>()
            .len(),
        "no two designs share an id: {designs:?}"
    );
    assert!(designs.iter().any(|id| owned_node(&copy, id).is_some()));
}

/// A rename is the display name: the id other content points at stays.
#[test]
fn renaming_a_scenario_keeps_its_id() {
    let mut app = project_app();
    let first = open_id(&app);

    rename_scenario(app.world_mut(), &first, "Second Wind");
    app.update();

    assert_eq!(
        data(&app).scenario(&first).expect("it stands").name,
        "Second Wind"
    );
    assert_eq!(
        document_name(&app),
        "Second Wind",
        "the open root says so too"
    );
    undo(&mut app);
    assert_ne!(document_name(&app), "Second Wind");
}

/// Set the open scenario's cubemap, as a picked asset does.
fn point_at(app: &mut App, file: &str) {
    let root = app
        .world()
        .resource::<EditContext>()
        .scenario()
        .expect("a document stands");
    app.world_mut()
        .get_mut::<ScenarioNode>(root)
        .expect("the root is a scenario")
        .cubemap = AssetRef::from(file);
    commit_edit_now(app.world_mut(), "Pick Cubemap");
    app.update();
}

/// One bundle, enabled, the way [`crate::asset_index`]'s rig loads one.
pub(crate) fn load_bundle(app: &mut App, id: &str, resources: &[&str]) {
    load_bundle_with_nova(app, id, resources, vec![]);
}

/// [`load_bundle`] with `nova` as the bundle's loaded `.nova` files.
pub(crate) fn load_bundle_with_nova(
    app: &mut App,
    id: &str,
    resources: &[&str],
    nova: Vec<nova_lang::ast::NovaFile>,
) {
    let world = app.world_mut();
    let mut nova_assets = Assets::<nova_modding::prelude::NovaFileAsset>::default();
    let nova_files = nova
        .into_iter()
        .map(|file| nova_assets.add(nova_modding::prelude::NovaFileAsset(file)))
        .collect();
    let mut bundles = Assets::<BundleAsset>::default();
    let bundle = bundles.add(BundleAsset {
        content: vec![],
        nova_files,
        meta: ModMeta::default(),
        new_game_scenario: None,
        training_scenario: None,
        rock_designs: None,
        resources: resources.iter().map(|file| (*file).to_string()).collect(),
        resource_base: format!("mods/{id}"),
    });
    let mut catalogs = Assets::<InstalledCatalog>::default();
    catalogs.add(InstalledCatalog {
        entries: vec![nova_modding::prelude::CatalogEntry {
            decl: nova_modding::prelude::ModEntry {
                id: id.to_string(),
                bundle: format!("mods/{id}/{id}.bundle.nova"),
                base: true,
            },
            bundle: Some(bundle),
        }],
    });
    world.insert_resource(nova_assets);
    world.insert_resource(bundles);
    world.insert_resource(catalogs);
    world.insert_resource(EnabledMods([id.to_string()].into_iter().collect()));
}

/// A `dep://` pick from a mod the project does not declare passed Play and then
/// failed the merge gate after saving. The pick now declares it in its own step,
/// so one Ctrl+Z takes back both.
#[test]
fn an_undeclared_pick_declares_the_dependency_in_the_same_step() {
    let mut app = project_app();
    load_bundle(&mut app, "art-pack", &["textures/sky.png"]);
    let steps = depth(&app);

    point_at(&mut app, "dep://art-pack/textures/sky.png");

    assert_eq!(depth(&app), steps + 1, "one step");
    assert_eq!(data(&app).meta.dependencies, ["art-pack"]);
    assert_eq!(play_faults(app.world_mut()), Vec::<String>::new());

    undo(&mut app);
    assert!(data(&app).meta.dependencies.is_empty());
}

/// Taking a dependency away from a mod that reaches into it is refused, and the
/// refusal says who, so the merge gate never meets it.
#[test]
fn a_dependency_remove_is_refused_while_referenced() {
    let mut app = project_app();
    load_bundle(&mut app, "art-pack", &["textures/sky.png"]);
    point_at(&mut app, "dep://art-pack/textures/sky.png");
    let sid = open_id(&app);

    let refused = remove_dependency(app.world_mut(), "art-pack");

    assert_eq!(refused, [format!("scenario {sid}")]);
    assert_eq!(data(&app).meta.dependencies, ["art-pack"]);

    point_at(&mut app, "dep://base/textures/cubemap.png");
    let refused = remove_dependency(app.world_mut(), "art-pack");
    assert!(refused.is_empty());
    assert!(data(&app).meta.dependencies.is_empty());
}

/// Add and remove are steps on the one stack.
#[test]
fn a_dependency_add_is_one_undoable_step() {
    let mut app = project_app();
    load_bundle(&mut app, "art-pack", &["textures/sky.png"]);
    let steps = depth(&app);

    add_dependency(app.world_mut(), "art-pack");
    app.update();

    assert_eq!(depth(&app), steps + 1);
    assert_eq!(
        app.world().resource::<EditHistory>().undo_label(),
        Some("Add Dependency")
    );
    undo(&mut app);
    assert!(data(&app).meta.dependencies.is_empty());
}

/// A mod that is neither loaded nor installed is refused by name, and the
/// manifest keeps what it held.
#[test]
fn a_dependency_on_a_missing_mod_is_refused() {
    let mut app = project_app();
    let steps = depth(&app);

    add_dependency(app.world_mut(), "never-installed");
    app.update();

    assert_eq!(depth(&app), steps, "no step");
    assert!(data(&app).meta.dependencies.is_empty());
    let line = app
        .world()
        .resource::<crate::config::EditorStatus>()
        .line()
        .map(|(line, _)| line.to_string());
    assert_eq!(line.as_deref(), Some("never-installed is not installed"));
}

/// A cycle is refused by id, before a merge could ever meet it.
#[test]
fn a_dependency_cycle_is_refused() {
    let graph = [
        ("a".to_string(), vec!["b".to_string()]),
        ("b".to_string(), vec!["c".to_string()]),
        ("c".to_string(), vec![]),
    ]
    .into_iter()
    .collect();

    assert!(verbs::closes_cycle(&graph, "c", "a"), "c -> a -> b -> c");
    assert!(
        verbs::closes_cycle(&graph, "a", "a"),
        "a mod needs no itself"
    );
    assert!(!verbs::closes_cycle(&graph, "a", "c"));
}

/// A merge refusal while Playing is fatal, so a ref the merge would refuse stops
/// at Play.
#[test]
fn play_refuses_a_ref_the_merge_would_refuse() {
    let mut app = project_app();
    point_at(&mut app, "dep://never-installed/textures/sky.png");
    lower_open_document(app.world_mut());

    let faults = play_faults(app.world_mut());

    assert_eq!(faults.len(), 1, "{faults:?}");
    assert!(faults[0].contains("never-installed"), "{faults:?}");
}

/// A missing dependency is a fault, and a Package error rather than a Save one.
#[test]
fn a_missing_dependency_blocks_package() {
    let mut held = (*data(&project_app())).clone();
    held.meta.dependencies = vec!["never-installed".to_string()];

    let found = manifest_findings("editor_x", &held, |_| false, |_| false, |_| true);

    assert!(found.iter().any(|problem| {
        problem.severity == ProblemSeverityType::Error
            && problem.message.contains("never-installed")
    }));
}

/// A published id may not take the place of a mod the game ships.
#[test]
fn a_package_refuses_a_shipped_id() {
    let held = ProjectData {
        meta: ModMeta {
            name: "Base".to_string(),
            version: "1.0.0".to_string(),
            ..default()
        },
        resources: vec![],
        new_game_scenario: None,
        training_scenario: None,
        rock_designs: None,
        files: vec![],
        open: None,
    };

    let found = manifest_findings("editor_base", &held, |id| id == "base", |_| true, |_| true);

    assert!(found
        .iter()
        .any(|problem| problem.severity == ProblemSeverityType::Error));
}

/// A zip of `(path, bytes)`, written without [`zip_bytes`] so a test can make an
/// archive the game would not.
fn crafted(entries: &[(&str, &[u8])]) -> Vec<u8> {
    use std::io::{Cursor, Write};

    use zip::{write::SimpleFileOptions, ZipWriter};
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (path, bytes) in entries {
        writer
            .start_file(*path, SimpleFileOptions::default())
            .expect("an entry starts");
        writer.write_all(bytes).expect("an entry writes");
    }
    writer.finish().expect("the zip closes").into_inner()
}

/// An archive names its own paths, so a `../` entry would write outside the mod.
#[test]
fn import_refuses_a_parent_entry() {
    let archive = crafted(&[("../evil.bundle.nova", b"()")]);

    let refused = unzip_bytes(&archive).expect_err("the entry is refused");

    assert!(refused.contains("evil"), "{refused}");
}

/// The same for an absolute path.
#[test]
fn import_refuses_an_absolute_entry() {
    let archive = crafted(&[("/etc/evil.bundle.nova", b"()")]);

    assert!(unzip_bytes(&archive).is_err());
}

/// A package with no manifest is not a mod.
#[test]
fn import_refuses_a_package_with_no_manifest() {
    let files = unzip_bytes(&crafted(&[("readme.txt", b"hello")])).expect("the entry is safe");

    let refused = adopt_package(files, |_| false, |_| false).expect_err("no manifest");

    assert!(refused.contains("manifest"), "{refused}");
}

/// A package reads back as the local mod it was made from, under `editor_`.
#[test]
fn a_package_adopts_back_to_its_local_id() {
    let mut app = project_app();
    lower_open_document(app.world_mut());
    let held = data(&app);

    let files = package_files("editor_red_run", &held, vec![]).expect("it packages");
    let archive = zip_bytes(&files).expect("it zips");
    let adopted = adopt_package(
        unzip_bytes(&archive).expect("it unzips"),
        |_| false,
        |_| false,
    )
    .expect("it adopts");

    assert_eq!(
        files[0].0, "red-run.bundle.nova",
        "the portal takes this id"
    );
    assert_eq!(adopted.id, "editor_red-run");
    assert_eq!(adopted.bundle, "editor_red-run.bundle.nova");
}

/// Two local mods packaged together stay joined: a dependency publishes as the
/// portal id and comes home when the local mod is here.
#[test]
fn a_local_dependency_survives_a_package_and_an_import() {
    let mut app = project_app();
    point_at(&mut app, "dep://editor_art/textures/sky.png");
    lower_open_document(app.world_mut());
    app.world_mut()
        .resource_mut::<ModProject>()
        .edit()
        .meta
        .dependencies = vec!["editor_art".to_string()];
    let held = data(&app);

    let files = package_files("editor_red_run", &held, vec![]).expect("it packages");
    let text: String = files
        .iter()
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        .collect();
    assert!(
        text.contains("dep://art/textures/sky.png"),
        "the ref publishes"
    );
    assert!(
        !text.contains("editor_art"),
        "no local id leaves the machine"
    );

    let adopted = adopt_package(files, |id| id == "editor_art", |_| false).expect("it adopts");
    let text: String = adopted
        .files
        .iter()
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        .collect();
    assert!(
        text.contains("dep://editor_art/textures/sky.png"),
        "the ref comes home"
    );
}

/// Pump until `handle` and everything under it is loaded.
fn wait_loaded(app: &mut App, server: &AssetServer, handle: UntypedAssetId, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        app.update();
        match server.get_recursive_dependency_load_state(handle) {
            Some(RecursiveDependencyLoadState::Loaded) => return,
            Some(RecursiveDependencyLoadState::Failed(error)) => {
                panic!("{what} failed to load: {error}")
            }
            _ => {}
        }
        assert!(Instant::now() < deadline, "timed out loading {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The production merge over the installed cache, with `enabled` on: the rig
/// `nova_assets`' install test proves, with no game around it.
pub(crate) fn merged(enabled: &[&str]) -> App {
    let mut app = App::new();
    mod_cache::register_mods_source(&mut app);
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: "../../assets".to_string(),
            ..default()
        },
    ));
    app.add_plugins(NovaModdingPlugin);
    app.add_plugins(StatesPlugin);
    app.init_state::<GameStates>();
    app.init_resource::<EnabledMods>();
    app.init_resource::<DownloadedMods>();
    app.init_resource::<ModCatalog>();
    app.init_resource::<OptionalBundles>();
    app.init_resource::<ModQuarantine>();
    app.add_systems(Update, nova_assets::mark_installed_bundles_loaded);
    app.add_systems(
        Update,
        nova_assets::register_bundles_for_test
            .run_if(resource_exists::<GameAssets>)
            .run_if(nova_assets::installed_set_changed),
    );
    app.world_mut()
        .run_system_once(nova_assets::load_downloaded_mods)
        .expect("the cache index reads");
    let server = app.world().resource::<AssetServer>().clone();
    let catalog: Handle<InstalledCatalog> = server.load("mods.catalog.nova");
    wait_loaded(&mut app, &server, catalog.id().untyped(), "the catalog");
    let bundles: Vec<UntypedAssetId> = app
        .world()
        .resource::<DownloadedMods>()
        .0
        .iter()
        .map(|held| held.bundle.id().untyped())
        .collect();
    for bundle in bundles {
        wait_loaded(&mut app, &server, bundle, "a downloaded bundle");
    }
    app.world_mut().insert_resource(GameAssets {
        cubemap: Handle::default(),
        asteroid_texture: Handle::default(),
        hull_01: Handle::default(),
        turret_yaw_01: Handle::default(),
        turret_pitch_01: Handle::default(),
        turret_barrel_01: Handle::default(),
        torpedo_bay_01: Handle::default(),
        fps_icon: Handle::default(),
        target_sprite: Handle::default(),
        nova_crt_mark: Handle::default(),
        ui_sfx: Default::default(),
        key_glyphs: Default::default(),
        catalog,
    });
    app.world_mut().insert_resource(EnabledMods(
        std::iter::once("base")
            .chain(enabled.iter().copied())
            .map(str::to_string)
            .collect(),
    ));
    app.update();
    app
}

#[test]
fn mixed_item_use_handlers_keep_order_omissions_and_digest_through_the_editor() {
    use nova_assets::prelude::LoadedSectionPacks;
    use nova_gameplay::prelude::GameNovaWorld;
    use nova_lang::{ast::CallArgValue, parser::parse_nova};

    let _disk = disk();
    let id = "editor_item_use";
    let manifest =
        br#"bundle { content = ["mixed.nova"], meta = { name = "Mixed", version = "0.1.0" } }"#;
    let source = r#"
item item_use/kit { name = "Kit", description = "Repair stock", category = repair, mass_g = 100, target_price_cr = 10 }
item item_use/patch { name = "Patch", description = "Repair stock", category = repair, mass_g = 100, target_price_cr = 10 }
world {
  on OnItemUsed once item_use/first_patch {
    filter item(id = item_use/kit)
    narrative_cue(text = "Patched.")
  }
  on OnItemUsed {
    filter item(id = item_use/kit)
    repair_section(target = most_damaged, amount = 40)
  }
  on OnItemUsed {
    filter item(id = item_use/patch)
    consume_item(item_use/patch, 1)
    repair_section(target = most_damaged, health = 12, duration = 2s)
  }
}
"#;
    let install = |source: Vec<u8>| {
        mod_cache::install_editor_project(
            id,
            "item_use",
            "0.1.0",
            "editor_item_use.bundle.nova",
            &[
                ("editor_item_use.bundle.nova".to_owned(), manifest.to_vec()),
                ("mixed.nova".to_owned(), source),
            ],
        )
        .expect("the mod installs");
    };
    let digest = || {
        let game = merged(&[id]);
        let quarantine = game.world().resource::<ModQuarantine>();
        assert!(quarantine.disabled.is_empty(), "{:?}", quarantine.disabled);
        let nova = game.world().resource::<GameNovaWorld>();
        let ordered = &nova.global_events[nova.global_events.len() - 3..];
        assert_eq!(
            ordered[0]
                .once
                .as_ref()
                .map(nova_lang::ast::SlashId::as_str),
            Some("item_use/first_patch")
        );
        assert_eq!(
            ordered[1].item_use_repair().unwrap().0.as_str(),
            "item_use/kit"
        );
        assert_eq!(
            ordered[2].item_use_repair().unwrap().0.as_str(),
            "item_use/patch"
        );
        assert_eq!(
            nova.rules_for("", true)
                .item_use(&"item_use/kit".into())
                .unwrap()
                .duration_secs,
            1.0
        );
        game.world().resource::<LoadedSectionPacks>().digest
    };
    install(source.as_bytes().to_vec());
    let before = digest();
    let held = read_project(id).expect("the mod opens");
    write_project(&held).expect("the no-op save succeeds");
    assert_eq!(read_mod_file(id, "mixed.nova").unwrap(), source.as_bytes());
    assert_eq!(digest(), before);
    let file = &held.data.files[0];
    // Force the same writer a changed file uses; an ordinary no-op save skips it.
    let written = super::store::file_bytes(&held.data, file).expect("the editor writes");
    let text = std::str::from_utf8(&written).unwrap();
    assert_eq!(
        nova_lang::format::format_nova(&parse_nova(source).unwrap()),
        text
    );
    install(written);
    assert_eq!(digest(), before);

    let mut app = project_app();
    open(&mut app, read_project(id).unwrap());
    open_asset(app.world_mut(), "consumable", "item_use/kit");
    let root = app
        .world()
        .resource::<crate::node::EditContext>()
        .scenario()
        .unwrap();
    let mut held = app
        .world_mut()
        .get_mut::<crate::asset::ItemUseNode>(root)
        .expect("the form opens");
    crate::inspect::edit_item_use(
        &mut held.0,
        &[crate::inspect::PathStep::Field("health".into())],
        |value, _, _| {
            *value.try_downcast_mut::<f64>().unwrap() = 50.0;
            Ok(())
        },
    )
    .expect("the form edits the chosen action");
    crate::history::commit_edit_now(app.world_mut(), "Edit repair amount");
    lower_open_document(app.world_mut());
    let held = data(&app);
    let changed = super::store::file_bytes(&held, &held.files[0]).expect("the edit writes");
    let expected = parse_nova(&source.replace("amount = 40", "amount = 50")).unwrap();
    assert_eq!(
        nova_lang::format::format_nova(&expected),
        std::str::from_utf8(&changed).unwrap()
    );
    let repair = held.item_use("item_use/kit").unwrap();
    assert_eq!(repair.actions.len(), 1);
    assert!(!repair.actions[0]
        .args
        .iter()
        .any(|arg| matches!(arg.value, CallArgValue::DurationSecs(_))));
}

/// The whole point of Package: the zip, extracted, is a mod the production merge
/// takes as it stands, every scenario and design with it, and nothing refused.
#[test]
fn a_package_zip_extracted_merges_through_register_bundles() {
    let _disk = disk();
    let mut app = project_app();
    new_mod(&mut app, "editor_red_run");
    add_scenario(app.world_mut());
    app.update();
    lower_open_document(app.world_mut());
    let held = data(&app);
    let scenarios: Vec<String> = held.scenarios().map(|item| item.id.clone()).collect();
    let designs: Vec<String> = held
        .items()
        .filter(|item| item.kind() == "ship")
        .map(|item| item.id().to_string())
        .collect();
    assert_eq!(scenarios.len(), 2);
    assert!(!designs.is_empty());

    let files = package_files("editor_red_run", &held, vec![]).expect("it packages");
    let archive = zip_bytes(&files).expect("it zips");
    let extracted = unzip_bytes(&archive).expect("it unzips");
    mod_cache::prelude::remove_mod("editor_red_run").expect("the local copy goes");
    mod_cache::prelude::remove_index_record("editor_red_run");
    mod_cache::install_local("red-run", "0.1.0", "red-run.bundle.nova", &extracted)
        .expect("the extracted files install");

    let game = merged(&["red-run"]);

    let quarantine = game.world().resource::<ModQuarantine>();
    assert!(
        quarantine.disabled.is_empty(),
        "the merge refused it: {:?}",
        quarantine.disabled
    );
    let held = game.world().resource::<GameScenarios>();
    for id in &scenarios {
        assert!(held.contains_key(id.as_str()), "{id} merged");
    }
    let ships = game.world().resource::<GameShipDesigns>();
    for id in &designs {
        assert!(
            ships.0.iter().any(|design| design.id.as_str() == id),
            "{id} merged"
        );
    }
}

/// A spawn that stands as authored may name a design no node writes any more:
/// the design stays while the spawn needs it.
#[test]
fn a_design_a_kept_spawn_names_outlives_its_node() {
    let mut app = project_app();
    lower_open_document(app.world_mut());
    let sid = open_id(&app);
    let mut held = (*data(&app)).clone();
    let scenario = held.scenario(&sid).expect("it stands").clone();
    let designs = prototype_refs(&AssetDraft::Scenario(scenario.clone()));
    assert!(!designs.is_empty(), "the stock range spawns its designs");

    held.absorb(&sid, vec![AssetDraft::Scenario(scenario)], "unused");

    for design in designs {
        assert!(held.item("ship", &design).is_some(), "{design} stands");
    }
}

/// An unfinished block lowers to nothing, so a step that lowers and rebuilds
/// would take it away. The step stops instead.
#[test]
fn a_project_step_stops_on_an_unfinished_block() {
    let mut app = project_app();
    lower_open_document(app.world_mut());
    let hat = first_with::<EventNode>(&mut app);
    let unfinished = place_new(
        app.world_mut(),
        BlockItemType::Filter(FilterChoice::And),
        BlockSlotType::Filter {
            parent: hat,
            index: 0,
        },
    )
    .expect("a filter joins a handler");
    app.update();
    let held = data(&app).scenarios().count();

    add_scenario(app.world_mut());
    app.update();

    assert_eq!(data(&app).scenarios().count(), held, "the step did not run");
    assert!(app.world().get::<FilterNode>(unfinished).is_some());
}

/// The package [`write_project`] would make of the open mod, on disk at `dir`.
fn packaged(app: &App, id: &str, dir: &Path) -> String {
    let files = package_files(id, &data(app), vec![]).expect("it packages");
    let path = dir.join("package.zip");
    std::fs::write(&path, zip_bytes(&files).expect("it zips")).expect("it writes");
    path.display().to_string()
}

/// `a` and `a/b` cannot both be files, so this archive adopts and cannot land.
fn unlandable(app: &App, id: &str, dir: &Path) -> String {
    let mut files = package_files(id, &data(app), vec![]).expect("it packages");
    files.push(("a".to_string(), b"file".to_vec()));
    files.push(("a/b".to_string(), b"under a file".to_vec()));
    let path = dir.join("broken.zip");
    std::fs::write(&path, zip_bytes(&files).expect("it zips")).expect("it writes");
    path.display().to_string()
}

/// An overwrite that fails leaves the mod it was to replace as it stood.
#[test]
fn a_failed_import_over_keeps_the_old_mod() {
    let _disk = disk();
    let dir = tempfile::tempdir().expect("a scratch dir");
    let mut app = project_app();
    app.init_resource::<HubForm>();
    new_mod(&mut app, "editor_kept");
    save_project(app.world_mut());
    let before = written(&data(&app));
    let path = unlandable(&app, "editor_kept", dir.path());
    let _ = read_project("editor_kept").expect("it stands");

    import_over(app.world_mut(), &path);

    assert!(
        app.world().resource::<HubForm>().line.contains("failed"),
        "{}",
        app.world().resource::<HubForm>().line
    );
    let after = read_project("editor_kept").expect("the old mod stands");
    assert_eq!(written(&after.data), before);
}

/// A save that fails half way leaves a manifest naming what is there, so the mod
/// still opens.
#[test]
fn a_failed_save_keeps_the_old_manifest() {
    let _disk = disk();
    let mut app = project_app();
    new_mod(&mut app, "editor_torn");
    save_project(app.world_mut());
    let mut project = read_project("editor_torn").expect("it stands");
    let held = project.data.files.len();
    let extra = ContentFile {
        path: "blocked.content.nova".to_string(),
        items: vec![],
        kept: Default::default(),
    };
    Arc::make_mut(&mut project.data).files.push(extra);
    mod_cache::prelude::store_mod_files(
        "editor_torn",
        &[("blocked.content.nova/held".to_string(), b"x".to_vec())],
    )
    .expect("a directory stands where the file would go");

    write_project(&project).expect_err("the content file cannot land");

    let after = read_project("editor_torn").expect("the mod still opens");
    assert_eq!(after.data.files.len(), held);
}

/// What is in the folder and not in the manifest is no part of the mod: an
/// import undone leaves its file behind.
#[test]
fn a_package_and_a_copy_leave_out_files_the_manifest_does_not_name() {
    let _disk = disk();
    let mut app = project_app();
    new_mod(&mut app, "editor_tidy");
    {
        let mut project = app.world_mut().resource_mut::<ModProject>();
        let held = project.edit();
        held.resources = vec!["mesh.glb".to_string()];
        held.meta.icon = Some("icon.png".to_string());
    }
    save_project(app.world_mut());
    mod_cache::prelude::store_mod_files(
        "editor_tidy",
        &[
            ("mesh.glb".to_string(), b"mesh".to_vec()),
            ("mesh.glb.meta".to_string(), b"sidecar".to_vec()),
            ("icon.png".to_string(), b"icon".to_vec()),
            ("stray.glb".to_string(), b"orphan".to_vec()),
        ],
    )
    .expect("the files land");

    let mut packed: Vec<String> = other_files("editor_tidy", &data(&app))
        .expect("the files read")
        .into_iter()
        .map(|(path, _)| path)
        .collect();
    packed.sort();
    assert_eq!(packed, ["icon.png", "mesh.glb", "mesh.glb.meta"]);

    let copy = renamed_copy(&data(&app), "tidy", "neat", "Neat").expect("it copies");
    write_copy("editor_neat", &copy, "editor_tidy").expect("it writes");
    assert_eq!(read_mod_file("editor_neat", "stray.glb"), None);
    assert!(read_mod_file("editor_neat", "mesh.glb").is_some());
    assert!(read_mod_file("editor_neat", "icon.png").is_some());
}

/// `editor_a_b` publishes as `a-b`, which imports as `editor_a-b`: two folders,
/// one namespace. The import is the same mod coming home.
#[test]
fn an_import_lands_on_the_mod_of_the_same_published_id() {
    let _disk = disk();
    let dir = tempfile::tempdir().expect("a scratch dir");
    let mut app = project_app();
    app.init_resource::<HubForm>();
    new_mod(&mut app, "editor_a_b");
    save_project(app.world_mut());
    let path = packaged(&app, "editor_a_b", dir.path());

    import_package(app.world_mut(), &path);
    assert_eq!(local_ids(), ["editor_a_b"], "it asks before it writes");

    import_over(app.world_mut(), &path);
    assert_eq!(local_ids(), ["editor_a_b"]);
    assert!(read_project("editor_a_b").is_ok());
}

/// `base` is the game: no import may take the name.
#[test]
fn a_package_named_for_the_game_is_refused() {
    let mut app = project_app();
    lower_open_document(app.world_mut());
    let files = package_files("editor_base", &data(&app), vec![]).expect("it packages");

    let refused = adopt_package(files, |_| false, |_| false).expect_err("the name is the game's");

    assert!(refused.contains("base"), "{refused}");
}

/// A ref into the game stays one, whatever a local mod is called.
#[test]
fn a_ref_into_the_game_stays_on_the_game_through_an_import() {
    let mut app = project_app();
    point_at(&mut app, "dep://base/textures/sky.png");
    lower_open_document(app.world_mut());
    let files = package_files("editor_red_run", &data(&app), vec![]).expect("it packages");

    let adopted = adopt_package(files, |id| id == "editor_base", |_| false).expect("it adopts");

    let text: String = adopted
        .files
        .iter()
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        .collect();
    assert!(text.contains("dep://base/textures/sky.png"));
    assert!(!text.contains("editor_base"));
}

/// The mods written by hand that ship in this repository, as a project each.
fn hand_written_mods() -> Vec<ModProject> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    [
        "webmods/gauntlet",
        "webmods/the-ledger",
        "assets/mods/example",
    ]
    .map(|dir| root.join(dir))
    .iter()
    .map(|dir| {
        let bundle = std::fs::read_dir(dir)
            .expect("the mod stands")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .find(|name| name.ends_with(".bundle.nova"))
            .expect("the mod has a manifest");
        let manifest = nova_modding::prelude::parse_manifest(
            &std::fs::read(dir.join(&bundle)).expect("the manifest reads"),
        )
        .expect("the manifest parses");
        let data = store::project_of(manifest, |path| std::fs::read(dir.join(path)).ok())
            .expect("the content parses");
        let data = Arc::new(data);
        let id = bundle.trim_end_matches(".bundle.nova").to_string();
        ModProject {
            id: Some(id.clone()),
            namespace: id,
            bundle,
            on_disk: Some(Arc::clone(&data)),
            data,
            seed: None,
        }
    })
    .collect()
}

/// The lines of each file that changed, as `file: old -> new`. A file of another
/// length is one whole failure: this is for edits that replace a value.
fn lines_changed(
    before: &BTreeMap<String, String>,
    after: &BTreeMap<String, String>,
) -> Vec<String> {
    let mut changed = Vec::new();
    for (file, old) in before {
        let new = &after[file];
        let (old, new): (Vec<&str>, Vec<&str>) = (old.lines().collect(), new.lines().collect());
        if old.len() != new.len() {
            let at = old.iter().zip(&new).position(|(a, b)| a != b);
            let first = at.map_or("the end", |at| old[at]);
            changed.push(format!(
                "{file}: {} lines became {}, first at {first:?}",
                old.len(),
                new.len()
            ));
            continue;
        }
        changed.extend(
            old.iter()
                .zip(&new)
                .filter(|(a, b)| a != b)
                .map(|(a, b)| format!("{file}: {a} -> {b}")),
        );
    }
    changed
}

/// Open scenario `id` of `project` on `app`, on a project as it stands on disk.
fn open_scenario(app: &mut App, project: &ModProject, id: &str) {
    let mut project = ModProject {
        data: Arc::clone(&project.data),
        on_disk: project.on_disk.clone(),
        id: project.id.clone(),
        namespace: project.namespace.clone(),
        bundle: project.bundle.clone(),
        seed: None,
    };
    project.edit().open = Some(OpenAsset::scenario(id.to_string()));
    open(app, project);
}

/// `project` with each scenario's spawns moved into a layout handler. The real
/// mods mix spawns with other actions in `OnStart`, so their spawns are script
/// blocks. This puts the same authored spawns where the stage owns them.
fn with_a_layout(project: &ModProject) -> ModProject {
    let mut data = (*project.data).clone();
    for item in data.files.iter_mut().flat_map(|file| &mut file.items) {
        let AssetDraft::Scenario(scenario) = &**item else {
            continue;
        };
        let mut scenario = scenario.clone();
        let mut spawns = Vec::new();
        for event in &mut scenario.events {
            if matches!(event.name, EventConfig::OnStart) && event.filters.is_empty() {
                let (moved, kept) =
                    std::mem::take(&mut event.actions)
                        .into_iter()
                        .partition(|action| {
                            matches!(action, EventActionConfig::SpawnScenarioObject(_))
                        });
                spawns.extend::<Vec<_>>(moved);
                event.actions = kept;
            }
        }
        scenario.events.retain(|event| !event.actions.is_empty());
        scenario.events.insert(
            0,
            ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnStart,
                once: None,
                filters: vec![],
                actions: spawns,
            },
        );
        *item = Arc::new(AssetDraft::Scenario(scenario));
    }
    let data = Arc::new(data);
    ModProject {
        id: project.id.clone(),
        namespace: project.namespace.clone(),
        bundle: project.bundle.clone(),
        on_disk: Some(Arc::clone(&data)),
        data,
        seed: None,
    }
}

/// A hand-written mod is the modder's file. Opening a scenario and making one
/// edit has to write that edit and nothing else: a spawn the editor has no node
/// for stays as authored, and so do its handlers and its designs.
#[test]
fn one_edit_to_a_hand_written_scenario_writes_only_that_edit() {
    let _disk = disk();
    let mut app = project_app();
    let mut scenarios = 0;
    let mods = hand_written_mods();
    let laid_out: Vec<ModProject> = mods.iter().map(with_a_layout).collect();
    for project in mods.iter().chain(&laid_out) {
        let before = written(&project.data);
        let ids: Vec<String> = project
            .data
            .scenarios()
            .map(|scenario| scenario.id.clone())
            .collect();
        for id in ids {
            scenarios += 1;

            open_scenario(&mut app, project, &id);
            lower_open_document(app.world_mut());
            assert_eq!(
                lines_changed(&before, &written(&data(&app))),
                Vec::<String>::new(),
                "{id}: no edit, no change"
            );

            open_scenario(&mut app, project, &id);
            let world = app.world_mut();
            let root = world
                .resource::<EditContext>()
                .scenario()
                .expect("it opened");
            world
                .get_mut::<ScenarioNode>(root)
                .expect("the root holds the settings")
                .description = "One edit".to_string();
            lower_open_document(world);
            let changed = lines_changed(&before, &written(&data(&app)));
            assert_eq!(changed.len(), 1, "{id}: the description only: {changed:#?}");
            assert!(changed[0].contains("One edit"), "{id}: {changed:#?}");
        }
    }
    assert!(scenarios > 5, "every mod brought its scenarios");
}

/// A spawn with no node of its own still stands on the stage and moves. The move
/// is the whole of what changes.
#[test]
fn moving_a_hand_written_spawn_writes_only_its_position() {
    let _disk = disk();
    let mut app = project_app();
    let (mut moved, mut hulls_moved) = (0, 0);
    for project in hand_written_mods().iter().map(with_a_layout) {
        let before = written(&project.data);
        let ids: Vec<String> = project
            .data
            .scenarios()
            .map(|scenario| scenario.id.clone())
            .collect();
        for id in ids {
            open_scenario(&mut app, &project, &id);
            let world = app.world_mut();
            let is_hull = |node: &crate::node::ObjectNode| {
                matches!(
                    node.kind,
                    ScenarioObjectKind::Spaceship(_) | ScenarioObjectKind::Station(_)
                )
            };
            let objects: Vec<(Entity, bool)> = world
                .query::<(Entity, &crate::node::ObjectNode)>()
                .iter(world)
                .map(|(entity, node)| (entity, is_hull(node)))
                .collect();
            let hull = objects.iter().find(|(_, hull)| *hull).or(objects.first());
            let Some(&(object, hull)) = hull else {
                continue;
            };
            moved += 1;
            hulls_moved += usize::from(hull);
            world
                .get_mut::<Transform>(object)
                .expect("an object stands somewhere")
                .translation
                .x += 1.5;
            lower_open_document(world);
            let changed = lines_changed(&before, &written(&data(&app)));
            assert_eq!(changed.len(), 1, "{id}: one coordinate: {changed:#?}");
        }
    }
    assert!(moved > 5, "every mod has objects to move, {moved} did");
    assert!(hulls_moved > 0, "a hull stands as authored and moves");
}

#[test]
fn a_bump_steps_one_part_and_zeroes_the_parts_after_it() {
    assert_eq!(
        bumped("1.2.3", VersionBumpType::Patch).as_deref(),
        Some("1.2.4")
    );
    assert_eq!(
        bumped("1.2.3", VersionBumpType::Minor).as_deref(),
        Some("1.3.0")
    );
    assert_eq!(
        bumped("1.2.3", VersionBumpType::Major).as_deref(),
        Some("2.0.0")
    );
    assert_eq!(
        bumped(" 0.9 ", VersionBumpType::Patch).as_deref(),
        Some("0.9.1"),
        "a missing part reads as 0"
    );
}

#[test]
fn a_version_that_is_not_three_numbers_has_no_bump() {
    for version in ["1.0.0-beta", "1.0.0.0", "1..0", "v1", ""] {
        for bump in VersionBumpType::ALL {
            assert_eq!(bumped(version, bump), None, "{version:?} {bump:?}");
        }
    }
    assert_eq!(
        bumped(&format!("1.0.{}", u64::MAX), VersionBumpType::Patch),
        None
    );
}

#[test]
fn the_package_file_is_the_published_id_and_the_version() {
    assert_eq!(
        package_name("editor_red_run", " 0.1.1"),
        "red-run-0.1.1.zip"
    );
}

#[test]
fn a_size_reads_in_bytes_then_kb_then_mb() {
    assert_eq!(shown_size(512), "512 B");
    assert_eq!(shown_size(1536), "1.5 KB");
    assert_eq!(shown_size(3 * 1024 * 1024), "3.0 MB");
}
