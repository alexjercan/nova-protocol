//! Chase-camera obstruction avoidance for stations, planets, and bodies
//! larger than the player's hull.
//!
//! Runs in `PostUpdate` inside [`CameraAuthoritySystems::Solve`], strictly
//! after [`ChaseCameraSystems::Sync`] (and after `TransformEasingSystems::Ease`
//! in `RunFixedMainLoop`), and strictly before `CameraAuthoritySystems::Additive`
//! (shake), `CameraAuthoritySystems::Override` (scripted/cinematic cameras),
//! and `TransformSystems::Propagate`.
//!
//! Because this adjusts only the rendered camera `Transform` through its own
//! smoothed `pull_fraction` without mutating [`ChaseCameraState::anchor_pos`],
//! normal chase smoothing, wheel zoom, mode switches, and saved-world
//! [`CameraView`](super::resume::CameraView) captures stay untouched.

use avian3d::prelude::*;
use bevy::{ecs::system::SystemParam, prelude::*};
use nova_gameplay::prelude::*;

use super::{
    chase::{ChaseCamera, ChaseCameraCut, ChaseCameraInput},
    rig::SpaceshipCameraController,
    wasd::WASDCamera,
};
use crate::{
    prelude::{BodyRadius, HullEnvelopeRadius},
    sections::docking_section::{DockedShip, DockingConnection},
};

/// Radius of the spherecast probe (engine units = 2.5 m). Keeps the camera
/// frustum corners clear of faceted asteroid geometry instead of grazing the
/// surface like an infinitely thin ray.
const CAMERA_PROBE_RADIUS: f32 = 0.25;

/// Extra clearance pulled in front of the sphere contact (engine units = 1.5 m),
/// giving 4.0 m total margin beyond the near-clip plane.
const OBSTRUCTION_SURFACE_PADDING: f32 = 0.15;

/// Minimum standoff kept outside the player's [`HullEnvelopeRadius`]
/// (engine units = 3.5 m) so a tight squeeze never clips the camera into the
/// ship's own skin or greebles.
pub(super) const OBSTRUCTION_HULL_MARGIN: f32 = 0.35;

/// Exponential pull-in rate (1/s) when an obstacle enters the sightline.
const PULL_IN_SPEED: f32 = 28.0;

/// Exponential ease-out rate (1/s) when the sightline clears again.
const EASE_OUT_SPEED: f32 = 4.5;

/// Threshold below which `pull_fraction` snaps cleanly to `1.0` so steady
/// unobstructed flight is bit-for-bit identical to the base chase pose.
const UNOBSTRUCTED_SNAP_EPS: f32 = 1e-4;

/// Per-camera obstruction smoothing state.
///
/// Tracks the smoothed share (`(0.0, 1.0]`) of the unobstructed chase distance
/// from the ship's live anchor to the solved chase pose. `1.0` means completely
/// unobstructed.
#[derive(Component, Debug, Clone, Copy, Reflect)]
pub struct ChaseCameraObstructionState {
    /// Current smoothed share of the unobstructed chase distance (`<= 1.0`).
    pub pull_fraction: f32,
}

impl Default for ChaseCameraObstructionState {
    fn default() -> Self {
        Self { pull_fraction: 1.0 }
    }
}

/// Advance the smoothed `pull_fraction` for one frame.
///
/// - On `cut`, snaps straight to `target_fraction`.
/// - When pulling in (`target_fraction < current`), moves rapidly at
///   `PULL_IN_SPEED` and hard-clamps to `max_clear_fraction` so the camera
///   never spends a frame inside solid geometry even at high flyby speeds.
/// - When easing back out (`target_fraction > current`), eases smoothly at
///   `EASE_OUT_SPEED` and snaps to `1.0` within [`UNOBSTRUCTED_SNAP_EPS`].
/// - When `dt <= 0.0` (paused), holds `current` steady (still clamped to
///   `max_clear_fraction` on a fresh cut).
pub(super) fn step_obstruction_pull(
    current: f32,
    target_fraction: f32,
    max_clear_fraction: f32,
    dt: f32,
    cut: bool,
) -> f32 {
    let target = target_fraction.clamp(0.0, 1.0);
    let cap = max_clear_fraction.clamp(target, 1.0);
    if cut {
        return target;
    }
    if dt <= 0.0 {
        return current.clamp(0.0, cap);
    }
    let next = if target < current {
        let alpha = 1.0 - (-dt * PULL_IN_SPEED).exp();
        (current + (target - current) * alpha).min(cap)
    } else if target > current {
        let alpha = 1.0 - (-dt * EASE_OUT_SPEED).exp();
        current + (target - current) * alpha
    } else {
        current
    };
    if (1.0 - next).abs() <= UNOBSTRUCTED_SNAP_EPS && (1.0 - target).abs() <= UNOBSTRUCTED_SNAP_EPS
    {
        1.0
    } else {
        next.clamp(0.0, 1.0)
    }
}

