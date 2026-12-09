//! The real station research tree: the base tree and the example mod's
//! node, read from the generated and authored content on disk, give the
//! sets and places the design names, every generated set is closed, and
//! the research queue verbs keep every queued node runnable.

use std::collections::BTreeSet;

use nova_authoring::{
    generation::{build_palettes, build_recipes},
    lint_walk::{repo_research_tree, repo_ship_part_packs},
};
use nova_gameplay::prelude::{
    research_queue_adds, research_queue_cancel, research_queue_fault, research_queue_move,
    CivilizationId, CraftSiteType, CraftStationAt, CraftTierType, GameResearchTree, PlayerResearch,
    RecipeDesignId, ResearchMoveType, ResearchNodeDesignId, StationAdvancement, StationResearch,
};
use nova_world_base::prelude::ShipPartSnapshot;

/// The civilizations every sweep draws for.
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

fn ids(ids: &[&str]) -> BTreeSet<ResearchNodeDesignId> {
    ids.iter()
        .map(|id| ResearchNodeDesignId::from(*id))
        .collect()
}

/// The T1 nodes every generated station holds from advancement 0: the
/// root and the six crafting and first-weapon nodes.
const UNIVERSAL: [&str; 7] = [
    "base/t1_core",
    "base/pdc_ammo",
    "base/structural_parts",
    "base/gear_parts",
    "base/electronics",
    "base/mining_beam",
    "base/hull_repair",
];

/// A station generated at 0.05 holds the universal T1 nodes and Twin PDC
/// and nothing else, for every civilization: all are `Always`, and no
/// other node's threshold is that low.
#[test]
fn a_station_generated_at_five_hundredths_holds_the_universal_nodes_and_twin_pdc() {
    let tree = repo_research_tree(&["base"]);
    let mut expected = ids(&UNIVERSAL);
    expected.extend(ids(&["base/twin_pdc"]));
    for civilization in CIVILIZATIONS {
        assert_eq!(
            tree.generated(civilization, 0.05),
            expected,
            "{civilization:?}"
        );
    }
}

/// At every advancement, a generated base station holds the marker of
/// each research band its advancement tier reaches and of no higher band,
/// for every civilization: the base tree authors Metallurgy and Composites
/// `Always` at the T2 and T3 floors. No rule ties a marker's threshold to
/// the floor; a mod may set another.
#[test]
fn a_generated_station_holds_the_band_markers_its_advancement_reaches() {
    let tree = repo_research_tree(&["base"]);
    let advancements = (0..=20)
        .map(|step| step as f32 / 20.0)
        .chain(CraftTierType::ALL.map(CraftTierType::floor))
        .collect::<Vec<_>>();
    for civilization in CIVILIZATIONS {
        for &advancement in &advancements {
            let set = tree.generated(civilization, advancement);
            let marked = tree
                .iter()
                .filter(|node| set.contains(&node.id))
                .flat_map(|node| node.tiers())
                .max();
            let native = CraftTierType::at_advancement(advancement);
            assert_eq!(
                marked.unwrap_or(CraftTierType::T1),
                native,
                "{civilization:?} at {advancement}: {set:?}"
            );
        }
    }
}

/// At every advancement, a generated base station crafts exactly the
/// station recipes whose tier floor that advancement reaches, drawn branch
/// or not, and its tier chip reads the highest tier whose floor it reaches.
#[test]
fn a_generated_station_crafts_the_recipes_its_tier_floors_allow() {
    let tree = repo_research_tree(&["base"]);
    let recipes = build_recipes();
    let tiers = [CraftTierType::T1, CraftTierType::T2, CraftTierType::T3];
    let floors = tiers.map(CraftTierType::floor);
    let advancements = (0..=20)
        .map(|step| step as f32 / 20.0)
        .chain(floors)
        .collect::<Vec<_>>();
    for civilization in CIVILIZATIONS {
        for &advancement in &advancements {
            let set = tree.generated(civilization, advancement);
            let station = CraftStationAt::new(
                &tree,
                &StationResearch(set.clone()),
                StationAdvancement(advancement),
                false,
                None,
            );
            for recipe in &recipes {
                let CraftSiteType::Station { .. } = recipe.site else {
                    continue;
                };
                assert_eq!(
                    recipe.runs_at(&station),
                    recipe.tier.floor() <= advancement,
                    "{civilization:?} at {advancement}: '{}' under {set:?}",
                    recipe.id
                );
            }
            let reached = tiers
                .into_iter()
                .filter(|tier| tier.floor() <= advancement)
                .max();
            assert_eq!(
                Some(station.tier),
                reached,
                "{civilization:?} at {advancement}"
            );
        }
    }
}

