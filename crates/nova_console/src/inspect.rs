//! The ReadOnly commands: everything that looks and never touches.
//!
//! Each one answers from live state and returns rows, so the CRT and the
//! channel see the same text. Nothing here writes.

use bevy::prelude::*;
use nova_command::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_input::prelude::*;
use nova_interface::prelude::{NovaOsFlightLog, NovaOsFlightLogEntryKind};
use nova_scenario::prelude::*;
use nova_ship::prelude::*;

use crate::{
    lookup::{self, Resolved},
    surface::world_line,
};

const CLASS: CommandClass = CommandClass::ReadOnly;

/// `status`: the run and the world in a few lines.
pub fn status(world: &mut World) -> CommandResult {
    let cheats = world
        .get_resource::<RunCheats>()
        .copied()
        .unwrap_or_default();
    let ships = lookup::ships(world).len();
    let scope = lookup::hull_scope(world);
    let objectives = world
        .get_resource::<GameObjectives>()
        .map_or(0, |objectives| objectives.objectives.len());
    let line = world_line(world);
    CommandResult::ok("status", CLASS, line.clone()).with_rows(vec![
        TerminalRow::info(format!("WORLD ........ {line}")),
        TerminalRow::output(format!("SHIPS ........ {ships} {scope}")),
        TerminalRow::output(format!("OBJECTIVES ... {objectives} open")),
        TerminalRow::output(format!("CHEATS ....... {}", cheats.banner())),
    ])
}

/// `scenario`: what is loaded, and how it ended if it has.
pub fn scenario(world: &mut World) -> CommandResult {
    let Some(config) = world
        .get_resource::<CurrentScenario>()
        .and_then(|current| current.0.clone())
    else {
        return CommandResult::ok("scenario", CLASS, "no scenario loaded")
            .with_rows(vec![TerminalRow::warn("No scenario is loaded.")]);
    };
    let outcome = world
        .get_resource::<CurrentOutcome>()
        .and_then(|outcome| outcome.0.as_ref().map(|config| config.outcome));
    let outcome_line = match outcome {
        Some(ScenarioOutcomeKind::Victory) => "victory",
        Some(ScenarioOutcomeKind::Defeat) => "defeat",
        None => "undecided",
    };
    CommandResult::ok("scenario", CLASS, format!("{} / {outcome_line}", config.id)).with_rows(vec![
        TerminalRow::info(format!("ID ........... {}", config.id)),
        TerminalRow::output(format!("NAME ......... {}", config.name)),
        TerminalRow::output(format!("STATE ........ {}", world_line(world))),
        TerminalRow::output(format!("OUTCOME ...... {outcome_line}")),
    ])
}

/// `ships`: every live hull a command may name, stations included, by id.
pub fn ships(world: &mut World) -> CommandResult {
    let ships = lookup::ships(world);
    let scope = lookup::hull_scope(world);
    if ships.is_empty() {
        return CommandResult::ok("ships", CLASS, format!("no ships are {scope}"))
            .with_rows(vec![TerminalRow::warn(format!("No ships are {scope}."))]);
    }
    let rows = ships
        .iter()
        .map(|(entity, id)| {
            let entity = world.entity(*entity);
            let kind = if entity.contains::<StationMarker>() {
                "station"
            } else {
                "ship"
            };
            let control = if entity.contains::<PlayerSpaceshipMarker>() {
                PLAYER_ALIAS
            } else if entity.contains::<OwnedShipMarker>()
                || entity.contains::<OwnedStationMarker>()
            {
                "owned"
            } else {
                "-"
            };
            vec![
                id.clone(),
                kind.to_string(),
                allegiance_label(entity),
                health_line(entity.get::<Health>()),
                control.to_string(),
            ]
        })
        .collect();
    CommandResult::ok("ships", CLASS, format!("{} {scope}", ships.len()))
        .with_rows(table(&["ID", "KIND", "SIDE", "INTEGRITY", "CONTROL"], rows))
}

