//! Generated stations from the real base catalog: the snapshot the content
//! lint checks, laid out by the world's own `generate_station` and stocked by
//! its `generated_station`, pass the station lint at every advancement, stock
//! the ammunition of every weapon their civilization knows and one recipe of
//! every part they build.

use std::collections::{BTreeMap, BTreeSet};

use bevy::math::{Quat, Vec3};
use nova_authoring::{
    generation::{
        build_consumables, build_items, build_palettes, build_section_catalog, build_styles,
    },
    lint_walk::repo_ship_part_packs,
};
use nova_events::prelude::{Meters, Meters3};
use nova_gameplay::prelude::{
    CivilizationId, GameConsumables, GameItems, ItemCategoryType, ItemRoleType, StanceType,
};
use nova_scenario::prelude::{
    lint_station_design, resolve_ship_design, GameShipDesigns, KnownSections, LintSeverity,
    ShipDesign, ShipDesignSource, StationHullOffer,
};
use nova_ship::prelude::{
    box_corners, design_envelope, sale_spots, section_swap_family, DesignPort, DesignSection,
    GameSections, GameStyles, PlacedSectionCollider, BASIC_CONTROLLER_SECTION_ID,
    DOCKING_PORT_SECTION_ID, RAILGUN_LANCE_SECTION_ID, TORPEDO_SECTION_ID,
};
use nova_world::prelude::SECTOR_SHIP_CLEARANCE_MAX;
use nova_world_base::prelude::{
    generate_station, generated_station, station_ceiling, station_hulls, station_visitor,
    station_worker_distance, Civilization, CivilizationStatusType, ShipLayoutFailure,
    ShipPartSnapshot, StationArchetypeType, StationLayoutRequest,
};

/// The civilizations every sweep builds for. The first knew no structural
/// cube hull at advancement 0.5 before `known` guaranteed one, so its ring
/// failed with "no eligible station hull part".
const CIVILIZATIONS: [CivilizationId; 3] = [
    CivilizationId {
        world_seed: 11,
        node: [2, 0, -1],
    },
    CivilizationId {
        world_seed: 3,
        node: [0, 0, 0],
    },
    CivilizationId {
        world_seed: 20_260_922,
        node: [1, -1, 0],
    },
];

/// Every archetype at every quarter of advancement, over eight seeds and
/// three civilizations, lays out from the base parts inside its ceiling and
/// passes the station lint with no error.
#[test]
fn every_base_station_passes_the_station_lint_at_every_advancement() {
    let parts = ShipPartSnapshot::build(&repo_ship_part_packs(&["base"]), &build_palettes())
        .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    let catalog = build_section_catalog();
    let sections = KnownSections::from_configs(catalog.iter());
    let items = GameItems::new(build_items());
    let styles = GameStyles::new(build_styles(), build_palettes());
    for id in CIVILIZATIONS {
        for archetype in StationArchetypeType::ALL {
            for advancement in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let civilization = Civilization {
                    id,
                    centroid: Meters3::ZERO,
                    status: CivilizationStatusType::Living,
                    advancement,
                    role_preference: [1.0; 4],
                    stance: StanceType::Neutral,
                    lawful: false,
                };
                for seed in 0..8 {
                    let context =
                        format!("{id}, {archetype}, advancement {advancement}, seed {seed}");
                    let request = StationLayoutRequest {
                        seed,
                        civilization: id,
                        archetype,
                        advancement,
                    };
                    let layout = generate_station(&parts, request)
                        .unwrap_or_else(|failure| panic!("{context}: {failure}"));
                    assert!(
                        layout.clearance.0 <= station_ceiling(advancement).0,
                        "{context}: {:?}",
                        layout.clearance
                    );
                    let design = generated_station(
                        &parts,
                        &items,
                        &GameConsumables::new(build_consumables()),
                        &layout,
                        &civilization,
                    )
                    .unwrap_or_else(|constraint| panic!("{context}: {constraint}"));
                    let errors: Vec<String> = lint_station_design(
                        &context,
                        &design,
                        &sections,
                        &items,
                        &styles,
                        "generated",
                    )
                    .into_iter()
                    .filter(|issue| issue.severity == LintSeverity::Error)
                    .map(|issue| issue.message)
                    .collect();
                    assert!(errors.is_empty(), "{context}: {errors:#?}");
                }
            }
        }
    }
}

