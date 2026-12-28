//! The bodies in the sky: count them, find them, break them, clear them away
//! and keep a fight supplied with them.

use avian3d::prelude::{AngularVelocity, LinearVelocity};
use bevy::{ecs::query::QueryFilter, prelude::*};
use nova_protocol::prelude::*;

use super::{
    super::{encounter_range::the_player, Beat},
    ai_ship, armed_player, shell_point, shoot, spawn,
};

/// More damage than any section holds, one that [`toughen`](super::toughen) raised
/// included.
const OVERKILL: f32 = 1.0e9;
/// The wrecks a supplied fight keeps in the sky.
const FIGHT_WRECKS: usize = 20;
/// How far off its middle a supplied fight sets its crews.
const FIGHT_RADIUS: Meters = Meters(900.0);

/// The last number [`next_number`] gave out.
#[derive(Resource, Default)]
struct LastNumber(u32);

/// How many entities match `F`.
pub fn count<F: QueryFilter>(world: &mut World) -> usize {
    world.query_filtered::<(), F>().iter(world).count()
}

/// Every entity matching `F`, in `Entity` order.
pub fn all<F: QueryFilter>(world: &mut World) -> Vec<Entity> {
    let mut found: Vec<Entity> = world.query_filtered::<Entity, F>().iter(world).collect();
    found.sort();
    found
}

/// The ship and station roots whose id starts with `prefix`, in `Entity` order.
pub fn hulls_named(world: &mut World, prefix: &str) -> Vec<Entity> {
    let mut found: Vec<Entity> = world
        .query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>()
        .iter(world)
        .filter(|(_, id)| id.0.starts_with(prefix))
        .map(|(hull, _)| hull)
        .collect();
    found.sort();
    found
}

/// Kill `section` with one hit, if it still stands.
pub fn kill(world: &mut World, section: Entity) {
    if world.get_entity(section).is_ok() {
        world.trigger(HealthApplyDamage {
            entity: section,
            source: None,
            amount: OVERKILL,
        });
        // `trigger` only queues what its observers do. Left queued, the death
        // would land inside the next despawn, on a section of a hull that is
        // half gone.
        world.flush();
    }
}

/// Take the drift and the spin off `hulls`: recoil would carry a gun platform
/// off its mark.
pub fn steady(world: &mut World, hulls: &[Entity]) {
    for hull in hulls {
        world
            .entity_mut(*hull)
            .insert((LinearVelocity::ZERO, AngularVelocity::ZERO));
    }
}

/// Take away every hull, rock and wreck.
pub fn sweep(world: &mut World) {
    let bodies = all::<
        Or<(
            With<SpaceshipRootMarker>,
            With<ShipWreckFragmentMarker>,
            With<AsteroidMarker>,
        )>,
    >(world);
    for body in bodies {
        world.despawn(body);
    }
}

/// Take wrecks away until `most` are left.
pub fn trim_the_wrecks(world: &mut World, most: usize) {
    let wrecks = all::<With<ShipWreckFragmentMarker>>(world);
    let spare = wrecks.len().saturating_sub(most);
    world.flush();
    for wreck in wrecks.into_iter().take(spare) {
        world.despawn(wreck);
    }
}

/// Take away every wreck and every loose piece of a broken hull. A piece has no
/// health, so it is a wall to any round: left in a lane, it takes the next shot.
pub fn clear_the_lanes(world: &mut World) {
    let loose = all::<Or<(With<ShipWreckFragmentMarker>, With<DetachedPieceMarker>)>>(world);
    for piece in loose {
        world.despawn(piece);
    }
}

/// A number no other call of this run gives, from 1 up: for the ids of hulls
/// that replace each other.
pub fn next_number(world: &mut World) -> u32 {
    let mut last = world.get_resource_or_init::<LastNumber>();
    last.0 += 1;
    last.0
}

/// Two crews that fight each other and the player, around one place.
#[derive(Clone, Copy, Debug)]
pub struct Brawl {
    /// The player's catalog ship.
    pub player: &'static str,
    /// The catalog ships of the crews, in turn.
    pub hulls: &'static [&'static str],
    /// How many crews fight, both sides together.
    pub crew: u32,
}

impl Brawl {
    /// One frame of the fight around `middle`: the player's trigger, and every
    /// 3 s a new hull for each one that was lost.
    pub fn run(self, world: &mut World, beat: Beat, middle: Meters3) {
        shoot(world, beat.t > 2.0 && beat.t % 3.0 < 2.0);
        if beat.every(3.0) {
            self.reinforce(world, middle);
        }
    }

    fn reinforce(self, world: &mut World, middle: Meters3) {
        if the_player(world).is_none() {
            let id = format!("player_{}", next_number(world));
            let player = armed_player(world, &id, self.player, middle);
            spawn(world, &player);
        }
        let standing = count::<With<AISpaceshipMarker>>(world) as u32;
        for i in standing..self.crew {
            let n = next_number(world);
            let side = if i % 2 == 0 {
                Allegiance::Enemy
            } else {
                Allegiance::Player
            };
            let ship = ai_ship(
                &format!("crew_{n}"),
                self.hulls[n as usize % self.hulls.len()],
                side,
                middle + shell_point(n % self.crew, self.crew, FIGHT_RADIUS),
            );
            spawn(world, &ship);
        }
        trim_the_wrecks(world, FIGHT_WRECKS);
    }
}
