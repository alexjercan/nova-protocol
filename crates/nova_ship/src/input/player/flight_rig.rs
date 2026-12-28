//! The always-on flight rig: the input actions the player ship spawns with
//! and the observers that turn them into burns, autopilot verbs and RCS
//! fine-adjust.

use avian3d::prelude::LinearVelocity;
use bevy::{
    ecs::system::{RunSystemOnce, SystemParam},
    input::mouse::AccumulatedMouseMotion,
    prelude::*,
};
use bevy_enhanced_input::prelude::*;
use nova_gameplay::prelude::*;
use nova_input::prelude::*;

use super::wheel::{WheelDownInput, WheelUpInput};
use crate::{
    flight::{ship_capabilities, ShipCapabilityQuery},
    input::targeting::{
        ComponentCycleNextInput, ComponentCyclePrevInput, RadarClearInput, RadarHoldInput,
    },
    prelude::*,
};

/// Input context for the player's flight controls: analog main-drive burn
/// plus the autopilot engagements. One rig exists while a player ship does;
/// the observers below write the ship's [`FlightIntent`] and insert/remove
/// its [`Autopilot`] (`crate::flight`). Any flight input while an autopilot
/// is engaged disengages it - mouse-look does not, so watching a maneuver
/// never cancels it.
#[derive(Component, Debug, Clone)]
pub(crate) struct FlightInputMarker;

/// Analog main-drive burn (`0..1`).
#[derive(InputAction)]
#[action_output(f32)]
pub(super) struct FlightBurnInput;

/// Roll left (Q): held, read each frame by the camera's roll writer
/// (`crate::camera::mode::apply_roll_input`) with [`RollRightInput`].
#[derive(InputAction)]
#[action_output(bool)]
pub(crate) struct RollLeftInput;

/// Roll right (E): the positive half of the roll pair.
#[derive(InputAction)]
#[action_output(bool)]
pub(crate) struct RollRightInput;

/// Engage the STOP maneuver (kill all velocity); pressing it again while
/// stopping disengages. With [`RcsModifierInput`] held it is the MATCH chord
/// instead, and never STOP (see [`on_autopilot_stop_input`]).
#[derive(InputAction)]
#[action_output(bool)]
pub(super) struct AutopilotStopInput;

/// Engage the GOTO maneuver on the current aim-assist lock; pressing it again
/// while flying there disengages.
#[derive(InputAction)]
#[action_output(bool)]
pub(super) struct AutopilotGotoInput;

/// Engage the ORBIT maneuver around the ship's dominant gravity well;
/// pressing it again while orbiting disengages. A no-op outside every SOI.
#[derive(InputAction)]
#[action_output(bool)]
pub(super) struct AutopilotOrbitInput;

/// Plain autopilot off.
#[derive(InputAction)]
#[action_output(bool)]
pub(super) struct AutopilotOffInput;

/// Dock with the currently locked ship: the explicit capture command the
/// docking ports answer.
#[derive(InputAction)]
#[action_output(bool)]
pub(super) struct DockInput;

/// Take the helm of the docked pair, or hand it back.
#[derive(InputAction)]
#[action_output(bool)]
pub(super) struct DockHelmInput;

/// The RCS fine-adjust modifier: held (SHIFT) to enter the docking translation
/// mode. A plain Down action read as a held modifier (the `action_held` pattern,
/// not a binding Chord - see `modal-input-observer-dispatch`), whose Start/Stop
/// the observers turn into [`RcsActive`] on the player ship.
#[derive(InputAction)]
#[action_output(bool)]
pub(super) struct RcsModifierInput;

/// The RCS aim: raw mouse motion (a per-frame `Vec2` delta), accumulated into
/// the ship-local `RcsIntent` XZ plane while [`RcsActive`] is held. Bound to the
/// same `mouse_motion` source as the camera rig (`consume_input: false`); the
/// camera's own consumer is frozen during RCS so the view holds.
#[derive(InputAction)]
#[action_output(Vec2)]
pub(super) struct RcsAimInput;

/// The largest per-axis mouse motion in one frame, in raw counts, that
/// [`MouseRestFloor`] reads as a hand at rest: one count is the sensor's
/// resolution, and a resting hand ticks it.
const MOUSE_REST_COUNTS: f32 = 1.0;

/// Whether one frame of raw mouse counts is a hand at rest: no axis past
/// [`MOUSE_REST_COUNTS`].
fn mouse_at_rest(counts: Vec2) -> bool {
    counts.abs().max_element() <= MOUSE_REST_COUNTS
}

/// The raw mouse counts a pilot moves under SHIFT, summed over the frames
/// past [`MouseRestFloor`], before a SHIFT + X MATCH lets go of the hull
/// ([`on_rcs_aim`]). Below it the motion is dropped and MATCH keeps flying.
///
/// 32 is about one full-intent RCS frame at the shipped sensitivity
/// (`1 / 0.03` = 33 counts), or 1 mm of travel at 800 DPI. A hand settling on
/// the mouse with SHIFT held moves 2-3 counts a frame for a few frames, under
/// 20 in all. A push meant to strafe reaches full intent at 7 counts a frame
/// on the 500% top gain, so it passes 32 within about five frames. Raw counts
/// make the bar the same at every sensitivity.
const MATCH_BREAKOUT_COUNTS: f32 = 32.0;

/// The raw mouse counts moved under SHIFT since SHIFT + X engaged MATCH. The
/// chord inserts it at zero with MATCH; [`on_rcs_aim`] adds to it until the
/// sum passes [`MATCH_BREAKOUT_COUNTS`]. A MATCH with none counts from zero.
#[derive(Component, Debug, Default, Clone, Copy)]
pub(super) struct MatchBreakout(f32);

/// Drop a frame of RCS mouse motion no larger than [`MOUSE_REST_COUNTS`] on
/// either axis. Sits on the mouse binding ahead of the gain, so it reads raw
/// counts at every sensitivity.
///
/// Without it a hand resting on the mouse with SHIFT held flew the hull: at
/// 500% one count is a 15% push, and each one restarted the magazine's
/// recovery delay, so the RCS never refilled while the pilot held still.
#[derive(Component, Debug, Clone, Copy, Default)]
pub(super) struct MouseRestFloor;

impl InputModifier for MouseRestFloor {
    fn transform(
        &mut self,
        _actions: &ActionsQuery,
        _time: &ContextTime,
        value: ActionValue,
    ) -> ActionValue {
        if mouse_at_rest(value.as_axis2d()) {
            ActionValue::zero(value.dim())
        } else {
            value
        }
    }
}

pub(super) fn on_player_added_spawn_flight_input(
    add: On<Add<PlayerSpaceshipMarker>>,
    mut commands: Commands,
    q_existing: Query<(), With<FlightInputMarker>>,
    bindings: Res<InputBindings>,
) {
    trace!(
        "on_player_added_spawn_flight_input: entity {:?}",
        add.entity
    );
    // One player, one flight rig; a respawn reuses the existing one.
    if !q_existing.is_empty() {
        return;
    }

    commands.spawn(flight_input_rig(&bindings));
}

/// The flight rig bundle: all flight actions, bound from the registry. A named
/// fn (not inlined in the observer) so the input tests can spawn the REAL
/// rig and drive it with simulated devices.
///
/// Discrete buttons come from [`InputBindings`] by action name, so a remap
/// reaches the rig without editing this file. Axis bindings stay here: they
/// carry modifiers only the rig understands, no rebind row can capture one,
/// and nothing collides on them.
///
/// Modifiers (RCS, raised weapons) are NOT expressed as input conditions: a
/// binding-level Chord ignores the binding's own value and fired on the bare
/// modifier, and pairing it with an explicit Down still yields Ongoing on the
/// unmodified gesture, which triggers Start. Instead the observers READ the
/// modifier state (`super::wheel::wheel_role` for the wheel).
pub(crate) fn flight_input_rig(bindings: &InputBindings) -> impl Bundle {
    (
        Name::new("Input: Flight"),
        FlightInputMarker,
        related!(
            Actions<FlightInputMarker>[
                (
                    Name::new("Input: Flight Burn"),
                    Action::<FlightBurnInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("main_drive"),
                ),
                (
                    Name::new("Input: Roll Left"),
                    Action::<RollLeftInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("roll_left"),
                ),
                (
                    Name::new("Input: Roll Right"),
                    Action::<RollRightInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("roll_right"),
                ),
                (
                    // The RCS fine-adjust modifier (SHIFT). Plain Down: Start on
                    // press, Complete on release; the observers read those into
                    // RcsActive. SHIFT is otherwise free (only CTRL is taken, by
                    // the radar). Pad: LeftThumb, the one free button.
                    // Spawned before STOP and the wheel actions: enhanced input
                    // triggers a context's events in action order, so a SHIFT
                    // edge in the same frame as X or a wheel line enters RCS
                    // (which drops any maneuver) before the MATCH chord engages
                    // and before `super::wheel` reads RcsActive.
                    Name::new("Input: RCS Modifier"),
                    Action::<RcsModifierInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("rcs_modifier"),
                ),
                (
                    Name::new("Input: Autopilot Stop"),
                    Action::<AutopilotStopInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("autopilot_stop"),
                ),
                (
                    Name::new("Input: Autopilot Goto"),
                    Action::<AutopilotGotoInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("autopilot_goto"),
                ),
                (
                    Name::new("Input: Autopilot Orbit"),
                    Action::<AutopilotOrbitInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("autopilot_orbit"),
                ),
                (
                    Name::new("Input: Autopilot Off"),
                    Action::<AutopilotOffInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("autopilot_off"),
                ),
                (
                    Name::new("Input: Dock"),
                    Action::<DockInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("dock"),
                ),
                (
                    Name::new("Input: Dock Helm"),
                    Action::<DockHelmInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("dock_helm"),
                ),
                (
                    // The radar hold: Start = search opens (slot latched),
                    // Fire = active, Complete = commit-on-release, Cancel =
                    // sub-threshold release (no commit; the Tap below is that
                    // gesture). Pad: DPadUp, freed by the target cycle's
                    // retirement - a provisional binding until the keybind
                    // rework picks the pad gesture properly.
                    Name::new("Input: Radar Hold"),
                    Action::<RadarHoldInput>::new(),
                    Hold::new(RADAR_TAP_SECS),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("radar_hold"),
                ),
                (
                    // The tap clear, same key + threshold const as the hold
                    // so the boundary frame cannot fall between them.
                    Name::new("Input: Radar Clear"),
                    Action::<RadarClearInput>::new(),
                    Tap::new(RADAR_TAP_SECS),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("radar_clear"),
                ),
                (
                    Name::new("Input: Component Cycle Next"),
                    Action::<ComponentCycleNextInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("component_next"),
                ),
                (
                    Name::new("Input: Component Cycle Prev"),
                    Action::<ComponentCyclePrevInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle("component_prev"),
                ),
                (
                    // The wheel is an axis (y = vertical): swizzle y into the
                    // action value and clamp away the opposite direction, so
                    // only up-scrolls actuate. `super::wheel` picks the owner.
                    Name::new("Input: Wheel Up"),
                    Action::<WheelUpInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle_with(
                        "camera_zoom_in",
                        Spawn((Binding::mouse_wheel(), SwizzleAxis::YXZ, Clamp::pos())),
                    ),
                ),
                (
                    // Down-scrolls only, kept negative so the value's sign is
                    // the direction.
                    Name::new("Input: Wheel Down"),
                    Action::<WheelDownInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle_with(
                        "camera_zoom_out",
                        Spawn((Binding::mouse_wheel(), SwizzleAxis::YXZ, Clamp::neg())),
                    ),
                ),
                (
                    // The RCS aim: raw mouse motion or the left stick, read
                    // into RcsIntent's XZ plane while RCS is held. Shares
                    // mouse_motion with the camera rig (consume_input: false);
                    // the camera's consumer is frozen during RCS so this is
                    // the only reader that acts. The camera takes the RIGHT
                    // stick, so the two never read the same axis.
                    Name::new("Input: RCS Aim"),
                    Action::<RcsAimInput>::new(),
                    ActionSettings {
                        consume_input: false,
                        ..default()
                    },
                    bindings.bundle_with(
                        "rcs_aim",
                        (
                            // The rest floor before the gain: modifiers run in
                            // insertion order, and it reads raw counts.
                            Spawn((
                                Binding::mouse_motion(),
                                MouseRestFloor,
                                mouse_sensitivity(MousePath::Rcs),
                            )),
                            // The stick is a HELD position, not a delta: full
                            // deflection already IS full intent, so it carries
                            // no gain of its own and the sensitivity setting
                            // never reaches it. Only the Y half is inverted -
                            // a stick reads +up, and the observer wants the
                            // mouse's +down.
                            Spawn(Binding::from(GamepadAxis::LeftStickX)),
                            Spawn((
                                Binding::from(GamepadAxis::LeftStickY),
                                SwizzleAxis::YXZ,
                                Negate::all(),
                            )),
                        ),
                    ),
                ),
            ]
        ),
    )
}

