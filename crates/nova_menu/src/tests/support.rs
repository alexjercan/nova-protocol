//! The shared rig for the `nova_menu` tests: an app with the menu plugins, the
//! state helpers (`enter_playing`, `press_escape`, clock/pause readers), and
//! the dummy scenarios and load/unload observers the screens are driven with.

use avian3d::prelude::{Physics, PhysicsTime};
use bevy::{prelude::*, state::app::StatesPlugin};
use bevy_rand::prelude::*;
use nova_assets::{
    mod_cache::InstalledModRecord,
    prelude::{
        DownloadedMod, DownloadedMods, EnabledMods, FetchPortalCatalog, InstallPortalMod,
        ModCatalog, ModInfo, ModMeta, RemoteCatalog, RemoteCatalogState, UninstallPortalMod,
    },
};
use nova_events::prelude::{GeneratedBodyId, Meters3, SectorCoord};
use nova_gameplay::prelude::*;
use nova_input::prelude::RegisterInputActions;
use nova_scenario::prelude::*;
use nova_ship::prelude::{camera_bindings, flight_bindings};
use nova_sound::prelude::*;
use nova_training::prelude::{Lesson, TrainingCatalog};
use nova_ui::theme::{base::base_ui_themes, GameUiThemes};

use crate::{
    mods::{ModEnableCheckbox, ModRow, ModToggle, SelectedModId},
    settings_store::{SettingsStoreAccess, SettingsStorePlugin},
    training_store::{TrainingProgressPlugin, TrainingStoreAccess},
    NovaMenuPlugin,
};

/// Fixture ids: the tests own their registry; production names no scenario ids.
pub(crate) const TEST_START_ID: &str = "story_start";

/// The fixture's declared Basic Training start: not the shipped id, so a test
/// that reaches it read the manifest's start.
pub(crate) const TEST_TRAINING_ID: &str = "drills/basic";
pub(crate) const TEST_BACKDROP_ID: &str = "test_backdrop";
/// The practice range the fixture handbook's lessons hand off to.
pub(crate) const TEST_RANGE_ID: &str = "test_range";
/// The start roles the New Game modal lists, in list order.
pub(crate) const TEST_ROLE_IDS: [&str; 2] = ["test_miner", "test_raider"];

/// The start role catalog the New Game modal lists: [`TEST_ROLE_IDS`], each
/// on a hull the empty ship catalog does not hold.
/// A starting station for a session no generator picked: the tests that
/// insert a session by hand and never stream.
pub(crate) fn fixture_start() -> StartingStation {
    StartingStation {
        id: GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "cluster_1_0_0_station", 0),
        position: Meters3::new(40_000.0, 0.0, 0.0),
        spawn: Meters3::new(41_000.0, 0.0, 0.0),
    }
}

pub(crate) fn dummy_roles() -> GameStartRoles {
    GameStartRoles(
        TEST_ROLE_IDS
            .iter()
            .zip([
                (RoleIconType::Drill, StartRoleDifficultyType::One),
                (RoleIconType::Blades, StartRoleDifficultyType::Three),
            ])
            .map(|(id, (icon, difficulty))| StartRole {
                id: (*id).into(),
                name: id.to_string(),
                icon,
                difficulty,
                about: format!("How {id} plays."),
                hull: format!("{id}_hull").as_str().into(),
                style: format!("{id}_style"),
                kit: StartKit {
                    credits: 1_000,
                    stock: ShipInventoryStock::default(),
                },
                cargo: None,
                goal: RoleGoal {
                    title: "A goal".to_string(),
                    steps: vec![
                        RoleGoalStep {
                            id: "bounties".into(),
                            job: "base/raider_bounty".into(),
                            count: 6,
                        },
                        RoleGoalStep {
                            id: "station".into(),
                            job: "base/first_station".into(),
                            count: 1,
                        },
                    ],
                },
                research_grants: Vec::new(),
                lore: String::new(),
            })
            .collect(),
    )
}

