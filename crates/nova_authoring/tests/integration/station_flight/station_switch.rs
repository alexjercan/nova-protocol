//! A Switch moves the player's control, whole, onto another hull of its
//! own, ship or station, docked together or at one station, and the hull
//! it leaves takes up its own terms and keeps no player input.

use avian3d::prelude::*;
use bevy::{ecs::system::RunSystemOnce, prelude::*, time::TimeUpdateStrategy};
use nova_authoring::generation::build_section_catalog;
use nova_events::prelude::{
    EntityId, GeneratedBodyId, MetersPerSecond3, SectorCoord, OWNED_HULL_STEM,
};
use nova_gameplay::{
    prelude::*,
    test_support::{settle, test_items, unfinished_integrity_physics_app},
    transform::prelude::SmoothLookRotationPlugin,
};
use nova_scenario::prelude::*;
use nova_ship::{flight::prelude::*, prelude::*};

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
                    "base/reinforced_hull_section",
                ),
                section(
                    "bridge",
                    Vec3::Y,
                    Quat::IDENTITY,
                    "base/basic_controller_section",
                ),
                section(
                    "gun",
                    Vec3::new(0.0, 2.0, 0.0),
                    Quat::IDENTITY,
                    "base/pdc_kinetic_turret_section",
                ),
                section(
                    "north",
                    Vec3::NEG_Z,
                    Quat::IDENTITY,
                    "base/docking_port_section",
                ),
                section(
                    "south",
                    Vec3::Z,
                    turn(2.0 * half),
                    "base/docking_port_section",
                ),
                section("east", Vec3::X, turn(-half), "base/docking_port_section"),
                section("west", Vec3::NEG_X, turn(half), "base/docking_port_section"),
            ],
            ..default()
        },
        research: Vec::new(),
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
                "base/docking_port_section",
            ),
            section(
                "plate",
                Vec3::Z,
                Quat::IDENTITY,
                "base/reinforced_hull_section",
            ),
            section(
                "gun",
                Vec3::new(0.0, 1.0, 1.0),
                Quat::IDENTITY,
                "base/pdc_kinetic_turret_section",
            ),
            section(
                "helm",
                Vec3::new(0.0, 0.0, 2.0),
                Quat::IDENTITY,
                "base/basic_controller_section",
            ),
        ],
        ..default()
    }
}

fn app() -> App {
    app_with_ai(false)
}

/// The test app; `ai` adds the AI chain, as the game runs it.
fn app_with_ai(ai: bool) -> App {
    let mut app = unfinished_integrity_physics_app();
    if ai {
        app.add_plugins(SpaceshipAIInputPlugin);
    }
    app.add_plugins((
        SmoothLookRotationPlugin,
        PDControllerPlugin,
        SpaceshipSectionPlugin { render: false },
        SpaceshipPlugin,
        NovaFlightPlugin,
        ParkedHullsPlugin,
        SwitchPlugin,
        FleetPlugin,
    ));
    app.insert_resource(GameSections(build_section_catalog()));
    app.init_resource::<GameShipDesigns>();
    app.init_resource::<CargoCanisterIdAllocator>();
    app.insert_resource(test_items());
    // One fixed tick per update, so two apps that ran the same updates since
    // a save ran the same ticks, whatever frames each ran before it.
    app.insert_resource(TimeUpdateStrategy::ManualDuration(
        Time::<Fixed>::default().timestep(),
    ));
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

/// The yard station's generated id.
fn yard_id() -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::ORIGIN, "yard", 0)
}

/// The moving yard station at its odd pose.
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
                look: Default::default(),
                market: None,
                design: StationDesignSource::Inline(station_design()),
                advancement: 0.0,
                inventory: ShipInventoryStock::default(),
                credits: 100,
                allegiance: Allegiance::Neutral,
                derelict: false,
                initial_velocity: MetersPerSecond3::ZERO,
            },
        );
        entity.id()
    };
    app.world_mut().flush();
    settle(app);
    app.world_mut()
        .entity_mut(station)
        .insert(LinearVelocity(Vec3::new(0.3, -0.2, 0.1)));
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
                section_damage: Default::default(),
                look: Default::default(),
                design: ShipDesignSource::Inline(ship_design()),
                controller,
                initial_spin_degrees: Vec3::ZERO,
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

