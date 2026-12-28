//! Station fleets, live: the runs a living station's workers fly while their
//! cell is in the window.
//!
//! [`drive_worker_runs`] is the one system that gives a worker's run its
//! helm orders. Every frame it walks each settled, intact AI worker whose
//! [`StationAssignment`] names a run, and reads where it stands on the run
//! from the ship itself. Docked at its own station, a worker hands in what
//! its run brought, and then, when [`next_run_starts`] lets it, stays
//! [`WORKER_DWELL`] of play, cancels its Dock order and asks to be let go.
//! What it hands in and what it flies undocked is the run's own:
//!
//! - [`WorkerRunType::Mine`]: docked home with ore aboard, it unloads every
//!   stack the station's hold has room for and triggers [`StationDelivered`]
//!   per item; a station with no room keeps it docked until it has room.
//!   Undocked, with its hold full (room for less than one unit of its site's
//!   ore), with cargo aboard and no site to go back to, or under fire
//!   ([`AIThreat::under_fire`]), it takes a Dock order home; otherwise a Mine
//!   order at its site.
//! - [`WorkerRunType::Trade`]: docked home, it unloads what did not sell and
//!   hands its whole balance to the station, then loads one trip: the
//!   station's surplus ([`TradeKeepType::surplus`]) that the best market in reach
//!   takes ([`trade_load`]). A market is a live, settled, living station
//!   other than its own that trades, the player does not own, stands within
//!   [`TRADE_REACH`] of its own and does not turn it away; the best one
//!   takes the most units.
//!   Undocked with cargo, it takes a Dock order at the market that takes
//!   the most of it. Docked there, it sells each item into the market's
//!   demand ([`market_demand`]) at the market's price, once a stay, and the
//!   price goes into its own balance. A trader of a station the player owns
//!   then buys the station's KEEP shortfall there, less what it carries,
//!   at the market's ask from the station's balance. Undocked after a sale,
//!   with credits
//!   aboard, under fire with anything aboard, or with cargo no market
//!   takes, it flies home. Each load, sale and payment triggers
//!   [`WorkerTraded`]. Empty and broke with no trip to fly, it takes no
//!   order: its crew flies its own patrol beside the station, and it looks
//!   again after [`WORKER_RETRY`] of play.
//! - [`WorkerRunType::Patrol`]: undocked, it takes no order, so its crew
//!   flies the patrol loop the generator planned round the station and
//!   fights what it meets. A ship an owned station put on a patrol, or a
//!   patrol it moved, flies a loop fitted round its station instead
//!   ([`WorkerRecord::refit_patrol`]). Its shift counts from its first
//!   undocked frame; after [`StationEconomyRule::patrol_shift_seconds`] of
//!   play it takes a Dock order home.
//!
//! A worker of a station the player owns runs on its station's books
//! ([`StationLedgers`]): its station keeps what its ledger keeps, its traders
//! sell and buy only the items on that list ([`TradeKeepType::Listed`]), and
//! each run starts at the gate [`start_run`] keeps, which takes the job fee
//! ([`job_fee_cr`] of its hull price) from the station's balance, once per run.
//! A balance short of the fee puts the worker on Idle docked home, with one HUD
//! notice (`idle_unpaid`); it waits there until the player gives it a job
//! again. A trader with no trip pays nothing. A new job or station
//! ([`WorkerRecord::due`]) starts at the same gate: a miner or a patrol flies
//! home first, and a worker already docked home passes the gate again before it
//! leaves. A worker the books do not name drops its assignment. An Idle worker
//! of an owned station ([`StationLedgerCommand::Job`], or a lost site) flies
//! home on a Dock order, hands in what it carries and stays docked under that
//! order: it starts no run and pays nothing. A ship a Switch left there
//! ([`WorkerRecord::hand_in_held`]) hands in nothing until a Job other than
//! Idle.
//!
//! An order home is never cancelled for another leg: a worker that turns
//! for home docks there. A worker docked at a station that is neither its
//! home nor its market (an owned station is no market), as a
//! [`StationLedgerCommand::Move`] or a new job leaves it, lets go and flies
//! its run from there. A worker never takes the station's kept port: an
//! AI Dock order never does. A failed Dock or Mine order is retried after
//! [`WORKER_RETRY`] of play. A script order on a worker is left alone until
//! it is gone.
//!
//! A run is saved as the assignment, the hold, the balance and its
//! [`WorkerRunProgress`]: the dwell, the shift, the retry and the trip, on
//! the play clock. A world save keeps a live worker's Dock or Mine order
//! with its latches and its leg (`save::ship_orders`), so a loaded worker
//! flies on as it flew. A thawed worker carries no helm order, so the next
//! frame derives its leg again: a full miner flies home and an empty
//! one to its site; a trader with cargo flies to a market, with credits
//! home; a patrol flies on with the shift it began; a restored dock hands
//! in or sells, or waits out the rest of its dwell, then departs.
//! A frozen worker flies nothing, and a trip whose market the window does
//! not hold is not flown. Only an owned station's runs go on off the
//! window, on its books (`station_ledger`).
//!
//! A site the window holds no rock for while its station is live is gone
//! (cut out, or destroyed). A miner of one ore its owned station's books
//! keep ([`MineOreType::Ore`]) takes the next nearest rock of that ore in reach
//! of its station; any other, or one with no such rock left, brings home
//! what it carries, then its run turns [`WorkerRunType::Idle`] with a
//! warning. A miner never changes ore by itself. A station that stops
//! living, or is destroyed ([`unassign_workers_on_loss`]), loses its
//! workers: each drops its assignment with a warning and stays in the world
//! as an ordinary generated ship, with what it carries. An Idle worker of a
//! station the player does not own behaves like any other generated ship,
//! station visits included.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use bevy::prelude::*;
use nova_events::prelude::{
    EventKind, GameEvent, GeneratedBodyId, Meters, Meters3, OnDestroyedEvent,
};
#[cfg(doc)]
use nova_gameplay::prelude::StationEconomyRule;
use nova_gameplay::prelude::{
    apply_market_orders, job_fee_cr, keep_shortfall, market_demand, trade_load, DerelictShipMarker,
    GameItems, GamePricingConsts, GameRecipes, HireContract, HireDismissCommand, ItemDesignId,
    ItemTradeType, LawfulStationMarker, MarketOrder, MineOreType, NeutralizedMarker,
    OwnedShipMarker, OwnedStationMarker, PlayerFleetMarker, PlayerSpaceshipMarker, ShipCredits,
    ShipInventory, SpaceshipRootMarker, StationAssignment, StationDelivered, StationMarker,
    TradeKeepType, TraderMarket, WorkerRunProgress, WorkerRunType, WorkerTradeType, WorkerTraded,
    WorldClock, STATION_ECONOMY,
};
use nova_scenario::prelude::{AsteroidDesignId, AsteroidMarker, SpaceshipController};
use nova_ship::prelude::{
    cancel_ship_order, hull_price_cr, AILeash, AIPatrolRoute, AISpaceshipMarker, AIThreat,
    BodyRadius, DockAdmission, DockedShip, DockingConnection, DockingReleaseRequest,
    HullEnvelopeRadius, ShipDesignSections, ShipHelmOrder, ShipOrderDirective,
    ShipOrderHelmAuthority, ShipOrderReported, ShipOrderReports,
};
use nova_world::prelude::{FrozenSectors, PendingSectorShip};

#[cfg(doc)]
use crate::station_ledger::{StationLedgerCommand, WorkerRecord};
use crate::{
    clusters::{station_patrol_radius, station_patrol_route, STATION_ROCK_REACH},
    jobs::event_subject,
    layered::CLEARANCE_MARGIN,
    sector_ships::{plan_patrol, worker_patrol_key},
    station_ledger::{
        idle_unpaid, mine_run, mine_site, patrol_run, start_run, trade_run, AbstractRun,
        MarketMemory, OreRock, RunStartType, StationLedger, StationLedgers,
    },
    supply_experiment::{
        deliver_supply, plan_supply_trip, pulse_allowance_g, supply_accept, yielding_designs,
        StationSupplyBook, SupplyExperiment, SupplyStation,
    },
};

/// The play seconds a worker stays docked at home, after it handed in, or
/// at a market, after it sold, before it leaves.
pub const WORKER_DWELL: f64 = 10.0;

/// The play seconds a worker waits after a failed Dock or Mine order before
/// it takes the order again, and a trader with no trip before it looks
/// again.
pub const WORKER_RETRY: f64 = 30.0;

