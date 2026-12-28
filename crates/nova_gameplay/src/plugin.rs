//! The gameplay composition root: [`NovaGameplayPlugin`] adds every shared
//! gameplay plugin (integrity, damage, gravity, relations, the button voice,
//! juice, transform, lifetime, mesh, settings) over the `nova_sound` engine,
//! plus the third-party plugins the whole game builds on (avian3d physics with [`ProjectileHooks`] collision hooks,
//! `bevy_hanabi` particles, and `bevy_rand` entropy). Every gameplay layer it
//! composes is nova's own. It also declares the top-level [`SpaceshipSystems`]
//! brackets; `nova_ship` chains its per-subsystem sets inside them.
//!
//! See the architecture wiki for how this crate sits between `nova_core`
//! (wiring) and its neighbors.

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_rand::prelude::*;

use crate::prelude::*;

/// Glob-import surface: `use nova_gameplay::plugin::prelude::*`.
pub mod prelude {
    pub use super::{NovaGameplayPlugin, SpaceshipSystems};
}

/// Top-level ordering brackets for gameplay: every per-subsystem set
/// (`nova_ship`'s `SpaceshipInputSystems`, `SpaceshipSectionSystems`, and the
/// rest) chains between [`First`](SpaceshipSystems::First) and
/// [`Last`](SpaceshipSystems::Last) in both `Update` and `FixedUpdate`. Use
/// these to run a system strictly before or after all of gameplay in a frame.
/// Declared here rather than in `nova_ship` so a ship-less app (the editor's
/// scenery, a headless harness) can still bracket against gameplay.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum SpaceshipSystems {
    /// Runs before every gameplay subsystem set in the frame.
    First,
    /// Runs after every gameplay subsystem set in the frame.
    Last,
}

/// Composes the shared gameplay layer into one `App`. Add `nova_ship`'s
/// `NovaShipPlugin` after it for a flyable, fightable ship; `AppBuilder` wires
/// both for the full game and the examples add them directly.
#[derive(Default, Clone, Debug)]
pub struct NovaGameplayPlugin {
    /// Whether the render-side plugins are added: the `nova_ui` wiring and
    /// hanabi particles. `false` for headless / harness runs that only need the
    /// simulation. The HUD (`nova_hud`) and the ship (`nova_ship`) are peer
    /// crates, so whoever adds them applies the same gate.
    pub render: bool,
}

