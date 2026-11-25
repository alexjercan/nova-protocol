//! A station's hulls for sale wait at their sale spots beside it, moving as
//! it moves, and a buy takes the player from the port into a hull at its
//! spot.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::{EntityId, MetersPerSecond3};
use nova_gameplay::{
    prelude::*,
    test_support::{settle, test_items, unfinished_integrity_physics_app},
    transform::prelude::SmoothLookRotationPlugin,
};
use nova_ship::{flight::prelude::*, prelude::*};
use serde::Deserialize;

use crate::prelude::*;

/// The updates a park or a dock may take before the test calls it lost.
const FRAME_CAP: usize = 64;

#[derive(Deserialize)]
enum Entry {
    Section(SectionConfig),
}

fn section(id: &str, position: Vec3, rotation: Quat, prototype: &str) -> SpaceshipSectionConfig {
    SpaceshipSectionConfig {
        id: id.to_string(),
        position,
        rotation,
        source: SectionSource::prototype(prototype),
    }
}

/// A plate with a flight computer on top and a collar on each level face,
/// the north one kept for the player.
fn station_design() -> StationDesign {
    let turn = Quat::from_rotation_y;
    let half = std::f32::consts::FRAC_PI_2;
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
                    Vec3::Y,
                    Quat::IDENTITY,
                    BASIC_CONTROLLER_SECTION_ID,
                ),
                section(
                    "north",
                    Vec3::NEG_Z,
                    Quat::IDENTITY,
                    DOCKING_PORT_SECTION_ID,
                ),
                section("south", Vec3::Z, turn(2.0 * half), DOCKING_PORT_SECTION_ID),
                section("east", Vec3::X, turn(-half), DOCKING_PORT_SECTION_ID),
                section("west", Vec3::NEG_X, turn(half), DOCKING_PORT_SECTION_ID),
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
        kept_port: "north".to_string(),
    }
}

/// A collar facing -Z, a plate behind it and a flight computer behind that.
fn ship_design() -> ShipDesign {
    ShipDesign {
        sections: vec![
            section(
                "collar",
                Vec3::ZERO,
                Quat::IDENTITY,
                DOCKING_PORT_SECTION_ID,
            ),
            section("plate", Vec3::Z, Quat::IDENTITY, REINFORCED_HULL_SECTION_ID),
            section(
                "helm",
                Vec3::new(0.0, 0.0, 2.0),
                Quat::IDENTITY,
                BASIC_CONTROLLER_SECTION_ID,
            ),
        ],
        ..default()
    }
}

fn sale(name: &str) -> PendingParkedHull {
    PendingParkedHull::Offer(Box::new(StationHullOffer {
        name: name.to_string(),
        design: ship_design(),
    }))
}