/// Every seeded station of every archetype, at every quarter of advancement
/// and for three civilizations, stocks at least one unit of each item its
/// civilization's known reloading weapons draw, no other ammunition, and no
/// more than its hull holds; between them they stock every kind, the rare
/// torpedo too.
#[test]
fn a_seeded_station_stocks_its_known_weapons_ammunition_within_its_hold() {
    let parts = ShipPartSnapshot::build(&repo_ship_part_packs(&["base"]), &build_palettes())
        .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    let sections = GameSections(build_section_catalog());
    let items = GameItems::new(build_items());
    let mut stocked = BTreeSet::new();
    for id in CIVILIZATIONS {
        for archetype in StationArchetypeType::ALL {
            for advancement in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let civilization = Civilization {
                    id,
                    centroid: Meters3::ZERO,
                    status: CivilizationStatusType::Living,
                    advancement,
                    role_preference: [1.0; 4],
                    stance: StanceType::Neutral,
                    lawful: false,
                };
                let known: BTreeSet<ItemRoleType> = parts
                    .known(id, advancement)
                    .into_iter()
                    .filter_map(|part| part.config.kind.reload_item())
                    .collect();
                for seed in 0..2 {
                    let context =
                        format!("{id}, {archetype}, advancement {advancement}, seed {seed}");
                    let request = StationLayoutRequest {
                        seed,
                        civilization: id,
                        archetype,
                        advancement,
                    };
                    let layout = generate_station(&parts, request)
                        .unwrap_or_else(|failure| panic!("{context}: {failure}"));
                    let design = generated_station(
                        &parts,
                        &items,
                        &GameConsumables::new(build_consumables()),
                        &layout,
                        &civilization,
                    )
                    .unwrap_or_else(|constraint| panic!("{context}: {constraint}"));
                    for ammunition in &known {
                        assert!(
                            design
                                .stock
                                .stacks()
                                .any(|(item, count)| item.as_str() == ammunition.id() && count > 0),
                            "{context}: no {ammunition:?} for a known weapon"
                        );
                    }
                    for (item, _) in design.stock.stacks() {
                        if let Some(ammunition) = ItemRoleType::ALL.into_iter().find(|role| {
                            role.id() == item.as_str() && role.category() == ItemCategoryType::Ammo
                        }) {
                            assert!(
                                known.contains(&ammunition),
                                "{context}: stocks {ammunition:?}, its weapons reload {known:?}"
                            );
                            stocked.insert(ammunition);
                        }
                    }
                    let (resolved, _) = resolve_ship_design(
                        &ShipDesignSource::Inline(design.hull.clone()),
                        &GameShipDesigns::default(),
                        &sections,
                    );
                    assert!(
                        design.stock.mass_g(&items) <= u64::from(resolved.cargo_capacity_g()),
                        "{context}: the stock overfills the hold"
                    );
                }
            }
        }
    }
    assert_eq!(
        stocked,
        BTreeSet::from([
            ItemRoleType::PdcRound,
            ItemRoleType::RailSlug,
            ItemRoleType::Torpedo,
        ]),
        "the stations between them stock every kind"
    );
}

