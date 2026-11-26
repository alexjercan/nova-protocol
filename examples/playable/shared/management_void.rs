//! Staging shared by `management_tab_sandbox` and `system_management_tab`:
//! a void with SHOP, a station the player does not own and docks at, and
//! HOME, a station the player owns 4 km off, with its workers and one owned
//! ship off any roster.
//!
//! Include it with `#[path = "shared/management_void.rs"] mod management_void;`
//! beside `mod station_void;`, `mod open_world_stage;`, `mod docking_pair;`
//! and `mod kit;`.
//!
//! DISCLOSED FIXTURE STATE, landed once every hull is weighed:
//!
//! - every body wears a `GeneratedBodyId`, as the generator writes them;
//! - SHOP flies the Player side, as an Ally stance sets it, so Buy station is
//!   open; one SHOP worker stands 500 m off it on an Idle run;
//! - HOME's two workers stand 500 m off HOME on Idle runs, with their
//!   civilization's market;
//! - a third HOME worker, the Escort, stands 500 m off SHOP and, 30 frames
//!   later, joins the player's fleet as a bought ship (`WorkerJoinRequest`,
//!   no contract), as a Management pane Buy leaves it;
//! - then HOME takes `OwnedStationMarker` and the Player side, as a station
//!   buy leaves it: its books open with its two workers, Repeat on
//!   (`open_owned_ledgers`). HOME holds [`HOME_CREDITS`] and SHOP
//!   [`SHOP_CREDITS`];
//! - once its books are open, HOME's line runs [`HOME_RECIPE`] and keeps
//!   [`HOME_KEEP`]: Iron ore over its target, Hull plate under it, Salvaged
//!   parts on it. The Home Hauler takes a Trade run with Iron ore aboard and
//!   SHOP takes a civilization's market, so the hauler flies to SHOP to sell;
//!   the Home Lighter takes a Patrol run round HOME. Both stations stand at
//!   full advancement, so every station recipe runs there.
//!
//! The player's tender spawns on SHOP's berth and docks.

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

/// The catalog hull every worker flies.
pub const WORKER_HULL: &str = "light_freighter";

/// The balances.
pub const PLAYER_CREDITS: u32 = 50_000_000;
pub const HOME_CREDITS: u32 = 40_000;
pub const SHOP_CREDITS: u32 = 5_000;

/// HOME's hold.
const HOME_STOCK: [(&str, u32); 5] = [
    ("IronOre", 60),
    ("CarbonOre", 20),
    ("AlloyPlate", 3),
    ("SalvagedParts", 20),
    ("HullPlate", 4),
];

/// The recipe HOME's line runs.
pub const HOME_RECIPE: &str = "base/alloy_plate";

/// HOME's keep targets: over, under and on what it holds.
pub const HOME_KEEP: [(&str, u32); 3] = [("IronOre", 40), ("HullPlate", 30), ("SalvagedParts", 20)];

/// What the Home Hauler carries to sell.
const HAULER_CARGO: (&str, u32) = ("IronOre", 10);

/// How far the Home Lighter's patrol stands from HOME.
const PATROL_RADIUS: Meters = Meters(800.0);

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
    /// HOME's line, keep targets and worker runs are set.
    pub booked: bool,
    /// The player docked at SHOP once.
    pub docked: bool,
}

