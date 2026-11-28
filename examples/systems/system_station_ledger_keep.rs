//! system_station_ledger_keep: a loaded trader of a station the player owns
//! sells its cargo at a market, buys what its station keeps short of there
//! with the station's credits, and brings it home.
//!
//! Two base waystations stand in a void, 1.5 km apart: the trader's home and
//! a market. A catalog light freighter stands 400 m off the market's collar
//! on the AI, its hold carrying [`CARGO`] of [`SOLD_ITEM`] as a trader that
//! loaded at home. Nothing streams: the subject is the KEEP buy of the
//! station fleet's run driver (`StationFleetPlugin`) on the real flight,
//! docking and trade code.
//!
//! DISCLOSED FIXTURE STATE, landed once all three hulls are weighed:
//!
//! - home, the market and the trader wear a `GeneratedBodyId`; the market a
//!   `TraderMarket` that keeps [`MARKET_KEEPS`] of [`SOLD_ITEM`] and holds
//!   [`MARKET_STOCK`] of [`KEPT_ITEM`]; the trader a Trade
//!   `StationAssignment` to home;
//! - home carries `OwnedStationMarker`, [`HOME_CREDITS`] and none of either
//!   item. Its books open with KEEP [`HOME_KEEPS`] of [`KEPT_ITEM`] and the
//!   trader enlisted, as a station buy's handover does;
//! - both stations drop their `StationKeptPort`;
//! - the range advances the `WorldClock` itself (`advance_world_clock`).
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: an owned station's trader buys the KEEP shortfall at its market` | docked at the market, in one visit the trader sells its whole cargo into the trader's balance and buys [`HOME_KEEPS`] of [`KEPT_ITEM`]: the market's stock falls by them and home's balance pays their price |
//! | 2 | `outcome: the KEEP buy reaches the owned station` | docked home again, it unloads the buy and hands the sale price in: home holds its KEEP and its balance is the start less the buy plus the sale |
//!
//! ONE SUBJECT: the KEEP buy. The fee gate is `system_station_ledger_fee`'s;
//! the frozen trade run is the unit tests in `nova_world_base::station_ledger`.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_station_ledger_keep --features debug
//! # look for: `station ledger keep: PASS the KEEP buy reached home`,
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
#[command(name = "system_station_ledger_keep")]
#[command(version = "1.0.0")]
#[command(
    about = "An owned station's trader sells at a market and buys the station's KEEP shortfall with its credits. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

/// The scenario id the void loads under.
const SCENARIO_ID: &str = "station_ledger_keep_range";

/// Scenario ids.
const HOME_ID: &str = "keep_home";
const MARKET_ID: &str = "keep_market";
const TRADER_ID: &str = "keep_trader";

/// Where the bodies stand. Unturned, the waystation's collar faces -X.
const HOME_AT: Meters3 = Meters3::new(0.0, 0.0, 0.0);
const MARKET_AT: Meters3 = Meters3::new(0.0, 0.0, -1_500.0);
const TRADER_AT: Meters3 = Meters3::new(-400.0, 0.0, -1_500.0);

/// The catalog hull the trader flies.
const TRADER_HULL: &str = "light_freighter";

/// The cargo the trader sells, and what the market keeps of it: its demand
/// takes the whole load.
const SOLD_ITEM: &str = "SalvagedParts";
const CARGO: u32 = 6;
const MARKET_KEEPS: u32 = 4;

/// The item home keeps and holds none of, and what the market holds of it.
const KEPT_ITEM: &str = "Rations";
const HOME_KEEPS: u32 = 5;
const MARKET_STOCK: u32 = 20;

/// The balances.
const HOME_CREDITS: u32 = 5_000;
const MARKET_CREDITS: u32 = 5_000;

/// Real seconds the trader gets for each leg and its dock, on lavapipe.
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
        app.add_plugins(keep_script());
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
    app.add_observer(record_the_trade);
}

fn setup_range(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
    stations: Res<GameStationDesigns>,
) {
    commands.trigger(LoadScenario(keep_range(&game_assets, &ships, &stations)));
}