/// `stations`: every live station a command may name, by id.
pub fn stations(world: &mut World) -> CommandResult {
    let stations = lookup::stations(world);
    let scope = lookup::hull_scope(world);
    if stations.is_empty() {
        return CommandResult::ok("stations", CLASS, format!("no stations are {scope}"))
            .with_rows(vec![TerminalRow::warn(format!("No stations are {scope}."))]);
    }
    let rows = stations
        .iter()
        .map(|(entity, id)| {
            let entity = world.entity(*entity);
            vec![
                id.clone(),
                allegiance_label(entity),
                health_line(entity.get::<Health>()),
                station_advancement(entity).to_string(),
                station_state(entity).to_string(),
            ]
        })
        .collect();
    CommandResult::ok("stations", CLASS, format!("{} {scope}", stations.len())).with_rows(table(
        &["ID", "SIDE", "INTEGRITY", "ADVANCEMENT", "STATE"],
        rows,
    ))
}

/// `station <station>`: one station's identity, integrity, advancement and state.
pub fn station(world: &mut World, id: &str) -> Resolved {
    let entity = lookup::station(world, id).or_error("station", CLASS)?;
    let id = &lookup::ship_id(world, entity);
    let sections = lookup::sections(world, entity).len();
    let entity = world.entity(entity);
    let (advancement, state) = (station_advancement(entity), station_state(entity));
    Ok(
        CommandResult::ok("station", CLASS, format!("{id}: {advancement}, {state}")).with_rows(
            vec![
                TerminalRow::info(format!("ID ........... {id}")),
                TerminalRow::output(format!("NAME ......... {}", name_line(entity, id))),
                TerminalRow::output(format!("SIDE ......... {}", allegiance_label(entity))),
                TerminalRow::output(format!(
                    "INTEGRITY .... {}",
                    health_line(entity.get::<Health>())
                )),
                TerminalRow::output(format!("SECTIONS ..... {sections}")),
                TerminalRow::output(format!("ADVANCEMENT .. {advancement}")),
                TerminalRow::output(format!("STATE ........ {state}")),
            ],
        ),
    )
}

/// The displayed civilization advancement of a station.
fn station_advancement(station: EntityRef) -> String {
    station.get::<StationAdvancement>().map_or_else(
        || "-".to_string(),
        |advancement| format!("{:.0}%", advancement.0 * 100.0),
    )
}

/// Whose a station is, or that it is dead. A dead station the player owns
/// reads as dead; a station the player owns carries no law.
fn station_state(station: EntityRef) -> &'static str {
    if station.contains::<DerelictShipMarker>() {
        "derelict"
    } else if station.contains::<OwnedStationMarker>() {
        "owned"
    } else if station.contains::<LawfulStationMarker>() {
        "lawful"
    } else {
        "-"
    }
}

/// `inventory [target]`: one hull's load and stacks.
pub fn inventory(world: &mut World, target: Option<&str>) -> Resolved {
    const NAME: &str = "inventory";
    let ship = lookup::target(world, target).or_error(NAME, CLASS)?;
    let ship_id = lookup::ship_id(world, ship);
    let (Some(items), Some(hold)) = (
        world.get_resource::<GameItems>(),
        world.get::<ShipInventory>(ship),
    ) else {
        return Err(CommandResult::error(
            NAME,
            Some(CLASS),
            format!("'{ship_id}' has no inventory; the world is inconsistent"),
        ));
    };
    let load = format!(
        "{} / {}",
        kg_text(u64::from(hold.used_g(items))),
        kg_text(u64::from(hold.capacity_g()))
    );
    let mut rows = vec![
        TerminalRow::info(format!("SHIP ......... {ship_id}")),
        TerminalRow::output(format!("LOAD ......... {load}")),
    ];
    if !hold.is_empty() {
        rows.extend(table(
            &["ITEM", "COUNT", "MASS"],
            hold.stacks()
                .map(|(item, count)| {
                    vec![
                        item.to_string(),
                        count.to_string(),
                        kg_text(items.design(item).stack_mass_g(count)),
                    ]
                })
                .collect(),
        ));
    }
    Ok(CommandResult::ok(NAME, CLASS, format!("{ship_id}: {load}")).with_rows(rows))
}

