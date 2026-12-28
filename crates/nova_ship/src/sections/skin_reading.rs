//! The VOCABULARY: what kind of place a derived plate stands in.
//!
//! [`derive_skin`](super::shell_skin::derive_skin) already works out everything
//! below on its way to a shape - which cells are clad, which way each plate
//! faces, how deep the structure under it runs, which edges fall away and which
//! climb a wall - and then throws all of it away except the plate's shape. This
//! module reads it back out, so a report can say "this is a long flat panel,
//! or the rim of a spine, or the plate beside a nozzle" without recomputing
//! anything and without knowing how a shape is derived.
//!
//! It is a SECOND PASS over the finished skin, never a second derivation. The
//! plates are the input: their cells are the clad set, `cell - anchor` is the
//! face each shows to space, and their shapes are the relief. So a reading costs
//! a handful of hash lookups per plate and cannot disagree with the skin it
//! describes.
//!
//! The readings are DIAGNOSTICS: the skin report, the probe snapshot and the
//! relief tally a spawn logs. Greeble placement does not read them; the greeble
//! solve reads only the surface graph.
//!
//! # What a real hull is made of
//!
//! Most of a generated hull is FALLING PLATE and [`Step`], with [`Flat`] the
//! minority and [`Peak`] rare. A rule written for flat panels alone lands on
//! almost nothing.
//!
//! That is why the falling plate is split by how many ways it falls. A hull's
//! straight edge ([`Brink`]), a one-cell run ([`Ridge`]) and its corners and
//! tips ([`Spur`]) are different places to stand something, and the split costs
//! nothing: the derivation already lowered an edge, or folded it round a convex
//! hull edge, for exactly one reason, and counting those edges is the whole of
//! it.
//!
//! [`Brink`]: PlateRelief::Brink
//! [`Ridge`]: PlateRelief::Ridge
//! [`Flat`]: PlateRelief::Flat
//! [`Peak`]: PlateRelief::Peak
//! [`Spur`]: PlateRelief::Spur
//! [`Step`]: PlateRelief::Step

use bevy::{
    platform::collections::{HashMap, HashSet},
    prelude::*,
};

use crate::sections::{
    shell_shape::{ShellEdgeType, ShellShape, FULL},
    shell_skin::{
        ends_against, face_plane, step, support_depth, SkinPlate, SkinStructure, FACES,
        FACE_CORNERS,
    },
};

/// The prelude: `PlateReading`, `PlateRelief`, `read_plates`,
/// `relief_tally`, `relief_of`, `fallen_corners` and `RELIEFS`.
pub mod prelude {
    pub use super::{
        fallen_corners, read_plates, relief_of, relief_tally, PlateReading, PlateRelief, RELIEFS,
    };
}

/// How far a run walk looks along one direction before it stops counting.
///
/// A rule that wants "a long flat panel" is answered by 8; past that the extra
/// cells tell a reader nothing new, and the walk
/// is per plate per direction.
pub const RUN_REACH: u8 = 8;

/// How far a plate looks across its own surface for a fitting.
///
/// [`PlateReading::fitting`] saturates HERE rather than at some sentinel, so
/// `fitting == FITTING_REACH` reads as "nothing near" and a rule never has to
/// spell a magic number.
pub const FITTING_REACH: u8 = 3;

/// What the top of a plate is shaped like.
///
/// Read off the plate's [`ShellShape`] and nothing else, so it is exactly as
/// stable as the skin is: the same structure gives the same reading.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PlateRelief {
    /// A plate that falls on no side and has no capped corner: a flat panel,
    /// at half a cell or a whole one. The one place a big piece of decoration
    /// fits, and the minority - see the module note.
    Flat,
    /// Any other whole-cell plate: it climbs structure standing proud beside
    /// it. A hard edge, and the inside corner of a step.
    Step,
    /// Falls on two OPPOSITE sides: the flat-topped strip a run of skin one
    /// cell wide comes out as. Its long axis is [`PlateReading::along`].
    Ridge,
    /// Falls on every side: the plate a LONE clad cell comes out as.
    Peak,
    /// The skin falls away along ONE WHOLE SIDE: the straight edge of a hull,
    /// and the plate a rim strip or a fairing belongs on.
    ///
    /// The only falling plate with a single outward direction, which is
    /// [`PlateReading::fall`] - so this is the one a piece can be turned
    /// OUTBOARD on.
    Brink,
    /// Falls on two NEIGHBOURING sides, or on three: an outer corner, or the
    /// tip of a spar. The pointy end of a ship.
    Spur,
}

