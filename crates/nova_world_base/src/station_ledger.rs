//! The station ledger: the books of every station the player owns, settled
//! on read.
//!
//! An owned station keeps one hold and one balance, its root's
//! [`ShipInventory`] and [`ShipCredits`], frozen inside its record off the
//! window. Its [`StationLedger`] adds what those do not hold: the workers
//! it pays ([`WorkerRecord`]: Repeat, the job fee, the run's timetable), its
//! production line (`make`), its keep targets (`keep`), the markets its traders sold
//! at and the settle clock. [`StationLedgers`] holds one per owned station,
//! and a saved world holds them.
//!
//! Nothing ticks per frame. [`settle_ledger`] brings a ledger from its
//! `settled_at` to now in whole steps of
//! [`StationEconomyRule::settle_step_seconds`], over pure arithmetic keyed
//! only by the clock:
//!
//! - Production: the line runs its one recipe (`make`) a batch at a time, from
//!   the station's own hold, for no fee. While the recipe's inputs are short
//!   or its output finds no room, the line banks no time.
//! - Runs, only while the station stands frozen ([`SettleModeType::Frozen`]):
//!   each worker with a timetable starts its run again when Repeat lets it
//!   and the run has work, paying its job fee from the balance, and the run
//!   yields when its timetable ends: a miner's load of ore, a trader's sale
//!   of the surplus at its remembered market and its buy of the KEEP
//!   shortfall there, a patrol nothing. A live station's workers fly their
//!   runs for real (`station_fleet`), which pays the same fee at the same
//!   gate ([`start_run`]).
//!
//! A ledger settles live every step ([`settle_live_ledgers`], production
//! only), when its station thaws ([`settle_thawed_ledgers`], the frozen
//! stretch with its runs; a run still in flight yields at once), and when a
//! [`StationLedgerCommand`] reads it. A frozen station's settle writes
//! through to its record ([`FrozenSectors::station_mut`]); a record a cell
//! job or a save still shares refuses the write, and the command that read
//! it changes nothing.
//!
//! A ledger opens when a station turns owned ([`open_owned_ledgers`]) with
//! no MAKE recipe and the station's market target as its KEEP targets, and
//! closes when the station is destroyed. The station hands its workers over
//! as it opens: each worker assigned to it, live or frozen, joins the books
//! with Repeat on ([`StationLedgers::enlist`]), and a worker the player
//! hired from it ends its hire and stays in the fleet as the player's own
//! ship. [`own_station_workers`] puts each live worker on the books on the
//! player's side and out of its old civilization's market, on the frame
//! after the buy and again when a frozen one thaws. A worker's record goes
//! when it is destroyed.

use std::collections::BTreeMap;

use bevy::prelude::*;
use nova_events::prelude::{EventKind, GameEvent, GeneratedBodyId, Meters3, OnDestroyedEvent};
use nova_gameplay::prelude::{
    apply_visit_trades, job_fee_cr, keep_shortfall, trade_load, Allegiance, GameItems,
    GamePriceTable, GameRecipes, HireContract, ItemDesignId, ItemTradeType, OwnedShipMarker,
    OwnedStationMarker, PlayerFleetMarker, PlayerSpaceshipMarker, PriceTable, RecipeDesign,
    RecipeDesignId, ShipCredits, ShipInventory, SpaceshipRootMarker, StationAdvancement,
    StationAssignment, StationEconomyRule, StationMarker, StationWorkerType, TradeIntent,
    TraderMarket, WorkerRunType, WorldClock,
};
use nova_ship::prelude::{
    cancel_ship_order, hull_price_cr, AIFollow, AISpaceshipMarker, ShipDesignSections,
};
use nova_world::prelude::{FrozenBodyType, FrozenSectors, ThawedAfter};

use crate::jobs::event_subject;

/// The credits the abstract market of a frozen trader's run holds: enough
/// that a remembered market never runs out within one run.
const ABSTRACT_MARKET_CR: u32 = u32::MAX / 2;

/// The books of every station the player owns, by station id. Saved with
/// the world; cleared with the session.
#[derive(Resource, Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct StationLedgers(BTreeMap<GeneratedBodyId, StationLedger>);

impl StationLedgers {
    /// The ledger of station `station`, if it is owned.
    pub fn get(&self, station: &GeneratedBodyId) -> Option<&StationLedger> {
        self.0.get(station)
    }

    /// The ledger of station `station`, to change.
    pub(crate) fn get_mut(&mut self, station: &GeneratedBodyId) -> Option<&mut StationLedger> {
        self.0.get_mut(station)
    }

    /// Every ledger, in station order.
    pub fn iter(&self) -> impl Iterator<Item = (&GeneratedBodyId, &StationLedger)> {
        self.0.iter()
    }

    /// Whether no station is owned.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Open the ledger of station `station` at `ledger`, unless it has one.
    /// Returns whether it opened.
    pub fn open(&mut self, station: GeneratedBodyId, ledger: StationLedger) -> bool {
        if self.0.contains_key(&station) {
            return false;
        }
        self.0.insert(station, ledger);
        true
    }

    /// Put worker `worker` on station `station`'s books with Repeat on and
    /// no run started yet. The worker flies for the station by its
    /// [`StationAssignment`](nova_gameplay::prelude::StationAssignment); the
    /// record is what its runs cost. Returns `false` when the station has no
    /// ledger. A worker already on the books keeps its record.
    pub fn enlist(&mut self, station: &GeneratedBodyId, worker: GeneratedBodyId) -> bool {
        let Some(ledger) = self.0.get_mut(station) else {
            return false;
        };
        ledger
            .workers
            .entry(worker)
            .or_insert_with(WorkerRecord::new);
        true
    }

