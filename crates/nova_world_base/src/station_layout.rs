//! The open world's station layouts: one generated station hull from a
//! [`ShipPartSnapshot`], an archetype, an advancement and a stable seed.
//!
//! FRAME FIRST. A layout plans a frame of cells in one of three archetypes,
//! then stands a structural part in every cell:
//!
//! - the RING: a solid hub, one to three rings round it in its plane and four
//!   axis spokes, with four more stepped diagonal spokes from advancement 0.5;
//! - the SPIRE: two to five solid decks stacked on columns, with wings off the
//!   decks' flanks;
//! - the YARD: a long spine between two end blocks round a solid core, with
//!   rows of arms off ribs in the spine.
//!
//! Structure parts are classified by their sockets. A BLOCK has a socket on
//! every face, a STRUT has two on one axis, and a PANEL is a flat strut. Solid
//! frame cells are blocks. A run of frame cells is a strut where the cell's
//! only neighbours lie along one axis, and a wing or an arm is panels. A cell
//! takes the next sturdier part where its own is not eligible or would press a
//! blind face against a socket: a panel falls back to a strut, a strut to a
//! block. No station stands a panel below [`PANEL_ADVANCEMENT`], whatever its
//! part's tier. A blocks-only station is valid, and it is what advancement 0
//! builds from the base parts.
//!
//! FITTINGS. Flight computers replace solid cells inside the frame, one per
//! [`TONNES_PER_CONTROLLER`](nova_ship::prelude::TONNES_PER_CONTROLLER) tonnes
//! of mass, as for a ship.
//!
//! PORT ARMS. The station carries `4 + floor(6a)` docking ports
//! ([`station_ports`]). Every port holds a ship at the same time: the
//! largest hull that visits the station ([`station_visitor`]), docked at any
//! port, stands clear of the DOCK corridor of every other port. A visitor docks broadside and reaches its
//! swept radius off its port's axis, wider than a core. So each port opens
//! level at the tip of its own ARM, a run of struts out from a MAST on the
//! station's Y axis to a block that backs the port. The arms of one level
//! run out along the four level axes, one at most on each, past the core and
//! past the swept radius, so a berth at one tip clears the corridor of the
//! arm beside it. The levels stand on the mast two swept radii and a cell
//! apart, as few as hold the ports. One port is the KEPT port, the one the
//! player always gets. Every port opens only where the DOCK corridor that
//! hull flies into it meets nothing of the station. Then the turrets,
//! `4 + floor(12a)`, stand on the surface, up and down in turn, never in a
//! port's corridor. Each turret stands as far from the others as the surface
//! allows, with its lane clear.
//!
//! SIZE. The core's clearance radius rises linearly from 100 m at advancement
//! 0 to 300 m at 1. A core plan that reaches past it with room for its
//! fittings shrinks until it fits. The arms reach past the core: the whole
//! station's ceiling ([`station_ceiling`]) is the farther of the core's and
//! the arms', 166 m at 0 to 1514 m at 1, inside the 2 km
//! [`nova_world::prelude::SECTOR_STATION_CLEARANCE_MAX`].
//!
//! Every layout is checked after it is built: unique section ids, usable and
//! eligible station parts, no drive, mated contacts, one connected socket
//! graph, clear exit and docking lanes, the port and turret counts, a known
//! kept port, no berth in the DOCK corridor of another port, DOCK corridors
//! clear of the station's own hull and skin, the flight computer count and
//! the size ceiling. A seeded
//! layout that fails is redrawn a fixed number of times, then the request
//! fails with its seed, civilization, archetype, advancement and the last
//! failed constraint.
//! Nothing substitutes an authored hull.
//!
//! PURE. Every size, share and count here is provisional until generated
//! stations are reviewed in travel.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    f32::consts::TAU,
    fmt,
};

use bevy::prelude::*;
use nova_events::prelude::Meters;
use nova_gameplay::prelude::{
    market_deals_in, CivilizationId, CraftSiteType, Fnv32, GameConsumables, GameItems, GameRecipes,
    ItemCategoryType, ItemDesign, ItemDesignId, ItemRoleType, SeedStream, ShipInventoryStock,
};
use nova_scenario::prelude::{
    SectionSource, ShipDesign, ShipIntegrityConfig, ShipPresentationConfig, SpaceshipSectionConfig,
    StationDesign, StationServiceType, HULL_SECTION_CARGO_G, STATION_COLLAPSE_THRESHOLD,
};
use nova_ship::prelude::{
    blocked_exits, box_corners, cube_rotations, derive_link_point_graph, design_envelope,
    oriented_part, read_structure, ship_exits, DesignPort, DesignSection, LinkPointGraphError,
    OrientedPart, PaletteRoleType, PlacedPart, PlacedSectionCollider, PlacedSectionLinkPoints,
    PortExtent, SectionCollider, SectionKind, ShipMeasure, ShipPaletteConfig, GRID_EPSILON,
};

use crate::{
    civilizations::Civilization,
    ship_layout::{placed_part, shuffled, signed, tier_floor, weighted, Grid, STEPS},
    ship_parts::{is_structural_cube, ShipPart, ShipPartFamilyType, ShipPartSnapshot},
    ARMOURED_STYLE_ID, INDUSTRIAL_STYLE_ID, STATION_STYLE_ID,
};

/// The families every generated station carries: structure, flight
/// computers, docking ports and turrets. Arming refuses a catalog with no
/// part of one of them at advancement 0.
pub(crate) const STATION_FAMILIES: [ShipPartFamilyType; 4] = [
    ShipPartFamilyType::Hull,
    ShipPartFamilyType::Controller,
    ShipPartFamilyType::Docking,
    ShipPartFamilyType::Weapon,
];

/// How many seeded layouts a request draws before it fails.
const MAX_STATION_ATTEMPTS: u32 = 8;

/// The largest core clearance radius at advancement 0: the core without its
/// port arms.
const MIN_CORE_CLEARANCE: Meters = Meters(100.0);

/// The advancement from which a station stands panels, such as the base
/// solar panel, in its wings and arms. Below it those cells fall back to
/// struts, so a young civilization's station is all structure.
const PANEL_ADVANCEMENT: f32 = 0.5;

/// The largest core clearance radius at advancement 1.
const MAX_CORE_CLEARANCE: Meters = Meters(300.0);

/// How far past the largest visitor's swept radius ([`PortExtent::swept`])
/// a port's face stands from the mast, and past two swept radii two levels of
/// arms stand apart, engine units: the least room between a berth at one port
/// and the DOCK corridor of another, over the corridor's 0.25 u skin.
const ARM_MARGIN: f32 = 1.0;

/// The most ports one level of arms holds: one on each level axis.
const PORTS_PER_LEVEL: usize = 4;

/// How much a plan that does not fit its ceiling shrinks per step, and the
/// most steps it takes before the request fails as too large.
const SHRINK: (f32, u32) = (0.9, 24);

/// The largest hull a civilization at each advancement sends, measured about
/// its docking port, engine units: (advancement, extent). Source: every
/// docking port of every hull `generate_ship` builds from the base parts for
/// every role open at that advancement, twelve civilizations by six seeds,
/// covered into one [`PortExtent`] and rounded outward to 0.01 u (swept
/// radius 14.5 u at 0 to 66.4 u at 1). Generated ships open their ports
/// sideways and proud of their own hull, so a visitor docks broadside,
/// reaches about half its length off the port axis and nothing of it stands
/// past its port (`front` 0). Measure again when ship layouts or the base
/// parts change.
const STATION_VISITORS: [(f32, PortExtent); 12] = [
    (0.0, visitor(12.02, 0.0, 7.01, 12.38)),
    (0.05, visitor(14.09, 0.0, 9.01, 14.40)),
    (0.1, visitor(15.01, 0.0, 9.01, 15.82)),
    (0.15, visitor(17.07, 0.0, 9.01, 17.53)),
    (0.2, visitor(19.53, 0.0, 9.01, 20.01)),
    (0.25, visitor(21.06, 0.0, 11.01, 21.90)),
    (0.34, visitor(26.05, 0.0, 15.01, 26.73)),
    (0.5, visitor(33.56, 0.0, 15.01, 34.15)),
    (0.67, visitor(41.08, 0.0, 17.01, 42.06)),
    (0.75, visitor(45.23, 0.0, 17.01, 46.12)),
    (0.84, visitor(50.54, 0.0, 17.01, 51.40)),
    (1.0, visitor(56.11, 0.0, 17.01, 56.83)),
];

/// One row of [`STATION_VISITORS`].
const fn visitor(radius: f32, front: f32, back: f32, reach: f32) -> PortExtent {
    PortExtent {
        radius,
        front,
        back,
        reach,
    }
}

/// The cargo hold share a station's opening stock fills, at advancement 0 and
/// at advancement 1, read linearly between. Half is goods, half is the parts
/// every section its civilization builds is built from. The parts half is
/// never below one recipe of each part: a 100 m station's share rounds a
/// composite to nothing, and a station that lists a part must sell it.
const STOCK_SHARE: (f32, f32) = (0.04, 0.08);

/// The goods a station stocks, by weight. Ammunition for the weapons of the
/// ships it serves, plates to patch them, medkits, food and salvage to
/// trade and to bring to the supply jobs its board posts. An ammunition item is stocked only
/// when a weapon its civilization knows reloads from it.
const GOODS: [(ItemRoleType, f32); 7] = [
    (ItemRoleType::PdcRound, 2.0),
    (ItemRoleType::RailSlug, 2.0),
    (ItemRoleType::Torpedo, 2.0),
    (ItemRoleType::HullPlate, 3.0),
    (ItemRoleType::Medkit, 2.0),
    (ItemRoleType::Rations, 3.0),
    (ItemRoleType::SalvagedParts, 2.0),
];

/// The goods weight of each usable item ([`GameConsumables`]): a station
/// sells every consumable a ship uses in flight, the base repair kit and mod
/// consumables alike, unless its market does not deal in one.
const CONSUMABLE_GOODS_WEIGHT: f32 = 1.0;

/// The PDC rounds a newly generated station that stocks them opens with at
/// least. One start-band escort can spend a 2-PDC hull's whole 2,000-round
/// load (magazines and hold), so this refills a dry hull at one dock and
/// keeps as much again for the next buyer. The opening stock is the
/// trader's restock target (`sector_ships::trader_market`), so a thaw
/// brings a bought-out station back to it. Raises only the PDC stack; the
/// hold check still refuses a station whose stock outweighs its hull.
const PDC_OPENING_ROUNDS: u32 = 4_000;

/// The grams a station stores for the ships that dock with it, at
/// advancement 0 and at advancement 1.
const STORAGE_CAP_G: (f32, f32) = (1_000_000.0, 4_000_000.0);

/// The credits a station trades with at spawn, at advancement 0 and at
/// advancement 1.
const CREDITS: (f32, f32) = (10_000.0, 40_000.0);

/// The services every generated station offers. Craft is one at every
/// advancement: the station's research, not the service, sets what it
/// crafts.
const SERVICES: [StationServiceType; 6] = [
    StationServiceType::Rebuild,
    StationServiceType::Refit,
    StationServiceType::Trade,
    StationServiceType::Storage,
    StationServiceType::Jobs,
    StationServiceType::Craft,
];

/// The shape a generated station is built in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StationArchetypeType {
    /// A hub inside one to three rings on spokes.
    Ring,
    /// Decks stacked on columns, with wings.
    Spire,
    /// A long spine with rows of arms.
    Yard,
}

impl StationArchetypeType {
    /// Every archetype, in declaration order.
    pub const ALL: [Self; 3] = [Self::Ring, Self::Spire, Self::Yard];

    /// The lowercase name a failure or a label reads.
    pub fn label(self) -> &'static str {
        match self {
            Self::Ring => "ring",
            Self::Spire => "spire",
            Self::Yard => "yard",
        }
    }

    /// The style a station of this archetype wears.
    pub fn style_id(self) -> &'static str {
        match self {
            Self::Ring => STATION_STYLE_ID,
            Self::Spire => ARMOURED_STYLE_ID,
            Self::Yard => INDUSTRIAL_STYLE_ID,
        }
    }
}

impl fmt::Display for StationArchetypeType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.label())
    }
}

/// What a generated station is asked to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StationLayoutRequest {
    /// The stable station seed. Every draw of the layout comes from it.
    pub seed: u32,
    /// The civilization that builds the station: every draw comes from the
    /// parts it knows.
    pub civilization: CivilizationId,
    /// The shape it is built in.
    pub archetype: StationArchetypeType,
    /// The civilization's advancement in `[0, 1]`: the part and size ceiling
    /// and the port and turret counts.
    pub advancement: f32,
}

/// One generated station hull.
#[derive(Clone, Debug)]
pub struct StationLayout {
    /// The hull. Every section refers to a snapshot part by prototype id.
    pub design: ShipDesign,
    /// The shape it was built in.
    pub archetype: StationArchetypeType,
    /// The clearance radius: the distance from the design origin to the
    /// farthest corner of any cell it fills, so a sphere of it around the
    /// station root holds the hull in any orientation.
    pub clearance: Meters,
    /// The docking ports it carries.
    pub ports: usize,
    /// The section id of the port it keeps for the player: no berth at any
    /// other port blocks its DOCK corridor.
    pub kept_port: String,
    /// The turrets it carries.
    pub turrets: usize,
    /// The attempt that built it, from 0.
    pub attempt: u32,
}

/// The constraint a generated station failed.
#[derive(Clone, Debug, PartialEq)]
pub enum StationLayoutConstraintType {
    /// The snapshot has no station part of a family every station needs at
    /// this advancement.
    NoEligiblePart(ShipPartFamilyType),
    /// Fewer parts of a family stand in the layout than it needs.
    Unplaced {
        /// The family.
        family: ShipPartFamilyType,
        /// How many stand.
        placed: usize,
        /// How many it needs.
        wanted: usize,
    },
    /// Two sections share an id.
    DuplicateSectionId(String),
    /// A section refers to no part a station may carry at this advancement.
    UnknownPart {
        /// The section id.
        section: String,
        /// The prototype id it names.
        prototype: String,
    },
    /// Two sections fill one cell.
    Overlap {
        /// The first section id, in list order.
        first: String,
        /// The second.
        second: String,
    },
    /// A socket presses into a face that has none, or a part fires into a
    /// neighbour.
    UnmatedContact {
        /// The first section id, in list order.
        first: String,
        /// The second.
        second: String,
    },
    /// The sockets do not join the sections into one station.
    Disconnected {
        /// How many separate pieces they form.
        components: usize,
    },
    /// The sockets are invalid or ambiguous, see [`LinkPointGraphError`].
    InvalidSockets,
    /// Something stands in, or asks for cladding across, a section's exit
    /// lane.
    BlockedExit(String),
    /// The kept port names no docking port of the layout.
    UnknownKeptPort(String),
    /// A hull of [`station_visitor`]'s extent docked at the `berth` port
    /// stands in the DOCK corridor the same hull flies into `port`: the two
    /// cannot hold a ship each at once.
    BlockedPort {
        /// The port whose corridor is blocked.
        port: String,
        /// The port whose berth blocks it.
        berth: String,
    },
    /// The DOCK corridor a hull of [`station_visitor`]'s extent flies into
    /// this port meets the station's own hull: a section or a skin plate.
    PortIntoOwnHull(String),
    /// The station carries fewer flight computers than its mass needs.
    Undercontrolled {
        /// The flight computers it carries.
        controllers: usize,
        /// How many its mass needs.
        needed: usize,
    },
    /// The clearance radius exceeds the advancement's ceiling.
    TooLarge {
        /// The station's clearance radius.
        clearance: Meters,
        /// The ceiling.
        ceiling: Meters,
    },
    /// The opening stock weighs more than the hull holds.
    StockOverHold {
        /// The stock's mass in grams.
        stock_g: u64,
        /// The hold's capacity in grams.
        hold_g: u64,
    },
}

