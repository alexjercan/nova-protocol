//! A buy takes a station's worker off its roster into the player's fleet; a
//! hire takes it into the fleet on its roster, under a contract.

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

/// The workers `station` offers, as the Management pane lists them.
fn on_offer(app: &mut App, station: Entity) -> Vec<Entity> {
    app.world_mut()
        .run_system_once(move |workers: StationWorkersOnOffer| workers.of(station))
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

/// The fixture: a station, its patrol flying no order 500 m off, and the
/// player's ship root.
struct Stage {
    station: Entity,
    station_id: GeneratedBodyId,
    worker: Entity,
    worker_id: GeneratedBodyId,
    player: Entity,
}

fn stage(app: &mut App) -> Stage {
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
    settle(app);
    Stage {
        station,
        station_id,
        worker,
        worker_id,
        player,
    }
}

/// Join the staged worker on the port side under `contract`, and give back
/// the escort that carries its id, after checking what a buy and a hire
/// share: the old root is gone, and the escort keeps the worker's name,
/// follows the player on the port side and flies the player's side.
fn join(app: &mut App, stage: &Stage, contract: Option<HireContract>) -> Entity {
    assert_eq!(on_offer(app, stage.station), [stage.worker]);
    assert_eq!(roster(app, &stage.station_id), 1);
    app.world_mut().trigger(WorkerJoinRequest {
        entity: stage.player,
        station: stage.station,
        worker: stage.worker,
        side: FLEET_SIDES[1],
        contract,
    });
    app.update();
    assert!(
        app.world().get_entity(stage.worker).is_err(),
        "the worker's old root is gone"
    );
    let mut escorts = app.world_mut().query::<(
        Entity,
        &GeneratedBodyId,
        &Name,
        &AIFollow,
        Option<&Allegiance>,
    )>();
    let joined: Vec<_> = escorts
        .iter(app.world())
        .filter(|(_, id, ..)| **id == stage.worker_id)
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
    let [(escort, name, leader, side, allegiance)] = joined.as_slice() else {
        panic!("one escort carries the worker's id: {joined:?}");
    };
    assert_eq!(
        (name.as_str(), *leader, *side, *allegiance),
        (
            "Outpost patrol",
            stage.player,
            FLEET_SIDES[1],
            Some(Allegiance::Player)
        )
    );
    assert!(app.world().entity(*escort).contains::<PlayerFleetMarker>());
    *escort
}

/// A buy takes the worker into the fleet as the player's own ship, off the
/// station's roster, so the station offers it no more.
#[test]
fn a_buy_takes_a_station_worker_into_the_fleet_as_an_owned_ship_off_its_roster() {
    let mut app = app();
    let stage = stage(&mut app);
    let escort = join(&mut app, &stage, None);
    let body = app.world().entity(escort);
    assert!(body.contains::<OwnedShipMarker>());
    assert!(!body.contains::<HireContract>());
    assert!(!body.contains::<StationAssignment>());
    assert_eq!(
        roster(&mut app, &stage.station_id),
        0,
        "the roster lost its patrol"
    );
    assert!(on_offer(&mut app, stage.station).is_empty());
}

/// A hire takes the worker into the fleet under its contract, still on its
/// station's roster and not the player's own ship, so the station offers it
/// no more while the hire lasts.
#[test]
fn a_hire_takes_a_station_worker_into_the_fleet_on_its_roster_under_a_contract() {
    let mut app = app();
    let stage = stage(&mut app);
    let contract = HireContract::first_shift(40, 3_600.0, 10.0);
    let escort = join(&mut app, &stage, Some(contract));
    let body = app.world().entity(escort);
    assert_eq!(body.get::<HireContract>(), Some(&contract));
    assert!(!body.contains::<OwnedShipMarker>());
    assert_eq!(
        body.get::<StationAssignment>()
            .map(|assignment| &assignment.station),
        Some(&stage.station_id)
    );
    assert_eq!(roster(&mut app, &stage.station_id), 1);
    assert!(on_offer(&mut app, stage.station).is_empty());
}
