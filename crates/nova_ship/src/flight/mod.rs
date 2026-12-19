//! Nova's flight layer: manual Newtonian piloting plus a diegetic autopilot
//! that flies the ship through its real actuators.
//!
//! There are no invisible forces anywhere in this module: the autopilot swings
//! the nose by writing the same [`ControllerSectionRotationInput`] the player's
//! mouse command uses (the controller section's PD torque does the turning),
//! and it burns by writing the live thrusters' [`ThrusterSectionInput`] - so
//! the plume, the engine hum, and the actual impulse are the maneuver.
//!
//! - **Manual** (default): the mouse points the hull, W/Space/right-trigger is
//!   an analog main-drive burn, momentum persists. Pure Newtonian.
//! - **Autopilot** (engaged per action, [`Autopilot`] component present):
//!   - `X` - **STOP**: face retrograde, burn until the ship is at rest.
//!   - `G` - **GOTO** the current aim-assist lock: burn toward the target,
//!     flip at the arrival curve (`v_allowed = sqrt(2 * a * margin * d)`),
//!     decelerate, and come to rest at a standoff outside blast radius.
//!
//!   Both are one rule: compute the desired velocity for the goal, face the
//!   velocity *error*, and burn when aligned - the flip emerges naturally the
//!   moment the error points backward. While engaged, the ship stops
//!   listening to the mouse (the manual rotation copy is gated off), which
//!   makes the mouse camera-only free-look for free; any flight input
//!   disengages, and disengaging re-seeds the mouse rig from the ship's
//!   current facing so nothing lurches (see `camera/`).
//!
//! Capability comes from the live sections: the main drive is the summed
//! magnitude of forward-aligned live thrusters, and the flight computer *is*
//! the controller section - no live controller, no autopilot (it disengages),
//! exactly as rotation authority already dies with it. Thruster inputs are
//! spooled (exponential ramp) so engines light up and cut instead of
//! snapping. Tunables live on the reflected [`FlightSettings`]; the math is
//! pure helpers, unit-tested, shared-shaped so the AI brain (input/ai/,
//! today a cruder version of the same idea) can adopt it later.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_gameplay::prelude::*;

use crate::prelude::*;

mod authority;
mod autopilot;
mod capability;
mod dock_corridor;
mod dock_forecast;
mod frozen_order;
mod guidance;
mod manual;
mod mine;
mod navigation;
mod neutralized_brake;
mod obstacles;
mod order;
mod prediction;
mod rcs_puff;
mod spin_settle;
mod state;
mod station_keeping;
mod thrusters;
mod well_target;

#[cfg(test)]
mod tests;

// Only the input layer's turn-rate tests derive the rate independently.
#[cfg(test)]
pub(crate) use self::guidance::hull_turn_rate;
pub use self::{
    authority::prelude::FlightAuthority,
    dock_corridor::DockCorridors,
    dock_forecast::{DockForecast, DockForecastPlugin, DockForecasts, ForecastPath},
    frozen_order::FrozenHelmOrder,
    guidance::orbit_radius_band,
    mine::{ShipMining, ShipMiningPhaseType},
    navigation::prelude::{plan_leg, DetourPolicy, LegPlan},
    order::{
        cancel_ship_order, interrupt_ship_order, resume_ship_order, retire_ship_order_execution,
        AIOrderInterrupted, ScriptedAlign, ScriptedAlignSettled, ShipHelmOrder, ShipOrderDirective,
        ShipOrderEngaged, ShipOrderHelmAuthority, ShipOrderOutcome, ShipOrderReport,
        ShipOrderReported, ShipOrderReports, SuspendedArrivalStandoff,
    },
    prediction::{
        decimate_path, restore_flight_prediction, save_flight_prediction, FlightPrediction,
        FlightPredictionEndType, SavedFlightPrediction,
    },
    rcs_puff::prelude::{RcsPuffMarker, RcsPuffPlugin},
    state::{
        resolved_arrival_standoff, resolved_avoid_margin, Autopilot, AutopilotAction,
        AutopilotPhase, BodyRadius, DockPlan, FlightArrivalStandoff, FlightAvoidMargin,
        FlightCruiseCap, FlightIntent, FlightSettings, MainDriveCommanded, ManeuverTelemetry,
        MatchRefusal, MatchRefusalType, NeutralizedBrakeType, OrbitPlan, PlayerAutopilotCompleted,
        RcsActive, RcsBudget, RcsIntent, StationPost,
    },
    well_target::WellTargetType,
};
use self::{
    authority::publish_flight_authority,
    autopilot::{autopilot_system, on_autopilot_removed_cool_engines},
    frozen_order::resolve_thawed_orbit_legs,
    manual::{decay_player_rcs_intent, manual_burn_system, rcs_burn_system},
    mine::drive_mine_orders,
    neutralized_brake::{neutralized_brake_system, on_neutralized_engage_brake},
    order::{drive_scripted_align, drive_ship_orders},
    prediction::predict_flight_path,
    spin_settle::settle_dead_hull_spin,
    state::remove_maneuver_telemetry,
    station_keeping::station_keeping_system,
};
pub(crate) use self::{
    capability::{
        ship_capabilities, ship_has_attitude_authority, LiveFlightComputers, ShipCapabilityQuery,
    },
    guidance::{arrival_speed_limit, flip_lead, ship_turn_rate, slew_rotation},
    manual::accumulate_rcs_axis,
    navigation::plan_leg_iter,
    obstacles::{LegExclusion, LegField, LegObstacles},
    thrusters::spool,
    well_target::{LiveWells, WellTargetFault},
};

