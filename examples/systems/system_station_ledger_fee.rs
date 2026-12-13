//! system_station_ledger_fee: a trader of a station the player owns goes
//! Idle docked at home when the station's balance is short of its run fee,
//! and posts one HUD notice; a credit transfer from the player ship 3 km off
//! does not resume it, a new Trade job does: the run pays its fee once at the
//! gate and the trader loads the surplus over KEEP.
//!
//! Two base waystations stand in a void, 1.5 km apart: the trader's home and
//! a market. A catalog light freighter stands 400 m off the home station's
//! collar on the AI with an empty hold. The player's ship holds 3 km off,
//! docked nowhere. Nothing streams: the subject is the station ledger
//! (`StationLedgers`, `StationLedgerCommand`) and the run gate of the station
//! fleet's run driver (`StationFleetPlugin`) on the real flight and docking
//! code.
//!
//! DISCLOSED FIXTURE STATE, landed once all four hulls are weighed:
//!
//! - home, the market and the trader wear a `GeneratedBodyId`; the market a
//!   `TraderMarket` that keeps [`MARKET_KEEPS`] of [`TRADE_ITEM`]; the
//!   trader a Trade `StationAssignment` to home;
//! - home carries `OwnedStationMarker`, as a buy leaves it, a balance of 0
//!   cr and [`HOME_STOCK`] of [`TRADE_ITEM`]. Its books open with KEEP
//!   [`HOME_KEEPS`] of [`TRADE_ITEM`] and the trader enlisted, as a station
//!   buy's handover does;
//! - both stations drop their `StationKeptPort`;
//! - the range advances the `WorldClock` itself (`advance_world_clock`).
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: a short balance puts the trader on Idle docked at home` | the trader is docked at home on `WorkerRunType::Idle`, its record has no run, is not due and carries the fee, it loads nothing, home pays nothing, and the HUD notice column holds one `<TRADER> IDLE: <HOME> CANNOT PAY <fee>` line; after [`WAIT_SECS`] more seconds of short play exactly one such notice was ever posted and the trader still sits Idle docked |
//! | 2 | `outcome: a transfer does not resume an Idle worker` | the player moves [`TOP_UP`] cr from 3 km off: the player's balance falls by it, home's rises by it, no fee leaves, and the trader stays Idle docked with nothing loaded |
//! | 3 | `outcome: a new Trade job starts the run and pays one fee` | `StationLedgerCommand::Job` puts the trader on Trade: the run starts, home's balance is [`TOP_UP`] less one fee, the trader loads the surplus over KEEP, and the fee is the fee share of the trader's hull price |
//! | 4 | `outcome: the started run pays its fee once` | when the trader leaves for the market, home's balance has not moved again |
//!
//! ONE SUBJECT: the fee gate. The KEEP buy at the market is
//! `system_station_ledger_keep`'s; the frozen books are the unit tests in
//! `nova_world_base::station_ledger`. The notice column fades a line after
//! about four seconds and shows a repeated line once, so claim 1 reads the
//! column while the line shows and counts every posted `HudNotice` message
//! ([`IdleNotices`]) for the wait: a retry would post again.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_station_ledger_fee --features debug
//! # look for: `station ledger fee: PASS the run pays its fee once`,
//! #           `autopilot: cycle complete, no panic`
//! ```

#[path = "../screenshots/shared/kit.rs"]
mod kit;

use std::collections::BTreeMap;
#[cfg(feature = "debug")]
use std::sync::Arc;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "system_station_ledger_fee")]
#[command(version = "1.0.0")]
#[command(
    about = "An owned station's trader goes Idle on a short balance; a transfer from afar does not resume it, a new Trade job starts its run for one fee. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

/// The scenario id the void loads under.
const SCENARIO_ID: &str = "station_ledger_fee_range";

/// Scenario ids.
const HOME_ID: &str = "ledger_home";
const MARKET_ID: &str = "ledger_market";
const TRADER_ID: &str = "ledger_trader";
const PLAYER_ID: &str = "ledger_player";

