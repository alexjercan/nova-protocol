//! The station ledger: the books of every station the player owns, settled
//! on read.
//!
//! An owned station keeps one hold and one balance, its root's
//! [`ShipInventory`] and [`ShipCredits`], frozen inside its record off the
//! window. Its [`StationLedger`] adds what those do not hold: the workers
//! it pays ([`WorkerRecord`]: the job fee, the run's timetable), its
//! production slots (`slots`), its target list (`keep`), the markets its traders sold
//! at and the settle clock. [`StationLedgers`] holds one per owned station,
//! and a saved world holds them.
//!
//! [`settle_ledger`] brings a ledger from its `settled_at` to now over pure
//! arithmetic keyed only by the clock: a frozen station in whole steps of
//! [`StationEconomyRule::settle_step_seconds`], a live one to now itself, so
//! each batch the player can watch lands when its duration ends. From the
//! same hold, both make the same batches over the same stretch:
//!
//! - Production: each slot runs its own recipe ([`ProductionSlot::make`]) a
//!   batch at a time, from the station's own hold, for no fee, the first slot
//!   first in each step. While a slot's recipe inputs are short or its output
//!   finds no room, that slot banks no time. A ledger opens with one empty
//!   slot; [`StationLedgerCommand::BuySlot`] buys the next at its price
//!   ([`StationEconomyRule::next_slot_price_cr`]), with no limit on the
//!   count. A slot's batch time follows the
//!   research at the station, its own and the player's
//!   ([`PlayerResearch::at_station`]) and uses the same [`CraftSpeed`]
//!   calculation as the player craft queue.
//! - A settle moves the station's storage cap to the
//!   [`ResearchStatType::StorageCap`] bonus at the station, the player's
//!   levels included. The player's research queue is no station's: it runs
//!   on its own ([`crate::player_research`]).
//! - Runs, only while the station stands frozen ([`SettleModeType::Frozen`]):
//!   each worker with a timetable starts its run again when the run has
//!   work, paying its job fee from the balance, and the run yields when its
//!   timetable ends: a miner's load of ore, a trader's sale
//!   of the surplus at its remembered market and its buy of the KEEP
//!   shortfall there, both of the items on the target list only, a patrol
//!   nothing. A live station's workers fly their
//!   runs for real (`station_fleet`), which pays the same fee at the same
//!   gate ([`start_run`]). A balance short of the fee at the gate puts the
//!   worker on Idle and posts one HUD notice ([`idle_unpaid`]); it waits
//!   docked at home until the player gives it a job again.
//!
//! A ledger settles live every frame ([`settle_live_ledgers`], production,
//! no runs), when its station thaws ([`settle_thawed_ledgers`], the frozen
//! stretch with its runs; a run still in flight yields at once), each step
//! while it makes research packs a queue may spend
//! ([`settle_frozen_pack_lines`]) and when a [`StationLedgerCommand`] reads
//! it. A frozen station's settle writes
//! through to its record ([`FrozenSectors::station_mut`]); a record a cell
//! job or a save still shares refuses the write, and the command that read
//! it changes nothing.
//!
//! A ledger opens when a station turns owned ([`open_owned_ledgers`]) with
//! one empty production slot and an empty target list, and
//! closes when the station is destroyed. The station hands its workers over
//! as it opens: each worker assigned to it, live or frozen, joins the books
//! ([`StationLedgers::enlist`]), and a worker the player
//! hired from it ends its hire and stays in the fleet as the player's own
//! ship. [`own_station_workers`] puts each live worker on the books on the
//! player's side and out of its old civilization's market, on the frame
//! after the buy and again when a frozen one thaws. A Switch onto the
//! station from the player's own ship docked at it books that ship inside
//! the Switch ([`SwitchWorkerLeft`]), on Idle with its hand-in held
//! ([`WorkerRecord::hand_in_held`]) until a Job other than Idle. A worker's
//! record goes when it is destroyed.
//!
//! A ship's home is an owned station's books or the player's fleet. The
//! Ships pane's Job moves it between them, and these commands change
//! a worker on the books, live or frozen. Each yields a frozen run still in
//! flight at once, so nothing the worker carried is lost, and a frozen
//! worker's change writes through to its record
//! ([`FrozenSectors::ship_mut`]) under the same shared-record rule:
//!
//! - [`StationLedgerCommand::Assign`] homes a live fleet ship of the
//!   player's own at an owned station on a run of it.
//! - [`StationLedgerCommand::Job`] puts it on another run. Idle is no run:
//!   the worker waits docked home, starts nothing and pays no fee. Any other
//!   run starts at the gate: a miner or a patrol flies home first, so every
//!   run pays its fee at the same gate. A frozen worker starts it after its
//!   station thaws.
//! - [`StationLedgerCommand::Ore`] keeps the ore its Mine runs cut
//!   ([`WorkerRecord::ore`]) and puts it on Mine at the station's nearest
//!   rock of it. No other job changes the kept ore.
//! - [`StationLedgerCommand::Move`] takes its record, free, to another owned
//!   station's books, its run fitted there.
//! - [`StationLedgerCommand::Release`] takes a live worker off the books into
//!   the player's fleet as the player's own.
//!
//! A run's data comes from its station, never from another worker
//! ([`StationSites`]): a miner cuts at the station's nearest rock of its
//! kept ore ([`MineOreType`]: any ore, or one the player picked), a trader picks
//! its market per trip, and a patrol flies a loop the live driver fits
//! round the station ([`WorkerRecord::refit_patrol`]).

use std::{
    borrow::Cow,
    collections::{BTreeMap, BTreeSet},
};

use bevy::{
    ecs::system::{RunSystemOnce, SystemParam},
    prelude::*,
};
use nova_events::prelude::{EventKind, GameEvent, GeneratedBodyId, Meters3, OnDestroyedEvent};
use nova_gameplay::prelude::{
    apply_market_orders, cr_text, keep_shortfall, trade_load, Allegiance, CraftSpeed,
    CraftStationAt, GameItems, GamePricingConsts, GameRecipes, GameResearchTree, HireContract,
    ItemDesignId, ItemTradeType, MarketOrder, MineOreType, OwnedShipMarker, OwnedStationMarker,
    PlayerFleetMarker, PlayerResearch, PlayerSpaceshipMarker, RecipeDesign, RecipeDesignId,
    ResearchNodeDesignId, ResearchPacks, ResearchStatType, ShipCredits, ShipInventory,
    SpaceshipRootMarker, StationAdvancement, StationAssignment, StationBuilds, StationEconomyRule,
    StationMarker, StationResearch, StationStorage, TradeKeepType, TraderMarket, WorkerRunType,
    WorldClock, STATION_ECONOMY,
};
use nova_hud::prelude::HudNotice;
use nova_scenario::prelude::{
    AsteroidDesignId, AsteroidMarker, GameStartRoles, OpenWorldSession, StationOrdered,
    SwitchWorkerLeft,
};
use nova_ship::prelude::{
    cancel_ship_order, AIFollow, AISpaceshipMarker, CraftJobSystems, DockedShip,
    DockingReleaseRequest, ShipHelmOrder, FLEET_SIDES,
};
use nova_world::prelude::{FrozenBodyType, FrozenSectors, ThawedAfter};

use crate::{
    clusters::STATION_ROCK_REACH,
    jobs::event_subject,
    player_research::{
        apply_research_commands, research_pack_items, settle_player_research, ResearchCommand,
    },
    station_fleet::{is_trade_key, run_owns},
};

/// The credits the abstract market of a frozen trader's run holds: enough
/// that a remembered market never runs out within one run.
const ABSTRACT_MARKET_CR: u32 = u32::MAX / 2;

/// The books of every station the player owns, by station id. Saved with
/// the world; cleared with the session.
#[derive(Resource, Clone, Debug, Default, PartialEq)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    derive(serde::Serialize, serde::Deserialize)
)]
#[cfg_attr(not(target_arch = "wasm32"), serde(transparent))]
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

    /// Put worker `worker` on station `station`'s books with no run started
    /// yet. The worker flies for the station by its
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
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn restore(&mut self, saved: StationLedgers) {
        self.0 = saved.0;
    }

    /// Drop every ledger.
    pub(crate) fn clear(&mut self) {
        self.0.clear();
    }
}

/// One owned station's books beside its hold and balance.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    derive(serde::Serialize, serde::Deserialize)
)]
#[cfg_attr(not(target_arch = "wasm32"), serde(deny_unknown_fields))]
pub struct StationLedger {
    /// The play seconds the ledger is settled to.
    pub settled_at: f64,
    /// The workers the station pays, by worker id.
    pub workers: BTreeMap<GeneratedBodyId, WorkerRecord>,
    /// The production slots, in slot order: the first is free, the rest
    /// bought ([`StationLedgerCommand::BuySlot`]). Never empty.
    pub slots: Vec<ProductionSlot>,
    /// The station's target list: the stock it keeps of each item on it.
    /// Its traders sell what is over a target and buy what is short of it;
    /// an item off the list is never sold or bought, and a target of zero
    /// sells all of it ([`TradeKeepType::Listed`]).
    pub keep: BTreeMap<ItemDesignId, u32>,
    /// The markets the station's traders sold at, by market id, as they
    /// last saw them: a frozen trader's run trades here.
    pub markets: BTreeMap<GeneratedBodyId, MarketMemory>,
}

impl StationLedger {
    /// A ledger opened at `now` with no worker, one empty production slot
    /// and an empty target list.
    pub fn open(now: f64) -> Self {
        Self {
            settled_at: now,
            workers: BTreeMap::new(),
            slots: vec![ProductionSlot::default()],
            keep: BTreeMap::new(),
            markets: BTreeMap::new(),
        }
    }

