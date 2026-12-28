//! system_station_trade_trip: a station's loaded trader flies to a market
//! of its own civilization 1.5 km off, sells there, docks home again and hands
//! the price in.
//!
//! Two base waystations stand in a void, 1.5 km apart: the trader's home and a
//! market. A catalog light freighter stands 400 m off the home station's
//! collar on the AI, its hold carrying [`CARGO`] of [`TRADE_ITEM`] as a
//! trader that loaded and undocked. Nothing streams: the subject is the
//! station fleet's run driver (`StationFleetPlugin`) on the real flight,
//! docking and trade code. The walk only READS once the fixture lands.
//!
//! DISCLOSED FIXTURE STATE, landed once all three hulls are weighed:
//!
//! - both stations and the freighter wear a `GeneratedBodyId`, both stations
//!   a `TraderMarket` (home keeps none of [`TRADE_ITEM`] and holds none, so
//!   it loads no next trip; the market keeps [`MARKET_KEEPS`] and holds
//!   none), and the freighter a Trade `StationAssignment` to the home
//!   station: what the open world's generator writes on a station and its
//!   trader;
//! - both stations drop their `StationKeptPort`: the waystation's one collar
//!   is the port it keeps for the player, and this range has no player;
//! - the range advances the `WorldClock` itself (`advance_world_clock`), as
//!   `nova_world` does while a world streams: the run driver times its dwell
//!   by it.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: a loaded trader takes a dock order at its market` | carrying cargo it has not sold, the trader gets a Dock order at the market under the run's trade key |
//! | 2 | `outcome: a trader sells its cargo at the market` | docked at the market's collar, it sells all [`CARGO`] in one `Sold` step: the market's stock rises by the count and its balance falls by the price, which the trader now holds |
//! | 3 | `outcome: a trader hands the sale price in at home` | it docks home again and hands the whole price in one `Paid` step: home's balance rises by it, the trader's falls to zero, and the three balances sum as they started |
//! | 4 | `outcome: the trade trip is recorded` | RECORD: the price, and play seconds from the order to the sale and from the sale to the hand-in |
//!
//! ONE SUBJECT: the market leg and the hand-in of a trade run. The home load
//! is `system_station_trade_trip`'s; the price rules are the unit tests in
//! `nova_gameplay::market`.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 NOVA_AUTOPILOT_DEADLINE=600 cargo run --example system_station_trade_trip --features debug
//! # look for: `station trade trip: PASS the trader handed`,
//! #           `autopilot: cycle complete, no panic`
//! ```

#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "../shared/waystation.rs"]
mod waystation;

use std::collections::{BTreeMap, HashMap};
#[cfg(feature = "debug")]
use std::sync::Arc;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "system_station_trade_trip")]
#[command(version = "1.0.0")]
#[command(
    about = "A station's loaded trader sells at a market 1.5 km off and hands the price in at home. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

/// The scenario id the void loads under.
const SCENARIO_ID: &str = "station_trade_trip_range";

/// The home station, the market and the trader: scenario ids.
const HOME_ID: &str = "trade_home";
const MARKET_ID: &str = "trade_market";
const TRADER_ID: &str = "trade_trader";

/// Where the two stations stand. Unturned, the waystation's collar faces -X
/// two cells off its centre.
const HOME_AT: Meters3 = Meters3::new(0.0, 0.0, 0.0);
const MARKET_AT: Meters3 = Meters3::new(0.0, 0.0, -1_500.0);

/// Where the trader starts: 400 m out on the home collar's axis, as a
/// trader that just undocked.
const TRADER_AT: Meters3 = Meters3::new(-400.0, 0.0, 0.0);

/// The catalog hull the trader flies: unarmed, with a port-side collar and
/// a cargo intake.
const TRADER_HULL: &str = "base/light_freighter";

/// The item the trade moves, the trader's load of it and what the market
/// keeps: its demand (three times what it keeps) takes the whole load.
const TRADE_ITEM: &str = "base/Frame";
const CARGO: u32 = 6;
const MARKET_KEEPS: u32 = 4;

/// The stations' balances: enough for the market to pay for the load.
/// The trader starts with none.
const STATION_CREDITS: u32 = 5_000;

