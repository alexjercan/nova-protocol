//! Armament of generated ships from the real base catalog: what the open
//! world's armed ships know and carry early and late, laid out by the world's own
//! `generate_ship` over the snapshot the content lint checks, and the
//! ammunition `ship_stock` holds for it.

use std::collections::BTreeSet;

use nova_authoring::{
    generation::{build_items, build_palettes},
    lint_walk::{repo_research_tree, repo_ship_part_packs},
};
use nova_gameplay::prelude::{
    escort_raider_size, CivilizationId, GameItems, GameRecipes, ItemCategoryType, ShipRoleType,
    ShipSizeType,
};
use nova_ship::prelude::SectionKind;
use nova_world::prelude::SectorShipConditionType;
use nova_world_base::prelude::{
    generate_ship, ship_stock, ShipLayoutRequest, ShipMiningType, ShipPartSnapshot,
    ShipSpareDriveType,
};

/// The weapon sections mounted across eight civilizations, `seeds` seeds and
/// every armed role at `advancement`.
#[derive(Default)]
struct Census {
    /// Turrets of every family.
    turrets: usize,
    /// Torpedo bays, the Dart bay among them.
    bays: usize,
    /// Dart bays alone.
    darts: usize,
    /// Railgun lances.
    lances: usize,
}

/// Count the weapons the armed base ships mount at `advancement`.
fn census(snapshot: &ShipPartSnapshot, advancement: f32, seeds: u32) -> Census {
    let mut census = Census::default();
    for node in 0..8 {
        let civilization = CivilizationId {
            world_seed: 5,
            node: [node, 0, 0],
        };
        for role in snapshot.eligible_roles(advancement) {
            if !matches!(role, ShipRoleType::Scavenger | ShipRoleType::Armored) {
                continue;
            }
            for seed in 0..seeds {
                let request = ShipLayoutRequest {
                    seed,
                    civilization,
                    role,
                    advancement,
                    size: ShipSizeType::Advancement,
                    spare_drive: ShipSpareDriveType::Without,
                    mining: ShipMiningType::Drawn,
                };
                let ship = generate_ship(snapshot, request).unwrap_or_else(|failure| {
                    panic!("{civilization:?}, seed {seed}, {role:?}: {failure}")
                });
                for section in &ship.design.sections {
                    let id = section.source.prototype_id();
                    let part = snapshot
                        .parts()
                        .iter()
                        .find(|part| part.id() == id)
                        .unwrap_or_else(|| panic!("'{id}' is a base part"));
                    match &part.config.kind {
                        SectionKind::Turret(_) => census.turrets += 1,
                        SectionKind::Torpedo(_) => {
                            census.bays += 1;
                            census.darts += usize::from(id == DART);
                        }
                        SectionKind::Railgun(_) => census.lances += 1,
                        _ => {}
                    }
                }
            }
        }
    }
    census
}

/// The Serpent and Lance bays, opened by the Torpedo bays node.
const BAYS: [&str; 2] = ["base/torpedo_section", "base/lance_torpedo_section"];

/// The Dart bay, opened by its own later node.
const DART: &str = "base/dart_torpedo_section";

/// The torpedo sections each of eight civilizations knows at `advancement`.
fn known_bays(snapshot: &ShipPartSnapshot, advancement: f32) -> Vec<BTreeSet<&str>> {
    (0..8)
        .map(|node| {
            let _civilization = CivilizationId {
                world_seed: 5,
                node: [node, 0, 0],
            };
            snapshot
                .known(advancement)
                .into_iter()
                .map(|part| part.id())
                .filter(|id| BAYS.contains(id) || *id == DART)
                .collect()
        })
        .collect()
}

