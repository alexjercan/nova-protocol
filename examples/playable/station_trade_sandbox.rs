//! station_trade_sandbox: watch a station's trader load its station's
//! surplus, sell it at a market in reach and bring the price home.
//!
//! Boots the shipped app and starts New Game on a pinned seed as the
//! scavenger, without a save folder: nothing this run does is saved. When
//! the start's window has streamed in, the player lets go of the starting
//! station. A market is a station of the trader's own civilization, and a
//! civilization keeps a second station only at 0.5 advancement, about
//! 1,750 km out on this seed, so the start's window holds no trade: the
//! player jumps to the nearest civilization that keeps two stations
//! ([`two_station_civilizations`]) and waits for its window. The sandbox
//! picks the undocked trader nearest the player
//! whose run is a trade run, at a living station that is not Enemy, and the
//! market nearest that station that trades, stands within [`TRADE_REACH`]
//! of it and keeps an item it still buys ([`market_demand`]). Then the
//! fixture lands, once:
//!
//! - the station's stock of that item is raised to [`SURPLUS_UNITS`] over
//!   what it keeps, so it has a surplus the market takes, and is raised
//!   again when another trader of the station loads it first;
//! - the trader's hold and balance are emptied, and it jumps
//!   [`STANDOFF`] off its station, so the first leg is a short dock;
//! - the player jumps to a vantage point [`VANTAGE_STANDOFF`] off the
//!   station, on the far side, facing the trader.
//!
//! The trader then flies its run with no further help: its Dock order
//! takes it home, the dock loads the surplus the market takes, and after a
//! dwell it leaves on a Dock order to the market, sells there, and flies
//! home to hand the price in. The two long legs are JUMPED: once the trader
//! has undocked onto a leg, it jumps [`STANDOFF`] off that leg's station, so
//! a trip takes minutes, not an hour.
//!
//! What to try:
//!
//! 1. watch the trader dock at its station and load (the label's hold
//!    fills);
//! 2. follow the panel: the sale names the market, the price and the
//!    count, and the hand-in names the credits;
//! 3. shoot at it: a trader under fire turns home.
//!
//! ```text
//! nix develop --command cargo run --example station_trade_sandbox --features debug
//! ```
//!
//! The diagnostics (`F3`, on at start) label the trader with its order, its
//! hold and its balance, and draw a line to its station and to its market.
//! The station labels read their stock of the item and their balance. The
//! panel lists each trade step; detail (`Shift+F3`) lists the assignment.
//!
//! That far out a position is near 190,000 engine units, where one f32
//! step is about 0.016 units, and a DOCK's last close at 0.2 u/s moves
//! 0.003 units a tick: `PositionCarryPlugin` keeps the part each physics
//! step rounds away, or the close never moves the hull. One ship at a time
//! holds a station's turn to dock, from wherever it armed its DOCK. A visitor
//! near the station goes first and the trader waits behind it; a ship farther
//! than [`RIVAL_REACH`] loses its order, or it keeps the turn for the hour its
//! trip takes.
//!
//! Under `NOVA_AUTOPILOT=1` a smoke walk waits for the fixture, the load
//! (it shoots `station-trade-sandbox-loaded.png`), the sale and the
//! hand-in, then asserts each step moved the goods and the credits it names
//! on the station it names, in the frame it happened, and shoots
//! `station-trade-sandbox.png`, all with `NOVA_CAPTURE=1`. Unset, no walk
//! and no deadline run.
//!
//! ```text
//! NOVA_AUTOPILOT=1 NOVA_AUTOPILOT_DEADLINE=1800 \
//!   nix develop --command cargo run --example station_trade_sandbox --features debug
//! ```
//!
//! The deadline is long because the two-station place carries some 25,000
//! colliders, and the walk waits for a trader's real trip there.

#[path = "shared/open_world_stage.rs"]
mod open_world_stage;

use std::collections::HashMap;

use avian3d::prelude::Position;
use bevy::prelude::*;
use clap::Parser;
use diagnostics::{palette, DiagnosticsGizmos, DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};
use open_world_stage::{jump_facing, jump_to, the_player, window_settled};

