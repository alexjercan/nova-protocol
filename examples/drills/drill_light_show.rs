//! drill_light_show: every light the game will take, and then the switch.
//!
//! Hulls and rocks stand in a hall of authored lamps while flashes are asked
//! for hundreds of times a second. The lamps grow from none to 120, four of
//! them cast shadows, and the graphics budget is changed under all of it, at
//! last on every other frame. It is after the cost per light and per shadow
//! map, the cost of a refused flash, and what a live budget change rebuilds
//! (render target, camera stack, particles).

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill};
use nova_protocol::{nova_debug::harness::pose_camera, prelude::*};

const NAME: &str = "drill_light_show";
const HULLS: u32 = 14;
const ROCKS: u32 = 10;
const LAMPS: u32 = 120;
/// Lamps with a shadow map: six faces each, every frame.
const SHADOW_LAMPS: u32 = 4;
/// Flash requests in one frame of the loudest act.
const FLASHES: u32 = 40;
/// Longer than any flash asked for here burns.
const FLASH_SECS: f32 = 0.4;

fn main() -> AppExit {
    Drill::new(NAME, Boot::scene(scene))
        .hold("the hall dark", 20.0)
        .enter(|world| {
            set_budget(world, GraphicsQuality::High);
            pose_camera(world, Meters3::new(0.0, 350.0, 900.0), Meters3::ZERO);
        })
        .act("flashes over the cap", 40.0, |world, beat| {
            flash(world, beat.frame, FLASHES);
        })
        .check("the flash cap held", |world| {
            let lit = lit_slots(world);
            let cap = light_cap(world);
            let read = format!("{lit} lit, {cap} allowed");
            kit::claim(lit <= cap, read)
        })
        .act("the lamps come on", 60.0, |world, beat| {
            if beat.every(0.5) {
                light_a_lamp(world, beat.count(0.5), false);
            }
        })
        .act("lamps with shadows and flashes", 50.0, |world, beat| {
            if beat.every(5.0) && beat.count(5.0) < SHADOW_LAMPS {
                light_a_lamp(world, LAMPS + beat.count(5.0), true);
            }
            flash(world, beat.frame, FLASHES / 4);
        })
        .act("the budget changes each second", 40.0, |world, beat| {
            if beat.every(1.0) {
                let tiers = GraphicsQuality::ALL;
                set_budget(world, tiers[beat.count(1.0) as usize % tiers.len()]);
            }
            flash(world, beat.frame, FLASHES / 4);
        })
        .act("the budget flickers", 30.0, |world, beat| {
            let tiers = GraphicsQuality::ALL;
            set_budget(world, tiers[(beat.frame / 2) as usize % tiers.len()]);
            flash(world, beat.frame, 4);
        })
        .hold("the lamps go out", 45.0)
        .enter(|world| {
            set_budget(world, GraphicsQuality::High);
            let lamps = lamps(world);
            mark(world, format!("{} lamps put out", lamps.len()));
            for lamp in lamps {
                world.despawn(lamp);
            }
        })
        .check("the hall is dark again", |world| {
            let lit = lit_slots(world);
            let lamps = lamps(world).len();
            let read = format!("{lit} flashes and {lamps} lamps");
            kit::claim(lit + lamps == 0, read)
        })
        .hold("unloaded", 20.0)
        .enter(|world| world.trigger(UnloadScenario))
        .check("the unload left nothing", kit::nothing_left)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    let mut objects: Vec<_> = (0..HULLS)
        .map(|i| {
            let at = Meters3::new(
                ((i % 7) as f32 - 3.0) * 160.0,
                0.0,
                ((i / 7) as f32 - 0.5) * 300.0,
            );
            kit::drifter(&format!("hull_{i}"), "base/light_freighter", at)
        })
        .collect();
    objects.extend((0..ROCKS).map(|i| {
        kit::rock(
            world,
            &format!("rock_{i}"),
            Meters3::new((i as f32 - 4.5) * 150.0, -180.0, 0.0),
            Meters(14.0),
            MetersPerSecond3::ZERO,
        )
    }));
    kit::void_scene(world, NAME, objects)
}

fn hue(n: u32) -> Color {
    Color::hsl(kit::dice(n, 7) * 360.0, 0.9, 0.6)
}

/// Ask for `count` flashes at places of this frame's own.
fn flash(world: &mut World, frame: u32, count: u32) {
    for i in 0..count {
        let n = frame.wrapping_mul(64) + i;
        let at = Meters3(kit::dice_direction(n) * Vec3::new(550.0, 120.0, 250.0));
        world.trigger(LightFlash {
            at: at.to_engine(),
            color: hue(n),
            peak_intensity: 4.0e6,
            range: Meters(400.0).to_engine(),
            duration: FLASH_SECS * (0.5 + 0.5 * kit::dice(n, 8)),
        });
    }
}

fn light_a_lamp(world: &mut World, n: u32, shadows: bool) {
    let at = Vec3::new(
        (kit::dice(n, 1) - 0.5) * 1_200.0,
        60.0 + 140.0 * kit::dice(n, 2),
        (kit::dice(n, 3) - 0.5) * 700.0,
    );
    let id = format!("lamp_{n}");
    let lamp = ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            name: id.clone(),
            id,
            position: Meters3(at),
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Light(LightConfig::Point {
            intensity: 2.0e6,
            range: Meters(500.0),
            radius: Meters(1.0),
            model: None,
            color: hue(n),
            shadows,
        }),
    };
    kit::spawn(world, &lamp);
}

/// Every lamp the drill lit and has not put out.
fn lamps(world: &mut World) -> Vec<Entity> {
    world
        .query_filtered::<(Entity, &EntityId), With<PointLight>>()
        .iter(world)
        .filter(|(_, id)| id.0.starts_with("lamp_"))
        .map(|(lamp, _)| lamp)
        .collect()
}

fn set_budget(world: &mut World, quality: GraphicsQuality) {
    world.insert_resource(GraphicsBudget::for_quality(quality));
}