/// The approved lower-tier grants: Steel, Armor plate, Torpedo bays,
/// Carbon fibre, Composite and Railgun each open their recipe above T1 in
/// the Production of a T1 station the player owns (the constructor given
/// the player's grant) once the player holds the node, and with no grant
/// before or without one: a foreign station, or the player's Craft at an
/// owned one. The station's own tier stays T1.
#[test]
fn lower_tier_grants_open_their_recipe_at_an_owned_t1_station() {
    let tree = repo_research_tree(&["base"]);
    let recipes = build_recipes();
    let own = StationResearch(ids(&["base/t1_core"]));
    let t1 = StationAdvancement(0.0);
    let mut player = PlayerResearch::new(&tree, &[]);
    for (node, recipe) in [
        ("base/steel_smelting", "base/steel"),
        ("base/armor_plating", "base/armor_plate"),
        ("base/torpedo_bays", "base/torpedo"),
        ("base/carbon_fibre_making", "base/carbon_fibre"),
        ("base/composite_making", "base/composite"),
        ("base/railgun", "base/rail_slug"),
    ] {
        let recipe = recipes
            .iter()
            .find(|each| each.id.0 == recipe)
            .unwrap_or_else(|| panic!("a base recipe '{recipe}'"));
        let runs = |player: Option<&PlayerResearch>| {
            recipe.runs_at(&CraftStationAt::new(
                &tree,
                &own,
                t1,
                player.is_some(),
                player,
            ))
        };
        assert!(!runs(Some(&player)), "'{}' before '{node}'", recipe.id);
        player.done.extend(ids(&[node]));
        let owned = CraftStationAt::new(&tree, &own, t1, true, Some(&player));
        assert_eq!(owned.tier, CraftTierType::T1);
        assert!(runs(Some(&player)), "'{}' after '{node}'", recipe.id);
        assert!(!runs(None), "'{}' with no grant", recipe.id);
    }
}

/// Completing Metallurgy or Composites opens only its research pack in the
/// Production of a T1 station the player owns, and the station stays T1: a band marker
/// moves no station tier and opens no other recipe of its band.
#[test]
fn a_band_marker_opens_only_its_pack_at_an_owned_t1_station() {
    let tree = repo_research_tree(&["base"]);
    let recipes = build_recipes();
    let own = StationResearch(ids(&["base/t1_core"]));
    for (marker, pack) in [
        ("base/t2_metallurgy", "base/advanced_research_pack"),
        ("base/t3_composites", "base/expert_research_pack"),
    ] {
        let marker = ResearchNodeDesignId::from(marker);
        let after = tree.closure(&marker);
        let mut before = after.clone();
        before.remove(&marker);
        let runs = |done: BTreeSet<ResearchNodeDesignId>| {
            let player = PlayerResearch {
                done,
                ..PlayerResearch::default()
            };
            let station =
                CraftStationAt::new(&tree, &own, StationAdvancement(0.0), true, Some(&player));
            assert_eq!(station.tier, CraftTierType::T1, "{marker}");
            recipes
                .iter()
                .filter(|recipe| recipe.runs_at(&station))
                .map(|recipe| recipe.id.clone())
                .collect::<BTreeSet<_>>()
        };
        let opened: Vec<RecipeDesignId> = runs(after).difference(&runs(before)).cloned().collect();
        assert_eq!(opened, [RecipeDesignId::from(pack)], "{marker}");
    }
}

/// Every generated set, of base alone and of base with the example mod,
/// holds the root and every node a held node needs, at every advancement.
#[test]
fn every_generated_research_set_is_closed_under_its_needs() {
    for tree in [
        repo_research_tree(&["base"]),
        repo_research_tree(&["example"]),
    ] {
        for civilization in CIVILIZATIONS {
            for step in 0..=20 {
                let advancement = step as f32 / 20.0;
                let set = tree.generated(civilization, advancement);
                assert_eq!(
                    tree.set_fault(&set),
                    None,
                    "{civilization:?} at {advancement}"
                );
                assert!(
                    set.contains(&tree.root().expect("the tree has a root").id),
                    "{civilization:?} at {advancement}: {set:?}"
                );
            }
        }
    }
}

