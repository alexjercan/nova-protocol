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
//! ([`station_roster`]) in a 2 km band past the station
//! ([`station_worker_distance`]), whatever the station's cluster drew:
//! miners, traders and patrols, one hull each, laid out for the worker's
//! role. A worker whose hull its civilization cannot build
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
//! # Some gas giants wear a ring
//!
//! Once every other body stands, the cell that owns a gas giant may give it a
//! ring and a few rocks that fly in it ([`plan_rings`]). Every draw comes off
//! a stream of the planet's own, so a ring moves no other body of the world. A
//! ring is only drawn, but it still keeps clear of the other worlds of its
//! cluster, and a gas giant with a station in orbit gets none: the station
//! would stand in it. Each rock has the ring's plane, a lane of its own and a
//! circular orbit, all in one direction, so the rocks of a ring never meet.
//! Where another world pulls harder than the ring's own no such orbit holds,
//! and that lane of the ring has no rocks.
//!
//! # Clouds stand where there is something to see
//!
//! Last, the cell may put dust over a rock of a rocky cluster and gas beside a
//! world ([`plan_clouds`]). Each cloud hangs on one body of its cluster, so
//! only the cell that placed the body draws it, and open space has none. Every
//! draw comes off a stream of the cloud's own, so a cloud moves no body. A
//! cloud hides ships from the radar: it keeps clear of every ship and station
//! the cell placed, of the space a station needs for its traffic, and of every
//! world and ring. It may cover rocks, and takes its colour from what is near.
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

use bevy::prelude::{Quat, Vec3};
use nova_events::prelude::{Meters, Meters3, MetersPerSecond3, MetersPerSecondSquared};
use nova_gameplay::prelude::{
    circular_orbit_speed, seeded_name, station_roster, unit_sphere_point, well_accel, Allegiance,
    AssetRef, CivilizationId, ClusterType, Fnv32, GameItems, GravitySettings, GravityWell,
    SeedStream, ShipInventoryStock, StationAssignment, StationWorkerType, TraderMarket,
    WorkerRunType,
};
use nova_scenario::prelude::{
    asteroid_seed_from_id, station_orbit_velocity, AsteroidConfig, CloudColorType, CloudConfig,
    CloudType, PlanetConfig, PlanetRing, PlanetType, RockDesigns, ShipLook, SpaceshipConfig,
    SpaceshipController, StationConfig, StationDesign, StationDesignSource,
    ASTEROID_GEOMETRIC_FACTOR_MAX, ASTEROID_TEXTURE_PATH,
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
    station_layout::station_ceiling,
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

/// The part of [`PLANETOID_RADIUS`] a gas giant is drawn from: the top, so it
/// is the big world of its cluster.
const GAS_GIANT_RADIUS: (Meters, Meters) = (Meters(1_200.0), PLANETOID_RADIUS.1);

/// The chance a gas giant with room for a ring wears one.
const RING_CHANCE: f32 = 0.7;

/// Where a ring starts, and the band its outer edge is drawn from, in mean
/// radii of its planet.
const RING_INNER: f32 = 1.35;
const RING_OUTER: (f32, f32) = (2.1, 2.3);

/// The narrowest outer edge a neighbouring world may cut a ring down to, in
/// mean radii. Under it the planet gets no ring.
const RING_OUTER_MIN: f32 = 1.8;

/// The nominal radius band of a rock that flies in a ring: smaller than a
/// field's, so the ring stays the thing a pilot sees.
const RING_ROCK_RADIUS: (Meters, Meters) = (Meters(6.0), Meters(18.0));

/// The width of the lane one ring rock has to itself: the widest ring rock on
/// both sides of its orbit.
const RING_LANE: Meters = Meters(2.0 * RING_ROCK_RADIUS.1.get() * ASTEROID_GEOMETRIC_FACTOR_MAX);

/// How many rocks share one lane, spread round it, and how many places each
/// tries for one clear of every other body.
const RING_ROCKS_PER_LANE: usize = 4;
const RING_ROCK_PHASES: usize = 8;

/// The radius of a dust cloud, and of a gas cloud.
const DUST_RADIUS: (Meters, Meters) = (Meters(350.0), Meters(650.0));
const GAS_RADIUS: (Meters, Meters) = (Meters(450.0), Meters(900.0));

/// How far the middle of a dust cloud is from the rock it covers, as shares of
/// its radius.
const DUST_OFFSET: (f32, f32) = (0.2, 0.7);

/// How often a world has gas beside it, and how much space is between the two.
const GAS_CHANCE: f32 = 0.45;
const GAS_GAP: (Meters, Meters) = (Meters(550.0), Meters(1_200.0));

/// The open space between a cloud and a station's clearance: ships arrive,
/// dock and wait there, and a new game starts there.
pub(crate) const CLOUD_STATION_ROOM: Meters = Meters(1_000.0);

/// How many places beside its body a cloud tries before the cell goes without.
const CLOUD_TRIES: usize = 8;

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
        world.cargo(),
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
        environment: Environment,
        draw: f32,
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
    /// What it wears, copied into its spawn.
    look: ShipLook,
    /// Its keeper's advancement, copied into its spawn.
    advancement: f32,
    /// Its opening stock, copied into its spawn.
    inventory: ShipInventoryStock,
    /// Its opening credits, copied into its spawn.
    credits: u32,
    /// Scarcity targets for a living station; `None` for a dead one.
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
    /// A rock in the ring of the cluster's world at that index, and its own
    /// index.
    RingRock([i32; 3], usize, usize),
}

