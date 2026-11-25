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
    dock_forecast::{ForecastPath, DOCK_FORECAST_STEP},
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

/// The first body of `paths` whose solid colliders, moved along its path,
/// meet `sweep` into `station_port`: its body and how far from the entry
/// along the corridor it meets it, nearest the entry first. `shapes` gives a
/// body's colliders as (shape, position and rotation in the body's frame); a
/// body with none meets nothing, as the cast finds nothing of it.
///
/// Each step of a path is one rigid motion, the body's origin from one
/// position to the next and its spin about that origin, cast against the
/// sweep's volume ([`CorridorSweep::first_contact`]). A step whose bound,
/// the body's reach about its origin swept over the step, stays off the
/// volume's own bound is not cast; a body standing still is cast once.
pub(super) fn forecast_blocker(
    sweep: &CorridorSweep,
    station_port: PortPose,
    paths: &[ForecastPath],
    shapes: impl Fn(Entity) -> Vec<(Collider, Vec3, Quat)>,
) -> Option<(Entity, f32)> {
    let (axis_start, axis_end, keep) = sweep.bound();
    paths
        .iter()
        .filter_map(|path| {
            let shapes = shapes(path.body);
            let reach = shapes
                .iter()
                .map(|(shape, position, rotation)| {
                    let local = shape.aabb(*position, *rotation, 0.0);
                    local.min.abs().max(local.max.abs()).length()
                })
                .fold(0.0, f32::max);
            let poses: Vec<(Vec3, Quat)> = path.poses().collect();
            let still = path.spin == Vec3::ZERO;
            poses.windows(2).enumerate().find_map(|(step, pair)| {
                let [(from, turned), (to, _)] = [pair[0], pair[1]];
                if still && step > 0 && from == to {
                    return None;
                }
                let half = from.distance(to) * 0.5;
                let mid = (from + to) * 0.5;
                if segment_distance(mid, axis_start, axis_end) > reach + half + keep {
                    return None;
                }
                let velocity = (to - from) / DOCK_FORECAST_STEP;
                shapes
                    .iter()
                    .filter_map(|(shape, position, rotation)| {
                        sweep.first_contact(
                            shape,
                            (from + turned * *position, turned * *rotation),
                            (velocity, path.spin, from),
                            DOCK_FORECAST_STEP,
                        )
                    })
                    .map(|point| {
                        let along = (point - station_port.face).dot(station_port.axis);
                        (sweep.entry - along).max(0.0)
                    })
                    .min_by(f32::total_cmp)
                    .map(|distance| (path.body, distance))
            })
        })
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
}

/// The distance from `point` to the segment `start -> end`.
fn segment_distance(point: Vec3, start: Vec3, end: Vec3) -> f32 {
    let run = end - start;
    let len_sq = run.length_squared();
    let t = if len_sq > f32::EPSILON {
        ((point - start).dot(run) / len_sq).clamp(0.0, 1.0)
    } else {
        0.0
    };
    point.distance(start + run * t)
}