/// Where the bodies stand. Unturned, the waystation's collar faces -X.
const HOME_AT: Meters3 = Meters3::new(0.0, 0.0, 0.0);
const MARKET_AT: Meters3 = Meters3::new(0.0, 0.0, -1_500.0);
const TRADER_AT: Meters3 = Meters3::new(-400.0, 0.0, 0.0);
const PLAYER_AT: Meters3 = Meters3::new(0.0, 0.0, 3_000.0);

/// The catalog hull the trader and the player fly.
const TRADER_HULL: &str = "light_freighter";

/// The item the trade moves: home holds [`HOME_STOCK`] and keeps
/// [`HOME_KEEPS`], so the surplus is their difference; the market keeps
/// [`MARKET_KEEPS`], so it takes up to three times that.
const TRADE_ITEM: &str = "SalvagedParts";
const HOME_STOCK: u32 = 10;
const HOME_KEEPS: u32 = 4;
const MARKET_KEEPS: u32 = 4;

/// The market's balance; home starts with none.
const MARKET_CREDITS: u32 = 5_000;
/// The player's balance and the transfer it makes.
const PLAYER_CREDITS: u32 = 10_000;
const TOP_UP: u32 = 2_000;

/// Seconds of play the short balance is watched for a retry notice or a
/// resume, past the notice column's dwell of about four seconds.
#[cfg(feature = "debug")]
const WAIT_SECS: f32 = 6.0;
/// Real seconds the trader gets for its leg home and its dock, on lavapipe.
#[cfg(feature = "debug")]
const LEG_DEADLINE_SECS: f32 = 240.0;
/// Real seconds the void gets to load and weigh its hulls.
#[cfg(feature = "debug")]
const LOAD_DEADLINE_SECS: f32 = 60.0;

#[cfg(feature = "debug")]
type Script = nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates>;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(range_plugin).build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
        app.add_plugins(fee_script());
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
    #[cfg(feature = "debug")]
    {
        app.init_resource::<IdleNotices>();
        app.add_systems(Update, count_idle_notices);
    }
}

/// Every `HudNotice` line posted that says a worker cannot be paid. The
/// notice column fades a line and shows a repeat once, so only the posts
/// prove how many times the gate spoke.
#[cfg(feature = "debug")]
#[derive(Resource, Default)]
struct IdleNotices(Vec<String>);

#[cfg(feature = "debug")]
fn count_idle_notices(mut posted: MessageReader<HudNotice>, mut seen: ResMut<IdleNotices>) {
    seen.0
        .extend(posted.read().filter_map(|notice| match &notice.line {
            HudNoticeLineType::Text { text, .. } if text.contains("CANNOT PAY") => {
                Some(text.clone())
            }
            _ => None,
        }));
}

fn setup_range(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
    stations: Res<GameStationDesigns>,
) {
    commands.trigger(LoadScenario(ledger_range(&game_assets, &ships, &stations)));
}

/// The waystation design with `stock` in its hold and `credits`.
fn waystation(stations: &GameStationDesigns, stock: &[(&str, u32)], credits: u32) -> StationDesign {
    let mut design = stations
        .get_design(&BLOCK_WAYSTATION_STATION_ID.into())
        .expect("station ledger fee: the base waystation is in the catalog")
        .design
        .clone();
    design.stock = ShipInventoryStock::new(
        stock
            .iter()
            .map(|(item, count)| (ItemDesignId::from(*item), *count)),
    );
    design.credits = credits;
    design
}

