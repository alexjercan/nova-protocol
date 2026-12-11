//! The open world's generated ships: which civilization and role each hull a
//! cluster plans belongs to, the design [`generate_ship`] or
//! [`generate_wreck`] lays out for it, and the pose it stands at.
//!
//! PURE. Every draw comes from a stream keyed by the world seed, the
//! cluster's lattice node and the hull's planned slot, before any cell checks
//! where the hull fits. So a ship is the same ship from every cell and in any
//! visit order, and a hull a cell skips leaves a gap in the ids without
//! moving any other ship.
//!
//! A cluster draws one primary civilization from those in reach of its
//! anchor, weighted by their outward-biased selection weight. Its first hull
//! is the primary's; each later hull has a [`SECONDARY_CIVILIZATION_CHANCE`]
//! of belonging to another civilization in reach of the hull, weighted by its
//! influence there, and stays the primary's when no other is in reach. A
//! station's worker ([`HullLineageType::Station`]) is its station's
//! civilization's instead, so it flies its station's colours. The
//! civilization's role weights at the cluster's environment pick the role,
//! among the roles its advancement can build; a worker's type fixes its role
//! instead ([`HullRoleType::Worker`]), and a miner's hull carries mining beams
//! out of its bow. A living civilization's hull is
//! an intact ship, level in its local frame with the cluster's seeded yaw; an
//! extinct one's is a wreck at a seeded 3D orientation.
//!
//! Every ship starts with goods and credits, each drawn from its own stream
//! keyed like the ship and scaled by its civilization's advancement. Its hold
//! carries [`ship_stock`]: a role's item mix toward a seeded share of the
//! hold its hull sections give, a wreck's toward half that share of what its
//! remaining hull holds, drawn apart from the intact ship's. Its balance
//! rises with advancement whatever its role or hold; a wreck keeps a seeded
//! share of an intact balance, at least one credit. A station's miner and
//! trader start with neither: what they carry is their station's. What was
//! taken stays taken for the session: a retired cell freezes its ships'
//! holds and balances as they were.
//!
//! FAIL LOUD. A layout or wreck that fails for the selected civilization and
//! role fails the sector; only a cell's spatial checks may skip a planned
//! hull.
//!
//! Every chance here is provisional until generated ships are reviewed in
//! travel.

use std::collections::BTreeSet;

use bevy::prelude::{Quat, Vec3};
use nova_events::prelude::{GeneratedBodyId, Meters, Meters3, MetersPerSecond3};
use nova_gameplay::prelude::{
    Allegiance, CivilizationId, ClusterType, Fnv32, GameItems, GameTradeProfiles, ItemCategoryType,
    ItemDesign, ItemDesignId, ItemRoleType, SeedStream, ShipInventoryStock, ShipRoleType,
    ShipSizeType, StationAssignment, StationWorkerType, TradeProfileDesignId, TraderMarket,
};
use nova_scenario::prelude::{
    AIControllerConfig, ShipDesign, ShipDesignSource, SpaceshipConfig, SpaceshipController,
    HULL_SECTION_CARGO_G,
};
use nova_ship::prelude::{SectionKind, ShipCapabilities};
use nova_world::prelude::*;

use crate::{
    civilizations::{Civilization, CivilizationField, CivilizationStatusType},
    clusters::pick,
    environment::Environment,
    ship_layout::{
        generate_ship, generate_wreck, ShipLayoutRequest, ShipMiningType, ShipSpareDriveType,
    },
    ship_parts::{ShipPartFamilyType, ShipPartSnapshot},
};

/// The chance that a cluster's hull after its first belongs to another
/// civilization in reach rather than the cluster's primary.
const SECONDARY_CIVILIZATION_CHANCE: f32 = 0.1;

/// How far each waypoint of a generated patrol loop stands from its ship.
pub(crate) const PATROL_RADIUS: Meters = Meters(1_500.0);

/// How many waypoints a generated patrol loop tries, evenly around its ship.
const PATROL_WAYPOINTS: usize = 4;