impl fmt::Display for StationLayoutConstraintType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoEligiblePart(family) => write!(f, "no eligible station {family} part"),
            Self::Unplaced {
                family,
                placed,
                wanted,
            } => write!(f, "{placed} of {wanted} {family} parts fit the layout"),
            Self::DuplicateSectionId(id) => write!(f, "section id '{id}' is used twice"),
            Self::UnknownPart { section, prototype } => write!(
                f,
                "section '{section}' names '{prototype}', which is not an eligible station part"
            ),
            Self::Overlap { first, second } => {
                write!(f, "sections '{first}' and '{second}' fill one cell")
            }
            Self::UnmatedContact { first, second } => write!(
                f,
                "sections '{first}' and '{second}' touch where a socket meets no socket or a \
                 part fires"
            ),
            Self::Disconnected { components } => {
                write!(f, "the sockets join the station into {components} pieces")
            }
            Self::InvalidSockets => write!(f, "the socket graph is invalid or ambiguous"),
            Self::BlockedExit(id) => {
                write!(f, "section '{id}' cannot fire or dock down a clear lane")
            }
            Self::UnknownKeptPort(id) => {
                write!(f, "the kept port '{id}' is no docking port of the station")
            }
            Self::BlockedPort { port, berth } => write!(
                f,
                "a visitor docked at port '{berth}' stands in the DOCK corridor of port '{port}'"
            ),
            Self::PortIntoOwnHull(id) => write!(
                f,
                "the DOCK corridor of port '{id}' meets the station's own hull"
            ),
            Self::Undercontrolled {
                controllers,
                needed,
            } => write!(
                f,
                "the station carries {controllers} flight computers where its mass needs {needed}"
            ),
            Self::TooLarge { clearance, ceiling } => write!(
                f,
                "the station clearance radius is {:.0} m, above the {:.0} m ceiling",
                clearance.0, ceiling.0
            ),
            Self::StockOverHold { stock_g, hold_g } => write!(
                f,
                "the station stock of {stock_g} g exceeds its {hold_g} g hold"
            ),
        }
    }
}

/// A request no seeded layout satisfied.
#[derive(Clone, Debug, PartialEq)]
pub struct StationLayoutFailure {
    /// The request.
    pub request: StationLayoutRequest,
    /// How many layouts were drawn: 0 when the snapshot cannot serve a
    /// station at all.
    pub attempts: u32,
    /// The constraint the last layout failed.
    pub constraint: StationLayoutConstraintType,
}

impl fmt::Display for StationLayoutFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let StationLayoutRequest {
            seed,
            civilization,
            archetype,
            advancement,
        } = self.request;
        write!(
            f,
            "station seed {seed} of {civilization} ({archetype}, advancement {advancement:.2}) \
             failed after {} layout attempts: {}",
            self.attempts, self.constraint
        )
    }
}

/// The station clearance ceiling at `advancement`: the farther of the core's
/// ceiling ([`core_ceiling`]) and the reach of the port arms a core of that
/// ceiling carries, 166 m at 0 to 1514 m at 1.
pub fn station_ceiling(advancement: f32) -> Meters {
    let core = core_ceiling(advancement);
    // A core inside its ceiling stands no cell farther out along an axis.
    let extent = core.to_engine().ceil() as i32;
    Meters::from_engine(PortArms::new(advancement, extent).reach()).max(core)
}

/// The core clearance ceiling at `advancement`, the station without its port
/// arms: 100 m at 0 to 300 m at 1, linearly.
fn core_ceiling(advancement: f32) -> Meters {
    let span = MAX_CORE_CLEARANCE.0 - MIN_CORE_CLEARANCE.0;
    Meters(MIN_CORE_CLEARANCE.0 + span * advancement.clamp(0.0, 1.0))
}

/// The port arms of a station: how far out each seats its port and where
/// its levels stand, in cells.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PortArms {
    /// The cell, out along its axis from the mast, of the block that backs
    /// each port; the port stands in the next.
    seat: i32,
    /// Half the height between two levels.
    half: i32,
    /// How many levels.
    levels: usize,
}

impl PortArms {
    /// The arms of a station at `advancement` whose core reaches `extent`
    /// cells from the mast along a level axis. A port's face stands
    /// [`ARM_MARGIN`] past the largest visitor's swept radius from the mast,
    /// and past the core, so a berth at the tip of one arm clears the DOCK
    /// corridor of the arm beside it. Two levels stand two swept radii and
    /// [`ARM_MARGIN`] apart, so a berth on one clears the corridor of the arm
    /// above or below it. The levels are as few as hold
    /// [`station_ports`], [`PORTS_PER_LEVEL`] on each at most.
    fn new(advancement: f32, extent: i32) -> Self {
        let (_, swept, _, _) = station_visitor(advancement).swept();
        // The face is half a cell past the port's centre, a cell past the
        // seat's.
        let face = 1.5;
        Self {
            seat: ((swept + ARM_MARGIN - face).ceil() as i32).max(extent + 1),
            half: (((2.0 * swept + ARM_MARGIN) / 2.0).ceil() as i32).max(1),
            levels: station_ports(advancement).div_ceil(PORTS_PER_LEVEL),
        }
    }

    /// The height of `level`, levels counted from the bottom, centred on the
    /// root.
    fn height(&self, level: usize) -> i32 {
        (2 * level as i32 - (self.levels as i32 - 1)) * self.half
    }

    /// The farthest a corner of a port, or of a fitting on a port or its
    /// seat, stands from the root, engine units.
    fn reach(&self) -> f32 {
        let top = self.height(self.levels - 1) as f32;
        Vec3::new(self.seat as f32 + 1.5, top + 1.5, 1.5).length()
    }

    /// Add the mast and the arms to `frame`: the mast on the Y axis through
    /// every level, and on each level an arm out along each of its level
    /// axes, struts to a solid seat. Each level holds an even share of
    /// `ports`, the lower levels one more, on level axes in a seeded order.
    /// Returns each port's cell and the face it opens out of.
    fn add_to(
        &self,
        frame: &mut Frame,
        ports: usize,
        stream: &mut SeedStream,
    ) -> Vec<(IVec3, usize)> {
        let (low, high) = (self.height(0), self.height(self.levels - 1));
        for y in low..=high {
            frame.add(IVec3::new(0, y, 0), FrameType::Line);
        }
        let mut seats = Vec::with_capacity(ports);
        for level in 0..self.levels {
            let at = IVec3::new(0, self.height(level), 0);
            let count = ports / self.levels + usize::from(level < ports % self.levels);
            for face in shuffled(vec![0, 1, 4, 5], stream).into_iter().take(count) {
                let out = STEPS[face];
                for step in 1..self.seat {
                    frame.add(at + out * step, FrameType::Line);
                }
                frame.add(at + out * self.seat, FrameType::Solid);
                seats.push((at + out * (self.seat + 1), face));
            }
        }
        seats
    }
}

/// The archetype `civilization` builds its stations in: one even draw off the
/// civilization's own stream, so every station of one civilization shares a
/// shape and neighbours differ.
pub fn station_archetype(civilization: &Civilization) -> StationArchetypeType {
    let count = StationArchetypeType::ALL.len();
    let draw = civilization.id.stream(b"station_archetype").unit();
    StationArchetypeType::ALL[((draw * count as f32) as usize).min(count - 1)]
}

/// The docking ports a station carries at `advancement`: `4 + floor(6a)`,
/// so a station near the origin holds four ships at once and the most
/// advanced holds ten.
fn station_ports(advancement: f32) -> usize {
    4 + (6.0 * advancement.clamp(0.0, 1.0)).floor() as usize
}

/// The largest hull that visits a station at `advancement`, measured about
/// its docking port: the cover of every [`STATION_VISITORS`] row up to the
/// first at or past `advancement`. A station's band sends hulls of its own
/// advancement and below; the next measured row up bounds a band between two
/// rows.
pub fn station_visitor(advancement: f32) -> PortExtent {
    let (_, first) = STATION_VISITORS[0];
    STATION_VISITORS
        .iter()
        .scan(false, |past, &(row, extent)| {
            let take = !*past;
            *past |= row >= advancement;
            take.then_some(extent)
        })
        .fold(first, PortExtent::covering)
}

/// The largest hull any civilization sends, measured about its docking port:
/// the cover of every [`STATION_VISITORS`] row. Every docking port of every
/// hull, ship or station, must hold it: a hired escort, a switched hull or a
/// worker of any band may dock at any hull, so a refit judges each port it
/// leaves by it (`section_add_fit`), not by the hull's own advancement.
pub fn largest_visitor() -> PortExtent {
    station_visitor(1.0)
}

/// The turrets a station carries at `advancement`: `4 + floor(12a)`.
fn station_turrets(advancement: f32) -> usize {
    4 + (12.0 * advancement.clamp(0.0, 1.0)).floor() as usize
}

/// `low` to `high` read at `advancement`.
fn lerp((low, high): (f32, f32), advancement: f32) -> f32 {
    low + (high - low) * advancement.clamp(0.0, 1.0)
}

/// Generate the station hull `request` asks for from `parts`.
///
/// The same request and the same effective catalog give the same design,
/// whatever order its packs were given in.
pub fn generate_station(
    parts: &ShipPartSnapshot,
    request: StationLayoutRequest,
) -> Result<StationLayout, StationLayoutFailure> {
    let fail = |attempts, constraint| StationLayoutFailure {
        request,
        attempts,
        constraint,
    };
    for family in STATION_FAMILIES {
        if parts
            .station_parts(request.civilization, family, request.advancement)
            .is_empty()
        {
            return Err(fail(0, StationLayoutConstraintType::NoEligiblePart(family)));
        }
    }
    let mut last = None;
    for attempt in 0..MAX_STATION_ATTEMPTS {
        let draw = StationDraw {
            parts,
            request,
            attempt,
        };
        match draw.layout() {
            Ok(layout) => return Ok(layout),
            Err(constraint) => last = Some(constraint),
        }
    }
    Err(fail(
        MAX_STATION_ATTEMPTS,
        last.expect("at least one layout attempt runs"),
    ))
}

/// The station design `civilization` keeps, built on `layout`: the dock
/// services with Craft, the research set its civilization generates at its
/// advancement ([`ShipPartSnapshot::generated_research`]), its advancement
/// as the station's, storage and credits that rise with advancement, and an
/// opening stock that fills a share of the hold, half goods and half the
/// parts every section the set opens is built from. The parts hold at least
/// the largest count any one of those recipes asks of each item, so every
/// listed part can be built once from the station's own stock. The parts
/// half also holds every Material and Parts item a ship recipe or a station
/// recipe the set opens makes, one unit at least, so a Make here can buy a
/// short input. The goods hold at least one unit of each item a weapon the
/// civilization knows reloads from, at least [`PDC_OPENING_ROUNDS`] PDC
/// rounds when one reloads from them, and no other ammunition. Every item of
/// `consumables` is stocked as a good at [`CONSUMABLE_GOODS_WEIGHT`],
/// whatever its category. A lawful civilization's station stocks no part its
/// market does not deal in ([`market_deals_in`]): a contraband recipe part
/// is left out, and a rebuild there spends the hold's. An extinct
/// civilization's dead station keeps the same stock and credits as loot.
///
/// PURE: the same layout and civilization give the same design.
///
/// # Errors
///
/// [`StationLayoutConstraintType::StockOverHold`] when the stock weighs more
/// than the hull holds: a known weapon's single unit of ammunition, or the
/// PDC opening rounds, can outweigh a small hold, and the spawn cannot load
/// it.
///
/// # Panics
///
/// When a section names no part of `parts`, or a goods role, a recipe part,
/// a recipe output or a consumable's item is missing from `items`: content
/// lint refuses each first.
pub fn generated_station(
    parts: &ShipPartSnapshot,
    items: &GameItems,
    consumables: &GameConsumables,
    recipes: &GameRecipes,
    layout: &StationLayout,
    civilization: &Civilization,
) -> Result<StationDesign, StationLayoutConstraintType> {
    let advancement = civilization.advancement.clamp(0.0, 1.0);
    let by_id: HashMap<&str, &ShipPart> =
        parts.parts().iter().map(|part| (part.id(), part)).collect();
    let mut hulls = 0_u64;
    for section in &layout.design.sections {
        let id = section.source.prototype_id();
        let part = by_id
            .get(id)
            .unwrap_or_else(|| panic!("generated section '{}' names no part '{id}'", section.id));
        hulls += u64::from(matches!(part.config.kind, SectionKind::Hull(_)));
    }
    let hold = hulls * u64::from(HULL_SECTION_CARGO_G);
    let budget = (hold as f64 * f64::from(lerp(STOCK_SHARE, advancement)) / 2.0) as u64;

    let research = parts.generated_research(civilization.id, advancement);
    let opened = parts.research().recipes(&research);
    let known = parts.known(civilization.id, advancement);
    let reloads: BTreeSet<ItemRoleType> = known
        .iter()
        .filter_map(|part| part.config.kind.reload_item())
        .collect();
    // The role goods, then every usable item (mod consumables too) at
    // [`CONSUMABLE_GOODS_WEIGHT`], each where the market deals in it.
    let goods: Vec<(&ItemDesign, Option<ItemRoleType>, f32)> = GOODS
        .into_iter()
        .filter(|(role, _)| role.category() != ItemCategoryType::Ammo || reloads.contains(role))
        .map(|(role, weight)| (items.role(role), Some(role), weight))
        .chain(consumables.iter().map(|consumable| {
            (
                items.design(&consumable.item),
                None,
                CONSUMABLE_GOODS_WEIGHT,
            )
        }))
        .filter(|(design, role, _)| role.is_some() || market_deals_in(design, civilization.lawful))
        .collect();
    let mut stock: BTreeMap<ItemDesignId, u32> = BTreeMap::new();
    let total: f32 = goods.iter().map(|(_, _, weight)| weight).sum();
    for (design, role, weight) in goods {
        let portion = (budget as f64 * f64::from(weight / total)) as u64;
        let mut units = u32::try_from(portion / u64::from(design.mass_g))
            .expect("a station hold's units fit a u32");
        // A heavy round whose share rounds to nothing is still stocked, so
        // every weapon the civilization fields can rearm here.
        if role.is_some_and(|role| role.category() == ItemCategoryType::Ammo) {
            units = units.max(1);
        }
        if role == Some(ItemRoleType::PdcRound) {
            units = units.max(PDC_OPENING_ROUNDS);
        }
        if units > 0 {
            *stock.entry(design.id.clone()).or_default() += units;
        }
    }
    // The parts of every section the civilization builds, so a ship it
    // fields can be refitted and rebuilt at its stations. `kit` is the sum
    // over every recipe and sets each item's share; `floor` is the most one
    // recipe asks of it, so every listed part can be built once here.
    let mut kit: BTreeMap<&ItemDesignId, u32> = BTreeMap::new();
    let mut floor: BTreeMap<&ItemDesignId, u32> = BTreeMap::new();
    for part in &known {
        for (item, count) in &part.config.base.build.parts {
            if !market_deals_in(items.design(item), civilization.lawful) {
                continue;
            }
            *kit.entry(item).or_default() += count;
            let most = floor.entry(item).or_default();
            *most = (*most).max(*count);
        }
    }
    // The materials and parts the station can make: one unit weighs into
    // the kit's share and one is the floor.
    for recipe in recipes.iter() {
        let item = recipe.output_item();
        let design = items.design(item);
        let made = matches!(
            design.category,
            ItemCategoryType::Material | ItemCategoryType::Parts
        );
        let runs = recipe.site == CraftSiteType::Ship || opened.contains(&recipe.id);
        if made && runs && market_deals_in(design, civilization.lawful) {
            *kit.entry(item).or_default() += 1;
            let most = floor.entry(item).or_default();
            *most = (*most).max(1);
        }
    }
    let kit_g: u64 = kit
        .iter()
        .map(|(item, count)| u64::from(items.design(item).mass_g) * u64::from(*count))
        .sum();
    // Each part item takes its share of the kit's mass, never below one
    // recipe of it: a hold too small for a whole kit still sells one of
    // every part, and the hold check below refuses a hull that cannot.
    // `kit_g` is positive whenever `kit` has an entry: item authoring
    // refuses a massless item, and lint a zero-count or unknown recipe part.
    for (item, count) in kit {
        let share = u32::try_from(budget * u64::from(count) / kit_g)
            .expect("a station hold's units fit a u32");
        *stock.entry(item.clone()).or_default() += share.max(floor[item]);
    }

    let stock = ShipInventoryStock::new(stock);
    let stock_g = stock.mass_g(items);
    if stock_g > hold {
        return Err(StationLayoutConstraintType::StockOverHold {
            stock_g,
            hold_g: hold,
        });
    }
    Ok(StationDesign {
        hull: layout.design.clone(),
        services: SERVICES.to_vec(),
        research: research.into_iter().collect(),
        advancement,
        storage_cap_g: lerp(STORAGE_CAP_G, advancement).round() as u32,
        stock,
        credits: station_start_credits(advancement),
        kept_port: layout.kept_port.clone(),
    })
}

