//! drill_field_repairs: a hull mended in flight while it is shot at.
//!
//! Three gunships stand around the player and put short bursts into its
//! sections while it flies between them. Plate jobs run on the worst sections,
//! repair kits go one after another, then both at once, and at last raiders
//! take over from the gunships. The drill counts what each kind of repair gave
//! back and holds the hold to it: a plate or a kit that was not used must
//! still be there.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_protocol::prelude::*;

const NAME: &str = "drill_field_repairs";
const PLATE: &str = "base/HullPlate";
const KIT: &str = "base/RepairKit";
const GUNSHIPS: u32 = 3;
const STANDOFF: Meters = Meters(700.0);
/// How fast a round flies, meters per second.
const ROUND_SPEED: f32 = 1_000.0;
/// A burst every so many seconds, and how long it is. One gun does about 400
/// damage a second; a plate job gives back 45 in 4 s.
const BURSTS: f32 = 2.0;
const BURST: f32 = 0.15;
const RAIDERS: u32 = 2;

/// What went into the hold, and what the hull went through.
#[derive(Resource, Default)]
struct Aid {
    plates_in: u32,
    kits_in: u32,
    /// Health the sections gained, over all frames, and lost.
    gained: f32,
    lost: f32,
    last: Vec<(Entity, f32)>,
    replaced: u32,
    raiders: u32,
    /// Plates and kits a lost player took along.
    sunk_plates: u32,
    sunk_kits: u32,
    held: (u32, u32),
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Aid>();
            kit::keep_the_repair_log(app);
            kit::keep_the_fire_log(app);
        })
        .hold("between the gunships", 10.0)
        .act("plates under fire", 80.0, |world, beat| {
            fly(world, beat);
            shoot_at_the_player(world, beat);
            if beat.every(1.0) {
                plate_the_worst(world);
            }
            keep_the_books(world);
        })
        .check("plates were fitted under fire", |world| {
            let hits = world.resource::<kit::FireLog>().hull_hits;
            let log = world.resource::<kit::RepairLog>();
            let read = format!("{hits} hits on the hull; {}", log.read());
            kit::claim(hits > 100 && log.plates >= 12, read)
        })
        .act("kits under fire", 75.0, |world, beat| {
            fly(world, beat);
            shoot_at_the_player(world, beat);
            // A kit runs for 10 s, so most of these are refused.
            if beat.every(2.5) {
                use_a_kit(world);
            }
            keep_the_books(world);
        })
        .check("kits ran one at a time", |world| {
            let log = world.resource::<kit::RepairLog>();
            let running = log.refused.get("Running").copied().unwrap_or(0);
            let read = log.read();
            kit::claim(log.started >= 5 && running >= 5, read)
        })
        .act("both at once", 60.0, |world, beat| {
            fly(world, beat);
            shoot_at_the_player(world, beat);
            if beat.every(1.0) {
                plate_the_worst(world);
            }
            if beat.every(2.5) {
                use_a_kit(world);
            }
            keep_the_books(world);
        })
        .act("raiders join", 80.0, |world, beat| {
            fly(world, beat);
            kit::shoot(world, beat.t % 3.0 < 2.0);
            if beat.every(5.0) {
                let fresh = kit::refill_the_fight(world, "raider_", RAIDERS, |_, id, slot| {
                    let at = kit::shell_point(slot * 3 + 1, 8, Meters(1_500.0));
                    kit::ai_ship(id, "base/raider", Allegiance::Enemy, at)
                });
                world.resource_mut::<Aid>().raiders += fresh;
                kit::trim_the_wrecks(world, 10);
                kit::reload_the_fight(world, "player");
            }
            if beat.every(1.0) {
                plate_the_worst(world);
            }
            if beat.every(2.5) {
                use_a_kit(world);
            }
            keep_the_books(world);
        })
        .enter(|world| kit::fire_guns(world, "gunship_", |_, _| None))
        .check("repairs gave health back", |world| {
            let aid = world.resource::<Aid>();
            let read = format!(
                "{:.0} health lost and {:.0} given back, {} raiders met, {} ships replaced",
                aid.lost, aid.gained, aid.raiders, aid.replaced
            );
            kit::claim(aid.lost > 1_000.0 && aid.gained > 1_000.0, read)
        })
        .check("the hold paid for each repair", |world| {
            let (plates, kits) = (kit::on_hand(world, PLATE), kit::on_hand(world, KIT));
            let aid = world.resource::<Aid>();
            let log = world.resource::<kit::RepairLog>();
            // A running plate job has spent plates that no message has named.
            let running = the_player(world)
                .and_then(|player| world.get::<ShipRepairJobs>(player))
                .map_or(0, |jobs| {
                    jobs.0
                        .iter()
                        .map(|job| match &job.work {
                            RepairWorkType::Plates { spent, .. } => *spent,
                            RepairWorkType::Rebuild { .. } => 0,
                        })
                        .sum::<u32>()
                });
            let read = format!(
                "plates: {} in, {} fitted, {running} in open jobs, {} sunk, {plates} left; \
                 kits: {} in, {} used, {} sunk, {kits} left",
                aid.plates_in, log.plates, aid.sunk_plates, aid.kits_in, log.started, aid.sunk_kits
            );
            // A job on a ship that sank ends without a message, so only a run
            // with no lost ship can be held to the plate.
            let plates_right = aid.replaced > 0 || aid.plates_in == log.plates + running + plates;
            let kits_right = aid.kits_in == log.started + aid.sunk_kits + kits;
            kit::claim(plates_right && kits_right, read)
        })
        .hold("unloaded", 15.0)
        .enter(|world| {
            kit::hold_fire(world);
            kit::release(world, "main_drive");
            world.trigger(UnloadScenario);
        })
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn player(world: &World, id: &str) -> ScenarioObjectConfig {
    kit::armed_player(world, id, "base/patrol_picket", Meters3::ZERO)
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = vec![player(world, "player_0")];
    objects.extend((0..GUNSHIPS).map(|i| {
        let at = kit::shell_point(i, GUNSHIPS, STANDOFF);
        kit::gunship(world, &format!("gunship_{i}"), at, Meters3::ZERO, 0.0)
    }));
    kit::void_scene(world, NAME, objects)
}

