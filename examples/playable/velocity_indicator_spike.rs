//! velocity_indicator_spike: interactive 3D shader showcase for 5 cone-free
//! velocity & gravity indicator designs (Ticket #64, todo #207).
//!
//! Renders 5 real clad `base/interceptor` ships on the game skybox under the
//! three-point photo rig with near-field asteroids for contrast testing. Each
//! ship wears one of 5 distinct WGSL/WESL shader concepts on the translucent
//! velocity/gravity sphere shell — zero center cones — communicating both
//! direction and magnitude (0..1):
//!
//! 1. **Chevron Band**     — marching tactical chevron arcs on the leading cap
//! 2. **Holo Gauge**       — discrete segmented polar speedometer gauge
//! 3. **Wake Ripples**     — Fresnel bow-shock rim + flowing slipstream ripples
//! 4. **Radar Reticle**    — concentric tightening bullseye rings + crosshairs
//! 5. **Meridian Streaks** — converging longitudinal speed-lines + pole bloom
//!
//! Interactive controls:
//! - `L` / `0`: 5-design side-by-side lineup (default)
//! - `1`–`5`:   focus a single design up close
//! - `M`:       cycle magnitude preset (Low 20%, Med 55%, High 95%, Animated)
//! - `Up`/`Dn`: adjust magnitude continuously
//! - `P`:       cycle palette (Velocity Blue, Gravity Yellow, Both)
//! - `Space`:   pause/resume animation
//! - `Left`/`Right`, `W`/`S`: orbit camera
//!
//! ```text
//! nix develop --command cargo run --features debug --example velocity_indicator_spike
//! ```
//!
//! Automated comparison capture (`NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`):
//! writes 5 1920x1080 comparison sheets into `NOVA_CAPTURE_DIR`:
//! `velocity-spike-{blue-low,blue-med,blue-high,yellow-high,both-med}.png`.

#[path = "../screenshots/shared/kit.rs"]
mod kit;

use std::sync::Arc;

use avian3d::prelude::{AngularVelocity, LinearVelocity};
use bevy::{
    light::NotShadowCaster,
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use clap::Parser;
use nova_gameplay::mesh::prelude::TriangleMeshBuilder;
use nova_protocol::{
    nova_debug::{
        diagnostics::{self, DiagnosticsPanel, DiagnosticsSystems},
        harness::{force_capture_resolution, hide_dev_overlays, hide_hud, shoot, AutopilotPlugin},
        hud::overlays::DebugOverlays,
    },
    prelude::*,
};

#[derive(Parser)]
#[command(name = "velocity_indicator_spike")]
#[command(version = "1.0.0")]
#[command(about = "Showcase 5 cone-free 3D velocity/gravity indicator shaders")]
struct Cli;

/// One cone-free shader concept in the showcase.
struct DesignSpec {
    index: u32,
    key: &'static str,
    name: &'static str,
    blurb: &'static str,
}

const DESIGNS: [DesignSpec; 5] = [
    DesignSpec {
        index: 0,
        key: "1",
        name: "Chevron Band",
        blurb: "marching directional chevron arcs",
    },
    DesignSpec {
        index: 1,
        key: "2",
        name: "Holo Gauge",
        blurb: "segmented polar HUD gauge",
    },
    DesignSpec {
        index: 2,
        key: "3",
        name: "Wake Ripples",
        blurb: "Fresnel bow-shock & slipstream waves",
    },
    DesignSpec {
        index: 3,
        key: "4",
        name: "Radar Reticle",
        blurb: "concentric tightening target rings",
    },
    DesignSpec {
        index: 4,
        key: "5",
        name: "Meridian Streaks",
        blurb: "converging speed-lines & pole bloom",
    },
];

/// Palette display mode for the showcase.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PaletteModeType {
    VelocityBlue,
    GravityYellow,
    Both,
}

