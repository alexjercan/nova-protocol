//! drill_mining_kinds: every kind of rock under the mining beams.
//!
//! Five rocks stand in a ring, one of each kind. First a crewed tug mines each
//! rock into its own hold. Then crewless rigs cut the same kinds and the ore
//! comes out in canisters. Then a short and a long beam back away from each
//! rock until neither reaches it. At last every tug makes the round of all
//! five rocks. A cut corner pays one ore of the rock's own kind, and a plain
//! rock pays nothing, so corners and ore have to agree to the last unit.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill};
use nova_probe::fixtures::prelude::SectionSpec;
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_mining_kinds";
const KINDS: [&str; 5] = ["rock", "metal", "ice", "carbon", "plain"];
const RING: f32 = 600.0;
/// Nominal: the surface stands about 100 m out.
const RADIUS: Meters = Meters(25.0);
/// From a rig to the middle of its rock.
const STANDOFF: f32 = 225.0;
/// Seconds a tug has for one rock of the round.
const LEG: f32 = 70.0;
/// The last seconds of an act, when the beams are off and the ore settles.
const SETTLE: f32 = 8.0;

#[derive(Resource, Default)]
struct Yard {
    /// The number the standing rocks carry.
    turn: u32,
    /// Ore taken out of the holds in this act, by tug and item.
    stored: BTreeMap<(String, String), u32>,
    /// The farthest rock each beam met, meters.
    met: BTreeMap<&'static str, f32>,
}