/// The flight intent, settings, authority and the RCS budget, the autopilot
/// and orbit plan, RCS state, the neutralized brake, leg navigation, the DOCK
/// corridor reads, maneuver telemetry, and
/// `NovaFlightPlugin` with `NovaFlightSystems`.
pub mod prelude {
    pub use super::{
        cancel_ship_order, capability::prelude::*, decimate_path, interrupt_ship_order,
        orbit_radius_band, plan_leg, resolved_arrival_standoff, resolved_avoid_margin,
        restore_flight_prediction, resume_ship_order, retire_ship_order_execution,
        save_flight_prediction, station_keeping::approach_holds_station, AIOrderInterrupted,
        Autopilot, AutopilotAction, AutopilotPhase, BodyRadius, DetourPolicy, DockCorridors,
        DockForecast, DockForecastPlugin, DockForecasts, DockPlan, FlightArrivalStandoff,
        FlightAuthority, FlightAvoidMargin, FlightCruiseCap, FlightIntent, FlightPrediction,
        FlightPredictionEndType, FlightSettings, ForecastPath, FrozenHelmOrder, LegPlan,
        MainDriveCommanded, ManeuverTelemetry, MatchRefusal, MatchRefusalType,
        NeutralizedBrakeType, NovaFlightPlugin, NovaFlightSystems, OrbitPlan,
        PlayerAutopilotCompleted, RcsActive, RcsBudget, RcsIntent, RcsPuffMarker, RcsPuffPlugin,
        SavedFlightPrediction, ScriptedAlign, ScriptedAlignSettled, ShipHelmOrder, ShipMining,
        ShipMiningPhaseType, ShipOrderDirective, ShipOrderEngaged, ShipOrderHelmAuthority,
        ShipOrderOutcome, ShipOrderReport, ShipOrderReported, ShipOrderReports, StationPost,
        SuspendedArrivalStandoff, WellTargetType,
    };
}

/// System set for the flight layer; ordered before the section systems in
/// `FixedUpdate` so the thruster impulse system consumes the inputs written
/// this tick.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct NovaFlightSystems;

/// Plugin wiring the flight layer.
#[derive(Default)]
pub struct NovaFlightPlugin;

