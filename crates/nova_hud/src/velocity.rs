//! The directional-HUD widget family around the ship: an orbiting cone +
//! shaded sphere driven by a world vector. Two sources ship today - the
//! original velocity readout (white/blue) and the gravity indicator
//! (yellow, pointing down the dominant well's pull, hidden in flat
//! space).
//! The module keeps its historical name to avoid churn; a rename to
//! direction_hud is fair game in a cleanup pass.

use avian3d::prelude::*;
use bevy::{
    light::NotShadowCaster,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use nova_gameplay::{
    gravity::prelude::*, mesh::prelude::TriangleMeshBuilder, transform::prelude::*,
};
use nova_ship::{flight::prelude::*, prelude::live_structure_anchor};
/// The `velocity_hud` spawner, its config, palette and source components, and `VelocityHudPlugin`.
pub mod prelude {
    pub use super::{
        velocity_hud, VelocityHudConfig, VelocityHudIndicatorMarker, VelocityHudMarker,
        VelocityHudPalette, VelocityHudPlugin, VelocityHudSource, VelocityHudTargetEntity,
    };
}

/// What the widget's vector means - which world quantity feeds the cone
/// direction and the sphere shading.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Reflect)]
pub enum VelocityHudSource {
    /// The target's linear velocity (the original readout).
    #[default]
    Velocity,
    /// The pull of the target's dominant gravity well; the widget hides
    /// itself in flat space.
    Gravity,
}

/// The widget's colors, so the two sources never read as one quantity.
#[derive(Component, Debug, Clone, Copy, PartialEq, Reflect)]
pub struct VelocityHudPalette {
    /// The orbiting cone.
    pub indicator: Color,
    /// The shaded sphere's base tint.
    pub sphere: Color,
}

impl Default for VelocityHudPalette {
    fn default() -> Self {
        // The original velocity colors.
        Self {
            indicator: Color::srgba(1.0, 1.0, 1.0, 1.0),
            sphere: Color::srgba(0.0, 0.5, 1.0, 0.2),
        }
    }
}

impl VelocityHudPalette {
    /// Gravity yellow: same shader, different
    /// color, so pull and velocity never read as the same thing.
    pub const GRAVITY: Self = Self {
        indicator: Color::srgba(1.0, 0.9, 0.2, 1.0),
        sphere: Color::srgba(1.0, 0.8, 0.1, 0.15),
    };

    /// The velocity widget while the autopilot flies: the flight
    /// computer's nav-cyan family (NAV_CYAN's rgb), so an engaged ship
    /// reads as computer-flown from the sphere alone. Values are a starting
    /// point for the by-eye pass.
    pub const ENGAGED: Self = Self {
        indicator: Color::srgba(0.3, 0.9, 1.0, 1.0),
        sphere: Color::srgba(0.3, 0.9, 1.0, 0.2),
    };

    /// The velocity widget while the pilot holds RCS fine-adjust (SHIFT): a
    /// violet distinct from manual blue, autopilot cyan, and gravity yellow, so
    /// "I am nudging by hand under the cap" reads from the sphere alone.
    /// Starting values for the by-eye pass.
    pub const RCS_ACTIVE: Self = Self {
        indicator: Color::srgba(0.72, 0.45, 1.0, 1.0),
        sphere: Color::srgba(0.72, 0.45, 1.0, 0.2),
    };
}

/// The palette the velocity widget should wear right now. Pure so the
/// rcs/engaged/manual decision is unit-testable apart from the material
/// plumbing. RCS fine-adjust (the pilot's SHIFT modal) wins over an engaged
/// autopilot. Entering RCS disengages the autopilot, so the two meet only on a
/// MATCH engaged by the Shift + X chord while Shift is still held.
pub(crate) fn desired_velocity_palette(engaged: bool, rcs_active: bool) -> VelocityHudPalette {
    if rcs_active {
        VelocityHudPalette::RCS_ACTIVE
    } else if engaged {
        VelocityHudPalette::ENGAGED
    } else {
        VelocityHudPalette::default()
    }
}

/// Marker for a directional-HUD widget root (the orbiting cone + shaded
/// sphere); spawned by [`velocity_hud`], carries the widget's config
/// components and is what the drive systems query.
#[derive(Component, Debug, Clone, Reflect)]
pub struct VelocityHudMarker;

/// Marker for the widget's orbiting cone child (the direction indicator),
/// inserted by the [`VelocityHudMarker`] add observer.
#[derive(Component, Debug, Clone, Reflect)]
pub struct VelocityHudIndicatorMarker;

/// Marker for the widget's shaded-sphere child, inserted by the
/// [`VelocityHudMarker`] add observer.
#[derive(Component, Debug, Clone, Reflect)]
pub struct VelocityHudSphereMarker;

/// Spawn-time settings for a [`velocity_hud`] widget: orbit radius, sphere
/// shading sharpness, the target entity it reads, and the source quantity +
/// palette. Not a component - consumed by [`velocity_hud`] into the widget's
/// components.
#[derive(Clone, Debug)]
pub struct VelocityHudConfig {
    /// Orbit radius of the direction cone around the sphere.
    pub radius: f32,
    /// Sphere shading sharpness.
    pub sharpness: f32,
    /// The entity whose velocity (or gravity pull) the widget reads.
    pub target: Entity,
    /// Which quantity the widget visualizes (linear velocity or gravity pull).
    pub source: VelocityHudSource,
    /// Colour palette used for the cone and sphere.
    pub palette: VelocityHudPalette,
}

impl Default for VelocityHudConfig {
    fn default() -> Self {
        Self {
            radius: 5.0,
            sharpness: 10.0,
            target: Entity::PLACEHOLDER,
            source: VelocityHudSource::default(),
            palette: VelocityHudPalette::default(),
        }
    }
}

/// Builds the velocity-sphere widget bundle: an orbiting direction cone and
/// shaded sphere driven by the target's velocity (or gravity pull).
pub fn velocity_hud(config: VelocityHudConfig) -> impl Bundle {
    trace!("velocity_hud: config {:?}", config);

    // The gravity variant starts hidden until the feeder proves the ship
    // is in a well, so a spawn in flat space never flashes the widget.
    // The velocity variant spawns `Inherited`, as the HUD's visibility pass
    // writes on a shown root: `Visible` would read so until the next pause
    // change.
    let visibility = match config.source {
        VelocityHudSource::Velocity => Visibility::Inherited,
        VelocityHudSource::Gravity => Visibility::Hidden,
    };

    (
        Name::new("VelocityHUD"),
        VelocityHudMarker,
        VelocityHudTargetEntity(config.target),
        VelocityHudSharpness(config.sharpness),
        config.source,
        config.palette,
        DirectionalSphereOrbit {
            radius: config.radius,
            ..default()
        },
        Transform::default(),
        visibility,
    )
}

/// The world entity a [`VelocityHudMarker`] widget reads its vector from
/// (velocity or gravity); set from [`VelocityHudConfig::target`] at spawn.
#[derive(Component, Debug, Clone, Deref, DerefMut, Reflect)]
pub struct VelocityHudTargetEntity(Entity);

impl VelocityHudTargetEntity {
    /// The widget reads `target`. For a caller assembling a widget's parts by
    /// hand - the shell tests - rather than going through [`velocity_hud`].
    pub fn new(target: Entity) -> Self {
        Self(target)
    }
}

/// The shaded sphere's edge sharpness (higher = tighter terminator), carried
/// from [`VelocityHudConfig::sharpness`] into the sphere material at spawn.
#[derive(Component, Debug, Clone, Deref, DerefMut, Reflect)]
pub struct VelocityHudSharpness(pub f32);

/// Drives the directional-HUD widget family (velocity readout + gravity
/// indicator): orbit, shader magnitude, and control-state palette.
/// Adds the two extended-material plugins, inits [`GravitySettings`],
/// registers the source/palette types, adds the indicator/sphere child
/// observers, and runs `update_velocity_hud_input`, `sync_orbit_state`,
/// `sync_velocity_palette` and `direction_shader_update_system` in Update
/// within [`super::NovaHudSystems`].
#[derive(Default)]
pub struct VelocityHudPlugin;

impl Plugin for VelocityHudPlugin {
    fn build(&self, app: &mut App) {
        trace!("VelocityHudPlugin: build");

        app.add_plugins(MaterialPlugin::<
            ExtendedMaterial<StandardMaterial, DirectionMagnitudeMaterial>,
        >::default());
        app.add_plugins(MaterialPlugin::<
            ExtendedMaterial<StandardMaterial, DirectionSphereMaterial>,
        >::default());

        // The gravity variant reads the gravity tunables; init here too
        // so the widget stands alone (idempotent with NovaGravityPlugin).
        app.init_resource::<GravitySettings>();
        app.register_type::<VelocityHudSource>();
        app.register_type::<VelocityHudPalette>();

        app.add_observer(insert_velocity_hud_indicator_system);
        app.add_observer(insert_velocity_hud_sphere_system);

        app.add_systems(
            Update,
            (
                update_velocity_hud_input,
                sync_orbit_state.after(super::hull_shell::sync_shell_radii),
                sync_velocity_palette,
                direction_shader_update_system,
            )
                .in_set(super::NovaHudSystems),
        );
    }
}

/// The gravity indicator's shader magnitude: the felt pull normalized by
/// the strength cap, so a surface-strength well reads full scale. Pure
/// for unit testing.
pub(crate) fn gravity_indicator_magnitude(accel: f32, max_surface_gravity: f32) -> f32 {
    (accel / max_surface_gravity.max(1e-3)).clamp(0.0, 1.0)
}

/// The widget's world vector for this frame: the source quantity's
/// direction, plus whether the widget should show at all (the gravity
/// variant hides in flat space).
fn source_vector(
    source: VelocityHudSource,
    target: Entity,
    q_velocity: &Query<&LinearVelocity>,
    q_ship: &Query<(&Position, Option<&DominantWell>)>,
    q_wells: &Query<&Position, With<GravityWell>>,
) -> Option<Vec3> {
    match source {
        VelocityHudSource::Velocity => q_velocity
            .get(target)
            .ok()
            .map(|velocity| velocity.normalize_or_zero()),
        VelocityHudSource::Gravity => {
            let (position, dominant) = q_ship.get(target).ok()?;
            let well_position = q_wells.get(**dominant?).ok()?;
            (**well_position - **position).try_normalize()
        }
    }
}

pub(crate) fn update_velocity_hud_input(
    mut q_hud: Query<
        (
            &mut DirectionalSphereOrbitInput,
            &mut Visibility,
            &VelocityHudSource,
            &VelocityHudTargetEntity,
        ),
        With<VelocityHudMarker>,
    >,
    q_velocity: Query<&LinearVelocity>,
    q_ship: Query<(&Position, Option<&DominantWell>)>,
    q_wells: Query<&Position, With<GravityWell>>,
) {
    for (mut hud_input, mut visibility, &source, target) in q_hud.iter_mut() {
        match source_vector(source, **target, &q_velocity, &q_ship, &q_wells) {
            Some(dir) => {
                **hud_input = dir;
                // Only the gravity variant toggles itself; the velocity
                // readout is always on and never wrote Visibility before.
                if source == VelocityHudSource::Gravity && *visibility != Visibility::Inherited {
                    *visibility = Visibility::Inherited;
                }
            }
            None if source == VelocityHudSource::Gravity => {
                if *visibility != Visibility::Hidden {
                    *visibility = Visibility::Hidden;
                }
            }
            None => error!(
                "update_velocity_hud_input: entity {:?} not found in q_velocity",
                target
            ),
        }
    }
}

/// Park the widget on its target's LIVE CENTRE OF MASS, a radius out along the
/// direction it reads.
///
/// The centre is the centre of mass, not the root translation. The root origin
/// is only where a ship's first sections were built, and asymmetric
/// construction or a lost section moves the hull off it - a shell centred there
/// would leave the far end of the hull outside the sphere that promises to
/// contain it. The offset is taken from the orbit's CURRENT radius, set
/// earlier this frame by the shell, and the direction from the orbit's state
/// rather than from its output, because the output is last frame's point at
/// last frame's radius: a shell that just resized would otherwise sit
/// off-centre by the difference for a frame, which is the one frame it had to
/// be right for. A shell measured for the first time had a radius of zero
/// then, so its output gives no direction at all; on a Load's apply frame
/// that drew the widget unturned, where the saved world drew it turned.
fn sync_orbit_state(
    mut q_orbit: Query<
        (
            &mut Transform,
            &DirectionalSphereOrbit,
            &DirectionalSphereOrbitState,
            &VelocityHudTargetEntity,
        ),
        (
            Or<(
                Changed<DirectionalSphereOrbitState>,
                Changed<DirectionalSphereOrbit>,
            )>,
            With<VelocityHudMarker>,
        ),
    >,
    q_target: Query<(&Transform, Option<&ComputedCenterOfMass>), Without<VelocityHudMarker>>,
) {
    for (mut transform, orbit, state, target) in &mut q_orbit {
        let Ok((target_transform, center_of_mass)) = q_target.get(**target) else {
            error!(
                "sync_orbit_state: entity {:?} not found in q_target",
                target
            );
            continue;
        };

        let origin = live_structure_anchor(target_transform, center_of_mass);
        let dir = state.direction();
        transform.translation = origin + dir * orbit.radius;
        transform.rotation = Quat::from_rotation_arc(Vec3::NEG_Z, dir);
    }
}

fn direction_shader_update_system(
    gravity_settings: Res<GravitySettings>,
    q_target: Query<&LinearVelocity>,
    q_ship: Query<(&Position, Option<&DominantWell>)>,
    q_wells: Query<(&Position, &GravityWell)>,
    q_hud: Query<(Entity, &VelocityHudSource, &VelocityHudTargetEntity), With<VelocityHudMarker>>,
    q_render: Query<(
        &MeshMaterial3d<ExtendedMaterial<StandardMaterial, DirectionMagnitudeMaterial>>,
        &ChildOf,
    )>,
    mut materials: ResMut<Assets<ExtendedMaterial<StandardMaterial, DirectionMagnitudeMaterial>>>,
) {
    for (material, &ChildOf(parent)) in &q_render {
        let Ok((_, &source, target)) = q_hud.get(parent) else {
            error!(
                "direction_shader_update_system: parent entity {:?} not found in q_hud",
                parent
            );
            continue;
        };

        let magnitude = match source {
            VelocityHudSource::Velocity => {
                let Ok(velocity) = q_target.get(**target) else {
                    error!(
                        "direction_shader_update_system: entity {:?} not found in q_target",
                        target
                    );
                    continue;
                };
                velocity.length() / 100.0
            }
            VelocityHudSource::Gravity => {
                // The felt pull at the ship, normalized by the cap. A
                // hidden widget (flat space) keeps its last value; the
                // root Visibility already hides it.
                let felt = q_ship.get(**target).ok().and_then(|(position, dominant)| {
                    let (well_position, well) = q_wells.get(**dominant?).ok()?;
                    let r = position.distance(**well_position);
                    Some(well_accel(
                        well.mu,
                        r,
                        well.body_radius,
                        well.soi_radius,
                        gravity_settings.fade_fraction,
                        gravity_settings.surface_margin,
                    ))
                });
                match felt {
                    Some(accel) => {
                        gravity_indicator_magnitude(accel, gravity_settings.max_surface_gravity)
                    }
                    None => continue,
                }
            }
        };

        let Some(mut material) = materials.get_mut(&**material) else {
            error!(
                "direction_shader_update_system: material for entity {:?} not found",
                parent
            );
            continue;
        };

        material.extension.magnitude_input = magnitude;
    }
}

/// Tint the velocity widget by who is flying: nav-cyan while the
/// target's [`Autopilot`] is engaged, the default white/blue in manual.
/// The palette component is the seam - materials are only touched on a
/// state flip (a per-frame write would re-upload the assets), and the
/// spawn-time palette converges on the first run, so a ship that spawns
/// already engaged wears the right colors from frame one. Gravity-source
/// widgets report the world, not control, and are never tinted.
fn sync_velocity_palette(
    q_autopilot: Query<(), With<Autopilot>>,
    q_rcs: Query<(), With<RcsActive>>,
    mut q_hud: Query<
        (
            &mut VelocityHudPalette,
            &VelocityHudSource,
            &VelocityHudTargetEntity,
            Option<&Children>,
        ),
        With<VelocityHudMarker>,
    >,
    q_indicator: Query<
        &MeshMaterial3d<ExtendedMaterial<StandardMaterial, DirectionMagnitudeMaterial>>,
        With<VelocityHudIndicatorMarker>,
    >,
    q_sphere: Query<
        &MeshMaterial3d<ExtendedMaterial<StandardMaterial, DirectionSphereMaterial>>,
        With<VelocityHudSphereMarker>,
    >,
    mut indicator_materials: ResMut<
        Assets<ExtendedMaterial<StandardMaterial, DirectionMagnitudeMaterial>>,
    >,
    mut sphere_materials: ResMut<
        Assets<ExtendedMaterial<StandardMaterial, DirectionSphereMaterial>>,
    >,
) {
    for (mut palette, &source, target, children) in &mut q_hud {
        if source != VelocityHudSource::Velocity {
            continue;
        }
        let desired = desired_velocity_palette(
            q_autopilot.get(**target).is_ok(),
            q_rcs.get(**target).is_ok(),
        );
        if *palette == desired {
            continue;
        }
        *palette = desired;
        for &child in children.into_iter().flatten() {
            if let Ok(material) = q_indicator.get(child) {
                if let Some(mut material) = indicator_materials.get_mut(&**material) {
                    material.base.base_color = desired.indicator;
                }
            }
            if let Ok(material) = q_sphere.get(child) {
                if let Some(mut material) = sphere_materials.get_mut(&**material) {
                    material.base.base_color = desired.sphere;
                }
            }
        }
    }
}

fn insert_velocity_hud_indicator_system(
    add: On<Add<VelocityHudMarker>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut direction_materials: ResMut<
        Assets<ExtendedMaterial<StandardMaterial, DirectionMagnitudeMaterial>>,
    >,
    q_hud: Query<&VelocityHudPalette, With<VelocityHudMarker>>,
) {
    let entity = add.entity;
    trace!("insert_velocity_hud_indicator_system: entity {:?}", entity);

    let palette = q_hud.get(entity).copied().unwrap_or_default();
    commands.entity(entity).with_child((
        Name::new("VelocityHUD Indicator"),
        VelocityHudIndicatorMarker,
        Transform::from_rotation(Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2)),
        Mesh3d(meshes.add(Cone::new(0.2, 0.1))),
        NotShadowCaster,
        MeshMaterial3d(
            direction_materials.add(ExtendedMaterial {
                base: StandardMaterial {
                    base_color: palette.indicator,
                    perceptual_roughness: 1.0,
                    metallic: 0.0,
                    ..default()
                },
                extension: DirectionMagnitudeMaterial::default()
                    .with_max_height(1.0)
                    .with_radius(0.2),
            }),
        ),
    ));
}

