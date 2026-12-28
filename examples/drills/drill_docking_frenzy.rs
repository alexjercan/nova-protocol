//! drill_docking_frenzy: docks made and broken as fast as the game takes them.
//!
//! The player docks at a station and lets go, slowly and then on every frame.
//! Then eight pairs of hulls do the same with each other. Then the requests go
//! wrong: to a far target, to itself, to a dead entity, from a dead entity. At
//! last the target is despawned while the dock holds. Every dock is a joint, a
//! merged control assembly and a teleport to a clear pose, so the drill is after
//! joints that outlive a hull and connections that name nothing.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill};
use nova_protocol::prelude::*;

const NAME: &str = "drill_docking_frenzy";
const HULL: &str = "base/interceptor";
const PAIRS: u32 = 8;
/// How far the bad request's target stands from the player.
const FAR: Meters3 = Meters3::new(0.0, 0.0, 60_000.0);

/// What the drill's docks came to.
#[derive(Resource, Default)]
struct Docks {
    made: u32,
    refused: u32,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Docks>();
        })
        .hold("every hull free", 15.0)
        .act("one dock a second", 40.0, |world, beat| {
            if beat.every(1.0) {
                toggle_the_player(world);
            }
        })
        .check("the station took the player", |world| {
            let docks = world.resource::<Docks>();
            let read = format!("{} docks made, {} refused", docks.made, docks.refused);
            kit::claim(docks.made >= 5, read)
        })
        .act("a dock every frame", 45.0, |world, _| {
            toggle_the_player(world)
        })
        .act("eight pairs at four hertz", 50.0, |world, beat| {
            if beat.every(0.25) {
                toggle_the_pairs(world);
            }
        })
        .act("bad requests", 40.0, |world, beat| {
            if beat.every(0.1) {
                ask_for_nonsense(world, beat.count(0.1));
            }
        })
        .act("targets vanish in the dock", 50.0, |world, beat| {
            if beat.every(1.0) {
                restock(world);
            }
            if beat.every(2.0) {
                toggle_the_pairs(world);
            }
            if beat.every(3.0) {
                lose_a_docked_hull(world);
            }
        })
        .hold("every dock let go", 45.0)
        .enter(|world| {
            let docked = kit::all::<With<DockedShip>>(world);
            mark(world, format!("{} docked hulls let go", docked.len()));
            for ship in docked {
                world.trigger(DockingReleaseRequest { entity: ship });
            }
        })
        .check("no connection is left", |world| {
            let connections = kit::count::<With<DockingConnection>>(world);
            let ships = kit::count::<With<DockedShip>>(world);
            let ports = kit::count::<With<DockedPort>>(world);
            let read = format!("{connections} connections, {ships} ships, {ports} ports");
            kit::claim(connections + ships + ports == 0, read)
        })
        .hold("unloaded", 20.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn pair_at(i: u32) -> Meters3 {
    Meters3::new((i as f32 - (PAIRS as f32 - 1.0) / 2.0) * 300.0, 0.0, -900.0)
}

fn half(side: &str, i: u32, tag: u32) -> ScenarioObjectConfig {
    let step = if side == "guest" { 150.0 } else { 0.0 };
    kit::drifter(
        &format!("{side}_{i}_{tag}"),
        HULL,
        pair_at(i) + Meters3::new(0.0, step, 0.0),
    )
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = vec![
        kit::player_ship("player", HULL, Meters3::new(0.0, 0.0, 400.0)),
        kit::station("station", Allegiance::Neutral, Meters3::ZERO),
        kit::drifter("far", HULL, FAR),
    ];
    for i in 0..PAIRS {
        objects.push(half("host", i, 0));
        objects.push(half("guest", i, 0));
    }
    kit::void_scene(world, NAME, objects)
}

/// Let `ship` go if it is docked, else dock it at `target`.
fn toggle(world: &mut World, ship: Entity, target: Entity) {
    if world.get::<DockedShip>(ship).is_some() {
        world.trigger(DockingReleaseRequest { entity: ship });
        return;
    }
    let made = dock_at_clear_port(world, ship, target, None).is_ok();
    let mut docks = world.resource_mut::<Docks>();
    if made {
        docks.made += 1;
    } else {
        docks.refused += 1;
    }
}

fn toggle_the_player(world: &mut World) {
    let station = kit::hulls_named(world, "station").first().copied();
    if let (Some(player), Some(station)) = (the_player(world), station) {
        toggle(world, player, station);
    }
}

fn toggle_the_pairs(world: &mut World) {
    for i in 0..PAIRS {
        let host = kit::hulls_named(world, &format!("host_{i}_"))
            .first()
            .copied();
        let guest = kit::hulls_named(world, &format!("guest_{i}_"))
            .first()
            .copied();
        if let (Some(host), Some(guest)) = (host, guest) {
            toggle(world, guest, host);
        }
    }
}

/// One request that no healthy pilot makes, in turn.
fn ask_for_nonsense(world: &mut World, n: u32) {
    let Some(player) = the_player(world) else {
        return;
    };
    let ghost = world.spawn_empty().id();
    world.despawn(ghost);
    let far = kit::hulls_named(world, "far")
        .first()
        .copied()
        .unwrap_or(ghost);
    let (ship, target) = match n % 5 {
        0 => (player, far),
        1 => (player, player),
        2 => (player, ghost),
        3 => (ghost, player),
        _ => {
            world.trigger(DockingReleaseRequest { entity: player });
            world.trigger(DockingReleaseRequest { entity: ghost });
            return;
        }
    };
    world.trigger(DockingConnectionRequest {
        entity: ship,
        target,
    });
}

/// Despawn one hull that holds a dock with another drifter.
fn lose_a_docked_hull(world: &mut World) {
    let n = world.resource::<Docks>().made;
    let docked: Vec<Entity> = world
        .query_filtered::<(Entity, &EntityId), With<DockedShip>>()
        .iter(world)
        .filter(|(_, id)| id.0.starts_with("host_") || id.0.starts_with("guest_"))
        .map(|(ship, _)| ship)
        .collect();
    if docked.is_empty() {
        return;
    }
    let lost = docked[n as usize % docked.len()];
    world.despawn(lost);
    mark(world, format!("{lost} despawned out of its dock"));
}

/// Replace the half of a pair that is gone.
fn restock(world: &mut World) {
    for i in 0..PAIRS {
        for side in ["host", "guest"] {
            if kit::hulls_named(world, &format!("{side}_{i}_")).is_empty() {
                let tag = kit::next_number(world);
                let hull = half(side, i, tag);
                kit::spawn(world, &hull);
            }
        }
    }
}