impl PaletteModeType {
    fn next(self) -> Self {
        match self {
            Self::VelocityBlue => Self::GravityYellow,
            Self::GravityYellow => Self::Both,
            Self::Both => Self::VelocityBlue,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::VelocityBlue => "VELOCITY (BLUE)",
            Self::GravityYellow => "GRAVITY (YELLOW)",
            Self::Both => "VELOCITY + GRAVITY",
        }
    }
}

/// Magnitude preset mode.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum MagnitudeModeType {
    Low,
    Medium,
    High,
    Animated,
}

impl MagnitudeModeType {
    fn next(self) -> Self {
        match self {
            Self::Low => Self::Medium,
            Self::Medium => Self::High,
            Self::High => Self::Animated,
            Self::Animated => Self::Low,
        }
    }

    fn preset_value(self) -> Option<f32> {
        match self {
            Self::Low => Some(0.20),
            Self::Medium => Some(0.55),
            Self::High => Some(0.95),
            Self::Animated => None,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Low => "LOW (20%)",
            Self::Medium => "MED (55%)",
            Self::High => "HIGH (95%)",
            Self::Animated => "ANIMATED (0 -> 100%)",
        }
    }
}

/// Showcase state shared between input, shader updates, camera, and HUD.
#[derive(Resource)]
struct ShowcaseState {
    /// `None` = 5-design lineup; `Some(0..5)` = focus on one design.
    focus: Option<usize>,
    palette: PaletteModeType,
    mag_mode: MagnitudeModeType,
    magnitude: f32,
    paused: bool,
    sim_time: f32,
    orbit_yaw: f32,
    orbit_pitch: f32,
}

impl Default for ShowcaseState {
    fn default() -> Self {
        Self {
            focus: None,
            palette: PaletteModeType::VelocityBlue,
            mag_mode: MagnitudeModeType::Animated,
            magnitude: 0.55,
            paused: false,
            sim_time: 0.0,
            orbit_yaw: 0.0,
            orbit_pitch: 0.16,
        }
    }
}

/// Marker on each spawned spike sphere shell.
#[derive(Component, Clone, Copy)]
struct SpikeSphere {
    slot: usize,
    is_gravity: bool,
}

/// Marker on each floating design label node.
#[derive(Component, Clone, Copy)]
struct DesignLabel(usize);

/// Marker on the top showcase banner text.
#[derive(Component)]
struct BannerText;

/// Material extension for all 5 cone-free velocity/gravity sphere shader concepts.
#[derive(Asset, TypePath, AsBindGroup, Debug, Clone, Default)]
pub struct VelocitySpikeMaterial {
    /// Normalized speed or gravity strength (`0.0..=1.0`).
    #[uniform(100)]
    pub magnitude: f32,
    /// Base dome directional falloff exponent.
    #[uniform(100)]
    pub sharpness: f32,
    /// Animation clock in seconds.
    #[uniform(100)]
    pub time: f32,
    /// Active shader design index (`0..=4`).
    #[uniform(100)]
    pub design: u32,
}

impl MaterialExtension for VelocitySpikeMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/velocity_indicator_spike.wesl".into()
    }
}

/// 5 ship positions in meters: top row of 3, bottom row of 2 (centered),
/// giving each ship and its translucent sphere generous screen space at 1080p.
const SLOT_POSITIONS: [Meters3; 5] = [
    Meters3::new(-128.0, 56.0, 0.0),
    Meters3::new(0.0, 56.0, 0.0),
    Meters3::new(128.0, 56.0, 0.0),
    Meters3::new(-68.0, -56.0, 0.0),
    Meters3::new(68.0, -56.0, 0.0),
];

/// Background asteroids behind a couple of slots so indicator contrast reads
/// against both deep dark space and lit faceted rock.
const BACKDROP_ROCKS: [(Meters3, &str, f32); 3] = [
    (Meters3::new(-140.0, 72.0, -240.0), "base/rock", 14.0),
    (Meters3::new(120.0, -40.0, -260.0), "base/rock", 16.0),
    (Meters3::new(-18.0, -10.0, -290.0), "base/rock", 11.0),
];

