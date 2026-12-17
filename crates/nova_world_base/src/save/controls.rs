//! The player's flight controls a save keeps: the autopilot order, the
//! chart GOTO's waypoint, the travel, combat and component locks, the dock,
//! the hull strip that runs on it, the station berth the ship still has
//! to take and the radar search the player holds open with its lock dwell.
//! The RCS magazine is the
//! player ship's own [`FrozenShip`](nova_scenario::prelude::FrozenShip)
//! record, not a control.
//!
//! Every reference names its body by a durable key, never by `Entity`: a body
//! by its [`EntityId`], a canister by its runtime id, a saved transient by its
//! index in the save's transient list, a section by its id on its ship.
//!
//! A save writes no control without its target. A live target with no
//! durable key fails the save. A handle whose body is gone, or whose body is
//! in a cell that is leaving the window, holds the save until its owner
//! clears the handle, within the save's settle bound.
//!
//! A Load restores the controls on the frame its window and transients come
//! back, after the sensor pass and before the first resumed fixed tick. A
//! saved reference with no live match holds the Load like a transient's does
//! and refuses it at the same bound. A dock whose port is taken refuses it at
//! once. Nothing is dropped. The restored dock is the saved connection with
//! its saved ports, helm and joint frames, and it fires no `OnDocked`. The
//! restored strip runs on that dock, at the section and timer it held.

use std::{
    collections::{BTreeMap, HashMap},
    time::Duration,
};

use avian3d::prelude::{FixedJoint, JointFrame, RigidBody};
use bevy::prelude::*;
use nova_events::prelude::{EntityId, GeneratedBodyId};
use nova_gameplay::prelude::{
    CargoCanisterRuntimeId, Chart, HullStripPauseType, ItemDesignId, LootTake,
    PlayerSpaceshipMarker, PresentationClock, RefurbishmentJob, RefurbishmentSectionType,
    SavedBodyRef, SavedTargetRef, SectionInactiveMarker, SpaceshipRootMarker, StationMarker,
    StripRecovery, UnsettledBody, Waypoint, WaypointTargetType,
};
use nova_scenario::prelude::{
    echo_restored_dock, echo_restored_locks, StationBerth, StationBerthType,
};
use nova_ship::prelude::{
    restore_docking_connection, restore_flight_prediction, save_flight_prediction, Autopilot,
    AutopilotAction, AutopilotPhase, CombatLock, ComponentLock, ComponentLockMode, DockedHelmType,
    DockedPort, DockedShip, DockingConnection, DockingSectionMarker, HullStripJob, HullStripStep,
    LockFocus, ManeuverTelemetry, OrbitPlan, ParkedHull, ParkedHulls, RadarSlot, RadarState,
    SavedFlightPrediction, SavedJointFrame, SensorContacts, TravelLock,
};
use nova_sound::prelude::{SoundRepeat, VoiceGroup};
use nova_world::prelude::{
    desired_sectors, CurrentSector, SectorRoot, SectorSnapshotError, WorldConfig,
};
use serde::{Deserialize, Serialize};

use super::{
    shown::{apply_shown, freeze_shown, leaving_window, resolve_shown, ResolvedShown, SavedShown},
    transients::{live_by_id, Resolve, TransientRefFault},
};
use crate::NovaLayeredWorld;

/// The player's flight controls as saved.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedControls {
    /// The engaged autopilot order; `None` flies by hand.
    pub autopilot: Option<SavedAutopilot>,
    /// The chart GOTO the autopilot flies; `None` when the order is no chart
    /// GOTO.
    pub waypoint: Option<SavedWaypoint>,
    /// The travel lock; `None` designates nothing.
    pub travel_lock: Option<SavedLock>,
    /// The combat lock; `None` locks nothing.
    pub combat_lock: Option<SavedLock>,
    /// Seconds the focus dwell has held on the combat lock's target.
    pub focus_seconds: f32,
    /// The component fine-lock on the combat-locked ship.
    pub component_lock: SavedComponentLock,
    /// The radar search the player holds open; `None` while the radar key
    /// is up.
    pub radar: Option<SavedRadar>,
    /// The dock the player ship is in; `None` floats free.
    pub dock: Option<SavedDock>,
    /// The hull strip the player ship runs on its dock partner; `None` runs
    /// none.
    pub strip: Option<SavedHullStrip>,
    /// Unpaid refurbishment of the intact saved dock, if running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refurbishment: Option<RefurbishmentJob>,
    /// The station berth the player ship still has to take
    /// ([`StationBerth`]); `None` takes none.
    pub berth: Option<SavedStationBerth>,
    /// The path the HUD and the Map show for the autopilot leg; `None` shows
    /// none.
    pub prediction: Option<SavedFlightPrediction>,
    /// The clock the HUD's pulses take their phase from.
    pub presentation: PresentationClock,
    /// What the saved frame showed and sounded besides the sim's own state:
    /// every eased body as drawn, which the apply frame aims the camera
    /// from, the HUD's eases and the world one-shots.
    pub shown: SavedShown,
    /// The numbers the autopilot leg published last; `None` publishes none.
    pub telemetry: Option<SavedManeuverTelemetry>,
    /// The world sounds' repeat budget, in sound path order.
    pub sound_repeat: Vec<SavedSoundRepeat>,
}

/// One world sound inside its repeat interval: a repeat of it in its group
/// stays silent until the interval has passed on the play clock.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedSoundRepeat {
    /// The sound's asset path.
    pub sound: String,
    /// What it is counted with.
    pub group: SavedVoiceGroup,
    /// Play time since it last fired, exact to the nanosecond.
    pub age: Duration,
}

/// A saved world [`VoiceGroup`].
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedVoiceGroup {
    /// Everything on one body.
    Root(SavedTargetRef),
    /// A world cell.
    Cell(IVec3),
}

/// A saved [`ManeuverTelemetry`]: the next autopilot step reads it, and the
/// HUD's leg readouts show it. Engine units.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedManeuverTelemetry {
    /// The leg's destination, world space.
    pub goal: Vec3,
    /// The body the leg tracks; `None` tracks none.
    pub goal_body: Option<SavedTargetRef>,
    /// Where the leg comes to rest, world space.
    pub park_point: Vec3,
    /// The gap from hull face to target surface.
    pub distance: f32,
    /// Speed along the line to the goal.
    pub closing_speed: f32,
    /// Whether the leg is past its flip and braking.
    pub braking: bool,
    /// The deceleration the arrival plan brakes with.
    pub brake_accel: f32,
    /// Where the flip starts; `None` in the states [`ManeuverTelemetry`]
    /// names.
    pub flip_point: Option<Vec3>,
    /// Coast seconds until the flip.
    pub seconds_to_flip: Option<f32>,
    /// Seconds to arrival.
    pub eta: Option<f32>,
}

/// A saved [`StationBerth`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedStationBerth {
    /// The station's generated body id.
    pub station: GeneratedBodyId,
    /// Why the ship berths there.
    pub purpose: SavedStationBerthType,
}

/// A saved [`StationBerthType`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedStationBerthType {
    /// The fresh start-role ship.
    Start,
    /// A rescued ship, with the running game frames left before it gives up.
    Rescue {
        /// Running game frames left.
        frames_left: u32,
    },
}

