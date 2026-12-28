//! The economy's shared hands: the round of stations, the deal that is read on
//! both sides, the play clock, the civilizations and the job boards.

use std::collections::BTreeMap;

use avian3d::prelude::Position;
use bevy::prelude::*;
use nova_protocol::{
    nova_interface::{
        inventory::prelude::{run_trade, TradeDone, TradeRefusalType},
        jobs::prelude::{run_job_operation, JobOperationType},
    },
    prelude::*,
};
use nova_world::prelude::WorldClock;

use super::{
    super::encounter_range::{body_wearing, park_off, park_player, the_player},
    claim, count, player_at, sh, shell_point, undock,
};

/// How far off a station that has not streamed in yet the player waits for it.
const APPROACH: Vec3 = Vec3::new(3_000.0, 0.0, 0.0);

/// One station the round knows.
#[derive(Clone, Debug)]
pub struct Stop {
    /// Where it stood when it was last live.
    pub at: Meters3,
    /// How often [`tour`] docked at it.
    pub visits: u32,
}

/// Every living trader station known so far, by id: those that were live, and
/// a few far ones.
#[derive(Resource, Default)]
pub struct Round {
    pub stops: BTreeMap<String, Stop>,
    bound: Option<String>,
    /// How many of the [`FAR_LOOKS`] were asked for.
    looks: u32,
}

/// Points around the start the round asks for the nearest station of, and how
/// far out they are: only one station or none is ever live around a ship.
const FAR_LOOKS: u32 = 24;
const FAR_OUT: Meters = Meters(150_000.0);
/// How many stops are enough to stop looking.
const STOPS: usize = 6;

impl Round {
    /// How many stations were docked at least once.
    pub fn visited(&self) -> usize {
        self.stops.values().filter(|stop| stop.visits > 0).count()
    }

    /// How many docks the round made.
    pub fn docks(&self) -> u32 {
        self.stops.values().map(|stop| stop.visits).sum()
    }
}

/// The play clock, in seconds. Zero before a world arms it.
pub fn now(world: &World) -> f64 {
    world
        .get_resource::<WorldClock>()
        .map_or(0.0, |clock| clock.play_seconds)
}

/// Run the game clock at `speed` times real time.
pub fn warp(world: &mut World, speed: f32) {
    world
        .resource_mut::<Time<Virtual>>()
        .set_relative_speed(speed);
}

/// The hull the player is docked with: its root and its id.
pub fn docked_at(world: &World) -> Option<(Entity, String)> {
    let player = the_player(world)?;
    let connection = world.get::<DockedShip>(player)?.connection;
    let connection = world.get::<DockingConnection>(connection)?;
    let partner = if connection.first_ship == player {
        connection.second_ship
    } else {
        connection.first_ship
    };
    let id = world.get::<EntityId>(partner)?.0.clone();
    Some((partner, id))
}

/// The civilization that keeps `station`, if it is a living trader.
pub fn civilization_of(world: &World, station: Entity) -> Option<CivilizationId> {
    world
        .get::<TraderMarket>(station)
        .map(|market| market.civilization)
}

/// Put `civilization` on `relation`, by the request the scenario action makes.
pub fn set_relation(world: &mut World, civilization: CivilizationId, relation: RelationType) {
    let table = world
        .resource::<CivilizationRelations>()
        .relation(&civilization, seeded_relation(&civilization));
    if table == relation && relation_of(world, civilization) != relation {
        // A provocation stands over the table, and only a step clears it.
        world.trigger(SetRelationRequest {
            civilization,
            relation: relation.stepped(if relation == RelationType::Ally {
                -1
            } else {
                1
            }),
        });
        world.flush();
    }
    world.trigger(SetRelationRequest {
        civilization,
        relation,
    });
    world.flush();
}

/// The relation `civilization` acts on now.
pub fn relation_of(world: &World, civilization: CivilizationId) -> RelationType {
    world.resource::<CivilizationRelations>().effective(
        &civilization,
        seeded_relation(&civilization),
        now(world),
    )
}

