//! research_sandbox: the Research tab by hand, docked at a station you do
//! not own, with two stations you own and your research queue.
//!
//! The void is `shared/ships_stations_void.rs`'s full cast, whose module doc
//! lists the DISCLOSED FIXTURE STATE, with this example's research on top:
//!
//! - your research holds the tree's root, Point Defence, Twin PDC,
//!   Structural parts and Gear parts ([`DONE`]), and queues nothing;
//! - your tender takes [`PACKS`] Research packs into its hold: enough for
//!   Steel to run, short of the whole queue;
//! - HOME, a station you own 4 km off, holds the tree's root only at
//!   advancement 0, so it is T1;
//! - OUTPOST, a station you own 7 km off, holds the tree's root only at
//!   advancement 0, so it is T1.
//!
//! What to try:
//!
//! 1. `Tab`, then the Research tab. The tree reads left to right under its Complexity heads, a line from each need
//!    into each node that needs it; the nodes you hold read Done;
//! 2. pick Steel and press Research: it queues and runs on the play clock,
//!    each unit paid from the tender's hold, its bar fills and the Queue overlay over the tree's foot
//!    counts its Work time down. Pick Ammo Craft Speed I and press Research;
//! 3. pick T2 metallurgy: it is Locked, and the Research head reads
//!    Research queues Electronics, then T2 metallurgy. First
//!    on T2 metallurgy moves it ahead of Ammo Craft Speed I with Electronics;
//!    Up and Down move it one place, and a move with no place to go is
//!    disabled. Cancel takes a node out and keeps its units;
//! 4. click the picked node again: the panel shows your research, its
//!    Bonuses and its Packs: a full-width row per pack with what the queue
//!    needs as `xN`, red where the tender is short, its hover the pack's
//!    item card and recipe;
//! 5. on the Stations tab, HOME's hub lists its Credits, Production,
//!    Inventory and Ships, with no Research section and no craft tier;
//!    HOME still holds the tree's root alone at T1: your research is no
//!    station's.
//!
//! ```text
//! nix develop --command cargo run --example research_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk shoots the tree with nothing picked at its left end
//! (`research-tree.png`) and panned to its right end
//! (`research-tree-right.png`), queues the three nodes by their buttons,
//! checks the queue after
//! Research and First, and shoots `research-node.png` and, in the Hardware
//! theme, `research-node-hardware.png` with `NOVA_CAPTURE=1`. Then it
//! clears the pick, checks the research panel, shoots
//! `research-panel-hardware.png` and `research-panel.png`, checks HOME's
//! hub on Stations for its sections and no Research section or craft tier,
//! checks HOME's own research and tier, shoots the hub as
//! `research-hub.png`, and exits.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/ships_stations_void.rs"]
mod ships_stations_void;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;
use ships_stations_void::{body_id, books, staged, Staging, HOME_ID, OUTPOST_ID};

#[derive(Parser)]
#[command(name = "research_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "The Research tab by hand: your research queue, paid from the tender's hold",
    long_about = None
)]
struct Cli;

/// The Research packs the tender takes into its hold: Steel runs, the
/// whole queue is short.
const PACKS: u32 = 5;
/// The nodes your research holds, with what they need.
const DONE: [&str; 3] = ["base/twin_pdc", "base/structural_parts", "base/gear_parts"];

/// The research staging is done.
#[derive(Resource, Default, Debug)]
struct ResearchStaging(bool);

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(ships_stations_void::full_plugin)
        .build();
    app.init_resource::<ResearchStaging>();
    app.add_systems(
        Update,
        stage_the_research.run_if(in_state(GameStates::Playing)),
    );
    if std::env::var_os("NOVA_AUTOPILOT").is_none() {
        app.add_plugins(
            nova_protocol::nova_debug::diagnostics::DiagnosticsHintPlugin::new(
                "Tab, then Research: your tree and research queue.",
            ),
        );
    } else {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.add_plugins(smoke::script());
    app.run()
}