#[derive(Parser)]
#[command(name = "station_trade_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Watch a station's trader load its station's surplus, sell it at a market in reach \
             and bring the price home",
    long_about = None
)]
struct Cli;

/// The world seed: `station_fleet_sandbox`'s.
const SANDBOX_SEED: u32 = 10;
/// The start role the player spawns as: the scavenger's salvage hauler.
const SANDBOX_ROLE: &str = "base/scavenger";
/// The units the fixture puts over what the station keeps of the item.
const SURPLUS_UNITS: u32 = 20;
/// How far off a station's hull the trader jumps onto each leg.
const STANDOFF: Meters = Meters(800.0);
/// A ship this far off the trader's station loses its order to dock there.
const RIVAL_REACH: Meters = Meters(10_000.0);
/// How far off the station's hull the player watches from.
const VANTAGE_STANDOFF: Meters = Meters(1_200.0);

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    open_world_stage::isolate_the_profile(env!("CARGO_CRATE_NAME"));

    let mut app = nova_protocol::prelude::editor_app(true, None);
    app.add_plugins(open_world_stage::OpenWorldStartPlugin {
        seed: SANDBOX_SEED,
        role: SANDBOX_ROLE.to_string(),
    });
    app.init_resource::<Sandbox>();
    app.init_resource::<LastFrame>();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "watch the trader load, sell at its market and hand the price in",
    ));
    app.add_observer(record_the_trade);
    app.add_systems(First, keep_the_last_frame);
    app.add_systems(
        Update,
        drive_the_sandbox.run_if(in_state(GameStates::Playing)),
    );
    app.add_systems(
        PostUpdate,
        draw_the_trader
            .in_set(DiagnosticsSystems)
            .after(TransformSystems::Propagate)
            .run_if(in_state(GameStates::Playing)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Update, open_world_stage::hold_the_walk_clock);
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.add_plugins(smoke::script());

    app.run()
}

/// Where the sandbox stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PhaseType {
    /// The start's window is streaming in and the start docks the player.
    #[default]
    Streaming,
    /// The player was asked to let go of the starting station.
    Undocking,
    /// The start's window holds no trade: the player jumped beside a pair of
    /// stations in reach of each other, and their window is streaming in.
    Relocating,
    /// The fixture landed: the trader flies its run.
    Watching,
}

/// The trader the sandbox watches.
#[derive(Clone, Debug)]
struct Watched {
    trader: Entity,
    home: Entity,
    /// The market the fixture made the surplus for. The trader picks its
    /// own; this one draws the second line until it has.
    market: Entity,
    /// The item of the surplus.
    item: ItemDesignId,
}

/// One trade step of the watched trader, with what the station it names
/// moved in the frame it happened, against the frame before.
#[derive(Clone, Debug)]
struct SeenTrade {
    frame: u32,
    station: Entity,
    trade: WorkerTradeType,
    /// The station's stock change of the step's item, if the step names one.
    stock_delta: i64,
    /// The station's balance change.
    credits_delta: i64,
}

/// The sandbox's state.
#[derive(Resource, Default, Debug)]
struct Sandbox {
    phase: PhaseType,
    watched: Option<Watched>,
    /// Every trade step of the watched trader, in order.
    trades: Vec<SeenTrade>,
    /// The trader was jumped onto the market leg, and onto the home leg.
    jumped: [bool; 2],
    /// The civilizations left to visit for a trade, the next one last.
    civilizations: Vec<Civilization>,
}

impl Sandbox {
    fn loaded(&self) -> bool {
        self.trades
            .iter()
            .any(|seen| matches!(seen.trade, WorkerTradeType::Loaded { .. }))
    }

    fn sold(&self) -> bool {
        self.trades
            .iter()
            .any(|seen| matches!(seen.trade, WorkerTradeType::Sold { .. }))
    }

    fn paid(&self) -> bool {
        self.trades
            .iter()
            .any(|seen| matches!(seen.trade, WorkerTradeType::Paid { .. }))
    }
}

/// Every station's hold and balance as the last frame left them, and the
/// frame count.
#[derive(Resource, Default)]
struct LastFrame {
    frame: u32,
    stations: HashMap<Entity, (ShipInventory, u32)>,
}