    /// How far slot `slot` is through its batch at play second `now`, 0 to
    /// 1: the banked time plus the time since the last settle, over the
    /// batch time under the research at the station (`set`). 0 while the
    /// slot runs nothing, is not bought, or the
    /// station's hold (`hold`) lacks a batch's inputs or its output's room.
    /// The Production tab reads it between settles, so its bars move each
    /// frame.
    pub fn slot_progress(
        &self,
        slot: usize,
        (hold, set, levels): (
            &ShipInventory,
            &BTreeSet<ResearchNodeDesignId>,
            &BTreeMap<ResearchNodeDesignId, u32>,
        ),
        now: f64,
        (recipes, items, tree): (&GameRecipes, &GameItems, &GameResearchTree),
    ) -> f32 {
        let Some(slot) = self.slots.get(slot) else {
            return 0.0;
        };
        let Some(recipe) = slot.make.as_ref().and_then(|id| recipes.get(id)) else {
            return 0.0;
        };
        if !batch_fits(recipe, hold, items) {
            return 0.0;
        }
        let banked = slot.banked_seconds + (now - self.settled_at).max(0.0);
        let duration = CraftSpeed::from_research(tree, set, levels)
            .timing(recipe, 1, items)
            .seconds();
        (banked / duration).clamp(0.0, 1.0) as f32
    }
}

/// One production slot of an owned station: the recipe it runs and the time
/// it banked toward its next batch.
#[derive(Clone, Debug, Default, PartialEq)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    derive(serde::Serialize, serde::Deserialize)
)]
#[cfg_attr(not(target_arch = "wasm32"), serde(deny_unknown_fields))]
pub struct ProductionSlot {
    /// The recipe the slot runs; `None` leaves it empty.
    pub make: Option<RecipeDesignId>,
    /// Play seconds the slot banked toward its next batch.
    pub banked_seconds: f64,
}

/// Why a slot's recipe makes no batch from a hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SlotBlockType {
    /// The hold holds fewer of `item` than one batch takes.
    Short {
        /// The first input the hold is short of, in recipe order.
        item: ItemDesignId,
    },
    /// The hold has the inputs but no room for the output.
    Full,
}

/// What stops `recipe` making a batch from `hold`, or `None` when a batch
/// fits: the first input the hold is short of, else a full hold.
pub fn slot_block(
    recipe: &RecipeDesign,
    hold: &ShipInventory,
    items: &GameItems,
) -> Option<SlotBlockType> {
    if let Some((item, _)) = recipe
        .inputs
        .iter()
        .find(|(item, _)| hold.count(item) < input_need(recipe, item))
    {
        return Some(SlotBlockType::Short { item: item.clone() });
    }
    (!batch_fits(recipe, hold, items)).then_some(SlotBlockType::Full)
}

/// Total units of `item` one batch of `recipe` takes: an item listed twice
/// counts both.
fn input_need(recipe: &RecipeDesign, item: &ItemDesignId) -> u32 {
    recipe
        .inputs
        .iter()
        .filter(|(each, _)| each == item)
        .map(|(_, count)| *count)
        .sum()
}

/// Buy `ledger`'s next production slot from the player's `balance` at its
/// price under `rule`, which must be `agreed_cr`. Returns the price paid;
/// refused, changing nothing, when the price is not `agreed_cr`, while the
/// balance is short or once the price does not fit in a `u32` of credits.
pub fn buy_slot(
    ledger: &mut StationLedger,
    balance: &mut u32,
    rule: &StationEconomyRule,
    agreed_cr: u32,
) -> Result<u32, String> {
    let Some(price_cr) = rule.next_slot_price_cr(ledger.slots.len()) else {
        return Err(format!(
            "the price of slot {} does not fit in {} cr",
            ledger.slots.len() + 1,
            u32::MAX
        ));
    };
    if price_cr != agreed_cr {
        return Err(format!(
            "slot {} costs {price_cr} cr, not the agreed {agreed_cr} cr",
            ledger.slots.len() + 1
        ));
    }
    if *balance < price_cr {
        return Err(format!(
            "{} cr is short of the {price_cr} cr slot price",
            *balance
        ));
    }
    *balance -= price_cr;
    ledger.slots.push(ProductionSlot::default());
    Ok(price_cr)
}

/// What one worker of an owned station costs and how its run goes while
/// the station stands frozen.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    derive(serde::Serialize, serde::Deserialize)
)]
#[cfg_attr(not(target_arch = "wasm32"), serde(deny_unknown_fields))]
pub struct WorkerRecord {
    /// The job fee of one run, from its last live start. Each run of a job
    /// pays it again when it starts.
    pub fee_cr: u32,
    /// Its run's timetable, from its last live start; `None` before one.
    pub run: Option<AbstractRun>,
    /// A run started while the station stood frozen ends then, in play
    /// seconds.
    pub busy_until: Option<f64>,
    /// Its job or station changed ([`StationLedgerCommand::Job`],
    /// [`StationLedgerCommand::Move`]) and no run of the new one started
    /// yet: a miner or a patrol flies home first, so the run starts at the
    /// gate there and pays its fee like every other run.
    pub due: bool,
    /// It was put on a patrol, or moved with one, and its crew's patrol
    /// loop still circles where it was: the live driver fits a loop round
    /// its station.
    pub refit_patrol: bool,
    /// The ore its Mine runs cut ([`StationLedgerCommand::Ore`]). The books
    /// keep it, not the run: no [`StationLedgerCommand::Job`] or move
    /// changes it.
    pub ore: MineOreType,
    /// A Switch left the player's own ship here ([`SwitchWorkerLeft`]): on
    /// Idle it hands nothing in, so its hold and balance stay its own until
    /// a [`StationLedgerCommand::Job`] or [`StationLedgerCommand::Ore`]
    /// gives it work that is not Idle.
    pub hand_in_held: bool,
}

impl WorkerRecord {
    /// A worker new to the books: no run started, its Mine on any ore.
    pub fn new() -> Self {
        Self {
            fee_cr: 0,
            run: None,
            busy_until: None,
            due: false,
            refit_patrol: false,
            ore: MineOreType::Nearest,
            hand_in_held: false,
        }
    }

    /// Put the record on the new job `run`: its timetable comes from its
    /// first live start, and a run that is not Idle is due at the gate, so a
    /// miner or a patrol flies home first and pays there. Work that is not
    /// Idle ends a held hand-in.
    pub(crate) fn take_job(&mut self, run: &WorkerRunType) {
        let working = *run != WorkerRunType::Idle;
        self.run = None;
        self.due = working;
        self.refit_patrol = *run == WorkerRunType::Patrol;
        if working {
            self.hand_in_held = false;
        }
    }
}

impl Default for WorkerRecord {
    fn default() -> Self {
        Self::new()
    }
}

/// One run as a frozen station's settle counts it.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    derive(serde::Serialize, serde::Deserialize)
)]
#[cfg_attr(not(target_arch = "wasm32"), serde(deny_unknown_fields))]
pub struct AbstractRun {
    /// Play seconds from its start to its yield.
    pub seconds: f64,
    /// What it yields.
    pub work: AbstractWorkType,
}

/// What a frozen station's run yields at its end.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    derive(serde::Serialize, serde::Deserialize)
)]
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
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    not(target_arch = "wasm32"),
    derive(serde::Serialize, serde::Deserialize)
)]
#[cfg_attr(not(target_arch = "wasm32"), serde(deny_unknown_fields))]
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
    /// runs, to the exact play second.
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
    /// The research tree.
    pub tree: &'a GameResearchTree,
    /// The merged scarcity pricing constants.
    pub pricing: &'a GamePricingConsts,
    /// Clock and fee rules used to settle the ledger.
    pub economy: &'a StationEconomyRule,
}

/// What one settle did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SettleReport {
    /// Whole steps a frozen settle made; a live settle makes none.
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
    /// Each worker whose next run the balance could not pay, put on Idle in
    /// the books, with that run's fee. Its owner applies the Idle job and
    /// posts the notice ([`idle_unpaid`]).
    pub unpaid: Vec<(GeneratedBodyId, u32)>,
}

/// What a run start gate decided.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunStartType {
    /// The run starts; its fee left the balance.
    Started {
        /// The fee paid.
        fee_cr: u32,
    },
    /// The balance is short of the fee: the run does not start, and the
    /// record is on Idle ([`WorkerRecord::take_job`]).
    Short,
}

/// The gate each run of `record` passes to start: a balance (`credits`)
/// that covers the fee. A start takes the fee off the balance and clears
/// [`WorkerRecord::due`]. A short balance moves nothing and puts the record
/// on Idle; its owner puts the worker on Idle ([`idle_unpaid`]).
pub fn start_run(record: &mut WorkerRecord, credits: &mut u32) -> RunStartType {
    if *credits < record.fee_cr {
        record.take_job(&WorkerRunType::Idle);
        return RunStartType::Short;
    }
    *credits -= record.fee_cr;
    record.due = false;
    RunStartType::Started {
        fee_cr: record.fee_cr,
    }
}

/// Put each worker of `station` in `unpaid` ([`SettleReport::unpaid`]) on
/// Idle and post one HUD notice for each, `HAULER IDLE: HOME CANNOT PAY 52
/// CR`. Its books are on Idle already ([`start_run`]); this sets its
/// [`StationAssignment`], live or in its frozen record, and drops a live
/// worker's run order, so it flies home to dock. Nothing saves the shortage:
/// a Load finds the worker on Idle and posts nothing.
pub(crate) fn idle_unpaid(
    commands: &mut Commands,
    station: &GeneratedBodyId,
    unpaid: Vec<(GeneratedBodyId, u32)>,
) {
    for (worker, fee_cr) in unpaid {
        let station = station.clone();
        commands.queue(move |world: &mut World| {
            idle_unpaid_worker(world, &station, &worker, fee_cr);
        });
    }
}

