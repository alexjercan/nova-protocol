//! Staging shared by `ships_stations_sandbox` and `system_ships_stations`: a
//! void with SHOP, a station the player does not own and docks at, and HOME,
//! a station the player owns 4 km off, with its workers and one owned ship
//! off any roster.
//!
//! Include it with
//! `#[path = "shared/ships_stations_void.rs"] mod ships_stations_void;`
//! beside `mod station_void;`, `mod open_world_stage;`, `mod docking_pair;`
//! and `mod kit;`.
//!
//! DISCLOSED FIXTURE STATE, landed once every hull is weighed:
//!
//! - every body wears a `GeneratedBodyId`, as the generator writes them,
//!   and the tender one minted as New Game mints the start ship's;
//! - SHOP flies the Player side, as an Ally relation sets it, so Buy station is
//!   open; one SHOP worker stands 500 m off it on an Idle run;
//! - HOME's two workers stand 500 m off HOME on Idle runs, with their
//!   civilization's market;
//! - a third HOME worker, the Escort, stands 500 m off SHOP and, 30 frames
//!   later, joins the player's fleet hired (`FleetJoinRequest` with a
//!   `HireContract`), as a Ships pane Hire leaves it;
//! - then HOME takes `OwnedStationMarker` and the Player side, as a station
//!   buy leaves it: its books open with its two workers, and the
//!   Escort's hire ends and it stays the player's own ship, off any roster
//!   (`open_owned_ledgers`). HOME holds [`HOME_CREDITS`] and SHOP
//!   [`SHOP_CREDITS`];
//! - once its books are open, HOME's first slot runs [`HOME_RECIPE`] and keeps
//!   [`HOME_KEEP`]: Iron ore over its target, Hull plate under it, Frame
//!   on it. The Home Hauler takes a Trade run with Iron ore aboard and
//!   SHOP takes a civilization's market, so the hauler flies to SHOP to sell;
//!   the Home Lighter takes a Patrol run round HOME. Both stations hold the
//!   waystation's authored research: the T1 and T2 spine, no weapon branch
//!   recipe and no T3 recipe.
//!
//! The player's tender spawns on SHOP's berth and docks. An including
//! example may insert [`VoidExtras`] before the run: its objects spawn with
//! the void, and the example stages them itself.
//!
//! [`full_plugin`] adds the FULL CAST the Ships and Stations panes are shot
//! with, on top of the above:
//!
//! - OUTPOST, a second station the player owns 7 km off, with
//!   [`OUTPOST_CREDITS`], short of its one worker's run fee, a small hold
//!   and the Outpost Picket on a Patrol run round it, which goes Idle at its
//!   first gate;
//! - two more SHOP workers on offer beside the Shop Hauler, and a fourth,
//!   the Shop Guard, hired for one shift through the Ships pane's own deal
//!   ([`WorkerDealCommand`]) once the player is docked; the hire renews each
//!   shift while the player can pay.

#![allow(
    dead_code,
    reason = "each example uses part of the shared staging, and an include compiles it per example"
)]

use std::collections::BTreeMap;

use bevy::prelude::*;
use nova_protocol::prelude::*;

use super::{docking_pair, kit, station_void};

/// Scenario ids.
pub const SHOP_ID: &str = "shop";
pub const HOME_ID: &str = "home";
pub const SHOP_WORKER_ID: &str = "shop_worker";
pub const HOME_WORKER_IDS: [&str; 2] = ["home_worker_a", "home_worker_b"];
pub const ESCORT_ID: &str = "escort";
/// The full cast's scenario ids.
pub const OUTPOST_ID: &str = "outpost";
pub const OUTPOST_WORKER_ID: &str = "outpost_worker";
pub const SHOP_OFFER_IDS: [&str; 2] = ["shop_offer_a", "shop_offer_b"];
pub const GUARD_ID: &str = "shop_guard";

