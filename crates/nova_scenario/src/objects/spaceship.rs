//! The spaceship scenario object: which design it spawns, where that design
//! comes from, what the ship is permitted to do, and whether the player or the
//! AI flies it.
//!
//! [`SectionSource`] is the seam that lets an authored design reference the
//! shipped catalog by id or carry its own inline config;
//! [`ShipDesignSource`](crate::objects::ship_design::prelude::ShipDesignSource)
//! is the same seam one level up, over the whole design. Both carry a PATCH on
//! the prototype arm, because a reference that cannot be tuned forces an
//! author to inline the whole thing and lose the inheritance.
//!
//! Touch this module when changing how a ship is SPAWNED. What a ship IS lives
//! in [`ship_design`](crate::objects::ship_design).

use std::collections::BTreeMap;

use avian3d::{dynamics::rigid_body::mass_properties::MassPropertySystems, prelude::*};
use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_input::prelude::InputSource;
use nova_ship::prelude::*;

use crate::{
    lint::prelude::HullAdmissionType,
    loader::{freeze_orbit_echo, thaw_orbit_echo, FrozenOrbitEcho, LaunchAdmission},
    names::prelude::Names,
    objects::{
        ship_design::prelude::{
            resolve_ship_design, GameShipDesigns, ResolvedShipDesign, ShipDesign, ShipDesignSource,
            ShipLook,
        },
        station::{
            assign_station_post, on_station_neutralized_turn_derelict, prelude::GameStationDesigns,
        },
    },
};

/// The spaceship scenario object, its config and section sources, the player and AI controller
/// configs, and `SpaceshipPlugin`.
pub mod prelude {
    pub use super::{
        detection_fault, freeze_ship, patrol_stops_fault, spaceship_scenario_object, thaw_ship,
        AIControllerConfig, FrozenShip, PlayerControllerConfig, ResumedSpaceship,
        SectionDamageType, SectionId, SectionSource, SpaceshipConfig, SpaceshipController,
        SpaceshipDesign, SpaceshipPlugin, SpaceshipSectionConfig, SpaceshipSectionConfigPatch,
        SpaceshipSpawnPolicy,
    };
}

/// Who drives a spaceship scenario object: nobody, the [`PlayerControllerConfig`]
/// player, or an [`AIControllerConfig`] bot. Authored in [`SpaceshipConfig`] and
/// carried on the ship root; `insert_spaceship_sections` reads it at spawn to
/// wire input bindings or AI directives and to tag the player/AI marker.
#[derive(Component, Clone, Debug, Default, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SpaceshipController {
    /// Nobody drives this ship; it station-keeps with no bindings or AI.
    #[default]
    None,
    /// A human player drives this ship, with the given input/config.
    Player(PlayerControllerConfig),
    /// An AI bot drives this ship, with the given patrol/orbit/combat config.
    AI(AIControllerConfig),
}

/// Player-driver settings for a [`SpaceshipController::Player`] ship: its
/// per-section input bindings. Authored in the scenario RON and consumed at
/// spawn by `insert_spaceship_sections`, which inserts the derived components
/// on the ship root (see the per-field docs).
///
/// STRICT: an unknown key is a load error, not a key quietly dropped. A file
/// still carrying the removed `speed_cap:` is asking for a governor the flight
/// code no longer has; the author gets a refusal naming the key rather than a
/// run that flies uncapped without saying so.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct PlayerControllerConfig {
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    /// Per-section input bindings: the keys/buttons that drive each thruster,
    /// turret, torpedo, railgun or mining section, keyed by section id. Empty
    /// by default. Every mining section of the ship must have a non-empty
    /// entry; the lint and the spawn refuse a ship without one.
    ///
    /// [`InputSource`] rather than `bevy_enhanced_input`'s `Binding`: a
    /// section binds a modifier-free button and nothing else, and `Binding`
    /// carries three variants (`AnyKey`, `Custom`, `None`) that mean nothing
    /// in a file. The rig converts at spawn, so upstream's type lives inside
    /// rig construction and nowhere in the data model.
    ///
    /// Ordered, not hashed: this writes `input_mapping:` into the GENERATED
    /// `assets/base/**/*.content.nova`, and a hash-ordered map makes
    /// `content -- gen` produce a different file every run.
    pub input_mapping: BTreeMap<SectionId, Vec<InputSource>>,
    /// Generated station id to berth and dock at on spawn
    /// ([`StationBerthType::Start`]). `None` spawns undocked at `position`.
    #[reflect(ignore)]
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub docked_at: Option<GeneratedBodyId>,
}

/// AI-driver settings for a [`SpaceshipController::AI`] ship: its passive
/// routine (patrol or orbit), territorial leash, and arrival grace. Authored
/// in the scenario RON and consumed at spawn by
/// `insert_spaceship_sections`, which inserts the derived directive components
/// on the ship root (see the per-field docs).
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AIControllerConfig {
    /// Waypoint loop the ship patrols while nothing hostile is in detection
    /// range (world coordinates). Empty = no patrol assignment: the ship
    /// station-keeps instead.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub patrol: Vec<Meters3>,
    /// Seconds the ship station-keeps at each `patrol` waypoint on arrival
    /// before it flies the next leg, in waypoint order. Empty = no stops. A
    /// list of another length than `patrol`, or a stop that is negative or
    /// not finite, is a lint error and a spawn panic.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub patrol_stops: Vec<f32>,
    /// Gravity well to orbit while nothing hostile is in detection range.
    /// Takes precedence over `patrol` when both are set (passive fallback:
    /// orbit > patrol > idle). A target that matches no loaded well leaves
    /// the ship drifting until one loads. None = no orbit assignment.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    #[reflect(@Names::Object)]
    pub orbit: Option<WellTargetType>,
    /// Territorial tether radius: combat breaks off beyond
    /// this distance from the patrol centroid (or the spawn position when
    /// there is no route) and the ship returns to its routine. None = the
    /// ship chases freely. See `AILeash`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub leash: Option<Meters>,
    /// Arrival grace: the ship spawns on its passive routine and refuses to
    /// engage until this elapses - pair with a warning story beat so enemies
    /// ARRIVE instead of appearing hot. Being shot ends the grace immediately
    /// and permanently. Strict RON: `engage_delay: Some(8.0)`; omitted or
    /// non-positive values mean no grace.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub engage_delay: Option<f32>,
    /// Seconds of clear sight needed to detect a ship in engagement range.
    /// None = [`DEFAULT_DETECTION_SECONDS`]; zero = instant acquisition. Out of
    /// sight, suspicion drains at half the rate, and an alert at a fifth of it.
    /// An alerted ship, and one that is shot, detects at once.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub detection_seconds: Option<f32>,
    /// Hostile-detection range override: a passive ship leaves its routine
    /// for a hostile inside this range instead of the engine's 4 km default.
    /// Author it wide on a long-watch emplacement that must wake for targets
    /// parked outside everyone else's detection; short on a ship meant to
    /// ignore a nearby brawl. None = the default. See `AIEngageRange`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub engage_range: Option<Meters>,
    /// Sensor-reach override: how far this ship's scanner can hear anything at
    /// all, whatever the target returns. None = the engine's 20 km default.
    ///
    /// The OBSERVER's half of the lock model, and a hard ceiling over it: a
    /// target is seen inside `min(this, its own signature * sensitivity)`, so
    /// authoring this wide does not make a quiet target loud, and authoring it
    /// short blinds the ship to loud ones. `Some(0.0)` is a ship that sees
    /// nothing: a decoy, a drifting hulk, a derelict that must never react.
    /// The loss of the flight computer does not change it.
    ///
    /// Not `engage_range`, which is how far a ship will LEAVE ITS ROUTINE for
    /// something it can already see. This one decides whether it can see it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub sensor_range: Option<Meters>,
    /// Combat standoff override: the clearance this ship wants between its
    /// own hull and its target's while it fights, instead of the engine's
    /// 1 km default.
    ///
    /// A FACE distance. The preferred centre distance is this plus both
    /// ships' live hull radii, so the same authored number means the same
    /// thing whether the fight is two skiffs or two carriers - author what a
    /// player should SEE between the two skins.
    ///
    /// Unlike `engage_range`, zero is meaningful and is honoured:
    /// `Some(0.0)` is a ship that closes until the hulls meet, which is what
    /// a boarder or a rammer wants. None = the default. Not the distance the
    /// guns open at, which is the weapon's own reach, and not
    /// `arrival_standoff`, which is navigation. See `AIStandoffClearance`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub standoff_clearance: Option<Meters>,
    /// Point-defense range override: the guns hold fire until an inbound
    /// hostile torpedo is inside this range instead of the engine's 1.5 km
    /// default. Author it short to stage intercepts close-in; past the
    /// turret's ~1.8 km reach it just wastes the opening shots.
    /// None = the default. See `AIPointDefenseRange`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub pd_range: Option<Meters>,
    /// Patrol waypoint-arrival slack override on top of the autopilot's
    /// arrival standoff; the engine default is 250 m. Small = the ship
    /// presses in close to each waypoint before turning (a nav drill hugging
    /// its beacons). The gate is measured from the same centre of mass the
    /// leg parks, so the slack has only the arrival's own terminal drift left
    /// to cover - author small, not zero. None = the default. See
    /// `AIWaypointSlack`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub waypoint_slack: Option<Meters>,
    /// Avoidance margin override: the daylight this ship's autopilot wants
    /// between its own hull and a sized body's, instead of the engine's
    /// 200 m default. Applies to every GOTO/GotoPos leg this ship's
    /// autopilot flies - patrol legs and helm orders alike - not only the
    /// patrol routine.
    ///
    /// A FACE distance, like `standoff_clearance`: the ship's own live hull
    /// radius is counted on top, so the same authored number means the same
    /// visible gap whether the patrol is a skiff or a carrier. Author it
    /// small on a hull that should thread a belt it knows; author it wide to
    /// keep a capital's flank well off the rocks. None = the default.
    /// See `FlightAvoidMargin`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub avoid_margin: Option<Meters>,
    /// Whether this armed ship flies itself but never fights: it patrols,
    /// orbits, avoids and station-keeps exactly as any AI ship does, and never
    /// acquires a target or pulls a trigger. See `AINonCombatant`.
    ///
    /// An UNARMED AI ship gets this behavior automatically - a hauler with no
    /// mount cannot fight, so there is nothing to switch off. This field is for
    /// the armed hull that should not: a military escort holding formation
    /// through a scene it takes no part in.
    ///
    /// Not something to emulate with a long `engage_delay` or a tiny
    /// `engage_range`. Both are timers and distances that eventually expire or
    /// are crossed, so the ship opens fire in the middle of a beat that assumed
    /// it would not; this is a standing statement about the hull.
    ///
    /// For a ship the SCENARIO drives shot by shot, use
    /// `SpaceshipController::None` and the scripted helm and weapon actions
    /// instead. The two cover the whole space between them: this one flies
    /// itself and never shoots, that one does exactly and only what it is told.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_false"))]
    pub non_combatant: bool,
    /// Whether this ship's own judgement may INTERRUPT a scenario helm order,
    /// and on what signal.
    ///
    /// None - the default - means never: an order given to this ship owns its
    /// helm until the order completes, fails, or is cleared, and the ship is a
    /// reliable actor in a set piece. `OnHostileContact` or `OnDamage` make it
    /// a ship on a job that will defend itself: it drops the mission's helm
    /// while the signal holds, fights, then picks the same directive back up
    /// from where it left off.
    ///
    /// The policy lives on the SHIP, not on each order, so the same
    /// `MoveShipTo` means the same thing everywhere and the hull decides
    /// whether it is interruptible. See `AIOrderInterruption`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub order_interruption: Option<AIOrderInterruption>,
    /// Translation-arrival standoff override: the navigation MARGIN this
    /// ship's computer leaves between its own hull and a GOTO goal's surface,
    /// instead of the engine's 500 m default. Author it small (with a small
    /// `waypoint_slack`) on a ship that must visibly REACH its waypoints;
    /// `Some(0.0)` parks the hull's face on the mark. `None` = the default, the
    /// same meaning the field has on a `MoveShipTo`. See
    /// `FlightArrivalStandoff`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub arrival_standoff: Option<Meters>,
}

