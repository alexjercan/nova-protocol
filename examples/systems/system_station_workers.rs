//! system_station_workers: a station's workers join the player's fleet two
//! ways, hired by the shift or bought outright, and a bought station hands
//! the player the workers it keeps.
//!
//! One base waystation, HOME, stands in a void with three catalog light
//! freighters 500 m off it on the AI, at rest: [`HIRED_ID`], [`BOUGHT_ID`]
//! and [`KEPT_ID`]. The player's tender spawns on HOME's berth and docks.
//! Nothing streams: the subject is the worker deal (`WorkerDealCommand`,
//! the message the Ships pane's Buy and Hire buttons write), the hire's
//! shifts (`HireContractCommand`, the message its Repeat box writes) and
//! the handover a station buy (`StationBuyCommand`, the message the Stations
//! pane's Buy station button writes) runs.
//!
//! DISCLOSED FIXTURE STATE, landed once every hull is weighed:
//!
//! - HOME and the freighters wear a `GeneratedBodyId`; each freighter an
//!   Idle `StationAssignment` to HOME and its civilization's
//!   `TraderMarket`: what the open world's generator writes on a station's
//!   workers. Idle keeps them at rest, so they stand on offer;
//! - HOME flies the Player side, as an Ally stance sets it: the deal and the
//!   station buy need an Ally;
//! - a shift lasts [`SHIFT_SECS`] of play, not the price table's hour
//!   (`patrol_shift_seconds`);
//! - the player holds [`PLAYER_CREDITS`], enough for the station;
//! - the range advances the `WorldClock` itself (`advance_world_clock`).
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: a hire takes a worker into the fleet for one shift's fee` | the hired worker stands in the fleet on the Player side under a `HireContract` for its job fee, Repeat off, ending one shift after the hire; it keeps its assignment to HOME and is not the player's own ship; the player paid the fee and HOME's balance did not move; HOME offers it no more |
//! | 2 | `outcome: a repeat hire pays its next shift` | with Repeat on, the shift's end pays one more fee from the player and moves the end on by a shift; HOME's balance did not move |
//! | 3 | `outcome: a hire ends with its shift and the worker goes back on offer` | with Repeat off, the shift's end takes the worker out of the fleet with no further fee; it keeps its assignment to HOME and HOME offers it again |
//! | 4 | `outcome: a buy takes a worker into the fleet as the player's own ship` | the bought worker stands in the fleet as the player's own ship, with no assignment and no contract; the player paid its hull price and HOME took it |
//! | 5 | `outcome: a bought station hands its workers over` | after a station buy with one worker hired again, HOME's books open with the worker it kept on them, Repeat on; that worker flies the Player side and left its civilization's market; the hired one is the player's own ship in the fleet, with no contract, assignment or market; the bought one is unchanged; HOME offers no worker |
//!
//! ONE SUBJECT: how a station's workers change hands. The frozen handover
//! and the shift rule are the unit tests in `nova_world_base::station_ledger`
//! and `nova_world_base::hire_shifts`; the full game's hire and crossing are
//! `system_station_hire`'s.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_station_workers --features debug
//! # look for: `station workers: PASS the bought station handed its workers over`,
//! #           `autopilot: cycle complete, no panic`
//! ```

#[expect(dead_code, reason = "this range flies the tender and moors no spar")]
#[path = "../playable/shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "../playable/shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "../playable/shared/station_void.rs"]
mod station_void;

use std::collections::BTreeMap;
#[cfg(feature = "debug")]
use std::sync::Arc;

#[cfg(feature = "debug")]
use bevy::ecs::system::RunSystemOnce;
use bevy::prelude::*;
use clap::Parser;
#[cfg(feature = "debug")]
use nova_protocol::nova_interface::deals::prelude::{StationBuyCommand, WorkerDealCommand};
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "system_station_workers")]
#[command(version = "1.0.0")]
#[command(
    about = "A station's workers hired by the shift, bought outright and handed over with the station. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

/// The scenario id the void loads under.
const SCENARIO_ID: &str = "station_workers_range";

