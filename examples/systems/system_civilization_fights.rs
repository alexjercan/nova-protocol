//! system_civilization_fights: two armed ships of civilizations that are
//! Enemy with each other fight on contact; a friendly pair and a neutral pair
//! beside them do not.
//!
//! The void is `playable/shared/civilization_void.rs`'s, whose module doc
//! lists the DISCLOSED FIXTURE STATE: six patrol pickets on the Neutral side,
//! two per pair, each flying for a seeded civilization: one pair whose
//! seeded edge is Enemy, one Ally, one Neutral. The sides alone make no pair
//! hostile, so the civilization edge is the only reason to fight. Nothing
//! streams and there is no player.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: two ships of hostile civilizations target each other` | each ship of the Enemy pair carries its civilization's `CivilizationHostility`, reads the other `Hostile` through `ship_hostility` while their sides alone read `Neutral`, and takes it as its `AITarget` |
//! | 2 | `outcome: a hit lands between the hostile pair` | one ship of the Enemy pair takes a hit the other fired (`LastAttacker`) |
//! | 3 | `outcome: the friendly and the neutral pairs hold their fire` | over the whole run, no ship of the Ally or the Neutral pair takes an `AITarget` or an attributed hit, and each pair reads `Neutral` |
//! | 4 | `outcome: the civilization fight is recorded` | RECORD: seconds of play from the fixture to each target and to the first hit |
//!
//! ONE SUBJECT: who fights whom. The rule is the unit tests in
//! `nova_gameplay::hostility` and the writer's ECS test in
//! `nova_world_base::relation`.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_civilization_fights --features debug
//! # look for: `civilization fights: PASS the hostile pair targets each other`,
//! #           `autopilot: cycle complete, no panic`
//! ```

#[path = "../playable/shared/civilization_void.rs"]
mod civilization_void;
#[path = "../screenshots/shared/kit.rs"]
mod kit;

#[cfg(feature = "debug")]
use std::sync::Arc;

use bevy::prelude::*;
#[cfg(feature = "debug")]
use civilization_void::{hostility_between, ships, FightLog, PAIR_LABELS, SHIP_IDS};
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "system_civilization_fights")]
#[command(version = "1.0.0")]
#[command(
    about = "Two ships of hostile civilizations fight on contact; a friendly and a neutral pair do \
             not. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

/// Real seconds the void gets to load and weigh its hulls.
#[cfg(feature = "debug")]
const LOAD_DEADLINE_SECS: f32 = 120.0;

/// Real seconds the hostile pair gets to target each other, on lavapipe.
#[cfg(feature = "debug")]
const TARGET_DEADLINE_SECS: f32 = 120.0;

/// Real seconds the hostile pair gets to land a hit, on lavapipe.
#[cfg(feature = "debug")]
const HIT_DEADLINE_SECS: f32 = 300.0;

/// The script type, named once so the step list and its helpers agree.
#[cfg(feature = "debug")]
type Script = nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates>;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(civilization_void::plugin(false))
        .build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(fight_script());
    }

    app.run()
}

/// Claim 1: the hostile pair reads hostile by its civilizations alone and
/// targets each other.
#[cfg(feature = "debug")]
fn assert_the_targets(world: &mut World) {
    let roots = ships(world).expect("civilization fights: the ships are up");
    let [a, b] = roots[0];
    for root in [a, b] {
        assert!(
            world.get::<CivilizationHostility>(root).is_some(),
            "civilization fights: the writer gave every hostile ship its civilization"
        );
        assert_eq!(
            world.get::<Allegiance>(root),
            Some(&Allegiance::Neutral),
            "civilization fights: the hostile pair flies the Neutral side"
        );
    }
    assert_eq!(
        hostility(world.get::<Allegiance>(a), world.get::<Allegiance>(b)),
        HostilityType::Neutral,
        "civilization fights: the sides alone make no fight"
    );
    assert_eq!(
        hostility_between(world, a, b),
        HostilityType::Hostile,
        "civilization fights: the Enemy edge makes the pair hostile"
    );
    let target = |root| world.get::<AITarget>(root).and_then(|target| target.0);
    assert_eq!(
        (target(a), target(b)),
        (Some(b), Some(a)),
        "civilization fights: each hostile ship targets the other"
    );
    nova_probe::probe_marker(
        world,
        "outcome: two ships of hostile civilizations target each other",
        serde_json::json!({ "a": SHIP_IDS[0][0], "b": SHIP_IDS[0][1] }),
    );
    info!("civilization fights: PASS the hostile pair targets each other");
}