/// Seconds of clear sight that an AI ship needs to detect a hostile when its
/// config does not say.
pub const DEFAULT_DETECTION_SECONDS: f32 = 3.0;

/// A detection setting the scenario linter and the spawn path both refuse.
pub fn detection_fault(config: &AIControllerConfig) -> Option<String> {
    config
        .detection_seconds
        .filter(|seconds| !seconds.is_finite() || *seconds < 0.0)
        .map(|_| "detection_seconds must be finite and non-negative".to_string())
}

/// Why `config`'s patrol stops cannot be flown, or `None` when they can: the
/// list must be empty or name one stop per waypoint, and every stop must be a
/// finite non-negative number of seconds. The scenario lint and the spawn
/// share it.
pub fn patrol_stops_fault(config: &AIControllerConfig) -> Option<String> {
    let stops = &config.patrol_stops;
    if !stops.is_empty() && stops.len() != config.patrol.len() {
        return Some(format!(
            "{} patrol stop(s) for {} waypoint(s); give one stop per waypoint or none",
            stops.len(),
            config.patrol.len()
        ));
    }
    stops
        .iter()
        .find(|stop| !stop.is_finite() || **stop < 0.0)
        .map(|stop| format!("patrol stop {stop} s is not a finite non-negative duration"))
}

/// `skip_serializing_if` predicate for a `bool` that defaults to false, so an
/// ordinary combatant keeps the field out of its RON entirely.
#[cfg(feature = "serde")]
fn is_false(flag: &bool) -> bool {
    !*flag
}

/// A ship section's scenario-local id, used to key input bindings and address
/// the section from scenario scripts.
pub type SectionId = String;

/// Where a ship section's [`SectionConfig`] comes from, and what this
/// reference changes about it.
///
/// An `Inline` config is COMPLETE and takes no patch - there is no prototype
/// left to inherit from. A `Prototype` is looked up by id in the section
/// catalog ([`GameSections`]) and may tune the gameplay values that matter to
/// this one placement, which is what lets a design mount a shared engine at
/// ninety percent health instead of inlining the whole part.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
// Inline carries the full SectionConfig - hundreds of bytes (528 at the time
// of clippy's report) - next to Prototype's small id; boxing it (clippy's
// suggestion) cannot compile here because the enum derives Reflect and
// bevy_reflect 0.19 has no Reflect impl for Box<T>. This is spawn-time
// config data, not per-frame state, so the size stays.
#[expect(
    clippy::large_enum_variant,
    reason = "spawn-time config, and bevy_reflect 0.19 cannot box the variant"
)]
pub enum SectionSource {
    /// The full config, authored inline.
    Inline(SectionConfig),
    /// A reference to a catalog prototype by id, with this placement's own
    /// patch over it.
    Prototype {
        /// The catalog id, resolved against [`GameSections`].
        id: SectionId,
        /// What this placement changes about the prototype. All-inherit by
        /// default, which authored files omit entirely.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "SectionConfigPatch::is_empty")
        )]
        patch: SectionConfigPatch,
    },
}

impl SectionSource {
    /// A prototype reference with nothing patched - the common authored form.
    pub fn prototype(id: impl Into<SectionId>) -> Self {
        Self::Prototype {
            id: id.into(),
            patch: SectionConfigPatch::default(),
        }
    }

    /// The section config this source names: the inline one, or the catalog
    /// prototype's, UNPATCHED. `None` when a prototype id resolves to nothing -
    /// a mod overlay dropped it - and the caller decides what that miss means.
    ///
    /// Callers that want the finished section want
    /// [`resolve_ship_design`](crate::objects::ship_design::prelude::resolve_ship_design)
    /// instead: this is the lookup half, and the patch is still to come.
    ///
    /// `sections` is optional because a rig may hold no catalog at all: an
    /// editor document opened before the mods merged, or a test whose sections
    /// are all inline. Absent means no prototype resolves; an `Inline` source
    /// still answers, which is what keeps a self-contained design drawable
    /// without a catalog.
    pub fn resolve<'a>(&'a self, sections: Option<&'a GameSections>) -> Option<&'a SectionConfig> {
        match self {
            SectionSource::Inline(config) => Some(config),
            SectionSource::Prototype { id, .. } => sections?.get_section(id),
        }
    }

    /// What this reference changes about the config it resolves to. An inline
    /// config is already exactly what it says, so its patch is the empty one.
    pub fn patch(&self) -> &SectionConfigPatch {
        const EMPTY: &SectionConfigPatch = &SectionConfigPatch::EMPTY;
        match self {
            SectionSource::Inline(_) => EMPTY,
            SectionSource::Prototype { patch, .. } => patch,
        }
    }

    /// The catalog id this source is an instance of: the prototype's id, or the
    /// inline config's own. What an error names and what the editor's pipette
    /// arms - available without a catalog, which is why it is not
    /// [`resolve`](Self::resolve) plus a field read.
    pub fn prototype_id(&self) -> &str {
        match self {
            SectionSource::Inline(config) => &config.base.id,
            SectionSource::Prototype { id, .. } => id,
        }
    }
}

/// One entry in a design's authored section list: where a section sits on the
/// hull and where its config comes from.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SpaceshipSectionConfig {
    /// The section's design-local id (keys input bindings, scripts, patches).
    pub id: SectionId,
    /// The section's mount cell relative to the ship root, in BUILD-GRID
    /// cells - the one authored vector that is not a distance. A cell is one
    /// engine world unit, 10 m on a side, and sections stack by whole cells.
    pub position: Vec3,
    /// The section's rotation relative to the ship root.
    pub rotation: Quat,
    /// Where the section's config comes from - inline, or a catalog prototype
    /// referenced by id and patched.
    pub source: SectionSource,
}

/// What ONE spawn changes about ONE placed section of a prototype design.
///
/// Position and rotation live on [`SpaceshipSectionConfig`] rather than inside
/// the section config, so they are patched here and everything else through
/// the shared [`SectionConfigPatch`].
#[derive(Clone, Debug, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct SpaceshipSectionConfigPatch {
    /// Move the section to this mount cell.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub position: Option<Vec3>,
    /// Turn the section to this mount rotation.
    #[cfg_attr(feature = "serde", serde(skip_serializing_if = "Option::is_none"))]
    pub rotation: Option<Quat>,
    /// What this spawn changes about the section's config.
    #[cfg_attr(
        feature = "serde",
        serde(skip_serializing_if = "SectionConfigPatch::is_empty")
    )]
    pub config: SectionConfigPatch,
}

/// The design a spawned ship flies, carried on the ship root from
/// [`SpaceshipConfig::design`]. `insert_spaceship_sections` reads it on
/// `Add<SpaceshipRootMarker>`, resolves it against [`GameShipDesigns`] and
/// [`GameSections`], and spawns each resolved section as a child entity.
///
/// The spawn's own section patches ride INSIDE the source's `Prototype` arm,
/// so the root carries one component and the resolver reads one value - there
/// is no way to hand the design to a consumer and forget its patches.
#[derive(Component, Clone, Debug, Default, Deref, DerefMut, Reflect)]
pub struct SpaceshipDesign(pub ShipDesignSource);

/// The side and loot policy a ship was authored with, carried on the root
/// from the spawn bundle to `insert_spaceship_sections`, which applies and
/// removes it like [`ShipInventoryStock`].
///
/// A bundle cannot hold an optional component, and the controller marker's
/// requirement default (Player ships `Allegiance::Player`, AI ships
/// `Allegiance::Enemy`) only exists once the observer inserts that marker, so
/// the observer is the one place the authored override can land after it.
#[derive(Component, Clone, Debug, Default, Reflect)]
pub struct SpaceshipSpawnPolicy {
    /// [`SpaceshipConfig::allegiance`]: `Some` overrides the marker default.
    pub allegiance: Option<Allegiance>,
    /// [`SpaceshipConfig::lootable`]: `true` inserts [`LootableShipMarker`].
    pub lootable: bool,
    /// [`SpaceshipConfig::section_damage`]: what the section spawn leaves out
    /// or spawns hurt.
    pub section_damage: BTreeMap<SectionId, SectionDamageType>,
}

/// What a section of a spawned ship has been through before the ship appears.
#[derive(Clone, Copy, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SectionDamageType {
    /// The section spawns with this share of its full health, more than 0 and
    /// less than 1.
    Damaged {
        /// The share of its full health that is left.
        health: f32,
    },
    /// The section does not spawn. The ship's design keeps it, so the Hull
    /// pane lists it as lost and can rebuild it.
    Destroyed,
}

/// The scenario/modding RON surface for a spaceship object: WHICH design it
/// spawns, who drives it, which side it is on, and what it is permitted to do.
/// Passed to `spaceship_scenario_object` to build the ship-root bundle.
///
/// The split is the point: everything reusable lives in the
/// [`ShipDesign`](crate::objects::ship_design::prelude::ShipDesign) this
/// names, so eleven scenarios spawning the corvette reference one design
/// instead of carrying eleven copies of its section list.
#[derive(Clone, Debug, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SpaceshipConfig {
    /// The design: a catalog one by id (with this spawn's patches), or one
    /// authored inline.
    pub design: ShipDesignSource,
    /// What this spawn wears. Absent is the undressed hull, a valid look; a
    /// named style the catalog does not hold is refused at lint and load.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "ShipLook::is_bare")
    )]
    pub look: ShipLook,
    /// The damage the ship spawns with, by section id. Absent is an undamaged
    /// ship. Nothing breaks at the spawn: a destroyed section is never built,
    /// so it leaves no debris and fires no event.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub section_damage: BTreeMap<SectionId, SectionDamageType>,
    /// Who drives the ship: nobody, a player, or an AI bot.
    pub controller: SpaceshipController,
    /// Explicit initial motion in meters per second. Zero means an intentional
    /// stationary start, not immunity to gravity.
    pub initial_velocity: MetersPerSecond3,
    /// The spin the ship spawns with, in degrees per second about the world
    /// axes. Absent is no spin. A hull with no docking port and no live flight
    /// computer keeps it; a hull with a port settles, so it can be docked.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing_if = "is_no_spin"))]
    pub initial_spin_degrees: Vec3,
    /// Which side the ship fights for. `None` (the authored default - omit
    /// the field) keeps the controller marker's requirement default: Player
    /// ships read `Allegiance::Player`, AI ships `Allegiance::Enemy`.
    /// `Some(..)` overrides it - the authorable surface for NEUTRAL
    /// bystanders (a drifting hauler the AI must not shoot) or scripted
    /// exceptions. In strict RON the `Option` keeps its variant:
    /// `allegiance: Some(Neutral)`.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub allegiance: Option<Allegiance>,
    /// What this ship is PERMITTED to do: stop, goto, orbit, lock, RCS, point
    /// defence. Everything enabled is the default and is omitted from RON, and
    /// so is any field inside a non-default value that is still on.
    ///
    /// A spawn decision, not a design one and not a controller one: the same
    /// corvette is a cadet's locked-down trainer in one scenario and a full
    /// warship in the next, and losing its flight computer must not take its
    /// radar with it.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "ShipCapabilities::is_all_enabled")
    )]
    pub capabilities: ShipCapabilities,
    /// What the ship carries at spawn. Required in RON, so every authored ship
    /// states its stock: a zero quantity or a repeated item fails the parse
    /// (see [`ShipInventoryStock`]'s `Deserialize` impl). The design's hull
    /// sections set the hold ([`ResolvedShipDesign::cargo_capacity_g`]);
    /// lint refuses heavier stock and the spawn panics on it.
    pub inventory: ShipInventoryStock,
    /// Whether a docked ship may Take from this ship's inventory although it
    /// was never neutralized. Required in RON, so every authored ship states
    /// it; `true` inserts [`LootableShipMarker`] at spawn. With
    /// [`SpaceshipController::None`] the ship is a derelict: it also spawns
    /// with [`DerelictShipMarker`] and every section but its hull and docking
    /// ports inactive, so it can be towed, stripped and refurbished.
    pub lootable: bool,
    /// The credits the ship holds at spawn, as [`ShipCredits`]. Required in
    /// RON, so every authored ship states its balance; a derelict states 0.
    pub credits: u32,
}