/// How far from its own station a trader's market may stand, root to root.
/// A civilization's stations stand on nearby nodes of the 50 km cluster
/// lattice, each anchor jittered up to 10 km per axis: an axis neighbour is
/// 30-70 km off and a face-diagonal one at most about 101 km. This reaches
/// both in nearly every draw. Civilizations stand at least 160 km apart, so
/// a market is always a station of the trader's own civilization. The
/// window must hold both stations for a trip to fly.
pub const TRADE_REACH: Meters = Meters(100_000.0);

/// The helm order key a worker's Mine order is reported under.
pub(crate) fn mine_key(worker: &GeneratedBodyId) -> String {
    format!("{worker}_mine")
}

/// The helm order key a worker's Dock order home is reported under.
pub(crate) fn home_key(worker: &GeneratedBodyId) -> String {
    format!("{worker}_home")
}

/// The helm order key a trader's Dock order at a market is reported under.
pub(crate) fn trade_key(worker: &GeneratedBodyId) -> String {
    format!("{worker}_trade")
}

/// Whether `text` begins with the canonical decimal spelling of `value`,
/// returning the remaining suffix.
fn strip_u32(text: &str, value: u32) -> Option<&str> {
    let mut buf = [0u8; 10];
    let mut n = value;
    let mut i = buf.len();
    loop {
        i -= 1;
        buf[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    let digits = std::str::from_utf8(&buf[i..]).expect("ascii digits");
    text.strip_prefix(digits)
}

/// Whether `text` begins with `SectorCoord`'s signed index slug for `index`,
/// returning the remaining suffix.
fn strip_index_slug(text: &str, index: i32) -> Option<&str> {
    let text = if index < 0 {
        text.strip_prefix('n')?
    } else {
        text
    };
    strip_u32(text, index.unsigned_abs())
}

/// Whether `text` equals `worker.to_string()`, without allocating a `String`.
fn matches_body_id(worker: &GeneratedBodyId, text: &str) -> bool {
    let Some(rest) = text.strip_prefix("sector_") else {
        return false;
    };
    let Some(rest) = strip_index_slug(rest, worker.origin.x).and_then(|s| s.strip_prefix('_'))
    else {
        return false;
    };
    let Some(rest) = strip_index_slug(rest, worker.origin.y).and_then(|s| s.strip_prefix('_'))
    else {
        return false;
    };
    let Some(rest) = strip_index_slug(rest, worker.origin.z).and_then(|s| s.strip_prefix('_'))
    else {
        return false;
    };
    let Some(rest) = rest
        .strip_prefix(worker.stem.as_str())
        .and_then(|s| s.strip_prefix('_'))
    else {
        return false;
    };
    strip_u32(rest, worker.index) == Some("")
}

/// Whether `key` equals `home_key(worker)` without allocating.
pub(crate) fn is_home_key(worker: &GeneratedBodyId, key: &str) -> bool {
    key.strip_suffix("_home")
        .is_some_and(|prefix| matches_body_id(worker, prefix))
}

/// Whether `key` equals `trade_key(worker)` without allocating.
pub(crate) fn is_trade_key(worker: &GeneratedBodyId, key: &str) -> bool {
    key.strip_suffix("_trade")
        .is_some_and(|prefix| matches_body_id(worker, prefix))
}

/// Whether `key` is one of the keys a worker's run orders carry.
pub(crate) fn run_owns(worker: &GeneratedBodyId, key: &str) -> bool {
    key.strip_suffix("_mine")
        .or_else(|| key.strip_suffix("_home"))
        .or_else(|| key.strip_suffix("_trade"))
        .is_some_and(|prefix| matches_body_id(worker, prefix))
}

/// One live station a worker may work for or trade at.
struct LiveStation<'a> {
    entity: Entity,
    at: Meters3,
    /// Carries its hold: a thawed station gets it when it settles.
    settled: bool,
    /// Intact and not derelict.
    living: bool,
    /// The player owns it: its workers run on its books, and it is no
    /// worker's market.
    owned: bool,
    /// Its market does not deal in contraband.
    lawful: bool,
    /// What it keeps and prices by.
    market: Option<&'a TraderMarket>,
}

/// Where a worker flies next.
#[derive(Clone, Copy, Debug, PartialEq)]
enum LegType {
    /// Dock at its own station.
    Home,
    /// Dock at a market station.
    Market(Entity),
    /// Cut ore at the rock.
    Mine(Entity),
    /// No order: its crew flies its own patrol.
    Free,
    /// Its mining site is gone: its run turns Idle.
    TurnIdle,
}

/// The station fleet's `Update` systems: the run driver
/// ([`drive_worker_runs`]). They run while any worker stands live.
/// `NovaWorldBasePlugin` orders them after the station visits and before
/// the job boards.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct StationFleetSystems;

/// Flies the runs of every live station worker, unassigns the workers of
/// a destroyed station, runs the shifts of workers hired into the player's
/// fleet (`hire_shifts`), and takes the player's fleet orders
/// (`fleet_orders`).
///
/// Workers live in the open world, so `NovaWorldBasePlugin` adds this
/// plugin. It does not need a streamed world: a range adds it alone to fly
/// a station's workers in a void. The app supplies the [`WorldClock`] that
/// times each dwell and retry. `nova_world` advances it while a world
/// streams; with no world, the app advances it itself.
pub struct StationFleetPlugin;

impl Plugin for StationFleetPlugin {
    fn build(&self, app: &mut App) {
        app.configure_sets(
            Update,
            StationFleetSystems.run_if(any_with_component::<StationAssignment>),
        );
        app.add_systems(Update, drive_worker_runs.in_set(StationFleetSystems));
        app.add_message::<HireDismissCommand>();
        app.add_systems(
            Update,
            crate::hire_shifts::run_hire_shifts
                .run_if(any_with_component::<HireContract>)
                .before(StationFleetSystems),
        );
        app.add_observer(unassign_workers_on_loss);
        app.add_observer(drop_run_progress_with_assignment);
        crate::station_ledger::build(app);
        crate::fleet_orders::build(app);
        crate::hull_names::build(app);
        #[cfg(feature = "debug")]
        crate::supply_experiment::build(app);
        app.configure_sets(
            Update,
            crate::station_ledger::StationLedgerSystems.before(StationFleetSystems),
        );
    }
}

/// A worker that drops its assignment drops its run progress: a later
/// assignment starts its run fresh.
fn drop_run_progress_with_assignment(
    remove: On<Remove<StationAssignment>>,
    mut commands: Commands,
) {
    // A despawned worker takes its progress with it.
    commands
        .entity(remove.entity)
        .try_remove::<WorkerRunProgress>();
}

/// Fly every live worker's run. See the module docs for the rules.
#[expect(
    clippy::too_many_arguments,
    reason = "one system owning every worker's run, the holds, the balances and the progress"
)]
#[expect(
    clippy::type_complexity,
    reason = "the worker and station queries each read their markers"
)]
pub(crate) fn drive_worker_runs(
    mut commands: Commands,
    clock: Res<WorldClock>,
    items: Res<GameItems>,
    nova: Option<Res<nova_gameplay::prelude::ActiveEngineRules>>,
    recipes: Res<GameRecipes>,
    table: Res<GamePricingConsts>,
    admission: DockAdmission,
    mut workers: Query<
        (
            (
                Entity,
                &GeneratedBodyId,
                &mut StationAssignment,
                &mut WorkerRunProgress,
                Has<ShipInventory>,
                Option<&AIThreat>,
                Option<&ShipDesignSections>,
            ),
            (
                Option<&ShipHelmOrder>,
                Has<ShipOrderReported>,
                Has<ShipOrderHelmAuthority>,
                Option<&DockedShip>,
                Has<ShipOrderReports>,
            ),
            (
                Has<AISpaceshipMarker>,
                Has<NeutralizedMarker>,
                Has<DerelictShipMarker>,
                Has<PlayerSpaceshipMarker>,
                Has<PlayerFleetMarker>,
                Has<OwnedShipMarker>,
            ),
        ),
        (With<SpaceshipRootMarker>, Without<StationMarker>),
    >,
    stations: Query<
        (
            (
                Entity,
                &GeneratedBodyId,
                &GlobalTransform,
                Option<&TraderMarket>,
            ),
            (
                Has<ShipInventory>,
                Has<DerelictShipMarker>,
                Has<NeutralizedMarker>,
                Has<OwnedStationMarker>,
                Has<LawfulStationMarker>,
            ),
        ),
        With<StationMarker>,
    >,
    rocks: Query<
        (
            Entity,
            &GeneratedBodyId,
            &AsteroidDesignId,
            &GlobalTransform,
        ),
        With<AsteroidMarker>,
    >,
    connections: Query<&DockingConnection>,
    mut holds: Query<&mut ShipInventory>,
    mut balances: Query<&mut ShipCredits>,
    mut ledgers: ResMut<StationLedgers>,
    (experiment, book): (
        Option<Res<SupplyExperiment>>,
        Option<ResMut<StationSupplyBook>>,
    ),
) {
    let now = clock.play_seconds;
    let table = &table;
    // EXPERIMENT (#947): a fixture's switch turns the miners of public
    // stations into Supply workers. See `supply_experiment`.
    let mut supply = match (experiment, book) {
        (None, _) => None,
        (Some(experiment), Some(book)) => Some((experiment.reserve_g, book)),
        (Some(_), None) => panic!("supply experiment: the switch is on with no StationSupplyBook"),
    };
    if workers.is_empty() {
        return;
    }
    let live_stations: BTreeMap<&GeneratedBodyId, LiveStation> = stations
        .iter()
        .map(
            |((entity, id, at, market), (settled, derelict, neutralized, owned, lawful))| {
                (
                    id,
                    LiveStation {
                        entity,
                        at: Meters3::from_engine(at.translation()),
                        settled,
                        living: !(derelict || neutralized),
                        owned,
                        lawful,
                        market,
                    },
                )
            },
        )
        .collect();
    // Built lazily on the first mining worker that inspects rocks: frames with
    // only traders/patrols/idle or docked miners skip hashing every asteroid.
    let mut live_rocks: Option<HashMap<&GeneratedBodyId, (Entity, &AsteroidDesignId, Meters3)>> =
        None;

    for (
        (worker, id, mut assignment, mut progress, settled, threat, sections),
        (order, reported, authority, docked, has_reports),
        (ai, neutralized, derelict, player, fleet, owned),
    ) in &mut workers
    {
        if !ai || neutralized || derelict || player || fleet || owned || !settled {
            continue;
        }
        // A station out of the window is frozen with its worker, or the
        // worker drifted out of its cell: either way nothing flies.
        let Some(station) = live_stations.get(&assignment.station) else {
            continue;
        };
        if assignment.run == WorkerRunType::Idle && !station.owned {
            continue;
        }
        if !station.settled {
            continue;
        }
        let ours = order.is_some_and(|order| run_owns(id, &order.key));
        let flying_home = order.is_some_and(|order| is_home_key(id, &order.key));
        if !station.living {
            warn!(
                "nova_world_base: worker '{id}' drops its assignment: '{}' is no longer a living \
                 station",
                assignment.station
            );
            commands.entity(worker).remove::<StationAssignment>();
            if ours {
                commands.queue(move |world: &mut World| cancel_ship_order(world, worker));
            }
            continue;
        }
        // EXPERIMENT (#947): a miner of a public station with a market
        // flies Supply trips.
        let supplied = supply.is_some()
            && !station.owned
            && station.market.is_some()
            && matches!(assignment.run, WorkerRunType::Mine { .. });
        // A station that turned owned since `open_owned_ledgers` last ran
        // has no books yet: its workers wait for them.
        if station.owned && ledgers.get(&assignment.station).is_none() {
            continue;
        }
        if station.owned
            && ledgers
                .get(&assignment.station)
                .is_some_and(|ledger| !ledger.workers.contains_key(id))
        {
            warn!(
                "nova_world_base: worker '{id}' drops its assignment: the player owns '{}' and \
                 its books do not name the worker",
                assignment.station
            );
            commands.entity(worker).remove::<StationAssignment>();
            if ours {
                commands.queue(move |world: &mut World| cancel_ship_order(world, worker));
            }
            continue;
        }
        if order.is_some() && !ours {
            // A script ordered the worker elsewhere: the run gives way.
            continue;
        }
        // Only a station the player owns keeps a picked ore, on its books.
        if let WorkerRunType::Mine { site } = &assignment.run {
            let picked_ore = station
                .owned
                .then(|| ledgers.get(&assignment.station))
                .flatten()
                .and_then(|ledger| ledger.workers.get(id))
                .and_then(|record| match &record.ore {
                    MineOreType::Ore(ore) => Some(ore),
                    MineOreType::Nearest => None,
                });
            if let Some(ore) = picked_ore {
                let rocks_map = live_rocks.get_or_insert_with(|| collect_live_rocks(&rocks));
                if !rocks_map.contains_key(site) {
                    // Its rock is gone: it takes the next nearest rock of its
                    // ore. With none left in reach it turns Idle at once, even
                    // on its way to the home gate: it never takes another ore.
                    let ore = MineOreType::Ore(ore.clone());
                    match mine_site(station.at, ore_rocks(rocks_map, nova.as_deref()), &ore) {
                        Some(next) => {
                            info!(
                                "nova_world_base: miner '{id}' moves from its gone rock '{site}' \
                                 to '{next}'"
                            );
                            assignment.run = WorkerRunType::Mine { site: next };
                        }
                        None => {
                            warn!(
                                "nova_world_base: miner '{id}' stops mining: no rock of its ore \
                                 is left in reach; its run turns Idle"
                            );
                            assignment.run = WorkerRunType::Idle;
                            if let Some(record) = ledgers
                                .get_mut(&assignment.station)
                                .and_then(|ledger| ledger.workers.get_mut(id))
                            {
                                record.take_job(&WorkerRunType::Idle);
                            }
                        }
                    }
                }
            }
        }
        let record = station
            .owned
            .then(|| ledgers.get(&assignment.station))
            .flatten()
            .and_then(|ledger| ledger.workers.get(id));
        // A new job or station starts its first run at the home gate.
        let due = record.is_some_and(|record| record.due);
        if assignment.run == WorkerRunType::Patrol
            && record.is_some_and(|record| record.refit_patrol)
        {
            let (id, home) = (id.clone(), assignment.station.clone());
            let at = station.entity;
            commands.queue(move |world: &mut World| {
                fit_station_patrol(world, (worker, &id), (at, &home))
            });
        }
        let state = &mut *progress;
        let install = |commands: &mut Commands, key: String, directive: ShipOrderDirective| {
            if !has_reports {
                commands.entity(worker).insert(ShipOrderReports::default());
            }
            commands
                .entity(worker)
                .insert((ShipHelmOrder::new(key, directive), ShipOrderHelmAuthority));
        };
        let host = docked
            .and_then(|docked| connections.get(docked.connection).ok())
            .map(|connection| {
                if connection.first_ship == worker {
                    connection.second_ship
                } else {
                    connection.first_ship
                }
            });

        if let Some(host) = host {
            if state.leaving {
                continue;
            }
            let at_home = host == station.entity;
            let host_owned = live_stations
                .values()
                .any(|each| each.entity == host && each.owned);
            // EXPERIMENT (#947): a Supply miner stays to sell only where its
            // own order docked it.
            let supply_sale = supplied && order.is_some_and(|order| is_trade_key(id, &order.key));
            if !at_home && ((assignment.run != WorkerRunType::Trade && !supply_sale) || host_owned)
            {
                // Docked somewhere else, never by a run's own order: an owned
                // station is no market. A move to another station or a new
                // job left it there, or it thawed there: it lets go and
                // flies its run from where it stands.
                // A script order returned above, so any order here is the
                // run's own.
                info!(
                    "nova_world_base: worker '{id}' leaves a station that is not its home \
                     '{}'",
                    assignment.station
                );
                state.leaving = true;
                commands.queue(move |world: &mut World| {
                    cancel_ship_order(world, worker);
                    world.trigger(DockingReleaseRequest { entity: worker });
                });
                continue;
            }
            if assignment.run == WorkerRunType::Idle {
                // An Idle worker of an owned station waits docked home: it
                // hands in what it carries and starts nothing. The order
                // holds it so its own AI never flies the docked hull. A ship
                // a Switch left keeps its hold until the player gives it work.
                let held = ledgers
                    .get(&assignment.station)
                    .and_then(|ledger| ledger.workers.get(id))
                    .is_some_and(|record| record.hand_in_held);
                if !held {
                    hand_in_idle(
                        &mut commands,
                        &items,
                        (&mut holds, &mut balances),
                        (worker, id),
                        station.entity,
                    );
                }
                if order.is_none() {
                    install(
                        &mut commands,
                        home_key(id),
                        ShipOrderDirective::Dock { station: host },
                    );
                }
                continue;
            }
            if at_home && due {
                // A new job came while the worker stayed home after its
                // hand-in: its run starts at the gate before it leaves.
                state.dwell_from = None;
            }
            if state.dwell_from.is_none() {
                let done = if let Some((reserve_g, book)) =
                    supply.as_mut().filter(|_| supplied && at_home)
                {
                    // A Supply hand-in never keeps the worker docked: what
                    // the station takes or has no room for stays aboard.
                    let target = &station
                        .market
                        .expect("a Supply station has a market")
                        .target;
                    deliver_supply(
                        &mut commands,
                        &items,
                        book,
                        &mut holds,
                        (worker, id),
                        (station.entity, &assignment.station),
                        target,
                        *reserve_g,
                    );
                    if state.sold {
                        // After a sale the worker's whole balance goes home,
                        // as a trader's does.
                        let Ok([mut own, mut home]) =
                            balances.get_many_mut([worker, station.entity])
                        else {
                            panic!("supply experiment: '{id}' or its station has no balance");
                        };
                        let credits_cr = std::mem::take(&mut own.0);
                        if credits_cr > 0 {
                            home.0 = home.0.saturating_add(credits_cr);
                            book.paid(&assignment.station, id, credits_cr);
                            commands.trigger(WorkerTraded {
                                worker,
                                station: station.entity,
                                trade: WorkerTradeType::Paid { credits_cr },
                            });
                        }
                    }
                    true
                } else if at_home {
                    let room_g = holds.get(worker).map_or(0, |hold| hold.capacity_g());
                    let gate = station
                        .owned
                        .then(|| ledgers.get_mut(&assignment.station))
                        .flatten()
                        .map(|ledger| {
                            let run = match &assignment.run {
                                WorkerRunType::Mine { .. } => own_run(
                                    &items,
                                    nova.as_deref(),
                                    &assignment.run,
                                    station,
                                    live_rocks.get_or_insert_with(|| collect_live_rocks(&rocks)),
                                    room_g,
                                ),
                                WorkerRunType::Patrol => Some(patrol_run(&STATION_ECONOMY)),
                                WorkerRunType::Trade | WorkerRunType::Idle => None,
                            };
                            OwnedGate {
                                fee_cr: worker_fee_cr(&items, &recipes, id, sections),
                                run,
                                ledger,
                            }
                        });
                    hand_in(
                        &mut commands,
                        &items,
                        (&mut holds, &mut balances),
                        (worker, id, &assignment, &mut *state),
                        (station, gate),
                        (&live_stations, &admission),
                    )
                } else {
                    let market = live_stations
                        .values()
                        .find(|market| market.entity == host)
                        .filter(|market| market.living && market.settled);
                    if let Some(market) = market {
                        let keep_buy = station
                            .owned
                            .then(|| ledgers.get(&assignment.station))
                            .flatten()
                            .map(|ledger| (station.entity, &ledger.keep));
                        sell(
                            &mut commands,
                            &items,
                            table,
                            (&mut holds, &mut balances),
                            (worker, id),
                            market,
                            keep_buy,
                        );
                    }
                    state.sold = true;
                    true
                };
                if done {
                    state.dwell_from = Some(now);
                }
            }
            if order.is_none() {
                // A restored dock after a thaw or a Load: the order holds it
                // so the worker's own AI never flies the docked hull.
                let key = if at_home { home_key(id) } else { trade_key(id) };
                install(
                    &mut commands,
                    key,
                    ShipOrderDirective::Dock { station: host },
                );
            } else if state
                .dwell_from
                .is_some_and(|from| now - from >= WORKER_DWELL)
            {
                info!(
                    "nova_world_base: worker '{id}' leaves {} at {now:.1} s of play",
                    if at_home { "home" } else { "its market" }
                );
                *state = WorkerRunProgress {
                    leaving: true,
                    sold: !at_home && state.sold,
                    ..WorkerRunProgress::default()
                };
                commands.queue(move |world: &mut World| {
                    cancel_ship_order(world, worker);
                    world.trigger(DockingReleaseRequest { entity: worker });
                });
            }
            continue;
        }
        if docked.is_some() {
            // A dock whose connection is gone this frame: the undock lands
            // next frame.
            continue;
        }
        state.leaving = false;
        // A stay that ended without its dwell, by a move or a release, must
        // not count against the next one.
        state.dwell_from = None;

        let Ok(hold) = holds.get(worker) else {
            continue;
        };
        let under_fire = threat.is_some_and(AIThreat::under_fire);
        let supply_leg = match supply.as_mut().filter(|_| supplied) {
            Some((reserve_g, book)) => {
                let Ok(home_hold) = holds.get(station.entity) else {
                    unreachable!("a settled station carries its hold");
                };
                let StationAssignment { station: home, run } = &mut *assignment;
                let seller = balances.contains(worker);
                let rocks_map = live_rocks.get_or_insert_with(|| collect_live_rocks(&rocks));
                Some(supply_leg(
                    &items,
                    nova.as_deref(),
                    (book, *reserve_g),
                    (worker, id, run, &mut *state, sections),
                    (home, station, home_hold),
                    (hold, rocks_map),
                    (&holds, &live_stations, &admission, seller),
                    (now, under_fire, ours),
                ))
            }
            None => None,
        };
        let leg = match &assignment.run {
            _ if supply_leg.is_some() => supply_leg.expect("matched Some"),
            WorkerRunType::Mine { site, .. } => {
                // A rock of a kind that yields no ore is no site: the planner
                // never picks one, and the run treats it as gone.
                let rocks_map = live_rocks.get_or_insert_with(|| collect_live_rocks(&rocks));
                let site_rock = rocks_map.get(site).and_then(|&(rock, design, _)| {
                    nova.as_deref()?
                        .asteroid_ore(design.as_str())
                        .map(|ore| (rock, ore))
                });
                let free_g = hold.free_g(&items);
                let full = site_rock
                    .as_ref()
                    .map_or(free_g == 0, |(_, ore)| free_g < items.design(ore).mass_g);
                let carrying = !hold.is_empty();
                if full || under_fire || (carrying && site_rock.is_none()) {
                    LegType::Home
                } else {
                    site_rock.map_or(LegType::TurnIdle, |(rock, _)| LegType::Mine(rock))
                }
            }
            WorkerRunType::Trade => {
                let carrying = !hold.is_empty();
                let credits = balances.get(worker).map_or(0, |credits| credits.0);
                if credits > 0 || (carrying && (state.sold || under_fire)) {
                    LegType::Home
                } else if carrying {
                    market_for_cargo(
                        &holds,
                        hold,
                        reachable_markets(&live_stations, &admission, worker, station),
                    )
                    .map_or(LegType::Home, LegType::Market)
                } else if under_fire || state.retry_at.is_some_and(|retry| now < retry) {
                    LegType::Free
                } else {
                    let trade_keep = if station.owned {
                        ledgers
                            .get(&assignment.station)
                            .map(|ledger| TradeKeepType::Listed(&ledger.keep))
                    } else {
                        station
                            .market
                            .map(|market| TradeKeepType::Market(&market.target))
                    };
                    let has_trip = trade_keep
                        .and_then(|keep| {
                            plan_trip(
                                &items,
                                &holds,
                                (station, keep),
                                reachable_markets(&live_stations, &admission, worker, station),
                                hold.free_g(&items),
                            )
                        })
                        .is_some();
                    if has_trip {
                        state.logged_idle = false;
                        LegType::Home
                    } else {
                        if !state.logged_idle {
                            info!(
                                "nova_world_base: trader '{id}' finds no trip from '{}': it waits \
                                 beside its station",
                                assignment.station
                            );
                            state.logged_idle = true;
                        }
                        state.retry_at = Some(now + WORKER_RETRY);
                        LegType::Free
                    }
                }
            }
            WorkerRunType::Patrol => {
                let from = *state.shift_from.get_or_insert(now);
                if now - from >= f64::from(STATION_ECONOMY.patrol_shift_seconds) {
                    LegType::Home
                } else {
                    LegType::Free
                }
            }
            // Only an owned station's Idle worker gets here: it waits docked
            // home.
            WorkerRunType::Idle => LegType::Home,
        };
        // A miner or a patrol on a new job or station flies home to start
        // it at the gate; a trader's every trip starts there already.
        let leg = if due
            && matches!(
                assignment.run,
                WorkerRunType::Mine { .. } | WorkerRunType::Patrol
            ) {
            LegType::Home
        } else {
            leg
        };

        if ours && reported && !authority {
            // The order failed: wait, then take the leg again.
            warn!(
                "nova_world_base: worker '{id}' order '{}' failed; retrying in {WORKER_RETRY:.0} \
                 s of play",
                order.map_or("", |order| order.key.as_str())
            );
            state.retry_at = Some(now + WORKER_RETRY);
            commands.queue(move |world: &mut World| cancel_ship_order(world, worker));
            continue;
        }
        if ours {
            // An order home holds; any other gives way to a leg home or to
            // no leg at all.
            if !flying_home && matches!(leg, LegType::Home | LegType::Free | LegType::TurnIdle) {
                if under_fire && leg == LegType::Home {
                    info!("nova_world_base: worker '{id}' is under fire and runs home");
                }
                commands.queue(move |world: &mut World| cancel_ship_order(world, worker));
            }
            continue;
        }
        if state.retry_at.is_some_and(|retry| now < retry) {
            continue;
        }
        state.retry_at = None;
        match leg {
            LegType::Home => install(
                &mut commands,
                home_key(id),
                ShipOrderDirective::Dock {
                    station: station.entity,
                },
            ),
            LegType::Market(market) => install(
                &mut commands,
                trade_key(id),
                ShipOrderDirective::Dock { station: market },
            ),
            LegType::Mine(rock) => {
                install(
                    &mut commands,
                    mine_key(id),
                    ShipOrderDirective::Mine { rock },
                );
            }
            LegType::Free => {}
            LegType::TurnIdle => {
                warn!(
                    "nova_world_base: worker '{id}' stops mining: its site is gone; its run \
                     turns Idle"
                );
                assignment.run = WorkerRunType::Idle;
                // An Idle worker has no timetable: its frozen station runs
                // nothing for it.
                if let Some(record) = ledgers
                    .get_mut(&assignment.station)
                    .and_then(|ledger| ledger.workers.get_mut(id))
                {
                    record.run = None;
                }
            }
        }
    }
}

