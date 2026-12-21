//! Generated stations from the real base catalog: the snapshot the content
//! lint checks, laid out by the world's own `generate_station` and stocked by
//! its `generated_station`, pass the station design and spawn lints at every
//! advancement, stock
//! the ammunition of every weapon their civilization knows and one recipe of
//! every part they build.

use std::collections::{BTreeMap, BTreeSet};

use bevy::math::{Quat, Vec3};
use nova_authoring::{
    generation::{
        build_item_nova, build_items, build_palettes, build_recipe_nova, build_recipes,
        build_repair_nova, build_section_catalog, build_section_nova, build_styles,
    },
    lint_walk::{repo_research_tree, repo_ship_part_packs},
};
use nova_events::prelude::{Meters3, MetersPerSecond3};
use nova_gameplay::prelude::{
    Allegiance, CivilizationId, GameItems, GameRecipes, ItemCategoryType, ItemUseRules,
    RelationType,
};
use nova_scenario::prelude::{
    lint_station_design, lint_station_spawn, resolve_ship_design, GameShipDesigns, KnownSections,
    LintSeverity, ShipDesign, ShipDesignSource, StationConfig, StationDesign, StationDesignSource,
};
use nova_ship::prelude::{
    design_envelope, DesignPort, DesignSection, GameSections, GameStyles, SectionFootprint,
};
use nova_world_base::prelude::{
    generate_station, generated_station, station_ceiling, station_visitor, Civilization,
    CivilizationStatusType, ShipPartSnapshot, StationArchetypeType, StationLayoutRequest,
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
/// passes the station design lint and, spawned as the world spawns it, the
/// station spawn lint (advancement, priced stock, hold) with no error.
fn item_uses() -> ItemUseRules {
    use nova_lang::{
        compile::{compile_world, ModPackage},
        parser::parse_nova,
    };
    compile_world(&[ModPackage {
        id: "base".into(),
        namespace: "base".into(),
        dependencies: vec![],
        external: vec![],
        // The refurbishment parts in the repairs file must each be made by
        // a recipe, and a section recipe must name a known section.
        files: [
            build_item_nova(),
            build_section_nova(),
            build_recipe_nova(),
            build_repair_nova(),
        ]
        .iter()
        .map(|text| parse_nova(text).expect("shipped repair inputs parse"))
        .collect(),
    }])
    .expect("shipped repair inputs compile")
    .world_rules
    .item_uses
}

#[test]
fn every_base_station_passes_the_station_lint_at_every_advancement() {
    let parts = ShipPartSnapshot::build(
        &repo_ship_part_packs(&["base"]),
        &build_palettes(),
        &repo_research_tree(&["base"]),
        &nova_gameplay::prelude::GameRecipes::new(nova_authoring::generation::build_recipes()),
    )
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
                    relation: RelationType::Neutral,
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
                    let station = generated_station(
                        &parts,
                        &items,
                        &item_uses(),
                        &GameRecipes::new(build_recipes()),
                        &layout,
                        &civilization,
                    )
                    .unwrap_or_else(|constraint| panic!("{context}: {constraint}"));
                    let spawn = StationConfig {
                        market: None,
                        design: StationDesignSource::Inline(station.design.clone()),
                        look: layout.look.clone(),
                        advancement: station.advancement,
                        inventory: station.inventory.clone(),
                        credits: station.credits,
                        allegiance: Allegiance::Neutral,
                        derelict: false,
                        initial_velocity: MetersPerSecond3::ZERO,
                    };
                    let style = spawn
                        .look
                        .style
                        .as_deref()
                        .expect("generated station style");
                    assert!(styles.get_style(style).is_some(), "{context}: {style}");
                    let errors: Vec<String> = lint_station_design(
                        &context,
                        &station.design,
                        &sections,
                        &items,
                        parts.research(),
                        "generated",
                    )
                    .into_iter()
                    .chain(lint_station_spawn(
                        &context,
                        &spawn,
                        Some(&station.design),
                        &sections,
                        &items,
                        "generated",
                    ))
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
    let parts = ShipPartSnapshot::build(
        &repo_ship_part_packs(&["base"]),
        &build_palettes(),
        &repo_research_tree(&["base"]),
        &nova_gameplay::prelude::GameRecipes::new(nova_authoring::generation::build_recipes()),
    )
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
                    relation: RelationType::Neutral,
                    lawful: false,
                };
                let known: BTreeSet<_> = parts
                    .known(advancement)
                    .into_iter()
                    .filter_map(|part| part.config.kind.stock_ammo().cloned())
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
                    let station = generated_station(
                        &parts,
                        &items,
                        &item_uses(),
                        &GameRecipes::new(build_recipes()),
                        &layout,
                        &civilization,
                    )
                    .unwrap_or_else(|constraint| panic!("{context}: {constraint}"));
                    for ammunition in &known {
                        assert!(
                            station
                                .inventory
                                .stacks()
                                .any(|(item, count)| item == ammunition && count > 0),
                            "{context}: no {ammunition:?} for a known weapon"
                        );
                    }
                    for (item, _) in station.inventory.stacks() {
                        if items.design(item).category == ItemCategoryType::Ammo {
                            let ammunition = item.as_str();
                            assert!(
                                known.contains(item),
                                "{context}: stocks {ammunition:?}, its weapons reload {known:?}"
                            );
                            stocked.insert(item.clone());
                        }
                    }
                    let (resolved, _) = resolve_ship_design(
                        &ShipDesignSource::Inline(station.design.hull.clone()),
                        &GameShipDesigns::default(),
                        &sections,
                    );
                    assert!(
                        station.inventory.mass_g(&items) <= u64::from(resolved.cargo_capacity_g()),
                        "{context}: the stock overfills the hold"
                    );
                }
            }
        }
    }
    assert_eq!(
        stocked,
        BTreeSet::from([
            "base/PdcRound".into(),
            "base/RailSlug".into(),
            "base/Torpedo".into()
        ]),
        "the stations between them stock every kind"
    );
}

