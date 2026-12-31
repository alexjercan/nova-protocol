//! The SKIN: a ship's cladding, derived from the structure it wraps.
//!
//! A skin is not built and not saved. It is a FUNCTION of the sections a ship
//! already has - give it the filled cells and which of their faces carry
//! sockets, and it answers with a plate per cell of outer surface. Nothing
//! places a plate by hand, nothing stores one, and a ship reloaded after the
//! generator improves comes back wearing the better skin.
//!
//! That is also what makes it cheap to show while a player is still building.
//! Recomputing a pure function of the structure is deterministic: the same
//! structure gives the same skin, always, so a preview cannot flicker and a
//! placement cannot make the rest of the hull reshuffle. There is no solver
//! here and no search - the shape of every plate is decided by the
//! neighbourhood its cell sits in and nothing else.
//!
//! Three steps, in order:
//!
//! 1. [`cladding_cells`] decides WHERE skin may go: the empty cells that touch
//!    the hull, less the ones a blind face forbids and the ones with nowhere to
//!    stand.
//! 2. [`boundary_heights`] reads the [`ShellShape`] a cell's outward face
//!    calls for - its level, what each edge does, and how low the
//!    neighbourhood holds each corner - off that cell's neighbourhood.
//! 3. [`plate_for`] turns that shape into the plate's own frame and finds the
//!    rotation that draws it.
//!
//! Two plates read the same foot and the same slope on the edge they share, so
//! their surfaces meet exactly. That is why nothing has to generate a seam
//! between two plates in the same plane: there is no gap to fill.
//!
//! [`spawn_ship_skin`] is where that meets a live ship: a hull marked
//! [`ShipSkin`] is read back into a [`SkinStructure`] at spawn, and every plate
//! the derivation answers with is bolted to the section it clads.

use std::collections::BTreeMap;

use avian3d::prelude::{Collider, ColliderDensity};
use bevy::{
    log::{tracing::enabled, Level},
    platform::collections::{HashMap, HashSet},
    prelude::*,
};
use nova_gameplay::prelude::{
    destructible_body, Health, IntegritySystems, NovaDamageSystems, NovaRoundSystems,
    SectionMarker, SpaceshipRootMarker,
};

use crate::sections::{
    base_section::{
        prelude::SectionFootprint, PlacedSectionCollider, SectionBuildConfig, SectionCollider,
    },
    clearance::prelude::SectionExit,
    design_sections::SectionRemoveRequest,
    faction_palette::SkinLook,
    fixture::{
        prelude::{SectionFixture, ShedFixtureMarker},
        refill_shed_budget, shed_dead_fixtures, ShedBudget,
    },
    integrity::build_ship_integrity_graph,
    link_points::prelude::{LinkPoint, SectionLinkPoints},
    shell_shape::{ShellEdgeType, ShellShape, ShellSurface, FULL, HALF, REACH},
    skin_decor::{
        decor_body, decor_pose, decor_tally, dress_skin_decor, solve_decor, tint_decor_keys,
        DecorKeepOut, ShipDecorMarker,
    },
    skin_reading::{read_plates, relief_tally},
    skin_report::{skin_report, skin_summary},
    skin_style::{GameStyles, ShipStyle},
};

/// The prelude: `SkinStructure`, `SkinPlate`, `PlacedPart`, `derive_skin`,
/// `read_structure`, `section_cell`, `plate_body`, `SkinAssets`, `ShipSkin`,
/// `ShipSkinMarker`, `SkinSurfaceMarker` and `ShipSkinPlugin`.
pub mod prelude {
    pub use super::{
        derive_skin, plate_body, plate_box, read_structure, section_cell, PlacedPart, ShipSkin,
        ShipSkinMarker, ShipSkinPlugin, ShipSkinRestored, SkinAssets, SkinPlate, SkinStructure,
        SkinSurfaceMarker,
    };
}

/// The health a plate covering a WHOLE cell carries, scaled down by how much of
/// its cell the shape actually fills.
///
/// Well under a hull section's 200: cladding is meant to come off first and
/// leave the structure behind it still to be fought for. A full plate is about
/// twenty rounds of the player's PDC, a half-cell one about ten, so a burst
/// strips a patch of skin rather than punching a hole in the ship.
const SKIN_HEALTH_PER_CELL: f32 = 80.0;

/// The density every plate is built at.
///
/// ONE number for the whole skin, and no per-plate figure, because
/// [`destructible_body`] hands this to avian as a DENSITY and avian derives real
/// mass as `density * collider_volume`. The collider already carries the shape,
/// so a quarter-height plate weighs a quarter of a full one for free, and a
/// second per-plate number would only count the same shape twice.
///
/// A quarter of a section's, which all stand at 1.0. A plate is a sheet over a
/// frame rather than a solid block of ship, and a clad ship carries hundreds of
/// them against a handful of sections - at structural density the skin would
/// outweigh the ship it wraps and every thruster tune would move with it.
const SKIN_DENSITY: f32 = 0.25;

/// The six cardinal directions, in the order a face index counts them. `face ^
/// 1` is the opposite face, which is the whole reason for the pairing.
pub(crate) const FACES: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

/// The four corners of a cell's outward face, as signs on the two axes that
/// face lies in, in the order a shape's digits are read. A quarter turn about
/// the out axis is one step along this list.
///
/// The SHAPE's own frame counts its digits the same way, with `+Y` out and the
/// pair read as `(x, z)`, which is what lets the vocabulary turn a shape's
/// corner slot back into a direction on the hull.
pub(super) const FACE_CORNERS: [(i32, i32); 4] = [(1, 1), (-1, 1), (-1, -1), (1, -1)];

/// How far down a plate looks for something to lie on. Past a few cells the
/// answer stops telling it anything.
const SUPPORT_REACH: usize = 4;

/// Reciprocal of the quantum a section's pose is quantised onto before it is
/// read as a cell - a power of two, so the snap itself is exact.
///
/// There is NO GRID on a spawned ship. A section's pose comes out of mating one
/// socket to another, so a whole cell of travel arrives as 0.99999997 and a
/// part that stands on a cell boundary sits a quarter cell off its own centre.
/// Rounding the raw float would put a section half a cell from where it stands
/// often enough to matter, and the skin would then clad the wrong neighbourhood.
pub(crate) const PLACEMENT_SNAP: f32 = 4096.0;

/// What one filled cell turns outward: the faces carrying a link-point socket,
/// and the faces something fires, launches or exhausts through.
///
/// Both are SETS rather than single answers because a cell is a bucket, not a
/// section: two half-size parts standing either side of a boundary land in one.
#[derive(Default, Clone, Copy, Debug)]
struct CellFaces {
    /// Faces offering a socket, indexed as [`FACES`].
    sockets: [bool; 6],
    /// Faces something fires through, indexed as [`FACES`].
    exits: [bool; 6],
}

/// A ship's structure, as the skin needs to see it.
///
/// Three facts per filled cell: that it is filled, which of its six faces carry
/// a link-point socket once the section is rotated, and which of them something
/// FIRES through. That is enough, and deliberately less than a section - the
/// skin has no business knowing what a cell holds, only what it presents.
///
/// The exits are here because the skin and the clearance rule need the same
/// fact and must never disagree about it: [`crate::sections::clearance`] reads
/// this type to decide which lanes have to stay void, and [`exit_pocket`] reads
/// it to decide which cells may not be clad.
#[derive(Default, Clone, Debug)]
pub struct SkinStructure {
    cells: HashMap<IVec3, CellFaces>,
}

impl SkinStructure {
    /// A cell filled by a section presenting `faces`, indexed as [`FACES`], and
    /// firing through none of them.
    pub fn insert(&mut self, cell: IVec3, faces: [bool; 6]) {
        self.cells.entry(cell).or_default().sockets = faces;
    }

    /// A cell something fires, launches or exhausts through `out`.
    ///
    /// Separate from the sockets because it is a separate fact: a face with
    /// nothing to mate is usually just a flank, and only the ONE face a part's
    /// business points through needs the space in front of it.
    pub fn insert_exit(&mut self, cell: IVec3, out: usize) {
        self.cells.entry(cell).or_default().exits[out] = true;
    }

