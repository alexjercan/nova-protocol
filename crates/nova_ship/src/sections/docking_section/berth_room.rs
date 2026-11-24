//! The room a docking hull takes at a port, as pure geometry: the hull's
//! extent about its own port ([`PortExtent`]), the DOCK corridor its approach
//! sweeps into a port ([`CorridorSweep`]) and the berth it fills once docked
//! ([`berth_volume`]).
//!
//! ONE rule for the readers that must agree. The live approach plans its
//! corridor with it from live colliders (`flight::dock_corridor`), a station
//! layout keeps its kept port clear of every other berth with it from design
//! data ([`DesignPort::blocked_by`]), parking keeps a sale hull out of the
//! kept port's corridor and out of the corridor of the port it leaves open
//! for visitors ([`DesignPort::blocked_by_hull`]), and decoration keeps out
//! of every port's corridor and inside the bare hull's [`PortExtent`]
//! (`skin_decor::DecorKeepOut`).
//!
//! Engine units throughout, in whatever frame the caller gives every input.

use avian3d::{
    parry::{math::Pose, query::ShapeCastOptions},
    prelude::*,
};
use bevy::prelude::*;

use super::{port::PORT_FACE, DockingEnvelope, PortPose, BERTH_GAP, GAP_SLACK};
use crate::sections::{
    base_section::{PlacedSectionCollider, SectionConfig, SectionKind},
    design_sections::DesignSection,
    hull_buy::design_envelope,
};

/// The separation, engine units (2.5 m), inside which the corridor sweep
/// counts a collider as hit. Below [`BERTH_GAP`], so station plating flush
/// with the host port's face, one berth gap from a hull whose port face is
/// its foremost point, is not a hit. A hull part reaching past its own port
/// into that gap, or plating standing proud of the port, is.
pub const DOCK_CORRIDOR_SKIN: f32 = 0.25;

/// How far the two port axes may be off opposed while leg B flies, radians:
/// the gate the final leg starts on. The sweep tilts the hull by this much.
pub const DOCK_FINAL_LEG_ANGLE: f32 = 10.0_f32.to_radians();

/// How far the hull's port may sit off the station port's axis while leg B
/// flies, engine units: the gate the final leg starts on. The sweep widens
/// the hull by this much.
pub const DOCK_FINAL_LEG_LATERAL: f32 = 0.3;

/// The berth gap a DOCK approach's final leg rests at for a pair graded
/// against `envelope`: the scripted berth gap, or the capture distance where
/// that is tighter.
pub fn dock_berth_gap(envelope: DockingEnvelope) -> f32 {
    BERTH_GAP.min(envelope.capture_distance)
}

impl PortPose {
    /// The pose of a port section standing at `position`, turned by
    /// `rotation`, in the frame both are given in.
    pub fn of_section(position: Vec3, rotation: Quat) -> Self {
        Self {
            face: position + rotation * PORT_FACE,
            axis: rotation * Vec3::NEG_Z,
        }
    }
}

/// The slack, engine units (1 cm), [`PortExtent::holds`] grants a corner:
/// float noise between two measures of one face, never a real reach.
const HOLDS_TOLERANCE: f32 = 1e-3;

/// A hull measured about one of its own docking ports, in that port's frame:
/// how far the hull reaches off the port axis, and how far in front of and
/// behind the port face it reaches. Roll about the port axis does not change
/// any of it, which is why it can be swept while an approach leaves roll free.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PortExtent {
    /// The furthest any collider corner stands off the port axis.
    pub radius: f32,
    /// The least depth behind the port face of any corner; negative where the
    /// hull reaches past its own port.
    pub front: f32,
    /// The greatest depth behind the port face of any corner.
    pub back: f32,
    /// The furthest any corner stands from the port face's centre: the lever a
    /// tilt of the hull swings it sideways through.
    pub reach: f32,
}