/// A saved [`HullStripJob`]: the strip of the dock partner. Game seconds.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedHullStrip {
    /// The section coming off now; `None` until the next one is picked.
    pub step: Option<SavedHullStripStep>,
    /// The seconds of the sections already taken.
    pub done_secs: f32,
    /// The seconds the whole strip was planned to take.
    pub total_secs: f32,
    /// Why the strip holds at a finished section, while it does.
    pub paused: Option<HullStripPauseType>,
    /// The sections taken so far.
    pub taken: u32,
    /// What the strip took from the hull's hold, storage and balance.
    pub looted: LootTake,
    /// The parts every section taken so far put in the hold, summed.
    pub yielded: BTreeMap<ItemDesignId, u32>,
    /// The Salvage Recovery share the strip started with, and what its
    /// sections lost and were paid back, so a Load does not pay a taken
    /// section again.
    pub recovery: StripRecovery,
}

/// The section a [`SavedHullStrip`] takes off now.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedHullStripStep {
    /// The section, by its id on the dock partner.
    pub section: EntityId,
    /// Its pane code on the partner (`PDC-1`).
    pub code: String,
    /// The seconds it has run.
    pub elapsed_secs: f32,
    /// The seconds it takes.
    pub duration_secs: f32,
}

impl SavedControls {
    /// Every item id the saved strip names: what it looted and what its
    /// sections yielded.
    pub(crate) fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> {
        self.strip.iter().flat_map(|strip| {
            strip
                .looted
                .taken
                .keys()
                .chain(strip.looted.taken_stored.keys())
                .chain(strip.looted.stayed.keys())
                .chain(strip.yielded.keys())
                .chain(strip.recovery.lost.keys())
                .chain(strip.recovery.paid.keys())
        })
    }
}

/// A saved [`Waypoint`]: the charted target and the mark its `GotoPos`
/// flies, engine units. The autopilot flies `GotoPos` at the mark, or a
/// `Goto` of the station after the hand-off.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedWaypoint {
    /// The station or cell the chart GOTO names.
    pub target: WaypointTargetType,
    /// Where the leg flies before the hand-off.
    pub mark: Vec3,
}

/// A saved lock slot: the target and, while the sensor pass holds it, the
/// range the target returned when the hold began, engine units.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedLock {
    /// The locked body.
    pub target: SavedTargetRef,
    /// The held range floor; `None` before a sensor pass held it.
    pub floor: Option<f32>,
}

/// A saved [`RadarState`]: the slot the hold latched, the candidate under
/// the sight and the acquisition dwell charging on its pending target.
/// Seconds.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedRadar {
    /// The latched slot; `None` before the hold threshold.
    pub engaged: Option<RadarSlot>,
    /// The body under the sight; `None` sweeps empty space.
    pub candidate: Option<SavedRadarBody>,
    /// Whether this hold has acquired a target yet.
    pub acquired: bool,
    /// The body the dwell charges on; `None` charges nothing.
    pub dwell_target: Option<SavedRadarBody>,
    /// Seconds the dwell has charged on it.
    pub dwell_secs: f32,
    /// Seconds the dwell needs on it to commit.
    pub dwell_needed: f32,
}

/// A body the radar search names.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedRadarBody {
    /// A body in the window.
    Body(SavedTargetRef),
    /// A body that was gone, or left with its cell, at the save. The
    /// world that played on holds a dead handle until the next sweep
    /// replaces it, so the Load holds one too.
    Gone,
}

/// The saved component fine-lock.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedComponentLock {
    /// The fine-locked section of the combat-locked ship, by its id on that
    /// ship; `None` selects nothing.
    pub section: Option<EntityId>,
    /// Seconds a cycle press still pins the selection; `None` snaps.
    pub pinned_seconds: Option<f32>,
}

/// The saved autopilot order.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedAutopilot {
    /// What the computer does.
    pub action: SavedAutopilotAction,
    /// Where the maneuver is.
    pub phase: AutopilotPhase,
    /// Whether the arrival leg's flip is behind the ship.
    pub flip_marker_consumed: bool,
    /// The detour corner the leg flies round a body, world engine units;
    /// `None` while the direct leg is clear.
    pub detour: Option<Vec3>,
}

/// A saved [`AutopilotAction`], its bodies by durable key. Engine units.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub enum SavedAutopilotAction {
    /// Kill all velocity.
    Stop,
    /// Fly to `target`.
    Goto {
        /// The destination body.
        target: SavedTargetRef,
    },
    /// Fly to a fixed world position.
    GotoPos {
        /// The destination.
        position: Vec3,
    },
    /// Circularize and hold an orbit of `well`.
    Orbit {
        /// The orbited well.
        well: SavedBodyRef,
        /// The insertion plan; `None` before the first engaged tick.
        plan: Option<OrbitPlan>,
    },
    /// Match `target`'s velocity on the RCS.
    MatchTarget {
        /// The body whose velocity is matched.
        target: SavedTargetRef,
    },
    /// Hold a world-space velocity.
    MatchVelocity {
        /// The velocity.
        velocity: Vec3,
        /// The unit direction the nose is asked to point.
        facing: Option<Vec3>,
        /// Whether the RCS may reach the velocity.
        rcs: bool,
    },
}

/// The saved dock of one ship: the connection a dock built, by its
/// partner's id and the two ports' section ids, and the fixed joint's local
/// frames. The player's controls keep the player ship's dock; a fleet
/// escort's completed Dock order keeps the escort's dock at its station
/// ([`super::fleet_orders`]).
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedDock {
    /// The hull the ship is docked with.
    pub partner: SavedBodyRef,
    /// Whether the ship is the connection's first ship and the joint's
    /// first body.
    pub ship_first: bool,
    /// The ship's port.
    pub ship_port: EntityId,
    /// The partner's port.
    pub partner_port: EntityId,
    /// Who flies the pair.
    pub helm: SavedDockHelm,
    /// The joint frame on the ship, in its body frame.
    pub ship_frame: SavedJointFrame,
    /// The joint frame on the partner, in its body frame.
    pub partner_frame: SavedJointFrame,
}

/// A saved [`DockedHelmType`]. Only the player ship can hold a helm, and
/// only a station partner can own one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum SavedDockHelm {
    /// Neither ship flies the pair.
    Neutral,
    /// The player ship flies the pair.
    Player,
    /// The partner, a living station, owns the pair.
    Station,
}

/// What the save keeps that a control reference can name.
pub(crate) struct SavedReferents<'a> {
    /// Whether a body with this id is saved.
    pub body: &'a dyn Fn(&str) -> bool,
    /// Whether a canister with this id is saved.
    pub canister: &'a dyn Fn(CargoCanisterRuntimeId) -> bool,
    /// Whether the saved ship or station with this id holds this section;
    /// `None` when no ship or station has the id.
    pub section: &'a dyn Fn(&str, &str) -> Option<bool>,
    /// How many transients the save keeps.
    pub transients: usize,
    /// The saved chart, which every waypoint station is in.
    pub chart: &'a Chart,
}

