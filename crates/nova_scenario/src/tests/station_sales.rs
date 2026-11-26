//! A station's hulls for sale wait at their sale spots beside it, moving as
//! it moves, and a buy takes one into the player's fleet. A Switch moves
//! the player into an owned ship docked at the same station or docked to
//! the player's ship.

use avian3d::prelude::*;
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use nova_events::prelude::{EntityId, GeneratedBodyId, MetersPerSecond3, SectorCoord};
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

/// The yard station's generated id.
fn yard_id() -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::ORIGIN, "yard", 0)
}

/// The moving yard station at its odd pose, its hulls for sale parked and
/// at their spots.
fn yard(app: &mut App) -> Entity {
    let station_pose = Transform::from_xyz(40.0, -12.0, 25.0).with_rotation(Quat::from_euler(
        EulerRot::YXZ,
        0.7,
        0.3,
        -0.4,
    ));
    let station = {
        let mut commands = app.world_mut().commands();
        let mut entity = commands.spawn((station_pose, EntityId::from(yard_id()), yard_id()));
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
    settle(app);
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
    settle(app);
    station
}

/// A ship of [`ship_design`] named `name`, flown by `controller` on
/// `allegiance`'s side, docked with `partner` at the partner's port `port`
/// (in the partner root's frame).
fn dock_ship(
    app: &mut App,
    name: &str,
    (controller, allegiance): (SpaceshipController, Option<Allegiance>),
    partner: Entity,
    port: (Vec3, Quat),
) -> Entity {
    let (at, turn) = parked_hull_pose(
        pose(app.world(), partner),
        port,
        (Vec3::ZERO, Quat::IDENTITY),
    );
    let ship = app
        .world_mut()
        .spawn((
            Name::new(name.to_string()),
            Transform::from_translation(at).with_rotation(turn),
            spaceship_scenario_object(SpaceshipConfig {
                design: ShipDesignSource::Inline(ship_design()),
                controller,
                initial_velocity: MetersPerSecond3::ZERO,
                allegiance,
                capabilities: default(),
                inventory: ShipInventoryStock::default(),
                lootable: false,
                credits: 0,
            }),
        ))
        .id();
    settle(app);
    app.world_mut().trigger(DockingConnectionRequest {
        entity: ship,
        target: partner,
    });
    settle(app);
    assert!(
        docked_with(app.world(), ship, partner),
        "'{name}' docks with {partner:?}"
    );
    ship
}

fn player() -> SpaceshipController {
    SpaceshipController::Player(PlayerControllerConfig::default())
}

fn ai() -> SpaceshipController {
    SpaceshipController::AI(AIControllerConfig::default())
}

/// Whether `ship` is docked with `partner`.
fn docked_with(world: &World, ship: Entity, partner: Entity) -> bool {
    world.get::<DockedShip>(ship).is_some_and(|docked| {
        world
            .get::<DockingConnection>(docked.connection)
            .is_some_and(|connection| connection.joins(partner))
    })
}

/// Where the Switch rule lets the player's ship `ship` take `target`.
fn plan(app: &mut App, ship: Entity, target: Entity) -> Result<SwitchPlaceType, SwitchRefusalType> {
    app.world_mut()
        .run_system_once(move |targets: SwitchTargets| targets.plan(ship, target))
        .expect("the rule reads the world")
}

/// Switch the player's ship `ship` to `target` as the rule allows, and let
/// the new hull redock.
fn switch(app: &mut App, ship: Entity, target: Entity) {
    let place = plan(app, ship, target).expect("the Switch is allowed");
    app.world_mut().trigger(ShipSwitchRequest {
        entity: ship,
        target,
        place,
    });
    app.update();
    for _ in 0..FRAME_CAP {
        app.update();
    }
}

/// The station's two hulls for sale, one per port past the two its ports
/// keep spare, wait at their spots off every port while the station moves.
/// The player, docked at the kept port, buys one: it joins the player's
/// fleet as the player's own where it waited, under a new id, and the
/// player stays docked in the hull it flies.
#[test]
fn a_hull_bought_at_its_sale_spot_joins_the_fleet_there_and_the_player_stays_in_its_hull() {
    let mut app = app();
    let station = yard(&mut app);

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

    let ship = dock_ship(
        &mut app,
        "Old hull",
        (player(), None),
        station,
        (Vec3::NEG_Z, Quat::IDENTITY),
    );
    let bought = hulls(app.world(), station, ParkedHullType::Sale)[0];
    let bought_name = app.world().get::<Name>(bought).unwrap().to_string();
    let (spot_at, _) = pose(app.world(), bought);
    app.world_mut().trigger(FleetJoinRequest {
        entity: ship,
        station,
        ship: bought,
        side: FLEET_SIDES[0],
        contract: None,
    });
    app.update();

    let world = app.world_mut();
    assert!(
        world.get_entity(bought).is_err(),
        "the hull for sale despawns"
    );
    let joined: Vec<(Entity, String, GeneratedBodyId, AIFollow)> = world
        .query_filtered::<(Entity, &Name, &GeneratedBodyId, &AIFollow), (
            With<PlayerFleetMarker>,
            With<OwnedShipMarker>,
            Without<HireContract>,
        )>()
        .iter(world)
        .map(|(entity, name, id, follow)| (entity, name.to_string(), id.clone(), *follow))
        .collect();
    let [(escort, name, id, follow)] = &joined[..] else {
        panic!("the bought hull joins the fleet once: {joined:?}");
    };
    assert_eq!(name, &bought_name);
    assert_eq!(
        id,
        &GeneratedBodyId::new(SectorCoord::ORIGIN, "yard_bought", 0)
    );
    assert_eq!(follow.leader, ship);
    assert_eq!(follow.side, FLEET_SIDES[0]);
    assert!(
        pose(world, *escort).0.distance(spot_at) < 0.1,
        "the bought hull joins where it waited"
    );
    assert_eq!(world.get::<Name>(ship).unwrap().as_str(), "Old hull");
    assert!(
        docked_with(world, ship, station),
        "the player stays docked in the hull it flies"
    );
    assert_eq!(
        hulls(world, station, ParkedHullType::Sale).len(),
        ports - STATION_PORT_SURPLUS - 1,
        "the other hull for sale still waits"
    );
    assert!(
        hulls(world, station, ParkedHullType::Owned).is_empty(),
        "a buy parks nothing"
    );
    // The despawn shoves nothing; the other hull keeps its spot.
    for _ in 0..64 {
        app.update();
    }
    assert_at_their_spots(app.world(), station, "after the buy");
}

/// The player and an owned ship are docked at the same station. A Switch
/// puts the player in the owned hull, docked at its port, and parks the
/// hull it left at its own port as the player's. A second Switch takes the
/// player back into that parked hull and parks the other one.
#[test]
fn a_switch_at_a_station_swaps_the_player_into_an_owned_ship_docked_there() {
    let mut app = app();
    let station = yard(&mut app);
    let ship = dock_ship(
        &mut app,
        "Old hull",
        (player(), None),
        station,
        (Vec3::NEG_Z, Quat::IDENTITY),
    );
    let turn = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    let owned = dock_ship(&mut app, "Spare", (ai(), None), station, (Vec3::X, turn));
    assert_eq!(
        plan(&mut app, ship, owned),
        Err(SwitchRefusalType::NotOwned),
        "a ship the player does not own is no target"
    );
    app.world_mut().entity_mut(owned).insert(OwnedShipMarker);
    let (spare_at, _) = pose(app.world(), owned);
    let (old_at, _) = pose(app.world(), ship);

    switch(&mut app, ship, owned);

    let world = app.world();
    assert!(
        world.get_entity(owned).is_err(),
        "the owned hull's root goes"
    );
    assert_eq!(world.get::<Name>(ship).unwrap().as_str(), "Spare");
    assert!(
        pose(world, ship).0.distance(spare_at) < 0.5,
        "the player takes the owned hull where it was docked"
    );
    assert!(
        docked_with(world, ship, station),
        "the switched-to hull docks at the station"
    );
    assert!(
        matches!(
            world.get::<SpaceshipController>(ship),
            Some(SpaceshipController::Player(_))
        ),
        "the player flies the switched-to hull"
    );
    let [parked] = hulls(world, station, ParkedHullType::Owned)[..] else {
        panic!("the old hull parks once, as the player's own");
    };
    assert_eq!(world.get::<Name>(parked).unwrap().as_str(), "Old hull");
    assert!(world.get::<OwnedShipMarker>(parked).is_some());
    assert!(
        pose(world, parked).0.distance(old_at) < 0.5,
        "the old hull stays where it was docked"
    );
    assert!(
        docked_with(world, parked, station),
        "the old hull stays docked at the port the player held"
    );

    switch(&mut app, ship, parked);

    let world = app.world();
    assert_eq!(world.get::<Name>(ship).unwrap().as_str(), "Old hull");
    assert!(docked_with(world, ship, station));
    let [parked] = hulls(world, station, ParkedHullType::Owned)[..] else {
        panic!("the hull left parks once, as the player's own");
    };
    assert_eq!(world.get::<Name>(parked).unwrap().as_str(), "Spare");
    assert!(docked_with(world, parked, station));
}

/// The player's ship is docked to an owned escort of its fleet. A Switch
/// puts the player in the escort's hull, and the hull it left takes the
/// escort's place in the fleet, under its id and on its side, docked with
/// the player. A hired escort is no target.
#[test]
fn a_switch_on_a_docked_pair_swaps_the_player_into_its_owned_escort() {
    let mut app = app();
    let ship = {
        let mut commands = app.world_mut().commands();
        let entity = commands
            .spawn((
                Name::new("Old hull"),
                Transform::from_xyz(5.0, 2.0, -3.0),
                spaceship_scenario_object(SpaceshipConfig {
                    design: ShipDesignSource::Inline(ship_design()),
                    controller: player(),
                    initial_velocity: MetersPerSecond3::ZERO,
                    allegiance: None,
                    capabilities: default(),
                    inventory: ShipInventoryStock::default(),
                    lootable: false,
                    credits: 0,
                }),
            ))
            .id();
        app.world_mut().flush();
        entity
    };
    settle(&mut app);
    // An escort flies the player's side; any other ship docking with the
    // player's reads as Combat.
    let escort = dock_ship(
        &mut app,
        "Escort",
        (ai(), Some(Allegiance::Player)),
        ship,
        (Vec3::ZERO, Quat::IDENTITY),
    );
    let id = GeneratedBodyId::new(SectorCoord::ORIGIN, "yard_bought", 0);
    app.world_mut().entity_mut(escort).insert((
        id.clone(),
        EntityId::from(id.clone()),
        PlayerFleetMarker,
        AIFollow {
            leader: ship,
            side: FLEET_SIDES[1],
        },
        HireContract::first_shift(10, 60.0, 0.0),
    ));
    assert_eq!(
        plan(&mut app, ship, escort),
        Err(SwitchRefusalType::Hired),
        "a hired escort is never a target"
    );
    app.world_mut()
        .entity_mut(escort)
        .remove::<HireContract>()
        .insert(OwnedShipMarker);
    let (escort_at, _) = pose(app.world(), escort);
    let (old_at, _) = pose(app.world(), ship);

    switch(&mut app, ship, escort);

    let world = app.world_mut();
    assert!(world.get_entity(escort).is_err(), "the escort's root goes");
    assert_eq!(world.get::<Name>(ship).unwrap().as_str(), "Escort");
    assert!(
        pose(world, ship).0.distance(escort_at) < 0.5,
        "the player takes the escort's hull where it was"
    );
    let fleet: Vec<(Entity, String, GeneratedBodyId, AIFollow)> = world
        .query_filtered::<(Entity, &Name, &GeneratedBodyId, &AIFollow), (
            With<PlayerFleetMarker>,
            With<OwnedShipMarker>,
        )>()
        .iter(world)
        .map(|(entity, name, id, follow)| (entity, name.to_string(), id.clone(), *follow))
        .collect();
    let [(old, name, old_id, follow)] = &fleet[..] else {
        panic!("the old hull takes the escort's place once: {fleet:?}");
    };
    assert_eq!(name, "Old hull");
    assert_eq!(old_id, &id, "under the escort's id");
    assert_eq!(follow.leader, ship);
    assert_eq!(follow.side, FLEET_SIDES[1], "on the escort's side");
    assert!(
        pose(world, *old).0.distance(old_at) < 0.5,
        "the old hull stays where it was"
    );
    assert!(
        docked_with(world, ship, *old),
        "the player's new hull docks with the old one"
    );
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
