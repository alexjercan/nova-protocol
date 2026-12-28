//! Flight state: the components an engaged maneuver rides on, the
//! telemetry it publishes, and the reflected tunables every flight system
//! reads.
//!
//! Engine units throughout: every distance, speed and acceleration here is
//! compared against an avian `Position` or `LinearVelocity` each tick, so it
//! is world units (10 m), world units per second, or world units per second
//! squared. Where a tunable is sized against an AUTHORED field the doc quotes
//! that field in meters, because meters is what a creator reads in the file.

use bevy::prelude::*;
use nova_events::prelude::{Meters, MetersPerSecond, MetersPerSecondSquared};

use super::prediction::{FlightPrediction, FlightPredictionRun};

/// The geometric radius of a SOLID scenario body, world units: the surface the
/// GOTO arrival measures from, the orbit band's clearance floor clears (the
/// "stops too close" playtest), and the AI's patrol legs steer around. Derived
/// from the actual generated collider where one exists (asteroids: the
/// noise-displaced mesh's outermost vertex, which can reach well past the
/// nominal designation radius) rather than authored by hand. Well bodies are
/// also covered by
/// [`GravityWell::body_radius`](nova_gameplay::gravity::GravityWell) (the
/// nominal physics radius); the arrival and the band take the larger of the two
/// when both exist.
///
/// A ship's own extent is [`HullRadius`](crate::prelude::HullRadius) instead -
/// it is derived from live sections and shrinks as they die - and a leg routes
/// round a ship or a station by its
/// [`HullEnvelopeRadius`](crate::prelude::HullEnvelopeRadius). The arrival resolve takes the largest
/// size the target publishes, whichever component carries it, so it never grows
/// a per-target-kind branch.
#[derive(Component, Clone, Copy, Debug, Deref, DerefMut, Reflect)]
#[reflect(Component)]
pub struct BodyRadius(pub f32);

/// The pilot's manual input, on the ship root. Written by the player input
/// layer; consumed by `manual_burn_system` when no autopilot is engaged.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
pub struct FlightIntent {
    /// Analog main-drive burn, `0..1` (W / Space / right trigger).
    pub burn: f32,
}

/// Whether the pilot or the autopilot commanded forward main-drive thrust this
/// fixed tick, on the player ship root.
///
/// A command, not a plume: manual flight sets it when the allocator gives a
/// forward-aligned engine throttle or a bound forward thruster is held, the
/// autopilot when its allocation throttles a forward-aligned engine in the
/// burn's firing set. A retro brake, a lateral trim and a forward engine
/// recruited only for counter-torque never set it; nor do spool-down, gravity
/// and RCS. Both writers clear it first on every tick they own the ship, so a
/// tick that skips the burn never keeps the previous command. The chase camera
/// debounces it into the burn push.
#[derive(Component, Clone, Copy, Debug, Default, Deref, Reflect)]
#[reflect(Component)]
pub struct MainDriveCommanded(pub bool);

/// Per-ship override (world units) of [`FlightSettings::arrival_standoff`]
/// for translation legs, on the ship root: the navigation MARGIN this ship's
/// computer leaves between its own hull and whatever it parks at. A scenario
/// authors it in meters and the loader crosses the seam, for ships that must
/// visibly REACH their marks (a nav drill parking on its beacons) instead of
/// stopping the default 500 m short. `Some(0)` is legal and means the hull's
/// outer face on the mark.
///
/// One dial, read once through [`resolved_arrival_standoff`]: the GOTO/GotoPos
/// arrival, the ORBIT park a GOTO hands off to, and the AI patrol's advance
/// gate all resolve it the same way, so a ship authored to park close is never
/// burned back out to a ring nobody asked for. Ships without the component keep
/// the global default.
#[derive(Component, Clone, Copy, Debug, Deref, DerefMut, Reflect)]
#[reflect(Component)]
pub struct FlightArrivalStandoff(pub f32);

/// Per-ship override (world units) of [`FlightSettings::avoid_margin`], on
/// the ship root: the daylight this ship's computer keeps between its own
/// skin and a sized body's while a GOTO or GotoPos leg rounds it. A scenario
/// authors it in meters (`AIControllerConfig::avoid_margin`) and the loader
/// crosses the seam. Small = the hull threads a belt it knows; `Some(0)` is
/// legal and passes on the hull's own skin, which the planner still keeps off
/// the rock. Ships without the component keep the global default.
#[derive(Component, Clone, Copy, Debug, Deref, DerefMut, Reflect)]
#[reflect(Component)]
pub struct FlightAvoidMargin(pub f32);

/// The fastest a GOTO or GotoPos leg flies this hull, engine units per
/// second, on the ship root. The arrival rule still brakes below it; a hull
/// without the component flies the arrival limit alone. A convoy hauler wears
/// one so its escort can hold formation. Inserting a cap that is not finite
/// and positive panics: such a cap would park the hull or let the leg plan on
/// NaN, and no caller has a valid reason to author one.
///
/// The cap bounds the commanded velocity only. The published
/// [`ManeuverTelemetry`] eta and flip point still assume the uncapped arrival
/// limit, so a player hull that wears a cap would read a short eta on its
/// HUD; no player hull wears one today, and the AI hauler shows no telemetry.
#[derive(Component, Clone, Copy, Debug, Deref, DerefMut, Reflect)]
#[reflect(Component)]
#[component(on_insert = require_positive_cruise_cap)]
pub struct FlightCruiseCap(pub f32);

