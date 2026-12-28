//! pirate_goal_sandbox: fly the pirate start, raid a Neutral trader, an
//! Enemy raider and a friendly ship, and watch the goal count each raid.
//!
//! The void is `shared/pirate_goal_void.rs`'s, whose module doc lists the
//! DISCLOSED FIXTURE STATE: you fly the `pirate` start role's raider with
//! its kit; three patrol pickets stand 2.4 km round you, the Neutral trader
//! ahead, the Enemy raider behind and to the right, the friendly ship on
//! your side behind and to the left. The Enemy raider fights you; the other
//! two answer only once your fire crosses their threshold. Nothing streams.
//!
//! What to try:
//!
//! 1. `F3`: the panel reads the pirate's step 1, `GOAL-1 Ships raided 0 / 3`,
//!    and each target's side, market and state;
//! 2. fly at a target and fire the PDCs (left mouse) until it goes dead: the
//!    line counts one, whatever the target's side and whether it trades;
//! 3. raid all three: the line reads `3 / 3 met`.
//!
//! ```text
//! nix develop --command cargo run --example pirate_goal_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk waits for the void, checks that the line reads `0 / 3`, shoots
//! `pirate-goal-sandbox.png` with `NOVA_CAPTURE=1`, and exits.
//! `system_pirate_raids` asserts every raid.

#[path = "shared/pirate_goal_void.rs"]
mod pirate_goal_void;

use bevy::prelude::*;
use clap::Parser;
use diagnostics::DiagnosticsPanel;
use nova_protocol::{nova_debug::diagnostics, prelude::*};
use pirate_goal_void::{cast, RaidLine, TARGET_LABELS};

#[derive(Parser)]
#[command(name = "pirate_goal_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Fly the pirate start, raid a Neutral trader, an Enemy raider and a friendly ship, and \
             watch the goal count each raid",
    long_about = None
)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = pirate_goal_void::app();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "raid any of the three: each ship you take out counts toward GOAL-1",
    ));
    app.add_systems(
        PostUpdate,
        draw_the_goal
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

/// The goal line, then each target's side, market and state.
fn draw_the_goal(world: &mut World) {
    let mut lines = Vec::new();
    if let Some((label, have, need)) = world.resource::<RaidLine>().0.clone() {
        let met = if have >= need { " met" } else { "" };
        lines.push(format!("GOAL-1 {label} {have} / {need}{met}"));
    }
    if let Some((_, targets)) = cast(world) {
        for (index, target) in targets.into_iter().enumerate() {
            let side = world
                .get::<Allegiance>(target)
                .map_or("-".to_string(), |side| format!("{side:?}"));
            let market = if world.get::<TraderMarket>(target).is_some() {
                "market"
            } else {
                "no market"
            };
            let state = if world.get::<NeutralizedMarker>(target).is_some() {
                "dead"
            } else {
                "live"
            };
            lines.push(format!(
                "  {}: {side}, {market}, {state}",
                TARGET_LABELS[index]
            ));
        }
    }
    let mut panel = world.resource_mut::<DiagnosticsPanel>();
    for line in lines {
        panel.line(line);
    }
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{
        shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS,
    };
    use pirate_goal_void::RaidLog;

    use super::*;

    /// Seconds the walk gives the void to load and land.
    const LOAD_SECS: f32 = 120.0;
    /// Frames the void runs after the landing before the shot.
    const SETTLE_FRAMES: u32 = 10;
    /// The frame the walk shoots.
    const SHOT: &str = "pirate-goal-sandbox.png";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The goal line opens at no raid.
    fn assert_the_line(world: &mut World) {
        let line = world.resource::<RaidLine>().0.clone();
        assert_eq!(
            line,
            Some(("Ships raided".to_string(), 0, 3)),
            "pirate_goal_sandbox: the pirate's step 1 opens at 0 of 3"
        );
        info!("pirate_goal_sandbox: PASS the goal line reads Ships raided 0 / 3");
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        AutopilotPlugin::<GameStates>::new()
            .step("pirate goal sandbox: load the void")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<RaidLog>()
                    .is_some_and(|log| log.landed_at.is_some())
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("pirate goal sandbox: let the void settle")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("pirate goal sandbox: check the goal line")
            .on_enter(assert_the_line)
            .add()
            .step("pirate goal sandbox: shoot the void")
            .on_enter(|world: &mut World| shoot(world, SHOT))
            .until(shot_written(SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}