    /// Replace every ledger with a saved world's.
    pub(crate) fn restore(&mut self, saved: StationLedgers) {
        self.0 = saved.0;
    }

    /// Drop every ledger.
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

/// One owned station's books beside its hold and balance.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StationLedger {
    /// The play seconds the ledger is settled to.
    pub settled_at: f64,
    /// The workers the station pays, by worker id.
    pub workers: BTreeMap<GeneratedBodyId, WorkerRecord>,
    /// The recipe the production line runs; `None` stops the line.
    pub make: Option<RecipeDesignId>,
    /// The stock the station keeps of each item: its traders sell what is
    /// over it and buy what is short of it.
    pub keep: BTreeMap<ItemDesignId, u32>,
    /// Play seconds the line banked toward its next batch.
    pub line_seconds: f64,
    /// The markets the station's traders sold at, by market id, as they
    /// last saw them: a frozen trader's run trades here.
    pub markets: BTreeMap<GeneratedBodyId, MarketMemory>,
}

impl StationLedger {
    /// A ledger opened at `now` with no worker, no recipe on its line and
    /// `keep` as its keep targets.
    pub fn open(now: f64, keep: BTreeMap<ItemDesignId, u32>) -> Self {
        Self {
            settled_at: now,
            workers: BTreeMap::new(),
            make: None,
            keep,
            line_seconds: 0.0,
            markets: BTreeMap::new(),
        }
    }

    /// How far the line is through its batch at play second `now`, 0 to 1:
    /// the banked time plus the time since the last settle, over the
    /// recipe's duration. 0 while the line runs nothing or the station's
    /// hold (`hold`) lacks a batch's inputs or its output's room. The
    /// Stations tab reads it between settles, so its state moves each frame.
    pub fn line_progress(
        &self,
        hold: &ShipInventory,
        now: f64,
        recipes: &GameRecipes,
        items: &GameItems,
    ) -> f32 {
        let Some(recipe) = self.make.as_ref().and_then(|id| recipes.get(id)) else {
            return 0.0;
        };
        if !batch_fits(recipe, hold, items) {
            return 0.0;
        }
        let banked = self.line_seconds + (now - self.settled_at).max(0.0);
        let duration = f64::from(recipe.duration_secs).max(f64::EPSILON);
        (banked / duration).fract() as f32
    }
}

/// What one worker of an owned station costs and how its run goes while
/// the station stands frozen.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkerRecord {
    /// When a run ends, the same run starts again and pays again. Off, the
    /// worker docks and idles for free after its run.
    pub repeat: bool,
    /// A run of this job started: with Repeat off no other one does.
    pub ran: bool,
    /// The last start found the balance short of the fee: the worker waits
    /// docked and tries again.
    pub short: bool,
    /// The job fee of one run, from its last live start.
    pub fee_cr: u32,
    /// Its run's timetable, from its last live start; `None` before one.
    pub run: Option<AbstractRun>,
    /// A run started while the station stood frozen ends then, in play
    /// seconds.
    pub busy_until: Option<f64>,
}

impl WorkerRecord {
    /// A ship the player assigned with one run paid for, `fee_cr`, and
    /// Repeat off: it flies that run and idles after it.
    pub fn assigned(fee_cr: u32) -> Self {
        Self {
            repeat: false,
            ran: true,
            fee_cr,
            ..Self::new()
        }
    }

    /// A worker new to the books: Repeat on, no run started.
    pub fn new() -> Self {
        Self {
            repeat: true,
            ran: false,
            short: false,
            fee_cr: 0,
            run: None,
            busy_until: None,
        }
    }
}

impl Default for WorkerRecord {
    fn default() -> Self {
        Self::new()
    }
}

/// One run as a frozen station's settle counts it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AbstractRun {
    /// Play seconds from its start to its yield.
    pub seconds: f64,
    /// What it yields.
    pub work: AbstractWorkType,
}

/// What a frozen station's run yields at its end.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum AbstractWorkType {
    /// `load` of `ore`, what fits the station's hold.
    Mine {
        /// The ore its rock yields.
        ore: ItemDesignId,
        /// The units one full hold carries.
        load: u32,
    },
    /// A trip to `market` with `room_g` of hold: the surplus it takes, sold,
    /// and the KEEP shortfall it sells, bought.
    Trade {
        /// The remembered market.
        market: GeneratedBodyId,
        /// The worker's hold capacity.
        room_g: u32,
    },
    /// A patrol shift: nothing.
    Patrol,
}

/// A market as a trader of the station last saw it.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MarketMemory {
    /// What it keeps and prices by.
    pub market: TraderMarket,
    /// It deals in no contraband.
    pub lawful: bool,
    /// Its stock, changed by every frozen trade there.
    pub stock: BTreeMap<ItemDesignId, u32>,
}

/// How a settle treats the station's workers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SettleModeType {
    /// The station is live: its workers fly their runs, so only the line
    /// runs.
    Live,
    /// The station stands frozen: its workers' runs run by their timetables.
    Frozen,
}

/// The catalogs a settle reads.
#[derive(Clone, Copy)]
pub struct SettleWorld<'a> {
    /// The item catalog.
    pub items: &'a GameItems,
    /// The recipe catalog.
    pub recipes: &'a GameRecipes,
    /// The price table and its station economy rule.
    pub table: &'a PriceTable,
}