/// Scenario ids.
const HOME_ID: &str = "workers_home";
const HIRED_ID: &str = "workers_hired";
const BOUGHT_ID: &str = "workers_bought";
const KEPT_ID: &str = "workers_kept";

/// Where the bodies stand. The void turns HOME so its collar faces +Z,
/// where the player spawns on the berth; the workers stand on its other
/// sides.
const HOME_AT: Meters3 = Meters3::new(0.0, 0.0, 0.0);
const HIRED_AT: Meters3 = Meters3::new(-500.0, 0.0, 0.0);
const BOUGHT_AT: Meters3 = Meters3::new(500.0, 0.0, 0.0);
const KEPT_AT: Meters3 = Meters3::new(0.0, 0.0, -500.0);

/// The catalog hull the workers fly.
const WORKER_HULL: &str = "light_freighter";

/// The player's balance.
const PLAYER_CREDITS: u32 = 50_000_000;

/// Play seconds one hired shift lasts in this range.
const SHIFT_SECS: f32 = 10.0;

/// Real seconds the void gets to load and the player to dock, on lavapipe.
#[cfg(feature = "debug")]
const LOAD_DEADLINE_SECS: f32 = 120.0;
/// Real seconds a deal or a shift's end gets, on lavapipe.
#[cfg(feature = "debug")]
const BEAT_DEADLINE_SECS: f32 = 300.0;

#[cfg(feature = "debug")]
type Script = nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates>;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(range_plugin).build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(workers_script());
    }

    app.run()
}

fn range_plugin(app: &mut App) {
    app.add_plugins(StationFleetPlugin);
    app.init_resource::<WorldClock>();
    app.add_systems(
        Update,
        advance_world_clock.run_if(in_state(GameStates::Playing)),
    );
    app.add_systems(OnEnter(GameAssetsStates::Loaded), setup_range);
}

fn setup_range(mut commands: Commands, game_assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    let worker = |id: &str, name: &str, at: Meters3| ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position: at,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            design: ShipDesignSource::Inline(kit::catalog_ship(&ships, WORKER_HULL)),
            controller: SpaceshipController::AI(AIControllerConfig::default()),
            allegiance: Some(Allegiance::Neutral),
            credits: 0,
            ..default()
        }),
    };
    let player = station_void::player(
        "Tender",
        station_void::tender_berth(HOME_AT),
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            credits: PLAYER_CREDITS,
            ..default()
        },
    );
    commands.trigger(LoadScenario(station_void::void(
        SCENARIO_ID,
        "Station Workers Range",
        vec![
            station_void::waystation(HOME_ID, "HOME", HOME_AT),
            worker(HIRED_ID, "Hired", HIRED_AT),
            worker(BOUGHT_ID, "Bought", BOUGHT_AT),
            worker(KEPT_ID, "Kept", KEPT_AT),
            player,
        ],
        &[(HOME_AT, 1.0)],
        &game_assets,
    )));
}

/// The generated id the fixture gives each body.
fn body_id(stem: &str) -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::ORIGIN, stem, 0)
}

/// The market of the workers' civilization.
fn civilization_market() -> TraderMarket {
    TraderMarket {
        cluster: ClusterType::RockOnly,
        civilization: CivilizationId {
            world_seed: 1,
            node: [0, 0, 0],
        },
        role_preference: [1.0, 1.0, 0.0, 0.0],
        target: BTreeMap::new(),
        profile: None,
    }
}

/// The scenario object with this id, off a borrowed world. A worker that
/// joins the fleet spawns again under its generated id as its scenario id.
fn staged(world: &World, id: &str) -> Option<Entity> {
    let wanted = [id.to_string(), body_id(id).to_string()];
    let mut objects = world.try_query::<(Entity, &EntityId)>()?;
    objects
        .iter(world)
        .find(|(_, entity_id)| wanted.contains(&entity_id.0))
        .map(|(entity, _)| entity)
}

/// HOME's live root.
fn home(world: &World) -> Entity {
    staged(world, HOME_ID).expect("station workers: HOME stands")
}

