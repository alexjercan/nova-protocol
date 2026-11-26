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
        slot_prices_cr: vec![10_000, 15_000, 25_000],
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
    ledger.slots[0].make = Some(rounds_recipe().id);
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
    assert_eq!(
        ledger.slots[0].banked_seconds, 0.0,
        "an idle slot banks no time"
    );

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

/// Two slots run their own recipes from one hold, the first slot first in
/// each step; a slot short of an input banks no time and names the input.
#[test]
fn every_slot_runs_its_own_recipe_from_the_one_hold_the_first_slot_first() {
    let items = test_items();
    let stone_rounds = RecipeDesign {
        id: RecipeDesignId::from("test/stone_rounds"),
        inputs: vec![(stone(), 1)],
        output: (rounds(), 10),
        duration_secs: 60.0,
        site: CraftSiteType::Ship,
    };
    let recipes = GameRecipes::new([rounds_recipe(), stone_rounds.clone()]);
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        table: &table,
    };
    let mut ledger = StationLedger::open(0.0, BTreeMap::new());
    ledger.slots.push(ProductionSlot::default());
    ledger.slots[0].make = Some(rounds_recipe().id);
    ledger.slots[1].make = Some(stone_rounds.id.clone());
    let mut station = hold(1_000_000, &[(iron(), 1), (stone(), 3)]);
    let mut credits = 0;

    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        180.0,
        world,
        SettleModeType::Live,
    );

    // Slot 1: one 90 s batch at 120 s, then out of iron. Slot 2: a 60 s
    // batch at 60 s and at 120 s, from the stone slot 1 left it.
    assert_eq!(report.batches, 3, "one iron batch and two stone batches");
    assert_eq!(station.count(&iron()), 0);
    assert_eq!(station.count(&stone()), 0);
    assert_eq!(station.count(&rounds()), 100 + 2 * 10);
    assert_eq!(ledger.slots[0].banked_seconds, 0.0, "slot 1 waits on iron");
    assert_eq!(
        slot_block(&rounds_recipe(), &station, &items),
        Some(SlotBlockType::Short { item: iron() }),
        "slot 1 names the first input it is short of"
    );
    assert_eq!(
        ledger.slot_progress(1, &station, 180.0, &recipes, &items),
        0.0,
        "a blocked slot shows no progress"
    );
}

/// A ledger opens with one free slot; each bought slot costs the next price
/// from the player's balance, a short balance buys nothing, and the last
/// slot is the rule's limit.
#[test]
fn a_station_buys_slots_at_rising_prices_up_to_the_limit() {
    let rule = rule();
    let mut ledger = StationLedger::open(0.0, BTreeMap::new());
    assert_eq!(ledger.slots, vec![ProductionSlot::default()]);
    assert_eq!(rule.max_slots(), 4);

    let mut balance = 9_999;
    assert!(buy_slot(&mut ledger, &mut balance, &rule).is_err());
    assert_eq!(
        (ledger.slots.len(), balance),
        (1, 9_999),
        "short buys nothing"
    );

    balance = 60_000;
    assert_eq!(buy_slot(&mut ledger, &mut balance, &rule), Ok(10_000));
    assert_eq!(buy_slot(&mut ledger, &mut balance, &rule), Ok(15_000));
    assert_eq!(buy_slot(&mut ledger, &mut balance, &rule), Ok(25_000));
    assert_eq!(ledger.slots.len(), 4);
    assert_eq!(balance, 10_000);
    assert_eq!(rule.next_slot_price_cr(ledger.slots.len()), None);
    assert!(
        buy_slot(&mut ledger, &mut balance, &rule).is_err(),
        "a fifth slot is past the limit"
    );
    assert_eq!((ledger.slots.len(), balance), (4, 10_000));
}

#[test]
fn a_live_settle_starts_no_run_and_settles_to_the_exact_play_second() {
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
    assert_eq!(ledger.settled_at, 200.0, "no part step waits");
}

/// One iron ore and one stone ore make 100 PDC rounds in 8 s, the base
/// recipe's timing.
fn quick_rounds_recipe() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/quick_pdc_round"),
        duration_secs: 8.0,
        ..rounds_recipe()
    }
}