/// Material extension for the orbiting direction cone: stretches it along the
/// velocity axis by the current magnitude.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub struct DirectionMagnitudeMaterial {
    /// The magnitude (speed) that drives the cone's stretch.
    #[uniform(100)]
    pub magnitude_input: f32,
    /// Base radius of the cone.
    #[uniform(100)]
    pub radius: f32,
    /// Maximum stretched height the cone reaches at full magnitude.
    #[uniform(100)]
    pub max_height: f32,
    #[cfg(target_arch = "wasm32")]
    #[uniform(100)]
    _webgl2_padding_16b: u32,
}

impl DirectionMagnitudeMaterial {
    /// Sets the cone base radius (builder style).
    pub fn with_radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Sets the cone's maximum stretched height (builder style).
    pub fn with_max_height(mut self, height: f32) -> Self {
        self.max_height = height;
        self
    }
}

impl MaterialExtension for DirectionMagnitudeMaterial {
    fn vertex_shader() -> ShaderRef {
        "shaders/directional_magnitude.wesl".into()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/directional_magnitude.wesl".into()
    }
}

fn insert_velocity_hud_sphere_system(
    add: On<Add<VelocityHudMarker>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut direction_materials: ResMut<
        Assets<ExtendedMaterial<StandardMaterial, DirectionSphereMaterial>>,
    >,
    q_hud: Query<
        (
            &DirectionalSphereOrbit,
            &VelocityHudSharpness,
            &VelocityHudPalette,
        ),
        With<VelocityHudMarker>,
    >,
) {
    let entity = add.entity;
    trace!("insert_velocity_hud_sphere_system: entity {:?}", entity);

    let Ok((orbit, sharpness, palette)) = q_hud.get(entity) else {
        error!(
            "insert_velocity_hud_sphere_system: entity {:?} not found in q_hud",
            entity
        );
        return;
    };

    let radius = orbit.radius;
    let mesh = TriangleMeshBuilder::new_octahedron(6).build();

    commands.entity(entity).with_child((
        Name::new("VelocityHUD Sphere"),
        VelocityHudSphereMarker,
        Transform::from_translation(Vec3::new(0.0, 0.0, radius)).with_scale(Vec3::splat(radius)),
        Mesh3d(meshes.add(mesh)),
        NotShadowCaster,
        MeshMaterial3d(
            direction_materials.add(ExtendedMaterial {
                base: StandardMaterial {
                    base_color: palette.sphere,
                    perceptual_roughness: 1.0,
                    metallic: 0.0,
                    alpha_mode: AlphaMode::Blend,
                    double_sided: true,
                    cull_mode: None,
                    ..default()
                },
                extension: DirectionSphereMaterial::default()
                    .with_radius(radius)
                    .with_sharpness(**sharpness),
            }),
        ),
    ));
}