/// Refuse a cruise cap that is zero, negative, infinite or NaN.
///
/// # Panics
///
/// When the inserted [`FlightCruiseCap`] is not finite and greater than zero.
fn require_positive_cruise_cap(
    world: bevy::ecs::world::DeferredWorld,
    context: bevy::ecs::lifecycle::HookContext,
) {
    let cap = world
        .get::<FlightCruiseCap>(context.entity)
        .map(|cap| cap.0)
        .expect("the hook runs on the entity the cap was inserted on");
    assert!(
        cap.is_finite() && cap > 0.0,
        "ship {:?} was given a FlightCruiseCap of {cap}: a cruise cap is a finite speed above zero",
        context.entity
    );
}

/// The navigation margin `ship` flies, world units: its own
/// [`FlightArrivalStandoff`] when it carries one, the global
/// [`FlightSettings::arrival_standoff`] otherwise.
///
/// The ONE place the precedence lives. Every site that needs the margin - the
/// arrival, the ORBIT park, the patrol advance gate - calls this instead of
/// reading the setting directly, which is what keeps the three from disagreeing
/// about the same ship's stated intent.
pub fn resolved_arrival_standoff(
    per_ship: Option<&FlightArrivalStandoff>,
    settings: &FlightSettings,
) -> f32 {
    per_ship.map_or(settings.arrival_standoff, |standoff| **standoff)
}

/// The detour margin `ship` flies, world units: its own [`FlightAvoidMargin`]
/// when it carries one, the global [`FlightSettings::avoid_margin`] otherwise.
/// The one place that precedence lives; the live step and the prediction seed
/// both call it.
pub fn resolved_avoid_margin(
    per_ship: Option<&FlightAvoidMargin>,
    settings: &FlightSettings,
) -> f32 {
    per_ship.map_or(settings.avoid_margin, |margin| **margin)
}

/// The pilot's (or autopilot's) RCS fine-adjustment command, on the ship root:
/// a desired translation direction in the ship's LOCAL frame, each component
/// roughly `-1..1` (the magnitude is how hard the nudge). Written by the player
/// input layer while RCS is held or by the autopilot; consumed by
/// `rcs_burn_system`. Zero (or absent) = no RCS. This is the shared primitive
/// both drivers write, so RCS never grew its own force path.
#[derive(Component, Clone, Copy, Debug, Default, Deref, DerefMut, Reflect)]
#[reflect(Component)]
pub struct RcsIntent(pub Vec3);

/// Present on the player ship while the pilot is HOLDING the RCS fine-adjust
/// modifier (SHIFT), inserted/removed by the input layer. It is the modal gate
/// the rest of the flight/camera/input stack reads, exactly as [`Autopilot`]
/// presence gates manual rotation: while it is present the mouse is repurposed
/// from aiming to translation (`RcsIntent` accumulation), and both the helm and
/// the camera rig stop consuming the mouse so the heading and view hold steady.
/// Not written by the autopilot - the autopilot drives `RcsIntent` directly, no
/// modal state.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct RcsActive;

/// The RCS delta-v magazine on a ship root: how much fine-adjust the hull has
/// left before its cold-gas quads run dry, and how long it has been idle.
/// Required on every root, so a docked pair's driver pays from its own
/// magazine and a partner pays nothing.
///
/// Drains by the delta-v `rcs_burn_system` actually delivers and refills only
/// after [`FlightSettings::rcs_recovery_delay`] without a nonzero command, so
/// a command held on an empty magazine keeps it empty. Engine units: `spent`
/// is world units per second.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component)]
pub struct RcsBudget {
    /// The magazine's full delta-v, u/s, owned here rather than read live
    /// from a global setting: `nova_scenario` sets it from
    /// [`RcsBudget::capacity_for_sections`] when a design assembles, rehulls,
    /// or gains/loses a section by refit, and leaves it alone on combat
    /// damage - the authored section count a hull was BUILT with stays
    /// fixed while sections die, so a crippled hull keeps the magazine it
    /// shipped with rather than shrinking it out from under a pilot who is
    /// already losing authority. Stations spawn from a design, so a large
    /// station takes the larger magazine its section count gives. A root
    /// with no authored design (a hand-built test hull) keeps
    /// [`RcsBudget::default`]'s base.
    pub capacity: f32,
    /// Delta-v spent, u/s: `0` is full, `capacity` is empty.
    pub spent: f32,
    /// Seconds since the root last held a nonzero RCS command.
    pub idle: f32,
    /// The fraction of a full-deflection push delivered on the last fixed
    /// tick, `0..1`. Zero on a tick that pushed nothing - idle, refused, or
    /// starved - so the hiss follows the thrust, not the command.
    pub applied: f32,
}

impl Default for RcsBudget {
    fn default() -> Self {
        Self {
            capacity: Self::capacity_for_sections(0),
            spent: 0.0,
            idle: 0.0,
            applied: 0.0,
        }
    }
}

