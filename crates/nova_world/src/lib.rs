//! `nova_world` is the streamed open world: a deterministic sector generator
//! and the bounded job lifetime that brings its cells up and takes them away
//! again while ONE scenario stays loaded.
//!
//! # Opt-in, and not in the stack
//!
//! [`NovaWorldPlugin`] is not added by `AppBuilder`. A caller adds it, and
//! even then the streaming systems do nothing until a [`WorldConfig`] resource
//! is inserted - that resource is the arming switch, which is what lets a
//! caller assert an empty session before any sector exists.
//!
//! # What a cell is FILLED with
//!
//! A [`SectorGenerator`] is the one thing two worlds can disagree about; the
//! window, the edge and the whole job lifetime are shared. The generator is a
//! TYPE, named by [`WorldConfig<G>`] and [`NovaWorldPlugin<G>`], and an app
//! installs exactly one: a world of another generator is another app, not a
//! value swapped at runtime.
//!
//! This crate owns the mechanisms and none of the content. What a cell holds,
//! and where each object stands in it, is the generator's policy: its fields,
//! its placement inset and spacing, its retries, its id bookkeeping and its
//! content draw are its own. The base game's generator lives in
//! `nova_world_base`, and the uniform streaming baseline lives with the
//! examples. The shared primitives are stateless: the cell's seeded streams,
//! [`sector_id`], the edge floor [`WorldGeometry::require_owning_edge`], and
//! [`bodies_clear`].
//!
//! A generator's answer is not trusted. It returns a BODY-ONLY
//! [`SectorManifest`], and [`validate_manifest`] is the only way to turn one
//! into the [`SectorDescription`] preparation and materialization accept: it
//! checks the cell's own edge and centre, the requested cell, finite
//! geometry, unique ids the cell owns, bodies wholly inside the cell and not
//! overlapping, shipped asteroid kinds and planet configs - before a worker
//! prepares anything. It does not limit how many bodies a cell holds; the
//! generator owns its density. A ship carries its generated design inline,
//! with the clearance radius the generator measured, capped at
//! [`SECTOR_SHIP_CLEARANCE_MAX`], a station's at
//! [`SECTOR_STATION_CLEARANCE_MAX`]. The section catalog is a Bevy resource, so
//! the worker checks only what needs no catalog. The main thread resolves
//! every inline design strictly before the cell's entities exist
//! ([`PreparedSector::check_designs`]): under a [`SectorFaultOwner`] a section
//! that does not resolve is a [`SectorFault::InvalidShipDesign`] in
//! [`SectorFaults`] and the cell's record stays whole; with no owner it is a
//! panic - loud, but at materialization and not at arming.
//!
//! A streamed cell holds each of its ships and stations as a
//! [`PendingSectorShip`] or [`PendingSectorStation`] under the cell's root, and
//! [`materialize_pending_bodies`] spawns them one by one, each once the
//! observer's body is clear of its clearance sphere. Only a release
//! from its station changes the held entry. Retiring the cell freezes it as
//! its whole descriptor, and the cell's next thaw holds that descriptor again
//! rather than draw it from the generator.
//!
//! # The job lifetime
//!
//! Nothing is described and spawned in the same breath. A desired cell that is
//! not live becomes a [`SectorJob`]; the job describes, validates and meshes
//! the whole sector on `AsyncComputeTaskPool`; and the main thread spends its
//! frame only on the one step a worker cannot take, which is turning a
//! [`PreparedSector`] into entities. Seven explicit stages, ordered by
//! [`NovaWorldSystems`]:
//!
//! 1. [`NovaWorldSystems::Cleanup`] drops the work the session no longer owns.
//!    It is the only stage NOT gated on the session being live: it runs while
//!    no scenario is live, it runs on the frame a live session is replaced,
//!    and it runs on the frame the [`WorldConfig`] itself is replaced or
//!    removed - all of them ahead of the streaming stages, which serve the NEW
//!    world on that same frame. So no frame can hand a new world work the
//!    previous one asked for.
//! 2. [`NovaWorldSystems::Observe`] writes which cell the [`WorldObserver`]
//!    stands in, posts [`SectorCrossed`] when that cell changed under an
//!    armed config and fires `OnSectorEntered` for it, publishes the cell
//!    as the scenario query `scenario.sector`, and refuses a newly armed
//!    config. The generator validates too, but on a worker, which is
//!    one job too late for a window the main thread enumerates whole in the
//!    very next stage.
//! 3. [`NovaWorldSystems::Request`] starts jobs for the desired cells that are
//!    not already live, running or prepared, NEAREST FIRST and only as many as
//!    the task pool has threads. The rest of the window stays unrequested -
//!    not queued and not deferred - until a slot opens.
//! 4. [`NovaWorldSystems::Collect`] polls WITHOUT blocking. A [`SectorFault`]
//!    from a worker is fatal here, on the main thread, where it can name its
//!    cell. An app with a [`SectorFaultOwner`] gets it in [`SectorFaults`]
//!    instead: the cell is never spawned or asked for again, and the app
//!    decides what the fault ends. A completion for a cell nobody wants any
//!    more is dropped.
//! 5. [`NovaWorldSystems::Materialize`] spawns AT MOST ONE prepared sector,
//!    nearest first, so a large window costs one frame of spawning per cell
//!    instead of one frame of all of it. A cell that holds a frozen record
//!    spawns it too. Then it spawns each held ship the observer is clear of.
//! 6. [`NovaWorldSystems::Adopt`] gives every persistent body to the live root
//!    of the cell it stands in now, and freezes one that left the window.
//! 7. [`NovaWorldSystems::Retire`] freezes the persistent bodies of every root
//!    outside the desired set, then takes back those roots, running jobs and
//!    prepared results. A root keeps only its unsettled bodies live, and
//!    retires once the last one freezes.
//!
//! Every decision is taken over a TOTAL ORDER - distance from the observer's
//! cell first, the coordinate itself breaking ties - read out of ordered
//! collections. So which worker finished first can never change which sector
//! is requested or which one a frame spends its budget on.
//!
//! On wasm `AsyncComputeTaskPool` is the page's own task queue on the one
//! thread the page has, so the split buys no parallelism there. It still buys
//! the frame and the cancellation.
//!
//! # Who owns what
//!
//! Four owners, nested rather than competing:
//!
//! - the scenario owns the session. Every sector root carries
//!   `ScenarioScopedMarker`, so `UnloadScenario` is the final sweep and cannot
//!   leave a sector behind.
//! - [`SectorRoot`] owns the bodies standing in one cell. A body is owned by
//!   the cell it stands in NOW, not the one that generated it:
//!   [`NovaWorldSystems::Adopt`] moves a rock, ship, canister, wreck or ore
//!   drop under the root of the cell it drifted, flew or was towed into. A
//!   retiring root takes no new body: one bound for its cell waits as for a
//!   cell not live yet. The [`WorldObserver`] and every authored, addressable
//!   object stay top-level and are never adopted.
//! - [`FrozenSectors`] owns what an off-window cell holds. Retiring a root
//!   freezes its persistent bodies into a typed record and despawns it, and a
//!   body that leaves the window for a cell nobody holds live is frozen into
//!   that cell's record. Nothing frozen is simulated. A body its owner reports
//!   unsettled stays live until it settles, for a bounded number of advancing
//!   frames. A cell generated before comes back from its record alone; a cell
//!   never generated spawns its generated bodies and the bodies that arrived
//!   in it, removing neither.
//!   A record never holds a transient (a projectile or debris); retirement
//!   despawns it. [`NovaWorldSystems::Cleanup`] drops the records with the
//!   work. A saved world writes the ledger to disk through `nova_world_base`.
//! - the clock is `nova_gameplay`'s [`WorldClock`], advanced by this plugin's
//!   [`NovaWorldSystems::Observe`] stage and reset with the records in
//!   [`NovaWorldSystems::Cleanup`]. A body freezes with the clock's reading,
//!   and a thawed body carries [`ThawedAfter`], the play time it stood
//!   frozen, for its owner's catch-up rule. `nova_world_base` saves it.
//! - the plugin owns the WORK. A pending [`SectorJob`] and a prepared
//!   [`ReadySectors`] payload are not scenario objects and the scenario sweep
//!   cannot see them, so [`NovaWorldSystems::Cleanup`] drops them the moment
//!   the session stops being THIS session. That is two events, not one: an
//!   unload, and a `LoadScenario` that replaces a live scenario. The second
//!   never passes through a no-scenario frame - `on_load_scenario` tears the
//!   old session down and writes the new `CurrentScenario` in one observer
//!   call - so liveness alone cannot see it and the condition reads
//!   `CurrentScenario` CHANGING as well. Without that a replaced session would
//!   materialize sectors the session before it asked for.
//!
//! # Replacing the world under a live session
//!
//! A [`WorldConfig`] is a resource a caller can swap, and a job carries the
//! config it was STARTED with, so a swap is a third way the work on hand stops
//! belonging to the world that asked for it. Nothing downstream could catch
//! it: a root, a running job and a prepared payload are all keyed by
//! coordinate alone, so an old seed, edge or generator value would materialize
//! into the new world looking exactly like the new world's own cell.
//!
//! So a swap is a CLEAR SESSION, not a merge. On the frame the resource is
//! inserted, replaced or removed, [`NovaWorldSystems::Cleanup`] retires every
//! live [`SectorRoot`], despawns every persistent body waiting top-level for a
//! cell, and drops every job, prepared result and frozen record - and because
//! the stages are chained, all of that lands before
//! [`NovaWorldSystems::Request`] asks the new world for anything. The window
//! refills from the new config over the following frames at the usual one
//! sector a frame.
//!
//! That buys the caller ONE ordering rule: **write [`WorldConfig`] ahead of
//! [`NovaWorldSystems::Cleanup`]**. A run condition is evaluated before its
//! set, so `Cleanup` decides whether to clear at the top of the frame; a write
//! that lands behind that decision is not seen until the NEXT frame, and the
//! frame in between would stream the old world's roots and payloads under the
//! new config. Every stage from [`NovaWorldSystems::Observe`] down refuses
//! such a frame rather than mixing the two, and names the rule when it does.
//!
//! A writer in `PreUpdate`, in `Startup`, or in a state-transition schedule
//! such as `OnEnter` is already ahead of the rule, because all of those run
//! before `Update`. A writer inside `Update` must say so:
//!
//! ```
//! # use bevy::prelude::*;
//! # use nova_world::prelude::*;
//! # fn arm_the_world(mut _commands: Commands) {}
//! # let mut app = App::new();
//! app.add_systems(Update, arm_the_world.before(NovaWorldSystems::Cleanup));
//! ```
#![warn(missing_docs)]

