//! system_hud_indicators: the screen-projected HUD indicators, verified live.
//!
//! The torpedo-lock reticle and the autopilot destination marker are
//! consumers of the generic screen-indicator widget
//! (`hud/screen_indicator.rs`). This range checks the whole wiring in the real
//! app: the camera glue observer tags the chase camera, the aim-assist lock
//! drives the reticle anchor and fills the target inset's lock lines (range,
//! closing speed, hull bar), the lock feed aims the turret at the locked ship, the engaged
//! GOTO drives the destination marker, and every indicator hides again when
//! its anchor dies.
//!
//! One player ship at the origin facing -Z (with one turret), one uncontrolled
//! target ship parked dead ahead 1.5 km out. The script holds it under the
//! screen centre while it sweeps, since the radar picks the body there. A
//! buoy, which is a prop and not a ship, floats off to the side: no sensor,
//! marker or Map contact may show it.
//!
//! Controls: none needed; fly and look around freely in interactive runs.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_hud_indicators --features debug
//! # named beats, each one waiting on the world or on its own short dwell:
//! # wait for the player ship to spawn, then perform the REAL radar gesture
//! # (raise, hold CTRL, commit) - nothing locks passively in the
//! # deliberate-radar model; assert the focus meter is filling mid-dwell;
//! # inject a half-charged dwell and assert the acquisition ring rides it;
//! # assert the reticle is centered on the locked target's projection, the
//! # lock lines carry the real range and a full hull bar, the turret feed
//! # aims at the locked ship's live structure (not the camera-ray point) and
//! # the completed dwell replaced the meter with one component marker per
//! # section; engage a GOTO, pin a component lock on the tail section, and
//! # assert the destination marker, the positive closing speed on the lock
//! # lines and the
//! # highlighted pinned marker; despawn the target, then assert every
//! # indicator hid again. The last beat reports done, so the run ends on
//! # the assertion rather than idling out a runway. A beat that never resolves
//! # inside its deadline is an error exit naming the BEAT.
//! ```

use std::collections::BTreeMap;

#[cfg(feature = "debug")]
use avian3d::prelude::ComputedCenterOfMass;
use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "system_hud_indicators")]
#[command(version = "1.0.0")]
#[command(about = "A test range for the screen-projected HUD indicators. Autopilot-only correctness range", long_about = None)]
struct Cli;

/// How far (px) an indicator's center may sit from the fresh projection of
/// its anchor. The HUD positions nodes in Update from last frame's propagated
/// transforms, so one frame of camera/ship motion is expected slack; measured
/// drift in this range is 0.0-0.1 px, so 10 px is still generous.
#[cfg(feature = "debug")]
const CENTER_TOLERANCE_PX: f32 = 10.0;

/// How far the lock lines' range may sit from the separation the scene
/// measures. The range is rounded for a player (`1.50 km`), so the slack has to
/// cover a rounding step plus a frame of motion; 50 m is well under the 1.5 km
/// the range is staged at, so a line reading the wrong quantity still fails.
#[cfg(feature = "debug")]
const READOUT_TOLERANCE: Meters = Meters(50.0);

/// How far the turret's aim point may sit from the locked ship's live anchor.
/// The camera-ray fallback lands 500 m short of this range's target, so a feed
/// that drops back to it misses by ten times this.
#[cfg(feature = "debug")]
const FEED_TOLERANCE: Meters = Meters(50.0);

/// The RTT-inset frame this range shoots. Named once: the beat that waits for
/// the write and the call that makes it must agree on the string.
#[cfg(feature = "debug")]
const INSET_SHOT: &str = "inset_shot.png";

/// The same lock in the small view that the 2x pass makes.
#[cfg(feature = "debug")]
const SMALL_VIEW_SHOT: &str = "small_view_shot.png";

/// `DESTROYED` over the kill cam in the small view.
#[cfg(feature = "debug")]
const SMALL_KILL_SHOT: &str = "small_kill_shot.png";