/// Material extension for the shaded velocity sphere: shades it by direction
/// with a configurable sharpness falloff.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub struct DirectionSphereMaterial {
    /// Radius of the sphere.
    #[uniform(100)]
    pub radius: f32,
    /// Directional-shading sharpness (falloff) of the sphere.
    #[uniform(100)]
    pub sharpness: f32,
    #[cfg(target_arch = "wasm32")]
    #[uniform(100)]
    _webgl2_padding_16b1: u32,
    #[cfg(target_arch = "wasm32")]
    #[uniform(100)]
    _webgl2_padding_16b2: u32,
}

impl DirectionSphereMaterial {
    /// Sets the sphere radius (builder style).
    pub fn with_radius(mut self, radius: f32) -> Self {
        self.radius = radius;
        self
    }

    /// Sets the directional-shading sharpness (builder style).
    pub fn with_sharpness(mut self, sharpness: f32) -> Self {
        self.sharpness = sharpness;
        self
    }
}

impl MaterialExtension for DirectionSphereMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/directional_sphere.wesl".into()
    }
}

#[cfg(test)]
mod tests {
    use bevy::ecs::system::RunSystemOnce;

    use super::*;

    #[test]
    fn gravity_indicator_magnitude_normalizes_by_the_cap() {
        assert_eq!(gravity_indicator_magnitude(2.5, 5.0), 0.5);
        assert_eq!(gravity_indicator_magnitude(10.0, 5.0), 1.0, "clamped");
        assert_eq!(gravity_indicator_magnitude(0.0, 5.0), 0.0);
        // A degenerate cap must not divide by zero.
        assert_eq!(gravity_indicator_magnitude(1.0, 0.0), 1.0);
    }