impl PortExtent {
    /// Measure `corners` about `port`, all in one frame. `None` with no
    /// corner.
    pub fn measure(port: PortPose, corners: impl IntoIterator<Item = Vec3>) -> Option<Self> {
        corners
            .into_iter()
            .fold(None, |extent: Option<Self>, corner| {
                let offset = corner - port.face;
                let along = offset.dot(port.axis);
                let (depth, radius, reach) = (
                    -along,
                    (offset - port.axis * along).length(),
                    offset.length(),
                );
                Some(match extent {
                    None => Self {
                        radius,
                        front: depth,
                        back: depth,
                        reach,
                    },
                    Some(extent) => Self {
                        radius: extent.radius.max(radius),
                        front: extent.front.min(depth),
                        back: extent.back.max(depth),
                        reach: extent.reach.max(reach),
                    },
                })
            })
    }

    /// A design measured about its port section `port`: every box of its
    /// [`design_envelope`], skin plates included where `skin` says it wears
    /// them, as the live hull's colliders stand. `None` when the design has
    /// no box.
    ///
    /// # Panics
    ///
    /// When `port` is not in `sections`.
    pub fn of_design(sections: &[DesignSection], skin: bool, port: usize) -> Option<Self> {
        let port = &sections[port];
        Self::measure(
            PortPose::of_section(port.position, port.rotation),
            design_envelope(sections, skin, (Vec3::ZERO, Quat::IDENTITY))
                .into_iter()
                .flat_map(box_corners),
        )
    }

    /// The least extent that holds both `self` and `other`: the bound a
    /// family of hulls docks inside.
    pub fn covering(self, other: Self) -> Self {
        Self {
            radius: self.radius.max(other.radius),
            front: self.front.min(other.front),
            back: self.back.max(other.back),
            reach: self.reach.max(other.reach),
        }
    }

    /// Whether `other`, measured about the same port, lies inside `self`: no
    /// wider, no further forward or back and no longer a lever. Within
    /// [`HOLDS_TOLERANCE`], so a corner measured twice on one face reads as
    /// held.
    pub fn holds(&self, other: &Self) -> bool {
        other.radius <= self.radius + HOLDS_TOLERANCE
            && other.front >= self.front - HOLDS_TOLERANCE
            && other.back <= self.back + HOLDS_TOLERANCE
            && other.reach <= self.reach + HOLDS_TOLERANCE
    }

    /// The swept volume of the hull at any roll: a cylinder on the port axis,
    /// as its port-offset allowance, its radius, and its front and back depths
    /// behind the port face.
    ///
    /// The allowance, and so the radius, takes the sideways swing of a hull
    /// tilted up to [`DOCK_FINAL_LEG_ANGLE`] and offset up to
    /// [`DOCK_FINAL_LEG_LATERAL`], the gates leg B starts on. The length is
    /// the hull's own. A tilt also moves one rim point of the front forward by
    /// up to `radius * sin`, and that is not swept: the hull holds the axes
    /// opposed as it closes, so its tilt at the berth is far under the gate,
    /// and the berth gap less [`DOCK_CORRIDOR_SKIN`] is the margin left for
    /// it.
    pub fn swept(&self) -> (f32, f32, f32, f32) {
        let lateral = self.reach * DOCK_FINAL_LEG_ANGLE.tan() + DOCK_FINAL_LEG_LATERAL;
        (lateral, self.radius + lateral, self.front, self.back)
    }
}

/// The eight corners of `boxed`'s own collider box, posed: what a hull's
/// [`PortExtent`] is measured over.
pub fn box_corners(boxed: PlacedSectionCollider) -> [Vec3; 8] {
    let half = boxed.collider.aabb_half_extents();
    std::array::from_fn(|corner| {
        let sign = |bit: usize| if corner & bit == 0 { -1.0 } else { 1.0 };
        boxed.position + boxed.rotation * (half * Vec3::new(sign(1), sign(2), sign(4)))
    })
}

/// One DOCK corridor's sweep: the hull's roll-swept cylinder
/// ([`PortExtent::swept`]) at the corridor entry, turned onto the station
/// port's axis, and the cast that closes it to the berth gap.
pub struct CorridorSweep {
    /// The swept hull.
    pub shape: Collider,
    /// Where the cast starts: the swept hull with its port face at the entry.
    pub start: Vec3,
    /// The swept hull's turn: its axis on the station port's.
    pub rotation: Quat,
    /// In along the station port's axis.
    pub direction: Dir3,
    /// The cast's length, from the entry to the berth gap, and its skin.
    pub config: ShapeCastConfig,
    /// How far out on the station port's axis the corridor starts, engine
    /// units from the station port's face.
    pub entry: f32,
    /// The swept hull's port-offset allowance.
    pub lateral: f32,
}