/// What one settle did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SettleReport {
    /// Whole steps settled.
    pub steps: u32,
    /// Production batches made.
    pub batches: u32,
    /// Runs started.
    pub runs: u32,
    /// Job fees paid.
    pub fees_cr: u64,
    /// Credits frozen trade runs earned.
    pub sold_cr: u64,
    /// Credits frozen trade runs spent on the KEEP shortfall.
    pub bought_cr: u64,
}

/// What a run start gate decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStartType {
    /// The run starts; its fee left the balance.
    Started {
        /// The fee paid.
        fee_cr: u32,
    },
    /// Repeat is off and a run of the job already started: the worker idles.
    Off,
    /// The balance is short of the fee: the run does not start.
    Short,
}

/// The gate a run of `record` passes to start: Repeat on or no run of the
/// job yet, and a balance (`credits`) that covers the fee. A start takes
/// the fee off the balance; a short balance marks the record short and
/// moves nothing.
pub fn start_run(record: &mut WorkerRecord, credits: &mut u32) -> RunStartType {
    if record.ran && !record.repeat {
        return RunStartType::Off;
    }
    if *credits < record.fee_cr {
        record.short = true;
        return RunStartType::Short;
    }
    *credits -= record.fee_cr;
    record.ran = true;
    record.short = false;
    RunStartType::Started {
        fee_cr: record.fee_cr,
    }
}

/// The timetable of a mining run from a station at `home` to a rock at
/// `rock`: both legs at the worker cruise, the cut and the unload; it
/// yields `load` of `ore`.
pub fn mine_run(
    rule: &StationEconomyRule,
    home: Meters3,
    rock: Meters3,
    ore: ItemDesignId,
    load: u32,
) -> AbstractRun {
    AbstractRun {
        seconds: legs_seconds(rule, home, rock)
            + f64::from(rule.mine_seconds)
            + f64::from(rule.unload_seconds),
        work: AbstractWorkType::Mine { ore, load },
    }
}

/// The timetable of a trade trip from a station at `home` to `market` at
/// `at`: both legs at the worker cruise and a stay at each end.
pub fn trade_run(
    rule: &StationEconomyRule,
    home: Meters3,
    (market, at): (GeneratedBodyId, Meters3),
    room_g: u32,
) -> AbstractRun {
    AbstractRun {
        seconds: legs_seconds(rule, home, at) + 2.0 * f64::from(rule.unload_seconds),
        work: AbstractWorkType::Trade { market, room_g },
    }
}

/// The timetable of a patrol shift and its stay home.
pub fn patrol_run(rule: &StationEconomyRule) -> AbstractRun {
    AbstractRun {
        seconds: f64::from(rule.patrol_shift_seconds) + f64::from(rule.unload_seconds),
        work: AbstractWorkType::Patrol,
    }
}

/// Both legs between `from` and `to` at the worker cruise, in seconds.
fn legs_seconds(rule: &StationEconomyRule, from: Meters3, to: Meters3) -> f64 {
    2.0 * f64::from(from.distance(to).get()) / f64::from(rule.worker_cruise_mps)
}

/// Settle `ledger` to `now` over the station's `hold` and `credits`. See
/// the module docs for what a step does.
///
/// # Panics
///
/// When `now` is before the ledger's `settled_at`: the play clock never
/// runs backwards.
pub fn settle_ledger(
    ledger: &mut StationLedger,
    hold: &mut ShipInventory,
    credits: &mut u32,
    now: f64,
    world: SettleWorld<'_>,
    mode: SettleModeType,
) -> SettleReport {
    assert!(
        now >= ledger.settled_at,
        "station ledger: settling to {now} s, before its settle clock {} s",
        ledger.settled_at
    );
    let step = f64::from(world.table.stations.settle_step_seconds);
    let mut report = SettleReport::default();
    while ledger.settled_at + step <= now {
        let at = ledger.settled_at + step;
        produce(ledger, hold, step, world, &mut report);
        if mode == SettleModeType::Frozen {
            run_workers(ledger, hold, credits, at, world, &mut report);
        }
        ledger.settled_at = at;
        report.steps += 1;
    }
    report
}

/// End every frozen run still in flight at once, with its yield: the
/// station thawed, and its workers fly live from here.
pub fn finish_frozen_runs(
    ledger: &mut StationLedger,
    hold: &mut ShipInventory,
    credits: &mut u32,
    world: SettleWorld<'_>,
) -> SettleReport {
    let mut report = SettleReport::default();
    let StationLedger {
        workers,
        keep,
        markets,
        ..
    } = ledger;
    for worker in workers.values_mut() {
        if worker.busy_until.take().is_some() {
            if let Some(run) = &worker.run {
                yield_run(run, keep, markets, hold, credits, world, &mut report);
            }
        }
    }
    report
}

/// Run the line for `dt` seconds: bank the time, then make each batch of
/// the MAKE recipe the banked time covers.
fn produce(
    ledger: &mut StationLedger,
    hold: &mut ShipInventory,
    dt: f64,
    world: SettleWorld<'_>,
    report: &mut SettleReport,
) {
    let Some(id) = &ledger.make else {
        ledger.line_seconds = 0.0;
        return;
    };
    let recipe = world.recipes.design(id);
    let duration = f64::from(recipe.duration_secs);
    ledger.line_seconds += dt;
    loop {
        if !batch_fits(recipe, hold, world.items) {
            // Nothing to run: the line banks no time while it waits.
            ledger.line_seconds = 0.0;
            return;
        }
        if ledger.line_seconds < duration {
            return;
        }
        ledger.line_seconds -= duration;
        for (item, count) in &recipe.inputs {
            hold.remove(item, *count);
        }
        hold.add(world.items, &recipe.output.0, recipe.output.1);
        report.batches += 1;
    }
}