    /// A cell filled by a section whose sockets point along `normals` and which
    /// fires along `exit`, both already turned into the ship's frame.
    ///
    /// Sockets are ADDED to whatever the cell already presents, and a normal
    /// that points between two faces is dropped. Both cases are the same one: a
    /// cell is a bucket, not a section, and two half-size parts standing either
    /// side of a boundary land in one. What the skin needs to know is what the
    /// cell as a whole turns outward.
    pub fn insert_section(
        &mut self,
        cell: IVec3,
        normals: impl IntoIterator<Item = Vec3>,
        exit: Option<Vec3>,
    ) {
        let faces = self.cells.entry(cell).or_default();
        for normal in normals {
            if let Some(face) = face_index(normal) {
                faces.sockets[face] = true;
            }
        }
        if let Some(out) = exit.and_then(face_index) {
            faces.exits[out] = true;
        }
    }

    /// Whether a cell holds structure.
    pub fn filled(&self, cell: IVec3) -> bool {
        self.cells.contains_key(&cell)
    }

    /// Whether the section in `cell` offers a socket on its `face`, or `None`
    /// if the cell is empty.
    pub(crate) fn offers(&self, cell: IVec3, face: usize) -> Option<bool> {
        self.cells.get(&cell).map(|faces| faces.sockets[face])
    }

    /// Whether the section in `cell` fires, launches or exhausts through its
    /// `face`.
    pub(crate) fn fires(&self, cell: IVec3, face: usize) -> bool {
        self.cells.get(&cell).is_some_and(|faces| faces.exits[face])
    }

    /// Whether the section in `cell` fires through any face at all, which is
    /// what makes it a FITTING rather than a piece of hull.
    pub(crate) fn fires_at_all(&self, cell: IVec3) -> bool {
        self.cells
            .get(&cell)
            .is_some_and(|faces| faces.exits.iter().any(|exit| *exit))
    }

    /// Every cell that holds structure.
    pub fn filled_cells(&self) -> impl Iterator<Item = IVec3> + '_ {
        self.cells.keys().copied()
    }

    /// Whether the structure holds no cells at all, which is a ship with
    /// nothing to clad.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }
}

/// One plate of derived skin: which cell it stands in, the shape it wears, and
/// the turn that puts that shape the right way round.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct SkinPlate {
    /// The grid cell the plate fills.
    pub cell: IVec3,
    /// The cell of the structure the plate BOLTS DOWN to, across its own floor.
    /// Always filled - [`stands`] would not have let the plate face this way
    /// otherwise - and it is what the spawner parents a plate by, so a section
    /// dying takes its own cladding with it.
    pub anchor: IVec3,
    /// The shape, whose id also names its prototype.
    pub shape: ShellShape,
    /// The turn that takes the shape's own frame to the cell's.
    pub rotation: Quat,
}

/// The whole skin a structure calls for.
///
/// Deterministic: the same structure gives the same plates in the same order,
/// which is what lets a caller diff two skins or show one as a preview without
/// anything jumping about.
pub fn derive_skin(structure: &SkinStructure) -> Vec<SkinPlate> {
    let skin = cladding_cells(structure);
    let mut plates: Vec<SkinPlate> = skin
        .iter()
        .filter_map(|cell| plate_for(structure, &skin, *cell))
        .collect();
    plates.sort_unstable_by_key(|plate| (plate.cell.x, plate.cell.y, plate.cell.z));
    plates
}

/// Where the skin may stand, decided from the structure alone.
///
/// The goal is total coverage: STRUCTURE MUST NOT FACE VACUUM. Only the skin is
/// allowed to be the last thing before space, so every empty cell that touches
/// the hull is claimed unless something makes it impossible.
///
/// Three things do. A neighbouring section may FIRE into the cell - a mount's
/// muzzle, a bay's mouth, a drive's bell - and nothing may be built in the
/// space a part's business points through, which is what leaves those mouths
/// open without any of the three being named here. And a plate has to bolt down
/// to structure through one face and show an EMPTY cell through the opposite
/// one ([`stands`]), so a cell wedged between sections on every axis has nowhere
/// to stand.
///
/// ONE PASS, because neither test reads the skin being built. What the cells
/// around a candidate are already wearing cannot decide whether it may be clad:
/// a plate is bounded by its own cell, so no two of them can be in each other's
/// way. Refusing on that ground is what left the inside angle of every L bare.
///
/// The EXIT face and not every blind one. A fitting turns five faces with
/// nothing to mate to the world and fires through exactly one of them, so
/// refusing all five opened a cross-shaped well of bare hull round every drive
/// and every gun: five cells of structure facing vacuum to keep one cell clear.
/// A flank is not a muzzle.
pub fn cladding_cells(structure: &SkinStructure) -> HashSet<IVec3> {
    let mut skin: HashSet<IVec3> = HashSet::new();
    for cell in structure.filled_cells() {
        for direction in FACES {
            let candidate = cell + direction;
            if structure.filled(candidate) {
                continue;
            }
            let footing = (0..FACES.len()).any(|out| stands(structure, candidate, out));
            if footing && !exit_pocket(structure, candidate) {
                skin.insert(candidate);
            }
        }
    }
    skin
}

/// Whether some section FIRES into this cell, which is what keeps the
/// cladding out of it.
///
/// The mouth of a drive bell and the muzzle of a gun are both this and nothing
/// else: the one face a part's business points through needs the space in front
/// of it, and a plate laid there is a ship firing into its own plating. Read by
/// [`cladding_cells`] to refuse the cell, and by [`boundary_heights`] to tell a
/// pocket like this from open space - the skin ends against a pocket, and
/// tapers away into open space.
///
/// Read off the EXIT and never off an absent socket. A fitting's flanks carry
/// nothing to mate either and nothing comes out of them, which is the same fact
/// [`crate::sections::clearance::exit_normal`] exists for; reading blind faces
/// instead refused five cells round every fitting to protect one.
pub(super) fn exit_pocket(structure: &SkinStructure, cell: IVec3) -> bool {
    (0..FACES.len()).any(|face| structure.fires(cell + FACES[face], face ^ 1))
}

/// Whether a plate in `cell` may show `out` to space.
///
/// It BOLTS DOWN to structure through the face opposite its out face, and shows
/// an EMPTY cell through the out face itself. Without the first, cladding hangs
/// off other cladding with nothing solid to carry it - and worse, it reads its
/// boundary in a plane none of its neighbours agreed to, so the surface it draws
/// need not meet theirs. Without the second the plate is buried in the ship.
///
/// Empty, and never "empty and not already clad". A plate bolts to structure and
/// stays inside its own cell, so the plate in the cell ahead can neither face
/// the same way (its own bolt face would be this empty cell) nor reach into this
/// one: it hugs another wall of the same concave feature. Refusing a cell whose
/// every direction was taken left the INSIDE ANGLE of every L bare, and both
/// walls of every two-cell slot, and covered neither.
fn stands(structure: &SkinStructure, cell: IVec3, out: usize) -> bool {
    let bolted = structure.offers(cell + FACES[out ^ 1], out) == Some(true);
    bolted && !structure.filled(cell + FACES[out])
}

/// The two axes a face lies in, lowest first.
pub(super) fn face_plane(out: usize) -> (usize, usize) {
    match out / 2 {
        0 => (1, 2),
        1 => (0, 2),
        _ => (0, 1),
    }
}

/// A step of `sign` along `axis`.
pub(super) fn step(axis: usize, sign: i32) -> IVec3 {
    IVec3::AXES[axis] * sign
}

