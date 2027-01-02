//! Sparse loose cargo near objects a pilot can already fly to.

use bevy_rand::prelude::WyRand;
use nova_events::prelude::{Meters, Meters3, MetersPerSecond3, SectorCoord};
use nova_gameplay::prelude::{
    unit_sphere_point, AssetRef, CargoDesign, GameItems, SeedStream, WorkerRunType,
};
use nova_scenario::prelude::{ASTEROID_GEOMETRIC_FACTOR_MAX, MINED_CANISTER_MESH};
use nova_world::prelude::*;
use rand::SeedableRng;

/// Only one cell in each two-by-two-by-two block may place a canister.
/// In the five-cell-wide active window this plans at most 27 fresh canisters.
fn is_loot_cell(input: SectorGenerationInput) -> bool {
    let SectorCoord { x, y, z } = input.coord;
    let group = SectorGenerationInput {
        coord: SectorCoord::new(x.div_euclid(2), y.div_euclid(2), z.div_euclid(2)),
        ..input
    };
    let slot = (x.rem_euclid(2) + 2 * y.rem_euclid(2) + 4 * z.rem_euclid(2)) as u32;
    group.stream("cargo loot density").next_u32() >> 29 == slot
}

struct Site {
    stem: &'static str,
    position: Meters3,
    clearance: Meters,
    velocity: MetersPerSecond3,
}

/// Roll a single loose cargo canister at a safe position for a fresh cell.
pub(crate) fn plan_canister(
    input: SectorGenerationInput,
    manifest: &SectorManifest,
    items: &GameItems,
    table: &CargoDesign,
) -> Option<SectorCanister> {
    if !is_loot_cell(input) {
        return None;
    }

    let rock_clearance = |rock: &SectorAsteroid| rock.config.radius * ASTEROID_GEOMETRIC_FACTOR_MAX;
    let mut draw = input.stream("cargo loot placement");

    let wreck = pick(
        manifest
            .ships
            .iter()
            .filter(|ship| ship.condition == SectorShipConditionType::Derelict),
        &mut draw,
    )
    .map(|ship| Site {
        stem: "loot_wreck",
        position: ship.position,
        clearance: ship.clearance,
        velocity: ship.spawn.initial_velocity,
    });
    let field = pick(
        manifest
            .asteroids
            .iter()
            .filter(|_| manifest.asteroids.len() > 1),
        &mut draw,
    )
    .map(|rock| Site {
        stem: "loot_field",
        position: rock.position,
        clearance: rock_clearance(rock),
        velocity: rock.config.initial_velocity,
    });
    let route = pick(
        manifest.ships.iter().filter_map(|ship| {
            let assignment = ship.assignment.as_ref()?;
            if !matches!(assignment.run, WorkerRunType::Trade) {
                return None;
            }
            manifest
                .stations
                .iter()
                .find(|station| station.id == assignment.station)
                .map(|station| (station, ship))
        }),
        &mut draw,
    )
    .map(|(station, ship)| Site {
        stem: "loot_route",
        position: (station.position + ship.position) * 0.5,
        clearance: Meters::ZERO,
        velocity: station.spawn.initial_velocity,
    });

    let edge = input.geometry.sector_edge;
    let center = input.coord.centre(edge);
    let is_clear = |position: Meters3| {
        let clears = |other, clearance| {
            bodies_clear(
                position,
                SECTOR_CANISTER_CLEARANCE,
                other,
                clearance,
                Meters(25.0),
            )
        };
        SectorCoord::containing(position, edge) == input.coord
            && (position.get() - center.get()).abs().max_element() + SECTOR_CANISTER_CLEARANCE.get()
                <= edge.get() * 0.5
            && manifest
                .asteroids
                .iter()
                .all(|rock| clears(rock.position, rock_clearance(rock)))
            && manifest
                .planets
                .iter()
                .all(|planet| clears(planet.position, planet.config.body_radius()))
            && manifest
                .ships
                .iter()
                .all(|ship| clears(ship.position, ship.clearance))
            && manifest
                .stations
                .iter()
                .all(|station| clears(station.position, station.clearance))
    };

    let mut sites: Vec<_> = [wreck, field, route].into_iter().flatten().collect();
    if sites.is_empty() {
        return None;
    }
    let start = (draw.next_u32() as usize) % sites.len();
    sites.rotate_left(start);
    for site in sites {
        // Keep clear of the anchor and traffic while staying close enough
        // to find against the hull or rock field.
        for _ in 0..8 {
            let offset = site.clearance.get() + 70.0 + 100.0 * draw.unit();
            let position = site.position + Meters3(unit_sphere_point(draw.next_u32()) * offset);
            if is_clear(position) {
                let mut rng = WyRand::seed_from_u64(u64::from(
                    input.stream("cargo loot contents").next_u32(),
                ));
                return Some(SectorCanister {
                    id: sector_id(input.coord, site.stem, 0),
                    position,
                    velocity: site.velocity,
                    contents: table.roll_canister_loot(items, &mut rng),
                    mesh: AssetRef::from(MINED_CANISTER_MESH),
                });
            }
        }
    }
    None
}

