//! drill_rebind_keys: every key of the controls moved, tried and put back.
//!
//! The settings screen takes a new key for every row, group after group, and
//! is offered taken keys in between. Then actions are bound at the command
//! shell and flown: the new key must work and the old one must not. The table
//! is read back by a second app that starts on the same settings file, and in
//! the end it is reset row by row and all at once, and flown again.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use avian3d::prelude::{AngularVelocity, LinearVelocity, Rotation};
use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_input::prelude::*;
use nova_protocol::prelude::*;

/// Keys that no debug tool and no fixed chord of the game listens to.
const KEYS: [KeyCode; 36] = [
    KeyCode::KeyJ,
    KeyCode::KeyK,
    KeyCode::KeyL,
    KeyCode::KeyU,
    KeyCode::KeyI,
    KeyCode::KeyO,
    KeyCode::KeyP,
    KeyCode::KeyY,
    KeyCode::KeyH,
    KeyCode::KeyN,
    KeyCode::KeyB,
    KeyCode::KeyV,
    KeyCode::KeyT,
    KeyCode::KeyZ,
    KeyCode::KeyX,
    KeyCode::KeyC,
    KeyCode::KeyR,
    KeyCode::KeyF,
    KeyCode::KeyG,
    KeyCode::KeyE,
    KeyCode::KeyQ,
    KeyCode::KeyA,
    KeyCode::KeyS,
    KeyCode::KeyD,
    KeyCode::KeyW,
    KeyCode::KeyM,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
    KeyCode::Digit0,
];

/// The actions whose effect can be read off the ship or the screen. The two
/// rolls stand apart: the hull goes on following the look after the key is up,
/// and that would read as an answer to the next key.
const FLOWN: [&str; 6] = [
    "roll_left",
    "main_drive",
    "autopilot_stop",
    "roll_right",
    "hud_cinematic",
    "interface_toggle",
];

/// Seconds between two steps at the settings screen.
const STEP: f32 = 0.2;
/// Seconds one action is flown for.
const FLOWN_FOR: f32 = 3.0;

type Table = BTreeMap<String, BindingSpec>;

#[derive(Resource, Default)]
struct Ledger {
    /// Every action as it was registered.
    defaults: Vec<ActionBinding>,
    /// The row at the settings screen, the step it is at, and what is pressed.
    row: u32,
    stage: u32,
    held: Option<KeyCode>,
    before: Table,
    moved: u32,
    refused: u32,
    faults: Vec<String>,
    /// The key an action was taken off, and the reading before a press.
    old: Option<KeyCode>,
    reading: f32,
    /// Per flown action: presses that worked.
    worked: BTreeMap<&'static str, u32>,
    silent: u32,
    restarts: u32,
    resets: u32,
    wiped: u32,
}

