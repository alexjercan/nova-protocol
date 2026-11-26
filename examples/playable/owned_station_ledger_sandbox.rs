//! owned_station_ledger_sandbox: watch the books of a station you own. Its
//! trader waits docked while the station's balance is short of its run fee;
//! move credits in from your ship, wherever it stands, and the run starts.
//!
//! Two shipped waystations stand in a void, 1.5 km apart: HOME, which you
//! own, and MARKET. HOME'S OWNERSHIP AND BOOKS ARE DISCLOSED FIXTURE STATE:
//! the sandbox puts `OwnedStationMarker` on HOME, opens its books with KEEP
//! [`HOME_KEEPS`] of [`TRADE_ITEM`] and enlists the trader, as a station
//! buy's handover does. HOME holds [`HOME_STOCK`] of [`TRADE_ITEM`] and 0 cr;
//! MARKET keeps [`MARKET_KEEPS`] of it and holds [`MARKET_RATIONS`] rations.
//! A catalog light freighter is HOME's trader. Your tender holds 600 m off
//! HOME with [`PLAYER_CREDITS`] cr.
//!
//! What to do:
//!
//! 1. watch the trader dock at HOME and wait: the panel reads `short` with
//!    the fee one run costs;
//! 2. press `]` to move 1,000 cr from your ship to HOME: the run starts, the
//!    fee leaves HOME's balance once and the trader loads the surplus over
//!    KEEP;
//! 3. watch it sell at MARKET, buy the rations HOME keeps short of with
//!    HOME's credits, and bring them home;
//! 4. press `\` to turn its Repeat off: after the next run it stays docked.
//!    `[` moves 1,000 cr back to your ship; a transfer larger than the
//!    paying balance changes nothing.
//!
//! The diagnostics layer (F3) is on at start: a label on each station with
//! its stock and balance, a line from the trader to where it flies, and the
//! panel with HOME's books.
//!
//! ```text
//! nix develop --command cargo run --example owned_station_ledger_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk waits for the short dock, moves the credits, checks that the run
//! started for one fee, and exits.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/station_void.rs"]
mod station_void;

use std::collections::BTreeMap;

use bevy::prelude::*;
use clap::Parser;
use diagnostics::{palette, DiagnosticsGizmos, DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

#[derive(Parser)]
#[command(name = "owned_station_ledger_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Watch an owned station's books: a short balance holds its trader, a transfer from \
             your ship starts the run",
    long_about = None
)]
struct Cli;

/// Scenario ids.
const HOME_ID: &str = "home";
const MARKET_ID: &str = "market";
const TRADER_ID: &str = "trader";

/// Where the bodies stand. The void turns each waystation so its collar
/// faces +Z.
const HOME_AT: Meters3 = Meters3::new(0.0, 0.0, 0.0);
const MARKET_AT: Meters3 = Meters3::new(-1_500.0, 0.0, 0.0);
const TRADER_AT: Meters3 = Meters3::new(0.0, 0.0, 400.0);
const PLAYER_AT: Meters3 = Meters3::new(600.0, 0.0, 0.0);

/// The catalog hull the trader flies.
const TRADER_HULL: &str = "light_freighter";

/// The item HOME trades: it holds [`HOME_STOCK`] and keeps [`HOME_KEEPS`].
const TRADE_ITEM: &str = "SalvagedParts";
const HOME_STOCK: u32 = 10;
const HOME_KEEPS: u32 = 4;
const MARKET_KEEPS: u32 = 4;
/// The item HOME keeps and holds none of; MARKET sells it.
const KEPT_ITEM: &str = "Rations";
const KEPT_COUNT: u32 = 5;
const MARKET_RATIONS: u32 = 20;

/// Balances, and the credits one key press moves.
const MARKET_CREDITS: u32 = 5_000;
const PLAYER_CREDITS: u32 = 10_000;
const STEP_CR: u32 = 1_000;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(sandbox_plugin).build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "Your station's trader waits on a short balance: ] moves 1,000 cr in.",
    ));
    app.add_systems(
        PostUpdate,
        draw_the_books
            .in_set(DiagnosticsSystems)
            .after(TransformSystems::Propagate)
            .run_if(in_state(GameStates::Playing)),
    );
    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
    }
    app.add_plugins(smoke::script());
    app.run()
}

fn sandbox_plugin(app: &mut App) {
    app.add_plugins(StationFleetPlugin);
    app.init_resource::<WorldClock>();
    app.init_resource::<Staging>();
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(
        Update,
        (advance_world_clock, land_the_fixture, read_the_keys)
            .chain()
            .run_if(in_state(GameStates::Playing)),
    );
}