/// How far a measured gap may move between scale factors. Layout rounds to
/// whole physical pixels, so the same logical gap can read a hair differently
/// at 2x; two pixels covers that and still fails a gap that moved by a
/// widget's height, which is what mixing physical and logical pixels does.
#[cfg(feature = "debug")]
const GAP_TOLERANCE_PX: f32 = 2.0;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(custom_plugin).build();

    #[cfg(feature = "debug")]
    {
        app.init_resource::<LayoutProbe>();
        // Probe wiring (each plugin is inert without its NOVA_PROBE_* env):
        // run timeline + engine-bound invariants. No frame-time capture: this
        // walk sets the window's scale factor, and a capture refuses a window
        // whose logical size leaves the capture resolution.
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        // Not the stock nova_autopilot(): the script is its own beat list. The
        // first beat waits for the ship to EXIST rather than for a guessed
        // load duration, and every later beat is a gesture or an assertion
        // separated by the short dwell the HUD needs to settle. The last beat
        // reports done, so the run ends on the assertion instead of idling out
        // a runway, and a beat that never resolves inside its deadline is an
        // error exit naming it. Keep the deadlines' sum well under
        // DEFAULT_DEADLINE_SECS (120s) so a named stall wins the race against
        // the generic collector deadline.
        app.add_plugins(nova_screenshot(
            nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
                .step("load the range")
                .enter(GameStates::Loading)
                .until(player_ship_present())
                .deadline(30.0)
                .add()
                // The deliberate-radar model, live-lock revision: NOTHING
                // locks passively, so the next three beats perform the REAL
                // gesture through the live input pipeline. Raise first, radar a
                // beat later - the natural human order; at the hold threshold
                // the radar latches the COMBAT slot and the lock goes live
                // under the sweep. The radar picks the body under the screen
                // centre, so the look stays on the target through both beats,
                // as a pilot's would.
                .step("raise the stance")
                .on_enter(raise_stance)
                .each(keep_centred_on(scenario_object("target_ship")))
                .until(elapsed(0.3))
                .add()
                .step("hold the radar")
                .on_enter(hold_radar)
                .each(keep_centred_on(scenario_object("target_ship")))
                .until(elapsed(0.6))
                .add()
                .step("commit the live lock")
                .on_enter(commit_lock)
                .until(elapsed(0.6))
                .add()
                .step("assert the buoy is not a ship")
                .on_enter(assert_prop_unseen)
                .add()
                .step("assert the focus meter fills")
                .on_enter(assert_focus_meter)
                .until(elapsed(0.3))
                .add()
                .step("inject a half-charged dwell")
                .on_enter(inject_dwell)
                .until(elapsed(0.2))
                .add()
                .step("capture the inset frame")
                .on_enter(request_inset_shot)
                .until(shot_written(INSET_SHOT))
                .deadline(SHOT_DEADLINE_SECS)
                .add()
                .step("assert the acquisition ring")
                .on_enter(assert_dwell_ring)
                .until(elapsed(0.5))
                .add()
                .step("assert the lock indicators")
                .on_enter(assert_lock_indicators)
                .until(elapsed(0.3))
                .add()
                .step("engage the goto")
                .on_enter(engage_goto)
                .until(elapsed(0.4))
                .add()
                .step("pin a component lock")
                .on_enter(pin_component_lock)
                .until(elapsed(0.4))
                .add()
                .step("assert the goto indicators")
                .on_enter(assert_goto_indicators)
                .until(elapsed(0.4))
                .add()
                // The target inset measures the status bar above it.
                .step("assert the measured layout")
                .on_enter(|world: &mut World| assert_measured_layout(world, "1x"))
                .until(elapsed(0.3))
                .add()
                // The same reading at 2x: the placement is computed from
                // `ComputedNode::size()`, which is PHYSICAL pixels, into
                // `Node::top`, which is LOGICAL - the unit mix that moved
                // every HiDPI chip by its own height. The logical answer must
                // not move.
                .step("double the scale factor")
                .on_enter(set_scale(2.0))
                .until(elapsed(0.5))
                .add()
                .step("assert the measured layout at 2x")
                .on_enter(|world: &mut World| assert_measured_layout(world, "2x"))
                .until(elapsed(0.3))
                .add()
                .step("capture the small view")
                .on_enter(|world: &mut World| shoot(world, SMALL_VIEW_SHOT))
                .until(shot_written(SMALL_VIEW_SHOT))
                .deadline(SHOT_DEADLINE_SECS)
                .add()
                .step("kill the target")
                .on_enter(kill_target)
                .until(elapsed(0.4))
                .add()
                .step("assert the indicators hid with their anchors")
                .on_enter(assert_indicators_hid)
                .add()
                .step("capture the kill in the small view")
                .on_enter(|world: &mut World| shoot(world, SMALL_KILL_SHOT))
                .until(shot_written(SMALL_KILL_SHOT))
                .deadline(SHOT_DEADLINE_SECS)
                .add()
                // The script's last beat: `nova_screenshot` appends the
                // capture beat behind it, and the driver reports done after
                // that - so the run ends here rather than idling out a runway.
                .step("back to 1x")
                .on_enter(set_scale(1.0))
                .until(elapsed(0.5))
                .add(),
        ));
    }

    app.run()
}

fn custom_plugin(app: &mut App) {
    // Deterministic acquisition dwell for the scripted run: a short,
    // distance-flat 0.2 s so the live gesture commits the lock at a predictable
    // time (~+1.0 s) that the downstream stages are timed against, rather than
    // the distance-scaled default. The interactive run keeps the real feel.
    #[cfg(feature = "debug")]
    app.insert_resource(TargetingSettings {
        lock_dwell_base: 0.2,
        lock_dwell_range_factor: 0.0,
        lock_dwell_min: 0.0,
        ..default()
    });
    app.add_systems(OnEnter(GameAssetsStates::Loaded), setup_range);
}

fn setup_range(mut commands: Commands, game_assets: Res<GameAssets>) {
    commands.trigger(LoadScenario::strict(hud_indicators_scenario(&game_assets)));
}

/// What the measured layout reads at 1x, so the 2x pass compares against a
/// measured number rather than a guessed one.
#[cfg(feature = "debug")]
#[derive(Resource, Default)]
struct LayoutProbe {
    /// How far the inset was placed below the live bottom edge of the status
    /// bar, in logical px.
    at_1x: Option<f32>,
}

/// Set the window's scale factor, the way a HiDPI screen does.
#[cfg(feature = "debug")]
fn set_scale(factor: f32) -> impl Fn(&mut World) + Send + Sync + 'static {
    move |world: &mut World| {
        let mut windows = world.query_filtered::<&mut Window, With<bevy::window::PrimaryWindow>>();
        let mut window = windows.single_mut(world).expect("one primary window");
        window.resolution.set_scale_factor_override(Some(factor));
        info!("hud range: scale factor {factor}");
    }
}

/// The height of the primary window in logical px.
#[cfg(feature = "debug")]
fn window_height_px(world: &mut World) -> f32 {
    world
        .query_filtered::<&Window, With<bevy::window::PrimaryWindow>>()
        .single(world)
        .expect("one primary window")
        .height()
}

/// The live bottom edge (logical px) of whatever `Above` marks - the same
/// measurement the production layout makes, taken here independently.
#[cfg(feature = "debug")]
fn live_bottom_px<Above: Component>(world: &mut World, what: &str) -> f32 {
    let bottom = world
        .query_filtered::<(&Node, &bevy::ui::ComputedNode), With<Above>>()
        .iter(world)
        .map(|(node, computed)| {
            let top = match node.top {
                Val::Px(px) => px,
                _ => 0.0,
            };
            top + computed.size().y * computed.inverse_scale_factor()
        })
        .fold(f32::NEG_INFINITY, f32::max);
    assert!(bottom.is_finite(), "hud range: no {what} to measure");
    bottom
}

/// The logical `top` a widget was placed at.
#[cfg(feature = "debug")]
fn placed_top_px<Below: Component>(world: &mut World, what: &str) -> f32 {
    let node = world
        .query_filtered::<&Node, With<Below>>()
        .iter(world)
        .next()
        .unwrap_or_else(|| panic!("hud range: no {what}"));
    match node.top {
        Val::Px(px) => px,
        other => panic!("hud range: the {what} was placed at {other:?}, not in pixels"),
    }
}