    fn spawn_widget(world: &mut World, target: Entity, source: VelocityHudSource) -> Entity {
        world
            .spawn((
                velocity_hud(VelocityHudConfig {
                    target,
                    source,
                    ..default()
                }),
                // Provided by the bcs orbit plugin in the real app.
                DirectionalSphereOrbitInput(Vec3::ZERO),
            ))
            .id()
    }

    #[test]
    fn gravity_widget_points_down_the_well_and_hides_in_flat_space() {
        let mut world = World::new();
        let gravity = GravitySettings::default();
        let well = world
            .spawn((
                Position(Vec3::ZERO),
                GravityWell::from_mass(1200.0, 20.0, &gravity),
            ))
            .id();
        let ship = world
            .spawn((Position(Vec3::new(50.0, 0.0, 0.0)), DominantWell(well)))
            .id();
        let widget = spawn_widget(&mut world, ship, VelocityHudSource::Gravity);

        // Spawns hidden until the feeder proves the ship is in a well.
        assert_eq!(
            *world.entity(widget).get::<Visibility>().unwrap(),
            Visibility::Hidden
        );

        world.run_system_once(update_velocity_hud_input).unwrap();
        let input = world
            .entity(widget)
            .get::<DirectionalSphereOrbitInput>()
            .unwrap();
        assert!(
            (**input - Vec3::NEG_X).length() < 1e-5,
            "the indicator points down the pull, got {:?}",
            **input
        );
        assert_eq!(
            *world.entity(widget).get::<Visibility>().unwrap(),
            Visibility::Inherited
        );

        // Flat space: the widget hides instead of pointing at nothing.
        world.entity_mut(ship).remove::<DominantWell>();
        world.run_system_once(update_velocity_hud_input).unwrap();
        assert_eq!(
            *world.entity(widget).get::<Visibility>().unwrap(),
            Visibility::Hidden
        );
    }

