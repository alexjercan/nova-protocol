use std::{collections::BTreeMap, panic::AssertUnwindSafe};

use bevy::ecs::system::RunSystemOnce;
use nova_assets::prelude::{ContentCatalogDigest, LoadedSectionPack};
use nova_events::prelude::{Meters, Meters3, WorldExtentType};
use nova_gameplay::prelude::{
    dominant_well_acceleration, Allegiance, ClusterType, Fnv64, GameItems, GravitySettings,
    GravityWell, ItemCategoryType, ItemDesignId, ShipRoleType, ShipSizeType,
};
use nova_scenario::prelude::{
    resolve_ship_design, CloudType, GameShipDesigns, GeneratedWorldConfig, InterfaceFeatureType,
    PlanetType, ScenarioConfig, ScenarioRole, SectionSource, ShipDesign, SpaceshipController,
    SpaceshipSectionConfig,
};
use nova_ship::prelude::GameSections;

use super::*;
use crate::clusters::{gas_giant_homes, CLOUD_STATION_ROOM};

const SEED: u32 = 20_260_923;

/// The ship-layout test packs as the merge would register them, under
/// `digest`.
fn loaded_with(digest: u64) -> LoadedSectionPacks {
    LoadedSectionPacks {
        packs: crate::ship_layout::fixture::packs()
            .into_iter()
            .map(|pack| LoadedSectionPack {
                id: pack.id,
                dependencies: pack.dependencies,
                sections: pack.sections,
            })
            .collect(),
        digest: ContentCatalogDigest(digest),
    }
}

/// The loaded catalog every test world arms over.
fn loaded() -> LoadedSectionPacks {
    loaded_with(1)
}

/// The fixture styles.
fn styles() -> GameStyles {
    crate::test_support::fixture_styles()
}

/// A generator pinned to [`loaded`] and checked against [`styles`].
pub(crate) fn fixture_world() -> NovaLayeredWorld {
    crate::test_support::fixture_cargo_slots().install(
        NovaLayeredWorld::from_loaded(
            &loaded(),
            &styles(),
            &nova_gameplay::test_support::test_items(),
            &crate::test_support::fixture_recipes(),
            &crate::test_support::fixture_research(),
            &crate::test_support::fixture_cargo(),
            &crate::test_support::fixture_rocks(),
            WorldExtentType::Unbounded,
        )
        .expect("the fixture packs build a snapshot and every role and archetype has a style"),
    )
}

/// A generated world that takes its seed from the session.
fn session_world() -> ScenarioWorldType {
    ScenarioWorldType::Generated(GeneratedWorldConfig {
        loot_table: None,
        seed: None,
        bounds: None,
        extent: WorldExtentType::Unbounded,
        interface: InterfaceFeatureType::ALL.to_vec(),
    })
}

/// A generated world with its own seed, one no session carries.
const FIXED_SEED: u32 = 7;

fn fixed_world() -> ScenarioWorldType {
    ScenarioWorldType::Generated(GeneratedWorldConfig {
        loot_table: None,
        seed: Some(FIXED_SEED),
        bounds: None,
        extent: WorldExtentType::Unbounded,
        interface: InterfaceFeatureType::ALL.to_vec(),
    })
}

fn scenario(world: ScenarioWorldType) -> CurrentScenario {
    CurrentScenario(Some(ScenarioConfig {
        world,
        ..ScenarioConfig::new(
            "under_test",
            "Under Test",
            "sky.png".into(),
            ScenarioWorldType::void(&[]),
        )
    }))
}

/// A world holding a live scenario on `on` and the New Game session.
fn world(on: ScenarioWorldType) -> World {
    let mut world = World::new();
    world.insert_resource(scenario(on));
    world.insert_resource(OpenWorldSession {
        seed: SEED,
        role: crate::test_support::FIXTURE_ROLE_ID.into(),
        start: crate::start::starting_station(SEED, &fixture_world())
            .expect("the fixture seed has a living ally station near the origin"),
    });
    world.insert_resource(loaded());
    world.insert_resource(styles());
    world.insert_resource(nova_gameplay::test_support::test_items());
    world.insert_resource(crate::test_support::fixture_recipes());
    world.insert_resource(crate::test_support::fixture_cargo());
    world.insert_resource(crate::test_support::fixture_cargo_slots());
    world.insert_resource(crate::test_support::fixture_rocks());
    world.insert_resource(crate::test_support::fixture_research());
    world
}

fn sync(world: &mut World) {
    world
        .run_system_once(sync_open_world)
        .expect("sync_open_world runs");
}

