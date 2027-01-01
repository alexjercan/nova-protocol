//! What a [`ShipScan`] looks like: a hologram in the style of the flight HUD.
//!
//! Each pulse is one thin broken ring that leaves the ship flat and grows over
//! the space around it. A ship or a station lights up as the outline of its
//! hull when the ring passes, and fades. At the end a beam stands on the target,
//! whose outline stays lit. The outlines show through the plating and through
//! rocks.
//!
//! All of it is one mesh per scan, in world space, written again each frame.

use std::{collections::HashSet, f32::consts::TAU};

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::NoFrustumCulling,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};
use nova_events::prelude::*;
use nova_gameplay::prelude::*;

use crate::prelude::*;

/// How far a pulse reaches.
const REACH: Meters = Meters(2_600.0);
/// The ring is this many dashes, and each one fills this share of its place.
const DASHES: u16 = 120;
const DASH_FILL: f32 = 0.7;
/// The ring stands out at the ship, and is gone at its full reach.
const RING_GAIN: f32 = 0.9;
/// How long an outline glows after the ring has passed it, in seconds.
const GLOW_SECONDS: f32 = 1.8;
const OUTLINE_GAIN: f32 = 1.0;
const BEAM_GAIN: f32 = 0.8;
/// How long the beam takes to reach the target, as a share of its time.
const BEAM_FLIGHT: f32 = 0.2;
/// Seconds the scan takes to come up and to leave.
const FADE_SECONDS: f32 = 0.4;
/// How wide a line is drawn, as a share of its distance to the camera.
const LINE_WIDTH: f32 = 0.0016;
/// Draws the lines over everything else that stands in the world.
const OVER_THE_WORLD: f32 = 400_000.0;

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

/// The mesh that draws the scan of `ship`.
#[derive(Component)]
struct ScanLight {
    ship: Entity,
}

