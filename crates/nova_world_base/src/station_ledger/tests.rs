use nova_events::prelude::{OnDestroyedEventInfo, SectorCoord};
use nova_gameplay::{
    prelude::{
        CivilizationId, ClusterType, CraftSiteType, ItemRoleType, JobOfferRule, PriceClamp,
        PriceFactor, RestockRule, ScarcityRule, WorkerRunType,
    },
    test_support::test_items,
};

use super::*;

const FEE: u32 = 100;

fn rule() -> StationEconomyRule {
    StationEconomyRule {
        fee_share_per_run: 0.02,
        patrol_shift_seconds: 3_600.0,
        settle_step_seconds: 60.0,
        mine_seconds: 540.0,
        unload_seconds: 60.0,
        worker_cruise_mps: 100.0,
        unkept_target: 50,
    }
}

/// A flat table: every factor one, a market buys up to three times its
/// target.
fn table() -> PriceTable {
    let one = PriceFactor { ask: 1.0, bid: 1.0 };
    PriceTable {
        clamp: PriceClamp {
            min: 0.25,
            max: 3.0,
        },
        scarcity: ScarcityRule {
            starved: one,
            glut: one,
            glut_share: 3.0,
            unkept: one,
        },
        restock: RestockRule {
            recovery_seconds: 1_000.0,
        },
        jobs: JobOfferRule {
            offer_seconds: 1_200.0,
            escort_offer_seconds: 3_600.0,
        },
        stations: rule(),
        clusters: Vec::new(),
        roles: Vec::new(),
    }
}

fn iron() -> ItemDesignId {
    ItemRoleType::IronOre.into()
}

fn stone() -> ItemDesignId {
    ItemRoleType::StoneOre.into()
}

fn rounds() -> ItemDesignId {
    ItemRoleType::PdcRound.into()
}

/// One iron ore and one stone ore make 100 PDC rounds in 90 s.
fn rounds_recipe() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/pdc_round"),
        inputs: vec![(iron(), 1), (stone(), 1)],
        output: (rounds(), 100),
        duration_secs: 90.0,
        site: CraftSiteType::Ship,
    }
}

fn hold(capacity_g: u32, stacks: &[(ItemDesignId, u32)]) -> ShipInventory {
    ShipInventory::new(&test_items(), capacity_g, stacks.iter().cloned())
}

fn worker_id(index: u32) -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "station_worker", index)
}

fn market_id() -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::new(1, 0, 0), "station", 0)
}

fn market(target: &[(ItemDesignId, u32)]) -> TraderMarket {
    TraderMarket {
        cluster: ClusterType::RockOnly,
        civilization: CivilizationId {
            world_seed: 1,
            node: [0, 0, 0],
        },
        role_preference: [1.0, 1.0, 0.0, 0.0],
        profile: None,
        target: target.iter().cloned().collect(),
    }
}

/// A record that already ran its first live run: its fee and timetable
/// are known.
fn record(run: AbstractRun) -> WorkerRecord {
    WorkerRecord {
        fee_cr: FEE,
        run: Some(run),
        ..WorkerRecord::new()
    }
}

/// A miner whose run lasts 600 s: no legs, a 540 s cut and a 60 s stay.
fn miner_run(load: u32) -> AbstractRun {
    mine_run(&rule(), Meters3::ZERO, Meters3::ZERO, iron(), load)
}

#[test]
fn a_run_starts_only_with_repeat_or_a_first_run_and_a_balance_that_covers_the_fee() {
    let mut worker = record(patrol_run(&rule()));
    let mut credits = FEE - 1;
    assert_eq!(start_run(&mut worker, &mut credits), RunStartType::Short);
    assert!(worker.short, "a short balance is a state");
    assert_eq!(credits, FEE - 1, "a short start moves no credit");

    credits = FEE * 2;
    assert_eq!(
        start_run(&mut worker, &mut credits),
        RunStartType::Started { fee_cr: FEE }
    );
    assert!(!worker.short);
    assert_eq!(credits, FEE, "a start pays the fee once");

    worker.repeat = false;
    assert_eq!(start_run(&mut worker, &mut credits), RunStartType::Off);
    assert_eq!(credits, FEE, "an idle worker costs nothing");
}

