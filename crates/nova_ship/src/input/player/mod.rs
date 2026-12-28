//! Human piloting: turns keyboard/mouse/gamepad input into ship intent. The
//! always-on flight rig drives the flight verbs (burn, roll, the STOP/GOTO/ORBIT
//! autopilot commands, RCS fine-adjust), and per-section `input_mapping`
//! bindings (thruster/turret/torpedo/railgun/mining) drive the sections. Keys
//! off the human's ship marker
//! ([`PlayerSpaceshipMarker`](nova_gameplay::markers::PlayerSpaceshipMarker)) and
//! maintains [`FlightVerbHints`] for the verb-hint HUD.
//!
//! The reserved flight-rig sources ([`flight_rig_reserved_sources`]) must not be
//! reused by content weapon bindings or flight silently double-drives; see that
//! function's note. Autopilot verbs land as [`FlightIntent`](crate::flight) /
//! [`Autopilot`](crate::flight) on the ship, consumed by
//! [`flight`](crate::flight).

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use nova_input::prelude::*;

pub(crate) mod control;
pub mod flight_rig;
mod hints;
pub mod intent;
#[cfg(test)]
pub(crate) mod test_support;
mod weapons;
mod wheel;

use control::player_control_is_suspended;
use flight_rig::{
    on_autopilot_goto_input, on_autopilot_off_input, on_autopilot_orbit_input,
    on_autopilot_stop_input, on_dock_helm_input, on_dock_input, on_flight_burn_input,
    on_flight_burn_input_completed, on_flight_burn_input_started,
    on_player_added_spawn_flight_input, on_player_removed_despawn_flight_input, on_rcs_aim,
    on_rcs_modifier_released, on_rcs_modifier_start, rebuild_flight_input_on_rebind,
    release_rcs_without_the_helm, MouseRestFloor,
};
use hints::update_flight_verb_hints;
use intent::{
    update_controller_target_rotation_torque, update_torpedo_target_input,
    update_turret_target_input,
};
use weapons::{
    on_key_binding_removed, on_mining_input, on_mining_input_binding, on_mining_input_completed,
    on_railgun_input, on_railgun_input_binding, on_railgun_input_completed, on_thruster_input,
    on_thruster_input_binding, on_thruster_input_binding_removed, on_thruster_input_completed,
    on_torpedo_input, on_torpedo_input_binding, on_torpedo_input_completed, on_turret_input,
    on_turret_input_binding, on_turret_input_completed, MiningInputMarker, RailgunInputMarker,
    ThrusterInputMarker, TorpedoInputMarker, TurretInputMarker,
};
use wheel::{on_wheel_step, on_wheel_zoom, WheelDownInput, WheelUpInput};

pub(crate) use self::{
    control::let_go_of_the_controls,
    flight_rig::{FlightInputMarker, RollLeftInput, RollRightInput},
};
pub use self::{
    control::{
        release_player_control, resume_player_control, suspend_player_control,
        PlayerControlSuspended,
    },
    flight_rig::{run_player_dock, run_player_goto, run_player_stop, run_player_travel_lock},
    hints::{FlightVerbHints, StopVerbType, VerbHint},
    weapons::{
        SectionInputBindingChanged, SpaceshipMiningInputBinding, SpaceshipRailgunInputBinding,
        SpaceshipThrusterInputBinding, SpaceshipTorpedoInputBinding, SpaceshipTurretInputBinding,
    },
};
use crate::{
    flight::prelude::MatchRefusal, input::bindings::flight_bindings,
    sections::prelude::DockPressRefusal,
};

/// The input sources and per-verb bindings, the verb hints and
/// `SpaceshipPlayerInputPlugin`.
pub mod prelude {
    pub use super::{
        release_player_control, resume_player_control, run_player_dock, run_player_goto,
        run_player_stop, run_player_travel_lock, suspend_player_control, FlightVerbHintSystems,
        FlightVerbHints, PlayerControlSuspended, SectionInputBindingChanged,
        SpaceshipMiningInputBinding, SpaceshipPlayerInputPlugin, SpaceshipRailgunInputBinding,
        SpaceshipThrusterInputBinding, SpaceshipTorpedoInputBinding, SpaceshipTurretInputBinding,
        StopVerbType, VerbHint,
    };
}

/// The `Update` pass that resolves [`FlightVerbHints`] from the live world,
/// inside [`SpaceshipInputSystems`](super::SpaceshipInputSystems). A plugin
/// that changes the player's ship within a frame (a Load putting the dock
/// back) orders before it, so the HUD draws that frame's verbs.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FlightVerbHintSystems;

