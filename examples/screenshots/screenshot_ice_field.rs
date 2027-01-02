//! Visual proof and matched frame-time benchmark for decorative non-physics
//! ice fields (`ScenarioObjectKind::IceField`) vs equivalent physics asteroid
//! scatter (`ScenarioObjectKind::Asteroid`, `KIND_ICE`).
//!
//! Usage:
//! - Default (visual proof, 2 targeted PNGs):
//!   `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 NOVA_CAPTURE_DIR=/tmp/out ./screenshot_ice_field`
//! - Matched benchmark (decorative 2,000 shards + 6 large icebergs):
//!   `NOVA_AUTOPILOT=1 ./screenshot_ice_field --mode decorative --count 2000 --benchmark`
//! - Matched benchmark (physics ice asteroid scatter):
//!   `NOVA_AUTOPILOT=1 ./screenshot_ice_field --mode physics --count 500 --benchmark`

use std::{collections::BTreeMap, time::Instant};

use avian3d::prelude::{Collider, RigidBody};
use bevy::prelude::*;
use clap::{Parser, ValueEnum};
use nova_protocol::prelude::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
enum Mode {
    /// GPU-batched non-physics `IceField` shards + 6 large physics icebergs.
    Decorative,
    /// Equivalent small real physics `KIND_ICE` asteroids + 6 large icebergs.
    Physics,
}

#[derive(Parser)]
#[command(name = "screenshot_ice_field")]
#[command(about = "Capture decorative ice field proof or run matched frame-time benchmark")]
struct Cli {
    /// Scene mode: decorative GPU-batched ice field or physics asteroid scatter.
    #[arg(long, value_enum, default_value_t = Mode::Decorative)]
    mode: Mode,
    /// Number of small ice pieces to spawn (shards in decorative, rocks in physics).
    #[arg(long, default_value_t = 2_000)]
    count: u32,
    /// Measure 120 settled frames and print frame-time & entity/collider stats.
    #[arg(long)]
    benchmark: bool,
}

#[derive(Resource, Clone, Copy)]
struct RunConfig {
    mode: Mode,
    count: u32,
    started_at: Instant,
}

#[derive(Resource, Default)]
struct BenchState {
    settle_frames: u32,
    last_frame: Option<Instant>,
    frame_ms: Vec<f64>,
    done: bool,
}

fn main() -> bevy::app::AppExit {
    let Cli {
        mode,
        count,
        benchmark,
    } = Cli::parse();

    let mut app = AppBuilder::new()
        .with_game_plugins(move |app: &mut App| {
            app.insert_resource(RunConfig {
                mode,
                count,
                started_at: Instant::now(),
            });
            app.init_resource::<BenchState>();
            app.add_systems(OnEnter(GameAssetsStates::Loaded), load_ice_scene);
        })
        .build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(if benchmark {
            benchmark_script()
        } else {
            capture_script()
        });
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
    }

    app.run()
}