/// Whether `hold` covers one batch of `recipe` and has room for its output
/// once the inputs leave.
fn batch_fits(recipe: &RecipeDesign, hold: &ShipInventory, items: &GameItems) -> bool {
    let mut need: BTreeMap<&ItemDesignId, u32> = BTreeMap::new();
    for (item, count) in &recipe.inputs {
        *need.entry(item).or_insert(0) += count;
    }
    if need.iter().any(|(item, count)| hold.count(item) < *count) {
        return false;
    }
    let freed: u64 = need
        .iter()
        .map(|(item, count)| items.design(item).stack_mass_g(*count))
        .sum();
    let output = items.design(&recipe.output.0).stack_mass_g(recipe.output.1);
    output <= u64::from(hold.free_g(items)) + freed
}

/// One step of a frozen station's runs at play second `at`: yield each run
/// that ended, then start each run its gate lets start.
fn run_workers(
    ledger: &mut StationLedger,
    hold: &mut ShipInventory,
    credits: &mut u32,
    at: f64,
    world: SettleWorld<'_>,
    report: &mut SettleReport,
) {
    let StationLedger {
        workers,
        keep,
        markets,
        ..
    } = ledger;
    for worker in workers.values_mut() {
        if let Some(end) = worker.busy_until {
            if end > at {
                continue;
            }
            worker.busy_until = None;
            if let Some(run) = &worker.run {
                yield_run(run, keep, markets, hold, credits, world, report);
            }
        }
        let Some(run) = worker.run.clone() else {
            continue;
        };
        if !has_work(&run, keep, markets, hold, world) {
            continue;
        }
        if let RunStartType::Started { fee_cr } = start_run(worker, credits) {
            worker.busy_until = Some(at + run.seconds);
            report.runs += 1;
            report.fees_cr += u64::from(fee_cr);
        }
    }
}

/// Whether `run` has work to start: room for one unit of a miner's ore, a
/// trip that sells or buys anything, or a patrol shift.
fn has_work(
    run: &AbstractRun,
    keep: &BTreeMap<ItemDesignId, u32>,
    markets: &BTreeMap<GeneratedBodyId, MarketMemory>,
    hold: &ShipInventory,
    world: SettleWorld<'_>,
) -> bool {
    match &run.work {
        AbstractWorkType::Mine { ore, .. } => {
            hold.free_g(world.items) >= world.items.design(ore).mass_g
        }
        AbstractWorkType::Trade { market, room_g } => {
            let Some(memory) = markets.get(market) else {
                return false;
            };
            let stock = market_hold(world.items, memory);
            let sells = !trade_load(
                world.items,
                world.table,
                (hold, keep),
                (&stock, &memory.market),
                *room_g,
            )
            .is_empty();
            sells
                || keep_shortfall(hold, keep)
                    .iter()
                    .any(|(item, _)| stock.count(item) > 0)
        }
        AbstractWorkType::Patrol => true,
    }
}

/// The yield of `run` at its end, into the station's `hold` and `credits`.
fn yield_run(
    run: &AbstractRun,
    keep: &BTreeMap<ItemDesignId, u32>,
    markets: &mut BTreeMap<GeneratedBodyId, MarketMemory>,
    hold: &mut ShipInventory,
    credits: &mut u32,
    world: SettleWorld<'_>,
    report: &mut SettleReport,
) {
    match &run.work {
        AbstractWorkType::Mine { ore, load } => {
            let room = hold.free_g(world.items) / world.items.design(ore).mass_g.max(1);
            let count = (*load).min(room);
            if count > 0 {
                hold.add(world.items, ore, count);
            }
        }
        AbstractWorkType::Trade { market, room_g } => {
            if let Some(memory) = markets.get_mut(market) {
                trade_frozen(keep, memory, *room_g, hold, credits, world, report);
            }
        }
        AbstractWorkType::Patrol => {}
    }
}

/// The remembered market's stock as a hold with room for any trade.
fn market_hold(items: &GameItems, memory: &MarketMemory) -> ShipInventory {
    ShipInventory::new(
        items,
        u32::MAX,
        memory
            .stock
            .iter()
            .map(|(item, count)| (item.clone(), *count)),
    )
}

