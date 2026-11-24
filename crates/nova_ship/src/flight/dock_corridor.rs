//! A DOCK approach's corridor: where on the station port's axis the approach
//! may start its final leg, and the one shape cast that says the whole hull
//! can close from there to the berth without touching anything.
//!
//! Engine units throughout, like every avian `Position` the cast reads.

use avian3d::prelude::*;
use bevy::{
    ecs::{query::QuerySingleError, system::SystemParam},
    prelude::*,
};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;

use super::{
    autopilot::DETOUR_HYSTERESIS,
    state::{resolved_avoid_margin, FlightAvoidMargin, FlightSettings},
};
use crate::{
    prelude::*,
    sections::docking_section::{
        berth_volume, dock_berth_gap, CorridorSweep, DockingEnvelope, PortExtent,
    },
};

/// A live hull measured about one of its own docking ports: its
/// [`PortExtent`], and where its centre of mass rides, which sets where its
/// corridor starts ([`dock_entry`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PortEnvelope {
    /// The hull's extent about the port.
    pub(super) extent: PortExtent,
    /// The centre of mass's distance off the port axis.
    pub(super) com_radius: f32,
    /// The centre of mass's depth behind the port face.
    pub(super) com_depth: f32,
}

impl PortEnvelope {
    /// Measure `corners` about `port`, with the hull's centre of mass
    /// `center_of_mass`, all in one frame.
    pub(super) fn measure(
        port: PortPose,
        center_of_mass: Vec3,
        corners: impl IntoIterator<Item = Vec3>,
    ) -> Option<Self> {
        let offset = center_of_mass - port.face;
        let along = offset.dot(port.axis);
        Some(Self {
            extent: PortExtent::measure(port, corners)?,
            com_radius: (offset - port.axis * along).length(),
            com_depth: -along,
        })
    }
}

/// How far out on the station port's axis the corridor starts, engine units
/// from the station port's face to the hull's: the nearest point at which the
/// centre of mass of the hull, with its axes opposed and at any roll, stands
/// outside the bubble a GOTO leg keeps around the station, so the leg planner
/// flies to it unmoved once the hull has turned. Never inside the berth gap.
///
/// `face` and `axis` are the station port's, `bubble` the station's centre of
/// mass and containment radius, and `clearance` the leg's clearance outside
/// it, all in one frame.
pub(super) fn dock_entry(
    face: Vec3,
    axis: Vec3,
    bubble: (Vec3, f32),
    clearance: f32,
    hull: &PortEnvelope,
    berth_gap: f32,
) -> f32 {
    let (center, radius) = bubble;
    // The leg planner pushes a goal out to its clear clearance plus one unit;
    // the entry stands at that push, plus the centre of mass's swing off the
    // axis.
    let keep = radius + clearance + DETOUR_HYSTERESIS + 1.0 + hull.com_radius;
    let from_center = face - center;
    let along = from_center.dot(axis);
    let off_axis_sq = from_center.length_squared() - along * along;
    let reach_sq = keep * keep - off_axis_sq;
    if reach_sq <= 0.0 {
        return berth_gap;
    }
    // The far root of |from_center + axis * t| = keep: past it, every point on
    // the axis is outside.
    let com_along = -along + reach_sq.sqrt();
    (com_along - hull.com_depth).max(berth_gap)
}