/// The fewest waypoints that make a loop. A ship with fewer that fit holds
/// its spawn point.
const PATROL_WAYPOINTS_MIN: usize = 2;

/// The shortest and longest seeded hold at a waypoint, in seconds.
const PATROL_STOP: (f32, f32) = (30.0, 60.0);

/// How far a generated crew chases from its patrol centre.
const CREW_LEASH: Meters = Meters(5_000.0);

/// Seconds a generated crew holds fire after it spawns, whatever its side,
/// so a cell that streams in around the player does not open fire on the
/// spawn frame. Every side, because the planner reads the seed alone: a
/// civilization the player turned Enemy spawns on the seed's side and the
/// world layer flips it the same frame, so an Enemy-only grace would skip
/// it. A Neutral or Ally crew provoked inside the window answers once it
/// passes.
const ENGAGE_DELAY: f32 = 8.0;

/// The share of its hold an intact ship's stock aims for, as a `(least,
/// most)` band at advancement 0 and at advancement 1, interpolated linearly
/// between. A target, not a fill: item masses round it down.
const STOCK_SHARE: [(f32, f32); 2] = [(0.05, 0.15), (0.20, 0.40)];

/// What a wreck's stock share is of an intact ship's band.
const WRECK_STOCK_SCALE: f32 = 0.5;

/// The most distinct items one hold draws.
const STOCK_STACKS: usize = 3;

/// The chance an intact scavenger's hold also carries one unit of a
/// contraband item. Provisional, like the mixes: half the scavengers a
/// player boards or trades with carry it.
const SCAVENGER_CONTRABAND_CHANCE: f32 = 0.5;

/// An intact ship's credit balance, as a `(least, most)` band at advancement
/// 0 and at advancement 1, interpolated linearly between.
const CREDITS: [(f32, f32); 2] = [(50.0, 200.0), (500.0, 2_000.0)];

/// The share of an intact balance a wreck keeps, as a `(least, most)` band.
const WRECK_CREDIT_SHARE: (f32, f32) = (0.10, 0.25);

/// One hull a cluster planned, as a cell that owns it hands it over.
#[derive(Clone, Copy, Debug)]
pub struct HullSlot<'a> {
    /// The ship id the cell gives it.
    pub id: &'a str,
    /// The cluster's lattice node.
    pub node: [i32; 3],
    /// The cluster's type, which an intact ship's market prices by.
    pub cluster: ClusterType,
    /// The hull's planned slot in its cluster.
    pub slot: usize,
    /// The cluster's anchor.
    pub anchor: Meters3,
    /// The environment at the cluster's drawn anchor.
    pub environment: Environment,
    /// The centres of the cluster's planetoids.
    pub planetoids: &'a [Meters3],
    /// Where the hull's root stands.
    pub position: Meters3,
    /// Its seeded yaw, in radians.
    pub yaw: f32,
    /// Which civilization builds it.
    pub lineage: HullLineageType,
    /// How its role is chosen.
    pub role: HullRoleType,
}

/// How a hull's role is chosen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HullRoleType {
    /// The civilization's role weights at the cluster's environment pick it,
    /// among the roles its advancement can build.
    Drawn,
    /// A station worker's: [`StationWorkerType::role`]. A miner's hull also
    /// carries [`ShipMiningType::Required`] beams. The caller checks that the
    /// civilization can build it ([`worker_buildable`]).
    Worker(StationWorkerType),
}

/// Whether `civilization` can build the hull a station `worker` flies: its
/// advancement builds the worker's role, and a miner's hull has a mining beam
/// to carry.
pub fn worker_buildable(
    parts: &ShipPartSnapshot,
    civilization: &Civilization,
    worker: StationWorkerType,
) -> bool {
    let role = worker.role();
    parts
        .eligible_roles(civilization.id, civilization.advancement)
        .contains(&role)
        && (worker != StationWorkerType::Miner
            || !parts
                .eligible(
                    civilization.id,
                    role,
                    ShipPartFamilyType::Mining,
                    civilization.advancement,
                )
                .is_empty())
}

