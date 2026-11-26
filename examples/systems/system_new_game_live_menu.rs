//! system_new_game_live_menu: New Game's world generation runs off the main
//! thread, so the menu and its backdrop keep running while a seed is drawn.
//!
//! Boots the shipped app (via [`editor_app`]) and walks the real menu under
//! the harness pointer: New Game, Randomize [`RANDOMIZES`] times, each one
//! waited on until the chart drew the new seed, then Next and Create, until
//! the first gameplay frame. It never plays.
//!
//! ONE SUBJECT: the menu stays live while a seed is drawn, and Create takes
//! the start the draw found. Every frame's real delta is recorded per beat,
//! and the run logs the longest and the median frame of each beat:
//! `new_game_live_menu: <beat> frames=N max_ms=.. median_ms=..`. The numbers
//! are a report, never an assertion: a frame time depends on the host. The
//! walk asserts the states instead: on every frame the typed seed is not yet
//! drawn, Next stands greyed; the world opens on the seed the field held.
//!
//! `NOVA_CAPTURE=1` also shoots the menu on the frame after the last
//! Randomize (`draw-a.png`, Next greyed over the older chart) and
//! [`SHOT_GAP_FRAMES`] later (`draw-b.png`: the backdrop moved), under
//! `NOVA_CAPTURE_DIR`, and the first gameplay frame once the load panel is
//! down (`first-play.png`).
//!
//! ```text
//! NOVA_AUTOPILOT=1 NOVA_AUTOPILOT_DEADLINE=900 \
//!   cargo run --example system_new_game_live_menu --features debug
//! # look for: `new_game_live_menu: <beat> frames=.. max_ms=..`,
//! #           `new_game_live_menu: Next stood greyed .. frames while a seed was drawn`,
//! #           `new_game_live_menu: the world opened on seed ..`,
//! #           `autopilot: cycle complete, no panic`
//! ```

use bevy::{prelude::*, ui::InteractionDisabled};
use clap::Parser;
use nova_protocol::prelude::*;
use nova_ui::widget::TextFieldValue;

#[derive(Parser)]
#[command(name = "system_new_game_live_menu")]
#[command(version = "1.0.0")]
#[command(
    about = "New Game's seed preview is drawn off the main thread: the menu stays live. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

const NEW_GAME_BUTTON: &str = "New Game Button";
const SEED_FIELD: &str = "World Seed Field";
const RANDOMIZE_BUTTON: &str = "Randomize Seed Button";
const WORLD_NEXT_BUTTON: &str = "World Next Button";
const CREATE_WORLD_BUTTON: &str = "Create World Button";
/// The panel Create raises over the scenario swap; gameplay shows once it is
/// down.
const LOAD_PANEL: &str = "Scenario Loading Screen";

/// How many times the walk presses Randomize; the last press is shot.
const RANDOMIZES: u32 = 3;

/// Real seconds the menu gets to load on a software rasterizer.
const MENU_SECS: f32 = 300.0;

/// Real seconds Create gets to reach the first gameplay frame on a software
/// rasterizer.
const BUILD_SECS: f32 = 600.0;

/// Frames between the first shot, taken while a seed is drawn, and the
/// second: long enough for the backdrop to move visibly on a software
/// rasterizer.
const SHOT_GAP_FRAMES: u32 = 6;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();

    // This run's own settings and saved worlds: Create makes a world.
    std::env::set_var(
        nova_assets::storage::CONFIG_ROOT_ENV,
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/example-profiles/{}-{}-{}",
            env!("CARGO_CRATE_NAME"),
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock is after 1970")
                .as_nanos(),
        )),
    );

    let mut app = editor_app(true, None);
    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
    }
    app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
    app.init_resource::<FrameLog>();
    app.add_systems(Last, record_frame);
    app.add_plugins(walk());
    app.run()
}