/// Where the bodies stand. The void turns each station so its collar faces
/// +Z; the player spawns on SHOP's berth, the workers stand on the stations'
/// flanks.
pub const SHOP_AT: Meters3 = Meters3::new(0.0, 0.0, 0.0);
pub const HOME_AT: Meters3 = Meters3::new(0.0, 0.0, -4_000.0);
const SHOP_WORKER_AT: Meters3 = Meters3::new(-500.0, 0.0, 0.0);
const HOME_WORKER_AT: [Meters3; 2] = [
    Meters3::new(-500.0, 0.0, -4_000.0),
    Meters3::new(500.0, 0.0, -4_000.0),
];
const ESCORT_AT: Meters3 = Meters3::new(500.0, 0.0, 0.0);
pub const OUTPOST_AT: Meters3 = Meters3::new(6_000.0, 0.0, -4_000.0);
const OUTPOST_WORKER_AT: Meters3 = Meters3::new(5_500.0, 0.0, -4_000.0);
const SHOP_OFFER_AT: [Meters3; 2] = [
    Meters3::new(-500.0, 300.0, 0.0),
    Meters3::new(-500.0, -300.0, 0.0),
];
const GUARD_AT: Meters3 = Meters3::new(500.0, 300.0, 0.0);

/// The catalog hull every worker flies.
pub const WORKER_HULL: &str = "base/light_freighter";

/// The balances.
pub const PLAYER_CREDITS: u32 = 50_000_000;
pub const HOME_CREDITS: u32 = 40_000;
pub const SHOP_CREDITS: u32 = 5_000;
/// OUTPOST's balance: under its worker's run fee, so its worker goes Idle at
/// the gate.
pub const OUTPOST_CREDITS: u32 = 90;

/// OUTPOST's hold.
const OUTPOST_STOCK: [(&str, u32); 2] = [("base/CarbonOre", 12), ("base/Rations", 6)];

/// The catalog hulls of the extra SHOP workers and the Shop Guard.
const SHOP_OFFER_HULLS: [&str; 2] = ["base/mining_tug", "base/patrol_picket"];
const GUARD_HULL: &str = "base/patrol_picket";

/// SHOP's hold: its market, and the stock that comes with a station buy.
const SHOP_STOCK: [(&str, u32); 4] = [
    ("base/Rations", 40),
    ("base/HullPlate", 12),
    ("base/IronOre", 30),
    ("base/Frame", 8),
];

/// HOME's hold.
const HOME_STOCK: [(&str, u32); 5] = [
    ("base/IronOre", 60),
    ("base/CarbonOre", 20),
    ("base/Graphite", 3),
    ("base/Frame", 20),
    ("base/HullPlate", 4),
];

/// The recipe HOME's first slot runs.
pub const HOME_RECIPE: &str = "base/graphite";

/// HOME's keep targets: over, under and on what it holds.
pub const HOME_KEEP: [(&str, u32); 3] = [
    ("base/IronOre", 40),
    ("base/HullPlate", 30),
    ("base/Frame", 20),
];

/// What the Home Hauler carries to sell.
const HAULER_CARGO: (&str, u32) = ("base/IronOre", 10);

/// Objects an including example spawns with the void, beside the base
/// cast. The staging gives them no id, side or run.
#[derive(Resource, Default, Debug)]
pub struct VoidExtras(pub Vec<ScenarioObjectConfig>);

/// The staging's progress.
#[derive(Resource, Default, Debug)]
pub struct Staging {
    /// Ids, sides and assignments are on.
    pub landed: bool,
    /// Frames since the fixture landed, until the Escort's join is asked.
    pub settled_frames: u32,
    /// The Escort's join was asked.
    pub joined: bool,
    /// HOME is the player's and its books are open.
    pub owned: bool,
    /// HOME's first slot, keep targets and worker runs are set.
    pub booked: bool,
    /// The player docked at SHOP once.
    pub docked: bool,
    /// The full cast's Shop Guard hire was asked.
    pub hired: bool,
}