/// The credits a generated station of `advancement` trades with at spawn,
/// and the balance a living one regains up to while it stands frozen
/// (`economy`).
pub(crate) fn station_start_credits(advancement: f32) -> u32 {
    lerp(CREDITS, advancement).round() as u32
}

/// What a frame cell is planned as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FrameType {
    /// Solid structure: a block.
    Solid,
    /// A run: a strut where its only neighbours lie along one axis.
    Line,
    /// A wing or arm: a panel whose sockets lie along `axis` and whose flat
    /// face looks along `normal`. Axes are 0, 1 and 2 for x, y and z.
    Sheet { axis: usize, normal: usize },
}

impl FrameType {
    /// Which of two plans for one cell wins: the sturdier.
    fn rank(self) -> u8 {
        match self {
            Self::Solid => 2,
            Self::Line => 1,
            Self::Sheet { .. } => 0,
        }
    }
}

/// A planned frame, by cell.
#[derive(Default)]
struct Frame(BTreeMap<[i32; 3], FrameType>);

impl Frame {
    /// Plan `cell` as `kind`, unless it is already planned sturdier.
    fn add(&mut self, cell: IVec3, kind: FrameType) {
        let entry = self.0.entry(cell.to_array()).or_insert(kind);
        if kind.rank() > entry.rank() {
            *entry = kind;
        }
    }

    /// Plan every cell from `low` to `high`, both included, as solid.
    fn solid(&mut self, low: IVec3, high: IVec3) {
        for x in low.x..=high.x {
            for y in low.y..=high.y {
                for z in low.z..=high.z {
                    self.add(IVec3::new(x, y, z), FrameType::Solid);
                }
            }
        }
    }

    /// The clearance radius the frame needs with a fitting in any cell beside
    /// it.
    fn reach(&self) -> Meters {
        let reach = self
            .0
            .keys()
            .flat_map(|cell| STEPS.map(|step| IVec3::from_array(*cell) + step))
            .map(|cell| (cell.abs().as_vec3() + Vec3::splat(0.5)).length())
            .fold(0.0, f32::max);
        Meters::from_engine(reach)
    }
}

/// A frame cell's resolved structure part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CellType {
    /// A block. `core` marks a solid frame cell, which takes the main block.
    Block { core: bool },
    /// A strut or, with a `normal`, a panel, its sockets along `axis`.
    Thin { axis: usize, normal: Option<usize> },
}

/// How a structure part stands in a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum StructureType {
    Block,
    Strut,
    Panel,
}

/// How a hull part can stand in a frame, from its sockets and collider: a
/// block is a structural cube, a strut has two sockets on one axis, and a
/// panel is a strut whose collider is under half a cell thick across it.
fn structure_type(part: &ShipPart) -> Option<StructureType> {
    if is_structural_cube(part) {
        return Some(StructureType::Block);
    }
    if part.family != ShipPartFamilyType::Hull {
        return None;
    }
    let oriented = oriented_part(&part.config, Quat::IDENTITY).ok()?;
    if oriented.span != UVec3::ONE || oriented.cells.len() != 1 {
        return None;
    }
    let faces = oriented.cells[0].faces;
    let axis = (0..3).find(|axis| faces[2 * axis] && faces[2 * axis + 1])?;
    if faces.iter().filter(|face| **face).count() != 2 {
        return None;
    }
    let flat = match part.config.base.collider.unwrap_or_default() {
        SectionCollider::Cuboid { size } => {
            let across: Vec<f32> = (0..3)
                .filter(|other| *other != axis)
                .map(|other| size[other])
                .collect();
            across.iter().any(|extent| *extent < 0.5)
        }
        _ => false,
    };
    Some(if flat {
        StructureType::Panel
    } else {
        StructureType::Strut
    })
}

/// The axis a one-cell part's two sockets lie along at its orientation.
fn socket_axis(oriented: &OrientedPart) -> Option<usize> {
    let faces = oriented.cells.first()?.faces;
    (0..3).find(|axis| faces[2 * axis] && faces[2 * axis + 1])
}

/// The axis a part's collider is thinnest along at `rotation`.
fn thin_axis(part: &ShipPart, rotation: Quat) -> usize {
    let size = match part.config.base.collider.unwrap_or_default() {
        SectionCollider::Cuboid { size } => size,
        _ => Vec3::ONE,
    };
    let turned = (rotation * size).abs();
    (0..3)
        .min_by(|a, b| turned[*a].total_cmp(&turned[*b]))
        .expect("three axes")
}

/// One layout attempt.
struct StationDraw<'a> {
    parts: &'a ShipPartSnapshot,
    request: StationLayoutRequest,
    attempt: u32,
}