/// The shape a cell's `out` face calls for, in the cell's own frame: corners
/// and edges indexed as [`FACE_CORNERS`] over the face's two axes.
///
/// Every part is read off the cells around this one, and what two plates
/// share they read the same way, so their surfaces meet:
///
/// - the LEVEL is the whole cell beside structure the skin climbs in this
///   plane ([`walls`]), and half a cell everywhere else. See [`plate_level`].
/// - each EDGE reads the cell across it. Structure the skin climbs is a
///   [`Wall`](ShellEdgeType::Wall). More skin joins at the lower of the two
///   levels, so a raised block steps down to the deck at half a cell. A
///   structure or a POCKET the skin ends against holds the level: a gun well
///   or the mouth of a drive bay is a hole in the skin, not the end of it.
///   Open space is the rim, read by [`open_edge`].
/// - each SOFT CORNER averages what the four cells meeting there say the
///   corner's height should be ([`corner_weight`]), so a raised block is
///   capped with a bevel where the hull around it is lower.
///
/// A DIAGONAL plate - a whole-cell plate whose wall touches its own structure
/// along an edge only, which is a staircase rather than a step - ramps at
/// slope one away from that wall instead of standing a full block, and its
/// open end falls into the same plane, so a diagonal stair is one continuous
/// ramp.
pub fn boundary_heights(
    structure: &SkinStructure,
    skin: &HashSet<IVec3>,
    cell: IVec3,
    out: usize,
) -> ShellShape {
    let (u, v) = face_plane(out);
    let level = plate_level(structure, cell, out);
    let diagonal = match level {
        FULL => diagonal_wall(structure, skin, cell, out),
        _ => None,
    };
    let mut feet = [level; 4];
    let mut edges = [ShellEdgeType::Plain; 4];
    for slot in 0..4 {
        let across = edge_direction(u, v, slot);
        let next = cell + across;
        let ramp = diagonal == Some(-across);
        (feet[slot], edges[slot]) = if walls(structure, next, u, v) {
            (level, ShellEdgeType::Wall)
        } else if skin.contains(&next) {
            let edge = match ramp {
                true => ShellEdgeType::Ramp,
                false => ShellEdgeType::Plain,
            };
            (level.min(plate_level(structure, next, out)), edge)
        } else if ends_against(structure, skin, next) {
            (level, ShellEdgeType::Plain)
        } else {
            open_edge(structure, skin, cell, out, across, ramp, diagonal.is_some())
        };
    }
    let soft_corners = std::array::from_fn(|slot| {
        let (su, sv) = FACE_CORNERS[slot];
        let (du, dv) = (step(u, su), step(v, sv));
        let sum: u8 = [cell, cell + du, cell + dv, cell + du + dv]
            .iter()
            .map(|at| corner_weight(structure, skin, *at, out))
            .sum();
        // A corner on a wall holds the level: the plate closes against the
        // whole face of the structure there, and a cap would bare its corner.
        let on_wall = [slot, (slot + 3) % 4]
            .iter()
            .any(|edge| edges[*edge] == ShellEdgeType::Wall);
        match on_wall {
            true => level,
            // The rounded mean of the four. Only a whole-cell plate is capped
            // by it, and never below half a cell.
            false => ((sum + 2) / 4).clamp(HALF, level),
        }
    });
    ShellShape::new(level, feet, edges, soft_corners).expect("the derivation builds legal shapes")
}

/// The foot and type of an edge a plate meets OPEN SPACE across.
///
/// Three cases, in the order they win:
///
/// - the low side of a diagonal plate, or the edge beside a diagonal plate's
///   ramp into the open: a [`Ramp`](ShellEdgeType::Ramp) to the floor, in the
///   ramp's own plane.
/// - any other open edge of a diagonal plate is its
///   [`RampEnd`](ShellEdgeType::RampEnd).
/// - a CONVEX hull edge, where the plate round the corner faces this way: both
///   plates come down to half a cell and the one with the lower face index owns
///   the skirt that closes the corner. Round a diagonal plate, which ramps and
///   owns no skirt, this plate folds to a ledge at half a cell.
///
/// Anything else is a rim, chamfered to half a cell off a whole-cell plate and
/// to the floor off a half-cell one.
fn open_edge(
    structure: &SkinStructure,
    skin: &HashSet<IVec3>,
    cell: IVec3,
    out: usize,
    across: IVec3,
    ramp: bool,
    diagonal: bool,
) -> (u8, ShellEdgeType) {
    let level = plate_level(structure, cell, out);
    let side = cell - FACES[out] + across;
    let across_face = face_of(across);
    let side_out = match skin.contains(&side) {
        true => facing(structure, side),
        false => None,
    };
    let meets_ramp = side_out.is_some_and(|side_out| {
        open_ramp(structure, skin, side, side_out).is_some_and(|toward| {
            let pair = [FACES[side_out], toward];
            pair.contains(&FACES[out]) && pair.contains(&across)
        })
    });
    let side_diagonal = side_out.is_some_and(|side_out| {
        plate_level(structure, side, side_out) == FULL
            && diagonal_wall(structure, skin, side, side_out).is_some()
    });
    if ramp || meets_ramp {
        (0, ShellEdgeType::Ramp)
    } else if diagonal {
        (0, ShellEdgeType::RampEnd)
    } else if side_out == Some(across_face) {
        // A diagonal plate round the corner ramps, it owns no skirt; this
        // plate folds to a ledge at half a cell against its ramp end.
        let edge = match out < across_face && !side_diagonal {
            true => ShellEdgeType::Skirt,
            false => ShellEdgeType::Fold,
        };
        (HALF, edge)
    } else if level == FULL {
        (HALF, ShellEdgeType::Plain)
    } else {
        (0, ShellEdgeType::Plain)
    }
}

/// The level of a plate facing `out` from `cell`: a whole cell beside
/// structure the skin climbs in the plate's own plane, half a cell otherwise.
fn plate_level(structure: &SkinStructure, cell: IVec3, out: usize) -> u8 {
    let (u, v) = face_plane(out);
    let beside = [step(u, 1), step(u, -1), step(v, 1), step(v, -1)];
    match beside.iter().any(|d| walls(structure, cell + *d, u, v)) {
        true => FULL,
        false => HALF,
    }
}

/// The in-plane direction of a wall a plate meets DIAGONALLY: the wall stands
/// beside the plate, but the plate's own structure has nothing under it - the
/// two touch along an edge, which is a staircase rather than a step on a deck.
///
/// Only where the plate has somewhere to ramp to, away from the wall: more
/// skin or open space. Against structure there it is a block.
fn diagonal_wall(
    structure: &SkinStructure,
    skin: &HashSet<IVec3>,
    cell: IVec3,
    out: usize,
) -> Option<IVec3> {
    let (u, v) = face_plane(out);
    let bolt = cell - FACES[out];
    [step(u, 1), step(u, -1), step(v, 1), step(v, -1)]
        .into_iter()
        .find(|d| walls(structure, cell + *d, u, v) && !structure.filled(bolt + *d))
        .filter(|wall| {
            let low = cell - *wall;
            skin.contains(&low) || !ends_against(structure, skin, low)
        })
}

/// The direction a diagonal plate's ramp falls toward, when that side is open
/// space rather than more skin or something the skin ends against.
fn open_ramp(
    structure: &SkinStructure,
    skin: &HashSet<IVec3>,
    cell: IVec3,
    out: usize,
) -> Option<IVec3> {
    if plate_level(structure, cell, out) != FULL {
        return None;
    }
    let toward = -diagonal_wall(structure, skin, cell, out)?;
    (!ends_against(structure, skin, cell + toward)).then_some(toward)
}

/// What one of the four cells round a corner says that corner's height
/// should be, in quarter cells. [`boundary_heights`] averages the four.
///
/// - a whole cell for structure the skin climbs in this plane, or structure in
///   the cube above this cell: an overhang or a higher layer.
/// - the cell's own level for skin lying in this plane, which is skin with
///   structure under it.
/// - a quarter cell for skin turned onto another face: a convex corner.
/// - half a cell for a pocket, or a part the skin ends against.
/// - the floor for open space.
fn corner_weight(structure: &SkinStructure, skin: &HashSet<IVec3>, at: IVec3, out: usize) -> u8 {
    let (u, v) = face_plane(out);
    let n = FACES[out];
    if walls(structure, at, u, v) || structure.filled(at + n) {
        FULL
    } else if skin.contains(&at) && structure.filled(at - n) {
        plate_level(structure, at, out)
    } else if skin.contains(&at) {
        1
    } else if ends_against(structure, skin, at) {
        HALF
    } else {
        0
    }
}

/// The in-plane step across edge `slot` of a face lying in axes `u` and `v`.
fn edge_direction(u: usize, v: usize, slot: usize) -> IVec3 {
    let (au, av) = FACE_CORNERS[slot];
    let (bu, bv) = FACE_CORNERS[(slot + 1) % 4];
    step(u, (au + bu) / 2) + step(v, (av + bv) / 2)
}

/// The [`FACES`] index of a cardinal step.
fn face_of(direction: IVec3) -> usize {
    FACES
        .iter()
        .position(|face| *face == direction)
        .expect("an edge steps along a cardinal")
}

/// Whether the skin has something to END AGAINST at `cell`, rather than the
/// open space it tapers away into.
///
/// Three ways, and they are one claim: the surface cannot carry on past here.
/// The cell is CLAD, so the surface simply continues into it. It holds
/// STRUCTURE, which the skin either climbs ([`walls`]) or stops at, and either
/// way it is not vacuum. Or it is a POCKET an exit keeps the cladding out of,
/// which is a muzzle mouth or the mouth of a drive bell - a hole in the skin
/// rather than the end of it.
pub(super) fn ends_against(structure: &SkinStructure, skin: &HashSet<IVec3>, cell: IVec3) -> bool {
    skin.contains(&cell) || structure.filled(cell) || exit_pocket(structure, cell)
}