/// A live station's line makes each batch on the frame its duration ends,
/// one batch at a time, and the Production bar agrees with the hold: no
/// 60 s settle step lumps several batches into one frame.
#[test]
fn a_live_station_makes_each_batch_when_its_duration_ends() {
    let mut app = ledger_app(0.0);
    app.insert_resource(GameRecipes::new([quick_rounds_recipe()]));
    let station = spawn_owned_station(&mut app, station_id(), 0);
    app.world_mut()
        .entity_mut(station)
        .insert(hold(1_000_000, &[(iron(), 10), (stone(), 10)]));
    app.update();
    app.world_mut()
        .resource_mut::<StationLedgers>()
        .get_mut(&station_id())
        .expect("the station keeps books")
        .slots[0]
        .make = Some(quick_rounds_recipe().id);

    // Quarter-second frames are exact in binary, so each batch end falls on
    // a frame.
    for frame in 1..=160_u32 {
        let now = f64::from(frame) * 0.25;
        app.world_mut().resource_mut::<WorldClock>().play_seconds = now;
        app.update();
        let made = (now / 8.0).floor() as u32;
        let station_hold = app.world().get::<ShipInventory>(station).unwrap();
        assert_eq!(
            (
                station_hold.count(&iron()),
                station_hold.count(&stone()),
                station_hold.count(&rounds())
            ),
            (10 - made, 10 - made, 100 * made),
            "at {now} s the line has made {made} batches"
        );
        let progress = books(&app, &station_id()).slot_progress(
            0,
            station_hold,
            now,
            app.world().resource::<GameRecipes>(),
            app.world().resource::<GameItems>(),
        );
        assert_eq!(
            f64::from(progress),
            (now / 8.0).fract(),
            "at {now} s the bar shows the batch the hold is on"
        );
    }
}

/// A frozen stretch settled in whole steps and a live one settled each
/// frame make the same batches from the same hold.
#[test]
fn a_frozen_and_a_live_stretch_of_equal_length_make_the_same_batches() {
    let items = test_items();
    let recipes = GameRecipes::new([quick_rounds_recipe()]);
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        table: &table,
    };
    let open = || {
        let mut ledger = StationLedger::open(0.0, BTreeMap::new());
        ledger.slots[0].make = Some(quick_rounds_recipe().id);
        (ledger, hold(100_000_000, &[(iron(), 200), (stone(), 200)]))
    };

    let (mut frozen, mut frozen_hold) = open();
    let report = settle_ledger(
        &mut frozen,
        &mut frozen_hold,
        &mut 0,
        660.0,
        world,
        SettleModeType::Frozen,
    );
    assert_eq!(report.batches, 82, "660 s covers 82 batches of 8 s");

    let (mut live, mut live_hold) = open();
    let mut batches = 0;
    for frame in 1..=660 * 60_u32 {
        batches += settle_ledger(
            &mut live,
            &mut live_hold,
            &mut 0,
            f64::from(frame) / 60.0,
            world,
            SettleModeType::Live,
        )
        .batches;
    }

    assert_eq!(batches, report.batches);
    assert_eq!(live_hold, frozen_hold);
    assert!(
        (live.slots[0].banked_seconds - frozen.slots[0].banked_seconds).abs() < 1e-6,
        "both bank the same part batch: {} s live, {} s frozen",
        live.slots[0].banked_seconds,
        frozen.slots[0].banked_seconds
    );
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