/// Sphere radius in engine units (1 engine unit = 10 m) around `base/interceptor`,
/// matching production proportions so the sphere clears the hull cleanly.
const VELOCITY_SPHERE_RADIUS: f32 = 4.6;
const GRAVITY_SPHERE_RADIUS: f32 = 4.95;

/// Camera distances in meters.
const LINEUP_CAMERA_DIST: f32 = 420.0;
const FOCUS_CAMERA_DIST: f32 = 135.0;

/// Base colors matching production velocity blue and gravity yellow palettes.
const VELOCITY_BLUE: Color = Color::srgba(0.10, 0.62, 1.0, 0.92);
const GRAVITY_YELLOW: Color = Color::srgba(1.0, 0.84, 0.14, 0.88);

fn slot_ship_id(slot: usize) -> String {
    format!("spike_ship_{slot}")
}

fn main() -> AppExit {
    let _ = Cli::parse();

    let mut app = AppBuilder::new()
        .with_game_plugins(|app: &mut App| {
            app.add_plugins(MaterialPlugin::<
                ExtendedMaterial<StandardMaterial, VelocitySpikeMaterial>,
            >::default());
            app.init_resource::<ShowcaseState>();
            app.add_systems(OnEnter(GameAssetsStates::Loaded), load_showcase_scene);
            app.add_systems(Startup, spawn_showcase_ui);
            app.add_systems(
                Update,
                (
                    handle_input,
                    attach_spike_spheres,
                    update_spike_spheres,
                    update_camera,
                    update_showcase_ui,
                    freeze_bodies,
                )
                    .run_if(in_state(GameStates::Playing)),
            );
        })
        .build();

    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "5 cone-free 3D velocity/gravity indicator shaders (Ticket #64)",
    ));
    app.add_systems(
        PostUpdate,
        fill_diagnostics_panel
            .in_set(DiagnosticsSystems)
            .run_if(in_state(GameStates::Playing)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Startup, force_capture_resolution);
    }
    app.add_plugins(capture::script());

    app.run()
}

