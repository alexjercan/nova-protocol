//! The scenario/campaign registry and the RON-authored config types it holds.
//!
//! Owns what a scenario IS on disk ([`ScenarioConfig`], [`CampaignConfig`]),
//! which ones are loaded ([`GameScenarios`], [`GameCampaigns`]), the lint
//! issues found in them, and the run lifecycle in the `clock`, `lifecycle` and
//! `trackers` submodules.
//!
//! Touch this module when changing the authored scenario schema or how a run
//! starts, ticks and ends.

/// Scenario loader plugin and related types
use bevy::{
    platform::collections::{HashMap, HashSet},
    prelude::*,
};
use bevy_enhanced_input::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_input::prelude::*;
use nova_ship::prelude::*;

use crate::prelude::*;

mod bridges;
/// The scripted-camera layer: who owns the scenario camera while a script does.
mod camera;
mod clock;
#[cfg(test)]
mod fixtures;
/// The load gate: what holds the world still while a scenario is built.
pub mod gate;
mod lifecycle;
/// The scenario's glTF warm-up: resolved at load, held for the run.
pub mod preload;
pub(crate) mod trackers;
mod wake;

pub(crate) use bridges::{register_bridged_events, register_interface_opened};
use camera::register_scripted_camera;
pub(crate) use camera::{saved_camera_shot, ResumedCameraShot, ScriptedCameraCut};
pub use camera::{
    CameraEasing, CameraOffsetFrame, SavedCameraAnchor, SavedCameraBlend, SavedCameraLookAt,
    SavedCameraShot, ScriptedCameraAnchor, ScriptedCameraBlend, ScriptedCameraLookAt,
    ScriptedCameraPose, ScriptedCameraTransform, CAMERA_SHOT_RESUME_SECONDS_MAX,
};
use clock::register_clock_and_pulse;
#[cfg(any(test, feature = "test-support"))]
pub(crate) use clock::tick_scenario_timers;
use gate::register_scenario_load_gate;
use lifecycle::{
    configure_scenario_gating, free_the_scenario_camera, on_load_scenario, on_next_input,
    on_player_spaceship_destroyed, on_player_spaceship_spawned, rebuild_scenario_input_on_rebind,
    register_scenario_scoping, scenario_bindings, unload_scenario, ScenarioInputMarker,
};
#[cfg(any(test, feature = "test-support"))]
pub(crate) use lifecycle::{open_scenario_run, spawn_scenario_handlers};
pub use lifecycle::{ScenarioCameraMarker, ScenarioFreeCamera};
use preload::register_scenario_preload;
pub use trackers::{
    echo_restored_dock, echo_restored_locks, freeze_orbit_echo, thaw_orbit_echo, FrozenOrbitEcho,
    ORBIT_LAP_GRACE_SECS,
};
use trackers::{
    track_component_lock, track_dock_helm, track_docking_transitions, track_orbit_transitions,
    track_player_autopilot, track_player_locks, track_ship_inventory_reports,
    track_ship_order_reports, HelmEcho,
};
pub(crate) use trackers::{ComponentLockEcho, DockEcho, LockEcho, OrbitEcho};
pub(crate) use wake::{configure_scenario_shape, WakeProfile};

/// The player pressed scenario advance on an outcome without a queued switch.
#[derive(Event)]
pub struct AdvanceUnqueuedOutcome;

/// Glob-import surface: `use nova_scenario::loader::prelude::*` brings the
/// scenario registry resources, load/unload triggers, and markers into scope.
pub mod prelude {
    // Re-exported, not owned: the capability travels with `EntityId` in
    // `nova_events` so `nova_ship` can filter on it too, and it stays beside
    // `ScenarioScopedMarker` here because the two are read as a pair.
    pub use nova_events::prelude::ScenarioAddressableMarker;
    // Re-exported, not owned: a generated world's `extent` is one, and the
    // type lives in `nova_events` beside `SectorCoord` for the generator and
    // the chart.
    pub use nova_events::prelude::WorldExtentType;
    // Re-exported, not owned: a void world's `interface` list names these
    // ids, and the type lives in `nova_gameplay` for the HUD and ship crates.
    pub use nova_gameplay::prelude::InterfaceFeatureType;

    pub use super::{
        bridges::{
            ControlSwitched, FleetOrdered, HullRefurbished, ResearchCompleted, StationOrdered,
        },
        echo_restored_dock, echo_restored_locks, freeze_orbit_echo,
        gate::prelude::*,
        lifecycle::scenario_bindings,
        preload::prelude::*,
        scenario_is_live, thaw_orbit_echo, AdvanceUnqueuedOutcome, CameraEasing, CameraOffsetFrame,
        CampaignConfig, CampaignId, ContentIssues, CurrentScenario, FrozenOrbitEcho, GameCampaigns,
        GameScenarios, GeneratedWorldConfig, GlobalEventHandler, GlobalEventHandlers,
        LaunchAdmission, LoadScenario, NewGameStart, RuntimeScenarioSystems, SavedCameraAnchor,
        SavedCameraBlend, SavedCameraLookAt, SavedCameraShot, ScenarioBoundsConfig,
        ScenarioCameraMarker, ScenarioConfig, ScenarioEventConfig, ScenarioFreeCamera, ScenarioId,
        ScenarioLoaded, ScenarioLoaderPlugin, ScenarioPulseSystems, ScenarioRole,
        ScenarioScopedMarker, ScenarioStartFailure, ScenarioStartFailureReport, ScenarioWorldType,
        ScriptedCameraAnchor, ScriptedCameraBlend, ScriptedCameraLookAt, ScriptedCameraPose,
        ScriptedCameraTransform, TrainingStart, UnloadScenario, VoidWorldConfig, BOUNDS_AREA_ID,
        CAMERA_SHOT_RESUME_SECONDS_MAX, ORBIT_LAP_GRACE_SECS,
    };
}

/// Type alias for Scenario ID
pub type ScenarioId = String;

/// The dispatched `world` handlers that run only in session-seeded scenarios.
///
/// `nova_assets` publishes these with the compiled `.nova` catalog. Each
/// session run builds the entries [`SpentGlobalHandlers`] does not list.
#[derive(Resource, Clone, Debug, Default)]
pub struct GlobalEventHandlers(pub Vec<GlobalEventHandler>);

/// One dispatched global handler.
#[derive(Clone, Debug)]
pub struct GlobalEventHandler {
    /// The handler, lowered with the scenario lowering. A `once` handler's
    /// id is the key its spent record is saved under.
    pub config: ScenarioEventConfig,
}

/// Type alias for Campaign ID (the stable key of a [`CampaignConfig`]).
pub type CampaignId = String;

/// The collection of available game scenarios
#[derive(Resource, Clone, Debug, Deref, DerefMut, Default)]
pub struct GameScenarios(pub HashMap<ScenarioId, ScenarioConfig>);

/// Ordering handle for anything that writes a scenario into [`GameScenarios`]
/// at load with no content file behind it.
///
/// The bundle merge publishes the installed catalog; a probe range building its
/// fixture in Rust publishes what no mod on disk should have to carry. Both
/// land in the same `OnEnter(GameAssetsStates::Loaded)` transition as
/// `nova_core`'s `--scenario` membership check, which runs AFTER this set so it
/// cannot refuse an id that is about to exist.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct RuntimeScenarioSystems;

/// The scenario clock, the entity query sample, the sequence driver, the
/// timers and the `OnUpdate` pulse: one chain in `Update`.
///
/// The ordering handle for a query sampler that lives above this crate.
/// `nova_world` publishes the current sector `.before(ScenarioPulseSystems)`,
/// so a step, a timer handler and the pulse of a frame read that frame's
/// sector.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ScenarioPulseSystems;