/// Every seeded station of every archetype, at every quarter of advancement
/// and for three civilizations, stocks at least the most any one recipe of a
/// part it builds asks of each item, inside its hold: a ring-0 station whose
/// kit share rounds a turret body to nothing still sells the one a kinetic
/// PDC needs.
#[test]
fn every_base_station_stocks_one_recipe_of_every_part_it_builds() {
    let parts = ShipPartSnapshot::build(&repo_ship_part_packs(&["base"]), &build_palettes())
        .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    let sections = GameSections(build_section_catalog());
    let items = GameItems::new(build_items());
    for id in CIVILIZATIONS {
        for archetype in StationArchetypeType::ALL {
            for advancement in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let civilization = Civilization {
                    id,
                    centroid: Meters3::ZERO,
                    status: CivilizationStatusType::Living,
                    advancement,
                    role_preference: [1.0; 4],
                    stance: StanceType::Neutral,
                    lawful: false,
                };
                for seed in 0..8 {
                    let context =
                        format!("{id}, {archetype}, advancement {advancement}, seed {seed}");
                    let request = StationLayoutRequest {
                        seed,
                        civilization: id,
                        archetype,
                        advancement,
                    };
                    let layout = generate_station(&parts, request)
                        .unwrap_or_else(|failure| panic!("{context}: {failure}"));
                    let design = generated_station(
                        &parts,
                        &items,
                        &GameConsumables::new(build_consumables()),
                        &layout,
                        &civilization,
                    )
                    .unwrap_or_else(|constraint| panic!("{context}: {constraint}"));
                    let stock: BTreeMap<&str, u32> = design
                        .stock
                        .stacks()
                        .map(|(item, count)| (item.as_str(), count))
                        .collect();
                    for built in &design.builds {
                        let recipe = &sections
                            .get_section(built)
                            .unwrap_or_else(|| panic!("{context}: builds unknown '{built}'"))
                            .base
                            .build;
                        for (item, count) in &recipe.parts {
                            assert!(
                                stock
                                    .get(item.as_str())
                                    .is_some_and(|stocked| stocked >= count),
                                "{context}: '{built}' asks {count} {item}, stocked {stock:?}"
                            );
                        }
                    }
                    let (resolved, _) = resolve_ship_design(
                        &ShipDesignSource::Inline(design.hull.clone()),
                        &GameShipDesigns::default(),
                        &sections,
                    );
                    assert!(
                        design.stock.mass_g(&items) <= u64::from(resolved.cargo_capacity_g()),
                        "{context}: the stock overfills the hold"
                    );
                }
            }
        }
    }
}

/// A generated station builds exactly what its civilization knows, never
/// what its stock could pay for: a ring-0 station lists no railgun lance,
/// whose recipe shares its panels and spars with parts it does build, and a
/// civilization at advancement 0.5 that knows the lance lists it.
#[test]
fn a_generated_station_builds_what_its_civilization_knows_and_no_more() {
    let parts = ShipPartSnapshot::build(&repo_ship_part_packs(&["base"]), &build_palettes())
        .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    let items = GameItems::new(build_items());
    let station = |id: CivilizationId, advancement: f32| {
        let civilization = Civilization {
            id,
            centroid: Meters3::ZERO,
            status: CivilizationStatusType::Living,
            advancement,
            role_preference: [1.0; 4],
            stance: StanceType::Neutral,
            lawful: false,
        };
        let request = StationLayoutRequest {
            seed: 1,
            civilization: id,
            archetype: StationArchetypeType::Ring,
            advancement,
        };
        let layout = generate_station(&parts, request)
            .unwrap_or_else(|failure| panic!("{id} at {advancement}: {failure}"));
        generated_station(
            &parts,
            &items,
            &GameConsumables::new(build_consumables()),
            &layout,
            &civilization,
        )
        .unwrap_or_else(|constraint| panic!("{id} at {advancement}: {constraint}"))
    };

    let ring0 = station(CIVILIZATIONS[0], 0.0);
    let known: BTreeSet<&str> = parts
        .known(CIVILIZATIONS[0], 0.0)
        .into_iter()
        .map(|part| part.id())
        .collect();
    let built: BTreeSet<&str> = ring0.builds.iter().map(String::as_str).collect();
    assert_eq!(
        built, known,
        "a ring-0 station builds what its civilization knows"
    );
    assert_eq!(
        ring0.builds.len(),
        built.len(),
        "each id once: {:?}",
        ring0.builds
    );
    assert!(
        !built.contains(RAILGUN_LANCE_SECTION_ID),
        "a ring-0 station does not build the railgun lance: {built:?}"
    );

    let advanced = CIVILIZATIONS
        .into_iter()
        .find(|id| {
            parts
                .known(*id, 0.5)
                .iter()
                .any(|part| part.id() == RAILGUN_LANCE_SECTION_ID)
        })
        .expect("a sweep civilization knows the railgun lance at advancement 0.5");
    let advanced_station = station(advanced, 0.5);
    let built: BTreeSet<&str> = advanced_station.builds.iter().map(String::as_str).collect();
    assert!(
        built.contains(RAILGUN_LANCE_SECTION_ID),
        "{advanced} at 0.5 builds the railgun lance it knows: {built:?}"
    );
}