/// Whether the structure in `cell` is a WALL to a skin running in the plane of
/// the axes `u` and `v`: something the plating beside it has to climb to close
/// against.
///
/// Filled is not enough, and reading it that way is what put a fin beside every
/// nozzle. A drive or a gun mount stands a whole cell proud of the hull and
/// offers nothing to mate on any face but the one it bolts down through, so
/// there is nothing there for a plate to close against - the skin runs PAST it
/// at its own height and the part sticks out of the surface, which is what a
/// nozzle is supposed to do. Structure the skin really does have to climb says
/// so by offering a socket in the skin's own plane.
pub(super) fn walls(structure: &SkinStructure, cell: IVec3, u: usize, v: usize) -> bool {
    [u, v]
        .iter()
        .any(|axis| (0..2).any(|side| structure.offers(cell, axis * 2 + side) == Some(true)))
}

/// The plate a clad cell calls for.
///
/// The one genuine choice is WHICH WAY it faces, where more than one direction
/// stands. That goes to the deepest structure the plate can reach ([`facing`]):
/// a plate on the roof finds the whole ship below it and one turned on its side
/// finds a single cell, so the flat answer wins by a wide margin and a wall
/// does not come out as a field of pyramids.
///
/// The rotation is FOUND rather than derived: for each turn that puts the out
/// face the right way, the shape the cell wants is read back into the shape's
/// own frame, and the turn that leaves that reading canonical is the one that
/// places the canonical shape correctly.
pub fn plate_for(
    structure: &SkinStructure,
    skin: &HashSet<IVec3>,
    cell: IVec3,
) -> Option<SkinPlate> {
    let out = facing(structure, cell)?;
    let wanted = boundary_heights(structure, skin, cell, out);

    for rotation in turns() {
        if face_index(rotation * Vec3::Y) != Some(out) {
            continue;
        }
        let mut local = wanted;
        let mut legible = true;
        for (slot, &(x, z)) in FACE_CORNERS.iter().enumerate() {
            let corner = corner_slot(out, rotation * Vec3::new(x as f32, 0.0, z as f32));
            let edge = edge_slot(out, rotation * local_edge(slot));
            match (corner, edge) {
                (Some(corner), Some(edge)) => {
                    local.feet[slot] = wanted.feet[edge];
                    local.edges[slot] = wanted.edges[edge];
                    local.soft_corners[slot] = wanted.soft_corners[corner];
                }
                _ => legible = false,
            }
        }
        if legible && local == local.canonical() {
            return Some(SkinPlate {
                cell,
                anchor: cell + FACES[out ^ 1],
                shape: local,
                rotation,
            });
        }
    }
    None
}

/// The face a clad cell's plate shows to space: of the faces it may stand
/// on, the one with the deepest structure under it, and on a tie the one whose
/// bolt layer - the cells round the one it bolts to - is widest, so a cell
/// beside a raised part faces the deck it stands on rather than turning on its
/// side.
fn facing(structure: &SkinStructure, cell: IVec3) -> Option<usize> {
    (0..FACES.len())
        .filter(|out| stands(structure, cell, *out))
        .max_by_key(|out| {
            (
                support_depth(structure, cell, *out),
                bolt_layer(structure, cell, *out),
            )
        })
}

/// How many of the nine cells round and including the one a plate facing
/// `out` bolts to are filled.
fn bolt_layer(structure: &SkinStructure, cell: IVec3, out: usize) -> usize {
    let (u, v) = face_plane(out);
    let bolt = cell - FACES[out];
    (-1..=1)
        .flat_map(|a| (-1..=1).map(move |b| bolt + step(u, a) + step(v, b)))
        .filter(|at| structure.filled(*at))
        .count()
}

/// How deep the structure under a plate runs, looking straight down from its
/// bolt face.
pub(super) fn support_depth(structure: &SkinStructure, cell: IVec3, out: usize) -> usize {
    let mut depth = 0;
    let mut under = cell + FACES[out ^ 1];
    while structure.filled(under) && depth < SUPPORT_REACH {
        depth += 1;
        under += FACES[out ^ 1];
    }
    depth
}

/// The outward direction of the side edge `edge` stands on, in a shape's OWN
/// frame, where the out face is `+Y`.
fn local_edge(edge: usize) -> Vec3 {
    let (ax, az) = FACE_CORNERS[edge];
    let (bx, bz) = FACE_CORNERS[(edge + 1) % 4];
    Vec3::new((ax + bx) as f32, 0.0, (az + bz) as f32) * 0.5
}

/// The index in [`FACES`] of the cardinal direction `direction` points along,
/// or `None` if it points between two of them.
pub(crate) fn face_index(direction: Vec3) -> Option<usize> {
    FACES.iter().position(|face| {
        direction.abs_diff_eq(Vec3::new(face.x as f32, face.y as f32, face.z as f32), 1e-3)
    })
}

/// Which corner of `out`'s face a direction points at.
fn corner_slot(out: usize, direction: Vec3) -> Option<usize> {
    let (u, v) = face_plane(out);
    let direction = direction.to_array();
    if direction[out / 2].abs() > 1e-3 {
        return None;
    }
    FACE_CORNERS
        .iter()
        .position(|(su, sv)| *su as f32 * direction[u] > 1e-3 && *sv as f32 * direction[v] > 1e-3)
}

/// Which edge of `out`'s face a direction points across.
fn edge_slot(out: usize, direction: Vec3) -> Option<usize> {
    let (u, v) = face_plane(out);
    (0..4).find(|edge| {
        let (au, av) = FACE_CORNERS[*edge];
        let (bu, bv) = FACE_CORNERS[(edge + 1) % 4];
        let wanted = step(u, (au + bu) / 2) + step(v, (av + bv) / 2);
        Vec3::new(wanted.x as f32, wanted.y as f32, wanted.z as f32).dot(direction) > 0.5
    })
}

/// The twenty-four turns that take the grid to itself, swept out of the quarter
/// turns about the three axes and deduplicated by where they send the axes.
fn turns() -> Vec<Quat> {
    let quarter = std::f32::consts::FRAC_PI_2;
    let mut seen = Vec::new();
    let mut turns = Vec::new();
    for x in 0..4 {
        for y in 0..4 {
            for z in 0..4 {
                let rotation = (Quat::from_rotation_x(x as f32 * quarter)
                    * Quat::from_rotation_y(y as f32 * quarter)
                    * Quat::from_rotation_z(z as f32 * quarter))
                .normalize();
                let basis = [
                    face_index(rotation * Vec3::X),
                    face_index(rotation * Vec3::Y),
                    face_index(rotation * Vec3::Z),
                ];
                if basis.iter().all(Option::is_some) && !seen.contains(&basis) {
                    seen.push(basis);
                    turns.push(rotation);
                }
            }
        }
    }
    turns
}

/// Whether a ship wears the derived skin. One flag and nothing else: a skin has
/// nothing to author, being a function of the structure it wraps.
///
/// OPT IN, not the default. The derivation reads a ship as a lattice of unit
/// cells, which is what a ship built out of the catalog's cube sections is; the
/// modelled craft a mod brings are parts of their own sizes standing at half
/// cells, and bucketing those into a unit grid would wrap them in a skin that
/// fits nothing. Until a hull can say which of the two it is, the ships that
/// want cladding ask for it.
#[derive(Component, Clone, Copy, Default, Debug, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub struct ShipSkin(pub bool);

/// Marks a ship root whose cladding a thaw is restoring from its frozen
/// record, so [`spawn_ship_skin`] must not derive one and clad it again.
///
/// The thaw spawns a plate per frozen fixture itself, in the same command
/// batch as the section it clads - by the time `spawn_ship_skin` would see the
/// `Added<SectionLinkPoints>` edge, this marker is already on the root.
/// `spawn_ship_skin` takes it off in that pass: it covers the one batch the
/// thaw spawned, and a section a station adds later is re-clad round itself.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct ShipSkinRestored;

/// Marks a derived-skin plate and remembers the shape it wears.
///
/// Two jobs, and the second is what makes the render half possible: a rebuild
/// finds every plate the skin laid last time without touching anything else on
/// the ship, and the dressing observer reads the shape back off the plate
/// instead of the skin having to hand it over.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component)]
pub struct ShipSkinMarker(pub ShellShape);

