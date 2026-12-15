//! system_station_trade_dock: a station's trader with an empty hold docks at
//! its home station and loads the surplus that a market in reach buys.
//!
//! Two base waystations stand in a void, 3 km apart: the trader's home and a
//! market. A catalog light freighter stands 400 m off the home station's
//! collar on the AI. Nothing streams: the subject is the station fleet's run
//! driver (`StationFleetPlugin`) on the real flight, docking and trade code.
//! The walk only READS once the fixture lands.
//!
//! DISCLOSED FIXTURE STATE, landed once all three hulls are weighed:
//!
//! - both stations and the freighter wear a `GeneratedBodyId`, both stations
//!   a `TraderMarket` (home keeps [`HOME_KEEPS`] of [`TRADE_ITEM`] and holds
//!   [`HOME_STOCK`]; the market keeps [`MARKET_KEEPS`] and holds none), and
//!   the freighter a Trade `StationAssignment` to the home station: what the
//!   open world's generator writes on a station and its trader;
//! - both stations drop their `StationKeptPort`: the waystation's one collar
//!   is the port it keeps for the player, and this range has no player;
//! - the range advances the `WorldClock` itself (`advance_world_clock`), as
//!   `nova_world` does while a world streams: the run driver times its dwell
//!   by it.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: an empty trader takes a dock order home` | with no cargo and no credits, and a market in reach that buys the home surplus, the run driver gives the trader a Dock order at its home station under the run's home key |
//! | 2 | `outcome: a trader docked home loads the surplus its market buys` | the trader docks at its home station's collar, and in the capture frame it loads [`HOME_STOCK`] - [`HOME_KEEPS`] of [`TRADE_ITEM`]: one `Loaded` step at home, the home stock falls by the count and the trader's hold holds it, the market's stock and every balance unchanged |
//! | 3 | `outcome: the trade dock is recorded` | RECORD: play seconds from the order to the load, and the trader's distance from home at the order |
//!
//! ONE SUBJECT: the home leg of a trade run. The trip to the market and the
//! hand-in are `system_station_trade_trip`'s; the load and sale rules are
//! the unit tests in `nova_world_base::station_fleet` and
//! `nova_gameplay::station_fleet`.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_station_trade_dock --features debug
//! # look for: `station trade dock: PASS the trader loaded 6 'base/SalvagedParts' at home`,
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
#[command(name = "system_station_trade_dock")]
#[command(version = "1.0.0")]
#[command(
    about = "A station's empty trader docks at its home station and loads the surplus a market buys. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

/// The scenario id the void loads under.
const SCENARIO_ID: &str = "station_trade_dock_range";

/// The home station, the market and the trader: scenario ids.
const HOME_ID: &str = "trade_home";
const MARKET_ID: &str = "trade_market";
const TRADER_ID: &str = "trade_trader";

/// Where the two stations stand. Unturned, the waystation's collar faces -X
/// two cells off its centre.
const HOME_AT: Meters3 = Meters3::new(0.0, 0.0, 0.0);
const MARKET_AT: Meters3 = Meters3::new(0.0, 0.0, -3_000.0);

/// Where the trader starts: 400 m out on the home collar's axis, turned so
/// its own port-side collar faces the station.
const TRADER_AT: Meters3 = Meters3::new(-400.0, 0.0, 0.0);

/// The catalog hull the trader flies: unarmed, with a port-side collar and
/// a cargo intake.
const TRADER_HULL: &str = "base/light_freighter";

/// The item the trade moves, and the counts that make its surplus.
const TRADE_ITEM: &str = "base/SalvagedParts";
const HOME_STOCK: u32 = 10;
const HOME_KEEPS: u32 = 4;
const MARKET_KEEPS: u32 = 4;

/// The stations' balances: enough for the market to pay for the load.
const STATION_CREDITS: u32 = 5_000;

