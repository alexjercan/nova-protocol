//! A Switch moves the player into a ship of its own or one it hires,
//! docked at the same station or docked to the player's ship, and the hull
//! it leaves takes that ship's place and terms.

use avian3d::prelude::*;
use bevy::{ecs::system::RunSystemOnce, prelude::*};
use nova_events::prelude::{EntityId, GeneratedBodyId, Meters3, MetersPerSecond3, SectorCoord};
use nova_gameplay::{
    prelude::*,
    test_support::{settle, test_items, unfinished_integrity_physics_app},
    transform::prelude::SmoothLookRotationPlugin,
};
use nova_ship::{flight::prelude::*, prelude::*};
use serde::{de::DeserializeOwned, Deserialize, Serialize};

use crate::{actions::spawn::spawn_scenario_spaceship, prelude::*};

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

/// The station's parked hulls.
fn hulls(world: &World, station: Entity) -> Vec<Entity> {
    world
        .get::<ParkedHulls>(station)
        .map(|hulls| hulls.iter().collect())
        .unwrap_or_default()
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
                design: StationDesignSource::Inline(station_design()),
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
        Err(SwitchRefusalType::NotYours),
        "a ship the player neither owns nor hires is no target"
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
    let [parked] = hulls(world, station)[..] else {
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
    let [parked] = hulls(world, station)[..] else {
        panic!("the hull left parks once, as the player's own");
    };
    assert_eq!(world.get::<Name>(parked).unwrap().as_str(), "Spare");
    assert!(docked_with(world, parked, station));
}

/// The player's ship, with 500 cr, and the hired escort docked to it.
struct Hire {
    ship: Entity,
    escort: Entity,
    id: GeneratedBodyId,
    contract: HireContract,
    assignment: StationAssignment,
}

/// The player's ship, with 500 cr, docked to a hired escort of its fleet, a
/// worker of the yard on the escort's side `FLEET_SIDES[1]`. A ship the
/// player neither owns nor hires is no target, so the escort is one only
/// once it is hired.
fn player_docked_to_a_hire(app: &mut App) -> Hire {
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
                    credits: 500,
                }),
            ))
            .id();
        app.world_mut().flush();
        entity
    };
    settle(app);
    // An escort flies the player's side; any other ship docking with the
    // player's reads as Combat.
    let escort = dock_ship(
        app,
        "Escort",
        (ai(), Some(Allegiance::Player)),
        ship,
        (Vec3::ZERO, Quat::IDENTITY),
    );
    assert_eq!(
        plan(app, ship, escort),
        Err(SwitchRefusalType::NotYours),
        "a ship the player neither owns nor hires is no target"
    );
    let id = GeneratedBodyId::new(SectorCoord::ORIGIN, "yard_worker", 0);
    let contract = HireContract::first_shift(10, 60.0, 0.0);
    let assignment = StationAssignment {
        station: yard_id(),
        run: WorkerRunType::Trade,
    };
    app.world_mut().entity_mut(escort).insert((
        id.clone(),
        EntityId::from(id.clone()),
        PlayerFleetMarker,
        AIFollow {
            leader: ship,
            side: FLEET_SIDES[1],
        },
        contract,
        assignment.clone(),
    ));
    assert_eq!(
        plan(app, ship, escort),
        Ok(SwitchPlaceType::DockedPair),
        "a hired escort docked to the player is a target"
    );
    Hire {
        ship,
        escort,
        id,
        contract,
        assignment,
    }
}