fn app() -> App {
    let mut app = unfinished_integrity_physics_app();
    app.add_plugins((
        SmoothLookRotationPlugin,
        PDControllerPlugin,
        SpaceshipSectionPlugin { render: false },
        SpaceshipPlugin,
        NovaFlightPlugin,
        ParkedHullsPlugin,
        StationHullsPlugin,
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

fn pose(world: &World, entity: Entity) -> (Vec3, Quat) {
    let body = world.entity(entity);
    (
        body.get::<Position>().expect("a live body").0,
        body.get::<Rotation>().expect("a live body").0,
    )
}

/// The station's hulls of `terms`.
fn hulls(world: &World, station: Entity, terms: ParkedHullType) -> Vec<Entity> {
    world
        .get::<ParkedHulls>(station)
        .map(|hulls| {
            hulls
                .iter()
                .filter(|&hull| world.get::<ParkedHullType>(hull) == Some(&terms))
                .collect()
        })
        .unwrap_or_default()
}

/// Every hull for sale stands at its spot in the station's frame, docked
/// nowhere, moving with the station.
fn assert_at_their_spots(world: &World, station: Entity, context: &str) {
    let (station_at, station_turn) = pose(world, station);
    let station_velocity = world.get::<LinearVelocity>(station).unwrap().0;
    for hull in hulls(world, station, ParkedHullType::Sale) {
        let SaleSpot(spot) = *world
            .get::<SaleSpot>(hull)
            .expect("a hull for sale has a spot");
        let (at, turn) = pose(world, hull);
        let want = station_at + station_turn * spot.translation;
        assert!(
            at.distance(want) < 1e-2,
            "{context}: {hull:?} stands at {at}, its spot at {want}"
        );
        let off = turn.angle_between(station_turn * spot.rotation);
        assert!(
            off < 1e-3,
            "{context}: {hull:?} turned {off} rad off its spot"
        );
        assert!(
            world.get::<DockedShip>(hull).is_none(),
            "{context}: a hull for sale docks nowhere"
        );
        let velocity = world.get::<LinearVelocity>(hull).unwrap().0;
        let spin = world.get::<AngularVelocity>(station).unwrap().0;
        let want = station_velocity + spin.cross(at - station_at);
        assert!(
            velocity.distance(want) < 1e-2,
            "{context}: {hull:?} moves at {velocity}, its spot at {want}"
        );
    }
}

/// The station's two hulls for sale, one per port past the two its ports
/// keep spare, wait at their spots off every port while the station moves.
/// The player, docked at the kept port, buys one: the ship root takes that
/// hull at its spot, undocked, and its old hull stays docked at the kept
/// port as the player's own.
#[test]
fn a_hull_bought_at_its_sale_spot_flies_from_there_and_the_old_hull_stays_docked() {
    let mut app = app();
    let station_pose = Transform::from_xyz(40.0, -12.0, 25.0).with_rotation(Quat::from_euler(
        EulerRot::YXZ,
        0.7,
        0.3,
        -0.4,
    ));
    let station = {
        let mut commands = app.world_mut().commands();
        let mut entity = commands.spawn((station_pose, EntityId::new("yard")));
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
        entity.insert(StationVisitorHull(PortExtent {
            radius: 1.5,
            front: 0.0,
            back: 3.0,
            reach: 1.5,
        }));
        entity.id()
    };
    app.world_mut().flush();
    settle(&mut app);
    app.world_mut().entity_mut(station).insert((
        LinearVelocity(Vec3::new(0.3, -0.2, 0.1)),
        PendingParkedHulls(vec![sale("Sale A"), sale("Sale B")]),
    ));
    let mut frames = 0;
    while app.world().entity(station).contains::<PendingParkedHulls>() {
        assert!(frames < FRAME_CAP, "the station never parked its hulls");
        app.update();
        frames += 1;
    }
    settle(&mut app);

    let ports = DesignPort::all(
        &app.world()
            .get::<ShipDesignSections>(station)
            .expect("the station's sections are live")
            .0,
    )
    .len();
    assert_eq!(
        hulls(app.world(), station, ParkedHullType::Sale).len(),
        ports - STATION_PORT_SURPLUS,
        "every hull the station sells waits at a spot"
    );
    assert_at_their_spots(app.world(), station, "parked");
    let start = pose(app.world(), station).0;
    settle(&mut app);
    assert!(
        pose(app.world(), station).0.distance(start) > 0.01,
        "the station moved"
    );
    assert_at_their_spots(app.world(), station, "after the station moved");

    // The player docks at the kept port.
    let (station_at, station_turn) = pose(app.world(), station);
    let (ship_at, ship_turn) = parked_hull_pose(
        (station_at, station_turn),
        (Vec3::NEG_Z, Quat::IDENTITY),
        (Vec3::ZERO, Quat::IDENTITY),
    );
    let ship = app
        .world_mut()
        .spawn((
            Name::new("Old hull"),
            Transform::from_translation(ship_at).with_rotation(ship_turn),
            spaceship_scenario_object(SpaceshipConfig {
                design: ShipDesignSource::Inline(ship_design()),
                controller: SpaceshipController::Player(PlayerControllerConfig::default()),
                initial_velocity: MetersPerSecond3::ZERO,
                allegiance: None,
                capabilities: default(),
                inventory: ShipInventoryStock::default(),
                lootable: false,
                credits: 0,
            }),
        ))
        .id();
    settle(&mut app);
    app.world_mut().trigger(DockingConnectionRequest {
        entity: ship,
        target: station,
    });
    settle(&mut app);
    assert!(
        app.world().get::<DockedShip>(ship).is_some(),
        "the player docks at the kept port"
    );

    let bought = hulls(app.world(), station, ParkedHullType::Sale)[0];
    let bought_name = app.world().get::<Name>(bought).unwrap().to_string();
    let spot = app.world().get::<SaleSpot>(bought).unwrap().0;
    app.world_mut().trigger(HullBuyRequest {
        entity: ship,
        station,
        hull: bought,
    });
    app.update();

    let world = app.world();
    assert!(
        world.get_entity(bought).is_err(),
        "the bought hull despawns"
    );
    assert_eq!(world.get::<Name>(ship).unwrap().as_str(), bought_name);
    let (station_at, station_turn) = pose(world, station);
    let (at, _) = pose(world, ship);
    assert!(
        (station_turn.inverse() * (at - station_at)).distance(spot.translation) < 0.1,
        "the ship root takes the hull at its spot: {at}"
    );
    assert!(
        world.get::<DockedShip>(ship).is_none(),
        "the bought hull flies from its spot, undocked"
    );
    assert_eq!(
        hulls(world, station, ParkedHullType::Sale).len(),
        ports - STATION_PORT_SURPLUS - 1,
        "the other hull for sale still waits"
    );

    settle(&mut app);
    let world = app.world();
    let [old] = hulls(world, station, ParkedHullType::Owned)[..] else {
        panic!("the old hull parks once, as the player's own");
    };
    assert_eq!(world.get::<Name>(old).unwrap().as_str(), "Old hull");
    assert!(
        world.get::<DockedShip>(old).is_some(),
        "the old hull stays docked at the port the player held"
    );
    assert!(
        world.get::<DockedShip>(ship).is_none(),
        "the bought hull does not redock"
    );
    // The buy shoves the station; the hold steers the other hull back to
    // its spot over a second.
    for _ in 0..64 {
        app.update();
    }
    assert_at_their_spots(app.world(), station, "after the buy");
}

/// A station carries a hull for sale at 2 u/s into a fixed body in the
/// hull's way. The hold steers the hull's motion, so the body stops it and
/// it rests against it. A pose written each tick moved the hull through the
/// body by the station's whole motion, and the solver pushed it out with an
/// impulse no hull survives (8,483 damage in one tick, live).
#[test]
fn a_hull_for_sale_carried_into_a_body_rests_against_it_and_never_sinks_in() {
    use bevy::ecs::system::RunSystemOnce;

    let mut app = app();
    let station = {
        let mut commands = app.world_mut().commands();
        let mut entity = commands.spawn((Transform::default(), EntityId::new("yard")));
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
        entity.insert(StationVisitorHull(PortExtent {
            radius: 1.5,
            front: 0.0,
            back: 3.0,
            reach: 1.5,
        }));
        entity.id()
    };
    app.world_mut().flush();
    settle(&mut app);
    app.world_mut()
        .entity_mut(station)
        .insert(PendingParkedHulls(vec![sale("Sale A"), sale("Sale B")]));
    let mut frames = 0;
    while app.world().entity(station).contains::<PendingParkedHulls>() {
        assert!(frames < FRAME_CAP, "the station never parked its hulls");
        app.update();
        frames += 1;
    }
    settle(&mut app);

    let hull = hulls(app.world(), station, ParkedHullType::Sale)[0];
    let (station_at, _) = pose(app.world(), station);
    let (hull_at, _) = pose(app.world(), hull);
    let arm = hull_at - station_at;
    let heading = arm.cross(Vec3::Y).normalize();
    let rock = app
        .world_mut()
        .spawn((
            RigidBody::Static,
            Collider::cuboid(2.0, 2.0, 2.0),
            Transform::from_translation(hull_at + heading * 6.0),
        ))
        .id();
    settle(&mut app);
    app.world_mut()
        .entity_mut(station)
        .insert(LinearVelocity(heading * 2.0));

    let mut deepest: f32 = 0.0;
    let mut touched = false;
    for _ in 0..256 {
        app.update();
        let depth = app
            .world_mut()
            .run_system_once(move |collisions: Collisions| {
                collisions
                    .iter()
                    .filter(|pair| pair.body1 == Some(rock) || pair.body2 == Some(rock))
                    .flat_map(|pair| pair.manifolds.iter().flat_map(|m| m.points.iter()))
                    .map(|point| point.penetration)
                    .fold(f32::MIN, f32::max)
            })
            .unwrap();
        touched |= depth > f32::MIN;
        deepest = deepest.max(depth);
    }
    let (station_end, _) = pose(app.world(), station);
    assert!(
        station_end.distance(station_at) > 6.0,
        "the station moved past the body: {}",
        station_end.distance(station_at)
    );
    assert!(touched, "the hull met the body");
    assert!(
        deepest < 0.25,
        "the hull sank {deepest} u into the body in its way"
    );
}