/// The whole of a plate that is not a look: what takes damage, weighs
/// something and stops a round.
///
/// A plate is a [`SectionFixture`]: it carries no link points and is not a
/// [`SectionMarker`], so it never enters the link-point graph, never counts
/// toward the ship's health, and is never saved. The structure it wraps is the
/// only thing that is real.
///
/// Health and collider both come off [`ShellShape::volume`], so a plate that
/// fills a quarter of its cell is a quarter as tough and, through avian's
/// density rule, a quarter as heavy.
///
/// GAMEPLAY, all of it. A headless server builds this and stops there; the
/// meshes are hung off it separately by [`dress_skin_plate`].
pub fn plate_body(plate: &SkinPlate, pose: Transform) -> impl Bundle {
    let volume = plate.shape.volume();
    (
        Name::new(format!("Skin Plate {}", plate.shape.id())),
        // Two markers answering two questions: `SectionFixture` says this is
        // not structure, `ShipSkinMarker` says which system owns it.
        SectionFixture,
        ShipSkinMarker(plate.shape),
        pose,
        // Health, density and `Visibility::Inherited` in one bundle - which is
        // why nothing sets visibility here as well.
        destructible_body(SKIN_HEALTH_PER_CELL * volume, SKIN_DENSITY),
        plate_collider(volume),
    )
}

/// A plate rebuilt from a frozen record rather than derived fresh: the exact
/// `shape`, `pose` and `health` [`frozen::freeze_section`](super::frozen::freeze_section)
/// captured, in place of the full-health shape [`plate_body`] would hand a
/// freshly derived one. The collider is rebuilt from `shape`, the same way a
/// fresh plate's is, rather than carried in the frozen record.
///
/// `ShipSkinMarker` still lands on it, so [`dress_skin_plate`] dresses it
/// exactly as it dresses a freshly derived plate.
pub(crate) fn frozen_plate_body(shape: ShellShape, pose: Transform, health: Health) -> impl Bundle {
    (
        Name::new(format!("Skin Plate {}", shape.id())),
        SectionFixture,
        ShipSkinMarker(shape),
        pose,
        health,
        ColliderDensity(SKIN_DENSITY),
        Visibility::Inherited,
        plate_collider(shape.volume()),
    )
}

/// The live sections a root clads: each one's entity beside its
/// [`PlacedPart`], in child order.
type SkinSectionQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static Transform,
        &'static SectionLinkPoints,
        Option<&'static SectionExit>,
        Option<&'static SectionFootprint>,
        Option<&'static Health>,
        Option<&'static SectionBuildConfig>,
    ),
    With<SectionMarker>,
>;

/// Every live section of `root`, as the skin reads it.
fn skin_parts<'a>(
    root: Entity,
    q_children: &Query<&Children>,
    q_sections: &'a SkinSectionQuery,
) -> (Vec<Entity>, Vec<PlacedPart<'a>>) {
    let mut entities: Vec<Entity> = Vec::new();
    let mut placed: Vec<PlacedPart> = Vec::new();
    for section in q_children.get(root).into_iter().flatten() {
        let Ok((transform, link_points, exit, footprint, ..)) = q_sections.get(*section) else {
            continue;
        };
        entities.push(*section);
        placed.push(PlacedPart {
            position: transform.translation,
            rotation: transform.rotation,
            link_points: link_points.as_slice(),
            footprint: footprint.map_or(UVec3::ONE, |footprint| **footprint),
            exit: exit.map(|exit| exit.0),
        });
    }
    (entities, placed)
}

/// Derive a ship's skin and bolt it on: the whole skin for a freshly spawned
/// ship, and the plates round the new sections when a live ship grows.
///
/// Runs on the `Added<SectionLinkPoints>` edge the integrity graph is built
/// off. Every section of a fresh ship lands in one run of commands, so the
/// batch is the whole ship the first time this sees it, and the whole skin is
/// laid once. A station add or rebuild spawns sections into a ship that
/// already wears its skin; then only the cells whose plate the new structure
/// changes are re-clad ([`changed_cells`]): the plate there comes off and the
/// derived one goes on. Everywhere else the hull keeps what it wears, so a
/// plate combat took off stays off - the skin is a pure function of the
/// structure, and re-deriving it all would grow back whatever was shot away.
///
/// Each plate is parented to the SECTION IT CLADS rather than to the ship root.
/// That is what buys a destroyed section taking its own cladding down with it,
/// for free, and it is why the pose has to be turned into the section's frame
/// here: the derivation works in cells of the ship.
///
/// Decoration is laid in the same pass, see [`lay_skin`].
///
/// A whole batch on a root carrying [`ShipSkinRestored`] is skipped: a thaw
/// already spawned its exact plates (and their decor) from a frozen record in
/// the same command batch, and deriving a fresh, full-health skin on top would
/// double the cladding. The marker is taken off then, so a later station add
/// on the thawed ship re-clads round itself like any other.
#[expect(
    clippy::type_complexity,
    reason = "the root, its sections and their plates, each one filtered query"
)]
fn spawn_ship_skin(
    mut commands: Commands,
    q_added: Query<(Entity, &ChildOf), (With<SectionMarker>, Added<SectionLinkPoints>)>,
    q_clad: Query<
        (&ShipSkin, Option<&ShipStyle>, Has<ShipSkinRestored>),
        With<SpaceshipRootMarker>,
    >,
    q_children: Query<&Children>,
    q_sections: SkinSectionQuery,
    q_plates: Query<&Transform, With<ShipSkinMarker>>,
    styles: Option<Res<GameStyles>>,
) {
    let mut grown: BTreeMap<Entity, HashSet<Entity>> = BTreeMap::new();
    for (section, ChildOf(root)) in &q_added {
        if q_clad.get(*root).is_ok_and(|(skin, ..)| skin.0) {
            grown.entry(*root).or_default().insert(section);
        }
    }

    for (root, new) in grown {
        let Ok((_, worn, restored)) = q_clad.get(root) else {
            continue;
        };
        let (entities, placed) = skin_parts(root, &q_children, &q_sections);
        if entities.is_empty() {
            continue;
        }
        let whole = entities.iter().all(|section| new.contains(section));
        if whole && restored {
            commands.entity(root).remove::<ShipSkinRestored>();
            continue;
        }
        let phase = lattice_phase(placed.iter().map(|part| part.position));
        let before: Option<(Vec<Entity>, Vec<PlacedPart>)> = (!whole).then(|| {
            entities
                .iter()
                .zip(&placed)
                .filter(|(section, _)| !new.contains(*section))
                .map(|(section, part)| (*section, part.clone()))
                .unzip()
        });
        let look = worn
            .zip(styles.as_deref())
            .and_then(|(worn, styles)| worn.resolve(styles));
        lay_skin(
            &mut commands,
            SkinLayout {
                root,
                entities: &entities,
                placed: &placed,
                before: before
                    .as_ref()
                    .map(|(entities, placed)| (entities.as_slice(), placed.as_slice())),
                phase,
                look,
            },
            &q_children,
            &q_sections,
            &q_plates,
        );
    }
}

/// Re-clad a clad ship round a section a [`SectionRemoveRequest`] takes
/// off: the cells whose plate the smaller hull changes lose their plates
/// and take the new ones, the rest stay as they are. The section's own
/// plates leave with it.
///
/// Runs while the section is still live, so the hull before the removal is
/// read off the ship as it stands; the lattice phase is that hull's, so the
/// plates that stay keep their cells.
pub(crate) fn reclad_round_removal(
    request: On<SectionRemoveRequest>,
    mut commands: Commands,
    q_clad: Query<(&ShipSkin, Option<&ShipStyle>), With<SpaceshipRootMarker>>,
    q_children: Query<&Children>,
    q_sections: SkinSectionQuery,
    q_plates: Query<&Transform, With<ShipSkinMarker>>,
    styles: Option<Res<GameStyles>>,
) {
    let root = request.entity;
    let Ok((skin, worn)) = q_clad.get(root) else {
        return;
    };
    if !skin.0 {
        return;
    }
    let (entities, placed) = skin_parts(root, &q_children, &q_sections);
    let phase = lattice_phase(placed.iter().map(|part| part.position));
    let (kept, kept_placed): (Vec<Entity>, Vec<PlacedPart>) = entities
        .iter()
        .zip(&placed)
        .filter(|(section, _)| **section != request.section)
        .map(|(section, part)| (*section, part.clone()))
        .unzip();
    if kept.is_empty() {
        return;
    }
    let look = worn
        .zip(styles.as_deref())
        .and_then(|(worn, styles)| worn.resolve(styles));
    lay_skin(
        &mut commands,
        SkinLayout {
            root,
            entities: &kept,
            placed: &kept_placed,
            before: Some((&entities, &placed)),
            phase,
            look,
        },
        &q_children,
        &q_sections,
        &q_plates,
    );
}