/// Rebuild the rig when the table moves.
///
/// [`flight_input_rig`] SNAPSHOTS the registry at the moment the player ship
/// appears. The only surface that rebinds while a ship exists is the pause
/// overlay, so without this a remap made in flight would not reach the ship
/// until the next load - the settings row would move and the ship would keep
/// answering to the old key.
pub(super) fn rebuild_flight_input_on_rebind(
    mut commands: Commands,
    bindings: Res<InputBindings>,
    q_rig: Query<Entity, With<FlightInputMarker>>,
    mut q_player: Query<
        (Entity, &mut FlightIntent, Option<&mut RcsIntent>),
        With<PlayerSpaceshipMarker>,
    >,
) {
    if q_rig.is_empty() {
        return;
    }
    trace!("rebuild_flight_input_on_rebind: the table moved");
    // A despawned action emits no `Complete`, so a gesture held ACROSS the
    // rebuild is stranded down: hold the burn key, open the pause overlay, hit
    // Reset Defaults, release - the ship burned at full throttle with nothing
    // pressed until the new binding was pressed and released. Every modal
    // state the old rig owns is released here, and the new rig starts at rest.
    for (ship, mut intent, rcs) in &mut q_player {
        intent.burn = 0.0;
        if let Some(mut rcs) = rcs {
            rcs.0 = Vec3::ZERO;
        }
        commands.entity(ship).remove::<RcsActive>();
        commands.entity(ship).remove::<RadarState>();
    }
    for rig in &q_rig {
        commands.entity(rig).try_despawn();
    }
    commands.spawn(flight_input_rig(&bindings));
}

pub(super) fn on_player_removed_despawn_flight_input(
    remove: On<Remove<PlayerSpaceshipMarker>>,
    mut commands: Commands,
    q_rig: Query<Entity, With<FlightInputMarker>>,
) {
    trace!(
        "on_player_removed_despawn_flight_input: entity {:?}",
        remove.entity
    );
    for rig in &q_rig {
        commands.entity(rig).try_despawn();
    }
}

pub(super) fn on_flight_burn_input(
    fire: On<Fire<FlightBurnInput>>,
    ship: Single<(&mut FlightIntent, Option<&DockedShip>), With<PlayerSpaceshipMarker>>,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    // Observers bypass system-set gating; freeze intent changes while the
    // pause overlay or a cinematic owns control. Releases stay ungated so held
    // keys clear cleanly during either transition.
    if pause.get().blocks_flight() || super::control::player_control_is_suspended(control) {
        return;
    }

    let (mut intent, docked) = ship.into_inner();
    if docked.is_some_and(|docked| !docked.drives) {
        debug!("on_flight_burn_input: a docked hull burns only with the helm");
        return;
    }
    // An engaged autopilot ignores this: `manual_burn_system` skips a ship
    // with `Autopilot`, so a burn held into a maneuver waits for it to end.
    intent.burn = fire.value;
}

/// Grabbing the throttle is a flight input: a fresh burn press takes the ship
/// back. Only `Start` disengages, because `Fire` repeats every held frame and
/// would cancel a STOP pressed while the burn key was already down.
pub(super) fn on_flight_burn_input_started(
    _: On<Start<FlightBurnInput>>,
    mut commands: Commands,
    ship: Single<(Entity, Has<Autopilot>, Option<&DockedShip>), With<PlayerSpaceshipMarker>>,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    if pause.get().blocks_flight() || super::control::player_control_is_suspended(control) {
        return;
    }

    let (entity, engaged, docked) = ship.into_inner();
    if docked.is_some_and(|docked| !docked.drives) {
        return;
    }
    if engaged {
        debug!("on_flight_burn_input_started: manual burn disengages the autopilot");
        commands.entity(entity).remove::<Autopilot>();
    }
}

pub(super) fn on_flight_burn_input_completed(
    _: On<Complete<FlightBurnInput>>,
    ship: Single<&mut FlightIntent, With<PlayerSpaceshipMarker>>,
) {
    let mut intent = ship.into_inner();
    intent.burn = 0.0;
}

/// X: STOP. Shift + X with a travel lock: MATCH, which takes the hull's
/// velocity onto the lock's on the RCS alone
/// ([`AutopilotAction::MatchTarget`]). Shift + X with no travel lock is
/// plain X.
///
/// The chord reads the RCS modifier's held state, not [`RcsActive`], so a
/// locked hull whose RCS is withheld or empty still hears MATCH and refuses
/// it rather than braking. A lock with no velocity refuses too. Enhanced
/// input writes every action's state before it triggers any event, so a
/// SHIFT pressed in the same frame counts.
pub(super) fn on_autopilot_stop_input(
    _: On<Start<AutopilotStopInput>>,
    mut commands: Commands,
    ship: Single<
        (
            Entity,
            Option<&Autopilot>,
            Option<&TravelLock>,
            Option<&DockedShip>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    q_budget: Query<&RcsBudget>,
    q_modifier: Query<&TriggerState, With<Action<RcsModifierInput>>>,
    q_connections: Query<&DockingConnection>,
    q_motion: Query<(), With<LinearVelocity>>,
    q_capabilities: ShipCapabilityQuery,
    mut refusals: MessageWriter<MatchRefusal>,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    if pause.get().blocks_flight() || super::control::player_control_is_suspended(control) {
        return;
    }

    let (entity, autopilot, travel, docked) = ship.into_inner();
    if docked.is_some_and(|docked| !docked.drives) {
        debug!("on_autopilot_stop_input: a docked hull flies STOP or MATCH only with the helm");
        return;
    }
    let action = autopilot.map(|ap| ap.action);
    let capabilities = ship_capabilities(entity, &q_capabilities);
    let lock = travel.and_then(|travel| travel.0);
    if lock.is_some() && crate::camera::action_held(&q_modifier) {
        if let Some(AutopilotAction::MatchTarget { .. }) = action {
            debug!("on_autopilot_stop_input: disengaging MATCH");
            commands.entity(entity).remove::<Autopilot>();
            return;
        }
        // MATCH rides the STOP verb: withheld, the chord is as dark as X.
        if !capabilities.stop_enabled {
            debug!("on_autopilot_stop_input: STOP is not enabled, so neither is MATCH");
            return;
        }
        let Some(target) = lock.filter(|target| q_motion.contains(*target)) else {
            debug!("on_autopilot_stop_input: the travel lock has no velocity to match");
            refusals.write(MatchRefusal(MatchRefusalType::NoTarget));
            return;
        };
        // The partner moves with the pair: there is nothing to match.
        if docked
            .and_then(|docked| q_connections.get(docked.connection).ok())
            .is_some_and(|connection| connection.joins(target))
        {
            debug!("on_autopilot_stop_input: the travel lock is the docked partner");
            return;
        }
        if !capabilities.rcs_enabled {
            debug!("on_autopilot_stop_input: RCS is not enabled, MATCH refused");
            refusals.write(MatchRefusal(MatchRefusalType::RcsDisabled));
            return;
        }
        let budget = q_budget
            .get(entity)
            .expect("every ship root carries an RcsBudget: NovaFlightPlugin requires it");
        if budget.is_empty() {
            debug!("on_autopilot_stop_input: the RCS magazine is empty, MATCH refused");
            refusals.write(MatchRefusal(MatchRefusalType::RcsEmpty));
            return;
        }
        debug!("on_autopilot_stop_input: engaging MATCH {target:?}");
        commands.entity(entity).insert((
            Autopilot::engage(AutopilotAction::MatchTarget { target }),
            MatchBreakout::default(),
        ));
        return;
    }
    match action {
        // Toggle off an active STOP... (disengage stays ungated so a
        // capability withdrawn mid-maneuver can never strand the ship
        // braking).
        Some(AutopilotAction::Stop) => {
            debug!("on_autopilot_stop_input: disengaging STOP");
            commands.entity(entity).remove::<Autopilot>();
        }
        _ => {
            if let Err(why) = engage_stop(&mut commands, entity, capabilities.stop_enabled) {
                debug!("on_autopilot_stop_input: {why}");
            }
        }
    }
}

fn engage_stop(commands: &mut Commands, entity: Entity, enabled: bool) -> Result<(), &'static str> {
    if !enabled {
        return Err("STOP is not enabled on this ship");
    }
    commands
        .entity(entity)
        .insert(Autopilot::engage(AutopilotAction::Stop));
    Ok(())
}

/// Engage ordinary STOP on the controlled hull. The caller must check that
/// play is live. Repeating the order does not cancel the brake or reset it.
pub fn run_player_stop(world: &mut World) -> Result<(), &'static str> {
    world
        .run_system_once(
            |mut commands: Commands,
             ship: Query<
                (Entity, Option<&Autopilot>, Option<&DockedShip>),
                With<PlayerSpaceshipMarker>,
            >,
             capabilities: ShipCapabilityQuery,
             control: Option<Res<PlayerControlSuspended>>| {
                if super::control::player_control_is_suspended(control) {
                    return Err("flight control is suspended");
                }
                let (entity, autopilot, docked) =
                    ship.single().map_err(|_| "no single controlled hull")?;
                if docked.is_some_and(|docked| !docked.drives) {
                    return Err("a docked hull needs the helm to brake");
                }
                if autopilot.is_some_and(|ap| matches!(ap.action, AutopilotAction::Stop)) {
                    return Ok(());
                }
                engage_stop(
                    &mut commands,
                    entity,
                    ship_capabilities(entity, &capabilities).stop_enabled,
                )
            },
        )
        .expect("the STOP system has no required resources")
}