/// The waystation design with `stock` in its hold and `credits`.
fn waystation(stations: &GameStationDesigns, stock: &[(&str, u32)], credits: u32) -> StationDesign {
    let mut design = stations
        .get_design(&BLOCK_WAYSTATION_STATION_ID.into())
        .expect("station ledger keep: the base waystation is in the catalog")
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

/// The void: home, the market and the loaded trader.
fn keep_range(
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
                design: StationDesignSource::Inline(design),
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
            inventory: ShipInventoryStock::new([(ItemDesignId::from(SOLD_ITEM), CARGO)]),
            credits: 0,
            ..default()
        }),
    });
    ScenarioConfig {
        description: "An owned station, its loaded trader and a market in a void.".to_string(),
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
                    waystation(stations, &[], HOME_CREDITS),
                ),
                station(
                    MARKET_ID,
                    "MARKET",
                    MARKET_AT,
                    waystation(stations, &[(KEPT_ITEM, MARKET_STOCK)], MARKET_CREDITS),
                ),
                trader,
            ],
        }],
        ..ScenarioConfig::new(
            SCENARIO_ID.to_string(),
            "Station Ledger Keep Range".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// What the walk saw: each trade step of the trader, in order.
#[derive(Resource, Default, Debug)]
struct TradeLog(Vec<WorkerTradeType>);

fn record_the_trade(event: On<WorkerTraded>, mut log: ResMut<TradeLog>) {
    info!("station ledger keep: {:?}", event.trade);
    log.0.push(event.trade.clone());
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

/// Land the disclosed fixture: ids, the market, ownership, the books, the
/// assignment, no kept port.
#[cfg(feature = "debug")]
fn land_the_fixture(world: &mut World) {
    let [home, market, trader] = [HOME_ID, MARKET_ID, TRADER_ID]
        .map(|id| staged(world, id).expect("station ledger keep: the range is staged"));
    let home_id = body_id(HOME_ID);
    world
        .entity_mut(home)
        .insert((home_id.clone(), OwnedStationMarker))
        .remove::<StationKeptPort>();
    world
        .entity_mut(market)
        .insert((
            body_id(MARKET_ID),
            TraderMarket {
                cluster: ClusterType::RockOnly,
                civilization: CivilizationId {
                    world_seed: 1,
                    node: [0, 0, 0],
                },
                role_preference: [1.0, 1.0, 0.0, 0.0],
                target: BTreeMap::from([(ItemDesignId::from(SOLD_ITEM), MARKET_KEEPS)]),
                profile: None,
            },
        ))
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
    ledgers.open(
        home_id.clone(),
        StationLedger::open(
            now,
            BTreeMap::from([(ItemDesignId::from(KEPT_ITEM), HOME_KEEPS)]),
        ),
    );
    assert!(
        ledgers.enlist(&home_id, body_id(TRADER_ID)),
        "station ledger keep: the books are open"
    );
    info!(
        "station ledger keep: fixture landed: home keeps {HOME_KEEPS} '{KEPT_ITEM}' and holds none"
    );
}

/// All three hulls are up and weighed.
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

/// The sold item count, the kept item count and the balance of `id`.
fn books_of(world: &World, id: &str) -> (u32, u32, u32) {
    let root = staged(world, id).expect("station ledger keep: the range is up");
    let hold = world
        .get::<ShipInventory>(root)
        .expect("station ledger keep: every hull has a hold");
    (
        hold.count(&ItemDesignId::from(SOLD_ITEM)),
        hold.count(&ItemDesignId::from(KEPT_ITEM)),
        world
            .get::<ShipCredits>(root)
            .expect("station ledger keep: every hull has a balance")
            .0,
    )
}

/// The one sale and the one buy: their prices.
#[cfg(feature = "debug")]
fn the_visit(world: &World) -> (u32, u32) {
    let log = &world.resource::<TradeLog>().0;
    let [WorkerTradeType::Sold {
        item: sold,
        count: sold_count,
        price_cr: sale,
    }, WorkerTradeType::Bought {
        item: bought,
        count: bought_count,
        price_cr: buy,
    }, ..] = log.as_slice()
    else {
        panic!("station ledger keep: the visit is a sale then a buy: {log:?}");
    };
    assert_eq!(
        (sold.clone(), *sold_count),
        (ItemDesignId::from(SOLD_ITEM), CARGO),
        "station ledger keep: the market buys the whole load"
    );
    assert_eq!(
        (bought.clone(), *bought_count),
        (ItemDesignId::from(KEPT_ITEM), HOME_KEEPS),
        "station ledger keep: the trader buys the whole KEEP shortfall"
    );
    assert!(
        *sale > 0 && *buy > 0,
        "station ledger keep: both trades move credits"
    );
    (*sale, *buy)
}

/// Claim 1: the sale and the KEEP buy at the market.
#[cfg(feature = "debug")]
fn assert_the_buy(world: &mut World) {
    let market = staged(world, MARKET_ID).expect("station ledger keep: the market is up");
    assert_eq!(
        docked_at(world),
        Some(market),
        "station ledger keep: the trader traded docked at the market"
    );
    let (sale, buy) = the_visit(world);
    assert_eq!(
        [
            books_of(world, HOME_ID),
            books_of(world, MARKET_ID),
            books_of(world, TRADER_ID)
        ],
        [
            (0, 0, HOME_CREDITS - buy),
            (
                CARGO,
                MARKET_STOCK - HOME_KEEPS,
                MARKET_CREDITS - sale + buy
            ),
            (0, HOME_KEEPS, sale),
        ],
        "station ledger keep: [home, market, trader] after the visit"
    );
    nova_probe::probe_marker(
        world,
        "outcome: an owned station's trader buys the KEEP shortfall at its market",
        serde_json::json!({ "sale_cr": sale, "buy_cr": buy, "count": HOME_KEEPS }),
    );
    info!(
        "station ledger keep: PASS sold {CARGO} for {sale} cr, bought {HOME_KEEPS} '{KEPT_ITEM}' \
         for {buy} cr of home's balance"
    );
}

/// Claim 2: the buy and the sale price reach home.
#[cfg(feature = "debug")]
fn assert_home(world: &mut World) {
    let home = staged(world, HOME_ID).expect("station ledger keep: home is up");
    assert_eq!(
        docked_at(world),
        Some(home),
        "station ledger keep: the trader is docked home"
    );
    let (sale, buy) = the_visit(world);
    assert_eq!(
        [books_of(world, HOME_ID), books_of(world, TRADER_ID)],
        [(0, HOME_KEEPS, HOME_CREDITS - buy + sale), (0, 0, 0)],
        "station ledger keep: [home, trader] after the hand-in"
    );
    nova_probe::probe_marker(
        world,
        "outcome: the KEEP buy reaches the owned station",
        serde_json::json!({ "home_cr": HOME_CREDITS - buy + sale }),
    );
    info!("station ledger keep: PASS the KEEP buy reached home: {HOME_KEEPS} '{KEPT_ITEM}'");
}

/// The walk: stage the range, land the fixture, wait for the visit, wait
/// for the hand-in.
#[cfg(feature = "debug")]
fn keep_script() -> Script {
    let diagnose = |world: &World| {
        format!(
            "docked at {:?}, log {:?}",
            docked_at(world),
            world.get_resource::<TradeLog>().map(|log| &log.0),
        )
    };
    Script::new()
        .step("load the stations and the trader")
        .enter(GameStates::Loading)
        .until(range_staged())
        .deadline(LOAD_DEADLINE_SECS)
        .add()
        .step("open home's books; the trader docks at the market and trades")
        .on_enter(land_the_fixture)
        .until(Arc::new(|world: &World| {
            world.get_resource::<TradeLog>().is_some_and(|log| {
                log.0
                    .iter()
                    .any(|trade| matches!(trade, WorkerTradeType::Bought { .. }))
            })
        }))
        .diagnose(diagnose)
        .deadline(LEG_DEADLINE_SECS)
        .add()
        .step("check the sale and the KEEP buy")
        .on_enter(assert_the_buy)
        .add()
        .step("the trader docks home and hands in")
        .until(Arc::new(|world: &World| {
            world.get_resource::<TradeLog>().is_some_and(|log| {
                log.0
                    .iter()
                    .any(|trade| matches!(trade, WorkerTradeType::Paid { .. }))
            })
        }))
        .diagnose(diagnose)
        .deadline(LEG_DEADLINE_SECS)
        .add()
        .step("check home")
        .on_enter(assert_home)
        .add()
}
