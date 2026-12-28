//! The Cheat commands, and the one Utility command that abandons a run.
//!
//! A cheat needs arming, and arming marks the run. The mark is the whole point:
//! a run that was ever armed was never clean, and only a fresh scenario is a
//! fresh attempt.

use bevy::prelude::*;
use nova_command::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;
use nova_ship::prelude::{RcsBudget, ShipDesignSections};

use crate::lookup::{self, Found, Resolved};

const CLASS: CommandClass = CommandClass::Cheat;

/// Whether this process refuses every cheat, `cheats enable` included, as a
/// refusal the caller can return. Checked before arming: an armed run restored
/// from a save does not lift a launch lock.
pub fn refuse_locked(world: &World, name: &str) -> Option<CommandResult> {
    world.contains_resource::<CheatsLockedAtLaunch>().then(|| {
        CommandResult::refused(
            name,
            CLASS,
            format!("{name}: cheats are locked for this session - launch with --cheats"),
        )
    })
}

/// Whether a cheat may run, as a refusal the caller can return.
///
/// `cheats enable` is the arming act and is exempt: it is the one command
/// whose whole purpose is to make the others available.
pub fn refuse_unarmed(world: &World, name: &str) -> Option<CommandResult> {
    let armed = world
        .get_resource::<RunCheats>()
        .is_some_and(|cheats| cheats.is_armed());
    if armed {
        return None;
    }
    Some(CommandResult::refused(
        name,
        CLASS,
        format!("{name}: cheats are not armed - run `cheats enable` first"),
    ))
}

/// `cheats enable`: arm cheats and mark the run.
pub fn enable(world: &mut World) -> CommandResult {
    let Some(mut cheats) = world.get_resource_mut::<RunCheats>() else {
        return CommandResult::error("cheats enable", Some(CLASS), "no run to arm");
    };
    if !cheats.arm() {
        return CommandResult::ok("cheats enable", CLASS, "already armed")
            .with_rows(vec![TerminalRow::warn("Cheats are already armed.")]);
    }
    CommandResult::ok("cheats enable", CLASS, "armed; this run is marked").with_rows(vec![
        TerminalRow::warn("Cheats armed. THIS RUN IS MARKED."),
        TerminalRow::dim("The mark stays until a fresh scenario is loaded."),
    ])
}

/// `ammo <ship> infinite <on|off>`.
pub fn ammo_infinite(world: &mut World, ship_id: &str, state: &str) -> Resolved {
    let enabled = match state.to_ascii_lowercase().as_str() {
        "on" => true,
        "off" => false,
        _ => {
            return Err(CommandResult::error(
                "ammo infinite",
                Some(CLASS),
                format!("ammo infinite: '{state}' is not on or off"),
            ))
        }
    };
    let ship = lookup::ship(world, ship_id).or_error("ammo infinite", CLASS)?;
    let ship_id = &lookup::ship_id(world, ship);
    let changed = lookup::sections(world, ship)
        .into_iter()
        .filter(|(section, _)| apply_infinite_ammo(world, *section, enabled))
        .count();
    let word = if enabled { "unlimited" } else { "finite" };
    if changed == 0 {
        return Ok(
            CommandResult::ok("ammo infinite", CLASS, format!("{ship_id}: already {word}"))
                .with_rows(vec![TerminalRow::warn(format!(
                    "'{ship_id}' has no magazine to make {word}."
                ))]),
        );
    }
    Ok(CommandResult::ok(
        "ammo infinite",
        CLASS,
        format!("{ship_id}: {changed} weapons {word}"),
    )
    .with_rows(vec![TerminalRow::warn(format!(
        "{ship_id}: {changed} weapons now fire {word}."
    ))]))
}

/// `ammo <ship> refill [section]`.
pub fn ammo_refill(world: &mut World, ship_id: &str, section_id: Option<&str>) -> Resolved {
    const NAME: &str = "ammo refill";
    let ship = lookup::ship(world, ship_id).or_error(NAME, CLASS)?;
    let ship_id = &lookup::ship_id(world, ship);
    if let Some(section_id) = section_id {
        let section = lookup::section(world, ship, section_id).or_error(NAME, CLASS)?;
        let (detail, row) = if refill_section(world, section) {
            (
                format!("{section_id}: magazine full"),
                format!("{ship_id} {section_id}: magazine refilled."),
            )
        } else {
            (
                format!("{section_id}: nothing to refill"),
                format!("'{section_id}' has no finite magazine."),
            )
        };
        return Ok(CommandResult::ok(NAME, CLASS, detail).with_rows(vec![TerminalRow::warn(row)]));
    }
    let refilled = lookup::sections(world, ship)
        .into_iter()
        .filter(|(section, _)| refill_section(world, *section))
        .count();
    let (detail, row) = if refilled == 0 {
        (
            format!("{ship_id}: nothing to refill"),
            format!("'{ship_id}' has no finite magazine to refill."),
        )
    } else {
        (
            format!("{ship_id}: {refilled} magazines full"),
            format!("{ship_id}: {refilled} magazines refilled."),
        )
    };
    Ok(CommandResult::ok(NAME, CLASS, detail).with_rows(vec![TerminalRow::warn(row)]))
}

/// `rcs <target> refill`: fill the hull's RCS budget. Nothing else on the
/// hull changes; a held command spends the new budget.
pub fn rcs_refill(world: &mut World, ship_id: &str) -> Resolved {
    const NAME: &str = "rcs refill";
    let ship = lookup::ship(world, ship_id).or_error(NAME, CLASS)?;
    let ship_id = &lookup::ship_id(world, ship);
    // Every ship root requires a `RcsBudget`.
    let Some(mut budget) = world.get_mut::<RcsBudget>(ship) else {
        return Err(CommandResult::error(
            NAME,
            Some(CLASS),
            format!("'{ship_id}' has no RCS budget; the world is inconsistent"),
        ));
    };
    if budget.spent <= 0.0 {
        return Ok(
            CommandResult::ok(NAME, CLASS, format!("{ship_id}: already full")).with_rows(vec![
                TerminalRow::warn(format!("{ship_id}: the RCS budget is already full.")),
            ]),
        );
    }
    budget.spent = 0.0;
    Ok(
        CommandResult::ok(NAME, CLASS, format!("{ship_id}: RCS full")).with_rows(vec![
            TerminalRow::warn(format!("{ship_id}: RCS budget refilled.")),
        ]),
    )
}

