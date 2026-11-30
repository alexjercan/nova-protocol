//! A DOCK approach's obstacle forecast in its station's frame.
//!
//! Leg A and the corridor fly in the frame that moves with the station: the
//! command is the station's velocity plus a capped closing velocity, and a
//! detour corner moves with the station. A body the station moves past is
//! not where its snapshot says for long in that frame. A station orbiting
//! close to a planet sees the planet circle it once per orbit, at the orbit
//! speed, which is several times the approach's closing cap, so a leg planned
//! against the snapshot puts the hull in the planet's path.
//!
//! The forecast steps the station and every field body for
//! [`DOCK_FORECAST_HORIZON`] under the dominant-well pull the physics applies
//! ([`dominant_well_acceleration`]) and keeps each body's path relative to the
//! station ([`ForecastPath`]). That path does not move in the station's frame.
//! Leg A plans around its row of spheres with a corner that moves with the
//! station. The corridor is refused only where the body's own colliders,
//! moved along the path, meet the corridor's swept hull
//! (`DockCorridors::plan`): the same geometry the corridor's cast reads now.
//! A planet, which is static, comes out as the arc (or ring) of its orbit
//! about the station.
//!
//! Engine units throughout.

use bevy::{ecs::entity::EntityHashMap, prelude::*};
use nova_gameplay::prelude::*;

/// How far ahead the forecast steps the station and the field, seconds: past a
/// generated station's ~73 s orbit, so a planet that station circles closes
/// its ring, and about the time a hull at the 2 u/s closing cap takes to
/// clear a planet-sized body.
pub(super) const DOCK_FORECAST_HORIZON: f32 = 90.0;

/// The forecast's integration step, seconds. Semi-implicit Euler at 1 s turns
/// a 73 s circular orbit through 0.086 rad a step and stays on it.
pub(super) const DOCK_FORECAST_STEP: f32 = 1.0;

/// How often a DOCK approach steps its forecast again, seconds. The set is
/// held in the station's frame, so a held set lags the field by at most this
/// much and still covers every later position up to its horizon.
pub(super) const DOCK_FORECAST_REFRESH: f32 = 1.0;

/// About the most spheres one body's path keeps: a path longer than this
/// many quarter radii is kept at a wider spacing, with each sphere grown to
/// cover the gap. The last point is kept too, so a path can keep a few more.
const DOCK_FORECAST_SPHERES_MAX: usize = 64;

/// A sized field body or hull as the forecast and the leg planners read it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct FieldBody {
    /// The body entity.
    pub(super) entity: Entity,
    /// Its centre, world frame.
    pub(super) center: Vec3,
    /// Its geometric radius.
    pub(super) radius: f32,
    /// Its velocity; `None` for a body that does not move (a static planet).
    pub(super) velocity: Option<Vec3>,
    /// Whether the wells pull it.
    pub(super) feels_wells: bool,
    /// Its rotation, world frame.
    pub(super) rotation: Quat,
    /// Its angular velocity, radians per second; zero for a body that does
    /// not move.
    pub(super) spin: Vec3,
}

/// One field body's forecast path. Its origin's position at every
/// [`DOCK_FORECAST_STEP`] from when the forecast was made, relative to the
/// station's centre of mass then; held so, the path stands still in the
/// station's frame. The body keeps the spin it had and turns about its
/// origin, as the step moves its origin as a point.
///
/// `E` names the body: an `Entity` live, a saved reference in a save.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ForecastPath<E = Entity> {
    /// The body whose path this is.
    pub(super) body: E,
    /// The origin's position at each step, first when the forecast was made.
    pub(super) offsets: Vec<Vec3>,
    /// The body's rotation at the first step.
    pub(super) rotation: Quat,
    /// The body's angular velocity, radians per second.
    pub(super) spin: Vec3,
    /// The path as leg A routes round it: (centre, radius) spheres, a
    /// quarter of the body's radius apart or wider, each grown to cover the
    /// gap to its neighbours ([`station_frame_sweep`]).
    pub(super) spheres: Vec<(Vec3, f32)>,
}