/// A scratch settings store of this test's own, named after `what`.
///
/// Every fixture below passes one to [`SettingsStorePlugin`] instead of moving
/// `NOVA_CONFIG_ROOT`. The env var is process-wide, so a test that repoints it
/// is repointing every test running beside it: that is how a store test holding
/// a 300 percent look sensitivity made an unrelated panel test read one, and
/// why the shared root needed a mutex nobody could be held to. A root passed to
/// the plugin is the fixture's own and races with nothing.
pub(crate) fn scratch_store(what: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("nova_menu_store_{what}_{}", std::process::id()))
}

/// The store every fixture that does not care about persistence reads.
///
/// It has to be SOME explicit root: without one the fixture reads the
/// DEVELOPER's real `settings.ron`, so a keybind saved by playing the game (or
/// by a screenshot run) silently rewrites the table these tests assert on -
/// which is exactly how it was found. Nothing writes it: [`app`] takes the
/// write direction back, so one test's edit never loads into the next test's
/// app.
fn shared_config_root() -> std::path::PathBuf {
    std::env::temp_dir().join("nova_menu_test_config")
}

/// A headless app with just enough for the menu's non-UI wiring: states, the mode
/// resource, and the plugin itself. Tests that enter MainMenu also run the OnEnter
/// systems (setup_menu_ui spawns plain components; the HUD level is a plain resource
/// write), so insert `dummy_scenarios()` first - load_menu_ambience reads GameScenarios.
pub(crate) fn app() -> App {
    let mut app = app_storing_settings_at(shared_config_root());
    // `NovaMenuPlugin` granted the write direction on build. On the SHARED
    // root a write is a leak between tests: Start Basic Training hides the
    // prompt, the exit flush wrote that store the same frame, and the next
    // test's startup load overwrote the setting its arrange step inserted.
    app.insert_resource(SettingsStoreAccess::Read);
    app
}