/// EXPERIMENT (#947): the undocked leg of a Supply miner, by its open trip.
///
/// - With a trip it mines the trip's ore until the trip's progress
///   ([`SupplyTrip::progress`]) reaches its count, the stop rule halts it
///   ([`SupplyTrip::halted`]) or its hold is full, then flies home. A gone
///   rock moves it to the nearest rock of that ore; with none left the trip
///   is voided.
/// - After a sale it flies home to hand in the price.
/// - With surplus aboard and no trip it flies home when home would take one
///   unit ([`supply_accept`]), else to the market of `markets` that buys the
///   most ([`market_for_cargo`]).
/// - Else it takes the station's next trip ([`plan_supply_trip`]) only when
///   the load and [`pulse_allowance_g`] fit in its free grams.
/// - Else it waits beside the station for [`WORKER_RETRY`].
///
/// [`SupplyTrip::progress`]: crate::supply_experiment::SupplyTrip::progress
/// [`SupplyTrip::halted`]: crate::supply_experiment::SupplyTrip::halted
/// Index live asteroids by generated id when a mining worker needs them.
fn collect_live_rocks<'a>(
    rocks: &'a Query<
        (
            Entity,
            &GeneratedBodyId,
            &AsteroidDesignId,
            &GlobalTransform,
        ),
        With<AsteroidMarker>,
    >,
) -> HashMap<&'a GeneratedBodyId, (Entity, &'a AsteroidDesignId, Meters3)> {
    rocks
        .iter()
        .map(|(entity, id, design, at)| {
            (id, (entity, design, Meters3::from_engine(at.translation())))
        })
        .collect()
}