/// Which civilization builds a hull.
#[derive(Clone, Copy, Debug)]
pub enum HullLineageType {
    /// The cluster's primary civilization. A later slot whose draw, in
    /// `[0, 1)`, falls under [`SECONDARY_CIVILIZATION_CHANCE`] belongs to
    /// another civilization in reach of the hull.
    Cluster(f32),
    /// The civilization of the living station the hull works for.
    Station(Civilization),
}

/// One generated ship a cell owns, laid out before the cell checks where it
/// fits.
#[derive(Clone, Debug)]
pub struct PlannedShip {
    /// Its full orientation.
    pub rotation: Quat,
    /// The radius around its root that holds the hull.
    pub clearance: Meters,
    /// Whether it is intact or a derelict.
    pub condition: SectorShipConditionType,
    /// The civilization that built it.
    pub civilization: CivilizationId,
    /// The role it was laid out for. A wreck keeps the role it was built for.
    pub role: ShipRoleType,
    /// The ship as the spawn builds it: the generated design inline, the
    /// stock of [`ship_stock`], the balance, and the crew. An intact ship is
    /// flown by an AI on its civilization's side with no patrol until the
    /// cell gives it one with `plan_patrol` after it places every body, and
    /// every crew waits [`ENGAGE_DELAY`] before it first engages. A
    /// derelict is flown by nobody, Neutral and lootable. At rest: the cell
    /// sets the initial motion once it knows the wells around it.
    pub spawn: SpaceshipConfig,
    /// What an intact ship prices its trades by, from [`trader_market`];
    /// `None` on a derelict.
    pub market: Option<TraderMarket>,
    /// The station a worker works for and its run; `None` on every hull that
    /// is no station's worker. The cell sets it once it knows which rocks it
    /// placed.
    pub assignment: Option<StationAssignment>,
}