/// The live root of the worker `id`.
fn worker(world: &World, id: &str) -> Entity {
    staged(world, id).unwrap_or_else(|| panic!("station workers: '{id}' stands"))
}

/// The balance of the root `entity`.
fn credits(world: &World, entity: Entity) -> u32 {
    world
        .get::<ShipCredits>(entity)
        .expect("station workers: every hull holds credits")
        .0
}

/// The worker `id` stands in the fleet.
fn in_fleet(world: &World, id: &str) -> bool {
    staged(world, id).is_some_and(|root| world.get::<PlayerFleetMarker>(root).is_some())
}

/// The contract the worker `id` is hired under.
fn contract(world: &World, id: &str) -> Option<HireContract> {
    world.get::<HireContract>(staged(world, id)?).copied()
}

/// The job fee one shift of the worker `id` costs.
fn shift_fee(world: &World, id: &str) -> u32 {
    let sections = world
        .get::<ShipDesignSections>(worker(world, id))
        .expect("station workers: a worker carries its design sections");
    worker_hire_fee_cr(
        &world.resource::<GamePriceTable>().0.stations,
        world.resource::<GameItems>(),
        &sections.0,
    )
}

/// The hull price of the worker `id`.
fn hull_price(world: &World, id: &str) -> u32 {
    let sections = world
        .get::<ShipDesignSections>(worker(world, id))
        .expect("station workers: a worker carries its design sections");
    u32::try_from(worker_hull_cr(world.resource::<GameItems>(), &sections.0))
        .expect("station workers: a freighter's price fits")
}

/// The play clock.
fn now(world: &World) -> f64 {
    world.resource::<WorldClock>().play_seconds
}

/// What the walk recorded before a beat.
#[cfg(feature = "debug")]
#[derive(Resource, Clone, Copy, Debug, Default)]
struct Before {
    player_cr: u32,
    home_cr: u32,
    /// The play clock when the beat's command was written.
    at: f64,
    /// The hire's end before the beat.
    ends_at: f64,
}

#[cfg(feature = "debug")]
fn record_before(world: &mut World) {
    let player = station_void::player_root(world).expect("station workers: the player stands");
    let before = Before {
        player_cr: credits(world, player),
        home_cr: credits(world, home(world)),
        at: now(world),
        ends_at: contract(world, HIRED_ID).map_or(0.0, |contract| contract.ends_at),
    };
    world.insert_resource(before);
}

/// The workers HOME offers, by generated id.
#[cfg(feature = "debug")]
fn on_offer(world: &mut World) -> Vec<String> {
    let station = home(world);
    let offered = world
        .run_system_once(move |workers: StationWorkersOnOffer| workers.of(station))
        .expect("station workers: the offer reads the world");
    offered
        .into_iter()
        .filter_map(|worker| {
            world
                .get::<GeneratedBodyId>(worker)
                .map(ToString::to_string)
        })
        .collect()
}

/// Land the disclosed fixture: ids, assignments, markets, HOME's side and
/// the shift length.
#[cfg(feature = "debug")]
fn land_the_fixture(world: &mut World) {
    let station = home(world);
    world
        .entity_mut(station)
        .insert((body_id(HOME_ID), Allegiance::Player));
    for id in [HIRED_ID, BOUGHT_ID, KEPT_ID] {
        let root = worker(world, id);
        world.entity_mut(root).insert((
            body_id(id),
            StationAssignment {
                station: body_id(HOME_ID),
                run: WorkerRunType::Idle,
            },
            civilization_market(),
        ));
    }
    world
        .resource_mut::<GamePriceTable>()
        .0
        .stations
        .patrol_shift_seconds = SHIFT_SECS;
    info!("station workers: fixture landed: HOME keeps three workers, a shift is {SHIFT_SECS} s");
}

/// Every hull is up and weighed.
#[cfg(feature = "debug")]
fn range_staged() -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    Arc::new(|world: &World| {
        [
            HOME_ID,
            HIRED_ID,
            BOUGHT_ID,
            KEPT_ID,
            station_void::PLAYER_ID,
        ]
        .into_iter()
        .all(|id| {
            staged(world, id).is_some_and(|root| {
                world.get::<HullRadius>(root).is_some()
                    && world.get::<ShipInventory>(root).is_some()
                    && world
                        .get::<avian3d::prelude::ComputedCenterOfMass>(root)
                        .is_some()
            })
        })
    })
}

