//! news_0190_refurbish: the v0.19.0 news Refurbish stills - a dead station's
//! quote in the docked Inventory (`news-0190-refurbish-quote.png`), the
//! optional flight view during work (`news-0190-refurbish-running.png`), and
//! the claimed station on the Stations pane
//! (`news-0190-refurbish-owned.png`).
//!
//! The world starts the way the Create World modal starts it, on
//! [`WORLD_SEED`] as the scavenger, with no save folder. The walk undocks,
//! jumps to the origin and parks beside the generated station Tevzowen.
//!
//! DISCLOSED FIXTURE STATE:
//! - the station is marked dead (defeated, neutralized, salvage released)
//!   without a fight;
//! - the fixture removes all 3 controllers and the kept owner berth before
//!   docking. It prunes 38 sections cut off from `dock_3`, leaving 101 of the
//!   original 143 sections in a connected graph;
//! - the verified run quoted 39 units (2 Circuit, 17 Frame, 2 Mechanism, and
//!   18 Panel) and 117 s of work. After docking, the fixture adds the missing
//!   parts to the hold;
//! - the fit rebuilt 18 sections: 1 controller, the kept owner berth, and
//!   16 of the 38 pruned arm sections. The other 22 pruned sections stayed absent.
//!
//! The walk then docks, opens the interface with the real key, clicks the
//! Inventory tab and shoots the dock partner's Refurbish quote. It clicks
//! Refurbish, closes the interface, takes the optional flight screenshot, and
//! waits for the claim. That screenshot is not evidence of visible progress.
//! The walk checks that the player owns the station, its name is
//! [`OWNED_STATION_NAME`], and the fitted controller and owner berth are live.
//! It checks the whole hold and credits every frame from the quote through
//! the claim. The quoted debit first appears on the claimed frame. The walk
//! then opens the Stations tab and captures the claimed station.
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

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::{
    nova_debug::harness::{AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
    nova_interface::{inventory::INVENTORY_REFURBISH_BUTTON, pane::InterfacePaneType},
    prelude::*,
};
use open_world_stage::{
    advance_station_dock, body_by_id, free_ports, kept_port, StationDock, StationDockPhaseType,
};

#[derive(Parser)]
#[command(name = "news_0190_refurbish")]
#[command(version = "1.0.0")]
#[command(
    about = "Capture the v0.19.0 Refurbish quote, flight view and claimed station",
    long_about = None
)]
struct Cli {}

/// The seed the figures play, the seed of `tests/refurbishment_game.rs`.
const WORLD_SEED: u32 = 115;
const STATION_ID: &str = "sector_1_0_0_cluster_1_0_0_station_0";
const PUBLIC_BERTH: &str = "dock_3";
const KEPT_BERTH: &str = "dock_kept";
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
/// The share of the work to finish before preparing the flight view.
const RUNNING_SHARE: f32 = 0.4;

fn main() -> bevy::app::AppExit {
    Cli::parse();
    open_world_stage::isolate_the_profile(env!("CARGO_CRATE_NAME"));
    let mut app = editor_app(true, None);
    // The script reads a world that stands still behind the TAB interface.
    app.insert_resource(InterfaceTimeType::Stops);
    app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
        bevy::ecs::error::panic,
    ));
    app.add_plugins(open_world_stage::OpenWorldStartPlugin {
        seed: WORLD_SEED,
        role: ROLE.to_string(),
    });
    app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
    app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
    app.add_systems(
        Update,
        open_world_stage::hold_the_walk_clock.run_if(in_state(GameStates::Playing)),
    );
    app.init_resource::<Claim>();
    app.add_systems(Last, observe_payment);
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
    /// The section IDs pruned from the detached arms, excluding the initial cut.
    pruned: BTreeSet<String>,
    /// The surviving sections before the fit, by ID.
    remnant: BTreeMap<String, Entity>,
    /// Armed as soon as the quote is read and its parts are in the hold.
    payment: Option<PaymentAudit>,
}

