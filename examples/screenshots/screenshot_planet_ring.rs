//! Planet ring stills: a gas giant with a ring between the same gas giant
//! without one and a ringed solid world, then the ring from close above and
//! from inside.
//!
//! ```text
//! NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 NOVA_CAPTURE_DIR=/tmp/out \
//!   cargo run --example screenshot_planet_ring --features debug
//! ```
//!
//! Every world is a real scenario object under one sun, so the stills show the
//! spawn path of the game and the shadow of the planet on its ring. A few real
//! asteroids and a parked ship stand in the ring for scale.

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "screenshot_planet_ring")]
#[command(version = "1.0.0")]
#[command(about = "Planet ring stills: far, close above and inside", long_about = None)]
struct Cli;

/// The ringed gas giant: a radius and a mass in the band the open world draws.
const GIANT_RADIUS: Meters = Meters(1_400.0);
/// The seed of every world here, so both rings lean the same way.
const WORLD_SEED: u32 = 7;
const WORLD_MASS: f32 = 4_000.0;

/// The ringed solid world beside it.
const DUST_RADIUS: Meters = Meters(900.0);
const DUST_CENTER: Meters3 = Meters3::new(6_000.0, 0.0, 0.0);

/// The same gas giant without a ring.
const BARE_CENTER: Meters3 = Meters3::new(-5_600.0, 0.0, 0.0);

/// Ring edges in mean radii of the planet, as the open world draws them.
const RING_INNER: f32 = 1.35;
const RING_OUTER: f32 = 2.2;

/// Where round the ring the close stills are taken, on the sunlit side.
const CLOSE_PHASE: f32 = 0.9;

/// Asteroids in the ring near the close stills: how far round the ring from
/// [`CLOSE_PHASE`], where between the edges, the radius and the seed.
const ROCKS: [(f32, f32, f32, u32); 6] = [
    (0.16, 0.30, 14.0, 101),
    (0.22, 0.62, 9.0, 102),
    (0.30, 0.45, 17.0, 103),
    (0.36, 0.80, 12.0, 104),
    (0.12, 0.74, 7.0, 105),
    (0.45, 0.20, 18.0, 106),
];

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
        app.add_systems(
            Startup,
            (force_capture_resolution, hide_dev_overlays, hide_hud),
        );
        app.add_plugins(ring_script());
    }

    app.run()
}

fn ringed(planet_type: PlanetType, radius: Meters, seed: u32) -> PlanetConfig {
    PlanetConfig {
        ring: Some(PlanetRing {
            inner_radius: radius * RING_INNER,
            outer_radius: radius * RING_OUTER,
        }),
        ..PlanetConfig::new(planet_type, radius, seed, WORLD_MASS)
    }
}

/// A point in the giant's ring: `phase` round it, `across` from the inner edge
/// (0) to the outer one (1), `height` above its plane.
fn in_ring(phase: f32, across: f32, height: f32) -> Meters3 {
    let giant = ringed(PlanetType::GasGiant, GIANT_RADIUS, WORLD_SEED);
    let orbit = GIANT_RADIUS.get() * RING_INNER.lerp(RING_OUTER, across);
    let (sin, cos) = phase.sin_cos();
    Meters3(giant.tilt() * Vec3::new(orbit * cos, height, orbit * sin))
}

fn object(
    id: &str,
    position: Meters3,
    rotation: Quat,
    kind: ScenarioObjectKind,
) -> EventActionConfig {
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: id.to_string(),
            position,
            rotation,
        },
        kind,
    })
}

fn load_scene(mut commands: Commands, assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    let giant = ringed(PlanetType::GasGiant, GIANT_RADIUS, WORLD_SEED);
    let bare = PlanetConfig {
        ring: None,
        ..giant.clone()
    };
    let dust = ringed(PlanetType::DustWorld, DUST_RADIUS, WORLD_SEED);
    let ship = ships
        .get_design(&"base/interceptor".into())
        .expect("base/interceptor is a base ship design")
        .design
        .clone();

    let mut actions = vec![
        object(
            "sun",
            Meters3::new(9_000.0, 6_000.0, 12_000.0),
            Quat::IDENTITY,
            ScenarioObjectKind::Light(LightConfig::Directional {
                illuminance: 10_000.0,
                color: Color::WHITE,
                shadows: true,
                aim: Some(Meters3::ZERO),
            }),
        ),
        object(
            "ringed_giant",
            Meters3::ZERO,
            Quat::IDENTITY,
            ScenarioObjectKind::Planet(giant),
        ),
        object(
            "bare_giant",
            BARE_CENTER,
            Quat::IDENTITY,
            ScenarioObjectKind::Planet(bare),
        ),
        object(
            "ringed_dust_world",
            DUST_CENTER,
            Quat::IDENTITY,
            ScenarioObjectKind::Planet(dust),
        ),
        object(
            "parked_ship",
            in_ring(CLOSE_PHASE + 0.07, 0.5, 14.0),
            Quat::from_rotation_y(0.6),
            ScenarioObjectKind::Spaceship(SpaceshipConfig {
                design: ShipDesignSource::Inline(ship),
                ..default()
            }),
        ),
    ];
    for (phase, across, radius, seed) in ROCKS {
        actions.push(object(
            &format!("ring_rock_{seed}"),
            in_ring(CLOSE_PHASE + phase, across, 0.0),
            Quat::IDENTITY,
            ScenarioObjectKind::Asteroid(AsteroidConfig {
                design: "base/rock".into(),
                kind: KIND_ROCK.into(),
                destroy_sound: None,
                radius: Meters(radius),
                texture: assets.asteroid_texture.clone().into(),
                initial_velocity: MetersPerSecond3::ZERO,
                seed: Some(seed),
                lock_signature: None,
            }),
        ));
    }

    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "Planet rings beside a planet without one.".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "planet_ring".to_string(),
            "Planet Ring".to_string(),
            assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

/// The three stills: the file, where the camera stands and where it looks.
#[cfg(feature = "debug")]
fn shots() -> [(&'static str, Meters3, Meters3); 3] {
    [
        (
            "planet-ring-far.png",
            Meters3::new(0.0, 2_600.0, 12_500.0),
            Meters3::ZERO,
        ),
        (
            "planet-ring-above.png",
            in_ring(CLOSE_PHASE, 1.25, 620.0),
            in_ring(CLOSE_PHASE + 0.9, 0.3, 0.0),
        ),
        (
            "planet-ring-inside.png",
            in_ring(CLOSE_PHASE, 0.5, 30.0),
            in_ring(CLOSE_PHASE + 0.3, 0.4, 0.0),
        ),
    ]
}

#[cfg(feature = "debug")]
fn ring_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let mut script = nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("wait for the ringed worlds")
        .enter(GameStates::Loading)
        .until(and(scenario_is_built(), scenario_camera_present()))
        .deadline(STEP_DEADLINE_SECS)
        .add();
    for (path, position, look_at) in shots() {
        script = script
            .step(format!("frame {path}"))
            .on_enter(move |world: &mut World| pose_camera(world, position, look_at))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("shoot {path}"))
            .on_enter(move |world: &mut World| shoot(world, path))
            .until(shot_written(path))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
    }
    script
}