/// Write the deal `deal` for the worker `id`, Repeat off, as the Ships
/// pane's Buy or Hire does.
#[cfg(feature = "debug")]
fn deal(world: &mut World, id: &str, deal: WorkerDealType) {
    record_before(world);
    let worker = worker(world, id);
    world.write_message(WorkerDealCommand {
        worker,
        deal,
        repeat: false,
    });
    info!("station workers: {deal:?} '{id}'");
}

/// Turn the hired worker's Repeat to `on`, as its Repeat button does.
#[cfg(feature = "debug")]
fn repeat(world: &mut World, on: bool) {
    record_before(world);
    let escort = worker(world, HIRED_ID);
    world.write_message(HireContractCommand {
        escort,
        order: HireOrderType::Repeat(on),
    });
    info!("station workers: Repeat {on}");
}

/// What the player's balance and HOME's read now, against [`Before`].
#[cfg(feature = "debug")]
fn balances(world: &mut World) -> (Before, u32, u32) {
    let before = *world.resource::<Before>();
    let player = station_void::player_root(world).expect("station workers: the player stands");
    (before, credits(world, player), credits(world, home(world)))
}

/// Claim 1: the hire.
#[cfg(feature = "debug")]
fn assert_the_hire(world: &mut World) {
    let (before, player_cr, home_cr) = balances(world);
    let fee = shift_fee(world, HIRED_ID);
    let root = worker(world, HIRED_ID);
    let contract = contract(world, HIRED_ID).expect("station workers: the hire carries a contract");
    assert!(fee > 0, "station workers: a shift costs a fee");
    assert_eq!(
        (contract.fee_cr, contract.repeat, contract.shift_seconds),
        (fee, false, f64::from(SHIFT_SECS)),
        "station workers: the contract is one shift for its job fee, Repeat off"
    );
    let started = contract.ends_at - contract.shift_seconds;
    assert!(
        started >= before.at && started <= now(world),
        "station workers: the shift started at the hire: {started} not in {}..={}",
        before.at,
        now(world)
    );
    assert_eq!(
        world
            .get::<StationAssignment>(root)
            .map(|assignment| &assignment.station),
        Some(&body_id(HOME_ID)),
        "station workers: a hired worker keeps its assignment"
    );
    assert!(
        world.get::<OwnedShipMarker>(root).is_none(),
        "station workers: a hired worker is not the player's own ship"
    );
    assert_eq!(world.get::<Allegiance>(root), Some(&Allegiance::Player));
    assert_eq!(
        (player_cr, home_cr),
        (before.player_cr - fee, before.home_cr),
        "station workers: [player, HOME] after the hire: the fee pays no one"
    );
    let offered = on_offer(world);
    assert!(
        !offered.contains(&body_id(HIRED_ID).to_string()),
        "station workers: HOME offers the hired worker no more: {offered:?}"
    );
    nova_probe::probe_marker(
        world,
        "outcome: a hire takes a worker into the fleet for one shift's fee",
        serde_json::json!({ "fee_cr": fee, "ends_at": contract.ends_at }),
    );
    info!("station workers: PASS the hire took '{HIRED_ID}' for {fee} cr a shift");
}

/// Claim 2: the paid next shift.
#[cfg(feature = "debug")]
fn assert_the_renewal(world: &mut World) {
    let (before, player_cr, home_cr) = balances(world);
    let fee = shift_fee(world, HIRED_ID);
    let contract = contract(world, HIRED_ID).expect("station workers: the hire goes on");
    assert!(contract.repeat, "station workers: Repeat is on");
    assert!(
        contract.ends_at >= before.ends_at + f64::from(SHIFT_SECS),
        "station workers: the end moved on a shift: {} from {}",
        contract.ends_at,
        before.ends_at
    );
    assert_eq!(
        (player_cr, home_cr),
        (before.player_cr - fee, before.home_cr),
        "station workers: [player, HOME] after the renewal: one more fee, paid to no one"
    );
    nova_probe::probe_marker(
        world,
        "outcome: a repeat hire pays its next shift",
        serde_json::json!({ "fee_cr": fee, "ends_at": contract.ends_at }),
    );
    info!("station workers: PASS Repeat paid the next shift");
}

