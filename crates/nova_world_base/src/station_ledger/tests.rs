use std::sync::LazyLock;

use nova_events::prelude::{OnDestroyedEventInfo, SectorCoord};
use nova_gameplay::{
    prelude::{
        CivilizationId, ClusterType, RecipeOutput, ResearchEffectType, ResearchMoveType,
        ResearchNodeDesign, WorkerRunType,
    },
    test_support::test_items,
};
use nova_scenario::prelude::OpenWorldSession;
use nova_ship::prelude::{ShipOrderDirective, ShipOrderHelmAuthority};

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
        slot_prices_cr: [10_000, 15_000, 25_000],
    }
}

/// Use the equilibrium midpoint independent of stock.
fn pricing() -> GamePricingConsts {
    let mut pricing = GamePricingConsts::default();
    pricing.0.scarcity_curve = 0.0;
    pricing.0.bid_ask_spread = 0.0;
    pricing
}

fn iron() -> ItemDesignId {
    "base/IronOre".into()
}

fn stone() -> ItemDesignId {
    "base/StoneOre".into()
}

fn rounds() -> ItemDesignId {
    "base/PdcRound".into()
}

/// One iron ore and one stone ore make 100 PDC rounds in 90 s.
fn rounds_recipe() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/pdc_round"),
        inputs: vec![(iron(), 1), (stone(), 1)],
        output: RecipeOutput::Item(rounds(), 100),
        duration_secs: Some(90.0),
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
fn a_run_starts_only_on_a_balance_that_covers_the_fee_and_a_short_one_puts_the_books_on_idle() {
    let mut worker = WorkerRecord {
        due: true,
        ..record(patrol_run(&rule()))
    };
    let mut credits = FEE * 2;
    assert_eq!(
        start_run(&mut worker, &mut credits),
        RunStartType::Started { fee_cr: FEE }
    );
    assert_eq!(credits, FEE, "a start pays the fee once");
    assert!(!worker.due);
    assert_eq!(
        start_run(&mut worker, &mut credits),
        RunStartType::Started { fee_cr: FEE },
        "each run pays again"
    );

    assert_eq!(start_run(&mut worker, &mut credits), RunStartType::Short);
    assert_eq!(credits, 0, "a short start moves no credit");
    assert_eq!(
        (worker.run.clone(), worker.due, worker.busy_until),
        (None, false, None),
        "a short start puts the books on Idle"
    );
}

#[test]
fn a_frozen_miner_pays_one_fee_per_run_and_brings_each_load_home() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let pricing = pricing();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &NO_TREE,
        pricing: &pricing,
        economy: &rule(),
    };
    let mut ledger = StationLedger::open(0.0);
    ledger.workers.insert(worker_id(0), record(miner_run(10)));
    let mut station = hold(1_000_000, &[]);
    let mut credits = 1_000;

    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        SettleResearch {
            own: &StationResearch::default(),
            player: &PlayerResearch::default(),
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
fn a_frozen_miner_whose_balance_runs_short_goes_idle_and_is_reported_once() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let pricing = pricing();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &NO_TREE,
        pricing: &pricing,
        economy: &rule(),
    };
    let mut ledger = StationLedger::open(0.0);
    ledger.workers.insert(worker_id(0), record(miner_run(10)));
    ledger.workers.insert(worker_id(1), record(miner_run(10)));
    let mut station = hold(1_000_000, &[]);
    let mut credits = FEE * 3;

    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        SettleResearch {
            own: &StationResearch::default(),
            player: &PlayerResearch::default(),
        },
        3_600.0,
        world,
        SettleModeType::Frozen,
    );

    // Both start at 60 s. At 660 s worker 0 pays the third fee and worker 1
    // finds the balance short; at 1260 s worker 0 does.
    assert_eq!(credits, 0, "three fees, no debt");
    assert_eq!((report.runs, report.fees_cr), (3, u64::from(FEE) * 3));
    assert_eq!(
        report.unpaid,
        vec![(worker_id(1), FEE), (worker_id(0), FEE)],
        "each short worker is reported once"
    );
    for id in [worker_id(0), worker_id(1)] {
        let idle = &ledger.workers[&id];
        assert_eq!(
            (idle.run.clone(), idle.busy_until, idle.due),
            (None, None, false)
        );
    }
    assert_eq!(station.count(&iron()), 30);
}

#[test]
fn production_waits_until_its_net_batch_fits_in_an_overweight_hold() {
    let mut station = hold(70_000, &[(iron(), 3), (stone(), 3)]);
    let items = GameItems::new(test_items().iter().cloned().map(|mut item| {
        if item.id == iron() || item.id == stone() {
            item.mass_g = 15_000;
        }
        item
    }));
    let recipe = rounds_recipe();
    let recipes = GameRecipes::new([recipe.clone()]);
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &NO_TREE,
        pricing: &pricing(),
        economy: &rule(),
    };
    let mut slot = ProductionSlot {
        make: Some(recipe.id.clone()),
        ..default()
    };
    let held = BTreeSet::new();
    let levels = BTreeMap::new();
    let mut report = SettleReport::default();
    let duration = f64::from(recipe.batch_secs());

    assert_eq!(
        slot_block(&recipe, &station, &items),
        Some(SlotBlockType::Full)
    );
    let mut speed = None;
    produce_slot(
        &mut slot,
        &mut station,
        (&held, &levels),
        &mut speed,
        duration,
        world,
        &mut report,
    );
    assert_eq!(report.batches, 0);
    assert_eq!(
        (
            station.count(&iron()),
            station.count(&stone()),
            station.count(&rounds())
        ),
        (3, 3, 0)
    );

    station.remove(&iron(), 1);
    assert_eq!(slot_block(&recipe, &station, &items), None);
    produce_slot(
        &mut slot,
        &mut station,
        (&held, &levels),
        &mut speed,
        duration,
        world,
        &mut report,
    );
    assert_eq!(report.batches, 1);
    assert_eq!(station.used_g(&items), 65_000);
}

