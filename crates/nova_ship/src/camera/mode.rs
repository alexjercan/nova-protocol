//! Camera mode and stance: derive [`SpaceshipCameraControlMode`] and
//! [`WeaponsRaised`] from the held inputs each frame, move the active-rig
//! marker to match, and route the look input onto whichever rig is live.

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use nova_gameplay::{
    prelude::*,
    transform::prelude::{PointRollInput, PointRotationInput},
};
use nova_input::prelude::{InputBindings, InputSources};

use super::rig::{
    CameraInputRotate, CombatInput, FreeLookInput, SpaceshipCameraFreeLookInputMarker,
    SpaceshipCameraInputMarker, SpaceshipCameraNormalInputMarker, SpaceshipCameraTurretInputMarker,
    SpaceshipRotationInputActiveMarker,
};
use crate::{
    input::player::{RollLeftInput, RollRightInput},
    prelude::*,
};

/// The manual roll rate while Q or E is held, in radians per second.
///
/// A quarter turn a second sits inside the hull turn-rate band the command
/// slew follows (`FlightSettings` 10 to 240 deg/s): a light hull keeps up
/// with the view, and a heavy one trails it the way it trails the mouse.
pub(crate) const MANUAL_ROLL_RATE: f32 = core::f32::consts::FRAC_PI_2;

/// The mode that the camera is currently in for controlling the spaceship.
///
/// Derived each frame from the HELD state of the mode inputs (Turret while
/// RMB/CombatInput is held, else FreeLook while Alt/FreeLookInput is held, else
/// Normal). Memoryless by design: any press/release order in any nesting lands
/// on the right mode, which last-writer-wins observers cannot guarantee - an
/// Alt-release while RMB is held stomps the mode back to Normal. `PartialEq` +
/// `set_if_neq` keep `is_changed()` meaningful for the rig-sync system.
#[derive(Resource, Default, Clone, Debug, PartialEq, Eq)]
pub enum SpaceshipCameraControlMode {
    /// Default flight framing; look input steers the ship.
    #[default]
    Normal,
    /// Look around freely without steering the ship (Alt held).
    FreeLook,
    /// Aim mode: look input drives manual turret aim (RMB held).
    Turret,
}

/// Weapons-raised: the gameplay-facing flag for "the player is holding the
/// combat stance" (RMB/CombatInput held), derived each frame onto the PLAYER
/// ship root alongside the camera mode. Gameplay consumers (the radar slot
/// latch, the weapons safety, manual turret aim) read THIS component, never the
/// camera enum: the enum is a camera concern, and routing gameplay off it is a
/// known bug class. Living on the ship root means a respawn starts lowered for
/// free. The wheel's `PreUpdate` observers read the combat action itself: this
/// flag is derived in `Update`, so it lags a same-frame RMB edge for them.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Reflect)]
#[reflect(Component)]
pub struct WeaponsRaised(pub bool);