/// `credits [target]`: one hull's balance.
pub fn credits(world: &mut World, target: Option<&str>) -> Resolved {
    const NAME: &str = "credits";
    let ship = lookup::target(world, target).or_error(NAME, CLASS)?;
    let ship_id = lookup::ship_id(world, ship);
    let Some(ShipCredits(held)) = world.get::<ShipCredits>(ship) else {
        return Err(CommandResult::error(
            NAME,
            Some(CLASS),
            format!("'{ship_id}' holds no credits; the world is inconsistent"),
        ));
    };
    let detail = format!("{ship_id}: {held} cr");
    Ok(CommandResult::ok(NAME, CLASS, detail.clone()).with_rows(vec![TerminalRow::output(detail)]))
}

/// `where [target]`: one hull's sector and position.
pub fn position(world: &mut World, target: Option<&str>) -> Resolved {
    const NAME: &str = "where";
    let ship = lookup::target(world, target).or_error(NAME, CLASS)?;
    let ship_id = lookup::ship_id(world, ship);
    // Avian's pose, because the transforms stand still while the clock does.
    let Some(pose) = HullPose::of(world, ship) else {
        return Err(CommandResult::error(
            NAME,
            Some(CLASS),
            format!("'{ship_id}' has no position; the world is inconsistent"),
        ));
    };
    let at = Meters3::from_engine(pose.position);
    // A fixed scene streams no sectors.
    let sector = world
        .get_resource::<ChartSectorEdge>()
        .map(|edge| (SectorCoord::containing(at, edge.0), edge.0));
    let sector_name = sector.map_or("none".to_string(), |(coord, _)| coord.to_string());
    let spot = format!(
        "{:.0}, {:.0}, {:.0} m",
        at.x().get(),
        at.y().get(),
        at.z().get()
    );
    let mut rows = vec![
        TerminalRow::info(format!("ID ........... {ship_id}")),
        TerminalRow::output(format!("SECTOR ....... {sector_name}")),
        TerminalRow::output(format!("POSITION ..... {spot}")),
    ];
    if let Some((coord, edge)) = sector {
        // Whole meters towards the centre, which never leave the sector.
        let [x, y, z] = (at.0 - coord.centre(edge).0)
            .to_array()
            .map(|meters| meters as i64);
        rows.push(TerminalRow::output(format!(
            "TELEPORT ..... {} {x} {y} {z}",
            coord.slug()
        )));
    }
    Ok(CommandResult::ok(
        NAME,
        CLASS,
        format!("{ship_id}: sector {sector_name}, {spot}"),
    )
    .with_rows(rows))
}

/// `research [node]`: the player's research, or one node of the tree.
pub fn research(world: &mut World, node: Option<&str>) -> CommandResult {
    const NAME: &str = "research";
    let (Some(tree), Some(research)) = (
        world.get_resource::<GameResearchTree>(),
        world.get_resource::<PlayerResearch>(),
    ) else {
        return CommandResult::error(NAME, Some(CLASS), "no research is loaded");
    };
    if let Some(id) = node {
        let Some(node) = tree.get(&id.into()) else {
            return CommandResult::error(
                NAME,
                Some(CLASS),
                format!("no research node named '{id}'; `research` lists them"),
            );
        };
        let state = node_state(tree, research, node);
        let needs: Vec<&str> = node
            .needs
            .iter()
            .map(ResearchNodeDesignId::as_str)
            .collect();
        return CommandResult::ok(NAME, CLASS, format!("{id}: {state}")).with_rows(vec![
            TerminalRow::info(format!("ID ........... {id}")),
            TerminalRow::output(format!("NAME ......... {}", node.name)),
            TerminalRow::output(format!("STATE ........ {state}")),
            TerminalRow::output(format!(
                "UNITS ........ {}",
                units_line(tree, research, node)
            )),
            TerminalRow::output(format!("NEEDS ........ {}", list_or_dash(&needs))),
            TerminalRow::output(format!("ABOUT ........ {}", node.description())),
        ]);
    }
    let held = tree.iter().filter(|node| research.holds(&node.id)).count();
    let queue: Vec<&str> = research
        .queue
        .iter()
        .map(ResearchNodeDesignId::as_str)
        .collect();
    let summary = format!("{held} of {} held", tree.len());
    CommandResult::ok(NAME, CLASS, summary)
        .with_rows(vec![
            TerminalRow::output(format!("HELD ......... {held} of {}", tree.len())),
            TerminalRow::output(format!("QUEUE ........ {}", list_or_dash(&queue))),
        ])
        .and_rows(table(
            &["ID", "DEPTH", "UNITS", "STATE"],
            tree.iter()
                .map(|node| {
                    vec![
                        node.id.to_string(),
                        tree.node_depth(&node.id)
                            .expect("validated graph")
                            .to_string(),
                        units_line(tree, research, node),
                        node_state(tree, research, node),
                    ]
                })
                .collect(),
        ))
}