/// The void: home, the market, the trader and the player.
fn ledger_range(
    game_assets: &GameAssets,
    ships: &GameShipDesigns,
    stations: &GameStationDesigns,
) -> ScenarioConfig {
    let station = |id: &str, name: &str, at: Meters3, design: StationDesign| {
        EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: id.to_string(),
                name: name.to_string(),
                position: at,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Station(StationConfig {
                market: None,
                design: StationDesignSource::Inline(design),
                allegiance: Allegiance::Neutral,
                derelict: false,
                initial_velocity: MetersPerSecond3::ZERO,
            }),
        })
    };
    let ship = |id: &str, name: &str, at: Meters3, controller, credits| {
        EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: id.to_string(),
                name: name.to_string(),
                position: at,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                design: ShipDesignSource::Inline(kit::catalog_ship(ships, TRADER_HULL)),
                controller,
                allegiance: Some(Allegiance::Neutral),
                credits,
                ..default()
            }),
        })
    };
    ScenarioConfig {
        description: "An owned station, its trader, a market and the player in a void.".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: false,
            filters: vec![],
            actions: vec![
                station(
                    HOME_ID,
                    "HOME",
                    HOME_AT,
                    waystation(stations, &[(TRADE_ITEM, HOME_STOCK)], 0),
                ),
                station(
                    MARKET_ID,
                    "MARKET",
                    MARKET_AT,
                    waystation(stations, &[], MARKET_CREDITS),
                ),
                ship(
                    TRADER_ID,
                    "Trader",
                    TRADER_AT,
                    SpaceshipController::AI(AIControllerConfig::default()),
                    0,
                ),
                ship(
                    PLAYER_ID,
                    "Player",
                    PLAYER_AT,
                    SpaceshipController::Player(PlayerControllerConfig::default()),
                    PLAYER_CREDITS,
                ),
            ],
        }],
        ..ScenarioConfig::new(
            SCENARIO_ID.to_string(),
            "Station Ledger Fee Range".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// The scenario object with this id, off a borrowed world.
fn staged(world: &World, id: &str) -> Option<Entity> {
    let mut objects = world.try_query::<(Entity, &EntityId)>()?;
    objects
        .iter(world)
        .find(|(_, entity_id)| entity_id.0 == id)
        .map(|(entity, _)| entity)
}

/// The generated id the fixture gives each body.
fn body_id(stem: &str) -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::ORIGIN, stem, 0)
}

/// A market that keeps `keeps` of the trade item.
fn keeps(keeps: u32) -> TraderMarket {
    TraderMarket {
        cluster: ClusterType::RockOnly,
        civilization: CivilizationId {
            world_seed: 1,
            node: [0, 0, 0],
        },
        role_preference: [1.0, 1.0, 0.0, 0.0],
        target: BTreeMap::from([(ItemDesignId::from(TRADE_ITEM), keeps)]),
    }
}

/// Land the disclosed fixture: ids, the market, ownership, the books, the
/// assignment, no kept port.
#[cfg(feature = "debug")]
fn land_the_fixture(world: &mut World) {
    let [home, market, trader] = [HOME_ID, MARKET_ID, TRADER_ID]
        .map(|id| staged(world, id).expect("station ledger fee: the range is staged"));
    let home_id = body_id(HOME_ID);
    world
        .entity_mut(home)
        .insert((home_id.clone(), OwnedStationMarker))
        .remove::<StationKeptPort>();
    world
        .entity_mut(market)
        .insert((body_id(MARKET_ID), keeps(MARKET_KEEPS)))
        .remove::<StationKeptPort>();
    world.entity_mut(trader).insert((
        body_id(TRADER_ID),
        StationAssignment {
            station: home_id.clone(),
            run: WorkerRunType::Trade,
        },
    ));
    let now = world.resource::<WorldClock>().play_seconds;
    let mut ledgers = world.resource_mut::<StationLedgers>();
    let mut ledger = StationLedger::open(now);
    ledger.keep = BTreeMap::from([(ItemDesignId::from(TRADE_ITEM), HOME_KEEPS)]);
    ledgers.open(home_id.clone(), ledger);
    assert!(
        ledgers.enlist(&home_id, body_id(TRADER_ID)),
        "station ledger fee: the books are open"
    );
    info!(
        "station ledger fee: fixture landed: home owns {HOME_STOCK} '{TRADE_ITEM}', keeps \
         {HOME_KEEPS}, 0 cr"
    );
}

