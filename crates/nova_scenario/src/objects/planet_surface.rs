//! One seeded planet visual for scenario spawns, streaming and the editor.

use bevy::{
    ecs::system::EntityCommands,
    light::NotShadowCaster,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use noise::{Fbm, MultiFractal, NoiseFn, Perlin, RidgedMulti};
use nova_events::units::prelude::*;

use super::{planet_gas::Clouds, planet_terrain::Terrain, planet_type::prelude::*};

/// Planet visuals and their render asset types.
pub mod prelude {
    pub use super::{
        planet_subdivisions, PlanetAtmosphereMaterial, PlanetShapeNoise, PlanetSurfaceMaterial,
        PlanetSurfacePlugin, PlanetVisual, PLANET_EDITOR_SUBDIVISIONS, PLANET_FACET_TARGET,
        PLANET_SUBDIVISIONS_MAX,
    };
}

/// The target edge length of a production facet.
pub const PLANET_FACET_TARGET: Meters = Meters(20.0);
const PLANET_SUBDIVISIONS_MIN: u32 = 12;
/// Bevy's icosphere reaches its u16 vertex limit above this count.
pub const PLANET_SUBDIVISIONS_MAX: u32 = 79;
const ICOSAHEDRON_EDGE_ARC: f32 = 1.107_148_7;
/// The subdivision count for previews rebuilt by the editor on field edits.
pub const PLANET_EDITOR_SUBDIVISIONS: u32 = 24;

/// Choose a bounded subdivision count for the planet's outer radius.
pub fn planet_subdivisions(body_radius: Meters) -> u32 {
    let facets = body_radius.get() * ICOSAHEDRON_EDGE_ARC / PLANET_FACET_TARGET.get();
    let wanted = facets.round().max(1.0) as u32 - 1;
    wanted.clamp(PLANET_SUBDIVISIONS_MIN, PLANET_SUBDIVISIONS_MAX)
}

/// A world's normalized continent and mountain field before landforms and seas.
pub struct PlanetShapeNoise {
    continents: Fbm<Perlin>,
    mountains: RidgedMulti<Perlin>,
    low: f32,
    span: f32,
}

impl PlanetShapeNoise {
    /// Assemble the noise once and measure its range over a Fibonacci lattice.
    pub fn new(seed: u32) -> Self {
        const CONTINENT_OCTAVES: usize = 6;
        const MOUNTAIN_OCTAVES: usize = 4;
        const RANGE_SAMPLES: usize = 4096;
        let continents = Fbm::<Perlin>::new(octave_safe_seed(seed, CONTINENT_OCTAVES))
            .set_frequency(1.1)
            .set_persistence(0.5)
            .set_lacunarity(2.15)
            .set_octaves(CONTINENT_OCTAVES);
        let mountains = RidgedMulti::<Perlin>::new(octave_safe_seed(
            seed.wrapping_add(0x9e37_79b9),
            MOUNTAIN_OCTAVES,
        ))
        .set_frequency(2.8)
        .set_octaves(MOUNTAIN_OCTAVES);
        let mut field = Self {
            continents,
            mountains,
            low: 0.0,
            span: 1.0,
        };
        let (low, high) = (0..RANGE_SAMPLES)
            .map(|step| {
                let height = 1.0 - 2.0 * (step as f32 + 0.5) / RANGE_SAMPLES as f32;
                let ring = (1.0 - height * height).max(0.0).sqrt();
                let turn = step as f32 * 2.399_963_2;
                field.raw(
                    Vec3::new(ring * turn.cos(), height, ring * turn.sin()).normalize_or(Vec3::Y),
                )
            })
            .fold((f32::MAX, f32::MIN), |(low, high), value| {
                (low.min(value), high.max(value))
            });
        field.low = low;
        field.span = (high - low).max(1e-4);
        field
    }

    fn raw(&self, direction: Vec3) -> f32 {
        let at = direction.to_array().map(f64::from);
        let continent = self.continents.get(at) as f32;
        let ridge = (self.mountains.get(at) as f32).mul_add(0.5, 0.5);
        continent + ridge * (continent / 0.35).clamp(0.0, 1.0) * 0.55
    }

    /// Sample a height from 0 to 1 in the measured range.
    pub fn height01(&self, direction: Vec3) -> f32 {
        ((self.raw(direction) - self.low) / self.span).clamp(0.0, 1.0)
    }
}

// The noise crate adds the octave number to a u32 seed without wrapping.
fn octave_safe_seed(seed: u32, octaves: usize) -> u32 {
    seed % (u32::MAX - octaves as u32)
}

/// The opaque facet and liquid material. Surface kind is carried per face.
pub type PlanetSurfaceMaterial = ExtendedMaterial<StandardMaterial, PlanetSurfaceMaterialExt>;

/// The liquid shader's parameters shared by a planet's opaque faces.
#[derive(Asset, AsBindGroup, Clone, Debug, Default, TypePath)]
pub struct PlanetSurfaceMaterialExt {
    #[uniform(100)]
    liquid: Vec4,
}

impl MaterialExtension for PlanetSurfaceMaterialExt {
    fn fragment_shader() -> ShaderRef {
        "shaders/planet_surface.wesl".into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        Self::fragment_shader()
    }
}

#[derive(Clone, Copy, Debug, ShaderType)]
struct AtmosphereUniform {
    shape: Vec4,
    day: Vec4,
    dusk: Vec4,
}

/// A thin ocean limb, drawn without shadows or an opaque depth prepass.
#[derive(Asset, AsBindGroup, Clone, Debug, TypePath)]
pub struct PlanetAtmosphereMaterial {
    #[uniform(0)]
    air: AtmosphereUniform,
}

impl Material for PlanetAtmosphereMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/planet_atmosphere.wesl".into()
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
        // Use the entry face outside the shell, and the exit face inside it.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

impl PlanetAtmosphereMaterial {
    fn ocean(surface: &PlanetSurface) -> Self {
        let relief = surface.relief;
        let level = surface
            .sea_level
            .expect("temperate worlds resolve a sea level");
        let ground = 1.0 - relief + 2.0 * relief * level;
        let top = 1.0 + relief + 0.035;
        Self {
            air: AtmosphereUniform {
                shape: Vec4::new(ground, top, 2.2, 0.004),
                day: Color::srgb(0.42, 0.66, 1.0)
                    .to_linear()
                    .to_vec3()
                    .extend(0.25),
                dusk: Color::srgb(1.0, 0.62, 0.36)
                    .to_linear()
                    .to_vec3()
                    .extend(0.3),
            },
        }
    }
}

/// The deterministic planet draw, prepared without access to the world or assets.
#[derive(Clone, Debug)]
pub struct PlanetVisual {
    /// The opaque terrain and liquid facets, or a gas giant's cloud tops, in
    /// mean-radius units.
    pub mesh: Mesh,
    /// The shared opaque material for the facets.
    pub material: PlanetSurfaceMaterial,
    /// The palette and settings selected for this seed.
    pub surface: PlanetSurface,
    atmosphere: Option<PlanetAtmosphereMaterial>,
}

impl PlanetVisual {
    /// Build the same seeded surface at the density requested by the caller.
    pub fn build(config: &PlanetConfig, subdivisions: u32) -> Self {
        let surface = PlanetSurface::generate(config);
        let mesh = if config.planet_type == PlanetType::GasGiant {
            Clouds::new(&surface).mesh(subdivisions)
        } else {
            Terrain::mesh(config, &surface, subdivisions)
        };
        let wavelength = if config.planet_type == PlanetType::Volcanic {
            40.0
        } else {
            120.0
        };
        let glow = surface.bands[0].glow.min(6.0);
        Self {
            mesh,
            material: PlanetSurfaceMaterial {
                base: StandardMaterial {
                    base_color: Color::WHITE,
                    perceptual_roughness: 0.9,
                    reflectance: 0.3,
                    ..default()
                },
                extension: PlanetSurfaceMaterialExt {
                    liquid: Vec4::new((config.radius.get() / wavelength).max(1.0), 0.35, glow, 0.0),
                },
            },
            atmosphere: (config.planet_type == PlanetType::Temperate)
                .then(|| PlanetAtmosphereMaterial::ocean(&surface)),
            surface,
        }
    }

    /// Install this visual on an entity scaled by the mean radius. Only the
    /// opaque body is on that entity; the atmosphere has no collider.
    pub fn insert(
        self,
        entity: &mut EntityCommands,
        meshes: &mut Assets<Mesh>,
        materials: &mut Assets<PlanetSurfaceMaterial>,
        atmospheres: &mut Assets<PlanetAtmosphereMaterial>,
    ) {
        entity.insert((
            Mesh3d(meshes.add(self.mesh)),
            MeshMaterial3d(materials.add(self.material)),
        ));
        if let Some(air) = self.atmosphere {
            let mesh = Sphere::new(air.air.shape.y)
                .mesh()
                .ico(6)
                .expect("planet limb mesh fits");
            entity.with_children(|parent| {
                parent.spawn((
                    Mesh3d(meshes.add(mesh)),
                    MeshMaterial3d(atmospheres.add(air)),
                    Transform::IDENTITY,
                    Visibility::Inherited,
                    NotShadowCaster,
                ));
            });
        }
    }
}

/// Registers the planet surface and atmosphere pipelines.
pub struct PlanetSurfacePlugin;

impl Plugin for PlanetSurfacePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            MaterialPlugin::<PlanetSurfaceMaterial>::default(),
            MaterialPlugin::<PlanetAtmosphereMaterial>::default(),
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_same_config_meshes_the_same_planet() {
        for planet_type in [PlanetType::IceWorld, PlanetType::GasGiant] {
            let config = PlanetConfig::new(planet_type, Meters(800.0), 31, 1_000.0);
            let once = PlanetVisual::build(&config, 24);
            let again = PlanetVisual::build(&config, 24);
            for attribute in [
                Mesh::ATTRIBUTE_POSITION,
                Mesh::ATTRIBUTE_NORMAL,
                Mesh::ATTRIBUTE_COLOR,
            ] {
                assert_eq!(
                    once.mesh.attribute(attribute),
                    again.mesh.attribute(attribute),
                    "{planet_type:?}"
                );
            }
        }
    }

    #[test]
    fn a_sea_flattens_to_one_radius() {
        // `PlanetConfig::validate` refuses a sea on a gas giant.
        for planet_type in PlanetType::ALL
            .into_iter()
            .filter(|planet_type| *planet_type != PlanetType::GasGiant)
        {
            for level in [0.55, 1.0] {
                let config = PlanetConfig {
                    relief: Some(Meters(42.0)),
                    sea_level: Some(level),
                    ..PlanetConfig::new(planet_type, Meters(900.0), 5, 1_000.0)
                };
                let visual = PlanetVisual::build(&config, 12);
                let radius = 1.0 + config.relief_fraction() * (2.0 * level - 1.0);
                let positions = visual
                    .mesh
                    .attribute(Mesh::ATTRIBUTE_POSITION)
                    .unwrap()
                    .as_float3()
                    .unwrap();
                let on_sea = |&p: &[f32; 3]| (Vec3::from_array(p).length() - radius).abs() < 1e-5;
                if level == 1.0 {
                    assert!(positions.iter().all(on_sea), "{planet_type:?}");
                } else {
                    assert!(positions.iter().any(on_sea), "{planet_type:?}");
                }
            }
        }
    }

    #[test]
    fn the_mesh_stays_inside_authored_relief() {
        for planet_type in PlanetType::ALL {
            let config = PlanetConfig {
                relief: Some(Meters(14.0)),
                sea_level: (planet_type != PlanetType::GasGiant).then_some(0.0),
                ..PlanetConfig::new(planet_type, Meters(800.0), 7, 1_000.0)
            };
            let visual = PlanetVisual::build(&config, 24);
            let positions = visual
                .mesh
                .attribute(Mesh::ATTRIBUTE_POSITION)
                .unwrap()
                .as_float3()
                .unwrap();
            let bevy::mesh::VertexAttributeValues::Float32x4(colors) =
                visual.mesh.attribute(Mesh::ATTRIBUTE_COLOR).unwrap()
            else {
                panic!("planet paint must be float4")
            };
            assert!(positions
                .iter()
                .all(|&p| (Vec3::from_array(p).length() - 1.0).abs()
                    <= config.relief_fraction() + 1e-5));
            assert!(
                colors.iter().all(|c| c[3] < 0.0),
                "sea level zero must drain {planet_type:?}"
            );
        }
    }

    #[test]
    fn planet_subdivisions_clamp_at_both_ends() {
        assert_eq!(planet_subdivisions(Meters(1.0)), PLANET_SUBDIVISIONS_MIN);
        assert_eq!(
            planet_subdivisions(Meters(100_000.0)),
            PLANET_SUBDIVISIONS_MAX
        );
        for radius in [500.0, 900.0, 1_250.0] {
            let subdivisions = planet_subdivisions(Meters(radius));
            let facet = radius * ICOSAHEDRON_EDGE_ARC / (subdivisions + 1) as f32;
            assert!((facet - PLANET_FACET_TARGET.get()).abs() < 1.0);
        }
    }
}