/// Lay out the ship `hull` stands for.
///
/// # Errors
///
/// Whatever [`CivilizationField::in_reach`] refuses at the anchor or the
/// hull; [`SectorFault::Generation`] on `role` when the civilization's
/// advancement builds no role, on `layout` with the failed request when the
/// layout fails, on `frame` when an intact hull stands at its planetoid's
/// centre, where it has no outward direction to stand level on, and on
/// `stock` when its hold cannot fit one unit of its role's lightest item.
pub fn plan_ship(
    parts: &ShipPartSnapshot,
    items: &GameItems,
    civilizations: &CivilizationField,
    seed: u32,
    hull: HullSlot<'_>,
) -> Result<PlannedShip, SectorFault> {
    let refuse = |field: &'static str, value: String| SectorFault::Generation {
        id: hull.id.to_string(),
        field,
        value,
    };
    let key = |aspect: &[u8]| ship_key(seed, aspect, hull.node, hull.slot);
    let mut stream = SeedStream::new(key(b"sector_ship"));
    // A fixed number of draws, in a fixed order, whatever they decide.
    let civilization_draw = stream.unit();
    let role_draw = stream.unit();
    let turn = [stream.unit(), stream.unit(), stream.unit()];

    let civilization = match hull.lineage {
        HullLineageType::Station(civilization) => civilization,
        HullLineageType::Cluster(lineage) => {
            let primary = primary_civilization(civilizations, seed, hull.node, hull.anchor)?;
            if hull.slot > 0 && lineage < SECONDARY_CIVILIZATION_CHANCE {
                let others: Vec<(Civilization, f32)> = civilizations
                    .in_reach(hull.position)?
                    .into_iter()
                    .filter(|reach| reach.civilization.id != primary.id)
                    .map(|reach| (reach.civilization, reach.influence))
                    .collect();
                if others.is_empty() {
                    primary
                } else {
                    pick(&others, civilization_draw)
                }
            } else {
                primary
            }
        }
    };

    let buildable = parts.eligible_roles(civilization.id, civilization.advancement);
    let weights = civilization.role_weights(hull.environment);
    let roles: Vec<(ShipRoleType, f32)> = ShipRoleType::ALL
        .into_iter()
        .zip(weights)
        .filter(|(role, weight)| buildable.contains(role) && *weight > 0.0)
        .collect();
    if roles.is_empty() {
        return Err(refuse(
            "role",
            format!(
                "{} builds no role at advancement {:.2}",
                civilization.id, civilization.advancement
            ),
        ));
    }
    let (role, mining) = match hull.role {
        HullRoleType::Drawn => (pick(&roles, role_draw), ShipMiningType::Drawn),
        HullRoleType::Worker(worker) => {
            let role = worker.role();
            if !buildable.contains(&role) {
                return Err(refuse(
                    "role",
                    format!(
                        "{} builds no {} hull for its station's {} at advancement {:.2}",
                        civilization.id,
                        role.label(),
                        worker.label(),
                        civilization.advancement
                    ),
                ));
            }
            let mining = match worker {
                StationWorkerType::Miner => ShipMiningType::Required,
                StationWorkerType::Trader | StationWorkerType::Patrol => ShipMiningType::Drawn,
            };
            (role, mining)
        }
    };

    let request = ShipLayoutRequest {
        seed: key(b"sector_ship_hull"),
        civilization: civilization.id,
        role,
        advancement: civilization.advancement,
        size: ShipSizeType::Advancement,
        spare_drive: ShipSpareDriveType::Without,
        mining,
    };
    let (layout, condition) = match civilization.status {
        CivilizationStatusType::Living => (
            generate_ship(parts, request),
            SectorShipConditionType::Intact,
        ),
        CivilizationStatusType::Extinct => (
            generate_wreck(parts, request),
            SectorShipConditionType::Derelict,
        ),
    };
    let layout = layout.map_err(|failure| refuse("layout", failure.to_string()))?;

    let stock_key = match condition {
        SectorShipConditionType::Intact => key(b"sector_ship_stock"),
        SectorShipConditionType::Derelict => key(b"sector_ship_wreck_stock"),
    };
    let stock = ship_stock(
        parts,
        items,
        &layout.design,
        role,
        condition,
        civilization.advancement,
        stock_key,
    )
    .ok_or_else(|| {
        refuse(
            "stock",
            format!(
                "the {} hold cannot fit one unit of its lightest item",
                role.label()
            ),
        )
    })?;
    // A miner and a trader start empty and broke: a miner's hold is for the
    // ore it cuts, and a trader's hold and balance carry its station's goods
    // and their price, so anything they started with would reach the
    // station as goods and credits from nothing.
    let carrier = matches!(
        hull.role,
        HullRoleType::Worker(StationWorkerType::Miner | StationWorkerType::Trader)
    );
    let stock = if carrier {
        ShipInventoryStock::default()
    } else {
        stock
    };
    let credits = if carrier {
        0
    } else {
        ship_credits(
            civilization.advancement,
            condition,
            key(b"sector_ship_credits"),
        )
    };

    let rotation = match condition {
        SectorShipConditionType::Intact => {
            let up = match nearest(hull.planetoids, hull.position) {
                Some(centre) => {
                    let outward = (hull.position.get() - centre.get()).normalize_or_zero();
                    if outward == Vec3::ZERO {
                        return Err(refuse(
                            "frame",
                            "the hull stands at its planetoid's centre".to_string(),
                        ));
                    }
                    outward
                }
                None => Vec3::Y,
            };
            Quat::from_rotation_arc(Vec3::Y, up) * Quat::from_rotation_y(hull.yaw)
        }
        SectorShipConditionType::Derelict => uniform_rotation(turn),
    };

    let (controller, allegiance, lootable) = match condition {
        SectorShipConditionType::Intact => (
            SpaceshipController::AI(AIControllerConfig {
                patrol: Vec::new(),
                patrol_stops: Vec::new(),
                leash: Some(CREW_LEASH),
                engage_delay: Some(ENGAGE_DELAY),
                // A miner or a trader flies its run and never fights: it
                // runs home when shot, and it skips the sensor pass.
                non_combatant: matches!(
                    hull.role,
                    HullRoleType::Worker(StationWorkerType::Miner | StationWorkerType::Trader)
                ),
                ..AIControllerConfig::default()
            }),
            civilization.relation.side(),
            false,
        ),
        SectorShipConditionType::Derelict => (SpaceshipController::None, Allegiance::Neutral, true),
    };

    let market = (condition == SectorShipConditionType::Intact)
        .then(|| trader_market(hull.cluster, &civilization, &stock));
    Ok(PlannedShip {
        rotation,
        clearance: layout.clearance,
        condition,
        civilization: civilization.id,
        role,
        market,
        assignment: None,
        spawn: SpaceshipConfig {
            design: ShipDesignSource::Inline(layout.design),
            controller,
            initial_velocity: MetersPerSecond3::ZERO,
            allegiance: Some(allegiance),
            capabilities: ShipCapabilities::default(),
            inventory: stock,
            lootable,
            credits,
        },
    })
}

