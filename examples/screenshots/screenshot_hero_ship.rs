//! screenshot_hero_ship: the drydock's hero interceptor, close.
//!
//! Loads "Drydock drift" (`shared/drydock.rs`) and poses one three-quarter
//! beauty pass on the hero hull, near enough that its sections read.
//!
//! Ships one manifest image: `wiki-sections`.
//!
//! Two run modes, both under the autopilot (`NOVA_AUTOPILOT`):
//! - `NOVA_AUTOPILOT=1` alone: the smoke path - walk the framing, exit clean,
//!   capturing nothing.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also capture the shot (staged under
//!   `NOVA_CAPTURE_DIR`).
//!
//! Capture (windowed, real GPU):
//! ```text
//! NOVA_CAPTURE_DIR=target/shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example screenshot_hero_ship --features debug
//! ```
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example screenshot_hero_ship --features debug
//! # look for: `nova harness: reached Playing`, `autopilot: cycle complete, no panic`
//! ```

#[path = "shared/drydock.rs"]
mod drydock;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "screenshot_hero_ship")]
#[command(version = "1.0.0")]
#[command(about = "The drydock's hero interceptor, close enough for its sections to read. Autopilot-only: a posed set behind a scripted camera", long_about = None)]
struct Cli {
    /// Capture three BUILD landing page angles of a ship being refitted.
    #[arg(long)]
    landing_build: bool,
}

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(move |app: &mut App| {
            if cli.landing_build {
                app.add_systems(OnEnter(GameAssetsStates::Loaded), load_refit_scene);
            } else {
                custom_plugin(app);
            }
        })
        .build();

    #[cfg(feature = "debug")]
    {
        // Probe wiring (each plugin is inert without its NOVA_PROBE_* env):
        // run timeline + engine-bound invariants, so `probe run` grades this
        // example instead of asserting nothing. No frame-time capture - the
        // walk is a sequence of posed framings with no steady-state window,
        // so a captured fps would measure the script, not the engine.
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        // Clean frames at a known 16:9: force the window size, drop the dev
        // overlays and the HUD chrome (this set carries no player HUD, so the
        // fps/version bar is just clutter).
        app.add_systems(
            Startup,
            (force_capture_resolution, hide_dev_overlays, hide_hud),
        );
        // The scene is posed, so it must not drift under the framing - but only
        // on a capture run, so a plain `cargo run` keeps its physics and the
        // yard really does drift.
        app.add_systems(Update, freeze_bodies.run_if(capturing));
        if cli.landing_build {
            app.add_plugins(landing_build_script());
        } else {
            app.add_plugins(
                nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
                    // The scene is live once the loader has spawned its camera;
                    // posing before that poses nothing.
                    .step("wait for the drydock scene")
                    .enter(GameStates::Loading)
                    .until(and(
                        state_is(GameStates::Playing),
                        scenario_camera_present(),
                    ))
                    .deadline(STEP_DEADLINE_SECS)
                    .add()
                    // The hero, close: a three-quarter beauty pass where the hull's
                    // sections read.
                    .step("frame wiki-sections.png")
                    .on_enter(|world: &mut World| {
                        pose_camera(
                            world,
                            Meters3::new(70.0, 25.0, 90.0),
                            Meters3::new(0.0, 2.0, 0.0),
                        );
                    })
                    .until(frames(SETTLE_FRAMES))
                    .add()
                    // The shot step holds until the PNG is on disk, so nothing can
                    // move the camera out from under a pending write.
                    .step("shoot wiki-sections.png")
                    .on_enter(|world: &mut World| shoot(world, "wiki-sections.png"))
                    .until(shot_written("wiki-sections.png"))
                    .deadline(SHOT_DEADLINE_SECS)
                    .add(),
            );
        }
    }

    app.run()
}

fn custom_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
}

fn load_scene(mut commands: Commands, game_assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    commands.trigger(LoadScenario::strict(drydock::drydock_drift(
        &game_assets,
        &ships,
    )));
}

