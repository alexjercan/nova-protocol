//! The ships the player owns and left at a station, and the pose rules a
//! hull docked at a station port follows.
//!
//! A ship of the player's own that the player leaves by a Switch while it
//! is docked at a station parks there in place ([`ParkedHull`],
//! [`OwnedShipMarker`](nova_gameplay::prelude::OwnedShipMarker)), docked at
//! the port it holds, its hold whole. [`parked_hull_pose`] and
//! [`parked_hull_clear_pose`] place a hull at a station port;
//! [`outward_berth`] picks a fresh player ship's berth at its start station.
//! [`hull_price_cr`] prices a hull by its recipes: a worker's hire fee and a
//! station's price build on it.

use std::f32::consts::FRAC_PI_2;

use bevy::prelude::*;
use nova_gameplay::prelude::{section_parts_value_cr, GameItems, GameRecipes, SectionClass};

use super::{
    docking_section::{BERTH_GAP, PORT_FACE},
    prelude::*,
};

/// The parked hulls, the price rule and the pose rules.
pub mod prelude {
    pub use super::{
        design_envelope, design_reach, hull_price_cr, outward_berth, parked_hull_clear_pose,
        parked_hull_pose, parked_hull_poses, ParkedHull, ParkedHulls,
    };
}

/// A ship root the player owns, parked at the station it names, docked at
/// one of its ports: a Switch from a hull docked at the same station, or
/// from the station itself, gives the player control of it again. It carries
/// [`OwnedShipMarker`](nova_gameplay::prelude::OwnedShipMarker).
///
/// A parked hull is inert: nobody drives it, it is Neutral, every
/// capability is off, and it is neither lootable nor a body of any cell. It
/// freezes and thaws inside the station's record, and it despawns with the
/// station ([`ParkedHulls`]). A Switch to it moves the player's control
/// onto it, and it leaves the station's parked list.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[relationship(relationship_target = ParkedHulls)]
pub struct ParkedHull(pub Entity);

/// The hulls parked at a station, in park order. Despawning the station
/// despawns them.
#[derive(Component, Debug, Default, Reflect)]
#[relationship_target(relationship = ParkedHull, linked_spawn)]
pub struct ParkedHulls(Vec<Entity>);

/// A hull's price at ask. Sections with no assembly recipe have no recipe value.
pub fn hull_price_cr<'a>(
    items: &GameItems,
    recipes: &GameRecipes,
    sections: impl IntoIterator<Item = &'a str>,
) -> u64 {
    sections
        .into_iter()
        .filter_map(|id| recipes.section_recipe(id))
        .map(|recipe| section_parts_value_cr(&recipe.inputs, items))
        .sum()
}

/// Where a parked hull's root stands so its port lies at a station port:
/// the hull port's retracted face [`BERTH_GAP`] off the station port's,
/// facing it.
///
/// `station` is the station root's world position and rotation.
/// `station_port` and `hull_port` are each port's position and rotation in
/// its own root's frame. The rotation is the station's turned by the
/// shortest arc that points the hull port's outward axis against the
/// station port's.
pub fn parked_hull_pose(
    station: (Vec3, Quat),
    station_port: (Vec3, Quat),
    hull_port: (Vec3, Quat),
) -> (Vec3, Quat) {
    let (position, rotation) = station;
    let port_turn = rotation * station_port.1;
    let face = position + rotation * station_port.0 + port_turn * PORT_FACE;
    let against = port_turn * Vec3::Z;
    let arc = Quat::from_rotation_arc((rotation * hull_port.1 * Vec3::NEG_Z).normalize(), against);
    let turned = (arc * rotation).normalize();
    let reach = turned * (hull_port.0 + hull_port.1 * PORT_FACE);
    (face - against * BERTH_GAP - reach, turned)
}

/// The four poses [`parked_hull_pose`] gives a hull at a station port, rolled
/// a quarter turn at a time about the station port's outward axis through its
/// face. The arguments are [`parked_hull_pose`]'s.
pub fn parked_hull_poses(
    station: (Vec3, Quat),
    station_port: (Vec3, Quat),
    hull_port: (Vec3, Quat),
) -> [(Vec3, Quat); 4] {
    let (at, turn) = parked_hull_pose(station, station_port, hull_port);
    let port = PortPose::of_section(
        station.0 + station.1 * station_port.0,
        station.1 * station_port.1,
    );
    std::array::from_fn(|quarter| {
        let roll = Quat::from_axis_angle(port.axis, FRAC_PI_2 * quarter as f32);
        (
            port.face + roll * (at - port.face),
            (roll * turn).normalize(),
        )
    })
}

