//! The open world's ship layouts: one generated [`ShipDesign`] from a
//! [`ShipPartSnapshot`], a role, an advancement and a stable hull seed.
//!
//! SHAPE FIRST. A layout plans a symmetric spine of structural cubes along the
//! ship's length, from a one-cell nose to a stern that matches its drive bank,
//! and varies the cross-section station by station. The spine mixes up to
//! [`STRUCTURAL_PALETTE`] structural cube types in mirror image. Then it mounts
//! the drive bank, copies of one drive around a centred single or in mirrored
//! pairs, the flight computers, the role's weapons, the cargo intakes on the
//! hull's top or bottom, the docking ports, a mirrored pair out of the hull's sides where one fits, else
//! one port alone, and an industrial ship's seeded mining beams.
//! Every part stands on the cell grid through [`oriented_part`], so a mod part
//! joins by its type, footprint and sockets.
//!
//! MASS. A section's mass is its collider volume times its authored density, so
//! a reinforced cube weighs one tonne and a capital bulkhead 1.5. The drive bank grows until it pushes
//! [`MIN_THRUST_PER_TONNE`](nova_ship::prelude::MIN_THRUST_PER_TONNE) per
//! tonne of the whole ship, and the ship carries one flight computer per
//! [`TONNES_PER_CONTROLLER`](nova_ship::prelude::TONNES_PER_CONTROLLER) tonnes:
//! the thrust floor a section refit at a station also holds a ship to. A spine plan
//! shrinks until its cubes leave room for the fittings under its size's
//! section budget: [`MAX_SHIP_SECTIONS`], or a [`ShipSizeType::Budget`]'s own
//! `sections`.
//!
//! DOCTRINE. Every hull reads its civilization's [`BuildDoctrine`]: the
//! scale centre, the broad and compact shares, the waist or shoulder, the
//! stern taper, the cube pattern, the drive pair share and the nose length.
//! The role keeps its spine size, aspect, ceiling, section budget and shrink
//! order. A [`ShipSizeType::Budget`] hull reads only the cube pattern and
//! draws its body from one fixed habit, see [`BUDGET_SCALE`].
//!
//! A layout draws a preferred source per hull and keeps civilian, industrial
//! and armored ships to it where that source has a usable part; scavengers mix
//! sources. Each source weighs the same, whatever its part count.
//!
//! Every layout is checked after it is built: the section budget, unique
//! section ids, usable and
//! eligible prototypes, the role's families, mated contacts, mirror symmetry
//! but for a lone docking port, intakes with structural cubes across their
//! backs, docking ports that open sideways with structural cubes across their
//! backs, no intake as far out as a port's face, one connected socket graph, clear
//! exit and docking lanes, the advancement's size ceiling, the thrust floor,
//! the flight computer count and one off-centre outer cube a wreck could lose
//! alone, so every intact ship can be ruined. A seeded layout that fails
//! is redrawn a fixed number of times, then the request fails with its seed,
//! civilization, role and the last failed constraint. Nothing substitutes an
//! authored hull. Every layout wears the derived skin in the style its
//! civilization's palette names for its role
//! ([`ShipPartSnapshot::role_style`]).
//!
//! MINING. An industrial request carries mining beams with a chance that
//! rises from [`MINING_CHANCE`]'s low end at advancement 0 to its high end at
//! 1, drawn once per request, never per attempt: one beam on the centreline
//! below [`MINING_PAIR_ADVANCEMENT`], a mirrored pair from it. A request with
//! no eligible mining beam carries none. A drawn count that no attempt can
//! mount with clear lanes fails the request; nothing mounts fewer. A request
//! with [`ShipMiningType::Required`] always carries the count, every beam out
//! of the bow, from the first beam the catalog opens when its advancement
//! opens none yet ([`ShipPartSnapshot::mining`]), and fails when the catalog
//! has no beam its role may carry.
//!
//! WRECKS. [`generate_wreck`] ruins the intact ship of the same request: it
//! keeps the role, style, source, advancement, fittings and cell bounds, and
//! omits seeded breaches of structural cubes, each growing inward from the
//! outer hull, while the rest stays one connected ship. The cubes across a docking
//! port's back never go, so a wreck keeps a backed port. A wreck digs toward a
//! fifth of its cubes off its mirror image, so it cannot read as a sparse
//! intact hull. A thin hull that cannot give that many settles for a floor:
//! as many outer cubes as it can lose one at a time, and no more than one
//! deterministic pass can lose together, down to one. When every seeded plan
//! falls short of that floor, the wreck is that pass. A pass that fails a
//! wreck constraint fails the request, and so fails the sector that planned
//! it; nothing rerolls or skips it.
//! The generator has no weathered or damaged part to add; holes are its only
//! ruin cue.
//!
//! PURE. The open world lays out every ship it spawns through
//! [`generate_ship`] and [`generate_wreck`], and every size, share and weight
//! here is provisional until generated ships are reviewed.

use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fmt,
};

use bevy::prelude::*;
use nova_events::prelude::Meters;
use nova_gameplay::prelude::{CivilizationId, Fnv32, SeedStream, ShipRoleType, ShipSizeType};
use nova_scenario::prelude::{
    SectionSource, ShipDesign, ShipLook, ShipVoice, SpaceshipSectionConfig,
};
use nova_ship::prelude::{
    blocked_exits, box_corners, cube_rotations, derive_link_point_graph, design_envelope,
    exit_normal, intake_in_dock_approach, mirror_face, mirror_rotation, oriented_part,
    placement_blocks_an_exit, read_structure, ship_exits, DesignSection, LinkPointGraphError,
    OrientedPart, PlacedPart, PlacedSectionLinkPoints, PortExtent, PortPose, RefitPlacedSection,
    SectionConfig, SectionFootprint, SectionKind, ShipMeasure, ShipMeasureShortfallType,
    ShipPaletteConfig, GRID_EPSILON,
};
use nova_world::prelude::SECTOR_SHIP_CLEARANCE_MAX;

use crate::{
    build_doctrine::{BuildDoctrine, CubePatternType},
    ship_parts::{is_structural_cube, ShipPart, ShipPartFamilyType, ShipPartSnapshot},
};

/// How many seeded layouts a request draws before it fails.
const MAX_LAYOUT_ATTEMPTS: u32 = 8;

/// The largest hull clearance radius at advancement 0: room for the minimum
/// flyable civilian and industrial ship at its role's least aspect.
const MIN_HULL_CLEARANCE: Meters = Meters(100.0);

/// The largest hull clearance radius at advancement 1: the most a sector
/// manifest accepts.
const MAX_HULL_CLEARANCE: Meters = SECTOR_SHIP_CLEARANCE_MAX;

/// Cells a spine plan keeps free on every side for the fittings mounted on
/// it, so a planned spine rarely fails the size ceiling once fitted.
const FITTING_REACH: i32 = 2;

/// The most structural cube types one hull mixes.
const STRUCTURAL_PALETTE: usize = 3;

/// The most sections a generated ship carries: every section is an entity
/// with its own collider, and a hull past this many is the open world's
/// costliest object to stream.
pub const MAX_SHIP_SECTIONS: usize = 2000;

/// Sections a spine plan leaves for the fittings under [`MAX_SHIP_SECTIONS`]:
/// the drive bank, the flight computers, the weapons, the intake, the
/// docking ports and the mining beams. The base parts fit at most about 80 on
/// a full-advancement armored hull.
const FITTING_SECTIONS: usize = 100;

/// Sections a spine plan leaves for the fittings under a
/// [`ShipSizeType::Budget`]: the drive bank, a flight computer or two, the
/// weapons, the intake and the docking ports of a small hull. The base parts
/// fit 8 to 13 on a scavenger at advancement 0.
const BUDGET_FITTING_SECTIONS: usize = 12;

/// The most sections a fitted hull of `size` carries: a budget's own
/// `sections`, or [`MAX_SHIP_SECTIONS`] at the advancement's size. The plan
/// leaves its fitting reserve under this, and [`check`] refuses a design past
/// it.
fn section_budget(size: ShipSizeType) -> usize {
    match size {
        ShipSizeType::Advancement => MAX_SHIP_SECTIONS,
        ShipSizeType::Budget { sections, .. } => sections as usize,
    }
}

/// The scale a [`ShipSizeType::Budget`] hull draws on its role's spine
/// length, as `(low, span)`, in place of its civilization's
/// [`BuildDoctrine`] proportions. The escort raider bands leave no section to
/// spare (108 sections for 3 turrets from advancement 0.5), and a doctrine's
/// proportions left some of those raiders no room for a cargo intake, so a
/// budget hull keeps this one habit with [`BUDGET_BROAD_FROM`],
/// [`BUDGET_COMPACT_FROM`], [`BUDGET_DRIVE_PAIR`] and [`BUDGET_NOSE`], and
/// reads only the doctrine's cube pattern.
const BUDGET_SCALE: (f32, f32) = (0.8, 0.4);

/// The variant draw at and above which a [`ShipSizeType::Budget`] hull is
/// broad.
const BUDGET_BROAD_FROM: f32 = 0.85;

/// The variant draw at and above which a [`ShipSizeType::Budget`] hull of a
/// role that allows it is compact, below [`BUDGET_BROAD_FROM`].
const BUDGET_COMPACT_FROM: f32 = 0.7;

/// The share of mirrored drive pairs on a [`ShipSizeType::Budget`] hull where
/// a single drive also fits.
const BUDGET_DRIVE_PAIR: f32 = 0.5;

/// The nose divisor of a [`ShipSizeType::Budget`] hull, see
/// [`BuildDoctrine::nose`].
const BUDGET_NOSE: i32 = 5;

/// How far below a request's advancement a drive may be tiered and still be
/// drawn before the lower parts of its source, see [`tier_floor`].
const TIER_BAND: f32 = 0.25;

/// The fewest stations a spine has: a nose, a body and a stern.
const MIN_STATIONS: i32 = 3;

/// The share of an intact hull's structural cubes its wreck digs toward
/// omitting off its mirror image.
const WRECK_OMISSION_SHARE: f32 = 0.2;

/// The fewest structural cubes a wreck digs toward omitting off its mirror
/// image: fewer read as a sparse hull, not a ruin, on any hull that can lose
/// them.
const MIN_WRECK_OMISSIONS: usize = 3;

/// How many breaches a wreck's omissions are split into, so the ruin is
/// several holes rather than one bite.
const WRECK_BREACHES: usize = 3;

/// How many seeded omission plans a wreck request draws before it fails.
const MAX_WRECK_ATTEMPTS: u32 = 8;

/// The chance an industrial request carries mining beams, at advancement 0
/// and at advancement 1, interpolated linearly between.
const MINING_CHANCE: (f32, f32) = (0.25, 0.75);

/// The advancement from which an industrial request that carries mining beams
/// carries a mirrored pair rather than one beam.
const MINING_PAIR_ADVANCEMENT: f32 = 0.5;

/// The six cardinal steps, in [`CELL_FACES`](nova_ship::prelude::CELL_FACES) order.
pub(crate) const STEPS: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

/// The face indices a generated ship reads by name, in [`CELL_FACES`](nova_ship::prelude::CELL_FACES) order.
const STARBOARD: usize = 0;
const PORT: usize = 1;
const DORSAL: usize = 2;
const VENTRAL: usize = 3;
const AFT: usize = 4;
const FORWARD: usize = 5;

/// What a generated ship is asked to be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShipLayoutRequest {
    /// The stable hull seed. Every draw of the layout comes from it.
    pub seed: u32,
    /// The civilization that builds the ship: every draw comes from the
    /// parts it knows.
    pub civilization: CivilizationId,
    /// The role the ship flies.
    pub role: ShipRoleType,
    /// The civilization's advancement in `[0, 1]`: the part and size ceiling.
    pub advancement: f32,
    /// How large the hull may grow under that ceiling.
    pub size: ShipSizeType,
    /// Whether the ship carries a spare drive pair beside its primary flight
    /// computer.
    pub spare_drive: ShipSpareDriveType,
    /// Whether the ship's mining beams are drawn or required.
    pub mining: ShipMiningType,
}

/// Whether a generated ship carries mining beams.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShipMiningType {
    /// An industrial request draws its beams with [`MINING_CHANCE`]; every
    /// other role carries none.
    Drawn,
    /// The ship must carry beams, all of them firing out of the bow, so the
    /// ship cuts the rock its nose points at: one below
    /// [`MINING_PAIR_ADVANCEMENT`], a mirrored pair from it. A station's miner
    /// asks for this. Below the first beam's advancement it carries that beam
    /// ([`ShipPartSnapshot::mining`]). A catalog with no beam its role may
    /// carry fails the request with [`ShipLayoutConstraintType::NoEligiblePart`],
    /// and a layout that cannot mount the beams forward fails like any
    /// unplaced part.
    Required,
}

/// Whether a generated ship carries a spare drive pair beside its primary
/// flight computer, the first one a quarter back from the bow.
///
/// A structural split keeps the piece with more live flight computers. A hull
/// that narrows between that computer and the drive bank loses every drive to
/// one cut, so a ship that must keep flying under fire carries a pair of its
/// drive on the computer's side of the hull.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ShipSpareDriveType {
    /// The drive bank behind the stern is the ship's only drive.
    Without,
    /// A mirrored pair of the bank's drive, turned to fire aft, mounts as near
    /// the primary flight computer along the hull as the lanes allow. A
    /// layout with no room for the pair fails like any unplaced part.
    BesidePrimaryComputer,
}

/// How a generated ship's drive bank stands behind its stern. A bank is
/// copies of one drive, in as many columns and rows as its thrust floor
/// needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShipDriveLayoutType {
    /// A column of drives on the centreline, with any mirrored pairs beside
    /// it.
    CenteredSingle,
    /// Mirrored pairs only, with the centre column open.
    MirroredPair,
}

/// One generated ship.
#[derive(Clone, Debug)]
pub struct ShipLayout {
    /// The design. Every section refers to a snapshot part by prototype id,
    /// and each section id names its planned slot.
    pub design: ShipDesign,
    /// What its spawn wears: the style its civilization's palette names for
    /// its role, in that palette.
    pub look: ShipLook,
    /// How it carries its drive.
    pub drive: ShipDriveLayoutType,
    /// The source the hull preferred.
    pub source: String,
    /// The hull clearance radius: the distance from the design origin to the
    /// farthest corner of its cell bounds, so a sphere of it around the ship
    /// root holds the hull in any orientation.
    pub clearance: Meters,
    /// The attempt that built the intact design, from 0. A wreck keeps its
    /// intact ship's.
    pub attempt: u32,
}

/// The constraint a generated ship failed.
#[derive(Clone, Debug, PartialEq)]
pub enum ShipLayoutConstraintType {
    /// The snapshot has no part of a family the role needs at this
    /// advancement.
    NoEligiblePart(ShipPartFamilyType),
    /// Eligible parts of a family exist, and none can stand in the layout.
    Unplaced(ShipPartFamilyType),
    /// The ship carries no part of a family its role needs.
    MissingPart(ShipPartFamilyType),
    /// The ship carries a part of a family its role must not.
    ForbiddenPart {
        /// The section id.
        section: String,
        /// Its family.
        family: ShipPartFamilyType,
    },
    /// Two sections share an id.
    DuplicateSectionId(String),
    /// A section refers to no usable part of the snapshot.
    UnknownPrototype {
        /// The section id.
        section: String,
        /// The prototype id it names.
        prototype: String,
    },
    /// A section's part needs more advancement than the request has: for a
    /// mining beam, its [`ShipPartSnapshot::mining_advancement`].
    AboveAdvancement(String),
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
    /// A section has no mirror image across the centreline.
    Asymmetric(String),
    /// The sockets do not join the sections into one ship.
    Disconnected {
        /// How many separate pieces they form.
        components: usize,
    },
    /// The sockets are invalid or ambiguous, see [`LinkPointGraphError`].
    InvalidSockets,
    /// Something stands in, or asks for cladding across, a section's exit
    /// lane.
    BlockedExit(String),
    /// A cargo intake does not have a structural cube behind every cell of
    /// its back.
    UnbackedIntake(String),
    /// A cargo intake reaches as far out as a docking port's face, where a
    /// berthed hull parks, see [`intake_in_dock_approach`].
    IntakeInDockApproach(String),
    /// A docking port does not open sideways with a structural cube behind
    /// every cell of its back.
    UnbackedDock(String),
    /// A section or skin plate of the hull stands past a docking port's
    /// face: a berthed hull would meet it before the ports mate, and a
    /// station's corridors are measured for hulls whose port is their
    /// foremost point.
    PortBehindHull(String),
    /// The drives push less than the ship's mass needs.
    Underpowered {
        /// The drives' summed thrust.
        thrust: f32,
        /// The thrust the ship's mass needs.
        needed: f32,
    },
    /// The ship carries fewer flight computers than its mass needs.
    Undercontrolled {
        /// The flight computers it carries.
        controllers: usize,
        /// How many its mass needs.
        needed: usize,
    },
    /// The hull has no off-centre outer structural cube, outside the cubes
    /// across a docking port's back, that its wreck could omit alone and keep
    /// its cell bounds and one socket graph. Every generated ship can be
    /// ruined, so an intact ship and its wreck share one layout.
    Unruinable,
    /// A wreck omits too few hull sections off its mirror image to read as a
    /// ruin: fewer than its hull's floor, see [`generate_wreck`].
    Unruined {
        /// The omitted hull sections whose mirror image remains.
        omitted: usize,
        /// How many a visible ruin of this hull needs.
        needed: usize,
    },
    /// The ship carries more sections once fitted than its size allows: its
    /// budget's `sections`, or [`MAX_SHIP_SECTIONS`] at the advancement's own
    /// size ([`section_budget`]).
    TooManySections {
        /// The sections the fitted design carries.
        sections: usize,
        /// The most its size allows.
        budget: usize,
    },
    /// The hull clearance radius exceeds the advancement's ceiling.
    TooLarge {
        /// The hull's clearance radius.
        clearance: Meters,
        /// The ceiling.
        ceiling: Meters,
    },
}

impl fmt::Display for ShipLayoutConstraintType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoEligiblePart(family) => write!(f, "no eligible {family} part"),
            Self::Unplaced(family) => write!(f, "no eligible {family} part fits the layout"),
            Self::MissingPart(family) => write!(f, "the ship carries no {family}"),
            Self::ForbiddenPart { section, family } => {
                write!(
                    f,
                    "section '{section}' is a {family}, which the role must not carry"
                )
            }
            Self::DuplicateSectionId(id) => write!(f, "section id '{id}' is used twice"),
            Self::UnknownPrototype { section, prototype } => write!(
                f,
                "section '{section}' names '{prototype}', which is not a usable part"
            ),
            Self::AboveAdvancement(id) => {
                write!(
                    f,
                    "section '{id}' needs more advancement than the civilization has"
                )
            }
            Self::Overlap { first, second } => {
                write!(f, "sections '{first}' and '{second}' fill one cell")
            }
            Self::UnmatedContact { first, second } => write!(
                f,
                "sections '{first}' and '{second}' touch where a socket meets no socket or a \
                 part fires"
            ),
            Self::Asymmetric(id) => {
                write!(
                    f,
                    "section '{id}' has no mirror image across the centreline"
                )
            }
            Self::Disconnected { components } => {
                write!(f, "the sockets join the ship into {components} pieces")
            }
            Self::InvalidSockets => write!(f, "the socket graph is invalid or ambiguous"),
            Self::BlockedExit(id) => write!(f, "section '{id}' cannot fire down a clear lane"),
            Self::UnbackedIntake(id) => {
                write!(f, "intake '{id}' has no structural cubes across its back")
            }
            Self::IntakeInDockApproach(id) => write!(
                f,
                "intake '{id}' reaches as far out as a docking port's face, where a berthed hull parks"
            ),
            Self::UnbackedDock(id) => write!(
                f,
                "docking port '{id}' does not open sideways with structural cubes across its back"
            ),
            Self::PortBehindHull(id) => {
                write!(f, "the hull stands past the face of docking port '{id}'")
            }
            Self::Underpowered { thrust, needed } => write!(
                f,
                "the drives push {thrust:.2} where the ship's mass needs {needed:.2}"
            ),
            Self::Undercontrolled {
                controllers,
                needed,
            } => write!(
                f,
                "the ship carries {controllers} flight computers where its mass needs {needed}"
            ),
            Self::Unruinable => write!(
                f,
                "the hull has no off-centre outer cube its wreck could omit alone"
            ),
            Self::Unruined { omitted, needed } => write!(
                f,
                "the wreck omits {omitted} hull sections off its mirror image where a visible \
                 ruin needs {needed}"
            ),
            Self::TooManySections { sections, budget } => write!(
                f,
                "the ship carries {sections} sections, above the {budget} budget"
            ),
            Self::TooLarge { clearance, ceiling } => write!(
                f,
                "the hull clearance radius is {:.0} m, above the {:.0} m ceiling",
                clearance.0, ceiling.0
            ),
        }
    }
}

