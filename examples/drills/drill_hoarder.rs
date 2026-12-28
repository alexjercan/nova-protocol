//! drill_hoarder: a hold a hundred times too full, long craft queues and a
//! cloud of canisters, with the panes that list them open.
//!
//! A save may leave a ship over its capacity, so an overweight hold is a state
//! the game must carry. The drill writes one far past anything play can reach,
//! asks an owned station to craft everything there is, and floats 160 cargo
//! canisters around the ship. What it is after is the cost of a row and a chip
//! for each, mass sums near the end of their number type, and the intake
//! testing every canister every tick.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use avian3d::prelude::{LinearVelocity, Position};
use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

/// The panes a hoard shows in.
const PANES: [InterfacePaneType; 4] = [
    InterfacePaneType::Inventory,
    InterfacePaneType::Production,
    InterfacePaneType::Hull,
    InterfacePaneType::Stations,
];
/// Canisters afloat at most: enough for a chip on every part of the screen.
const CANISTERS: usize = 160;
/// How far from the ship the canister cloud floats.
const CLOUD_RADIUS: Meters = Meters(260.0);
/// How fast the cloud closes on the ship.
const CLOUD_SPEED: MetersPerSecond = MetersPerSecond(6.0);

/// The hold the player opened with.
#[derive(Resource)]
struct FirstHold(ShipInventory);