/// An item off the station's target list is ignored: a frozen trade run
/// sells none of it though the market takes it, and buys none of it though
/// the station holds none.
#[test]
fn a_frozen_trade_run_neither_sells_nor_buys_an_item_off_the_list() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        table: &table,
    };
    // The list holds iron at 5 only. The station holds 25 iron and 30
    // stone; the market keeps both and holds 20 rations.
    let rations: ItemDesignId = ItemRoleType::Rations.into();
    let mut ledger = StationLedger::open(0.0, BTreeMap::from([(iron(), 5)]));
    ledger.markets.insert(
        market_id(),
        MarketMemory {
            market: market(&[(iron(), 10), (stone(), 10), (rations.clone(), 20)]),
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
    let mut worker = record(run);
    worker.repeat = false;
    ledger.workers.insert(worker_id(0), worker);
    let mut station = hold(1_000_000, &[(iron(), 25), (stone(), 30)]);
    let mut credits = 1_000;

    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        780.0,
        world,
        SettleModeType::Frozen,
    );

    assert_eq!(report.runs, 1);
    assert_eq!(
        station.count(&iron()),
        5,
        "iron on the list sells to its target"
    );
    assert_eq!(
        station.count(&stone()),
        30,
        "stone off the list never sells"
    );
    assert_eq!(
        station.count(&rations),
        0,
        "rations off the list are never bought"
    );
    assert_eq!(report.bought_cr, 0);
    let memory = &ledger.markets[&market_id()];
    assert_eq!(memory.stock.get(&stone()), None);
    assert_eq!(memory.stock.get(&rations), Some(&20));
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
/// and each other item it holds at zero as its target list; a transfer
/// moves the player's credits into its balance and back; KEEP, Ignore, MAKE
/// and Repeat change its books; a bad command changes nothing.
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
            hold(1_000_000, &[(stone(), 3)]),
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
        Some(BTreeMap::from([(iron(), 7), (stone(), 0)]))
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
        // Zero keeps iron on the list: its traders sell all of it.
        StationLedgerCommand::Keep {
            station: station_id(),
            item: iron(),
            count: 0,
        },
        StationLedgerCommand::Keep {
            station: station_id(),
            item: rounds(),
            count: 2,
        },
        StationLedgerCommand::Ignore {
            station: station_id(),
            item: rounds(),
        },
        // Refused: no such item.
        StationLedgerCommand::Keep {
            station: station_id(),
            item: ItemDesignId::from("no_such_item"),
            count: 4,
        },
        StationLedgerCommand::Make {
            station: station_id(),
            slot: 0,
            recipe: Some(rounds_recipe().id),
        },
        // Refused: no such recipe; the slot keeps its recipe.
        StationLedgerCommand::Make {
            station: station_id(),
            slot: 0,
            recipe: Some(RecipeDesignId::from("test/none")),
        },
        // Refused: the station runs one slot.
        StationLedgerCommand::Make {
            station: station_id(),
            slot: 1,
            recipe: Some(rounds_recipe().id),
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
    assert_eq!(ledger.keep, BTreeMap::from([(iron(), 0), (stone(), 4)]));
    assert_eq!(ledger.slots.len(), 1);
    assert_eq!(ledger.slots[0].make, Some(rounds_recipe().id));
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

/// A station's miner cuts at the nearest ore-bearing rock in reach, first
/// by id on a tie; a station with no rock in reach has no site.
#[test]
fn a_miner_s_site_is_the_station_s_nearest_rock_in_reach() {
    let rock = |index: u32| GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "rock", index);
    let at = |x: f32| Meters3::new(x, 0.0, 0.0);
    let reach = crate::clusters::STATION_ROCK_REACH.get();
    let rocks = [
        (rock(3), at(-2_000.0)),
        (rock(1), at(900.0)),
        (rock(2), at(-900.0)),
    ];
    assert_eq!(mine_site(at(0.0), rocks.clone()), Some(rock(1)));
    assert_eq!(
        mine_site(at(-1_500.0), rocks),
        Some(rock(3)),
        "the nearest wins"
    );
    assert_eq!(
        mine_site(at(0.0), [(rock(4), at(reach + 1.0))]),
        None,
        "a rock out of reach is no site"
    );
}

/// Another owned station of the tests: `index` 0 is [`station_id`].
fn other_station_id(index: u32) -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "station", index)
}

/// Spawn a live station the player owns, `id`, with a roomy empty hold and
/// `credits`: its books open on the next update.
fn spawn_owned_station(app: &mut App, id: GeneratedBodyId, credits: u32) -> Entity {
    app.world_mut()
        .spawn((
            id,
            StationMarker,
            StationAdvancement(0.0),
            market(&[]),
            hold(1_000_000, &[]),
            ShipCredits(credits),
            OwnedStationMarker,
            GlobalTransform::IDENTITY,
        ))
        .id()
}