/// `repair <target> [section]`: full health for every surviving section of a
/// hull, or for one. A section the Hull pane would not repair, because it is
/// at zero health or disabled, is lost.
pub fn repair(world: &mut World, ship_id: &str, section_id: Option<&str>) -> Resolved {
    const NAME: &str = "repair";
    let ship = lookup::ship(world, ship_id).or_error(NAME, CLASS)?;
    let ship_id = lookup::ship_id(world, ship);
    let refused = |detail: String| CommandResult::refused(NAME, CLASS, format!("{NAME}: {detail}"));
    if world.get::<DerelictShipMarker>(ship).is_some() {
        return Err(refused(format!("{ship_id} is dead")));
    }
    let named: Vec<Entity> = match section_id {
        None => lookup::sections(world, ship)
            .into_iter()
            .map(|(section, _)| section)
            .collect(),
        Some(id) => match lookup::section(world, ship, id) {
            Found::Missing(_)
                if world
                    .get::<ShipDesignSections>(ship)
                    .is_some_and(|design| design.get(id).is_some()) =>
            {
                Vec::new()
            }
            found => vec![found.or_error(NAME, CLASS)?],
        },
    };
    let surviving: Vec<Entity> = named
        .into_iter()
        .filter(|section| {
            let section = world.entity(*section);
            !section.contains::<IntegrityDisabledMarker>()
                && section
                    .get::<Health>()
                    .is_some_and(|health| health.current > 0.0)
        })
        .collect();
    if surviving.is_empty() {
        return Err(refused(match section_id {
            Some(id) => format!("{id} on {ship_id} is lost, and repair does not rebuild"),
            None => format!("{ship_id} has no surviving section"),
        }));
    }
    let mut repaired = 0;
    for section in surviving {
        let mut health = world
            .get_mut::<Health>(section)
            .expect("a surviving section has health");
        if health.current < health.max {
            health.current = health.max;
            repaired += 1;
        }
    }
    let subject = section_id.map_or(ship_id.clone(), |id| format!("{ship_id} {id}"));
    let (detail, row) = match (repaired, section_id) {
        (0, _) => (
            format!("{subject}: already full"),
            format!("{subject}: nothing is damaged."),
        ),
        (_, Some(_)) => (
            format!("{subject}: repaired"),
            format!("{subject}: repaired."),
        ),
        (1, None) => (
            format!("{subject}: 1 section repaired"),
            format!("{subject}: 1 section repaired."),
        ),
        (_, None) => (
            format!("{subject}: {repaired} sections repaired"),
            format!("{subject}: {repaired} sections repaired."),
        ),
    };
    Ok(CommandResult::ok(NAME, CLASS, detail).with_rows(vec![TerminalRow::warn(row)]))
}

/// What a `give` or `take` line names, checked and ready to act on.
struct HoldChange {
    items: GameItems,
    design: ItemDesign,
    count: u32,
    ship: Entity,
    ship_id: String,
}

/// Read a `<target> <item> [count]` line. The count is one when none is typed.
fn hold_change(
    world: &mut World,
    name: &str,
    ship_id: &str,
    item_id: &str,
    count: Option<&str>,
) -> Result<HoldChange, CommandResult> {
    let Some(items) = world.get_resource::<GameItems>().cloned() else {
        return Err(CommandResult::error(
            name,
            Some(CLASS),
            format!("{name}: no item catalog is loaded; the world is inconsistent"),
        ));
    };
    let Some(design) = items.get(&ItemDesignId::from(item_id)).cloned() else {
        let known: Vec<&str> = items.iter().map(|design| design.id.as_str()).collect();
        return Err(CommandResult::error(
            name,
            Some(CLASS),
            format!("{name}: no item named '{item_id}' ({})", known.join(", ")),
        ));
    };
    let typed = count.unwrap_or("1");
    let Some(count) = typed.parse::<u32>().ok().filter(|count| *count > 0) else {
        return Err(CommandResult::error(
            name,
            Some(CLASS),
            format!("{name}: '{typed}' is not a positive whole number"),
        ));
    };
    let ship = lookup::ship(world, ship_id).or_error(name, CLASS)?;
    let ship_id = lookup::ship_id(world, ship);
    // Every ship root requires a `ShipInventory`, so a ship without one is a
    // broken world, not a ship with an empty hold.
    if world.get::<ShipInventory>(ship).is_none() {
        return Err(CommandResult::error(
            name,
            Some(CLASS),
            format!("'{ship_id}' has no inventory; the world is inconsistent"),
        ));
    }
    Ok(HoldChange {
        items,
        design,
        count,
        ship,
        ship_id,
    })
}

impl HoldChange {
    /// Run `change` on the hold and answer with what is left in it.
    fn answer(
        &self,
        world: &mut World,
        name: &str,
        sign: char,
        verb: &str,
        change: impl FnOnce(&mut ShipInventory),
    ) -> CommandResult {
        let mut hold = world
            .get_mut::<ShipInventory>(self.ship)
            .expect("`hold_change` found this hold");
        change(&mut hold);
        let (ship_id, label, count) = (&self.ship_id, &self.design.name, self.count);
        let held = hold.count(&self.design.id);
        let load = format!(
            "{} / {}",
            kg_text(hold.used_g(&self.items)),
            kg_text(u64::from(hold.capacity_g())),
        );
        CommandResult::ok(
            name,
            CLASS,
            format!("{ship_id}: {sign}{count} {label}, {held} held"),
        )
        .with_rows(vec![TerminalRow::warn(format!(
            "{ship_id}: {count} {label} {verb}; {held} held, {load}."
        ))])
    }
}

/// `give <target> <item> [count]`.
///
/// Every check runs before the inventory changes, so a refused give adds
/// nothing. The give never splits to fit: the whole quantity fits the ship's
/// free hold, or none of it is added.
pub fn give(world: &mut World, ship_id: &str, item_id: &str, count: Option<&str>) -> Resolved {
    const NAME: &str = "give";
    let line = hold_change(world, NAME, ship_id, item_id, count)?;
    let mass_g = line.design.stack_mass_g(line.count);
    let free_g = world
        .get::<ShipInventory>(line.ship)
        .map_or(0, |hold| hold.free_g(&line.items));
    if mass_g > u64::from(free_g) {
        return Err(CommandResult::refused(
            NAME,
            CLASS,
            format!(
                "{NAME}: {} has room for {} more; {} {} weigh {}",
                line.ship_id,
                kg_text(u64::from(free_g)),
                line.count,
                line.design.name,
                kg_text(mass_g),
            ),
        ));
    }
    Ok(line.answer(world, NAME, '+', "added", |hold| {
        hold.add(&line.items, &line.design.id, line.count);
    }))
}