fn main() -> AppExit {
    Drill::new(
        "drill_hoarder",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            // The scavenger's hull carries an intake, so the canisters of the
            // later acts have a door to drift into.
            role: "base/scavenger",
            save: false,
        },
    )
    .act("a modest hold", 20.0, kit::watch_the_nodes)
    .enter(|world| {
        let hold = the_player(world)
            .and_then(|player| world.get::<ShipInventory>(player))
            .cloned();
        if let Some(hold) = hold {
            world.insert_resource(FirstHold(hold));
        }
    })
    .act("a full hold, item by item", 40.0, |world, beat| {
        if beat.every(0.1) {
            let n = beat.count(0.1);
            let items = item_ids(world);
            if let Some(item) = kit::pick(&items, n, 0) {
                kit::sh(
                    world,
                    &format!("give @player {} {}", item.as_str(), 1 + n % 40),
                );
            }
            if n % 7 == 0 {
                if let Some(item) = kit::pick(&items, n, 1) {
                    kit::sh(world, &format!("take @player {} 20", item.as_str()));
                }
            }
        }
        read_the_panes(world, beat, 2.0);
    })
    .enter(|world| {
        kit::sh(world, "cheats enable");
    })
    .act("a hold far past its capacity", 45.0, |world, beat| {
        if beat.every(5.0) {
            // 100, 1,000 and so on up to 100,000,000 of every item.
            let each = 10_u32.pow(2 + beat.count(5.0).min(6));
            overfill(world, each);
            mark(world, format!("{each} of every item"));
        }
        read_the_panes(world, beat, 0.5);
    })
    .act("craft all of it", 50.0, |world, beat| {
        if beat.every(0.2) {
            let n = beat.count(0.2);
            let recipes: Vec<RecipeDesignId> = world
                .resource::<GameRecipes>()
                .iter()
                .map(|recipe| recipe.id.clone())
                .collect();
            if let Some(recipe) = kit::pick(&recipes, n, 2) {
                let batches = [1, 10, 99, 100_000][n as usize % 4];
                kit::sh(world, &format!("craft {} {batches}", recipe.0));
            }
        }
        // Production runs on the game clock, which an open pane stops.
        if beat.t % 4.0 < 2.0 {
            read_the_panes(world, beat, 0.5);
        } else {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .enter(|world| {
        kit::own_the_nearest_station(world);
        overfill(world, 5_000);
    })
    .act("a cloud of canisters", 60.0, |world, beat| {
        if beat.every(0.25) {
            let free = CANISTERS.saturating_sub(kit::count::<With<CargoCanister>>(world));
            for lane in 0..free.min(8) as u32 {
                float_a_canister(world, beat.count(0.25) * 8 + lane);
            }
        }
        if beat.every(10.0) {
            kit::open_pane(world, InterfacePaneType::Inventory);
        } else if beat.t % 10.0 > 1.5 {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .enter(|world| {
        kit::show(world, PauseStates::Unpaused);
        empty_the_hold(world);
        kit::go_to_open_space(world);
    })
    .act("shoot the hoard", 45.0, |world, beat| {
        if beat.every(0.25) {
            let free = CANISTERS.saturating_sub(kit::count::<With<CargoCanister>>(world));
            for lane in 0..free.min(4) as u32 {
                float_a_canister(world, 10_000 + beat.count(0.25) * 4 + lane);
            }
        }
        kit::drive(world, "roll_left", beat.t % 6.0 < 3.0);
        kit::shoot(world, beat.t % 2.0 < 1.5);
    })
    .act("a modest hold again", 45.0, |world, beat| {
        if beat.every(1.0) {
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .enter(|world| {
        kit::hold_fire(world);
        kit::release(world, "roll_left");
        for canister in kit::all::<With<CargoCanister>>(world) {
            world.entity_mut(canister).despawn();
        }
        empty_the_hold(world);
    })
    .check("the cloud is gone", |world| {
        let left = kit::count::<With<CargoCanister>>(world);
        let read = format!("{left} canisters");
        // The hulls around may jettison one of their own.
        kit::claim(left < 10, read)
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

fn item_ids(world: &World) -> Vec<ItemDesignId> {
    let mut ids: Vec<ItemDesignId> = world
        .resource::<GameItems>()
        .iter()
        .map(|item| item.id.clone())
        .collect();
    ids.sort();
    ids
}

/// Show the next pane of the hoard every `period` seconds.
fn read_the_panes(world: &mut World, beat: Beat, period: f32) {
    if beat.every(period) {
        kit::open_pane(world, PANES[beat.count(period) as usize % PANES.len()]);
    }
}

/// Put `each` of every item in the player's hold, whatever it can carry.
fn overfill(world: &mut World, each: u32) {
    let items = world.resource::<GameItems>().clone();
    let stock: Vec<(ItemDesignId, u32)> = item_ids(world)
        .into_iter()
        .map(|item| (item, each))
        .collect();
    let hold = the_player(world).and_then(|player| world.get_mut::<ShipInventory>(player));
    if let Some(mut hold) = hold {
        let capacity = hold.capacity_g();
        *hold = ShipInventory::restore(&items, capacity, stock);
    }
}

/// Give the player the hold the drill opened with.
fn empty_the_hold(world: &mut World) {
    let first = world.get_resource::<FirstHold>().map(|hold| hold.0.clone());
    let (Some(first), Some(player)) = (first, the_player(world)) else {
        return;
    };
    if let Some(mut hold) = world.get_mut::<ShipInventory>(player) {
        *hold = first;
    }
}

/// Float one canister on the cloud's shell, drifting at the ship. Its look is
/// the one the player's own intake drops, so a hull without one floats none.
fn float_a_canister(world: &mut World, n: u32) {
    let Some(player) = the_player(world) else {
        return;
    };
    let mesh = world
        .query::<(&CargoIntakeSectionConfigHelper, &ChildOf)>()
        .iter(world)
        .find(|(_, child)| child.parent() == player)
        .map(|(config, _)| (**config).clone().canister_mesh);
    let (Some(mesh), Some(own)) = (mesh, world.get::<Position>(player).map(|at| at.0)) else {
        return;
    };
    let carried = world
        .get::<LinearVelocity>(player)
        .map_or(Vec3::ZERO, |velocity| velocity.0);
    let items = world.resource::<GameItems>().clone();
    let ids = item_ids(world);
    let Some(item) = kit::pick(&ids, n, 9) else {
        return;
    };
    let way = kit::dice_direction(n);
    let at = own + Meters3(way * CLOUD_RADIUS.get()).to_engine();
    let drift = carried - MetersPerSecond3(way * CLOUD_SPEED.0).to_engine();
    let id = world.resource_mut::<CargoCanisterIdAllocator>().mint();
    world.spawn((
        cargo_canister(
            CargoCanister::new(&items, item, 1),
            Transform::from_translation(at),
            drift,
            mesh,
        ),
        id,
    ));
}