fn spawn_scan_light(
    add: On<Add<ShipScan>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
) {
    commands.spawn((
        Name::new("Ship Scan Light"),
        ScanLight { ship: add.entity },
        Mesh3d(meshes.add(Strokes::default().mesh())),
        // The color of each vertex is the light it adds.
        MeshMaterial3d(materials.add(StandardMaterial {
            base_color: Color::WHITE,
            unlit: true,
            alpha_mode: AlphaMode::Add,
            cull_mode: None,
            fog_enabled: false,
            depth_bias: OVER_THE_WORLD,
            ..default()
        })),
        NotShadowCaster,
        NoFrustumCulling,
        Transform::IDENTITY,
    ));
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

/// How far the running pulse has come, from 0 to 1. `None` when all pulses are
/// out and the beam stands on the target.
fn front(scan: &ShipScan) -> Option<f32> {
    #[expect(clippy::cast_precision_loss, reason = "a small count")]
    let running = scan.age < scan.pulse_seconds * scan.pulses as f32;
    running.then(|| (scan.age / scan.pulse_seconds).fract())
}

/// How bright a place glows that is `away` from the ship, as a share of the
/// reach: full when a ring passes it, then less and less.
fn glow(scan: &ShipScan, away: f32) -> f32 {
    if away > 1.0 {
        return 0.0;
    }
    (0..scan.pulses)
        .map(|pulse| {
            #[expect(clippy::cast_precision_loss, reason = "a small count")]
            let since = scan.age - scan.pulse_seconds * (pulse as f32 + away);
            if since < 0.0 {
                0.0
            } else {
                (1.0 - since / GLOW_SECONDS).max(0.0).powi(2)
            }
        })
        .fold(0.0, f32::max)
}

/// The edges of the solid that `cells` fill, in the axes of their hull: each
/// place where its surface turns. A cell is a unit cube around its center.
fn outline(cells: &[Vec3]) -> Vec<[Vec3; 2]> {
    let Some(&first) = cells.first() else {
        return Vec::new();
    };
    let filled: HashSet<IVec3> = cells
        .iter()
        .map(|cell| (cell - first).round().as_ivec3())
        .collect();
    let mut edges = Vec::new();
    for (along, side, up) in [
        (IVec3::X, IVec3::Y, IVec3::Z),
        (IVec3::Y, IVec3::Z, IVec3::X),
        (IVec3::Z, IVec3::X, IVec3::Y),
    ] {
        // Each edge belongs to the cell on its high side.
        let places: HashSet<IVec3> = filled
            .iter()
            .flat_map(|cell| [*cell, cell + side, cell + up, cell + side + up])
            .collect();
        for cell in places {
            let around = [cell, cell - side, cell - up, cell - side - up];
            let [here, beside, below, across] = around.map(|cell| filled.contains(&cell));
            let count = [here, beside, below, across]
                .into_iter()
                .filter(|full| *full)
                .count();
            if count % 2 == 1 || (count == 2 && here == across) {
                let corner = cell.as_vec3() - (side + up).as_vec3() * 0.5 + first;
                let half = along.as_vec3() * 0.5;
                edges.push([corner - half, corner + half]);
            }
        }
    }
    edges
}

fn draw_scan_lights(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    q_lights: Query<(Entity, &ScanLight, &Mesh3d)>,
    q_scans: Query<(&ShipScan, &GlobalTransform)>,
    q_hulls: Query<(Entity, &GlobalTransform, &Children), With<SpaceshipRootMarker>>,
    q_sections: Query<&Transform, With<SectionMarker>>,
    q_eye: Query<&GlobalTransform, With<ScenarioCameraMarker>>,
) {
    for (entity, light, mesh) in &q_lights {
        let Ok((scan, frame)) = q_scans.get(light.ship) else {
            commands.entity(entity).despawn();
            continue;
        };
        let center = frame.translation();
        let reach = REACH.to_engine();
        let eye = q_eye
            .iter()
            .next()
            .map_or(center, GlobalTransform::translation);
        let color = scan.color.to_linear().to_vec3() * strength(scan);
        let mut strokes = Strokes { eye, ..default() };

        let front = front(scan);
        if let Some(out) = front {
            let rim = |part: f32| {
                frame.transform_point(
                    Quat::from_rotation_y(part / f32::from(DASHES) * TAU) * Vec3::X * (reach * out),
                )
            };
            let light = color * RING_GAIN * (1.0 - out);
            for dash in 0..DASHES {
                let from = f32::from(dash);
                strokes.line([rim(from), rim(from + DASH_FILL)], [light; 2], 1.0);
            }
        }

        let mut found = None;
        for (hull, place, children) in &q_hulls {
            let is_target = scan.target == Some(hull);
            if is_target {
                found = Some(place.translation());
            }
            let held = is_target && front.is_none();
            let away = place.translation().distance(center) / reach;
            if hull == light.ship || !(held || glow(scan, away) > 0.0) {
                continue;
            }
            let cells: Vec<Vec3> = children
                .iter()
                .filter_map(|child| q_sections.get(child).ok())
                .map(|section| section.translation)
                .collect();
            for edge in outline(&cells) {
                let [from, to] = edge.map(|end| place.transform_point(end));
                let lit = if held {
                    1.0
                } else {
                    glow(scan, from.distance(center) / reach)
                };
                strokes.line([from, to], [color * OUTLINE_GAIN * lit; 2], 1.0);
            }
        }

        if let (None, Some(target)) = (front, found) {
            #[expect(clippy::cast_precision_loss, reason = "a small count")]
            let since = scan.age / scan.pulse_seconds - scan.pulses as f32;
            let end = center.lerp(target, (since / BEAM_FLIGHT).min(1.0));
            strokes.line([center, end], [color * BEAM_GAIN; 2], 1.0);
        }

        if let Some(mut drawn) = meshes.get_mut(&mesh.0) {
            *drawn = strokes.mesh();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The ring lights each place as it passes, once per pulse, and the beam
    /// has the end of the scan to itself.
    #[test]
    fn a_place_glows_when_a_ring_passes_it() {
        let at = |age: f32| ShipScan {
            age,
            seconds: 16.0,
            pulse_seconds: 4.0,
            pulses: 3,
            target: Some(Entity::PLACEHOLDER),
            color: Color::WHITE,
        };
        assert_eq!(front(&at(2.0)), Some(0.5));
        assert_eq!(front(&at(13.0)), None, "the beam stands on the target");
        assert!(glow(&at(1.9), 0.5) < 0.01, "the ring is not here yet");
        assert!(glow(&at(2.0), 0.5) > 0.99, "the ring passes");
        assert!(glow(&at(3.9), 0.5) < 0.01, "the glow is over");
        assert!(glow(&at(6.0), 0.5) > 0.99, "the next ring passes");
        assert!(glow(&at(4.0), 1.1) < 0.01, "out of reach");
    }

    /// Cells that touch read as one solid: no line where they meet.
    #[test]
    fn the_outline_leaves_out_the_seams() {
        let bar: Vec<Vec3> = (0..3_u8)
            .map(|x| Vec3::new(f32::from(x) + 0.5, 0.0, 2.0))
            .collect();
        assert_eq!(outline(&bar[..1]).len(), 12, "a cube");
        // Four long edges of three pieces each, and the two ends.
        assert_eq!(outline(&bar).len(), 4 * 3 + 2 * 4);
    }
}