/// Pick a candidate from the sector's stable manifest order with one draw.
fn pick<I: Iterator + Clone>(mut candidates: I, draw: &mut SeedStream) -> Option<I::Item> {
    let count = candidates.clone().count();
    if count == 0 {
        return None;
    }
    candidates.nth((draw.next_u32() as usize) % count)
}

#[cfg(test)]
mod tests {
    use nova_world::WorldGeometry;

    use super::*;

    #[test]
    fn a_fresh_field_rolls_the_same_loot_at_a_clear_position() {
        let geometry = WorldGeometry {
            sector_edge: Meters(32_000.0),
        };
        let mut input = SectorGenerationInput {
            seed: 1729,
            coord: SectorCoord::ORIGIN,
            geometry,
        };
        input.coord = (0..8)
            .map(|slot| SectorCoord::new(slot & 1, (slot >> 1) & 1, (slot >> 2) & 1))
            .find(|&coord| is_loot_cell(SectorGenerationInput { coord, ..input }))
            .expect("one cell rolls loot");
        let center = input.coord.centre(geometry.sector_edge);
        let asteroids = (0..2)
            .map(|index| SectorAsteroid {
                id: sector_id(input.coord, "test_rock", index),
                position: center + Meters3::new(0.0, 1000.0 * index as f32, 0.0),
                config: nova_scenario::prelude::AsteroidConfig {
                    design: "base/rock".into(),
                    kind: "rock".into(),
                    radius: Meters(50.0),
                    initial_velocity: MetersPerSecond3::ZERO,
                    texture: nova_gameplay::prelude::AssetRef::Path("rock.png".into()),
                    destroy_sound: None,
                    lock_signature: None,
                    seed: Some(index as u32),
                },
            })
            .collect();
        let mut manifest = SectorManifest {
            coord: input.coord,
            cluster_types: Vec::new(),
            asteroids,
            planets: Vec::new(),
            ships: Vec::new(),
            stations: Vec::new(),
            canisters: Vec::new(),
            clouds: Vec::new(),
        };
        let table = CargoDesign {
            id: "test/loot".into(),
            items: vec![nova_gameplay::prelude::CargoItemEntry {
                item: "base/IronOre".into(),
                qty: (1, 4),
                weight: Some(1),
            }],
            credits: None,
            rolls: 1,
        };
        let items = nova_gameplay::test_support::test_items();
        let first = plan_canister(input, &manifest, &items, &table).expect("a field holds loot");
        let second =
            plan_canister(input, &manifest, &items, &table).expect("the same field holds loot");
        assert_eq!(first.id, second.id);
        assert_eq!(first.position, second.position);
        assert_eq!(first.contents, second.contents);
        manifest.canisters.push(first);
        let description = validate_manifest(input, manifest).expect("loot fits among the rocks");
        assert_eq!(description.canisters().len(), 1);
    }

    #[test]
    fn each_block_selects_one_loot_cell_even_across_negative_coordinates() {
        let geometry = WorldGeometry {
            sector_edge: Meters(32_000.0),
        };
        for origin in [-4, -2, 0, 2] {
            let mut selected = 0;
            for x in origin..origin + 2 {
                for y in origin..origin + 2 {
                    for z in origin..origin + 2 {
                        selected += usize::from(is_loot_cell(SectorGenerationInput {
                            seed: 1729,
                            coord: SectorCoord::new(x, y, z),
                            geometry,
                        }));
                    }
                }
            }
            assert_eq!(selected, 1, "block starting at {origin}");
        }
    }
}