/// Markets in [`TRADE_REACH`] of `station` that `worker` may dock at, in
/// station id order.
fn reachable_markets<'a>(
    live_stations: &'a BTreeMap<&'a GeneratedBodyId, LiveStation<'a>>,
    admission: &'a DockAdmission,
    worker: Entity,
    station: &'a LiveStation<'a>,
) -> impl Iterator<Item = (&'a GeneratedBodyId, &'a LiveStation<'a>)> + 'a {
    live_stations
        .iter()
        .filter(move |(_, market)| {
            market.entity != station.entity
                && market.settled
                && market.living
                && !market.owned
                && market.market.is_some()
                && market.at.distance(station.at).get() <= TRADE_REACH.get()
                && !admission.turns_away(worker, market.entity)
        })
        .map(|(id, market)| (*id, market))
}

#[expect(
    clippy::too_many_arguments,
    reason = "one leg reads the book, the worker, its home, the rocks and the markets"
)]
fn supply_leg(
    items: &GameItems,
    nova: Option<&nova_gameplay::prelude::ActiveEngineRules>,
    (book, reserve_g): (&mut StationSupplyBook, u32),
    (worker, id, run, state, sections): (
        Entity,
        &GeneratedBodyId,
        &mut WorkerRunType,
        &mut WorkerRunProgress,
        Option<&ShipDesignSections>,
    ),
    (home, station, home_hold): (&GeneratedBodyId, &LiveStation, &ShipInventory),
    (hold, rocks): (
        &ShipInventory,
        &HashMap<&GeneratedBodyId, (Entity, &AsteroidDesignId, Meters3)>,
    ),
    (holds, live_stations, admission, seller): (
        &Query<&mut ShipInventory>,
        &BTreeMap<&GeneratedBodyId, LiveStation<'_>>,
        &DockAdmission,
        bool,
    ),
    (now, under_fire, ours): (f64, bool, bool),
) -> LegType {
    let WorkerRunType::Mine { site } = run else {
        unreachable!("the driver flies Supply trips for miners only");
    };
    if under_fire {
        return LegType::Home;
    }
    let target = &station
        .market
        .expect("the driver flies Supply trips for stations with a market")
        .target;
    let home_side = SupplyStation {
        id: home,
        target,
        hold: home_hold,
    };
    if let Some(trip) = book.trip(home, id).cloned() {
        if trip.progress() >= trip.count
            || trip.halted
            || hold.free_g(items) < items.design(&trip.ore).mass_g
        {
            return LegType::Home;
        }
        let site_rock = rocks.get(site).and_then(|&(rock, design, _)| {
            (nova?.asteroid_ore_id(design.as_str())? == trip.ore.as_str()).then_some(rock)
        });
        if let Some(rock) = site_rock {
            return LegType::Mine(rock);
        }
        match mine_site(
            station.at,
            ore_rocks(rocks, nova),
            &MineOreType::Ore(trip.ore),
        ) {
            Some(next) => {
                info!("supply experiment: '{id}' moves from its gone rock '{site}' to '{next}'");
                let rock = rocks[&next].0;
                *site = next;
                return LegType::Mine(rock);
            }
            None => book.void(home, id, "no rock of its ore is left in reach"),
        }
    }
    if state.sold {
        return LegType::Home;
    }
    if state.retry_at.is_some_and(|retry| now < retry) {
        return LegType::Free;
    }
    let carrying = !hold.is_empty();
    if carrying {
        if !supply_accept(items, &home_side, book, id, hold, reserve_g).is_empty() {
            state.logged_idle = false;
            return LegType::Home;
        }
        if let Some(market) = seller
            .then(|| {
                market_for_cargo(
                    holds,
                    hold,
                    reachable_markets(live_stations, admission, worker, station),
                )
            })
            .flatten()
        {
            info!("supply experiment: '{id}' flies its surplus to a market that buys it");
            state.logged_idle = false;
            return LegType::Market(market);
        }
        if !state.logged_idle {
            info!("supply experiment: '{id}' keeps its surplus: no station in reach takes it");
        }
    }
    if ours {
        // An order from before the trip: it gives way first.
        return LegType::Free;
    }
    let ores: BTreeSet<ItemDesignId> = ore_rocks(rocks, nova)
        .filter(|(_, at, _)| at.distance(station.at).get() <= STATION_ROCK_REACH.get())
        .map(|(_, _, ore)| ore)
        .collect();
    // The load and a full stop allowance at every rock that pays ore must
    // fit in the grams actually free, or no trip issues: the stop rule
    // would halt it short of its count.
    let free_g = hold.free_g(items);
    let allowance_g = pulse_allowance_g(
        items,
        nova,
        sections,
        yielding_designs(nova, rocks.values().map(|(_, design, _)| *design)),
    );
    let room_g = allowance_g
        .as_ref()
        .ok()
        .and_then(|allowance_g| u64::from(free_g).checked_sub(*allowance_g))
        .map(|room_g| u32::try_from(room_g).expect("room under free_g fits u32"));
    let planned = room_g
        .and_then(|room_g| plan_supply_trip(items, &home_side, book, &ores, room_g, reserve_g));
    if let Some((ore, count)) = planned.as_ref().filter(|_| carrying) {
        info!(
            "supply experiment: '{id}' carries surplus with {free_g} g free and a stop \
             allowance of {allowance_g:?} g: {ore} x {count} fits"
        );
    }
    if planned.is_none() {
        if let Some(wanted) = plan_supply_trip(items, &home_side, book, &ores, free_g, reserve_g) {
            book.refuse(home, id, wanted, free_g, allowance_g, state.logged_idle);
        }
    }
    let Some((ore, count)) = planned else {
        if !state.logged_idle {
            info!("supply experiment: '{home}' has no trip for '{id}': it waits");
            state.logged_idle = true;
        }
        state.retry_at = Some(now + WORKER_RETRY);
        return LegType::Free;
    };
    let next = mine_site(
        station.at,
        ore_rocks(rocks, nova),
        &MineOreType::Ore(ore.clone()),
    )
    .expect("ores_in_reach found a rock of the planned ore");
    book.issue(items, home, id, (ore, count), hold);
    state.logged_idle = false;
    let rock = rocks[&next].0;
    *site = next;
    LegType::Mine(rock)
}