/// The second tier of every kind that had one variant, and the Dart bay over
/// the Serpent bay, as `(base, variant)`. Each variant shares its base's kind
/// and collider footprint, so the catalogue offers it as a swap, and
/// generated stations of a civilization that knows one build it. A station
/// builds every part its civilization knows, mounted or not, so the builds
/// census below can land any variant but the heavy lance, which opens past
/// 0.5.
const SECOND_TIER: [(&str, &str); 6] = [
    ("cargo_intake_section", "wide_intake_section"),
    ("mining_beam_section", "long_mining_beam_section"),
    (BASIC_CONTROLLER_SECTION_ID, "armoured_controller_section"),
    (DOCKING_PORT_SECTION_ID, "wide_docking_port_section"),
    (RAILGUN_LANCE_SECTION_ID, "heavy_railgun_section"),
    (TORPEDO_SECTION_ID, "dart_torpedo_section"),
];

/// Every second-tier variant swaps for its base, and over the eight census
/// civilizations at advancement 0.5 some generated station builds one: a
/// known draw at 50 % per civilization lands a station that upgrades a
/// section the player already flies.
#[test]
fn generated_stations_build_second_tier_sections_that_swap_for_their_base() {
    let parts = ShipPartSnapshot::build(&repo_ship_part_packs(&["base"]), &build_palettes())
        .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    let catalog = build_section_catalog();
    let items = GameItems::new(build_items());
    for (base, variant) in SECOND_TIER {
        let section = |id: &str| {
            catalog
                .iter()
                .find(|section| section.base.id == id)
                .unwrap_or_else(|| panic!("the catalog ships '{id}'"))
        };
        assert_eq!(
            section_swap_family(section(base), section(variant)),
            Ok(()),
            "'{variant}' swaps for '{base}'"
        );
    }

    let mut built = BTreeSet::new();
    for node in 0..8 {
        let id = CivilizationId {
            world_seed: 5,
            node: [node, 0, 0],
        };
        let civilization = Civilization {
            id,
            centroid: Meters3::ZERO,
            status: CivilizationStatusType::Living,
            advancement: 0.5,
            role_preference: [1.0; 4],
            stance: StanceType::Neutral,
            lawful: false,
        };
        let request = StationLayoutRequest {
            seed: 0,
            civilization: id,
            archetype: StationArchetypeType::Ring,
            advancement: 0.5,
        };
        let layout = generate_station(&parts, request)
            .unwrap_or_else(|failure| panic!("{id} at 0.5: {failure}"));
        let design = generated_station(
            &parts,
            &items,
            &GameConsumables::new(build_consumables()),
            &layout,
            &civilization,
        )
        .unwrap_or_else(|constraint| panic!("{id} at 0.5: {constraint}"));
        for (_, variant) in SECOND_TIER {
            if design.builds.iter().any(|built| built == variant) {
                built.insert(variant);
            }
        }
    }
    assert!(
        !built.is_empty(),
        "no census civilization's station at 0.5 builds a second-tier section"
    );
}

