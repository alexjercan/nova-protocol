//! Routing one parsed command to the thing that runs it.
//!
//! [`resolve_command_line`](nova_command::prelude::resolve_command_line) has already
//! matched the command and answered everything the catalog
//! alone could answer. What arrives here is a [`CommandInvocation`]: a catalog
//! name, its class, and the argument words. One `match` on the name is the
//! whole routing table, and it is exhaustive against the catalog by test.

use bevy::prelude::*;
use nova_command::prelude::*;

use crate::{cheats, inspect, lookup::answered, movement, settings};

/// Run one command against the live world.
///
/// The single execution point: the CRT prompt and the process channel both
/// arrive here, so neither can grow a command the other does not have.
pub fn execute(world: &mut World, invocation: &CommandInvocation) -> CommandResult {
    // The launch lock and arming are checked once, here, rather than in each
    // cheat: a class is the permission model, and a cheat that forgot to ask
    // would be a silent hole. The lock comes first and covers the arming
    // command itself, so no front end in a locked process can arm.
    if invocation.class == CommandClass::Cheat {
        if let Some(refusal) = cheats::refuse_locked(world, invocation.name) {
            return refusal;
        }
        if invocation.name != "cheats enable" {
            if let Some(refusal) = cheats::refuse_unarmed(world, invocation.name) {
                return refusal;
            }
        }
    }
    let given = |at: usize| invocation.args.get(at).map(String::as_str);
    // A required argument: the matcher dispatches no line without one.
    let arg = |at: usize| given(at).unwrap_or("");
    match invocation.name {
        // Utility. `clear` and `close` are shell control: the dispatcher
        // reports them and the front end acts, because only it has a screen.
        "clear" => CommandResult::ok("clear", CommandClass::Utility, "cleared"),
        "close" => CommandResult::ok("close", CommandClass::Utility, "closing"),
        "scenario load" => cheats::scenario_load(world, arg(0)),

        // ReadOnly.
        "status" => inspect::status(world),
        "scenario" => inspect::scenario(world),
        "ships" => inspect::ships(world),
        "ship" => answered(inspect::ship(world, arg(0))),
        "stations" => inspect::stations(world),
        "station" => answered(inspect::station(world, arg(0))),
        "sections" => answered(inspect::sections(world, given(0))),
        "section" => answered(inspect::section(world, arg(0), arg(1))),
        "inventory" => answered(inspect::inventory(world, given(0))),
        "credits" => answered(inspect::credits(world, given(0))),
        "research" => inspect::research(world, given(0)),
        "where" => answered(inspect::position(world, given(0))),
        "objectives" => inspect::objectives(world),
        "log" => inspect::log(world),
        "variables" => inspect::variables(world, given(0)),
        "bindings" => inspect::bindings(world, given(0)),
        "settings" => settings::settings(world),
        "encounters" => inspect::encounters(world),
        "cheats status" => inspect::cheats_status(world),

        // Setting.
        "graphics" => settings::graphics(world, given(0)),
        "volume" => settings::volume(world, &invocation.args),
        "window" => settings::window(world, given(0)),
        "bind" => settings::bind(world, arg(0), arg(1)),
        "bind reset" => settings::bind_reset(world, arg(0)),

        // Cheat.
        "cheats enable" => cheats::enable(world),
        "give" => answered(cheats::give(world, arg(0), arg(1), given(2))),
        "take" => answered(cheats::take(world, arg(0), arg(1), given(2))),
        "credits add" => answered(cheats::credits_add(world, arg(0), arg(1))),
        "credits set" => answered(cheats::credits_set(world, arg(0), arg(1))),
        "ammo refill" => answered(cheats::ammo_refill(world, arg(0), given(1))),
        "ammo infinite" => answered(cheats::ammo_infinite(world, arg(0), arg(1))),
        "rcs refill" => answered(cheats::rcs_refill(world, arg(0))),
        "repair" => answered(cheats::repair(world, arg(0), given(1))),
        "research unlock" => cheats::research_unlock(world, arg(0)),
        "encounter start" => cheats::encounter_start(world, arg(0)),
        "teleport near" => answered(movement::teleport_near(world, arg(0), arg(1))),
        "teleport to" => answered(movement::teleport_to(
            world,
            arg(0),
            arg(1),
            [arg(2), arg(3), arg(4)],
        )),
        "dock" => answered(movement::dock(world, arg(0), arg(1), given(2))),
        "undock" => answered(movement::undock(world, arg(0))),

        name => CommandResult::error(
            name,
            Some(invocation.class),
            format!("{name}: in the catalog but not wired to anything"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A world with nothing in it. Every command must answer rather than
    /// panic: the shell opens over the main menu, where most of these
    /// resources do not exist yet.
    fn bare_world() -> World {
        let mut world = World::new();
        world.init_resource::<nova_gameplay::prelude::RunCheats>();
        world
    }

    /// The routing table and the catalog are one list stated twice, and the
    /// fallback arm makes a missing route silent. This is what catches it.
    #[test]
    fn every_catalog_command_is_wired_to_something() {
        let mut world = bare_world();
        world
            .resource_mut::<nova_gameplay::prelude::RunCheats>()
            .arm();
        for spec in COMMAND_CATALOG {
            // These are answered by the parser and never reach the
            // dispatcher.
            if matches!(spec.name, "help" | "commands" | "version") {
                continue;
            }
            let result = execute(
                &mut world,
                &CommandInvocation {
                    name: spec.name,
                    class: spec.class,
                    args: Vec::new(),
                },
            );
            assert!(
                !result.detail.contains("not wired"),
                "{} reached the fallback arm",
                spec.name
            );
        }
    }

    /// The permission model is one check on the class, so a new cheat is
    /// covered the moment it is added to the catalog.
    #[test]
    fn every_cheat_but_the_arming_one_is_refused_before_arming() {
        let mut world = bare_world();
        for spec in COMMAND_CATALOG {
            if spec.class != CommandClass::Cheat || spec.name == "cheats enable" {
                continue;
            }
            let result = execute(
                &mut world,
                &CommandInvocation {
                    name: spec.name,
                    class: spec.class,
                    args: vec!["player_ship".to_string(), "on".to_string()],
                },
            );
            assert_eq!(
                result.status,
                CommandStatus::Refused,
                "{} ran without arming",
                spec.name
            );
        }
        assert!(
            !world
                .resource::<nova_gameplay::prelude::RunCheats>()
                .is_marked(),
            "a refused cheat must not mark the run"
        );
    }

    /// `log` prints every flight-log kind with its label: a comms line with
    /// its speaker, an objective update, and a ship report such as a dropped
    /// combat lock.
    #[test]
    fn the_log_prints_comms_objective_and_lock_drop_rows_with_their_labels() {
        use nova_interface::prelude::{
            NovaOsFlightLog, NovaOsFlightLogEntry, NovaOsFlightLogEntryKind,
        };

        let mut world = bare_world();
        let entry = |kind, speaker: Option<&str>, message: &str| NovaOsFlightLogEntry {
            kind,
            objective_id: None,
            speaker: speaker.map(str::to_string),
            message: message.to_string(),
            icon: None,
        };
        let mut log = NovaOsFlightLog::default();
        log.entries = vec![
            entry(
                NovaOsFlightLogEntryKind::Comms,
                Some("Dispatch"),
                "Raider inbound.",
            ),
            entry(
                NovaOsFlightLogEntryKind::ObjectivePosted,
                None,
                "Destroy the raider",
            ),
            entry(
                NovaOsFlightLogEntryKind::System,
                None,
                "Combat lock lost: target behind cover.",
            ),
        ];
        world.insert_resource(log);

        let result = execute(
            &mut world,
            &CommandInvocation {
                name: "log",
                class: CommandClass::ReadOnly,
                args: Vec::new(),
            },
        );

        assert_eq!(result.status, CommandStatus::Ok);
        let texts: Vec<&str> = result.rows.iter().map(|row| row.text.as_str()).collect();
        assert_eq!(
            texts,
            [
                "0001 COMMS DISPATCH > Raider inbound.",
                "0002 OBJ + Destroy the raider",
                "0003 SYS ! Combat lock lost: target behind cover.",
            ]
        );
    }

    /// A launch lock refuses every cheat, the arming one included, and leaves
    /// the run unmarked. An armed run, as a Load of an armed save restores it,
    /// does not lift the lock.
    #[test]
    fn a_launch_lock_refuses_every_cheat_even_on_an_armed_run() {
        use nova_gameplay::prelude::{CheatsLockedAtLaunch, RunCheats};

        let mut world = bare_world();
        world.insert_resource(CheatsLockedAtLaunch);
        let run = |world: &mut World, spec: &CommandSpec| {
            execute(
                world,
                &CommandInvocation {
                    name: spec.name,
                    class: spec.class,
                    args: vec!["player_ship".to_string(), "on".to_string()],
                },
            )
        };
        let enable = COMMAND_CATALOG
            .iter()
            .find(|spec| spec.name == "cheats enable")
            .expect("the arming command is in the catalog");
        let refused = run(&mut world, enable);
        assert_eq!(refused.status, CommandStatus::Refused);
        assert!(refused.detail.contains("--cheats"), "{}", refused.detail);
        assert_eq!(
            *world.resource::<RunCheats>(),
            RunCheats::default(),
            "a locked `cheats enable` must not arm or mark the run"
        );

        world.resource_mut::<RunCheats>().arm();
        for spec in COMMAND_CATALOG
            .iter()
            .filter(|spec| spec.class == CommandClass::Cheat)
        {
            assert_eq!(
                run(&mut world, spec).status,
                CommandStatus::Refused,
                "{} ran under the launch lock",
                spec.name
            );
        }
    }

    /// Arming is the one cheat that needs no arming, and it marks the run.
    #[test]
    fn arming_is_the_one_cheat_that_runs_unarmed() {
        let mut world = bare_world();
        let result = execute(
            &mut world,
            &CommandInvocation {
                name: "cheats enable",
                class: CommandClass::Cheat,
                args: Vec::new(),
            },
        );
        assert_eq!(result.status, CommandStatus::Ok);
        assert!(world
            .resource::<nova_gameplay::prelude::RunCheats>()
            .is_marked());
    }
}
