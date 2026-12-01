//! The Research pane's pure reads: node states, the station's research
//! view, the default station and the select order.

use std::collections::{BTreeMap, BTreeSet};

use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_gameplay::{prelude::*, test_support::test_items};
use nova_world_base::prelude::StationLedger;

use super::*;

fn station(name: &str) -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::new(1, 0, 0), name, 0)
}

fn pack() -> ItemDesignId {
    ItemDesignId::from("ResearchPack")
}

fn node(
    id: &str,
    needs: &[&str],
    units: u32,
    effects: Vec<ResearchEffectType>,
) -> ResearchNodeDesign {
    ResearchNodeDesign {
        id: ResearchNodeDesignId::from(id),
        name: id.to_string(),
        about: format!("{id} for tests."),
        tier: CraftTierType::T1,
        needs: needs
            .iter()
            .map(|need| ResearchNodeDesignId::from(*need))
            .collect(),
        units,
        unit_secs: 30.0,
        packs: if needs.is_empty() {
            BTreeMap::new()
        } else {
            [(pack(), 2)].into()
        },
        effects,
        generation: ResearchGenerationType::Always { threshold: 0.0 },
    }
}

/// The root; `bays` (4 units) and `speed` (2 units, Recipe time -10 %)
/// need it; `t2` needs both.
fn tree() -> GameResearchTree {
    GameResearchTree::new([
        node(
            "root",
            &[],
            1,
            vec![ResearchEffectType::UnlockTier(CraftTierType::T1)],
        ),
        node(
            "bays",
            &["root"],
            4,
            vec![ResearchEffectType::UnlockSection("torpedo_bay".to_string())],
        ),
        node(
            "speed",
            &["root"],
            2,
            vec![ResearchEffectType::Bonus {
                stat: ResearchStatType::CraftTime,
                percent: -10,
            }],
        ),
        node("t2", &["bays", "speed"], 2, Vec::new()),
    ])
}

fn id(id: &str) -> ResearchNodeDesignId {
    ResearchNodeDesignId::from(id)
}

fn held(ids: &[&str]) -> StationResearch {
    StationResearch(ids.iter().map(|each| id(each)).collect::<BTreeSet<_>>())
}

fn ledger(queue: &[&str], units: &[(&str, u32)]) -> StationLedger {
    let mut ledger = StationLedger::open(0.0, BTreeMap::new());
    ledger.research_queue = queue.iter().map(|each| id(each)).collect();
    ledger.research_units = units
        .iter()
        .map(|(each, count)| (id(each), *count))
        .collect();
    ledger
}

fn hold(packs: u32) -> ShipInventory {
    let items = test_items();
    let stacks = if packs == 0 {
        Vec::new()
    } else {
        vec![(pack(), packs)]
    };
    ShipInventory::new(&items, 10_000_000, stacks)
}

#[test]
fn each_node_reads_its_state_from_the_set_the_queue_and_the_hold() {
    let tree = tree();
    let held = held(&["root"]);
    let state = |ledger: &StationLedger, packs: u32, node: &str| {
        node_state(&tree, &held, ledger, &hold(packs), &id(node))
    };
    let queued = ledger(&["speed", "bays"], &[]);
    assert_eq!(state(&queued, 2, "root"), NodeStateType::Done);
    assert_eq!(state(&queued, 2, "speed"), NodeStateType::Running);
    assert_eq!(
        state(&queued, 1, "speed"),
        NodeStateType::Blocked,
        "a head short of a unit's packs waits"
    );
    assert_eq!(state(&queued, 2, "bays"), NodeStateType::Queued(2));
    assert_eq!(state(&queued, 2, "t2"), NodeStateType::Locked);
    let empty = ledger(&[], &[]);
    assert_eq!(state(&empty, 2, "bays"), NodeStateType::Ready);
    assert_eq!(NodeStateType::Queued(2).place(), Some(2));
    assert_eq!(NodeStateType::Blocked.place(), Some(1));
    assert_eq!(NodeStateType::Ready.place(), None);
}