/// Every relief class, in the order a tally reads them. The one list, so a
/// histogram and a dump cannot disagree about the roster.
pub const RELIEFS: [PlateRelief; 6] = [
    PlateRelief::Flat,
    PlateRelief::Step,
    PlateRelief::Ridge,
    PlateRelief::Peak,
    PlateRelief::Brink,
    PlateRelief::Spur,
];

impl PlateRelief {
    /// The lowercase name a tally, a dump and a log all spell this class with.
    /// A STABLE string, unlike `Debug`: it is read back by whatever diffs two
    /// dumps.
    pub fn name(self) -> &'static str {
        match self {
            Self::Flat => "flat",
            Self::Step => "step",
            Self::Ridge => "ridge",
            Self::Peak => "peak",
            Self::Brink => "brink",
            Self::Spur => "spur",
        }
    }
}

/// The neighbourhood one plate stands in.
///
/// Everything here is a function of the structure, so two ships built the same
/// way read the same and a plate re-derived in the editor reads what the flown
/// ship's plate will.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect)]
pub struct PlateReading {
    /// The face the plate shows to space, as a direction in the ship's cells.
    pub out: IVec3,
    /// The in-plane direction the surface runs FURTHEST along through this
    /// plate, as a positive cardinal in the ship's cells.
    ///
    /// The alignment axis, and the reason the vocabulary exists at all: a rib
    /// run or a trim strip turned to this reads as bolted to the hull, and the
    /// same piece at a free yaw reads as litter. Ties go to the lower axis, so
    /// a square patch of plate still answers the same way every time.
    pub along: IVec3,
    /// The in-plane direction the surface falls away toward, in the ship's
    /// cells, or [`IVec3::ZERO`] where it does not fall one way.
    ///
    /// OUTBOARD, always: an edge only falls where open space stands across
    /// it, so this points off the ship rather than across it. It is
    /// the second alignment axis, and the one [`along`] cannot give - a fairing
    /// or a rim strip turned to this leans out over the edge it stands on
    /// instead of lying down the edge.
    ///
    /// A cardinal on a [`Brink`] and nothing else worth turning to: every other
    /// relief either does not fall, falls at a diagonal, or falls two ways and
    /// cancels. See [`fall_of`].
    ///
    /// [`along`]: PlateReading::along
    /// [`Brink`]: PlateRelief::Brink
    pub fall: IVec3,
    /// What the top of the plate is shaped like.
    pub relief: PlateRelief,
    /// How many of the eight cells around this one IN THE PLANE the surface
    /// carries on into, rather than ending against vacuum: 8 is the middle of a
    /// field of plate, 0 is a lone stud.
    ///
    /// The FINE reading of what the relief classes count coarsely: a
    /// [`Brink`] one cell from the end of a spar and one along the flank of a
    /// wide hull are the same relief and read 3 against 5.
    ///
    /// [`Brink`]: PlateRelief::Brink
    pub enclosure: u8,
    /// How many cells the run of LIKE plate through this one is long, itself
    /// included, measured [`along`] and capped at [`RUN_REACH`].
    ///
    /// Like means same-facing and same [`relief`]: a flat panel's run is its
    /// flat neighbours, and the run of a [`Brink`] is the straight edge of the
    /// ship it lies on. Measuring it per relief rather than only on flat plate
    /// is what makes it useful on a real hull - the derived skin comes out
    /// nearly three quarters falling plate, so a reading that only spoke about
    /// flat panels would be silent about most of every ship.
    ///
    /// [`Brink`]: PlateRelief::Brink
    ///
    /// [`along`]: PlateReading::along
    /// [`relief`]: PlateReading::relief
    pub run: u8,
    /// How many cells of like plate lie between this one and the nearest end of
    /// its patch: 0 is a plate ON the edge of it, and the decoration research
    /// says that is where a greeble wants to be.
    pub border: u8,
    /// How much of its cell the plate fills, in QUARTER cells - the same five
    /// heights its feet are drawn from.
    ///
    /// Free: it is the plate's own volume, which its collider and its health are
    /// already cut from. It is the cheapest way to tell a rim that is nearly a
    /// full panel from a rim that is a sliver of floor, and the two cannot carry
    /// the same piece.
    pub height: u8,
    /// How many cells of structure stand under the plate, capped at the
    /// derivation's own reach.
    ///
    /// Free: [`plate_for`](super::shell_skin::plate_for) already measures it to
    /// decide which way a plate faces, and then drops it. It separates the skin
    /// over the BODY of a ship from the skin over a one-cell spar, which is the
    /// difference between a radiator bank looking bolted on and looking
    /// impossible.
    pub depth: u8,
    /// How many STEPS ACROSS THE SURFACE the nearest FITTING is - a drive, a
    /// bay or a gun mount, the parts that stand proud of the plating and fire
    /// through it. Saturates at [`FITTING_REACH`], which reads as "no fitting
    /// near".
    ///
    /// This is the research's "weight decoration toward link points", answered
    /// with the only fact that discriminates on a hull of cubes: every hull face
    /// offers a socket, so socket proximity is constant, and it is where a ship
    /// SHOOTS FROM that marks where it gets interesting.
    ///
    /// Counted in FACE steps and not in rings, which was measured rather than
    /// chosen: a ring of 1 is the eight cells round a plate, and on a hull as
    /// full of drives and bays as the generator draws that is nearly every plate
    /// on the ship - a rule reading "right beside a nozzle" carpeted 45% of a
    /// hull and starved every rule under it. Four cells is what "beside"
    /// actually means.
    pub fitting: u8,
}