impl RcsBudget {
    /// Design sections above which the magazine grows past the shared base:
    /// every shipped start hull (27-65 sections) sits at or under this, so
    /// it keeps the base capacity untouched.
    const BASE_SECTIONS: u32 = 65;
    /// Magazine growth per design section past [`Self::BASE_SECTIONS`], m/s.
    const CAPACITY_PER_SECTION: f32 = 5.0;

    /// The magazine capacity, u/s, for a hull with `sections` authored
    /// design sections: the shared 300 m/s base up to
    /// [`Self::BASE_SECTIONS`], plus [`Self::CAPACITY_PER_SECTION`] m/s per
    /// section past it - a capital's bigger magazine without moving any
    /// shipped start hull off the shared base.
    pub fn capacity_for_sections(sections: usize) -> f32 {
        let excess = (sections as u32).saturating_sub(Self::BASE_SECTIONS);
        MetersPerSecond(300.0 + Self::CAPACITY_PER_SECTION * excess as f32).to_engine()
    }

    /// Delta-v left in the magazine, u/s.
    pub fn remaining(&self) -> f32 {
        (self.capacity - self.spent).max(0.0)
    }

    /// The magazine's fill, `0..1`.
    pub fn fraction(&self) -> f32 {
        if self.capacity <= 0.0 {
            return 0.0;
        }
        self.remaining() / self.capacity
    }

    /// Whether the magazine has no delta-v left.
    pub fn is_empty(&self) -> bool {
        self.remaining() <= 0.0
    }

    /// Draw up to `wanted` u/s from the magazine and return what it gave.
    pub fn spend(&mut self, wanted: f32) -> f32 {
        let delivered = wanted.clamp(0.0, self.remaining());
        self.spent += delivered;
        delivered
    }

    /// Advance `dt` uncommanded seconds: count the idle time, and refill at
    /// [`FlightSettings::rcs_recovery_rate`] for only the part of `dt` past
    /// [`FlightSettings::rcs_recovery_delay`]. Exact for any `dt`, so a thaw
    /// can pay the play time a hull stood frozen in one call.
    pub fn recover(&mut self, dt: f32, settings: &FlightSettings) {
        let refilling = (self.idle + dt) - self.idle.max(settings.rcs_recovery_delay);
        self.idle += dt;
        if refilling > 0.0 {
            self.spent = (self.spent - settings.rcs_recovery_rate * refilling).max(0.0);
        }
    }
}

/// Where a neutralized non-player ship's own RCS brake toward world rest
/// stands, on its root. Inserted as [`Self::Braking`] when
/// [`NeutralizedMarker`](nova_gameplay::prelude::NeutralizedMarker) lands on a root that is neither the player's nor a
/// station; `neutralized_brake_system` writes the hull's [`RcsIntent`] while
/// it brakes. Every other state is terminal: the hull coasts, and a magazine
/// that refills later never restarts the brake. The terminal states other
/// than [`Self::Rested`] name why the hull could not finish.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[reflect(Component)]
pub enum NeutralizedBrakeType {
    /// Spending its own RCS toward world rest.
    Braking,
    /// Reached world rest.
    Rested,
    /// Lost its last live flight computer.
    NoFlightComputer,
    /// Its `rcs_enabled` capability is off.
    RcsDisabled,
    /// Its RCS magazine ran dry before rest.
    RcsEmpty,
    /// Docked: the dock holds the hull, not its own RCS.
    Docked,
    /// The local well pulls harder than its RCS can hold.
    Gravity,
}

/// The post a station holds with its RCS, on the station root. Engine units.
/// The point on the post is the station's centre of mass, not its root.
///
/// Derived once at spawn from the authored position and velocity
/// (`nova_scenario`'s `assign_station_post`), frozen with the station and
/// thawed back, never re-derived from a displaced pose: the record is what
/// a ram moves the hull away from. `station_keeping_system` reads it on a
/// living station only; a dead station keeps a post nothing reads, so a
/// tow is never fought.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub enum StationPost {
    /// A circular orbit of the well centred on `centre`. The centre, not the
    /// well entity: planets are on rails and regenerate with a new entity
    /// every materialization, so the keeper matches the well by position.
    Orbit {
        /// The well's centre, world units.
        centre: Vec3,
        /// The ring radius, world units.
        radius: f32,
        /// The orbit plane's unit normal; travel is `normal x radial`.
        normal: Vec3,
    },
    /// At rest at `position`, outside every well.
    Fixed {
        /// Where the station stands, world units.
        position: Vec3,
    },
}

/// An engaged autopilot maneuver, on the ship root. Present = engaged; the
/// input layer inserts it (X = STOP, G = GOTO the lock) and removes it on any
/// flight input, so manual authority is simply "this component is absent".
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct Autopilot {
    /// What the computer is trying to do.
    pub action: AutopilotAction,
    /// Where the maneuver currently is (for the HUD); updated every tick by
    /// `autopilot_system`.
    pub phase: AutopilotPhase,
    /// The arrival leg of this order has started braking, so its FLIP is
    /// behind the ship. Set on the first tick a GOTO or GotoPos leg
    /// publishes `ManeuverTelemetry::braking` and never cleared: a later
    /// replan that puts a flip ahead again does not bring the marker back.
    /// A new engage, even to the same target, starts false.
    pub flip_marker_consumed: bool,
    /// The detour corner a GOTO or GotoPos leg is flying around a sized body,
    /// world units; `None` while the direct leg is clear. Held tick to tick
    /// so the goal stands still (a corner replanned from the live position
    /// would move every tick and reset the maneuver), replaced when its own
    /// leg is blocked, dropped when it is reached or the direct leg clears.
    /// A DOCK approach's leg A also holds it, and moves it with the station
    /// each tick so it stands still in the station's frame. The player's
    /// saved controls and a fleet order's saved leg keep it, so a loaded leg
    /// flies the same corner.
    pub detour: Option<Vec3>,
}

