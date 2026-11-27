//! The base game's cluster policy: where the open world's places are and what
//! each one holds.
//!
//! PURE, like every generator: nothing here touches a `World`, reads a
//! resource or draws from the ambient RNG.
//!
//! # Clusters are global, cells only own bodies
//!
//! A cluster is decided at a node of a global 50 km lattice, from a stream
//! keyed by the world seed and the node alone. It is one of four
//! [`ClusterType`]s, or nothing, and every body in it has one world position.
//! The cell a body's centre falls in OWNS that body. A cell asks every node
//! whose cluster could put a body inside it (the halo, [`halo_nodes`]),
//! replays each cluster the same way any other cell would, and keeps the
//! bodies it owns. So a cluster whose bodies stand on both sides of a face is
//! one cluster, and a neighbour generated first, last or never cannot change
//! it.
//!
//! # Every planned body is accounted for
//!
//! A cell resolves the bodies it owns in one fixed order - every cluster's
//! parents, then every cluster's rocks by node and index, then every
//! cluster's hulls by node and index, then every station, then every living
//! station's traffic hulls, then its background scatter - and each one is
//! placed or skipped for a named reason: its clearance sphere crosses a face
//! of its cell, it comes within [`CLEARANCE_MARGIN`] of a body placed before
//! it, or it is a hull with no companion. [`SectorClusters`] counts
//! all three. A PARENT - a cluster's planetoid - is never skipped: the core
//! pull keeps it inside its cell and the lattice keeps it clear of every other
//! parent, so a parent that does not fit is a generator bug and a loud
//! [`SectorFault::Generation`].
//!
//! # A hull never floats alone
//!
//! A cell places a hull only beside a rock or planetoid of the hull's OWN
//! cluster placed in the SAME cell, so every streamed ship is part of a
//! place and never an orphan across a face from its field. Hulls resolve after
//! every rock for that reason. A hull whose cluster placed nothing else in the
//! cell tries its escorts - rocks its cluster planned around that hull, on the
//! side that faces the anchor - in order, and places the first that fits in
//! the cell beside it. Each escort it tried and could not fit is skipped and
//! counted, and a hull none of whose escorts fits is skipped as
//! [`SkipType::Companion`]. Escorts are drawn at the node like every other
//! body, so they count toward the cluster's extent, the halo and the gap
//! between clusters, and a cell never looks past its own faces for one.
//! An overlap retry moves an ambiguous mobile body, or translates a placed
//! escort and its paired hull together. It preserves the same-cell companion
//! rule and their authored separation, or fails with a named sector fault.
//!
//! # A living station has workers
//!
//! The cell that owns a living station also plans the station's roster
//! ([`station_roster`]) in a 2 km band past the station and every hull it
//! holds for sale ([`station_worker_distance`]), whatever the station's
//! cluster drew: miners, traders and patrols, one hull each, laid out for the
//! worker's role. A worker whose hull its civilization cannot build
//! ([`worker_buildable`]) is not planned and leaves a gap in the ids, like a
//! skipped hull. Workers resolve after every other body, so no existing body
//! moves. A cell skips a worker like any hull, and also skips one that stands
//! past its cluster's extent. A worker needs no companion: its station
//! already has one in the cell. It belongs to its station's civilization, has
//! no escorts and takes the same patrol as any intact ship.
//!
//! Once every body stands, each placed worker gets its [`StationAssignment`].
//! Miner `k` of a station mines the `k`-th nearest rock of the station's own
//! cluster that the cell placed, wrapping round when the miners outnumber the
//! rocks; every generated rock kind yields ore. A miner in a cell that placed
//! no rock of its cluster flies [`WorkerRunType::Idle`]. Every trader flies
//! [`WorkerRunType::Trade`]: its market is picked per trip, live. Every patrol
//! flies [`WorkerRunType::Patrol`] round its station, and its crew's patrol
//! loop is planned round the station, in the station's level plane, the
//! patrol radius past the station's clearance, instead of round where the
//! patrol stands.
//!
//! # Every hull is a generated ship
//!
//! A cell lays out every hull it owns with [`plan_ship`] BEFORE it checks
//! where the hull fits: the checks measure the ship's own clearance, and a
//! planned hull reserves [`SECTOR_SHIP_CLEARANCE_MAX`] in the cluster's
//! extent and halo. A layout or content fault fails the cell; only the
//! spatial checks above skip a hull.
//!
//! # The environment decides
//!
//! The type, its body counts and the rock and world mixes read the
//! three [`crate::EnvironmentFields`] at the cluster's drawn anchor, TOGETHER
//! and continuously: dense material grows asteroid-rich, rock-only and
//! planet-heavy clusters, traffic takes the worlds and grows derelict fields,
//! volatiles favour worlds and turn rocks and worlds to ice and carbon, and
//! thin quiet space grows nothing. A cell that owns no cluster body may draw a
//! small background scatter instead, so open space is not always empty.

use std::collections::HashMap;

use bevy::prelude::{Quat, Vec3};
use nova_assets::prelude::ASTEROID_TEXTURE_PATH;
use nova_events::prelude::{Meters, Meters3, MetersPerSecond3, MetersPerSecondSquared};
use nova_gameplay::prelude::{
    circular_orbit_speed, seeded_name, station_roster, unit_sphere_point, Allegiance, AssetRef,
    CivilizationId, ClusterType, Fnv32, GameConsumables, GameItems, GravitySettings, GravityWell,
    SeedStream, StationAssignment, StationWorkerType, TraderMarket, WorkerRunType,
};
use nova_scenario::prelude::{
    asteroid_seed_from_id, station_orbit_velocity, AsteroidConfig, PlanetConfig, PlanetType,
    ShipDesign, SpaceshipConfig, SpaceshipController, StationConfig, StationDesign,
    StationDesignSource, StationHullOffer, ASTEROID_GEOMETRIC_FACTOR_MAX, KIND_CARBON, KIND_ICE,
    KIND_METAL, KIND_ROCK,
};
use nova_ship::prelude::{
    box_corners, design_envelope, sale_spots, DesignSection, PlacedSectionCollider,
    SaleSpotFailure, SectionConfig,
};
use nova_world::prelude::*;

use crate::{
    civilizations::{CivilizationField, CivilizationStatusType},
    environment::{Environment, EnvironmentFields},
    sector_ships::{
        patrol_key, plan_patrol, plan_ship, trader_market, worker_buildable, HullLineageType,
        HullRoleType, HullSlot, PlannedShip, PATROL_RADIUS,
    },
    sector_stations::StationClaims,
    ship_parts::ShipPartSnapshot,
    station_hulls::station_hulls,
    station_layout::{station_ceiling, station_visitor},
    NovaLayeredWorld, CLEARANCE_MARGIN,
};

/// The spacing of the cluster lattice: at most one cluster per node.
///
/// About one interesting place per 50 km of travel on each axis, so a 160 km
/// window holds a few clusters and long runs of open space between them.
pub(crate) const CLUSTER_LATTICE: Meters = Meters(50_000.0);

/// The numerals a cluster's worlds are told apart by, in draw order. One per
/// world a cluster can hold: [`WORLD_CORNERS`] lays out none to four.
const WORLD_NUMERALS: [&str; 4] = ["I", "II", "III", "IV"];

const _: () = assert!(WORLD_CORNERS.len() == WORLD_NUMERALS.len() + 1);

/// The name of world `index` of the cluster at lattice `node` in the world of
/// `seed`: the cluster's seeded name and the world's numeral, as `Halmar II`.
///
/// PURE, and keyed by the seed and the node alone, like the cluster: every
/// cell, every visit and every Load names the world the same. The name comes
/// off its own stream, so it moves no cluster draw. Two clusters can draw the
/// same name; the numeral tells the worlds of one cluster apart.
///
/// # Panics
///
/// On an `index` past the four worlds a cluster can hold.
pub fn generated_planet_name(seed: u32, node: [i32; 3], index: usize) -> String {
    let mut stream = SeedStream::new(
        Fnv32::new()
            .write(&seed.to_le_bytes())
            .write(b"cluster-name")
            .write(&node[0].to_le_bytes())
            .write(&node[1].to_le_bytes())
            .write(&node[2].to_le_bytes())
            .finish(),
    );
    let numeral = WORLD_NUMERALS.get(index).unwrap_or_else(|| {
        panic!(
            "nova_world_base: world {index} of {} is past the {} a cluster holds",
            Cluster::slug(node),
            WORLD_NUMERALS.len()
        )
    });
    format!("{} {numeral}", seeded_name(&mut stream))
}

/// How many seeded phases around a world a station tries for an orbit that
/// clears every member of its cluster before the world is given up.
const STATION_ORBIT_PHASES: usize = 8;

/// How many seeded sides of a rock a station tries to stand on after the
/// side facing the anchor, before the next rock is tried.
const STATION_STAND_SIDES: usize = 4;

/// How far a cluster's anchor may move off its node, as a fraction of the half
/// spacing: +/-10 km on each axis. Jitter is what keeps clusters off a
/// visible grid.
///
/// Bounded, because the gap between clusters rests on it: two anchors stay at
/// least `CLUSTER_LATTICE * (1 - CLUSTER_JITTER)`, 30 km, apart on the axis
/// their nodes differ on.
const CLUSTER_JITTER: f32 = 0.4;

/// The farthest any body's clearance sphere may reach from its cluster's
/// anchor.
///
/// A cluster is a PLACE a pilot flies into, not a region: every body of one
/// stands within this of its anchor. `validate` refuses the generator when its
/// own bands derive a wider cluster, so retuning a band cannot quietly grow
/// clusters into each other.
const CLUSTER_EXTENT_MAX: Meters = Meters(9_000.0);

/// How far from a station a rock its miners cut at may stand: across its
/// whole cluster, since every body of one stands within
/// [`CLUSTER_EXTENT_MAX`] of the anchor. A station's own rocks are nearer
/// than any other cluster's in nearly every draw, and a miner cuts at the
/// nearest (`station_ledger::mine_site`).
pub(crate) const STATION_ROCK_REACH: Meters = Meters(2.0 * CLUSTER_EXTENT_MAX.get());

/// The nominal radius band a rock is drawn from. The meshed rock reaches up to
/// [`ASTEROID_GEOMETRIC_FACTOR_MAX`] times past it, which is the clearance it
/// is spaced by.
const ROCK_RADIUS: (Meters, Meters) = (Meters(25.0), Meters(120.0));

/// The power a rock's radius draw is raised to before it crosses
/// [`ROCK_RADIUS`]: above one, most rocks stay small and a few are large.
const ROCK_RADIUS_SKEW: i32 = 3;

/// The mean radius band a planetoid is drawn from.
///
/// 500-1,600 m: big enough to read as a WORLD against a 120 m rock beside it,
/// small enough that a 32 km cell is still a place you fly across.
const PLANETOID_RADIUS: (Meters, Meters) = (Meters(500.0), Meters(1_600.0));

/// How far a planetoid's sphere of influence reaches, in multiples of its
/// outer body radius, under the default [`GravitySettings`].
///
/// The widest world reaches about 5.9 km, and the wells of a cluster's worlds
/// overlap: [`WORLD_SPACING`] keeps their BODIES apart, not their wells. The
/// surface pull this asks for is the same for every size, and `validate`
/// refuses it past the gravity cap rather than let the cap shrink every well.
const PLANETOID_SOI_REACH: f32 = 3.5;

/// How far apart the centres of two neighbouring worlds of one cluster stand.
///
/// Two to four worlds stand at the corners of a pair, a triangle or a
/// tetrahedron around the anchor, every edge one drawn spacing long. The inner
/// edge has to clear two of the widest worlds and [`CLEARANCE_MARGIN`];
/// `validate` refuses it otherwise.
const WORLD_SPACING: (Meters, Meters) = (Meters(3_900.0), Meters(4_300.0));

/// How many worlds a planet-heavy cluster places, more with more volatiles.
const PLANET_HEAVY_WORLDS: (usize, usize) = (2, 4);

/// Where each of a cluster's worlds stands around its anchor, by count, for a
/// spacing of one: one world on the anchor, then a pair, an equilateral
/// triangle and a regular tetrahedron, every edge one long. A cluster turns
/// its layout by a drawn rotation and scales it by a drawn [`WORLD_SPACING`].
const WORLD_CORNERS: [&[Vec3]; 5] = {
    // Half an edge, the circumradius of a unit triangle (1 / sqrt 3), and
    // the corner coordinate of a unit tetrahedron (1 / (2 sqrt 2)).
    const H: f32 = 0.5;
    const T: f32 = 0.577_350_3;
    const Q: f32 = 0.353_553_4;
    [
        &[],
        &[Vec3::ZERO],
        &[Vec3::new(H, 0.0, 0.0), Vec3::new(-H, 0.0, 0.0)],
        &[
            Vec3::new(T, 0.0, 0.0),
            Vec3::new(-T * 0.5, H, 0.0),
            Vec3::new(-T * 0.5, -H, 0.0),
        ],
        &[
            Vec3::new(Q, Q, Q),
            Vec3::new(Q, -Q, -Q),
            Vec3::new(-Q, Q, -Q),
            Vec3::new(-Q, -Q, Q),
        ],
    ]
};
const _: () = assert!(
    PLANET_HEAVY_WORLDS.1 < WORLD_CORNERS.len(),
    "a planet-heavy cluster may draw more worlds than there are layouts for"
);

/// How deep the shell of members around a cluster's worlds is, past the core
/// they clear.
///
/// Narrower than [`OPEN_SPREAD`]: the core already makes a world cluster the
/// widest, and [`CLUSTER_EXTENT_MAX`] is paid out of core and shell together.
const WORLD_SPREAD: (Meters, Meters) = (Meters(1_000.0), Meters(1_700.0));

/// How far from its anchor a member of a cluster with no worlds may stand.
const OPEN_SPREAD: (Meters, Meters) = (Meters(2_000.0), Meters(4_000.0));

/// How many rocks each type places, from the bottom of the band in thin
/// material to the top in dense material.
const ASTEROID_RICH_ROCKS: (usize, usize) = (12, 24);
const ROCK_ONLY_ROCKS: (usize, usize) = (10, 20);
const PLANET_HEAVY_ROCKS: (usize, usize) = (4, 10);
const DERELICT_FIELD_ROCKS: (usize, usize) = (6, 12);

/// How many hulls a derelict field places, more with more traffic.
///
/// Hulls are the costliest body to materialize, so no type places many.
const DERELICT_FIELD_HULLS: (usize, usize) = (2, 3);

/// How many escort rocks a cluster plans around each of its hulls. A cell
/// places at most one per hull, and only for a hull its cluster left alone
/// there.
const HULL_ESCORTS: usize = 3;

/// How far from its hull an escort rock stands, always on the side of the hull
/// that faces the anchor, so an escort adds less to a cluster's reach than its
/// distance.
///
/// The inner edge has to clear a hull, the widest rock and
/// [`CLEARANCE_MARGIN`]; `validate` refuses it otherwise, so a cell never
/// checks an escort against its own hull. An overlap retry keeps a placed
/// pair within this authored band.
const ESCORT_DISTANCE: (Meters, Meters) = (Meters(1_650.0), Meters(2_200.0));

/// The first ship slot of a station's workers. It stands above every
/// cluster hull slot, so a worker's `ship_key` streams never meet a cluster
/// hull's. A roster holds at most ten workers, so the slots stay apart.
const STATION_WORKER_SLOT0: usize = 64;
const _: () = assert!(DERELICT_FIELD_HULLS.1 < STATION_WORKER_SLOT0);

/// How much farther than the nearest ([`station_worker_distance`]) a worker
/// may stand from its station.
const STATION_WORKER_SPREAD: Meters = Meters(2_000.0);

/// The highest chance an asteroid-rich cluster places its one hull, at full
/// traffic.
const ASTEROID_RICH_HULL_CHANCE_MAX: f32 = 0.4;

/// The highest chance an asteroid-rich cluster places one or two worlds, and
/// the highest chance it places two, both at full quiet material.
const ASTEROID_RICH_WORLD_CHANCE_MAX: f32 = 0.55;
const ASTEROID_RICH_TWIN_CHANCE_MAX: f32 = 0.2;

/// The highest chance a cell that owns no cluster body draws a background
/// scatter.
const BACKGROUND_CHANCE_MAX: f32 = 0.35;

/// How many rocks a background scatter places, drawn evenly across the band:
/// the material already decided whether the scatter exists.
const BACKGROUND_ROCKS: (usize, usize) = (1, 5);

/// How far from its centre a background scatter's rocks may stand.
const BACKGROUND_SPREAD: (Meters, Meters) = (Meters(1_000.0), Meters(3_000.0));

/// Extra reach given past a derived bound, for the rounding of an `f32`
/// position at a few hundred kilometres.
const ROUNDING_SLACK: Meters = Meters(1.0);

/// Every natural asteroid kind. `plain` is the rendering control, not a rock a
/// world would contain.
const ROCK_KINDS: [&str; 4] = [KIND_ROCK, KIND_METAL, KIND_ICE, KIND_CARBON];

/// The fewest and most worlds a cluster of `cluster_type` draws.
const fn world_band(cluster_type: ClusterType) -> (usize, usize) {
    match cluster_type {
        ClusterType::AsteroidRich => (0, 2),
        ClusterType::RockOnly | ClusterType::DerelictField => (0, 0),
        ClusterType::PlanetHeavy => PLANET_HEAVY_WORLDS,
    }
}

/// The fewest and most hulls a cluster of `cluster_type` draws.
const fn hull_band(cluster_type: ClusterType) -> (usize, usize) {
    match cluster_type {
        ClusterType::AsteroidRich => (0, 1),
        ClusterType::RockOnly | ClusterType::PlanetHeavy => (0, 0),
        ClusterType::DerelictField => DERELICT_FIELD_HULLS,
    }
}