fn armed(world: &World) -> Option<&WorldConfig<NovaLayeredWorld>> {
    world.get_resource::<WorldConfig<NovaLayeredWorld>>()
}

fn session_config() -> WorldConfig<NovaLayeredWorld> {
    WorldConfig {
        seed: SEED,
        sector_edge: OPEN_WORLD_SECTOR_EDGE,
        active_radius: OPEN_WORLD_ACTIVE_RADIUS,
        generator: fixture_world(),
    }
}

/// The promise a world seed makes: the whole live window around the start
/// describes the same pristine sectors whichever order it is walked in.
#[test]
fn the_open_world_describes_the_same_sectors_in_any_visit_order() {
    let config = session_config();
    let cells: Vec<SectorCoord> = desired_sectors(SectorCoord::ORIGIN, config.active_radius)
        .into_iter()
        .collect();
    let describe_all = |order: &[SectorCoord]| {
        order
            .iter()
            .map(|coord| {
                let description = generate_sector(&config, *coord)
                    .unwrap_or_else(|fault| panic!("sector {coord:?}: {fault}"));
                (*coord, description.canonical())
            })
            .collect::<BTreeMap<_, _>>()
    };

    let forward = describe_all(&cells);
    let reverse = describe_all(&cells.iter().rev().copied().collect::<Vec<_>>());
    let strided = describe_all(
        &(0..cells.len())
            .map(|step| cells[step * 7 % cells.len()])
            .collect::<Vec<_>>(),
    );

    assert_eq!(forward.len(), 125, "radius 2 keeps a 5x5x5 window live");
    assert!(
        forward.values().any(|text| text.contains("\n  section ")),
        "the window must hold a generated ship"
    );
    assert_eq!(forward, reverse, "a reverse walk changed a sector");
    assert_eq!(forward, strided, "a strided walk changed a sector");
}

/// A generated station wears the station style its
/// civilization's palette names, as the streamed sector spawns it. Arming
/// refuses a palette station style that no loaded style authors.
#[test]
fn a_generated_station_wears_its_palette_station_style() {
    let armed_with = |authored: bool| {
        let fixture = styles();
        let palettes = fixture.palettes.clone();
        let station_styles = palettes
            .iter()
            .map(|palette| palette.styles.station.clone());
        let authored_styles: Vec<_> = fixture
            .styles
            .iter()
            .filter(|style| authored || !station_styles.clone().any(|id| id == style.id))
            .cloned()
            .collect();
        NovaLayeredWorld::from_loaded(
            &loaded(),
            &GameStyles::new(authored_styles, palettes),
            &nova_gameplay::test_support::test_items(),
            &crate::test_support::fixture_recipes(),
            &crate::test_support::fixture_research(),
            &crate::test_support::fixture_cargo(),
            &crate::test_support::fixture_rocks(),
            WorldExtentType::Unbounded,
        )
        .map(|world| crate::test_support::fixture_cargo_slots().install(world))
    };

    let config = WorldConfig {
        generator: armed_with(true).expect("every palette station style is authored"),
        ..session_config()
    };
    let mut worn = 0;
    for coord in desired_sectors(SectorCoord::ORIGIN, config.active_radius) {
        let description = generate_sector(&config, coord)
            .unwrap_or_else(|fault| panic!("sector {coord:?}: {fault}"));
        for station in description.stations() {
            let palette = config.generator.parts().palette(station.civilization);
            let index = palette
                .as_str()
                .strip_prefix("palette_")
                .expect("a fixture palette id");
            assert_eq!(
                station.spawn.look.style.as_deref(),
                Some(format!("station_{index}").as_str()),
                "station {} of {palette} wears its palette's station style",
                station.id
            );
            worn += 1;
        }
    }
    assert!(worn > 0, "the window must hold a generated station");

    let faults =
        armed_with(false).expect_err("an unauthored palette station style refuses the world");
    assert!(
        faults.iter().any(|fault| matches!(
            fault,
            ShipPartFault::MissingPaletteStationStyle { palette, style }
                if palette.as_str() == "palette_0" && style == "station_0"
        )),
        "{faults:?}"
    );
}

