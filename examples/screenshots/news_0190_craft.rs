//! news_0190_craft: the v0.19.0 news Craft stills - the Inventory pane's
//! Craft list in flight with a research pack picked and its CRAFTING PLAN
//! (`news-0190-craft-plan.png`), then the In progress queue that Craft
//! pushed (`news-0190-craft-queue.png`).
//!
//! The player's mining tug, the industrial start hull in its role's style,
//! floats alone in a void, undocked, so only the recipes it runs on board
//! are listed. A research pack needs no research node, so the walk grants
//! none.
//!
//! The tug spawns as `SpawnStartRole` builds the industrial's ship: its
//! hull, style, bindings, start cargo and [`CREDITS`] cr. DISCLOSED FIXTURE
//! STATE: the raw ore one research pack takes from rock, [`HOLD`], is added
//! to that cargo. Nothing else is set.
//!
//! The walk presses the interface key, clicks the Inventory tab, clicks the
//! research pack row and shoots the plan at Quantity 1. It clicks Craft,
//! shoots the queue, presses the interface key again to fly on, and waits
//! for the queue to run on the game clock. It asserts the plan's steps, the
//! queue, and the outcome: one research pack in the hold, every ore spent,
//! the balance unmoved.
//!
//! Two run modes, both under the autopilot (`NOVA_AUTOPILOT`):
//! - `NOVA_AUTOPILOT=1` alone: the smoke path - the walk with its asserts.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also write the PNGs, staged under
//!   `NOVA_CAPTURE_DIR`.
//!
//! ```text
//! NOVA_CAPTURE_DIR=target/news-0190-shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example news_0190_craft --features debug
//! # look for: `news craft: PASS the queue crafted one research pack from ore in flight`
//! ```

#[path = "../playable/shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "../playable/shared/station_void.rs"]
mod station_void;

use std::sync::Arc;

use bevy::{prelude::*, ui_widgets::Activate};
use clap::Parser;
use nova_protocol::{
    nova_debug::harness::{AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
    nova_interface::{craft::prelude::*, inventory::InventoryRuntime, pane::InterfacePaneType},
    prelude::*,
};
use nova_ui::screen::EllipsisText;

#[derive(Parser)]
#[command(name = "news_0190_craft")]
#[command(version = "1.0.0")]
#[command(
    about = "Capture the v0.19.0 Craft plan and queue of a research pack from ore, in flight",
    long_about = None
)]
struct Cli;

/// The start role whose hull, style, cargo and balance the tug spawns
/// with, as `SpawnStartRole` builds them.
const ROLE: &str = "base/industrial";
/// The player's ship name.
const PLAYER_NAME: &str = "Tug";

/// Disclosed fixture state: the raw ore of one research pack.
const HOLD: [(&str, u32); 4] = [
    ("base/IronOre", 2),
    ("base/StoneOre", 4),
    ("base/WaterIce", 1),
    ("base/CarbonOre", 2),
];
/// The industrial's start balance, which the craft must not move.
const CREDITS: u32 = 2_200;

/// The recipe the walk crafts, and its output item.
const PACK_RECIPE: &str = "base/research_pack";
const PACK_ITEM: &str = "base/ResearchPack";

/// The steps one research pack queues from ore, in queue order.
const STEPS: [&str; 6] = [
    "base/iron_plate",
    "base/water",
    "base/ceramic",
    "base/graphite",
    "base/silicon",
    "base/research_pack",
];

/// The stills this producer writes.
const PLAN_SHOT: &str = "news-0190-craft-plan.png";
const QUEUE_SHOT: &str = "news-0190-craft-queue.png";

/// Real seconds the void gets to load.
const LOAD_SECS: f32 = 240.0;
/// Real seconds a beat gets.
const BEAT_SECS: f32 = 120.0;
/// Real seconds the 44 s chain may take on a software rasterizer.
const CHAIN_SECS: f32 = 900.0;
/// Frames a pane gets to settle before a check or a shot.
const SETTLE_FRAMES: u32 = 20;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(stage).build();
    app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
        bevy::ecs::error::panic,
    ));
    app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
    app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
    app.add_plugins(script());
    app.run()
}

fn stage(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
}

fn load_the_void(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    roles: Res<GameStartRoles>,
    designs: Res<GameShipDesigns>,
    sections: Res<GameSections>,
) {
    let role = roles
        .get_role(&ROLE.into())
        .unwrap_or_else(|| panic!("news craft: no start role '{ROLE}'"))
        .clone();
    let design = ShipDesignSource::prototype(role.hull.clone());
    let (hull, _) = resolve_ship_design(&design, &designs, &sections);
    // The role's start cargo, with the fixture ore on top.
    let stock = ShipInventoryStock::new(
        role.kit
            .stock
            .stacks()
            .map(|(item, count)| (item.clone(), count))
            .chain(
                HOLD.iter()
                    .map(|&(id, count)| (ItemDesignId::from(id), count)),
            ),
    );
    let player = station_void::player(
        PLAYER_NAME,
        Meters3::ZERO,
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig {
                input_mapping: start_role_bindings(&hull),
                docked_at: None,
            }),
            look: ShipLook::styled(role.style.clone()),
            design,
            inventory: stock,
            credits: role.kit.credits,
            ..default()
        },
    );
    commands.trigger(LoadScenario::strict(station_void::void(
        "news_0190_craft",
        "Craft in flight",
        vec![player],
        &[(Meters3::ZERO, 0.6)],
        &game_assets,
    )));
}

fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
    Arc::new(check)
}

fn player(world: &World) -> Option<Entity> {
    world
        .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?
        .iter(world)
        .next()
}

fn held(world: &World, id: &str) -> u32 {
    let player = player(world).expect("news craft: a player");
    world
        .get::<ShipInventory>(player)
        .expect("news craft: the tug has a hold")
        .count(&ItemDesignId::from(id))
}

fn credits(world: &World) -> u32 {
    let player = player(world).expect("news craft: a player");
    world
        .get::<ShipCredits>(player)
        .expect("news craft: the tug has a balance")
        .0
}

/// The queue's steps, as recipe ids in run order.
fn steps(world: &World) -> Vec<String> {
    world
        .try_query_filtered::<&ShipCraftQueue, With<PlayerSpaceshipMarker>>()
        .and_then(|mut query| query.iter(world).next().cloned())
        .map_or_else(Vec::new, |queue| {
            queue
                .steps
                .iter()
                .map(|step| step.recipe.to_string())
                .collect()
        })
}

fn interface_up(world: &World) -> bool {
    world
        .get_resource::<State<PauseStates>>()
        .is_some_and(|pause| *pause.get() == PauseStates::Interface)
}

/// The drawn texts under the node named `name`, depth first, skipping
/// tooltip panels and hidden nodes; an ellipsized name reads whole.
fn drawn_texts_under(world: &mut World, name: &str) -> Vec<String> {
    let Some(root) = world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, each)| each.as_str() == name)
        .map(|(entity, _)| entity)
    else {
        return Vec::new();
    };
    let mut texts = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if world
            .get::<nova_ui::prelude::TooltipPanel>(entity)
            .is_some()
            || world.get::<Visibility>(entity) == Some(&Visibility::Hidden)
        {
            continue;
        }
        if let Some(full) = world.get::<EllipsisText>(entity) {
            texts.push(full.0.clone());
        } else if let Some(text) = world.get::<Text>(entity) {
            texts.push(text.0.clone());
        }
        if let Some(span) = world.get::<TextSpan>(entity) {
            texts.push(span.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter().rev());
        }
    }
    texts
        .into_iter()
        .filter(|text| !text.trim().is_empty())
        .collect()
}

fn assert_the_staging(world: &mut World) {
    let player = player(world).expect("news craft: a player");
    assert!(
        world.get::<DockedShip>(player).is_none(),
        "news craft: the tug flies undocked"
    );
    for (id, count) in HOLD {
        assert_eq!(held(world, id), count, "news craft: {id} aboard");
    }
    assert_eq!(held(world, PACK_ITEM), 0, "news craft: no pack aboard");
    assert!(steps(world).is_empty(), "news craft: no queue at the start");
    info!("news craft: staged undocked with {HOLD:?} and {CREDITS} cr, no research granted");
}

/// The plan: one research pack, at Quantity 1, fed by the five material
/// steps from ore.
fn assert_the_plan(world: &mut World) {
    assert_eq!(
        world.resource::<InventoryRuntime>().picked_recipe(),
        Some(&RecipeDesignId::from(PACK_RECIPE)),
        "news craft: the research pack is picked"
    );
    assert_eq!(
        world.resource::<CraftRuntime>().batches(),
        1,
        "news craft: Quantity 1"
    );
    let recipe = drawn_texts_under(world, CRAFT_RECIPE);
    assert!(
        recipe.iter().any(|text| text == "Research pack"),
        "news craft: the recipe row makes a research pack: {recipe:?}"
    );
    let chain = drawn_texts_under(world, CRAFT_CHAIN);
    for material in ["Iron plate", "Water", "Ceramic", "Graphite", "Silicon"] {
        assert!(
            chain.iter().any(|text| text == material),
            "news craft: the plan crafts {material} first: {chain:?}"
        );
    }
    info!("news craft: PASS the plan: recipe {recipe:?}; feeding steps {chain:?}");
}

/// Craft queued the chain, and its ore left the hold.
fn assert_the_queue(world: &mut World) {
    let queued = steps(world);
    let mut sorted = queued.clone();
    sorted.sort();
    let mut want: Vec<String> = STEPS.iter().map(ToString::to_string).collect();
    want.sort();
    assert_eq!(sorted, want, "news craft: Craft queued the six steps");
    assert_eq!(
        queued.last().map(String::as_str),
        Some(PACK_RECIPE),
        "news craft: the pack runs last"
    );
    for (id, _) in HOLD {
        assert_eq!(
            held(world, id),
            0,
            "news craft: {id} left the hold at Craft"
        );
    }
    info!("news craft: PASS Craft queued {queued:?} and took the ore");
}

