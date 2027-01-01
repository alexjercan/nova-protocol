//! Light scenario object: an authored key/rim/fill or point light. Replaces the
//! loader's former hardcoded top-down key light - a scene now looks like exactly
//! what it authored, and a scene that authors nothing renders black.

use avian3d::prelude::*;
use bevy::{light::SimulationLightSystems, prelude::*, world_serialization::WorldAssetRoot};
use nova_events::prelude::*;
use nova_gameplay::prelude::AssetRef;

use crate::prelude::*;

/// The light scenario object, `LightConfig`, the `ThreePointRig`, the `aimed_light_base` helper and
/// `LightPlugin`.
pub mod prelude {
    pub use super::{
        aimed_light_base, light_scenario_object, LightConfig, LightPlugin, ThreePointRig,
    };
}

/// The scenario/modding RON surface for a light. Position and rotation come from
/// [`BaseScenarioObjectConfig`] like any other scenario object; this picks the
/// lighting METHOD and its per-method parameters.
///
/// A directional light is infinitely far away, so only its rotation matters -
/// `aim` exists because authoring "shine at this point" by hand is possible and
/// authoring the equivalent quaternion by hand is not.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum LightConfig {
    /// A sun: parallel rays, direction only. The key/rim/fill workhorse.
    Directional {
        /// Illuminance in lux (the engine's former default key light was 10000).
        illuminance: f32,
        /// Light color.
        color: Color,
        /// Whether this light casts shadows. One shadow caster per scene is
        /// usually right; a second on a blocky hull reads as dirt, not depth.
        shadows: bool,
        /// When set, the light is aimed at this world point and the base
        /// config's `rotation` is ignored. `None` uses `rotation` directly.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        aim: Option<Meters3>,
    },
    /// A positional lamp: a star, a hangar floodlight, a nebula glow.
    Point {
        /// Luminous intensity in lumens.
        intensity: f32,
        /// Distance past which the light contributes nothing.
        range: Meters,
        /// Source radius, softening the shadow terminator.
        radius: Meters,
        /// The lamp drawn at the light: a glTF scene in the light's rotation,
        /// with its mounting plate at the light and +Y away from the hull.
        /// `None` draws nothing, and only what the light falls on shows that it
        /// is there.
        #[cfg_attr(
            feature = "serde",
            serde(default, skip_serializing_if = "Option::is_none")
        )]
        model: Option<AssetRef<WorldAsset>>,
        /// Light color.
        color: Color,
        /// Whether this light casts shadows.
        shadows: bool,
    },
}

/// How far in front of a lamp's mounting plate its light stands, so that the
/// lamp lights the hull around it.
const LAMP_LIGHT_OUT: Meters = Meters(4.0);

/// Marks a scenario light, so [`LightPlugin`]'s insert observer can find it.
#[derive(Component, Clone, Debug, Reflect)]
pub struct LightMarker;

/// The authored light config, consumed by the insert observer.
#[derive(Component, Clone, Debug, Deref, Reflect)]
#[reflect(opaque)]
pub struct ScenarioLightConfig(pub LightConfig);

/// Build the light bundle from a [`LightConfig`]: the marker, the authored
/// config, and a body that holds its pose.
///
/// `RigidBody::Static` because a light is posed, not simulated. Same choice
/// `beacon_scenario_object` makes, for the same reason.
pub fn light_scenario_object(config: LightConfig) -> impl Bundle {
    trace!("light_scenario_object: config {:?}", config);

    (
        LightMarker,
        EntityTypeName::new(LIGHT_TYPE_NAME),
        ScenarioLightConfig(config),
        RigidBody::Static,
    )
}

/// Base config for a directional light placed at `from` and aimed at `target`.
///
/// The position is cosmetic for a directional light (only rotation is read), but
/// it keeps the authored numbers readable as a physical rig - "the key comes
/// from up and camera-left" rather than a quaternion.
pub fn aimed_light_base(
    id: &str,
    name: &str,
    from: Meters3,
    target: Meters3,
) -> BaseScenarioObjectConfig {
    BaseScenarioObjectConfig {
        id: id.to_string(),
        name: name.to_string(),
        position: from,
        // Engine boundary: `looking_at` poses a Bevy transform, so both ends
        // of the aim cross into world units to build the rotation.
        rotation: Transform::from_translation(from.to_engine())
            .looking_at(target.to_engine(), Vec3::Y)
            .rotation,
    }
}

/// The key/rim/fill offsets, colors and illuminances the screenshot set is
/// shot with. Offsets are the rig's SHAPE in meters at scale 1: a scene
/// multiplies them by [`ThreePointRig::scale`].
///
/// Key is warm, high and camera-left, carrying the subject's main form, and is
/// the ONLY shadow caster - a second on a blocky hull reads as dirt rather than
/// depth. Rim is a cold hard edge from behind, separating a dark hull from a
/// dark skybox. Fill is cool and dim from the shadow side, so the unlit half
/// keeps detail without flattening the key.
const THREE_POINT_LIGHTS: [(&str, &str, Meters3, f32, Srgba, bool); 3] = [
    (
        "key",
        "Key Light",
        Meters3(Vec3::new(-60.0, 50.0, 60.0)),
        11000.0,
        Srgba::new(1.0, 0.96, 0.90, 1.0),
        true,
    ),
    (
        "rim",
        "Rim Light",
        Meters3(Vec3::new(30.0, 40.0, -80.0)),
        16000.0,
        Srgba::new(0.72, 0.86, 1.0, 1.0),
        false,
    ),
    (
        "fill",
        "Fill Light",
        Meters3(Vec3::new(70.0, -20.0, 40.0)),
        2600.0,
        Srgba::new(0.62, 0.72, 0.95, 1.0),
        false,
    ),
];