#[cfg(feature = "serde")]
fn is_no_spin(spin: &Vec3) -> bool {
    *spin == Vec3::ZERO
}

/// Build the ship-root bundle from a [`SpaceshipConfig`]: the marker, type
/// name, controller, the hull reference the `insert_spaceship_sections`
/// observer resolves to spawn the section children and wire the driver at
/// spawn, and the [`SpaceshipSpawnPolicy`] that observer applies for the
/// authored allegiance and the lootable marker. No caller re-applies either.
///
/// The design's own components (collapse threshold, skin, style, the feedback
/// voice) are inserted by that observer rather than here: a `Prototype` design
/// is not known until the catalog is read, and the catalog is a resource only
/// a system can see.
///
/// # Panics
///
/// A Rust caller bypassing scenario lint supplied a non-finite initial velocity
/// or spin.
pub fn spaceship_scenario_object(config: SpaceshipConfig) -> impl Bundle {
    assert!(
        config.initial_spin_degrees.is_finite(),
        "spaceship_scenario_object: initial spin {:?} is not finite",
        config.initial_spin_degrees
    );
    assert!(
        config.initial_velocity.is_finite(),
        "spaceship_scenario_object: initial velocity {:?} is not finite",
        config.initial_velocity
    );
    trace!("spaceship_scenario_object: config {:?}", config);

    (
        SpaceshipRootMarker,
        EntityTypeName::new(SPACESHIP_TYPE_NAME),
        config.controller,
        SpaceshipDesign(config.design),
        ShipStyle {
            style: config.look.style,
            palette: config.look.palette,
        },
        config.capabilities,
        config.inventory,
        SpaceshipSpawnPolicy {
            allegiance: config.allegiance,
            lootable: config.lootable,
            section_damage: config.section_damage,
        },
        ShipCredits(config.credits),
        RigidBody::Dynamic,
        LinearVelocity(config.initial_velocity.to_engine()),
        AngularVelocity(config.initial_spin_degrees * (std::f32::consts::PI / 180.0)),
        // Physics advances Transform only on fixed ticks (64 Hz by default);
        // everything watched by the render-rate camera must interpolate between
        // them or it stair-steps. Invisible while the chase camera was bolted
        // rigidly to the ship (both stepped together), but the camera smoothing
        // from the flight-feel retune eases at render rate and exposed the
        // steps as twitch.
        TransformInterpolation,
    )
}

/// A ship's whole durable state while the sector that held it is frozen.
///
/// The ship thaws by spawning its ORIGINAL design again, so everything the
/// design derives - colliders, link points, the integrity graph, render
/// dressing - is built the way the first spawn built it. The record carries
/// only what the fight and the trade changed: which sections survive and
/// their state, the plates still bolted on, the hold, the salvage pool, the
/// balance, the pinned health, the dents, the outcome markers and the AI's
/// progress.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenShip {
    design: ShipDesignSource,
    look: ShipLook,
    controller: SpaceshipController,
    capabilities: ShipCapabilities,
    /// Absent on a ship spawned with no side, which thaws with none.
    allegiance: Option<Allegiance>,
    derelict: bool,
    lootable: bool,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    refurbished: bool,
    credits: u32,
    /// Absent on a ship that prices nothing: every ship but a generated
    /// trader.
    market: Option<TraderMarket>,
    /// Absent on a ship that is no station's worker.
    assignment: Option<StationAssignment>,
    /// Where the worker stands on its run; absent with the assignment.
    worker_run: Option<WorkerRunProgress>,
    /// The order outcomes the ship queued that the scenario layer had not
    /// drained yet; absent on a ship that never took a helm order.
    order_reports: Option<Vec<ShipOrderReport>>,
    /// The helm order the ship flies, with its latches, cursor, aim and leg;
    /// absent on a ship with no order or one saved elsewhere
    /// ([`FrozenHelmOrder`]).
    helm_order: Option<FrozenHelmOrder>,
    /// The ORBIT state the scenario layer last reported for the ship, with
    /// its lap progress; absent on a ship that orbits nothing.
    orbit_echo: Option<FrozenOrbitEcho>,
    /// The cruise speed cap the ship flies under, engine units per second;
    /// absent on a ship with none ([`FlightCruiseCap`]).
    cruise_cap: Option<f32>,
    /// Who last hit the ship and how long before the freeze; absent on a
    /// ship never hit, or hit by a ship that is gone.
    last_attacker: Option<FrozenLastAttacker>,
    /// Seconds since the player's last hit reached the ship, while its kill
    /// credit is fresh.
    kill_credit: Option<f32>,
    /// The root body's physics state past its pose and velocity.
    physics: FrozenPhysicsBody,
    state: FrozenShipState,
}

impl FrozenShip {
    /// Whether the hull was adopted in place and cannot be retired as temporary.
    pub fn refurbished(&self) -> bool {
        self.refurbished
    }

    /// Release a generated worker from its former station. Its faction side,
    /// hold, market and balance are the worker's own data, not the station's.
    pub fn leave_refurbished_station(&mut self, station: &GeneratedBodyId) {
        if !self
            .assignment
            .as_ref()
            .is_some_and(|job| &job.station == station)
        {
            return;
        }
        self.assignment = None;
        self.worker_run = None;
        self.helm_order = None;
        self.orbit_echo = None;
        self.state.ai = None;
    }

    /// Whether the hull froze dead: spawned derelict, or turned derelict.
    pub fn is_derelict(&self) -> bool {
        self.derelict
    }

    /// What the ship prices by, for a generated trader; `None` on every
    /// other ship.
    pub fn market(&self) -> Option<&TraderMarket> {
        self.market.as_ref()
    }

    /// The side the ship froze on; `None` on a root that carried none.
    pub fn allegiance(&self) -> Option<Allegiance> {
        self.allegiance
    }

    /// The station the ship works for and its run, for a station worker;
    /// `None` on every other ship.
    pub fn assignment(&self) -> Option<&StationAssignment> {
        self.assignment.as_ref()
    }

    /// The station worker's assignment, to change: an owned station's
    /// ledger moves its frozen worker to another job or station. `None` on
    /// every other ship.
    pub fn assignment_mut(&mut self) -> Option<&mut StationAssignment> {
        self.assignment.as_mut()
    }

    /// Where the station worker stands on its run; `None` on every other
    /// ship.
    pub fn worker_run(&self) -> Option<&WorkerRunProgress> {
        self.worker_run.as_ref()
    }

    /// # Errors
    ///
    /// A helm record no session wrote: a helm order
    /// [`FrozenHelmOrder::validate`] refuses, or a cruise cap that is not a
    /// finite speed above zero.
    pub fn validate_helm(&self) -> Result<(), String> {
        if let Some(order) = &self.helm_order {
            order.validate()?;
        }
        match self.cruise_cap {
            Some(cap) if !(cap.is_finite() && cap > 0.0) => Err(format!(
                "a cruise cap of {cap} is no finite speed above zero"
            )),
            _ => Ok(()),
        }
    }

    /// Delta-v spent in the RCS magazine the ship froze with, engine units
    /// per second. The save checks it against the hull's own capacity.
    #[must_use]
    pub fn rcs_spent(&self) -> f32 {
        self.state.rcs.spent
    }

    /// Seconds since the last nonzero RCS command the ship froze with.
    #[must_use]
    pub fn rcs_idle(&self) -> f32 {
        self.state.rcs.idle
    }

    /// The RCS command the ship froze holding; `None` on a root that never
    /// held one.
    #[must_use]
    pub fn rcs_intent(&self) -> Option<Vec3> {
        self.state.rcs.intent
    }

    /// Whether the root froze with [`NeutralizedMarker`].
    #[must_use]
    pub fn is_neutralized(&self) -> bool {
        self.state.neutralized
    }

    /// The neutralized brake state the root froze with; `None` on a root
    /// the brake never touched.
    #[must_use]
    pub fn brake(&self) -> Option<NeutralizedBrakeType> {
        self.state.brake
    }
}

/// The part of a [`FrozenShip`] the section spawn applies over the fresh
/// design.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
struct FrozenShipState {
    /// Surviving sections by section id. A design section missing here was
    /// destroyed and is not spawned again.
    sections: BTreeMap<String, FrozenSection>,
    inventory: ShipInventory,
    /// The parts its lost sections left, waiting for the hull's payout.
    salvage: ShipSalvage,
    /// Whether its neutralize payout already ran ([`SalvageReleasedMarker`]).
    salvage_released: bool,
    /// The root's pinned pool. Absent when the ship froze before its first
    /// aggregation, which then pins it from the sections as it would have.
    health: Option<Health>,
    marks: DamageMarks,
    neutralized: bool,
    defeated: bool,
    was_armed: bool,
    /// Read from a v0.19.0 save and ignored: the flight computer no longer
    /// decides neutralization. TODO: remove it with the next bump of the save
    /// schema tag, which refuses the saves that hold it.
    #[cfg_attr(feature = "serde", serde(default, skip_serializing))]
    #[expect(dead_code, reason = "only accepts the field of a released save")]
    had_flight_computer: bool,
    had_thruster: bool,
    ai: Option<FrozenAI>,
    /// The RCS magazine the root froze with.
    rcs: FrozenRcs,
    /// The root's neutralized brake, as `nova_ship`'s own observer left it;
    /// `None` on a root the brake never touches (the player's, a station's).
    brake: Option<NeutralizedBrakeType>,
    /// The repair jobs running at the freeze, plate jobs keyed by section
    /// id. Required like every field: a save of another catalog, v0.18.0
    /// included, is refused at its header before this is read.
    repairs: Vec<SavedRepairJob>,
    /// The rescue call running at the freeze, required like `repairs`.
    rescue: Option<ShipRescueCall>,
    /// The craft queue at the freeze, required like `repairs`.
    craft: Option<ShipCraftQueue>,
    /// The consumable effect running at the freeze, by item, required like
    /// `craft`.
    consumable: Option<ShipConsumableEffect>,
}

/// The RCS magazine a ship root froze with: delta-v spent, seconds idle and
/// the push of the last fixed tick, engine units and seconds. The magazine's
/// capacity is not saved: a thaw
/// computes it fresh from the resolved design's section count, so a design
/// change between freeze and thaw changes the ceiling, not the fill.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
struct FrozenRcs {
    /// Delta-v spent, engine units per second.
    spent: f32,
    /// Seconds since the last nonzero RCS command.
    idle: f32,
    /// [`RcsBudget::applied`]: the share of a full push the last fixed tick
    /// delivered. The hiss eases toward it on every frame, the paused frames
    /// of a Load before its first tick included; a thaw that zeroed it
    /// silenced a ship that froze mid-push.
    applied: f32,
    /// The held [`RcsIntent`]: the player's decays from it, and an
    /// autopilot leg's stays after the leg ends; `None` on a root that never
    /// held one.
    intent: Option<Vec3>,
    /// The RCS hiss intensity; `None` while the RCS never pushed
    /// ([`frozen_hum`]).
    hum: Option<f32>,
}