/// `take <target> <item> [count]`. A hull that holds fewer loses none.
pub fn take(world: &mut World, ship_id: &str, item_id: &str, count: Option<&str>) -> Resolved {
    const NAME: &str = "take";
    let line = hold_change(world, NAME, ship_id, item_id, count)?;
    let held = world
        .get::<ShipInventory>(line.ship)
        .map_or(0, |hold| hold.count(&line.design.id));
    if held < line.count {
        return Err(CommandResult::refused(
            NAME,
            CLASS,
            format!(
                "{NAME}: {} holds {held} {}, not {}",
                line.ship_id, line.design.name, line.count
            ),
        ));
    }
    Ok(line.answer(world, NAME, '-', "removed", |hold| {
        hold.remove(&line.design.id, line.count);
    }))
}

/// `credits <target> add <amount>`: add a signed amount to the balance.
pub fn credits_add(world: &mut World, ship_id: &str, amount: &str) -> Resolved {
    credits_write(world, "credits add", ship_id, amount, |held, typed| {
        i128::from(held) + i128::from(typed)
    })
}

/// `credits <target> set <amount>`: replace the balance.
pub fn credits_set(world: &mut World, ship_id: &str, amount: &str) -> Resolved {
    credits_write(world, "credits set", ship_id, amount, |_, typed| {
        i128::from(typed)
    })
}

/// The shared body of the two `credits` cheats. `balance` turns the held
/// balance and the typed amount into the requested one.
///
/// Every check runs before the balance changes, so a refused write leaves it
/// as it was. The write goes through [`ShipInventoryReports::change_credits`],
/// the one balance writer, so `OnCreditsChanged` fires with cause `Cheat`.
fn credits_write(
    world: &mut World,
    name: &str,
    ship_id: &str,
    amount: &str,
    balance: impl FnOnce(u32, i64) -> i128,
) -> Resolved {
    let Ok(typed) = amount.parse::<i64>() else {
        return Err(CommandResult::error(
            name,
            Some(CLASS),
            format!("{name}: '{amount}' is not a whole number"),
        ));
    };
    let ship = lookup::ship(world, ship_id).or_error(name, CLASS)?;
    let ship_id = &lookup::ship_id(world, ship);
    // Every ship root requires `ShipCredits` and `ShipInventoryReports`, so a
    // ship without them is a broken world, not a ship with an empty purse.
    let mut query = world.query::<(&mut ShipCredits, &mut ShipInventoryReports)>();
    let Ok((mut credits, mut reports)) = query.get_mut(world, ship) else {
        return Err(CommandResult::error(
            name,
            Some(CLASS),
            format!("'{ship_id}' holds no credits; the world is inconsistent"),
        ));
    };
    let held = credits.0;
    let requested = balance(held, typed);
    let Ok(current_cr) = u32::try_from(requested) else {
        let limit = if requested < 0 {
            "below zero".to_string()
        } else {
            format!("above the {} cr limit", u32::MAX)
        };
        return Err(CommandResult::refused(
            name,
            CLASS,
            format!("{name}: {ship_id} holds {held} cr; {requested} cr is {limit}"),
        ));
    };
    reports.change_credits(&mut credits, current_cr, CreditChangeCauseType::Cheat);
    let delta = i128::from(current_cr) - i128::from(held);
    Ok(CommandResult::ok(
        name,
        CLASS,
        format!("{ship_id}: {delta:+} cr, {current_cr} cr held"),
    )
    .with_rows(vec![TerminalRow::warn(format!(
        "{ship_id}: credits {held} cr -> {current_cr} cr."
    ))]))
}

/// `scenario load <id>`: abandon the attempt and start a fresh one.
///
/// Utility, not Cheat: it decides nothing about how the abandoned attempt ended.
/// It assigns no outcome and advances no campaign, so a scenario left this way
/// is neither won nor lost - and the new run starts clean, because the loader's
/// teardown clears the arming and the mark on every road out of a scenario.
pub fn scenario_load(world: &mut World, id: &str) -> CommandResult {
    const NAME: &str = "scenario load";
    const CLASS: CommandClass = CommandClass::Utility;
    // The menu owns its own transition into a scenario (loading screen, camera,
    // state). Triggering the loader from under it spawns a scenario the menu is
    // still covering, so the shell refuses rather than half-starting a run.
    if world.get_resource::<State<GameStates>>().map(State::get) != Some(&GameStates::Playing) {
        return CommandResult::refused(
            NAME,
            CLASS,
            format!("{NAME}: only from a running game - start one from the menu first"),
        );
    }
    let Some(scenarios) = world.get_resource::<GameScenarios>() else {
        return CommandResult::error(NAME, Some(CLASS), "no scenarios are loaded");
    };
    let Some(config) = scenarios.get(id).cloned() else {
        let mut known: Vec<&str> = scenarios.keys().map(String::as_str).collect();
        known.sort_unstable();
        return CommandResult::error(
            NAME,
            Some(CLASS),
            format!("no scenario named '{id}' ({})", known.join(", ")),
        );
    };
    // A stale report from an earlier refusal would read back as this load's, so
    // clear it before the trigger; the loader files a fresh one if it refuses.
    if world
        .get_resource::<ScenarioStartFailure>()
        .is_some_and(|failure| failure.0.is_some())
    {
        world.resource_mut::<ScenarioStartFailure>().0 = None;
    }
    world.trigger(LoadScenario::strict(config));
    // The loader refuses a scenario with Error-level findings and files the
    // report instead of tearing anything down, so the ack has to read what the
    // trigger actually did rather than assume it started.
    if let Some(report) = world
        .get_resource::<ScenarioStartFailure>()
        .and_then(|failure| failure.0.clone())
    {
        let rows = report
            .messages
            .iter()
            .map(|message| TerminalRow::output(format!("  {message}")))
            .collect();
        return CommandResult::error(
            NAME,
            Some(CLASS),
            format!(
                "'{id}' refused to start ({} content errors)",
                report.messages.len()
            ),
        )
        .with_rows(rows);
    }
    CommandResult::ok(NAME, CLASS, format!("loading {id}")).with_rows(vec![
        TerminalRow::info(format!("Loading '{id}'.")),
        TerminalRow::dim("The abandoned attempt has no outcome; the new run is clean."),
    ])
}