/// What [`lay_skin`] clads: the root, its live sections (each entity beside
/// its part), the hull it wore before when only the change is re-clad, the
/// lattice phase and the look the decoration is solved from.
struct SkinLayout<'a> {
    root: Entity,
    entities: &'a [Entity],
    placed: &'a [PlacedPart<'a>],
    /// The hull before a change, each entity beside its part, or `None` to
    /// clad the whole ship.
    before: Option<(&'a [Entity], &'a [PlacedPart<'a>])>,
    phase: Vec3,
    look: Option<SkinLook<'a>>,
}

/// The decoration keep-out ([`DecorKeepOut`]) of the live hull whose
/// sections `entities`, each beside its part in `placed`, derive `plates` on
/// the lattice `phase` places. Each section is read through the
/// [`SectionBuildConfig`] every section spawn inserts; a section built
/// without one (a bare test fixture) is no port and takes no room.
fn keep_out_of(
    entities: &[Entity],
    placed: &[PlacedPart],
    plates: &[SkinPlate],
    phase: Vec3,
    q_sections: &SkinSectionQuery,
) -> DecorKeepOut {
    DecorKeepOut::of(
        entities.iter().zip(placed).filter_map(|(section, part)| {
            let (.., config) = q_sections.get(*section).ok()?;
            Some((part.position, part.rotation, &config?.0))
        }),
        plates,
        phase,
    )
}

/// Whether `section` is below full health. Damage reaches a section only once
/// its plates are off, so a ship that spawns with such a section spawns
/// without the plates over it: whole plates would hide the damage.
fn starts_damaged(section: Entity, q_sections: &SkinSectionQuery) -> bool {
    q_sections
        .get(section)
        .is_ok_and(|(.., health, _)| health.is_some_and(|health| health.current < health.max))
}

/// Lay the skin of `layout.placed`: every plate but those over a section that
/// [`starts_damaged`], or with a `before` hull only the plates of the cells
/// the change reshaped, despawning the plates that stood there.
///
/// Decoration is solved in the same pass, from the ship's [`ShipStyle`], and
/// BEFORE any plate is spawned: a plate that takes a piece is reshaped to seat
/// it ([`solve_decor`]). It hangs off the PLATE rather than the section, one
/// level further out for the same reason: a plate shot off takes its greebles
/// with it, which is what makes stripping a patch of skin read as stripping a
/// patch of skin. The solve runs over the whole skin, and a re-clad spawns its
/// answers on the plates it lays only. The hull before a re-clad is seated the
/// same way before it is compared, so a plate whose piece, and with it its
/// shape, changed is re-laid with its new piece.
fn lay_skin(
    commands: &mut Commands,
    layout: SkinLayout,
    q_children: &Query<&Children>,
    q_sections: &SkinSectionQuery,
    q_plates: &Query<&Transform, With<ShipSkinMarker>>,
) {
    let SkinLayout {
        root,
        entities,
        placed,
        before,
        phase,
        look,
    } = layout;
    let (structure, cells) = read_cells(placed, phase);
    if structure.is_empty() {
        return;
    }
    let style = look.map(|look| look.style);
    let mut plates = derive_skin(&structure);
    let decor = style.map_or_else(Vec::new, |style| {
        let keep_out = keep_out_of(entities, placed, &plates, phase, q_sections);
        solve_decor(&structure, &mut plates, style, &keep_out)
    });
    let sections: HashMap<IVec3, (Entity, Transform)> = cells
        .into_iter()
        .zip(entities.iter().copied())
        .zip(placed)
        .flat_map(|((cells, entity), part)| {
            let pose = Transform::from_translation(part.position).with_rotation(part.rotation);
            cells.into_iter().map(move |cell| (cell, (entity, pose)))
        })
        .collect();

    // Index-aligned with `plates`: whether this pass lays that plate.
    let relaid: Vec<bool> = match before {
        None => plates
            .iter()
            .map(|plate| {
                !sections
                    .get(&plate.anchor)
                    .is_some_and(|(section, _)| starts_damaged(*section, q_sections))
            })
            .collect(),
        Some((before_entities, before)) => {
            let (before_structure, _) = read_cells(before, phase);
            let mut worn = derive_skin(&before_structure);
            if let Some(style) = style {
                let keep_out = keep_out_of(before_entities, before, &worn, phase, q_sections);
                solve_decor(&before_structure, &mut worn, style, &keep_out);
            }
            let changed = changed_cells(&worn, &plates);
            for section in entities {
                let Ok((pose, ..)) = q_sections.get(*section) else {
                    continue;
                };
                for child in q_children.get(*section).into_iter().flatten() {
                    let Ok(local) = q_plates.get(*child) else {
                        continue;
                    };
                    let centre = pose.translation + pose.rotation * local.translation;
                    if changed.contains(&section_cell(centre, phase)) {
                        commands.entity(*child).despawn();
                    }
                }
            }
            plates
                .iter()
                .map(|plate| changed.contains(&plate.cell))
                .collect()
        }
    };

    let mut shapes: HashSet<ShellShape> = HashSet::new();
    // Index-aligned with `plates`, so the solve's answers can be looked
    // up by the index it gives them back. `None` where a plate was skipped.
    let mut laid: Vec<Option<Entity>> = Vec::with_capacity(plates.len());
    for (plate, relay) in plates.iter().zip(&relaid) {
        if !relay {
            laid.push(None);
            continue;
        }
        // The anchor is filled by construction, so a miss means two
        // sections shared a cell and only one of them is on record.
        let Some((section, pose)) = sections.get(&plate.anchor) else {
            laid.push(None);
            continue;
        };
        let turn = pose.rotation.inverse();
        let centre = plate.cell.as_vec3() + phase;
        let local = Transform::from_translation(turn * (centre - pose.translation))
            .with_rotation(turn * plate.rotation);
        let entity = commands
            .spawn((plate_body(plate, local), ChildOf(*section)))
            .id();
        shapes.insert(plate.shape);
        laid.push(Some(entity));
    }

    // The root already remembers where the ship was hit - `DamageMarks` is
    // a requirement of `SpaceshipRootMarker`. Not inserted here: hull
    // sections carve too, so an unclad ship has a shape to carve after all.
    let mut taken: Vec<usize> = vec![0; style.map_or(0, |style| style.fixtures.len())];
    if let Some(style) = style {
        for placement in &decor {
            let Some(plate) = laid[placement.plate] else {
                continue;
            };
            let fixture = &style.fixtures[placement.fixture];
            let pose = decor_pose(&plates[placement.plate], placement.turns);
            commands.spawn((decor_body(fixture, pose), ChildOf(plate)));
            taken[placement.fixture] += 1;
        }
    }

    // The shape count is the interesting half of the skin: it is how many
    // meshes the ship costs, and the shape space it is drawn from is
    // unbounded. The RELIEF histogram and the per-fixture tally are the
    // interesting half of the look - a style author tuning greeble weights
    // needs to know what a real hull actually took.
    if !enabled!(Level::DEBUG) {
        return;
    }
    let readings = read_plates(&structure, &plates);
    debug!(
        "spawn_ship_skin: ship {root} {} {} plate(s) over {} shape(s); \
         relief {}; decoration {}; {}",
        if before.is_none() {
            "clad in"
        } else {
            "re-clad"
        },
        laid.iter().flatten().count(),
        shapes.len(),
        relief_tally(&readings),
        style.map_or_else(
            || "none (no style)".to_string(),
            |style| decor_tally(style, &taken),
        ),
        // The SHAPE half of the same picture: how much of this hull is
        // creased, how much of it is the saddle, how many hull faces are
        // bare, and how much of the decoration landed somewhere a
        // flat-bottomed piece actually fits. None of it is legible in a
        // screenshot and all of it decides a style.
        skin_summary(&skin_report(&structure, &plates, &readings, style, &decor)),
    );
}

/// The cells whose plate differs between the skin `before` a ship grew and
/// the skin `after`: a plate gained, lost, reshaped, turned or bolted to
/// another cell. Only these are re-clad, so the change stays local to the
/// sections that caused it.
fn changed_cells(before: &[SkinPlate], after: &[SkinPlate]) -> HashSet<IVec3> {
    let before: HashMap<IVec3, &SkinPlate> =
        before.iter().map(|plate| (plate.cell, plate)).collect();
    let after: HashMap<IVec3, &SkinPlate> = after.iter().map(|plate| (plate.cell, plate)).collect();
    before
        .keys()
        .chain(after.keys())
        .filter(|cell| before.get(*cell) != after.get(*cell))
        .copied()
        .collect()
}

/// One placed part, as everything that reads a ship into cells sees it: where it
/// stands, which way it is turned, the sockets it presents and the face it fires
/// through.
///
/// Deliberately not a `SectionConfig`. The skin spawner holds live entities, the
/// editor holds a build state, and the generator holds tiles; none of the three
/// has a catalog entry to hand at the point it asks, and the skin has no
/// business knowing what a cell holds anyway - only what it presents.
#[derive(Clone, Debug)]
pub struct PlacedPart<'a> {
    /// Where the part stands, in the ship's frame.
    pub position: Vec3,
    /// How it is turned, in the ship's frame.
    pub rotation: Quat,
    /// The sockets it carries, in its OWN frame.
    pub link_points: &'a [LinkPoint],
    /// Number of occupied cells along each local axis.
    pub footprint: UVec3,
    /// The direction it fires, launches or exhausts, in its OWN frame, or
    /// `None` for a part whose whole surface is structure. See
    /// [`crate::sections::clearance::exit_normal`], which is where a kind is
    /// turned into this.
    pub exit: Option<Vec3>,
}