/// Resolve the non-station partner ship if the player is docked ship-to-ship,
/// so flying a docked pair does not snag the camera on the attached partner.
/// Docked stations are NOT excluded: pulling clear of a station's massive walls
/// keeps the docked player ship visible.
fn docked_ship_partner(
    player_entity: Entity,
    docked: Option<&DockedShip>,
    q_connections: &Query<&DockingConnection>,
    q_stations: &Query<(), With<StationMarker>>,
) -> Option<Entity> {
    let connection = q_connections.get(docked?.connection).ok()?;
    let partner = if connection.first_ship == player_entity {
        connection.second_ship
    } else if connection.second_ship == player_entity {
        connection.first_ship
    } else {
        return None;
    };
    (!q_stations.contains(partner)).then_some(partner)
}

/// Collider ownership and live body sizes for the camera sweep.
#[derive(SystemParam)]
pub(super) struct CameraOccluders<'w, 's> {
    sensors: Query<'w, 's, (), With<Sensor>>,
    collider_of: Query<'w, 's, &'static ColliderOf>,
    child_of: Query<'w, 's, &'static ChildOf>,
    bodies: Query<
        'w,
        's,
        (
            Has<StationMarker>,
            Has<GravityWell>,
            Option<&'static BodyRadius>,
            Option<&'static HullEnvelopeRadius>,
        ),
        With<RigidBody>,
    >,
    ignored_bodies: Query<
        'w,
        's,
        (),
        Or<(
            With<DerelictShipMarker>,
            With<NeutralizedMarker>,
            With<GunRoundMarker>,
            With<TorpedoProjectileMarker>,
            With<CargoCanisterRuntimeId>,
            With<CarvedChunkMarker>,
            With<DetachedPieceMarker>,
        )>,
    >,
    colliders: Query<'w, 's, &'static Collider>,
}

impl CameraOccluders<'_, '_> {
    fn blocks(
        &self,
        collider: Entity,
        player: Entity,
        docked_partner: Option<Entity>,
        player_radius: Option<f32>,
    ) -> bool {
        if self.sensors.contains(collider) {
            return false;
        }
        let body = self.body_of(collider);
        if body == player || Some(body) == docked_partner {
            return false;
        }
        let measured = self.bodies.get(body).ok();
        // A station remains a solid wall even if derelict. A planet is a
        // physical gravity well with a BodyRadius. Invisible wells have no
        // solid collider and no BodyRadius.
        if measured.is_some_and(|(station, well, radius, _)| station || (well && radius.is_some()))
        {
            return true;
        }
        if self.ignored_bodies.contains(body) {
            return false;
        }
        let Some(player_radius) = player_radius else {
            return false;
        };
        let radius = measured
            .and_then(|(_, _, radius, hull)| {
                hull.map(|hull| **hull).or(radius.map(|radius| **radius))
            })
            .or_else(|| {
                // For an unsized obstacle use its collider's longest local
                // half-extent. The broad-phase AABB includes motion margins.
                self.colliders.get(collider).ok().map(|shape| {
                    shape
                        .aabb(Vec3::ZERO, Quat::IDENTITY, 0.0)
                        .half_size()
                        .max_element()
                })
            });
        radius.is_some_and(|radius| radius > player_radius)
    }