/// Every planned ship but a station worker is a goods and credit source: each
/// in the live window carries stock its resolved hold fits and a positive
/// balance in its condition's band, and a wreck's mixed stock need not hold a
/// plate. A hold that cannot fit one unit of its role's lightest item gets no
/// stock. The generator states the whole spawn: an intact ship is AI-flown on
/// its civilization's side with the crew leash, every crew arrives holding
/// fire, and a wreck is unflown, Neutral and lootable.
#[test]
fn every_planned_ship_carries_goods_its_hold_fits_and_credits() {
    let config = session_config();
    let parts = config.generator.parts();
    let items = config.generator.items();
    let sections = GameSections(
        parts
            .parts()
            .iter()
            .map(|part| part.config.clone())
            .collect(),
    );
    let (mut intact, mut wrecks, mut plateless_wrecks, mut patrolling) = (0, 0, 0, 0);
    for coord in desired_sectors(SectorCoord::ORIGIN, config.active_radius) {
        let description = generate_sector(&config, coord)
            .unwrap_or_else(|fault| panic!("sector {coord:?}: {fault}"));
        for ship in description.ships() {
            // A station worker starts by its station's rule instead: a miner
            // or trader empty and broke, a patrol on its station's loop.
            if ship.assignment.is_some() {
                continue;
            }
            let spawn = &ship.spawn;
            let stacks: Vec<(&ItemDesignId, u32)> = spawn.inventory.stacks().collect();
            assert!(!stacks.is_empty(), "ship {} carries no goods", ship.id);
            let (resolved, errors) =
                resolve_ship_design(&spawn.design, &GameShipDesigns::default(), &sections);
            assert!(errors.is_empty(), "ship {}: {errors:?}", ship.id);
            assert!(
                spawn.inventory.mass_g(items) <= u64::from(resolved.cargo_capacity_g()),
                "ship {} overfills its hold",
                ship.id
            );
            let side = spawn.allegiance.expect("a generated ship states its side");
            let credits = match ship.condition {
                SectorShipConditionType::Intact => {
                    intact += 1;
                    let SpaceshipController::AI(crew) = &spawn.controller else {
                        panic!("intact ship {} is not AI-flown", ship.id);
                    };
                    assert!(!spawn.lootable, "intact ship {} is lootable", ship.id);
                    assert_eq!(crew.leash, Some(Meters(5_000.0)), "ship {} leash", ship.id);
                    assert_eq!(
                        crew.engage_delay,
                        Some(8.0),
                        "ship {} arrival grace: every crew holds fire on arrival, on the {side:?} \
                         side too",
                        ship.id
                    );
                    patrolling += usize::from(!crew.patrol.is_empty());
                    assert_eq!(
                        crew.patrol.len(),
                        crew.patrol_stops.len(),
                        "ship {} stops",
                        ship.id
                    );
                    for (waypoint, stop) in crew.patrol.iter().zip(&crew.patrol_stops) {
                        let reach = (waypoint.get() - ship.position.get()).length();
                        assert!(
                            (reach - 1_500.0).abs() < 1.0,
                            "ship {} patrols {reach} m out",
                            ship.id
                        );
                        assert!(
                            SectorCoord::containing(*waypoint, config.sector_edge) == coord,
                            "ship {} patrols out of its cell",
                            ship.id
                        );
                        assert!(
                            (30.0..=60.0).contains(stop),
                            "ship {} stops {stop} s",
                            ship.id
                        );
                    }
                    50..=2_000
                }
                SectorShipConditionType::Derelict => {
                    wrecks += 1;
                    assert!(
                        matches!(spawn.controller, SpaceshipController::None),
                        "derelict {} is flown",
                        ship.id
                    );
                    assert_eq!(
                        side,
                        Allegiance::Neutral,
                        "derelict {} takes a side",
                        ship.id
                    );
                    assert!(spawn.lootable, "derelict {} is not lootable", ship.id);
                    plateless_wrecks += usize::from(
                        !stacks
                            .iter()
                            .any(|(item, _)| item.as_str() == "base/HullPlate"),
                    );
                    1..=500
                }
            };
            assert!(
                credits.contains(&spawn.credits),
                "ship {} holds {} credits",
                ship.id,
                spawn.credits
            );
        }
    }
    assert!(intact > 0, "the window must hold an intact ship");
    assert!(patrolling > 0, "the window must hold a patrolling ship");
    assert!(wrecks > 0, "the window must hold a wreck");
    assert!(
        plateless_wrecks > 0,
        "a wreck's mixed stock may hold no plate"
    );

    let docks_only = ShipDesign {
        sections: parts
            .parts()
            .iter()
            .filter(|part| part.family == ShipPartFamilyType::Docking)
            .take(1)
            .map(|part| SpaceshipSectionConfig {
                id: "dock".to_string(),
                position: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                source: SectionSource::prototype(part.id()),
            })
            .collect(),
        ..default()
    };
    assert_eq!(
        docks_only.sections.len(),
        1,
        "the fixture has a docking port"
    );
    for role in ShipRoleType::ALL {
        assert_eq!(
            ship_stock(
                parts,
                items,
                &docks_only,
                role,
                SectorShipConditionType::Derelict,
                0.0,
                0
            ),
            None,
            "{role:?}"
        );
    }
}