impl SavedControls {
    /// # Errors
    ///
    /// A number no session wrote: a negative or non-finite focus or floor, a
    /// pin, mark, velocity or detour corner that is not finite, a facing,
    /// orbit normal or joint basis that is not a unit.
    /// A reference to a body, canister, transient or section the save does
    /// not keep. A body the save does not keep is good only when its id is
    /// one the generator mints, as a regenerated planet's is. A component
    /// lock on no combat-locked ship, a dock on a partner that is not a saved
    /// ship or station, or a station helm on a partner that is no station.
    /// A waypoint whose station the chart lacks, whose mark is not finite,
    /// or that the autopilot does not fly. A strip with no dock, with a time
    /// that is not finite or is negative, with a section that ran past its
    /// time, on a section the dock partner does not keep, or with a Salvage
    /// Recovery [`StripRecovery::fault`] refuses.
    pub(crate) fn validate(&self, player: &str, saved: &SavedReferents<'_>) -> Result<(), String> {
        let reading = |value: f32, what: &str| {
            if value.is_finite() && value >= 0.0 {
                Ok(())
            } else {
                Err(format!("the player's {what} reads {value}"))
            }
        };
        reading(self.focus_seconds, "focus dwell")?;
        if let Some(radar) = &self.radar {
            reading(radar.dwell_secs, "lock dwell")?;
            reading(radar.dwell_needed, "lock dwell needed")?;
        }
        for line in &self.shown.notices {
            reading(line.age_secs, "notice age")?;
        }
        if let Some(sight) = &self.shown.radar_sight {
            reading(sight.held_secs.unwrap_or(0.0), "radar sight time open")?;
            reading(sight.fade_secs, "radar sight fade")?;
        }
        if let Some(ribbon) = &self.shown.ribbon {
            reading(ribbon.left_secs, "keybind ribbon show window")?;
        }
        if self
            .autopilot
            .as_ref()
            .and_then(|autopilot| autopilot.detour)
            .is_some_and(|corner| !corner.is_finite())
        {
            return Err("the autopilot's detour corner is not finite".to_string());
        }
        if let Some(pinned) = self
            .component_lock
            .pinned_seconds
            .filter(|pinned| !pinned.is_finite())
        {
            return Err(format!("the player's component pin reads {pinned}"));
        }
        for lock in [&self.travel_lock, &self.combat_lock].into_iter().flatten() {
            if let Some(floor) = lock.floor {
                reading(floor, "lock floor")?;
            }
        }
        let unit = |value: Vec3| value.is_finite() && value.is_normalized();
        let body = |what: &str, id: &EntityId| {
            if (saved.body)(&id.0) || id.0.parse::<GeneratedBodyId>().is_ok() {
                Ok(())
            } else {
                Err(format!("{what} '{}' is not saved", id.0))
            }
        };
        let target = |what: &str, target: &SavedTargetRef| match target {
            SavedTargetRef::Body(SavedBodyRef(id)) => body(what, id),
            SavedTargetRef::Canister(id) if (saved.canister)(*id) => Ok(()),
            SavedTargetRef::Canister(id) => Err(format!("{what} canister {} is not saved", id.0)),
            SavedTargetRef::Transient(index) if *index < saved.transients => Ok(()),
            SavedTargetRef::Transient(index) => Err(format!(
                "{what} transient {index} is not one of the {} saved",
                saved.transients
            )),
            SavedTargetRef::Parked {
                station: SavedBodyRef(id),
                ..
            } => body(what, id),
        };
        match self.autopilot.as_ref().map(|autopilot| &autopilot.action) {
            None | Some(SavedAutopilotAction::Stop) => {}
            Some(SavedAutopilotAction::Goto { target: goal }) => {
                target("the autopilot's GOTO target", goal)?;
            }
            Some(SavedAutopilotAction::MatchTarget { target: goal }) => {
                target("the autopilot's MATCH target", goal)?;
            }
            Some(SavedAutopilotAction::GotoPos { position }) => {
                if !position.is_finite() {
                    return Err("the autopilot's GOTO mark is not finite".to_string());
                }
            }
            Some(SavedAutopilotAction::Orbit { well, plan }) => {
                body("the autopilot's ORBIT well", &well.0)?;
                if plan.is_some_and(|plan| {
                    !(plan.radius.is_finite() && plan.radius > 0.0 && unit(plan.normal))
                }) {
                    return Err("the autopilot's orbit plan has no ring".to_string());
                }
            }
            Some(SavedAutopilotAction::MatchVelocity {
                velocity, facing, ..
            }) => {
                if !velocity.is_finite() || facing.is_some_and(|facing| !unit(facing)) {
                    return Err("the autopilot's held velocity or facing is not finite".to_string());
                }
            }
        }
        if let Some(waypoint) = &self.waypoint {
            waypoint.validate(
                saved.chart,
                self.autopilot.as_ref().map(|autopilot| &autopilot.action),
            )?;
        }
        if let Some(lock) = &self.travel_lock {
            target("the travel lock's", &lock.target)?;
        }
        if let Some(lock) = &self.combat_lock {
            target("the combat lock's", &lock.target)?;
        }
        for (what, body) in self.radar.iter().flat_map(|radar| {
            [
                ("the radar's candidate", &radar.candidate),
                ("the lock dwell's target", &radar.dwell_target),
            ]
        }) {
            if let Some(SavedRadarBody::Body(body)) = body {
                target(what, body)?;
            }
        }
        if let Some(section) = &self.component_lock.section {
            let Some(SavedLock {
                target: SavedTargetRef::Body(SavedBodyRef(ship)),
                ..
            }) = &self.combat_lock
            else {
                return Err(format!(
                    "the component lock on '{}' has no combat-locked ship",
                    section.0
                ));
            };
            if (saved.section)(&ship.0, &section.0) != Some(true) {
                return Err(format!(
                    "the component lock's section '{}' of '{}' is not saved",
                    section.0, ship.0
                ));
            }
        }
        if let Some(dock) = &self.dock {
            let partner = &dock.partner.0 .0;
            for frame in [dock.ship_frame, dock.partner_frame] {
                if !(frame.anchor.is_finite()
                    && frame.basis.is_finite()
                    && frame.basis.is_normalized())
                {
                    return Err(format!(
                        "the dock with '{partner}' has a joint frame no dock built"
                    ));
                }
            }
            if (saved.section)(player, &dock.ship_port.0) != Some(true) {
                return Err(format!(
                    "the player ship's dock port '{}' is not saved",
                    dock.ship_port.0
                ));
            }
            match (saved.section)(partner, &dock.partner_port.0) {
                Some(true) => {}
                Some(false) => {
                    return Err(format!(
                        "the dock port '{}' of '{partner}' is not saved",
                        dock.partner_port.0
                    ));
                }
                None => return Err(format!("the dock partner '{partner}' is not saved")),
            }
        }
        if let Some(job) = &self.refurbishment {
            let Some(dock) = &self.dock else {
                return Err("refurbishment runs on no saved dock".into());
            };
            if self.strip.is_some()
                || job.dock.payer != player
                || job.dock.target != dock.partner.0 .0
                || job.dock.payer_port != dock.ship_port.0
                || job.dock.target_port != dock.partner_port.0
            {
                return Err("refurbishment does not match the saved dock".into());
            }
            // The accepted total bounds the remainder, not today's work rate.
            if !(job.total.is_finite()
                && job.remaining.is_finite()
                && job.remaining > 0.0
                && job.remaining <= job.total)
                || job.fit.systems.is_empty()
                || job.fit.systems.contains("")
                || job.fit.parts.is_empty()
                || job
                    .fit
                    .parts
                    .iter()
                    .any(|(id, count)| id.as_str().is_empty() || *count == 0)
                || job.fit.work.iter().any(|(id, work)| {
                    !job.fit.systems.contains(id)
                        || match work {
                            RefurbishmentSectionType::Replace => {
                                (saved.section)(&job.dock.target, id) != Some(false)
                            }
                            RefurbishmentSectionType::Patch(count) => {
                                *count == 0 || (saved.section)(&job.dock.target, id) != Some(true)
                            }
                        }
                })
            {
                return Err("refurbishment has invalid time, section work or materials".into());
            }
        }
        if let Some(strip) = &self.strip {
            let Some(dock) = &self.dock else {
                return Err("the player's hull strip runs on no dock".to_string());
            };
            let partner = &dock.partner.0 .0;
            reading(strip.done_secs, "strip time done")?;
            reading(strip.total_secs, "strip time planned")?;
            if let Some(fault) = strip.recovery.fault() {
                return Err(format!("the player's hull strip {fault}"));
            }
            if let Some(step) = &strip.step {
                reading(step.elapsed_secs, "strip section time run")?;
                reading(step.duration_secs, "strip section time")?;
                if step.elapsed_secs > step.duration_secs {
                    return Err(format!(
                        "the strip section '{}' ran {} s of its {} s",
                        step.section.0, step.elapsed_secs, step.duration_secs
                    ));
                }
                if (saved.section)(partner, &step.section.0) != Some(true) {
                    return Err(format!(
                        "the strip section '{}' of '{partner}' is not saved",
                        step.section.0
                    ));
                }
            }
        }
        Ok(())
    }
}