/// Claim 2: a hit of one hostile ship landed on the other.
#[cfg(feature = "debug")]
fn assert_the_hit(world: &mut World) {
    let roots = ships(world).expect("civilization fights: the ships are up");
    let [a, b] = roots[0];
    let attacker = |root| world.get::<LastAttacker>(root).map(|last| last.attacker);
    assert!(
        attacker(a) == Some(b) || attacker(b) == Some(a),
        "civilization fights: a hit lands between the hostile pair: {:?} {:?}",
        attacker(a),
        attacker(b)
    );
    nova_probe::probe_marker(
        world,
        "outcome: a hit lands between the hostile pair",
        serde_json::json!({ "a_hit_by_b": attacker(a) == Some(b), "b_hit_by_a": attacker(b) == Some(a) }),
    );
    info!("civilization fights: PASS a hit lands between the hostile pair");
}

/// Claims 3 and 4: the calm pairs held and the times.
#[cfg(feature = "debug")]
fn assert_the_calm_pairs(world: &mut World) {
    let roots = ships(world).expect("civilization fights: the ships are up");
    for (pair, label) in PAIR_LABELS.iter().enumerate().skip(1) {
        let [a, b] = roots[pair];
        assert!(
            world.get::<CivilizationHostility>(a).is_some()
                && world.get::<CivilizationHostility>(b).is_some(),
            "civilization fights: the writer gave the {label} pair its civilizations"
        );
        assert_eq!(
            hostility_between(world, a, b),
            HostilityType::Neutral,
            "civilization fights: the {label} pair reads Neutral"
        );
    }
    let log = world.resource::<FightLog>();
    assert!(
        log.calm_engaged.is_empty(),
        "civilization fights: the calm pairs hold their fire: {:?}",
        log.calm_engaged
    );
    let landed = log
        .landed_at
        .expect("civilization fights: the fixture landed");
    let since = |at: Option<f32>| at.map(|at| at - landed);
    let record = serde_json::json!({
        "target_a_s": since(log.targeted_at[0]),
        "target_b_s": since(log.targeted_at[1]),
        "hit_s": since(log.hit_at),
    });
    info!("civilization fights: PASS the friendly and the neutral pairs hold their fire");
    info!("civilization fights: RECORD {record}");
    nova_probe::probe_marker(
        world,
        "outcome: the friendly and the neutral pairs hold their fire",
        serde_json::json!({ "calm_ships": 4 }),
    );
    nova_probe::probe_marker(world, "outcome: the civilization fight is recorded", record);
}

/// The walk: stage the void, wait for the targets, then the hit, then
/// check the calm pairs.
#[cfg(feature = "debug")]
fn fight_script() -> Script {
    let diagnose = |world: &World| format!("{:?}", world.get_resource::<FightLog>());
    Script::new()
        .step("load the six pickets and land the fixture")
        .enter(GameStates::Loading)
        .until(Arc::new(|world: &World| {
            world
                .get_resource::<FightLog>()
                .is_some_and(|log| log.landed_at.is_some())
        }))
        .diagnose(diagnose)
        .deadline(LOAD_DEADLINE_SECS)
        .add()
        .step("the hostile pair targets each other")
        .until(Arc::new(|world: &World| {
            world
                .get_resource::<FightLog>()
                .is_some_and(|log| log.targeted_at.iter().all(Option::is_some))
        }))
        .diagnose(diagnose)
        .deadline(TARGET_DEADLINE_SECS)
        .add()
        .step("check the targets")
        .on_enter(assert_the_targets)
        .add()
        .step("a hit lands between the hostile pair")
        .until(Arc::new(|world: &World| {
            world
                .get_resource::<FightLog>()
                .is_some_and(|log| log.hit_at.is_some())
        }))
        .diagnose(diagnose)
        .deadline(HIT_DEADLINE_SECS)
        .add()
        .step("check the hit")
        .on_enter(assert_the_hit)
        .add()
        .step("check the calm pairs")
        .on_enter(assert_the_calm_pairs)
        .add()
}
