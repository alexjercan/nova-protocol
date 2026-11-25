//! The hulls a living generated station sells: a short catalogue laid out for
//! its civilization.
//!
//! PURE. Every draw comes from a stream keyed by the world seed and the
//! station's id, so a station sells the same hulls from every cell, in any
//! visit order, and a thawed or loaded station keeps the list it froze with.
//! The station sells one hull per docking port but [`STATION_PORT_SURPLUS`],
//! each waiting at a sale spot beside the station, every port left for
//! visitors and the player. Their roles
//! cycle, from a seeded start, through the roles the civilization's
//! advancement can build, and each is [`generate_ship`] at that advancement,
//! so the generator's size ceiling tiers the catalogue: a station near the
//! origin sells small hulls only.
//!
//! A station hires out no hull of its own: its escorts for hire are its
//! workers (`crate::station_fleet`).
//!
//! FAIL LOUD. A layout that fails fails the sector, as a planned hull's does.

use nova_gameplay::prelude::{Fnv32, SeedStream, ShipRoleType, ShipSizeType};
use nova_scenario::prelude::StationHullOffer;
use nova_ship::prelude::STATION_PORT_SURPLUS;

use crate::{
    civilizations::Civilization,
    ship_layout::{
        generate_ship, ShipLayout, ShipLayoutFailure, ShipLayoutRequest, ShipMiningType,
        ShipSpareDriveType,
    },
    ship_parts::ShipPartSnapshot,
};

/// The seed of one `aspect` of slot `slot` of the station `station`.
fn hull_key(seed: u32, station: &str, aspect: &[u8], slot: usize) -> u32 {
    Fnv32::new()
        .write(&seed.to_le_bytes())
        .write(b"station_hulls")
        .write(aspect)
        .write(station.as_bytes())
        .write(&(slot as u64).to_le_bytes())
        .finish()
}

/// One catalogue entry as laid out: its name, role and layout.
pub(crate) type StationHullLayout = (String, ShipRoleType, ShipLayout);

/// Lay out the catalogue of the living station `station` (its scenario id)
/// that `civilization` keeps, in the world of `seed`, `sales` hulls for
/// sale: each hull's name, role and layout, in list order.
///
/// # Errors
///
/// The first [`ShipLayoutFailure`] a hull's layout gives.
pub(crate) fn station_hull_layouts(
    parts: &ShipPartSnapshot,
    seed: u32,
    station: &str,
    civilization: &Civilization,
    sales: usize,
) -> Result<Vec<StationHullLayout>, ShipLayoutFailure> {
    let civilization_name = civilization.id.name();
    let layout = |aspect: &[u8], slot: usize, role: ShipRoleType| {
        generate_ship(
            parts,
            ShipLayoutRequest {
                seed: hull_key(seed, station, aspect, slot),
                civilization: civilization.id,
                role,
                advancement: civilization.advancement,
                size: ShipSizeType::Advancement,
                spare_drive: ShipSpareDriveType::Without,
                mining: ShipMiningType::Drawn,
            },
        )
    };
    // Civilian and industrial are always buildable, so the list is never
    // empty.
    let roles = parts.eligible_roles(civilization.id, civilization.advancement);
    let sales = seeded_roster(hull_key(seed, station, b"plan", 0), (sales, sales), &roles).map(
        |(slot, role)| {
            let mark = slot / roles.len() + 1;
            Ok((
                format!("{civilization_name} {} Mk {mark}", role.label()),
                role,
                layout(b"hull", slot, role)?,
            ))
        },
    );
    sales.collect()
}

/// The slots of a roster drawn from `key`: a count in `bounds` and a start in
/// `roles`, two draws whatever they decide, then the roles cycled from the
/// start. Empty when `roles` is.
fn seeded_roster(
    key: u32,
    (least, most): (usize, usize),
    roles: &[ShipRoleType],
) -> impl Iterator<Item = (usize, ShipRoleType)> + '_ {
    let mut stream = SeedStream::new(key);
    let count_draw = stream.unit();
    let start_draw = stream.unit();
    let count = if roles.is_empty() {
        0
    } else {
        (least + (count_draw * (most - least + 1) as f32) as usize).min(most)
    };
    let start = ((start_draw * roles.len() as f32) as usize).min(roles.len().saturating_sub(1));
    (0..count).map(move |slot| (slot, roles[(start + slot) % roles.len()]))
}