/// All four hulls are up and weighed.
#[cfg(feature = "debug")]
fn range_staged() -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    Arc::new(|world: &World| {
        let weighed = |id: &str| {
            staged(world, id).is_some_and(|root| {
                world.get::<HullRadius>(root).is_some()
                    && world.get::<ShipInventory>(root).is_some()
                    && world
                        .get::<avian3d::prelude::ComputedCenterOfMass>(root)
                        .is_some()
            })
        };
        [HOME_ID, MARKET_ID, TRADER_ID, PLAYER_ID]
            .into_iter()
            .all(weighed)
    })
}

/// The trader's record on home's books.
fn record(world: &World) -> Option<WorkerRecord> {
    world
        .get_resource::<StationLedgers>()?
        .get(&body_id(HOME_ID))?
        .workers
        .get(&body_id(TRADER_ID))
        .cloned()
}

/// The trader's helm order key.
fn order_key(world: &World) -> Option<String> {
    let trader = staged(world, TRADER_ID)?;
    world
        .get::<ShipHelmOrder>(trader)
        .map(|order| order.key.clone())
}

/// The root the trader is docked at, if any.
fn docked_at(world: &World) -> Option<Entity> {
    let trader = staged(world, TRADER_ID)?;
    let docked = world.get::<DockedShip>(trader)?;
    let connection = world.get::<DockingConnection>(docked.connection)?;
    Some(if connection.first_ship == trader {
        connection.second_ship
    } else {
        connection.first_ship
    })
}

/// The trade item count and the balance of `id`.
fn books_of(world: &World, id: &str) -> (u32, u32) {
    let root = staged(world, id).expect("station ledger fee: the range is up");
    (
        world
            .get::<ShipInventory>(root)
            .expect("station ledger fee: every hull has a hold")
            .count(&ItemDesignId::from(TRADE_ITEM)),
        world
            .get::<ShipCredits>(root)
            .expect("station ledger fee: every hull has a balance")
            .0,
    )
}

/// The fee the price table charges for one run of the trader's hull.
fn expected_fee(world: &World) -> u32 {
    let trader = staged(world, TRADER_ID).expect("station ledger fee: the trader is up");
    let sections = world
        .get::<ShipDesignSections>(trader)
        .expect("station ledger fee: the trader carries its design sections");
    job_fee_cr(
        &STATION_ECONOMY,
        hull_price_cr(
            world.resource::<GameItems>(),
            world.resource::<GameRecipes>(),
            sections
                .0
                .iter()
                .map(|section| section.config.base.id.as_str()),
        ),
    )
}

/// The trader's `StationAssignment` run.
fn assigned_run(world: &World) -> Option<WorkerRunType> {
    let trader = staged(world, TRADER_ID)?;
    world
        .get::<StationAssignment>(trader)
        .map(|assignment| assignment.run.clone())
}

/// The trader is on Idle, its record has no run and is not due: the gate
/// found the balance short and the books followed.
fn gone_idle(world: &World) -> bool {
    assigned_run(world) == Some(WorkerRunType::Idle)
        && record(world).is_some_and(|record| record.run.is_none() && !record.due)
}

/// The line the gate posts for the trader: `TRADER IDLE: HOME CANNOT PAY 52
/// CR`.
fn idle_line(world: &World, fee: u32) -> String {
    let name = |id: &str| {
        world
            .get::<Name>(staged(world, id).expect("station ledger fee: the range is up"))
            .expect("station ledger fee: every body is named")
            .to_string()
    };
    format!(
        "{} IDLE: {} CANNOT PAY {}",
        name(TRADER_ID),
        name(HOME_ID),
        cr_text(fee)
    )
    .to_uppercase()
}

/// The trader waits docked at home on Idle with nothing loaded and nothing
/// paid: the state claims 1 and 2 hold.
#[cfg(feature = "debug")]
fn assert_idle_at_home(world: &World, home_credits: u32, why: &str) {
    let home = staged(world, HOME_ID).expect("station ledger fee: home is up");
    assert_eq!(
        docked_at(world),
        Some(home),
        "station ledger fee: {why}: the trader waits docked at home"
    );
    assert_eq!(
        assigned_run(world),
        Some(WorkerRunType::Idle),
        "station ledger fee: {why}: the trader stays on Idle"
    );
    let record = record(world).expect("station ledger fee: the books name the trader");
    assert_eq!(
        (record.run, record.due),
        (None, false),
        "station ledger fee: {why}: the books keep it idle"
    );
    assert_eq!(
        [books_of(world, HOME_ID), books_of(world, TRADER_ID)],
        [(HOME_STOCK, home_credits), (0, 0)],
        "station ledger fee: {why}: [home, trader] nothing loads, no fee leaves"
    );
}