/// GOTO, or DOCK while [`RcsModifierInput`] is held.
///
/// The chord follows the modifier's `TriggerState`, the rule MATCH set in
/// [`on_autopilot_stop_input`]: it is not a binding condition, so it holds on
/// every device and through every rebind of either action. On a gamepad it is
/// L3 + Y, the only way to DOCK there; on a keyboard Shift + G docks as well
/// as `D`. The press runs [`DockPress::press`] and never GOTO.
pub(super) fn on_autopilot_goto_input(
    _: On<Start<AutopilotGotoInput>>,
    mut commands: Commands,
    ship: Single<
        (
            Entity,
            Option<&Autopilot>,
            Option<&TravelLock>,
            Option<&DockedShip>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    q_connections: Query<&DockingConnection>,
    q_capabilities: ShipCapabilityQuery,
    q_modifier: Query<&TriggerState, With<Action<RcsModifierInput>>>,
    mut dock: DockPress,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    if pause.get().blocks_flight() || super::control::player_control_is_suspended(control) {
        return;
    }
    if crate::camera::action_held(&q_modifier) {
        dock.press();
        return;
    }

    let (entity, autopilot, travel, docked) = ship.into_inner();
    // Already flying somewhere? G toggles the trip off, a chart GOTO's mark
    // too. Disengage stays ungated, ahead of the docked gate too: a verb
    // disabled mid-trip can never strand the ship in GOTO, and a GOTO the Map
    // set while docked waits for the undock and is still cancelled here.
    if let Some(Autopilot {
        action: AutopilotAction::Goto { .. } | AutopilotAction::GotoPos { .. },
        ..
    }) = autopilot
    {
        debug!("on_autopilot_goto_input: disengaging GOTO");
        commands.entity(entity).remove::<Autopilot>();
        return;
    }

    let connection = docked.and_then(|docked| q_connections.get(docked.connection).ok());
    match goto_target(
        docked,
        connection,
        ship_capabilities(entity, &q_capabilities).goto_enabled,
        travel,
    ) {
        Ok(target) => engage_goto(&mut commands, entity, target),
        Err(why) => debug!("on_autopilot_goto_input: {why}"),
    }
}

fn goto_target(
    docked: Option<&DockedShip>,
    connection: Option<&DockingConnection>,
    enabled: bool,
    travel: Option<&TravelLock>,
) -> Result<Entity, &'static str> {
    if docked.is_some_and(|docked| !docked.drives) {
        return Err(
            if connection.is_some_and(|connection| connection.measurement_fault) {
                "a docked pair that cannot be measured flies no GOTO"
            } else {
                "a docked hull needs the helm for GOTO"
            },
        );
    }
    if !enabled {
        return Err("GOTO is not enabled on this ship");
    }
    let target = travel.and_then(|travel| travel.0).ok_or("no travel lock")?;
    if connection.is_some_and(|connection| connection.joins(target)) {
        return Err("the travel lock is the docked partner");
    }
    Ok(target)
}

fn engage_goto(commands: &mut Commands, entity: Entity, target: Entity) {
    commands
        .entity(entity)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));
}

/// Designate a target on the travel channel, leaving the combat lock and
/// the destination of any current GOTO alone. The caller must enforce live
/// play and resolve the target from an authorized contact list.
pub fn run_player_travel_lock(world: &mut World, target: Entity) -> Result<(), &'static str> {
    world
        .run_system_once_with(
            |In(target): In<Entity>,
             mut ships: Query<
                (Entity, &SensorContacts, &mut TravelLock),
                With<PlayerSpaceshipMarker>,
            >,
             capabilities: ShipCapabilityQuery,
             live: Query<Entity>,
             control: Option<Res<PlayerControlSuspended>>| {
                if super::control::player_control_is_suspended(control) {
                    return Err("flight control is suspended");
                }
                let (ship, contacts, mut lock) = ships
                    .single_mut()
                    .map_err(|_| "no single controlled hull with sensors")?;
                if !ship_capabilities(ship, &capabilities).lock_enabled {
                    return Err("LOCK is not enabled on this ship");
                }
                if !live.contains(target) || !contacts.in_sight(target) {
                    return Err("contact is not in sensor sight");
                }
                lock.0 = Some(target);
                Ok(())
            },
            target,
        )
        .expect("the LOCK system has no required resources")
}

/// Fly to the controlled hull's current travel lock. The caller must check
/// that play is live. A new lock does not reroute the trip until another GOTO.
pub fn run_player_goto(world: &mut World) -> Result<(), &'static str> {
    world
        .run_system_once(
            |mut commands: Commands,
             ship: Query<
                (Entity, Option<&Autopilot>, Option<&TravelLock>, Option<&DockedShip>),
                With<PlayerSpaceshipMarker>,
             >,
             capabilities: ShipCapabilityQuery,
             connections: Query<&DockingConnection>,
             live: Query<Entity>,
             control: Option<Res<PlayerControlSuspended>>| {
                if super::control::player_control_is_suspended(control) {
                    return Err("flight control is suspended");
                }
                let (entity, autopilot, travel, docked) =
                    ship.single().map_err(|_| "no single controlled hull")?;
                let connection = docked.and_then(|docked| connections.get(docked.connection).ok());
                let target = goto_target(
                    docked,
                    connection,
                    ship_capabilities(entity, &capabilities).goto_enabled,
                    travel,
                )?;
                if !live.contains(target) {
                    return Err("the travel lock target is gone");
                }
                if !autopilot.is_some_and(|ap| matches!(ap.action, AutopilotAction::Goto { target: current } if current == target)) {
                    engage_goto(&mut commands, entity, target);
                }
                Ok(())
            },
        )
        .expect("the GOTO system has no required resources")
}