/// A request no seeded layout satisfied.
#[derive(Clone, Debug, PartialEq)]
pub struct ShipLayoutFailure {
    /// The request.
    pub request: ShipLayoutRequest,
    /// How many layouts were drawn: 0 when the snapshot cannot serve the
    /// role at all.
    pub attempts: u32,
    /// The constraint the last layout failed.
    pub constraint: ShipLayoutConstraintType,
}

impl fmt::Display for ShipLayoutFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ShipLayoutRequest {
            seed,
            civilization,
            role,
            advancement,
            size: _,
            spare_drive,
            mining,
        } = self.request;
        write!(
            f,
            "ship seed {seed} of {civilization} ({}, advancement {advancement:.2}, spare drive \
             {spare_drive:?}, mining {mining:?}) failed after {} layout attempts: {}",
            role.label(),
            self.attempts,
            self.constraint
        )
    }
}

/// Generate the ship `request` asks for from `snapshot`.
///
/// The same request and the same effective catalog give the same design,
/// whatever order its packs were given in.
pub fn generate_ship(
    snapshot: &ShipPartSnapshot,
    request: ShipLayoutRequest,
) -> Result<ShipLayout, ShipLayoutFailure> {
    let fail = |attempts, constraint| ShipLayoutFailure {
        request,
        attempts,
        constraint,
    };
    for family in ShipPartFamilyType::ALL {
        if family.required_by(request.role)
            && snapshot
                .eligible(request.role, family, request.advancement)
                .is_empty()
        {
            return Err(fail(0, ShipLayoutConstraintType::NoEligiblePart(family)));
        }
    }

    // Drawn once per request, so an attempt that cannot mount the count
    // fails rather than redraws it.
    let mut mining = SeedStream::new(
        Fnv32::new()
            .write(&request.seed.to_le_bytes())
            .write(b"ship_layout")
            .write(b"mining")
            .finish(),
    );
    let advancement = request.advancement.clamp(0.0, 1.0);
    let chance = MINING_CHANCE.0 + (MINING_CHANCE.1 - MINING_CHANCE.0) * advancement;
    let eligible = !snapshot
        .mining(request.role, request.mining, request.advancement)
        .is_empty();
    if request.mining == ShipMiningType::Required && !eligible {
        return Err(fail(
            0,
            ShipLayoutConstraintType::NoEligiblePart(ShipPartFamilyType::Mining),
        ));
    }
    let drawn = mining.unit() < chance;
    let carries = match request.mining {
        ShipMiningType::Drawn => eligible && drawn,
        ShipMiningType::Required => true,
    };
    let beams = match (carries, advancement) {
        (false, _) => 0,
        (true, advancement) if advancement < MINING_PAIR_ADVANCEMENT => 1,
        (true, _) => 2,
    };

    let mut last = None;
    for attempt in 0..MAX_LAYOUT_ATTEMPTS {
        let built = Draw::new(snapshot, request, attempt, beams)
            .layout()
            .and_then(|layout| check(snapshot, request, &layout.design).map(|()| layout));
        match built {
            Ok(layout) => return Ok(layout),
            Err(constraint) => last = Some(constraint),
        }
    }
    Err(fail(
        MAX_LAYOUT_ATTEMPTS,
        last.expect("at least one layout attempt runs"),
    ))
}

/// Generate the wreck of the ship `request` asks for from `snapshot`: the
/// intact design [`generate_ship`] lays out for the same request, with seeded
/// breaches through its structural cubes.
///
/// Every omission plan digs toward a fifth of the hull's structural cubes
/// (at least [`MIN_WRECK_OMISSIONS`]) off its mirror image, and the first
/// that gets there is the wreck. No plan omits a cube across a docking port's
/// back. When none does, the plan with the most wins if it reaches the hull's
/// floor, see [`wreck_floor`] and `cumulative_ruin`. When no seeded plan
/// reaches the floor, the wreck is the one plan `cumulative_ruin` proves the
/// floor with.
///
/// Fails as the intact ship fails, or with the constraint that proof plan
/// fails.
pub fn generate_wreck(
    snapshot: &ShipPartSnapshot,
    request: ShipLayoutRequest,
) -> Result<ShipLayout, ShipLayoutFailure> {
    let intact = generate_ship(snapshot, request)?;
    let (cells, cubes) = filled_cells(snapshot, &intact.design);
    let target = wreck_omissions(cubes.len());
    let backing = dock_backing(snapshot, &intact.design);
    let cubes: BTreeSet<[i32; 3]> = cubes.difference(&backing).copied().collect();
    let witness = cumulative_ruin(&cells, &cubes, target);
    let floor = wreck_floor(&cells, &cubes, target).min(witness.len());
    let mut best: Option<(ShipDesign, usize)> = None;
    for attempt in 0..MAX_WRECK_ATTEMPTS {
        let (design, omitted) = ruin(&cells, &cubes, request, &intact.design, attempt, target);
        if check_wreck(snapshot, request, &intact.design, &design, floor).is_err() {
            continue;
        }
        if omitted >= target {
            return Ok(ShipLayout { design, ..intact });
        }
        if best.as_ref().is_none_or(|(_, most)| omitted > *most) {
            best = Some((design, omitted));
        }
    }
    if let Some((design, _)) = best {
        return Ok(ShipLayout { design, ..intact });
    }
    let design = omit(&intact.design, &witness);
    check_wreck(snapshot, request, &intact.design, &design, floor).map_err(|constraint| {
        ShipLayoutFailure {
            request,
            attempts: MAX_WRECK_ATTEMPTS + 1,
            constraint,
        }
    })?;
    Ok(ShipLayout { design, ..intact })
}

/// How many structural cubes off its mirror image a wreck of a hull with
/// `cubes` of them digs toward omitting.
fn wreck_omissions(cubes: usize) -> usize {
    MIN_WRECK_OMISSIONS.max((cubes as f32 * WRECK_OMISSION_SHARE).round() as usize)
}

/// Every cell `design` fills, with its section index and the faces it offers
/// a socket on, and the cell of every structural cube.
fn filled_cells(
    snapshot: &ShipPartSnapshot,
    design: &ShipDesign,
) -> (HashMap<IVec3, (usize, [bool; 6])>, BTreeSet<[i32; 3]>) {
    let parts: HashMap<&str, &ShipPart> = snapshot
        .parts()
        .iter()
        .map(|part| (part.id(), part))
        .collect();
    let mut cells = HashMap::new();
    let mut cubes = BTreeSet::new();
    for (index, section) in design.sections.iter().enumerate() {
        let part = parts[prototype_of(section).expect("a generated section names a prototype")];
        let oriented = oriented_part(&part.config, section.rotation)
            .expect("a snapshot part at a generated rotation stands on the grid");
        let anchor = (section.position - oriented.origin).round().as_ivec3();
        for cell in &oriented.cells {
            cells.insert(anchor + cell.cell.as_ivec3(), (index, cell.faces));
        }
        if is_structural_cube(part) {
            cubes.insert(anchor.to_array());
        }
    }
    (cells, cubes)
}

/// The cells of the structural cubes across the back of every docking port
/// of `design`.
fn dock_backing(snapshot: &ShipPartSnapshot, design: &ShipDesign) -> BTreeSet<[i32; 3]> {
    let parts: HashMap<&str, &ShipPart> = snapshot
        .parts()
        .iter()
        .map(|part| (part.id(), part))
        .collect();
    design
        .sections
        .iter()
        .map(|section| {
            let part = parts[prototype_of(section).expect("a generated section names a prototype")];
            (section, part)
        })
        .filter(|(_, part)| part.family == ShipPartFamilyType::Docking)
        .flat_map(|(section, part)| side_back(part, section).unwrap_or_default())
        .map(|cell| cell.to_array())
        .collect()
}

/// The minimum and maximum cells of `cells`.
fn cell_bounds(cells: &HashMap<IVec3, (usize, [bool; 6])>) -> (IVec3, IVec3) {
    cells
        .keys()
        .fold((IVec3::MAX, IVec3::MIN), |(low, high), cell| {
            (low.min(*cell), high.max(*cell))
        })
}

/// How many mirror pairs of off-centre outer cubes of the hull filling
/// `cells` have one cube that can go alone with the cell bounds and one socket
/// graph kept, capped at `target`. A wreck's floor is this count or
/// [`cumulative_ruin`]'s, whichever is fewer. A hull with at least `target`
/// such pairs that one pass can lose together keeps its full target, so it
/// cannot settle for a trivial breach. A hull with none is
/// [`ShipLayoutConstraintType::Unruinable`], so a generated ship's floor is
/// at least one.
fn wreck_floor(
    cells: &HashMap<IVec3, (usize, [bool; 6])>,
    cubes: &BTreeSet<[i32; 3]>,
    target: usize,
) -> usize {
    let intact_bounds = cell_bounds(cells);
    let mut open = cells.clone();
    let mut pairs = BTreeSet::new();
    for cube in cubes {
        if pairs.len() >= target {
            break;
        }
        let cell = IVec3::from_array(*cube);
        let pair = [cell.x.abs(), cell.y, cell.z];
        let outer = STEPS
            .iter()
            .any(|step| !cells.contains_key(&(cell + *step)));
        if cell.x == 0 || !outer || pairs.contains(&pair) {
            continue;
        }
        let held = open.remove(&cell).expect("a cube is filled");
        if cell_bounds(&open) == intact_bounds && joined(&open) {
            pairs.insert(pair);
        }
        open.insert(cell, held);
    }
    pairs.len().min(target)
}

/// The deterministic omission plan that proves a floor for the wreck of the
/// hull filling `cells`: one pass over `cubes` in order, omitting each
/// off-centre cube that is outer in the hull left so far, whose mirror image
/// it has not omitted, and whose omission keeps the cell bounds and one
/// socket graph. It stops at `target`. Returns the omitted cubes, each off
/// its mirror image.
///
/// [`wreck_floor`] counts cubes that can each go alone; together, an earlier
/// omission can make a later cube hold the bounds or the socket graph, so no
/// seeded plan may reach that count. This plan's count caps the floor, so the
/// plan itself always reaches it. An [`ShipLayoutConstraintType::Unruinable`]
/// hull is refused first, so it omits at least one cube.
fn cumulative_ruin(
    cells: &HashMap<IVec3, (usize, [bool; 6])>,
    cubes: &BTreeSet<[i32; 3]>,
    target: usize,
) -> BTreeSet<[i32; 3]> {
    let intact_bounds = cell_bounds(cells);
    let mut open = cells.clone();
    let mut omitted = BTreeSet::new();
    for cube in cubes {
        if omitted.len() >= target {
            break;
        }
        let cell = IVec3::from_array(*cube);
        let image = [-cell.x, cell.y, cell.z];
        let outer = STEPS.iter().any(|step| !open.contains_key(&(cell + *step)));
        if cell.x == 0 || !outer || omitted.contains(&image) {
            continue;
        }
        let held = open.remove(&cell).expect("a cube is filled");
        if cell_bounds(&open) == intact_bounds && joined(&open) {
            omitted.insert(*cube);
        } else {
            open.insert(cell, held);
        }
    }
    omitted
}

/// One seeded omission plan for the wreck of the intact design filling
/// `cells`, digging toward `target` omissions off its mirror image. Returns
/// the ruined design and how many omitted cubes' mirror images remain, fewer
/// than `target` when no cube is left to try.
///
/// Each breach starts at a structural cube on the outer hull and grows
/// through the cubes beside it, so a hole digs past the surface. A cube stays
/// when omitting it would split the ship or shrink its cell bounds.
fn ruin(
    cells: &HashMap<IVec3, (usize, [bool; 6])>,
    cubes: &BTreeSet<[i32; 3]>,
    request: ShipLayoutRequest,
    intact: &ShipDesign,
    attempt: u32,
    target: usize,
) -> (ShipDesign, usize) {
    let intact_bounds = cell_bounds(cells);
    let breach_size = target.div_ceil(WRECK_BREACHES);
    let mirror = |cell: IVec3| IVec3::new(-cell.x, cell.y, cell.z);

    let mut stream = stream(request, attempt, b"wreck");
    let mut open = cells.clone();
    let mut omitted = BTreeSet::new();
    let mut tried = BTreeSet::new();
    let mut breach = Vec::new();
    let mut off_mirror = 0;
    while off_mirror < target {
        let beside = |cell: &[i32; 3], of: &dyn Fn(IVec3) -> bool| {
            STEPS
                .iter()
                .any(|step| of(IVec3::from_array(*cell) + *step))
        };
        // A cube whose twin is already omitted would only make the pair of
        // holes symmetric again.
        let untried = cubes.iter().filter(|cell| {
            let cell = IVec3::from_array(**cell);
            open.contains_key(&cell)
                && !tried.contains(&cell.to_array())
                && !omitted.contains(&mirror(cell).to_array())
        });
        let grow: Vec<&[i32; 3]> = if breach.len() < breach_size {
            untried
                .clone()
                .filter(|cell| beside(cell, &|other| breach.contains(&other.to_array())))
                .collect()
        } else {
            Vec::new()
        };
        let pool = if grow.is_empty() {
            breach.clear();
            untried
                .filter(|cell| beside(cell, &|other| !open.contains_key(&other)))
                .collect()
        } else {
            grow
        };
        let Some(pick) = pool
            .get(((stream.unit() * pool.len() as f32) as usize).min(pool.len().saturating_sub(1)))
            .map(|cell| **cell)
        else {
            break;
        };
        tried.insert(pick);
        let cell = IVec3::from_array(pick);
        let held = open.remove(&cell).expect("a picked cube is filled");
        if cell_bounds(&open) != intact_bounds || !joined(&open) {
            open.insert(cell, held);
            continue;
        }
        omitted.insert(pick);
        breach.push(pick);
        let image = mirror(cell);
        off_mirror += usize::from(open.contains_key(&image));
    }

    (omit(intact, &omitted), off_mirror)
}

/// `intact` without the structural cubes at `omitted`.
fn omit(intact: &ShipDesign, omitted: &BTreeSet<[i32; 3]>) -> ShipDesign {
    let gone: HashSet<usize> = omitted
        .iter()
        .map(|cell| {
            intact
                .sections
                .iter()
                .position(|section| section.position.round().as_ivec3() == IVec3::from_array(*cell))
                .expect("an omitted cube is a section")
        })
        .collect();
    ShipDesign {
        sections: intact
            .sections
            .iter()
            .enumerate()
            .filter(|(index, _)| !gone.contains(index))
            .map(|(_, section)| section.clone())
            .collect(),
        ..intact.clone()
    }
}

/// Whether the sections filling `cells` join into one ship through sockets
/// that meet face to face, as the grid mates them.
fn joined(cells: &HashMap<IVec3, (usize, [bool; 6])>) -> bool {
    let mut sections: HashMap<usize, Vec<IVec3>> = HashMap::new();
    for (cell, (section, _)) in cells {
        sections.entry(*section).or_default().push(*cell);
    }
    let Some(first) = sections.keys().min().copied() else {
        return true;
    };
    let mut reached = HashSet::from([first]);
    let mut queue = vec![first];
    while let Some(section) = queue.pop() {
        for cell in &sections[&section] {
            let (_, faces) = cells[cell];
            for (face, step) in STEPS.iter().enumerate() {
                let Some((other, other_faces)) = cells.get(&(*cell + *step)) else {
                    continue;
                };
                if faces[face] && other_faces[face ^ 1] && reached.insert(*other) {
                    queue.push(*other);
                }
            }
        }
    }
    reached.len() == sections.len()
}

/// The lowest advancement a part at `advancement` may be tiered at and
/// still be drawn before the lower parts of its source: [`TIER_BAND`] below
/// the advancement, but never above the highest advancement among `parts`,
/// so a request past every part of a family still draws the best first.
pub(crate) fn tier_floor(advancement: f32, parts: &[&ShipPart]) -> f32 {
    let top = parts
        .iter()
        .map(|part| part.advancement)
        .fold(0.0_f32, f32::max);
    (advancement - TIER_BAND).min(top)
}

/// The hull clearance ceiling at `advancement`: 100 m at 0 to the largest
/// clearance a sector accepts at 1, linearly. Every generated ship's
/// clearance stays under it.
pub fn ship_ceiling(advancement: f32) -> Meters {
    let span = MAX_HULL_CLEARANCE.0 - MIN_HULL_CLEARANCE.0;
    Meters(MIN_HULL_CLEARANCE.0 + span * advancement.clamp(0.0, 1.0))
}

/// The clearance radius around the design origin of the cells from `low` to
/// `high`, both included: the distance to the farthest corner. A cell is
/// centred on its integer coordinate.
fn clearance(low: IVec3, high: IVec3) -> Meters {
    let reach = (low.as_vec3() - Vec3::splat(0.5))
        .abs()
        .max((high.as_vec3() + Vec3::splat(0.5)).abs());
    Meters::from_engine(reach.length())
}

/// The [`clearance`] the cells from `low` to `high` have once the ship is
/// centred on its bounds. Centring moves the origin by whole cells, so along
/// an axis with an even cell count it stands half a cell off the bounds'
/// centre. The x axis is the mirror plane and always has an odd count.
fn centred_clearance(low: IVec3, high: IVec3) -> Meters {
    let cells = high - low + IVec3::ONE;
    let even = (cells % 2).cmpeq(IVec3::ZERO);
    let half = cells.as_vec3() * 0.5 + Vec3::select(even, Vec3::splat(0.5), Vec3::ZERO);
    Meters::from_engine(half.length())
}

/// The draw stream for one aspect of one layout attempt.
fn stream(request: ShipLayoutRequest, attempt: u32, aspect: &[u8]) -> SeedStream {
    SeedStream::new(
        Fnv32::new()
            .write(&request.seed.to_le_bytes())
            .write(b"ship_layout")
            .write(&attempt.to_le_bytes())
            .write(aspect)
            .finish(),
    )
}

/// `items` in a seeded order.
pub(crate) fn shuffled<T>(mut items: Vec<T>, stream: &mut SeedStream) -> Vec<T> {
    for index in (1..items.len()).rev() {
        let pick = ((stream.unit() * (index + 1) as f32) as usize).min(index);
        items.swap(index, pick);
    }
    items
}

/// Draws parts in seeded uniform order without replacement.
pub(crate) fn draw_parts<'p>(
    mut parts: Vec<&'p ShipPart>,
    stream: &mut SeedStream,
) -> Vec<&'p ShipPart> {
    let mut drawn = Vec::with_capacity(parts.len());
    while !parts.is_empty() {
        let total = parts.len() as f32;
        let pick = ((stream.unit() * total) as usize).min(parts.len() - 1);
        drawn.push(parts.remove(pick));
    }
    drawn
}

/// A signed index as a section id writes it: `n<abs>` when negative.
pub(crate) fn signed(value: i32) -> String {
    if value < 0 {
        format!("n{}", value.unsigned_abs())
    } else {
        value.to_string()
    }
}

