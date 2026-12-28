//! `nova_gameplay` is the shared gameplay layer: what every playable thing in
//! the world is made of, with no knowledge of the ship built on top of it.
//! `NovaGameplayPlugin` composes it and owns the top-level [`GameStates`] state
//! machine and the physics, entropy and particle registrations its peers build
//! on. The modules are `integrity` and `damage` (health, disable, destroy),
//! `gravity` (gravity wells), `inventory` (the items a ship carries),
//! `cargo_mass` (their mass, added to the ship's physics mass),
//! `crafting` (the recipes a ship crafts items by),
//! `button_cue` (the button voice over `nova_sound`), `juice` (combat
//! feedback) over the reusable trauma rig in `shake` and the burst in
//! `impact_spark`, `objectives` (the mission objective list and its
//! conveyance tags), `mesh` and `transform` (the mesh
//! toolkit and the rotation/orbit rigs), `markers` and `projectile_hooks` (the
//! entity vocabulary the layers above tag with), `lifetime` and `cooldown`
//! (transient entities and the countdowns that gate actions), `math`,
//! `relations`, `beacon`, `asset_ref` and `settings` (graphics presets and
//! the harness mute hand-over), `transient_light` (the capped brief lights combat throws),
//! `soft_dot` (the round mask every glowing billboard is drawn through),
//! `render_target` (the WebGL2-safe offscreen render-to-texture recipe every
//! viewer above this crate is born through), `interface_features` (the tabs
//! and views a run shows), `bounds` (how big a body
//! looks: the solid-collider subtree walk the HUD and the editor both size
//! from), `chart` (the player's chart of a streamed world, which the Map
//! reads and a world save carries), `jobs` (station job boards and the
//! player's held jobs, saved beside the chart), `encounter` (the authored
//! encounters, the seeded draw that picks one and the record a save
//! carries) and `hash` (the reproducible FNV-1a derivation every seeded look is
//! drawn from). Nova owns all of it, engine layers included: health, damage and
//! destruction (`integrity`), the transform rigs and the mesh toolkit were vendored in from the shared-helpers crate and are nova's to
//! shape now.
//!
//! The ship itself - `sections`, `input`, `flight`, `camera`, `physics` and the
//! ship's soundtrack - is the peer crate `nova_ship`, which depends on this one.
#![warn(missing_docs)]

use bevy::prelude::*;
pub use nova_lang;

pub mod asset_ref;
pub mod beacon;
pub mod bounds;
pub mod button_cue;
pub mod cargo;
pub mod cargo_mass;
pub mod chart;
pub mod cheats;
pub mod civilization;
pub mod clock;
pub mod consumable;
pub mod contact_carry;
pub mod contact_drop;
pub mod contact_model;
pub mod cooldown;
pub mod crafting;
pub mod damage;
pub mod easing_endpoint;
pub mod encounter;
pub mod freeze;
pub mod goal;
pub mod gravity;
pub mod hash;
pub mod hostility;
pub mod impact_sound;
pub mod impact_spark;
pub mod integrity;
pub mod interface_features;
pub mod interface_time;
pub mod inventory;
mod item_category_icons;
pub mod job_design;
pub mod jobs;
pub mod juice;
pub mod lifetime;
pub mod markers;
pub mod market;
pub mod math;
pub mod mesh;
pub mod nova_world;
pub mod objectives;
pub mod open_objectives;
pub mod pipelines;
pub mod plugin;
pub mod position_carry;
pub mod projectile_hooks;
pub mod refurbishment;
pub mod render_target;
pub mod rescue;
pub mod research;
pub mod role_icon;
pub mod rounds;
pub mod saved_refs;
pub mod settings;
pub mod shake;
pub mod soft_dot;
pub mod station_fleet;
pub mod station_visits;
pub mod step_poses;
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
pub mod transform;
pub mod transient_light;
pub mod waypoint;