/// The structure parts one attempt builds with.
struct Structure<'a> {
    /// The block the solid cells take.
    main: &'a ShipPart,
    /// The block the other cells take.
    trim: &'a ShipPart,
    /// The strut, turned to lay its sockets along each axis.
    strut: Option<(&'a ShipPart, [Option<OrientedPart>; 3])>,
    /// The panel, turned for each socket axis and flat face.
    panel: Option<(&'a ShipPart, HashMap<(usize, usize), OrientedPart>)>,
}

impl<'a> StationDraw<'a> {
    /// The draw stream for one aspect of this attempt.
    fn stream(&self, aspect: &[u8]) -> SeedStream {
        SeedStream::new(
            Fnv32::new()
                .write(&self.request.seed.to_le_bytes())
                .write(b"station_layout")
                .write(&self.attempt.to_le_bytes())
                .write(aspect)
                .finish(),
        )
    }

    /// The station parts of `family` that pass `usable`, in the order this
    /// attempt tries them: sources shuffled, each source's parts drawn by
    /// weight, those at or above the request's [`tier_floor`] before the
    /// lower ones.
    fn ranked(
        &self,
        family: ShipPartFamilyType,
        aspect: &[u8],
        usable: impl Fn(&ShipPart) -> bool,
    ) -> Vec<&'a ShipPart> {
        let mut stream = self.stream(aspect);
        let sources: Vec<Vec<&ShipPart>> = self
            .parts
            .station_parts(self.request.civilization, family, self.request.advancement)
            .into_values()
            .map(|parts| {
                parts
                    .into_iter()
                    .filter(|part| usable(part))
                    .collect::<Vec<_>>()
            })
            .filter(|parts| !parts.is_empty())
            .collect();
        let all: Vec<&ShipPart> = sources.iter().flatten().copied().collect();
        let floor = tier_floor(self.request.advancement, &all);
        shuffled(sources, &mut stream)
            .into_iter()
            .flat_map(|parts| {
                let (tier, lower): (Vec<_>, Vec<_>) = weighted(parts, &mut stream)
                    .into_iter()
                    .partition(|part| part.advancement >= floor);
                tier.into_iter().chain(lower)
            })
            .collect()
    }

    /// The structure parts: the two first blocks, a strut where one is
    /// eligible, and a panel where one is eligible from
    /// [`PANEL_ADVANCEMENT`].
    fn structure(&self) -> Result<Structure<'a>, StationLayoutConstraintType> {
        let of = |kind: StructureType, aspect: &[u8]| {
            self.ranked(ShipPartFamilyType::Hull, aspect, |part| {
                structure_type(part) == Some(kind)
            })
        };
        let blocks = of(StructureType::Block, b"block");
        let main = *blocks
            .first()
            .ok_or(StationLayoutConstraintType::NoEligiblePart(
                ShipPartFamilyType::Hull,
            ))?;
        let trim = blocks.get(1).copied().unwrap_or(main);
        let strut = of(StructureType::Strut, b"strut").first().map(|part| {
            let mut turned: [Option<OrientedPart>; 3] = [None, None, None];
            for rotation in cube_rotations() {
                let Ok(oriented) = oriented_part(&part.config, rotation) else {
                    continue;
                };
                if let Some(axis) = socket_axis(&oriented) {
                    turned[axis].get_or_insert(oriented);
                }
            }
            (*part, turned)
        });
        let panels = if self.request.advancement >= PANEL_ADVANCEMENT {
            of(StructureType::Panel, b"panel")
        } else {
            Vec::new()
        };
        let panel = panels.first().map(|part| {
            let mut turned = HashMap::new();
            for rotation in cube_rotations() {
                let Ok(oriented) = oriented_part(&part.config, rotation) else {
                    continue;
                };
                if let Some(axis) = socket_axis(&oriented) {
                    turned
                        .entry((axis, thin_axis(part, rotation)))
                        .or_insert(oriented);
                }
            }
            (*part, turned)
        });
        Ok(Structure {
            main,
            trim,
            strut,
            panel,
        })
    }

    /// Build the station, adding flight computers until they meet its mass's
    /// floor.
    fn layout(&self) -> Result<StationLayout, StationLayoutConstraintType> {
        let structure = self.structure()?;
        let (frame, seats) = self.plan()?;
        let cells = resolve(&frame, &structure);
        let mut controllers = 1;
        loop {
            let layout = self.build(&structure, &cells, &seats, controllers)?;
            let measure = ShipMeasure::of(layout.design.sections.iter().map(|section| {
                &self
                    .parts
                    .parts()
                    .iter()
                    .find(|part| part.id() == section.source.prototype_id())
                    .expect("a built section names a snapshot part")
                    .config
            }));
            let needed = measure.needed_controllers();
            if measure.controllers >= needed {
                self.check(&layout)?;
                return Ok(layout);
            }
            if needed <= controllers {
                return Err(StationLayoutConstraintType::Undercontrolled {
                    controllers: measure.controllers,
                    needed,
                });
            }
            controllers = needed;
        }
    }

    /// The archetype's core frame, shrunk until it fits the advancement's
    /// core ceiling with room for its fittings, with the port arms added.
    /// Returns the frame and each port's cell and exit face, in a seeded
    /// order.
    fn plan(&self) -> Result<(Frame, Vec<(IVec3, usize)>), StationLayoutConstraintType> {
        let advancement = self.request.advancement.clamp(0.0, 1.0);
        let mut frame = self.core()?;
        let extent = frame
            .0
            .keys()
            .map(|[x, _, z]| x.abs().max(z.abs()))
            .max()
            .unwrap_or(0);
        let seats = PortArms::new(advancement, extent).add_to(
            &mut frame,
            station_ports(advancement),
            &mut self.stream(b"arms"),
        );
        Ok((frame, shuffled(seats, &mut self.stream(b"kept_port"))))
    }

    /// The archetype's core frame, shrunk until it fits the advancement's
    /// core ceiling with room for its fittings.
    fn core(&self) -> Result<Frame, StationLayoutConstraintType> {
        let mut stream = self.stream(b"shape");
        let jitter = [stream.unit(), stream.unit(), stream.unit()];
        let wings = self.stream(b"wings");
        let advancement = self.request.advancement.clamp(0.0, 1.0);
        let ceiling = core_ceiling(advancement);
        let (step, steps) = SHRINK;
        let mut scale = 1.0;
        let mut planned = Meters(0.0);
        for _ in 0..steps {
            let frame = match self.request.archetype {
                StationArchetypeType::Ring => ring_frame(advancement, jitter, scale),
                StationArchetypeType::Spire => {
                    spire_frame(advancement, jitter, scale, &mut wings.clone())
                }
                StationArchetypeType::Yard => yard_frame(advancement, jitter, scale),
            };
            planned = frame.reach();
            if planned.0 <= ceiling.0 {
                return Ok(frame);
            }
            scale *= step;
        }
        Err(StationLayoutConstraintType::TooLarge {
            clearance: planned,
            ceiling,
        })
    }

    /// Build the station on `cells` with `controllers` flight computers and a
    /// docking port in each of `seats`, the first the kept port.
    fn build(
        &self,
        structure: &Structure<'a>,
        cells: &BTreeMap<[i32; 3], CellType>,
        seats: &[(IVec3, usize)],
        controllers: usize,
    ) -> Result<StationLayout, StationLayoutConstraintType> {
        let advancement = self.request.advancement.clamp(0.0, 1.0);
        let computers = self.ranked(ShipPartFamilyType::Controller, b"controller", |_| true);
        let computer =
            computers
                .first()
                .copied()
                .ok_or(StationLayoutConstraintType::NoEligiblePart(
                    ShipPartFamilyType::Controller,
                ))?;
        let inline_computer =
            oriented_part(&computer.config, Quat::IDENTITY)
                .ok()
                .filter(|oriented| {
                    oriented.span == UVec3::ONE
                        && oriented.cells.len() == 1
                        && oriented.cells[0].faces == [true; 6]
                        && oriented.origin.abs_diff_eq(Vec3::ZERO, GRID_EPSILON)
                });

        // Flight computers in solid cells, inner cells first, spread apart,
        // never in the block that backs a port.
        let backs: HashSet<IVec3> = seats
            .iter()
            .map(|(cell, face)| *cell - STEPS[*face])
            .collect();
        let mut bridges = Vec::new();
        if inline_computer.is_some() {
            let candidates: Vec<(u32, IVec3)> = cells
                .iter()
                .filter(|(cell, kind)| {
                    matches!(kind, CellType::Block { .. })
                        && !backs.contains(&IVec3::from_array(**cell))
                })
                .map(|(cell, _)| {
                    let cell = IVec3::from_array(*cell);
                    let inner = STEPS
                        .iter()
                        .all(|step| cells.contains_key(&(cell + *step).to_array()));
                    (u32::from(inner), cell)
                })
                .collect();
            let candidates = shuffled(candidates, &mut self.stream(b"bridges"));
            bridges = spread(candidates, controllers);
        }
        let bridge_cells: HashSet<[i32; 3]> = bridges.iter().map(|cell| cell.to_array()).collect();

        let mut grid = Grid::default();
        let block = oriented_part(&structure.main.config, Quat::IDENTITY)
            .expect("a block stands on the grid");
        for (cell, kind) in cells {
            let at = IVec3::from_array(*cell);
            let name = format!("x{}_y{}_z{}", signed(at.x), signed(at.y), signed(at.z));
            if bridge_cells.contains(cell) {
                continue;
            }
            match *kind {
                CellType::Block { core } => {
                    let part = if core { structure.main } else { structure.trim };
                    grid.insert(format!("block_{name}"), part, block.clone(), at, true);
                }
                CellType::Thin { axis, normal } => {
                    let (prefix, part, oriented) =
                        match (normal, &structure.panel, &structure.strut) {
                            (Some(normal), Some((panel, turned)), _) => {
                                ("panel", *panel, turned[&(axis, normal)].clone())
                            }
                            (_, _, Some((strut, turned))) => (
                                "strut",
                                *strut,
                                turned[axis]
                                    .clone()
                                    .expect("a resolved strut axis is turned"),
                            ),
                            _ => unreachable!("a thin cell resolves only to an eligible part"),
                        };
                    grid.insert(format!("{prefix}_{name}"), part, oriented, at, false);
                }
            }
        }
        if let Some(oriented) = &inline_computer {
            for (index, cell) in bridges.iter().enumerate() {
                grid.insert(
                    format!("computer_{index}"),
                    computer,
                    oriented.clone(),
                    *cell,
                    false,
                );
            }
        } else {
            let placed = self.mount(
                &mut grid,
                &computers,
                "computer",
                controllers,
                false,
                b"computer_slot",
                |aims, _| aims.is_none().then_some(1),
                |_| true,
            );
            if placed < controllers {
                return Err(StationLayoutConstraintType::Unplaced {
                    family: ShipPartFamilyType::Controller,
                    placed,
                    wanted: controllers,
                });
            }
        }

        // The docking ports, each at the tip of its arm, backed by the arm's
        // seat block. Each opens only where the largest visitor's corridor
        // into it meets no section, and where that visitor docked at it
        // stands clear of every other port's corridor and docked at any other
        // port clears its own: the largest visitor is the largest hull that
        // docks at any port.
        let ports = seats.len();
        let docks = self.ranked(ShipPartFamilyType::Docking, b"dock", |_| true);
        let visitor = station_visitor(advancement);
        let mut placed: Vec<DesignPort> = Vec::with_capacity(ports);
        for (index, (cell, face)) in seats.iter().enumerate() {
            let id = if index == 0 {
                "dock_kept".to_string()
            } else {
                format!("dock_{index}")
            };
            let Some(port) = self.seat(&mut grid, &docks, id, *cell, *face, &visitor, &placed)
            else {
                return Err(StationLayoutConstraintType::Unplaced {
                    family: ShipPartFamilyType::Docking,
                    placed: placed.len(),
                    wanted: ports,
                });
            };
            placed.push(port);
        }
        let kept_port = "dock_kept".to_string();

        // The turrets, up and down in turn, then out of a side.
        let turrets = station_turrets(advancement);
        let guns = self.ranked(ShipPartFamilyType::Weapon, b"turret", |_| true);
        let placed = self.mount(
            &mut grid,
            &guns,
            "turret",
            turrets,
            false,
            b"turret_slot",
            |aims, index| match (aims?, index % 2) {
                (2, 0) | (3, 1) => Some(2),
                (0 | 1 | 4 | 5, _) => Some(1),
                _ => Some(0),
            },
            |grid| last_keeps_corridors(grid, &visitor),
        );
        if placed < turrets {
            return Err(StationLayoutConstraintType::Unplaced {
                family: ShipPartFamilyType::Weapon,
                placed,
                wanted: turrets,
            });
        }

        let reach = grid
            .filled
            .keys()
            .map(|cell| (cell.abs().as_vec3() + Vec3::splat(0.5)).length())
            .fold(0.0, f32::max);
        let sections = grid
            .placements
            .iter()
            .map(|placement| SpaceshipSectionConfig {
                id: placement.id.clone(),
                position: placement.position(),
                rotation: placement.oriented.rotation,
                source: SectionSource::Prototype {
                    id: placement.part.id().to_string(),
                    patch: default(),
                },
            })
            .collect();
        Ok(StationLayout {
            kept_port,
            design: ShipDesign {
                sections,
                integrity: ShipIntegrityConfig {
                    collapse_threshold: Some(STATION_COLLAPSE_THRESHOLD),
                },
                // The base voice, as a generated ship wears it: an unset cue
                // reads as a mute hull.
                presentation: ShipPresentationConfig {
                    skin: true,
                    style: Some(self.request.archetype.style_id().to_string()),
                    palette: Some(ShipPaletteConfig {
                        id: self.parts.palette(self.request.civilization).clone(),
                        role: PaletteRoleType::Station,
                    }),
                    ..ShipPresentationConfig::base_voice()
                },
            },
            archetype: self.request.archetype,
            clearance: Meters::from_engine(reach),
            ports,
            turrets,
            attempt: self.attempt,
        })
    }

    /// Mount the first of `docks` that fits as `id` in `cell`, exit out of
    /// `face`, backed by a block. It is taken back out unless it blocks no
    /// exit, its DOCK corridor and every other port's for `visitor` stay
    /// clear of the station ([`last_keeps_corridors`]), and `visitor` docked
    /// at it blocks the corridor of none of `placed` nor docked at one of
    /// them blocks its own. Returns the port mounted, `None` when none fits.
    #[expect(
        clippy::too_many_arguments,
        reason = "one seat names the grid, the parts, the id, the cell, the face, the visitor and the ports"
    )]
    fn seat(
        &self,
        grid: &mut Grid<'a>,
        docks: &[&'a ShipPart],
        id: String,
        cell: IVec3,
        face: usize,
        visitor: &PortExtent,
        placed: &[DesignPort],
    ) -> Option<DesignPort> {
        let bounds = grid
            .filled
            .keys()
            .fold((IVec3::MAX, IVec3::MIN), |(low, high), cell| {
                (low.min(*cell), high.max(*cell))
            });
        for part in docks {
            for rotation in cube_rotations() {
                let Ok(oriented) = oriented_part(&part.config, rotation) else {
                    continue;
                };
                if oriented.aims != Some(face) {
                    continue;
                }
                for own in &oriented.cells {
                    let anchor = cell - own.cell.as_ivec3();
                    if !grid.fits(&oriented, anchor)
                        || !grid.backed(&oriented, anchor)
                        || !lane_open(grid, &oriented, anchor, bounds)
                    {
                        continue;
                    }
                    grid.insert(id.clone(), part, oriented.clone(), anchor, false);
                    let index = grid.placements.len() - 1;
                    let last = &grid.placements[index];
                    let port = DesignPort::of(
                        index,
                        last.position(),
                        last.oriented.rotation,
                        &last.part.config,
                    )
                    .expect("a docking part mounts as a port");
                    let apart = placed.iter().all(|other| {
                        !other.blocked_by(&port, visitor) && !port.blocked_by(other, visitor)
                    });
                    if apart && !grid.last_blocks_an_exit() && last_keeps_corridors(grid, visitor) {
                        return Some(port);
                    }
                    grid.pop();
                }
            }
        }
        None
    }

    /// Mount up to `count` of the first of `parts` that fits, each on the
    /// surface where `aim` scores it best and as far from the others as the
    /// surface allows, with every exit lane clear. A `backed` part needs a
    /// block behind its back. `aim` reads a turned part's exit face and how
    /// many are already mounted. `keeps` reads the grid with the part just
    /// mounted last, and a part it refuses is taken back out, as one that
    /// blocks an exit is. Returns how many were mounted: `count`, or 0.
    #[expect(
        clippy::too_many_arguments,
        reason = "one mount call names the slot, the count, the backing and the aim"
    )]
    fn mount(
        &self,
        grid: &mut Grid<'a>,
        parts: &[&'a ShipPart],
        slot: &str,
        count: usize,
        backed: bool,
        aspect: &[u8],
        aim: impl Fn(Option<usize>, usize) -> Option<u32>,
        keeps: impl Fn(&Grid<'a>) -> bool,
    ) -> usize {
        let surface: BTreeSet<[i32; 3]> = grid
            .filled
            .keys()
            .flat_map(|cell| STEPS.map(|step| *cell + step))
            .filter(|cell| !grid.filled.contains_key(cell))
            .map(|cell| cell.to_array())
            .collect();
        let (low, high) = grid
            .filled
            .keys()
            .fold((IVec3::MAX, IVec3::MIN), |(low, high), cell| {
                (low.min(*cell), high.max(*cell))
            });
        for part in parts {
            // One turned copy per distinct footprint and exit.
            let mut variants: Vec<OrientedPart> = Vec::new();
            for rotation in cube_rotations() {
                let Ok(oriented) = oriented_part(&part.config, rotation) else {
                    continue;
                };
                if (0..count).all(|index| aim(oriented.aims, index).is_none()) {
                    continue;
                }
                let same = variants.iter().any(|other| {
                    other.aims == oriented.aims
                        && other.cells == oriented.cells
                        && other.origin.abs_diff_eq(oriented.origin, GRID_EPSILON)
                });
                if !same {
                    variants.push(oriented);
                }
            }
            let mut candidates: Vec<(usize, IVec3)> = Vec::new();
            for (index, oriented) in variants.iter().enumerate() {
                let mut anchors = BTreeSet::new();
                for cell in &surface {
                    for own in &oriented.cells {
                        anchors.insert((IVec3::from_array(*cell) - own.cell.as_ivec3()).to_array());
                    }
                }
                for anchor in anchors {
                    let anchor = IVec3::from_array(anchor);
                    if grid.fits(oriented, anchor)
                        && (!backed || grid.backed(oriented, anchor))
                        && lane_open(grid, oriented, anchor, (low, high))
                    {
                        candidates.push((index, anchor));
                    }
                }
            }
            let mut pool = shuffled(candidates, &mut self.stream(aspect));
            let mut mounted: Vec<IVec3> = Vec::new();
            while mounted.len() < count && !pool.is_empty() {
                let index = mounted.len();
                let best = pool
                    .iter()
                    .enumerate()
                    .filter_map(|(at, (variant, anchor))| {
                        let score = aim(variants[*variant].aims, index)?;
                        let apart = mounted
                            .iter()
                            .map(|other| other.distance_squared(*anchor))
                            .min()
                            .unwrap_or(i32::MAX);
                        Some((score, apart, std::cmp::Reverse(at)))
                    })
                    .max();
                let Some((_, _, std::cmp::Reverse(at))) = best else {
                    break;
                };
                let (variant, anchor) = pool.remove(at);
                let oriented = &variants[variant];
                if !grid.fits(oriented, anchor) || (backed && !grid.backed(oriented, anchor)) {
                    continue;
                }
                grid.insert(
                    format!("{slot}_{index}"),
                    part,
                    oriented.clone(),
                    anchor,
                    false,
                );
                if grid.last_blocks_an_exit() || !keeps(grid) {
                    grid.pop();
                    continue;
                }
                mounted.push(anchor);
            }
            if mounted.len() == count {
                return count;
            }
            for _ in 0..mounted.len() {
                grid.pop();
            }
        }
        0
    }

    /// Every constraint a generated station must hold, in the order they are
    /// checked.
    fn check(&self, layout: &StationLayout) -> Result<(), StationLayoutConstraintType> {
        use StationLayoutConstraintType as Constraint;
        let design = &layout.design;
        let advancement = self.request.advancement;

        let mut ids = HashSet::new();
        for section in &design.sections {
            if !ids.insert(section.id.as_str()) {
                return Err(Constraint::DuplicateSectionId(section.id.clone()));
            }
        }
        let eligible: HashMap<&str, &ShipPart> = [
            ShipPartFamilyType::Hull,
            ShipPartFamilyType::Controller,
            ShipPartFamilyType::Docking,
            ShipPartFamilyType::Weapon,
        ]
        .into_iter()
        .flat_map(|family| {
            self.parts
                .station_parts(self.request.civilization, family, advancement)
                .into_values()
        })
        .flatten()
        .map(|part| (part.id(), part))
        .collect();
        let mut resolved = Vec::with_capacity(design.sections.len());
        for section in &design.sections {
            let part = match &section.source {
                SectionSource::Prototype { id, .. } => eligible.get(id.as_str()),
                SectionSource::Inline(_) => None,
            };
            let Some(part) = part else {
                return Err(Constraint::UnknownPart {
                    section: section.id.clone(),
                    prototype: section.source.prototype_id().to_string(),
                });
            };
            resolved.push(*part);
        }

        // The cells each section fills, and what each presents.
        let mut filled: HashMap<IVec3, (usize, [bool; 6], Option<usize>)> = HashMap::new();
        for (index, (section, part)) in design.sections.iter().zip(&resolved).enumerate() {
            let oriented = oriented_part(&part.config, section.rotation)
                .expect("a snapshot part at a generated rotation stands on the grid");
            let anchor = (section.position - oriented.origin).round().as_ivec3();
            for cell in &oriented.cells {
                let at = anchor + cell.cell.as_ivec3();
                if let Some((other, ..)) = filled.insert(at, (index, cell.faces, cell.exit)) {
                    return Err(Constraint::Overlap {
                        first: design.sections[other].id.clone(),
                        second: section.id.clone(),
                    });
                }
            }
        }
        let mut cells: Vec<_> = filled.iter().collect();
        cells.sort_by_key(|(cell, _)| cell.to_array());
        for (cell, (index, faces, exit)) in &cells {
            for (face, step) in STEPS.iter().enumerate() {
                let Some((other, other_faces, other_exit)) = filled.get(&(**cell + *step)) else {
                    continue;
                };
                if other == index {
                    continue;
                }
                if *exit == Some(face)
                    || *other_exit == Some(face ^ 1)
                    || faces[face] != other_faces[face ^ 1]
                {
                    let (first, second) = ((*index).min(*other), (*index).max(*other));
                    return Err(Constraint::UnmatedContact {
                        first: design.sections[first].id.clone(),
                        second: design.sections[second].id.clone(),
                    });
                }
            }
        }

        let links: Vec<PlacedSectionLinkPoints> = design
            .sections
            .iter()
            .zip(&resolved)
            .map(|(section, part)| PlacedSectionLinkPoints {
                position: section.position,
                rotation: section.rotation,
                link_points: &part.config.base.link_points,
            })
            .collect();
        if let Err(errors) = derive_link_point_graph(&links) {
            return Err(match errors.as_slice() {
                [LinkPointGraphError::Disconnected { components }] => Constraint::Disconnected {
                    components: components.len(),
                },
                _ => Constraint::InvalidSockets,
            });
        }

        let placed: Vec<PlacedPart> = design
            .sections
            .iter()
            .zip(&resolved)
            .map(|(section, part)| placed_part(&part.config, section.position, section.rotation))
            .collect();
        let (structure, _, occupied) = read_structure(&placed);
        let exits = ship_exits(&placed, &occupied);
        if let Some(blocked) = blocked_exits(&structure, &exits).first() {
            let index = occupied
                .iter()
                .position(|cells| cells.contains(&blocked.part))
                .expect("a blocked exit stands in a section's cell");
            return Err(Constraint::BlockedExit(design.sections[index].id.clone()));
        }

        // Fewer ports than the rule asks leave a visitor or the player no
        // berth: refused, never laid out short.
        for (family, wanted) in [
            (ShipPartFamilyType::Docking, station_ports(advancement)),
            (ShipPartFamilyType::Weapon, station_turrets(advancement)),
        ] {
            let placed = resolved.iter().filter(|part| part.family == family).count();
            if placed != wanted {
                return Err(Constraint::Unplaced {
                    family,
                    placed,
                    wanted,
                });
            }
        }

        // Every port holds a ship at once: no visitor docked at one port
        // stands in another port's DOCK corridor. The kept port is one of
        // them.
        let ports: Vec<(&str, DesignPort)> = design
            .sections
            .iter()
            .zip(&resolved)
            .enumerate()
            .filter_map(|(index, (section, part))| {
                DesignPort::of(index, section.position, section.rotation, &part.config)
                    .map(|port| (section.id.as_str(), port))
            })
            .collect();
        if !ports.iter().any(|(id, _)| *id == layout.kept_port) {
            return Err(Constraint::UnknownKeptPort(layout.kept_port.clone()));
        }
        let visitor = station_visitor(advancement);
        let poses: Vec<DesignPort> = ports.iter().map(|(_, port)| *port).collect();
        if let Some((port, berth)) = first_blocked_pair(&poses, &visitor) {
            return Err(Constraint::BlockedPort {
                port: ports[port].0.to_string(),
                berth: ports[berth].0.to_string(),
            });
        }

        // Every port's DOCK corridor, for the largest visitor, clears the
        // station's own hull as it stands, skin plates included: a port in
        // a recess is one some ships cannot dock at.
        let sections: Vec<DesignSection> = design
            .sections
            .iter()
            .zip(&resolved)
            .map(|(section, part)| DesignSection {
                id: section.id.clone(),
                position: section.position,
                rotation: section.rotation,
                config: part.config.clone(),
            })
            .collect();
        if let Some(index) = first_port_into_own_hull(&sections, design.presentation.skin, &visitor)
        {
            return Err(Constraint::PortIntoOwnHull(sections[index].id.clone()));
        }

        let ceiling = station_ceiling(advancement);
        if layout.clearance.0 > ceiling.0 {
            return Err(Constraint::TooLarge {
                clearance: layout.clearance,
                ceiling,
            });
        }
        Ok(())
    }
}

/// The first pair of `ports` that cannot hold a ship each at once: the index
/// of a port and of another port where a hull of `visitor`'s extent, docked,
/// stands in the first one's DOCK corridor.
fn first_blocked_pair(ports: &[DesignPort], visitor: &PortExtent) -> Option<(usize, usize)> {
    ports.iter().enumerate().find_map(|(index, port)| {
        ports
            .iter()
            .enumerate()
            .find(|(other, berth)| *other != index && port.blocked_by(berth, visitor))
            .map(|(other, _)| (index, other))
    })
}

/// The design index of the first docking port of `sections` whose DOCK
/// corridor, for a hull of `visitor`'s extent, meets the design itself: a
/// section, or a skin plate where `skin` says the design wears one.
fn first_port_into_own_hull(
    sections: &[DesignSection],
    skin: bool,
    visitor: &PortExtent,
) -> Option<usize> {
    let envelope = design_envelope(sections, skin, (Vec3::ZERO, Quat::IDENTITY));
    DesignPort::all(sections)
        .into_iter()
        .find(|port| port.meets_own_hull(visitor, &envelope))
        .map(|port| port.index)
}

/// Whether the last placement of `grid` keeps every docking port's DOCK
/// corridor, for a hull of `visitor`'s extent, clear of the station's
/// sections: a port it opens has a corridor no other section stands in, and
/// it stands in no other port's corridor. The skin plates are checked when
/// the layout stands ([`StationLayoutConstraintType::PortIntoOwnHull`]).
fn last_keeps_corridors(grid: &Grid<'_>, visitor: &PortExtent) -> bool {
    let boxes: Vec<PlacedSectionCollider> = grid
        .placements
        .iter()
        .map(|placement| PlacedSectionCollider {
            position: placement.position(),
            rotation: placement.oriented.rotation,
            collider: placement.part.config.base.collider.unwrap_or_default(),
        })
        .collect();
    let last = boxes.len() - 1;
    let room = boxes
        .iter()
        .flat_map(|boxed| box_corners(*boxed))
        .map(Vec3::length)
        .fold(0.0, f32::max);
    let meets = |sweep: &nova_ship::prelude::CorridorSweep, boxed: &PlacedSectionCollider| {
        sweep.meets(
            &boxed.collider.to_collider(),
            boxed.position,
            boxed.rotation,
        )
    };
    grid.placements
        .iter()
        .enumerate()
        .filter_map(|(index, placement)| {
            DesignPort::of(
                index,
                placement.position(),
                placement.oriented.rotation,
                &placement.part.config,
            )
        })
        .all(|port| {
            let Some(sweep) = port.corridor(visitor, (Vec3::ZERO, room)) else {
                return false;
            };
            if port.index == last {
                boxes
                    .iter()
                    .enumerate()
                    .all(|(index, boxed)| index == last || !meets(&sweep, boxed))
            } else {
                !meets(&sweep, &boxes[last])
            }
        })
}

/// Whether nothing filled stands in the lane `oriented` at `anchor` fires or
/// docks down, out to the station's bounds `low` to `high`. A cheap first
/// look; the cladding rule is checked when the part stands.
fn lane_open(
    grid: &Grid<'_>,
    oriented: &OrientedPart,
    anchor: IVec3,
    (low, high): (IVec3, IVec3),
) -> bool {
    let Some(exit) = oriented.aims else {
        return true;
    };
    let step = STEPS[exit];
    oriented.cells.iter().all(|cell| {
        let mut at = anchor + cell.cell.as_ivec3() + step;
        while at.cmpge(low - IVec3::ONE).all() && at.cmple(high + IVec3::ONE).all() {
            if grid.filled.contains_key(&at) {
                return false;
            }
            at += step;
        }
        true
    })
}

/// Up to `count` of `candidates`, scored, taken best score first and then
/// farthest from those already taken. Ties keep the candidates' order.
fn spread(mut pool: Vec<(u32, IVec3)>, count: usize) -> Vec<IVec3> {
    let mut taken: Vec<IVec3> = Vec::with_capacity(count);
    while taken.len() < count && !pool.is_empty() {
        let (at, _) = pool
            .iter()
            .enumerate()
            .map(|(at, (score, cell))| {
                let apart = taken
                    .iter()
                    .map(|other| other.distance_squared(*cell))
                    .min()
                    .unwrap_or(i32::MAX);
                (at, (*score, apart, std::cmp::Reverse(at)))
            })
            .max_by_key(|(_, key)| *key)
            .expect("a candidate is left");
        taken.push(pool.remove(at).1);
    }
    taken
}

/// The structure part every frame cell takes: a solid cell a block, a run a
/// strut where its only neighbours lie along one axis, a sheet a panel. A cell
/// whose part is not eligible takes the next sturdier, and a strut or panel
/// that would press a blind face against a socket, or meet a strut or panel
/// across another axis end to end, becomes a block, until none does.
fn resolve(frame: &Frame, structure: &Structure<'_>) -> BTreeMap<[i32; 3], CellType> {
    let strut = |axis: usize| {
        structure
            .strut
            .as_ref()
            .is_some_and(|(_, turned)| turned[axis].is_some())
    };
    let panel = |axis: usize, normal: usize| {
        structure
            .panel
            .as_ref()
            .is_some_and(|(_, turned)| turned.contains_key(&(axis, normal)))
    };
    let mut cells: BTreeMap<[i32; 3], CellType> = frame
        .0
        .iter()
        .map(|(cell, kind)| {
            let at = IVec3::from_array(*cell);
            let resolved = match *kind {
                FrameType::Solid => CellType::Block { core: true },
                FrameType::Line => {
                    let axes: BTreeSet<usize> = (0..6)
                        .filter(|face| frame.0.contains_key(&(at + STEPS[*face]).to_array()))
                        .map(|face| face / 2)
                        .collect();
                    match axes.iter().collect::<Vec<_>>().as_slice() {
                        [axis] if strut(**axis) => CellType::Thin {
                            axis: **axis,
                            normal: None,
                        },
                        _ => CellType::Block { core: false },
                    }
                }
                FrameType::Sheet { axis, normal } if panel(axis, normal) => CellType::Thin {
                    axis,
                    normal: Some(normal),
                },
                FrameType::Sheet { axis, .. } if strut(axis) => {
                    CellType::Thin { axis, normal: None }
                }
                FrameType::Sheet { .. } => CellType::Block { core: false },
            };
            (*cell, resolved)
        })
        .collect();
    loop {
        let demoted: Vec<[i32; 3]> = cells
            .iter()
            .filter_map(|(cell, kind)| {
                let CellType::Thin { axis, .. } = *kind else {
                    return None;
                };
                let at = IVec3::from_array(*cell);
                let clashes = (0..6).any(|face| {
                    let Some(other) = cells.get(&(at + STEPS[face]).to_array()) else {
                        return false;
                    };
                    let thin_along = |wanted: usize| {
                        matches!(other, CellType::Thin { axis: other_axis, .. } if *other_axis == wanted)
                    };
                    if face / 2 == axis {
                        matches!(other, CellType::Thin { .. }) && !thin_along(axis)
                    } else {
                        !thin_along(axis)
                    }
                });
                clashes.then_some(*cell)
            })
            .collect();
        if demoted.is_empty() {
            return cells;
        }
        for cell in demoted {
            cells.insert(cell, CellType::Block { core: false });
        }
    }
}

/// The cells of a ring of `radius` round the origin in the XZ plane, every
/// step face to face.
fn ring_cells(radius: i32) -> BTreeSet<[i32; 3]> {
    let mut cells = BTreeSet::new();
    let steps = (radius * 16).max(64);
    let mut last: Option<IVec3> = None;
    for index in 0..=steps {
        let angle = index as f32 / steps as f32 * TAU;
        let at = IVec3::new(
            (radius as f32 * angle.cos()).round() as i32,
            0,
            (radius as f32 * angle.sin()).round() as i32,
        );
        if let Some(last) = last {
            if last.x != at.x && last.z != at.z {
                cells.insert([at.x, 0, last.z]);
            }
        }
        cells.insert(at.to_array());
        last = Some(at);
    }
    cells
}

/// The ring: a solid hub, one ring at advancement 0 to three at 1 inside the
/// ceiling, the outer one solid where it runs flat on a level face, four axis
/// spokes and, from advancement 0.5, four stepped diagonal spokes.
fn ring_frame(advancement: f32, jitter: [f32; 3], scale: f32) -> Frame {
    let mut frame = Frame::default();
    let hub = 1 + (2.0 * advancement).round() as i32;
    let rings = 1 + (2.0 * advancement).round() as i32;
    let room = core_ceiling(advancement).to_engine() - 2.0;
    let outer = ((room * (0.8 + 0.2 * jitter[0]) * scale).floor() as i32).max(hub + 3);
    frame.solid(IVec3::splat(-hub), IVec3::splat(hub));
    let gap = (outer - hub - 2) as f32 / rings as f32;
    for ring in 0..rings {
        let radius = outer - (ring as f32 * gap).round() as i32;
        for cell in ring_cells(radius) {
            // The outer rim's flat run on each level face is solid: a strut
            // backs no port, and a port seated inside a strut rim has the
            // rim standing in its DOCK corridor.
            let seat = ring == 0 && (cell[0].abs() == radius || cell[2].abs() == radius);
            let kind = if seat {
                FrameType::Solid
            } else {
                FrameType::Line
            };
            frame.add(IVec3::from_array(cell), kind);
        }
    }
    for out in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
        for step in hub + 1..outer {
            frame.add(out * step, FrameType::Line);
        }
    }
    if advancement >= 0.5 {
        for (sx, sz) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let (mut x, mut z) = (hub, hub);
            while ((x * x + z * z) as f32).sqrt() < outer as f32 - 0.5 {
                if x <= z {
                    x += 1;
                } else {
                    z += 1;
                }
                frame.add(IVec3::new(sx * x, 0, sz * z), FrameType::Solid);
            }
        }
    }
    frame
}

