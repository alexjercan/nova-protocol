//! What a drill puts into a scene: void scenarios, catalog ships, rocks,
//! planets, stations, and hulls built from single sections.

use bevy::prelude::*;
use nova_events::prelude::{EventAction, GameEventInfo};
use nova_probe::fixtures::{self, prelude::SectionSpec};
use nova_protocol::{nova_events, prelude::*};

/// Where a turret's centre sits above the spine cell it stands on, in cells.
const MOUNT_SEAT: f32 = 0.75;

/// A void scenario holding `objects` and a light rig around the origin.
pub fn void_scene(world: &World, id: &str, objects: Vec<ScenarioObjectConfig>) -> ScenarioConfig {
    ScenarioConfig {
        description: format!("The drill scene {id}."),
        events: fixtures::spawn_on_start(
            [
                objects,
                ThreePointRig::around("drill_lights", Meters3::ZERO, 30.0).objects(),
            ]
            .concat(),
        ),
        ..ScenarioConfig::new(
            id.to_string(),
            format!("Drill: {id}"),
            world.resource::<GameAssets>().cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

fn base(id: &str, position: Meters3) -> BaseScenarioObjectConfig {
    BaseScenarioObjectConfig {
        id: id.to_string(),
        name: id.to_string(),
        position,
        rotation: Quat::IDENTITY,
    }
}

/// The catalog ship `design` under an AI pilot on `side`.
pub fn ai_ship(
    id: &str,
    design: &str,
    side: Allegiance,
    position: Meters3,
) -> ScenarioObjectConfig {
    ship(
        id,
        design,
        Some(side),
        SpaceshipController::AI(AIControllerConfig::default()),
        position,
    )
}

/// The catalog ship `design` with nobody aboard.
pub fn drifter(id: &str, design: &str, position: Meters3) -> ScenarioObjectConfig {
    ship(
        id,
        design,
        Some(Allegiance::Neutral),
        SpaceshipController::None,
        position,
    )
}

/// The catalog ship `design` under the player, with no weapon bound beyond
/// what [`PlayerControllerConfig::default`] binds.
pub fn player_ship(id: &str, design: &str, position: Meters3) -> ScenarioObjectConfig {
    ship(
        id,
        design,
        None,
        SpaceshipController::Player(PlayerControllerConfig::default()),
        position,
    )
}

/// The catalog ship `design` under `controller`.
pub fn ship(
    id: &str,
    design: &str,
    side: Option<Allegiance>,
    controller: SpaceshipController,
    position: Meters3,
) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: base(id, position),
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller,
            allegiance: side,
            design: ShipDesignSource::Prototype {
                id: design.into(),
                section_patches: default(),
            },
            ..default()
        }),
    }
}

/// A rock of nominal `radius` moving at `velocity`.
pub fn rock(
    world: &World,
    id: &str,
    position: Meters3,
    radius: Meters,
    velocity: MetersPerSecond3,
) -> ScenarioObjectConfig {
    let mut rock = fixtures::asteroid(
        world.resource::<GameAssets>(),
        id,
        id,
        position,
        radius,
        None,
    );
    let ScenarioObjectKind::Asteroid(config) = &mut rock.kind else {
        unreachable!("the asteroid fixture builds an asteroid");
    };
    config.initial_velocity = velocity;
    rock
}

/// A planet: a static gravity well.
pub fn planet(
    id: &str,
    position: Meters3,
    planet_type: PlanetType,
    radius: Meters,
    seed: u32,
    mass: f32,
) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: base(id, position),
        kind: ScenarioObjectKind::Planet(PlanetConfig::new(planet_type, radius, seed, mass)),
    }
}

/// The shipped waystation on `side`, with an empty hold.
pub fn station(id: &str, side: Allegiance, position: Meters3) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: base(id, position),
        kind: ScenarioObjectKind::Station(StationConfig {
            market: None,
            design: StationDesignSource::Prototype("base/block_waystation".into()),
            look: ShipLook::default(),
            advancement: 0.25,
            inventory: ShipInventoryStock::default(),
            credits: 5_000,
            allegiance: side,
            derelict: false,
            initial_velocity: MetersPerSecond3::ZERO,
        }),
    }
}

/// Spawn `object` into the live scenario, through the action content uses.
pub fn spawn(world: &mut World, object: &ScenarioObjectConfig) {
    object.action(
        &mut world.resource_mut::<NovaEventWorld>(),
        &GameEventInfo::default(),
    );
}

/// `object`, spawned with `velocity` on it.
pub fn moving(
    mut object: ScenarioObjectConfig,
    velocity: MetersPerSecond3,
) -> ScenarioObjectConfig {
    match &mut object.kind {
        ScenarioObjectKind::Spaceship(ship) => ship.initial_velocity = velocity,
        ScenarioObjectKind::Station(station) => station.initial_velocity = velocity,
        ScenarioObjectKind::Asteroid(rock) => rock.initial_velocity = velocity,
        _ => panic!("drill: only a ship, a station or a rock spawns moving"),
    }
    object
}

