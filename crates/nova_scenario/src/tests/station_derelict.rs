//! A living station on real catalog sections loses its last turret and turns
//! into a dead station, and a frozen copy of it thaws dead with its post and
//! its PDC reserve.

use avian3d::prelude::{ComputedCenterOfMass, Position, Rotation};
use bevy::prelude::*;
use nova_events::prelude::{
    EntityId, EntityTypeName, MetersPerSecond3, DERELICT_STATION_TYPE_NAME,
    LIVING_STATION_TYPE_NAME,
};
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

/// A plate, a flight computer beside it, a docking collar with its hatch
/// outboard and one PDC turret on top: armed, so its last turret decides.
pub(super) fn design() -> StationDesign {
    let section =
        |id: &str, position: Vec3, rotation: Quat, prototype: &str| SpaceshipSectionConfig {
            id: id.to_string(),
            position,
            rotation,
            source: SectionSource::prototype(prototype),
        };
    StationDesign {
        hull: ShipDesign {
            sections: vec![
                section(
                    "core",
                    Vec3::ZERO,
                    Quat::IDENTITY,
                    REINFORCED_HULL_SECTION_ID,
                ),
                section(
                    "bridge",
                    Vec3::X,
                    Quat::IDENTITY,
                    BASIC_CONTROLLER_SECTION_ID,
                ),
                section(
                    "collar",
                    Vec3::NEG_Z,
                    Quat::IDENTITY,
                    DOCKING_PORT_SECTION_ID,
                ),
                section(
                    "gun",
                    Vec3::new(0.0, 0.75, 0.0),
                    Quat::IDENTITY,
                    PDC_KINETIC_TURRET_SECTION_ID,
                ),
            ],
            integrity: ShipIntegrityConfig {
                collapse_threshold: Some(0.5),
            },
            ..default()
        },
        services: vec![StationServiceType::Trade],
        research: Vec::new(),
        advancement: 0.0,
        storage_cap_g: 0,
        stock: ShipInventoryStock::default(),
        credits: 100,
        kept_port: "collar".to_string(),
    }
}

fn app() -> App {
    let mut app = unfinished_station_app();
    app.finish();
    app
}