use std::{any::type_name, fmt::Debug, marker::PhantomData};

use bevy::{ecs::change_detection::CheckChangeTicks, prelude::*};
use nova_events::prelude::Meters;
pub use nova_events::prelude::{GeneratedBodyId, SectorCoord};
pub use nova_gameplay::prelude::{advance_world_clock, WorldClock};
use nova_gameplay::prelude::{Fnv32, SeedStream};
use nova_scenario::prelude::{
    scenario_is_live, AsteroidKindId, CurrentScenario, NovaEventWorld, ScenarioPulseSystems,
    ShipDesignError,
};

mod frozen;
mod generation;
mod streaming;

#[cfg(test)]
mod tests;

pub use crate::{
    frozen::{
        adopt_moving_bodies, freeze_body, new_dock_is_kept, snapshot_sectors, thaw_record,
        DockPolicy, FrozenBody, FrozenBodyType, FrozenDockHelm, FrozenDockedShip, FrozenSector,
        FrozenSectors, FrozenStationDock, PreparedFrozenBody, SectorSnapshotError, ThawedAfter,
        VisitedSector,
    },
    generation::{
        bodies_clear, generate_sector, prepare_sector, sector_id, validate_manifest,
        PreparedSector, SectorAsteroid, SectorCanister, SectorCloud, SectorDescription,
        SectorManifest, SectorPlanet, SectorShip, SectorShipConditionType, SectorStation,
        SECTOR_CANISTER_CLEARANCE, SECTOR_SHIP_CLEARANCE_MAX, SECTOR_STATION_CLEARANCE_MAX,
    },
    streaming::{
        clear_sector_work, collect_sector_jobs, desired_sectors, fire_sector_entered, live_sectors,
        loaded_sectors, materialize_pending_bodies, materialize_ready_sector, materialize_sector,
        request_sectors, retire_sectors, sample_current_sector, sector_spot, sectors_are_retiring,
        track_current_sector, CurrentSector, ObserverBody, PendingSectorCanister,
        PendingSectorShip, PendingSectorStation, ReadySectors, SectorClouds, SectorClusterTypes,
        SectorCrossed, SectorFaultOwner, SectorFaults, SectorJob, SectorJobStats, SectorPlanetoids,
        SectorRoot, SectorSpotFaultType, SectorThawed, WorldObserver,
    },
};

