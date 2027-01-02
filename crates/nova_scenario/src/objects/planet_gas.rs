//! The gas giant's cloud tops: tilted belts and seeded storms on a flattened
//! sphere. It has no terrain, no facets and no weather simulation.

use std::f32::consts::PI;

use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use nova_gameplay::prelude::SeedStream;

use super::{planet_surface::prelude::*, planet_type::prelude::*};

/// How far the equator bulges and the poles sink, as shares of the relief.
/// Both stay under one, so the whole deck is inside the collision sphere.
const EQUATOR_BULGE: f32 = 0.8;
const POLE_FLATTENING: f32 = 0.9;
/// Half the width of the blend between two belts, in pole-to-pole shares.
const BELT_BLEND: f32 = 0.0095;

pub(super) struct Clouds<'a> {
    surface: &'a PlanetSurface,
    tilt: Quat,
    shift: f32,
    storms: [Storm; 3],
    storm_colors: [Vec3; 3],
}

/// One oval vortex, in radians of longitude and latitude.
struct Storm {
    longitude: f32,
    latitude: f32,
    width: f32,
    height: f32,
    spin: f32,
}

/// The first draws of a cloud deck: its storm shift, its tilt, and the stream
/// the other draws continue on.
fn seeded_lean(shape_seed: u32) -> (f32, Quat, SeedStream) {
    let mut stream = SeedStream::new(shape_seed ^ 0x6a5c_10d5);
    let shift = stream.signed() * 0.6;
    let tilt =
        Quat::from_rotation_z(stream.signed() * 0.3) * Quat::from_rotation_x(stream.signed() * 0.2);
    (shift, tilt, stream)
}

/// The tilt of the planet whose surface has `shape_seed`.
pub(super) fn planet_tilt(shape_seed: u32) -> Quat {
    seeded_lean(shape_seed).1
}

impl<'a> Clouds<'a> {
    pub(super) fn new(surface: &'a PlanetSurface) -> Self {
        let (shift, tilt, mut stream) = seeded_lean(surface.shape_seed);
        let turn = stream.signed() * PI;
        let storm = |longitude: f32, latitude: f32, width, height, spin| Storm {
            longitude: longitude + turn,
            latitude,
            width,
            height,
            spin,
        };
        Self {
            surface,
            tilt,
            shift,
            storms: [
                storm(1.78 + shift * 0.55, 0.12 + shift * 0.18, 0.50, 0.23, 1.0),
                storm(2.85 - shift, -0.37, 0.30, 0.135, -1.0),
                storm(-1.43 + shift, 0.39, 0.41, 0.18, -1.0),
            ],
            storm_colors: [0x815b70, 0xce9b99, 0xf0d4bf].map(|hex: u32| {
                let [_, r, g, b] = hex.to_be_bytes();
                Color::srgb_u8(r, g, b).to_linear().to_vec3()
            }),
        }
    }

    /// Build the cloud deck in mean-radius units, with smooth normals.
    pub(super) fn mesh(&self, subdivisions: u32) -> Mesh {
        let relief = self.surface.relief;
        let equator = 1.0 + EQUATOR_BULGE * relief;
        let extent = Vec3::new(equator, 1.0 - POLE_FLATTENING * relief, equator);
        let sphere = Sphere::new(1.0)
            .mesh()
            .ico(subdivisions.clamp(1, PLANET_SUBDIVISIONS_MAX))
            .expect("a planet sphere at the production cap fits Bevy's vertex limit");
        let directions: Vec<_> = sphere
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|values| values.as_float3())
            .expect("planet sphere positions")
            .iter()
            .map(|&p| Vec3::from_array(p).normalize())
            .collect();
        let positions: Vec<_> = directions
            .iter()
            .map(|&d| (self.tilt * (extent * d)).to_array())
            .collect();
        let normals: Vec<_> = directions
            .iter()
            .map(|&d| (self.tilt * (d / extent).normalize()).to_array())
            .collect();
        let colors: Vec<_> = directions
            .iter()
            .map(|&d| self.paint(d).to_array())
            .collect();
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        );
        mesh.insert_indices(sphere.indices().expect("indexed planet sphere").clone());
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        mesh
    }

    /// The linear cloud colour in one direction of the untilted deck.
    fn paint(&self, at: Vec3) -> Vec4 {
        let ring = at.x.hypot(at.z);
        let longitude = at.z.atan2(at.x);
        let latitude = at.y.clamp(-1.0, 1.0).asin();
        let jet = latitude + at.y * at.y * 0.04;
        let shear = longitude * 3.0 + jet * 9.0 + self.shift * 4.0;
        let mut lane = jet + ring * (shear.sin() * 0.034 + (2.0 * shear).sin() * 0.012);
        let mut eddy = None;
        for storm in &self.storms {
            let turn = longitude - storm.longitude;
            let x = turn.sin().atan2(turn.cos()) * storm.latitude.cos() / storm.width;
            let y = (latitude - storm.latitude) / storm.height;
            let radius = x.hypot(y);
            let wake = 1.0 - smoothstep(0.68, 1.65, radius);
            lane += x.clamp(-1.0, 1.0) * wake * 0.15 * storm.spin;
            if radius < 1.0 {
                eddy = Some((y.atan2(x) * storm.spin, radius));
                break;
            }
        }

        // The palette's floors run pole to pole here, not low to high ground.
        let height = lane / PI + 0.5;
        let bands = &self.surface.bands;
        let mut tint = bands[0].color.to_vec3();
        for band in &bands[1..] {
            let blend = smoothstep(band.floor - BELT_BLEND, band.floor + BELT_BLEND, height);
            tint = tint.lerp(band.color.to_vec3(), blend);
        }
        // Streaks follow the flow and fade at the poles, where longitude has
        // no meaning.
        let streak = (lane * 118.0 + (shear + lane * 12.0).sin() * 1.25).sin();
        tint *= 1.0 + 0.085 * streak * ring;
        if let Some((angle, radius)) = eddy {
            let spiral = (angle * 2.0 - 12.0 * radius + 0.40 * (angle * 3.0).sin()).cos();
            let [eye, arm, collar] = self.storm_colors;
            let cloud = arm.lerp(collar, smoothstep(-0.65, 0.60, spiral));
            tint = tint.lerp(
                eye.lerp(cloud, smoothstep(0.15, 0.32, radius)),
                1.0 - smoothstep(0.72, 1.0, radius),
            );
        }
        // Negative alpha is roughness to the planet shader.
        tint.extend(-bands[0].roughness)
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
