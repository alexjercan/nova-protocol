//! The CTRL gesture that drives the radar: hold to search and commit into a
//! slot, tap to clear staged (combat first, then travel).

use bevy::prelude::*;
use bevy_enhanced_input::prelude::{Cancel as ActionCancel, *};
use nova_gameplay::prelude::*;

use crate::{
    flight::{ship_capabilities, ShipCapabilityQuery},
    prelude::*,
};

/// One radar gesture threshold (seconds), shared by the `Hold` (radar/commit)
/// and `Tap` (clear) conditions on CTRL - deriving both from one constant is
/// what keeps the boundary frame from falling in a gap between them.
pub const RADAR_TAP_SECS: f32 = 0.25;

/// Hold CTRL: radar on (live retarget); release past the threshold commits.
#[derive(InputAction)]
#[action_output(bool)]
pub(crate) struct RadarHoldInput;

/// Tap CTRL: staged lock clear.
#[derive(InputAction)]
#[action_output(bool)]
pub(crate) struct RadarClearInput;

/// Start of the radar hold: open the search. The destination slot is NOT
/// decided here - it latches at the hold threshold, in the live search. Gated
/// on the computer's Lock capability and, like every intent observer, on the
/// pause overlay.
pub(super) fn on_radar_start(
    _: On<Start<RadarHoldInput>>,
    mut commands: Commands,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
    mut denied: MessageWriter<RadarDenied>,
    q_capabilities: ShipCapabilityQuery,
    q_ship: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
) {
    // Observers bypass system-set gating; freeze intent changes while the
    // pause overlay is up. Releases stay ungated so held keys clear cleanly
    // during a pause.
    if pause.get().blocks_flight()
        || crate::input::player::control::player_control_is_suspended(control)
    {
        return;
    }
    for ship in &q_ship {
        if !ship_capabilities(ship, &q_capabilities).lock_enabled {
            // No LOCK capability on this ship: the radar does not come
            // on - and says so (deny buzz + adornment flash).
            denied.write(RadarDenied);
            continue;
        }
        commands.entity(ship).insert(RadarState::default());
    }
}

/// Radar teardown, shared by both release paths: with the lock written live
/// under the sweep, a release has nothing to commit - it only closes the
/// search. Deliberately not pause-gated: state cleanup must always run, like
/// the release observers elsewhere.
fn close_radar_search(
    commands: &mut Commands,
    q_ship: &Query<
        Entity,
        (
            With<SpaceshipRootMarker>,
            With<PlayerSpaceshipMarker>,
            With<RadarState>,
        ),
    >,
) {
    for ship in q_ship {
        commands.entity(ship).remove::<RadarState>();
    }
}

/// Radar release past the hold threshold (`Complete`): the lock already
/// holds whatever the sweep last resolved - it sticks; just close the
/// search.
pub(super) fn on_radar_commit(
    _: On<Complete<RadarHoldInput>>,
    mut commands: Commands,
    q_ship: Query<
        Entity,
        (
            With<SpaceshipRootMarker>,
            With<PlayerSpaceshipMarker>,
            With<RadarState>,
        ),
    >,
) {
    close_radar_search(&mut commands, &q_ship);
}

/// Radar release BEFORE the hold threshold (`Cancel`): nothing was latched
/// or written yet; close the search - the same physical release fires the
/// Tap clear separately.
pub(super) fn on_radar_cancel(
    _: On<ActionCancel<RadarHoldInput>>,
    mut commands: Commands,
    q_ship: Query<
        Entity,
        (
            With<SpaceshipRootMarker>,
            With<PlayerSpaceshipMarker>,
            With<RadarState>,
        ),
    >,
) {
    close_radar_search(&mut commands, &q_ship);
}

/// The tap clear (staged): lowered - the combat lock first,
/// else the travel lock (disengaging an engaged GOTO or MATCH with it); raised - only
/// ever the combat lock. Emits [`LockClearedToast`] so the mode-scoped
/// gesture is legible on the HUD.
#[expect(
    clippy::type_complexity,
    reason = "one query term per lock the tap clears"
)]
pub(super) fn on_lock_clear_tap(
    _: On<Fire<RadarClearInput>>,
    mut commands: Commands,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
    mut toasts: MessageWriter<LockClearedToast>,
    mut q_ship: Query<
        (
            Entity,
            Option<&WeaponsRaised>,
            &mut TravelLock,
            &mut CombatLock,
            Option<&Autopilot>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
) {
    if pause.get().blocks_flight()
        || crate::input::player::control::player_control_is_suspended(control)
    {
        return;
    }
    for (ship, raised, mut travel, mut combat, autopilot) in &mut q_ship {
        let raised = raised.is_some_and(|raised| raised.0);
        if combat.0.is_some() {
            let target = combat.0.take();
            toasts.write(LockClearedToast {
                combat: true,
                target,
            });
        } else if !raised && travel.0.is_some() {
            let target = travel.0.take();
            toasts.write(LockClearedToast {
                combat: false,
                target,
            });
            // Clearing the designation disengages an engaged GOTO (decision
            // from the recap Q&A), and so does a MATCH on it; other
            // maneuvers (STOP/ORBIT) are not lock-bound and keep flying.
            if autopilot.is_some_and(|autopilot| {
                matches!(
                    autopilot.action,
                    AutopilotAction::Goto { .. } | AutopilotAction::MatchTarget { .. }
                )
            }) {
                commands.entity(ship).remove::<Autopilot>();
            }
        }
    }
}