/// `research unlock <node>`: finish a node and its
/// missing prerequisites, or add one level to the named repeatable
/// ([`PlayerResearch::unlock`]). This does not change grants.
pub fn research_unlock(world: &mut World, word: &str) -> CommandResult {
    const NAME: &str = "research unlock";
    // The research belongs to a run. Outside one the next run replaces it.
    if world.get_resource::<State<GameStates>>().map(State::get) != Some(&GameStates::Playing) {
        return CommandResult::refused(NAME, CLASS, format!("{NAME}: only in a running game"));
    }
    let (Some(tree), true) = (
        world.get_resource::<GameResearchTree>().cloned(),
        world.contains_resource::<PlayerResearch>(),
    ) else {
        return CommandResult::error(NAME, Some(CLASS), format!("{NAME}: no research is loaded"));
    };
    let node = tree.get(&word.into());
    let Some(node) = node else {
        return CommandResult::error(
            NAME,
            Some(CLASS),
            format!("{NAME}: no research node named '{word}'; `research` lists them"),
        );
    };
    let mut research = world.resource_mut::<PlayerResearch>();
    // The panes rebuild on a change, so mark only actual completions.
    let unlocked = match research.bypass_change_detection().unlock(&tree, &node.id) {
        Ok(unlocked) => unlocked,
        Err(ResearchUnlockRefusalType::NextLevelDoesNotFit) => {
            return CommandResult::refused(
                NAME,
                CLASS,
                format!(
                    "{}: next research level exceeds the supported limit",
                    node.id
                ),
            );
        }
    };
    if unlocked.is_empty() {
        return CommandResult::ok(NAME, CLASS, format!("{}: already held", node.id)).with_rows(
            vec![TerminalRow::warn(format!(
                "'{}' and every node it needs are already held.",
                node.id
            ))],
        );
    }
    research.set_changed();
    let level = (node.repeats && unlocked.contains(&node.id)).then(|| research.level(&node.id));
    let mut rows = vec![TerminalRow::warn(format!("{} unlocked:", unlocked.len()))];
    rows.extend(unlocked.iter().map(|id| {
        if let Some(level) = level.filter(|_| *id == node.id) {
            TerminalRow::output(format!("  {id}: level {level}"))
        } else {
            TerminalRow::output(format!("  {id}"))
        }
    }));
    let detail = match level {
        Some(level) => format!("{}: level {level} unlocked", node.id),
        None => format!("{}: {} nodes unlocked", node.id, unlocked.len()),
    };
    CommandResult::ok(NAME, CLASS, detail).with_rows(rows)
}

/// `encounter start <id>`: ask the open world's director to fire an encounter
/// ahead of the player ship ([`EncounterFireCommand`]). The director skips the
/// travel clock and its rate rule, still needs a clear place ahead, and spends
/// a draw number as a drawn encounter does. Refused while an encounter is live
/// or a hail job is held.
pub fn encounter_start(world: &mut World, id: &str) -> CommandResult {
    const NAME: &str = "encounter start";
    let Some(designs) = world.get_resource::<GameEncounters>() else {
        return CommandResult::error(
            NAME,
            Some(CLASS),
            format!("{NAME}: no encounters are loaded"),
        );
    };
    let design = EncounterDesignId::from(id);
    if designs.get(&design).is_none() {
        let known: Vec<&str> = designs.0.keys().map(EncounterDesignId::as_str).collect();
        return CommandResult::error(
            NAME,
            Some(CLASS),
            format!("{NAME}: no encounter named '{id}' ({})", known.join(", ")),
        );
    }
    let live = world
        .get_resource::<Encounters>()
        .is_some_and(|record| record.live.is_some());
    let hail_held = world
        .get_resource::<Jobs>()
        .is_some_and(|jobs| jobs.held().iter().any(|job| job.id.is_hail()));
    if live || hail_held {
        return CommandResult::refused(
            NAME,
            CLASS,
            format!("{NAME}: one is live or a distress call job is held"),
        );
    }
    let Some(mut asked) = world.get_resource_mut::<Messages<EncounterFireCommand>>() else {
        return CommandResult::error(
            NAME,
            Some(CLASS),
            format!("{NAME}: no open world is running"),
        );
    };
    asked.write(EncounterFireCommand { design });
    CommandResult::ok(NAME, CLASS, format!("{id}: asked")).with_rows(vec![TerminalRow::warn(
        format!("{id}: fires ahead of the ship when a place is clear."),
    )])
}

#[cfg(test)]
mod tests {
    use nova_events::prelude::EntityId;
    use nova_scenario::prelude::ScenarioConfig;

    use super::*;

    /// A world with a scenario registry and a game state, which is what
    /// `scenario load` reads before it triggers anything.
    fn world_at(state: GameStates) -> World {
        let mut world = World::new();
        world.insert_resource(State::new(state));
        let mut scenarios = GameScenarios::default();
        scenarios.insert(
            "shakedown_run".to_string(),
            ScenarioConfig::new(
                "shakedown_run".to_string(),
                "Shakedown Run".to_string(),
                Handle::default().into(),
                ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
            ),
        );
        world.insert_resource(scenarios);
        world
    }

    /// The menu owns its own way into a scenario, so the shell refuses rather
    /// than spawning a run under a menu that is still covering it.
    #[test]
    fn scenario_load_is_refused_outside_a_running_game() {
        for state in [GameStates::MainMenu, GameStates::Loading] {
            let mut world = world_at(state.clone());
            let result = scenario_load(&mut world, "shakedown_run");
            assert_eq!(result.status, CommandStatus::Refused, "{state:?}");
        }
    }

    /// An id nobody has lists the ids that exist, so the next attempt can be
    /// typed rather than guessed.
    #[test]
    fn an_unknown_scenario_lists_the_known_ones() {
        let mut world = world_at(GameStates::Playing);
        let result = scenario_load(&mut world, "nope");
        assert_eq!(result.status, CommandStatus::Error);
        assert!(result.detail.contains("shakedown_run"), "{}", result.detail);
    }

    /// Armed or not, a world with one ship whose 400 kg hold carries 12 hull
    /// plates (120 kg).
    fn world_with_hold(armed: bool) -> (World, Entity) {
        let mut world = World::new();
        let mut cheats = RunCheats::default();
        if armed {
            cheats.arm();
        }
        world.insert_resource(cheats);
        let items = nova_gameplay::test_support::test_items();
        let ship = world
            .spawn((
                SpaceshipRootMarker,
                EntityId("player_spaceship".to_string()),
                ShipInventory::new(
                    &items,
                    400_000,
                    [(ItemDesignId::from("base/HullPlate"), 12)],
                ),
            ))
            .id();
        world.insert_resource(items);
        (world, ship)
    }

