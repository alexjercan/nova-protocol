//! screenshot_radar_lock: the weapons-lowered NAV radar latching a beacon
//! downrange.
//!
//! Ships `tutorial-radar-lock.png` (the latch, from the game's own follow
//! camera) and `wiki-radar.png` (the same latch from a tighter, lower camera,
//! with the instrument as the subject).
//!
//! The set is a corvette in open space with a nav beacon roughly 7.5 km
//! ahead. Nothing flies: the lock is the whole example.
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
//!   cargo run --example screenshot_radar_lock --features debug
//! ```
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example screenshot_radar_lock --features debug
//! # look for: `nova harness: reached Playing`, `autopilot: cycle complete, no panic`
//! ```

#[path = "shared/kit.rs"]
mod kit;

use std::collections::BTreeMap;

use bevy::prelude::*;
use clap::Parser;
#[cfg(feature = "debug")]
use nova_debug::prelude::capturing;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "screenshot_radar_lock")]
#[command(version = "1.0.0")]
#[command(about = "Capture the nav radar latching a beacon downrange. Autopilot-only: the script holds the radar gesture and poses the instrument shot", long_about = None)]
struct Cli;

#[cfg(feature = "debug")]
const LOCK_LOOP: &str = "lock-dwell";

/// Scenario id of the player's ship.
const PLAYER_ID: &str = "nav_player";
/// Where the ship sits: up, out and roughly 7.5 km short of the beacon, so
/// the bracket has open sky around it.
const START_POSITION: Meters3 = Meters3::new(0.0, -600.0, 7_540.0);

/// The nav beacon: the travel lock's subject. Sitting a long way downrange is
/// the point - a destination a few tens of meters off the nose puts its bracket
/// over the player's own hull, which is exactly what this framing must not do.
const BEACON_ID: &str = "nav_beacon";
/// Far enough ahead that the lock reads as a destination rather than as traffic.
const BEACON_POSITION: Meters3 = Meters3::new(0.0, 0.0, -460.0);
/// Radar signature; lock range is 30 times it (a pure ratio), so 12 km here.
/// The default 200 m (6 km of reach) is short of this range, so the beacon
/// authors the range the shot needs, the way the doc comment on the field asks.
const BEACON_SIGNATURE: Meters = Meters(400.0);

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(custom_plugin).build();

    #[cfg(feature = "debug")]
    {
        // Probe wiring (each plugin is inert without its NOVA_PROBE_* env):
        // run timeline + engine-bound invariants, so `probe run` grades this
        // example instead of asserting nothing. No frame-time capture - the
        // walk is a sequence of posed framings with no steady-state window,
        // so a captured fps would measure the script, not the engine.
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(nova_protocol::nova_debug::harness::LoopCapturePlugin::default());
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_plugins(radar_script());
    }

    app.run()
}

fn custom_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_scene);
}

fn load_scene(mut commands: Commands, game_assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    commands.trigger(LoadScenario::strict(nav_approach(&game_assets, &ships)));
}