impl SavedWaypoint {
    /// # Errors
    ///
    /// A station the chart lacks, a mark that is not finite, or an order
    /// that is neither `GotoPos` at the mark nor, for a station, a `Goto` of
    /// it.
    fn validate(&self, chart: &Chart, action: Option<&SavedAutopilotAction>) -> Result<(), String> {
        if let WaypointTargetType::Station(id) = &self.target {
            if chart.station_code(id).is_none() {
                return Err(format!("the waypoint's station '{id}' is not in the chart"));
            }
        }
        if !self.mark.is_finite() {
            return Err("the waypoint's mark is not finite".to_string());
        }
        if self.flown_by(action) {
            Ok(())
        } else {
            Err("the autopilot does not fly the waypoint".to_string())
        }
    }

    /// Whether `action` flies this waypoint.
    fn flown_by(&self, action: Option<&SavedAutopilotAction>) -> bool {
        match (action, &self.target) {
            (Some(SavedAutopilotAction::GotoPos { position }), _) => *position == self.mark,
            (
                Some(SavedAutopilotAction::Goto {
                    target: SavedTargetRef::Body(SavedBodyRef(goal)),
                }),
                WaypointTargetType::Station(id),
            ) => goal.0 == id.to_string(),
            _ => false,
        }
    }
}

/// The saved form of `entity`, a body a live record points at: its id, a
/// canister's runtime id, or its index among the saved `transients`.
///
/// # Errors
///
/// [`SectorSnapshotError::Unsettled`] for a body that is gone or in a cell
/// leaving the window, which a Load could not resolve, and
/// [`SectorSnapshotError::NoDurableId`] for a body with no durable key.
pub(super) fn saved_target(
    world: &World,
    transients: &HashMap<Entity, usize>,
    what: &str,
    entity: Entity,
) -> Result<SavedTargetRef, SectorSnapshotError> {
    let coord = world.resource::<CurrentSector>().0;
    let radius = world
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .active_radius;
    let unsettled = |reason: &'static str| SectorSnapshotError::Unsettled {
        label: what.to_string(),
        coord,
        reason: UnsettledBody { reason },
    };
    let Ok(body) = world.get_entity(entity) else {
        return Err(unsettled("its target is gone"));
    };
    // A Load streams only the window back, so a target in a cell that
    // leaves it would never resolve.
    let cell = body
        .get::<ChildOf>()
        .and_then(|parent| world.get::<SectorRoot>(parent.parent()));
    if cell.is_some_and(|cell| !desired_sectors(coord, radius).contains(&cell.0)) {
        return Err(unsettled("its target is leaving the window"));
    }
    if let Some(id) = body.get::<EntityId>() {
        Ok(SavedTargetRef::Body(SavedBodyRef(id.clone())))
    } else if let Some(&ParkedHull(station)) = body.get::<ParkedHull>() {
        let index = world
            .get::<ParkedHulls>(station)
            .and_then(|hulls| hulls.iter().position(|hull| hull == entity))
            .expect("a parked hull is in its station's park order");
        let Some(SavedTargetRef::Body(station)) =
            saved_target(world, transients, what, station).ok()
        else {
            return Err(SectorSnapshotError::NoDurableId {
                label: format!("{what}: the station of a parked hull"),
            });
        };
        Ok(SavedTargetRef::Parked { station, index })
    } else if let Some(&id) = body.get::<CargoCanisterRuntimeId>() {
        Ok(SavedTargetRef::Canister(id))
    } else if let Some(&index) = transients.get(&entity) {
        Ok(SavedTargetRef::Transient(index))
    } else {
        Err(SectorSnapshotError::NoDurableId {
            label: format!(
                "{what}: '{}'",
                body.get::<Name>()
                    .map_or_else(|| entity.to_string(), ToString::to_string)
            ),
        })
    }
}

/// Resolve a saved `target` against the live window: a body by its id, a
/// canister by its runtime id, a transient by its index in the save's list,
/// which the restore spawns on the same frame. A body not in the window yet
/// waits; an ambiguous key refuses.
pub(super) fn resolve_target(
    world: &mut World,
    faults: &mut Faults,
    what: &str,
    target: &SavedTargetRef,
) -> Option<LiveRef> {
    match target {
        SavedTargetRef::Body(SavedBodyRef(id)) => faults
            .by_id(what, id, live_by_id::<With<RigidBody>>(world, id))
            .map(LiveRef::Entity),
        SavedTargetRef::Canister(id) => {
            let canisters: Vec<Entity> = world
                .query::<(Entity, &CargoCanisterRuntimeId)>()
                .iter(world)
                .filter(|(_, live)| *live == id)
                .map(|(entity, _)| entity)
                .collect();
            match canisters.as_slice() {
                [canister] => Some(LiveRef::Entity(*canister)),
                [] => {
                    faults.wait(format!("{what} canister {} is not in the window", id.0));
                    None
                }
                many => {
                    faults.refuse(format!(
                        "{} live canisters have the runtime id {} of {what}",
                        many.len(),
                        id.0
                    ));
                    None
                }
            }
        }
        SavedTargetRef::Transient(index) => Some(LiveRef::Transient(*index)),
        SavedTargetRef::Parked {
            station: SavedBodyRef(id),
            index,
        } => {
            let station = faults.by_id(what, id, live_by_id::<With<RigidBody>>(world, id))?;
            let hull = world
                .get::<ParkedHulls>(station)
                .and_then(|hulls| hulls.iter().nth(*index));
            if hull.is_none() {
                faults.wait(format!(
                    "{what}: hull {index} parked at {} is not parked yet",
                    id.0
                ));
            }
            hull.map(LiveRef::Entity)
        }
    }
}