/// Whether the void stages the full cast.
#[derive(Resource, Default, Debug, Clone, Copy)]
pub struct Cast {
    /// OUTPOST, the extra SHOP workers and the Shop Guard are on.
    pub full: bool,
}

impl Cast {
    /// The scenario ids [`land_the_fixture`] waits on and ids, in order.
    fn ids(self) -> Vec<&'static str> {
        let mut ids = vec![
            SHOP_ID,
            HOME_ID,
            SHOP_WORKER_ID,
            HOME_WORKER_IDS[0],
            HOME_WORKER_IDS[1],
            ESCORT_ID,
        ];
        if self.full {
            ids.extend([OUTPOST_ID, OUTPOST_WORKER_ID, GUARD_ID]);
            ids.extend(SHOP_OFFER_IDS);
        }
        ids
    }
}

/// Add the staging with the full cast: [`plugin`], then OUTPOST, the extra
/// SHOP workers and the Shop Guard's hire.
pub fn full_plugin(app: &mut App) {
    app.insert_resource(Cast { full: true });
    plugin(app);
    app.add_systems(
        Update,
        hire_the_guard
            .after(dock_at_shop)
            .run_if(in_state(GameStates::Playing)),
    );
}

/// Add the staging: the station fleet, the world clock, the void and the
/// fixture.
pub fn plugin(app: &mut App) {
    app.add_plugins(StationFleetPlugin);
    station_void::stand_in_for_the_open_world(app);
    app.init_resource::<WorldClock>();
    app.init_resource::<Staging>();
    app.init_resource::<Cast>();
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(
        Update,
        (
            advance_world_clock,
            land_the_fixture,
            join_the_escort,
            own_home,
            book_home,
            dock_at_shop,
        )
            .chain()
            .run_if(in_state(GameStates::Playing)),
    );
}

/// The shipped waystation with `stock` in its hold and `credits`.
fn waystation(
    id: &str,
    name: &str,
    at: Meters3,
    stock: &[(&str, u32)],
    credits: u32,
) -> ScenarioObjectConfig {
    station_void::station(
        id,
        name,
        at,
        StationDesignSource::Prototype("base/block_waystation".into()),
        station_void::waystation_spawn::ADVANCEMENT,
        station_void::stock(stock),
        credits,
    )
}

fn load_the_void(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
    cast: Res<Cast>,
    extras: Option<Res<VoidExtras>>,
) {
    let worker_of = |id: &str, name: &str, at: Meters3, hull: &str| ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position: at,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            design: ShipDesignSource::Inline(kit::catalog_ship(&ships, hull)),
            controller: SpaceshipController::AI(AIControllerConfig::default()),
            allegiance: Some(Allegiance::Neutral),
            credits: 0,
            ..default()
        }),
    };
    let worker = |id: &str, name: &str, at: Meters3| worker_of(id, name, at, WORKER_HULL);
    let mut objects = vec![
        waystation(SHOP_ID, "SHOP", SHOP_AT, &SHOP_STOCK, SHOP_CREDITS),
        waystation(HOME_ID, "HOME", HOME_AT, &HOME_STOCK, HOME_CREDITS),
        worker(SHOP_WORKER_ID, "Shop Hauler", SHOP_WORKER_AT),
        worker(HOME_WORKER_IDS[0], "Home Hauler", HOME_WORKER_AT[0]),
        worker(HOME_WORKER_IDS[1], "Home Lighter", HOME_WORKER_AT[1]),
        worker(ESCORT_ID, "Escort", ESCORT_AT),
        station_void::player(
            "Tender",
            station_void::tender_berth(SHOP_AT),
            SpaceshipConfig {
                controller: SpaceshipController::Player(PlayerControllerConfig::default()),
                look: ShipLook::styled("base/industrial"),
                design: ShipDesignSource::Inline(docking_pair::tender()),
                credits: PLAYER_CREDITS,
                ..default()
            },
        ),
    ];
    let mut lit = vec![(SHOP_AT, 1.0), (HOME_AT, 1.0)];
    if cast.full {
        objects.extend([
            waystation(
                OUTPOST_ID,
                "OUTPOST",
                OUTPOST_AT,
                &OUTPOST_STOCK,
                OUTPOST_CREDITS,
            ),
            worker(OUTPOST_WORKER_ID, "Outpost Picket", OUTPOST_WORKER_AT),
            worker_of(
                SHOP_OFFER_IDS[0],
                "Shop Tug",
                SHOP_OFFER_AT[0],
                SHOP_OFFER_HULLS[0],
            ),
            worker_of(
                SHOP_OFFER_IDS[1],
                "Shop Picket",
                SHOP_OFFER_AT[1],
                SHOP_OFFER_HULLS[1],
            ),
            worker_of(GUARD_ID, "Shop Guard", GUARD_AT, GUARD_HULL),
        ]);
        lit.push((OUTPOST_AT, 1.0));
    }
    if let Some(extras) = extras {
        objects.extend(extras.0.iter().cloned());
    }
    commands.trigger(LoadScenario::strict(station_void::void(
        "ships_stations_void",
        "Ships Stations Void",
        objects,
        &lit,
        &game_assets,
    )));
}

