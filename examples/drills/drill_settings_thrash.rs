//! drill_settings_thrash: graphics, render scale, UI scale and volumes changed
//! every few frames.
//!
//! A player moves one slider once. Here the render target is resized, the
//! whole UI is laid out again and every sound is mixed again many times a
//! second. The settings are also written to disk when they change, and every
//! change here is one. What it is after is a render target that is not freed,
//! pipelines built for each scale, a full relayout, and a disk write on the
//! frame.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};

/// Every UI scale the Interface tab offers.
const UI_SCALES: [UiScaleSetting; 4] = [
    UiScaleSetting::Small,
    UiScaleSetting::Huge,
    UiScaleSetting::Normal,
    UiScaleSetting::Large,
];
/// The least render scale the sweep asks for. The menu's own floor is Low.
const LEAST_RENDER_SCALE: f32 = 0.1;
/// The tabs of the Settings screen.
const TABS: [&str; 4] = [
    "Settings Tab: Audio",
    "Settings Tab: Graphics",
    "Settings Tab: Controls",
    "Settings Tab: Interface",
];

/// The settings the drill found.
#[derive(Resource)]
struct Found {
    graphics: GraphicsBudget,
    ui_scale: UiScaleSetting,
    volumes: [f32; 4],
}

fn main() -> AppExit {
    Drill::new(
        "drill_settings_thrash",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/bounty_hunter",
            save: false,
        },
    )
    .act("as the player left them", 25.0, kit::watch_the_nodes)
    .enter(|world| {
        let found = Found {
            graphics: *world.resource::<GraphicsBudget>(),
            ui_scale: *world.resource::<UiScaleSetting>(),
            volumes: volumes(world),
        };
        world.insert_resource(found);
    })
    .act("graphics presets, ten a second", 45.0, |world, beat| {
        if beat.every(0.1) {
            preset(world, beat.count(0.1));
        }
    })
    .act("render scale, every frame", 45.0, |world, beat| {
        let sweep = (beat.t * 0.7).sin().abs();
        let scale = LEAST_RENDER_SCALE + (1.0 - LEAST_RENDER_SCALE) * sweep;
        world.resource_mut::<GraphicsBudget>().render_scale = scale;
    })
    .act("UI scale over an open pane", 45.0, |world, beat| {
        if beat.every(5.0) {
            let pane = if beat.count(5.0) % 2 == 0 {
                InterfacePaneType::Hull
            } else {
                InterfacePaneType::Research
            };
            kit::open_pane(world, pane);
        }
        if beat.every(0.2) {
            ui_scale(world, beat.count(0.2));
        }
    })
    .enter(put_the_settings_back)
    .act("volumes, every frame", 30.0, |world, beat| {
        set_volumes(world, [0, 1, 2, 3].map(|lane| kit::dice(beat.frame, lane)));
    })
    .enter(|world| {
        put_the_settings_back(world);
        kit::show(world, PauseStates::Unpaused);
        kit::go_to_open_space(world);
    })
    .act("everything at once in a fight", 60.0, |world, beat| {
        if beat.every(25.0) {
            kit::fire_encounter(world, "base/ambush");
        }
        if beat.every(2.0) {
            kit::sh(world, "repair @player");
        }
        kit::shoot(world, beat.t % 3.0 < 2.0);
        if beat.every(0.15) {
            let n = beat.count(0.15);
            preset(world, n);
            ui_scale(world, n / 3);
            set_volumes(world, [0, 1, 2, 3].map(|lane| kit::dice(n, lane)));
        }
    })
    .enter(|world| {
        kit::sh(world, "cheats enable");
    })
    .act("the Settings screen itself", 35.0, |world, beat| {
        if beat.every(0.2) {
            kit::show(world, PauseStates::Paused);
            let n = beat.count(0.2);
            kit::press(world, "Pause Settings Button");
            kit::press(world, TABS[n as usize % TABS.len()]);
            let tier = GraphicsQuality::ALL[n as usize % GraphicsQuality::ALL.len()];
            kit::press(world, &format!("Graphics {}", tier.label()));
        }
    })
    .enter(kit::hold_fire)
    .act("as the player left them, again", 40.0, |world, beat| {
        if beat.every(1.0) {
            kit::press(world, "Pause Settings Back Button");
            kit::show(world, PauseStates::Unpaused);
        }
    })
    .enter(|world| {
        put_the_settings_back(world);
        mark(world, "the settings are put back");
    })
    .check("the settings stay where they are put", |world| {
        let found = world.resource::<Found>();
        let graphics = *world.resource::<GraphicsBudget>();
        let ui_scale = *world.resource::<UiScaleSetting>();
        let read = format!("{graphics:?}, {ui_scale:?}, {:?}", volumes(world));
        let same = graphics == found.graphics
            && ui_scale == found.ui_scale
            && volumes(world) == found.volumes;
        kit::claim(same, read)
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

fn preset(world: &mut World, n: u32) {
    let tier = GraphicsQuality::ALL[n as usize % GraphicsQuality::ALL.len()];
    *world.resource_mut::<GraphicsBudget>() = GraphicsBudget::for_quality(tier);
}

fn ui_scale(world: &mut World, n: u32) {
    *world.resource_mut::<UiScaleSetting>() = UI_SCALES[n as usize % UI_SCALES.len()];
}

/// The four volumes: master, world, interface and music.
fn volumes(world: &World) -> [f32; 4] {
    [
        world.resource::<MasterVolume>().0,
        world.resource::<WorldVolume>().0,
        world.resource::<InterfaceVolume>().0,
        world.resource::<MusicVolume>().0,
    ]
}

fn set_volumes(world: &mut World, [master, effects, interface, music]: [f32; 4]) {
    world.resource_mut::<MasterVolume>().0 = master;
    world.resource_mut::<WorldVolume>().0 = effects;
    world.resource_mut::<InterfaceVolume>().0 = interface;
    world.resource_mut::<MusicVolume>().0 = music;
}

fn put_the_settings_back(world: &mut World) {
    let Some(found) = world.get_resource::<Found>() else {
        return;
    };
    let (graphics, ui_scale, volumes) = (found.graphics, found.ui_scale, found.volumes);
    *world.resource_mut::<GraphicsBudget>() = graphics;
    *world.resource_mut::<UiScaleSetting>() = ui_scale;
    set_volumes(world, volumes);
}