#[test]
fn a_frozen_miner_on_repeat_pays_one_fee_per_run_and_brings_each_load_home() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        table: &table,
    };
    let mut ledger = StationLedger::open(0.0, BTreeMap::new());
    ledger.workers.insert(worker_id(0), record(miner_run(10)));
    let mut station = hold(1_000_000, &[]);
    let mut credits = 1_000;

    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        3_600.0,
        world,
        SettleModeType::Frozen,
    );

    // Runs start at 60, 660, ..., 3060 s; five of them end by 3600 s.
    assert_eq!(report.steps, 60);
    assert_eq!(report.runs, 6);
    assert_eq!(report.fees_cr, u64::from(FEE) * 6);
    assert_eq!(credits, 1_000 - FEE * 6);
    assert_eq!(station.count(&iron()), 50);
    assert_eq!(ledger.settled_at, 3_600.0);
    assert_eq!(ledger.workers[&worker_id(0)].busy_until, Some(3_660.0));
}

#[test]
fn a_frozen_miner_whose_balance_runs_short_waits_and_repeat_off_stops_after_one_run() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        table: &table,
    };
    let mut ledger = StationLedger::open(0.0, BTreeMap::new());
    ledger.workers.insert(worker_id(0), record(miner_run(10)));
    let mut idle = record(miner_run(10));
    idle.repeat = false;
    ledger.workers.insert(worker_id(1), idle);
    let mut station = hold(1_000_000, &[]);
    let mut credits = FEE * 3;

    settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        3_600.0,
        world,
        SettleModeType::Frozen,
    );

    let repeat = &ledger.workers[&worker_id(0)];
    let once = &ledger.workers[&worker_id(1)];
    assert_eq!(credits, 0, "three fees, no debt");
    assert!(
        repeat.short,
        "the worker on Repeat waits on a short balance"
    );
    assert!(!once.short, "the worker with Repeat off ran once and idles");
    assert!(once.ran);
    // Both started at 60 s; the Repeat worker again at 660 s; then short.
    assert_eq!(station.count(&iron()), 30);
}

#[test]
fn the_line_runs_one_batch_at_a_time_from_the_hold_and_banks_no_idle_time() {
    let items = test_items();
    let recipes = GameRecipes::new([rounds_recipe()]);
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        table: &table,
    };
    let mut ledger = StationLedger::open(0.0, BTreeMap::new());
    ledger.make = vec![rounds_recipe().id];
    let mut station = hold(1_000_000, &[(iron(), 3), (stone(), 3)]);
    let mut credits = 0;

    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        600.0,
        world,
        SettleModeType::Live,
    );

    assert_eq!(
        report.batches, 3,
        "600 s covers six batches; the hold three"
    );
    assert_eq!(station.count(&rounds()), 300);
    assert_eq!(station.count(&iron()), 0);
    assert_eq!(credits, 0, "production is free");
    assert_eq!(ledger.line_seconds, 0.0, "an idle line banks no time");

    station.add(&items, &iron(), 1);
    station.add(&items, &stone(), 1);
    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        660.0,
        world,
        SettleModeType::Live,
    );
    assert_eq!(report.batches, 0, "one 60 s step is short of a 90 s batch");
    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        720.0,
        world,
        SettleModeType::Live,
    );
    assert_eq!(report.batches, 1);
}

#[test]
fn a_live_settle_starts_no_run_and_keeps_a_part_step_for_later() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        table: &table,
    };
    let mut ledger = StationLedger::open(10.0, BTreeMap::new());
    ledger.workers.insert(worker_id(0), record(miner_run(10)));
    let mut station = hold(1_000_000, &[]);
    let mut credits = 1_000;

    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        200.0,
        world,
        SettleModeType::Live,
    );

    assert_eq!(report.runs, 0, "live workers fly their runs for real");
    assert_eq!(credits, 1_000);
    assert_eq!(ledger.settled_at, 190.0, "three whole steps from 10 s");
}

#[test]
#[should_panic(expected = "before its settle clock")]
fn a_settle_with_a_clock_that_ran_backwards_panics() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let table = table();
    let mut ledger = StationLedger::open(100.0, BTreeMap::new());
    settle_ledger(
        &mut ledger,
        &mut hold(1_000, &[]),
        &mut 0,
        99.0,
        SettleWorld {
            items: &items,
            recipes: &recipes,
            table: &table,
        },
        SettleModeType::Live,
    );
}