/// The run gate of a worker docked at a station the player owns: the
/// station's books, the fee one run costs and the timetable of a mining
/// run or a patrol shift, as the window shows them.
struct OwnedGate<'a> {
    ledger: &'a mut StationLedger,
    fee_cr: u32,
    run: Option<AbstractRun>,
}

/// The job fee of one run of worker `id`: [`job_fee_cr`] of its hull price.
///
/// # Panics
///
/// When the worker carries no [`ShipDesignSections`]: every spawned and
/// thawed ship root carries them.
fn worker_fee_cr(
    items: &GameItems,
    recipes: &GameRecipes,
    id: &GeneratedBodyId,
    sections: Option<&ShipDesignSections>,
) -> u32 {
    let sections = sections.unwrap_or_else(|| {
        panic!("drive_worker_runs: worker '{id}' of an owned station carries no design sections")
    });
    job_fee_cr(
        &STATION_ECONOMY,
        hull_price_cr(
            items,
            recipes,
            sections
                .0
                .iter()
                .map(|section| section.config.base.id.as_str()),
        ),
    )
}

/// Fit a patrol loop round the live station `home` (`at`) for the live
/// worker `worker` (`id`), a ship put on a patrol or moved with one
/// ([`WorkerRecord::refit_patrol`]), and clear the record's flag.
///
/// The loop is the generator's station patrol, drawn from the worker's id
/// ([`worker_patrol_key`]): waypoints the patrol radius past the
/// station's clearance in its level plane, each clear of every live
/// station and solid body by the ship's clearance and
/// [`CLEARANCE_MARGIN`], and no leg nearer the station than both
/// clearances. It replaces the crew's route, the leash centre that follows
/// the route, and the route its controller authors, so it freezes, saves
/// and thaws with the crew. It checks no cell face: a loop may cross into
/// a neighbouring cell. A station or worker not yet sized waits for a later
/// frame.
fn fit_station_patrol(
    world: &mut World,
    (worker, id): (Entity, &GeneratedBodyId),
    (at, home): (Entity, &GeneratedBodyId),
) {
    let size = |world: &World, entity: Entity| {
        world
            .get::<HullEnvelopeRadius>(entity)
            .map(|radius| Meters::from_engine(radius.0))
    };
    let (Some(station_clearance), Some(clearance), Some(station), Some(from)) = (
        size(world, at),
        size(world, worker),
        world.get::<GlobalTransform>(at).copied(),
        world.get::<GlobalTransform>(worker).copied(),
    ) else {
        return;
    };
    let centre = Meters3::from_engine(station.translation());
    let mut bodies =
        world.query_filtered::<(&GlobalTransform, &HullEnvelopeRadius), With<StationMarker>>();
    let mut solids = world.query::<(&GlobalTransform, &BodyRadius)>();
    let standing: Vec<(Meters3, Meters)> = bodies
        .iter(world)
        .map(|(at, radius)| (at.translation(), radius.0))
        .chain(
            solids
                .iter(world)
                .map(|(at, radius)| (at.translation(), radius.0)),
        )
        .map(|(at, radius)| (Meters3::from_engine(at), Meters::from_engine(radius)))
        .collect();
    let fits = |waypoint: Meters3| {
        standing.iter().all(|&(other, radius)| {
            waypoint.distance(other).get()
                >= radius.get() + clearance.get() + CLEARANCE_MARGIN.get()
        })
    };
    let (patrol, stops) = plan_patrol(
        worker_patrol_key(id),
        centre,
        station.rotation(),
        station_patrol_radius(station_clearance),
        fits,
    );
    let (patrol, stops) = station_patrol_route(
        patrol,
        stops,
        Meters3::from_engine(from.translation()),
        centre,
        Meters(station_clearance.get() + clearance.get()),
    );
    let waypoints: Vec<Vec3> = patrol.iter().map(|point| point.to_engine()).collect();
    if let Some(mut leash) = world.get_mut::<AILeash>(worker) {
        if !waypoints.is_empty() {
            leash.center = waypoints.iter().sum::<Vec3>() / waypoints.len() as f32;
        }
    }
    if let Some(mut controller) = world.get_mut::<SpaceshipController>(worker) {
        if let SpaceshipController::AI(config) = &mut *controller {
            config.patrol.clone_from(&patrol);
            config.patrol_stops.clone_from(&stops);
        }
    }
    world.entity_mut(worker).insert(AIPatrolRoute {
        stops,
        ..AIPatrolRoute::new(waypoints)
    });
    if let Some(record) = world
        .resource_mut::<StationLedgers>()
        .get_mut(home)
        .and_then(|ledger| ledger.workers.get_mut(id))
    {
        record.refit_patrol = false;
    }
    info!(
        "nova_world_base: worker '{id}' flies a patrol of {} waypoint(s) round '{home}'",
        patrol.len()
    );
}