impl Autopilot {
    /// A freshly engaged maneuver, starting in the align phase.
    pub fn engage(action: AutopilotAction) -> Self {
        Self {
            action,
            phase: AutopilotPhase::Align,
            flip_marker_consumed: false,
            detour: None,
        }
    }
}

/// A player autopilot maneuver reached its physical completion condition.
///
/// The scenario layer turns this physics edge into authored GOTO and STOP
/// events. Cancellation, target loss, and capability loss do not report
/// completion.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component)]
pub struct PlayerAutopilotCompleted {
    /// The completed maneuver, including GOTO's target entity.
    pub action: AutopilotAction,
}

/// The player's MATCH chord was refused, or its engaged
/// [`AutopilotAction::MatchTarget`] ended without a match. The HUD posts it
/// as a notice; nothing else flies instead.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchRefusal(pub MatchRefusalType);

/// Why a MATCH was refused or ended short of the match.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchRefusalType {
    /// The chord was pressed on a travel lock with no velocity to match.
    NoTarget,
    /// The hull's `rcs_enabled` capability is off.
    RcsDisabled,
    /// The RCS magazine is empty.
    RcsEmpty,
    /// The engaged target is gone.
    TargetLost,
    /// The hull has no live flight computer to fly the match.
    NoFlightComputer,
}