/// Glob-import surface: `use nova_world::prelude::*` brings the config, the
/// generator interface and the shared primitives it draws on, the streaming components
/// and the plugin into scope.
pub mod prelude {
    pub use super::{
        bodies_clear, generate_sector, prepare_sector, sector_id, validate_manifest,
        GeneratedBodyId, NovaWorldPlugin, NovaWorldSystems, PreparedSector, SectorAsteroid,
        SectorCanister, SectorCloud, SectorCoord, SectorDescription, SectorFault,
        SectorGenerationInput, SectorGenerator, SectorManifest, SectorPlanet, SectorShip,
        SectorShipConditionType, SectorStation, WorldClock, WorldConfig, WorldGeometry,
        ACTIVE_WINDOW_SECTORS_MAX, SECTOR_CANISTER_CLEARANCE, SECTOR_SHIP_CLEARANCE_MAX,
        SECTOR_STATION_CLEARANCE_MAX,
    };
    pub use crate::{
        frozen::{
            freeze_body, new_dock_is_kept, snapshot_sectors, thaw_record, DockPolicy, FrozenBody,
            FrozenBodyType, FrozenDockHelm, FrozenDockedShip, FrozenSector, FrozenSectors,
            FrozenStationDock, PreparedFrozenBody, SectorSnapshotError, ThawedAfter, VisitedSector,
        },
        streaming::{
            desired_sectors, live_sectors, loaded_sectors, sector_spot, sectors_are_retiring,
            window_holds, CurrentSector, PendingSectorCanister, PendingSectorShip,
            PendingSectorStation, ReadySectors, SectorClouds, SectorClusterTypes, SectorCrossed,
            SectorFaultOwner, SectorFaults, SectorJob, SectorJobStats, SectorPlanetoids,
            SectorRoot, SectorSpotFaultType, SectorThawed, WorldObserver,
        },
    };
}