    fn body_of(&self, collider: Entity) -> Entity {
        if let Ok(of) = self.collider_of.get(collider) {
            return of.body;
        }
        // A freshly spawned section can reach the sweep before Avian publishes
        // its ColliderOf. Walk to its root so it cannot pull on its own camera.
        let mut current = collider;
        loop {
            if self.bodies.contains(current) || self.ignored_bodies.contains(current) {
                return current;
            }
            let Ok(parent) = self.child_of.get(current) else {
                return current;
            };
            current = parent.parent();
        }
    }
}

/// Pull the active player chase camera forward along the anchor-to-camera line
/// whenever a solid obstacle stands between the player's eased ship anchor and
/// the desired chase pose.
///
/// Zero per-frame heap allocations: caches the spherecast probe in a `Local`
/// and filters colliders with stack-only ECS query lookups.
#[expect(
    clippy::too_many_arguments,
    clippy::type_complexity,
    reason = "single spatial-query camera pass reading player pose, docking partner, and collider filters"
)]
pub(super) fn avoid_chase_camera_obstruction(
    time: Res<Time>,
    spatial: SpatialQuery,
    mut probe_shape: Local<Option<Collider>>,
    q_player: Query<
        (
            Entity,
            &Transform,
            Option<&ComputedCenterOfMass>,
            Option<&HullEnvelopeRadius>,
            Option<&DockedShip>,
        ),
        (
            With<SpaceshipRootMarker>,
            With<PlayerSpaceshipMarker>,
            Without<SpaceshipCameraController>,
        ),
    >,
    q_connections: Query<&DockingConnection>,
    q_stations: Query<(), With<StationMarker>>,
    occluders: CameraOccluders,
    mut q_camera: Query<
        (
            &ChaseCamera,
            &ChaseCameraInput,
            &mut ChaseCameraObstructionState,
            &mut Transform,
            Has<ChaseCameraCut>,
        ),
        (With<SpaceshipCameraController>, Without<WASDCamera>),
    >,
) {
    let Ok((player_entity, player_transform, center_of_mass, hull_envelope, docked)) =
        q_player.single()
    else {
        return;
    };
    let Ok((chase, input, mut obstruction, mut camera_transform, cut)) = q_camera.single_mut()
    else {
        return;
    };

    // Read the current eased root Transform of the player ship (after
    // TransformEasingSystems::Ease in RunFixedMainLoop), lifted to live COM.
    let anchor = crate::sections::live_structure_anchor(player_transform, center_of_mass);
    let desired_pos = camera_transform.translation;
    let to_camera = desired_pos - anchor;
    let desired_dist = to_camera.length();
    let Ok(direction) = Dir3::new(to_camera) else {
        obstruction.pull_fraction = 1.0;
        return;
    };

    let envelope = hull_envelope.map(|radius| **radius);
    let min_dist = (envelope.unwrap_or(0.0) + OBSTRUCTION_HULL_MARGIN).min(desired_dist);
    let docked_partner = docked_ship_partner(player_entity, docked, &q_connections, &q_stations);

    let probe = probe_shape.get_or_insert_with(|| Collider::sphere(CAMERA_PROBE_RADIUS));
    let config = ShapeCastConfig {
        max_distance: desired_dist,
        target_distance: 0.0,
        compute_contact_on_penetration: false,
        ignore_origin_penetration: false,
    };

    let hit = spatial.cast_shape_predicate(
        probe,
        anchor,
        Quat::IDENTITY,
        direction,
        &config,
        &SpatialQueryFilter::default(),
        &|collider| occluders.blocks(collider, player_entity, docked_partner, envelope),
    );

    let (target_fraction, max_clear_fraction) = match hit {
        Some(hit) if desired_dist > f32::EPSILON => {
            let safe_dist =
                (hit.distance - OBSTRUCTION_SURFACE_PADDING).clamp(min_dist, desired_dist);
            let clear_dist = hit.distance.clamp(min_dist, desired_dist);
            (safe_dist / desired_dist, clear_dist / desired_dist)
        }
        _ => (1.0, 1.0),
    };

    let prev_pull = obstruction.pull_fraction;
    obstruction.pull_fraction = step_obstruction_pull(
        prev_pull,
        target_fraction,
        max_clear_fraction,
        time.delta_secs(),
        cut,
    );
    if prev_pull >= 1.0 - UNOBSTRUCTED_SNAP_EPS
        && obstruction.pull_fraction < 1.0 - UNOBSTRUCTED_SNAP_EPS
    {
        if let Some(hit) = hit {
            debug!(
                "chase camera obstruction pull: collider={} dist={:.2}u desired={:.2}u pull={:.3}",
                hit.entity, hit.distance, desired_dist, obstruction.pull_fraction
            );
        }
    }

    if obstruction.pull_fraction < 1.0 {
        let pulled_pos = anchor + *direction * (desired_dist * obstruction.pull_fraction);
        camera_transform.translation = pulled_pos;

        let focus = input.anchor_pos
            + input.anchor_rot * Vec3::NEG_Z * chase.focus_offset.z
            + input.anchor_rot * Vec3::Y * chase.focus_offset.y
            + input.anchor_rot * Vec3::X * chase.focus_offset.x;
        if pulled_pos.distance_squared(focus) > 1e-6 {
            camera_transform.look_at(focus, input.anchor_rot * Vec3::Y);
        }
    }
}