#[test]
fn a_frozen_trade_run_sells_the_surplus_and_buys_the_keep_shortfall_at_its_market() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        table: &table,
    };
    // The station keeps 5 iron and 10 rations; it holds 25 iron and none.
    let rations: ItemDesignId = ItemRoleType::Rations.into();
    let mut ledger = StationLedger::open(0.0, BTreeMap::from([(iron(), 5), (rations.clone(), 10)]));
    ledger.markets.insert(
        market_id(),
        MarketMemory {
            market: market(&[(iron(), 10), (rations.clone(), 20)]),
            lawful: true,
            stock: BTreeMap::from([(rations.clone(), 20)]),
        },
    );
    let run = trade_run(
        &rule(),
        Meters3::ZERO,
        (market_id(), Meters3::new(27_000.0, 0.0, 0.0)),
        1_000_000,
    );
    assert_eq!(run.seconds, 660.0, "2 x 27 km at 100 m/s and two stays");
    let mut worker = record(run);
    worker.repeat = false;
    ledger.workers.insert(worker_id(0), worker);
    let mut station = hold(1_000_000, &[(iron(), 25)]);
    let mut credits = 1_000;

    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        780.0,
        world,
        SettleModeType::Frozen,
    );

    // The market takes up to 3 x 10 iron; the station sells its 20 over
    // KEEP at 12 cr, then buys 10 rations at 8 cr.
    assert_eq!(report.runs, 1);
    assert_eq!(station.count(&iron()), 5);
    assert_eq!(station.count(&rations), 10);
    assert_eq!(report.sold_cr, 240);
    assert_eq!(report.bought_cr, 80);
    assert_eq!(credits, 1_000 - FEE + 240 - 80);
    let memory = &ledger.markets[&market_id()];
    assert_eq!(memory.stock.get(&iron()), Some(&20));
    assert_eq!(memory.stock.get(&rations), Some(&10));
}

#[test]
fn a_run_in_flight_at_the_thaw_yields_at_once() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        table: &table,
    };
    let mut ledger = StationLedger::open(0.0, BTreeMap::new());
    ledger.workers.insert(worker_id(0), record(miner_run(10)));
    let mut station = hold(1_000_000, &[]);
    let mut credits = 1_000;
    settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        120.0,
        world,
        SettleModeType::Frozen,
    );
    assert_eq!(station.count(&iron()), 0);

    finish_frozen_runs(&mut ledger, &mut station, &mut credits, world);

    assert_eq!(station.count(&iron()), 10);
    assert_eq!(ledger.workers[&worker_id(0)].busy_until, None);
    assert_eq!(credits, 1_000 - FEE, "the run paid once, when it started");
}

#[test]
fn a_transfer_moves_credits_both_ways_and_refuses_an_overdraft_whole() {
    let (mut player, mut station) = (500, 100);
    assert_eq!(transfer_credits(&mut player, &mut station, 300), Ok(()));
    assert_eq!((player, station), (200, 400));
    assert_eq!(transfer_credits(&mut player, &mut station, -400), Ok(()));
    assert_eq!((player, station), (600, 0));
    assert!(transfer_credits(&mut player, &mut station, -1).is_err());
    assert!(transfer_credits(&mut player, &mut station, 601).is_err());
    let mut full = u32::MAX;
    assert!(transfer_credits(&mut player, &mut full, 1).is_err());
    assert_eq!((player, station, full), (600, 0, u32::MAX));
}

/// An app with the ledger systems, the test catalog, the flat table and a
/// clock at `now`.
fn ledger_app(now: f64) -> App {
    let mut app = App::new();
    app.insert_resource(WorldClock { play_seconds: now });
    app.insert_resource(test_items());
    app.insert_resource(GameRecipes::new([rounds_recipe()]));
    app.insert_resource(GamePriceTable(table()));
    build(&mut app);
    app
}

fn station_id() -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "station", 0)
}

