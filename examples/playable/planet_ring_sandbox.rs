//! Playable planet ring showcase: fly a `base/interceptor` with the normal HUD
//! around and right through the ring of a gas giant, with a ringed temperate
//! world nearby, full-orbit ring asteroids, GPU ring gravel, and a directional
//! sun casting each planet's shadow across its ring.
//!
//! Hand-run (interactive flight):
//! ```text
//! cargo run --example planet_ring_sandbox --features debug
//! ```
//!
//! Showcase capture (3 crisp 1920x1080 stills under `NOVA_CAPTURE_DIR`):
//! ```text
//! NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 NOVA_CAPTURE_DIR=/tmp/out \
//!   cargo run --example planet_ring_sandbox --features debug
//! ```

use std::f32::consts::TAU;

#[cfg(feature = "debug")]
use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, Rotation};
use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "planet_ring_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Playable planet ring showcase: fly into a ringed gas giant and nearby ringed temperate world",
    long_about = None
)]
struct Cli;

/// Ringed gas giant at the origin: radius and mass in the open-world band.
const GIANT_RADIUS: Meters = Meters(1_400.0);
/// Shared seed so both ringed worlds lean on the same orbital plane.
const WORLD_SEED: u32 = 7;
const GIANT_MASS: f32 = 4_000.0;

/// Companion ringed temperate world positioned nearby for both overview framing
/// and an easy inter-planet flight.
const TEMPERATE_RADIUS: Meters = Meters(900.0);
const TEMPERATE_MASS: f32 = 3_200.0;
const TEMPERATE_CENTER: Meters3 = Meters3::new(6_200.0, 420.0, -1_200.0);

/// Ring edges in mean radii of each planet, matching open-world generation.
const RING_INNER: f32 = 1.35;
const RING_OUTER: f32 = 2.20;

/// Directional sun positioned on the front-right hemisphere so both rings catch
/// bright grazing light while each planet casts a sharp shadow across the far
/// side of its ring.
const SUN_POS: Meters3 = Meters3::new(9_000.0, 6_000.0, 12_000.0);

/// Sunlit approach phase round the gas giant's ring.
const APPROACH_PHASE: f32 = 0.84;

/// Number of full-orbit ring asteroids placed around the gas giant.
const GIANT_ORBIT_ROCKS: usize = 24;
/// Number of full-orbit ring asteroids placed around the companion temperate world.
const TEMPERATE_ORBIT_ROCKS: usize = 8;

/// Hero showcase rocks framing the sunlit approach and fly-through lane:
/// `(phase_offset_from_approach, across_0_to_1, height_m, radius_m, kind_index, seed)`.
const HERO_LANE_ROCKS: [(f32, f32, f32, f32, usize, u32); 8] = [
    (0.11, 0.34, 14.0, 15.0, 2, 101),
    (0.14, 0.67, -10.0, 12.0, 0, 102),
    (0.19, 0.42, -16.0, 20.0, 1, 103),
    (0.22, 0.62, 18.0, 14.0, 2, 104),
    (0.27, 0.31, 8.0, 24.0, 3, 105),
    (0.31, 0.56, -8.0, 17.0, 0, 106),
    (0.36, 0.74, 12.0, 21.0, 2, 107),
    (0.42, 0.44, -14.0, 26.0, 1, 108),
];

#[cfg(feature = "debug")]
const APPROACH_SHOT: &str = "planet-ring-approach.png";
#[cfg(feature = "debug")]
const INSIDE_SHOT: &str = "planet-ring-inside.png";
#[cfg(feature = "debug")]
const OVERVIEW_SHOT: &str = "planet-ring-overview.png";

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(|app: &mut App| {
            app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
        })
        .build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        if nova_protocol::nova_gameplay::settings::harness_env_active() {
            app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        }
        app.add_plugins(sandbox_script());
    }

    app.run()
}

fn ringed(planet_type: PlanetType, radius: Meters, seed: u32, mass: f32) -> PlanetConfig {
    PlanetConfig {
        ring: Some(PlanetRing {
            inner_radius: radius * RING_INNER,
            outer_radius: radius * RING_OUTER,
        }),
        ..PlanetConfig::new(planet_type, radius, seed, mass)
    }
}