/// The player ship's controls as they stand, frozen.
///
/// `transients` maps each saved transient body to its index in the save's
/// transient list.
///
/// # Errors
///
/// [`SectorSnapshotError::NoDurableId`] for a live target with no durable
/// key. [`SectorSnapshotError::Unsettled`] for a handle whose body is gone or
/// is in a cell that is leaving the window, or a waypoint the autopilot no
/// longer flies: its owner clears it on a later frame.
///
/// # Panics
///
/// When the player ship's dock breaks the connection's own rules: a helm
/// another ship holds, a station helm the partner does not own, a port with
/// no id.
pub(crate) fn freeze_controls(
    world: &World,
    player: Entity,
    transients: &HashMap<Entity, usize>,
) -> Result<SavedControls, SectorSnapshotError> {
    let coord = world.resource::<CurrentSector>().0;
    let unsettled = |what: &str, reason: &'static str| SectorSnapshotError::Unsettled {
        label: what.to_string(),
        coord,
        reason: UnsettledBody { reason },
    };
    let target = |what: &str, entity: Entity| saved_target(world, transients, what, entity);
    let body = |what: &str, entity: Entity| match target(what, entity)? {
        SavedTargetRef::Body(body) => Ok(body),
        SavedTargetRef::Canister(_)
        | SavedTargetRef::Transient(_)
        | SavedTargetRef::Parked { .. } => Err(SectorSnapshotError::NoDurableId {
            label: format!("{what}: {entity} has no id"),
        }),
    };
    let root = world.entity(player);
    let contacts = root.get::<SensorContacts>();
    let lock = |what: &str, entity: Entity| -> Result<SavedLock, SectorSnapshotError> {
        Ok(SavedLock {
            target: target(what, entity)?,
            floor: contacts.and_then(|contacts| contacts.held_floor(entity)),
        })
    };

    let autopilot = root
        .get::<Autopilot>()
        .map(|autopilot| {
            let action = match autopilot.action {
                AutopilotAction::Stop => SavedAutopilotAction::Stop,
                AutopilotAction::Goto { target: goal } => SavedAutopilotAction::Goto {
                    target: target("the autopilot's GOTO target", goal)?,
                },
                AutopilotAction::MatchTarget { target: goal } => {
                    SavedAutopilotAction::MatchTarget {
                        target: target("the autopilot's MATCH target", goal)?,
                    }
                }
                AutopilotAction::GotoPos { position } => SavedAutopilotAction::GotoPos { position },
                AutopilotAction::Orbit { well, plan } => SavedAutopilotAction::Orbit {
                    well: body("the autopilot's ORBIT well", well)?,
                    plan,
                },
                AutopilotAction::MatchVelocity {
                    velocity,
                    facing,
                    rcs,
                } => SavedAutopilotAction::MatchVelocity {
                    velocity,
                    facing: facing.map(Vec3::from),
                    rcs,
                },
                // Only a helm order flies one, and no order is accepted on
                // the player ship.
                AutopilotAction::DockApproach { .. } => {
                    return Err(unsettled(
                        "the autopilot's DOCK approach",
                        "a dock approach is not saved",
                    ));
                }
            };
            Ok(SavedAutopilot {
                action,
                phase: autopilot.phase,
                flip_marker_consumed: autopilot.flip_marker_consumed,
                detour: autopilot.detour,
            })
        })
        .transpose()?;
    // The waypoint world pass drops a waypoint the order no longer flies.
    let waypoint = root
        .get::<Waypoint>()
        .map(|waypoint| {
            let saved = SavedWaypoint {
                target: waypoint.target.clone(),
                mark: waypoint.mark,
            };
            if saved.flown_by(autopilot.as_ref().map(|autopilot| &autopilot.action)) {
                Ok(saved)
            } else {
                Err(unsettled(
                    "the waypoint",
                    "the autopilot no longer flies it",
                ))
            }
        })
        .transpose()?;
    let combat = root.get::<CombatLock>().and_then(|lock| lock.0);
    let travel_lock = root
        .get::<TravelLock>()
        .and_then(|lock| lock.0)
        .map(|entity| lock("the travel lock", entity))
        .transpose()?;
    let combat_lock = combat
        .map(|entity| lock("the combat lock", entity))
        .transpose()?;
    // The dwell counts on the combat lock's target; a dwell on another
    // restarts from zero on the next tick anyway.
    let focus_seconds = root
        .get::<LockFocus>()
        .filter(|focus| focus.target.is_some() && focus.target == combat)
        .map_or(0.0, |focus| focus.seconds);
    let radar = root
        .get::<RadarState>()
        .map(|radar| {
            let body = |what: &str, entity: Option<Entity>| {
                entity
                    .map(|entity| {
                        if world.get_entity(entity).is_err() || leaving_window(world, entity) {
                            Ok(SavedRadarBody::Gone)
                        } else {
                            target(what, entity).map(SavedRadarBody::Body)
                        }
                    })
                    .transpose()
            };
            Ok::<_, SectorSnapshotError>(SavedRadar {
                engaged: radar.engaged,
                candidate: body("the radar's candidate", radar.candidate)?,
                acquired: radar.acquired,
                dwell_target: body("the lock dwell's target", radar.dwell_target)?,
                dwell_secs: radar.dwell_secs,
                dwell_needed: radar.dwell_needed,
            })
        })
        .transpose()?;
    let component = root.get::<ComponentLock>().cloned().unwrap_or_default();
    let component_lock = SavedComponentLock {
        section: component
            .section
            .map(|section| {
                let what = "the component lock";
                world
                    .get_entity(section)
                    .map_err(|_| unsettled(what, "its section is gone"))?
                    .get::<EntityId>()
                    .cloned()
                    .ok_or_else(|| SectorSnapshotError::NoDurableId {
                        label: format!("{what}: section {section}"),
                    })
            })
            .transpose()?,
        pinned_seconds: match component.mode {
            ComponentLockMode::Snap => None,
            ComponentLockMode::Pinned { until } => {
                Some(until - world.resource::<Time>().elapsed_secs())
            }
        },
    };
    let dock = root
        .get::<DockedShip>()
        .map(|docked| {
            freeze_dock(world, player, docked.connection, |partner| {
                body("the dock partner", partner)
            })
        })
        .transpose()?;
    let strip = root
        .get::<HullStripJob>()
        .map(|job| {
            let what = "the hull strip";
            let partner = root
                .get::<DockedShip>()
                .and_then(|docked| world.get::<DockingConnection>(docked.connection))
                .map(|connection| {
                    if connection.first_ship == player {
                        connection.second_ship
                    } else {
                        connection.first_ship
                    }
                });
            if partner != Some(job.partner) {
                return Err(unsettled(
                    what,
                    "its partner is not docked; it stops on the next frame",
                ));
            }
            let step = job
                .step
                .as_ref()
                .map(|step| {
                    let section = world
                        .get_entity(step.section)
                        .ok()
                        .filter(|section| {
                            section
                                .get::<ChildOf>()
                                .is_some_and(|parent| parent.parent() == job.partner)
                        })
                        .and_then(|section| section.get::<EntityId>())
                        .ok_or_else(|| {
                            unsettled(what, "its section is gone; the next frame picks another")
                        })?;
                    Ok(SavedHullStripStep {
                        section: section.clone(),
                        code: step.code.clone(),
                        elapsed_secs: step.elapsed_secs,
                        duration_secs: step.duration_secs,
                    })
                })
                .transpose()?;
            Ok(SavedHullStrip {
                step,
                done_secs: job.done_secs,
                total_secs: job.total_secs,
                paused: job.paused,
                taken: job.taken,
                looted: job.looted.clone(),
                yielded: job.yielded.clone(),
                recovery: job.recovery.clone(),
            })
        })
        .transpose()?;
    let berth = world
        .get::<StationBerth>(player)
        .map(|berth| SavedStationBerth {
            station: berth.station.clone(),
            purpose: match berth.purpose {
                StationBerthType::Start => SavedStationBerthType::Start,
                StationBerthType::Rescue { frames_left } => {
                    SavedStationBerthType::Rescue { frames_left }
                }
            },
        });
    let prediction = save_flight_prediction(world, player)
        .map_err(|reason| unsettled("the player's predicted path", reason))?;
    let telemetry = world
        .get::<ManeuverTelemetry>(player)
        .copied()
        .map(|numbers| {
            Ok::<_, SectorSnapshotError>(SavedManeuverTelemetry {
                goal: numbers.goal,
                goal_body: numbers
                    .goal_entity
                    .map(|body| target("the autopilot leg's tracked body", body))
                    .transpose()?,
                park_point: numbers.park_point,
                distance: numbers.distance,
                closing_speed: numbers.closing_speed,
                braking: numbers.braking,
                brake_accel: numbers.brake_accel,
                flip_point: numbers.flip_point,
                seconds_to_flip: numbers.seconds_to_flip,
                eta: numbers.eta,
            })
        })
        .transpose()?;
    let sound_repeat = save_sound_repeat(world, &target)?;
    let shown = freeze_shown(world, &target)?;
    Ok(SavedControls {
        autopilot,
        waypoint,
        travel_lock,
        combat_lock,
        focus_seconds,
        component_lock,
        radar,
        dock,
        strip,
        refurbishment: world.get::<RefurbishmentJob>(player).cloned(),
        berth,
        prediction,
        presentation: *world.resource::<PresentationClock>(),
        shown,
        telemetry,
        sound_repeat,
    })
}