/// Ask the world for the station nearest to one more point around the origin,
/// the way a rescue call finds one. Asks on while no second stop is known.
fn look_far(world: &mut World) {
    loop {
        let look = {
            let mut round = world.resource_mut::<Round>();
            if round.looks == FAR_LOOKS || round.stops.len() >= STOPS {
                return;
            }
            round.looks += 1;
            round.looks - 1
        };
        let from = shell_point(look, FAR_LOOKS, FAR_OUT);
        let found = find_rescue_station(world, from).expect("the world's stations can be read");
        let mut round = world.resource_mut::<Round>();
        if let Some(found) = found {
            round.stops.entry(found.id.to_string()).or_insert(Stop {
                at: found.spawn,
                visits: 0,
            });
        }
        if round.stops.len() >= 2 {
            return;
        }
    }
}

/// Write every live trader station into the round, and some far ones.
pub fn chart_the_stations(world: &mut World) {
    let live: Vec<(String, Meters3)> = world
        .query_filtered::<(&EntityId, &Position), (With<StationMarker>, With<TraderMarket>)>()
        .iter(world)
        .map(|(id, at)| (id.0.clone(), Meters3::from_engine(at.0)))
        .collect();
    let mut round = world.get_resource_or_init::<Round>();
    for (id, at) in live {
        round
            .stops
            .entry(id)
            .and_modify(|stop| stop.at = at)
            .or_insert(Stop { at, visits: 0 });
    }
    look_far(world);
}

/// The live station called `id`.
pub fn station_called(world: &mut World, id: &str) -> Option<Entity> {
    world
        .query_filtered::<(Entity, &EntityId), With<StationMarker>>()
        .iter(world)
        .find(|(_, worn)| worn.0 == id)
        .map(|(station, _)| station)
}

/// One step toward a dock at the station `id`: let go of another one, wait for
/// it to stream in, make its keeper an ally, dock. True once docked there.
/// Call it a few times a second.
pub fn go_to_station(world: &mut World, id: &str) -> bool {
    if the_player(world).is_none() {
        return false;
    }
    match docked_at(world) {
        Some((_, at)) if at == id => return true,
        Some(_) => {
            undock(world);
            return false;
        }
        None => {}
    }
    let Some(station) = station_called(world, id) else {
        let known = world.get_resource::<Round>().and_then(|round| {
            let stop = round.stops.get(id)?;
            Some(stop.at)
        });
        if let Some(at) = known {
            park_player(
                world,
                Meters3(at.get() + APPROACH),
                Vec3::NEG_X,
                MetersPerSecond(0.0),
            );
        }
        return false;
    };
    if let Some(civilization) = civilization_of(world, station) {
        if relation_of(world, civilization) != RelationType::Ally {
            set_relation(world, civilization, RelationType::Ally);
            return false;
        }
    }
    sh(world, "cheats enable");
    sh(world, &format!("dock @player {id}"));
    false
}

/// One step of the round: toward the station docked least often, the nearest
/// of those first. Gives the station's id on the step that finds the player
/// docked there, and picks the next one on the step after.
pub fn tour(world: &mut World) -> Option<String> {
    chart_the_stations(world);
    let here = docked_at(world).map(|(_, id)| id);
    let own = player_at(world)?;
    let bound = world.resource::<Round>().bound.clone().or_else(|| {
        world
            .resource::<Round>()
            .stops
            .iter()
            .filter(|(id, _)| here.as_ref() != Some(id))
            .min_by(|(_, a), (_, b)| {
                a.visits.cmp(&b.visits).then_with(|| {
                    a.at.distance(own)
                        .get()
                        .total_cmp(&b.at.distance(own).get())
                })
            })
            .map(|(id, _)| id.clone())
    })?;
    world.resource_mut::<Round>().bound = Some(bound.clone());
    if !go_to_station(world, &bound) {
        return None;
    }
    let mut round = world.resource_mut::<Round>();
    round.bound = None;
    if let Some(stop) = round.stops.get_mut(&bound) {
        stop.visits += 1;
    }
    Some(bound)
}

/// What the deals of a run moved, and every one that did not balance.
#[derive(Resource, Default)]
pub struct DealBook {
    /// Units bought and sold, by station.
    pub units: BTreeMap<String, (u32, u32)>,
    /// Units bought and sold, by item.
    pub goods: BTreeMap<ItemDesignId, (u32, u32)>,
    /// Deals that went through.
    pub deals: u32,
    /// Credits the player paid, over every buy.
    pub paid: u64,
    /// Credits the player earned, over every sale.
    pub earned: u64,
    /// Refusals, by the name of their reason.
    pub refused: BTreeMap<String, u32>,
    /// What did not balance, as read.
    pub faults: Vec<String>,
}

