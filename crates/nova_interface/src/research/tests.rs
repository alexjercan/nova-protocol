//! The Research pane's pure reads: node states and the player's research
//! against the controlled hull's hold.

use std::collections::{BTreeMap, BTreeSet};

use nova_gameplay::{prelude::*, test_support::test_items};
use nova_ship::prelude::*;

use super::*;
use crate::icons::InterfaceIcons;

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
        repeats: false,
        generation: ResearchGenerationType::Always { threshold: 0.0 },
    }
}

/// The root; `bays` (4 units) and `speed` (2 units, 10% faster crafting)
/// need it; `t2` needs both.
fn tree() -> GameResearchTree {
    GameResearchTree::new([
        node(
            "root",
            &[],
            1,
            vec![ResearchEffectType::ResearchTier(CraftTierType::T1)],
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

/// The player's research: `done`, `queue` and the units kept of `units`.
fn player(done: &[&str], queue: &[&str], units: &[(&str, u32)]) -> PlayerResearch {
    PlayerResearch {
        done: held(done).0,
        queue: queue.iter().map(|each| id(each)).collect(),
        units: units
            .iter()
            .map(|(each, count)| (id(each), *count))
            .collect(),
        ..PlayerResearch::default()
    }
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
fn each_node_reads_its_state_from_the_player_research_and_the_controlled_hold() {
    let tree = tree();
    let state = |research: &PlayerResearch, packs: u32, node: &str| {
        node_state(&tree, research, Some(&hold(packs)), &id(node))
    };
    let queued = player(&["root"], &["speed", "bays"], &[]);
    assert_eq!(state(&queued, 2, "root"), NodeStateType::Done);
    assert_eq!(state(&queued, 2, "speed"), NodeStateType::Running);
    assert_eq!(
        state(&queued, 1, "speed"),
        NodeStateType::Blocked,
        "a head short of a unit's packs waits"
    );
    assert_eq!(
        node_state(&tree, &queued, None, &id("speed")),
        NodeStateType::Blocked,
        "a head with no controlled hull waits"
    );
    assert_eq!(state(&queued, 2, "bays"), NodeStateType::Queued(2));
    assert_eq!(state(&queued, 2, "t2"), NodeStateType::Locked);
    let empty = player(&["root"], &[], &[]);
    assert_eq!(state(&empty, 2, "bays"), NodeStateType::Ready);
    assert_eq!(NodeStateType::Queued(2).place(), Some(2));
    assert_eq!(NodeStateType::Blocked.place(), Some(1));
    assert_eq!(NodeStateType::Ready.place(), None);
}

/// The view reads the player's units and queue against the controlled
/// hull's hold, and the bonuses of the player's held nodes.
#[test]
fn the_view_counts_the_queue_packs_and_the_player_bonuses() {
    let tree = tree();
    let view = player_research(
        &tree,
        Some(&hold(5)),
        &player(&["root", "speed"], &["bays", "t2"], &[("bays", 1)]),
    );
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

/// An effect that opens a recipe or a section hovers that item's or that
/// section's card over its recipe; a bonus hovers its node's description. A
/// pack hovers its card over its recipe, with no row of what the hold has.
#[test]
fn an_effect_hovers_what_it_opens_and_a_pack_hovers_its_card() {
    let recipe = |id: &str, output: &str| RecipeDesign {
        id: RecipeDesignId::from(id),
        inputs: vec![(ItemDesignId::from("IronPlate"), 2)],
        output: (ItemDesignId::from(output), 1),
        duration_secs: 8.0,
        station_fee_cr: 10,
        tier: CraftTierType::T2,
    };
    let recipes = GameRecipes::new([
        recipe("test/steel", "Steel"),
        recipe("test/pack", "ResearchPack"),
    ]);
    let sections = GameSections(vec![SectionConfig {
        base: BaseSectionConfig {
            id: "torpedo_bay".to_string(),
            name: "Torpedo bay".to_string(),
            build: BuildRecipe {
                credits: 100,
                parts: [("Panel".into(), 2)].into(),
                strip_yield: 0.5,
                strip_keep: None,
            },
            ..default()
        },
        kind: SectionKind::Hull(HullSectionConfig::default()),
    }]);
    let (tree, items, icons) = (
        GameResearchTree::new([
            node("root", &[], 1, Vec::new()),
            node(
                "steel",
                &["root"],
                1,
                vec![
                    ResearchEffectType::UnlockRecipe(RecipeDesignId::from("test/steel")),
                    ResearchEffectType::UnlockSectionWith {
                        section: "torpedo_bay".to_string(),
                        with: id("root"),
                    },
                    ResearchEffectType::Bonus {
                        stat: ResearchStatType::CraftTime,
                        percent: -10,
                    },
                ],
            ),
        ]),
        test_items(),
        InterfaceIcons::blank(),
    );
    let content = ResearchContent {
        tree: &tree,
        items: &items,
        recipes: &recipes,
        sections: &sections,
        icons: &icons,
    };
    let read = |card: &TooltipCard| {
        assert!(card.blocks.is_empty());
        let blocks: Vec<_> = card
            .recipes
            .iter()
            .map(|step| {
                let nova_ui::prelude::RecipePlanOutputType::Count(out) = &step.out else {
                    panic!("a research recipe has a counted output");
                };
                assert!(step.credit.is_none());
                assert!(step
                    .needs
                    .iter()
                    .all(|need| need.tally == nova_ui::prelude::RecipeTallyType::Count));
                let needs: Vec<_> = step
                    .needs
                    .iter()
                    .map(|need| (need.name.clone(), need.need))
                    .collect();
                (needs, out.name.clone())
            })
            .collect();
        (card.item.name.clone(), blocks)
    };
    let step = |need: &str, out: &str| {
        (
            out.to_string(),
            vec![(vec![(need.to_string(), 2)], out.to_string())],
        )
    };
    let effects: Vec<_> = content
        .effects(&id("steel"))
        .into_iter()
        .map(|effect| {
            let hover = match &effect.hover {
                EffectHoverType::Card(card) => Ok(read(card)),
                EffectHoverType::About { sheet, .. } => {
                    Err((sheet.title.clone(), sheet.about.clone()))
                }
            };
            (effect.label, effect.kind, hover)
        })
        .collect();
    assert_eq!(
        effects,
        [
            (
                "Steel".to_string(),
                "Recipe",
                Ok(step("Iron plate", "Steel"))
            ),
            (
                "Torpedo bay with root".to_string(),
                "Section",
                Ok(step("Panel", "Torpedo bay"))
            ),
            (
                "10% faster crafting".to_string(),
                "Bonus",
                Err((
                    "10% faster crafting".to_string(),
                    "steel for tests.".to_string()
                ))
            ),
        ]
    );
    assert_eq!(
        read(&content.pack_card(&pack())),
        step("Iron plate", "Research pack")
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
fn pack_rows_show_work_left_in_the_node_not_just_the_current_unit() {
    let tree = tree();
    let view = player_research(
        &tree,
        Some(&hold(9)),
        &player(&["root"], &["bays", "speed"], &[]),
    );
    let bays = view.node(&id("bays")).expect("bays is in the tree");
    assert_eq!(bays.left_secs(0.4), (bays.total as f32 - 0.4) * 30.0);
    let speed = view.node(&id("speed")).expect("speed is in the tree");
    assert_eq!(speed.left_secs(0.4), speed.total as f32 * 30.0);
}

#[test]
fn a_queued_research_time_explains_the_duration_it_inherits_from_the_queue() {
    let tree = GameResearchTree::new([
        node("root", &[], 1, vec![]),
        node(
            "speed",
            &["root"],
            1,
            vec![ResearchEffectType::Bonus {
                stat: ResearchStatType::ResearchTime,
                percent: -10,
            }],
        ),
        node("bays", &["root"], 4, vec![]),
    ]);
    let view = player_research(
        &tree,
        Some(&hold(9)),
        &player(&["root"], &["speed", "bays"], &[]),
    );
    let bays = view.node(&id("bays")).unwrap();
    assert_eq!(bays.left_secs(0.0), 108.0);
    let tip = bays.work_time_tip();
    assert!(tip.contains("Base: 30 s per unit"));
    assert!(tip.contains("Research duration: 0.90x (-10.0%)"));
    assert!(tip.contains("Effective: 27.00 s per unit"));
    assert!(tip.contains("4 remaining units: 108.00 s"));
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
fn each_need_links_to_the_left_edge_of_each_node_that_needs_it() {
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
        let need = Rect::from_corners(from, from + Vec2::new(CHIP_W, CHIP_H)).inflate(LINK_W);
        assert!(
            !first.intersect(need).is_empty(),
            "{link:?} starts at the need"
        );
        assert_eq!(last.max.x, to.x, "{link:?} ends at the node");
        assert!(last.min.y > to.y && last.max.y < to.y + CHIP_H);
        for pair in link.runs.windows(2) {
            assert!(
                !pair[0].intersect(pair[1]).is_empty() || pair[0].max == pair[1].min,
                "{link:?} runs touch"
            );
        }
    }
}
