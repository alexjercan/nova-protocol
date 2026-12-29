//! inventory_sandbox: the Inventory tab by hand, its item and Craft lists,
//! docked at SHOP, a station you do not own, with HOME, a station you own,
//! 4 km off.
//!
//! The void is `shared/ships_stations_void.rs`, whose module doc lists the
//! DISCLOSED FIXTURE STATE, with this example's hold on top: once docked,
//! [`HOLD`] goes into the tender's hold, each stack as far as the hold has
//! room.
//!
//! What to try:
//!
//! 1. `Tab`, then the Inventory tab: Your ship, the Target and Craft stand
//!    side by side, each row an icon, a name and `xN`, its figures in its
//!    hover. The Target select in the Target's head picks SHOP Market, SHOP
//!    Storage or HOME. A filter changes the rows of every list. With nothing
//!    picked, the detail shows your ship's name and hull class over one row
//!    per category with its items, weight and value;
//! 2. pick a row: the detail shows the item's identity box with its Ref
//!    price, then the heading and its action on one row, followed by the
//!    amount row, price and Weight. At SHOP
//!    Market an own row sells and a Market row buys; at SHOP Storage they
//!    Give and Take. HOME reads only: its rows offer nothing. A click on a
//!    list's area under its rows clears the pick;
//! 3. a Craft row: the recipes SHOP crafts at T2, In progress and the Craft
//!    panel: the authored recipe, Craft and the amount row, then the totals
//!    and plan (Frame from the hold's ore is two steps). Max stops at
//!    what the hold has room for;
//! 4. press `D` to undock, fly to HOME and dock: every verb there is Give or
//!    Take, never Sell or Buy, and no credits move.
//!
//! ```text
//! nix develop --command cargo run --example inventory_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then the hold
//! waits empty until the walk has checked the hold summary with nothing
//! picked, and a smoke walk checks the summary of the stocked hold, the
//! Target list, the Sell and Buy verbs, Give to SHOP
//! Storage, a filter, the read-only HOME Target and the Craft list at SHOP,
//! then undocks, docks at HOME and checks Give and Take with a Give that
//! moves no credits. Before it leaves SHOP, it reads the queue under the
//! item detail, cancels both chains there with the pointer and finds the
//! detail filling the column over the empty queue; it wheels the detail and the
//! queue apart where one overflows. With
//! `NOVA_CAPTURE=1` it shoots `hold-empty.png`, `hold-full.png`,
//! `hold-picked.png`, `inventory-items.png`, `inventory-craft-one.png`,
//! `inventory-craft-max.png`, `inventory-craft.png`,
//! `inventory-items-queue.png`, `inventory-items-cancel.png`,
//! `inventory-items-empty.png` and
//! `inventory-owned.png`, each again in the Hardware theme
//! (`-hardware.png`), and exits.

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
use ships_stations_void::{staged, Staging, HOME_ID};

#[derive(Parser)]
#[command(name = "inventory_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "The Inventory tab by hand: Your ship, Target and Craft lists at a trader, Give and Take at your own station",
    long_about = None
)]
struct Cli;

/// The fixture hold, put aboard once docked, each stack as far as it fits:
/// 257 kg of the tender's 300 kg, in every category but Food and
/// Contraband, so the hold summary's category table shows both counts and
/// dim zero rows.
/// No Iron plate is aboard, so a Frame refines the Iron ore first: a
/// two-step chain. Sixteen Iron ore cover the walk's three Frame
/// batches and the Give.
const HOLD: [(&str, u32); 7] = [
    ("base/IronOre", 16),
    ("base/WaterIce", 3),
    ("base/HullPlate", 2),
    ("base/Medkit", 3),
    ("base/Circuit", 2),
    ("base/PdcRound", 100),
    ("base/ResearchPack", 1),
];