/// The set: a parked corvette, a beacon 7.5 km downrange and a corridor of
/// rocks between them.
fn nav_approach(game_assets: &GameAssets, ships: &GameShipDesigns) -> ScenarioConfig {
    let player = ship(
        PLAYER_ID,
        "Player Ship",
        START_POSITION,
        // Square with the world, NOT nosed at the beacon: the script turns the
        // look onto the beacon before the sweep, because the radar picks the
        // body under the screen centre, and the start offset keeps the beacon
        // clear of the player's own hull in frame.
        Quat::IDENTITY,
        SpaceshipController::Player(PlayerControllerConfig {
            input_mapping: BTreeMap::new(),
            docked_at: None,
        }),
        None,
        kit::catalog_ship(ships, "base/interceptor"),
    );

    // The corridor: big rocks downrange, so the shot has something with
    // parallax in it instead of an empty starfield.
    //
    // LIFTED OFF THE CENTRE RAY, because the radar commits to the NEAREST
    // lockable body under the screen centre, and a rock is as lockable as a
    // beacon: any rock between the camera and the beacon takes the lock and
    // the sweep never designates its subject. A ring centred on the origin and
    // spread 1.6 km either side of the beacon's plane puts rocks AT the ray's
    // own height, which is how `hollow_far_1` stole the designation.
    //
    // Centred 2 km up with a 1 km spread, the nearest rock stands 1.6 km above
    // the camera-to-beacon line, far outside the pick tolerance at any range
    // in the set. The set is then a property of the geometry rather than of
    // the seed.
    let corridor = kit::NearField {
        id_prefix: "hollow_far_",
        count: 26,
        seed: 90727,
        center: Meters3::new(0.0, 2_000.0, 0.0),
        distance: (Meters(2_000.0), Meters(4_500.0)),
        radius: (Meters(40.0), Meters(100.0)),
        y_spread: Meters(1_000.0),
    };

    ScenarioConfig {
        description: "A corvette latching a nav beacon downrange.".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            // The photo rig is authored content rather than an example-side
            // observer swap: scale 1.0 around the origin reproduces the kit's
            // exact key/rim/fill numbers.
            actions: [
                vec![corridor.action(game_assets), player, beacon()],
                ThreePointRig::around("photo", Meters3::ZERO, 1.0).actions(),
            ]
            .concat(),
        }],
        ..ScenarioConfig::new(
            "nav_approach".to_string(),
            "Nav Approach".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// The nav beacon: the travel lock's subject, and nothing else. No trigger area
/// - nothing in this set springs on arrival.
fn beacon() -> EventActionConfig {
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: BEACON_ID.to_string(),
            name: "Waypoint".to_string(),
            position: BEACON_POSITION,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Beacon(BeaconConfig {
            label: "WAYPOINT".to_string(),
            radius: Meters(30.0),
            color: Color::srgb(0.4, 0.75, 1.0),
            area_radius: None,
            lock_signature: Some(BEACON_SIGNATURE),
        }),
    })
}

/// One posed ship in the set.
fn ship(
    id: &str,
    name: &str,
    position: Meters3,
    rotation: Quat,
    controller: SpaceshipController,
    allegiance: Option<Allegiance>,
    hull: ShipDesign,
) -> EventActionConfig {
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position,
            rotation,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller,
            allegiance,
            design: ShipDesignSource::Inline(hull),
            ..default()
        }),
    })
}