/// The outcome: the queue ran on the flight clock and the pack is aboard.
fn assert_the_outcome(world: &mut World) {
    assert!(steps(world).is_empty(), "news craft: the queue is done");
    assert_eq!(
        held(world, PACK_ITEM),
        1,
        "news craft: one research pack aboard"
    );
    for (id, _) in HOLD {
        assert_eq!(held(world, id), 0, "news craft: {id} spent");
    }
    for material in [
        "base/IronPlate",
        "base/Water",
        "base/Ceramic",
        "base/Graphite",
        "base/Silicon",
    ] {
        assert_eq!(
            held(world, material),
            0,
            "news craft: {material} went into the pack"
        );
    }
    assert_eq!(
        credits(world),
        CREDITS,
        "news craft: a Ship recipe takes no fee"
    );
    info!(
        "news craft: PASS the queue crafted one research pack from ore in flight: \
         {PACK_ITEM} 0 -> 1, ore spent, balance {CREDITS} cr unmoved"
    );
}

fn shot(
    script: AutopilotPlugin<GameStates>,
    label: &str,
    file: &'static str,
) -> AutopilotPlugin<GameStates> {
    script
        .step(format!("news craft: settle {label}"))
        .until(frames(SETTLE_FRAMES))
        .add()
        .step(format!("news craft: shoot {label}"))
        .on_enter(move |world: &mut World| shoot(world, file))
        .until(shot_written(file))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}

fn script() -> AutopilotPlugin<GameStates> {
    let script = AutopilotPlugin::<GameStates>::new()
        .step("news craft: load the void")
        .enter(GameStates::Loading)
        .until(and(
            state_is(GameStates::Playing),
            when(|world| player(world).is_some()),
        ))
        .deadline(LOAD_SECS)
        .add()
        .step("news craft: let the tug settle")
        .on_enter(hide_status_bar)
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("news craft: check the staging")
        .on_enter(assert_the_staging)
        .add()
        .step("news craft: press the interface key")
        .on_enter(press_action("interface_toggle"))
        .until(frames(1))
        .add()
        .step("news craft: let the interface key up")
        .on_enter(release_action("interface_toggle"))
        .until(when(interface_up))
        .deadline(BEAT_SECS)
        .add()
        .click_named(
            "news craft: open the Inventory tab",
            "InterfaceTabInventory",
            when(|world| {
                world.get_resource::<InterfacePaneType>() == Some(&InterfacePaneType::Inventory)
            }),
            BEAT_SECS,
        )
        .step("news craft: show the Craft list")
        .on_enter(|world: &mut World| {
            // A narrow pane folds the Craft list behind a switch; the wide
            // capture pane shows it beside the items.
            const CRAFT_LIST: &str = "InventoryList-Craft";
            if ui_node_rect(world, CRAFT_LIST).is_some() {
                let list = world
                    .query::<(Entity, &Name)>()
                    .iter(world)
                    .find_map(|(entity, name)| (name.as_str() == CRAFT_LIST).then_some(entity))
                    .expect("news craft: the Craft list switch");
                world.trigger(Activate { entity: list });
            }
        })
        .until(ui_node_present(craft_row_name(&RecipeDesignId::from(
            PACK_RECIPE,
        ))))
        .deadline(BEAT_SECS)
        .add()
        .click_named(
            "news craft: pick the research pack",
            &craft_row_name(&RecipeDesignId::from(PACK_RECIPE)),
            when(|world| {
                world.resource::<InventoryRuntime>().picked_recipe()
                    == Some(&RecipeDesignId::from(PACK_RECIPE))
            }),
            BEAT_SECS,
        )
        .step("news craft: the plan is drawn")
        .until(ui_node_present(CRAFT_CHAIN))
        .deadline(BEAT_SECS)
        .add()
        .step("news craft: settle the plan")
        // The picked row's tooltip would cover the Craft list in the shot.
        .on_enter(move_cursor(Vec2::new(760.0, 760.0)))
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("news craft: check the plan")
        .on_enter(assert_the_plan)
        .add();
    let script = shot(script, "the plan", PLAN_SHOT)
        .click_named(
            "news craft: Craft",
            CRAFT_BUTTON,
            when(|world| steps(world).len() == STEPS.len()),
            BEAT_SECS,
        )
        .step("news craft: check the queue")
        .on_enter(assert_the_queue)
        .add();
    shot(script, "the queue", QUEUE_SHOT)
        .step("news craft: press the interface key to fly on")
        .on_enter(press_action("interface_toggle"))
        .until(frames(1))
        .add()
        .step("news craft: let the key up and run the queue")
        .on_enter(release_action("interface_toggle"))
        .until(when(|world| {
            !interface_up(world) && steps(world).is_empty()
        }))
        .deadline(CHAIN_SECS)
        .add()
        .step("news craft: check the outcome")
        .on_enter(assert_the_outcome)
        .add()
}
