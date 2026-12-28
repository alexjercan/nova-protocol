//! system_pirate_raids: the pirate's goal counts a raid on any ship it
//! neutralizes, whatever the ship's side and whether it trades: a Neutral
//! trader, an Enemy raider with no market and a ship on the player's side
//! each count one, and three meet step 1.
//!
//! The void is `playable/shared/pirate_goal_void.rs`'s, whose module doc
//! lists the DISCLOSED FIXTURE STATE: the pirate start role's raider, with a
//! Neutral trader, an Enemy raider with no market and a friendly ship on the
//! Player side round it, each a patrol picket. Nothing streams. The range
//! takes each target out through the production damage path: one
//! `HealthApplyDamage` from the player's ship on each of the target's weapons
//! and thrusters, so the hit is the player's (`LastAttacker`) and the hull's own
//! neutralize rule lands its `NeutralizedMarker`. Flying and shooting are
//! not the subject.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: the pirate's goal opens at no raid` | the cast stands as staged (a Neutral trader with a market, an Enemy raider with none, a Player-side ship with one) and the pirate's step 1 reads `Ships raided 0 / 3` |
//! | 2 | `outcome: a neutral trader the player neutralizes counts one raid` | the Neutral trader is neutralized by the player's hit and the line reads `1 / 3` |
//! | 3 | `outcome: an enemy raider with no market counts one raid` | the Enemy raider, which carries no market, is neutralized by the player's hit and the line reads `2 / 3` |
//! | 4 | `outcome: a friendly ship counts one raid and meets the step` | the Player-side ship is neutralized by the player's hit and the line reads `3 / 3`, met |
//! | 5 | `outcome: the raids are recorded` | RECORD: seconds of play from the fixture to each neutralization |
//!
//! ONE SUBJECT: what the goal counts as a raid. The rule's edges (a station,
//! a ship of the player's own, another ship's kill, an old hit) are the ECS
//! test in `nova_world_base::goal`.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_pirate_raids --features debug
//! # look for: `pirate raids: PASS a friendly ship meets the step`,
//! #           `autopilot: cycle complete, no panic`
//! ```

#[path = "../playable/shared/pirate_goal_void.rs"]
mod pirate_goal_void;

#[cfg(feature = "debug")]
use std::sync::Arc;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;
#[cfg(feature = "debug")]
use pirate_goal_void::{cast, RaidLine, RaidLog, TARGET_LABELS};

#[derive(Parser)]
#[command(name = "system_pirate_raids")]
#[command(version = "1.0.0")]
#[command(
    about = "The pirate's goal counts a raid on a Neutral trader, an Enemy raider with no market \
             and a friendly ship alike. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

/// Real seconds the void gets to load and weigh its hulls.
#[cfg(feature = "debug")]
const LOAD_DEADLINE_SECS: f32 = 120.0;

/// Real seconds a target gets to read neutralized after the hit, on
/// lavapipe.
#[cfg(feature = "debug")]
const NEUTRALIZE_DEADLINE_SECS: f32 = 60.0;

/// The hit points one staged hit spends: past any flight computer's health.
#[cfg(feature = "debug")]
const STAGED_HIT: f32 = 1.0e6;

/// The script type, named once so the step list and its helpers agree.
#[cfg(feature = "debug")]
type Script = nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates>;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = pirate_goal_void::app();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(raid_script());
    }

    app.run()
}

/// The pirate's step 1 line: label, have, need.
#[cfg(feature = "debug")]
fn line(world: &World) -> (String, u64, u64) {
    world
        .resource::<RaidLine>()
        .0
        .clone()
        .expect("pirate raids: the pirate's goal has a step 1")
}

/// Claim 1: the cast stands as staged and nothing is counted.
#[cfg(feature = "debug")]
fn assert_the_cast(world: &mut World) {
    let (_, targets) = cast(world).expect("pirate raids: the cast is up");
    let sides = [Allegiance::Neutral, Allegiance::Enemy, Allegiance::Player];
    let markets = [true, false, true];
    for (index, target) in targets.into_iter().enumerate() {
        assert_eq!(
            world.get::<Allegiance>(target),
            Some(&sides[index]),
            "pirate raids: the {} flies its side",
            TARGET_LABELS[index]
        );
        assert_eq!(
            world.get::<TraderMarket>(target).is_some(),
            markets[index],
            "pirate raids: the {} carries a market or none as staged",
            TARGET_LABELS[index]
        );
        assert!(
            world.get::<NeutralizedMarker>(target).is_none(),
            "pirate raids: the {} starts intact",
            TARGET_LABELS[index]
        );
    }
    assert_eq!(
        line(world),
        ("Ships raided".to_string(), 0, 3),
        "pirate raids: the pirate's step 1 opens at 0 of 3"
    );
    nova_probe::probe_marker(
        world,
        "outcome: the pirate's goal opens at no raid",
        serde_json::json!({ "line": line(world) }),
    );
    info!("pirate raids: PASS the pirate's goal opens at no raid");
}