/// Where a node stands for the player.
fn node_state(
    tree: &GameResearchTree,
    research: &PlayerResearch,
    node: &ResearchNodeDesign,
) -> String {
    let queued = research.queue.iter().position(|id| *id == node.id);
    match (research.level(&node.id), queued) {
        (_, Some(0)) => "running".to_string(),
        (_, Some(_)) => "queued".to_string(),
        (level, None) if level > 1 => format!("done, level {level}"),
        (_, None) if research.done.contains(&node.id) => "done".to_string(),
        (_, None) if research.holds(&node.id) => "granted".to_string(),
        // Queueing a node queues what it needs, so this is only what is next.
        _ if research.researchable(tree, &node.id)
            && node.needs.iter().all(|need| research.holds(need)) =>
        {
            "open".to_string()
        }
        _ => "locked".to_string(),
    }
}

/// The units done of the ones a node's next level takes.
fn units_line(
    tree: &GameResearchTree,
    research: &PlayerResearch,
    node: &ResearchNodeDesign,
) -> String {
    let wanted = if research.researchable(tree, &node.id) {
        research
            .next_units(tree, &node.id)
            .unwrap_or_else(|| node.total_units())
    } else {
        node.total_units()
    };
    format!("{}/{wanted}", research.units_of(tree, &node.id))
}

fn list_or_dash(words: &[&str]) -> String {
    if words.is_empty() {
        "-".to_string()
    } else {
        words.join(", ")
    }
}

/// `encounters`: the loaded encounters, and which one is live.
pub fn encounters(world: &mut World) -> CommandResult {
    const NAME: &str = "encounters";
    let Some(designs) = world.get_resource::<GameEncounters>() else {
        return CommandResult::error(NAME, Some(CLASS), "no encounters are loaded");
    };
    let live = world
        .get_resource::<Encounters>()
        .and_then(|record| record.live.as_ref());
    let rows = designs
        .0
        .values()
        .map(|design| {
            let kind = match design.kind {
                EncounterType::Hail { .. } => "hail",
                EncounterType::Ambush(_) => "ambush",
                EncounterType::Derelict(_) => "derelict",
            };
            let state = match live {
                Some(live) if live.design == design.id => "live",
                _ => "-",
            };
            vec![design.id.to_string(), kind.to_string(), state.to_string()]
        })
        .collect();
    CommandResult::ok(NAME, CLASS, format!("{} loaded", designs.0.len()))
        .with_rows(table(&["ID", "KIND", "STATE"], rows))
}

/// `ship <ship>`: one hull's identity, allegiance, integrity and magazines.
pub fn ship(world: &mut World, id: &str) -> Resolved {
    let entity = lookup::ship(world, id).or_error("ship", CLASS)?;
    let id = &lookup::ship_id(world, entity);
    let sections = lookup::sections(world, entity).len();
    let ammo = ammo_line(world, entity);
    let entity = world.entity(entity);
    Ok(
        CommandResult::ok("ship", CLASS, format!("{id}: {sections} sections")).with_rows(vec![
            TerminalRow::info(format!("ID ........... {id}")),
            TerminalRow::output(format!("NAME ......... {}", name_line(entity, id))),
            TerminalRow::output(format!("SIDE ......... {}", allegiance_label(entity))),
            TerminalRow::output(format!(
                "INTEGRITY .... {}",
                health_line(entity.get::<Health>())
            )),
            TerminalRow::output(format!("SECTIONS ..... {sections}")),
            TerminalRow::output(format!("AMMO ......... {ammo}")),
        ]),
    )
}