#[test]
fn the_line_runs_one_batch_at_a_time_from_the_hold_and_banks_no_idle_time() {
    let items = test_items();
    let recipes = GameRecipes::new([rounds_recipe()]);
    let pricing = pricing();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &NO_TREE,
        pricing: &pricing,
        economy: &rule(),
    };
    let mut ledger = StationLedger::open(0.0);
    ledger.slots[0].make = Some(rounds_recipe().id);
    let mut station = hold(1_000_000, &[(iron(), 3), (stone(), 3)]);
    let mut credits = 0;

    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        SettleResearch {
            own: &StationResearch::default(),
            player: &PlayerResearch::default(),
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
            player: &PlayerResearch::default(),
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
            player: &PlayerResearch::default(),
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
        output: RecipeOutput::Item(rounds(), 10),
        duration_secs: Some(60.0),
    };
    let recipes = GameRecipes::new([rounds_recipe(), stone_rounds.clone()]);
    let pricing = pricing();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &NO_TREE,
        pricing: &pricing,
        economy: &rule(),
    };
    let mut ledger = StationLedger::open(0.0);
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
            player: &PlayerResearch::default(),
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
    let mut ledger = StationLedger::open(0.0);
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
        slot_prices_cr: [u32::MAX - 2, u32::MAX - 1, u32::MAX],
        ..rule
    };
    let mut balance = u32::MAX;
    let mut ledger = StationLedger::open(0.0);
    assert_eq!(top.next_slot_price_cr(3), Some(u32::MAX));
    ledger.slots = vec![ProductionSlot::default(); 4];
    assert_eq!(top.next_slot_price_cr(ledger.slots.len()), None);
    assert!(
        buy_slot(&mut ledger, &mut balance, &top, u32::MAX).is_err(),
        "a price past u32 refuses and never wraps"
    );
    assert_eq!((ledger.slots.len(), balance), (4, u32::MAX));
}

#[test]
fn a_live_settle_starts_no_run_and_settles_to_the_exact_play_second() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let pricing = pricing();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &NO_TREE,
        pricing: &pricing,
        economy: &rule(),
    };
    let mut ledger = StationLedger::open(10.0);
    ledger.workers.insert(worker_id(0), record(miner_run(10)));
    let mut station = hold(1_000_000, &[]);
    let mut credits = 1_000;

    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        SettleResearch {
            own: &StationResearch::default(),
            player: &PlayerResearch::default(),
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
        duration_secs: Some(8.0),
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
    let pricing = pricing();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &NO_TREE,
        pricing: &pricing,
        economy: &rule(),
    };
    let open = || {
        let mut ledger = StationLedger::open(0.0);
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
            player: &PlayerResearch::default(),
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
                player: &PlayerResearch::default(),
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
    let pricing = pricing();
    let mut ledger = StationLedger::open(100.0);
    settle_ledger(
        &mut ledger,
        &mut hold(1_000, &[]),
        &mut 0,
        SettleResearch {
            own: &StationResearch::default(),
            player: &PlayerResearch::default(),
        },
        99.0,
        SettleWorld {
            items: &items,
            recipes: &recipes,
            tree: &NO_TREE,
            pricing: &pricing,
            economy: &rule(),
        },
        SettleModeType::Live,
    );
}

#[test]
fn a_frozen_trade_run_sells_the_surplus_and_buys_the_keep_shortfall_at_its_market() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let pricing = pricing();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &NO_TREE,
        pricing: &pricing,
        economy: &rule(),
    };
    // The station keeps 5 iron and 10 rations; it holds 25 iron and none.
    let rations: ItemDesignId = "base/Rations".into();
    let mut ledger = StationLedger::open(0.0);
    ledger.keep = BTreeMap::from([(iron(), 5), (rations.clone(), 10)]);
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
    ledger.workers.insert(worker_id(0), record(run));
    let mut station = hold(1_000_000, &[(iron(), 25)]);
    let mut credits = 1_000;

    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        SettleResearch {
            own: &StationResearch::default(),
            player: &PlayerResearch::default(),
        },
        780.0,
        world,
        SettleModeType::Frozen,
    );

    // With no scarcity or spread, the ask is the anchor and the bid is
    // one credit lower. The station sells 20 iron above KEEP.
    let sold = 20 * u64::from(items.design(&iron()).target_price_cr - 1);
    let bought = 10 * u64::from(items.design(&rations).target_price_cr);
    assert_eq!(report.runs, 1);
    assert_eq!(station.count(&iron()), 5);
    assert_eq!(station.count(&rations), 10);
    assert_eq!(report.sold_cr, sold);
    assert_eq!(report.bought_cr, bought);
    assert_eq!(u64::from(credits), 1_000 - u64::from(FEE) + sold - bought);
    let memory = &ledger.markets[&market_id()];
    assert_eq!(memory.stock.get(&iron()), Some(&20));
    assert_eq!(memory.stock.get(&rations), Some(&10));
}

#[test]
fn a_frozen_market_over_its_admission_cap_can_sell_but_cannot_buy() {
    let rations = ItemDesignId::from("base/Rations");
    let mut station = hold(2_000_000, &[(iron(), 1)]);
    let items = GameItems::new(test_items().iter().cloned().map(|mut item| {
        if item.id == rations {
            item.mass_g = 1_000_000;
        }
        item
    }));
    let mut memory = MarketMemory {
        market: market(&[(iron(), 10), (rations.clone(), 20)]),
        lawful: true,
        stock: BTreeMap::from([(rations.clone(), 5_000)]),
    };
    let mut credits = 100;
    let mut report = SettleReport::default();
    trade_frozen(
        &BTreeMap::from([(iron(), 0), (rations.clone(), 1)]),
        &mut memory,
        1_000_000,
        &mut station,
        &mut credits,
        SettleWorld {
            items: &items,
            recipes: &GameRecipes::default(),
            tree: &NO_TREE,
            pricing: &pricing(),
            economy: &rule(),
        },
        &mut report,
    );
    assert_eq!(station.count(&iron()), 1);
    assert_eq!(station.count(&rations), 1);
    assert_eq!(memory.stock, BTreeMap::from([(rations, 4_999)]));
    assert_eq!(report.sold_cr, 0);
    assert!(report.bought_cr > 0);
}