pub(super) fn sync_spaceship_control_mode(
    mut commands: Commands,
    mode: Res<SpaceshipCameraControlMode>,
    _spaceship: Single<&Transform, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    // The OUTGOING rig: the marker still sits on the rig being left this
    // frame (marker moves below are command-flushed), so its output is the
    // live look at transition time - the seed for the incoming rig. Seeding
    // unconditionally from the NORMAL rig instead snaps a raise out of
    // FreeLook to wherever that rig last pointed rather than to the flanker
    // being looked at.
    active_output: Query<
        &PointRotationOutput,
        (
            With<SpaceshipCameraInputMarker>,
            With<SpaceshipRotationInputActiveMarker>,
        ),
    >,
    spaceship_input_rotation: Single<Entity, With<SpaceshipCameraNormalInputMarker>>,
    spaceship_input_free_look: Single<Entity, With<SpaceshipCameraFreeLookInputMarker>>,
    spaceship_input_turret: Single<Entity, With<SpaceshipCameraTurretInputMarker>>,
    mut q_rate: Query<&mut PointRotationInput, With<SpaceshipCameraInputMarker>>,
) {
    if !mode.is_changed() {
        return;
    }

    // Every rig integrates its rate each frame, live or not, and the mouse
    // only writes the live one. A rate left on the Normal rig turned the hull
    // for as long as the mouse kept moving in the other mode.
    for mut rate in &mut q_rate {
        **rate = Vec2::ZERO;
    }

    let seed = active_output
        .iter()
        .next()
        .map(|output| **output)
        .unwrap_or_default();
    let spaceship_input_rotation = spaceship_input_rotation.into_inner();
    let spaceship_input_free_look = spaceship_input_free_look.into_inner();
    let spaceship_input_combat = spaceship_input_turret.into_inner();

    match *mode {
        // The NORMAL rig is deliberately never re-seeded on return: it drives
        // the SHIP's PD rotation, and seeding it from a free-look/turret
        // direction would steer the hull to wherever the player was looking.
        SpaceshipCameraControlMode::Normal => {
            commands
                .entity(spaceship_input_rotation)
                .insert(SpaceshipRotationInputActiveMarker);
            commands
                .entity(spaceship_input_free_look)
                .remove::<SpaceshipRotationInputActiveMarker>();
            commands
                .entity(spaceship_input_combat)
                .remove::<SpaceshipRotationInputActiveMarker>();
        }
        SpaceshipCameraControlMode::FreeLook => {
            commands
                .entity(spaceship_input_rotation)
                .remove::<SpaceshipRotationInputActiveMarker>();
            commands
                .entity(spaceship_input_free_look)
                .insert(PointRotation {
                    initial_rotation: seed,
                })
                .insert(SpaceshipRotationInputActiveMarker);
            commands
                .entity(spaceship_input_combat)
                .remove::<SpaceshipRotationInputActiveMarker>();
        }
        SpaceshipCameraControlMode::Turret => {
            commands
                .entity(spaceship_input_rotation)
                .remove::<SpaceshipRotationInputActiveMarker>();
            commands
                .entity(spaceship_input_free_look)
                .remove::<SpaceshipRotationInputActiveMarker>();
            commands
                .entity(spaceship_input_combat)
                .insert(PointRotation {
                    initial_rotation: seed,
                })
                .insert(SpaceshipRotationInputActiveMarker);
        }
    }
    // The ChaseCamera fields themselves (offset/focus/smoothing) are owned by
    // `update_camera_rig`, chained after this system - never re-inserted (an
    // insert would fire the chase rig's observer and reset the anchor to the origin for
    // a frame, the visible snap this system's history fixed), and never
    // written only-on-change (a respawned camera would lose them).
}

pub(super) fn on_rotation_input(
    fire: On<Fire<CameraInputRotate>>,
    mut q_input: Query<
        &mut PointRotationInput,
        (
            With<SpaceshipCameraInputMarker>,
            With<SpaceshipRotationInputActiveMarker>,
        ),
    >,
    q_rcs: Query<(), (With<PlayerSpaceshipMarker>, With<RcsActive>)>,
    pause: Res<State<nova_gameplay::PauseStates>>,
    freeze: Option<Res<nova_gameplay::freeze::ClockFreeze>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    // Observers bypass system-set gating; freeze intent changes while the
    // pause overlay is up or a Load holds the restored world. Releases stay
    // ungated so held keys clear cleanly during a pause.
    //
    // Frozen, the rate is ZEROED rather than skipped, for the reason RCS
    // zeroes it below: the integrator applies the rate every frame, so a rate
    // left from a mouse moving as a surface opened kept turning the view while
    // the mouse moved over the pane or the Nova Debug window.
    if pause.get().blocks_flight()
        || nova_gameplay::freeze::ClockFreeze::is_resuming(freeze.as_deref())
    {
        for mut input in &mut q_input {
            if **input != Vec2::ZERO {
                **input = Vec2::ZERO;
            }
        }
        return;
    }
    if crate::input::player::control::player_control_is_suspended(control) {
        return;
    }

    // While RCS fine-adjust is held the mouse is repurposed to translation to
    // translation, so it must not orbit the camera either. ZERO the rig rate
    // rather than merely skipping the write: `point_rotation_update_system`
    // integrates the rate every frame, so a stale nonzero value left over from
    // a mouse that was moving at the moment SHIFT was pressed would keep
    // drifting the view. Held at zero, the rig quat stays at the frozen
    // heading, so the helm resumes on exit without a snap (no re-seed, unlike
    // the autopilot).
    if !q_rcs.is_empty() {
        for mut input in &mut q_input {
            **input = Vec2::ZERO;
        }
        return;
    }

    for mut input in &mut q_input {
        **input = fire.value;
    }
}

pub(super) fn on_rotation_input_completed(
    _: On<Complete<CameraInputRotate>>,
    mut q_input: Query<&mut PointRotationInput, With<SpaceshipCameraInputMarker>>,
) {
    for mut input in &mut q_input {
        **input = Vec2::ZERO;
    }
}