/// Keep every station's hold and balance at the start of the frame.
fn keep_the_last_frame(
    mut last: ResMut<LastFrame>,
    q_stations: Query<(Entity, &ShipInventory, &ShipCredits), With<StationMarker>>,
) {
    last.frame += 1;
    last.stations = q_stations
        .iter()
        .map(|(station, hold, credits)| (station, (hold.clone(), credits.0)))
        .collect();
}

/// Keep each trade step of the watched trader with what its station moved
/// since the frame began.
fn record_the_trade(
    event: On<WorkerTraded>,
    mut sandbox: ResMut<Sandbox>,
    last: Res<LastFrame>,
    q_stations: Query<(&ShipInventory, &ShipCredits)>,
) {
    let ours = sandbox
        .watched
        .as_ref()
        .is_some_and(|watched| watched.trader == event.worker);
    if !ours {
        return;
    }
    let (Ok((hold, credits)), Some((was_hold, was_credits))) = (
        q_stations.get(event.station),
        last.stations.get(&event.station),
    ) else {
        panic!("station trade sandbox: a trade step names a settled station");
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
        frame: last.frame,
        station: event.station,
        trade: event.trade.clone(),
        stock_delta,
        credits_delta: i64::from(credits.0) - i64::from(*was_credits),
    };
    info!("station trade sandbox: {seen:?}");
    sandbox.trades.push(seen);
}

/// Undock the player, pick the trader and land the fixture once, then jump
/// the trader onto each long leg.
fn drive_the_sandbox(world: &mut World) {
    match world.resource::<Sandbox>().phase {
        PhaseType::Streaming => {
            let Some(player) = the_player(world) else {
                return;
            };
            if window_settled(world) && world.get::<DockedShip>(player).is_some() {
                world.trigger(DockingReleaseRequest { entity: player });
                world.resource_mut::<Sandbox>().phase = PhaseType::Undocking;
            }
        }
        PhaseType::Undocking => {
            let Some(player) = the_player(world) else {
                return;
            };
            if world.get::<DockedShip>(player).is_some() {
                return;
            }
            if pick_the_trader(world, player).is_some() {
                land_the_fixture_or_refuse(world, player);
                return;
            }
            let civilizations = two_station_civilizations(world, player);
            world.resource_mut::<Sandbox>().civilizations = civilizations;
            jump_to_the_next_civilization(world, player);
        }
        PhaseType::Relocating => {
            let Some(player) = the_player(world) else {
                return;
            };
            if !window_settled(world) {
                return;
            }
            let mut q_unsettled =
                world.query_filtered::<(), (With<StationMarker>, Without<ShipInventory>)>();
            if q_unsettled.iter(world).next().is_some() {
                return;
            }
            if pick_the_trader(world, player).is_none()
                && !world.resource::<Sandbox>().civilizations.is_empty()
            {
                info!(
                    "station trade sandbox: this window holds no trade: {}",
                    describe_the_stations(world)
                );
                jump_to_the_next_civilization(world, player);
                return;
            }
            land_the_fixture_or_refuse(world, player);
        }
        PhaseType::Watching => jump_onto_the_legs(world),
    }
}

/// Pick the trader and land the fixture, or refuse with what the window
/// holds.
fn land_the_fixture_or_refuse(world: &mut World, player: Entity) {
    let watched = pick_the_trader(world, player).unwrap_or_else(|| {
        panic!(
            "station trade sandbox: the window holds no undocked trader with a market \
                     in reach that still buys; stations: {}",
            describe_the_stations(world)
        )
    });
    land_the_fixture(world, player, &watched);
    let mut sandbox = world.resource_mut::<Sandbox>();
    sandbox.watched = Some(watched);
    sandbox.phase = PhaseType::Watching;
}

/// Civilization lattice steps out from the origin the search reads. The
/// lattice is 240 km, so 12 steps reach 2,880 km: past the ~1,900 km where
/// a civilization first keeps two stations.
const CIVILIZATION_SEARCH_NODES: i32 = 12;
/// Civilizations the sandbox visits before it gives up.
const CIVILIZATION_VISITS: usize = 4;

