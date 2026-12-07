use std::sync::LazyLock;

use nova_events::prelude::{OnDestroyedEventInfo, SectorCoord};
use nova_gameplay::{
    prelude::{
        CivilizationId, ClusterType, CraftSiteType, CraftTierType, ItemRoleType, JobOfferRule,
        PriceClamp, PriceFactor, ResearchEffectType, ResearchGenerationType, ResearchNodeDesign,
        RestockRule, ScarcityRule, WorkerRunType,
    },
    test_support::test_items,
};

use super::*;

const FEE: u32 = 100;

/// An empty research tree: a ledger test with no queue reads no node.
static NO_TREE: LazyLock<GameResearchTree> = LazyLock::new(GameResearchTree::default);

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
        site: CraftSiteType::Ship { station_fee_cr: 2 },
        tier: CraftTierType::T1,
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
        tree: &NO_TREE,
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
        SettleResearch {
            own: &StationResearch::default(),
            player: &mut PlayerResearch::default(),
            site: false,
        },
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
        tree: &NO_TREE,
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
        SettleResearch {
            own: &StationResearch::default(),
            player: &mut PlayerResearch::default(),
            site: false,
        },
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
        tree: &NO_TREE,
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
        SettleResearch {
            own: &StationResearch::default(),
            player: &mut PlayerResearch::default(),
            site: false,
        },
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
        SettleResearch {
            own: &StationResearch::default(),
            player: &mut PlayerResearch::default(),
            site: false,
        },
        660.0,
        world,
        SettleModeType::Live,
    );
    assert_eq!(report.batches, 0, "one 60 s step is short of a 90 s batch");
    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        SettleResearch {
            own: &StationResearch::default(),
            player: &mut PlayerResearch::default(),
            site: false,
        },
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
        site: CraftSiteType::Ship { station_fee_cr: 2 },
        tier: CraftTierType::T1,
    };
    let recipes = GameRecipes::new([rounds_recipe(), stone_rounds.clone()]);
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &NO_TREE,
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
        SettleResearch {
            own: &StationResearch::default(),
            player: &mut PlayerResearch::default(),
            site: false,
        },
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
        ledger.slot_progress(
            1,
            (&station, &BTreeSet::new(), &BTreeMap::new()),
            180.0,
            (&recipes, &items, &NO_TREE)
        ),
        0.0,
        "a blocked slot shows no progress"
    );
}

/// A ledger opens with one free slot; each bought slot costs the next price
/// from the player's balance, a short balance buys nothing, past the list
/// each slot adds the list's last step, and a price past `u32` refuses.
#[test]
fn a_station_buys_slots_at_rising_prices_past_the_list_until_the_price_leaves_u32() {
    let rule = rule();
    let mut ledger = StationLedger::open(0.0, BTreeMap::new());
    assert_eq!(ledger.slots, vec![ProductionSlot::default()]);

    let mut balance = 9_999;
    assert!(buy_slot(&mut ledger, &mut balance, &rule, 10_000).is_err());
    assert_eq!(
        (ledger.slots.len(), balance),
        (1, 9_999),
        "short buys nothing"
    );

    balance = 140_000;
    assert!(buy_slot(&mut ledger, &mut balance, &rule, 9_000).is_err());
    assert_eq!(
        (ledger.slots.len(), balance),
        (1, 140_000),
        "a price other than the agreed one buys nothing"
    );
    for price in [10_000, 15_000, 25_000, 35_000, 45_000] {
        assert_eq!(buy_slot(&mut ledger, &mut balance, &rule, price), Ok(price));
    }
    assert_eq!((ledger.slots.len(), balance), (6, 10_000));
    assert_eq!(rule.next_slot_price_cr(ledger.slots.len()), Some(55_000));

    let top = StationEconomyRule {
        slot_prices_cr: vec![u32::MAX - 1, u32::MAX],
        ..rule
    };
    let mut balance = u32::MAX;
    let mut ledger = StationLedger::open(0.0, BTreeMap::new());
    ledger.slots = vec![ProductionSlot::default(); 3];
    assert_eq!(top.next_slot_price_cr(ledger.slots.len()), None);
    assert!(
        buy_slot(&mut ledger, &mut balance, &top, u32::MAX).is_err(),
        "a price past u32 refuses and never wraps"
    );
    assert_eq!((ledger.slots.len(), balance), (3, u32::MAX));
}

#[test]
fn a_live_settle_starts_no_run_and_settles_to_the_exact_play_second() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &NO_TREE,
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
        SettleResearch {
            own: &StationResearch::default(),
            player: &mut PlayerResearch::default(),
            site: false,
        },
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
            (station_hold, &BTreeSet::new(), &BTreeMap::new()),
            now,
            (
                app.world().resource::<GameRecipes>(),
                app.world().resource::<GameItems>(),
                &NO_TREE,
            ),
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
        tree: &NO_TREE,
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
        SettleResearch {
            own: &StationResearch::default(),
            player: &mut PlayerResearch::default(),
            site: false,
        },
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
            SettleResearch {
                own: &StationResearch::default(),
                player: &mut PlayerResearch::default(),
                site: false,
            },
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
        SettleResearch {
            own: &StationResearch::default(),
            player: &mut PlayerResearch::default(),
            site: false,
        },
        99.0,
        SettleWorld {
            items: &items,
            recipes: &recipes,
            tree: &NO_TREE,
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
        tree: &NO_TREE,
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
        SettleResearch {
            own: &StationResearch::default(),
            player: &mut PlayerResearch::default(),
            site: false,
        },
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
        tree: &NO_TREE,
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
        SettleResearch {
            own: &StationResearch::default(),
            player: &mut PlayerResearch::default(),
            site: false,
        },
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
        tree: &NO_TREE,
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
        SettleResearch {
            own: &StationResearch::default(),
            player: &mut PlayerResearch::default(),
            site: false,
        },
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
            StationResearch::default(),
            StationAdvancement(0.0),
            StationStorage::new(0),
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
                controlled: false,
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
            StationResearch::default(),
            StationAdvancement(0.0),
            StationStorage::new(0),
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

/// The player's ship: the leader of the fleet and the balance a homed
/// hire's shift is paid from.
fn spawn_player(app: &mut App, credits: u32) -> Entity {
    app.world_mut()
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            ShipCredits(credits),
            ShipInventoryReports::default(),
        ))
        .id()
}

/// A hire of `fee_cr` per 60 s shift to `ends_at`.
fn contract(fee_cr: u32, ends_at: f64, repeat: bool) -> HireContract {
    HireContract {
        fee_cr,
        shift_seconds: 60.0,
        ends_at,
        repeat,
    }
}

/// The station `index` a hire was hired from, on its Trade run.
fn hired_from(index: u32) -> StationAssignment {
    StationAssignment {
        station: GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "civ_station", index),
        run: WorkerRunType::Trade,
    }
}

/// Spawn a live fleet ship `id` on `side` of `leader`: the player's own
/// with no `hire`, else hired under its contract from its station, at
/// that station's market.
fn spawn_fleet_ship(
    app: &mut App,
    id: GeneratedBodyId,
    (leader, side): (Entity, Vec3),
    hire: Option<HireContract>,
) -> Entity {
    let mut ship = app.world_mut().spawn((
        id,
        PlayerFleetMarker,
        AISpaceshipMarker,
        AIFollow { leader, side },
        Allegiance::Player,
    ));
    match hire {
        Some(contract) => ship.insert((contract, hired_from(1), market(&[]))),
        None => ship.insert(OwnedShipMarker),
    };
    ship.id()
}

