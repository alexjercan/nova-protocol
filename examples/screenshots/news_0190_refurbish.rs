//! news_0190_refurbish: the v0.19.0 news Refurbish stills - a dead station's
//! quote in the docked Inventory (`news-0190-refurbish-quote.png`), the
//! work running on the flight HUD (`news-0190-refurbish-running.png`), and
//! the claimed station on the Stations pane
//! (`news-0190-refurbish-owned.png`).
//!
//! The world starts the way the Create World modal starts it, on
//! [`WORLD_SEED`] as the scavenger, with no save folder. The walk undocks,
//! jumps to the origin and parks beside the nearest living generated
//! station with a free port, as `tests/refurbishment_game.rs` does.
//!
//! DISCLOSED FIXTURE STATE, set before the dock:
//! - the station is marked dead (defeated, neutralized, salvage released)
//!   without a fight;
//! - its controller sections and its kept owner berth are removed, so the
//!   claim must rebuild them, as a fight leaves a station;
//! - the parts the quote asks for are added to the scavenger's hold.
//!
//! The walk then docks, opens the interface with the real key, clicks the
//! Inventory tab and shoots the dock partner's Refurbish quote. It clicks
//! Refurbish, closes the interface, shoots the HUD while the work runs on
//! the game clock, and waits for the claim. It asserts the claim: the
//! station is the player's, named [`OWNED_STATION_NAME`], its controllers
//! and owner berth are back, and the quoted parts left the hold with no
//! credits spent. Last it opens the Stations tab and shoots the station.
//!
//! Two run modes, both under the autopilot (`NOVA_AUTOPILOT`):
//! - `NOVA_AUTOPILOT=1` alone: the smoke path - the walk with its asserts.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also write the PNGs, staged under
//!   `NOVA_CAPTURE_DIR`.
//!
//! ```text
//! NOVA_CAPTURE_DIR=target/news-0190-shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example news_0190_refurbish --features debug
//! # look for: `news refurbish: PASS`
//! ```

#[path = "../playable/shared/open_world_stage.rs"]
mod open_world_stage;

use std::{collections::BTreeMap, sync::Arc};

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::{
    nova_debug::harness::{AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
    nova_interface::{inventory::INVENTORY_REFURBISH_BUTTON, pane::InterfacePaneType},
    prelude::*,
};
use open_world_stage::{
    advance_station_dock, body_by_id, kept_port, StationDock, StationDockPhaseType,
};

#[derive(Parser)]
#[command(name = "news_0190_refurbish")]
#[command(version = "1.0.0")]
#[command(
    about = "Capture the v0.19.0 Refurbish quote, the running work and the claimed station",
    long_about = None
)]
struct Cli {
    /// The world seed. Another seed must still stand a living generated
    /// station with a free port in the origin's window.
    #[arg(long, default_value_t = WORLD_SEED)]
    seed: u32,
}

/// The seed the figures play, the seed of `tests/refurbishment_game.rs`.
const WORLD_SEED: u32 = 115;
/// The start role the walk flies.
const ROLE: &str = "base/scavenger";

/// The stills this producer writes.
const QUOTE_SHOT: &str = "news-0190-refurbish-quote.png";
const RUNNING_SHOT: &str = "news-0190-refurbish-running.png";
const OWNED_SHOT: &str = "news-0190-refurbish-owned.png";

/// Real seconds the world gets to start, stream and dock on a software
/// rasterizer.
const SETUP_SECS: f32 = 900.0;
/// Real seconds a beat gets.
const BEAT_SECS: f32 = 120.0;
/// Real seconds the work may take on a software rasterizer.
const WORK_SECS: f32 = 1_800.0;
/// Frames a pane gets to settle before a shot.
const SETTLE_FRAMES: u32 = 20;
/// The share of the work done when the HUD shot is taken.
const RUNNING_SHARE: f32 = 0.4;

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    open_world_stage::isolate_the_profile(env!("CARGO_CRATE_NAME"));
    let mut app = editor_app(true, None);
    app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
        bevy::ecs::error::panic,
    ));
    app.add_plugins(open_world_stage::OpenWorldStartPlugin {
        seed: cli.seed,
        role: ROLE.to_string(),
    });
    app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
    app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
    app.add_systems(
        Update,
        open_world_stage::hold_the_walk_clock.run_if(in_state(GameStates::Playing)),
    );
    app.init_resource::<Claim>();
    app.add_plugins(script());
    app.run()
}

/// The walk's record of the claim.
#[derive(Resource, Default)]
struct Claim {
    /// The station dock, driven one phase per frame.
    dock: StationDock,
    /// The fixture state is set.
    staged: bool,
    /// The player and the station, once docked.
    docked: Option<(Entity, Entity)>,
    /// The station's id.
    station: Option<GeneratedBodyId>,
    /// The quoted parts, and the hold after the top-up.
    fit: BTreeMap<ItemDesignId, u32>,
    hold: BTreeMap<ItemDesignId, u32>,
    /// The balance before the work.
    credits: u32,
    /// Controllers the fixture removed.
    removed: usize,
}

fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
    Arc::new(check)
}

fn stacks(world: &World, hull: Entity) -> BTreeMap<ItemDesignId, u32> {
    world
        .get::<ShipInventory>(hull)
        .expect("news refurbish: a hold")
        .stacks()
        .map(|(id, count)| (id.clone(), count))
        .collect()
}

fn docked(world: &World) -> (Entity, Entity) {
    world
        .resource::<Claim>()
        .docked
        .expect("news refurbish: docked at the dead station")
}

fn work(world: &World) -> Option<&RefurbishmentJob> {
    let (player, _) = world.resource::<Claim>().docked?;
    world.get::<RefurbishmentJob>(player)
}

/// Disclosed fixture state: mark the station dead and remove its
/// controllers and its kept owner berth, as `tests/refurbishment_game.rs`
/// stages a combat station.
fn stage_the_wreck(world: &mut World, station: Entity) -> usize {
    let berth = kept_port(world, station);
    world
        .entity_mut(station)
        .insert((DefeatedMarker, NeutralizedMarker, SalvageReleasedMarker));
    let children: Vec<Entity> = world
        .get::<Children>(station)
        .expect("news refurbish: the station has sections")
        .iter()
        .collect();
    let mut removed = 0;
    for part in children {
        if world.entity(part).contains::<ControllerSectionMarker>() {
            world.despawn(part);
            removed += 1;
        } else if Some(part) == berth {
            world.despawn(part);
        }
    }
    world.flush();
    assert!(removed > 0, "news refurbish: the station had no controller");
    assert!(
        berth.is_some(),
        "news refurbish: the station kept no owner berth"
    );
    removed
}

/// Drive the dock one phase a frame; stage the wreck before the berth.
fn advance_the_dock(world: &mut World) {
    world.resource_scope(|world, mut claim: Mut<Claim>| {
        if claim.docked.is_some() {
            return;
        }
        if claim.dock.phase == StationDockPhaseType::Docking && !claim.staged {
            let chosen = claim.dock.station.clone().expect("a chosen station");
            let station = body_by_id(world, &chosen.id).expect("the chosen station stands");
            claim.removed = stage_the_wreck(world, station);
            claim.staged = true;
            claim.station = Some(chosen.id.clone());
            info!(
                "news refurbish: fixture marks '{}' dead, removes {} controller(s) and its owner berth",
                chosen.id, claim.removed
            );
            return;
        }
        claim.docked = advance_station_dock(world, &mut claim.dock, "living station", |c| {
            c.living()
        });
    });
}

/// Read the quote and add the parts it asks for to the hold.
fn take_the_quote(world: &mut World) {
    let (player, station) = docked(world);
    let quote = refurbishment_quote(world, player).expect("news refurbish: a dead station quotes");
    assert!(
        world.entity(station).contains::<StationMarker>(),
        "news refurbish: the partner is a station"
    );
    let items = world.resource::<GameItems>().clone();
    let mut hold = world.get_mut::<ShipInventory>(player).expect("a hold");
    let mut added = Vec::new();
    for (id, count) in &quote.fit.parts {
        let missing = count.saturating_sub(hold.count(id));
        if missing > 0 {
            hold.add(&items, id, missing);
            added.push((id.clone(), missing));
        }
    }
    info!(
        "news refurbish: quote {} units, {} s, parts {:?}; fixture adds {added:?}",
        quote.fit.units(),
        quote.seconds,
        quote.fit.parts
    );
    let credits = world.get::<ShipCredits>(player).expect("a balance").0;
    let hold = stacks(world, player);
    let mut claim = world.resource_mut::<Claim>();
    claim.fit = quote.fit.parts;
    claim.hold = hold;
    claim.credits = credits;
}

fn assert_the_start(world: &mut World) {
    let (player, station) = docked(world);
    let job = world
        .get::<RefurbishmentJob>(player)
        .expect("news refurbish: Refurbish started the work");
    assert_eq!(
        job.remaining, job.total,
        "news refurbish: the work just started"
    );
    assert!(
        !world.entity(station).contains::<OwnedStationMarker>(),
        "news refurbish: not claimed before the work"
    );
    let claim = world.resource::<Claim>();
    assert_eq!(
        stacks(world, player),
        claim.hold,
        "news refurbish: the start is unpaid"
    );
    info!(
        "news refurbish: PASS Refurbish started {} s of work, unpaid",
        job.total
    );
}