/// Below the Torpedo bays node's advancement no civilization knows or mounts a
/// torpedo bay. From it every civilization knows the Serpent and Lance bays,
/// which makes them eligible but does not make a ship mount one. The Dart bay
/// stays unknown and unmounted below its own node's advancement. No railgun
/// lance mounts below its advancement, and some ship carries one at full
/// advancement. Each threshold is the research depth of the node that opens
/// the part ([`nova_gameplay::prelude::GameResearchTree::section_advancement`]).
///
/// At advancement 0 every civilization knows the same parts, so the seed is
/// the census's only real axis; 32 seeds covers it.
#[test]
fn torpedo_bays_wait_for_t2_the_dart_waits_for_t3_and_late_ships_carry_lances() {
    let research = repo_research_tree(&["base"]);
    let recipes = GameRecipes::new(nova_authoring::generation::build_recipes());
    let snapshot = ShipPartSnapshot::build(
        &repo_ship_part_packs(&["base"]),
        &build_palettes(),
        &research,
        &recipes,
    )
    .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    let opens = |id: &str| {
        research
            .section_advancement(&recipes, id)
            .unwrap_or_else(|| panic!("'{id}' is buildable"))
    };
    let t2 = opens(BAYS[0]);
    assert_eq!(opens(BAYS[1]), t2, "one node opens both bays");
    let t3 = opens(DART);
    let lance = opens("base/railgun_lance_section");
    assert!(0.0 < t2 && t2 < t3 && t3 < 1.0, "bays {t2}, Dart {t3}");
    let below_t2 = t2 - 0.001;
    let below_t3 = t3 - 0.001;

    for advancement in [0.0, below_t2] {
        for known in known_bays(&snapshot, advancement) {
            assert!(known.is_empty(), "{known:?} known at {advancement}");
        }
    }
    let early = census(&snapshot, 0.0, 32);
    assert!(early.turrets >= 1, "no early turret");
    assert_eq!(early.bays, 0, "an early torpedo bay mounted");
    assert_eq!(early.lances, 0, "an early lance mounted");
    assert_eq!(census(&snapshot, below_t2, 8).bays, 0, "a bay below T2");

    for advancement in [t2, below_t3] {
        for known in known_bays(&snapshot, advancement) {
            let expected: BTreeSet<&str> = BAYS.into_iter().collect();
            assert_eq!(known, expected, "the bays known at {advancement}");
        }
        assert_eq!(
            census(&snapshot, advancement, 8).darts,
            0,
            "a Dart below T3"
        );
    }

    let middle = census(&snapshot, lance - 0.001, 8);
    assert_eq!(middle.lances, 0, "a lance mounted below its advancement");

    let late = census(&snapshot, 1.0, 8);
    assert!(late.lances >= 1, "no lance at full advancement");
}