/// [`idle_unpaid`] for one worker. It does nothing when the books no longer
/// hold the worker on Idle under `station`: a Job, Move or Release in the
/// same command batch applies before this queued write. A frozen record a
/// cell job or a save still shares refuses the write and logs a warning
/// with no notice; the worker's live gate finds the balance short again
/// after its thaw and posts it then.
fn idle_unpaid_worker(
    world: &mut World,
    station: &GeneratedBodyId,
    worker: &GeneratedBodyId,
    fee_cr: u32,
) {
    let still_idle = world
        .get_resource::<StationLedgers>()
        .and_then(|ledgers| ledgers.get(station))
        .and_then(|ledger| ledger.workers.get(worker))
        .is_some_and(|record| record.run.is_none() && !record.due);
    if !still_idle {
        return;
    }
    let live = world
        .query_filtered::<(Entity, &GeneratedBodyId), (With<StationAssignment>, Without<StationMarker>)>()
        .iter(world)
        .find(|(_, id)| *id == worker)
        .map(|(entity, _)| entity);
    let name = match live {
        Some(entity) => {
            let mut ship = world.entity_mut(entity);
            if let Some(mut assignment) = ship.get_mut::<StationAssignment>() {
                assignment.run = WorkerRunType::Idle;
            }
            if ship
                .get::<ShipHelmOrder>()
                .is_some_and(|order| run_owns(worker, &order.key))
            {
                cancel_ship_order(world, entity);
            }
            world.get::<Name>(entity).map(ToString::to_string)
        }
        None => {
            let id = worker.to_string();
            let mut frozen = world.get_resource_mut::<FrozenSectors>();
            match frozen
                .as_deref_mut()
                .and_then(|frozen| frozen.ship_mut(&id))
                .and_then(|ship| ship.assignment_mut())
            {
                Some(assignment) => assignment.run = WorkerRunType::Idle,
                None => {
                    warn!(
                        "station ledger: unpaid worker '{worker}' of '{station}' is neither live \
                         nor in a frozen record it may change; its job stays until its live gate"
                    );
                    return;
                }
            }
            frozen
                .as_deref()
                .and_then(|frozen| frozen.ship(&id))
                .and_then(|(body, _)| body.name().map(str::to_string))
        }
    };
    let station_name = world
        .query_filtered::<(&GeneratedBodyId, &Name), With<StationMarker>>()
        .iter(world)
        .find(|(id, _)| *id == station)
        .map(|(_, name)| name.to_string())
        .or_else(|| {
            world
                .get_resource::<FrozenSectors>()
                .and_then(|frozen| frozen.station(&station.to_string()))
                .and_then(|(body, _)| body.name().map(str::to_string))
        });
    let line = format!(
        "{} IDLE: {} CANNOT PAY {}",
        name.unwrap_or_else(|| worker.to_string()),
        station_name.unwrap_or_else(|| station.to_string()),
        cr_text(fee_cr),
    )
    .to_uppercase();
    info!("station ledger: '{worker}' of '{station}' goes Idle: {line}");
    world.write_message(HudNotice::new(line));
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

/// The research a settle reads: the station's own set and the player's
/// research.
pub struct SettleResearch<'a> {
    /// The station's own set.
    pub own: &'a StationResearch,
    /// The player's research.
    pub player: &'a PlayerResearch,
}

/// The player's held research set, borrowing directly when either `done` or
/// `granted` is empty so steady-state ticks skip allocating a union set.
fn player_held(player: &PlayerResearch) -> Cow<'_, BTreeSet<ResearchNodeDesignId>> {
    if player.granted.is_empty() {
        Cow::Borrowed(&player.done)
    } else if player.done.is_empty() {
        Cow::Borrowed(&player.granted)
    } else {
        Cow::Owned(player.held())
    }
}

/// The union of `player_held` and a station's own research, borrowing when
/// `own` adds no node outside `player_held`.
fn station_held<'a>(
    player_held: &'a BTreeSet<ResearchNodeDesignId>,
    own: &StationResearch,
) -> Cow<'a, BTreeSet<ResearchNodeDesignId>> {
    if own.0.is_empty() || own.0.is_subset(player_held) {
        Cow::Borrowed(player_held)
    } else {
        Cow::Owned(own.0.union(player_held).cloned().collect())
    }
}

/// Settle `ledger` to `now` over the station's `hold` and `credits`, and
/// the `research` at it. See the module docs for what a step does.
///
/// # Panics
///
/// When `now` is before the ledger's `settled_at`: the play clock never
/// runs backwards.
pub fn settle_ledger(
    ledger: &mut StationLedger,
    hold: &mut ShipInventory,
    credits: &mut u32,
    research: SettleResearch<'_>,
    now: f64,
    world: SettleWorld<'_>,
    mode: SettleModeType,
) -> SettleReport {
    let SettleResearch { own, player } = research;
    let held_by_player = player_held(player);
    let held = station_held(&held_by_player, own);
    settle_ledger_with_held(
        ledger,
        hold,
        credits,
        (&held, &player.levels),
        now,
        world,
        mode,
    )
    .0
}

/// Settle `ledger` using a pre-merged station research set; returns the
/// report and whether any production slot changed state.
fn settle_ledger_with_held(
    ledger: &mut StationLedger,
    hold: &mut ShipInventory,
    credits: &mut u32,
    held: (
        &BTreeSet<ResearchNodeDesignId>,
        &BTreeMap<ResearchNodeDesignId, u32>,
    ),
    now: f64,
    world: SettleWorld<'_>,
    mode: SettleModeType,
) -> (SettleReport, bool) {
    assert!(
        now >= ledger.settled_at,
        "station ledger: settling to {now} s, before its settle clock {} s",
        ledger.settled_at
    );
    let mut report = SettleReport::default();
    if mode == SettleModeType::Live {
        // The player can watch a live line, so it settles to `now` itself:
        // each batch lands on the frame its duration ends.
        let dt = now - ledger.settled_at;
        let slots_changed = produce(ledger, hold, held, dt, world, &mut report);
        ledger.settled_at = now;
        return (report, slots_changed);
    }
    let step = f64::from(world.economy.settle_step_seconds);
    let mut slots_changed = false;
    while ledger.settled_at + step <= now {
        let at = ledger.settled_at + step;
        if produce(ledger, hold, held, step, world, &mut report) {
            slots_changed = true;
        }
        run_workers(ledger, hold, credits, at, world, &mut report);
        ledger.settled_at = at;
        report.steps += 1;
    }
    (report, slots_changed)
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
        yield_in_flight(worker, keep, markets, hold, credits, world, &mut report);
    }
    report
}

/// End `worker`'s frozen run still in flight at once, with its yield into
/// the station's `hold` and `credits`.
fn yield_in_flight(
    worker: &mut WorkerRecord,
    keep: &BTreeMap<ItemDesignId, u32>,
    markets: &mut BTreeMap<GeneratedBodyId, MarketMemory>,
    hold: &mut ShipInventory,
    credits: &mut u32,
    world: SettleWorld<'_>,
    report: &mut SettleReport,
) {
    if worker.busy_until.take().is_some() {
        if let Some(run) = &worker.run {
            yield_run(run, keep, markets, hold, credits, world, report);
        }
    }
}

/// Run every slot for `dt` seconds, the first slot first: each banks the
/// time, then makes each batch of its recipe the banked time covers. Returns
/// whether any slot changed its banked time or produced a batch.
fn produce(
    ledger: &mut StationLedger,
    hold: &mut ShipInventory,
    held: (
        &BTreeSet<ResearchNodeDesignId>,
        &BTreeMap<ResearchNodeDesignId, u32>,
    ),
    dt: f64,
    world: SettleWorld<'_>,
    report: &mut SettleReport,
) -> bool {
    if dt == 0.0 && ledger.slots.iter().all(|slot| slot.banked_seconds == 0.0) {
        return false;
    }
    let mut speed: Option<CraftSpeed> = None;
    let mut changed = false;
    for slot in &mut ledger.slots {
        if produce_slot(slot, hold, held, &mut speed, dt, world, report) {
            changed = true;
        }
    }
    changed
}

/// Run one slot for `dt` seconds. Returns whether the slot's banked time
/// moved or a batch landed.
fn produce_slot(
    slot: &mut ProductionSlot,
    hold: &mut ShipInventory,
    (set, levels): (
        &BTreeSet<ResearchNodeDesignId>,
        &BTreeMap<ResearchNodeDesignId, u32>,
    ),
    speed: &mut Option<CraftSpeed>,
    dt: f64,
    world: SettleWorld<'_>,
    report: &mut SettleReport,
) -> bool {
    let before = slot.banked_seconds;
    let Some(id) = &slot.make else {
        slot.banked_seconds = 0.0;
        return before != 0.0;
    };
    let recipe = world.recipes.design(id);
    let speed = *speed.get_or_insert_with(|| CraftSpeed::from_research(world.tree, set, levels));
    let duration = speed.timing(recipe, 1, world.items).seconds();
    slot.banked_seconds += dt;
    let batches_before = report.batches;
    loop {
        if !batch_fits(recipe, hold, world.items) {
            // Nothing to run: the slot banks no time while it waits.
            slot.banked_seconds = 0.0;
            return before != 0.0 || report.batches != batches_before;
        }
        if slot.banked_seconds < duration {
            return slot.banked_seconds != before || report.batches != batches_before;
        }
        slot.banked_seconds -= duration;
        for (item, count) in &recipe.inputs {
            hold.remove(item, *count);
        }
        hold.add(world.items, recipe.output_item(), recipe.output_count());
        report.batches += 1;
    }
}

/// Whether `hold` covers one batch of `recipe` and has room for its output
/// once the inputs leave.
fn batch_fits(recipe: &RecipeDesign, hold: &ShipInventory, items: &GameItems) -> bool {
    if recipe.inputs.iter().enumerate().any(|(at, (item, count))| {
        let need = if recipe.inputs[at + 1..]
            .iter()
            .any(|(other, _)| other == item)
            || recipe.inputs[..at].iter().any(|(other, _)| other == item)
        {
            input_need(recipe, item)
        } else {
            *count
        };
        hold.count(item) < need
    }) {
        return false;
    }
    // `ItemDesign::stack_mass_g` is linear (`count * mass_g`), so subtracting
    // each entry equals subtracting the combined count per item even when an
    // item appears twice.
    let remaining = recipe
        .inputs
        .iter()
        .fold(hold.used_g(items), |mass, (item, count)| {
            mass - items.design(item).stack_mass_g(*count)
        });
    let output = items
        .design(recipe.output_item())
        .stack_mass_g(recipe.output_count());
    remaining
        .checked_add(output)
        .is_some_and(|mass| mass <= u64::from(hold.capacity_g()))
}