/// Raise the `Flight` context while a flight action can actually be heard.
///
/// Two halves, because flight goes quiet two ways. The rig entity is spawned
/// and despawned with `PlayerSpaceshipMarker`, so with no player ship there is
/// nothing listening at all; and every other surface blocks flight, so
/// while the interface or the pause overlay holds the screen a flight key is
/// read by whatever is up instead - `W` pans the viewer rather than burning.
///
/// A Load's hold blocks it too: the player gets the helm on the frame the
/// hold drops, and a key pressed under the loading screen is not replayed
/// into the restored world.
///
/// `PauseStates` belongs to `AppBuilder`, and a test rig that adds this plugin
/// alone has no pause state to read. Absent means nothing can freeze the ship.
fn sync_flight_context(
    player: Query<(), With<nova_gameplay::markers::PlayerSpaceshipMarker>>,
    pause: Option<Res<State<nova_gameplay::PauseStates>>>,
    freeze: Option<Res<nova_gameplay::freeze::ClockFreeze>>,
    control: Option<Res<PlayerControlSuspended>>,
    mut active: ResMut<ActiveContexts>,
) {
    let frozen = pause.is_some_and(|state| state.get().blocks_flight())
        || nova_gameplay::freeze::ClockFreeze::is_resuming(freeze.as_deref())
        || player_control_is_suspended(control);
    ActiveContexts::sync(
        &mut active,
        ActionContext::Flight,
        !player.is_empty() && !frozen,
    );
}

/// Wires human input for the player ship: the flight rig, weapon fire bindings,
/// autopilot verbs and RCS. Added by
/// [`SpaceshipInputPlugin`](super::SpaceshipInputPlugin).
pub struct SpaceshipPlayerInputPlugin;

impl Plugin for SpaceshipPlayerInputPlugin {
    fn build(&self, app: &mut App) {
        trace!("SpaceshipPlayerInputPlugin: build");

        app.register_input_actions(flight_bindings());
        app.add_input_modifier::<MouseRestFloor>();
        app.init_resource::<PlayerControlSuspended>();
        app.register_type::<PlayerControlSuspended>();
        app.add_systems(PreUpdate, sync_flight_context);
        app.add_message::<SectionInputBindingChanged>();
        // The MATCH chord's refusals; the flight plugin registers it too.
        app.add_message::<MatchRefusal>();
        // The DOCK press's refusals; the docking plugin registers it too.
        app.add_message::<DockPressRefusal>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_player_added_spawn_flight_input);
        app.add_systems(
            Update,
            rebuild_flight_input_on_rebind.run_if(resource_changed::<InputBindings>),
        );
        app.add_observer(on_player_removed_despawn_flight_input);
        app.add_observer(on_flight_burn_input);
        app.add_observer(on_flight_burn_input_started);
        app.add_observer(on_flight_burn_input_completed);
        app.add_observer(on_autopilot_stop_input);
        app.add_observer(on_autopilot_goto_input);
        app.add_observer(on_autopilot_orbit_input);
        app.add_observer(on_autopilot_off_input);
        app.add_observer(on_dock_input);
        app.add_observer(on_dock_helm_input);
        app.add_observer(on_rcs_modifier_start);
        app.add_observer(on_rcs_modifier_released);
        app.add_observer(on_rcs_aim);
        app.add_observer(on_wheel_step::<WheelUpInput>);
        app.add_observer(on_wheel_step::<WheelDownInput>);
        app.add_observer(on_wheel_zoom::<WheelUpInput>);
        app.add_observer(on_wheel_zoom::<WheelDownInput>);

        app.add_input_context::<ThrusterInputMarker>();
        app.add_observer(on_thruster_input_binding);
        app.add_observer(on_thruster_input_binding_removed);
        app.add_observer(on_key_binding_removed::<SpaceshipTurretInputBinding, TurretInputMarker>);
        app.add_observer(
            on_key_binding_removed::<SpaceshipTorpedoInputBinding, TorpedoInputMarker>,
        );
        app.add_observer(
            on_key_binding_removed::<SpaceshipRailgunInputBinding, RailgunInputMarker>,
        );
        app.add_observer(on_key_binding_removed::<SpaceshipMiningInputBinding, MiningInputMarker>);
        app.add_observer(on_thruster_input);
        app.add_observer(on_thruster_input_completed);

        app.add_input_context::<TurretInputMarker>();
        app.add_observer(on_turret_input_binding);
        app.add_observer(on_turret_input);
        app.add_observer(on_turret_input_completed);