    fn palette_world() -> World {
        let mut world = World::new();
        world
            .init_resource::<Assets<ExtendedMaterial<StandardMaterial, DirectionMagnitudeMaterial>>>();
        world
            .init_resource::<Assets<ExtendedMaterial<StandardMaterial, DirectionSphereMaterial>>>();
        world
    }

    fn palette_of(world: &World, widget: Entity) -> VelocityHudPalette {
        *world.entity(widget).get::<VelocityHudPalette>().unwrap()
    }

    #[test]
    fn the_widget_meshes_never_cast_a_shadow() {
        // THE BUG this convention came from: the sphere is a real world-space
        // Mesh3d centred a radius AHEAD of the ship and scaled to that radius,
        // so with Bevy's default casting its round shadow lands on the hull and
        // reads as the ship's own shadow. Both children go through the spawn
        // observers, which is where the opt-out has to live.
        let mut world = palette_world();
        world.init_resource::<Assets<Mesh>>();
        world.add_observer(insert_velocity_hud_indicator_system);
        world.add_observer(insert_velocity_hud_sphere_system);
        let ship = world.spawn(LinearVelocity(Vec3::ZERO)).id();
        let widget = spawn_widget(&mut world, ship, VelocityHudSource::Velocity);
        world.flush();

        let children: Vec<Entity> = world
            .entity(widget)
            .get::<Children>()
            .expect("the observers attach the cone and the sphere")
            .iter()
            .collect();
        let meshed: Vec<Entity> = children
            .into_iter()
            .filter(|&child| world.entity(child).contains::<Mesh3d>())
            .collect();
        assert_eq!(meshed.len(), 2, "the cone and the sphere are both meshes");
        for child in meshed {
            assert!(
                world.entity(child).contains::<NotShadowCaster>(),
                "widget mesh {child:?} must not cast a shadow onto the ship"
            );
        }
    }