/// The spire: two decks 3 by 3 at advancement 0 to five decks 7 by 7 at 1,
/// stacked on corner and centre columns, with three to nine wings off the
/// decks' flanks.
fn spire_frame(advancement: f32, jitter: [f32; 3], scale: f32, stream: &mut SeedStream) -> Frame {
    let mut frame = Frame::default();
    let decks = 2 + (3.0 * advancement).round() as i32;
    let half = 1 + (2.0 * advancement).round() as i32;
    let thick = 2 + advancement.round() as i32;
    let gap =
        (((2.0 + 4.0 * advancement) * (0.75 + 0.5 * jitter[0]) * scale).round() as i32).max(1);
    let wings = 3 + (6.0 * advancement).round() as usize;
    let rows = (1 + (2.0 * advancement * jitter[1]).round() as i32).min(2 * half + 1);
    let length =
        (((3.0 + 4.0 * advancement) * (0.8 + 0.4 * jitter[2]) * scale).round() as i32).max(1);
    let height = decks * thick + (decks - 1) * gap;
    let bottom = -height / 2;
    let mut slots = Vec::new();
    for deck in 0..decks {
        let base = bottom + deck * (thick + gap);
        frame.solid(
            IVec3::new(-half, base, -half),
            IVec3::new(half, base + thick - 1, half),
        );
        if deck + 1 < decks {
            for y in base + thick..base + thick + gap {
                for (x, z) in [
                    (half, half),
                    (half, -half),
                    (-half, half),
                    (-half, -half),
                    (0, 0),
                ] {
                    frame.add(IVec3::new(x, y, z), FrameType::Line);
                }
            }
        }
        for side in [1, -1] {
            slots.push((base + thick / 2, side));
        }
    }
    for (y, side) in shuffled(slots, stream).into_iter().take(wings) {
        for row in 0..rows {
            let z = row - (rows - 1) / 2;
            for x in half + 1..=half + 2 {
                frame.add(IVec3::new(side * x, y, z), FrameType::Line);
            }
            for x in half + 3..half + 3 + length {
                frame.add(
                    IVec3::new(side * x, y, z),
                    FrameType::Sheet { axis: 0, normal: 1 },
                );
            }
        }
    }
    frame
}