/// The station layout sweep: every archetype for twelve civilizations at
/// the ring-1 advancements and every band past them, over sixteen seeds,
/// lays out from the base parts with its `4 + floor(6a)` ports and a kept
/// port among them, every port holding a ship at once (the largest visitor
/// of its band, [`station_visitor`], docked at any port never blocks another
/// port's DOCK corridor), every port's DOCK corridor for that visitor clear
/// of the station's own hull and skin, and a sale spot ([`sale_spots`]) for
/// each of its `2 + floor(6a)` hulls for sale, from one catalogue per
/// civilization and band ([`sale_hull_envelopes`]). Prints the failures, the
/// redraws (layouts that needed more than one attempt) and the blocked port
/// pairs per archetype, the hulls for sale placed per band against that
/// count with the furthest spot, and the largest station per band. Heavy;
/// run it by name when the port, turret or sale rule changes.
#[test]
#[ignore = "heavy: about 7,000 station layouts"]
fn every_base_station_lays_out_its_ports_over_a_wide_sweep() {
    let parts = ShipPartSnapshot::build(&repo_ship_part_packs(&["base"]), &build_palettes())
        .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    let advancements = [
        0.0, 0.05, 0.1, 0.15, 0.2, 0.25, 0.34, 0.5, 0.67, 0.75, 0.84, 1.0,
    ];
    let civilizations: Vec<CivilizationId> = [3, 11, 20_260_922, 7]
        .into_iter()
        .flat_map(|world_seed| {
            [[0, 0, 0], [2, 0, -1], [1, -1, 0]].map(|node| CivilizationId { world_seed, node })
        })
        .collect();
    let game_designs = GameShipDesigns::default();
    let game_sections = GameSections(build_section_catalog());
    let mut failures = Vec::new();
    // Per archetype and advancement in thousandths: layouts, failed
    // requests, redrawn layouts, draws, ordered port pairs and the pairs
    // blocked (a visitor at the second port in the first's corridor).
    let mut tally: BTreeMap<(StationArchetypeType, u32), (u32, u32, u32, u32, u32, u32)> =
        BTreeMap::new();
    // Per advancement in thousandths: hulls for sale wanted, placed, and the
    // furthest spot from the station root, engine units.
    let mut sales: BTreeMap<u32, (usize, usize, f32)> = BTreeMap::new();
    // Per advancement in thousandths: the largest clearance radius, meters.
    let mut sizes: BTreeMap<u32, f32> = BTreeMap::new();
    // Each hull for sale is the ship generator's, the heavy part of the
    // sweep: one catalogue per civilization and advancement serves every
    // archetype and seed of that band.
    let mut sale_hulls: BTreeMap<(CivilizationId, u32), Option<Vec<Vec<PlacedSectionCollider>>>> =
        BTreeMap::new();
    for &id in &civilizations {
        for archetype in StationArchetypeType::ALL {
            for advancement in advancements {
                for seed in 0..16 {
                    let request = StationLayoutRequest {
                        seed,
                        civilization: id,
                        archetype,
                        advancement,
                    };
                    let entry = tally
                        .entry((archetype, (advancement * 1000.0).round() as u32))
                        .or_default();
                    entry.0 += 1;
                    match generate_station(&parts, request) {
                        Ok(layout) => {
                            assert_eq!(
                                layout.ports,
                                4 + (6.0 * advancement).floor() as usize,
                                "{id}, {archetype}, advancement {advancement}, seed {seed}"
                            );
                            let sections = design_sections(&parts, &layout.design);
                            let ports = DesignPort::all(&sections);
                            assert!(
                                ports
                                    .iter()
                                    .any(|port| sections[port.index].id == layout.kept_port),
                                "{id}, {archetype}, {advancement}, {seed}: no kept port"
                            );
                            let visitor = station_visitor(advancement);
                            let envelope =
                                design_envelope(&sections, true, (Vec3::ZERO, Quat::IDENTITY));
                            for berth in &ports {
                                let other = &sections[berth.index].id;
                                assert!(
                                    !berth.meets_own_hull(&visitor, &envelope),
                                    "{id}, {archetype}, advancement {advancement}, seed {seed}: \
                                     the DOCK corridor of '{other}' meets the station"
                                );
                            }
                            for port in &ports {
                                for berth in &ports {
                                    if port.index == berth.index {
                                        continue;
                                    }
                                    entry.4 += 1;
                                    if port.blocked_by(berth, &visitor) {
                                        entry.5 += 1;
                                        failures.push(format!(
                                            "{id}, {archetype}, advancement {advancement}, seed \
                                             {seed}: a visitor at '{}' blocks '{}'",
                                            sections[berth.index].id, sections[port.index].id
                                        ));
                                    }
                                }
                            }
                            entry.2 += u32::from(layout.attempt > 0);
                            entry.3 += layout.attempt + 1;
                            let size = sizes
                                .entry((advancement * 1000.0).round() as u32)
                                .or_default();
                            *size = size.max(layout.clearance.0);
                            let band = sales
                                .entry((advancement * 1000.0).round() as u32)
                                .or_default();
                            let wanted = 2 + (6.0 * advancement).floor() as usize;
                            band.0 += wanted;
                            let station = format!("{id}_{archetype}_{seed}");
                            let Some(hulls) = sale_hulls
                                .entry((id, (advancement * 1000.0).round() as u32))
                                .or_insert_with(|| {
                                    sale_hull_envelopes(
                                        &parts,
                                        id,
                                        advancement,
                                        layout.ports,
                                        &game_designs,
                                        &game_sections,
                                    )
                                    .map_err(|failure| {
                                        failures.push(format!("{station}: hulls: {failure}"));
                                    })
                                    .ok()
                                })
                                .as_ref()
                            else {
                                continue;
                            };
                            assert_eq!(hulls.len(), wanted, "{station}: the sale count");
                            match sale_spots(
                                &sections,
                                layout.design.presentation.skin,
                                &visitor,
                                hulls,
                            ) {
                                Ok(spots) => {
                                    band.1 += spots.len();
                                    band.2 = spots
                                        .iter()
                                        .map(|spot| spot.length())
                                        .fold(band.2, f32::max);
                                }
                                Err(failure) => {
                                    failures.push(format!("{station}: sale spots: {failure}"));
                                }
                            }
                        }
                        Err(failure) => {
                            entry.1 += 1;
                            entry.2 += 1;
                            entry.3 += failure.attempts;
                            failures.push(failure.to_string());
                        }
                    }
                }
            }
        }
    }
    for ((archetype, advancement), (layouts, failed, redrawn, draws, pairs, blocked)) in &tally {
        println!(
            "sweep {archetype} a {:.2}: {layouts} layouts, {failed} failed, {redrawn} redrawn \
             ({:.1} %), {draws} draws, {blocked} of {pairs} port pairs blocked",
            f64::from(*advancement) / 1000.0,
            100.0 * f64::from(*redrawn) / f64::from(*layouts)
        );
    }
    for (advancement, (wanted, placed, furthest)) in &sales {
        println!(
            "sweep sales a {:.2}: {placed} of {wanted} hulls for sale placed, furthest spot {:.0} \
             m",
            f64::from(*advancement) / 1000.0,
            furthest * 10.0
        );
    }
    for (advancement, size) in &sizes {
        println!(
            "sweep size a {:.2}: largest clearance {size:.0} m",
            f64::from(*advancement) / 1000.0
        );
    }
    println!("sweep failures: {}", failures.len());
    assert!(failures.is_empty(), "{failures:#?}");
}