/// One cluster as one sector sees it: the same identity and geometry from
/// every sector, and this sector's share of its bodies.
#[derive(Clone, Debug, PartialEq)]
pub struct ClusterSummary {
    /// The cluster's id, `cluster_<x>_<y>_<z>` from its lattice node, with a
    /// negative index written `n<abs>`. Also the stem of every body id it
    /// names.
    pub id: String,
    /// What it is.
    pub cluster_type: ClusterType,
    /// Its centre: every body stands around it.
    pub anchor: Meters3,
    /// The cell the anchor is in, which owns every planetoid of the cluster.
    pub home: SectorCoord,
    /// A shared upper bound on the cluster's clearance reach from its anchor,
    /// including repositioned mobile bodies. At most 9 km.
    pub extent: Meters,
    /// How many of its bodies this sector placed.
    pub placed: usize,
    /// How many of its bodies this sector owns and skipped because the
    /// clearance sphere crosses a face.
    pub skipped_face: usize,
    /// How many of its bodies this sector owns and skipped because they come
    /// within [`CLEARANCE_MARGIN`] of a body placed before them.
    pub skipped_clearance: usize,
    /// How many of its hulls this sector owns and skipped because neither the
    /// cluster nor any of the hull's escorts placed a rock or planetoid in
    /// this sector.
    pub skipped_companion: usize,
    /// How many escort rocks this sector placed for its hulls. Counted in
    /// `placed` too.
    pub escorts: usize,
}

/// What one sector's plan did: the clusters it owns bodies of, its background
/// scatter, and every placement it made or skipped.
///
/// Diagnostics only. The streamed manifest carries bodies; a debug view or a
/// range asks this for the same numbers the generator used.
#[derive(Clone, Debug, PartialEq)]
pub struct SectorClusters {
    /// The fields at the sector's centre, which its background scatter reads.
    pub environment: Environment,
    /// Every cluster with at least one body this sector owns, in node order.
    pub clusters: Vec<ClusterSummary>,
    /// How many background rocks this sector placed. Zero in a sector that
    /// owns any cluster body.
    pub background_rocks: usize,
    /// How many bodies this sector placed in all: its manifest's object count.
    pub placed: usize,
    /// How many owned bodies this sector skipped at a face.
    pub skipped_face: usize,
    /// How many owned bodies this sector skipped for clearance.
    pub skipped_clearance: usize,
    /// How many owned hulls this sector skipped for want of a companion.
    pub skipped_companion: usize,
    /// How many escort rocks this sector placed. Counted in `placed` too.
    pub escorts: usize,
    /// How many intact ships this sector placed with no patrol loop, because
    /// too few waypoints fit around them. Each holds its spawn point.
    pub routeless_ships: usize,
}

/// What one sector's plan did, from the same plan `world` streams.
///
/// # Errors
///
/// Whatever `world` would refuse the sector for.
pub fn sector_clusters(
    world: &NovaLayeredWorld,
    input: SectorGenerationInput,
) -> Result<SectorClusters, SectorFault> {
    Ok(plan_sector(
        &EnvironmentFields::new(input.seed),
        world.parts(),
        world.items(),
        world.consumables(),
        input,
    )?
    .summary())
}

/// Refuse a geometry this policy cannot fill.
///
/// A planetoid's derived mass has to stay under the default surface gravity
/// cap, two neighbouring worlds and an escort and its hull have to clear each
/// other, the widest core of worlds has to fit inside one cell, the widest
/// background scatter too, and the bands have to keep every cluster inside
/// [`CLUSTER_EXTENT_MAX`].
pub(crate) fn validate_cluster_geometry(geometry: WorldGeometry) -> Result<(), SectorFault> {
    let settings = GravitySettings::default();
    let surface = settings.soi_cutoff_accel * PLANETOID_SOI_REACH * PLANETOID_SOI_REACH;
    if surface > settings.max_surface_gravity {
        return Err(SectorFault::Config {
            field: "generator.planetoid_soi_reach",
            value: format!(
                "{PLANETOID_SOI_REACH} body radii, a {} m/s^2 surface pull past the {} m/s^2 cap",
                MetersPerSecondSquared::from_engine(surface).get(),
                MetersPerSecondSquared::from_engine(settings.max_surface_gravity).get()
            ),
        });
    }
    let worlds = widest_planetoid() * 2.0 + CLEARANCE_MARGIN;
    if WORLD_SPACING.0 < worlds {
        return Err(SectorFault::Config {
            field: "generator.world_spacing",
            value: format!(
                "{} m, under the {} m two of the widest worlds need",
                WORLD_SPACING.0.get(),
                worlds.get()
            ),
        });
    }
    let escort = SECTOR_SHIP_CLEARANCE_MAX + rock_clearance_max() + CLEARANCE_MARGIN;
    if ESCORT_DISTANCE.0 < escort {
        return Err(SectorFault::Config {
            field: "generator.escort_distance",
            value: format!(
                "{} m, under the {} m a hull and the widest rock need",
                ESCORT_DISTANCE.0.get(),
                escort.get()
            ),
        });
    }
    if extent_max() > CLUSTER_EXTENT_MAX {
        return Err(SectorFault::Config {
            field: "generator.cluster_extent",
            value: format!(
                "{} m, past the {} m cluster extent limit",
                extent_max().get(),
                CLUSTER_EXTENT_MAX.get()
            ),
        });
    }
    let core = core_reach_max() + ROUNDING_SLACK;
    geometry.require_owning_edge(
        0.0,
        core,
        &format!("a core of planetoids reaching {} m", core.get()),
    )?;
    let scatter = background_reach_max() + ROUNDING_SLACK;
    geometry.require_owning_edge(
        0.0,
        scatter,
        &format!("a background scatter reaching {} m", scatter.get()),
    )
}

/// One body the policy plans, before a cell decides whether it fits.
#[derive(Clone, Debug)]
enum ClusterBody {
    Rock {
        radius: Meters,
        kind: &'static str,
    },
    Planetoid(PlanetConfig),
    /// A hull as its cluster plans it: where it stands and its draws, not
    /// yet laid out.
    Hull {
        yaw: f32,
        lineage: f32,
    },
    /// A hull the cell owns, laid out. Only a cell's own bodies carry one.
    Ship(Box<PlannedShip>),
    /// A civilization's station, posed in its cluster.
    Station(Box<PlannedStation>),
}

impl ClusterBody {
    /// The clearance sphere `validate_manifest` measures the body by. A
    /// planned hull reserves the most any hull may declare, so a cluster's
    /// extent and halo hold whatever ship it turns into.
    fn clearance(&self) -> Meters {
        match self {
            Self::Rock { radius, .. } => Meters(radius.get() * ASTEROID_GEOMETRIC_FACTOR_MAX),
            Self::Planetoid(config) => config.body_radius(),
            Self::Hull { .. } => SECTOR_SHIP_CLEARANCE_MAX,
            Self::Ship(ship) => ship.clearance,
            Self::Station(station) => station.clearance,
        }
    }

    /// Whether a hull or a station of the same cluster may stand in a cell
    /// because this body stands there: a rock or a planetoid keeps it
    /// company, another hull or station does not.
    fn can_accompany(&self) -> bool {
        matches!(self, Self::Rock { .. } | Self::Planetoid(_))
    }
}

/// One station a cluster hosts, posed before any cell checks where it fits.
#[derive(Clone, Debug)]
struct PlannedStation {
    /// The radius around its root that holds the hull.
    clearance: Meters,
    /// Its full orientation.
    rotation: Quat,
    /// The well it orbits, as the centre and `mu` in engine units, or `None`
    /// for a station at rest beside a rock.
    orbit: Option<(Vec3, f32)>,
    /// The civilization that keeps it, or kept it.
    civilization: CivilizationId,
    /// Whether it is dead: an extinct civilization's, spawned `derelict`.
    dead: bool,
    /// Its side: the civilization's, or Neutral when dead.
    allegiance: Allegiance,
    /// The pinned design it is built from, copied into its manifest entry.
    design: StationDesign,
    /// The hulls it sells: [`station_hulls`] for a living station, none for
    /// a dead one.
    hulls: Vec<StationHullOffer>,
    /// What a living station prices its trades by, its design's stock as
    /// the target; `None` for a dead one.
    market: Option<TraderMarket>,
}

/// Where a station stands in a cluster, as [`station_pose`] decides it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StationPose {
    pub(crate) position: Meters3,
    rotation: Quat,
    orbit: Option<(Vec3, f32)>,
    /// The unit direction from the body the station stands by, out through
    /// the station: the side its space is open on, where the start berths
    /// the player ship from.
    pub(crate) open: Vec3,
}

/// One body of a cluster, where it stands, and the cell that owns it.
#[derive(Clone, Debug)]
struct ClusterMember {
    body: ClusterBody,
    position: Meters3,
    owner: SectorCoord,
}

/// One hull of a cluster and the escort rocks planned around it.
#[derive(Clone, Debug)]
struct ClusterHull {
    hull: ClusterMember,
    /// [`HULL_ESCORTS`] rocks around the hull, in the order a cell tries
    /// them. Only the cell that owns the hull places one, and only one.
    escorts: Vec<ClusterMember>,
}

/// One cluster, decided at its lattice node. The same value from every cell.
#[derive(Clone, Debug)]
pub(crate) struct Cluster {
    node: [i32; 3],
    cluster_type: ClusterType,
    /// The fields at its drawn anchor, which decided it.
    environment: Environment,
    pub(crate) anchor: Meters3,
    home: SectorCoord,
    /// Its planetoids, none to four. Each one must be placed.
    parents: Vec<ClusterMember>,
    /// Its rocks. Each one may be skipped.
    rocks: Vec<ClusterMember>,
    /// Its hulls. Each one may be skipped, and is without a companion.
    hulls: Vec<ClusterHull>,
}

impl Cluster {
    pub(crate) fn slug(node: [i32; 3]) -> String {
        let [x, y, z] = node.map(|index| {
            if index < 0 {
                format!("n{}", index.unsigned_abs())
            } else {
                index.to_string()
            }
        });
        format!("cluster_{x}_{y}_{z}")
    }

    /// Every body it plans, every escort included.
    fn bodies(&self) -> impl Iterator<Item = &ClusterMember> {
        self.parents.iter().chain(&self.rocks).chain(
            self.hulls
                .iter()
                .flat_map(|hull| std::iter::once(&hull.hull).chain(&hull.escorts)),
        )
    }

    /// How far its farthest clearance sphere reaches from the anchor, every
    /// escort included.
    #[cfg(test)]
    fn extent(&self) -> Meters {
        self.bodies().fold(Meters::ZERO, |widest, member| {
            widest.max(member.position.distance(self.anchor) + member.body.clearance())
        })
    }
}

/// Where a planned body came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum BodySource {
    Parent([i32; 3], usize),
    Rock([i32; 3], usize),
    Hull([i32; 3], usize),
    /// An escort of the hull at that index, and its own index.
    Escort([i32; 3], usize, usize),
    /// The cluster's one station.
    Station([i32; 3]),
    /// A worker of the cluster's living station: its index in the roster
    /// and its type.
    StationWorker([i32; 3], usize, StationWorkerType),
    Background,
}

impl BodySource {
    fn node(self) -> Option<[i32; 3]> {
        match self {
            Self::Parent(node, _)
            | Self::Rock(node, _)
            | Self::Hull(node, _)
            | Self::Escort(node, ..)
            | Self::Station(node)
            | Self::StationWorker(node, ..) => Some(node),
            Self::Background => None,
        }
    }

    /// The node and ship slot of a source that plans a ship.
    fn ship_slot(self) -> Option<([i32; 3], usize)> {
        match self {
            Self::Hull(node, slot) => Some((node, slot)),
            Self::StationWorker(node, index, _) => Some((node, STATION_WORKER_SLOT0 + index)),
            _ => None,
        }
    }
}

/// Why a planned body was not placed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SkipType {
    /// Its clearance sphere crosses a face of the cell its centre is in, or a
    /// station's worker stands past its cluster's extent.
    Face,
    /// It comes within [`CLEARANCE_MARGIN`] of a body placed before it.
    Clearance,
    /// It is a hull, its cluster placed no rock or planetoid in its cell, and
    /// none of its escorts fits there; or it is a station and its cluster
    /// placed no rock or planetoid in its cell, which refuses the cell.
    Companion,
}

impl SkipType {
    const fn label(self) -> &'static str {
        match self {
            Self::Face => "face",
            Self::Clearance => "clearance",
            Self::Companion => "companion",
        }
    }
}

/// One body a cell owns, and what the cell did with it.
#[derive(Clone, Debug)]
struct PlannedBody {
    id: GeneratedBodyId,
    source: BodySource,
    body: ClusterBody,
    position: Meters3,
    /// `None` when placed.
    skipped: Option<SkipType>,
}

#[derive(Debug)]
enum OrbitSeedError {
    AmbiguousWells(usize),
    InvalidGeometry,
}

/// A unique well gets a seeded tangent only inside its unfaded, collision-clear
/// band and only if the nominal circle stays in the well's owning sector. A
/// retired cell freezes both bodies and its return resumes the phase they
/// froze at; later motion is not guaranteed to remain bounded. A nearby but unsafe well gets an outward escape
/// trajectory, not an unpowered fall. No reachable well means an explicit
/// free-space coasting start at zero velocity.
fn generated_initial_velocity(
    id: &str,
    position: Meters3,
    clearance: Meters,
    sector: SectorCoord,
    edge: Meters,
    wells: &[(Vec3, SectorCoord, GravityWell)],
    settings: &GravitySettings,
) -> Result<MetersPerSecond3, SectorFault> {
    let origin = position.to_engine();
    let reachable: Vec<_> = wells
        .iter()
        .filter(|(center, _, well)| origin.distance(*center) < well.soi_radius)
        .collect();
    let velocity = match reachable.as_slice() {
        [] => Ok(MetersPerSecond3::ZERO),
        [(center, owner, well)] => {
            let radius = origin.distance(*center);
            let clearance = clearance.to_engine();
            let cell_offset = (*center - sector.centre(edge).to_engine())
                .abs()
                .max_element();
            let whole_orbit_has_one_well = wells.iter().all(|(other_center, _, other)| {
                other_center == center
                    || center.distance(*other_center) > radius + clearance + other.soi_radius
            });
            if *owner == sector
                && whole_orbit_has_one_well
                && radius > well.body_radius + clearance * 2.0
                && radius + clearance < well.soi_radius * (1.0 - settings.fade_fraction)
                && cell_offset + radius + clearance < edge.to_engine() * 0.5
            {
                seeded_orbit_velocity(id, origin, *center, well)
            } else {
                (origin - *center)
                    .try_normalize()
                    .ok_or(OrbitSeedError::InvalidGeometry)
                    .and_then(|direction| {
                        let speed = (2.0 * well.mu / radius).sqrt();
                        let velocity = MetersPerSecond3::from_engine(direction * speed);
                        velocity
                            .is_finite()
                            .then_some(velocity)
                            .ok_or(OrbitSeedError::InvalidGeometry)
                    })
            }
        }
        _ => Err(OrbitSeedError::AmbiguousWells(reachable.len())),
    };
    velocity.map_err(|error| SectorFault::Generation {
        id: id.to_string(),
        field: "initial_velocity",
        value: match error {
            OrbitSeedError::AmbiguousWells(count) => format!("{count} wells overlap this body"),
            OrbitSeedError::InvalidGeometry => {
                "no finite seeded orbit or escape vector".to_string()
            }
        },
    })
}

/// Seed an orthogonal tangent deterministically, independent of generation
/// order; use the same unclamped inverse-square mu as the FixedUpdate force.
fn seeded_orbit_velocity(
    id: &str,
    position: Vec3,
    center: Vec3,
    well: &GravityWell,
) -> Result<MetersPerSecond3, OrbitSeedError> {
    let radial = (position - center)
        .try_normalize()
        .ok_or(OrbitSeedError::InvalidGeometry)?;
    let axis = if radial.y.abs() < 0.8 {
        Vec3::Y
    } else {
        Vec3::X
    };
    let mut tangent = radial
        .cross(axis)
        .try_normalize()
        .ok_or(OrbitSeedError::InvalidGeometry)?;
    if asteroid_seed_from_id(id) & 1 != 0 {
        tangent = -tangent;
    }
    let speed = circular_orbit_speed(well.mu, position.distance(center));
    let velocity = MetersPerSecond3::from_engine(tangent * speed);
    velocity
        .is_finite()
        .then_some(velocity)
        .ok_or(OrbitSeedError::InvalidGeometry)
}

/// Everything one cell planned.
#[derive(Clone, Debug)]
pub(crate) struct SectorPlan {
    /// The world seed, which names the cell's planetoids.
    seed: u32,
    coord: SectorCoord,
    edge: Meters,
    environment: Environment,
    /// Every cluster with at least one body this cell owns, in node order.
    clusters: Vec<Cluster>,
    /// Every body this cell owns, in resolve order.
    bodies: Vec<PlannedBody>,
}