/// The collection of available campaigns, keyed by campaign id.
///
/// A campaign owns the ORDERED list of its member scenario ids (see
/// [`CampaignConfig`]); this registry is the single source of truth the
/// Scenarios picker reads to render collapsible campaign groups and to launch
/// any member. Written by the bundle merge from the merged `ContentDeclarationType::Campaign`
/// items, mirroring [`GameScenarios`].
#[derive(Resource, Clone, Debug, Deref, DerefMut, Default)]
pub struct GameCampaigns(pub HashMap<CampaignId, CampaignConfig>);

impl GameCampaigns {
    /// The campaign that lists `scenario`. The lowest id wins if a mod lists it
    /// in a second one.
    pub fn of_scenario(&self, scenario: &str) -> Option<&CampaignConfig> {
        self.values()
            .filter(|campaign| campaign.scenarios.iter().any(|id| id == scenario))
            .min_by(|a, b| a.id.cmp(&b.id))
    }
}

/// The scenario New Game launches, declared by the BASE bundle's manifest
/// (`new_game_scenario` in `base.bundle.nova`) and written by the bundle merge.
/// Deliberately NOT a scenario flag and NOT overlayable: only the catalog entry
/// marked `base: true` is honored, so a non-base mod can never redirect what
/// New Game starts (mods add PICKER entries and `role: Backdrop` scenarios
/// instead). `None` when base declares nothing; the menu then falls back to the
/// first listed scenario.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct NewGameStart(pub Option<ScenarioId>);

/// The scenario the first-launch card starts, declared by the base bundle's manifest
/// (`training_scenario` in `base.bundle.nova`) and written by the bundle merge.
/// Honored only from the base bundle, like [`NewGameStart`]. `None` when base
/// declares nothing; the menu then offers no first mission.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct TrainingStart(pub Option<ScenarioId>);

/// Lint findings per registered scenario, written by the bundle merge against
/// the MERGED registries - the runtime half of the content gate
/// (`nova_scenario::lint` is the shared core). Keyed by scenario id; scenarios
/// without findings have no entry. Error-level findings make `on_load_scenario`
/// REFUSE the load.
#[derive(Resource, Clone, Debug, Default)]
pub struct ContentIssues(pub HashMap<ScenarioId, Vec<LintIssue>>);

impl ContentIssues {
    /// The Error-level findings for `id` (empty = startable).
    pub fn errors(&self, id: &str) -> Vec<&LintIssue> {
        self.0
            .get(id)
            .map(|issues| {
                issues
                    .iter()
                    .filter(|i| i.severity == LintSeverity::Error)
                    .collect()
            })
            .unwrap_or_default()
    }
}

/// Set when a scenario REFUSED to start (Error-level content issues): the
/// Wesnoth-style player-facing report ("Failed to start 'X': ..."), rendered
/// by the menu's FAILED TO START overlay. Cleared on menu entry.
#[derive(Resource, Clone, Debug, Default)]
pub struct ScenarioStartFailure(pub Option<ScenarioStartFailureReport>);

/// What the failure overlay shows: the scenario's display name and one line
/// per Error-level finding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScenarioStartFailureReport {
    /// The scenario's display name, shown in the overlay title.
    pub scenario_name: String,
    /// One line per Error-level finding that refused the start.
    pub messages: Vec<String>,
}

/// A campaign: a named, ORDERED sequence of member scenario ids.
///
/// A campaign is a first-class content entity (`ContentDeclarationType::Campaign`, in
/// nova_modding) that owns its full membership - the single source of truth for
/// which scenarios belong to it and in what order. Membership is the explicit
/// `scenarios` list, so the order is unambiguous (the Vec order) and a chapter
/// reached in play via `NextScenario` chaining is LISTED for replay simply by
/// naming its id here. This replaces the interim per-scenario
/// `campaign` metadata: the picker groups and launches from this mapping
/// instead of reconstructing groups by parsing per-scenario display names.
///
/// `id` is the stable key (e.g. `"nova_protocol"`); `name` is the DISPLAY name
/// (e.g. `"Nova Protocol"`); `scenarios` are member scenario ids in play order.
/// Use a `campaign { ... }` declaration in a .nova content file.
/// Every member must be a player-launchable chapter.
#[derive(Clone, Debug, Default, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CampaignConfig {
    /// The stable campaign key, e.g. `"nova_protocol"`.
    pub id: CampaignId,
    /// The campaign's display name, e.g. `"Nova Protocol"`.
    pub name: String,
    /// The member scenario ids, in play order (chapter 1, 2, 3, ...). Every
    /// member is also an ordinary picker row; the campaign header groups them
    /// in this order. A non-[`Chapter`](ScenarioRole::Chapter) scenario is not
    /// launchable content and
    /// is refused here by lint.
    pub scenarios: Vec<ScenarioId>,
}

/// What a scenario IS, and therefore where the game offers it.
///
/// ONE field rather than a flag per surface. The roles are mutually exclusive -
/// scenery is not a chapter and a lesson's range is neither - so a scenario
/// cannot declare two of them, and the picker, the menu ambience and the
/// handbook all filter on the same answer instead of on a growing row of
/// bools.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ScenarioRole {
    /// A flight the player launches: a Scenarios picker row, and the only role
    /// a campaign may list. The DEFAULT, so a scenario that says nothing about
    /// itself is offered rather than hidden.
    #[default]
    Chapter,
    /// Scenery behind the main menu. The menu collects every registered
    /// scenario with this role and plays them in a shuffled rotation, so
    /// several ambience scenes can ship and mods can add their own.
    ///
    /// A backdrop POSES ITS OWN CAMERA: it must author a `SetCamera` action
    /// (lint makes a poseless backdrop an Error, and erroring backdrops are
    /// filtered out of the menu draw - the menu derives no pose of its own).
    ///
    /// A backdrop REPORTS ITS ACT FINISHED with `BackdropDone` and never names
    /// a successor: the menu picks what plays next. Lint makes a backdrop
    /// without `BackdropDone`, or with a `NextScenario`, an Error.
    Backdrop,
    /// The focused range a training lesson hands off to. One thing to practise,
    /// reached from that lesson's Practice action rather than browsed for, so
    /// the picker renders no row for one.
    ///
    /// A lesson's `practice` must name a scenario with THIS role. That is the
    /// whole enforcement of "a practice range is purpose-built": without it a
    /// lesson could hand the player the campaign start and call it practice.
    Lesson,
}

impl ScenarioRole {
    /// Whether this scenario is menu scenery.
    pub fn is_backdrop(self) -> bool {
        matches!(self, ScenarioRole::Backdrop)
    }

    /// Whether this scenario is a lesson's practice range.
    pub fn is_lesson(self) -> bool {
        matches!(self, ScenarioRole::Lesson)
    }
}

/// Which world a scenario runs on. ONE field, independent of `role`: a
/// chapter, a backdrop or a lesson may sit on a generated world or on none.
///
/// Required, with no default: the world type also sets the interface
/// features the run shows ([`ScenarioWorldType::interface_features`]).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ScenarioWorldType {
    /// No streamed world: the scenario's authored objects are the whole scene.
    /// Every shipped chapter, backdrop and lesson today.
    Void(VoidWorldConfig),
    /// The base generator streams sectors around the one player ship the
    /// scenario spawns in `OnStart`.
    Generated(GeneratedWorldConfig),
}