    #[test]
    fn desired_velocity_palette_picks_by_state() {
        // Manual, autopilot, RCS - and RCS wins over engaged (a MATCH flown
        // with Shift still held).
        assert_eq!(
            desired_velocity_palette(false, false),
            VelocityHudPalette::default()
        );
        assert_eq!(
            desired_velocity_palette(true, false),
            VelocityHudPalette::ENGAGED
        );
        assert_eq!(
            desired_velocity_palette(false, true),
            VelocityHudPalette::RCS_ACTIVE
        );
        assert_eq!(
            desired_velocity_palette(true, true),
            VelocityHudPalette::RCS_ACTIVE
        );
    }

    #[test]
    fn velocity_palette_follows_the_autopilot() {
        let mut world = palette_world();
        // The ship spawns already engaged: the widget must converge on
        // the first run, not wait for a state flip.
        let ship = world
            .spawn((
                LinearVelocity(Vec3::ZERO),
                Autopilot::engage(AutopilotAction::Stop),
            ))
            .id();
        let widget = spawn_widget(&mut world, ship, VelocityHudSource::Velocity);
        assert_eq!(palette_of(&world, widget), VelocityHudPalette::default());

        world.run_system_once(sync_velocity_palette).unwrap();
        assert_eq!(palette_of(&world, widget), VelocityHudPalette::ENGAGED);

        // Disengage: back to the manual white/blue.
        world.entity_mut(ship).remove::<Autopilot>();
        world.run_system_once(sync_velocity_palette).unwrap();
        assert_eq!(palette_of(&world, widget), VelocityHudPalette::default());
    }

