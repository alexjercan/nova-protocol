//! The cloud SCENARIO OBJECT: dust or gas as a heap of see-through facets.
//!
//! A cloud is nothing to fly into. Its lumps are sensors, which rounds, blasts
//! and hulls pass through, and each wears [`RadarOccluder::Cloud`], so a cloud
//! hides a ship where the player sees a lump in front of it.

use avian3d::prelude::*;
use bevy::{
    asset::RenderAssetUsages,
    camera::Exposure,
    light::NotShadowCaster,
    mesh::{MeshVertexBufferLayoutRef, PrimitiveTopology},
    pbr::{MaterialPipeline, MaterialPipelineKey},
    prelude::*,
    render::render_resource::{
        AsBindGroup, RenderPipelineDescriptor, ShaderType, SpecializedMeshPipelineError,
    },
    shader::ShaderRef,
};
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use super::{
    asteroid::AsteroidRadius,
    asteroid_body::RockStyle,
    asteroid_kind::AsteroidKind,
    planet::{PlanetRadius, PlanetTint},
    scatter::{DecorativeScatter, DecorativeScatterSpec, ScatterColoring, ScatterVolume},
};
use crate::loader::prelude::ScenarioCameraMarker;

/// What the crate root re-exports for this module.
pub mod prelude {
    pub use super::{
        cloud_scenario_object, CloudColorType, CloudConfig, CloudMarker, CloudMaterial,
        CloudPlugin, CloudType,
    };
}

/// How many lumps a cloud is made of.
const LUMPS: u32 = 20;
/// The smallest and the largest lump, as shares of the cloud's radius.
const LUMP_RADIUS: [f32; 2] = [0.22, 0.46];
/// How far a cloud reaches along its long side, up and down, and across, as
/// shares of its radius.
const REACH: Vec3 = Vec3::new(1.0, 0.45, 0.65);
/// The points a lump's hull is drawn round.
const LUMP_POINTS: u32 = 22;
/// How deep a lump's points may lie, as a share of the lump's radius.
const LUMP_DENT: f32 = 0.24;
/// The part of a lump that hides a ship: its thin rim does not.
const COVER_SHARE: f32 = 0.8;
/// The smallest lump that hides a ship, as a share of the cloud's radius. The
/// player sees through a smaller one.
const COVER_RADIUS: f32 = 0.3;
/// The size of a floating grain, as shares of the cloud's radius.
const GRAIN_RADIUS: [f32; 2] = [0.0008, 0.004];
/// How far off the camera a grain is full size and how far off it is gone, in
/// cloud radii.
const GRAIN_FADE: [f32; 2] = [3.0, 6.0];
/// How fast a solid thing fades into the cloud round the camera, per engine
/// unit: a rock 260 m away is half gone, a ship at 500 m is a faint shape. A
/// cloud hides a ship from the radar beyond 200 m.
const HAZE_DENSITY: f32 = 0.032;
/// How deep a camera is in a lump with no haze yet and with all of it, as
/// shares of the lump's radius from its middle.
const HAZE_DEPTH: [f32; 2] = [0.9, 0.55];
/// The radius in engine units at which a cloud has about two thirds of its
/// haze. A small cloud is too short a way to hide what stands behind it.
const HAZE_RADIUS: f32 = 15.0;
/// The light of the haze, as a share of the light of the facets on the far
/// side. Most of those are in front of a thing behind the cloud and give it
/// their colour already: with more light here it is paler than the cloud.
const HAZE_LIGHT: f32 = 0.22;

/// What a cloud is made of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CloudType {
    /// Dense and dull, with many grains in it.
    #[default]
    Dust,
    /// Thinner and brighter, with few grains.
    Gas,
}

/// The numbers a [`CloudType`] is drawn by.
struct CloudStyle {
    /// The opacity that one radius of the largest lump adds.
    density: f32,
    /// Its own light, as a share of its colour.
    glow: f32,
    /// The light on its far side as a pilot inside sees it: the least, and how
    /// much more where a facet faces the sun from behind.
    inner_light: [f32; 2],
    /// The most that it takes of a solid thing far from a pilot inside.
    haze: f32,
    grains: u32,
    /// The strongest channel of its colour, whatever gives it the hue. A dark
    /// world would make a cloud that nobody sees.
    brightness: f32,
    /// Its type's own colour: all it has with nothing near it.
    color: Color,
    /// How much of its own colour it keeps beside what is near it. With none,
    /// dust would look like one more rock.
    own_share: f32,
}

