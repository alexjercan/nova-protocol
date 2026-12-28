//! The merge's section gate: every section an enabled bundle carries is
//! validated before anything is published. Invalid base content refuses the
//! load; an invalid mod is quarantined whole, with every enabled mod that
//! depends on it, and the merge goes on without them.
//!
//! The base bundle is the real one under `assets/`; the mods are built in
//! memory, so each test names exactly the authoring mistake it proves.

use std::time::{Duration, Instant};

use bevy::{
    asset::{AssetPlugin, RecursiveDependencyLoadState, UntypedAssetId},
    ecs::system::RunSystemOnce,
    prelude::*,
    state::app::StatesPlugin,
};
use nova_assets::{draft::prelude::AssetDraft, prelude::*};
use nova_events::units::prelude::{Meters, Meters3};
use nova_gameplay::prelude::{AssetRef, GameStates, RecipeDesign, RecipeOutput};
use nova_modding::prelude::{
    BundleAsset, CatalogEntry, ContentAsset, InstalledCatalog, ModEntry, ModMeta, NovaFileAsset,
    NovaModdingPlugin,
};
use nova_scenario::prelude::{
    BaseScenarioObjectConfig, ContentIssues, EventActionConfig, EventConfig, GameScenarios,
    GameShipDesigns, InterfaceFeatureType, ScenarioConfig, ScenarioEventConfig,
    ScenarioObjectConfig, ScenarioObjectKind, ScenarioWorldType, SectionSource, ShipDesign,
    ShipDesignPrototype, ShipDesignSource, SpaceshipConfig, SpaceshipSectionConfig,
};
use nova_ship::prelude::*;

fn headless_app() -> App {
    let mut app = App::new();
    app.add_plugins((
        MinimalPlugins,
        AssetPlugin {
            file_path: "../../assets".to_string(),
            ..default()
        },
    ));
    app.add_plugins(NovaModdingPlugin);
    // The merge reads the game state; this rig is never in a scenario.
    app.add_plugins(StatesPlugin);
    app.init_state::<GameStates>();
    app.init_resource::<DownloadedMods>();
    app.init_resource::<OptionalBundles>();
    app.init_resource::<ModQuarantine>();
    app
}

