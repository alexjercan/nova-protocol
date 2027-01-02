//! What a [`ShipScan`] looks like: a hologram in the style of the flight HUD.
//!
//! Each pulse is a short flash on top of the ship, and an echo: a ship or a
//! station that the pulse reaches lights up as the outline of its hull, and
//! corner brackets close on it. Both fade. At the end they come back on the
//! target, and stay. All of it shows through the plating and through rocks.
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
/// How long an outline glows after a pulse has reached it, in seconds.
const GLOW_SECONDS: f32 = 1.8;
/// How long the flash on the ship burns, in seconds.
const FLASH_SECONDS: f32 = 0.9;
/// The radius of the flash, and how far its streak reaches to each side, as
/// shares of its distance to the camera.
const FLASH_RADIUS: f32 = 0.055;
const FLASH_STREAK: f32 = 0.085;
/// How long brackets stand on a hull that is not the match, in seconds.
const BRACKET_SECONDS: f32 = 1.3;
/// Brackets start this many times too large, and close in this many seconds.
const BRACKET_OPEN: f32 = 2.4;
const BRACKET_CLOSE_SECONDS: f32 = 0.28;
const BRACKET_RISE_SECONDS: f32 = 0.1;
const BRACKET_FADE_SECONDS: f32 = 0.6;
/// The room between a hull and its brackets, the smallest half side, and the
/// shortest arm, as shares of the distance to the camera.
const BRACKET_ROOM: f32 = 0.005;
const BRACKET_HALF_MIN: f32 = 0.012;
const BRACKET_ARM_MIN: f32 = 0.005;
/// How far plates and greebles stand out of the cells of a hull, in cells.
const PLATE_ROOM: f32 = 0.25;
/// The length of an arm, as a share of the smaller half side.
const BRACKET_ARM: f32 = 0.4;
/// Brackets that share this much of their area with others are not drawn.
const BRACKET_CROWDED: f32 = 0.25;
/// Seconds the scan takes to leave.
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

    /// A round light that faces the camera, white in the middle, with a streak
    /// to both sides.
    fn flash(&mut self, at: Vec3, view: &View, light: Vec3, power: f32) {
        const SIDES: u8 = 24;
        let away = (at - self.eye).length();
        let middle = self.point(at, (light + Vec3::ONE) * power);
        let [inner, outer] = [(0.25, light * power * 0.7), (1.0, Vec3::ZERO)].map(|(out, lit)| {
            (0..SIDES)
                .map(|side| {
                    let turn = Vec2::from_angle(f32::from(side) / f32::from(SIDES) * TAU);
                    let spoke = view.right * turn.x + view.up * turn.y;
                    self.point(at + spoke * (away * FLASH_RADIUS * out), lit)
                })
                .collect::<Vec<u32>>()
        });
        for side in 0..usize::from(SIDES) {
            let next = (side + 1) % usize::from(SIDES);
            self.corners.extend([middle, inner[side], inner[next]]);
            self.corners.extend([inner[side], outer[side], outer[next]]);
            self.corners.extend([inner[side], outer[next], inner[next]]);
        }
        let streak = view.right * (away * FLASH_STREAK * power);
        for end in [at - streak, at + streak] {
            self.line([at, end], [light * power, Vec3::ZERO], 1.0);
        }
    }

    /// Four corners that face the camera, around `frame` and `open` times as
    /// large.
    fn brackets(&mut self, frame: &Frame, view: &View, light: Vec3, open: f32) {
        let half = frame.half * open;
        let arm = (frame.half.min_element() * BRACKET_ARM).max(BRACKET_ARM_MIN) * open;
        for corner in [
            Vec2::new(-1.0, -1.0),
            Vec2::new(1.0, -1.0),
            Vec2::new(1.0, 1.0),
            Vec2::new(-1.0, 1.0),
        ] {
            let tip = frame.middle + corner * half;
            for end in [
                tip - Vec2::X * corner.x * arm,
                tip - Vec2::Y * corner.y * arm,
            ] {
                let ends = [tip, end].map(|at| view.place(at, frame.depth));
                self.line(ends, [light; 2], 1.0);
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
    ((scan.seconds - scan.age) / FADE_SECONDS).clamp(0.0, 1.0)
}

/// Seconds since the last pulse reached a place that is `away` from the ship,
/// as a share of the reach. `None` before the first one, and out of reach.
fn since_pulse(scan: &ShipScan, away: f32) -> Option<f32> {
    if away > 1.0 {
        return None;
    }
    (0..scan.pulses)
        .rev()
        .map(|pulse| {
            #[expect(clippy::cast_precision_loss, reason = "a small count")]
            let sent = scan.pulse_seconds * pulse as f32;
            scan.age - sent - scan.pulse_seconds * away
        })
        .find(|since| *since >= 0.0)
}

/// Seconds since the scan found its target. `None` while pulses are out.
fn since_match(scan: &ShipScan) -> Option<f32> {
    #[expect(clippy::cast_precision_loss, reason = "a small count")]
    let since = scan.age - scan.pulse_seconds * scan.pulses as f32;
    (since >= 0.0).then_some(since)
}

/// What is left of a light that lasts `seconds`, `since` seconds after it came.
fn fading(since: Option<f32>, seconds: f32) -> f32 {
    since.map_or(0.0, |since| (1.0 - since / seconds).max(0.0).powi(2))
}

/// How bright brackets are, `since` seconds after they came. The match keeps
/// them.
fn bracket_light(since: f32, is_match: bool) -> f32 {
    let rise = since / BRACKET_RISE_SECONDS;
    let light = if is_match {
        rise
    } else {
        rise.min((BRACKET_SECONDS - since) / BRACKET_FADE_SECONDS)
    };
    light.clamp(0.0, 1.0)
}

/// How many times too large brackets still are.
fn bracket_open(since: f32) -> f32 {
    let left = 1.0 - (since / BRACKET_CLOSE_SECONDS).clamp(0.0, 1.0);
    1.0 + (BRACKET_OPEN - 1.0) * left.powi(3)
}

/// Where the camera stands, and its axes.
struct View {
    eye: Vec3,
    right: Vec3,
    up: Vec3,
    forward: Vec3,
}

impl View {
    /// Where `at` stands in the picture at depth 1, and its depth. `None`
    /// behind the camera.
    fn see(&self, at: Vec3) -> Option<(Vec2, f32)> {
        let to = at - self.eye;
        let depth = to.dot(self.forward);
        (depth > 0.1).then(|| {
            (
                Vec2::new(to.dot(self.right), to.dot(self.up)) / depth,
                depth,
            )
        })
    }

    fn place(&self, at: Vec2, depth: f32) -> Vec3 {
        self.eye + (self.forward + self.right * at.x + self.up * at.y) * depth
    }
}

/// The closed brackets of one hull, in the picture at depth 1.
#[derive(Debug)]
struct Frame {
    middle: Vec2,
    half: Vec2,
    depth: f32,
    /// Seconds since they came.
    since: f32,
    light: f32,
    is_match: bool,
}

impl Frame {
    /// The box around `points` and the plates on them. `None` if one of them is
    /// behind the camera.
    fn around(points: impl Iterator<Item = Vec3>, view: &View) -> Option<(Rect, f32)> {
        let mut bounds: Option<(Rect, f32)> = None;
        for point in points {
            let (at, depth) = view.see(point)?;
            let plates = Rect::from_center_half_size(at, Vec2::splat(PLATE_ROOM / depth));
            let (rect, near) = bounds.unwrap_or((plates, depth));
            bounds = Some((rect.union(plates), near.min(depth)));
        }
        bounds
    }

    fn rect(&self) -> Rect {
        Rect::from_center_half_size(self.middle, self.half)
    }
}

/// Keeps brackets from crossing each other: the match comes first, then the
/// nearest hull, and the others go dark as far as they share the same place.
fn clear_the_crowd(frames: &mut [Frame]) {
    frames.sort_by(|a, b| {
        b.is_match
            .cmp(&a.is_match)
            .then(a.depth.total_cmp(&b.depth))
    });
    let area = |rect: Rect| rect.width() * rect.height();
    for index in 1..frames.len() {
        let (before, rest) = frames.split_at_mut(index);
        let frame = &mut rest[0];
        let here = frame.rect();
        let covered = before
            .iter()
            .map(|other| {
                let there = other.rect();
                area(here.intersect(there)) / area(here).min(area(there)) * other.light
            })
            .fold(0.0, f32::max);
        frame.light *= (1.0 - covered / BRACKET_CROWDED).max(0.0);
    }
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

/// The middle of the top of a hull, in its own axes: where its antenna stands.
fn top_of(cells: &[Vec3]) -> Option<Vec3> {
    let height = |cell: &Vec3| cell.y;
    let off_center = |cell: &Vec3| cell.xz().length();
    cells
        .iter()
        .max_by(|a, b| {
            height(a)
                .total_cmp(&height(b))
                .then(off_center(b).total_cmp(&off_center(a)))
        })
        .map(|cell| cell + Vec3::Y * 0.5)
}

fn draw_scan_lights(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    q_lights: Query<(Entity, &ScanLight, &Mesh3d)>,
    q_scans: Query<(&ShipScan, &GlobalTransform)>,
    q_hulls: Query<
        (Entity, &GlobalTransform, &Children),
        (With<SpaceshipRootMarker>, Without<PropHullMarker>),
    >,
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
        let camera = q_eye.iter().next().unwrap_or(frame);
        let view = View {
            eye: camera.translation(),
            right: camera.right().into(),
            up: camera.up().into(),
            forward: camera.forward().into(),
        };
        let color = scan.color.to_linear().to_vec3() * strength(scan);
        let mut strokes = Strokes {
            eye: view.eye,
            ..default()
        };
        let cells = |children: &Children| -> Vec<Vec3> {
            children
                .iter()
                .filter_map(|child| q_sections.get(child).ok())
                .map(|section| section.translation)
                .collect()
        };

        let power = fading(since_pulse(scan, 0.0), FLASH_SECONDS);
        if power > 0.0 {
            let top = q_hulls
                .get(light.ship)
                .ok()
                .and_then(|(_, _, children)| top_of(&cells(children)))
                .map_or(center, |top| frame.transform_point(top));
            strokes.flash(top, &view, color, power);
        }

        let mut frames = Vec::new();
        for (hull, place, children) in &q_hulls {
            let found = since_match(scan).filter(|_| scan.target == Some(hull));
            let reached = since_pulse(scan, place.translation().distance(center) / reach);
            let Some(since) = found.or(reached) else {
                continue;
            };
            if hull == light.ship || (found.is_none() && since > GLOW_SECONDS.max(BRACKET_SECONDS))
            {
                continue;
            }
            let edges: Vec<[Vec3; 2]> = outline(&cells(children))
                .into_iter()
                .map(|edge| edge.map(|end| place.transform_point(end)))
                .collect();
            for edge in &edges {
                let lit = if found.is_some() {
                    1.0
                } else {
                    fading(
                        since_pulse(scan, edge[0].distance(center) / reach),
                        GLOW_SECONDS,
                    )
                };
                strokes.line(*edge, [color * lit; 2], 1.0);
            }
            let light = bracket_light(since, found.is_some());
            if light <= 0.0 {
                continue;
            }
            if let Some((rect, depth)) = Frame::around(edges.iter().flatten().copied(), &view) {
                frames.push(Frame {
                    middle: rect.center(),
                    half: (rect.half_size() + BRACKET_ROOM).max(Vec2::splat(BRACKET_HALF_MIN)),
                    depth,
                    since,
                    light,
                    is_match: found.is_some(),
                });
            }
        }
        clear_the_crowd(&mut frames);
        for frame in frames.iter().filter(|frame| frame.light > 0.0) {
            strokes.brackets(frame, &view, color * frame.light, bracket_open(frame.since));
        }

        if let Some(mut drawn) = meshes.get_mut(&mesh.0) {
            *drawn = strokes.mesh();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each pulse reaches a place once, later the farther it is, and the match
    /// has the end of the scan to itself.
    #[test]
    fn a_pulse_reaches_a_place_by_its_distance() {
        let at = |age: f32| ShipScan {
            age,
            seconds: 16.0,
            pulse_seconds: 4.0,
            pulses: 3,
            target: Some(Entity::PLACEHOLDER),
            color: Color::WHITE,
        };
        assert_eq!(since_pulse(&at(1.9), 0.5), None, "not here yet");
        assert_eq!(since_pulse(&at(3.0), 0.5), Some(1.0));
        assert_eq!(since_pulse(&at(6.5), 0.5), Some(0.5), "the next pulse");
        assert_eq!(since_pulse(&at(13.0), 0.5), Some(3.0), "no fourth pulse");
        assert_eq!(since_pulse(&at(6.5), 1.1), None, "out of reach");
        assert_eq!(since_match(&at(11.9)), None);
        assert_eq!(since_match(&at(13.0)), Some(1.0));
    }

    #[test]
    fn brackets_close_and_leave_and_the_match_keeps_them() {
        assert!(bracket_open(0.0) > 2.3);
        assert!((bracket_open(BRACKET_CLOSE_SECONDS) - 1.0).abs() < 1e-6);
        assert!(bracket_light(0.5, false) > 0.99);
        assert!(bracket_light(BRACKET_SECONDS, false) < 0.01);
        assert!(bracket_light(3.0, true) > 0.99);
    }

    /// Of brackets on the same place, only the match or the nearest stay.
    #[test]
    fn brackets_do_not_cross() {
        let frame = |x: f32, depth: f32, is_match: bool| Frame {
            middle: Vec2::new(x, 0.0),
            half: Vec2::splat(0.05),
            depth,
            since: 0.5,
            light: 1.0,
            is_match,
        };
        let mut frames = [
            frame(0.0, 50.0, false),
            frame(0.02, 90.0, true),
            frame(0.5, 70.0, false),
            frame(0.52, 60.0, false),
        ];
        clear_the_crowd(&mut frames);
        let lit: Vec<(f32, bool)> = frames
            .iter()
            .filter(|frame| frame.light > 0.0)
            .map(|frame| (frame.depth, frame.light > 0.99))
            .collect();
        assert_eq!(lit, [(90.0, true), (60.0, true)]);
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