#[test]
fn a_refused_frozen_sale_leaves_overweight_stock_in_the_home_hold() {
    let cores = ItemDesignId::from("base/UnmarkedCores");
    let mut station = hold(70_000, &[(cores.clone(), 6)]);
    let items = GameItems::new(test_items().iter().cloned().map(|mut item| {
        if item.id == cores {
            item.mass_g = 15_000;
        }
        item
    }));
    let mut memory = MarketMemory {
        market: market(&[(cores.clone(), 10)]),
        lawful: true,
        stock: BTreeMap::new(),
    };
    let mut credits = 0;
    let mut report = SettleReport::default();
    trade_frozen(
        &BTreeMap::from([(cores.clone(), 4)]),
        &mut memory,
        30_000,
        &mut station,
        &mut credits,
        SettleWorld {
            items: &items,
            recipes: &GameRecipes::default(),
            tree: &NO_TREE,
            pricing: &pricing(),
            economy: &rule(),
        },
        &mut report,
    );
    assert_eq!(station.count(&cores), 6);
    assert!(memory.stock.is_empty());
    assert_eq!((credits, report.sold_cr), (0, 0));
}

/// An item off the station's target list is ignored: a frozen trade run
/// sells none of it though the market takes it, and buys none of it though
/// the station holds none.
#[test]
fn a_frozen_trade_run_neither_sells_nor_buys_an_item_off_the_list() {
    let items = test_items();
    let recipes = GameRecipes::default();
    let pricing = pricing();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &NO_TREE,
        pricing: &pricing,
        economy: &rule(),
    };
    // The list holds iron at 5 only. The station holds 25 iron and 30
    // stone; the market keeps both and holds 20 rations.
    let rations: ItemDesignId = "base/Rations".into();
    let mut ledger = StationLedger::open(0.0);
    ledger.keep = BTreeMap::from([(iron(), 5)]);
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
    ledger.workers.insert(worker_id(0), record(run));
    let mut station = hold(1_000_000, &[(iron(), 25), (stone(), 30)]);
    let mut credits = 1_000;

    let report = settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        SettleResearch {
            own: &StationResearch::default(),
            player: &PlayerResearch::default(),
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
    let pricing = pricing();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &NO_TREE,
        pricing: &pricing,
        economy: &rule(),
    };
    let mut ledger = StationLedger::open(0.0);
    ledger.workers.insert(worker_id(0), record(miner_run(10)));
    let mut station = hold(1_000_000, &[]);
    let mut credits = 1_000;
    settle_ledger(
        &mut ledger,
        &mut station,
        &mut credits,
        SettleResearch {
            own: &StationResearch::default(),
            player: &PlayerResearch::default(),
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

/// An app with the ledger systems, the test catalog, fixed pricing and a
/// clock at `now`.
fn ledger_app(now: f64) -> App {
    let mut app = App::new();
    app.insert_resource(WorldClock { play_seconds: now });
    app.insert_resource(test_items());
    app.insert_resource(nova_gameplay::test_support::test_asteroid_rules());
    app.insert_resource(GameRecipes::new([rounds_recipe()]));
    app.insert_resource(pricing());
    build(&mut app);
    app
}

fn station_id() -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "station", 0)
}

/// A live station the player owns opens its books with an empty target list;
/// a transfer moves the player's credits into its balance and back; KEEP,
/// Ignore, MAKE change its books; a bad command changes nothing.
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
        Some(BTreeMap::new()),
        "a bought station's target list starts empty"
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
}

/// A destroyed station's books close; a destroyed worker leaves its
/// station's books.
#[test]
fn a_destroyed_station_closes_its_books_and_a_destroyed_worker_leaves_them() {
    let mut app = ledger_app(0.0);
    let mut ledgers = StationLedgers::default();
    ledgers.open(station_id(), StationLedger::open(0.0));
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
/// joins its books and turns to the player's side, out of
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

/// The player's ship: the leader of the fleet.
fn spawn_player(app: &mut App, credits: u32) -> Entity {
    app.world_mut()
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            ShipCredits(credits),
        ))
        .id()
}