    /// Run one typed line the way both front ends do: through the parser and
    /// the dispatcher's one permission check.
    fn run(world: &mut World, line: &str) -> CommandResult {
        match resolve_command_line(line, command_shell_specs()) {
            CommandOutcome::Invoke(invocation) => crate::dispatch::execute(world, &invocation),
            CommandOutcome::Answer(result) => panic!("`{line}` did not dispatch: {result:?}"),
        }
    }

    fn give(world: &mut World, args: [&str; 3]) -> CommandResult {
        run(world, &format!("give {}", args.join(" ")))
    }

    /// Each catalog item id adds its whole quantity, and the hold's load grows
    /// by the item's fixed mass until it is exactly full.
    #[test]
    fn give_adds_every_item_id_and_its_mass_to_the_hold() {
        let (mut world, ship) = world_with_hold(true);
        let hold = |world: &World| world.get::<ShipInventory>(ship).expect("hold").clone();

        let result = give(&mut world, ["player_spaceship", "base/HullPlate", "5"]);
        assert_eq!(result.status, CommandStatus::Ok, "{}", result.detail);
        assert_eq!(result.detail, "player_spaceship: +5 Hull plate, 17 held");
        assert_eq!(
            result.rows[0].text,
            "player_spaceship: 5 Hull plate added; 17 held, 170 kg / 400 kg."
        );
        // 170 kg + 150 kg torpedo + 20 kg slug leaves 60 kg: 300 rounds of 0.2 kg.
        for (id, count) in [
            ("base/Torpedo", "1"),
            ("base/RailSlug", "1"),
            ("base/PdcRound", "300"),
        ] {
            let result = give(&mut world, ["player_spaceship", id, count]);
            assert_eq!(result.status, CommandStatus::Ok, "{id}: {}", result.detail);
        }
        let items = world.resource::<GameItems>().clone();
        let hold = hold(&world);
        assert_eq!(
            hold.stacks().collect::<Vec<_>>(),
            [
                (&ItemDesignId::from("base/HullPlate"), 17),
                (&ItemDesignId::from("base/PdcRound"), 300),
                (&ItemDesignId::from("base/RailSlug"), 1),
                (&ItemDesignId::from("base/Torpedo"), 1),
            ]
        );
        assert_eq!(hold.used_g(&items), 400_000);
        assert_eq!(hold.free_g(&items), 0);
    }

    /// A give that is unarmed, names no single live ship, names an unknown
    /// item, types a bad quantity or does not fit adds nothing.
    #[test]
    fn a_refused_give_adds_nothing() {
        let (mut world, ship) = world_with_hold(true);
        world.spawn((SpaceshipRootMarker, EntityId("twin".to_string())));
        world.spawn((SpaceshipRootMarker, EntityId("twin".to_string())));
        let before = world.get::<ShipInventory>(ship).expect("hold").clone();

        for (args, status, says) in [
            (
                ["nobody", "base/HullPlate", "1"],
                CommandStatus::Error,
                "no ship named 'nobody'",
            ),
            (
                ["twin", "base/HullPlate", "1"],
                CommandStatus::Error,
                "names 2 ships",
            ),
            (
                ["player_spaceship", "hullplate", "1"],
                CommandStatus::Error,
                "no item named 'hullplate' (",
            ),
            (
                ["player_spaceship", "base/HullPlate", "0"],
                CommandStatus::Error,
                "'0' is not",
            ),
            (
                ["player_spaceship", "base/HullPlate", "-1"],
                CommandStatus::Error,
                "'-1' is not",
            ),
            (
                ["player_spaceship", "base/HullPlate", "1.5"],
                CommandStatus::Error,
                "'1.5' is not",
            ),
            // 280 kg free: 29 plates weigh 290 kg and are refused whole.
            (
                ["player_spaceship", "base/HullPlate", "29"],
                CommandStatus::Refused,
                "has room for 280 kg more; 29 Hull plate weigh 290 kg",
            ),
            // The largest count weighs without overflow and is refused.
            (
                ["player_spaceship", "base/Torpedo", "4294967295"],
                CommandStatus::Refused,
                "has room for 280 kg more",
            ),
        ] {
            let result = give(&mut world, args);
            assert_eq!(result.status, status, "{args:?}: {}", result.detail);
            assert!(result.detail.contains(says), "{args:?}: {}", result.detail);
        }
        let unknown = give(&mut world, ["player_spaceship", "hullplate", "1"]);
        let listed = unknown
            .detail
            .split_once('(')
            .and_then(|(_, rest)| rest.strip_suffix(')'))
            .unwrap_or_default();
        assert!(
            listed.split(", ").any(|id| id == "base/HullPlate"),
            "an unknown id lists the catalogue ids: {}",
            unknown.detail
        );
        assert_eq!(world.get::<ShipInventory>(ship), Some(&before));

        let (mut unarmed, ship) = world_with_hold(false);
        let result = give(&mut unarmed, ["player_spaceship", "base/HullPlate", "1"]);
        assert_eq!(result.status, CommandStatus::Refused);
        assert_eq!(unarmed.get::<ShipInventory>(ship), Some(&before));
    }

    /// `take` removes what the hull holds, one when no count is typed, and
    /// refuses a count past that without removing any.
    #[test]
    fn take_removes_only_what_the_hold_has() {
        let (mut world, ship) = world_with_hold(true);
        let plates = |world: &World| {
            let hold = world.get::<ShipInventory>(ship).expect("hold");
            hold.count(&ItemDesignId::from("base/HullPlate"))
        };
        assert_eq!(
            run(&mut world, "give player_spaceship base/HullPlate").status,
            CommandStatus::Ok
        );
        assert_eq!(plates(&world), 13);
        let result = run(&mut world, "take player_spaceship base/HullPlate");
        assert_eq!(result.detail, "player_spaceship: -1 Hull plate, 12 held");

        let refused = run(&mut world, "take player_spaceship base/HullPlate 13");
        assert_eq!(refused.status, CommandStatus::Refused);
        assert_eq!(
            refused.detail,
            "take: player_spaceship holds 12 Hull plate, not 13"
        );
        assert_eq!(plates(&world), 12);

        let result = run(&mut world, "take player_spaceship base/HullPlate 12");
        assert_eq!(result.status, CommandStatus::Ok, "{}", result.detail);
        assert_eq!(plates(&world), 0);
    }