impl BodySource {
    fn node(self) -> Option<[i32; 3]> {
        match self {
            Self::Parent(node, _)
            | Self::Rock(node, _)
            | Self::Hull(node, _)
            | Self::Escort(node, ..)
            | Self::Station(node)
            | Self::StationWorker(node, ..)
            | Self::RingRock(node, ..) => Some(node),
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
    clouds: Vec<SectorCloud>,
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

    /// The placed bodies as the manifest `nova_world` checks, each rock the
    /// design `rocks` names for its kind.
    pub(crate) fn manifest(&self, rocks: &RockDesigns) -> Result<SectorManifest, SectorFault> {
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
            canisters: Vec::new(),
            clouds: self.clouds.clone(),
        };
        for planned in self.bodies.iter().filter(|body| body.skipped.is_none()) {
            let id = planned.id.clone();
            let position = planned.position;
            match &planned.body {
                ClusterBody::Rock {
                    radius,
                    environment,
                    draw,
                } => {
                    let (design, kind) = rocks.natural(
                        *draw,
                        environment.material_density,
                        environment.volatiles,
                        environment.human_activity,
                    );
                    manifest.asteroids.push(SectorAsteroid {
                        config: AsteroidConfig {
                            design: design.clone(),
                            radius: *radius,
                            initial_velocity: match planned.source {
                                BodySource::RingRock(node, parent, _) => {
                                    self.ring_rock_velocity(node, parent, planned)?
                                }
                                _ => generated_initial_velocity(
                                    &planned.id.to_string(),
                                    position,
                                    Meters(radius.get() * ASTEROID_GEOMETRIC_FACTOR_MAX),
                                    self.coord,
                                    self.edge,
                                    &wells,
                                    &settings,
                                )?,
                            },
                            texture: AssetRef::Path(ASTEROID_TEXTURE_PATH.to_string()),
                            kind: kind.clone(),
                            destroy_sound: None,
                            lock_signature: None,
                            seed: Some(asteroid_seed_from_id(&id.to_string())),
                        },
                        id,
                        position,
                    });
                }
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
                            market: None,
                            design: StationDesignSource::Inline(station.design.clone()),
                            look: station.look.clone(),
                            advancement: station.advancement,
                            inventory: station.inventory.clone(),
                            credits: station.credits,
                            allegiance: station.allegiance,
                            derelict: station.dead,
                            initial_velocity,
                        },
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

    /// The circular orbit of a ring rock: in the plane of the ring of the
    /// world it was planned for, in the one direction the whole ring turns.
    fn ring_rock_velocity(
        &self,
        node: [i32; 3],
        parent: usize,
        rock: &PlannedBody,
    ) -> Result<MetersPerSecond3, SectorFault> {
        let world = self.bodies.iter().find_map(|body| match &body.body {
            ClusterBody::Planetoid(config) if body.source == BodySource::Parent(node, parent) => {
                Some((body.position.to_engine(), config))
            }
            _ => None,
        });
        let Some((centre, config)) = world else {
            unreachable!("a cell plans a ring rock only for a world it owns");
        };
        let well = planetoid_well(config);
        let outward = rock.position.to_engine() - centre;
        let along = (config.tilt() * Vec3::Y).cross(outward).normalize_or_zero();
        let speed = circular_orbit_speed(well.mu, outward.length());
        let velocity = MetersPerSecond3::from_engine(along * speed);
        if along == Vec3::ZERO || !velocity.is_finite() {
            return Err(SectorFault::Generation {
                id: rock.id.to_string(),
                field: "initial_velocity",
                value: "no finite orbit in its world's ring".to_string(),
            });
        }
        Ok(velocity)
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

/// A planetoid's type: dry dense space makes barren and molten worlds,
/// volatile space ice worlds, volatiles with material or with traffic the hazy
/// and living ones, and volatiles clear of traffic gas giants.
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
            (PlanetType::GasGiant, 0.05 + 0.4 * v * (1.0 - h)),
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
        environment,
        draw: stream.unit(),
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
            let size = stream.unit();
            let planet_type = planet_type(environment, stream.unit());
            let band = match planet_type {
                PlanetType::GasGiant => GAS_GIANT_RADIUS,
                _ => PLANETOID_RADIUS,
            };
            let radius = across(band, size);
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
    cargo: crate::layered::CargoInput<'_>,
    input: SectorGenerationInput,
) -> Result<SectorPlan, SectorFault> {
    plan_sector_with(
        fields,
        parts,
        items,
        cargo,
        input,
        StationWorkersType::Roster,
    )
}

/// Whether a cell plans its living stations' workers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StationWorkersType {
    /// Every station's [`station_roster`].
    Roster,
}

/// [`plan_sector`] with or without the living stations' `workers`.
fn plan_sector_with(
    fields: &EnvironmentFields,
    parts: &ShipPartSnapshot,
    items: &GameItems,
    cargo: crate::layered::CargoInput<'_>,
    input: SectorGenerationInput,
    workers: StationWorkersType,
) -> Result<SectorPlan, SectorFault> {
    let coord = input.coord;
    let edge = input.geometry.sector_edge;
    let civilizations = CivilizationField::new(input.seed);
    let mut claims = StationClaims::new(parts);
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
                cargo,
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
            let clearance = station.clearance;
            let design = station.design.clone();
            let look = station.look.clone();
            let Some(pose) = station_pose(&cluster, edge, clearance, input.seed) else {
                unreachable!("a claimed node hosts a station: the claim checked its pose")
            };
            if SectorCoord::containing(pose.position, edge) == coord {
                let (dead, allegiance) = match civilization.status {
                    CivilizationStatusType::Living => (false, civilization.relation.side()),
                    CivilizationStatusType::Extinct => (true, Allegiance::Neutral),
                };
                let id = sector_id(coord, &format!("{stem}_station"), 0);
                let (inventory, credits, targets) = crate::layered::generated_cargo(
                    cargo,
                    parts,
                    items,
                    &civilization,
                    crate::layered::CargoRole::Station,
                    &id.to_string(),
                    &design.hull,
                    false,
                )?;
                let market =
                    (!dead).then(|| trader_market(cluster.cluster_type, &civilization, targets));
                let workers_at = (!dead).then(|| station_worker_distance(clearance));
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
                        look,
                        advancement: civilization.advancement,
                        inventory,
                        credits,
                        market,
                    })),
                    position: pose.position,
                    escorts: Vec::new(),
                    skipped: None,
                });
                let workforce = match workers {
                    StationWorkersType::Roster => station_roster(civilization.advancement),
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
                            cargo,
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
        clouds: Vec::new(),
    };
    plan.reposition_overlaps(input.seed)?;
    plan_patrols(input, &mut plan.bodies);
    assign_workers(&mut plan.bodies);
    plan_rings(input, &mut plan);
    plan.clouds = plan_clouds(input, &plan);
    Ok(plan)
}