/// The autopilot's goal.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub enum AutopilotAction {
    /// Kill all velocity: flip retrograde and burn to rest. A station the
    /// player controls has no drive: it brakes toward world rest on its finite
    /// RCS, and only inside the RCS gravity authority.
    Stop,
    /// Fly to `target` and come to rest one resolved margin off its surface -
    /// centre distance is the target's radius plus this hull's plus the margin.
    /// Replans toward the target's current position every tick, so a drifting
    /// target is tracked, and routes around any sized body, ship or station on
    /// the leg (see [`Autopilot::detour`]); the target, the hulls docked to
    /// it, the hull's own escorts and its leader are never obstacles.
    Goto {
        /// The destination entity (the aim-assist lock at engage time).
        target: Entity,
    },
    /// Fly to a fixed world position and come to rest one resolved margin off
    /// this hull's own face - the same arrival rule as `Goto`, minus a target
    /// radius, because a mark has no size, and the same routing around sized
    /// bodies. The AI patrol loop and helm orders fly their waypoints with
    /// this, and a chart GOTO on the Map flies the mark of a target the
    /// window does not hold.
    GotoPos {
        /// The destination, world coordinates.
        position: Vec3,
    },
    /// Circularize and station-keep inside `well`'s gravity well.
    /// The first engaged tick is the Plan phase: `autopilot_system` picks
    /// the target ring (current radius clamped into the stable band) and
    /// the orbit plane (from r x v, ship-up fallback) and stores them here;
    /// the plan then stays sticky - a per-tick replan would chase its own
    /// drift. Never self-completes: the computer holds the orbit with
    /// micro-burns until breakout, Z, or a capability loss.
    Orbit {
        /// The well being orbited (the ship's dominant well at engage time).
        well: Entity,
        /// The sticky insertion plan; `None` until the first engaged tick.
        plan: Option<OrbitPlan>,
    },
    /// Hold a world-space velocity, optionally pointing the nose somewhere
    /// while doing it. The continuous primitive every tactical controller
    /// steers with: it says WHAT MOTION, and the flight layer decides which
    /// engines deliver it and what the hull has to do to help.
    ///
    /// Never self-completes. It is a state, not an errand - it holds until
    /// something writes a different action or removes the [`Autopilot`], which
    /// is what lets a controller rewrite the velocity every tick without ever
    /// restarting a maneuver.
    ///
    /// The facing is a REQUEST, not a constraint. A velocity error the RCS can
    /// trim leaves the hull pointed where it was asked to point; a larger one
    /// turns a drive cluster onto the error, because the ship cannot get the
    /// motion without it, and the nose comes back when it is done. A caller
    /// that wants the nose held through everything should ask for a velocity
    /// its RCS can reach.
    MatchVelocity {
        /// The world-space velocity to hold, world units per second.
        velocity: Vec3,
        /// Where the nose should point while the velocity is held; `None`
        /// leaves the attitude to whatever the burn needs.
        facing: Option<Dir3>,
        /// Whether the RCS may reach the velocity. `false` leaves every
        /// push to the drive, which turns the hull onto the error and burns:
        /// an escort that took up its leader's start on a torque-free 5 g
        /// RCS push slid along with no plume and no turn, as if the leader
        /// dragged it.
        rcs: bool,
    },
    /// Bring this hull's velocity onto `target`'s root velocity on the RCS
    /// alone: the player's Shift + STOP chord, captured from the travel lock
    /// at the press.
    ///
    /// Each tick commands the whole relative velocity as one RCS push, which
    /// `rcs_burn_system` clamps to one full-deflection step and pays from the
    /// hull's own [`RcsBudget`]. The main drive stays dark and the rotation
    /// command holds where the pilot left it, so the hull keeps its attitude
    /// and roll. Completes once the relative speed is at most
    /// `MATCH_RELEASE_SPEED` or the target is docked to this hull; never
    /// closes, picks a port or docks. Ends with a [`MatchRefusal`] when the
    /// target is gone, the flight computer is lost, the RCS capability is
    /// withdrawn or the magazine runs dry.
    MatchTarget {
        /// The body whose velocity is matched.
        target: Entity,
    },
    /// Fly one free docking port of this hull onto a free port of `station`
    /// and hold it in the capture envelope, moving with the station.
    ///
    /// Two legs, both flown at the station's velocity plus a capped closing
    /// term, with the hull turned so the two port axes oppose. Leg A routes
    /// around the station's envelope and every sized body to the corridor
    /// entry on the station port's axis. Leg B closes along that axis to the
    /// berth gap. Leg A flies on the drive and leg B on the RCS: the hull
    /// holds against a station's tidal pull all the way in, and leg A on the
    /// RCS emptied the magazine before the corridor. The last 2 u to the
    /// entry, and a hull that waits for a pair or the station's turn, trim on
    /// the RCS. Roll about the port axis is left free, which is why the
    /// corridor is swept as a roll-invariant envelope of the whole hull.
    ///
    /// A pair is flown only after one shape cast along its corridor hits no
    /// collider but the station's own port section and this hull. The cast
    /// runs again on every field-forecast refresh while the pair is held, so
    /// a body or hull that moves into the corridor later drops the pair. With
    /// no clear pair the approach holds the station's velocity and casts again
    /// on each refresh; it disengages with `NoSafeDockPath` once it has held
    /// that way for 300 s in all. A hull inside a forecast body's path (a
    /// planet the station orbits sweeps a ring round it) first flies out of
    /// every path under the GOTO arrival law, uncapped by the closing term,
    /// and settles only outside them. Inside the swept tube the
    /// hull only closes or backs out along the axis, at the velocity of the
    /// station's point under its centre of mass, so a port on a spinning
    /// station is led; the spin is the station's mean over the last forecast
    /// refresh, measured from its rotation, because its instantaneous
    /// angular velocity jitters about a held attitude. In a gravity well the station falls with the hull, so
    /// the RCS gravity gate reads the difference between the two pulls, not
    /// the whole pull.
    ///
    /// Never self-completes and never docks: the helm order that engaged it
    /// asks for the capture. A hull farther than about 1 km outside the
    /// station's envelope has no pair, no deadline and no part in the
    /// station's turn: it flies toward the station on the drive, round every
    /// body and hull, and joins the queue when it arrives. While every pair
    /// is held, or while another hull's approach to the same station has the
    /// turn (one flies at a time: an armed approach, else one not holding for
    /// a clear corridor, else the longest engaged), it holds the station's
    /// velocity and waits. Only `ShipOrderDirective::Dock` engages it.
    DockApproach {
        /// The station to dock with.
        station: Entity,
        /// The selected pair and its swept corridor. `None` until the first
        /// engaged tick picks one. Kept while both ports are free, and
        /// replaced only by a different free pair whose corridor is clear.
        plan: Option<DockPlan>,
        /// Seconds left before the selected pair's approach overruns. `None`
        /// until the step arms it for a newly selected pair; it does not run
        /// while the approach waits for a port.
        deadline: Option<f32>,
        /// Whether the deadline has had its one re-arm, on the first tick the
        /// hull flew near the station's velocity. Cleared with the deadline.
        settled: bool,
        /// Seconds this approach has been engaged near the station, walked
        /// tick by tick and not on the transit there: the station's turn goes
        /// to the longest engaged, so a later hull never takes it from one
        /// already waiting.
        engaged_s: f32,
        /// Seconds this approach has held with no clear corridor, in all;
        /// `None` until it first finds none, and again once a hull outside
        /// the station's envelope has a clear way to the queue.
        blocked_s: Option<f32>,
    },
}

/// The total seconds a DOCK approach holds for a clear corridor before it
/// refuses with `NoSafeDockPath`: a docked hull's 60 s dwell and its undock,
/// with room for a slow departure, while a body parked in the only corridor
/// still ends the order.
pub(super) const DOCK_BLOCKED_SECS: f32 = 300.0;

/// A DOCK approach's selected pair and the corridor its sweep cleared.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
pub struct DockPlan {
    /// This hull's docking section.
    pub own_port: Entity,
    /// The station's docking section.
    pub station_port: Entity,
    /// How far out on the station port's axis the corridor starts, engine
    /// units, measured from the station port's face to this hull's. The
    /// sweep cleared the hull from here to the berth gap.
    pub entry: f32,
    /// How far this hull's port may sit off the station port's axis with the
    /// hull still inside the swept corridor, engine units. Inside it the
    /// approach only closes along the axis or backs out along it.
    pub lateral: f32,
}

/// The ORBIT verb's sticky plan, computed once when the maneuver engages.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct OrbitPlan {
    /// Target ring radius, world units - the current radius clamped into
    /// the stable band (`orbit_target_radius`).
    pub radius: f32,
    /// Orbit plane unit normal; travel direction on the ring is
    /// `normal x radial`.
    pub normal: Vec3,
}