/// Only an intact scavenger carries contraband: at most one unit, in about
/// half the holds, and every other stack is the one a catalog with no
/// contraband item draws. No other role and no wreck carries any.
#[test]
fn an_intact_scavenger_alone_may_carry_one_unit_of_contraband() {
    let config = session_config();
    let parts = config.generator.parts();
    let items = config.generator.items();
    let lawful_only = GameItems::new(
        items
            .iter()
            .filter(|item| item.category != ItemCategoryType::Contraband)
            .cloned(),
    );
    assert!(
        lawful_only.iter().count() < items.iter().count(),
        "the fixture catalog has a contraband item"
    );
    let civilization = CivilizationField::new(SEED).civilization([0, 0, 0]);
    let (mut carriers, mut scavengers) = (0, 0);
    for role in ShipRoleType::ALL {
        for seed in 0..40_u32 {
            let request = ShipLayoutRequest {
                seed,
                civilization: civilization.id,
                role,
                advancement: 0.5,
                size: ShipSizeType::Advancement,
                spare_drive: ShipSpareDriveType::Without,
                mining: ShipMiningType::Drawn,
            };
            let Ok(layout) = generate_ship(parts, request) else {
                continue;
            };
            for condition in [
                SectorShipConditionType::Intact,
                SectorShipConditionType::Derelict,
            ] {
                let stock = |items: &GameItems| {
                    ship_stock(parts, items, &layout.design, role, condition, 0.5, seed).map(
                        |stock| {
                            stock
                                .stacks()
                                .map(|(item, count)| (item.clone(), count))
                                .collect::<Vec<_>>()
                        },
                    )
                };
                let (Some(with), Some(without)) = (stock(items), stock(&lawful_only)) else {
                    continue;
                };
                let contraband: Vec<_> = with
                    .iter()
                    .filter(|(item, _)| items.design(item).category == ItemCategoryType::Contraband)
                    .collect();
                let rest: Vec<_> = with
                    .iter()
                    .filter(|(item, _)| items.design(item).category != ItemCategoryType::Contraband)
                    .cloned()
                    .collect();
                assert_eq!(
                    rest, without,
                    "{role:?} {condition:?} {seed}: the other stacks"
                );
                let may_carry =
                    role == ShipRoleType::Scavenger && condition == SectorShipConditionType::Intact;
                if may_carry {
                    scavengers += 1;
                    carriers += contraband.len();
                    assert!(
                        contraband.iter().all(|(_, count)| *count == 1) && contraband.len() <= 1,
                        "scavenger {seed} carries {contraband:?}"
                    );
                } else {
                    assert!(
                        contraband.is_empty(),
                        "{role:?} {condition:?} {seed} carries {contraband:?}"
                    );
                }
            }
        }
    }
    assert!(scavengers >= 20, "{scavengers} scavenger layouts built");
    assert!(
        carriers * 4 >= scavengers && carriers * 4 <= scavengers * 3,
        "{carriers} of {scavengers} intact scavengers carry contraband"
    );
}

/// A ship gets a loop only where at least two waypoints fit: one that fits
/// alone gives no loop, and the holds of the kept waypoints do not shift when
/// another is refused.
#[test]
fn a_patrol_needs_two_fitting_waypoints() {
    let plan = |fits: &dyn Fn(Meters3) -> bool| {
        crate::sector_ships::plan_patrol(
            crate::sector_ships::patrol_key(7, [1, 0, -1], 2),
            Meters3::ZERO,
            Quat::IDENTITY,
            crate::sector_ships::PATROL_RADIUS,
            fits,
        )
    };
    let (all, all_stops) = plan(&|_| true);
    assert_eq!((all.len(), all_stops.len()), (4, 4));
    for waypoint in &all {
        assert!(
            waypoint.get().y.abs() < 1e-3,
            "{waypoint:?} leaves the level plane"
        );
    }

    let first = all[0];
    let (alone, alone_stops) = plan(&|waypoint| waypoint == first);
    assert!(alone.is_empty() && alone_stops.is_empty());

    let refused = all[1];
    let (three, three_stops) = plan(&|waypoint| waypoint != refused);
    assert_eq!(three, [all[0], all[2], all[3]]);
    assert_eq!(three_stops, [all_stops[0], all_stops[2], all_stops[3]]);
}