/// A hire of `fee_cr` per 60 s shift to `ends_at`.
fn contract(fee_cr: u32, ends_at: f64) -> HireContract {
    HireContract {
        fee_cr,
        shift_seconds: 60.0,
        ends_at,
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

/// Assign homes the player's own fleet ship at an owned station on its run
/// with no fee: the run pays at the gate, and the ship leaves
/// the fleet and its fleet order. A hire, a ship of no fleet and a Mine that
/// is not the station's are refused, and a refused ship keeps its fleet
/// place and its order.
#[test]
fn assign_homes_an_own_fleet_ship_on_its_run_and_refuses_the_rest_unchanged() {
    let mut app = ledger_app(0.0);
    let station = spawn_owned_station(&mut app, station_id(), 100);
    let player = spawn_player(&mut app, 0);
    let own = spawn_fleet_ship(&mut app, worker_id(5), (player, FLEET_SIDES[0]), None);
    let terms = contract(40, 60.0);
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
    // A third escort past the two fleet sides: Assign reads no side.
    let holding = spawn_fleet_ship(&mut app, worker_id(8), (player, Vec3::Y), None);
    app.world_mut().entity_mut(holding).insert((
        ShipHelmOrder::new(crate::FLEET_HOLD_KEY.to_string(), ShipOrderDirective::Hold),
        ShipOrderHelmAuthority,
    ));
    app.update();
    let assign = |ship, run| StationLedgerCommand::Assign {
        station: station_id(),
        ship,
        run,
    };
    let no_rock = WorkerRunType::Mine {
        site: GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "rock", 9),
    };

    send(
        &mut app,
        [
            assign(own, WorkerRunType::Patrol),
            assign(hire, WorkerRunType::Idle),
            assign(stranger, WorkerRunType::Idle),
            assign(holding, no_rock),
        ],
    );

    assert_eq!(app.world().get::<ShipCredits>(station).unwrap().0, 100);
    let ledger = books(&app, &station_id());
    assert_eq!(
        ledger.workers.keys().cloned().collect::<Vec<_>>(),
        vec![worker_id(5)]
    );
    assert_eq!(
        ledger.workers[&worker_id(5)],
        WorkerRecord {
            due: true,
            refit_patrol: true,
            ..WorkerRecord::new()
        }
    );
    let body = app.world().entity(own);
    assert!(!body.contains::<PlayerFleetMarker>() && !body.contains::<AIFollow>());
    assert!(!body.contains::<OwnedShipMarker>());
    assert_eq!(
        body.get::<StationAssignment>(),
        Some(&StationAssignment {
            station: station_id(),
            run: WorkerRunType::Patrol,
        })
    );
    let body = app.world().entity(hire);
    assert!(body.contains::<PlayerFleetMarker>() && body.contains::<AIFollow>());
    assert_eq!(body.get::<HireContract>(), Some(&terms));
    assert_eq!(body.get::<StationAssignment>(), Some(&hired_from(1)));
    let body = app.world().entity(holding);
    assert!(body.contains::<PlayerFleetMarker>() && body.contains::<OwnedShipMarker>());
    assert!(!body.contains::<StationAssignment>());
    assert_eq!(
        body.get::<ShipHelmOrder>().map(|order| order.key.as_str()),
        Some(crate::FLEET_HOLD_KEY)
    );
}

/// A station's miner cuts at the nearest ore-bearing rock in reach, first
/// by id on a tie; a station with no rock in reach has no site.
#[test]
fn a_miner_s_site_is_the_station_s_nearest_rock_in_reach() {
    let rock = |index: u32| GeneratedBodyId::new(SectorCoord::new(0, 0, 0), "rock", index);
    let at = |x: f32| Meters3::new(x, 0.0, 0.0);
    let stone = ItemDesignId::from("base/StoneOre");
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
        ItemDesignId::from("base/StoneOre"),
        ItemDesignId::from("base/IronOre"),
        ItemDesignId::from("base/WaterIce"),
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
        DamageMarks, StationAdvancement, StationKeptPort, StationResearch, StationStorage,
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
        "{{{}: Visited((cluster_types: [], planets: [], bodies: [{}]))}}",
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
/// starts nothing and is due at no gate.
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
        let booked = ledgers
            .get_mut(&station_id())
            .and_then(|ledger| ledger.workers.get_mut(&worker_id(0)))
            .expect("the books took the worker");
        *booked = WorkerRecord {
            due: true,
            ..record(miner_run(10))
        };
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
    assert_eq!((record.run.clone(), record.due), (None, false));
    assert_eq!(
        assignment_of(&app, worker).map(|assignment| assignment.run),
        Some(WorkerRunType::Idle)
    );
    assert!(
        app.world().get::<ShipHelmOrder>(worker).is_none(),
        "the run's order is cancelled"
    );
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
        ledgers.open(frozen_station.clone(), StationLedger::open(0.0));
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
/// with its fee and no run started, and fits its run there from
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
        AsteroidDesignId::from("base/metal"),
        GlobalTransform::from_translation(Meters3::new(2_000.0, 0.0, 0.0).to_engine()),
    ));
    app.update();
    {
        let mut ledgers = app.world_mut().resource_mut::<StationLedgers>();
        let booked = ledgers
            .get_mut(&home)
            .and_then(|ledger| ledger.workers.get_mut(&worker_id(0)))
            .unwrap();
        *booked = record(miner_run(10));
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
            fee_cr: FEE,
            due: true,
            ..WorkerRecord::new()
        },
        "the record keeps its fee and starts no run: its next starts at the gate"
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
            AsteroidDesignId(format!("base/{kind}")),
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
        ledgers.open(frozen_station.clone(), StationLedger::open(0.0));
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
        ledgers.open(frozen_station.clone(), StationLedger::open(0.0));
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

/// What a world save keeps of the ships a Ships pane Job or Station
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

/// Every Ships pane Job and Station change saves and loads exactly: a
/// station ship to Fleet, Fleet back to a station's Idle, a station to
/// another, a Job change, an Ore pick, and Idle after it, which keeps the
/// picked ore on the books.
/// Each load then takes the next change.
#[test]
fn every_assignment_and_job_change_saves_and_loads_exactly() {
    let other = other_station_id(1);
    let mut app = ledger_app(0.0);
    spawn_owned_station(&mut app, station_id(), 0);
    spawn_owned_station(&mut app, other.clone(), 0);
    spawn_player(&mut app, 500);
    let worker = spawn_saveable(&mut app, worker_id(0));
    app.world_mut()
        .entity_mut(worker)
        .insert(StationAssignment {
            station: station_id(),
            run: WorkerRunType::Trade,
        });
    app.update();
    assert!(books(&app, &station_id())
        .workers
        .contains_key(&worker_id(0)));

    // Station -> Fleet.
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

    // Fleet -> station Idle.
    send(
        &mut app,
        [StationLedgerCommand::Assign {
            station: station_id(),
            ship: worker,
            run: WorkerRunType::Idle,
        }],
    );
    let (mut app, _) = round_trip(&mut app, 500);
    let worker = ship_of(&mut app, &worker_id(0));
    assert_eq!(
        assignment_of(&app, worker).map(|assignment| assignment.run),
        Some(WorkerRunType::Idle)
    );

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
        AsteroidDesignId::from("base/metal"),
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
    let (mut app, _) = round_trip(&mut app, 500);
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
        needs: needs
            .iter()
            .map(|need| ResearchNodeDesignId::from(*need))
            .collect(),
        costs: if needs.is_empty() {
            Vec::new()
        } else {
            vec![nova_gameplay::prelude::ResearchCostLine {
                item: pack(),
                count: units,
                duration_secs: unit_secs,
            }]
        },
        effects,
        repeats: false,
        repeat_scale: None,
    }
}