impl Yard {
    fn stored_of(&self, item: &str) -> u32 {
        self.stored
            .iter()
            .filter(|((_, stored), _)| stored == item)
            .map(|(_, count)| count)
            .sum()
    }
}

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Yard>();
            kit::keep_the_mine_log(app);
        })
        .hold("five kinds of rock", 8.0)
        .enter(|world| {
            pose_camera(world, Meters3::new(0.0, 1_500.0, 1_500.0), Meters3::ZERO);
        })
        .act("a tug at every kind", 80.0, |world, beat| {
            for (i, kind) in KINDS.iter().enumerate() {
                mine(world, kind, i, beat.t < 80.0 - SETTLE);
            }
            store(world, beat);
        })
        .enter(new_act)
        .check("each hold took one ore for each corner", |world| {
            let yard = world.resource::<Yard>();
            let log = world.resource::<kit::MineLog>();
            let table: Vec<(u32, u32)> = kit::ORES
                .iter()
                .map(|(kind, item)| (log.cut_of(kind), yard.stored_of(item)))
                .collect();
            let read = format!("corners and ore by kind {table:?}");
            let ok = table
                .iter()
                .all(|(cut, stored)| *cut >= 50 && cut == stored);
            kit::claim(ok, read)
        })
        .check("a plain rock is cut and pays nothing", |world| {
            let yard = world.resource::<Yard>();
            let cut = world.resource::<kit::MineLog>().cut_of("plain");
            let paid: u32 = yard
                .stored
                .iter()
                .filter(|((tug, _), _)| tug == "tug_plain")
                .map(|(_, count)| count)
                .sum();
            kit::claim(cut >= 50 && paid == 0, format!("{cut} corners, {paid} ore"))
        })
        .act("rigs pay in canisters", 70.0, |world, beat| {
            for i in 0..KINDS.len() {
                rig(world, i, beat.t, beat.t < 70.0 - SETTLE);
            }
            // The next canister waits until the last is out of its way.
            if beat.every(0.5) {
                clear_canisters(world);
            }
        })
        .enter(new_act)
        .check("the canisters hold what the rigs cut", |world| {
            let log = world.resource::<kit::MineLog>();
            let table: Vec<(u32, u32)> = kit::ORES
                .iter()
                .map(|(kind, item)| {
                    let crated = log.crated.get(*item).copied().unwrap_or(0);
                    (log.cut_of(kind), crated)
                })
                .collect();
            let straight: u32 = log.held.values().sum();
            let read =
                format!("corners and crated ore by kind {table:?}, {straight} straight to a hold");
            let ok = table
                .iter()
                .all(|(cut, crated)| *cut >= 50 && cut == crated);
            kit::claim(ok && straight == 0, read)
        })
        .act("two beams back away", 72.0, back_away)
        .enter(new_act)
        .check("the long beam reaches farther", |world| {
            let met = &world.resource::<Yard>().met;
            let short = met.get("short").copied().unwrap_or(0.0);
            let long = met.get("long").copied().unwrap_or(0.0);
            let missed = world.resource::<kit::MineLog>().missed;
            let read = format!("{short:.0} m and {long:.0} m, {missed} pulses met nothing");
            let ok = (60.0..=101.0).contains(&short) && (110.0..=161.0).contains(&long);
            kit::claim(ok && missed > 0, read)
        })
        .act("the round of all rocks", 5.0 * LEG, |world, beat| {
            let leg = beat.count(LEG) as usize;
            let on = beat.t < 5.0 * LEG - SETTLE;
            for (i, kind) in KINDS.iter().enumerate() {
                mine(world, kind, (i + leg) % KINDS.len(), on);
            }
            store(world, beat);
        })
        .enter(|world| {
            new_act(world);
            // The rigs and the pairs would stand in the way of the tugs.
            for i in 0..KINDS.len() {
                let above = rock_at(i) + Meters3::new(0.0, 1_200.0, 0.0);
                stand(world, "rig_", i, above + Meters3::new(0.0, 200.0, 0.0));
                stand(world, "pair_", i, above);
            }
        })
        .check("every tug brought every ore", |world| {
            let yard = world.resource::<Yard>();
            let kinds: Vec<usize> = KINDS
                .iter()
                .map(|kind| {
                    let tug = format!("tug_{kind}");
                    yard.stored.keys().filter(|(name, _)| *name == tug).count()
                })
                .collect();
            let read = format!("kinds of ore by tug {kinds:?}");
            kit::claim(kinds.iter().all(|kinds| *kinds == kit::ORES.len()), read)
        })
        .check("the books of every tug agree", |world| {
            let yard = world.resource::<Yard>();
            let log = world.resource::<kit::MineLog>();
            let mut ore = 0;
            let mut wrong = Vec::new();
            for tug in KINDS.map(|kind| format!("tug_{kind}")) {
                for (kind, item) in kit::ORES {
                    let cut = log.cut_by(&tug, kind);
                    let key = (tug.clone(), item.to_string());
                    let stored = yard.stored.get(&key).copied().unwrap_or(0);
                    ore += stored;
                    if cut != stored {
                        wrong.push(format!("{tug} {kind}: {cut} cut, {stored} stored"));
                    }
                }
            }
            kit::claim(
                ore > 400 && wrong.is_empty(),
                format!("{ore} ore, wrong {wrong:?}"),
            )
        })
        .hold("unloaded", 12.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

/// From the middle of the ring to rock `i`.
fn spoke(i: usize) -> Vec3 {
    Quat::from_rotation_y(i as f32 * std::f32::consts::TAU / KINDS.len() as f32) * Vec3::Z
}

fn rock_at(i: usize) -> Meters3 {
    Meters3(spoke(i) * RING)
}

fn tug_home(i: usize) -> Meters3 {
    rock_at(i) + Meters3(spoke(i) * 400.0)
}

/// Put the hull of kind `i` whose name starts with `prefix` at rest at `at`.
fn stand(world: &mut World, prefix: &str, i: usize, at: Meters3) {
    if let Some(hull) = kit::hull_named(world, &format!("{prefix}{}", KINDS[i])) {
        kit::place(world, hull, at, Quat::IDENTITY, MetersPerSecond3::ZERO);
    }
}

fn rock_id(i: usize, turn: u32) -> String {
    format!("vein_{}_{turn}", KINDS[i])
}

fn vein(world: &World, i: usize, turn: u32) -> ScenarioObjectConfig {
    kit::rock_of(world, &rock_id(i, turn), KINDS[i], rock_at(i), RADIUS)
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects = Vec::new();
    for (i, kind) in KINDS.iter().enumerate() {
        objects.push(vein(world, i, 0));
        objects.push(kit::ai_ship(
            &format!("tug_{kind}"),
            "base/mining_tug",
            Allegiance::Neutral,
            tug_home(i),
        ));
        objects.push(kit::drifter(
            &format!("rig_{kind}"),
            "base/mining_tug",
            rock_at(i) + Meters3(spoke(i) * -STANDOFF),
        ));
        // Clear of everything until its act.
        let specs = [
            SectionSpec::new("controller", "base/basic_controller_section", Vec3::ZERO),
            SectionSpec::new("arm", "base/reinforced_hull_section", Vec3::X),
            SectionSpec::new("short", "base/mining_beam_section", Vec3::NEG_Z),
            SectionSpec::new(
                "long",
                "base/long_mining_beam_section",
                Vec3::new(1.0, 0.0, -1.0),
            ),
        ];
        objects.push(kit::built_ship(
            world,
            &format!("pair_{kind}"),
            Allegiance::Neutral,
            SpaceshipController::None,
            rock_at(i) + Meters3::new(0.0, 600.0, 0.0),
            &specs,
        ));
    }
    kit::void_scene(world, NAME, objects)
}

/// Whole rocks, empty holds and new books.
fn new_act(world: &mut World) {
    for hull in kit::hulls_named(world, "tug_") {
        cancel_ship_order(world, hull);
        kit::empty_the_hold(world, hull);
    }
    let hulls = kit::hulls_named(world, "");
    kit::pull::<MiningSectionMarker, _>(world, &hulls, MiningSectionHeld(false));
    clear_canisters(world);
    for rock in kit::all::<Or<(With<AsteroidMarker>, With<CarvedChunkMarker>)>>(world) {
        world.despawn(rock);
    }
    let turn = world.resource::<Yard>().turn + 1;
    for i in 0..KINDS.len() {
        // A tug that still holds beside its rock would be inside the new one.
        stand(world, "tug_", i, tug_home(i));
        let rock = vein(world, i, turn);
        kit::spawn(world, &rock);
    }
    world.insert_resource(Yard { turn, ..default() });
    world.insert_resource(kit::MineLog::default());
}

fn clear_canisters(world: &mut World) {
    for canister in kit::all::<With<CargoCanister>>(world) {
        world.despawn(canister);
    }
}

/// Keep the tug of `kind` on the order to mine rock `i`, or take it off.
fn mine(world: &mut World, kind: &str, i: usize, on: bool) {
    let Some(tug) = kit::hull_named(world, &format!("tug_{kind}")) else {
        return;
    };
    if !on {
        cancel_ship_order(world, tug);
        return;
    }
    let name = rock_id(i, world.resource::<Yard>().turn);
    let under_way = world
        .get::<ShipHelmOrder>(tug)
        .is_some_and(|order| order.key == name);
    if under_way {
        return;
    }
    if let Some(rock) = kit::body_named(world, &name) {
        kit::helm(world, tug, &name, ShipOrderDirective::Mine { rock });
    }
}

/// Every second the holds are emptied into the books, so none is ever full.
fn store(world: &mut World, beat: Beat) {
    if !beat.every(1.0) {
        return;
    }
    for hull in kit::hulls_named(world, "tug_") {
        let name = world
            .get::<EntityId>(hull)
            .map_or_else(String::new, |id| id.0.clone());
        for (item, count) in kit::empty_the_hold(world, hull) {
            let mut yard = world.resource_mut::<Yard>();
            *yard.stored.entry((name.clone(), item)).or_default() += count;
        }
    }
    if beat.every(20.0) {
        let stored = world.resource::<Yard>().stored.values().sum::<u32>();
        mark(world, format!("{stored} ore stored"));
    }
}

/// Hold rig `i` before its rock and swing it slowly, so each pulse finds rock.
fn rig(world: &mut World, i: usize, t: f32, on: bool) {
    let Some(hull) = kit::hull_named(world, &format!("rig_{}", KINDS[i])) else {
        return;
    };
    let phase = t * 0.5 + i as f32;
    let swing =
        Quat::from_rotation_y(phase.sin() * 0.2) * Quat::from_rotation_x(phase.cos() * 0.15);
    kit::place(
        world,
        hull,
        rock_at(i) + Meters3(spoke(i) * -STANDOFF),
        Quat::from_rotation_arc(Vec3::NEG_Z, spoke(i)) * swing,
        MetersPerSecond3::ZERO,
    );
    kit::pull::<MiningSectionMarker, _>(world, &[hull], MiningSectionHeld(on));
}

/// The pairs stand over their rocks and move out by 20 m every 6 s.
fn back_away(world: &mut World, beat: Beat) {
    let out = 120.0 + beat.count(6.0) as f32 * 20.0;
    let mut hulls = Vec::new();
    for (i, kind) in KINDS.iter().enumerate() {
        let Some(hull) = kit::hull_named(world, &format!("pair_{kind}")) else {
            continue;
        };
        // Round the axis of the beam, so that the two cut a ring.
        let turn =
            Quat::from_rotation_arc(Vec3::NEG_Z, Vec3::NEG_Y) * Quat::from_rotation_z(beat.t * 0.4);
        let at = rock_at(i) + Meters3::new(0.0, out, 0.0);
        kit::place(world, hull, at, turn, MetersPerSecond3::ZERO);
        hulls.push(hull);
    }
    kit::pull::<MiningSectionMarker, _>(world, &hulls, MiningSectionHeld(true));
    if beat.every(0.5) {
        clear_canisters(world);
    }
    // The hit is as old as the last frame, so a step out must not be under it.
    if beat.t % 6.0 < 0.5 {
        return;
    }
    for hull in hulls {
        for name in ["short", "long"] {
            let Some(beam) = kit::part_named(world, hull, name) else {
                continue;
            };
            let (Some(hit), Some(frame)) = (
                world.get::<MiningBeamHit>(beam),
                world.get::<GlobalTransform>(beam),
            ) else {
                continue;
            };
            // The beam leaves the front face, half a cell before the middle.
            let far = Meters::from_engine(hit.at.distance(frame.translation()) - 0.5).get();
            let met = &mut world.resource_mut::<Yard>().met;
            let farthest = met.entry(name).or_default();
            *farthest = farthest.max(far);
        }
    }
}