/// Add the staging: the station fleet, the world clock, the void and the
/// fixture.
pub fn plugin(app: &mut App) {
    app.add_plugins(StationFleetPlugin);
    app.init_resource::<WorldClock>();
    app.init_resource::<Staging>();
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

/// The waystation with `stock` in its hold and `credits`.
fn waystation(stations: &GameStationDesigns, stock: &[(&str, u32)], credits: u32) -> StationDesign {
    let mut design = stations
        .get_design(&BLOCK_WAYSTATION_STATION_ID.into())
        .expect("management void: the base waystation is in the catalog")
        .design
        .clone();
    design.stock = station_void::stock(stock);
    design.credits = credits;
    design.advancement = 1.0;
    design
}

fn load_the_void(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
    stations: Res<GameStationDesigns>,
) {
    let worker = |id: &str, name: &str, at: Meters3| ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position: at,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            design: ShipDesignSource::Inline(kit::catalog_ship(&ships, WORKER_HULL)),
            controller: SpaceshipController::AI(AIControllerConfig::default()),
            allegiance: Some(Allegiance::Neutral),
            credits: 0,
            ..default()
        }),
    };
    let objects = vec![
        station_void::station(
            SHOP_ID,
            "SHOP",
            SHOP_AT,
            StationDesignSource::Inline(waystation(&stations, &[], SHOP_CREDITS)),
        ),
        station_void::station(
            HOME_ID,
            "HOME",
            HOME_AT,
            StationDesignSource::Inline(waystation(&stations, &HOME_STOCK, HOME_CREDITS)),
        ),
        worker(SHOP_WORKER_ID, "Shop Hauler", SHOP_WORKER_AT),
        worker(HOME_WORKER_IDS[0], "Home Hauler", HOME_WORKER_AT[0]),
        worker(HOME_WORKER_IDS[1], "Home Lighter", HOME_WORKER_AT[1]),
        worker(ESCORT_ID, "Escort", ESCORT_AT),
        station_void::player(
            "Tender",
            station_void::tender_berth(SHOP_AT),
            SpaceshipConfig {
                controller: SpaceshipController::Player(PlayerControllerConfig::default()),
                design: ShipDesignSource::Inline(docking_pair::tender()),
                credits: PLAYER_CREDITS,
                ..default()
            },
        ),
    ];
    commands.trigger(LoadScenario(station_void::void(
        "management_void",
        "Management Void",
        objects,
        &[(SHOP_AT, 1.0), (HOME_AT, 1.0)],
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
    let id = body_id(ESCORT_ID);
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
        profile: None,
    }
}

/// Once every hull is weighed: ids, SHOP's side and the assignments.
fn land_the_fixture(world: &mut World) {
    if world.resource::<Staging>().landed {
        return;
    }
    let ids = [
        SHOP_ID,
        HOME_ID,
        SHOP_WORKER_ID,
        HOME_WORKER_IDS[0],
        HOME_WORKER_IDS[1],
        ESCORT_ID,
    ];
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
    let [shop, _, shop_worker, home_a, home_b, escort] = roots[..] else {
        unreachable!("six ids, six roots");
    };
    world.entity_mut(shop).insert(Allegiance::Player);
    for (worker, station) in [
        (shop_worker, SHOP_ID),
        (home_a, HOME_ID),
        (home_b, HOME_ID),
        (escort, HOME_ID),
    ] {
        world.entity_mut(worker).insert((
            StationAssignment {
                station: body_id(station),
                run: WorkerRunType::Idle,
            },
            market(),
        ));
    }
    world.resource_mut::<Staging>().landed = true;
    info!("management void: the fixture landed");
}

/// Frames the scene runs after the fixture before the Escort joins: the
/// join despawns the worker's root, and commands queued for it on the
/// frames it spawned (its first lock) must land first, as they have long
/// before a player's Buy.
const JOIN_AFTER_FRAMES: u32 = 30;

/// The Escort joins the player's fleet as a bought ship, as a Management
/// pane Buy leaves it.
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
    world.trigger(WorkerJoinRequest {
        entity: player,
        station: home,
        worker: escort,
        side: FLEET_SIDES[0],
        contract: None,
    });
    world.resource_mut::<Staging>().joined = true;
    info!("management void: the Escort joins the fleet as your own");
}

/// Once the Escort flies in the fleet as the player's own: HOME turns the
/// player's, as a station buy leaves it.
fn own_home(world: &mut World) {
    let staging = world.resource::<Staging>();
    if !staging.joined || staging.owned {
        return;
    }
    let joined = escort(world).is_some_and(|escort| {
        world.get::<OwnedShipMarker>(escort).is_some()
            && world.get::<PlayerFleetMarker>(escort).is_some()
            && world.get::<StationAssignment>(escort).is_none()
    });
    let Some(home) = staged(world, HOME_ID).filter(|_| joined) else {
        return;
    };
    world
        .entity_mut(home)
        .insert((OwnedStationMarker, Allegiance::Player));
    world.resource_mut::<Staging>().owned = true;
    info!("management void: HOME is yours");
}

/// Once HOME's books are open: its line and keep targets through the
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
    for (worker, run) in [
        (hauler, WorkerRunType::Trade),
        (
            lighter,
            WorkerRunType::Patrol {
                around: body_id(HOME_ID),
                radius: PATROL_RADIUS,
            },
        ),
    ] {
        if let Some(mut assignment) = world.get_mut::<StationAssignment>(worker) {
            assignment.run = run;
        }
    }
    world.resource_mut::<Staging>().booked = true;
    info!("management void: HOME's line, keep targets and runs are set");
}

/// Dock the player at SHOP once, after the fixture.
fn dock_at_shop(world: &mut World) {
    let staging = world.resource::<Staging>();
    if !staging.booked || staging.docked {
        return;
    }
    if station_void::berth_and_dock_at(world, SHOP_ID) {
        world.resource_mut::<Staging>().docked = true;
        info!("management void: docked at SHOP");
    }
}

/// HOME's books, once open.
pub fn home_books(world: &World) -> Option<&StationLedger> {
    world
        .get_resource::<StationLedgers>()?
        .get(&body_id(HOME_ID))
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