/// One step of a frozen station's runs at play second `at`: yield each run
/// that ended, then start each run its gate lets start. A worker the gate
/// finds short goes on Idle and joins [`SettleReport::unpaid`].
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
    for (id, worker) in workers.iter_mut() {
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
        match start_run(worker, credits) {
            RunStartType::Started { fee_cr } => {
                worker.busy_until = Some(at + run.seconds);
                report.runs += 1;
                report.fees_cr += u64::from(fee_cr);
            }
            RunStartType::Short => report.unpaid.push((id.clone(), worker.fee_cr)),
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
                (hold, TradeKeepType::Listed(keep)),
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

/// Restore the remembered stock under the frozen trade admission cap.
fn market_hold(items: &GameItems, memory: &MarketMemory) -> ShipInventory {
    ShipInventory::restore(
        items,
        u32::MAX,
        memory
            .stock
            .iter()
            .map(|(item, count)| (item.clone(), *count)),
    )
}

/// A frozen trade trip at `memory`: sell the station's surplus of the items
/// on its list (`keep`) the market takes, up to `room_g`, the price into the
/// balance; then buy the KEEP shortfall the market holds, up to `room_g` and
/// the station's room, at its ask from the balance. The market's stock
/// changes with both; an item off the list is neither sold nor bought.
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
        (hold, TradeKeepType::Listed(keep)),
        (&stock, &memory.market),
        room_g,
    );
    let sells: Vec<MarketOrder> = load
        .into_iter()
        .map(|(item, quantity)| MarketOrder {
            item,
            side: ItemTradeType::Sell,
            quantity,
        })
        .collect();
    // The load caps the orders. A refused sale must leave its stock in the
    // home hold, which may have no room to take a return load.
    let mut earned = 0;
    apply_market_orders(
        items,
        world.pricing,
        &memory.market.target,
        memory.lawful,
        &sells,
        hold,
        &mut earned,
        &mut stock,
        &mut market_cr,
    );
    *credits = credits.saturating_add(earned);
    report.sold_cr += u64::from(earned);

    let buys: Vec<MarketOrder> = keep_shortfall(hold, keep)
        .into_iter()
        .map(|(item, quantity)| MarketOrder {
            item,
            side: ItemTradeType::Buy,
            quantity,
        })
        .collect();
    let mut cargo = ShipInventory::new(items, room_g.min(hold.free_g(items)), []);
    let before = *credits;
    apply_market_orders(
        items,
        world.pricing,
        &memory.market.target,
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
    /// Put `item` on the station's target list at `count`, or set its
    /// target there; zero keeps none and sells all of it.
    Keep {
        /// The station.
        station: GeneratedBodyId,
        /// A known item.
        item: ItemDesignId,
        /// The stock to keep.
        count: u32,
    },
    /// Take `item` off the station's target list: its traders never sell or
    /// buy it. An item off the list stays off.
    Ignore {
        /// The station.
        station: GeneratedBodyId,
        /// The item.
        item: ItemDesignId,
    },
    /// Run `recipe` in production slot `slot`; `None` stops it. A new
    /// recipe starts its batch afresh.
    Make {
        /// The station.
        station: GeneratedBodyId,
        /// A slot the station runs, from 0.
        slot: usize,
        /// A known recipe the station runs: one above the station's tier
        /// needs research there to open it.
        recipe: Option<RecipeDesignId>,
    },
    /// Buy the station's next production slot, empty, at its price
    /// ([`StationEconomyRule::next_slot_price_cr`]) from the player ship's
    /// balance. Works from anywhere; refused while the balance is short,
    /// once the price does not fit in a `u32` of credits, or when the price
    /// is not `price_cr`.
    BuySlot {
        /// The station.
        station: GeneratedBodyId,
        /// The price the player agreed to: the slot's price when the button
        /// was drawn. A next slot whose price is not this one refuses the
        /// buy, so it never charges a price the player did not see.
        price_cr: u32,
    },
    /// Settle the books and change nothing: the Ships and Stations tabs read a
    /// station this way when it opens or picks it.
    Settle {
        /// The station.
        station: GeneratedBodyId,
    },
    /// Home the live fleet ship `ship` at the station on `run`, free: it
    /// leaves the fleet and its fleet order, and joins the books, as
    /// [`Self::Job`] puts a worker on a run. [`WorkerRunType::Idle`]
    /// flies home to dock and wait. Refused, changing nothing, for a ship
    /// that is no live fleet ship of the player's own (a hire stays in the
    /// fleet), one on the books already, and a Mine that is not
    /// [`StationSites::mine_run`] of the station for any ore.
    Assign {
        /// The station.
        station: GeneratedBodyId,
        /// A live fleet escort of the player's own, under a generated id.
        ship: Entity,
        /// The run, for this station.
        run: WorkerRunType,
    },
    /// Put worker `worker` of `station` on `run`, a run of the station's own
    /// ([`StationSites::mine_run`] for the ore its books keep,
    /// [`WorkerRecord::ore`]); the kept ore stays as it is.
    /// [`WorkerRunType::Idle`] is no run: the worker waits docked at its
    /// station, starts nothing and pays no fee. Any other run starts at the
    /// gate ([`start_run`]), so a miner or a patrol flies home first
    /// ([`WorkerRecord::due`]); a patrol flies a loop fitted round
    /// `station`. The old run's order is cancelled, and a frozen run in
    /// flight yields at once. A frozen worker starts its new job after its
    /// station thaws.
    Job {
        /// The station.
        station: GeneratedBodyId,
        /// The worker on its books.
        worker: GeneratedBodyId,
        /// The new run, for this station.
        run: WorkerRunType,
    },
    /// Keep `ore` as the ore worker `worker` of `station` mines
    /// ([`WorkerRecord::ore`]) and put it on Mine at the station's nearest
    /// rock of it ([`StationSites::mine_run`]), a new job as
    /// [`Self::Job`] starts one. Refused, changing nothing, for an item the
    /// catalog lacks and while no rock of the ore stands in reach.
    Ore {
        /// The station.
        station: GeneratedBodyId,
        /// The worker on its books.
        worker: GeneratedBodyId,
        /// The ore to mine.
        ore: MineOreType,
    },
    /// Move worker `worker` from `station` to the owned station `to`, free.
    /// Its record moves books with its fee and no run started,
    /// and its run fits `to`: a trade stays a trade, a patrol flies a loop
    /// fitted round `to`, a miner keeps its ore and cuts at `to`'s own site
    /// of it ([`StationSites::mine_site`]) or turns Idle when it has none. A
    /// miner or a patrol flies home to `to` first and starts there at the
    /// gate. A live trader out to a market with a load finishes its trip
    /// and hands in at `to`; a frozen worker moves on the books.
    Move {
        /// The station.
        station: GeneratedBodyId,
        /// The worker on its books.
        worker: GeneratedBodyId,
        /// Another owned station.
        to: GeneratedBodyId,
    },
    /// Take worker `worker` off `station` into the player's fleet, on the
    /// first free fleet side ([`FLEET_SIDES`]), as the player's own. Only a
    /// live worker joins, and only a fleet with a free side.
    Release {
        /// The station.
        station: GeneratedBodyId,
        /// The live worker on its books.
        worker: GeneratedBodyId,
    },
}

impl StationLedgerCommand {
    /// The station the command reads.
    pub fn station(&self) -> &GeneratedBodyId {
        match self {
            Self::Transfer { station, .. }
            | Self::Keep { station, .. }
            | Self::Ignore { station, .. }
            | Self::Make { station, .. }
            | Self::BuySlot { station, .. }
            | Self::Settle { station }
            | Self::Assign { station, .. }
            | Self::Job { station, .. }
            | Self::Ore { station, .. }
            | Self::Move { station, .. }
            | Self::Release { station, .. } => station,
        }
    }

    /// The change's name, as `OnStationOrder` reports it. `None` for
    /// [`Self::Settle`], which changes nothing the player asked for.
    fn order_name(&self) -> Option<&'static str> {
        match self {
            Self::Transfer { .. } => Some("Transfer"),
            Self::Keep { .. } => Some("Keep"),
            Self::Ignore { .. } => Some("Ignore"),
            Self::Make { .. } => Some("Make"),
            Self::BuySlot { .. } => Some("BuySlot"),
            Self::Assign { .. } => Some("Assign"),
            Self::Job { .. } => Some("Job"),
            Self::Ore { .. } => Some("Ore"),
            Self::Move { .. } => Some("Move"),
            Self::Release { .. } => Some("Release"),
            Self::Settle { .. } => None,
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
    // The notice of a worker its station cannot pay; `HudNoticePlugin`
    // shows it, and adds the same message.
    app.add_message::<HudNotice>();
    app.add_message::<ResearchCommand>();
    app.init_resource::<PlayerResearch>();
    app.init_resource::<ResearchPacks>();
    app.add_systems(
        Update,
        (
            open_owned_ledgers,
            own_station_workers,
            settle_thawed_ledgers,
            settle_live_ledgers,
            settle_frozen_pack_lines,
            // Both craft clocks spend this frame before a completion changes their speed.
            settle_player_research.after(CraftJobSystems),
            apply_station_ledger_commands,
            apply_research_commands,
            derive_researched_builds,
        )
            .chain()
            .in_set(StationLedgerSystems),
    );
    app.configure_sets(Update, StationLedgerSystems.run_if(content_loaded));
    app.add_observer(close_ledgers_on_loss);
    app.add_observer(book_switch_worker);
}

/// Put the ship a Switch left on its station's books, before the Switch
/// returns: the worker tick drops a worker the books do not name. Its
/// hand-in is held until the player gives it work.
///
/// # Panics
///
/// On a station with no ledger, or a worker already on the books: the
/// Switch takes only a station of your own, whose books open when it
/// becomes yours, and leaves only a ship that was no worker.
fn book_switch_worker(left: On<SwitchWorkerLeft>, mut ledgers: ResMut<StationLedgers>) {
    let SwitchWorkerLeft {
        station, worker, ..
    } = left.event();
    let ledger = ledgers
        .get_mut(station)
        .unwrap_or_else(|| panic!("station ledger: '{station}' has no books for '{worker}'"));
    assert!(
        !ledger.workers.contains_key(worker),
        "station ledger: '{worker}' is already on the books of '{station}'"
    );
    ledger.workers.insert(
        worker.clone(),
        WorkerRecord {
            hand_in_held: true,
            ..WorkerRecord::new()
        },
    );
    info!("station ledger: '{worker}' of '{station}' is left by a Switch on Idle");
}

/// The item catalog, the recipes and the pricing constants are loaded: the menu
/// runs `Update` before the assets load, and no book opens or settles
/// without them. The content load inserts all three together.
fn content_loaded(
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    table: Option<Res<GamePricingConsts>>,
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
        &'static StationResearch,
        &'static mut StationStorage,
        &'static StationAdvancement,
    ),
    (With<StationMarker>, With<OwnedStationMarker>),
>;

/// Open a ledger for each station that turned owned and has none: no MAKE
/// recipe, an empty target list, and its workers handed over. Every live or
/// frozen ship assigned to the station joins the books. A fleet escort the
/// player hired from it ends its hire and stays in the fleet as the player's
/// own ship, off the station's roster. A station whose books are open
/// already, as a fixture or a Load opens them, hands nothing over again.
///
/// # Panics
///
/// On a frozen worker whose id is no generated body id: only the generator
/// assigns workers, under generated ids.
pub(crate) fn open_owned_ledgers(
    mut commands: Commands,
    clock: Res<WorldClock>,
    mut ledgers: ResMut<StationLedgers>,
    stations: Query<&GeneratedBodyId, (Added<OwnedStationMarker>, With<StationMarker>)>,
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
    for id in &stations {
        let opened = ledgers.open(id.clone(), StationLedger::open(clock.play_seconds));
        if !opened {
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
                    panic!(
                        "station ledger: the frozen worker '{worker}' of '{id}' has no generated id"
                    )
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
/// end its runs still in flight with their yield. A worker the stretch
/// found short goes on Idle ([`idle_unpaid`]).
#[expect(
    clippy::type_complexity,
    reason = "the thawed books are the hold, balance, set and storage together"
)]
pub(crate) fn settle_thawed_ledgers(
    mut commands: Commands,
    clock: Res<WorldClock>,
    items: Res<GameItems>,
    recipes: Res<GameRecipes>,
    research: Option<Res<GameResearchTree>>,
    table: Res<GamePricingConsts>,
    mut ledgers: ResMut<StationLedgers>,
    player: Res<PlayerResearch>,
    mut stations: Query<
        (
            &GeneratedBodyId,
            &mut ShipInventory,
            &mut ShipCredits,
            &StationResearch,
            &mut StationStorage,
            &StationAdvancement,
        ),
        (
            With<StationMarker>,
            With<OwnedStationMarker>,
            With<ThawedAfter>,
            Or<(Added<ShipInventory>, Added<ShipCredits>)>,
        ),
    >,
) {
    let no_tree = GameResearchTree::default();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: research.as_deref().unwrap_or(&no_tree),
        pricing: &table,
        economy: &STATION_ECONOMY,
    };
    for (id, mut hold, mut credits, own, storage, _) in &mut stations {
        let Some(ledger) = ledgers.get_mut(id) else {
            continue;
        };
        let mut books = StationBooks {
            hold: Books::Frozen(&mut hold),
            credits: CreditsRef::Frozen(&mut credits.0),
            research: own,
            storage: StorageRef::Live(storage),
            mode: SettleModeType::Frozen,
        };
        let mut report = books.settle(ledger, &player, clock.play_seconds, world);
        let ended = finish_frozen_runs(ledger, &mut hold, &mut credits.0, world);
        report.sold_cr += ended.sold_cr;
        report.bought_cr += ended.bought_cr;
        info!("station ledger: '{id}' thaws settled: {report:?}");
        idle_unpaid(&mut commands, id, report.unpaid);
    }
}

/// Settle the line of each live owned station to this frame. The hold reads
/// as changed only on a frame that made a batch, the storage only on one
/// that moved its cap, and the ledgers only when at least one station's
/// settle clock or slot state moved, so downstream readers do not redo their
/// work on paused no-op frames.
pub(crate) fn settle_live_ledgers(
    clock: Res<WorldClock>,
    items: Res<GameItems>,
    recipes: Res<GameRecipes>,
    research: Option<Res<GameResearchTree>>,
    table: Res<GamePricingConsts>,
    mut ledgers: ResMut<StationLedgers>,
    player: Res<PlayerResearch>,
    mut stations: OwnedStations,
) {
    if ledgers.is_empty() || stations.is_empty() {
        return;
    }
    let no_tree = GameResearchTree::default();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: research.as_deref().unwrap_or(&no_tree),
        pricing: &table,
        economy: &STATION_ECONOMY,
    };
    let held_by_player = player_held(&player);
    let mut ledgers_changed = false;
    for (id, mut hold, mut credits, own, mut storage, _) in &mut stations {
        let Some(ledger) = ledgers.bypass_change_detection().get_mut(id) else {
            continue;
        };
        let settled_before = ledger.settled_at;
        let cap_g = storage.cap_g();
        let held = station_held(&held_by_player, own);
        // A live settle runs no worker, so it never touches the balance.
        let mut books = StationBooks {
            hold: Books::Frozen(hold.bypass_change_detection()),
            credits: CreditsRef::Frozen(&mut credits.bypass_change_detection().0),
            research: own,
            storage: StorageRef::Frozen(storage.bypass_change_detection()),
            mode: SettleModeType::Live,
        };
        let (report, slots_changed) =
            books.settle_with_held(ledger, &held, &player.levels, clock.play_seconds, world);
        if ledger.settled_at != settled_before || slots_changed || report.batches > 0 {
            ledgers_changed = true;
        }
        if report.batches > 0 {
            hold.set_changed();
        }
        if storage.cap_g() != cap_g {
            storage.set_changed();
        }
    }
    if ledgers_changed {
        ledgers.set_changed();
    }
}

/// Settle each frozen owned station with a slot that makes a research pack,
/// a whole step at a time, while the player's queue holds a node: the
/// research spends the packs the line makes while the player is away. A
/// record a cell job or a save still shares settles on a later frame.
pub(crate) fn settle_frozen_pack_lines(
    mut commands: Commands,
    clock: Res<WorldClock>,
    content: (
        Res<GameItems>,
        Res<GameRecipes>,
        Option<Res<GameResearchTree>>,
        Res<GamePricingConsts>,
    ),
    mut ledgers: ResMut<StationLedgers>,
    player: Res<PlayerResearch>,
    mut stations: OwnedStations,
    frozen: Option<ResMut<FrozenSectors>>,
) {
    let (items, recipes, Some(tree), table) = content else {
        return;
    };
    let Some(mut frozen) = frozen else {
        return;
    };
    if player.queue.is_empty() {
        return;
    }
    let packs = research_pack_items(&tree);
    let step = f64::from(STATION_ECONOMY.settle_step_seconds);
    let due: Vec<GeneratedBodyId> = ledgers
        .iter()
        .filter(|(_, ledger)| {
            ledger.settled_at + step <= clock.play_seconds
                && ledger.slots.iter().any(|slot| {
                    slot.make
                        .as_ref()
                        .is_some_and(|id| packs.contains(&recipes.design(id).output_item()))
                })
        })
        .map(|(id, _)| id.clone())
        .filter(|id| frozen.station(&id.to_string()).is_some())
        .collect();
    let world = SettleWorld {
        items: &items,
        recipes: &recipes,
        tree: &tree,
        pricing: &table,
        economy: &STATION_ECONOMY,
    };
    for id in due {
        if let Err(why) = settle_station(
            &mut commands,
            (&mut *ledgers, &mut stations, Some(&mut *frozen)),
            &id,
            (clock.play_seconds, world, &player),
        ) {
            debug!("station ledger: a frozen pack line waits: {why}");
        }
    }
}

/// Derive the [`StationBuilds`] of each owned station from its own research
/// and the player's ([`PlayerResearch::at_station`]): on a station that just
/// turned owned or thawed, and on every owned station when the player's
/// research changed, so a node done joins every owned station's catalogue
/// on the frame it ends.
pub(crate) fn derive_researched_builds(
    recipes: Option<Res<GameRecipes>>,
    research: Option<Res<GameResearchTree>>,
    player: Res<PlayerResearch>,
    mut stations: Query<
        (
            &StationResearch,
            Ref<OwnedStationMarker>,
            &mut StationBuilds,
        ),
        With<StationMarker>,
    >,
) {
    let (Some(tree), Some(recipes)) = (research, recipes) else {
        return;
    };
    for (own, owned, mut builds) in &mut stations {
        if !(player.is_changed() || owned.is_added()) {
            continue;
        }
        let sections = tree.sections(&recipes, &player.at_station(own));
        if builds.0 != sections {
            builds.0 = sections;
        }
    }
}

/// Apply each [`StationLedgerCommand`]: settle the station, live or frozen,
/// then change its books. A refusal changes nothing.
pub(crate) fn apply_station_ledger_commands(
    mut commands_in: MessageReader<StationLedgerCommand>,
    mut ops: StationLedgerOps,
) {
    // The fleet sides this frame's releases took: their follow lands with
    // the commands.
    let mut taken_sides = Vec::new();
    for command in commands_in.read() {
        if let Err(why) = ops.apply(command, &mut taken_sides) {
            warn!("station ledger: {command:?} refused: {why}");
        }
    }
}

/// Apply the same ledger operation as the station and Ships panes.
pub fn run_station_ledger_command(
    world: &mut World,
    command: StationLedgerCommand,
) -> Result<(), String> {
    world
        .run_system_once_with(
            |In(command): In<StationLedgerCommand>, mut ops: StationLedgerOps| {
                ops.apply(&command, &mut Vec::new())
            },
            command,
        )
        .map_err(|_| "the station ledger is unavailable".to_string())?
}

#[derive(SystemParam)]
pub(crate) struct StationLedgerOps<'w, 's> {
    commands: Commands<'w, 's>,
    clock: Res<'w, WorldClock>,
    items: Res<'w, GameItems>,
    recipes: Res<'w, GameRecipes>,
    research: Option<Res<'w, GameResearchTree>>,
    table: Res<'w, GamePricingConsts>,
    ledgers: ResMut<'w, StationLedgers>,
    research_done: Res<'w, PlayerResearch>,
    stations: OwnedStations<'w, 's>,
    frozen: Option<ResMut<'w, FrozenSectors>>,
    player: Query<
        'w,
        's,
        &'static mut ShipCredits,
        (
            With<PlayerSpaceshipMarker>,
            With<SpaceshipRootMarker>,
            Without<StationMarker>,
        ),
    >,
    fleet: AssignableShips<'w, 's>,
    workers: LedgerWorkers<'w, 's>,
    sites: StationSites<'w, 's>,
}

impl StationLedgerOps<'_, '_> {
    /// Apply `command` and raise [`StationOrdered`] when it changed the books.
    fn apply(
        &mut self,
        command: &StationLedgerCommand,
        taken_sides: &mut Vec<Vec3>,
    ) -> Result<(), String> {
        self.change(command, taken_sides)?;
        if let Some(order) = command.order_name() {
            self.commands.trigger(StationOrdered {
                station: command.station().clone(),
                order,
            });
        }
        Ok(())
    }

    fn change(
        &mut self,
        command: &StationLedgerCommand,
        taken_sides: &mut Vec<Vec3>,
    ) -> Result<(), String> {
        let Self {
            commands,
            clock,
            items,
            recipes,
            research,
            table,
            ledgers,
            research_done,
            stations,
            frozen,
            player,
            fleet,
            workers,
            sites,
        } = self;
        let recipes = &**recipes;
        // A rig that merged no content has no tree, and its stations hold no
        // node.
        let no_tree = GameResearchTree::default();
        let tree = research.as_deref().unwrap_or(&no_tree);
        let world = SettleWorld {
            items,
            recipes,
            tree,
            pricing: table,
            economy: &STATION_ECONOMY,
        };
        let now = clock.play_seconds;
        let id = command.station();
        let ledger = ledgers
            .get_mut(id)
            .ok_or_else(|| format!("'{id}' is not an owned station"))?;
        let mut books =
            station_books(stations, frozen.as_deref_mut(), id).ok_or_else(|| books_fault(id))?;
        let unpaid = books.settle(ledger, research_done, now, world).unpaid;
        idle_unpaid(commands, id, unpaid);
        let StationBooks {
            mut credits,
            research: own,
            ..
        } = books;
        match command {
            StationLedgerCommand::Transfer { credits_cr, .. } => {
                let mut own = player.single_mut().map_err(|_| "no player ship")?;
                transfer_credits(&mut own.0, credits.get(), *credits_cr)?;
                info!(
                    "station ledger: '{id}' balance {} cr after a transfer of {credits_cr} cr",
                    *credits.get()
                );
            }
            StationLedgerCommand::Keep { item, count, .. } => {
                if items.get(item).is_none() {
                    return Err(format!("no item '{item}'"));
                }
                ledger.keep.insert(item.clone(), *count);
            }
            StationLedgerCommand::Ignore { item, .. } => {
                ledger.keep.remove(item);
            }
            StationLedgerCommand::Make {
                slot,
                recipe: wanted,
                ..
            } => {
                let fault = wanted
                    .as_ref()
                    .and_then(|id| make_fault(recipes, tree, id, (own, &*research_done)));
                match (ledger.slots.get_mut(*slot), fault) {
                    (None, _) => return Err(format!("'{id}' runs {} slots", ledger.slots.len())),
                    (Some(_), Some(fault)) => return Err(fault.to_string()),
                    (Some(each), None) => {
                        if each.make != *wanted {
                            each.make.clone_from(wanted);
                            each.banked_seconds = 0.0;
                        }
                    }
                }
            }
            StationLedgerCommand::BuySlot { price_cr, .. } => {
                let mut own = player.single_mut().map_err(|_| "no player ship")?;
                let price_cr = buy_slot(ledger, &mut own.0, &STATION_ECONOMY, *price_cr)?;
                info!(
                    "station ledger: '{id}' bought slot {} for {price_cr} cr",
                    ledger.slots.len()
                );
            }
            StationLedgerCommand::Settle { .. } => {}
            StationLedgerCommand::Assign { ship, run, .. } => {
                let worker = fleet
                    .assignable(*ship)
                    .ok_or("not a live owned fleet ship with a generated ID")?;
                if ledger.workers.contains_key(&worker) {
                    return Err(format!("'{worker}' is already on its books"));
                }
                if matches!(run, WorkerRunType::Mine { .. })
                    && sites.mine_run(id, &MineOreType::Nearest, frozen.as_deref())
                        != Some(run.clone())
                {
                    return Err(format!("no Mine run of '{id}'"));
                }
                let mut record = WorkerRecord::new();
                record.take_job(run);
                ledger.workers.insert(worker.clone(), record);
                let ship = *ship;
                commands.queue(move |world: &mut World| cancel_ship_order(world, ship));
                commands
                    .entity(ship)
                    .remove::<(PlayerFleetMarker, AIFollow, OwnedShipMarker, TraderMarket)>()
                    .insert((
                        StationAssignment {
                            station: id.clone(),
                            run: run.clone(),
                        },
                        Allegiance::Player,
                    ));
                info!("station ledger: '{worker}' is homed at '{id}' on {run:?}");
            }
            StationLedgerCommand::Job { worker, run, .. } => job_worker(
                commands,
                (ledgers, stations, frozen.as_deref_mut()),
                workers,
                (id, worker, run),
                world,
            )?,
            StationLedgerCommand::Ore { worker, ore, .. } => mine_ore(
                commands,
                (ledgers, stations, frozen.as_deref_mut()),
                (workers, sites),
                (id, worker, ore),
                world,
            )?,
            StationLedgerCommand::Move { worker, to, .. } => move_worker(
                commands,
                (ledgers, stations, frozen.as_deref_mut()),
                (workers, sites),
                (id, worker, to),
                (now, world, research_done),
            )?,
            StationLedgerCommand::Release { worker, .. } => release_worker(
                commands,
                (ledgers, stations, frozen.as_deref_mut()),
                (workers, taken_sides),
                (id, worker),
                world,
            )?,
        }
        Ok(())
    }
}

/// The fleet ships a [`StationLedgerCommand::Assign`] may home at a
/// station: the player's own.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct AssignableShips<'w, 's> {
    #[expect(
        clippy::type_complexity,
        reason = "an owned fleet ship its AI flies, no station"
    )]
    ships: Query<
        'w,
        's,
        &'static GeneratedBodyId,
        (
            With<OwnedShipMarker>,
            With<PlayerFleetMarker>,
            With<AISpaceshipMarker>,
            Without<StationMarker>,
        ),
    >,
}