impl FrozenShip {
    /// Every item id the ship names: its hold's stacks, its salvage pool,
    /// what each surviving section holds (see [`FrozenSection::item_ids`]),
    /// its craft queue's accepted terms and held inputs
    /// ([`ShipCraftQueue::item_ids`]), which its tick adds to the hold, and
    /// its market's targets, which the thaw restock and pricing look up.
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> {
        self.state
            .inventory
            .stacks()
            .chain(self.state.salvage.stacks())
            .map(|(item, _)| item)
            .chain(
                self.state
                    .sections
                    .values()
                    .flat_map(FrozenSection::item_ids),
            )
            .chain(
                self.craft_queue()
                    .into_iter()
                    .flat_map(ShipCraftQueue::item_ids),
            )
            .chain(self.market.iter().flat_map(|market| market.target.keys()))
    }

    /// Whether section `section` survived to freeze: whether it still has a
    /// state entry a thaw would spawn.
    #[must_use]
    pub fn has_section(&self, section: &str) -> bool {
        self.state.sections.contains_key(section)
    }

    /// The saved hold, with its original capacity and stack counts.
    #[must_use]
    pub fn inventory(&self) -> &ShipInventory {
        &self.state.inventory
    }

    /// Each canister waiting on one of the hull's intakes.
    pub fn ejection_canisters(&self) -> impl Iterator<Item = &CargoCanister> {
        self.state
            .sections
            .values()
            .flat_map(FrozenSection::ejection_canisters)
    }

    /// The hold and the balance the ship froze with, to change: an owned
    /// station's ledger settles them while the station stands frozen.
    pub fn books_mut(&mut self) -> (&mut ShipInventory, &mut u32) {
        (&mut self.state.inventory, &mut self.credits)
    }

    /// The balance the ship froze with.
    #[must_use]
    pub fn credits(&self) -> u32 {
        self.credits
    }

    /// The design the ship froze with.
    #[must_use]
    pub fn design(&self) -> &ShipDesignSource {
        &self.design
    }

    /// The look the ship froze wearing.
    #[must_use]
    pub fn look(&self) -> &ShipLook {
        &self.look
    }

    /// The repair jobs the ship froze with, as the save checks their
    /// sections against the design and the surviving sections.
    #[must_use]
    pub fn repair_jobs(&self) -> &[SavedRepairJob] {
        &self.state.repairs
    }

    /// The rescue call the ship froze with, as the save checks its chain
    /// against the design.
    #[must_use]
    pub fn rescue_call(&self) -> Option<&ShipRescueCall> {
        self.state.rescue.as_ref()
    }

    /// The craft queue the ship froze with, as the save checks it against
    /// the catalog.
    #[must_use]
    pub fn craft_queue(&self) -> Option<&ShipCraftQueue> {
        self.state.craft.as_ref()
    }

    /// The consumable effect the ship froze with, as the save checks its
    /// item against the catalog.
    #[must_use]
    pub fn consumable_effect(&self) -> Option<&ShipConsumableEffect> {
        self.state.consumable.as_ref()
    }

    /// This record as a parked hull keeps it: nobody drives it, it is
    /// Neutral, every capability is off, it is neither derelict nor
    /// lootable, and it has no AI progress. Its sections, hold, balance,
    /// jobs, damage and outcome markers stay: a Switch parks a hull in
    /// place, all of it.
    #[must_use]
    pub(crate) fn parked(self) -> Self {
        Self {
            controller: SpaceshipController::None,
            capabilities: parked_capabilities(),
            allegiance: Some(Allegiance::Neutral),
            derelict: false,
            lootable: false,
            // Nobody flies a parked hull.
            helm_order: None,
            orbit_echo: None,
            cruise_cap: None,
            state: FrozenShipState {
                ai: None,
                ..self.state
            },
            ..self
        }
    }

    /// This record as an escort the player owns keeps it: driven by
    /// `controller`, on the player's side, every capability on, off any
    /// station's roster (no assignment) and pricing nothing (no market).
    /// Its sections, hold, balance, damage and outcome markers stay; its AI
    /// progress goes with the old driver.
    #[must_use]
    pub(crate) fn owned(self, controller: SpaceshipController) -> Self {
        Self {
            market: None,
            assignment: None,
            worker_run: None,
            ..self.hired(controller)
        }
    }

    /// This station worker's record as a hired escort keeps it: as
    /// [`FrozenShip::owned`], but still on its station's roster and its
    /// civilization's market, so it flies its run again when the hire ends.
    #[must_use]
    pub(crate) fn hired(self, controller: SpaceshipController) -> Self {
        Self {
            controller,
            capabilities: ShipCapabilities::default(),
            allegiance: Some(Allegiance::Player),
            // The old driver's order goes with it.
            helm_order: None,
            orbit_echo: None,
            cruise_cap: None,
            state: FrozenShipState {
                ai: None,
                ..self.state
            },
            ..self
        }
    }
}

/// What a parked hull is permitted to do: nothing.
pub(crate) fn parked_capabilities() -> ShipCapabilities {
    ShipCapabilities {
        stop_enabled: false,
        goto_enabled: false,
        orbit_enabled: false,
        lock_enabled: false,
        rcs_enabled: false,
        point_defense_enabled: false,
        dock_enabled: false,
    }
}

/// The ship a scenario's spawn of [`ResumedSpaceship::id`] thaws instead of
/// building it fresh from the authored config: a saved world's player.
///
/// Inserted by the code that loads a save, before the scenario that spawns
/// the id loads; the spawn takes it. The authored object still decides the
/// id and that the ship is addressable; the record decides everything
/// [`thaw_ship`] restores, and the name, pose and motion here replace the
/// authored ones.
#[derive(Resource, Debug)]
pub struct ResumedSpaceship {
    /// The scenario object id whose spawn takes this record.
    pub id: EntityId,
    /// The name the ship shows, which replaces the authored one: a Switch
    /// moves the player into a hull of another name.
    pub name: String,
    /// Where the ship stood, in engine units, from its physics pose.
    pub transform: Transform,
    /// Its linear and angular velocity, in engine units.
    pub motion: (Vec3, Vec3),
    /// The ship itself.
    pub ship: FrozenShip,
    /// The escorts the ship's spawn thaws beside it, following it.
    pub fleet: Vec<crate::objects::fleet::FleetEscort>,
    /// What the ship returns to when the player leaves it.
    pub terms: crate::objects::switch::FlownTermsType,
}

/// Carries a thawing ship's record onto its root in the bundle that adds
/// [`SpaceshipRootMarker`], for `insert_spaceship_sections` to take.
#[derive(Component)]
struct ThawingShip(Option<FrozenShipState>);

/// Freeze a scenario ship: its design, its driver and side, and the state
/// [`FrozenShip`] lists.
///
/// # Errors
///
/// [`UnsettledBody`] while its structure is collapsing, being destroyed or
/// mid-sever, or while a section or plate is mid-destruction.
///
/// # Panics
///
/// On an entity that is not a ship root with an authored design, and on a
/// section with no section id: neither could be spawned again.
pub fn freeze_ship(world: &World, ship: Entity) -> Result<FrozenShip, UnsettledBody> {
    let root = world.entity(ship);
    let Some(design) = root.get::<SpaceshipDesign>() else {
        panic!("freeze_ship: {ship} is not a ship root with an authored design");
    };
    if let Some(unsettled) = unsettled_structure(world, ship) {
        return Err(unsettled);
    }
    let mut sections = BTreeMap::new();
    for child in root.get::<Children>().into_iter().flatten() {
        if !world.entity(*child).contains::<SectionMarker>() {
            continue;
        }
        let Some(id) = world.get::<EntityId>(*child) else {
            panic!("freeze_ship: ship {ship} has section {child} with no section id");
        };
        sections.insert(id.0.clone(), freeze_section(world, *child)?);
    }
    let required = |name: &str| -> ! {
        panic!("freeze_ship: ship {ship} has no {name}, which every scenario ship carries")
    };
    let mut controller = root
        .get::<SpaceshipController>()
        .cloned()
        .unwrap_or_else(|| required("SpaceshipController"));
    // A rebind writes the live section's binding, not the authored table the
    // spawn read, so the record reads every surviving section's binding back,
    // and keeps the table's entry for a design section the ship has lost so a
    // rebuild after the reload gets its key back.
    if let SpaceshipController::Player(config) = &mut controller {
        config.input_mapping = live_input_mapping(world, ship, &config.input_mapping);
    }
    let look = root
        .get::<ShipStyle>()
        .map(|worn| ShipLook {
            style: worn.style.clone(),
            palette: worn.palette.clone(),
        })
        .unwrap_or_else(|| required("ShipStyle"));
    Ok(FrozenShip {
        design: design.0.clone(),
        look,
        controller,
        capabilities: root
            .get::<ShipCapabilities>()
            .cloned()
            .unwrap_or_else(|| required("ShipCapabilities")),
        allegiance: root.get::<Allegiance>().copied(),
        derelict: root.contains::<DerelictShipMarker>(),
        lootable: root.contains::<LootableShipMarker>(),
        refurbished: root.contains::<RefurbishedHullMarker>(),
        credits: root
            .get::<ShipCredits>()
            .unwrap_or_else(|| required("ShipCredits"))
            .0,
        market: root.get::<TraderMarket>().cloned(),
        assignment: root.get::<StationAssignment>().cloned(),
        worker_run: root
            .get::<StationAssignment>()
            .and(root.get::<WorkerRunProgress>())
            .copied(),
        order_reports: root
            .get::<ShipOrderReports>()
            .map(|reports| reports.0.clone()),
        helm_order: FrozenHelmOrder::freeze(world, ship)?,
        orbit_echo: freeze_orbit_echo(world, ship),
        cruise_cap: root.get::<FlightCruiseCap>().map(|cap| cap.0),
        last_attacker: freeze_last_attacker(world, ship),
        kill_credit: freeze_kill_credit(world, ship),
        physics: FrozenPhysicsBody::of(root).unwrap_or_else(|| required("RigidBody")),
        state: FrozenShipState {
            sections,
            inventory: root
                .get::<ShipInventory>()
                .cloned()
                .unwrap_or_else(|| required("ShipInventory")),
            salvage: root
                .get::<ShipSalvage>()
                .cloned()
                .unwrap_or_else(|| required("ShipSalvage")),
            salvage_released: root.contains::<SalvageReleasedMarker>(),
            health: root.get::<Health>().cloned(),
            marks: root
                .get::<DamageMarks>()
                .cloned()
                .unwrap_or_else(|| required("DamageMarks")),
            neutralized: root.contains::<NeutralizedMarker>(),
            defeated: root.contains::<DefeatedMarker>(),
            was_armed: root.contains::<WasArmedCombatant>(),
            had_flight_computer: false,
            had_thruster: root.contains::<HadThruster>(),
            ai: freeze_ai(world, ship),
            rcs: {
                let rcs = root
                    .get::<RcsBudget>()
                    .unwrap_or_else(|| required("RcsBudget"));
                FrozenRcs {
                    spent: rcs.spent,
                    idle: rcs.idle,
                    applied: rcs.applied,
                    intent: root.get::<RcsIntent>().map(|intent| intent.0),
                    hum: frozen_hum(world, ship),
                }
            },
            brake: root.get::<NeutralizedBrakeType>().copied(),
            repairs: root
                .get::<ShipRepairJobs>()
                .into_iter()
                .flat_map(|jobs| &jobs.0)
                .filter_map(|job| {
                    SavedRepairJob::save(job, |section| world.get::<EntityId>(section).is_some())
                })
                .collect(),
            rescue: root.get::<ShipRescueCall>().cloned(),
            craft: root.get::<ShipCraftQueue>().cloned(),
            consumable: root.get::<ShipConsumableEffect>().cloned(),
        },
    })
}