/// The living civilizations that keep two or more stations, nearest the
/// player first, at most [`CIVILIZATION_VISITS`].
///
/// A civilization keeps one station below 0.5 advancement
/// ([`station_count`]), advancement rises with distance from the origin,
/// and civilizations stand at least 160 km apart, so near the start no
/// station has a market in [`TRADE_REACH`]. A trader only trades between
/// two stations of one far civilization.
fn two_station_civilizations(world: &mut World, player: Entity) -> Vec<Civilization> {
    let at = Meters3::from_engine(world.get::<Position>(player).expect("a player ship").0);
    let field = CivilizationField::new(SANDBOX_SEED);
    let span = -CIVILIZATION_SEARCH_NODES..=CIVILIZATION_SEARCH_NODES;
    let mut civilizations: Vec<Civilization> = span
        .clone()
        .flat_map(|x| {
            let span = span.clone();
            span.clone()
                .flat_map(move |y| span.clone().map(move |z| [x, y, z]))
        })
        .map(|node| field.civilization(node))
        .filter(|civilization| {
            civilization.status == CivilizationStatusType::Living
                && station_count(civilization) >= 2
        })
        .collect();
    civilizations.sort_by(|a, b| {
        a.centroid
            .distance(at)
            .get()
            .total_cmp(&b.centroid.distance(at).get())
            .then_with(|| a.id.node.cmp(&b.id.node))
    });
    civilizations.truncate(CIVILIZATION_VISITS);
    // Nearest last: the visits pop from the back.
    civilizations.reverse();
    civilizations
}

/// Jump the player to the centroid of the next civilization to visit, whose
/// stations stand at the cluster nodes nearest it, inside the window that
/// streams in round it.
fn jump_to_the_next_civilization(world: &mut World, player: Entity) {
    let Some(civilization) = world.resource_mut::<Sandbox>().civilizations.pop() else {
        land_the_fixture_or_refuse(world, player);
        return;
    };
    let at = Meters3::from_engine(world.get::<Position>(player).expect("a player ship").0);
    info!(
        "station trade sandbox: no trade in this window; the player jumps {:.0} km to \
         civilization {:?} (advancement {:.2}, {} stations)",
        civilization.centroid.distance(at).get() / 1_000.0,
        civilization.id.node,
        civilization.advancement,
        station_count(&civilization)
    );
    jump_to(world, player, civilization.centroid);
    world.resource_mut::<Sandbox>().phase = PhaseType::Relocating;
}