/// Read the neighbourhood of every plate in a derived skin.
///
/// Index-aligned with `plates`, and a pure function of the two arguments: the
/// clad set, each plate's out face and each plate's relief all come off the
/// plates themselves, so this cannot drift from the skin it describes.
pub fn read_plates(structure: &SkinStructure, plates: &[SkinPlate]) -> Vec<PlateReading> {
    // The finished skin, indexed the two ways the walks below ask for it: the
    // clad cells (what a corner's own predicate reads), and what each clad cell
    // WEARS (which way it faces, and whether it is flat).
    let clad: HashSet<IVec3> = plates.iter().map(|plate| plate.cell).collect();
    let surface: HashMap<IVec3, (IVec3, PlateRelief)> = plates
        .iter()
        .map(|plate| (plate.cell, (plate_out(plate), relief_of(&plate.shape))))
        .collect();

    plates
        .iter()
        .map(|plate| {
            let out = plate_out(plate);
            let face = face_of(out);
            let relief = relief_of(&plate.shape);
            let (u, v) = face_plane(face);

            // The four in-plane walks, each stopping twice: once when the
            // surface stops carrying on in the same plane, and once when it
            // stops being the same KIND of place.
            let mut facing = [0u8; 4];
            let mut alike = [0u8; 4];
            for (slot, (axis, sign)) in [(u, 1), (u, -1), (v, 1), (v, -1)].into_iter().enumerate() {
                let (reach, same) = walk(&surface, plate.cell, step(axis, sign), out, relief);
                facing[slot] = reach;
                alike[slot] = same;
            }

            // The alignment axis: whichever way the like run goes further, with
            // the coplanar run as the tiebreak so a lone plate still points the
            // way its own surface does rather than always answering `+X`.
            let span = |spans: [u8; 4]| (spans[0] + spans[1], spans[2] + spans[3]);
            let (first, second) = span(alike);
            let (tie_first, tie_second) = span(facing);
            let along = match (second > first) || (second == first && tie_second > tie_first) {
                true => IVec3::AXES[v],
                false => IVec3::AXES[u],
            };
            let reach = first.max(second);

            PlateReading {
                out,
                along,
                fall: fall_of(plate),
                relief,

                enclosure: enclosure(structure, &clad, plate.cell, u, v),
                run: (reach + 1).min(RUN_REACH),
                border: *alike.iter().min().unwrap_or(&0),
                height: (plate.shape.volume() * f32::from(FULL)).round() as u8,
                depth: support_depth(structure, plate.cell, face) as u8,
                fitting: fitting_distance(structure, plate.cell, u, v),
            }
        })
        .collect()
}