/// A point in `planet`'s tilted ring plane: `phase` round the orbit, `across`
/// from the inner edge (`0.0`) to the outer edge (`1.0`), `height` metres above
/// the ring mid-plane.
fn in_planet_ring(
    planet: &PlanetConfig,
    center: Meters3,
    phase: f32,
    across: f32,
    height: f32,
) -> Meters3 {
    let orbit = planet.radius.get() * RING_INNER.lerp(RING_OUTER, across);
    let (sin, cos) = phase.sin_cos();
    Meters3(center.0 + planet.tilt() * Vec3::new(orbit * cos, height, orbit * sin))
}

fn giant_config() -> PlanetConfig {
    ringed(PlanetType::GasGiant, GIANT_RADIUS, WORLD_SEED, GIANT_MASS)
}

fn temperate_config() -> PlanetConfig {
    ringed(
        PlanetType::Temperate,
        TEMPERATE_RADIUS,
        WORLD_SEED,
        TEMPERATE_MASS,
    )
}

/// Starting helm pose: just above and outside the sunlit edge of the gas
/// giant's ring, looking forward along the ring arc and planet limb.
fn approach_pose() -> (Meters3, Quat) {
    let giant = giant_config();
    let pos = in_planet_ring(&giant, Meters3::ZERO, APPROACH_PHASE, 1.12, 220.0);
    let target = in_planet_ring(&giant, Meters3::ZERO, APPROACH_PHASE + 0.58, 0.36, -15.0);
    let up = giant.tilt() * Vec3::Y;
    let rot = Transform::IDENTITY
        .looking_to((target.0 - pos.0).normalize(), up)
        .rotation;
    (pos, rot)
}

/// Inside-ring helm pose: right in the middle of the sunlit ring band among the
/// hero asteroids and windowed GPU ring gravel.
#[cfg(feature = "debug")]
fn inside_pose() -> (Meters3, Quat) {
    let giant = giant_config();
    let pos = in_planet_ring(&giant, Meters3::ZERO, APPROACH_PHASE + 0.04, 0.50, 12.0);
    let target = in_planet_ring(&giant, Meters3::ZERO, APPROACH_PHASE + 0.34, 0.48, 0.0);
    let up = giant.tilt() * Vec3::Y;
    let rot = Transform::IDENTITY
        .looking_to((target.0 - pos.0).normalize(), up)
        .rotation;
    (pos, rot)
}

fn object(
    id: &str,
    name: &str,
    position: Meters3,
    rotation: Quat,
    kind: ScenarioObjectKind,
) -> EventActionConfig {
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position,
            rotation,
        },
        kind,
    })
}

