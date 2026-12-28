//! The SURFACE GRAPH: a derived skin read as a quad graph, one cell per plate.
//!
//! A greeble solver needs to know which plate lies across each edge of each
//! plate, and which edge of that neighbour faces back. The derivation already
//! decides what lies across every edge to shape the plate; this module keeps
//! the plate it finds there instead of only the height.
//!
//! Each cell has four edge slots in a frame that turns the same way on every
//! face: `up` is [`link_point_up`] of the out face, `right` is `up x out`, and
//! the slots are numbered up, right, down, left. Seen from outside, every face
//! reads clockwise. The plate's own rotation is not used, because it is chosen
//! to make the shape canonical, and `face_plane` is not used, because its axis
//! pair mirrors on half the faces.
//!
//! The graph holds no geometry. A solver reads the links and the per-cell key
//! only.

use bevy::{platform::collections::HashMap, prelude::*};
use nova_gameplay::prelude::Fnv64;

use crate::sections::{
    link_points::link_point_up,
    shell_skin::{exit_pocket, face_plane, walls, SkinPlate, SkinStructure, FACES},
};

/// The prelude: `skin_surface`, `slot_direction`, `SkinSurface`, `SurfaceCell`,
/// `SurfaceLink` and `SURFACE_SLOTS`.
pub mod prelude {
    pub use super::{
        skin_surface, slot_direction, SkinSurface, SurfaceCell, SurfaceLink, SURFACE_SLOTS,
    };
}

/// The edge slots of one surface cell, in the order up, right, down, left.
pub const SURFACE_SLOTS: usize = 4;

/// The far end of one edge slot: the neighbour cell and the slot of that
/// neighbour that faces back across the same edge.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SurfaceLink {
    /// Index of the neighbour cell in [`SkinSurface::cells`].
    pub cell: usize,
    /// The neighbour's slot, numbered as [`SURFACE_SLOTS`].
    pub slot: u8,
}

/// One cell of the surface graph. Cell `i` is plate `i` of the plates the graph
/// was built from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SurfaceCell {
    /// A hash of the plate's cell and out face. A seeded draw keyed on it does
    /// not move when cells are added or removed elsewhere in the graph.
    pub key: u64,
    /// The neighbour across each slot, or `None` where no plate continues the
    /// surface.
    pub links: [Option<SurfaceLink>; SURFACE_SLOTS],
}

/// A derived skin as a quad graph. Links are mutual: if cell `p` slot `k` names
/// cell `q` slot `m`, then cell `q` slot `m` names cell `p` slot `k`.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct SkinSurface {
    cells: Vec<SurfaceCell>,
}

impl SkinSurface {
    /// The cells, in plate order.
    pub fn cells(&self) -> &[SurfaceCell] {
        &self.cells
    }

    /// The number of cells.
    pub fn len(&self) -> usize {
        self.cells.len()
    }

    /// Whether the graph has no cells.
    pub fn is_empty(&self) -> bool {
        self.cells.is_empty()
    }

    /// The link across `slot` of `cell`.
    pub fn link(&self, cell: usize, slot: usize) -> Option<SurfaceLink> {
        self.cells[cell].links[slot]
    }
}

/// The in-plane step across `slot` of a cell whose plate shows `out`, with
/// slots numbered up, right, down, left.
pub fn slot_direction(out: IVec3, slot: usize) -> IVec3 {
    let up = link_point_up(out.as_vec3()).round().as_ivec3();
    let right = up.cross(out);
    [up, right, -up, -right][slot]
}