impl SectorPlan {
    /// Move candidates inside multiple wells and any placed escort/hull pair
    /// together. Both must fit the cell, cluster reach, and other bodies.
    fn reposition_overlaps(&mut self, seed: u32) -> Result<(), SectorFault> {
        let settings = GravitySettings::default();
        let wells: Vec<_> = self
            .clusters
            .iter()
            .flat_map(|cluster| {
                cluster.parents.iter().filter_map(|parent| {
                    let ClusterBody::Planetoid(config) = &parent.body else {
                        return None;
                    };
                    Some((
                        parent.position.to_engine(),
                        parent.owner,
                        GravityWell::from_mass(
                            config.mass,
                            config.body_radius().to_engine(),
                            &settings,
                        ),
                    ))
                })
            })
            .collect();
        let centre = self.coord.centre(self.edge).get();
        for index in 0..self.bodies.len() {
            let body = &self.bodies[index];
            if body.skipped.is_some() || matches!(body.body, ClusterBody::Planetoid(_)) {
                continue;
            }
            let original = body.position.to_engine();
            if wells
                .iter()
                .filter(|(center, _, well)| original.distance(*center) < well.soi_radius)
                .count()
                < 2
            {
                continue;
            }
            let Some(cluster) = self
                .clusters
                .iter()
                .find(|cluster| body.source.node() == Some(cluster.node))
            else {
                return Err(SectorFault::Generation {
                    id: body.id.to_string(),
                    field: "placement",
                    value: format!(
                        "seed {seed} sector {} has no owning cluster for an overlapped body",
                        self.coord
                    ),
                });
            };
            let clearance = body.body.clearance();
            let limit = extent(cluster.cluster_type).get() - clearance.get();
            let paired = match body.source {
                BodySource::Escort(node, hull_index, _) => self
                    .bodies
                    .iter()
                    .enumerate()
                    .find(|(_, other)| {
                        other.skipped.is_none()
                            && other.source == BodySource::Hull(node, hull_index)
                    })
                    .map(|(index, other)| (index, other.position)),
                BodySource::Hull(node, hull_index) => self
                    .bodies
                    .iter()
                    .enumerate()
                    .find(|(_, other)| {
                        other.skipped.is_none()
                            && matches!(other.source, BodySource::Escort(escort_node, escort_hull, _)
                                if escort_node == node && escort_hull == hull_index)
                    })
                    .map(|(index, other)| (index, other.position)),
                _ => None,
            };
            let available = |position: Meters3, well_free: bool| {
                let companion = paired.map(|(paired_index, paired_position)| {
                    (
                        paired_index,
                        Meters3::from_engine(
                            paired_position.to_engine() + position.to_engine() - original,
                        ),
                    )
                });
                let pair_clear = companion.is_none_or(|(paired_index, paired_position)| {
                    let distance = position.distance(paired_position).get();
                    (ESCORT_DISTANCE.0.get()..=ESCORT_DISTANCE.1.get()).contains(&distance)
                        && bodies_clear(
                            position,
                            clearance,
                            paired_position,
                            self.bodies[paired_index].body.clearance(),
                            CLEARANCE_MARGIN,
                        )
                });
                pair_clear
                    && std::iter::once((index, position)).chain(companion).all(
                        |(candidate_index, candidate)| {
                            let candidate_clearance = self.bodies[candidate_index].body.clearance();
                            candidate.get().is_finite()
                                && SectorCoord::containing(candidate, self.edge) == self.coord
                                && (candidate.get() - centre).abs().max_element()
                                    + candidate_clearance.get()
                                    <= self.edge.get() * 0.5
                                && candidate.distance(cluster.anchor).get()
                                    <= extent(cluster.cluster_type).get()
                                        - candidate_clearance.get()
                                && self.bodies.iter().enumerate().all(|(other_index, other)| {
                                    other_index == index
                                        || companion.is_some_and(|(paired_index, _)| {
                                            paired_index == other_index
                                        })
                                        || other.skipped.is_some()
                                        || bodies_clear(
                                            other.position,
                                            other.body.clearance(),
                                            candidate,
                                            candidate_clearance,
                                            CLEARANCE_MARGIN,
                                        )
                                })
                                && wells
                                    .iter()
                                    .filter(|(center, _, well)| {
                                        candidate.to_engine().distance(*center) < well.soi_radius
                                    })
                                    .count()
                                    <= 1
                                && (!well_free
                                    || wells.iter().all(|(center, _, well)| {
                                        candidate.to_engine().distance(*center) >= well.soi_radius
                                    }))
                        },
                    )
            };
            let mut stream = SeedStream::new(
                Fnv32::new()
                    .write(&seed.to_le_bytes())
                    .write(b"overlap-placement")
                    .write(body.id.to_string().as_bytes())
                    .finish(),
            );
            let mut replacement = None;
            // A full orbit must remain clear of all other wells, not just
            // start at a point where one well happens to dominate.
            for (center, owner, well) in &wells {
                if *owner != self.coord {
                    continue;
                }
                let cell_offset = (*center - self.coord.centre(self.edge).to_engine())
                    .abs()
                    .max_element();
                let low = well.body_radius + clearance.to_engine() * 2.0 + 0.01;
                let high = (well.soi_radius * (1.0 - settings.fade_fraction)
                    - clearance.to_engine())
                .min(self.edge.to_engine() * 0.5 - cell_offset - clearance.to_engine());
                if high <= low {
                    continue;
                }
                for _ in 0..256 {
                    let direction = unit_sphere_point(stream.next_u32());
                    let radius = low + (high - low) * stream.unit();
                    let position = Meters3::from_engine(*center + direction * radius);
                    if available(position, false)
                        && wells.iter().all(|(other_center, _, other)| {
                            other_center == center
                                || center.distance(*other_center)
                                    > radius + clearance.to_engine() + other.soi_radius
                        })
                    {
                        replacement = Some(position);
                        break;
                    }
                }
                if replacement.is_some() {
                    break;
                }
            }
            if replacement.is_none() {
                // A body outside every well coasts; zero is never used inside
                // an overlap merely to make generation appear successful.
                for _ in 0..65_536 {
                    let direction = unit_sphere_point(stream.next_u32());
                    let distance = limit * stream.unit().cbrt();
                    let position =
                        Meters3::from_engine(cluster.anchor.to_engine() + direction * distance);
                    if available(position, true) {
                        replacement = Some(position);
                        break;
                    }
                }
            }
            let position = replacement.ok_or_else(|| SectorFault::Generation {
                id: self.bodies[index].id.to_string(),
                field: "placement",
                value: format!("seed {seed} sector {} has no unique-well safe-band or well-free position after deterministic retries", self.coord),
            })?;
            if let Some((paired_index, paired_position)) = paired {
                self.bodies[paired_index].position = Meters3::from_engine(
                    paired_position.to_engine() + position.to_engine() - original,
                );
            }
            self.bodies[index].position = position;
        }
        Ok(())
    }

    /// The placed bodies as the manifest `nova_world` checks.
    pub(crate) fn manifest(&self) -> Result<SectorManifest, SectorFault> {
        let settings = GravitySettings::default();
        let wells: Vec<_> = self
            .clusters
            .iter()
            .flat_map(|cluster| {
                cluster.parents.iter().filter_map(|parent| {
                    let ClusterBody::Planetoid(config) = &parent.body else {
                        return None;
                    };
                    Some((
                        parent.position.to_engine(),
                        parent.owner,
                        GravityWell::from_mass(
                            config.mass,
                            config.body_radius().to_engine(),
                            &settings,
                        ),
                    ))
                })
            })
            .collect();
        let mut manifest = SectorManifest {
            coord: self.coord,
            cluster_types: self
                .clusters
                .iter()
                .map(|cluster| cluster.cluster_type)
                .collect(),
            asteroids: Vec::new(),
            planets: Vec::new(),
            ships: Vec::new(),
            stations: Vec::new(),
        };
        for planned in self.bodies.iter().filter(|body| body.skipped.is_none()) {
            let id = planned.id.clone();
            let position = planned.position;
            match &planned.body {
                ClusterBody::Rock { radius, kind } => manifest.asteroids.push(SectorAsteroid {
                    config: AsteroidConfig {
                        radius: *radius,
                        initial_velocity: generated_initial_velocity(
                            &planned.id.to_string(),
                            position,
                            Meters(radius.get() * ASTEROID_GEOMETRIC_FACTOR_MAX),
                            self.coord,
                            self.edge,
                            &wells,
                            &settings,
                        )?,
                        texture: AssetRef::Path(ASTEROID_TEXTURE_PATH.to_string()),
                        kind: (*kind).into(),
                        destroy_sound: None,
                        lock_signature: None,
                        seed: Some(asteroid_seed_from_id(&id.to_string())),
                    },
                    id,
                    position,
                }),
                ClusterBody::Planetoid(config) => {
                    let BodySource::Parent(node, index) = planned.source else {
                        panic!(
                            "nova_world_base: planetoid '{id}' is not a cluster parent; only a \
                             cluster plans a world"
                        );
                    };
                    manifest.planets.push(SectorPlanet {
                        name: generated_planet_name(self.seed, node, index),
                        id,
                        position,
                        config: config.clone(),
                    });
                }
                ClusterBody::Ship(ship) => manifest.ships.push(SectorShip {
                    id,
                    position,
                    rotation: ship.rotation,
                    clearance: ship.clearance,
                    condition: ship.condition,
                    civilization: ship.civilization,
                    role: ship.role,
                    market: ship.market.clone(),
                    assignment: ship.assignment.clone(),
                    spawn: SpaceshipConfig {
                        initial_velocity: generated_initial_velocity(
                            &planned.id.to_string(),
                            position,
                            ship.clearance,
                            self.coord,
                            self.edge,
                            &wells,
                            &settings,
                        )?,
                        ..ship.spawn.clone()
                    },
                }),
                ClusterBody::Station(station) => {
                    let initial_velocity = match station.orbit {
                        Some((centre, mu)) => {
                            station_orbit_velocity(mu, centre, position.to_engine()).ok_or_else(
                                || SectorFault::Generation {
                                    id: planned.id.to_string(),
                                    field: "initial_velocity",
                                    value: "no finite orbit around its world".to_string(),
                                },
                            )?
                        }
                        None => MetersPerSecond3::ZERO,
                    };
                    manifest.stations.push(SectorStation {
                        id,
                        position,
                        rotation: station.rotation,
                        clearance: station.clearance,
                        civilization: station.civilization,
                        spawn: StationConfig {
                            design: StationDesignSource::Inline(station.design.clone()),
                            allegiance: station.allegiance,
                            derelict: station.dead,
                            initial_velocity,
                        },
                        hulls: station.hulls.clone(),
                        visitor: station_visitor(station.design.advancement),
                        market: station.market.clone(),
                    });
                }
                ClusterBody::Hull { .. } => {
                    unreachable!("a cell lays out every hull it owns before it resolves them")
                }
            }
        }
        Ok(manifest)
    }

    fn summary(&self) -> SectorClusters {
        let count = |node: Option<[i32; 3]>, skipped: Option<SkipType>| {
            self.bodies
                .iter()
                .filter(|body| node.is_none_or(|node| body.source.node() == Some(node)))
                .filter(|body| body.skipped == skipped)
                .count()
        };
        let escorts = |node: Option<[i32; 3]>| {
            self.bodies
                .iter()
                .filter(|body| body.skipped.is_none())
                .filter(|body| match body.source {
                    BodySource::Escort(escort, ..) => node.is_none_or(|node| escort == node),
                    _ => false,
                })
                .count()
        };
        SectorClusters {
            environment: self.environment,
            clusters: self
                .clusters
                .iter()
                .map(|cluster| ClusterSummary {
                    id: Cluster::slug(cluster.node),
                    cluster_type: cluster.cluster_type,
                    anchor: cluster.anchor,
                    home: cluster.home,
                    extent: extent(cluster.cluster_type),
                    placed: count(Some(cluster.node), None),
                    skipped_face: count(Some(cluster.node), Some(SkipType::Face)),
                    skipped_clearance: count(Some(cluster.node), Some(SkipType::Clearance)),
                    skipped_companion: count(Some(cluster.node), Some(SkipType::Companion)),
                    escorts: escorts(Some(cluster.node)),
                })
                .collect(),
            background_rocks: self
                .bodies
                .iter()
                .filter(|body| body.source == BodySource::Background && body.skipped.is_none())
                .count(),
            placed: count(None, None),
            skipped_face: count(None, Some(SkipType::Face)),
            skipped_clearance: count(None, Some(SkipType::Clearance)),
            skipped_companion: count(None, Some(SkipType::Companion)),
            escorts: escorts(None),
            routeless_ships: self
                .bodies
                .iter()
                .filter(|body| body.skipped.is_none())
                .filter(|body| match &body.body {
                    ClusterBody::Ship(ship) => matches!(
                        &ship.spawn.controller,
                        SpaceshipController::AI(crew) if crew.patrol.is_empty()
                    ),
                    _ => false,
                })
                .count(),
        }
    }
}

/// The weight of each type, in [`ClusterType::ALL`] order, and of no cluster
/// last. The no-cluster weight never reaches zero, so the total is always
/// positive.
fn cluster_weights(environment: Environment) -> [(Option<ClusterType>, f32); 5] {
    let Environment {
        material_density: m,
        volatiles: v,
        human_activity: h,
    } = environment;
    [
        (Some(ClusterType::AsteroidRich), 0.9 * m),
        (Some(ClusterType::RockOnly), 0.5 * m * (1.0 - h)),
        (
            Some(ClusterType::PlanetHeavy),
            0.6 * ramp(m, 0.45, 0.85) * (1.0 - 0.7 * h) * (0.6 + 0.4 * v),
        ),
        (
            Some(ClusterType::DerelictField),
            0.7 * ramp(h, 0.4, 0.8) * (1.0 - 0.5 * m),
        ),
        (None, 0.2 + 0.4 * (1.0 - m) + 0.4 * (1.0 - m) * (1.0 - h)),
    ]
}

/// The chance a cell that owns no cluster body draws a background scatter:
/// dense material, cleared by traffic.
fn background_chance(environment: Environment) -> f32 {
    BACKGROUND_CHANCE_MAX * environment.material_density * (1.0 - 0.7 * environment.human_activity)
}