/// Whether `port` is `starboard` reflected through its block's `x` centre:
/// the same cells with mirrored sockets and exits, and a mirrored origin.
fn reflects(starboard: &OrientedPart, port: &OrientedPart) -> bool {
    if starboard.span != port.span
        || (port.origin.x - (starboard.span.x - 1) as f32 + starboard.origin.x).abs() > GRID_EPSILON
        || !port
            .origin
            .yz()
            .abs_diff_eq(starboard.origin.yz(), GRID_EPSILON)
    {
        return false;
    }
    starboard.cells.iter().all(|cell| {
        let mut image = cell.cell;
        image.x = starboard.span.x - 1 - image.x;
        port.cells.iter().any(|other| {
            other.cell == image
                && other.exit == cell.exit.map(mirror_face)
                && (0..6).all(|face| other.faces[mirror_face(face)] == cell.faces[face])
        })
    })
}

/// One part mounted in a layout under construction.
pub(crate) struct Placement<'a> {
    pub(crate) id: String,
    pub(crate) part: &'a ShipPart,
    pub(crate) oriented: OrientedPart,
    /// The grid cell of the block's minimum corner.
    pub(crate) anchor: IVec3,
}

impl Placement<'_> {
    pub(crate) fn position(&self) -> Vec3 {
        self.anchor.as_vec3() + self.oriented.origin
    }

    fn placed(&self) -> PlacedPart<'_> {
        placed_part(&self.part.config, self.position(), self.oriented.rotation)
    }
}

/// A section as the skin and lane rule read it.
pub(crate) fn placed_part(
    config: &SectionConfig,
    position: Vec3,
    rotation: Quat,
) -> PlacedPart<'_> {
    PlacedPart {
        position,
        rotation,
        link_points: &config.base.link_points,
        footprint: SectionFootprint::from_collider(config.base.collider.unwrap_or_default()).0,
        exit: exit_normal(&config.kind),
    }
}

/// One filled grid cell.
#[derive(Clone, Copy)]
pub(crate) struct Filled {
    pub(crate) faces: [bool; 6],
    pub(crate) exit: Option<usize>,
    /// Whether a structural cube fills it.
    structural: bool,
}

/// A layout's cells while it is built.
#[derive(Default)]
pub(crate) struct Grid<'a> {
    pub(crate) filled: HashMap<IVec3, Filled>,
    pub(crate) placements: Vec<Placement<'a>>,
    /// Each mounted docking port's face plane, as its exit step and the
    /// outermost cell index along it: no later part stands in or past it,
    /// so the port stays the hull's foremost point along its own axis.
    port_planes: Vec<(IVec3, i32)>,
}

impl<'a> Grid<'a> {
    /// Whether `oriented` may stand at `anchor`: every cell empty, every
    /// contact socket against socket or blind against blind, nothing fired
    /// into a neighbour, and at least one socket mated.
    pub(crate) fn fits(&self, oriented: &OrientedPart, anchor: IVec3) -> bool {
        let own: HashSet<IVec3> = oriented
            .cells
            .iter()
            .map(|cell| anchor + cell.cell.as_ivec3())
            .collect();
        if own.iter().any(|cell| self.filled.contains_key(cell)) {
            return false;
        }
        if own.iter().any(|cell| {
            self.port_planes
                .iter()
                .any(|(step, plane)| cell.dot(*step) >= *plane)
        }) {
            return false;
        }
        let mut mates = 0;
        for cell in &oriented.cells {
            let at = anchor + cell.cell.as_ivec3();
            for (face, step) in STEPS.iter().enumerate() {
                let beside = at + *step;
                if own.contains(&beside) {
                    continue;
                }
                let Some(other) = self.filled.get(&beside) else {
                    continue;
                };
                if cell.exit == Some(face)
                    || other.exit == Some(face ^ 1)
                    || cell.faces[face] != other.faces[face ^ 1]
                {
                    return false;
                }
                mates += usize::from(cell.faces[face]);
            }
        }
        mates > 0
    }

    /// Whether `oriented` at `anchor` has a structural cube behind every
    /// cell of its back, the face opposite its exit.
    pub(crate) fn backed(&self, oriented: &OrientedPart, anchor: IVec3) -> bool {
        let Some(exit) = oriented.aims else {
            return false;
        };
        let own: HashSet<IVec3> = oriented
            .cells
            .iter()
            .map(|cell| anchor + cell.cell.as_ivec3())
            .collect();
        own.iter().all(|cell| {
            let behind = *cell + STEPS[exit ^ 1];
            own.contains(&behind)
                || self
                    .filled
                    .get(&behind)
                    .is_some_and(|filled| filled.structural)
        })
    }

    /// Put `part` at `anchor`. `structural` marks a structural cube, which a
    /// backed part may stand against.
    pub(crate) fn insert(
        &mut self,
        id: String,
        part: &'a ShipPart,
        oriented: OrientedPart,
        anchor: IVec3,
        structural: bool,
    ) {
        for cell in &oriented.cells {
            self.filled.insert(
                anchor + cell.cell.as_ivec3(),
                Filled {
                    faces: cell.faces,
                    exit: cell.exit,
                    structural,
                },
            );
        }
        self.placements.push(Placement {
            id,
            part,
            oriented,
            anchor,
        });
    }

    /// Take the last placement back out.
    pub(crate) fn pop(&mut self) {
        let placement = self.placements.pop().expect("a placement to take back");
        for cell in &placement.oriented.cells {
            self.filled
                .remove(&(placement.anchor + cell.cell.as_ivec3()));
        }
    }

    /// Whether the last placement blocks an exit lane, its own included.
    pub(crate) fn last_blocks_an_exit(&self) -> bool {
        let (last, ship) = self.placements.split_last().expect("a placement to check");
        let ship: Vec<PlacedPart> = ship.iter().map(Placement::placed).collect();
        placement_blocks_an_exit(&ship, &last.placed())
    }

    /// Whether any of the last `count` placements blocks an exit lane.
    pub(crate) fn any_of_last_blocks_an_exit(&self, count: usize) -> bool {
        let placed: Vec<PlacedPart> = self.placements.iter().map(Placement::placed).collect();
        (placed.len() - count..placed.len()).any(|index| {
            let mut ship = placed.clone();
            let part = ship.remove(index);
            placement_blocks_an_exit(&ship, &part)
        })
    }

    /// Every empty cell beside a filled one on the starboard half or the
    /// centreline, in a fixed order.
    fn surface(&self) -> BTreeSet<[i32; 3]> {
        self.filled
            .keys()
            .flat_map(|cell| STEPS.map(|step| *cell + step))
            .filter(|cell| cell.x >= 0 && !self.filled.contains_key(cell))
            .map(|cell| cell.to_array())
            .collect()
    }

    /// The minimum and maximum filled cells.
    fn bounds(&self) -> (IVec3, IVec3) {
        self.filled
            .keys()
            .fold((IVec3::MAX, IVec3::MIN), |(low, high), cell| {
                (low.min(*cell), high.max(*cell))
            })
    }
}

/// One station's cross-section: `x` in `[-half_width, half_width]` and `y` in
/// `[low, high]`. Every one holds the centre cell, so consecutive stations
/// always share a column of cubes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Section {
    half_width: i32,
    low: i32,
    high: i32,
}

/// The hull a role grows into.
#[derive(Clone, Copy, Debug)]
struct RoleShape {
    /// The spine size, as `(advancement 0, advancement 1)` pairs of cells:
    /// stations, half-width and half-height of the body.
    spine: [(f32, f32); 3],
    /// The fewest stations per cell of body width, read where the nose ends
    /// and before the body's waist, shoulder or flare. A plan lengthens a
    /// spine to it, so a hull reads long at every size its ceiling allows.
    min_aspect: f32,
    /// Whether a minority of hulls is drawn compact: shorter and a cell
    /// wider.
    compact: bool,
}

/// The hull `role` grows into. Every role is long and thin; the working and
/// fighting roles are deeper, not wider.
fn role_shape(role: ShipRoleType) -> RoleShape {
    let (spine, min_aspect, compact) = match role {
        // A clean, narrow fuselage.
        ShipRoleType::Civilian => ([(8.0, 40.0), (1.0, 1.5), (0.0, 1.0)], 2.5, true),
        // A long working hull, a cell deep above and below its keel.
        ShipRoleType::Industrial => ([(8.0, 44.0), (1.0, 2.0), (1.0, 2.0)], 2.5, false),
        // Rough and short.
        ShipRoleType::Scavenger => ([(6.0, 24.0), (1.0, 2.0), (0.0, 1.0)], 2.0, true),
        // Dense and the longest.
        ShipRoleType::Armored => ([(9.0, 52.0), (1.0, 2.0), (1.0, 2.0)], 3.0, false),
    };
    RoleShape {
        spine,
        min_aspect,
        compact,
    }
}

/// How a weapon may point. A turret traverses, so any outward face but aft
/// serves; a fixed bore fires forward only.
fn weapon_aim(kind: &SectionKind, aims: Option<usize>) -> Option<u32> {
    let turret = matches!(kind, SectionKind::Turret(_));
    match aims? {
        FORWARD if !turret => Some(3),
        _ if !turret => None,
        DORSAL => Some(3),
        STARBOARD | PORT => Some(2),
        VENTRAL | FORWARD => Some(1),
        _ => None,
    }
}

/// How a docking port may point: out of the hull's side.
fn flank_aim(_: &SectionKind, aims: Option<usize>) -> Option<u32> {
    matches!(aims?, STARBOARD | PORT).then_some(1)
}

/// How a cargo intake may point: up best, else down. Never out of a side: the
/// docking ports open there, and a berthed hull parks across the flank, see
/// [`intake_in_dock_approach`].
fn intake_aim(_: &SectionKind, aims: Option<usize>) -> Option<u32> {
    match aims? {
        DORSAL => Some(2),
        VENTRAL => Some(1),
        _ => None,
    }
}

/// How a mining beam may point: forward best, so the ship faces the rock it
/// cuts, then up or down, then out of a side.
fn mining_aim(_: &SectionKind, aims: Option<usize>) -> Option<u32> {
    match aims? {
        FORWARD => Some(3),
        DORSAL | VENTRAL => Some(2),
        STARBOARD | PORT => Some(1),
        _ => None,
    }
}

/// How a required mining beam may point: out of the bow only, see
/// [`ShipMiningType::Required`].
fn bow_mining_aim(_: &SectionKind, aims: Option<usize>) -> Option<u32> {
    (aims? == FORWARD).then_some(1)
}

impl From<ShipMeasureShortfallType> for ShipLayoutConstraintType {
    fn from(shortfall: ShipMeasureShortfallType) -> Self {
        match shortfall {
            ShipMeasureShortfallType::Underpowered { thrust, needed } => {
                Self::Underpowered { thrust, needed }
            }
            ShipMeasureShortfallType::Undercontrolled {
                controllers,
                needed,
            } => Self::Undercontrolled {
                controllers,
                needed,
            },
        }
    }
}

/// How many stations of a spine `length` long the nose takes under the nose
/// divisor `nose`, see [`BuildDoctrine::nose`].
fn nose_length(length: i32, nose: i32) -> i32 {
    1 + length / nose
}

/// How one hull lays its second palette cube over the spine. The third, when
/// the palette has one, trims the nose and the stern.
#[derive(Clone, Copy, Debug)]
struct HullPattern {
    pattern: CubePatternType,
    /// Ring width in stations, from the doctrine.
    ring_width: i32,
    /// The station the first ring is shifted by, `0..ring_width`.
    ring_offset: i32,
}

impl HullPattern {
    fn draw(doctrine: &BuildDoctrine, stream: &mut SeedStream) -> Self {
        let pattern = doctrine.hull_pattern(stream.unit());
        let ring_width = doctrine.ring_width;
        let ring_offset = (stream.unit() * ring_width as f32) as i32;
        Self {
            pattern,
            ring_width,
            ring_offset,
        }
    }

    /// The palette index of the spine cell `cell` of `stations`, whose nose
    /// takes `nose` stations, for a palette of `size` cubes. A function of
    /// `|x|`, so the spine stays its own mirror image.
    fn cube(self, stations: &[Section], nose: i32, cell: IVec3, size: usize) -> usize {
        let length = stations.len() as i32;
        if size >= 3 && (cell.z < nose || cell.z == length - 1) {
            return 2;
        }
        let station = stations[cell.z as usize];
        let second = match self.pattern {
            CubePatternType::Rings => ((cell.z + self.ring_offset) / self.ring_width) % 2 == 1,
            CubePatternType::Deck => cell.y > 0,
            CubePatternType::Shell => {
                cell.x.abs() == station.half_width
                    || cell.y == station.low
                    || cell.y == station.high
            }
        };
        usize::from(size >= 2 && second)
    }
}

/// One bank of copies of one drive behind the stern: `columns` across, an
/// odd count around a centre column or an even count of mirrored pairs, and
/// `rows` stacked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DriveBank {
    columns: i32,
    rows: i32,
}

impl DriveBank {
    /// The one drive or the one pair a layout starts from.
    fn first(layout: ShipDriveLayoutType) -> Self {
        let columns = match layout {
            ShipDriveLayoutType::CenteredSingle => 1,
            ShipDriveLayoutType::MirroredPair => 2,
        };
        Self { columns, rows: 1 }
    }

    fn drives(self) -> i32 {
        self.columns * self.rows
    }

    /// The smallest bank at least this large that holds `drives` drives of
    /// `span` cells: widened by a pair or raised by a row, whichever keeps it
    /// squarer. A drive with no mirrored twin only stacks.
    fn holding(mut self, drives: i32, span: IVec3, pairs: bool) -> Self {
        while self.drives() < drives {
            if pairs && self.columns * span.x <= self.rows * span.y {
                self.columns += 2;
            } else {
                self.rows += 1;
            }
        }
        self
    }

    /// The stern station the bank mates to.
    fn stern(self, layout: ShipDriveLayoutType, span: IVec3) -> Section {
        let height = self.rows * span.y;
        let low = -(height - 1) / 2;
        Section {
            half_width: match layout {
                ShipDriveLayoutType::CenteredSingle => (self.columns * span.x - 1) / 2,
                ShipDriveLayoutType::MirroredPair => self.columns / 2 * span.x,
            },
            low,
            high: low + height - 1,
        }
    }
}

/// The drive a layout draws, turned to fire aft.
struct DrivePlan<'a> {
    part: &'a ShipPart,
    /// The drive on the centreline or the starboard side.
    starboard: OrientedPart,
    /// Its mirrored twin, when the drive has one.
    port: Option<OrientedPart>,
    layout: ShipDriveLayoutType,
}

/// Centreline cells inside the spine for `count` flight computers: the first
/// a quarter back from the bow, the rest spread along the keel, then above
/// and below it. Fewer when the spine has too few. The nose and the stern
/// hold none.
fn bridges(stations: &[Section], count: usize) -> Vec<IVec3> {
    let length = stations.len() as i32;
    let first = IVec3::new(0, 0, (length / 4).max(1));
    let keel: Vec<IVec3> = (1..length - 1)
        .map(|z| IVec3::new(0, 0, z))
        .filter(|cell| *cell != first)
        .collect();
    let beside: Vec<IVec3> = (1..length - 1)
        .flat_map(|z| {
            let station = stations[z as usize];
            (station.low..=station.high)
                .filter(|y| *y != 0)
                .map(move |y| IVec3::new(0, y, z))
        })
        .collect();
    let mut cells = vec![first];
    for pool in [keel, beside] {
        let wanted = count.saturating_sub(cells.len()).min(pool.len());
        cells.extend((0..wanted).map(|index| pool[(2 * index + 1) * pool.len() / (2 * wanted)]));
    }
    cells.truncate(count);
    cells
}

/// The slot of the primary flight computer: the first, a quarter back from
/// the bow where it fits there.
const PRIMARY_CONTROLLER_SLOT: &str = "controller_0";

/// The most cubes one arm of a spare drive pair grows out of the hull: wide
/// enough to clear the beam of a generated hull behind it.
const MAX_SPARE_DRIVE_ARM: i32 = 8;

/// How a spare drive may point: aft only, like the bank behind the stern.
fn aft_aim(_: &SectionKind, aims: Option<usize>) -> Option<u32> {
    (aims? == AFT).then_some(1)
}

/// A flight computer fires nowhere and may stand anywhere it mates.
fn controller_aim(_: &SectionKind, aims: Option<usize>) -> Option<u32> {
    aims.is_none().then_some(1)
}

/// One layout attempt.
struct Draw<'a> {
    snapshot: &'a ShipPartSnapshot,
    request: ShipLayoutRequest,
    /// The request's civilization's.
    doctrine: BuildDoctrine,
    attempt: u32,
    /// The mining beams the request carries: 0, 1 or 2.
    beams: u32,
}

impl<'a> Draw<'a> {
    fn new(
        snapshot: &'a ShipPartSnapshot,
        request: ShipLayoutRequest,
        attempt: u32,
        beams: u32,
    ) -> Self {
        Self {
            snapshot,
            request,
            doctrine: BuildDoctrine::of(request.civilization),
            attempt,
            beams,
        }
    }

    fn stream(&self, aspect: &[u8]) -> SeedStream {
        stream(self.request, self.attempt, aspect)
    }

    /// The share of mirrored drive pairs where a single drive also fits.
    fn drive_pair(&self) -> f32 {
        match self.request.size {
            ShipSizeType::Advancement => self.doctrine.drive_pair,
            ShipSizeType::Budget { .. } => BUDGET_DRIVE_PAIR,
        }
    }

    /// The nose divisor, see [`BuildDoctrine::nose`].
    fn nose(&self) -> i32 {
        match self.request.size {
            ShipSizeType::Advancement => self.doctrine.nose,
            ShipSizeType::Budget { .. } => BUDGET_NOSE,
        }
    }

