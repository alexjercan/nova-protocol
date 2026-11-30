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
    loader::{freeze_orbit_echo, thaw_orbit_echo, FrozenOrbitEcho},
    names::prelude::Names,
    objects::{
        ship_design::prelude::{
            resolve_ship_design, GameShipDesigns, ResolvedShipDesign, ShipDesign, ShipDesignSource,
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
        freeze_ship, patrol_stops_fault, spaceship_scenario_object, thaw_ship, AIControllerConfig,
        FrozenShip, PlayerControllerConfig, ResumedSpaceship, SectionId, SectionSource,
        SpaceshipConfig, SpaceshipController, SpaceshipDesign, SpaceshipPlugin,
        SpaceshipSectionConfig, SpaceshipSectionConfigPatch, SpaceshipSpawnPolicy,
    };
}

/// Who drives a spaceship scenario object: nobody, the [`PlayerControllerConfig`]
/// player, or an [`AIControllerConfig`] bot. Authored in [`SpaceshipConfig`] and
/// carried on the ship root; `insert_spaceship_sections` reads it at spawn to
/// wire input bindings or AI directives and to tag the player/AI marker.
#[derive(Component, Clone, Debug, Default, Reflect)]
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
#[derive(Clone, Debug, Default, Reflect)]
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
    /// `assets/base/**/*.content.ron`, and a hash-ordered map makes
    /// `content -- gen` produce a different file every run.
    pub input_mapping: BTreeMap<SectionId, Vec<InputSource>>,
}