/// How often a cluster has its first and its second dust cloud.
const fn dust_chances(cluster_type: ClusterType) -> &'static [f32] {
    match cluster_type {
        ClusterType::AsteroidRich | ClusterType::RockOnly => &[0.75, 0.3],
        ClusterType::DerelictField => &[0.5],
        ClusterType::PlanetHeavy => &[],
    }
}

/// The cell's clouds, now that every body stands. See the module docs for the
/// rule.
fn plan_clouds(input: SectorGenerationInput, plan: &SectorPlan) -> Vec<SectorCloud> {
    let stream = |key: &[u8], node: [i32; 3], index: usize| {
        SeedStream::new(
            Fnv32::new()
                .write(&input.seed.to_le_bytes())
                .write(key)
                .write(&node[0].to_le_bytes())
                .write(&node[1].to_le_bytes())
                .write(&node[2].to_le_bytes())
                .write(&(index as u64).to_le_bytes())
                .finish(),
        )
    };
    let placed = |source: BodySource| {
        plan.bodies
            .iter()
            .find(|body| body.source == source && body.skipped.is_none())
    };
    // What a cloud keeps clear of: how far each reaches from its middle.
    let mut clear_of: Vec<(Meters3, Meters)> = plan
        .clusters
        .iter()
        .flat_map(|cluster| &cluster.parents)
        .map(|parent| (parent.position, parent.body.clearance()))
        .collect();
    clear_of.extend(
        plan.bodies
            .iter()
            .filter(|body| body.skipped.is_none())
            .filter_map(|body| match &body.body {
                ClusterBody::Planetoid(config) => Some((body.position, world_reach(config))),
                ClusterBody::Station(station) => {
                    Some((body.position, station.clearance + CLOUD_STATION_ROOM))
                }
                ClusterBody::Ship(ship) => Some((body.position, ship.clearance)),
                ClusterBody::Rock { .. } | ClusterBody::Hull { .. } => None,
            }),
    );
    let mut clouds: Vec<SectorCloud> = Vec::new();
    let mut stand = |id: String,
                     index: usize,
                     mut stream: SeedStream,
                     cloud_type: CloudType,
                     radius: Meters,
                     middle: Meters3,
                     away: &dyn Fn(f32) -> Meters| {
        let seed = stream.next_u32();
        let position = (0..CLOUD_TRIES)
            .map(|_| {
                let direction = unit_sphere_point(stream.next_u32());
                Meters3(middle.get() + direction * away(stream.unit()).get())
            })
            .find(|position| fits(input, &clear_of, *position, radius).is_none());
        if let Some(position) = position {
            clear_of.push((position, radius));
            clouds.push(SectorCloud {
                id: sector_id(input.coord, &id, index),
                position,
                config: CloudConfig {
                    radius,
                    cloud_type,
                    seed,
                    color: CloudColorType::Nearby,
                },
            });
        }
    };
    for cluster in &plan.clusters {
        let (node, slug) = (cluster.node, Cluster::slug(cluster.node));
        for (index, chance) in dust_chances(cluster.cluster_type).iter().enumerate() {
            let mut stream = stream(b"dust_cloud", node, index);
            if stream.unit() >= *chance || cluster.rocks.is_empty() {
                continue;
            }
            let rock = stream.next_u32() as usize % cluster.rocks.len();
            let radius = across(DUST_RADIUS, stream.unit());
            if let Some(rock) = placed(BodySource::Rock(node, rock)) {
                let (near, far) = DUST_OFFSET;
                stand(
                    format!("{slug}_dust_cloud"),
                    index,
                    stream,
                    CloudType::Dust,
                    radius,
                    rock.position,
                    &|share| radius * (near + (far - near) * share),
                );
            }
        }
        for index in 0..cluster.parents.len() {
            let mut stream = stream(b"gas_cloud", node, index);
            if stream.unit() >= GAS_CHANCE {
                continue;
            }
            let radius = across(GAS_RADIUS, stream.unit());
            let Some(world) = placed(BodySource::Parent(node, index)) else {
                continue;
            };
            let ClusterBody::Planetoid(config) = &world.body else {
                unreachable!("a parent is a planetoid");
            };
            let surface = world_reach(config);
            stand(
                format!("{slug}_gas_cloud"),
                index,
                stream,
                CloudType::Gas,
                radius,
                world.position,
                &|share| surface + across(GAS_GAP, share) + radius,
            );
        }
    }
    clouds
}

