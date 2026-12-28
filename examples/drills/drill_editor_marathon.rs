//! drill_editor_marathon: the ship editor opened, built in, undone, played
//! from and left, again and again.
//!
//! The editor keeps a document, a history, a stage of real hulls and a rail
//! that is drawn again for each change. The drill adds ships and objects by
//! the menu, walks the whole history back and forward many times a second,
//! hands the document to Play and takes it back, and leaves with unsaved work.
//! What it is after is a history that grows for ever, a stage that is built
//! again for each undo, and a play run that leaks into the document.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use bevy::prelude::*;
use drill::{kit, mark, Beat, Boot, Drill};
use nova_protocol::prelude::*;

/// Nodes the document may grow to before the drill starts a new one: about
/// what a full scenario authors.
const MOST_NODES: usize = 40;
/// Words of the Add rows that open a file window instead of adding a node.
const NOT_A_NODE: [&str; 4] = ["Menu", "Mesh", "Asset", "Button"];

/// What the drill did in the editor.
#[derive(Resource, Default)]
struct Built {
    added: u32,
    undone: u32,
    played: u32,
    opened: u32,
}

fn main() -> AppExit {
    Drill::new("drill_editor_marathon", Boot::Menu)
        .setup(|app| {
            app.init_resource::<Built>();
            app.insert_resource(EditorOpensScratch);
        })
        .act("the menu", 15.0, kit::watch_the_nodes)
        .act("an empty document", 15.0, |world, beat| {
            if beat.every(1.0) {
                enter_the_editor(world);
            }
        })
        .act("add ships and objects", 60.0, |world, beat| {
            if beat.every(0.2) {
                add_something(world, beat.count(0.2));
            }
        })
        .check("the document grew", |world| {
            let added = world.resource::<Built>().added;
            let nodes = editor_nodes(world);
            let read = format!("{added} rows pressed, {nodes} nodes in the document");
            kit::claim(nodes > 0, read)
        })
        .act("undo and redo all of it", 45.0, |world, beat| {
            // Two seconds back, two seconds forward, one step a frame.
            let back = beat.t % 4.0 < 2.0;
            let pressed = kit::press(world, if back { "Undo Button" } else { "Redo Button" });
            world.resource_mut::<Built>().undone += u32::from(pressed);
        })
        .act("select, copy, paste, delete", 40.0, |world, beat| {
            if beat.every(0.15) {
                edit_the_selection(world, beat.count(0.15));
            }
        })
        .enter(|world| report(world, "after the undos"))
        .act("play and come back", 60.0, |world, beat| {
            play_and_return(world, beat, 10.0);
        })
        .enter(|world| {
            report(world, "after the pastes");
            let_go_of_the_keys(world);
        })
        .act(
            "leave with unsaved work, and return",
            50.0,
            |world, beat| {
                if beat.every(0.5) {
                    if beat.t % 12.0 < 7.0 {
                        enter_the_editor(world);
                        add_something(world, beat.count(0.5));
                    } else {
                        leave_the_editor(world);
                    }
                }
            },
        )
        .enter(let_go_of_the_keys)
        .act("the menu again", 40.0, |world, beat| {
            if beat.every(0.5) {
                leave_the_editor(world);
            }
        })
        .enter(|world| report(world, "at the end"))
        .check("the editor was opened and played from", |world| {
            let built = world.resource::<Built>();
            let read = format!(
                "{} openings, {} plays, {} undos",
                built.opened, built.played, built.undone
            );
            kit::claim(built.opened >= 2 && built.played >= 1, read)
        })
        .check("the menu is back", kit::the_menu_is_back)
        .check("the UI is back to its size", kit::the_nodes_came_back)
        .run()
}

/// Open the Sandbox from the main menu, straight into a scratch document.
fn enter_the_editor(world: &mut World) {
    if kit::on_the_menu(world) && kit::press(world, "Sandbox Button") {
        world.resource_mut::<Built>().opened += 1;
    }
}

/// The nodes in the editor's current context.
fn editor_nodes(world: &World) -> usize {
    world
        .get_resource::<EditorProbe>()
        .map_or(0, |probe| probe.context_nodes.len())
}