/// The per-section bindings a player ship flies with now, keyed by section id:
/// the table `insert_spaceship_sections` would spawn the same bindings from.
/// A design section with no live entity keeps its entry from `saved`, the
/// table the root carries, see [`keep_lost_bindings`].
fn live_input_mapping(
    world: &World,
    ship: Entity,
    saved: &BTreeMap<SectionId, Vec<InputSource>>,
) -> BTreeMap<SectionId, Vec<InputSource>> {
    let mut mapping = BTreeMap::new();
    let mut live = std::collections::BTreeSet::new();
    for child in world.entity(ship).get::<Children>().into_iter().flatten() {
        let section = world.entity(*child);
        let Some(id) = section.get::<EntityId>() else {
            continue;
        };
        live.insert(id.0.clone());
        if let Some(bindings) = section_bindings(section) {
            mapping.insert(id.0.clone(), bindings.to_vec());
        }
    }
    let design = world.get::<ShipDesignSections>(ship);
    keep_lost_bindings(
        mapping,
        &live,
        design
            .into_iter()
            .flat_map(|design| design.0.iter().map(|section| section.id.as_str())),
        saved,
    )
}

/// The five player binding components a section may carry, one per bindable
/// kind.
type SectionBindingQuery = (
    Option<&'static SpaceshipThrusterInputBinding>,
    Option<&'static SpaceshipTurretInputBinding>,
    Option<&'static SpaceshipTorpedoInputBinding>,
    Option<&'static SpaceshipRailgunInputBinding>,
    Option<&'static SpaceshipMiningInputBinding>,
);

/// A live section's player binding, whichever bindable kind it is.
fn section_bindings(section: EntityRef<'_>) -> Option<&[InputSource]> {
    first_binding((
        section.get::<SpaceshipThrusterInputBinding>(),
        section.get::<SpaceshipTurretInputBinding>(),
        section.get::<SpaceshipTorpedoInputBinding>(),
        section.get::<SpaceshipRailgunInputBinding>(),
        section.get::<SpaceshipMiningInputBinding>(),
    ))
}

/// The one binding a section carries out of the five kinds' components.
fn first_binding<'a>(
    (thruster, turret, torpedo, railgun, mining): (
        Option<&'a SpaceshipThrusterInputBinding>,
        Option<&'a SpaceshipTurretInputBinding>,
        Option<&'a SpaceshipTorpedoInputBinding>,
        Option<&'a SpaceshipRailgunInputBinding>,
        Option<&'a SpaceshipMiningInputBinding>,
    ),
) -> Option<&'a [InputSource]> {
    thruster
        .map(|binding| binding.0.as_slice())
        .or_else(|| turret.map(|binding| binding.0.as_slice()))
        .or_else(|| torpedo.map(|binding| binding.0.as_slice()))
        .or_else(|| railgun.map(|binding| binding.0.as_slice()))
        .or_else(|| mining.map(|binding| binding.0.as_slice()))
}

/// `live` bindings plus the `saved` entry of every `design` section id that
/// is not in `live_ids`: a lost section's key survives the save, so the
/// rebuild that brings the section back binds it the way it was.
fn keep_lost_bindings<'a>(
    mut mapping: BTreeMap<SectionId, Vec<InputSource>>,
    live_ids: &std::collections::BTreeSet<SectionId>,
    design: impl IntoIterator<Item = &'a str>,
    saved: &BTreeMap<SectionId, Vec<InputSource>>,
) -> BTreeMap<SectionId, Vec<InputSource>> {
    for id in design {
        if live_ids.contains(id) {
            continue;
        }
        if let Some(bindings) = saved.get(id) {
            mapping.insert(id.to_string(), bindings.clone());
        }
    }
    mapping
}

/// Write a player section's binding into its ship's controller table as the
/// section leaves the world, so a rebind made before the loss is the key a
/// save keeps and a rebuild restores. A section its ship's design no longer
/// holds (a Hull pane delete took it out first) keeps no binding.
fn remember_lost_section_binding(
    remove: On<Remove<SectionMarker>>,
    q_section: Query<(&ChildOf, &EntityId, SectionBindingQuery)>,
    mut q_controller: Query<(&mut SpaceshipController, Option<&ShipDesignSections>)>,
) {
    let Ok((parent, id, bindings)) = q_section.get(remove.entity) else {
        return;
    };
    let Some(bindings) = first_binding(bindings) else {
        return;
    };
    let Ok((mut controller, design)) = q_controller.get_mut(parent.0) else {
        return;
    };
    if design.is_some_and(|design| design.get(&id.0).is_none()) {
        return;
    }
    let SpaceshipController::Player(config) = controller.as_mut() else {
        return;
    };
    if config.input_mapping.get(&id.0).map(Vec::as_slice) != Some(bindings) {
        config.input_mapping.insert(id.0.clone(), bindings.to_vec());
    }
}

/// Rebuild a frozen ship on `entity`, which the caller spawned with its pose,
/// identity and parent.
///
/// The original design spawns through the same section spawn every scenario
/// ship takes, which skips the destroyed sections, applies each survivor's
/// frozen state in the batch that builds it, and lays the record over the
/// fresh root. The caller inserts the velocity after this. The root's
/// `Position` and `Rotation` are the caller's `Transform` bit for bit
/// ([`FrozenPhysicsBody::thaw`]).
pub fn thaw_ship(entity: &mut EntityCommands, frozen: FrozenShip) {
    let FrozenShip {
        design,
        look,
        controller,
        capabilities,
        allegiance,
        derelict,
        lootable,
        refurbished,
        credits,
        market,
        assignment,
        worker_run,
        order_reports,
        helm_order,
        orbit_echo,
        cruise_cap,
        last_attacker,
        kill_credit,
        physics,
        state,
    } = frozen;
    if refurbished {
        entity.insert(RefurbishedHullMarker);
    }
    if let Some(market) = market {
        entity.insert(market);
    }
    if let Some(assignment) = assignment {
        entity.insert(assignment);
    }
    if let Some(progress) = worker_run {
        entity.insert(progress);
    }
    if let Some(reports) = order_reports {
        entity.insert(ShipOrderReports(reports));
    }
    if let Some(order) = helm_order {
        order.thaw(entity);
    }
    if let Some(echo) = orbit_echo {
        thaw_orbit_echo(entity, echo);
    }
    if let Some(cap) = cruise_cap {
        entity.insert(FlightCruiseCap(cap));
    }
    if let Some(last) = last_attacker {
        thaw_last_attacker(entity, last);
    }
    if let Some(seconds_ago) = kill_credit {
        thaw_kill_credit(entity, seconds_ago);
    }
    // Before the root marker: the section spawn reads it to spawn a
    // derelict's systems inactive.
    if derelict {
        entity.insert(DerelictShipMarker);
    }
    entity.insert((
        spaceship_scenario_object(SpaceshipConfig {
            design,
            look,
            // The frozen sections carry their own damage.
            section_damage: BTreeMap::new(),
            controller,
            initial_spin_degrees: Vec3::ZERO,
            initial_velocity: MetersPerSecond3::ZERO,
            allegiance,
            capabilities,
            inventory: ShipInventoryStock::default(),
            lootable,
            credits,
        }),
        ThawingShip(Some(state)),
    ));
    entity.queue(physics.thaw());
}

/// Spawns spaceship scenario objects: resolves each ship's hull and section
/// list into child section entities and wires the player/AI controller.
/// Adds the `Add<SpaceshipRootMarker>` section-insert observer, seeds empty
/// [`GameSections`], [`GameShipDesigns`], and [`GameItems`] catalogs, and
/// registers the section-modification components and their apply-on-add
/// observers.
pub struct SpaceshipPlugin;

impl Plugin for SpaceshipPlugin {
    fn build(&self, app: &mut App) {
        trace!("SpaceshipPlugin: build");

        // `insert_spaceship_sections` reads `GameSections`, `GameShipDesigns`,
        // and `GameItems`, so the plugin self-provides empty defaults for all
        // three: production and the editor replace them with the merged
        // catalogs, and Inline-only spawns with empty stock (examples,
        // previews) then need no catalog wiring. Nonempty stock still needs
        // the merged item catalog; an unknown item panics at spawn.
        app.init_resource::<GameSections>();
        app.init_resource::<GameShipDesigns>();
        app.init_resource::<GameItems>();
        // The station spawn reads the station catalog the same way.
        app.init_resource::<GameStationDesigns>();
        // The post derivation reads the gravity tunables; the gravity plugin
        // owns the same resource and init_resource is idempotent.
        app.init_resource::<GravitySettings>();
        app.register_type::<OwnedStationMarker>();
        app.register_type::<nova_gameplay::prelude::StationPriceMultiplier>();
        // A station's post, from its first real avian pose and weighing:
        // after avian weighs the body for its colliders in the step's
        // prepare, so the post holds its real centre of mass. The post lands
        // through commands and the keeper reads it next tick.
        app.add_systems(
            FixedPostUpdate,
            assign_station_post
                .in_set(PhysicsSystems::Prepare)
                .after(MassPropertySystems::UpdateComputedMassProperties),
        );

        app.add_observer(insert_spaceship_sections);
        app.add_observer(rebuild_design_section);
        app.add_observer(add_design_section);
        app.add_observer(remove_design_section);
        app.add_observer(remove_lost_design_section);
        app.add_observer(remember_lost_section_binding);
        app.add_observer(on_station_neutralized_turn_derelict);
    }
}

/// Whether a section of `kind` stays live on a derelict: its structure, so it
/// can be hit and carved, and its docking ports, so it can be docked with.
/// Every system it could run is inactive. The spawn of a derelict and the
/// turn of a living station into a dead one both read this.
pub(crate) fn derelict_keeps_live(kind: &SectionKind) -> bool {
    matches!(kind, SectionKind::Hull(_) | SectionKind::Docking(_))
}

