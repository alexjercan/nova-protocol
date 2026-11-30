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
    CivilizationId, CraftSiteType, CraftStationAt, CraftTierType, GameResearchTree,
    ResearchGenerationType, ResearchMoveType, ResearchNodeDesignId, StationResearch,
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

/// A station generated at 0.05 holds the root and Twin PDC and nothing
/// else, for every civilization: both are `Always`, and no other node's
/// threshold is that low.
#[test]
fn a_station_generated_at_five_hundredths_holds_core_and_twin_pdc() {
    let tree = repo_research_tree(&["base"]);
    for civilization in CIVILIZATIONS {
        assert_eq!(
            tree.generated(civilization, 0.05),
            ids(&["base/t1_core", "base/twin_pdc"]),
            "{civilization:?}"
        );
    }
}

/// A station generated at 0.31 holds T2 metallurgy and is a T2 station,
/// for every civilization: the node and its needs are `Always` at or
/// below 0.25.
#[test]
fn a_station_generated_at_thirty_one_hundredths_holds_t2_metallurgy() {
    let tree = repo_research_tree(&["base"]);
    for civilization in CIVILIZATIONS {
        let set = tree.generated(civilization, 0.31);
        assert!(
            set.contains(&ResearchNodeDesignId::from("base/t2_metallurgy")),
            "{civilization:?}: {set:?}"
        );
        assert_eq!(tree.tier(&set), CraftTierType::T2, "{civilization:?}");
    }
}

/// At every advancement, a generated base station crafts exactly the
/// station recipes whose tier floor that advancement reaches, less those a
/// `Drawn` node opens that the set did not draw, and its tier chip reads
/// the highest tier whose floor it reaches.
#[test]
fn a_generated_station_crafts_the_recipes_its_tier_floors_allow_less_undrawn_branches() {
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
            let station = CraftStationAt::new(&tree, &StationResearch(set.clone()), false);
            for recipe in &recipes {
                let CraftSiteType::Station { .. } = recipe.site else {
                    continue;
                };
                let node = tree
                    .recipe_node(&recipe.id)
                    .unwrap_or_else(|| panic!("a base node opens '{}'", recipe.id));
                let undrawn = matches!(node.generation, ResearchGenerationType::Drawn { .. })
                    && !set.contains(&node.id);
                assert_eq!(
                    recipe.runs_at(Some(&station)),
                    recipe.tier.floor() <= advancement && !undrawn,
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

/// The base parts build against the base tree, so its root opens a part
/// of every family a ship and a station needs, a structural cube hull and
/// a turret among them, and a station that holds only the root builds
/// them.
#[test]
fn the_base_research_root_opens_every_part_a_root_only_station_needs() {
    let tree = repo_research_tree(&["base"]);
    let parts = ShipPartSnapshot::build(&repo_ship_part_packs(&["base"]), &build_palettes(), &tree)
        .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));
    let root = ids(&["base/t1_core"]);
    for civilization in CIVILIZATIONS {
        assert_eq!(parts.generated_research(civilization, 0.0), root);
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

/// HOME of the interface page: it holds the root and Twin PDC and queues
/// Torpedo bays and Ammo time I. Research on the Locked T2 metallurgy adds
/// Line speed I, then the node, at the end.
fn home_queue(
    tree: &GameResearchTree,
) -> (BTreeSet<ResearchNodeDesignId>, Vec<ResearchNodeDesignId>) {
    let done = ids(&["base/t1_core", "base/twin_pdc"]);
    let mut queued = queue(&["torpedo_bays", "ammo_time_1"]);
    let adds = research_queue_adds(tree, &done, &queued, &"base/t2_metallurgy".into());
    assert_eq!(adds, queue(&["line_speed_1", "t2_metallurgy"]), "Queue +2");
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
        research_queue_move(&tree, queued, &format!("base/{node}").as_str().into(), to)
    };

    let first = queue(&[
        "torpedo_bays",
        "line_speed_1",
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
        "Up jumps Ammo time I and takes Line speed I along"
    );
    assert_eq!(
        moved(&first, "torpedo_bays", ResearchMoveType::Down),
        Some(queue(&[
            "line_speed_1",
            "torpedo_bays",
            "t2_metallurgy",
            "ammo_time_1"
        ])),
        "Down drops behind Line speed I, which does not need it"
    );
    assert_eq!(
        moved(&home, "torpedo_bays", ResearchMoveType::Down),
        Some(queue(&[
            "ammo_time_1",
            "torpedo_bays",
            "line_speed_1",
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
                if let Some(next) = research_queue_move(&tree, &queued, node, to) {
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
    let (_, home) = home_queue(&tree);
    let moved = |queued: &[ResearchNodeDesignId], node: &str, to| {
        research_queue_move(&tree, queued, &format!("base/{node}").as_str().into(), to)
    };
    assert_eq!(moved(&home, "torpedo_bays", ResearchMoveType::First), None);
    assert_eq!(moved(&home, "torpedo_bays", ResearchMoveType::Up), None);
    assert_eq!(moved(&home, "t2_metallurgy", ResearchMoveType::Down), None);
    assert_eq!(
        moved(&home, "line_speed_1", ResearchMoveType::Down),
        None,
        "T2 metallurgy, the only node behind it, needs it"
    );
    let needs_only = queue(&["torpedo_bays", "line_speed_1", "t2_metallurgy"]);
    assert_eq!(
        moved(&needs_only, "t2_metallurgy", ResearchMoveType::Up),
        None,
        "both nodes ahead are its prerequisites"
    );
    assert_eq!(moved(&home, "railgun", ResearchMoveType::First), None);
}

/// Research on Heavy railgun at a station with only the root queues the
/// ten nodes it needs first, then the node, in a runnable order; Cancel
/// on Torpedo bays takes every queued node that needs it.
#[test]
fn research_on_a_locked_node_queues_its_prerequisites_first_and_cancel_takes_its_dependents() {
    let tree = repo_research_tree(&["base"]);
    let done = ids(&["base/t1_core"]);
    let adds = research_queue_adds(&tree, &done, &[], &"base/heavy_railgun".into());
    assert_eq!(adds.len(), 11, "{adds:?}");
    assert_eq!(adds.last(), Some(&"base/heavy_railgun".into()));
    assert_eq!(research_queue_fault(&tree, &done, &adds), None);

    let taken = research_queue_cancel(&tree, &adds, &"base/torpedo_bays".into());
    let left: Vec<_> = adds
        .iter()
        .filter(|id| !taken.contains(id))
        .cloned()
        .collect();
    assert!(taken.contains(&"base/heavy_railgun".into()));
    assert!(!taken.contains(&"base/twin_pdc".into()));
    assert_eq!(research_queue_fault(&tree, &done, &left), None);
}