/// The repo's standard three-point key/rim/fill rig, as authored scenario
/// objects. This is the quality bar every relit scene is judged against, so it
/// ships as one helper rather than as thirty hand-copied triples.
///
/// A directional light has no falloff and no position - only its DIRECTION is
/// read - so scaling the rig uniformly leaves the lighting identical and only
/// changes how the authored numbers read next to the scene's own dimensions.
/// That is why [`scale`](Self::scale) is free: a 60 m hero shot and a 2 km
/// planetoid backdrop get the same light for the same numbers.
pub struct ThreePointRig {
    /// Prefix for each light's scenario id and name (`"{prefix}_key"`).
    pub prefix: String,
    /// The world point all three lights aim at.
    pub target: Meters3,
    /// Dimensionless multiplier on the rig's offsets. `1.0` is the screenshot
    /// set's original hero-shot rig verbatim.
    pub scale: f32,
}

impl ThreePointRig {
    /// The rig around `target`, with its offsets multiplied by `scale`.
    pub fn around(prefix: &str, target: Meters3, scale: f32) -> Self {
        Self {
            prefix: prefix.to_string(),
            target,
            scale,
        }
    }

    /// The three light objects, ready to spawn from a scenario's `OnStart`.
    pub fn objects(&self) -> Vec<ScenarioObjectConfig> {
        THREE_POINT_LIGHTS
            .iter()
            .map(
                |(role, name, offset, illuminance, color, shadows)| ScenarioObjectConfig {
                    base: aimed_light_base(
                        &format!("{}_{}", self.prefix, role),
                        name,
                        self.target + *offset * self.scale,
                        self.target,
                    ),
                    kind: ScenarioObjectKind::Light(LightConfig::Directional {
                        illuminance: *illuminance,
                        color: Color::Srgba(*color),
                        shadows: *shadows,
                        // The base rotation already aims it; `aim` is for
                        // hand-authored RON, where a quaternion is unwritable.
                        aim: None,
                    }),
                },
            )
            .collect()
    }

    /// The same three lights as `OnStart` spawn actions, for the scenes that
    /// assemble an action list rather than an object list.
    pub fn actions(&self) -> Vec<EventActionConfig> {
        self.objects()
            .into_iter()
            .map(EventActionConfig::SpawnScenarioObject)
            .collect()
    }
}

/// The light scenario object. `render` gates the actual Bevy light component, so
/// a headless tool spawns the posed entity without lighting anything.
pub struct LightPlugin {
    /// Whether to insert the real light component (false for headless tools).
    pub render: bool,
}

impl Plugin for LightPlugin {
    fn build(&self, app: &mut App) {
        trace!("LightPlugin: build");

        if self.render {
            app.add_systems(
                PostUpdate,
                insert_lights.before(SimulationLightSystems::UpdateDirectionalLightCascades),
            );
        }
    }
}

/// Insert the Bevy light each new [`LightMarker`] names, and apply `aim` when
/// authored.
///
/// A SCHEDULED system, ordered before bevy's cascade build, rather than the
/// `On<Add<LightMarker>>` observer this used to be. An observer's insert is a
/// command, and where in the frame that command lands is wherever the
/// scenario's spawn queue happens to drain: in `first_shift_map` it landed
/// inside `PostUpdate` PAST `build_directional_light_cascades` but ahead of the
/// visibility pass, so on the frame the rig's key light appeared it reached the
/// renderer visible with an empty `Cascades` map. `prepare_lights` unwraps that
/// map per view (bevy_pbr-0.19 `render/light.rs:1831`), so the render schedule
/// panicked, the process wedged, and the probe supervisor killed the run at its
/// timeout.
///
/// The ordering IS the fix: the edge into the cascade build forces the sync
/// point that applies this insert, so a light is in the world before the
/// cascades it needs are built. A light spawned later in `PostUpdate` than this
/// runs simply has no light component yet - nothing to extract - and gets one
/// ahead of the next frame's cascade build.
fn insert_lights(
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    lights: Query<(Entity, &ScenarioLightConfig, &Transform), Added<LightMarker>>,
) {
    for (entity, config, transform) in &lights {
        match &**config {
            LightConfig::Directional {
                illuminance,
                color,
                shadows,
                aim,
            } => {
                // Engine boundary: the transform this re-aims is Bevy's, so the
                // authored target crosses into world units to be looked at.
                let aimed = aim.map(|target| {
                    Transform::from_translation(transform.translation)
                        .looking_at(target.to_engine(), Vec3::Y)
                });
                let mut entity_commands = commands.entity(entity);
                entity_commands.insert(DirectionalLight {
                    illuminance: *illuminance,
                    color: *color,
                    shadow_maps_enabled: *shadows,
                    ..default()
                });
                if let Some(aimed) = aimed {
                    entity_commands.insert(aimed);
                }
            }
            LightConfig::Point {
                intensity,
                range,
                radius,
                model,
                color,
                shadows,
            } => {
                // Engine boundary: Bevy's falloff and source radius are world
                // units.
                let light = PointLight {
                    intensity: *intensity,
                    range: range.to_engine(),
                    radius: radius.to_engine(),
                    color: *color,
                    shadow_maps_enabled: *shadows,
                    ..default()
                };
                let Some(model) = model else {
                    commands.entity(entity).insert(light);
                    continue;
                };
                commands.entity(entity).insert(children![
                    (
                        Name::new("LampModel"),
                        Transform::IDENTITY,
                        WorldAssetRoot(model.resolve(&asset_server)),
                    ),
                    (
                        Name::new("LampLight"),
                        Transform::from_translation(Vec3::Y * LAMP_LIGHT_OUT.to_engine()),
                        light,
                    )
                ]);
            }
        }
    }
}
