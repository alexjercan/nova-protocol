//! What the live world can complete.
//!
//! The catalog says an argument is a ship or a section
//! ([`CommandArg::Live`](nova_command::prelude::CommandArg::Live)); only the world
//! knows which ones exist. This publishes the values under the tokens the
//! catalog names, and the terminal's Tab does the rest - so a new arg-bearing
//! command completes the moment it declares what its argument is. A ship
//! argument also completes the [`PLAYER_ALIAS`] keyword, and the sections
//! after it are the controlled hull's.

use bevy::prelude::*;
use nova_command::prelude::*;
use nova_events::prelude::{EntityId, SectorCoord, PLAYER_ALIAS};
use nova_gameplay::prelude::*;
use nova_input::prelude::*;
use nova_scenario::prelude::*;
use nova_ship::prelude::DockingSectionMarker;
use nova_world::prelude::{loaded_sectors, FrozenSectors, SectorRoot};

use crate::{cheats::UNLOCK_BANDS, lookup::Controlled};

/// Publish every live set the command catalog can complete against.
///
/// Runs only while the command modal is up, and [`CommandTerminal::merge_live_values`]
/// writes only on a real change, so a world that did not move does not flag the
/// terminal as changed.
pub(crate) fn publish_live_values(
    mut terminal: ResMut<CommandTerminal>,
    mut published_ships: Local<Vec<String>>,
    q_ships: Query<(Entity, &EntityId), With<SpaceshipRootMarker>>,
    q_controlled: Query<(Entity, Has<StationMarker>), Controlled>,
    q_stations: Query<&EntityId, (With<SpaceshipRootMarker>, With<StationMarker>)>,
    q_sections: Query<(&ChildOf, &EntityId, Has<DockingSectionMarker>), With<SectionMarker>>,
    q_sectors: Query<(Entity, &SectorRoot)>,
    frozen: Option<Res<FrozenSectors>>,
    scenarios: Option<Res<GameScenarios>>,
    items: Option<Res<GameItems>>,
    encounters: Option<Res<GameEncounters>>,
    research: Option<Res<GameResearchTree>>,
    events: Option<Res<NovaEventWorld>>,
    bindings: Option<Res<InputBindings>>,
) {
    let mut ships: Vec<(Entity, String)> = q_ships
        .iter()
        .map(|(entity, id)| (entity, id.0.clone()))
        .collect();
    ships.sort_by(|left, right| left.1.cmp(&right.1));

    let mut entries: Vec<(String, Vec<String>)> = vec![(
        live::SHIP.to_string(),
        ships
            .iter()
            .map(|(_, id)| id.clone())
            .chain([PLAYER_ALIAS.to_string()])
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
    let ports_of = |ship: Entity| codes_of(ship, true);
    for (entity, id) in &ships {
        entries.push((format!("{}:{id}", live::SECTION), sections_of(*entity)));
        entries.push((format!("{}:{id}", live::PORT), ports_of(*entity)));
    }
    // `@player` is no hull of its own: it offers the sections of the hull
    // `lookup::ship` resolves it to, and none while that is not one hull.
    let controlled: Vec<(Entity, bool)> = q_controlled.iter().collect();
    let (controlled_sections, controlled_ports, controls_a_station) = match controlled[..] {
        [(hull, station)] => (sections_of(hull), ports_of(hull), station),
        _ => (Vec::new(), Vec::new(), false),
    };
    entries.push((format!("{}:{PLAYER_ALIAS}", live::PORT), controlled_ports));
    entries.push((
        format!("{}:{PLAYER_ALIAS}", live::SECTION),
        controlled_sections,
    ));
    let mut stations: Vec<String> = q_stations.iter().map(|id| id.0.clone()).collect();
    stations.sort_unstable();
    stations.extend(controls_a_station.then(|| PLAYER_ALIAS.to_string()));
    entries.push((live::STATION.to_string(), stations));
    // A ship that died keeps its key, so empty it: `merge_live_values` only
    // ever adds, and a dead hull must stop completing.
    let live_ids: Vec<String> = ships.into_iter().map(|(_, id)| id).collect();
    for gone in published_ships.iter().filter(|id| !live_ids.contains(id)) {
        entries.push((format!("{}:{gone}", live::SECTION), Vec::new()));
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
    if let Some(encounters) = encounters {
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
    if let Some(events) = events {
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