/// Every intact armed ship across eight civilizations and eight seeds, early
/// and late, holds ammunition only of the items its own reloading weapons
/// draw, and some of them hold some.
#[test]
fn a_generated_hold_carries_only_the_ammunition_its_weapons_reload_from() {
    let snapshot = ShipPartSnapshot::build(
        &repo_ship_part_packs(&["base"]),
        &build_palettes(),
        &repo_research_tree(&["base"]),
        &nova_gameplay::prelude::GameRecipes::new(nova_authoring::generation::build_recipes()),
    )
    .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    let items = GameItems::new(build_items());
    let mut stocked = BTreeSet::new();
    for advancement in [0.0, 1.0] {
        for node in 0..8 {
            let civilization = CivilizationId {
                world_seed: 5,
                node: [node, 0, 0],
            };
            for role in snapshot.eligible_roles(advancement) {
                if !matches!(role, ShipRoleType::Scavenger | ShipRoleType::Armored) {
                    continue;
                }
                for seed in 0..8 {
                    let context = format!("{civilization:?}, seed {seed}, {role:?}, {advancement}");
                    let request = ShipLayoutRequest {
                        seed,
                        civilization,
                        role,
                        advancement,
                        size: ShipSizeType::Advancement,
                        spare_drive: ShipSpareDriveType::Without,
                        mining: ShipMiningType::Drawn,
                    };
                    let ship = generate_ship(&snapshot, request)
                        .unwrap_or_else(|failure| panic!("{context}: {failure}"));
                    let reloads: BTreeSet<_> = ship
                        .design
                        .sections
                        .iter()
                        .filter_map(|section| {
                            let id = section.source.prototype_id();
                            snapshot
                                .parts()
                                .iter()
                                .find(|part| part.id() == id)
                                .unwrap_or_else(|| panic!("'{id}' is a base part"))
                                .config
                                .kind
                                .stock_ammo()
                                .cloned()
                        })
                        .collect();
                    let stock = ship_stock(
                        &snapshot,
                        &items,
                        &ship.design,
                        role,
                        SectorShipConditionType::Intact,
                        advancement,
                        seed,
                    )
                    .unwrap_or_else(|| panic!("{context}: the hold fits its lightest item"));
                    for (item, _) in stock.stacks() {
                        if items.design(item).category != ItemCategoryType::Ammo {
                            continue;
                        }
                        let ammunition = item.as_str();
                        assert!(
                            reloads.contains(item),
                            "{context}: holds {ammunition:?}, its weapons reload {reloads:?}"
                        );
                        stocked.insert(item.clone());
                    }
                }
            }
        }
    }
    assert!(!stocked.is_empty(), "no armed ship holds ammunition");
}

/// An escort raider posted below advancement 0.25 is about the player's
/// 27-section start ship with one turret and no other weapon, across eight civilizations and
/// sixteen seeds through the band; a normal scavenger at the same advancement
/// can be four times that with two turrets.
#[test]
fn an_escort_raider_below_advancement_a_quarter_stays_within_the_small_budget_with_one_turret() {
    let snapshot = ShipPartSnapshot::build(
        &repo_ship_part_packs(&["base"]),
        &build_palettes(),
        &repo_research_tree(&["base"]),
        &nova_gameplay::prelude::GameRecipes::new(nova_authoring::generation::build_recipes()),
    )
    .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    for advancement in [0.0, 0.008, 0.12, 0.249] {
        let size = escort_raider_size(advancement);
        assert_eq!(
            size,
            ShipSizeType::Budget {
                sections: 40,
                turrets: 1
            },
            "the band below 0.25 at {advancement}"
        );
        for node in 0..8 {
            let civilization = CivilizationId {
                world_seed: 37,
                node: [node, 0, 0],
            };
            if !snapshot
                .eligible_roles(advancement)
                .contains(&ShipRoleType::Scavenger)
            {
                continue;
            }
            for seed in 0..16 {
                let context = format!("{civilization:?}, seed {seed}, {advancement}");
                let request = ShipLayoutRequest {
                    seed,
                    civilization,
                    role: ShipRoleType::Scavenger,
                    advancement,
                    size,
                    spare_drive: ShipSpareDriveType::Without,
                    mining: ShipMiningType::Drawn,
                };
                let ship = generate_ship(&snapshot, request)
                    .unwrap_or_else(|failure| panic!("{context}: {failure}"));
                let sections = ship.design.sections.len();
                assert!(
                    (20..=40).contains(&sections),
                    "{context}: {sections} sections"
                );
                let weapons: Vec<&SectionKind> = ship
                    .design
                    .sections
                    .iter()
                    .filter_map(|section| {
                        let id = section.source.prototype_id();
                        let part = snapshot.parts().iter().find(|part| part.id() == id)?;
                        matches!(
                            part.config.kind,
                            SectionKind::Turret(_)
                                | SectionKind::Torpedo(_)
                                | SectionKind::Railgun(_)
                        )
                        .then_some(&part.config.kind)
                    })
                    .collect();
                assert!(
                    matches!(weapons.as_slice(), [SectionKind::Turret(_)]),
                    "{context}: weapons {weapons:?}"
                );
            }
        }
    }
}