/// Simple deterministic hash in `[0.0, 1.0)` for scattering full-orbit ring rocks.
fn unit_hash(seed: u32) -> f32 {
    let mut x = seed.wrapping_mul(0x9e37_79b9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 13;
    (x & 0x00ff_ffff) as f32 / 16_777_216.0
}

fn spawn_ring_rock(
    id: &str,
    position: Meters3,
    radius: f32,
    kind_idx: usize,
    seed: u32,
    texture: &AssetRef<Image>,
) -> EventActionConfig {
    let kind = ASTEROID_KINDS[kind_idx % ASTEROID_KINDS.len()];
    object(
        id,
        "Ring Asteroid",
        position,
        Quat::IDENTITY,
        ScenarioObjectKind::Asteroid(AsteroidConfig {
            design: AsteroidDesignId(format!("base/{kind}")),
            kind: kind.into(),
            destroy_sound: None,
            radius: Meters(radius),
            texture: texture.clone(),
            initial_velocity: MetersPerSecond3::ZERO,
            seed: Some(seed),
            lock_signature: None,
        }),
    )
}

fn load_scene(mut commands: Commands, assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    let giant = giant_config();
    let temperate = temperate_config();
    let (player_pos, player_rot) = approach_pose();
    let inside_pos = in_planet_ring(&giant, Meters3::ZERO, APPROACH_PHASE + 0.04, 0.50, 12.0);
    let interceptor = ships
        .get_design(&"base/interceptor".into())
        .expect("base/interceptor is a base ship design")
        .design
        .clone();
    let rock_texture: AssetRef<Image> = assets.asteroid_texture.clone().into();

    let mut actions = vec![
        object(
            "sun",
            "Sun",
            SUN_POS,
            Quat::IDENTITY,
            ScenarioObjectKind::Light(LightConfig::Directional {
                illuminance: 10_500.0,
                color: Color::WHITE,
                shadows: true,
                aim: Some(Meters3::ZERO),
            }),
        ),
        object(
            "ringed_giant",
            "Ringed Gas Giant",
            Meters3::ZERO,
            Quat::IDENTITY,
            ScenarioObjectKind::Planet(giant.clone()),
        ),
        object(
            "ringed_temperate",
            "Ringed Temperate World",
            TEMPERATE_CENTER,
            Quat::IDENTITY,
            ScenarioObjectKind::Planet(temperate.clone()),
        ),
        object(
            "player_interceptor",
            "Interceptor",
            player_pos,
            player_rot,
            ScenarioObjectKind::Spaceship(SpaceshipConfig {
                controller: SpaceshipController::Player(PlayerControllerConfig::default()),
                design: ShipDesignSource::Inline(interceptor),
                ..default()
            }),
        ),
    ];

    // Hero rocks framing the sunlit fly-through lane.
    for (phase_off, across, height, radius, kind_idx, seed) in HERO_LANE_ROCKS {
        let pos = in_planet_ring(
            &giant,
            Meters3::ZERO,
            APPROACH_PHASE + phase_off,
            across,
            height,
        );
        actions.push(spawn_ring_rock(
            &format!("giant_lane_rock_{seed}"),
            pos,
            radius,
            kind_idx,
            seed,
            &rock_texture,
        ));
    }

    // Full-orbit ring asteroids around the gas giant, keeping clear of the
    // starting and inside-ring helm poses.
    for i in 0..GIANT_ORBIT_ROCKS {
        let seed = 200 + i as u32;
        let base_phase = (i as f32 / GIANT_ORBIT_ROCKS as f32) * TAU;
        let phase = base_phase + (unit_hash(seed * 3 + 1) - 0.5) * 0.14;
        let across = 0.14 + unit_hash(seed * 3 + 2) * 0.74;
        let height = (unit_hash(seed * 3 + 3) - 0.5) * 70.0;
        let radius = 12.0 + unit_hash(seed * 7 + 5) * 22.0;
        let pos = in_planet_ring(&giant, Meters3::ZERO, phase, across, height);
        if pos.0.distance(player_pos.0) < 160.0 || pos.0.distance(inside_pos.0) < 120.0 {
            continue;
        }
        actions.push(spawn_ring_rock(
            &format!("giant_orbit_rock_{seed}"),
            pos,
            radius,
            i,
            seed,
            &rock_texture,
        ));
    }

    // Full-orbit ring asteroids around the companion ringed temperate world.
    for i in 0..TEMPERATE_ORBIT_ROCKS {
        let seed = 400 + i as u32;
        let phase =
            (i as f32 / TEMPERATE_ORBIT_ROCKS as f32) * TAU + (unit_hash(seed * 5 + 1) - 0.5) * 0.2;
        let across = 0.20 + unit_hash(seed * 5 + 2) * 0.65;
        let height = (unit_hash(seed * 5 + 3) - 0.5) * 44.0;
        let radius = 11.0 + unit_hash(seed * 5 + 4) * 16.0;
        let pos = in_planet_ring(&temperate, TEMPERATE_CENTER, phase, across, height);
        actions.push(spawn_ring_rock(
            &format!("temperate_orbit_rock_{seed}"),
            pos,
            radius,
            i + 1,
            seed,
            &rock_texture,
        ));
    }

    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "Fly an interceptor around and through a ringed gas giant and a nearby ringed temperate world."
            .to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "planet_ring_sandbox".to_string(),
            "Planet Ring Sandbox".to_string(),
            assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

#[cfg(feature = "debug")]
fn move_player_to(world: &mut World, pos: Meters3, rot: Quat) {
    let engine_pos = pos.to_engine();
    let ship = world
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .iter(world)
        .next()
        .expect("planet_ring_sandbox: player interceptor must exist");
    let mut entity = world.entity_mut(ship);
    if let Some(mut p) = entity.get_mut::<Position>() {
        p.0 = engine_pos;
    }
    if let Some(mut r) = entity.get_mut::<Rotation>() {
        r.0 = rot;
    }
    if let Some(mut t) = entity.get_mut::<Transform>() {
        t.translation = engine_pos;
        t.rotation = rot;
    }
    if let Some(mut v) = entity.get_mut::<LinearVelocity>() {
        v.0 = Vec3::ZERO;
    }
    if let Some(mut av) = entity.get_mut::<AngularVelocity>() {
        av.0 = Vec3::ZERO;
    }
    // Pre-position the chase camera behind the relocated ship so exponential
    // smoothing settles immediately instead of gliding across the ring.
    if let Some(camera) = world
        .query_filtered::<Entity, With<ScenarioCameraMarker>>()
        .iter(world)
        .next()
    {
        if let Some(mut cam_t) = world.get_mut::<Transform>(camera) {
            cam_t.translation = engine_pos + rot * Vec3::new(0.0, 1.5, 5.0);
            cam_t.rotation = rot;
        }
    }
    set_look_rotation(world, rot);
}

#[cfg(feature = "debug")]
fn load_screen_gone() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| {
        world.try_query::<&Name>().is_some_and(|mut q| {
            !q.iter(world)
                .any(|n| n.as_str() == "Scenario Loading Screen")
        })
    })
}