/// Spawn a live worker `id` of `station` on `run`: a station that opens
/// its books takes it on them.
fn spawn_worker(
    app: &mut App,
    id: GeneratedBodyId,
    station: GeneratedBodyId,
    run: WorkerRunType,
) -> Entity {
    app.world_mut()
        .spawn((
            id,
            StationAssignment { station, run },
            hold(1_000_000, &[]),
            ShipCredits(0),
            Allegiance::Player,
        ))
        .id()
}

fn books(app: &App, station: &GeneratedBodyId) -> StationLedger {
    app.world()
        .resource::<StationLedgers>()
        .get(station)
        .unwrap_or_else(|| panic!("'{station}' keeps books"))
        .clone()
}

fn assignment_of(app: &App, worker: Entity) -> Option<StationAssignment> {
    app.world().get::<StationAssignment>(worker).cloned()
}

fn send(app: &mut App, commands: impl IntoIterator<Item = StationLedgerCommand>) {
    for command in commands {
        app.world_mut().write_message(command);
    }
    app.update();
}

fn mine_at(index: u32) -> WorkerRunType {
    WorkerRunType::Mine {
        site: GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "rock", index),
    }
}

/// A frozen cell holding the station `station` with a roomy empty hold and
/// `credits`, and each worker of `workers` on its assignment, frozen by the
/// production path and read back through the record's RON form: no record
/// has a public constructor outside `nova_world`.
fn frozen_cell(
    station: &GeneratedBodyId,
    credits: u32,
    workers: &[(GeneratedBodyId, StationAssignment)],
) -> FrozenSectors {
    use nova_gameplay::prelude::{
        DamageMarks, StationBuilds, StationKeptPort, StationServices, StationStorage,
    };
    use nova_scenario::prelude::{
        freeze_ship, freeze_station, spaceship_scenario_object, SpaceshipConfig,
    };
    use nova_ship::prelude::{RcsBudget, StationPdcReserve, StationPost};

    let mut world = World::new();
    let ship = |world: &mut World| {
        world
            .spawn((
                spaceship_scenario_object(SpaceshipConfig::default()),
                hold(1_000_000, &[]),
                DamageMarks::default(),
                RcsBudget::default(),
            ))
            .id()
    };
    let root = ship(&mut world);
    world.entity_mut(root).insert((
        ShipCredits(credits),
        StationMarker,
        StationPost::Fixed {
            position: Vec3::ZERO,
        },
        StationServices(Vec::new()),
        StationBuilds(Vec::new()),
        StationAdvancement(0.0),
        StationKeptPort("port".to_string()),
        StationPdcReserve::full(),
        StationStorage::new(0),
        OwnedStationMarker,
    ));
    let mut bodies = vec![(
        station.to_string(),
        FrozenBodyType::Station(
            Box::new(freeze_station(&world, root).expect("a bare station is settled")),
            Vec::new(),
        ),
    )];
    for (id, assignment) in workers {
        let worker = ship(&mut world);
        world.entity_mut(worker).insert(assignment.clone());
        bodies.push((
            id.to_string(),
            FrozenBodyType::Ship(Box::new(
                freeze_ship(&world, worker).expect("a bare worker is settled"),
            )),
        ));
    }
    let bodies: Vec<String> = bodies
        .iter()
        .map(|(id, body)| {
            format!(
                "(id: Some({}), name: None, transform: {}, visibility: None, motion: None, \
                 body: {}, frozen_at: 0.0)",
                ron::to_string(id).unwrap(),
                ron::to_string(&Transform::IDENTITY).unwrap(),
                ron::to_string(body).unwrap(),
            )
        })
        .collect();
    ron::from_str(&format!(
        "{{{}: Visited([{}])}}",
        ron::to_string(&SectorCoord::new(4, 0, 0)).unwrap(),
        bodies.join(", ")
    ))
    .unwrap()
}

fn frozen_hold_and_credits(app: &App, station: &GeneratedBodyId) -> (u32, u32) {
    let (_, record) = app
        .world()
        .resource::<FrozenSectors>()
        .station(&station.to_string())
        .expect("the station stands frozen");
    (
        record.ship().inventory().count(&iron()),
        record.ship().credits(),
    )
}