/// The player's controller, its gun on the left mouse button.
fn player() -> SpaceshipController {
    SpaceshipController::Player(PlayerControllerConfig {
        input_mapping: [(
            "gun".to_string(),
            vec![nova_input::prelude::InputSource::Mouse(MouseButton::Left)],
        )]
        .into(),
        docked_at: None,
    })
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

/// Switch the controlled root `from` to `target` as the rule allows.
fn switch(app: &mut App, from: Entity, target: Entity) {
    let place = plan(app, from, target).expect("the Switch is allowed");
    app.world_mut().trigger(ShipSwitchRequest {
        entity: from,
        target,
        place,
    });
    app.update();
}

/// The section of `root` with the id `id`.
fn section_of(world: &World, root: Entity, id: &str) -> Entity {
    world
        .get::<Children>(root)
        .into_iter()
        .flatten()
        .copied()
        .find(|child| {
            world
                .get::<EntityId>(*child)
                .is_some_and(|each| each.0 == id)
        })
        .unwrap_or_else(|| panic!("{root:?} has no section '{id}'"))
}

/// Whether `root` carries the player's control.
fn controlled(world: &World, root: Entity) -> bool {
    world.get::<PlayerSpaceshipMarker>(root).is_some()
        && matches!(
            world.get::<SpaceshipController>(root),
            Some(SpaceshipController::Player(_))
        )
}

/// Whether `root` holds no player input: no marker, no player controller,
/// no section binding and no point-defense mount.
fn holds_no_input(world: &World, root: Entity) -> bool {
    let gun = section_of(world, root, "gun");
    world.get::<PlayerSpaceshipMarker>(root).is_none()
        && !matches!(
            world.get::<SpaceshipController>(root),
            Some(SpaceshipController::Player(_))
        )
        && world.get::<SpaceshipTurretInputBinding>(gun).is_none()
        && world.get::<PointDefenseMount>(gun).is_none()
}

/// The owned yard and the player's ship docked at its north port, the
/// player holding its guns: the turret bound, its point-defense mount held
/// and an RCS command in the intent.
fn player_at_an_owned_yard(app: &mut App) -> (Entity, Entity) {
    let station = yard(app);
    app.world_mut()
        .entity_mut(station)
        .insert((OwnedStationMarker, Allegiance::Player));
    let ship = dock_ship(
        app,
        "Old hull",
        (player(), None),
        station,
        (Vec3::NEG_Z, Quat::IDENTITY),
    );
    let gun = section_of(app.world(), ship, "gun");
    app.world_mut()
        .entity_mut(gun)
        .insert(PointDefenseMount::default());
    // Every hull of your own carries a generated id: the start ship's is
    // minted at New Game.
    let id = GeneratedBodyId::new(SectorCoord::ORIGIN, OWNED_HULL_STEM, 0);
    app.world_mut().entity_mut(ship).insert((
        EntityId::from(id.clone()),
        id,
        FlownTerms(FlownTermsType::Own),
        RcsIntent(Vec3::X),
    ));
    assert!(
        app.world()
            .get::<SpaceshipTurretInputBinding>(gun)
            .is_some(),
        "the player's ship spawns with its gun bound"
    );
    (station, ship)
}

/// Docked at a station it owns, the player switches to it. The station
/// takes the marker, the player controller and its gun's binding; the ship
/// left keeps no binding, no point-defense mount and no RCS command, and
/// stays where it lies at the station, docked, as its worker on Idle under
/// the id it carries.
#[test]
fn a_switch_onto_a_station_moves_the_control_and_leaves_the_ship_no_input() {
    let mut app = app();
    let (station, ship) = player_at_an_owned_yard(&mut app);
    assert_eq!(
        plan(&mut app, ship, station),
        Ok(SwitchPlaceType::DockedPair)
    );
    let (at, _) = pose(app.world(), ship);

    switch(&mut app, ship, station);

    let world = app.world();
    assert!(controlled(world, station), "the station takes the control");
    let gun = section_of(world, station, "gun");
    assert!(
        world.get::<SpaceshipTurretInputBinding>(gun).is_some(),
        "the station's gun takes the player's binding"
    );
    assert!(holds_no_input(world, ship), "the ship left holds no input");
    assert_eq!(
        world.get::<RcsIntent>(ship).map(|intent| intent.0),
        Some(Vec3::ZERO),
        "the ship left keeps no RCS command"
    );
    let worker = GeneratedBodyId::new(SectorCoord::ORIGIN, OWNED_HULL_STEM, 0);
    assert_eq!(
        world.get::<StationAssignment>(ship),
        Some(&StationAssignment {
            station: yard_id(),
            run: WorkerRunType::Idle,
        })
    );
    assert_eq!(world.get::<GeneratedBodyId>(ship), Some(&worker));
    assert_eq!(
        world.get::<EntityId>(ship).map(|id| id.0.clone()),
        Some(worker.to_string())
    );
    assert_eq!(world.get::<Allegiance>(ship), Some(&Allegiance::Player));
    assert!(world.get::<ParkedHull>(ship).is_none());
    assert!(world.get::<OwnedShipMarker>(ship).is_none());
    assert!(docked_with(world, ship, station), "the ship stays docked");
    assert!(
        pose(world, ship).0.distance(at) < 0.5,
        "the ship stays where it lies"
    );
}

/// A station the player controls is not kept on its post: shoved with the
/// ship docked at it, the pair coasts on with no keeper burn against it.
#[test]
fn the_keeper_writes_nothing_on_a_controlled_station() {
    let mut app = app();
    let (station, ship) = player_at_an_owned_yard(&mut app);
    switch(&mut app, ship, station);
    let drift = Vec3::new(0.0, 0.0, 0.5);
    app.world_mut()
        .entity_mut(station)
        .insert((LinearVelocity(drift), RcsIntent(Vec3::ZERO)));
    app.world_mut()
        .entity_mut(ship)
        .insert(LinearVelocity(drift));
    for _ in 0..30 {
        app.update();
        assert_eq!(
            app.world().get::<RcsIntent>(station).map(|intent| intent.0),
            Some(Vec3::ZERO),
            "the keeper writes no RCS command on a controlled station"
        );
    }
    let velocity = app.world().get::<LinearVelocity>(station).unwrap().0;
    assert!(
        velocity.distance(drift) < 0.05,
        "the controlled station coasts: {velocity} against {drift}"
    );
}

/// The player's RCS moves a controlled station, with the ship parked at
/// it, at the one RCS rate of every hull.
#[test]
fn rcs_moves_a_controlled_station_at_the_ship_rcs_rate() {
    let mut app = app();
    let (station, ship) = player_at_an_owned_yard(&mut app);
    switch(&mut app, ship, station);
    app.world_mut()
        .entity_mut(station)
        .insert(LinearVelocity(Vec3::ZERO));
    app.update();
    let before = app.world().get::<LinearVelocity>(station).unwrap().0;
    let ticks = 8;
    for _ in 0..ticks {
        app.world_mut()
            .entity_mut(station)
            .insert(RcsIntent(Vec3::X));
        app.update();
    }
    let gained = (app.world().get::<LinearVelocity>(station).unwrap().0 - before).length();
    let rate = app.world().resource::<FlightSettings>().rcs_accel;
    let dt = Time::<Fixed>::default().timestep().as_secs_f32();
    let expected = rate * dt * ticks as f32;
    assert!(
        (gained / expected - 1.0).abs() < 0.1,
        "the station gains {gained} in {ticks} ticks; the ship rate gives {expected}"
    );
}

/// Switched back to its ship, the station gets its AI back and holds a
/// fixed post at its centre of mass where it stands; the ship takes the
/// control and leaves its berth.
#[test]
fn a_station_left_holds_a_fixed_post_where_it_stands() {
    let mut app = app();
    let (station, ship) = player_at_an_owned_yard(&mut app);
    switch(&mut app, ship, station);
    assert_eq!(
        plan(&mut app, station, ship),
        Ok(SwitchPlaceType::DockedPair)
    );

    switch(&mut app, station, ship);

    let world = app.world();
    assert!(controlled(world, ship), "the ship takes the control back");
    assert!(world.get::<ParkedHull>(ship).is_none());
    assert!(
        holds_no_input(world, station),
        "the station left holds no input"
    );
    assert!(matches!(
        world.get::<SpaceshipController>(station),
        Some(SpaceshipController::AI(_))
    ));
    let centre = {
        let body = world.entity(station);
        body.get::<Position>().unwrap().0
            + body.get::<Rotation>().unwrap().0 * body.get::<ComputedCenterOfMass>().unwrap().0
    };
    let Some(StationPost::Fixed { position }) = world.get::<StationPost>(station).copied() else {
        panic!("the station left holds a fixed post");
    };
    assert!(
        position.distance(centre) < 0.05,
        "the post is the station's centre of mass: {position} against {centre}"
    );
}

/// From the station it controls, the player switches to a worker of its
/// own docked there and back. The worker takes the control under its id
/// and keeps its assignment; left, it flies by its own AI driver again
/// with its job.
#[test]
fn a_worker_left_takes_up_its_job() {
    let mut app = app();
    let (station, ship) = player_at_an_owned_yard(&mut app);
    switch(&mut app, ship, station);
    let turn = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    let worker = dock_ship(
        &mut app,
        "Miner",
        (ai(), Some(Allegiance::Player)),
        station,
        (Vec3::X, turn),
    );
    let id = GeneratedBodyId::new(SectorCoord::ORIGIN, "yard_worker", 0);
    let assignment = StationAssignment {
        station: yard_id(),
        run: WorkerRunType::Trade,
    };
    app.world_mut().entity_mut(worker).insert((
        id.clone(),
        EntityId::from(id.clone()),
        assignment.clone(),
    ));
    let capabilities = *app.world().get::<ShipCapabilities>(worker).unwrap();

    switch(&mut app, station, worker);

    let world = app.world();
    assert!(controlled(world, worker), "the worker takes the control");
    assert_eq!(world.get::<StationAssignment>(worker), Some(&assignment));
    assert!(matches!(
        world.get::<FlownTerms>(worker),
        Some(FlownTerms(FlownTermsType::Worker { .. }))
    ));

    switch(&mut app, worker, station);

    let world = app.world();
    assert!(controlled(world, station));
    assert!(
        holds_no_input(world, worker),
        "the worker left holds no input"
    );
    assert!(matches!(
        world.get::<SpaceshipController>(worker),
        Some(SpaceshipController::AI(_))
    ));
    assert!(world.get::<AISpaceshipMarker>(worker).is_some());
    assert_eq!(world.get::<StationAssignment>(worker), Some(&assignment));
    assert_eq!(world.get::<GeneratedBodyId>(worker), Some(&id));
    assert_eq!(world.get::<ShipCapabilities>(worker), Some(&capabilities));
    assert!(world.get::<FlownTerms>(worker).is_none());
}

/// Docked to a hired escort of its fleet, the player switches to it: the
/// escort takes the control and its fleet terms, and the ship left, the
/// player's own with no station to park at, joins the fleet on a free side
/// following the escort. A ship the player neither owns nor hires is no
/// target.
#[test]
fn a_ship_left_docked_to_its_target_joins_the_fleet() {
    let mut app = app();
    let ship = {
        let mut commands = app.world_mut().commands();
        let entity = commands
            .spawn((
                Name::new("Old hull"),
                Transform::from_xyz(5.0, 2.0, -3.0),
                spaceship_scenario_object(SpaceshipConfig {
                    section_damage: Default::default(),
                    look: Default::default(),
                    design: ShipDesignSource::Inline(ship_design()),
                    controller: player(),
                    initial_spin_degrees: Vec3::ZERO,
                    initial_velocity: MetersPerSecond3::ZERO,
                    allegiance: None,
                    capabilities: default(),
                    inventory: ShipInventoryStock::default(),
                    lootable: false,
                    credits: 500,
                }),
                EntityId::from(GeneratedBodyId::new(
                    SectorCoord::ORIGIN,
                    OWNED_HULL_STEM,
                    0,
                )),
                FlownTerms(FlownTermsType::Own),
            ))
            .id();
        app.world_mut().flush();
        entity
    };
    settle(&mut app);
    let escort = dock_ship(
        &mut app,
        "Escort",
        (ai(), Some(Allegiance::Player)),
        ship,
        (Vec3::ZERO, Quat::IDENTITY),
    );
    assert_eq!(
        plan(&mut app, ship, escort),
        Err(SwitchRefusalType::NotYours),
        "a ship the player neither owns nor hires is no target"
    );
    let contract = HireContract::first_shift(10, 60.0, 0.0);
    app.world_mut().entity_mut(escort).insert((
        EntityId::from(GeneratedBodyId::new(SectorCoord::ORIGIN, "escort", 0)),
        PlayerFleetMarker,
        AIFollow {
            leader: ship,
            side: FLEET_SIDES[1],
        },
        contract,
    ));

    switch(&mut app, ship, escort);

    let world = app.world();
    assert!(controlled(world, escort));
    assert_eq!(
        world.get::<FlownTerms>(escort),
        Some(&FlownTerms(FlownTermsType::Fleet {
            side: FLEET_SIDES[1],
            contract: Some(contract),
        }))
    );
    assert!(holds_no_input(world, ship), "the ship left holds no input");
    assert!(world.get::<PlayerFleetMarker>(ship).is_some());
    assert!(world.get::<OwnedShipMarker>(ship).is_some());
    let follow = world.get::<AIFollow>(ship).expect("the ship left follows");
    assert_eq!(follow.leader, escort);
    assert_eq!(follow.side, FLEET_SIDES[0], "it takes the free side");
    assert_eq!(world.get::<ShipCredits>(ship), Some(&ShipCredits(500)));
}