/// ORBIT, or HELM while [`RcsModifierInput`] is held: the chord rule of
/// [`on_autopilot_goto_input`]. On a gamepad it is L3 + A, the only way to
/// HELM there. The press runs [`HelmPress::press`] and never ORBIT.
pub(super) fn on_autopilot_orbit_input(
    _: On<Start<AutopilotOrbitInput>>,
    mut commands: Commands,
    ship: Single<
        (
            Entity,
            Option<&Autopilot>,
            Option<&DominantWell>,
            Option<&DockedShip>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    q_capabilities: ShipCapabilityQuery,
    q_modifier: Query<&TriggerState, With<Action<RcsModifierInput>>>,
    mut helm: HelmPress,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    if pause.get().blocks_flight() || super::control::player_control_is_suspended(control) {
        return;
    }
    if crate::camera::action_held(&q_modifier) {
        helm.press();
        return;
    }

    let (entity, autopilot, dominant, docked) = ship.into_inner();
    if docked.is_some_and(|docked| !docked.drives) {
        debug!("on_autopilot_orbit_input: a docked hull flies ORBIT only with the helm");
        return;
    }

    // Already orbiting? O toggles the parking off. Disengage stays ungated so
    // a capability withdrawn mid-orbit can never strand the ship
    // station-keeping.
    if let Some(Autopilot {
        action: AutopilotAction::Orbit { .. },
        ..
    }) = autopilot
    {
        debug!("on_autopilot_orbit_input: disengaging ORBIT");
        commands.entity(entity).remove::<Autopilot>();
        return;
    }

    // ORBIT is the ship's own capability: withheld and the press is a no-op,
    // matching the dark hint.
    if !ship_capabilities(entity, &q_capabilities).orbit_enabled {
        debug!("on_autopilot_orbit_input: ORBIT is not enabled on this ship");
        return;
    }

    // Parking needs a well; outside every SOI this is a no-op (the status
    // line shows no GRAV state, which is the v1 hint).
    let Some(well) = dominant else {
        debug!("on_autopilot_orbit_input: no dominant well, nothing to orbit");
        return;
    };

    debug!(
        "on_autopilot_orbit_input: engaging ORBIT around {:?}",
        **well
    );
    commands.entity(entity).insert(Autopilot::engage(
        // The plan (ring + plane) is computed by the autopilot on its first
        // engaged tick - the input layer only names the well.
        AutopilotAction::Orbit {
            well: **well,
            plan: None,
        },
    ));
}

pub(super) fn on_autopilot_off_input(
    _: On<Start<AutopilotOffInput>>,
    mut commands: Commands,
    ship: Single<(Entity, Has<Autopilot>), With<PlayerSpaceshipMarker>>,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    if pause.get().blocks_flight() || super::control::player_control_is_suspended(control) {
        return;
    }

    let (entity, engaged) = ship.into_inner();
    if engaged {
        debug!("on_autopilot_off_input: disengaging");
        commands.entity(entity).remove::<Autopilot>();
    }
}

/// What a DOCK press reads and writes. [`on_dock_input`] and the chord in
/// [`on_autopilot_goto_input`] both press through it, so the two apply one set
/// of gates.
#[derive(SystemParam)]
pub(super) struct DockPress<'w, 's> {
    commands: Commands<'w, 's>,
    ship: Single<
        'w,
        's,
        (
            Entity,
            Option<&'static TravelLock>,
            Option<&'static DockedShip>,
            Has<StationMarker>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    q_capabilities: ShipCapabilityQuery<'w, 's>,
    q_roots: Query<'w, 's, (), With<SpaceshipRootMarker>>,
    admission: DockAdmission<'w, 's>,
    ports: DockingPorts<'w, 's>,
    refusals: MessageWriter<'w, DockPressRefusal>,
}

impl DockPress<'_, '_> {
    /// Dock with the current TRAVEL lock, or let go of the dock already held.
    /// The caller has passed the pause and control gates.
    ///
    /// The press only ASKS. Which pair of ports is used - and whether any pair
    /// is eligible at all - is decided by
    /// [`on_docking_connection_request`](crate::prelude::DockingConnectionRequest)
    /// when the request lands, so the offer the HUD drew a frame ago can never
    /// be the pair that is built.
    ///
    /// A press with no candidate writes why ([`DockPressRefusal`]). That stays
    /// here, not in the request: world start sends
    /// the same request for the player with no key pressed. A target that
    /// refuses, or one that is no ship root (an asteroid or planet lock),
    /// writes nothing.
    ///
    /// The same press is the way out, exactly as `ORBIT` is left by pressing
    /// `ORBIT`, whoever holds the pair's helm. The undock branch is
    /// deliberately ahead of the capability gate: a `dock_enabled` withdrawn
    /// while a hull is clamped to something must never be able to strand it.
    fn press(&mut self) {
        let (entity, travel, docked, hub) = *self.ship;
        // A hub is never docked and never docks: ships dock at it. The
        // player leaves a station it controls by Switch.
        if hub {
            debug!("DockPress: a hub neither docks nor undocks");
            return;
        }
        if docked.is_some() {
            debug!("DockPress: undocking");
            self.commands.trigger(DockingReleaseRequest { entity });
            return;
        }

        if !ship_capabilities(entity, &self.q_capabilities).dock_enabled {
            debug!("DockPress: DOCK is not enabled on this ship");
            return;
        }
        let Some(target) = travel.and_then(|travel| travel.0) else {
            debug!("DockPress: no travel lock, nothing to dock with");
            self.refusals
                .write(DockPressRefusal(DockPressRefusalType::NoLock));
            return;
        };

        if self.q_roots.contains(target) && self.admission.admits(entity, target) {
            if let Some(why) = self.port_refusal(entity, target) {
                self.refusals.write(DockPressRefusal(why));
            }
        }

        debug!("DockPress: requesting a dock with {target:?}");
        self.commands
            .trigger(DockingConnectionRequest { entity, target });
    }

    fn port_refusal(&self, entity: Entity, target: Entity) -> Option<DockPressRefusalType> {
        if self.ports.best_candidate(entity, target).is_some() {
            return None;
        }
        // If no pair is eligible, the nearest pair fails at least one gate.
        Some(match self.ports.nearest_pair(entity, target) {
            None => DockPressRefusalType::NoFreePort,
            Some(pair) if !pair.gap_holds() => DockPressRefusalType::TooFar,
            Some(pair) if !pair.facing_holds() => DockPressRefusalType::NotFacing,
            Some(_) => DockPressRefusalType::TooFast,
        })
    }
}

/// Run the player's normal capture or release, with no repositioning. The
/// caller must check that play is live. Success is checked after the request
/// observer and its deferred joint changes have run.
pub fn run_player_dock(world: &mut World, release: bool) -> Result<(), &'static str> {
    let entity = world
        .run_system_once_with(
            |In(release): In<bool>,
             mut dock: DockPress,
             control: Option<Res<PlayerControlSuspended>>| {
                if super::control::player_control_is_suspended(control) {
                    return Err("flight control is suspended");
                }
                let (entity, lock, docked, hub) = *dock.ship;
                if hub {
                    return Err("a station neither docks nor undocks; control a ship first");
                }
                if release && docked.is_none() {
                    return Err("the controlled hull is not docked");
                }
                if !release {
                    if docked.is_some() {
                        return Err("the controlled hull is already docked");
                    }
                    if !ship_capabilities(entity, &dock.q_capabilities).dock_enabled {
                        return Err("DOCK is not enabled on this ship");
                    }
                    let target = lock.and_then(|lock| lock.0).ok_or("no travel lock")?;
                    if !dock.q_roots.contains(target) {
                        return Err("the travel lock is not on a hull");
                    }
                    if !dock.admission.admits(entity, target) {
                        return Err("the target refuses docking");
                    }
                    if let Some(why) = dock.port_refusal(entity, target) {
                        return Err(match why {
                            DockPressRefusalType::NoLock => "no travel lock",
                            DockPressRefusalType::NoFreePort => "no free pair of docking ports",
                            DockPressRefusalType::TooFar => "the ports are too far apart",
                            DockPressRefusalType::NotFacing => "the ports do not face each other",
                            DockPressRefusalType::TooFast => {
                                "the relative speed or spin is too high"
                            }
                        });
                    }
                }
                dock.press();
                Ok(entity)
            },
            release,
        )
        .map_err(|_| "no single controlled hull")??;
    if world.get::<DockedShip>(entity).is_some() == release {
        return Err(if release {
            "the dock did not release"
        } else {
            "no dock was captured"
        });
    }
    Ok(())
}

/// The DOCK key. See [`DockPress::press`].
pub(super) fn on_dock_input(
    _: On<Start<DockInput>>,
    mut dock: DockPress,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    if pause.get().blocks_flight() || super::control::player_control_is_suspended(control) {
        return;
    }
    dock.press();
}

/// What a HELM press reads and writes. [`on_dock_helm_input`] and the chord in
/// [`on_autopilot_orbit_input`] both press through it.
#[derive(SystemParam)]
pub(super) struct HelmPress<'w, 's> {
    commands: Commands<'w, 's>,
    ship: Single<'w, 's, (Entity, Has<DockedShip>), With<PlayerSpaceshipMarker>>,
}

impl HelmPress<'_, '_> {
    /// Take the docked pair's helm, or hand it back: the request decides
    /// which ([`DockingHelmRequest`]). The joint is never touched here; DOCK
    /// owns it. The caller has passed the pause and control gates.
    fn press(&mut self) {
        let (entity, docked) = *self.ship;
        if !docked {
            debug!("HelmPress: not docked, no helm to take");
            return;
        }
        self.commands.trigger(DockingHelmRequest { entity });
    }
}

/// The HELM key. See [`HelmPress::press`].
pub(super) fn on_dock_helm_input(
    _: On<Start<DockHelmInput>>,
    mut helm: HelmPress,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    if pause.get().blocks_flight() || super::control::player_control_is_suspended(control) {
        return;
    }
    helm.press();
}

/// Enter RCS fine-adjust mode: while SHIFT is held on a ship whose controller
/// has the RCS capability, mark it [`RcsActive`] (the modal gate the helm, camera
/// and scroll all read) and disengage any autopilot - entering RCS is a flight
/// input, exactly like grabbing the throttle (`on_flight_burn_input_started`).
pub(super) fn on_rcs_modifier_start(
    _: On<Start<RcsModifierInput>>,
    mut commands: Commands,
    ship: Single<(Entity, Option<&DockedShip>), With<PlayerSpaceshipMarker>>,
    q_capabilities: ShipCapabilityQuery,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    if pause.get().blocks_flight() || super::control::player_control_is_suspended(control) {
        return;
    }
    let (entity, docked) = ship.into_inner();
    if docked.is_some_and(|docked| !docked.drives) {
        debug!("on_rcs_modifier_start: a docked hull trims only with the helm");
        return;
    }
    if !ship_capabilities(entity, &q_capabilities).rcs_enabled {
        debug!("on_rcs_modifier_start: RCS is not enabled on this ship");
        return;
    }
    debug!("on_rcs_modifier_start: entering RCS fine-adjust");
    commands
        .entity(entity)
        .insert(RcsActive)
        .remove::<Autopilot>();
}

/// Leave RCS mode on SHIFT release: drop [`RcsActive`] and zero the held
/// virtual-joystick offset so the ship stops adding RCS force (its residual
/// velocity persists - Newtonian - per spike Q2). NOT pause-gated: a release
/// must always clean up, like the other input releases.
pub(super) fn on_rcs_modifier_released(
    _: On<Complete<RcsModifierInput>>,
    mut commands: Commands,
    // `RcsIntent` is optional so a ship that somehow lacks it can still LEAVE
    // RCS: the modal `RcsActive` (which freezes the helm and view) must always
    // clear on release, never get stranded behind a missing component.
    ship: Single<(Entity, Option<&mut RcsIntent>), With<PlayerSpaceshipMarker>>,
) {
    let (entity, intent) = ship.into_inner();
    if let Some(mut intent) = intent {
        intent.0 = Vec3::ZERO;
    }
    commands.entity(entity).remove::<RcsActive>();
}

/// Leave RCS mode while the player's docked hull does not fly its pair: a
/// dock made with SHIFT held, a helm handed back, or a pair that cannot be
/// measured. Left on, [`RcsActive`] would freeze the camera and read RCS on
/// the HUD for trim that nothing burns. After taking the helm, SHIFT must be
/// released and pressed again: [`on_rcs_modifier_start`] hears only a fresh
/// press.
pub(super) fn release_rcs_without_the_helm(
    mut commands: Commands,
    mut q_player: Query<
        (Entity, &DockedShip, Option<&mut RcsIntent>),
        (With<PlayerSpaceshipMarker>, With<RcsActive>),
    >,
) {
    for (ship, docked, intent) in &mut q_player {
        if docked.drives {
            continue;
        }
        if let Some(mut intent) = intent {
            intent.0 = Vec3::ZERO;
        }
        commands.entity(ship).remove::<RcsActive>();
    }
}

/// Set the ship-local `RcsIntent` XZ plane from this frame's mouse motion while
/// RCS is active: mouse X -> strafe (+X), mouse Y -> forward/back (Z). A no-op
/// unless the ship is [`RcsActive`], so the shared mouse_motion binding does
/// nothing outside RCS mode. A maneuver engaged under SHIFT (the MATCH chord)
/// ends and the motion flies at once
/// ([`command_manual_rcs`](super::control::command_manual_rcs)) - for MATCH,
/// once the mouse has moved [`MATCH_BREAKOUT_COUNTS`] since it engaged.
pub(super) fn on_rcs_aim(
    fire: On<Fire<RcsAimInput>>,
    mut commands: Commands,
    ship: Single<
        (
            Entity,
            &mut RcsIntent,
            Has<RcsActive>,
            Option<&Autopilot>,
            Option<&MatchBreakout>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    mouse: Res<AccumulatedMouseMotion>,
    pause: Res<State<nova_gameplay::PauseStates>>,
    control: Option<Res<PlayerControlSuspended>>,
) {
    if pause.get().blocks_flight() || super::control::player_control_is_suspended(control) {
        return;
    }
    let (entity, mut intent, active, autopilot, breakout) = ship.into_inner();
    if !active {
        return;
    }
    let matching = matches!(
        autopilot,
        Some(Autopilot {
            action: AutopilotAction::MatchTarget { .. },
            ..
        })
    );
    // The binding reads this same resource, so the counts are this frame's
    // raw mouse motion. With the mouse at rest the value is the stick's,
    // which ends MATCH at once.
    if matching && !mouse_at_rest(mouse.delta) {
        let moved = breakout.map_or(0.0, |breakout| breakout.0) + mouse.delta.length();
        if moved < MATCH_BREAKOUT_COUNTS {
            commands.entity(entity).insert(MatchBreakout(moved));
            return;
        }
    }
    // DELTA-driven: SET the intent from THIS frame's mouse motion rather than
    // accumulating a persistent offset - the held-direction joystick was too
    // hard to control because it kept pushing after the mouse stopped.
    // `decay_player_rcs_intent` fades this to zero when the mouse stops, so
    // force follows motion. The gain is the BINDING's (`MousePath::Rcs`), so
    // one observer serves the mouse and the stick without asking which sent
    // the value - and only the mouse half answers to the sensitivity setting.
    let delta = fire.value.clamp(Vec2::splat(-1.0), Vec2::splat(1.0));
    // Bevy mouse-motion Y is +down; pushing the mouse forward (up, -y) drives
    // the ship forward (ship-local -Z), pulling back drives it aft.
    let engaged = autopilot.is_some();
    super::control::command_manual_rcs(&mut commands, entity, &mut intent, engaged, |held| {
        Vec3::new(delta.x, held.y, delta.y)
    });
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;
    use crate::input::player::{
        hints::update_flight_verb_hints,
        test_support::{hint_world, spawn_flight_rig, spawn_flight_rig_from, spawn_flyable_ship},
    };

    /// The end of the saved-keybind path: a table carrying an override builds
    /// a rig that answers the NEW key and ignores the shipped one. Nothing
    /// between the save file and the ship re-states what `autopilot_off` is
    /// bound to, so this is the whole claim.
    #[test]
    fn a_rebound_action_answers_its_new_key_and_not_the_old_one() {
        use bevy::input::InputPlugin;
        use nova_input::prelude::BindingSpec;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_autopilot_off_input);

        let (ship, _) = spawn_flyable_ship(app.world_mut());
        app.world_mut()
            .entity_mut(ship)
            .insert(Autopilot::engage(AutopilotAction::Stop));

        let mut bindings = InputBindings::from_actions(crate::input::bindings::flight_bindings());
        bindings.apply_overrides(
            &[(
                "autopilot_off".to_string(),
                BindingSpec {
                    keyboard: vec![nova_input::prelude::InputSource::Keyboard(KeyCode::KeyJ)],
                    gamepad: vec![],
                },
            )]
            .into_iter()
            .collect(),
        );

        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig_from(&mut app, bindings);
        app.update();

        // Z is what the game ships with, and it is no longer bound.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyZ);
        app.update();
        app.update();
        assert!(
            app.world().get::<Autopilot>(ship).is_some(),
            "the old key is unbound; it must not disengage the autopilot"
        );

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyZ);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyJ);
        app.update();
        app.update();
        assert!(
            app.world().get::<Autopilot>(ship).is_none(),
            "the saved key disengages the autopilot"
        );
    }

    #[test]
    fn a_saved_binding_on_the_new_roll_key_yields_to_the_fixed_default() {
        use nova_input::prelude::{BindingSpec, InputSource};

        let mut bindings = InputBindings::from_actions(crate::input::bindings::flight_bindings());
        bindings.apply_overrides(
            &[(
                "autopilot_off".to_string(),
                BindingSpec {
                    keyboard: vec![InputSource::Keyboard(KeyCode::KeyQ)],
                    gamepad: vec![],
                },
            )]
            .into_iter()
            .collect(),
        );

        assert_eq!(
            bindings
                .get("autopilot_off")
                .expect("CANCEL is bound")
                .spec()
                .keyboard,
            vec![InputSource::Keyboard(KeyCode::KeyZ)],
            "a saved override cannot silently make Q fire both CANCEL and roll"
        );
        assert_eq!(
            bindings
                .get("roll_left")
                .expect("roll is bound")
                .spec()
                .keyboard,
            vec![InputSource::Keyboard(KeyCode::KeyQ)],
        );
        assert!(!bindings.overrides().contains_key("autopilot_off"));
    }

    /// The other end of the same path: a rebind made while the ship is ALREADY
    /// flying. The pause overlay is the only rebind surface reachable with a
    /// live rig, so a rig that only reads the table at spawn would keep the old
    /// key for the rest of the session.
    #[test]
    fn a_rebind_made_in_flight_reaches_the_live_rig() {
        use bevy::input::InputPlugin;
        use nova_input::prelude::BindingSpec;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_autopilot_off_input);
        app.insert_resource(InputBindings::from_actions(
            crate::input::bindings::flight_bindings(),
        ));
        app.add_systems(
            Update,
            rebuild_flight_input_on_rebind.run_if(resource_changed::<InputBindings>),
        );

        let (ship, _) = spawn_flyable_ship(app.world_mut());
        app.world_mut()
            .entity_mut(ship)
            .insert(Autopilot::engage(AutopilotAction::Stop));
        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        app.update();

        app.world_mut().resource_mut::<InputBindings>().rebind(
            "autopilot_off",
            BindingSpec {
                keyboard: vec![nova_input::prelude::InputSource::Keyboard(KeyCode::KeyQ)],
                gamepad: vec![],
            },
        );
        app.update();

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyZ);
        app.update();
        app.update();
        assert!(
            app.world().get::<Autopilot>(ship).is_some(),
            "the rig let go of the shipped key"
        );

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyZ);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyQ);
        app.update();
        app.update();
        assert!(
            app.world().get::<Autopilot>(ship).is_none(),
            "and took the new one without a reload"
        );
    }

    /// The rebuild despawns the rig, and a despawned action emits no
    /// `Complete`. Held gestures have to be released BY the rebuild, or the
    /// ship keeps burning with nothing pressed.
    #[test]
    fn a_rebuild_releases_the_gesture_that_was_held_through_it() {
        use bevy::input::InputPlugin;
        use nova_input::prelude::BindingSpec;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_flight_burn_input);
        app.add_observer(on_flight_burn_input_completed);
        app.insert_resource(InputBindings::from_actions(
            crate::input::bindings::flight_bindings(),
        ));
        app.add_systems(
            Update,
            rebuild_flight_input_on_rebind.run_if(resource_changed::<InputBindings>),
        );

        let (ship, _) = spawn_flyable_ship(app.world_mut());
        app.world_mut().entity_mut(ship).insert((
            FlightIntent::default(),
            RcsActive,
            RcsIntent(Vec3::X),
        ));
        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        app.update();

        // W held: the drive is commanded.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.update();
        assert!(
            app.world().get::<FlightIntent>(ship).unwrap().burn > 0.0,
            "the held key commands the drive"
        );

        // Reset Defaults under the held key: the rig is torn down and rebuilt.
        app.world_mut().resource_mut::<InputBindings>().rebind(
            "autopilot_off",
            BindingSpec {
                keyboard: vec![nova_input::prelude::InputSource::Keyboard(KeyCode::KeyQ)],
                gamepad: vec![],
            },
        );
        app.update();

        assert_eq!(
            app.world().get::<FlightIntent>(ship).unwrap().burn,
            0.0,
            "the drive is released, not stranded at full throttle"
        );
        assert!(
            app.world().get::<RcsActive>(ship).is_none(),
            "and so is the RCS modal"
        );
        assert_eq!(
            app.world().get::<RcsIntent>(ship).unwrap().0,
            Vec3::ZERO,
            "with its held offset nulled"
        );
    }

    /// Only a fresh burn press takes the ship back. `Fire` repeats every frame
    /// the key is held, so a burn held from before X cancelled the new STOP on
    /// the next frame, and the player never saw the brake or its prediction.
    #[test]
    fn a_burn_held_before_stop_does_not_cancel_it() {
        use bevy::input::InputPlugin;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_message::<MatchRefusal>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_flight_burn_input)
            .add_observer(on_flight_burn_input_started)
            .add_observer(on_flight_burn_input_completed)
            .add_observer(on_autopilot_stop_input);

        let (ship, _) = spawn_flyable_ship(app.world_mut());
        app.world_mut()
            .entity_mut(ship)
            .insert(FlightIntent::default());
        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        app.update();

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.update();
        tap(&mut app, KeyCode::KeyX);
        for frame in 0..5 {
            app.update();
            assert!(
                app.world().get::<FlightIntent>(ship).unwrap().burn > 0.0,
                "frame {frame}: the held key still fires"
            );
            assert_eq!(
                app.world().get::<Autopilot>(ship).map(|ap| ap.action),
                Some(AutopilotAction::Stop),
                "frame {frame}: the held burn leaves STOP engaged"
            );
        }

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyW);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.update();
        app.update();
        assert!(
            app.world().get::<Autopilot>(ship).is_none(),
            "a fresh burn press takes the ship back"
        );
    }

    /// The real rig with the STOP, burn and RCS observers, a player ship with
    /// a full magazine, and a moving body on its travel lock. MATCH refusals
    /// collect in a `Messages` resource nothing clears, so a test reads every
    /// one it caused.
    fn match_rig_app() -> (App, Entity, Entity) {
        use bevy::input::InputPlugin;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.init_resource::<Messages<MatchRefusal>>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_flight_burn_input)
            .add_observer(on_flight_burn_input_started)
            .add_observer(on_flight_burn_input_completed)
            .add_observer(on_autopilot_stop_input)
            .add_observer(on_rcs_modifier_start)
            .add_observer(on_rcs_modifier_released);

        let (ship, _) = spawn_flyable_ship(app.world_mut());
        let target = app.world_mut().spawn(LinearVelocity(Vec3::X)).id();
        app.world_mut().entity_mut(ship).insert((
            FlightIntent::default(),
            RcsIntent::default(),
            RcsBudget::default(),
            TravelLock(Some(target)),
        ));
        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        app.update();
        (app, ship, target)
    }

    fn keys(app: &mut App) -> Mut<'_, ButtonInput<KeyCode>> {
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>()
    }

    fn engaged(app: &App, ship: Entity) -> Option<AutopilotAction> {
        app.world().get::<Autopilot>(ship).map(|ap| ap.action)
    }

    fn match_refusals(app: &App) -> Vec<MatchRefusalType> {
        let messages = app.world().resource::<Messages<MatchRefusal>>();
        messages
            .get_cursor()
            .read(messages)
            .map(|MatchRefusal(refusal)| *refusal)
            .collect()
    }

    /// Shift + X engages MATCH on the travel lock and never STOP, in either
    /// press order and in one frame. Releasing Shift keeps it; Shift + X again
    /// cancels it; plain X is still STOP and takes over; a fresh burn press
    /// takes the ship back.
    #[test]
    fn shift_x_matches_the_travel_lock_and_never_stops() {
        let (mut app, ship, target) = match_rig_app();
        let matching = Some(AutopilotAction::MatchTarget { target });

        keys(&mut app).press(KeyCode::ShiftLeft);
        app.update();
        app.update();
        keys(&mut app).press(KeyCode::KeyX);
        for frame in 0..3 {
            app.update();
            assert_eq!(engaged(&app, ship), matching, "frame {frame}: Shift + X");
        }
        keys(&mut app).release(KeyCode::KeyX);
        app.update();
        keys(&mut app).release(KeyCode::ShiftLeft);
        app.update();
        app.update();
        assert_eq!(engaged(&app, ship), matching, "releasing Shift keeps MATCH");

        keys(&mut app).press(KeyCode::ShiftLeft);
        app.update();
        assert_eq!(
            engaged(&app, ship),
            None,
            "a fresh Shift enters RCS and drops MATCH"
        );
        tap(&mut app, KeyCode::KeyX);
        assert_eq!(engaged(&app, ship), matching, "Shift + X engages again");
        tap(&mut app, KeyCode::KeyX);
        assert_eq!(engaged(&app, ship), None, "Shift + X again cancels MATCH");
        keys(&mut app).release(KeyCode::ShiftLeft);
        app.update();

        // Both keys in one frame: the modifier's Start runs first and drops
        // nothing, so the chord engages MATCH and keeps it.
        keys(&mut app).press(KeyCode::ShiftLeft);
        keys(&mut app).press(KeyCode::KeyX);
        app.update();
        app.update();
        assert_eq!(engaged(&app, ship), matching, "one-frame Shift + X");
        keys(&mut app).release(KeyCode::KeyX);
        keys(&mut app).release(KeyCode::ShiftLeft);
        app.update();
        app.update();

        tap(&mut app, KeyCode::KeyX);
        assert_eq!(
            engaged(&app, ship),
            Some(AutopilotAction::Stop),
            "plain X is still STOP, and it takes over from MATCH"
        );

        app.world_mut()
            .entity_mut(ship)
            .insert(Autopilot::engage(AutopilotAction::MatchTarget { target }));
        keys(&mut app).press(KeyCode::KeyW);
        app.update();
        app.update();
        assert_eq!(
            engaged(&app, ship),
            None,
            "a fresh burn press cancels MATCH"
        );
        assert!(match_refusals(&app).is_empty(), "nothing was refused");
    }

    /// Shift + X with no travel lock is plain X: it engages STOP and posts no
    /// refusal. Over a lock with no velocity, the RCS withheld or an empty
    /// magazine it posts its refusal and flies nothing: it never falls
    /// through to STOP.
    #[test]
    fn shift_x_without_a_lock_stops_and_with_a_lock_refuses_with_a_notice() {
        let (mut app, ship, _) = match_rig_app();
        let chord = |app: &mut App| {
            keys(app).press(KeyCode::ShiftLeft);
            app.update();
            tap(app, KeyCode::KeyX);
            keys(app).release(KeyCode::ShiftLeft);
            app.update();
        };

        app.world_mut().entity_mut(ship).insert(TravelLock(None));
        chord(&mut app);
        assert_eq!(
            engaged(&app, ship),
            Some(AutopilotAction::Stop),
            "with no lock the chord is plain STOP"
        );
        assert!(
            match_refusals(&app).is_empty(),
            "with no lock the chord posts no MATCH refusal"
        );
        app.world_mut().entity_mut(ship).remove::<Autopilot>();

        let still = app.world_mut().spawn_empty().id();
        app.world_mut()
            .entity_mut(ship)
            .insert(TravelLock(Some(still)));
        chord(&mut app);
        let moving = app.world_mut().spawn(LinearVelocity(Vec3::Z)).id();
        app.world_mut().entity_mut(ship).insert((
            TravelLock(Some(moving)),
            ShipCapabilities {
                rcs_enabled: false,
                ..default()
            },
        ));
        chord(&mut app);
        app.world_mut()
            .entity_mut(ship)
            .insert(ShipCapabilities::default());
        let mut budget = *app.world().get::<RcsBudget>(ship).unwrap();
        budget.spent = budget.capacity;
        app.world_mut().entity_mut(ship).insert(budget);
        chord(&mut app);

        assert_eq!(engaged(&app, ship), None, "no refused chord flies anything");
        assert_eq!(
            match_refusals(&app),
            vec![
                MatchRefusalType::NoTarget,
                MatchRefusalType::RcsDisabled,
                MatchRefusalType::RcsEmpty,
            ],
            "each refusal says why"
        );
    }

    /// End-to-end through the REAL flight rig and EnhancedInputPlugin: a GOTO
    /// keypress engages the autopilot only when a live controller grants GOTO.
    /// With the capability off the press is a no-op even with a valid lock;
    /// the gate deleted, the first press would engage and this test would fail.
    #[test]
    fn goto_keypress_is_gated_by_the_ship_capability() {
        use bevy::input::InputPlugin;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        // The autopilot observers are pause-gated.
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_message::<DockPressRefusal>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_autopilot_goto_input);

        // A player ship that cannot GOTO, plus a valid lock.
        let (ship, _controller) = spawn_flyable_ship(app.world_mut());
        app.world_mut().entity_mut(ship).insert(ShipCapabilities {
            goto_enabled: false,
            ..default()
        });
        let target = app.world_mut().spawn_empty().id();
        app.world_mut()
            .entity_mut(ship)
            .insert(TravelLock(Some(target)));

        // The context registry finalizes in App::finish; run the lifecycle
        // before spawning the rig, like the production app does.
        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        app.update();

        // Press G with GOTO off: nothing engages.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyG);
        app.update();
        app.update();
        assert!(
            app.world().get::<Autopilot>(ship).is_none(),
            "GOTO off: the keypress must not engage the autopilot"
        );

        // Release, turn GOTO back on, press again: now it engages on the lock.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyG);
        app.update();
        app.world_mut()
            .entity_mut(ship)
            .insert(ShipCapabilities::default());
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyG);
        app.update();
        app.update();
        assert!(
            matches!(
                app.world().get::<Autopilot>(ship).map(|ap| ap.action),
                Some(AutopilotAction::Goto { target: t }) if t == target
            ),
            "GOTO on: the keypress engages GOTO on the lock"
        );
    }

    /// The TAB interface blocks flight input exactly like the pause menu: the
    /// burn observer self-guards on `PauseStates::blocks_flight`, so a throttle
    /// press in `Interface` must NOT move `FlightIntent`. This pins the guard-
    /// widen from `== Paused` to `!= Unpaused`; narrowing it back to `==
    /// Paused` fails this test.
    #[test]
    fn flight_input_inert_while_the_interface_is_open() {
        use bevy::input::InputPlugin;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_flight_burn_input);

        let (ship, _controller) = spawn_flyable_ship(app.world_mut());
        // The burn observer writes an existing FlightIntent; give the ship one.
        app.world_mut()
            .entity_mut(ship)
            .insert(FlightIntent::default());
        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        app.update();

        // Open the interface, then press the throttle: intent stays put.
        app.world_mut()
            .resource_mut::<NextState<nova_gameplay::PauseStates>>()
            .set(nova_gameplay::PauseStates::Interface);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.update();
        app.update();
        assert_eq!(
            app.world().get::<FlightIntent>(ship).map(|i| i.burn),
            Some(0.0),
            "a throttle press while the interface is open must not move FlightIntent"
        );

        // Close the interface (back to Unpaused) and press again: now it burns,
        // proving the press itself is live and the freeze is what suppressed it.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyW);
        app.update();
        app.world_mut()
            .resource_mut::<NextState<nova_gameplay::PauseStates>>()
            .set(nova_gameplay::PauseStates::Unpaused);
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.update();
        app.update();
        assert!(
            app.world()
                .get::<FlightIntent>(ship)
                .is_some_and(|i| i.burn > 0.0),
            "the same press burns once the interface is closed"
        );
    }

    /// The full SHIFT gesture through the real rig: press enters RCS (marks the
    /// ship `RcsActive`, which is what freezes the helm, and disengages any
    /// autopilot); release exits and zeroes the held offset. Asserts after each
    /// step (`assert-each-gesture-step`).
    #[test]
    fn rcs_shift_gesture_enters_exits_and_disengages_autopilot() {
        use bevy::input::InputPlugin;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_rcs_modifier_start);
        app.add_observer(on_rcs_modifier_released);

        let (ship, _controller) = spawn_flyable_ship(app.world_mut());
        // Production inserts a default RcsIntent on player ships; add one plus an
        // engaged autopilot to prove entering RCS both zeroes on exit and
        // disengages the maneuver.
        app.world_mut().entity_mut(ship).insert((
            RcsIntent(Vec3::new(0.2, 0.1, -0.3)),
            Autopilot::engage(AutopilotAction::Stop),
        ));

        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        app.update();

        // Press SHIFT: RCS entered, autopilot gone.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ShiftLeft);
        app.update();
        app.update();
        assert!(
            app.world().get::<RcsActive>(ship).is_some(),
            "SHIFT on an RCS-granting ship enters fine-adjust"
        );
        assert!(
            app.world().get::<Autopilot>(ship).is_none(),
            "entering RCS disengages the autopilot (a flight input)"
        );
        // The helm's authority query is `Without<RcsActive>`; prove the ship is
        // now excluded from it, i.e. the heading is frozen.
        let mut helm_q = app
            .world_mut()
            .query_filtered::<Entity, (With<PlayerSpaceshipMarker>, Without<RcsActive>)>();
        assert_eq!(
            helm_q.iter(app.world()).count(),
            0,
            "RcsActive excludes the ship from manual rotation authority"
        );

        // Release SHIFT: RCS exited, held offset zeroed.
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::ShiftLeft);
        app.update();
        app.update();
        assert!(
            app.world().get::<RcsActive>(ship).is_none(),
            "releasing SHIFT exits RCS"
        );
        assert_eq!(
            app.world().get::<RcsIntent>(ship).unwrap().0,
            Vec3::ZERO,
            "releasing SHIFT zeroes the held virtual-joystick offset"
        );
    }

    /// RCS is a ROOT capability: SHIFT on a ship without it does not enter the
    /// mode. Deleting the `ship_capabilities` gate would engage it here and
    /// fail the test.
    #[test]
    fn rcs_shift_is_gated_by_the_ship_capability() {
        use bevy::input::InputPlugin;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_rcs_modifier_start);

        let (ship, _controller) = spawn_flyable_ship(app.world_mut());
        app.world_mut().entity_mut(ship).insert(ShipCapabilities {
            rcs_enabled: false,
            ..default()
        });

        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        app.update();

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ShiftLeft);
        app.update();
        app.update();
        assert!(
            app.world().get::<RcsActive>(ship).is_none(),
            "RCS off: SHIFT must not enter fine-adjust"
        );
    }

    /// While RCS is active, mouse motion drives the ship-local `RcsIntent` XZ
    /// plane (strafe + forward/back) from THIS frame's delta - SET, not a
    /// running accumulate (delta-driven, not a joystick). Outside RCS the
    /// same motion is ignored.
    #[test]
    fn rcs_mouse_motion_sets_intent_from_the_delta_only_while_active() {
        use bevy::input::{mouse::MouseMotion, InputPlugin};

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_rcs_modifier_start);
        app.add_observer(on_rcs_modifier_released);
        app.add_observer(on_rcs_aim);

        let (ship, _controller) = spawn_flyable_ship(app.world_mut());
        app.world_mut()
            .entity_mut(ship)
            .insert(RcsIntent::default());

        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        app.update();

        // Not in RCS yet: mouse motion must not move the intent.
        app.world_mut().write_message(MouseMotion {
            delta: Vec2::new(20.0, 0.0),
        });
        app.update();
        assert_eq!(
            app.world().get::<RcsIntent>(ship).unwrap().0,
            Vec3::ZERO,
            "mouse motion is ignored outside RCS mode"
        );

        // Enter RCS, then sweep the mouse right + forward (up = -y).
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ShiftLeft);
        app.update();
        app.world_mut().write_message(MouseMotion {
            delta: Vec2::new(20.0, -20.0),
        });
        app.update();
        let intent = app.world().get::<RcsIntent>(ship).unwrap().0;
        assert!(intent.x > 0.0, "mouse-right strafes +X (got {intent:?})");
        assert!(
            intent.z < 0.0,
            "mouse-forward (up) drives the ship forward, -Z (got {intent:?})"
        );
        assert_eq!(intent.y, 0.0, "mouse does not touch the vertical axis");

        // A SECOND, smaller motion REPLACES the intent (delta-driven) - it does
        // NOT accumulate on top of the first. (No decay runs in this harness, so
        // the only reason x shrinks is the SET.)
        app.world_mut().write_message(MouseMotion {
            delta: Vec2::new(10.0, 0.0),
        });
        app.update();
        let intent = app.world().get::<RcsIntent>(ship).unwrap().0;
        assert!(
            (intent.x - 10.0 * MousePath::Rcs.default_raw()).abs() < 1e-4,
            "x is the LAST delta (0.3), not the sum of both motions (got {})",
            intent.x
        );
        assert_eq!(
            intent.z, 0.0,
            "the second motion had no forward component, so z is set back to 0 (got {})",
            intent.z
        );
    }

    /// The pad's half of the same gesture: click the left stick to engage RCS,
    /// then push it to translate. The stick is a HELD position where the mouse
    /// is a delta, so it carries no gain at all - full deflection has to be
    /// full intent, not 3% of it, whatever the mouse sensitivity is set to.
    #[test]
    fn rcs_left_stick_drives_the_plane_only_while_active() {
        use bevy::input::InputPlugin;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_rcs_modifier_start);
        app.add_observer(on_rcs_modifier_released);
        app.add_observer(on_rcs_aim);

        let (ship, _controller) = spawn_flyable_ship(app.world_mut());
        app.world_mut()
            .entity_mut(ship)
            .insert(RcsIntent::default());

        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        app.update();

        // Upstream reads a pad through its ANALOG values, digital included, so
        // a test that only pressed `digital` would drive nothing here.
        let push = |app: &mut App, x: f32, y: f32| {
            let mut gamepad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
            gamepad.analog_mut().set(GamepadAxis::LeftStickX, x);
            gamepad.analog_mut().set(GamepadAxis::LeftStickY, y);
        };
        let click = |app: &mut App, down: bool| {
            let mut gamepad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
            gamepad
                .analog_mut()
                .set(GamepadButton::LeftThumb, if down { 1.0 } else { 0.0 });
        };

        push(&mut app, 0.6, 0.0);
        app.update();
        assert_eq!(
            app.world().get::<RcsIntent>(ship).unwrap().0,
            Vec3::ZERO,
            "the stick is ignored outside RCS mode"
        );

        click(&mut app, true);
        app.update();
        push(&mut app, 0.6, 0.6);
        app.update();
        let intent = app.world().get::<RcsIntent>(ship).unwrap().0;
        assert!(intent.x > 0.0, "stick-right strafes +X (got {intent:?})");
        assert!(
            intent.z < 0.0,
            "stick-forward drives the ship forward, -Z, as mouse-up does (got {intent:?})"
        );
        assert_eq!(intent.y, 0.0, "the stick does not touch the vertical axis");

        push(&mut app, 1.0, 0.0);
        app.update();
        let intent = app.world().get::<RcsIntent>(ship).unwrap().0;
        assert!(
            (intent.x - 1.0).abs() < 1e-4,
            "full deflection is full intent, not {}",
            intent.x
        );
    }

    /// A root with no `ShipCapabilities` component must stay flyable and offer
    /// every maneuver - capability is decoupled from `flyable`, so a missing
    /// component falls back to the all-enabled default and never bricks the
    /// ship. This is the production default (a root carries `ShipCapabilities`
    /// only once the content authors one or a `SetShipCapability*` action runs).
    /// Guards the fail-closed hazard.
    #[test]
    fn a_root_without_capabilities_is_flyable_and_offers_every_maneuver() {
        let mut world = hint_world();
        // A live controller and a thruster, and NO ShipCapabilities on the
        // root: the production default for content that authors none.
        let ship = world.spawn(PlayerSpaceshipMarker).id();
        world.spawn((
            ChildOf(ship),
            ControllerSectionMarker,
            PDController {
                frequency: 4.0,
                damping_ratio: 4.0,
                max_angular_acceleration: 40.0,
                sustained_angular_speed: f32::INFINITY,
            },
        ));
        world.spawn((ChildOf(ship), ThrusterSectionMarker));
        let lock = world.spawn_empty().id();
        let well = world.spawn_empty().id();
        world
            .entity_mut(ship)
            .insert((TravelLock(Some(lock)), DominantWell(well)));

        world.run_system_once(update_flight_verb_hints).unwrap();
        let hints = world.resource::<FlightVerbHints>().clone();
        assert!(hints.stop.available, "flyable despite no capabilities");
        assert!(
            hints.goto.available,
            "GOTO defaults on without capabilities"
        );
        assert!(
            hints.orbit.available,
            "ORBIT defaults on without capabilities"
        );
    }

    /// The RCS sensitivity scales the MOUSE half of fine-adjust and nothing
    /// else: the left stick is the pad's own half of the same gesture and full
    /// deflection stays full intent, whatever the slider says.
    #[test]
    fn the_rcs_sensitivity_scales_the_mouse_and_never_the_stick() {
        use bevy::input::{mouse::MouseMotion, InputPlugin};
        use nova_input::prelude::{MousePath, MouseSensitivity, MouseSensitivityPlugin};

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.add_plugins(MouseSensitivityPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_rcs_modifier_start);
        app.add_observer(on_rcs_aim);

        let (ship, _controller) = spawn_flyable_ship(app.world_mut());
        app.world_mut()
            .entity_mut(ship)
            .insert(RcsIntent::default());

        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        app.update();

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ShiftLeft);
        app.update();

        // Small enough that the top of the range still lands under the
        // observer's own clamp, so this measures the gain and not the clamp.
        let sweep = |app: &mut App| {
            app.world_mut().write_message(MouseMotion {
                delta: Vec2::new(4.0, 0.0),
            });
            app.update();
            app.world().get::<RcsIntent>(ship).unwrap().0.x
        };

        let at_default = sweep(&mut app);
        assert!(
            (at_default - 4.0 * MousePath::Rcs.default_raw()).abs() < 1e-6,
            "the rig starts on the RCS default (got {at_default})"
        );

        // The slider goes to its top with the ship already flying.
        app.world_mut()
            .resource_mut::<MouseSensitivity>()
            .set_percent(MousePath::Rcs, 500.0);
        let at_top = sweep(&mut app);
        assert!(
            (at_top - 4.0 * MousePath::Rcs.range().raw(500.0)).abs() < 1e-6,
            "the setting reaches a rig that already existed (got {at_top})"
        );

        // The other two sliders are not this one.
        let mut sensitivity = app.world_mut().resource_mut::<MouseSensitivity>();
        sensitivity.set_percent(MousePath::Look, 300.0);
        sensitivity.set_percent(MousePath::FreeCamera, 300.0);
        assert!(
            (sweep(&mut app) - at_top).abs() < 1e-9,
            "the look and free-camera sliders leave RCS alone"
        );

        // The pad, at the same top-of-range setting: full deflection is still
        // full intent, never five times it.
        let mut gamepad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
        gamepad.analog_mut().set(GamepadAxis::LeftStickX, 1.0);
        app.update();
        let intent = app.world().get::<RcsIntent>(ship).unwrap().0.x;
        assert!(
            (intent - 1.0).abs() < 1e-4,
            "the stick carries no sensitivity of its own (got {intent})"
        );
    }

    /// A player ship docked to a partner in neutral, built by hand: the
    /// docking plugin supplies the helm and release observers, and neither
    /// hull drives. Time never advances, so `FixedUpdate` never runs: the
    /// ports are bare entities, and `release_broken_docking_connections`
    /// would release the dock on the first fixed tick.
    fn docked_rig_app() -> (App, Entity, Entity) {
        use bevy::input::InputPlugin;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::ZERO,
        ));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_plugins(DockingSectionPlugin { render: false });
        // Undock spawns an `UndockSeparation` with `JointCollisionDisabled`,
        // whose avian `on_add` hook reads `JointGraph`. Physics is not in
        // this app, so the resource is inserted here.
        app.init_resource::<avian3d::dynamics::joints::joint_graph::JointGraph>();
        app.add_message::<MatchRefusal>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_flight_burn_input)
            .add_observer(on_flight_burn_input_started)
            .add_observer(on_autopilot_stop_input)
            .add_observer(on_autopilot_goto_input)
            .add_observer(on_autopilot_orbit_input)
            .add_observer(on_autopilot_off_input)
            .add_observer(on_dock_input)
            .add_observer(on_dock_helm_input)
            .add_observer(on_rcs_modifier_start);

        let (ship, _) = spawn_flyable_ship(app.world_mut());
        let partner = app.world_mut().spawn(SpaceshipRootMarker).id();
        let ports = [(); 2].map(|_| app.world_mut().spawn_empty().id());
        let connection = app
            .world_mut()
            .spawn(DockingConnection {
                first_ship: ship,
                first_section: ports[0],
                second_ship: partner,
                second_section: ports[1],
                helm: DockedHelmType::Neutral,
                measurement_fault: false,
            })
            .id();
        for hull in [ship, partner] {
            app.world_mut().entity_mut(hull).insert(DockedShip {
                connection,
                helm: Quat::IDENTITY,
                drives: false,
            });
        }

        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        app.update();
        (app, ship, connection)
    }

    /// Press `key`, let the rig act, and let it go again.
    fn tap(app: &mut App, key: KeyCode) {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(key);
        app.update();
        app.update();
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(key);
        app.update();
    }

    #[test]
    fn h_takes_and_releases_the_helm_and_d_still_undocks() {
        let (mut app, ship, connection) = docked_rig_app();
        let helm = |app: &App| {
            app.world()
                .get::<DockingConnection>(connection)
                .map(|c| c.helm)
        };

        tap(&mut app, KeyCode::KeyH);
        assert_eq!(
            helm(&app),
            Some(DockedHelmType::Held(ship)),
            "H takes the helm"
        );
        tap(&mut app, KeyCode::KeyH);
        assert_eq!(helm(&app), Some(DockedHelmType::Neutral), "H hands it back");
        tap(&mut app, KeyCode::KeyH);
        assert!(
            app.world().get::<DockedShip>(ship).is_some(),
            "neither press let go of the dock"
        );

        tap(&mut app, KeyCode::KeyD);
        assert!(
            app.world().get::<DockedShip>(ship).is_none(),
            "D undocks, whoever holds the helm"
        );
        assert!(app.world().get_entity(connection).is_err());
    }

    /// RCS mode never outlives the helm. `FixedUpdate` does not run in this
    /// rig, so the test writes `drives` the way the assembly pass would.
    #[test]
    fn rcs_mode_ends_whenever_the_docked_player_does_not_drive() {
        let (mut app, ship, _) = docked_rig_app();
        app.add_observer(on_rcs_modifier_released)
            .add_systems(Update, release_rcs_without_the_helm);
        let set_drives = |app: &mut App, drives: bool| {
            app.world_mut().get_mut::<DockedShip>(ship).unwrap().drives = drives;
        };
        let rcs = |app: &App| {
            (
                app.world().get::<RcsActive>(ship).is_some(),
                app.world().get::<RcsIntent>(ship).unwrap().0,
            )
        };
        let shift = |app: &mut App, down: bool| {
            let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
            if down {
                keys.press(KeyCode::ShiftLeft);
            } else {
                keys.release(KeyCode::ShiftLeft);
            }
        };

        // Docked with SHIFT already held from the approach.
        app.world_mut()
            .entity_mut(ship)
            .insert((RcsActive, RcsIntent(Vec3::X)));
        app.update();
        assert_eq!(rcs(&app), (false, Vec3::ZERO), "a neutral dock ends RCS");

        // Take the helm and trim: RCS holds while the player drives.
        tap(&mut app, KeyCode::KeyH);
        set_drives(&mut app, true);
        shift(&mut app, true);
        app.update();
        app.update();
        app.world_mut().get_mut::<RcsIntent>(ship).unwrap().0 = Vec3::X;
        app.update();
        assert!(rcs(&app).0, "the driver keeps RCS");

        // Hand the helm back with SHIFT still held.
        tap(&mut app, KeyCode::KeyH);
        set_drives(&mut app, false);
        app.update();
        assert_eq!(rcs(&app), (false, Vec3::ZERO), "relinquishing ends RCS");

        // Retaking the helm does not restore it; a fresh SHIFT press does.
        tap(&mut app, KeyCode::KeyH);
        set_drives(&mut app, true);
        app.update();
        assert!(!rcs(&app).0, "RCS waits for a fresh SHIFT");
        shift(&mut app, false);
        app.update();
        shift(&mut app, true);
        app.update();
        app.update();
        assert!(rcs(&app).0, "a fresh SHIFT enters RCS");
    }

    #[test]
    fn neutral_refuses_player_flight_verbs_but_z_disengages() {
        let (mut app, ship, _) = docked_rig_app();
        let beacon = app.world_mut().spawn_empty().id();
        let well = app.world_mut().spawn_empty().id();
        // A maneuver left frozen from when the player last held the helm.
        app.world_mut().entity_mut(ship).insert((
            FlightIntent::default(),
            RcsIntent::default(),
            TravelLock(Some(beacon)),
            DominantWell(well),
            Autopilot::engage(AutopilotAction::Stop),
        ));

        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::KeyW);
        app.update();
        app.update();
        assert_eq!(
            app.world().get::<FlightIntent>(ship).unwrap().burn,
            0.0,
            "no burn"
        );
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::KeyW);
        app.update();
        tap(&mut app, KeyCode::ShiftLeft);
        assert!(app.world().get::<RcsActive>(ship).is_none(), "no RCS");
        for key in [KeyCode::KeyX, KeyCode::KeyG, KeyCode::KeyO] {
            tap(&mut app, key);
            assert_eq!(
                app.world()
                    .get::<Autopilot>(ship)
                    .map(|autopilot| autopilot.action),
                Some(AutopilotAction::Stop),
                "{key:?} neither toggles nor replaces the frozen maneuver"
            );
        }

        tap(&mut app, KeyCode::KeyZ);
        assert!(
            app.world().get::<Autopilot>(ship).is_none(),
            "Z still disengages"
        );
        assert!(
            app.world().get::<DockedShip>(ship).is_some(),
            "and keeps the dock"
        );
    }

    /// The disengage branch runs AHEAD of the docked gate: a GOTO a docked
    /// hull is holding - whether engaged before the dock or set by the Map
    /// while docked - still answers to G. Once it is gone, the gate underneath
    /// is unchanged: a fresh engage still waits for the helm.
    #[test]
    fn g_cancels_a_goto_held_while_docked_without_the_helm() {
        let (mut app, ship, _) = docked_rig_app();
        let target = app.world_mut().spawn_empty().id();
        app.world_mut().entity_mut(ship).insert((
            TravelLock(Some(target)),
            Autopilot::engage(AutopilotAction::Goto { target }),
        ));

        tap(&mut app, KeyCode::KeyG);
        assert!(
            app.world().get::<Autopilot>(ship).is_none(),
            "G cancels the held GOTO even though the hull is docked without the helm"
        );

        tap(&mut app, KeyCode::KeyG);
        assert!(
            app.world().get::<Autopilot>(ship).is_none(),
            "the docked gate still refuses a fresh GOTO without the helm"
        );
    }

    /// A chart GOTO flies `GotoPos` at its mark. G toggles it off like a
    /// `Goto`, and does not swap it for a `Goto` of the travel lock.
    #[test]
    fn g_cancels_a_chart_goto_flying_its_mark() {
        let (mut app, ship, _lock, _pad) = chord_rig_app();
        app.world_mut()
            .entity_mut(ship)
            .insert(Autopilot::engage(AutopilotAction::GotoPos {
                position: Vec3::new(0.0, 0.0, -50_000.0),
            }));

        tap(&mut app, KeyCode::KeyG);
        assert!(
            app.world().get::<Autopilot>(ship).is_none(),
            "G cancels the mark's GotoPos"
        );
    }

    /// Set a pad button the way a device does: the rig reads the analog
    /// value, `InputSources` the digital state.
    fn set_pad(app: &mut App, pad: Entity, button: GamepadButton, down: bool) {
        let mut gamepad = app.world_mut().get_mut::<Gamepad>(pad).unwrap();
        gamepad
            .analog_mut()
            .set(button, if down { 1.0 } else { 0.0 });
        if down {
            gamepad.digital_mut().press(button);
        } else {
            gamepad.digital_mut().release(button);
        }
    }

    /// Press a pad button, let the rig act, and let it go again.
    fn tap_pad(app: &mut App, pad: Entity, button: GamepadButton) {
        set_pad(app, pad, button, true);
        app.update();
        app.update();
        set_pad(app, pad, button, false);
        app.update();
    }

    /// What the DOCK press asked for and said.
    #[derive(Resource, Default, Debug, PartialEq)]
    struct DockLog {
        requests: Vec<(Entity, Entity)>,
        refusals: Vec<DockPressRefusalType>,
    }

    fn drain_dock_log(app: &mut App) -> DockLog {
        std::mem::take(&mut *app.world_mut().resource_mut::<DockLog>())
    }

    /// A free player ship with a travel lock and a dominant well, so the GOTO
    /// and ORBIT buttons alone would each engage. The rig, a pad, and a log
    /// of every dock request and refusal.
    fn chord_rig_app() -> (App, Entity, Entity, Entity) {
        use bevy::input::InputPlugin;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, InputPlugin, EnhancedInputPlugin));
        app.add_plugins(bevy::state::app::StatesPlugin);
        app.init_state::<nova_gameplay::PauseStates>();
        app.add_message::<DockPressRefusal>();
        app.init_resource::<DockLog>();
        app.add_input_context::<FlightInputMarker>();
        app.add_observer(on_autopilot_goto_input)
            .add_observer(on_autopilot_orbit_input)
            .add_observer(on_dock_input)
            .add_observer(on_dock_helm_input)
            .add_observer(on_rcs_modifier_start)
            .add_observer(on_rcs_modifier_released)
            .add_observer(
                |request: On<DockingConnectionRequest>, mut log: ResMut<DockLog>| {
                    log.requests.push((request.entity, request.target));
                },
            )
            .add_systems(
                Update,
                |mut refusals: MessageReader<DockPressRefusal>, mut log: ResMut<DockLog>| {
                    for DockPressRefusal(refusal) in refusals.read() {
                        log.refusals.push(*refusal);
                    }
                },
            );

        let (ship, _) = spawn_flyable_ship(app.world_mut());
        let lock = app.world_mut().spawn(SpaceshipRootMarker).id();
        let well = app.world_mut().spawn_empty().id();
        app.world_mut().entity_mut(ship).insert((
            RcsIntent::default(),
            TravelLock(Some(lock)),
            DominantWell(well),
        ));
        app.finish();
        app.cleanup();
        app.update();
        spawn_flight_rig(&mut app);
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        app.update();
        (app, ship, lock, pad)
    }

    /// On a pad DOCK is L3 + Y. The chord asks, refuses and stays silent as
    /// the `D` key does in the same state, and the two buttons under L3 never
    /// fly the GOTO or the ORBIT they engage alone.
    #[test]
    fn the_modifier_turns_the_goto_button_into_the_dock_press() {
        let (mut app, ship, lock, pad) = chord_rig_app();
        tap_pad(&mut app, pad, GamepadButton::North);
        assert_eq!(
            engaged(&app, ship),
            Some(AutopilotAction::Goto { target: lock }),
            "control: Y alone is GOTO"
        );
        app.world_mut().entity_mut(ship).remove::<Autopilot>();
        tap_pad(&mut app, pad, GamepadButton::South);
        assert!(
            matches!(engaged(&app, ship), Some(AutopilotAction::Orbit { .. })),
            "control: A alone is ORBIT"
        );
        assert_eq!(drain_dock_log(&mut app), DockLog::default());

        type Scene = fn(&mut World, Entity);
        let cases: [(&str, Scene, fn(Entity, Entity) -> DockLog); 3] = [
            (
                "a lock",
                |_, _| {},
                // The lock is a hull with no port: the press asks and says so.
                |ship, lock| DockLog {
                    requests: vec![(ship, lock)],
                    refusals: vec![DockPressRefusalType::NoFreePort],
                },
            ),
            (
                "no lock",
                |world, ship| {
                    world.entity_mut(ship).insert(TravelLock(None));
                },
                |_, _| DockLog {
                    requests: vec![],
                    refusals: vec![DockPressRefusalType::NoLock],
                },
            ),
            (
                "DOCK withheld",
                |world, ship| {
                    world.entity_mut(ship).insert(ShipCapabilities {
                        dock_enabled: false,
                        ..default()
                    });
                },
                |_, _| DockLog::default(),
            ),
        ];
        for (case, scene, expected) in cases {
            let (mut app, ship, lock, pad) = chord_rig_app();
            scene(app.world_mut(), ship);

            tap(&mut app, KeyCode::KeyD);
            assert_eq!(
                drain_dock_log(&mut app),
                expected(ship, lock),
                "{case}: the key"
            );

            set_pad(&mut app, pad, GamepadButton::LeftThumb, true);
            app.update();
            app.update();
            tap_pad(&mut app, pad, GamepadButton::North);
            assert_eq!(
                drain_dock_log(&mut app),
                expected(ship, lock),
                "{case}: L3 + Y answers as the key does"
            );
            tap_pad(&mut app, pad, GamepadButton::South);
            assert_eq!(
                engaged(&app, ship),
                None,
                "{case}: neither button under L3 engages its own maneuver"
            );
            assert_eq!(
                drain_dock_log(&mut app),
                DockLog::default(),
                "{case}: L3 + A is HELM, which a free hull has none of"
            );
        }
    }

    /// Docked without the helm an L3 press enters no RCS mode, and the chord
    /// reads the modifier itself: L3 + A takes and hands back the helm and
    /// L3 + Y undocks, as `H` and `D` do.
    #[test]
    fn the_chords_take_the_helm_and_undock_a_docked_hull() {
        let (mut app, ship, connection) = docked_rig_app();
        let well = app.world_mut().spawn_empty().id();
        app.world_mut().entity_mut(ship).insert(DominantWell(well));
        let pad = app.world_mut().spawn(Gamepad::default()).id();
        app.update();
        let helm = |app: &App| {
            app.world()
                .get::<DockingConnection>(connection)
                .map(|c| c.helm)
        };

        set_pad(&mut app, pad, GamepadButton::LeftThumb, true);
        app.update();
        app.update();
        assert!(
            app.world().get::<RcsActive>(ship).is_none(),
            "a docked hull without the helm enters no RCS mode"
        );

        tap_pad(&mut app, pad, GamepadButton::South);
        assert_eq!(
            helm(&app),
            Some(DockedHelmType::Held(ship)),
            "L3 + A takes the helm"
        );
        tap_pad(&mut app, pad, GamepadButton::South);
        assert_eq!(
            helm(&app),
            Some(DockedHelmType::Neutral),
            "L3 + A hands it back"
        );
        assert_eq!(engaged(&app, ship), None, "and never parks an ORBIT");

        tap_pad(&mut app, pad, GamepadButton::North);
        assert!(
            app.world().get::<DockedShip>(ship).is_none(),
            "L3 + Y undocks"
        );
        assert!(app.world().get_entity(connection).is_err());
    }
}