/// The most cells one desired window may hold.
///
/// 125, which is the 5x5x5 window this crate has actually measured, and not a
/// round number with headroom in it. The desired set is built as a WHOLE set
/// by three stages of every frame, so the cost of `active_radius` is cubic in
/// a field a caller types: radius 1,000 is eight billion coordinates and the
/// job cap never gets a chance to help. A wider production window is a new
/// measurement and a deliberate change to this constant, not something a
/// config can reach at runtime.
pub const ACTIVE_WINDOW_SECTORS_MAX: usize = 125;

/// How many cells a window of this radius holds, refusing one nobody can
/// afford to enumerate.
///
/// CHECKED, and the one place the arithmetic lives: `(2 * radius + 1)^3`
/// leaves `i32` at radius 812 and `u64` well before `i32::MAX`, so the count
/// has to be the thing that is bounded rather than the radius. Both callers
/// need it for the same reason and at different moments -
/// [`WorldConfig::validate`] refuses a config, and [`desired_sectors`] is the
/// allocation itself and cannot be reached with a config it never saw.
///
/// # Errors
///
/// [`SectorFault::Config`] on a negative radius, on a count that overflows,
/// and on any window above [`ACTIVE_WINDOW_SECTORS_MAX`].
pub(crate) fn window_cells(radius: i32) -> Result<usize, SectorFault> {
    let refuse = |value: String| SectorFault::Config {
        field: "active_radius",
        value,
    };
    if radius < 0 {
        return Err(refuse(radius.to_string()));
    }
    let side = i64::from(radius) * 2 + 1;
    match usize::try_from(side)
        .ok()
        .and_then(|side| side.checked_pow(3))
    {
        Some(cells) if cells <= ACTIVE_WINDOW_SECTORS_MAX => Ok(cells),
        Some(cells) => Err(refuse(format!(
            "{radius}, a desired window of {cells} cells, above the \
             {ACTIVE_WINDOW_SECTORS_MAX} cell maximum"
        ))),
        None => Err(refuse(format!(
            "{radius}, a desired window of more cells than this machine can count, above the \
             {ACTIVE_WINDOW_SECTORS_MAX} cell maximum"
        ))),
    }
}

/// The grid a world is cut into: what a generator may assume about every cell
/// before it describes one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorldGeometry {
    /// Sector edge length.
    pub sector_edge: Meters,
}

impl WorldGeometry {
    /// Refuse a cell too narrow to OWN a body of this clearance.
    ///
    /// `inset` is the generator's own placement inset: the fraction of the
    /// half edge it keeps a body's CENTRE within. The body itself stays inside
    /// its cell only while its clearance sphere fits in the margin the inset
    /// leaves: `clearance <= half_edge * (1 - inset)`. A generator checks its
    /// widest body here, from [`SectorGenerator::validate`], rather than per
    /// candidate on a worker: a cell too narrow for its own bodies is one
    /// authored mistake, and the placement would report it one refused sector
    /// at a time for the life of the session.
    ///
    /// # Errors
    ///
    /// [`SectorFault::Config`] on `generator.placement_inset` for an inset
    /// that is not finite or not in `[0, 1)`: a `NaN` inset makes the floor
    /// `NaN`, and every edge would pass. Then [`SectorFault::Config`] on
    /// `sector_edge`, naming `body` so a caller knows what they would have to
    /// shrink.
    pub fn require_owning_edge(
        self,
        inset: f32,
        clearance: Meters,
        body: &str,
    ) -> Result<(), SectorFault> {
        if !(0.0..1.0).contains(&inset) {
            return Err(SectorFault::Config {
                field: "generator.placement_inset",
                value: format!("{inset}, outside 0 to under 1"),
            });
        }
        let floor = Meters(clearance.get() * 2.0 / (1.0 - inset));
        if self.sector_edge < floor {
            return Err(SectorFault::Config {
                field: "sector_edge",
                value: format!(
                    "{} m, under the {} m a cell needs to hold {body} inside its own faces",
                    self.sector_edge.get(),
                    floor.get()
                ),
            });
        }
        Ok(())
    }
}

/// What a generator is asked: one cell of one world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SectorGenerationInput {
    /// The world seed every coordinate-derived draw is keyed from.
    pub seed: u32,
    /// The grid the cell belongs to.
    pub geometry: WorldGeometry,
    /// The cell to describe.
    pub coord: SectorCoord,
}