/// Pump updates until `handle` is recursively loaded, panicking on failure/timeout.
fn wait_recursive_loaded(app: &mut App, server: &AssetServer, handle: UntypedAssetId, what: &str) {
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        app.update();
        match server.get_recursive_dependency_load_state(handle) {
            Some(RecursiveDependencyLoadState::Loaded) => break,
            Some(RecursiveDependencyLoadState::Failed(err)) => panic!("{what} failed: {err}"),
            _ => {}
        }
        assert!(Instant::now() < deadline, "timed out loading {what}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// The shipped catalog's `base` entry, its bundle loaded.
fn shipped_base(app: &mut App) -> CatalogEntry {
    let server = app.world().resource::<AssetServer>().clone();
    let catalog: Handle<InstalledCatalog> = server.load("mods.catalog.nova");
    wait_recursive_loaded(app, &server, catalog.id().untyped(), "the mods catalog");
    app.world()
        .resource::<Assets<InstalledCatalog>>()
        .get(&catalog)
        .expect("catalog loaded")
        .entries
        .iter()
        .find(|entry| entry.decl.base)
        .expect("the catalog declares base")
        .clone()
}

/// One in-memory bundle, cataloged under `id`, its items split into the
/// `.nova` and RON files an author writes.
fn bundle_entry(
    app: &mut App,
    id: &str,
    base: bool,
    dependencies: &[&str],
    items: Vec<AssetDraft>,
) -> CatalogEntry {
    let (nova, ron) = nova_assets::split_bundle_content(items).expect("the fixture content splits");
    let content = app
        .world_mut()
        .resource_mut::<Assets<ContentAsset>>()
        .add(ContentAsset(ron));
    let nova = app
        .world_mut()
        .resource_mut::<Assets<NovaFileAsset>>()
        .add(NovaFileAsset(nova));
    let bundle = app
        .world_mut()
        .resource_mut::<Assets<BundleAsset>>()
        .add(BundleAsset {
            content: vec![content],
            nova_files: vec![nova],
            meta: ModMeta {
                dependencies: dependencies.iter().map(ToString::to_string).collect(),
                ..default()
            },
            new_game_scenario: None,
            training_scenario: None,
            rock_designs: None,
            resources: vec![],
            resource_base: format!("mods/{id}"),
        });
    CatalogEntry {
        decl: ModEntry {
            id: id.to_string(),
            bundle: format!("mods/{id}/{id}.bundle.nova"),
            base,
        },
        bundle: Some(bundle),
    }
}

/// Run the production merge once over `entries` with every entry enabled.
fn merge(app: &mut App, entries: Vec<CatalogEntry>) {
    let enabled = entries.iter().map(|entry| entry.decl.id.clone()).collect();
    let catalog = app
        .world_mut()
        .resource_mut::<Assets<InstalledCatalog>>()
        .add(InstalledCatalog { entries });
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
    app.world_mut().insert_resource(EnabledMods(enabled));
    app.world_mut()
        .run_system_once(nova_assets::register_bundles_for_test)
        .expect("register bundles");
}

/// A mining section with a NaN reach, which the section gate refuses.
fn bad_miner(id: &str) -> AssetDraft {
    AssetDraft::Section(Box::new(SectionConfig {
        base: BaseSectionConfig {
            id: id.to_string(),
            health: 10.0,

            ..default()
        },
        kind: SectionKind::Mining(MiningSectionConfig {
            render_mesh: AssetRef::from("gltf/mining_beam_compact.glb#Scene0".to_string()),
            render_mesh_transform: None,
            pulse_sound: AssetRef::from("sounds/mining_pulse.wav".to_string()),
            refusal_sound: AssetRef::from("sounds/radar_deny.wav".to_string()),
            door_open_sound: AssetRef::from("sounds/mining_door_open.wav".to_string()),
            door_close_sound: AssetRef::from("sounds/mining_door_close.wav".to_string()),
            reach: Meters(f32::NAN),
            pulse_interval_seconds: 1.0,
            carve_radius_cells: 1.5,
        }),
    }))
}

/// A well-formed hull section.
fn hull(id: &str) -> AssetDraft {
    AssetDraft::Section(Box::new(SectionConfig {
        base: BaseSectionConfig {
            id: id.to_string(),
            health: 100.0,

            ..default()
        },
        kind: SectionKind::Hull(HullSectionConfig::default()),
    }))
}

/// A catalog ship built on a hull and one prototype section.
fn ship_on(id: &str, hull_id: &str, section_id: &str) -> AssetDraft {
    let placed = |id: &str, z: f32| SpaceshipSectionConfig {
        id: id.into(),
        position: Vec3::new(0.0, 0.0, z),
        rotation: Quat::IDENTITY,
        source: SectionSource::prototype(id),
    };
    AssetDraft::Ship(ShipDesignPrototype {
        id: id.into(),
        name: id.to_string(),
        design: ShipDesign {
            sections: vec![placed(hull_id, 0.0), placed(section_id, -1.0)],
            ..default()
        },
    })
}

/// A scenario that spawns the catalog ship `ship` on start.
fn scenario_spawning(id: &str, ship: &str) -> AssetDraft {
    AssetDraft::Scenario(ScenarioConfig {
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: Some("start".into()),
            filters: vec![],
            actions: vec![EventActionConfig::SpawnScenarioObject(
                ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: "miner".to_string(),
                        name: "Miner".to_string(),
                        position: Meters3::ZERO,
                        rotation: Quat::IDENTITY,
                    },
                    kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                        design: ShipDesignSource::Prototype {
                            id: ship.into(),
                            section_patches: default(),
                        },
                        ..default()
                    }),
                },
            )],
        }],
        ..ScenarioConfig::new(
            id.to_string(),
            id.to_string(),
            AssetRef::from("dep://base/textures/cubemap.png".to_string()),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    })
}

fn section_ids(app: &App) -> Vec<String> {
    app.world()
        .resource::<GameSections>()
        .iter()
        .map(|section| section.base.id.clone())
        .collect()
}

fn disabled(app: &App) -> Vec<(String, String)> {
    app.world()
        .resource::<ModQuarantine>()
        .disabled
        .iter()
        .map(|m| (m.id.clone(), m.reason.clone()))
        .collect()
}

#[test]
fn an_invalid_unused_base_section_refuses_the_load() {
    let mut app = headless_app();
    let base = bundle_entry(
        &mut app,
        "base",
        true,
        &[],
        vec![hull("base/hull"), bad_miner("base/bad_miner")],
    );
    merge(&mut app, vec![base]);

    let fatal = app
        .world()
        .get_resource::<FatalAssetFailure>()
        .expect("invalid base content refuses the load");
    assert!(
        fatal.detail.contains("base/bad_miner") && !fatal.boot,
        "the refusal names the section: {fatal:?}"
    );
    assert!(
        app.world().get_resource::<GameSections>().is_none(),
        "a refused base publishes no section at all, the valid hull included"
    );
    assert!(
        disabled(&app).is_empty(),
        "base is refused, never quarantined"
    );
}