impl ScenarioWorldType {
    /// A void world that shows `interface`.
    pub fn void(interface: &[InterfaceFeatureType]) -> Self {
        Self::Void(VoidWorldConfig {
            interface: interface.to_vec(),
        })
    }

    /// Whether the scenario runs on a streamed world.
    pub fn is_generated(&self) -> bool {
        matches!(self, ScenarioWorldType::Generated(_))
    }

    /// Whether the scenario takes its seed from the New Game session: a
    /// generated world with no fixed seed. Only New Game and Load may start
    /// one, so the picker renders no row for it and a campaign may not list it.
    pub fn needs_session(&self) -> bool {
        matches!(
            self,
            ScenarioWorldType::Generated(GeneratedWorldConfig { seed: None, .. })
        )
    }

    /// The seed the scenario carries itself, if it is a generated world with
    /// one.
    pub fn fixed_seed(&self) -> Option<u32> {
        match self {
            ScenarioWorldType::Generated(config) => config.seed,
            ScenarioWorldType::Void(_) => None,
        }
    }

    /// The interface features the scenario lists.
    pub fn interface(&self) -> &[InterfaceFeatureType] {
        match self {
            ScenarioWorldType::Void(config) => &config.interface,
            ScenarioWorldType::Generated(config) => &config.interface,
        }
    }

    /// The interface features the run shows.
    pub fn interface_features(&self) -> InterfaceFeatures {
        InterfaceFeatures::from_list(self.interface())
    }
}

/// A void world's shape, as the scenario declares it.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct VoidWorldConfig {
    /// The interface features the run shows. Lint allows only
    /// [`InterfaceFeatureType::VOID_WORLD`], each once, Map in any non-empty
    /// list, Craft only with Inventory, and none on a backdrop. `[]` shows no
    /// interface: TAB does nothing.
    pub interface: Vec<InterfaceFeatureType>,
}

/// A generated world's shape, as the scenario declares it.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct GeneratedWorldConfig {
    /// The cargo table rolled for fresh-sector loot. When absent, the
    /// generator adds no loose cargo.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub loot_table: Option<CargoDesignId>,
    /// `None`: the seed the player typed on New Game, carried by the world
    /// session; only New Game and Load may start such a scenario. `Some`: a
    /// fixed seed, so the scenario is one the picker may launch with no
    /// session, and it never saves.
    pub seed: Option<u32>,
    /// A sphere the player is meant to stay in. `None`: no sensor, so leaving
    /// any place ends nothing.
    pub bounds: Option<ScenarioBoundsConfig>,
    /// Which cells the generator fills; every other cell streams empty.
    /// Required. Lint and the start gate refuse a faulty list
    /// ([`WorldExtentType::faults`]) and a `Sectors` list on a world with no
    /// fixed seed: only the open world saves, and it is `Unbounded`.
    pub extent: WorldExtentType,
    /// The interface features the run shows, by the rules of
    /// [`VoidWorldConfig::interface`] but from every
    /// [`InterfaceFeatureType`]. The open world lists them all.
    pub interface: Vec<InterfaceFeatureType>,
}

/// The scenario `EntityId` of the area a generated world's `bounds` block
/// spawns at load, so `OnEnter`/`OnExit` report it and a handler filters on it
/// like any authored area. A handler may not spawn its own object under it.
pub const BOUNDS_AREA_ID: &str = "bounds";

/// The sphere a bounded generated world keeps the player in. The loader
/// spawns it as the scenario area [`BOUNDS_AREA_ID`] through the same path as
/// `CreateScenarioArea`; nothing else reads it. The world keeps streaming
/// sectors past the edge: leaving is only what the authored `OnExit` does.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ScenarioBoundsConfig {
    /// Sphere centre in metres, world space, like `ScenarioAreaConfig`.
    pub position: Meters3,
    /// Sphere radius in metres. Lint refuses one past the active window's half
    /// edge (`nova_world_base::OPEN_WORLD_BOUNDS_RADIUS_MAX`).
    pub radius: Meters,
}

/// Configuration for a game scenario.
///
/// Build one with [`ScenarioConfig::new`] and fill the optional fields through
/// struct-update syntax: `ScenarioConfig { role: ScenarioRole::Backdrop,
/// ..ScenarioConfig::new(id, name, cubemap, ScenarioWorldType::void(&[])) }`. There is deliberately no
/// `Default`: a defaulted `cubemap` is a handle-backed `AssetRef`, which errors
/// on serialize (see `AssetRef`), so a fully default `ScenarioConfig` was never
/// a valid scenario.
///
/// STRICT: an unknown key is a load error, not a key quietly dropped. A field
/// that is silently ignored is a scenario that authors one thing and plays
/// another - which is what a removed field (`hidden`) and a misspelled one
/// (`menu_backdrip`) both are. The author gets a refusal naming the key
/// instead.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ScenarioConfig {
    /// Unique identifier for the scenario
    pub id: ScenarioId,
    /// The display name of the scenario
    pub name: String,
    /// A brief description of the scenario
    pub description: String,
    /// The cubemap image used for the scenario's skybox. Authored as an asset
    /// path; resolved to a live handle at load time (see `on_load_scenario`).
    pub cubemap: AssetRef<Image>,
    /// How bright that sky comes up, in lux. Serde-defaulted to
    /// [`DEFAULT_SKYBOX_BRIGHTNESS`], so scenarios authored before this field
    /// still parse and every file that takes the default still writes none.
    ///
    /// Authored here rather than left to the loader because two skies are not
    /// two exposures: a dusk cubemap and a deep-field one want different
    /// numbers under the same rig. `SetSkybox` changes it mid-scenario; this is
    /// what the scenario STARTS at.
    #[cfg_attr(
        feature = "serde",
        serde(
            default = "default_skybox_brightness",
            skip_serializing_if = "is_default_skybox_brightness"
        )
    )]
    pub skybox_brightness: f32,
    /// An optional thumbnail image for menus (the Scenarios picker renders it in
    /// the details pane). Authored as an asset path exactly like `cubemap`, so a
    /// mod thumbnail gets the same path handling. Serde-defaulted, so scenarios
    /// authored before this field still parse. In strict RON an `Option` is
    /// written with the variant, never bare: `thumbnail: Some("banner.png")`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub thumbnail: Option<AssetRef<Image>>,
    /// What this scenario is, and therefore where it is offered: a picker
    /// chapter, menu scenery or a lesson's practice range. See
    /// [`ScenarioRole`]. A non-chapter stays loadable by id - by the ambience
    /// system, by a lesson's Practice action, by a test and by a tool.
    ///
    /// Serde-defaulted to [`ScenarioRole::Chapter`], so an unflagged scenario
    /// writes no field; author the others as `role: Backdrop` or `role: Lesson`.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_chapter"))]
    pub role: ScenarioRole,
    /// Which world the scenario runs on, and so which interface features it
    /// shows. See [`ScenarioWorldType`]. Required: a scenario writes
    /// `world: Void((interface: [Map, Hull, Inventory]))` or
    /// `world: Generated((seed: None, bounds: None))`.
    pub world: ScenarioWorldType,
    /// The keys this scenario teaches: the keybind row at the bottom of the
    /// screen draws these and no others, and stays up for the whole run. Each
    /// is one of [`DOCK_VERBS`](nova_hud::prelude::DOCK_VERBS).
    ///
    /// `None` leaves the row to the game: every key that applies right now,
    /// shown and hidden by the player's own setting. A lesson level must
    /// list its keys; see [`ScenarioRole::Lesson`].
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub keys: Option<Vec<String>>,
    /// The scenario's playlist. `None` lets the music director follow context.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub music: Option<crate::music::ScenarioMusicPolicy>,
    /// Read-only queries sampled into auto-updating scenario variables.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub watches: Vec<WatchConfig>,
    /// Events associated with the scenario
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub events: Vec<ScenarioEventConfig>,
}