/// A pinned window generates what it was recorded with: every rock, planetoid,
/// ship and cloud, to the canonical text, in the window the examples fly. The
/// clouds have a digest of their own: they never move a body.
///
/// Each digest is FNV-1a 64 over the concatenated canonical descriptions of
/// the 125 cells around the origin, walked in `desired_sectors` order, for
/// seed 20,260,922 at a 32 km edge. Every input is written out here rather
/// than read from the session constants, so retuning New Game cannot move the
/// recorded window. A deliberate change to the generator's output, or to the
/// canonical text itself, changes this digest; record the new value from the
/// left side of this test's failure message and say which of the two moved.
#[test]
fn a_pinned_window_generates_the_recorded_bodies() {
    let config = WorldConfig {
        seed: 20_260_922,
        sector_edge: Meters(32_000.0),
        active_radius: 2,
        generator: fixture_world(),
    };
    let canonical: String = desired_sectors(SectorCoord::ORIGIN, config.active_radius)
        .into_iter()
        .map(|coord| {
            generate_sector(&config, coord)
                .unwrap_or_else(|fault| panic!("sector {coord:?}: {fault}"))
                .canonical()
        })
        .collect();
    let (clouds, bodies): (Vec<&str>, Vec<&str>) = canonical
        .split_inclusive('\n')
        .partition(|line| line.starts_with("cloud "));
    assert_eq!(
        Fnv64::new().write(bodies.concat().as_bytes()).finish(),
        0x92c0_35f1_bd82_348f,
        "the pinned window's bodies changed"
    );
    assert_eq!(
        Fnv64::new().write(clouds.concat().as_bytes()).finish(),
        0x922b_ad31_2a41_2019,
        "the pinned window's clouds changed"
    );
}

/// Dust covers a rock of a rocky cluster and gas hangs beside a world. No
/// cloud stands in a world or its ring, over a ship, in a station's traffic or
/// round the berth of a new game, and most cells have none.
#[test]
fn a_generated_cloud_stands_at_a_rock_or_a_world_and_clear_of_the_rest() {
    let (mut dust, mut gas, mut cells, mut cloudy) = (0, 0, 0, 0);
    for seed in 1..=2 {
        let config = WorldConfig {
            seed,
            ..session_config()
        };
        let start = starting_station(seed, &config.generator).expect("the seed has a start");
        let mut coords = desired_sectors(SectorCoord::ORIGIN, 2);
        coords.insert(SectorCoord::containing(start.position, config.sector_edge));
        for coord in coords {
            let sector = generate_sector(&config, coord)
                .unwrap_or_else(|fault| panic!("seed {seed} sector {coord:?}: {fault}"));
            cells += 1;
            cloudy += usize::from(!sector.clouds().is_empty());
            for cloud in sector.clouds() {
                let gap = |at: Meters3| cloud.position.distance(at) - cloud.config.radius;
                for planet in sector.planets() {
                    let ring = planet.config.ring.map(|ring| ring.outer_radius);
                    let reach = planet
                        .config
                        .body_radius()
                        .max(ring.unwrap_or(Meters::ZERO));
                    assert!(
                        gap(planet.position) > reach,
                        "{} is in {}",
                        cloud.id,
                        planet.id
                    );
                }
                for station in sector.stations() {
                    assert!(
                        gap(station.position) > station.clearance + CLOUD_STATION_ROOM,
                        "{} is in the traffic of {}",
                        cloud.id,
                        station.id
                    );
                }
                for ship in sector.ships() {
                    assert!(
                        gap(ship.position) > ship.clearance,
                        "{} hides {}",
                        cloud.id,
                        ship.id
                    );
                }
                assert!(
                    gap(start.spawn) > Meters::ZERO,
                    "{} hides the start",
                    cloud.id
                );
                match cloud.config.cloud_type {
                    CloudType::Dust => {
                        dust += 1;
                        assert!(sector
                            .cluster_types()
                            .iter()
                            .any(|cluster| *cluster != ClusterType::PlanetHeavy));
                        assert!(
                            sector
                                .asteroids()
                                .iter()
                                .any(|rock| gap(rock.position) < Meters::ZERO),
                            "{} covers no rock",
                            cloud.id
                        );
                    }
                    CloudType::Gas => {
                        gas += 1;
                        assert!(
                            sector
                                .planets()
                                .iter()
                                .any(|planet| gap(planet.position) < Meters(6_000.0)),
                            "{} is far from every world",
                            cloud.id
                        );
                    }
                }
            }
        }
    }
    assert!(dust > 0 && gas > 0, "{dust} dust and {gas} gas clouds");
    assert!(cloudy * 2 < cells, "{cloudy} of {cells} cells have a cloud");
}