/// Where a hull parks at station port `berth` clear of the station and of
/// `obstacles`, as `(position, rotation)` in the station root's frame, or
/// `None` when it fits there at no roll.
///
/// `station` and `hull` are each design's sections in its own root's frame,
/// `hull_port` the hull section that docks and `obstacles` boxes in the
/// station root's frame, such as the envelopes of the owned hulls docked
/// there.
/// `station_envelope` and `hull_envelope` are each design's
/// [`design_envelope`] with its root at the origin, its sections first in
/// design order: the caller derives each once for every port and hull it
/// tries, since a clad design's envelope is its whole skin. The hull is posed
/// by [`parked_hull_poses`], and the first roll where no box of the hull's
/// envelope overlaps one of the station's or an obstacle wins
/// ([`section_colliders_overlap`]). The docking pair needs no exemption: the
/// hull port stands [`BERTH_GAP`] off the station port.
///
/// # Panics
///
/// When `berth` is not in `station` or `hull_port` not in `hull`.
pub fn parked_hull_clear_pose(
    station: &[DesignSection],
    station_envelope: &[PlacedSectionCollider],
    berth: usize,
    hull: &[DesignSection],
    hull_envelope: &[PlacedSectionCollider],
    hull_port: usize,
    obstacles: &[PlacedSectionCollider],
) -> Option<(Vec3, Quat)> {
    let port = &station[berth];
    parked_hull_poses(
        (Vec3::ZERO, Quat::IDENTITY),
        (port.position, port.rotation),
        (hull[hull_port].position, hull[hull_port].rotation),
    )
    .into_iter()
    .find(|&(position, rotation)| {
        hull_envelope
            .iter()
            .map(|boxed| PlacedSectionCollider {
                position: position + rotation * boxed.position,
                rotation: rotation * boxed.rotation,
                collider: boxed.collider,
            })
            .all(|posed| {
                station_envelope
                    .iter()
                    .all(|&boxed| !section_colliders_overlap(posed, boxed))
                    && obstacles
                        .iter()
                        .all(|&obstacle| !section_colliders_overlap(posed, obstacle))
            })
    })
}

/// Where a fresh player ship berths at its starting station, as `(station
/// port, ship port, position, rotation)` with the pose in the station
/// root's frame, or `None` when it stands clear at no port.
///
/// The station's docking ports not in `taken` are tried in turn, the one
/// that faces most squarely away from the station root first and the lowest
/// design index first among equals: a port low in the design can face into
/// the station, where a berth crushes both hulls. At each, every docking
/// port of `ship` not in `ship_taken` (held or not working) in design order,
/// through [`parked_hull_clear_pose`].
/// `station_skin` and `ship_skin` say whether each design wears the derived
/// skin ([`design_envelope`]).
pub fn outward_berth(
    station: &[DesignSection],
    station_skin: bool,
    ship: &[DesignSection],
    ship_skin: bool,
    taken: &[usize],
    ship_taken: &[usize],
    obstacles: &[PlacedSectionCollider],
) -> Option<(usize, usize, Vec3, Quat)> {
    let ports = |sections: &[DesignSection]| -> Vec<usize> {
        (0..sections.len())
            .filter(|&index| sections[index].config.kind.class() == SectionClass::Docking)
            .collect()
    };
    let facing = |index: usize| {
        let port = &station[index];
        (port.rotation * Vec3::NEG_Z).dot(port.position.normalize_or_zero())
    };
    let mut berths: Vec<usize> = ports(station)
        .into_iter()
        .filter(|index| !taken.contains(index))
        .collect();
    berths.sort_by(|&a, &b| facing(b).total_cmp(&facing(a)).then(a.cmp(&b)));
    let own: Vec<usize> = ports(ship)
        .into_iter()
        .filter(|index| !ship_taken.contains(index))
        .collect();
    let station_envelope = design_envelope(station, station_skin, (Vec3::ZERO, Quat::IDENTITY));
    let ship_envelope = design_envelope(ship, ship_skin, (Vec3::ZERO, Quat::IDENTITY));
    berths.into_iter().find_map(|berth| {
        own.iter().find_map(|&port| {
            parked_hull_clear_pose(
                station,
                &station_envelope,
                berth,
                ship,
                &ship_envelope,
                port,
                obstacles,
            )
            .map(|(at, turn)| (berth, port, at, turn))
        })
    })
}

/// Every box a design takes up with its root at `(position, rotation)`:
/// each section's collider, in design order, then, when `skin` says the
/// design wears the derived skin, each plate [`derive_skin`] lays as the
/// box its collider is: its cell's footprint, as tall as the plate's
/// volume, standing on the cell floor it bolts to. A plate stands in an
/// empty cell beside the design's sections, so two clad designs whose
/// sections only touch still clad into each other; their envelopes overlap.
pub fn design_envelope(
    sections: &[DesignSection],
    skin: bool,
    (position, rotation): (Vec3, Quat),
) -> Vec<PlacedSectionCollider> {
    let mut envelope: Vec<PlacedSectionCollider> = sections
        .iter()
        .map(|section| PlacedSectionCollider {
            position: position + rotation * section.position,
            rotation: rotation * section.rotation,
            collider: section.config.base.collider.unwrap_or_default(),
        })
        .collect();
    if skin {
        let placed: Vec<PlacedPart> = sections
            .iter()
            .map(|section| {
                RefitPlacedSection {
                    position: section.position,
                    rotation: section.rotation,
                    config: &section.config,
                    working: true,
                }
                .placed_part()
            })
            .collect();
        let (structure, phase, _) = read_structure(&placed);
        envelope.extend(derive_skin(&structure).iter().map(|plate| {
            let boxed = plate_box(plate, phase);
            PlacedSectionCollider {
                position: position + rotation * boxed.position,
                rotation: rotation * boxed.rotation,
                ..boxed
            }
        }));
    }
    envelope
}

/// The reach (world units) of a design from its root: the furthest corner of
/// any section's collider box.
pub fn design_reach(sections: &[DesignSection]) -> f32 {
    sections
        .iter()
        .map(|section| {
            section.position.length()
                + section
                    .config
                    .base
                    .collider
                    .unwrap_or_default()
                    .aabb_half_extents()
                    .length()
        })
        .fold(0.0, f32::max)
}