fn load_ice_scene(
    mut commands: Commands,
    cfg: Res<RunConfig>,
    assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
) {
    let player_design = ships
        .get_design(&"base/interceptor".into())
        .expect("base/interceptor ship design must exist")
        .design
        .clone();

    let player = EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: "ice_player".to_string(),
            name: "Player Ship".to_string(),
            position: Meters3::new(0.0, 0.0, 340.0),
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig {
                input_mapping: BTreeMap::new(),
                docked_at: None,
            }),
            design: ShipDesignSource::Inline(player_design),
            ..default()
        }),
    });

    let mut actions = vec![player];
    actions.extend(ThreePointRig::around("ice_rig", Meters3::ZERO, 1.15).actions());

    // Six large real physics icebergs anchored around the field so the player
    // has solid landmarks & mineable targets beside the dense small shards.
    let large_icebergs = [
        (
            "large_ice_1",
            Meters3::new(-140.0, 40.0, -40.0),
            11.0,
            101u32,
        ),
        ("large_ice_2", Meters3::new(175.0, -25.0, -110.0), 12.5, 102),
        ("large_ice_3", Meters3::new(-45.0, -55.0, -210.0), 9.5, 103),
        ("large_ice_4", Meters3::new(90.0, 65.0, 85.0), 8.5, 104),
        ("large_ice_5", Meters3::new(-230.0, -15.0, 110.0), 10.0, 105),
        ("large_ice_6", Meters3::new(220.0, 50.0, 130.0), 9.0, 106),
    ];
    for (id, position, radius, seed) in large_icebergs {
        actions.push(EventActionConfig::SpawnScenarioObject(
            ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: id.to_string(),
                    name: id.to_string(),
                    position,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: "base/ice".into(),
                    kind: KIND_ICE.into(),
                    destroy_sound: Some(AssetRef::from("base/sounds/destroy_rock.wav")),
                    radius: Meters(radius),
                    texture: AssetRef::from(assets.asteroid_texture.clone()),
                    initial_velocity: MetersPerSecond3::ZERO,
                    seed: Some(seed),
                    lock_signature: None,
                }),
            },
        ));
    }

    match cfg.mode {
        Mode::Decorative => {
            actions.push(EventActionConfig::SpawnScenarioObject(
                ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: "decorative_ice_field".to_string(),
                        name: "Decorative Ice Field".to_string(),
                        position: Meters3::ZERO,
                        rotation: Quat::from_rotation_z(0.18),
                    },
                    kind: ScenarioObjectKind::IceField(IceFieldConfig {
                        seed: 707,
                        volume: ScatterVolume::Ellipsoid {
                            radii: Meters3::new(420.0, 140.0, 420.0),
                        },
                        count: cfg.count,
                        min_piece_radius: Meters(1.0),
                        max_piece_radius: Meters(4.0),
                        fade_start: Meters(720.0),
                        fade_end: Meters(1_380.0),
                    }),
                },
            ));
        }
        Mode::Physics => {
            // Deterministic scatter of real small physics KIND_ICE asteroids
            // inside the same 420x140x420m ellipsoid for direct perf comparison.
            let mut state: u64 = 707 ^ 0x517c_c1b7_2722_0a95;
            let mut next_f32 = || -> f32 {
                state = state.wrapping_add(0x9e37_79b9_7f4a_7c15);
                let mut z = state;
                z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
                z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
                (((z ^ (z >> 31)) >> 40) as f32) * (1.0 / 16_777_216.0)
            };
            for i in 0..cfg.count {
                let z_u = next_f32() * 2.0 - 1.0;
                let phi = next_f32() * std::f32::consts::TAU;
                let r_dir = (1.0 - z_u * z_u).max(0.0).sqrt();
                let rad = next_f32().cbrt();
                let pos = Meters3::new(
                    r_dir * phi.cos() * rad * 420.0,
                    z_u * rad * 140.0,
                    r_dir * phi.sin() * rad * 420.0,
                );
                // Keep spawn origin around the player clear so asteroids don't eject the ship.
                if pos.get().distance(Vec3::new(0.0, 0.0, 340.0)) < 65.0 {
                    continue;
                }
                let radius = 0.6 + next_f32().powf(1.65) * 1.6;
                actions.push(EventActionConfig::SpawnScenarioObject(
                    ScenarioObjectConfig {
                        base: BaseScenarioObjectConfig {
                            id: format!("phys_ice_{i}"),
                            name: format!("Ice Chunk {i}"),
                            position: pos,
                            rotation: Quat::IDENTITY,
                        },
                        kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                            design: "base/ice".into(),
                            kind: KIND_ICE.into(),
                            destroy_sound: Some(AssetRef::from("base/sounds/destroy_rock.wav")),
                            radius: Meters(radius),
                            texture: AssetRef::from(assets.asteroid_texture.clone()),
                            initial_velocity: MetersPerSecond3::ZERO,
                            seed: Some(1_000 + i),
                            lock_signature: None,
                        }),
                    },
                ));
            }
        }
    }

    let scenario = ScenarioConfig {
        description: "Decorative ice field visual and performance proof.".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "ice_field_proof".to_string(),
            "Ice Field Proof".to_string(),
            assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    };
    commands.trigger(LoadScenario::strict(scenario));
}