fn load_showcase_scene(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
    roles: Res<GameStartRoles>,
) {
    let style = roles
        .0
        .iter()
        .find(|role| role.hull.to_string() == "base/interceptor")
        .map(|role| role.style.clone());

    let mut actions: Vec<EventActionConfig> = SLOT_POSITIONS
        .iter()
        .enumerate()
        .map(|(slot, &pos)| {
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: slot_ship_id(slot),
                    name: format!("Design {} ({})", slot + 1, DESIGNS[slot].name),
                    position: pos,
                    // Slight 3/4 yaw so the ship silhouette reads crisply.
                    rotation: Quat::from_euler(EulerRot::YXZ, 0.45, -0.10, 0.0),
                },
                kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                    controller: SpaceshipController::None,
                    allegiance: Some(Allegiance::Neutral),
                    design: ShipDesignSource::Inline(kit::catalog_ship(&ships, "base/interceptor")),
                    look: ShipLook {
                        style: style.clone(),
                        ..default()
                    },
                    ..default()
                }),
            })
        })
        .collect();

    for (idx, (pos, asteroid_id, rock_radius)) in BACKDROP_ROCKS.iter().enumerate() {
        actions.push(EventActionConfig::SpawnScenarioObject(
            ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: format!("backdrop_rock_{idx}"),
                    name: format!("Backdrop Rock {idx}"),
                    position: *pos,
                    rotation: Quat::from_euler(
                        EulerRot::YXZ,
                        idx as f32 * 0.9,
                        idx as f32 * 0.5,
                        0.2,
                    ),
                },
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: AsteroidDesignId::from(*asteroid_id),
                    radius: Meters(*rock_radius),
                    texture: game_assets.asteroid_texture.clone().into(),
                    kind: AsteroidKindId::from("rock"),
                    destroy_sound: None,
                    initial_velocity: MetersPerSecond3::ZERO,
                    lock_signature: None,
                    seed: Some(100 + idx as u32),
                }),
            },
        ));
    }

    actions.extend(ThreePointRig::around("spike", Meters3::ZERO, 1.5).actions());

    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "5 cone-free velocity & gravity indicator shader concepts.".into(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "velocity_indicator_spike",
            "Velocity Indicator Shader Spike",
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

fn attach_spike_spheres(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<ExtendedMaterial<StandardMaterial, VelocitySpikeMaterial>>>,
    q_ships: Query<(Entity, &EntityId), With<SpaceshipRootMarker>>,
    q_existing: Query<&SpikeSphere>,
) {
    if !q_existing.is_empty() || q_ships.iter().count() < SLOT_POSITIONS.len() {
        return;
    }

    let sphere_mesh = meshes.add(TriangleMeshBuilder::new_octahedron(6).build());

    for (slot, _) in DESIGNS.iter().enumerate() {
        let id = slot_ship_id(slot);
        let Some((ship_entity, _)) = q_ships.iter().find(|(_, eid)| eid.0 == id) else {
            continue;
        };

        // Velocity sphere (Blue)
        let vel_mat = materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: VELOCITY_BLUE,
                perceptual_roughness: 1.0,
                metallic: 0.0,
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                ..default()
            },
            extension: VelocitySpikeMaterial {
                magnitude: 0.55,
                sharpness: 6.0,
                time: 0.0,
                design: slot as u32,
            },
        });
        commands.entity(ship_entity).with_child((
            Name::new(format!("SpikeVelocitySphere_{slot}")),
            SpikeSphere {
                slot,
                is_gravity: false,
            },
            Transform::from_scale(Vec3::splat(VELOCITY_SPHERE_RADIUS)),
            Mesh3d(sphere_mesh.clone()),
            NotShadowCaster,
            MeshMaterial3d(vel_mat),
        ));

        // Gravity sphere (Yellow)
        let grav_mat = materials.add(ExtendedMaterial {
            base: StandardMaterial {
                base_color: GRAVITY_YELLOW,
                perceptual_roughness: 1.0,
                metallic: 0.0,
                alpha_mode: AlphaMode::Blend,
                double_sided: true,
                cull_mode: None,
                ..default()
            },
            extension: VelocitySpikeMaterial {
                magnitude: 0.55,
                sharpness: 6.0,
                time: 0.0,
                design: slot as u32,
            },
        });
        commands.entity(ship_entity).with_child((
            Name::new(format!("SpikeGravitySphere_{slot}")),
            SpikeSphere {
                slot,
                is_gravity: true,
            },
            Transform::from_scale(Vec3::splat(GRAVITY_SPHERE_RADIUS)),
            Mesh3d(sphere_mesh.clone()),
            NotShadowCaster,
            MeshMaterial3d(grav_mat),
            Visibility::Hidden,
        ));
    }
}

fn handle_input(
    keys: Res<ButtonInput<KeyCode>>,
    time: Res<Time>,
    mut state: ResMut<ShowcaseState>,
) {
    let dt = time.delta_secs();
    if keys.just_pressed(KeyCode::KeyL) || keys.just_pressed(KeyCode::Digit0) {
        state.focus = None;
    }
    let digit_keys = [
        KeyCode::Digit1,
        KeyCode::Digit2,
        KeyCode::Digit3,
        KeyCode::Digit4,
        KeyCode::Digit5,
    ];
    for (idx, key) in digit_keys.into_iter().enumerate() {
        if keys.just_pressed(key) {
            state.focus = Some(idx);
        }
    }
    if keys.just_pressed(KeyCode::KeyM) {
        state.mag_mode = state.mag_mode.next();
        if let Some(v) = state.mag_mode.preset_value() {
            state.magnitude = v;
        }
    }
    if keys.just_pressed(KeyCode::KeyP) {
        state.palette = state.palette.next();
    }
    if keys.just_pressed(KeyCode::Space) {
        state.paused = !state.paused;
    }
    if keys.pressed(KeyCode::ArrowUp) {
        state.mag_mode = MagnitudeModeType::Medium;
        state.magnitude = (state.magnitude + dt * 0.45).clamp(0.05, 1.0);
    }
    if keys.pressed(KeyCode::ArrowDown) {
        state.mag_mode = MagnitudeModeType::Medium;
        state.magnitude = (state.magnitude - dt * 0.45).clamp(0.05, 1.0);
    }
    if keys.pressed(KeyCode::ArrowLeft) {
        state.orbit_yaw -= dt * 1.1;
    }
    if keys.pressed(KeyCode::ArrowRight) {
        state.orbit_yaw += dt * 1.1;
    }
    if keys.pressed(KeyCode::KeyW) {
        state.orbit_pitch = (state.orbit_pitch + dt * 0.8).clamp(-0.7, 0.9);
    }
    if keys.pressed(KeyCode::KeyS) {
        state.orbit_pitch = (state.orbit_pitch - dt * 0.8).clamp(-0.7, 0.9);
    }
}

