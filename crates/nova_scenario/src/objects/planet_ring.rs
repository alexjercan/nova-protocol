//! The flat ring around a planet: one translucent disc in the planet's own
//! colours, in hard-edged bands, with the planet's shadow across it. Near the
//! camera the disc thins out, and small pieces in the same bands stand in its
//! place.
//!
//! Both live on the planet's drawn body, so the game, the editor and a planet
//! drawn without a scenario object all show the same ring. Nothing here has a
//! collider.

use std::f32::consts::{PI, TAU};

use bevy::{
    asset::RenderAssetUsages,
    ecs::system::EntityCommands,
    light::NotShadowCaster,
    mesh::{Indices, MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use nova_events::units::prelude::*;
use nova_gameplay::prelude::SeedStream;

use super::{planet_type::prelude::*, scatter::prelude::*};

/// How many equal-width bands a ring has, inner edge to outer edge.
const RING_BANDS: usize = 19;

/// The looks a ring is painted from, inner edge to outer edge: how many bands
/// wide the stripe is, where its colour sits in the planet's palette from the
/// darkest (0) to the lightest (1), and how much of the sky behind it hides.
const RING_STRIPES: [(usize, f32, f32); 7] = [
    (3, 0.20, 0.35),
    (3, 0.75, 0.80),
    (2, 0.40, 0.65),
    (5, 1.00, 0.92),
    // The gap.
    (1, 0.00, 0.00),
    (3, 0.60, 0.75),
    (2, 0.20, 0.45),
];

const _: () = {
    let mut bands = 0;
    let mut stripe = 0;
    while stripe < RING_STRIPES.len() {
        bands += RING_STRIPES[stripe].0;
        stripe += 1;
    }
    assert!(bands == RING_BANDS, "the stripes fill every band once");
};

/// How much brighter than the ground a ring is painted: it is clean dust and
/// ice, not the same stone under a sky.
const RING_LIGHTEN: f32 = 1.35;

/// How much colour a solid world's ring keeps of its palette. Dust from a
/// green or a blue world is greyer than the world; a gas giant's ring matches
/// its belts.
const SOLID_WORLD_COLOUR: f32 = 0.5;

/// How far the seed may move one stripe's cover.
const COVER_JITTER: f32 = 0.08;

/// How many flat edges the disc is cut from.
const DISC_SEGMENTS: u32 = 192;

/// The camera distance at which the disc is fully drawn, as a share of the
/// ring's width, and the most that distance may be. Nearer, the disc thins out
/// until it is gone at [`DISC_GONE_SHARE`] of it.
const DISC_FULL_SHARE: f32 = 0.8;
const DISC_FULL_MAX: Meters = Meters(600.0);
const DISC_GONE_SHARE: f32 = 0.25;

/// The smallest and the largest small piece, as shares of the distance at
/// which the disc is full and the pieces are gone: 2 m to 8 m wide on a wide
/// ring. A ship flies through them, so they stay well under the size of a hull.
const PIECE_RADIUS: (f32, f32) = (0.0016, 0.0067);

/// How many pieces a fully covered square of ring holds, with that same
/// distance as its side.
const PIECES_PER_SQUARE: f32 = 1_440.0;

/// How thick the layer of small pieces is, as a share of the ring's width.
const PIECE_LAYER: f32 = 0.03;

#[derive(Clone, Copy, Debug, ShaderType)]
struct RingUniform {
    /// Inner edge and outer edge in mean radii, then the camera distances in
    /// world units where the disc is gone and where it is full.
    shape: Vec4,
    /// Linear colour and cover of each band, inner edge first.
    bands: [Vec4; RING_BANDS],
}

/// A planet's flat ring, lit from both sides and drawn without shadows or a
/// depth prepass.
#[derive(Asset, AsBindGroup, Clone, Debug, TypePath)]
pub struct PlanetRingMaterial {
    #[uniform(0)]
    ring: RingUniform,
}

impl Material for PlanetRingMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/planet_ring.wesl".into()
    }

    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }

    fn specialize(
        _pipeline: &MaterialPipeline,
        descriptor: &mut RenderPipelineDescriptor,
        _layout: &MeshVertexBufferLayoutRef,
        _key: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        // One disc is both faces of the ring.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// One planet's ring, prepared without access to the world or assets.
#[derive(Clone, Debug)]
pub(super) struct PlanetRingVisual {
    material: PlanetRingMaterial,
    pieces: DecorativeScatterSpec,
    tilt: Quat,
    radius: Meters,
}

impl PlanetRingVisual {
    /// The ring `config` asks for, painted from `surface`. `None` without one,
    /// and for a ring the lint refuses, which the editor holds while an author
    /// still types its edges.
    pub(super) fn build(config: &PlanetConfig, surface: &PlanetSurface) -> Option<Self> {
        let ring = config
            .ring
            .filter(|ring| ring.clears(config.body_radius()))?;
        let full = (ring.outer_radius - ring.inner_radius) * DISC_FULL_SHARE;
        let full = full.min(DISC_FULL_MAX);
        let bands = ring_bands(surface);
        Some(Self {
            material: PlanetRingMaterial {
                ring: RingUniform {
                    shape: Vec4::new(
                        ring.inner_radius.get() / config.radius.get(),
                        ring.outer_radius.get() / config.radius.get(),
                        (full * DISC_GONE_SHARE).to_engine(),
                        full.to_engine(),
                    ),
                    bands: bands.map(|band| band.to_vec4()),
                },
            },
            pieces: ring_pieces(config, ring, full, &bands),
            tilt: config.tilt(),
            radius: config.radius,
        })
    }

    /// Draw the ring on a planet body scaled by its mean radius.
    pub(super) fn insert(
        self,
        body: &mut EntityCommands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<PlanetRingMaterial>,
    ) {
        let shape = self.material.ring.shape;
        let mesh = meshes.add(disc_mesh(shape.x, shape.y));
        let material = materials.add(self.material);
        body.with_children(|parent| {
            parent.spawn((
                Mesh3d(mesh),
                MeshMaterial3d(material),
                Transform::from_rotation(self.tilt),
                Visibility::Inherited,
                NotShadowCaster,
            ));
            // The pieces are laid out in world units, so this undoes the
            // body's scale.
            let mut pieces = parent.spawn((
                Transform::from_rotation(self.tilt)
                    .with_scale(Vec3::splat(self.radius.to_engine().recip())),
                Visibility::Inherited,
            ));
            spawn_decorative_scatter(&mut pieces, self.pieces);
        });
    }
}

/// The small pieces of `ring`, which grow in where the disc thins out: gone at
/// `full` and whole where the disc is gone.
fn ring_pieces(
    config: &PlanetConfig,
    ring: PlanetRing,
    full: Meters,
    bands: &[LinearRgba],
) -> DecorativeScatterSpec {
    let (inner, outer) = (ring.inner_radius.get(), ring.outer_radius.get());
    let squares = PI * (outer * outer - inner * inner) / (full.get() * full.get());
    DecorativeScatterSpec {
        seed: config.seed,
        volume: ScatterVolume::Ring {
            inner_radius: ring.inner_radius,
            outer_radius: ring.outer_radius,
            thickness: (ring.outer_radius - ring.inner_radius) * PIECE_LAYER,
        },
        count: ((squares * PIECES_PER_SQUARE) as u32).clamp(1, MAX_WINDOWED_SCATTER_PIECE_COUNT),
        piece_radius: (full * PIECE_RADIUS.0, full * PIECE_RADIUS.1),
        fade: (full * DISC_GONE_SHARE, full),
        coloring: ScatterColoring::RadialBands(bands.to_vec()),
        roughness: 0.9,
        metallic: 0.0,
        reflectance: 0.2,
        shadow_sphere_local: Some((Meters3::ZERO, config.radius)),
        windowed: true,
    }
}

/// The linear colour of every band, inner edge first. Alpha is how much of the
/// sky behind it the band hides, and zero is a gap.
fn ring_bands(surface: &PlanetSurface) -> [LinearRgba; RING_BANDS] {
    // A glowing band is molten ground, and no ring glows.
    let mut palette: Vec<LinearRgba> = surface
        .bands
        .iter()
        .filter(|band| band.glow <= 0.0)
        .map(|band| band.color)
        .collect();
    assert!(
        !palette.is_empty(),
        "{} has no unlit band to paint a ring from",
        surface.planet_type.name()
    );
    palette.sort_by(|a, b| a.luminance().total_cmp(&b.luminance()));

    let colour = match surface.planet_type {
        PlanetType::GasGiant => 1.0,
        PlanetType::BarrenRock
        | PlanetType::DustWorld
        | PlanetType::IceWorld
        | PlanetType::Volcanic
        | PlanetType::Greenhouse
        | PlanetType::Temperate => SOLID_WORLD_COLOUR,
    };
    let mut stream = SeedStream::new(surface.shape_seed ^ 0x2b17_90c3);
    let mut bands = [LinearRgba::NONE; RING_BANDS];
    let mut next = 0;
    for (width, shade, cover) in RING_STRIPES {
        let jitter = stream.signed() * COVER_JITTER;
        if cover > 0.0 {
            let pick = (shade * (palette.len() - 1) as f32).round() as usize;
            let grey = Vec3::splat(palette[pick].luminance());
            let paint = grey.lerp(palette[pick].to_vec3(), colour) * RING_LIGHTEN;
            let paint = paint.min(Vec3::ONE);
            bands[next..next + width].fill(LinearRgba::new(
                paint.x,
                paint.y,
                paint.z,
                (cover + jitter).clamp(0.0, 1.0),
            ));
        }
        next += width;
    }
    bands
}

/// A flat disc in the XZ plane, wide enough that the circle at `inner` and the
/// one at `outer` both lie on it. The shader cuts the round edges.
fn disc_mesh(inner: f32, outer: f32) -> Mesh {
    let half = PI / DISC_SEGMENTS as f32;
    let radii = [inner * half.cos(), outer / half.cos()];
    let positions: Vec<[f32; 3]> = (0..DISC_SEGMENTS)
        .flat_map(|step| {
            let (sin, cos) = (step as f32 / DISC_SEGMENTS as f32 * TAU).sin_cos();
            radii.map(|radius| [radius * cos, 0.0, radius * sin])
        })
        .collect();
    let corners = DISC_SEGMENTS * 2;
    let indices = (0..DISC_SEGMENTS)
        .flat_map(|step| {
            let here = step * 2;
            let next = (here + 2) % corners;
            [here, next, here + 1, here + 1, next, next + 1]
        })
        .collect();
    let normals = vec![[0.0, 1.0, 0.0]; positions.len()];
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
    .with_inserted_indices(Indices::U32(indices))
}
