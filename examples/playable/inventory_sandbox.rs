//! inventory_sandbox: the Inventory tab by hand, its Items and Craft views,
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
//! 1. `Tab`, then the Inventory tab: Your ship and the Target are two
//!    tables of one shape. The Target select in the right table's head
//!    picks SHOP Market, SHOP Storage or HOME. A filter changes the rows of
//!    both tables, never the columns. With nothing picked, the detail shows
//!    the hold: Hold, Items, Value and one row per category;
//! 2. pick a row: the detail shows the item and its price, then the move
//!    section: the verb, the Target and the balance it moves against, the
//!    amount row ending in the verb, the price and the Weight. At SHOP
//!    Market an own row sells and a Market row buys; at SHOP Storage they
//!    Give and Take. HOME reads only: its rows offer nothing. A click on a
//!    table's area under its rows clears the pick;
//! 3. Craft in the head's switch: the recipes SHOP's research opens, In
//!    progress and the Craft panel: Total time, Cost, the batches and Craft,
//!    then the step chain (Hull plate from the hold's ore is two steps) and
//!    Raw, the Hull plate asked for over where each input comes from. Max
//!    stops at what the hold has room for;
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
//! Storage, a filter, the read-only HOME Target and the Craft view at SHOP, then undocks, docks at HOME and
//! checks Give and Take with a Give that moves no credits. With
//! `NOVA_CAPTURE=1` it shoots `hold-empty.png`, `hold-full.png`,
//! `hold-picked.png`, `inventory-items.png`, `inventory-craft-one.png`,
//! `inventory-craft-max.png`, `inventory-craft.png` and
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
    about = "The Inventory tab by hand: Items and Craft at a trader, Give and Take at your own station",
    long_about = None
)]
struct Cli;

