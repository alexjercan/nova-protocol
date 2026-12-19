//! Unmated collider overlaps, shared by editor placement and content lint.

use bevy::prelude::*;

use crate::sections::{
    base_section::prelude::{section_colliders_overlap, PlacedSectionCollider, SectionCollider},
    link_points::prelude::{candidate_link_point_mates, LinkPoint, PlacedSectionLinkPoints},
};

/// Shared hull overlap geometry.
pub mod prelude {
    pub use super::{unmated_overlaps, HullSection};
}

/// One section of a hull in ship-root space.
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
}

/// The `(lower, higher)` indices of every interpenetrating pair without a
/// candidate socket mate. Topology findings are reported separately.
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