/// Live numbers for an engaged translation leg (GOTO/GotoPos toward a goal,
/// STOP toward its predicted rest point), published on the ship by
/// `autopilot_system` every tick and removed when the leg ends (verb switch
/// clears it in-system; disengage clears it via `remove_maneuver_telemetry`).
/// This is the physics-side seam the HUD instruments read - the arrival-rule
/// internals (brake authority, rotation lead) stay in the autopilot, the
/// readouts stay dumb.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component)]
pub struct ManeuverTelemetry {
    /// The leg's destination, world coordinates (the tracked entity's
    /// current position for GOTO).
    pub goal: Vec3,
    /// The tracked destination entity for GOTO legs (`None` for GotoPos),
    /// so the HUD's lock lines show [`Self::eta`] only on the travel lock
    /// the GOTO flies to.
    pub goal_entity: Option<Entity>,
    /// Where the leg comes to rest, world coordinates: `goal` pulled back along
    /// the closing line by the whole centre distance (the resolved target
    /// radius, plus this hull's own [`HullRadius`](crate::prelude::HullRadius),
    /// plus the resolved navigation margin). At or inside the park envelope it
    /// degenerates to the ship's own position - the computer will not fly back
    /// out. Equals `goal` for STOP (the planned rest point is the goal).
    /// FlightPrediction owns the displayed path, which ends where the leg
    /// arrives.
    pub park_point: Vec3,
    /// The GAP, world units: centre distance less the target's resolved radius
    /// ([`BodyRadius`] / `GravityWell::body_radius` /
    /// [`HullRadius`](crate::prelude::HullRadius), zero for unsized targets and
    /// GotoPos) and less this hull's own radius. Hull face to target surface,
    /// so the readout never says "50" while hovering over a mountain and a
    /// parked leg reads its authored margin whatever the two hulls measure.
    /// Clamped at zero - at or inside contact reads 0, never a negative number
    /// on the chip.
    pub distance: f32,
    /// Speed along the line to the goal, u/s (negative = opening).
    pub closing_speed: f32,
    /// Whether the leg is PAST its flip point and braking.
    ///
    /// Explicit, and not inferred from a missing [`Self::flip_point`]: that is
    /// `None` for three different reasons, and only one of them is "the brake
    /// has begun". Reading the absence as the reason turned a leg whose coast
    /// estimate was merely unavailable into a committed brake, which pointed
    /// the drive retrograde and then starved it - a state nothing could leave,
    /// because leaving it needed the thrust the commitment had just cut.
    ///
    /// Always true for STOP, whose whole verb is the brake.
    pub braking: bool,
    /// The EFFECTIVE deceleration the arrival plan brakes with, u/s^2: margin
    /// applied, then reduced by the well pull toward the goal. Zero inside the
    /// standoff, and zero outside it when the pull meets or exceeds the brake
    /// authority (the degraded no-stopping-plan state; `flip_point` and `eta`
    /// are `None` there). No HUD instrument reads this yet.
    pub brake_accel: f32,
    /// Where on the path the flip-and-burn starts, world coordinates; `None`
    /// in FOUR states, and only one of them is a brake: past the flip point
    /// (which is what [`Self::braking`] reports); a closing speed under
    /// `guidance::FLIP_ESTIMATE_FLOOR`, where the coast estimate is noise; a
    /// well pull that leaves no stopping plan; and every tick a GOTO spends
    /// inside its standoff. Read [`Self::braking`] to know whether the leg is
    /// braking - never the absence of this. Under heavy lateral drift the
    /// estimate runs optimistic: the flip math uses the along-track speed
    /// while the controller spends authority killing the lateral first.
    pub flip_point: Option<Vec3>,
    /// Coast time until the flip point, seconds.
    pub seconds_to_flip: Option<f32>,
    /// Rough time to arrival, seconds: coast to the flip plus the brake
    /// ramp. An estimate for the instruments, not a promise.
    pub eta: Option<f32>,
}

/// Disengaging ends the leg: drop its published numbers and predicted path
/// with it.
///
/// `try_remove`, not `remove`: this observer also fires while the ship is being
/// DESPAWNED (the scenario unload sweep, ship death), and the `get_entity`
/// guard only proves liveness at observer time - the queued remove lands after
/// the despawn completes in the same flush and warns "Entity despawned". The
/// fallible variant makes end-of-leg cleanup and teardown commute.
pub(super) fn remove_maneuver_telemetry(remove: On<Remove<Autopilot>>, mut commands: Commands) {
    if let Ok(mut ship) = commands.get_entity(remove.entity) {
        ship.try_remove::<(ManeuverTelemetry, FlightPrediction, FlightPredictionRun)>();
    }
}

/// Which part of the maneuver the ship is in, for the HUD readout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AutopilotPhase {
    /// Swinging the nose toward the burn direction; engines cold.
    #[default]
    Align,
    /// Aligned and burning.
    Burn,
    /// ORBIT only: on the planned ring within tolerance, station-keeping
    /// with micro-burns against integrator drift and fade-band error.
    Hold,
}