/// [`app`] with the settings store pointed at a root of the caller's own, for
/// the tests that assert on what reaches the file.
pub(crate) fn app_storing_settings_at(root: impl Into<std::path::PathBuf>) -> App {
    // The rig has no `TaskPoolPlugin` (no `MinimalPlugins`/`DefaultPlugins`),
    // so without this an `AssetServer::load` (the scenario and training
    // cards' images) panics with
    // "the IoTaskPool has not been initialized yet" whenever this is the
    // first test on its thread to reach that call - order-dependent, since
    // the pool is a process-global `OnceLock` another thread's fixture may
    // already have set.
    bevy::tasks::IoTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    // The same for the New Game seed preview, drawn on the worker pool.
    bevy::tasks::AsyncComputeTaskPool::get_or_init(bevy::tasks::TaskPool::default);
    let mut app = App::new();
    // Before `NovaMenuPlugin`, which adds `SettingsStorePlugin::from_env()`
    // only when nothing else has: this is what keeps the fixture off the
    // developer's real store AND off the process env, so `NOVA_CAPTURE=1
    // cargo test` runs the same store these tests assert on.
    app.add_plugins(SettingsStorePlugin {
        access: SettingsStoreAccess::ReadWrite,
        root: Some(root.into()),
    });
    // The same guard for the OTHER store `NovaMenuPlugin` adds. INERT, not
    // rooted: these tests hand the handbook a fixture record (`dummy_progress`)
    // and assert on what it draws, so a store that loaded over it - or wrote a
    // row click into a file the next test run then loaded - would make the
    // fixture whatever the last run happened to do.
    app.add_plugins(TrainingProgressPlugin {
        access: TrainingStoreAccess::Inert,
    });
    app.add_plugins(StatesPlugin);
    // Seeded so the backdrop draw is deterministic across runs.
    app.add_plugins(EntropyPlugin::<WyRand>::with_seed(42u64.to_ne_bytes()));
    app.init_state::<GameStates>();
    app.init_state::<PauseStates>();
    app.init_resource::<GameMode>();
    // Headless: no `InputPlugin`, so the surfaces the rebind capture reads
    // have to be here. A pad is a component, so there is nothing to init for
    // it - a fixture with no pad simply has none connected.
    app.init_resource::<ButtonInput<KeyCode>>();
    app.init_resource::<ButtonInput<MouseButton>>();
    // The base bundle's declared New Game start (register_bundles writes
    // this in production).
    app.insert_resource(NewGameStart(Some(TEST_START_ID.to_string())));
    app.insert_resource(TrainingStart(Some(TEST_TRAINING_ID.to_string())));
    // The handbook's material and a record with some history in it. In
    // production the catalog is merged content (`register_bundles` inserts it
    // too) and the record is the player's, loaded by `TrainingProgressPlugin`;
    // the fixture supplies both so all three row states are on screen at once.
    app.insert_resource(dummy_lessons());
    app.insert_resource(dummy_progress());
    // The theme registry the Settings picker is built from. In production the
    // content merge publishes it (`register_bundles`); a menu-only harness
    // merges no content, and an empty registry would draw a picker with no
    // rows at all.
    app.insert_resource(GameUiThemes(base_ui_themes()));
    // The item catalog the Load list checks each saved world against, and
    // the section packs and styles Create builds the world from to pick the
    // starting station; the content merge publishes them in production.
    app.insert_resource(nova_gameplay::test_support::test_items());
    app.insert_resource(nova_world_base::test_support::fixture_loaded());
    app.insert_resource(nova_world_base::test_support::fixture_styles());
    // The research tree whose root the fixture packs build from; a station
    // drawn for the start holds it.
    app.insert_resource(nova_world_base::test_support::fixture_research());
    // The start roles and ship catalog the New Game modal lists and names
    // hulls from, the cargo tables Create draws traffic stock from, and
    // the recipes Load checks a saved craft job against; the content merge
    // publishes them in production.
    app.insert_resource(dummy_roles());
    app.insert_resource(nova_world_base::test_support::fixture_job_designs());
    app.init_resource::<GameShipDesigns>();
    app.insert_resource(nova_world_base::test_support::fixture_cargo());
    app.insert_resource(nova_world_base::test_support::fixture_cargo_slots());
    app.insert_resource(nova_world_base::test_support::fixture_rocks());
    app.insert_resource(nova_world_base::test_support::fixture_recipes());
    app.insert_resource(nova_gameplay::test_support::test_nova_world());
    app.init_resource::<nova_gameplay::prelude::GameEncounters>();
    // The music catalog Load checks a saved music director against.
    app.init_resource::<nova_scenario::prelude::GameMusicTracks>();
    app.init_resource::<nova_ship::prelude::GameSections>();
    // Headless: no TimePlugin, so provide the clocks the pause systems and the
    // handbook's looping demonstrations touch. Nothing advances them, so a test
    // that wants time to pass moves the clock itself.
    app.insert_resource(Time::<Real>::default());
    app.insert_resource(Time::<Virtual>::default());
    app.insert_resource(Time::<Physics>::default());
    // The freeze ledger the pause and terminal holds are recorded in.
    // `NovaGameplayPlugin` owns it in production; this harness adds no
    // gameplay.
    app.init_resource::<ClockFreeze>();
    // The rig defaults the settings readout renders. In production the owning
    // plugins register these - `SpaceshipPlayerInputPlugin`,
    // `SpaceshipCameraControllerPlugin`, `NovaHudPlugin`, `InterfacePlugin`,
    // `ScenarioLoaderPlugin` - and a menu-only harness adds none of them.
    app.register_input_actions(flight_bindings());
    app.register_input_actions(camera_bindings());
    app.register_input_actions(nova_hud::hud_bindings());
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.register_input_actions(nova_scenario::prelude::scenario_bindings());
    // Before `NovaMenuPlugin`, which inserts the player's own worlds folder
    // when the app has none. A test that saves or lists worlds inserts a
    // scratch folder over this.
    app.insert_resource(crate::world_setup::WorldsRoot(None));
    // The icon masks the New Game role rows and the Load rows draw;
    // `InterfacePlugin` draws them in production. `init_interface_icons`
    // also has a hard `Res<AssetServer>` for the cancel icon, so the rig
    // needs a real `AssetPlugin`, not just the `Image` asset store.
    app.add_plugins(AssetPlugin::default());
    app.init_asset::<Image>();
    // `init_interface_icons` reads the shared item category masks;
    // `AppBuilder` inits them before startup in production.
    app.init_resource::<ItemCategoryIcons>();
    app.add_systems(Startup, nova_interface::prelude::init_interface_icons);
    // The interface and the command modal hold the clocks; `InterfacePlugin`
    // registers the hold in production.
    nova_interface::prelude::add_interface_clock_hold(&mut app);
    app.add_plugins(NovaMenuPlugin);
    app
}