impl CloudType {
    fn style(self) -> CloudStyle {
        match self {
            Self::Dust => CloudStyle {
                density: 0.8,
                glow: 0.0,
                inner_light: [0.5, 1.2],
                haze: 0.95,
                grains: 1_400,
                brightness: 0.135,
                color: Color::srgb(0.62, 0.45, 0.29),
                own_share: 0.6,
            },
            Self::Gas => CloudStyle {
                density: 0.5,
                glow: 0.02,
                inner_light: [0.2, 0.6],
                haze: 0.12,
                grains: 300,
                brightness: 0.135,
                color: Color::srgb(0.45, 0.66, 0.64),
                own_share: 0.35,
            },
        }
    }
}

/// Where a cloud takes its colour from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CloudColorType {
    /// The rocks and worlds near it, and its type's own colour without any.
    #[default]
    Nearby,
    /// This colour.
    Fixed(Color),
}

/// An authored cloud.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct CloudConfig {
    /// How far it reaches from its middle to its sides.
    pub radius: Meters,
    /// What it is made of.
    pub cloud_type: CloudType,
    /// Which shape it has.
    pub seed: u32,
    /// Where its colour comes from.
    pub color: CloudColorType,
}

impl CloudConfig {
    /// Refuse a cloud that cannot be built: `content lint`, the spawn and a
    /// generated cell ask this.
    ///
    /// # Errors
    ///
    /// A radius that is not a finite positive length, or a fixed colour with a
    /// channel that is negative or not finite.
    pub fn validate(&self) -> Result<(), String> {
        let radius = self.radius.get();
        if !radius.is_finite() || radius <= 0.0 {
            return Err(format!(
                "radius is {radius} m; it must be a finite length above 0"
            ));
        }
        if let CloudColorType::Fixed(color) = self.color {
            let channels = color.to_linear().to_f32_array();
            if channels
                .iter()
                .any(|channel| !channel.is_finite() || *channel < 0.0)
            {
                return Err(format!(
                    "color is {color:?}; each channel must be a finite number of 0 or more"
                ));
            }
        }
        Ok(())
    }
}

/// On the root of an authored cloud.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct CloudMarker;

/// A cloud that waits for its colour and its picture.
///
/// It waits one frame: the rocks it takes a colour from can spawn after it in
/// the same batch.
#[derive(Component, Debug)]
struct CloudAwaitsRender(CloudConfig);

/// One lump, in shares of the cloud's radius.
#[derive(Clone, Copy, Debug)]
struct Lump {
    at: Vec3,
    radius: f32,
    seed: u32,
}

/// The lumps of a cloud, a long heap with the large ones in the middle, and
/// which way its long side lies.
fn lumps(seed: u32) -> (Vec<Lump>, Quat) {
    let mut stream = SeedStream::new(seed);
    let turn = Quat::from_rotation_y(stream.signed() * std::f32::consts::FRAC_PI_2);
    let lumps = (0..LUMPS)
        .map(|index| {
            let out = ((index as f32 + 0.5) / LUMPS as f32).sqrt();
            let [small, large] = LUMP_RADIUS;
            let radius = large + (small - large) * out;
            let way = turn * (unit_sphere_point(stream.next_u32()) * REACH);
            Lump {
                at: way * out * (1.0 - radius),
                radius,
                seed: stream.next_u32(),
            }
        })
        .collect();
    (lumps, turn)
}

/// A lump's facets: the hull round points on a dented unit sphere.
fn lump_mesh(seed: u32) -> Mesh {
    let mut stream = SeedStream::new(seed);
    let turn = Quat::from_scaled_axis(unit_sphere_point(stream.next_u32()) * 3.0);
    let points: Vec<Vec3> = (0..LUMP_POINTS)
        .map(|index| {
            // An even spiral with a push to the side, so no facet is a needle.
            let height = 1.0 - 2.0 * (index as f32 + 0.5) / LUMP_POINTS as f32;
            let ring = (1.0 - height * height).sqrt();
            let around = Vec2::from_angle(index as f32 * 2.399_963) * ring;
            let push = Vec3::new(stream.signed(), stream.signed(), stream.signed()) * 0.16;
            let way = (Vec3::new(around.x, height, around.y) + push).normalize();
            turn * way * (1.0 - LUMP_DENT * stream.unit())
        })
        .collect();
    let hull = Collider::convex_hull(&points).expect("a dented sphere has a hull");
    let (corners, faces) = hull
        .shape()
        .as_convex_polyhedron()
        .expect("a convex hull is a polyhedron")
        .to_trimesh();
    flat_mesh(
        faces
            .iter()
            .map(|face| face.map(|corner| Vec3::from(corners[corner as usize]))),
    )
}

