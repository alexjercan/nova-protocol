//! The light of a [`ShipScan`]: what a ship's laser scan looks like.
//!
//! A flat fan of rays leaves the nose of the ship and sweeps across everything
//! ahead. Each ray ends on what it hits, and the line of hits glows and fades
//! after the fan has passed, so a wreck shows its shape for a moment. A ring
//! goes out from the ship at the start of each sweep.
//!
//! All of it is one mesh per scan, in world space, written again each frame.

use std::{collections::VecDeque, f32::consts::TAU};

use avian3d::{
    math::ToF32Precision,
    prelude::{ColliderOf, Position, Sensor, SpatialQuery, SpatialQueryFilter},
};
use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use nova_events::prelude::*;

use crate::prelude::*;

/// How far the light reaches.
const REACH: Meters = Meters(2_600.0);
/// How many rays the fan has.
const RAYS: u32 = 120;
/// One ray in this many is drawn as a beam of its own.
const BEAM_EVERY: u32 = 12;
/// Half the angle of a wide fan, along its blade, and how far to each side of
/// the bow it sweeps, in degrees.
const WIDE_BLADE: f32 = 32.0;
const WIDE_SWEEP: f32 = 58.0;
/// The same of a sweep over a target, by how much of the sky the target covers.
const TARGET_HALF_SIZE: Meters = Meters(85.0);
/// How many times the last sweep goes over its target.
const TARGET_PASSES: f32 = 3.0;
/// Seconds between two lines of hits that stay behind, and how long each of
/// them glows.
const TRACE_EVERY: f32 = 0.05;
const TRACE_SECONDS: f32 = 1.6;
/// Seconds the light takes to come up and to leave.
const FADE_SECONDS: f32 = 0.7;
/// Two hits next to each other belong to one surface when they are not
/// farther apart than this share of their distance.
const SAME_SURFACE: f32 = 0.06;
/// How bright each part is, as a factor on the color.
const SHEET_GAIN: f32 = 0.05;
const BEAM_GAIN: f32 = 0.55;
const LINE_GAIN: f32 = 6.0;
const TRACE_GAIN: f32 = 1.1;
const RING_GAIN: f32 = 0.5;
/// How wide a line is drawn, as a share of its distance to the camera.
const LINE_WIDTH: f32 = 0.0022;

/// Runs a [`ShipScan`], and draws it where there is a screen.
pub struct ShipScanPlugin {
    /// Whether the light is drawn.
    pub render: bool,
}

impl Plugin for ShipScanPlugin {
    fn build(&self, app: &mut App) {
        app.add_systems(Update, age_ship_scans);
        if self.render {
            app.add_observer(spawn_scan_light);
            app.add_systems(
                PostUpdate,
                draw_scan_lights.after(TransformSystems::Propagate),
            );
        }
    }
}

fn age_ship_scans(
    time: Res<Time>,
    mut commands: Commands,
    mut q_scans: Query<(Entity, &mut ShipScan)>,
) {
    for (ship, mut scan) in &mut q_scans {
        scan.age += time.delta_secs();
        if scan.age >= scan.seconds {
            commands.entity(ship).remove::<ShipScan>();
        }
    }
}

/// One line of hits, with a gap where a ray met nothing.
struct Trace {
    /// The scan's age when the fan was here.
    at: f32,
    hits: Vec<Option<Vec3>>,
}

/// The mesh that draws the scan of `ship`.
#[derive(Component)]
struct ScanLight {
    ship: Entity,
    traces: VecDeque<Trace>,
}

fn spawn_scan_light(
    add: On<Add<ShipScan>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Name::new("Ship Scan Light"),
        ScanLight {
            ship: add.entity,
            traces: VecDeque::new(),
        },
        Mesh3d(meshes.add(Strokes::default().mesh())),
        // The color of each vertex is the light it adds.
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            fog_enabled: false,
            ..default()
        })),
        NotShadowCaster,
        NoFrustumCulling,
        Transform::IDENTITY,
    ));
}

/// Where the fan is at one moment: its middle, and the axis its rays spread
/// around, both in world space.
struct Fan {
    middle: Dir3,
    spread: Dir3,
    half_angle: f32,
}