/// The forecast sphere, (body, centre, radius), nearest `entry` along the
/// segment `entry -> berth` that comes within its radius plus `clearance` of
/// it: its body and how far from `entry` the segment passes nearest it.
pub(super) fn forecast_blocker(
    entry: Vec3,
    berth: Vec3,
    clearance: f32,
    forecast: &[(Entity, Vec3, f32)],
) -> Option<(Entity, f32)> {
    let leg = berth - entry;
    let len_sq = leg.length_squared();
    forecast
        .iter()
        .filter_map(|&(body, center, radius)| {
            let t = if len_sq > f32::EPSILON {
                ((center - entry).dot(leg) / len_sq).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let closest = entry + leg * t;
            let keep = radius + clearance;
            (closest.distance_squared(center) < keep * keep)
                .then(|| (body, closest.distance(entry)))
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
}

/// The sweep of `hull` into `station_port` to `berth_gap`, from the entry
/// `bubble` and `clearance` set ([`dock_entry`]). The approach's planner
/// ([`DockCorridors::plan`]) and the corridor an AI berth keeps clear for the
/// player ([`DockCorridors::leaves_player_a_port`]) both cast it. `None` when
/// the port has no axis.
fn corridor_sweep(
    station_port: PortPose,
    bubble: (Vec3, f32),
    clearance: f32,
    hull: &PortEnvelope,
    berth_gap: f32,
) -> Option<CorridorSweep> {
    let entry = dock_entry(
        station_port.face,
        station_port.axis,
        bubble,
        clearance,
        hull,
        berth_gap,
    );
    CorridorSweep::new(station_port, &hull.extent, berth_gap, entry)
}

/// The collider that refused a corridor: what it is and whose.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct DockBlocker {
    /// The collider entity the sweep met, or the field body whose forecast
    /// path crossed the corridor.
    pub(super) collider: Entity,
    /// Its name, where it has one.
    pub(super) name: Option<String>,
    /// Its design-local section id, where the spawn path gave it one.
    pub(super) id: Option<String>,
    /// The body it belongs to, where it is attached to one.
    pub(super) body: Option<Entity>,
    /// How far along the corridor it was met, engine units from the entry.
    pub(super) distance: f32,
}

impl core::fmt::Display for DockBlocker {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(
            f,
            "collider {:?} (name {:?}, id {:?}) of body {:?}, {:.2} u along the corridor",
            self.collider, self.name, self.id, self.body, self.distance
        )
    }
}

/// The world reads a DOCK approach's corridor needs, beside the docking ports
/// themselves.
#[derive(SystemParam)]
pub struct DockCorridors<'w, 's> {
    /// Free ports, their poses and the two bodies.
    pub(super) ports: DockingPorts<'w, 's>,
    /// The collider tree the corridor is swept through.
    spatial: SpatialQuery<'w, 's>,
    /// Every collider attached to a body: the hull being measured, and the
    /// colliders the sweep leaves out.
    body_colliders: Query<'w, 's, &'static RigidBodyColliders>,
    /// A collider's shape and its pose in its body's frame.
    colliders: Query<'w, 's, (&'static Collider, &'static ColliderTransform), Without<Sensor>>,
    /// Sensors overlap and never touch, so the sweep passes through them.
    sensors: Query<'w, 's, (), With<Sensor>>,
    /// Which body a collider the sweep met belongs to.
    collider_of: Query<'w, 's, &'static ColliderOf>,
    /// A body's centre of mass in its own frame.
    centers_of_mass: Query<'w, 's, &'static ComputedCenterOfMass>,
    /// A hull's containment radius about its centre of mass.
    envelopes: Query<'w, 's, &'static HullEnvelopeRadius>,
    /// What a blocker is called.
    labels: Query<'w, 's, (Option<&'static Name>, Option<&'static EntityId>)>,
    /// Which ships a station keeps off its last free port.
    admission: DockAdmission<'w, 's>,
    /// The player's ship, with the arm and the margin its own DOCK legs keep:
    /// the hull whose corridor an AI berth leaves clear.
    players: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static HullRadius>,
            Option<&'static FlightAvoidMargin>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    /// The avoid margin a ship with no override keeps.
    settings: Res<'w, FlightSettings>,
}

impl DockCorridors<'_, '_> {
    /// The station's bubble: its centre of mass in the world and its
    /// containment radius. `None` while the station has no measured hull.
    pub(super) fn bubble(&self, station: Entity) -> Option<(Vec3, f32)> {
        let (position, rotation) = self.ports.body_pose(station)?;
        let center_of_mass = self.centers_of_mass.get(station).ok()?;
        let radius = self.envelopes.get(station).ok()?;
        Some((position + rotation * center_of_mass.0, **radius))
    }

    /// `ship` measured about its port at `port`, in the world frame of this
    /// tick's pose. `None` when the hull has no solid collider.
    fn port_envelope(&self, ship: Entity, port: PortPose) -> Option<PortEnvelope> {
        let (position, rotation) = self.ports.body_pose(ship)?;
        let center_of_mass = self.centers_of_mass.get(ship).ok()?;
        let colliders = self.body_colliders.get(ship).ok()?;
        let corners = colliders
            .iter()
            .filter_map(|collider| self.colliders.get(collider).ok())
            .flat_map(|(collider, pose)| {
                // The shape's own box, so a cuboid section is measured
                // exactly; avian has already scaled the shape.
                let local = collider.aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
                let (min, max) = (local.min, local.max);
                (0..8).map(move |corner: u8| {
                    let point = Vec3::new(
                        if corner & 1 == 0 { min.x } else { max.x },
                        if corner & 2 == 0 { min.y } else { max.y },
                        if corner & 4 == 0 { min.z } else { max.z },
                    );
                    position + rotation * (pose.translation + pose.rotation * point)
                })
            });
        PortEnvelope::measure(port, position + rotation * center_of_mass.0, corners)
    }

    /// The first collider `sweep` meets, leaving out every collider of
    /// `ships`, the station's port section `station_port` and every sensor.
    fn cast(
        &self,
        sweep: &CorridorSweep,
        ships: &[Entity],
        station_port: Entity,
    ) -> Option<ShapeHitData> {
        let excluded = ships
            .iter()
            .filter_map(|ship| self.body_colliders.get(*ship).ok())
            .flat_map(|colliders| colliders.iter())
            .chain([station_port]);
        let filter = SpatialQueryFilter::from_excluded_entities(excluded);
        self.spatial.cast_shape_predicate(
            &sweep.shape,
            sweep.start,
            sweep.rotation,
            sweep.direction,
            &sweep.config,
            &filter,
            &|collider| !self.sensors.contains(collider),
        )
    }

    /// Plan `pair`'s corridor: the entry on the station port's axis, and one
    /// shape cast of the swept hull from there to the berth gap.
    ///
    /// The cast leaves out only the station's port section and every collider
    /// of `ship`. Anything else it meets refuses the pair: a station section
    /// beside the port, a turret, a docked hull, a rock.
    ///
    /// The cast sees the field where it stands now. A body that moves past the
    /// station comes back through `forecast`, its path relative to the station
    /// as (body, centre, radius) spheres: the pair is refused where the hull's
    /// centre of mass, anywhere from the entry to the berth, would come within
    /// a sphere's radius plus `clearance`. A planet the station orbits closely
    /// sweeps every port near its orbit plane once per orbit.
    ///
    /// # Errors
    ///
    /// The first collider the sweep met, or `None` when the hull or the
    /// station cannot be measured.
    pub(super) fn plan(
        &self,
        ship: Entity,
        pair: &DockingPair,
        clearance: f32,
        forecast: &[(Entity, Vec3, f32)],
    ) -> Result<DockPlan, Option<DockBlocker>> {
        let bubble = self.bubble(pair.second_ship).ok_or(None)?;
        let hull = self.port_envelope(ship, pair.first).ok_or(None)?;
        let berth_gap = dock_berth_gap(pair.envelope);
        let sweep = corridor_sweep(pair.second, bubble, clearance, &hull, berth_gap).ok_or(None)?;
        if let Some(hit) = self.cast(&sweep, &[ship], pair.second_section) {
            return Err(Some(self.blocker(
                hit.entity,
                self.collider_of.get(hit.entity).ok().map(|of| of.body),
                hit.distance,
            )));
        }
        // The centre of mass rides `com_depth` behind the port face and up to
        // `com_radius` off the axis, at any roll.
        let axis = pair.second.axis;
        let com_entry = pair.second.face + axis * (sweep.entry + hull.com_depth);
        let com_berth = pair.second.face + axis * (berth_gap + hull.com_depth);
        if let Some((body, distance)) =
            forecast_blocker(com_entry, com_berth, clearance + hull.com_radius, forecast)
        {
            return Err(Some(self.blocker(body, Some(body), distance)));
        }
        Ok(DockPlan {
            own_port: pair.first_section,
            station_port: pair.second_section,
            entry: sweep.entry,
            lateral: sweep.lateral,
        })
    }

    /// Whether `station` keeps `ship` off every free pair of ports between
    /// them, their corridors aside: `ship` is kept off the station's last free
    /// port ([`DockAdmission::kept_off_last_port`]), and docked at any free
    /// port it would block the last free port the player can reach. Its DOCK
    /// approach then waits, as on held ports. `false` with no free pair.
    pub fn keeps_off_every_pair(&self, ship: Entity, station: Entity) -> bool {
        let pairs = self.ports.ranked_pairs(ship, station);
        !pairs.is_empty() && pairs.iter().all(|pair| !self.may_take(pair))
    }

    /// Whether `pair.first_ship` may take `pair`: always, unless its station
    /// keeps it off the last free port ([`DockAdmission::kept_off_last_port`]);
    /// then only while the berth leaves the player a port it can reach
    /// ([`Self::leaves_player_a_port`]).
    pub(super) fn may_take(&self, pair: &DockingPair) -> bool {
        !self
            .admission
            .kept_off_last_port(pair.first_ship, pair.second_ship)
            || self.leaves_player_a_port(pair)
    }

    /// Whether `pair.first_ship`, docked on `pair`, leaves its station a free
    /// port the player's ship can reach: another free station port whose DOCK
    /// corridor, for the player's hull from one of its live ports, meets
    /// nothing in the world now and stays clear of the berth `pair` holds
    /// ([`Self::berth_volume`]). The corridor is the sweep the player's own
    /// approach casts ([`Self::plan`]), with the player's clearance, the hull
    /// arm and avoid margin its legs keep. The field forecast is left out: a
    /// body passing the station clears the corridor again.
    ///
    /// With no other free port it leaves none. With no player ship, or one
    /// with no live docking port, every other free port counts: there is no
    /// hull to keep a corridor for. A berth, a player hull or a station
    /// that cannot be measured leaves none, so the ship waits.
    ///
    /// # Panics
    ///
    /// On more than one player ship.
    pub(super) fn leaves_player_a_port(&self, pair: &DockingPair) -> bool {
        let station = pair.second_ship;
        let others: Vec<(Entity, DockingEnvelope)> = self
            .ports
            .free_ports(station)
            .filter(|(port, _)| *port != pair.second_section)
            .collect();
        if others.is_empty() {
            return false;
        }
        let (player, arm, margin) = match self.players.single() {
            Ok(player) => player,
            Err(QuerySingleError::NoEntities(_)) => return true,
            Err(QuerySingleError::MultipleEntities(_)) => {
                panic!("DockCorridors::leaves_player_a_port: more than one player ship")
            }
        };
        let player_ports: Vec<(Entity, DockingEnvelope)> = self.ports.live_ports(player).collect();
        if player_ports.is_empty() {
            return true;
        }
        let (Some(bubble), Some((berth, berth_at, berth_turn))) =
            (self.bubble(station), self.berth_volume(pair))
        else {
            return false;
        };
        let clearance =
            arm.map_or(0.0, |arm| **arm) + resolved_avoid_margin(margin, &self.settings);
        others.iter().any(|&(port, envelope)| {
            let Some(station_port) = self.ports.pose(port, station) else {
                return false;
            };
            player_ports.iter().any(|&(own, own_envelope)| {
                let Some(hull) = self
                    .ports
                    .pose(own, player)
                    .and_then(|own| self.port_envelope(player, own))
                else {
                    return false;
                };
                let gap = dock_berth_gap(own_envelope.strictest(envelope));
                corridor_sweep(station_port, bubble, clearance, &hull, gap).is_some_and(|sweep| {
                    !sweep.meets(&berth, berth_at, berth_turn)
                        && self
                            .cast(&sweep, &[player, pair.first_ship], port)
                            .is_none()
                })
            })
        })
    }

    /// The room `pair.first_ship` fills once docked on `pair`, at any roll and
    /// any capture gap, as a cylinder on the station port's axis: its swept
    /// hull, the shape its own corridor casts ([`berth_volume`]). As (shape,
    /// centre, turn); `None` when the hull has no solid collider.
    fn berth_volume(&self, pair: &DockingPair) -> Option<(Collider, Vec3, Quat)> {
        let hull = self.port_envelope(pair.first_ship, pair.first)?;
        Some(berth_volume(pair.second, &hull.extent, pair.envelope))
    }

    /// `entity`, attached to `body`, met `distance` along the corridor.
    fn blocker(&self, entity: Entity, body: Option<Entity>, distance: f32) -> DockBlocker {
        let (name, id) = self.labels.get(entity).unwrap_or((None, None));
        DockBlocker {
            collider: entity,
            name: name.map(|name| name.to_string()),
            id: id.map(|id| id.0.clone()),
            body,
            distance,
        }
    }
}