/// The generated id the fixture gives each body.
pub fn body_id(stem: &str) -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::ORIGIN, stem, 0)
}

/// The scenario object with this id, off a borrowed world.
pub fn staged(world: &World, id: &str) -> Option<Entity> {
    let mut objects = world.try_query::<(Entity, &EntityId)>()?;
    objects
        .iter(world)
        .find(|(_, entity_id)| entity_id.0 == id)
        .map(|(entity, _)| entity)
}

/// The Escort's root. Its join respawns it under its generated id, so it is
/// found by that, not by its scenario id.
pub fn escort(world: &World) -> Option<Entity> {
    joined(world, ESCORT_ID)
}

/// The root of a ship that joined the fleet: the join respawns it under its
/// generated id, so it is found by that, not by its scenario id.
pub fn joined(world: &World, stem: &str) -> Option<Entity> {
    let id = body_id(stem);
    let mut bodies = world.try_query::<(Entity, &GeneratedBodyId)>()?;
    bodies
        .iter(world)
        .find(|(_, found)| **found == id)
        .map(|(entity, _)| entity)
}

/// The scenario object with this id once its hold and radius are on.
fn weighed(world: &World, id: &str) -> Option<Entity> {
    staged(world, id).filter(|root| {
        world.get::<ShipInventory>(*root).is_some() && world.get::<HullRadius>(*root).is_some()
    })
}

/// A civilization's market, as the generator writes one on a worker.
fn market() -> TraderMarket {
    TraderMarket {
        cluster: ClusterType::RockOnly,
        civilization: CivilizationId {
            world_seed: 1,
            node: [0, 0, 0],
        },
        role_preference: [1.0, 1.0, 0.0, 0.0],
        target: BTreeMap::new(),
    }
}