/// Both holds and both balances of a deal: own units, own credits, trader
/// units, trader credits.
fn both_sides(world: &World, station: Entity, item: &ItemDesignId) -> Option<[u64; 4]> {
    let player = the_player(world)?;
    let side = |ship: Entity| {
        Some((
            u64::from(world.get::<ShipInventory>(ship)?.count(item)),
            u64::from(world.get::<ShipCredits>(ship)?.0),
        ))
    };
    let (own, own_cr) = side(player)?;
    let (theirs, their_cr) = side(station)?;
    Some([own, own_cr, theirs, their_cr])
}

/// Trade with the docked station and read both sides before and after: the
/// units and the price must leave one side and reach the other, and a refusal
/// must move nothing. The book keeps the result.
pub fn deal(
    world: &mut World,
    trade: ItemTradeType,
    item: &ItemDesignId,
    units: u32,
) -> Option<Result<TradeDone, TradeRefusalType>> {
    let (station, id) = docked_at(world)?;
    let before = both_sides(world, station, item)?;
    let done = run_trade(world, trade, item, units);
    let after = both_sides(world, station, item)?;
    let (moved, paid) = done.as_ref().map_or((0, 0), |done| {
        (u64::from(done.count), u64::from(done.price_cr))
    });
    let [own, own_cr, theirs, their_cr] = before;
    // Added on the side that lost it, so no subtraction can wrap.
    let balanced = match trade {
        ItemTradeType::Buy => {
            after[0] == own + moved
                && after[1] + paid == own_cr
                && after[2] + moved == theirs
                && after[3] == their_cr + paid
        }
        ItemTradeType::Sell => {
            after[0] + moved == own
                && after[1] == own_cr + paid
                && after[2] == theirs + moved
                && after[3] + paid == their_cr
        }
    };
    let mut book = world.get_resource_or_init::<DealBook>();
    if !balanced {
        book.faults.push(format!(
            "{trade:?} {units} {item} at {id}: {before:?} to {after:?}, answered {done:?}"
        ));
    }
    match &done {
        Ok(done) => {
            book.deals += 1;
            let here = book.units.entry(id).or_default();
            let count = done.count;
            match trade {
                ItemTradeType::Buy => here.0 += count,
                ItemTradeType::Sell => here.1 += count,
            }
            match trade {
                ItemTradeType::Buy => book.paid += paid,
                ItemTradeType::Sell => book.earned += paid,
            }
            let good = book.goods.entry(item.clone()).or_default();
            match trade {
                ItemTradeType::Buy => good.0 += count,
                ItemTradeType::Sell => good.1 += count,
            }
        }
        Err(refusal) => {
            *book.refused.entry(refusal_name(refusal)).or_default() += 1;
        }
    }
    Some(done)
}

/// The variant name of `refusal`, without the numbers it carries.
pub fn refusal_name(refusal: &TradeRefusalType) -> String {
    let full = match refusal {
        TradeRefusalType::Trade(inner) => format!("{inner:?}"),
        other => format!("{other:?}"),
    };
    full.split([' ', '(', '{']).next().unwrap_or("").to_string()
}

/// Every deal of the run balanced on both sides.
pub fn the_deals_balance(world: &mut World) -> Result<String, String> {
    let book = world.get_resource_or_init::<DealBook>();
    let refused: u32 = book.refused.values().sum();
    claim(
        book.faults.is_empty() && book.deals > 0,
        format!(
            "{} deals and {refused} refusals, {} out of balance {:?}",
            book.deals,
            book.faults.len(),
            book.faults.first()
        ),
    )
}

/// The docked trader's stacks it deals in, in item order.
pub fn trader_stock(world: &World) -> Vec<(ItemDesignId, u32)> {
    let Some((station, _)) = docked_at(world) else {
        return Vec::new();
    };
    let lawful = world.get::<LawfulStationMarker>(station).is_some();
    let items = world.resource::<GameItems>();
    world
        .get::<ShipInventory>(station)
        .map(|hold| {
            hold.stacks()
                .filter(|(item, _)| market_deals_in(items.design(item), lawful))
                .map(|(item, count)| (item.clone(), count))
                .collect()
        })
        .unwrap_or_default()
}