#[cfg(feature = "debug")]
fn capture_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    const SHOT_CLOSEUP: &str = "ice-field-01-closeup.png";
    const SHOT_FADE: &str = "ice-field-02-fade.png";

    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load decorative ice field scene")
        .enter(GameStates::Loading)
        .until(and(scenario_is_built(), player_ship_present()))
        .deadline(45.0)
        .add()
        .step("settle scene and verify non-physics invariants")
        .on_enter(hide_hud)
        .until(elapsed(0.8))
        .add()
        .step("capture closeup inside ice field beside large physics icebergs")
        .on_enter(|world| {
            let roots: Vec<Entity> = world
                .query_filtered::<Entity, With<IceFieldMarker>>()
                .iter(world)
                .collect();
            assert_eq!(roots.len(), 1, "expected exactly 1 IceFieldMarker root");
            let root = roots[0];
            assert!(
                world.get::<RigidBody>(root).is_none()
                    && world.get::<Collider>(root).is_none()
                    && world.get::<LockSignature>(root).is_none(),
                "IceField root must carry no RigidBody, Collider, or LockSignature"
            );
            let chunks: Vec<Entity> = world
                .query_filtered::<Entity, With<ScatterChunkMesh>>()
                .iter(world)
                .collect();
            assert!(
                !chunks.is_empty() && chunks.len() <= 36,
                "expected compact GPU chunk count in 1..=36, got {}",
                chunks.len()
            );
            for chunk in &chunks {
                assert!(
                    world.get::<RigidBody>(*chunk).is_none()
                        && world.get::<Collider>(*chunk).is_none()
                        && world.get::<LockSignature>(*chunk).is_none(),
                    "ScatterChunkMesh child must carry no physics or radar components"
                );
            }
            info!(
                "ice field verified: 1 root, {} GPU chunk meshes, 0 scatter colliders",
                chunks.len()
            );
            shoot(world, SHOT_CLOSEUP);
        })
        .until(shot_written(SHOT_CLOSEUP))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("pull camera out across fade band to prove smooth distance shrink")
        .on_enter(|world| {
            // 1,160m from field center: front shards near ~750m stay visible
            // while far shards past ~1,380m shrink cleanly to zero.
            pose_camera(world, Meters3::new(180.0, 260.0, 1_120.0), Meters3::ZERO);
        })
        .until(elapsed(0.4))
        .add()
        .step("capture distance fade shot")
        .on_enter(|world| shoot(world, SHOT_FADE))
        .until(shot_written(SHOT_FADE))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}

#[cfg(feature = "debug")]
fn benchmark_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    const SETTLE_FRAMES: u32 = 30;
    const SAMPLE_FRAMES: usize = 120;

    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load benchmark scene")
        .enter(GameStates::Loading)
        .until(and(scenario_is_built(), player_ship_present()))
        .deadline(120.0)
        .add()
        .step("sample 120 settled frames")
        .on_enter(|world| {
            hide_hud(world);
            let ready_ms = world.resource::<RunConfig>().started_at.elapsed().as_secs_f64() * 1000.0;
            info!("ICE_BENCH ready_ms={ready_ms:.1}");
            world.insert_resource(BenchState {
                settle_frames: 0,
                last_frame: None,
                frame_ms: Vec::with_capacity(SAMPLE_FRAMES),
                done: false,
            });
        })
        .each(|world, _, _| {
            let now = Instant::now();
            let completed_samples = {
                let mut state = world.resource_mut::<BenchState>();
                if state.settle_frames < SETTLE_FRAMES {
                    state.settle_frames += 1;
                    state.last_frame = Some(now);
                    return;
                }
                if let Some(prev) = state.last_frame.replace(now) {
                    state
                        .frame_ms
                        .push(now.duration_since(prev).as_secs_f64() * 1000.0);
                }
                if state.frame_ms.len() >= SAMPLE_FRAMES && !state.done {
                    state.done = true;
                    Some(state.frame_ms.clone())
                } else {
                    None
                }
            };
            if let Some(mut sorted) = completed_samples {
                sorted.sort_by(f64::total_cmp);
                let mean = sorted.iter().sum::<f64>() / sorted.len() as f64;
                let p50 = sorted[sorted.len() / 2];
                let p95 = sorted[(sorted.len() * 95) / 100];
                let p99 = sorted[(sorted.len() * 99) / 100];
                let fps = 1000.0 / mean.max(1e-6);

                let cfg = *world.resource::<RunConfig>();
                let entities = world.entities().len();
                let colliders = world.query::<&Collider>().iter(world).count();
                let rigid_bodies = world.query::<&RigidBody>().iter(world).count();
                let chunks = world.query::<&ScatterChunkMesh>().iter(world).count();
                println!(
                    "ICE_BENCH mode={:?} count={} entities={} rigid_bodies={} colliders={} chunks={} \
                     mean_ms={mean:.3} p50_ms={p50:.3} p95_ms={p95:.3} p99_ms={p99:.3} fps={fps:.1}",
                    cfg.mode, cfg.count, entities, rigid_bodies, colliders, chunks
                );
            }
        })
        .until(resource_where::<BenchState>(|s| s.done))
        .deadline(120.0)
        .add()
}
