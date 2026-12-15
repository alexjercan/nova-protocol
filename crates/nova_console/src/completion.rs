//! What the live world can complete.
//!
//! The catalog says an argument is a ship or a section
//! ([`CommandArg::Live`](nova_command::prelude::CommandArg::Live)); only the world
//! knows which ones exist. This publishes the values under the tokens the
//! catalog names, and the terminal's Tab does the rest - so a new arg-bearing
//! command completes the moment it declares what its argument is. A ship
//! argument also completes the [`PLAYER_ALIAS`] keyword, and [`LOCK_ALIAS`]
//! while the travel lock is on a hull; the sections after one are its hull's.
//!
//! Under [`PlayerScopedCommands`] it publishes what the lookups resolve: the
//! owned hulls and their sections and ports, and no variable or encounter.

use bevy::prelude::*;
use nova_command::prelude::*;
use nova_events::prelude::{EntityId, SectorCoord, LOCK_ALIAS, PLAYER_ALIAS};
use nova_gameplay::prelude::*;
use nova_input::prelude::*;
use nova_scenario::prelude::*;
use nova_ship::prelude::{DockingSectionMarker, GameSections, ShipDesignSections, TravelLock};
use nova_world::prelude::{loaded_sectors, FrozenSectors, SectorRoot};

use crate::{
    cheats::UNLOCK_BANDS,
    lookup::{Controlled, OwnedHull},
};