fn update_spike_spheres(
    time: Res<Time>,
    mut state: ResMut<ShowcaseState>,
    mut materials: ResMut<Assets<ExtendedMaterial<StandardMaterial, VelocitySpikeMaterial>>>,
    mut q_spheres: Query<(
        &SpikeSphere,
        &mut Transform,
        &mut Visibility,
        &MeshMaterial3d<ExtendedMaterial<StandardMaterial, VelocitySpikeMaterial>>,
    )>,
) {
    if !state.paused {
        state.sim_time += time.delta_secs();
        if state.mag_mode == MagnitudeModeType::Animated {
            // Smooth 0.12 -> 0.98 oscillation every ~7 seconds.
            let s = 0.5 - 0.5 * (state.sim_time * 0.9).cos();
            state.magnitude = 0.12 + 0.86 * s;
        }
    }

    // Velocity vector aims forward-right-up (showing both pole & hemisphere profile cleanly),
    // with a gentle sweep when unpaused; gravity aims down-left so Both mode never overlaps.
    let sweep = if state.paused {
        0.0
    } else {
        (state.sim_time * 0.45).sin() * 0.35
    };
    let vel_dir = Vec3::new(0.62, 0.52 + sweep * 0.25, 0.58 + sweep * 0.2).normalize();
    let grav_dir = Vec3::new(-0.48, -0.76, 0.44).normalize();
    let vel_rot = Transform::IDENTITY.looking_to(vel_dir, Vec3::Y).rotation;
    let grav_rot = Transform::IDENTITY.looking_to(grav_dir, Vec3::Y).rotation;

    for (sphere, mut transform, mut vis, mat_handle) in &mut q_spheres {
        let show = match (state.palette, sphere.is_gravity) {
            (PaletteModeType::VelocityBlue, false) => true,
            (PaletteModeType::VelocityBlue, true) => false,
            (PaletteModeType::GravityYellow, false) => false,
            (PaletteModeType::GravityYellow, true) => true,
            (PaletteModeType::Both, _) => true,
        };
        *vis = if show {
            Visibility::Visible
        } else {
            Visibility::Hidden
        };

        transform.rotation = if sphere.is_gravity { grav_rot } else { vel_rot };

        if let Some(mut mat) = materials.get_mut(&mat_handle.0) {
            mat.extension.magnitude = state.magnitude;
            mat.extension.time = state.sim_time;
            mat.extension.design = sphere.slot as u32;
        }
    }
}

fn update_camera(
    state: Res<ShowcaseState>,
    mut q_camera: Query<&mut Transform, With<ScenarioCameraMarker>>,
) {
    let (target, dist) = match state.focus {
        Some(slot) => (SLOT_POSITIONS[slot].to_engine(), FOCUS_CAMERA_DIST / 10.0),
        None => (Vec3::ZERO, LINEUP_CAMERA_DIST / 10.0),
    };
    let rot = Quat::from_euler(EulerRot::YXZ, state.orbit_yaw, -state.orbit_pitch, 0.0);
    let eye = target + rot * Vec3::new(0.0, 0.0, dist);
    for mut transform in &mut q_camera {
        *transform = Transform::from_translation(eye).looking_at(target, Vec3::Y);
    }
}