impl ScenarioConfig {
    /// A scenario with only its four REQUIRED fields set: everything else
    /// (`description`, `thumbnail`, `role`, `events`) takes its empty value,
    /// to be overridden through struct-update syntax.
    ///
    /// # Panics
    ///
    /// Debug builds only: `id` and `name` are adjacent `String`s, so swapping
    /// them compiles and silently yields a scenario whose id is its display
    /// name. Scenario ids are snake_case slugs and display names are not, so
    /// this asserts the slug shape to make that swap loud instead of silent.
    /// Only in-repo Rust builders reach here - authored RON deserializes
    /// straight into the struct.
    // `cubemap` stays a concrete `AssetRef<Image>`: an `impl Into` there makes
    // the callers' own `handle.into()` ambiguous, since half of bevy converts
    // a `Handle<Image>`.
    pub fn new(
        id: impl Into<ScenarioId>,
        name: impl Into<String>,
        cubemap: AssetRef<Image>,
        world: ScenarioWorldType,
    ) -> Self {
        let id = id.into();
        debug_assert!(
            id.split('/').all(|segment| {
                !segment.is_empty()
                    && segment.chars().all(|c| {
                        c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-'
                    })
            }),
            "scenario id {id:?} is not a slug or a namespaced ID"
        );
        Self {
            id,
            name: name.into(),
            description: String::new(),
            cubemap,
            skybox_brightness: DEFAULT_SKYBOX_BRIGHTNESS,
            thumbnail: None,
            role: ScenarioRole::Chapter,
            world,
            keys: None,
            music: None,
            watches: Vec::new(),
            events: Vec::new(),
        }
    }

    /// Whether the Scenarios picker offers this scenario as a row: a
    /// [`Chapter`](ScenarioRole::Chapter) that can start with no New Game
    /// session. A backdrop and a lesson range are reached from the surface
    /// that owns them, and a generated world with no fixed seed only from New
    /// Game, which supplies the seed.
    pub fn picker_lists(&self) -> bool {
        self.role == ScenarioRole::Chapter && !self.world.needs_session()
    }

    /// Every typed query the scenario's HANDLERS read as an inline expression
    /// factor, in source order. [`ScenarioConfig::watches`] declares the rest.
    ///
    /// Two readers, and they must see the same list: the lint checks each
    /// query's target against what the scenario can spawn, and the loader
    /// decides from it whether the per-frame entity sampler has any reader at
    /// all. An arm missed here makes an inline query unavailable at runtime,
    /// which expressions fail closed on.
    ///
    /// Walks NESTED actions and `Sequence` gate filters through
    /// [`EventActionConfig::walk`], so a query inside a step reads like one
    /// inside a handler.
    pub fn inline_queries(&self) -> Vec<&QueryConfig> {
        fn condition<'a>(filter: &'a EventFilterConfig, out: &mut Vec<&'a QueryConfig>) {
            match filter {
                EventFilterConfig::Expression(config) => {
                    collect_condition_queries(&config.0, out);
                }
                EventFilterConfig::Conditional(ConditionalFilterConfig::Not(inner)) => {
                    condition(inner, out);
                }
                EventFilterConfig::Conditional(
                    ConditionalFilterConfig::Or(left, right)
                    | ConditionalFilterConfig::And(left, right),
                ) => {
                    condition(left, out);
                    condition(right, out);
                }
                EventFilterConfig::Entity(_)
                | EventFilterConfig::Timer(_)
                | EventFilterConfig::ShipOrder(_)
                | EventFilterConfig::Cinematic(_) => {}
            }
        }

        let mut out = Vec::new();
        for event in &self.events {
            for filter in &event.filters {
                condition(filter, &mut out);
            }
            for action in &event.actions {
                action.walk_filters(&mut |filter| condition(filter, &mut out));
                action.walk(&mut |action| match action {
                    EventActionConfig::VariableSet(config) => {
                        collect_expression_queries(&config.expression, &mut out);
                    }
                    EventActionConfig::TimerStart(config) => {
                        collect_expression_queries(&config.seconds, &mut out);
                    }
                    _ => {}
                });
            }
        }
        out
    }

    /// Every distinct entity query the scenario can READ - a watch, or an
    /// inline expression factor - in source order, watches first.
    ///
    /// The per-frame entity sampler answers exactly this list and does not
    /// run when it is empty. It walks every scoped `EntityId` in the world,
    /// so its cost scales with the WORLD and not with the scenario.
    pub fn entity_queries(&self) -> Vec<EntityQuery> {
        let mut out: Vec<EntityQuery> = Vec::new();
        let watched = self.watches.iter().map(|watch| &watch.query);
        for query in watched.chain(self.inline_queries()) {
            if let QueryConfig::Entity(query) = query {
                if !out.contains(query) {
                    out.push(query.clone());
                }
            }
        }
        out
    }

    /// The keys of the scenes an `OnCinematicSkipped` handler answers for. A
    /// handler with no `Cinematic` filter answers for every scene.
    ///
    /// Only the presence of the handler counts. What it does is the author's.
    pub fn scenes_with_a_skip_handler(&self) -> HashSet<String> {
        let mut scenes = HashSet::new();
        for action in self.events.iter().flat_map(|event| &event.actions) {
            action.walk(&mut |action| {
                let EventActionConfig::Cinematic(scene) = action else {
                    return;
                };
                let answered = self.events.iter().any(|event| {
                    event.name == EventConfig::OnCinematicSkipped
                        && !event
                            .filters
                            .iter()
                            .any(|filter| filter.rules_out_scene(&scene.key))
                });
                if answered {
                    scenes.insert(scene.key.clone());
                }
            });
        }
        scenes
    }
}

/// `skip_serializing_if` predicate for [`ScenarioConfig::role`]: a chapter is
/// the default, so an ordinary scenario writes no `role` field at all.
#[cfg(feature = "serde")]
fn is_chapter(role: &ScenarioRole) -> bool {
    matches!(role, ScenarioRole::Chapter)
}

/// The `serde` default for [`ScenarioConfig::skybox_brightness`].
#[cfg(feature = "serde")]
fn default_skybox_brightness() -> f32 {
    DEFAULT_SKYBOX_BRIGHTNESS
}

/// `skip_serializing_if` predicate for the skybox brightness: a scenario that
/// takes the default writes no field, so adding this one rewrote no content.
#[cfg(feature = "serde")]
fn is_default_skybox_brightness(brightness: &f32) -> bool {
    *brightness == DEFAULT_SKYBOX_BRIGHTNESS
}