/// Spawn one design section under `parent`: its identity and pose, its body
/// (inactive on a derelict unless it is structure or a port), the player's
/// binding for it from `controller`, and `frozen` state over the fresh one.
///
/// The one per-section spawn: the ship spawn runs it for every design section
/// and a rebuild runs it for the one it puts back, so a rebuilt section is
/// built exactly as the first spawn built it. The integrity graph rebuilds
/// from the new section's link points on the next update.
///
/// # Panics
///
/// On a player mining section with no binding, or one whose key another
/// emitter in `mining_sources` already holds: the lint refuses both first.
pub(crate) fn spawn_design_section(
    parent: &mut ChildSpawnerCommands,
    section: &DesignSection,
    controller_config: &SpaceshipController,
    derelict: bool,
    mining_sources: &mut Vec<(InputSource, String)>,
    frozen: Option<FrozenSection>,
) -> Entity {
    let config = &section.config;
    let mut section_entity = parent.spawn((
        EntityId::new(section.id.clone()),
        Transform::from_translation(section.position).with_rotation(section.rotation),
    ));

    // Inactive before any tick can fire or thrust it.
    let dormant = derelict && !derelict_keeps_live(&config.kind);
    section_body(&mut section_entity, config, dormant);
    if dormant {
        section_entity.insert(DerelictDormantMarker);
    }

    match &config.kind {
        SectionKind::Hull(_)
        | SectionKind::Controller(_)
        | SectionKind::Docking(_)
        | SectionKind::CargoIntake(_) => {}
        SectionKind::Thruster(_) => match controller_config {
            SpaceshipController::None => {}
            SpaceshipController::Player(config) => {
                if let Some(bindings) = config.input_mapping.get(&section.id) {
                    section_entity.insert(SpaceshipThrusterInputBinding(bindings.clone()));
                };
            }
            SpaceshipController::AI(_) => {}
        },
        SectionKind::Turret(_) => match controller_config {
            SpaceshipController::None => {}
            SpaceshipController::Player(config) => {
                if let Some(bindings) = config.input_mapping.get(&section.id) {
                    section_entity.insert(SpaceshipTurretInputBinding(bindings.clone()));
                }
            }
            SpaceshipController::AI(_) => {}
        },
        SectionKind::Torpedo(_) => match controller_config {
            SpaceshipController::None => {}
            SpaceshipController::Player(config) => {
                if let Some(bindings) = config.input_mapping.get(&section.id) {
                    section_entity.insert(SpaceshipTorpedoInputBinding(bindings.clone()));
                }
            }
            SpaceshipController::AI(_) => {}
        },
        // Each emitter deploys on its own key. A player emitter without
        // one could never be used; the lint refuses it first.
        SectionKind::Mining(_) => match controller_config {
            SpaceshipController::None => {}
            SpaceshipController::Player(config) => {
                let bindings = match config.input_mapping.get(&section.id) {
                    Some(bindings) if !bindings.is_empty() => bindings,
                    _ => panic!(
                        "spaceship: player mining section '{}' has no \
                             input_mapping entry",
                        section.id
                    ),
                };
                for &source in bindings {
                    if let Some((_, other)) =
                        mining_sources.iter().find(|(taken, _)| *taken == source)
                    {
                        panic!(
                            "spaceship: player mining sections '{other}' and '{}' \
                                 share {}",
                            section.id,
                            source.label()
                        );
                    }
                    mining_sources.push((source, section.id.clone()));
                }
                section_entity.insert(SpaceshipMiningInputBinding(bindings.clone()));
            }
            SpaceshipController::AI(_) => {}
        },
        SectionKind::Railgun(_) => match controller_config {
            SpaceshipController::None => {}
            SpaceshipController::Player(config) => {
                if let Some(bindings) = config.input_mapping.get(&section.id) {
                    section_entity.insert(SpaceshipRailgunInputBinding(bindings.clone()));
                }
            }
            SpaceshipController::AI(_) => {}
        },
    }
    // Last, so the frozen state overrides the fresh one the kind
    // bundle seeded.
    if let Some(frozen) = frozen {
        thaw_section(&mut section_entity, frozen);
    }
    section_entity.id()
}

/// Spawn a lost design section of a ship again, at full health, as a Hull
/// pane rebuild asks once the rebuild rule took its recipe. The section is
/// built by [`spawn_design_section`] with the binding the ship's controller
/// table keeps for it.
///
/// # Panics
///
/// On a request for a root with no [`ShipDesignSections`], an id its design
/// lacks, or a section that is still live: the pane plans a rebuild only for a
/// lost section of the player's authored ship.
fn rebuild_design_section(
    request: On<SectionRebuildRequest>,
    mut commands: Commands,
    q_ship: Query<
        (
            &ShipDesignSections,
            &SpaceshipController,
            Has<DerelictShipMarker>,
            Option<&Children>,
        ),
        With<SpaceshipRootMarker>,
    >,
    q_ids: Query<&EntityId, With<SectionMarker>>,
) {
    let ship = request.entity;
    let Ok((design, controller, derelict, children)) = q_ship.get(ship) else {
        panic!("rebuild_design_section: {ship:?} is not an authored ship root");
    };
    let Some(section) = design.get(&request.section) else {
        panic!(
            "rebuild_design_section: ship {ship:?} has no design section '{}'",
            request.section
        );
    };
    let live = children
        .into_iter()
        .flatten()
        .filter_map(|child| q_ids.get(*child).ok())
        .any(|id| id.0 == section.id);
    assert!(
        !live,
        "rebuild_design_section: section '{}' of ship {ship:?} is live",
        section.id
    );
    let section = section.clone();
    let controller = controller.clone();
    debug!(
        "rebuild_design_section: ship {ship:?} rebuilds '{}'",
        section.id
    );
    commands.entity(ship).with_children(|parent| {
        spawn_design_section(
            parent,
            &section,
            &controller,
            derelict,
            &mut Vec::new(),
            None,
        );
    });
}

/// The design a ship owns once a refit edits it: `source` itself when it is
/// inline, else a copy of the catalog design it names. A section the spawn
/// patched keeps its patched pose and becomes inline with its finished
/// config from `resolved`, so the copy spawns exactly what flies; every other
/// section keeps its catalog reference.
///
/// # Panics
///
/// On a prototype id no loaded design carries: the ship could not have
/// spawned from it.
fn owned_ship_design(
    source: &ShipDesignSource,
    designs: &GameShipDesigns,
    resolved: &ShipDesignSections,
) -> ShipDesign {
    let (id, patches) = match source {
        ShipDesignSource::Inline(design) => return design.clone(),
        ShipDesignSource::Prototype {
            id,
            section_patches,
        } => (id, section_patches),
    };
    let mut design = designs
        .get_design(id)
        .unwrap_or_else(|| panic!("owned_ship_design: no loaded ship design '{id}'"))
        .design
        .clone();
    for section in &mut design.sections {
        if !patches.contains_key(&section.id) {
            continue;
        }
        let Some(placed) = resolved.get(&section.id) else {
            continue;
        };
        section.position = placed.position;
        section.rotation = placed.rotation;
        section.source = SectionSource::Inline(placed.config.clone());
    }
    design
}

/// Add a catalog part to a ship as a new design section, as a Hull pane add
/// asks once the add rule took the part's recipe.
///
/// The ship's design becomes inline (see [`owned_ship_design`]) with the new
/// section appended under its new id, so a freeze and a save keep the add.
/// The binding the rule chose goes into the player controller's table, and
/// the section is built by [`spawn_design_section`] at full health. The
/// root's pinned health grows by the part's pool, so the collapse share
/// stays a share of the ship as built now. [`RcsBudget::capacity`] is
/// re-derived from the grown design section count.
///
/// # Panics
///
/// On a root with no authored design, an id its design already holds, or a
/// prototype the catalog lacks: the pane plans an add only for the player's
/// ship, under a fresh id, with an offered catalog part.
#[expect(
    clippy::type_complexity,
    reason = "the root's design, controller and pool in one query"
)]
fn add_design_section(
    request: On<SectionAddRequest>,
    mut commands: Commands,
    game_sections: Res<GameSections>,
    game_designs: Res<GameShipDesigns>,
    mut q_ship: Query<
        (
            &SpaceshipDesign,
            &mut ShipDesignSections,
            &mut SpaceshipController,
            Has<DerelictShipMarker>,
            Option<&mut Health>,
            &mut RcsBudget,
        ),
        (With<SpaceshipRootMarker>, Without<SectionMarker>),
    >,
) {
    let ship = request.entity;
    let Ok((source, mut design, mut controller, derelict, root_health, mut rcs_budget)) =
        q_ship.get_mut(ship)
    else {
        panic!("add_design_section: {ship:?} is not an authored ship root");
    };
    assert!(
        design.get(&request.section).is_none(),
        "add_design_section: ship {ship:?} already has a design section '{}'",
        request.section
    );
    let offered = game_sections
        .get_section(&request.prototype)
        .unwrap_or_else(|| {
            panic!(
                "add_design_section: no loaded section prototype '{}'",
                request.prototype
            )
        })
        .clone();
    if let (SpaceshipController::Player(config), Some(bindings)) =
        (controller.as_mut(), &request.bindings)
    {
        config
            .input_mapping
            .insert(request.section.clone(), bindings.clone());
    }

    let mut owned = owned_ship_design(&source.0, &game_designs, &design);
    owned.sections.push(SpaceshipSectionConfig {
        id: request.section.clone(),
        position: request.position,
        rotation: request.rotation,
        source: SectionSource::prototype(request.prototype.clone()),
    });
    let section = DesignSection {
        id: request.section.clone(),
        position: request.position,
        rotation: request.rotation,
        config: offered,
    };
    design.0.push(section.clone());
    if let Some(mut pool) = root_health {
        pool.max += section.config.base.health;
    }
    rcs_budget.capacity = RcsBudget::capacity_for_sections(design.0.len());
    debug!(
        "add_design_section: ship {ship:?} adds '{}' as '{}'",
        request.prototype, request.section
    );
    let controller = controller.clone();
    commands
        .entity(ship)
        .insert(SpaceshipDesign(ShipDesignSource::Inline(owned)));
    commands.entity(ship).with_children(|parent| {
        spawn_design_section(
            parent,
            &section,
            &controller,
            derelict,
            &mut Vec::new(),
            None,
        );
    });
}

/// Take design section `section` out of ship `ship`'s design, for both
/// removals, and return it. The ship's design becomes inline (see
/// [`owned_ship_design`]) without it, its binding leaves the player
/// controller's table, and [`RcsBudget::capacity`] is re-derived from the
/// shrunk design section count with the spent delta-v held at that capacity:
/// a save refuses an overspent magazine.
///
/// # Panics
///
/// When the design has no section `section`.
#[expect(
    clippy::too_many_arguments,
    reason = "the ship's design, controller and magazine each lose the section"
)]
fn drop_design_section(
    commands: &mut Commands,
    ship: Entity,
    section: &str,
    source: &SpaceshipDesign,
    game_designs: &GameShipDesigns,
    design: &mut ShipDesignSections,
    controller: &mut SpaceshipController,
    rcs_budget: &mut RcsBudget,
) -> DesignSection {
    let Some(index) = design.0.iter().position(|placed| placed.id == section) else {
        panic!("drop_design_section: ship {ship:?} has no design section '{section}'");
    };
    let mut owned = owned_ship_design(&source.0, game_designs, design);
    owned.sections.retain(|placed| placed.id != section);
    let removed = design.0.remove(index);
    rcs_budget.capacity = RcsBudget::capacity_for_sections(design.0.len());
    rcs_budget.spent = rcs_budget.spent.min(rcs_budget.capacity);
    if let SpaceshipController::Player(config) = controller {
        config.input_mapping.remove(section);
    }
    commands
        .entity(ship)
        .insert(SpaceshipDesign(ShipDesignSource::Inline(owned)));
    removed
}