impl Plugin for NovaGameplayPlugin {
    fn build(&self, app: &mut App) {
        // We need to enable the physics plugins to have access to RigidBody and other components.
        // We will also disable gravity for this example, since we are in space, duh.
        app.add_plugins(PhysicsPlugins::default().with_collision_hooks::<ProjectileHooks>());
        app.add_plugins(crate::step_poses::StepPosesPlugin);
        app.add_plugins(crate::easing_endpoint::EasingEndpointPlugin);
        app.add_plugins(crate::contact_drop::ContactDropPlugin);
        app.add_plugins(crate::contact_model::ContactModelPlugin);
        app.add_plugins(crate::position_carry::PositionCarryPlugin);
        app.add_plugins(crate::contact_carry::ContactCarryPlugin);
        app.add_plugins(crate::cargo_mass::CargoMassPlugin);
        app.add_plugins(PhysicsPickingPlugin);
        app.insert_resource(Gravity::ZERO);

        // The mode the main menu hands off to Playing with; defaults to Sandbox so
        // menu-less apps (all the examples) keep the pre-menu editor behavior.
        app.init_resource::<crate::GameMode>();
        app.init_resource::<crate::markers::PlayerControlSwitch>();
        app.register_type::<crate::GameMode>();

        // Escape is a back gesture before it is a pause gesture; whichever
        // scene surface is up says so here (see `EscapeOwner`).
        app.init_resource::<crate::EscapeOwner>();
        app.register_type::<crate::EscapeOwner>();

        // Who is holding the world still, and whether this attempt was ever
        // armed for cheats. Both outlive the surfaces that write them, so they
        // are owned here rather than by the pause menu or the terminal.
        app.init_resource::<crate::freeze::ClockFreeze>();
        app.init_resource::<crate::interface_time::InterfaceTimeType>();
        app.register_type::<crate::interface_time::InterfaceTimeType>();
        app.register_type::<crate::freeze::ClockFreeze>();
        app.init_resource::<crate::cheats::RunCheats>();
        app.register_type::<crate::cheats::RunCheats>();

        // Mission state, not HUD state: the scenario loader writes it whether or
        // not anything renders it, so it is owned here rather than by the
        // render-gated HUD.
        app.init_resource::<crate::objectives::GameObjectives>();

        // The player's civilization relations, the role goal's record and its
        // progress: the world layer moves them, but the interface reads them
        // in every app, so an app with its own game plugins still gets empty
        // tables.
        app.init_resource::<crate::civilization::CivilizationRelations>();
        app.init_resource::<crate::goal::GoalRecord>();
        app.init_resource::<crate::goal::GoalProgress>();

        // Mints CargoCanisterRuntimeId for every mined and jettisoned canister.
        // Shared by nova_ship (jettison) and nova_scenario (mining), so it is
        // owned here rather than by either. Runs for the life of the app: not
        // reset on scenario load, retry, or New Game.
        app.init_resource::<crate::inventory::CargoCanisterIdAllocator>();

        // Random number generator: OS entropy for play, one seed for a
        // replayable run (`NOVA_SEED`).
        match crate::settings::seed_from_env() {
            Some(seed) => app.add_plugins(EntropyPlugin::<WyRand>::with_seed(seed.to_le_bytes())),
            None => app.add_plugins(EntropyPlugin::<WyRand>::default()),
        };

        // Hanabi particles run on every target: native, and wasm via the WebGPU
        // backend (compute shaders; see nova_core's wasm webgpu feature).
        if self.render {
            app.add_plugins(bevy_hanabi::HanabiPlugin);
        }

        // Point Rotation Plugin to convert linear movement to a target rotation
        app.add_plugins(crate::transform::prelude::PointRotationPlugin);
        // for debug to have a random orbiting object
        app.add_plugins(crate::transform::prelude::SphereRandomOrbitPlugin);
        // Rotation Plugin for the turret facing direction
        app.add_plugins(crate::transform::prelude::SmoothLookRotationPlugin);
        // Sphere Orbit Plugin
        app.add_plugins(crate::transform::prelude::SphereOrbitPlugin);
        app.add_plugins(crate::transform::prelude::DirectionalSphereOrbitPlugin);
        // Other helper plugins
        app.add_plugins(crate::lifetime::TempEntityPlugin);
        app.add_plugins(crate::lifetime::DespawnEntityPlugin);
        // UI Plugins. The menu and editor want the same app-global UI wiring;
        // whoever gets there first adds it.
        if self.render && !app.is_plugin_added::<nova_ui::NovaUiPlugin>() {
            app.add_plugins(nova_ui::NovaUiPlugin);
        }

        // Core Plugins for simulation
        app.add_plugins(crate::integrity::NovaIntegrityPlugin);
        app.add_plugins(crate::damage::NovaDamagePlugin);
        app.add_plugins(crate::gravity::NovaGravityPlugin);
        app.add_plugins(crate::hostility::NovaHostilityPlugin);
        app.add_plugins(crate::rounds::NovaRoundPlugin);
        // The audio engine builds before every plugin that plays a sound.
        // `AppBuilder` adds it ahead of this plugin; an app that skips the
        // builder (the examples, the test rigs) gets it here.
        if !app.is_plugin_added::<nova_sound::NovaSoundPlugin>() {
            app.add_plugins(nova_sound::NovaSoundPlugin);
        }
        if !app.is_plugin_added::<crate::button_cue::ButtonCuePlugin>() {
            app.add_plugins(crate::button_cue::ButtonCuePlugin);
        }
        add_sound_freeze(app);
        add_sound_listener(app);
        app.add_plugins(crate::juice::NovaJuicePlugin);
        app.add_plugins(crate::transient_light::TransientLightPlugin);
        app.add_plugins(crate::settings::NovaSettingsPlugin);

        if !app.is_plugin_added::<bevy::diagnostic::FrameTimeDiagnosticsPlugin>() {
            app.add_plugins(bevy::diagnostic::FrameTimeDiagnosticsPlugin::default());
        }
    }
}

/// The audio engine's freeze hook. Audio sinks do not follow `Time<Virtual>`:
/// without this a loop keeps roaring at its last volume behind a frozen sim.
/// Every overlay that stops the world needs it - the pause overlay, the command
/// modal, the debug window, and the TAB interface when the player has it stop
/// time - and the end of `Playing` retires the world voices.
fn add_sound_freeze(app: &mut App) {
    for frozen in [
        crate::PauseStates::Paused,
        crate::PauseStates::Commands,
        crate::PauseStates::Debug,
    ] {
        app.add_systems(OnEnter(frozen), nova_sound::pause_world_voices);
        app.add_systems(OnExit(frozen), nova_sound::resume_world_voices);
    }
    app.add_systems(
        OnEnter(crate::PauseStates::Interface),
        nova_sound::pause_world_voices.run_if(not(crate::interface_time::world_runs)),
    );
    app.add_systems(
        OnExit(crate::PauseStates::Interface),
        nova_sound::resume_world_voices,
    );
    app.add_systems(
        OnExit(crate::GameStates::Playing),
        nova_sound::stop_world_voices,
    );
}