fn load_refit_scene(mut commands: Commands, game_assets: Res<GameAssets>) {
    let mut actions = vec![
        EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "refit_ship".into(),
                name: "Line Warship".into(),
                position: Meters3::ZERO,
                rotation: Quat::from_rotation_y(-1.06),
            },
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                controller: SpaceshipController::None,
                design: ShipDesignSource::prototype("base/line_warship"),
                look: ShipLook::styled("base/industrial"),
                ..default()
            }),
        }),
        EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "refit_planet".into(),
                name: "Ice World".into(),
                position: Meters3::new(700.0, -1350.0, -4600.0),
                rotation: Quat::from_rotation_y(0.7),
            },
            kind: ScenarioObjectKind::Planet(PlanetConfig::new(
                PlanetType::IceWorld,
                Meters(1400.0),
                drydock::PLANETOID_SEED,
                drydock::PLANETOID_MASS,
            )),
        }),
    ];
    for (id, position, radius, seed) in [
        (
            "refit_rock_high",
            Meters3::new(190.0, 61.0, -470.0),
            5.0,
            291,
        ),
        (
            "refit_rock_low",
            Meters3::new(311.0, -372.0, -620.0),
            7.0,
            585,
        ),
    ] {
        actions.push(EventActionConfig::SpawnScenarioObject(
            ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: id.into(),
                    name: "Rock Asteroid".into(),
                    position,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: "base/rock".into(),
                    radius: Meters(radius),
                    texture: game_assets.asteroid_texture.clone().into(),
                    kind: KIND_ROCK.into(),
                    destroy_sound: None,
                    initial_velocity: MetersPerSecond3::ZERO,
                    seed: Some(seed),
                    lock_signature: None,
                }),
            },
        ));
    }
    actions.extend(ThreePointRig::around("refit_light", Meters3::ZERO, 1.0).actions());
    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "A Line Warship with cladding removed for refit over an ice world.".into(),
        events: vec![ScenarioEventConfig {
            name: EventConfig::OnStart,
            label: None,
            position: None,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "landing_build",
            "Landing Page Refit",
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

#[cfg(feature = "debug")]
fn open_refit_panel(world: &mut World) {
    let ship_from_world = world
        .query_filtered::<&GlobalTransform, With<SpaceshipRootMarker>>()
        .single(world)
        .expect("the refit scene has one ship")
        .affine()
        .inverse();
    let mut plates = world.query_filtered::<(Entity, &GlobalTransform), With<ShipSkinMarker>>();
    // This camera-facing strip covers about a third of the ship's length.
    // Coordinates here are in ship-local grid cells.
    let patch: Vec<_> = plates
        .iter(world)
        .filter_map(|(entity, transform)| {
            let cell = ship_from_world.transform_point3(transform.translation());
            (cell.x > 0.5 && (-6.0..=0.0).contains(&cell.z)).then_some(entity)
        })
        .collect();
    assert!(
        !patch.is_empty(),
        "the refit scene must expose a cladding patch"
    );
    for entity in patch {
        world.despawn(entity);
    }
}

#[cfg(feature = "debug")]
fn landing_build_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let mut script = nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("wait for the painted refit ship and camera")
        .enter(GameStates::Loading)
        .until(and(
            scenario_is_built(),
            and(
                scenario_camera_present(),
                any_entity::<With<ShipSkinMarker>>(),
            ),
        ))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("remove the cladding over the work area")
        .on_enter(open_refit_panel)
        .until(frames(SETTLE_FRAMES))
        .add();

    for (path, eye, aim) in [
        (
            "landing-build-a.png",
            Meters3::new(-29.0, 83.0, 234.0),
            Meters3::new(-65.0, 0.0, 0.0),
        ),
        (
            "landing-build-b.png",
            Meters3::new(-54.0, 61.0, 237.0),
            Meters3::new(-66.0, 0.0, 0.0),
        ),
        (
            "landing-build-c.png",
            Meters3::new(-29.0, 63.0, 230.0),
            Meters3::new(-65.0, 0.0, 0.0),
        ),
    ] {
        script = script
            .step(format!("frame {path}"))
            .on_enter(move |world| pose_camera(world, eye, aim))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("capture {path}"))
            .on_enter(move |world| shoot(world, path))
            .until(shot_written(path))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
    }
    script
}
