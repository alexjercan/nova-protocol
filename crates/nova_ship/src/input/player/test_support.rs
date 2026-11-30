//! Shared rigs for the player-input tests: a world with the flight rig's
//! actions bound as in the real rig, and a flyable ship on it.

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use nova_gameplay::prelude::*;
use nova_input::prelude::*;

use super::flight_rig::{
    flight_input_rig, AutopilotGotoInput, AutopilotOffInput, AutopilotOrbitInput,
    AutopilotStopInput, RcsModifierInput,
};
use crate::{
    input::bindings::{camera_bindings, flight_bindings},
    prelude::*,
};

/// Spawn the REAL flight rig, bound from the REAL defaults. Every rig test
/// goes through here so none of them can drift from what the game ships.
pub(crate) fn spawn_flight_rig(app: &mut App) -> Entity {
    spawn_flight_rig_from(app, InputBindings::from_actions(flight_bindings()))
}

/// The real flight rig, built from a table a test has changed - what a saved
/// rebind does on the way in.
pub(crate) fn spawn_flight_rig_from(app: &mut App, bindings: InputBindings) -> Entity {
    app.world_mut().spawn(flight_input_rig(&bindings)).id()
}

/// A world with the flight rig's four autopilot actions bound as in
/// the real rig, plus the resources the resolver reads.
pub(super) fn hint_world() -> World {
    let mut world = World::new();
    world.init_resource::<FlightVerbHints>();
    world.init_resource::<crate::sections::prelude::StationHelm>();
    world.insert_resource(InputDeviceType::default());
    // The hints read their LABELS off this table and their EXISTENCE off the
    // rig below, so a fixture missing either draws nothing. The camera rig's
    // actions are in it for the AIM label (`combat_stance`).
    world.insert_resource(InputBindings::from_actions(
        flight_bindings().into_iter().chain(camera_bindings()),
    ));
    world.spawn((
        Action::<AutopilotStopInput>::new(),
        related!(Bindings[Binding::from(KeyCode::KeyX), Binding::from(GamepadButton::East)]),
    ));
    world.spawn((
        Action::<AutopilotGotoInput>::new(),
        related!(Bindings[Binding::from(KeyCode::KeyG), Binding::from(GamepadButton::North)]),
    ));
    world.spawn((
        Action::<AutopilotOrbitInput>::new(),
        related!(Bindings[Binding::from(KeyCode::KeyO), Binding::from(GamepadButton::South)]),
    ));
    world.spawn((
        Action::<AutopilotOffInput>::new(),
        related!(Bindings[Binding::from(KeyCode::KeyZ), Binding::from(GamepadButton::West)]),
    ));
    world
}

/// The RCS modifier action with a `TriggerState` a test sets: `Fired` is the
/// modifier held.
pub(super) fn spawn_rcs_modifier(world: &mut World) -> Entity {
    world
        .spawn((Action::<RcsModifierInput>::new(), TriggerState::None))
        .id()
}

/// A flyable player ship: live controller (with PD, all verbs granted) +
/// live thruster. Mirrors the production `controller_section` bundle, which
/// carries NO [`WithheldVerbs`] by default (an absent component grants every
/// verb); tests that withhold a verb insert a `WithheldVerbs` on the
/// returned controller.
pub(super) fn spawn_flyable_ship(world: &mut World) -> (Entity, Entity) {
    let ship = world.spawn((PlayerSpaceshipMarker, targeting_state())).id();
    let controller = world
        .spawn((
            ChildOf(ship),
            ControllerSectionMarker,
            PDController {
                frequency: 4.0,
                damping_ratio: 4.0,
                max_angular_acceleration: 40.0,
                sustained_angular_speed: f32::INFINITY,
            },
        ))
        .id();
    world.spawn((ChildOf(ship), ThrusterSectionMarker));
    (ship, controller)
}