/// Test-only helper for asserting on log output: a shared in-memory sink
/// installed as the thread's tracing subscriber. `EntityCommands::remove` and
/// `despawn` bake in the WARN handler at queue time (bevy_ecs
/// commands/mod.rs `queue_handled(_, warn)`), so a `FallbackErrorHandler`
/// swap can never see them - a "no stale command" regression test must
/// assert on the log itself.
///
/// Behind the same `test-support` feature as [`test_support`], and for the same
/// reason: the crates split out of this one assert on the same log.
#[cfg(any(test, feature = "test-support"))]
pub mod test_log {
    /// Cloneable in-memory log sink; every clone shares the same buffer.
    #[derive(Clone, Default)]
    pub struct CapturedLog(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

    impl CapturedLog {
        /// Everything written to the sink so far, as a lossy UTF-8 string.
        pub fn contents(&self) -> String {
            String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
        }
        /// Drops everything written so far.
        pub fn clear(&self) {
            self.0.lock().unwrap().clear();
        }
    }

    impl std::io::Write for CapturedLog {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
}

/// Glob-import surface: `use nova_gameplay::prelude::*` re-exports the public API
/// of this crate's submodules plus the top-level game-state enums.
pub mod prelude {
    // Re-export BY NAME, never by glob. A glob over a vendored engine prelude
    // used to stand here, and it dragged in the retired harness twins -
    // `AutopilotPlugin`, `AutopilotLoop`, `HarnessCompletion` - which shadow
    // nova's harness at every example's `use nova_protocol::prelude::*` and
    // boot the example INERT. The glob is gone with the dependency, but the
    // lesson outlives it: adding a name below is a decision.
    pub use super::{
        asset_ref::prelude::*, beacon::prelude::*, bounds::prelude::*, button_cue::prelude::*,
        cargo::prelude::*, chart::prelude::*, cheats::prelude::*, civilization::prelude::*,
        clock::prelude::*, consumable::prelude::*, contact_carry::prelude::*,
        contact_drop::prelude::*, contact_model::prelude::*, cooldown::prelude::*,
        crafting::prelude::*, damage::prelude::*, easing_endpoint::prelude::*,
        encounter::prelude::*, freeze::prelude::*, goal::prelude::*, gravity::prelude::*,
        hash::prelude::*, hostility::prelude::*, impact_sound::prelude::*,
        impact_spark::prelude::*, integrity::prelude::*, interface_features::prelude::*,
        interface_time::prelude::*, inventory::prelude::*, item_category_icons::ItemCategoryIcons,
        job_design::prelude::*, jobs::prelude::*, juice::prelude::*, lifetime::prelude::*,
        markers::prelude::*, market::prelude::*, math::prelude::*, mesh::prelude::*,
        nova_world::prelude::*, objectives::prelude::*, open_objectives::prelude::*,
        pipelines::prelude::*, plugin::prelude::*, position_carry::prelude::*,
        projectile_hooks::prelude::*, refurbishment::prelude::*, render_target::prelude::*,
        rescue::prelude::*, research::prelude::*, role_icon::prelude::*, rounds::prelude::*,
        saved_refs::prelude::*, settings::prelude::*, shake::prelude::*, soft_dot::prelude::*,
        station_fleet::prelude::*, station_visits::prelude::*, step_poses::prelude::*,
        transform::prelude::*, transient_light::prelude::*, waypoint::prelude::*, EscapeOwner,
        GameMode, GameStates, GuardedLeave, PauseStates, UnsavedWork,
    };
}

/// Top-level game lifecycle state.
///
/// `Loading` while assets load, `MainMenu` while the main menu (owned by `nova_menu`)
/// is up, `Playing` once the game is running. Apps without the menu (examples that
/// supply their own game plugins) go straight `Loading -> Playing`. Lives here (the
/// foundational gameplay crate) so the wiring layer (`nova_core`), the editor
/// (`nova_editor`) and the menu (`nova_menu`) can gate on it without depending on
/// each other.
#[derive(Clone, Eq, PartialEq, Debug, Hash, Default, States)]
pub enum GameStates {
    #[default]
    /// Assets are still loading; no menu or gameplay yet.
    Loading,
    /// The `nova_menu` main menu is up.
    MainMenu,
    /// The game is running.
    Playing,
}

/// Whether gameplay is frozen behind a modal overlay. Owned UI-wise by
/// `nova_menu` (ESC toggle + overlay and the `;` gesture) and
/// `nova_interface` (the TAB interface); `nova_gameplay` gates the spaceship
/// input/section system sets on `Unpaused`, and the clocks (`Time<Virtual>` +
/// `Time<Physics>`) pause on entering any frozen variant. Init'd by
/// `AppBuilder` next to [`GameStates`]. Only meaningful inside
/// `GameStates::Playing`; leaving Playing must reset it.
///
/// The command modal opens over the pause menu and the interface as well as
/// over flight, so [`PauseStates::Paused`] -> [`PauseStates::Commands`] and
/// back is a real transition: `Paused`'s hooks release on the way in and
/// re-take on the way out, which is what rebuilds the overlay the CRT covered.
/// The freeze holds are named ([`ClockFreeze`]) precisely so the handover
/// cannot leave a paused player in a running world.
#[derive(Clone, Copy, Eq, PartialEq, Debug, Hash, Default, States)]
pub enum PauseStates {
    #[default]
    /// Gameplay is running; input and section systems tick.
    Unpaused,
    /// Gameplay is frozen behind the pause overlay; the clocks are stopped.
    Paused,
    /// The TAB interface is open: the cursor is free and the flight and weapon
    /// keys are off. The world goes on or stops as
    /// [`InterfaceTimeType`](interface_time::InterfaceTimeType) says.
    Interface,
    /// Gameplay is frozen behind the `NOVA COMMANDS` CRT modal. Closing it
    /// returns to the state it was opened over.
    Commands,
    /// Gameplay is frozen behind the Nova Debug window (`nova_debug`, F11).
    /// Entered only from [`PauseStates::Unpaused`]; over any other state the
    /// window opens without changing it. Declared in every build, so a match
    /// does not change shape with the `debug` feature.
    Debug,
}

/// Whether a scene-local surface owns Escape right now, so the pause menu must
/// leave the key alone.
///
/// Escape is a BACK gesture before it is a pause gesture: in the editor it
/// leaves the parts gallery, or puts down the armed part, and only when there
/// is nothing left to back out of does it mean "pause". The scene that owns the
/// surface is the only code that knows which of those is true, but it lives
/// downstream of the pause menu and cannot reach into it - so it declares
/// ownership here instead, in `PreUpdate`, and the pause toggle reads it in
/// `Update`. A state flag rather than a per-frame claim: a claim would race the
/// toggle it is meant to suppress.
///
/// Whoever sets it is responsible for clearing it, which is why the editor
/// writes the answer unconditionally every frame rather than only when it
/// changes.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect)]
#[reflect(Resource)]
pub struct EscapeOwner(pub bool);

/// A way out of the running session that would end it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GuardedLeave {
    /// Back to the main menu.
    MainMenu,
    /// Quit the app.
    Exit,
}

/// Whether a surface holds work a leave would lose, and the leave it stopped.
///
/// Here because the editor holds the work while `nova_menu` and `nova_scenario`
/// own the ways out, and neither may depend on the editor. A leaver calls
/// [`Self::stops`] first and does nothing more when it answers true. The holder
/// reads [`Self::take_asked`], puts the question to the player, and carries the
/// leave out itself.
#[derive(Resource, Debug, Default)]
pub struct UnsavedWork {
    held: bool,
    asked: Option<GuardedLeave>,
}

impl UnsavedWork {
    /// Say whether unsaved work exists now.
    pub fn hold(&mut self, held: bool) {
        self.held = held;
    }