/// A frozen trade trip at `memory`: sell the station's surplus the market
/// takes, up to `room_g`, the price into the balance; then buy the KEEP
/// shortfall the market holds, up to `room_g` and the station's room, at
/// its ask from the balance. The market's stock changes with both.
fn trade_frozen(
    keep: &BTreeMap<ItemDesignId, u32>,
    memory: &mut MarketMemory,
    room_g: u32,
    hold: &mut ShipInventory,
    credits: &mut u32,
    world: SettleWorld<'_>,
    report: &mut SettleReport,
) {
    let items = world.items;
    let mut stock = market_hold(items, memory);
    let mut market_cr = ABSTRACT_MARKET_CR;
    let load = trade_load(
        items,
        world.table,
        (hold, keep),
        (&stock, &memory.market),
        room_g,
    );
    let mut cargo = ShipInventory::new(items, room_g, []);
    for (item, count) in &load {
        hold.remove(item, *count);
        cargo.add(items, item, *count);
    }
    let sells: Vec<TradeIntent> = load
        .into_iter()
        .map(|(item, quantity)| TradeIntent {
            item,
            side: ItemTradeType::Sell,
            quantity,
            limit_cr: 0,
        })
        .collect();
    let mut earned = 0;
    apply_visit_trades(
        items,
        world.table,
        &memory.market,
        memory.lawful,
        &sells,
        &mut cargo,
        &mut earned,
        &mut stock,
        &mut market_cr,
    );
    // What did not sell goes back where it came from.
    for (item, count) in cargo
        .stacks()
        .map(|(item, count)| (item.clone(), count))
        .collect::<Vec<_>>()
    {
        hold.add(items, &item, count);
    }
    *credits = credits.saturating_add(earned);
    report.sold_cr += u64::from(earned);

    let buys: Vec<TradeIntent> = keep_shortfall(hold, keep)
        .into_iter()
        .map(|(item, quantity)| TradeIntent {
            item,
            side: ItemTradeType::Buy,
            quantity,
            limit_cr: u32::MAX,
        })
        .collect();
    let mut cargo = ShipInventory::new(items, room_g.min(hold.free_g(items)), []);
    let before = *credits;
    apply_visit_trades(
        items,
        world.table,
        &memory.market,
        memory.lawful,
        &buys,
        &mut cargo,
        credits,
        &mut stock,
        &mut market_cr,
    );
    for (item, count) in cargo.stacks() {
        hold.add(items, item, count);
    }
    report.bought_cr += u64::from(before - *credits);
    memory.stock = stock
        .stacks()
        .map(|(item, count)| (item.clone(), count))
        .collect();
}

/// A request to change an owned station's books. Each one settles the
/// station first; a refusal changes nothing and logs a warning.
#[derive(Message, Clone, Debug, PartialEq)]
pub enum StationLedgerCommand {
    /// Move `credits_cr` from the player ship's balance to the station's;
    /// a negative amount moves it back. Works from anywhere.
    Transfer {
        /// The station.
        station: GeneratedBodyId,
        /// Credits into the station; negative out of it.
        credits_cr: i64,
    },
    /// Turn worker `worker`'s Repeat on or off.
    Repeat {
        /// The station.
        station: GeneratedBodyId,
        /// The worker on its books.
        worker: GeneratedBodyId,
        /// Repeat on.
        on: bool,
    },
    /// Keep `count` of `item`; zero keeps none.
    Keep {
        /// The station.
        station: GeneratedBodyId,
        /// A known item.
        item: ItemDesignId,
        /// The stock to keep.
        count: u32,
    },
    /// Run `recipe` on the production line; `None` stops it.
    Make {
        /// The station.
        station: GeneratedBodyId,
        /// A known recipe the station runs: a station recipe needs the
        /// station's advancement.
        recipe: Option<RecipeDesignId>,
    },
    /// Settle the books and change nothing: the Ships and Stations tabs read a
    /// station this way when it opens or picks it.
    Settle {
        /// The station.
        station: GeneratedBodyId,
    },
    /// Put the player's own fleet ship `ship` on the station's roster with
    /// `run`, Repeat off, and pay one run's job fee from the station's
    /// balance now. The ship leaves the fleet and flies the run for the
    /// station; with Repeat off it docks home and idles after it.
    Assign {
        /// The station.
        station: GeneratedBodyId,
        /// A live fleet escort the player owns, under a generated id.
        ship: Entity,
        /// The run it flies, for this station.
        run: WorkerRunType,
    },
}

impl StationLedgerCommand {
    /// The station the command reads.
    pub fn station(&self) -> &GeneratedBodyId {
        match self {
            Self::Transfer { station, .. }
            | Self::Repeat { station, .. }
            | Self::Keep { station, .. }
            | Self::Make { station, .. }
            | Self::Settle { station }
            | Self::Assign { station, .. } => station,
        }
    }
}

/// The ledger systems: open, settle and command. `StationFleetPlugin` adds
/// them; `NovaWorldBasePlugin` orders them after `Retire`, so a station
/// thawed this frame is on hand, and before [`StationFleetSystems`], so a
/// run start reads settled books.
///
/// [`StationFleetSystems`]: crate::station_fleet::StationFleetSystems
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct StationLedgerSystems;

/// Register the ledger: the resource, the command, the systems and the
/// loss observer.
pub(crate) fn build(app: &mut App) {
    app.init_resource::<StationLedgers>();
    app.add_message::<StationLedgerCommand>();
    app.add_systems(
        Update,
        (
            open_owned_ledgers,
            own_station_workers,
            settle_thawed_ledgers,
            settle_live_ledgers,
            apply_station_ledger_commands,
        )
            .chain()
            .in_set(StationLedgerSystems),
    );
    app.configure_sets(Update, StationLedgerSystems.run_if(content_loaded));
    app.add_observer(close_ledgers_on_loss);
}

/// The item catalog, the recipes and the price table are loaded: the menu
/// runs `Update` before the assets load, and no book opens or settles
/// without them. The content load inserts all three together.
fn content_loaded(
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    table: Option<Res<GamePriceTable>>,
) -> bool {
    items.is_some() && recipes.is_some() && table.is_some()
}

/// The owned stations as the ledger reads them live.
type OwnedStations<'w, 's> = Query<
    'w,
    's,
    (
        &'static GeneratedBodyId,
        &'static mut ShipInventory,
        &'static mut ShipCredits,
        Option<&'static StationAdvancement>,
    ),
    (With<StationMarker>, With<OwnedStationMarker>),
>;