/// Claim 3: the end of the hire.
#[cfg(feature = "debug")]
fn assert_the_release(world: &mut World) {
    let (before, player_cr, home_cr) = balances(world);
    let root = worker(world, HIRED_ID);
    let body = world.entity(root);
    assert!(
        !body.contains::<HireContract>() && !body.contains::<AIFollow>(),
        "station workers: the released worker has no contract and follows no one"
    );
    assert_eq!(
        body.get::<StationAssignment>()
            .map(|assignment| &assignment.station),
        Some(&body_id(HOME_ID)),
        "station workers: the released worker still works for HOME"
    );
    assert_eq!(
        (player_cr, home_cr),
        (before.player_cr, before.home_cr),
        "station workers: [player, HOME]: the end of a hire pays nothing"
    );
    let offered = on_offer(world);
    assert!(
        offered.contains(&body_id(HIRED_ID).to_string()),
        "station workers: HOME offers the released worker again: {offered:?}"
    );
    nova_probe::probe_marker(
        world,
        "outcome: a hire ends with its shift and the worker goes back on offer",
        serde_json::json!({ "on_offer": offered }),
    );
    info!("station workers: PASS the hire ended with its shift");
}

/// Claim 4: the buy.
#[cfg(feature = "debug")]
fn assert_the_buy(world: &mut World) {
    let (before, player_cr, home_cr) = balances(world);
    let price = hull_price(world, BOUGHT_ID);
    let body = world.entity(worker(world, BOUGHT_ID));
    assert!(
        body.contains::<OwnedShipMarker>()
            && !body.contains::<HireContract>()
            && !body.contains::<StationAssignment>(),
        "station workers: the bought worker is the player's own ship, off HOME's roster"
    );
    assert!(price > 0, "station workers: a hull has a price");
    assert_eq!(
        (player_cr, home_cr),
        (before.player_cr - price, before.home_cr + price),
        "station workers: [player, HOME] after the buy: HOME took the hull price"
    );
    nova_probe::probe_marker(
        world,
        "outcome: a buy takes a worker into the fleet as the player's own ship",
        serde_json::json!({ "price_cr": price }),
    );
    info!("station workers: PASS the buy took '{BOUGHT_ID}' for {price} cr");
}

/// Buy HOME, as its Buy station button's confirm does.
#[cfg(feature = "debug")]
fn buy_the_station(world: &mut World) {
    world.write_message(StationBuyCommand);
    info!("station workers: buying HOME");
}

/// Claim 5: the handover.
#[cfg(feature = "debug")]
fn assert_the_handover(world: &mut World) {
    let ledger = world
        .resource::<StationLedgers>()
        .get(&body_id(HOME_ID))
        .cloned()
        .expect("station workers: HOME's books are open");
    assert_eq!(
        ledger.workers.keys().cloned().collect::<Vec<_>>(),
        vec![body_id(KEPT_ID)],
        "station workers: the worker HOME kept, and only it, is on the books"
    );
    assert!(
        ledger.workers[&body_id(KEPT_ID)].repeat,
        "station workers: a handed-over worker starts with Repeat on"
    );
    let kept = world.entity(worker(world, KEPT_ID));
    assert_eq!(kept.get::<Allegiance>(), Some(&Allegiance::Player));
    assert!(
        !kept.contains::<TraderMarket>() && kept.contains::<StationAssignment>(),
        "station workers: the kept worker left its civilization's market and works for HOME"
    );
    let hired = world.entity(worker(world, HIRED_ID));
    assert!(
        hired.contains::<PlayerFleetMarker>() && hired.contains::<OwnedShipMarker>(),
        "station workers: the hired worker is the player's own ship in the fleet"
    );
    assert!(
        !hired.contains::<HireContract>()
            && !hired.contains::<StationAssignment>()
            && !hired.contains::<TraderMarket>(),
        "station workers: the hired worker's contract, assignment and market are gone"
    );
    let bought = world.entity(worker(world, BOUGHT_ID));
    assert!(
        bought.contains::<PlayerFleetMarker>()
            && bought.contains::<OwnedShipMarker>()
            && !bought.contains::<StationAssignment>(),
        "station workers: the bought worker is unchanged"
    );
    let offered = on_offer(world);
    assert!(
        offered.is_empty(),
        "station workers: an owned station offers no worker: {offered:?}"
    );
    nova_probe::probe_marker(
        world,
        "outcome: a bought station hands its workers over",
        serde_json::json!({ "books": [body_id(KEPT_ID).to_string()] }),
    );
    info!("station workers: PASS the bought station handed its workers over");
}