/// The target inset hangs under the status bar and ends above the middle of the
/// view.
///
/// At every scale factor it does not overlap the bar, and the gap is the same
/// LOGICAL distance at 1x and at 2x: a mix of physical and logical pixels would
/// show here as a gap that changed with the scale factor. At 2x the view is so
/// small that a whole panel would cover the player's ship and the marker.
#[cfg(feature = "debug")]
fn assert_measured_layout(world: &mut World, shape: &str) {
    let bar = live_bottom_px::<nova_ui::prelude::StatusBarRootMarker>(world, "status bar");
    let inset = placed_top_px::<TargetInsetHudMarker>(world, "target inset");
    assert!(
        inset >= bar,
        "hud range ({shape}): the target inset starts at {inset:.1} px, over a status bar \
         that runs to {bar:.1} px"
    );

    let gap = inset - bar;
    let mut probe = world.resource_mut::<LayoutProbe>();
    match probe.at_1x {
        None => probe.at_1x = Some(gap),
        Some(at_1x) => assert!(
            (gap - at_1x).abs() <= GAP_TOLERANCE_PX,
            "hud range ({shape}): the inset hangs {gap:.1} px under the status bar, not the \
             {at_1x:.1} px it hung at 1x"
        ),
    }

    let end = live_bottom_px::<TargetInsetHudMarker>(world, "target inset");
    let view = window_height_px(world);
    assert!(
        end < view / 2.0,
        "hud range ({shape}): the target inset ends at {end:.1} px, over the middle of a \
         {view:.0} px view"
    );

    nova_probe::probe_marker(
        world,
        "outcome: the target inset measures the status bar above it",
        serde_json::json!({ "shape": shape, "bar_bottom_px": bar, "inset_top_px": inset }),
    );
    info!(
        "hud range ({shape}): inset {inset:.0} to {end:.0} px under a {bar:.0} px status bar, \
         view {view:.0} px"
    );
}