/// The grains between the lumps.
fn grains(config: &CloudConfig, count: u32, color: LinearRgba) -> DecorativeScatterSpec {
    let share = |share: f32| Meters(config.radius.get() * share);
    DecorativeScatterSpec {
        seed: config.seed,
        volume: ScatterVolume::Ellipsoid {
            radii: Meters3(REACH * config.radius.get()),
        },
        count,
        piece_radius: (share(GRAIN_RADIUS[0]), share(GRAIN_RADIUS[1])),
        fade: (share(GRAIN_FADE[0]), share(GRAIN_FADE[1])),
        coloring: ScatterColoring::Palette(vec![color]),
        roughness: 0.95,
        metallic: 0.0,
        reflectance: 0.5,
        shadow_sphere_local: None,
        windowed: false,
    }
}

fn flat_mesh(triangles: impl Iterator<Item = [Vec3; 3]>) -> Mesh {
    let mut positions = Vec::new();
    let mut normals = Vec::new();
    for [a, b, c] in triangles {
        let normal = (b - a).cross(c - a).normalize_or(Vec3::Y).to_array();
        positions.extend([a, b, c].map(|point| point.to_array()));
        normals.extend([normal; 3]);
    }
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, normals)
}

/// Build one cloud on `entity`: its cover now, its picture a frame later.
pub fn cloud_scenario_object(entity: &mut EntityCommands, config: &CloudConfig) {
    let radius = config.radius.to_engine();
    entity.insert((
        CloudMarker,
        EntityTypeName::new(CLOUD_TYPE_NAME),
        RigidBody::Static,
        CloudAwaitsRender(config.clone()),
    ));
    entity.with_children(|parent| {
        let (lumps, _) = lumps(config.seed);
        for lump in lumps.iter().filter(|lump| lump.radius >= COVER_RADIUS) {
            parent.spawn((
                Transform::from_translation(lump.at * radius),
                Collider::sphere(lump.radius * radius * COVER_SHARE),
                Sensor,
                RadarOccluder::Cloud,
            ));
        }
    });
}

#[derive(Clone, Copy, Debug, ShaderType)]
struct CloudUniform {
    /// The lit colour, and the opacity of one radius of the largest lump.
    color: Vec4,
    /// The colour in the shade, and the cloud's own light.
    shade: Vec4,
    /// The radius of the largest lump in engine units, and the least and the
    /// further light on the far side.
    inside: Vec4,
}

/// The see-through facets of one cloud.
#[derive(Asset, AsBindGroup, Clone, Debug, TypePath)]
pub struct CloudMaterial {
    #[uniform(0)]
    cloud: CloudUniform,
}

impl CloudUniform {
    fn new(style: &CloudStyle, color: LinearRgba, radius: f32) -> Self {
        let hue = color.to_vec3();
        let lit = hue * style.brightness / hue.max_element().max(0.01);
        let [least, more] = style.inner_light;
        Self {
            color: lit.extend(style.density),
            shade: (lit * lit.max_element().max(0.2)).extend(style.glow),
            inside: Vec4::new(LUMP_RADIUS[1] * radius, least, more, 0.0),
        }
    }

    /// The mean colour of the far side under `sun`, all light of the scene as
    /// the camera takes it. What `cloud.wesl` draws, without the facets.
    fn inner_color(&self, sun: Vec3) -> Vec3 {
        // A facet faces a light from behind by a quarter on average.
        let lit = self.inside.y + self.inside.z * 0.25;
        let (color, shade) = (self.color.truncate(), self.shade.truncate());
        shade.lerp(color, lit) * lit * sun + color * self.shade.w
    }
}

/// The haze that a drawn cloud puts on solid things round a camera inside it.
///
/// The cloud's own facets cannot: those behind a rock or a ship are not drawn
/// in front of it.
#[derive(Component, Debug)]
struct CloudHaze {
    lumps: Vec<Lump>,
    /// The cloud's radius, in engine units.
    radius: f32,
    look: CloudUniform,
    /// The most that it takes of a solid thing.
    most: f32,
}