/// Add what lays a UI tree out without a renderer, and the primary window the
/// default UI camera draws to. Call it before the app's first update.
pub(crate) fn add_ui_layout(app: &mut App) {
    use bevy::{image::TextureAtlasLayout, text::TextPlugin, ui::UiPlugin, window::PrimaryWindow};

    app.init_asset::<TextureAtlasLayout>();
    app.add_plugins((
        TransformPlugin,
        bevy::a11y::AccessibilityPlugin,
        bevy::input::InputPlugin,
        bevy::picking::PickingPlugin,
        bevy::picking::InteractionPlugin,
        TextPlugin,
        UiPlugin,
    ));
    app.world_mut().spawn((Window::default(), PrimaryWindow));
}

/// Size every camera as a `width` x `height` window and run the layout. No
/// render plugin sizes a camera in this rig, so the size is written by hand.
pub(crate) fn lay_out(app: &mut App, width: u32, height: u32) {
    use bevy::camera::{ComputedCameraValues, RenderTargetInfo};

    let mut cameras = app.world_mut().query::<&mut Camera>();
    for mut camera in cameras.iter_mut(app.world_mut()) {
        camera.computed = ComputedCameraValues {
            target_info: Some(RenderTargetInfo {
                physical_size: UVec2::new(width, height),
                scale_factor: 1.0,
            }),
            ..default()
        };
    }
    for _ in 0..6 {
        app.update();
    }
}

/// The laid-out box of the node named `name`, in window px.
pub(crate) fn laid_out(app: &mut App, name: &str) -> Rect {
    use bevy::ui::{ComputedNode, UiGlobalTransform};

    let entity = entity_by_name(app, name).unwrap_or_else(|| panic!("no node named {name}"));
    let size = app
        .world()
        .get::<ComputedNode>(entity)
        .unwrap_or_else(|| panic!("{name} is not laid out"))
        .size;
    let centre = app
        .world()
        .get::<UiGlobalTransform>(entity)
        .unwrap_or_else(|| panic!("{name} is not positioned"))
        .translation;
    assert!(size.y > 0.0, "{name} was laid out: {size:?}");
    Rect::from_center_size(centre, size)
}

/// Fail unless `lower` starts `gap` px under the bottom of `upper`. The layout
/// rounds each edge to a whole pixel, so half a pixel is the tolerance.
pub(crate) fn assert_stacked(app: &mut App, upper: &str, lower: &str, gap: f32) {
    let above = laid_out(app, upper);
    let below = laid_out(app, lower);
    let found = below.min.y - above.max.y;
    assert!(
        (found - gap).abs() <= 0.5,
        "{lower} stands {found} px under {upper}, not {gap}"
    );
}

/// Fail unless the node named `inner` stands `inset` px inside `side` of the
/// node named `outer`.
pub(crate) fn assert_inset(app: &mut App, outer: &str, inner: &str, inset: f32, side: InsetSide) {
    let frame = laid_out(app, outer);
    let content = laid_out(app, inner);
    let found = match side {
        InsetSide::Top => content.min.y - frame.min.y,
        InsetSide::Bottom => frame.max.y - content.max.y,
        InsetSide::Left => content.min.x - frame.min.x,
        InsetSide::Right => frame.max.x - content.max.x,
    };
    assert!(
        (found - inset).abs() <= 0.5,
        "{inner} stands {found} px inside the {side:?} side of {outer}, not {inset}"
    );
}

/// The side of a frame an [`assert_inset`] measures from.
#[derive(Clone, Copy, Debug)]
pub(crate) enum InsetSide {
    Top,
    Bottom,
    Left,
    Right,
}