fn frozen_assignment_of(app: &App, worker: &GeneratedBodyId) -> Option<StationAssignment> {
    app.world()
        .resource::<FrozenSectors>()
        .ship(&worker.to_string())
        .and_then(|(_, ship)| ship.assignment().cloned())
}

/// Job Idle on a live worker drops its run order and its timetable: it
/// starts nothing and the books mark no short balance.
#[test]
fn job_idle_takes_a_live_worker_off_its_run_and_its_timetable() {
    use nova_ship::prelude::{ShipHelmOrder, ShipOrderDirective};

    let mut app = ledger_app(0.0);
    spawn_owned_station(&mut app, station_id(), 1_000);
    let worker = spawn_worker(&mut app, worker_id(0), station_id(), mine_at(0));
    let rock = app.world_mut().spawn_empty().id();
    app.world_mut()
        .entity_mut(worker)
        .insert(ShipHelmOrder::new(
            crate::station_fleet::mine_key(&worker_id(0)),
            ShipOrderDirective::Mine { rock },
        ));
    app.update();
    {
        let mut ledgers = app.world_mut().resource_mut::<StationLedgers>();
        let record = ledgers
            .get_mut(&station_id())
            .and_then(|ledger| ledger.workers.get_mut(&worker_id(0)))
            .expect("the books took the worker");
        *record = record_short(miner_run(10));
    }

    send(
        &mut app,
        [StationLedgerCommand::Job {
            station: station_id(),
            worker: worker_id(0),
            run: WorkerRunType::Idle,
        }],
    );

    let record = &books(&app, &station_id()).workers[&worker_id(0)];
    assert_eq!((record.run.clone(), record.short), (None, false));
    assert_eq!(
        assignment_of(&app, worker).map(|assignment| assignment.run),
        Some(WorkerRunType::Idle)
    );
    assert!(
        app.world().get::<ShipHelmOrder>(worker).is_none(),
        "the run's order is cancelled"
    );
}

fn record_short(run: AbstractRun) -> WorkerRecord {
    WorkerRecord {
        short: true,
        ..record(run)
    }
}

/// Job Idle on a frozen worker yields its run in flight into the frozen
/// station at once and ends its timetable: the frozen station pays no fee
/// for it after.
#[test]
fn job_idle_on_a_frozen_worker_yields_its_run_and_pays_no_fee_after() {
    let frozen_station = other_station_id(7);
    let mut app = ledger_app(120.0);
    app.insert_resource(frozen_cell(
        &frozen_station,
        1_000,
        &[(
            worker_id(0),
            StationAssignment {
                station: frozen_station.clone(),
                run: mine_at(0),
            },
        )],
    ));
    {
        let mut ledgers = app.world_mut().resource_mut::<StationLedgers>();
        ledgers.open(
            frozen_station.clone(),
            StationLedger::open(0.0, BTreeMap::new()),
        );
        ledgers
            .get_mut(&frozen_station)
            .unwrap()
            .workers
            .insert(worker_id(0), record(miner_run(10)));
    }

    send(
        &mut app,
        [
            // The settle starts the run at 60 s; the Job yields it at once.
            StationLedgerCommand::Job {
                station: frozen_station.clone(),
                worker: worker_id(0),
                run: WorkerRunType::Idle,
            },
        ],
    );
    assert_eq!(
        frozen_hold_and_credits(&app, &frozen_station),
        (10, 1_000 - FEE),
        "the run in flight yields its load; it paid its fee once, at its start"
    );
    let record = &books(&app, &frozen_station).workers[&worker_id(0)];
    assert_eq!((record.run.clone(), record.busy_until), (None, None));
    assert_eq!(
        frozen_assignment_of(&app, &worker_id(0)).map(|assignment| assignment.run),
        Some(WorkerRunType::Idle)
    );

    app.world_mut().resource_mut::<WorldClock>().play_seconds = 3_600.0;
    send(
        &mut app,
        [StationLedgerCommand::Settle {
            station: frozen_station.clone(),
        }],
    );
    assert_eq!(
        frozen_hold_and_credits(&app, &frozen_station),
        (10, 1_000 - FEE),
        "an Idle worker runs nothing and pays nothing"
    );
}