/// The player's ship, with 500 cr, is docked to a hired escort of its
/// fleet, a worker of the yard. The escort is a Switch target. A Switch puts
/// the player in the escort's hull with no job of it, and the hull it left
/// takes the escort's place in the fleet: under its id, on its side, under
/// its hire and on the yard's roster, with no credits, docked with the
/// player. A ship the player neither owns nor hires is no target.
#[test]
fn a_hired_ship_docked_to_the_player_is_a_switch_target_and_the_old_hull_takes_its_place() {
    let mut app = app();
    let Hire {
        ship,
        escort,
        id,
        contract,
        assignment,
    } = player_docked_to_a_hire(&mut app);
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
    assert!(
        matches!(
            world.get::<SpaceshipController>(ship),
            Some(SpaceshipController::Player(_))
        ),
        "the player flies the switched-to hull"
    );
    let root = world.entity(ship);
    assert!(
        !root.contains::<HireContract>()
            && !root.contains::<StationAssignment>()
            && !root.contains::<PlayerFleetMarker>(),
        "the hull the player flies has no job"
    );
    assert_eq!(root.get::<ShipCredits>().unwrap().0, 500);
    let fleet: Vec<(Entity, String, GeneratedBodyId, AIFollow)> = world
        .query_filtered::<(Entity, &Name, &GeneratedBodyId, &AIFollow), With<PlayerFleetMarker>>()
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
    let left = world.entity(*old);
    assert_eq!(
        left.get::<HireContract>(),
        Some(&contract),
        "under its hire"
    );
    assert_eq!(
        left.get::<StationAssignment>(),
        Some(&assignment),
        "on the yard's roster, so it flies the run when the hire ends"
    );
    assert!(!left.contains::<OwnedShipMarker>(), "hired, not owned");
    assert_eq!(
        left.get::<ShipCredits>().unwrap().0,
        0,
        "the balance stays with the player"
    );
    assert!(
        pose(world, *old).0.distance(old_at) < 0.5,
        "the old hull stays where it was"
    );
    assert!(
        docked_with(world, ship, *old),
        "the player's new hull docks with the old one"
    );
}

/// `record` through the world save's encoding (`ron::to_string`) and back.
fn through_the_save<T: Serialize + DeserializeOwned>(record: &T) -> T {
    ron::from_str(&saved_text(record)).expect("the saved record decodes")
}

/// `record` as the world save writes it.
fn saved_text<T: Serialize>(record: &T) -> String {
    ron::to_string(record).expect("the record encodes")
}

/// `text` without what changes while frames pass after a Load: the RCS
/// clocks (`idle`, `spent`) and the held RCS command (`intent`), which
/// decays each frame the helm is idle, an awake body's sleep clock
/// (`still_for` with `asleep:false`), and the port animations, which follow
/// the player's dock that `nova_world_base` restores from the saved
/// controls and this rig does not. A sleeping body's clock stops, so it
/// stays. Every other number is rounded to 1e-3, below the solver's noise
/// on a pose. `save_continuity` proves the masked values exact across a
/// Load, frame for frame.
fn steady(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(c) = rest.chars().next() {
        if let Some(tail) = rest.strip_prefix("animations:(") {
            let end = tail.find(')').expect("an animation list closes");
            out.push_str("animations:_");
            rest = &tail[end + 1..];
            continue;
        }
        if let Some(tail) = rest.strip_prefix("intent:Some((") {
            let end = tail.find("))").expect("an RCS intent closes");
            out.push_str("intent:_");
            rest = &tail[end + 2..];
            continue;
        }
        let number = rest
            .find(|c: char| !(c.is_ascii_digit() || matches!(c, '-' | '.' | 'e')))
            .unwrap_or(rest.len());
        if (c == '-' || c.is_ascii_digit()) && number > 0 {
            let token = &rest[..number];
            let awake_clock =
                out.ends_with("still_for:") && rest[number..].starts_with(",asleep:false");
            if out.ends_with("idle:") || out.ends_with("spent:") || awake_clock {
                out.push('_');
            } else if token.contains('.') {
                let rounded = format!("{:.3}", token.parse::<f64>().expect("a float"));
                out.push_str(if rounded == "-0.000" {
                    "0.000"
                } else {
                    &rounded
                });
            } else {
                out.push_str(token);
            }
            rest = &rest[number..];
            continue;
        }
        out.push(c);
        rest = &rest[c.len_utf8()..];
    }
    out
}

/// The player's ship and its fleet as the world save keeps them: the record
/// a Load's player spawn takes ([`ResumedSpaceship`]), through the save's
/// encoding.
fn save_player(world: &mut World, ship: Entity) -> ResumedSpaceship {
    let (at, turn) = pose(world, ship);
    let body = world.entity(ship);
    let record = ResumedSpaceship {
        id: body
            .get::<EntityId>()
            .expect("the player has an id")
            .clone(),
        name: body
            .get::<Name>()
            .expect("the player has a name")
            .to_string(),
        transform: Transform::from_translation(at).with_rotation(turn),
        motion: (
            body.get::<LinearVelocity>().unwrap().0,
            body.get::<AngularVelocity>().unwrap().0,
        ),
        ship: freeze_ship(world, ship).expect("the player's ship is settled"),
        fleet: freeze_fleet(world).expect("the fleet is settled"),
    };
    ResumedSpaceship {
        id: through_the_save(&record.id),
        name: through_the_save(&record.name),
        transform: through_the_save(&record.transform),
        motion: through_the_save(&record.motion),
        ship: through_the_save(&record.ship),
        fleet: through_the_save(&record.fleet),
    }
}