/// Open a ledger for each station that turned owned and has none: no MAKE
/// recipe, its market's target as its KEEP targets, and its workers handed
/// over. Every live or frozen ship assigned to the station joins the books
/// with Repeat on. A fleet escort the player hired from it ends its hire
/// and stays in the fleet as the player's own ship, off the station's
/// roster. A station whose books are open already, as a fixture opens
/// them, hands nothing over again.
///
/// # Panics
///
/// On a frozen worker whose id is no generated body id: only the generator
/// assigns workers, under generated ids.
#[expect(
    clippy::type_complexity,
    reason = "the worker query reads the hire and fleet markers"
)]
pub(crate) fn open_owned_ledgers(
    mut commands: Commands,
    clock: Res<WorldClock>,
    mut ledgers: ResMut<StationLedgers>,
    stations: Query<
        (&GeneratedBodyId, Option<&TraderMarket>),
        (Added<OwnedStationMarker>, With<StationMarker>),
    >,
    workers: Query<
        (
            Entity,
            &GeneratedBodyId,
            &StationAssignment,
            Has<PlayerFleetMarker>,
        ),
        Without<StationMarker>,
    >,
    frozen: Option<Res<FrozenSectors>>,
) {
    for (id, market) in &stations {
        let keep = market
            .map(|market| market.target.clone())
            .unwrap_or_default();
        if !ledgers.open(id.clone(), StationLedger::open(clock.play_seconds, keep)) {
            continue;
        }
        info!(
            "station ledger: '{id}' opens its books at {:.1} s of play",
            clock.play_seconds
        );
        for (worker, worker_id, assignment, fleet) in &workers {
            if assignment.station != *id {
                continue;
            }
            if fleet {
                info!("station ledger: '{worker_id}' of '{id}' ends its hire and stays yours");
                commands
                    .entity(worker)
                    .remove::<(HireContract, StationAssignment, TraderMarket)>()
                    .insert(OwnedShipMarker);
                continue;
            }
            ledgers.enlist(id, worker_id.clone());
        }
        let frozen_workers: Vec<GeneratedBodyId> = frozen
            .iter()
            .flat_map(|frozen| frozen.iter())
            .flat_map(|(_, record)| record.each_body())
            .filter_map(|body| match body.body() {
                FrozenBodyType::Ship(ship)
                    if ship
                        .assignment()
                        .is_some_and(|assignment| assignment.station == *id) =>
                {
                    body.id()
                }
                _ => None,
            })
            .map(|worker| {
                worker.parse().unwrap_or_else(|_| {
                    panic!("station ledger: the frozen worker '{worker}' of '{id}' has no generated id")
                })
            })
            .collect();
        for worker in frozen_workers {
            ledgers.enlist(id, worker);
        }
        let taken = ledgers.get(id).map_or(0, |ledger| ledger.workers.len());
        info!("station ledger: '{id}' takes over {taken} workers");
    }
}

/// Put each live worker on an owned station's books on the player's side
/// and out of its old civilization's market: its civilization no longer
/// sets its side, and its loss is no offence. A worker the books do not
/// name is left alone (`drive_worker_runs` drops its assignment). A worker
/// frozen this way keeps it; one frozen before the buy is put right as it
/// thaws.
pub(crate) fn own_station_workers(
    mut commands: Commands,
    ledgers: Res<StationLedgers>,
    workers: Query<
        (Entity, &GeneratedBodyId, &StationAssignment),
        (
            With<TraderMarket>,
            Without<StationMarker>,
            Without<PlayerFleetMarker>,
        ),
    >,
) {
    if ledgers.is_empty() {
        return;
    }
    for (worker, id, assignment) in &workers {
        let booked = ledgers
            .get(&assignment.station)
            .is_some_and(|ledger| ledger.workers.contains_key(id));
        if booked {
            commands
                .entity(worker)
                .remove::<TraderMarket>()
                .insert(Allegiance::Player);
        }
    }
}

/// Settle the ledger of each owned station whose hold and balance landed
/// after a thaw over the stretch it stood frozen, its runs included, then
/// end its runs still in flight with their yield.
pub(crate) fn settle_thawed_ledgers(
    clock: Res<WorldClock>,
    items: Res<GameItems>,
    recipes: Res<GameRecipes>,
    table: Res<GamePriceTable>,
    mut ledgers: ResMut<StationLedgers>,
    mut stations: Query<
        (&GeneratedBodyId, &mut ShipInventory, &mut ShipCredits),
        (
            With<StationMarker>,
            With<OwnedStationMarker>,
            With<ThawedAfter>,
            Or<(Added<ShipInventory>, Added<ShipCredits>)>,
        ),
    >,
) {
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        table: &table.0,
    };
    for (id, mut hold, mut credits) in &mut stations {
        let Some(ledger) = ledgers.get_mut(id) else {
            continue;
        };
        let mut report = settle_ledger(
            ledger,
            &mut hold,
            &mut credits.0,
            clock.play_seconds,
            world,
            SettleModeType::Frozen,
        );
        let ended = finish_frozen_runs(ledger, &mut hold, &mut credits.0, world);
        report.sold_cr += ended.sold_cr;
        report.bought_cr += ended.bought_cr;
        info!("station ledger: '{id}' thaws settled: {report:?}");
    }
}