fn main() -> AppExit {
    Drill::new("drill_rebind_keys", Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Ledger>();
            // A harness run has no settings store. This run has its own profile,
            // so it can keep one. Vsync stays off: the run is not paced.
            app.insert_resource(VsyncSetting::Off);
            SettingsStorePlugin {
                access: SettingsStoreAccess::ReadWrite,
                root: None,
            }
            .build(app);
        })
        .act("every row at the settings screen", 120.0, rebind_the_rows)
        .enter(|world| {
            let defaults = world.resource::<InputBindings>().iter().cloned().collect();
            world.resource_mut::<Ledger>().defaults = defaults;
        })
        .check("every row takes a new key", |world| {
            let rows = desk_rows(world).len() as u32;
            let ledger = world.resource::<Ledger>();
            faultless(
                ledger,
                rows >= 30 && ledger.moved >= rows,
                format!("{} rows moved of {rows}", ledger.moved),
            )
        })
        .check("a taken key is refused", |world| {
            let ledger = world.resource::<Ledger>();
            faultless(
                ledger,
                ledger.refused >= 15,
                format!("{} taken keys refused", ledger.refused),
            )
        })
        .act("the new keys flown", 90.0, |world, beat| {
            fly_the_keys(world, beat, true);
        })
        .enter(|world| {
            let_go(world);
            kit::show(world, PauseStates::Unpaused);
        })
        .check("new keys work and old ones do not", |world| {
            let ledger = world.resource::<Ledger>();
            faultless(
                ledger,
                FLOWN.iter().all(|name| ledger.worked.get(name) >= Some(&3)) && ledger.silent >= 20,
                format!(
                    "worked {:?}, old keys silent {}",
                    ledger.worked, ledger.silent
                ),
            )
        })
        .act("the settings started again", 45.0, start_again)
        .enter(|world| {
            let_go(world);
            kit::show(world, PauseStates::Unpaused);
        })
        .check("a restart keeps the keys", |world| {
            let ledger = world.resource::<Ledger>();
            faultless(
                ledger,
                ledger.restarts >= 12,
                format!("{} restarts on the same table", ledger.restarts),
            )
        })
        .act("the keys put back", 50.0, put_back)
        .check("a reset puts back the shipped keys", |world| {
            let left = world.resource::<InputBindings>().overrides();
            let ledger = world.resource::<Ledger>();
            faultless(
                ledger,
                ledger.resets >= 20 && ledger.wiped >= 2 && left.is_empty(),
                format!(
                    "{} rows and {} whole tables reset, still moved {:?}",
                    ledger.resets,
                    ledger.wiped,
                    left.keys()
                ),
            )
        })
        .act("the shipped keys flown", 40.0, |world, beat| {
            fly_the_keys(world, beat, false);
        })
        .enter(|world| {
            let_go(world);
            kit::show(world, PauseStates::Unpaused);
            world.resource_mut::<Ledger>().worked.clear();
        })
        .check("the shipped keys work again", |world| {
            let ledger = world.resource::<Ledger>();
            faultless(
                ledger,
                FLOWN.iter().all(|name| ledger.worked.get(name) >= Some(&2)),
                format!("worked {:?}", ledger.worked),
            )
        })
        .check("one player flies", kit::one_player_flies)
        .run()
}

fn scene(world: &World) -> ScenarioConfig {
    kit::void_scene(
        world,
        "drill_keys",
        vec![kit::player_ship("me", "base/interceptor", Meters3::ZERO)],
    )
}

fn faultless(ledger: &Ledger, ok: bool, read: String) -> Result<String, String> {
    kit::claim(
        ok && ledger.faults.is_empty(),
        format!(
            "{read}; {} faults: {:?}",
            ledger.faults.len(),
            ledger.faults.iter().take(5).collect::<Vec<_>>()
        ),
    )
}

fn fault(world: &mut World, what: String) {
    mark(world, what.clone());
    world.resource_mut::<Ledger>().faults.push(what);
}

/// The table as it stands, by action.
fn table(world: &World) -> Table {
    world
        .resource::<InputBindings>()
        .iter()
        .map(|action| (action.name.to_string(), action.spec()))
        .collect()
}

/// `before` with the key of `name`, and of what follows it, set to `key`.
fn with_key(world: &World, before: &Table, name: &str, key: KeyCode) -> Table {
    let mut wanted = before.clone();
    for action in world.resource::<InputBindings>().iter() {
        if action.name == name || action.follows == Some(name) {
            if let Some(spec) = wanted.get_mut(action.name) {
                *spec = before[name].captured(InputSource::Keyboard(key));
            }
        }
    }
    wanted
}

/// The rows with a key on them, with the group each stands in.
fn desk_rows(world: &World) -> Vec<(&'static str, &'static str)> {
    world
        .resource::<InputBindings>()
        .rows()
        .filter(|action| !action.keyboard.is_empty())
        .map(|action| (action.name, action.group))
        .collect()
}

