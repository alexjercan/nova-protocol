//! screenshot_combat_hud: the HUD showcase, shot over the ship's shoulder mid
//! fight.
//!
//! Ships `feature-hud.png` (the near shoulder, hull in frame) and
//! `wiki-hud.png` (the wider reference from the other side). Both are the same
//! beat - weapons up, combat lock latched, the player's turret firing - from two
//! pinned cameras, with every situational readout up.
//!
//! Two run modes, both under the autopilot (`NOVA_AUTOPILOT`):
//! - `NOVA_AUTOPILOT=1` alone: the smoke path - reach Playing, drive the whole
//!   script, exit clean, capturing nothing.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also capture the shots (staged under
//!   `NOVA_CAPTURE_DIR`).
//!
//! Capture (windowed, real GPU):
//! ```text
//! NOVA_CAPTURE_DIR=target/shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example screenshot_combat_hud --features debug
//! ```
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example screenshot_combat_hud --features debug
//! # look for: `nova harness: reached Playing`, `autopilot: cycle complete, no panic`
//! ```

#[path = "shared/hollow.rs"]
mod hollow;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;
use nova_ui::prelude::{SelectedUiTheme, HARDWARE_THEME_ID};

#[derive(Parser)]
#[command(name = "screenshot_combat_hud")]
#[command(version = "1.0.0")]
#[command(about = "Capture the HUD showcase over the ship's shoulder in a fight. Autopilot-only: both framings are scripted camera poses", long_about = None)]
struct Cli {
    /// Capture friendly, neutral and hostile team indicators.
    #[arg(long)]
    team_indicators: bool,
    /// Capture enemy-anchored stealth/detection indicators (unaware, suspicious, detected).
    #[arg(long)]
    detection_indicators: bool,
}

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(move |app: &mut App| {
            if cli.team_indicators {
                app.add_systems(OnEnter(GameAssetsStates::Loaded), load_team_indicators);
            } else if cli.detection_indicators {
                app.add_systems(OnEnter(GameAssetsStates::Loaded), load_detection_indicators);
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
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_plugins(if cli.team_indicators {
            team_indicators_script()
        } else if cli.detection_indicators {
            detection_indicators_script()
        } else {
            combat_hud_script()
        });
        if (cli.team_indicators || cli.detection_indicators) && capturing() {
            app.add_systems(
                PostUpdate,
                (|mut docks: Query<&mut Visibility, With<KeybindDockMarker>>| {
                    for mut visibility in &mut docks {
                        *visibility = Visibility::Hidden;
                    }
                })
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
            );
        }
        // Only under the script (`NOVA_AUTOPILOT`, named literally - the
        // harness re-exports `CAPTURE_ENV` but not the autopilot's own): a
        // plain run is the owner flying this set, and a pinned ship cannot be
        // flown.
        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.add_systems(
                Update,
                hollow::pin_player.run_if(resource_exists::<hollow::HoldStation>),
            );
        }
    }

    app.run()
}

fn load_team_indicators(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    sections: Res<GameSections>,
    ships: Res<GameShipDesigns>,
) {
    let mut scene = hollow::ambush_hollow(&game_assets, &sections, &ships);
    scene.events[0].actions.retain_mut(|action| {
        let EventActionConfig::SpawnScenarioObject(object) = action else {
            return true;
        };
        let ScenarioObjectKind::Spaceship(ship) = &mut object.kind else {
            return true;
        };
        let (x, allegiance) = match object.base.id.as_str() {
            hollow::PLAYER_ID => return true,
            "hollow_wing_a" => (-82.0, Allegiance::Player),
            "hollow_wing_b" => (0.0, Allegiance::Neutral),
            hollow::RAIDER_ID => (82.0, Allegiance::Enemy),
            _ => return false,
        };
        object.base.position = Meters3::new(x, 0.0, -380.0);
        object.base.rotation = Quat::from_rotation_y(2.6);
        ship.allegiance = Some(allegiance);
        ship.controller = SpaceshipController::None;
        true
    });
    commands.trigger(LoadScenario::strict(scene));
}