    /// The eligible parts of `family` that pass `usable`, in the order this
    /// attempt tries them: the preferred source first for a coherent role,
    /// then the other sources shuffled, each source's parts drawn by weight.
    /// A drive at or above the request's [`tier_floor`] comes before its
    /// source's lower parts; every other family draws by weight alone.
    fn ranked(
        &self,
        family: ShipPartFamilyType,
        preferred: Option<&str>,
        aspect: &[u8],
        usable: impl Fn(&ShipPart) -> bool,
    ) -> Vec<&'a ShipPart> {
        let mut stream = self.stream(aspect);
        let coherent = self.request.role != ShipRoleType::Scavenger;
        // A mining beam follows the request's mining policy; every other
        // family the request's advancement.
        let eligible = match family {
            ShipPartFamilyType::Mining => self.snapshot.mining(
                self.request.role,
                self.request.mining,
                self.request.advancement,
            ),
            _ => self
                .snapshot
                .eligible(self.request.role, family, self.request.advancement),
        };
        let sources: Vec<(&str, Vec<&ShipPart>)> = eligible
            .into_iter()
            .map(|(source, parts)| {
                (
                    source,
                    parts
                        .into_iter()
                        .filter(|part| usable(part))
                        .collect::<Vec<_>>(),
                )
            })
            .filter(|(_, parts)| !parts.is_empty())
            .collect();
        let mut sources = shuffled(sources, &mut stream);
        let floor = (family == ShipPartFamilyType::Thruster).then(|| {
            let parts: Vec<&ShipPart> = sources
                .iter()
                .flat_map(|(_, parts)| parts.iter().copied())
                .collect();
            tier_floor(self.request.advancement, &parts)
        });
        if coherent {
            if let Some(index) = sources
                .iter()
                .position(|(source, _)| Some(*source) == preferred)
            {
                let first = sources.remove(index);
                sources.insert(0, first);
            }
        }
        sources
            .into_iter()
            .flat_map(|(_, parts)| {
                let (tier, lower): (Vec<_>, Vec<_>) = draw_parts(parts, &mut stream)
                    .into_iter()
                    .partition(|part| floor.is_none_or(|floor| part.advancement >= floor));
                tier.into_iter().chain(lower)
            })
            .collect()
    }

    /// Build the ship, growing its drive bank and its flight computers until
    /// they meet its mass's floors.
    fn layout(&self) -> Result<ShipLayout, ShipLayoutConstraintType> {
        let palette = self.palette()?;
        let drive = self.drive(palette[0].source.as_str())?;
        let span = drive.starboard.span.as_ivec3();
        let SectionKind::Thruster(thruster) = &drive.part.config.kind else {
            unreachable!("a thruster part is a thruster section");
        };
        let mut bank = DriveBank::first(drive.layout);
        let mut controllers = 1;
        let mut short = None;
        loop {
            let (layout, measure) = match self.build(&palette, &drive, bank, controllers) {
                Ok(built) => built,
                // A bank grown past the size ceiling failed on thrust.
                Err(ShipLayoutConstraintType::TooLarge { .. }) if short.is_some() => {
                    return Err(short.expect("a shortfall"));
                }
                Err(constraint) => return Err(constraint),
            };
            let Some(shortfall) = measure.shortfall().map(ShipLayoutConstraintType::from) else {
                return Ok(layout);
            };
            let drives = (measure.needed_thrust() / thruster.magnitude).ceil() as i32;
            let grown = bank.holding(drives, span, drive.port.is_some());
            let needed = controllers.max(measure.needed_controllers());
            if (grown, needed) == (bank, controllers) {
                return Err(shortfall);
            }
            (bank, controllers, short) = (grown, needed, Some(shortfall));
        }
    }

    /// The structural cubes the spine mixes, main cube first: up to
    /// [`STRUCTURAL_PALETTE`] parts in this attempt's order, all from the main
    /// cube's source but on a scavenger.
    fn palette(&self) -> Result<Vec<&'a ShipPart>, ShipLayoutConstraintType> {
        let ranked = self.ranked(ShipPartFamilyType::Hull, None, b"hull", is_structural_cube);
        let main = *ranked
            .first()
            .ok_or(ShipLayoutConstraintType::Unplaced(ShipPartFamilyType::Hull))?;
        let mixed = self.request.role == ShipRoleType::Scavenger;
        Ok(ranked
            .into_iter()
            .filter(|part| mixed || part.source == main.source)
            .take(STRUCTURAL_PALETTE)
            .collect())
    }

    /// The drive, turned to fire aft, and whether its bank centres a column
    /// or pairs. An even-width drive has no centre column, so it only pairs.
    fn drive(&self, source: &str) -> Result<DrivePlan<'a>, ShipLayoutConstraintType> {
        let mut drive_stream = self.stream(b"drive_layout");
        self.ranked(ShipPartFamilyType::Thruster, Some(source), b"drive", |_| {
            true
        })
        .into_iter()
        .find_map(|part| {
            let starboard = cube_rotations()
                .into_iter()
                .filter_map(|rotation| oriented_part(&part.config, rotation).ok())
                .find(|oriented| oriented.aims == Some(AFT))?;
            let port = oriented_part(&part.config, mirror_rotation(starboard.rotation))
                .ok()
                .filter(|port| reflects(&starboard, port));
            let single = starboard.span.x % 2 == 1 && reflects(&starboard, &starboard);
            let layout = match (single, port.is_some()) {
                (true, true) if drive_stream.unit() < self.drive_pair() => {
                    ShipDriveLayoutType::MirroredPair
                }
                (true, _) => ShipDriveLayoutType::CenteredSingle,
                (false, true) => ShipDriveLayoutType::MirroredPair,
                (false, false) => return None,
            };
            Some(DrivePlan {
                part,
                starboard,
                port,
                layout,
            })
        })
        .ok_or(ShipLayoutConstraintType::Unplaced(
            ShipPartFamilyType::Thruster,
        ))
    }

    /// Build the ship with `bank` behind its stern and `controllers` flight
    /// computers.
    fn build(
        &self,
        palette: &[&'a ShipPart],
        drive: &DrivePlan<'a>,
        bank: DriveBank,
        controllers: usize,
    ) -> Result<(ShipLayout, ShipMeasure), ShipLayoutConstraintType> {
        let request = self.request;
        let source = palette[0].source.as_str();
        let cube_cell = oriented_part(&palette[0].config, Quat::IDENTITY)
            .expect("a structural cube stands on the grid");
        let span = drive.starboard.span.as_ivec3();
        let stern = bank.stern(drive.layout, span);

        let intakes = self.ranked(
            ShipPartFamilyType::CargoIntake,
            Some(source),
            b"intake",
            |_| true,
        );
        let docks = self.ranked(ShipPartFamilyType::Docking, Some(source), b"dock", |_| true);

        let stations = self.plan(stern, span.z)?;
        let length = stations.len() as i32;
        let pattern = HullPattern::draw(&self.doctrine, &mut self.stream(b"palette"));
        let nose = nose_length(length, self.nose());
        let cube_at = |cell: IVec3| palette[pattern.cube(&stations, nose, cell, palette.len())];

        // The spine, bow at station 0. The bridge cells are left for the
        // flight computers.
        let bridges = bridges(&stations, controllers);
        let mut grid = Grid::default();
        for (z, section) in stations.iter().enumerate() {
            let z = z as i32;
            for x in -section.half_width..=section.half_width {
                for y in section.low..=section.high {
                    let cell = IVec3::new(x, y, z);
                    if !bridges.contains(&cell) {
                        grid.insert(
                            format!("hull_z{z}_x{}_y{}", signed(x), signed(y)),
                            cube_at(cell),
                            cube_cell.clone(),
                            cell,
                            true,
                        );
                    }
                }
            }
        }

        // The bank behind the stern, row by row, each drive's mount face
        // against the stern station. A centred bank starts from its centre
        // column; a paired one leaves that column open.
        for row in 0..bank.rows {
            let y = stern.low + row * span.y;
            let mut mounts = Vec::new();
            let pairs_from = match drive.layout {
                ShipDriveLayoutType::CenteredSingle => {
                    mounts.push((IVec3::new(-(span.x - 1) / 2, y, length), &drive.starboard));
                    (span.x - 1) / 2 + 1
                }
                ShipDriveLayoutType::MirroredPair => 1,
            };
            for pair in 0..bank.columns / 2 {
                let port = drive
                    .port
                    .as_ref()
                    .expect("a bank with pairs has a mirrored drive");
                let x = pairs_from + pair * span.x;
                mounts.push((IVec3::new(x, y, length), &drive.starboard));
                mounts.push((IVec3::new(-(x + span.x - 1), y, length), port));
            }
            for (anchor, oriented) in mounts {
                if !grid.fits(oriented, anchor) {
                    return Err(ShipLayoutConstraintType::Unplaced(
                        ShipPartFamilyType::Thruster,
                    ));
                }
                grid.insert(
                    format!("drive_x{}_y{}", signed(anchor.x), signed(anchor.y)),
                    drive.part,
                    oriented.clone(),
                    anchor,
                    false,
                );
                if grid.last_blocks_an_exit() {
                    let id = grid.placements.last().expect("the drive").id.clone();
                    return Err(ShipLayoutConstraintType::BlockedExit(id));
                }
            }
        }

        // The flight computers: in the bridge cells where they fit there,
        // otherwise on the hull's surface like any fitting.
        let parts = self.ranked(
            ShipPartFamilyType::Controller,
            Some(source),
            b"controller",
            |_| true,
        );
        for index in 0..controllers {
            let slot = if index == 0 {
                PRIMARY_CONTROLLER_SLOT.to_string()
            } else {
                format!("controller_{index}")
            };
            let bridge = bridges.get(index).copied();
            let inside = bridge.and_then(|bridge| {
                parts.iter().find_map(|part| {
                    cube_rotations()
                        .into_iter()
                        .filter_map(|rotation| oriented_part(&part.config, rotation).ok())
                        .find(|oriented| {
                            oriented.span == UVec3::ONE
                                && reflects(oriented, oriented)
                                && oriented.origin.abs_diff_eq(Vec3::ZERO, GRID_EPSILON)
                                && grid.fits(oriented, bridge)
                        })
                        .map(|oriented| (*part, oriented, bridge))
                })
            });
            if let Some((part, oriented, bridge)) = inside {
                grid.insert(slot, part, oriented, bridge, false);
                continue;
            }
            if let Some(bridge) = bridge {
                grid.insert(
                    format!("hull_z{}_x0_y{}", bridge.z, signed(bridge.y)),
                    cube_at(bridge),
                    cube_cell.clone(),
                    bridge,
                    true,
                );
            }
            let aspect = format!("{slot}_slot");
            if !self.fit(
                &mut grid,
                &parts,
                &slot,
                controller_aim,
                MountType::Mirrored,
                aspect.as_bytes(),
            ) {
                return Err(ShipLayoutConstraintType::Unplaced(
                    ShipPartFamilyType::Controller,
                ));
            }
        }

        // Every ship docks: a mirrored pair of flank ports where one fits,
        // else one port alone, each with its lane clear, cubes across its
        // back and no hull past its face. Mounted before the role equipment,
        // which would otherwise take the outermost flank cells, and every
        // later part stays inside the ports' face planes.
        let docked = [MountType::BackedMirrored, MountType::BackedLone]
            .into_iter()
            .any(|mount| self.fit_dock(&mut grid, &docks, mount));
        if !docked {
            return Err(ShipLayoutConstraintType::Unplaced(
                ShipPartFamilyType::Docking,
            ));
        }

        // Role equipment. Each weapon slot tries the hull's source first on a
        // coherent role, then the parts no earlier slot mounted, in the
        // seeded draw's order.
        let mut mounted: HashSet<&str> = HashSet::new();
        let coherent = request.role != ShipRoleType::Scavenger;
        // A budget mounts one turret alone on the centreline per slot, so
        // its turret count is its slot count. The first slot is required; a
        // later slot that finds no room is left out.
        let slots = request.size.weapon_slots(request.role, request.advancement);
        let (weapon_mount, turrets_only) = match request.size {
            ShipSizeType::Advancement => (MountType::Mirrored, false),
            ShipSizeType::Budget { .. } => (MountType::Centred, true),
        };
        for slot in 0..slots {
            let aspect = format!("weapon_{slot}");
            let mut weapons = self.ranked(
                ShipPartFamilyType::Weapon,
                Some(source),
                aspect.as_bytes(),
                |part| !turrets_only || matches!(part.config.kind, SectionKind::Turret(_)),
            );
            weapons.sort_by_key(|part| {
                (
                    coherent && part.source != source,
                    mounted.contains(part.id()),
                )
            });
            let placed = self.fit(
                &mut grid,
                &weapons,
                &aspect,
                weapon_aim,
                weapon_mount,
                format!("{aspect}_slot").as_bytes(),
            );
            if placed {
                mounted.insert(grid.placements.last().expect("a weapon").part.id());
            } else if slot == 0 {
                return Err(ShipLayoutConstraintType::Unplaced(
                    ShipPartFamilyType::Weapon,
                ));
            }
        }
        if !self.fit(
            &mut grid,
            &intakes,
            "intake",
            intake_aim,
            MountType::BackedMirrored,
            b"intake_slot",
        ) {
            return Err(ShipLayoutConstraintType::Unplaced(
                ShipPartFamilyType::CargoIntake,
            ));
        }

        // The request's mining beams, the full count or none: one on the
        // centreline or a mirrored pair, each lane clear.
        if self.beams > 0 {
            let beams = self.ranked(ShipPartFamilyType::Mining, Some(source), b"mining", |_| {
                true
            });
            let mount = match self.beams {
                1 => MountType::Centred,
                2 => MountType::Paired,
                beams => unreachable!("a request draws 0, 1 or 2 mining beams, not {beams}"),
            };
            let aim = match request.mining {
                ShipMiningType::Drawn => mining_aim,
                ShipMiningType::Required => bow_mining_aim,
            };
            if !self.fit(&mut grid, &beams, "mining", aim, mount, b"mining_slot") {
                return Err(ShipLayoutConstraintType::Unplaced(
                    ShipPartFamilyType::Mining,
                ));
            }
        }

        // A spare drive pair beside the primary flight computer, last, so it
        // takes no room an earlier fitting needs.
        match request.spare_drive {
            ShipSpareDriveType::Without => {}
            ShipSpareDriveType::BesidePrimaryComputer => {
                if !self.fit_spare_drive(&mut grid, drive.part, palette[0]) {
                    return Err(ShipLayoutConstraintType::Unplaced(
                        ShipPartFamilyType::Thruster,
                    ));
                }
            }
        }

        // Centre the ship on its bounds along y and z; x is already the
        // mirror plane.
        let (low, high) = grid.bounds();
        let mut shift = -(low + high).div_euclid(IVec3::splat(2));
        shift.x = 0;
        let sections = grid
            .placements
            .iter()
            .map(|placement| SpaceshipSectionConfig {
                id: placement.id.clone(),
                position: placement.position() + shift.as_vec3(),
                rotation: placement.oriented.rotation,
                source: SectionSource::Prototype {
                    id: placement.part.id().to_string(),
                    patch: default(),
                },
            })
            .collect();

        let measure = ShipMeasure::of(
            grid.placements
                .iter()
                .map(|placement| &placement.part.config),
        );
        Ok((
            ShipLayout {
                design: ShipDesign {
                    sections,
                    // The base voice, not the default: AUTHORED-OR-SILENT
                    // reads an unset cue as a mute hull, and a generated
                    // escort with no `rcs_loop_sound` pushed on its RCS in
                    // silence.
                    voice: ShipVoice::base_voice(),
                },
                look: ShipLook {
                    style: Some(
                        self.snapshot
                            .role_style(self.request.civilization, self.request.role)
                            .to_string(),
                    ),
                    palette: Some(ShipPaletteConfig {
                        id: self.snapshot.palette(self.request.civilization).clone(),
                        role: self.request.role.into(),
                    }),
                },
                drive: drive.layout,
                source: source.to_string(),
                clearance: clearance(low + shift, high + shift),
                attempt: self.attempt,
            },
            measure,
        ))
    }

    /// The spine's stations, bow first, ending in `stern`: a nose that widens
    /// from one cell, a body whose cross-section changes along its length,
    /// and the stern the drive bank mates to. Lengthened to its role's
    /// [`RoleShape::min_aspect`], and shrunk, narrower and flatter first and
    /// shorter last, until the spine and a bank `drive_depth` cells deep fit
    /// the advancement's size ceiling with room for fittings, and its cubes
    /// leave [`FITTING_SECTIONS`] under [`MAX_SHIP_SECTIONS`], or
    /// [`BUDGET_FITTING_SECTIONS`] under a [`ShipSizeType::Budget`].
    fn plan(
        &self,
        stern: Section,
        drive_depth: i32,
    ) -> Result<Vec<Section>, ShipLayoutConstraintType> {
        let request = self.request;
        let mut stream = self.stream(b"shape");
        let advancement = request.advancement.clamp(0.0, 1.0);
        let shape = role_shape(request.role);
        let [length, width, height] = shape
            .spine
            .map(|(low, high)| low + (high - low) * advancement);
        // Most hulls are long; a minority are broad and, on a role that
        // allows it, compact. The body changes along its length: a waist or
        // shoulder at the middle and a taper or flare toward the stern.
        let (scale, cut, middle, aft) = match request.size {
            ShipSizeType::Advancement => {
                let doctrine = self.doctrine;
                let scale = doctrine.scale + BuildDoctrine::SCALE_SPREAD * stream.signed();
                let broad_from = 1.0 - doctrine.broad;
                let cut = HullCutType::of(
                    stream.unit(),
                    broad_from,
                    broad_from - doctrine.compact,
                    shape.compact,
                );
                let middle = [(); 2]
                    .map(|()| doctrine.waist + BuildDoctrine::WAIST_SPREAD * stream.signed());
                let aft = [(); 2].map(|()| {
                    (doctrine.taper + BuildDoctrine::TAPER_SPREAD * stream.signed()).clamp(0.0, 1.0)
                });
                (scale, cut, middle, aft)
            }
            ShipSizeType::Budget { .. } => {
                let scale = BUDGET_SCALE.0 + BUDGET_SCALE.1 * stream.unit();
                let cut = HullCutType::of(
                    stream.unit(),
                    BUDGET_BROAD_FROM,
                    BUDGET_COMPACT_FROM,
                    shape.compact,
                );
                let middle = [stream.signed(), stream.signed()];
                let aft = [stream.unit(), stream.unit()];
                (scale, cut, middle, aft)
            }
        };
        let (length, widen, heighten) = match cut {
            HullCutType::Long => (length * scale, 0, 0),
            HullCutType::Compact => (length * scale * 0.65, 1, 0),
            HullCutType::Broad => (length * scale * 0.85, 1, 1),
        };
        let mut length = (length.round() as i32).max(MIN_STATIONS);
        let mut width = (width.round() as i32).max(1) + widen;
        let mut height = (height.round() as i32).max(0) + heighten;
        let nose = self.nose();

        let ceiling = ship_ceiling(request.advancement);
        let fittings = match request.size {
            ShipSizeType::Advancement => FITTING_SECTIONS,
            ShipSizeType::Budget { .. } => BUDGET_FITTING_SECTIONS,
        };
        let most_sections = section_budget(request.size);
        // Once the ceiling or the section budget has cut the length, the
        // aspect no longer lengthens it: a stern as wide as its drive bank
        // cannot narrow.
        let mut cut = false;
        loop {
            let stations = stations(length, width, height, stern, middle, aft, nose);
            let (low, high) = stations.iter().enumerate().fold(
                (IVec3::MAX, IVec3::MIN),
                |(low, high), (z, section)| {
                    let z = z as i32;
                    (
                        low.min(IVec3::new(-section.half_width, section.low, z)),
                        high.max(IVec3::new(section.half_width, section.high, z)),
                    )
                },
            );
            let high = high.max(IVec3::new(high.x, high.y, length + drive_depth - 1));
            let reach = IVec3::splat(FITTING_REACH);
            let planned = centred_clearance(low - reach, high + reach);
            let cubes: usize = stations
                .iter()
                .map(|section| {
                    ((2 * section.half_width + 1) * (section.high - section.low + 1)) as usize
                })
                .sum();
            if planned.0 <= ceiling.0 && cubes + fittings <= most_sections {
                if cut || length as f32 >= shape.min_aspect * (2 * width + 1) as f32 {
                    return Ok(stations);
                }
                length += 1;
            } else if width > 1 {
                width -= 1;
            } else if height > 0 {
                height -= 1;
            } else if length > MIN_STATIONS {
                length -= 1;
                cut = true;
            } else {
                return Err(ShipLayoutConstraintType::TooLarge {
                    clearance: planned,
                    ceiling,
                });
            }
        }
    }
}

/// The proportion a hull is cut to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HullCutType {
    /// The role's length.
    Long,
    /// Shorter still and a cell wider.
    Compact,
    /// Shorter, a cell wider and a cell deeper.
    Broad,
}

impl HullCutType {
    /// The cut of a `variant` draw in `[0, 1)`: broad from `broad_from`,
    /// compact from `compact_from` below it on a role that `allows_compact`,
    /// long below.
    fn of(variant: f32, broad_from: f32, compact_from: f32, allows_compact: bool) -> Self {
        if variant >= broad_from {
            Self::Broad
        } else if allows_compact && variant >= compact_from {
            Self::Compact
        } else {
            Self::Long
        }
    }
}

/// `length` stations for a body `width` and `height` cells from its centre,
/// ending in `stern`, with a nose of the nose divisor `nose`. `middle` moves
/// the body's half-width and half-height at its middle by up to one cell;
/// `aft` blends them toward the stern's.
fn stations(
    length: i32,
    width: i32,
    height: i32,
    stern: Section,
    middle: [f32; 2],
    aft: [f32; 2],
    nose: i32,
) -> Vec<Section> {
    let nose = nose_length(length, nose);
    let body = length - 1;
    let stern_half = [stern.half_width, (stern.high - stern.low) / 2];
    (0..length)
        .map(|z| {
            if z == length - 1 {
                return stern;
            }
            let [half_width, half_height] = [(width, 0), (height, 1)].map(|(size, axis)| {
                let size = size as f32;
                if z < nose {
                    return (size * z as f32 / nose as f32).round() as i32;
                }
                // 0 at the nose's end, 1 at the stern.
                let t = (z - nose) as f32 / (body - nose).max(1) as f32;
                let bulge = middle[axis] * (1.0 - (2.0 * t - 1.0).abs());
                let towards = aft[axis] * t * t;
                let value = size + bulge + (stern_half[axis] as f32 - size) * towards;
                value.round() as i32
            });
            let floor = usize::from(z >= nose) as i32;
            let half_height = half_height.max(0);
            Section {
                half_width: half_width.max(floor),
                low: -half_height,
                high: half_height,
            }
        })
        .collect()
}