/// How far a world reaches from its middle, its ring included.
fn world_reach(config: &PlanetConfig) -> Meters {
    let body = config.body_radius();
    config.ring.map_or(body, |ring| body.max(ring.outer_radius))
}

/// The home cells of the clusters with a gas giant, `reach` lattice nodes
/// around the origin. A cell costs far more than a cluster, so a test that
/// needs gas giants looks for them here first.
#[cfg(test)]
pub(crate) fn gas_giant_homes(seed: u32, edge: Meters, reach: i32) -> Vec<SectorCoord> {
    let fields = EnvironmentFields::new(seed);
    let mut homes: Vec<SectorCoord> = Vec::new();
    for x in -reach..=reach {
        for y in -reach..=reach {
            for z in -reach..=reach {
                let cluster = cluster_at(&fields, seed, edge, [x, y, z])
                    .unwrap_or_else(|fault| panic!("node {x} {y} {z}: {fault}"));
                let home = cluster.filter(|cluster| {
                    cluster.parents.iter().any(|parent| {
                        matches!(&parent.body, ClusterBody::Planetoid(config)
                            if config.planet_type == PlanetType::GasGiant)
                    })
                });
                homes.extend(home.map(|cluster| cluster.home));
            }
        }
    }
    homes
}

/// The well a planned world raises under the default settings.
fn planetoid_well(config: &PlanetConfig) -> GravityWell {
    GravityWell::from_mass(
        config.mass,
        config.body_radius().to_engine(),
        &GravitySettings::default(),
    )
}