impl<E> ForecastPath<E> {
    /// The same path with its body named by `name`.
    fn try_map<F, Fault>(
        self,
        name: &mut impl FnMut(E) -> Result<F, Fault>,
    ) -> Result<ForecastPath<F>, Fault> {
        Ok(ForecastPath {
            body: name(self.body)?,
            offsets: self.offsets,
            rotation: self.rotation,
            spin: self.spin,
            spheres: self.spheres,
        })
    }
}

impl ForecastPath {
    /// The same path with every position moved by `by`: the frame a caller
    /// reads it in.
    pub(super) fn moved(&self, by: Vec3) -> Self {
        Self {
            offsets: self.offsets.iter().map(|offset| *offset + by).collect(),
            spheres: self
                .spheres
                .iter()
                .map(|(centre, radius)| (*centre + by, *radius))
                .collect(),
            ..self.clone()
        }
    }

    /// The body's pose at each step, from the first: its origin's position
    /// and its rotation turned by its spin.
    pub(super) fn poses(&self) -> impl Iterator<Item = (Vec3, Quat)> + '_ {
        self.offsets.iter().enumerate().map(|(step, offset)| {
            let turn = Quat::from_scaled_axis(self.spin * (step as f32 * DOCK_FORECAST_STEP));
            (*offset, turn * self.rotation)
        })
    }
}

/// A DOCK approach's held forecast.
///
/// `E` names the station and the path bodies: an `Entity` live, a saved
/// reference in a save.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct DockForecast<E = Entity> {
    /// The station it was made for.
    pub(super) station: E,
    /// Seconds of fixed time since it was made. An age, not a time stamp,
    /// so a Load, whose fixed clock starts again, refreshes it on the tick
    /// the saved world would have.
    pub(super) age: f32,
    /// The station's rotation when it was made.
    pub(super) rotation: Quat,
    /// The station's mean angular velocity, radians per second, over the
    /// time since the forecast before it: its rotation change over that
    /// time, zero for the first forecast to a station. Avian's
    /// `AngularVelocity` on a live station changes axis and sign from one
    /// second to the next by up to about 1 deg/s; led with directly, it moves
    /// the frame 0.6 u/s at 40 u and the RCS chases that until the
    /// magazine is empty. A steady spin keeps its full lead.
    pub(super) spin: Vec3,
    /// Every body path that can reach the approach, relative to the
    /// station's centre of mass when the forecast was made.
    pub(super) paths: Vec<ForecastPath<E>>,
}

impl<E> DockForecast<E> {
    /// The same forecast with its station and every path body named by
    /// `name`: a save names them by saved reference, a Load by live entity.
    ///
    /// # Errors
    ///
    /// The first fault `name` returns.
    pub fn try_map<F, Fault>(
        self,
        mut name: impl FnMut(E) -> Result<F, Fault>,
    ) -> Result<DockForecast<F>, Fault> {
        Ok(DockForecast {
            station: name(self.station)?,
            age: self.age,
            rotation: self.rotation,
            spin: self.spin,
            paths: self
                .paths
                .into_iter()
                .map(|path| path.try_map(&mut name))
                .collect::<Result<_, _>>()?,
        })
    }
}

impl<E> DockForecast<E> {
    /// Whether every number is one a session writes: a finite, non-negative
    /// age, and finite poses, spins and paths. A save checks it.
    pub fn is_finite(&self) -> bool {
        self.age.is_finite()
            && self.age >= 0.0
            && self.rotation.is_finite()
            && self.spin.is_finite()
            && self.paths.iter().all(|path| {
                path.rotation.is_finite()
                    && path.spin.is_finite()
                    && path.offsets.iter().all(|offset| offset.is_finite())
                    && path
                        .spheres
                        .iter()
                        .all(|(centre, radius)| centre.is_finite() && radius.is_finite())
            })
    }
}

impl DockForecast {
    /// The station's mean spin from `earlier` to `rotation`, `elapsed`
    /// seconds later, radians per second, taken the short way round.
    pub(super) fn mean_spin(earlier: Quat, elapsed: f32, rotation: Quat) -> Vec3 {
        if elapsed <= 0.0 {
            return Vec3::ZERO;
        }
        let turn = rotation * earlier.inverse();
        let turn = if turn.w < 0.0 { -turn } else { turn };
        turn.to_scaled_axis() / elapsed
    }