/// The base parts build against the base tree, so the research every
/// civilization holds opens a part of every family a ship and a station
/// needs, a structural cube hull and a turret among them, and a station
/// generated at advancement 0 holds exactly that research and builds them.
#[test]
fn the_base_universal_research_opens_every_part_a_station_at_zero_needs() {
    let tree = repo_research_tree(&["base"]);
    let parts = ShipPartSnapshot::build(&repo_ship_part_packs(&["base"]), &build_palettes(), &tree)
        .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    assert_eq!(tree.universal(), ids(&UNIVERSAL));
    for civilization in CIVILIZATIONS {
        assert_eq!(parts.generated_research(civilization, 0.0), ids(&UNIVERSAL));
        assert!(!parts.known(civilization, 0.0).is_empty());
    }
}

/// The example mod's node lands in the T1 band at depth 1, after the base
/// T1 nodes, and its override of T2 metallurgy keeps the base row and needs
/// it, so every T2 station of a game with the mod holds it.
#[test]
fn the_example_mod_node_lands_at_t1_depth_one_and_t2_metallurgy_needs_it() {
    let base = repo_research_tree(&["base"]);
    let tree = repo_research_tree(&["example"]);
    let plated = ResearchNodeDesignId::from("example/plated_hulls");
    let metallurgy = ResearchNodeDesignId::from("base/t2_metallurgy");
    let layout = tree.layout();
    let place = layout
        .iter()
        .find(|place| place.node == plated)
        .expect("the example node is placed");
    assert_eq!((place.tier, place.depth), (CraftTierType::T1, 1));
    assert!(tree
        .get(&metallurgy)
        .expect("the override keeps the node")
        .needs
        .contains(&plated));
    let row = |tree: &GameResearchTree| {
        tree.layout()
            .into_iter()
            .find(|place| place.node == metallurgy)
            .map(|place| (place.tier, place.depth, place.row))
    };
    assert_eq!(row(&tree), row(&base), "the override keeps its row");
    for civilization in CIVILIZATIONS {
        let set = tree.generated(civilization, 0.31);
        assert!(set.contains(&plated), "{civilization:?}: {set:?}");
    }
}

fn queue(ids: &[&str]) -> Vec<ResearchNodeDesignId> {
    ids.iter()
        .map(|id| ResearchNodeDesignId::from(format!("base/{id}").as_str()))
        .collect()
}

/// HOME: it holds the root, Structural and Gear parts, Point Defence and
/// Twin PDC and queues Steel and Ammo time I. Research on the Locked T2
/// metallurgy adds Electronics, then the node, at the end.
fn home_queue(
    tree: &GameResearchTree,
) -> (BTreeSet<ResearchNodeDesignId>, Vec<ResearchNodeDesignId>) {
    let done = ids(&[
        "base/t1_core",
        "base/structural_parts",
        "base/gear_parts",
        "base/pdc_ammo",
        "base/twin_pdc",
    ]);
    let mut queued = queue(&["steel_smelting", "ammo_time_1"]);
    let adds = research_queue_adds(tree, &done, &queued, &"base/t2_metallurgy".into());
    assert_eq!(adds, queue(&["electronics", "t2_metallurgy"]), "Queue +2");
    queued.extend(adds);
    (done, queued)
}

/// First, Up and Down on the HOME queue move a node with its queued
/// prerequisites (First, Up) or the queued nodes that need it (Down), and
/// every order the three verbs reach from it keeps each queued node behind
/// its queued prerequisites.
#[test]
fn every_queue_move_keeps_each_node_behind_its_queued_prerequisites() {
    let tree = repo_research_tree(&["base"]);
    let (done, home) = home_queue(&tree);
    let moved = |queued: &[ResearchNodeDesignId], node: &str, to| {
        research_queue_move(
            &tree,
            &done,
            queued,
            &format!("base/{node}").as_str().into(),
            to,
        )
    };

    let first = queue(&[
        "steel_smelting",
        "electronics",
        "t2_metallurgy",
        "ammo_time_1",
    ]);
    assert_eq!(
        moved(&home, "t2_metallurgy", ResearchMoveType::First),
        Some(first.clone()),
        "the two nodes it needs move up with it; the head stays"
    );
    assert_eq!(
        moved(&home, "t2_metallurgy", ResearchMoveType::Up),
        Some(first.clone()),
        "Up jumps Ammo time I and takes Electronics along"
    );
    assert_eq!(
        moved(&first, "steel_smelting", ResearchMoveType::Down),
        Some(queue(&[
            "electronics",
            "steel_smelting",
            "t2_metallurgy",
            "ammo_time_1"
        ])),
        "Down drops behind Electronics, which does not need it"
    );
    assert_eq!(
        moved(&home, "steel_smelting", ResearchMoveType::Down),
        Some(queue(&[
            "ammo_time_1",
            "steel_smelting",
            "electronics",
            "t2_metallurgy"
        ]))
    );

    let mut seen = BTreeSet::from([home.clone()]);
    let mut pending = vec![home];
    while let Some(queued) = pending.pop() {
        assert_eq!(
            research_queue_fault(&tree, &done, &queued),
            None,
            "{queued:?}"
        );
        for node in &queued {
            for to in [
                ResearchMoveType::First,
                ResearchMoveType::Up,
                ResearchMoveType::Down,
            ] {
                if let Some(next) = research_queue_move(&tree, &done, &queued, node, to) {
                    if seen.insert(next.clone()) {
                        pending.push(next);
                    }
                }
            }
        }
    }
    assert!(seen.len() > 4, "the verbs reach {} orders", seen.len());
}