/// A key that nothing beside `name` answers on, and that `name` is not on.
fn free_key(world: &World, name: &str, n: u32) -> Option<KeyCode> {
    let table = world.resource::<InputBindings>();
    let own = &table.get(name)?.keyboard;
    let free: Vec<KeyCode> = KEYS
        .into_iter()
        .filter(|key| {
            let source = InputSource::Keyboard(*key);
            !own.contains(&source) && table.conflict_for(name, source).is_none()
        })
        .collect();
    kit::pick(&free, n, 1).copied()
}

/// A key that another action already answers on beside `name`.
fn taken_key(world: &World, name: &str, n: u32) -> Option<KeyCode> {
    let table = world.resource::<InputBindings>();
    let taken: Vec<KeyCode> = KEYS
        .into_iter()
        .filter(|key| {
            table
                .conflict_for(name, InputSource::Keyboard(*key))
                .is_some()
        })
        .collect();
    kit::pick(&taken, n, 2).copied()
}

fn press_down(world: &mut World, key: KeyCode) {
    press_key(key)(world);
    world.resource_mut::<Ledger>().held = Some(key);
}

fn let_go(world: &mut World) {
    let held = world.resource_mut::<Ledger>().held.take();
    if let Some(key) = held {
        release_key(key)(world);
    }
}

/// Walk to the controls page and open `group` there.
fn open_the_group(world: &mut World, group: &str) -> bool {
    if kit::press(world, &format!("Controls Group: {group}")) {
        return true;
    }
    if !kit::press(world, "Settings Tab: Controls") && !kit::press(world, "Pause Settings Button") {
        kit::show(world, PauseStates::Paused);
    }
    false
}

/// Give each row a new key by its chip, and offer every other one a taken key
/// first.
fn rebind_the_rows(world: &mut World, beat: Beat) {
    if !beat.every(STEP) {
        return;
    }
    let rows = desk_rows(world);
    let (row, stage) = {
        let ledger = world.resource::<Ledger>();
        (ledger.row, ledger.stage)
    };
    let (name, group) = rows[row as usize % rows.len()];
    let next = match stage {
        0 => u32::from(open_the_group(world, group)),
        1 => {
            if kit::press(world, &format!("Rebind: {name} Desk")) {
                let before = table(world);
                world.resource_mut::<Ledger>().before = before;
                if row % 2 == 0 {
                    2
                } else {
                    4
                }
            } else {
                fault(world, format!("no chip for {name}"));
                6
            }
        }
        2 => match taken_key(world, name, row) {
            Some(key) => {
                press_down(world, key);
                3
            }
            None => 4,
        },
        3 => {
            let_go(world);
            if table(world) == world.resource::<Ledger>().before {
                world.resource_mut::<Ledger>().refused += 1;
            } else {
                fault(world, format!("{name} took a key that was taken"));
            }
            4
        }
        4 => match free_key(world, name, row) {
            Some(key) => {
                press_down(world, key);
                5
            }
            None => {
                fault(world, format!("no free key for {name}"));
                6
            }
        },
        5 => {
            let key = world.resource::<Ledger>().held;
            let_go(world);
            if let Some(key) = key {
                let before = world.resource::<Ledger>().before.clone();
                if table(world) == with_key(world, &before, name, key) {
                    world.resource_mut::<Ledger>().moved += 1;
                } else {
                    let now = world.resource::<InputBindings>().get(name).cloned();
                    let now = now.map(|action| action.keyboard);
                    fault(world, format!("{name} is on {now:?}, not on {key:?} alone"));
                }
            }
            6
        }
        _ => 0,
    };
    let mut ledger = world.resource_mut::<Ledger>();
    if next == 6 {
        ledger.row += 1;
        ledger.stage = 0;
    } else {
        ledger.stage = next;
    }
}

/// Bind `name` to `key` at the command shell.
fn bind(world: &mut World, name: &str, key: KeyCode) -> bool {
    let Some(group) = world.resource::<InputBindings>().get(name).map(|a| a.group) else {
        return false;
    };
    kit::sh(world, &format!("bind {} {key:?}", wire_name(group, name)))
}