impl SectorGenerationInput {
    /// The deterministic draw for one named purpose of this cell.
    ///
    /// Coordinate-derived and purpose-separated, so visit order cannot reach
    /// it and adding a second purpose later cannot move what this one placed.
    /// The stream is then walked in a fixed order within the sector, which is
    /// the only ordering the result depends on.
    pub fn stream(self, purpose: &str) -> SeedStream {
        SeedStream::new(
            Fnv32::new()
                .write(&self.seed.to_le_bytes())
                .write(&self.coord.x.to_le_bytes())
                .write(&self.coord.y.to_le_bytes())
                .write(&self.coord.z.to_le_bytes())
                .write(purpose.as_bytes())
                .finish(),
        )
    }
}

/// What fills a cell.
///
/// Static dispatch: the generator is the `G` of [`WorldConfig<G>`] and
/// [`NovaWorldPlugin<G>`], so the streaming systems call it without a vtable
/// and an app holds exactly one. The value is part of the config, so
/// replacing a config with another of the same `G` is the same clear-session
/// swap as a new seed.
///
/// A generator only DESCRIBES, and its answer is an untrusted
/// [`SectorManifest`]. Preparing and spawning is one implementation in this
/// crate for every generator, and [`validate_manifest`] refuses a manifest
/// that breaks the rules those steps rely on, so a generator bug fails before
/// a worker meshes anything.
pub trait SectorGenerator: Clone + Debug + Send + Sync + 'static {
    /// Refuse a world this generator cannot fill.
    ///
    /// Called from [`WorldConfig::validate`]: on the main thread on the frame
    /// the config is armed or replaced, and on a worker before every cell. So
    /// a refusal here stops the run before anything is spawned, and before
    /// the main thread enumerates a window it cannot afford.
    ///
    /// # Errors
    ///
    /// A [`SectorFault`] naming what cannot describe a sector. Never a silent
    /// fallback: a generator that quietly drew a house default would hide the
    /// mistake it was handed.
    fn validate(&self, geometry: WorldGeometry) -> Result<(), SectorFault>;

    /// Describe one cell.
    ///
    /// Must be PURE: the same input gives the same description, on any call,
    /// in any order, on any thread, with nothing live. Every draw comes off
    /// [`SectorGenerationInput::stream`] or another function of the input,
    /// never the ambient RNG.
    ///
    /// # Errors
    ///
    /// A [`SectorFault`] for a cell this generator cannot describe.
    fn generate(&self, input: SectorGenerationInput) -> Result<SectorManifest, SectorFault>;
}

/// The world's dials: its seed, how big a sector is, how far the desired set
/// reaches, and the generator that fills a sector.
///
/// A resource, and the ARMING switch: the streaming systems do nothing until
/// it is inserted.
///
/// No `Default`. A world seed belongs to a save and a cell edge belongs to a
/// design; a config with no author is how a number nobody chose reaches a
/// frame.
#[derive(Resource, Clone, Debug, PartialEq)]
pub struct WorldConfig<G: SectorGenerator> {
    /// The world seed every coordinate-derived draw is keyed from.
    pub seed: u32,
    /// Sector edge length.
    pub sector_edge: Meters,
    /// How many cells out from the current one the desired set reaches. The
    /// desired set is the cube of side `2 * active_radius + 1`, and
    /// [`WorldConfig::validate`] refuses a radius below 1 or one whose cube is
    /// above [`ACTIVE_WINDOW_SECTORS_MAX`].
    pub active_radius: i32,
    /// What fills a cell.
    pub generator: G,
}

impl<G: SectorGenerator> WorldConfig<G> {
    /// The grid this config cuts the world into.
    pub fn geometry(&self) -> WorldGeometry {
        WorldGeometry {
            sector_edge: self.sector_edge,
        }
    }

    /// What the generator is asked for `coord`.
    pub fn input(&self, coord: SectorCoord) -> SectorGenerationInput {
        SectorGenerationInput {
            seed: self.seed,
            geometry: self.geometry(),
            coord,
        }
    }