/// Give the cell's gas giants their rings, and each ring its rocks, now that
/// every other body stands. See the module docs for the rule.
fn plan_rings(input: SectorGenerationInput, plan: &mut SectorPlan) {
    let giants: Vec<(usize, [i32; 3], usize)> = plan
        .bodies
        .iter()
        .enumerate()
        .filter_map(|(at, body)| match (body.source, &body.body) {
            (BodySource::Parent(node, index), ClusterBody::Planetoid(config))
                if config.planet_type == PlanetType::GasGiant =>
            {
                Some((at, node, index))
            }
            _ => None,
        })
        .collect();
    for (at, node, index) in giants {
        let centre = plan.bodies[at].position;
        let ClusterBody::Planetoid(config) = &plan.bodies[at].body else {
            unreachable!("a giant is a planetoid");
        };
        let config = config.clone();
        let mut stream = SeedStream::new(
            Fnv32::new()
                .write(&input.seed.to_le_bytes())
                .write(b"planet_ring")
                .write(&node[0].to_le_bytes())
                .write(&node[1].to_le_bytes())
                .write(&node[2].to_le_bytes())
                .write(&(index as u64).to_le_bytes())
                .finish(),
        );
        let wears = stream.unit() < RING_CHANCE;
        let wanted = RING_OUTER.0 + (RING_OUTER.1 - RING_OUTER.0) * stream.unit();
        let hosts_station = plan.bodies.iter().any(|body| {
            matches!(&body.body, ClusterBody::Station(station)
                if station.orbit.is_some_and(|(at, _)| at == centre.to_engine()))
        });
        if !wears || hosts_station {
            continue;
        }

        let normal = config.tilt() * Vec3::Y;
        let others: Vec<(Meters3, PlanetConfig)> = plan
            .clusters
            .iter()
            .flat_map(|cluster| &cluster.parents)
            .filter(|parent| parent.position != centre)
            .filter_map(|parent| match &parent.body {
                ClusterBody::Planetoid(config) => Some((parent.position, config.clone())),
                _ => None,
            })
            .collect();
        let outer = others
            .iter()
            .map(|(other, config)| {
                ring_room(
                    centre,
                    normal,
                    *other,
                    config.body_radius() + CLEARANCE_MARGIN,
                )
            })
            .fold(config.radius * wanted, Meters::min);
        if outer < config.radius * RING_OUTER_MIN {
            continue;
        }
        let ring = PlanetRing {
            inner_radius: config.radius * RING_INNER,
            outer_radius: outer,
        };
        let ClusterBody::Planetoid(world) = &mut plan.bodies[at].body else {
            unreachable!("a giant is a planetoid");
        };
        world.ring = Some(ring);

        // A rock flies a whole circle, so all of its circle has to lie inside
        // the cell and where this world's pull is unfaded and the strongest:
        // gravity follows one well at a time.
        let well = planetoid_well(&config);
        let unfaded =
            Meters::from_engine(well.soi_radius * (1.0 - GravitySettings::default().fade_fraction));
        let cell_offset = (centre.get() - input.coord.centre(plan.edge).get())
            .abs()
            .max_element();
        let steady = outer
            .min(unfaded)
            .min(plan.edge * 0.5 - Meters(cell_offset));
        let holds = |orbit: Meters| {
            orbit + RING_LANE * 0.5 <= steady
                && others.iter().all(|(other, config)| {
                    let nearest = ring_gap(centre, normal, *other, orbit);
                    well_pull(&well, orbit) > well_pull(&planetoid_well(config), nearest)
                })
        };
        let Some(environment) = plan
            .clusters
            .iter()
            .find(|cluster| cluster.node == node)
            .map(|cluster| cluster.environment)
        else {
            unreachable!("a placed world keeps its cluster");
        };
        let side = normal.any_orthonormal_vector();
        let widest = ((outer - ring.inner_radius).get() / RING_LANE.get()) as usize;
        let lanes: Vec<Meters> = (0..widest)
            .map(|lane| ring.inner_radius + RING_LANE * (lane as f32 + 0.5))
            .filter(|orbit| holds(*orbit))
            .collect();
        for rock_index in 0..lanes.len() * RING_ROCKS_PER_LANE {
            let orbit = lanes[rock_index % lanes.len()];
            let body = ClusterBody::Rock {
                radius: across(RING_ROCK_RADIUS, stream.unit()),
                environment,
                draw: stream.unit(),
            };
            let clearance = body.clearance();
            let standing: Vec<(Meters3, Meters)> = plan
                .bodies
                .iter()
                .filter(|body| body.skipped.is_none())
                .map(|body| (body.position, body.body.clearance()))
                .collect();
            let phases: Vec<f32> = (0..RING_ROCK_PHASES)
                .map(|_| stream.unit() * std::f32::consts::TAU)
                .collect();
            let place = |phase: f32| {
                let direction = Quat::from_axis_angle(normal, phase) * side;
                Meters3(centre.get() + direction * orbit.get())
            };
            let clear = phases
                .iter()
                .map(|phase| place(*phase))
                .find(|position| fits(input, &standing, *position, clearance).is_none());
            let position = clear.unwrap_or_else(|| place(phases[0]));
            plan.bodies.push(PlannedBody {
                id: sector_id(
                    input.coord,
                    &format!("{}_ring_{index}_rock", Cluster::slug(node)),
                    rock_index,
                ),
                source: BodySource::RingRock(node, index, rock_index),
                body,
                position,
                skipped: match clear {
                    Some(_) => None,
                    None => fits(input, &standing, position, clearance),
                },
            });
        }
    }
}