/// The state the action `name` changes.
fn read_the_effect(world: &World, name: &str) -> f32 {
    let player = the_player(world);
    match name {
        "main_drive" => player
            .and_then(|ship| world.get::<LinearVelocity>(ship))
            .map_or(0.0, |speed| speed.0.length()),
        "roll_left" | "roll_right" => player
            .and_then(|ship| world.get::<AngularVelocity>(ship))
            .map_or(0.0, |turn| turn.0.length()),
        "autopilot_stop" => {
            f32::from(player.is_some_and(|ship| world.get::<Autopilot>(ship).is_some()))
        }
        "hud_cinematic" => f32::from(*world.resource::<HudVisibility>() == HudVisibility::On),
        _ => f32::from(*world.resource::<State<PauseStates>>().get() == PauseStates::Interface),
    }
}

/// Press the key an action was taken off, then the one it is on, and read
/// what each of them did.
fn fly_the_keys(world: &mut World, beat: Beat, moved: bool) {
    let round = beat.count(FLOWN_FOR);
    let name = FLOWN[round as usize % FLOWN.len()];
    let on = |world: &World| match world
        .resource::<InputBindings>()
        .get(name)?
        .keyboard
        .first()
    {
        Some(InputSource::Keyboard(key)) => Some(*key),
        _ => None,
    };
    if beat.every(FLOWN_FOR) {
        let_go(world);
        kit::show(world, PauseStates::Unpaused);
        *world.resource_mut::<HudVisibility>() = HudVisibility::On;
        if moved {
            let old = on(world);
            world.resource_mut::<Ledger>().old = old;
            let taken =
                free_key(world, name, 100 + round).is_some_and(|key| bind(world, name, key));
            if !taken {
                fault(world, format!("the shell did not bind {name}"));
            }
        }
    }
    if kit::moment(beat, FLOWN_FOR, 0.4) {
        if let Some(player) = the_player(world) {
            world.entity_mut(player).remove::<Autopilot>();
            // The stop needs a way to take off.
            let speed = if name == "autopilot_stop" { 80.0 } else { 0.0 };
            let way = MetersPerSecond3(Vec3::X * speed);
            // The hull follows the roll of the look. Set upright, it would roll
            // back there with no key down.
            let turn = world
                .get::<Rotation>(player)
                .map_or(Quat::IDENTITY, |turn| turn.0);
            kit::place(world, player, Meters3::ZERO, turn, way);
        }
        let reading = read_the_effect(world, name);
        world.resource_mut::<Ledger>().reading = reading;
        if let Some(old) = world.resource::<Ledger>().old.filter(|_| moved) {
            press_down(world, old);
        }
    }
    let changed = |world: &World| {
        (read_the_effect(world, name) - world.resource::<Ledger>().reading).abs() > 0.05
    };
    if kit::moment(beat, FLOWN_FOR, 1.1) {
        let_go(world);
        if moved {
            if changed(world) {
                fault(world, format!("{name} still answers on its old key"));
            } else {
                world.resource_mut::<Ledger>().silent += 1;
            }
        }
    }
    if kit::moment(beat, FLOWN_FOR, 1.4) {
        match on(world) {
            Some(key) => press_down(world, key),
            None => fault(world, format!("{name} is on no key")),
        }
    }
    if kit::moment(beat, FLOWN_FOR, 2.1) {
        if changed(world) {
            *world
                .resource_mut::<Ledger>()
                .worked
                .entry(name)
                .or_default() += 1;
        } else {
            let key = on(world);
            fault(world, format!("{name} does not answer on {key:?}"));
        }
        let_go(world);
    }
}

/// The table a second app has after it starts on this run's settings file.
fn restarted(world: &World) -> Table {
    let mut app = App::new();
    app.insert_resource(InputBindings::from_actions(
        world.resource::<Ledger>().defaults.clone(),
    ));
    app.add_plugins(SettingsStorePlugin {
        access: SettingsStoreAccess::Read,
        root: None,
    });
    app.update();
    table(app.world())
}