/// Load `saved` in `app` through the scenario's player spawn, as a world's
/// Load does: the authored object gives only the id, the name `Authored`
/// and the addressability.
fn load_player(app: &mut App, saved: ResumedSpaceship) -> Entity {
    let id = saved.id.0.clone();
    app.insert_resource(saved);
    let ship = spawn_scenario_spaceship(
        app.world_mut(),
        &BaseScenarioObjectConfig {
            id: id.clone(),
            name: "Authored".to_string(),
            position: Meters3::ZERO,
            rotation: Quat::IDENTITY,
        },
        &id,
        SpaceshipConfig::default(),
    );
    settle(app);
    ship
}

/// Put `count` iron ore in `ship`'s hold.
fn stow_ore(app: &mut App, ship: Entity, count: u32) {
    let items = app.world().resource::<GameItems>().clone();
    app.world_mut()
        .get_mut::<ShipInventory>(ship)
        .expect("a ship has a hold")
        .add(&items, &ItemDesignId::from(ItemRoleType::IronOre), count);
}

/// The fleet escorts: root, id, name and follow order.
fn fleet(world: &mut World) -> Vec<(Entity, GeneratedBodyId, String, AIFollow)> {
    world
        .query_filtered::<(Entity, &GeneratedBodyId, &Name, &AIFollow), With<PlayerFleetMarker>>()
        .iter(world)
        .map(|(entity, id, name, follow)| (entity, id.clone(), name.to_string(), *follow))
        .collect()
}

/// After a Switch into a hired escort docked to the player, a save and a
/// Load bring back the same state: the player flies the escort's hull under
/// the escort's name with its own balance and no job, and the hull it left
/// holds the escort's fleet place, its hire and wage clock, its run, its
/// own hold and no credits. The records the save writes after the Load are
/// the records it wrote before.
#[test]
fn a_switch_into_a_docked_hire_saves_and_loads_as_it_stood() {
    let mut app = app();
    let Hire {
        ship,
        escort,
        id,
        contract,
        assignment,
    } = player_docked_to_a_hire(&mut app);
    app.world_mut()
        .entity_mut(ship)
        .insert(EntityId::new("player".to_string()));
    stow_ore(&mut app, ship, 3);
    let hold = app.world().get::<ShipInventory>(ship).cloned().unwrap();
    switch(&mut app, ship, escort);

    let saved = save_player(app.world_mut(), ship);
    let before = (
        steady(&saved_text(&saved.ship)),
        steady(&saved_text(&saved.fleet)),
    );
    let [escort_record] = &saved.fleet[..] else {
        panic!("one escort is saved, not {}", saved.fleet.len());
    };
    let escort_pose = escort_record.transform;

    // The shipped app steps physics in the menu before any Load. On an
    // app's first physics step avian's sleep pass zeroes the sleep clock of
    // every sleeping body, so a Load into an app that never stepped is a
    // case no player meets.
    let mut loaded = self::app();
    settle(&mut loaded);
    let ship = load_player(&mut loaded, saved);
    let world = loaded.world_mut();
    assert_eq!(world.get::<Name>(ship).unwrap().as_str(), "Escort");
    assert!(matches!(
        world.get::<SpaceshipController>(ship),
        Some(SpaceshipController::Player(_))
    ));
    assert_eq!(world.get::<ShipCredits>(ship).unwrap().0, 500);
    let root = world.entity(ship);
    assert!(
        !root.contains::<HireContract>()
            && !root.contains::<StationAssignment>()
            && !root.contains::<PlayerFleetMarker>(),
        "the hull the player flies has no job after the Load"
    );
    let [(left, left_id, name, follow)] = &fleet(world)[..] else {
        panic!("the left hull comes back once in the fleet");
    };
    assert_eq!(
        (left_id, name.as_str(), follow.leader, follow.side),
        (&id, "Old hull", ship, FLEET_SIDES[1]),
        "the left hull holds the escort's place"
    );
    let left = world.entity(*left);
    assert_eq!(
        left.get::<HireContract>(),
        Some(&contract),
        "its hire and wage clock"
    );
    assert_eq!(
        left.get::<StationAssignment>(),
        Some(&assignment),
        "its run"
    );
    assert!(!left.contains::<OwnedShipMarker>(), "hired, not owned");
    assert_eq!(left.get::<ShipCredits>().unwrap().0, 0);
    assert_eq!(
        format!("{:?}", left.get::<ShipInventory>().unwrap()),
        format!("{hold:?}"),
        "its own hold"
    );
    assert!(
        left.get::<Transform>()
            .unwrap()
            .translation
            .distance(escort_pose.translation)
            < 1e-3,
        "where it was saved"
    );

    let resaved = save_player(world, ship);
    assert_eq!(
        (
            steady(&saved_text(&resaved.ship)),
            steady(&saved_text(&resaved.fleet)),
        ),
        before,
        "the save after the Load writes the records the save before it wrote"
    );
}