/// How many more units of `item` the player's hold has room for.
pub fn room_for(world: &World, item: &ItemDesignId) -> u32 {
    let items = world.resource::<GameItems>();
    let free = the_player(world)
        .and_then(|player| world.get::<ShipInventory>(player))
        .map_or(0, |hold| hold.free_g(items));
    free / items.design(item).mass_g.max(1)
}

/// How many of `item` the player's hold carries.
pub fn held(world: &World, item: &ItemDesignId) -> u32 {
    the_player(world)
        .and_then(|player| world.get::<ShipInventory>(player))
        .map_or(0, |hold| hold.count(item))
}

/// The player's balance.
pub fn purse(world: &World) -> u32 {
    the_player(world)
        .and_then(|player| world.get::<ShipCredits>(player))
        .map_or(0, |purse| purse.0)
}

/// The player's stacks, in item order.
pub fn hold_stock(world: &World) -> Vec<(ItemDesignId, u32)> {
    the_player(world)
        .and_then(|player| world.get::<ShipInventory>(player))
        .map(|hold| {
            hold.stacks()
                .map(|(item, count)| (item.clone(), count))
                .collect()
        })
        .unwrap_or_default()
}

/// Put `stock` in the player's hold in place of what it carries, up to what
/// the hold has room for.
pub fn load_the_hold(world: &mut World, stock: &[(&str, u32)]) {
    let items = world.resource::<GameItems>().clone();
    let Some(player) = the_player(world) else {
        return;
    };
    let Some(mut hold) = world.get_mut::<ShipInventory>(player) else {
        return;
    };
    let capacity = hold.capacity_g();
    *hold = ShipInventory::restore(&items, capacity, []);
    for (item, count) in stock {
        let item = ItemDesignId::from(*item);
        let unit = u64::from(items.design(&item).mass_g).max(1);
        let room = u64::from(hold.free_g(&items)) / unit;
        let fits = room.min(u64::from(*count)) as u32;
        if fits > 0 {
            hold.add(&items, &item, fits);
        }
    }
}

/// The living trader stations that stand now.
pub fn live_traders(world: &mut World) -> usize {
    count::<(With<StationMarker>, With<TraderMarket>)>(world)
}

/// Unlock every research node the player lacks, by the shell's cheat.
pub fn know_everything(world: &mut World) {
    sh(world, "cheats enable");
    let missing: Vec<String> = {
        let research = world.resource::<PlayerResearch>();
        world
            .resource::<GameResearchTree>()
            .iter()
            .filter(|node| !research.holds(&node.id))
            .map(|node| node.id.0.clone())
            .collect()
    };
    for node in missing {
        // A node unlocks what it needs too, so most of the later ones are held
        // by now, and a second unlock would raise the ones that repeat.
        let held = world
            .resource::<PlayerResearch>()
            .holds(&ResearchNodeDesignId(node.clone()));
        if !held {
            sh(world, &format!("research unlock {node}"));
        }
    }
}

/// Batches of each recipe that the player asked for and that finished.
#[derive(Resource, Default)]
pub struct Crafted(pub BTreeMap<RecipeDesignId, u32>);

/// Count the player's finished crafts into [`Crafted`].
pub fn watch_the_crafts(app: &mut App) {
    app.init_resource::<Crafted>();
    app.add_systems(
        Update,
        (|mut ends: MessageReader<CraftJobEnded>,
          players: Query<(), With<PlayerSpaceshipMarker>>,
          mut crafted: ResMut<Crafted>| {
            for ended in ends.read().filter(|ended| players.contains(ended.ship)) {
                let CraftJobEndType::Crafted { batches } = ended.end else {
                    continue;
                };
                *crafted.0.entry(ended.recipe.clone()).or_default() += batches;
            }
        })
        .after(CraftJobSystems),
    );
}

/// How many steps the player's craft queue holds.
pub fn crafts_queued(world: &World) -> usize {
    the_player(world)
        .and_then(|player| world.get::<ShipCraftQueue>(player))
        .map_or(0, |queue| queue.steps.len())
}

