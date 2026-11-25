//! Physics-level integration tests for the flight layer.
//!
//! A real avian world with the real PD controller, controller-section glue,
//! and thruster impulse system, so these cover the whole diegetic pipeline:
//! autopilot -> rotation command -> PD torque -> hull swings -> aligned ->
//! spooled burn -> impulse -> velocity. No external forces anywhere.
//!
//! Engine units throughout this test tree: every rig reads and writes avian
//! `Position` and `LinearVelocity` directly, so a distance is a world unit
//! (10 m), a speed a world unit per second and an acceleration a world unit
//! per second squared.

mod arrival;
mod control;
mod detour;
mod dock;
mod goto;
mod manual;
mod match_target;
mod match_velocity;
mod mine;
mod neutralized_brake;
mod orbit;
mod piloted_rcs;
mod prediction;
mod rcs;
mod scripted;
mod stacking;
mod station_keeping;
mod stop;
mod support;
mod telemetry;

use bevy::prelude::*;
use nova_gameplay::prelude::*;

use super::insert_flight_control;
use crate::prelude::*;

#[test]
fn player_marker_receives_flight_intent() {
    let mut app = App::new();
    app.add_observer(insert_flight_control);

    let ship = app
        .world_mut()
        .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
        .id();
    app.update();

    assert!(app.world().get::<FlightIntent>(ship).is_some());
    assert!(
        app.world().get::<Autopilot>(ship).is_none(),
        "no maneuver engaged at spawn"
    );
}