/// The one nonzero writer of the Normal rig's [`PointRollInput`]: E minus Q,
/// held, at [`MANUAL_ROLL_RATE`]. Positive (E) rolls clockwise as seen from
/// behind. The integrator consumes each write, so a frame this system skips
/// (a scenario load gates its set) rolls nothing.
///
/// Recomputed from the held keys every frame, so a release, a focus loss or a
/// context going quiet clears it with no Complete edge to miss. It writes zero
/// on every path where the mouse may not steer the hull: paused, control
/// suspended, RCS held, an autopilot owning the command, or another rig
/// (FreeLook, Turret) holding the look.
pub(super) fn apply_roll_input(
    time: Res<Time>,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
    q_left: Query<&TriggerState, With<Action<RollLeftInput>>>,
    q_right: Query<&TriggerState, With<Action<RollRightInput>>>,
    q_held_helm: Query<
        (),
        (
            With<PlayerSpaceshipMarker>,
            Or<(With<RcsActive>, With<Autopilot>)>,
        ),
    >,
    mut q_rig: Query<
        (&mut PointRollInput, Has<SpaceshipRotationInputActiveMarker>),
        With<SpaceshipCameraNormalInputMarker>,
    >,
) {
    let free = !pause.get().blocks_flight()
        && !crate::input::player::control::player_control_is_suspended(control)
        && q_held_helm.is_empty();
    let direction = match (action_held(&q_left), action_held(&q_right)) {
        (false, true) => 1.0,
        (true, false) => -1.0,
        _ => 0.0,
    };
    for (mut roll, active) in &mut q_rig {
        let next = if free && active {
            direction * MANUAL_ROLL_RATE * time.delta_secs()
        } else {
            0.0
        };
        if **roll != next {
            **roll = next;
        }
    }
}

/// Whether a held bool action currently fires, read from its action entity's
/// state (the `cycle_modifier_held` pattern - a plain Down-conditioned action
/// reports `Fired` while its key is held).
pub(crate) fn action_held<A: InputAction>(q: &Query<&TriggerState, With<Action<A>>>) -> bool {
    q.iter().any(|&state| state == TriggerState::Fired)
}

/// Derive the camera control mode AND the weapons-raised flag from the HELD
/// state of the mode inputs, each frame: Turret while CombatInput is held
/// (priority), else FreeLook while FreeLookInput is held, else Normal. Replaces
/// the four last-writer-wins observers: memoryless, so nested holds (Alt during
/// RMB, either release order) always land on the right mode, and a
/// press+release entirely inside a pause leaves no trace - the state after
/// unpause is a function of what is held NOW. Deliberately not pause-gated,
/// like the camera chain it heads: the mode is a camera concern, and every
/// gameplay consumer of [`WeaponsRaised`] is pause-gated itself.
///
/// While the player ship is [`WeaponsHot`], a free look hold counts only
/// through a keyboard or mouse source. The pad's free look button is the
/// torpedo default, and a bay launches only while the weapons are hot, so one
/// pad press must not launch and look away. The source is read off the button
/// state through the `free_look` binding, not off the device used last.
pub(super) fn derive_control_mode_and_raised(
    mut commands: Commands,
    mut mode: ResMut<SpaceshipCameraControlMode>,
    q_combat: Query<&TriggerState, With<Action<CombatInput>>>,
    q_free_look: Query<&TriggerState, With<Action<FreeLookInput>>>,
    control: Option<Res<PlayerControlSuspended>>,
    sources: InputSources,
    bindings: Option<Res<InputBindings>>,
    mut q_ship: Query<
        (Entity, Option<&mut WeaponsRaised>, Option<&WeaponsHot>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
) {
    let suspended = crate::input::player::control::player_control_is_suspended(control);
    let combat_held = !suspended && action_held(&q_combat);
    let hot = q_ship
        .iter()
        .any(|(_, _, hot)| hot.is_some_and(|hot| hot.0));
    let free_look_held = action_held(&q_free_look)
        && (!hot
            || bindings
                .as_deref()
                .and_then(|bindings| bindings.get("free_look"))
                .is_some_and(|action| sources.pressed_desk(action)));
    let next = if combat_held {
        SpaceshipCameraControlMode::Turret
    } else if !suspended && free_look_held {
        SpaceshipCameraControlMode::FreeLook
    } else {
        SpaceshipCameraControlMode::Normal
    };
    mode.set_if_neq(next);

    // The raised flag mirrors the combat hold onto the player ship root
    // (self-healing insert: a fresh ship starts lowered and gains the flag on
    // its first frame).
    for (ship, raised, _) in &mut q_ship {
        match raised {
            Some(mut raised) => {
                raised.set_if_neq(WeaponsRaised(combat_held));
            }
            None => {
                commands.entity(ship).insert(WeaponsRaised(combat_held));
            }
        }
    }
}
