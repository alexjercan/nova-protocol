//! A static cloud-top envelope. No terrain, texture, shell physics, or simulation.

use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    prelude::*,
};

use crate::terrain::{icosphere, Built, Digest, Recipe, Stats};

const SEGMENTS: u32 = 72;
// Deliberately subtle flattening: the whole cloud deck fits inside the
// Greenhouse flight proxy's relief band. This is not a physical giant radius.
const EQUATOR: f32 = 1.016;
const POLE: f32 = 0.982;

struct Clouds {
    tilt: Quat,
    shift: f32,
    storms: [Storm; 3],
    belt_colors: [Vec3; 7],
    storm_colors: [Vec3; 3],
}

struct Storm {
    longitude: f32,
    latitude: f32,
    width: f32,
    height: f32,
    spin: f32,
}

impl Clouds {
    fn new(seed: u32) -> Self {
        let bits = seed.wrapping_mul(0x9e37_79b9);
        let shift = ((bits >> 16) as f32 / 65535.0 - 0.5) * 1.2;
        Self {
            tilt: Quat::from_rotation_z(-0.19) * Quat::from_rotation_x(0.13),
            shift,
            storms: [
                Storm {
                    longitude: 1.78 + shift * 0.55,
                    latitude: 0.12 + shift * 0.18,
                    width: 0.50,
                    height: 0.23,
                    spin: 1.0,
                },
                Storm {
                    longitude: 2.85 - shift,
                    latitude: -0.37,
                    width: 0.30,
                    height: 0.135,
                    spin: -1.0,
                },
                Storm {
                    longitude: -1.43 + shift,
                    latitude: 0.39,
                    width: 0.41,
                    height: 0.18,
                    spin: -1.0,
                },
            ],
            belt_colors: [
                0xa39ba9, 0x726782, 0xcbb5b4, 0xe9d5bf, 0xa28aac, 0xc1acb9, 0x8c839b,
            ]
            .map(color),
            storm_colors: [0x815b70, 0xce9b99, 0xf0d4bf].map(color),
        }
    }

    fn paint(&self, at: Vec3) -> Vec3 {
        let longitude = at.z.atan2(at.x);
        let latitude = at.y.clamp(-1.0, 1.0).asin();
        let jet = latitude + at.y.abs().powi(2) * 0.04;
        let shear = longitude * 3.0 + jet * 9.0 + self.shift * 4.0;
        let mut lane = jet + at.x.hypot(at.z) * (shear.sin() * 0.034 + (2.0 * shear).sin() * 0.012);
        let mut eddy = None;
        for storm in &self.storms {
            let dx = longitude - storm.longitude;
            let x = dx.sin().atan2(dx.cos()) * storm.latitude.cos() / storm.width;
            let y = (latitude - storm.latitude) / storm.height;
            let radius = x.hypot(y);
            let wake = 1.0 - smooth(0.68, 1.65, radius);
            lane += x.clamp(-1.0, 1.0) * wake * 0.15 * storm.spin;
            if radius < 1.0 {
                let a = y.atan2(x) * storm.spin;
                eddy = Some((a, radius));
                break;
            }
        }

        let mut tint = self.belt_colors[0];
        for (i, edge) in [-0.82, -0.51, -0.29, -0.075, 0.28, 0.67]
            .into_iter()
            .enumerate()
        {
            tint = tint.lerp(
                self.belt_colors[i + 1],
                smooth(edge - 0.03, edge + 0.03, lane),
            );
        }
        // Fine structure runs along the flow. Fade it at the poles where
        // longitude is undefined rather than adding angular speckles.
        let streak = (lane * 118.0 + (shear + lane * 12.0).sin() * 1.25).sin();
        tint *= 1.0 + 0.085 * streak * at.x.hypot(at.z);
        if let Some((angle, radius)) = eddy {
            let spiral = (angle * 2.0 - 12.0 * radius + 0.40 * (angle * 3.0).sin()).cos();
            let collar = smooth(-0.65, 0.60, spiral);
            let cloud = self.storm_colors[1].lerp(self.storm_colors[2], collar);
            let eye = smooth(0.15, 0.32, radius);
            tint = tint.lerp(
                self.storm_colors[0].lerp(cloud, eye),
                1.0 - smooth(0.72, 1.0, radius),
            );
        }
        tint
    }
}

/// The dominant seeded storm anchors the near view.
#[cfg(feature = "debug")]
pub fn storm_direction(seed: u32) -> Vec3 {
    let clouds = Clouds::new(seed);
    let storm = &clouds.storms[0];
    let (sin_lon, cos_lon) = storm.longitude.sin_cos();
    let (sin_lat, cos_lat) = storm.latitude.sin_cos();
    clouds.tilt * Vec3::new(cos_lon * cos_lat, sin_lat, sin_lon * cos_lat)
}

/// Build an indexed cloud deck with smooth lighting. The visual structure is
/// in the belts and vortices, not in faceted cloud geometry.
pub fn build(recipe: Recipe) -> Built {
    let clouds = Clouds::new(recipe.seed);
    let extent = Vec3::new(EQUATOR, POLE, EQUATOR);
    let (directions, faces) = icosphere(SEGMENTS);
    let mut positions = Vec::with_capacity(directions.len());
    let mut normals = Vec::with_capacity(directions.len());
    let mut colors = Vec::with_capacity(directions.len());
    let (mut radius_min, mut radius_max) = (f32::MAX, 0.0_f32);
    for direction in directions {
        let point = clouds.tilt * (extent * direction);
        radius_min = radius_min.min(point.length());
        radius_max = radius_max.max(point.length());
        positions.push(point.to_array());
        normals.push((clouds.tilt * (direction / extent).normalize()).to_array());
        colors.push(clouds.paint(direction).extend(1.0).to_array());
    }
    let mut digest = Digest::default();
    digest.floats(positions.iter().flatten());
    digest.floats(normals.iter().flatten());
    digest.floats(colors.iter().flatten());
    let vertices = positions.len();
    let face_count = faces.len();
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_indices(Indices::U32(faces.into_iter().flatten().collect()));
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    Built {
        land: mesh,
        liquid: None,
        stats: Stats {
            segments: SEGMENTS,
            faces: face_count,
            land_vertices: vertices,
            radius_min,
            radius_max,
            collider: 1.0 + recipe.body.fixture_type().relief(),
            bytes: vertices * (12 + 12 + 16),
            digest: digest.0,
            ..default()
        },
    }
}

fn color(hex: u32) -> Vec3 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color::srgb_u8(r, g, b).to_linear().to_vec3()
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