/// Settle the line of each live owned station a whole step is due for.
pub(crate) fn settle_live_ledgers(
    clock: Res<WorldClock>,
    items: Res<GameItems>,
    recipes: Res<GameRecipes>,
    table: Res<GamePriceTable>,
    mut ledgers: ResMut<StationLedgers>,
    mut stations: OwnedStations,
) {
    if ledgers.is_empty() {
        return;
    }
    let step = f64::from(table.0.stations.settle_step_seconds);
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        table: &table.0,
    };
    for (id, mut hold, mut credits, _) in &mut stations {
        let Some(ledger) = ledgers.get_mut(id) else {
            continue;
        };
        if clock.play_seconds - ledger.settled_at < step {
            continue;
        }
        settle_ledger(
            ledger,
            &mut hold,
            &mut credits.0,
            clock.play_seconds,
            world,
            SettleModeType::Live,
        );
    }
}

/// Apply each [`StationLedgerCommand`]: settle the station, live or frozen,
/// then change its books. A refusal changes nothing.
#[expect(
    clippy::too_many_arguments,
    reason = "the books live and frozen, the player's balance and the catalogs, read as one"
)]
pub(crate) fn apply_station_ledger_commands(
    mut commands_in: MessageReader<StationLedgerCommand>,
    mut commands: Commands,
    clock: Res<WorldClock>,
    items: Res<GameItems>,
    recipes: Res<GameRecipes>,
    table: Res<GamePriceTable>,
    mut ledgers: ResMut<StationLedgers>,
    mut stations: OwnedStations,
    mut frozen: Option<ResMut<FrozenSectors>>,
    mut player: Query<
        &mut ShipCredits,
        (
            With<PlayerSpaceshipMarker>,
            With<SpaceshipRootMarker>,
            Without<StationMarker>,
        ),
    >,
    fleet: AssignableShips,
) {
    let recipes = &*recipes;
    let world = SettleWorld {
        items: &items,
        recipes,
        table: &table.0,
    };
    let now = clock.play_seconds;
    for command in commands_in.read() {
        let id = command.station();
        let Some(ledger) = ledgers.get_mut(id) else {
            warn!("station ledger: {command:?} refused: '{id}' is not an owned station");
            continue;
        };
        let live = stations.iter_mut().find(|(station, ..)| *station == id);
        let (mut hold, mut credits, advancement, mode) = match live {
            Some((_, hold, credits, advancement)) => (
                Books::Live(hold),
                CreditsRef::Live(credits),
                advancement.map(|advancement| advancement.0),
                SettleModeType::Live,
            ),
            None => {
                let Some(record) = frozen
                    .as_deref_mut()
                    .and_then(|frozen| frozen.station_mut(&id.to_string()))
                else {
                    warn!(
                        "station ledger: {command:?} refused: '{id}' is neither live nor in a \
                         frozen record it may change"
                    );
                    continue;
                };
                let advancement = record.advancement();
                let (hold, credits) = record.ship_mut().books_mut();
                (
                    Books::Frozen(hold),
                    CreditsRef::Frozen(credits),
                    Some(advancement),
                    SettleModeType::Frozen,
                )
            }
        };
        settle_ledger(ledger, hold.get(), credits.get(), now, world, mode);
        match command {
            StationLedgerCommand::Transfer { credits_cr, .. } => {
                let Ok(mut own) = player.single_mut() else {
                    warn!("station ledger: {command:?} refused: no player ship");
                    continue;
                };
                match transfer_credits(&mut own.0, credits.get(), *credits_cr) {
                    Ok(()) => info!(
                        "station ledger: '{id}' balance {} cr after a transfer of {credits_cr} cr",
                        *credits.get()
                    ),
                    Err(reason) => warn!("station ledger: {command:?} refused: {reason}"),
                }
            }
            StationLedgerCommand::Repeat { worker, on, .. } => {
                match ledger.workers.get_mut(worker) {
                    Some(record) => record.repeat = *on,
                    None => {
                        warn!("station ledger: {command:?} refused: '{worker}' is not on its books")
                    }
                }
            }
            StationLedgerCommand::Keep { item, count, .. } => {
                if items.get(item).is_none() {
                    warn!("station ledger: {command:?} refused: no item '{item}'");
                } else if *count == 0 {
                    ledger.keep.remove(item);
                } else {
                    ledger.keep.insert(item.clone(), *count);
                }
            }
            StationLedgerCommand::Make {
                recipe: wanted, ..
            } => match wanted
                .as_ref()
                .and_then(|id| make_fault(recipes, id, advancement))
            {
                Some(fault) => warn!("station ledger: {command:?} refused: {fault}"),
                None => {
                    if ledger.make != *wanted {
                        ledger.make.clone_from(wanted);
                        ledger.line_seconds = 0.0;
                    }
                }
            },
            StationLedgerCommand::Settle { .. } => {}
            StationLedgerCommand::Assign { ship, run, .. } => {
                let Some((worker, fee_cr)) = fleet.assignable(*ship, &items, &table.0) else {
                    warn!(
                        "station ledger: {command:?} refused: {ship:?} is no live fleet ship of \
                         the player's own under a generated id"
                    );
                    continue;
                };
                if ledger.workers.contains_key(&worker) {
                    warn!("station ledger: {command:?} refused: '{worker}' is on its books");
                    continue;
                }
                let balance = credits.get();
                if *balance < fee_cr {
                    warn!(
                        "station ledger: {command:?} refused: {} cr is short of the {fee_cr} cr \
                         fee",
                        *balance
                    );
                    continue;
                }
                *balance -= fee_cr;
                ledger
                    .workers
                    .insert(worker.clone(), WorkerRecord::assigned(fee_cr));
                let ship = *ship;
                commands.queue(move |world: &mut World| cancel_ship_order(world, ship));
                commands
                    .entity(ship)
                    .remove::<(PlayerFleetMarker, AIFollow, OwnedShipMarker, HireContract)>()
                    .insert((
                        StationAssignment {
                            station: id.clone(),
                            run: run.clone(),
                        },
                        Allegiance::Player,
                    ));
                info!(
                    "station ledger: '{worker}' joins the roster of '{id}' for one run, fee \
                     {fee_cr} cr, {} cr left",
                    *balance
                );
            }
        }
    }
}