#[cfg(feature = "debug")]
fn verify_scene_ready(world: &mut World) {
    let players = world
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .iter(world)
        .count();
    assert_eq!(players, 1, "planet_ring_sandbox: expected 1 player ship");

    let asteroids = world
        .query_filtered::<Entity, With<AsteroidMarker>>()
        .iter(world)
        .count();
    assert!(
        asteroids >= 30,
        "planet_ring_sandbox: expected >= 30 ring asteroids, found {asteroids}"
    );

    let scatters = world
        .query::<&nova_protocol::nova_scenario::objects::scatter::DecorativeScatter>()
        .iter(world)
        .count();
    assert!(
        scatters >= 2,
        "planet_ring_sandbox: expected >= 2 GPU ring gravel scatters, found {scatters}"
    );
}

#[cfg(feature = "debug")]
fn verify_gravel_chunks_active(world: &mut World) {
    let chunks: usize = world
        .query_filtered::<&Children, With<nova_protocol::nova_scenario::objects::scatter::DecorativeScatter>>()
        .iter(world)
        .map(Children::len)
        .sum();
    assert!(
        chunks > 0,
        "planet_ring_sandbox: expected windowed GPU ring gravel chunks inside the ring"
    );
}

#[cfg(feature = "debug")]
fn sandbox_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let (_, approach_rot) = approach_pose();
    let (inside_pos, inside_rot) = inside_pose();

    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("wait for ringed worlds and player interceptor")
        .enter(GameStates::Loading)
        .until(and(
            and(
                and(scenario_is_built(), player_ship_present()),
                scenario_camera_present(),
            ),
            load_screen_gone(),
        ))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("verify scene and settle helm approach above ring")
        .on_enter(|world: &mut World| {
            hide_status_bar(world);
            verify_scene_ready(world);
        })
        .each(move |world: &mut World, _, _| set_look_rotation(world, approach_rot))
        .until(elapsed(1.5))
        .add()
        .step("shoot helm approach just above the ring")
        .on_enter(|world: &mut World| shoot(world, APPROACH_SHOT))
        .until(shot_written(APPROACH_SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("fly player interceptor into the ring among rocks and GPU gravel")
        .on_enter(move |world: &mut World| move_player_to(world, inside_pos, inside_rot))
        .each(move |world: &mut World, _, _| set_look_rotation(world, inside_rot))
        .until(elapsed(1.5))
        .add()
        .step("verify GPU ring gravel mounted and shoot helm view inside ring")
        .on_enter(|world: &mut World| {
            verify_gravel_chunks_active(world);
            shoot(world, INSIDE_SHOT);
        })
        .until(shot_written(INSIDE_SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("frame far overview of ringed gas giant and ringed temperate world")
        .on_enter(|world: &mut World| {
            hide_hud(world);
            pose_camera(
                world,
                Meters3::new(2_100.0, 4_200.0, 12_200.0),
                Meters3::new(2_200.0, 120.0, -400.0),
            );
        })
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("shoot far overview")
        .on_enter(|world: &mut World| shoot(world, OVERVIEW_SHOT))
        .until(shot_written(OVERVIEW_SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}