/// The fan of `scan` now, for a ship that looks along `frame` from `nose`.
/// `target` is where the found object is.
fn fan(scan: &ShipScan, frame: Quat, nose: Vec3, target: Option<Vec3>) -> Option<Fan> {
    let passed = scan.age / scan.sweep_seconds;
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "a small count over 0"
    )]
    let sweep = passed as u32;
    // Slow at both ends, so the fan does not jump.
    let across = passed.fract();
    let across = across * across * (3.0 - 2.0 * across);
    if sweep < scan.sweeps {
        // An upright blade from side to side, then a flat one from the bottom
        // to the top, and back.
        let side = if sweep % 4 < 2 { 1.0 } else { -1.0 };
        let (spread, turn, reach) = if sweep.is_multiple_of(2) {
            (Vec3::X, Vec3::NEG_Y, WIDE_SWEEP)
        } else {
            (Vec3::Y, Vec3::X, WIDE_BLADE)
        };
        let turned =
            frame * Quat::from_axis_angle(turn, (across * 2.0 - 1.0) * side * reach.to_radians());
        let half_angle = if sweep.is_multiple_of(2) {
            WIDE_BLADE
        } else {
            WIDE_SWEEP
        };
        return Some(Fan {
            middle: Dir3::new(turned * Vec3::NEG_Z).ok()?,
            spread: Dir3::new(turned * spread).ok()?,
            half_angle: half_angle.to_radians(),
        });
    }
    let way = target? - nose;
    let half_angle = (TARGET_HALF_SIZE.to_engine() / way.length().max(1.0)).atan();
    let look = Transform::default()
        .looking_to(way, frame * Vec3::Y)
        .rotation;
    let swing = (across * TARGET_PASSES * TAU / 2.0).cos() * half_angle;
    let turned = look * Quat::from_rotation_y(swing);
    Some(Fan {
        middle: Dir3::new(turned * Vec3::NEG_Z).ok()?,
        spread: Dir3::new(turned * Vec3::X).ok()?,
        half_angle,
    })
}

/// Triangles with a light on each corner.
#[derive(Default)]
struct Strokes {
    points: Vec<[f32; 3]>,
    lights: Vec<[f32; 4]>,
    corners: Vec<u32>,
    eye: Vec3,
}

impl Strokes {
    #[expect(clippy::cast_possible_truncation, reason = "a few ten thousand")]
    fn point(&mut self, at: Vec3, light: Vec3) -> u32 {
        self.points.push(at.to_array());
        self.lights.push(light.extend(1.0).to_array());
        self.points.len() as u32 - 1
    }

    fn triangle(&mut self, corners: [(Vec3, Vec3); 3]) {
        for (at, light) in corners {
            let corner = self.point(at, light);
            self.corners.push(corner);
        }
    }

    /// A line that faces the camera, bright in the middle and dark at both
    /// edges.
    fn line(&mut self, [from, to]: [Vec3; 2], [light_from, light_to]: [Vec3; 2], width: f32) {
        let mut row = |at: Vec3, light: Vec3| {
            let to_eye = self.eye - at;
            let side = (to - from).cross(to_eye).normalize_or_zero()
                * (to_eye.length() * LINE_WIDTH * width).max(0.01);
            [
                self.point(at - side, Vec3::ZERO),
                self.point(at, light),
                self.point(at + side, Vec3::ZERO),
            ]
        };
        let a = row(from, light_from);
        let b = row(to, light_to);
        for edge in 0..2 {
            self.corners.extend([
                a[edge],
                a[edge + 1],
                b[edge],
                b[edge],
                a[edge + 1],
                b[edge + 1],
            ]);
        }
    }

    /// The line over the surface that `hits` are on.
    fn contour(&mut self, nose: Vec3, hits: &[Option<Vec3>], light: Vec3, width: f32) {
        for pair in hits.windows(2) {
            let [Some(from), Some(to)] = pair else {
                continue;
            };
            if from.distance(*to) <= from.distance(nose) * SAME_SURFACE {
                self.line([*from, *to], [light; 2], width);
            }
        }
    }

    fn mesh(self) -> Mesh {
        Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        )
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.points)
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.lights)
        .with_inserted_indices(Indices::U32(self.corners))
    }
}

/// How strong the whole scan is at its age.
fn strength(scan: &ShipScan) -> f32 {
    (scan.age / FADE_SECONDS)
        .min((scan.seconds - scan.age) / FADE_SECONDS)
        .clamp(0.0, 1.0)
}