/// Every frame's real delta by the beat it fell in, and what the world step
/// showed while a seed was drawn.
#[derive(Resource, Default)]
struct FrameLog {
    beat: &'static str,
    frames: Vec<(&'static str, f32)>,
    /// Frames on the world step whose typed seed was not drawn yet.
    drawing_frames: u32,
    /// Of those, the frames Next stood live: each one is a fault.
    live_next_frames: u32,
    /// The seed the field held when Create was pressed.
    created_seed: Option<u32>,
}

fn record_frame(world: &mut World) {
    let beat = world.resource::<FrameLog>().beat;
    if beat.is_empty() {
        return;
    }
    let ms = world.resource::<Time<Real>>().delta_secs() * 1000.0;
    let drawing = matches!(beat, "open" | "randomize")
        && !chart_drew_the_field(world)
        && field_value(world, SEED_FIELD).is_some();
    let next_live = world
        .try_query::<(&Name, Has<InteractionDisabled>)>()
        .is_some_and(|mut nodes| {
            nodes
                .iter(world)
                .any(|(name, disabled)| name.as_str() == WORLD_NEXT_BUTTON && !disabled)
        });
    let mut log = world.resource_mut::<FrameLog>();
    log.frames.push((beat, ms));
    if drawing {
        log.drawing_frames += 1;
        if next_live {
            log.live_next_frames += 1;
        }
    }
}

fn set_beat(beat: &'static str) -> impl Fn(&mut World) + Send + Sync + 'static {
    move |world: &mut World| world.resource_mut::<FrameLog>().beat = beat
}

fn when(
    check: impl Fn(&World) -> bool + Send + Sync + 'static,
) -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(check)
}

fn field_value(world: &World, name: &str) -> Option<String> {
    world
        .try_query::<(&Name, &TextFieldValue)>()?
        .iter(world)
        .find(|(node, _)| node.as_str() == name)
        .map(|(_, value)| value.0.clone())
}

fn seed_start(world: &World) -> Option<SeedStart> {
    world
        .try_query::<(&Name, &SeedStart)>()?
        .iter(world)
        .find(|(node, _)| node.as_str() == SEED_FIELD)
        .map(|(_, start)| start.clone())
}

/// The chart drew the seed the field holds.
fn chart_drew_the_field(world: &World) -> bool {
    let typed = field_value(world, SEED_FIELD).and_then(|text| text.parse::<u32>().ok());
    typed.is_some() && seed_start(world).map(|start| start.seed) == typed
}

fn menu_up(world: &World) -> bool {
    world.try_query::<&Name>().is_some_and(|mut names| {
        names
            .iter(world)
            .any(|name| name.as_str() == NEW_GAME_BUTTON)
    })
}

/// Log the longest and the median frame of each beat, in walk order, and
/// what Next showed while a seed was drawn.
fn report(world: &mut World) {
    let log = world.resource::<FrameLog>();
    let mut beats: Vec<&'static str> = Vec::new();
    for (beat, _) in &log.frames {
        if !beats.contains(beat) {
            beats.push(beat);
        }
    }
    for beat in beats {
        let mut ms: Vec<f32> = log
            .frames
            .iter()
            .filter(|(b, _)| *b == beat)
            .map(|(_, ms)| *ms)
            .collect();
        ms.sort_by(f32::total_cmp);
        info!(
            "new_game_live_menu: {beat} frames={} max_ms={:.1} median_ms={:.1}",
            ms.len(),
            ms.last().copied().unwrap_or_default(),
            ms[ms.len() / 2],
        );
    }
    info!(
        "new_game_live_menu: Next stood greyed {} frames while a seed was drawn",
        log.drawing_frames - log.live_next_frames
    );
    let (drawing, live) = (log.drawing_frames, log.live_next_frames);
    assert_eq!(
        live, 0,
        "new_game_live_menu: Next must stand greyed while the typed seed is drawn"
    );
    nova_probe::probe_marker(
        world,
        "outcome: Next stands greyed while the typed seed is drawn",
        serde_json::json!({ "drawing_frames": drawing }),
    );
}

fn click_randomize(
    script: nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates>,
) -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    script.click_named(
        "click Randomize",
        RANDOMIZE_BUTTON,
        pointer_released(),
        BEAT_DEADLINE_SECS,
    )
}