#[test]
fn the_station_view_counts_the_done_nodes_the_queue_packs_and_the_bonuses() {
    let tree = tree();
    let items = test_items();
    let view = station_research(
        (&tree, &items),
        (&station("yard"), "YARD".to_string()),
        (
            &held(&["root", "speed"]),
            &ledger(&["bays", "t2"], &[("bays", 1)]),
            &hold(5),
        ),
    );
    assert_eq!(view.done, (2, 4));
    assert_eq!(view.queue, [id("bays"), id("t2")]);
    let bays = view.node(&id("bays")).expect("bays is in the tree");
    assert_eq!((bays.units, bays.total), (1, 4));
    assert_eq!(
        view.node(&id("speed")).map(|row| row.units),
        Some(2),
        "a done node reads all its units"
    );
    // Bays has 3 units left at 2 packs, T2 2 units at 2 packs.
    assert_eq!(
        view.packs
            .iter()
            .map(|row| (row.have, row.queue))
            .collect::<Vec<_>>(),
        [(5, 10)]
    );
    assert!(view.bonuses.contains(&(ResearchStatType::CraftTime, -10)));
    assert!(view.bonuses.contains(&(ResearchStatType::StorageCap, 0)));
    // Bays: 3 units left, half of one running; T2: 2 units.
    assert_eq!(view.queue_secs(0.5), (2.5 + 2.0) * 30.0);
    assert_eq!(bays.fraction(0.5), 1.5 / 4.0);
}

#[test]
fn the_tab_opens_on_the_flown_then_the_docked_then_the_last_then_the_first_station() {
    let (home, yard, depot) = (station("home"), station("yard"), station("depot"));
    let owned = [home.clone(), yard.clone(), depot.clone()];
    let lost = station("lost");
    assert_eq!(
        default_station(Some(&depot), Some(&yard), Some(&home), &owned),
        Some(depot.clone())
    );
    assert_eq!(
        default_station(None, Some(&yard), Some(&home), &owned),
        Some(yard.clone())
    );
    assert_eq!(
        default_station(None, None, Some(&depot), &owned),
        Some(depot.clone())
    );
    assert_eq!(
        default_station(None, None, Some(&lost), &owned),
        Some(home.clone()),
        "a station no longer owned falls to the first owned"
    );
    assert_eq!(default_station(None, None, None, &[]), None);
}

#[test]
fn the_select_lists_the_docked_station_first_then_the_stations_order() {
    let (home, yard, depot) = (station("home"), station("yard"), station("depot"));
    let owned = [home.clone(), yard.clone(), depot.clone()];
    assert_eq!(
        select_order(Some(&yard), &owned),
        [yard.clone(), home.clone(), depot.clone()]
    );
    assert_eq!(select_order(None, &owned), owned);
    assert_eq!(
        select_order(Some(&station("trader")), &owned),
        owned,
        "a docked station not owned is no option"
    );
}

#[test]
fn the_queue_time_reads_minutes_and_hours() {
    assert_eq!(clock_text(0.0), "0:00");
    assert_eq!(clock_text(1_368.0), "22:48");
    assert_eq!(clock_text(3_725.0), "1:02:05");
    assert_eq!(percent_text(-10), "-10 %");
    assert_eq!(percent_text(25), "+25 %");
    assert_eq!(percent_text(0), "0 %");
}

#[test]
fn the_pack_card_counts_the_running_unit_down_and_a_waiting_node_reads_its_unit_time() {
    let tree = tree();
    let items = test_items();
    let view = station_research(
        (&tree, &items),
        (&station("yard"), "YARD".to_string()),
        (&held(&["root"]), &ledger(&["bays", "speed"], &[]), &hold(9)),
    );
    let bays = view.node(&id("bays")).expect("bays is in the tree");
    assert_eq!(
        unit_words(bays, 0.4),
        ("18 s".to_string(), "of 30 s".to_string(), Some(0.4))
    );
    let speed = view.node(&id("speed")).expect("speed is in the tree");
    assert_eq!(
        unit_words(speed, 0.4),
        ("30 s".to_string(), String::new(), None)
    );
}