    #[test]
    fn velocity_palette_follows_rcs_active() {
        let mut world = palette_world();
        let ship = world.spawn(LinearVelocity(Vec3::ZERO)).id();
        let widget = spawn_widget(&mut world, ship, VelocityHudSource::Velocity);
        assert_eq!(palette_of(&world, widget), VelocityHudPalette::default());

        // Holding RCS: the sphere wears the RCS violet.
        world.entity_mut(ship).insert(RcsActive);
        world.run_system_once(sync_velocity_palette).unwrap();
        assert_eq!(palette_of(&world, widget), VelocityHudPalette::RCS_ACTIVE);

        // Release: back to manual.
        world.entity_mut(ship).remove::<RcsActive>();
        world.run_system_once(sync_velocity_palette).unwrap();
        assert_eq!(palette_of(&world, widget), VelocityHudPalette::default());

        // An engaged autopilot (no RcsActive) still reads ENGAGED, not RCS -
        // so the autopilot driving RcsIntent later shows as computer-flown.
        world
            .entity_mut(ship)
            .insert(Autopilot::engage(AutopilotAction::Stop));
        world.run_system_once(sync_velocity_palette).unwrap();
        assert_eq!(palette_of(&world, widget), VelocityHudPalette::ENGAGED);
    }

    #[test]
    fn engaging_rewrites_the_child_materials() {
        let mut world = palette_world();
        let ship = world.spawn(LinearVelocity(Vec3::ZERO)).id();
        let widget = spawn_widget(&mut world, ship, VelocityHudSource::Velocity);

        // Hand-build the children the On<Add> observers would attach in
        // the real app, with live material assets.
        let indicator_handle = world
            .resource_mut::<Assets<ExtendedMaterial<StandardMaterial, DirectionMagnitudeMaterial>>>(
            )
            .add(ExtendedMaterial {
                base: StandardMaterial {
                    base_color: VelocityHudPalette::default().indicator,
                    ..default()
                },
                extension: DirectionMagnitudeMaterial::default(),
            });
        let sphere_handle = world
            .resource_mut::<Assets<ExtendedMaterial<StandardMaterial, DirectionSphereMaterial>>>()
            .add(ExtendedMaterial {
                base: StandardMaterial {
                    base_color: VelocityHudPalette::default().sphere,
                    ..default()
                },
                extension: DirectionSphereMaterial::default(),
            });
        world.spawn((
            VelocityHudIndicatorMarker,
            MeshMaterial3d(indicator_handle.clone()),
            ChildOf(widget),
        ));
        world.spawn((
            VelocityHudSphereMarker,
            MeshMaterial3d(sphere_handle.clone()),
            ChildOf(widget),
        ));

        world
            .entity_mut(ship)
            .insert(Autopilot::engage(AutopilotAction::Stop));
        world.run_system_once(sync_velocity_palette).unwrap();

        let indicator_color = world
            .resource::<Assets<ExtendedMaterial<StandardMaterial, DirectionMagnitudeMaterial>>>()
            .get(&indicator_handle)
            .unwrap()
            .base
            .base_color;
        assert_eq!(indicator_color, VelocityHudPalette::ENGAGED.indicator);
        let sphere_color = world
            .resource::<Assets<ExtendedMaterial<StandardMaterial, DirectionSphereMaterial>>>()
            .get(&sphere_handle)
            .unwrap()
            .base
            .base_color;
        assert_eq!(sphere_color, VelocityHudPalette::ENGAGED.sphere);
    }