pub(crate) fn enter_playing(app: &mut App) {
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
    app.update();
}

pub(crate) fn press_escape(app: &mut App) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(KeyCode::Escape);
    keys.clear();
    app.update();
}

pub(crate) fn pause_state(app: &App) -> PauseStates {
    *app.world().resource::<State<PauseStates>>().get()
}

pub(crate) fn clocks_paused(app: &App) -> (bool, bool) {
    (
        app.world().resource::<Time<Virtual>>().is_paused(),
        app.world().resource::<Time<Physics>>().is_paused(),
    )
}

#[derive(Resource, Default)]
pub(crate) struct LoadedScenario(pub(crate) Option<String>);

pub(crate) fn observe_load_scenario(app: &mut App) {
    app.init_resource::<LoadedScenario>();
    app.add_observer(
        |load: On<LoadScenario>, mut loaded: ResMut<LoadedScenario>| {
            loaded.0 = Some(load.0.id.clone());
        },
    );
}

pub(crate) fn dummy_scenario(id: &str) -> (String, ScenarioConfig) {
    (
        id.to_string(),
        ScenarioConfig {
            description: "Test".to_string(),
            events: vec![],
            ..ScenarioConfig::new(
                id.to_string(),
                "Test".to_string(),
                AssetRef::default(),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        },
    )
}

pub(crate) fn dummy_backdrop(id: &str) -> (String, ScenarioConfig) {
    let (key, mut config) = dummy_scenario(id);
    config.role = ScenarioRole::Backdrop;
    config.world = ScenarioWorldType::void(&[]);
    (key, config)
}

/// A practice range: what a lesson's `practice` is allowed to name, and what
/// the picker must keep out of its list.
pub(crate) fn dummy_lesson_range(id: &str) -> (String, ScenarioConfig) {
    let (key, mut config) = dummy_scenario(id);
    config.role = ScenarioRole::Lesson;
    (key, config)
}

/// The New Game start: a chapter whose world takes the typed seed, as the base
/// `new_game_scenario` must. Create and Load insert the session it needs.
pub(crate) fn dummy_start(id: &str) -> (String, ScenarioConfig) {
    let (key, mut config) = dummy_scenario(id);
    config.world = ScenarioWorldType::Generated(GeneratedWorldConfig {
        seed: None,
        bounds: None,
        extent: WorldExtentType::Unbounded,
        interface: InterfaceFeatureType::ALL.to_vec(),
    });
    (key, config)
}

pub(crate) fn dummy_scenarios() -> GameScenarios {
    GameScenarios(bevy::platform::collections::HashMap::from([
        dummy_start(TEST_START_ID),
        dummy_backdrop(TEST_BACKDROP_ID),
        dummy_lesson_range(TEST_RANGE_ID),
    ]))
}

/// A record with some history in it, so the handbook draws all three row
/// states at once.
///
/// A FIXTURE against the ids [`dummy_lessons`] carries, not a record any player
/// ever had. The shipped game loads the player's own through
/// `TrainingProgressPlugin`.
pub(crate) fn dummy_progress() -> nova_training::prelude::TrainingProgress {
    nova_training::prelude::TrainingProgress::seeded(
        ["start_hud".to_string(), "flight_momentum".to_string()],
        ["start_welcome".to_string()],
    )
}

/// The handbook the menu tests draw.
///
/// A FIXTURE, not the shipped catalog: the screen's job is to draw whatever
/// content hands it, so this is one lesson of every shape the layout has to
/// hold - both media forms, a lesson with binding chips and one without, a
/// lesson with somewhere to fly and one without - across all six categories,
/// with the ids [`dummy_progress`] seeds. Asserting against the shipped lessons
/// would turn a copy edit into a menu test failure.
pub(crate) fn dummy_lessons() -> TrainingCatalog {
    use nova_training::prelude::{LessonCategory::*, LessonMedia};

    let still = |alt: &str| LessonMedia::Image {
        image: AssetRef::from(format!("self://training/{alt}.png")),
        alt: alt.to_string(),
    };
    let looping = |alt: &str| LessonMedia::Loop {
        sheet: AssetRef::from(format!("self://training/{alt}.png")),
        columns: 4,
        rows: 3,
        frames: 12,
        frames_per_second: 12.0,
        alt: alt.to_string(),
    };
    let lesson = |id: &str,
                  category,
                  order,
                  title: &str,
                  media,
                  actions: &[&str],
                  practice: Option<&str>| Lesson {
        id: id.to_string(),
        category,
        order,
        title: title.to_string(),
        media,
        body: "A short body, the length the box is built for.".to_string(),
        actions: actions.iter().map(|a| (*a).to_string()).collect(),
        wiki_path: format!("wiki/{id}#a-heading-on-it"),
        practice: practice.map(str::to_string),
        proven_by: vec![],
        field_notes: vec![],
    };

    let mut lessons = vec![
        lesson(
            "start_welcome",
            StartHere,
            10,
            "Welcome",
            still("welcome"),
            &[],
            None,
        ),
        lesson(
            "start_hud",
            StartHere,
            20,
            "The HUD",
            still("hud"),
            &["main_drive"],
            None,
        ),
        lesson(
            "flight_momentum",
            BasicFlight,
            10,
            "Momentum",
            looping("momentum"),
            &["main_drive"],
            Some(TEST_RANGE_ID),
        ),
        lesson(
            "combat_turrets",
            Combat,
            10,
            "Turret arcs",
            looping("turrets"),
            &[],
            Some(TEST_RANGE_ID),
        ),
        lesson(
            "build_mass",
            Shipbuilding,
            10,
            "Mass",
            still("mass"),
            &[],
            None,
        ),
        lesson(
            "interface_open",
            Hull,
            10,
            "The interface",
            looping("interface"),
            &["interface_toggle"],
            None,
        ),
        lesson(
            "advanced_mods",
            Settings,
            10,
            "Mods",
            still("mods"),
            &[],
            None,
        ),
    ];
    // Exactly ONE fixture lesson carries a field note, which makes the corner's
    // note card deterministic: whatever the rotation rolls, this is the only
    // note there is to pick.
    for lesson in &mut lessons {
        if lesson.id == FIXTURE_NOTE_LESSON {
            lesson.field_notes = vec![FIXTURE_NOTE.to_string()];
        }
    }
    TrainingCatalog::new(lessons)
}

/// The one fixture lesson with a field note, and the note itself.
///
/// `build_mass` on purpose: [`dummy_progress`] has no history for it, so
/// opening the lesson from the card is what moves it to Viewed.
pub(crate) const FIXTURE_NOTE_LESSON: &str = "build_mass";
pub(crate) const FIXTURE_NOTE: &str = "A heavier hull turns slower.";

#[derive(Resource, Default)]
pub(crate) struct Unloaded(pub(crate) bool);

pub(crate) fn observe_unload_scenario(app: &mut App) {
    app.init_resource::<Unloaded>();
    app.add_observer(|_: On<UnloadScenario>, mut unloaded: ResMut<Unloaded>| {
        unloaded.0 = true;
    });
}

/// Count of UI cues played, standing in for "sounds heard".
#[derive(Resource, Default)]
pub(crate) struct PlayedCues(pub(crate) usize);

/// Every cue played since the last [`take_cues`], as bank handles. The count in
/// [`PlayedCues`] answers "was there a sound"; this answers "which one", which
/// is what a test of a cue PAIR (click against back, complete against fail) has
/// to be able to say.
#[derive(Resource, Default)]
pub(crate) struct PlayedHandles(pub(crate) Vec<Handle<AudioSource>>);

/// A headless app with a loaded [`SoundBank`] and a `PlaySound` counter, on
/// MinimalPlugins so the AssetPlugin task pools exist.
pub(crate) fn cue_app() -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.init_asset::<AudioSource>();
    app.insert_resource(SoundBank::load(
        app.world().resource::<AssetServer>(),
        UI_SFX_FILES,
    ));
    app.init_resource::<PlayedCues>();
    app.init_resource::<PlayedHandles>();
    app.add_observer(
        |play: On<PlaySound>, mut cues: ResMut<PlayedCues>, mut played: ResMut<PlayedHandles>| {
            cues.0 += 1;
            played.0.push(play.sound.clone());
        },
    );
    app
}