#[test]
fn an_invalid_unused_mod_section_quarantines_the_whole_mod() {
    let mut app = headless_app();
    let base = shipped_base(&mut app);
    let badmine = bundle_entry(
        &mut app,
        "badmine",
        false,
        &[],
        vec![hull("badmine/badmine_hull"), bad_miner("badmine/bad_miner")],
    );
    merge(&mut app, vec![base, badmine]);

    assert!(app.world().get_resource::<FatalAssetFailure>().is_none());
    let sections = section_ids(&app);
    assert!(
        sections.iter().any(|id| id == "base/mining_beam_section"),
        "base still merges"
    );
    assert!(
        !sections
            .iter()
            .any(|id| id == "badmine/bad_miner" || id == "badmine/badmine_hull"),
        "no section of the refused mod is published, its valid hull included: {sections:?}"
    );
    let disabled = disabled(&app);
    assert_eq!(disabled.len(), 1, "{disabled:?}");
    assert_eq!(disabled[0].0, "badmine");
    assert!(
        disabled[0].1.contains("section 'badmine/bad_miner'"),
        "the reason names the section: {}",
        disabled[0].1
    );
    assert!(!app.world().resource::<EnabledMods>().0.contains("badmine"));
}

#[test]
fn a_recipe_that_keeps_a_part_it_does_not_name_quarantines_the_mod() {
    let mut app = headless_app();
    let base = shipped_base(&mut app);
    let AssetDraft::Section(mut section) = hull("badkeep/badkeep_hull") else {
        unreachable!("`hull` builds a section");
    };
    section.base.strip_keep = Some("base/Frame".into());
    let recipe = AssetDraft::Recipe(RecipeDesign {
        id: "badkeep/assembly".into(),
        inputs: vec![("base/Panel".into(), 1)],
        output: RecipeOutput::Section(section.base.id.clone()),
        duration_secs: None,
    });
    let badkeep = bundle_entry(
        &mut app,
        "badkeep",
        false,
        &[],
        vec![AssetDraft::Section(section), recipe],
    );
    merge(&mut app, vec![base, badkeep]);

    assert!(app.world().get_resource::<FatalAssetFailure>().is_none());
    assert!(!section_ids(&app)
        .iter()
        .any(|id| id == "badkeep/badkeep_hull"));
    let disabled = disabled(&app);
    assert_eq!(disabled.len(), 1, "{disabled:?}");
    assert_eq!(disabled[0].0, "badkeep");
    assert!(
        disabled[0].1.contains("strip_keep 'base/Frame'"),
        "the reason names the kept part: {}",
        disabled[0].1
    );
}

#[test]
fn a_catalog_ship_on_an_invalid_section_leaves_with_its_mod() {
    let mut app = headless_app();
    let base = shipped_base(&mut app);
    let badmine = bundle_entry(
        &mut app,
        "badmine",
        false,
        &[],
        vec![
            hull("badmine/badmine_hull"),
            bad_miner("badmine/bad_miner"),
            ship_on(
                "badmine/bad_mining_ship",
                "badmine/badmine_hull",
                "badmine/bad_miner",
            ),
            scenario_spawning("badmine/bad_mining_run", "badmine/bad_mining_ship"),
        ],
    );
    merge(&mut app, vec![base, badmine]);

    assert!(
        !app.world()
            .resource::<GameShipDesigns>()
            .iter()
            .any(|ship| ship.id.as_str() == "badmine/bad_mining_ship"),
        "the ship leaves with its mod"
    );
    assert!(
        !app.world()
            .resource::<GameScenarios>()
            .contains_key("badmine/bad_mining_run"),
        "no scenario remains to spawn it"
    );
    assert_eq!(disabled(&app).len(), 1);
}

#[test]
fn a_mod_depending_on_a_refused_mod_is_refused_too() {
    let mut app = headless_app();
    let base = shipped_base(&mut app);
    let badmine = bundle_entry(
        &mut app,
        "badmine",
        false,
        &[],
        vec![hull("badmine/badmine_hull"), bad_miner("badmine/bad_miner")],
    );
    // Valid on its own. Its ship names the refused mod's sections, and
    // without them it would resolve to a partial hull.
    let fleet = bundle_entry(
        &mut app,
        "fleet",
        false,
        &["badmine"],
        vec![
            ship_on(
                "fleet/fleet_miner",
                "badmine/badmine_hull",
                "badmine/bad_miner",
            ),
            scenario_spawning("fleet/fleet_run", "fleet/fleet_miner"),
        ],
    );
    // Valid and unrelated: its hull is opened by its own node, as every
    // section a station may build must be.
    let bystander = bundle_entry(
        &mut app,
        "bystander",
        false,
        &[],
        vec![hull("bystander/bystander_hull")],
    );
    merge(&mut app, vec![base, badmine, fleet, bystander]);

    let disabled = disabled(&app);
    assert_eq!(
        disabled
            .iter()
            .map(|(id, _)| id.as_str())
            .collect::<Vec<_>>(),
        vec!["badmine", "fleet"],
        "{disabled:?}"
    );
    assert!(disabled[1].1.contains("badmine/"), "{}", disabled[1].1);
    let enabled = &app.world().resource::<EnabledMods>().0;
    assert!(!enabled.contains("fleet") && enabled.contains("bystander"));
    assert!(!app
        .world()
        .resource::<GameShipDesigns>()
        .iter()
        .any(|ship| ship.id.as_str() == "fleet/fleet_miner"));
    assert!(!app
        .world()
        .resource::<GameScenarios>()
        .contains_key("fleet/fleet_run"));
    assert!(
        section_ids(&app)
            .iter()
            .any(|id| id == "bystander/bystander_hull"),
        "an unrelated mod still merges"
    );
}