/// The player's own fleet ships a [`StationLedgerCommand::Assign`] may put
/// on a roster.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct AssignableShips<'w, 's> {
    ships: Query<
        'w,
        's,
        (&'static GeneratedBodyId, &'static ShipDesignSections),
        (
            With<PlayerFleetMarker>,
            With<OwnedShipMarker>,
            With<AISpaceshipMarker>,
            Without<StationAssignment>,
            Without<StationMarker>,
        ),
    >,
}

impl AssignableShips<'_, '_> {
    /// The id of `ship` and one run's job fee, when it is a live fleet ship
    /// the player owns, flown by its AI, under a generated id.
    fn assignable(
        &self,
        ship: Entity,
        items: &GameItems,
        table: &PriceTable,
    ) -> Option<(GeneratedBodyId, u32)> {
        let (id, sections) = self.ships.get(ship).ok()?;
        let hull_cr = hull_price_cr(
            items,
            sections.0.iter().map(|section| &section.config.base.build),
        );
        Some((id.clone(), job_fee_cr(&table.stations, hull_cr)))
    }
}

/// The run a ship assigned to station `station` as a `worker` flies, from
/// the runs its roster peers fly (`peers`): a miner cuts at a peer miner's
/// site and a patrol flies a peer patrol's loop; a trader needs no peer.
/// `None` when no peer flies a run of that kind.
pub fn roster_run<'a>(
    worker: StationWorkerType,
    peers: impl IntoIterator<Item = &'a WorkerRunType>,
) -> Option<WorkerRunType> {
    match worker {
        StationWorkerType::Trader => Some(WorkerRunType::Trade),
        StationWorkerType::Miner => peers
            .into_iter()
            .find(|run| matches!(run, WorkerRunType::Mine { .. }))
            .cloned(),
        StationWorkerType::Patrol => peers
            .into_iter()
            .find(|run| matches!(run, WorkerRunType::Patrol { .. }))
            .cloned(),
    }
}

/// A station's hold, live or in its frozen record.
enum Books<'a> {
    Live(Mut<'a, ShipInventory>),
    Frozen(&'a mut ShipInventory),
}

impl Books<'_> {
    fn get(&mut self) -> &mut ShipInventory {
        match self {
            Self::Live(hold) => hold,
            Self::Frozen(hold) => hold,
        }
    }
}

/// A station's balance, live or in its frozen record.
enum CreditsRef<'a> {
    Live(Mut<'a, ShipCredits>),
    Frozen(&'a mut u32),
}

impl CreditsRef<'_> {
    fn get(&mut self) -> &mut u32 {
        match self {
            Self::Live(credits) => &mut credits.0,
            Self::Frozen(credits) => credits,
        }
    }
}

/// Move `credits_cr` from `player` to `station`, or back when negative.
/// Refused, changing nothing, when the giver is short or the taker would
/// pass `u32::MAX`.
pub fn transfer_credits(
    player: &mut u32,
    station: &mut u32,
    credits_cr: i64,
) -> Result<(), String> {
    let amount = u32::try_from(credits_cr.unsigned_abs())
        .map_err(|_| format!("{credits_cr} cr is past any balance"))?;
    let (from, into) = if credits_cr >= 0 {
        (player, station)
    } else {
        (station, player)
    };
    if *from < amount {
        return Err(format!(
            "the giver holds {} cr, short of {amount} cr",
            *from
        ));
    }
    let Some(sum) = into.checked_add(amount) else {
        return Err(format!("the taker's {} cr would overflow", *into));
    };
    *from -= amount;
    *into = sum;
    Ok(())
}

/// Why `id` may not run on a line at a station of `advancement`, if it may
/// not: an unknown recipe, or a station recipe whose floor the station does
/// not reach.
fn make_fault(
    recipes: &GameRecipes,
    id: &RecipeDesignId,
    advancement: Option<f32>,
) -> Option<String> {
    match recipes.get(id) {
        None => Some(format!("no recipe '{id}'")),
        Some(recipe) if !recipe.site.runs_at(advancement) => Some(format!(
            "the station's advancement does not reach recipe '{id}'"
        )),
        Some(_) => None,
    }
}

/// Close the ledger of a destroyed station, and take a destroyed worker
/// off its station's books.
pub(crate) fn close_ledgers_on_loss(event: On<GameEvent>, mut ledgers: ResMut<StationLedgers>) {
    if event.name() != OnDestroyedEvent::name() {
        return;
    }
    let Some(subject) = event_subject(&event) else {
        return;
    };
    let closed: Vec<GeneratedBodyId> = ledgers
        .0
        .keys()
        .filter(|id| id.to_string() == subject)
        .cloned()
        .collect();
    for id in closed {
        warn!("station ledger: '{id}' was destroyed; its books close");
        ledgers.0.remove(&id);
    }
    for ledger in ledgers.0.values_mut() {
        ledger
            .workers
            .retain(|worker, _| worker.to_string() != subject);
    }
}

/// Forget every ledger on every frame `Cleanup` drops the frozen ledger.
pub(crate) fn clear_station_ledgers(mut ledgers: ResMut<StationLedgers>) {
    if !ledgers.is_empty() {
        ledgers.clear();
    }
}

#[cfg(test)]
mod tests;