/// After a Switch at a station into an owned ship docked there, a save and
/// a Load bring back the same state: the player flies the owned hull under
/// its name, and the hull it left is parked at the station as the player's,
/// docked at its port with its own hold and no credits. The records the save
/// writes after the Load are the records it wrote before.
#[test]
fn a_switch_at_a_station_saves_and_loads_with_the_left_hull_parked() {
    let mut app = app();
    let station = yard(&mut app);
    let ship = dock_ship(
        &mut app,
        "Old hull",
        (player(), None),
        station,
        (Vec3::NEG_Z, Quat::IDENTITY),
    );
    app.world_mut()
        .entity_mut(ship)
        .insert((EntityId::new("player".to_string()), ShipCredits(500)));
    stow_ore(&mut app, ship, 3);
    let hold = app.world().get::<ShipInventory>(ship).cloned().unwrap();
    let turn = Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2);
    let owned = dock_ship(&mut app, "Spare", (ai(), None), station, (Vec3::X, turn));
    app.world_mut().entity_mut(owned).insert(OwnedShipMarker);
    switch(&mut app, ship, owned);

    let saved = save_player(app.world_mut(), ship);
    let world = app.world();
    let (station_at, station_turn) = pose(world, station);
    let station_motion = (
        world.get::<LinearVelocity>(station).unwrap().0,
        world.get::<AngularVelocity>(station).unwrap().0,
    );
    let frozen = through_the_save(&freeze_station(world, station).expect("the yard is settled"));
    let before = (
        steady(&saved_text(&saved.ship)),
        steady(&saved_text(&frozen)),
    );

    let mut loaded = self::app();
    let station = {
        let pose = Transform::from_translation(station_at).with_rotation(station_turn);
        let mut commands = loaded.world_mut().commands();
        let mut entity = commands.spawn((
            pose,
            GlobalTransform::from(pose),
            EntityId::from(yard_id()),
            yard_id(),
        ));
        thaw_station(&mut entity, frozen);
        entity.insert((
            LinearVelocity(station_motion.0),
            AngularVelocity(station_motion.1),
        ));
        entity.id()
    };
    loaded.world_mut().flush();
    let ship = load_player(&mut loaded, saved);
    for _ in 0..FRAME_CAP {
        loaded.update();
    }

    let world = loaded.world_mut();
    assert_eq!(world.get::<Name>(ship).unwrap().as_str(), "Spare");
    assert_eq!(world.get::<ShipCredits>(ship).unwrap().0, 500);
    let [parked] = hulls(world, station)[..] else {
        panic!("the left hull parks once at the station after the Load");
    };
    let left = world.entity(parked);
    assert_eq!(left.get::<Name>().unwrap().as_str(), "Old hull");
    assert!(left.contains::<OwnedShipMarker>(), "the player's own");
    assert_eq!(left.get::<ShipCredits>().unwrap().0, 0);
    assert_eq!(
        format!("{:?}", left.get::<ShipInventory>().unwrap()),
        format!("{hold:?}"),
        "its own hold"
    );
    assert!(
        docked_with(world, parked, station),
        "docked at its port again"
    );

    let resaved = save_player(world, ship);
    let refrozen = freeze_station(world, station).expect("the yard is settled");
    assert_eq!(
        (
            steady(&saved_text(&resaved.ship)),
            steady(&saved_text(&refrozen)),
        ),
        before,
        "the save after the Load writes the records the save before it wrote"
    );
}