    /// Stop `leave` if work would be lost, and keep it for the holder to ask
    /// about. True means the caller must not go.
    pub fn stops(&mut self, leave: GuardedLeave) -> bool {
        if self.held {
            self.asked = Some(leave);
        }
        self.held
    }

    /// The stopped leave, if one is waiting to be asked about.
    pub fn take_asked(&mut self) -> Option<GuardedLeave> {
        self.asked.take()
    }
}

impl PauseStates {
    /// True when a surface has the player's hands (any
    /// non-[`Unpaused`](PauseStates::Unpaused) variant): input observers must
    /// ignore flight and weapon keys. The world may still move, see
    /// [`world_runs`](PauseStates::world_runs). Every observer guard uses this
    /// instead of comparing against a single variant, so a new surface is
    /// covered without re-auditing every guard.
    pub fn blocks_flight(&self) -> bool {
        *self != PauseStates::Unpaused
    }
}

/// Which game the main menu handed off to when it set [`GameStates::Playing`].
///
/// `Sandbox` is the default so apps that skip the menu keep the pre-menu behavior
/// (the editor comes up on entering `Playing`). Initialized by `NovaGameplayPlugin`;
/// written by the menu buttons, read on `OnEnter(GameStates::Playing)` by the editor
/// (enter only in `Sandbox`) and the menu's New Game loader (only in `NewGame`).
#[derive(Resource, Clone, Copy, Eq, PartialEq, Debug, Hash, Default, Reflect)]
#[reflect(Resource)]
pub enum GameMode {
    /// Ship editor plus its sandbox scenario (the default game).
    #[default]
    Sandbox,
    /// Jump straight into a ready-to-play scenario.
    NewGame,
}