/// How far a body that starts at `position` with `velocity` strays from its
/// first distance to `centre` in one turn around it, as a share of that
/// distance, under the gravity rule the game applies.
fn orbit_drift(
    centre: Vec3,
    position: Vec3,
    velocity: Vec3,
    wells: &[(Entity, Vec3, GravityWell)],
) -> f32 {
    const STEPS: usize = 720;
    let settings = GravitySettings::default();
    let (mut candidates, mut pulls) = (Vec::new(), Vec::new());
    let start = position.distance(centre);
    let step = std::f32::consts::TAU * start / velocity.length() / STEPS as f32;
    let (mut at, mut speed, mut owner, mut drift) = (position, velocity, None, 0.0_f32);
    for _ in 0..STEPS {
        at += speed * step * 0.5;
        let pull =
            dominant_well_acceleration(at, owner, wells, &settings, &mut candidates, &mut pulls);
        owner = pull.map(|(well, _)| well);
        speed += pull.map_or(Vec3::ZERO, |(_, pull)| pull) * step;
        at += speed * step * 0.5;
        drift = drift.max((at.distance(centre) / start - 1.0).abs());
    }
    drift
}

/// Rings are common enough to find and never stand in something: of the gas
/// giants around the origin some wear one, every ring clears its own planet
/// and every other world, no station orbits inside one, and every rock that
/// flies in a ring lies in its plane and keeps its distance for a whole turn.
#[test]
fn a_generated_ring_clears_every_world_and_its_rocks_orbit_in_its_plane() {
    let (mut giants, mut rings, mut rocky, mut rocks) = (0, 0, 0, 0);
    for seed in 1..=3 {
        let config = WorldConfig {
            seed,
            ..session_config()
        };
        for coord in gas_giant_homes(seed, config.sector_edge, 4) {
            let sector = generate_sector(&config, coord)
                .unwrap_or_else(|fault| panic!("seed {seed} sector {coord:?}: {fault}"));
            for planet in sector.planets() {
                let is_giant = planet.config.planet_type == PlanetType::GasGiant;
                giants += usize::from(is_giant);
                let Some(ring) = planet.config.ring else {
                    continue;
                };
                rings += 1;
                assert!(is_giant, "{} wears a ring and is no gas giant", planet.id);
                planet.config.validate().expect("a generated ring is valid");
                let normal = planet.config.tilt() * Vec3::Y;
                let outer = ring.outer_radius.get();
                let gap = |other: Meters3| {
                    let offset = other.get() - planet.position.get();
                    let height = offset.dot(normal);
                    let in_plane = (offset - normal * height).length();
                    (in_plane - outer).max(0.0).hypot(height)
                };
                for other in sector
                    .planets()
                    .iter()
                    .filter(|other| other.id != planet.id)
                {
                    assert!(
                        gap(other.position) >= other.config.body_radius().get(),
                        "the ring of {} cuts {}",
                        planet.id,
                        other.id
                    );
                }
                let orbiting = sector
                    .stations()
                    .iter()
                    .find(|station| station.position.distance(planet.position) < ring.outer_radius);
                assert!(
                    orbiting.is_none(),
                    "a station stands in the ring of {}",
                    planet.id
                );

                let wells: Vec<(Entity, Vec3, GravityWell)> = sector
                    .planets()
                    .iter()
                    .enumerate()
                    .map(|(at, world)| {
                        let reach = world.config.body_radius().to_engine();
                        (
                            Entity::from_raw_u32(at as u32 + 1).expect("a small index is valid"),
                            world.position.to_engine(),
                            GravityWell::from_mass(
                                world.config.mass,
                                reach,
                                &GravitySettings::default(),
                            ),
                        )
                    })
                    .collect();
                let before = rocks;
                for rock in sector.asteroids() {
                    let offset = rock.position.get() - planet.position.get();
                    if !rock.id.to_string().contains("_ring_") || offset.length() > outer {
                        continue;
                    }
                    rocks += 1;
                    let velocity = rock.config.initial_velocity.get();
                    assert!(
                        offset.dot(normal).abs() < 1.0,
                        "{} is off its ring",
                        rock.id
                    );
                    assert!(
                        velocity.length() > 0.0
                            && velocity.normalize().dot(offset.normalize()).abs() < 1e-3
                            && velocity.normalize().dot(normal).abs() < 1e-3,
                        "{} does not circle in its ring",
                        rock.id
                    );
                    let drift = orbit_drift(
                        planet.position.to_engine(),
                        rock.position.to_engine(),
                        rock.config.initial_velocity.to_engine(),
                        &wells,
                    );
                    assert!(drift < 0.02, "{} leaves its lane by {drift}", rock.id);
                }
                rocky += usize::from(rocks > before);
            }
        }
    }
    let found = format!("{giants} gas giants, {rings} rings, {rocky} with {rocks} rocks");
    println!("{found}");
    assert!(rings * 4 >= giants && rocks > rings, "{found}");
}