fn pack() -> ItemDesignId {
    ItemDesignId::from("base/ResearchPack")
}

/// The root; Torpedo bays, 3 units of 25 s, opens the `torpedo_bay`
/// section; Line speed I, 2 units of 20 s, takes 10 % off a station
/// recipe's time; T2 needs both.
fn research_tree() -> GameResearchTree {
    GameResearchTree::new([
        research_node("t1_core", &[], (0, 0.0), vec![]),
        research_node(
            "torpedo_bays",
            &["t1_core"],
            (3, 25.0),
            vec![ResearchEffectType::UnlockRecipe(
                "fixture/assemble_torpedo_bay".into(),
            )],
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
        research_node("t2", &["torpedo_bays", "line_speed_1"], (2, 30.0), vec![]),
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
    let recipe =
        nova_gameplay::test_support::test_section_recipe("torpedo_bay", &[("base/Panel", 1)]);
    app.world_mut()
        .resource_mut::<GameRecipes>()
        .0
        .insert(recipe.id.clone(), recipe);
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

fn packs_at(app: &App, hull: Entity) -> u32 {
    app.world()
        .get::<ShipInventory>(hull)
        .unwrap()
        .count(&pack())
}

/// The player's ship of [`research_app`], the controlled hull, with
/// `packs` Research packs in its hold.
fn research_player(app: &mut App, packs: u32) -> Entity {
    let ship = spawn_player(app, 0);
    // A hold refuses a stack of 0.
    let stack = (packs > 0).then(|| (pack(), packs));
    app.world_mut()
        .entity_mut(ship)
        .insert(hold(1_000_000, stack.as_slice()));
    ship
}

/// The player queues Torpedo bays undocked while an owned station's one
/// slot runs a recipe: each unit eats one of the controlled ship's packs at
/// its end, the node joins the player's research at 75 s, and its section
/// joins the catalogue of every owned station on that frame. No station
/// pays, and no station's own set moves.
#[test]
fn the_player_researches_from_the_controlled_hold_and_every_owned_station_gains_the_node() {
    let mut app = research_app();
    let recipe = quick_rounds_recipe();
    app.world_mut()
        .resource_mut::<GameRecipes>()
        .0
        .insert(recipe.id.clone(), recipe);
    let station = research_station(&mut app, station_id(), &["t1_core"], 10);
    let yard = research_station(&mut app, yard_id(), &["t1_core", "line_speed_1"], 10);
    let ship = research_player(&mut app, 10);
    app.update();
    app.world_mut()
        .resource_mut::<StationLedgers>()
        .get_mut(&station_id())
        .expect("the station keeps books")
        .slots[0]
        .make = Some(quick_rounds_recipe().id);
    send_research(&mut app, [research_cmd("torpedo_bays")]);
    assert_eq!(player(&app).queue, [node("torpedo_bays")]);

    run_to(&mut app, 74.75);
    assert_eq!(player(&app).progress[&node("torpedo_bays")][&pack()], 2);
    assert_eq!(packs_at(&app, ship), 8, "a unit eats its pack at its end");
    assert!(!player(&app).done.contains(&node("torpedo_bays")));

    run_to(&mut app, 75.0);
    let research = player(&app);
    assert!(research.queue.is_empty());
    assert!(research.progress.is_empty(), "a done node keeps no units");
    assert!(research.head_banked.is_empty());
    assert_eq!(research.done, held(&["t1_core", "torpedo_bays"]).0);
    assert_eq!(packs_at(&app, ship), 7);
    for (entity, own) in [
        (station, held(&["t1_core"])),
        (yard, held(&["t1_core", "line_speed_1"])),
    ] {
        assert_eq!(packs_at(&app, entity), 10, "no station pays");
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

/// Control moves mid-unit from the ship onto YARD, as a Switch leaves it
/// (`switch_control` takes the player marker off the ship and puts it on
/// the hull taken). The queue, the units and the banked time do not move,
/// the next units eat YARD's packs, each unit is paid once, and the node
/// ends at 75 s, as with no Switch.
#[test]
fn a_switch_keeps_the_queue_and_the_next_unit_pays_from_the_new_controlled_hold() {
    let mut app = research_app();
    let yard = research_station(&mut app, yard_id(), &["t1_core"], 10);
    let ship = research_player(&mut app, 10);
    app.update();
    send_research(
        &mut app,
        [research_cmd("torpedo_bays"), research_cmd("line_speed_1")],
    );
    run_to(&mut app, 30.0);
    let before = player(&app);
    assert_eq!(before.progress[&node("torpedo_bays")][&pack()], 1);
    assert_eq!(before.head_banked.get(&pack()).copied(), Some(5.0));

    app.world_mut()
        .entity_mut(ship)
        .remove::<PlayerSpaceshipMarker>();
    app.world_mut()
        .entity_mut(yard)
        .insert(PlayerSpaceshipMarker);
    app.update();
    let after = player(&app);
    assert_eq!(after.queue, before.queue, "the Switch moves no queue");
    assert_eq!(after.progress, before.progress);
    assert_eq!(after.head_banked, before.head_banked, "nor the banked time");

    run_to(&mut app, 74.75);
    assert!(!player(&app).done.contains(&node("torpedo_bays")));
    run_to(&mut app, 75.0);
    let research = player(&app);
    assert!(research.done.contains(&node("torpedo_bays")));
    assert_eq!(research.queue, [node("line_speed_1")]);
    assert_eq!(packs_at(&app, ship), 9, "the ship paid the unit it ended");
    assert_eq!(
        packs_at(&app, yard),
        8,
        "YARD paid the two after the Switch"
    );
}

/// [`frozen_cell`]'s station [`yard_id`] with `stacks` in its hold.
fn frozen_yard(app: &mut App, stacks: &[(ItemDesignId, u32)]) {
    let mut frozen = frozen_cell(&yard_id(), 0, &[]);
    let station = frozen
        .station_mut(&yard_id().to_string())
        .expect("the yard stands frozen");
    for (item, count) in stacks {
        station
            .ship_mut()
            .books_mut()
            .0
            .add(&test_items(), item, *count);
    }
    app.insert_resource(frozen);
}

fn frozen_yard_count(app: &App, item: &ItemDesignId) -> u32 {
    app.world()
        .resource::<FrozenSectors>()
        .station(&yard_id().to_string())
        .expect("the yard stands frozen")
        .1
        .player_stock(item)
}

/// Five units take one pack each from the controlled ship, a ship of the
/// player's own, an owned station's hold and storage, and a frozen owned
/// station. A hired escort's packs are not the player's: they do not count
/// and stay.
#[test]
fn research_spends_packs_from_every_ship_and_station_the_player_owns() {
    let mut app = research_app();
    let ship = research_player(&mut app, 1);
    let station = research_station(&mut app, station_id(), &["t1_core"], 1);
    let mut storage = StationStorage::new(1_000_000);
    storage.add(&test_items(), &pack(), 1);
    app.world_mut().entity_mut(station).insert(storage);
    let mut escort = |packs: u32| {
        app.world_mut()
            .spawn((
                SpaceshipRootMarker,
                PlayerFleetMarker,
                hold(1_000_000, &[(pack(), packs)]),
            ))
            .id()
    };
    let (own, hired) = (escort(1), escort(4));
    app.world_mut().entity_mut(own).insert(OwnedShipMarker);
    frozen_yard(&mut app, &[(pack(), 1)]);
    app.update();
    let owned = |app: &App| app.world().resource::<ResearchPacks>().count(&pack());
    assert_eq!(owned(&app), 5);

    send_research(
        &mut app,
        [research_cmd("torpedo_bays"), research_cmd("line_speed_1")],
    );
    run_to(&mut app, 25.0);
    assert_eq!(packs_at(&app, ship), 0, "the controlled ship pays first");
    assert_eq!(owned(&app), 4);
    run_to(&mut app, 95.0);
    assert_eq!(
        frozen_yard_count(&app, &pack()),
        1,
        "the frozen station pays last"
    );
    run_to(&mut app, 115.0);
    let research = player(&app);
    assert!(research.done.contains(&node("torpedo_bays")));
    assert!(research.done.contains(&node("line_speed_1")));
    assert_eq!((packs_at(&app, own), packs_at(&app, station)), (0, 0));
    assert_eq!(
        app.world()
            .get::<StationStorage>(station)
            .unwrap()
            .count(&pack()),
        0
    );
    assert_eq!(frozen_yard_count(&app, &pack()), 0);
    assert_eq!(owned(&app), 0);
    assert_eq!(packs_at(&app, hired), 4, "a hired escort does not pay");
}

/// A frozen station's slot makes a pack from one stone every 30 s. Its books
/// settle each 60 s step while the queue holds a node, so the research runs
/// on what it makes with the player away.
#[test]
fn research_runs_on_the_packs_a_frozen_station_makes() {
    let mut app = research_app();
    let recipe = RecipeDesign {
        id: RecipeDesignId::from("test/pack"),
        inputs: vec![(stone(), 1)],
        output: RecipeOutput::Item(pack(), 1),
        duration_secs: Some(30.0),
    };
    let mut ledger = StationLedger::open(0.0);
    ledger.slots[0].make = Some(recipe.id.clone());
    app.world_mut()
        .resource_mut::<GameRecipes>()
        .0
        .insert(recipe.id.clone(), recipe);
    app.world_mut()
        .resource_mut::<StationLedgers>()
        .open(yard_id(), ledger);
    frozen_yard(&mut app, &[(stone(), 5)]);
    research_player(&mut app, 0);
    run_to(&mut app, 60.0);
    assert_eq!(
        frozen_yard_count(&app, &pack()),
        0,
        "nothing reads the books with an empty queue"
    );

    send_research(&mut app, [research_cmd("torpedo_bays")]);
    run_to(&mut app, 61.0);
    assert_eq!(frozen_yard_count(&app, &pack()), 2);
    run_to(&mut app, 150.0);
    assert!(player(&app).done.contains(&node("torpedo_bays")));
    assert_eq!(
        (
            frozen_yard_count(&app, &pack()),
            frozen_yard_count(&app, &stone())
        ),
        (1, 1),
        "four packs made, three spent"
    );
}

/// A save or a cell job that shares the frozen record refuses the write: the
/// queue waits, spends nothing, and catches up once the record is free.
#[test]
fn research_waits_for_a_shared_frozen_record_and_loses_no_time() {
    let mut app = research_app();
    research_player(&mut app, 0);
    frozen_yard(&mut app, &[(pack(), 3)]);
    send_research(&mut app, [research_cmd("torpedo_bays")]);
    let shared = app.world().resource::<FrozenSectors>().clone();
    run_to(&mut app, 25.0);
    assert!(player(&app).progress.is_empty());
    assert_eq!(frozen_yard_count(&app, &pack()), 3);
    drop(shared);
    app.update();
    assert_eq!(player(&app).progress[&node("torpedo_bays")][&pack()], 1);
    assert_eq!(frozen_yard_count(&app, &pack()), 2);
}

/// A New Game's cleanup grants the start role's `t2` alone: the player
/// holds it, none of its prerequisites is done, Research on `t2` is
/// refused as held, and Research on Torpedo bays, which `t2` needs, still
/// queues and runs. An owned station gains the grant's effects but keeps
/// its own tier.
#[test]
fn a_start_role_grant_is_held_alone_from_the_new_game() {
    use nova_scenario::prelude::{ScenarioLoaded, StartingStation};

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
    app.add_observer(crate::player_research::start_player_research);
    app.world_mut().trigger(ScenarioLoaded {
        scenario_id: "base/open_world".into(),
        handler_count: 0,
        object_count: 0,
    });
    let research = player(&app);
    assert_eq!(research.done, held(&["t1_core"]).0);
    assert_eq!(research.granted, held(&["t2"]).0);
    assert!(!research.holds(&node("torpedo_bays")) && !research.holds(&node("line_speed_1")));

    let station = research_station(&mut app, station_id(), &["t1_core"], 10);
    research_player(&mut app, 10);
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

/// A world arms after `OnStart` ran, and arming it runs `Cleanup`, which
/// takes the play clock back to zero: what the scenario granted stays, and
/// the research settles from zero again.
#[test]
fn a_world_that_arms_keeps_the_research_a_scenario_granted() {
    use bevy::ecs::system::RunSystemOnce;

    let mut app = research_app();
    {
        let mut research = app.world_mut().resource_mut::<PlayerResearch>();
        research
            .unlock(&research_tree(), &node("torpedo_bays"))
            .expect("the node unlocks");
        research.settled_at = 40.0;
    }
    app.world_mut()
        .run_system_once(clear_station_ledgers)
        .expect("the cleanup runs");
    let research = player(&app);
    assert!(research.done.contains(&node("torpedo_bays")));
    assert_eq!(research.settled_at, 0.0);
}

/// Research on the Locked T2 queues Torpedo bays and Line speed I first.
/// Cancel on Torpedo bays two units in keeps its two units, takes T2,
/// which needs it, and leaves Line speed I as the head with a fresh clock;
/// Research on Torpedo bays again queues it behind and runs its last unit
/// only.
#[test]
fn cancel_keeps_the_units_takes_the_dependents_and_research_resumes_from_them() {
    let mut app = research_app();
    let ship = research_player(&mut app, 10);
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
        research.progress[&node("torpedo_bays")][&pack()],
        2,
        "Cancel keeps the units"
    );
    assert!(
        research.head_banked.is_empty(),
        "the new head starts afresh"
    );
    assert_eq!(packs_at(&app, ship), 8);

    send_research(&mut app, [research_cmd("torpedo_bays")]);
    // Line speed I: 40 s to 100 s; Torpedo bays' last unit: 25 s to 125 s.
    run_to(&mut app, 124.75);
    assert!(!player(&app).done.contains(&node("torpedo_bays")));
    run_to(&mut app, 125.0);
    assert_eq!(
        player(&app).done,
        held(&["t1_core", "line_speed_1", "torpedo_bays"]).0
    );
    assert_eq!(packs_at(&app, ship), 5);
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
        research_node("t1_core", &[], (0, 0.0), vec![]),
        ResearchNodeDesign {
            repeats: true,
            repeat_scale: Some(nova_gameplay::nova_lang::ast::Expr::Binary {
                lhs: Box::new(nova_gameplay::nova_lang::ast::Expr::Number(1.0)),
                op: nova_gameplay::nova_lang::ast::BinaryOp::Add,
                rhs: Box::new(nova_gameplay::nova_lang::ast::Expr::Binary {
                    lhs: Box::new(nova_gameplay::nova_lang::ast::Expr::Number(5.0)),
                    op: nova_gameplay::nova_lang::ast::BinaryOp::Mul,
                    rhs: Box::new(nova_gameplay::nova_lang::ast::Expr::Var("level".into())),
                }),
            }),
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
    let ship = research_player(&mut app, 10);
    app.update();
    send_research(&mut app, [research_cmd("speed")]);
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
    assert_eq!(player(&app).progress[&node("speed")][&pack()], 5);
    assert_eq!(player(&app).level(&node("speed")), 1);
    run_to(&mut app, 55.0);
    let research = player(&app);
    assert_eq!(research.levels, BTreeMap::from([(node("speed"), 1)]));
    assert_eq!(research.level(&node("speed")), 2);
    assert!(research.queue.is_empty());
    assert!(research.progress.is_empty());
    assert_eq!(packs_at(&app, ship), 10 - 1 - 6);
}

/// A move that changes the head drops the time banked toward the old
/// head's next unit and keeps its units; a move behind the head keeps the
/// clock.
#[test]
fn a_head_change_resets_the_research_clock_and_keeps_the_units() {
    let mut app = research_app();
    research_player(&mut app, 10);
    app.update();
    send_research(
        &mut app,
        [research_cmd("torpedo_bays"), research_cmd("line_speed_1")],
    );
    run_to(&mut app, 35.0);
    let research = player(&app);
    assert_eq!(research.progress[&node("torpedo_bays")][&pack()], 1);
    assert_eq!(research.head_banked.get(&pack()).copied(), Some(10.0));

    send_research(
        &mut app,
        [ResearchCommand::Move {
            node: node("line_speed_1"),
            to: ResearchMoveType::First,
        }],
    );
    let research = player(&app);
    assert_eq!(research.queue, [node("line_speed_1"), node("torpedo_bays")]);
    assert!(research.head_banked.is_empty());
    assert_eq!(research.progress[&node("torpedo_bays")][&pack()], 1);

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
        research.head_banked.get(&pack()).copied(),
        Some(10.0),
        "a refused move keeps the clock"
    );
}

/// Line speed I takes 10 % off every Production batch at the station, a
/// station recipe's, an ore refining ship recipe's and another ship
/// recipe's alike: the batch runs at the station. Without the node each
/// batch takes its base time, and a research unit's time stays as it is.
#[test]
fn line_speed_one_moves_every_production_batch_and_leaves_the_unit_time() {
    let items = test_items();
    let tree = research_tree();
    let fast = held(&["t1_core", "line_speed_1"]);
    let plain = held(&["t1_core"]);
    let station_recipe = RecipeDesign { ..rounds_recipe() };
    let ore_plate = RecipeDesign {
        id: RecipeDesignId::from("test/iron_plate"),
        inputs: vec![(iron(), 2)],
        output: RecipeOutput::Item(ItemDesignId::from("base/IronPlate"), 1),
        duration_secs: Some(10.0),
    };
    let seconds = |recipe: &RecipeDesign, set: &BTreeSet<ResearchNodeDesignId>| {
        CraftSpeed::from_research(&tree, set, &BTreeMap::new())
            .timing(recipe, 1, &items)
            .seconds()
    };
    assert_eq!(seconds(&station_recipe, &fast.0), 81.0);
    assert_eq!(seconds(&rounds_recipe(), &fast.0), 81.0);
    assert_eq!(seconds(&ore_plate, &fast.0), 9.0);
    assert_eq!(seconds(&station_recipe, &plain.0), 90.0);
    assert_eq!(seconds(&rounds_recipe(), &plain.0), 90.0);
    assert_eq!(seconds(&ore_plate, &plain.0), 10.0);

    let player = PlayerResearch {
        done: fast.0.clone(),
        ..PlayerResearch::new(&tree, &[])
    };
    assert_eq!(
        player.node_left_secs(0.0, &tree, &node("torpedo_bays"), &ResearchPacks::default()),
        75.0,
        "three units still take 75 s"
    );
}

#[test]
fn batch_fits_and_slot_block_sum_duplicate_recipe_inputs() {
    let items = test_items();
    let dup = RecipeDesign {
        id: RecipeDesignId::from("test/dup"),
        inputs: vec![(iron(), 2), (stone(), 1), (iron(), 3)],
        output: RecipeOutput::Item(rounds(), 100),
        duration_secs: Some(10.0),
    };
    let short_hold = hold(1_000_000, &[(iron(), 4), (stone(), 1)]);
    assert!(!batch_fits(&dup, &short_hold, &items));
    assert_eq!(
        slot_block(&dup, &short_hold, &items),
        Some(SlotBlockType::Short { item: iron() })
    );
    let ready_hold = hold(1_000_000, &[(iron(), 5), (stone(), 1)]);
    assert!(batch_fits(&dup, &ready_hold, &items));
    assert_eq!(slot_block(&dup, &ready_hold, &items), None);
}

#[test]
fn paused_live_settle_skips_noop_change_ticks_and_still_applies_paused_commands_and_research() {
    let mut app = ledger_app(10.0);
    let tree = research_tree();
    app.insert_resource(tree.clone());
    app.insert_resource(PlayerResearch::new(&tree, &[]));
    let station = app
        .world_mut()
        .spawn((
            station_id(),
            StationMarker,
            OwnedStationMarker,
            StationResearch::default(),
            StationAdvancement(0.0),
            StationStorage::new(100_000),
            hold(1_000_000, &[(iron(), 2), (stone(), 2)]),
            ShipCredits(0),
        ))
        .id();
    let mut ledger = StationLedger::open(10.0);
    ledger.slots[0].make = Some(rounds_recipe().id);
    app.world_mut()
        .resource_mut::<StationLedgers>()
        .open(station_id(), ledger);

    // Warmup initial tick at t = 10.0.
    app.update();
    app.update();

    // Paused frame (dt == 0.0, banked == 0.0): StationLedgers must not be marked changed.
    let tick_before = app.world().resource_ref::<StationLedgers>().last_changed();
    app.update();
    assert_eq!(
        app.world().resource_ref::<StationLedgers>().last_changed(),
        tick_before,
        "paused no-op frame does not dirty StationLedgers"
    );

    // Advance play clock by 85 s: banks 85 s (< 90 s base duration) and marks changed.
    app.world_mut().resource_mut::<WorldClock>().play_seconds = 95.0;
    app.update();
    assert_ne!(
        app.world().resource_ref::<StationLedgers>().last_changed(),
        tick_before,
        "advancing live settle marks StationLedgers changed"
    );
    assert_eq!(
        app.world()
            .resource::<StationLedgers>()
            .get(&station_id())
            .unwrap()
            .slots[0]
            .banked_seconds,
        85.0
    );

    // Paused frame with active banked_seconds (85 < 90) and intact inputs: still no-op.
    let tick_paused = app.world().resource_ref::<StationLedgers>().last_changed();
    app.update();
    assert_eq!(
        app.world().resource_ref::<StationLedgers>().last_changed(),
        tick_paused,
        "paused frame with unchanged banked_seconds does not dirty StationLedgers"
    );

    // Complete line_speed_1 while paused: duration drops from 90 s to 81 s, so 85 s lands 1 batch!
    app.world_mut()
        .resource_mut::<PlayerResearch>()
        .done
        .insert(node("line_speed_1"));
    app.update();
    assert_ne!(
        app.world().resource_ref::<StationLedgers>().last_changed(),
        tick_paused,
        "paused research completion landing a batch marks StationLedgers changed"
    );
    assert_eq!(
        app.world()
            .get::<ShipInventory>(station)
            .unwrap()
            .count(&rounds()),
        100,
        "paused research speedup lands the ready batch on the same frame"
    );
    assert_eq!(
        app.world()
            .resource::<StationLedgers>()
            .get(&station_id())
            .unwrap()
            .slots[0]
            .banked_seconds,
        4.0
    );

    // Remove remaining inputs while paused: banked_seconds (4.0) must reset to 0.0 and mark changed.
    let tick_before_clear = app.world().resource_ref::<StationLedgers>().last_changed();
    {
        let mut inv = app.world_mut().get_mut::<ShipInventory>(station).unwrap();
        inv.remove(&iron(), 1);
    }
    app.update();
    assert_ne!(
        app.world().resource_ref::<StationLedgers>().last_changed(),
        tick_before_clear,
        "paused input removal resetting banked_seconds marks StationLedgers changed"
    );
    assert_eq!(
        app.world()
            .resource::<StationLedgers>()
            .get(&station_id())
            .unwrap()
            .slots[0]
            .banked_seconds,
        0.0
    );
}