/// The catalogue [`station_hull_layouts`] lays out for a station of `ports`
/// docking ports, one hull for sale per port but [`STATION_PORT_SURPLUS`], as
/// the station carries it.
///
/// # Errors
///
/// The first [`ShipLayoutFailure`] a hull's layout gives.
///
/// # Panics
///
/// On fewer `ports` than [`STATION_PORT_SURPLUS`]: the station layout check
/// refuses such a station before it sells anything.
pub fn station_hulls(
    parts: &ShipPartSnapshot,
    seed: u32,
    station: &str,
    civilization: &Civilization,
    ports: usize,
) -> Result<Vec<StationHullOffer>, ShipLayoutFailure> {
    let sales = ports.checked_sub(STATION_PORT_SURPLUS).unwrap_or_else(|| {
        panic!("station_hulls: '{station}' has {ports} ports, fewer than its port surplus")
    });
    Ok(
        station_hull_layouts(parts, seed, station, civilization, sales)?
            .into_iter()
            .map(|(name, _, layout)| StationHullOffer {
                name,
                design: layout.design,
            })
            .collect(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        civilizations::{CivilizationStatusType, CIVILIZATION_LATTICE},
        ship_layout::{fixture::packs, ship_ceiling},
        CivilizationField,
    };

    /// The ports of a generated station at advancement 1/3.
    const PORTS: usize = 6;

    /// A station in the first ring around the origin sells only small hulls:
    /// every hull's clearance stays under the medium band's ceiling (the
    /// band `no_medium_hull_spawns_inside_the_second_ring` reads). The same
    /// seed and station give the same catalogue, one hull for sale per port
    /// but the port surplus.
    #[test]
    fn a_first_ring_station_sells_small_hulls_and_the_same_catalogue_for_a_seed() {
        let parts = ShipPartSnapshot::build(&packs(), &crate::ship_layout::fixture::palettes())
            .expect("the packs build");
        let medium = ship_ceiling(1.0 / 3.0);
        let mut stations = 0;
        for seed in 0..4 {
            let field = CivilizationField::new(seed);
            for x in -1..=1 {
                for y in -1..=1 {
                    for z in -1..=1 {
                        let civilization = field.civilization([x, y, z]);
                        if civilization.status != CivilizationStatusType::Living
                            || civilization.centroid.length().0 > CIVILIZATION_LATTICE.0
                        {
                            continue;
                        }
                        stations += 1;
                        let station = format!("ring_one_{x}_{y}_{z}_station");
                        let hulls = station_hull_layouts(
                            &parts,
                            seed,
                            &station,
                            &civilization,
                            PORTS - STATION_PORT_SURPLUS,
                        )
                        .unwrap_or_else(|failure| panic!("seed {seed}: {failure}"));
                        assert_eq!(
                            hulls.len(),
                            PORTS - STATION_PORT_SURPLUS,
                            "seed {seed}: {} hulls for sale",
                            hulls.len()
                        );
                        for (name, _, layout) in &hulls {
                            assert!(
                                layout.clearance < medium,
                                "seed {seed}: '{name}' at advancement {:.3} reaches {:?}, past \
                                 the medium band's {medium:?}",
                                civilization.advancement,
                                layout.clearance
                            );
                        }
                        let again = station_hulls(&parts, seed, &station, &civilization, PORTS)
                            .expect("the catalogue lays out again");
                        assert_eq!(
                            format!("{again:?}"),
                            format!(
                                "{:?}",
                                station_hulls(&parts, seed, &station, &civilization, PORTS)
                                    .expect("the catalogue lays out")
                            ),
                            "seed {seed}: the catalogue of '{station}' moved"
                        );
                        assert_eq!(
                            again
                                .iter()
                                .map(|offer| offer.name.as_str())
                                .collect::<Vec<_>>(),
                            hulls
                                .iter()
                                .map(|(name, _, _)| name.as_str())
                                .collect::<Vec<_>>()
                        );
                    }
                }
            }
        }
        assert!(
            stations >= 4,
            "the sweep saw {stations} first-ring stations"
        );
    }
}