/// The key promise of a bounded world: it is the open world with cells left
/// out, never a different world. For ten seeds, every listed cell describes
/// byte for byte as the same cell of the unbounded world, and every cell
/// round them describes as empty.
#[test]
fn a_bounded_world_fills_its_cells_as_the_open_world_and_leaves_the_rest_empty() {
    let listed = [SectorCoord::ORIGIN, SectorCoord::new(1, 0, 0)];
    let outside = [
        SectorCoord::new(-1, 0, 0),
        SectorCoord::new(2, 0, 0),
        SectorCoord::new(0, 1, 0),
        SectorCoord::new(1, 0, -1),
    ];
    let mut bodies = 0;
    for seed in 1..=10 {
        let open = WorldConfig {
            seed,
            ..session_config()
        };
        let bounded = WorldConfig {
            generator: open
                .generator
                .over(WorldExtentType::Sectors(listed.to_vec())),
            ..open.clone()
        };
        let describe = |config: &WorldConfig<NovaLayeredWorld>, coord| {
            generate_sector(config, coord)
                .unwrap_or_else(|fault| panic!("seed {seed} sector {coord:?}: {fault}"))
        };
        for coord in listed {
            let (whole, kept) = (describe(&open, coord), describe(&bounded, coord));
            assert_eq!(
                kept.canonical(),
                whole.canonical(),
                "seed {seed}: the listed cell {coord} changed"
            );
            assert_eq!(kept.cluster_types(), whole.cluster_types());
            bodies += kept.object_count();
        }
        for coord in outside {
            let empty = describe(&bounded, coord);
            assert_eq!(
                (empty.object_count(), empty.cluster_types()),
                (0, &[][..]),
                "seed {seed}: the cell {coord} outside the extent holds something"
            );
        }
    }
    assert!(bodies > 0, "no listed cell of ten seeds holds a body");
}

/// A Retry on a scenario with another extent is a new world: the arming
/// check sees the extent, so the config is written again and `nova_world`
/// retires the old cells.
#[test]
fn a_changed_extent_re_arms_the_world() {
    let mut world = world(fixed_world());
    world.spawn(PlayerSpaceshipMarker);
    sync(&mut world);
    world.clear_trackers();

    let one = WorldExtentType::Sectors(vec![SectorCoord::ORIGIN]);
    world.insert_resource(scenario(ScenarioWorldType::Generated(
        GeneratedWorldConfig {
            loot_table: None,
            seed: Some(FIXED_SEED),
            bounds: None,
            extent: one.clone(),
            interface: InterfaceFeatureType::ALL.to_vec(),
        },
    )));
    sync(&mut world);

    assert!(world.is_resource_changed::<WorldConfig<NovaLayeredWorld>>());
    assert_eq!(
        armed(&world).map(|config| config.generator.extent()),
        Some(&one)
    );
    world.clear_trackers();
    sync(&mut world);
    assert!(!world.is_resource_changed::<WorldConfig<NovaLayeredWorld>>());
}

#[test]
fn an_open_world_scenario_with_one_player_arms_the_world_around_it() {
    let mut world = world(session_world());
    let player = world.spawn(PlayerSpaceshipMarker).id();

    sync(&mut world);

    assert_eq!(armed(&world), Some(&session_config()));
    assert!(world.entity(player).contains::<WorldObserver>());
}

/// `nova_world` clears every sector when the config changes, so a frame that
/// re-inserted an identical config would tear the world down every frame.
#[test]
fn an_armed_world_is_not_rewritten_by_the_next_sync() {
    let mut world = world(session_world());
    world.spawn(PlayerSpaceshipMarker);
    sync(&mut world);
    world.clear_trackers();

    sync(&mut world);

    assert!(!world.is_resource_changed::<WorldConfig<NovaLayeredWorld>>());
}

/// The merge runs again whenever the mod set or a bundle load changes. The
/// same effective catalog merged again is the same world.
#[test]
fn a_remerged_identical_catalog_does_not_rewrite_the_armed_world() {
    let mut world = world(session_world());
    world.spawn(PlayerSpaceshipMarker);
    sync(&mut world);
    world.clear_trackers();

    world.insert_resource(loaded());
    sync(&mut world);

    assert!(!world.is_resource_changed::<WorldConfig<NovaLayeredWorld>>());
}