/// How many plates of each relief a skin came out as, as `name xN` pairs.
///
/// What a hull OFFERS is what a style can use, and it is not obvious from
/// looking at one: a hand-built ship is nearly all studs, ridges and spurs at a
/// quarter of a cell, and a rule written for flat panels lands nowhere on it.
/// Logged by both the spawner and the build view, so a rule is tuned against a
/// measurement rather than against a screenshot.
pub fn relief_tally(readings: &[PlateReading]) -> String {
    let count = |wanted: PlateRelief| {
        readings
            .iter()
            .filter(|reading| reading.relief == wanted)
            .count()
    };
    let listed: Vec<String> = RELIEFS
        .into_iter()
        .filter_map(|relief| match count(relief) {
            0 => None,
            found => Some(format!("{} x{found}", relief.name())),
        })
        .collect();
    match listed.is_empty() {
        true => "none".to_string(),
        false => listed.join(", "),
    }
}

/// How far the surface carries on from `cell` in one direction: the number of
/// cells that face the same way, and the number of those that are also the same
/// kind of place.
///
/// The like count can never run past the same-facing one - a plate that faces
/// another way is not part of this surface whatever its shape is - so the two
/// are counted in one walk rather than two.
fn walk(
    surface: &HashMap<IVec3, (IVec3, PlateRelief)>,
    cell: IVec3,
    direction: IVec3,
    out: IVec3,
    kind: PlateRelief,
) -> (u8, u8) {
    let mut carries = 0;
    let mut alike = 0;
    let mut still_alike = true;
    for reach in 1..=RUN_REACH {
        match surface.get(&(cell + direction * reach as i32)) {
            Some((facing, relief)) if *facing == out => {
                carries = reach;
                still_alike &= *relief == kind;
                if still_alike {
                    alike = reach;
                }
            }
            _ => break,
        }
    }
    (carries, alike)
}

/// How many of the eight in-plane cells around `cell` the surface ends against
/// rather than tapering into.
fn enclosure(
    structure: &SkinStructure,
    clad: &HashSet<IVec3>,
    cell: IVec3,
    u: usize,
    v: usize,
) -> u8 {
    let mut count = 0;
    for du in -1..=1 {
        for dv in -1..=1 {
            if du == 0 && dv == 0 {
                continue;
            }
            let next = cell + step(u, du) + step(v, dv);
            count += u8::from(ends_against(structure, clad, next));
        }
    }
    count
}

/// How many face steps away, in the plate's own plane, the nearest FITTING is.
///
/// A fitting is a cell that fires through some face, which is a drive, a bay or
/// a gun mount and nothing else. Read off the exit and not off an absent socket:
/// a fitting's flanks carry nothing to mate either, and so does an authored hull
/// with a face left bare.
///
/// Walks outward a step at a time, so the first hit is the answer. Saturates at
/// [`FITTING_REACH`]. See [`PlateReading::fitting`] for why the distance is
/// counted in face steps rather than in rings.
fn fitting_distance(structure: &SkinStructure, cell: IVec3, u: usize, v: usize) -> u8 {
    for reach in 1..FITTING_REACH {
        let far = i32::from(reach);
        for du in -far..=far {
            // The rim of the diamond, not its inside: the nearer cells were
            // answered by an earlier pass. The two sides meet where `dv` is
            // zero, which costs one repeated lookup and no branch.
            let dv = far - du.abs();
            for dv in [dv, -dv] {
                if structure.fires_at_all(cell + step(u, du) + step(v, dv)) {
                    return reach;
                }
            }
        }
    }
    FITTING_REACH
}