impl CloudHaze {
    /// How much haze a camera at `at` has round it, from 0 outside. `at` is in
    /// engine units from the cloud's middle.
    fn round(&self, at: Vec3) -> f32 {
        let at = at / self.radius;
        if at.length_squared() > 1.0 {
            return 0.0;
        }
        let [rim, deep] = HAZE_DEPTH;
        self.lumps
            .iter()
            .map(|lump| {
                let out = at.distance(lump.at) / lump.radius;
                let depth = ((rim - out) / (rim - deep)).clamp(0.0, 1.0);
                // A small lump is thin.
                let size = lump.radius / LUMP_RADIUS[1];
                depth * depth * (3.0 - 2.0 * depth) * size * size.sqrt()
            })
            .fold(0.0, f32::max)
            * self.most
    }
}

/// The fog of a camera outside every cloud. A camera wears it from its spawn:
/// fog that comes later builds every pipeline of the scene again.
pub(crate) fn haze_on_nothing() -> DistanceFog {
    DistanceFog {
        color: Color::NONE,
        falloff: FogFalloff::ExponentialSquared {
            density: HAZE_DENSITY,
        },
        ..default()
    }
}

/// Give the scenario camera the haze of the cloud that it is deepest in.
fn haze_the_camera(
    mut q_camera: Query<
        (&GlobalTransform, Option<&Exposure>, &mut DistanceFog),
        With<ScenarioCameraMarker>,
    >,
    q_clouds: Query<(&GlobalTransform, &CloudHaze)>,
    q_suns: Query<&DirectionalLight>,
) {
    for (camera, exposure, mut fog) in &mut q_camera {
        let eye = camera.translation();
        let (share, color) = q_clouds
            .iter()
            .map(|(cloud, haze)| {
                let at = cloud.affine().inverse().transform_point3(eye);
                (haze.round(at), Some(haze))
            })
            .fold(
                (0.0, None),
                |most, next| if next.0 > most.0 { next } else { most },
            );
        let color = color.map_or(Color::NONE, |haze: &CloudHaze| {
            let sun: Vec3 = q_suns
                .iter()
                .map(|sun| sun.color.to_linear().to_vec3() * sun.illuminance)
                .sum();
            let taken = exposure.copied().unwrap_or_default().exposure() / std::f32::consts::PI;
            LinearRgba::from_vec3(haze.look.inner_color(sun * taken) * HAZE_LIGHT)
                .with_alpha(share)
                .into()
        });
        if fog.color != color {
            fog.color = color;
        }
    }
}

impl Material for CloudMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/cloud.wesl".into()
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
        // From outside a lump shows its front, from inside its back.
        descriptor.primitive.cull_mode = None;
        Ok(())
    }
}

/// The mean of `near`, each colour by its weight. `None` without any.
fn nearby_color(near: impl Iterator<Item = (Vec3, f32)>) -> Option<Vec3> {
    let (sum, weight) = near.fold((Vec3::ZERO, 0.0), |(sum, total), (color, weight)| {
        (sum + color * weight, total + weight)
    });
    (weight > 0.0).then(|| sum / weight)
}

/// The colour `near` a cloud with `own_share` of its `own` in it, as bright as
/// `near`.
fn own_and_near(own: LinearRgba, own_share: f32, near: Vec3) -> LinearRgba {
    let own = own.to_vec3();
    let bright = near.max_element();
    let own = own * bright / own.max_element().max(0.01);
    LinearRgba::from_vec3(near.lerp(own, own_share))
}