/// What became of the jobs of a run, by the name of their kind.
#[derive(Resource, Default)]
pub struct JobBook {
    pub taken: BTreeMap<&'static str, u32>,
    pub done: BTreeMap<&'static str, u32>,
    pub paid: BTreeMap<&'static str, u32>,
    /// Dropped by the world: a target or a poster was lost.
    pub lost: BTreeMap<&'static str, u32>,
    /// Dropped by the player.
    pub abandoned: BTreeMap<&'static str, u32>,
    /// Rewards of the paid jobs.
    pub earned: u64,
    /// Offers refreshed for the fee.
    pub refreshed: u32,
    /// Hand-ins that did not move what the job says.
    pub faults: Vec<String>,
}

/// Count the job events of a run into [`JobBook`].
pub fn watch_the_jobs(app: &mut App) {
    app.init_resource::<JobBook>();
    app.add_observer(|event: On<JobAccepted>, mut book: ResMut<JobBook>| {
        *book.taken.entry(event.job.kind.name()).or_default() += 1;
    });
    app.add_observer(|event: On<JobDone>, mut book: ResMut<JobBook>| {
        *book.done.entry(event.job.kind.name()).or_default() += 1;
    });
    app.add_observer(|event: On<JobHandedIn>, mut book: ResMut<JobBook>| {
        *book.paid.entry(event.job.kind.name()).or_default() += 1;
        book.earned += u64::from(event.job.reward.total_cr());
    });
    app.add_observer(|event: On<JobDropped>, mut book: ResMut<JobBook>| {
        let kind = event.job.kind.name();
        let pile = match event.cause {
            JobDropCauseType::Lost => &mut book.lost,
            _ => &mut book.abandoned,
        };
        *pile.entry(kind).or_default() += 1;
    });
}

/// Take one offer of a kind in `kinds` off the docked board. With none
/// posted, pay to refresh an offer, so the next call reads a new one.
pub fn take_a_job(world: &mut World, kinds: &[&str], n: u32) -> Option<Job> {
    let (station, _) = docked_at(world)?;
    let board = world.get::<JobBoard>(station)?.0.clone();
    for job in &board {
        if !kinds.contains(&job.kind.name()) || world.resource::<Jobs>().holds(&job.id) {
            continue;
        }
        if run_job_operation(world, JobOperationType::Accept, &job.id).is_ok() {
            world.flush();
            return Some(job.clone());
        }
    }
    let free: Vec<JobId> = board
        .iter()
        .filter(|job| !world.resource::<Jobs>().holds(&job.id))
        .map(|job| job.id.clone())
        .collect();
    if let Some(id) = super::pick(&free, n, 5) {
        if run_job_operation(world, JobOperationType::Refresh, id).is_ok() {
            world.resource_mut::<JobBook>().refreshed += 1;
        }
    }
    None
}

/// Whether the player's hold and the world have `job` ready to hand in.
pub fn job_is_ready(world: &World, job: &Job) -> bool {
    let hold = the_player(world).and_then(|player| world.get::<ShipInventory>(player));
    world.resource::<Jobs>().is_ready(job, hold)
}

/// Hand `job` in at the docked poster, and read the balance and the hold on
/// both sides of it. True once it is paid.
pub fn hand_in_the_job(world: &mut World, job: &Job) -> bool {
    // Only a procurement takes its goods: a recovery leaves them aboard.
    let wanted = match &job.kind {
        JobType::Delivery { item, count } => Some((item.clone(), *count)),
        _ => None,
    };
    let stack = |world: &World| wanted.as_ref().map_or(0, |(item, _)| held(world, item));
    let (credits, aboard) = (purse(world), stack(world));
    let Ok(done) = run_job_operation(world, JobOperationType::HandIn, &job.id) else {
        return false;
    };
    let paid = i64::from(purse(world)) - i64::from(credits);
    let gone = aboard - stack(world).min(aboard);
    let asked = wanted.as_ref().map_or(0, |(_, count)| *count);
    // The first hand-in of a world adds a bonus on top, now or a frame later.
    let reward = i64::from(job.reward.total_cr());
    let right = paid == reward || paid == reward + 50;
    if !right || gone != asked || i64::from(done.credits_cr) != reward {
        world.resource_mut::<JobBook>().faults.push(format!(
            "{} {}: reward {reward} cr, paid {paid}, answered {}, asked {asked}, took {gone}",
            job.kind.name(),
            job.id,
            done.credits_cr
        ));
    }
    true
}