impl Plugin for NovaFlightPlugin {
    fn build(&self, app: &mut App) {
        trace!("NovaFlightPlugin: build");

        // The ORBIT verb reads the gravity tunables; init here too so the
        // flight layer stands alone (the AI physics tests build it without
        // NovaGravityPlugin). init_resource is idempotent, so the gravity
        // plugin owning the same resource is fine.
        app.init_resource::<GravitySettings>();
        // Written by the MATCH chord and by `autopilot_system`; the player
        // input plugin registers it too, and the second call is a no-op.
        app.add_message::<MatchRefusal>();

        app.init_resource::<FlightSettings>()
            // Register the whole reflected tree, not just the resource root.
            .register_type::<FlightSettings>()
            .register_type::<FlightIntent>()
            .register_type::<MainDriveCommanded>()
            .register_type::<Autopilot>()
            .register_type::<AutopilotAction>()
            .register_type::<AutopilotPhase>()
            .register_type::<OrbitPlan>()
            .register_type::<ManeuverTelemetry>()
            .register_type::<FlightPrediction>()
            .register_type::<FlightPredictionEndType>()
            .register_type::<PlayerAutopilotCompleted>()
            .register_type::<BodyRadius>()
            .register_type::<FlightAuthority>()
            .register_type::<FlightArrivalStandoff>()
            .register_type::<FlightAvoidMargin>()
            .register_type::<FlightCruiseCap>()
            .register_type::<RcsIntent>()
            .register_type::<RcsBudget>()
            .register_type::<RcsActive>()
            .register_type::<NeutralizedBrakeType>()
            .register_type::<StationPost>()
            .register_type::<ShipHelmOrder>()
            .register_type::<ShipOrderDirective>()
            .register_type::<ShipOrderHelmAuthority>()
            .register_type::<ShipOrderReported>()
            .register_type::<ShipOrderEngaged>()
            .register_type::<ShipOrderReports>()
            .register_type::<AIOrderInterrupted>()
            .register_type::<ScriptedAlign>()
            .register_type::<ScriptedAlignSettled>()
            .register_type::<SuspendedArrivalStandoff>();

        // Every root carries an RCS magazine, so a docked driver always has one
        // to pay from and the HUD reads it without a fallback. The marker lives
        // in nova_gameplay, which cannot name this crate's types.
        app.register_required_components::<SpaceshipRootMarker, RcsBudget>();

        // A save rig may add the store before this plugin.
        if !app.is_plugin_added::<DockForecastPlugin>() {
            app.add_plugins(DockForecastPlugin);
        }
        app.add_observer(insert_flight_control);
        app.add_observer(on_autopilot_removed_cool_engines);
        app.add_observer(remove_maneuver_telemetry);
        app.add_observer(on_neutralized_engage_brake);

        // The autopilot is a rotation-authority writer, so it must land before
        // the controller section copies the held command into the PD input.
        // Declared here, from the writer's side: `sections` sits under `flight`
        // and cannot name `NovaFlightSystems` without a back-edge.
        app.configure_sets(
            FixedUpdate,
            NovaFlightSystems
                // ...and a rotation-authority READER of the controller stack:
                // the turn-rate budget it plans with is the sum of the shares
                // the stack pass writes, so it must not run on last tick's
                // split after a controller dies.
                .after(ControllerSectionSystems::SyncStack)
                .before(ControllerSectionSystems::SyncRotationInput)
                .before(SpaceshipSectionSystems),
        );
        app.add_systems(
            FixedUpdate,
            (
                // What every decider downstream reads off this hull. First in
                // the chain because it is the tick's reading of the hull, not
                // a maneuver: the order layer, the autopilot and the AI - one
                // schedule later - all decide against the sections that are
                // live NOW.
                publish_flight_authority,
                // Before the order layer judges a thawed Orbit order, so
                // its leg is flown again rather than read as lost.
                resolve_thawed_orbit_legs,
                // Before the autopilot, so a maneuver this tick's order
                // engages burns this tick rather than next: an order layer
                // that lagged the physics by a frame would put every beat
                // sequenced off it a frame behind too.
                drive_ship_orders,
                // After the order layer engages the GOTO leg and before the
                // autopilot, so the hold's MATCH flies the tick it is written.
                drive_mine_orders,
                autopilot_system,
                // A rotation-authority writer like the autopilot, and after
                // it: the two never coexist (one mutually exclusive helm
                // family), and ordering them says which would win if they
                // ever did.
                drive_scripted_align,
                // The one writer of a station's RCS command, before the burn
                // spends it; after the autopilot so an order's maneuver on a
                // station is seen as held.
                station_keeping_system,
                // The one writer of a neutralized non-player hull's RCS
                // command, before the burn spends it.
                neutralized_brake_system,
                // The one writer of the spin of a hull no live computer
                // turns. In `FixedUpdate`, so avian's step in
                // `FixedPostUpdate` integrates the settled spin this tick.
                settle_dead_hull_spin,
                manual_burn_system,
                // After the player's command and before the burn, so a
                // controlled station holds still under a final approach.
                station_keeping::hold_controlled_station_for_approach,
                rcs_burn_system,
                decay_player_rcs_intent,
            )
                .chain()
                .in_set(NovaFlightSystems),
        );
        // After avian's writeback, so a prediction seeds from the state the
        // next tick's autopilot starts from.
        app.add_systems(
            FixedPostUpdate,
            predict_flight_path.after(PhysicsSystems::Writeback),
        );
        // A paused clock runs no fixed tick, so a leg ordered on the paused
        // map is predicted here instead: after Update applied the order, from
        // the frozen state the first unpaused tick starts from. A Load's hold
        // is no pause: the saved world did not stop there, and its restored
        // path stays as saved until the first tick.
        app.add_systems(
            PostUpdate,
            predict_flight_path.run_if(
                |time: Res<Time<Virtual>>, freeze: Option<Res<ClockFreeze>>| {
                    time.is_paused() && !ClockFreeze::is_resuming(freeze.as_deref())
                },
            ),
        );
    }
}

/// Give the player's ship its manual flight input. Only intent-carrying ships
/// are driven by this layer; AI ships keep writing the raw seams directly.
pub(super) fn insert_flight_control(add: On<Add<PlayerSpaceshipMarker>>, mut commands: Commands) {
    let entity = add.entity;
    trace!("insert_flight_control: entity {:?}", entity);

    commands.entity(entity).insert((
        FlightIntent::default(),
        RcsIntent::default(),
        MainDriveCommanded::default(),
    ));
}