/// A station worker starts clear of its station and of every hull the
/// station holds for sale: the nearest a worker starts stands past the
/// farthest point of the station and of each hull for sale at its spot, as
/// the parked hulls stand them ([`sale_spots`] over the catalog-resolved
/// hulls), by the largest planned hull's clearance. The hulls for sale of an
/// advancement 1 station reach past 2.5 km.
#[test]
fn a_station_worker_starts_clear_of_the_station_and_its_hulls_for_sale() {
    let parts = ShipPartSnapshot::build(&repo_ship_part_packs(&["base"]), &build_palettes())
        .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    let game_designs = GameShipDesigns::default();
    let game_sections = GameSections(build_section_catalog());
    let items = GameItems::new(build_items());
    let consumables = GameConsumables::new(build_consumables());
    for id in CIVILIZATIONS {
        for advancement in [0.0_f32, 0.5, 1.0] {
            let ports = 4 + (6.0 * advancement).floor() as usize;
            let offers = sale_hull_offers(&parts, id, advancement, ports)
                .unwrap_or_else(|failure| panic!("{id}, {advancement}: hulls: {failure}"));
            let envelopes: Vec<Vec<PlacedSectionCollider>> = offers
                .iter()
                .map(|offer| hull_envelope(offer, &game_designs, &game_sections))
                .collect();
            for archetype in StationArchetypeType::ALL {
                let context = format!("{id}, {archetype}, advancement {advancement}");
                let layout = generate_station(
                    &parts,
                    StationLayoutRequest {
                        seed: 0,
                        civilization: id,
                        archetype,
                        advancement,
                    },
                )
                .unwrap_or_else(|failure| panic!("{context}: {failure}"));
                let sections = design_sections(&parts, &layout.design);
                let skin = layout.design.presentation.skin;
                let spots = sale_spots(&sections, skin, &station_visitor(advancement), &envelopes)
                    .unwrap_or_else(|failure| panic!("{context}: sale spots: {failure}"));
                let station = design_envelope(&sections, skin, (Vec3::ZERO, Quat::IDENTITY))
                    .into_iter()
                    .flat_map(box_corners)
                    .map(Vec3::length)
                    .fold(0.0, f32::max);
                let far = spots
                    .iter()
                    .zip(&envelopes)
                    .flat_map(|(spot, envelope)| {
                        envelope
                            .iter()
                            .flat_map(|boxed| box_corners(*boxed))
                            .map(move |corner| (*spot + corner).length())
                    })
                    .fold(station, f32::max);
                let far = Meters::from_engine(far);
                let station = generated_station(
                    &parts,
                    &items,
                    &consumables,
                    &layout,
                    &living(id, advancement),
                )
                .unwrap_or_else(|constraint| panic!("{context}: {constraint}"));
                let (nearest, _) =
                    station_worker_distance(&parts, &station, layout.clearance, &offers)
                        .unwrap_or_else(|failure| panic!("{context}: {failure}"));
                assert!(
                    nearest >= far + SECTOR_SHIP_CLEARANCE_MAX,
                    "{context}: a worker starts {} m out, but the station or a hull for \
                     sale reaches {} m and a worker's hull {} m",
                    nearest.get(),
                    far.get(),
                    SECTOR_SHIP_CLEARANCE_MAX.get()
                );
            }
        }
    }
}