/// `sections [ship]`: one hull's sections, one line each.
pub fn sections(world: &mut World, ship_id: Option<&str>) -> Resolved {
    let entity = lookup::target(world, ship_id).or_error("sections", CLASS)?;
    let ship_id = &lookup::ship_id(world, entity);
    let sections = lookup::sections(world, entity);
    if sections.is_empty() {
        return Ok(
            CommandResult::ok("sections", CLASS, format!("{ship_id} has no sections")).with_rows(
                vec![TerminalRow::warn(format!("'{ship_id}' has no sections."))],
            ),
        );
    }
    let width = sections.iter().map(|(_, id)| id.len()).max().unwrap_or(0);
    let rows = sections
        .iter()
        .map(|(entity, id)| {
            TerminalRow::output(format!(
                "  {id:width$}  {}",
                section_summary(world, *entity)
            ))
        })
        .collect();
    Ok(CommandResult::ok(
        "sections",
        CLASS,
        format!("{} on {ship_id}", sections.len()),
    )
    .with_rows(rows))
}

/// `section <ship> <section>`: one section's kind, integrity and magazine.
///
/// The ship is part of the address because a section id is unique to its hull:
/// two gunships in one scenario both carry `pdc_aft_port`.
pub fn section(world: &mut World, ship_id: &str, id: &str) -> Resolved {
    let ship = lookup::ship(world, ship_id).or_error("section", CLASS)?;
    let ship_id = &lookup::ship_id(world, ship);
    let entity = lookup::section(world, ship, id).or_error("section", CLASS)?;
    let entity_ref = world.entity(entity);
    let health = entity_ref.get::<Health>().cloned();
    let reload = entity_ref.get::<SectionReload>().cloned();
    let kind = section_kind_label(world, entity);
    Ok(
        CommandResult::ok("section", CLASS, format!("{ship_id} {id}: {kind}")).with_rows(vec![
            TerminalRow::info(format!("ID ........... {id}")),
            TerminalRow::output(format!("SHIP ......... {ship_id}")),
            TerminalRow::output(format!("KIND ......... {kind}")),
            TerminalRow::output(format!("INTEGRITY .... {}", health_line(health.as_ref()))),
            TerminalRow::output(format!("MAGAZINE ..... {}", magazine_line(entity_ref))),
            TerminalRow::output(format!("RELOAD ....... {}", reload_line(reload))),
        ]),
    )
}

/// `objectives`: what the panel is showing.
pub fn objectives(world: &mut World) -> CommandResult {
    let objectives = world
        .get_resource::<GameObjectives>()
        .map(|objectives| objectives.objectives.clone())
        .unwrap_or_default();
    if objectives.is_empty() {
        return CommandResult::ok("objectives", CLASS, "no open objectives")
            .with_rows(vec![TerminalRow::warn("No objectives are open.")]);
    }
    // The panel holds only OPEN objectives - completing one removes it - so an
    // objective that is here is open, and there is no completed half to list.
    let rows = objectives
        .iter()
        .map(|objective| {
            TerminalRow::output(format!("  [ ] {}  {}", objective.id, objective.message))
        })
        .collect();
    CommandResult::ok("objectives", CLASS, format!("{} open", objectives.len())).with_rows(rows)
}

/// `log`: the flight log, oldest first - comms, objective cards going up and
/// coming down, and what the ship's own systems report, such as a dropped
/// combat lock. Each row carries its index and a label naming its kind.
pub(crate) fn log(world: &World) -> CommandResult {
    let entries = world
        .get_resource::<NovaOsFlightLog>()
        .map(|log| log.entries.as_slice())
        .unwrap_or_default();
    if entries.is_empty() {
        return CommandResult::ok("log", CLASS, "empty")
            .with_rows(vec![TerminalRow::warn("The flight log is empty.")]);
    }
    let rows = entries
        .iter()
        .enumerate()
        .map(|(index, entry)| {
            let text = match entry.kind {
                NovaOsFlightLogEntryKind::Comms => format!(
                    "COMMS {} > {}",
                    entry.speaker.as_deref().unwrap_or("UNKNOWN").to_uppercase(),
                    entry.message
                ),
                NovaOsFlightLogEntryKind::ObjectivePosted => format!("OBJ + {}", entry.message),
                NovaOsFlightLogEntryKind::ObjectiveCompleted => format!("OBJ x {}", entry.message),
                NovaOsFlightLogEntryKind::System => format!("SYS ! {}", entry.message),
            };
            let text = format!("{:04} {text}", index + 1);
            match entry.kind {
                NovaOsFlightLogEntryKind::ObjectivePosted => TerminalRow::warn(text),
                NovaOsFlightLogEntryKind::Comms => TerminalRow::output(text),
                NovaOsFlightLogEntryKind::ObjectiveCompleted | NovaOsFlightLogEntryKind::System => {
                    TerminalRow::info(text)
                }
            }
        })
        .collect();
    CommandResult::ok("log", CLASS, format!("{} entries", entries.len())).with_rows(rows)
}