/// The sweep of `hull` into `station_port` to `berth_gap`, from the entry
/// `bubble` and `clearance` set ([`dock_entry`]). The approach's planner
/// ([`DockCorridors::plan`]) and the corridor an AI berth keeps clear for the
/// player ([`DockCorridors::blocks_kept_port`]) both build it. `None` when the
/// port has no axis.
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
    /// Which port a station keeps from a ship.
    admission: DockAdmission<'w, 's>,
    /// The player's ship, with the arm and the margin its own DOCK legs keep:
    /// the hull whose corridor into the kept port an AI berth leaves clear.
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

    /// `body`'s solid colliders, each as its shape and its pose in the body's
    /// frame. Empty for a body with none.
    fn solid_shapes(&self, body: Entity) -> Vec<(Collider, Vec3, Quat)> {
        self.body_colliders
            .get(body)
            .map(|colliders| {
                colliders
                    .iter()
                    .filter_map(|collider| self.colliders.get(collider).ok())
                    .map(|(collider, pose)| (collider.clone(), pose.translation, pose.rotation))
                    .collect()
            })
            .unwrap_or_default()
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
    /// station comes back through `forecast`, its path in this tick's world
    /// frame: the pair is refused where the body's own colliders, moved along
    /// that path, meet the same swept hull ([`forecast_blocker`]). A planet
    /// the station orbits closely sweeps every port near its orbit plane once
    /// per orbit. `clearance` sets only where the corridor starts
    /// ([`dock_entry`]): the corridor, cast or forecast, keeps the skin the
    /// cast keeps, never the leg's clearance. A rock's bounding sphere grown by
    /// that clearance refused every free port of a station whose corridors
    /// the cast found clear, the rock 58 u past the corridor's end
    /// (`station_ports_sandbox`, seed 13).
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
        forecast: &[ForecastPath],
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
        if let Some((body, distance)) = forecast_blocker(&sweep, pair.second, forecast, |body| {
            self.solid_shapes(body)
        }) {
            return Err(Some(self.blocker(body, Some(body), distance)));
        }
        Ok(DockPlan {
            own_port: pair.first_section,
            station_port: pair.second_section,
            entry: sweep.entry,
            lateral: sweep.lateral,
        })
    }

    /// Whether `ship` has a free pair of ports to `station` it may take
    /// ([`Self::may_take`]) whose corridor is clear now ([`Self::plan`] with
    /// `clearance`, field bodies' paths aside): a pair its DOCK approach can
    /// select. `false` with no free pair.
    pub fn has_clear_pair(&self, ship: Entity, station: Entity, clearance: f32) -> bool {
        self.ports
            .ranked_pairs(ship, station)
            .iter()
            .any(|pair| self.may_take(pair) && self.plan(ship, pair, clearance, &[]).is_ok())
    }

    /// Whether `station` keeps `ship` off every free pair of ports between
    /// them, their corridors aside: no pair passes [`Self::may_take`]. Its
    /// DOCK approach then waits, as on held ports. `false` with no free pair.
    pub fn keeps_off_every_pair(&self, ship: Entity, station: Entity) -> bool {
        let pairs = self.ports.ranked_pairs(ship, station);
        !pairs.is_empty() && pairs.iter().all(|pair| !self.may_take(pair))
    }

    /// Whether `pair.first_ship` may take `pair`: always, unless its station
    /// keeps a port from it ([`DockAdmission::kept_port`]); then only at
    /// another port, and only where its berth stays clear of the kept port's
    /// corridor ([`Self::blocks_kept_port`]).
    pub(super) fn may_take(&self, pair: &DockingPair) -> bool {
        let Some(kept) = self.admission.kept_port(pair.first_ship, pair.second_ship) else {
            return true;
        };
        kept != pair.second_section && !self.blocks_kept_port(pair, kept)
    }

    /// Whether `pair.first_ship`, docked on `pair`, stands in the DOCK
    /// corridor of the station's port `kept` for the player's hull from any
    /// of its live ports ([`Self::berth_volume`] against the sweep). The
    /// corridor is the one the player's own approach casts ([`Self::plan`]),
    /// with the player's clearance, the hull arm and the avoid margin its
    /// legs keep. Only the berth is judged: what else stands in the corridor
    /// is the station's layout ([`DesignPort::blocked_by`]) or passes.
    ///
    /// With no player ship, or one with no live docking port, it blocks
    /// nothing: there is no hull to keep a corridor for. A berth, a player
    /// hull or a station that cannot be measured blocks it, so the ship
    /// waits.
    ///
    /// # Panics
    ///
    /// On more than one player ship.
    pub(super) fn blocks_kept_port(&self, pair: &DockingPair, kept: Entity) -> bool {
        let station = pair.second_ship;
        let (player, arm, margin) = match self.players.single() {
            Ok(player) => player,
            Err(QuerySingleError::NoEntities(_)) => return false,
            Err(QuerySingleError::MultipleEntities(_)) => {
                panic!("DockCorridors::blocks_kept_port: more than one player ship")
            }
        };
        let player_ports: Vec<(Entity, DockingEnvelope)> = self.ports.live_ports(player).collect();
        if player_ports.is_empty() {
            return false;
        }
        let (Some(bubble), Some((berth, berth_at, berth_turn)), Some(kept_pose)) = (
            self.bubble(station),
            self.berth_volume(pair),
            self.ports.pose(kept, station),
        ) else {
            return true;
        };
        let Some(kept_envelope) = self
            .ports
            .live_ports(station)
            .find_map(|(port, envelope)| (port == kept).then_some(envelope))
        else {
            return true;
        };
        let clearance =
            arm.map_or(0.0, |arm| **arm) + resolved_avoid_margin(margin, &self.settings);
        player_ports.iter().any(|&(own, own_envelope)| {
            let Some(hull) = self
                .ports
                .pose(own, player)
                .and_then(|own| self.port_envelope(player, own))
            else {
                return true;
            };
            let gap = dock_berth_gap(own_envelope.strictest(kept_envelope));
            corridor_sweep(kept_pose, bubble, clearance, &hull, gap)
                .is_none_or(|sweep| sweep.meets(&berth, berth_at, berth_turn))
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