/// The surface graph of `plates`, derived from `structure`.
///
/// Across each slot the neighbour is found by the same branches
/// `boundary_heights` reads, in its order:
///
/// - structure the skin climbs: the plate one cell up the wall, else the plate
///   on top of a wall one cell high;
/// - other structure: none, the skin stops there;
/// - a plate in the next cell: that plate, in the same plane or turned;
/// - an exit pocket: none;
/// - open space: the plate round a convex fold, else none.
///
/// A link found from one side only is made mutual when the far slot is free.
/// Mutual links are kept first, then one-sided ones in plate and slot order;
/// a far slot another plate holds leaves this slot a border.
pub fn skin_surface(structure: &SkinStructure, plates: &[SkinPlate]) -> SkinSurface {
    let at: HashMap<IVec3, usize> = plates
        .iter()
        .enumerate()
        .map(|(index, plate)| (plate.cell, index))
        .collect();
    let raw: Vec<[Option<usize>; SURFACE_SLOTS]> = plates
        .iter()
        .map(|plate| {
            std::array::from_fn(|slot| {
                let across = slot_direction(out_of(plate), slot);
                neighbour(structure, plates, &at, plate, across)
            })
        })
        .collect();

    let mut links = vec![[None; SURFACE_SLOTS]; plates.len()];
    for mutual_only in [true, false] {
        for (cell, slots) in raw.iter().enumerate() {
            for (slot, far) in slots.iter().enumerate() {
                let Some(far) = *far else { continue };
                let back = back_slot(&plates[cell], slot, &plates[far]);
                let named = raw[far][back];
                let agrees = match mutual_only {
                    true => named == Some(cell),
                    false => named.is_none() || named == Some(cell),
                };
                if agrees && links[cell][slot].is_none() && links[far][back].is_none() {
                    links[cell][slot] = Some(SurfaceLink {
                        cell: far,
                        slot: back as u8,
                    });
                    links[far][back] = Some(SurfaceLink {
                        cell,
                        slot: slot as u8,
                    });
                }
            }
        }
    }

    SkinSurface {
        cells: plates
            .iter()
            .zip(links)
            .map(|(plate, links)| SurfaceCell {
                key: plate_key(plate),
                links,
            })
            .collect(),
    }
}

/// The direction a plate shows to space: from the structure it bolts to into
/// its own cell.
fn out_of(plate: &SkinPlate) -> IVec3 {
    plate.cell - plate.anchor
}

/// The plate the derivation finds across the edge of `plate` that steps
/// `across`, before the links are made mutual.
fn neighbour(
    structure: &SkinStructure,
    plates: &[SkinPlate],
    at: &HashMap<IVec3, usize>,
    plate: &SkinPlate,
    across: IVec3,
) -> Option<usize> {
    let facing = |cell: IVec3, out: IVec3| {
        at.get(&cell)
            .copied()
            .filter(|index| out_of(&plates[*index]) == out)
    };
    let (cell, n) = (plate.cell, out_of(plate));
    let next = cell + across;
    if structure.filled(next) {
        let face = FACES
            .iter()
            .position(|face| *face == n)
            .expect("a plate shows a cardinal face");
        let (u, v) = face_plane(face);
        match walls(structure, next, u, v) {
            true => facing(cell + n, -across).or_else(|| facing(next + n, n)),
            false => None,
        }
    } else if let Some(index) = at.get(&next) {
        Some(*index)
    } else if exit_pocket(structure, next) {
        None
    } else {
        facing(cell - n + across, across)
    }
}

/// The slot of `far` that faces back toward the edge of `near` across `slot`:
/// the one pointing most toward that edge's midpoint, measured from the
/// middle of `far`'s mounting face. A tie goes to the slot that points most
/// toward `near`'s cell, then to the lower slot.
///
/// Doubled coordinates keep the half-cell points on the integer grid.
fn back_slot(near: &SkinPlate, slot: usize, far: &SkinPlate) -> usize {
    let (near_out, far_out) = (out_of(near), out_of(far));
    let edge = near.cell * 2 - near_out + slot_direction(near_out, slot);
    let centre = far.cell * 2 - far_out;
    let (offset, toward) = (edge - centre, near.cell - far.cell);
    let mut best = (0, i32::MIN);
    for candidate in 0..SURFACE_SLOTS {
        let direction = slot_direction(far_out, candidate);
        let score = 4 * direction.dot(offset) + direction.dot(toward);
        if score > best.1 {
            best = (candidate, score);
        }
    }
    best.0
}

/// [`Fnv64`] over the plate's cell and out face.
fn plate_key(plate: &SkinPlate) -> u64 {
    let out = out_of(plate);
    let mut hash = Fnv64::new();
    for value in [
        plate.cell.x,
        plate.cell.y,
        plate.cell.z,
        out.x,
        out.y,
        out.z,
    ] {
        hash = hash.write(&value.to_le_bytes());
    }
    hash.finish()
}