/// Whether [`HOLD`] is aboard, and whether it waits: the smoke walk holds
/// it back until it has checked the empty hold.
#[derive(Resource, Default, Debug)]
struct HoldStaging {
    stocked: bool,
    held: bool,
}

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(ships_stations_void::plugin)
        .build();
    // The script reads a world that stands still behind the TAB interface.
    app.insert_resource(InterfaceTimeType::Stops);
    app.insert_resource(HoldStaging {
        stocked: false,
        held: std::env::var_os("NOVA_AUTOPILOT").is_some(),
    });
    app.add_systems(Update, stock_the_hold.run_if(in_state(GameStates::Playing)));
    if std::env::var_os("NOVA_AUTOPILOT").is_none() {
        app.add_plugins(
            nova_protocol::nova_debug::diagnostics::DiagnosticsHintPlugin::new(
                "Tab, then Inventory: Your ship, Target and Craft at SHOP; dock at HOME for Give and Take.",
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

/// Once docked at SHOP, put [`HOLD`] aboard, each stack as far as it fits.
fn stock_the_hold(world: &mut World) {
    let docked = world
        .get_resource::<Staging>()
        .is_some_and(|staging| staging.docked);
    let staging = world.resource::<HoldStaging>();
    if !docked || staging.stocked || staging.held {
        return;
    }
    let Some(player) = station_void::player_root(world) else {
        return;
    };
    world.resource_mut::<HoldStaging>().stocked = true;
    let items = world.resource::<GameItems>().clone();
    let Some(mut hold) = world.get_mut::<ShipInventory>(player) else {
        return;
    };
    for (id, count) in HOLD {
        let item = ItemDesignId::from(id);
        let each = items.design(&item).stack_mass_g(1).max(1);
        let fits = (u64::from(hold.free_g(&items)) / each).min(u64::from(count));
        if fits > 0 {
            hold.add(&items, &item, fits as u32);
        }
    }
    let stacks: Vec<String> = hold
        .stacks()
        .map(|(item, count)| format!("{count} {item}"))
        .collect();
    info!(
        "inventory_sandbox: the hold is stocked: {} of {} g: {}",
        hold.used_g(&items),
        hold.capacity_g(),
        stacks.join(", ")
    );
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            craft::prelude::*,
            inventory::{
                InventoryRuntime, INVENTORY_DETAIL, INVENTORY_FILTER_PREFIX, INVENTORY_LIST_PREFIX,
                INVENTORY_TARGET,
            },
            pane::InterfacePaneType,
        },
    };
    use nova_ui::{
        prelude::{Select, Selected, TableHead, TooltipPanel, VerbGate},
        screen::EllipsisText,
        theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    };

    use super::*;

    /// Seconds the walk gives the void to load, land and dock.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds one beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a view gets to settle before its check and its shot.
    const SETTLE_FRAMES: u32 = 20;
    /// Frames a theme switch gets to repaint.
    const THEME_FRAMES: u32 = 30;
    /// The craft queue's one mount, at the foot of the detail column.
    const QUEUE_PANEL: &str = "InventoryProgressPanel";
    /// A row of the hold that no Craft takes.
    const OWN_ROUNDS: &str = "InventoryRowOwnbase/PdcRound";
    /// The draft's verb button.
    const VERB: &str = "InventoryDraftConfirm";
    /// The rows the walk picks.
    const OWN_ORE: &str = "InventoryRowOwnbase/IronOre";
    const PARTNER_ORE: &str = "InventoryRowPartnerbase/IronOre";
    /// The recipe the walk picks on the Craft list.
    const PICKED_RECIPE: &str = "base/frame";
    /// A T2 Station recipe SHOP, a T2 station, crafts.
    const RESEARCHED_RECIPE: &str = "base/steel";
    /// A T3 Station recipe SHOP's research does not open: the railgun node.
    const UNRESEARCHED_RECIPE: &str = "base/rail_slug";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn named(prefix: &str, label: &str) -> String {
        format!("{prefix}{label}")
    }

    /// The entity named `name`.
    fn node(world: &mut World, name: &str) -> Option<Entity> {
        world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
    }

    /// The entity named `name` under the node named `panel`: the Hull
    /// catalogue mounts the craft queue under the same names, so a queue
    /// node is looked up in the panel on screen.
    fn node_in(world: &mut World, panel: &str, name: &str) -> Option<Entity> {
        let mut stack = vec![node(world, panel)?];
        while let Some(entity) = stack.pop() {
            if world
                .get::<Name>(entity)
                .is_some_and(|each| each.as_str() == name)
            {
                return Some(entity);
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter());
            }
        }
        None
    }

    /// The texts and spans under `root`, in tree order.
    fn texts_of(world: &mut World, root: Entity) -> Vec<String> {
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

    fn texts_under(world: &mut World, name: &str) -> Vec<String> {
        node(world, name).map_or_else(Vec::new, |root| texts_of(world, root))
    }

    /// The drawn texts under `name`, in tree order, without hidden nodes or
    /// tooltips that repeat an item's name. A name the layout cuts with an
    /// ellipsis reads whole, so a check names the item, not the panel width.
    fn drawn_texts_under(world: &mut World, name: &str) -> Vec<String> {
        let root =
            node(world, name).unwrap_or_else(|| panic!("inventory_sandbox: a node named {name}"));
        let mut stack = vec![root];
        let mut out = Vec::new();
        while let Some(entity) = stack.pop() {
            if world.get::<TooltipPanel>(entity).is_some()
                || world
                    .get::<Node>(entity)
                    .is_some_and(|node| node.display == Display::None)
            {
                continue;
            }
            if let Some(full) = world.get::<EllipsisText>(entity) {
                out.push(full.0.clone());
            } else if let Some(text) = world.get::<Text>(entity) {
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

    /// The names under every node named with `prefix`, in tree order.
    fn names_with(world: &mut World, prefix: &str) -> Vec<String> {
        let mut roots = world.query_filtered::<Entity, (With<Node>, Without<ChildOf>)>();
        let mut stack: Vec<Entity> = roots.iter(world).collect();
        stack.reverse();
        let mut out = Vec::new();
        while let Some(entity) = stack.pop() {
            if let Some(rest) = world
                .get::<Name>(entity)
                .and_then(|name| name.as_str().strip_prefix(prefix))
            {
                out.push(rest.to_string());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        out
    }

    /// The draft verb's word and gate, while one shows.
    fn verb(world: &mut World) -> Option<(String, VerbGate)> {
        let entity = node(world, VERB)?;
        let gate = world.get::<VerbGate>(entity).cloned()?;
        if gate == VerbGate::Hidden {
            return None;
        }
        let word = texts_of(world, entity).into_iter().next()?;
        Some((word, gate))
    }

    /// The column heads of the three lists, in tree order.
    fn heads(world: &mut World) -> Vec<String> {
        let panel = node(world, "InventoryTablePanel").expect("inventory_sandbox: the lists panel");
        let mut stack = vec![panel];
        let mut heads = Vec::new();
        while let Some(entity) = stack.pop() {
            if world.get::<TableHead>(entity).is_some() {
                heads.push(entity);
            } else if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        heads
            .into_iter()
            .flat_map(|entity| texts_of(world, entity))
            .collect()
    }

    fn player(world: &mut World) -> Entity {
        station_void::player_root(world).expect("inventory_sandbox: a player")
    }

    fn held(world: &mut World, entity: Entity, id: &str) -> u32 {
        world
            .get::<ShipInventory>(entity)
            .map_or(0, |hold| hold.count(&ItemDesignId::from(id)))
    }

    fn credits(world: &World, entity: Entity) -> u32 {
        world
            .get::<ShipCredits>(entity)
            .map_or(0, |credits| credits.0)
    }

    /// Whether the option named `name` is the selected one.
    fn chosen(world: &World, name: &str) -> bool {
        world
            .try_query_filtered::<&Name, With<Selected>>()
            .is_some_and(|mut names| names.iter(world).any(|each| each.as_str() == name))
    }

    /// The Target select's options, in the order it drops.
    fn targets(world: &mut World) -> Vec<String> {
        node(world, INVENTORY_TARGET)
            .and_then(|select| world.get::<Select>(select))
            .map_or_else(Vec::new, |select| select.options.clone())
    }

    /// Bring `list` (`Ship`, `Target` or `Craft`) on screen as a player does:
    /// a pane too narrow for every list shows one, and its switch picks which.
    /// In the full fit the switch is hidden and this does nothing.
    fn show_list(
        script: AutopilotPlugin<GameStates>,
        list: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let option = named(INVENTORY_LIST_PREFIX, list);
        script
            .step(format!("inventory sandbox: show the {list} list"))
            .on_enter(move |world: &mut World| {
                if ui_node_rect(world, &option).is_some() {
                    click_named(option.clone())(world);
                }
            })
            .each(|world: &mut World, _, frame| {
                if frame == 1 {
                    release_mouse(MouseButton::Left)(world);
                }
            })
            .until(and(frames(SETTLE_FRAMES), pointer_released()))
            .deadline(BEAT_SECS)
            .add()
    }

    /// The box of the node named `name` and of the scrolling list it is in.
    fn row_in_list(world: &World, name: &str) -> Option<(Rect, Rect)> {
        let row = world
            .try_query::<(Entity, &Name)>()?
            .iter(world)
            .find(|(_, each)| each.as_str() == name)?
            .0;
        let mut at = row;
        while let Some(parent) = world.get::<ChildOf>(at) {
            at = parent.parent();
            if world
                .get::<Node>(at)
                .is_some_and(|node| node.overflow.y == bevy::ui::OverflowAxis::Scroll)
            {
                return Some((box_of(world, row), box_of(world, at)));
            }
        }
        None
    }

    /// Show `list`, then wheel over it until the row named `row` is whole
    /// inside it.
    fn reach(
        script: AutopilotPlugin<GameStates>,
        list: &'static str,
        row: &str,
    ) -> AutopilotPlugin<GameStates> {
        scroll_to(show_list(script, list), row)
    }

    /// Wheel over the scrolling panel that holds the node named `name` until
    /// the node is whole inside it.
    fn scroll_to(script: AutopilotPlugin<GameStates>, name: &str) -> AutopilotPlugin<GameStates> {
        let [up, wheeled, seen, told] = std::array::from_fn(|_| name.to_string());
        script
            .step(format!("inventory sandbox: {name} is up"))
            .until(ui_node_present(up.clone()))
            .diagnose(ui_node_diagnosis(up))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("inventory sandbox: scroll to {name}"))
            .each(move |world: &mut World, _, frame| {
                let Some((row, list)) = row_in_list(world, &wheeled) else {
                    return;
                };
                if row.min.y >= list.min.y - 0.5 && row.max.y <= list.max.y + 0.5 {
                    return;
                }
                // The wheel goes to what is under the pointer, so aim one
                // frame and turn on the next. The left edge holds no amount
                // meter, which would take the wheel.
                if frame % 2 == 0 {
                    move_cursor(Vec2::new(list.min.x + 4.0, list.center().y))(world);
                } else {
                    scroll_lines(if row.max.y > list.max.y { -1.0 } else { 1.0 })(world);
                }
            })
            .until(when(move |world| {
                row_in_list(world, &seen).is_some_and(|(row, list)| {
                    row.min.y >= list.min.y - 0.5 && row.max.y <= list.max.y + 0.5
                })
            }))
            .diagnose(move |world| format!("node and panel {:?}", row_in_list(world, &told)))
            .deadline(BEAT_SECS)
            .add()
    }

    /// Open the Target select and click its option `label`.
    fn choose_target(
        script: AutopilotPlugin<GameStates>,
        label: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let option: &'static str = Box::leak(format!("Select Option {label}").into_boxed_str());
        show_list(script, "Target")
            .click_named(
                "inventory sandbox: open the Target select",
                INVENTORY_TARGET,
                ui_node_present(option),
                BEAT_SECS,
            )
            .click_named(
                &format!("inventory sandbox: Target {label}"),
                option,
                when(move |world| {
                    world
                        .try_query::<(&Name, &Select)>()
                        .is_some_and(|mut selects| {
                            selects.iter(world).any(|(name, select)| {
                                name.as_str() == INVENTORY_TARGET
                                    && select.options.get(select.chosen).map(String::as_str)
                                        == Some(label)
                            })
                        })
                }),
                BEAT_SECS,
            )
            .step(format!("inventory sandbox: settle the {label} Target"))
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// The name of the Target row of Iron ore, whatever the Target: a row
    /// name holds its side, and a station read away is named by its id.
    fn target_ore(world: &mut World) -> Option<String> {
        names_with(world, "InventoryRow")
            .into_iter()
            .find(|rest| !rest.starts_with("Own") && rest.ends_with("base/IronOre"))
            .map(|rest| format!("InventoryRow{rest}"))
    }

    /// At SHOP: the Target list, the Sell verb, and the quote as the Sell's
    /// Total income, with no quote row in the identity box.
    fn assert_the_trader(world: &mut World) {
        assert_eq!(
            targets(world),
            ["SHOP Market", "SHOP Storage", "HOME"],
            "inventory_sandbox: SHOP's Market, its Storage, then HOME away"
        );
        let detail = texts_under(world, INVENTORY_DETAIL);
        assert!(
            detail.iter().any(|text| text == "Total income")
                && !detail.iter().any(|text| text == "SHOP pays"),
            "inventory_sandbox: the Sell reads SHOP's bid as Total income: {detail:?}"
        );
        assert_eq!(
            verb(world).map(|(word, _)| word),
            Some("Sell".to_string()),
            "inventory_sandbox: an own row at a trader sells"
        );
        info!("inventory_sandbox: PASS SHOP's Target list and Sell on an own row");
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("inventory sandbox: load the void and dock at SHOP")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.booked && staging.docked)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Staging>()))
            .deadline(LOAD_SECS)
            .add()
            .step("inventory sandbox: open the Inventory tab on the empty hold")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Inventory);
            })
            .each(|world, _, _| {
                if hold_summary(world).is_some() {
                    world.insert_resource(SummaryShown);
                }
            })
            .until(when(|world| world.contains_resource::<SummaryShown>()))
            .deadline(BEAT_SECS)
            .add()
            .step("inventory sandbox: the empty hold's summary reads zeros")
            .on_enter(|world: &mut World| {
                let summary = hold_summary(world).expect("inventory_sandbox: the summary shows");
                assert_summary(&summary, 0);
                assert!(
                    names_with(world, "InventoryRowOwn").is_empty(),
                    "inventory_sandbox: the hold is empty"
                );
                info!("inventory_sandbox: PASS the empty hold's summary with nothing picked");
            })
            .until(frames(1))
            .add();
        let script = shots(script, "hold-empty")
            .step("inventory sandbox: stock the hold")
            .on_enter(|world: &mut World| {
                world.resource_mut::<HoldStaging>().held = false;
            })
            .until(and(
                when(|world| world.resource::<HoldStaging>().stocked),
                ui_node_present(OWN_ORE),
            ))
            .deadline(BEAT_SECS)
            .add()
            .step("inventory sandbox: settle the stocked hold")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("inventory sandbox: the stocked hold's summary, nothing picked")
            .on_enter(|world: &mut World| {
                let rows = names_with(world, "InventoryRowOwn").len();
                let summary =
                    hold_summary(world).expect("inventory_sandbox: nothing picked, the summary");
                assert_summary(&summary, rows);
                info!("inventory_sandbox: PASS the stocked hold's summary, {rows} items");
            })
            .until(frames(1))
            .add();
        let script = shots(script, "hold-full").click_named(
            "inventory sandbox: pick the hold's Iron ore over the summary",
            OWN_ORE,
            ui_node_present(VERB),
            BEAT_SECS,
        );
        let script = reach(shots(script, "hold-picked"), "Target", PARTNER_ORE)
            .click_named(
                "inventory sandbox: pick SHOP's Iron ore",
                PARTNER_ORE,
                ui_node_present(VERB),
                BEAT_SECS,
            )
            .step("inventory sandbox: settle SHOP's row")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("inventory sandbox: a partner row at a trader buys")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    verb(world).map(|(word, _)| word),
                    Some("Buy".to_string()),
                    "inventory_sandbox: SHOP's row buys"
                );
                info!("inventory_sandbox: PASS Buy on SHOP's row");
            })
            .until(frames(1))
            .add();
        let script = reach(script, "Ship", OWN_ORE)
            .click_named(
                "inventory sandbox: pick the hold's Iron ore",
                OWN_ORE,
                frames(SETTLE_FRAMES),
                BEAT_SECS,
            )
            .step("inventory sandbox: check SHOP's Target list and Sell")
            .on_enter(|world: &mut World| {
                assert_the_trader(world);
                let heads = heads(world);
                world.insert_resource(Heads(heads));
            })
            .until(frames(1))
            .add()
            .click_named(
                "inventory sandbox: filter Raw",
                &named(INVENTORY_FILTER_PREFIX, "Raw"),
                when(|world| chosen(world, &named(INVENTORY_FILTER_PREFIX, "Raw"))),
                BEAT_SECS,
            )
            .step("inventory sandbox: settle Raw")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("inventory sandbox: Raw changes the rows only")
            .on_enter(|world: &mut World| {
                let own = names_with(world, "InventoryRowOwn");
                assert!(
                    own.iter().all(|item| [
                        "base/IronOre",
                        "base/CarbonOre",
                        "base/WaterIce",
                        "base/StoneOre"
                    ]
                    .contains(&item.as_str())),
                    "inventory_sandbox: Raw shows raw rows only: {own:?}"
                );
                assert!(own.contains(&"base/IronOre".to_string()));
                let before = world.resource::<Heads>().0.clone();
                assert_eq!(heads(world), before, "inventory_sandbox: the columns stay");
                info!("inventory_sandbox: PASS a filter changes the rows only");
            })
            .until(frames(1))
            .add()
            .click_named(
                "inventory sandbox: filter All",
                &named(INVENTORY_FILTER_PREFIX, "All"),
                when(|world| chosen(world, &named(INVENTORY_FILTER_PREFIX, "All"))),
                BEAT_SECS,
            )
            .step("inventory sandbox: the hold's Iron ore stays picked")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    verb(world).map(|(word, _)| word),
                    Some("Sell".to_string()),
                    "inventory_sandbox: the pick survives the filter"
                );
            })
            .until(frames(1))
            .add();
        let script = shots(script, "inventory-items");
        let script = reach(choose_target(script, "SHOP Storage"), "Ship", OWN_ORE)
            .click_named(
                "inventory sandbox: pick the hold's Iron ore for Storage",
                OWN_ORE,
                frames(SETTLE_FRAMES),
                BEAT_SECS,
            )
            .step("inventory sandbox: an own row gives to SHOP Storage")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    verb(world).map(|(word, _)| word),
                    Some("Give".to_string()),
                    "inventory_sandbox: an own row gives to a Storage"
                );
                let detail = texts_under(world, INVENTORY_DETAIL);
                for word in ["Store", "Sell", "Total income"] {
                    assert!(
                        !detail.iter().any(|text| text == word),
                        "inventory_sandbox: no {word} toward Storage: {detail:?}"
                    );
                }
                info!("inventory_sandbox: PASS Give to SHOP Storage");
            })
            .until(frames(1))
            .add();
        let script = shots(script, "inventory-storage");
        let script = choose_target(script, "HOME")
            .step("inventory sandbox: pick HOME's Iron ore")
            .on_enter(|world: &mut World| {
                let row = target_ore(world).expect("inventory_sandbox: HOME holds Iron ore");
                click_named(row)(world);
            })
            .each(|world: &mut World, _, frame| {
                if frame == 1 {
                    release_mouse(MouseButton::Left)(world);
                }
            })
            .until(and(frames(SETTLE_FRAMES), pointer_released()))
            .deadline(BEAT_SECS)
            .add()
            .step("inventory sandbox: HOME away reads only")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    verb(world),
                    None,
                    "inventory_sandbox: HOME's rows offer nothing"
                );
                let detail = texts_under(world, INVENTORY_DETAIL);
                assert!(
                    detail.iter().any(|text| text == "HOME"),
                    "inventory_sandbox: the detail names HOME: {detail:?}"
                );
                info!("inventory_sandbox: PASS a station you own away reads only");
            })
            .until(frames(1))
            .add();
        let picked_row = craft_row_name(&RecipeDesignId::from(PICKED_RECIPE));
        let script = reach(script, "Craft", &picked_row)
            .click_named(
                "inventory sandbox: pick Frame",
                &picked_row,
                when(|world| {
                    world.resource::<InventoryRuntime>().picked_recipe()
                        == Some(&RecipeDesignId::from(PICKED_RECIPE))
                }),
                BEAT_SECS,
            )
            .step("inventory sandbox: settle one Frame")
            .until(frames(SETTLE_FRAMES))
            .add();
        // One Frame queued first, so every Craft shot shows the queue and
        // its Cancel.
        let script = scroll_to(script, CRAFT_BUTTON)
            .click_named(
                "inventory sandbox: make one Frame",
                CRAFT_BUTTON,
                ui_node_present(craft_step_name(1)),
                BEAT_SECS,
            )
            .step("inventory sandbox: settle the queued Frame")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("inventory sandbox: one Frame is a two-step chain")
            .on_enter(|world: &mut World| {
                assert_eq!(world.resource::<CraftRuntime>().batches(), 1);
                assert_chain(world, &["Iron plate", "Frame"], &["Iron ore", "Iron plate"]);
                assert_chain_output(world, 1);
                let card = texts_under(world, "CraftCardPanel");
                for gone in ["Weight after", "You have", "Needs", "Can make", "TAKES"] {
                    assert!(
                        !card.iter().any(|text| text == gone),
                        "inventory_sandbox: no {gone} in the Craft panel: {card:?}"
                    );
                }
                // RECIPE heads the asked step for the asked batches; the
                // steps that feed it stay under CRAFTING PLAN.
                for kept in ["RECIPE", "Total time", "Total cost", "CRAFTING PLAN"] {
                    assert!(
                        card.iter().any(|text| text == kept),
                        "inventory_sandbox: {kept} in the Craft panel: {card:?}"
                    );
                }
                assert_cancel_whole(world, QUEUE_PANEL, 1);
                info!("inventory_sandbox: PASS one Frame reads its two-step plan");
            })
            .until(frames(1))
            .add();
        let script = scroll_to(shots(script, "inventory-craft-one"), CRAFT_MAX)
            .click_named(
                "inventory sandbox: Max batches",
                CRAFT_MAX,
                when(|world| world.resource::<CraftRuntime>().batches() > 1),
                BEAT_SECS,
            )
            .step("inventory sandbox: Max stops at the hold's room")
            .on_enter(|world: &mut World| {
                let batches = world.resource::<CraftRuntime>().batches();
                let player = player(world);
                let items = world.resource::<GameItems>().clone();
                let hold = world
                    .get::<ShipInventory>(player)
                    .expect("inventory_sandbox: the tender's hold");
                let free_g = u64::from(hold.free_g(&items));
                let ore_g = items
                    .design(&ItemDesignId::from("base/IronOre"))
                    .stack_mass_g(hold.count(&ItemDesignId::from("base/IronOre")));
                let frame_g = items
                    .design(&ItemDesignId::from("base/Frame"))
                    .stack_mass_g(1);
                // The hold's own ore leaves for the chain; each Frame
                // lands in the hold.
                assert!(
                    u64::from(batches) * frame_g <= free_g + ore_g,
                    "inventory_sandbox: Max {batches} Frame fits {free_g} g free and \
                     {ore_g} g of ore"
                );
                // At Max the hold's ore runs short: the plan's last line
                // buys the rest of the ore.
                assert_chain(
                    world,
                    &["Iron plate", "Frame"],
                    &["Iron ore", "Iron plate", "Iron ore"],
                );
                assert_chain_output(world, batches);
                info!("inventory_sandbox: PASS Max stops at {batches} Frame, inside the hold");
            })
            .until(frames(1))
            .add();
        let script = scroll_to(shots(script, "inventory-craft-max"), CRAFT_SLIDER)
            // Inputs leave at Craft, and Max may refine the iron ore the HOME
            // beats move: the wheel over the amount row turns it down to 2.
            // The wheel turns the meter under the pointer: aim at it first,
            // as a player does.
            .step("inventory sandbox: point at the batch meter")
            .each(|world, _, _| keep_hovering_named(CRAFT_SLIDER)(world))
            .until(pointer_over_node(CRAFT_SLIDER))
            .diagnose(pointer_hover_diagnosis(CRAFT_SLIDER))
            .deadline(BEAT_SECS)
            .add()
            // One notch every other frame, so each lands on the frame's hover
            // and the count is read again before the next.
            .step("inventory sandbox: wheel the batches down to 2")
            .each({
                let over = pointer_over_node(CRAFT_SLIDER);
                move |world, _, frame| {
                    keep_hovering_named(CRAFT_SLIDER)(world);
                    if frame % 2 == 1
                        && over(world)
                        && world.resource::<CraftRuntime>().batches() > 2
                    {
                        scroll_lines(-1.0)(world);
                    }
                }
            })
            .until(when(|world| {
                world.resource::<CraftRuntime>().batches() == 2
            }))
            .diagnose(|world| {
                format!(
                    "batches {}, meter {:?}",
                    world.resource::<CraftRuntime>().batches(),
                    ui_node_rect(world, CRAFT_SLIDER)
                )
            })
            .deadline(BEAT_SECS)
            .add();
        let script = scroll_to(script, CRAFT_BUTTON)
            .click_named(
                "inventory sandbox: make the batches",
                CRAFT_BUTTON,
                ui_node_present(craft_step_name(3)),
                BEAT_SECS,
            )
            .step("inventory sandbox: check the Craft list")
            .on_enter(|world: &mut World| {
                // Each Craft queues an Iron plate step that feeds its Frame
                // step.
                for (index, name) in [
                    (0, "Iron plate"),
                    (1, "Frame"),
                    (2, "Iron plate"),
                    (3, "Frame"),
                ] {
                    let row = node_in(world, QUEUE_PANEL, &craft_step_name(index))
                        .unwrap_or_else(|| panic!("inventory_sandbox: step {index} is drawn"));
                    let job = texts_of(world, row);
                    assert!(
                        job.iter().any(|text| text == name),
                        "inventory_sandbox: In progress step {index} is {name}: {job:?}"
                    );
                }
                assert_cancel_whole(world, QUEUE_PANEL, 3);
                let rows = names_with(world, "CraftRow-");
                assert!(
                    rows.len() > 3,
                    "inventory_sandbox: the recipe table: {rows:?}"
                );
                // SHOP is the T2 waystation: steel is listed, the T3 rail
                // slug its research does not open is not.
                for (recipe, listed) in [(RESEARCHED_RECIPE, true), (UNRESEARCHED_RECIPE, false)] {
                    let row = craft_row_name(&RecipeDesignId::from(recipe));
                    assert_eq!(
                        node(world, &row).is_some(),
                        listed,
                        "inventory_sandbox: {recipe} listed"
                    );
                }
                let progress = texts_under(world, QUEUE_PANEL);
                assert!(
                    progress.first().is_some_and(|head| head == "IN PROGRESS")
                        && progress.get(1).is_some_and(String::is_empty),
                    "inventory_sandbox: the In progress head shows no count: {progress:?}"
                );
                info!(
                    "inventory_sandbox: PASS the Craft list: rows, steel listed, rail slug not, \
                     queued steps and the card"
                );
            })
            .until(frames(1))
            .add();
        let script = shots(script, "inventory-craft");
        let script = detail_queue(next_recipe_from_top(script))
            .step("inventory sandbox: close the interface and undock")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
                let player = player(world);
                world.trigger(DockingReleaseRequest { entity: player });
            })
            .until(when(|world| {
                world
                    .try_query_filtered::<(), (With<PlayerSpaceshipMarker>, With<DockedShip>)>()
                    .is_some_and(|mut docked| docked.iter(world).next().is_none())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("inventory sandbox: dock at HOME")
            .each(|world, _, _| {
                if station_void::berth_and_dock_at(world, HOME_ID) {
                    world.insert_resource(AtHome);
                }
            })
            .until(when(|world| world.contains_resource::<AtHome>()))
            .deadline(LOAD_SECS)
            .add()
            .step("inventory sandbox: open the Inventory tab at HOME")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Inventory);
            })
            .until(ui_node_present("InventoryTablePanel"))
            .deadline(BEAT_SECS)
            .add();
        let script = reach(script, "Target", PARTNER_ORE);
        let script = reach(script, "Ship", OWN_ORE)
            .click_named(
                "inventory sandbox: pick the hold's Iron ore at HOME",
                OWN_ORE,
                frames(SETTLE_FRAMES),
                BEAT_SECS,
            )
            .step("inventory sandbox: an owned station gives, never sells")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    verb(world).map(|(word, _)| word),
                    Some("Give".to_string()),
                    "inventory_sandbox: an own row at HOME gives"
                );
                let detail = texts_under(world, INVENTORY_DETAIL);
                assert!(
                    !detail
                        .iter()
                        .any(|text| text == "Sell" || text == "Total income"),
                    "inventory_sandbox: no Sell at a station you own: {detail:?}"
                );
                let targets = targets(world);
                assert_eq!(
                    targets.first().map(String::as_str),
                    Some("HOME"),
                    "inventory_sandbox: an owned station is its own Target, never a Market: \
                     {targets:?}"
                );
                let player = player(world);
                let home = staged(world, HOME_ID).expect("inventory_sandbox: HOME stands");
                let before = (
                    held(world, player, "base/IronOre"),
                    held(world, home, "base/IronOre"),
                    credits(world, player),
                    credits(world, home),
                );
                world.insert_resource(Before(before));
            })
            .until(frames(1))
            .add()
            .click_named(
                "inventory sandbox: give one Iron ore",
                VERB,
                when(|world| {
                    let Before((ore, home_ore, _, _)) = *world.resource::<Before>();
                    let (Some(player), Some(home)) = (
                        world
                            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
                            .and_then(|mut query| query.iter(world).next()),
                        staged(world, HOME_ID),
                    ) else {
                        return false;
                    };
                    let count = |entity: Entity| {
                        world
                            .get::<ShipInventory>(entity)
                            .map_or(0, |hold| hold.count(&ItemDesignId::from("base/IronOre")))
                    };
                    count(player) + 1 == ore && count(home) == home_ore + 1
                }),
                BEAT_SECS,
            )
            .step("inventory sandbox: the Give moved no credits")
            .on_enter(|world: &mut World| {
                let Before((_, _, own_cr, home_cr)) = *world.resource::<Before>();
                let player = player(world);
                let home = staged(world, HOME_ID).expect("inventory_sandbox: HOME stands");
                assert_eq!(
                    (credits(world, player), credits(world, home)),
                    (own_cr, home_cr),
                    "inventory_sandbox: a Give at a station you own is free"
                );
                info!("inventory_sandbox: PASS Give at HOME moves the ore and no credits");
            })
            .until(frames(1))
            .add();
        let script = reach(script, "Target", PARTNER_ORE)
            .click_named(
                "inventory sandbox: pick HOME's Iron ore at HOME",
                PARTNER_ORE,
                frames(SETTLE_FRAMES),
                BEAT_SECS,
            )
            .step("inventory sandbox: an owned station's row takes, never buys")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    verb(world).map(|(word, _)| word),
                    Some("Take".to_string()),
                    "inventory_sandbox: HOME's row takes"
                );
                info!("inventory_sandbox: PASS Take on HOME's row");
            })
            .until(frames(1))
            .add();
        shots(script, "inventory-owned")
    }

    /// Whether the item detail reads `text`.
    fn detail_names(world: &World, text: &str) -> bool {
        let Some(mut names) = world.try_query::<(Entity, &Name)>() else {
            return false;
        };
        let mut stack: Vec<Entity> = names
            .iter(world)
            .filter(|(_, name)| name.as_str() == INVENTORY_DETAIL)
            .map(|(entity, _)| entity)
            .collect();
        while let Some(entity) = stack.pop() {
            if world.get::<Text>(entity).is_some_and(|each| each.0 == text) {
                return true;
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter());
            }
        }
        false
    }

    /// The ids of the player's queued craft steps, front first.
    fn queue_ids(world: &World) -> Vec<u32> {
        world
            .try_query_filtered::<&ShipCraftQueue, With<PlayerSpaceshipMarker>>()
            .and_then(|mut query| {
                query
                    .iter(world)
                    .next()
                    .map(|queue| queue.steps.iter().map(|step| step.id).collect())
            })
            .unwrap_or_default()
    }

    /// The border box of `entity` in window logical pixels.
    fn box_of(world: &World, entity: Entity) -> Rect {
        let ui_scale = world.get_resource::<UiScale>().map_or(1.0, |scale| scale.0);
        let node = world.get::<ComputedNode>(entity).expect("a laid-out node");
        let centre = world
            .get::<UiGlobalTransform>(entity)
            .expect("a laid-out node")
            .translation;
        let scale = node.inverse_scale_factor() * ui_scale;
        Rect::from_center_size(centre * scale, node.size() * scale)
    }

    fn display_of(world: &mut World, name: &str) -> Display {
        let entity =
            node(world, name).unwrap_or_else(|| panic!("inventory_sandbox: a node named {name}"));
        world
            .get::<Node>(entity)
            .expect("inventory_sandbox: a UI node")
            .display
    }

    /// The queue rows' scrolling viewport of the queue panel `panel`.
    fn queue_rows(world: &mut World, panel: &str) -> Entity {
        let root = node(world, panel).unwrap_or_else(|| panic!("inventory_sandbox: {panel}"));
        let children: Vec<Entity> = world
            .get::<Children>(root)
            .expect("inventory_sandbox: a queue panel has a head and rows")
            .iter()
            .collect();
        children
            .into_iter()
            .find(|child| {
                // Every `Node` has a `ScrollPosition`; only the rows scroll.
                world
                    .get::<Node>(*child)
                    .is_some_and(|node| node.overflow.y == bevy::ui::OverflowAxis::Scroll)
            })
            .expect("inventory_sandbox: the queue rows scroll")
    }

    /// The one queue panel draws exactly the queue's steps, `ids`.
    fn assert_one_queue(world: &mut World, ids: &[u32]) {
        assert_eq!(queue_ids(world), ids, "inventory_sandbox: the one queue");
        for id in 0..4 {
            assert_eq!(
                node_in(world, QUEUE_PANEL, &craft_step_name(id)).is_some(),
                ids.contains(&id),
                "inventory_sandbox: step {id} in {QUEUE_PANEL}"
            );
        }
        let items = texts_under(world, QUEUE_PANEL);
        info!("inventory_sandbox: PASS the queue panel holds steps {ids:?} and reads {items:?}");
    }

    /// The detail column: the detail over the queue panel, which takes at most
    /// half and ends inside the column.
    fn assert_the_detail_column(world: &mut World) {
        assert_eq!(display_of(world, QUEUE_PANEL), Display::Flex);
        let detail = node(world, INVENTORY_DETAIL).expect("inventory_sandbox: the detail");
        let queue = node(world, QUEUE_PANEL).expect("inventory_sandbox: the queue");
        let column = world
            .get::<ChildOf>(detail)
            .map(ChildOf::parent)
            .expect("inventory_sandbox: the detail sits in its column");
        assert_eq!(
            world.get::<ChildOf>(queue).map(ChildOf::parent),
            Some(column),
            "inventory_sandbox: one column holds the detail and the queue"
        );
        let (column, detail, queue) = (
            box_of(world, column),
            box_of(world, detail),
            box_of(world, queue),
        );
        assert!(
            detail.height() > 0.0
                && queue.height() > 0.0
                && queue.min.y >= detail.max.y - 0.5
                && (queue.min.x - detail.min.x).abs() <= 0.5
                && (queue.width() - detail.width()).abs() <= 0.5
                && queue.height() <= column.height() / 2.0 + 0.5
                && detail.min.y >= column.min.y - 0.5
                && queue.max.y <= column.max.y + 0.5,
            "inventory_sandbox: the queue stands under the detail: column {column:?}, detail \
             {detail:?}, queue {queue:?}"
        );
        info!(
            "inventory_sandbox: PASS the queue stands under the detail: column {column:?}, \
             detail {detail:?}, queue {queue:?}"
        );
    }

    /// The queue shows whole: its rows viewport holds every row, and
    /// the rows `steps` with the Cancel of each of `tops` lie inside it, the
    /// panel and the column. Reads the detail's and the queue's heights out.
    /// In a window too low for that, the queue takes its full half of the
    /// column and its rows scroll.
    fn assert_the_queue_whole(world: &mut World, steps: &[u32], tops: &[u32]) {
        let detail = node(world, INVENTORY_DETAIL).expect("inventory_sandbox: the detail");
        let queue = node(world, QUEUE_PANEL).expect("inventory_sandbox: the queue");
        let column = world
            .get::<ChildOf>(detail)
            .map(ChildOf::parent)
            .expect("inventory_sandbox: the detail sits in its column");
        let rows = queue_rows(world, QUEUE_PANEL);
        let content = |world: &World, entity: Entity| {
            let node = world.get::<ComputedNode>(entity).expect("a laid-out node");
            node.content_size().y / node.size().y * box_of(world, entity).height()
        };
        let (detail_content, rows_content) = (content(world, detail), content(world, rows));
        let [column, detail, queue, rows] =
            [column, detail, queue, rows].map(|entity| box_of(world, entity));
        let inside = |inner: Rect, outer: Rect| {
            inner.min.x >= outer.min.x - 0.5
                && inner.min.y >= outer.min.y - 0.5
                && inner.max.x <= outer.max.x + 0.5
                && inner.max.y <= outer.max.y + 0.5
        };
        if rows_content > rows.height() + 0.5 {
            let gap = queue.min.y - detail.max.y;
            assert!(
                inside(rows, queue)
                    && inside(queue, column)
                    && queue.height() + gap >= column.height() / 2.0 - 0.5,
                "inventory_sandbox: a queue that scrolls takes its half: column {column:?}, \
                 detail {detail:?}, queue {queue:?}, rows {rows:?} holding {rows_content}"
            );
            info!(
                "inventory_sandbox: PASS a long queue takes its half of the column and scrolls: \
                 column {}, queue {}, rows {}, content {rows_content}",
                column.height(),
                queue.height(),
                rows.height()
            );
            return;
        }
        assert!(
            inside(rows, queue) && inside(queue, column),
            "inventory_sandbox: the queue shows whole: column {column:?}, queue {queue:?}, rows \
             {rows:?} holding {rows_content}"
        );
        let names = steps
            .iter()
            .map(|id| craft_step_name(*id))
            .chain(tops.iter().map(|id| craft_cancel_name(*id)));
        for name in names {
            let entity = node_in(world, QUEUE_PANEL, &name)
                .unwrap_or_else(|| panic!("inventory_sandbox: {name} is drawn"));
            let own = box_of(world, entity);
            assert!(
                own.height() > 0.0 && inside(own, rows) && inside(own, column),
                "inventory_sandbox: {name} {own:?} is not clipped by {rows:?}"
            );
        }
        info!(
            "inventory_sandbox: PASS the queue shows whole, steps {steps:?}, Cancel {tops:?}; \
             heights: column {}, detail {} (content {detail_content}), queue {} (rows {}, \
             content {rows_content})",
            column.height(),
            detail.height(),
            queue.height(),
            rows.height()
        );
    }

    /// `ui_node_rect` resolves the Cancel of `step` to the queue panel's
    /// copy, so the click that follows lands there.
    fn assert_the_aim(world: &mut World, step: u32) {
        let name = craft_cancel_name(step);
        let aim = ui_node_rect(world, &name)
            .unwrap_or_else(|| panic!("inventory_sandbox: {name} is laid out"));
        let panel = node(world, QUEUE_PANEL).expect("inventory_sandbox: the queue");
        let own = node_in(world, QUEUE_PANEL, &name)
            .unwrap_or_else(|| panic!("inventory_sandbox: {name} in {QUEUE_PANEL}"));
        let (panel, own) = (box_of(world, panel), box_of(world, own));
        assert!(
            panel.contains(aim.center()) && own.contains(aim.center()),
            "inventory_sandbox: {name} aims inside the queue panel: aim {aim:?}, panel \
             {panel:?}, verb {own:?}"
        );
        assert_cancel_whole(world, QUEUE_PANEL, step);
        info!("inventory_sandbox: PASS {name} in the queue panel is whole at {own:?}");
    }

    /// Wheel over the queue rows (`over_queue`) or over the detail: if that
    /// viewport overflows, it scrolls and the other stays; if not, say so.
    fn wheel_alone(
        script: AutopilotPlugin<GameStates>,
        over_queue: bool,
    ) -> AutopilotPlugin<GameStates> {
        let what = if over_queue { "queue" } else { "detail" };
        let pair = move |world: &mut World| {
            let queue = queue_rows(world, QUEUE_PANEL);
            let detail = node(world, INVENTORY_DETAIL).expect("inventory_sandbox: the detail");
            if over_queue {
                (queue, detail)
            } else {
                (detail, queue)
            }
        };
        let offset = |world: &World, entity: Entity| {
            world
                .get::<ScrollPosition>(entity)
                .expect("inventory_sandbox: a viewport")
                .0
                .y
        };
        let overflow = |world: &World, entity: Entity| {
            let node = world.get::<ComputedNode>(entity).expect("a laid-out node");
            (node.content_size().y - node.size().y) * node.inverse_scale_factor()
        };
        script
            .step(format!("inventory sandbox: aim at the {what}"))
            .on_enter(move |world: &mut World| {
                let (over, _) = pair(world);
                let centre = box_of(world, over).center();
                move_cursor(centre)(world);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("inventory sandbox: wheel over the {what}"))
            .on_enter(move |world: &mut World| {
                let (over, other) = pair(world);
                let before = Wheeled(offset(world, over), offset(world, other));
                world.insert_resource(before);
                if overflow(world, over) > 0.5 {
                    scroll_lines(-1.0)(world);
                }
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("inventory sandbox: check the {what} wheel"))
            .on_enter(move |world: &mut World| {
                let (over, other) = pair(world);
                let before = *world.resource::<Wheeled>();
                let spare = overflow(world, over);
                if spare <= 0.5 {
                    info!(
                        "inventory_sandbox: SKIP wheel over the {what}: it does not \
                         overflow (content minus viewport {spare} px)"
                    );
                    return;
                }
                let now = Wheeled(offset(world, over), offset(world, other));
                assert!(
                    now.0 > before.0 && now.1 == before.1,
                    "inventory_sandbox: wheel over the {what} scrolls it alone: {before:?} to \
                     {now:?}"
                );
                info!(
                    "inventory_sandbox: PASS wheel over the {what} scrolls it alone: \
                     {before:?} to {now:?}, overflow {spare} px"
                );
            })
            .until(frames(1))
            .add()
    }

    /// Pick another recipe while the Craft panel is scrolled down: the panel
    /// opens at its top. Where the panel fits, say so.
    fn next_recipe_from_top(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let offset = |world: &mut World| {
            let card = node(world, "CraftCardPanel").expect("inventory_sandbox: the Craft panel");
            world
                .get::<ScrollPosition>(card)
                .expect("inventory_sandbox: the Craft panel scrolls")
                .y
        };
        let next = craft_row_name(&RecipeDesignId::from(RESEARCHED_RECIPE));
        let script = reach(script, "Craft", &next)
            .step("inventory sandbox: read the Craft panel's offset")
            .on_enter(move |world: &mut World| {
                let down = offset(world);
                world.insert_resource(Wheeled(down, 0.0));
            })
            .until(frames(1))
            .add()
            .click_named(
                "inventory sandbox: pick the next recipe",
                &next,
                when(|world| {
                    world.resource::<InventoryRuntime>().picked_recipe()
                        == Some(&RecipeDesignId::from(RESEARCHED_RECIPE))
                }),
                BEAT_SECS,
            )
            .step("inventory sandbox: settle the next recipe")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("inventory sandbox: the next recipe opens at the top")
            .on_enter(move |world: &mut World| {
                let Wheeled(down, _) = *world.resource::<Wheeled>();
                let now = offset(world);
                assert_eq!(
                    now, 0.0,
                    "inventory_sandbox: the next recipe opens at the top, was at {down}"
                );
                let word = if down > 0.0 { "PASS" } else { "SKIP" };
                info!(
                    "inventory_sandbox: {word} the next recipe opens at the top: {down} to {now}"
                );
            })
            .until(frames(1))
            .add();
        shots(script, "inventory-craft-next")
    }

    /// With an item picked and the two Frame chains queued: the queue
    /// under the detail holds every step, its Cancel cancels in the one
    /// queue, the detail and the queue scroll apart, and with an empty queue
    /// the detail fills the column.
    fn detail_queue(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let script = reach(script, "Ship", OWN_ROUNDS)
            .click_named(
                "inventory sandbox: pick the hold's rounds over the queue",
                OWN_ROUNDS,
                when(|world| detail_names(world, "PDC round")),
                BEAT_SECS,
            )
            .step("inventory sandbox: settle the queue")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("inventory sandbox: check the queue")
            .on_enter(|world: &mut World| {
                assert_one_queue(world, &[0, 1, 2, 3]);
                assert_the_detail_column(world);
                assert_the_queue_whole(world, &[0, 1, 2, 3], &[1, 3]);
                assert_cancel_whole(world, QUEUE_PANEL, 1);
            })
            .until(frames(1))
            .add();
        let script = shots(script, "inventory-items-queue");
        let script = wheel_alone(wheel_alone(script, true), false);
        let script = scroll_to(script, &craft_cancel_name(3))
            .step("inventory sandbox: aim at the second chain's Cancel")
            .on_enter(|world: &mut World| {
                assert_the_aim(world, 3);
                let player = player(world);
                let ore = held(world, player, "base/IronOre");
                world.insert_resource(OreBefore(ore));
            })
            .until(frames(1))
            .add()
            .click_named(
                "inventory sandbox: cancel the second chain on Items",
                &craft_cancel_name(3),
                when(|world| queue_ids(world).len() < 4),
                BEAT_SECS,
            )
            .step("inventory sandbox: settle the Cancel")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("inventory sandbox: check the Cancel")
            .on_enter(|world: &mut World| {
                assert_one_queue(world, &[0, 1]);
                assert_the_detail_column(world);
                assert_the_queue_whole(world, &[0, 1], &[1]);
                let player = player(world);
                let (before, ore) = (
                    world.resource::<OreBefore>().0,
                    held(world, player, "base/IronOre"),
                );
                assert!(
                    ore > before,
                    "inventory_sandbox: Cancel refunds the ore: {before} to {ore}"
                );
                info!("inventory_sandbox: PASS Cancel in the queue refunds ore {before} to {ore}");
            })
            .until(frames(1))
            .add();
        let script = shots(script, "inventory-items-cancel");
        let script = scroll_to(script, &craft_cancel_name(1))
            .step("inventory sandbox: aim at the last Cancel")
            .on_enter(|world: &mut World| assert_the_aim(world, 1))
            .until(frames(1))
            .add()
            .click_named(
                "inventory sandbox: cancel the last chain on Items",
                &craft_cancel_name(1),
                when(|world| queue_ids(world).is_empty()),
                BEAT_SECS,
            )
            .step("inventory sandbox: settle the empty queue")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("inventory sandbox: the empty queue hides its panel")
            .on_enter(|world: &mut World| {
                assert!(queue_ids(world).is_empty());
                assert_eq!(display_of(world, QUEUE_PANEL), Display::None);
                assert_eq!(ui_node_rect(world, QUEUE_PANEL), None);
                let detail = node(world, INVENTORY_DETAIL).expect("inventory_sandbox: the detail");
                let column = world
                    .get::<ChildOf>(detail)
                    .map(ChildOf::parent)
                    .expect("inventory_sandbox: the detail sits in its column");
                let (column, detail) = (box_of(world, column), box_of(world, detail));
                assert!(
                    (detail.min.y - column.min.y).abs() <= 0.5
                        && (detail.max.y - column.max.y).abs() <= 0.5,
                    "inventory_sandbox: the detail fills the column: column {column:?}, detail \
                     {detail:?}"
                );
                info!(
                    "inventory_sandbox: PASS the empty queue hides its panel and the detail fills \
                     the column: column {column:?}, detail {detail:?}"
                );
            })
            .until(frames(1))
            .add();
        shots(script, "inventory-items-empty")
    }

    /// The item names of the Craft panel's one recipe and of its CRAFTING
    /// PLAN, top row first, each row's inputs then its output.
    fn assert_chain(world: &mut World, recipe: &[&str], plan: &[&str]) {
        for (name, names) in [(CRAFT_RECIPE, recipe), (CRAFT_CHAIN, plan)] {
            let drawn = drawn_texts_under(world, name);
            let items: Vec<&str> = drawn
                .iter()
                .map(String::as_str)
                .filter(|text| names.contains(text))
                .collect();
            assert_eq!(items, names, "inventory_sandbox: {name}: {drawn:?}");
            assert!(
                !drawn
                    .iter()
                    .any(|text| text.contains("have") || text.contains("need")),
                "inventory_sandbox: {name} reads counts only: {drawn:?}"
            );
        }
    }

    /// The Craft panel's one recipe makes the requested number of Hull
    /// plates.
    fn assert_chain_output(world: &mut World, batches: u32) {
        let recipe = drawn_texts_under(world, CRAFT_RECIPE);
        assert!(
            recipe.ends_with(&[batches.to_string(), " × ".to_string(), "Frame".to_string()]),
            "inventory_sandbox: the recipe makes {batches} Frame: {recipe:?}"
        );
    }

    /// The Cancel of queue step `step` in the node named `panel` lies inside
    /// its cell's content box, so the cell's clip cuts none of it (owner,
    /// 2026-11-30: its left edge was cut off).
    fn assert_cancel_whole(world: &mut World, panel: &str, step: u32) {
        let name = craft_cancel_name(step);
        let cancel = node_in(world, panel, &name)
            .unwrap_or_else(|| panic!("inventory_sandbox: {name} is drawn in {panel}"));
        let cell = world
            .get::<ChildOf>(cancel)
            .map(ChildOf::parent)
            .expect("inventory_sandbox: Cancel sits in its cell");
        let rect = |entity: Entity, content: bool| {
            let node = world.get::<ComputedNode>(entity).expect("a laid-out node");
            let center = world
                .get::<UiGlobalTransform>(entity)
                .expect("a laid-out node")
                .translation;
            let local = if content {
                node.content_box()
            } else {
                node.border_box()
            };
            Rect::from_corners(center + local.min, center + local.max)
        };
        let (verb, room) = (rect(cancel, false), rect(cell, true));
        assert!(
            verb.width() > 0.0 && verb.min.x >= room.min.x - 0.5 && verb.max.x <= room.max.x + 0.5,
            "inventory_sandbox: {name} {verb:?} lies inside its cell {room:?}"
        );
    }

    /// The offsets of the wheeled viewport and of the other one.
    #[derive(Resource, Clone, Copy, Debug)]
    struct Wheeled(f32, f32);

    /// The Iron ore aboard before a Cancel.
    #[derive(Resource)]
    struct OreBefore(u32);

    /// The player is docked at HOME.
    #[derive(Resource)]
    struct AtHome;

    /// The detail panel showed the hold summary.
    #[derive(Resource)]
    struct SummaryShown;

    /// The detail panel's texts while it shows the hold summary.
    fn hold_summary(world: &mut World) -> Option<Vec<String>> {
        let detail = texts_under(world, INVENTORY_DETAIL);
        detail
            .iter()
            .any(|text| text == "Category")
            .then_some(detail)
    }

    /// The summary's category table lists every filter category, in filter
    /// order, and its Items column sums to `items` stacks.
    fn assert_summary(summary: &[String], items: usize) {
        let at = |word: &str| summary.iter().position(|text| text == word);
        let order: Vec<usize> = [
            "Raw",
            "Material",
            "Repair",
            "Medical",
            "Parts",
            "Ammo",
            "Food",
            "Contraband",
            "Research",
        ]
        .into_iter()
        .map(|word| at(word).unwrap_or_else(|| panic!("{word} in {summary:?}")))
        .collect();
        assert!(
            order.windows(2).all(|pair| pair[0] < pair[1]),
            "inventory_sandbox: the categories in filter order: {summary:?}"
        );
        let counted: usize = order
            .iter()
            .map(|label| {
                summary
                    .get(label + 1)
                    .and_then(|count| count.parse::<usize>().ok())
                    .unwrap_or_else(|| panic!("an Items count after {label} in {summary:?}"))
            })
            .sum();
        assert_eq!(
            counted, items,
            "inventory_sandbox: the Items column counts the stacks: {summary:?}"
        );
    }

    /// The column heads at the start of the filter check.
    #[derive(Resource)]
    struct Heads(Vec<String>);

    /// The hold, HOME's hold and the two balances before the Give.
    #[derive(Resource, Clone, Copy)]
    struct Before((u32, u32, u32, u32));

    /// Settle, shoot `{stem}.png` in Phosphor, then `{stem}-hardware.png` in
    /// Hardware, then go back to Phosphor.
    fn shots(
        script: AutopilotPlugin<GameStates>,
        stem: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let phosphor: &'static str = Box::leak(format!("{stem}.png").into_boxed_str());
        let hardware: &'static str = Box::leak(format!("{stem}-hardware.png").into_boxed_str());
        script
            .step(format!("inventory sandbox: settle {stem}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("inventory sandbox: shoot {stem}"))
            .on_enter(move |world: &mut World| shoot(world, phosphor))
            .until(shot_written(phosphor))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step(format!("inventory sandbox: {stem} in Hardware"))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = HARDWARE_THEME_ID.to_string();
            })
            .until(frames(THEME_FRAMES))
            .add()
            .step(format!("inventory sandbox: shoot {stem} in Hardware"))
            .on_enter(move |world: &mut World| shoot(world, hardware))
            .until(shot_written(hardware))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step(format!("inventory sandbox: {stem} back in Phosphor"))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
            })
            .until(frames(THEME_FRAMES))
            .add()
    }
}