/// Assign homes a fleet ship at an owned station on Idle with Repeat on and
/// no fee: the run its Job picks pays at the gate. The player's own ship
/// takes a plain record; a hire takes its contract, the station it was
/// hired from and its market onto its record, off the ship. A ship of no
/// fleet is refused.
#[test]
fn assign_homes_a_fleet_ship_on_idle_for_free_and_a_hire_keeps_its_terms_on_the_books() {
    let mut app = ledger_app(0.0);
    let station = spawn_owned_station(&mut app, station_id(), 100);
    let player = spawn_player(&mut app, 0);
    let own = spawn_fleet_ship(&mut app, worker_id(5), (player, FLEET_SIDES[0]), None);
    let terms = contract(40, 60.0, true);
    let hire = spawn_fleet_ship(
        &mut app,
        worker_id(6),
        (player, FLEET_SIDES[1]),
        Some(terms),
    );
    let stranger = app
        .world_mut()
        .spawn((worker_id(7), AISpaceshipMarker, OwnedShipMarker))
        .id();
    app.update();
    let assign = |ship| StationLedgerCommand::Assign {
        station: station_id(),
        ship,
    };

    send(&mut app, [assign(own), assign(hire), assign(stranger)]);

    assert_eq!(app.world().get::<ShipCredits>(station).unwrap().0, 100);
    let ledger = books(&app, &station_id());
    assert_eq!(ledger.workers[&worker_id(5)], WorkerRecord::new());
    assert_eq!(
        ledger.workers[&worker_id(6)],
        WorkerRecord {
            hire: Some(WorkerHire {
                contract: terms,
                from: hired_from(1),
                market: Some(market(&[])),
            }),
            ..WorkerRecord::new()
        }
    );
    assert!(!ledger.workers.contains_key(&worker_id(7)));
    for ship in [own, hire] {
        let body = app.world().entity(ship);
        assert!(!body.contains::<PlayerFleetMarker>() && !body.contains::<AIFollow>());
        assert!(!body.contains::<OwnedShipMarker>() && !body.contains::<HireContract>());
        assert!(!body.contains::<TraderMarket>());
        assert_eq!(
            body.get::<StationAssignment>(),
            Some(&StationAssignment {
                station: station_id(),
                run: WorkerRunType::Idle,
            })
        );
    }
}

/// Release of a homed hire takes it back into the fleet under its contract,
/// with the station and market it was hired from, and not as the player's
/// own ship.
#[test]
fn release_takes_a_homed_hire_back_into_the_fleet_under_its_contract() {
    let mut app = ledger_app(0.0);
    spawn_owned_station(&mut app, station_id(), 0);
    let player = spawn_player(&mut app, 0);
    let terms = contract(40, 60.0, false);
    let hire = spawn_fleet_ship(
        &mut app,
        worker_id(6),
        (player, FLEET_SIDES[0]),
        Some(terms),
    );
    app.update();
    send(
        &mut app,
        [StationLedgerCommand::Assign {
            station: station_id(),
            ship: hire,
        }],
    );

    send(
        &mut app,
        [StationLedgerCommand::Release {
            station: station_id(),
            worker: worker_id(6),
        }],
    );

    assert!(books(&app, &station_id()).workers.is_empty());
    let body = app.world().entity(hire);
    assert!(body.contains::<PlayerFleetMarker>() && !body.contains::<OwnedShipMarker>());
    assert_eq!(body.get::<HireContract>(), Some(&terms));
    assert_eq!(body.get::<StationAssignment>(), Some(&hired_from(1)));
    assert_eq!(body.get::<TraderMarket>(), Some(&market(&[])));
    assert_eq!(
        body.get::<AIFollow>().map(|follow| follow.leader),
        Some(player)
    );
}

/// A homed hire's wage clock runs on: with Repeat on and the player's
/// balance covering the fee, the next shift is paid from it; a shift the
/// balance cannot pay ends the hire, and the worker goes back to the
/// station it was hired from, on its run, at its market.
#[test]
fn a_homed_hire_pays_each_shift_from_the_player_and_goes_back_when_it_ends() {
    let mut app = ledger_app(0.0);
    spawn_owned_station(&mut app, station_id(), 0);
    let player = spawn_player(&mut app, 50);
    let hire = spawn_fleet_ship(
        &mut app,
        worker_id(6),
        (player, FLEET_SIDES[0]),
        Some(contract(40, 60.0, true)),
    );
    app.update();
    send(
        &mut app,
        [StationLedgerCommand::Assign {
            station: station_id(),
            ship: hire,
        }],
    );
    let ends_at = |app: &App| {
        books(app, &station_id())
            .workers
            .get(&worker_id(6))
            .and_then(|record| record.hire.as_ref())
            .map(|hire| hire.contract.ends_at)
    };

    app.world_mut().resource_mut::<WorldClock>().play_seconds = 59.0;
    app.update();
    assert_eq!(ends_at(&app), Some(60.0), "a shift runs to its end");

    app.world_mut().resource_mut::<WorldClock>().play_seconds = 61.0;
    app.update();
    assert_eq!(app.world().get::<ShipCredits>(player).unwrap().0, 10);
    assert_eq!(ends_at(&app), Some(121.0), "Repeat paid the next shift");
    assert!(app
        .world()
        .get::<ShipInventoryReports>(player)
        .unwrap()
        .0
        .iter()
        .any(|report| matches!(
            report,
            ShipInventoryReport::EscortHired { price_cr: 40, .. }
        )));

    app.world_mut().resource_mut::<WorldClock>().play_seconds = 122.0;
    app.update();
    app.update();
    assert_eq!(app.world().get::<ShipCredits>(player).unwrap().0, 10);
    assert!(books(&app, &station_id()).workers.is_empty());
    assert_eq!(assignment_of(&app, hire), Some(hired_from(1)));
    assert_eq!(app.world().get::<TraderMarket>(hire), Some(&market(&[])));
    assert!(!app.world().entity(hire).contains::<PlayerFleetMarker>());
}