impl AssignableShips<'_, '_> {
    /// The id of `ship` when it is a live fleet ship the player owns, flown
    /// by its AI, under a generated id.
    fn assignable(&self, ship: Entity) -> Option<GeneratedBodyId> {
        self.ships.get(ship).ok().cloned()
    }
}

/// The live station workers a [`StationLedgerCommand`] changes, and the
/// player ship and fleet a release joins.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct LedgerWorkers<'w, 's> {
    #[expect(
        clippy::type_complexity,
        reason = "the worker's id, run, order, dock, hold and balance"
    )]
    workers: Query<
        'w,
        's,
        (
            Entity,
            &'static GeneratedBodyId,
            &'static mut StationAssignment,
            Option<&'static ShipHelmOrder>,
            Has<DockedShip>,
            Option<&'static ShipInventory>,
            Option<&'static ShipCredits>,
        ),
        (
            Without<StationMarker>,
            Without<PlayerSpaceshipMarker>,
            Without<PlayerFleetMarker>,
        ),
    >,
    leader: Query<
        'w,
        's,
        Entity,
        (
            With<PlayerSpaceshipMarker>,
            With<SpaceshipRootMarker>,
            Without<StationMarker>,
        ),
    >,
    fleet: Query<'w, 's, &'static AIFollow, With<PlayerFleetMarker>>,
}