    /// Every path's spheres in the world frame of this tick, as (body,
    /// centre, radius): each offset from the station's centre of mass
    /// `station_center` now.
    pub(super) fn world_spheres(&self, station_center: Vec3) -> Vec<(Entity, Vec3, f32)> {
        self.paths
            .iter()
            .flat_map(|path| {
                path.spheres
                    .iter()
                    .map(move |(offset, radius)| (path.body, station_center + *offset, *radius))
            })
            .collect()
    }

    /// Every path in the world frame of this tick: each offset from the
    /// station's centre of mass `station_center` now.
    pub(super) fn world_paths(&self, station_center: Vec3) -> Vec<ForecastPath> {
        self.paths
            .iter()
            .map(|path| path.moved(station_center))
            .collect()
    }
}

/// Each DOCK approach's held forecast, by ship. The autopilot steps a
/// forecast again every [`DOCK_FORECAST_REFRESH`] seconds rather than every
/// tick, and spins the next one from this one, so a world save keeps them.
#[derive(Resource, Debug, Default)]
pub struct DockForecasts(pub(super) EntityHashMap<DockForecast>);

impl DockForecasts {
    /// Every held forecast, by ship.
    pub fn iter(&self) -> impl Iterator<Item = (Entity, &DockForecast)> {
        self.0.iter().map(|(ship, forecast)| (*ship, forecast))
    }

    /// Hold `forecast` for `ship`, as a Load restores it.
    pub fn insert(&mut self, ship: Entity, forecast: DockForecast) {
        self.0.insert(ship, forecast);
    }
}

/// The [`DockForecasts`] store and the observer that keeps it to live ship
/// roots. [`NovaFlightPlugin`](super::NovaFlightPlugin) adds it; a save rig
/// without that plugin adds it on its own.
pub struct DockForecastPlugin;

impl Plugin for DockForecastPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<DockForecasts>();
        app.add_observer(forget_dock_forecast);
    }
}

/// Drop the forecast of a ship root that is despawned or loses its root
/// marker. The autopilot prunes the store only on its fixed tick, and a
/// sector that retires in `Update` freezes and despawns its ships between
/// two ticks: a save on that frame found a forecast of a ship that was gone
/// and failed.
fn forget_dock_forecast(
    remove: On<Remove<SpaceshipRootMarker>>,
    mut forecasts: ResMut<DockForecasts>,
) {
    forecasts.0.remove(&remove.entity);
}

/// One body stepped under the dominant-well pull.
struct Stepper {
    position: Vec3,
    velocity: Vec3,
    dominant: Option<Entity>,
}

impl Stepper {
    fn step(
        &mut self,
        wells: &[(Entity, Vec3, GravityWell)],
        gravity: &GravitySettings,
        scratch: &mut (Vec<(Entity, f32, Vec3)>, Vec<(Entity, f32)>),
    ) {
        let pull = dominant_well_acceleration(
            self.position,
            self.dominant,
            wells,
            gravity,
            &mut scratch.0,
            &mut scratch.1,
        );
        self.dominant = pull.map(|(well, _)| well);
        if let Some((_, acceleration)) = pull {
            self.velocity += acceleration * DOCK_FORECAST_STEP;
        }
        self.position += self.velocity * DOCK_FORECAST_STEP;
    }
}