fn freeze_bodies(mut q_bodies: Query<(&mut LinearVelocity, &mut AngularVelocity)>) {
    for (mut lin, mut ang) in &mut q_bodies {
        lin.0 = Vec3::ZERO;
        ang.0 = Vec3::ZERO;
    }
}

fn spawn_showcase_ui(mut commands: Commands) {
    // Bottom title & state bar (keeps top-left clear of the diagnostics hint)
    commands.spawn((
        Name::new("SpikeBanner"),
        BannerText,
        Text::new("VELOCITY INDICATOR SHADER SPIKE"),
        TextFont {
            font_size: FontSize::Px(18.0),
            ..default()
        },
        TextColor(Color::srgba(0.92, 0.96, 1.0, 0.95)),
        Node {
            position_type: PositionType::Absolute,
            bottom: Val::Px(14.0),
            left: Val::Px(20.0),
            padding: UiRect::axes(Val::Px(12.0), Val::Px(6.0)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.04, 0.06, 0.10, 0.84)),
    ));

    // Per-slot floating labels projected under each ship
    for spec in &DESIGNS {
        commands.spawn((
            Name::new(format!("DesignLabel_{}", spec.index)),
            DesignLabel(spec.index as usize),
            Text::new(format!("{}. {} - {}", spec.key, spec.name, spec.blurb)),
            TextFont {
                font_size: FontSize::Px(16.0),
                ..default()
            },
            TextColor(Color::srgba(0.92, 0.96, 1.0, 0.96)),
            Node {
                position_type: PositionType::Absolute,
                padding: UiRect::axes(Val::Px(8.0), Val::Px(4.0)),
                ..default()
            },
            BackgroundColor(Color::srgba(0.04, 0.06, 0.10, 0.82)),
        ));
    }
}

fn update_showcase_ui(
    state: Res<ShowcaseState>,
    mut q_banner: Query<&mut Text, (With<BannerText>, Without<DesignLabel>)>,
    mut q_labels: Query<(&DesignLabel, &mut Node, &mut Visibility)>,
    q_camera: Query<(&Camera, &GlobalTransform), With<ScenarioCameraMarker>>,
) {
    let view_label = match state.focus {
        Some(idx) => format!("FOCUS: {}. {}", DESIGNS[idx].key, DESIGNS[idx].name),
        None => "LINEUP: ALL 5 CONE-FREE DESIGNS".into(),
    };
    let banner = format!(
        "Ticket #64 Spike | {view_label} | {} | MAG: {:>3.0}% | [1-5] Focus  [L] Lineup  [M] Mag  [P] Palette  [Space] Pause",
        state.palette.label(),
        state.magnitude * 100.0,
    );
    for mut text in &mut q_banner {
        text.0 = banner.clone();
    }

    let Ok((camera, cam_xform)) = q_camera.single() else {
        return;
    };
    for (label, mut node, mut vis) in &mut q_labels {
        let visible = state.focus.is_none_or(|f| f == label.0);
        if !visible {
            *vis = Visibility::Hidden;
            continue;
        }
        let world_pos = SLOT_POSITIONS[label.0].to_engine() + Vec3::new(0.0, -5.6, 0.0);
        if let Ok(screen_pos) = camera.world_to_viewport(cam_xform, world_pos) {
            *vis = Visibility::Visible;
            node.left = Val::Px((screen_pos.x - 180.0).clamp(16.0, 1440.0));
            node.top = Val::Px(screen_pos.y.clamp(24.0, 990.0));
        } else {
            *vis = Visibility::Hidden;
        }
    }
}

fn fill_diagnostics_panel(state: Res<ShowcaseState>, mut panel: ResMut<DiagnosticsPanel>) {
    panel.hint("1-5", "focus design");
    panel.hint("L", "5-design lineup");
    panel.hint("M", "cycle magnitude");
    panel.hint("P", "cycle palette");
    panel.hint("Space", "pause/resume");
    panel.line(format!(
        "palette: {}   mag: {:.0}%",
        state.palette.label(),
        state.magnitude * 100.0
    ));
}