/// Keep the player on the move inside the ring, and replace a lost one.
fn fly(world: &mut World, beat: Beat) {
    let Some(own) = the_player(world) else {
        let id = format!("player_{}", kit::next_number(world));
        let fresh = player(world, &id);
        kit::spawn(world, &fresh);
        let mut aid = world.resource_mut::<Aid>();
        aid.replaced += 1;
        (aid.sunk_plates, aid.sunk_kits) =
            (aid.sunk_plates + aid.held.0, aid.sunk_kits + aid.held.1);
        aid.held = (0, 0);
        mark(world, "the player was lost and is replaced");
        return;
    };
    let at = kit::centre_of(world, own).map_or(Vec3::ZERO, Meters3::get);
    // Away from the middle it turns back; near it, it wanders.
    let way = if at.length() > 250.0 {
        -at.normalize()
    } else {
        kit::dice_direction(beat.count(7.0))
    };
    set_look_rotation(world, Quat::from_rotation_arc(Vec3::NEG_Z, way));
    let slow = kit::velocity_of(world, own).dot(way) < 40.0;
    let on_line = kit::nose_of(world, own).dot(way) > 0.9;
    kit::drive(world, "main_drive", slow && on_line);
}

/// One gun of one gunship puts a short burst into one section, led by the
/// flight time of its rounds.
fn shoot_at_the_player(world: &mut World, beat: Beat) {
    let gunships = kit::hulls_named(world, "gunship_");
    kit::steady(world, &gunships);
    let n = beat.count(BURSTS);
    // The burst ends the beat, so the gun has followed the section by then.
    let fire = beat.t % BURSTS > BURSTS - BURST;
    let aims: Vec<Option<Vec3>> = gunships
        .iter()
        .map(|gunship| {
            let own = the_player(world)?;
            let sections = live_ship_sections(world, own);
            let section = *kit::pick(&sections, n, 1)?;
            let at = world.get::<GlobalTransform>(section)?.translation();
            let from = world.get::<GlobalTransform>(*gunship)?.translation();
            let far = Meters::from_engine(from.distance(at));
            let lead = kit::velocity_of(world, own) * (far.get() / ROUND_SPEED);
            Some(at + Meters3(lead).to_engine())
        })
        .collect();
    kit::aim_guns(world, "gunship_", |gunship, gun| {
        let mine = gunship == n as usize % GUNSHIPS as usize && gun == n as usize % kit::GUNS;
        aims[gunship].map(|at| (at, fire && mine))
    });
}

/// Fill the hold, writing down what goes in.
fn supply(world: &mut World, item: &str, least: u32) -> u32 {
    let before = kit::on_hand(world, item);
    kit::stock(world, &[item], least);
    kit::on_hand(world, item) - before
}

/// Queue plates on the section that has lost the most.
fn plate_the_worst(world: &mut World) {
    let came = supply(world, PLATE, 15);
    world.resource_mut::<Aid>().plates_in += came;
    let mut dented: Vec<(f32, String)> = kit::section_ids(world)
        .into_iter()
        .filter_map(|id| {
            let (health, max) = kit::own_health(world, &id)?;
            (health > 0.0 && health < max).then_some((max - health, id))
        })
        .collect();
    dented.sort_by(|a, b| b.0.total_cmp(&a.0));
    // The worst one may be under repair already.
    for (short, id) in dented {
        match kit::repair_with_plates(world, &id) {
            Ok(_) => break,
            Err(why) => debug!("no plates on '{id}', {short:.0} short: {why}"),
        }
    }
}

/// Ask for a repair kit, as the hold's Use button does.
fn use_a_kit(world: &mut World) {
    let came = supply(world, KIT, 3);
    world.resource_mut::<Aid>().kits_in += came;
    if let Some(ship) = the_player(world) {
        world.write_message(ConsumableUseRequest {
            ship,
            item: KIT.into(),
        });
    }
}

/// Add up what each section gained and lost since the last frame.
fn keep_the_books(world: &mut World) {
    let Some(own) = the_player(world) else {
        return;
    };
    let now: Vec<(Entity, f32)> = live_ship_sections(world, own)
        .into_iter()
        .filter_map(|section| Some((section, world.get::<Health>(section)?.current)))
        .collect();
    let held = (kit::on_hand(world, PLATE), kit::on_hand(world, KIT));
    let mut aid = world.resource_mut::<Aid>();
    let last = std::mem::take(&mut aid.last);
    for (section, health) in &now {
        let Some((_, before)) = last.iter().find(|(known, _)| known == section) else {
            continue;
        };
        aid.gained += (health - before).max(0.0);
        aid.lost += (before - health).max(0.0);
    }
    aid.last = now;
    aid.held = held;
}