    /// Refuse dials that cannot describe a sector, then whatever the
    /// generator refuses.
    ///
    /// Called by [`generate_sector`] on a worker, and again by
    /// [`track_current_sector`] on the frame a config is armed or replaced, so
    /// an invalid value stops the run before anything is spawned rather than
    /// producing a sector nobody can stand in - and before the main thread
    /// enumerates a window it cannot afford.
    ///
    /// # Errors
    ///
    /// [`SectorFault::Config`] for a cell edge that is not a finite positive
    /// length, for a radius below 1 or a window above
    /// [`ACTIVE_WINDOW_SECTORS_MAX`], and for an
    /// edge so wide that the window around the origin has no representable
    /// face - that cell would fault on a worker, long after the world armed.
    /// None of them is clamped: a clamp would stream a window nobody asked
    /// for. Then whatever [`SectorGenerator::validate`] refuses.
    pub fn validate(&self) -> Result<(), SectorFault> {
        let refuse = |field: &'static str, value: String| Err(SectorFault::Config { field, value });
        if !self.sector_edge.get().is_finite() || self.sector_edge.get() <= 0.0 {
            return refuse("sector_edge", format!("{} m", self.sector_edge.get()));
        }
        window_cells(self.active_radius)?;
        // A ship docked to the observer stands across at most one face from
        // it, so every cell around the observer's must be live: a window of
        // one cell would freeze the partner and split the pair.
        if self.active_radius < 1 {
            return refuse(
                "active_radius",
                format!(
                    "{}, a window of one cell, which a ship docked across its face would leave",
                    self.active_radius
                ),
            );
        }
        // The window is centred on the ORIGIN here, because that is the only
        // part of it the config fixes - where the observer stands is runtime,
        // and `generate_sector` refuses a far cell on its own. What must not
        // happen is arming a config whose very first window has no
        // representable centre: `collect_sector_jobs` only sees a fault
        // after the session is already streaming.
        let reach =
            self.active_radius as f32 * self.sector_edge.get() + self.sector_edge.get() * 0.5;
        if !reach.is_finite() {
            return refuse(
                "sector_edge",
                format!(
                    "{} m, too wide for the {} cells either side of the observer to reach a \
                     representable face",
                    self.sector_edge.get(),
                    self.active_radius
                ),
            );
        }
        self.generator.validate(self.geometry())
    }
}

/// Why a sector refused. Every variant but [`Self::AssetFile`] is a REFUSAL
/// BEFORE MATERIALIZATION: the generator will not describe a sector it cannot
/// describe correctly, and the streaming loop will not spawn into a world it
/// cannot read. [`Self::AssetFile`] comes after: the owner of a thawed record
/// ([`SectorThawed`]) reports an asset its bodies name that did not load.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SectorFault {
    /// A dial cannot describe a sector.
    Config {
        /// The [`WorldConfig`] field at fault, dotted into the generator for
        /// one of its own dials.
        field: &'static str,
        /// What it held.
        value: String,
    },
    /// A generator refused to describe the cell because one of its own
    /// internal values is unusable. The generator's own check, before it
    /// returns a manifest; [`SectorFault::Manifest`] is the check on the
    /// manifest it returns.
    Generation {
        /// The generator value at fault.
        id: String,
        /// Which of its fields.
        field: &'static str,
        /// What that field held.
        value: String,
    },
    /// A generated rock names an asteroid kind the game does not ship. A
    /// mod's content table is exactly where an id nobody registered comes
    /// from.
    UnknownKind {
        /// The id nobody answers to.
        kind: AsteroidKindId,
    },
    /// A generated ship's inline design does not resolve whole against the
    /// loaded section catalog. Checked on the main thread, where the catalog
    /// lives, and refused before the sector spawns anything: the spawn's own
    /// resolver would skip the broken sections and fly the rest.
    InvalidShipDesign {
        /// The ship whose design it is.
        id: String,
        /// Every error the resolver reported.
        errors: Vec<ShipDesignError>,
    },
    /// Two objects in one sector, or two values one generator names, claim
    /// the same id. Never resolved by spawn order: an id is how an object is
    /// found again.
    DuplicateId {
        /// The id claimed twice.
        id: String,
    },
    /// A generated object's pose or radius is not finite, or the cell itself
    /// has no finite centre in meters. This can occur even with a valid config
    /// when a coordinate-to-meter conversion overflows.
    InvalidGeometry {
        /// The object, or for a cell with no finite centre the cell's slug,
        /// whose geometry cannot be materialized.
        id: String,
    },
    /// Every deterministic placement candidate for an object overlapped
    /// something already placed, or fell outside the generator's placement
    /// area. The cell is too full for what the generator asked of it, and a
    /// sector that quietly dropped the object would hide that.
    Clearance {
        /// The object with nowhere to stand.
        id: String,
        /// How many candidates were drawn and rejected.
        attempts: usize,
    },
    /// A generator returned a manifest the world cannot materialize: the
    /// wrong cell, an object outside its cell or overlapping another, or an id
    /// another cell owns. A generator is outside this crate, so its answer is
    /// checked rather than trusted.
    Manifest {
        /// The object at fault, or the cell's slug for a cell-wide rule.
        id: String,
        /// Which of its fields.
        field: &'static str,
        /// What that field held.
        value: String,
    },
    /// Two live roots claim the same cell. One of them is a leak, and which
    /// one is not decidable from here.
    DuplicateRoot {
        /// The cell claimed twice.
        coord: SectorCoord,
    },
    /// There is not exactly one [`WorldObserver`]. Streaming has no centre to
    /// stream around, and guessing one silently moves the world.
    AbsentObserver,
    /// An asset file a thawed record names did not load: the file, a label
    /// in it, or a dependency of it. The cell is live already; the owner that
    /// loads the record's paths reports this, and nothing in the cell shows
    /// the asset.
    AssetFile {
        /// The asset path, as the record wrote it.
        path: String,
        /// The body of the record that names it.
        holder: String,
        /// Why it did not load.
        cause: String,
    },
}