fn walk() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let mut script = nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("reach the main menu")
        .until(ui_node_present(NEW_GAME_BUTTON))
        .deadline(MENU_SECS)
        .add()
        .step("settle the menu and its backdrop")
        .on_enter(|world: &mut World| {
            hide_dev_overlays(world);
            set_beat("menu")(world);
        })
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("open New Game")
        .on_enter(set_beat("open"))
        .add()
        .click_named(
            "click New Game",
            NEW_GAME_BUTTON,
            ui_node_present(WORLD_NEXT_BUTTON),
            BEAT_DEADLINE_SECS,
        )
        .step("the chart draws the first seed")
        .until(when(chart_drew_the_field))
        .deadline(BEAT_DEADLINE_SECS)
        .add();
    for _ in 1..RANDOMIZES {
        script = click_randomize(
            script
                .step("randomize the seed")
                .on_enter(set_beat("randomize"))
                .add(),
        )
        .step("the chart draws the new seed")
        .until(when(chart_drew_the_field))
        .deadline(BEAT_DEADLINE_SECS)
        .add();
    }
    script = click_randomize(script);
    script
        .step("shoot the menu while the seed is drawn")
        .on_enter(|world: &mut World| shoot(world, "draw-a.png"))
        .until(shot_written("draw-a.png"))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("let the backdrop move")
        .until(frames(SHOT_GAP_FRAMES))
        .add()
        .step("shoot the menu again")
        .on_enter(|world: &mut World| shoot(world, "draw-b.png"))
        .until(shot_written("draw-b.png"))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("the chart draws the last seed")
        .until(when(chart_drew_the_field))
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("rest on the drawn seed")
        .on_enter(set_beat("drawn"))
        .until(frames(SETTLE_FRAMES))
        .add()
        .click_named(
            "click Next",
            WORLD_NEXT_BUTTON,
            ui_node_present(CREATE_WORLD_BUTTON),
            BEAT_DEADLINE_SECS,
        )
        .step("note the seed Create takes")
        .on_enter(|world: &mut World| {
            let seed = field_value(world, SEED_FIELD)
                .and_then(|text| text.parse::<u32>().ok())
                .expect("new_game_live_menu: the seed field holds a seed");
            world.resource_mut::<FrameLog>().created_seed = Some(seed);
            set_beat("create")(world);
        })
        .add()
        .click_named(
            "click Create",
            CREATE_WORLD_BUTTON,
            state_is(GameStates::Playing),
            BEAT_DEADLINE_SECS,
        )
        .step("the scenario is built and its load panel is down")
        .on_enter(set_beat("load"))
        .until(and(
            and(player_ship_present(), scenario_is_built()),
            nova_protocol::nova_debug::harness::not(ui_node_present(LOAD_PANEL)),
        ))
        .deadline(BUILD_SECS)
        .add()
        .step("the first gameplay frame")
        .on_enter(|world: &mut World| {
            set_beat("play")(world);
            assert!(
                !menu_up(world),
                "new_game_live_menu: the menu must be gone once gameplay is up"
            );
            nova_probe::probe_marker(
                world,
                "outcome: the menu is gone once gameplay is up",
                serde_json::json!({}),
            );
            let created = world.resource::<FrameLog>().created_seed;
            let session = world.resource::<OpenWorldSession>().seed;
            assert_eq!(
                Some(session),
                created,
                "new_game_live_menu: the world must open on the seed Create took"
            );
            nova_probe::probe_marker(
                world,
                "outcome: the world opens on the seed Create took",
                serde_json::json!({ "seed": session }),
            );
            info!("new_game_live_menu: the world opened on seed {session}");
            shoot(world, "first-play.png");
        })
        .until(shot_written("first-play.png"))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("report the frames")
        .on_enter(report)
        .add()
}
