//! The mouse wheel in flight: one gesture, one owner. RCS vertical thrust
//! while RCS is held, the component fine-lock while the weapons are raised,
//! and the chase-camera zoom otherwise.
//!
//! The wheel actions run with `consume_input: false` beside every other flight
//! action, so input consumption cannot pick the owner. Both observers read
//! [`wheel_role`] instead.
//!
//! Both observers run in `PreUpdate` and must route by THIS frame's stance, so
//! that an RMB or SHIFT edge in the same frame as a wheel line counts. They read
//! the combat action's `TriggerState`, not [`WeaponsRaised`]: enhanced input
//! writes every action's state before it triggers any event, but the flag is
//! derived later, in `Update`. [`RcsActive`] is current because the flight rig
//! spawns the RCS modifier before the wheel actions, so its observers insert or
//! remove the marker before the wheel events trigger.

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use nova_gameplay::prelude::*;

use super::control::{command_manual_rcs, player_control_is_suspended};
use crate::{
    camera::{action_held, CombatInput},
    input::targeting::{step_component_lock, RCS_SCROLL_STEP},
    prelude::*,
};

/// What the wheel drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WheelRoleType {
    /// RCS vertical thrust, up = +Y.
    Rcs,
    /// The component fine-lock, up = next section.
    ComponentLock,
    /// The chase-camera zoom, up = closer.
    CameraZoom,
}

/// The one wheel precedence rule. RCS wins while it is held, in every camera
/// mode. Raised weapons keep the wheel on the component lock. Normal and
/// FreeLook flight give it to the zoom.
pub(crate) fn wheel_role(rcs_active: bool, weapons_raised: bool) -> WheelRoleType {
    if rcs_active {
        WheelRoleType::Rcs
    } else if weapons_raised {
        WheelRoleType::ComponentLock
    } else {
        WheelRoleType::CameraZoom
    }
}

/// Wheel up, in lines: positive. bevy_enhanced_input reads trackpad pixels as
/// lines of 100 pixels.
#[derive(InputAction)]
#[action_output(f32)]
pub(crate) struct WheelUpInput;

/// Wheel down, in lines: negative.
#[derive(InputAction)]
#[action_output(f32)]
pub(crate) struct WheelDownInput;

/// The wheel's discrete half: one RCS nudge or one component step per scroll
/// stream. `Start` fires once per unbroken stream, so a stream that began as a
/// zoom does not cycle a component when the weapons rise part way through it.
pub(super) fn on_wheel_step<A: InputAction<Output = f32>>(
    start: On<Start<A>>,
    mut commands: Commands,
    time: Res<Time>,
    q_sections: Query<(Entity, &ChildOf, &Transform), With<SectionMarker>>,
    mut q_ship: Query<
        (
            Entity,
            &CombatLock,
            &LockFocus,
            &mut ComponentLock,
            Has<RcsActive>,
            Option<&mut RcsIntent>,
            Has<Autopilot>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_combat: Query<&TriggerState, With<Action<CombatInput>>>,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    if pause.get().blocks_flight() || player_control_is_suspended(control) {
        return;
    }
    let direction: isize = if start.value > 0.0 { 1 } else { -1 };
    let raised = action_held(&q_combat);
    for (ship, lock, focus, mut component, rcs_active, rcs_intent, engaged) in &mut q_ship {
        match wheel_role(rcs_active, raised) {
            WheelRoleType::Rcs => {
                if let Some(mut intent) = rcs_intent {
                    command_manual_rcs(&mut commands, ship, &mut intent, engaged, |held| {
                        held.with_y(crate::flight::accumulate_rcs_axis(
                            held.y,
                            RCS_SCROLL_STEP * direction as f32,
                        ))
                    });
                }
            }
            WheelRoleType::ComponentLock => {
                step_component_lock(direction, &time, lock, focus, &mut component, &q_sections);
            }
            WheelRoleType::CameraZoom => {}
        }
    }
}

/// The wheel's continuous half: every frame's wheel lines go to the zoom while
/// the zoom owns the wheel. `Fire` carries each frame's full value, so a fast
/// scroll counts every line instead of one per stream.
pub(super) fn on_wheel_zoom<A: InputAction<Output = f32>>(
    fire: On<Fire<A>>,
    q_ship: Query<Has<RcsActive>, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    q_combat: Query<&TriggerState, With<Action<CombatInput>>>,
    mut zoom: ResMut<ChaseZoom>,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    if pause.get().blocks_flight() || player_control_is_suspended(control) {
        return;
    }
    let Ok(rcs_active) = q_ship.single() else {
        return;
    };
    if wheel_role(rcs_active, action_held(&q_combat)) == WheelRoleType::CameraZoom {
        zoom.pending_lines += fire.value;
    }
}