impl std::fmt::Display for SectorFault {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Config { field, value } => write!(
                formatter,
                "WorldConfig::{field} is {value}, which cannot describe a sector"
            ),
            Self::Generation { id, field, value } => write!(
                formatter,
                "the generator's '{id}' has {field} {value}, which cannot describe a sector"
            ),
            Self::UnknownKind { kind } => write!(
                formatter,
                "a generated rock names asteroid kind '{kind}', which the game does not ship"
            ),
            Self::InvalidShipDesign { id, errors } => write!(
                formatter,
                "ship '{id}' has a design the loaded sections do not resolve: {}",
                errors
                    .iter()
                    .map(ToString::to_string)
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
            Self::DuplicateId { id } => write!(formatter, "two objects claim the id '{id}'"),
            Self::InvalidGeometry { id } => {
                write!(formatter, "'{id}' has a non-finite position or radius")
            }
            Self::Clearance { id, attempts } => write!(
                formatter,
                "object '{id}' found no clear place in its sector in {attempts} candidates"
            ),
            Self::Manifest { id, field, value } => write!(
                formatter,
                "sector object '{id}' has {field} {value}, which the world cannot materialize"
            ),
            Self::DuplicateRoot { coord } => {
                write!(formatter, "two live sector roots claim the cell {coord}")
            }
            Self::AbsentObserver => write!(
                formatter,
                "there is not exactly one WorldObserver to stream around"
            ),
            Self::AssetFile {
                path,
                holder,
                cause,
            } => write!(
                formatter,
                "the asset file '{path}' of {holder} did not load: {cause}"
            ),
        }
    }
}

/// The streaming stages, in the order one frame runs them.
///
/// Named so a caller that adds its own world systems can say where they sit
/// rather than guessing. Every stage but [`Self::Cleanup`] runs only behind a
/// live scenario and an inserted [`WorldConfig`]; [`Self::Cleanup`] is the one
/// stage not gated on the session being live, so it runs while no scenario is
/// live, on the frame a live one is replaced, and on the frame the
/// [`WorldConfig`] is inserted, replaced or removed.
#[derive(SystemSet, Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum NovaWorldSystems {
    /// Drop the work the session no longer owns, and the world a replaced
    /// [`WorldConfig`] no longer describes.
    Cleanup,
    /// Write which cell the [`WorldObserver`] stands in, and refuse a
    /// [`WorldConfig`] the stages after it cannot afford.
    Observe,
    /// Start preparation jobs for the nearest desired cells with a free slot.
    Request,
    /// Take in what the workers finished, without waiting on anything.
    Collect,
    /// Spawn at most one prepared sector, then every held ship the observer
    /// has left.
    Materialize,
    /// Give every persistent body to the cell it stands in now, freezing the
    /// ones that left the window.
    Adopt,
    /// Freeze and take back everything outside the desired set.
    Retire,
}

/// The streamed world, in `Update`, filled by the generator `G`.
///
/// Not added by `AppBuilder` itself: the game's default path gets it through
/// `nova_world_base`'s plugin, and an example with its own game plugins adds
/// the generator it wants.
///
/// ONE per app. [`WorldConfig<G>`] is a resource per `G`, so two plugins of
/// different generators would stream two worlds over the same roots, jobs and
/// prepared payloads, each retiring the other's cells as a stranger's. So a
/// second plugin of another generator panics while the app is being built,
/// and bevy already refuses a second plugin of the same one.
///
/// The dependency on the scenario plugins is a RUNTIME one, not a
/// registration order: every stage but [`NovaWorldSystems::Cleanup`] is gated
/// on a live scenario session, and materialization calls the scenario object
/// factories. Nothing in `build` reads scenario state, so it does not matter
/// that `AppBuilder::with_game_plugins` registers this plugin before
/// `NovaScenarioPlugin` - which is what the examples do.
///
/// The stages are chained, so bevy applies each one's commands before the next
/// queries: the session check runs first, so no frame can hand a new session
/// work the previous one asked for; the observer is read next, so a crossing
/// is acted on in the frame it is noticed; requesting before polling is what
/// lets a job be started and collected in the same frame if a worker is that
/// fast; adopting after materializing is what hands a body to a cell spawned
/// this frame instead of freezing it; adopting before retiring is what takes a
/// body that left a retiring cell out of it before the cell freezes; retiring
/// last is what keeps a sector materialized this frame from being taken back
/// by the same frame that made it.
pub struct NovaWorldPlugin<G: SectorGenerator>(PhantomData<fn() -> G>);

impl<G: SectorGenerator> Default for NovaWorldPlugin<G> {
    fn default() -> Self {
        Self(PhantomData)
    }
}