/// Each station of the window with what the pick reads of it, for the
/// refusal.
fn describe_the_stations(world: &mut World) -> String {
    let mut q_stations = world.query_filtered::<(
        &GeneratedBodyId,
        &Position,
        Option<&Allegiance>,
        Has<DerelictShipMarker>,
        Has<ShipInventory>,
        Has<TraderMarket>,
    ), With<StationMarker>>();
    let mut q_workers = world.query::<&StationAssignment>();
    let workers: Vec<(GeneratedBodyId, WorkerRunType)> = q_workers
        .iter(world)
        .map(|assignment| (assignment.station.clone(), assignment.run.clone()))
        .collect();
    q_stations
        .iter(world)
        .map(|(id, position, side, derelict, settled, market)| {
            let traders = workers
                .iter()
                .filter(|(station, run)| station == id && *run == WorkerRunType::Trade)
                .count();
            format!(
                "'{id}' at {:?} side {side:?} derelict {derelict} settled {settled} market \
                 {market} traders {traders}",
                Meters3::from_engine(position.0)
            )
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// A station as the pick reads it.
struct Candidate {
    entity: Entity,
    id: GeneratedBodyId,
    at: Vec3,
}

/// The undocked trader nearest `player` on a trade run at a living,
/// settled station that is not Enemy, the market nearest its station, and
/// the item of the market's demand with the most units.
fn pick_the_trader(world: &mut World, player: Entity) -> Option<Watched> {
    let at = world.get::<Position>(player)?.0;
    let mut q_stations = world.query_filtered::<(
        Entity,
        &GeneratedBodyId,
        &Position,
        Option<&Allegiance>,
        Has<DerelictShipMarker>,
        Has<ShipInventory>,
        Has<TraderMarket>,
    ), With<StationMarker>>();
    let stations: Vec<Candidate> = q_stations
        .iter(world)
        .filter(|(.., side, derelict, settled, market)| {
            *settled && *market && !derelict && *side != Some(&Allegiance::Enemy)
        })
        .map(|(entity, id, position, ..)| Candidate {
            entity,
            id: id.clone(),
            at: position.0,
        })
        .collect();
    let mut q_traders = world.query_filtered::<(
        Entity,
        &GeneratedBodyId,
        &StationAssignment,
        &Position,
    ), (With<AISpaceshipMarker>, Without<DockedShip>)>();
    let mut traders: Vec<(f32, GeneratedBodyId, Entity, Entity)> = q_traders
        .iter(world)
        .filter(|(.., assignment, _)| assignment.run == WorkerRunType::Trade)
        .filter_map(|(trader, id, assignment, position)| {
            let home = stations
                .iter()
                .find(|station| station.id == assignment.station)?;
            Some((position.0.distance(at), id.clone(), trader, home.entity))
        })
        .collect();
    traders.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    for (_, id, trader, home) in traders {
        let home_at = stations.iter().find(|s| s.entity == home)?.at;
        let mut markets: Vec<&Candidate> = stations
            .iter()
            .filter(|market| {
                market.entity != home
                    && Meters::from_engine(market.at.distance(home_at)).get() <= TRADE_REACH.get()
            })
            .collect();
        markets.sort_by(|a, b| {
            a.at.distance(home_at)
                .total_cmp(&b.at.distance(home_at))
                .then_with(|| a.id.cmp(&b.id))
        });
        for market in markets {
            let keeps = world.get::<TraderMarket>(market.entity)?;
            let stock = world.get::<ShipInventory>(market.entity)?;
            let wanted = keeps
                .target
                .keys()
                .map(|item| (market_demand(keeps, item, stock.count(item)), item.clone()))
                .filter(|(demand, _)| *demand > 0)
                .max_by(|a, b| a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)));
            if let Some((demand, item)) = wanted {
                info!(
                    "station trade sandbox: watching trader '{id}' ({trader:?}); its market \
                     '{}' buys {demand} more '{item}'",
                    market.id
                );
                return Some(Watched {
                    trader,
                    home,
                    market: market.entity,
                    item,
                });
            }
        }
    }
    None
}

/// Raise the station's stock of the item over its target, empty the
/// trader, jump it off its station, and jump the player to the vantage.
fn land_the_fixture(world: &mut World, player: Entity, watched: &Watched) {
    let (stocked, keeps) = keep_the_surplus(world, watched);

    let mut cargo = world
        .get_mut::<ShipInventory>(watched.trader)
        .expect("station trade sandbox: a trader has a hold");
    let held: Vec<(ItemDesignId, u32)> = cargo
        .stacks()
        .map(|(item, count)| (item.clone(), count))
        .collect();
    for (item, count) in held {
        cargo.remove(&item, count);
    }
    world
        .get_mut::<ShipCredits>(watched.trader)
        .expect("station trade sandbox: a trader has a balance")
        .0 = 0;

    let home_at = world
        .get::<Position>(watched.home)
        .expect("a station stands")
        .0;
    let trader_at = world
        .get::<Position>(watched.trader)
        .expect("a trader stands")
        .0;
    let side = (trader_at - home_at).normalize_or(Vec3::X);
    jump_to(
        world,
        watched.trader,
        Meters3::from_engine(home_at + side * reach_off(world, watched.home, STANDOFF)),
    );
    let vantage = home_at - side * reach_off(world, watched.home, VANTAGE_STANDOFF);
    jump_facing(world, player, Meters3::from_engine(vantage), side);
    info!(
        "station trade sandbox: fixture: the station holds {stocked} '{}', keeping {keeps}; the \
         trader is emptied and jumped {:.0} m off it",
        watched.item,
        STANDOFF.get()
    );
}

/// Raise the station's stock of the item to [`SURPLUS_UNITS`] over what it
/// keeps, if it holds less. The stock it holds then, and what it keeps.
fn keep_the_surplus(world: &mut World, watched: &Watched) -> (u32, u32) {
    let items = world.resource::<GameItems>().clone();
    let keeps = world
        .get::<TraderMarket>(watched.home)
        .and_then(|market| market.target.get(&watched.item).copied())
        .unwrap_or(0);
    let mut hold = world
        .get_mut::<ShipInventory>(watched.home)
        .expect("station trade sandbox: the station is settled");
    let wanted = keeps + SURPLUS_UNITS;
    let held = hold.count(&watched.item);
    if held < wanted {
        hold.add(&items, &watched.item, wanted - held);
    }
    (hold.count(&watched.item), keeps)
}

/// How far from `station`'s root a body stands `standoff` off its hull,
/// engine units.
fn reach_off(world: &World, station: Entity, standoff: Meters) -> f32 {
    world.get::<HullRadius>(station).map_or(0.0, |arm| **arm) + standoff.to_engine()
}

/// Take the order of every ship but `trader` that flies to dock at `station`
/// from beyond [`RIVAL_REACH`].
fn clear_the_far_rivals(world: &mut World, trader: Entity, station: Entity) {
    let Some(to) = world.get::<Position>(station).map(|at| at.0) else {
        return;
    };
    let rivals: Vec<Entity> = world
        .query::<(Entity, &ShipHelmOrder, &Position)>()
        .iter(world)
        .filter(|(ship, order, at)| {
            *ship != trader
                && matches!(order.directive, ShipOrderDirective::Dock { station: to } if to == station)
                && at.0.distance(to) > RIVAL_REACH.to_engine()
        })
        .map(|(ship, ..)| ship)
        .collect();
    for ship in rivals {
        debug!("station trade sandbox: {ship:?} is far from {station:?} and gives up its turn");
        cancel_ship_order(world, ship);
    }
}

/// Once the undocked trader holds a Dock order onto a long leg, jump it
/// [`STANDOFF`] off that leg's station, on the side it comes from.
fn jump_onto_the_legs(world: &mut World) {
    let sandbox = world.resource::<Sandbox>();
    let Some(watched) = sandbox.watched.clone() else {
        return;
    };
    let (loaded, sold, jumped) = (sandbox.loaded(), sandbox.sold(), sandbox.jumped);
    // Another trader of the station can dock first and take the surplus.
    if !loaded {
        keep_the_surplus(world, &watched);
    }
    if world.get::<DockedShip>(watched.trader).is_some() {
        return;
    }
    let Some(ShipOrderDirective::Dock { station }) = world
        .get::<ShipHelmOrder>(watched.trader)
        .map(|order| order.directive.clone())
    else {
        return;
    };
    clear_the_far_rivals(world, watched.trader, station);
    let leg = match (loaded, sold) {
        (true, false) if station != watched.home && !jumped[0] => 0,
        (true, true) if station == watched.home && !jumped[1] => 1,
        _ => return,
    };
    let (Some(from), Some(to)) = (
        world.get::<Position>(watched.trader).map(|at| at.0),
        world.get::<Position>(station).map(|at| at.0),
    ) else {
        return;
    };
    let side = (from - to).normalize_or(Vec3::X);
    jump_to(
        world,
        watched.trader,
        Meters3::from_engine(to + side * reach_off(world, station, STANDOFF)),
    );
    let mut sandbox = world.resource_mut::<Sandbox>();
    sandbox.jumped[leg] = true;
    if leg == 0 {
        if let Some(watched) = sandbox.watched.as_mut() {
            watched.market = station;
        }
    }
    info!(
        "station trade sandbox: the trader jumps {:.0} m off {station:?} onto the {} leg",
        STANDOFF.get(),
        if leg == 0 { "market" } else { "home" }
    );
}

/// The trader labelled with its order, hold and balance, lines to its
/// station and its market, and both stations labelled with their stock of
/// the item and their balance.
#[expect(
    clippy::type_complexity,
    reason = "one panel reading the trader, its order and both stations"
)]
fn draw_the_trader(
    mut gizmos: Gizmos<DiagnosticsGizmos>,
    mut panel: ResMut<DiagnosticsPanel>,
    sandbox: Res<Sandbox>,
    q_ships: Query<(
        &GlobalTransform,
        Option<&ShipInventory>,
        Option<&ShipCredits>,
        Option<&ShipHelmOrder>,
        Option<&StationAssignment>,
        Option<&Name>,
    )>,
) {
    let Some(watched) = sandbox.watched.as_ref() else {
        panel.line(format!("setup: {:?}", sandbox.phase));
        return;
    };
    let Ok((trader_at, hold, credits, order, assignment, _)) = q_ships.get(watched.trader) else {
        panel.line("the trader is gone from the window");
        return;
    };
    let trader_at = trader_at.translation();
    let aboard: u32 = hold.map_or(0, |hold| hold.stacks().map(|(_, count)| count).sum());
    let leg = order.map_or_else(|| "no order".to_string(), |order| order.key.clone());
    panel.label_tinted(
        trader_at,
        format!(
            "TRADER {leg}\nhold {aboard}   {} cr",
            credits.map_or(0, |credits| credits.0)
        ),
        palette::OK,
    );
    for (station, color) in [
        (watched.home, palette::MUTED),
        (watched.market, palette::PUSH),
    ] {
        let Ok((at, hold, credits, .., name)) = q_ships.get(station) else {
            continue;
        };
        gizmos.line(trader_at, at.translation(), color);
        panel.label_tinted(
            at.translation(),
            format!(
                "{}\n{} {}   {} cr",
                name.map_or("station", Name::as_str),
                watched.item,
                hold.map_or(0, |hold| hold.count(&watched.item)),
                credits.map_or(0, |credits| credits.0)
            ),
            palette::TARGET,
        );
    }
    panel.line(format!("trade steps: {}", sandbox.trades.len()));
    for seen in &sandbox.trades {
        let step = match &seen.trade {
            WorkerTradeType::Loaded { item, count } => format!("loaded {count} {item}"),
            WorkerTradeType::Sold {
                item,
                count,
                price_cr,
            } => format!("sold {count} {item} for {price_cr} cr"),
            WorkerTradeType::Bought {
                item,
                count,
                price_cr,
            } => format!("bought {count} {item} for {price_cr} cr"),
            WorkerTradeType::Paid { credits_cr } => format!("paid {credits_cr} cr home"),
        };
        panel.line(step);
    }
    if let Some(assignment) = assignment {
        panel.detail(format!(
            "assignment: works for {}, run {:?}",
            assignment.station, assignment.run
        ));
    }
    panel.hint("F3", "this overlay");
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{
        shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS,
    };

    use super::*;

    /// Seconds the world gets to start, stream and land the fixture on a
    /// software GPU.
    const SETUP_SECS: f32 = 600.0;
    /// Seconds each leg gets: a dock from [`STANDOFF`] and a dwell, after
    /// any visitor that holds the station's turn. On lavapipe the world runs
    /// at about 0.2 of real time, and a visitor armed 594 u out closes at
    /// 2 u/s: the 2,400 s that once stood here ran out with the trader
    /// still queued behind one.
    const LEG_SECS: f32 = 6_000.0;
    /// Frames the scene gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 3;
    /// The frame of the trader loaded at home.
    const LOADED_SHOT: &str = "station-trade-sandbox-loaded.png";
    /// The frame after the hand-in.
    const SHOT: &str = "station-trade-sandbox.png";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn sandbox(world: &World) -> Option<&Sandbox> {
        world.get_resource::<Sandbox>()
    }

    /// Each step moved what it names on the station it names, in its
    /// frame: a load took the count off the home station's stock, a sale
    /// put it on the market's and took the price off its balance, the
    /// hand-in put the sale's price on the home station's balance.
    fn assert_the_trip(world: &mut World) {
        let sandbox = world.resource::<Sandbox>();
        let watched = sandbox
            .watched
            .clone()
            .expect("station trade sandbox: the fixture landed");
        let (mut loaded, mut sold, mut earned, mut paid) = (0, 0, 0, 0);
        for seen in &sandbox.trades {
            match &seen.trade {
                WorkerTradeType::Loaded { count, .. } => {
                    assert_eq!(seen.station, watched.home, "a load is at home: {seen:?}");
                    assert_eq!(
                        seen.stock_delta,
                        -i64::from(*count),
                        "a load takes its count off the station's stock: {seen:?}"
                    );
                    loaded += count;
                }
                WorkerTradeType::Sold {
                    count, price_cr, ..
                } => {
                    assert_ne!(
                        seen.station, watched.home,
                        "a sale is at a market: {seen:?}"
                    );
                    assert_eq!(
                        seen.stock_delta,
                        i64::from(*count),
                        "a sale puts its count on the market's stock: {seen:?}"
                    );
                    sold += count;
                    earned += price_cr;
                }
                WorkerTradeType::Bought { .. } => {
                    panic!("a living station's trader buys nothing: {seen:?}")
                }
                WorkerTradeType::Paid { credits_cr } => {
                    assert_eq!(seen.station, watched.home, "a hand-in is at home: {seen:?}");
                    assert_eq!(
                        seen.credits_delta,
                        i64::from(*credits_cr),
                        "a hand-in puts its credits on the station's balance: {seen:?}"
                    );
                    paid += credits_cr;
                }
            }
        }
        // Sales in one frame at one market share one balance change.
        let mut market_frames: HashMap<(u32, Entity), (i64, i64)> = HashMap::new();
        for seen in &sandbox.trades {
            if let WorkerTradeType::Sold { price_cr, .. } = seen.trade {
                let entry = market_frames
                    .entry((seen.frame, seen.station))
                    .or_insert((0, seen.credits_delta));
                entry.0 += i64::from(price_cr);
            }
        }
        for ((frame, market), (prices, delta)) in market_frames {
            assert_eq!(
                delta, -prices,
                "the market {market:?} paid its sales' prices in frame {frame}"
            );
        }
        assert!(
            loaded > 0 && sold == loaded && earned > 0 && paid == earned,
            "station trade sandbox: one trip loads, sells it all and hands the price in: loaded \
             {loaded}, sold {sold} for {earned} cr, paid {paid} cr"
        );
        info!(
            "station trade sandbox: PASS the trader loaded {loaded} at home, sold {sold} at its \
             market for {earned} cr and handed {paid} cr in"
        );
    }

    /// The smoke walk: the fixture, the load and its shot, the sale, the
    /// hand-in and the check, the last shot.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let diagnose = |world: &World| format!("{:?}", world.get_resource::<Sandbox>());
        AutopilotPlugin::<GameStates>::new()
            .step("station trade sandbox: land the fixture")
            .until(when(|world| {
                sandbox(world).is_some_and(|sandbox| sandbox.phase == PhaseType::Watching)
            }))
            .diagnose(diagnose)
            .deadline(SETUP_SECS)
            .add()
            .step("station trade sandbox: the trader docks home and loads")
            .until(when(|world| sandbox(world).is_some_and(Sandbox::loaded)))
            .diagnose(diagnose)
            .deadline(LEG_SECS)
            .add()
            .step("station trade sandbox: settle the load")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station trade sandbox: shoot the trader loaded")
            .on_enter(|world: &mut World| shoot(world, LOADED_SHOT))
            .until(shot_written(LOADED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("station trade sandbox: the trader sells at its market")
            .until(when(|world| sandbox(world).is_some_and(Sandbox::sold)))
            .diagnose(diagnose)
            .deadline(LEG_SECS)
            .add()
            .step("station trade sandbox: the trader hands the price in")
            .until(when(|world| sandbox(world).is_some_and(Sandbox::paid)))
            .diagnose(diagnose)
            .deadline(LEG_SECS)
            .add()
            .step("station trade sandbox: check the trip")
            .on_enter(assert_the_trip)
            .add()
            .step("station trade sandbox: shoot the overlay")
            .on_enter(|world: &mut World| shoot(world, SHOT))
            .until(shot_written(SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}