/// The market a trader of `civilization` keeps in a cluster of type
/// `cluster`: the civilization's role preference, and `stock`, what the
/// trader spawns holding, as its target. No trade profile: the generator
/// draws a ship's profile when it writes the manifest
/// ([`draw_trade_profile`]), and a station never has one.
pub(crate) fn trader_market(
    cluster: ClusterType,
    civilization: &Civilization,
    stock: &ShipInventoryStock,
) -> TraderMarket {
    TraderMarket {
        cluster,
        civilization: civilization.id,
        role_preference: civilization.role_preference,
        target: stock
            .stacks()
            .map(|(item, count)| (item.clone(), count))
            .collect(),
        profile: None,
    }
}

/// The trade profile the intact generated ship `ship` of `role` visits
/// stations by in the world of `seed`: drawn by weight among the profiles
/// that name the role ([`GameTradeProfiles::draw`]), off a stream keyed by
/// the seed and the ship id alone, so no other draw of the ship moves.
/// `None` when no profile names the role.
pub(crate) fn draw_trade_profile(
    seed: u32,
    ship: &GeneratedBodyId,
    role: ShipRoleType,
    profiles: &GameTradeProfiles,
) -> Option<TradeProfileDesignId> {
    let draw = SeedStream::new(
        Fnv32::new()
            .write(&seed.to_le_bytes())
            .write(b"sector_ship_trade_profile")
            .write(ship.to_string().as_bytes())
            .finish(),
    )
    .unit();
    profiles.draw(role, draw).map(|profile| profile.id.clone())
}

/// The seed of one `aspect` of the hull in `slot` of the cluster at `node`.
fn ship_key(seed: u32, aspect: &[u8], node: [i32; 3], slot: usize) -> u32 {
    Fnv32::new()
        .write(&seed.to_le_bytes())
        .write(aspect)
        .write(&node[0].to_le_bytes())
        .write(&node[1].to_le_bytes())
        .write(&node[2].to_le_bytes())
        .write(&(slot as u64).to_le_bytes())
        .finish()
}

/// The seed of the generated patrol loop of the hull in `slot` of the cluster
/// at `node`.
pub(crate) fn patrol_key(seed: u32, node: [i32; 3], slot: usize) -> u32 {
    ship_key(seed, b"sector_ship_patrol", node, slot)
}

/// The seed of the patrol loop a station fits round itself for worker
/// `worker`, a ship put on a patrol or moved to the station: keyed by the
/// worker alone, so the same worker at the same station flies the same loop.
pub(crate) fn worker_patrol_key(worker: &GeneratedBodyId) -> u32 {
    Fnv32::new()
        .write(b"station_worker_patrol")
        .write(worker.to_string().as_bytes())
        .finish()
}