impl LedgerWorkers<'_, '_> {
    /// The live worker `worker`, if the window holds it.
    fn live(&self, worker: &GeneratedBodyId) -> Option<Entity> {
        self.workers
            .iter()
            .find(|(_, id, ..)| *id == worker)
            .map(|(entity, ..)| entity)
    }
}

/// Where a worker a [`StationLedgerCommand`] changes stands.
#[derive(Clone, Copy)]
enum WorkerAtType {
    /// In the window.
    Live(Entity),
    /// In a frozen record the command may change.
    Frozen,
}

/// The books of an owned station, its ledger and its frozen record, as a
/// worker command changes them.
type LedgerBooks<'a, 'w, 's> = (
    &'a mut StationLedgers,
    &'a mut OwnedStations<'w, 's>,
    Option<&'a mut FrozenSectors>,
);

/// Refuse a worker the books of `station` do not name.
fn on_books(
    ledgers: &StationLedgers,
    station: &GeneratedBodyId,
    worker: &GeneratedBodyId,
) -> Result<(), String> {
    if ledgers
        .get(station)
        .is_some_and(|ledger| ledger.workers.contains_key(worker))
    {
        Ok(())
    } else {
        Err(format!("'{worker}' is not on its books"))
    }
}

/// Where worker `worker` stands: live, or in a frozen record no cell job
/// or save shares. A shared record refuses, and the caller tries again.
fn locate_worker(
    workers: &LedgerWorkers,
    frozen: Option<&mut FrozenSectors>,
    worker: &GeneratedBodyId,
) -> Result<WorkerAtType, String> {
    if let Some(entity) = workers.live(worker) {
        return Ok(WorkerAtType::Live(entity));
    }
    match frozen.and_then(|frozen| frozen.ship_mut(&worker.to_string())) {
        Some(ship) if ship.assignment().is_some() => Ok(WorkerAtType::Frozen),
        _ => Err(format!(
            "'{worker}' is neither live nor in a frozen record it may change; try again later"
        )),
    }
}

/// The assignment of frozen worker `worker`, to change.
///
/// # Panics
///
/// When no record it may change holds it: [`locate_worker`] found it there
/// this frame.
fn frozen_assignment<'a>(
    frozen: Option<&'a mut FrozenSectors>,
    worker: &GeneratedBodyId,
) -> &'a mut StationAssignment {
    frozen
        .and_then(|frozen| frozen.ship_mut(&worker.to_string()))
        .and_then(|ship| ship.assignment_mut())
        .unwrap_or_else(|| panic!("station ledger: frozen worker '{worker}' was found this frame"))
}