/// The world sounds' repeat budget. A key on a body that is gone is left
/// out: no later sound groups with a despawned entity.
fn save_sound_repeat(
    world: &World,
    target: &impl Fn(&str, Entity) -> Result<SavedTargetRef, SectorSnapshotError>,
) -> Result<Vec<SavedSoundRepeat>, SectorSnapshotError> {
    let Some(repeat) = world.get_resource::<SoundRepeat>() else {
        return Ok(Vec::new());
    };
    let now = world.resource::<Time<Virtual>>().elapsed();
    let mut saved = Vec::new();
    for (sound, group, age) in repeat.world_ages(now) {
        let group = match group {
            VoiceGroup::Root(root) if world.get_entity(root).is_err() => continue,
            VoiceGroup::Root(root) => SavedVoiceGroup::Root(target("a world sound's body", root)?),
            VoiceGroup::Cell(cell) => SavedVoiceGroup::Cell(cell),
            VoiceGroup::Ui => unreachable!("the world budget keeps no interface sound"),
        };
        let path = sound
            .path()
            .ok_or_else(|| SectorSnapshotError::NoDurableId {
                label: format!("the world sound {sound:?}"),
            })?;
        saved.push(SavedSoundRepeat {
            sound: path.to_string(),
            group,
            age,
        });
    }
    saved.sort_by(|a, b| {
        (a.sound.as_str(), format!("{:?}", a.group))
            .cmp(&(b.sound.as_str(), format!("{:?}", b.group)))
    });
    Ok(saved)
}

/// The dock of `ship` through `connection`, frozen. `partner_ref` keys the
/// partner.
///
/// # Panics
///
/// On a dock whose helm a ship other than `ship` holds, on a station helm
/// that is not the partner's and on a port with no section id.
pub(super) fn freeze_dock(
    world: &World,
    ship: Entity,
    connection: Entity,
    partner_ref: impl FnOnce(Entity) -> Result<SavedBodyRef, SectorSnapshotError>,
) -> Result<SavedDock, SectorSnapshotError> {
    let record = world
        .get::<DockingConnection>(connection)
        .expect("a docked ship names its live connection");
    let joint = world
        .get::<FixedJoint>(connection)
        .expect("a docking connection holds its fixed joint");
    let ship_first = record.first_ship == ship;
    let (partner, ship_port, partner_port, ship_frame, partner_frame) = if ship_first {
        let frames = (&joint.frame1, &joint.frame2);
        (
            record.second_ship,
            record.first_section,
            record.second_section,
            frames.0,
            frames.1,
        )
    } else {
        let frames = (&joint.frame2, &joint.frame1);
        (
            record.first_ship,
            record.second_section,
            record.first_section,
            frames.0,
            frames.1,
        )
    };
    let helm = match record.helm {
        DockedHelmType::Neutral => SavedDockHelm::Neutral,
        DockedHelmType::Held(holder) => {
            assert_eq!(
                holder, ship,
                "only the ship that saves a dock holds its helm"
            );
            SavedDockHelm::Player
        }
        DockedHelmType::Station(station) => {
            assert_eq!(station, partner, "a station helm is the partner's");
            SavedDockHelm::Station
        }
    };
    let port = |section: Entity| {
        world
            .get::<EntityId>(section)
            .cloned()
            .unwrap_or_else(|| panic!("docking port {section} has no section id"))
    };
    Ok(SavedDock {
        partner: partner_ref(partner)?,
        ship_first,
        ship_port: port(ship_port),
        partner_port: port(partner_port),
        helm,
        ship_frame: SavedJointFrame::of(ship_frame),
        partner_frame: SavedJointFrame::of(partner_frame),
    })
}

/// A saved sound group resolved against the live window.
#[derive(Clone, Copy, Debug)]
enum SoundGroupRef {
    Root(LiveRef),
    Cell(IVec3),
}

/// A saved reference resolved against the live window: a live entity, or
/// the index of a saved transient the restore spawns on the same frame.
#[derive(Clone, Copy, Debug)]
pub(super) enum LiveRef {
    Entity(Entity),
    Transient(usize),
}

impl LiveRef {
    pub(super) fn entity(self, spawned: &[Entity]) -> Entity {
        match self {
            Self::Entity(entity) => entity,
            Self::Transient(index) => spawned[index],
        }
    }
}

/// The saved controls resolved against the live window, ready to apply.
pub(crate) struct ResolvedControls {
    player: Entity,
    controls: SavedControls,
    /// The GOTO target or ORBIT well.
    goal: Option<LiveRef>,
    travel: Option<LiveRef>,
    combat: Option<LiveRef>,
    /// The body the autopilot leg's telemetry tracks.
    tracked: Option<LiveRef>,
    /// Each saved sound repeat's group, in the saved order; `None` where its
    /// body did not resolve, which the faults hold.
    sounds: Vec<Option<SoundGroupRef>>,
    component: Option<Entity>,
    dock: Option<(DockingConnection, [JointFrame; 2])>,
    /// The dock partner and the section the strip takes off now.
    strip: Option<(Entity, Option<Entity>)>,
    /// The radar's candidate and dwell target; `None` for a saved gone one.
    radar: [Option<LiveRef>; 2],
    shown: ResolvedShown,
}

/// Collects the references that wait and the first that refuses.
#[derive(Default)]
pub(super) struct Faults {
    waiting: Vec<String>,
    refused: Option<String>,
}

impl Faults {
    pub(super) fn wait(&mut self, reason: String) {
        self.waiting.push(reason);
    }

    pub(super) fn refuse(&mut self, reason: String) {
        self.refused.get_or_insert(reason);
    }

    /// The first refusal, else every wait.
    pub(super) fn into_result(self) -> Result<(), Resolve> {
        if let Some(reason) = self.refused {
            return Err(Resolve::Refuse(reason));
        }
        if !self.waiting.is_empty() {
            return Err(Resolve::Wait(self.waiting));
        }
        Ok(())
    }

    pub(super) fn by_id(
        &mut self,
        what: &str,
        id: &EntityId,
        found: Result<Entity, TransientRefFault>,
    ) -> Option<Entity> {
        match found {
            Ok(entity) => Some(entity),
            Err(TransientRefFault::Missing) => {
                self.wait(format!("{what} '{}' is not in the window", id.0));
                None
            }
            Err(TransientRefFault::Ambiguous(count)) => {
                self.refuse(format!(
                    "{count} live bodies have the id '{}' of {what}",
                    id.0
                ));
                None
            }
        }
    }
}

/// The one live section with the id `id` on `ship`.
pub(super) fn live_section(
    world: &mut World,
    ship: Entity,
    id: &EntityId,
) -> Result<Entity, String> {
    let matches: Vec<Entity> = world
        .query::<(Entity, &EntityId, &ChildOf)>()
        .iter(world)
        .filter(|(_, live, parent)| live.0 == id.0 && parent.parent() == ship)
        .map(|(entity, ..)| entity)
        .collect();
    match matches.as_slice() {
        [section] => Ok(*section),
        [] => Err(format!("the section '{}' is not live", id.0)),
        many => Err(format!(
            "{} live sections have the id '{}'",
            many.len(),
            id.0
        )),
    }
}