struct PaymentAudit {
    fit: RefurbishmentFit,
    seconds: f64,
    unpaid: BTreeMap<ItemDesignId, u32>,
    paid: BTreeMap<ItemDesignId, u32>,
    credits: u32,
    unpaid_frames: usize,
    running_frames: usize,
    claimed: bool,
}

impl PaymentAudit {
    fn assert_balances(&self, world: &World, player: Entity, paid: bool, phase: &str) {
        let expected = if paid { &self.paid } else { &self.unpaid };
        assert_eq!(
            &stacks(world, player),
            expected,
            "news refurbish: wrong whole hold {phase}"
        );
        assert_eq!(
            world.get::<ShipCredits>(player).expect("a balance").0,
            self.credits,
            "news refurbish: credits changed {phase}"
        );
    }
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

fn station_sections(world: &World, station: Entity) -> Vec<Entity> {
    world
        .get::<Children>(station)
        .expect("news refurbish: station children")
        .iter()
        .filter(|&part| world.entity(part).contains::<SectionMarker>())
        .collect()
}

fn section_graph(world: &World, sections: &[Entity]) -> Result<(), Vec<LinkPointGraphError>> {
    assert!(!sections.is_empty(), "news refurbish: no sections");
    let placed: Vec<_> = sections
        .iter()
        .map(|&part| {
            let pose = world.get::<Transform>(part).expect("section pose");
            PlacedSectionLinkPoints {
                position: pose.translation,
                rotation: pose.rotation,
                link_points: world
                    .get::<SectionLinkPoints>(part)
                    .expect("section sockets"),
            }
        })
        .collect();
    derive_link_point_graph(&placed).map(|_| ())
}

fn section_id(world: &World, part: Entity) -> &str {
    &world.get::<EntityId>(part).expect("section ID").0
}

fn sections_by_id(world: &World, sections: &[Entity]) -> BTreeMap<String, Entity> {
    let by_id: BTreeMap<_, _> = sections
        .iter()
        .map(|&part| (section_id(world, part).to_owned(), part))
        .collect();
    assert_eq!(
        by_id.len(),
        sections.len(),
        "news refurbish: duplicate section ID"
    );
    by_id
}

fn is_live_section(world: &World, part: Entity) -> bool {
    let part = world.entity(part);
    !part.contains::<SectionInactiveMarker>()
        && !part.contains::<HealthZeroMarker>()
        && part
            .get::<Health>()
            .is_some_and(|health| health.current > 0.0)
}

fn assert_live_berth(world: &World, station: Entity, port: Entity, id: &str) {
    assert_eq!(section_id(world, port), id, "news refurbish: wrong berth");
    assert_eq!(
        world.get::<ChildOf>(port).map(ChildOf::parent),
        Some(station)
    );
    let berth = world.entity(port);
    assert!(
        berth.contains::<SectionMarker>()
            && berth.contains::<DockingSectionMarker>()
            && is_live_section(world, port),
        "news refurbish: {id} is not a live berth mounted on Tevzowen"
    );
}

fn stage_the_wreck(world: &mut World, station: Entity) -> BTreeSet<String> {
    assert_eq!(
        world.get::<Name>(station).map(Name::as_str),
        Some("Tevzowen station"),
        "news refurbish: seed {WORLD_SEED} station {STATION_ID} must be Tevzowen"
    );
    let berth = kept_port(world, station).expect("news refurbish: no free owner berth");
    assert_live_berth(world, station, berth, KEPT_BERTH);
    let public = free_ports(world, station)
        .into_iter()
        .find(|&port| section_id(world, port) == PUBLIC_BERTH)
        .expect("news refurbish: dock_3 must be free before the cut");
    assert_live_berth(world, station, public, PUBLIC_BERTH);
    let sections = station_sections(world, station);
    section_graph(world, &sections).expect("news refurbish: invalid starting station graph");

    world
        .entity_mut(station)
        .insert((DefeatedMarker, NeutralizedMarker, SalvageReleasedMarker));
    let mut controllers = Vec::new();
    for part in &sections {
        if world.entity(*part).contains::<ControllerSectionMarker>() {
            controllers.push(section_id(world, *part).to_owned());
            world.despawn(*part);
        } else if *part == berth {
            world.despawn(*part);
        }
    }
    world.flush();
    assert!(
        !controllers.is_empty(),
        "news refurbish: no controllers removed"
    );

    let cut = station_sections(world, station);
    let anchor = cut
        .iter()
        .position(|&part| part == public)
        .expect("news refurbish: dock_3 must survive the cut");
    let mut pruned = BTreeSet::new();
    if let Err(faults) = section_graph(world, &cut) {
        let [LinkPointGraphError::Disconnected { components }] = faults.as_slice() else {
            panic!("news refurbish: invalid link points on the cut station: {faults:?}");
        };
        let remnant = components
            .iter()
            .find(|component| component.contains(&anchor))
            .expect("news refurbish: dock_3 must belong to a component");
        for (index, &part) in cut.iter().enumerate() {
            if !remnant.contains(&index) {
                assert!(pruned.insert(section_id(world, part).to_owned()));
                world.despawn(part);
            }
        }
        world.flush();
    }
    let remnant = station_sections(world, station);
    section_graph(world, &remnant).expect("news refurbish: invalid remnant graph before the fit");
    assert_eq!(
        free_ports(world, station),
        [public],
        "news refurbish: the dock walk needs dock_3 as its only free berth"
    );
    info!(
        "news refurbish: fixture marks {STATION_ID} dead; removes {} controllers {controllers:?} \
         and {KEPT_BERTH}; prunes {} sections cut off from {PUBLIC_BERTH}; keeps {} of {} \
         original sections in a strict connected graph",
        controllers.len(),
        pruned.len(),
        remnant.len(),
        sections.len()
    );
    pruned
}

fn assert_public_dock(world: &World, player: Entity, station: Entity) {
    let id: GeneratedBodyId = STATION_ID.parse().expect("fixture station ID");
    assert_eq!(world.get::<GeneratedBodyId>(station), Some(&id));
    let link = world
        .get::<DockedShip>(player)
        .expect("player docked")
        .connection;
    let joint = world
        .get::<DockingConnection>(link)
        .expect("live docking connection");
    assert_eq!(
        (joint.first_ship, joint.second_ship),
        (player, station),
        "news refurbish: the player's dock request must join the chosen station"
    );
    assert_live_berth(world, station, joint.second_section, PUBLIC_BERTH);
    assert_eq!(
        world
            .get::<DockedPort>(joint.second_section)
            .map(|port| port.0),
        Some(link)
    );
}

/// Drive the dock one phase a frame; stage the wreck before the berth.
fn advance_the_dock(world: &mut World) {
    world.resource_scope(|world, mut claim: Mut<Claim>| {
        if claim.docked.is_some() {
            return;
        }
        let id: GeneratedBodyId = STATION_ID.parse().expect("fixture station ID");
        if claim.dock.phase == StationDockPhaseType::Docking && !claim.staged {
            let station = body_by_id(world, &id).expect("news refurbish: Tevzowen stands");
            claim.pruned = stage_the_wreck(world, station);
            claim.staged = true;
            return;
        }
        claim.docked = advance_station_dock(world, &mut claim.dock, STATION_ID, |c| {
            c.id == &id && c.living()
        });
        if let Some((player, station)) = claim.docked {
            assert_public_dock(world, player, station);
            info!("news refurbish: player docked at {STATION_ID}/{PUBLIC_BERTH}");
        }
    });
}

fn replacement_ids(fit: &RefurbishmentFit) -> BTreeSet<String> {
    fit.work
        .iter()
        .filter(|(_, work)| **work == RefurbishmentSectionType::Replace)
        .map(|(id, _)| id.clone())
        .collect()
}

/// Read the quote and add the parts it asks for to the hold.
fn take_the_quote(world: &mut World) {
    let (player, station) = docked(world);
    assert_public_dock(world, player, station);
    assert!(world.entity(station).contains::<StationMarker>());
    let sections = station_sections(world, station);
    section_graph(world, &sections).expect("news refurbish: invalid docked remnant graph");
    let remnant = sections_by_id(world, &sections);
    assert!(!remnant.contains_key(KEPT_BERTH));
    assert!(sections
        .iter()
        .all(|&part| !world.entity(part).contains::<ControllerSectionMarker>()));

    let quote = refurbishment_quote(world, player).expect("news refurbish: a dead station quotes");
    assert!(quote.remaining.is_none() && quote.fit.units() > 0);
    assert_eq!(quote.seconds, quote.fit.seconds());
    let replacements = replacement_ids(&quote.fit);
    assert!(replacements.contains(KEPT_BERTH) && !replacements.contains(PUBLIC_BERTH));
    assert!(replacements.iter().all(|id| !remnant.contains_key(id)));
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
    let affordable = refurbishment_quote(world, player).expect("news refurbish: funded quote");
    assert_eq!(affordable.fit, quote.fit);
    assert!(
        affordable.affordable(),
        "news refurbish: top-up did not fund the quote"
    );
    info!(
        "news refurbish: quote {} units, {} s, parts {:?}, {} replacements {replacements:?}; \
         fixture adds {added:?}",
        quote.fit.units(),
        quote.seconds,
        quote.fit.parts,
        replacements.len()
    );

    let credits = world.get::<ShipCredits>(player).expect("a balance").0;
    let unpaid = stacks(world, player);
    let mut paid = unpaid.clone();
    for (id, &count) in &quote.fit.parts {
        let held = paid.get_mut(id).expect("funded quote stack");
        *held = held.checked_sub(count).expect("funded quote count");
        if *held == 0 {
            paid.remove(id);
        }
    }
    let mut claim = world.resource_mut::<Claim>();
    claim.remnant = remnant;
    claim.payment = Some(PaymentAudit {
        fit: quote.fit,
        seconds: quote.seconds,
        unpaid,
        paid,
        credits,
        unpaid_frames: 0,
        running_frames: 0,
        claimed: false,
    });
}

// Last sees the UI's accepted job and the result of the exclusive PostUpdate
// refurbishment tick, before render extraction and the next PreUpdate script
// step. Arm at the quote so even the first frame with an accepted job is checked.
fn observe_payment(world: &mut World) {
    let Some(audit) = &world.resource::<Claim>().payment else {
        return;
    };
    if audit.claimed {
        return;
    }
    let (player, station) = docked(world);
    let job = work(world);
    let owned = world.entity(station).contains::<OwnedStationMarker>();
    if owned {
        assert!(
            audit.running_frames > 0 && job.is_none(),
            "news refurbish: claim did not end a running job"
        );
        audit.assert_balances(world, player, true, "on the first claimed frame");
        info!(
            "news refurbish: PASS atomic payment: {} consecutive unpaid frames ({} with a job); \
             first claimed frame has no job and exact debit {:?}; whole hold {:?} -> {:?}; \
             credits {} cr unchanged",
            audit.unpaid_frames,
            audit.running_frames,
            audit.fit.parts,
            audit.unpaid,
            audit.paid,
            audit.credits
        );
    } else {
        assert!(
            job.is_some() || audit.running_frames == 0,
            "news refurbish: work ended without a claim"
        );
        audit.assert_balances(world, player, false, "before claim");
    }
    let running = job.is_some();
    let mut claim = world.resource_mut::<Claim>();
    let audit = claim.payment.as_mut().expect("armed payment audit");
    audit.claimed = owned;
    audit.unpaid_frames += usize::from(!owned);
    audit.running_frames += usize::from(running);
}

fn assert_the_start(world: &mut World) {
    let (player, station) = docked(world);
    assert_eq!(
        world.resource::<State<PauseStates>>().get(),
        &PauseStates::Interface,
        "news refurbish: the interface holds the clock at the start check"
    );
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
    let audit = world
        .resource::<Claim>()
        .payment
        .as_ref()
        .expect("snapshot at quote");
    assert!(
        audit.running_frames > 0,
        "news refurbish: missed the accepted frame"
    );
    assert_eq!(
        job.fit, audit.fit,
        "news refurbish: the job accepts the quote"
    );
    assert_eq!(job.total, audit.seconds);
    audit.assert_balances(world, player, false, "at the paused start check");
    info!(
        "news refurbish: PASS Refurbish started {} s of work, whole hold unpaid and {} cr unchanged",
        job.total, audit.credits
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
    assert_public_dock(world, player, station);
    let sections = station_sections(world, station);
    section_graph(world, &sections).expect("news refurbish: invalid claimed station graph");
    let actual = sections_by_id(world, &sections);
    assert_eq!(
        hull.get::<StationKeptPort>().map(|port| port.0.as_str()),
        Some(KEPT_BERTH)
    );
    assert_live_berth(world, station, actual[KEPT_BERTH], KEPT_BERTH);

    let audit = claim.payment.as_ref().expect("snapshot at quote");
    assert!(audit.claimed, "news refurbish: missed first claimed frame");
    audit.assert_balances(world, player, true, "at the scripted claim check");
    for (id, part) in &claim.remnant {
        assert_eq!(
            actual.get(id),
            Some(part),
            "news refurbish: lost surviving section {id}"
        );
    }
    let rebuilt: BTreeSet<_> = actual
        .keys()
        .filter(|id| !claim.remnant.contains_key(*id))
        .cloned()
        .collect();
    assert_eq!(
        rebuilt,
        replacement_ids(&audit.fit),
        "news refurbish: rebuilt sections differ from the quote"
    );
    let controllers: Vec<_> = actual
        .iter()
        .filter_map(|(id, &part)| {
            world
                .entity(part)
                .contains::<ControllerSectionMarker>()
                .then_some((id, part))
        })
        .collect();
    assert!(
        !controllers.is_empty(),
        "news refurbish: no controller rebuilt"
    );
    for &(id, part) in &controllers {
        assert!(
            rebuilt.contains(id) && is_live_section(world, part),
            "news refurbish: {id} must be rebuilt and working"
        );
    }
    let controller_ids: Vec<_> = controllers.iter().map(|(id, _)| id.as_str()).collect();
    let pruned_rebuilt = claim.pruned.intersection(&rebuilt).count();
    let pruned_absent = claim
        .pruned
        .iter()
        .filter(|id| !actual.contains_key(*id))
        .count();
    assert_eq!(pruned_rebuilt + pruned_absent, claim.pruned.len());
    assert!(
        pruned_absent > 0,
        "news refurbish: some pruned arm sections must remain absent"
    );
    info!(
        "news refurbish: PASS {STATION_ID} claimed as {OWNED_STATION_NAME}; strict connected graph: \
         {} surviving sections and {} rebuilt {rebuilt:?}; live controllers {controller_ids:?}, \
         restored {KEPT_BERTH}, still docked at {PUBLIC_BERTH}; rebuilt {pruned_rebuilt} of {} \
         pruned arm sections, {} remain absent",
        claim.remnant.len(), rebuilt.len(), claim.pruned.len(), pruned_absent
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
    let written = shot_written(file);
    script
        .step(format!("news refurbish: settle {label}"))
        .until(frames(SETTLE_FRAMES))
        .add()
        .step(format!("news refurbish: shoot {label}"))
        .on_enter(move |world: &mut World| {
            if file == RUNNING_SHOT {
                assert!(
                    work(world).is_some(),
                    "news refurbish: no work running at HUD shot request"
                );
            }
            shoot(world, file);
        })
        .until(when(move |world| {
            if file == RUNNING_SHOT {
                assert!(
                    work(world).is_some(),
                    "news refurbish: work ended before HUD shot acknowledgement"
                );
            }
            written(world)
        }))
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