    /// `rcs refill` fills the hull's own budget and touches nothing else.
    #[test]
    fn rcs_refill_fills_the_spent_budget() {
        let (mut world, ship) = world_with_hold(true);
        let spent = RcsBudget {
            spent: 3.0,
            idle: 1.0,
            applied: 0.5,
            ..RcsBudget::default()
        };
        world.entity_mut(ship).insert(spent);
        let result = run(&mut world, "rcs player_spaceship refill");
        assert_eq!(result.status, CommandStatus::Ok, "{}", result.detail);
        let budget = world.get::<RcsBudget>(ship).expect("budget");
        assert_eq!(
            (budget.spent, budget.capacity, budget.idle, budget.applied),
            (0.0, spent.capacity, spent.idle, spent.applied)
        );
    }

    /// `repair` fills the surviving sections of the hull it names and touches
    /// nothing else. A refusal, unarmed ones included, heals nothing.
    #[test]
    fn repair_fills_surviving_sections_and_brings_back_no_lost_one() {
        use nova_ship::prelude::{
            BaseSectionConfig, DesignSection, HullSectionConfig, SectionConfig, SectionKind,
            TravelLock,
        };

        let mut world = World::new();
        world.init_resource::<RunCheats>();
        let mut hull = |id: &str| {
            world
                .spawn((SpaceshipRootMarker, EntityId(id.to_string())))
                .id()
        };
        let [tug, named_lock, picket, wreck] = ["tug", "lock", "picket", "wreck"].map(&mut hull);
        world
            .entity_mut(tug)
            .insert((PlayerSpaceshipMarker, TravelLock(Some(picket))));
        world.entity_mut(wreck).insert(DerelictShipMarker);
        let gone = DesignSection {
            id: "gone".to_string(),
            position: Vec3::ZERO,
            rotation: Quat::IDENTITY,
            config: SectionConfig {
                base: BaseSectionConfig::default(),
                kind: SectionKind::Hull(HullSectionConfig::default()),
            },
        };
        world.entity_mut(tug).insert(ShipDesignSections(vec![gone]));
        let mut section = |hull: Entity, id: &str, current: f32| {
            world
                .spawn((
                    ChildOf(hull),
                    SectionMarker,
                    EntityId(id.to_string()),
                    Health {
                        current,
                        max: 100.0,
                    },
                ))
                .id()
        };
        let all = [
            section(tug, "bow", 40.0),
            section(tug, "stern", 10.0),
            section(tug, "zeroed", 0.0),
            section(tug, "peeling", 30.0),
            section(named_lock, "bow", 50.0),
            section(picket, "bow", 60.0),
            section(wreck, "bow", 70.0),
        ];
        world.entity_mut(all[3]).insert(IntegrityDisabledMarker);
        let health =
            |world: &World| all.map(|section| world.get::<Health>(section).unwrap().current);
        let hurt = health(&world);

        for line in ["repair tug", "repair @lock bow"] {
            let result = run(&mut world, line);
            assert_eq!(result.status, CommandStatus::Refused, "{line}");
            assert!(result.detail.contains("cheats are not armed"), "{line}");
        }
        assert!(!world.resource::<RunCheats>().is_marked());
        world.resource_mut::<RunCheats>().arm();
        for (line, status, says) in [
            ("repair nobody", CommandStatus::Error, "no ship named"),
            ("repair tug nose", CommandStatus::Error, "no section named"),
            (
                "repair tug gone",
                CommandStatus::Refused,
                "gone on tug is lost",
            ),
            ("repair tug zeroed", CommandStatus::Refused, "is lost"),
            ("repair tug peeling", CommandStatus::Refused, "is lost"),
            ("repair wreck", CommandStatus::Refused, "wreck is dead"),
            ("repair wreck bow", CommandStatus::Refused, "wreck is dead"),
        ] {
            let result = run(&mut world, line);
            assert_eq!(result.status, status, "{line}: {}", result.detail);
            assert!(result.detail.contains(says), "{line}: {}", result.detail);
        }
        assert_eq!(health(&world), hurt, "a refused repair heals nothing");

        let count = world.entities().len();
        for (line, detail, after) in [
            (
                "repair @player bow",
                "tug bow: repaired",
                [100.0, 10.0, 0.0, 30.0, 50.0, 60.0, 70.0],
            ),
            (
                "repair @player",
                "tug: 1 section repaired",
                [100.0, 100.0, 0.0, 30.0, 50.0, 60.0, 70.0],
            ),
            (
                "repair tug",
                "tug: already full",
                [100.0, 100.0, 0.0, 30.0, 50.0, 60.0, 70.0],
            ),
            (
                "repair @lock",
                "picket: 1 section repaired",
                [100.0, 100.0, 0.0, 30.0, 50.0, 100.0, 70.0],
            ),
            (
                "repair lock bow",
                "lock bow: repaired",
                [100.0, 100.0, 0.0, 30.0, 100.0, 100.0, 70.0],
            ),
        ] {
            let result = run(&mut world, line);
            assert_eq!(result.status, CommandStatus::Ok, "{line}");
            assert_eq!(result.detail, detail, "{line}");
            assert_eq!(health(&world), after, "{line}");
        }
        assert_eq!(world.entities().len(), count, "repair spawns no section");
    }

    /// A running game, armed or not, over a tree where `base/t2` opens T2 and
    /// needs `base/a`.
    fn world_with_research(armed: bool) -> World {
        let (mut world, _) = world_with_hold(armed);
        world.insert_resource(State::new(GameStates::Playing));
        let node = |id: &str, needs: &[&str], effects: Vec<ResearchEffectType>| {
            let root = needs.is_empty();
            ResearchNodeDesign {
                id: id.into(),
                name: id.to_string(),
                about: String::new(),
                needs: needs.iter().map(|id| (*id).into()).collect(),
                costs: if root {
                    Vec::new()
                } else {
                    vec![ResearchCostLine {
                        item: "base/ResearchPack".into(),
                        count: 5,
                        duration_secs: 1.0,
                    }]
                },
                effects,
                repeats: false,
                repeat_scale: None,
            }
        };
        let tree = GameResearchTree::new([
            node("base/core", &[], Vec::new()),
            node("base/a", &["base/core"], Vec::new()),
            node("base/b", &["base/core"], Vec::new()),
            node("base/t2", &["base/a"], vec![]),
        ]);
        let mut research = PlayerResearch::new(&tree, &[]);
        research.queue = vec!["base/a".into(), "base/b".into()];
        world.insert_resource(research);
        world.insert_resource(tree);
        world
    }