/// The audio engine's listener hook: the engine hears the world from the
/// entity carrying `SoundListenerAnchor`, and the player's ship is that entity.
/// Without a player ship the engine hears from the camera.
fn add_sound_listener(app: &mut App) {
    app.add_observer(
        |add: On<Add<PlayerSpaceshipMarker>>, mut commands: Commands| {
            commands
                .entity(add.entity)
                .try_insert(nova_sound::SoundListenerAnchor);
        },
    );
    app.add_observer(
        |remove: On<Remove<PlayerSpaceshipMarker>>, mut commands: Commands| {
            commands
                .entity(remove.entity)
                .try_remove::<nova_sound::SoundListenerAnchor>();
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ONE seeded `GlobalRng`, provided here and nowhere else.
    ///
    /// Every gameplay system that needs randomness takes it as
    /// `Option<Single<&mut WyRand, With<GlobalRng>>>` and creates nothing of its
    /// own, so a second entropy plugin anywhere in the assembly does not make
    /// two RNGs - it makes every one of those systems stop finding one, and
    /// destroyed sections quietly keep their colliders. That failure is a
    /// composition mistake and this is where it is caught.
    #[test]
    fn the_gameplay_assembly_provides_exactly_one_global_rng() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            bevy::asset::AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            bevy::audio::AudioPlugin::default(),
        ));
        app.add_plugins(NovaGameplayPlugin { render: false });
        app.finish();

        let mut rngs = app.world_mut().query_filtered::<(), With<GlobalRng>>();
        assert_eq!(
            rngs.iter(app.world()).count(),
            1,
            "gameplay must compose exactly one seeded GlobalRng"
        );
    }

    /// The engine knows no game state, so a frozen overlay reaches the voices
    /// only through this wiring: every frozen `PauseStates` holds the world
    /// voices, and a handover between two frozen overlays keeps them held.
    /// The listener stands on the player's ship for as long as it is the
    /// player's, and on nothing once it is not.
    #[test]
    fn the_player_ship_carries_the_sound_listener() {
        let mut app = App::new();
        add_sound_listener(&mut app);
        let ship = app.world_mut().spawn(PlayerSpaceshipMarker).id();
        app.update();
        assert!(app
            .world()
            .entity(ship)
            .contains::<nova_sound::SoundListenerAnchor>());

        app.world_mut()
            .entity_mut(ship)
            .remove::<PlayerSpaceshipMarker>();
        app.update();
        assert!(!app
            .world()
            .entity(ship)
            .contains::<nova_sound::SoundListenerAnchor>());
    }

    #[test]
    fn every_frozen_pause_state_freezes_the_world_voices() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            AssetPlugin::default(),
            bevy::state::app::StatesPlugin,
        ));
        app.init_asset::<AudioSource>();
        app.add_plugins(nova_sound::NovaSoundPlugin);
        app.init_state::<crate::GameStates>();
        app.init_state::<crate::PauseStates>();
        app.insert_resource(crate::interface_time::InterfaceTimeType::Stops);
        add_sound_freeze(&mut app);
        let frozen = |app: &App| app.world().resource::<nova_sound::SoundFreeze>().0;

        app.update();
        assert!(!frozen(&app), "a running sim holds nothing");
        for state in [
            crate::PauseStates::Paused,
            crate::PauseStates::Commands,
            crate::PauseStates::Interface,
            crate::PauseStates::Debug,
        ] {
            app.world_mut()
                .resource_mut::<NextState<crate::PauseStates>>()
                .set(state);
            app.update();
            assert!(frozen(&app), "{state:?} holds the world voices");
        }
        app.world_mut()
            .resource_mut::<NextState<crate::PauseStates>>()
            .set(crate::PauseStates::Unpaused);
        app.update();
        assert!(!frozen(&app), "closing the overlay lets them play");

        app.insert_resource(crate::interface_time::InterfaceTimeType::Runs);
        app.world_mut()
            .resource_mut::<NextState<crate::PauseStates>>()
            .set(crate::PauseStates::Interface);
        app.update();
        assert!(!frozen(&app), "an interface the world runs behind is heard");
    }
}