/// Resolve the saved `controls` of a Load against the live window.
///
/// # Errors
///
/// [`Resolve::Wait`] while the player ship is not spawned, or with every
/// body that is not in the window yet.
/// [`Resolve::Refuse`] for a reference that can never resolve: an ambiguous
/// id, a component lock on a section that is not live, a dock whose port is
/// taken or is no live docking port, a player ship or ship partner that is
/// docked already, or refurbishment work naming a section or part the
/// target's design or the item catalog lacks.
pub(crate) fn resolve_controls(
    world: &mut World,
    controls: &SavedControls,
) -> Result<ResolvedControls, Resolve> {
    let players: Vec<Entity> = world
        .query_filtered::<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()
        .iter(world)
        .collect();
    let player = match players[..] {
        [player] => player,
        // The scenario's player spawn thaws the saved ship; it may not have
        // run yet.
        [] => {
            return Err(Resolve::Wait(vec![
                "the player ship is not spawned yet".to_string()
            ]));
        }
        _ => {
            return Err(Resolve::Refuse(format!(
                "{} player ships stand in the window",
                players.len()
            )));
        }
    };
    let mut faults = Faults::default();
    let resolve = resolve_target;
    let goal = match controls
        .autopilot
        .as_ref()
        .map(|autopilot| &autopilot.action)
    {
        Some(SavedAutopilotAction::Goto { target }) => {
            resolve(world, &mut faults, "the autopilot's GOTO target", target)
        }
        Some(SavedAutopilotAction::MatchTarget { target }) => {
            resolve(world, &mut faults, "the autopilot's MATCH target", target)
        }
        Some(SavedAutopilotAction::Orbit { well, .. }) => {
            let found = live_by_id::<With<RigidBody>>(world, &well.0);
            faults
                .by_id("the autopilot's ORBIT well", &well.0, found)
                .map(LiveRef::Entity)
        }
        _ => None,
    };
    let travel = controls
        .travel_lock
        .as_ref()
        .and_then(|lock| resolve(world, &mut faults, "the travel lock's target", &lock.target));
    let combat = controls
        .combat_lock
        .as_ref()
        .and_then(|lock| resolve(world, &mut faults, "the combat lock's target", &lock.target));
    let tracked = controls
        .telemetry
        .as_ref()
        .and_then(|numbers| numbers.goal_body.as_ref())
        .and_then(|body| resolve(world, &mut faults, "the autopilot leg's tracked body", body));
    let sounds = controls
        .sound_repeat
        .iter()
        .map(|sound| match &sound.group {
            SavedVoiceGroup::Root(body) => {
                resolve(world, &mut faults, "a world sound's body", body).map(SoundGroupRef::Root)
            }
            SavedVoiceGroup::Cell(cell) => Some(SoundGroupRef::Cell(*cell)),
        })
        .collect();
    let component = match (&controls.component_lock.section, combat) {
        (Some(section), Some(LiveRef::Entity(ship))) => live_section(world, ship, section)
            .map_err(|reason| faults.refuse(format!("the component lock: {reason}")))
            .ok(),
        _ => None,
    };
    let partner = controls.dock.as_ref().and_then(|dock| {
        let id = &dock.partner.0;
        let found = live_by_id::<With<SpaceshipRootMarker>>(world, id);
        faults.by_id("the dock partner", id, found)
    });
    let dock = controls
        .dock
        .as_ref()
        .zip(partner)
        .and_then(|(dock, partner)| {
            restorable_dock(world, (player, "the player ship", true), partner, dock)
                .map_err(|reason| faults.refuse(reason))
                .ok()
        });
    if let Some((job, target)) = controls.refurbishment.as_ref().zip(partner) {
        crate::refurbishment::resolve_job(world, target, job)
            .unwrap_or_else(|reason| faults.refuse(reason));
    }
    let strip = controls
        .strip
        .as_ref()
        .zip(partner)
        .and_then(|(strip, partner)| match &strip.step {
            None => Some((partner, None)),
            Some(step) => live_section(world, partner, &step.section)
                .map(|section| (partner, Some(section)))
                .map_err(|reason| faults.refuse(format!("the hull strip: {reason}")))
                .ok(),
        });
    let mut radar_body = |what: &str, body: Option<&SavedRadarBody>| match body {
        Some(SavedRadarBody::Body(body)) => resolve(world, &mut faults, what, body),
        Some(SavedRadarBody::Gone) | None => None,
    };
    let radar = controls.radar.as_ref().map_or([None, None], |radar| {
        [
            radar_body("the radar's candidate", radar.candidate.as_ref()),
            radar_body("the lock dwell's target", radar.dwell_target.as_ref()),
        ]
    });
    let shown = resolve_shown(world, &mut faults, &controls.shown);
    faults.into_result()?;
    Ok(ResolvedControls {
        player,
        controls: controls.clone(),
        goal,
        travel,
        combat,
        tracked,
        sounds,
        component,
        dock,
        strip,
        radar,
        shown,
    })
}

/// The connection `dock` rebuilds between `ship` and `partner`. `ship` is
/// `(entity, its name in a fault, whether it may hold the helm)`: only the
/// player ship holds one.
///
/// # Errors
///
/// A port that is not live, is no live docking port or is taken, a ship or
/// ship partner that is docked already, a held helm on a ship that cannot
/// hold one and a station helm on a partner that is no station.
pub(super) fn restorable_dock(
    world: &mut World,
    (ship, owner, holds_helm): (Entity, &str, bool),
    partner: Entity,
    dock: &SavedDock,
) -> Result<(DockingConnection, [JointFrame; 2]), String> {
    let name = &dock.partner.0 .0;
    let station = world.entity(partner).contains::<StationMarker>();
    if world.entity(ship).contains::<DockedShip>() {
        return Err(format!("{owner} is docked already"));
    }
    if !station && world.entity(partner).contains::<DockedShip>() {
        return Err(format!("the dock partner '{name}' is docked already"));
    }
    let mut port = |ship: Entity, id: &EntityId, owner: &str| {
        let section = live_section(world, ship, id)
            .map_err(|reason| format!("the dock port of {owner}: {reason}"))?;
        let live = world.entity(section);
        if !live.contains::<DockingSectionMarker>() || live.contains::<SectionInactiveMarker>() {
            return Err(format!(
                "the section '{}' of {owner} is no live docking port",
                id.0
            ));
        }
        if live.contains::<DockedPort>() {
            return Err(format!("the dock port '{}' of {owner} is taken", id.0));
        }
        Ok(section)
    };
    let ship_port = port(ship, &dock.ship_port, owner)?;
    let partner_port = port(partner, &dock.partner_port, &format!("'{name}'"))?;
    let helm = match dock.helm {
        SavedDockHelm::Neutral => DockedHelmType::Neutral,
        SavedDockHelm::Player if holds_helm => DockedHelmType::Held(ship),
        SavedDockHelm::Player => return Err(format!("{owner} holds a helm it cannot hold")),
        SavedDockHelm::Station if station => DockedHelmType::Station(partner),
        SavedDockHelm::Station => {
            return Err(format!(
                "the dock partner '{name}' owns the helm and is no station"
            ));
        }
    };
    let ends = [
        (ship, ship_port, dock.ship_frame.frame()),
        (partner, partner_port, dock.partner_frame.frame()),
    ];
    let [first, second] = if dock.ship_first {
        ends
    } else {
        [ends[1], ends[0]]
    };
    Ok((
        DockingConnection {
            first_ship: first.0,
            first_section: first.1,
            second_ship: second.0,
            second_section: second.1,
            helm,
            measurement_fault: false,
        },
        [first.2, second.2],
    ))
}

