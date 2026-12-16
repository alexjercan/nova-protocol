//! Terminal access to the Craft and Research pane operations.

use bevy::prelude::*;
use nova_command::prelude::*;
use nova_gameplay::prelude::{RecipeDesignId, ResearchMoveType};
use nova_interface::prelude::{player_recipe_ids, run_player_craft};
use nova_world_base::prelude::{run_research_command, ResearchCommand};

const ACTION: CommandClass = CommandClass::Action;

pub(crate) fn recipes(world: &mut World) -> CommandResult {
    let mut recipes = player_recipe_ids(world);
    recipes.sort_unstable();
    let detail = format!("{} recipes at this craft site", recipes.len());
    let rows = if recipes.is_empty() {
        vec![TerminalRow::output(detail.clone())]
    } else {
        recipes
            .into_iter()
            .map(|id| TerminalRow::output(id.to_string()))
            .collect()
    };
    CommandResult::ok("recipes", CommandClass::ReadOnly, detail).with_rows(rows)
}

pub(crate) fn craft(world: &mut World, recipe: &str, batches: Option<&str>) -> CommandResult {
    const NAME: &str = "craft";
    let batches = match batches {
        None => 1,
        Some(value) => match value.parse::<u32>() {
            Ok(count) if count > 0 => count,
            _ => {
                return CommandResult::error(
                    NAME,
                    Some(ACTION),
                    "craft: batch count must be a positive whole number",
                )
            }
        },
    };
    match run_player_craft(world, RecipeDesignId::from(recipe), batches) {
        Ok(()) => {
            let detail = format!("queued {batches} batch(es) of {recipe}");
            CommandResult::ok(NAME, ACTION, detail.clone())
                .with_rows(vec![TerminalRow::output(detail)])
        }
        Err(why) => CommandResult::refused(NAME, ACTION, format!("{NAME}: {why}")),
    }
}

pub(crate) fn research(
    world: &mut World,
    name: &str,
    node: &str,
    direction: Option<&str>,
) -> CommandResult {
    let node = node.into();
    let (verb, operation) = match name {
        "research start" => ("queued", ResearchCommand::Research { node }),
        "research cancel" => ("canceled", ResearchCommand::Cancel { node }),
        "research move" => {
            let to = match direction {
                Some("first") => ResearchMoveType::First,
                Some("up") => ResearchMoveType::Up,
                Some("down") => ResearchMoveType::Down,
                _ => {
                    return CommandResult::error(
                        name,
                        Some(ACTION),
                        "research move: use first, up or down",
                    )
                }
            };
            ("queue", ResearchCommand::Move { node, to })
        }
        _ => unreachable!("the dispatcher supplies a research queue operation"),
    };
    match run_research_command(world, operation) {
        Ok(changed) => {
            let ids: Vec<_> = changed.iter().map(|id| id.as_str()).collect();
            let detail = format!("{verb}: {}", ids.join(", "));
            CommandResult::ok(name, ACTION, detail.clone())
                .with_rows(vec![TerminalRow::output(detail)])
        }
        Err(why) => CommandResult::refused(name, ACTION, format!("{name}: {why}")),
    }
}