#[cfg(test)]
mod tests {
    use nova_gameplay::test_support::{settle, unfinished_integrity_physics_app};

    use super::*;
    use crate::camera::{
        authority::{CameraAuthorityPlugin, CameraAuthoritySystems},
        chase::{ChaseCameraPlugin, ChaseCameraState, ChaseCameraSystems},
    };

    #[test]
    fn step_obstruction_pull_pulls_in_fast_and_eases_out_smoothly() {
        let dt = 1.0 / 60.0;
        // Obstacle appears at 40% distance (surface clear at 42%): never sits behind surface.
        let pulled = step_obstruction_pull(1.0, 0.40, 0.42, dt, false);
        assert!(
            pulled <= 0.42 + 1e-6,
            "pull-in must immediately clear the obstacle surface: got {pulled}"
        );
        assert!(pulled >= 0.40 - 1e-6);

        // Once clear, camera eases smoothly back out rather than snapping in 1 frame.
        let eased = step_obstruction_pull(0.40, 1.0, 1.0, dt, false);
        assert!(
            eased > 0.40 && eased < 0.50,
            "ease-out should be smooth on the first frame: got {eased}"
        );

        // Repeated ease-out converges and snaps cleanly to 1.0.
        let mut frac = eased;
        for _ in 0..300 {
            frac = step_obstruction_pull(frac, 1.0, 1.0, dt, false);
        }
        assert_eq!(frac, 1.0, "ease-out must settle to exact 1.0");

        // Camera cut snaps immediately regardless of dt.
        assert_eq!(step_obstruction_pull(1.0, 0.35, 0.38, 0.0, true), 0.35);
    }

