//! drill_torpedo_monsoon: torpedoes from every side, all the time.
//!
//! Eight racks of nine unlimited tubes stand on a shell and launch inwards.
//! The salvos go at fixed points, then at live hulls, then at hulls the drill
//! despawns while the ordnance is on its way, then at nothing at all. It reads
//! what a guided body costs in hundreds (guidance, trail, plume, blast), what
//! happens to a torpedo whose target entity is gone, and whether a dumb-fire
//! round really ends with its lifetime instead of flying for ever.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_torpedo_monsoon";
const RACKS: u32 = 8;
/// Tubes along one side of a rack's square wall.
const RACK_SIDE: usize = 3;
/// How far the racks stand from the middle: about six seconds of flight.
const RACK_SHELL: Meters = Meters(2_200.0);
/// More live torpedoes than this and every trigger goes up.
const SKY_LIMIT: usize = 420;
/// The dumb-fire act's own limit: those fly their whole lifetime.
const DUMB_LIMIT: usize = 150;
const PREY: u32 = 8;

/// What a torpedo that leaves its tube is told to do.
#[derive(Resource, Clone, Copy, Default, PartialEq)]
enum Orders {
    /// Fly at a point near the middle.
    #[default]
    Point,
    /// Fly at one of the standing prey hulls.
    Prey,
    /// Fly straight on, with no target.
    Nothing,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Orders>();
            app.add_systems(Update, commit_the_salvo);
        })
        .hold("the racks silent", 15.0)
        .enter(|world| pose_camera(world, Meters3::new(1_600.0, 900.0, 2_600.0), Meters3::ZERO))
        .act("salvos at a point", 35.0, |world, _| {
            open_the_tubes(world, RACKS as usize, SKY_LIMIT);
        })
        .act("salvos at live hulls", 50.0, |world, beat| {
            if beat.frame == 1 {
                *world.resource_mut::<Orders>() = Orders::Prey;
            }
            if beat.every(6.0) {
                restock_the_prey(world, beat.count(6.0));
            }
            open_the_tubes(world, RACKS as usize, SKY_LIMIT);
        })
        .act("targets vanish in flight", 50.0, |world, beat| {
            if beat.every(4.0) {
                let gone = kit::hulls_named(world, "prey_");
                let count = gone.len();
                for hull in gone {
                    world.despawn(hull);
                }
                restock_the_prey(world, 100 + beat.count(4.0));
                mark(world, format!("{count} targets despawned under the salvo"));
            }
            open_the_tubes(world, RACKS as usize, SKY_LIMIT);
        })
        .act("salvos at nothing", 20.0, |world, beat| {
            if beat.frame == 1 {
                *world.resource_mut::<Orders>() = Orders::Nothing;
            }
            open_the_tubes(world, RACKS as usize, DUMB_LIMIT);
        })
        .hold("the dumb-fire flies out", 125.0)
        .enter(|world| {
            open_the_tubes(world, 0, 0);
            for hull in kit::hulls_named(world, "prey_") {
                world.despawn(hull);
            }
        })
        .check("every torpedo ended", |world| {
            let left = kit::count::<With<TorpedoProjectileMarker>>(world);
            let read = format!("{left} torpedoes left after more than one lifetime");
            kit::claim(left == 0, read)
        })
        .hold("unloaded", 15.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let racks = (0..RACKS).map(|i| rack(world, i)).collect();
    kit::void_scene(world, NAME, racks)
}

/// Rack `index` of the shell, its tubes on the middle.
fn rack(world: &World, index: u32) -> ScenarioObjectConfig {
    let at = kit::shell_point(index, RACKS, RACK_SHELL);
    let rack = kit::torpedo_rack(
        world,
        &format!("rack_{index}"),
        Allegiance::Neutral,
        at,
        RACK_SIDE,
    );
    kit::turned(rack, kit::facing_the_middle(at))
}

/// Hold the triggers of the first `armed` racks while fewer than `limit`
/// torpedoes fly.
fn open_the_tubes(world: &mut World, armed: usize, limit: usize) {
    let live = kit::count::<With<TorpedoProjectileMarker>>(world);
    let racks = kit::hulls_named(world, "rack_");
    kit::steady(world, &racks);
    let mut tubes =
        world.query_filtered::<(&ChildOf, &mut TorpedoSectionInput), With<TorpedoSectionMarker>>();
    for (parent, mut trigger) in tubes.iter_mut(world) {
        let armed = racks
            .iter()
            .position(|rack| *rack == parent.parent())
            .is_some_and(|at| at < armed);
        trigger.0 = armed && live < limit;
    }
}

fn restock_the_prey(world: &mut World, round: u32) {
    let standing = kit::hulls_named(world, "prey_").len() as u32;
    for i in standing..PREY {
        let at = kit::dice_direction(round * PREY + i) * 500.0;
        let hull = kit::drifter(
            &format!("prey_{round}_{i}"),
            "base/light_freighter",
            Meters3(at),
        );
        kit::spawn(world, &hull);
    }
}

#[expect(
    clippy::type_complexity,
    reason = "a torpedo that no targeting system has spoken for"
)]
fn commit_the_salvo(
    mut commands: Commands,
    orders: Res<Orders>,
    fresh: Query<
        Entity,
        (
            With<TorpedoProjectileMarker>,
            Without<TorpedoTargetChosen>,
            Without<TorpedoTargetEntity>,
        ),
    >,
    hulls: Query<(Entity, &EntityId), With<SpaceshipRootMarker>>,
    mut fired: Local<u32>,
) {
    let mut prey: Vec<Entity> = hulls
        .iter()
        .filter(|(_, id)| id.0.starts_with("prey_"))
        .map(|(hull, _)| hull)
        .collect();
    prey.sort();
    for torpedo in &fresh {
        *fired += 1;
        let mut torpedo = commands.entity(torpedo);
        torpedo.insert(TorpedoTargetChosen);
        match *orders {
            Orders::Nothing => {}
            Orders::Prey if !prey.is_empty() => {
                torpedo.insert(TorpedoTargetEntity(prey[*fired as usize % prey.len()]));
            }
            Orders::Point | Orders::Prey => {
                let at = Meters3(kit::dice_direction(*fired) * 300.0);
                torpedo.insert(TorpedoTargetPosition(at.to_engine()));
            }
        }
    }
}