/// Whether [`NovaWorldSystems::Cleanup`] runs this frame: the config was
/// removed since the last frame, no scenario is live, the scenario changed,
/// or the config was inserted or replaced.
///
/// One system that reads every term every frame, not an `or_else` chain of
/// bevy conditions. A chain stops at the first true term, and a skipped
/// change-detection term keeps a stale baseline, so when the scenario changed
/// and the config armed in ONE frame (the pause menu's Load last save) the
/// config term fired a second `Cleanup` on the quiet frame behind the
/// restore, and the restored ledger, chart, jobs and clock were discarded.
fn world_cleanup_wanted<G: SectorGenerator>(
    config: Option<Res<WorldConfig<G>>>,
    current: Res<CurrentScenario>,
    mut existed: Local<bool>,
) -> bool {
    let removed = *existed && config.is_none();
    *existed = config.is_some();
    let not_live = current.0.is_none();
    let scenario_changed = current.is_changed();
    let config_changed = config.as_ref().is_some_and(|config| config.is_changed());
    removed || not_live || scenario_changed || config_changed
}

/// Which generator's [`NovaWorldPlugin`] this app installed.
///
/// Not generic on purpose: a second plugin of ANOTHER generator has to find
/// the first one's marker, and a `Marker<G>` would be a different resource to
/// it.
#[derive(Resource)]
struct InstalledGenerator(&'static str);

impl<G: SectorGenerator> Plugin for NovaWorldPlugin<G> {
    fn build(&self, app: &mut App) {
        trace!("NovaWorldPlugin<{}>: build", type_name::<G>());

        if let Some(installed) = app.world().get_resource::<InstalledGenerator>() {
            panic!(
                "nova_world: NovaWorldPlugin<{}> is already installed, so NovaWorldPlugin<{}> \
                 would stream a second world over the same sectors; an app holds exactly one \
                 generator",
                installed.0,
                type_name::<G>()
            );
        }
        app.insert_resource(InstalledGenerator(type_name::<G>()));
        app.init_resource::<ReadySectors>();
        app.init_resource::<SectorFaults>();
        app.init_resource::<SectorJobStats>();
        app.init_resource::<FrozenSectors>();
        app.init_resource::<WorldClock>();
        app.init_resource::<crate::frozen::SettlingBodies>();
        app.register_type::<crate::frozen::SettlingBodies>();
        app.init_resource::<crate::streaming::ClearedConfig>();
        // `sample_current_sector` writes the scenario event world. The
        // scenario loader inserts it in the game; a rig that streams a world
        // with no loader still runs the stage.
        app.init_resource::<NovaEventWorld>();
        app.add_message::<SectorCrossed>();
        app.add_message::<SectorThawed>();
        app.add_observer(crate::streaming::rename_dead_generated_station);
        // `ClearedConfig` holds a `Tick` in a plain field, which bevy's
        // periodic tick sweep cannot reach on its own. Without this the
        // recorded tick and the config's own would drift apart on a long
        // session and the ordering guard would refuse a healthy frame.
        app.add_observer(
            |check: On<CheckChangeTicks>, mut cleared: ResMut<crate::streaming::ClearedConfig>| {
                cleared.check_tick(*check);
            },
        );

        app.configure_sets(
            Update,
            (
                NovaWorldSystems::Cleanup.run_if(world_cleanup_wanted::<G>),
                (
                    NovaWorldSystems::Observe.run_if(resource_exists::<WorldConfig<G>>),
                    (
                        NovaWorldSystems::Request,
                        NovaWorldSystems::Collect,
                        NovaWorldSystems::Materialize,
                        NovaWorldSystems::Adopt,
                        NovaWorldSystems::Retire,
                    )
                        .chain()
                        .run_if(
                            resource_exists::<WorldConfig<G>>
                                .and_then(resource_exists::<CurrentSector>),
                        ),
                )
                    .chain()
                    .run_if(scenario_is_live),
            )
                .chain(),
        );

        app.add_systems(
            Update,
            (
                clear_sector_work::<G>.in_set(NovaWorldSystems::Cleanup),
                (advance_world_clock, track_current_sector::<G>).in_set(NovaWorldSystems::Observe),
                fire_sector_entered
                    .in_set(NovaWorldSystems::Observe)
                    .after(track_current_sector::<G>),
                sample_current_sector
                    .in_set(NovaWorldSystems::Observe)
                    .after(track_current_sector::<G>)
                    .before(ScenarioPulseSystems),
                request_sectors::<G>.in_set(NovaWorldSystems::Request),
                collect_sector_jobs::<G>.in_set(NovaWorldSystems::Collect),
                (materialize_ready_sector::<G>, materialize_pending_bodies)
                    .chain()
                    .in_set(NovaWorldSystems::Materialize),
                adopt_moving_bodies::<G>.in_set(NovaWorldSystems::Adopt),
                retire_sectors::<G>.in_set(NovaWorldSystems::Retire),
            ),
        );
    }
}