/// Claim 1, first half: the short balance put the trader on Idle with one
/// notice on the HUD.
#[cfg(feature = "debug")]
fn assert_idle_short(world: &mut World) {
    let fee = expected_fee(world);
    assert!(fee > 0, "station ledger fee: a hull has a price");
    assert_idle_at_home(world, 0, "short");
    let record = record(world).expect("station ledger fee: the books name the trader");
    assert_eq!(
        record.fee_cr, fee,
        "station ledger fee: the books carry the fee the trader could not pay"
    );
    let line = idle_line(world, fee);
    let column: Vec<String> = hud_notice_texts(world)
        .into_iter()
        .filter(|text| text.contains("CANNOT PAY"))
        .collect();
    assert_eq!(
        column,
        [line.clone()],
        "station ledger fee: the HUD column holds exactly the Idle notice"
    );
    info!(
        "station ledger fee: PASS a 0 cr balance puts the trader on Idle: fee {fee} cr, '{line}'"
    );
}

/// Claim 1, second half: after [`WAIT_SECS`] of play with the balance still
/// short, the gate posted once and the trader still sits Idle.
#[cfg(feature = "debug")]
fn assert_no_retry(world: &mut World) {
    let fee = expected_fee(world);
    assert_eq!(
        world.resource::<IdleNotices>().0,
        [idle_line(world, fee)],
        "station ledger fee: the gate posted the Idle notice once, with no retry"
    );
    assert_idle_at_home(world, 0, "after the wait");
    nova_probe::probe_marker(
        world,
        "outcome: a short balance puts the trader on Idle docked at home",
        serde_json::json!({ "fee_cr": fee, "wait_secs": WAIT_SECS, "notices": 1 }),
    );
    info!("station ledger fee: PASS the short trader stays Idle after {WAIT_SECS} s, one notice");
}

/// Send the transfer from the player ship, 3 km off.
#[cfg(feature = "debug")]
fn transfer_from_afar(world: &mut World) {
    world.write_message(StationLedgerCommand::Transfer {
        station: body_id(HOME_ID),
        credits_cr: i64::from(TOP_UP),
    });
    info!("station ledger fee: the player transfers {TOP_UP} cr from 3 km off");
}

/// Claim 2: the transfer landed and did not resume the Idle worker.
#[cfg(feature = "debug")]
fn assert_no_resume(world: &mut World) {
    assert_eq!(
        books_of(world, PLAYER_ID),
        (0, PLAYER_CREDITS - TOP_UP),
        "station ledger fee: the player paid the transfer"
    );
    assert_idle_at_home(world, TOP_UP, "after the transfer");
    nova_probe::probe_marker(
        world,
        "outcome: a transfer does not resume an Idle worker",
        serde_json::json!({ "top_up_cr": TOP_UP, "home_cr": TOP_UP }),
    );
    info!("station ledger fee: PASS the transfer of {TOP_UP} cr left the trader Idle, no fee paid");
}

/// Put the trader back on Trade.
#[cfg(feature = "debug")]
fn trade_job(world: &mut World) {
    world.write_message(StationLedgerCommand::Job {
        station: body_id(HOME_ID),
        worker: body_id(TRADER_ID),
        run: WorkerRunType::Trade,
    });
    info!("station ledger fee: the player puts the trader on a Trade job");
}

/// The trader's run started at the gate: on Trade, not due, with a timetable.
fn run_started(world: &World) -> bool {
    assigned_run(world) == Some(WorkerRunType::Trade)
        && record(world).is_some_and(|record| !record.due && record.run.is_some())
}