/// A smoothstep from `low` to `high`.
pub(crate) fn ramp(value: f32, low: f32, high: f32) -> f32 {
    let t = ((value - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Pick one of `choices` by weight with a draw in `[0, 1)`.
///
/// The total weight is positive by construction at every caller.
pub(crate) fn pick<T: Copy>(choices: &[(T, f32)], draw: f32) -> T {
    let total: f32 = choices.iter().map(|(_, weight)| weight).sum();
    let mut target = draw * total;
    for &(choice, weight) in choices {
        if target < weight {
            return choice;
        }
        target -= weight;
    }
    // A draw just under one can round past the last running total.
    choices[choices.len() - 1].0
}

/// A rock's kind: dry dense material is rock and metal, volatile material is
/// ice, and where volatiles meet dense material it is carbon.
fn rock_kind(environment: Environment, draw: f32) -> &'static str {
    let Environment {
        material_density: m,
        volatiles: v,
        human_activity: h,
    } = environment;
    let [rock, metal, ice, carbon] = ROCK_KINDS;
    pick(
        &[
            (rock, 0.3 + 0.4 * m * (1.0 - v)),
            (metal, 0.1 + 0.5 * m * (1.0 - v)),
            // Traffic has already taken the ice.
            (ice, 0.05 + 0.8 * v * (1.0 - h)),
            (carbon, 0.1 + 0.6 * v * m),
        ],
        draw,
    )
}

/// A planetoid's type: dry dense space makes barren and molten worlds,
/// volatile space ice worlds, and volatiles with material or with traffic the
/// hazy and living ones.
fn planet_type(environment: Environment, draw: f32) -> PlanetType {
    let Environment {
        material_density: m,
        volatiles: v,
        human_activity: h,
    } = environment;
    pick(
        &[
            (PlanetType::BarrenRock, 0.2 + 0.6 * m * (1.0 - v)),
            (PlanetType::DustWorld, 0.1 + 0.4 * (1.0 - v)),
            (PlanetType::IceWorld, 0.05 + 0.8 * v),
            (PlanetType::Volcanic, 0.05 + 0.5 * m * (1.0 - v)),
            (PlanetType::Greenhouse, 0.05 + 0.5 * v * m),
            (PlanetType::Temperate, 0.05 + 0.4 * v * h),
        ],
        draw,
    )
}

/// How many of a `band` a cluster places when `richness` reads in `[0, 1]`: a
/// richer anchor widens the draw toward the top of the band.
fn member_count(band: (usize, usize), richness: f32, draw: f32) -> usize {
    let (min, max) = band;
    let span = 1.0 + (max - min) as f32 * richness;
    (min + (draw * span) as usize).min(max)
}

/// A value `draw` of the way across `band`.
fn across(band: (Meters, Meters), draw: f32) -> Meters {
    band.0 + (band.1 - band.0) * draw
}

fn rock(environment: Environment, stream: &mut SeedStream) -> ClusterBody {
    ClusterBody::Rock {
        radius: across(ROCK_RADIUS, stream.unit().powi(ROCK_RADIUS_SKEW)),
        kind: rock_kind(environment, stream.unit()),
    }
}

fn hull(stream: &mut SeedStream) -> ClusterBody {
    let yaw = stream.unit() * std::f32::consts::TAU;
    ClusterBody::Hull {
        yaw,
        lineage: stream.unit(),
    }
}

/// The cluster decided at `node`, or `None` for a node that grows none.
///
/// PURE, and never keyed by the cell asking, so every cell that replays a node
/// gets the same cluster. Every draw comes off one stream keyed by the seed
/// and the node alone, in one fixed order. The edge draws nothing: it only
/// names the home cell and each member's owning cell, and pulls a core with
/// worlds inside the home cell.
///
/// # Errors
///
/// Whatever the environment refuses, and [`SectorFault::InvalidGeometry`] for
/// a body with no finite position.
pub(crate) fn cluster_at(
    fields: &EnvironmentFields,
    seed: u32,
    edge: Meters,
    node: [i32; 3],
) -> Result<Option<Cluster>, SectorFault> {
    let mut stream = SeedStream::new(
        Fnv32::new()
            .write(&seed.to_le_bytes())
            .write(b"cluster")
            .write(&node[0].to_le_bytes())
            .write(&node[1].to_le_bytes())
            .write(&node[2].to_le_bytes())
            .finish(),
    );
    let lattice = CLUSTER_LATTICE.get();
    let jitter = CLUSTER_JITTER * lattice * 0.5;
    let [x, y, z] = node.map(|index| index as f32 * lattice);
    let drawn = Meters3::new(
        x + stream.signed() * jitter,
        y + stream.signed() * jitter,
        z + stream.signed() * jitter,
    );
    let environment = fields.sample(drawn)?;
    let Some(cluster_type) = pick(&cluster_weights(environment), stream.unit()) else {
        return Ok(None);
    };
    let Environment {
        material_density: m,
        volatiles: v,
        human_activity: h,
    } = environment;

    let worlds = match cluster_type {
        ClusterType::PlanetHeavy => member_count(PLANET_HEAVY_WORLDS, v, stream.unit()),
        ClusterType::AsteroidRich => {
            let quiet_material = m * (1.0 - h);
            let draw = stream.unit();
            if draw < ASTEROID_RICH_TWIN_CHANCE_MAX * quiet_material {
                2
            } else if draw < ASTEROID_RICH_WORLD_CHANCE_MAX * quiet_material {
                1
            } else {
                0
            }
        }
        ClusterType::RockOnly | ClusterType::DerelictField => 0,
    };
    let hulls = match cluster_type {
        ClusterType::DerelictField => member_count(DERELICT_FIELD_HULLS, h, stream.unit()),
        ClusterType::AsteroidRich => usize::from(stream.unit() < ASTEROID_RICH_HULL_CHANCE_MAX * h),
        ClusterType::RockOnly | ClusterType::PlanetHeavy => 0,
    };
    let rocks = match cluster_type {
        ClusterType::AsteroidRich => ASTEROID_RICH_ROCKS,
        ClusterType::RockOnly => ROCK_ONLY_ROCKS,
        ClusterType::PlanetHeavy => PLANET_HEAVY_ROCKS,
        ClusterType::DerelictField => DERELICT_FIELD_ROCKS,
    };
    let rocks = member_count(rocks, m, stream.unit());

    // Worlds first: their size decides how far the anchor must stand from
    // every face for each world to sit wholly inside the anchor's cell.
    let configs: Vec<PlanetConfig> = (0..worlds)
        .map(|_| {
            let radius = across(PLANETOID_RADIUS, stream.unit());
            let planet_type = planet_type(environment, stream.unit());
            let seed = stream.next_u32();
            let body_radius = radius * (1.0 + planet_type.relief());
            PlanetConfig::new(planet_type, radius, seed, planetoid_mass(body_radius))
        })
        .collect();
    let offsets: Vec<Vec3> = if worlds >= 2 {
        let spacing = across(WORLD_SPACING, stream.unit()).get();
        let axis = unit_sphere_point(stream.next_u32());
        let spin = stream.unit() * std::f32::consts::TAU;
        let rotation = Quat::from_rotation_arc(Vec3::X, axis) * Quat::from_rotation_x(spin);
        WORLD_CORNERS[worlds]
            .iter()
            .map(|corner| rotation * *corner * spacing)
            .collect()
    } else {
        vec![Vec3::ZERO; worlds]
    };
    let core = configs
        .iter()
        .zip(&offsets)
        .fold(Meters::ZERO, |widest, (config, offset)| {
            widest.max(Meters(offset.length()) + config.body_radius())
        });

    let home = SectorCoord::containing(drawn, edge);
    let anchor = if configs.is_empty() {
        drawn
    } else {
        // The anchor is pulled in until the whole core is inside its cell.
        // `validate` refused an edge under two core reaches, so the box is
        // never inverted.
        let centre = home.centre(edge).get();
        let half = Vec3::splat(edge.get() * 0.5 - (core + ROUNDING_SLACK).get());
        Meters3(centre + (drawn.get() - centre).clamp(-half, half))
    };
    let invalid = || SectorFault::InvalidGeometry {
        id: Cluster::slug(node),
    };
    if !anchor.get().is_finite() {
        return Err(invalid());
    }
    let parents = configs
        .into_iter()
        .zip(offsets)
        .map(|(config, offset)| ClusterMember {
            body: ClusterBody::Planetoid(config),
            position: Meters3(anchor.get() + offset),
            owner: home,
        })
        .collect();

    // Members stand in a shell past the core, denser toward its inner edge.
    let (inner, spread) = if worlds == 0 {
        (Meters::ZERO, across(OPEN_SPREAD, stream.unit()))
    } else {
        (
            core + member_clearance_max() + CLEARANCE_MARGIN,
            across(WORLD_SPREAD, stream.unit()),
        )
    };
    let member = |position: Meters3, body: ClusterBody| {
        if position.get().is_finite() {
            Ok(ClusterMember {
                body,
                position,
                owner: SectorCoord::containing(position, edge),
            })
        } else {
            Err(invalid())
        }
    };
    let mut rock_members = Vec::with_capacity(rocks);
    let mut hull_members = Vec::with_capacity(hulls);
    for index in 0..hulls + rocks {
        let direction = unit_sphere_point(stream.next_u32());
        let distance = inner + spread * stream.unit().sqrt();
        let position = Meters3(anchor.get() + direction * distance.get());
        if index >= hulls {
            rock_members.push(member(position, rock(environment, &mut stream))?);
            continue;
        }
        let hull = member(position, hull(&mut stream))?;
        let outward = hull.position.get() - anchor.get();
        let escorts = (0..HULL_ESCORTS)
            .map(|_| {
                let drawn = unit_sphere_point(stream.next_u32());
                // Turned to face the anchor, which bounds its reach.
                let direction = if drawn.dot(outward) > 0.0 {
                    -drawn
                } else {
                    drawn
                };
                let distance = across(ESCORT_DISTANCE, stream.unit());
                let position = Meters3(hull.position.get() + direction * distance.get());
                member(position, rock(environment, &mut stream))
            })
            .collect::<Result<_, _>>()?;
        hull_members.push(ClusterHull { hull, escorts });
    }

    Ok(Some(Cluster {
        node,
        cluster_type,
        environment,
        anchor,
        home,
        parents,
        rocks: rock_members,
        hulls: hull_members,
    }))
}

/// Where a station of `clearance` stands in `cluster`, or `None` when the
/// cluster cannot host one. The same answer from every cell: every draw is
/// keyed by the seed and the node.
///
/// A cluster with worlds puts the station in a circular orbit of the first
/// world that can take one, `body_radius + CLEARANCE_MARGIN + clearance`
/// from the centre, so the hull keeps the margin off the surface. The orbit
/// is held to the band the rocks' seeded orbits use: inside the unfaded part
/// of the well, the whole circle in the world's own cell and in no other
/// world's well. A seeded phase is kept when it clears every member of the
/// cluster by the margin and stays within the type's member reach; the
/// station stands level on its outward radial, turned by a seeded yaw. A
/// cluster with no world stands the station beside the first rock it fits
/// by, the margin off the rock's clearance, on the side facing the anchor
/// first and then on seeded sides, level on +Y and at rest. A world cluster
/// with no orbit that fits hosts no station: a station at rest in a well
/// would fall.
pub(crate) fn station_pose(
    cluster: &Cluster,
    edge: Meters,
    clearance: Meters,
    seed: u32,
) -> Option<StationPose> {
    let [x, y, z] = cluster.node;
    let mut stream = SeedStream::new(
        Fnv32::new()
            .write(&seed.to_le_bytes())
            .write(b"cluster_station")
            .write(&x.to_le_bytes())
            .write(&y.to_le_bytes())
            .write(&z.to_le_bytes())
            .finish(),
    );
    let yaw = stream.unit() * std::f32::consts::TAU;
    let members: Vec<(Meters3, Meters)> = cluster
        .bodies()
        .map(|member| (member.position, member.body.clearance()))
        .collect();
    let reach = member_reach(cluster.cluster_type);
    // The whole clearance sphere inside the cell its centre is in: the plan
    // skips a body across a face, and a station is never skipped.
    let inside = |position: Meters3, clearance: Meters| {
        let centre = SectorCoord::containing(position, edge).centre(edge);
        (position.get() - centre.get()).abs().max_element() + clearance.get() <= edge.get() * 0.5
    };
    let clear = |position: Meters3| {
        position.get().is_finite()
            && position.distance(cluster.anchor) <= reach
            && inside(position, clearance)
            && members.iter().all(|&(other, other_clearance)| {
                bodies_clear(
                    other,
                    other_clearance,
                    position,
                    clearance,
                    CLEARANCE_MARGIN,
                )
            })
    };

    if !cluster.parents.is_empty() {
        let settings = GravitySettings::default();
        let wells: Vec<(Vec3, GravityWell)> = cluster
            .parents
            .iter()
            .map(|parent| {
                let ClusterBody::Planetoid(config) = &parent.body else {
                    unreachable!("a cluster plans its parents as planetoids");
                };
                (
                    parent.position.to_engine(),
                    GravityWell::from_mass(
                        config.mass,
                        config.body_radius().to_engine(),
                        &settings,
                    ),
                )
            })
            .collect();
        let half_edge = edge.to_engine() * 0.5;
        let c = clearance.to_engine();
        for (parent, (centre, well)) in cluster.parents.iter().zip(&wells) {
            let ClusterBody::Planetoid(config) = &parent.body else {
                unreachable!("a cluster plans its parents as planetoids");
            };
            let radius =
                (config.body_radius() + CLEARANCE_MARGIN + clearance + ROUNDING_SLACK).to_engine();
            let cell_offset = (*centre - parent.owner.centre(edge).to_engine())
                .abs()
                .max_element();
            let lone = wells.iter().all(|(other, other_well)| {
                other == centre || centre.distance(*other) > radius + c + other_well.soi_radius
            });
            if !lone
                || radius <= well.body_radius + c * 2.0
                || radius + c >= well.soi_radius * (1.0 - settings.fade_fraction)
                || cell_offset + radius + c >= half_edge
            {
                continue;
            }
            for _ in 0..STATION_ORBIT_PHASES {
                let direction = unit_sphere_point(stream.next_u32());
                let position = Meters3::from_engine(*centre + direction * radius);
                if clear(position) {
                    return Some(StationPose {
                        position,
                        rotation: Quat::from_rotation_arc(Vec3::Y, direction)
                            * Quat::from_rotation_y(yaw),
                        orbit: Some((*centre, well.mu)),
                        open: direction,
                    });
                }
            }
        }
        return None;
    }

    // Beside a rock that stands whole in its own cell, in that cell: the
    // plan places a station only after a rock of its cluster in its cell.
    for rock in cluster
        .rocks
        .iter()
        .filter(|rock| inside(rock.position, rock.body.clearance()))
    {
        let distance = rock.body.clearance() + CLEARANCE_MARGIN + clearance + ROUNDING_SLACK;
        let toward = (cluster.anchor.get() - rock.position.get()).normalize_or_zero();
        let seeded: Vec<Vec3> = (0..STATION_STAND_SIDES)
            .map(|_| unit_sphere_point(stream.next_u32()))
            .collect();
        for side in std::iter::once(toward)
            .filter(|toward| *toward != Vec3::ZERO)
            .chain(seeded)
        {
            let position = Meters3(rock.position.get() + side * distance.get());
            if clear(position) && rock.owner == SectorCoord::containing(position, edge) {
                return Some(StationPose {
                    position,
                    rotation: Quat::from_rotation_y(yaw),
                    orbit: None,
                    open: side,
                });
            }
        }
    }
    None
}

/// The mass that gives a planetoid of this outer radius a sphere of influence
/// of [`PLANETOID_SOI_REACH`] radii: `mu = soi_cutoff_accel * soi^2`.
fn planetoid_mass(body_radius: Meters) -> f32 {
    let soi = PLANETOID_SOI_REACH * body_radius.to_engine();
    GravitySettings::default().soi_cutoff_accel * soi * soi
}

/// The widest clearance a member can have: a hull's, or the widest rock's.
fn member_clearance_max() -> Meters {
    rock_clearance_max().max(SECTOR_SHIP_CLEARANCE_MAX)
}

fn rock_clearance_max() -> Meters {
    Meters(ROCK_RADIUS.1.get() * ASTEROID_GEOMETRIC_FACTOR_MAX)
}

/// The widest planetoid clearance this policy can draw: the OUTER radius of
/// the widest type at the top of the band, which is what `validate_manifest`
/// measures it by.
fn widest_planetoid() -> Meters {
    PlanetType::ALL
        .iter()
        .map(|planet_type| PLANETOID_RADIUS.1 * (1.0 + planet_type.relief()))
        .fold(Meters::ZERO, Meters::max)
}

/// How far from its anchor the widest core of a type reaches: a world at the
/// corner of the widest layout the type draws, at the outer spacing, with the
/// widest clearance. Also the most its anchor is moved on each axis, less
/// [`ROUNDING_SLACK`]. Zero for a type with no worlds.
fn core_reach(cluster_type: ClusterType) -> Meters {
    let (_, most) = world_band(cluster_type);
    if most == 0 {
        return Meters::ZERO;
    }
    let corner = WORLD_CORNERS[..=most]
        .iter()
        .flat_map(|corners| corners.iter())
        .fold(0.0, |widest: f32, corner| widest.max(corner.length()));
    WORLD_SPACING.1 * corner + widest_planetoid()
}

/// The widest core of any type.
fn core_reach_max() -> Meters {
    ClusterType::ALL
        .into_iter()
        .map(core_reach)
        .fold(Meters::ZERO, Meters::max)
}

/// How far from its anchor a rock or hull centre of a type can stand: the
/// open spread when it may draw no worlds, the shell past its widest core
/// when it may draw one.
fn shell_reach(cluster_type: ClusterType) -> Meters {
    let (fewest, most) = world_band(cluster_type);
    let open = if fewest == 0 {
        OPEN_SPREAD.1
    } else {
        Meters::ZERO
    };
    let shell = if most > 0 {
        core_reach(cluster_type) + member_clearance_max() + CLEARANCE_MARGIN + WORLD_SPREAD.1
    } else {
        Meters::ZERO
    };
    open.max(shell)
}

/// How far from its anchor a member centre of a type can stand. An escort
/// stands on the side of its hull that faces the anchor, so it is at most the
/// hypotenuse of the shell and [`ESCORT_DISTANCE`] away.
fn member_reach(cluster_type: ClusterType) -> Meters {
    let shell = shell_reach(cluster_type);
    if hull_band(cluster_type).1 == 0 {
        shell
    } else {
        Meters(shell.get().hypot(ESCORT_DISTANCE.1.get())) + ROUNDING_SLACK
    }
}

/// How far from its anchor any clearance sphere of a type can reach. A
/// station stands within the member reach too, and its clearance reaches past
/// any member's.
fn extent(cluster_type: ClusterType) -> Meters {
    let widest = member_clearance_max().max(station_ceiling(1.0));
    (member_reach(cluster_type) + widest).max(core_reach(cluster_type)) + ROUNDING_SLACK
}

/// How far from its anchor any clearance sphere of any cluster can reach.
fn extent_max() -> Meters {
    ClusterType::ALL
        .into_iter()
        .map(extent)
        .fold(Meters::ZERO, Meters::max)
}

/// How far from its centre a background scatter's clearance can reach.
fn background_reach_max() -> Meters {
    BACKGROUND_SPREAD.1 + rock_clearance_max()
}

/// How far on one axis a cluster's node can be from a body centre the cluster
/// plans.
///
/// An anchor leaves its node by one jitter draw and, with worlds, one core
/// pull. A parent stands within the core and a member within
/// [`member_reach`] of the anchor. The distance along one axis is at most
/// the distance itself, so this bounds every axis.
pub(crate) fn cluster_reach() -> Meters {
    let reach = ClusterType::ALL
        .into_iter()
        .map(|cluster_type| core_reach(cluster_type) + ROUNDING_SLACK + member_reach(cluster_type))
        .fold(Meters::ZERO, Meters::max);
    Meters(CLUSTER_JITTER * CLUSTER_LATTICE.get() * 0.5) + reach
}

/// Every lattice node whose cluster could place a body centre in `coord`, in
/// node order.
///
/// A body centre in the cell is within half an edge of its centre on each
/// axis, and within [`cluster_reach`] of its node, so a node further than both
/// together on any axis cannot reach the cell. At a 32 km edge that is about
/// 36 km each way: one or two nodes an axis, 1 to 8 in all.
fn halo_nodes(coord: SectorCoord, edge: Meters) -> Vec<[i32; 3]> {
    let reach = edge.get() * 0.5 + cluster_reach().get() + ROUNDING_SLACK.get();
    let lattice = CLUSTER_LATTICE.get();
    let centre = coord.centre(edge).get();
    let span = |axis: f32| {
        ((axis - reach) / lattice).ceil() as i32..=((axis + reach) / lattice).floor() as i32
    };
    let mut nodes = Vec::new();
    for x in span(centre.x) {
        for y in span(centre.y) {
            for z in span(centre.z) {
                nodes.push([x, y, z]);
            }
        }
    }
    nodes
}

/// Plan one cell: replay every cluster in its halo, keep the bodies it owns,
/// lay out the hulls it owns from `parts`, lay out and pose the station a
/// civilization keeps at each cluster, lay out the traffic hulls of each living
/// station, draw a background scatter if it owns none, and resolve them all.
///
/// Every owned hull is laid out BEFORE the cell checks where it fits: the
/// check needs the hull's own clearance, and a hull whose layout fails fails
/// the cell even where it would have been skipped.
///
/// PURE: the same fields, parts, items and input give the same plan, on any
/// call, in any order.
///
/// # Errors
///
/// Whatever the environment refuses, [`SectorFault::InvalidGeometry`] for a
/// body with no finite position, [`SectorFault::Generation`] for a parent
/// that could not be placed, for a civilization whose station cannot be laid
/// out or has no cluster to stand in, and whatever [`plan_ship`] refuses for
/// an owned hull.
pub(crate) fn plan_sector(
    fields: &EnvironmentFields,
    parts: &ShipPartSnapshot,
    items: &GameItems,
    consumables: &GameConsumables,
    input: SectorGenerationInput,
) -> Result<SectorPlan, SectorFault> {
    plan_sector_with(
        fields,
        parts,
        items,
        consumables,
        input,
        StationWorkersType::Roster,
    )
}

/// Whether a cell plans its living stations' workers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StationWorkersType {
    /// Every station's [`station_roster`].
    Roster,
    /// None. Only the tests plan a cell without them, to prove the workers
    /// move no other body.
    #[cfg(test)]
    Without,
}

/// [`plan_sector`] with or without the living stations' `workers`.
fn plan_sector_with(
    fields: &EnvironmentFields,
    parts: &ShipPartSnapshot,
    items: &GameItems,
    consumables: &GameConsumables,
    input: SectorGenerationInput,
    workers: StationWorkersType,
) -> Result<SectorPlan, SectorFault> {
    let coord = input.coord;
    let edge = input.geometry.sector_edge;
    let civilizations = CivilizationField::new(input.seed);
    let mut claims = StationClaims::new(parts, items, consumables);
    let mut hosts = |clearance: Meters, node: [i32; 3]| {
        Ok(cluster_at(fields, input.seed, edge, node)?
            .is_some_and(|cluster| station_pose(&cluster, edge, clearance, input.seed).is_some()))
    };
    let mut clusters = Vec::new();
    let mut parents = Vec::new();
    let mut rocks = Vec::new();
    let mut hulls = Vec::new();
    let mut stations_owned = Vec::new();
    let mut roster = Vec::new();
    for node in halo_nodes(coord, edge) {
        let Some(cluster) = cluster_at(fields, input.seed, edge, node)? else {
            continue;
        };
        let stem = Cluster::slug(cluster.node);
        let candidate =
            |name: &str, index: usize, source: BodySource, member: &ClusterMember| Candidate {
                id: sector_id(coord, &format!("{stem}_{name}"), index),
                source,
                body: member.body.clone(),
                position: member.position,
                escorts: Vec::new(),
                skipped: None,
            };
        let before = parents.len() + rocks.len() + hulls.len() + stations_owned.len();
        parents.extend(
            cluster
                .parents
                .iter()
                .enumerate()
                .filter(|(_, member)| member.owner == coord)
                .map(|(index, member)| {
                    candidate("parent", index, BodySource::Parent(node, index), member)
                }),
        );
        rocks.extend(
            cluster
                .rocks
                .iter()
                .enumerate()
                .filter(|(_, member)| member.owner == coord)
                .map(|(index, member)| {
                    candidate("rock", index, BodySource::Rock(node, index), member)
                }),
        );
        let planetoids: Vec<Meters3> = cluster
            .parents
            .iter()
            .map(|parent| parent.position)
            .collect();
        for (index, hull) in cluster.hulls.iter().enumerate() {
            if hull.hull.owner != coord {
                continue;
            }
            let ClusterBody::Hull { yaw, lineage } = hull.hull.body else {
                unreachable!("a cluster plans its hulls as hulls");
            };
            let mut planned = candidate("hull", index, BodySource::Hull(node, index), &hull.hull);
            let planned_id = planned.id.to_string();
            let ship = plan_ship(
                parts,
                items,
                &civilizations,
                input.seed,
                HullSlot {
                    id: &planned_id,
                    node,
                    cluster: cluster.cluster_type,
                    slot: index,
                    anchor: cluster.anchor,
                    environment: cluster.environment,
                    planetoids: &planetoids,
                    position: hull.hull.position,
                    yaw,
                    lineage: HullLineageType::Cluster(lineage),
                    role: HullRoleType::Drawn,
                },
            )?;
            planned.body = ClusterBody::Ship(Box::new(ship));
            planned.escorts = hull
                .escorts
                .iter()
                .enumerate()
                .map(|(escort, member)| {
                    candidate(
                        &format!("hull_{index}_escort"),
                        escort,
                        BodySource::Escort(node, index, escort),
                        member,
                    )
                })
                .collect();
            hulls.push(planned);
        }
        if let Some(civilization) =
            claims.claim(&civilizations, cluster.anchor, node, &mut hosts)?
        {
            let station = claims.station(&civilization)?;
            let (clearance, ports) = (station.clearance, station.ports);
            let design = station.design.clone();
            let Some(pose) = station_pose(&cluster, edge, clearance, input.seed) else {
                unreachable!("a claimed node hosts a station: the claim checked its pose")
            };
            if SectorCoord::containing(pose.position, edge) == coord {
                let (dead, allegiance) = match civilization.status {
                    CivilizationStatusType::Living => (false, civilization.stance.side()),
                    CivilizationStatusType::Extinct => (true, Allegiance::Neutral),
                };
                let id = sector_id(coord, &format!("{stem}_station"), 0);
                let market = (!dead)
                    .then(|| trader_market(cluster.cluster_type, &civilization, &design.stock));
                let hulls = if dead {
                    Vec::new()
                } else {
                    station_hulls(parts, input.seed, &id.to_string(), &civilization, ports)
                        .map_err(|failure| SectorFault::Generation {
                            id: id.to_string(),
                            field: "hulls",
                            value: failure.to_string(),
                        })?
                };
                let workers_at = (!dead)
                    .then(|| station_worker_distance(parts, &design, clearance, &hulls))
                    .transpose()
                    .map_err(|failure| SectorFault::Generation {
                        id: id.to_string(),
                        field: "sale_spots",
                        value: failure.to_string(),
                    })?;
                stations_owned.push(Candidate {
                    id,
                    source: BodySource::Station(node),
                    body: ClusterBody::Station(Box::new(PlannedStation {
                        clearance,
                        rotation: pose.rotation,
                        orbit: pose.orbit,
                        civilization: civilization.id,
                        dead,
                        allegiance,
                        design,
                        hulls,
                        market,
                    })),
                    position: pose.position,
                    escorts: Vec::new(),
                    skipped: None,
                });
                let workforce = match workers {
                    StationWorkersType::Roster => station_roster(civilization.advancement),
                    #[cfg(test)]
                    StationWorkersType::Without => nova_gameplay::prelude::StationRoster {
                        miners: 0,
                        traders: 0,
                        patrols: 0,
                    },
                };
                if let Some(workers_at) = workers_at {
                    for (index, worker) in workforce.workers().enumerate() {
                        if !worker_buildable(parts, &civilization, worker) {
                            continue;
                        }
                        let mut stream = SeedStream::new(
                            Fnv32::new()
                                .write(&input.seed.to_le_bytes())
                                .write(b"station_worker")
                                .write(&node[0].to_le_bytes())
                                .write(&node[1].to_le_bytes())
                                .write(&node[2].to_le_bytes())
                                .write(&(index as u64).to_le_bytes())
                                .finish(),
                        );
                        let direction = unit_sphere_point(stream.next_u32());
                        let distance = across(workers_at, stream.unit());
                        let yaw = stream.unit() * std::f32::consts::TAU;
                        let position = Meters3(pose.position.get() + direction * distance.get());
                        let worker_id = sector_id(coord, &format!("{stem}_station_worker"), index);
                        let ship = plan_ship(
                            parts,
                            items,
                            &civilizations,
                            input.seed,
                            HullSlot {
                                id: &worker_id.to_string(),
                                node,
                                cluster: cluster.cluster_type,
                                slot: STATION_WORKER_SLOT0 + index,
                                anchor: cluster.anchor,
                                environment: cluster.environment,
                                planetoids: &planetoids,
                                position,
                                yaw,
                                lineage: HullLineageType::Station(civilization),
                                role: HullRoleType::Worker(worker),
                            },
                        )?;
                        let reach = extent(cluster.cluster_type).get() - ship.clearance.get();
                        let past_extent = position.distance(cluster.anchor).get() > reach;
                        roster.push(Candidate {
                            id: worker_id,
                            source: BodySource::StationWorker(node, index, worker),
                            body: ClusterBody::Ship(Box::new(ship)),
                            position,
                            escorts: Vec::new(),
                            skipped: past_extent.then_some(SkipType::Face),
                        });
                    }
                }
            }
        }
        if parents.len() + rocks.len() + hulls.len() + stations_owned.len() > before {
            clusters.push(cluster);
        }
    }

    let centre = coord.centre(edge);
    let environment = fields.sample(centre)?;
    let mut background = Vec::new();
    let mut stream = input.stream("background");
    if clusters.is_empty() && stream.unit() < background_chance(environment) {
        // The scatter's centre stays far enough inside the cell that its
        // widest reach does too; `validate` refused an edge where that box
        // would be inverted.
        let room = edge.get() * 0.5 - (background_reach_max() + ROUNDING_SLACK).get();
        let middle = centre
            + Meters3::new(
                stream.signed() * room,
                stream.signed() * room,
                stream.signed() * room,
            );
        let count = member_count(BACKGROUND_ROCKS, 1.0, stream.unit());
        let spread = across(BACKGROUND_SPREAD, stream.unit());
        for index in 0..count {
            let direction = unit_sphere_point(stream.next_u32());
            let position =
                Meters3(middle.get() + direction * (spread * stream.unit().sqrt()).get());
            background.push(Candidate {
                id: sector_id(coord, "background_rock", index),
                source: BodySource::Background,
                body: rock(environment, &mut stream),
                position,
                escorts: Vec::new(),
                skipped: None,
            });
        }
    }

    let candidates = parents
        .into_iter()
        .chain(rocks)
        .chain(hulls)
        .chain(stations_owned)
        .chain(roster)
        .chain(background);
    let mut plan = SectorPlan {
        seed: input.seed,
        coord,
        edge,
        environment,
        clusters,
        bodies: resolve(input, candidates)?,
    };
    plan.reposition_overlaps(input.seed)?;
    plan_patrols(input, &mut plan.bodies);
    assign_workers(&mut plan.bodies);
    Ok(plan)
}

/// A placed station of the cell, as its workers read it.
struct PlacedStation {
    node: [i32; 3],
    id: GeneratedBodyId,
    position: Meters3,
    rotation: Quat,
    clearance: Meters,
}

/// Every placed station of `bodies`.
fn placed_stations(bodies: &[PlannedBody]) -> Vec<PlacedStation> {
    bodies
        .iter()
        .filter(|body| body.skipped.is_none())
        .filter_map(|body| match (body.source, &body.body) {
            (BodySource::Station(node), ClusterBody::Station(station)) => Some(PlacedStation {
                node,
                id: body.id.clone(),
                position: body.position,
                rotation: station.rotation,
                clearance: station.clearance,
            }),
            _ => None,
        })
        .collect()
}

/// How far from its station a worker of the living station `station`, of
/// `clearance`, that holds `hulls` for sale stands, centre to centre: from
/// past the farthest point of the station and of each hull at its sale spot
/// ([`sale_spots`]) by the largest planned hull's clearance and
/// [`CLEARANCE_MARGIN`], out [`STATION_WORKER_SPREAD`] farther. A worker
/// never starts across its station or a hull for sale, however the station
/// is turned.
///
/// # Errors
///
/// The [`SaleSpotFailure`] of a station with no sale spots for `hulls`; the
/// station would refuse to park them too.
pub fn station_worker_distance(
    parts: &ShipPartSnapshot,
    station: &StationDesign,
    clearance: Meters,
    hulls: &[StationHullOffer],
) -> Result<(Meters, Meters), SaleSpotFailure> {
    let configs: HashMap<&str, &SectionConfig> = parts
        .parts()
        .iter()
        .map(|part| (part.id(), &part.config))
        .collect();
    let sections = |design: &ShipDesign| -> Vec<DesignSection> {
        design
            .sections
            .iter()
            .map(|section| DesignSection {
                id: section.id.clone(),
                position: section.position,
                rotation: section.rotation,
                config: (*configs
                    .get(section.source.prototype_id())
                    .expect("a generated layout section names a snapshot part"))
                .clone(),
            })
            .collect()
    };
    let envelopes: Vec<Vec<PlacedSectionCollider>> = hulls
        .iter()
        .map(|hull| {
            design_envelope(
                &sections(&hull.design),
                hull.design.presentation.skin,
                (Vec3::ZERO, Quat::IDENTITY),
            )
        })
        .collect();
    let spots = sale_spots(
        &sections(&station.hull),
        station.hull.presentation.skin,
        &station_visitor(station.advancement),
        &envelopes,
    )?;
    let farthest = spots
        .iter()
        .zip(&envelopes)
        .flat_map(|(spot, envelope)| {
            envelope
                .iter()
                .flat_map(|boxed| box_corners(*boxed))
                .map(move |corner| (*spot + corner).length())
        })
        .fold(0.0, f32::max);
    let nearest =
        Meters::from_engine(farthest).max(clearance) + SECTOR_SHIP_CLEARANCE_MAX + CLEARANCE_MARGIN;
    Ok((nearest, nearest + STATION_WORKER_SPREAD))
}

/// How far from its station a patrol worker's loop stands: today's patrol
/// radius past the station's own clearance, so the loop clears the hull
/// whatever its size.
pub(crate) fn station_patrol_radius(station_clearance: Meters) -> Meters {
    Meters(station_clearance.get() + PATROL_RADIUS.get())
}

/// Give every placed station worker its [`StationAssignment`], now that every
/// body of the cell stands. See the module docs for the rule.
///
/// # Panics
///
/// When a placed worker has no placed station of its cluster in the cell: a
/// station that would be skipped refuses the cell, so the station always
/// stands where its workers do.
fn assign_workers(bodies: &mut [PlannedBody]) {
    let placed = |body: &&PlannedBody| body.skipped.is_none();
    let stations = placed_stations(bodies);
    let rocks: Vec<([i32; 3], GeneratedBodyId, Meters3)> = bodies
        .iter()
        .filter(placed)
        .filter_map(|body| match body.source {
            BodySource::Rock(node, _) => Some((node, body.id.clone(), body.position)),
            _ => None,
        })
        .collect();
    for body in bodies.iter_mut().filter(|body| body.skipped.is_none()) {
        let BodySource::StationWorker(node, index, worker) = body.source else {
            continue;
        };
        let ClusterBody::Ship(ship) = &mut body.body else {
            unreachable!("a cell lays out every worker it plans");
        };
        let Some(station) = stations.iter().find(|station| station.node == node) else {
            panic!(
                "nova_world_base: worker '{}' stands in a cell with no placed station of its \
                 cluster",
                body.id
            );
        };
        let run = match worker {
            StationWorkerType::Miner => {
                let mut sites: Vec<&(_, GeneratedBodyId, Meters3)> =
                    rocks.iter().filter(|(own, ..)| *own == node).collect();
                sites.sort_by(|a, b| {
                    a.2.distance(station.position)
                        .get()
                        .total_cmp(&b.2.distance(station.position).get())
                        .then_with(|| a.1.cmp(&b.1))
                });
                // Miners come first in a roster, so a miner's roster index is
                // its ordinal among the station's miners.
                match sites.get(index % sites.len().max(1)) {
                    Some((_, site, _)) => WorkerRunType::Mine { site: site.clone() },
                    None => WorkerRunType::Idle,
                }
            }
            StationWorkerType::Trader => WorkerRunType::Trade,
            StationWorkerType::Patrol => WorkerRunType::Patrol,
        };
        ship.assignment = Some(StationAssignment {
            station: station.id.clone(),
            run,
        });
    }
}

/// Give every placed intact ship its patrol loop, now that every body of the
/// cell stands: a waypoint must fit the ship's whole clearance inside the
/// cell and clear of every other placed body by [`CLEARANCE_MARGIN`].
fn plan_patrols(input: SectorGenerationInput, bodies: &mut [PlannedBody]) {
    let standing: Vec<(usize, Meters3, Meters)> = bodies
        .iter()
        .enumerate()
        .filter(|(_, body)| body.skipped.is_none())
        .map(|(index, body)| (index, body.position, body.body.clearance()))
        .collect();
    let stations = placed_stations(bodies);
    for (index, body) in bodies.iter_mut().enumerate() {
        let (None, Some((node, slot)), ClusterBody::Ship(ship)) =
            (body.skipped, body.source.ship_slot(), &mut body.body)
        else {
            continue;
        };
        let clearance = ship.clearance;
        // A patrol worker's loop circles its station, in the station's level
        // plane, and no leg may cross the station; every other ship's
        // circles where it stands.
        let mut keep_out = None;
        let (centre, rotation, radius) = match body.source {
            BodySource::StationWorker(node, _, StationWorkerType::Patrol) => {
                let station = stations
                    .iter()
                    .find(|station| station.node == node)
                    .unwrap_or_else(|| {
                        panic!(
                            "nova_world_base: patrol '{}' stands in a cell with no placed \
                             station of its cluster",
                            body.id
                        )
                    });
                keep_out = Some((
                    station.position,
                    Meters(station.clearance.get() + clearance.get()),
                ));
                (
                    station.position,
                    station.rotation,
                    station_patrol_radius(station.clearance),
                )
            }
            _ => (body.position, ship.rotation, PATROL_RADIUS),
        };
        let SpaceshipController::AI(crew) = &mut ship.spawn.controller else {
            continue;
        };
        let others: Vec<(Meters3, Meters)> = standing
            .iter()
            .filter(|(other, ..)| *other != index)
            .map(|&(_, position, clearance)| (position, clearance))
            .collect();
        let (patrol, stops) = plan_patrol(
            patrol_key(input.seed, node, slot),
            centre,
            rotation,
            radius,
            |waypoint| fits(input, &others, waypoint, clearance).is_none(),
        );
        (crew.patrol, crew.patrol_stops) = match keep_out {
            Some((station, keep_out)) => {
                station_patrol_route(patrol, stops, body.position, station, keep_out)
            }
            None => (patrol, stops),
        };
    }
}

/// A station patrol's route from its planned loop: no leg passes nearer
/// the station's centre than `keep_out`, and it starts at the waypoint
/// nearest where the patrol stands. A GOTO leg does not route round a
/// station, so a leg across one flies into it: a loop of four that lost a
/// waypoint to a body in the way closed across the station's centre, and a
/// patrol flew into its station at 125 m/s (live, 1,750 km out).
///
/// A loop with a leg that passes too near keeps its longest run of
/// waypoints joined by clear legs and flies it out and back. A run of fewer
/// than two waypoints gives an empty route.
pub(crate) fn station_patrol_route(
    patrol: Vec<Meters3>,
    stops: Vec<f32>,
    from: Meters3,
    station: Meters3,
    keep_out: Meters,
) -> (Vec<Meters3>, Vec<f32>) {
    let count = patrol.len();
    let clear = |from: usize, to: usize| {
        let (a, b) = (patrol[from].get(), patrol[to].get());
        let leg = b - a;
        let along = (station.get() - a).dot(leg) / leg.length_squared().max(f32::EPSILON);
        let nearest = a + leg * along.clamp(0.0, 1.0);
        nearest.distance(station.get()) >= keep_out.get()
    };
    let order: Vec<usize> = match (0..count).find(|&at| !clear(at, (at + 1) % count)) {
        None => (0..count).collect(),
        Some(blocked) => {
            // Walk the loop from the waypoint after a blocked leg, so every
            // run of clear legs is contiguous, and keep the longest run.
            let mut best: Vec<usize> = Vec::new();
            let mut run: Vec<usize> = Vec::new();
            for step in 1..=count {
                let at = (blocked + step) % count;
                run.push(at);
                if !clear(at, (at + 1) % count) {
                    if run.len() > best.len() {
                        best = std::mem::take(&mut run);
                    }
                    run.clear();
                }
            }
            if best.len() < 2 {
                return (Vec::new(), Vec::new());
            }
            let back = best[1..best.len() - 1].iter().rev().copied();
            best.iter().copied().chain(back).collect()
        }
    };
    let start = (0..order.len())
        .min_by(|&a, &b| {
            let near = |at: usize| patrol[order[at]].distance(from).get();
            near(a).total_cmp(&near(b))
        })
        .unwrap_or(0);
    order
        .iter()
        .cycle()
        .skip(start)
        .take(order.len())
        .map(|&at| (patrol[at], stops[at]))
        .unzip()
}

/// One body a cell owns, before it is resolved.
struct Candidate {
    id: GeneratedBodyId,
    source: BodySource,
    body: ClusterBody,
    position: Meters3,
    /// A hull's escorts, in the order they are tried. Empty for every other
    /// body.
    escorts: Vec<Candidate>,
    /// A skip decided while planning. `resolve` keeps it and does not stand
    /// the body.
    skipped: Option<SkipType>,
}

/// Why a body with `clearance` at `position` does not fit the cell beside
/// the `standing` bodies, or `None` when it does: the whole clearance sphere
/// inside the cell, and [`CLEARANCE_MARGIN`] of daylight to each.
fn fits(
    input: SectorGenerationInput,
    standing: &[(Meters3, Meters)],
    position: Meters3,
    clearance: Meters,
) -> Option<SkipType> {
    let edge = input.geometry.sector_edge;
    let centre = input.coord.centre(edge).get();
    let inside = SectorCoord::containing(position, edge) == input.coord
        && (position.get() - centre).abs().max_element() + clearance.get() <= edge.get() * 0.5;
    if !inside {
        Some(SkipType::Face)
    } else if !standing.iter().all(|&(other, other_clearance)| {
        bodies_clear(
            other,
            other_clearance,
            position,
            clearance,
            CLEARANCE_MARGIN,
        )
    }) {
        Some(SkipType::Clearance)
    } else {
        None
    }
}

/// Place or skip every candidate, in the order given.
///
/// The checks mirror `validate_manifest` - the whole clearance sphere inside
/// the cell, no overlap - plus this policy's own [`CLEARANCE_MARGIN`], so a
/// placed body is one the check accepts and each refusal becomes a counted
/// skip instead of a refused manifest. A hull that fits is placed only when a
/// rock or planetoid of its own cluster was placed before it, or when one of
/// its escorts fits beside it and is placed first; every escort tried before
/// that one is skipped and counted. A station is placed only when it fits and
/// a rock or planetoid of its own cluster was placed before it; it has no
/// escorts, and a station that would be skipped refuses the cell instead.
///
/// # Errors
///
/// [`SectorFault::Generation`] for a parent that would be skipped, and
/// [`SectorFault::InvalidGeometry`] for a position that is not finite.
fn resolve(
    input: SectorGenerationInput,
    candidates: impl IntoIterator<Item = Candidate>,
) -> Result<Vec<PlannedBody>, SectorFault> {
    let mut standing: Vec<(Meters3, Meters)> = Vec::new();
    let mut planned: Vec<PlannedBody> = Vec::new();
    for Candidate {
        id,
        source,
        body,
        position,
        escorts,
        skipped: planned_skip,
    } in candidates
    {
        if !position.get().is_finite() {
            return Err(SectorFault::InvalidGeometry { id: id.to_string() });
        }
        let clearance = body.clearance();
        let mut skipped = planned_skip.or_else(|| fits(input, &standing, position, clearance));
        if let (BodySource::Parent(..), Some(reason)) = (source, skipped) {
            return Err(SectorFault::Generation {
                id: id.to_string(),
                field: "parent",
                value: format!("skipped for {}", reason.label()),
            });
        }
        let accompanied = |node: [i32; 3], planned: &[PlannedBody]| {
            planned.iter().any(|other| {
                other.skipped.is_none()
                    && other.source.node() == Some(node)
                    && other.body.can_accompany()
            })
        };
        if let (BodySource::Station(node), None) = (source, skipped) {
            if !accompanied(node, &planned) {
                skipped = Some(SkipType::Companion);
            }
        }
        // A station's pose was chosen inside its cell, clear of its cluster
        // and beside a rock that stands there, so a skip here is a planning
        // bug: a civilization would quietly lose a station it was promised.
        if let (BodySource::Station(..), Some(reason)) = (source, skipped) {
            return Err(SectorFault::Generation {
                id: id.to_string(),
                field: "station",
                value: format!("skipped for {}", reason.label()),
            });
        }
        if let (BodySource::Hull(node, _), None) = (source, skipped) {
            if !accompanied(node, &planned) {
                skipped = Some(SkipType::Companion);
                for escort in escorts {
                    if !escort.position.get().is_finite() {
                        return Err(SectorFault::InvalidGeometry {
                            id: escort.id.to_string(),
                        });
                    }
                    let escort_clearance = escort.body.clearance();
                    // `validate` keeps the escort band clear of its hull.
                    let escort_skipped = fits(input, &standing, escort.position, escort_clearance);
                    if escort_skipped.is_none() {
                        standing.push((escort.position, escort_clearance));
                    }
                    planned.push(PlannedBody {
                        id: escort.id,
                        source: escort.source,
                        body: escort.body,
                        position: escort.position,
                        skipped: escort_skipped,
                    });
                    if escort_skipped.is_none() {
                        skipped = None;
                        break;
                    }
                }
            }
        }
        if skipped.is_none() {
            standing.push((position, clearance));
        }
        planned.push(PlannedBody {
            id,
            source,
            body,
            position,
            skipped,
        });
    }
    Ok(planned)
}

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};

    use nova_gameplay::prelude::GravityWell;

    use super::*;
    use crate::NovaLayeredWorld;

    const SEED: u32 = 20_260_922;

    fn config() -> WorldConfig<NovaLayeredWorld> {
        WorldConfig {
            seed: SEED,
            sector_edge: Meters(32_000.0),
            active_radius: 2,
            generator: crate::tests::fixture_world(),
        }
    }

    /// The 125 plans around the origin, the window the examples open in.
    fn window_plans() -> BTreeMap<SectorCoord, SectorPlan> {
        let config = config();
        let fields = EnvironmentFields::new(SEED);
        desired_sectors(SectorCoord::ORIGIN, config.active_radius)
            .into_iter()
            .map(|coord| {
                let plan = plan_sector(
                    &fields,
                    config.generator.parts(),
                    config.generator.items(),
                    config.generator.consumables(),
                    config.input(coord),
                )
                .unwrap_or_else(|fault| panic!("{coord}: {fault}"));
                (coord, plan)
            })
            .collect()
    }

    /// Every cluster decided at the nodes of an 8-node cube around the
    /// origin: 512 nodes, every type many times over.
    fn scanned_clusters() -> Vec<Cluster> {
        let fields = EnvironmentFields::new(SEED);
        let edge = config().sector_edge;
        let mut clusters = Vec::new();
        for x in -4..4 {
            for y in -4..4 {
                for z in -4..4 {
                    let cluster = cluster_at(&fields, SEED, edge, [x, y, z])
                        .unwrap_or_else(|fault| panic!("[{x}, {y}, {z}]: {fault}"));
                    clusters.extend(cluster);
                }
            }
        }
        clusters
    }

    /// Only a cell's spatial checks may skip a hull. A hull the cell owns
    /// whose ship its catalog cannot build fails the whole cell, before the
    /// cell checks where it fits.
    #[test]
    fn a_hull_whose_layout_fails_fails_its_cell_rather_than_being_skipped() {
        use crate::ship_layout::fixture::{
            controller, cube, dock, drive, intake, pack, turret, DOCK_FACES,
        };

        // Its only drive is 500 m deep: no hull fits under any ceiling.
        let unbuildable = ShipPartSnapshot::build(
            &[pack(
                "base",
                &[],
                vec![
                    cube("cube", 100.0, 0.0),
                    controller("controller"),
                    drive("deep_drive", 1.0, bevy::math::UVec3::new(1, 1, 50), 0.0),
                    turret("turret", 1.0, 0.0),
                    intake("intake"),
                    dock("dock", &DOCK_FACES),
                ],
            )],
            &crate::ship_layout::fixture::palettes(),
        )
        .expect("the packs build");
        let owner = scanned_clusters()
            .into_iter()
            .flat_map(|cluster| cluster.hulls)
            .map(|hull| hull.hull.owner)
            .next()
            .expect("the scan plans a hull");

        let fault = plan_sector(
            &EnvironmentFields::new(SEED),
            &unbuildable,
            config().generator.items(),
            config().generator.consumables(),
            config().input(owner),
        )
        .expect_err("a hull no layout fits must fail its cell");
        assert!(
            matches!(&fault, SectorFault::Generation { id, field: "layout", .. } if id.contains("_hull_")),
            "got {fault}"
        );
    }

    /// Every cell that replays a node gets the same cluster, down to the last
    /// body, and the same cluster a direct call at the node gets.
    #[test]
    fn a_cluster_is_the_same_cluster_from_every_cell_that_replays_it() {
        let fields = EnvironmentFields::new(SEED);
        let mut seen: BTreeMap<[i32; 3], (String, usize)> = BTreeMap::new();
        for plan in window_plans().values() {
            for cluster in &plan.clusters {
                let text = format!("{cluster:?}");
                let (first, cells) = seen
                    .entry(cluster.node)
                    .or_insert_with(|| (text.clone(), 0));
                assert_eq!(
                    *first,
                    text,
                    "{} differs from {}",
                    Cluster::slug(cluster.node),
                    plan.coord
                );
                *cells += 1;
            }
        }
        assert!(
            seen.values().any(|(_, cells)| *cells >= 2),
            "some cluster must be replayed by more than one cell"
        );
        for (node, (text, _)) in &seen {
            let direct = cluster_at(&fields, SEED, config().sector_edge, *node)
                .unwrap_or_else(|fault| panic!("{node:?}: {fault}"))
                .unwrap_or_else(|| panic!("{node:?} grew no cluster at its node"));
            assert_eq!(*text, format!("{direct:?}"), "{node:?} at its node");
        }
    }

    /// Every body a cluster plans is owned by exactly one cell - the one its
    /// centre falls in - and placed or skipped there, and an escort is tried
    /// only by its hull's cell; a cell streams exactly what it placed; and the
    /// window holds a cluster with a planetoid that PLACES bodies on both
    /// sides of a face.
    #[test]
    fn every_cluster_body_has_one_owner_and_clusters_cross_faces() {
        let config = config();
        let plans = window_plans();
        let mut owners: BTreeMap<BodySource, Vec<SectorCoord>> = BTreeMap::new();
        let mut clusters = BTreeMap::new();
        let mut placing: BTreeMap<[i32; 3], BTreeSet<SectorCoord>> = BTreeMap::new();
        let mut placed_sources = BTreeSet::new();
        for plan in plans.values() {
            let description = generate_sector(&config, plan.coord)
                .unwrap_or_else(|fault| panic!("{}: {fault}", plan.coord));
            assert_eq!(
                description.object_count(),
                plan.summary().placed,
                "{}",
                plan.coord
            );
            for body in &plan.bodies {
                let Some(node) = body.source.node() else {
                    continue;
                };
                owners.entry(body.source).or_default().push(plan.coord);
                if body.skipped.is_none() {
                    placing.entry(node).or_default().insert(plan.coord);
                    placed_sources.insert(body.source);
                }
            }
            for cluster in &plan.clusters {
                clusters.insert(cluster.node, cluster.clone());
            }
        }
        // A cluster whose anchor stands one cell inside the window has every
        // body inside it: no body stands 9 km from its anchor, and a cell is
        // 32 km.
        let inner = desired_sectors(SectorCoord::ORIGIN, config.active_radius - 1);
        let mut checked = 0;
        for cluster in clusters
            .values()
            .filter(|cluster| inner.contains(&cluster.home))
        {
            let node = cluster.node;
            let sources = (cluster.parents.iter().enumerate())
                .map(|(index, body)| (BodySource::Parent(node, index), body))
                .chain(
                    (cluster.rocks.iter().enumerate())
                        .map(|(index, body)| (BodySource::Rock(node, index), body)),
                )
                .chain(
                    (cluster.hulls.iter().enumerate())
                        .map(|(index, hull)| (BodySource::Hull(node, index), &hull.hull)),
                );
            for (source, body) in sources {
                assert_eq!(
                    owners.get(&source),
                    Some(&vec![body.owner]),
                    "{source:?} of {} must be planned once, by its owner",
                    Cluster::slug(node)
                );
            }
            for (index, hull) in cluster.hulls.iter().enumerate() {
                for (escort, body) in hull.escorts.iter().enumerate() {
                    let source = BodySource::Escort(node, index, escort);
                    if let Some(cells) = owners.get(&source) {
                        assert_eq!(
                            cells,
                            &vec![hull.hull.owner],
                            "{source:?} of {} must be tried only by its hull's cell",
                            Cluster::slug(node)
                        );
                        if body.owner != hull.hull.owner {
                            assert!(
                                !placed_sources.contains(&source),
                                "{source:?} crossed a face"
                            );
                        }
                    }
                }
            }
            checked += 1;
        }
        assert!(checked > 0, "the inner window must hold a cluster's anchor");
        assert!(
            owners.values().all(|cells| cells.len() == 1),
            "no cluster body may be planned by two cells"
        );

        assert!(
            placing
                .iter()
                .any(|(node, cells)| cells.len() >= 2 && !clusters[node].parents.is_empty()),
            "the window must hold a cluster with a planetoid placing bodies in two cells"
        );
    }

    /// A rock over a body placed before it is skipped by clearance, a rock
    /// whose clearance crosses a face is skipped at the face, both counted -
    /// and a parent that would be skipped is a fault, never a skip.
    #[test]
    fn a_crowded_member_is_skipped_but_a_crowded_parent_is_refused() {
        let input = config().input(SectorCoord::ORIGIN);
        let node = [0, 0, 0];
        let planned = resolve(
            input,
            [
                rock_at("first", BodySource::Rock(node, 0), 12_000.0),
                rock_at("second", BodySource::Rock(node, 1), 12_000.0),
                rock_at("third", BodySource::Rock(node, 2), 15_800.0),
            ],
        )
        .expect("members are skipped, never refused");
        assert_eq!(
            planned.iter().map(|body| body.skipped).collect::<Vec<_>>(),
            [None, Some(SkipType::Clearance), Some(SkipType::Face)]
        );

        let fault = resolve(
            input,
            [
                rock_at("first", BodySource::Rock(node, 0), 12_000.0),
                Candidate {
                    source: BodySource::Parent(node, 0),
                    ..rock_at("parent", BodySource::Rock(node, 1), 12_000.0)
                },
            ],
        )
        .expect_err("a parent over a placed body must refuse");
        assert!(
            matches!(
                &fault,
                SectorFault::Generation { id, field: "parent", .. }
                    if *id == sector_id(SectorCoord::ORIGIN, "parent", 0).to_string()
            ),
            "got {fault:?}"
        );
    }

    /// A station patrol's loop of four that lost a waypoint to a body in
    /// the way closed across the station's centre, and the patrol flew into
    /// its station. The route flies the three left out and back, every leg
    /// clear of the station, from the waypoint nearest the patrol.
    #[test]
    fn a_station_patrol_that_lost_a_waypoint_flies_its_arc_out_and_back() {
        let station = Meters3(Vec3::new(800.0, 19_500.0, 5_760.0));
        let radius = 1_600.0;
        let at =
            |angle: f32| Meters3(station.get() + Vec3::new(angle.cos(), 0.0, angle.sin()) * radius);
        let quarter = std::f32::consts::FRAC_PI_2;
        let patrol = vec![at(0.0), at(quarter), at(2.0 * quarter)];
        let stops = vec![10.0, 20.0, 30.0];
        let keep_out = Meters(400.0);
        let from = at(2.0 * quarter + 0.1);
        let (route, held) = station_patrol_route(patrol.clone(), stops, from, station, keep_out);
        assert_eq!(route, vec![patrol[2], patrol[1], patrol[0], patrol[1]]);
        assert_eq!(held, vec![30.0, 20.0, 10.0, 20.0]);
        for (index, a) in route.iter().enumerate() {
            let b = route[(index + 1) % route.len()];
            let leg = b.get() - a.get();
            let along = (station.get() - a.get()).dot(leg) / leg.length_squared();
            let nearest = a.get() + leg * along.clamp(0.0, 1.0);
            assert!(
                nearest.distance(station.get()) >= keep_out.get(),
                "leg {index} passes {} m from the station",
                nearest.distance(station.get())
            );
        }
        let (whole, _) = station_patrol_route(
            vec![at(0.0), at(quarter), at(2.0 * quarter), at(3.0 * quarter)],
            vec![1.0; 4],
            at(0.0),
            station,
            keep_out,
        );
        assert_eq!(whole.len(), 4, "a whole loop of four is kept");
        let (opposite, _) = station_patrol_route(
            vec![at(0.0), at(2.0 * quarter)],
            vec![1.0; 2],
            at(0.0),
            station,
            keep_out,
        );
        assert!(opposite.is_empty(), "no leg between opposite waypoints");
    }

    /// The cell of a start station plans its roster 2 to 4 km from the
    /// station as intact ships of the station's own civilization, each laid
    /// out for its worker type's role and assigned to the station: a miner
    /// mines a placed rock of the station's cluster, a trader trades, and a
    /// patrol flies a loop round the station at its run's radius. Planning
    /// them moves no other body: the plan without workers holds the same
    /// other bodies at the same places.
    #[test]
    fn a_living_station_cell_plans_its_roster_and_moves_no_other_body() {
        let world = crate::tests::fixture_world();
        let edge = Meters(32_000.0);
        let mut checked = 0;
        let mut mining = 0;
        for seed in [SEED, 20_260_923, 1, 7, 11] {
            let Ok(start) = crate::start::starting_station(seed, &world) else {
                continue;
            };
            let coord = SectorCoord::containing(start.position, edge);
            let config = WorldConfig {
                seed,
                sector_edge: edge,
                active_radius: 2,
                generator: crate::tests::fixture_world(),
            };
            let fields = EnvironmentFields::new(seed);
            let plan = |workers: StationWorkersType| {
                plan_sector_with(
                    &fields,
                    config.generator.parts(),
                    config.generator.items(),
                    config.generator.consumables(),
                    config.input(coord),
                    workers,
                )
                .unwrap_or_else(|fault| panic!("{seed} {coord}: {fault}"))
            };
            let (with, without) = (
                plan(StationWorkersType::Roster),
                plan(StationWorkersType::Without),
            );
            let is_worker =
                |body: &&PlannedBody| matches!(body.source, BodySource::StationWorker(..));
            let workers: Vec<&PlannedBody> = with.bodies.iter().filter(is_worker).collect();
            assert_eq!(without.bodies.iter().filter(is_worker).count(), 0);
            let (station_node, keeper, advancement, radius, band) = with
                .bodies
                .iter()
                .find_map(|body| match (&body.body, body.source) {
                    (ClusterBody::Station(station), BodySource::Station(node))
                        if body.id == start.id =>
                    {
                        Some((
                            node,
                            station.civilization,
                            station.design.advancement,
                            station_patrol_radius(station.clearance),
                            station_worker_distance(
                                config.generator.parts(),
                                &station.design,
                                station.clearance,
                                &station.hulls,
                            )
                            .unwrap_or_else(|failure| panic!("{seed} {coord}: {failure}")),
                        ))
                    }
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{seed} {coord}: the start station is planned"));
            assert!(
                workers.len() <= station_roster(advancement).total() as usize,
                "{seed} {coord}: {} workers",
                workers.len()
            );
            let site_rocks: BTreeSet<&GeneratedBodyId> = with
                .bodies
                .iter()
                .filter(|body| body.skipped.is_none())
                .filter(
                    |body| matches!(body.source, BodySource::Rock(node, _) if node == station_node),
                )
                .map(|body| &body.id)
                .collect();
            for body in &workers {
                let (ClusterBody::Ship(ship), BodySource::StationWorker(_, _, worker)) =
                    (&body.body, body.source)
                else {
                    panic!("{seed} {}: a worker plans a ship", body.id);
                };
                assert_eq!(ship.civilization, keeper, "{seed} {}", body.id);
                assert_eq!(ship.role, worker.role(), "{seed} {}", body.id);
                assert_eq!(
                    ship.condition,
                    SectorShipConditionType::Intact,
                    "{seed} {}",
                    body.id
                );
                if body.skipped.is_some() {
                    continue;
                }
                let assignment = ship
                    .assignment
                    .as_ref()
                    .unwrap_or_else(|| panic!("{seed} {}: a placed worker is assigned", body.id));
                assert_eq!(assignment.station, start.id, "{seed} {}", body.id);
                match (worker, &assignment.run) {
                    (StationWorkerType::Miner, WorkerRunType::Mine { site }) => {
                        assert!(site_rocks.contains(site), "{seed} {}: {site}", body.id);
                        mining += 1;
                    }
                    (StationWorkerType::Miner, WorkerRunType::Idle) => {
                        assert!(site_rocks.is_empty(), "{seed} {}", body.id);
                    }
                    (StationWorkerType::Trader, WorkerRunType::Trade) => {}
                    (StationWorkerType::Patrol, WorkerRunType::Patrol) => {
                        let SpaceshipController::AI(crew) = &ship.spawn.controller else {
                            panic!("{seed} {}: a patrol is flown by an AI", body.id);
                        };
                        for waypoint in &crew.patrol {
                            let off = waypoint.distance(start.position).get();
                            assert!(
                                (off - radius.get()).abs() < 1.0,
                                "{seed} {}: a waypoint {off} m from the station, not {}",
                                body.id,
                                radius.get()
                            );
                        }
                    }
                    (worker, run) => panic!("{seed} {}: a {worker:?} flies {run:?}", body.id),
                }
                let distance = body.position.distance(start.position).get();
                assert!(
                    (band.0.get()..=band.1.get()).contains(&distance),
                    "{seed} {}: {distance} m from the station",
                    body.id
                );
                assert_eq!(SectorCoord::containing(body.position, edge), coord);
                checked += 1;
            }
            let others = |plan: &SectorPlan| {
                plan.bodies
                    .iter()
                    .filter(|body| !is_worker(body))
                    .map(|body| (body.id.clone(), body.position, body.skipped))
                    .collect::<Vec<_>>()
            };
            assert_eq!(others(&with), others(&without), "{seed} {coord}");
        }
        assert!(checked > 0, "no seed placed a worker");
        assert!(mining > 0, "no seed placed a miner with a site");
    }

    /// A 40 m rock candidate on the z axis of the origin cell.
    fn rock_at(id: &str, source: BodySource, z: f32) -> Candidate {
        Candidate {
            id: sector_id(SectorCoord::ORIGIN, id, 0),
            source,
            body: ClusterBody::Rock {
                radius: Meters(40.0),
                kind: KIND_ROCK,
            },
            position: Meters3::new(0.0, 0.0, z),
            escorts: Vec::new(),
            skipped: None,
        }
    }

    /// A hull candidate on the z axis of the origin cell, with escorts at the
    /// given z.
    fn hull_at(node: [i32; 3], z: f32, escorts: &[f32]) -> Candidate {
        Candidate {
            id: sector_id(SectorCoord::ORIGIN, "hull", 0),
            source: BodySource::Hull(node, 0),
            body: ClusterBody::Hull {
                yaw: 0.0,
                lineage: 0.0,
            },
            position: Meters3::new(0.0, 0.0, z),
            escorts: escorts
                .iter()
                .enumerate()
                .map(|(index, z)| {
                    rock_at(
                        &format!("escort_{index}"),
                        BodySource::Escort(node, 0, index),
                        *z,
                    )
                })
                .collect(),
            skipped: None,
        }
    }

    /// A hull is placed beside a rock its own cluster placed in the cell
    /// without an escort; alone, it places the first escort that fits, before
    /// itself, and counts each escort it tried first. When no escort fits
    /// (past the face or over a rock of another cluster), it is skipped as
    /// companion and places nothing.
    #[test]
    fn a_hull_alone_in_its_cell_places_its_first_fitting_escort_or_is_skipped() {
        let input = config().input(SectorCoord::ORIGIN);
        let (own, other) = ([0, 0, 0], [1, 0, 0]);
        let outcome = |candidates: Vec<Candidate>| {
            resolve(input, candidates)
                .expect("a hull is skipped, never refused")
                .into_iter()
                .map(|body| (body.id, body.skipped))
                .collect::<Vec<_>>()
        };

        assert_eq!(
            outcome(vec![
                rock_at("rock", BodySource::Rock(own, 0), 0.0),
                hull_at(own, 12_000.0, &[13_500.0]),
            ]),
            [
                (sector_id(SectorCoord::ORIGIN, "rock", 0), None),
                (sector_id(SectorCoord::ORIGIN, "hull", 0), None)
            ],
            "a hull beside its own cluster's rock needs no escort"
        );
        assert_eq!(
            outcome(vec![hull_at(
                own,
                12_000.0,
                &[15_900.0, 13_500.0, 10_500.0]
            )]),
            [
                (
                    sector_id(SectorCoord::ORIGIN, "escort_0", 0),
                    Some(SkipType::Face)
                ),
                (sector_id(SectorCoord::ORIGIN, "escort_1", 0), None),
                (sector_id(SectorCoord::ORIGIN, "hull", 0), None)
            ],
            "a lone hull places its first escort that fits, counts the one it \
             tried before it, and tries no more"
        );
        assert_eq!(
            outcome(vec![
                rock_at("rock", BodySource::Rock(other, 0), 10_500.0),
                hull_at(own, 12_000.0, &[15_900.0, 10_500.0]),
            ]),
            [
                (sector_id(SectorCoord::ORIGIN, "rock", 0), None),
                (
                    sector_id(SectorCoord::ORIGIN, "escort_0", 0),
                    Some(SkipType::Face)
                ),
                (
                    sector_id(SectorCoord::ORIGIN, "escort_1", 0),
                    Some(SkipType::Clearance)
                ),
                (
                    sector_id(SectorCoord::ORIGIN, "hull", 0),
                    Some(SkipType::Companion)
                )
            ],
            "another cluster's rock is no companion, and no escort fits"
        );
    }

    /// Across several seeds, every hull placed in any cell a scanned cluster
    /// owns stands where its own cluster placed a rock or planetoid; and the
    /// scan holds such a hull placed across a face from its cluster's home
    /// cell, a hull whose companion is its own placed escort, and a hull
    /// skipped for want of a companion.
    #[test]
    fn every_placed_hull_has_a_companion_of_its_own_cluster_in_its_cell() {
        let (mut away, mut escorted, mut alone) = (0, 0, 0);
        for seed in [SEED, 0, 1, 7, 42] {
            let config = WorldConfig { seed, ..config() };
            let fields = EnvironmentFields::new(seed);
            let mut homes = BTreeMap::new();
            let mut coords = BTreeSet::new();
            for x in -3..3 {
                for y in -3..3 {
                    for z in -3..3 {
                        let Some(cluster) =
                            cluster_at(&fields, seed, config.sector_edge, [x, y, z])
                                .unwrap_or_else(|fault| panic!("{seed} [{x}, {y}, {z}]: {fault}"))
                        else {
                            continue;
                        };
                        homes.insert(cluster.node, cluster.home);
                        coords.extend(cluster.hulls.iter().map(|hull| hull.hull.owner));
                    }
                }
            }
            for coord in coords {
                let plan = plan_sector(
                    &fields,
                    config.generator.parts(),
                    config.generator.items(),
                    config.generator.consumables(),
                    config.input(coord),
                )
                .unwrap_or_else(|fault| panic!("{seed} {coord}: {fault}"));
                alone += (plan.bodies.iter())
                    .filter(|body| body.skipped == Some(SkipType::Companion))
                    .count();
                let placed = || plan.bodies.iter().filter(|body| body.skipped.is_none());
                for body in placed() {
                    let BodySource::Hull(node, _) = body.source else {
                        continue;
                    };
                    let companions: Vec<BodySource> = placed()
                        .filter(|other| {
                            other.source.node() == Some(node) && other.body.can_accompany()
                        })
                        .map(|other| other.source)
                        .collect();
                    assert!(
                        !companions.is_empty(),
                        "{seed} {coord}: {} stands with no companion",
                        body.id
                    );
                    if homes.get(&node).is_some_and(|home| *home != coord) {
                        away += 1;
                    }
                    if companions
                        .iter()
                        .all(|source| matches!(source, BodySource::Escort(..)))
                    {
                        escorted += 1;
                    }
                }
            }
        }
        assert!(
            away > 0 && escorted > 0 && alone > 0,
            "{away} hulls placed across a face from home, {escorted} beside only an escort, \
             {alone} skipped with no companion"
        );
    }

    /// Each type places only the bodies it names, in the counts its bands
    /// allow, and every hull plans its escorts; every world is whole inside
    /// its anchor's cell and clear of its cluster's other worlds; no
    /// clearance sphere reaches past the 9 km extent limit; and the scan
    /// grows every type and every planet-heavy world count.
    #[test]
    fn each_type_places_only_its_own_bodies_inside_the_extent_limit() {
        let edge = config().sector_edge;
        assert!(extent_max() <= CLUSTER_EXTENT_MAX);
        let mut grown = BTreeSet::new();
        let mut heavy = BTreeSet::new();
        for cluster in scanned_clusters() {
            grown.insert(cluster.cluster_type);
            let slug = Cluster::slug(cluster.node);
            let (rocks, hulls, worlds) = (
                cluster.rocks.len(),
                cluster.hulls.len(),
                cluster.parents.len(),
            );
            let within = |value: usize, (min, max): (usize, usize)| (min..=max).contains(&value);
            let composed = match cluster.cluster_type {
                ClusterType::AsteroidRich => {
                    worlds <= 2 && hulls <= 1 && within(rocks, ASTEROID_RICH_ROCKS)
                }
                ClusterType::RockOnly => {
                    worlds == 0 && hulls == 0 && within(rocks, ROCK_ONLY_ROCKS)
                }
                ClusterType::PlanetHeavy => {
                    within(worlds, PLANET_HEAVY_WORLDS)
                        && hulls == 0
                        && within(rocks, PLANET_HEAVY_ROCKS)
                }
                ClusterType::DerelictField => {
                    worlds == 0
                        && within(hulls, DERELICT_FIELD_HULLS)
                        && within(rocks, DERELICT_FIELD_ROCKS)
                }
            };
            if cluster.cluster_type == ClusterType::PlanetHeavy {
                heavy.insert(worlds);
            }
            assert!(
                cluster
                    .hulls
                    .iter()
                    .all(|hull| hull.escorts.len() == HULL_ESCORTS),
                "{slug}: every hull plans {HULL_ESCORTS} escorts"
            );
            assert!(
                composed,
                "{slug} is {} with {worlds} worlds, {hulls} hulls and {rocks} rocks",
                cluster.cluster_type.label()
            );
            let centre = cluster.home.centre(edge).get();
            for parent in &cluster.parents {
                assert!(
                    (parent.position.get() - centre).abs().max_element()
                        + parent.body.clearance().get()
                        <= edge.get() * 0.5,
                    "{slug}: a world crosses a face of {}",
                    cluster.home
                );
            }
            for (index, one) in cluster.parents.iter().enumerate() {
                for other in &cluster.parents[index + 1..] {
                    assert!(
                        bodies_clear(
                            one.position,
                            one.body.clearance(),
                            other.position,
                            other.body.clearance(),
                            CLEARANCE_MARGIN,
                        ),
                        "{slug}: two worlds stand within the clearance margin"
                    );
                }
            }
            assert!(
                cluster.extent() <= CLUSTER_EXTENT_MAX,
                "{slug} reaches {} m from its anchor",
                cluster.extent().get()
            );
        }
        assert_eq!(grown, ClusterType::ALL.into_iter().collect::<BTreeSet<_>>());
        assert_eq!(
            heavy,
            (PLANET_HEAVY_WORLDS.0..=PLANET_HEAVY_WORLDS.1).collect::<BTreeSet<_>>(),
            "the scan must grow planet-heavy clusters of every world count"
        );
    }

    /// Every body a cluster plans - every escort too, tried or not - stands
    /// inside its type's derived extent and within the derived reach of its
    /// node on each axis, and every body a cluster places inside a cell comes
    /// from a node in the cell's halo, for several seeds at every edge the
    /// generator arms: a node the halo missed would be a body no cell plans.
    #[test]
    fn every_planned_body_stays_inside_its_derived_bounds_and_its_halo() {
        let reach = cluster_reach().get();
        let mut escorts = 0;
        for seed in [SEED, 1, 7, 42, 1_234] {
            let fields = EnvironmentFields::new(seed);
            for edge in [Meters(32_000.0), Meters(64_000.0), Meters(128_000.0)] {
                let mut owned: BTreeMap<SectorCoord, BTreeSet<[i32; 3]>> = BTreeMap::new();
                for x in -4..4 {
                    for y in -4..4 {
                        for z in -4..4 {
                            let Some(cluster) = cluster_at(&fields, seed, edge, [x, y, z])
                                .unwrap_or_else(|fault| panic!("{seed} [{x}, {y}, {z}]: {fault}"))
                            else {
                                continue;
                            };
                            let slug = Cluster::slug(cluster.node);
                            let bound = extent(cluster.cluster_type);
                            assert!(
                                cluster.extent() <= bound,
                                "{seed} {slug} reaches {} m, past its type's {} m",
                                cluster.extent().get(),
                                bound.get()
                            );
                            let node = Vec3::from_array(cluster.node.map(|index| index as f32))
                                * CLUSTER_LATTICE.get();
                            for body in cluster.bodies() {
                                let axis = (body.position.get() - node).abs().max_element();
                                assert!(
                                    axis <= reach,
                                    "{seed} {slug} stands {axis} m off its node"
                                );
                                owned.entry(body.owner).or_default().insert(cluster.node);
                            }
                            escorts += cluster
                                .hulls
                                .iter()
                                .map(|hull| hull.escorts.len())
                                .sum::<usize>();
                        }
                    }
                }
                for coord in desired_sectors(SectorCoord::ORIGIN, 1) {
                    let halo: BTreeSet<[i32; 3]> = halo_nodes(coord, edge).into_iter().collect();
                    let missed: Vec<_> = owned
                        .get(&coord)
                        .into_iter()
                        .flatten()
                        .filter(|node| !halo.contains(*node))
                        .collect();
                    assert!(
                        missed.is_empty(),
                        "{seed} {coord} at {edge:?} misses {missed:?}"
                    );
                }
            }
        }
        assert!(escorts > 0, "the scan must plan escorts");
    }

    /// No body of one cluster comes within the derived floor of a body of
    /// another, placed or skipped: two clusters never merge, and neither a
    /// parent refusal nor a clearance skip is ever between clusters.
    #[test]
    fn two_clusters_never_come_closer_than_the_gap_floor() {
        // The anchors' separation on the axis their nodes differ on, less two
        // core pulls and two of the widest extents.
        let floor = CLUSTER_LATTICE * (1.0 - CLUSTER_JITTER)
            - (core_reach_max() + ROUNDING_SLACK) * 2.0
            - extent_max() * 2.0;
        assert!(floor > CLEARANCE_MARGIN, "the floor is {} m", floor.get());
        let clusters = scanned_clusters();
        let mut pairs = 0;
        for (index, a) in clusters.iter().enumerate() {
            for b in &clusters[index + 1..] {
                if (0..3).any(|axis| (a.node[axis] - b.node[axis]).abs() > 1) {
                    continue;
                }
                pairs += 1;
                for one in a.bodies() {
                    for other in b.bodies() {
                        let gap = one.position.distance(other.position)
                            - one.body.clearance()
                            - other.body.clearance();
                        assert!(
                            gap >= floor,
                            "{} and {} come {} m apart",
                            Cluster::slug(a.node),
                            Cluster::slug(b.node),
                            gap.get()
                        );
                    }
                }
            }
        }
        assert!(pairs > 0, "the scan must hold neighbouring clusters");
    }

    /// A cell that owns any cluster body draws no background scatter; a cell
    /// that owns none draws either nothing or a scatter of one to five rocks,
    /// each placed or counted as skipped; and the scan holds both.
    #[test]
    fn only_a_cell_with_no_cluster_body_draws_a_background_scatter() {
        let config = config();
        let fields = EnvironmentFields::new(SEED);
        let (mut scatters, mut empty) = (0, 0);
        for x in -6..6 {
            for z in -6..6 {
                let plan = plan_sector(
                    &fields,
                    config.generator.parts(),
                    config.generator.items(),
                    config.generator.consumables(),
                    config.input(SectorCoord::new(x, 0, z)),
                )
                .unwrap_or_else(|fault| panic!("[{x}, 0, {z}]: {fault}"));
                let background: Vec<&PlannedBody> = plan
                    .bodies
                    .iter()
                    .filter(|body| body.source == BodySource::Background)
                    .collect();
                if background.len() < plan.bodies.len() {
                    assert!(background.is_empty(), "{} owns a cluster body", plan.coord);
                    continue;
                }
                if background.is_empty() {
                    empty += 1;
                    continue;
                }
                scatters += 1;
                assert!(
                    (BACKGROUND_ROCKS.0..=BACKGROUND_ROCKS.1).contains(&background.len()),
                    "{} plans {} background rocks",
                    plan.coord,
                    background.len()
                );
                let summary = plan.summary();
                assert_eq!(
                    summary.background_rocks + summary.skipped_face + summary.skipped_clearance,
                    background.len(),
                    "{}",
                    plan.coord
                );
            }
        }
        assert!(
            scatters > 0 && empty > 0,
            "{scatters} scatters, {empty} empty"
        );
    }

    /// A generated planet is named, not labelled by its id, and the seed names
    /// it the same when its cell is generated again. A save keeps no planet:
    /// a Load re-arms the saved seed and the cell regenerates, so this is the
    /// name it has after a save and a Load. The worlds of one cluster read
    /// one name with their own numerals.
    #[test]
    fn a_generated_planet_is_named_and_keeps_its_name_after_a_save_and_load() {
        let mut named = Vec::new();
        for (coord, plan) in window_plans() {
            let manifest = plan
                .manifest()
                .unwrap_or_else(|fault| panic!("{coord}: {fault}"));
            if manifest.planets.is_empty() {
                continue;
            }
            let reloaded = generate_sector(&config(), coord)
                .unwrap_or_else(|fault| panic!("{coord}: {fault}"));
            let first: Vec<(String, String)> = manifest
                .planets
                .iter()
                .map(|planet| (planet.id.to_string(), planet.name.clone()))
                .collect();
            let again: Vec<(String, String)> = reloaded
                .planets()
                .iter()
                .map(|planet| (planet.id.to_string(), planet.name.clone()))
                .collect();
            assert_eq!(first, again, "{coord} renamed its planets");
            named.extend(first);
        }
        assert!(!named.is_empty(), "the window must hold planets");
        for (id, name) in &named {
            assert!(
                !name.contains(id.as_str()),
                "{id} is named by its id: {name}"
            );
            let (stem, numeral) = name
                .rsplit_once(' ')
                .unwrap_or_else(|| panic!("{id} has no numeral: {name}"));
            assert!(WORLD_NUMERALS.contains(&numeral), "{id}: {name}");
            assert!(
                stem.chars().next().is_some_and(char::is_uppercase),
                "{id}: {name}"
            );
        }
    }

    /// Every planetoid carries the mass that reaches [`PLANETOID_SOI_REACH`]
    /// body radii, and the default surface gravity cap leaves that mass whole.
    #[test]
    fn every_planetoid_well_reaches_its_soi_multiple_under_the_surface_cap() {
        let settings = GravitySettings::default();
        let mut planetoids = 0;
        for cluster in scanned_clusters() {
            for parent in &cluster.parents {
                let ClusterBody::Planetoid(config) = &parent.body else {
                    panic!(
                        "{}: a parent must be a planetoid",
                        Cluster::slug(cluster.node)
                    );
                };
                let mass = config.mass;
                let body_radius = config.body_radius().to_engine();
                let well = GravityWell::from_mass(mass, body_radius, &settings);
                assert_eq!(well.mu, mass, "the surface gravity cap clamped {mass}");
                let reach = well.soi_radius / body_radius;
                assert!(
                    (reach - PLANETOID_SOI_REACH).abs() < 1e-3,
                    "a {body_radius} u planetoid reaches {reach} body radii"
                );
                planetoids += 1;
            }
        }
        assert!(planetoids > 0, "the scan must hold planetoids");
    }

    /// An ambiguous escort cannot leave its companion behind: both placed
    /// bodies must fit after the same translation, not just the escort.
    #[test]
    fn an_overlapping_escort_and_its_hull_move_together_into_one_safe_sector() {
        let seed = 20_625_196;
        let coord = SectorCoord::new(2, 0, 1);
        let mut world = config();
        world.seed = seed;
        let fields = EnvironmentFields::new(seed);
        let original = cluster_at(&fields, seed, world.sector_edge, [1, 0, 1])
            .unwrap()
            .unwrap()
            .rocks[1]
            .position;
        let mut plan = plan_sector(
            &fields,
            world.generator.parts(),
            world.generator.items(),
            world.generator.consumables(),
            world.input(coord),
        )
        .unwrap();
        let escort_index = plan
            .bodies
            .iter()
            .position(|body| body.id == sector_id(coord, "cluster_1_0_1_rock", 1))
            .unwrap();
        let misplaced = plan.bodies[escort_index].position;
        let hull_position =
            Meters3::from_engine(original.to_engine() + Vec3::X * Meters(1_900.0).to_engine());
        assert!(misplaced.distance(hull_position).get() > ESCORT_DISTANCE.1.get());
        plan.bodies[escort_index].source = BodySource::Escort([1, 0, 1], 0, 0);
        plan.bodies[escort_index].position = original;
        plan.bodies.push(PlannedBody {
            id: sector_id(plan.coord, "artificial_paired_hull", 0),
            source: BodySource::Hull([1, 0, 1], 0),
            body: ClusterBody::Hull {
                yaw: 0.0,
                lineage: 0.0,
            },
            position: hull_position,
            skipped: None,
        });
        let mut repeated = plan.clone();
        plan.reposition_overlaps(seed).unwrap();
        repeated.reposition_overlaps(seed).unwrap();
        let escort = &plan.bodies[escort_index];
        let hull = plan.bodies.last().unwrap();
        assert_ne!(escort.position, original);
        assert_ne!(hull.position, hull_position);
        assert_eq!(escort.position, repeated.bodies[escort_index].position);
        assert_eq!(hull.position, repeated.bodies.last().unwrap().position);
        let separation = escort.position.distance(hull.position).get();
        assert!((ESCORT_DISTANCE.0.get()..=ESCORT_DISTANCE.1.get()).contains(&separation));
        assert!((separation - 1_900.0).abs() < 0.1);
        let settings = GravitySettings::default();
        for body in [escort, hull] {
            let reachable = plan
                .clusters
                .iter()
                .flat_map(|cluster| &cluster.parents)
                .filter(|parent| {
                    let ClusterBody::Planetoid(config) = &parent.body else {
                        return false;
                    };
                    body.position
                        .to_engine()
                        .distance(parent.position.to_engine())
                        < GravityWell::from_mass(
                            config.mass,
                            config.body_radius().to_engine(),
                            &settings,
                        )
                        .soi_radius
                })
                .count();
            assert!(
                reachable <= 1,
                "{} still starts inside overlapping wells",
                body.id
            );
        }
    }

    #[test]
    fn a_reproduced_overlapping_rock_keeps_its_identity_and_moves_deterministically() {
        let seed = 20_625_196;
        let coord = SectorCoord::new(2, 0, 1);
        let mut world = config();
        world.seed = seed;
        let fields = EnvironmentFields::new(seed);
        let original = cluster_at(&fields, seed, world.sector_edge, [1, 0, 1])
            .unwrap()
            .unwrap()
            .rocks[1]
            .position;
        let first = plan_sector(
            &fields,
            world.generator.parts(),
            world.generator.items(),
            world.generator.consumables(),
            world.input(coord),
        )
        .unwrap();
        let second = plan_sector(
            &fields,
            world.generator.parts(),
            world.generator.items(),
            world.generator.consumables(),
            world.input(coord),
        )
        .unwrap();
        let id = sector_id(coord, "cluster_1_0_1_rock", 1);
        let placed = first.bodies.iter().find(|body| body.id == id).unwrap();
        assert!(placed.skipped.is_none());
        assert_ne!(placed.position, original, "overlapping candidate must move");
        assert_eq!(
            placed.position,
            second
                .bodies
                .iter()
                .find(|body| body.id == id)
                .unwrap()
                .position
        );
        assert_eq!(first.summary(), second.summary());
        let manifest = first.manifest().unwrap();
        assert_eq!(
            manifest
                .asteroids
                .iter()
                .filter(|rock| rock.id == id)
                .count(),
            1
        );
        let settings = GravitySettings::default();
        let reachable = first
            .clusters
            .iter()
            .flat_map(|cluster| &cluster.parents)
            .filter(|parent| {
                let ClusterBody::Planetoid(config) = &parent.body else {
                    return false;
                };
                placed
                    .position
                    .to_engine()
                    .distance(parent.position.to_engine())
                    < GravityWell::from_mass(
                        config.mass,
                        config.body_radius().to_engine(),
                        &settings,
                    )
                    .soi_radius
            })
            .count();
        assert!(
            reachable <= 1,
            "relocated rock must not start inside overlapping wells"
        );
        if reachable == 0 {
            assert_eq!(
                manifest
                    .asteroids
                    .iter()
                    .find(|rock| rock.id == id)
                    .unwrap()
                    .config
                    .initial_velocity,
                MetersPerSecond3::ZERO
            );
        }
    }

    /// Reject an ambiguous starting well instead of silently choosing one
    /// orbit or freezing a rock at zero velocity within both fields.
    #[test]
    fn overlapping_wells_refuse_a_generated_velocity() {
        let settings = GravitySettings::default();
        let well = GravityWell {
            mu: 1_200.0,
            body_radius: 5.0,
            soi_radius: 160.0,
        };
        let wells = [
            (Vec3::ZERO, SectorCoord::ORIGIN, well.clone()),
            (Vec3::new(60.0, 0.0, 0.0), SectorCoord::ORIGIN, well),
        ];
        let fault = generated_initial_velocity(
            "overlap",
            Meters3::new(300.0, 0.0, 0.0),
            Meters(5.0),
            SectorCoord::ORIGIN,
            Meters(32_000.0),
            &wells,
            &settings,
        )
        .expect_err("two reachable wells cannot seed one orbit");
        assert!(
            matches!(
                fault,
                SectorFault::Generation {
                    field: "initial_velocity",
                    ..
                }
            ),
            "{fault}"
        );
    }

    /// Real generated positions, not a synthetic circular-orbit fixture:
    /// seed a tangent only in a unique, unfaded, collision-clear band in
    /// the well's owning cell; nearby unsafe starts escape, free space coasts.
    #[test]
    fn generated_velocity_selects_checked_tangent_escape_or_free_space() {
        let settings = GravitySettings::default();
        let mut counts = [0usize; 3];
        for seed in [20_260_922, 314_159, 20_261_002] {
            let mut world = config();
            world.seed = seed;
            let fields = EnvironmentFields::new(seed);
            for coord in desired_sectors(SectorCoord::ORIGIN, world.active_radius) {
                let plan = plan_sector(
                    &fields,
                    world.generator.parts(),
                    world.generator.items(),
                    world.generator.consumables(),
                    world.input(coord),
                )
                .unwrap();
                let manifest = plan.manifest().unwrap();
                let wells: Vec<_> = plan
                    .clusters
                    .iter()
                    .flat_map(|cluster| {
                        cluster.parents.iter().filter_map(|parent| {
                            let ClusterBody::Planetoid(config) = &parent.body else {
                                return None;
                            };
                            let well = GravityWell::from_mass(
                                config.mass,
                                config.body_radius().to_engine(),
                                &settings,
                            );
                            Some((parent.position.to_engine(), parent.owner, well))
                        })
                    })
                    .collect();
                for body in plan.bodies.iter().filter(|body| body.skipped.is_none()) {
                    let clearance = match &body.body {
                        ClusterBody::Rock { radius, .. } => {
                            radius.to_engine() * ASTEROID_GEOMETRIC_FACTOR_MAX
                        }
                        ClusterBody::Ship(ship) => ship.clearance.to_engine(),
                        ClusterBody::Station(station) => station.clearance.to_engine(),
                        ClusterBody::Planetoid(_) | ClusterBody::Hull { .. } => continue,
                    };
                    let velocity = manifest
                        .asteroids
                        .iter()
                        .find(|rock| rock.id == body.id)
                        .map(|rock| rock.config.initial_velocity)
                        .or_else(|| {
                            manifest
                                .ships
                                .iter()
                                .find(|ship| ship.id == body.id)
                                .map(|ship| ship.spawn.initial_velocity)
                        })
                        .or_else(|| {
                            manifest
                                .stations
                                .iter()
                                .find(|station| station.id == body.id)
                                .map(|station| station.spawn.initial_velocity)
                        })
                        .expect("every placed mobile body is in the manifest");
                    assert!(velocity.is_finite(), "{} velocity", body.id);
                    let position = body.position.to_engine();
                    let reachable: Vec<_> = wells
                        .iter()
                        .filter(|(center, _, well)| position.distance(*center) < well.soi_radius)
                        .collect();
                    if reachable.is_empty() {
                        assert_eq!(
                            velocity,
                            MetersPerSecond3::ZERO,
                            "{} in free space",
                            body.id
                        );
                        counts[0] += 1;
                        continue;
                    }
                    assert_eq!(reachable.len(), 1, "{} overlaps wells", body.id);
                    let (center, owner, well) = reachable[0];
                    let radial = position - *center;
                    let radius = radial.length();
                    let offset = (*center - coord.centre(world.sector_edge).to_engine())
                        .abs()
                        .max_element();
                    let whole_orbit_has_one_well = wells.iter().all(|(other_center, _, other)| {
                        other_center == center
                            || center.distance(*other_center)
                                > radius + clearance + other.soi_radius
                    });
                    let safe = *owner == coord
                        && whole_orbit_has_one_well
                        && radius > well.body_radius + clearance * 2.0
                        && radius + clearance < well.soi_radius * (1.0 - settings.fade_fraction)
                        && offset + radius + clearance < world.sector_edge.to_engine() * 0.5;
                    if safe {
                        assert!(
                            velocity.to_engine().dot(radial).abs() < 0.01,
                            "{} tangent",
                            body.id
                        );
                        assert!(
                            (velocity.to_engine().length() - circular_orbit_speed(well.mu, radius))
                                .abs()
                                < 0.01,
                            "{} orbit speed",
                            body.id
                        );
                        counts[1] += 1;
                    } else {
                        assert!(
                            velocity.to_engine().dot(radial) > 0.0,
                            "{} escapes outward",
                            body.id
                        );
                        counts[2] += 1;
                    }
                }
            }
        }
        println!(
            "ORBIT_CENSUS 3 seeded windows (375 cells): free={} orbit={} escape={}",
            counts[0], counts[1], counts[2]
        );
        assert!(counts.iter().all(|count| *count > 0), "{counts:?}");
    }
}