/// The direction a plate shows to space, in the ship's cells.
///
/// Off the INTEGERS the derivation already stored - a plate's anchor is the cell
/// across its own floor - rather than off its quaternion, so nothing here has an
/// epsilon in it.
fn plate_out(plate: &SkinPlate) -> IVec3 {
    plate.cell - plate.anchor
}

/// The [`FACES`] index of a cardinal direction. Every caller here is handed one
/// the derivation built, so a miss is impossible and falls back to `+X`.
fn face_of(out: IVec3) -> usize {
    FACES.iter().position(|face| *face == out).unwrap_or(0)
}

/// What the top of a plate wearing `shape` is shaped like.
///
/// A plate whose top neither falls at an edge nor is capped at a corner is
/// [`Flat`], at either level. Any other whole-cell plate climbs structure
/// beside it and is a [`Step`] whatever its edges do. A half-cell plate is
/// classed by which of its edges FALL - see [`fallen_corners`] - and the count
/// is the number of directions it has vacuum in.
///
/// [`Flat`]: PlateRelief::Flat
/// [`Step`]: PlateRelief::Step
pub fn relief_of(shape: &ShellShape) -> PlateRelief {
    let falls: [bool; 4] = std::array::from_fn(|edge| falls(shape, edge));
    let count = falls.iter().filter(|falls| **falls).count();
    let capped = shape
        .soft_corners
        .iter()
        .any(|corner| *corner < shape.level);
    if count == 0 && !capped {
        return PlateRelief::Flat;
    }
    if shape.level == FULL {
        return PlateRelief::Step;
    }
    match count {
        1 => PlateRelief::Brink,
        2 if falls[0] == falls[2] => PlateRelief::Ridge,
        4 => PlateRelief::Peak,
        _ => PlateRelief::Spur,
    }
}

/// Whether the hull falls away across edge `edge`: the top comes down below
/// the plate's level there, or folds round a convex hull edge onto the next
/// face. The derivation does either for one reason only, which is open space
/// across the edge.
fn falls(shape: &ShellShape, edge: usize) -> bool {
    shape.feet[edge] < shape.level
        || matches!(
            shape.edges[edge],
            ShellEdgeType::Fold | ShellEdgeType::Skirt
        )
}

/// Which of a shape's four corner slots stand beside a falling edge, as a bit
/// per slot in the order the corners are read. Corner `i` is where edge
/// `i - 1` ends and edge `i` starts.
pub fn fallen_corners(shape: &ShellShape) -> u8 {
    (0..4).fold(0u8, |mask, slot| {
        match falls(shape, slot) || falls(shape, (slot + 3) % 4) {
            true => mask | 1 << slot,
            false => mask,
        }
    })
}

/// The in-plane direction a plate's surface falls away toward, in the SHIP's
/// cells, or [`IVec3::ZERO`] where it does not fall one way.
///
/// The sum of the directions of the [`fallen_corners`], taken in the shape's
/// own frame and then turned by the plate's own rotation - which is the same
/// path [`plate_for`](super::shell_skin::plate_for) read the shape along, so
/// nothing here re-derives a face or an axis.
///
/// The sum is the whole trick, and it is why the answer is worth having:
/// [`Brink`]'s two corners add to the CARDINAL between them, an outer corner's
/// three add to the diagonal off the ship, and a [`Peak`] or a [`Ridge`], which
/// fall every way and two ways, cancel.
///
/// [`Brink`]: PlateRelief::Brink
/// [`Peak`]: PlateRelief::Peak
/// [`Ridge`]: PlateRelief::Ridge
fn fall_of(plate: &SkinPlate) -> IVec3 {
    let fallen = fallen_corners(&plate.shape);
    let mut local = Vec3::ZERO;
    for (slot, &(x, z)) in FACE_CORNERS.iter().enumerate() {
        if fallen & 1 << slot != 0 {
            local += Vec3::new(x as f32, 0.0, z as f32);
        }
    }
    let fall = plate.rotation * local;
    // Every component is a sum of unit steps turned by a grid rotation, so it
    // lands on a whole number and the half is only ever a float epsilon.
    IVec3::from(std::array::from_fn(|axis| match fall[axis] {
        component if component > 0.5 => 1,
        component if component < -0.5 => -1,
        _ => 0,
    }))
}