#[expect(
    clippy::too_many_arguments,
    reason = "the scan, its rays, and the mesh they become"
)]
fn draw_scan_lights(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    spatial: SpatialQuery,
    mut q_lights: Query<(Entity, &mut ScanLight, &Mesh3d)>,
    q_scans: Query<(&ShipScan, &GlobalTransform)>,
    q_places: Query<&GlobalTransform>,
    q_colliders: Query<(&ColliderOf, &Position)>,
    q_sensors: Query<(), With<Sensor>>,
    q_eye: Query<&GlobalTransform, With<ScenarioCameraMarker>>,
) {
    for (entity, mut light, mesh) in &mut q_lights {
        let Ok((scan, frame)) = q_scans.get(light.ship) else {
            commands.entity(entity).despawn();
            continue;
        };
        let (ship, rotation) = (light.ship, frame.rotation());
        // The light leaves the front of the hull.
        let to_ship = frame.affine().inverse();
        let bow = q_colliders
            .iter()
            .filter(|(of, _)| of.body == ship)
            .map(|(_, place)| to_ship.transform_point3(place.0.f32()).z)
            .fold(0.0, f32::min);
        let nose = frame.transform_point(Vec3::new(0.0, 0.0, bow - 0.6));
        let target = scan
            .target
            .and_then(|target| q_places.get(target).ok())
            .map(GlobalTransform::translation);
        let eye = q_eye
            .iter()
            .next()
            .map_or(nose, GlobalTransform::translation);

        let color = scan.color.to_linear().to_vec3() * strength(scan);
        let reach = REACH.to_engine();
        let mut strokes = Strokes { eye, ..default() };

        if let Some(fan) = fan(scan, rotation, nose, target) {
            let solid = |collider: Entity| {
                !q_sensors.contains(collider)
                    && q_colliders
                        .get(collider)
                        .is_ok_and(|(of, _)| of.body != ship)
            };
            #[expect(clippy::cast_precision_loss, reason = "a small count")]
            let rays: Vec<(Vec3, Option<Vec3>)> = (0..=RAYS)
                .filter_map(|ray| {
                    let share = ray as f32 / RAYS as f32 * 2.0 - 1.0;
                    let way = Dir3::new(
                        Quat::from_axis_angle(*fan.spread, share * fan.half_angle) * *fan.middle,
                    )
                    .ok()?;
                    let hit = spatial
                        .cast_ray_predicate(
                            nose.into(),
                            way,
                            reach,
                            true,
                            &SpatialQueryFilter::default(),
                            &solid,
                        )
                        .map(|hit| hit.distance);
                    // A hair in front of the surface, or the hull hides it.
                    let end = nose + way * hit.map_or(reach, |far| far * 0.997);
                    Some((end, hit.map(|_| end)))
                })
                .collect();
            // The sheet of light, dark at its far end when nothing stops it.
            let far = |end: Vec3| 1.0 - (end.distance(nose) / reach).min(1.0);
            for pair in rays.windows(2) {
                strokes.triangle([
                    (nose, color * SHEET_GAIN),
                    (pair[0].0, color * SHEET_GAIN * far(pair[0].0)),
                    (pair[1].0, color * SHEET_GAIN * far(pair[1].0)),
                ]);
            }
            for (end, _) in rays.iter().step_by(BEAM_EVERY as usize) {
                strokes.line(
                    [nose, *end],
                    [color * BEAM_GAIN, color * BEAM_GAIN * far(*end)],
                    0.5,
                );
            }
            let hits: Vec<Option<Vec3>> = rays.into_iter().map(|(_, hit)| hit).collect();
            strokes.contour(nose, &hits, color * LINE_GAIN, 1.0);
            if light
                .traces
                .back()
                .is_none_or(|last| scan.age - last.at >= TRACE_EVERY)
            {
                light.traces.push_back(Trace { at: scan.age, hits });
            }
        }
        light
            .traces
            .retain(|trace| scan.age - trace.at < TRACE_SECONDS);
        for trace in &light.traces {
            let left = 1.0 - (scan.age - trace.at) / TRACE_SECONDS;
            strokes.contour(nose, &trace.hits, color * TRACE_GAIN * left * left, 0.8);
        }

        // The ring of this sweep, which leaves the ship flat.
        let out = (scan.age / scan.sweep_seconds).fract();
        let radius = reach * 0.5 * out.powf(1.5);
        let ring = color * RING_GAIN * (1.0 - out).powi(2);
        let rim = |part: f32| frame.transform_point(Quat::from_rotation_y(part) * Vec3::X * radius);
        for part in 0_u8..72 {
            let [from, to] =
                [f32::from(part), f32::from(part) + 1.0].map(|at| rim(at / 72.0 * TAU));
            strokes.line([from, to], [ring; 2], 1.2);
        }

        if let Some(mut drawn) = meshes.get_mut(&mesh.0) {
            *drawn = strokes.mesh();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each wide sweep crosses the whole view, and the last one stays on the
    /// target.
    #[test]
    fn the_fan_crosses_the_view_and_ends_on_the_target() {
        let target = Vec3::new(40.0, 0.0, -120.0);
        let at = |age: f32| {
            let scan = ShipScan {
                age,
                seconds: 12.0,
                sweep_seconds: 3.0,
                sweeps: 3,
                target: Some(Entity::PLACEHOLDER),
                color: Color::WHITE,
            };
            fan(&scan, Quat::IDENTITY, Vec3::ZERO, Some(target))
                .expect("a scan that runs has a fan")
        };
        let yaw = |age: f32| at(age).middle.x;
        assert!(yaw(0.0) < -0.8, "from one side");
        assert!(yaw(1.5).abs() < 0.01, "over the bow");
        assert!(yaw(2.99) > 0.8, "to the other side");
        let pitch = |age: f32| at(age).middle.y;
        assert!(
            pitch(3.01) < -0.4 && pitch(5.99) > 0.4,
            "then bottom to top"
        );
        for age in [9.0, 10.0, 11.0, 11.9] {
            let fan = at(age);
            let off = fan.middle.angle_between(target);
            assert!(off <= fan.half_angle + 1e-3, "on the target at {age} s");
        }
    }
}