/// Every flight computer's health node under `root`.
#[cfg(feature = "debug")]
fn fighting_parts(world: &mut World, root: Entity) -> Vec<Entity> {
    let sections: Vec<Entity> = world
        .query_filtered::<(Entity, &ChildOf), Or<(
            With<TurretSectionMarker>,
            With<TorpedoSectionMarker>,
            With<RailgunSectionMarker>,
            With<ThrusterSectionMarker>,
        )>>()
        .iter(world)
        .filter(|(_, parent)| parent.parent() == root)
        .map(|(section, _)| section)
        .collect();
    sections
        .into_iter()
        .filter_map(|section| {
            if world.get::<Health>(section).is_some() {
                return Some(section);
            }
            world.get::<Children>(section).and_then(|children| {
                children
                    .iter()
                    .find(|child| world.get::<Health>(*child).is_some())
            })
        })
        .collect()
}

/// Land one staged hit from the player's ship on each weapon and thruster
/// of target `index`.
#[cfg(feature = "debug")]
fn hit_target(world: &mut World, index: usize) {
    let (player, targets) = cast(world).expect("pirate raids: the cast is up");
    let nodes = fighting_parts(world, targets[index]);
    assert!(
        !nodes.is_empty(),
        "pirate raids: the {} has a weapon or a thruster",
        TARGET_LABELS[index]
    );
    for node in nodes {
        world.trigger(HealthApplyDamage {
            entity: node,
            source: Some(player),
            amount: STAGED_HIT,
        });
    }
    info!("pirate raids: the player hits the {}", TARGET_LABELS[index]);
}

/// Claims 2 to 4: target `index` went down to the player's hit and the
/// line counts `index + 1`.
#[cfg(feature = "debug")]
fn assert_the_raid(world: &mut World, index: usize, marker: &str, pass: &str) {
    let (player, targets) = cast(world).expect("pirate raids: the cast is up");
    let target = targets[index];
    assert_eq!(
        world.get::<LastAttacker>(target).map(|last| last.attacker),
        Some(player),
        "pirate raids: the {} was last hit by the player",
        TARGET_LABELS[index]
    );
    let (_, raids) = world.resource::<RaidLog>().neutralized[index]
        .expect("pirate raids: the target is neutralized");
    let need = 3;
    let have = index as u64 + 1;
    assert_eq!(
        u64::from(raids),
        have,
        "pirate raids: the {} counts one raid on the frame it goes down",
        TARGET_LABELS[index]
    );
    assert_eq!(
        line(world),
        ("Ships raided".to_string(), have, need),
        "pirate raids: the line reads {have} of {need}"
    );
    nova_probe::probe_marker(
        world,
        marker,
        serde_json::json!({
            "target": TARGET_LABELS[index],
            "side": format!("{:?}", world.get::<Allegiance>(target)),
            "market": world.get::<TraderMarket>(target).is_some(),
            "line": line(world),
        }),
    );
    info!("pirate raids: PASS {pass}");
}

/// Claim 5: the times.
#[cfg(feature = "debug")]
fn record_the_raids(world: &mut World) {
    let log = world.resource::<RaidLog>();
    let landed = log.landed_at.expect("pirate raids: the fixture landed");
    let since: Vec<Option<f32>> = log
        .neutralized
        .iter()
        .map(|down| down.map(|(at, _)| at - landed))
        .collect();
    let record = serde_json::json!({
        "neutral_trader_s": since[0],
        "enemy_raider_s": since[1],
        "friendly_ship_s": since[2],
    });
    info!("pirate raids: RECORD {record}");
    nova_probe::probe_marker(world, "outcome: the raids are recorded", record);
}

/// One target's steps: hit it, wait for it to go down, check the count.
#[cfg(feature = "debug")]
fn raid(script: Script, index: usize, marker: &'static str, pass: &'static str) -> Script {
    let diagnose = |world: &World| format!("{:?}", world.get_resource::<RaidLog>());
    script
        .step(format!("hit the {}", TARGET_LABELS[index]))
        .on_enter(move |world: &mut World| hit_target(world, index))
        .add()
        .step(format!("the {} is neutralized", TARGET_LABELS[index]))
        .until(Arc::new(move |world: &World| {
            world
                .get_resource::<RaidLog>()
                .is_some_and(|log| log.neutralized[index].is_some())
        }))
        .diagnose(diagnose)
        .deadline(NEUTRALIZE_DEADLINE_SECS)
        .add()
        .step(format!("check the {} raid", TARGET_LABELS[index]))
        .on_enter(move |world: &mut World| assert_the_raid(world, index, marker, pass))
        .add()
}

/// The walk: stage the void, then take each target out in turn.
#[cfg(feature = "debug")]
fn raid_script() -> Script {
    let diagnose = |world: &World| format!("{:?}", world.get_resource::<RaidLog>());
    let script = Script::new()
        .step("load the pirate and its three targets")
        .enter(GameStates::Loading)
        .until(Arc::new(|world: &World| {
            world
                .get_resource::<RaidLog>()
                .is_some_and(|log| log.landed_at.is_some())
        }))
        .diagnose(diagnose)
        .deadline(LOAD_DEADLINE_SECS)
        .add()
        .step("check the cast")
        .on_enter(assert_the_cast)
        .add();
    let script = raid(
        script,
        0,
        "outcome: a neutral trader the player neutralizes counts one raid",
        "a neutral trader counts one raid",
    );
    let script = raid(
        script,
        1,
        "outcome: an enemy raider with no market counts one raid",
        "an enemy raider with no market counts one raid",
    );
    raid(
        script,
        2,
        "outcome: a friendly ship counts one raid and meets the step",
        "a friendly ship meets the step",
    )
    .step("record the raids")
    .on_enter(record_the_raids)
    .add()
}