/// Configuration for a scenario event
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScenarioEventConfig {
    /// What this handler is FOR, in the author's own words.
    ///
    /// The trigger is not a name: a scenario has six handlers on `OnEnter` and
    /// nothing on the file or in the editor tells them apart. This is the line
    /// that does - `picket warden wakes` beside the `OnEnter` that wakes it.
    ///
    /// Optional, and omitted when absent: a file written before it existed
    /// parses unchanged, and one that never names a handler is not padded with
    /// empty strings.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub label: Option<String>,
    /// Where the handler stands on the editor's script canvas, in canvas
    /// pixels.
    ///
    /// Editor layout and nothing else: the runtime never reads it. Absent means
    /// the canvas lays the handler out itself, so a hand-written handler needs
    /// no number and a file written before this existed parses unchanged.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub position: Option<Vec2>,
    /// The name of the event to listen for
    pub name: EventConfig,
    /// `Some` retires this handler the first time its filters pass, under
    /// this authored id; `None` runs it every time.
    ///
    /// The engine holds the "we have already done this" fact so content does
    /// not have to. Without it a beat that can only happen once still needs a
    /// latch variable of its own, a filter reading it and an action writing
    /// it - three lines of ceremony per beat, none of them about the game -
    /// and the handler is walked every frame for the rest of the scenario
    /// anyway. A save records a spent handler by this id, so it is a local
    /// name unique among the scenario's handlers (lint, then load, refuse a
    /// duplicate), and other handlers can be inserted or reordered without
    /// changing which handler it names.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub once: Option<HandlerDesignId>,
    /// Filters to apply to the event
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub filters: Vec<EventFilterConfig>,
    /// Actions to perform when the event is triggered
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub actions: Vec<EventActionConfig>,
}

impl ScenarioEventConfig {
    /// Build the runtime handler this config describes.
    ///
    /// The loader and every headless rig go through here, so a field added to
    /// the config cannot be honoured by one and quietly dropped by the other.
    pub fn build_handler(&self) -> EventHandler<NovaEventWorld> {
        let mut handler = EventHandler::<NovaEventWorld>::from(self.name);
        handler.set_once(self.once.is_some());
        for filter in &self.filters {
            handler.add_filter(filter.clone());
        }
        let mut actions = self.actions.clone();
        outcome_first(&mut actions);
        for action in actions {
            handler.add_action(action);
        }
        handler
    }

    /// The wake handlers for every gated `Sequence` step this event can start,
    /// and the one that reports an `OnOutcome` as dispatched.
    ///
    /// Separate from [`Self::build_handler`] because they are the ENGINE's
    /// handlers, not the author's: they carry no authored action, they are not
    /// counted as scenario handlers, and they exist only to move a cursor.
    pub fn gate_handlers(&self) -> Vec<EventHandler<NovaEventWorld>> {
        let mut handlers = sequence_gate_handlers(&self.actions);
        if self.name == EventConfig::OnOutcome {
            let mut answered = EventHandler::<NovaEventWorld>::from(self.name);
            answered.add_action(OutcomeAnsweredAction);
            handlers.push(answered);
        }
        handlers
    }

    /// Every list of actions this handler can run in ONE frame: its own, then
    /// one per RUN of `Sequence` steps that land together, however deeply
    /// nested.
    ///
    /// The handler's own actions are always a group of their own: a sequence
    /// step lands at least a frame after the handler that queued it, because
    /// the driver sits ahead of the pulse in the scenario chain.
    ///
    /// Steps are NOT one group each. The driver drains every ready step in one
    /// `while` loop at one timestamp, so a step that waits for nothing runs in
    /// the SAME frame as the step before it - see
    /// [`SequenceStepConfig::runs_with_the_step_before`]. Those steps join
    /// their predecessor's group, and only a delay or a gate opens a new one.
    ///
    /// Every rule phrased "in the same frame" (an objective beside a comms
    /// line, an attach before its spawn) has to read groups rather than the
    /// handler's own list.
    pub fn action_groups(&self) -> Vec<Vec<&EventActionConfig>> {
        let mut groups: Vec<Vec<&EventActionConfig>> = vec![self.actions.iter().collect()];
        for action in &self.actions {
            action.walk(&mut |action| {
                if let Some((_, steps)) = action.step_chain() {
                    for (index, step) in steps.iter().enumerate() {
                        // The FIRST step always opens a group: it is a frame
                        // after the handler however short its delay.
                        match groups.last_mut() {
                            Some(open) if index > 0 && step.runs_with_the_step_before() => {
                                open.extend(step.actions.iter());
                            }
                            _ => groups.push(step.actions.iter().collect()),
                        }
                    }
                }
            });
        }
        groups
    }
}