/// Walk the Add menu: open it, open one of its lists, press one row. Each
/// step is a call of its own, for a row exists only once its list is drawn.
fn add_something(world: &mut World, n: u32) {
    if !kit::playing(world) {
        return;
    }
    if editor_nodes(world) >= MOST_NODES {
        // Everything goes, and the undo history keeps all of it.
        press_chord(world, KeyCode::KeyA, true);
        press_chord(world, KeyCode::Delete, false);
        return;
    }
    let_go_of_the_keys(world);
    let turn = n / 4;
    match n % 4 {
        0 => {
            // Out of the ship the last turn entered.
            kit::press(world, "Back Button");
        }
        1 => {
            kit::press(world, "Add Menu Button");
        }
        2 => {
            let list = if turn.is_multiple_of(2) {
                "Add Menu Ship"
            } else {
                "Add Menu Objects"
            };
            kit::press(world, list);
        }
        _ => {
            let rows = add_rows(world);
            if let Some(row) = kit::pick(&rows, turn, 0).cloned() {
                let pressed = kit::press(world, &row);
                world.resource_mut::<Built>().added += u32::from(pressed);
            }
        }
    }
}

/// The rows of the open Add list that add a node.
fn add_rows(world: &mut World) -> Vec<String> {
    let mut rows: Vec<String> = world
        .query::<(&Name, &InheritedVisibility)>()
        .iter(world)
        .filter(|(name, seen)| {
            seen.get()
                && name.as_str().starts_with("Add ")
                && !NOT_A_NODE.iter().any(|word| name.as_str().contains(word))
        })
        .map(|(name, _)| name.as_str().to_string())
        .collect();
    rows.sort();
    rows
}

/// Press an editor shortcut for this frame, with Control for the chords.
fn press_chord(world: &mut World, key: KeyCode, control: bool) {
    let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
    if control {
        keys.press(KeyCode::ControlLeft);
    } else {
        keys.release(KeyCode::ControlLeft);
    }
    keys.press(key);
}

fn let_go_of_the_keys(world: &mut World) {
    let mut keys = world.resource_mut::<ButtonInput<KeyCode>>();
    for key in [
        KeyCode::ControlLeft,
        KeyCode::KeyA,
        KeyCode::KeyC,
        KeyCode::KeyV,
        KeyCode::KeyD,
        KeyCode::KeyF,
        KeyCode::Delete,
        KeyCode::F1,
    ] {
        keys.release(key);
    }
}

/// One step of select all, copy, paste, duplicate, frame, delete, undo. The
/// keys come up on the steps between.
fn edit_the_selection(world: &mut World, n: u32) {
    let_go_of_the_keys(world);
    if !kit::playing(world) || n % 2 == 1 {
        return;
    }
    // A paste doubles the document: over the bound the drill only deletes.
    let full = editor_nodes(world) >= MOST_NODES;
    match (n / 2) % 7 {
        0 => press_chord(world, KeyCode::KeyA, true),
        1 => press_chord(world, KeyCode::KeyC, true),
        2 if !full => press_chord(world, KeyCode::KeyV, true),
        3 if !full => press_chord(world, KeyCode::KeyD, true),
        4 => press_chord(world, KeyCode::KeyF, false),
        5 => press_chord(world, KeyCode::Delete, false),
        _ => {
            kit::press(world, "Undo Button");
        }
    }
}

/// One lap of `period` seconds: Play for half of it, the editor for the rest.
fn play_and_return(world: &mut World, beat: Beat, period: f32) {
    let_go_of_the_keys(world);
    if !beat.every(0.5) {
        return;
    }
    if beat.t % period < period * 0.5 {
        // Play is greyed inside a ship.
        kit::press(world, "Back Button");
        if kit::press(world, "Play Button") {
            world.resource_mut::<Built>().played += 1;
        }
        kit::sh(world, "status");
    } else {
        press_chord(world, KeyCode::F1, false);
    }
}

/// One press toward the main menu, throwing the work away when asked.
fn leave_the_editor(world: &mut World) {
    if !kit::press(world, "Confirm Discard Button") {
        kit::leave_for_the_menu(world);
    }
}

fn report(world: &mut World, when: &str) {
    let depth = world
        .get_resource::<EditorProbe>()
        .map_or(0, |probe| probe.history_depth);
    let nodes = editor_nodes(world);
    mark(world, format!("{when}: {nodes} nodes, {depth} undo steps"));
}
