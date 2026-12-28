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