/// The patrol loop and its holds drawn from `key` ([`patrol_key`],
/// [`worker_patrol_key`]), round `position` turned by `rotation`: where the
/// ship stands, or a patrol worker's station.
///
/// [`PATROL_WAYPOINTS`] waypoints at `radius` ([`PATROL_RADIUS`] round a
/// ship), evenly around `position` in its level plane from a seeded phase, each with a seeded hold
/// in [`PATROL_STOP`]. A waypoint is kept only where `fits` accepts it: the
/// cell checks the ship's whole clearance there against every body it
/// placed. Fewer than [`PATROL_WAYPOINTS_MIN`] that fit give an empty loop.
/// A fixed number of draws, so a refused waypoint never shifts a later hold.
pub(crate) fn plan_patrol(
    key: u32,
    position: Meters3,
    rotation: Quat,
    radius: Meters,
    fits: impl Fn(Meters3) -> bool,
) -> (Vec<Meters3>, Vec<f32>) {
    let mut stream = SeedStream::new(key);
    let phase = stream.unit() * std::f32::consts::TAU;
    let holds: [f32; PATROL_WAYPOINTS] =
        std::array::from_fn(|_| PATROL_STOP.0 + (PATROL_STOP.1 - PATROL_STOP.0) * stream.unit());
    let step = std::f32::consts::TAU / PATROL_WAYPOINTS as f32;
    let (patrol, stops): (Vec<Meters3>, Vec<f32>) = holds
        .into_iter()
        .enumerate()
        .map(|(index, hold)| {
            let angle = phase + step * index as f32;
            let offset = rotation * Vec3::new(angle.cos(), 0.0, angle.sin());
            (Meters3(position.get() + offset * radius.get()), hold)
        })
        .filter(|(waypoint, _)| fits(*waypoint))
        .unzip();
    if patrol.len() < PATROL_WAYPOINTS_MIN {
        return (Vec::new(), Vec::new());
    }
    (patrol, stops)
}