/// Once every hull is weighed: ids, SHOP's side and the assignments.
fn land_the_fixture(world: &mut World) {
    if world.resource::<Staging>().landed {
        return;
    }
    let cast = *world.resource::<Cast>();
    let ids = cast.ids();
    let Some(roots) = ids
        .iter()
        .map(|id| weighed(world, id))
        .collect::<Option<Vec<Entity>>>()
    else {
        return;
    };
    for (id, root) in ids.iter().zip(&roots) {
        world.entity_mut(*root).insert(body_id(id));
    }
    // The tender stands in for a start ship, whose id New Game mints; a
    // Switch keys it as its station's worker by that id.
    let tender = world
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .iter(world)
        .next()
        .expect("ships_stations_void: the tender spawns with the cast");
    if world.get::<GeneratedBodyId>(tender).is_none() {
        let minted = world
            .resource_mut::<OwnedHullIdAllocator>()
            .mint(SectorCoord::ORIGIN)
            .expect("ships_stations_void: a new world has owned hull ids left");
        world.entity_mut(tender).insert(minted);
    }
    let [shop, _, shop_worker, home_a, home_b, escort, ..] = roots[..] else {
        unreachable!("six ids at least, as many roots");
    };
    world.entity_mut(shop).insert(Allegiance::Player);
    let mut assigned = vec![
        (shop_worker, SHOP_ID),
        (home_a, HOME_ID),
        (home_b, HOME_ID),
        (escort, HOME_ID),
    ];
    if let (true, [.., outpost_worker, guard, offer_a, offer_b]) = (cast.full, &roots[..]) {
        let (outpost_worker, guard, offer_a, offer_b) =
            (*outpost_worker, *guard, *offer_a, *offer_b);
        assigned.extend([
            (outpost_worker, OUTPOST_ID),
            (guard, SHOP_ID),
            (offer_a, SHOP_ID),
            (offer_b, SHOP_ID),
        ]);
    }
    for (worker, station) in assigned {
        world.entity_mut(worker).insert((
            StationAssignment {
                station: body_id(station),
                run: WorkerRunType::Idle,
            },
            market(),
        ));
    }
    world.resource_mut::<Staging>().landed = true;
    info!("ships stations void: the fixture landed");
}

/// Frames the scene runs after the fixture before the Escort joins: the
/// join despawns the worker's root, and commands queued for it on the
/// frames it spawned (its first lock) must land first, as they have long
/// before a player's Hire.
const JOIN_AFTER_FRAMES: u32 = 30;

/// The Escort's hire: one shift longer than any walk, for no fee. HOME's
/// buy ends it within frames.
const ESCORT_SHIFT_SECONDS: f64 = 3_600.0;

/// The Escort joins the player's fleet hired, as a Ships pane Hire leaves
/// it.
fn join_the_escort(world: &mut World) {
    let staging = world.resource::<Staging>();
    if !staging.landed || staging.joined {
        return;
    }
    if staging.settled_frames < JOIN_AFTER_FRAMES {
        world.resource_mut::<Staging>().settled_frames += 1;
        return;
    }
    let (Some(player), Some(home), Some(escort)) = (
        station_void::player_root(world),
        staged(world, HOME_ID),
        staged(world, ESCORT_ID),
    ) else {
        return;
    };
    let now = world.resource::<WorldClock>().play_seconds;
    world.trigger(FleetJoinRequest {
        entity: player,
        station: home,
        ship: escort,
        side: FLEET_SIDES[0],
        contract: HireContract::first_shift(0, ESCORT_SHIFT_SECONDS, now),
    });
    world.resource_mut::<Staging>().joined = true;
    info!("ships stations void: the Escort joins the fleet hired");
}

/// Once the Escort flies in the fleet hired: HOME, and in the full cast
/// OUTPOST, turn the player's, as a station buy leaves them. HOME's buy
/// ends the Escort's hire and leaves it the player's own.
fn own_home(world: &mut World) {
    let staging = world.resource::<Staging>();
    if !staging.joined || staging.owned {
        return;
    }
    let joined = escort(world).is_some_and(|escort| {
        world.get::<HireContract>(escort).is_some()
            && world.get::<PlayerFleetMarker>(escort).is_some()
    });
    let Some(home) = staged(world, HOME_ID).filter(|_| joined) else {
        return;
    };
    world
        .entity_mut(home)
        .insert((OwnedStationMarker, Allegiance::Player));
    if let Some(outpost) = staged(world, OUTPOST_ID) {
        world
            .entity_mut(outpost)
            .insert((OwnedStationMarker, Allegiance::Player));
    }
    world.resource_mut::<Staging>().owned = true;
    info!("ships stations void: HOME is yours");
}