/// Every field body's path relative to the station over
/// [`DOCK_FORECAST_HORIZON`], offset from the station's centre of mass
/// `station` now, which moves at `station_velocity` and falls in `wells`. A
/// body whose path never comes within `reach` of the station, plus its
/// sphere radius, is left out.
///
/// A path's spheres stand a quarter of the body's radius apart, or wider
/// where the path would need more than [`DOCK_FORECAST_SPHERES_MAX`]. Each
/// takes the radius `sqrt(r^2 + (gap / 2)^2)` of the widest gap, so two
/// neighbours cover the tube of the body's own radius `r` between them.
pub(super) fn station_frame_sweep(
    station: Vec3,
    station_velocity: Vec3,
    bodies: &[FieldBody],
    wells: &[(Entity, Vec3, GravityWell)],
    gravity: &GravitySettings,
    reach: f32,
) -> Vec<ForecastPath> {
    let steps = (DOCK_FORECAST_HORIZON / DOCK_FORECAST_STEP).round() as usize;
    let mut scratch = (Vec::new(), Vec::new());
    let mut hull = Stepper {
        position: station,
        velocity: station_velocity,
        dominant: None,
    };
    // How far the station has moved at each step.
    let mut moved = Vec::with_capacity(steps + 1);
    moved.push(Vec3::ZERO);
    for _ in 0..steps {
        hull.step(wells, gravity, &mut scratch);
        moved.push(hull.position - station);
    }

    let mut paths = Vec::new();
    for body in bodies {
        let mut path = Vec::with_capacity(steps + 1);
        let mut stepper = Stepper {
            position: body.center,
            velocity: body.velocity.unwrap_or(Vec3::ZERO),
            dominant: None,
        };
        let moves = body.velocity.is_some();
        for shift in &moved {
            path.push(stepper.position - station - *shift);
            if moves {
                if body.feels_wells {
                    stepper.step(wells, gravity, &mut scratch);
                } else {
                    stepper.position += stepper.velocity * DOCK_FORECAST_STEP;
                }
            }
        }
        let Some(spheres) = sample_path(body, &path, reach) else {
            continue;
        };
        paths.push(ForecastPath {
            body: body.entity,
            offsets: path,
            rotation: body.rotation,
            spin: body.spin,
            spheres,
        });
    }
    paths
}

/// `path`'s spheres for `body`, `None` when none of them comes within
/// `reach` of the station.
fn sample_path(body: &FieldBody, path: &[Vec3], reach: f32) -> Option<Vec<(Vec3, f32)>> {
    let length: f32 = path.windows(2).map(|pair| pair[0].distance(pair[1])).sum();
    let spacing = (body.radius * 0.25).max(length / DOCK_FORECAST_SPHERES_MAX as f32);
    let mut kept = Vec::new();
    let mut widest = 0.0f32;
    let mut last = path[0];
    kept.push(last);
    for (index, point) in path.iter().enumerate().skip(1) {
        let gap = point.distance(last);
        if gap >= spacing || index == path.len() - 1 {
            widest = widest.max(gap);
            kept.push(*point);
            last = *point;
        }
    }
    let radius = (body.radius * body.radius + widest * widest * 0.25).sqrt();
    if kept.iter().all(|offset| offset.length() > reach + radius) {
        return None;
    }
    Some(kept.into_iter().map(|offset| (offset, radius)).collect())
}

/// How many steps [`swept_exit`] takes at most.
const SWEPT_EXIT_STEPS: usize = 16;

/// The nearest point clear of every sphere in `spheres` by `clearance`, from
/// `from` inside their union.
///
/// A hull inside a forecast path is where that body will stand within the
/// horizon, and every leg from it is blocked. Pushing out of one sphere at a
/// time lands inside the next one along a path. A step instead follows the
/// depth-weighted sum of the pushes out of every sphere that holds the point,
/// as long as the deepest push. Along a path of overlapping spheres (a
/// planet's ring) the pushes along the path cancel, so the steps cross it.
/// Bounded: a set with no way out returns the last point.
pub(super) fn swept_exit(from: Vec3, clearance: f32, spheres: &[(Vec3, f32)]) -> Vec3 {
    let mut point = from;
    for _ in 0..SWEPT_EXIT_STEPS {
        let mut push = Vec3::ZERO;
        let mut deepest = 0.0f32;
        for &(center, radius) in spheres {
            let offset = point - center;
            let depth = radius + clearance - offset.length();
            if depth > 0.0 {
                push += offset.normalize_or(Vec3::Y) * depth;
                deepest = deepest.max(depth);
            }
        }
        if deepest <= 0.0 {
            return point;
        }
        point += push.normalize_or(Vec3::Y) * (deepest + 1.0);
    }
    point
}
