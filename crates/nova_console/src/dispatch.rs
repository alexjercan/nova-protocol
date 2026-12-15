//! Routing one parsed command to the thing that runs it.
//!
//! [`resolve_command_line`](nova_command::prelude::resolve_command_line) has already
//! matched the command and answered everything the catalog
//! alone could answer. What arrives here is a [`CommandInvocation`]: a catalog
//! name, its class, and the argument words. One `match` on the name is the
//! whole routing table, and it is exhaustive against the catalog by test.

use bevy::prelude::*;
use nova_command::prelude::*;
use nova_events::prelude::ItemTradeType;
use nova_interface::prelude::JobVerbType;

use crate::{
    actions, cheats, inspect,
    lookup::{self, answered},
    movement, production, settings, ship_edits, worlds,
};

/// The commands whose whole answer is scenario internals a player never sees
/// in game: the variables, the encounter catalog, and an encounter fired by
/// id. Refused under [`PlayerScopedCommands`].
const SCENARIO_INTERNALS: [&str; 3] = ["variables", "encounters", "encounter start"];

/// Run one command against the live world.
///
/// The single execution point: the CRT prompt and the process channel both
/// arrive here, so neither can grow a command the other does not have.
pub fn execute(world: &mut World, invocation: &CommandInvocation) -> CommandResult {
    // Checked here for the same reason as the cheat lock below: a command
    // that forgot to ask would be a silent leak.
    if lookup::scoped(world) && SCENARIO_INTERNALS.contains(&invocation.name) {
        return CommandResult::refused(
            invocation.name,
            invocation.class,
            format!(
                "{}: not available in a channel session; it reads scenario internals",
                invocation.name
            ),
        );
    }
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
    // Checked once, on the class, as the cheat lock is: an action that
    // forgot to ask would run behind the pause menu or after the outcome.
    if invocation.class == CommandClass::Action {
        if let Some(refusal) = actions::refuse_out_of_play(world, invocation.name, invocation.class)
        {
            return refusal;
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
        "worlds" => worlds::worlds(world),
        "world new" => {
            let name = invocation.args.get(2..).unwrap_or_default().join(" ");
            worlds::world_new(
                world,
                arg(0),
                arg(1),
                Some(name.as_str()).filter(|name| !name.is_empty()),
            )
        }
        "world load" => worlds::world_load(world, &invocation.args.join(" ")),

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
        "research start" | "research cancel" | "research move" => {
            production::research(world, invocation.name, arg(0), given(1))
        }
        "recipes" => production::recipes(world),
        "craft" => production::craft(world, arg(0), given(1)),
        "where" => answered(inspect::position(world, given(0))),
        "objectives" => inspect::objectives(world),
        "log" => inspect::log(world),
        "variables" => inspect::variables(world, given(0)),
        "bindings" => inspect::bindings(world, given(0)),
        "settings" => settings::settings(world),
        "encounters" => inspect::encounters(world),
        "cheats status" => inspect::cheats_status(world),
        "contacts" => actions::contacts(world),
        "lock" => actions::lock(world, arg(0)),
        "goto" => actions::goto(world),
        "stop" => actions::stop(world),
        "flight dock" => actions::flight_dock(world, false),
        "flight undock" => actions::flight_dock(world, true),
        "fleet hold" => actions::fleet(
            world,
            arg(0),
            nova_world_base::prelude::FleetOrderType::Hold,
        ),
        "fleet follow" => actions::fleet(
            world,
            arg(0),
            nova_world_base::prelude::FleetOrderType::Follow,
        ),
        "workers" => actions::workers(world),
        "worker" => actions::worker(world, "worker", arg(0), arg(1), ""),
        "worker assign" => actions::worker(world, "worker assign", arg(0), "assign", arg(1)),
        "worker move" => actions::worker(world, "worker move", arg(0), "move", arg(1)),
        "jobs" => actions::jobs(world),
        "market" => actions::market(world),

        // Setting.
        "graphics" => settings::graphics(world, given(0)),
        "volume" => settings::volume(world, &invocation.args),
        "window" => settings::window(world, given(0)),
        "bind" => settings::bind(world, arg(0), arg(1)),
        "bind reset" => settings::bind_reset(world, arg(0)),

        // Action. A multi-word item name arrives as one argument per word.
        "job accept" => actions::job(world, "job accept", JobVerbType::Accept, arg(0)),
        "job hand-in" => actions::job(world, "job hand-in", JobVerbType::HandIn, arg(0)),
        "job drop" => actions::job(world, "job drop", JobVerbType::Drop, arg(0)),
        "job refresh" => actions::job(world, "job refresh", JobVerbType::Refresh, arg(0)),
        "job decline" => actions::job(world, "job decline", JobVerbType::Decline, arg(0)),
        "buy" => actions::trade(
            world,
            "buy",
            ItemTradeType::Buy,
            arg(0),
            &invocation.args.get(1..).unwrap_or_default().join(" "),
        ),
        "sell" => actions::trade(
            world,
            "sell",
            ItemTradeType::Sell,
            arg(0),
            &invocation.args.get(1..).unwrap_or_default().join(" "),
        ),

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
        "section rebuild" => answered(ship_edits::rebuild(world, arg(0), arg(1))),
        "section add" => answered(ship_edits::add(world, arg(0), arg(1), arg(2), arg(3))),
        "section damage" => answered(ship_edits::damage(world, arg(0), arg(1), arg(2))),
        "ship destroy" => answered(ship_edits::destroy(world, arg(0))),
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

    /// Run one catalog command with its argument words.
    fn run(world: &mut World, name: &str, args: &[&str]) -> CommandResult {
        let spec = command_spec(name).expect("the command is in the catalog");
        execute(
            world,
            &CommandInvocation {
                name: spec.name,
                class: spec.class,
                args: args.iter().map(ToString::to_string).collect(),
            },
        )
    }

    /// One root with one damaged section.
    fn hull(world: &mut World, id: &str, section: &str) -> Entity {
        use nova_events::prelude::EntityId;
        use nova_gameplay::prelude::{Health, SectionMarker, SpaceshipRootMarker};

        let ship = world
            .spawn((SpaceshipRootMarker, EntityId(id.to_string())))
            .id();
        world.spawn((
            SectionMarker,
            EntityId(section.to_string()),
            ChildOf(ship),
            Health {
                current: 50.0,
                max: 100.0,
            },
        ));
        ship
    }

    /// A channel session on an armed run: the hull the player controls,
    /// `tug`, and a raider it does not own.
    fn scoped_world() -> (World, Entity, Entity) {
        let mut world = bare_world();
        world.insert_resource(PlayerScopedCommands);
        world
            .resource_mut::<nova_gameplay::prelude::RunCheats>()
            .arm();
        let tug = hull(&mut world, "tug", "drive");
        world
            .entity_mut(tug)
            .insert(nova_gameplay::prelude::PlayerSpaceshipMarker);
        let raider = hull(&mut world, "raider", "raider_gun");
        (world, tug, raider)
    }

    /// Under the scope a hull the player does not own and an id no hull has
    /// give the same reply, read or cheat, so no reply confirms the hull.
    #[test]
    fn a_scoped_session_answers_an_unowned_hull_as_an_id_no_hull_has() {
        let (mut world, _, raider) = scoped_world();
        let lines: [(&str, &[&str]); 4] = [
            ("ship", &["raider"]),
            ("sections", &["raider"]),
            ("section", &["raider", "raider_gun"]),
            ("repair", &["raider"]),
        ];
        let present: Vec<CommandResult> = lines
            .iter()
            .map(|(name, args)| run(&mut world, name, args))
            .collect();
        world.despawn(raider);
        let absent: Vec<CommandResult> = lines
            .iter()
            .map(|(name, args)| run(&mut world, name, args))
            .collect();

        assert_eq!(present, absent);
        for result in &present {
            assert_eq!(result.status, CommandStatus::Error, "{}", result.command);
            assert_eq!(
                result.detail, "no ship named 'raider' (owned: tug)",
                "{}",
                result.command
            );
        }
    }

    /// `@lock` on a hull the player does not own reads as a lock on a rock.
    #[test]
    fn a_scoped_lock_on_an_unowned_hull_reads_as_a_lock_on_no_hull() {
        use nova_events::prelude::EntityId;
        use nova_ship::prelude::TravelLock;

        let (mut world, tug, raider) = scoped_world();
        let rock = world.spawn(EntityId("rock".to_string())).id();
        let mut replies = |target| {
            world.entity_mut(tug).insert(TravelLock(Some(target)));
            [
                run(&mut world, "ship", &["@lock"]),
                run(&mut world, "repair", &["@lock"]),
            ]
        };
        let on_raider = replies(raider);
        let on_rock = replies(rock);

        assert_eq!(on_raider, on_rock);
        assert_eq!(
            on_raider[0].detail,
            "'@lock': your travel lock is not on an owned hull"
        );
    }

    /// `ships`, `stations` and `status` cover every live hull outside a channel
    /// session and only the owned ones in it.
    #[test]
    fn a_scoped_session_lists_and_counts_only_owned_hulls() {
        use nova_gameplay::prelude::{
            OwnedShipMarker, OwnedStationMarker, PlayerFleetMarker, StationMarker,
        };

        let (mut world, _, _) = scoped_world();
        world.remove_resource::<PlayerScopedCommands>();
        let escort = hull(&mut world, "escort", "escort_drive");
        world.entity_mut(escort).insert(PlayerFleetMarker);
        let parked = hull(&mut world, "parked", "parked_drive");
        world.entity_mut(parked).insert(OwnedShipMarker);
        let yard = hull(&mut world, "yard", "yard_bay");
        world
            .entity_mut(yard)
            .insert((StationMarker, OwnedStationMarker));
        let depot = hull(&mut world, "depot", "depot_bay");
        world.entity_mut(depot).insert(StationMarker);
        let listed = |world: &mut World| {
            ["ships", "stations", "status"].map(|name| {
                let result = run(world, name, &[]);
                let rows: Vec<String> = result.rows.into_iter().map(|row| row.text).collect();
                (result.detail, rows.join("\n"))
            })
        };

        let [ships, stations, status] = listed(&mut world);
        assert_eq!(ships.0, "6 live");
        assert!(ships.1.contains("raider") && ships.1.contains("depot"));
        assert_eq!(stations.0, "2 live");
        assert!(status.1.contains("SHIPS ........ 6 live"), "{}", status.1);

        world.insert_resource(PlayerScopedCommands);
        let [ships, stations, status] = listed(&mut world);
        assert_eq!(ships.0, "4 owned");
        assert_eq!(stations.0, "1 owned");
        for (_, rows) in [&ships, &stations] {
            assert!(
                !rows.contains("raider") && !rows.contains("depot"),
                "{rows}"
            );
        }
        assert!(status.1.contains("SHIPS ........ 4 owned"), "{}", status.1);
    }

    /// Outside a channel session a command still names any live hull.
    #[test]
    fn without_the_scope_a_command_names_a_hull_the_player_does_not_own() {
        let (mut world, _, _) = scoped_world();
        world.remove_resource::<PlayerScopedCommands>();
        let ship = run(&mut world, "ship", &["raider"]);
        assert_eq!(ship.status, CommandStatus::Ok, "{}", ship.detail);
        let repair = run(&mut world, "repair", &["raider"]);
        assert_eq!(repair.status, CommandStatus::Ok, "{}", repair.detail);
    }

    /// The scenario's variables and encounters are no player's to read, so a
    /// channel session refuses every command that names them.
    #[test]
    fn a_scoped_session_refuses_variables_and_encounters() {
        use nova_scenario::prelude::{NovaEventWorld, VariableLiteral};

        let (mut world, _, _) = scoped_world();
        let mut events = NovaEventWorld::default();
        events.insert_variable("raider_alive".to_string(), VariableLiteral::Boolean(true));
        world.insert_resource(events);
        world.init_resource::<nova_gameplay::prelude::GameEncounters>();
        let lines: [(&str, &[&str]); 4] = [
            ("variables", &[]),
            ("variables", &["raider_alive"]),
            ("encounters", &[]),
            ("encounter start", &["ambush"]),
        ];
        for (name, args) in lines {
            let result = run(&mut world, name, args);
            assert_eq!(result.status, CommandStatus::Refused, "{name}");
            assert_eq!(
                result.detail,
                format!("{name}: not available in a channel session; it reads scenario internals")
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

    /// An action runs only in live play. It is refused off a run, behind
    /// the pause menu or the debug window, and after the outcome; the
    /// command monitor is judged by what it covers, so over flight or over
    /// the interface the action reaches its operation.
    #[test]
    fn an_action_runs_only_in_live_play_and_over_the_monitor_by_what_it_covers() {
        use nova_gameplay::prelude::{GameStates, PauseStates};
        use nova_interface::terminal::prelude::NovaOsCloseTransition;
        use nova_scenario::prelude::{CurrentOutcome, OutcomeActionConfig, ScenarioOutcomeKind};

        let run = |world: &mut World| {
            execute(
                world,
                &CommandInvocation {
                    name: "job drop",
                    class: CommandClass::Action,
                    args: vec!["JOB-1".to_string()],
                },
            )
        };
        // The bare world holds no Jobs list: an action past the gate
        // reaches its operation and refuses there.
        const PAST_THE_GATE: &str = "job drop: No run is loaded";

        let mut world = bare_world();
        let result = run(&mut world);
        assert_eq!(result.status, CommandStatus::Refused);
        assert!(
            result.detail.contains("no run is in play"),
            "{}",
            result.detail
        );

        world.insert_resource(State::new(GameStates::Playing));
        for (pause, covered, expected) in [
            (PauseStates::Unpaused, PauseStates::Unpaused, PAST_THE_GATE),
            (PauseStates::Interface, PauseStates::Unpaused, PAST_THE_GATE),
            (PauseStates::Commands, PauseStates::Unpaused, PAST_THE_GATE),
            (PauseStates::Commands, PauseStates::Interface, PAST_THE_GATE),
            (
                PauseStates::Paused,
                PauseStates::Unpaused,
                "job drop: the game is paused; resume it first",
            ),
            (
                PauseStates::Commands,
                PauseStates::Paused,
                "job drop: the game is paused; resume it first",
            ),
            (
                PauseStates::Debug,
                PauseStates::Unpaused,
                "job drop: the debug window is open; close it first",
            ),
        ] {
            world.insert_resource(State::new(pause));
            world.insert_resource(NovaOsCloseTransition {
                closing: false,
                return_to: covered,
            });
            let result = run(&mut world);
            assert_eq!(
                result.status,
                CommandStatus::Refused,
                "{pause:?} over {covered:?}"
            );
            assert_eq!(result.detail, expected, "{pause:?} over {covered:?}");
        }

        world.insert_resource(State::new(PauseStates::Unpaused));
        world.insert_resource(CurrentOutcome(Some(OutcomeActionConfig::new(
            ScenarioOutcomeKind::Defeat,
            "lost",
        ))));
        assert_eq!(
            run(&mut world).detail,
            "job drop: the run has ended in defeat; start or load a game"
        );
    }

    /// An action never needs arming and never marks the run, and an offer
    /// handle that is not a number from 1 is an error that names the list.
    #[test]
    fn an_action_needs_no_arming_and_a_bad_offer_number_is_named() {
        use nova_gameplay::prelude::{GameStates, PauseStates, RunCheats};

        let mut world = bare_world();
        world.insert_resource(State::new(GameStates::Playing));
        world.insert_resource(State::new(PauseStates::Unpaused));
        let result = execute(
            &mut world,
            &CommandInvocation {
                name: "job accept",
                class: CommandClass::Action,
                args: vec!["0".to_string()],
            },
        );
        assert_eq!(result.status, CommandStatus::Error);
        assert_eq!(
            result.detail,
            "job accept: '0' is not an offer number; `jobs` numbers them from 1"
        );
        assert!(!world.resource::<RunCheats>().is_marked());
        assert!(!world.resource::<RunCheats>().is_armed());
    }
}