/// All flight tunables in one reflected resource, for the inspector and a
/// future settings menu. Authority (how hard the ship can burn or turn) is
/// *not* here - that comes from the ship's live sections.
#[derive(Resource, Clone, Debug, Reflect)]
#[reflect(Resource)]
pub struct FlightSettings {
    /// Spool rate toward a higher thruster input, 1/s (exponential). Engines
    /// light up at this rate.
    pub spool_up_rate: f32,
    /// Spool rate toward a lower thruster input, 1/s. Engines cut faster than
    /// they light.
    pub spool_down_rate: f32,
    /// Fraction of the ship's braking acceleration the autopilot plans with.
    /// Below 1.0 it brakes early, absorbing spool lag and PD settling instead
    /// of overshooting the goal.
    pub decel_margin: f32,
    /// The default navigation MARGIN a translation leg comes to rest with,
    /// world units: the gap between the mover's hull and the target's surface,
    /// not a centre distance. Kept outside the torpedo's authored 300 m blast
    /// radius on purpose. Overridable per ship with [`FlightArrivalStandoff`];
    /// resolve it through [`resolved_arrival_standoff`], never by reading this
    /// field at an arrival site.
    pub arrival_standoff: f32,
    /// The default daylight a GOTO or GotoPos leg keeps between this hull's
    /// SKIN and a sized body's [`BodyRadius`] or another hull's
    /// [`HullEnvelopeRadius`](crate::prelude::HullEnvelopeRadius) on its way,
    /// world units: a leg counts as blocked inside
    /// `obstacle radius + hull radius + this`, and the
    /// corner that rounds the body is planned outside it. A face distance,
    /// so the same number is the same visible gap for a skiff and a carrier.
    /// Overridable per ship with [`FlightAvoidMargin`]; resolve it through
    /// [`resolved_avoid_margin`].
    pub avoid_margin: f32,
    /// The autopilot only burns when the nose is at least this aligned with
    /// the burn direction (cosine) - same discipline as the AI.
    pub align_cos: f32,
    /// Below this speed relative to the goal the maneuver counts as done and
    /// the autopilot disengages.
    pub stop_speed_epsilon: f32,
    /// Minimum closing speed a GOTO keeps while still outside the standoff.
    /// The pure arrival curve goes to zero *at* the boundary, so without a
    /// floor the ship approaches it asymptotically and never crosses; with
    /// it, the ship enters at this gentle speed and the terminal retro burn
    /// kills the remainder.
    pub min_approach_speed: f32,
    /// How expensive rotating feels to the planner relative to burning:
    /// group score = `rotation_time * rotation_bias + burn_time`. Above 1.0
    /// the computer prefers the engine already pointing the right way (small
    /// trims use your retro/lateral thrusters); big burns still flip to the
    /// strongest drive.
    pub rotation_bias: f32,
    /// Trim on the derived hull turn rate, dimensionless. The rate comes from
    /// the computer's angular-acceleration authority (`hull_turn_rate`): the
    /// average rate of a bang-bang 180 is `sqrt(pi * alpha) / 2`. A value of
    /// 1.0 commands that optimum; lower is more stately.
    pub turn_rate_scale: f32,
    /// Floor on the derived turn rate, degrees/second, so a crippled or
    /// low-authority hull still answers the helm.
    pub turn_rate_min_deg: f32,
    /// Ceiling on the derived turn rate, degrees/second, so a near-empty
    /// hull snaps hard but does not teleport.
    pub turn_rate_max_deg: f32,
    /// Extra seconds of un-braked travel the arrival plan budgets for engine
    /// spool-up on top of the brake group's rotation and the hull's settle
    /// onto the brake attitude.
    pub arrival_spool_pad: f32,
    /// Velocity errors at or below this are "crumbs": the computer stops
    /// re-aiming the hull for them (it finishes axially if the nose is
    /// already on the error, and otherwise accepts the residual). Without
    /// this deadband the ship pirouettes after ever-smaller leftovers,
    /// twitching toward a perfection nobody can see.
    pub attitude_deadband: f32,
    /// The crumb band for legs that END AT REST (STOP, GOTO, GotoPos; ORBIT
    /// keeps [`FlightSettings::attitude_deadband`]). A translation leg's
    /// endgame lives in sub-u/s errors - the brake tail, the boundary creep,
    /// the ~0.45-0.6 u/s doorstep residual - and with only the tight band the
    /// computer hunts them with visible attitude swings for seconds at every
    /// arrival. NOTE: this band must stay above the doorstep residual. ORBIT
    /// deliberately keeps the tight band (station-keeping's whole job is
    /// chasing small errors), which also preserves orbit_hold_enter's
    /// documented 2x relationship. Rest precision turns on ALIGNMENT, not on
    /// the axis. A residual the drive is ALREADY pointing at keeps its aligned
    /// authority, so STOP still brakes that one to
    /// [`FlightSettings::stop_speed_epsilon`] exactly. A residual the drive is
    /// NOT pointing at is released at up to this band rather than hunted with
    /// attitude flips, and on the shipped single-centered-drive ship that
    /// covers two cases: a residual off the drive axis (a damage-shifted
    /// hull's recruit drift), and a HEAD-ON residual inside the band, where
    /// the brake owes less than a crumb and the leg is handed back without the
    /// hull ever turning. That bounded creep - up to this band - is the
    /// contract, and the price of not wobbling. An RCS-granted hull settles
    /// far inside it, because RCS needs no attitude change at all.
    pub settle_deadband: f32,
    /// Once the engines are lit, keep burning until alignment falls this far
    /// below [`FlightSettings::align_cos`], so the plume does not flicker
    /// on/off right at the gate boundary.
    pub align_hysteresis: f32,
    /// ORBIT enters its Hold phase when the velocity error drops to this,
    /// u/s. Kept above [`FlightSettings::attitude_deadband`] so Hold still
    /// covers the micro-burn regime (drift is corrected, the label reads
    /// HOLD).
    pub orbit_hold_enter: f32,
    /// ORBIT leaves Hold (back to Align/Burn) only when the velocity error
    /// grows past this, u/s - hysteresis so the HUD phase does not flicker
    /// at the tolerance boundary.
    pub orbit_hold_exit: f32,
    /// The planned ring never sits closer to the body than `clearance *
    /// (body_radius + surface_margin)` - engaging ORBIT while skimming the
    /// surface plans an orbit with room to breathe.
    pub orbit_clearance_factor: f32,
    /// The planned ring never sits beyond `safety * fade_start` of the SOI:
    /// orbits are only trusted in the unfaded core, and the safety margin keeps
    /// station-keeping off the fade band's edge.
    pub orbit_band_safety: f32,
    /// Seconds without a nonzero RCS command before the magazine refills.
    pub rcs_recovery_delay: f32,
    /// How fast an idle magazine refills (u/s per second).
    pub rcs_recovery_rate: f32,
    /// The autopilot hands a settle or trim to RCS only below this speed
    /// (u/s): the STOP/GOTO settle against the hull's speed, the ORBIT and
    /// velocity-hold trim against the velocity error. Above it, or on an empty
    /// magazine that has not refilled to half, the main drive keeps the goal.
    pub rcs_handoff_speed: f32,
    /// RCS thrust as an acceleration (u/s^2): how hard a full-deflection RCS
    /// command pushes. A full magazine lasts about six seconds of held input -
    /// fine adjust, not a second main drive.
    pub rcs_accel: f32,
    /// The fastest a station rides back onto its post, u/s. Authored at
    /// 5 m/s: a post 100 m off is regained in about half a minute, and the
    /// return stays under the idle AI's 1 u/s drift reading.
    pub station_return_speed: f32,
    /// A station's velocity error under which the keeper writes no command,
    /// u/s. Above float noise and the linear leak of the attitude hold's
    /// settle wobble, so a settled station spends nothing.
    pub station_hold_deadband: f32,
    /// How far off its post a station may stand before the keeper corrects
    /// its position, world units. Authored at 5 m: the integrator's orbit
    /// wobble walks a fast proof orbit to this edge about once a lap, so
    /// the keeper puffs once a lap instead of trimming every tick.
    pub station_post_deadband: f32,
    /// Seconds a ship root with no live flight computer takes to lose half
    /// its spin, while it is not docked. Authored at 8 s: 60 deg/s falls
    /// under the 5 deg/s docking gate in about 29 s. Spin only; drift is
    /// untouched. A non-finite or non-positive value settles nothing and
    /// logs an error.
    pub dead_spin_half_life: f32,
}