/// Load a scenario given the configuration (this can be read from the GameScenarios resource).
/// e.g we could display all the scenario names in a menu and load the selected one.
///
/// The second field is the launch the start gate judges the scenario's inline
/// ship hulls for: [`HullAdmissionType::Strict`] ([`Self::strict`]) for every
/// launch but Mod Editor Play's. A retry or a `NextScenario` switch keeps the
/// launch the live scenario was started for ([`LaunchAdmission`]).
#[derive(Event, Clone, Debug, Deref, DerefMut)]
pub struct LoadScenario(#[deref] pub ScenarioConfig, pub HullAdmissionType);

impl LoadScenario {
    /// A load judged strictly: a menu, New Game, Load, a loose or installed
    /// scenario, a cheat or a harness.
    pub fn strict(scenario: ScenarioConfig) -> Self {
        Self(scenario, HullAdmissionType::Strict)
    }
}

/// The launch the live scenario was started for, as its [`LoadScenario`]
/// named it. A retry and a `NextScenario` switch load with it, so a Mod Editor
/// Play run stays an editor Play run until the editor is left. Strict until a
/// load writes it.
#[derive(Resource, Clone, Copy, Debug, Deref, PartialEq, Eq)]
pub struct LaunchAdmission(pub HullAdmissionType);

impl Default for LaunchAdmission {
    fn default() -> Self {
        Self(HullAdmissionType::Strict)
    }
}

/// Unload the current scenario. This event guarantees that all scenario-scoped entities are
/// removed from the world.
#[derive(Event, Clone, Debug)]
pub struct UnloadScenario;

/// Event that is triggered once a scenario has been successfully loaded. Carries a snapshot of
/// the loaded scenario's init status so consumers (e.g. the autopilot/screenshot smoke harness)
/// can assert on it and so scenario init is easier to debug.
#[derive(Event, Clone, Debug)]
pub struct ScenarioLoaded {
    /// The id of the scenario that was loaded.
    pub scenario_id: ScenarioId,
    /// The number of event handlers registered for the scenario (one per `ScenarioEventConfig`).
    pub handler_count: usize,
    /// The number of scenario objects the scenario will spawn, counted from the
    /// `SpawnScenarioObject` actions across all of its events.
    pub object_count: usize,
}

impl ScenarioLoaded {
    /// Build the load-status snapshot from a scenario config. The counts come straight from the
    /// config: one handler per event, and one object per `SpawnScenarioObject` action.
    fn from_config(scenario: &ScenarioConfig) -> Self {
        let mut object_count = 0;
        for action in scenario.events.iter().flat_map(|event| &event.actions) {
            action.walk(&mut |action| {
                if matches!(action, EventActionConfig::SpawnScenarioObject(_)) {
                    object_count += 1;
                }
            });
        }
        Self {
            scenario_id: scenario.id.clone(),
            handler_count: scenario.events.len(),
            object_count,
        }
    }
}

/// The current loaded scenario, if any. This will contain the scenario configuration.
#[derive(Resource, Clone, Debug, Deref, DerefMut, Default)]
pub struct CurrentScenario(pub Option<ScenarioConfig>);

/// Marker that indicates that an entity is scoped to the current scenario.
/// When a scenario is unloaded, all entities with this marker will be despawned.
#[derive(Component, Debug, Clone, Reflect)]
pub struct ScenarioScopedMarker;

/// Run condition: a scenario is currently loaded. This is what gates the
/// spaceship input/section system sets (below), so ships fly, fire and hum
/// exactly while a simulation is live - a gameplay scenario, the main menu's
/// ambience backdrop, an example - and stay dead otherwise. The editor's
/// build-mode preview relies on this: its preview sections carry live input
/// bindings, but the Editor state never has a scenario loaded, so nothing
/// acts on them.
pub fn scenario_is_live(current: Res<CurrentScenario>) -> bool {
    current.is_some()
}

/// The scenario lifecycle plugin: owns loading, unloading and the live
/// scenario's clock and event pulse. Registers the [`LoadScenario`] /
/// [`UnloadScenario`] observers, gates the spaceship input/section sets on
/// [`scenario_is_live`], and adds the clock tick + OnUpdate pulse plus the
/// orbit/lock/skybox/scripted-camera trackers (mostly `Update`, with the
/// scripted-camera enforce in `PostUpdate`).
pub struct ScenarioLoaderPlugin {
    /// Whether section render meshes are built at all; gates the
    /// [`preload`] warm-up. Mirrors `NovaScenarioPlugin::render`.
    pub render: bool,
}

impl Plugin for ScenarioLoaderPlugin {
    fn build(&self, app: &mut App) {
        trace!("ScenarioLoaderPlugin: build");

        register_scenario_load_gate(app);
        configure_scenario_gating(app);
        register_scenario_preload(app, self.render);

        app.add_observer(free_the_scenario_camera);
        app.add_observer(on_player_spaceship_spawned);
        app.add_observer(on_player_spaceship_destroyed);

        app.init_resource::<CurrentScenario>();
        app.init_resource::<LaunchAdmission>();
        app.init_resource::<CurrentOutcome>();
        app.init_resource::<OutcomePlaysOn>();
        // Default None until the bundle merge writes the base declaration, so
        // a `Res<NewGameStart>` never panics on ordering.
        app.init_resource::<NewGameStart>();
        app.init_resource::<TrainingStart>();
        // The runtime content gate's two channels (empty until the merge
        // writes findings / a load refuses).
        app.init_resource::<ContentIssues>();
        app.init_resource::<ScenarioStartFailure>();
        app.add_observer(on_load_scenario);
        // Objective marks on generated bodies outlive the bodies' cells; the
        // re-apply runs every live frame because a thaw is an ordinary spawn.
        app.init_resource::<GeneratedMarks>();
        app.add_systems(Update, reapply_generated_marks.run_if(scenario_is_live));
        // Which `once` handlers fired, for the world save; the engine
        // announces each retirement before the despawn.
        app.init_resource::<SpentHandlers>();
        app.init_resource::<SpentGlobalHandlers>();
        app.add_observer(crate::resume::record_spent_handler);

        register_scenario_scoping(app);

        app.register_input_actions(scenario_bindings());
        app.add_input_context::<ScenarioInputMarker>();
        app.add_systems(
            Update,
            rebuild_scenario_input_on_rebind.run_if(resource_changed::<InputBindings>),
        );
        app.add_observer(on_next_input);
        app.add_observer(unload_scenario);

        // Events bridged from gameplay events. Observers fire in the command
        // flush of the system that raised the gameplay event; the item-use
        // bridge reads a message, so it is a system after the use.
        register_bridged_events(app);
        // The interface opening is a state transition: a system on it.
        register_interface_opened(app);

        // The OnUpdate pulse is live-AND-Unpaused gated, unlike the
        // state-transition trackers below. It fires UNCONDITIONALLY every frame, so under a
        // pause an OnUpdate handler whose predicate is already true would
        // re-run its action every frame via the pause-independent PostUpdate
        // state_to_world sync. State-transition trackers need no pause gate:
        // their source state is itself frozen while paused.
        //
        // apply_pending_skybox_swaps stays ungated too - it is cosmetic and
        // asset-load driven, and letting a queued swap finish under pause is
        // harmless. Do not blanket-gate.
        register_clock_and_pulse(app);

        // ORBIT lifecycle events follow maneuver and Hold-phase edges. "In
        // orbit" is autopilot state, not a position gate: the verb may choose a
        // ring outside any authored trigger volume.
        app.register_type::<OrbitEcho>();
        app.add_systems(
            FixedUpdate,
            track_orbit_transitions
                .after(NovaFlightSystems)
                .run_if(scenario_is_live),
        );

        // Player maneuvers: a GOTO start comes from the autopilot's target, a
        // completion directly from the flight completion condition, a cancel
        // from an autopilot gone without one.
        // Reading them after the flight set preserves the target entity until
        // its scenario handler can retire it.
        app.add_systems(
            FixedUpdate,
            track_player_autopilot
                .after(NovaFlightSystems)
                .run_if(scenario_is_live),
        );

        // Ship helm-order lifecycle. After the flight layer, like the orbit
        // tracker and for the same reason: the driver queues an outcome the
        // same tick the physics produced it, and draining a tick late would
        // put every beat sequenced off an order one tick behind.
        app.add_systems(
            FixedUpdate,
            track_ship_order_reports
                .after(NovaFlightSystems)
                .run_if(scenario_is_live),
        );

        // Hold events. After the section set, so an intake's pickup or drop
        // in this tick is translated in this tick; a pane's trade, take or
        // repair pushes in `Update` and is drained on the next fixed tick.
        app.add_systems(
            FixedUpdate,
            track_ship_inventory_reports
                .after(SpaceshipSectionSystems)
                .run_if(scenario_is_live),
        );

        // Docking lifecycle edges. After the release pass, so a connection
        // taken away by a maneuver or a lost port is already gone when the
        // echo is compared against it and the pair reports one release rather
        // than a release a tick late.
        app.register_type::<DockEcho>();
        app.register_type::<HelmEcho>();
        app.add_systems(
            FixedUpdate,
            (track_docking_transitions, track_dock_helm)
                .chain()
                .after(DockingSystems::Release)
                .run_if(scenario_is_live),
        );

        // Player lock lifecycle edges. AI locks remain gameplay-internal.
        app.register_type::<LockEcho>();
        app.register_type::<ComponentLockEcho>();
        app.add_systems(
            Update,
            (track_player_locks, track_component_lock)
                .after(SpaceshipTargetingSystems)
                .run_if(scenario_is_live),
        );

        // Deferred skybox swap behind `EventActionConfig::SetSkybox`: the
        // action tags the scenario camera with a `PendingSkyboxSwap`, and this
        // applier installs the `SkyboxConfig` once the new cubemap image has
        // loaded - the setup observer fires once on insert and gives up (logged
        // error, no retry) on an unloaded image, so a synchronous insert in the
        // action would drop the sky for good.
        app.register_type::<PendingSkyboxSwap>();
        app.add_systems(Update, apply_pending_skybox_swaps.run_if(scenario_is_live));

        // Scripted-camera override (photo mode, the capture scripts, the
        // mainline cinematic). The chain it runs in is normally declared by
        // nova_ship's camera authority layer; add it when that plugin is absent
        // (a scenario-only test app) so the override phase is never an
        // unordered set.
        if !app.is_plugin_added::<CameraAuthorityPlugin>() {
            app.add_plugins(CameraAuthorityPlugin);
        }
        register_scripted_camera(app);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loader::fixtures::*;

    /// A saved canvas position reads back, and a handler without one writes no
    /// field, so the canvas still lays it out itself.
    #[test]
    fn a_handler_position_round_trips_through_authored_ron() {
        let placed = ScenarioEventConfig {
            label: None,
            position: Some(Vec2::new(40.0, 60.0)),
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: vec![],
        };
        let written = ron::to_string(&placed).expect("the handler serializes");
        let back: ScenarioEventConfig = ron::from_str(&written).expect("the handler parses");
        assert_eq!(back.position, placed.position);

        let unplaced = ScenarioEventConfig {
            position: None,
            ..placed
        };
        let written = ron::to_string(&unplaced).expect("the handler serializes");
        assert!(!written.contains("position"), "{written}");
    }

    /// `new(id, name, ..)` takes two adjacent `String`s, so a swap compiles.
    /// The slug guard is what makes it loud in debug builds.
    #[test]
    #[should_panic(expected = "is not a slug or a namespaced ID")]
    fn a_display_name_in_the_id_slot_is_rejected() {
        let _ = ScenarioConfig::new(
            "Sky Test".to_string(),
            "sky_test".to_string(),
            AssetRef::from("textures/sky.png".to_string()),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        );
    }

    #[test]
    fn snapshot_reports_id_and_handler_count() {
        // One ScenarioLoaded handler_count per event, regardless of the actions inside.
        let scenario = scenario_with(
            "asteroid_field",
            vec![event_with(vec![]), event_with(vec![]), event_with(vec![])],
        );

        let loaded = ScenarioLoaded::from_config(&scenario);

        assert_eq!(loaded.scenario_id, "asteroid_field");
        assert_eq!(loaded.handler_count, 3);
    }

    #[test]
    fn snapshot_counts_spawn_object_actions_across_events() {
        // object_count counts SpawnScenarioObject actions everywhere, and ignores other
        // action kinds (here a bare DebugMessage-free event and a mixed one).
        let scenario = scenario_with(
            "mixed",
            vec![
                event_with(vec![spawn_object_action(), spawn_object_action()]),
                event_with(vec![]),
                event_with(vec![spawn_object_action()]),
            ],
        );

        let loaded = ScenarioLoaded::from_config(&scenario);

        assert_eq!(loaded.handler_count, 3);
        assert_eq!(loaded.object_count, 3);
    }

    #[test]
    fn empty_scenario_reports_zero_counts() {
        let loaded = ScenarioLoaded::from_config(&scenario_with("empty", vec![]));

        assert_eq!(loaded.scenario_id, "empty");
        assert_eq!(loaded.handler_count, 0);
        assert_eq!(loaded.object_count, 0);
    }

    /// The whole scenario config tree round-trips through RON under the
    /// `serde` feature: an asteroid with a path-authored texture, a beacon,
    /// and a player ship whose thruster section carries one keyboard and one
    /// mouse binding. The bindings are `InputSource`s and serialize as
    /// themselves - there is no bridge left to survive - and the
    /// cubemap/texture author as bare path strings (`AssetRef`).
    #[cfg(feature = "serde")]
    #[test]
    fn a_scenario_config_round_trips_through_ron() {
        use std::collections::BTreeMap;

        use nova_input::prelude::InputSource;
        use nova_ship::prelude::{
            BaseSectionConfig, SectionConfig, SectionKind, ThrusterSectionConfig,
        };

        use crate::objects::{
            ship_design::prelude::{ShipDesign, ShipDesignSource},
            spaceship::{
                PlayerControllerConfig, SpaceshipConfig, SpaceshipController,
                SpaceshipSectionConfig,
            },
        };

        let bindings = vec![
            InputSource::from(KeyCode::KeyW),
            InputSource::from(MouseButton::Left),
        ];
        let mut input_mapping: BTreeMap<String, Vec<InputSource>> = BTreeMap::new();
        input_mapping.insert("thruster".to_string(), bindings.clone());

        let ship = SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig {
                input_mapping,
                docked_at: None,
            }),
            design: ShipDesignSource::Inline(ShipDesign {
                sections: vec![SpaceshipSectionConfig {
                    id: "thruster".to_string(),
                    position: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    source: SectionSource::Inline(SectionConfig {
                        base: BaseSectionConfig {
                            id: "thruster".to_string(),
                            ..default()
                        },
                        kind: SectionKind::Thruster(ThrusterSectionConfig::default()),
                    }),
                }],
                ..default()
            }),
            ..default()
        };

        let scenario = ScenarioConfig {
            description: "serde smoke".to_string(),
            events: vec![ScenarioEventConfig {
                label: None,
                position: None,
                name: EventConfig::OnStart,
                once: None,
                filters: vec![],
                actions: vec![
                    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                        base: BaseScenarioObjectConfig {
                            id: "rock".to_string(),
                            name: "Rock".to_string(),
                            position: Meters3::new(10.0, 20.0, 30.0),
                            rotation: Quat::IDENTITY,
                        },
                        kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                            design: "base/rock".into(),
                            kind: KIND_ROCK.into(),
                            destroy_sound: None,
                            radius: Meters(50.0),
                            texture: AssetRef::from("textures/rock.png"),
                            initial_velocity: MetersPerSecond3::ZERO,
                            seed: None,
                            lock_signature: None,
                        }),
                    }),
                    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                        base: BaseScenarioObjectConfig {
                            id: "beacon_1".to_string(),
                            name: "Beacon".to_string(),
                            position: Meters3::new(100.0, 0.0, 0.0),
                            rotation: Quat::IDENTITY,
                        },
                        kind: ScenarioObjectKind::Beacon(BeaconConfig {
                            label: "BEACON 1".to_string(),
                            radius: Meters(20.0),
                            color: Color::srgb(0.3, 0.9, 1.0),
                            area_radius: Some(Meters(400.0)),
                            lock_signature: None,
                        }),
                    }),
                    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                        base: BaseScenarioObjectConfig {
                            id: "player".to_string(),
                            name: "Player".to_string(),
                            position: Meters3::ZERO,
                            rotation: Quat::IDENTITY,
                        },
                        kind: ScenarioObjectKind::Spaceship(ship),
                    }),
                ],
            }],
            ..ScenarioConfig::new(
                "roundtrip".to_string(),
                "Round Trip".to_string(),
                AssetRef::from("scenarios/space.cube.png"),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            )
        };

        let ron = ron::to_string(&scenario).expect("scenario serializes to RON");
        let back: ScenarioConfig = ron::from_str(&ron).expect("scenario deserializes from RON");

        // Top-level scalars and the path-authored cubemap survive.
        assert_eq!(back.id, scenario.id);
        assert_eq!(back.name, scenario.name);
        assert_eq!(back.cubemap.path(), Some("scenarios/space.cube.png"));
        assert_eq!(back.events.len(), 1);

        let actions = &back.events[0].actions;
        assert_eq!(actions.len(), 3);

        // The asteroid's texture round-trips as its path.
        let EventActionConfig::SpawnScenarioObject(rock) = &actions[0] else {
            panic!("first action is the asteroid spawn");
        };
        let ScenarioObjectKind::Asteroid(rock_kind) = &rock.kind else {
            panic!("first spawn is an asteroid");
        };
        assert_eq!(rock_kind.texture.path(), Some("textures/rock.png"));
        assert_eq!(rock_kind.radius, Meters(50.0));

        // The player ship's bindings come back as the sources they went in as.
        let EventActionConfig::SpawnScenarioObject(player) = &actions[2] else {
            panic!("third action is the ship spawn");
        };
        let ScenarioObjectKind::Spaceship(ship_kind) = &player.kind else {
            panic!("third spawn is a spaceship");
        };
        let SpaceshipController::Player(player_config) = &ship_kind.controller else {
            panic!("the ship is player-controlled");
        };
        assert_eq!(
            player_config.input_mapping.get("thruster"),
            Some(&bindings),
            "the keyboard + mouse bindings round-trip unchanged"
        );
    }

    /// The `thumbnail`/`role`/`skybox_brightness` fields are
    /// serde-defaulted, so a scenario RON that omits them still parses, and a
    /// scenario carrying them round-trips. Guards the contract the picker, the
    /// menu-backdrop rotation and the skybox applier depend on.
    #[test]
    fn optional_scenario_fields_default_when_absent_and_round_trip_when_present() {
        // Only the required fields.
        let bare_source = r#"(id: "legacy", name: "Legacy", description: "old", cubemap: "sky.png", world: Void((interface: [])))"#;
        let parsed: ScenarioConfig = ron::from_str(bare_source).expect("bare scenario parses");
        assert_eq!(parsed.thumbnail, None, "absent thumbnail defaults to None");
        assert_eq!(
            parsed.role,
            ScenarioRole::Chapter,
            "absent role defaults to a picker chapter"
        );
        assert_eq!(
            parsed.skybox_brightness, DEFAULT_SKYBOX_BRIGHTNESS,
            "absent skybox_brightness comes up at the shipped default"
        );

        // A configured scenario round-trips the fields, and the defaulted
        // fields stay out of the serialized form (skip_serializing_if).
        let configured = ScenarioConfig {
            id: "cfg".to_string(),
            name: "Configured".to_string(),
            description: "new".to_string(),
            cubemap: AssetRef::from("sky.png"),
            thumbnail: Some(AssetRef::from("thumb.png")),
            role: ScenarioRole::Backdrop,
            world: ScenarioWorldType::Generated(GeneratedWorldConfig {
                loot_table: None,
                seed: Some(7),
                bounds: None,
                extent: WorldExtentType::Sectors(vec![SectorCoord::ORIGIN]),
                interface: vec![InterfaceFeatureType::Map],
            }),
            skybox_brightness: 250.0,
            music: None,
            keys: None,
            watches: vec![],
            events: vec![],
        };
        // `ron::to_string` is compact (no spaces after colons).
        let ron = ron::to_string(&configured).expect("configured scenario serializes");
        assert!(ron.contains("thumbnail:Some(\"thumb.png\")"), "ron: {ron}");
        assert!(ron.contains("role:Backdrop"), "ron: {ron}");
        assert!(
            ron.contains(
                "world:Generated((seed:Some(7),bounds:None,extent:Sectors([(x:0,y:0,z:0)]),interface:[Map]))"
            ),
            "ron: {ron}"
        );
        assert!(ron.contains("skybox_brightness:250"), "ron: {ron}");
        let back: ScenarioConfig = ron::from_str(&ron).expect("configured scenario parses");
        assert_eq!(
            back.thumbnail
                .and_then(|t| t.path().map(String::from))
                .as_deref(),
            Some("thumb.png")
        );
        assert_eq!(back.role, ScenarioRole::Backdrop);
        assert_eq!(back.world, configured.world);
        assert_eq!(back.skybox_brightness, 250.0);

        // The defaulted form omits the keys.
        let bare = ron::to_string(&parsed).expect("bare scenario re-serializes");
        assert!(!bare.contains("thumbnail"), "ron: {bare}");
        assert!(!bare.contains("role"), "ron: {bare}");
        assert!(!bare.contains("skybox_brightness"), "ron: {bare}");
    }

    /// The `hidden` flag is GONE, and its removal is a format break rather than
    /// a silently ignored key: a scenario still authoring it must fail to load
    /// so the author migrates instead of shipping a file the game reads
    /// differently than it reads. A non-default [`ScenarioRole`] is the one
    /// way a scenario stays out of the picker now.
    #[test]
    fn a_scenario_still_authoring_hidden_refuses_to_parse() {
        let legacy = r#"(
            id: "legacy",
            name: "Legacy",
            description: "old",
            cubemap: "sky.png",
            hidden: true,
        )"#;
        let err = ron::from_str::<ScenarioConfig>(legacy)
            .expect_err("a scenario authoring the removed `hidden` field must not parse");
        let message = err.to_string();
        assert!(
            message.contains("hidden"),
            "the refusal names the removed field: {message}"
        );
    }

    /// A generated world states its extent: a world authored before the
    /// field fails to load naming it, and an extent the format does not know
    /// fails naming the spelling, so no world becomes the open world by an
    /// omission.
    #[test]
    fn a_generated_world_with_no_extent_or_an_unknown_one_refuses_to_parse() {
        let parse = |world: &str| {
            let source = format!(
                r#"(id: "s", name: "S", description: "", cubemap: "sky.png", world: {world})"#
            );
            ron::from_str::<ScenarioConfig>(&source).map_err(|error| error.to_string())
        };
        let missing = parse("Generated((seed: Some(1), bounds: None))")
            .expect_err("a generated world with no extent must not parse");
        assert!(
            missing.contains("missing field named `extent`"),
            "{missing}"
        );
        let unknown = parse("Generated((seed: Some(1), bounds: None, extent: Everywhere))")
            .expect_err("an unknown extent must not parse");
        assert!(unknown.contains("Everywhere"), "{unknown}");
        let one = parse(
            "Generated((seed: Some(1), bounds: None, extent: Sectors([(x: 0, y: 0, z: 0)]), interface: [Map]))",
        )
        .expect("one listed cell parses");
        assert_eq!(
            one.world,
            ScenarioWorldType::Generated(GeneratedWorldConfig {
                loot_table: None,
                seed: Some(1),
                bounds: None,
                extent: WorldExtentType::Sectors(vec![SectorCoord::ORIGIN]),
                interface: vec![InterfaceFeatureType::Map],
            })
        );
    }

    /// `menu_backdrop: bool` became [`ScenarioConfig::role`], and the same
    /// rule applies to it: a mod still authoring the old flag must FAIL to
    /// load naming the key, not quietly register a backdrop as a picker row.
    #[test]
    fn a_scenario_still_authoring_menu_backdrop_refuses_to_parse() {
        let legacy = r#"(
            id: "legacy_menu",
            name: "Legacy Menu",
            description: "old",
            cubemap: "sky.png",
            menu_backdrop: true,
        )"#;
        let err = ron::from_str::<ScenarioConfig>(legacy)
            .expect_err("a scenario authoring the replaced `menu_backdrop` field must not parse");
        let message = err.to_string();
        assert!(
            message.contains("menu_backdrop"),
            "the refusal names the replaced field: {message}"
        );
    }

    /// A campaign parses from a HAND-WRITTEN RON string (not just a
    /// self-authored round-trip) and round-trips, preserving member order. A
    /// campaign is a first-class content entity, so
    /// this documented author-facing syntax is the contract the picker reads.
    #[test]
    fn campaign_parses_from_authored_ron_and_round_trips() {
        // As an author would WRITE it: id, display name, ordered member ids.
        // Parsing this literal (not a serialize-then-deserialize of our own
        // value) is what proves the documented syntax actually loads.
        let authored = r#"(
            id: "nova_protocol",
            name: "Nova Protocol",
            scenarios: ["shakedown_run", "broadside", "broadside_gunship", "lifeline", "final_tally"],
        )"#;
        let campaign: CampaignConfig = ron::from_str(authored).expect("campaign parses");
        assert_eq!(campaign.id, "nova_protocol");
        assert_eq!(campaign.name, "Nova Protocol");
        assert_eq!(
            campaign.scenarios,
            vec![
                "shakedown_run",
                "broadside",
                "broadside_gunship",
                "lifeline",
                "final_tally",
            ],
            "member ids parse in declared order"
        );

        // Round-trips through serialize -> deserialize unchanged.
        let ron = ron::to_string(&campaign).expect("campaign serializes");
        let back: CampaignConfig = ron::from_str(&ron).expect("campaign re-parses");
        assert_eq!(back, campaign, "campaign round-trips");
    }
}