fn assert_the_claim(world: &mut World) {
    let (player, station) = docked(world);
    let claim = world.resource::<Claim>();
    let hull = world.entity(station);
    assert!(
        hull.contains::<OwnedStationMarker>(),
        "news refurbish: the station is ours"
    );
    assert_eq!(
        world.get::<Name>(station).map(Name::as_str),
        Some(OWNED_STATION_NAME),
        "news refurbish: the claim names the station"
    );
    assert_eq!(world.get::<Allegiance>(station), Some(&Allegiance::Player));
    let controllers = world
        .get::<Children>(station)
        .expect("sections")
        .iter()
        .filter(|&part| {
            world.entity(part).contains::<ControllerSectionMarker>()
                && !world.entity(part).contains::<SectionInactiveMarker>()
        })
        .count();
    assert!(
        controllers > 0,
        "news refurbish: the controllers are rebuilt"
    );
    let hold = stacks(world, player);
    for (id, &count) in &claim.fit {
        assert_eq!(
            hold.get(id).copied().unwrap_or(0),
            claim.hold[id] - count,
            "news refurbish: {id} paid at the end"
        );
    }
    assert_eq!(
        world.get::<ShipCredits>(player).expect("a balance").0,
        claim.credits,
        "news refurbish: Refurbish takes no credits"
    );
    info!(
        "news refurbish: PASS '{}' claimed as {OWNED_STATION_NAME}: {controllers} controller(s) back, \
         parts {:?} paid, balance {} cr unmoved",
        claim.station.as_ref().expect("an id"),
        claim.fit,
        claim.credits
    );
}

fn interface_on(pane: InterfacePaneType) -> Arc<Predicate> {
    when(move |world| {
        world
            .get_resource::<State<PauseStates>>()
            .is_some_and(|pause| *pause.get() == PauseStates::Interface)
            && world.get_resource::<InterfacePaneType>() == Some(&pane)
    })
}

fn interface_closed(world: &World) -> bool {
    world
        .get_resource::<State<PauseStates>>()
        .is_some_and(|pause| *pause.get() != PauseStates::Interface)
}

fn shot(
    script: AutopilotPlugin<GameStates>,
    label: &str,
    file: &'static str,
) -> AutopilotPlugin<GameStates> {
    script
        .step(format!("news refurbish: settle {label}"))
        .until(frames(SETTLE_FRAMES))
        .add()
        .step(format!("news refurbish: shoot {label}"))
        .on_enter(move |world: &mut World| shoot(world, file))
        .until(shot_written(file))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}

fn toggle_interface(
    script: AutopilotPlugin<GameStates>,
    label: &str,
    landed: Arc<Predicate>,
) -> AutopilotPlugin<GameStates> {
    script
        .step(format!("news refurbish: press the interface key {label}"))
        .on_enter(press_action("interface_toggle"))
        .until(frames(1))
        .add()
        .step(format!("news refurbish: let the interface key up {label}"))
        .on_enter(release_action("interface_toggle"))
        .until(landed)
        .deadline(BEAT_SECS)
        .add()
}

fn script() -> AutopilotPlugin<GameStates> {
    let script = AutopilotPlugin::<GameStates>::new()
        .step("news refurbish: stream, stage the wreck and dock")
        .each(|world: &mut World, _, _| advance_the_dock(world))
        .until(when(|world| world.resource::<Claim>().docked.is_some()))
        .deadline(SETUP_SECS)
        .add()
        .step("news refurbish: wait for the quote")
        .on_enter(hide_status_bar)
        .until(when(|world| {
            let (player, _) = docked(world);
            world.get::<DockedShip>(player).is_some()
        }))
        .deadline(BEAT_SECS)
        .add()
        .step("news refurbish: take the quote")
        .on_enter(take_the_quote)
        .add();
    let script = toggle_interface(
        script,
        "to open",
        when(|world| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == PauseStates::Interface)
        }),
    )
    .click_named(
        "news refurbish: open the Inventory tab",
        "InterfaceTabInventory",
        and(
            interface_on(InterfacePaneType::Inventory),
            ui_node_present(INVENTORY_REFURBISH_BUTTON),
        ),
        BEAT_SECS,
    );
    let script = shot(script, "the quote", QUOTE_SHOT)
        .click_named(
            "news refurbish: click Refurbish",
            INVENTORY_REFURBISH_BUTTON,
            when(|world| work(world).is_some()),
            BEAT_SECS,
        )
        .step("news refurbish: check the start")
        .on_enter(assert_the_start)
        .add();
    let script = toggle_interface(script, "to fly", when(interface_closed))
        .step("news refurbish: let the work run")
        .until(when(|world| {
            work(world).is_some_and(|job| job.progress() >= RUNNING_SHARE)
        }))
        .deadline(WORK_SECS)
        .add();
    let script = shot(script, "the running work", RUNNING_SHOT)
        .step("news refurbish: wait for the claim")
        .until(when(|world| {
            let (_, station) = docked(world);
            work(world).is_none() && world.entity(station).contains::<OwnedStationMarker>()
        }))
        .deadline(WORK_SECS)
        .add()
        .step("news refurbish: check the claim")
        .on_enter(assert_the_claim)
        .add();
    let script = toggle_interface(
        script,
        "to own",
        when(|world| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == PauseStates::Interface)
        }),
    )
    .click_named(
        "news refurbish: open the Stations tab",
        "InterfaceTabStations",
        interface_on(InterfacePaneType::Stations),
        BEAT_SECS,
    );
    shot(script, "the owned station", OWNED_SHOT)
}