mod capture {
    use super::*;

    const SETUP_SECS: f32 = 180.0;
    const SHOT_SECS: f32 = 120.0;
    const SETTLE_FRAMES: u32 = 12;
    const LOAD_PANEL: &str = "ScenarioLoadPanel";

    struct ShotPlan {
        file: &'static str,
        palette: PaletteModeType,
        mag_mode: MagnitudeModeType,
        magnitude: f32,
        sim_time: f32,
    }

    const SHOTS: [ShotPlan; 5] = [
        ShotPlan {
            file: "velocity-spike-blue-low.png",
            palette: PaletteModeType::VelocityBlue,
            mag_mode: MagnitudeModeType::Low,
            magnitude: 0.20,
            sim_time: 1.4,
        },
        ShotPlan {
            file: "velocity-spike-blue-med.png",
            palette: PaletteModeType::VelocityBlue,
            mag_mode: MagnitudeModeType::Medium,
            magnitude: 0.55,
            sim_time: 1.4,
        },
        ShotPlan {
            file: "velocity-spike-blue-high.png",
            palette: PaletteModeType::VelocityBlue,
            mag_mode: MagnitudeModeType::High,
            magnitude: 0.95,
            sim_time: 1.4,
        },
        ShotPlan {
            file: "velocity-spike-yellow-high.png",
            palette: PaletteModeType::GravityYellow,
            mag_mode: MagnitudeModeType::High,
            magnitude: 0.95,
            sim_time: 1.4,
        },
        ShotPlan {
            file: "velocity-spike-both-med.png",
            palette: PaletteModeType::Both,
            mag_mode: MagnitudeModeType::Medium,
            magnitude: 0.55,
            sim_time: 1.4,
        },
    ];

    fn stage_ready() -> Arc<dyn Fn(&World) -> bool + Send + Sync> {
        Arc::new(|world: &World| {
            let mut q_spheres = world
                .try_query_filtered::<Entity, With<SpikeSphere>>()
                .expect("SpikeSphere query");
            let count = q_spheres.iter(world).count();
            count == DESIGNS.len() * 2 && !ui_node_present(LOAD_PANEL)(world)
        })
    }

    fn apply_shot(plan: &'static ShotPlan) -> impl Fn(&mut World) + Send + Sync + 'static {
        move |world: &mut World| {
            hide_dev_overlays(world);
            if let Some(mut overlays) = world.get_resource_mut::<DebugOverlays>() {
                overlays.diagnostics = false;
            }
            hide_hud(world);
            let mut state = world.resource_mut::<ShowcaseState>();
            state.focus = None;
            state.palette = plan.palette;
            state.mag_mode = plan.mag_mode;
            state.magnitude = plan.magnitude;
            state.paused = true;
            state.sim_time = plan.sim_time;
            state.orbit_yaw = 0.0;
            state.orbit_pitch = 0.14;
        }
    }

    fn take_shot(file: &'static str) -> impl Fn(&mut World) + Send + Sync + 'static {
        move |world: &mut World| {
            shoot(world, file);
            info!("velocity_indicator_spike: captured {file}");
        }
    }

    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let mut script = AutopilotPlugin::<GameStates>::new()
            .step("velocity spike: wait for 5 ships and 10 indicator spheres")
            .until(stage_ready())
            .deadline(SETUP_SECS)
            .add();

        for plan in &SHOTS {
            script = script
                .step(format!("velocity spike: pose {}", plan.file))
                .on_enter(apply_shot(plan))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("velocity spike: shoot {}", plan.file))
                .on_enter(take_shot(plan.file))
                .until(shot_written(plan.file))
                .deadline(SHOT_SECS)
                .add();
        }

        script
            .step("velocity spike: done")
            .on_enter(|_| {
                info!("velocity_indicator_spike: PASS all 5 cone-free designs verified");
            })
            .add()
    }
}