fn place(node: &str, tier: CraftTierType, depth: u32, row: u32) -> ResearchNodePlace {
    ResearchNodePlace {
        node: id(node),
        tier,
        depth,
        row,
    }
}

/// A small tree: core, two T1 branches, T2 on both, and a T2 branch that
/// needs T2 and the first T1 branch.
fn small_tree() -> (
    Vec<ResearchNodePlace>,
    BTreeMap<ResearchNodeDesignId, Vec<ResearchNodeDesignId>>,
) {
    let places = vec![
        place("core", CraftTierType::T1, 0, 0),
        place("a", CraftTierType::T1, 1, 0),
        place("b", CraftTierType::T1, 1, 1),
        place("t2", CraftTierType::T2, 0, 0),
        place("c", CraftTierType::T2, 1, 0),
    ];
    let needs = [
        ("a", vec!["core"]),
        ("b", vec!["core"]),
        ("t2", vec!["a", "b"]),
        ("c", vec!["t2", "a"]),
    ]
    .into_iter()
    .map(|(node, needs)| (id(node), needs.into_iter().map(id).collect()))
    .collect();
    (places, needs)
}

fn small_layout() -> TreeLayout {
    let (places, needs) = small_tree();
    TreeLayout::new(&places, |node| needs.get(node).map_or(&[], Vec::as_slice))
}

fn chip_at(layout: &TreeLayout, node: &str) -> Vec2 {
    layout
        .chips
        .iter()
        .find(|chip| chip.node == id(node))
        .expect("the node has a chip")
        .at
}

#[test]
fn the_tree_reads_left_to_right_a_column_per_tier_and_depth_centred_on_the_tallest() {
    let layout = small_layout();
    let x = |node| chip_at(&layout, node).x;
    assert!(x("core") < x("a"));
    assert_eq!(x("a"), x("b"));
    assert!(x("b") < x("t2"));
    assert!(x("t2") < x("c"));
    let y = |node| chip_at(&layout, node).y;
    assert!(y("a") < y("b"));
    assert_eq!(y("core"), (y("a") + y("b")) / 2.0);
    assert_eq!(
        layout
            .heads
            .iter()
            .map(|head| (head.tier, head.x))
            .collect::<Vec<_>>(),
        vec![(CraftTierType::T1, x("core")), (CraftTierType::T2, x("t2"))]
    );
    assert_eq!(layout.size.x, x("c") + CHIP_W);
}

#[test]
fn each_need_links_its_right_edge_to_the_left_edge_of_each_node_that_needs_it() {
    let layout = small_layout();
    let mut pairs: Vec<(String, String)> = layout
        .links
        .iter()
        .map(|link| (link.need.to_string(), link.node.to_string()))
        .collect();
    pairs.sort();
    assert_eq!(
        pairs,
        [
            ("a", "c"),
            ("a", "t2"),
            ("b", "t2"),
            ("core", "a"),
            ("core", "b"),
            ("t2", "c")
        ]
        .map(|(need, node)| (need.to_string(), node.to_string()))
    );
    for link in &layout.links {
        let from = chip_at(&layout, link.need.as_str());
        let to = chip_at(&layout, link.node.as_str());
        let first = link.runs.first().expect("a link has runs");
        let last = link.runs.last().expect("a link has runs");
        assert_eq!(first.min.x, from.x + CHIP_W, "{link:?} starts at the need");
        assert_eq!(last.max.x, to.x, "{link:?} ends at the node");
        assert!(first.min.y > from.y && first.max.y < from.y + CHIP_H);
        assert!(last.min.y > to.y && last.max.y < to.y + CHIP_H);
        for pair in link.runs.windows(2) {
            assert!(
                !pair[0].intersect(pair[1]).is_empty() || pair[0].max == pair[1].min,
                "{link:?} runs touch"
            );
        }
    }
}