/// The yard: a spine 12 cells long at advancement 0 to 40 at 1 between two
/// end blocks round a solid core, with two to six ribs whose arms reach out
/// either side.
fn yard_frame(advancement: f32, jitter: [f32; 3], scale: f32) -> Frame {
    let mut frame = Frame::default();
    let length =
        (((12.0 + 28.0 * advancement) * (0.85 + 0.15 * jitter[0]) * scale).round() as i32).max(8);
    let rows = 2 + (4.0 * advancement).round() as i32;
    let arm = (((3.0 + 5.0 * advancement) * (0.8 + 0.4 * jitter[1]) * scale).round() as i32).max(1);
    let half = length / 2;
    for z in -half..=half {
        frame.add(IVec3::new(0, 0, z), FrameType::Line);
    }
    frame.solid(IVec3::splat(-1), IVec3::splat(1));
    for sign in [1, -1] {
        let (near, far) = (sign * (half + 1), sign * (half + 2));
        frame.solid(
            IVec3::new(-1, -1, near.min(far)),
            IVec3::new(1, 1, near.max(far)),
        );
    }
    // Ribs from three cells off the core to two short of the end blocks,
    // either side in turn, never beside one another.
    let per_side = (rows + 1) / 2;
    let span = (half - 2 - 3).max(0);
    let pitch = if per_side > 1 {
        span / (per_side - 1)
    } else {
        0
    };
    let offset = (jitter[2] * 2.0) as i32;
    for rib in 0..rows {
        let sign = if rib % 2 == 0 { 1 } else { -1 };
        let index = rib / 2;
        if per_side > 1 && pitch < 2 && index > 0 {
            continue;
        }
        let z = sign * (3 + index * pitch + if per_side > 1 { 0 } else { offset }).min(half - 2);
        frame.add(IVec3::new(0, 0, z), FrameType::Solid);
        for x in 1..=arm {
            for side in [1, -1] {
                frame.add(
                    IVec3::new(side * x, 0, z),
                    FrameType::Sheet { axis: 0, normal: 1 },
                );
            }
        }
    }
    frame
}

#[cfg(test)]
mod tests {
    use nova_gameplay::prelude::{GameResearchTree, ResearchNodeDesign};
    use nova_ship::prelude::{
        BaseSectionConfig, HullSectionConfig, LinkPoint, LinkPointSkinType, SectionConfig,
    };

    use super::*;
    use crate::{ship_layout::fixture, ship_parts::ShipPartPack};