/// A live station the player owns opens its books with its market's target
/// as KEEP; a transfer moves the player's credits into its balance and
/// back; KEEP, MAKE and Repeat change its books; a bad command changes
/// nothing.
#[test]
fn an_owned_station_opens_its_books_and_takes_transfers_and_orders_from_anywhere() {
    let mut app = ledger_app(0.0);
    let station = app
        .world_mut()
        .spawn((
            station_id(),
            StationMarker,
            StationAdvancement(0.0),
            market(&[(iron(), 7)]),
            hold(1_000_000, &[]),
            ShipCredits(0),
        ))
        .id();
    let player = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            ShipCredits(1_000),
        ))
        .id();
    app.world_mut()
        .entity_mut(station)
        .insert(OwnedStationMarker);
    app.update();
    let books = app.world().resource::<StationLedgers>().get(&station_id());
    assert_eq!(
        books.map(|ledger| ledger.keep.clone()),
        Some(BTreeMap::from([(iron(), 7)]))
    );
    assert!(app
        .world_mut()
        .resource_mut::<StationLedgers>()
        .enlist(&station_id(), worker_id(0)));

    for command in [
        StationLedgerCommand::Transfer {
            station: station_id(),
            credits_cr: 600,
        },
        StationLedgerCommand::Transfer {
            station: station_id(),
            credits_cr: -200,
        },
        // Refused: the station holds 400 cr.
        StationLedgerCommand::Transfer {
            station: station_id(),
            credits_cr: -401,
        },
        StationLedgerCommand::Keep {
            station: station_id(),
            item: stone(),
            count: 4,
        },
        StationLedgerCommand::Keep {
            station: station_id(),
            item: iron(),
            count: 0,
        },
        // Refused: no such item.
        StationLedgerCommand::Keep {
            station: station_id(),
            item: ItemDesignId::from("no_such_item"),
            count: 4,
        },
        StationLedgerCommand::Make {
            station: station_id(),
            recipes: vec![rounds_recipe().id],
        },
        // Refused: no such recipe; the line keeps its MAKE.
        StationLedgerCommand::Make {
            station: station_id(),
            recipes: vec![RecipeDesignId::from("test/none")],
        },
        StationLedgerCommand::Repeat {
            station: station_id(),
            worker: worker_id(0),
            on: false,
        },
    ] {
        app.world_mut().write_message(command);
    }
    app.update();

    let credits = |entity: Entity| app.world().get::<ShipCredits>(entity).unwrap().0;
    assert_eq!(credits(player), 600);
    assert_eq!(credits(station), 400);
    let ledger = app
        .world()
        .resource::<StationLedgers>()
        .get(&station_id())
        .unwrap();
    assert_eq!(ledger.keep, BTreeMap::from([(stone(), 4)]));
    assert_eq!(ledger.make, vec![rounds_recipe().id]);
    assert!(!ledger.workers[&worker_id(0)].repeat);
}

/// A destroyed station's books close; a destroyed worker leaves its
/// station's books.
#[test]
fn a_destroyed_station_closes_its_books_and_a_destroyed_worker_leaves_them() {
    let mut app = ledger_app(0.0);
    let mut ledgers = StationLedgers::default();
    ledgers.open(station_id(), StationLedger::open(0.0, BTreeMap::new()));
    ledgers.enlist(&station_id(), worker_id(0));
    ledgers.enlist(&station_id(), worker_id(1));
    app.insert_resource(ledgers);
    let destroyed = |id: &GeneratedBodyId| {
        GameEvent::new(
            OnDestroyedEvent::name(),
            OnDestroyedEventInfo {
                id: id.to_string(),
                type_name: "spaceship".to_string(),
            }
            .into(),
        )
    };

    app.world_mut().trigger(destroyed(&worker_id(0)));
    let ledgers = app.world().resource::<StationLedgers>();
    assert_eq!(
        ledgers
            .get(&station_id())
            .map(|ledger| ledger.workers.keys().cloned().collect::<Vec<_>>()),
        Some(vec![worker_id(1)])
    );

    app.world_mut().trigger(destroyed(&station_id()));
    assert!(app.world().resource::<StationLedgers>().is_empty());
}

/// A station that turns owned hands its workers over: a live worker of it
/// joins its books with Repeat on and turns to the player's side, out of
/// its civilization's market; a worker the player hired from it ends its
/// hire and stays in the fleet as the player's own ship; another station's
/// worker stays as it was.
#[test]
fn a_bought_station_hands_its_workers_to_its_books_and_the_player() {
    let mut app = ledger_app(0.0);
    let station = app
        .world_mut()
        .spawn((
            station_id(),
            StationMarker,
            StationAdvancement(0.0),
            market(&[]),
            hold(1_000_000, &[]),
            ShipCredits(0),
        ))
        .id();
    let assigned = |station: GeneratedBodyId| StationAssignment {
        station,
        run: WorkerRunType::Idle,
    };
    let worker = app
        .world_mut()
        .spawn((
            worker_id(0),
            assigned(station_id()),
            market(&[]),
            Allegiance::Neutral,
        ))
        .id();
    let hired = app
        .world_mut()
        .spawn((
            worker_id(1),
            assigned(station_id()),
            market(&[]),
            PlayerFleetMarker,
            HireContract::first_shift(10, 60.0, 0.0),
        ))
        .id();
    let stranger = app
        .world_mut()
        .spawn((
            worker_id(2),
            assigned(market_id()),
            market(&[]),
            Allegiance::Neutral,
        ))
        .id();
    app.world_mut()
        .entity_mut(station)
        .insert(OwnedStationMarker);
    app.update();

    let ledger = app
        .world()
        .resource::<StationLedgers>()
        .get(&station_id())
        .expect("the books opened");
    assert_eq!(
        ledger.workers.keys().cloned().collect::<Vec<_>>(),
        vec![worker_id(0)],
        "only the station's own worker outside the fleet joins its books"
    );
    assert!(ledger.workers[&worker_id(0)].repeat);
    let world = app.world();
    assert!(!world.entity(worker).contains::<TraderMarket>());
    assert_eq!(world.get::<Allegiance>(worker), Some(&Allegiance::Player));
    let hired = world.entity(hired);
    assert!(hired.contains::<PlayerFleetMarker>() && hired.contains::<OwnedShipMarker>());
    assert!(
        !hired.contains::<HireContract>()
            && !hired.contains::<StationAssignment>()
            && !hired.contains::<TraderMarket>()
    );
    assert!(world.entity(stranger).contains::<TraderMarket>());
    assert_eq!(
        world.get::<Allegiance>(stranger),
        Some(&Allegiance::Neutral)
    );
}