/// The fixture hold, put aboard once docked, each stack as far as it fits:
/// 256 kg of the tender's 300 kg, in every category but Food and
/// Contraband, so the hold summary's Categories table shows both counts and
/// dim zero rows. The research pack is craft-only: its row shows no value.
/// No Iron plate is aboard, so a Hull plate refines the Iron ore first: a
/// two-step chain. Twelve Iron ore cover the walk's three Hull plate
/// batches and the Give.
const HOLD: [(&str, u32); 7] = [
    ("IronOre", 12),
    ("WaterIce", 3),
    ("HullPlate", 2),
    ("Medkit", 3),
    ("Circuit", 2),
    ("PdcRound", 100),
    ("ResearchPack", 1),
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
    app.insert_resource(HoldStaging {
        stocked: false,
        held: std::env::var_os("NOVA_AUTOPILOT").is_some(),
    });
    app.add_systems(Update, stock_the_hold.run_if(in_state(GameStates::Playing)));
    if std::env::var_os("NOVA_AUTOPILOT").is_none() {
        app.add_plugins(
            nova_protocol::nova_debug::diagnostics::DiagnosticsHintPlugin::new(
                "Tab, then Inventory: Items and Craft at SHOP; dock at HOME for Give and Take.",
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
                INVENTORY_DETAIL, INVENTORY_FILTER_PREFIX, INVENTORY_TARGET, INVENTORY_VIEW_PREFIX,
            },
            pane::InterfacePaneType,
        },
    };
    use nova_ui::{
        prelude::{Select, Selected, TableHead, TooltipPanel, VerbGate},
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
    /// The draft's verb button.
    const VERB: &str = "InventoryDraftConfirm";
    /// The rows the walk picks.
    const OWN_ORE: &str = "InventoryRowOwnIronOre";
    const PARTNER_ORE: &str = "InventoryRowPartnerIronOre";
    /// The recipe the walk picks on the Craft view.
    const PICKED_RECIPE: &str = "base/hull_plate";
    /// A Station recipe SHOP's research opens: T2 metallurgy.
    const RESEARCHED_RECIPE: &str = "base/steel";
    /// A Station recipe SHOP's research does not open: the railgun node.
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

    /// The drawn texts under the node named `name`, in tree order: a tile's
    /// or a name cell's hidden tooltip panel repeats its name, so the walk
    /// skips each [`TooltipPanel`].
    fn drawn_texts_under(world: &mut World, name: &str) -> Vec<String> {
        let root =
            node(world, name).unwrap_or_else(|| panic!("inventory_sandbox: a node named {name}"));
        let mut stack = vec![root];
        let mut out = Vec::new();
        while let Some(entity) = stack.pop() {
            if world.get::<TooltipPanel>(entity).is_some() {
                continue;
            }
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

    /// The column heads of both tables, in query order.
    fn heads(world: &mut World) -> Vec<String> {
        let mut heads = world.query_filtered::<Entity, With<TableHead>>();
        let entities: Vec<Entity> = heads.iter(world).collect();
        entities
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

    /// Open the Target select and click its option `label`.
    fn choose_target(
        script: AutopilotPlugin<GameStates>,
        label: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let option: &'static str = Box::leak(format!("Select Option {label}").into_boxed_str());
        script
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
            .find(|rest| !rest.starts_with("Own") && rest.ends_with("IronOre"))
            .map(|rest| format!("InventoryRow{rest}"))
    }

    /// At SHOP: the Target list, the Sell verb, the detail's quote.
    fn assert_the_trader(world: &mut World) {
        assert_eq!(
            targets(world),
            ["SHOP Market", "SHOP Storage", "HOME"],
            "inventory_sandbox: SHOP's Market, its Storage, then HOME away"
        );
        let detail = texts_under(world, INVENTORY_DETAIL);
        assert!(
            detail.iter().any(|text| text == "SHOP pays"),
            "inventory_sandbox: the detail reads SHOP's bid: {detail:?}"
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
        let script = shots(script, "hold-picked")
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
            .add()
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
            .step("inventory sandbox: Raw changes the rows, never the columns")
            .on_enter(|world: &mut World| {
                let own = names_with(world, "InventoryRowOwn");
                assert!(
                    own.iter()
                        .all(|item| ["IronOre", "CarbonOre", "WaterIce", "StoneOre"]
                            .contains(&item.as_str())),
                    "inventory_sandbox: Raw shows raw rows only: {own:?}"
                );
                assert!(own.contains(&"IronOre".to_string()));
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
        let script = choose_target(script, "SHOP Storage")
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
                for word in ["Store", "Sell", "You get"] {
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
            .add()
            .click_named(
                "inventory sandbox: open the Craft view",
                &named(INVENTORY_VIEW_PREFIX, "Craft"),
                ui_node_present(craft_row_name(&RecipeDesignId::from(PICKED_RECIPE))),
                BEAT_SECS,
            )
            .click_named(
                "inventory sandbox: pick Hull plate",
                &craft_row_name(&RecipeDesignId::from(PICKED_RECIPE)),
                when(|world| {
                    world.resource::<CraftRuntime>().selected()
                        == Some(&RecipeDesignId::from(PICKED_RECIPE))
                }),
                BEAT_SECS,
            )
            .step("inventory sandbox: settle one Hull plate")
            .until(frames(SETTLE_FRAMES))
            .add()
            // One Hull plate queued first, so every Craft shot shows the
            // queue and its Cancel.
            .click_named(
                "inventory sandbox: make one Hull plate",
                CRAFT_BUTTON,
                ui_node_present(craft_step_name(1)),
                BEAT_SECS,
            )
            .step("inventory sandbox: settle the queued Hull plate")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("inventory sandbox: one Hull plate is a two-step chain")
            .on_enter(|world: &mut World| {
                assert_eq!(world.resource::<CraftRuntime>().batches(), 1);
                assert_chain(
                    world,
                    &["Iron ore", "Iron plate", "Iron plate", "Hull plate"],
                );
                assert_raw_asks(world, 1);
                let card = texts_under(world, "CraftCardPanel");
                for gone in [
                    "Weight after",
                    "You have",
                    "Needs",
                    "Can make",
                    "RECIPE",
                    "TAKES",
                ] {
                    assert!(
                        !card.iter().any(|text| text == gone),
                        "inventory_sandbox: no {gone} in the Craft panel: {card:?}"
                    );
                }
                for kept in ["Total time", "Cost", "RAW", "Storage"] {
                    assert!(
                        card.iter().any(|text| text == kept),
                        "inventory_sandbox: {kept} in the Craft panel: {card:?}"
                    );
                }
                assert_cancel_whole(world, 1);
                info!("inventory_sandbox: PASS one Hull plate reads its two-step chain and Raw");
            })
            .until(frames(1))
            .add();
        let script = shots(script, "inventory-craft-one")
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
                    .design(&ItemDesignId::from("IronOre"))
                    .stack_mass_g(hold.count(&ItemDesignId::from("IronOre")));
                let plate_g = items
                    .design(&ItemDesignId::from("HullPlate"))
                    .stack_mass_g(1);
                // The hold's own ore leaves for the chain; each Hull plate
                // lands in the hold.
                assert!(
                    u64::from(batches) * plate_g <= free_g + ore_g,
                    "inventory_sandbox: Max {batches} Hull plate fits {free_g} g free and \
                     {ore_g} g of ore"
                );
                assert_chain(
                    world,
                    &["Iron ore", "Iron plate", "Iron plate", "Hull plate"],
                );
                assert_raw_asks(world, batches);
                info!("inventory_sandbox: PASS Max stops at {batches} Hull plate, inside the hold");
            })
            .until(frames(1))
            .add();
        let script = shots(script, "inventory-craft-max")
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
            .add()
            .click_named(
                "inventory sandbox: make the batches",
                CRAFT_BUTTON,
                ui_node_present(craft_step_name(3)),
                BEAT_SECS,
            )
            .step("inventory sandbox: check the Craft view")
            .on_enter(|world: &mut World| {
                // Each Craft queues an Iron plate step that feeds its Hull
                // plate step.
                for (index, name) in [
                    (0, "Iron plate"),
                    (1, "Hull plate"),
                    (2, "Iron plate"),
                    (3, "Hull plate"),
                ] {
                    let job = texts_under(world, &craft_step_name(index));
                    assert!(
                        job.iter().any(|text| text == name),
                        "inventory_sandbox: In progress step {index} is {name}: {job:?}"
                    );
                }
                assert_cancel_whole(world, 3);
                let rows = names_with(world, "CraftRow-");
                assert!(
                    rows.len() > 3,
                    "inventory_sandbox: the recipe table: {rows:?}"
                );
                // SHOP holds the waystation's research: steel is listed, the
                // rail slug its research does not open is not.
                for (recipe, listed) in [(RESEARCHED_RECIPE, true), (UNRESEARCHED_RECIPE, false)] {
                    let row = craft_row_name(&RecipeDesignId::from(recipe));
                    assert_eq!(
                        node(world, &row).is_some(),
                        listed,
                        "inventory_sandbox: {recipe} listed"
                    );
                }
                let chip = texts_under(world, CRAFT_SITE_CHIP);
                assert_eq!(
                    chip,
                    ["STATION T2"],
                    "inventory_sandbox: the head's site chip"
                );
                let progress = texts_under(world, "CraftProgressPanel");
                assert!(
                    progress.first().is_some_and(|head| head == "IN PROGRESS")
                        && progress.get(1).is_some_and(String::is_empty),
                    "inventory_sandbox: the In progress head shows no count: {progress:?}"
                );
                info!(
                    "inventory_sandbox: PASS the Craft view: rows, steel listed, rail slug not, \
                     queued steps and the card"
                );
            })
            .until(frames(1))
            .add();
        let script = shots(script, "inventory-craft");
        let script = script
            .click_named(
                "inventory sandbox: back to Items",
                &named(INVENTORY_VIEW_PREFIX, "Items"),
                when(|world| !world.resource::<CraftRuntime>().is_open()),
                BEAT_SECS,
            )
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
            .until(ui_node_present(PARTNER_ORE))
            .deadline(BEAT_SECS)
            .add()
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
                        .any(|text| text == "Sell" || text == "You get"),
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
                    held(world, player, "IronOre"),
                    held(world, home, "IronOre"),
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
                            .map_or(0, |hold| hold.count(&ItemDesignId::from("IronOre")))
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
            .add()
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

    /// The step chain's item names, top row first, each row's inputs then
    /// its output, are `names`.
    fn assert_chain(world: &mut World, names: &[&str]) {
        let chain = drawn_texts_under(world, CRAFT_CHAIN);
        let items: Vec<&str> = chain
            .iter()
            .map(String::as_str)
            .filter(|text| names.contains(text))
            .collect();
        assert_eq!(items, names, "inventory_sandbox: the step chain: {chain:?}");
        assert!(
            !chain
                .iter()
                .any(|text| text.contains("have") || text.contains("need")),
            "inventory_sandbox: the chain reads counts only: {chain:?}"
        );
    }

    /// The Raw table runs in craft order, so its last row is the Hull plate
    /// the Craft asks for, its Craft column `batches`.
    fn assert_raw_asks(world: &mut World, batches: u32) {
        // Each head cell carries an empty sort mark after its word.
        let mut raw = drawn_texts_under(world, CRAFT_RAW);
        raw.retain(|text| !text.is_empty());
        let head = |word: &str| {
            raw.iter()
                .position(|text| text == word)
                .unwrap_or_else(|| panic!("inventory_sandbox: the Raw head: {raw:?}"))
        };
        let (columns, craft) = (head("Missing") + 1, head("Craft"));
        assert_eq!(
            raw.len() % columns,
            0,
            "inventory_sandbox: whole Raw rows: {raw:?}"
        );
        let row = &raw[raw.len() - columns..];
        assert!(
            row[0] == "Hull plate" && row[craft] == batches.to_string(),
            "inventory_sandbox: Raw asks {batches} Hull plate last: {raw:?}"
        );
    }

    /// The Cancel of queue step `step` lies inside its cell's content box,
    /// so the cell's clip cuts none of it (owner, 2026-11-30: its left edge
    /// was cut off).
    fn assert_cancel_whole(world: &mut World, step: u32) {
        let name = craft_cancel_name(step);
        let cancel =
            node(world, &name).unwrap_or_else(|| panic!("inventory_sandbox: {name} is drawn"));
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

    /// The summary counts `items` stacks, and its Categories table lists
    /// every filter category, in filter order.
    fn assert_summary(summary: &[String], items: usize) {
        let at = |word: &str| summary.iter().position(|text| text == word);
        let count = at("Items").and_then(|label| summary.get(label + 1));
        assert_eq!(
            count.map(String::as_str),
            Some(items.to_string().as_str()),
            "inventory_sandbox: Items counts the stacks: {summary:?}"
        );
        let order: Vec<usize> = [
            "Raw",
            "Repair",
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