/// Draw the clouds that spawned before this frame.
fn draw_waiting_clouds(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut clouds: ResMut<Assets<CloudMaterial>>,
    q_waiting: Query<(Entity, &Transform, Ref<CloudAwaitsRender>)>,
    q_rocks: Query<(&Transform, &AsteroidRadius, &AsteroidKind)>,
    q_worlds: Query<(&Transform, &PlanetRadius, &PlanetTint)>,
) {
    for (entity, transform, waiting) in &q_waiting {
        if waiting.is_added() {
            continue;
        }
        let config = &waiting.0;
        let radius = config.radius.to_engine();
        let style = config.cloud_type.style();
        let color = match config.color {
            CloudColorType::Fixed(color) => color.to_linear(),
            CloudColorType::Nearby => {
                // A body counts by how large it looks from the cloud.
                let share = |at: Vec3, size: f32| {
                    let away = at.distance(transform.translation).max(radius);
                    (away < radius * 8.0)
                        .then_some((size / away).powi(2))
                        .unwrap_or(0.0)
                };
                let rocks = q_rocks.iter().map(|(at, size, kind)| {
                    let swatch = RockStyle::of(kind).swatch().to_linear().to_vec3();
                    (swatch, share(at.translation, **size))
                });
                let worlds = q_worlds
                    .iter()
                    .map(|(at, size, tint)| (tint.0.to_vec3(), share(at.translation, **size)));
                let own = style.color.to_linear();
                nearby_color(rocks.chain(worlds))
                    .map_or(own, |near| own_and_near(own, style.own_share, near))
            }
        };
        let look = CloudUniform::new(&style, color, radius);
        let material = clouds.add(CloudMaterial { cloud: look });
        let (lumps, turn) = lumps(config.seed);
        let grains = grains(config, style.grains, color);
        commands
            .entity(entity)
            .remove::<CloudAwaitsRender>()
            .with_children(|parent| {
                for lump in &lumps {
                    parent.spawn((
                        Mesh3d(meshes.add(lump_mesh(lump.seed))),
                        MeshMaterial3d(material.clone()),
                        Transform::from_translation(lump.at * radius)
                            .with_scale(Vec3::splat(lump.radius * radius)),
                        NotShadowCaster,
                    ));
                }
                parent.spawn((
                    DecorativeScatter(grains),
                    Transform::from_rotation(turn),
                    Visibility::default(),
                ));
            })
            .insert(CloudHaze {
                lumps,
                radius,
                look,
                most: style.haze * (1.0 - (-radius / HAZE_RADIUS).exp()),
            });
    }
}

/// The authored cloud: its cover, and (when rendering) its picture.
pub struct CloudPlugin {
    /// Whether to draw it. False in a headless app.
    pub render: bool,
}

impl Plugin for CloudPlugin {
    fn build(&self, app: &mut App) {
        trace!("CloudPlugin: build");
        app.register_type::<CloudMarker>();
        if self.render {
            app.add_plugins(MaterialPlugin::<CloudMaterial>::default());
            app.add_systems(Update, draw_waiting_clouds);
            app.add_systems(
                PostUpdate,
                haze_the_camera.after(TransformSystems::Propagate),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lump_lies_inside_the_cloud_and_has_facets() {
        for seed in 0..40 {
            for lump in lumps(seed).0 {
                assert!(lump.at.length() + lump.radius <= 1.001, "{seed}: {lump:?}");
                assert!(lump_mesh(lump.seed).count_vertices() >= 3 * 20);
            }
        }
    }

    #[test]
    fn a_cloud_with_no_size_or_a_broken_colour_is_refused() {
        let cloud = |radius, color| CloudConfig {
            radius: Meters(radius),
            cloud_type: CloudType::Dust,
            seed: 1,
            color,
        };
        assert_eq!(cloud(400.0, CloudColorType::Nearby).validate(), Ok(()));
        for radius in [0.0, -5.0, f32::NAN, f32::INFINITY] {
            let refused = cloud(radius, CloudColorType::Nearby).validate();
            assert!(refused.is_err_and(|error| error.contains("radius")));
        }
        for red in [-0.1, f32::NAN] {
            let color = CloudColorType::Fixed(Color::linear_rgb(red, 0.2, 0.2));
            let refused = cloud(400.0, color).validate();
            assert!(refused.is_err_and(|error| error.contains("color")));
        }
    }

    #[test]
    fn a_cloud_takes_the_colour_of_what_looks_largest() {
        let red = (Vec3::X, 3.0);
        let blue = (Vec3::Z, 1.0);
        assert_eq!(
            nearby_color([red, blue].into_iter()),
            Some(Vec3::new(0.75, 0.0, 0.25))
        );
        assert_eq!(nearby_color(std::iter::empty()), None);
    }

    #[test]
    fn a_camera_has_haze_round_it_only_inside_a_cloud() {
        let style = CloudType::Dust.style();
        let radius = 40.0;
        let (lumps, _) = lumps(5);
        let largest = lumps[0].at * radius;
        let haze = CloudHaze {
            lumps,
            radius,
            look: CloudUniform::new(&style, style.color.to_linear(), radius),
            most: 0.9,
        };
        assert_eq!(haze.round(Vec3::X * radius * 1.1), 0.0);
        // The first lump is a little smaller than the largest size allowed.
        assert!(haze.round(largest) > 0.7);
        assert!(haze.round(largest) <= 0.9);
    }
}