/// AI-driver settings for a [`SpaceshipController::AI`] ship: its passive
/// routine (patrol or orbit), territorial leash, and arrival grace. Authored
/// in the scenario RON and consumed at spawn by
/// `insert_spaceship_sections`, which inserts the derived directive components
/// on the ship root (see the per-field docs).
#[derive(Clone, Debug, Default, Reflect)]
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
    /// nothing - a decoy, a drifting hulk, a derelict that must never react -
    /// and so is a hull whose last flight computer is dead, whatever is
    /// authored here: the scanner is the computer's.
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
    /// Who drives the ship: nobody, a player, or an AI bot.
    pub controller: SpaceshipController,
    /// Explicit initial motion in meters per second. Zero means an intentional
    /// stationary start, not immunity to gravity.
    pub initial_velocity: MetersPerSecond3,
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
    /// was never neutralized: a derelict. Required in RON, so every authored
    /// ship states it; `true` inserts [`LootableShipMarker`] at spawn.
    pub lootable: bool,
    /// The credits the ship holds at spawn, as [`ShipCredits`]. Required in
    /// RON, so every authored ship states its balance; a derelict states 0.
    pub credits: u32,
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
/// A Rust caller bypassing scenario lint supplied a non-finite initial velocity.
pub fn spaceship_scenario_object(config: SpaceshipConfig) -> impl Bundle {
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
        config.capabilities,
        config.inventory,
        SpaceshipSpawnPolicy {
            allegiance: config.allegiance,
            lootable: config.lootable,
        },
        ShipCredits(config.credits),
        RigidBody::Dynamic,
        LinearVelocity(config.initial_velocity.to_engine()),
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
    controller: SpaceshipController,
    capabilities: ShipCapabilities,
    /// Absent on a ship spawned with no side, which thaws with none.
    allegiance: Option<Allegiance>,
    derelict: bool,
    lootable: bool,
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

    /// Set what the ship prices by: a hire homed at an owned station takes
    /// its civilization's market back when the hire ends while it stands
    /// frozen.
    pub fn set_market(&mut self, market: Option<TraderMarket>) {
        self.market = market;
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

/// The RCS magazine a ship root froze with: delta-v spent and seconds idle,
/// engine units and seconds. The magazine's capacity is not saved: a thaw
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
    /// The held [`RcsIntent`]: the player's decays from it, and an
    /// autopilot leg's stays after the leg ends; `None` on a root that never
    /// held one.
    intent: Option<Vec3>,
    /// The RCS hiss intensity; `None` while the RCS never pushed
    /// ([`frozen_hum`]).
    hum: Option<f32>,
}

impl FrozenShip {
    /// Every item id the ship holds: its hold's stacks, its salvage pool,
    /// what each surviving section holds, see [`FrozenSection::item_ids`],
    /// and the parts its field rebuilds hold back.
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
                self.state
                    .repairs
                    .iter()
                    .flat_map(|job| match &job.work {
                        SavedRepairWorkType::FieldRebuild { parts, .. } => Some(parts.keys()),
                        SavedRepairWorkType::Plates { .. } => None,
                    })
                    .flatten(),
            )
    }

    /// Whether section `section` survived to freeze: whether it still has a
    /// state entry a thaw would spawn.
    #[must_use]
    pub fn has_section(&self, section: &str) -> bool {
        self.state.sections.contains_key(section)
    }

    /// The hold the ship froze with, as the save checks it against its
    /// capacity.
    #[must_use]
    pub fn inventory(&self) -> &ShipInventory {
        &self.state.inventory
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
    /// lootable, and it holds no credits and no AI progress. Its sections,
    /// hold, damage and outcome markers stay.
    #[must_use]
    pub(crate) fn parked(self) -> Self {
        Self {
            controller: SpaceshipController::None,
            capabilities: parked_capabilities(),
            allegiance: Some(Allegiance::Neutral),
            derelict: false,
            lootable: false,
            credits: 0,
            // Nobody flies a parked hull.
            helm_order: None,
            orbit_echo: None,
            cruise_cap: None,
            // Nobody runs a parked hull's jobs. Nothing a job holds was
            // spent yet, so dropping them loses nothing. A running
            // consumable took its item at the use and ends here.
            state: FrozenShipState {
                ai: None,
                repairs: Vec::new(),
                rescue: None,
                craft: None,
                consumable: None,
                ..self.state
            },
            ..self
        }
    }

    /// This record as the hull a Switch leaves in the place of `held`, the
    /// ship the player switched into: on `held`'s station roster (its
    /// assignment and market, none for a ship that is no hired worker), and
    /// with no credits, since the player's balance stays with its root.
    #[must_use]
    pub(crate) fn left_in_place(self, held: &FrozenShip) -> Self {
        Self {
            credits: 0,
            market: held.market.clone(),
            assignment: held.assignment.clone(),
            // A new worker on `held`'s roster place starts its run fresh.
            worker_run: held
                .assignment
                .as_ref()
                .map(|_| WorkerRunProgress::default()),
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

/// Rebuild the live ship root `ship` as the hull `frozen` records: its
/// design, surviving sections with their state, hold, pinned pool, dents
/// and outcome markers. The root keeps its identity, side, capabilities and
/// credits; its driver becomes what `controller` makes of the resolved
/// design. Every old section despawns first. [`RcsBudget`] resets to the new
/// hull's [`RcsBudget::capacity_for_sections`], full, like the pool it rebuilds
/// beside.
///
/// The station hull swap runs it, so the player keeps the root everything
/// keys on (the HUD, the world observer, the fleet, the scenario id).
///
/// # Panics
///
/// On a design that does not resolve, or a frozen section the design does
/// not name: the record froze from a spawned ship of that design.
pub(crate) fn rehull_ship(
    world: &mut World,
    ship: Entity,
    frozen: FrozenShip,
    controller: impl FnOnce(&ResolvedShipDesign) -> SpaceshipController,
) {
    let FrozenShip {
        design, mut state, ..
    } = frozen;
    let (resolved, errors) = resolve_ship_design(
        &design,
        world.resource::<GameShipDesigns>(),
        world.resource::<GameSections>(),
    );
    assert!(
        errors.is_empty(),
        "rehull_ship: ship {ship:?}: the new hull does not resolve: {errors:?}"
    );
    let controller = controller(&resolved);
    let sections: Vec<DesignSection> = resolved
        .sections
        .iter()
        .map(|section| DesignSection {
            id: section.id.clone(),
            position: section.position,
            rotation: section.rotation,
            config: section.config.clone(),
        })
        .collect();
    let old: Vec<Entity> = world
        .entity(ship)
        .get::<Children>()
        .into_iter()
        .flatten()
        .copied()
        .filter(|child| world.entity(*child).contains::<SectionMarker>())
        .collect();
    for section in old {
        world.entity_mut(section).despawn();
    }
    // After the despawns: a section leaving writes its binding into the
    // controller table, and the new table replaces what those wrote.
    // The old hull's jobs name its sections and design ids, which the new
    // hull does not have. Nothing a repair job holds was spent yet, so
    // dropping them loses nothing. The craft queue holds the inputs it
    // took at Make and names no section, so it stays and adds its output
    // to the new hold. A running consumable took its item at the use; it
    // ends with the old hull.
    let mut root = world.entity_mut(ship);
    root.remove::<(
        Health,
        NeutralizedMarker,
        DefeatedMarker,
        WasArmedCombatant,
        HadFlightComputer,
        HadThruster,
        ShipRepairJobs,
        ShipRescueCall,
        ShipConsumableEffect,
        SalvageReleasedMarker,
    )>();
    root.insert((
        SpaceshipDesign(design),
        controller.clone(),
        hull_components(&resolved),
        std::mem::take(&mut state.inventory),
        std::mem::take(&mut state.salvage),
        std::mem::take(&mut state.marks),
        ShipSkinRestored,
        ShipDesignSections(sections.clone()),
        RcsBudget {
            capacity: RcsBudget::capacity_for_sections(sections.len()),
            ..default()
        },
    ));
    if let Some(health) = state.health.take() {
        root.insert(health);
    }
    if state.salvage_released {
        root.insert(SalvageReleasedMarker);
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
    if state.had_flight_computer {
        root.insert(HadFlightComputer);
    }
    if state.had_thruster {
        root.insert(HadThruster);
    }
    let mut mining_sources = Vec::new();
    world.commands().entity(ship).with_children(|parent| {
        for section in &sections {
            let Some(frozen) = state.sections.remove(&section.id) else {
                continue;
            };
            spawn_design_section(
                parent,
                section,
                &controller,
                false,
                &mut mining_sources,
                Some(frozen),
            );
        }
    });
    world.flush();
    if let Some(id) = state.sections.keys().next() {
        panic!("rehull_ship: ship {ship:?} took a frozen section '{id}' its design does not name");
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
    /// gives the player's ship the name of the hull it took.
    pub name: String,
    /// Where the ship stood, in engine units, from its physics pose.
    pub transform: Transform,
    /// Its linear and angular velocity, in engine units.
    pub motion: (Vec3, Vec3),
    /// The ship itself.
    pub ship: FrozenShip,
    /// The escorts the ship's spawn thaws beside it, following it.
    pub fleet: Vec<crate::objects::fleet::FleetEscort>,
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
/// mid-sever, while a section or plate is mid-destruction, or while the
/// redock of a Switch runs.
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
    if root.contains::<super::station_hulls::SwitchRedock>() {
        return Err(UnsettledBody {
            reason: "the redock of its Switch is running",
        });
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
    Ok(FrozenShip {
        design: design.0.clone(),
        controller,
        capabilities: root
            .get::<ShipCapabilities>()
            .cloned()
            .unwrap_or_else(|| required("ShipCapabilities")),
        allegiance: root.get::<Allegiance>().copied(),
        derelict: root.contains::<DerelictShipMarker>(),
        lootable: root.contains::<LootableShipMarker>(),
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
            had_flight_computer: root.contains::<HadFlightComputer>(),
            had_thruster: root.contains::<HadThruster>(),
            ai: freeze_ai(world, ship),
            rcs: {
                let rcs = root
                    .get::<RcsBudget>()
                    .unwrap_or_else(|| required("RcsBudget"));
                FrozenRcs {
                    spent: rcs.spent,
                    idle: rcs.idle,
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
                    SavedRepairJob::save(job, |section| {
                        world.get::<EntityId>(section).map(|id| id.0.clone())
                    })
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
/// holds (a Ship pane delete took it out first) keeps no binding.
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
        controller,
        capabilities,
        allegiance,
        derelict,
        lootable,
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
            controller,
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
        app.add_observer(swap_design_section);
        app.add_observer(add_design_section);
        app.add_observer(remove_design_section);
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
    section_body(
        &mut section_entity,
        config,
        derelict && !derelict_keeps_live(&config.kind),
    );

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

/// Spawn a lost design section of a ship again, at full health, as a Ship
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

/// The design a ship owns once a swap edits it: `source` itself when it is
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

/// Replace a live design section of a ship with a catalog part, as a Ship
/// pane swap asks once the swap rule took the offered part's recipe.
///
/// The ship's design becomes inline (see [`owned_ship_design`]) with the
/// section naming the new prototype, so a freeze and a save keep the swap.
/// The old section entity is despawned and the new one is built under the
/// same id by [`spawn_design_section`], at full health with the binding the
/// old section flew with. The root's pinned health moves by the difference
/// between the two parts' pools, so the collapse share stays a share of the
/// ship as built now.
///
/// # Panics
///
/// On a root with no authored design, an id its design lacks, a section that
/// is not live, or a prototype the catalog lacks: the pane plans a swap only
/// for a live section of the player's ship and an offered catalog part.
#[expect(
    clippy::type_complexity,
    reason = "the root's design, controller and pool beside the section's binding"
)]
fn swap_design_section(
    request: On<SectionSwapRequest>,
    mut commands: Commands,
    game_sections: Res<GameSections>,
    game_designs: Res<GameShipDesigns>,
    mut q_ship: Query<
        (
            &SpaceshipDesign,
            &mut ShipDesignSections,
            &mut SpaceshipController,
            Has<DerelictShipMarker>,
            Option<&Children>,
            Option<&mut Health>,
        ),
        (With<SpaceshipRootMarker>, Without<SectionMarker>),
    >,
    q_sections: Query<(&EntityId, &Health, SectionBindingQuery), With<SectionMarker>>,
) {
    let ship = request.entity;
    let Ok((source, mut design, mut controller, derelict, children, root_health)) =
        q_ship.get_mut(ship)
    else {
        panic!("swap_design_section: {ship:?} is not an authored ship root");
    };
    let Some(index) = design
        .0
        .iter()
        .position(|section| section.id == request.section)
    else {
        panic!(
            "swap_design_section: ship {ship:?} has no design section '{}'",
            request.section
        );
    };
    let offered = game_sections
        .get_section(&request.prototype)
        .unwrap_or_else(|| {
            panic!(
                "swap_design_section: no loaded section prototype '{}'",
                request.prototype
            )
        })
        .clone();
    let Some((old, old_health, bindings)) = children
        .into_iter()
        .flatten()
        .filter_map(|child| q_sections.get(*child).ok().map(|found| (*child, found)))
        .find(|(_, (id, ..))| id.0 == request.section)
        .map(|(child, (_, health, bindings))| (child, health.max, first_binding(bindings)))
    else {
        panic!(
            "swap_design_section: section '{}' of ship {ship:?} is not live",
            request.section
        );
    };
    // A rebind writes the live section, not the table the spawn reads, so
    // the binding the old part flew with goes into the table first.
    if let (SpaceshipController::Player(config), Some(bindings)) = (controller.as_mut(), bindings) {
        config
            .input_mapping
            .insert(request.section.clone(), bindings.to_vec());
    }

    let mut owned = owned_ship_design(&source.0, &game_designs, &design);
    let placed = owned
        .sections
        .iter_mut()
        .find(|section| section.id == request.section)
        .expect("the owned design carries every design section");
    placed.source = SectionSource::prototype(request.prototype.clone());
    design.0[index].config = offered.clone();
    let section = design.0[index].clone();
    if let Some(mut pool) = root_health {
        pool.max = (pool.max - old_health + offered.base.health).max(0.0);
    }
    debug!(
        "swap_design_section: ship {ship:?} swaps '{}' to '{}'",
        request.section, request.prototype
    );
    let controller = controller.clone();
    commands
        .entity(ship)
        .insert(SpaceshipDesign(ShipDesignSource::Inline(owned)));
    commands.entity(old).despawn();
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

/// Add a catalog part to a ship as a new design section, as a Ship pane add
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

/// Take a live design section off a ship for good, as a Ship pane delete
/// asks once the delete rule put the section's parts in the hold.
///
/// The ship's design becomes inline (see [`owned_ship_design`]) without the
/// section, so a freeze and a save keep it gone and a rebuild does not list
/// it. Its binding leaves the player controller's table. [`RcsBudget::capacity`]
/// is re-derived from the shrunk design section count, and the spent
/// delta-v is held at that capacity: a save refuses an overspent magazine.
/// The section comes
/// off by a [`SectionStripRequest`], which prunes it from its neighbours,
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
    let Some(index) = design.0.iter().position(|section| section.id == id.0) else {
        panic!(
            "remove_design_section: ship {ship:?} has no design section '{}'",
            id.0
        );
    };
    let mut owned = owned_ship_design(&source.0, &game_designs, &design);
    owned.sections.retain(|section| section.id != id.0);
    design.0.remove(index);
    rcs_budget.capacity = RcsBudget::capacity_for_sections(design.0.len());
    rcs_budget.spent = rcs_budget.spent.min(rcs_budget.capacity);
    if let SpaceshipController::Player(config) = controller.as_mut() {
        config.input_mapping.remove(&id.0);
    }
    debug!("remove_design_section: ship {ship:?} loses '{}'", id.0);
    commands
        .entity(ship)
        .insert(SpaceshipDesign(ShipDesignSource::Inline(owned)));
    commands.trigger(SectionStripRequest {
        entity: request.section,
    });
}

/// The components a ship root takes from its resolved design: its collapse
/// share, skin, style, sounds and hull warning. The section spawn and a
/// station hull buy insert them in the batch that spawns the sections.
pub(crate) fn hull_components(design: &ResolvedShipDesign) -> impl Bundle {
    let collapse_threshold = match design.integrity.collapse_threshold {
        Some(fraction) => StructuralCollapseThreshold::new(fraction),
        None => StructuralCollapseThreshold::default(),
    };
    let presentation = &design.presentation;
    (
        collapse_threshold,
        ShipSkin(presentation.skin),
        ShipStyle {
            style: presentation.style.clone(),
            palette: presentation.palette.clone(),
        },
        ShipCollapseSound(presentation.collapse_sound.clone()),
        ShipFeedbackSounds {
            lock_on: presentation.lock_on_sound.clone(),
            lock_off: presentation.lock_off_sound.clone(),
            radar_deny: presentation.radar_deny_sound.clone(),
            radar_retarget: presentation.radar_retarget_sound.clone(),
            safety_on: presentation.safety_on_sound.clone(),
            warn_lock: presentation.warn_lock_sound.clone(),
            ammo_dry: presentation.ammo_dry_sound.clone(),
            warn_hull: presentation.warn_hull_sound.clone(),
            kill_confirm: presentation.kill_confirm_sound.clone(),
            torpedo_closing: presentation.torpedo_closing_sound.clone(),
            rcs_loop: presentation.rcs_loop_sound.clone(),
        },
        ShipHullWarning(presentation.warn_hull_fraction.clamp(0.0, 1.0)),
    )
}

fn insert_spaceship_sections(
    add: On<Add<SpaceshipRootMarker>>,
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

    // ONE resolve, shared with the content lint and the editor preview. Errors
    // are logged and the rest still flies: a design naming no catalog entry
    // spawns an empty root, and a section whose prototype went missing is
    // skipped - the same log-and-carry-on contract this observer always had.
    let (design, errors) = resolve_ship_design(design_source, &game_designs, &game_sections);
    for error in &errors {
        error!("insert_spaceship_sections: entity {:?}: {}", entity, error);
    }

    // The design's own components. Inserted here rather than in the spawn
    // bundle because a Prototype design is not known until the catalog is
    // read; they land in the same command flush as the sections below, which
    // is the batch the skin derivation and the integrity graph both key off.
    commands.entity(entity).insert((
        hull_components(&design),
        ShipInventory::new(
            &items,
            design.cargo_capacity_g(),
            stock.stacks().map(|(item, count)| (item.clone(), count)),
        ),
    ));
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
            has_weapon |= matches!(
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
            thawed_sections.insert(section.id.clone(), spawned);
        }
    });
    let section_count = design_sections.len();
    // A thaw keeps the magazine's fill; the capacity is always fresh, off
    // THIS spawn's resolved section count, not the one the record froze with.
    let (spent, idle) = thawing
        .as_ref()
        .map_or((0.0, 0.0), |state| (state.rcs.spent, state.rcs.idle));
    commands.entity(entity).insert((
        ShipDesignSections(design_sections),
        RcsBudget {
            capacity: RcsBudget::capacity_for_sections(section_count),
            spent,
            idle,
            ..default()
        },
    ));

    match controller_config {
        SpaceshipController::None => {}
        SpaceshipController::Player(_) => {
            commands.entity(entity).insert(PlayerSpaceshipMarker);
        }
        SpaceshipController::AI(config) => {
            commands.entity(entity).insert(AISpaceshipMarker);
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
            if !has_weapon || config.non_combatant {
                commands.entity(entity).insert(AINonCombatant);
            }
            if let Some(fault) = patrol_stops_fault(config) {
                panic!("spaceship: {fault}");
            }
            if !config.patrol.is_empty() {
                // Engine boundary: the route is steered against avian
                // positions, so the waypoints cross once, at the spawn that
                // authored them. Every AI directive below does the same.
                commands.entity(entity).insert(AIPatrolRoute {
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
                commands
                    .entity(entity)
                    .insert(AIOrbitDirective { well: well.clone() });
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
                commands.entity(entity).insert(AILeash {
                    center,
                    radius: radius.to_engine(),
                });
            }
            // Absent means never, so an uninterruptible ship carries no
            // policy component at all and the mission systems skip it.
            if let Some(interruption) = config.order_interruption {
                commands.entity(entity).insert(interruption);
            }
            // Non-positive delays are "no grace" (documented on the field):
            // a zero timer would be born finished anyway, so the guard just
            // keeps the component off ships that never asked for one.
            if let Some(delay) = config.engage_delay {
                if delay > 0.0 {
                    commands.entity(entity).insert(AIEngageGrace::new(delay));
                }
            }
            // Same guard shape: a non-positive range would make the ship
            // blind, which no author means; the default range needs no
            // component at all.
            if let Some(range) = config.engage_range {
                if range > Meters::ZERO {
                    commands
                        .entity(entity)
                        .insert(AIEngageRange(range.to_engine()));
                }
            }
            // NOT the guard shape above: zero is meaningful here. A ship
            // that wants no clearance at all is a boarder or a rammer, and
            // it is the one authored value this field exists to make
            // sayable.
            if let Some(clearance) = config.standoff_clearance {
                commands
                    .entity(entity)
                    .insert(AIStandoffClearance(clearance.to_engine().max(0.0)));
            }
            if let Some(range) = config.pd_range {
                if range > Meters::ZERO {
                    commands
                        .entity(entity)
                        .insert(AIPointDefenseRange(range.to_engine()));
                }
            }
            // NOT the guard shape above: zero is meaningful here. A blind ship
            // is a thing an author asks for on purpose (a decoy, a derelict),
            // and the default reach arrives as the marker's own requirement,
            // so an authored value simply replaces it.
            if let Some(range) = config.sensor_range {
                commands
                    .entity(entity)
                    .insert(SensorRange(range.to_engine().max(0.0)));
            }
            if let Some(slack) = config.waypoint_slack {
                if slack > Meters::ZERO {
                    commands
                        .entity(entity)
                        .insert(AIWaypointSlack(slack.to_engine()));
                }
            }
            // NOT the guard shape above: zero is meaningful here. A patrol
            // that wants no daylight past its own skin is a miner who knows
            // the belt, and the hull's own radius still keeps the rock off
            // the plating.
            if let Some(margin) = config.avoid_margin {
                commands
                    .entity(entity)
                    .insert(FlightAvoidMargin(margin.to_engine().max(0.0)));
            }
            // NOT the guard shape above: zero is a meaningful margin here (the
            // hull's face on the mark), and it means the same thing on a spawn
            // as it does on a `MoveShipTo`. None inherits, Some(x) is used.
            if let Some(standoff) = config.arrival_standoff {
                commands
                    .entity(entity)
                    .insert(FlightArrivalStandoff(standoff.to_engine()));
            }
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
        if state.had_flight_computer {
            root.insert(HadFlightComputer);
        }
        if state.had_thruster {
            root.insert(HadThruster);
        }
        // The jobs resume where they froze. A plate job finds its section
        // among the ones this thaw spawned; the save check refused a job on
        // a section the ship did not keep.
        let repairs = std::mem::take(&mut state.repairs);
        if !repairs.is_empty() {
            root.insert(ShipRepairJobs(
                repairs
                    .into_iter()
                    .map(|job| job.restore(|id| thawed_sections.get(id).copied()))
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

#[cfg(test)]
mod tests {
    use nova_gameplay::test_support::test_items;

    use super::*;
    use crate::objects::ship_design::prelude::{
        ShipDesign, ShipDesignPrototype, ShipIntegrityConfig,
    };

    /// A save keeps the key of a section the ship has lost, so its rebuild
    /// binds the way it was; a live section's binding wins over the saved
    /// one, and an id no longer in the design drops out.
    #[test]
    fn a_save_keeps_the_binding_of_a_lost_design_section() {
        let key = |code| vec![InputSource::Keyboard(code)];
        let live = BTreeMap::from([("pdc_port".to_string(), key(KeyCode::KeyQ))]);
        let live_ids =
            std::collections::BTreeSet::from(["pdc_port".to_string(), "hull".to_string()]);
        let saved = BTreeMap::from([
            ("pdc_port".to_string(), key(KeyCode::KeyZ)),
            ("pdc_starboard".to_string(), key(KeyCode::KeyE)),
            ("retired_gun".to_string(), key(KeyCode::KeyR)),
        ]);
        let kept = keep_lost_bindings(
            live,
            &live_ids,
            ["hull", "pdc_port", "pdc_starboard"],
            &saved,
        );
        assert_eq!(
            kept,
            BTreeMap::from([
                ("pdc_port".to_string(), key(KeyCode::KeyQ)),
                ("pdc_starboard".to_string(), key(KeyCode::KeyE)),
            ])
        );
    }

    /// The AI controller config maps to the per-entity directive components
    /// exactly: patrol -> AIPatrolRoute, orbit -> AIOrbitDirective, absent
    /// fields insert nothing.
    #[test]
    fn ai_config_maps_to_directive_components() {
        let mut world = World::new();
        // The observer resolves each source against a catalog; these tests use
        // Inline hulls and sections, so empty catalogs are fine.
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let spawn = |world: &mut World, config: AIControllerConfig| {
            let entity = world
                .spawn((
                    // The observer reads the spawn Transform for the leash
                    // anchor; production ships get one from the base
                    // scenario bundle.
                    Transform::default(),
                    spaceship_scenario_object(SpaceshipConfig {
                        controller: SpaceshipController::AI(config),
                        ..default()
                    }),
                ))
                .id();
            world.flush();
            entity
        };

        let orbiter = spawn(
            &mut world,
            AIControllerConfig {
                orbit: Some(WellTargetType::Authored("planetoid".to_string())),
                ..default()
            },
        );
        let directive = world.entity(orbiter).get::<AIOrbitDirective>().unwrap();
        assert_eq!(
            directive.well,
            WellTargetType::Authored("planetoid".to_string())
        );
        assert!(world.entity(orbiter).get::<AIPatrolRoute>().is_none());
        assert!(world.entity(orbiter).contains::<AISpaceshipMarker>());

        let patroller = spawn(
            &mut world,
            AIControllerConfig {
                patrol: vec![Meters3::ZERO, Meters3::new(10.0, 0.0, 0.0)],
                ..default()
            },
        );
        assert!(world.entity(patroller).get::<AIOrbitDirective>().is_none());
        assert!(world.entity(patroller).get::<AIPatrolRoute>().is_some());

        // Both set: both components are inserted - the patrol route is
        // SHADOWED by the orbit's passive precedence (nova_gameplay), not
        // dropped, per the config doc's contract.
        let both = spawn(
            &mut world,
            AIControllerConfig {
                patrol: vec![Meters3::ZERO, Meters3::new(10.0, 0.0, 0.0)],
                patrol_stops: Vec::new(),
                orbit: Some(WellTargetType::Authored("planetoid".to_string())),
                leash: None,
                engage_delay: None,
                engage_range: None,
                sensor_range: None,
                standoff_clearance: None,
                pd_range: None,
                waypoint_slack: None,
                avoid_margin: None,
                non_combatant: false,
                order_interruption: None,
                arrival_standoff: None,
            },
        );
        assert!(world.entity(both).get::<AIOrbitDirective>().is_some());
        assert!(world.entity(both).get::<AIPatrolRoute>().is_some());

        // The detection and point-defense overrides map on; the default
        // inserts nothing (the orbiter above authored none).
        let watcher = spawn(
            &mut world,
            AIControllerConfig {
                engage_range: Some(Meters(16_000.0)),
                sensor_range: Some(Meters(40_000.0)),
                pd_range: Some(Meters(1_500.0)),
                standoff_clearance: Some(Meters(400.0)),
                waypoint_slack: Some(Meters(50.0)),
                avoid_margin: Some(Meters(600.0)),
                arrival_standoff: Some(Meters(100.0)),
                order_interruption: Some(AIOrderInterruption::OnDamage),
                ..default()
            },
        );
        assert_eq!(
            world.entity(watcher).get::<AIEngageRange>().map(|r| r.0),
            Some(1600.0),
            "16 km of detection is 1,600 world units"
        );
        assert_eq!(
            world.entity(watcher).get::<SensorRange>().map(|r| r.0),
            Some(4000.0),
            "40 km of reach is 4,000 world units"
        );
        assert_eq!(
            world
                .entity(watcher)
                .get::<AIPointDefenseRange>()
                .map(|r| r.0),
            Some(150.0)
        );
        assert_eq!(
            world.entity(watcher).get::<AIWaypointSlack>().map(|s| s.0),
            Some(5.0)
        );
        assert_eq!(
            world
                .entity(watcher)
                .get::<FlightAvoidMargin>()
                .map(|m| m.0),
            Some(60.0),
            "600 m of daylight past this hull's own skin is 60 world units"
        );
        assert_eq!(
            world
                .entity(watcher)
                .get::<AIStandoffClearance>()
                .map(|c| c.0),
            Some(40.0),
            "400 m of clearance between the two faces is 40 world units"
        );
        assert_eq!(
            world
                .entity(watcher)
                .get::<FlightArrivalStandoff>()
                .map(|s| **s),
            Some(10.0)
        );
        assert_eq!(
            world.entity(watcher).get::<AIOrderInterruption>(),
            Some(&AIOrderInterruption::OnDamage)
        );
        assert_eq!(
            world.entity(orbiter).get::<SensorRange>().map(|r| r.0),
            Some(AI_SENSOR_RANGE),
            "an unauthored reach is the engine's 20 km default, off the AI marker"
        );
        assert!(world.entity(orbiter).get::<AIEngageRange>().is_none());
        assert!(world.entity(orbiter).get::<AIPointDefenseRange>().is_none());
        assert!(world.entity(orbiter).get::<AIWaypointSlack>().is_none());
        assert!(world.entity(orbiter).get::<FlightAvoidMargin>().is_none());
        assert!(world.entity(orbiter).get::<AIStandoffClearance>().is_none());
        assert!(
            world
                .entity(orbiter)
                .get::<FlightArrivalStandoff>()
                .is_none(),
            "an unauthored margin inherits the global one, it does not pin it"
        );
        assert!(
            world.entity(orbiter).get::<AIOrderInterruption>().is_none(),
            "an unauthored policy is Never, which carries no component"
        );
    }

    /// Zero reach is a ship that sees nothing - a decoy, a derelict that must
    /// never react - and an author asks for it on purpose. It is NOT the
    /// absence of an override, so it cannot be dropped the way an empty
    /// engage range is.
    #[test]
    fn a_zero_sensor_range_is_a_blind_ship_not_an_unauthored_one() {
        let mut world = World::new();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);
        let blind = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    controller: SpaceshipController::AI(AIControllerConfig {
                        sensor_range: Some(Meters::ZERO),
                        ..default()
                    }),
                    ..default()
                }),
            ))
            .id();
        world.flush();
        assert_eq!(
            world.entity(blind).get::<SensorRange>().map(|r| r.0),
            Some(0.0),
            "a blind ship keeps the component and reaches nothing"
        );
    }

    /// Zero clearance is a ship that closes until the hulls meet - a
    /// boarder, a rammer - and it is the one value the field exists to make
    /// sayable, so the spawn path must not drop it the way it drops an empty
    /// engage range.
    #[test]
    fn a_zero_standoff_clearance_is_contact_not_an_unauthored_one() {
        let mut world = World::new();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);
        let boarder = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    controller: SpaceshipController::AI(AIControllerConfig {
                        standoff_clearance: Some(Meters::ZERO),
                        ..default()
                    }),
                    ..default()
                }),
            ))
            .id();
        world.flush();
        assert_eq!(
            world
                .entity(boarder)
                .get::<AIStandoffClearance>()
                .map(|c| c.0),
            Some(0.0),
            "a boarder keeps the component and asks for contact"
        );
    }

    /// Zero daylight is an authored answer, not a missing one: a miner who
    /// knows its belt asks to pass on its own skin, and the hull's live
    /// radius still keeps the rock off the plating.
    #[test]
    fn a_zero_avoid_margin_is_skin_clearance_not_an_unauthored_one() {
        let mut world = World::new();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);
        let miner = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    controller: SpaceshipController::AI(AIControllerConfig {
                        avoid_margin: Some(Meters::ZERO),
                        ..default()
                    }),
                    ..default()
                }),
            ))
            .id();
        world.flush();
        assert_eq!(
            world.entity(miner).get::<FlightAvoidMargin>().map(|m| m.0),
            Some(0.0),
            "the miner keeps the component and asks for its own skin"
        );
    }

    /// Zero is a margin, not an absence: it parks the hull's own face on the
    /// mark. The spawn path used to drop it silently while the `MoveShipTo`
    /// path honored it, so the same authored number meant two things.
    #[test]
    fn a_zero_arrival_standoff_is_authored_not_dropped() {
        let mut world = World::new();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let ship = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    controller: SpaceshipController::AI(AIControllerConfig {
                        arrival_standoff: Some(Meters::ZERO),
                        ..default()
                    }),
                    ..default()
                }),
            ))
            .id();
        world.flush();

        assert_eq!(
            world
                .entity(ship)
                .get::<FlightArrivalStandoff>()
                .map(|s| **s),
            Some(0.0),
            "Some(0) is used, exactly as it is on a MoveShipTo"
        );
    }

    #[test]
    fn an_unarmed_ai_ship_is_flagged_non_combatant() {
        let mut world = World::new();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let turret_section = || SpaceshipSectionConfig {
            id: "turret".to_string(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            source: SectionSource::Inline(SectionConfig {
                base: BaseSectionConfig {
                    id: "turret".to_string(),
                    ..default()
                },
                kind: SectionKind::Turret(TurretSectionConfig::default()),
            }),
        };
        let spawn = |world: &mut World, controller, sections| {
            let entity = world
                .spawn((
                    Transform::default(),
                    spaceship_scenario_object(SpaceshipConfig {
                        controller,
                        design: ShipDesignSource::Inline(ShipDesign {
                            sections,
                            ..default()
                        }),
                        ..default()
                    }),
                ))
                .id();
            world.flush();
            entity
        };

        let unarmed = spawn(
            &mut world,
            SpaceshipController::AI(AIControllerConfig::default()),
            vec![],
        );
        assert!(
            world.entity(unarmed).contains::<AINonCombatant>(),
            "an unarmed AI ship must be a non-combatant"
        );

        let armed = spawn(
            &mut world,
            SpaceshipController::AI(AIControllerConfig::default()),
            vec![turret_section()],
        );
        assert!(
            !world.entity(armed).contains::<AINonCombatant>(),
            "an armed AI ship must NOT be a non-combatant"
        );

        // A player ship, unarmed, is not an AI ship at all - no tag.
        let player = spawn(
            &mut world,
            SpaceshipController::Player(PlayerControllerConfig::default()),
            vec![],
        );
        assert!(!world.entity(player).contains::<AINonCombatant>());

        // The asked-for case: armed, and told to stand down anyway.
        let escort = spawn(
            &mut world,
            SpaceshipController::AI(AIControllerConfig {
                non_combatant: true,
                ..default()
            }),
            vec![turret_section()],
        );
        assert!(
            world.entity(escort).contains::<AINonCombatant>(),
            "an armed AI ship authored non_combatant must stand down"
        );
        assert!(
            world.entity(escort).contains::<AISpaceshipMarker>(),
            "and it is still an AI ship: it flies its own routine"
        );
    }

    /// A neutralized armed AI ship stands down through the AI's own
    /// `Add<NeutralizedMarker>` reaction, and a frozen copy of it thaws
    /// standing down the same way.
    #[test]
    fn a_neutralized_ai_ship_thaws_standing_down() {
        let mut app = App::new();
        app.add_plugins(SpaceshipAIInputPlugin);
        let world = app.world_mut();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let ship = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    controller: SpaceshipController::AI(AIControllerConfig::default()),
                    design: ShipDesignSource::Inline(ShipDesign {
                        sections: vec![SpaceshipSectionConfig {
                            id: "turret".to_string(),
                            position: Vec3::ZERO,
                            rotation: Quat::IDENTITY,
                            source: SectionSource::Inline(SectionConfig {
                                base: BaseSectionConfig {
                                    id: "turret".to_string(),
                                    ..default()
                                },
                                kind: SectionKind::Turret(TurretSectionConfig::default()),
                            }),
                        }],
                        ..default()
                    }),
                    ..default()
                }),
            ))
            .id();
        world.flush();
        world.entity_mut(ship).insert(NeutralizedMarker);
        world.flush();
        assert!(world.entity(ship).contains::<AINonCombatant>());

        let frozen = freeze_ship(world, ship).expect("a settled ship freezes");
        world.entity_mut(ship).despawn();
        let mut commands = world.commands();
        let mut thawed = commands.spawn(Transform::default());
        thaw_ship(&mut thawed, frozen);
        let thawed = thawed.id();
        world.flush();

        assert!(world.entity(thawed).contains::<NeutralizedMarker>());
        assert!(
            world.entity(thawed).contains::<AINonCombatant>(),
            "a thawed neutralized AI ship must stand down again"
        );
    }

    /// A ship's salvage pool and its neutralize latch are game state: after a
    /// freeze, a RON round trip and a thaw the pool holds the same stacks and
    /// the same count of canisters already dropped, and the latch is still
    /// set, so a Load neither loses the parts its lost sections left, nor
    /// drops them a second time, nor resets the ship's canister budget. A
    /// fresh hull thaws with an empty pool, no count and no latch.
    #[test]
    fn a_ships_salvage_pool_and_its_release_latch_survive_a_save_and_load() {
        let mut world = World::new();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);
        let spawn = |world: &mut World| {
            let ship = world
                .spawn((
                    Transform::default(),
                    spaceship_scenario_object(SpaceshipConfig {
                        design: ShipDesignSource::Inline(ShipDesign {
                            sections: vec![SpaceshipSectionConfig {
                                id: "hull".to_string(),
                                position: Vec3::ZERO,
                                rotation: Quat::IDENTITY,
                                source: SectionSource::Inline(SectionConfig {
                                    base: BaseSectionConfig {
                                        id: "hull".to_string(),
                                        ..default()
                                    },
                                    kind: SectionKind::Hull(HullSectionConfig::default()),
                                }),
                            }],
                            ..default()
                        }),
                        ..default()
                    }),
                ))
                .id();
            world.flush();
            ship
        };
        let round_trip = |world: &mut World, ship: Entity| {
            let frozen = freeze_ship(world, ship).expect("a settled ship freezes");
            let frozen: FrozenShip =
                ron::from_str(&ron::to_string(&frozen).expect("a frozen ship writes"))
                    .expect("a frozen ship reads back");
            world.entity_mut(ship).despawn();
            let mut commands = world.commands();
            let mut thawed = commands.spawn(Transform::default());
            thaw_ship(&mut thawed, frozen);
            let thawed = thawed.id();
            world.flush();
            thawed
        };

        let ship = spawn(&mut world);
        let mut pool = ShipSalvage::default();
        pool.add(&ItemDesignId::from("Frame"), 3);
        pool.add(&ItemDesignId::from("Nozzle"), 1);
        pool.record_drop(2);
        world
            .entity_mut(ship)
            .insert((pool.clone(), SalvageReleasedMarker));
        let thawed = round_trip(&mut world, ship);
        assert_eq!(world.get::<ShipSalvage>(thawed), Some(&pool));
        let back = world.get::<ShipSalvage>(thawed).expect("a pool");
        assert_eq!(
            (back.dropped_canisters(), back.canister_budget()),
            (2, 1),
            "the count came back with it"
        );
        assert!(world.entity(thawed).contains::<SalvageReleasedMarker>());

        let fresh = spawn(&mut world);
        let thawed = round_trip(&mut world, fresh);
        assert_eq!(
            world.get::<ShipSalvage>(thawed),
            Some(&ShipSalvage::default())
        );
        assert!(!world.entity(thawed).contains::<SalvageReleasedMarker>());
    }

    /// A save keeps a running plate job by its section's design id, a
    /// running rescue call by its station and a craft queue by its recipe
    /// ids and the items it holds: after a RON round trip and a thaw the
    /// plate job works on the thawed section and fits its last plate on
    /// time, the call keeps its clock and comes due on time, the queue
    /// finishes its last batch from its held inputs on its saved clock, and
    /// a running consumable keeps its item and clock.
    #[test]
    fn a_running_plate_job_rescue_call_and_craft_queue_resume_after_a_save_and_load() {
        use std::time::Duration;

        use bevy::{ecs::message::Messages, time::TimeUpdateStrategy};

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            PLATE_REPAIR_SECS,
        )));
        app.world_mut()
            .resource_mut::<Time<Virtual>>()
            .set_max_delta(Duration::from_secs(60));
        app.add_message::<RepairJobEnded>();
        app.add_message::<RescueCallEnded>();
        app.add_message::<CraftJobEnded>();
        app.add_systems(
            Update,
            (
                advance_ship_repair_jobs,
                advance_ship_rescue_call,
                advance_ship_craft_queues.after(advance_ship_repair_jobs),
            ),
        );
        let items = test_items();
        let rounds = ItemDesignId::from(ItemRoleType::PdcRound);
        let recipe = RecipeDesign {
            id: RecipeDesignId::from("test/pdc_round"),
            inputs: vec![
                (ItemRoleType::IronOre.into(), 1),
                (ItemRoleType::StoneOre.into(), 1),
            ],
            output: (rounds.clone(), 100),
            duration_secs: 3.0 * PLATE_REPAIR_SECS,
            site: CraftSiteType::Ship,
            tier: CraftTierType::T1,
        };
        let world = app.world_mut();
        world.insert_resource(GameRecipes::new([recipe.clone()]));
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(items.clone());
        world.add_observer(insert_spaceship_sections);

        let hull = |id: &str, z| SpaceshipSectionConfig {
            id: id.to_string(),
            position: Vec3::new(0.0, 0.0, z),
            rotation: Quat::IDENTITY,
            source: SectionSource::Inline(SectionConfig {
                base: BaseSectionConfig {
                    id: id.to_string(),
                    health: 100.0,
                    ..default()
                },
                kind: SectionKind::Hull(HullSectionConfig::default()),
            }),
        };
        let ship = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    controller: SpaceshipController::Player(PlayerControllerConfig::default()),
                    design: ShipDesignSource::Inline(ShipDesign {
                        sections: vec![hull("bow", 0.0), hull("aft", 1.0)],
                        ..default()
                    }),
                    ..default()
                }),
            ))
            .id();
        world.flush();
        let section = |world: &World, ship: Entity, id: &str| {
            world
                .entity(ship)
                .get::<Children>()
                .expect("the ship has sections")
                .iter()
                .find(|child| {
                    world
                        .get::<EntityId>(*child)
                        .is_some_and(|section_id| section_id.0 == id)
                })
                .unwrap_or_else(|| panic!("section {id} is live"))
        };
        let plate = ItemDesignId::from(ItemRoleType::HullPlate);
        let bow = section(world, ship, "bow");
        world.get_mut::<Health>(bow).unwrap().current = 50.0;
        world
            .entity_mut(ship)
            .insert(ShipInventory::new(&items, 1_000_000, [(plate.clone(), 1)]));
        let mut job = RepairJob::plates(bow, "HULL-1".to_string(), 2);
        job.work = RepairWorkType::Plates {
            section: bow,
            queued: 2,
            spent: 1,
        };
        job.elapsed_secs = 1.0;
        let station = GeneratedBodyId::new(SectorCoord::new(2, 0, -1), "cluster_station", 0);
        let mut call = ShipRescueCall::new(
            station.clone(),
            CivilizationId {
                world_seed: 7,
                node: [1, 0, 0],
            },
            Meters3::new(10.0, 20.0, 30.0),
            vec![RescueRebuild {
                section: "aft".to_string(),
                code: "HULL-2".to_string(),
            }],
        );
        call.elapsed_secs = RESCUE_SECS - 2.0 * PLATE_REPAIR_SECS;
        let craft = ShipCraftQueue {
            steps: vec![CraftQueueStep {
                id: 4,
                recipe: recipe.id.clone(),
                queued: 2,
                done: 1,
                elapsed_secs: recipe.duration_secs - PLATE_REPAIR_SECS,
                parent: None,
                feeds: 0,
                held: [
                    (ItemRoleType::IronOre.into(), 1),
                    (ItemRoleType::StoneOre.into(), 1),
                ]
                .into(),
            }],
            next_id: 5,
        };
        let effect = ShipConsumableEffect {
            item: ItemDesignId::from("RepairKit"),
            elapsed_secs: 3.5,
        };
        world.entity_mut(ship).insert((
            ShipRepairJobs(vec![job]),
            call.clone(),
            craft.clone(),
            effect.clone(),
        ));

        let frozen = freeze_ship(world, ship).expect("a settled ship freezes");
        let frozen: FrozenShip =
            ron::from_str(&ron::to_string(&frozen).expect("a frozen ship writes"))
                .expect("a frozen ship reads back");
        world.entity_mut(ship).despawn();
        let mut commands = world.commands();
        let mut thawed = commands.spawn(Transform::default());
        thaw_ship(&mut thawed, frozen);
        let thawed = thawed.id();
        world.flush();

        let bow = section(world, thawed, "bow");
        let jobs = world
            .get::<ShipRepairJobs>(thawed)
            .expect("the jobs resume");
        assert_eq!(
            jobs.0[0].work,
            RepairWorkType::Plates {
                section: bow,
                queued: 2,
                spent: 1,
            },
            "the plate job works on the thawed section"
        );
        assert_eq!(jobs.0[0].elapsed_secs, 1.0);
        assert_eq!(world.get::<ShipRescueCall>(thawed), Some(&call));
        assert_eq!(world.get::<ShipCraftQueue>(thawed), Some(&craft));
        assert_eq!(world.get::<ShipConsumableEffect>(thawed), Some(&effect));

        // The first frame's delta is zero; the next fits the last plate.
        app.update();
        app.update();
        let world = app.world_mut();
        assert!(world.get::<ShipRepairJobs>(thawed).unwrap().0.is_empty());
        assert_eq!(
            world.get::<Health>(bow).unwrap().current,
            50.0 + HULL_PLATE_HEALTH
        );
        assert_eq!(world.get::<ShipInventory>(thawed).unwrap().count(&plate), 0);
        let ends: Vec<RepairJobEndType> = world
            .resource_mut::<Messages<RepairJobEnded>>()
            .drain()
            .map(|ended| ended.end)
            .collect();
        assert_eq!(ends, vec![RepairJobEndType::Repaired { plates: 2 }]);
        assert!(world.get::<ShipCraftQueue>(thawed).is_none());
        assert_eq!(
            world.get::<ShipInventory>(thawed).unwrap().count(&rounds),
            100
        );
        let crafted: Vec<CraftJobEndType> = world
            .resource_mut::<Messages<CraftJobEnded>>()
            .drain()
            .map(|ended| ended.end)
            .collect();
        assert_eq!(crafted, vec![CraftJobEndType::Crafted { batches: 2 }]);
        assert!(!world.get::<ShipRescueCall>(thawed).unwrap().is_due());
        app.update();
        let call = app.world().get::<ShipRescueCall>(thawed).unwrap();
        assert!(call.is_due(), "the call comes due on its saved clock");
        assert_eq!(call.station, station);
    }

    /// A leashed AI ship keeps its leash centre through a freeze, a save and
    /// a thaw: the thaw's own wiring seeds a leash on the pose the ship
    /// thaws at, and the frozen one replaces it.
    #[test]
    fn a_leashed_ai_ship_keeps_its_leash_centre_through_a_save_and_a_thaw() {
        let mut app = App::new();
        app.add_plugins((SpaceshipAIInputPlugin, NovaFlightPlugin));
        let world = app.world_mut();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let ship = world
            .spawn((
                Transform::from_xyz(500.0, 0.0, 0.0),
                spaceship_scenario_object(SpaceshipConfig {
                    controller: SpaceshipController::AI(AIControllerConfig {
                        leash: Some(Meters(8_000.0)),
                        ..default()
                    }),
                    ..default()
                }),
            ))
            .id();
        world.flush();
        let spawned = world
            .get::<AILeash>(ship)
            .cloned()
            .expect("a leashed controller tethers the ship");
        assert_eq!(spawned.center, Vec3::new(500.0, 0.0, 0.0));

        let frozen = freeze_ship(world, ship).expect("a settled ship freezes");
        let frozen: FrozenShip =
            ron::from_str(&ron::to_string(&frozen).expect("a frozen ship writes"))
                .expect("a frozen ship reads back");
        world.entity_mut(ship).despawn();
        let mut commands = world.commands();
        // The hull drifted before its cell froze it.
        let mut thawed = commands.spawn(Transform::from_xyz(2_000.0, 0.0, 0.0));
        thaw_ship(&mut thawed, frozen);
        let thawed = thawed.id();
        world.flush();

        let leash = world
            .get::<AILeash>(thawed)
            .expect("the thawed ship is tethered");
        assert_eq!(
            (leash.center, leash.radius),
            (spawned.center, spawned.radius),
            "the tether stays on the territory the ship was spawned to hold"
        );
    }

    /// A ship saved mid-leg on a helm Move (an escort job's hauler, a
    /// station visitor flying clear) loads still flying that leg: the same
    /// mark, latches, displaced standoff, autopilot phase, flip latch,
    /// detour corner and cruise cap, so its installer does not order it
    /// again from where it stands. Through the save RON, and a second save
    /// equals the first.
    #[test]
    fn a_ship_saved_mid_move_loads_flying_the_same_leg() {
        let mut app = App::new();
        app.add_plugins((SpaceshipAIInputPlugin, NovaFlightPlugin));
        let world = app.world_mut();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let ship = world
            .spawn((
                Transform::from_xyz(500.0, 0.0, 0.0),
                spaceship_scenario_object(SpaceshipConfig {
                    controller: SpaceshipController::AI(AIControllerConfig::default()),
                    ..default()
                }),
            ))
            .id();
        world.flush();
        let mark = Vec3::new(4_000.0, 120.0, -900.0);
        let autopilot = Autopilot {
            action: AutopilotAction::GotoPos { position: mark },
            phase: AutopilotPhase::Burn,
            flip_marker_consumed: true,
            detour: Some(Vec3::new(2_000.0, 300.0, -400.0)),
        };
        world.entity_mut(ship).insert((
            ShipHelmOrder::new(
                "hauler_leg".to_string(),
                ShipOrderDirective::Move {
                    position: mark,
                    arrival_standoff: Some(25.0),
                },
            ),
            ShipOrderHelmAuthority,
            ShipOrderEngaged,
            SuspendedArrivalStandoff(Some(8.0)),
            FlightArrivalStandoff(25.0),
            autopilot,
            FlightCruiseCap(12.0),
            ShipOrderReports::default(),
        ));

        let frozen = freeze_ship(world, ship).expect("a settled ship freezes");
        frozen.validate_helm().expect("a helm wrote this record");
        let saved = ron::to_string(&frozen).expect("a frozen ship writes");
        world.entity_mut(ship).despawn();
        let mut commands = world.commands();
        let mut thawed = commands.spawn(Transform::from_xyz(500.0, 0.0, 0.0));
        thaw_ship(
            &mut thawed,
            ron::from_str(&saved).expect("a frozen ship reads back"),
        );
        let thawed = thawed.id();
        world.flush();

        let loaded = world.entity(thawed);
        let order = loaded.get::<ShipHelmOrder>().expect("the order loads");
        assert_eq!(order.key, "hauler_leg");
        assert_eq!(
            order.directive,
            ShipOrderDirective::Move {
                position: mark,
                arrival_standoff: Some(25.0),
            }
        );
        assert!(loaded.contains::<ShipOrderHelmAuthority>());
        assert!(loaded.contains::<ShipOrderEngaged>());
        assert!(!loaded.contains::<ShipOrderReported>());
        assert!(!loaded.contains::<AIOrderInterrupted>());
        assert_eq!(
            loaded.get::<SuspendedArrivalStandoff>(),
            Some(&SuspendedArrivalStandoff(Some(8.0)))
        );
        assert_eq!(
            loaded.get::<FlightArrivalStandoff>().map(|s| s.0),
            Some(25.0)
        );
        assert_eq!(
            loaded.get::<Autopilot>(),
            Some(&autopilot),
            "the leg flies on"
        );
        assert_eq!(loaded.get::<FlightCruiseCap>().map(|cap| cap.0), Some(12.0));

        let resaved =
            ron::to_string(&freeze_ship(world, thawed).expect("the loaded ship freezes")).unwrap();
        assert_eq!(resaved, saved, "a second save equals the first");
    }

    /// A script's helm orders on an AI ship survive a save: a Patrol on its
    /// second leg flies that leg on, an Align keeps its aim and its settled
    /// latch, a Stop keeps its brake, and the script's engage and
    /// point-defence ranges stay retuned. A second save equals the first.
    #[test]
    fn a_ship_saved_under_a_script_order_loads_under_the_same_order() {
        let mut app = App::new();
        app.add_plugins((SpaceshipAIInputPlugin, NovaFlightPlugin));
        let world = app.world_mut();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let waypoints = vec![Vec3::new(100.0, 0.0, 0.0), Vec3::new(0.0, 0.0, -300.0)];
        let orders = [
            (
                ShipHelmOrder::new(
                    "sweep".to_string(),
                    ShipOrderDirective::Patrol {
                        waypoints: waypoints.clone(),
                        leg: 1,
                    },
                ),
                Some(AutopilotAction::GotoPos {
                    position: waypoints[1],
                }),
            ),
            (
                ShipHelmOrder::new(
                    "face".to_string(),
                    ShipOrderDirective::Align {
                        look_at: Vec3::new(0.0, 50.0, -900.0),
                        tolerance: 0.05,
                    },
                ),
                None,
            ),
            (
                ShipHelmOrder::new("halt".to_string(), ShipOrderDirective::Stop),
                Some(AutopilotAction::Stop),
            ),
        ];
        for (order, action) in orders {
            let ship = world
                .spawn((
                    Transform::from_xyz(500.0, 0.0, 0.0),
                    spaceship_scenario_object(SpaceshipConfig {
                        controller: SpaceshipController::AI(AIControllerConfig::default()),
                        ..default()
                    }),
                ))
                .id();
            world.flush();
            let directive = order.directive.clone();
            world.entity_mut(ship).insert((
                order,
                ShipOrderHelmAuthority,
                ShipOrderEngaged,
                ShipOrderReports::default(),
                AIEngageRange(123.0),
                AIPointDefenseRange(45.0),
            ));
            let autopilot = action.map(|action| Autopilot {
                action,
                phase: AutopilotPhase::Burn,
                flip_marker_consumed: false,
                detour: None,
            });
            if let Some(autopilot) = autopilot {
                world.entity_mut(ship).insert(autopilot);
            } else {
                world.entity_mut(ship).insert((
                    ScriptedAlign {
                        look_at: Vec3::new(0.0, 50.0, -900.0),
                        tolerance: 0.05,
                    },
                    ScriptedAlignSettled,
                ));
            }

            let saved = ron::to_string(&freeze_ship(world, ship).expect("a settled ship freezes"))
                .expect("a frozen ship writes");
            world.entity_mut(ship).despawn();
            let mut commands = world.commands();
            let mut thawed = commands.spawn(Transform::from_xyz(500.0, 0.0, 0.0));
            thaw_ship(
                &mut thawed,
                ron::from_str(&saved).expect("a frozen ship reads back"),
            );
            let thawed = thawed.id();
            world.flush();

            let loaded = world.entity(thawed);
            assert_eq!(
                loaded.get::<ShipHelmOrder>().map(|order| &order.directive),
                Some(&directive),
                "the script's order loads"
            );
            assert!(loaded.contains::<ShipOrderHelmAuthority>());
            assert!(loaded.contains::<ShipOrderEngaged>());
            assert_eq!(
                loaded.get::<Autopilot>(),
                autopilot.as_ref(),
                "the leg flies on"
            );
            assert_eq!(
                loaded.contains::<ScriptedAlignSettled>(),
                autopilot.is_none(),
                "an Align keeps its settled latch"
            );
            assert_eq!(
                loaded.get::<AIEngageRange>().map(|range| range.0),
                Some(123.0)
            );
            assert_eq!(
                loaded.get::<AIPointDefenseRange>().map(|range| range.0),
                Some(45.0)
            );
            let resaved =
                ron::to_string(&freeze_ship(world, thawed).expect("it freezes again")).unwrap();
            assert_eq!(resaved, saved, "a second save equals the first");
            world.entity_mut(thawed).despawn();
        }
    }

    /// A frozen ship keeps its RCS magazine's spent and idle readings, and
    /// the terminal state its own neutralized brake reached, through freeze
    /// and thaw: the thaw inserts the brake before `NeutralizedMarker` in
    /// the same command sequence, so `nova_ship`'s real
    /// `Add<NeutralizedMarker>` observer's `try_insert_if_new` sees it
    /// already present and never restarts it at `Braking`.
    #[test]
    fn a_frozen_ship_keeps_its_rcs_and_terminal_brake_through_freeze_and_thaw() {
        let mut app = App::new();
        app.add_plugins((SpaceshipAIInputPlugin, NovaFlightPlugin));
        let world = app.world_mut();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let ship = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    controller: SpaceshipController::AI(AIControllerConfig::default()),
                    ..default()
                }),
            ))
            .id();
        world.flush();
        world.entity_mut(ship).insert(NeutralizedMarker);
        world.flush();
        assert_eq!(
            world.entity(ship).get::<NeutralizedBrakeType>(),
            Some(&NeutralizedBrakeType::Braking),
            "the real observer engages the brake on the live ship"
        );
        // The terminal state the brake system would leave it in, set by
        // hand: running that system needs a physics world this fixture does
        // not build.
        *world
            .entity_mut(ship)
            .get_mut::<NeutralizedBrakeType>()
            .unwrap() = NeutralizedBrakeType::RcsEmpty;
        {
            let mut entity = world.entity_mut(ship);
            let mut rcs = entity.get_mut::<RcsBudget>().unwrap();
            rcs.spent = 42.0;
            rcs.idle = 7.5;
        }

        let frozen = freeze_ship(world, ship).expect("a settled ship freezes");
        world.entity_mut(ship).despawn();
        let mut commands = world.commands();
        let mut thawed = commands.spawn(Transform::default());
        thaw_ship(&mut thawed, frozen);
        let thawed = thawed.id();
        world.flush();

        let rcs = world.entity(thawed).get::<RcsBudget>().unwrap();
        assert_eq!((rcs.spent, rcs.idle), (42.0, 7.5));
        assert_eq!(
            world.entity(thawed).get::<NeutralizedBrakeType>(),
            Some(&NeutralizedBrakeType::RcsEmpty),
            "the real observer's try_insert_if_new must not restart the brake at Braking"
        );
    }

    /// A hull keeps who last hit it, the player's fresh kill credit, and an
    /// armed Neutral the ship it answers, through freeze, the save RON and
    /// thaw: the thawed hull names the same live ship by its id, with the
    /// same seconds left of [`LAST_ATTACKER_WINDOW`], so kill credit inside
    /// the window is the shooter's after a Load. A second freeze writes the
    /// same record.
    #[test]
    fn a_frozen_ship_keeps_its_last_attacker_and_retaliation_through_freeze_and_thaw() {
        let mut app = App::new();
        app.add_plugins((
            bevy::time::TimePlugin,
            SpaceshipAIInputPlugin,
            NovaFlightPlugin,
        ));
        let world = app.world_mut();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        // The AI's line-of-sight checks read the collider trees.
        world.init_resource::<avian3d::collider_tree::ColliderTrees>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);
        let ai_ship = |world: &mut World, id: &str| {
            world
                .spawn((
                    Transform::default(),
                    EntityId(id.to_string()),
                    spaceship_scenario_object(SpaceshipConfig {
                        controller: SpaceshipController::AI(AIControllerConfig::default()),
                        allegiance: Some(Allegiance::Neutral),
                        ..default()
                    }),
                ))
                .id()
        };
        let shooter = ai_ship(world, "shooter");
        let ship = ai_ship(world, "hull");
        world.flush();
        app.update();
        let world = app.world_mut();
        let now = world.resource::<Time<Virtual>>().elapsed_secs_f64();
        world.entity_mut(ship).insert((
            LastAttacker {
                attacker: shooter,
                at: now - 12.0,
            },
            PlayerKillCredit {
                at_secs: now as f32 - 0.25,
            },
            RetaliationTarget(Some(shooter)),
        ));

        let frozen = freeze_ship(world, ship).expect("a settled ship freezes");
        let written = ron::to_string(&frozen).expect("a frozen ship writes");
        let frozen: FrozenShip = ron::from_str(&written).expect("a frozen ship reads back");
        world.entity_mut(ship).despawn();
        let mut commands = world.commands();
        let mut thawed = commands.spawn((Transform::default(), EntityId("hull".to_string())));
        thaw_ship(&mut thawed, frozen);
        let thawed = thawed.id();
        world.flush();
        // As a Load names them once its window stands, on a held clock.
        resolve_thawed_ship_refs(world, true);

        let now = world.resource::<Time<Virtual>>().elapsed_secs_f64();
        let last = world
            .get::<LastAttacker>(thawed)
            .expect("the thawed hull remembers who hit it");
        assert_eq!(last.attacker, shooter, "the same live shooter");
        assert!(
            (now - last.at - 12.0).abs() < 1e-6,
            "twelve seconds since the hit, as at the freeze: {}",
            now - last.at
        );
        assert_eq!(
            now as f32 - world.get::<PlayerKillCredit>(thawed).unwrap().at_secs,
            0.25,
            "the player's kill credit keeps the rest of its window"
        );
        assert_eq!(
            world.get::<RetaliationTarget>(thawed),
            Some(&RetaliationTarget(Some(shooter))),
            "the Neutral still answers the ship that provoked it"
        );
        let again = ron::to_string(&freeze_ship(world, thawed).expect("a settled ship freezes"))
            .expect("a frozen ship writes");
        assert_eq!(again, written, "a second freeze writes the same record");
    }

    /// A thruster the player gave its own key in the Ship pane keeps that
    /// key through a save and load; a thruster with no own key loads with no
    /// binding, so it fires on the Main Drive.
    #[test]
    fn a_thruster_keeps_its_own_key_through_a_save_and_the_rest_stay_on_the_main_drive() {
        let mut world = World::new();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let thruster = |id: &str, z| SpaceshipSectionConfig {
            id: id.to_string(),
            position: Vec3::new(0.0, 0.0, z),
            rotation: Quat::IDENTITY,
            source: SectionSource::Inline(SectionConfig {
                base: BaseSectionConfig {
                    id: id.to_string(),
                    ..default()
                },
                kind: SectionKind::Thruster(ThrusterSectionConfig::default()),
            }),
        };
        let ship = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    controller: SpaceshipController::Player(PlayerControllerConfig::default()),
                    design: ShipDesignSource::Inline(ShipDesign {
                        sections: vec![
                            thruster("engine_port", 0.0),
                            thruster("engine_starboard", 1.0),
                        ],
                        ..default()
                    }),
                    ..default()
                }),
            ))
            .id();
        world.flush();
        let section = |world: &World, ship: Entity, id: &str| {
            world
                .entity(ship)
                .get::<Children>()
                .expect("the ship has sections")
                .iter()
                .find(|child| {
                    world
                        .entity(*child)
                        .get::<EntityId>()
                        .is_some_and(|section_id| section_id.0 == id)
                })
                .unwrap_or_else(|| panic!("section {id} is live"))
        };
        // The Ship pane's rebind writes the live section only, not the
        // root's authored table.
        let key = vec![InputSource::Keyboard(KeyCode::KeyJ)];
        let port = section(&world, ship, "engine_port");
        world
            .entity_mut(port)
            .insert(SpaceshipThrusterInputBinding(key.clone()));

        let frozen = freeze_ship(&world, ship).expect("a settled ship freezes");
        let SpaceshipController::Player(config) = &frozen.controller else {
            panic!("the controller stays the player's");
        };
        assert_eq!(
            config.input_mapping,
            BTreeMap::from([("engine_port".to_string(), key.clone())])
        );
        world.entity_mut(ship).despawn();
        let mut commands = world.commands();
        let mut thawed = commands.spawn(Transform::default());
        thaw_ship(&mut thawed, frozen);
        let thawed = thawed.id();
        world.flush();

        let port = section(&world, thawed, "engine_port");
        assert_eq!(
            world
                .entity(port)
                .get::<SpaceshipThrusterInputBinding>()
                .map(|binding| binding.0.clone()),
            Some(key)
        );
        let starboard = section(&world, thawed, "engine_starboard");
        assert!(
            !world
                .entity(starboard)
                .contains::<SpaceshipThrusterInputBinding>(),
            "a thruster with no own key must load on the Main Drive"
        );
    }

    /// A derelict keeps its hull and docking ports live and spawns every
    /// other section inactive; the same design spawned intact keeps every
    /// section live.
    #[test]
    fn a_derelict_spawns_every_section_but_hull_and_docking_inactive() {
        let mut world = World::new();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let kinds = [
            ("hull", SectionKind::Hull(HullSectionConfig::default())),
            (
                "turret",
                SectionKind::Turret(TurretSectionConfig::default()),
            ),
            (
                "thruster",
                SectionKind::Thruster(ThrusterSectionConfig::default()),
            ),
            (
                "controller",
                SectionKind::Controller(ControllerSectionConfig::default()),
            ),
            (
                "dock",
                SectionKind::Docking(DockingSectionConfig::default()),
            ),
        ];
        let design = ShipDesign {
            sections: kinds
                .into_iter()
                .enumerate()
                .map(|(index, (id, kind))| SpaceshipSectionConfig {
                    id: id.to_string(),
                    position: Vec3::new(0.0, 0.0, index as f32),
                    rotation: Quat::IDENTITY,
                    source: SectionSource::Inline(SectionConfig {
                        base: BaseSectionConfig {
                            id: id.to_string(),
                            ..default()
                        },
                        kind,
                    }),
                })
                .collect(),
            ..default()
        };
        let ship = || {
            (
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    design: ShipDesignSource::Inline(design.clone()),
                    ..default()
                }),
            )
        };
        let derelict = world.spawn((ship(), DerelictShipMarker)).id();
        let intact = world.spawn(ship()).id();
        world.flush();

        let mut inactive = |root: Entity| {
            let mut ids: Vec<String> = world
                .query::<(&EntityId, &ChildOf, Has<SectionInactiveMarker>)>()
                .iter(&world)
                .filter(|(_, child_of, inactive)| child_of.parent() == root && *inactive)
                .map(|(id, ..)| id.0.clone())
                .collect();
            ids.sort();
            ids
        };
        assert_eq!(
            inactive(derelict),
            ["controller", "thruster", "turret"],
            "a derelict must spawn every section but hull and docking inactive"
        );
        assert!(
            inactive(intact).is_empty(),
            "an intact ship must spawn every section live"
        );
    }

    /// The arrival grace wires from config to component only for positive
    /// delays: Some(5) inserts, Some(0)/None do not.
    #[test]
    fn engage_delay_inserts_the_grace_only_when_positive() {
        let mut world = World::new();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);
        let spawn = |world: &mut World, config: AIControllerConfig| {
            let entity = world
                .spawn((
                    Transform::default(),
                    spaceship_scenario_object(SpaceshipConfig {
                        controller: SpaceshipController::AI(config),
                        ..default()
                    }),
                ))
                .id();
            world.flush();
            entity
        };

        let graced = spawn(
            &mut world,
            AIControllerConfig {
                engage_delay: Some(5.0),
                ..default()
            },
        );
        let grace = world.entity(graced).get::<AIEngageGrace>().unwrap();
        assert!((grace.timer.duration() - 5.0).abs() < f32::EPSILON);

        let zero = spawn(
            &mut world,
            AIControllerConfig {
                engage_delay: Some(0.0),
                ..default()
            },
        );
        assert!(
            world.entity(zero).get::<AIEngageGrace>().is_none(),
            "non-positive delays mean no grace"
        );

        let none = spawn(&mut world, AIControllerConfig::default());
        assert!(world.entity(none).get::<AIEngageGrace>().is_none());
    }

    /// The collapse threshold reaches the ship root: authored as given,
    /// unauthored as the engine default, out of range clamped.
    #[test]
    fn the_collapse_threshold_is_authored_per_ship() {
        let mut world = World::new();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);
        let spawn = |world: &mut World, collapse_threshold| {
            let entity = world
                .spawn((
                    Transform::default(),
                    spaceship_scenario_object(SpaceshipConfig {
                        design: ShipDesignSource::Inline(ShipDesign {
                            integrity: ShipIntegrityConfig { collapse_threshold },
                            ..default()
                        }),
                        ..default()
                    }),
                ))
                .id();
            world.flush();
            world
                .entity(entity)
                .get::<StructuralCollapseThreshold>()
                .copied()
        };

        assert_eq!(
            spawn(&mut world, None),
            Some(StructuralCollapseThreshold(
                DEFAULT_STRUCTURAL_COLLAPSE_THRESHOLD
            )),
            "an unauthored ship collapses at the engine default"
        );
        assert_eq!(
            spawn(&mut world, Some(0.1)),
            Some(StructuralCollapseThreshold(0.1)),
            "a capital authored to be taken apart further keeps its number"
        );
        // A threshold below zero is unreachable even at zero health, which
        // would restore the 0-HP ghost; the clamp is what makes it safe to
        // author.
        assert_eq!(
            spawn(&mut world, Some(-1.0)),
            Some(StructuralCollapseThreshold(0.0))
        );
    }

    /// The documented strict-RON syntax parses, omitted defaults to None, and
    /// an unauthored design does not serialize the field at all.
    #[cfg(feature = "serde")]
    #[test]
    fn collapse_threshold_ron_parses_defaults_and_stays_unserialized() {
        let authored: SpaceshipConfig = ron::from_str(
            r#"(controller: None, design: Inline((integrity: (collapse_threshold: Some(0.1)))), inventory: {}, lootable: false, credits: 0, initial_velocity: (0.0, 0.0, 0.0))"#,
        )
        .expect("the documented syntax parses");
        let ShipDesignSource::Inline(design) = &authored.design else {
            panic!("an inline design");
        };
        assert_eq!(design.integrity.collapse_threshold, Some(0.1));

        let omitted: SpaceshipConfig = ron::from_str(
            r#"(controller: None, design: Inline(()), inventory: {}, lootable: false, credits: 0, initial_velocity: (0.0, 0.0, 0.0))"#,
        )
        .expect("omitted field parses");
        let ShipDesignSource::Inline(design) = &omitted.design else {
            panic!("an inline design");
        };
        assert_eq!(design.integrity.collapse_threshold, None);

        let written = ron::to_string(&omitted).expect("a config serializes");
        assert!(
            !written.contains("collapse_threshold"),
            "an unauthored design must not gain the field on a round trip: {written}"
        );
    }

    /// A ship referenced by id spawns the CATALOG design - its sections, its
    /// skin, its collapse threshold - and the spawn's own patch lands on the
    /// named section over the design's own. This is the whole point of the
    /// split: eleven scenarios name one corvette and each still gets to harden
    /// its own.
    #[cfg(feature = "serde")]
    #[test]
    fn a_ship_referenced_by_id_spawns_the_catalog_design_with_spawn_patches() {
        let mut world = World::new();
        world.init_resource::<GameSections>();
        world.insert_resource(GameShipDesigns(vec![ShipDesignPrototype {
            id: "corvette".into(),
            name: "Corvette".to_string(),
            design: ShipDesign {
                sections: vec![SpaceshipSectionConfig {
                    id: "fuselage".to_string(),
                    position: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    source: SectionSource::Inline(SectionConfig {
                        base: BaseSectionConfig {
                            id: "fuselage".to_string(),
                            health: 200.0,
                            ..default()
                        },
                        kind: SectionKind::Hull(HullSectionConfig::default()),
                    }),
                }],
                integrity: ShipIntegrityConfig {
                    collapse_threshold: Some(0.25),
                },
                ..default()
            },
        }]));
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let entity = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    design: ShipDesignSource::Prototype {
                        id: "corvette".into(),
                        section_patches: [(
                            "fuselage".to_string(),
                            SpaceshipSectionConfigPatch {
                                config: SectionConfigPatch {
                                    health: Some(500.0),
                                    ..default()
                                },
                                ..default()
                            },
                        )]
                        .into_iter()
                        .collect(),
                    },
                    ..default()
                }),
            ))
            .id();
        world.flush();

        assert_eq!(
            world.entity(entity).get::<StructuralCollapseThreshold>(),
            Some(&StructuralCollapseThreshold(0.25)),
            "the catalog design's threshold reaches the spawned root"
        );
        let children = world.entity(entity).get::<Children>().expect("sections");
        assert_eq!(
            children.len(),
            1,
            "the catalog design's one section spawned"
        );
        assert_eq!(
            world
                .entity(children[0])
                .get::<Health>()
                .map(|health| health.max),
            Some(500.0),
            "the spawn's patch is applied over the design's own, so it wins"
        );
    }

    /// A design id nothing authored spawns an EMPTY root rather than panicking
    /// - the same log-and-carry-on contract a missing section prototype gets.
    #[test]
    fn an_unknown_ship_id_spawns_an_empty_design() {
        let mut world = World::new();
        world.init_resource::<GameSections>();
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let entity = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    design: ShipDesignSource::prototype("no_such_ship"),
                    ..default()
                }),
            ))
            .id();
        world.flush();

        assert!(world.entity(entity).get::<Children>().is_none());
        assert!(world
            .entity(entity)
            .contains::<StructuralCollapseThreshold>());
    }

    /// A prototype resolves out of the catalog and an unknown id resolves to
    /// nothing - the miss the spawn reports rather than panics on. An inline
    /// config answers with no catalog at all, which is what lets an editor
    /// document opened before the mods merged still draw what it carries.
    #[test]
    fn a_section_source_resolves_by_id_or_reports_nothing() {
        let catalog = GameSections(vec![section_prototype("drive")]);

        let worn = SectionSource::prototype("drive");
        assert_eq!(
            worn.resolve(Some(&catalog))
                .map(|config| config.base.id.as_str()),
            Some("drive")
        );
        assert!(SectionSource::prototype("nothing")
            .resolve(Some(&catalog))
            .is_none());
        // No catalog at all: there is nothing to look an id up in.
        assert!(worn.resolve(None).is_none());

        let inline = SectionSource::Inline(section_prototype("cell"));
        assert!(inline.resolve(None).is_some());

        // Either arm names the catalog id it is an instance of, catalog or no.
        assert_eq!(inline.prototype_id(), "cell");
        assert_eq!(worn.prototype_id(), "drive");
    }

    /// Every consumer of a [`SectionSource`] has to land on the SAME section.
    /// The spawn is the one the others are judged against (a preview that draws
    /// a hull the spawn does not fly is a creator building against a lie), so it
    /// is asserted against the resolver itself rather than a written-out list of
    /// ids: a seventh site that grew its own lookup would disagree here.
    #[test]
    fn the_spawn_flies_the_sections_the_resolver_names() {
        let catalog = GameSections(vec![section_prototype("drive")]);
        let sources = [
            SectionSource::prototype("drive"),
            SectionSource::Inline(section_prototype("cell")),
            // A prototype a mod overlay dropped: the resolver names nothing,
            // and so the spawn flies nothing.
            SectionSource::prototype("gone"),
        ];

        let mut world = World::new();
        world.insert_resource(GameSections(catalog.0.clone()));
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);

        let sections = sources
            .iter()
            .enumerate()
            .map(|(index, source)| SpaceshipSectionConfig {
                id: format!("section_{index}"),
                position: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                source: source.clone(),
            })
            .collect();
        let entity = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    design: ShipDesignSource::Inline(ShipDesign {
                        sections,
                        ..default()
                    }),
                    ..default()
                }),
            ))
            .id();
        world.flush();

        let children = world.entity(entity).get::<Children>().expect("sections");
        let flown: Vec<String> = (0..children.len())
            .filter_map(|index| {
                world
                    .entity(children[index])
                    .get::<EntityTypeName>()
                    .map(|name| name.0.clone())
            })
            .collect();
        let named: Vec<String> = sources
            .iter()
            .filter_map(|source| source.resolve(Some(&catalog)))
            .map(|config| config.base.id.clone())
            .collect();

        assert_eq!(
            flown, named,
            "the spawn flies exactly the sections the resolver names"
        );
    }

    /// Spawn an inline design of `sections` interchangeable hull plates,
    /// against a catalog holding the `plate` hull prototype.
    fn spawn_plate_ship(sections: usize) -> (World, Entity) {
        let mut world = World::new();
        world.insert_resource(GameSections(vec![section_prototype("plate")]));
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);
        let sections: Vec<SpaceshipSectionConfig> = (0..sections)
            .map(|index| SpaceshipSectionConfig {
                id: format!("plate_{index}"),
                position: Vec3::new(0.0, 0.0, index as f32),
                rotation: Quat::IDENTITY,
                source: SectionSource::prototype("plate"),
            })
            .collect();
        let entity = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    design: ShipDesignSource::Inline(ShipDesign {
                        sections,
                        ..default()
                    }),
                    ..default()
                }),
            ))
            .id();
        world.flush();
        (world, entity)
    }

    /// A hull under the shared section threshold assembles on the base RCS
    /// magazine, the same every shipped start hull (27-65 sections) flies.
    #[test]
    fn initial_assembly_sets_the_base_rcs_capacity_under_the_shared_threshold() {
        let (world, ship) = spawn_plate_ship(40);
        assert_eq!(
            world.entity(ship).get::<RcsBudget>().unwrap().capacity,
            RcsBudget::default().capacity
        );
    }

    /// A hull past the shared section threshold assembles on a magazine the
    /// design's own section count grows, matching the Line Warship's
    /// documented 740 m/s at 153 sections.
    #[test]
    fn initial_assembly_scales_the_rcs_capacity_past_the_shared_threshold() {
        let (world, ship) = spawn_plate_ship(153);
        let capacity = world.entity(ship).get::<RcsBudget>().unwrap().capacity;
        assert_eq!(capacity, RcsBudget::capacity_for_sections(153));
        assert!(
            capacity > RcsBudget::default().capacity,
            "a capital's bigger design must grow the magazine past the shared base"
        );
    }

    /// A refit add grows the magazine with the design, a refit remove shrinks
    /// it back, and neither touches the delta-v already spent - a capacity
    /// change is not a refill.
    #[test]
    fn a_refit_add_grows_the_rcs_capacity_and_remove_shrinks_it_back_keeping_spent() {
        let (mut world, ship) = spawn_plate_ship(65);
        world.add_observer(add_design_section);
        world.add_observer(remove_design_section);
        let base = RcsBudget::default().capacity;
        assert_eq!(
            world.entity(ship).get::<RcsBudget>().unwrap().capacity,
            base
        );
        world.entity_mut(ship).get_mut::<RcsBudget>().unwrap().spent = 10.0;

        world.trigger(SectionAddRequest {
            entity: ship,
            section: "added".to_string(),
            prototype: "plate".to_string(),
            position: Vec3::new(0.0, 0.0, 65.0),
            rotation: Quat::IDENTITY,
            bindings: None,
        });
        world.flush();
        let grown = *world.entity(ship).get::<RcsBudget>().unwrap();
        assert_eq!(
            grown.capacity,
            RcsBudget::capacity_for_sections(66),
            "a 66th design section must grow the magazine"
        );
        assert_eq!(grown.spent, 10.0, "a capacity change must not touch spent");

        let added = world
            .entity(ship)
            .get::<Children>()
            .expect("the ship has sections")
            .iter()
            .find(|child| {
                world
                    .entity(*child)
                    .get::<EntityId>()
                    .is_some_and(|id| id.0 == "added")
            })
            .expect("the added section is live");
        world.trigger(SectionRemoveRequest {
            entity: ship,
            section: added,
        });
        world.flush();
        let shrunk = *world.entity(ship).get::<RcsBudget>().unwrap();
        assert_eq!(
            shrunk.capacity, base,
            "removing the added section restores the base capacity"
        );
        assert_eq!(shrunk.spent, 10.0, "still untouched");
    }

    /// A refit remove that shrinks the magazine under what the hull already
    /// spent holds spent at the new capacity: the magazine is empty, not
    /// overspent and not refilled.
    #[test]
    fn a_refit_remove_under_the_spent_delta_v_holds_spent_at_the_new_capacity() {
        let (mut world, ship) = spawn_plate_ship(67);
        world.add_observer(remove_design_section);
        let old_capacity = RcsBudget::capacity_for_sections(67);
        let new_capacity = RcsBudget::capacity_for_sections(66);
        assert!(new_capacity < old_capacity, "a 67th section must count");
        world.entity_mut(ship).get_mut::<RcsBudget>().unwrap().spent = old_capacity;

        let plate = world
            .entity(ship)
            .get::<Children>()
            .expect("the ship has sections")
            .iter()
            .find(|child| {
                world
                    .entity(*child)
                    .get::<EntityId>()
                    .is_some_and(|id| id.0 == "plate_66")
            })
            .expect("the last plate is live");
        world.trigger(SectionRemoveRequest {
            entity: ship,
            section: plate,
        });
        world.flush();
        let shrunk = *world.entity(ship).get::<RcsBudget>().unwrap();
        assert_eq!(shrunk.capacity, new_capacity);
        assert_eq!(shrunk.spent, new_capacity, "spent is held at the ceiling");
        assert_eq!(shrunk.remaining(), 0.0, "a shrink is not a refill");
    }

    /// Combat damage despawns a live section without touching the authored
    /// design: the section stays named ([`ShipDesignSections`]'s own
    /// contract), and the magazine capacity that design earned does not
    /// shrink with it.
    #[test]
    fn combat_damage_that_despawns_a_live_section_leaves_the_rcs_capacity_untouched() {
        let (mut world, ship) = spawn_plate_ship(80);
        let capacity_before = world.entity(ship).get::<RcsBudget>().unwrap().capacity;
        let sections_before = world
            .entity(ship)
            .get::<ShipDesignSections>()
            .unwrap()
            .0
            .len();

        let lost = world
            .entity(ship)
            .get::<Children>()
            .expect("the ship has sections")
            .iter()
            .next()
            .expect("at least one live section");
        world.entity_mut(lost).despawn();
        world.flush();

        assert_eq!(
            world
                .entity(ship)
                .get::<ShipDesignSections>()
                .unwrap()
                .0
                .len(),
            sections_before,
            "a lost section stays named in the authored design"
        );
        assert_eq!(
            world.entity(ship).get::<RcsBudget>().unwrap().capacity,
            capacity_before,
            "combat damage must not shrink the magazine the hull was built with"
        );
    }

    /// Spawn a two-hull inline design carrying `plates` hull plates, against a
    /// catalog holding the `plate` hull prototype.
    fn spawn_stocked_two_hull_ship(plates: u32) -> (World, Entity) {
        let mut world = World::new();
        world.insert_resource(GameSections(vec![section_prototype("plate")]));
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);
        let hull = |id: &str, z| SpaceshipSectionConfig {
            id: id.to_string(),
            position: Vec3::new(0.0, 0.0, z),
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype("plate"),
        };
        let entity = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    design: ShipDesignSource::Inline(ShipDesign {
                        sections: vec![hull("bow", 0.0), hull("stern", 1.0)],
                        ..default()
                    }),
                    inventory: ShipInventoryStock::new([(
                        ItemDesignId::from(ItemRoleType::HullPlate),
                        plates,
                    )]),
                    ..default()
                }),
            ))
            .id();
        world.flush();
        (world, entity)
    }

    /// A removal takes the section out of the ship's design for good: the
    /// saved design turns inline without it, its binding leaves the player's
    /// table and stays out as the section leaves, and the section goes to
    /// the strip removal.
    #[test]
    fn a_removed_section_leaves_the_saved_design_and_its_binding() {
        #[derive(Resource, Default)]
        struct Stripped(Vec<Entity>);
        let (mut world, ship) = spawn_stocked_two_hull_ship(1);
        world.init_resource::<Stripped>();
        world.add_observer(remove_design_section);
        world.add_observer(remember_lost_section_binding);
        world.add_observer(
            |request: On<SectionStripRequest>,
             mut stripped: ResMut<Stripped>,
             mut commands: Commands| {
                stripped.0.push(request.entity);
                commands.entity(request.entity).despawn();
            },
        );
        let key = vec![InputSource::Keyboard(KeyCode::KeyT)];
        world
            .entity_mut(ship)
            .insert(SpaceshipController::Player(PlayerControllerConfig {
                input_mapping: BTreeMap::from([
                    ("bow".to_string(), key.clone()),
                    ("stern".to_string(), key.clone()),
                ]),
            }));
        let stern = world
            .entity(ship)
            .get::<Children>()
            .expect("the ship has sections")
            .iter()
            .find(|child| {
                world
                    .entity(*child)
                    .get::<EntityId>()
                    .is_some_and(|id| id.0 == "stern")
            })
            .expect("the stern is live");
        // The stern flies a binding, which the loss path would write back.
        world
            .entity_mut(stern)
            .insert(SpaceshipThrusterInputBinding(key.clone()));

        world.trigger(SectionRemoveRequest {
            entity: ship,
            section: stern,
        });
        world.flush();

        let SpaceshipDesign(ShipDesignSource::Inline(owned)) =
            world.entity(ship).get::<SpaceshipDesign>().unwrap()
        else {
            panic!("a removal saves the design inline");
        };
        let ids: Vec<&str> = owned.sections.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["bow"]);
        let resolved = world.entity(ship).get::<ShipDesignSections>().unwrap();
        let ids: Vec<&str> = resolved.0.iter().map(|s| s.id.as_str()).collect();
        assert_eq!(ids, ["bow"]);
        let SpaceshipController::Player(config) =
            world.entity(ship).get::<SpaceshipController>().unwrap()
        else {
            panic!("the controller stays the player's");
        };
        assert_eq!(
            config.input_mapping,
            BTreeMap::from([("bow".to_string(), key)])
        );
        assert_eq!(world.resource::<Stripped>().0, [stern]);
        assert!(world.get_entity(stern).is_err());
    }

    /// The spawn consumes the authored stock into an inventory whose hold the
    /// resolved design sets: two hull sections give 200 kg.
    #[test]
    fn the_spawn_fills_a_hold_of_100_kg_per_hull_section_from_the_stock() {
        let (world, ship) = spawn_stocked_two_hull_ship(12);

        let inventory = world.entity(ship).get::<ShipInventory>().unwrap();
        assert_eq!(inventory.capacity_g(), 200_000);
        assert_eq!(inventory.used_g(&test_items()), 120_000);
        assert_eq!(
            inventory.count(&ItemDesignId::from(ItemRoleType::HullPlate)),
            12
        );
        assert!(world.entity(ship).get::<ShipInventoryStock>().is_none());
    }

    /// Stock past the hold is an authoring error lint reports; a spawn that
    /// reaches it anyway fails loudly instead of clamping.
    #[test]
    #[should_panic(expected = "ShipInventory holds 210 kg but has capacity 200 kg")]
    fn the_spawn_panics_on_stock_heavier_than_the_hold() {
        spawn_stocked_two_hull_ship(21);
    }

    /// A hull section prototype with no authored geometry, under `id`.
    fn section_prototype(id: &str) -> SectionConfig {
        SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                name: id.to_string(),
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        }
    }

    /// The documented strict-RON syntax parses, omitted defaults to None.
    #[cfg(feature = "serde")]
    #[test]
    fn engage_delay_ron_parses_and_defaults() {
        let authored: SpaceshipController =
            ron::from_str(r#"AI((patrol: [(0.0, 0.0, 0.0)], engage_delay: Some(6.0)))"#)
                .expect("the documented syntax parses");
        let SpaceshipController::AI(config) = authored else {
            panic!("AI variant");
        };
        assert_eq!(config.engage_delay, Some(6.0));

        let omitted: SpaceshipController =
            ron::from_str(r#"AI((leash: Some(4000.0)))"#).expect("omitted field parses");
        let SpaceshipController::AI(config) = omitted else {
            panic!("AI variant");
        };
        assert_eq!(config.engage_delay, None);
    }

    /// Both syntaxes that used to install the manual speed governor are gone
    /// from the format, and a file still carrying either has to be REFUSED. A
    /// key that parses and does nothing is a scenario that authors a cap and
    /// plays without one, which is the failure the strict struct exists to
    /// prevent.
    #[cfg(feature = "serde")]
    #[test]
    fn removed_governor_syntax_is_refused_not_ignored() {
        use crate::actions::prelude::EventActionConfig;

        // The same RON without the key, so a broken struct fails this test
        // loudly instead of passing it for the wrong reason.
        ron::from_str::<PlayerControllerConfig>(r#"(input_mapping: {})"#)
            .expect("the surviving player config still parses");

        let err = ron::from_str::<PlayerControllerConfig>(
            r#"(input_mapping: {}, speed_cap: Some(150.0))"#,
        )
        .expect_err("a leftover speed_cap is an unknown key");
        assert!(
            err.to_string().contains("speed_cap"),
            "the refusal has to name the key the author has to delete: {err}"
        );

        ron::from_str::<EventActionConfig>(r#"SetSpeedCap((id: "player_spaceship"))"#)
            .expect_err("SetSpeedCap is no longer an action tag");
    }

    /// A docking port lost in flight comes back from a field rebuild: when
    /// the job's game time is up, a live port wears the design id again and
    /// the recipe's parts left the hold, with no dock and no credits. Before
    /// that, nothing is taken and no port spawns.
    #[test]
    fn a_field_rebuild_restores_a_lost_docking_port_and_takes_the_recipe_parts() {
        use std::time::Duration;

        use bevy::time::TimeUpdateStrategy;

        let cube_points: Vec<LinkPoint> = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
            .into_iter()
            .enumerate()
            .map(|(index, normal)| LinkPoint {
                id: format!("socket_{index}"),
                position: normal * 0.5,
                normal,
                skin: LinkPointSkinType::Clad,
            })
            .collect();
        let recipe = BuildRecipe {
            credits: 80,
            parts: [
                (ItemDesignId::from("Composite"), 1),
                (ItemDesignId::from("Mechanism"), 1),
                (ItemDesignId::from("Panel"), 2),
            ]
            .into(),
            strip_yield: 0.5,
        };
        let mut plate = section_prototype("plate");
        plate.base.link_points = cube_points.clone();
        let port = SectionConfig {
            base: BaseSectionConfig {
                id: "port".to_string(),
                name: "port".to_string(),
                link_points: cube_points,
                build: recipe.clone(),
                ..default()
            },
            kind: SectionKind::Docking(DockingSectionConfig::default()),
        };

        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(1)));
        // The virtual clock clamps a frame to 0.25 s by default.
        app.world_mut()
            .resource_mut::<Time<Virtual>>()
            .set_max_delta(Duration::from_secs(60));
        app.add_message::<RepairJobEnded>();
        app.add_systems(Update, advance_ship_repair_jobs);
        let world = app.world_mut();
        world.insert_resource(GameSections(vec![plate, port]));
        world.init_resource::<GameShipDesigns>();
        world.insert_resource(test_items());
        world.add_observer(insert_spaceship_sections);
        world.add_observer(rebuild_design_section);
        let placed = |id: &str, prototype: &str, z: f32| SpaceshipSectionConfig {
            id: id.to_string(),
            position: Vec3::new(0.0, 0.0, z),
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype(prototype),
        };
        let ship = world
            .spawn((
                Transform::default(),
                spaceship_scenario_object(SpaceshipConfig {
                    design: ShipDesignSource::Inline(ShipDesign {
                        sections: vec![
                            placed("bow", "plate", 0.0),
                            placed("stern", "plate", 1.0),
                            placed("dock", "port", -1.0),
                        ],
                        ..default()
                    }),
                    inventory: ShipInventoryStock::new(recipe.parts.clone()),
                    ..default()
                }),
            ))
            .id();
        world.flush();
        let live_port = |world: &mut World| {
            world
                .query_filtered::<(&EntityId, &ChildOf), With<DockingSectionMarker>>()
                .iter(world)
                .filter(|(id, child)| id.0 == "dock" && child.parent() == ship)
                .count()
        };
        let parts_held = |world: &World| {
            let hold = world.get::<ShipInventory>(ship).unwrap();
            recipe
                .parts
                .keys()
                .map(|item| hold.count(item))
                .collect::<Vec<_>>()
        };
        let lost = world
            .query_filtered::<(Entity, &EntityId), With<DockingSectionMarker>>()
            .iter(world)
            .find(|(_, id)| id.0 == "dock")
            .map(|(entity, _)| entity)
            .expect("the port spawns with the ship");
        world.despawn(lost);
        assert_eq!(live_port(world), 0);
        world
            .entity_mut(ship)
            .insert(ShipRepairJobs(vec![RepairJob::field_rebuild(
                "dock".to_string(),
                "DOCK-1".to_string(),
                &recipe,
            )]));
        // The first frame's delta is zero; each later frame is one second.
        app.update();

        let duration = field_rebuild_duration_secs(&recipe) as u32;
        for _ in 1..duration {
            app.update();
        }
        assert_eq!(live_port(app.world_mut()), 0, "the job is still running");
        assert_eq!(parts_held(app.world()), [1, 1, 2], "nothing is taken early");

        app.update();
        app.world_mut().flush();
        assert_eq!(live_port(app.world_mut()), 1, "a live port is back");
        assert_eq!(parts_held(app.world()), [0, 0, 0]);
        assert!(app
            .world()
            .get::<ShipRepairJobs>(ship)
            .unwrap()
            .0
            .is_empty());
        let rebuilt: Vec<u32> = app
            .world()
            .get::<ShipInventoryReports>(ship)
            .unwrap()
            .0
            .iter()
            .filter_map(|report| match report {
                ShipInventoryReport::Rebuilt { price_cr, .. } => Some(*price_cr),
                _ => None,
            })
            .collect();
        assert_eq!(
            rebuilt,
            [0],
            "a field rebuild is reported once, at no price"
        );
    }
}