/// Latch the beacon, shoot it, then re-frame the instrument and shoot it again.
///
/// Every capture is its OWN step held until the PNG is on disk: Bevy services
/// one primary-window capture per frame, so the rule is structural here rather
/// than a guard inside a shared step.
#[cfg(feature = "debug")]
fn radar_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let mut script = nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the approach")
        .enter(GameStates::Loading)
        .until(player_ship_present())
        .deadline(30.0)
        .add()
        .step("settle at the start, looking at the beacon")
        .on_enter(hud_instrument)
        .each(keep_centred_on(scenario_object(BEACON_ID)))
        .until(elapsed(1.0))
        .add();

    if capturing() {
        script = script
            .step("frame the waypoint clear of the hull")
            .on_enter(|world| {
                world.resource_mut::<bevy::ui::UiScale>().0 = 1.5;
                pose(
                    world,
                    START_POSITION + Meters3::new(-115.0, 40.0, 280.0),
                    BEACON_POSITION,
                );
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("open the lock loop")
            .on_enter(|world| loop_start(world, LOCK_LOOP))
            .until(elapsed(1.65))
            .add();
    }

    // Weapons lowered, beacon under the screen centre, hold CTRL: the nav-slot
    // radar opens and the white NAV crosshair sweeps onto the beacon
    // downrange. The look stays on the beacon for the whole sweep, as a
    // pilot's would. Waiting on the LOCK rather
    // than on a guessed second - and naming the beacon - so a run that latches
    // a rock instead aborts here and says so.
    script = script
        .step("sweep the nav radar")
        .on_enter(hold_radar)
        .each(keep_centred_on(scenario_object(BEACON_ID)))
        .until(travel_locked_on_beacon())
        .diagnose(radar_diagnosis)
        .deadline(12.0)
        .add();

    if capturing() {
        script = script
            .step("hold the completed lock")
            .until(elapsed(1.0))
            .add()
            .step("close the lock loop")
            .on_enter(|world| loop_end(world, LOCK_LOOP))
            .until(loop_written(LOCK_LOOP))
            .deadline(60.0)
            .add();
    }

    if capturing() {
        script = script
            .step("restore the player view for the tutorial still")
            .on_enter(|world| {
                world.resource_mut::<bevy::ui::UiScale>().0 = 1.0;
                let mut cameras = world.query_filtered::<Entity, With<ScenarioCameraMarker>>();
                if let Ok(camera) = cameras.single(world) {
                    world.entity_mut(camera).remove::<ScriptedCameraPose>();
                }
            })
            .each(keep_centred_on(scenario_object(BEACON_ID)))
            .until(elapsed(0.5))
            .add();
    }

    script
        .step("capture the radar lock")
        .on_enter(move |world| shoot(world, "tutorial-radar-lock.png"))
        .until(shot_written("tutorial-radar-lock.png"))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        // The radar instrument as its own subject: the same latched nav sweep
        // from a tighter, lower camera.
        //
        // The lens distance is set by the SUBJECT'S SIZE, not by taste. The
        // `interceptor` is about 70 x 20 x 80 m - a 54 m bounding radius - and
        // an eye inside that is a close-up of hull plating with the ship's own
        // drives and cockpit out of frame. This sits ~141 m out, about 2.6
        // times the radius, which holds the whole hull with the
        // beacon's lock bracket beside it. Re-measure it if the hull is
        // re-clad: the framing that came before this one was measured against
        // the bare cell list and did not survive the skin.
        .step("frame the radar instrument")
        .on_enter(|world| {
            pose(
                world,
                START_POSITION + Meters3::new(-72.0, 20.0, 120.0),
                START_POSITION + Meters3::new(0.0, 3.0, -100.0),
            )
        })
        .until(elapsed(0.4))
        .add()
        .step("capture the radar")
        .on_enter(move |world| shoot(world, "wiki-radar.png"))
        .until(shot_written("wiki-radar.png"))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}

/// Put the HUD on (the contextual rules decide what is actually in shot) and
/// take the fps/version status bar back out.
///
/// The bar is not part of the instrument set a shot is showing: its version
/// item names the commit the debug build came from, so every re-shoot bakes a
/// different hash into the image, and its fps item puts the capture rig's
/// cadence on the page. Dropped here rather than at each call site, so a
/// producer cannot ship the bar by forgetting a line.
#[cfg(feature = "debug")]
fn hud_instrument(world: &mut World) {
    if let Some(mut hud) = world.get_resource_mut::<HudVisibility>() {
        *hud = HudVisibility::On;
    }
    hide_status_bar(world);
}

/// Pin the camera for a framing the follow camera does not give.
#[cfg(feature = "debug")]
fn pose(world: &mut World, position: Meters3, look_at: Meters3) {
    pose_camera(world, position, look_at);
}

/// Hold the radar gesture. Weapons are lowered, so it latches the nav slot.
#[cfg(feature = "debug")]
fn hold_radar(world: &mut World) {
    press_action("radar_hold")(world);
}

/// Why the sweep has not committed: which slot the hold latched, what the
/// screen centre is holding, and how far the dwell on it has charged.
///
/// A stall here has four distinct causes - the gesture never crossed its hold
/// threshold, the beacon is off the screen centre, the raised stance sent the
/// commit to the combat slot, or the dwell is longer than the deadline - and
/// they read the same from outside. This tells them apart in the failure line.
#[cfg(feature = "debug")]
fn radar_diagnosis(world: &World) -> String {
    let Some(player) = player_root_ref(world) else {
        return "no player ship on stage".to_string();
    };
    let Some(radar) = world.get::<RadarState>(player) else {
        return "the radar gesture is not open: nothing is holding `radar_hold`".to_string();
    };
    let named = |entity: Option<Entity>| match entity {
        None => "nothing".to_string(),
        Some(entity) => world
            .get::<EntityId>(entity)
            .map_or_else(|| format!("{entity}"), |id| id.0.clone()),
    };
    format!(
        "slot {:?}, candidate {}, dwell {:.2}/{:.2}s on {}, travel lock {}",
        radar.engaged,
        named(radar.candidate),
        radar.dwell_secs,
        radar.dwell_needed,
        named(radar.dwell_target),
        named(world.get::<TravelLock>(player).and_then(|lock| lock.0)),
    )
}

/// Advance once the travel lock is on the beacon (and not on some rock the
/// centre ray happened to cross).
#[cfg(feature = "debug")]
fn travel_locked_on_beacon() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(|world: &World| {
        let Some(player) = player_root_ref(world) else {
            return false;
        };
        let Some(TravelLock(Some(target))) = world.get::<TravelLock>(player) else {
            return false;
        };
        world
            .get::<EntityId>(*target)
            .is_some_and(|id| id.0 == BEACON_ID)
    })
}

/// The player's ship root, from a read-only world (what a predicate gets).
#[cfg(feature = "debug")]
fn player_root_ref(world: &World) -> Option<Entity> {
    world
        .try_query_filtered::<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()?
        .iter(world)
        .next()
}