/// Build the range scenario: a player ship at the origin and an uncontrolled
/// target ship parked dead ahead.
fn hud_indicators_scenario(game_assets: &GameAssets) -> ScenarioConfig {
    let at = |id: &str, kind: &str, z: f32| SpaceshipSectionConfig {
        id: id.to_string(),
        position: Vec3::new(0.0, 0.0, z),
        rotation: Quat::IDENTITY,
        source: SectionSource::prototype(kind),
    };
    let sections_line = |prefix: &str| {
        vec![
            at(
                &format!("{prefix}_controller"),
                "base/basic_controller_section",
                0.0,
            ),
            at(
                &format!("{prefix}_hull"),
                "base/reinforced_hull_section",
                1.0,
            ),
            at(
                &format!("{prefix}_thruster"),
                "base/basic_thruster_section",
                2.0,
            ),
        ]
    };

    let mut player_sections = sections_line("player");
    player_sections.push(SpaceshipSectionConfig {
        id: "player_turret".to_string(),
        position: Vec3::new(0.0, 0.0, -0.75),
        // Matches the turret placement in system_turret_gunnery so the base sits
        // upright.
        rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
        source: SectionSource::prototype("base/pdc_kinetic_turret_section"),
    });
    let player = SpaceshipConfig {
        allegiance: None,
        controller: SpaceshipController::Player(PlayerControllerConfig {
            input_mapping: BTreeMap::new(),
            docked_at: None,
        }),
        design: ShipDesignSource::Inline(ShipDesign {
            sections: player_sections,
            ..default()
        }),
        ..default()
    };
    let target = SpaceshipConfig {
        allegiance: None,
        controller: SpaceshipController::None,
        design: ShipDesignSource::Inline(ShipDesign {
            sections: sections_line("target"),
            ..default()
        }),
        ..default()
    };
    let buoy = SpaceshipConfig {
        allegiance: None,
        controller: SpaceshipController::None,
        design: ShipDesignSource::Prototype {
            id: "base/direction_buoy".into(),
            section_patches: BTreeMap::new(),
        },
        ..default()
    };

    let spawn = |id: &str, name: &str, position: Meters3, ship: SpaceshipConfig| {
        EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: id.to_string(),
                name: name.to_string(),
                position,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(ship),
        })
    };

    let readout = |slot: &str, label: &str| {
        EventActionConfig::HudReadout(HudReadoutActionConfig {
            slot: slot.to_string(),
            variable: "scenario_elapsed".to_string(),
            format: HudReadoutFormatConfig::Time,
            label: Some(label.to_string()),
            visible: true,
        })
    };

    let events = vec![ScenarioEventConfig {
        label: None,
        position: None,
        name: EventConfig::OnStart,
        once: None,
        filters: vec![],
        // The range lights itself: the engine spawns no light, so a scenario
        // that authors none renders black.
        actions: [
            vec![
                spawn("player_ship", "HUD Test Ship", Meters3::ZERO, player),
                // Dead ahead (the ship and camera face -Z at spawn), 1.5 km out:
                // well inside the ship-class lock ceiling (200 km).
                spawn(
                    "target_ship",
                    "HUD Target Ship",
                    Meters3::new(0.0, 0.0, -1_500.0),
                    target,
                ),
                // Nearer than the target, so a radar that saw it would list
                // it. Well off the line to the target: the autopilot flies
                // round every hull, and the GOTO beat needs a straight leg.
                spawn(
                    "buoy",
                    "Direction Buoy",
                    Meters3::new(400.0, 0.0, -300.0),
                    buoy,
                ),
            ],
            vec![
                readout("timer", "TIME"),
                readout("hold", "HOLD"),
                readout("drift", "DRIFT"),
            ],
            ThreePointRig::around("range", Meters3::ZERO, 5.0).actions(),
        ]
        .concat(),
    }];

    ScenarioConfig {
        description: "A test range for the screen-projected HUD indicators.".to_string(),
        // The readouts are bound to the run clock, which is a typed watch like
        // any other variable - the three slots all show the same one.
        watches: vec![WatchConfig {
            variable: "scenario_elapsed".to_string(),
            query: QueryConfig::Scenario(ScenarioQuery {
                property: ScenarioProperty::Elapsed,
            }),
        }],
        events,
        ..ScenarioConfig::new(
            "hud_indicators".to_string(),
            "HUD Range".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// The player ship root. Mandatory: stages that need it must fail loudly, not
/// skip, if it is gone.
#[cfg(feature = "debug")]
fn player_root(world: &mut World) -> Entity {
    world
        .query_filtered::<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>()
        .iter(world)
        .next()
        .expect("hud range: no player ship root")
}

/// The target ship root (the only non-player ship in the range), if it still
/// exists. `None` is only expected after the kill stage.
#[cfg(feature = "debug")]
fn target_root(world: &mut World) -> Option<Entity> {
    world
        .query_filtered::<Entity, (
            With<SpaceshipRootMarker>,
            Without<PlayerSpaceshipMarker>,
            Without<PropHullMarker>,
        )>()
        .iter(world)
        .next()
}

/// The player ship's turret section. Mandatory: the range spawns exactly one.
#[cfg(feature = "debug")]
fn player_turret(world: &mut World) -> Entity {
    let player = player_root(world);
    world
        .query_filtered::<(Entity, &ChildOf), With<TurretSectionMarker>>()
        .iter(world)
        .find(|(_, ChildOf(parent))| *parent == player)
        .map(|(turret, _)| turret)
        .expect("hud range: the player ship has no turret section")
}

/// Fresh projection of `world_pos` through the screen-indicator camera. The
/// camera is mandatory: a missing `ScreenIndicatorCamera` means the hud/mod.rs
/// glue observer broke, and every lookup failure must fail the run.
#[cfg(feature = "debug")]
fn project_through_indicator_camera(world: &mut World, world_pos: Vec3) -> Vec2 {
    let (camera_transform, camera) = world
        .query_filtered::<(&GlobalTransform, &Camera), With<ScreenIndicatorCamera>>()
        .iter(world)
        .next()
        .expect("hud range: no ScreenIndicatorCamera - the camera glue observer failed");
    camera
        .world_to_viewport(camera_transform, world_pos)
        .expect("hud range: the anchor does not project onto the viewport")
}

/// Visibility of the single indicator node matching the marker component `M`.
/// A hidden indicator drops its placed box, so this reads no layout.
#[cfg(feature = "debug")]
fn indicator_visibility<M: Component>(world: &mut World, what: &str) -> Visibility {
    *world
        .query_filtered::<&Visibility, With<M>>()
        .iter(world)
        .next()
        .unwrap_or_else(|| panic!("hud range: no {what} indicator node found"))
}

/// Center and visibility of the single indicator node matching the marker
/// component `M`. Every lookup is mandatory (expect, not if-let) so refactors
/// fail loud.
#[cfg(feature = "debug")]
fn indicator_state<M: Component>(world: &mut World, what: &str) -> (Vec2, Vec2, Visibility) {
    let (node, visibility) = world
        .query_filtered::<(&Node, &Visibility), With<M>>()
        .iter(world)
        .next()
        .unwrap_or_else(|| panic!("hud range: no {what} indicator node found"));
    let px = |val: Val, name: &str| match val {
        Val::Px(px) => px,
        other => panic!("hud range: {what} {name} is {other:?}, expected Val::Px"),
    };
    let size = Vec2::new(px(node.width, "width"), px(node.height, "height"));
    let center = Vec2::new(
        px(node.left, "left") + size.x / 2.0,
        px(node.top, "top") + size.y / 2.0,
    );
    (center, size, *visibility)
}

/// Text of the given lock-line part on the target inset. Mandatory: both
/// ships carry velocity, so the combat lock always fills the range and the
/// closing speed, and a blank one is a broken HUD.
#[cfg(feature = "debug")]
fn lock_part_text(world: &mut World, which: TargetInsetLockPartType) -> String {
    let text = world
        .query::<(&Text, &TargetInsetLockPartType)>()
        .iter(world)
        .find(|(_, part)| **part == which)
        .map(|(text, _)| text.0.clone())
        .unwrap_or_else(|| panic!("hud range: lock line part {which:?} not found"));
    assert!(
        !text.is_empty(),
        "hud range: lock line part {which:?} is blank"
    );
    text
}

/// Parse a lock-line value like `1.50 km` or `+12.3 m/s` back into BASE SI
/// (meters, meters per second) so it can be compared against the world.
///
/// The lines route through `nova_ui::units`, so they auto-scale to km /
/// km/s: a unit-naive digit scrape reads `1.50 km` as `1.5` and every distance
/// assertion below it becomes a lie. The suffix is part of the value - read it.
#[cfg(feature = "debug")]
fn readout_value(line: &str) -> f32 {
    let number: String = line
        .chars()
        .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == '+')
        .collect();
    let value: f32 = number
        .parse()
        .unwrap_or_else(|_| panic!("hud range: no number in lock line value '{line}'"));
    // `km` scales by 1000; plain `m`/`m/s` does not. The scene measures in
    // meters too, so nothing else has to happen to it.
    if line.contains("km") {
        value * 1000.0
    } else {
        value
    }
}

/// Raise the stance (RMB), the first half of the live radar gesture.
///
/// Raise first, radar a beat later - the natural human order. (The old
/// press-time latch made a SAME-frame RMB+CTRL press a recorded sharp edge;
/// the threshold latch retired it.)
#[cfg(feature = "debug")]
fn raise_stance(world: &mut World) {
    press_action("combat_stance")(world);
    info!("hud range: raised (live gesture)");
}

/// Hold the radar gesture: at the hold threshold the radar latches the COMBAT
/// slot and the lock goes LIVE under the sweep.
#[cfg(feature = "debug")]
fn hold_radar(world: &mut World) {
    press_action("radar_hold")(world);
    info!("hud range: radar held (live gesture)");
}

/// Assert the live gesture produced a real lock, then release it: the sweep
/// latched the combat slot by itself, the lock exists BEFORE the release, and
/// the inset viewfinder is already up. Everything downstream (dwell, meter,
/// markers, reticle, turret feed) then flows exactly as a player drive would.
#[cfg(feature = "debug")]
fn commit_lock(world: &mut World) {
    let player = player_root(world);
    let target = target_root(world).expect("hud range: no target ship");
    // The LIVE radar must have latched the COMBAT slot at its threshold
    // (raised stance) and found the target ship dead ahead on its own.
    let radar = world
        .entity(player)
        .get::<RadarState>()
        .copied()
        .expect("hud range: the radar never opened on the CTRL hold");
    assert_eq!(
        radar.engaged,
        Some(RadarSlot::Combat),
        "hud range: the threshold must latch the combat slot (raised)"
    );
    assert_eq!(
        radar.candidate,
        Some(target),
        "hud range: the live radar did not find the ship dead ahead"
    );
    // The live-lock pin: the combat lock is ALREADY written while CTRL
    // is still held - releasing only sticks it.
    assert_eq!(
        world.entity(player).get::<CombatLock>().unwrap().0,
        Some(target),
        "hud range: the lock must be live under the sweep, before release"
    );
    // Inset-on-lock: the viewfinder is up RIGHT NOW, mid-sweep, long before
    // the 1.5 s focus dwell - one RTT camera and a visible panel.
    let inset_cameras = world
        .query_filtered::<(), With<TargetInsetCameraMarker>>()
        .iter(world)
        .count();
    assert_eq!(
        inset_cameras, 1,
        "hud range: the viewfinder must be rendering the moment the lock exists"
    );
    let panel_visibility = *world
        .query_filtered::<&Visibility, With<TargetInsetHudMarker>>()
        .iter(world)
        .next()
        .expect("hud range: no target-inset panel node");
    assert_eq!(
        panel_visibility,
        Visibility::Visible,
        "hud range: the inset panel must show at lock time, not after the dwell"
    );
    // The frame carries the safety state: hot right now (raised + lock), so the
    // armed ticks are on.
    let tick_visibility = *world
        .query_filtered::<&Visibility, With<TargetInsetArmedTickMarker>>()
        .iter(world)
        .next()
        .expect("hud range: no armed tick nodes on the inset frame");
    assert_eq!(
        tick_visibility,
        Visibility::Inherited,
        "hud range: the armed ticks must show while the weapons are hot"
    );
    nova_probe::probe_marker(
        world,
        "outcome: the lock is live under the sweep",
        serde_json::json!({}),
    );
    info!("hud range: inset viewfinder up at lock time, frame armed");
    // Release: stick; lower the stance; set the travel designation for
    // the GOTO stage directly (its gesture is the same, already proven).
    release_action("radar_hold")(world);
    release_action("combat_stance")(world);
    world.entity_mut(player).get_mut::<TravelLock>().unwrap().0 = Some(target);
    info!("hud range: radar released - the live combat lock sticks");
}

/// The buoy is a prop: no marker layer, no sensor contact and no Map contact.
/// The target ship has all three, so an empty list cannot pass for a pass.
#[cfg(feature = "debug")]
fn assert_prop_unseen(world: &mut World) {
    let player = player_root(world);
    let target = target_root(world).expect("hud range: no target ship");
    let buoy = world
        .query_filtered::<Entity, (With<SpaceshipRootMarker>, With<PropHullMarker>)>()
        .single(world)
        .expect("hud range: the range spawns one buoy");

    let marked: Vec<Entity> = world
        .query_filtered::<&AllegianceMarkerTargetEntity, With<AllegianceMarkerHudMarker>>()
        .iter(world)
        .map(|layer| **layer)
        .collect();
    assert!(
        marked.contains(&target) && !marked.contains(&buoy),
        "hud range: marker layers track {marked:?}, want the target {target} and not the \
         buoy {buoy}"
    );

    let contacts = world
        .entity(player)
        .get::<SensorContacts>()
        .expect("hud range: the player ship has no sensors");
    assert!(
        contacts.get(target).is_some() && contacts.get(buoy).is_none(),
        "hud range: the sensors must list the target ship and not the buoy: {contacts:?}"
    );

    let mut map = bevy::ecs::system::SystemState::<
        nova_protocol::nova_interface::map::prelude::MapContacts,
    >::new(world);
    let plotted: Vec<Entity> = map
        .get(world)
        .expect("hud range: the Map contacts can be read")
        .collect()
        .iter()
        .map(|contact| contact.entity)
        .collect();
    assert!(
        plotted.contains(&target) && !plotted.contains(&buoy),
        "hud range: the Map plots {plotted:?}, want the target {target} and not the buoy {buoy}"
    );

    nova_probe::probe_marker(
        world,
        "outcome: a prop has no marker, no sensor contact and no Map contact",
        serde_json::json!({}),
    );
    info!("hud range: the buoy is no ship for the markers, the sensors and the Map");
}

/// Mid-dwell: the 1.5 s focus dwell is still filling, so the meter is visible
/// and partial, no component markers exist yet, and the acquisition ring is
/// hidden (the gesture released, so nothing is charging).
#[cfg(feature = "debug")]
fn assert_focus_meter(world: &mut World) {
    let player = player_root(world);
    world
        .entity(player)
        .get::<CombatLock>()
        .unwrap()
        .0
        .expect("hud range: no combat lock at the meter stage");
    let meter_visibility = *world
        .query_filtered::<&Visibility, With<TorpedoTargetFocusMeterMarker>>()
        .iter(world)
        .next()
        .expect("hud range: no focus meter node");
    assert_eq!(
        meter_visibility,
        Visibility::Inherited,
        "hud range: the focus meter is not filling while the dwell runs"
    );
    let fill = world
        .query_filtered::<&Node, With<TorpedoTargetFocusFillMarker>>()
        .iter(world)
        .next()
        .expect("hud range: no focus fill node");
    let Val::Percent(fill_percent) = fill.width else {
        panic!("hud range: focus fill width is not a percent");
    };
    assert!(
        (5.0..95.0).contains(&fill_percent),
        "hud range: focus fill {fill_percent:.0}% is not mid-dwell"
    );
    let markers = world
        .query_filtered::<(), With<ComponentLockSectionMarker>>()
        .iter(world)
        .count();
    assert_eq!(
        markers, 0,
        "hud range: component markers appeared before the dwell completed"
    );
    // The acquisition dwell ring only shows while a gesture is CHARGING a
    // lock; the lock committed and the gesture released back at ~+1.1, so the
    // ring must be hidden now, not lingering over the settled lock.
    let ring_visibility = *world
        .query_filtered::<&Visibility, With<LockDwellRingMarker>>()
        .iter(world)
        .next()
        .expect("hud range: no lock-dwell ring node");
    assert_eq!(
        ring_visibility,
        Visibility::Hidden,
        "hud range: the dwell ring lingered after the lock settled"
    );
    nova_probe::probe_marker(
        world,
        "outcome: the focus meter fills during the dwell",
        serde_json::json!({}),
    );
    info!("hud range: focus meter OK (fill {fill_percent:.0}%), dwell ring hidden");
}

/// Acquisition ring, injected check. The gesture released two beats ago, so
/// there is no live `RadarState` to catch mid-charge; drive one directly - a
/// dwell half-charged on the still-on-screen target. The hold is NOT fired, so
/// `update_radar_search` leaves the injected dwell fields untouched, and the
/// ring driver + screen-indicator widget project and fill the real
/// `UiMaterial` ring.
#[cfg(feature = "debug")]
fn inject_dwell(world: &mut World) {
    let player = player_root(world);
    let target = target_root(world).expect("hud range: target gone before the ring check");
    // Pre-condition: nothing charging, so the ring is hidden right now.
    let ring_visibility = *world
        .query_filtered::<&Visibility, With<LockDwellRingMarker>>()
        .iter(world)
        .next()
        .expect("hud range: no lock-dwell ring node");
    assert_eq!(
        ring_visibility,
        Visibility::Hidden,
        "hud range: the ring is shown with no dwell charging"
    );
    world.entity_mut(player).insert(RadarState {
        engaged: Some(RadarSlot::Combat),
        candidate: Some(target),
        dwell_target: Some(target),
        dwell_secs: 0.5,
        dwell_needed: 1.0,
        ..default()
    });
    info!("hud range: injected a half-charged dwell for the ring check");
}

/// Capture a real loaded frame (scene up, lock focused, inset rendering) to a
/// PNG, so the RTT inset can be eyeballed headlessly. Inert unless
/// `NOVA_CAPTURE` is set, like every other shot in the fleet. Injected MID-RUN
/// from the settled script: this frame is the one worth having, and a shot
/// taken before async asset loading has a scene would be black.
#[cfg(feature = "debug")]
fn request_inset_shot(world: &mut World) {
    // `shoot`, not a bare `Screenshot` + `save_to_disk`: the shared idiom is
    // what resolves the path under `NOVA_CAPTURE_DIR` and acks the write. The
    // hand-rolled pair wrote `inset_shot.png` into the process CWD - the repo
    // root, for a `cargo run`.
    shoot(world, INSET_SHOT);
}

/// The ring driver + widget have run: the acquisition ring now rides the
/// injected pending target, visible and half-filled.
#[cfg(feature = "debug")]
fn assert_dwell_ring(world: &mut World) {
    use bevy::ui_render::prelude::MaterialNode;

    // The driver + widget have run: the ring now rides the pending target,
    // visible and half-filled.
    let ring_visibility = *world
        .query_filtered::<&Visibility, With<LockDwellRingMarker>>()
        .iter(world)
        .next()
        .expect("hud range: no lock-dwell ring node");
    assert_eq!(
        ring_visibility,
        Visibility::Visible,
        "hud range: the dwell ring is not visible while a dwell charges"
    );
    let handle = world
        .query_filtered::<&MaterialNode<LockDwellRingMaterial>, With<LockDwellRingMarker>>()
        .iter(world)
        .next()
        .expect("hud range: the ring has no material node")
        .0
        .clone();
    let progress = world
        .resource::<Assets<LockDwellRingMaterial>>()
        .get(&handle)
        .expect("hud range: the ring material is missing")
        .data
        .progress;
    assert!(
        (progress - 0.5).abs() < 0.05,
        "hud range: ring fill {progress:.2} is not the injected ~0.5 dwell fraction"
    );
    // Clean up so the downstream kill stage sees no stray RadarState.
    let player = player_root(world);
    world.entity_mut(player).remove::<RadarState>();
    nova_probe::probe_marker(
        world,
        "outcome: the dwell ring rides the dwell",
        serde_json::json!({}),
    );
    info!("hud range: dwell ring visible + filled OK (progress {progress:.2})");
}

/// The lock's whole HUD surface at once: the reticle centered on the target's
/// projection, the lock lines' real range and full hull bar, the turret feed
/// aimed at the locked ship's live structure, and the completed focus dwell
/// (meter gone, one component marker per section) with the inset viewfinder
/// still single and visible.
#[cfg(feature = "debug")]
fn assert_lock_indicators(world: &mut World) {
    let player = player_root(world);
    let lock = world
        .entity(player)
        .get::<CombatLock>()
        .unwrap()
        .0
        .expect("hud range: the combat lock was lost before the dwell completed");
    let target = target_root(world).expect("hud range: target ship vanished before the kill");
    assert_eq!(
        lock, target,
        "hud range: the lock is not the target ship root"
    );

    let target_pos = world
        .entity(target)
        .get::<GlobalTransform>()
        .expect("hud range: target has a GlobalTransform")
        .translation();
    let expected = project_through_indicator_camera(world, target_pos);
    let (center, size, visibility) =
        indicator_state::<TorpedoTargetReticleMarker>(world, "reticle");
    assert_eq!(
        visibility,
        Visibility::Visible,
        "hud range: the reticle is not visible while a lock exists"
    );
    let drift = center.distance(expected);
    assert!(
        drift < CENTER_TOLERANCE_PX,
        "hud range: reticle center {center:?} is {drift:.1} px from the \
             target projection {expected:?}"
    );
    assert!(
        size.x >= 32.0,
        "hud range: reticle width {} shrank below the 32 px minimum",
        size.x
    );
    nova_probe::probe_marker(
        world,
        "outcome: the reticle sits on the locked target",
        serde_json::json!({}),
    );
    info!("hud range: lock + reticle OK (drift {drift:.1} px, size {size:?})");

    // Lock lines: the range must match the actual separation, the closing
    // speed must carry real velocity data (both ships have LinearVelocity),
    // and the untouched target's hull bar must be full.
    let player = player_root(world);
    let player_pos = world
        .entity(player)
        .get::<GlobalTransform>()
        .expect("hud range: player has a GlobalTransform")
        .translation();
    let actual_distance = Meters::from_engine(player_pos.distance(target_pos));
    let distance_text = lock_part_text(world, TargetInsetLockPartType::Range);
    let shown_distance = Meters(readout_value(&distance_text));
    assert!(
        (shown_distance - actual_distance).abs() < READOUT_TOLERANCE,
        "hud range: lock range '{distance_text}' does not match the actual \
             distance {:.1} m",
        actual_distance.get()
    );
    let closing_text = lock_part_text(world, TargetInsetLockPartType::Closing);
    let (fill, fill_display) = world
        .query::<(&Node, &TargetInsetLockPartType)>()
        .iter(world)
        .find(|(_, part)| **part == TargetInsetLockPartType::HullFill)
        .map(|(node, _)| (node.width, node.display))
        .expect("hud range: no hull bar fill node");
    let track_display = world
        .query::<(&Node, &TargetInsetLockPartType)>()
        .iter(world)
        .find(|(_, part)| **part == TargetInsetLockPartType::HullTrack)
        .map(|(node, _)| node.display)
        .expect("hud range: no hull bar track node");
    assert!(
        track_display != Display::None && fill_display != Display::None,
        "hud range: the combat lock shows no hull bar"
    );
    assert_eq!(
        fill,
        Val::Percent(100.0),
        "hud range: the untouched target's hull bar is not full"
    );
    nova_probe::probe_marker(
        world,
        "outcome: the lock lines carry range and hull",
        serde_json::json!({}),
    );
    info!("hud range: lock lines OK ('{distance_text}', '{closing_text}', hull full)");

    // The turret aims where the player aims (a point 1 km down the
    // camera ray), so its intercept point exists from the first Playing
    // frame.
    let turret = player_turret(world);
    let aim_point = (**world
        .entity(turret)
        .get::<TurretSectionAimPoint>()
        .expect("hud range: the turret has no aim point component"))
    .expect("hud range: the turret never computed an intercept point");
    // The three-tier feed must aim the turret at the LOCKED SHIP's live
    // structure, not the camera-ray point 1 km out: dead ahead both project
    // to the screen center, so discriminate in world space instead.
    let (target_transform, target_com) = world
        .entity(target)
        .get_components::<(&Transform, Option<&ComputedCenterOfMass>)>()
        .expect("hud range: target has a transform");
    let target_anchor = live_structure_anchor(target_transform, target_com);
    let feed_error = Meters::from_engine((aim_point - target_anchor).length());
    assert!(
        feed_error < FEED_TOLERANCE,
        "hud range: turret aim point {aim_point:?} is {:.1} m from \
             the locked ship's anchor {target_anchor:?} - the lock feed is not \
             driving the turret (camera-ray point would be ~500 m short)",
        feed_error.get()
    );

    // Dwell complete by now (lock held since ~+0s, FOCUS_TIME 1.5 s):
    // the meter yields to one marker per attached target section.
    let meter_visibility = *world
        .query_filtered::<&Visibility, With<TorpedoTargetFocusMeterMarker>>()
        .iter(world)
        .next()
        .expect("hud range: no focus meter node");
    assert_eq!(
        meter_visibility,
        Visibility::Hidden,
        "hud range: the focus meter is still visible after the dwell"
    );
    let sections = world
        .query_filtered::<&ChildOf, With<SectionMarker>>()
        .iter(world)
        .filter(|ChildOf(parent)| *parent == target)
        .count();
    let markers = world
        .query_filtered::<(), With<ComponentLockSectionMarker>>()
        .iter(world)
        .count();
    assert_eq!(
        markers, sections,
        "hud range: expected one component marker per attached section"
    );
    assert_eq!(sections, 3, "hud range: the target ship has 3 sections");
    nova_probe::probe_marker(
        world,
        "outcome: one component marker per section",
        serde_json::json!({}),
    );
    info!("hud range: component markers OK ({markers} of {sections} sections)");

    // The inset has been up since the LOCK (pinned at the commit stage);
    // by now the dwell has also passed - still exactly one RTT camera
    // and a visible panel (the reconcile never duplicated it).
    let inset_cameras = world
        .query_filtered::<(), With<TargetInsetCameraMarker>>()
        .iter(world)
        .count();
    assert_eq!(
        inset_cameras, 1,
        "hud range: expected exactly one target-inset camera while focused"
    );
    let panel_visibility = *world
        .query_filtered::<&Visibility, With<TargetInsetHudMarker>>()
        .iter(world)
        .next()
        .expect("hud range: no target-inset panel node");
    assert_eq!(
        panel_visibility,
        Visibility::Visible,
        "hud range: the target-inset panel is not visible while focused"
    );
    nova_probe::probe_marker(
        world,
        "outcome: the target inset films the lock",
        serde_json::json!({}),
    );
    info!("hud range: target inset OK (1 camera, panel visible)");

    // The weapons safety is OFF while the combat lock exists (lowered
    // stance - the lock alone keeps the guns hot).
    assert!(
        world.entity(player).get::<WeaponsHot>().unwrap().0,
        "hud range: a combat lock must keep the weapons hot"
    );
    nova_probe::probe_marker(
        world,
        "outcome: the safety is hot while combat-locked",
        serde_json::json!({}),
    );
    info!("hud range: weapons hot while combat-locked OK");
}

/// Engage a GOTO on the target ship: the destination marker's driver.
#[cfg(feature = "debug")]
fn engage_goto(world: &mut World) {
    let target = target_root(world).expect("hud range: target ship vanished before the GOTO");
    let player = player_root(world);
    world
        .entity_mut(player)
        .insert(Autopilot::engage(AutopilotAction::Goto { target }));
    info!("hud range: GOTO engaged on the target ship");
}

/// Pin a component lock on the target's TAIL section.
#[cfg(feature = "debug")]
fn pin_component_lock(world: &mut World) {
    let target = target_root(world).expect("hud range: target ship vanished before the pin");
    // Deliberately pick the TAIL section (largest local z) - snap would
    // favor whatever sits nearest the crosshair ray, so a highlight on
    // the tail proves the pinned selection drives the HUD.
    let tail = world
        .query_filtered::<(Entity, &ChildOf, &Transform), With<SectionMarker>>()
        .iter(world)
        .filter(|(_, ChildOf(parent), _)| *parent == target)
        .max_by(|(_, _, a), (_, _, b)| a.translation.z.total_cmp(&b.translation.z))
        .map(|(entity, _, _)| entity)
        .expect("hud range: target has sections to pin");
    // Well past the end of the script, so the pin outlives every beat
    // that reads it.
    let until = world.resource::<Time>().elapsed_secs() + 30.0;
    let player = player_root(world);
    let mut entity = world.entity_mut(player);
    let mut component = entity.get_mut::<ComponentLock>().unwrap();
    component.section = Some(tail);
    component.mode = ComponentLockMode::Pinned { until };
    info!("hud range: pinned component lock on the tail section");
}

/// The approach burn's HUD surface: the destination marker centered on the GOTO
/// target, a positive closing speed on the lock lines, the velocity sphere
/// following the ship's actual velocity, and the pinned tail marker
/// highlighted above its siblings.
#[cfg(feature = "debug")]
fn assert_goto_indicators(world: &mut World) {
    let target = target_root(world).expect("hud range: target ship vanished before the kill");
    let target_pos = world
        .entity(target)
        .get::<GlobalTransform>()
        .expect("hud range: target has a GlobalTransform")
        .translation();
    let expected = project_through_indicator_camera(world, target_pos);
    let (center, _, visibility) =
        indicator_state::<AutopilotDestinationUIMarker>(world, "destination marker");
    assert_eq!(
        visibility,
        Visibility::Visible,
        "hud range: the destination marker is not visible during an engaged GOTO"
    );
    let drift = center.distance(expected);
    assert!(
        drift < CENTER_TOLERANCE_PX,
        "hud range: destination marker center {center:?} is {drift:.1} px \
             from the GOTO target projection {expected:?}"
    );

    // One second into the approach burn the ship moves toward the parked
    // target, so the lock lines' closing speed must be positive.
    let closing_text = lock_part_text(world, TargetInsetLockPartType::Closing);
    let closing = readout_value(&closing_text);
    assert!(
        closing > 0.0,
        "hud range: closing speed '{closing_text}' is not positive while \
             burning toward the target"
    );
    nova_probe::probe_marker(
        world,
        "outcome: the destination marker tracks the goto",
        serde_json::json!({}),
    );
    info!("hud range: GOTO destination marker OK (drift {drift:.1} px, '{closing_text}')");

    // Velocity sphere (folded in from the retired 05_directional range):
    // under the same approach burn, the sphere widget the production HUD
    // mounted on the player must point its orbit output along the ship's
    // actual velocity.
    let player = player_root(world);
    let ship_velocity = world
        .entity(player)
        .get::<avian3d::prelude::LinearVelocity>()
        .expect("hud range: the player ship has a velocity")
        .0;
    let orbit_direction = {
        let mut q = world.query_filtered::<(
                &DirectionalSphereOrbitOutput,
                &VelocityHudTargetEntity,
            ), With<VelocityHudMarker>>();
        q.iter(world)
            .find(|(_, target)| ***target == player)
            .map(|(output, _)| output.0)
            .expect("hud range: the player's velocity sphere widget must exist")
    };
    let alignment = orbit_direction
        .normalize_or_zero()
        .dot(ship_velocity.normalize_or_zero());
    assert!(
            alignment > 0.95,
            "hud range: the velocity sphere direction {orbit_direction:?} does not follow the ship velocity {ship_velocity:?} (dot {alignment:.3})"
        );
    nova_probe::probe_marker(
        world,
        "outcome: the velocity sphere tracks the burn",
        serde_json::json!({}),
    );
    info!("hud range: velocity sphere tracks the burn (dot {alignment:.3})");

    // The pinned tail section's marker must carry the highlight style.
    let player = player_root(world);
    let pinned = world
        .entity(player)
        .get::<ComponentLock>()
        .unwrap()
        .section
        .expect("hud range: the pinned component lock vanished");
    let (selected, others): (Vec<f32>, Vec<f32>) = world
        .query_filtered::<(&Node, &ComponentLockSectionTarget), With<ComponentLockSectionMarker>>()
        .iter(world)
        .map(|(node, section)| {
            let Val::Px(px) = node.width else {
                panic!("hud range: marker width is not Val::Px");
            };
            (px, **section == pinned)
        })
        .fold(
            (Vec::new(), Vec::new()),
            |(mut sel, mut rest), (px, is_sel)| {
                if is_sel {
                    sel.push(px);
                } else {
                    rest.push(px);
                }
                (sel, rest)
            },
        );
    assert_eq!(
        selected.len(),
        1,
        "hud range: pinned section has one marker"
    );
    assert!(
        others.iter().all(|px| *px < selected[0]),
        "hud range: the pinned marker {selected:?} is not larger than its \
             siblings {others:?}"
    );
    nova_probe::probe_marker(
        world,
        "outcome: the pinned component marker is highlighted",
        serde_json::json!({}),
    );
    info!(
        "hud range: component highlight OK (selected {:.0} px)",
        selected[0]
    );
}

/// Despawn the target, so every indicator loses its anchor at once.
#[cfg(feature = "debug")]
fn kill_target(world: &mut World) {
    let target = target_root(world).expect("hud range: target ship vanished before the kill");
    // Physical destruction is the kill-cam seam; generic despawn can be cleanup.
    world.entity_mut(target).insert(IntegrityDestroyMarker);
    info!("hud range: target ship despawned");
}

/// After the kill: every indicator hid when its anchor died, the
/// component markers went with it, the kill cam holds the frozen final shot,
/// and the safety re-engaged by itself.
#[cfg(feature = "debug")]
fn assert_indicators_hid(world: &mut World) {
    let reticle_visibility = indicator_visibility::<TorpedoTargetReticleMarker>(world, "reticle");
    assert_eq!(
        reticle_visibility,
        Visibility::Hidden,
        "hud range: the reticle is still visible after its target died"
    );
    let marker_visibility =
        indicator_visibility::<AutopilotDestinationUIMarker>(world, "destination marker");
    assert_eq!(
        marker_visibility,
        Visibility::Hidden,
        "hud range: the destination marker is still visible after the GOTO target died"
    );
    let markers = world
        .query_filtered::<(), With<ComponentLockSectionMarker>>()
        .iter(world)
        .count();
    assert_eq!(
        markers, 0,
        "hud range: component markers survived their target's death"
    );

    // The KILL CAM: the target died while framed, so the panel and camera
    // HOLD the frozen final shot for KILL_CAM_SECS - this assert runs ~0.4s
    // after the kill, inside the linger (expiry-closes is unit-tested; the
    // 6s autopilot window ends before the linger does).
    let inset_cameras = world
        .query_filtered::<(), With<TargetInsetCameraMarker>>()
        .iter(world)
        .count();
    assert_eq!(
        inset_cameras, 1,
        "hud range: the kill cam must keep filming after the target's death"
    );
    let panel_visibility = *world
        .query_filtered::<&Visibility, With<TargetInsetHudMarker>>()
        .iter(world)
        .next()
        .expect("hud range: no target-inset panel node");
    assert_eq!(
        panel_visibility,
        Visibility::Visible,
        "hud range: the kill cam must hold the panel open on the final shot"
    );
    // The dead lock cleared (upkeep) and the stance is lowered: the
    // weapons safety re-engages by itself.
    let player = player_root(world);
    assert!(
        !world.entity(player).get::<WeaponsHot>().unwrap().0,
        "hud range: the safety must re-engage once the lock dies lowered"
    );
    nova_probe::probe_marker(
        world,
        "outcome: every indicator hides when its anchor dies",
        serde_json::json!({}),
    );
    info!("hud range: PASS - indicators track their anchors and hide when they die");
}