/// The envelope of each hull for sale a station of `ports` sells for
/// civilization `id` at `advancement` ([`station_hulls`]), its root at the
/// origin.
fn sale_hull_envelopes(
    parts: &ShipPartSnapshot,
    id: CivilizationId,
    advancement: f32,
    ports: usize,
    game_designs: &GameShipDesigns,
    game_sections: &GameSections,
) -> Result<Vec<Vec<PlacedSectionCollider>>, ShipLayoutFailure> {
    Ok(sale_hull_offers(parts, id, advancement, ports)?
        .iter()
        .map(|offer| hull_envelope(offer, game_designs, game_sections))
        .collect())
}

/// Each hull for sale a station of `ports` sells for civilization `id` at
/// `advancement` ([`station_hulls`]).
fn sale_hull_offers(
    parts: &ShipPartSnapshot,
    id: CivilizationId,
    advancement: f32,
    ports: usize,
) -> Result<Vec<StationHullOffer>, ShipLayoutFailure> {
    station_hulls(
        parts,
        0,
        &format!("{id}_sweep"),
        &living(id, advancement),
        ports,
    )
}

/// The living, Neutral civilization `id` at `advancement`.
fn living(id: CivilizationId, advancement: f32) -> Civilization {
    Civilization {
        id,
        centroid: Meters3::ZERO,
        status: CivilizationStatusType::Living,
        advancement,
        role_preference: [1.0; 4],
        stance: StanceType::Neutral,
        lawful: false,
    }
}

/// The envelope of the hull for sale `offer` as the parked hulls resolve it
/// through the section catalog, its root at the origin.
fn hull_envelope(
    offer: &StationHullOffer,
    game_designs: &GameShipDesigns,
    game_sections: &GameSections,
) -> Vec<PlacedSectionCollider> {
    let (resolved, errors) = resolve_ship_design(
        &ShipDesignSource::Inline(offer.design.clone()),
        game_designs,
        game_sections,
    );
    assert!(errors.is_empty(), "{}: {errors:?}", offer.name);
    let hull: Vec<DesignSection> = resolved
        .sections
        .into_iter()
        .map(|section| DesignSection {
            id: section.id,
            position: section.position,
            rotation: section.rotation,
            config: section.config,
        })
        .collect();
    design_envelope(
        &hull,
        resolved.presentation.skin,
        (Vec3::ZERO, Quat::IDENTITY),
    )
}

/// The sections of a generated `design`, each standing as its snapshot part.
fn design_sections(parts: &ShipPartSnapshot, design: &ShipDesign) -> Vec<DesignSection> {
    design
        .sections
        .iter()
        .map(|section| DesignSection {
            id: section.id.clone(),
            position: section.position,
            rotation: section.rotation,
            config: parts
                .parts()
                .iter()
                .find(|part| part.id() == section.source.prototype_id())
                .expect("a layout section names a snapshot part")
                .config
                .clone(),
        })
        .collect()
}
