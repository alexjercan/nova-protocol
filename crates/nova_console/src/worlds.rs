//! The world commands: New Game and Load from the main menu, through the
//! functions the menu's Create, Continue and Load run, and the saved worlds
//! as the Load list shows them.
//!
//! A New Game starts at once, as Create does. A Load is the menu's own
//! deferred open: the save is read off the main thread and the world resumes
//! on the frame the read lands. `world load` answers only that the open
//! began; `worlds` reads how it ended, and the game state shows a resumed
//! world.

use bevy::prelude::*;
use nova_command::prelude::*;
use nova_menu::prelude::{run_new_world, NewWorldRefusalType};
#[cfg(not(target_arch = "wasm32"))]
use nova_menu::prelude::{run_world_load, worlds_view, WorldLoadRefusalType, WorldRowStateType};

#[cfg(not(target_arch = "wasm32"))]
use crate::inspect::table;

/// `world new <seed> <role> [name]`: start a New Game as Create does.
pub fn world_new(world: &mut World, seed: &str, role: &str, name: Option<&str>) -> CommandResult {
    const NAME: &str = "world new";
    const CLASS: CommandClass = CommandClass::Utility;
    let Some(seed) = seed
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|_| seed.trim().bytes().all(|byte| byte.is_ascii_digit()))
    else {
        return CommandResult::error(
            NAME,
            Some(CLASS),
            format!(
                "{NAME}: '{seed}' is not a seed; a seed is a whole number from 0 to {}",
                u32::MAX
            ),
        );
    };
    match run_new_world(world, seed, role, name) {
        Ok(done) => {
            let detail = if done.name.is_empty() {
                format!("started a new world on seed {} as {}", done.seed, done.role)
            } else {
                format!(
                    "started '{}' on seed {} as {}",
                    done.name, done.seed, done.role
                )
            };
            CommandResult::ok(NAME, CLASS, detail.clone())
                .with_rows(vec![TerminalRow::output(detail)])
        }
        Err(refusal) => {
            let why = match refusal {
                NewWorldRefusalType::NotOnMenu => {
                    "a world starts from the main menu; leave this run first".to_string()
                }
                NewWorldRefusalType::UnknownRole { roles } => {
                    format!("no start role '{role}'; the roles are {}", roles.join(", "))
                }
                NewWorldRefusalType::NoStart(why) => format!("seed {seed} has no start: {why}"),
                NewWorldRefusalType::NoWorldsFolder => {
                    "this system names no worlds folder, so no world can be saved".to_string()
                }
                NewWorldRefusalType::Folder(why) => format!("the world's folder: {why}"),
            };
            CommandResult::refused(NAME, CLASS, format!("{NAME}: {why}"))
        }
    }
}

/// The reason a world command gives for a refused load.
#[cfg(not(target_arch = "wasm32"))]
fn load_refusal(refusal: WorldLoadRefusalType) -> String {
    match refusal {
        WorldLoadRefusalType::NotOnMenu => {
            "a world loads from the main menu; leave this run first".to_string()
        }
        WorldLoadRefusalType::NoWorldsFolder => "this system names no worlds folder".to_string(),
        WorldLoadRefusalType::Opening => {
            "a world is opening; `worlds` shows when it ends".to_string()
        }
        WorldLoadRefusalType::Unlisted(why) => format!("the worlds folder does not read: {why}"),
        WorldLoadRefusalType::NotListed { names } if names.is_empty() => {
            "no world is saved".to_string()
        }
        WorldLoadRefusalType::NotListed { names } => {
            format!("no such world; the worlds are {}", names.join(", "))
        }
        WorldLoadRefusalType::Refused(kind) => format!("the save does not load ({kind})"),
    }
}

/// `world load <world>`: begin the open the menu's Load runs. The answer
/// says the open began, not that the world resumed.
pub fn world_load(world: &mut World, name: &str) -> CommandResult {
    const NAME: &str = "world load";
    const CLASS: CommandClass = CommandClass::Utility;
    #[cfg(not(target_arch = "wasm32"))]
    {
        match run_world_load(world, name) {
            Ok(shown) => {
                let detail = format!(
                    "opening '{shown}'; it resumes when the save is read, and `worlds` shows a refusal"
                );
                CommandResult::ok(NAME, CLASS, detail.clone())
                    .with_rows(vec![TerminalRow::output(detail)])
            }
            Err(refusal) => {
                CommandResult::refused(NAME, CLASS, format!("{NAME}: {}", load_refusal(refusal)))
            }
        }
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (world, name);
        CommandResult::refused(NAME, CLASS, format!("{NAME}: the web build saves no world"))
    }
}

/// `worlds`: the saved worlds, as the Load list shows them.
pub fn worlds(world: &mut World) -> CommandResult {
    const NAME: &str = "worlds";
    const CLASS: CommandClass = CommandClass::ReadOnly;
    #[cfg(not(target_arch = "wasm32"))]
    {
        let rows = match worlds_view(world) {
            Ok(rows) => rows,
            Err(refusal) => {
                return CommandResult::refused(
                    NAME,
                    CLASS,
                    format!("{NAME}: {}", load_refusal(refusal)),
                )
            }
        };
        if rows.is_empty() {
            return CommandResult::ok(NAME, CLASS, "0 worlds")
                .with_rows(vec![TerminalRow::output("No world is saved.")]);
        }
        let cells: Vec<Vec<String>> = rows
            .iter()
            .map(|row| {
                let state = match &row.state {
                    WorldRowStateType::Ready => "ready".to_string(),
                    WorldRowStateType::Checking => "checking".to_string(),
                    WorldRowStateType::Opening => "opening".to_string(),
                    WorldRowStateType::Refused(kind) => format!("refused: {kind}"),
                };
                vec![
                    row.name.clone(),
                    row.role.clone(),
                    row.played.clone(),
                    row.saved.clone(),
                    state,
                ]
            })
            .collect();
        CommandResult::ok(NAME, CLASS, format!("{} worlds", rows.len()))
            .with_rows(table(&["WORLD", "ROLE", "PLAYED", "SAVED", "STATE"], cells))
    }
    #[cfg(target_arch = "wasm32")]
    {
        let _ = world;
        CommandResult::refused(NAME, CLASS, format!("{NAME}: the web build saves no world"))
    }
}