/// `variables [name]`: every scenario variable and its value, or one.
pub fn variables(world: &mut World, name: Option<&str>) -> CommandResult {
    let Some(event_world) = world.get_resource::<NovaEventWorld>() else {
        return match name {
            Some(_) => {
                CommandResult::error("variables", Some(CLASS), "no scenario runtime is loaded")
            }
            None => CommandResult::ok("variables", CLASS, "no scenario runtime")
                .with_rows(vec![TerminalRow::warn("No scenario runtime is loaded.")]),
        };
    };
    if let Some(name) = name {
        return match event_world.get_variable(name) {
            Some(value) => {
                let line = format!("{name} = {}", literal(value));
                CommandResult::ok("variables", CLASS, line.clone())
                    .with_rows(vec![TerminalRow::output(line)])
            }
            None => CommandResult::error(
                "variables",
                Some(CLASS),
                format!("no variable named '{name}'"),
            ),
        };
    }
    let mut pairs: Vec<(String, String)> = event_world
        .variables()
        .map(|(key, value)| (key.clone(), literal(value)))
        .collect();
    pairs.sort();
    if pairs.is_empty() {
        return CommandResult::ok("variables", CLASS, "no variables")
            .with_rows(vec![TerminalRow::warn("This scenario holds no variables.")]);
    }
    let width = pairs.iter().map(|(key, _)| key.len()).max().unwrap_or(0);
    let rows = pairs
        .iter()
        .map(|(key, value)| TerminalRow::output(format!("  {key:width$}  {value}")))
        .collect();
    CommandResult::ok("variables", CLASS, format!("{} live", pairs.len())).with_rows(rows)
}

/// `bindings [action]`: list input actions, or inspect one, by the qualified
/// name `bind` takes.
pub fn bindings(world: &mut World, action: Option<&str>) -> CommandResult {
    let Some(table) = world.get_resource::<InputBindings>() else {
        return CommandResult::error("bindings", Some(CLASS), "no input registry is loaded");
    };
    let live = world.get_resource::<ActiveContexts>();
    let Some(name) = action else {
        let width = table
            .iter()
            .map(|action| wire_name(action.group, action.name).len())
            .max()
            .unwrap_or(0);
        let rows: Vec<TerminalRow> = table
            .iter()
            .map(|action| {
                let mark = live.map_or(' ', |live| {
                    if live.is_live(action.context) {
                        '*'
                    } else {
                        ' '
                    }
                });
                TerminalRow::output(format!(
                    "{mark} {:width$}  {}",
                    wire_name(action.group, action.name),
                    action.keyboard_display()
                ))
            })
            .collect();
        let count = rows.len();
        return CommandResult::ok("bindings", CLASS, format!("{count} actions"))
            .with_rows(rows)
            .and_rows([TerminalRow::dim("* can fire right now.")]);
    };
    let Some(action) = table.by_wire_name(name) else {
        return CommandResult::error("bindings", Some(CLASS), format!("no action named '{name}'"));
    };
    let context = live.map_or("unknown", |live| {
        if live.is_live(action.context) {
            "live"
        } else {
            "not live"
        }
    });
    CommandResult::ok(
        "bindings",
        CLASS,
        format!("{name}: {}", action.keyboard_display()),
    )
    .with_rows(vec![
        TerminalRow::info(format!("{name} - {}", action.label)),
        TerminalRow::output(format!("GROUP ........ {}", action.group)),
        TerminalRow::output(format!("KEYBOARD ..... {}", action.keyboard_display())),
        TerminalRow::output(format!("GAMEPAD ...... {}", action.gamepad_display())),
        TerminalRow::output(format!("CONTEXT ...... {:?} ({context})", action.context)),
    ])
}