/// Take a lost design section out of a ship's design for good, as a Hull pane
/// Remove asks once the lost-removal rule found no cause.
///
/// The section's pending rebuild job is cancelled first, in this same step,
/// as [`plan_rebuild_cancel`] plans: a save never sees the job without its
/// section. When that cancel is refused, nothing changes: the job, the craft
/// queue, the hold and the design stay, and the pane's Remove shows the
/// refusal. Then the design, its inline copy, the binding and the RCS
/// capacity drop the section as [`drop_design_section`] does. The root's
/// pinned health, which still counted the destroyed section, drops by its
/// pool. Nothing else goes in the hold.
///
/// # Panics
///
/// On a root with no authored design, or a section that is live or not in the
/// design: the pane removes only a lost section of the player's ship. With a
/// pending rebuild job and no hold or item catalog: a rebuild job starts
/// only on a ship with a hold, after the item catalog loads.
#[expect(
    clippy::type_complexity,
    reason = "the root's design, controller, magazine, pool, jobs, hold and queue in one query"
)]
fn remove_lost_design_section(
    request: On<LostSectionRemoveRequest>,
    mut commands: Commands,
    game_designs: Res<GameShipDesigns>,
    items: Option<Res<GameItems>>,
    mut q_ship: Query<
        (
            &SpaceshipDesign,
            &mut ShipDesignSections,
            &mut SpaceshipController,
            &mut RcsBudget,
            Option<&mut Health>,
            Option<&Children>,
            Option<&mut ShipRepairJobs>,
            Option<&mut ShipInventory>,
            Option<&mut ShipCraftQueue>,
        ),
        (With<SpaceshipRootMarker>, Without<SectionMarker>),
    >,
    q_ids: Query<&EntityId, With<SectionMarker>>,
) {
    let ship = request.entity;
    let Ok((
        source,
        mut design,
        mut controller,
        mut rcs_budget,
        root_health,
        children,
        jobs,
        hold,
        mut queue,
    )) = q_ship.get_mut(ship)
    else {
        panic!("remove_lost_design_section: {ship:?} is not an authored ship root");
    };
    let live = children
        .into_iter()
        .flatten()
        .filter_map(|child| q_ids.get(*child).ok())
        .any(|id| id.0 == request.section);
    assert!(
        !live,
        "remove_lost_design_section: section '{}' of ship {ship:?} is live",
        request.section
    );
    let pending = jobs.filter(|jobs| {
        jobs.0.iter().any(|job| {
            job.section == request.section && matches!(job.work, RepairWorkType::Rebuild { .. })
        })
    });
    if let Some(mut jobs) = pending {
        let items = items.expect("a rebuild job starts after the item catalog loads");
        let mut hold = hold.expect("a rebuild job starts on a ship with a hold");
        match plan_rebuild_cancel(&jobs, &request.section, &hold, queue.as_deref(), &items) {
            Ok(cancel) => {
                let had_queue = queue.is_some();
                let empty = cancel.apply(&mut jobs, &mut hold, queue.as_deref_mut(), &items);
                if had_queue && empty {
                    commands.entity(ship).remove::<ShipCraftQueue>();
                }
            }
            Err(refusal) => {
                info!(
                    "remove_lost_design_section: ship {ship:?} keeps lost '{}': the cancel of \
                     its rebuild job is refused: {refusal:?}",
                    request.section
                );
                return;
            }
        }
    }
    let removed = drop_design_section(
        &mut commands,
        ship,
        &request.section,
        source,
        &game_designs,
        &mut design,
        &mut controller,
        &mut rcs_budget,
    );
    if let Some(mut pool) = root_health {
        pool.max = (pool.max - removed.config.base.health).max(0.0);
    }
    debug!(
        "remove_lost_design_section: ship {ship:?} drops lost '{}'",
        removed.id
    );
}

/// Take a live design section off a ship for good, as a Hull pane delete
/// asks once the delete rule put the section's parts in the hold.
///
/// The design drops the section ([`drop_design_section`]), so a freeze and a
/// save keep it gone and a rebuild does not list it. The section comes off by
/// a [`SectionStripRequest`], which prunes it from its neighbours,
/// lowers the root's pinned health by its pool and despawns it.
///
/// # Panics
///
/// On a root with no authored design, or a section that is not a live
/// design section of it: the pane deletes only a live section of the
/// player's ship.
fn remove_design_section(
    request: On<SectionRemoveRequest>,
    mut commands: Commands,
    game_designs: Res<GameShipDesigns>,
    mut q_ship: Query<
        (
            &SpaceshipDesign,
            &mut ShipDesignSections,
            &mut SpaceshipController,
            &mut RcsBudget,
        ),
        (With<SpaceshipRootMarker>, Without<SectionMarker>),
    >,
    q_sections: Query<(&ChildOf, &EntityId), With<SectionMarker>>,
) {
    let ship = request.entity;
    let Ok((source, mut design, mut controller, mut rcs_budget)) = q_ship.get_mut(ship) else {
        panic!("remove_design_section: {ship:?} is not an authored ship root");
    };
    let Ok((&ChildOf(root), id)) = q_sections.get(request.section) else {
        panic!(
            "remove_design_section: {:?} is not a live section",
            request.section
        );
    };
    assert_eq!(
        root, ship,
        "remove_design_section: section {:?} hangs off {root:?}, not ship {ship:?}",
        request.section
    );
    drop_design_section(
        &mut commands,
        ship,
        &id.0,
        source,
        &game_designs,
        &mut design,
        &mut controller,
        &mut rcs_budget,
    );
    debug!("remove_design_section: ship {ship:?} loses '{}'", id.0);
    commands.trigger(SectionStripRequest {
        entity: request.section,
        cause: SectionStripCauseType::Refit,
    });
}

/// The components a ship root takes from its resolved design: its skin, sounds
/// and hull warning. The section spawn inserts them in the batch that spawns
/// the sections. The look ([`ShipStyle`]) is the spawn's, inserted with the
/// root.
pub(crate) fn hull_components(design: &ResolvedShipDesign) -> impl Bundle {
    let voice = &design.voice;
    (
        ShipSkin(true),
        ShipCollapseSound(voice.collapse_sound.clone()),
        ShipFeedbackSounds {
            lock_on: voice.lock_on_sound.clone(),
            lock_off: voice.lock_off_sound.clone(),
            radar_deny: voice.radar_deny_sound.clone(),
            radar_retarget: voice.radar_retarget_sound.clone(),
            safety_on: voice.safety_on_sound.clone(),
            warn_lock: voice.warn_lock_sound.clone(),
            ammo_dry: voice.ammo_dry_sound.clone(),
            warn_hull: voice.warn_hull_sound.clone(),
            kill_confirm: voice.kill_confirm_sound.clone(),
            torpedo_closing: voice.torpedo_closing_sound.clone(),
            rcs_loop: voice.rcs_loop_sound.clone(),
        },
        ShipHullWarning(voice.warn_hull_fraction.clamp(0.0, 1.0)),
    )
}