/// Hire Repeat turns a homed hire's renewal on or off; Dismiss of a frozen
/// homed hire ends it in its record: the frozen ship works for the station
/// it was hired from again, at its market. A worker with no hire is
/// refused.
#[test]
fn hire_orders_change_a_homed_hire_and_dismiss_sends_a_frozen_one_back() {
    let frozen_station = other_station_id(7);
    let mut app = ledger_app(0.0);
    spawn_owned_station(&mut app, station_id(), 0);
    spawn_worker(&mut app, worker_id(0), station_id(), WorkerRunType::Idle);
    app.insert_resource(frozen_cell(
        &frozen_station,
        0,
        &[(
            worker_id(2),
            StationAssignment {
                station: frozen_station.clone(),
                run: WorkerRunType::Idle,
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
        ledgers
            .get_mut(&frozen_station)
            .and_then(|ledger| ledger.workers.get_mut(&worker_id(2)))
            .expect("enlisted")
            .hire = Some(WorkerHire {
            contract: contract(40, 600.0, true),
            from: hired_from(3),
            market: Some(market(&[])),
        });
    }
    let order = |station: &GeneratedBodyId, worker: u32, order| StationLedgerCommand::Hire {
        station: station.clone(),
        worker: worker_id(worker),
        order,
    };

    send(
        &mut app,
        [
            order(&frozen_station, 2, HireOrderType::Repeat(false)),
            order(&station_id(), 0, HireOrderType::Dismiss),
        ],
    );
    let record = &books(&app, &frozen_station).workers[&worker_id(2)];
    assert!(!record.hire.as_ref().unwrap().contract.repeat);
    assert!(books(&app, &station_id())
        .workers
        .contains_key(&worker_id(0)));

    send(
        &mut app,
        [order(&frozen_station, 2, HireOrderType::Dismiss)],
    );

    assert!(books(&app, &frozen_station).workers.is_empty());
    assert_eq!(
        frozen_assignment_of(&app, &worker_id(2)),
        Some(hired_from(3))
    );
    let market_of = app
        .world()
        .resource::<FrozenSectors>()
        .ship(&worker_id(2).to_string())
        .and_then(|(_, ship)| ship.market().cloned());
    assert_eq!(market_of, Some(market(&[])));
}

/// A station's miner cuts at the nearest ore-bearing rock in reach, first
/// by id on a tie; a station with no rock in reach has no site.
#[test]
fn a_miner_s_site_is_the_station_s_nearest_rock_in_reach() {
    let rock = |index: u32| GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "rock", index);
    let at = |x: f32| Meters3::new(x, 0.0, 0.0);
    let stone = ItemDesignId::from(ItemRoleType::StoneOre);
    let reach = crate::clusters::STATION_ROCK_REACH.get();
    let rocks = [
        (rock(3), at(-2_000.0), stone.clone()),
        (rock(1), at(900.0), stone.clone()),
        (rock(2), at(-900.0), stone.clone()),
    ];
    let nearest = MineOreType::Nearest;
    assert_eq!(mine_site(at(0.0), rocks.clone(), &nearest), Some(rock(1)));
    assert_eq!(
        mine_site(at(-1_500.0), rocks, &nearest),
        Some(rock(3)),
        "the nearest wins"
    );
    assert_eq!(
        mine_site(at(0.0), [(rock(4), at(reach + 1.0), stone)], &nearest),
        None,
        "a rock out of reach is no site"
    );
}

/// A miner set to one ore cuts at the nearest rock of that ore in reach,
/// past nearer rocks of other ores; Nearest takes the nearest of any ore;
/// with no rock of the ore in reach there is no site, so the miner idles
/// rather than take another ore.
#[test]
fn a_miner_set_to_an_ore_cuts_only_its_nearest_rock_of_that_ore() {
    let rock = |index: u32| GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "rock", index);
    let at = |x: f32| Meters3::new(x, 0.0, 0.0);
    let (stone, iron, ice) = (
        ItemDesignId::from(ItemRoleType::StoneOre),
        ItemDesignId::from(ItemRoleType::IronOre),
        ItemDesignId::from(ItemRoleType::WaterIce),
    );
    let reach = crate::clusters::STATION_ROCK_REACH.get();
    let rocks = [
        (rock(1), at(500.0), stone.clone()),
        (rock(2), at(3_000.0), iron.clone()),
        (rock(3), at(-1_200.0), iron.clone()),
        (rock(4), at(reach + 1.0), ice.clone()),
    ];
    let iron_ore = MineOreType::Ore(iron.clone());
    assert_eq!(
        mine_site(at(0.0), rocks.clone(), &MineOreType::Nearest),
        Some(rock(1))
    );
    assert_eq!(mine_site(at(0.0), rocks.clone(), &iron_ore), Some(rock(3)));
    assert_eq!(
        mine_site(at(0.0), rocks.clone(), &MineOreType::Ore(ice.clone())),
        None,
        "ice only out of reach: no site"
    );
    // The iron is cut out: no other ore stands in for it.
    let left = rocks
        .iter()
        .filter(|(_, _, ore)| *ore != iron)
        .cloned()
        .collect::<Vec<_>>();
    assert_eq!(mine_site(at(0.0), left, &iron_ore), None);
    assert_eq!(
        ores_in_reach(at(0.0), rocks)
            .into_iter()
            .collect::<Vec<_>>(),
        {
            let mut ores = vec![stone, iron];
            ores.sort();
            ores
        },
        "the ice out of reach is no ore of the station"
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
            StationResearch::default(),
            StationAdvancement(0.0),
            StationStorage::new(0),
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

/// Disclosed fixture state: the books of `station` keep `ore` for
/// `worker`, as a Ships pane Ore pick leaves them.
fn keep_ore(app: &mut App, station: &GeneratedBodyId, worker: &GeneratedBodyId, ore: MineOreType) {
    app.world_mut()
        .resource_mut::<StationLedgers>()
        .get_mut(station)
        .and_then(|ledger| ledger.workers.get_mut(worker))
        .unwrap_or_else(|| panic!("'{worker}' is on the books of '{station}'"))
        .ore = ore;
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
pub(crate) fn frozen_cell(
    station: &GeneratedBodyId,
    credits: u32,
    workers: &[(GeneratedBodyId, StationAssignment)],
) -> FrozenSectors {
    use nova_gameplay::prelude::{
        DamageMarks, StationAdvancement, StationKeptPort, StationResearch, StationServices,
        StationStorage,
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
        StationResearch::default(),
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

/// Move keeps a miner's ore where the new station has a rock of it in
/// reach, on that station's nearest rock of the ore; where none stands, the
/// miner turns Idle and takes no other ore.
#[test]
fn move_keeps_a_miner_s_ore_where_the_new_station_reaches_it_and_idles_it_elsewhere() {
    use nova_scenario::prelude::{KIND_METAL, KIND_ROCK};

    let (home, there, stony) = (station_id(), other_station_id(1), other_station_id(2));
    let mut app = ledger_app(0.0);
    spawn_owned_station(&mut app, home.clone(), 500);
    let there_entity = spawn_owned_station(&mut app, there.clone(), 500);
    let stony_entity = spawn_owned_station(&mut app, stony.clone(), 500);
    let reach = crate::clusters::STATION_ROCK_REACH.get();
    let place = |x: f32| GlobalTransform::from_translation(Meters3::new(x, 0.0, 0.0).to_engine());
    let rock = |index: u32| GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "rock", index);
    let (there_x, stony_x) = (reach * 3.0, reach * 6.0);
    app.world_mut()
        .entity_mut(there_entity)
        .insert(place(there_x));
    app.world_mut()
        .entity_mut(stony_entity)
        .insert(place(stony_x));
    for (index, kind, x) in [
        // HOME's iron, and THERE's stone nearer than its iron.
        (1, KIND_METAL, 2_000.0),
        (2, KIND_ROCK, there_x + 500.0),
        (3, KIND_METAL, there_x + 4_000.0),
        // STONY has stone only.
        (4, KIND_ROCK, stony_x + 500.0),
    ] {
        app.world_mut().spawn((
            rock(index),
            AsteroidMarker,
            AsteroidKind(kind.into()),
            place(x),
        ));
    }
    let on_iron = WorkerRunType::Mine { site: rock(1) };
    let kept = spawn_worker(&mut app, worker_id(0), home.clone(), on_iron.clone());
    let idled = spawn_worker(&mut app, worker_id(1), home.clone(), on_iron);
    app.update();
    for worker in [worker_id(0), worker_id(1)] {
        keep_ore(&mut app, &home, &worker, MineOreType::Ore(iron()));
    }

    send(
        &mut app,
        [there.clone(), stony.clone()]
            .into_iter()
            .enumerate()
            .map(|(worker, to)| StationLedgerCommand::Move {
                station: home.clone(),
                worker: worker_id(worker as u32),
                to,
            }),
    );

    assert_eq!(
        assignment_of(&app, kept).map(|assignment| assignment.run),
        Some(WorkerRunType::Mine { site: rock(3) }),
        "the new station's nearest iron, past its nearer stone"
    );
    assert_eq!(
        assignment_of(&app, idled).map(|assignment| assignment.run),
        Some(WorkerRunType::Idle),
        "no iron in reach there: it turns Idle, not onto the stone"
    );
    assert!(books(&app, &stony).workers.contains_key(&worker_id(1)));
    for (station, worker) in [(&there, worker_id(0)), (&stony, worker_id(1))] {
        assert_eq!(
            books(&app, station).workers[&worker].ore,
            MineOreType::Ore(iron()),
            "the record keeps its ore on the new books, Idle or not"
        );
    }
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

/// What a world save keeps of the ships a Ships pane Assignment or Job
/// moves: the books, the fleet as `freeze_fleet` writes it, each other
/// ship by its id as `freeze_ship` writes it, and the stations' balances.
#[derive(serde::Serialize, serde::Deserialize)]
struct SavedShips {
    ledgers: StationLedgers,
    fleet: Vec<nova_scenario::prelude::FleetEscort>,
    workers: Vec<(GeneratedBodyId, nova_scenario::prelude::FrozenShip)>,
    balances: Vec<(GeneratedBodyId, u32)>,
}

/// Spawn an AI-flown ship `id` a save can freeze: the scenario spawn's
/// bundle, a hold, its marks and RCS budget, and its scenario id and name.
fn spawn_saveable(app: &mut App, id: GeneratedBodyId) -> Entity {
    use nova_events::prelude::EntityId;
    use nova_gameplay::prelude::DamageMarks;
    use nova_scenario::prelude::{spaceship_scenario_object, SpaceshipConfig};
    use nova_ship::prelude::RcsBudget;

    app.world_mut()
        .spawn((
            spaceship_scenario_object(SpaceshipConfig::default()),
            hold(1_000_000, &[]),
            DamageMarks::default(),
            RcsBudget::default(),
            EntityId(id.to_string()),
            Name::new(id.to_string()),
            id,
            Transform::IDENTITY,
            AISpaceshipMarker,
        ))
        .id()
}

/// The save of `app` as RON.
fn save_ships(app: &mut App) -> String {
    use nova_scenario::prelude::{freeze_fleet, freeze_ship};

    let world = app.world_mut();
    let fleet = freeze_fleet(world).expect("the fleet is settled");
    let mut workers: Vec<(GeneratedBodyId, nova_scenario::prelude::FrozenShip)> = world
        .query_filtered::<(Entity, &GeneratedBodyId), (
            With<StationAssignment>,
            Without<PlayerFleetMarker>,
            Without<StationMarker>,
        )>()
        .iter(world)
        .map(|(entity, id)| (entity, id.clone()))
        .collect::<Vec<_>>()
        .into_iter()
        .map(|(entity, id)| (id, freeze_ship(world, entity).expect("a worker is settled")))
        .collect();
    workers.sort_by(|a, b| a.0.cmp(&b.0));
    let mut balances: Vec<(GeneratedBodyId, u32)> = world
        .query_filtered::<(&GeneratedBodyId, &ShipCredits), With<StationMarker>>()
        .iter(world)
        .map(|(id, credits)| (id.clone(), credits.0))
        .collect();
    balances.sort();
    ron::to_string(&SavedShips {
        ledgers: world.resource::<StationLedgers>().clone(),
        fleet,
        workers,
        balances,
    })
    .expect("the ships serialize")
}

/// A new app at `now` with `saved` loaded: the owned stations, the player
/// ship with `credits`, the books, the fleet and each other ship as the
/// save wrote them.
fn load_ships(saved: &str, now: f64, credits: u32) -> (App, Entity) {
    use nova_events::prelude::EntityId;
    use nova_scenario::prelude::{thaw_fleet_escort, thaw_ship};

    let saved: SavedShips = ron::from_str(saved).expect("the save reads back");
    let mut app = ledger_app(now);
    for (id, balance) in saved.balances {
        spawn_owned_station(&mut app, id, balance);
    }
    let player = spawn_player(&mut app, credits);
    app.update();
    app.insert_resource(saved.ledgers);
    // The bare app runs no section spawn (`insert_spaceship_sections`), which
    // puts the record's hold, RCS magazine and side back on a thawed ship and
    // marks an AI-flown one; this stands in for it.
    let hull = |ship: &nova_scenario::prelude::FrozenShip| {
        (
            ship.inventory().clone(),
            nova_ship::prelude::RcsBudget {
                spent: ship.rcs_spent(),
                idle: ship.rcs_idle(),
                ..default()
            },
            AISpaceshipMarker,
            ship.allegiance().expect("every test ship froze on a side"),
        )
    };
    let mut hulls = Vec::new();
    let world = app.world_mut();
    for escort in saved.fleet {
        hulls.push((
            escort.id.0.parse::<GeneratedBodyId>().unwrap(),
            hull(&escort.ship),
        ));
        thaw_fleet_escort(&mut world.commands(), escort, player);
    }
    for (id, ship) in saved.workers {
        hulls.push((id.clone(), hull(&ship)));
        let mut commands = world.commands();
        let mut entity = commands.spawn((
            EntityId(id.to_string()),
            Name::new(id.to_string()),
            id,
            Transform::IDENTITY,
        ));
        thaw_ship(&mut entity, ship);
    }
    world.flush();
    for (id, hull) in hulls {
        let ship = ship_of(&mut app, &id);
        app.world_mut().entity_mut(ship).insert(hull);
    }
    app.update();
    (app, player)
}

/// Save `app`, load the save into a new app, check the load's books and
/// ships read as the save's and that it saves to the same text, and go on
/// in the loaded app.
fn round_trip(app: &mut App, credits: u32) -> (App, Entity) {
    let saved = save_ships(app);
    let now = app.world().resource::<WorldClock>().play_seconds;
    let (mut loaded, player) = load_ships(&saved, now, credits);
    assert_eq!(
        loaded.world().resource::<StationLedgers>(),
        app.world().resource::<StationLedgers>(),
        "the load holds the books as saved"
    );
    assert_eq!(
        save_ships(&mut loaded),
        saved,
        "the load saves as it loaded"
    );
    (loaded, player)
}

/// The live ship `id`.
fn ship_of(app: &mut App, id: &GeneratedBodyId) -> Entity {
    let world = app.world_mut();
    world
        .query::<(Entity, &GeneratedBodyId)>()
        .iter(world)
        .find(|(_, each)| *each == id)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("'{id}' is live"))
}

/// Every Ships pane Assignment and Job change saves and loads exactly: a
/// station ship to Follow, Follow back to a station, a hire homed at a
/// station with its wage clock, a station to another, a Job change, an Ore
/// pick, and Idle after it, which keeps the picked ore on the books.
/// Each load then takes the next change.
#[test]
fn every_assignment_and_job_change_saves_and_loads_exactly() {
    use nova_scenario::prelude::KIND_METAL;

    let other = other_station_id(1);
    let mut app = ledger_app(0.0);
    spawn_owned_station(&mut app, station_id(), 0);
    spawn_owned_station(&mut app, other.clone(), 0);
    let player = spawn_player(&mut app, 500);
    let worker = spawn_saveable(&mut app, worker_id(0));
    app.world_mut()
        .entity_mut(worker)
        .insert(StationAssignment {
            station: station_id(),
            run: WorkerRunType::Trade,
        });
    let hire = spawn_saveable(&mut app, worker_id(6));
    let terms = contract(40, 60.0, true);
    app.world_mut().entity_mut(hire).insert((
        PlayerFleetMarker,
        AIFollow {
            leader: player,
            side: FLEET_SIDES[0],
        },
        terms,
        hired_from(1),
        market(&[]),
        Allegiance::Player,
    ));
    app.update();
    assert!(books(&app, &station_id())
        .workers
        .contains_key(&worker_id(0)));

    // Station -> Follow.
    send(
        &mut app,
        [StationLedgerCommand::Release {
            station: station_id(),
            worker: worker_id(0),
        }],
    );
    let (mut app, player) = round_trip(&mut app, 500);
    let worker = ship_of(&mut app, &worker_id(0));
    let body = app.world().entity(worker);
    assert!(body.contains::<PlayerFleetMarker>() && body.contains::<OwnedShipMarker>());
    assert_eq!(
        body.get::<AIFollow>().map(|follow| follow.leader),
        Some(player)
    );

    // Follow -> station, the player's own ship and a hire.
    let hire = ship_of(&mut app, &worker_id(6));
    send(
        &mut app,
        [
            StationLedgerCommand::Assign {
                station: station_id(),
                ship: worker,
            },
            StationLedgerCommand::Assign {
                station: other.clone(),
                ship: hire,
            },
        ],
    );
    let (mut app, _) = round_trip(&mut app, 500);
    let hire = ship_of(&mut app, &worker_id(6));
    assert_eq!(
        books(&app, &other).workers[&worker_id(6)].hire,
        Some(WorkerHire {
            contract: terms,
            from: hired_from(1),
            market: Some(market(&[])),
        })
    );
    assert!(!app.world().entity(hire).contains::<HireContract>());

    // Station -> station.
    send(
        &mut app,
        [StationLedgerCommand::Move {
            station: station_id(),
            worker: worker_id(0),
            to: other.clone(),
        }],
    );
    let (mut app, _) = round_trip(&mut app, 500);
    let worker = ship_of(&mut app, &worker_id(0));
    assert_eq!(
        assignment_of(&app, worker).map(|assignment| assignment.station),
        Some(other.clone())
    );

    // A Job change.
    send(
        &mut app,
        [StationLedgerCommand::Job {
            station: other.clone(),
            worker: worker_id(0),
            run: WorkerRunType::Patrol,
        }],
    );
    let (mut app, _) = round_trip(&mut app, 500);
    let worker = ship_of(&mut app, &worker_id(0));
    assert_eq!(
        assignment_of(&app, worker).map(|assignment| assignment.run),
        Some(WorkerRunType::Patrol)
    );

    // An Ore pick: Mine at the station's iron rock, the ore on the books.
    let iron_rock = GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "rock", 1);
    app.world_mut().spawn((
        iron_rock.clone(),
        AsteroidMarker,
        AsteroidKind(KIND_METAL.into()),
        GlobalTransform::from_translation(Meters3::new(2_000.0, 0.0, 0.0).to_engine()),
    ));
    send(
        &mut app,
        [StationLedgerCommand::Ore {
            station: other.clone(),
            worker: worker_id(0),
            ore: MineOreType::Ore(iron()),
        }],
    );
    let (mut app, _) = round_trip(&mut app, 500);
    let worker = ship_of(&mut app, &worker_id(0));
    assert_eq!(
        assignment_of(&app, worker).map(|assignment| assignment.run),
        Some(WorkerRunType::Mine { site: iron_rock })
    );
    assert_eq!(
        books(&app, &other).workers[&worker_id(0)].ore,
        MineOreType::Ore(iron())
    );

    // Idle after it: no run, and the books still keep the ore.
    send(
        &mut app,
        [StationLedgerCommand::Job {
            station: other.clone(),
            worker: worker_id(0),
            run: WorkerRunType::Idle,
        }],
    );
    let (mut app, player) = round_trip(&mut app, 500);
    let worker = ship_of(&mut app, &worker_id(0));
    assert_eq!(
        assignment_of(&app, worker).map(|assignment| assignment.run),
        Some(WorkerRunType::Idle)
    );
    assert_eq!(
        books(&app, &other).workers[&worker_id(0)].ore,
        MineOreType::Ore(iron()),
        "Idle keeps the picked ore, and the save keeps it"
    );

    // The loaded hire's wage clock runs on from the save.
    app.world_mut().resource_mut::<WorldClock>().play_seconds = 61.0;
    app.update();
    assert_eq!(app.world().get::<ShipCredits>(player).unwrap().0, 460);
    assert_eq!(
        books(&app, &other).workers[&worker_id(6)]
            .hire
            .as_ref()
            .map(|hire| hire.contract.ends_at),
        Some(121.0)
    );
}

/// A research node of [`research_tree`]: `units` units of `unit_secs`
/// seconds, each spending one Research pack.
fn research_node(
    id: &str,
    needs: &[&str],
    (units, unit_secs): (u32, f32),
    effects: Vec<ResearchEffectType>,
) -> ResearchNodeDesign {
    ResearchNodeDesign {
        id: ResearchNodeDesignId::from(id),
        name: id.to_string(),
        about: format!("{id} for tests."),
        tier: CraftTierType::T1,
        needs: needs
            .iter()
            .map(|need| ResearchNodeDesignId::from(*need))
            .collect(),
        units,
        unit_secs,
        packs: if needs.is_empty() {
            BTreeMap::new()
        } else {
            [(pack(), 1)].into()
        },
        effects,
        repeats: false,
        generation: ResearchGenerationType::Always { threshold: 0.0 },
    }
}

fn pack() -> ItemDesignId {
    ItemDesignId::from("ResearchPack")
}

/// The root; Torpedo bays, 3 units of 25 s, opens the `torpedo_bay`
/// section; Line speed I, 2 units of 20 s, takes 10 % off a station
/// recipe's time; T2 needs both.
fn research_tree() -> GameResearchTree {
    GameResearchTree::new([
        research_node(
            "t1_core",
            &[],
            (0, 0.0),
            vec![ResearchEffectType::ResearchTier(CraftTierType::T1)],
        ),
        research_node(
            "torpedo_bays",
            &["t1_core"],
            (3, 25.0),
            vec![ResearchEffectType::UnlockSection("torpedo_bay".into())],
        ),
        research_node(
            "line_speed_1",
            &["t1_core"],
            (2, 20.0),
            vec![ResearchEffectType::Bonus {
                stat: ResearchStatType::CraftTime,
                percent: -10,
            }],
        ),
        research_node(
            "t2",
            &["torpedo_bays", "line_speed_1"],
            (2, 30.0),
            vec![ResearchEffectType::ResearchTier(CraftTierType::T2)],
        ),
    ])
}

fn node(id: &str) -> ResearchNodeDesignId {
    ResearchNodeDesignId::from(id)
}

fn held(ids: &[&str]) -> StationResearch {
    StationResearch(ids.iter().map(|id| node(id)).collect())
}

/// The ledger app with [`research_tree`] and the player's research at its
/// root.
fn research_app() -> App {
    let mut app = ledger_app(0.0);
    app.insert_resource(research_tree());
    app.insert_resource(PlayerResearch::new(&research_tree(), &[]));
    app
}

/// A live owned station `id` of [`research_app`] holding `research` as its
/// own set, with `packs` Research packs, 10 iron and 10 stone ore.
fn research_station(app: &mut App, id: GeneratedBodyId, research: &[&str], packs: u32) -> Entity {
    let station = spawn_owned_station(app, id, 0);
    app.world_mut().entity_mut(station).insert((
        hold(1_000_000, &[(iron(), 10), (stone(), 10), (pack(), packs)]),
        held(research),
        StationBuilds(Vec::new()),
    ));
    station
}

fn yard_id() -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::new(2, 0, 0), "station", 0)
}

/// Step the play clock to `now` in quarter-second frames, exact in binary.
fn run_to(app: &mut App, now: f64) {
    let mut at = app.world().resource::<WorldClock>().play_seconds;
    while at < now {
        at = (at + 0.25).min(now);
        app.world_mut().resource_mut::<WorldClock>().play_seconds = at;
        app.update();
    }
}

fn research_cmd(id: &str) -> ResearchCommand {
    ResearchCommand::Research { node: node(id) }
}

fn send_research(app: &mut App, commands: impl IntoIterator<Item = ResearchCommand>) {
    for command in commands {
        app.world_mut().write_message(command);
    }
    app.update();
}

fn player(app: &App) -> PlayerResearch {
    app.world().resource::<PlayerResearch>().clone()
}

fn packs_at(app: &App, station: Entity) -> u32 {
    app.world()
        .get::<ShipInventory>(station)
        .unwrap()
        .count(&pack())
}

/// The player queues Torpedo bays with STATION as the site while its one
/// slot runs a recipe: each unit eats one of STATION's packs at its end,
/// the node joins the player's research at 75 s, and its section joins the
/// catalogue of every owned station on that frame. YARD, not the site,
/// pays nothing, and no station's own set moves.
#[test]
fn the_player_researches_at_the_site_and_every_owned_station_gains_the_node() {
    let mut app = research_app();
    app.insert_resource(GameRecipes::new([quick_rounds_recipe()]));
    let station = research_station(&mut app, station_id(), &["t1_core"], 10);
    let yard = research_station(&mut app, yard_id(), &["t1_core", "line_speed_1"], 10);
    app.update();
    app.world_mut()
        .resource_mut::<StationLedgers>()
        .get_mut(&station_id())
        .expect("the station keeps books")
        .slots[0]
        .make = Some(quick_rounds_recipe().id);
    send_research(
        &mut app,
        [
            ResearchCommand::Site {
                station: station_id(),
            },
            research_cmd("torpedo_bays"),
        ],
    );
    assert_eq!(player(&app).queue, [node("torpedo_bays")]);

    run_to(&mut app, 74.75);
    assert_eq!(player(&app).units[&node("torpedo_bays")], 2);
    assert_eq!(
        packs_at(&app, station),
        8,
        "a unit eats its pack at its end"
    );
    assert!(!player(&app).done.contains(&node("torpedo_bays")));

    run_to(&mut app, 75.0);
    let research = player(&app);
    assert!(research.queue.is_empty());
    assert!(research.units.is_empty(), "a done node keeps no units");
    assert_eq!(research.banked_seconds, 0.0);
    assert_eq!(research.done, held(&["t1_core", "torpedo_bays"]).0);
    assert_eq!(packs_at(&app, station), 7);
    assert_eq!(
        packs_at(&app, yard),
        10,
        "a station not the site pays nothing"
    );
    for (entity, own) in [
        (station, held(&["t1_core"])),
        (yard, held(&["t1_core", "line_speed_1"])),
    ] {
        assert_eq!(
            app.world().get::<StationBuilds>(entity).unwrap().0,
            vec!["torpedo_bay".to_string()],
            "the section joins every owned catalogue on the frame the node ends"
        );
        assert_eq!(*app.world().get::<StationResearch>(entity).unwrap(), own);
    }
    assert_eq!(
        app.world()
            .get::<ShipInventory>(station)
            .unwrap()
            .count(&rounds()),
        100 * 9,
        "the slot made a batch every 8 s beside the research"
    );
}

/// A site move keeps the units, drops the time banked toward the running
/// unit, and the units after it eat the new site's packs on its clock.
#[test]
fn a_site_move_keeps_the_units_and_the_new_site_pays_for_the_rest() {
    let mut app = research_app();
    let station = research_station(&mut app, station_id(), &["t1_core"], 10);
    let yard = research_station(&mut app, yard_id(), &["t1_core"], 10);
    app.update();
    send_research(
        &mut app,
        [
            ResearchCommand::Site {
                station: station_id(),
            },
            research_cmd("torpedo_bays"),
        ],
    );
    run_to(&mut app, 60.0);
    assert_eq!(player(&app).units[&node("torpedo_bays")], 2);
    assert_eq!(player(&app).banked_seconds, 10.0);

    send_research(&mut app, [ResearchCommand::Site { station: yard_id() }]);
    let research = player(&app);
    assert_eq!(research.site, Some(yard_id()));
    assert_eq!(research.units[&node("torpedo_bays")], 2);
    assert_eq!(research.banked_seconds, 0.0);

    // The last unit runs its whole 25 s at YARD from 60 s.
    run_to(&mut app, 84.75);
    assert!(!player(&app).done.contains(&node("torpedo_bays")));
    run_to(&mut app, 85.0);
    assert!(player(&app).done.contains(&node("torpedo_bays")));
    assert_eq!(packs_at(&app, station), 8);
    assert_eq!(packs_at(&app, yard), 9);
}

/// Control moves, mid-node, onto YARD, which is not the site, as a Switch
/// leaves it (`switch_control` takes the player marker off the ship and
/// puts it on the hull taken). STATION stays the site, the queue, kept
/// units and banked time do not move, the later units eat STATION's packs,
/// and the node ends at 75 s, as with no Switch. The Switch's docking rule
/// does not run here: the research systems read no control.
#[test]
fn control_on_a_station_that_is_not_the_site_leaves_the_research_at_the_site() {
    let mut app = research_app();
    let station = research_station(&mut app, station_id(), &["t1_core"], 10);
    let yard = research_station(&mut app, yard_id(), &["t1_core"], 10);
    let ship = spawn_player(&mut app, 0);
    app.update();
    send_research(
        &mut app,
        [
            ResearchCommand::Site {
                station: station_id(),
            },
            research_cmd("torpedo_bays"),
            research_cmd("line_speed_1"),
        ],
    );
    run_to(&mut app, 30.0);
    let before = player(&app);
    assert_eq!(before.units[&node("torpedo_bays")], 1);

    app.world_mut()
        .entity_mut(ship)
        .remove::<PlayerSpaceshipMarker>();
    app.world_mut()
        .entity_mut(yard)
        .insert(PlayerSpaceshipMarker);
    app.update();
    assert_eq!(player(&app), before, "the Switch moves no research");

    run_to(&mut app, 74.75);
    assert!(!player(&app).done.contains(&node("torpedo_bays")));
    run_to(&mut app, 75.0);
    let research = player(&app);
    assert!(research.done.contains(&node("torpedo_bays")));
    assert_eq!(research.site, Some(station_id()));
    assert_eq!(research.queue, [node("line_speed_1")]);
    assert_eq!(packs_at(&app, station), 7);
    assert_eq!(
        packs_at(&app, yard),
        10,
        "the controlled station pays nothing"
    );
}

/// A New Game's cleanup grants the start role's `t2` alone: the player
/// holds it, none of its prerequisites is done, Research on `t2` is
/// refused as held, and Research on Torpedo bays, which `t2` needs, still
/// queues and runs. An owned station gains the grant's effects but keeps
/// its own tier.
#[test]
fn a_start_role_grant_is_held_alone_from_the_new_game() {
    use bevy::ecs::system::RunSystemOnce;
    use nova_scenario::prelude::StartingStation;

    let mut app = research_app();
    let mut roles = crate::test_support::fixture_roles();
    roles.0[0].research_grants = vec![node("t2")];
    let role = roles.0[0].id.clone();
    app.insert_resource(roles);
    app.insert_resource(OpenWorldSession {
        seed: 42,
        role,
        start: StartingStation {
            id: station_id(),
            position: nova_events::prelude::Meters3::ZERO,
            spawn: nova_events::prelude::Meters3::ZERO,
        },
    });
    app.init_resource::<OwnedHullIdAllocator>();
    app.world_mut()
        .run_system_once(clear_station_ledgers)
        .expect("the cleanup runs");
    let research = player(&app);
    assert_eq!(research.done, held(&["t1_core"]).0);
    assert_eq!(research.granted, held(&["t2"]).0);
    assert!(!research.holds(&node("torpedo_bays")) && !research.holds(&node("line_speed_1")));

    let station = research_station(&mut app, station_id(), &["t1_core"], 10);
    app.update();
    assert!(research
        .at_station(&held(&["t1_core"]))
        .contains(&node("t2")));
    assert_eq!(
        *app.world().get::<StationResearch>(station).unwrap(),
        held(&["t1_core"]),
        "the grant moves no station's own set or tier"
    );
    send_research(&mut app, [research_cmd("t2")]);
    assert!(player(&app).queue.is_empty(), "a granted node is held");
    send_research(&mut app, [research_cmd("torpedo_bays")]);
    assert_eq!(player(&app).queue, [node("torpedo_bays")]);
    run_to(&mut app, 75.0);
    let research = player(&app);
    assert!(research.done.contains(&node("torpedo_bays")));
    assert_eq!(research.granted, held(&["t2"]).0);
}

/// The first owned station becomes the site. Its loss hands the site to
/// the owned station left, the units kept; the last loss leaves no site.
#[test]
fn a_lost_site_hands_the_research_to_an_owned_station_left() {
    let mut app = research_app();
    research_station(&mut app, station_id(), &["t1_core"], 10);
    app.update();
    assert_eq!(player(&app).site, Some(station_id()));
    research_station(&mut app, yard_id(), &["t1_core"], 10);
    app.update();
    assert_eq!(
        player(&app).site,
        Some(station_id()),
        "a second buy keeps it"
    );
    send_research(&mut app, [research_cmd("torpedo_bays")]);
    run_to(&mut app, 30.0);

    let destroyed = |id: &GeneratedBodyId| {
        GameEvent::new(
            OnDestroyedEvent::name(),
            OnDestroyedEventInfo {
                id: id.to_string(),
                type_name: "spaceship".to_string(),
                controlled: false,
            }
            .into(),
        )
    };
    app.world_mut().trigger(destroyed(&station_id()));
    let research = player(&app);
    assert_eq!(research.site, Some(yard_id()));
    assert_eq!(research.units[&node("torpedo_bays")], 1);
    assert_eq!(research.banked_seconds, 0.0);

    app.world_mut().trigger(destroyed(&yard_id()));
    assert_eq!(player(&app).site, None);
}

/// The research step of a settle over `stretch` seconds of a site's
/// ledger, live in quarter-second frames or frozen in whole settle steps:
/// the play second its node ended.
fn research_ends_at(mode: SettleModeType, start: f64, stretch: f64) -> Option<f64> {
    let items = test_items();
    let recipes = GameRecipes::default();
    let tree = research_tree();
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &tree,
        table: &table,
    };
    let mut ledger = StationLedger::open(start, BTreeMap::new());
    let mut station = hold(1_000_000, &[(pack(), 10)]);
    let own = held(&["t1_core"]);
    let mut player = PlayerResearch::new(&tree, &[]);
    player.queue = vec![node("torpedo_bays")];
    let mut ended = None;
    let mut settle = |now| {
        let report = settle_ledger(
            &mut ledger,
            &mut station,
            &mut 0,
            SettleResearch {
                own: &own,
                player: &mut player,
                site: true,
            },
            now,
            world,
            mode,
        );
        ended = ended.or(report.node_done_at);
    };
    match mode {
        SettleModeType::Live => {
            let mut now = start;
            while now < start + stretch {
                now += 0.25;
                settle(now);
            }
        }
        SettleModeType::Frozen => settle(start + stretch),
    }
    assert!(player.done.contains(&node("torpedo_bays")));
    ended
}

/// A frozen settle in 60 s steps and a live one in frames end Torpedo bays
/// at the same play second, 75 s after the queue started, though the
/// node ends inside the second frozen step.
#[test]
fn a_frozen_and_a_live_settle_end_a_research_node_at_the_same_play_second() {
    assert_eq!(
        research_ends_at(SettleModeType::Live, 10.0, 120.0),
        Some(85.0)
    );
    assert_eq!(
        research_ends_at(SettleModeType::Frozen, 10.0, 120.0),
        Some(85.0)
    );
}

/// Research on the Locked T2 queues Torpedo bays and Line speed I first.
/// Cancel on Torpedo bays two units in keeps its two units, takes T2,
/// which needs it, and leaves Line speed I as the head with a fresh clock;
/// Research on Torpedo bays again queues it behind and runs its last unit
/// only.
#[test]
fn cancel_keeps_the_units_takes_the_dependents_and_research_resumes_from_them() {
    let mut app = research_app();
    let station = research_station(&mut app, station_id(), &["t1_core"], 10);
    app.update();
    send_research(&mut app, [research_cmd("t2")]);
    assert_eq!(
        player(&app).queue,
        [node("torpedo_bays"), node("line_speed_1"), node("t2")],
        "a Locked node queues its prerequisites first"
    );

    run_to(&mut app, 60.0);
    send_research(
        &mut app,
        [ResearchCommand::Cancel {
            node: node("torpedo_bays"),
        }],
    );
    let research = player(&app);
    assert_eq!(research.queue, [node("line_speed_1")]);
    assert_eq!(
        research.units[&node("torpedo_bays")],
        2,
        "Cancel keeps the units"
    );
    assert_eq!(research.banked_seconds, 0.0, "the new head starts afresh");
    assert_eq!(packs_at(&app, station), 8);

    send_research(&mut app, [research_cmd("torpedo_bays")]);
    // Line speed I: 40 s to 100 s; Torpedo bays' last unit: 25 s to 125 s.
    run_to(&mut app, 124.75);
    assert!(!player(&app).done.contains(&node("torpedo_bays")));
    run_to(&mut app, 125.0);
    assert_eq!(
        player(&app).done,
        held(&["t1_core", "line_speed_1", "torpedo_bays"]).0
    );
    assert_eq!(packs_at(&app, station), 5);
}

/// A repeating node done once queues again for its next level, which takes
/// 5 more units, each at the unit time its held level gives: Speed closes
/// half the gap to the 50 % research time floor, so its second level runs
/// 6 units of 7.5 s. The level ends with one level kept past the first and
/// one pack spent per unit. A queued node and a done node that does not
/// repeat are refused.
#[test]
fn a_done_repeating_node_queues_again_and_its_next_level_takes_five_more_units() {
    let tree = GameResearchTree::new([
        research_node(
            "t1_core",
            &[],
            (0, 0.0),
            vec![ResearchEffectType::ResearchTier(CraftTierType::T1)],
        ),
        ResearchNodeDesign {
            repeats: true,
            ..research_node(
                "speed",
                &["t1_core"],
                (1, 10.0),
                vec![ResearchEffectType::Approach {
                    stat: ResearchStatType::ResearchTime,
                    percent: 50,
                }],
            )
        },
    ]);
    let mut app = ledger_app(0.0);
    app.insert_resource(PlayerResearch::new(&tree, &[]));
    app.insert_resource(tree);
    let station = research_station(&mut app, station_id(), &["t1_core"], 10);
    app.update();
    send_research(
        &mut app,
        [
            ResearchCommand::Site {
                station: station_id(),
            },
            research_cmd("speed"),
        ],
    );
    run_to(&mut app, 10.0);
    let research = player(&app);
    assert!(research.done.contains(&node("speed")));
    assert_eq!(research.level(&node("speed")), 1);
    assert!(research.levels.is_empty());

    send_research(&mut app, [research_cmd("speed"), research_cmd("speed")]);
    assert_eq!(player(&app).queue, [node("speed")], "queued once");
    send_research(&mut app, [research_cmd("t1_core")]);
    assert_eq!(
        player(&app).queue,
        [node("speed")],
        "the root does not repeat"
    );

    run_to(&mut app, 54.75);
    assert_eq!(player(&app).units[&node("speed")], 5);
    assert_eq!(player(&app).level(&node("speed")), 1);
    run_to(&mut app, 55.0);
    let research = player(&app);
    assert_eq!(research.levels, BTreeMap::from([(node("speed"), 1)]));
    assert_eq!(research.level(&node("speed")), 2);
    assert!(research.queue.is_empty());
    assert!(research.units.is_empty());
    assert_eq!(packs_at(&app, station), 10 - 1 - 6);
}

/// A move that changes the head drops the time banked toward the old
/// head's next unit and keeps its units; a move behind the head keeps the
/// clock.
#[test]
fn a_head_change_resets_the_research_clock_and_keeps_the_units() {
    let mut app = research_app();
    research_station(&mut app, station_id(), &["t1_core"], 10);
    app.update();
    send_research(
        &mut app,
        [research_cmd("torpedo_bays"), research_cmd("line_speed_1")],
    );
    run_to(&mut app, 35.0);
    let research = player(&app);
    assert_eq!(research.units[&node("torpedo_bays")], 1);
    assert_eq!(research.banked_seconds, 10.0);

    send_research(
        &mut app,
        [ResearchCommand::Move {
            node: node("line_speed_1"),
            to: ResearchMoveType::First,
        }],
    );
    let research = player(&app);
    assert_eq!(research.queue, [node("line_speed_1"), node("torpedo_bays")]);
    assert_eq!(research.banked_seconds, 0.0);
    assert_eq!(research.units[&node("torpedo_bays")], 1);

    run_to(&mut app, 45.0);
    send_research(
        &mut app,
        [ResearchCommand::Move {
            node: node("torpedo_bays"),
            to: ResearchMoveType::Down,
        }],
    );
    let research = player(&app);
    assert_eq!(
        research.queue,
        [node("line_speed_1"), node("torpedo_bays")],
        "Down on the last node has no place to go"
    );
    assert_eq!(
        research.banked_seconds, 10.0,
        "a refused move keeps the clock"
    );
}

/// A head the site's hold has no pack for waits: its clock banks nothing,
/// and the unit runs its whole time once a pack arrives.
#[test]
fn a_short_research_head_waits_and_banks_nothing() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let tree = research_tree();
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &tree,
        table: &table,
    };
    let mut ledger = StationLedger::open(0.0, BTreeMap::new());
    let mut station = hold(1_000_000, &[]);
    let own = held(&["t1_core"]);
    let mut player = PlayerResearch::new(&tree, &[]);
    player.queue = vec![node("torpedo_bays")];
    let mut settle = |player: &mut PlayerResearch, station: &mut ShipInventory, now| {
        settle_ledger(
            &mut ledger,
            station,
            &mut 0,
            SettleResearch {
                own: &own,
                player,
                site: true,
            },
            now,
            world,
            SettleModeType::Live,
        )
    };

    assert_eq!(settle(&mut player, &mut station, 100.0).units, 0);
    assert_eq!(player.banked_seconds, 0.0);
    station.add(&items, &pack(), 1);
    assert_eq!(settle(&mut player, &mut station, 124.0).units, 0);
    assert_eq!(settle(&mut player, &mut station, 125.0).units, 1);
    assert_eq!(station.count(&pack()), 0);
}