/// `cheats status`: arming and the run mark.
pub fn cheats_status(world: &mut World) -> CommandResult {
    let cheats = world
        .get_resource::<RunCheats>()
        .copied()
        .unwrap_or_default();
    let locked = world.contains_resource::<CheatsLockedAtLaunch>();
    let mut rows = vec![
        TerminalRow::output(format!(
            "ARMED ........ {}",
            if cheats.is_armed() { "yes" } else { "no" }
        )),
        TerminalRow::new(
            if cheats.is_marked() {
                TerminalRowKind::Warn
            } else {
                TerminalRowKind::Output
            },
            format!(
                "RUN .......... {}",
                if cheats.is_marked() {
                    "marked"
                } else {
                    "clean"
                }
            ),
        ),
    ];
    if locked {
        rows.push(TerminalRow::warn(
            "LOCKED ....... this session refuses cheats - launch with --cheats",
        ));
    }
    CommandResult::ok("cheats status", CLASS, cheats.banner()).with_rows(rows)
}

/// Rows under a header, every column padded to its widest cell.
pub(crate) fn table(header: &[&str], rows: Vec<Vec<String>>) -> Vec<TerminalRow> {
    let width = |column: usize| {
        rows.iter()
            .map(|row| row[column].len())
            .chain([header[column].len()])
            .max()
            .unwrap_or(0)
    };
    let widths: Vec<usize> = (0..header.len()).map(width).collect();
    let line = |cells: Vec<&str>| {
        let padded: Vec<String> = cells
            .iter()
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:width$}"))
            .collect();
        format!("  {}", padded.join("  ")).trim_end().to_string()
    };
    let mut lines = vec![TerminalRow::info(line(header.to_vec()))];
    lines.extend(
        rows.iter()
            .map(|row| TerminalRow::output(line(row.iter().map(String::as_str).collect()))),
    );
    lines
}

/// What a root is called, its [`ContactName`], or its id when it has no
/// name.
fn name_line(root: EntityRef, id: &str) -> String {
    ContactName::of(root.get::<Name>(), root.get::<HullIdentity>())
        .map_or_else(|| id.to_string(), |name| name.to_string())
}

/// One section's listing line: kind, integrity and magazine.
fn section_summary(world: &World, entity: Entity) -> String {
    let entity_ref = world.entity(entity);
    let health = entity_ref.get::<Health>().cloned();
    format!(
        "{:<10} {:<12} {}",
        section_kind_label(world, entity),
        health_line(health.as_ref()),
        magazine_line(entity_ref)
    )
}

fn allegiance_label(root: EntityRef) -> String {
    match root.get::<Allegiance>() {
        Some(Allegiance::Player) => "player".to_string(),
        Some(Allegiance::Enemy) => "enemy".to_string(),
        Some(Allegiance::Neutral) => "neutral".to_string(),
        None => "unaligned".to_string(),
    }
}

fn section_kind_label(world: &World, entity: Entity) -> String {
    match world.entity(entity).get::<SectionClass>() {
        Some(class) => format!("{class:?}").to_lowercase(),
        None => "section".to_string(),
    }
}

fn health_line(health: Option<&Health>) -> String {
    match health {
        Some(health) => format!("{:.0}/{:.0}", health.current, health.max),
        None => "-".to_string(),
    }
}

fn magazine_line(section: EntityRef) -> String {
    if let Some(ammo) = section.get::<SectionAmmo>() {
        return format!("{}/{}", ammo.rounds, ammo.capacity);
    }
    // The cheat took the magazine off and kept what it was, so the shell
    // can say WHY a weapon has none rather than reporting it as unarmed.
    if section.contains::<SuspendedSectionAmmo>() {
        return "unlimited (cheat)".to_string();
    }
    match section.get::<SectionClass>() {
        Some(class) if class.is_weapon() => "unlimited".to_string(),
        _ => "-".to_string(),
    }
}