/// Read a set of placed parts as the structure the skin sees: the lattice they
/// stand on, and the cell each one fills, in the order they were given.
///
/// ONE reading, shared by everything that clads: the spawner reads a live ship's
/// sections, the editor reads the build state plus the part under the pointer.
/// Two readings would put the lattice in two places and clad the same ship two
/// ways - and the editor's whole claim is that what it shows is what flies.
pub fn read_structure(placed: &[PlacedPart]) -> (SkinStructure, Vec3, Vec<Vec<IVec3>>) {
    let phase = lattice_phase(placed.iter().map(|part| part.position));
    let (structure, cells) = read_cells(placed, phase);
    (structure, phase, cells)
}

/// The same reading, on a lattice somebody else already took.
///
/// The clearance rule asks TWICE about one ship - with a part and without it -
/// and both readings have to land in the same cells, or the difference it
/// measures is about the bucketing rather than about the placement.
pub(crate) fn read_cells(placed: &[PlacedPart], phase: Vec3) -> (SkinStructure, Vec<Vec<IVec3>>) {
    let mut structure = SkinStructure::default();
    let mut occupied = Vec::with_capacity(placed.len());
    for part in placed {
        let half = (part.footprint.as_vec3() - Vec3::ONE) * 0.5;
        let mut cells = Vec::with_capacity(part.footprint.element_product() as usize);
        for x in 0..part.footprint.x {
            for y in 0..part.footprint.y {
                for z in 0..part.footprint.z {
                    let local = Vec3::new(x as f32, y as f32, z as f32) - half;
                    cells.push(section_cell(part.position + part.rotation * local, phase));
                }
            }
        }
        cells.sort_unstable_by_key(|cell| (cell.x, cell.y, cell.z));
        cells.dedup();

        let exit = part.exit.map(|exit| part.rotation * exit);
        let out = exit.and_then(face_index);
        let edge = out.map(|face| {
            cells
                .iter()
                .map(|cell| cell.dot(FACES[face]))
                .max()
                .unwrap_or_default()
        });
        for &cell in &cells {
            let fires = out
                .zip(edge)
                .is_some_and(|(face, edge)| cell.dot(FACES[face]) == edge)
                .then_some(exit)
                .flatten();
            structure.insert_section(
                cell,
                part.link_points
                    .iter()
                    .map(|point| part.rotation * point.normal),
                fires,
            );
        }
        occupied.push(cells);
    }
    (structure, occupied)
}

/// Where the cell lattice a ship's sections stand on has its origin, per axis.
///
/// A ship has NO GRID, and what it does stand on need not be the integers. A
/// hull mirrored about its centreline puts every section half a cell off it, so
/// reading those cells off the integers would leave a phantom empty column down
/// the spine of the ship: the two halves would never touch, and both skins would
/// die to the floor along a seam that is not there. The lattice is read out of
/// the sections instead - per axis, the offset most of them share - so the cells
/// come from the ship rather than from an assumption about it.
///
/// The MOST COMMON offset, not the first: a part that stands on a cell boundary
/// rather than in the middle (a mount on a hull face) carries an offset of its
/// own, and it is the hull it is bolted to that says where the cells are.
pub(crate) fn lattice_phase(positions: impl Iterator<Item = Vec3> + Clone) -> Vec3 {
    let cell = PLACEMENT_SNAP as i32;
    Vec3::from(std::array::from_fn(|axis| {
        let mut tally: HashMap<i32, usize> = HashMap::new();
        for position in positions.clone() {
            let quantum = (position[axis] * PLACEMENT_SNAP).round() as i32;
            *tally.entry(quantum.rem_euclid(cell)).or_default() += 1;
        }
        tally
            .into_iter()
            // Ties go to the offset nearest the origin, so the answer does not
            // depend on the order a hash map happened to hand them over.
            .max_by_key(|(offset, count)| (*count, -offset))
            .map(|(offset, _)| offset as f32 / PLACEMENT_SNAP)
            .unwrap_or_default()
    }))
}

/// The cell a section stands in, on the lattice `phase` places. See
/// [`PLACEMENT_SNAP`] for why the quantum is taken out before the rounding.
///
/// Public because a READER needs it too: a dump holding a live plate has to put
/// that plate back on the same lattice the derivation used, and rounding the
/// raw float is exactly the mistake this function exists to prevent.
pub fn section_cell(position: Vec3, phase: Vec3) -> IVec3 {
    (((position - phase) * PLACEMENT_SNAP).round() / PLACEMENT_SNAP)
        .round()
        .as_ivec3()
}

/// How rough a plate is where no style says otherwise.
const SKIN_ROUGHNESS: f32 = 0.65;

/// How metallic a plate is where no style says otherwise.
const SKIN_METALLIC: f32 = 0.15;

/// The meshes and materials every derived plate shares.
///
/// The MESHES are keyed by SHAPE, so a hundred plates wearing one shape hold one
/// mesh between them and a shape nothing on screen wears is never built. Lazily
/// filled, which is what makes the size of the shape space irrelevant: a whole
/// ship touches a couple of dozen of them.
///
/// The MATERIALS are keyed by look - the style and the faction palette over it
/// ([`ShipStyle`]) - and then by role. A look can only change what a plate is
/// made OF - the mesh is a function of the hull and cannot be authored - so two
/// ships wearing the same style in the same palette share their materials
/// whatever shapes they came out as, and the undressed derivation is just the
/// empty look. Two palettes of one style are two material sets, so their
/// plates do not share a draw.
#[derive(Resource, Default)]
pub struct SkinAssets {
    meshes: HashMap<ShellShape, Vec<(ShellSurface, Handle<Mesh>)>>,
    materials: HashMap<ShipStyle, HashMap<ShellSurface, Handle<StandardMaterial>>>,
}

impl SkinAssets {
    /// The mesh and material of every surface role `shape` is cut into, dressed
    /// by `look`, building whatever this pair is the first to need.
    pub fn surfaces(
        &mut self,
        shape: ShellShape,
        look: Option<SkinLook>,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<StandardMaterial>,
    ) -> Vec<(Handle<Mesh>, Handle<StandardMaterial>)> {
        let surfaces = self
            .meshes
            .entry(shape)
            .or_insert_with(|| {
                shape
                    .surfaces()
                    .into_iter()
                    .map(|(role, mesh)| (role, meshes.add(mesh)))
                    .collect()
            })
            .clone();
        surfaces
            .into_iter()
            .map(|(role, mesh)| (mesh, self.material(look, role, materials)))
            .collect()
    }

    /// The material `look` dresses surface `role` in, building it the first
    /// time. A tinted greeble's key slots wear the `Top` one, so they share the
    /// plate's material.
    pub fn material(
        &mut self,
        look: Option<SkinLook>,
        role: ShellSurface,
        materials: &mut Assets<StandardMaterial>,
    ) -> Handle<StandardMaterial> {
        let key = look.map(|look| look.key()).unwrap_or_default();
        self.materials
            .entry(key)
            .or_default()
            .entry(role)
            .or_insert_with(|| {
                let dress = look.and_then(|look| look.finish(role));
                materials.add(StandardMaterial {
                    base_color: dress.map_or_else(|| role.colour(), |dress| dress.color),
                    perceptual_roughness: dress.map_or(SKIN_ROUGHNESS, |dress| dress.roughness),
                    metallic: dress.map_or(SKIN_METALLIC, |dress| dress.metallic),
                    ..default()
                })
            })
            .clone()
    }
}