impl CorridorSweep {
    /// The sweep of `hull` into `station_port` from `entry`, engine units out
    /// on its axis, to `berth_gap`. `None` when the port has no axis.
    pub fn new(
        station_port: PortPose,
        hull: &PortExtent,
        berth_gap: f32,
        entry: f32,
    ) -> Option<Self> {
        let axis = station_port.axis;
        let (lateral, radius, front, back) = hull.swept();
        Some(Self {
            shape: Collider::cylinder(radius, back - front),
            start: station_port.face + axis * (entry + (front + back) * 0.5),
            rotation: Quat::from_rotation_arc(Vec3::Y, axis),
            direction: Dir3::new(-axis).ok()?,
            config: ShapeCastConfig {
                max_distance: entry - berth_gap,
                target_distance: DOCK_CORRIDOR_SKIN,
                compute_contact_on_penetration: true,
                ignore_origin_penetration: false,
            },
            entry,
            lateral,
        })
    }

    /// Whether the sweep meets `collider` standing at `position` turned by
    /// `rotation`: the one cast avian's spatial query runs against each
    /// collider it reaches, with the same options.
    ///
    /// # Panics
    ///
    /// When parry cannot cast the sweep's cylinder against `collider`'s
    /// shape: the callers pass cylinders and cuboids.
    pub fn meets(&self, collider: &Collider, position: Vec3, rotation: Quat) -> bool {
        avian3d::parry::query::cast_shapes(
            &Pose::from_parts(position, rotation),
            Vec3::ZERO,
            collider.shape_scaled().as_ref(),
            &Pose::from_parts(self.start, self.rotation),
            self.direction.as_vec3(),
            self.shape.shape_scaled().as_ref(),
            ShapeCastOptions {
                max_time_of_impact: self.config.max_distance,
                target_distance: self.config.target_distance,
                stop_at_penetration: !self.config.ignore_origin_penetration,
                compute_impact_geometry_on_penetration: self.config.compute_contact_on_penetration,
            },
        )
        .expect("CorridorSweep::meets: parry casts a cylinder against a cylinder or a cuboid")
        .is_some()
    }
}

/// The room a hull of `hull` fills once docked at `station_port` on a pair
/// graded against `envelope`, at any roll and any capture gap, as a cylinder
/// on the port's axis: its swept hull ([`PortExtent::swept`], the shape its
/// own corridor casts), from its front at a closed gap to its back at the
/// widest gap a capture is made at. As (shape, centre, turn).
pub fn berth_volume(
    station_port: PortPose,
    hull: &PortExtent,
    envelope: DockingEnvelope,
) -> (Collider, Vec3, Quat) {
    let (_, radius, front, back) = hull.swept();
    let far = back + envelope.capture_distance + GAP_SLACK;
    let axis = station_port.axis;
    (
        Collider::cylinder(radius, far - front),
        station_port.face + axis * ((front + far) * 0.5),
        Quat::from_rotation_arc(Vec3::Y, axis),
    )
}

/// One docking port of a design: its section index, its pose in the design
/// root's frame and its capture envelope.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DesignPort {
    /// The port's index in the design's sections.
    pub index: usize,
    /// Its face and outward axis in the root's frame.
    pub pose: PortPose,
    /// Its capture envelope.
    pub envelope: DockingEnvelope,
}

impl DesignPort {
    /// The section `config`, at `index` in its design, standing at `position`
    /// turned by `rotation` in the root's frame, as a port. `None` when it is
    /// no docking port.
    pub fn of(
        index: usize,
        position: Vec3,
        rotation: Quat,
        config: &SectionConfig,
    ) -> Option<Self> {
        match &config.kind {
            SectionKind::Docking(docking) => Some(Self {
                index,
                pose: PortPose::of_section(position, rotation),
                envelope: docking.envelope(),
            }),
            _ => None,
        }
    }