fn reload_line(reload: Option<SectionReload>) -> String {
    match reload {
        Some(reload) => format!(
            "{:.1}s / {} rounds ({:.1}s elapsed)",
            reload.delay, reload.amount, reload.elapsed
        ),
        None => "none".to_string(),
    }
}

/// How full a ship's magazines are, as one line.
fn ammo_line(world: &mut World, ship: Entity) -> String {
    let sections = lookup::sections(world, ship);
    let mut finite = 0usize;
    let mut unlimited = 0usize;
    for (entity, _) in &sections {
        let entity_ref = world.entity(*entity);
        if entity_ref.get::<SectionAmmo>().is_some() {
            finite += 1;
        } else if entity_ref.get::<SuspendedSectionAmmo>().is_some() {
            unlimited += 1;
        }
    }
    match (finite, unlimited) {
        (0, 0) => "no magazines".to_string(),
        (finite, 0) => format!("{finite} finite"),
        (0, unlimited) => format!("{unlimited} unlimited (cheat)"),
        (finite, unlimited) => format!("{finite} finite, {unlimited} unlimited (cheat)"),
    }
}

/// A variable's value as the shell prints it.
fn literal(value: &VariableLiteral) -> String {
    match value {
        VariableLiteral::Number(number) => format!("{number}"),
        VariableLiteral::Boolean(flag) => format!("{flag}"),
        VariableLiteral::String(text) => text.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `ships` columns come from the hull's own state: a Switch moves
    /// `@player` and nothing else, and a station is told from a ship.
    #[test]
    fn ships_names_kind_side_integrity_and_control_per_column() {
        let mut world = World::new();
        let player = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                EntityId("owned_hull_0".to_string()),
                Allegiance::Player,
                Health {
                    current: 450.0,
                    max: 500.0,
                },
            ))
            .id();
        let station = world
            .spawn((
                SpaceshipRootMarker,
                StationMarker,
                OwnedStationMarker,
                EntityId("yard".to_string()),
                Allegiance::Player,
            ))
            .id();
        world.spawn((
            SpaceshipRootMarker,
            EntityId("raider".to_string()),
            Allegiance::Enemy,
        ));
        let lines = |world: &mut World| -> Vec<String> {
            ships(world).rows.into_iter().map(|row| row.text).collect()
        };
        assert_eq!(
            lines(&mut world),
            [
                "  ID            KIND     SIDE    INTEGRITY  CONTROL",
                "  owned_hull_0  ship     player  450/500    @player",
                "  raider        ship     enemy   -          -",
                "  yard          station  player  -          owned",
            ]
        );

        world
            .entity_mut(player)
            .remove::<PlayerSpaceshipMarker>()
            .insert(OwnedShipMarker);
        world.entity_mut(station).insert(PlayerSpaceshipMarker);
        assert_eq!(
            lines(&mut world),
            [
                "  ID            KIND     SIDE    INTEGRITY  CONTROL",
                "  owned_hull_0  ship     player  450/500    owned",
                "  raider        ship     enemy   -          -",
                "  yard          station  player  -          @player",
            ]
        );
    }

    #[test]
    fn bindings_list_and_lookup_use_wire_names_and_reject_unknown_groups() {
        let mut world = World::new();
        world.insert_resource(InputBindings::from_actions([
            ActionBinding::new("mine", "FLIGHT", "Mine (hold)")
                .keyboard([InputSource::Keyboard(KeyCode::KeyV)]),
            ActionBinding::new("viewer_next", "NOVA OS", "Next"),
        ]));

        let list = bindings(&mut world, None);
        assert_eq!(list.status, CommandStatus::Ok);
        assert!(list.rows[0].text.contains("flight.mine"));
        assert!(list.rows[1].text.contains("nova_os.viewer_next"));

        let qualified = bindings(&mut world, Some("flight.mine"));
        assert_eq!(qualified.status, CommandStatus::Ok);
        assert_eq!(qualified.detail, "flight.mine: V");
        assert_eq!(qualified.rows[0].text, "flight.mine - Mine (hold)");

        for unknown in ["mine", "targeting.mine", "flight.unknown"] {
            let result = bindings(&mut world, Some(unknown));
            assert_eq!(result.status, CommandStatus::Error);
            assert_eq!(result.detail, format!("no action named '{unknown}'"));
        }
    }
}