/// Move takes a worker's record to another owned station's books, free,
/// with its Repeat and fee and no run started, and fits its run there from
/// the new station alone: a trade stays a trade, a patrol is refitted round
/// the new station, a miner cuts at the new station's own rock or turns
/// Idle. An unknown station or its own station is refused.
#[test]
fn move_puts_a_worker_on_another_station_s_books_with_its_run_fitted_there() {
    let (home, there, bare) = (station_id(), other_station_id(1), other_station_id(2));
    let mut app = ledger_app(0.0);
    let home_entity = spawn_owned_station(&mut app, home.clone(), 500);
    spawn_owned_station(&mut app, there.clone(), 500);
    let bare_entity = spawn_owned_station(&mut app, bare.clone(), 500);
    let patrol_run = WorkerRunType::Patrol;
    let trader = spawn_worker(&mut app, worker_id(0), home.clone(), WorkerRunType::Trade);
    let patrol = spawn_worker(&mut app, worker_id(1), home.clone(), patrol_run);
    let miner = spawn_worker(&mut app, worker_id(2), home.clone(), mine_at(0));
    let lone = spawn_worker(&mut app, worker_id(3), home.clone(), mine_at(0));
    // `there` has a rock of its own in reach, `bare` none: no other miner
    // works for either.
    let far = Meters3::new(crate::clusters::STATION_ROCK_REACH.get() * 3.0, 0.0, 0.0);
    app.world_mut()
        .entity_mut(bare_entity)
        .insert(GlobalTransform::from_translation(far.to_engine()));
    app.world_mut().spawn((
        GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "rock", 5),
        AsteroidMarker,
        AsteroidKind(nova_scenario::prelude::KIND_METAL.into()),
        GlobalTransform::from_translation(Meters3::new(2_000.0, 0.0, 0.0).to_engine()),
    ));
    app.update();
    {
        let mut ledgers = app.world_mut().resource_mut::<StationLedgers>();
        let record = ledgers
            .get_mut(&home)
            .and_then(|ledger| ledger.workers.get_mut(&worker_id(0)))
            .unwrap();
        *record = WorkerRecord {
            repeat: false,
            ran: true,
            ..record_short(miner_run(10))
        };
    }
    let move_to = |worker: u32, to: &GeneratedBodyId| StationLedgerCommand::Move {
        station: home.clone(),
        worker: worker_id(worker),
        to: to.clone(),
    };

    send(
        &mut app,
        [
            // Refused: no such station; its own station.
            move_to(0, &other_station_id(9)),
            move_to(0, &home),
            move_to(0, &there),
            move_to(1, &there),
            move_to(2, &there),
            move_to(3, &bare),
        ],
    );

    assert!(books(&app, &home).workers.is_empty());
    let moved = books(&app, &there).workers;
    assert_eq!(
        moved[&worker_id(0)],
        WorkerRecord {
            repeat: false,
            fee_cr: FEE,
            due: true,
            ..WorkerRecord::new()
        },
        "the record keeps its Repeat and fee and starts no run: its next starts at the gate"
    );
    assert!(
        moved[&worker_id(1)].refit_patrol,
        "the patrol flies a loop fitted round its new station"
    );
    assert!(
        !books(&app, &bare).workers[&worker_id(3)].due,
        "an Idle worker starts nothing"
    );
    assert!(books(&app, &bare).workers.contains_key(&worker_id(3)));
    let fitted = |worker: Entity| assignment_of(&app, worker).unwrap();
    assert_eq!(
        fitted(trader),
        StationAssignment {
            station: there.clone(),
            run: WorkerRunType::Trade
        }
    );
    assert_eq!(fitted(patrol).run, WorkerRunType::Patrol);
    assert_eq!(fitted(miner).run, mine_at(5), "the new station's own rock");
    assert_eq!(
        fitted(lone),
        StationAssignment {
            station: bare,
            run: WorkerRunType::Idle
        },
        "no rock in reach there: it turns Idle"
    );
    assert_eq!(
        app.world().get::<ShipCredits>(home_entity).unwrap().0,
        500,
        "a move is free"
    );
}