/// Real seconds the trader gets for each 1.5 km leg and its dock, on
/// lavapipe.
#[cfg(feature = "debug")]
const LEG_DEADLINE_SECS: f32 = 240.0;

/// The frame of the trader docked at its market, and where it is shot from.
#[cfg(feature = "debug")]
const MARKET_SHOT: &str = "trade_trip_market.png";
#[cfg(feature = "debug")]
const SHOT_FROM: Meters3 = Meters3::new(-150.0, 55.0, -1_380.0);
#[cfg(feature = "debug")]
const SHOT_AT: Meters3 = Meters3::new(-40.0, 0.0, -1_500.0);

/// Real seconds the void gets to load and weigh its hulls.
#[cfg(feature = "debug")]
const LOAD_DEADLINE_SECS: f32 = 60.0;

/// The script type, named once so the step list and its helpers agree.
#[cfg(feature = "debug")]
type Script = nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates>;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(range_plugin).build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(trip_script());
    }

    app.run()
}

fn range_plugin(app: &mut App) {
    app.add_plugins(StationFleetPlugin);
    app.init_resource::<WorldClock>();
    app.init_resource::<TradeLog>();
    app.add_systems(
        Update,
        advance_world_clock.run_if(in_state(GameStates::Playing)),
    );
    app.add_systems(OnEnter(GameAssetsStates::Loaded), setup_range);
    app.add_systems(First, keep_the_last_frame);
    app.add_observer(record_the_trade);
}

fn setup_range(mut commands: Commands, game_assets: Res<GameAssets>, ships: Res<GameShipDesigns>) {
    commands.trigger(LoadScenario::strict(trade_range(&game_assets, &ships)));
}

/// A waystation hold of `stock`.
fn waystation_stock(stock: &[(&str, u32)]) -> ShipInventoryStock {
    ShipInventoryStock::new(
        stock
            .iter()
            .map(|(item, count)| (ItemDesignId::from(*item), *count)),
    )
}

