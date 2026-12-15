//! Example-only materials: the liquid shell and the thin atmosphere.
//!
//! Both shaders live beside this file and are compiled into the example, so
//! nothing under `assets/` changes and no production pipeline sees them.

use bevy::{
    asset::uuid_handle,
    mesh::MeshVertexBufferLayoutRef,
    pbr::{ExtendedMaterial, MaterialExtension, MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};

use crate::terrain::Liquid;

const LIQUID_SHADER: Handle<Shader> = uuid_handle!("6f1c64a2-6a5e-4b8e-9d1c-3f0b1a7e5c21");
const ATMOSPHERE_SHADER: Handle<Shader> = uuid_handle!("0d9a3b57-2c41-4e0f-8b6a-91e2c7d4f803");

/// Register both materials and their shaders.
pub fn add(app: &mut App) {
    let mut shaders = app.world_mut().resource_mut::<Assets<Shader>>();
    shaders
        .insert(
            &LIQUID_SHADER,
            Shader::from_wesl(
                include_str!("liquid.wesl"),
                "examples/planet_surfaces/liquid.wesl",
            ),
        )
        .expect("a fixed shader handle is always a valid id");
    shaders
        .insert(
            &ATMOSPHERE_SHADER,
            Shader::from_wesl(
                include_str!("atmosphere.wesl"),
                "examples/planet_surfaces/atmosphere.wesl",
            ),
        )
        .expect("a fixed shader handle is always a valid id");
    app.add_plugins((
        MaterialPlugin::<LiquidMaterial>::default(),
        MaterialPlugin::<AtmosphereMaterial>::default(),
    ));
}

/// The liquid shell's material: the standard material for lighting, with the
/// ripple and floe pass on top.
pub type LiquidMaterial = ExtendedMaterial<StandardMaterial, LiquidExt>;

#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct LiquidUniform {
    /// Planet centre (world), mean radius (world).
    pub centre: Vec4,
    /// Kind (0 water, 1 lava), motion scale, time offset, glow.
    pub params: Vec4,
    /// Ripple or floe frequency, strength, two spares.
    pub detail: Vec4,
}

#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub struct LiquidExt {
    #[uniform(100)]
    pub liquid: LiquidUniform,
}

impl MaterialExtension for LiquidExt {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(LIQUID_SHADER)
    }
}

/// The lava core's emissive multiplier. Emissive is scaled by the camera
/// exposure, so it needs a multiplier; the production band's 14-20 tonemaps
/// toward a pale salmon, and 6 keeps the core orange.
const LAVA_GLOW: f32 = 6.0;

/// One planet's liquid material. `centre` and `radius` are world units.
pub fn liquid(kind: Liquid, centre: Vec3, radius: f32, moving: bool) -> LiquidMaterial {
    let (kind_code, frequency, strength, glow) = match kind {
        // Swell about 120 m across; floes about 40 m.
        Liquid::Water => (0.0, radius * 10.0 / 120.0, 0.35, 0.0),
        Liquid::Lava => (1.0, radius * 10.0 / 40.0, 0.0, LAVA_GLOW),
    };
    LiquidMaterial {
        base: StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: 0.2,
            ..default()
        },
        extension: LiquidExt {
            liquid: LiquidUniform {
                centre: centre.extend(radius),
                params: Vec4::new(kind_code, motion(moving), 0.0, glow),
                detail: Vec4::new(frequency, strength, 0.0, 0.0),
            },
        },
    }
}

/// The clock scale the shaders read: zero holds the surface still.
pub fn motion(moving: bool) -> f32 {
    if moving {
        1.0
    } else {
        0.0
    }
}

#[derive(Clone, Copy, Debug, Default, ShaderType)]
pub struct AtmosphereUniform {
    /// Planet centre (world), ground radius (world).
    pub centre: Vec4,
    /// Shell top radius (world), strength, falloff power, night rim.
    pub shape: Vec4,
    /// Day colour (linear), forward-scatter strength.
    pub day: Vec4,
    /// Dusk colour (linear), dusk band strength.
    pub dusk: Vec4,
}

/// The thin atmosphere: additive, both faces, no depth write, no shadow.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub struct AtmosphereMaterial {
    #[uniform(0)]
    pub air: AtmosphereUniform,
}

impl Material for AtmosphereMaterial {
    fn fragment_shader() -> ShaderRef {
        ShaderRef::Handle(ATMOSPHERE_SHADER)
    }

    fn alpha_mode(&self) -> AlphaMode {
        // Premultiplied with alpha 0 from the shader is a pure add.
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
        // The shader keeps the front faces from outside and the back faces
        // from inside, so it needs both rasterized.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// The ocean world's air. `ground` is the outer terrain radius and `top`
/// the shell top, both world units.
pub fn atmosphere(centre: Vec3, ground: f32, top: f32) -> AtmosphereMaterial {
    AtmosphereMaterial {
        air: AtmosphereUniform {
            centre: centre.extend(ground),
            shape: Vec4::new(top, ATMOSPHERE_STRENGTH, 2.2, 0.004),
            day: srgb(0.42, 0.66, 1.0).extend(0.25),
            dusk: srgb(1.0, 0.62, 0.36).extend(0.3),
        },
    }
}

/// Scales lit air against the scene lights, after exposure. Tuned on
/// captures: a visible limb, not a glow round the whole disc.
const ATMOSPHERE_STRENGTH: f32 = 0.02;

fn srgb(r: f32, g: f32, b: f32) -> Vec3 {
    Color::srgb(r, g, b).to_linear().to_vec3()
}