    /// Every docking port of `sections`, in design order.
    pub fn all(sections: &[DesignSection]) -> Vec<Self> {
        sections
            .iter()
            .enumerate()
            .filter_map(|(index, section)| {
                Self::of(index, section.position, section.rotation, &section.config)
            })
            .collect()
    }

    /// The corridor a hull of `hull` flies into this port, from out on its
    /// axis past anything `room` (the centre and radius of a sphere) holds,
    /// to the berth gap of this port's envelope. A ship docking for real
    /// starts its final leg nearer (`dock_entry`); past that the corridor
    /// only takes room nothing in `room` can stand in.
    pub fn corridor(&self, hull: &PortExtent, room: (Vec3, f32)) -> Option<CorridorSweep> {
        let (centre, radius) = room;
        // Out there the hull's nearest point, `front` behind its port face,
        // stands past the sphere.
        let entry = (centre - self.pose.face).length() + radius + hull.front.abs();
        CorridorSweep::new(
            self.pose,
            hull,
            dock_berth_gap(self.envelope),
            entry.max(BERTH_GAP),
        )
    }

    /// Whether a hull of `hull` docked at `berth` stands in the DOCK corridor
    /// ([`Self::corridor`]) the same hull flies into this port. Each port
    /// grades its side against its own envelope: the hull's port is taken to
    /// be no stricter. A station keeps its kept port clear this way of every
    /// berth a visitor or a hull for sale may take.
    pub fn blocked_by(&self, berth: &DesignPort, hull: &PortExtent) -> bool {
        self.blocked_by_hull(berth, hull, hull)
    }

    /// Whether a hull of `berth_hull` docked at `berth` stands in the DOCK
    /// corridor ([`Self::corridor`]) a hull of `hull` flies into this port:
    /// [`Self::blocked_by`] for two hulls. Parking keeps a station's port for
    /// visitors clear this way of every hull it parks.
    pub fn blocked_by_hull(
        &self,
        berth: &DesignPort,
        berth_hull: &PortExtent,
        hull: &PortExtent,
    ) -> bool {
        let (shape, centre, turn) = berth_volume(berth.pose, berth_hull, berth.envelope);
        let room = (centre, shape_half_length(berth_hull, berth.envelope));
        self.corridor(hull, room)
            .is_some_and(|sweep| sweep.meets(&shape, centre, turn))
    }

    /// Whether one of `open`, ports that hold no hull, keeps its DOCK
    /// corridor ([`Self::corridor`]) clear for a hull of `visitor` past every
    /// hull in `parked`, each a port beside the extent of the hull docked
    /// there. Parking leaves a station's visitors a port this way.
    pub fn leaves_one_open(
        open: &[Self],
        parked: &[(Self, PortExtent)],
        visitor: &PortExtent,
    ) -> bool {
        open.iter().any(|port| {
            parked
                .iter()
                .all(|(berth, hull)| !port.blocked_by_hull(berth, hull, visitor))
        })
    }

    /// Whether the DOCK corridor ([`Self::corridor`]) a hull of `hull` flies
    /// into this port meets the port's own design: any box of `envelope`
    /// (the design's [`design_envelope`] in the root's frame, sections in
    /// design order, then skin plates) but the port section's own. The live
    /// planner leaves out only the port section too, so a port this refuses
    /// is a port that hull cannot dock at.
    pub fn meets_own_hull(&self, hull: &PortExtent, envelope: &[PlacedSectionCollider]) -> bool {
        let radius = envelope
            .iter()
            .flat_map(|boxed| box_corners(*boxed))
            .map(Vec3::length)
            .fold(0.0, f32::max);
        let Some(sweep) = self.corridor(hull, (Vec3::ZERO, radius)) else {
            return true;
        };
        envelope.iter().enumerate().any(|(index, boxed)| {
            index != self.index
                && sweep.meets(
                    &boxed.collider.to_collider(),
                    boxed.position,
                    boxed.rotation,
                )
        })
    }
}

/// The radius of a sphere about a [`berth_volume`]'s centre that holds it.
fn shape_half_length(hull: &PortExtent, envelope: DockingEnvelope) -> f32 {
    let (_, radius, front, back) = hull.swept();
    let half = (back + envelope.capture_distance + GAP_SLACK - front) * 0.5;
    (half * half + radius * radius).sqrt()
}