/// The waystation design with `stock` and `credits`.
fn waystation(
    stations: &GameStationDesigns,
    id: &str,
    name: &str,
    at: Meters3,
    stock: &[(&str, u32)],
    credits: u32,
) -> ScenarioObjectConfig {
    let mut design = stations
        .get_design(&BLOCK_WAYSTATION_STATION_ID.into())
        .expect("owned_station_ledger_sandbox: the base waystation is in the catalog")
        .design
        .clone();
    design.stock = station_void::stock(stock);
    design.credits = credits;
    station_void::station(id, name, at, StationDesignSource::Inline(design))
}

fn load_the_void(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
    stations: Res<GameStationDesigns>,
) {
    let trader = ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: TRADER_ID.to_string(),
            name: "Trader".to_string(),
            position: TRADER_AT,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            design: ShipDesignSource::Inline(kit::catalog_ship(&ships, TRADER_HULL)),
            controller: SpaceshipController::AI(AIControllerConfig::default()),
            allegiance: Some(Allegiance::Neutral),
            credits: 0,
            ..default()
        }),
    };
    let player = station_void::player(
        "Tender",
        PLAYER_AT,
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            credits: PLAYER_CREDITS,
            ..default()
        },
    );
    commands.trigger(LoadScenario(station_void::void(
        "owned_station_ledger_sandbox",
        "Owned Station Ledger Sandbox",
        vec![
            waystation(
                &stations,
                HOME_ID,
                "HOME",
                HOME_AT,
                &[(TRADE_ITEM, HOME_STOCK)],
                0,
            ),
            waystation(
                &stations,
                MARKET_ID,
                "MARKET",
                MARKET_AT,
                &[(KEPT_ITEM, MARKET_RATIONS)],
                MARKET_CREDITS,
            ),
            trader,
            player,
        ],
        &[(HOME_AT, 1.0), (MARKET_AT, 1.0)],
        &game_assets,
    )));
}

/// Whether the fixture landed.
#[derive(Resource, Default)]
struct Staging {
    landed: bool,
}

/// The generated id the fixture gives each body.
fn body_id(stem: &str) -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::ORIGIN, stem, 0)
}

/// The scenario object with this id.
fn root(world: &mut World, id: &str) -> Option<Entity> {
    let mut objects = world.query::<(Entity, &EntityId)>();
    objects
        .iter(world)
        .find(|(_, entity_id)| entity_id.0 == id)
        .map(|(entity, _)| entity)
}

/// Once HOME, MARKET and the trader carry their holds: ids, MARKET's
/// market, HOME's ownership and books, the trader's assignment.
fn land_the_fixture(world: &mut World) {
    if world.resource::<Staging>().landed {
        return;
    }
    let roots = [HOME_ID, MARKET_ID, TRADER_ID].map(|id| {
        root(world, id).filter(|root| {
            world.get::<ShipInventory>(*root).is_some() && world.get::<HullRadius>(*root).is_some()
        })
    });
    let [Some(home), Some(market), Some(trader)] = roots else {
        return;
    };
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
                target: BTreeMap::from([(ItemDesignId::from(TRADE_ITEM), MARKET_KEEPS)]),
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
            BTreeMap::from([
                (ItemDesignId::from(TRADE_ITEM), HOME_KEEPS),
                (ItemDesignId::from(KEPT_ITEM), KEPT_COUNT),
            ]),
        ),
    );
    ledgers.enlist(&home_id, body_id(TRADER_ID));
    world.resource_mut::<Staging>().landed = true;
    info!("owned_station_ledger_sandbox: HOME is yours and its books are open");
}

/// `]` moves credits in, `[` moves them out, `\` turns Repeat over.
fn read_the_keys(
    keys: Res<ButtonInput<KeyCode>>,
    ledgers: Res<StationLedgers>,
    mut orders: MessageWriter<StationLedgerCommand>,
) {
    let station = body_id(HOME_ID);
    if keys.just_pressed(KeyCode::BracketRight) {
        orders.write(StationLedgerCommand::Transfer {
            station: station.clone(),
            credits_cr: i64::from(STEP_CR),
        });
    }
    if keys.just_pressed(KeyCode::BracketLeft) {
        orders.write(StationLedgerCommand::Transfer {
            station: station.clone(),
            credits_cr: -i64::from(STEP_CR),
        });
    }
    if keys.just_pressed(KeyCode::Backslash) {
        let worker = body_id(TRADER_ID);
        if let Some(record) = ledgers
            .get(&station)
            .and_then(|ledger| ledger.workers.get(&worker))
        {
            orders.write(StationLedgerCommand::Repeat {
                station,
                worker,
                on: !record.repeat,
            });
        }
    }
}