/// One step of the work `job` asks for. Call it a few times a second until
/// [`job_is_ready`].
pub fn work_on_the_job(world: &mut World, job: &Job) {
    match &job.kind {
        JobType::Delivery { item, count } => {
            let missing = count.saturating_sub(held(world, item));
            if missing > 0 {
                sh(world, "cheats enable");
                sh(world, &format!("give @player {item} {missing}"));
            }
        }
        JobType::Salvage {
            wreck, item, count, ..
        } => {
            let Some(target) = dock_with_the_body(world, wreck) else {
                return;
            };
            let items = world.resource::<GameItems>().clone();
            let stack = world
                .get::<ShipInventory>(target)
                .map_or(0, |hold| hold.count(item))
                .min(*count);
            let Some(player) = the_player(world) else {
                return;
            };
            if stack == 0 {
                return;
            }
            // The Take of the Inventory pane: the move, and the event that
            // reports it.
            if let Some(mut hold) = world.get_mut::<ShipInventory>(target) {
                hold.remove(item, stack);
            }
            if let Some(mut hold) = world.get_mut::<ShipInventory>(player) {
                hold.add(&items, item, stack);
            }
            world.trigger(ItemsTransferred {
                partner: target,
                transfer: ItemTransferType::Take,
                item: item.clone(),
                count: stack,
            });
        }
        JobType::Distress { caller } => {
            dock_with_the_body(world, caller);
        }
        JobType::Supply {
            caller,
            item,
            count,
        } => {
            let missing = count.saturating_sub(held(world, item));
            if missing > 0 {
                sh(world, "cheats enable");
                sh(world, &format!("give @player {item} {missing}"));
            }
            dock_with_the_body(world, caller);
        }
        JobType::Bounty { hull, .. } => {
            undock(world);
            if let Some(hull) = body_wearing(world, hull) {
                disarm(world, hull);
            }
        }
        JobType::Escort { hauler, .. } => {
            undock(world);
            for raider in job.raider_ids() {
                if let Some(raider) = body_wearing(world, &raider) {
                    disarm(world, raider);
                }
            }
            // The hauler leaves once the player is within 1 km of it.
            if let Some(hauler) = body_wearing(world, hauler) {
                park_off(world, hauler, Meters(600.0));
            }
        }
    }
}

/// Dock with the body `id`, letting go of any other hull first. The body once
/// docked with it.
fn dock_with_the_body(world: &mut World, id: &GeneratedBodyId) -> Option<Entity> {
    let target = body_wearing(world, id)?;
    match docked_at(world) {
        Some((partner, _)) if partner == target => return Some(target),
        Some(_) => undock(world),
        None => {
            sh(world, "cheats enable");
            sh(world, &format!("dock @player {id}"));
        }
    }
    None
}

/// Spend the guns, computers and drives of `hull`, as fire does.
pub fn disarm(world: &mut World, hull: Entity) {
    let sections: Vec<(Entity, f32)> = world
        .query_filtered::<(Entity, &Health, &ChildOf), Or<(
            With<TurretSectionMarker>,
            With<TorpedoSectionMarker>,
            With<RailgunSectionMarker>,
            With<ControllerSectionMarker>,
            With<ThrusterSectionMarker>,
        )>>()
        .iter(world)
        .filter(|(_, health, parent)| parent.parent() == hull && health.current > 0.0)
        .map(|(section, health, _)| (section, health.current))
        .collect();
    for (entity, amount) in sections {
        if world.get_entity(entity).is_ok() {
            world.trigger(HealthApplyDamage {
                entity,
                source: None,
                amount,
            });
        }
    }
}

/// Every hand-in moved what its job says.
pub fn the_jobs_balance(world: &mut World) -> Result<String, String> {
    let book = world.resource::<JobBook>();
    let paid: u32 = book.paid.values().sum();
    claim(
        paid > 0 && book.faults.is_empty(),
        format!(
            "{paid} jobs paid {} cr, {} wrong {:?}",
            book.earned,
            book.faults.len(),
            book.faults.first()
        ),
    )
}