/// The ore-bearing rocks of `rocks`, each with the ore it yields.
fn ore_rocks<'a>(
    rocks: &'a HashMap<&GeneratedBodyId, (Entity, &AsteroidDesignId, Meters3)>,
    nova: Option<&'a nova_gameplay::prelude::ActiveEngineRules>,
) -> impl Iterator<Item = OreRock> + 'a {
    rocks.iter().filter_map(move |(id, &(_, design, at))| {
        let ore = nova?.asteroid_ore(design.as_str())?;
        Some(((*id).clone(), at, ore))
    })
}

/// The timetable a frozen station counts `run` by, from what the window
/// shows: a mining run to its live rock with a full hold of `room_g`, or a
/// patrol shift. `None` for a trade run, timed by its trip, and for a site
/// the window does not hold.
fn own_run(
    items: &GameItems,
    nova: Option<&nova_gameplay::prelude::ActiveEngineRules>,
    run: &WorkerRunType,
    station: &LiveStation,
    rocks: &HashMap<&GeneratedBodyId, (Entity, &AsteroidDesignId, Meters3)>,
    room_g: u32,
) -> Option<AbstractRun> {
    match run {
        WorkerRunType::Mine { site, .. } => {
            let &(_, design, at) = rocks.get(site)?;
            let ore = nova?.asteroid_ore(design.as_str())?;
            let load = room_g / items.design(&ore).mass_g.max(1);
            Some(mine_run(&STATION_ECONOMY, station.at, at, ore, load))
        }
        WorkerRunType::Patrol => Some(patrol_run(&STATION_ECONOMY)),
        WorkerRunType::Trade | WorkerRunType::Idle => None,
    }
}