/// A hull whose one section is worth `credits_cr` to build: its run fee at
/// [`rule`] is 2% of that.
fn hull_worth(credits_cr: u32) -> ShipDesignSections {
    use nova_ship::prelude::{
        BaseSectionConfig, DesignSection, HullSectionConfig, SectionConfig, SectionKind,
    };
    ShipDesignSections(vec![DesignSection {
        id: "plate".to_string(),
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        config: SectionConfig {
            base: BaseSectionConfig {
                id: "plate".to_string(),
                build: nova_gameplay::prelude::BuildRecipe {
                    credits: credits_cr,
                    parts: BTreeMap::new(),
                    strip_yield: 0.5,
                },
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        },
    }])
}

/// Assign puts the player's own fleet ship on an owned station's roster: one
/// run's fee leaves the station balance once, the books name the ship with
/// Repeat off and its one run paid, and the ship leaves the fleet for the
/// station's run. A balance short of the fee refuses it whole.
#[test]
fn assign_pays_one_fee_from_the_station_and_moves_the_ship_from_the_fleet_to_the_roster() {
    let mut app = ledger_app(0.0);
    let station = app
        .world_mut()
        .spawn((
            station_id(),
            StationMarker,
            StationAdvancement(0.0),
            market(&[]),
            hold(1_000_000, &[]),
            ShipCredits(100),
            OwnedStationMarker,
        ))
        .id();
    let leader = app.world_mut().spawn_empty().id();
    let ship = app
        .world_mut()
        .spawn((
            worker_id(5),
            PlayerFleetMarker,
            OwnedShipMarker,
            AISpaceshipMarker,
            AIFollow {
                leader,
                side: Vec3::X,
            },
            hull_worth(10_000),
        ))
        .id();
    app.update();
    let assign = StationLedgerCommand::Assign {
        station: station_id(),
        ship,
        run: WorkerRunType::Trade,
    };

    app.world_mut().write_message(assign.clone());
    app.update();
    assert_eq!(
        app.world().get::<ShipCredits>(station).unwrap().0,
        100,
        "a 200 cr fee is short of a 100 cr balance"
    );
    assert!(app.world().entity(ship).contains::<PlayerFleetMarker>());

    app.world_mut().get_mut::<ShipCredits>(station).unwrap().0 = 500;
    app.world_mut().write_message(assign);
    app.update();
    assert_eq!(app.world().get::<ShipCredits>(station).unwrap().0, 300);
    let ledger = app
        .world()
        .resource::<StationLedgers>()
        .get(&station_id())
        .unwrap();
    assert_eq!(ledger.workers[&worker_id(5)], WorkerRecord::assigned(200));
    let body = app.world().entity(ship);
    assert!(!body.contains::<PlayerFleetMarker>());
    assert!(!body.contains::<OwnedShipMarker>());
    assert!(!body.contains::<AIFollow>());
    assert_eq!(
        body.get::<StationAssignment>(),
        Some(&StationAssignment {
            station: station_id(),
            run: WorkerRunType::Trade,
        })
    );
}

/// A run for an assigned ship copies its roster peers' route: a miner the
/// site a peer miner cuts at, a patrol a peer's loop; a trader needs none.
#[test]
fn an_assigned_run_copies_a_roster_peers_route() {
    let site = worker_id(9);
    let mine = WorkerRunType::Mine { site: site.clone() };
    let peers = [WorkerRunType::Trade, mine.clone()];
    assert_eq!(roster_run(StationWorkerType::Miner, &peers), Some(mine));
    assert_eq!(
        roster_run(StationWorkerType::Trader, &[]),
        Some(WorkerRunType::Trade)
    );
    assert_eq!(roster_run(StationWorkerType::Patrol, &peers), None);
}
