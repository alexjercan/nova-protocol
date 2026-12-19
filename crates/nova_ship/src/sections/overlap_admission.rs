//! OVERLAP ADMISSION: which unmated collider overlaps an ordinary hull may
//! carry.
//!
//! A mated seam may always interpenetrate ([`section_colliders_overlap`]
//! callers exempt it). Everything else used to be refused outright. An
//! ordinary ship may now carry exactly ONE unmated partial overlap, because a
//! sandbox builder testing a rough hull should not be stopped by a box that
//! pokes into its neighbour. The pair is admitted only where every runtime
//! reader of the hull still sees two distinct sections:
//!
//! - the socket graph derives: finite poses, one mate per socket, one
//!   connected hull ([`derive_link_point_graph`]);
//! - the pair's footprint cells are disjoint, because the skin's cell map keeps
//!   one section per cell ([`read_structure`]);
//! - each of the pair's cell maps is proved: its cells fill a box of its
//!   footprint's size, and its collider holds no cell centre outside that box.
//!   A footprint read from a collider that is not a whole-cell box, or turned
//!   off the axes, is only a fallback, and a fallback cannot prove the pair
//!   disjoint;
//! - neither collider holds the other's centre, because blast falloff and the
//!   shared-entry blast rule measure to collider centres;
//! - no exit on the hull is blocked ([`blocked_exits`]).
//!
//! Anything else fails closed: a second pair, an embedded or stacked part, an
//! unproved cell map, a broken graph or a blocked exit keeps every unmated
//! pair a refusal. Station hulls do not call this; they refuse every unmated
//! overlap.
//!
//! Only Mod Editor Play admits the pair. The editor judges the hull a
//! placement would build, and the ship lint judges a hull for an editor Play
//! launch with this rule; every other lane refuses each unmated pair.

use bevy::prelude::*;

use crate::sections::{
    base_section::prelude::{
        section_colliders_overlap, PlacedSectionCollider, SectionCollider, SectionFootprint,
        SECTION_OVERLAP_EPSILON,
    },
    clearance::prelude::{blocked_exits, ship_exits},
    link_points::prelude::{
        candidate_link_point_mates, derive_link_point_graph, LinkPoint, PlacedSectionLinkPoints,
    },
    shell_skin::prelude::{read_structure, PlacedPart},
};

/// The prelude: `HullSection`, `HullOverlapType`, `OverlapRefusalType`,
/// `judge_hull_overlaps` and `unmated_overlaps`.
pub mod prelude {
    pub use super::{
        judge_hull_overlaps, unmated_overlaps, HullOverlapType, HullSection, OverlapRefusalType,
    };
}

/// One section of a hull in ship-root space, as the overlap admission reads it.
#[derive(Clone, Copy, Debug)]
pub struct HullSection<'a> {
    /// Section origin.
    pub position: Vec3,
    /// Section rotation.
    pub rotation: Quat,
    /// Section-local sockets.
    pub link_points: &'a [LinkPoint],
    /// Authored collider.
    pub collider: SectionCollider,
    /// The direction the section fires, launches or exhausts, in its own frame.
    /// See [`crate::sections::clearance::exit_normal`].
    pub exit: Option<Vec3>,
}

impl HullSection<'_> {
    fn bounds(&self) -> PlacedSectionCollider {
        PlacedSectionCollider {
            position: self.position,
            rotation: self.rotation,
            collider: self.collider,
        }
    }

    fn sockets(&self) -> PlacedSectionLinkPoints<'_> {
        PlacedSectionLinkPoints {
            position: self.position,
            rotation: self.rotation,
            link_points: self.link_points,
        }
    }

    fn part(&self) -> PlacedPart<'_> {
        PlacedPart {
            position: self.position,
            rotation: self.rotation,
            link_points: self.link_points,
            footprint: *SectionFootprint::from_collider(self.collider),
            exit: self.exit,
        }
    }
}

/// Why a hull's unmated overlap cannot be admitted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OverlapRefusalType {
    /// More than one unmated pair interpenetrates.
    Several,
    /// The socket graph does not derive: a non-finite or non-unit pose, a
    /// malformed or ambiguous socket, or a disconnected hull.
    Graph,
    /// The pair shares a footprint cell: a stacked part.
    SharedCell,
    /// A part of the pair has a cell map its collider does not prove: an
    /// oversize fallback footprint, or cells turned off the axes.
    UnprovedFootprint,
    /// One collider holds the other's centre: an embedded part.
    Embedded,
    /// An exit on the hull is blocked.
    BlockedExit,
}