/// What a worker docked at home hands in, by its run, and whether its next
/// run starts: a miner's ore, a trader's unsold cargo and its whole
/// balance. A trader then loads its next trip ([`plan_trip`] by `keep`, what
/// the station keeps). At a station the player owns (`gate`) the next run
/// starts at [`start_run`]: a trader with no trip pays nothing and leaves
/// empty. `false` keeps the worker docked, without a dwell: the station has
/// no room for all of it, or the balance is short of the next run's fee,
/// which puts the worker on Idle ([`idle_unpaid`]).
fn hand_in(
    commands: &mut Commands,
    items: &GameItems,
    (holds, balances): (&mut Query<&mut ShipInventory>, &mut Query<&mut ShipCredits>),
    (worker, id, assignment, state): (
        Entity,
        &GeneratedBodyId,
        &StationAssignment,
        &mut WorkerRunProgress,
    ),
    (station, gate): (&LiveStation, Option<OwnedGate>),
    (live_stations, admission): (&BTreeMap<&GeneratedBodyId, LiveStation<'_>>, &DockAdmission),
) -> bool {
    let moved = unload(commands, items, holds, worker, station.entity);
    if moved > 0 {
        info!(
            "nova_world_base: worker '{id}' unloads {moved} item(s) into '{}'",
            assignment.station
        );
    }
    if holds.get(worker).is_ok_and(|hold| !hold.is_empty()) {
        if !state.logged_full {
            info!(
                "nova_world_base: worker '{id}' waits docked: '{}' has no room for its hold",
                assignment.station
            );
            state.logged_full = true;
        }
        return false;
    }
    if assignment.run == WorkerRunType::Trade {
        let Ok([mut own, mut home]) = balances.get_many_mut([worker, station.entity]) else {
            panic!(
                "hand_in: trader '{id}' or its station '{}' has no balance",
                assignment.station
            );
        };
        let credits_cr = std::mem::take(&mut own.0);
        if credits_cr > 0 {
            home.0 += credits_cr;
            info!(
                "nova_world_base: trader '{id}' hands {credits_cr} cr to '{}'",
                assignment.station
            );
            commands.trigger(WorkerTraded {
                worker,
                station: station.entity,
                trade: WorkerTradeType::Paid { credits_cr },
            });
        }
        state.sold = false;
    }
    let trip = if assignment.run == WorkerRunType::Trade {
        let room_g = holds.get(worker).map_or(0, |hold| hold.free_g(items));
        let keep = if let Some(gate) = gate.as_ref() {
            Some(TradeKeepType::Listed(&gate.ledger.keep))
        } else {
            station
                .market
                .map(|market| TradeKeepType::Market(&market.target))
        };
        keep.and_then(|keep| {
            plan_trip(
                items,
                holds,
                (station, keep),
                reachable_markets(live_stations, admission, worker, station),
                room_g,
            )
        })
    } else {
        None
    };
    if let Some(gate) = gate {
        if assignment.run == WorkerRunType::Trade && trip.is_none() {
            // No trip starts, so none pays: the trader's next trip starts
            // here like any other.
            if let Some(record) = gate.ledger.workers.get_mut(id) {
                record.due = false;
            }
            return true;
        }
        let run = match &trip {
            Some((market_id, _)) => {
                let market = live_stations
                    .get(market_id)
                    .expect("plan_trip picks one of the live stations");
                let (Some(keeps), Ok(stock)) = (market.market, holds.get(market.entity)) else {
                    unreachable!("plan_trip read the market's target and hold");
                };
                gate.ledger.markets.insert(
                    (*market_id).clone(),
                    MarketMemory {
                        market: keeps.clone(),
                        lawful: market.lawful,
                        stock: stock
                            .stacks()
                            .map(|(item, count)| (item.clone(), count))
                            .collect(),
                    },
                );
                let room_g = holds.get(worker).map_or(0, |hold| hold.capacity_g());
                Some(trade_run(
                    &STATION_ECONOMY,
                    station.at,
                    ((*market_id).clone(), market.at),
                    room_g,
                ))
            }
            None => gate.run,
        };
        let record = gate.ledger.workers.get_mut(id).unwrap_or_else(|| {
            panic!("hand_in: the driver checked that the books name worker '{id}'")
        });
        record.fee_cr = gate.fee_cr;
        if run.is_some() {
            record.run = run;
        }
        let Ok(mut home) = balances.get_mut(station.entity) else {
            panic!("hand_in: station '{}' has no balance", assignment.station);
        };
        match start_run(record, &mut home.0) {
            RunStartType::Started { fee_cr } => info!(
                "nova_world_base: worker '{id}' starts a run for '{}': fee {fee_cr} cr, {} cr \
                 left",
                assignment.station, home.0
            ),
            RunStartType::Short => {
                idle_unpaid(
                    commands,
                    &assignment.station,
                    vec![(id.clone(), record.fee_cr)],
                );
                return false;
            }
        }
    }
    if let Some((market, load)) = trip {
        let Ok([mut from, mut into]) = holds.get_many_mut([station.entity, worker]) else {
            unreachable!("plan_trip read both holds");
        };
        for (item, count) in load {
            from.remove(&item, count);
            into.add(items, &item, count);
            info!(
                "nova_world_base: trader '{id}' loads {count} '{item}' from '{}' for \
                 '{market}'",
                assignment.station
            );
            commands.trigger(WorkerTraded {
                worker,
                station: station.entity,
                trade: WorkerTradeType::Loaded { item, count },
            });
        }
    }
    true
}

/// What an Idle worker of an owned station docked home hands in: every
/// stack the station's hold has room for, and its whole balance. It starts
/// no run and pays no fee.
fn hand_in_idle(
    commands: &mut Commands,
    items: &GameItems,
    (holds, balances): (&mut Query<&mut ShipInventory>, &mut Query<&mut ShipCredits>),
    (worker, id): (Entity, &GeneratedBodyId),
    station: Entity,
) {
    let moved = unload(commands, items, holds, worker, station);
    if moved > 0 {
        info!("nova_world_base: idle worker '{id}' unloads {moved} item(s) at home");
    }
    let Ok([mut own, mut home]) = balances.get_many_mut([worker, station]) else {
        return;
    };
    let credits_cr = std::mem::take(&mut own.0);
    if credits_cr > 0 {
        home.0 = home.0.saturating_add(credits_cr);
        info!("nova_world_base: idle worker '{id}' hands {credits_cr} cr in at home");
        commands.trigger(WorkerTraded {
            worker,
            station,
            trade: WorkerTradeType::Paid { credits_cr },
        });
    }
}

/// The trip a trader with `room_g` of room loads at `home`, which keeps
/// `keep`: the market of `markets` that takes the most units of the
/// station's surplus ([`trade_load`]), first by id on a tie, and the load.
/// `None` when no market takes any.
fn plan_trip<'a>(
    items: &GameItems,
    holds: &Query<&mut ShipInventory>,
    (home, keep): (&LiveStation, TradeKeepType<'_>),
    markets: impl IntoIterator<Item = (&'a GeneratedBodyId, &'a LiveStation<'a>)>,
    room_g: u32,
) -> Option<(&'a GeneratedBodyId, Vec<(ItemDesignId, u32)>)> {
    let home_hold = holds.get(home.entity).ok()?;
    let mut best: Option<(&GeneratedBodyId, Vec<(ItemDesignId, u32)>, u32)> = None;
    for (market_id, market) in markets {
        let (Some(keeps), Ok(market_hold)) = (market.market, holds.get(market.entity)) else {
            continue;
        };
        let load = trade_load(items, (home_hold, keep), (market_hold, keeps), room_g);
        let units: u32 = load.iter().map(|(_, count)| count).sum();
        if units > best.as_ref().map_or(0, |(.., most)| *most) {
            best = Some((market_id, load, units));
        }
    }
    best.map(|(market, load, _)| (market, load))
}

/// The market of `markets` that takes the most units of `cargo`
/// ([`market_demand`]), first by id on a tie; `None` when none takes any.
fn market_for_cargo<'a>(
    holds: &Query<&mut ShipInventory>,
    cargo: &ShipInventory,
    markets: impl IntoIterator<Item = (&'a GeneratedBodyId, &'a LiveStation<'a>)>,
) -> Option<Entity> {
    let mut best: Option<(Entity, u32)> = None;
    for (_, market) in markets {
        let (Some(keeps), Ok(market_hold)) = (market.market, holds.get(market.entity)) else {
            continue;
        };
        let units: u32 = cargo
            .stacks()
            .map(|(item, count)| count.min(market_demand(keeps, item, market_hold.count(item))))
            .sum();
        if units > best.map_or(0, |(_, most)| most) {
            best = Some((market.entity, units));
        }
    }
    best.map(|(market, _)| market)
}

/// Sell each item of `worker`'s hold into `market`'s demand
/// ([`market_demand`]) at the market's price ([`apply_market_orders`]), the
/// price into the worker's balance, and trigger [`WorkerTraded`] per item
/// sold. For a station the player owns (`keep_buy`: the station and what
/// it keeps), then buy its KEEP shortfall ([`keep_shortfall`]) less what
/// the worker still carries, into the worker's hold at the market's ask,
/// paid from the station's balance, and trigger [`WorkerTraded`] per item
/// bought.
///
/// # Panics
///
/// When the market prices by no market, or a root has no hold or no
/// balance: a settled trader and a settled station carry all of them.
fn sell(
    commands: &mut Commands,
    items: &GameItems,
    table: &GamePricingConsts,
    (holds, balances): (&mut Query<&mut ShipInventory>, &mut Query<&mut ShipCredits>),
    (worker, id): (Entity, &GeneratedBodyId),
    market: &LiveStation,
    keep_buy: Option<(Entity, &BTreeMap<ItemDesignId, u32>)>,
) {
    let keeps = market
        .market
        .unwrap_or_else(|| panic!("sell: trader '{id}' docked at a market that prices by none"));
    let Ok([mut own, mut theirs]) = holds.get_many_mut([worker, market.entity]) else {
        panic!("sell: trader '{id}' or its market has no hold");
    };
    let Ok([mut own_cr, mut their_cr]) = balances.get_many_mut([worker, market.entity]) else {
        panic!("sell: trader '{id}' or its market has no balance");
    };
    let intents: Vec<MarketOrder> = own
        .stacks()
        .filter_map(|(item, count)| {
            let quantity = count.min(market_demand(keeps, item, theirs.count(item)));
            (quantity > 0).then(|| MarketOrder {
                item: item.clone(),
                side: ItemTradeType::Sell,
                quantity,
            })
        })
        .collect();
    let lines = apply_market_orders(
        items,
        table,
        &keeps.target,
        market.lawful,
        &intents,
        &mut own,
        &mut own_cr.0,
        &mut theirs,
        &mut their_cr.0,
    );
    for line in lines.into_iter().filter(|line| line.count > 0) {
        info!(
            "nova_world_base: trader '{id}' sells {} '{}' for {} cr",
            line.count, line.item, line.price_cr
        );
        commands.trigger(WorkerTraded {
            worker,
            station: market.entity,
            trade: WorkerTradeType::Sold {
                item: line.item,
                count: line.count,
                price_cr: line.price_cr,
            },
        });
    }
    let Some((home, keep)) = keep_buy else {
        return;
    };
    let buys: Vec<MarketOrder> = {
        let Ok(home_hold) = holds.get(home) else {
            panic!("sell: trader '{id}''s owned station has no hold");
        };
        let carried = holds.get(worker).expect("sell read the trader's hold");
        keep_shortfall(home_hold, keep)
            .into_iter()
            .filter_map(|(item, short)| {
                let quantity = short.saturating_sub(carried.count(&item));
                (quantity > 0).then_some(MarketOrder {
                    item,
                    side: ItemTradeType::Buy,
                    quantity,
                })
            })
            .collect()
    };
    if buys.is_empty() {
        return;
    }
    let Ok([mut own, mut theirs]) = holds.get_many_mut([worker, market.entity]) else {
        panic!("sell: trader '{id}' or its market has no hold");
    };
    let Ok([mut home_cr, mut their_cr]) = balances.get_many_mut([home, market.entity]) else {
        panic!("sell: trader '{id}''s owned station or its market has no balance");
    };
    let lines = apply_market_orders(
        items,
        table,
        &keeps.target,
        market.lawful,
        &buys,
        &mut own,
        &mut home_cr.0,
        &mut theirs,
        &mut their_cr.0,
    );
    for line in lines.into_iter().filter(|line| line.count > 0) {
        info!(
            "nova_world_base: trader '{id}' buys {} '{}' for {} cr of its station's",
            line.count, line.item, line.price_cr
        );
        commands.trigger(WorkerTraded {
            worker,
            station: market.entity,
            trade: WorkerTradeType::Bought {
                item: line.item,
                count: line.count,
                price_cr: line.price_cr,
            },
        });
    }
}

/// Move every stack of `worker`'s hold that `station`'s hold has room for,
/// and trigger [`StationDelivered`] per item moved. Returns how many items
/// moved.
///
/// # Panics
///
/// When either root has no hold: a settled worker and a settled station
/// carry one.
fn unload(
    commands: &mut Commands,
    items: &GameItems,
    holds: &mut Query<&mut ShipInventory>,
    worker: Entity,
    station: Entity,
) -> u32 {
    let Ok([mut from, mut into]) = holds.get_many_mut([worker, station]) else {
        panic!("unload: worker {worker:?} or station {station:?} has no hold");
    };
    let stacks: Vec<_> = from
        .stacks()
        .map(|(item, count)| (item.clone(), count))
        .collect();
    let mut moved = 0;
    for (item, count) in stacks {
        let room = into.free_g(items) / items.design(&item).mass_g.max(1);
        let count = count.min(room);
        if count == 0 {
            continue;
        }
        from.remove(&item, count);
        into.add(items, &item, count);
        moved += count;
        commands.trigger(StationDelivered {
            station,
            worker,
            item,
            count,
        });
    }
    moved
}

/// Release workers before a restored station can open its owner ledger.
/// The market is worker provenance; its cargo and balance never enter the
/// new station's books, even when a worker was temporarily hired.
pub(crate) fn release_refurbished_station_workers(world: &mut World, station: &GeneratedBodyId) {
    use nova_gameplay::prelude::{Allegiance, CivilizationRelations, HireContract};
    let workers: Vec<_> = world
        .query::<(Entity, &StationAssignment, Option<&TraderMarket>)>()
        .iter(world)
        .filter(|(_, job, _)| &job.station == station)
        .map(|(entity, _, market)| (entity, market.map(|market| market.civilization)))
        .collect();
    let now = world
        .get_resource::<WorldClock>()
        .map_or(0.0, |clock| clock.play_seconds);
    for (worker, civilization) in workers {
        let side = civilization.map(|id| {
            let seeded = crate::relation::seeded_relation(&id);
            world
                .get_resource::<CivilizationRelations>()
                .map_or(seeded, |relations| relations.effective(&id, seeded, now))
                .side()
        });
        cancel_ship_order(world, worker);
        let mut hull = world.entity_mut(worker);
        hull.remove::<(
            StationAssignment,
            WorkerRunProgress,
            HireContract,
            PlayerFleetMarker,
            nova_ship::prelude::AIFollow,
        )>();
        if let Some(side) = side {
            hull.insert(side);
        } else if hull.get::<Allegiance>() == Some(&Allegiance::Player) {
            hull.insert(Allegiance::Neutral);
        }
    }
    for mut ship in world.query::<&mut PendingSectorShip>().iter_mut(world) {
        ship.release(station);
    }
    if let Some(mut frozen) = world.get_resource_mut::<FrozenSectors>() {
        frozen.release_station_workers(station);
    }
}

/// Drop the assignment of every live worker of a station on the station's
/// `ondestroyed`: the worker stays in the world as an ordinary generated
/// ship. A ship held back from spawning, live or in a frozen record, is
/// released too, so it spawns as no station's worker. A worker that stands
/// frozen keeps its assignment. A neutralized station stays, and the driver
/// unassigns its workers by its marker.
pub(crate) fn unassign_workers_on_loss(
    event: On<GameEvent>,
    mut commands: Commands,
    workers: Query<(
        Entity,
        &GeneratedBodyId,
        &StationAssignment,
        Option<&ShipHelmOrder>,
    )>,
    mut held: Query<&mut PendingSectorShip>,
    frozen: Option<ResMut<FrozenSectors>>,
) {
    if event.name() != OnDestroyedEvent::name() {
        return;
    }
    let Some(subject) = event_subject(&event) else {
        return;
    };
    // A destroyed body with no generated id, as a scripted station, has no
    // generated worker to hold.
    if let Ok(station) = subject.parse::<GeneratedBodyId>() {
        for mut ship in &mut held {
            ship.release(&station);
        }
        if let Some(mut frozen) = frozen {
            frozen.release_held_workers(&station);
        }
    }
    for (worker, id, assignment, order) in &workers {
        if assignment.station.to_string() != subject {
            continue;
        }
        warn!(
            "nova_world_base: worker '{id}' drops its assignment: '{}' was destroyed",
            assignment.station
        );
        commands.entity(worker).remove::<StationAssignment>();
        if order.is_some_and(|order| run_owns(id, &order.key)) {
            commands.queue(move |world: &mut World| cancel_ship_order(world, worker));
        }
    }
}