impl Default for FlightSettings {
    fn default() -> Self {
        Self {
            spool_up_rate: 6.0,
            spool_down_rate: 10.0,
            decel_margin: 0.85,
            // Convert player-facing SI values at the flight-physics boundary.
            arrival_standoff: Meters(500.0).to_engine(),
            avoid_margin: Meters(200.0).to_engine(),
            align_cos: 0.95,
            stop_speed_epsilon: 0.2,
            min_approach_speed: 1.5,
            rotation_bias: 1.5,
            // 0.9 of the bang-bang optimum: the PD tracks a conservative
            // command instead of riding saturation through the whole flip.
            turn_rate_scale: 0.9,
            turn_rate_min_deg: 10.0,
            turn_rate_max_deg: 240.0,
            arrival_spool_pad: 0.5,
            // A 0.4 u/s drift is a slow creep nobody notices; chasing it
            // with attitude swings is what everybody notices.
            attitude_deadband: 0.4,
            // Above the measured doorstep residual (0.45-0.6 u/s on the
            // shipped rig): terminal spin drops from ~0.6 to under 0.1
            // rad/s, release spin from 0.44 to ~0.05, path tracking
            // unchanged (measured at 0.6 and 0.75).
            settle_deadband: 0.75,
            align_hysteresis: 0.03,
            // Enter Hold at twice the attitude deadband: inside it the
            // computer is trimming crumbs, which is exactly what
            // station-keeping looks like.
            orbit_hold_enter: 0.8,
            orbit_hold_exit: 1.2,
            orbit_clearance_factor: 1.5,
            orbit_band_safety: 0.9,
            rcs_recovery_delay: 2.0,
            rcs_recovery_rate: MetersPerSecondSquared(100.0).to_engine(),
            rcs_handoff_speed: MetersPerSecond(100.0).to_engine(),
            rcs_accel: MetersPerSecondSquared(5.0 * 9.81).to_engine(),
            station_return_speed: MetersPerSecond(5.0).to_engine(),
            station_hold_deadband: MetersPerSecond(0.5).to_engine(),
            station_post_deadband: Meters(5.0).to_engine(),
            dead_spin_half_life: 8.0,
        }
    }
}