/// The void: the home station, the market and the trader.
fn trade_range(game_assets: &GameAssets, ships: &GameShipDesigns) -> ScenarioConfig {
    // The shipped waystation, at its advancement, with `inventory` and `credits`.
    let station = |id: &str, name: &str, at: Meters3, inventory, credits| {
        EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: id.to_string(),
                name: name.to_string(),
                position: at,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Station(StationConfig {
                look: ShipLook::default(),
                market: None,
                design: StationDesignSource::Prototype("base/block_waystation".into()),
                advancement: waystation::ADVANCEMENT,
                inventory,
                credits,
                allegiance: Allegiance::Neutral,
                derelict: false,
                initial_velocity: MetersPerSecond3::ZERO,
            }),
        })
    };
    let trader = EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: TRADER_ID.to_string(),
            name: "Trader".to_string(),
            position: TRADER_AT,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            design: ShipDesignSource::Inline(kit::catalog_ship(ships, TRADER_HULL)),
            controller: SpaceshipController::AI(AIControllerConfig::default()),
            allegiance: Some(Allegiance::Neutral),
            inventory: ShipInventoryStock::new([(ItemDesignId::from(TRADE_ITEM), CARGO)]),
            credits: 0,
            ..default()
        }),
    });
    ScenarioConfig {
        description: "A trader, its home station and a market in a void.".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: [
                vec![
                    station(
                        HOME_ID,
                        "HOME",
                        HOME_AT,
                        waystation_stock(&[]),
                        STATION_CREDITS,
                    ),
                    station(
                        MARKET_ID,
                        "MARKET",
                        MARKET_AT,
                        waystation_stock(&[]),
                        STATION_CREDITS,
                    ),
                    trader,
                ],
                ThreePointRig::around("trade", MARKET_AT, 1.0).actions(),
            ]
            .concat(),
        }],
        ..ScenarioConfig::new(
            SCENARIO_ID.to_string(),
            "Station Trade Trip Range".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// One trade step of the trader, with what the station it names moved in
/// the frame it happened, against the frame before.
#[derive(Clone, Debug)]
struct SeenTrade {
    station: Entity,
    trade: WorkerTradeType,
    /// The station's stock change of the step's item, if the step names one.
    stock_delta: i64,
    /// The station's balance change.
    credits_delta: i64,
}

/// What the walk saw.
#[derive(Resource, Default, Debug)]
struct TradeLog {
    trades: Vec<SeenTrade>,
    /// Every station's hold and balance as the last frame left them.
    last: HashMap<Entity, (ShipInventory, u32)>,
    /// Play seconds at the order to the market.
    ordered: Option<f64>,
    /// Play seconds at the sale and at the hand-in.
    sold_at: Option<f64>,
    paid_at: Option<f64>,
}

/// Keep every station's hold and balance at the start of the frame.
fn keep_the_last_frame(
    mut log: ResMut<TradeLog>,
    stations: Query<(Entity, &ShipInventory, &ShipCredits), With<StationMarker>>,
) {
    log.last = stations
        .iter()
        .map(|(station, hold, credits)| (station, (hold.clone(), credits.0)))
        .collect();
}

/// Keep each trade step with what its station moved since the frame began.
fn record_the_trade(
    event: On<WorkerTraded>,
    mut log: ResMut<TradeLog>,
    clock: Res<WorldClock>,
    stations: Query<(&ShipInventory, &ShipCredits)>,
) {
    let (Ok((hold, credits)), Some((was_hold, was_credits))) =
        (stations.get(event.station), log.last.get(&event.station))
    else {
        panic!("station trade trip: a trade step names a settled station");
    };
    let stock_delta = match &event.trade {
        WorkerTradeType::Loaded { item, .. }
        | WorkerTradeType::Sold { item, .. }
        | WorkerTradeType::Bought { item, .. } => {
            i64::from(hold.count(item)) - i64::from(was_hold.count(item))
        }
        WorkerTradeType::Paid { .. } => 0,
    };
    let seen = SeenTrade {
        station: event.station,
        trade: event.trade.clone(),
        stock_delta,
        credits_delta: i64::from(credits.0) - i64::from(*was_credits),
    };
    info!("station trade trip: {seen:?}");
    match seen.trade {
        WorkerTradeType::Sold { .. } => log.sold_at = log.sold_at.or(Some(clock.play_seconds)),
        WorkerTradeType::Paid { .. } => log.paid_at = log.paid_at.or(Some(clock.play_seconds)),
        WorkerTradeType::Loaded { .. } | WorkerTradeType::Bought { .. } => {}
    }
    log.trades.push(seen);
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

/// A station market that keeps `keeps` of the trade item.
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

/// Land the disclosed fixture: ids, markets, the assignment, no kept port.
#[cfg(feature = "debug")]
fn land_the_fixture(world: &mut World) {
    let [home, market, trader] = [HOME_ID, MARKET_ID, TRADER_ID]
        .map(|id| staged(world, id).expect("station trade trip: the range is staged"));
    let home_id = body_id(HOME_ID);
    world
        .entity_mut(home)
        .insert((home_id.clone(), keeps(0)))
        .remove::<StationKeptPort>();
    world
        .entity_mut(market)
        .insert((body_id(MARKET_ID), keeps(MARKET_KEEPS)))
        .remove::<StationKeptPort>();
    world.entity_mut(trader).insert((
        body_id(TRADER_ID),
        StationAssignment {
            station: home_id,
            run: WorkerRunType::Trade,
        },
    ));
    info!(
        "station trade trip: fixture landed: the trader carries {CARGO} '{TRADE_ITEM}', the \
         market keeps {MARKET_KEEPS}"
    );
}

/// All three hulls are up and weighed, and both stations carry a port.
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
        weighed(HOME_ID) && weighed(MARKET_ID) && weighed(TRADER_ID)
    })
}