/// How far from `centre` a flat ring across `normal` may reach before it
/// comes within `keep_out` of a body at `other`. Without limit where the body
/// stands far enough above or below the ring.
fn ring_room(centre: Meters3, normal: Vec3, other: Meters3, keep_out: Meters) -> Meters {
    let offset = other.get() - centre.get();
    let height = offset.dot(normal);
    let in_plane = (offset - normal * height).length();
    let half_chord = keep_out.get().powi(2) - height.powi(2);
    if half_chord <= 0.0 {
        return Meters(f32::INFINITY);
    }
    Meters(in_plane - half_chord.sqrt())
}

/// How near the circle of radius `orbit` around `centre`, across `normal`,
/// comes to a body at `other`.
fn ring_gap(centre: Meters3, normal: Vec3, other: Meters3, orbit: Meters) -> Meters {
    let offset = other.get() - centre.get();
    let height = offset.dot(normal);
    let in_plane = (offset - normal * height).length();
    Meters((in_plane - orbit.get()).hypot(height))
}

/// The pull of `well` at `distance`, as the gravity system works it out under
/// the default [`GravitySettings`].
fn well_pull(well: &GravityWell, distance: Meters) -> f32 {
    let settings = GravitySettings::default();
    well_accel(
        well.mu,
        distance.to_engine(),
        well.body_radius,
        well.soi_radius,
        settings.fade_fraction,
        settings.surface_margin,
    )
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

/// How far from its station a worker of a living station of `clearance`
/// stands, centre to centre: past the station by the largest planned hull's
/// clearance and [`CLEARANCE_MARGIN`], out [`STATION_WORKER_SPREAD`]
/// farther. A worker never starts across its station, however the station
/// is turned.
pub fn station_worker_distance(clearance: Meters) -> (Meters, Meters) {
    let nearest = clearance + SECTOR_SHIP_CLEARANCE_MAX + CLEARANCE_MARGIN;
    (nearest, nearest + STATION_WORKER_SPREAD)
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