/// A new config would retire every sector and regenerate the world from
/// content it was not armed over, so the refusal comes before any write.
#[test]
fn a_changed_catalog_under_an_armed_world_is_refused() {
    let mut world = world(session_world());
    world.spawn(PlayerSpaceshipMarker);
    sync(&mut world);
    world.clear_trackers();

    world.insert_resource(loaded_with(2));
    let refused = std::panic::catch_unwind(AssertUnwindSafe(|| sync(&mut world)))
        .expect_err("a changed catalog under an armed world must be refused");

    let message = refused
        .downcast_ref::<String>()
        .expect("the refusal is a formatted message");
    assert!(
        message.contains("loaded content changed under an armed open world"),
        "{message}"
    );
    assert_eq!(armed(&world), Some(&session_config()));
    assert!(!world.is_resource_changed::<WorldConfig<NovaLayeredWorld>>());
}

#[test]
#[should_panic(expected = "no LoadedSectionPacks")]
fn an_open_world_with_no_loaded_catalog_is_refused() {
    let mut world = world(session_world());
    world.remove_resource::<LoadedSectionPacks>();
    world.spawn(PlayerSpaceshipMarker);

    sync(&mut world);
}

#[test]
#[should_panic(expected = "does not arm the open world")]
fn an_open_world_whose_ship_parts_do_not_build_is_refused() {
    let mut world = world(session_world());
    world.insert_resource(LoadedSectionPacks {
        packs: Vec::new(),
        digest: ContentCatalogDigest(1),
    });
    world.spawn(PlayerSpaceshipMarker);

    sync(&mut world);
}

#[test]
#[should_panic(
    expected = "palette 'palette_0' dresses scavenger ships in style 'scavenger_0', and no loaded \
                content authors it"
)]
fn an_open_world_missing_a_palette_role_style_is_refused() {
    let mut world = world(session_world());
    world
        .resource_mut::<GameStyles>()
        .retain(|style| style.id != "scavenger_0");
    world.spawn(PlayerSpaceshipMarker);

    sync(&mut world);
}

/// A fixed-seed scenario is its own seed source: the picker may launch it
/// with no New Game session, and it streams the world it names, not the
/// session's.
#[test]
fn a_fixed_seed_scenario_arms_with_its_own_seed_and_no_session() {
    let mut world = world(fixed_world());
    world.remove_resource::<OpenWorldSession>();
    world.spawn(PlayerSpaceshipMarker);

    sync(&mut world);

    assert_eq!(
        armed(&world),
        Some(&WorldConfig {
            seed: FIXED_SEED,
            ..session_config()
        })
    );
}

#[test]
fn a_void_scenario_or_none_disarms_the_world() {
    let void_backdrop = CurrentScenario(Some(ScenarioConfig {
        role: ScenarioRole::Backdrop,
        ..ScenarioConfig::new(
            "under_test",
            "Under Test",
            "sky.png".into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
    for current in [
        void_backdrop,
        scenario(ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD)),
        CurrentScenario(None),
    ] {
        let mut world = world(session_world());
        world.spawn(PlayerSpaceshipMarker);
        sync(&mut world);
        world.insert_resource(current.clone());

        sync(&mut world);

        assert!(
            armed(&world).is_none(),
            "{:?} left the world armed",
            current.0.map(|s| (s.role, s.world))
        );
    }
}

/// A player ship that is still spawning, or already destroyed, leaves no
/// observer: the world stands down instead of tripping `nova_world`'s
/// one-observer rule.
#[test]
fn an_open_world_with_no_player_ship_disarms_the_world() {
    let mut world = world(session_world());
    let player = world.spawn(PlayerSpaceshipMarker).id();
    sync(&mut world);
    world.despawn(player);

    sync(&mut world);

    assert!(armed(&world).is_none());
}

#[test]
#[should_panic(expected = "no OpenWorldSession")]
fn a_session_seeded_scenario_with_no_session_is_refused() {
    let mut world = World::new();
    world.insert_resource(scenario(session_world()));
    world.spawn(PlayerSpaceshipMarker);

    sync(&mut world);
}

#[test]
#[should_panic(expected = "holds 2 player ships")]
fn an_open_world_with_two_player_ships_is_refused() {
    let mut world = world(session_world());
    world.spawn(PlayerSpaceshipMarker);
    world.spawn(PlayerSpaceshipMarker);

    sync(&mut world);
}