/// Drain the cues played so far, as [`UiSfx`] keys. Unknown handles come back
/// as `None`, which is itself an assertable failure.
pub(crate) fn take_cues(app: &mut App) -> Vec<Option<UiSfx>> {
    let played = std::mem::take(&mut app.world_mut().resource_mut::<PlayedHandles>().0);
    let bank = app.world().resource::<SoundBank<UiSfx>>();
    played
        .iter()
        .map(|handle| {
            UI_SFX_FILES
                .iter()
                .map(|(key, _)| *key)
                .find(|key| bank.get(*key) == *handle)
        })
        .collect()
}

/// Entity lookup by Name, shared by the pause- and outcome-overlay tests.
pub(crate) fn find_named(app: &mut App, name: &str) -> Option<Entity> {
    let mut q = app.world_mut().query::<(Entity, &Name)>();
    q.iter(app.world())
        .find(|(_, n)| n.as_str() == name)
        .map(|(e, _)| e)
}

/// Every Text value currently in the world, for banner/label asserts.
pub(crate) fn all_text(app: &mut App) -> Vec<String> {
    let mut q = app.world_mut().query::<&Text>();
    q.iter(app.world()).map(|t| t.0.clone()).collect()
}

/// A menu rig with the outcome plumbing the real app gets from the
/// scenario loader: the CurrentOutcome + NovaEventWorld resources.
pub(crate) fn app_with_outcome() -> App {
    let mut app = app();
    app.insert_resource(dummy_scenarios());
    app.init_resource::<CurrentOutcome>();
    app.init_resource::<NovaEventWorld>();
    app
}

