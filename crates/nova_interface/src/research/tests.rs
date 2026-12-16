//! The Research pane's pure reads: node states and the player's research
//! against the controlled hull's hold.

use std::collections::{BTreeMap, BTreeSet};

use nova_gameplay::{prelude::*, test_support::test_items};
use nova_ship::prelude::*;

use super::*;
use crate::icons::InterfaceIcons;

fn pack() -> ItemDesignId {
    ItemDesignId::from("base/ResearchPack")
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
        needs: needs
            .iter()
            .map(|need| ResearchNodeDesignId::from(*need))
            .collect(),
        costs: if needs.is_empty() {
            Vec::new()
        } else {
            vec![ResearchCostLine {
                item: pack(),
                count: units * 2,
                duration_secs: 15.0,
            }]
        },
        effects,
        repeats: false,
        repeat_scale: None,
    }
}

/// The root; `bays` (4 units) and `speed` (2 units, 10% faster crafting)
/// need it; `t2` needs both.
fn tree() -> GameResearchTree {
    GameResearchTree::new([
        node("root", &[], 1, vec![]),
        node(
            "bays",
            &["root"],
            4,
            vec![ResearchEffectType::UnlockRecipe(
                format!("fixture/assemble_{}", "torpedo_bay")
                    .as_str()
                    .into(),
            )],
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
        progress: units
            .iter()
            .map(|(each, count)| (id(each), [(pack(), *count)].into()))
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
    assert_eq!(state(&queued, 1, "speed"), NodeStateType::Running);
    assert_eq!(
        state(&queued, 0, "speed"),
        NodeStateType::Blocked,
        "a head short of packs waits"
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
        &GameRecipes::default(),
        Some(&hold(5)),
        &player(&["root", "speed"], &["bays", "t2"], &[("bays", 2)]),
    );
    assert_eq!(view.queue, [id("bays"), id("t2")]);
    let bays = view.node(&id("bays")).expect("bays is in the tree");
    assert_eq!((bays.units, bays.total), (2, 8));
    assert_eq!(
        view.node(&id("speed")).map(|row| row.units),
        Some(4),
        "a done node reads all its units"
    );
    // Bays has 6 packs left, T2 has 4 packs left.
    assert_eq!(
        view.packs
            .iter()
            .map(|row| (row.have, row.queue))
            .collect::<Vec<_>>(),
        [(5, 10)]
    );
    assert!(view.bonuses.contains(&(ResearchStatType::CraftTime, -10)));
    assert!(view.bonuses.contains(&(ResearchStatType::StorageCap, 0)));
    // Bays: 6 packs * 15s = 90s remaining, half through one unit -> 75s; T2: 4 * 15s = 60s.
    let head = HeadProgress {
        fraction: 3.0 / 8.0,
        left_secs: 75.0,
    };
    assert_eq!(view.queue_secs(head), 135.0);
    assert_eq!(bays.fraction(head), 3.0 / 8.0);
}

/// An effect that opens a recipe or a section hovers that item's or that
/// section's card over its recipe; a bonus hovers its node's description. A
/// pack hovers its card over its recipe, with no row of what the hold has.
#[test]
fn an_effect_hovers_what_it_opens_and_a_pack_hovers_its_card() {
    let recipe = |id: &str, output: &str| RecipeDesign {
        id: RecipeDesignId::from(id),
        inputs: vec![(ItemDesignId::from("base/IronPlate"), 2)],
        output: RecipeOutput::Item(ItemDesignId::from(output), 1),
        duration_secs: Some(8.0),
    };
    let recipes = GameRecipes::new([
        recipe("test/steel", "base/Steel"),
        recipe("test/pack", "base/ResearchPack"),
        nova_gameplay::test_support::test_section_recipe("torpedo_bay", &[("base/Panel", 2)]),
    ]);
    let sections = GameSections(vec![SectionConfig {
        base: BaseSectionConfig {
            id: "torpedo_bay".to_string(),
            name: "Torpedo bay".to_string(),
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
                    ResearchEffectType::UnlockRecipe("fixture/assemble_torpedo_bay".into()),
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
                "Torpedo bay".to_string(),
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
        &GameRecipes::default(),
        Some(&hold(9)),
        &player(&["root"], &["bays", "speed"], &[]),
    );
    let head = HeadProgress {
        fraction: 0.4,
        left_secs: 72.0,
    };
    let bays = view.node(&id("bays")).expect("bays is in the tree");
    assert_eq!(
        bays.left_secs(head),
        72.0,
        "the running head reads its live time"
    );
    assert_eq!(bays.left_secs_base, 120.0, "8 packs at 15 s");
    let speed = view.node(&id("speed")).expect("speed is in the tree");
    assert_eq!(
        speed.left_secs(head),
        60.0,
        "a queued node reads its whole work"
    );
}

/// Each pack line of `view` spawned at `progress`, in order, with the text
/// of its time cell, if any, and the count of live work times.
fn pack_line_times(
    view: &ResearchDetailView,
    progress: HeadProgress,
) -> (Vec<Option<String>>, usize) {
    let mut app = App::new();
    app.add_message::<ResearchCommand>();
    let world = app.world_mut();
    let root = world.spawn(Node::default()).id();
    world
        .commands()
        .entity(root)
        .with_children(|panel| spawn_research_detail(panel, view, progress));
    world.flush();
    let texts = |entity: Entity| -> Vec<String> {
        let mut found = Vec::new();
        let mut stack = vec![entity];
        while let Some(each) = stack.pop() {
            found.extend(world.get::<Text>(each).map(|text| text.0.clone()));
            stack.extend(world.get::<Children>(each).into_iter().flatten());
        }
        found
    };
    // Only a pack line lays out as a grid in the detail panel.
    let mut lines = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if world
            .get::<Node>(entity)
            .is_some_and(|node| node.display == Display::Grid)
        {
            let cells: Vec<Entity> = world.get::<Children>(entity).unwrap().to_vec();
            assert_eq!(cells.len(), 2, "a pack line holds its need and a time cell");
            let time = texts(cells[1]);
            assert!(time.len() <= 1);
            lines.push(time.into_iter().next());
            continue;
        }
        let children = world.get::<Children>(entity).into_iter().flatten().rev();
        stack.extend(children);
    }
    let timed = world.query::<&ResearchPackTime>().iter(world).count();
    (lines, timed)
}

/// A node's pack rows all read the node's one time left, so the first row
/// alone carries it, whichever pack needs the most; a Done node and the
/// player's Packs rows read no time.
#[test]
fn only_the_first_pack_row_reads_the_node_time_left() {
    let tree = tree();
    let (items, recipes, sections, icons) = (
        test_items(),
        GameRecipes::new([]),
        GameSections(Vec::new()),
        InterfaceIcons::blank(),
    );
    let content = ResearchContent {
        tree: &tree,
        items: &items,
        recipes: &recipes,
        sections: &sections,
        icons: &icons,
    };
    let packs = |needs: &[u32]| -> Vec<PackNeed> {
        needs
            .iter()
            .map(|need| PackNeed {
                card: content.pack_card(&pack()),
                need: *need,
                have: 3,
            })
            .collect()
    };
    let view = player_research(
        &tree,
        &GameRecipes::default(),
        Some(&hold(9)),
        &player(&["root"], &["bays", "speed"], &[("bays", 1)]),
    );
    let head = HeadProgress {
        fraction: 0.4,
        left_secs: 78.0,
    };
    let detail = |node: &str, needs: &[u32]| {
        let row = view
            .node(&id(node))
            .expect("the node is in the tree")
            .clone();
        ResearchDetailView::Node(NodeDetail {
            row,
            moves: [false; 3],
            effects: Vec::new(),
            packs: packs(needs),
        })
    };
    let bays = view.node(&id("bays")).unwrap();
    assert_eq!(bays.state, NodeStateType::Running);
    assert_eq!(bays.left_secs(head), 78.0);
    assert_eq!(
        pack_line_times(&detail("bays", &[2, 8, 6]), head),
        (vec![Some("1:18".to_string()), None, None], 1),
        "the first row is not the largest need and still carries the one time"
    );
    assert_eq!(
        pack_line_times(&detail("speed", &[4]), head),
        (vec![Some("1:00".to_string())], 1),
        "a queued single row carries its whole time"
    );
    assert_eq!(pack_line_times(&detail("t2", &[]), head), (Vec::new(), 0));
    assert_eq!(view.node(&id("root")).unwrap().state, NodeStateType::Done);
    assert_eq!(
        pack_line_times(&detail("root", &[2, 5]), head),
        (Vec::new(), 0)
    );
    let player_view = ResearchDetailView::Player(view.clone(), packs(&[6, 8]));
    assert_eq!(pack_line_times(&player_view, head), (Vec::new(), 0));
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
        &GameRecipes::default(),
        Some(&hold(9)),
        &player(&["root"], &["speed", "bays"], &[]),
    );
    let bays = view.node(&id("bays")).unwrap();
    assert_eq!(bays.left_secs(HeadProgress::default()), 108.0);
    let tip = bays.work_time_tip();
    assert!(tip.contains("Base: 120.00 s of parallel pack work"));
    assert!(tip.contains("Research duration: 0.90x (-10.0%)"));
    assert!(tip.contains("Effective: 108.00 s"));
    assert!(tip.contains("8 remaining units: 108.00 s"));
}

fn place(node: &str, band: usize, depth: u32, row: u32) -> ResearchNodePlace {
    ResearchNodePlace {
        node: id(node),
        band,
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
        place("core", 0, 0, 0),
        place("a", 0, 1, 0),
        place("b", 0, 1, 1),
        place("t2", 1, 0, 0),
        place("c", 1, 1, 0),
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
            .map(|head| (head.band, head.x))
            .collect::<Vec<_>>(),
        vec![(0, x("core")), (1, x("t2"))]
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

/// The pane's tree: the root; bays (4 units), speed (2), armor and scan
/// need it, scan 10% faster crafting; t2 needs bays and speed and costs
/// steel, so it lands in the complexity 1 band of [`pane_recipes`].
fn pane_tree() -> GameResearchTree {
    GameResearchTree::new(pane_nodes())
}

fn pane_nodes() -> Vec<ResearchNodeDesign> {
    vec![
        node("root", &[], 1, Vec::new()),
        node("bays", &["root"], 4, Vec::new()),
        node("speed", &["root"], 2, Vec::new()),
        node("armor", &["root"], 1, Vec::new()),
        node(
            "scan",
            &["root"],
            1,
            vec![ResearchEffectType::Bonus {
                stat: ResearchStatType::CraftTime,
                percent: -10,
            }],
        ),
        ResearchNodeDesign {
            costs: vec![ResearchCostLine {
                item: ItemDesignId::from("base/Steel"),
                count: 4,
                duration_secs: 15.0,
            }],
            ..node("t2", &["bays", "speed"], 2, Vec::new())
        },
    ]
}

/// One recipe: steel from iron plate, so steel has complexity 1.
fn pane_recipes() -> GameRecipes {
    GameRecipes::new([RecipeDesign {
        id: RecipeDesignId::from("test/steel"),
        inputs: vec![(ItemDesignId::from("base/IronPlate"), 2)],
        output: RecipeOutput::Item(ItemDesignId::from("base/Steel"), 1),
        duration_secs: Some(8.0),
    }])
}

/// The Research pane's own view systems and body, open on `tree` with the
/// player's `research`, the controlled hull holding 5 packs.
fn pane_app(tree: GameResearchTree, research: PlayerResearch) -> App {
    use bevy::{ecs::system::RunSystemOnce, state::app::StatesPlugin};

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    app.insert_state(PauseStates::Interface);
    app.insert_resource(InterfacePaneType::Research);
    app.insert_resource(InterfaceIcons::blank());
    app.insert_resource(test_items());
    app.insert_resource(pane_recipes());
    app.insert_resource(GameSections(Vec::new()));
    app.insert_resource(tree);
    app.insert_resource(research);
    app.init_resource::<ResearchRuntime>();
    nova_gameplay::test_support::show_every_interface_feature(&mut app);
    app.add_message::<ResearchCommand>();
    app.add_systems(Update, (update_research_view, sync_research_runs).chain());
    app.world_mut()
        .run_system_once(|mut commands: Commands| {
            commands.spawn(Node::default()).with_children(research_body);
        })
        .expect("the body spawns");
    app.world_mut()
        .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker, hold(5)));
    app.update();
    app.update();
    app
}

/// The pane's block of the player view.
fn research_export(app: &mut App) -> crate::observe::ResearchPaneView {
    crate::observe::observe_pane(app.world_mut())
        .expect("the Research pane is shown")
        .research
        .expect("the Research block")
}

/// The node named `name`, if the pane drew one.
fn drawn(app: &mut App, name: &str) -> Option<Entity> {
    app.world_mut()
        .query::<(Entity, &Name)>()
        .iter(app.world())
        .find_map(|(entity, each)| (each.as_str() == name).then_some(entity))
}

/// Pick `node`, or nothing, and let the pane rebuild.
fn pick(app: &mut App, node: Option<&str>) {
    app.world_mut().resource_mut::<ResearchRuntime>().picked = node.map(id);
    app.update();
}

/// The player view's Research block is what the pane drew: the band heads,
/// each chip with its state, bar and drawn needs, the Queue overlay with
/// its work time, and the player's Bonuses and Packs; then a picked Ready
/// node with Research, and a picked queued node with Cancel, First, Up and
/// Down.
#[test]
fn the_research_export_reads_the_tree_queue_and_detail_as_drawn() {
    use crate::observe::{
        FactView, ProductionNeedView, ResearchChipView, ResearchEffectView, ResearchNodeDetailView,
        ResearchQueueView, ResearchTierView, VerbView,
    };

    // Bays runs with 12 s of its 8 x 15 s pack line banked: 108 s left.
    let mut app = pane_app(
        pane_tree(),
        PlayerResearch {
            head_banked: [(pack(), 12.0)].into(),
            ..player(&["root"], &["bays", "speed", "armor"], &[])
        },
    );
    let research = research_export(&mut app);
    assert_eq!(
        research.tiers,
        [("Complexity 0", "1 / 5"), ("Complexity 1", "0 / 1")].map(|(tier, done)| {
            ResearchTierView {
                tier: tier.to_string(),
                done: done.to_string(),
            }
        })
    );
    let chips: Vec<_> = research
        .nodes
        .iter()
        .map(|node| {
            (
                node.chip.chip.as_str(),
                node.chip.name.as_str(),
                node.tier.as_str(),
                node.chip.state.as_str(),
                node.chip.bar,
                node.chip.picked,
                node.needs.clone(),
            )
        })
        .collect();
    let needs = |names: &[&str]| names.iter().map(ToString::to_string).collect::<Vec<_>>();
    // The layout orders a column by node id.
    assert_eq!(
        chips,
        [
            (
                "ResearchNode-root",
                "root",
                "Complexity 0",
                "Done",
                false,
                false,
                needs(&[])
            ),
            (
                "ResearchNode-armor",
                "armor",
                "Complexity 0",
                "Queued 3",
                false,
                false,
                needs(&["root"])
            ),
            (
                "ResearchNode-bays",
                "bays",
                "Complexity 0",
                "Running",
                true,
                false,
                needs(&["root"])
            ),
            (
                "ResearchNode-scan",
                "scan",
                "Complexity 0",
                "Ready",
                false,
                false,
                needs(&["root"])
            ),
            (
                "ResearchNode-speed",
                "speed",
                "Complexity 0",
                "Queued 2",
                false,
                false,
                needs(&["root"])
            ),
            (
                "ResearchNode-t2",
                "t2",
                "Complexity 1",
                "Locked",
                false,
                false,
                needs(&["bays", "speed"])
            ),
        ]
    );
    for node in &research.nodes {
        drawn(&mut app, &node.chip.chip).expect("the chip is drawn");
    }
    let queue_chip = |node: &str, state: &str, bar, picked| ResearchChipView {
        chip: format!("{RESEARCH_QUEUE_PREFIX}{node}"),
        name: node.to_string(),
        state: state.to_string(),
        bar,
        picked,
    };
    // 108 s of bays, 60 s of speed and 30 s of armor.
    assert_eq!(
        research.queue,
        Some(ResearchQueueView {
            work_time: "3:18".to_string(),
            nodes: vec![
                queue_chip("bays", "Running", true, false),
                queue_chip("speed", "Queued 2", false, false),
                queue_chip("armor", "Queued 3", false, false),
            ],
        })
    );
    for chip in &research.queue.as_ref().expect("the queue shows").nodes {
        drawn(&mut app, &chip.chip).expect("the queue chip is drawn");
    }
    let shown: Vec<String> = app
        .world_mut()
        .query_filtered::<&Text, With<ResearchQueueTime>>()
        .iter(app.world())
        .map(|text| text.0.clone())
        .collect();
    assert_eq!(shown, ["3:18"], "the overlay prints its work time");
    let player = research.player.expect("nothing picked shows the player's");
    assert!(research.picked.is_none());
    assert_eq!(
        player.bonuses.first(),
        Some(&FactView {
            label: "Crafting time".to_string(),
            value: "0 %".to_string(),
            unit: String::new(),
            note: String::new(),
        })
    );
    assert_eq!(player.bonuses.len(), ResearchStatType::ALL.len());
    assert_eq!(player.warning, None);
    // The queue spends 8 + 4 + 2 packs; the hold has 5. The tree's other
    // cost item, t2's steel, lists with nothing queued against it.
    assert_eq!(
        player.packs,
        [
            ProductionNeedView {
                item: "Research pack".to_string(),
                need: 14,
                have: Some(5),
            },
            ProductionNeedView {
                item: "Steel".to_string(),
                need: 0,
                have: None,
            },
        ]
    );

    pick(&mut app, Some("scan"));
    let research = research_export(&mut app);
    assert!(research.player.is_none());
    let picked: Vec<&str> = research
        .nodes
        .iter()
        .filter(|node| node.chip.picked)
        .map(|node| node.chip.name.as_str())
        .collect();
    assert_eq!(picked, ["scan"]);
    let pack = |need| ProductionNeedView {
        item: "Research pack".to_string(),
        need,
        have: None,
    };
    assert_eq!(
        research.picked,
        Some(ResearchNodeDetailView {
            name: "scan".to_string(),
            state: "Ready".to_string(),
            level: None,
            packs: vec![pack(2)],
            work_time: Some("0:30".to_string()),
            progress: "0 %".to_string(),
            verb: VerbView::gated(
                "Research",
                RESEARCH_START.to_string(),
                &VerbGate::Ready,
                String::new()
            ),
            moves: Vec::new(),
            effects: vec![ResearchEffectView {
                label: "10% faster crafting".to_string(),
                kind: "Bonus",
            }],
        })
    );
    drawn(&mut app, RESEARCH_START).expect("Research is drawn");
    assert!(drawn(&mut app, RESEARCH_FIRST).is_none());

    pick(&mut app, Some("speed"));
    let research = research_export(&mut app);
    let queue = research.queue.expect("the queue shows");
    assert_eq!(
        queue
            .nodes
            .iter()
            .map(|chip| chip.picked)
            .collect::<Vec<_>>(),
        [false, true, false]
    );
    let ready = |verb, name: &str| {
        VerbView::gated(verb, name.to_string(), &VerbGate::Ready, String::new())
            .expect("a ready verb shows")
    };
    assert_eq!(
        research.picked,
        Some(ResearchNodeDetailView {
            name: "speed".to_string(),
            state: "Queued 2".to_string(),
            level: None,
            packs: vec![pack(4)],
            work_time: Some("1:00".to_string()),
            progress: "0 %".to_string(),
            verb: Some(ready("Cancel", RESEARCH_CANCEL)),
            moves: vec![
                ready("First", RESEARCH_FIRST),
                ready("Up", RESEARCH_UP),
                ready("Down", RESEARCH_DOWN),
            ],
            effects: Vec::new(),
        })
    );
    for name in [RESEARCH_CANCEL, RESEARCH_FIRST, RESEARCH_UP, RESEARCH_DOWN] {
        drawn(&mut app, name).unwrap_or_else(|| panic!("{name} is drawn"));
    }
    let work: Vec<String> = app
        .world_mut()
        .query_filtered::<&Text, With<ResearchPackTime>>()
        .iter(app.world())
        .map(|text| text.0.clone())
        .collect();
    assert_eq!(work, ["1:00"], "the first pack row prints the work time");
}

/// A queued node the merged tree lacks draws no chip, so the export names
/// it nowhere; a need in a later column draws no link, so it is no need.
#[test]
fn a_node_the_tree_does_not_draw_is_nowhere_in_the_research_export() {
    let mut nodes = pane_nodes();
    nodes.push(node("probe", &["t2"], 1, Vec::new()));
    let mut app = pane_app(
        GameResearchTree::new(nodes),
        player(&["root"], &["bays", "ghost"], &[("ghost", 1)]),
    );
    assert!(
        drawn(&mut app, "ResearchQueue-ghost").is_none(),
        "no ghost chip"
    );
    let research = research_export(&mut app);
    let queue = research.queue.as_ref().expect("the queue shows");
    assert_eq!(
        queue
            .nodes
            .iter()
            .map(|chip| chip.name.as_str())
            .collect::<Vec<_>>(),
        ["bays"]
    );
    let probe = research
        .nodes
        .iter()
        .find(|node| node.chip.name == "probe")
        .expect("probe is drawn");
    assert!(probe.needs.is_empty(), "no link from t2: {probe:?}");
    let text = ron::to_string(&research).expect("the export serializes");
    assert!(!text.contains("ghost"), "no ghost: {text}");
}