        app.add_input_context::<TorpedoInputMarker>();
        app.add_observer(on_torpedo_input_binding);
        app.add_observer(on_torpedo_input);
        app.add_observer(on_torpedo_input_completed);

        app.add_input_context::<RailgunInputMarker>();
        app.add_observer(on_railgun_input_binding);
        app.add_observer(on_railgun_input);
        app.add_observer(on_railgun_input_completed);

        app.add_input_context::<MiningInputMarker>();
        app.add_observer(on_mining_input_binding);
        app.add_observer(on_mining_input);
        app.add_observer(on_mining_input_completed);

        app.init_resource::<FlightVerbHints>();
        app.register_type::<FlightVerbHints>();

        app.add_systems(
            Update,
            (
                update_controller_target_rotation_torque,
                update_torpedo_target_input.after(super::targeting::SpaceshipTargetingSystems),
                update_flight_verb_hints
                    .after(super::targeting::SpaceshipTargetingSystems)
                    .in_set(FlightVerbHintSystems),
                // `drives` is written on the fixed clock, which runs ahead of
                // `Update` each frame.
                release_rcs_without_the_helm,
            )
                .in_set(super::SpaceshipInputSystems),
        );
        // The turret feed reads the lock, focus and component state, so it
        // runs after the targeting chain, and after the point-defence chain
        // that takes mounts off it this tick. Fixed, not Update: the aim
        // chain in `TurretSectionSystems` branches on what it writes.
        app.add_systems(
            FixedUpdate,
            update_turret_target_input
                .after(super::targeting::SpaceshipTargetingSystems)
                .after(super::point_defense::SpaceshipPointDefenseSystems)
                .in_set(super::SpaceshipInputSystems),
        );
    }
}

#[cfg(test)]
mod context_tests {
    use bevy::state::app::StatesPlugin;
    use nova_gameplay::{markers::PlayerSpaceshipMarker, PauseStates};

    use super::*;

    fn rig() -> App {
        let mut app = App::new();
        app.add_plugins(StatesPlugin);
        app.init_state::<PauseStates>();
        app.init_resource::<ActiveContexts>();
        app.add_systems(Update, sync_flight_context);
        app
    }

    fn flight_is_live(app: &App) -> bool {
        app.world()
            .resource::<ActiveContexts>()
            .is_live(ActionContext::Flight)
    }

    fn freeze(app: &mut App, state: PauseStates) {
        app.world_mut()
            .resource_mut::<NextState<PauseStates>>()
            .set(state);
        app.update();
    }

    /// Flight goes quiet two ways, and both have to lower the context: with no
    /// player ship there is no rig to hear a key, and behind a frozen overlay
    /// the input sets do not run, so the key reaches whatever is up instead.
    #[test]
    fn flight_is_live_only_with_a_player_ship_and_the_clocks_running() {
        let mut app = rig();
        app.update();
        assert!(!flight_is_live(&app), "no player ship, nothing listening");

        let player = app.world_mut().spawn(PlayerSpaceshipMarker).id();
        app.update();
        assert!(flight_is_live(&app));

        freeze(&mut app, PauseStates::Interface);
        assert!(
            !flight_is_live(&app),
            "the interface has the screen, so `W` pans the viewer rather than burning"
        );

        freeze(&mut app, PauseStates::Unpaused);
        assert!(flight_is_live(&app));

        freeze(&mut app, PauseStates::Paused);
        assert!(!flight_is_live(&app));

        freeze(&mut app, PauseStates::Unpaused);
        freeze(&mut app, PauseStates::Debug);
        assert!(!flight_is_live(&app), "the debug window holds flight too");

        freeze(&mut app, PauseStates::Unpaused);
        app.world_mut().entity_mut(player).despawn();
        app.update();
        assert!(!flight_is_live(&app), "the rig despawns with the marker");
    }

    #[test]
    fn cinematic_suspension_lowers_only_the_flight_context() {
        let mut app = rig();
        app.world_mut().spawn(PlayerSpaceshipMarker);
        app.update();
        assert!(flight_is_live(&app));

        app.world_mut()
            .insert_resource(PlayerControlSuspended(true));
        app.update();
        let active = app.world().resource::<ActiveContexts>();
        assert!(!active.is_live(ActionContext::Flight));
        assert!(
            active.is_live(ActionContext::Always),
            "pause, menu, and explicit always-live cinematic controls remain available"
        );

        app.world_mut()
            .insert_resource(PlayerControlSuspended(false));
        app.update();
        assert!(flight_is_live(&app));
    }
}