/// Settle the books of `station` to `now`, live or frozen, under the
/// player's `research`, and put each worker they found short on Idle
/// ([`idle_unpaid`]).
fn settle_station(
    commands: &mut Commands,
    (ledgers, stations, frozen): LedgerBooks,
    station: &GeneratedBodyId,
    (now, world, research): (f64, SettleWorld<'_>, &PlayerResearch),
) -> Result<(), String> {
    let ledger = ledgers
        .get_mut(station)
        .ok_or_else(|| format!("'{station}' is not an owned station"))?;
    let mut books = station_books(stations, frozen, station).ok_or_else(|| books_fault(station))?;
    let unpaid = books.settle(ledger, research, now, world).unpaid;
    idle_unpaid(commands, station, unpaid);
    Ok(())
}

/// End worker `worker`'s frozen run in flight at once, with its yield into
/// `station`'s books, before the worker leaves its job.
fn finish_worker_run(
    (ledgers, stations, frozen): LedgerBooks,
    station: &GeneratedBodyId,
    worker: &GeneratedBodyId,
    world: SettleWorld<'_>,
) -> Result<(), String> {
    let StationLedger {
        workers,
        keep,
        markets,
        ..
    } = ledgers
        .get_mut(station)
        .ok_or_else(|| format!("'{station}' is not an owned station"))?;
    let Some(record) = workers.get_mut(worker) else {
        return Err(format!("'{worker}' is not on its books"));
    };
    if record.busy_until.is_none() {
        return Ok(());
    }
    let mut books = station_books(stations, frozen, station).ok_or_else(|| books_fault(station))?;
    yield_in_flight(
        record,
        keep,
        markets,
        books.hold.get(),
        books.credits.get(),
        world,
        &mut SettleReport::default(),
    );
    Ok(())
}

/// [`StationLedgerCommand::Job`].
fn job_worker(
    commands: &mut Commands,
    (ledgers, stations, mut frozen): LedgerBooks,
    workers: &mut LedgerWorkers,
    (station, worker, run): (&GeneratedBodyId, &GeneratedBodyId, &WorkerRunType),
    world: SettleWorld<'_>,
) -> Result<(), String> {
    on_books(ledgers, station, worker)?;
    let at = locate_worker(workers, frozen.as_deref_mut(), worker)?;
    finish_worker_run(
        (&mut *ledgers, &mut *stations, frozen.as_deref_mut()),
        station,
        worker,
        world,
    )?;
    let record = ledgers
        .get_mut(station)
        .and_then(|ledger| ledger.workers.get_mut(worker))
        .expect("on_books checked the record");
    record.take_job(run);
    match at {
        WorkerAtType::Live(entity) => {
            let (_, id, mut assignment, order, ..) = workers
                .workers
                .get_mut(entity)
                .expect("locate_worker found it live");
            assignment.run = run.clone();
            if order.is_some_and(|order| run_owns(id, &order.key)) {
                commands.queue(move |world: &mut World| cancel_ship_order(world, entity));
            }
        }
        WorkerAtType::Frozen => frozen_assignment(frozen, worker).run = run.clone(),
    }
    info!("station ledger: '{worker}' of '{station}' takes the job {run:?}");
    Ok(())
}

/// [`StationLedgerCommand::Ore`]: the kept ore changes only once the job
/// change took.
fn mine_ore(
    commands: &mut Commands,
    (ledgers, stations, frozen): LedgerBooks,
    (workers, sites): (&mut LedgerWorkers, &StationSites),
    (station, worker, ore): (&GeneratedBodyId, &GeneratedBodyId, &MineOreType),
    world: SettleWorld<'_>,
) -> Result<(), String> {
    on_books(ledgers, station, worker)?;
    if let MineOreType::Ore(item) = ore {
        if world.items.get(item).is_none() {
            return Err(format!("no item '{item}'"));
        }
    }
    let run = sites
        .mine_run(station, ore, frozen.as_deref())
        .ok_or_else(|| format!("no rock of {ore:?} stands in reach of '{station}'"))?;
    job_worker(
        commands,
        (&mut *ledgers, &mut *stations, frozen),
        workers,
        (station, worker, &run),
        world,
    )?;
    ledgers
        .get_mut(station)
        .and_then(|ledger| ledger.workers.get_mut(worker))
        .expect("on_books checked the record")
        .ore = ore.clone();
    Ok(())
}

/// [`StationLedgerCommand::Move`].
fn move_worker(
    commands: &mut Commands,
    (ledgers, stations, mut frozen): LedgerBooks,
    (workers, sites): (&mut LedgerWorkers, &StationSites),
    (station, worker, to): (&GeneratedBodyId, &GeneratedBodyId, &GeneratedBodyId),
    (now, world, research): (f64, SettleWorld<'_>, &PlayerResearch),
) -> Result<(), String> {
    if to == station {
        return Err(format!("'{to}' is its station already"));
    }
    on_books(ledgers, station, worker)?;
    match ledgers.get(to) {
        None => return Err(format!("'{to}' is not an owned station")),
        Some(ledger) if ledger.workers.contains_key(worker) => {
            return Err(format!("'{worker}' is on the books of '{to}' already"));
        }
        Some(_) => {}
    }
    let at = locate_worker(workers, frozen.as_deref_mut(), worker)?;
    settle_station(
        commands,
        (&mut *ledgers, &mut *stations, frozen.as_deref_mut()),
        to,
        (now, world, research),
    )?;
    let current = match at {
        WorkerAtType::Live(entity) => {
            let (_, _, assignment, ..) = workers
                .workers
                .get(entity)
                .expect("locate_worker found it live");
            assignment.run.clone()
        }
        WorkerAtType::Frozen => frozen_assignment(frozen.as_deref_mut(), worker).run.clone(),
    };
    // A miner keeps its ore and cuts at the new station's own site of it;
    // with none there it idles.
    let fitted = match current {
        WorkerRunType::Mine { .. } => {
            let ore = &ledgers
                .get(station)
                .and_then(|ledger| ledger.workers.get(worker))
                .expect("on_books checked the record")
                .ore;
            sites
                .mine_run(to, ore, frozen.as_deref())
                .unwrap_or(WorkerRunType::Idle)
        }
        run => run,
    };
    finish_worker_run(
        (&mut *ledgers, &mut *stations, frozen.as_deref_mut()),
        station,
        worker,
        world,
    )?;
    let mut record = ledgers
        .get_mut(station)
        .and_then(|ledger| ledger.workers.remove(worker))
        .expect("on_books checked the record");
    record.run = None;
    record.busy_until = None;
    record.due = fitted != WorkerRunType::Idle;
    record.refit_patrol = fitted == WorkerRunType::Patrol;
    ledgers
        .get_mut(to)
        .expect("checked above")
        .workers
        .insert(worker.clone(), record);
    match at {
        WorkerAtType::Live(entity) => {
            let (_, id, mut assignment, order, _, hold, credits) = workers
                .workers
                .get_mut(entity)
                .expect("locate_worker found it live");
            assignment.station = to.clone();
            assignment.run = fitted.clone();
            // A trader's load out to a market finishes its trip and comes
            // home to `to`. Any other run order is flown again from the new
            // station: a miner, `due`, flies home to it first. A worker
            // docked at its old station lets go there (`drive_worker_runs`).
            let carrying = hold.is_some_and(|hold| !hold.is_empty())
                || credits.is_some_and(|credits| credits.0 > 0);
            let to_market = order.is_some_and(|order| is_trade_key(id, &order.key));
            if order.is_some_and(|order| run_owns(id, &order.key)) && !(to_market && carrying) {
                commands.queue(move |world: &mut World| cancel_ship_order(world, entity));
            }
        }
        WorkerAtType::Frozen => {
            let assignment = frozen_assignment(frozen, worker);
            assignment.station = to.clone();
            assignment.run = fitted.clone();
        }
    }
    info!("station ledger: '{worker}' moves from '{station}' to '{to}' on {fitted:?}");
    Ok(())
}

/// [`StationLedgerCommand::Release`].
fn release_worker(
    commands: &mut Commands,
    (ledgers, stations, mut frozen): LedgerBooks,
    (workers, taken_sides): (&mut LedgerWorkers, &mut Vec<Vec3>),
    (station, worker): (&GeneratedBodyId, &GeneratedBodyId),
    world: SettleWorld<'_>,
) -> Result<(), String> {
    on_books(ledgers, station, worker)?;
    let entity = match locate_worker(workers, frozen.as_deref_mut(), worker)? {
        WorkerAtType::Live(entity) => entity,
        WorkerAtType::Frozen => {
            return Err(format!(
                "'{worker}' cannot join the fleet from a frozen record"
            ));
        }
    };
    let Ok(leader) = workers.leader.single() else {
        return Err("no player ship".to_string());
    };
    let held: Vec<Vec3> = workers
        .fleet
        .iter()
        .filter(|follow| follow.leader == leader)
        .map(|follow| follow.side)
        .chain(taken_sides.iter().copied())
        .collect();
    let Some(side) = FLEET_SIDES.into_iter().find(|side| !held.contains(side)) else {
        return Err("the fleet is full".to_string());
    };
    finish_worker_run(
        (&mut *ledgers, &mut *stations, frozen),
        station,
        worker,
        world,
    )?;
    ledgers
        .get_mut(station)
        .and_then(|ledger| ledger.workers.remove(worker))
        .expect("on_books checked the record");
    taken_sides.push(side);
    let (_, id, _, order, docked, ..) = workers
        .workers
        .get(entity)
        .expect("locate_worker found it live");
    let ours = order.is_some_and(|order| run_owns(id, &order.key));
    let undock = docked && (ours || order.is_none());
    commands
        .entity(entity)
        .remove::<(StationAssignment, TraderMarket)>()
        .insert((
            PlayerFleetMarker,
            OwnedShipMarker,
            Allegiance::Player,
            AIFollow { leader, side },
        ));
    if ours || undock {
        commands.queue(move |world: &mut World| {
            if ours {
                cancel_ship_order(world, entity);
            }
            if undock {
                world.trigger(DockingReleaseRequest { entity });
            }
        });
    }
    info!("station ledger: '{worker}' leaves '{station}' for the fleet, side {side}");
    Ok(())
}

/// What a station's jobs need from the world: the rock its miners cut at.
/// A trader picks its market per trip and a patrol flies a loop fitted
/// round its station, so neither needs more than the station.
#[derive(SystemParam)]
pub struct StationSites<'w, 's> {
    nova: Option<Res<'w, nova_gameplay::prelude::ActiveEngineRules>>,
    stations:
        Query<'w, 's, (&'static GeneratedBodyId, &'static GlobalTransform), With<StationMarker>>,
    rocks: Query<
        'w,
        's,
        (
            &'static GeneratedBodyId,
            &'static AsteroidDesignId,
            &'static GlobalTransform,
        ),
        With<AsteroidMarker>,
    >,
}

impl StationSites<'_, '_> {
    /// A mining run of station `station` for `ore`, at [`Self::mine_site`].
    /// `None` when the station has no rock of the ore in reach.
    pub fn mine_run(
        &self,
        station: &GeneratedBodyId,
        ore: &MineOreType,
        frozen: Option<&FrozenSectors>,
    ) -> Option<WorkerRunType> {
        self.mine_site(station, ore, frozen)
            .map(|site| WorkerRunType::Mine { site })
    }

    /// The rock a miner of station `station` cuts at for `ore`
    /// ([`mine_site`]). `None` when the station has no such rock in reach,
    /// or when neither the window nor a frozen record holds the station.
    pub fn mine_site(
        &self,
        station: &GeneratedBodyId,
        ore: &MineOreType,
        frozen: Option<&FrozenSectors>,
    ) -> Option<GeneratedBodyId> {
        let (at, rocks) = self.ore_rocks(station, frozen)?;
        mine_site(at, rocks, ore)
    }

    /// Each ore a rock in reach of station `station` yields
    /// ([`ores_in_reach`]). Empty when the station has none, or when neither
    /// the window nor a frozen record holds the station.
    pub fn mine_ores(
        &self,
        station: &GeneratedBodyId,
        frozen: Option<&FrozenSectors>,
    ) -> BTreeSet<ItemDesignId> {
        self.ore_rocks(station, frozen)
            .map(|(at, rocks)| ores_in_reach(at, rocks))
            .unwrap_or_default()
    }

    /// Where station `station` stands and its cell's ore-bearing rocks: the
    /// live rocks while the station is live, else the rocks frozen in its
    /// cell's record. `None` when neither holds the station.
    fn ore_rocks(
        &self,
        station: &GeneratedBodyId,
        frozen: Option<&FrozenSectors>,
    ) -> Option<(Meters3, Vec<OreRock>)> {
        if let Some((_, at)) = self.stations.iter().find(|(id, _)| *id == station) {
            let rocks = self
                .rocks
                .iter()
                .filter_map(|(id, design, rock)| {
                    let ore = self.nova.as_deref()?.asteroid_ore(design.as_str())?;
                    Some((id.clone(), Meters3::from_engine(rock.translation()), ore))
                })
                .collect();
            return Some((Meters3::from_engine(at.translation()), rocks));
        }
        let name = station.to_string();
        let (_, sector) = frozen?
            .iter()
            .find(|(_, sector)| sector.bodies().iter().any(|body| body.id() == Some(&name)))?;
        let at = sector
            .bodies()
            .iter()
            .find(|body| body.id() == Some(&name))
            .map(|body| Meters3::from_engine(body.transform().translation))?;
        let rocks = sector
            .bodies()
            .iter()
            .filter_map(|body| {
                let FrozenBodyType::Asteroid(rock) = body.body() else {
                    return None;
                };
                let ore = self.nova.as_deref()?.asteroid_ore(rock.design().as_str())?;
                let id = body.id()?.parse::<GeneratedBodyId>().ok()?;
                Some((id, Meters3::from_engine(body.transform().translation), ore))
            })
            .collect();
        Some((at, rocks))
    }
}

/// An ore-bearing rock: its id, where it stands and the ore it yields.
pub type OreRock = (GeneratedBodyId, Meters3, ItemDesignId);

/// The rock a miner of a station at `at` cuts at for `ore`: the nearest of
/// the `rocks` within [`STATION_ROCK_REACH`] of it whose ore `ore` allows,
/// first by id on a tie. `None` when no such rock stands that near.
pub fn mine_site(
    at: Meters3,
    rocks: impl IntoIterator<Item = OreRock>,
    ore: &MineOreType,
) -> Option<GeneratedBodyId> {
    rocks
        .into_iter()
        .filter(|(_, _, yields)| ore.allows(yields))
        .map(|(id, rock, _)| (rock.distance(at).get(), id))
        .filter(|(distance, _)| *distance <= STATION_ROCK_REACH.get())
        .min_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)))
        .map(|(_, id)| id)
}