/// Hang the meshes on a plate the moment one appears.
///
/// The RENDER half, and the whole of it: everything a plate does to the
/// simulation is already on it before this runs. One child per surface role,
/// because one mesh carries one material.
///
/// The style is found by walking UP from the plate, the same way `damage_cracks`
/// finds a mesh's owning section. A plate hangs two levels under a live ship's
/// root and one level under the editor's preview root, and neither is the
/// plate's business to know about.
fn dress_skin_plate(
    add: On<Add<ShipSkinMarker>>,
    mut commands: Commands,
    q_plate: Query<&ShipSkinMarker>,
    q_child_of: Query<&ChildOf>,
    q_style: Query<&ShipStyle>,
    styles: Option<Res<GameStyles>>,
    mut assets: ResMut<SkinAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    let plate = add.entity;
    let Ok(ShipSkinMarker(shape)) = q_plate.get(plate) else {
        return;
    };
    let look = styles
        .as_ref()
        .zip(worn_style(plate, &q_child_of, &q_style))
        .and_then(|(styles, worn)| worn.resolve(styles));
    hang_surfaces(
        &mut commands,
        plate,
        *shape,
        look,
        &mut assets,
        &mut meshes,
        &mut materials,
    );
}

/// Tags a mesh a plate is drawn with, so re-dressing takes the old set off
/// without touching anything else hanging on the plate - a greeble is a child
/// too, and it belongs to the decoration system rather than this one.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct SkinSurfaceMarker;

/// Hang one shape's meshes on a plate.
///
/// The first dressing and every re-dressing both come through here, so a worn
/// plate is built exactly the way a fresh one is: same cache, same style
/// lookup, same surface roles.
pub(crate) fn hang_surfaces(
    commands: &mut Commands,
    plate: Entity,
    shape: ShellShape,
    look: Option<SkinLook>,
    assets: &mut SkinAssets,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
) {
    for (mesh, material) in assets.surfaces(shape, look, meshes, materials) {
        commands.spawn((
            Name::new("Skin Surface"),
            SkinSurfaceMarker,
            ChildOf(plate),
            Mesh3d(mesh),
            MeshMaterial3d(material),
        ));
    }
}

/// The look the ship a plate or a greeble hangs on wears, found by walking
/// its ancestors.
pub(crate) fn worn_style<'a>(
    plate: Entity,
    q_child_of: &Query<&ChildOf>,
    q_style: &'a Query<&ShipStyle>,
) -> Option<&'a ShipStyle> {
    let mut current = plate;
    loop {
        if let Ok(style) = q_style.get(current) {
            return Some(style);
        }
        current = q_child_of.get(current).ok()?.0;
    }
}

/// The collider a plate filling `volume` of its cell stands in: a box across
/// the whole footprint, as tall as the plate fills, sitting on the cell floor.
///
/// A CUBOID rather than the surface itself. The generated meshes are not
/// convex (a wall notched at its midpoint is the counterexample), so a hull
/// would paper over the dips, and cladding is thin enough that the difference
/// is a few centimeters of a cell. The box is also exactly `volume` cells of
/// solid, which is what lets one density cover every shape.
///
/// A COMPOUND of one box, because that is the only way to offset a collider
/// from the entity carrying it. A plate hangs off the floor of its cell, not
/// its middle, so a box centred on the entity would float above the surface a
/// shot has to hit.
/// The box [`plate_collider`] gives `plate`, in the frame its cell stands in
/// on the lattice `phase` places: what a design reads a plate as
/// ([`design_envelope`](super::parked_hull::design_envelope)) and what a
/// decoration's room about a docking port is measured over
/// ([`DecorKeepOut`](super::skin_decor::DecorKeepOut)).
pub fn plate_box(plate: &SkinPlate, phase: Vec3) -> PlacedSectionCollider {
    let height = plate.shape.volume();
    PlacedSectionCollider {
        position: plate.cell.as_vec3() + phase + plate.rotation * Vec3::Y * (-REACH + height * 0.5),
        rotation: plate.rotation,
        collider: SectionCollider::Cuboid {
            size: Vec3::new(REACH * 2.0, height, REACH * 2.0),
        },
    }
}

fn plate_collider(volume: f32) -> Collider {
    Collider::compound(vec![(
        Vec3::Y * (-REACH + volume * 0.5),
        Quat::IDENTITY,
        Collider::cuboid(REACH * 2.0, volume, REACH * 2.0),
    )])
}

/// Clads a ship at spawn, dresses the plates it lays, and sheds the dead ones.
///
/// SPLIT down the middle, and the split is not where a look/no-look reading
/// would put it. A plate carries a collider, health and mass: a round has to
/// stop on one and a shot-off plate has to leave a hole whether or not anybody
/// is watching, so DERIVING the skin and SHEDDING dead plates are gameplay and
/// run on a headless server too. `render` gates the meshes and their materials
/// and nothing else. What a shed plate then does - see
/// [`shed_dead_fixtures`](super::fixture::shed_dead_fixtures) - is the fixture
/// module's, because greebles are shed by the same rule.
#[derive(Default, Clone, Debug)]
pub struct ShipSkinPlugin {
    /// Whether plates are given the meshes that draw them.
    pub render: bool,
}

impl Plugin for ShipSkinPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<ShipSkin>();
        app.register_type::<ShipSkinRestored>();
        app.register_type::<ShipSkinMarker>();
        app.register_type::<SectionExit>();
        app.register_type::<ShipStyle>();
        app.register_type::<ShipDecorMarker>();
        app.register_type::<SectionFixture>();
        app.register_type::<ShedFixtureMarker>();
        // Empty until the mod merge fills it, so a headless test or a scenario
        // with no styles authored still resolves (to nothing) rather than
        // panicking on a missing resource.
        app.init_resource::<GameStyles>();
        app.add_systems(
            Update,
            // After the graph so structure is settled before it is dressed,
            // and before the integrity set so a plate is never spawned onto a
            // section the same frame that set takes it away.
            spawn_ship_skin
                .after(build_ship_integrity_graph)
                .before(IntegritySystems),
        );
        app.add_observer(reclad_round_removal);
        // On the fixed step, AFTER the physics phase the damage that empties a
        // plate's health resolves in - see `shed_dead_fixtures`, which owns the
        // reasoning for both the clock and the phase. `IntegritySystems` is an
        // `Update` set and is not among the things to order against. The frame
        // ceiling it spends is refilled in `First`, so a frame that banked
        // several fixed steps still pays for only one frame's worth.
        app.init_resource::<ShedBudget>();
        app.register_type::<ShedBudget>();
        app.add_systems(First, refill_shed_budget);
        app.add_systems(
            FixedPostUpdate,
            shed_dead_fixtures
                .after(NovaRoundSystems)
                .after(NovaDamageSystems),
        );

        if self.render {
            app.register_type::<SkinSurfaceMarker>();
            app.init_resource::<SkinAssets>();
            app.add_observer(dress_skin_plate);
            app.add_observer(dress_skin_decor);
            app.add_observer(tint_decor_keys);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sections::link_points::unit_cube_link_points;

    #[test]
    fn a_ship_spawns_without_plates_over_a_damaged_section() {
        let mut app = App::new();
        app.add_systems(Update, spawn_ship_skin);
        let root = app
            .world_mut()
            .spawn((SpaceshipRootMarker, ShipSkin(true)))
            .id();
        let mut section = |z: f32, current: f32| {
            app.world_mut()
                .spawn((
                    SectionMarker,
                    SectionLinkPoints(unit_cube_link_points()),
                    Transform::from_xyz(0.0, 0.0, z),
                    Health {
                        current,
                        max: 100.0,
                    },
                    ChildOf(root),
                ))
                .id()
        };
        let whole = section(0.0, 100.0);
        let damaged = section(1.0, 40.0);
        app.update();

        let plates = |section: Entity| {
            app.world()
                .get::<Children>(section)
                .into_iter()
                .flatten()
                .filter(|child| app.world().get::<ShipSkinMarker>(**child).is_some())
                .count()
        };
        assert!(plates(whole) > 0, "a whole section is clad");
        assert_eq!(plates(damaged), 0, "a damaged section shows its frame");
    }
}