    /// A band unlocks its marker and what that needs, names each node, and
    /// leaves research a Load accepts. A second unlock, an unknown node and a
    /// game that is not running change nothing.
    #[test]
    fn research_unlock_takes_a_band_or_a_node_and_lists_what_it_gave() {
        let mut world = world_with_research(true);
        let result = run(&mut world, "research unlock base/t2");
        assert_eq!(result.status, CommandStatus::Ok, "{}", result.detail);
        let listed: Vec<&str> = result.rows.iter().map(|row| row.text.as_str()).collect();
        assert_eq!(listed, ["2 unlocked:", "  base/a", "  base/t2"]);
        let research = world.resource::<PlayerResearch>().clone();
        assert_eq!(research.queue, ["base/b".into()]);
        assert_eq!(research.fault(world.resource::<GameResearchTree>()), None);

        let changed = world.resource_ref::<PlayerResearch>().last_changed();
        world.increment_change_tick();
        let again = run(&mut world, "research unlock base/t2");
        assert_eq!(again.status, CommandStatus::Ok);
        assert!(again.detail.contains("already held"), "{}", again.detail);
        assert_eq!(
            world.resource_ref::<PlayerResearch>().last_changed(),
            changed
        );
        for (line, status) in [
            ("research unlock base/nope", CommandStatus::Error),
            ("research unlock T3", CommandStatus::Error),
        ] {
            assert_eq!(run(&mut world, line).status, status, "{line}");
        }
        world.insert_resource(State::new(GameStates::MainMenu));
        let refused = run(&mut world, "research unlock base/b");
        assert_eq!(refused.status, CommandStatus::Refused);
        assert_eq!(*world.resource::<PlayerResearch>(), research);
    }

    #[test]
    fn research_unlock_reports_one_level_and_refuses_past_the_limit() {
        let mut world = world_with_research(true);
        let repeat = ResearchNodeDesignId::from("base/b");
        let tree = GameResearchTree::new(world.resource::<GameResearchTree>().iter().cloned().map(
            |mut node| {
                if node.id == repeat {
                    node.repeats = true;
                    node.costs = vec![ResearchCostLine {
                        item: "base/ResearchPack".into(),
                        count: u32::MAX / 2,
                        duration_secs: 1.0,
                    }];
                    node.repeat_scale = Some(nova_gameplay::nova_lang::ast::Expr::Binary {
                        lhs: Box::new(nova_gameplay::nova_lang::ast::Expr::Number(1.0)),
                        op: nova_gameplay::nova_lang::ast::BinaryOp::Add,
                        rhs: Box::new(nova_gameplay::nova_lang::ast::Expr::Var("level".into())),
                    });
                }
                node
            },
        ));
        world.insert_resource(tree);
        let mut changed = world.resource_ref::<PlayerResearch>().last_changed();

        for level in 1..=2 {
            world.increment_change_tick();
            let result = run(&mut world, "research unlock base/b");
            assert_eq!(result.status, CommandStatus::Ok);
            assert_eq!(result.detail, format!("base/b: level {level} unlocked"));
            let research = world.resource_ref::<PlayerResearch>();
            assert_eq!(research.level(&repeat), level);
            assert_eq!(research.fault(world.resource::<GameResearchTree>()), None);
            assert_ne!(research.last_changed(), changed);
            changed = research.last_changed();
        }

        let before = world.resource::<PlayerResearch>().clone();
        world.increment_change_tick();
        let refused = run(&mut world, "research unlock base/b");
        assert_eq!(refused.status, CommandStatus::Refused);
        let research = world.resource_ref::<PlayerResearch>();
        assert_eq!(*research, before);
        assert_eq!(research.last_changed(), changed);
    }

    /// Every typed cheat is refused unarmed and touches nothing: not the hold,
    /// the purse, the RCS budget, the research, the director or the run mark.
    /// The reads on the same nouns answer.
    #[test]
    fn no_typed_cheat_changes_an_unarmed_run() {
        let mut world = world_with_research(false);
        world.insert_resource(world_with_encounters().resource::<GameEncounters>().clone());
        world.init_resource::<Messages<EncounterFireCommand>>();
        let ship = lookup::ships(&mut world)[0].0;
        world.entity_mut(ship).insert((
            ShipCredits(410),
            RcsBudget {
                spent: 3.0,
                ..default()
            },
        ));
        let state = |world: &World| {
            (
                world.get::<ShipInventory>(ship).cloned(),
                world.get::<ShipCredits>(ship).copied(),
                world.get::<RcsBudget>(ship).map(|budget| budget.spent),
                world.resource::<PlayerResearch>().clone(),
                world.resource::<Messages<EncounterFireCommand>>().len(),
                world.resource::<RunCheats>().is_marked(),
            )
        };
        let before = state(&world);
        for line in [
            "give player_spaceship base/HullPlate",
            "take player_spaceship base/HullPlate",
            "credits player_spaceship add 5",
            "credits player_spaceship set 5",
            "ammo player_spaceship refill",
            "ammo player_spaceship infinite on",
            "rcs player_spaceship refill",
            "research unlock base/t2",
            "encounter start base/ambush",
        ] {
            let result = run(&mut world, line);
            assert_eq!(result.status, CommandStatus::Refused, "{line}");
            assert!(result.detail.contains("cheats are not armed"), "{line}");
        }
        for line in [
            "inventory player_spaceship",
            "credits player_spaceship",
            "research",
            "research base/a",
            "encounters",
        ] {
            let result = run(&mut world, line);
            assert_eq!(
                result.status,
                CommandStatus::Ok,
                "{line}: {}",
                result.detail
            );
        }
        assert_eq!(state(&world), before);
    }

    /// Armed or not, a world with one ship that holds 410 cr.
    fn world_with_purse(armed: bool) -> (World, Entity) {
        let mut world = World::new();
        let mut cheats = RunCheats::default();
        if armed {
            cheats.arm();
        }
        world.insert_resource(cheats);
        let ship = world
            .spawn((
                SpaceshipRootMarker,
                EntityId("player_spaceship".to_string()),
                ShipCredits(410),
            ))
            .id();
        (world, ship)
    }

    /// `name` is the command's: the operation is its last word.
    fn credits(world: &mut World, name: &'static str, args: [&str; 2]) -> CommandResult {
        let (_, operation) = name.split_once(' ').expect("a credits operation");
        run(
            world,
            &format!("credits {} {operation} {}", args[0], args[1]),
        )
    }

