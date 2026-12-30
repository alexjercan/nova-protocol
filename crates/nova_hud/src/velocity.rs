//! The directional-HUD widget family around the ship: a see-through
//! sphere with streaks that run together at the point a world vector goes
//! through. Two sources ship today - the original velocity readout (blue) and
//! the gravity indicator (yellow, pointing down the dominant well's pull,
//! hidden in flat space).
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
        velocity_hud, VelocityHudConfig, VelocityHudMarker, VelocityHudPalette, VelocityHudPlugin,
        VelocityHudSource, VelocityHudTargetEntity,
    };
}

/// What the widget's vector means - which world quantity feeds the
/// direction and the strength of the streaks.
#[derive(Component, Debug, Clone, Copy, PartialEq, Eq, Default, Reflect)]
pub enum VelocityHudSource {
    /// The target's linear velocity (the original readout).
    #[default]
    Velocity,
    /// The pull of the target's dominant gravity well; the widget hides
    /// itself in flat space.
    Gravity,
}

/// The widget's color, so the two sources never read as one quantity. The
/// shader takes the streaks and the pole from it toward white.
#[derive(Component, Debug, Clone, Copy, PartialEq, Deref, Reflect)]
pub struct VelocityHudPalette(pub Color);

impl Default for VelocityHudPalette {
    fn default() -> Self {
        Self(Color::srgba(0.10, 0.62, 1.0, 0.92))
    }
}

impl VelocityHudPalette {
    /// Gravity yellow: same shader, different
    /// color, so pull and velocity never read as the same thing.
    pub const GRAVITY: Self = Self(Color::srgba(1.0, 0.84, 0.14, 0.88));

    /// The velocity widget while the autopilot flies: the flight
    /// computer's nav-cyan family (NAV_CYAN's rgb), so an engaged ship
    /// reads as computer-flown from the sphere alone.
    pub const ENGAGED: Self = Self(Color::srgba(0.3, 0.9, 1.0, 0.92));

    /// The velocity widget while the pilot holds RCS fine-adjust (SHIFT): a
    /// violet distinct from manual blue, autopilot cyan, and gravity yellow, so
    /// "I am nudging by hand under the cap" reads from the sphere alone.
    pub const RCS_ACTIVE: Self = Self(Color::srgba(0.72, 0.45, 1.0, 0.92));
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

/// Marker for a directional-HUD widget root; spawned by [`velocity_hud`],
/// carries the widget's config components and is what the drive systems query.
#[derive(Component, Debug, Clone, Reflect)]
pub struct VelocityHudMarker;

/// Marker for the widget's shaded-sphere child, inserted by the
/// [`VelocityHudMarker`] add observer.
#[derive(Component, Debug, Clone, Reflect)]
pub struct VelocityHudSphereMarker;

/// Spawn-time settings for a [`velocity_hud`] widget: orbit radius, the
/// target entity it reads, and the source quantity + palette. Not a component -
/// consumed by [`velocity_hud`] into the widget's components.
#[derive(Clone, Debug)]
pub struct VelocityHudConfig {
    /// Radius of the sphere around the target.
    pub radius: f32,
    /// The entity whose velocity (or gravity pull) the widget reads.
    pub target: Entity,
    /// Which quantity the widget visualizes (linear velocity or gravity pull).
    pub source: VelocityHudSource,
    /// Colour of the sphere and its streaks.
    pub palette: VelocityHudPalette,
}

impl Default for VelocityHudConfig {
    fn default() -> Self {
        Self {
            radius: 5.0,
            target: Entity::PLACEHOLDER,
            source: VelocityHudSource::default(),
            palette: VelocityHudPalette::default(),
        }
    }
}

/// Builds the velocity-sphere widget bundle: a sphere with streaks
/// driven by the target's velocity (or gravity pull).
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

/// Drives the directional-HUD widget family (velocity readout + gravity
/// indicator): orbit, streak strength, and control-state palette.
/// Adds the streaks material plugin, inits [`GravitySettings`],
/// registers the source/palette types, adds the sphere child
/// observer, and runs `update_velocity_hud_input`, `sync_orbit_state`,
/// `sync_velocity_palette` and `drive_streaks` in Update
/// within [`super::NovaHudSystems`].
#[derive(Default)]
pub struct VelocityHudPlugin;

impl Plugin for VelocityHudPlugin {
    fn build(&self, app: &mut App) {
        trace!("VelocityHudPlugin: build");

        app.add_plugins(MaterialPlugin::<
            ExtendedMaterial<StandardMaterial, VelocityStreaksMaterial>,
        >::default());

        // The gravity variant reads the gravity tunables; init here too
        // so the widget stands alone (idempotent with NovaGravityPlugin).
        app.init_resource::<GravitySettings>();
        app.register_type::<VelocityHudSource>();
        app.register_type::<VelocityHudPalette>();

        app.add_observer(insert_velocity_hud_sphere_system);

        app.add_systems(
            Update,
            (
                update_velocity_hud_input,
                sync_orbit_state.after(super::hull_shell::sync_shell_radii),
                sync_velocity_palette,
                drive_streaks,
            )
                .in_set(super::NovaHudSystems),
        );
    }
}

/// How fast the light pulses run along the streaks, radians per second.
fn streak_pulse_rate(magnitude: f32) -> f32 {
    2.0_f32.lerp(8.5, magnitude.clamp(0.0, 1.0))
}

/// The turn of the sphere that puts its streak pole (`-Z`) on `dir`.
///
/// Every such turn swings the streaks round fast near one direction. The arc
/// starts at a skewed one, so that this direction is not a world axis, where
/// ships often fly.
fn streak_rotation(dir: Vec3) -> Quat {
    let skewed = Vec3::new(0.48, 0.60, -0.64);
    Quat::from_rotation_arc(skewed, dir) * Quat::from_rotation_arc(Vec3::NEG_Z, skewed)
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
        transform.rotation = streak_rotation(dir);
    }
}