/// Simulate the backdrop's own `SetCamera` landing: pin the scripted pose
/// on the scenario camera, exactly what the action inserts (the reference
/// backdrop pose (0, 900, 3000) m looking at the origin), plus the transform
/// the scenario loader derives from it - this rig has the menu plugin and not
/// the loader, so nothing here would derive it.
pub(crate) fn script_backdrop_pose(app: &mut App, camera: Entity) {
    let pose = ScriptedCameraPose {
        position: Meters3::new(0.0, 900.0, 3000.0),
        look_at: Meters3::ZERO,
    };
    app.world_mut()
        .entity_mut(camera)
        .insert((pose, ScriptedCameraTransform::of(&pose)));
}

/// A menu app with a two-mod catalog (locked base + toggleable demo, both
/// with full bundle meta), entered into MainMenu and updated once so the
/// mods screen's refresh systems have populated the list and details pane.
pub(crate) fn mods_app() -> App {
    dress_as_mods_app(app())
}

/// [`mods_app`] with the settings store pointed at a root of the caller's own;
/// see [`app_storing_settings_at`].
pub(crate) fn mods_app_storing_settings_at(root: impl Into<std::path::PathBuf>) -> App {
    dress_as_mods_app(app_storing_settings_at(root))
}

fn dress_as_mods_app(mut app: App) -> App {
    app.insert_resource(dummy_scenarios());
    app.insert_resource(ModCatalog(vec![
        ModInfo {
            id: "base".to_string(),
            base: true,
            meta: ModMeta {
                name: "Base Game".to_string(),
                description: "The core Nova Protocol content.".to_string(),
                author: "Nova".to_string(),
                version: "1.0.0".to_string(),
                ..Default::default()
            },
        },
        ModInfo {
            id: "demo".to_string(),
            base: false,
            meta: ModMeta {
                name: "Demo Mod".to_string(),
                description: "A demo mod for testing.".to_string(),
                author: "Alice".to_string(),
                version: "0.2.0".to_string(),
                dependencies: vec!["base".to_string()],
                ..Default::default()
            },
        },
    ]));
    app.insert_resource(EnabledMods(["base".to_string()].into_iter().collect()));
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::MainMenu);
    app.update();
    app
}