/// A label on each station, a line from the trader to its order's target,
/// and HOME's books on the panel.
fn draw_the_books(
    mut gizmos: Gizmos<DiagnosticsGizmos>,
    mut panel: ResMut<DiagnosticsPanel>,
    ledgers: Res<StationLedgers>,
    stations: Query<(&Name, &GlobalTransform, &ShipInventory, &ShipCredits), With<StationMarker>>,
    ships: Query<
        (
            &GlobalTransform,
            &ShipCredits,
            Option<&ShipHelmOrder>,
            Has<PlayerSpaceshipMarker>,
        ),
        Without<StationMarker>,
    >,
    targets: Query<&GlobalTransform>,
) {
    let (traded, kept) = (
        ItemDesignId::from(TRADE_ITEM),
        ItemDesignId::from(KEPT_ITEM),
    );
    for (name, at, hold, credits) in &stations {
        panel.label_tinted(
            at.translation(),
            format!(
                "{name}\n{} parts, {} rations\n{} cr",
                hold.count(&traded),
                hold.count(&kept),
                credits.0
            ),
            palette::OK,
        );
    }
    for (at, credits, order, player) in &ships {
        if player {
            panel.line(format!("Your ship: {} cr", credits.0));
            continue;
        }
        let target = order.and_then(|order| match order.directive {
            ShipOrderDirective::Dock { station } => targets.get(station).ok(),
            _ => None,
        });
        if let Some(target) = target {
            gizmos.line(at.translation(), target.translation(), palette::OK);
        }
    }
    let Some(ledger) = ledgers.get(&body_id(HOME_ID)) else {
        panel.line("HOME's books are not open yet");
        return;
    };
    panel.line(format!(
        "KEEP: {} parts, {} rations",
        ledger.keep.get(&traded).copied().unwrap_or(0),
        ledger.keep.get(&kept).copied().unwrap_or(0)
    ));
    if let Some(record) = ledger.workers.get(&body_id(TRADER_ID)) {
        panel.line(format!(
            "Trader: fee {} cr, repeat {}, ran {}, short {}",
            record.fee_cr, record.repeat, record.ran, record.short
        ));
    }
    panel.hint("]", "move 1,000 cr to HOME");
    panel.hint("[", "move 1,000 cr back");
    panel.hint("\\", "turn the trader's Repeat over");
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{AutopilotPlugin, Predicate};

    use super::*;

    /// Seconds the walk gives the void to load.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds the trader gets for its leg home on a software GPU.
    const LEG_SECS: f32 = 240.0;

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn record(world: &World) -> Option<WorkerRecord> {
        world
            .get_resource::<StationLedgers>()?
            .get(&body_id(HOME_ID))?
            .workers
            .get(&body_id(TRADER_ID))
            .cloned()
    }

    fn credits(world: &mut World, id: &str) -> u32 {
        let root = root(world, id).expect("owned_station_ledger_sandbox: the body is up");
        world.get::<ShipCredits>(root).unwrap().0
    }

    /// The run started for one fee, paid from the credits moved in.
    fn assert_the_start(world: &mut World) {
        let record = record(world).expect("owned_station_ledger_sandbox: the books name it");
        assert!(
            record.ran && !record.short,
            "owned_station_ledger_sandbox: the run started"
        );
        assert_eq!(
            credits(world, HOME_ID),
            STEP_CR - record.fee_cr,
            "owned_station_ledger_sandbox: HOME paid one fee from the credits moved in"
        );
        assert_eq!(
            credits(world, station_void::PLAYER_ID),
            PLAYER_CREDITS - STEP_CR,
            "owned_station_ledger_sandbox: the credits left your ship"
        );
        info!(
            "owned_station_ledger_sandbox: PASS the transfer started the run for {} cr",
            record.fee_cr
        );
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        AutopilotPlugin::<GameStates>::new()
            .step("owned station ledger sandbox: load the void")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.landed)
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("owned station ledger sandbox: the trader waits short at HOME")
            .until(when(|world| {
                record(world).is_some_and(|record| record.short)
            }))
            .deadline(LEG_SECS)
            .add()
            .step("owned station ledger sandbox: move credits in")
            .on_enter(|world: &mut World| {
                world.write_message(StationLedgerCommand::Transfer {
                    station: body_id(HOME_ID),
                    credits_cr: i64::from(STEP_CR),
                });
            })
            .until(when(|world| record(world).is_some_and(|record| record.ran)))
            .deadline(LOAD_SECS)
            .add()
            .step("owned station ledger sandbox: check the start")
            .on_enter(assert_the_start)
            .add()
    }
}