/// Once the void's books are set: drop HOME's and OUTPOST's research to the
/// root and their advancement to 0, give the tender its packs, and set your
/// research to [`DONE`].
fn stage_the_research(world: &mut World) {
    let booked = world
        .get_resource::<Staging>()
        .is_some_and(|staging| staging.booked);
    if world.resource::<ResearchStaging>().0 || !booked || books(world, OUTPOST_ID).is_none() {
        return;
    }
    let (Some(home), Some(outpost)) = (staged(world, HOME_ID), staged(world, OUTPOST_ID)) else {
        return;
    };
    world.resource_mut::<ResearchStaging>().0 = true;
    let tree = world.resource::<GameResearchTree>().clone();
    let root: std::collections::BTreeSet<ResearchNodeDesignId> = [tree
        .starting_nodes()
        .next()
        .expect("research_sandbox: the merged tree has a root")
        .id
        .clone()]
    .into();
    // The section list follows the set, as the spawn derives it.
    let sections = tree.sections(world.resource::<GameRecipes>(), &root);
    for station in [home, outpost] {
        world.entity_mut(station).insert((
            StationBuilds(sections.clone()),
            StationResearch(root.clone()),
            StationAdvancement(0.0),
        ));
    }
    let mut research = PlayerResearch::new(&tree, &[]);
    for node in DONE {
        research.done.extend(tree.closure(&node.into()));
    }
    world.insert_resource(research);
    let items = world.resource::<GameItems>().clone();
    let tender = world
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .single(world)
        .expect("research_sandbox: you fly the tender");
    world
        .get_mut::<ShipInventory>(tender)
        .expect("research_sandbox: the tender has a hold")
        .add(&items, &"base/ResearchPack".into(), PACKS);
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            pane::InterfacePaneType,
            research::prelude::{
                ResearchRuntime, RESEARCH_DETAIL, RESEARCH_DOWN, RESEARCH_FIRST,
                RESEARCH_QUEUE_PREFIX, RESEARCH_START, RESEARCH_TREE_VIEW,
            },
            stations::prelude::{
                StationPickType, StationsRuntime, STATIONS_DETAIL, STATIONS_SHOW_PRODUCTION,
            },
        },
    };
    use nova_ui::theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID};

    use super::*;

    /// Seconds the walk gives the void to load, land, dock and hire.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a pane gets to settle before its check and its shot.
    const SETTLE_FRAMES: u32 = 20;
    /// Frames a theme switch gets to repaint.
    const THEME_FRAMES: u32 = 30;
    /// The nodes the walk queues, in press order.
    const STEEL: &str = "base/steel_smelting";
    const AMMO: &str = "base/ammo_time_1";
    const ELECTRONICS: &str = "base/electronics";
    const T2: &str = "base/t2_metallurgy";
    /// The frames the walk shoots.
    const NODE_SHOT: &str = "research-node.png";
    const NODE_HARDWARE_SHOT: &str = "research-node-hardware.png";
    const PANEL_HARDWARE_SHOT: &str = "research-panel-hardware.png";
    const PANEL_SHOT: &str = "research-panel.png";
    const HUB_SHOT: &str = "research-hub.png";
    const TREE_SHOT: &str = "research-tree.png";
    const TREE_RIGHT_SHOT: &str = "research-tree-right.png";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// Your research queue, as ids.
    fn queue(world: &World) -> Vec<String> {
        world
            .get_resource::<PlayerResearch>()
            .map_or_else(Vec::new, |research| {
                research.queue.iter().map(ToString::to_string).collect()
            })
    }

    /// The research is staged and the full cast stands.
    fn research_stands(world: &World) -> bool {
        world
            .get_resource::<Staging>()
            .is_some_and(|staging| staging.docked && staging.hired)
            && world.resource::<ResearchStaging>().0
    }

    /// The texts of every span under the node named `name`, in tree order.
    fn texts_under(world: &mut World, name: &str) -> Vec<String> {
        let mut named = world.query::<(Entity, &Name)>();
        let Some(root) = named
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
        else {
            return Vec::new();
        };
        let mut stack = vec![root];
        let mut out = Vec::new();
        while let Some(entity) = stack.pop() {
            if let Some(text) = world.get::<Text>(entity) {
                out.push(text.0.clone());
            }
            if let Some(span) = world.get::<TextSpan>(entity) {
                out.push(span.0.clone());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        out
    }

    /// The button named `name` is up and live.
    fn live(world: &mut World, name: &str) -> bool {
        let mut buttons = world.query::<(&Name, Has<bevy::ui::InteractionDisabled>)>();
        buttons
            .iter(world)
            .any(|(each, disabled)| each.as_str() == name && !disabled)
    }

    /// Show the Research tab with `node` picked.
    fn pick(world: &mut World, node: Option<&str>) {
        world.resource_mut::<ResearchRuntime>().picked = node.map(ResearchNodeDesignId::from);
        station_void::open_pane(world, InterfacePaneType::Research);
    }

    /// The detail panel reads `word`.
    fn detail_reads(world: &mut World, word: &str) -> bool {
        texts_under(world, RESEARCH_DETAIL)
            .iter()
            .any(|text| text.eq_ignore_ascii_case(word))
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        AutopilotPlugin::<GameStates>::new()
            .step("research sandbox: load the void, dock and stage the research")
            .enter(GameStates::Loading)
            .until(when(research_stands))
            .diagnose(|world| {
                format!(
                    "{:?}, {:?}",
                    world.get_resource::<Staging>(),
                    world.get_resource::<ResearchStaging>()
                )
            })
            .deadline(LOAD_SECS)
            .add()
            .step("research sandbox: open the Research tab with nothing picked")
            .on_enter(|world: &mut World| pick(world, None))
            .until(ui_node_present(RESEARCH_TREE_VIEW))
            .deadline(BEAT_SECS)
            .add()
            .step("research sandbox: settle the tree")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("research sandbox: shoot the tree's left end")
            .on_enter(|world: &mut World| shoot(world, TREE_SHOT))
            .until(shot_written(TREE_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("research sandbox: pan the tree to its right end")
            .on_enter(|world: &mut World| {
                let mut views = world.query::<(&Name, &mut ScrollPosition)>();
                for (name, mut scroll) in views.iter_mut(world) {
                    if name.as_str() == RESEARCH_TREE_VIEW {
                        // Layout clamps the pan to the tree's right end.
                        scroll.0.x = f32::MAX;
                    }
                }
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("research sandbox: shoot the tree's right end")
            .on_enter(|world: &mut World| shoot(world, TREE_RIGHT_SHOT))
            .until(shot_written(TREE_RIGHT_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("research sandbox: open the Research tab on Steel")
            .on_enter(|world: &mut World| pick(world, Some(STEEL)))
            .until(ui_node_present(RESEARCH_START))
            .deadline(BEAT_SECS)
            .add()
            .step("research sandbox: settle Steel")
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "research sandbox: Research Steel",
                RESEARCH_START,
                when(|world| queue(world) == [STEEL]),
                BEAT_SECS,
            )
            .step("research sandbox: pick Ammo Craft Speed I")
            .on_enter(|world: &mut World| pick(world, Some(AMMO)))
            .until(ui_node_present(RESEARCH_START))
            .deadline(BEAT_SECS)
            .add()
            .step("research sandbox: settle Ammo Craft Speed I")
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "research sandbox: Research Ammo Craft Speed I",
                RESEARCH_START,
                when(|world| queue(world) == [STEEL, AMMO]),
                BEAT_SECS,
            )
            .step("research sandbox: pick T2 metallurgy")
            .on_enter(|world: &mut World| pick(world, Some(T2)))
            .until(ui_node_present(RESEARCH_START))
            .deadline(BEAT_SECS)
            .add()
            .step("research sandbox: settle T2 metallurgy")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("research sandbox: check the Locked node")
            .on_enter(|world: &mut World| {
                for word in ["Locked", "Effects"] {
                    assert!(
                        detail_reads(world, word),
                        "research_sandbox: T2 metallurgy's detail reads {word}: {:?}",
                        texts_under(world, RESEARCH_DETAIL)
                    );
                }
                assert!(!texts_under(world, RESEARCH_DETAIL)
                    .iter()
                    .any(|text| text.starts_with("Queue +")));
                info!(
                    "research_sandbox: PASS a Locked node shows its effects without a queue count"
                );
            })
            .until(frames(1))
            .add()
            .click_named(
                "research sandbox: Research T2 metallurgy",
                RESEARCH_START,
                when(|world| queue(world) == [STEEL, AMMO, ELECTRONICS, T2]),
                BEAT_SECS,
            )
            .step("research sandbox: Research queued the prerequisite first")
            .on_enter(|_: &mut World| {
                info!(
                    "research_sandbox: PASS Research on a Locked node queues Electronics, then \
                     T2 metallurgy"
                );
            })
            .until(ui_node_present(RESEARCH_FIRST))
            .deadline(BEAT_SECS)
            .add()
            .step("research sandbox: settle the queued node")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("research sandbox: Down has no place to go")
            .on_enter(|world: &mut World| {
                assert!(
                    !live(world, RESEARCH_DOWN),
                    "research_sandbox: Down is disabled on the last node"
                );
                assert!(
                    live(world, RESEARCH_FIRST),
                    "research_sandbox: First is live on the last node"
                );
                info!("research_sandbox: PASS Down is disabled on the last queued node");
            })
            .until(frames(1))
            .add()
            .click_named(
                "research sandbox: First on T2 metallurgy",
                RESEARCH_FIRST,
                when(|world| queue(world) == [STEEL, ELECTRONICS, T2, AMMO]),
                BEAT_SECS,
            )
            .step("research sandbox: settle First")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("research sandbox: check the queue and shoot")
            .on_enter(|world: &mut World| {
                info!(
                    "research_sandbox: PASS First moves T2 metallurgy ahead of Ammo Craft Speed I with \
                     its prerequisites"
                );
                let queue: Vec<String> = [STEEL, ELECTRONICS, T2, AMMO]
                    .into_iter()
                    .map(|node| format!("{RESEARCH_QUEUE_PREFIX}{node}"))
                    .collect();
                for name in &queue {
                    assert!(
                        !texts_under(world, name).is_empty(),
                        "research_sandbox: the Queue overlay holds {name}"
                    );
                }
                assert!(
                    detail_reads(world, "Queued 3"),
                    "research_sandbox: T2 metallurgy reads Queued 3: {:?}",
                    texts_under(world, RESEARCH_DETAIL)
                );
                let work = ui_node_rect(world, "ResearchPackWorkTime")
                    .expect("the pack work time is laid out");
                let panel = ui_node_rect(world, RESEARCH_DETAIL).expect("the detail is laid out");
                assert!(work.min.x >= panel.min.x && work.max.x <= panel.max.x);
                assert_eq!(texts_under(world, "ResearchPackWorkTime"), ["20:00"]);
                info!("research_sandbox: PASS the Queue overlay, chip and visible pack work time");
                shoot(world, NODE_SHOT);
            })
            .until(shot_written(NODE_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("research sandbox: switch to the Hardware theme")
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = HARDWARE_THEME_ID.to_string();
            })
            .until(frames(THEME_FRAMES))
            .add()
            .step("research sandbox: shoot the node in Hardware")
            .on_enter(|world: &mut World| shoot(world, NODE_HARDWARE_SHOT))
            .until(shot_written(NODE_HARDWARE_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("research sandbox: clear the pick")
            .on_enter(|world: &mut World| pick(world, None))
            .until(when(|world| {
                world
                    .get_resource::<ResearchRuntime>()
                    .is_some_and(|runtime| runtime.picked.is_none())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("research sandbox: settle the research panel")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("research sandbox: check the research panel and shoot Hardware")
            .on_enter(|world: &mut World| {
                for word in ["Research", "Bonuses", "Packs", "Research pack"] {
                    assert!(
                        detail_reads(world, word),
                        "research_sandbox: the research panel reads {word}: {:?}",
                        texts_under(world, RESEARCH_DETAIL)
                    );
                }
                for word in ["Owned", "Done", "Time"] {
                    assert!(
                        !detail_reads(world, word),
                        "research_sandbox: the research panel drops {word}: {:?}",
                        texts_under(world, RESEARCH_DETAIL)
                    );
                }
                info!("research_sandbox: PASS the research panel reads Bonuses and Packs");
                shoot(world, PANEL_HARDWARE_SHOT);
            })
            .until(shot_written(PANEL_HARDWARE_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("research sandbox: switch to the Phosphor theme")
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
            })
            .until(frames(THEME_FRAMES))
            .add()
            .step("research sandbox: shoot the research panel in Phosphor")
            .on_enter(|world: &mut World| shoot(world, PANEL_SHOT))
            .until(shot_written(PANEL_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("research sandbox: open HOME's hub")
            .on_enter(|world: &mut World| {
                world.resource_mut::<StationsRuntime>().picked =
                    Some(StationPickType::Owned(body_id(HOME_ID)));
                station_void::open_pane(world, InterfacePaneType::Stations);
            })
            .until(ui_node_present(STATIONS_SHOW_PRODUCTION))
            .deadline(BEAT_SECS)
            .add()
            .step("research sandbox: settle the hub")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("research sandbox: check HOME's hub and shoot")
            .on_enter(|world: &mut World| {
                let hub = texts_under(world, STATIONS_DETAIL);
                for word in ["HOME", "Credits", "Production", "Inventory", "Ships"] {
                    assert!(
                        hub.iter().any(|text| text.eq_ignore_ascii_case(word)),
                        "research_sandbox: HOME's hub reads {word}: {hub:?}"
                    );
                }
                for word in ["Research", "Show in Research", "Craft tier"] {
                    assert!(
                        !hub.iter().any(|text| text.eq_ignore_ascii_case(word)),
                        "research_sandbox: HOME's hub has no {word}: {hub:?}"
                    );
                }
                let home = staged(world, HOME_ID).expect("research_sandbox: HOME stands");
                let root = world
                    .resource::<GameResearchTree>()
                    .starting_nodes()
                    .next()
                    .expect("research_sandbox: the merged tree has a root")
                    .id
                    .clone();
                let held = &world
                    .get::<StationResearch>(home)
                    .expect("research_sandbox: HOME holds research")
                    .0;
                assert!(
                    held.len() == 1 && held.contains(&root),
                    "research_sandbox: HOME holds the root alone: {held:?}"
                );
                let advancement = world
                    .get::<StationAdvancement>(home)
                    .expect("research_sandbox: HOME has an advancement")
                    .0;
                assert_eq!(
                    advancement, 0.0,
                    "research_sandbox: HOME stays at zero advancement"
                );
                info!(
                    "research_sandbox: PASS HOME's hub lists its sections with no Research or \
                     craft tier, and HOME holds the root alone at T1"
                );
                shoot(world, HUB_SHOT);
            })
            .until(shot_written(HUB_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}