/// Publish every live set the command catalog can complete against.
///
/// Runs only while the command modal is up, and [`CommandTerminal::merge_live_values`]
/// writes only on a real change, so a world that did not move does not flag the
/// terminal as changed.
pub(crate) fn publish_live_values(
    mut terminal: ResMut<CommandTerminal>,
    (mut published_ships, mut published_sockets): (Local<Vec<String>>, Local<Vec<String>>),
    scope: Option<Res<PlayerScopedCommands>>,
    q_ships: Query<(Entity, &EntityId), With<SpaceshipRootMarker>>,
    q_owned: Query<(), OwnedHull>,
    q_controlled: Query<(Entity, Option<&TravelLock>), Controlled>,
    q_stations: Query<(Entity, &EntityId), (With<SpaceshipRootMarker>, With<StationMarker>)>,
    (q_sections, q_designs): (
        Query<(&ChildOf, &EntityId, Has<DockingSectionMarker>), With<SectionMarker>>,
        Query<&ShipDesignSections>,
    ),
    q_sectors: Query<(Entity, &SectorRoot)>,
    frozen: Option<Res<FrozenSectors>>,
    scenarios: Option<Res<GameScenarios>>,
    (items, parts): (Option<Res<GameItems>>, Option<Res<GameSections>>),
    encounters: Option<Res<GameEncounters>>,
    research: Option<Res<GameResearchTree>>,
    events: Option<Res<NovaEventWorld>>,
    bindings: Option<Res<InputBindings>>,
) {
    let scoped = scope.is_some();
    let mut ships: Vec<(Entity, String)> = q_ships
        .iter()
        .filter(|(entity, _)| !scoped || q_owned.contains(*entity))
        .map(|(entity, id)| (entity, id.0.clone()))
        .collect();
    ships.sort_by(|left, right| left.1.cmp(&right.1));

    // The hulls `lookup::ship` resolves the keywords to.
    let controlled = q_controlled.single().ok();
    let locked = controlled
        .and_then(|(_, lock)| lock?.0)
        .filter(|target| ships.iter().any(|(ship, _)| ship == target));
    let mut entries: Vec<(String, Vec<String>)> = vec![(
        live::SHIP.to_string(),
        ships
            .iter()
            .map(|(_, id)| id.clone())
            .chain([PLAYER_ALIAS.to_string()])
            .chain(locked.map(|_| LOCK_ALIAS.to_string()))
            .collect(),
    )];
    // Section ids are per hull, so they are published UNDER their ship: two
    // gunships both carry `pdc_aft_port`, and `section <gunship id> <TAB>` has
    // to offer that hull's, not the union.
    let codes_of = |ship: Entity, ports_only: bool| {
        let mut codes: Vec<String> = q_sections
            .iter()
            .filter(|(child_of, _, port)| child_of.parent() == ship && (*port || !ports_only))
            .map(|(_, code, _)| code.0.clone())
            .collect();
        codes.sort_unstable();
        codes
    };
    let sections_of = |ship: Entity| codes_of(ship, false);
    let mut sockets = Vec::new();
    let mut lost = Vec::new();
    if let Some((ship, _)) = controlled {
        if let Ok(design) = q_designs.get(ship) {
            let live = sections_of(ship);
            for section in &design.0 {
                if live.contains(&section.id) {
                    let key = format!("{}:{}", live::SOCKET, section.id);
                    let points = section
                        .config
                        .base
                        .link_points
                        .iter()
                        .map(|point| point.id.clone())
                        .collect();
                    entries.push((key.clone(), points));
                    sockets.push(key);
                } else {
                    lost.push(section.id.clone());
                }
            }
        }
    }
    for key in published_sockets
        .iter()
        .filter(|key| !sockets.contains(key))
    {
        entries.push((key.clone(), Vec::new()));
    }
    *published_sockets = sockets;
    entries.push((
        live::PART.to_string(),
        parts.map_or_else(Vec::new, |parts| {
            parts.iter().map(|part| part.base.id.clone()).collect()
        }),
    ));
    let ports_of = |ship: Entity| codes_of(ship, true);
    for (entity, id) in &ships {
        let lost = if controlled.is_some_and(|(player, _)| player == *entity) {
            lost.clone()
        } else {
            Vec::new()
        };
        entries.push((format!("{}:{id}", live::LOST_SECTION), lost));
        entries.push((format!("{}:{id}", live::SECTION), sections_of(*entity)));
        entries.push((format!("{}:{id}", live::PORT), ports_of(*entity)));
    }
    let mut stations: Vec<String> = q_stations
        .iter()
        .filter(|(entity, _)| !scoped || q_owned.contains(*entity))
        .map(|(_, id)| id.0.clone())
        .collect();
    stations.sort_unstable();
    // A keyword is no hull of its own: it offers the sections of the hull it
    // names, and none while it names no hull.
    for (alias, hull) in [
        (PLAYER_ALIAS, controlled.map(|(hull, _)| hull)),
        (LOCK_ALIAS, locked),
    ] {
        entries.push((
            format!("{}:{alias}", live::SECTION),
            hull.map_or_else(Vec::new, sections_of),
        ));
        entries.push((
            format!("{}:{alias}", live::PORT),
            hull.map_or_else(Vec::new, ports_of),
        ));
        if hull.is_some_and(|hull| q_stations.contains(hull)) {
            stations.push(alias.to_string());
        }
    }
    entries.push((format!("{}:{PLAYER_ALIAS}", live::LOST_SECTION), lost));
    entries.push((live::STATION.to_string(), stations));
    // A ship that died keeps its key, so empty it: `merge_live_values` only
    // ever adds, and a dead hull must stop completing.
    let live_ids: Vec<String> = ships.into_iter().map(|(_, id)| id).collect();
    for gone in published_ships.iter().filter(|id| !live_ids.contains(id)) {
        entries.push((format!("{}:{gone}", live::SECTION), Vec::new()));
        entries.push((format!("{}:{gone}", live::LOST_SECTION), Vec::new()));
        entries.push((format!("{}:{gone}", live::PORT), Vec::new()));
    }
    *published_ships = live_ids;
    let sectors = frozen.map_or_else(Vec::new, |frozen| {
        loaded_sectors(&q_sectors, &frozen)
            .into_iter()
            .map(SectorCoord::slug)
            .collect()
    });
    entries.push((live::SECTOR.to_string(), sectors));

    if let Some(scenarios) = scenarios {
        let mut ids: Vec<String> = scenarios.keys().cloned().collect();
        ids.sort_unstable();
        entries.push((live::SCENARIO.to_string(), ids));
    }
    if let Some(items) = items {
        let ids: Vec<String> = items
            .iter()
            .map(|item| item.id.as_str().to_string())
            .collect();
        entries.push((live::ITEM.to_string(), ids));
    }
    // Scenario internals: the scope refuses the commands that take them.
    if let Some(encounters) = encounters.filter(|_| !scoped) {
        let ids: Vec<String> = encounters.0.keys().map(ToString::to_string).collect();
        entries.push((live::ENCOUNTER.to_string(), ids));
    }
    if let Some(research) = research {
        let nodes: Vec<String> = research.iter().map(|node| node.id.to_string()).collect();
        let bands = UNLOCK_BANDS.iter().map(|tier| tier.tag().to_string());
        entries.push((
            live::UNLOCK.to_string(),
            nodes.iter().cloned().chain(bands).collect(),
        ));
        entries.push((live::NODE.to_string(), nodes));
    }
    if let Some(events) = events.filter(|_| !scoped) {
        let mut names: Vec<String> = events.variables().map(|(key, _)| key.clone()).collect();
        names.sort_unstable();
        entries.push((live::VARIABLE.to_string(), names));
    }
    if let Some(bindings) = bindings {
        let mut names: Vec<String> = bindings
            .iter()
            .map(|action| wire_name(action.group, action.name))
            .collect();
        names.sort_unstable();
        entries.push((live::ACTION.to_string(), names));
        // Every source `bind` accepts, spelled the way the game prints it -
        // which is one of the spellings `InputSource::parse` reads back.
        entries.push((
            live::SOURCE.to_string(),
            InputSource::bindable()
                .map(|source| source.label())
                .collect(),
        ));
    }
    terminal.merge_live_values(entries);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_binding_command_completes_the_qualified_name() {
        let mut app = App::new();
        app.insert_resource(CommandTerminal::default());
        app.insert_resource(InputBindings::from_actions([ActionBinding::new(
            "mine",
            "FLIGHT",
            "Mine (hold)",
        )]));
        app.add_systems(Update, publish_live_values);
        app.update();

        let mut terminal = app.world_mut().resource_mut::<CommandTerminal>();
        terminal.insert_text("bindings fl");
        assert!(terminal.complete());
        assert_eq!(terminal.prompt(), "bindings flight.mine");

        terminal.reset_prompt();
        terminal.insert_text("bind fl");
        assert!(terminal.complete());
        assert_eq!(terminal.prompt(), "bind flight.mine");

        terminal.reset_prompt();
        terminal.insert_text("bind reset fl");
        assert!(terminal.complete());
        assert_eq!(terminal.prompt(), "bind reset flight.mine");
    }

    /// `@lock` completes only while the travel lock is on a hull, and the
    /// sections after it are that hull's.
    #[test]
    fn the_lock_keyword_completes_with_the_locked_hulls_sections() {
        let mut app = App::new();
        app.insert_resource(CommandTerminal::default());
        app.add_systems(Update, publish_live_values);
        let hull = |app: &mut App, id: &str, section: &str| {
            let ship = app
                .world_mut()
                .spawn((SpaceshipRootMarker, EntityId(id.to_string())))
                .id();
            app.world_mut()
                .spawn((ChildOf(ship), SectionMarker, EntityId(section.to_string())));
            ship
        };
        let tug = hull(&mut app, "tug", "drive");
        let depot = hull(&mut app, "depot", "bay");
        app.world_mut().entity_mut(depot).insert(StationMarker);
        app.world_mut()
            .entity_mut(tug)
            .insert((PlayerSpaceshipMarker, TravelLock(Some(depot))));
        let completes = |app: &mut App, typed: &str| {
            app.update();
            let mut terminal = app.world_mut().resource_mut::<CommandTerminal>();
            terminal.reset_prompt();
            terminal.insert_text(typed);
            terminal.complete().then(|| terminal.prompt().to_string())
        };
        for (typed, completed) in [
            ("repair @l", "repair @lock"),
            ("repair @lock ", "repair @lock bay"),
            ("repair @player ", "repair @player drive"),
            ("station @", "station @lock"),
        ] {
            assert_eq!(
                completes(&mut app, typed).as_deref(),
                Some(completed),
                "{typed}"
            );
        }

        app.world_mut().entity_mut(tug).insert(TravelLock(None));
        for typed in ["repair @l", "repair @lock ", "station @"] {
            assert_eq!(completes(&mut app, typed), None, "{typed}");
        }
    }

    /// Under the scope Tab offers only what the lookups resolve: the owned
    /// hulls and their sections, no other hull's id or section, and no
    /// variable or encounter.
    #[test]
    fn a_scoped_session_completes_only_owned_hulls_and_no_scenario_internals() {
        let mut app = App::new();
        app.insert_resource(CommandTerminal::default());
        app.insert_resource(PlayerScopedCommands);
        let mut events = NovaEventWorld::default();
        events.insert_variable("raider_alive".to_string(), VariableLiteral::Boolean(true));
        app.insert_resource(events);
        app.init_resource::<GameEncounters>();
        app.add_systems(Update, publish_live_values);
        let hull = |app: &mut App, id: &str, section: &str| {
            let ship = app
                .world_mut()
                .spawn((SpaceshipRootMarker, EntityId(id.to_string())))
                .id();
            app.world_mut().spawn((
                ChildOf(ship),
                SectionMarker,
                DockingSectionMarker,
                EntityId(section.to_string()),
            ));
            ship
        };
        let tug = hull(&mut app, "tug", "nose");
        let raider = hull(&mut app, "raider", "raider_gun");
        let outpost = hull(&mut app, "outpost", "outpost_bay");
        app.world_mut().entity_mut(outpost).insert(StationMarker);
        app.world_mut()
            .entity_mut(tug)
            .insert((PlayerSpaceshipMarker, TravelLock(Some(raider))));
        app.update();

        let terminal = app.world().resource::<CommandTerminal>();
        let values = terminal.live_values();
        assert_eq!(values[live::SHIP], ["tug", PLAYER_ALIAS]);
        assert!(values[live::STATION].is_empty());
        assert_eq!(values[&format!("{}:tug", live::PORT)], ["nose"]);
        for (token, offered) in values {
            for hidden in ["raider", "raider_gun", "outpost", "outpost_bay"] {
                assert!(!token.contains(hidden), "{token}");
                assert!(!offered.iter().any(|value| value == hidden), "{token}");
            }
        }
        assert!(!values.contains_key(live::VARIABLE));
        assert!(!values.contains_key(live::ENCOUNTER));
    }

    #[test]
    fn a_dock_completes_the_targets_ports_and_a_teleport_the_loaded_sectors() {
        let mut app = App::new();
        app.insert_resource(CommandTerminal::default());
        app.init_resource::<FrozenSectors>();
        app.add_systems(Update, publish_live_values);
        for (id, port) in [("tug", "nose"), ("depot", "bay")] {
            let ship = app
                .world_mut()
                .spawn((SpaceshipRootMarker, EntityId(id.to_string())))
                .id();
            app.world_mut().spawn((
                ChildOf(ship),
                SectionMarker,
                EntityId("hull_core".to_string()),
            ));
            app.world_mut().spawn((
                ChildOf(ship),
                SectionMarker,
                DockingSectionMarker,
                EntityId(port.to_string()),
            ));
        }
        app.world_mut()
            .spawn(SectorRoot(SectorCoord::new(0, 6, -2)));
        app.update();

        let mut terminal = app.world_mut().resource_mut::<CommandTerminal>();
        for (typed, completed) in [
            ("dock tug depot ", "dock tug depot bay"),
            ("teleport tug to s", "teleport tug to sector_0_6_n2"),
        ] {
            terminal.reset_prompt();
            terminal.insert_text(typed);
            assert!(terminal.complete(), "{typed}");
            assert_eq!(terminal.prompt(), completed);
        }
    }
}