/// The trader's helm order, key and directive.
fn order_of(world: &World) -> Option<(String, ShipOrderDirective)> {
    let trader = staged(world, TRADER_ID)?;
    world
        .get::<ShipHelmOrder>(trader)
        .map(|order| (order.key.clone(), order.directive.clone()))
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

/// The hold count of the trade item and the balance of each of home, the
/// market and the trader.
fn ledger(world: &World) -> [(u32, u32); 3] {
    let item = ItemDesignId::from(TRADE_ITEM);
    [HOME_ID, MARKET_ID, TRADER_ID].map(|id| {
        let root = staged(world, id).expect("station trade trip: the range is up");
        (
            world
                .get::<ShipInventory>(root)
                .expect("station trade trip: every hull has a hold")
                .count(&item),
            world
                .get::<ShipCredits>(root)
                .expect("station trade trip: every hull has a balance")
                .0,
        )
    })
}

/// Whether the log holds a step of this kind.
#[cfg(feature = "debug")]
fn traded(
    kind: fn(&WorkerTradeType) -> bool,
) -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    Arc::new(move |world: &World| {
        world
            .get_resource::<TradeLog>()
            .is_some_and(|log| log.trades.iter().any(|seen| kind(&seen.trade)))
    })
}

/// Claim 1: the order the run driver gave the loaded trader.
#[cfg(feature = "debug")]
fn assert_the_order_out(world: &mut World) {
    let market = staged(world, MARKET_ID).expect("station trade trip: the market is up");
    let (key, directive) = order_of(world).expect("station trade trip: the trader is ordered");
    assert_eq!(
        key,
        format!("{}_trade", body_id(TRADER_ID)),
        "station trade trip: the order is the run's market leg"
    );
    assert_eq!(
        directive,
        ShipOrderDirective::Dock { station: market },
        "station trade trip: the order docks at the market"
    );
    let play = world.resource::<WorldClock>().play_seconds;
    world.resource_mut::<TradeLog>().ordered = Some(play);
    nova_probe::probe_marker(
        world,
        "outcome: a loaded trader takes a dock order at its market",
        serde_json::json!({ "key": key, "play_s": play }),
    );
    info!("station trade trip: PASS the loaded trader docks at its market");
}

/// The one sale, checked against the stocks and balances: its price.
#[cfg(feature = "debug")]
fn the_sale(world: &World) -> u32 {
    let market = staged(world, MARKET_ID).expect("station trade trip: the market is up");
    let log = world.resource::<TradeLog>();
    let Some(sale) = log.trades.first() else {
        panic!("station trade trip: no trade step was seen");
    };
    let WorkerTradeType::Sold {
        item,
        count,
        price_cr,
    } = &sale.trade
    else {
        panic!("station trade trip: the first step is the sale: {sale:?}");
    };
    assert_eq!(
        sale.station, market,
        "station trade trip: the sale is at the market"
    );
    assert_eq!(
        (item.clone(), *count),
        (ItemDesignId::from(TRADE_ITEM), CARGO),
        "station trade trip: the market buys the whole load"
    );
    assert!(
        *price_cr > 0,
        "station trade trip: the load sells for credits"
    );
    assert_eq!(
        (sale.stock_delta, sale.credits_delta),
        (i64::from(CARGO), -i64::from(*price_cr)),
        "station trade trip: the market's stock rises by the load and its balance falls by the price"
    );
    *price_cr
}

/// Claim 2: the sale at the market, with the trader still docked there.
#[cfg(feature = "debug")]
fn assert_the_sale(world: &mut World) {
    let market = staged(world, MARKET_ID).expect("station trade trip: the market is up");
    assert_eq!(
        docked_at(world),
        Some(market),
        "station trade trip: the trader sold docked at the market"
    );
    let price = the_sale(world);
    assert_eq!(
        world.resource::<TradeLog>().trades.len(),
        1,
        "station trade trip: one step, the sale"
    );
    assert_eq!(
        ledger(world),
        [
            (0, STATION_CREDITS),
            (CARGO, STATION_CREDITS - price),
            (0, price)
        ],
        "station trade trip: [home, market, trader] after the sale"
    );
    nova_probe::probe_marker(
        world,
        "outcome: a trader sells its cargo at the market",
        serde_json::json!({ "item": TRADE_ITEM, "count": CARGO, "price_cr": price }),
    );
    info!("station trade trip: PASS the trader sold {CARGO} '{TRADE_ITEM}' at its market for {price} cr");
}

