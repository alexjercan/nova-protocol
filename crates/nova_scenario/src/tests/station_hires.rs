//! A hire takes a station's worker off its roster into the player's fleet.

use bevy::{ecs::system::RunSystemOnce, prelude::*};
use nova_events::prelude::{EntityId, GeneratedBodyId, Meters, MetersPerSecond3, SectorCoord};
use nova_gameplay::{
    prelude::*,
    test_support::{settle, test_items, unfinished_integrity_physics_app},
    transform::prelude::SmoothLookRotationPlugin,
};
use nova_ship::{flight::prelude::*, prelude::*};
use serde::Deserialize;

use crate::prelude::*;

#[derive(Deserialize)]
enum Entry {
    Section(SectionConfig),
}

fn section(id: &str, position: Vec3, prototype: &str) -> SpaceshipSectionConfig {
    SpaceshipSectionConfig {
        id: id.to_string(),
        position,
        rotation: Quat::IDENTITY,
        source: SectionSource::prototype(prototype),
    }
}

/// A plate, a flight computer beside it and a docking collar, no turret.
fn station_design() -> StationDesign {
    StationDesign {
        hull: ShipDesign {
            sections: vec![
                section("core", Vec3::ZERO, REINFORCED_HULL_SECTION_ID),
                section("bridge", Vec3::X, BASIC_CONTROLLER_SECTION_ID),
                section("collar", Vec3::NEG_Z, DOCKING_PORT_SECTION_ID),
            ],
            integrity: ShipIntegrityConfig {
                collapse_threshold: Some(0.5),
            },
            ..default()
        },
        services: vec![StationServiceType::Trade, StationServiceType::Refit],
        builds: Vec::new(),
        advancement: 0.0,
        storage_cap_g: 0,
        stock: ShipInventoryStock::default(),
        credits: 100,
        kept_port: "collar".to_string(),
    }
}

/// A plate and a flight computer: a small worker hull.
fn worker_design() -> ShipDesign {
    ShipDesign {
        sections: vec![
            section("plate", Vec3::ZERO, REINFORCED_HULL_SECTION_ID),
            section("helm", Vec3::X, BASIC_CONTROLLER_SECTION_ID),
        ],
        ..default()
    }
}

fn app() -> App {
    let mut app = unfinished_integrity_physics_app();
    app.add_plugins((
        SmoothLookRotationPlugin,
        PDControllerPlugin,
        SpaceshipSectionPlugin { render: false },
        SpaceshipPlugin,
        NovaFlightPlugin,
        FleetPlugin,
    ));
    let file = format!(
        "{}/../../assets/base/sections/base.content.ron",
        env!("CARGO_MANIFEST_DIR")
    );
    let sections: Vec<Entry> = ron::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    app.insert_resource(GameSections(
        sections
            .into_iter()
            .map(|Entry::Section(section)| section)
            .collect(),
    ));
    app.init_resource::<GameShipDesigns>();
    app.init_resource::<CargoCanisterIdAllocator>();
    app.insert_resource(test_items());
    app.finish();
    app
}

/// The workers `station` hires out, as the Station pane lists them.
fn for_hire(app: &mut App, station: Entity) -> Vec<Entity> {
    app.world_mut()
        .run_system_once(move |workers: StationWorkersForHire| workers.of(station))
        .unwrap()
}

/// How many live ships work for the station `station`.
fn roster(app: &mut App, station: &GeneratedBodyId) -> usize {
    let mut workers = app.world_mut().query::<&StationAssignment>();
    workers
        .iter(app.world())
        .filter(|assignment| assignment.station == *station)
        .count()
}

/// A patrol flying no order 500 m from its station is for hire there; a
/// hire takes it into the fleet under its own id and name, following the
/// player on the asked side, Player-sided and off the station's roster, so
/// the station hires it out no more.
#[test]
fn a_hire_takes_a_station_worker_into_the_fleet_and_off_its_roster() {
    let mut app = app();
    let origin = SectorCoord::new(0, 0, 0);
    let station_id = GeneratedBodyId::new(origin, "outpost_station", 0);
    let worker_id = GeneratedBodyId::new(origin, "outpost_station_worker", 2);
    let station = {
        let mut commands = app.world_mut().commands();
        let mut entity = commands.spawn((
            Transform::default(),
            EntityId::new(station_id.to_string()),
            station_id.clone(),
        ));
        station_scenario_object(
            &mut entity,
            &station_design(),
            &StationConfig {
                design: StationDesignSource::Inline(station_design()),
                allegiance: Allegiance::Neutral,
                derelict: false,
                initial_velocity: MetersPerSecond3::ZERO,
            },
        );
        entity.id()
    };
    let worker = app
        .world_mut()
        .spawn((
            spaceship_scenario_object(SpaceshipConfig {
                design: ShipDesignSource::Inline(worker_design()),
                controller: SpaceshipController::AI(AIControllerConfig::default()),
                ..default()
            }),
            Transform::from_translation(Meters(500.0).to_engine() * Vec3::X),
            EntityId::new(worker_id.to_string()),
            Name::new("Outpost patrol"),
            worker_id.clone(),
            StationAssignment {
                station: station_id.clone(),
                run: WorkerRunType::Patrol {
                    around: station_id.clone(),
                    radius: Meters(1_700.0),
                },
            },
        ))
        .id();
    let player = app.world_mut().spawn(Transform::default()).id();
    app.world_mut().flush();
    settle(&mut app);
    assert_eq!(for_hire(&mut app, station), [worker]);
    assert_eq!(roster(&mut app, &station_id), 1);

    app.world_mut().trigger(EscortHireRequest {
        entity: player,
        station,
        worker,
        side: FLEET_SIDES[1],
    });
    app.update();

    assert!(
        app.world().get_entity(worker).is_err(),
        "the hired worker's old root is gone"
    );
    let mut escorts = app.world_mut().query::<(
        Entity,
        &GeneratedBodyId,
        &Name,
        &AIFollow,
        Option<&Allegiance>,
    )>();
    let hired: Vec<_> = escorts
        .iter(app.world())
        .filter(|(_, id, ..)| **id == worker_id)
        .map(|(entity, _, name, follow, side)| {
            (
                entity,
                name.to_string(),
                follow.leader,
                follow.side,
                side.copied(),
            )
        })
        .collect();
    let [(escort, name, leader, side, allegiance)] = hired.as_slice() else {
        panic!("one escort carries the worker's id: {hired:?}");
    };
    assert_eq!(
        (name.as_str(), *leader, *side, *allegiance),
        (
            "Outpost patrol",
            player,
            FLEET_SIDES[1],
            Some(Allegiance::Player)
        )
    );
    assert!(app.world().entity(*escort).contains::<PlayerFleetMarker>());
    assert!(!app.world().entity(*escort).contains::<StationAssignment>());
    assert_eq!(
        roster(&mut app, &station_id),
        0,
        "the roster lost its patrol"
    );
    assert!(for_hire(&mut app, station).is_empty());
}