/// The stock a ship of `role` and `condition`, laid out as `design`, starts
/// with at `advancement`, drawn from a stream seeded by `draw`.
///
/// The hold is what `design`'s hull sections give at
/// [`HULL_SECTION_CARGO_G`] each, the rule the spawn sizes it by, so a
/// wreck's is what its remaining hull holds. The stock aims for a share of it
/// drawn from [`STOCK_SHARE`] at `advancement`, scaled by
/// [`WRECK_STOCK_SCALE`] for a derelict. The role's mix keeps an ammunition
/// item only when a section of `design` reloads from it
/// ([`SectionKind::reload_item`]). Up to [`STOCK_STACKS`] distinct items
/// of that mix are drawn by weight and split the target by seeded
/// shares; each takes the whole units its share holds, so a heavy item may
/// take none. Stock that rounds to nothing is one unit of the role's lightest
/// item, so every ship carries goods. An intact scavenger then adds one unit
/// of a contraband item at [`SCAVENGER_CONTRABAND_CHANCE`], drawn evenly among
/// the catalog's [`ItemCategoryType::Contraband`] items in id order, when the
/// catalog has one and the unit fits; a wreck never carries any, so no
/// recovery job names it. Both draws are the stream's last, so they move no
/// other stack. Never heavier than the hold.
///
/// `None` when the hold cannot fit one unit of the role's lightest item: a
/// ship is a goods source, so a design that cannot carry any fails its
/// sector rather than spawning empty.
///
/// # Panics
///
/// When a section of `design` names no part of `parts`: every generated
/// design is built from the snapshot it is checked against. When `items`
/// lacks an item of the role's mix.
pub fn ship_stock(
    parts: &ShipPartSnapshot,
    items: &GameItems,
    design: &ShipDesign,
    role: ShipRoleType,
    condition: SectorShipConditionType,
    advancement: f32,
    draw: u32,
) -> Option<ShipInventoryStock> {
    let mut hulls = 0_u64;
    let mut reloads = BTreeSet::new();
    for section in &design.sections {
        let id = section.source.prototype_id();
        let part = parts
            .parts()
            .iter()
            .find(|part| part.id() == id)
            .unwrap_or_else(|| panic!("generated section '{}' names no part '{id}'", section.id));
        hulls += u64::from(matches!(part.config.kind, SectionKind::Hull(_)));
        reloads.extend(part.config.kind.reload_item());
    }
    let hold = hulls * u64::from(HULL_SECTION_CARGO_G);
    let mix: &[(ItemRoleType, f32)] = match role {
        ShipRoleType::Industrial => &[
            (ItemRoleType::StoneOre, 2.0),
            (ItemRoleType::IronOre, 2.0),
            (ItemRoleType::WaterIce, 2.0),
            (ItemRoleType::CarbonOre, 2.0),
            (ItemRoleType::SalvagedParts, 3.0),
            (ItemRoleType::Rations, 1.0),
        ],
        ShipRoleType::Civilian => &[
            (ItemRoleType::Rations, 5.0),
            (ItemRoleType::SalvagedParts, 3.0),
            (ItemRoleType::WaterIce, 1.0),
            (ItemRoleType::HullPlate, 1.0),
            (ItemRoleType::Medkit, 1.0),
        ],
        ShipRoleType::Scavenger => &[
            (ItemRoleType::PdcRound, 2.0),
            (ItemRoleType::RailSlug, 1.0),
            (ItemRoleType::Torpedo, 1.0),
            (ItemRoleType::HullPlate, 3.0),
            (ItemRoleType::SalvagedParts, 3.0),
            (ItemRoleType::Rations, 1.0),
        ],
        ShipRoleType::Armored => &[
            (ItemRoleType::PdcRound, 3.0),
            (ItemRoleType::RailSlug, 2.0),
            (ItemRoleType::Torpedo, 1.0),
            (ItemRoleType::HullPlate, 3.0),
            (ItemRoleType::SalvagedParts, 2.0),
            (ItemRoleType::Rations, 1.0),
        ],
    };
    // Ammunition only for the reloading weapons the design mounts: an armed
    // ship carries no item a weapon of its own cannot draw. Every role keeps
    // at least `STOCK_STACKS` other items, so the draw below never runs dry.
    let mix: Vec<(ItemRoleType, f32)> = mix
        .iter()
        .copied()
        .filter(|(item, _)| item.category() != ItemCategoryType::Ammo || reloads.contains(item))
        .collect();
    let lightest = mix
        .iter()
        .map(|(item, _)| *item)
        .min_by_key(|item| items.role(*item).mass_g)
        .expect("every role mixes at least one item");
    if hold < u64::from(items.role(lightest).mass_g) {
        return None;
    }

    let mut stream = SeedStream::new(draw);
    let advancement = advancement.clamp(0.0, 1.0);
    let [(low_least, low_most), (high_least, high_most)] = STOCK_SHARE;
    let least = low_least + (high_least - low_least) * advancement;
    let most = low_most + (high_most - low_most) * advancement;
    let mut share = least + (most - least) * stream.unit();
    if condition == SectorShipConditionType::Derelict {
        share *= WRECK_STOCK_SCALE;
    }
    let target = (hold as f64 * f64::from(share)) as u64;

    let kinds = (1 + (stream.unit() * STOCK_STACKS as f32) as usize).min(STOCK_STACKS);
    let mut left = mix;
    let mut drawn = Vec::with_capacity(kinds);
    for _ in 0..kinds {
        let item = pick(&left, stream.unit());
        left.retain(|(other, _)| *other != item);
        drawn.push((item, 0.5 + stream.unit()));
    }
    let total: f32 = drawn.iter().map(|(_, weight)| weight).sum();
    let mut stacks: Vec<(ItemDesignId, u32)> = drawn
        .into_iter()
        .filter_map(|(item, weight)| {
            let design = items.role(item);
            let portion = (target as f64 * f64::from(weight / total)) as u64;
            let units = portion / u64::from(design.mass_g);
            let units = u32::try_from(units).expect("a generated hold's units fit a u32");
            (units > 0).then_some((design.id.clone(), units))
        })
        .collect();
    if stacks.is_empty() {
        stacks.push((items.role(lightest).id.clone(), 1));
    }
    // Both draws are taken whatever the role, so a later rule can read the
    // stream after them without moving on the role.
    let (carries, which) = (stream.unit(), stream.unit());
    if role == ShipRoleType::Scavenger
        && condition == SectorShipConditionType::Intact
        && carries < SCAVENGER_CONTRABAND_CHANCE
    {
        let contraband: Vec<&ItemDesign> = items
            .iter()
            .filter(|item| item.category == ItemCategoryType::Contraband)
            .collect();
        let used: u64 = stacks
            .iter()
            .map(|(item, count)| items.design(item).stack_mass_g(*count))
            .sum();
        // A catalog may author no contraband: the hold then carries none.
        if !contraband.is_empty() {
            let index = ((which * contraband.len() as f32) as usize).min(contraband.len() - 1);
            let item = contraband[index];
            if used + u64::from(item.mass_g) <= hold {
                stacks.push((item.id.clone(), 1));
            }
        }
    }
    Some(ShipInventoryStock::new(stacks))
}