/// A catalog ship with one section id repeated twice - refused by the D-T7
/// id-rule gate (`section_id_errors`) before any section prototype is even
/// looked up.
fn ship_with_duplicate_section_id(id: &str, hull: &str) -> AssetDraft {
    let placed = |section_id: &str, z: f32| SpaceshipSectionConfig {
        id: section_id.into(),
        position: Vec3::new(0.0, 0.0, z),
        rotation: Quat::IDENTITY,
        source: SectionSource::prototype(hull),
    };
    AssetDraft::Ship(ShipDesignPrototype {
        id: id.into(),
        name: id.to_string(),
        design: ShipDesign {
            sections: vec![placed("dup", 0.0), placed("dup", -1.0)],
            ..default()
        },
    })
}

/// D-T7 id-rule gate, revision 3: a design's own section ids are checked
/// before anything about it is published, exactly like a section's config.
#[test]
fn a_design_with_a_bad_section_id_is_refused_before_any_registry() {
    // Base: the whole load is refused, the valid hull included.
    let mut app = headless_app();
    let base = bundle_entry(
        &mut app,
        "base",
        true,
        &[],
        vec![
            hull("base/hull"),
            ship_with_duplicate_section_id("base/bad_ship", "base/hull"),
        ],
    );
    merge(&mut app, vec![base]);

    let fatal = app
        .world()
        .get_resource::<FatalAssetFailure>()
        .expect("a base design with a repeated section id refuses the load");
    assert!(
        fatal.detail.contains("base/bad_ship") && !fatal.boot,
        "the refusal names the design: {fatal:?}"
    );
    assert!(
        app.world().get_resource::<GameShipDesigns>().is_none(),
        "a refused base publishes no registry at all"
    );

    // A mod: quarantined whole, its design absent from the registry, and a
    // scenario of another enabled mod that names it gets an UnknownDesign
    // error - the same gap the gate closes, since the catalog never holds a
    // design with a bad section id for the scenario to resolve against.
    let mut app = headless_app();
    let base = shipped_base(&mut app);
    let badship = bundle_entry(
        &mut app,
        "badship",
        false,
        &[],
        vec![
            hull("badship/badship_hull"),
            ship_with_duplicate_section_id("badship/bad_ship", "badship/badship_hull"),
        ],
    );
    let fleet = bundle_entry(
        &mut app,
        "fleet",
        false,
        &[],
        vec![scenario_spawning("fleet/fleet_run", "badship/bad_ship")],
    );
    merge(&mut app, vec![base, badship, fleet]);

    assert!(app.world().get_resource::<FatalAssetFailure>().is_none());
    assert!(
        !app.world()
            .resource::<GameShipDesigns>()
            .iter()
            .any(|ship| ship.id.as_str() == "badship/bad_ship"),
        "the quarantined mod's design is absent from the registry"
    );
    let disabled = disabled(&app);
    assert_eq!(disabled.len(), 1, "{disabled:?}");
    assert_eq!(disabled[0].0, "badship");
    assert!(
        disabled[0].1.contains("badship/bad_ship"),
        "{}",
        disabled[0].1
    );

    let issues = app.world().resource::<ContentIssues>();
    let errors = issues.errors("fleet/fleet_run");
    assert!(
        errors.iter().any(|issue| {
            issue.message.contains("badship/bad_ship")
                && issue.message.contains("unknown ship design")
        }),
        "a scenario naming the quarantined design gets an UnknownDesign error: {errors:?}"
    );
}

#[test]
fn the_shipped_base_content_passes_the_section_gate() {
    let mut app = headless_app();
    let base = shipped_base(&mut app);
    merge(&mut app, vec![base]);

    assert!(app.world().get_resource::<FatalAssetFailure>().is_none());
    assert!(disabled(&app).is_empty(), "{:?}", disabled(&app));
    assert!(section_ids(&app)
        .iter()
        .any(|id| id == "base/mining_beam_section"));
}