/// The station harness on real catalog sections, unfinished so a test can
/// add the plugins it drives before `finish`.
pub(super) fn unfinished_station_app() -> App {
    let mut app = unfinished_integrity_physics_app();
    // The look controller gives every turret hinge its angles; a hinge
    // without them cannot freeze. Production adds it with the gameplay layer.
    app.add_plugins((
        SmoothLookRotationPlugin,
        PDControllerPlugin,
        SpaceshipSectionPlugin { render: false },
        SpaceshipPlugin,
        NovaFlightPlugin,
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
    app
}

fn section(app: &App, station: Entity, id: &str) -> Entity {
    let children: Vec<Entity> = app.world().get::<Children>(station).unwrap().to_vec();
    children
        .into_iter()
        .find(|child| {
            app.world()
                .get::<EntityId>(*child)
                .is_some_and(|entity_id| entity_id.0 == id)
        })
        .unwrap_or_else(|| panic!("no live section '{id}'"))
}

/// Whether `station` is a dead station in every way a reader asks.
fn assert_dead(app: &App, station: Entity, context: &str) {
    let root = app.world().entity(station);
    assert!(root.contains::<DerelictShipMarker>(), "{context}: derelict");
    assert!(root.contains::<LootableShipMarker>(), "{context}: lootable");
    assert_eq!(
        root.get::<Allegiance>(),
        Some(&Allegiance::Neutral),
        "{context}: Neutral"
    );
    assert!(!root.contains::<AISpaceshipMarker>(), "{context}: no AI");
    assert_eq!(
        root.get::<EntityTypeName>().map(|name| name.0.as_str()),
        Some(DERELICT_STATION_TYPE_NAME),
        "{context}: typed derelict_station for event filters"
    );
    assert!(
        !station_offers(
            root.get::<StationServices>(),
            true,
            StationServiceType::Trade
        ) && root.contains::<DerelictShipMarker>(),
        "{context}: services refused"
    );
}

#[test]
fn a_station_that_loses_its_last_turret_turns_into_a_dead_station() {
    let mut app = app();
    let station = {
        let mut commands = app.world_mut().commands();
        let mut entity = commands.spawn((Transform::default(), EntityId::new("outpost")));
        station_scenario_object(
            &mut entity,
            &design(),
            &StationConfig {
                design: StationDesignSource::Inline(design()),
                allegiance: Allegiance::Enemy,
                derelict: false,
                initial_velocity: MetersPerSecond3::ZERO,
            },
        );
        entity.id()
    };
    settle(&mut app);
    settle(&mut app);
    {
        let root = app.world().entity(station);
        assert!(
            root.contains::<AISpaceshipMarker>(),
            "a living station is AI-driven"
        );
        assert_eq!(root.get::<Allegiance>(), Some(&Allegiance::Enemy));
        assert!(!root.contains::<DerelictShipMarker>());
        assert_eq!(
            root.get::<EntityTypeName>().map(|name| name.0.as_str()),
            Some(LIVING_STATION_TYPE_NAME),
            "a living station is typed living_station for event filters"
        );
        assert!(station_offers(
            root.get::<StationServices>(),
            false,
            StationServiceType::Trade
        ));
        assert_eq!(
            root.get::<Children>().unwrap().len(),
            4,
            "every section stands on the root"
        );
    }

    let gun = section(&app, station, "gun");
    app.world_mut().trigger(HealthApplyDamage {
        entity: gun,
        source: None,
        amount: 1.0e6,
    });
    settle(&mut app);
    settle(&mut app);

    assert_dead(&app, station, "after the last turret died");
    let bridge = section(&app, station, "bridge");
    assert!(
        app.world()
            .entity(bridge)
            .contains::<SectionInactiveMarker>(),
        "the flight computer is switched off"
    );
    for live in ["core", "collar"] {
        let entity = section(&app, station, live);
        assert!(
            !app.world()
                .entity(entity)
                .contains::<SectionInactiveMarker>(),
            "'{live}' stays live: structure and port"
        );
    }
    let health = app.world().get::<Health>(station).unwrap();
    assert!(health.current < health.max, "the station took the damage");
    info!("station pool {} of {}", health.current, health.max);
    println!(
        "dead station: pool {:.0} of {:.0}, derelict, lootable, Neutral, no AI",
        health.current, health.max
    );

    let post = *app
        .world()
        .get::<StationPost>(station)
        .expect("a dead station keeps its post");
    let depleted = StationPdcReserve {
        rounds: 1_234,
        progress: 0.5,
    };
    app.world_mut().entity_mut(station).insert(depleted);
    settle(&mut app);
    assert_eq!(
        app.world().get::<StationPdcReserve>(station),
        Some(&depleted),
        "a dead station's reserve does not recharge"
    );
    let frozen = freeze_station(app.world(), station).expect("a settled station freezes");
    assert_eq!(frozen.post(), post, "the record carries the live post");
    assert_eq!(
        frozen.pdc_reserve(),
        &depleted,
        "the record carries the reserve"
    );
    app.world_mut().entity_mut(station).despawn();
    let thawed = {
        let mut commands = app.world_mut().commands();
        let mut entity = commands.spawn((Transform::default(), EntityId::new("outpost")));
        thaw_station(&mut entity, frozen);
        entity.id()
    };
    settle(&mut app);
    assert_dead(&app, thawed, "after a freeze and thaw");
    assert_eq!(
        app.world().get::<StationPost>(thawed),
        Some(&post),
        "the thawed station holds the post it froze with"
    );
    assert_eq!(
        app.world().get::<StationPdcReserve>(thawed),
        Some(&depleted),
        "the thawed dead station holds the reserve it froze with"
    );
    let thawed_bridge = section(&app, thawed, "bridge");
    assert!(
        app.world()
            .entity(thawed_bridge)
            .contains::<SectionInactiveMarker>(),
        "the thawed flight computer stays off"
    );
}

/// A station's post is derived on its first fixed tick, dead or living, and
/// a freeze before then is a wait, not a record: the cell holds the body
/// live until the post exists, then the record carries it. The station is
/// armed: its dead gun's hinges freeze with it and thaw inactive.
#[test]
fn a_station_spawned_dead_gets_its_post_on_the_first_tick_and_freezes_with_it() {
    let mut app = app();
    let station = {
        let mut commands = app.world_mut().commands();
        let mut entity = commands.spawn((Transform::default(), EntityId::new("hulk")));
        station_scenario_object(
            &mut entity,
            &design(),
            &StationConfig {
                design: StationDesignSource::Inline(design()),
                allegiance: Allegiance::Neutral,
                derelict: true,
                initial_velocity: MetersPerSecond3::ZERO,
            },
        );
        entity.id()
    };
    app.world_mut().flush();
    assert!(
        app.world().get::<StationPost>(station).is_none(),
        "no fixed tick has run, so no post is derived"
    );
    let early = freeze_station(app.world(), station);
    assert!(
        matches!(early, Err(UnsettledBody { .. })),
        "a station without its post is unsettled, not frozen: {early:?}"
    );

    settle(&mut app);
    settle(&mut app);
    assert_dead(&app, station, "spawned dead");
    let post = app.world().get::<StationPost>(station).copied();
    let world = app.world();
    let center = world.get::<Position>(station).unwrap().0
        + world.get::<Rotation>(station).unwrap().0
            * world.get::<ComputedCenterOfMass>(station).unwrap().0;
    assert_eq!(
        post,
        Some(StationPost::Fixed { position: center }),
        "at rest out of every well the post is where its centre of mass stands"
    );
    let frozen = freeze_station(app.world(), station).expect("a posted station freezes");
    assert_eq!(Some(frozen.post()), post, "the record carries the post");

    app.world_mut().entity_mut(station).despawn();
    let thawed = {
        let mut commands = app.world_mut().commands();
        let mut entity = commands.spawn((Transform::default(), EntityId::new("hulk")));
        thaw_station(&mut entity, frozen);
        entity.id()
    };
    settle(&mut app);
    assert_dead(&app, thawed, "armed, after a freeze and thaw");
    let gun = section(&app, thawed, "gun");
    assert!(
        app.world().entity(gun).contains::<SectionInactiveMarker>(),
        "the thawed gun stays off"
    );
}
