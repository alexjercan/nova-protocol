//! screenshot_combat_wide: the exchange, shot wide with the HUD out of the way.
//!
//! Ships `wiki-combat.png` (the whole hollow across the fire line) and
//! `news-090-combat-readability.png` (the receiving end, back down the stream at
//! the raider taking rounds).
//!
//! The HUD goes cinematic first: the camera leaves the player, so the chrome
//! would be reading a ship the frame is no longer with. Both framings are on the
//! PLAYER's tracer stream, not on the AI pairs - the AI holds a 1 km
//! standoff well outside this framing, while the player's fire crosses 340 m
//! of open hollow into a hull.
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
//!   cargo run --example screenshot_combat_wide --features debug
//! ```
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example screenshot_combat_wide --features debug
//! # look for: `nova harness: reached Playing`, `autopilot: cycle complete, no panic`
//! ```

#[path = "shared/hollow.rs"]
mod hollow;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "screenshot_combat_wide")]
#[command(version = "1.0.0")]
#[command(about = "Capture the wide exchange and the readability shot. Autopilot-only: both framings are scripted camera poses", long_about = None)]
struct Cli {
    /// Capture the landing page fight with both ships in view.
    #[arg(long, conflicts_with = "hands_off")]
    landing_fight: bool,
    /// Record a point-defense intercept from the Hands Off lesson.
    #[arg(long)]
    hands_off: bool,
}

#[cfg(feature = "debug")]
const INTERCEPT_LOOP: &str = "howto-combat-intercept";
#[cfg(feature = "debug")]
const INTERCEPT_RECORD_RANGE: Meters = Meters(1550.0);