/// The credit balance a ship of `condition` starts with at `advancement`,
/// drawn from a stream seeded by `draw`, whatever its role or hold.
///
/// An intact ship draws a balance from [`CREDITS`] at `advancement`. A wreck
/// draws one the same way and keeps a share of it from
/// [`WRECK_CREDIT_SHARE`], at least one credit.
pub(crate) fn ship_credits(advancement: f32, condition: SectorShipConditionType, draw: u32) -> u32 {
    let mut stream = SeedStream::new(draw);
    let advancement = advancement.clamp(0.0, 1.0);
    let [(low_least, low_most), (high_least, high_most)] = CREDITS;
    let least = low_least + (high_least - low_least) * advancement;
    let most = low_most + (high_most - low_most) * advancement;
    let budget = least + (most - least) * stream.unit();
    match condition {
        SectorShipConditionType::Intact => budget.round() as u32,
        SectorShipConditionType::Derelict => {
            let (low, high) = WRECK_CREDIT_SHARE;
            let kept = low + (high - low) * stream.unit();
            ((budget * kept).round() as u32).max(1)
        }
    }
}

/// The civilization a cluster's hulls come from first: one of those in reach
/// of its anchor, by selection weight, drawn from a stream keyed by the seed
/// and the cluster's node alone.
fn primary_civilization(
    civilizations: &CivilizationField,
    seed: u32,
    node: [i32; 3],
    anchor: Meters3,
) -> Result<Civilization, SectorFault> {
    let draw = SeedStream::new(
        Fnv32::new()
            .write(&seed.to_le_bytes())
            .write(b"cluster_civilization")
            .write(&node[0].to_le_bytes())
            .write(&node[1].to_le_bytes())
            .write(&node[2].to_le_bytes())
            .finish(),
    )
    .unit();
    let reach: Vec<(Civilization, f32)> = civilizations
        .in_reach(anchor)?
        .into_iter()
        .map(|reach| (reach.civilization, reach.selection_weight))
        .collect();
    Ok(pick(&reach, draw))
}

/// The centre of `planetoids` nearest to `position`, if there is one.
fn nearest(planetoids: &[Meters3], position: Meters3) -> Option<Meters3> {
    planetoids.iter().copied().min_by(|a, b| {
        a.distance(position)
            .get()
            .total_cmp(&b.distance(position).get())
    })
}

/// A rotation drawn uniformly from every orientation, from three draws in
/// `[0, 1)` (Shoemake's method).
pub(crate) fn uniform_rotation([u1, u2, u3]: [f32; 3]) -> Quat {
    let tau = std::f32::consts::TAU;
    let (low, high) = ((1.0 - u1).sqrt(), u1.sqrt());
    Quat::from_xyzw(
        low * (tau * u2).sin(),
        low * (tau * u2).cos(),
        high * (tau * u3).sin(),
        high * (tau * u3).cos(),
    )
    .normalize()
}