/// Move of a frozen worker of a frozen station yields its run in flight
/// into the old station and moves the worker on the books: its frozen
/// record names the new station.
#[test]
fn move_of_a_frozen_worker_yields_its_run_home_and_moves_it_on_the_books() {
    let frozen_station = other_station_id(7);
    let mut app = ledger_app(120.0);
    spawn_owned_station(&mut app, station_id(), 0);
    app.insert_resource(frozen_cell(
        &frozen_station,
        1_000,
        &[(
            worker_id(0),
            StationAssignment {
                station: frozen_station.clone(),
                run: WorkerRunType::Trade,
            },
        )],
    ));
    app.update();
    {
        let mut ledgers = app.world_mut().resource_mut::<StationLedgers>();
        ledgers.open(
            frozen_station.clone(),
            StationLedger::open(0.0, BTreeMap::new()),
        );
        ledgers
            .get_mut(&frozen_station)
            .unwrap()
            .workers
            .insert(worker_id(0), record(miner_run(10)));
    }

    send(
        &mut app,
        [StationLedgerCommand::Move {
            station: frozen_station.clone(),
            worker: worker_id(0),
            to: station_id(),
        }],
    );

    assert_eq!(
        frozen_hold_and_credits(&app, &frozen_station),
        (10, 1_000 - FEE),
        "the run in flight yields into the old station"
    );
    assert!(books(&app, &frozen_station).workers.is_empty());
    assert_eq!(
        books(&app, &station_id()).workers[&worker_id(0)].busy_until,
        None
    );
    assert_eq!(
        frozen_assignment_of(&app, &worker_id(0)),
        Some(StationAssignment {
            station: station_id(),
            run: WorkerRunType::Trade,
        })
    );
}

/// Release takes a live worker off its station's books into the player's
/// fleet as the player's own ship, on the first free side. A full fleet,
/// a frozen worker and an unknown station are refused.
#[test]
fn release_takes_a_live_worker_into_the_fleet_on_its_free_side() {
    let frozen_station = other_station_id(7);
    let mut app = ledger_app(0.0);
    spawn_owned_station(&mut app, station_id(), 0);
    let worker = spawn_worker(&mut app, worker_id(0), station_id(), WorkerRunType::Trade);
    let second = spawn_worker(&mut app, worker_id(1), station_id(), WorkerRunType::Trade);
    let player = app
        .world_mut()
        .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker, ShipCredits(0)))
        .id();
    app.world_mut().spawn((
        PlayerFleetMarker,
        AIFollow {
            leader: player,
            side: FLEET_SIDES[0],
        },
    ));
    app.insert_resource(frozen_cell(
        &frozen_station,
        0,
        &[(
            worker_id(2),
            StationAssignment {
                station: frozen_station.clone(),
                run: WorkerRunType::Trade,
            },
        )],
    ));
    app.update();
    {
        let mut ledgers = app.world_mut().resource_mut::<StationLedgers>();
        ledgers.open(
            frozen_station.clone(),
            StationLedger::open(0.0, BTreeMap::new()),
        );
        ledgers.enlist(&frozen_station, worker_id(2));
    }
    let release = |station: GeneratedBodyId, worker: u32| StationLedgerCommand::Release {
        station,
        worker: worker_id(worker),
    };

    send(
        &mut app,
        [
            release(station_id(), 0),
            // Refused: the first release took the last side.
            release(station_id(), 1),
            release(frozen_station.clone(), 2),
            release(other_station_id(9), 0),
        ],
    );

    let body = app.world().entity(worker);
    assert!(body.contains::<PlayerFleetMarker>() && body.contains::<OwnedShipMarker>());
    assert!(!body.contains::<StationAssignment>());
    assert_eq!(body.get::<Allegiance>(), Some(&Allegiance::Player));
    assert_eq!(
        body.get::<AIFollow>()
            .map(|follow| (follow.leader, follow.side)),
        Some((player, FLEET_SIDES[1]))
    );
    let home = books(&app, &station_id());
    assert_eq!(
        home.workers.keys().cloned().collect::<Vec<_>>(),
        vec![worker_id(1)]
    );
    assert!(
        assignment_of(&app, second).is_some(),
        "the full fleet refused it"
    );
    assert!(books(&app, &frozen_station)
        .workers
        .contains_key(&worker_id(2)));
    assert!(frozen_assignment_of(&app, &worker_id(2)).is_some());
}