/// Every seeded station of every archetype, at every quarter of advancement
/// and for three civilizations, stocks at least the most any one recipe of a
/// part it builds asks of each item, inside its hold: a ring-0 station whose
/// kit share rounds a composite to nothing still sells the one a kinetic
/// PDC needs.
#[test]
fn every_base_station_stocks_one_recipe_of_every_part_it_builds() {
    let parts = ShipPartSnapshot::build(
        &repo_ship_part_packs(&["base"]),
        &build_palettes(),
        &repo_research_tree(&["base"]),
        &nova_gameplay::prelude::GameRecipes::new(nova_authoring::generation::build_recipes()),
    )
    .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    let sections = GameSections(build_section_catalog());
    let items = GameItems::new(build_items());
    let recipes = GameRecipes::new(build_recipes());
    for id in CIVILIZATIONS {
        for archetype in StationArchetypeType::ALL {
            for advancement in [0.0, 0.25, 0.5, 0.75, 1.0] {
                let civilization = Civilization {
                    id,
                    centroid: Meters3::ZERO,
                    status: CivilizationStatusType::Living,
                    advancement,
                    role_preference: [1.0; 4],
                    relation: RelationType::Neutral,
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
                    let station = generated_station(
                        &parts,
                        &items,
                        &item_uses(),
                        &recipes,
                        &layout,
                        &civilization,
                    )
                    .unwrap_or_else(|constraint| panic!("{context}: {constraint}"));
                    let stock: BTreeMap<&str, u32> = station
                        .inventory
                        .stacks()
                        .map(|(item, count)| (item.as_str(), count))
                        .collect();
                    for built in &builds(&parts, &station.design) {
                        let recipe = recipes.section_recipe(built).unwrap_or_else(|| {
                            panic!("{context}: no assembly recipe for '{built}'")
                        });
                        for (item, count) in &recipe.inputs {
                            assert!(
                                stock
                                    .get(item.as_str())
                                    .is_some_and(|stocked| stocked >= count),
                                "{context}: '{built}' asks {count} {item}, stocked {stock:?}"
                            );
                        }
                    }
                    let (resolved, _) = resolve_ship_design(
                        &ShipDesignSource::Inline(station.design.hull.clone()),
                        &GameShipDesigns::default(),
                        &sections,
                    );
                    assert!(
                        station.inventory.mass_g(&items) <= u64::from(resolved.cargo_capacity_g()),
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
/// civilization at the advancement its research opens the lance lists it.
#[test]
fn a_generated_station_builds_what_its_civilization_knows_and_no_more() {
    let parts = ShipPartSnapshot::build(
        &repo_ship_part_packs(&["base"]),
        &build_palettes(),
        &repo_research_tree(&["base"]),
        &nova_gameplay::prelude::GameRecipes::new(nova_authoring::generation::build_recipes()),
    )
    .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    let items = GameItems::new(build_items());
    let station = |id: CivilizationId, advancement: f32| {
        let civilization = Civilization {
            id,
            centroid: Meters3::ZERO,
            status: CivilizationStatusType::Living,
            advancement,
            role_preference: [1.0; 4],
            relation: RelationType::Neutral,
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
            &item_uses(),
            &GameRecipes::new(build_recipes()),
            &layout,
            &civilization,
        )
        .unwrap_or_else(|constraint| panic!("{id} at {advancement}: {constraint}"))
    };

    let ring0 = station(CIVILIZATIONS[0], 0.0);
    let known: BTreeSet<&str> = parts.known(0.0).into_iter().map(|part| part.id()).collect();
    let ring0_builds = builds(&parts, &ring0.design);
    let built: BTreeSet<&str> = ring0_builds.iter().map(String::as_str).collect();
    assert_eq!(
        built, known,
        "a ring-0 station builds what its civilization knows"
    );
    assert_eq!(
        ring0_builds.len(),
        built.len(),
        "each id once: {ring0_builds:?}"
    );
    assert!(
        !built.contains("base/railgun_lance_section"),
        "a ring-0 station does not build the railgun lance: {built:?}"
    );

    let lance = parts
        .parts()
        .iter()
        .find(|part| part.id() == "base/railgun_lance_section")
        .expect("the base snapshot holds the railgun lance")
        .advancement;
    assert!(lance > 0.0, "the railgun lance is not a ring-0 part");
    let advanced = CIVILIZATIONS[0];
    let advanced_station = station(advanced, lance);
    let advanced_builds = builds(&parts, &advanced_station.design);
    let built: BTreeSet<&str> = advanced_builds.iter().map(String::as_str).collect();
    assert!(
        built.contains("base/railgun_lance_section"),
        "{advanced} at {lance} builds the railgun lance it knows: {built:?}"
    );
}

/// The sections a station's research set opens in the snapshot's tree:
/// what it builds.
fn builds(parts: &ShipPartSnapshot, design: &StationDesign) -> Vec<String> {
    parts.research().sections(
        &nova_gameplay::prelude::GameRecipes::new(build_recipes()),
        &design.research.iter().cloned().collect(),
    )
}

/// The second tier of every kind that had one variant, and the Dart bay over
/// the Serpent bay, as `(base, variant)`. Each variant shares its base's kind
/// and collider footprint, so it fits the cell its base vacates, and
/// generated stations of a civilization that knows one build it. A station
/// builds every part its civilization knows, mounted or not, so the builds
/// census below can land any variant but the heavy lance, which opens past
/// 0.5.
const SECOND_TIER: [(&str, &str); 6] = [
    ("base/cargo_intake_section", "base/wide_intake_section"),
    ("base/mining_beam_section", "base/long_mining_beam_section"),
    (
        "base/basic_controller_section",
        "base/armoured_controller_section",
    ),
    (
        "base/docking_port_section",
        "base/wide_docking_port_section",
    ),
    ("base/railgun_lance_section", "base/heavy_railgun_section"),
    ("base/torpedo_section", "base/dart_torpedo_section"),
];

/// Every second-tier variant fits the cell its base vacates, and over the
/// eight census civilizations at advancement 0.5 some generated station
/// builds one: a known draw at 50 % per civilization lands a station that
/// upgrades a section the player already flies.
#[test]
fn generated_stations_build_second_tier_sections_that_fit_their_base_cell() {
    let parts = ShipPartSnapshot::build(
        &repo_ship_part_packs(&["base"]),
        &build_palettes(),
        &repo_research_tree(&["base"]),
        &nova_gameplay::prelude::GameRecipes::new(nova_authoring::generation::build_recipes()),
    )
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
        let shape = |id: &str| {
            let config = section(id);
            (
                config.kind.class(),
                SectionFootprint::from_collider(config.base.collider.unwrap_or_default()).0,
            )
        };
        assert_eq!(
            shape(variant),
            shape(base),
            "'{variant}' has the class and footprint of '{base}'"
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
            relation: RelationType::Neutral,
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
        let station = generated_station(
            &parts,
            &items,
            &item_uses(),
            &GameRecipes::new(build_recipes()),
            &layout,
            &civilization,
        )
        .unwrap_or_else(|constraint| panic!("{id} at 0.5: {constraint}"));
        for (_, variant) in SECOND_TIER {
            if builds(&parts, &station.design)
                .iter()
                .any(|built| built == variant)
            {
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
/// of the station's own hull and skin. Prints the failures, the redraws
/// (layouts that needed more than one attempt) and the blocked port pairs
/// per archetype, and the largest station per band. Heavy; run it by name
/// when the port or turret rule changes.
#[test]
#[ignore = "heavy: about 7,000 station layouts"]
fn every_base_station_lays_out_its_ports_over_a_wide_sweep() {
    let parts = ShipPartSnapshot::build(
        &repo_ship_part_packs(&["base"]),
        &build_palettes(),
        &repo_research_tree(&["base"]),
        &nova_gameplay::prelude::GameRecipes::new(nova_authoring::generation::build_recipes()),
    )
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
    let mut failures = Vec::new();
    // Per archetype and advancement in thousandths: layouts, failed
    // requests, redrawn layouts, draws, ordered port pairs and the pairs
    // blocked (a visitor at the second port in the first's corridor).
    let mut tally: BTreeMap<(StationArchetypeType, u32), (u32, u32, u32, u32, u32, u32)> =
        BTreeMap::new();
    // Per advancement in thousandths: the largest clearance radius, meters.
    let mut sizes: BTreeMap<u32, f32> = BTreeMap::new();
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
    for (advancement, size) in &sizes {
        println!(
            "sweep size a {:.2}: largest clearance {size:.0} m",
            f64::from(*advancement) / 1000.0
        );
    }
    println!("sweep failures: {}", failures.len());
    assert!(failures.is_empty(), "{failures:#?}");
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