    /// A one-cell hull part open from `advancement` with a socket on the
    /// centre of each of `faces`.
    fn frame_part(
        id: &str,
        health: f32,
        advancement: f32,
        faces: &[Vec3],
        collider: Vec3,
    ) -> SectionConfig {
        SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                health,
                advancement,
                draw_weight: 1.0,
                collider: Some(SectionCollider::Cuboid { size: collider }),
                link_points: faces
                    .iter()
                    .enumerate()
                    .map(|(index, face)| LinkPoint {
                        id: format!("link_{index}"),
                        position: *face * 0.5,
                        normal: *face,
                        skin: LinkPointSkinType::Bare,
                    })
                    .collect(),
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        }
    }

    /// The ship fixture plus a frame pack with a strut and a panel. As in
    /// the base parts, the strut opens above advancement 0 and the panel
    /// only at 0.5, so advancement 0 builds blocks only.
    fn snapshot() -> ShipPartSnapshot {
        snapshot_with(Vec::new())
    }

    /// [`snapshot`] with `nodes` added to the fixture research tree.
    fn snapshot_with(nodes: Vec<ResearchNodeDesign>) -> ShipPartSnapshot {
        let mut packs = fixture::packs();
        packs.push(ShipPartPack {
            id: "frame".to_string(),
            dependencies: vec!["base".to_string()],
            sections: vec![
                frame_part("strut", 150.0, 0.15, &[Vec3::Z, Vec3::NEG_Z], Vec3::ONE),
                frame_part(
                    "panel",
                    50.0,
                    0.5,
                    &[Vec3::X, Vec3::NEG_X],
                    Vec3::new(1.0, 0.1, 1.0),
                ),
            ],
        });
        let tree = crate::ship_layout::fixture::research_tree(&packs);
        let research = GameResearchTree::new(tree.iter().cloned().chain(nodes));
        ShipPartSnapshot::build(&packs, &crate::ship_layout::fixture::palettes(), &research)
            .expect("the station fixture builds")
    }

    fn request(
        seed: u32,
        archetype: StationArchetypeType,
        advancement: f32,
    ) -> StationLayoutRequest {
        request_of(
            CivilizationId {
                world_seed: 7,
                node: [1, -2, 0],
            },
            seed,
            archetype,
            advancement,
        )
    }

    fn request_of(
        civilization: CivilizationId,
        seed: u32,
        archetype: StationArchetypeType,
        advancement: f32,
    ) -> StationLayoutRequest {
        StationLayoutRequest {
            seed,
            civilization,
            archetype,
            advancement,
        }
    }

    const ADVANCEMENTS: [f32; 5] = [0.0, 0.25, 0.5, 0.75, 1.0];

    /// A generated ship and its wreck wear their role's style in their
    /// civilization's palette, at the role's finish, and a station wears its
    /// archetype's style in the same palette at the station finish. Two
    /// neighbouring civilizations dress the same request in different
    /// palettes.
    #[test]
    fn a_generated_ship_its_wreck_and_its_station_wear_their_civilizations_palette() {
        use nova_gameplay::prelude::{ShipRoleType, ShipSizeType};
        use nova_ship::prelude::{PaletteRoleType, ShipPaletteConfig};

        use crate::{
            role_style_id,
            ship_layout::{
                generate_ship, generate_wreck, ShipLayoutRequest, ShipMiningType,
                ShipSpareDriveType,
            },
        };

        let parts = snapshot();
        let civilizations = [[1, -2, 0], [2, -2, 0]].map(|node| CivilizationId {
            world_seed: 7,
            node,
        });
        assert_ne!(
            parts.palette(civilizations[0]),
            parts.palette(civilizations[1]),
            "neighbours share a palette"
        );
        for civilization in civilizations {
            let palette = parts.palette(civilization).clone();
            for role in ShipRoleType::ALL {
                let request = ShipLayoutRequest {
                    seed: 1,
                    civilization,
                    role,
                    advancement: 1.0,
                    size: ShipSizeType::Advancement,
                    spare_drive: ShipSpareDriveType::Without,
                    mining: ShipMiningType::Drawn,
                };
                let intact = generate_ship(&parts, request).expect("the ship generates");
                let wreck = generate_wreck(&parts, request).expect("the wreck generates");
                for (condition, layout) in [("intact", intact), ("wrecked", wreck)] {
                    let presentation = &layout.design.presentation;
                    assert!(presentation.skin, "{role:?} {condition} stands bare");
                    assert_eq!(
                        presentation.style.as_deref(),
                        Some(role_style_id(role)),
                        "{role:?} {condition} wears the wrong style"
                    );
                    assert_eq!(
                        presentation.palette,
                        Some(ShipPaletteConfig {
                            id: palette.clone(),
                            role: role.into(),
                        }),
                        "{role:?} {condition} wears the wrong palette"
                    );
                }
            }
            let archetype = StationArchetypeType::ALL[0];
            let station = generate_station(&parts, request_of(civilization, 3, archetype, 0.5))
                .expect("the station generates");
            let presentation = &station.design.presentation;
            assert_eq!(presentation.style.as_deref(), Some(archetype.style_id()));
            assert_eq!(
                presentation.palette,
                Some(ShipPaletteConfig {
                    id: palette,
                    role: PaletteRoleType::Station,
                }),
                "the station wears the wrong palette"
            );
        }
    }

    /// No station stands a panel below advancement 0.5, even with a panel
    /// part open from advancement 0, and from 0.5 the spire's wings and the
    /// yard's arms are panels.
    #[test]
    fn a_station_stands_panels_from_mid_advancement_only() {
        let mut packs = fixture::packs();
        packs.push(ShipPartPack {
            id: "frame".to_string(),
            dependencies: vec!["base".to_string()],
            sections: vec![
                frame_part("strut", 150.0, 0.15, &[Vec3::Z, Vec3::NEG_Z], Vec3::ONE),
                // Open from advancement 0, so the advancement rule alone
                // keeps it off a low station.
                frame_part(
                    "panel",
                    10.0,
                    0.0,
                    &[Vec3::X, Vec3::NEG_X],
                    Vec3::new(1.0, 0.1, 1.0),
                ),
            ],
        });
        let parts = ShipPartSnapshot::build(
            &packs,
            &crate::ship_layout::fixture::palettes(),
            &crate::ship_layout::fixture::research_tree(&packs),
        )
        .expect("the panel fixture builds");
        assert!(parts
            .parts()
            .iter()
            .any(|part| part.id() == "panel" && part.advancement == 0.0));
        let civilization = fixture::knowing(&parts, &["cube", "strut", "panel"]);
        for archetype in StationArchetypeType::ALL {
            for advancement in [0.0, 0.25, 0.45, 0.5, 0.75, 1.0] {
                let mut panels = 0;
                for seed in 0..8 {
                    let request = request_of(civilization, seed, archetype, advancement);
                    let station = generate_station(&parts, request).unwrap_or_else(|failure| {
                        panic!("{archetype} a {advancement} seed {seed}: {failure}")
                    });
                    panels += station
                        .design
                        .sections
                        .iter()
                        .filter(|section| section.source.prototype_id() == "panel")
                        .count();
                }
                let context = format!("{archetype} a {advancement}: {panels} panels");
                if advancement < 0.5 {
                    assert_eq!(panels, 0, "{context}");
                } else if archetype != StationArchetypeType::Ring {
                    assert!(panels > 0, "{context}");
                }
            }
        }
    }

    /// A station's parts stock is the recipe parts of every section its
    /// civilization builds, not only of its own sections: a known drive's
    /// bell is stocked though no station mounts a drive, and an unknown
    /// drive's part is not.
    #[test]
    fn a_station_stocks_the_recipe_parts_of_every_section_its_civilization_builds() {
        use nova_gameplay::prelude::{BuildRecipe, ItemCategoryType, ItemDesign, ItemMarketType};

        use crate::civilizations::CivilizationStatusType;

        let mut packs = fixture::packs();
        let recipe = |parts: &[(&str, u32)]| BuildRecipe {
            credits: 10,
            parts: parts
                .iter()
                .map(|&(item, count)| (ItemDesignId::from(item), count))
                .collect(),
            strip_yield: 0.5,
            strip_keep: None,
        };
        for section in &mut packs[0].sections {
            section.base.build = match section.base.id.as_str() {
                "cube" | "heavy_cube" => recipe(&[("Panel", 2)]),
                "small_drive" => recipe(&[("Nozzle", 1)]),
                "wide_drive" => recipe(&[("WideBell", 4)]),
                _ => recipe(&[("Frame", 1)]),
            };
        }
        let parts = ShipPartSnapshot::build(
            &packs,
            &crate::ship_layout::fixture::palettes(),
            &crate::ship_layout::fixture::research_tree(&packs),
        )
        .expect("the recipe fixture builds");
        // The fixture turret is unlimited, so no known weapon reloads and the
        // station stocks no ammunition.
        let goods = [
            ItemRoleType::HullPlate,
            ItemRoleType::Medkit,
            ItemRoleType::Rations,
            ItemRoleType::SalvagedParts,
        ];
        let items = GameItems::new(
            goods
                .iter()
                .map(|role| (role.id(), ItemCategoryType::Raw))
                .chain(
                    ["Panel", "Nozzle", "WideBell", "Frame"]
                        .into_iter()
                        .map(|id| (id, ItemCategoryType::Parts)),
                )
                .map(|(id, category)| ItemDesign {
                    id: id.into(),
                    name: id.to_string(),
                    about: String::new(),
                    category,
                    mass_g: 1_000,
                    market: ItemMarketType::Traded {
                        lot: 1,
                        ask_cr: 10,
                        bid_cr: 5,
                    },
                }),
        );
        // A civilization that knows the small drive but not the wide one.
        let civilization = (0..256)
            .map(|node| CivilizationId {
                world_seed: 7,
                node: [node, 0, 0],
            })
            .find(|civilization| {
                let known: Vec<&str> = parts
                    .known(*civilization, 1.0)
                    .into_iter()
                    .map(|part| part.id())
                    .collect();
                known.contains(&"small_drive") && !known.contains(&"wide_drive")
            })
            .expect("a civilization knows the small drive alone");
        let living = Civilization {
            id: civilization,
            centroid: nova_events::prelude::Meters3::new(0.0, 0.0, 0.0),
            status: CivilizationStatusType::Living,
            advancement: 1.0,
            role_preference: [1.0; 4],
            stance: nova_gameplay::prelude::StanceType::Neutral,
            lawful: false,
        };
        let request = request_of(civilization, 1, StationArchetypeType::Ring, 1.0);
        let layout = generate_station(&parts, request).expect("the station generates");
        let station = generated_station(
            &parts,
            &items,
            &GameConsumables::default(),
            &GameRecipes::default(),
            &layout,
            &living,
        )
        .expect("the stock fits the hold");
        let stocked: BTreeSet<&str> = station
            .stock
            .stacks()
            .map(|(item, _)| item.as_str())
            .collect();
        for role in goods {
            assert!(
                stocked.contains(role.id()),
                "{role:?} is stocked: {stocked:?}"
            );
        }
        assert!(stocked.contains("Nozzle"), "{stocked:?}");
        assert!(!stocked.contains("WideBell"), "{stocked:?}");
    }

    /// A station stocks at least the most any one known recipe asks of each
    /// part item, whatever its share of the kit rounds to: a 100 m station's
    /// share of a heavy drive bell is nothing, and it still sells the three a
    /// drive needs, so every part it lists can be built once from its stock.
    #[test]
    fn a_station_stocks_one_recipe_of_every_part_whatever_its_share_rounds_to() {
        use nova_gameplay::prelude::{BuildRecipe, ItemCategoryType, ItemDesign, ItemMarketType};

        use crate::civilizations::CivilizationStatusType;

        let mut packs = fixture::packs();
        let recipe = |parts: &[(&str, u32)]| BuildRecipe {
            credits: 10,
            parts: parts
                .iter()
                .map(|&(item, count)| (ItemDesignId::from(item), count))
                .collect(),
            strip_yield: 0.5,
            strip_keep: None,
        };
        for section in &mut packs[0].sections {
            section.base.build = match section.base.id.as_str() {
                "cube" | "heavy_cube" => recipe(&[("Panel", 2)]),
                "small_drive" | "wide_drive" => recipe(&[("Nozzle", 3)]),
                _ => recipe(&[("Frame", 1)]),
            };
        }
        let parts = ShipPartSnapshot::build(
            &packs,
            &crate::ship_layout::fixture::palettes(),
            &crate::ship_layout::fixture::research_tree(&packs),
        )
        .expect("the recipe fixture builds");
        let goods = [
            ItemRoleType::HullPlate,
            ItemRoleType::Medkit,
            ItemRoleType::Rations,
            ItemRoleType::SalvagedParts,
        ];
        // Three bells are 1.5 t of a 1.505 t kit; the parts budget is 2 kg
        // per hull cell at advancement 0, so under 250 hull cells the bell's
        // share rounds to nothing, and from 16 cells up the floor and the
        // goods fit the hold.
        let items = GameItems::new(
            goods
                .iter()
                .map(|role| (role.id(), ItemCategoryType::Raw, 1_000))
                .chain([
                    ("Panel", ItemCategoryType::Parts, 1_000),
                    ("Frame", ItemCategoryType::Parts, 1_000),
                    ("Nozzle", ItemCategoryType::Parts, 500_000),
                ])
                .map(|(id, category, mass_g)| ItemDesign {
                    id: id.into(),
                    name: id.to_string(),
                    about: String::new(),
                    category,
                    mass_g,
                    market: ItemMarketType::Traded {
                        lot: 1,
                        ask_cr: 10,
                        bid_cr: 5,
                    },
                }),
        );
        let request = request(1, StationArchetypeType::Ring, 0.0);
        let living = Civilization {
            id: request.civilization,
            centroid: nova_events::prelude::Meters3::new(0.0, 0.0, 0.0),
            status: CivilizationStatusType::Living,
            advancement: 0.0,
            role_preference: [1.0; 4],
            stance: nova_gameplay::prelude::StanceType::Neutral,
            lawful: false,
        };
        let layout = generate_station(&parts, request).expect("the station generates");
        let hulls = layout
            .design
            .sections
            .iter()
            .filter(|section| {
                matches!(
                    parts
                        .parts()
                        .iter()
                        .find(|part| part.id() == section.source.prototype_id())
                        .expect("a generated section names a part")
                        .config
                        .kind,
                    SectionKind::Hull(_)
                )
            })
            .count() as u64;
        assert!(
            (16..250).contains(&hulls),
            "the fixture's arithmetic holds for 16 to 249 hull cells, not {hulls}"
        );

        let station = generated_station(
            &parts,
            &items,
            &GameConsumables::default(),
            &GameRecipes::default(),
            &layout,
            &living,
        )
        .expect("the stock fits the hold");

        let stock: BTreeMap<&str, u32> = station
            .stock
            .stacks()
            .map(|(item, count)| (item.as_str(), count))
            .collect();
        assert_eq!(
            stock.get("Nozzle"),
            Some(&3),
            "the share rounds to nothing, the floor is one drive: {stock:?}"
        );
        for part in parts.known(request.civilization, 0.0) {
            for (item, count) in &part.config.base.build.parts {
                assert!(
                    stock
                        .get(item.as_str())
                        .is_some_and(|stocked| stocked >= count),
                    "'{}' asks {count} {item}, stocked {stock:?}",
                    part.id()
                );
            }
        }
        assert!(
            station.stock.mass_g(&items) <= hulls * u64::from(HULL_SECTION_CARGO_G),
            "{} g in a {hulls}-hull hold",
            station.stock.mass_g(&items)
        );
    }

    /// A lawful civilization's station stocks no contraband recipe part,
    /// and every other part of the same recipes; a civilization that is not
    /// lawful stocks the contraband part too.
    #[test]
    fn a_lawful_station_stocks_no_contraband_recipe_part() {
        use nova_gameplay::prelude::{BuildRecipe, ItemDesign, ItemMarketType};

        use crate::civilizations::CivilizationStatusType;

        let mut packs = fixture::packs();
        for section in &mut packs[0].sections {
            section.base.build = BuildRecipe {
                credits: 10,
                parts: [("Panel", 2), ("UnmarkedCores", 1)]
                    .into_iter()
                    .map(|(item, count)| (ItemDesignId::from(item), count))
                    .collect(),
                strip_yield: 0.5,
                strip_keep: None,
            };
        }
        let parts = ShipPartSnapshot::build(
            &packs,
            &crate::ship_layout::fixture::palettes(),
            &crate::ship_layout::fixture::research_tree(&packs),
        )
        .expect("the recipe fixture builds");
        let items = GameItems::new(
            [
                ItemRoleType::HullPlate,
                ItemRoleType::Medkit,
                ItemRoleType::Rations,
                ItemRoleType::SalvagedParts,
            ]
            .iter()
            .map(|role| (role.id(), ItemCategoryType::Raw))
            .chain([
                ("Panel", ItemCategoryType::Parts),
                ("UnmarkedCores", ItemCategoryType::Contraband),
            ])
            .map(|(id, category)| ItemDesign {
                id: id.into(),
                name: id.to_string(),
                about: String::new(),
                category,
                mass_g: 1_000,
                market: ItemMarketType::Traded {
                    lot: 1,
                    ask_cr: 10,
                    bid_cr: 5,
                },
            }),
        );
        let request = request(1, StationArchetypeType::Ring, 1.0);
        let layout = generate_station(&parts, request).expect("the station generates");
        let stocked = |lawful: bool| {
            let civilization = Civilization {
                id: request.civilization,
                centroid: nova_events::prelude::Meters3::new(0.0, 0.0, 0.0),
                status: CivilizationStatusType::Living,
                advancement: 1.0,
                role_preference: [1.0; 4],
                stance: nova_gameplay::prelude::StanceType::Neutral,
                lawful,
            };
            let station = generated_station(
                &parts,
                &items,
                &GameConsumables::default(),
                &GameRecipes::default(),
                &layout,
                &civilization,
            )
            .expect("the stock fits the hold");
            let count = |item: &str| {
                station
                    .stock
                    .stacks()
                    .find(|(stocked, _)| stocked.as_str() == item)
                    .map_or(0, |(_, count)| count)
            };
            (count("Panel") > 0, count("UnmarkedCores") > 0)
        };

        assert_eq!(stocked(true), (true, false));
        assert_eq!(stocked(false), (true, true));
    }

    /// A known weapon's ammunition is stocked at one unit even where its share
    /// rounds to nothing, so a round heavier than the whole hold fails the
    /// station with the stock and the hold it overfills.
    #[test]
    fn a_station_whose_ammunition_outweighs_its_hold_fails_with_stock_over_hold() {
        use nova_gameplay::prelude::{ItemDesign, ItemMarketType};
        use nova_ship::prelude::{AmmoCapacity, ReloadConfig, SectionReloadConfig};

        use crate::civilizations::CivilizationStatusType;

        let mut packs = fixture::packs();
        for section in packs.iter_mut().flat_map(|pack| &mut pack.sections) {
            if let SectionKind::Turret(turret) = &mut section.kind {
                turret.ammunition = AmmoCapacity::Limited(10);
                turret.reload = ReloadConfig::Batch(SectionReloadConfig {
                    delay: 1.0,
                    amount: 1,
                });
            }
        }
        let parts = ShipPartSnapshot::build(
            &packs,
            &crate::ship_layout::fixture::palettes(),
            &crate::ship_layout::fixture::research_tree(&packs),
        )
        .expect("the reloading fixture builds");
        let items = GameItems::new(GOODS.map(|(role, _)| ItemDesign {
            id: role.id().into(),
            name: role.id().to_string(),
            about: String::new(),
            category: role.category(),
            mass_g: if role == ItemRoleType::PdcRound {
                u32::MAX
            } else {
                1_000
            },
            market: ItemMarketType::Traded {
                lot: 1,
                ask_cr: 10,
                bid_cr: 5,
            },
        }));
        let request = request(1, StationArchetypeType::Ring, 0.0);
        let living = Civilization {
            id: request.civilization,
            centroid: nova_events::prelude::Meters3::new(0.0, 0.0, 0.0),
            status: CivilizationStatusType::Living,
            advancement: 0.0,
            role_preference: [1.0; 4],
            stance: nova_gameplay::prelude::StanceType::Neutral,
            lawful: false,
        };
        let layout = generate_station(&parts, request).expect("the station generates");

        let failure = generated_station(
            &parts,
            &items,
            &GameConsumables::default(),
            &GameRecipes::default(),
            &layout,
            &living,
        )
        .expect_err("one PDC round outweighs the hold");

        let StationLayoutConstraintType::StockOverHold { stock_g, hold_g } = failure else {
            panic!("{failure}");
        };
        assert!(
            stock_g >= u64::from(u32::MAX) && stock_g > hold_g,
            "{stock_g} g against {hold_g} g"
        );
    }

    /// A station whose civilization fields a PDC opens with at least
    /// [`PDC_OPENING_ROUNDS`] rounds, however small its share, and the floor
    /// takes nothing from the other goods: they match a station whose PDC
    /// share passes the floor on its own. A buyer who empties its PDC stack
    /// finds the floor again after a thaw of one full recovery.
    #[test]
    fn a_station_that_stocks_pdc_rounds_opens_with_the_floor_and_restocks_to_it() {
        use nova_gameplay::prelude::{
            restocked_count, ClusterType, ItemDesign, ItemMarketType, RestockRule,
        };
        use nova_ship::prelude::{AmmoCapacity, ReloadConfig, SectionReloadConfig};

        use crate::civilizations::CivilizationStatusType;

        let mut packs = fixture::packs();
        for section in packs.iter_mut().flat_map(|pack| &mut pack.sections) {
            if let SectionKind::Turret(turret) = &mut section.kind {
                turret.ammunition = AmmoCapacity::Limited(10);
                turret.reload = ReloadConfig::Batch(SectionReloadConfig {
                    delay: 1.0,
                    amount: 1,
                });
            }
        }
        let parts = ShipPartSnapshot::build(
            &packs,
            &crate::ship_layout::fixture::palettes(),
            &crate::ship_layout::fixture::research_tree(&packs),
        )
        .expect("the reloading fixture builds");
        let items = |round_g: u32| {
            GameItems::new(GOODS.map(|(role, _)| ItemDesign {
                id: role.id().into(),
                name: role.id().to_string(),
                about: String::new(),
                category: role.category(),
                mass_g: if role == ItemRoleType::PdcRound {
                    round_g
                } else {
                    1_000
                },
                market: ItemMarketType::Traded {
                    lot: 1,
                    ask_cr: 10,
                    bid_cr: 5,
                },
            }))
        };
        let request = request(1, StationArchetypeType::Ring, 1.0);
        let living = Civilization {
            id: request.civilization,
            centroid: nova_events::prelude::Meters3::new(0.0, 0.0, 0.0),
            status: CivilizationStatusType::Living,
            advancement: 1.0,
            role_preference: [1.0; 4],
            stance: nova_gameplay::prelude::StanceType::Neutral,
            lawful: false,
        };
        let layout = generate_station(&parts, request).expect("the station generates");
        let stock = |round_g| {
            let items = items(round_g);
            let station = generated_station(
                &parts,
                &items,
                &GameConsumables::default(),
                &GameRecipes::default(),
                &layout,
                &living,
            )
            .expect("the stock fits");
            let stacks: BTreeMap<String, u32> = station
                .stock
                .stacks()
                .map(|(item, count)| (item.to_string(), count))
                .collect();
            (stacks, station.stock.mass_g(&items))
        };
        let round = ItemRoleType::PdcRound.id();

        let (heavy, heavy_g) = stock(1_000);
        let (light, _) = stock(1);
        assert_eq!(heavy[round], PDC_OPENING_ROUNDS, "{heavy:?}");
        let station = generated_station(
            &parts,
            &items(1_000),
            &GameConsumables::default(),
            &GameRecipes::default(),
            &layout,
            &living,
        )
        .expect("the stock fits");
        let market =
            crate::sector_ships::trader_market(ClusterType::RockOnly, &living, &station.stock);
        let rule = RestockRule {
            recovery_seconds: 100.0,
        };
        let target = market.target[&ItemDesignId::from(round)];
        assert!(target >= PDC_OPENING_ROUNDS, "target {target}");
        assert!(
            restocked_count(0, target, f64::from(rule.recovery_seconds), rule)
                >= PDC_OPENING_ROUNDS,
            "a bought-out station restocks to the floor"
        );
        assert!(light[round] > PDC_OPENING_ROUNDS, "{light:?}");
        let others = |stacks: &BTreeMap<String, u32>| {
            let mut stacks = stacks.clone();
            stacks.remove(round);
            stacks
        };
        assert_eq!(others(&heavy), others(&light));
        assert!(heavy_g >= u64::from(PDC_OPENING_ROUNDS) * 1_000);
    }

    /// A living generated station of `advancement` built from the fixture
    /// snapshot, its goods and `extra` items at 1 kg, with `recipes`.
    fn tier_station(
        parts: &ShipPartSnapshot,
        advancement: f32,
        extra: &[(&str, ItemCategoryType)],
        recipes: &GameRecipes,
    ) -> StationDesign {
        use nova_gameplay::prelude::{ItemDesign, ItemMarketType};

        use crate::civilizations::CivilizationStatusType;

        let items = GameItems::new(
            GOODS
                .map(|(role, _)| (role.id(), role.category()))
                .into_iter()
                .chain(extra.iter().copied())
                .map(|(id, category)| ItemDesign {
                    id: id.into(),
                    name: id.to_string(),
                    about: String::new(),
                    category,
                    mass_g: 1_000,
                    market: ItemMarketType::Traded {
                        lot: 1,
                        ask_cr: 10,
                        bid_cr: 5,
                    },
                }),
        );
        let request = request(1, StationArchetypeType::Ring, advancement);
        let living = Civilization {
            id: request.civilization,
            centroid: nova_events::prelude::Meters3::new(0.0, 0.0, 0.0),
            status: CivilizationStatusType::Living,
            advancement,
            role_preference: [1.0; 4],
            stance: nova_gameplay::prelude::StanceType::Neutral,
            lawful: false,
        };
        let layout = generate_station(parts, request).expect("the station generates");
        generated_station(
            parts,
            &items,
            &GameConsumables::default(),
            recipes,
            &layout,
            &living,
        )
        .expect("the stock fits")
    }

    /// Every living station offers Craft with the five dock services, at
    /// every advancement: the station's research, not the service, gates a
    /// recipe.
    #[test]
    fn every_living_station_offers_craft() {
        let parts = snapshot();
        for advancement in [0.0, 0.1, 0.25, 0.5, 1.0] {
            let offered = tier_station(&parts, advancement, &[], &GameRecipes::default()).services;
            assert_eq!(offered, SERVICES, "{advancement}");
            assert!(
                offered.contains(&StationServiceType::Craft),
                "{advancement}"
            );
        }
    }

    /// A station stocks the materials whose recipe its research set opens:
    /// a T1 station stocks iron plate and no steel, a T2 station, which
    /// holds the node that opens steel, stocks steel too. A material no
    /// recipe makes is not stocked.
    #[test]
    fn a_station_stocks_the_materials_its_research_opens() {
        use nova_gameplay::prelude::{
            CraftSiteType, CraftTierType, RecipeDesign, ResearchEffectType, ResearchGenerationType,
        };

        let recipe = |id: &str, output: &str, tier| RecipeDesign {
            id: id.into(),
            inputs: vec![("IronOre".into(), 2)],
            output: (output.into(), 1),
            duration_secs: 6.0,
            site: CraftSiteType::Station { fee_cr: 2 },
            tier,
        };
        let recipes = GameRecipes::new([
            recipe("base/iron_plate", "IronPlate", CraftTierType::T1),
            recipe("base/steel", "Steel", CraftTierType::T2),
        ]);
        let extra = [
            ("IronOre", ItemCategoryType::Raw),
            ("IronPlate", ItemCategoryType::Material),
            ("Steel", ItemCategoryType::Material),
            ("Graphite", ItemCategoryType::Material),
        ];
        let node = |id: &str, effects, threshold| ResearchNodeDesign {
            id: id.into(),
            name: id.to_string(),
            about: id.to_string(),
            tier: CraftTierType::T1,
            needs: vec!["fixture/root".into()],
            units: 1,
            unit_secs: 1.0,
            packs: Default::default(),
            effects,
            generation: ResearchGenerationType::Always { threshold },
        };
        let parts = snapshot_with(vec![
            node(
                "fixture/plates",
                vec![ResearchEffectType::UnlockRecipe("base/iron_plate".into())],
                0.0,
            ),
            node(
                "fixture/steel",
                vec![
                    ResearchEffectType::UnlockTier(CraftTierType::T2),
                    ResearchEffectType::UnlockRecipe("base/steel".into()),
                ],
                CraftTierType::T2.floor(),
            ),
        ]);
        let stocked = |advancement: f32| {
            tier_station(&parts, advancement, &extra, &recipes)
                .stock
                .stacks()
                .map(|(item, count)| (item.to_string(), count))
                .collect::<BTreeMap<String, u32>>()
        };
        let t1 = stocked(CraftTierType::T2.floor() - 0.01);
        assert!(
            t1.get("IronPlate").is_some_and(|count| *count >= 1),
            "{t1:?}"
        );
        assert!(!t1.contains_key("Steel"), "{t1:?}");
        let t2 = stocked(CraftTierType::T2.floor());
        assert!(
            t2.get("IronPlate").is_some_and(|count| *count >= 1),
            "{t2:?}"
        );
        assert!(t2.get("Steel").is_some_and(|count| *count >= 1), "{t2:?}");
        for stock in [&t1, &t2] {
            assert!(!stock.contains_key("Graphite"), "{stock:?}");
            assert!(!stock.contains_key("IronOre"), "{stock:?}");
        }
    }

    /// The same request gives the same station, and another seed another.
    #[test]
    fn a_station_request_gives_the_same_hull_every_time() {
        let parts = snapshot();
        for archetype in StationArchetypeType::ALL {
            let first = generate_station(&parts, request(3, archetype, 0.5)).expect("generates");
            let again = generate_station(&parts, request(3, archetype, 0.5)).expect("generates");
            assert_eq!(
                format!("{:?}", first.design),
                format!("{:?}", again.design),
                "{archetype}"
            );
            assert_eq!(first.clearance, again.clearance, "{archetype}");
        }
    }

    /// Every station carries `4 + floor(6a)` docking ports and
    /// `4 + floor(12a)` turrets, enough flight computers for its mass and no
    /// drive, inside its advancement's ceiling.
    #[test]
    fn a_station_carries_its_ports_turrets_and_computers_within_its_ceiling() {
        let parts = snapshot();
        let family = |section: &SpaceshipSectionConfig| {
            parts
                .parts()
                .iter()
                .find(|part| part.id() == section.source.prototype_id())
                .expect("a snapshot part")
        };
        for archetype in StationArchetypeType::ALL {
            for advancement in ADVANCEMENTS {
                for seed in 0..4 {
                    let context = format!("{archetype} a {advancement} seed {seed}");
                    let station = generate_station(&parts, request(seed, archetype, advancement))
                        .unwrap_or_else(|failure| panic!("{context}: {failure}"));
                    let count = |wanted: ShipPartFamilyType| {
                        station
                            .design
                            .sections
                            .iter()
                            .filter(|section| family(section).family == wanted)
                            .count()
                    };
                    let ports = 4 + (6.0 * advancement).floor() as usize;
                    let turrets = 4 + (12.0 * advancement).floor() as usize;
                    assert_eq!(count(ShipPartFamilyType::Docking), ports, "{context}");
                    assert_eq!(count(ShipPartFamilyType::Weapon), turrets, "{context}");
                    assert_eq!(
                        (station.ports, station.turrets),
                        (ports, turrets),
                        "{context}"
                    );
                    assert_eq!(count(ShipPartFamilyType::Thruster), 0, "{context}");
                    let measure = ShipMeasure::of(
                        station
                            .design
                            .sections
                            .iter()
                            .map(|section| &family(section).config),
                    );
                    assert!(
                        measure.controllers >= measure.needed_controllers(),
                        "{context}: {measure:?}"
                    );
                    assert!(
                        station.clearance.0 <= station_ceiling(advancement).0,
                        "{context}: {:?}",
                        station.clearance
                    );
                }
            }
        }
    }

    /// Every station is one structure, and every docking port and turret
    /// fires or docks down a clear lane.
    #[test]
    fn a_station_is_one_structure_with_clear_lanes() {
        let parts = snapshot();
        for archetype in StationArchetypeType::ALL {
            for advancement in [0.0, 1.0] {
                let station = generate_station(&parts, request(5, archetype, advancement))
                    .expect("generates");
                let resolved: Vec<&SectionConfig> = station
                    .design
                    .sections
                    .iter()
                    .map(|section| {
                        &parts
                            .parts()
                            .iter()
                            .find(|part| part.id() == section.source.prototype_id())
                            .expect("a snapshot part")
                            .config
                    })
                    .collect();
                let links: Vec<PlacedSectionLinkPoints> = station
                    .design
                    .sections
                    .iter()
                    .zip(&resolved)
                    .map(|(section, config)| PlacedSectionLinkPoints {
                        position: section.position,
                        rotation: section.rotation,
                        link_points: &config.base.link_points,
                    })
                    .collect();
                assert!(
                    derive_link_point_graph(&links).is_ok(),
                    "{archetype} at {advancement} is one structure"
                );
                let placed: Vec<PlacedPart> = station
                    .design
                    .sections
                    .iter()
                    .zip(&resolved)
                    .map(|(section, config)| {
                        placed_part(config, section.position, section.rotation)
                    })
                    .collect();
                let (structure, _, occupied) = read_structure(&placed);
                let exits = ship_exits(&placed, &occupied);
                assert!(
                    exits.len() >= station.ports + station.turrets,
                    "{archetype} at {advancement}"
                );
                assert!(
                    blocked_exits(&structure, &exits).is_empty(),
                    "{archetype} at {advancement} has a blocked lane"
                );
            }
        }
    }

    /// Every port of a station holds a ship at once: the largest hull its
    /// band sends ([`station_visitor`]), docked at any port, stands clear of
    /// every other port's DOCK corridor. A layout whose kept port names no
    /// port is refused.
    #[test]
    fn every_port_of_a_station_holds_a_ship_at_once() {
        let parts = snapshot();
        for archetype in StationArchetypeType::ALL {
            for advancement in ADVANCEMENTS {
                for seed in 0..4 {
                    let context = format!("{archetype} a {advancement} seed {seed}");
                    let request = request(seed, archetype, advancement);
                    let station = generate_station(&parts, request)
                        .unwrap_or_else(|failure| panic!("{context}: {failure}"));
                    let ports: Vec<(String, DesignPort)> = station
                        .design
                        .sections
                        .iter()
                        .enumerate()
                        .filter_map(|(index, section)| {
                            let part = parts
                                .parts()
                                .iter()
                                .find(|part| part.id() == section.source.prototype_id())
                                .expect("a snapshot part");
                            DesignPort::of(index, section.position, section.rotation, &part.config)
                                .map(|port| (section.id.clone(), port))
                        })
                        .collect();
                    assert!(
                        ports.iter().any(|(id, _)| *id == station.kept_port),
                        "{context}: the kept port is a port"
                    );
                    let visitor = station_visitor(advancement);
                    for (id, port) in &ports {
                        for (other, berth) in &ports {
                            assert!(
                                other == id || !port.blocked_by(berth, &visitor),
                                "{context}: a visitor at '{other}' blocks '{id}'"
                            );
                        }
                    }
                    let draw = StationDraw {
                        parts: &parts,
                        request,
                        attempt: 0,
                    };
                    assert_eq!(draw.check(&station), Ok(()), "{context}");
                    let mut unknown = station.clone();
                    unknown.kept_port = "no_such_port".to_string();
                    assert_eq!(
                        draw.check(&unknown),
                        Err(StationLayoutConstraintType::UnknownKeptPort(
                            "no_such_port".to_string()
                        )),
                        "{context}"
                    );
                }
            }
        }
    }

    /// Two ports that open the same way side by side cannot hold a ship each
    /// at once: the largest visitor docked at one stands in the DOCK corridor
    /// of the other. Two swept radii and a cell apart, both hold one.
    #[test]
    fn two_ports_side_by_side_are_a_blocked_pair_and_two_swept_radii_apart_are_not() {
        use crate::ship_layout::fixture::{dock, DOCK_FACES};

        let port = dock("dock", &DOCK_FACES);
        let visitor = station_visitor(0.0);
        let (_, swept, _, _) = visitor.swept();
        let pair = |apart: f32| {
            let ports: Vec<DesignPort> = [0.0, apart]
                .into_iter()
                .enumerate()
                .map(|(index, x)| {
                    DesignPort::of(index, Vec3::new(x, 0.0, 0.0), Quat::IDENTITY, &port)
                        .expect("a docking part is a port")
                })
                .collect();
            first_blocked_pair(&ports, &visitor)
        };
        assert_eq!(pair(3.0), Some((0, 1)), "three cells apart");
        assert_eq!(
            pair((2.0 * swept + ARM_MARGIN).ceil()),
            None,
            "two swept radii and a cell apart"
        );
    }

    /// A port whose DOCK corridor meets the station's own hull is refused.
    /// A port one cell proud of a flat face of blocks clears it for the
    /// largest visitor; a block standing proud of the port face beside it
    /// stands in the corridor, so that port is the one refused.
    #[test]
    fn a_port_whose_dock_corridor_meets_the_station_itself_is_refused() {
        use crate::ship_layout::fixture::{cube, dock, DOCK_FACES};

        let block = cube("block", 100.0, 0.0);
        let port = dock("dock", &DOCK_FACES);
        let section = |id: String, config: &SectionConfig, position: Vec3| DesignSection {
            id,
            position,
            rotation: Quat::IDENTITY,
            config: config.clone(),
        };
        // The port opens down -Z, its backing block and a 25 by 25 face of
        // blocks one cell behind its face.
        let mut sections = vec![section("dock".to_string(), &port, Vec3::ZERO)];
        for x in -12..=12 {
            for y in -12..=12 {
                sections.push(section(
                    format!("block_{x}_{y}"),
                    &block,
                    Vec3::new(x as f32, y as f32, 1.0),
                ));
            }
        }
        let visitor = station_visitor(0.0);
        assert_eq!(
            first_port_into_own_hull(&sections, true, &visitor),
            None,
            "a port one cell proud of a flat face clears its corridor"
        );
        sections.push(section(
            "proud".to_string(),
            &block,
            Vec3::new(4.0, 0.0, -1.0),
        ));
        assert_eq!(
            first_port_into_own_hull(&sections, true, &visitor),
            Some(0),
            "a block standing proud beside the port stands in its corridor"
        );
    }

    /// A more advanced civilization builds a larger station: the median
    /// clearance over seeds never shrinks as advancement rises.
    #[test]
    fn the_median_station_grows_with_advancement() {
        let parts = snapshot();
        for archetype in StationArchetypeType::ALL {
            let medians: Vec<f32> = ADVANCEMENTS
                .iter()
                .map(|advancement| {
                    let mut sizes: Vec<f32> = (0..5)
                        .map(|seed| {
                            generate_station(&parts, request(seed, archetype, *advancement))
                                .expect("generates")
                                .clearance
                                .0
                        })
                        .collect();
                    sizes.sort_by(f32::total_cmp);
                    sizes[sizes.len() / 2]
                })
                .collect();
            assert!(
                medians.windows(2).all(|pair| pair[0] <= pair[1]),
                "{archetype}: {medians:?}"
            );
        }
    }
}