/// `object`, turned to `rotation`.
pub fn turned(mut object: ScenarioObjectConfig, rotation: Quat) -> ScenarioObjectConfig {
    object.base.rotation = rotation;
    object
}

/// The rotation that points -Z from `position` at the origin.
pub fn facing_the_middle(position: Meters3) -> Quat {
    let up = if position.get().normalize().dot(Vec3::Y).abs() > 0.9 {
        Vec3::X
    } else {
        Vec3::Y
    };
    Transform::from_translation(position.to_engine())
        .looking_at(Vec3::ZERO, up)
        .rotation
}

/// The catalog ship `design` under the player, with every weapon it carries on
/// the left mouse button.
pub fn armed_player(
    world: &World,
    id: &str,
    design: &str,
    position: Meters3,
) -> ScenarioObjectConfig {
    let sections = world.resource::<GameSections>();
    let input_mapping = world
        .resource::<GameShipDesigns>()
        .get_design(&design.into())
        .unwrap_or_else(|| panic!("drill: no ship design '{design}'"))
        .design
        .sections
        .iter()
        .filter(|section| {
            section
                .source
                .resolve(Some(sections))
                .is_some_and(|config| {
                    matches!(
                        config.kind,
                        SectionKind::Turret(_)
                            | SectionKind::Torpedo(_)
                            | SectionKind::Railgun(_)
                            | SectionKind::Mining(_)
                    )
                })
        })
        .map(|section| (section.id.clone(), vec![MouseButton::Left.into()]))
        .collect();
    ship(
        id,
        design,
        None,
        SpaceshipController::Player(PlayerControllerConfig {
            input_mapping,
            docked_at: None,
        }),
        position,
    )
}

/// A hull of single catalog sections, for the shapes no catalog ship has.
pub fn built_ship(
    world: &World,
    id: &str,
    side: Allegiance,
    controller: SpaceshipController,
    position: Meters3,
    specs: &[SectionSpec],
) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: base(id, position),
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            allegiance: Some(side),
            ..fixtures::ship(world.resource::<GameSections>(), controller, specs)
        }),
    }
}

/// A row of `mounts` point defense turrets on a spine, firing upwards, with
/// ammunition that never runs out.
pub fn pdc_battery(
    world: &World,
    id: &str,
    side: Allegiance,
    controller: SpaceshipController,
    position: Meters3,
    mounts: usize,
) -> ScenarioObjectConfig {
    let mut specs = Vec::with_capacity(mounts * 2);
    for i in 0..mounts {
        let x = i as f32 - (mounts / 2) as f32;
        let spine = if i == mounts / 2 {
            "base/basic_controller_section"
        } else {
            "base/reinforced_hull_section"
        };
        specs.push(SectionSpec::new(
            format!("spine_{i}"),
            spine,
            Vec3::new(x, 0.0, 0.0),
        ));
        specs.push(
            SectionSpec::new(
                format!("mount_{i}"),
                "base/pdc_kinetic_turret_section",
                Vec3::new(x, MOUNT_SEAT, 0.0),
            )
            .unlimited(),
        );
    }
    built_ship(world, id, side, controller, position, &specs)
}

/// A square wall of `side_tubes` by `side_tubes` torpedo tubes that never run
/// out, firing along -Z, with its flight computer at one corner and nobody
/// aboard.
pub fn torpedo_rack(
    world: &World,
    id: &str,
    side: Allegiance,
    position: Meters3,
    side_tubes: usize,
) -> ScenarioObjectConfig {
    let half = (side_tubes as f32 - 1.0) / 2.0;
    let mut specs = vec![SectionSpec::new(
        "controller",
        "base/basic_controller_section",
        Vec3::new(-half - 1.0, -half, 0.0),
    )];
    specs.extend((0..side_tubes * side_tubes).map(|i| {
        SectionSpec::new(
            format!("tube_{i}"),
            "base/torpedo_section",
            // The tube is two cells long, so its centre sits between them.
            Vec3::new(
                (i % side_tubes) as f32 - half,
                (i / side_tubes) as f32 - half,
                0.5,
            ),
        )
        .unlimited()
    }));
    built_ship(world, id, side, SpaceshipController::None, position, &specs)
}

/// A solid block of hull, `size` cells, with its flight computer at one corner
/// and nobody aboard.
pub fn solid_block(
    world: &World,
    id: &str,
    position: Meters3,
    size: IVec3,
) -> ScenarioObjectConfig {
    let mut specs = Vec::with_capacity((size.x * size.y * size.z) as usize);
    for x in 0..size.x {
        for y in 0..size.y {
            for z in 0..size.z {
                let asset = if (x, y, z) == (0, 0, 0) {
                    "base/basic_controller_section"
                } else {
                    "base/reinforced_hull_section"
                };
                specs.push(SectionSpec::new(
                    format!("cell_{x}_{y}_{z}"),
                    asset,
                    (IVec3::new(x, y, z) - size / 2).as_vec3(),
                ));
            }
        }
    }
    built_ship(
        world,
        id,
        Allegiance::Neutral,
        SpaceshipController::None,
        position,
        &specs,
    )
}