/// Once HOME's books are open: its first slot and keep targets through the
/// ledger's own commands, SHOP's market, and the Trade and Patrol runs with
/// the hauler's cargo.
fn book_home(world: &mut World) {
    let staging = world.resource::<Staging>();
    if !staging.owned || staging.booked {
        return;
    }
    if home_books(world).is_none_or(|books| books.workers.len() != 2) {
        return;
    }
    let outpost = staged(world, OUTPOST_WORKER_ID);
    if outpost.is_some() && books(world, OUTPOST_ID).is_none_or(|books| books.workers.len() != 1) {
        return;
    }
    let (Some(shop), Some(hauler), Some(lighter)) = (
        staged(world, SHOP_ID),
        staged(world, HOME_WORKER_IDS[0]),
        staged(world, HOME_WORKER_IDS[1]),
    ) else {
        return;
    };
    let home = body_id(HOME_ID);
    world.write_message(StationLedgerCommand::Make {
        station: home.clone(),
        slot: 0,
        recipe: Some(HOME_RECIPE.into()),
    });
    for (item, count) in HOME_KEEP {
        world.write_message(StationLedgerCommand::Keep {
            station: home.clone(),
            item: item.into(),
            count,
        });
    }
    world.entity_mut(shop).insert(market());
    let items = world.resource::<GameItems>().clone();
    if let Some(mut hold) = world.get_mut::<ShipInventory>(hauler) {
        hold.add(&items, &HAULER_CARGO.0.into(), HAULER_CARGO.1);
    }
    let mut runs = vec![
        (hauler, WorkerRunType::Trade),
        (lighter, WorkerRunType::Patrol),
    ];
    if let Some(picket) = outpost {
        runs.push((picket, WorkerRunType::Patrol));
    }
    for (worker, run) in runs {
        if let Some(mut assignment) = world.get_mut::<StationAssignment>(worker) {
            assignment.run = run;
        }
    }
    world.resource_mut::<Staging>().booked = true;
    info!("ships stations void: HOME's line, keep targets and runs are set");
}

/// Dock the player at SHOP once, after the fixture.
fn dock_at_shop(world: &mut World) {
    let staging = world.resource::<Staging>();
    if !staging.booked || staging.docked {
        return;
    }
    if station_void::berth_and_dock_at(world, SHOP_ID) {
        world.resource_mut::<Staging>().docked = true;
        info!("ships stations void: docked at SHOP");
    }
}

/// Once docked at SHOP, in the full cast: hire the Shop Guard, through the
/// deal the Ships pane's Hire raises. The hire renews each shift while the
/// player can pay.
fn hire_the_guard(world: &mut World) {
    let staging = world.resource::<Staging>();
    if !staging.docked || staging.hired {
        return;
    }
    let Some(guard) = staged(world, GUARD_ID) else {
        return;
    };
    world.write_message(
        nova_protocol::nova_interface::deals::prelude::WorkerDealCommand { worker: guard },
    );
    world.resource_mut::<Staging>().hired = true;
    info!("ships stations void: the Shop Guard is hired");
}

/// HOME's books, once open.
pub fn home_books(world: &World) -> Option<&StationLedger> {
    books(world, HOME_ID)
}

/// The books of the station `id`, once open.
pub fn books<'w>(world: &'w World, id: &str) -> Option<&'w StationLedger> {
    world.get_resource::<StationLedgers>()?.get(&body_id(id))
}

/// The balance of the scenario object `id`.
pub fn credits_of(world: &World, id: &str) -> u32 {
    staged(world, id)
        .and_then(|root| world.get::<ShipCredits>(root))
        .map_or(0, |credits| credits.0)
}

/// The player's balance.
pub fn player_credits(world: &World) -> u32 {
    credits_of(world, station_void::PLAYER_ID)
}