    fn camera_obstruction_test_app() -> (App, Entity, Entity) {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins((ChaseCameraPlugin, CameraAuthorityPlugin));
        app.add_systems(
            PostUpdate,
            avoid_chase_camera_obstruction
                .in_set(CameraAuthoritySystems::Solve)
                .after(ChaseCameraSystems::Sync),
        );

        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                HullEnvelopeRadius(2.0),
                RigidBody::Static,
                Transform::default(),
                Position::default(),
                Rotation::default(),
            ))
            .id();
        // Give the player ship its own solid collider (must be ignored by the sweep).
        app.world_mut()
            .spawn((ChildOf(ship), Transform::default(), Collider::sphere(2.0)));

        let camera = app
            .world_mut()
            .spawn((
                SpaceshipCameraController,
                ChaseCamera {
                    offset: Vec3::new(0.0, 0.0, -20.0),
                    focus_offset: Vec3::new(0.0, 0.0, 20.0),
                    smoothing: 0.0,
                    ..default()
                },
                ChaseCameraInput {
                    anchor_pos: Vec3::ZERO,
                    anchor_rot: Quat::IDENTITY,
                },
                ChaseCameraCut,
            ))
            .id();

        app.finish();
        settle(&mut app);
        (app, ship, camera)
    }

    fn tick(app: &mut App) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs_f32(1.0 / 60.0));
        app.update();
    }

    #[test]
    fn asteroid_between_ship_and_camera_pulls_camera_in_front_of_rock_and_eases_back() {
        let (mut app, _ship, camera) = camera_obstruction_test_app();

        // Unobstructed: camera stands at full +20 Z behind ship.
        tick(&mut app);
        let clear_z = app.world().get::<Transform>(camera).unwrap().translation.z;
        assert!(
            (clear_z - 20.0).abs() < 1e-3,
            "unobstructed camera should sit at z=20, got {clear_z}"
        );

        // Spawn an asteroid of radius 3.0 centered at z=12 (near face at z=9.0).
        let rock = app
            .world_mut()
            .spawn((
                RigidBody::Static,
                Transform::from_xyz(0.0, 0.0, 12.0),
                Position(Vec3::new(0.0, 0.0, 12.0)),
                BodyRadius(3.0),
                Collider::sphere(3.0),
            ))
            .id();
        settle(&mut app);
        tick(&mut app);

        let pulled_z = app.world().get::<Transform>(camera).unwrap().translation.z;
        let min_z = 2.0 + OBSTRUCTION_HULL_MARGIN;
        assert!(
            pulled_z < 9.0 - CAMERA_PROBE_RADIUS + 0.05,
            "camera must pull in front of rock near face (z=9.0): got z={pulled_z}"
        );
        assert!(
            pulled_z >= min_z - 1e-3,
            "camera must stay outside ship hull clearance ({min_z}): got z={pulled_z}"
        );
        // Base ChaseCameraState anchor stays untouched for save/load & zoom stability.
        let state_z = app
            .world()
            .get::<ChaseCameraState>(camera)
            .unwrap()
            .anchor_pos
            .z;
        assert!(
            (state_z - 20.0).abs() < 1e-3,
            "base chase anchor_pos must remain unobstructed at z=20, got {state_z}"
        );

        // Despawn the rock: camera eases smoothly back out toward z=20.
        app.world_mut().entity_mut(rock).despawn();
        settle(&mut app);
        tick(&mut app);
        let easing_z = app.world().get::<Transform>(camera).unwrap().translation.z;
        assert!(
            easing_z > pulled_z && easing_z < 20.0,
            "camera should ease back smoothly after rock clears: pulled={pulled_z}, easing={easing_z}"
        );

        for _ in 0..240 {
            tick(&mut app);
        }
        let recovered_z = app.world().get::<Transform>(camera).unwrap().translation.z;
        assert!(
            (recovered_z - 20.0).abs() < 1e-3,
            "camera should recover to z=20 once clear, got {recovered_z}"
        );
    }

    #[test]
    fn asteroid_no_larger_than_the_player_hull_does_not_obstruct_camera() {
        for radius in [1.0, 2.0] {
            let (mut app, _ship, camera) = camera_obstruction_test_app();
            app.world_mut().spawn((
                RigidBody::Static,
                Transform::from_xyz(0.0, 0.0, 12.0),
                Position(Vec3::new(0.0, 0.0, 12.0)),
                BodyRadius(radius),
                Collider::sphere(radius),
            ));
            settle(&mut app);
            tick(&mut app);

            let obstruction = app
                .world()
                .get::<ChaseCameraObstructionState>(camera)
                .unwrap();
            assert_eq!(obstruction.pull_fraction, 1.0, "asteroid radius={radius}");
        }
    }

    #[test]
    fn oversized_derelict_and_neutralized_wrecks_do_not_obstruct_camera() {
        for derelict in [true, false] {
            let (mut app, _ship, camera) = camera_obstruction_test_app();
            let mut wreck = app.world_mut().spawn((
                SpaceshipRootMarker,
                RigidBody::Static,
                Transform::from_xyz(0.0, 0.0, 12.0),
                Position(Vec3::new(0.0, 0.0, 12.0)),
                HullEnvelopeRadius(4.0),
            ));
            if derelict {
                wreck.insert(DerelictShipMarker);
            } else {
                wreck.insert(NeutralizedMarker);
            }
            let wreck = wreck.id();
            app.world_mut().spawn((
                ChildOf(wreck),
                Transform::default(),
                Collider::cuboid(6.0, 3.0, 3.0),
            ));
            settle(&mut app);
            tick(&mut app);

            let obstruction = app
                .world()
                .get::<ChaseCameraObstructionState>(camera)
                .unwrap();
            assert_eq!(obstruction.pull_fraction, 1.0, "derelict={derelict}");
        }
    }

    #[test]
    fn station_and_planet_obstruct_camera_even_below_player_size() {
        for station in [true, false] {
            let (mut app, _ship, camera) = camera_obstruction_test_app();
            let mut body = app.world_mut().spawn((
                RigidBody::Static,
                Transform::from_xyz(0.0, 0.0, 12.0),
                Position(Vec3::new(0.0, 0.0, 12.0)),
                Collider::sphere(1.0),
            ));
            if station {
                body.insert((
                    StationMarker,
                    DerelictShipMarker,
                    NeutralizedMarker,
                    HullEnvelopeRadius(1.0),
                ));
            } else {
                body.insert((
                    BodyRadius(1.0),
                    GravityWell::from_mass(1.0, 1.0, &GravitySettings::default()),
                ));
            }
            settle(&mut app);
            tick(&mut app);

            let z = app.world().get::<Transform>(camera).unwrap().translation.z;
            assert!(z < 11.0, "station={station}, camera z={z}");
        }
    }

    #[test]
    fn sensor_canister_and_projectile_do_not_obstruct_camera() {
        let (mut app, _ship, camera) = camera_obstruction_test_app();

        // Trigger sensor sphere directly on the sightline.
        app.world_mut().spawn((
            RigidBody::Static,
            Transform::from_xyz(0.0, 0.0, 10.0),
            Position(Vec3::new(0.0, 0.0, 10.0)),
            Collider::sphere(4.0),
            Sensor,
        ));
        // Loose cargo canister on the sightline.
        app.world_mut().spawn((
            CargoCanisterRuntimeId(1),
            RigidBody::Static,
            Transform::from_xyz(0.0, 0.0, 12.0),
            Position(Vec3::new(0.0, 0.0, 12.0)),
            Collider::sphere(1.0),
        ));
        // Live gun round on the sightline.
        app.world_mut().spawn((
            GunRoundMarker,
            RigidBody::Static,
            Transform::from_xyz(0.0, 0.0, 14.0),
            Position(Vec3::new(0.0, 0.0, 14.0)),
            Collider::sphere(0.5),
        ));
        // Loose carved rock/ice chunk and detached small hull piece on the sightline.
        app.world_mut().spawn((
            CarvedChunkMarker,
            RigidBody::Static,
            Transform::from_xyz(0.0, 0.0, 11.0),
            Position(Vec3::new(0.0, 0.0, 11.0)),
            Collider::sphere(1.0),
        ));
        app.world_mut().spawn((
            DetachedPieceMarker(Entity::PLACEHOLDER),
            RigidBody::Static,
            Transform::from_xyz(0.0, 0.0, 13.0),
            Position(Vec3::new(0.0, 0.0, 13.0)),
            Collider::sphere(1.0),
        ));
        settle(&mut app);
        tick(&mut app);

        let z = app.world().get::<Transform>(camera).unwrap().translation.z;
        assert!(
            (z - 20.0).abs() < 1e-3,
            "sensors, canisters, rounds, and loose debris pieces must never pull the chase camera: got z={z}"
        );
    }

    #[test]
    fn obstacle_grazing_hull_never_clips_camera_inside_ship() {
        let (mut app, _ship, camera) = camera_obstruction_test_app();

        // Huge rock whose surface grazes z=2.1 right behind the ship's 2.0 envelope.
        app.world_mut().spawn((
            RigidBody::Static,
            Transform::from_xyz(0.0, 0.0, 6.1),
            Position(Vec3::new(0.0, 0.0, 6.1)),
            Collider::sphere(4.0),
        ));
        settle(&mut app);
        tick(&mut app);

        let pulled_z = app.world().get::<Transform>(camera).unwrap().translation.z;
        let min_z = 2.0 + OBSTRUCTION_HULL_MARGIN;
        assert!(
            pulled_z >= min_z - 1e-3,
            "camera must respect minimum hull clearance {min_z}, got {pulled_z}"
        );
    }

    #[test]
    fn override_camera_still_wins_over_obstruction_avoidance() {
        let (mut app, _ship, camera) = camera_obstruction_test_app();
        let scripted = Vec3::new(99.0, 42.0, -77.0);
        app.add_systems(
            PostUpdate,
            (move |mut q: Query<&mut Transform, With<SpaceshipCameraController>>| {
                for mut t in &mut q {
                    t.translation = scripted;
                }
            })
            .in_set(CameraAuthoritySystems::Override),
        );
        app.world_mut().spawn((
            RigidBody::Static,
            Transform::from_xyz(0.0, 0.0, 10.0),
            Position(Vec3::new(0.0, 0.0, 10.0)),
            Collider::sphere(4.0),
        ));
        settle(&mut app);
        tick(&mut app);

        let actual = app.world().get::<Transform>(camera).unwrap().translation;
        assert_eq!(
            actual, scripted,
            "CameraAuthoritySystems::Override must win over chase obstruction avoidance"
        );
    }

    #[test]
    fn docked_ship_partner_is_ignored_while_docked_station_still_obstructs() {
        use crate::sections::docking_section::DockedHelmType;

        let (mut app, ship, camera) = camera_obstruction_test_app();
        let partner = app
            .world_mut()
            .spawn((
                RigidBody::Static,
                Transform::from_xyz(0.0, 0.0, 12.0),
                Position(Vec3::new(0.0, 0.0, 12.0)),
                Collider::sphere(3.0),
            ))
            .id();
        let conn = app
            .world_mut()
            .spawn(DockingConnection {
                first_ship: ship,
                first_section: Entity::PLACEHOLDER,
                second_ship: partner,
                second_section: Entity::PLACEHOLDER,
                helm: DockedHelmType::Held(ship),
                measurement_fault: false,
            })
            .id();
        app.world_mut().entity_mut(ship).insert(DockedShip {
            connection: conn,
            helm: Quat::IDENTITY,
            drives: true,
        });
        settle(&mut app);
        tick(&mut app);

        let docked_ship_z = app.world().get::<Transform>(camera).unwrap().translation.z;
        assert!(
            (docked_ship_z - 20.0).abs() < 1e-3,
            "docked non-station ship partner should be ignored, got z={docked_ship_z}"
        );

        // Marking the partner as a station makes its wall obstruct the camera cleanly.
        app.world_mut().entity_mut(partner).insert(StationMarker);
        tick(&mut app);
        let docked_station_z = app.world().get::<Transform>(camera).unwrap().translation.z;
        assert!(
            docked_station_z < 9.0,
            "docked station wall must still pull camera clear, got z={docked_station_z}"
        );
    }

    #[test]
    fn unattributed_grandchild_collider_of_player_never_obstructs_camera() {
        let (mut app, ship, camera) = camera_obstruction_test_app();
        // Reproduce spawn-frame hierarchy: a skin/greeble collider nested under
        // a section child of the player ship before Avian attaches `ColliderOf`.
        let section = app
            .world_mut()
            .spawn((ChildOf(ship), Transform::default()))
            .id();
        let plate = app
            .world_mut()
            .spawn((
                ChildOf(section),
                Transform::from_xyz(0.0, 0.0, 5.0),
                Position(Vec3::new(0.0, 0.0, 5.0)),
                Collider::sphere(3.0),
            ))
            .id();
        settle(&mut app);
        // Explicitly strip ColliderOf to mirror a collider queried before
        // Avian's hierarchy pass attributes it to the ship root.
        app.world_mut().entity_mut(plate).remove::<ColliderOf>();
        tick(&mut app);

        let pull = app
            .world()
            .get::<ChaseCameraObstructionState>(camera)
            .unwrap()
            .pull_fraction;
        assert!(
            (pull - 1.0).abs() < 1e-4,
            "player grandchild collider without ColliderOf must not pull camera in, got pull={pull}"
        );
    }
}