/// How [`Draw::fit`] may mount a part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum MountType {
    /// On the centreline or as a mirrored pair.
    Mirrored,
    /// One part on the centreline.
    Centred,
    /// A mirrored pair.
    Paired,
    /// On the centreline or as a mirrored pair, with a structural cube behind
    /// every cell of each part's back.
    BackedMirrored,
    /// One part with no twin, on the centreline or the starboard half, with a
    /// structural cube behind every cell of its back.
    BackedLone,
}

impl Draw<'_> {
    /// Mount the first of `parts` that fits on the hull's surface as `mount`
    /// allows, where `aim` scores it best and no exit lane is blocked.
    /// Candidates of one score are tried in a seeded order. Returns whether a
    /// part was mounted.
    fn fit<'a>(
        &self,
        grid: &mut Grid<'a>,
        parts: &[&'a ShipPart],
        slot: &str,
        aim: fn(&SectionKind, Option<usize>) -> Option<u32>,
        mount: MountType,
        aspect: &[u8],
    ) -> bool {
        let surface = grid.surface();
        for part in parts {
            let candidates = candidates(grid, &surface, part, aim, mount);
            let mut stream = self.stream(aspect);
            let mut candidates = shuffled(candidates, &mut stream);
            candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.score));
            if place(grid, part, slot, candidates, mount) {
                return true;
            }
        }
        false
    }

    /// Mount the first of `docks` that fits on the hull's surface as `mount`
    /// allows, like [`Self::fit`], at a place where every port it mounts
    /// stands proud of the hull: no section or skin plate past its face
    /// ([`port_behind_hull`]). The ports' face planes then close the grid
    /// to every later part ([`Grid::fits`]), so a mining beam or a spare
    /// drive arm never grows past them. Returns whether a port was mounted.
    fn fit_dock<'a>(&self, grid: &mut Grid<'a>, docks: &[&'a ShipPart], mount: MountType) -> bool {
        let surface = grid.surface();
        for part in docks {
            let candidates = candidates(grid, &surface, part, flank_aim, mount);
            let mut stream = self.stream(b"dock_slot");
            let mut candidates = shuffled(candidates, &mut stream);
            candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.score));
            for candidate in candidates {
                let Some(exit) = candidate.oriented.aims else {
                    continue;
                };
                let step = STEPS[exit];
                let plane = candidate
                    .oriented
                    .cells
                    .iter()
                    .map(|cell| (candidate.anchor + cell.cell.as_ivec3()).dot(step))
                    .max()
                    .expect("a part fills a cell");
                // No filled cell in or past the port's plane: a flank part
                // there is clad outward past the face. A cheap bound before
                // the skin is derived.
                if grid.filled.keys().any(|cell| cell.dot(step) >= plane) {
                    continue;
                }
                let before = grid.placements.len();
                if !place(grid, part, "dock", vec![candidate], mount) {
                    continue;
                }
                if port_behind_hull(&grid_sections(grid), before..grid.placements.len()).is_none() {
                    for placement in &grid.placements[before..] {
                        let exit = placement.oriented.aims.expect("a docking port aims");
                        let step = STEPS[exit];
                        let plane = placement
                            .oriented
                            .cells
                            .iter()
                            .map(|cell| (placement.anchor + cell.cell.as_ivec3()).dot(step))
                            .max()
                            .expect("a part fills a cell");
                        grid.port_planes.push((step, plane));
                    }
                    return true;
                }
                while grid.placements.len() > before {
                    grid.pop();
                }
            }
        }
        false
    }

    /// Mount a mirrored pair of `drive`, turned to fire aft, as near the
    /// primary flight computer along the hull as a clear lane allows: the
    /// piece a structural split keeps then still has a drive. A drive bolts
    /// to an exposed aft face of the hull, or behind the tip of a mirrored
    /// pair of `cube` arms grown out of the hull's surface where that is
    /// nearer. A hull that widens toward its stern has no exposed aft face but
    /// the stern's, and a drive close against its side fires into the wider
    /// hull behind it, so an arm grows, up to [`MAX_SPARE_DRIVE_ARM`] cubes,
    /// until the drive behind its tip fires clear. At one distance a bare
    /// mount goes before an arm, and mounts as near as each other are tried
    /// in a seeded order. Returns whether the pair was mounted.
    fn fit_spare_drive<'a>(
        &self,
        grid: &mut Grid<'a>,
        drive: &'a ShipPart,
        cube: &'a ShipPart,
    ) -> bool {
        enum Spare {
            Bare(Candidate),
            Arm { root: IVec3, out: IVec3 },
        }
        let primary = grid
            .placements
            .iter()
            .find(|placement| placement.id == PRIMARY_CONTROLLER_SLOT)
            .expect("the spare drive pair mounts after the flight computers")
            .anchor
            .z;
        let cube_cell = oriented_part(&cube.config, Quat::IDENTITY)
            .expect("a structural cube stands on the grid");
        let mirror = IVec3::new(-1, 1, 1);
        let surface = grid.surface();
        let bare = candidates(grid, &surface, drive, aft_aim, MountType::Paired);
        // An arm grows straight out of the hull: outboard, up or down from a
        // starboard surface cell, the way that cell faces off the hull.
        let filled = &grid.filled;
        let arms: Vec<(IVec3, IVec3)> = surface
            .iter()
            .map(|cell| IVec3::from_array(*cell))
            .filter(|root| root.x >= 1)
            .flat_map(|root| {
                [IVec3::X, IVec3::Y, IVec3::NEG_Y]
                    .into_iter()
                    .filter(move |out| filled.contains_key(&(root - *out)))
                    .map(move |out| (root, out))
            })
            .collect();
        // A drive turned aft bolts by the face at its anchor's station to the
        // station before it.
        let mut spares: Vec<(i32, Spare)> = shuffled(bare, &mut self.stream(b"spare_drive_slot"))
            .into_iter()
            .map(|candidate| {
                (
                    2 * (candidate.anchor.z - 1 - primary).abs(),
                    Spare::Bare(candidate),
                )
            })
            .chain(
                shuffled(arms, &mut self.stream(b"spare_drive_arm"))
                    .into_iter()
                    .map(|(root, out)| {
                        (2 * (root.z - primary).abs() + 1, Spare::Arm { root, out })
                    }),
            )
            .collect();
        spares.sort_by_key(|(distance, _)| *distance);

        for (_, spare) in spares {
            let (root, out) = match spare {
                Spare::Bare(candidate) => {
                    if place(
                        grid,
                        drive,
                        "spare_drive",
                        vec![candidate],
                        MountType::Paired,
                    ) {
                        return true;
                    }
                    continue;
                }
                Spare::Arm { root, out } => (root, out),
            };
            let mut length = 0;
            let mounted = loop {
                let tip = root + out * length;
                if length == MAX_SPARE_DRIVE_ARM
                    || !grid.fits(&cube_cell, tip)
                    || !grid.fits(&cube_cell, tip * mirror)
                {
                    break false;
                }
                for (side, cell) in [("starboard", tip), ("port", tip * mirror)] {
                    grid.insert(
                        format!("spare_drive_arm_{length}_{side}"),
                        cube,
                        cube_cell.clone(),
                        cell,
                        true,
                    );
                }
                length += 1;
                // Only a drive over the cell behind the tip bolts to it. The
                // lane checks run once one can stand there: each walks the
                // whole ship, and most tips have no such drive.
                let behind = BTreeSet::from([(tip + IVec3::Z).to_array()]);
                let mounts = candidates(grid, &behind, drive, aft_aim, MountType::Paired);
                if !mounts.is_empty()
                    && !grid.any_of_last_blocks_an_exit(2 * length as usize)
                    && place(grid, drive, "spare_drive", mounts, MountType::Paired)
                {
                    break true;
                }
            };
            if mounted {
                return true;
            }
            for _ in 0..2 * length {
                grid.pop();
            }
        }
        false
    }
}

/// One way a part may stand on a hull's surface: its aim score, its
/// orientation, its mirrored twin when it has one, and its anchor cell.
struct Candidate {
    score: u32,
    oriented: OrientedPart,
    port: Option<OrientedPart>,
    anchor: IVec3,
}

/// Every way `part` may stand on `surface` as `mount` allows, scored by
/// `aim`, in rotation then anchor order.
fn candidates(
    grid: &Grid<'_>,
    surface: &BTreeSet<[i32; 3]>,
    part: &ShipPart,
    aim: fn(&SectionKind, Option<usize>) -> Option<u32>,
    mount: MountType,
) -> Vec<Candidate> {
    let backed = matches!(mount, MountType::BackedMirrored | MountType::BackedLone);
    let mut candidates = Vec::new();
    for rotation in cube_rotations() {
        let Ok(oriented) = oriented_part(&part.config, rotation) else {
            continue;
        };
        let Some(score) = aim(&part.config.kind, oriented.aims) else {
            continue;
        };
        let span = oriented.span.as_ivec3();
        let centred = reflects(&oriented, &oriented);
        let port = oriented_part(&part.config, mirror_rotation(rotation))
            .ok()
            .filter(|port| reflects(&oriented, port));
        let mut anchors = BTreeSet::new();
        for cell in surface {
            for own in &oriented.cells {
                let anchor = IVec3::from_array(*cell) - own.cell.as_ivec3();
                let on_centreline = anchor.x == -(anchor.x + span.x - 1);
                let starboard = anchor.x >= 1;
                let paired = starboard && port.is_some();
                let admitted = match mount {
                    MountType::BackedLone => anchor.x >= 0,
                    MountType::Centred => on_centreline && centred,
                    MountType::Paired => paired,
                    MountType::Mirrored | MountType::BackedMirrored => {
                        (on_centreline && centred) || paired
                    }
                };
                if admitted {
                    anchors.insert(anchor.to_array());
                }
            }
        }
        for anchor in anchors {
            let anchor = IVec3::from_array(anchor);
            if grid.fits(&oriented, anchor) && (!backed || grid.backed(&oriented, anchor)) {
                candidates.push(Candidate {
                    score,
                    oriented: oriented.clone(),
                    port: port.clone(),
                    anchor,
                });
            }
        }
    }
    candidates
}

/// The sections of `grid` as a design places them.
fn grid_sections(grid: &Grid<'_>) -> Vec<DesignSection> {
    grid.placements
        .iter()
        .map(|placement| DesignSection {
            id: placement.id.clone(),
            position: placement.position(),
            rotation: placement.oriented.rotation,
            config: placement.part.config.clone(),
        })
        .collect()
}

/// The first of the docking ports `ports` (indices into `sections`) the hull
/// stands past, including skin plates: the port is not the hull's foremost point along its own axis
/// ([`PortExtent::front`] below zero). `None` when every port stands proud.
fn port_behind_hull(
    sections: &[DesignSection],
    ports: impl IntoIterator<Item = usize>,
) -> Option<usize> {
    let corners: Vec<Vec3> = design_envelope(sections, true, (Vec3::ZERO, Quat::IDENTITY))
        .into_iter()
        .flat_map(box_corners)
        .collect();
    ports.into_iter().find(|&port| {
        let section = &sections[port];
        PortExtent::measure(
            PortPose::of_section(section.position, section.rotation),
            corners.iter().copied(),
        )
        .is_none_or(|extent| extent.front < -GRID_EPSILON)
    })
}

/// Mount `part` at the first of `candidates` whose lanes stay clear, with
/// its mirrored twin for a starboard anchor unless `mount` is lone. Returns
/// whether it was mounted.
fn place<'a>(
    grid: &mut Grid<'a>,
    part: &'a ShipPart,
    slot: &str,
    candidates: Vec<Candidate>,
    mount: MountType,
) -> bool {
    let backed = matches!(mount, MountType::BackedMirrored | MountType::BackedLone);
    let lone = mount == MountType::BackedLone;
    for Candidate {
        oriented,
        port,
        anchor,
        ..
    } in candidates
    {
        let span = oriented.span.as_ivec3();
        if anchor.x >= 1 && !lone {
            let port = port.expect("a starboard candidate pairs");
            let port_anchor = IVec3::new(-(anchor.x + span.x - 1), anchor.y, anchor.z);
            grid.insert(format!("{slot}_starboard"), part, oriented, anchor, false);
            if grid.last_blocks_an_exit() {
                grid.pop();
                continue;
            }
            if !grid.fits(&port, port_anchor) || (backed && !grid.backed(&port, port_anchor)) {
                grid.pop();
                continue;
            }
            grid.insert(format!("{slot}_port"), part, port, port_anchor, false);
            if grid.last_blocks_an_exit() {
                grid.pop();
                grid.pop();
                continue;
            }
        } else {
            grid.insert(slot.to_string(), part, oriented, anchor, false);
            if grid.last_blocks_an_exit() {
                grid.pop();
                continue;
            }
        }
        return true;
    }
    false
}

/// Every constraint an intact generated design must hold, in the order they
/// are checked.
fn check(
    snapshot: &ShipPartSnapshot,
    request: ShipLayoutRequest,
    design: &ShipDesign,
) -> Result<(), ShipLayoutConstraintType> {
    use ShipLayoutConstraintType as Constraint;

    // The plan budgets cubes plus a fitting reserve; a body with more
    // fittings than the reserve can still pass the budget once fitted.
    let budget = section_budget(request.size);
    if design.sections.len() > budget {
        return Err(Constraint::TooManySections {
            sections: design.sections.len(),
            budget,
        });
    }
    let (resolved, bounds) = resolve_and_mate(snapshot, request, design)?;
    let docks = resolved
        .iter()
        .filter(|part| part.family == ShipPartFamilyType::Docking)
        .count();
    for (section, part) in design.sections.iter().zip(&resolved) {
        // A ship with one docking port carries it with no mirror image.
        if part.family == ShipPartFamilyType::Docking && docks == 1 {
            continue;
        }
        let image = section.position * Vec3::new(-1.0, 1.0, 1.0);
        let oriented = oriented_part(&part.config, section.rotation)
            .expect("a snapshot part at a generated rotation stands on the grid");
        let twin = design
            .sections
            .iter()
            .zip(&resolved)
            .any(|(other, other_part)| {
                prototype_of(other) == prototype_of(section)
                    && other.position.abs_diff_eq(image, GRID_EPSILON)
                    && oriented_part(&other_part.config, other.rotation)
                        .is_ok_and(|other| reflects(&oriented, &other))
            });
        if !twin {
            return Err(Constraint::Asymmetric(section.id.clone()));
        }
    }

    let (cells, cubes) = filled_cells(snapshot, design);
    for (section, part) in design.sections.iter().zip(&resolved) {
        if part.family == ShipPartFamilyType::CargoIntake && !backed(&cubes, part, section) {
            return Err(Constraint::UnbackedIntake(section.id.clone()));
        }
        if part.family == ShipPartFamilyType::Docking && !side_backed(&cubes, part, section) {
            return Err(Constraint::UnbackedDock(section.id.clone()));
        }
    }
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
    let ports = resolved
        .iter()
        .enumerate()
        .filter(|(_, part)| part.family == ShipPartFamilyType::Docking)
        .map(|(index, _)| index);
    if let Some(port) = port_behind_hull(&sections, ports) {
        return Err(Constraint::PortBehindHull(sections[port].id.clone()));
    }

    let placed: Vec<RefitPlacedSection<'_>> = design
        .sections
        .iter()
        .zip(&resolved)
        .map(|(section, part)| RefitPlacedSection {
            position: section.position,
            rotation: section.rotation,
            config: &part.config,
            working: true,
        })
        .collect();
    if let Some((intake, _)) = intake_in_dock_approach(&placed) {
        return Err(Constraint::IntakeInDockApproach(
            design.sections[intake].id.clone(),
        ));
    }

    connected_and_clear(request, design, &resolved, bounds)?;
    if let Some(shortfall) = ShipMeasure::of(resolved.iter().map(|part| &part.config)).shortfall() {
        return Err(shortfall.into());
    }
    let loose: BTreeSet<[i32; 3]> = cubes
        .difference(&dock_backing(snapshot, design))
        .copied()
        .collect();
    if wreck_floor(&cells, &loose, 1) == 0 {
        return Err(Constraint::Unruinable);
    }
    Ok(())
}

/// Whether `section`, a `part`, opens out of the hull's side with a
/// structural cube of `cubes` behind every cell of its back.
fn side_backed(
    cubes: &BTreeSet<[i32; 3]>,
    part: &ShipPart,
    section: &SpaceshipSectionConfig,
) -> bool {
    side_back(part, section)
        .is_some_and(|back| back.iter().all(|cell| cubes.contains(&cell.to_array())))
}

/// Whether `section`, a `part`, opens out of the hull with a structural cube
/// of `cubes` behind every cell of its back.
fn backed(cubes: &BTreeSet<[i32; 3]>, part: &ShipPart, section: &SpaceshipSectionConfig) -> bool {
    back(part, section)
        .is_some_and(|(_, back)| back.iter().all(|cell| cubes.contains(&cell.to_array())))
}

/// The cells behind the back of `section`, a `part`, outside its own cells,
/// or `None` when it does not open out of the hull's side.
fn side_back(part: &ShipPart, section: &SpaceshipSectionConfig) -> Option<Vec<IVec3>> {
    back(part, section)
        .filter(|(exit, _)| matches!(*exit, STARBOARD | PORT))
        .map(|(_, back)| back)
}

/// The exit `section`, a `part`, opens through and the cells behind its back,
/// outside its own cells, or `None` when it opens through no face.
fn back(part: &ShipPart, section: &SpaceshipSectionConfig) -> Option<(usize, Vec<IVec3>)> {
    let oriented = oriented_part(&part.config, section.rotation)
        .expect("a snapshot part at a generated rotation stands on the grid");
    let exit = oriented.aims?;
    let anchor = (section.position - oriented.origin).round().as_ivec3();
    let own: HashSet<IVec3> = oriented
        .cells
        .iter()
        .map(|cell| anchor + cell.cell.as_ivec3())
        .collect();
    Some((
        exit,
        own.iter()
            .map(|cell| *cell + STEPS[exit ^ 1])
            .filter(|behind| !own.contains(behind))
            .collect(),
    ))
}

/// Every constraint a wreck of `intact` must hold: an intact ship's, but for
/// its mirror symmetry, plus `needed` omissions off its mirror image. Its
/// omissions keep the intact cell bounds and every docking port's backing,
/// and remove structural cubes only; any of those failing is a generator
/// fault, not a failed layout.
fn check_wreck(
    snapshot: &ShipPartSnapshot,
    request: ShipLayoutRequest,
    intact: &ShipDesign,
    design: &ShipDesign,
    needed: usize,
) -> Result<(), ShipLayoutConstraintType> {
    let (resolved, bounds) = resolve_and_mate(snapshot, request, design)?;
    connected_and_clear(request, design, &resolved, bounds)?;

    let (intact_parts, intact_bounds) = resolve_and_mate(snapshot, request, intact)
        .expect("a wreck is ruined from a valid intact design");
    assert_eq!(
        bounds, intact_bounds,
        "a wreck keeps its intact cell bounds"
    );
    let kept: HashSet<&str> = design
        .sections
        .iter()
        .map(|section| section.id.as_str())
        .collect();
    let mut omitted = 0;
    for (section, part) in intact.sections.iter().zip(&intact_parts) {
        if kept.contains(section.id.as_str()) {
            continue;
        }
        assert!(
            is_structural_cube(part),
            "a wreck omits structural cubes only, not '{}'",
            section.id
        );
        let image = section.position * Vec3::new(-1.0, 1.0, 1.0);
        omitted += usize::from(
            design
                .sections
                .iter()
                .any(|other| other.position.abs_diff_eq(image, GRID_EPSILON)),
        );
    }
    let (_, cubes) = filled_cells(snapshot, design);
    for (section, part) in design.sections.iter().zip(&resolved) {
        assert!(
            part.family != ShipPartFamilyType::Docking || side_backed(&cubes, part, section),
            "a wreck keeps the cubes across docking port '{}'",
            section.id
        );
    }
    if omitted < needed {
        return Err(ShipLayoutConstraintType::Unruined { omitted, needed });
    }
    Ok(())
}