/// What a hull's unmated collider overlaps amount to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HullOverlapType {
    /// No unmated pair interpenetrates.
    Clear,
    /// One partial overlap the hull may carry, as section indices, lower first.
    Admitted((usize, usize)),
    /// Every unmated pair, lower index first, and the first reason the hull
    /// cannot carry them.
    Refused {
        /// The interpenetrating unmated pairs.
        pairs: Vec<(usize, usize)>,
        /// Why they cannot stand.
        reason: OverlapRefusalType,
    },
}

/// Every pair of sections whose collider boxes interpenetrate and that offer
/// each other no socket, as `(lower, higher)` section indices.
///
/// Exempt pairs are the authored socket pairs ([`candidate_link_point_mates`]),
/// not the derived graph's mates: a hull whose graph fails still has authored
/// interfaces, and that failure is reported on its own.
pub fn unmated_overlaps(hull: &[HullSection<'_>]) -> Vec<(usize, usize)> {
    let sockets: Vec<_> = hull.iter().map(HullSection::sockets).collect();
    let mated: std::collections::BTreeSet<(usize, usize)> = candidate_link_point_mates(&sockets)
        .into_iter()
        .map(|mate| {
            let (a, b) = (mate.a.section_index, mate.b.section_index);
            (a.min(b), a.max(b))
        })
        .collect();
    let mut pairs = Vec::new();
    for i in 0..hull.len() {
        for j in (i + 1)..hull.len() {
            if !mated.contains(&(i, j))
                && section_colliders_overlap(hull[i].bounds(), hull[j].bounds())
            {
                pairs.push((i, j));
            }
        }
    }
    pairs
}

/// Judge a hull's unmated overlaps against the admission rule in the module
/// docs. Checks run in [`OverlapRefusalType`] order and the first failure is
/// the reason.
pub fn judge_hull_overlaps(hull: &[HullSection<'_>]) -> HullOverlapType {
    let pairs = unmated_overlaps(hull);
    let refused = |pairs: Vec<(usize, usize)>, reason| HullOverlapType::Refused { pairs, reason };
    let pair = match pairs.as_slice() {
        [] => return HullOverlapType::Clear,
        [pair] => *pair,
        _ => return refused(pairs, OverlapRefusalType::Several),
    };

    let sockets: Vec<_> = hull.iter().map(HullSection::sockets).collect();
    if derive_link_point_graph(&sockets).is_err() {
        return refused(pairs, OverlapRefusalType::Graph);
    }

    let parts: Vec<_> = hull.iter().map(HullSection::part).collect();
    let (structure, phase, cells) = read_structure(&parts);
    let (a, b) = pair;
    if cells[a].iter().any(|cell| cells[b].contains(cell)) {
        return refused(pairs, OverlapRefusalType::SharedCell);
    }
    if !footprint_proved(&hull[a], &cells[a], phase)
        || !footprint_proved(&hull[b], &cells[b], phase)
    {
        return refused(pairs, OverlapRefusalType::UnprovedFootprint);
    }

    let holds = |outer: &HullSection<'_>, centre: Vec3| {
        (centre - outer.position)
            .abs()
            .cmple(outer.bounds().half_extents())
            .all()
    };
    if holds(&hull[a], hull[b].position) || holds(&hull[b], hull[a].position) {
        return refused(pairs, OverlapRefusalType::Embedded);
    }

    if !blocked_exits(&structure, &ship_exits(&parts, &cells)).is_empty() {
        return refused(pairs, OverlapRefusalType::BlockedExit);
    }

    HullOverlapType::Admitted(pair)
}

/// Whether `section`'s cell map describes its collider.
///
/// The cells must fill their bounding box, as many as the footprint holds: a
/// footprint turned off the axes rounds into fewer cells, or into a diagonal.
/// The collider's turned box must then stop short of every cell centre one
/// cell past that box, so it holds no cell the map leaves out. A fallback
/// one-cell footprint passes only while its collider stays within half a cell
/// of that cell.
fn footprint_proved(section: &HullSection<'_>, cells: &[IVec3], phase: Vec3) -> bool {
    let Some((low, high)) = cells.iter().fold(None, |bounds, &cell| match bounds {
        None => Some((cell, cell)),
        Some((low, high)) => Some((cell.min(low), cell.max(high))),
    }) else {
        return false;
    };
    let footprint = SectionFootprint::from_collider(section.collider).element_product();
    let span = (high - low + IVec3::ONE).element_product();
    if cells.len() != footprint as usize || cells.len() != span as usize {
        return false;
    }
    let reach = section.bounds().half_extents();
    let below = phase + (low - IVec3::ONE).as_vec3();
    let above = phase + (high + IVec3::ONE).as_vec3();
    let margin = Vec3::splat(SECTION_OVERLAP_EPSILON);
    (section.position - reach - below).cmpgt(margin).all()
        && (above - section.position - reach).cmpgt(margin).all()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sections::link_points::prelude::unit_cube_link_points;

    /// A pod one cell wide and 1.4 cells long, bolted on by its `-X` face only.
    const POD: SectionCollider = SectionCollider::Cuboid {
        size: Vec3::new(1.0, 1.0, 1.4),
    };

    fn pod_socket() -> Vec<LinkPoint> {
        vec![LinkPoint {
            id: "negative_x".to_string(),
            position: Vec3::NEG_X * 0.5,
            normal: Vec3::NEG_X,
        }]
    }

    fn section(position: Vec3, link_points: &[LinkPoint]) -> HullSection<'_> {
        HullSection {
            position,
            rotation: Quat::IDENTITY,
            link_points,
            collider: SectionCollider::default(),
            exit: None,
        }
    }

    /// `core` and `aft` down the spine, `pod` off `core`'s `+X` and `arm` off
    /// `aft`'s. The pod reaches 0.2 cells into the arm, and the two share no
    /// socket.
    fn hull<'a>(cube: &'a [LinkPoint], pod: &'a [LinkPoint]) -> Vec<HullSection<'a>> {
        vec![
            section(Vec3::ZERO, cube),
            section(Vec3::Z, cube),
            HullSection {
                collider: POD,
                ..section(Vec3::X, pod)
            },
            section(Vec3::new(1.0, 0.0, 1.0), cube),
        ]
    }

    #[test]
    fn one_partial_unmated_overlap_on_a_sound_hull_is_admitted() {
        let (cube, pod) = (unit_cube_link_points(), pod_socket());
        // 1.4 cells long is read as one cell, a fallback; it is proved because
        // the pod stops 0.3 cells short of the next cell centre either way.
        assert_eq!(*SectionFootprint::from_collider(POD), UVec3::ONE);

        assert_eq!(
            judge_hull_overlaps(&hull(&cube, &pod)),
            HullOverlapType::Admitted((2, 3))
        );

        // The control: a unit pod touches the arm face to face, no overlap.
        let mut flush = hull(&cube, &pod);
        flush[2].collider = SectionCollider::default();
        assert_eq!(judge_hull_overlaps(&flush), HullOverlapType::Clear);
    }

    #[test]
    fn a_second_unmated_overlap_refuses_both() {
        let (cube, pod) = (unit_cube_link_points(), pod_socket());
        let mut ship = hull(&cube, &pod);
        // A fore section and its own arm: the pod now reaches into both arms.
        ship.push(section(Vec3::NEG_Z, &cube));
        ship.push(section(Vec3::new(1.0, 0.0, -1.0), &cube));

        assert_eq!(
            judge_hull_overlaps(&ship),
            HullOverlapType::Refused {
                pairs: vec![(2, 3), (2, 5)],
                reason: OverlapRefusalType::Several,
            }
        );
    }

    #[test]
    fn an_overlap_on_a_disconnected_hull_is_refused() {
        let cube = unit_cube_link_points();
        // A pod with no socket floats off the hull.
        let ship = hull(&cube, &[]);

        assert_eq!(
            judge_hull_overlaps(&ship),
            HullOverlapType::Refused {
                pairs: vec![(2, 3)],
                reason: OverlapRefusalType::Graph,
            }
        );
    }

    #[test]
    fn a_stacked_part_in_the_cell_of_another_is_refused() {
        let cube = unit_cube_link_points();
        // The pod hangs 0.6 cells aft of its socket, so it still mates `core`
        // while its centre rounds into the arm's cell.
        let pod = vec![LinkPoint {
            id: "negative_x".to_string(),
            position: Vec3::new(-0.5, 0.0, -0.6),
            normal: Vec3::NEG_X,
        }];
        let mut ship = hull(&cube, &pod);
        ship[2].position = Vec3::new(1.0, 0.0, 0.6);

        let HullOverlapType::Refused { reason, .. } = judge_hull_overlaps(&ship) else {
            panic!("a stacked pod must be refused");
        };
        assert_eq!(reason, OverlapRefusalType::SharedCell);
    }

    #[test]
    fn a_part_holding_its_neighbours_centre_is_refused() {
        let (cube, pod) = (unit_cube_link_points(), pod_socket());
        // The arm hangs 0.1 cells fore of its socket, off the lattice: it still
        // mates `aft` and rounds into its own cell, but a 1.9-long pod, whose
        // cell map is proved, reaches past the arm's centre.
        let arm = vec![LinkPoint {
            id: "negative_x".to_string(),
            position: Vec3::new(-0.5, 0.0, 0.1),
            normal: Vec3::NEG_X,
        }];
        let mut ship = hull(&cube, &pod);
        ship[2].collider = SectionCollider::Cuboid {
            size: Vec3::new(1.0, 1.0, 1.9),
        };
        ship[3] = section(Vec3::new(1.0, 0.0, 0.9), &arm);

        let HullOverlapType::Refused { reason, .. } = judge_hull_overlaps(&ship) else {
            panic!("an embedded pod must be refused");
        };
        assert_eq!(reason, OverlapRefusalType::Embedded);
    }

    /// `core`, `aft` and `aft2` down the spine, the pod off `core`'s `+X` and
    /// the arm off `aft2`'s, two cells from the pod.
    fn long_hull<'a>(
        cube: &'a [LinkPoint],
        pod: &'a [LinkPoint],
        collider: SectionCollider,
    ) -> Vec<HullSection<'a>> {
        vec![
            section(Vec3::ZERO, cube),
            section(Vec3::Z, cube),
            section(Vec3::Z * 2.0, cube),
            HullSection {
                collider,
                ..section(Vec3::X, pod)
            },
            section(Vec3::new(1.0, 0.0, 2.0), cube),
        ]
    }

    #[test]
    fn an_oversize_part_read_as_one_cell_is_refused() {
        let (cube, pod) = (unit_cube_link_points(), pod_socket());
        // 3.2 cells long is not a whole-cell size, so the pod is read as one
        // cell. It fills the cells either side of it and reaches 0.1 cells into
        // the arm's: the map would call the pair disjoint on a fallback.
        let oversize = SectionCollider::Cuboid {
            size: Vec3::new(1.0, 1.0, 3.2),
        };

        assert_eq!(
            judge_hull_overlaps(&long_hull(&cube, &pod, oversize)),
            HullOverlapType::Refused {
                pairs: vec![(3, 4)],
                reason: OverlapRefusalType::UnprovedFootprint,
            }
        );
    }

    #[test]
    fn a_part_turned_off_the_axes_is_refused() {
        let (cube, pod) = (unit_cube_link_points(), pod_socket());
        // A two-cell pod turned 60 degrees about X: its `-X` socket still
        // mates `core`, but its two cells round into one, and its box rises
        // 1.1 cells above and below that cell.
        let mut ship = hull(&cube, &pod);
        ship[2].collider = SectionCollider::Cuboid {
            size: Vec3::new(1.0, 1.0, 2.0),
        };
        ship[2].rotation = Quat::from_rotation_x(60f32.to_radians());

        assert_eq!(
            judge_hull_overlaps(&ship),
            HullOverlapType::Refused {
                pairs: vec![(2, 3)],
                reason: OverlapRefusalType::UnprovedFootprint,
            }
        );
    }

    #[test]
    fn an_overlap_on_a_hull_with_a_blocked_exit_is_refused() {
        let (cube, pod) = (unit_cube_link_points(), pod_socket());
        let mut ship = hull(&cube, &pod);
        // `aft` fires along `+X`, straight into the arm.
        ship[1].exit = Some(Vec3::X);

        assert_eq!(
            judge_hull_overlaps(&ship),
            HullOverlapType::Refused {
                pairs: vec![(2, 3)],
                reason: OverlapRefusalType::BlockedExit,
            }
        );
    }

    #[test]
    fn a_mated_overlap_is_not_an_unmated_one() {
        let cube = unit_cube_link_points();
        // The pod's socket sits on its far face, so it mates the arm's `-Z`
        // socket while its box reaches into the arm.
        let reaching = vec![LinkPoint {
            id: "positive_z".to_string(),
            position: Vec3::Z * 0.5,
            normal: Vec3::Z,
        }];
        let ship = [
            section(Vec3::new(1.0, 0.0, 1.0), &cube),
            HullSection {
                collider: POD,
                ..section(Vec3::X, &reaching)
            },
        ];

        assert!(unmated_overlaps(&ship).is_empty());
        assert_eq!(judge_hull_overlaps(&ship), HullOverlapType::Clear);
    }
}