/// Line speed I takes 10 % off every Production batch at the station, a
/// station recipe's, an ore refining ship recipe's and another ship
/// recipe's alike: the batch runs at the station. Without the node each
/// batch takes its base time, and every research unit's time stays as it
/// is.
#[test]
fn line_speed_one_moves_every_production_batch_and_leaves_the_unit_time() {
    let items = test_items();
    let tree = research_tree();
    let fast = held(&["t1_core", "line_speed_1"]);
    let plain = held(&["t1_core"]);
    let station_recipe = RecipeDesign {
        site: CraftSiteType::Station { fee_cr: 0 },
        ..rounds_recipe()
    };
    let ore_plate = RecipeDesign {
        id: RecipeDesignId::from("test/iron_plate"),
        inputs: vec![(iron(), 2)],
        output: (ItemDesignId::from("IronPlate"), 1),
        duration_secs: 10.0,
        site: CraftSiteType::Ship { station_fee_cr: 2 },
        tier: CraftTierType::T1,
    };
    let seconds = |recipe: &RecipeDesign, set: &BTreeSet<ResearchNodeDesignId>| {
        batch_seconds(recipe, set, &BTreeMap::new(), &items, &tree)
    };
    assert_eq!(seconds(&station_recipe, &fast.0), 81.0);
    assert_eq!(seconds(&rounds_recipe(), &fast.0), 81.0);
    assert_eq!(seconds(&ore_plate, &fast.0), 9.0);
    assert_eq!(seconds(&station_recipe, &plain.0), 90.0);
    assert_eq!(seconds(&rounds_recipe(), &plain.0), 90.0);
    assert_eq!(seconds(&ore_plate, &plain.0), 10.0);

    let recipes = GameRecipes::default();
    let table = table();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &tree,
        table: &table,
    };
    let mut ledger = StationLedger::open(0.0, BTreeMap::new());
    let mut station = hold(1_000_000, &[(pack(), 3)]);
    let mut player = PlayerResearch::new(&tree, &[]);
    player.queue = vec![node("torpedo_bays")];
    for (now, units) in [(24.9, 0), (25.0, 1)] {
        let report = settle_ledger(
            &mut ledger,
            &mut station,
            &mut 0,
            SettleResearch {
                own: &fast,
                player: &mut player,
                site: true,
            },
            now,
            world,
            SettleModeType::Live,
        );
        assert_eq!(report.units, units, "a unit still takes 25 s");
    }
}