    #[test]
    fn gravity_palette_never_tints() {
        let mut world = palette_world();
        let ship = world
            .spawn((
                LinearVelocity(Vec3::ZERO),
                Autopilot::engage(AutopilotAction::Stop),
            ))
            .id();
        let widget = world
            .spawn((
                velocity_hud(VelocityHudConfig {
                    target: ship,
                    source: VelocityHudSource::Gravity,
                    palette: VelocityHudPalette::GRAVITY,
                    ..default()
                }),
                DirectionalSphereOrbitInput(Vec3::ZERO),
            ))
            .id();

        world.run_system_once(sync_velocity_palette).unwrap();
        assert_eq!(
            palette_of(&world, widget),
            VelocityHudPalette::GRAVITY,
            "the gravity indicator reports the world, not who is flying"
        );
    }

    #[test]
    fn velocity_widget_behavior_is_unchanged() {
        let mut world = World::new();
        let ship = world.spawn(LinearVelocity(Vec3::new(0.0, 0.0, -8.0))).id();
        let widget = spawn_widget(&mut world, ship, VelocityHudSource::Velocity);

        world.run_system_once(update_velocity_hud_input).unwrap();
        let input = world
            .entity(widget)
            .get::<DirectionalSphereOrbitInput>()
            .unwrap();
        assert!((**input - Vec3::NEG_Z).length() < 1e-5);
        assert_eq!(
            *world.entity(widget).get::<Visibility>().unwrap(),
            Visibility::Inherited,
            "the velocity readout never toggles itself"
        );
    }

    /// The widget rides the target's LIVE CENTRE OF MASS, not its root origin,
    /// and the offset comes from the orbit's CURRENT radius and state rather
    /// than from last frame's output - so the sphere child, which sits a radius
    /// back down the same axis, lands exactly on that centre. Last frame's
    /// output here stands at radius zero, as a shell's does on the frame it is
    /// first measured: a Load's apply frame drew that widget unturned.
    #[test]
    fn the_widget_is_centred_on_the_live_centre_of_mass() {
        let mut world = World::new();
        // A hull turned a quarter turn about Y with its mass 2 u forward of its
        // root origin: the rotation is what makes a root-centred widget wrong in
        // a way a translation-only test cannot see.
        let ship = world
            .spawn((
                Transform::from_xyz(10.0, 0.0, 0.0)
                    .with_rotation(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
                ComputedCenterOfMass(Vec3::new(0.0, 0.0, 2.0)),
            ))
            .id();
        let radius = 7.0;
        let widget = world
            .spawn((
                VelocityHudMarker,
                VelocityHudTargetEntity::new(ship),
                Transform::default(),
                DirectionalSphereOrbit {
                    radius,
                    center: Vec3::ZERO,
                    direction: Vec3::NEG_Z,
                    smoothing: 0.0,
                },
                // Straight up.
                DirectionalSphereOrbitState {
                    theta: 0.0,
                    phi: std::f32::consts::FRAC_PI_2,
                },
                DirectionalSphereOrbitOutput(Vec3::ZERO),
            ))
            .id();

        world.run_system_once(sync_orbit_state).unwrap();

        // The quarter turn carries the local (0, 0, 2) mass offset onto +X.
        let center_of_mass = Vec3::new(12.0, 0.0, 0.0);
        let transform = *world.entity(widget).get::<Transform>().unwrap();
        assert!(
            (transform.translation - (center_of_mass + Vec3::Y * radius)).length() < 1e-4,
            "got {:?}",
            transform.translation
        );
        // The contract the shell depends on: the sphere child sits at local
        // (0, 0, radius), and the widget's rotation has to put that point back
        // on the centre of mass.
        let sphere_center = transform.transform_point(Vec3::new(0.0, 0.0, radius));
        assert!(
            (sphere_center - center_of_mass).length() < 1e-4,
            "the sphere must be centred on the hull, got {sphere_center:?}"
        );
    }

    /// A target without a centre of mass - anything that is not a physics body -
    /// keeps the old behaviour of riding its origin.
    #[test]
    fn a_target_without_a_centre_of_mass_rides_its_origin() {
        let mut world = World::new();
        let ship = world.spawn(Transform::from_xyz(0.0, 4.0, 0.0)).id();
        let widget = world
            .spawn((
                VelocityHudMarker,
                VelocityHudTargetEntity::new(ship),
                Transform::default(),
                DirectionalSphereOrbit {
                    radius: 3.0,
                    center: Vec3::ZERO,
                    direction: Vec3::NEG_Z,
                    smoothing: 0.0,
                },
                // Along +X.
                DirectionalSphereOrbitState {
                    theta: std::f32::consts::FRAC_PI_2,
                    phi: 0.0,
                },
            ))
            .id();

        world.run_system_once(sync_orbit_state).unwrap();

        let transform = *world.entity(widget).get::<Transform>().unwrap();
        assert!(
            (transform.translation - Vec3::new(3.0, 4.0, 0.0)).length() < 1e-4,
            "got {:?}",
            transform.translation
        );
    }
}
