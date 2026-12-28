//! drill_knife_fight: ten ships in a space a hull or two wide.
//!
//! First two crews of five fight at a range where no gun can miss, on a short
//! leash so that nobody leaves. Then the crews go and every hull shoots at the
//! next one in the ring, whichever side it is on, while the ring draws in. A
//! lost hull has a new one in its place within two seconds and the magazines
//! are filled again and again, so the fire never thins out.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_knife_fight";
const SHIPS: u32 = 10;
const HULLS: [&str; 4] = [
    "base/interceptor",
    "base/raider",
    "base/patrol_picket",
    "base/training_picket",
];
/// How far off the middle the crews start, and how far they may stray.
const RING: Meters = Meters(350.0);
const LEASH: Meters = Meters(700.0);
/// Meters off the middle that still count as inside the brawl.
const CLOSE: f32 = 1_500.0;

/// What the fight came to.
#[derive(Resource, Default)]
struct Fight {
    refills: u32,
    /// Hulls felled when the crews went.
    felled_by_crews: usize,
    hits_by_crews: u32,
    /// Hull places read each second, and those inside [`CLOSE`].
    places: u32,
    inside: u32,
    /// How many hulls stood at once, at the most.
    most: usize,
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Fight>();
            kit::keep_the_fire_log(app);
        })
        .act("the crews close in", 15.0, |world, beat| {
            if beat.every(1.0) {
                survey(world, "crew_");
            }
        })
        .enter(|world| {
            pose_camera(world, Meters3::new(500.0, 600.0, 900.0), Meters3::ZERO);
        })
        .act("five on five", 95.0, |world, beat| {
            if beat.every(2.0) {
                refill(world, "crew_", crew);
            }
            if beat.every(4.0) {
                kit::reload_the_fight(world, "crew_");
            }
            if beat.every(1.0) {
                survey(world, "crew_");
            }
        })
        .check("the crews kill each other", |world| {
            let (felled, hits, read) = tally(world);
            let mut fight = world.resource_mut::<Fight>();
            fight.felled_by_crews = felled;
            fight.hits_by_crews = hits;
            let read = format!("{read}; {} refills", fight.refills);
            kit::claim(felled >= 5 && hits >= 500, read)
        })
        .check("the fight stayed small", |world| {
            let fight = world.resource::<Fight>();
            let read = format!(
                "{} of {} places within {CLOSE} m, {} hulls at the most",
                fight.inside, fight.places, fight.most
            );
            kit::claim(
                fight.inside * 4 >= fight.places * 3 && fight.most >= SHIPS as usize,
                read,
            )
        })
        .act("every hull for itself", 90.0, |world, beat| {
            if beat.every(2.0) {
                refill(world, "loose_", loose);
            }
            if beat.every(3.0) {
                kit::reload_the_fight(world, "loose_");
            }
            shoot_the_next(world, beat.t % 5.0 < 4.0);
        })
        .enter(|world| clear(world, "crew_"))
        .act("the ring draws in", 65.0, |world, beat| {
            if beat.every(2.0) {
                refill(world, "loose_", loose);
                // From arm's length to hull on hull.
                let ring = RING.get() * (1.0 - beat.t / 65.0).max(0.25);
                draw_in(world, Meters(ring));
            }
            if beat.every(3.0) {
                kit::reload_the_fight(world, "loose_");
            }
            shoot_the_next(world, true);
        })
        .check("nobody was spared", |world| {
            let (felled, hits, read) = tally(world);
            let fight = world.resource::<Fight>();
            let (kills, landed) = (felled - fight.felled_by_crews, hits - fight.hits_by_crews);
            let read = format!("{kills} more felled by {landed} more hits; {read}");
            kit::claim(kills >= SHIPS as usize && landed >= 2_000, read)
        })
        .hold("the guns fall silent", 20.0)
        .enter(|world| kit::fire_guns(world, "loose_", |_, _| None))
        .check("no round is left", kit::no_round_flies)
        .hold("unloaded", 20.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let crews = (0..SHIPS)
        .map(|slot| crew(world, &format!("crew_{slot}_0"), slot))
        .collect();
    kit::void_scene(world, NAME, crews)
}

/// A crewed hull of slot `slot`, on the side its slot gives it.
fn crew(_: &World, id: &str, slot: u32) -> ScenarioObjectConfig {
    let side = if slot.is_multiple_of(2) {
        Allegiance::Player
    } else {
        Allegiance::Enemy
    };
    let at = kit::shell_point(slot, SHIPS, RING);
    let ship = kit::ship(
        id,
        HULLS[slot as usize % HULLS.len()],
        Some(side),
        SpaceshipController::AI(AIControllerConfig {
            leash: Some(LEASH),
            standoff_clearance: Some(Meters(80.0)),
            ..default()
        }),
        at,
    );
    kit::turned(ship, kit::facing_the_middle(at))
}

/// The same hull with nobody aboard: the drill has its guns.
fn loose(_: &World, id: &str, slot: u32) -> ScenarioObjectConfig {
    let at = kit::shell_point(slot, SHIPS, RING);
    let ship = kit::drifter(id, HULLS[slot as usize % HULLS.len()], at);
    kit::turned(ship, kit::facing_the_middle(at))
}

fn refill(
    world: &mut World,
    prefix: &str,
    make: impl Fn(&World, &str, u32) -> ScenarioObjectConfig,
) {
    let fresh = kit::refill_the_fight(world, prefix, SHIPS, make);
    kit::trim_the_wrecks(world, 12);
    world.resource_mut::<Fight>().refills += fresh;
}

fn clear(world: &mut World, prefix: &str) {
    for hull in kit::hulls_named(world, prefix) {
        world.despawn(hull);
    }
    kit::trim_the_wrecks(world, 0);
}

/// Read where the hulls are.
fn survey(world: &mut World, prefix: &str) {
    let hulls = kit::hulls_named(world, prefix);
    let inside = hulls
        .iter()
        .filter_map(|hull| kit::centre_of(world, *hull))
        .filter(|at| at.length().get() < CLOSE)
        .count();
    let mut fight = world.resource_mut::<Fight>();
    fight.places += hulls.len() as u32;
    fight.inside += inside as u32;
    fight.most = fight.most.max(hulls.len());
}

/// Hold every gun of a hull on the next hull in the ring.
fn shoot_the_next(world: &mut World, down: bool) {
    let hulls = kit::hulls_named(world, "loose_");
    kit::steady(world, &hulls);
    let places: Vec<Option<Vec3>> = hulls
        .iter()
        .map(|hull| kit::centre_of(world, *hull).map(Meters3::to_engine))
        .collect();
    kit::fire_guns(world, "loose_", |hull, _| {
        places
            .get((hull + 1) % places.len())
            .copied()
            .flatten()
            .filter(|_| down)
    });
}

/// Set every hull of the ring at `ring` off the middle.
fn draw_in(world: &mut World, ring: Meters) {
    for slot in 0..SHIPS {
        let at = kit::shell_point(slot, SHIPS, ring);
        for hull in kit::hulls_named(world, &format!("loose_{slot}_")) {
            kit::place(
                world,
                hull,
                at,
                kit::facing_the_middle(at),
                MetersPerSecond3::ZERO,
            );
        }
    }
    mark(world, format!("the ring stands at {:.0} m", ring.get()));
}

/// Hulls felled and hull hits so far, and the line that says them.
fn tally(world: &World) -> (usize, u32, String) {
    let log = world.resource::<kit::FireLog>();
    (log.hulls_felled.len(), log.hull_hits, log.read())
}