#[cfg(feature = "debug")]
fn team_indicators_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    const SHOT: &str = "howto-combat-markers.png";
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the team indicator range")
        .enter(GameStates::Loading)
        .until(and(
            scenario_is_built(),
            and(player_ship_present(), scenario_camera_present()),
        ))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("frame the three ships")
        .on_enter(|world| {
            hollow::hud_instrument(world);
            world.resource_mut::<bevy::ui::UiScale>().0 = 1.5;
            hollow::pose(
                world,
                Meters3::new(0.0, 65.0, -205.0),
                Meters3::new(0.0, 0.0, -380.0),
            );
        })
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("capture the team indicators")
        .on_enter(|world| shoot(world, SHOT))
        .until(shot_written(SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}

fn load_detection_indicators(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    sections: Res<GameSections>,
    ships: Res<GameShipDesigns>,
) {
    let mut scene = hollow::ambush_hollow(&game_assets, &sections, &ships);
    scene.events[0].actions.retain_mut(|action| {
        let EventActionConfig::SpawnScenarioObject(object) = action else {
            return true;
        };
        let ScenarioObjectKind::Spaceship(ship) = &mut object.kind else {
            return true;
        };
        let (x, controller) = match object.base.id.as_str() {
            hollow::PLAYER_ID => return true,
            // Left: unaware hostile (no AIDetection buildup -> clean red triangle).
            "hollow_wing_a" => (-82.0, SpaceshipController::None),
            // Center: slow detection timer -> ~40-50% amber '?' filling meter at capture.
            "hollow_wing_b" => (
                0.0,
                SpaceshipController::AI(AIControllerConfig {
                    detection_seconds: Some(6.0),
                    leash: Some(Meters(10.0)),
                    ..Default::default()
                }),
            ),
            // Right: fast detection timer -> 100% red '! DETECTED' at capture.
            hollow::RAIDER_ID => (
                82.0,
                SpaceshipController::AI(AIControllerConfig {
                    detection_seconds: Some(1.0),
                    leash: Some(Meters(10.0)),
                    ..Default::default()
                }),
            ),
            _ => return false,
        };
        object.base.position = Meters3::new(x, 0.0, -380.0);
        object.base.rotation = Quat::from_rotation_y(2.6);
        ship.allegiance = Some(Allegiance::Enemy);
        ship.controller = controller;
        true
    });
    commands.trigger(LoadScenario::strict(scene));
}

#[cfg(feature = "debug")]
fn detection_indicators_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates>
{
    const SHOT_PHOSPHOR: &str = "detection-indicators-phosphor.png";
    const SHOT_HARDWARE: &str = "detection-indicators-hardware.png";
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the detection indicator range")
        .enter(GameStates::Loading)
        .until(and(
            scenario_is_built(),
            and(player_ship_present(), scenario_camera_present()),
        ))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("frame the three hostile ships and let AI detection climb")
        .on_enter(|world| {
            hollow::hold_station(world);
            hollow::hud_instrument(world);
            hollow::pose(
                world,
                Meters3::new(0.0, 65.0, -205.0),
                Meters3::new(0.0, 0.0, -380.0),
            );
        })
        .until(elapsed(2.4))
        .add()
        .step("assert per-enemy detection indicators and zero top banner")
        .on_enter(|world| {
            let mut names = world.query::<&Name>();
            assert!(
                !names
                    .iter(world)
                    .any(|n| n.as_str() == "DetectionWarningHUD"),
                "top-center DetectionWarningHUD must not exist"
            );
            let mut labels =
                world.query_filtered::<&Text, With<AllegianceMarkerDetectionLabelMarker>>();
            let texts: Vec<&str> = labels.iter(world).map(|t| t.0.as_str()).collect();
            assert!(
                texts.contains(&"?"),
                "expected a suspicious '?' enemy indicator, got {texts:?}"
            );
            assert!(
                texts.contains(&"! DETECTED"),
                "expected a '! DETECTED' enemy indicator, got {texts:?}"
            );
        })
        .until(frames(1))
        .add()
        .step("capture phosphor detection indicators")
        .on_enter(|world| shoot(world, SHOT_PHOSPHOR))
        .until(shot_written(SHOT_PHOSPHOR))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("switch to hardware theme")
        .on_enter(|world| {
            world.resource_mut::<SelectedUiTheme>().0 = HARDWARE_THEME_ID.to_string();
        })
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("capture hardware detection indicators")
        .on_enter(|world| shoot(world, SHOT_HARDWARE))
        .until(shot_written(SHOT_HARDWARE))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}

fn custom_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
}

fn load_scene(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    sections: Res<GameSections>,
    ships: Res<GameShipDesigns>,
) {
    commands.trigger(LoadScenario::strict(hollow::ambush_hollow(
        &game_assets,
        &sections,
        &ships,
    )));
}

/// Raise, latch, fire, then pose and shoot each showcase framing.
///
/// Every capture is its OWN step held until the PNG is on disk: Bevy services
/// one primary-window capture per frame, so the rule is structural here rather
/// than a guard inside a shared step.
#[cfg(feature = "debug")]
fn combat_hud_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the hollow")
        .enter(GameStates::Loading)
        .until(player_ship_present())
        .deadline(30.0)
        .add()
        // Hold the player on the station the set is measured from, drift the
        // lock subject, and give the AI flights their engage grace plus a beat:
        // a fight that opens on parked hulls reads as a diorama.
        .step("settle the hollow")
        .on_enter(|world| {
            hollow::hold_station(world);
            hollow::nudge_raider(world);
        })
        .until(elapsed(hollow::ENGAGE_DELAY + 1.5))
        .add()
        // Raise weapons (RMB), then hold radar (CTRL) a beat later - the natural
        // order. At the hold threshold the radar latches the combat slot on the
        // raider and the reticle + inset come up.
        .step("raise the weapons")
        .on_enter(hollow::raise_stance)
        .until(elapsed(0.3))
        .add()
        .step("latch the combat lock")
        .on_enter(hollow::hold_radar)
        .each(hollow::centre_raider())
        .until(elapsed(1.8))
        .add()
        // Guns live: the player's own turret streams tracers at the locked
        // raider, so the frames have the player's fire in them and not just the
        // AI's.
        .step("open fire")
        .on_enter(hollow::open_fire)
        .until(elapsed(0.8))
        .add()
        // The fight from the ship's shoulder: every situational readout up with
        // the hull in frame.
        .step("frame the HUD showcase")
        .on_enter(|world| {
            hollow::pose(
                world,
                Meters3::new(50.0, 16.0, 70.0),
                Meters3::new(0.0, 4.0, -140.0),
            )
        })
        .until(elapsed(0.4))
        .add()
        .step("capture the HUD in combat")
        .on_enter(move |world| {
            hollow::hud_instrument(world);
            shoot(world, "feature-hud.png");
        })
        .until(shot_written("feature-hud.png"))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("frame the HUD reference")
        .on_enter(|world| {
            hollow::pose(
                world,
                Meters3::new(-60.0, 28.0, 50.0),
                Meters3::new(0.0, 2.0, -160.0),
            )
        })
        .until(elapsed(0.4))
        .add()
        .step("capture the HUD reference")
        .on_enter(move |world| {
            hollow::hud_instrument(world);
            shoot(world, "wiki-hud.png");
        })
        .until(shot_written("wiki-hud.png"))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}
