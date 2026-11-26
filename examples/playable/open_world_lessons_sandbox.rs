//! open_world_lessons_sandbox: the open-world lesson cues by hand, in a void
//! with a station you dock at, a station you own and a ship in your fleet.
//!
//! The void is `shared/ships_stations_void.rs`'s and the cues are
//! `shared/lesson_cues.rs`'s; both module docs list the DISCLOSED FIXTURE
//! STATE. The training record is inert, so every lesson is new on each run
//! and your own record is never read or written.
//!
//! What to try, in this order (one card shows at a time, bottom right).
//! The cues count from the dock at SHOP on: the Escort already flies in
//! your fleet and HOME is already yours, so those two cue nothing.
//!
//! 1. `Tab`, the Ships tab: Buying ships and stations shows. Pick the Shop
//!    Hauler row (For hire), then Buy: the card reads `done`;
//! 2. the Shop Hauler joined your fleet: Your fleet shows next. On the Ships
//!    tab, pick a fleet ship, then Hold or Follow;
//! 3. the Stations tab, Buy station on SHOP: Running a station shows.
//!    Press In on SHOP's Credits, or pick a Production recipe;
//! 4. close the interface, undock (the docking key), then lock HOME with
//!    the radar: Docking at a station shows. Fly to a free port of HOME and
//!    press the docking key;
//! 5. `Tab`, the Inventory pane: Crafting shows. The tender has nothing to
//!    craft from, so it stays on the card until it times out.
//!
//! The diagnostics layer (F3) is on at start: the panel lists each lesson's
//! record status and the lesson on the card.
//!
//! ```text
//! nix develop --command cargo run --example open_world_lessons_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk opens the Ships tab, waits for the deals card, shoots `open-world-lessons-sandbox.png`
//! with `NOVA_CAPTURE=1`, and exits. `system_open_world_lessons` walks four
//! lessons to completion.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "shared/lesson_cues.rs"]
mod lesson_cues;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/ships_stations_void.rs"]
mod ships_stations_void;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use clap::Parser;
use diagnostics::DiagnosticsPanel;
use lesson_cues::{card, status, VOID_LESSONS};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

#[derive(Parser)]
#[command(name = "open_world_lessons_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Open-world lesson cues by hand: a fleet, an owned station, a station to buy and a \
             station to dock at",
    long_about = None
)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins((ships_stations_void::plugin, lesson_cues::plugin))
        .build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "Lesson cards show bottom right. Ships: buy the Shop Hauler. Stations: Buy station.",
    ));
    app.add_systems(
        PostUpdate,
        draw_the_lessons
            .in_set(diagnostics::DiagnosticsSystems)
            .run_if(in_state(GameStates::Playing)),
    );
    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.add_plugins(smoke::script());
    app.run()
}

/// Each lesson's record status and the card on the panel.
fn draw_the_lessons(world: &mut World) {
    let mut lines: Vec<String> = VOID_LESSONS
        .iter()
        .chain(["world_craft"].iter())
        .map(|lesson| format!("{lesson}: {:?}", status(world, lesson)))
        .collect();
    lines.push(match card(world) {
        Some((lesson, done)) => format!("Card: {lesson}{}", if done { ", done" } else { "" }),
        None => "Card: none".to_string(),
    });
    let mut panel = world.resource_mut::<DiagnosticsPanel>();
    for line in lines {
        panel.line(line);
    }
}

mod smoke {
    use std::sync::Arc;

    use lesson_cues::{card_shows, session_open};
    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::pane::InterfacePaneType,
    };
    use ships_stations_void::Staging;

    use super::*;

    /// Seconds the walk gives the void to load, land and dock.
    const LOAD_SECS: f32 = 180.0;
    /// Seconds the deals card gets to show.
    const BEAT_SECS: f32 = 120.0;
    /// Frames the card gets to settle before the shot.
    const SETTLE_FRAMES: u32 = 10;
    /// The frame the walk shoots.
    const SHOT: &str = "open-world-lessons-sandbox.png";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        AutopilotPlugin::<GameStates>::new()
            .step("open world lessons sandbox: load the void and dock")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.docked)
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("open world lessons sandbox: the session stands")
            .until(when(session_open))
            .deadline(BEAT_SECS)
            .add()
            .step("open world lessons sandbox: open Ships, the deals card shows")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Ships);
            })
            .until(when(|world| card_shows(world, "world_station_deals")))
            .deadline(BEAT_SECS)
            .add()
            .step("open world lessons sandbox: settle the card")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("open world lessons sandbox: shoot the card")
            .on_enter(|world: &mut World| {
                info!("open world lessons sandbox: PASS the deals card shows over Ships");
                shoot(world, SHOT);
            })
            .until(shot_written(SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}