/// Hold the table of a restart against the live one.
fn compare_a_restart(world: &mut World) {
    let kept = restarted(world);
    let live = table(world);
    let lost: Vec<String> = live
        .iter()
        .filter(|(name, spec)| kept.get(*name) != Some(*spec))
        .map(|(name, _)| name.clone())
        .collect();
    if lost.is_empty() && kept.len() == live.len() {
        world.resource_mut::<Ledger>().restarts += 1;
    } else {
        fault(world, format!("a restart lost {lost:?}"));
    }
}

/// Move three rows, wait for the file, and start again on it.
fn start_again(world: &mut World, beat: Beat) {
    if beat.every(3.0) {
        for lane in 0..3 {
            move_a_row(world, beat.count(3.0) * 3 + lane + 400);
        }
    }
    if kit::moment(beat, 3.0, 2.0) {
        compare_a_restart(world);
    }
}

fn move_a_row(world: &mut World, n: u32) {
    let rows = desk_rows(world);
    let (name, _) = rows[n as usize % rows.len()];
    let bound = free_key(world, name, n).is_some_and(|key| bind(world, name, key));
    if !bound {
        fault(world, format!("the shell did not bind {name}"));
    }
}

/// Rows put back one at a time, then the whole table by its button: refused
/// once at the prompt, and then confirmed.
fn put_back(world: &mut World, beat: Beat) {
    if beat.t < 20.0 {
        if beat.every(0.5) {
            put_one_back(world);
        }
        return;
    }
    let round = 10.0;
    if kit::moment(beat, round, 0.2) {
        for lane in 0..8 {
            move_a_row(world, beat.count(round) * 8 + lane + 900);
        }
    }
    if beat.t % round > 0.8 && beat.t % round < 3.0 && beat.every(0.5) {
        open_the_group(world, "FLIGHT");
    }
    // The first press only asks. Cancel must leave the table as it is.
    for (at, button) in [
        (4.0, "Reset Bindings"),
        (4.5, "Reset Bindings Cancel"),
        (5.5, "Reset Bindings"),
        (6.0, "Reset Bindings"),
    ] {
        if kit::moment(beat, round, at) {
            if at == 4.0 {
                let before = table(world);
                world.resource_mut::<Ledger>().before = before;
            }
            if !kit::press(world, button) {
                fault(world, format!("no button {button} at {at}"));
            }
        }
    }
    if kit::moment(beat, round, 5.0) && table(world) != world.resource::<Ledger>().before {
        fault(world, "a cancelled reset moved keys".to_string());
    }
    if kit::moment(beat, round, 6.5) {
        let left = world.resource::<InputBindings>().overrides().len();
        if left == 0 {
            world.resource_mut::<Ledger>().wiped += 1;
        } else {
            fault(world, format!("{left} rows are still moved after a reset"));
        }
    }
    if kit::moment(beat, round, 8.0) {
        compare_a_restart(world);
    }
}

/// Reset the first moved row that can go back to its shipped key.
fn put_one_back(world: &mut World) {
    let shipped: Table = world
        .resource::<Ledger>()
        .defaults
        .iter()
        .map(|action| (action.name.to_string(), action.spec()))
        .collect();
    let table = world.resource::<InputBindings>();
    let moved = table
        .rows()
        .find(|action| action.spec() != shipped[action.name])
        .map(|action| (action.name, action.group));
    let Some((name, group)) = moved else {
        return;
    };
    kit::sh(world, &format!("bind reset {}", wire_name(group, name)));
    let now = world
        .resource::<InputBindings>()
        .get(name)
        .map(|a| a.spec());
    if now.as_ref() == shipped.get(name) {
        world.resource_mut::<Ledger>().resets += 1;
    } else {
        fault(world, format!("{name} did not go back: {now:?}"));
    }
}