pub(crate) fn entity_by_name(app: &mut App, name: &str) -> Option<Entity> {
    let mut q = app.world_mut().query::<(Entity, &Name)>();
    q.iter(app.world())
        .find(|(_, n)| n.as_str() == name)
        .map(|(e, _)| e)
}

pub(crate) fn all_texts(app: &mut App) -> Vec<String> {
    // A message is laid out in runs under its text, by a system of the HUD.
    let mut q = app
        .world_mut()
        .query::<(&Text, Option<&nova_hud::prelude::MessageText>)>();
    q.iter(app.world())
        .map(|(text, message)| message.map_or(&text.0, |message| &message.text).clone())
        .collect()
}

pub(crate) fn mod_row(app: &mut App, id: &str) -> Option<Entity> {
    let mut q = app.world_mut().query::<(Entity, &ModRow)>();
    q.iter(app.world())
        .find(|(_, r)| r.id == id)
        .map(|(e, _)| e)
}

pub(crate) fn checkbox_of(app: &mut App, id: &str) -> Option<Entity> {
    let mut q = app
        .world_mut()
        .query_filtered::<(Entity, &ModToggle), With<ModEnableCheckbox>>();
    q.iter(app.world())
        .find(|(_, t)| t.id == id)
        .map(|(e, _)| e)
}

/// The single Text child's content (a themed button label).
/// The first `Text` in the subtree, in child order. Handles a direct text
/// child (a campaign header) and a nested one (a `list_row`
/// whose name lives in an inner column). NOTE: assumes non-`.block()`
/// buttons - a block button's first child is the `> ` cursor span, so this
/// would return that, not the label. All buttons it inspects are plain.
pub(crate) fn label_of(app: &App, entity: Entity) -> String {
    fn first_text(app: &App, entity: Entity) -> Option<String> {
        if let Some(text) = app.world().get::<Text>(entity) {
            return Some(text.0.clone());
        }
        let kids: Vec<Entity> = app
            .world()
            .get::<Children>(entity)
            .map(|c| c.iter().collect())
            .unwrap_or_default();
        kids.into_iter().find_map(|child| first_text(app, child))
    }
    first_text(app, entity).expect("a Text somewhere in the subtree")
}

pub(crate) fn selected_mod(app: &App) -> Option<String> {
    app.world().resource::<SelectedModId>().0.clone()
}

/// Every portal trigger the menu can fire, captured with its id (and, for
/// the catalog fetch, whether the state was Idle at trigger time - the
/// retry's force-reset ordering).
#[derive(Resource, Default)]
pub(crate) struct PortalCaptures {
    pub(crate) installs: Vec<String>,
    pub(crate) uninstalls: Vec<String>,
    pub(crate) fetches: usize,
    pub(crate) fetch_seen_idle: bool,
}

pub(crate) fn observe_portal_events(app: &mut App) {
    app.init_resource::<PortalCaptures>();
    app.add_observer(|e: On<InstallPortalMod>, mut cap: ResMut<PortalCaptures>| {
        cap.installs.push(e.id.clone());
    });
    app.add_observer(
        |e: On<UninstallPortalMod>, mut cap: ResMut<PortalCaptures>| {
            cap.uninstalls.push(e.id.clone());
        },
    );
    app.add_observer(
        |_: On<FetchPortalCatalog>,
         remote: Option<Res<RemoteCatalog>>,
         mut cap: ResMut<PortalCaptures>| {
            cap.fetches += 1;
            cap.fetch_seen_idle =
                remote.is_some_and(|r| matches!(r.state, RemoteCatalogState::Idle));
        },
    );
}

pub(crate) fn downloaded_set(records: &[(&str, &str)]) -> DownloadedMods {
    DownloadedMods(
        records
            .iter()
            .map(|(id, version)| DownloadedMod {
                record: InstalledModRecord {
                    namespace: None,
                    id: id.to_string(),
                    version: version.to_string(),
                    bundle: format!("{id}.bundle.ron"),
                },
                bundle: Handle::default(),
            })
            .collect(),
    )
}