/// Claim 3: the new job starts the run for one fee.
#[cfg(feature = "debug")]
fn assert_the_start(world: &mut World) {
    let fee = expected_fee(world);
    assert_eq!(
        [
            books_of(world, HOME_ID),
            books_of(world, TRADER_ID),
            books_of(world, PLAYER_ID)
        ],
        [
            (HOME_KEEPS, TOP_UP - fee),
            (HOME_STOCK - HOME_KEEPS, 0),
            (0, PLAYER_CREDITS - TOP_UP)
        ],
        "station ledger fee: [home, trader, player] after the start"
    );
    nova_probe::probe_marker(
        world,
        "outcome: a new Trade job starts the run and pays one fee",
        serde_json::json!({ "fee_cr": fee, "top_up_cr": TOP_UP }),
    );
    info!(
        "station ledger fee: PASS the Trade job started the run: fee {fee} cr, {} loaded",
        HOME_STOCK - HOME_KEEPS
    );
}

/// Claim 4: the trader left for the market and home paid once.
#[cfg(feature = "debug")]
fn assert_paid_once(world: &mut World) {
    let fee = expected_fee(world);
    assert_eq!(
        books_of(world, HOME_ID),
        (HOME_KEEPS, TOP_UP - fee),
        "station ledger fee: home paid one fee for the run"
    );
    nova_probe::probe_marker(
        world,
        "outcome: the started run pays its fee once",
        serde_json::json!({ "home_cr": TOP_UP - fee }),
    );
    info!("station ledger fee: PASS the run pays its fee once");
}

/// The walk: stage the range, land the fixture, wait for the Idle dock and
/// its notice, wait on the short balance, transfer, put the trader on Trade,
/// wait for the start, wait for the market leg.
#[cfg(feature = "debug")]
fn fee_script() -> Script {
    let diagnose = |world: &World| {
        format!(
            "order {:?}, docked at {:?}, run {:?}, record {:?}, notices {:?}",
            order_key(world),
            docked_at(world),
            assigned_run(world),
            record(world),
            world.get_resource::<IdleNotices>().map(|seen| &seen.0),
        )
    };
    Script::new()
        .step("load the stations, the trader and the player")
        .enter(GameStates::Loading)
        .until(range_staged())
        .deadline(LOAD_DEADLINE_SECS)
        .add()
        .step("open home's books and assign the trader")
        .on_enter(land_the_fixture)
        .until(Arc::new(|world: &World| {
            gone_idle(world)
                && world
                    .get_resource::<IdleNotices>()
                    .is_some_and(|seen| !seen.0.is_empty())
        }))
        .diagnose(diagnose)
        .deadline(LEG_DEADLINE_SECS)
        .add()
        .step("check the short balance put the trader on Idle")
        .on_enter(assert_idle_short)
        .add()
        .step("wait on the short balance")
        .until(elapsed(WAIT_SECS))
        .add()
        .step("check no retry notice and the trader still Idle")
        .on_enter(assert_no_retry)
        .add()
        .step("transfer credits from afar")
        .on_enter(transfer_from_afar)
        .until(Arc::new(|world: &World| {
            books_of(world, HOME_ID).1 == TOP_UP
        }))
        .diagnose(diagnose)
        .deadline(LOAD_DEADLINE_SECS)
        .add()
        .step("wait for a resume that must not come")
        .until(elapsed(WAIT_SECS))
        .add()
        .step("check the transfer did not resume the worker")
        .on_enter(assert_no_resume)
        .add()
        .step("put the trader on a Trade job")
        .on_enter(trade_job)
        .until(Arc::new(run_started))
        .diagnose(diagnose)
        .deadline(LOAD_DEADLINE_SECS)
        .add()
        .step("check the start")
        .on_enter(assert_the_start)
        .add()
        .step("the trader leaves for the market")
        .until(Arc::new(|world: &World| {
            order_key(world).is_some_and(|key| key.ends_with("_trade"))
        }))
        .diagnose(diagnose)
        .deadline(LEG_DEADLINE_SECS)
        .add()
        .step("check the fee was paid once")
        .on_enter(assert_paid_once)
        .add()
}