/// Real seconds the trader gets to dock and load, on lavapipe.
#[cfg(feature = "debug")]
const DOCK_DEADLINE_SECS: f32 = 300.0;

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
        app.add_plugins(dock_script());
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
    commands.trigger(LoadScenario(trade_range(&game_assets, &ships)));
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
                design: StationDesignSource::Prototype(BLOCK_WAYSTATION_STATION_ID.into()),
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
            rotation: Quat::from_rotation_y(core::f32::consts::PI),
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            design: ShipDesignSource::Inline(kit::catalog_ship(ships, TRADER_HULL)),
            controller: SpaceshipController::AI(AIControllerConfig::default()),
            allegiance: Some(Allegiance::Neutral),
            ..default()
        }),
    });
    ScenarioConfig {
        description: "A trader, its home station and a market in a void.".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: false,
            filters: vec![],
            actions: [
                vec![
                    station(
                        HOME_ID,
                        "HOME",
                        HOME_AT,
                        waystation_stock(&[(TRADE_ITEM, HOME_STOCK)]),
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
                ThreePointRig::around("trade", HOME_AT, 1.0).actions(),
            ]
            .concat(),
        }],
        ..ScenarioConfig::new(
            SCENARIO_ID.to_string(),
            "Station Trade Dock Range".to_string(),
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
    /// Play seconds and the trader's distance from home, m, at the order.
    ordered: Option<(f64, f32)>,
    /// Play seconds at the load.
    loaded_at: Option<f64>,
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
        panic!("station trade dock: a trade step names a settled station");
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
    info!("station trade dock: {seen:?}");
    if matches!(seen.trade, WorkerTradeType::Loaded { .. }) && log.loaded_at.is_none() {
        log.loaded_at = Some(clock.play_seconds);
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
        .map(|id| staged(world, id).expect("station trade dock: the range is staged"));
    let home_id = body_id(HOME_ID);
    world
        .entity_mut(home)
        .insert((home_id.clone(), keeps(HOME_KEEPS)))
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
        "station trade dock: fixture landed: home holds {HOME_STOCK} '{TRADE_ITEM}' keeping \
         {HOME_KEEPS}, the market keeps {MARKET_KEEPS}"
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

/// The trader's distance from home, m.
fn distance_home(world: &World) -> f32 {
    let at = |id: &str| {
        staged(world, id)
            .and_then(|root| world.get::<GlobalTransform>(root))
            .map_or(Vec3::ZERO, GlobalTransform::translation)
    };
    Meters3::from_engine(at(TRADER_ID))
        .distance(Meters3::from_engine(at(HOME_ID)))
        .get()
}

/// Claim 1: the order the run driver gave the empty trader.
#[cfg(feature = "debug")]
fn assert_the_order_home(world: &mut World) {
    let home = staged(world, HOME_ID).expect("station trade dock: the home station is up");
    let (key, directive) = order_of(world).expect("station trade dock: the trader is ordered");
    assert_eq!(
        key,
        format!("{}_home", body_id(TRADER_ID)),
        "station trade dock: the order is the run's home leg"
    );
    assert_eq!(
        directive,
        ShipOrderDirective::Dock { station: home },
        "station trade dock: the order docks at home"
    );
    let play = world.resource::<WorldClock>().play_seconds;
    let distance = distance_home(world);
    world.resource_mut::<TradeLog>().ordered = Some((play, distance));
    nova_probe::probe_marker(
        world,
        "outcome: an empty trader takes a dock order home",
        serde_json::json!({ "key": key, "play_s": play, "distance_m": distance }),
    );
    info!("station trade dock: PASS the empty trader docks home ({distance:.0} m out)");
}

/// Claims 2 and 3: the dock and the load.
#[cfg(feature = "debug")]
fn assert_the_load(world: &mut World) {
    let [home, market, trader] = [HOME_ID, MARKET_ID, TRADER_ID]
        .map(|id| staged(world, id).expect("station trade dock: the range is up"));
    let docked = world
        .get::<DockedShip>(trader)
        .expect("station trade dock: the trader is docked");
    let connection = world
        .get::<DockingConnection>(docked.connection)
        .expect("station trade dock: the dock has its connection");
    assert!(
        (connection.first_ship, connection.second_ship) == (trader, home)
            || (connection.first_ship, connection.second_ship) == (home, trader),
        "station trade dock: the trader docked at home: {connection:?}"
    );
    let item = ItemDesignId::from(TRADE_ITEM);
    let surplus = HOME_STOCK - HOME_KEEPS;
    let log = world.resource::<TradeLog>();
    let [seen] = log.trades.as_slice() else {
        panic!(
            "station trade dock: one trade step, a load: {:?}",
            log.trades
        );
    };
    assert_eq!(
        seen.station, home,
        "station trade dock: the load is at home"
    );
    assert_eq!(
        seen.trade,
        WorkerTradeType::Loaded {
            item: item.clone(),
            count: surplus
        },
        "station trade dock: the trader loads the whole surplus the market buys"
    );
    assert_eq!(
        (seen.stock_delta, seen.credits_delta),
        (-i64::from(surplus), 0),
        "station trade dock: the load takes its count off home's stock and moves no credits"
    );
    let count = |root: Entity| {
        world
            .get::<ShipInventory>(root)
            .map(|hold| hold.count(&item))
    };
    let credits = |root: Entity| world.get::<ShipCredits>(root).map(|credits| credits.0);
    assert_eq!(
        (count(home), count(trader), count(market)),
        (Some(HOME_KEEPS), Some(surplus), Some(0)),
        "station trade dock: home keeps its target, the trader holds the load, the market none"
    );
    assert_eq!(
        (credits(home), credits(market), credits(trader)),
        (Some(STATION_CREDITS), Some(STATION_CREDITS), Some(0)),
        "station trade dock: no balance moved"
    );
    let (ordered_at, distance) = log.ordered.expect("station trade dock: the order was read");
    let loaded_at = log
        .loaded_at
        .expect("station trade dock: the load was seen");
    let dock_s = loaded_at - ordered_at;
    nova_probe::probe_marker(
        world,
        "outcome: a trader docked home loads the surplus its market buys",
        serde_json::json!({ "item": TRADE_ITEM, "count": surplus }),
    );
    nova_probe::probe_marker(
        world,
        "outcome: the trade dock is recorded",
        serde_json::json!({ "dock_play_s": dock_s, "from_m": distance }),
    );
    info!(
        "station trade dock: PASS the trader loaded {surplus} '{TRADE_ITEM}' at home, \
         {dock_s:.1} s of play after its order {distance:.0} m out"
    );
}

/// The walk: stage the range, land the fixture, read the order home, wait
/// for the load, check it.
#[cfg(feature = "debug")]
fn dock_script() -> Script {
    let diagnose = |world: &World| {
        format!(
            "order {:?}, {:.0} m from home, docked {}, log {:?}",
            order_of(world),
            distance_home(world),
            staged(world, TRADER_ID)
                .is_some_and(|trader| world.get::<DockedShip>(trader).is_some()),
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
        .step("read the order home")
        .on_enter(assert_the_order_home)
        .add()
        .step("the trader docks home and loads")
        .until(Arc::new(|world: &World| {
            world
                .get_resource::<TradeLog>()
                .is_some_and(|log| !log.trades.is_empty())
        }))
        .diagnose(diagnose)
        .deadline(DOCK_DEADLINE_SECS)
        .add()
        .step("check the dock and the load")
        .on_enter(assert_the_load)
        .add()
}