/// Write the strength of each widget into its streaks and move the pulses on.
fn drive_streaks(
    time: Res<Time>,
    gravity_settings: Res<GravitySettings>,
    q_target: Query<&LinearVelocity>,
    q_ship: Query<(&Position, Option<&DominantWell>)>,
    q_wells: Query<(&Position, &GravityWell)>,
    q_hud: Query<(Entity, &VelocityHudSource, &VelocityHudTargetEntity), With<VelocityHudMarker>>,
    q_render: Query<(
        &MeshMaterial3d<ExtendedMaterial<StandardMaterial, VelocityStreaksMaterial>>,
        &ChildOf,
    )>,
    mut materials: ResMut<Assets<ExtendedMaterial<StandardMaterial, VelocityStreaksMaterial>>>,
) {
    for (material, &ChildOf(parent)) in &q_render {
        let Ok((_, &source, target)) = q_hud.get(parent) else {
            error!(
                "drive_streaks: parent entity {:?} not found in q_hud",
                parent
            );
            continue;
        };

        let magnitude = match source {
            VelocityHudSource::Velocity => {
                let Ok(velocity) = q_target.get(**target) else {
                    error!("drive_streaks: entity {:?} not found in q_target", target);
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
            error!("drive_streaks: material for entity {:?} not found", parent);
            continue;
        };

        let streaks = &mut material.extension;
        streaks.magnitude = magnitude;
        streaks.pulse_phase = (streaks.pulse_phase
            + streak_pulse_rate(magnitude) * time.delta_secs())
            % std::f32::consts::TAU;
    }
}

/// Tint the velocity widget by who is flying: nav-cyan while the
/// target's [`Autopilot`] is engaged, the default blue in manual.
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
    q_sphere: Query<
        &MeshMaterial3d<ExtendedMaterial<StandardMaterial, VelocityStreaksMaterial>>,
        With<VelocityHudSphereMarker>,
    >,
    mut sphere_materials: ResMut<
        Assets<ExtendedMaterial<StandardMaterial, VelocityStreaksMaterial>>,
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
            if let Ok(material) = q_sphere.get(child) {
                if let Some(mut material) = sphere_materials.get_mut(&**material) {
                    material.base.base_color = *desired;
                }
            }
        }
    }
}

fn insert_velocity_hud_sphere_system(
    add: On<Add<VelocityHudMarker>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut streak_materials: ResMut<
        Assets<ExtendedMaterial<StandardMaterial, VelocityStreaksMaterial>>,
    >,
    q_hud: Query<(&DirectionalSphereOrbit, &VelocityHudPalette), With<VelocityHudMarker>>,
) {
    let entity = add.entity;
    trace!("insert_velocity_hud_sphere_system: entity {:?}", entity);

    let Ok((orbit, palette)) = q_hud.get(entity) else {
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
        MeshMaterial3d(streak_materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: **palette,
                perceptual_roughness: 1.0,
                metallic: 0.0,
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                ..default()
            },
            extension: VelocityStreaksMaterial::default(),
        })),
    ));
}

/// Material extension for the sphere: streaks that run together at the pole the
/// widget's vector goes through, longer and brighter with its strength.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub struct VelocityStreaksMaterial {
    /// Strength of the vector; the shader clamps it to `0.0..=1.0`.
    #[uniform(100)]
    pub magnitude: f32,
    /// Where the light pulses stand on the streaks, radians.
    #[uniform(100)]
    pub pulse_phase: f32,
    #[cfg(target_arch = "wasm32")]
    #[uniform(100)]
    _webgl2_padding_16b1: u32,
    #[cfg(target_arch = "wasm32")]
    #[uniform(100)]
    _webgl2_padding_16b2: u32,
}

impl MaterialExtension for VelocityStreaksMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/velocity_streaks.wesl".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The streaks have a roll that the eye can see. A ship that flies along a
    /// world axis with a little drift must not make them spin.
    #[test]
    fn the_streaks_hold_still_along_every_world_axis() {
        for axis in [
            Vec3::X,
            Vec3::NEG_X,
            Vec3::Y,
            Vec3::NEG_Y,
            Vec3::Z,
            Vec3::NEG_Z,
        ] {
            let straight = streak_rotation(axis);
            assert!((straight * Vec3::NEG_Z).distance(axis) < 1e-3, "{axis}");
            for side in [
                axis.any_orthonormal_vector(),
                -axis.any_orthonormal_vector(),
            ] {
                let drifted = streak_rotation((axis + side * 0.01).normalize());
                let turn = straight.angle_between(drifted);
                assert!(turn < 0.1, "{axis} turns the streaks by {turn} rad");
            }
        }
    }
}
