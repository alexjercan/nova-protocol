//! civilization_fights_sandbox: watch two ships of civilizations that are
//! Enemy with each other fight on contact, beside a friendly pair and a
//! neutral pair that do not.
//!
//! The void is `shared/civilization_void.rs`'s, whose module doc lists the
//! DISCLOSED FIXTURE STATE: six patrol pickets on the Neutral side, two per
//! pair, each flying for a seeded civilization. The hostile pair stands
//! ahead of you, the friendly pair about 2 km behind you, the neutral pair
//! about 4 km ahead, beyond the fight. You fly an unarmed light freighter; every picket is
//! Neutral to you.
//!
//! What to try:
//!
//! 1. watch ahead: the hostile pair turns on each other and trades fire;
//! 2. turn round, then fly past the fight: the friendly and the neutral
//!    pairs hold station;
//! 3. `F3`: the panel names each ship's civilization, target and hostility to
//!    its partner.
//!
//! ```text
//! nix develop --command cargo run --example civilization_fights_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk turns you onto the hostile pair, waits for its first hit, checks
//! that the calm pairs hold, shoots `civilization-fights-sandbox.png` with
//! `NOVA_CAPTURE=1`, and exits. `system_civilization_fights` asserts every claim.

#[path = "shared/civilization_void.rs"]
mod civilization_void;
#[path = "../screenshots/shared/kit.rs"]
mod kit;

use bevy::prelude::*;
use civilization_void::{hostility_between, ships, PAIR_LABELS, SHIP_IDS};
use clap::Parser;
use diagnostics::DiagnosticsPanel;
use nova_protocol::{nova_debug::diagnostics, prelude::*};

#[derive(Parser)]
#[command(name = "civilization_fights_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Watch two ships of hostile civilizations fight on contact beside a friendly and a \
             neutral pair that do not",
    long_about = None
)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(civilization_void::plugin(true))
        .build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "ahead: the hostile pair fights; behind and beyond it: the friendly and neutral pairs hold",
    ));
    app.add_systems(
        PostUpdate,
        draw_the_pairs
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

/// Each ship's civilization, target and hostility to its partner.
fn draw_the_pairs(world: &mut World) {
    let Some(roots) = ships(world) else {
        return;
    };
    let mut lines = Vec::new();
    for (pair, label) in PAIR_LABELS.iter().enumerate() {
        let [a, b] = roots[pair];
        lines.push(format!(
            "{label} pair: {:?}",
            hostility_between(world, a, b)
        ));
        for (index, root) in [a, b].into_iter().enumerate() {
            let civilization = world
                .get::<CivilizationHostility>(root)
                .map_or("-".to_string(), |hostility| hostility.civilization.name());
            let target = world.get::<AITarget>(root).and_then(|target| target.0);
            lines.push(format!(
                "  {}: {civilization}, target {}",
                SHIP_IDS[pair][index],
                match target {
                    Some(target) if target == [b, a][index] => "partner",
                    Some(_) => "other",
                    None => "none",
                }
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

    use civilization_void::FightLog;
    use nova_protocol::nova_debug::harness::{
        aim_screen_centre_at, shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS,
    };

    use super::*;

    /// Seconds the walk gives the void to load and land.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds the hostile pair gets to land a hit.
    const FIGHT_SECS: f32 = 300.0;
    /// Frames the fight runs on after the first hit before the shot. Short:
    /// two pickets neutralize each other within seconds, and the camera
    /// already turned onto them while the walk waited for the hit.
    const SETTLE_FRAMES: u32 = 10;
    /// The frame the walk shoots.
    const SHOT: &str = "civilization-fights-sandbox.png";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// Keep the hostile pair's midpoint under the screen centre, so the shot
    /// frames the fight over the hull rather than the hull alone.
    fn watch_the_fight(world: &mut World, _: f32, _: u32) {
        let Some(roots) = ships(world) else {
            return;
        };
        let [a, b] = roots[0];
        let at = |root| {
            world
                .get::<Transform>(root)
                .map(|transform| transform.translation)
        };
        if let (Some(a), Some(b)) = (at(a), at(b)) {
            aim_screen_centre_at(world, (a + b) * 0.5);
        }
    }

    /// The calm pairs never targeted or took a hit.
    fn assert_calm(world: &mut World) {
        let log = world.resource::<FightLog>();
        assert!(
            log.calm_engaged.is_empty(),
            "civilization_fights_sandbox: the calm pairs hold: {:?}",
            log.calm_engaged
        );
        info!("civilization_fights_sandbox: PASS the hostile pair fights and the calm pairs hold");
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        AutopilotPlugin::<GameStates>::new()
            .step("civilization fights sandbox: load the void")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<FightLog>()
                    .is_some_and(|log| log.landed_at.is_some())
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("civilization fights sandbox: the hostile pair lands a hit")
            .until(when(|world| {
                world
                    .get_resource::<FightLog>()
                    .is_some_and(|log| log.hit_at.is_some())
            }))
            .each(watch_the_fight)
            .deadline(FIGHT_SECS)
            .add()
            .step("civilization fights sandbox: let the fight run")
            .each(watch_the_fight)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("civilization fights sandbox: check the calm pairs")
            .on_enter(assert_calm)
            .add()
            .step("civilization fights sandbox: shoot the fight")
            .on_enter(|world: &mut World| shoot(world, SHOT))
            .until(shot_written(SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}