/// Claims 3 and 4: the hand-in at home.
#[cfg(feature = "debug")]
fn assert_the_hand_in(world: &mut World) {
    let home = staged(world, HOME_ID).expect("station trade trip: home is up");
    assert_eq!(
        docked_at(world),
        Some(home),
        "station trade trip: the trader handed in docked at home"
    );
    let price = the_sale(world);
    let log = world.resource::<TradeLog>();
    let [_, paid] = log.trades.as_slice() else {
        panic!(
            "station trade trip: two steps, the sale and the hand-in: {:?}",
            log.trades
        );
    };
    assert_eq!(
        paid.station, home,
        "station trade trip: the hand-in is at home"
    );
    assert_eq!(
        (paid.trade.clone(), paid.credits_delta),
        (
            WorkerTradeType::Paid { credits_cr: price },
            i64::from(price)
        ),
        "station trade trip: home takes the whole price"
    );
    let ledger = ledger(world);
    assert_eq!(
        ledger,
        [
            (0, STATION_CREDITS + price),
            (CARGO, STATION_CREDITS - price),
            (0, 0)
        ],
        "station trade trip: [home, market, trader] after the hand-in"
    );
    assert_eq!(
        ledger.iter().map(|(_, credits)| credits).sum::<u32>(),
        2 * STATION_CREDITS,
        "station trade trip: no credit was made or lost"
    );
    let (ordered, sold, paid_at) = (
        log.ordered.expect("station trade trip: the order was read"),
        log.sold_at.expect("station trade trip: the sale was seen"),
        log.paid_at
            .expect("station trade trip: the hand-in was seen"),
    );
    let (out_s, back_s) = (sold - ordered, paid_at - sold);
    nova_probe::probe_marker(
        world,
        "outcome: a trader hands the sale price in at home",
        serde_json::json!({ "credits_cr": price }),
    );
    nova_probe::probe_marker(
        world,
        "outcome: the trade trip is recorded",
        serde_json::json!({ "price_cr": price, "out_play_s": out_s, "back_play_s": back_s }),
    );
    info!(
        "station trade trip: PASS the trader handed {price} cr in at home: {out_s:.1} s of play \
         out to the sale, {back_s:.1} s back to the hand-in"
    );
}

/// The walk: stage the range, land the fixture, read the order out, wait
/// for the sale and shoot it, wait for the hand-in, check it.
#[cfg(feature = "debug")]
fn trip_script() -> Script {
    use nova_protocol::nova_debug::harness::{
        hide_dev_overlays, hide_status_bar, pose_camera, shoot, SHOT_DEADLINE_SECS,
    };
    let diagnose = |world: &World| {
        format!(
            "order {:?}, docked at {:?}, log {:?}",
            order_of(world),
            docked_at(world),
            world.get_resource::<TradeLog>().map(|log| &log.trades),
        )
    };
    Script::new()
        .step("load the two stations and the trader")
        .enter(GameStates::Loading)
        .until(range_staged())
        .deadline(LOAD_DEADLINE_SECS)
        .add()
        .step("assign the trader to its home station")
        .on_enter(land_the_fixture)
        .until(Arc::new(|world: &World| order_of(world).is_some()))
        .diagnose(diagnose)
        .deadline(LOAD_DEADLINE_SECS)
        .add()
        .step("read the order to the market")
        .on_enter(assert_the_order_out)
        .add()
        .step("the trader docks at the market and sells")
        .until(traded(|trade| {
            matches!(trade, WorkerTradeType::Sold { .. })
        }))
        .diagnose(diagnose)
        .deadline(LEG_DEADLINE_SECS)
        .add()
        .step("check the sale")
        .on_enter(assert_the_sale)
        .add()
        .step("shoot the trader docked at the market")
        .on_enter(|world| {
            hide_dev_overlays(world);
            hide_status_bar(world);
            pose_camera(world, SHOT_FROM, SHOT_AT);
            shoot(world, MARKET_SHOT);
        })
        .until(shot_written(MARKET_SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("the trader docks home and hands the price in")
        .until(traded(|trade| {
            matches!(trade, WorkerTradeType::Paid { .. })
        }))
        .diagnose(diagnose)
        .deadline(LEG_DEADLINE_SECS)
        .add()
        .step("check the hand-in")
        .on_enter(assert_the_hand_in)
        .add()
}