    /// `credits add` adds a signed amount, `credits set` replaces the
    /// balance, and each change is queued once for `OnCreditsChanged` with
    /// cause `Cheat`.
    #[test]
    fn credits_add_and_set_write_the_balance_through_the_one_writer() {
        let (mut world, ship) = world_with_purse(true);

        let result = credits(&mut world, "credits add", ["player_spaceship", "590"]);
        assert_eq!(result.status, CommandStatus::Ok, "{}", result.detail);
        assert_eq!(result.detail, "player_spaceship: +590 cr, 1000 cr held");
        assert_eq!(
            result.rows[0].text,
            "player_spaceship: credits 410 cr -> 1000 cr."
        );
        let result = credits(&mut world, "credits add", ["player_spaceship", "-400"]);
        assert_eq!(result.status, CommandStatus::Ok, "{}", result.detail);
        assert_eq!(world.get::<ShipCredits>(ship), Some(&ShipCredits(600)));

        let result = credits(&mut world, "credits set", ["player_spaceship", "75"]);
        assert_eq!(result.status, CommandStatus::Ok, "{}", result.detail);
        assert_eq!(result.detail, "player_spaceship: -525 cr, 75 cr held");
        assert_eq!(world.get::<ShipCredits>(ship), Some(&ShipCredits(75)));

        let reports = &world.get::<ShipInventoryReports>(ship).expect("reports").0;
        let moves: Vec<(u32, u32)> = reports
            .iter()
            .map(|report| match report {
                ShipInventoryReport::CreditsChanged {
                    previous_cr,
                    current_cr,
                    cause: CreditChangeCauseType::Cheat,
                } => (*previous_cr, *current_cr),
                other => panic!("unexpected report {other:?}"),
            })
            .collect();
        assert_eq!(moves, [(410, 1000), (1000, 600), (600, 75)]);
    }

    /// A write that is unarmed, would leave the balance below zero or past
    /// the `u32` limit, types a non-integer amount, names no single live ship
    /// or names a ship without a purse changes nothing.
    #[test]
    fn a_refused_credits_write_leaves_the_balance() {
        let (mut world, ship) = world_with_purse(true);
        world.spawn((SpaceshipRootMarker, EntityId("twin".to_string())));
        world.spawn((SpaceshipRootMarker, EntityId("twin".to_string())));
        let broken = world
            .spawn((SpaceshipRootMarker, EntityId("broken".to_string())))
            .id();
        world.entity_mut(broken).remove::<ShipCredits>();

        for (name, args, status, says) in [
            (
                "credits add",
                ["player_spaceship", "-411"],
                CommandStatus::Refused,
                "credits add: player_spaceship holds 410 cr; -1 cr is below zero",
            ),
            (
                "credits set",
                ["player_spaceship", "-1"],
                CommandStatus::Refused,
                "credits set: player_spaceship holds 410 cr; -1 cr is below zero",
            ),
            (
                "credits add",
                ["player_spaceship", "4294967295"],
                CommandStatus::Refused,
                "is above the 4294967295 cr limit",
            ),
            (
                "credits set",
                ["player_spaceship", "1.5"],
                CommandStatus::Error,
                "credits set: '1.5' is not a whole number",
            ),
            (
                "credits add",
                ["player_spaceship", "lots"],
                CommandStatus::Error,
                "'lots' is not a whole number",
            ),
            (
                "credits add",
                ["nobody", "10"],
                CommandStatus::Error,
                "no ship named 'nobody'",
            ),
            (
                "credits set",
                ["twin", "10"],
                CommandStatus::Error,
                "names 2 ships",
            ),
            (
                "credits add",
                ["broken", "10"],
                CommandStatus::Error,
                "'broken' holds no credits",
            ),
        ] {
            let result = credits(&mut world, name, args);
            assert_eq!(result.status, status, "{name} {args:?}: {}", result.detail);
            assert!(
                result.detail.contains(says),
                "{name} {args:?}: {}",
                result.detail
            );
        }
        assert_eq!(world.get::<ShipCredits>(ship), Some(&ShipCredits(410)));
        let reports = world.get::<ShipInventoryReports>(ship).expect("reports");
        assert!(reports.0.is_empty(), "{:?}", reports.0);

        let (mut unarmed, ship) = world_with_purse(false);
        for name in ["credits add", "credits set"] {
            let result = credits(&mut unarmed, name, ["player_spaceship", "10"]);
            assert_eq!(result.status, CommandStatus::Refused, "{name}");
            assert!(
                result.detail.contains("cheats are not armed"),
                "{}",
                result.detail
            );
        }
        assert_eq!(unarmed.get::<ShipCredits>(ship), Some(&ShipCredits(410)));
    }

    /// A world with one ambush design loaded and the director's message
    /// queue standing.
    fn world_with_encounters() -> World {
        let mut world = World::new();
        world.insert_resource(GameEncounters::new([EncounterDesign {
            id: "base/ambush".into(),
            weight: 1,
            player: EncounterPlayerType::Armed,
            kind: EncounterType::Ambush(nova_gameplay::prelude::EncounterSpawnOverrides::default()),
        }]));
        world.init_resource::<Messages<EncounterFireCommand>>();
        world.init_resource::<Encounters>();
        world
    }

    #[test]
    fn encounter_start_asks_the_director_for_a_known_one() {
        let mut world = world_with_encounters();
        let unknown = encounter_start(&mut world, "nope");
        assert_eq!(unknown.status, CommandStatus::Error);
        assert!(unknown.detail.contains("base/ambush"), "{}", unknown.detail);
        assert!(world
            .resource::<Messages<EncounterFireCommand>>()
            .is_empty());

        let asked = encounter_start(&mut world, "base/ambush");
        assert_eq!(asked.status, CommandStatus::Ok);
        let sent: Vec<EncounterFireCommand> = world
            .resource_mut::<Messages<EncounterFireCommand>>()
            .drain()
            .collect();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].design.as_str(), "base/ambush");
    }

    #[test]
    fn encounter_start_is_refused_while_one_is_live() {
        let mut world = world_with_encounters();
        world.resource_mut::<Encounters>().live = Some(EncounterLive {
            design: "base/ambush".into(),
            name: "Raiders".to_string(),
            bodies: Vec::new(),
            started_at: 0.0,
        });
        let refused = encounter_start(&mut world, "base/ambush");
        assert_eq!(refused.status, CommandStatus::Refused);
        assert!(world
            .resource::<Messages<EncounterFireCommand>>()
            .is_empty());
    }
}