/// A move with no place to go is refused: First and Up on the head, Down on
/// the last node, Up when every node ahead is a prerequisite, Down when
/// every node behind needs it, and any move of a node not queued.
#[test]
fn a_queue_move_with_no_place_to_go_is_refused() {
    let tree = repo_research_tree(&["base"]);
    let (done, home) = home_queue(&tree);
    let moved = |queued: &[ResearchNodeDesignId], node: &str, to| {
        research_queue_move(
            &tree,
            &done,
            queued,
            &format!("base/{node}").as_str().into(),
            to,
        )
    };
    assert_eq!(
        moved(&home, "steel_smelting", ResearchMoveType::First),
        None
    );
    assert_eq!(moved(&home, "steel_smelting", ResearchMoveType::Up), None);
    assert_eq!(moved(&home, "t2_metallurgy", ResearchMoveType::Down), None);
    assert_eq!(
        moved(&home, "electronics", ResearchMoveType::Down),
        None,
        "T2 metallurgy, the only node behind it, needs it"
    );
    let needs_only = queue(&["steel_smelting", "electronics", "t2_metallurgy"]);
    assert_eq!(
        moved(&needs_only, "t2_metallurgy", ResearchMoveType::Up),
        None,
        "both nodes ahead are its prerequisites"
    );
    assert_eq!(moved(&home, "railgun", ResearchMoveType::First), None);
}

/// Research on Heavy railgun with only the root done queues the eleven
/// nodes it needs first, then the node, in a runnable order, Steel and
/// Electronics ahead of T2 metallurgy and Armor plate ahead of Armored
/// hulls; Cancel on Electronics takes every queued node that needs it.
#[test]
fn research_on_a_locked_node_queues_its_prerequisites_first_and_cancel_takes_its_dependents() {
    let tree = repo_research_tree(&["base"]);
    let done = ids(&["base/t1_core"]);
    let adds = research_queue_adds(&tree, &done, &[], &"base/heavy_railgun".into());
    assert_eq!(adds.len(), 12, "{adds:?}");
    assert_eq!(adds.last(), Some(&"base/heavy_railgun".into()));
    assert_eq!(research_queue_fault(&tree, &done, &adds), None);
    let place = |adds: &[ResearchNodeDesignId], node: &str| {
        adds.iter()
            .position(|id| id.0 == node)
            .unwrap_or_else(|| panic!("'{node}' is queued: {adds:?}"))
    };
    for need in ["base/steel_smelting", "base/electronics"] {
        assert!(
            place(&adds, need) < place(&adds, "base/t2_metallurgy"),
            "{adds:?}"
        );
    }
    let hulls = research_queue_adds(&tree, &done, &[], &"base/armored_hulls".into());
    assert!(
        place(&hulls, "base/armor_plating") < place(&hulls, "base/armored_hulls"),
        "{hulls:?}"
    );
    assert_eq!(research_queue_fault(&tree, &done, &hulls), None);

    let taken = research_queue_cancel(&tree, &done, &adds, &"base/electronics".into());
    let left: Vec<_> = adds
        .iter()
        .filter(|id| !taken.contains(id))
        .cloned()
        .collect();
    assert!(taken.contains(&"base/heavy_railgun".into()));
    assert!(!taken.contains(&"base/steel_smelting".into()));
    assert!(!taken.contains(&"base/pdc_ammo".into()));
    assert_eq!(research_queue_fault(&tree, &done, &left), None);
}