#[cfg(feature = "debug")]
#[derive(Resource)]
struct TrackedTorpedo {
    entity: Entity,
    intercepted: bool,
}

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    let builder = AppBuilder::new();
    let mut app = if cli.hands_off {
        builder
            .with_startup_scenario(Some(StartupScenario::Id("base/practice_hands_off".into())))
            .build()
    } else {
        builder
            .with_game_plugins(|app: &mut App| {
                app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
            })
            .build()
    };

    #[cfg(feature = "debug")]
    {
        // Probe wiring (each plugin is inert without its NOVA_PROBE_* env):
        // run timeline + engine-bound invariants, so `probe run` grades this
        // example instead of asserting nothing. No frame-time capture - the
        // walk is a sequence of posed framings with no steady-state window,
        // so a captured fps would measure the script, not the engine.
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        if cli.hands_off {
            app.add_plugins(nova_protocol::nova_debug::harness::LoopCapturePlugin::default());
            app.add_plugins(hands_off_script());
            app.add_observer(
                |killed: On<TorpedoKilled>, mut shot: Option<ResMut<TrackedTorpedo>>| {
                    if let Some(shot) = shot.as_mut().filter(|shot| shot.entity == killed.torpedo) {
                        shot.intercepted = killed.death == TorpedoDeathType::Damage;
                    }
                },
            );
        } else {
            app.add_plugins(combat_wide_script(cli.landing_fight));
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

/// Raise, latch, fire, then pose and shoot each wide framing.
///
/// Every capture is its OWN step held until the PNG is on disk: Bevy services
/// one primary-window capture per frame, so the rule is structural here rather
/// than a guard inside a shared step.
#[cfg(feature = "debug")]
fn combat_wide_script(
    landing_fight: bool,
) -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let script = nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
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
        .add();

    if landing_fight {
        return script
            .step("frame both ships for the landing page")
            .on_enter(|world| {
                hollow::hud_cinematic(world);
                let raider = hollow::raider_position(world);
                let aim = raider.0 * 0.5;
                let across = raider.0.cross(Vec3::Y).normalize();
                let eye = aim + (across + Vec3::Y * 0.28) * raider.0.length() * 0.85;
                hollow::pose(world, Meters3(eye), Meters3(aim));
            })
            .until(elapsed(0.25))
            .add()
            .step("capture the landing fight")
            .on_enter(|world| shoot(world, "landing-fight.png"))
            .until(shot_written("landing-fight.png"))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
    }

    script
        .step("frame the exchange")
        .on_enter(|world| {
            hollow::hud_cinematic(world);
            hollow::pose(
                world,
                Meters3::new(90.0, 25.0, 60.0),
                Meters3::new(0.0, 3.0, -140.0),
            );
        })
        .until(elapsed(0.5))
        .add()
        .step("capture the exchange")
        .on_enter(move |world| shoot(world, "wiki-combat.png"))
        .until(shot_written("wiki-combat.png"))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        // The receiving end: past the raider's shoulder back down the stream, so
        // the frame is bullets, impact flashes and a hull taking them.
        .step("frame the readability shot")
        .on_enter(|world| {
            // Off the LIVE raider, not its spawn point: it drifts, and a stream
            // of turret rounds pushes it further - by this beat it is a good
            // 100 m off, which throws a camera 100 m away clean off the
            // subject.
            let raider = hollow::raider_position(world);
            hollow::pose(world, raider + Meters3::new(-120.0, 35.0, 80.0), raider)
        })
        .until(elapsed(0.5))
        .add()
        .step("capture the readability shot")
        .on_enter(move |world| shoot(world, "news-090-combat-readability.png"))
        .until(shot_written("news-090-combat-readability.png"))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}

#[cfg(feature = "debug")]
fn hands_off_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the Hands Off lesson")
        .enter(GameStates::Loading)
        .until(and(scenario_is_built(), player_ship_present()))
        .deadline(30.0)
        .add()
        .step("wait for a torpedo to reach the point-defense approach")
        .until(std::sync::Arc::new(|world| {
            incoming_torpedo(world)
                .is_some_and(|(_, _, gap)| gap.length() < INTERCEPT_RECORD_RANGE.0)
        }))
        .deadline(90.0)
        .add()
        .step("film the incoming torpedo and its intercept")
        .on_enter(|world| {
            let (entity, player_at, gap) =
                incoming_torpedo(world).expect("the incoming torpedo left before capture");
            let forward = gap.normalize();
            let across = forward.cross(Vec3::Y).normalize();
            // Look down the approach from beside the torpedo's flight path.
            let eye = player_at + forward * 1400.0 + across * 130.0 + Vec3::Y * 80.0;
            let aim = player_at + forward * 250.0;
            hide_hud(world);
            hollow::pose(world, Meters3(eye), Meters3(aim));
            world.insert_resource(TrackedTorpedo {
                entity,
                intercepted: false,
            });
            loop_start(world, INTERCEPT_LOOP);
        })
        .until(std::sync::Arc::new(|world| {
            world.resource::<TrackedTorpedo>().intercepted
        }))
        .deadline(4.2)
        .add()
        .step("hold on the intercept flash")
        .until(elapsed(0.75))
        .add()
        .step("write the intercept loop")
        .on_enter(|world| loop_end(world, INTERCEPT_LOOP))
        .until(loop_written(INTERCEPT_LOOP))
        .deadline(60.0)
        .add()
}

/// Return the closest torpedo aimed at the player, with positions in meters.
#[cfg(feature = "debug")]
fn incoming_torpedo(world: &World) -> Option<(Entity, Vec3, Vec3)> {
    let player = hollow::player_root_ref(world)?;
    let player_at = world.get::<GlobalTransform>(player)?.translation();
    world
        .try_query_filtered::<
            (Entity, &TorpedoTargetEntity, &GlobalTransform),
            With<TorpedoProjectileMarker>,
        >()?
        .iter(world)
        .filter(|(_, target, _)| target.0 == player)
        .map(|(entity, _, pose)| (entity, pose.translation() - player_at))
        .min_by(|(_, a), (_, b)| a.length_squared().total_cmp(&b.length_squared()))
        .map(|(entity, gap)| {
            (entity, Meters3::from_engine(player_at).0, Meters3::from_engine(gap).0)
        })
}