/// Write the resolved controls onto the player ship: the dock, the strip on
/// it, the autopilot, the waypoint, the locks with their floors and focus,
/// the component lock and the radar search with its dwell.
/// `spawned` are the saved transients this frame spawned, in save order.
///
/// # Panics
///
/// When the player ship lacks the sensor contacts every player ship root
/// carries.
pub(crate) fn apply_controls(world: &mut World, resolved: ResolvedControls, spawned: &[Entity]) {
    let ResolvedControls {
        player,
        controls,
        goal,
        travel,
        combat,
        tracked,
        sounds,
        component,
        dock,
        strip,
        radar,
        shown,
    } = resolved;
    if let Some((record, frames)) = dock {
        let connection = restore_docking_connection(world, record, frames);
        echo_restored_dock(world, connection);
    }
    if let Some(job) = &controls.refurbishment {
        crate::refurbishment::restore_job(world, player, job);
    }
    if let (Some(saved), Some((partner, section))) = (&controls.strip, strip) {
        world.entity_mut(player).insert(HullStripJob {
            partner,
            step: saved.step.as_ref().map(|step| HullStripStep {
                section: section.expect("resolve_controls resolves the strip's section"),
                section_id: step.section.0.clone(),
                code: step.code.clone(),
                elapsed_secs: step.elapsed_secs,
                duration_secs: step.duration_secs,
            }),
            done_secs: saved.done_secs,
            total_secs: saved.total_secs,
            paused: saved.paused,
            taken: saved.taken,
            looted: saved.looted.clone(),
            yielded: saved.yielded.clone(),
            recovery: saved.recovery.clone(),
        });
    }
    let goal = goal.map(|goal| goal.entity(spawned));
    let travel = travel.map(|target| target.entity(spawned));
    let combat = combat.map(|target| target.entity(spawned));
    let tracked = tracked.map(|target| target.entity(spawned));
    let resolved_sound = "resolve_controls resolves every sound repeat body";
    let sound_repeat: Vec<_> = controls
        .sound_repeat
        .iter()
        .zip(sounds)
        .map(|(saved, group)| {
            let group = match group.expect(resolved_sound) {
                SoundGroupRef::Root(body) => VoiceGroup::Root(body.entity(spawned)),
                SoundGroupRef::Cell(cell) => VoiceGroup::Cell(cell),
            };
            let sound = world
                .resource::<AssetServer>()
                .load::<bevy::audio::AudioSource>(saved.sound.clone());
            (sound, group, saved.age)
        })
        .collect();
    let play_now = world.resource::<Time<Virtual>>().elapsed();
    if let Some(mut repeat) = world.get_resource_mut::<SoundRepeat>() {
        repeat.restore_world(play_now, sound_repeat);
    }
    let now = world.resource::<Time>().elapsed_secs();
    let mut root = world.entity_mut(player);
    if let Some(berth) = &controls.berth {
        root.insert(StationBerth {
            station: berth.station.clone(),
            purpose: match berth.purpose {
                SavedStationBerthType::Start => StationBerthType::Start,
                SavedStationBerthType::Rescue { frames_left } => {
                    StationBerthType::Rescue { frames_left }
                }
            },
        });
    }
    if let Some(saved) = &controls.autopilot {
        let resolved = "resolve_controls resolves every autopilot body";
        let action = match &saved.action {
            SavedAutopilotAction::Stop => AutopilotAction::Stop,
            SavedAutopilotAction::Goto { .. } => AutopilotAction::Goto {
                target: goal.expect(resolved),
            },
            SavedAutopilotAction::MatchTarget { .. } => AutopilotAction::MatchTarget {
                target: goal.expect(resolved),
            },
            SavedAutopilotAction::GotoPos { position } => AutopilotAction::GotoPos {
                position: *position,
            },
            SavedAutopilotAction::Orbit { plan, .. } => AutopilotAction::Orbit {
                well: goal.expect(resolved),
                plan: *plan,
            },
            SavedAutopilotAction::MatchVelocity {
                velocity,
                facing,
                rcs,
            } => AutopilotAction::MatchVelocity {
                velocity: *velocity,
                facing: facing.map(|facing| Dir3::new(facing).expect("a saved facing is a unit")),
                rcs: *rcs,
            },
        };
        root.insert(Autopilot {
            action,
            phase: saved.phase,
            flip_marker_consumed: saved.flip_marker_consumed,
            detour: saved.detour,
        });
    }
    if let Some(waypoint) = &controls.waypoint {
        root.insert(Waypoint {
            target: waypoint.target.clone(),
            mark: waypoint.mark,
        });
    }
    let mut contacts = root
        .get_mut::<SensorContacts>()
        .expect("a player ship root carries its sensor contacts");
    for (target, lock) in [
        (travel, &controls.travel_lock),
        (combat, &controls.combat_lock),
    ] {
        if let (Some(target), Some(floor)) = (target, lock.as_ref().and_then(|lock| lock.floor)) {
            contacts.hold_floor(target, floor);
        }
    }
    root.insert((
        TravelLock(travel),
        CombatLock(combat),
        LockFocus {
            target: combat,
            seconds: controls.focus_seconds,
        },
        ComponentLock {
            section: component,
            mode: controls
                .component_lock
                .pinned_seconds
                .map_or(ComponentLockMode::Snap, |left| ComponentLockMode::Pinned {
                    until: now + left,
                }),
        },
    ));
    let [candidate, dwell_target] = radar.map(|body| body.map(|body| body.entity(spawned)));
    match &controls.radar {
        Some(saved) => {
            let resolved = "resolve_controls resolves every radar body";
            let body = |saved: &Option<SavedRadarBody>, live: Option<Entity>| match saved {
                Some(SavedRadarBody::Body(_)) => Some(live.expect(resolved)),
                // A handle no live body has, as the dead one has none.
                Some(SavedRadarBody::Gone) => Some(Entity::PLACEHOLDER),
                None => None,
            };
            world.entity_mut(player).insert(RadarState {
                engaged: saved.engaged,
                candidate: body(&saved.candidate, candidate),
                acquired: saved.acquired,
                dwell_target: body(&saved.dwell_target, dwell_target),
                dwell_secs: saved.dwell_secs,
                dwell_needed: saved.dwell_needed,
            });
        }
        None => {
            world.entity_mut(player).remove::<RadarState>();
        }
    }
    // After the autopilot: the path flies its leg.
    restore_flight_prediction(world, player, controls.prediction.as_ref());
    *world.resource_mut::<PresentationClock>() = controls.presentation;
    match &controls.telemetry {
        Some(numbers) => {
            world.entity_mut(player).insert(ManeuverTelemetry {
                goal: numbers.goal,
                goal_entity: tracked,
                park_point: numbers.park_point,
                distance: numbers.distance,
                closing_speed: numbers.closing_speed,
                braking: numbers.braking,
                brake_accel: numbers.brake_accel,
                flip_point: numbers.flip_point,
                seconds_to_flip: numbers.seconds_to_flip,
                eta: numbers.eta,
            });
        }
        None => {
            world.entity_mut(player).remove::<ManeuverTelemetry>();
        }
    }
    apply_shown(world, shown, spawned);
    // The saved run reported both locks: the Load fires no lock start.
    echo_restored_locks(world, player);
    info!("nova_world_base: the player's saved controls are back");
}