/// Each ore the `rocks` within [`STATION_ROCK_REACH`] of `at` yield.
pub fn ores_in_reach(
    at: Meters3,
    rocks: impl IntoIterator<Item = OreRock>,
) -> BTreeSet<ItemDesignId> {
    rocks
        .into_iter()
        .filter(|(_, rock, _)| rock.distance(at).get() <= STATION_ROCK_REACH.get())
        .map(|(_, _, ore)| ore)
        .collect()
}

/// An owned station's hold, balance, own research and storage, live or in
/// its frozen record, and how a settle treats its workers.
struct StationBooks<'a> {
    hold: Books<'a>,
    credits: CreditsRef<'a>,
    research: &'a StationResearch,
    storage: StorageRef<'a>,
    mode: SettleModeType,
}

impl StationBooks<'_> {
    /// Settle `ledger` to `now` over these books and the player's
    /// `research`, then move the storage cap to the
    /// [`ResearchStatType::StorageCap`] bonus at the station.
    fn settle(
        &mut self,
        ledger: &mut StationLedger,
        research: &PlayerResearch,
        now: f64,
        world: SettleWorld<'_>,
    ) -> SettleReport {
        let held_by_player = player_held(research);
        let held = station_held(&held_by_player, self.research);
        self.settle_with_held(ledger, &held, &research.levels, now, world)
            .0
    }

    fn settle_with_held(
        &mut self,
        ledger: &mut StationLedger,
        held: &BTreeSet<ResearchNodeDesignId>,
        levels: &BTreeMap<ResearchNodeDesignId, u32>,
        now: f64,
        world: SettleWorld<'_>,
    ) -> (SettleReport, bool) {
        let (report, slots_changed) = settle_ledger_with_held(
            ledger,
            self.hold.get(),
            self.credits.get(),
            (held, levels),
            now,
            world,
            self.mode,
        );
        let bonus = world.tree.bonus(held, levels, ResearchStatType::StorageCap);
        self.storage.get().set_bonus(bonus);
        (report, slots_changed)
    }
}

/// The books of owned station `id`: live, or in a frozen record no cell job
/// or save shares. `None` otherwise ([`books_fault`]).
fn station_books<'a>(
    stations: &'a mut OwnedStations<'_, '_>,
    frozen: Option<&'a mut FrozenSectors>,
    id: &GeneratedBodyId,
) -> Option<StationBooks<'a>> {
    if let Some((_, hold, credits, research, storage, _)) =
        stations.iter_mut().find(|(station, ..)| *station == id)
    {
        return Some(StationBooks {
            hold: Books::Live(hold),
            credits: CreditsRef::Live(credits),
            research,
            storage: StorageRef::Live(storage),
            mode: SettleModeType::Live,
        });
    }
    let record = frozen?.station_mut(&id.to_string())?;
    let (hold, credits, research, storage) = record.books_mut();
    Some(StationBooks {
        hold: Books::Frozen(hold),
        credits: CreditsRef::Frozen(credits),
        research,
        storage: StorageRef::Frozen(storage),
        mode: SettleModeType::Frozen,
    })
}

/// Why [`station_books`] found no books for station `id`.
fn books_fault(id: &GeneratedBodyId) -> String {
    format!("'{id}' is neither live nor in a frozen record it may change")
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

/// A station's storage, live or in its frozen record.
enum StorageRef<'a> {
    Live(Mut<'a, StationStorage>),
    Frozen(&'a mut StationStorage),
}

impl StorageRef<'_> {
    fn get(&mut self) -> &mut StationStorage {
        match self {
            Self::Live(storage) => storage,
            Self::Frozen(storage) => storage,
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

/// Why `id` may not run on a line at an owned station at `advancement` that
/// holds `own` of its own, under the player's `research`, in `tree`, if it
/// may not: an unknown recipe, or a recipe above the station's tier that
/// research there does not open.
///
/// # Panics
///
/// On a held node the tree lacks: the station lint and Load refuse it.
fn make_fault(
    recipes: &GameRecipes,
    tree: &GameResearchTree,
    id: &RecipeDesignId,
    (own, research): (&StationResearch, &PlayerResearch),
) -> Option<String> {
    let station = CraftStationAt::new(tree, own, true, Some(research));
    match recipes.get(id) {
        None => Some(format!("no recipe '{id}'")),
        Some(recipe) if !recipe.runs_at(&station) => Some(format!(
            "the station's research does not open recipe '{id}'",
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

/// Forget every ledger and start the player's research again at the root
/// with the session's start role grants, on every frame `Cleanup` drops the
/// frozen ledger: a new world holds no done research, and a Load resumes the
/// saved one after this. A frame with no session (the world closing) grants
/// nothing.
///
/// The owned hull id counter is not reset here: New Game's Create starts it
/// at zero before the start ship mints, and a Load restores the saved one.
/// This frame runs after the start ship spawns.
pub(crate) fn clear_station_ledgers(
    mut ledgers: ResMut<StationLedgers>,
    mut research: ResMut<PlayerResearch>,
    tree: Option<Res<GameResearchTree>>,
    session: Option<Res<OpenWorldSession>>,
    roles: Res<GameStartRoles>,
) {
    if !ledgers.is_empty() {
        ledgers.clear();
    }
    let no_tree = GameResearchTree::default();
    let grants = session.map_or(&[][..], |session| {
        let role = roles.get_role(&session.role).unwrap_or_else(|| {
            panic!(
                "station ledger: the start role '{}' is not in the loaded content",
                session.role
            )
        });
        &role.research_grants
    });
    research.set_if_neq(PlayerResearch::new(
        tree.as_deref().unwrap_or(&no_tree),
        grants,
    ));
}

#[cfg(test)]
pub(crate) mod tests;