/// The walk: stage, dock, hire, repeat, release, buy, hire again, buy HOME.
#[cfg(feature = "debug")]
fn workers_script() -> Script {
    let diagnose = |world: &World| {
        format!(
            "clock {:.1}, hired {:?}, in fleet [{}, {}]",
            now(world),
            contract(world, HIRED_ID),
            in_fleet(world, HIRED_ID),
            in_fleet(world, BOUGHT_ID),
        )
    };
    Script::new()
        .step("load HOME, its workers and the player")
        .enter(GameStates::Loading)
        .until(range_staged())
        .deadline(LOAD_DEADLINE_SECS)
        .add()
        .step("land the fixture and dock at HOME")
        .on_enter(land_the_fixture)
        .until(Arc::new(|world: &World| {
            let Some(player) = staged(world, station_void::PLAYER_ID) else {
                return false;
            };
            world.get::<DockedShip>(player).is_some()
        }))
        .each(|world: &mut World, _, _| {
            station_void::berth_and_dock_at(world, HOME_ID);
        })
        .deadline(LOAD_DEADLINE_SECS)
        .add()
        .step("hire a worker")
        .on_enter(|world: &mut World| deal(world, HIRED_ID, WorkerDealType::Hire))
        .until(Arc::new(|world: &World| {
            contract(world, HIRED_ID).is_some()
        }))
        .diagnose(diagnose)
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("check the hire")
        .on_enter(assert_the_hire)
        .add()
        .step("turn Repeat on and wait for the shift's end")
        .on_enter(|world: &mut World| repeat(world, true))
        .until(Arc::new(|world: &World| {
            let before = world.resource::<Before>().ends_at;
            contract(world, HIRED_ID).is_some_and(|contract| contract.ends_at > before)
        }))
        .diagnose(diagnose)
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("check the renewal")
        .on_enter(assert_the_renewal)
        .add()
        .step("turn Repeat off and wait for the shift's end")
        .on_enter(|world: &mut World| repeat(world, false))
        .until(Arc::new(|world: &World| !in_fleet(world, HIRED_ID)))
        .diagnose(diagnose)
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("check the release")
        .on_enter(assert_the_release)
        .add()
        .step("buy a worker")
        .on_enter(|world: &mut World| deal(world, BOUGHT_ID, WorkerDealType::Buy))
        .until(Arc::new(|world: &World| in_fleet(world, BOUGHT_ID)))
        .diagnose(diagnose)
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("check the buy")
        .on_enter(assert_the_buy)
        .add()
        .step("hire the released worker again")
        .on_enter(|world: &mut World| deal(world, HIRED_ID, WorkerDealType::Hire))
        .until(Arc::new(|world: &World| {
            contract(world, HIRED_ID).is_some()
        }))
        .diagnose(diagnose)
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("buy HOME")
        .on_enter(buy_the_station)
        .until(Arc::new(|world: &World| {
            world
                .get_resource::<StationLedgers>()
                .is_some_and(|ledgers| ledgers.get(&body_id(HOME_ID)).is_some())
                && contract(world, HIRED_ID).is_none()
        }))
        .diagnose(diagnose)
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .step("check the handover")
        .on_enter(assert_the_handover)
        .add()
}