/// The part of every section of `design` and the minimum and maximum cells
/// they fill: unique section ids, usable and eligible prototypes, the role's
/// families, no shared cell and mated contacts.
fn resolve_and_mate<'a>(
    snapshot: &'a ShipPartSnapshot,
    request: ShipLayoutRequest,
    design: &ShipDesign,
) -> Result<(Vec<&'a ShipPart>, (IVec3, IVec3)), ShipLayoutConstraintType> {
    use ShipLayoutConstraintType as Constraint;

    let mut ids = HashSet::new();
    for section in &design.sections {
        if !ids.insert(section.id.as_str()) {
            return Err(Constraint::DuplicateSectionId(section.id.clone()));
        }
    }

    let parts: HashMap<&str, &ShipPart> = snapshot
        .parts()
        .iter()
        .map(|part| (part.id(), part))
        .collect();
    let mut resolved = Vec::with_capacity(design.sections.len());
    for section in &design.sections {
        let prototype = match &section.source {
            SectionSource::Prototype { id, .. } => id.as_str(),
            SectionSource::Inline(config) => config.base.id.as_str(),
        };
        let part = match (&section.source, parts.get(prototype)) {
            (SectionSource::Prototype { .. }, Some(part)) => *part,
            _ => {
                return Err(Constraint::UnknownPrototype {
                    section: section.id.clone(),
                    prototype: prototype.to_string(),
                });
            }
        };
        let ceiling = match part.family {
            ShipPartFamilyType::Mining => {
                snapshot.mining_advancement(request.role, request.mining, request.advancement)
            }
            _ => request.advancement,
        };
        if part.advancement > ceiling {
            return Err(Constraint::AboveAdvancement(section.id.clone()));
        }
        if !part.family.allowed_on(request.role) {
            return Err(Constraint::ForbiddenPart {
                section: section.id.clone(),
                family: part.family,
            });
        }
        resolved.push(part);
    }
    for family in ShipPartFamilyType::ALL {
        if family.required_by(request.role) && !resolved.iter().any(|part| part.family == family) {
            return Err(Constraint::MissingPart(family));
        }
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

    let bounds = filled
        .keys()
        .fold((IVec3::MAX, IVec3::MIN), |(low, high), cell| {
            (low.min(*cell), high.max(*cell))
        });
    Ok((resolved, bounds))
}

/// The constraints after the parts mate: one connected socket graph, clear
/// exit lanes and the advancement's size ceiling.
fn connected_and_clear(
    request: ShipLayoutRequest,
    design: &ShipDesign,
    resolved: &[&ShipPart],
    (low, high): (IVec3, IVec3),
) -> Result<(), ShipLayoutConstraintType> {
    use ShipLayoutConstraintType as Constraint;

    let links: Vec<PlacedSectionLinkPoints> = design
        .sections
        .iter()
        .zip(resolved)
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
        .zip(resolved)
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

    let clearance = clearance(low, high);
    let ceiling = ship_ceiling(request.advancement);
    if clearance.0 > ceiling.0 {
        return Err(Constraint::TooLarge { clearance, ceiling });
    }
    Ok(())
}

/// The prototype id a section names, or `None` for an inline section.
fn prototype_of(section: &SpaceshipSectionConfig) -> Option<&str> {
    match &section.source {
        SectionSource::Prototype { id, .. } => Some(id),
        SectionSource::Inline(_) => None,
    }
}

/// The ship-part packs the tests and the `test-support` save fixture arm a
/// world over: a weak and a strong part of every family, and a mod.
#[cfg(any(test, feature = "test-support"))]
pub(crate) mod fixture {
    use nova_events::prelude::MetersPerSecond;
    #[cfg(test)]
    use nova_gameplay::prelude::GameResearchTree;
    use nova_ship::prelude::{
        BaseSectionConfig, CargoIntakeSectionConfig, ControllerSectionConfig, DockingSectionConfig,
        FactionPaletteConfig, HullSectionConfig, LinkPoint, MiningSectionConfig, MuzzleConfig,
        PaletteRoleStylesConfig, SectionCollider, ThrusterSectionConfig, TurretSectionConfig,
        CELL_FACES, MIN_FACTION_PALETTES,
    };

    use super::*;
    use crate::ship_parts::ShipPartPack;

    pub(crate) fn section_recipes(packs: &[ShipPartPack]) -> nova_gameplay::prelude::GameRecipes {
        use nova_gameplay::prelude::{GameRecipes, RecipeDesign, RecipeOutput};
        GameRecipes::new(packs.iter().flat_map(|pack| &pack.sections).map(|config| {
            RecipeDesign {
                id: format!("fixture/assemble_{}", config.base.id)
                    .as_str()
                    .into(),
                inputs: vec![("base/Panel".into(), 1)],
                output: RecipeOutput::Section(config.base.id.clone()),
                duration_secs: None,
            }
        }))
    }

    #[cfg(test)]
    pub(crate) fn progression(groups: &[&[&str]]) -> GameResearchTree {
        use nova_gameplay::prelude::{ResearchEffectType, ResearchNodeDesign};
        GameResearchTree::new(groups.iter().enumerate().map(|(depth, sections)| {
            ResearchNodeDesign {
                id: format!("fixture/depth_{depth}").as_str().into(),
                name: format!("Depth {depth}"),
                about: "Unlocks fixture parts.".to_owned(),
                needs: (depth > 0)
                    .then(|| format!("fixture/depth_{}", depth - 1).as_str().into())
                    .into_iter()
                    .collect(),
                costs: vec![nova_gameplay::prelude::ResearchCostLine {
                    item: "base/ResearchPack".into(),
                    count: 1,
                    duration_secs: 1.0,
                }],
                effects: sections
                    .iter()
                    .map(|id| {
                        ResearchEffectType::UnlockRecipe(
                            format!("fixture/assemble_{id}").as_str().into(),
                        )
                    })
                    .collect(),
                repeats: false,
                repeat_scale: None,
            }
        }))
    }

    /// The fewest palettes a snapshot takes, by id and role styles: a
    /// generated hull names one and wears its role's style, and nothing in a
    /// test that names it reads its colours. Each palette dresses a role in
    /// its own style, so a hull that wears another palette's style shows.
    pub(crate) fn palettes() -> Vec<FactionPaletteConfig> {
        (0..MIN_FACTION_PALETTES)
            .map(|index| FactionPaletteConfig {
                id: format!("palette_{index}").as_str().into(),
                styles: PaletteRoleStylesConfig {
                    civilian: format!("civilian_{index}"),
                    industrial: format!("industrial_{index}"),
                    scavenger: format!("scavenger_{index}"),
                    armored: format!("armored_{index}"),
                    station: format!("station_{index}"),
                },
                ..Default::default()
            })
            .collect()
    }

    /// A block of `size` cells open from `advancement` with the common draw
    /// weight and a socket on the centre of every cell face it shows on each
    /// of `faces`.
    pub(crate) fn block(
        id: &str,
        health: f32,
        _advancement: f32,
        kind: SectionKind,
        size: UVec3,
        faces: &[Vec3],
    ) -> SectionConfig {
        let extent = size.as_vec3();
        let mut link_points = Vec::new();
        for x in 0..size.x {
            for y in 0..size.y {
                for z in 0..size.z {
                    let centre = UVec3::new(x, y, z).as_vec3() - (extent - Vec3::ONE) * 0.5;
                    for face in faces {
                        let outer = (centre + *face).abs().cmpgt(extent * 0.5).any();
                        if outer {
                            link_points.push(LinkPoint {
                                id: format!("link_{}", link_points.len()),
                                position: centre + *face * 0.5,
                                normal: *face,
                            });
                        }
                    }
                }
            }
        }
        SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                health,

                collider: (size != UVec3::ONE).then_some(SectionCollider::Cuboid { size: extent }),
                link_points,
                ..default()
            },
            kind,
        }
    }

    const ALL_FACES: [Vec3; 6] = CELL_FACES;

    pub(crate) fn cube(id: &str, health: f32, advancement: f32) -> SectionConfig {
        let kind = SectionKind::Hull(HullSectionConfig::default());
        block(id, health, advancement, kind, UVec3::ONE, &ALL_FACES)
    }

    pub(crate) fn controller(id: &str) -> SectionConfig {
        let kind = SectionKind::Controller(ControllerSectionConfig::default());
        block(id, 100.0, 0.0, kind, UVec3::ONE, &ALL_FACES)
    }

    pub(crate) fn drive(id: &str, magnitude: f32, size: UVec3, advancement: f32) -> SectionConfig {
        let kind = SectionKind::Thruster(ThrusterSectionConfig {
            magnitude,
            ..default()
        });
        block(id, 100.0, advancement, kind, size, &[Vec3::NEG_Z])
    }

    pub(crate) fn turret(id: &str, fire_rate: f32, advancement: f32) -> SectionConfig {
        let mut turret = TurretSectionConfig {
            ammo: "base/PdcRound".into(),
            bullet_damage: 10.0,
            ..default()
        };
        turret.root.muzzle = Some(MuzzleConfig {
            id: "muzzle".to_string(),
            fire_rate,
            muzzle_effect: None,
        });
        block(
            id,
            100.0,
            advancement,
            SectionKind::Turret(turret),
            UVec3::ONE,
            &[Vec3::NEG_Y],
        )
    }

    pub(crate) fn intake(id: &str) -> SectionConfig {
        let kind = SectionKind::CargoIntake(CargoIntakeSectionConfig {
            render_mesh: "intake.glb#Scene0".into(),
            render_mesh_transform: None,
            canister_mesh: "canister.glb#Scene0".into(),
            door_sound: "door.wav".into(),
            eject_sound: "eject.wav".into(),
            take_sound: "take.wav".into(),
            capture_gap: Meters(1.0),
            aperture_width: Meters(8.0),
            aperture_height: Meters(8.0),
            eject_speed: MetersPerSecond(3.0),
            pull_range: Meters(40.0),
            pull_speed: MetersPerSecond(5.0),
        });
        let faces = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z];
        block(id, 100.0, 0.0, kind, UVec3::new(3, 2, 1), &faces)
    }

    /// A port with a socket on each of `faces`; it docks through -Z.
    pub(crate) fn dock(id: &str, faces: &[Vec3]) -> SectionConfig {
        let kind = SectionKind::Docking(DockingSectionConfig::default());
        block(id, 90.0, 0.0, kind, UVec3::ONE, faces)
    }

    /// A one-cell mining beam open from `advancement` with a socket on each
    /// of `faces`; it fires through -Z.
    pub(crate) fn mining(
        id: &str,
        carve_radius_cells: f32,
        faces: &[Vec3],
        advancement: f32,
    ) -> SectionConfig {
        let kind = SectionKind::Mining(MiningSectionConfig {
            render_mesh: "beam.glb#Scene0".into(),
            render_mesh_transform: None,
            pulse_sound: "pulse.wav".into(),
            refusal_sound: "deny.wav".into(),
            door_open_sound: "open.wav".into(),
            door_close_sound: "close.wav".into(),
            reach: Meters(100.0),
            pulse_interval_seconds: 1.0,
            carve_radius_cells,
        });
        block(id, 90.0, advancement, kind, UVec3::ONE, faces)
    }

    /// Every face but the mouth, so the port is its own mirror image.
    pub(crate) const DOCK_FACES: [Vec3; 5] = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z];

    /// The first civilization on the x axis of world 7 that knows every
    /// part in `ids` at full advancement. A civilization knows a seeded
    /// subset of the parts, so a test that names a part must build for one
    /// that knows it.
    #[cfg(test)]
    pub(crate) fn knowing(snapshot: &ShipPartSnapshot, ids: &[&str]) -> CivilizationId {
        (0..256)
            .map(|node| CivilizationId {
                world_seed: 7,
                node: [node, 0, 0],
            })
            .find(|_| {
                let known = snapshot.known(1.0);
                ids.iter()
                    .all(|id| known.iter().any(|part| part.id() == *id))
            })
            .unwrap_or_else(|| panic!("no civilization in 256 knows {ids:?}"))
    }

    pub(crate) fn pack(
        id: &str,
        dependencies: &[&str],
        sections: Vec<SectionConfig>,
    ) -> ShipPartPack {
        ShipPartPack {
            id: id.to_string(),
            dependencies: dependencies.iter().map(|id| id.to_string()).collect(),
            sections,
        }
    }

    /// Base content with a part of every family open at advancement 0 and a
    /// stronger one tiered at 0.5, and a mod with its own hull, drive and
    /// turret at 0.25 and a stronger mining beam at 0.5.
    pub(crate) fn packs() -> Vec<ShipPartPack> {
        vec![
            pack(
                "base",
                &[],
                vec![
                    cube("cube", 100.0, 0.0),
                    cube("heavy_cube", 400.0, 0.5),
                    controller("controller"),
                    drive("small_drive", 1.0, UVec3::ONE, 0.0),
                    drive("wide_drive", 9.0, UVec3::new(3, 3, 2), 0.5),
                    turret("turret", 1.0, 0.0),
                    turret("fast_turret", 4.0, 0.5),
                    intake("intake"),
                    dock("dock", &DOCK_FACES),
                    mining("mining_beam", 1.0, &DOCK_FACES, 0.0),
                ],
            ),
            pack(
                "mod",
                &["base"],
                vec![
                    cube("mod_cube", 200.0, 0.25),
                    drive("mod_drive", 3.0, UVec3::ONE, 0.25),
                    turret("mod_turret", 2.0, 0.25),
                    mining("mod_mining_beam", 1.5, &DOCK_FACES, 0.5),
                ],
            ),
        ]
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::collections::BTreeMap;

    use nova_ship::prelude::{MIN_THRUST_PER_TONNE, TONNES_PER_CONTROLLER};

    use super::{fixture::*, *};

    /// The civilization the fixture requests build for.
    const CIVILIZATION: CivilizationId = CivilizationId {
        world_seed: 7,
        node: [1, -2, 0],
    };

    fn request(seed: u32, role: ShipRoleType, advancement: f32) -> ShipLayoutRequest {
        request_of(CIVILIZATION, seed, role, advancement)
    }

    fn request_of(
        civilization: CivilizationId,
        seed: u32,
        role: ShipRoleType,
        advancement: f32,
    ) -> ShipLayoutRequest {
        ShipLayoutRequest {
            seed,
            civilization,
            role,
            advancement,
            size: ShipSizeType::Advancement,
            spare_drive: ShipSpareDriveType::Without,
            mining: ShipMiningType::Drawn,
        }
    }

    #[test]
    fn pack_and_section_order_do_not_change_a_generated_ship() {
        let forward = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let mut reversed = packs();
        reversed.reverse();
        for pack in &mut reversed {
            pack.sections.reverse();
        }
        let backward = ShipPartSnapshot::build(
            &reversed,
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&reversed),
        )
        .expect("the reversed packs build");

        let mut layouts = BTreeSet::new();
        let mut sources = BTreeSet::new();
        let civilization = knowing(&forward, &["cube", "mod_cube"]);
        for seed in 0..12 {
            for role in ShipRoleType::ALL {
                let request = request_of(civilization, seed, role, 1.0);
                let one = generate_ship(&forward, request).expect("the ship generates");
                let other = generate_ship(&backward, request).expect("the ship generates");
                assert_eq!(
                    format!("{:?}", one.design),
                    format!("{:?}", other.design),
                    "seed {seed}, {role:?}"
                );
                assert_eq!((one.drive, &one.source), (other.drive, &other.source));
                layouts.insert(one.drive);
                sources.insert(one.source);
            }
        }
        assert_eq!(layouts.len(), 2, "the seeds reach both drive layouts");
        assert_eq!(sources.len(), 2, "the seeds prefer both sources");
    }

    /// Cut an escort hauler through any one cross-section aft of its spare
    /// drive pair and its primary flight computer, and the sections still
    /// joined to that computer by mated faces hold a drive: the piece a split
    /// keeps can fly.
    #[test]
    fn an_escort_hauler_keeps_a_drive_on_the_body_with_its_primary_flight_computer() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let parts: HashMap<&str, &ShipPart> = snapshot
            .parts()
            .iter()
            .map(|part| (part.id(), part))
            .collect();
        for advancement in [0.0, 0.5, 1.0] {
            for seed in 0..24 {
                let request = ShipLayoutRequest {
                    spare_drive: ShipSpareDriveType::BesidePrimaryComputer,
                    mining: ShipMiningType::Drawn,
                    ..request(seed, ShipRoleType::Industrial, advancement)
                };
                let context = format!("seed {seed}, advancement {advancement}");
                let layout = generate_ship(&snapshot, request)
                    .unwrap_or_else(|failure| panic!("{context}: {failure}"));
                let sections = &layout.design.sections;
                let index_of = |id: &str| {
                    sections
                        .iter()
                        .position(|section| section.id == id)
                        .unwrap_or_else(|| panic!("{context}: no section '{id}'"))
                };
                let primary = index_of(PRIMARY_CONTROLLER_SLOT);
                let spares = [
                    index_of("spare_drive_starboard"),
                    index_of("spare_drive_port"),
                ];
                let is_drive = |index: usize| {
                    let id = prototype_of(&sections[index]).expect("a generated prototype");
                    parts[id].family == ShipPartFamilyType::Thruster
                };
                assert!(spares.iter().all(|spare| is_drive(*spare)), "{context}");

                let (cells, _) = filled_cells(&snapshot, &layout.design);
                let station_of = |index: usize| {
                    cells
                        .iter()
                        .filter(|(_, (owner, _))| *owner == index)
                        .map(|(cell, _)| cell.z)
                        .max()
                        .expect("a section fills a cell")
                };
                let from = spares
                    .iter()
                    .map(|spare| station_of(*spare))
                    .chain([station_of(primary)])
                    .max()
                    .expect("three sections");
                let stern = cells.keys().map(|cell| cell.z).max().expect("cells");
                for cut in from + 1..=stern {
                    let severed: HashSet<usize> = cells
                        .iter()
                        .filter(|(cell, _)| cell.z == cut)
                        .map(|(_, (owner, _))| *owner)
                        .collect();
                    let mut joined = BTreeSet::from([primary]);
                    let mut queue = vec![primary];
                    while let Some(section) = queue.pop() {
                        for (cell, (owner, faces)) in &cells {
                            if *owner != section {
                                continue;
                            }
                            for (face, step) in STEPS.iter().enumerate() {
                                let Some((other, other_faces)) = cells.get(&(*cell + *step)) else {
                                    continue;
                                };
                                if faces[face]
                                    && other_faces[face ^ 1]
                                    && !severed.contains(other)
                                    && joined.insert(*other)
                                {
                                    queue.push(*other);
                                }
                            }
                        }
                    }
                    assert!(
                        joined.iter().any(|section| is_drive(*section)),
                        "{context}: a cut at station {cut} leaves the primary flight computer \
                         with no drive"
                    );
                }
            }
        }
    }

    #[test]
    fn a_generated_ship_carries_only_what_its_role_and_advancement_allow() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let parts: HashMap<&str, &ShipPart> = snapshot
            .parts()
            .iter()
            .map(|part| (part.id(), part))
            .collect();
        // Industrial mining beam counts and prototypes seen, by advancement.
        let mut beams: BTreeSet<(u32, usize)> = BTreeSet::new();
        let mut beam_parts: BTreeSet<&str> = BTreeSet::new();
        // Knows the mod cube too, so a mod-sourced hull prefers the mod beam.
        let civilization = knowing(&snapshot, &["mining_beam", "mod_mining_beam", "mod_cube"]);
        for advancement in [0.0, 1.0] {
            for seed in 0..24 {
                for role in ShipRoleType::ALL {
                    let request = request_of(civilization, seed, role, advancement);
                    let layout = generate_ship(&snapshot, request).expect("the ship generates");
                    let carried: Vec<&ShipPart> = layout
                        .design
                        .sections
                        .iter()
                        .map(|section| parts[prototype_of(section).expect("a prototype")])
                        .collect();
                    let count =
                        |family| carried.iter().filter(|part| part.family == family).count();
                    let context = format!("seed {seed}, {role:?}, advancement {advancement}");

                    assert!(count(ShipPartFamilyType::Controller) >= 1, "{context}");
                    assert!(count(ShipPartFamilyType::Thruster) >= 1, "{context}");
                    let armed = matches!(role, ShipRoleType::Scavenger | ShipRoleType::Armored);
                    assert_eq!(count(ShipPartFamilyType::Weapon) >= 1, armed, "{context}");
                    assert!(count(ShipPartFamilyType::CargoIntake) >= 1, "{context}");
                    if role == ShipRoleType::Industrial {
                        let mining = count(ShipPartFamilyType::Mining);
                        beams.insert((advancement as u32, mining));
                        beam_parts.extend(
                            carried
                                .iter()
                                .filter(|part| part.family == ShipPartFamilyType::Mining)
                                .map(|part| part.id()),
                        );
                    } else {
                        assert_eq!(count(ShipPartFamilyType::Mining), 0, "{context}");
                    }
                    assert!(
                        carried.iter().all(|part| part.advancement <= advancement),
                        "{context}"
                    );
                }
            }
        }
        // One beam below the pair advancement, a pair from it, and none on a
        // seed that draws none; base and mod beams both mount.
        assert_eq!(
            beams,
            BTreeSet::from([(0, 0), (0, 1), (1, 0), (1, 2)]),
            "industrial mining beam counts by advancement"
        );
        assert_eq!(
            beam_parts,
            BTreeSet::from(["mining_beam", "mod_mining_beam"]),
            "mounted mining beams"
        );
    }

    #[test]
    fn a_ship_no_layout_can_fit_fails_after_the_attempt_bound_with_its_constraint() {
        let huge = ShipPartSnapshot::build(
            &[pack(
                "base",
                &[],
                vec![
                    cube("cube", 100.0, 0.0),
                    controller("controller"),
                    drive("huge_drive", 1.0, UVec3::new(15, 15, 1), 0.0),
                    turret("turret", 1.0, 0.0),
                    intake("intake"),
                    dock("dock", &DOCK_FACES),
                ],
            )],
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&[pack(
                "base",
                &[],
                vec![
                    cube("cube", 100.0, 0.0),
                    controller("controller"),
                    drive("huge_drive", 1.0, UVec3::new(15, 15, 1), 0.0),
                    turret("turret", 1.0, 0.0),
                    intake("intake"),
                    dock("dock", &DOCK_FACES),
                ],
            )]),
        )
        .expect("the packs build");

        let request = request(42, ShipRoleType::Civilian, 0.0);
        let failure = generate_ship(&huge, request).expect_err("no hull fits the ceiling");

        assert_eq!(failure.attempts, MAX_LAYOUT_ATTEMPTS);
        assert!(
            matches!(
                failure.constraint,
                ShipLayoutConstraintType::TooLarge { .. }
            ),
            "{failure}"
        );
        let message = failure.to_string();
        for named in ["ship seed 42", "civ_1_n2_0@7", "civilian", "ceiling"] {
            assert!(message.contains(named), "{message}");
        }
    }

    #[test]
    fn a_drawn_mining_beam_that_cannot_mount_fails_the_request() {
        // A mining beam socketed on two adjacent faces is never its own
        // mirror image, so a drawn single beam has no centreline mount: the
        // request fails rather than flying without it, and a request that
        // draws none builds.
        let lopsided = ShipPartSnapshot::build(
            &[pack(
                "base",
                &[],
                vec![
                    cube("cube", 100.0, 0.0),
                    controller("controller"),
                    drive("small_drive", 1.0, UVec3::ONE, 0.0),
                    turret("turret", 1.0, 0.0),
                    intake("intake"),
                    dock("dock", &DOCK_FACES),
                    mining("lopsided_beam", 1.0, &[Vec3::X, Vec3::Y], 0.0),
                ],
            )],
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&[pack(
                "base",
                &[],
                vec![
                    cube("cube", 100.0, 0.0),
                    controller("controller"),
                    drive("small_drive", 1.0, UVec3::ONE, 0.0),
                    turret("turret", 1.0, 0.0),
                    intake("intake"),
                    dock("dock", &DOCK_FACES),
                    mining("lopsided_beam", 1.0, &[Vec3::X, Vec3::Y], 0.0),
                ],
            )]),
        )
        .expect("the packs build");
        let outcomes: Vec<Result<ShipLayout, ShipLayoutFailure>> = (0..16)
            .map(|seed| generate_ship(&lopsided, request(seed, ShipRoleType::Industrial, 0.0)))
            .collect();
        assert!(outcomes.iter().any(Result::is_ok), "a beamless draw builds");
        let failures: Vec<&ShipLayoutFailure> = outcomes
            .iter()
            .filter_map(|outcome| outcome.as_ref().err())
            .collect();
        assert!(!failures.is_empty(), "a seed draws a beam");
        for failure in failures {
            assert_eq!(failure.attempts, MAX_LAYOUT_ATTEMPTS, "{failure}");
            assert_eq!(
                failure.constraint,
                ShipLayoutConstraintType::Unplaced(ShipPartFamilyType::Mining),
                "{failure}"
            );
        }
    }

    /// The beams `request` mounts, by part id.
    fn mounted_beams(snapshot: &ShipPartSnapshot, request: ShipLayoutRequest) -> Vec<String> {
        let layout = generate_ship(snapshot, request).expect("the ship generates");
        layout
            .design
            .sections
            .iter()
            .map(|section| prototype_of(section).expect("a prototype"))
            .filter(|id| {
                snapshot
                    .parts()
                    .iter()
                    .any(|part| part.id() == *id && part.family == ShipPartFamilyType::Mining)
            })
            .map(str::to_owned)
            .collect()
    }

    /// A station's miner at advancement 0 fields the first beam the catalog
    /// opens (depth 1 of 2, advancement 0.5) and not the later one, while an
    /// industrial hull that draws its beams at the same advancement carries
    /// none.
    #[test]
    fn a_required_miner_below_the_first_beam_carries_that_beam_and_a_drawn_hull_none() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &progression(&[&[], &["mining_beam"], &["mod_mining_beam"]]),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let civilization = knowing(&snapshot, &["mining_beam"]);
        for seed in 0..8 {
            let drawn = request_of(civilization, seed, ShipRoleType::Industrial, 0.0);
            let required = ShipLayoutRequest {
                mining: ShipMiningType::Required,
                ..drawn
            };
            assert_eq!(
                mounted_beams(&snapshot, required),
                ["mining_beam"],
                "seed {seed}"
            );
            assert!(mounted_beams(&snapshot, drawn).is_empty(), "seed {seed}");
        }
    }

    #[test]
    fn a_required_miner_fails_when_the_catalog_has_no_beam() {
        let mut packs = packs();
        for pack in &mut packs {
            pack.sections
                .retain(|section| !matches!(section.kind, SectionKind::Mining(_)));
        }
        let snapshot = ShipPartSnapshot::build(
            &packs,
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs),
        )
        .expect("the packs build");
        let request = ShipLayoutRequest {
            mining: ShipMiningType::Required,
            ..request(0, ShipRoleType::Industrial, 1.0)
        };
        let failure = generate_ship(&snapshot, request).expect_err("no beam to carry");
        assert_eq!(
            failure.constraint,
            ShipLayoutConstraintType::NoEligiblePart(ShipPartFamilyType::Mining)
        );
    }

    /// AUTHORED-OR-SILENT reads an unset voice as a mute hull, so a generated
    /// ship - a sector ship, a station worker, a hired escort - must author the
    /// base voice or its RCS pushes make no sound at all.
    #[test]
    fn every_generated_hull_hisses_its_rcs() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        for role in [
            ShipRoleType::Civilian,
            ShipRoleType::Industrial,
            ShipRoleType::Scavenger,
            ShipRoleType::Armored,
        ] {
            let layout =
                generate_ship(&snapshot, request(1, role, 1.0)).expect("the ship generates");
            assert_eq!(
                layout.design.voice.rcs_loop_sound,
                ShipVoice::base_voice().rcs_loop_sound,
                "{role:?} has no RCS loop"
            );
        }
    }

    #[test]
    fn a_wreck_keeps_its_fittings_size_and_connection_and_breaks_its_mirror() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let mut reversed = packs();
        reversed.reverse();
        for pack in &mut reversed {
            pack.sections.reverse();
        }
        let backward = ShipPartSnapshot::build(
            &reversed,
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&reversed),
        )
        .expect("the reversed packs build");
        let parts: HashMap<&str, &ShipPart> = snapshot
            .parts()
            .iter()
            .map(|part| (part.id(), part))
            .collect();
        for advancement in [0.0, 1.0] {
            let mut ruined = BTreeSet::new();
            for seed in 0..8 {
                for role in ShipRoleType::ALL {
                    let request = request(seed, role, advancement);
                    let context = format!("seed {seed}, {role:?}, advancement {advancement}");
                    let intact = generate_ship(&snapshot, request).expect("the ship generates");
                    let result = generate_wreck(&snapshot, request);
                    assert_eq!(
                        format!("{result:?}"),
                        format!("{:?}", generate_wreck(&backward, request)),
                        "{context}"
                    );
                    let wreck = result.unwrap_or_else(|failure| panic!("{context}: {failure}"));
                    ruined.insert(role.label());
                    assert_eq!(
                        (wreck.drive, &wreck.source, wreck.clearance, wreck.attempt),
                        (
                            intact.drive,
                            &intact.source,
                            intact.clearance,
                            intact.attempt
                        ),
                        "{context}"
                    );

                    let kept: HashMap<&str, &SpaceshipSectionConfig> = wreck
                        .design
                        .sections
                        .iter()
                        .map(|section| (section.id.as_str(), section))
                        .collect();
                    assert_eq!(kept.len(), wreck.design.sections.len(), "{context}");
                    for section in &intact.design.sections {
                        let part = parts[prototype_of(section).expect("a prototype")];
                        match kept.get(section.id.as_str()) {
                            Some(kept) => {
                                assert_eq!(format!("{kept:?}"), format!("{section:?}"), "{context}")
                            }
                            None => assert!(is_structural_cube(part), "{context}: {}", section.id),
                        }
                    }
                    let unmirrored = wreck
                        .design
                        .sections
                        .iter()
                        .filter(|section| {
                            let image = section.position * Vec3::new(-1.0, 1.0, 1.0);
                            !wreck
                                .design
                                .sections
                                .iter()
                                .any(|other| other.position.abs_diff_eq(image, GRID_EPSILON))
                        })
                        .count();
                    // A large hull keeps its full target; a thin one still
                    // breaks its mirror.
                    let (cells, cubes) = filled_cells(&snapshot, &intact.design);
                    let target = wreck_omissions(cubes.len());
                    let loose: BTreeSet<[i32; 3]> = cubes
                        .difference(&dock_backing(&snapshot, &intact.design))
                        .copied()
                        .collect();
                    let needed = if advancement == 1.0 {
                        target
                    } else {
                        wreck_floor(&cells, &loose, target)
                            .min(cumulative_ruin(&cells, &loose, target).len())
                    };
                    assert!(unmirrored >= needed, "{context}: {unmirrored} < {needed}");
                    let (_, wreck_cubes) = filled_cells(&snapshot, &wreck.design);
                    let docks: Vec<&SpaceshipSectionConfig> = wreck
                        .design
                        .sections
                        .iter()
                        .filter(|section| {
                            parts[prototype_of(section).expect("a prototype")].family
                                == ShipPartFamilyType::Docking
                        })
                        .collect();
                    assert_eq!(docks.len(), 2, "{context}: the intact pair of ports");
                    for dock in docks {
                        let part = parts[prototype_of(dock).expect("a prototype")];
                        assert!(
                            side_backed(&wreck_cubes, part, dock),
                            "{context}: {}",
                            dock.id
                        );
                    }
                    let links: Vec<PlacedSectionLinkPoints> = wreck
                        .design
                        .sections
                        .iter()
                        .map(|section| PlacedSectionLinkPoints {
                            position: section.position,
                            rotation: section.rotation,
                            link_points: &parts[prototype_of(section).expect("a prototype")]
                                .config
                                .base
                                .link_points,
                        })
                        .collect();
                    assert!(derive_link_point_graph(&links).is_ok(), "{context}");
                }
            }
            assert_eq!(
                ruined.len(),
                ShipRoleType::ALL.len(),
                "advancement {advancement}"
            );
        }
    }

    /// A fitted design past [`MAX_SHIP_SECTIONS`] is refused, so the
    /// generator draws again rather than ship it: the plan budgets cubes
    /// and a fitting reserve, and nothing else counts the fitted total.
    #[test]
    fn a_design_over_the_section_budget_is_refused() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let request = request(0, ShipRoleType::Civilian, 0.0);
        let mut design = generate_ship(&snapshot, request)
            .expect("the ship generates")
            .design;
        assert_eq!(check(&snapshot, request, &design), Ok(()));

        let spare = design.sections[0].clone();
        for index in design.sections.len()..=MAX_SHIP_SECTIONS {
            let mut section = spare.clone();
            section.id = format!("spare_{index}");
            section.position.z -= 10.0 + index as f32;
            design.sections.push(section);
        }
        assert_eq!(
            check(&snapshot, request, &design),
            Err(ShipLayoutConstraintType::TooManySections {
                sections: MAX_SHIP_SECTIONS + 1,
                budget: MAX_SHIP_SECTIONS,
            })
        );
    }

    /// A budget hull is held to its own `sections`, not to
    /// [`MAX_SHIP_SECTIONS`]: a fitted design one section over the budget is
    /// refused and drawn again, and one at the budget passes.
    #[test]
    fn a_budget_design_over_its_own_sections_is_refused() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let request = request(0, ShipRoleType::Civilian, 0.0);
        let design = generate_ship(&snapshot, request)
            .expect("the ship generates")
            .design;
        let fitted = design.sections.len();
        let budget = |sections: usize| ShipLayoutRequest {
            size: ShipSizeType::Budget {
                sections: sections as u32,
                turrets: u32::MAX,
            },
            ..request
        };

        assert_eq!(check(&snapshot, budget(fitted), &design), Ok(()));
        assert_eq!(
            check(&snapshot, budget(fitted - 1), &design),
            Err(ShipLayoutConstraintType::TooManySections {
                sections: fitted,
                budget: fitted - 1,
            })
        );
    }

    #[test]
    fn a_layout_with_no_removable_outer_cube_is_refused_as_unruinable() {
        // A drive ten cells deep shrinks the hull to its three stations. On
        // this seed one layout docks its ports off the body's flanks, so every
        // cube holds a bound, the drive or a port's back, and its wreck could
        // not lose even one. The ship is drawn again instead. The intake is
        // one cell: a full-size one needs a deck three cells wide, which a
        // three-station hull does not have.
        let short = ShipPartSnapshot::build(
            &[pack(
                "base",
                &[],
                vec![
                    cube("cube", 100.0, 0.0),
                    controller("controller"),
                    drive("deep_drive", 1.0, UVec3::new(1, 1, 10), 0.0),
                    turret("turret", 1.0, 0.0),
                    block(
                        "intake",
                        100.0,
                        0.0,
                        intake("intake").kind,
                        UVec3::ONE,
                        &DOCK_FACES,
                    ),
                    dock("dock", &DOCK_FACES),
                ],
            )],
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&[pack(
                "base",
                &[],
                vec![
                    cube("cube", 100.0, 0.0),
                    controller("controller"),
                    drive("deep_drive", 1.0, UVec3::new(1, 1, 10), 0.0),
                    turret("turret", 1.0, 0.0),
                    block(
                        "intake",
                        100.0,
                        0.0,
                        intake("intake").kind,
                        UVec3::ONE,
                        &DOCK_FACES,
                    ),
                    dock("dock", &DOCK_FACES),
                ],
            )]),
        )
        .expect("the packs build");

        let request = request(2, ShipRoleType::Civilian, 0.0);
        let refused = (0..MAX_LAYOUT_ATTEMPTS)
            .find(|attempt| {
                Draw::new(&short, request, *attempt, 0)
                    .layout()
                    .and_then(|layout| check(&short, request, &layout.design))
                    == Err(ShipLayoutConstraintType::Unruinable)
            })
            .expect("one layout cannot be ruined");
        let intact = generate_ship(&short, request).expect("a later layout generates");

        assert!(intact.attempt > refused, "{} <= {refused}", intact.attempt);
        generate_wreck(&short, request).expect("the generated ship can be ruined");
    }

    #[test]
    fn a_generated_ship_has_the_thrust_and_flight_computers_its_mass_needs() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let parts: HashMap<&str, &ShipPart> = snapshot
            .parts()
            .iter()
            .map(|part| (part.id(), part))
            .collect();
        let (mut most_drives, mut most_controllers) = (0, 0);
        for advancement in [0.0, 1.0] {
            for seed in 0..8 {
                for role in ShipRoleType::ALL {
                    let layout = generate_ship(&snapshot, request(seed, role, advancement))
                        .expect("the ship generates");
                    let carried: Vec<&ShipPart> = layout
                        .design
                        .sections
                        .iter()
                        .map(|section| parts[prototype_of(section).expect("a prototype")])
                        .collect();
                    let measure = ShipMeasure::of(carried.iter().map(|part| &part.config));
                    let context = format!("seed {seed}, {role:?}, advancement {advancement}");
                    assert!(
                        measure.thrust >= MIN_THRUST_PER_TONNE * measure.mass,
                        "{context}: {measure:?}"
                    );
                    assert!(
                        measure.controllers as f32 * TONNES_PER_CONTROLLER >= measure.mass,
                        "{context}: {measure:?}"
                    );
                    let drives = carried
                        .iter()
                        .filter(|part| part.family == ShipPartFamilyType::Thruster)
                        .count();
                    most_drives = most_drives.max(drives);
                    most_controllers = most_controllers.max(measure.controllers);
                }
            }
        }
        assert!(most_drives > 2, "no hull needed more than a pair of drives");
        assert!(
            most_controllers > 1,
            "no hull needed a second flight computer"
        );
    }

    /// Every role's hull reads long: across 32 seeds at advancement 0, 0.5
    /// and 1, its spine of structural cubes is at least its role's least
    /// aspect times as long as its body is wide where the nose ends, and the
    /// hull stays inside its advancement's ceiling and the largest clearance
    /// a sector accepts.
    #[test]
    fn every_generated_hull_is_long_for_its_role_and_inside_its_ceiling() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let parts: HashMap<&str, &ShipPart> = snapshot
            .parts()
            .iter()
            .map(|part| (part.id(), part))
            .collect();
        for advancement in [0.0, 0.5, 1.0] {
            for seed in 0..32 {
                for role in ShipRoleType::ALL {
                    let layout = generate_ship(&snapshot, request(seed, role, advancement))
                        .expect("the ship generates");
                    let context = format!("seed {seed}, {role:?}, advancement {advancement}");
                    // Each spine station's (lowest, highest) cube across.
                    let mut stations: BTreeMap<i32, (i32, i32)> = BTreeMap::new();
                    for section in &layout.design.sections {
                        if is_structural_cube(parts[prototype_of(section).expect("a prototype")]) {
                            let cell = section.position.round().as_ivec3();
                            let (low, high) = stations.entry(cell.z).or_insert((cell.x, cell.x));
                            (*low, *high) = ((*low).min(cell.x), (*high).max(cell.x));
                        }
                    }
                    // The body's planned width stands where the nose ends.
                    // A nose station may be one bridge cell and no cube.
                    let bow = *stations.keys().next().expect("a spine");
                    let length = stations.keys().next_back().expect("a spine") - bow + 1;
                    let nose = nose_length(length, BuildDoctrine::of(CIVILIZATION).nose);
                    let (low, high) = stations.get(&(bow + nose)).expect("a body");
                    let width = high - low + 1;
                    assert!(
                        length as f32 >= role_shape(role).min_aspect * width as f32,
                        "{context}: {length} stations, {width} cells wide"
                    );
                    assert!(
                        layout.clearance.0 <= ship_ceiling(advancement).0
                            && layout.clearance.0 <= SECTOR_SHIP_CLEARANCE_MAX.0,
                        "{context}: {:?}",
                        layout.clearance
                    );
                }
            }
        }
    }

    /// Every role takes cargo in: each generated ship carries an intake on
    /// its top or bottom with cubes across its back, and no intake reaches a
    /// docking port's face, where a berthed hull parks.
    #[test]
    fn every_generated_ship_carries_a_backed_intake_clear_of_its_ports() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let parts: HashMap<&str, &ShipPart> = snapshot
            .parts()
            .iter()
            .map(|part| (part.id(), part))
            .collect();
        for advancement in [0.0, 1.0] {
            for seed in 0..8 {
                for role in ShipRoleType::ALL {
                    let request = request(seed, role, advancement);
                    let context = format!("seed {seed}, {role:?}, advancement {advancement}");
                    let layout = generate_ship(&snapshot, request).expect("the ship generates");
                    let (_, cubes) = filled_cells(&snapshot, &layout.design);
                    let resolved: Vec<&ShipPart> = layout
                        .design
                        .sections
                        .iter()
                        .map(|section| parts[prototype_of(section).expect("a prototype")])
                        .collect();
                    let intakes: Vec<(&SpaceshipSectionConfig, &ShipPart)> = layout
                        .design
                        .sections
                        .iter()
                        .zip(resolved.iter().copied())
                        .filter(|(_, part)| part.family == ShipPartFamilyType::CargoIntake)
                        .collect();
                    assert!(!intakes.is_empty(), "{context}");
                    for (intake, part) in &intakes {
                        let (exit, _) = back(part, intake).expect("an intake opens");
                        assert!(matches!(exit, DORSAL | VENTRAL), "{context}: {}", intake.id);
                        assert!(backed(&cubes, part, intake), "{context}: {}", intake.id);
                    }
                    let placed: Vec<RefitPlacedSection<'_>> = layout
                        .design
                        .sections
                        .iter()
                        .zip(&resolved)
                        .map(|(section, part)| RefitPlacedSection {
                            position: section.position,
                            rotation: section.rotation,
                            config: &part.config,
                            working: true,
                        })
                        .collect();
                    assert_eq!(intake_in_dock_approach(&placed), None, "{context}");
                }
            }
        }
    }

    /// A second tier on the same footprint reaches generated hulls through
    /// the family draw alone: an Industrial hull at advancement 0.5, built
    /// by a civilization that knows the tiered intake, port, core and beam,
    /// mounts at least one of them over twelve seeds, with nothing in a
    /// layout table naming it.
    #[test]
    fn an_industrial_hull_at_mid_advancement_mounts_a_second_tier_section() {
        let mut packs = packs();
        let tiered = |section: SectionConfig| section;
        packs[0].sections.push(tiered(intake("wide_intake")));
        packs[0]
            .sections
            .push(tiered(dock("wide_dock", &DOCK_FACES)));
        packs[0]
            .sections
            .push(tiered(controller("armoured_controller")));
        packs[0]
            .sections
            .push(mining("long_mining_beam", 1.5, &DOCK_FACES, 0.3));
        let variants = [
            "wide_intake",
            "wide_dock",
            "armoured_controller",
            "long_mining_beam",
        ];
        let snapshot = ShipPartSnapshot::build(
            &packs,
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs),
        )
        .expect("the packs build");
        let civilization = knowing(&snapshot, &variants);
        let mut mounted: BTreeSet<String> = BTreeSet::new();
        for seed in 0..12 {
            let request = request_of(civilization, seed, ShipRoleType::Industrial, 0.5);
            let layout = generate_ship(&snapshot, request).expect("the ship generates");
            for section in &layout.design.sections {
                let id = prototype_of(section).expect("a prototype");
                if variants.contains(&id) {
                    mounted.insert(id.to_string());
                }
            }
        }
        assert!(
            !mounted.is_empty(),
            "twelve Industrial hulls at 0.5 mount no second-tier section"
        );
    }

    #[test]
    fn a_high_advancement_ship_draws_its_drives_from_its_tier() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &progression(&[&[], &["mod_drive", "wide_drive"]]),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let parts: HashMap<&str, &ShipPart> = snapshot
            .parts()
            .iter()
            .map(|part| (part.id(), part))
            .collect();
        let mut drives = BTreeSet::new();
        let civilization = knowing(&snapshot, &["small_drive", "wide_drive", "mod_drive"]);
        for seed in 0..12 {
            for role in ShipRoleType::ALL {
                let request = request_of(civilization, seed, role, 1.0);
                let layout = generate_ship(&snapshot, request).expect("the ship generates");
                for section in &layout.design.sections {
                    let part = parts[prototype_of(section).expect("a prototype")];
                    assert!(
                        part.id() != "small_drive",
                        "seed {seed}, {role:?}: {} mounts {}",
                        section.id,
                        part.id()
                    );
                    if part.family == ShipPartFamilyType::Thruster {
                        drives.insert(part.id());
                    }
                }
            }
        }
        assert_eq!(
            drives,
            BTreeSet::from(["mod_drive", "wide_drive"]),
            "the seeds vary the drive"
        );
    }

    #[test]
    fn a_generated_hull_mixes_at_most_three_structural_cubes_from_its_source() {
        let mut packs = packs();
        packs[0].sections.push(cube("plate_cube", 150.0, 0.25));
        packs[0].sections.push(cube("rib_cube", 300.0, 0.4));
        let snapshot = ShipPartSnapshot::build(
            &packs,
            &crate::ship_layout::fixture::palettes(),
            &progression(&[&[], &["heavy_cube", "plate_cube", "rib_cube", "mod_cube"]]),
            &crate::ship_layout::fixture::section_recipes(&packs),
        )
        .expect("the packs build");
        let parts: HashMap<&str, &ShipPart> = snapshot
            .parts()
            .iter()
            .map(|part| (part.id(), part))
            .collect();
        let mut widest = 0;
        for advancement in [0.0, 1.0] {
            for seed in 0..16 {
                for role in ShipRoleType::ALL {
                    let layout = generate_ship(&snapshot, request(seed, role, advancement))
                        .expect("the ship generates");
                    let cubes: BTreeSet<&str> = layout
                        .design
                        .sections
                        .iter()
                        .map(|section| parts[prototype_of(section).expect("a prototype")])
                        .filter(|part| is_structural_cube(part))
                        .map(|part| {
                            if role != ShipRoleType::Scavenger {
                                assert_eq!(part.source, layout.source, "seed {seed}, {role:?}");
                            }
                            part.id()
                        })
                        .collect();
                    let context = format!("seed {seed}, {role:?}, advancement {advancement}");
                    if advancement == 0.0 {
                        assert_eq!(cubes, BTreeSet::from(["cube"]), "{context}");
                    }
                    assert!(cubes.len() <= STRUCTURAL_PALETTE, "{context}: {cubes:?}");
                    widest = widest.max(cubes.len());
                }
            }
        }
        assert_eq!(widest, STRUCTURAL_PALETTE, "no hull mixed a full palette");
    }

    /// The docking sections of `design`, with their section index.
    fn docks<'s>(
        parts: &HashMap<&str, &ShipPart>,
        design: &'s ShipDesign,
    ) -> Vec<(usize, &'s SpaceshipSectionConfig)> {
        design
            .sections
            .iter()
            .enumerate()
            .filter(|(_, section)| {
                parts[prototype_of(section).expect("a prototype")].family
                    == ShipPartFamilyType::Docking
            })
            .collect()
    }

    #[test]
    fn every_generated_ship_docks_through_a_backed_flank_pair_down_a_clear_lane() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let parts: HashMap<&str, &ShipPart> = snapshot
            .parts()
            .iter()
            .map(|part| (part.id(), part))
            .collect();
        let mut bared = 0;
        for advancement in [0.0, 1.0] {
            for seed in 0..8 {
                for role in ShipRoleType::ALL {
                    let request = request(seed, role, advancement);
                    let context = format!("seed {seed}, {role:?}, advancement {advancement}");
                    let layout = generate_ship(&snapshot, request).expect("the ship generates");
                    let (_, cubes) = filled_cells(&snapshot, &layout.design);
                    let docks = docks(&parts, &layout.design);
                    let ids: Vec<&str> = docks.iter().map(|(_, dock)| dock.id.as_str()).collect();
                    assert_eq!(ids, ["dock_starboard", "dock_port"], "{context}");

                    // Each port docks out of the hull's side down a lane the
                    // exit rule reads, and nothing stands in it.
                    let placed: Vec<PlacedPart> = layout
                        .design
                        .sections
                        .iter()
                        .map(|section| {
                            let part = parts[prototype_of(section).expect("a prototype")];
                            placed_part(&part.config, section.position, section.rotation)
                        })
                        .collect();
                    let (structure, _, occupied) = read_structure(&placed);
                    let exits = ship_exits(&placed, &occupied);
                    assert!(blocked_exits(&structure, &exits).is_empty(), "{context}");
                    for (index, dock) in &docks {
                        let part = parts[prototype_of(dock).expect("a prototype")];
                        assert!(side_backed(&cubes, part, dock), "{context}: {}", dock.id);
                        assert!(
                            exits.iter().any(|exit| {
                                occupied[*index].contains(&exit.cell)
                                    && matches!(exit.out, STARBOARD | PORT)
                            }),
                            "{context}: {} has no flank lane",
                            dock.id
                        );
                    }

                    // Without the cubes behind them the same ports are
                    // refused. A cube that also backs an intake would refuse
                    // the intake first, so such a hull is not read here.
                    let behind: HashSet<IVec3> = docks
                        .iter()
                        .flat_map(|(_, dock)| {
                            let part = parts[prototype_of(dock).expect("a prototype")];
                            side_back(part, dock).expect("a port opens sideways")
                        })
                        .collect();
                    let intake_backs: HashSet<IVec3> = layout
                        .design
                        .sections
                        .iter()
                        .filter_map(|section| {
                            let part = parts[prototype_of(section).expect("a prototype")];
                            (part.family == ShipPartFamilyType::CargoIntake)
                                .then(|| back(part, section).expect("an intake opens").1)
                        })
                        .flatten()
                        .collect();
                    if !behind.is_disjoint(&intake_backs) {
                        continue;
                    }
                    bared += 1;
                    let mut bare = layout.design.clone();
                    bare.sections
                        .retain(|section| !behind.contains(&section.position.round().as_ivec3()));
                    assert_eq!(
                        check(&snapshot, request, &bare),
                        Err(ShipLayoutConstraintType::UnbackedDock(
                            "dock_starboard".to_string()
                        )),
                        "{context}"
                    );
                }
            }
        }
        assert!(bared > 0, "no hull's port backs stood clear of its intakes");
    }

    /// Every generated ship opens its docking ports proud of its own hull:
    /// no section or skin plate stands past a port's face, so a station
    /// plans its corridors for a hull whose port is its foremost point. A
    /// design with a mirrored pair of cubes past a port's face is refused.
    #[test]
    fn every_generated_ship_opens_its_ports_proud_and_check_refuses_a_hull_past_one() {
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let parts: HashMap<&str, &ShipPart> = snapshot
            .parts()
            .iter()
            .map(|part| (part.id(), part))
            .collect();
        let mut refused = 0;
        for advancement in [0.0, 0.5, 1.0] {
            for seed in 0..8 {
                for role in ShipRoleType::ALL {
                    let request = request(seed, role, advancement);
                    let context = format!("seed {seed}, {role:?}, advancement {advancement}");
                    let layout = generate_ship(&snapshot, request).expect("the ship generates");
                    let sections: Vec<DesignSection> = layout
                        .design
                        .sections
                        .iter()
                        .map(|section| DesignSection {
                            id: section.id.clone(),
                            position: section.position,
                            rotation: section.rotation,
                            config: parts[prototype_of(section).expect("a prototype")]
                                .config
                                .clone(),
                        })
                        .collect();
                    let docks = docks(&parts, &layout.design);
                    for (index, dock) in &docks {
                        let extent = PortExtent::of_design(&sections, true, *index)
                            .expect("the hull has boxes");
                        assert!(
                            extent.front >= -GRID_EPSILON,
                            "{context}: the hull stands {:.2} past {}",
                            -extent.front,
                            dock.id
                        );
                    }

                    // A mirrored pair of cubes one cell past the starboard
                    // port's face, beside its lane.
                    if seed != 0 {
                        continue;
                    }
                    let (_, starboard) = docks[0];
                    let axis = (starboard.rotation * Vec3::NEG_Z).round();
                    let cube = layout
                        .design
                        .sections
                        .iter()
                        .find(|section| section.id.starts_with("hull_"))
                        .expect("a structural cube");
                    let past = starboard.position + axis + Vec3::Z * 2.0;
                    let mut design = layout.design.clone();
                    for (side, position) in [
                        ("starboard", past),
                        ("port", past * Vec3::new(-1.0, 1.0, 1.0)),
                    ] {
                        design.sections.push(SpaceshipSectionConfig {
                            id: format!("past_face_{side}"),
                            position,
                            ..cube.clone()
                        });
                    }
                    assert_eq!(
                        check(&snapshot, request, &design),
                        Err(ShipLayoutConstraintType::PortBehindHull(
                            "dock_starboard".to_string()
                        )),
                        "{context}"
                    );
                    refused += 1;
                }
            }
        }
        assert!(refused > 0, "no hull was checked with a cube past its port");
    }

    #[test]
    fn a_docking_port_with_no_mirrored_twin_mounts_alone() {
        // Sockets on the back and one side only: no rotation reflects the
        // port, so it cannot pair.
        let mut packs = packs();
        for section in &mut packs[0].sections {
            if section.base.id == "dock" {
                *section = dock("dock", &[Vec3::Z, Vec3::X]);
            }
        }
        let snapshot = ShipPartSnapshot::build(
            &packs,
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs),
        )
        .expect("the packs build");
        let parts: HashMap<&str, &ShipPart> = snapshot
            .parts()
            .iter()
            .map(|part| (part.id(), part))
            .collect();
        for advancement in [0.0, 1.0] {
            for seed in 0..8 {
                for role in ShipRoleType::ALL {
                    let context = format!("seed {seed}, {role:?}, advancement {advancement}");
                    let layout = generate_ship(&snapshot, request(seed, role, advancement))
                        .unwrap_or_else(|failure| panic!("{context}: {failure}"));
                    let (_, cubes) = filled_cells(&snapshot, &layout.design);
                    let docks = docks(&parts, &layout.design);
                    let [(_, dock)] = docks.as_slice() else {
                        panic!("{context}: {} ports", docks.len());
                    };
                    assert_eq!(dock.id, "dock", "{context}");
                    let part = parts[prototype_of(dock).expect("a prototype")];
                    assert!(side_backed(&cubes, part, dock), "{context}");
                }
            }
        }
    }

    #[test]
    fn a_wreck_whose_seeded_plans_all_fall_short_is_its_cumulative_pass() {
        // A sector fault: 6 outer cubes of this hull can each go alone and one
        // pass loses 6 together, but every seeded plan's earlier omissions
        // leave the rest holding its bounds or its socket graph.
        let snapshot = ShipPartSnapshot::build(
            &packs(),
            &crate::ship_layout::fixture::palettes(),
            &nova_gameplay::prelude::GameResearchTree::default(),
            &crate::ship_layout::fixture::section_recipes(&packs()),
        )
        .expect("the packs build");
        let request = ShipLayoutRequest {
            seed: 1_078_648_573,
            civilization: CivilizationId {
                world_seed: 1,
                node: [0, 0, 0],
            },
            role: ShipRoleType::Scavenger,
            advancement: 0.2,
            size: ShipSizeType::Advancement,
            spare_drive: ShipSpareDriveType::Without,
            mining: ShipMiningType::Drawn,
        };
        let intact = generate_ship(&snapshot, request).expect("the ship generates");
        let (cells, cubes) = filled_cells(&snapshot, &intact.design);
        let target = wreck_omissions(cubes.len());
        let loose: BTreeSet<[i32; 3]> = cubes
            .difference(&dock_backing(&snapshot, &intact.design))
            .copied()
            .collect();
        let witness = cumulative_ruin(&cells, &loose, target);
        let floor = wreck_floor(&cells, &loose, target).min(witness.len());
        assert_eq!((floor, target), (6, 6));
        for attempt in 0..MAX_WRECK_ATTEMPTS {
            let (design, omitted) = ruin(&cells, &loose, request, &intact.design, attempt, target);
            assert_eq!(
                check_wreck(&snapshot, request, &intact.design, &design, floor),
                Err(ShipLayoutConstraintType::Unruined {
                    omitted,
                    needed: floor
                }),
                "attempt {attempt}"
            );
        }

        let wreck = generate_wreck(&snapshot, request).expect("the cumulative pass is the wreck");

        assert_eq!(
            format!("{:?}", wreck.design),
            format!("{:?}", omit(&intact.design, &witness))
        );
    }

    /// Across 64 world seeds, no hull inside the second civilization ring is
    /// medium: every civilization a ship standing there can be drawn from
    /// caps its hulls in the smallest third of the clearance span, the
    /// smallest of three equal size bands.
    ///
    /// Exhaustive per seed, not sampled. A ship draws its civilization from
    /// those in reach of its cluster's anchor or of itself, and the anchor
    /// stands within `sqrt(3)` cluster reaches of the hull, so every
    /// candidate centroid lies within the ring radius plus the influence
    /// reach plus that margin. Every layout passes its advancement's size
    /// ceiling after it is built, so the ceiling bounds the hull.
    #[test]
    fn no_medium_hull_spawns_inside_the_second_ring() {
        use crate::{
            civilizations::{CIVILIZATION_JITTER, CIVILIZATION_LATTICE, INFLUENCE_REACH},
            clusters::cluster_reach,
            CivilizationField,
        };

        let ring = 2.0 * CIVILIZATION_LATTICE.0;
        let bound = ring + INFLUENCE_REACH.0 + 3.0_f32.sqrt() * cluster_reach().0;
        let nodes = ((bound + CIVILIZATION_JITTER.0) / CIVILIZATION_LATTICE.0).ceil() as i32;
        let medium = ship_ceiling(1.0 / 3.0);
        let (mut candidates, mut largest) = (0, Meters(0.0));
        for seed in 0..64 {
            let field = CivilizationField::new(seed);
            for x in -nodes..=nodes {
                for y in -nodes..=nodes {
                    for z in -nodes..=nodes {
                        let civilization = field.civilization([x, y, z]);
                        if civilization.centroid.length().0 > bound {
                            continue;
                        }
                        candidates += 1;
                        let cap = ship_ceiling(civilization.advancement);
                        largest = largest.max(cap);
                        assert!(
                            cap < medium,
                            "seed {seed}: {} at {:.0} km reads {:.3}, capping hulls at {:?}, \
                             past the medium band's {medium:?}",
                            civilization.id,
                            civilization.centroid.length().0 / 1_000.0,
                            civilization.advancement,
                            cap
                        );
                    }
                }
            }
        }
        assert!(
            candidates > 64 * 100,
            "the sweep saw {candidates} candidates"
        );
        assert!(
            largest > MIN_HULL_CLEARANCE,
            "the sweep never left the floor"
        );
    }
}