fn insert_spaceship_sections(
    add: On<Add<SpaceshipRootMarker>>,
    launch: Option<Res<LaunchAdmission>>,
    hull_repairs: Option<Res<nova_gameplay::prelude::GameHullRepairs>>,
    recipes: Option<Res<nova_gameplay::prelude::GameRecipes>>,
    cargo_consts: Option<Res<nova_gameplay::prelude::GameCargoConsts>>,
    mut commands: Commands,
    game_sections: Res<GameSections>,
    game_designs: Res<GameShipDesigns>,
    items: Res<GameItems>,
    q_spaceship: Query<
        (
            &SpaceshipDesign,
            &SpaceshipController,
            &Transform,
            &ShipInventoryStock,
            &SpaceshipSpawnPolicy,
            Has<DerelictShipMarker>,
        ),
        With<SpaceshipRootMarker>,
    >,
    mut q_thawing: Query<&mut ThawingShip>,
) {
    let entity = add.entity;
    trace!("insert_spaceship_sections: entity {:?}", entity);

    let Ok((design_source, controller_config, transform, stock, policy, derelict)) =
        q_spaceship.get(entity)
    else {
        // NOT an error: a root with no [`SpaceshipDesign`] is a hull somebody
        // built by hand rather than one a scenario authored, and an example or
        // a test is entitled to spawn one. This observer only owns the AUTHORED
        // path. Logging it as an error made `system_section_severing` fail
        // `log_clean` for behaving correctly.
        debug!(
            "insert_spaceship_sections: entity {:?} carries no authored design, so it is not a scenario ship",
            entity
        );
        return;
    };
    let spawn_position = transform.translation;
    let mut thawing = q_thawing
        .get_mut(entity)
        .ok()
        .and_then(|mut thawing| thawing.0.take());
    if thawing.is_some() {
        commands.entity(entity).remove::<ThawingShip>();
    }
    // A lootable hull that nobody flies is a derelict: the refurbishment, the
    // helm of a dock and the target readouts all read that marker. A thawing
    // ship keeps what its record says, so a wreck that was made to fly again
    // does not come back dead.
    let authored_derelict = thawing.is_none()
        && policy.lootable
        && matches!(controller_config, SpaceshipController::None);
    if authored_derelict && !derelict {
        commands.entity(entity).insert(DerelictShipMarker);
    }
    let derelict = derelict || authored_derelict;

    // ONE resolve, shared with the content lint and the editor preview. Errors
    // are logged and the rest still flies: a design naming no catalog entry
    // spawns an empty root, and a section whose prototype went missing is
    // skipped - the same log-and-carry-on contract this observer always had.
    let (design, errors) = resolve_ship_design(design_source, &game_designs, &game_sections);
    if launch.is_some_and(|launch| launch.0 == HullAdmissionType::EditorPlay) {
        assert!(
            errors.is_empty(),
            "Editor Play ship {entity:?} failed to resolve: {errors:?}"
        );
        commands.entity(entity).insert(SandboxShipTopology);
    }
    for error in &errors {
        error!("insert_spaceship_sections: entity {:?}: {}", entity, error);
    }

    // The design's own components. Inserted here rather than in the spawn
    // bundle because a Prototype design is not known until the catalog is
    // read; they land in the same command flush as the sections below, which
    // is the batch the skin derivation and the integrity graph both key off.
    let per_hull_g = cargo_consts.as_deref().map_or(
        crate::objects::ship_design::prelude::HULL_SECTION_CARGO_G,
        |consts| consts.0.hull_section_cargo_g.min(u64::from(u32::MAX)) as u32,
    );
    commands.entity(entity).insert((
        hull_components(&design),
        ShipInventory::new(
            &items,
            design.cargo_capacity_g_with(per_hull_g),
            stock.stacks().map(|(item, count)| (item.clone(), count)),
        ),
    ));
    if design.prop {
        commands.entity(entity).insert(PropHullMarker);
    }
    commands
        .entity(entity)
        .try_insert_if_new(StructuralCollapseThreshold::default());
    commands.entity(entity).remove::<ShipInventoryStock>();

    // Order against the controller marker below does not matter: the
    // marker's requirement only fills an absent `Allegiance`, and a plain
    // insert overwrites the requirement default, so the authored side wins.
    if let Some(allegiance) = policy.allegiance {
        commands.entity(entity).insert(allegiance);
    }
    if policy.lootable {
        commands.entity(entity).insert(LootableShipMarker);
    }
    commands.entity(entity).remove::<SpaceshipSpawnPolicy>();

    // The design keeps its sections on the root, so a lost one can be named
    // and rebuilt; each section entity is spawned from the same list.
    let design_sections: Vec<DesignSection> = design
        .sections
        .into_iter()
        .map(|section| DesignSection {
            id: section.id,
            position: section.position,
            rotation: section.rotation,
            config: section.config,
        })
        .collect();

    // A section the resolve above already refused is not here to be damaged.
    if errors.is_empty() {
        for id in policy.section_damage.keys() {
            assert!(
                design_sections.iter().any(|section| &section.id == id),
                "insert_spaceship_sections: entity {entity:?} damages section '{id}', which its \
                 design does not name"
            );
        }
    }

    // An AI ship with no weapon section cannot fight; it becomes a
    // non-combatant below so it flies its routine and never chases. Counted
    // over the sections this spawn builds, so a thawed ship whose last weapon
    // was destroyed spawns unable to fight.
    let mut has_weapon = false;
    // Every source a player mining section holds so far, so a second emitter on
    // the same key is refused rather than deployed by the same press.
    let mut mining_sources: Vec<(InputSource, String)> = Vec::new();

    // The thawed sections by id, for the saved plate jobs to find theirs.
    let mut thawed_sections: BTreeMap<String, Entity> = BTreeMap::new();
    commands.entity(entity).with_children(|parent| {
        for section in &design_sections {
            // A thawing ship spawns only the sections that survived, each
            // with its frozen state.
            let frozen = match thawing.as_mut() {
                Some(thawing) => match thawing.sections.remove(&section.id) {
                    Some(frozen) => Some(frozen),
                    None => continue,
                },
                None => None,
            };
            let damage = policy.section_damage.get(&section.id);
            if damage == Some(&SectionDamageType::Destroyed) {
                continue;
            }
            has_weapon |= frozen.as_ref().is_none_or(FrozenSection::working)
                && matches!(
                    section.config.kind,
                    SectionKind::Turret(_) | SectionKind::Torpedo(_) | SectionKind::Railgun(_)
                );
            let spawned = spawn_design_section(
                parent,
                section,
                controller_config,
                derelict,
                &mut mining_sources,
                frozen,
            );
            if let Some(SectionDamageType::Damaged { health }) = damage {
                let max = section.config.base.health;
                parent.commands().entity(spawned).insert(Health {
                    current: max * health,
                    max,
                });
            }
            thawed_sections.insert(section.id.clone(), spawned);
        }
    });
    if !policy.section_damage.is_empty() {
        // The pool counts the sections that never spawned, as it would on a
        // ship that lost them in play: the aggregation alone would call what
        // is left a whole ship.
        let max = design_sections
            .iter()
            .map(|section| section.config.base.health)
            .sum();
        let current = design_sections
            .iter()
            .map(|section| {
                let full = section.config.base.health;
                match policy.section_damage.get(&section.id) {
                    None => full,
                    Some(SectionDamageType::Damaged { health }) => full * health,
                    Some(SectionDamageType::Destroyed) => 0.0,
                }
            })
            .sum();
        commands.entity(entity).insert(Health { current, max });
    }
    let section_count = design_sections.len();
    let repair_rules: BTreeMap<_, _> = thawing
        .as_ref()
        .into_iter()
        .flat_map(|state| &state.repairs)
        .filter(|job| matches!(job.work, SavedRepairWorkType::Plates { .. }))
        .filter_map(|job| {
            design_sections
                .iter()
                .find(|section| section.id == job.section)
        })
        .map(|section| {
            (
                section.id.clone(),
                nova_ship::prelude::resolve_repair_rule(
                    &section.config.base.id,
                    hull_repairs.as_deref(),
                ),
            )
        })
        .collect();
    // A thawed rebuild job takes its section's parts from the design, which
    // the root takes next.
    let rebuild_parts: BTreeMap<String, BTreeMap<ItemDesignId, u32>> = thawing
        .as_ref()
        .into_iter()
        .flat_map(|state| &state.repairs)
        .filter(|job| job.work == SavedRepairWorkType::Rebuild)
        .filter_map(|job| {
            design_sections
                .iter()
                .find(|section| section.id == job.section)
        })
        .filter_map(|section| {
            let recipe = recipes
                .as_deref()?
                .section_recipe(&section.config.base.id)?;
            Some((section.id.clone(), recipe.inputs.iter().cloned().collect()))
        })
        .collect();
    // A thaw keeps the magazine's fill and its last push; the capacity is
    // always fresh, off THIS spawn's resolved section count, not the one the
    // record froze with.
    let (spent, idle, applied) = thawing.as_ref().map_or((0.0, 0.0, 0.0), |state| {
        (state.rcs.spent, state.rcs.idle, state.rcs.applied)
    });
    commands.entity(entity).insert((
        ShipDesignSections(design_sections),
        RcsBudget {
            capacity: RcsBudget::capacity_for_sections(section_count),
            spent,
            idle,
            applied,
        },
    ));

    match controller_config {
        SpaceshipController::None => {}
        SpaceshipController::Player(config) => {
            commands.entity(entity).insert(PlayerSpaceshipMarker);
            if thawing.is_none() {
                if let Some(station) = &config.docked_at {
                    commands
                        .entity(entity)
                        .insert(crate::objects::start_role::StationBerth {
                            station: station.clone(),
                            purpose: crate::objects::start_role::StationBerthType::Start,
                        });
                }
            }
        }
        SpaceshipController::AI(config) => {
            insert_ai_directives(
                &mut commands.entity(entity),
                config,
                has_weapon,
                spawn_position,
            );
        }
    }

    // After the controller's marker: the player's marker gives its root a
    // zero intent.
    if let Some(intent) = thawing.as_ref().and_then(|state| state.rcs.intent) {
        commands.entity(entity).insert(RcsIntent(intent));
    }
    if let Some(hum) = thawing.as_ref().and_then(|state| state.rcs.hum) {
        commands.entity(entity).insert(ResumedHum(hum));
    }
    if let Some(state) = thawing.as_mut() {
        if let Some(id) = state.sections.keys().next() {
            panic!(
                "insert_spaceship_sections: entity {entity:?} thawed a frozen section '{id}' its \
                 design does not name"
            );
        }
        // After the design's own root components, so the record wins: the
        // hold it froze with, the pinned pool, the dents and the outcome
        // markers neutralization latches only once. The skin is restored
        // section by section above, so it is not derived again. After the
        // controller's marker too: the AI stands down when
        // `NeutralizedMarker` is added, and only to a ship that already
        // carries `AISpaceshipMarker`.
        let mut root = commands.entity(entity);
        root.insert((
            std::mem::take(&mut state.inventory),
            std::mem::take(&mut state.salvage),
            std::mem::take(&mut state.marks),
            ShipSkinRestored,
        ));
        if state.salvage_released {
            root.insert(SalvageReleasedMarker);
        }
        if let Some(health) = state.health.take() {
            root.insert(health);
        }
        // Before `NeutralizedMarker`, in the same command sequence: bevy
        // 0.19 applies observer commands right after the firing command, so
        // `nova_ship`'s own `Add<NeutralizedMarker>` observer sees the brake
        // already present and its `try_insert_if_new` keeps the frozen
        // state rather than restarting it at `Braking`.
        if let Some(brake) = state.brake {
            root.insert(brake);
        }
        if state.neutralized {
            root.insert(NeutralizedMarker);
        }
        if state.defeated {
            root.insert(DefeatedMarker);
        }
        if state.was_armed {
            root.insert(WasArmedCombatant);
        }
        if state.had_thruster {
            root.insert(HadThruster);
        }
        // The jobs resume where they froze. A plate job finds its section
        // among the ones this thaw spawned, a rebuild job its parts in the
        // design; the save check refused a plate job on a section the ship
        // did not keep and any job on a section its design lacks.
        let repairs = std::mem::take(&mut state.repairs);
        if !repairs.is_empty() {
            root.insert(ShipRepairJobs(
                repairs
                    .into_iter()
                    .map(|job| {
                        job.restore(
                            |id| thawed_sections.get(id).copied(),
                            |id| rebuild_parts.get(id).cloned(),
                            |id| repair_rules[id].clone(),
                        )
                    })
                    .collect(),
            ));
        }
        if let Some(call) = state.rescue.take() {
            root.insert(call);
        }
        if let Some(queue) = state.craft.take() {
            root.insert(queue);
        }
        if let Some(effect) = state.consumable.take() {
            root.insert(effect);
        }
    }

    // After the controller's own wiring, so the progress the AI froze with
    // replaces the fresh route, grace and leash it seeded.
    if let Some(ai) = thawing.and_then(|state| state.ai) {
        thaw_ai(&mut commands.entity(entity), ai);
    }
}

/// Give the AI root `root` the directives its [`AIControllerConfig`] asks
/// for: the AI marker, a non-combatant stand-down for an unarmed or asked-for
/// non-combatant, the patrol, orbit and leash, and every tuning the config
/// overrides. `armed` says the hull has a weapon section; `spawn_position` is
/// where a routeless leash anchors. The spawn runs it, and a Switch runs it
/// on the root the player leaves.
pub(crate) fn insert_ai_directives(
    root: &mut EntityCommands,
    config: &AIControllerConfig,
    armed: bool,
    spawn_position: Vec3,
) {
    root.insert(AISpaceshipMarker);
    // An unarmed AI ship (no weapon section) cannot fight, so
    // it flies its patrol/orbit/idle routine and never chases - a
    // convoy hauler or civilian escort. It stays targetable by
    // hostiles, so a Player-aligned convoy is still hunted and must be
    // defended.
    //
    // `non_combatant` is the same standing-down, ASKED FOR: an armed
    // hull that flies itself and takes no part in the fight. One
    // component either way, so nothing downstream has to know which of
    // the two reasons applied.
    if !armed || config.non_combatant {
        root.insert(AINonCombatant);
    }
    if let Some(fault) = patrol_stops_fault(config).or_else(|| detection_fault(config)) {
        panic!("spaceship: {fault}");
    }
    if !config.patrol.is_empty() {
        // Engine boundary: the route is steered against avian
        // positions, so the waypoints cross once, at the spawn that
        // authored them. Every AI directive below does the same.
        root.insert(AIPatrolRoute {
            stops: config.patrol_stops.clone(),
            ..AIPatrolRoute::new(
                config
                    .patrol
                    .iter()
                    .map(|point| point.to_engine())
                    .collect(),
            )
        });
    }
    if let Some(well) = &config.orbit {
        root.insert(AIOrbitDirective { well: well.clone() });
    }
    if let Some(radius) = config.leash {
        // Anchor on the patrol centroid: the route IS the
        // territory. A routeless ship tethers to where it spawned.
        let center = if config.patrol.is_empty() {
            spawn_position
        } else {
            config
                .patrol
                .iter()
                .map(|point| point.to_engine())
                .sum::<Vec3>()
                / config.patrol.len() as f32
        };
        root.insert(AILeash {
            center,
            radius: radius.to_engine(),
        });
    }
    // Absent means never, so an uninterruptible ship carries no
    // policy component at all and the mission systems skip it.
    if let Some(interruption) = config.order_interruption {
        root.insert(interruption);
    }
    // Non-positive delays are "no grace" (documented on the field):
    // a zero timer would be born finished anyway, so the guard just
    // keeps the component off ships that never asked for one.
    if let Some(delay) = config.engage_delay {
        if delay > 0.0 {
            root.insert(AIEngageGrace::new(delay));
        }
    }
    let detection = config
        .detection_seconds
        .unwrap_or(DEFAULT_DETECTION_SECONDS);
    if detection > 0.0 {
        root.insert(AIDetection::new(detection));
    }
    // Same guard shape: a non-positive range would make the ship
    // blind, which no author means; the default range needs no
    // component at all.
    if let Some(range) = config.engage_range {
        if range > Meters::ZERO {
            root.insert(AIEngageRange(range.to_engine()));
        }
    }
    // NOT the guard shape above: zero is meaningful here. A ship
    // that wants no clearance at all is a boarder or a rammer, and
    // it is the one authored value this field exists to make
    // sayable.
    if let Some(clearance) = config.standoff_clearance {
        root.insert(AIStandoffClearance(clearance.to_engine().max(0.0)));
    }
    if let Some(range) = config.pd_range {
        if range > Meters::ZERO {
            root.insert(AIPointDefenseRange(range.to_engine()));
        }
    }
    // NOT the guard shape above: zero is meaningful here. A blind ship
    // is a thing an author asks for on purpose (a decoy, a derelict),
    // and the default reach arrives as the marker's own requirement,
    // so an authored value simply replaces it.
    if let Some(range) = config.sensor_range {
        root.insert(SensorRange(range.to_engine().max(0.0)));
    }
    if let Some(slack) = config.waypoint_slack {
        if slack > Meters::ZERO {
            root.insert(AIWaypointSlack(slack.to_engine()));
        }
    }
    // NOT the guard shape above: zero is meaningful here. A patrol
    // that wants no daylight past its own skin is a miner who knows
    // the belt, and the hull's own radius still keeps the rock off
    // the plating.
    if let Some(margin) = config.avoid_margin {
        root.insert(FlightAvoidMargin(margin.to_engine().max(0.0)));
    }
    // NOT the guard shape above: zero is a meaningful margin here (the
    // hull's face on the mark), and it means the same thing on a spawn
    // as it does on a `MoveShipTo`. None inherits, Some(x) is used.
    if let Some(standoff) = config.arrival_standoff {
        root.insert(FlightArrivalStandoff(standoff.to_engine()));
    }
}
