//! drill_resize_storm: the window resized without pause, to sizes no player
//! would pick.
//!
//! Each new size rebuilds the swapchain, the depth and post-process targets
//! and the whole UI layout. The drill takes it from a slow drag to a new size
//! every tenth of a second, then to slivers, ribbons and odd pixel counts,
//! with a pane open and with the scale factor moving too. What it is after is
//! textures that pile up between two sizes, a target with no area, and layout
//! that does not come back.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::{prelude::*, window::PrimaryWindow};
use drill::{kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

/// The size every drill is measured at.
const FULL: (f32, f32) = (1920.0, 1080.0);
/// Sizes a player's window can really have.
const COMMON: [(f32, f32); 8] = [
    (1280.0, 720.0),
    (1920.0, 1080.0),
    (1024.0, 768.0),
    (2560.0, 1080.0),
    (640.0, 600.0),
    (1080.0, 1920.0),
    (1366.0, 768.0),
    (3440.0, 1440.0),
];
/// Under the minimum the window asks the desktop for. A UI target narrower
/// than about 24 px is a known crash of the UI renderer, so the least is 64.
const TINY: [(f32, f32); 6] = [
    (64.0, 64.0),
    (320.0, 200.0),
    (100.0, 75.0),
    (65.0, 127.0),
    (200.0, 64.0),
    (333.0, 111.0),
];
/// Ribbons: one side many times the other.
const RIBBONS: [(f32, f32); 6] = [
    (2560.0, 64.0),
    (64.0, 1440.0),
    (3840.0, 200.0),
    (200.0, 2160.0),
    (1919.0, 101.0),
    (97.0, 1079.0),
];
/// Desktop scale factors the storm moves through.
const SCALES: [f32; 5] = [1.0, 2.0, 0.75, 1.5, 3.0];

fn main() -> AppExit {
    Drill::new(
        "drill_resize_storm",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/bounty_hunter",
            save: false,
        },
    )
    .act("1920 by 1080", 25.0, kit::watch_the_nodes)
    .enter(|world| {
        *world.resource_mut::<WindowModeSetting>() = WindowModeSetting::Windowed;
        resize(world, FULL);
    })
    .act("a slow drag", 40.0, |world, beat| {
        let wave = |rate: f32| (beat.t * rate).sin() * 0.5 + 0.5;
        resize(
            world,
            (800.0 + 1120.0 * wave(0.5), 600.0 + 480.0 * wave(0.8)),
        );
    })
    .act("a new size every tenth of a second", 45.0, |world, beat| {
        if beat.every(0.1) {
            resize(world, COMMON[beat.count(0.1) as usize % COMMON.len()]);
        }
    })
    .act("tiny", 40.0, |world, beat| {
        if beat.every(0.5) {
            resize(world, TINY[beat.count(0.5) as usize % TINY.len()]);
        }
    })
    .act("ribbons", 40.0, |world, beat| {
        if beat.every(0.5) {
            resize(world, RIBBONS[beat.count(0.5) as usize % RIBBONS.len()]);
        }
    })
    .act("an open pane through all of it", 45.0, |world, beat| {
        if beat.every(4.0) {
            let pane = match beat.count(4.0) % 3 {
                0 => InterfacePaneType::Map,
                1 => InterfacePaneType::Hull,
                _ => InterfacePaneType::Inventory,
            };
            kit::open_pane(world, pane);
        }
        if beat.every(0.25) {
            let n = beat.count(0.25) as usize;
            let list: &[(f32, f32)] = match n % 3 {
                0 => &COMMON,
                1 => &TINY,
                _ => &RIBBONS,
            };
            resize(world, list[(n / 3) % list.len()]);
        }
    })
    .act("the scale factor moves too", 40.0, |world, beat| {
        if beat.every(0.5) {
            let n = beat.count(0.5) as usize;
            let factor = SCALES[n % SCALES.len()];
            let (width, height) = COMMON[n % COMMON.len()];
            scale(world, Some(factor));
            // The screen keeps its pixels when the factor moves. At 3440 by
            // 1440 logical pixels a factor of 3 asks for 10320 by 4320, which
            // an 8 GB card cannot hold.
            resize(world, (width / factor, height / factor));
        }
    })
    .enter(|world| kit::show(world, PauseStates::Unpaused))
    .act("1920 by 1080 again", 40.0, |world, beat| {
        if beat.every(2.0) {
            resize(world, FULL);
        }
    })
    .enter(|world| {
        scale(world, None);
        kit::show(world, PauseStates::Unpaused);
        resize(world, FULL);
        mark(world, "asked for 1920 by 1080");
    })
    .check("every camera draws to an area", |world| {
        let sizes: Vec<Option<UVec2>> = world
            .query::<&Camera>()
            .iter(world)
            .filter(|camera| camera.is_active)
            .map(Camera::physical_target_size)
            .collect();
        let read = format!("active cameras draw to {sizes:?}");
        let drawn = |size: &Option<UVec2>| size.is_none_or(|size| size.min_element() > 0);
        kit::claim(!sizes.is_empty() && sizes.iter().all(drawn), read)
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// Ask for a window of `size` logical pixels. A tiling desktop may refuse.
fn resize(world: &mut World, (width, height): (f32, f32)) {
    if let Ok(mut window) = world
        .query_filtered::<&mut Window, With<PrimaryWindow>>()
        .single_mut(world)
    {
        window.resolution.set(width, height);
    }
}

/// Pretend the desktop has the scale factor `factor`, or give its own back.
fn scale(world: &mut World, factor: Option<f32>) {
    if let Ok(mut window) = world
        .query_filtered::<&mut Window, With<PrimaryWindow>>()
        .single_mut(world)
    {
        window.resolution.set_scale_factor_override(factor);
    }
}
