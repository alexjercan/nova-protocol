//! production_sandbox: the Production pane by hand, docked at a station you
//! do not own, with two stations you own and four production slots between
//! them.
//!
//! The void is `shared/ships_stations_void.rs`'s full cast, whose module doc
//! lists the DISCLOSED FIXTURE STATE, with this example's slots on top:
//!
//! - HOME, a station you own 4 km off, buys two slots past its first from
//!   your balance at the price table's first two prices: slot 1 makes
//!   Graphite, slot 2 Torpedo (its research takes Torpedo bays, and
//!   its hold has no Steel, so it is Blocked), slot 3 is empty;
//! - OUTPOST, a station you own 7 km off, takes [`OUTPOST_IRON`] Iron ore
//!   into its hold and its one slot makes Iron plate. Its research drops to
//!   the tree's root and its advancement to 0, so it is T1.
//!
//! What to try:
//!
//! 1. `Tab`, then the Production tab: one row per slot, station then slot.
//!    A Running slot fills its bar and counts down; Torpedo is Blocked, with
//!    Steel in red after its state; slot 3 reads Empty and Idle;
//! 2. the Station select and the State filter narrow the rows; the columns
//!    stay;
//! 3. pick a row: the detail names the slot's recipe and its state. Above
//!    the slot's recipe card, which counts what HOME holds against what a
//!    batch needs, an empty slot shows the recipe table and a slot that runs
//!    a recipe, Running or Blocked, its name and Stop. The table lists only
//!    the recipes the station can run, Torpedo too while HOME is short of
//!    Steel. Click a recipe row for the empty slot: its name and Stop take
//!    the table's place; Stop empties the slot and the table comes back. Stop
//!    OUTPOST's slot: its table lists Iron plate and no Steel, which a T1
//!    station cannot make;
//! 4. on the Stations tab HOME's Production block lists the slots, Show in
//!    Production comes back with HOME's slots only, and the `+` row arms
//!    the buy of slot 4: the row shows a check and an X, and nothing is
//!    spent. The X, `Esc` or any other button cancels it; the check, or a
//!    second press on the `+` row, buys the slot. While your balance is short
//!    of the price the row is dim and takes no press;
//! 5. in Production the `+` row under HOME's slots buys the next slot the
//!    same way.
//!
//! ```text
//! nix develop --command cargo run --example production_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk waits for the slots, checks that the empty slot's recipe table lists
//! Torpedo live, picks a recipe for that slot and checks that its name and
//! Stop replace the table, Stops it and checks that the table comes back.
//! It checks and shoots the detail head in both themes, then checks the
//! filters, the rows with Torpedo's missing Steel in its own column, and
//! that the Blocked slot shows its name and Stop and no table. It shoots
//! `production-game.png` and, in the Hardware theme,
//! `production-game-hardware.png` with `NOVA_CAPTURE=1`. On the Stations tab
//! it checks that HOME's Production block lists Running Graphite, Blocked
//! Torpedo with its missing Steel, Empty slot 3 and the `+` row at slot 4's
//! price, and shoots `production-stations.png`; with the balance one credit
//! short it checks that the `+` row takes no press and shoots
//! `production-stations-short.png`. With the balance back it presses the
//! `+` row and checks that the press spends nothing and puts the check and
//! the X in the row (`production-stations-armed.png`); the X, `Esc` and a
//! balance one credit short each cancel the buy with nothing spent. Then it
//! arms again and buys HOME's fourth slot with the check, once at its quote,
//! and checks that the `+` row stays up for the fifth at the list's last
//! step on. In Production it clicks HOME's `+` row
//! and checks that it arms the buy, spends nothing and puts the check and the
//! X in the row, with no buy in the detail (`production-buy-armed.png`). It
//! cancels with the X, arms again and cancels with `Esc`, arms again and
//! buys with the check, checks that HOME has five slots, then double-presses
//! the `+` row and checks that the first press spends nothing and the pair
//! buys one slot at its quote. Then it stops OUTPOST's slot, checks that its
//! recipe table lists Iron plate and no Steel, shoots
//! `production-picker-hardware.png` and `production-picker.png`, and exits.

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

use std::collections::BTreeSet;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;
use ships_stations_void::{body_id, books, staged, Staging, HOME_ID, OUTPOST_ID};

#[derive(Parser)]
#[command(name = "production_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "The Production pane by hand: two owned stations and four production slots",
    long_about = None
)]
struct Cli;

/// The recipe HOME's second slot runs: its hold has no Steel.
const HOME_BLOCKED_RECIPE: &str = "base/torpedo";
/// The recipe OUTPOST's slot runs.
const OUTPOST_RECIPE: &str = "base/iron_plate";
/// The Iron ore OUTPOST takes into its hold for its Iron plate.
const OUTPOST_IRON: u32 = 20;
/// The slots HOME runs once staged.
const HOME_SLOTS: usize = 3;
/// The node HOME's research takes so its line may make [`HOME_BLOCKED_RECIPE`].
const HOME_TORPEDO_NODE: &str = "base/torpedo_bays";

/// The slot staging's progress.
#[derive(Resource, Default, Debug)]
struct SlotStaging {
    /// HOME's two slots are asked for.
    bought: bool,
    /// The recipes and OUTPOST's iron are set.
    set: bool,
}

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(ships_stations_void::full_plugin)
        .build();
    app.init_resource::<SlotStaging>();
    app.add_systems(
        Update,
        stage_the_slots.run_if(in_state(GameStates::Playing)),
    );
    if std::env::var_os("NOVA_AUTOPILOT").is_none() {
        app.add_plugins(
            nova_protocol::nova_debug::diagnostics::DiagnosticsHintPlugin::new(
                "Tab, then Production: every slot of HOME and OUTPOST.",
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

/// Once the void's books are set: buy HOME two slots, then set the slots'
/// recipes and give OUTPOST its iron.
fn stage_the_slots(world: &mut World) {
    let booked = world
        .get_resource::<Staging>()
        .is_some_and(|staging| staging.booked);
    if !booked || books(world, OUTPOST_ID).is_none() {
        return;
    }
    if !world.resource::<SlotStaging>().bought {
        world.resource_mut::<SlotStaging>().bought = true;
        // The buys apply in order this frame, so each pays the price that
        // follows the `owned` slots before it.
        for owned in 1..HOME_SLOTS {
            let price_cr = STATION_ECONOMY
                .next_slot_price_cr(owned)
                .expect("production_sandbox: the price table prices HOME's slots");
            world.write_message(StationLedgerCommand::BuySlot {
                station: body_id(HOME_ID),
                price_cr,
            });
        }
        return;
    }
    if world.resource::<SlotStaging>().set
        || books(world, HOME_ID).is_none_or(|books| books.slots.len() != HOME_SLOTS)
    {
        return;
    }
    world.resource_mut::<SlotStaging>().set = true;
    let tree = world.resource::<GameResearchTree>().clone();
    // The section list follows the set, as the spawn derives it.
    let recipes = world.resource::<GameRecipes>().clone();
    let research = |held: BTreeSet<ResearchNodeDesignId>| {
        (
            StationBuilds(tree.sections(&recipes, &held)),
            StationResearch(held),
        )
    };
    if let Some(home) = staged(world, HOME_ID) {
        let mut held = world
            .get::<StationResearch>(home)
            .expect("production_sandbox: HOME holds research")
            .0
            .clone();
        held.extend(tree.closure(&HOME_TORPEDO_NODE.into()));
        world.entity_mut(home).insert(research(held));
    }
    let root = tree
        .starting_nodes()
        .next()
        .expect("production_sandbox: the merged tree has a root")
        .id
        .clone();
    if let Some(outpost) = staged(world, OUTPOST_ID) {
        world
            .entity_mut(outpost)
            .insert((research([root].into()), StationAdvancement(0.0)));
    }
    world.write_message(StationLedgerCommand::Make {
        station: body_id(HOME_ID),
        slot: 1,
        recipe: Some(HOME_BLOCKED_RECIPE.into()),
    });
    world.write_message(StationLedgerCommand::Make {
        station: body_id(OUTPOST_ID),
        slot: 0,
        recipe: Some(OUTPOST_RECIPE.into()),
    });
    let items = world.resource::<GameItems>().clone();
    if let Some(outpost) = staged(world, OUTPOST_ID) {
        if let Some(mut hold) = world.get_mut::<ShipInventory>(outpost) {
            hold.add(&items, &"base/IronOre".into(), OUTPOST_IRON);
        }
    }
}

mod smoke {
    use std::sync::Arc;

    use bevy::{
        ecs::message::{MessageCursor, Messages},
        ui::UiGlobalTransform,
    };
    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            pane::InterfacePaneType,
            production::prelude::{
                ProductionRuntime, SlotKey, PRODUCTION_ADD_SLOT_PREFIX, PRODUCTION_DETAIL,
                PRODUCTION_HEAD_STATE, PRODUCTION_RECIPE_NAME, PRODUCTION_RECIPE_ROW_PREFIX,
                PRODUCTION_ROW_PREFIX, PRODUCTION_STATE_PREFIX, PRODUCTION_STOP, PRODUCTION_TABLE,
            },
            slot_buy::prelude::{SLOT_BUY_CANCEL, SLOT_BUY_CONFIRM},
            stations::prelude::{
                StationPickType, StationsRuntime, STATIONS_BUY_SLOT, STATIONS_DETAIL,
                STATIONS_SHOW_PRODUCTION,
            },
        },
    };
    use nova_ui::{
        prelude::{EllipsisText, RecipePlanLine, Tooltip, TooltipPanel},
        theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    };

    use super::*;

    /// Seconds the walk gives the void to load, land, dock and hire.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a pane gets to settle before its check and its shot.
    const SETTLE_FRAMES: u32 = 20;
    /// Frames a theme switch gets to repaint.
    const THEME_FRAMES: u32 = 30;
    /// The recipe the walk picks for HOME's empty slot.
    const PICKED_RECIPE: &str = "base/frame";
    /// The frames the walk shoots.
    const PHOSPHOR_SHOT: &str = "production-game.png";
    const HARDWARE_SHOT: &str = "production-game-hardware.png";
    const PICKER_HARDWARE_SHOT: &str = "production-picker-hardware.png";
    const PICKER_PHOSPHOR_SHOT: &str = "production-picker.png";
    const ARMED_SHOT: &str = "production-buy-armed.png";
    const STATIONS_SHOT: &str = "production-stations.png";
    const STATIONS_ARMED_SHOT: &str = "production-stations-armed.png";
    const STATIONS_SHORT_SHOT: &str = "production-stations-short.png";
    /// The longer recipe the head round runs in HOME's empty slot, by name
    /// and by id.
    const LONG_RECIPE: &str = "Research pack";
    const LONG_RECIPE_ID: &str = "base/research_pack";
    /// The T2 recipe that T1 OUTPOST, with no research for it, cannot make.
    const LOCKED_RECIPE: &str = "base/steel";

    /// The player's balance to compare with or set back: from before the walk
    /// sets it short, or before it arms a slot buy.
    #[derive(Resource)]
    struct HeldCredits(u32);

    /// The right edges of the detail head's recipe track and of its state
    /// chip, by theme, as the theme's first head laid them out.
    #[derive(Resource, Default, Debug)]
    struct HeadAnchors(Vec<(String, [f32; 2])>);

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The slots are staged and the full cast stands.
    fn slots_stand(world: &World) -> bool {
        let staged_up = world
            .get_resource::<Staging>()
            .is_some_and(|staging| staging.docked && staging.hired);
        let home_set = books(world, HOME_ID).is_some_and(|books| {
            books.slots.len() == HOME_SLOTS
                && books.slots[1].make.as_ref().map(ToString::to_string)
                    == Some(HOME_BLOCKED_RECIPE.to_string())
        });
        let outpost_set = books(world, OUTPOST_ID).is_some_and(|books| {
            books.slots[0].make.as_ref().map(ToString::to_string)
                == Some(OUTPOST_RECIPE.to_string())
        });
        staged_up && home_set && outpost_set
    }

    /// The names of every node named with `prefix`, in tree order from each
    /// UI root.
    fn rows_named(world: &mut World, prefix: &str) -> Vec<String> {
        let mut roots = world.query_filtered::<Entity, (With<Node>, Without<ChildOf>)>();
        let mut stack: Vec<Entity> = roots.iter(world).collect();
        stack.reverse();
        let mut out = Vec::new();
        while let Some(entity) = stack.pop() {
            if let Some(row) = world
                .get::<Name>(entity)
                .and_then(|name| name.as_str().strip_prefix(prefix))
            {
                out.push(row.to_string());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        out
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

    /// The price of the slot after `slots` slots.
    fn slot_price(_world: &World, slots: usize) -> u32 {
        STATION_ECONOMY
            .next_slot_price_cr(slots)
            .expect("production_sandbox: the next slot has a price")
    }

    /// Set the player's balance to `credits_cr`.
    fn set_player_credits(world: &mut World, credits_cr: u32) {
        let player = staged(world, station_void::PLAYER_ID)
            .expect("production_sandbox: the player is staged");
        world
            .get_mut::<ShipCredits>(player)
            .expect("production_sandbox: the player has a balance")
            .0 = credits_cr;
    }

    /// The Stations detail of HOME: the Production pane's columns, Running
    /// Graphite, Blocked Torpedo with Steel beside its state, Empty slot 3,
    /// then the `+` row for slot 4 at its price.
    fn assert_the_stations_production(world: &mut World) {
        let texts = texts_under(world, STATIONS_DETAIL);
        let price = STATION_ECONOMY
            .next_slot_price_cr(3)
            .expect("production_sandbox: slot 4 has a price");
        for word in [
            "#",
            "Recipe",
            "State",
            "Graphite",
            "Running",
            "Torpedo",
            "Blocked",
            "Empty",
            "+",
            "Buy slot 4",
        ] {
            assert!(
                texts.iter().any(|text| text == word),
                "production_sandbox: the Stations Production block shows '{word}': {texts:?}"
            );
        }
        assert!(
            texts.iter().any(|text| text.contains("Steel")),
            "production_sandbox: the Blocked row names its missing Steel: {texts:?}"
        );
        assert!(
            texts
                .iter()
                .any(|text| text == &cr_digits(u64::from(price))),
            "production_sandbox: the + row shows the {price} cr price: {texts:?}"
        );
        info!(
            "production_sandbox: PASS the Stations Production block lists Running, Blocked and \
             the + row at {price} cr"
        );
    }

    /// The button named `name` is up and live.
    fn live(world: &mut World, name: &str) -> bool {
        let mut buttons = world.query::<(&Name, Has<bevy::ui::InteractionDisabled>)>();
        buttons
            .iter(world)
            .any(|(each, disabled)| each.as_str() == name && !disabled)
    }

    /// The name of HOME's `+` row.
    fn add_row() -> String {
        format!("{PRODUCTION_ADD_SLOT_PREFIX}HOME")
    }

    /// The rapid double press on HOME's `+` row: slot 6's price when it
    /// began, the balance then, and every buy of a HOME slot written since.
    #[derive(Resource)]
    struct RapidBuy {
        quote_cr: u32,
        credits_cr: u32,
        cursor: MessageCursor<StationLedgerCommand>,
        buys: Vec<u32>,
    }

    /// Add the prices of the HOME slot buys written since the last read.
    fn read_buys(world: &mut World) {
        world.resource_scope(|world, mut rapid: Mut<RapidBuy>| {
            let messages = world.resource::<Messages<StationLedgerCommand>>();
            let RapidBuy { cursor, buys, .. } = &mut *rapid;
            buys.extend(cursor.read(messages).filter_map(|command| match command {
                StationLedgerCommand::BuySlot { station, price_cr }
                    if *station == body_id(HOME_ID) =>
                {
                    Some(*price_cr)
                }
                _ => None,
            }));
        });
    }

    /// Between the presses, after the first one's release: no buy is
    /// written, HOME keeps five slots and the balance is whole.
    fn assert_the_first_press_spent_nothing(world: &mut World) {
        let rapid = world.resource::<RapidBuy>();
        assert!(
            rapid.buys.is_empty(),
            "production_sandbox: the first press writes no buy: {:?}",
            rapid.buys
        );
        assert_eq!(
            ships_stations_void::player_credits(world),
            rapid.credits_cr,
            "production_sandbox: the first press spends nothing"
        );
        assert_eq!(
            books(world, HOME_ID).map(|books| books.slots.len()),
            Some(5),
            "production_sandbox: the first press buys no slot"
        );
        info!("production_sandbox: PASS the first of a double press spends nothing");
    }

    /// After the double press: one buy at the quote, one slot more, the
    /// balance down by the quote, and nothing left armed.
    fn assert_one_buy_at_the_quote(world: &mut World) {
        read_buys(world);
        let rapid = world.resource::<RapidBuy>();
        let (quote_cr, credits_cr) = (rapid.quote_cr, rapid.credits_cr);
        assert_eq!(
            rapid.buys,
            [quote_cr],
            "production_sandbox: the double press writes one buy at the quote"
        );
        assert_eq!(
            books(world, HOME_ID).map(|books| books.slots.len()),
            Some(6),
            "production_sandbox: the double press buys one slot"
        );
        assert_eq!(
            ships_stations_void::player_credits(world),
            credits_cr - quote_cr,
            "production_sandbox: the double press spends the quote once"
        );
        assert!(
            rows_named(world, SLOT_BUY_CONFIRM).is_empty(),
            "production_sandbox: the buy leaves nothing armed"
        );
        info!("production_sandbox: PASS a double press on + buys one slot at {quote_cr} cr");
    }

    /// `what` bought nothing: HOME keeps `slots` slots and the player the
    /// held balance.
    fn assert_nothing_bought(world: &mut World, slots: usize, what: &str) {
        assert_eq!(
            books(world, HOME_ID).map(|books| books.slots.len()),
            Some(slots),
            "production_sandbox: {what} buys nothing"
        );
        assert_eq!(
            ships_stations_void::player_credits(world),
            world.resource::<HeldCredits>().0,
            "production_sandbox: {what} spends nothing"
        );
    }

    /// The check and the X of an armed buy are in the row named `row`.
    fn assert_the_ask_is_in(world: &mut World, row: &str) {
        for control in [SLOT_BUY_CONFIRM, SLOT_BUY_CANCEL] {
            let entity = world
                .query::<(Entity, &Name)>()
                .iter(world)
                .find(|(_, name)| name.as_str() == control)
                .map(|(entity, _)| entity)
                .unwrap_or_else(|| panic!("production_sandbox: the armed buy shows {control}"));
            let in_the_row = std::iter::successors(Some(entity), |at| {
                world.get::<ChildOf>(*at).map(ChildOf::parent)
            })
            .any(|at| {
                world
                    .get::<Name>(at)
                    .is_some_and(|name| name.as_str() == row)
            });
            assert!(in_the_row, "production_sandbox: {control} is in {row}");
        }
    }

    /// The armed `+` row bought nothing, the row holds the check and the X,
    /// and the detail shows no buy.
    fn assert_the_armed_buy(world: &mut World) {
        assert_nothing_bought(world, 4, "the first press on +");
        assert_the_ask_is_in(world, &add_row());
        let detail = texts_under(world, PRODUCTION_DETAIL);
        for word in ["Price", "You have", "35,000", "Confirm", "Cancel"] {
            assert!(
                !detail.iter().any(|text| text.contains(word)),
                "production_sandbox: the detail shows no buy, so no {word}: {detail:?}"
            );
        }
        assert!(
            !detail.iter().any(|text| text.starts_with("Buy slot")),
            "production_sandbox: the detail asks no buy question: {detail:?}"
        );
        info!(
            "production_sandbox: PASS the first press on + arms the buy in its row and spends \
             nothing, and the detail shows no buy"
        );
    }

    /// The rows read HOME's three slots then OUTPOST's one, Torpedo
    /// Blocked on Steel and slot 3 Empty and Idle. The unlabeled column after
    /// State holds Torpedo's missing Steel and is empty on the other rows.
    fn assert_the_rows(world: &mut World) {
        let rows = rows_named(world, PRODUCTION_ROW_PREFIX);
        assert_eq!(
            rows,
            ["HOME-1", "HOME-2", "HOME-3", "OUTPOST-1"],
            "production_sandbox: one row per slot, station then slot"
        );
        let torpedo = texts_under(world, &format!("{PRODUCTION_ROW_PREFIX}HOME-2"));
        for word in ["Torpedo", "Blocked", "Steel"] {
            assert!(
                torpedo.iter().any(|text| text == word),
                "production_sandbox: HOME slot 2 reads {word}: {torpedo:?}"
            );
        }
        let empty = texts_under(world, &format!("{PRODUCTION_ROW_PREFIX}HOME-3"));
        for word in ["Empty", "Idle"] {
            assert!(
                empty.iter().any(|text| text == word),
                "production_sandbox: HOME slot 3 reads {word}: {empty:?}"
            );
        }
        let plate = texts_under(world, &format!("{PRODUCTION_ROW_PREFIX}OUTPOST-1"));
        assert!(
            plate.iter().any(|text| text == "Running"),
            "production_sandbox: OUTPOST's Iron plate runs: {plate:?}"
        );
        // The direct texts of each cell of the table row named `name`, or of
        // the head row for the table's own name, in column order.
        let mut cells = |name: &str| -> Vec<Vec<String>> {
            let entity = world
                .query::<(Entity, &Name)>()
                .iter(world)
                .find(|(_, each)| each.as_str() == name)
                .map(|(entity, _)| entity)
                .unwrap_or_else(|| panic!("production_sandbox: {name} is up"));
            let children = |of: Entity| {
                world
                    .get::<Children>(of)
                    .map_or_else(Vec::new, |children| children.to_vec())
            };
            let row = if name == PRODUCTION_TABLE {
                children(entity)[0]
            } else {
                entity
            };
            children(row)
                .into_iter()
                .map(|cell| {
                    children(cell)
                        .into_iter()
                        .filter_map(|child| world.get::<Text>(child).map(|text| text.0.clone()))
                        .collect()
                })
                .collect()
        };
        let columns = cells(PRODUCTION_TABLE).concat();
        assert_eq!(
            columns,
            ["Station", "#", "Recipe", "State", "", "Time left"],
            "production_sandbox: the missing input's column follows State and has no label"
        );
        // Each child of a slot row with every text under it, in order. The
        // row's children are not only its cells, so the missing input's cell
        // is found as the one after the cell that holds the State word.
        let deep_cells = |world: &World, name: &str| -> Vec<Vec<String>> {
            let row = world
                .try_query::<(Entity, &Name)>()
                .and_then(|mut named| {
                    named
                        .iter(world)
                        .find(|(_, each)| each.as_str() == name)
                        .map(|(entity, _)| entity)
                })
                .unwrap_or_else(|| panic!("production_sandbox: {name} is up"));
            let texts = |cell: Entity| {
                let mut stack = vec![cell];
                let mut out = Vec::new();
                while let Some(entity) = stack.pop() {
                    if let Some(text) = world.get::<Text>(entity) {
                        out.push(text.0.clone());
                    }
                    if let Some(children) = world.get::<Children>(entity) {
                        stack.extend(children.iter().rev());
                    }
                }
                out
            };
            world
                .get::<Children>(row)
                .map_or_else(Vec::new, |children| children.iter().map(texts).collect())
        };
        for (row, state, missing) in [
            ("HOME-1", "Running", None),
            ("HOME-2", "Blocked", Some("Steel")),
            ("HOME-3", "Idle", None),
            ("OUTPOST-1", "Running", None),
        ] {
            let row_cells = deep_cells(world, &format!("{PRODUCTION_ROW_PREFIX}{row}"));
            let after_state = row_cells
                .iter()
                .position(|cell| cell.iter().any(|text| text == state))
                .and_then(|at| row_cells.get(at + 1))
                .unwrap_or_else(|| {
                    panic!("production_sandbox: {row} has a cell after its {state}: {row_cells:?}")
                });
            assert_eq!(
                after_state,
                &missing.into_iter().collect::<Vec<_>>(),
                "production_sandbox: {row}'s missing input cell, in {row_cells:?}"
            );
        }
        info!(
            "production_sandbox: PASS one row per slot with its state, and Steel in the unlabeled \
             column of the Blocked row only"
        );
    }

    /// The recipe name reads `recipe` and no recipe table is up.
    fn assert_the_name_in_place_of_the_table(world: &mut World, recipe: &str) {
        assert_eq!(
            texts_under(world, PRODUCTION_RECIPE_NAME),
            [recipe],
            "production_sandbox: the detail names the slot's recipe"
        );
        assert!(
            rows_named(world, PRODUCTION_RECIPE_ROW_PREFIX).is_empty(),
            "production_sandbox: a slot that runs a recipe shows no recipe table"
        );
    }

    /// The detail of the picked Blocked Torpedo slot: its name and a live
    /// Stop in place of the table, the card counts what HOME holds.
    fn assert_the_detail(world: &mut World) {
        assert!(
            live(world, PRODUCTION_STOP),
            "production_sandbox: Stop is live on a slot that runs a recipe"
        );
        assert_the_name_in_place_of_the_table(world, "Torpedo");
        let detail = texts_under(
            world,
            nova_protocol::nova_interface::production::prelude::PRODUCTION_DETAIL,
        );
        for word in ["Torpedo", "Steel", "×", "0/2"] {
            assert!(
                detail.iter().any(|text| text.trim() == word),
                "production_sandbox: the detail reads {word}: {detail:?}"
            );
        }
        for word in ["Needs", "Makes"] {
            assert!(
                !detail.iter().any(|text| text == word),
                "production_sandbox: the recipe card labels no side, as Craft's: {detail:?}"
            );
        }
        let mut lines = world.query::<(&UiGlobalTransform, &RecipePlanLine)>();
        let (needs, outs): (Vec<_>, Vec<_>) = lines.iter(world).partition(|(_, line)| !line.output);
        let need_x = needs
            .iter()
            .map(|(at, _)| at.translation.x)
            .fold(f32::MIN, f32::max);
        let out_x = outs
            .iter()
            .map(|(at, _)| at.translation.x)
            .fold(f32::MAX, f32::min);
        assert!(
            !needs.is_empty() && !outs.is_empty() && need_x < out_x,
            "production_sandbox: compact recipe inputs are left of its output"
        );
        info!(
            "production_sandbox: PASS the Blocked slot's detail holds its name, Stop and the \
             unlabeled recipe card, needs left of outs, and no table"
        );
    }

    /// The laid-out box of what the node named `cell` shows: its child that
    /// is not its hover panel, which a clipped cell does not shrink.
    fn content_rect(world: &mut World, cell: &str) -> Rect {
        let mut named = world.query::<(&Name, &Children)>();
        let children: Vec<Entity> = named
            .iter(world)
            .find(|(name, _)| name.as_str() == cell)
            .map(|(_, children)| children.to_vec())
            .unwrap_or_default();
        let child = children
            .into_iter()
            .find(|child| !world.entity(*child).contains::<TooltipPanel>())
            .unwrap_or_else(|| panic!("production_sandbox: {cell} holds its content"));
        let node = world.get::<ComputedNode>(child).expect("laid out");
        let at = world.get::<UiGlobalTransform>(child).expect("placed");
        let scale = node.inverse_scale_factor() * world.resource::<UiScale>().0;
        let rect = Rect::from_center_size(at.translation * scale, node.size() * scale);
        assert!(
            rect.width() > 0.0,
            "production_sandbox: {cell}'s content is laid out: {rect:?}"
        );
        rect
    }

    /// The detail head reads `recipe` and `state` on a 1920x1080 window at
    /// scale 1.0. The chip ends at the head's right edge, the recipe's track
    /// ends before the state cell, and the track and the chip end where the
    /// theme's first head put them.
    fn assert_head(world: &mut World, recipe: &str, state: &str) {
        let window = world
            .query_filtered::<&Window, With<bevy::window::PrimaryWindow>>()
            .single(world)
            .expect("one primary window");
        let shape = (
            window.resolution.width(),
            window.resolution.height(),
            window.resolution.scale_factor(),
        );
        let ui_scale = world.resource::<UiScale>().0;
        assert_eq!((shape.2, ui_scale), (1.0, 1.0));
        let detail = texts_under(world, PRODUCTION_DETAIL);
        assert!(
            detail.iter().any(|text| text == recipe) && detail.iter().any(|text| text == state),
            "production_sandbox: the head reads {recipe} and {state}: {detail:?}"
        );
        let state_cell = ui_node_rect(world, PRODUCTION_HEAD_STATE).expect("the state cell");
        let chip = content_rect(world, PRODUCTION_HEAD_STATE);
        let head = world
            .query::<(&Name, &ChildOf)>()
            .iter(world)
            .find(|(name, _)| name.as_str() == PRODUCTION_HEAD_STATE)
            .map(|(_, parent)| parent.parent())
            .expect("production_sandbox: the head row");
        // The recipe's name also stands in the slot rows; only the one under
        // the head row is its title.
        let under_head = |world: &World, mut entity: Entity| {
            while let Some(parent) = world.get::<ChildOf>(entity) {
                if parent.parent() == head {
                    return true;
                }
                entity = parent.parent();
            }
            false
        };
        let mut title = world.query::<(Entity, &ChildOf, &EllipsisText)>();
        let title_cell = title
            .iter(world)
            .find(|(entity, _, text)| text.0 == recipe && under_head(world, *entity))
            .map(|(_, parent, _)| parent.parent())
            .expect("production_sandbox: the head's title cell");
        let rect_of = |entity: Entity| {
            let node = world.get::<ComputedNode>(entity).expect("laid out");
            let at = world.get::<UiGlobalTransform>(entity).expect("placed");
            let scale = node.inverse_scale_factor() * ui_scale;
            Rect::from_center_size(at.translation * scale, node.size() * scale)
        };
        let head_rect = rect_of(head);
        let title_rect = rect_of(title_cell);
        assert!(
            (chip.max.x - head_rect.max.x).abs() <= 0.5,
            "production_sandbox: {recipe} {state}: the chip {chip:?} ends at the right edge of \
             the head {head_rect:?}"
        );
        assert!(
            title_rect.max.x <= state_cell.min.x + 0.5,
            "production_sandbox: the recipe track {title_rect:?} ends before the state cell \
             {state_cell:?}"
        );
        if recipe != "Empty" {
            let full = world.get::<Tooltip>(title_cell).map(|hint| hint.0.clone());
            assert_eq!(
                full.as_deref(),
                Some(recipe),
                "production_sandbox: the recipe's hover reads its whole name"
            );
        }
        let theme = world.resource::<SelectedUiTheme>().0.clone();
        let anchors = [title_rect.max.x, chip.max.x];
        let known = world
            .get_resource_or_init::<HeadAnchors>()
            .0
            .iter()
            .find(|(each, _)| *each == theme)
            .map(|(_, first)| *first);
        match known {
            None => world
                .resource_mut::<HeadAnchors>()
                .0
                .push((theme.clone(), anchors)),
            Some(first) => assert!(
                first.iter().zip(anchors).all(|(a, b)| (a - b).abs() < 0.5),
                "production_sandbox: {theme} {recipe} {state} moved the head: {anchors:?}, \
                 first {first:?}"
            ),
        }
        info!(
            "production_sandbox: PASS {theme} head of {recipe} {state}: chip right edge {:.1} \
             at head right edge {:.1}, recipe track ends at {:.1} before the state cell at {:.1}",
            chip.max.x, head_rect.max.x, title_rect.max.x, state_cell.min.x
        );
    }

    /// Pick HOME's slot `slot`, then check and shoot its head as `shot`.
    fn head_beat(
        script: AutopilotPlugin<GameStates>,
        slot: usize,
        recipe: &'static str,
        state: &'static str,
        shot: String,
    ) -> AutopilotPlugin<GameStates> {
        let written = shot.clone();
        script
            .step(format!(
                "production sandbox: pick HOME's slot {} for the head",
                slot + 1
            ))
            .on_enter(move |world: &mut World| pick(world, HOME_ID, slot))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!(
                "production sandbox: check and shoot the {recipe} head"
            ))
            .on_enter(move |world: &mut World| {
                assert_head(world, recipe, state);
                shoot(world, &shot);
            })
            .until(shot_written(written))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }

    /// Switch the theme to `theme` and let it repaint.
    fn theme_beat(
        script: AutopilotPlugin<GameStates>,
        theme: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!(
                "production sandbox: switch the head round to {theme}"
            ))
            .on_enter(move |world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
            })
            .until(frames(THEME_FRAMES))
            .add()
    }

    /// Pick HOME's slot 3, run [`LONG_RECIPE`] in it, then check and shoot
    /// its head as `shot`.
    fn long_beat(script: AutopilotPlugin<GameStates>, shot: String) -> AutopilotPlugin<GameStates> {
        let written = shot.clone();
        script
            .step("production sandbox: pick HOME's empty slot for the longer recipe")
            .on_enter(|world: &mut World| pick(world, HOME_ID, 2))
            .until(ui_node_present(recipe_row(LONG_RECIPE_ID)))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "production sandbox: run the longer recipe",
                &recipe_row(LONG_RECIPE_ID),
                ui_node_present(PRODUCTION_RECIPE_NAME),
                BEAT_SECS,
            )
            .step("production sandbox: settle the longer recipe")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check and shoot the longer head")
            .on_enter(move |world: &mut World| {
                let run = texts_under(world, PRODUCTION_DETAIL);
                let state = ["Running", "Blocked"]
                    .into_iter()
                    .find(|word| run.iter().any(|text| text == word))
                    .expect("production_sandbox: the longer recipe runs or waits");
                assert_head(world, LONG_RECIPE, state);
                shoot(world, &shot);
            })
            .until(shot_written(written))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .click_named(
                "production sandbox: Stop the longer recipe",
                PRODUCTION_STOP,
                when(|world| {
                    books(world, HOME_ID).is_some_and(|books| books.slots[2].make.is_none())
                }),
                BEAT_SECS,
            )
    }

    /// The head round, in Phosphor then in Hardware: Running Graphite,
    /// Blocked Torpedo, the Idle empty slot, then the longer Research pack in
    /// it, which Stop empties again. Each head keeps its recipe track and
    /// state chip where the theme's first put them; each is shot as
    /// `production-head-<state>-<theme>.png`.
    fn head_round(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let mut script = script;
        for (theme, tag) in [
            (PHOSPHOR_THEME_ID, "phosphor"),
            (HARDWARE_THEME_ID, "hardware"),
        ] {
            script = theme_beat(script, theme);
            let shot = |what: &str| format!("production-head-{what}-{tag}.png");
            script = head_beat(script, 0, "Graphite", "Running", shot("running"));
            script = head_beat(script, 1, "Torpedo", "Blocked", shot("blocked"));
            script = head_beat(script, 2, "Empty", "Idle", shot("idle"));
            script = long_beat(script, shot("long"));
        }
        theme_beat(script, PHOSPHOR_THEME_ID)
    }

    /// The name of the recipe table's row for `recipe`.
    fn recipe_row(recipe: &str) -> String {
        format!("{PRODUCTION_RECIPE_ROW_PREFIX}{recipe}")
    }

    /// HOME's slot `slot` runs `recipe`.
    fn home_slot_makes(world: &World, slot: usize, recipe: &str) -> bool {
        books(world, HOME_ID)
            .and_then(|books| books.slots.get(slot)?.make.as_ref())
            .is_some_and(|make| make.to_string() == recipe)
    }

    /// Pick `slot` of `station` on the Production pane.
    fn pick(world: &mut World, station: &str, slot: usize) {
        let mut runtime = world.resource_mut::<ProductionRuntime>();
        runtime.show(None);
        runtime.picked = Some(SlotKey {
            station: body_id(station),
            slot,
        });
        station_void::open_pane(world, InterfacePaneType::Production);
    }

    /// OUTPOST's recipe table at the T1 floor: Iron plate is live, and
    /// Steel, which OUTPOST cannot make, is not listed.
    fn assert_the_t1_picker(world: &mut World) {
        assert!(
            live(world, &recipe_row(OUTPOST_RECIPE)),
            "production_sandbox: OUTPOST's table offers Iron plate"
        );
        assert!(
            rows_named(world, &recipe_row(LOCKED_RECIPE)).is_empty(),
            "production_sandbox: OUTPOST's table does not list Steel"
        );
        info!("production_sandbox: PASS OUTPOST's table lists Iron plate and no Steel");
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("production sandbox: load the void, dock and stage the slots")
            .enter(GameStates::Loading)
            .until(when(slots_stand))
            .diagnose(|world| {
                format!(
                    "{:?}, {:?}, HOME slots {:?}",
                    world.get_resource::<Staging>(),
                    world.get_resource::<SlotStaging>(),
                    books(world, HOME_ID).map(|books| books.slots.clone())
                )
            })
            .deadline(LOAD_SECS)
            .add()
            .step("production sandbox: open the Production tab on HOME's slot 3")
            .on_enter(|world: &mut World| pick(world, HOME_ID, 2))
            .until(ui_node_present(recipe_row(PICKED_RECIPE)))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: check HOME's recipe table")
            .on_enter(|world: &mut World| {
                assert!(
                    live(world, &recipe_row(HOME_BLOCKED_RECIPE)),
                    "production_sandbox: HOME's table offers Torpedo while HOME is short of Steel"
                );
                info!("production_sandbox: PASS HOME's table lists Torpedo, short of Steel, live");
            })
            .until(frames(1))
            .add()
            .click_named(
                "production sandbox: run Frame in slot 3",
                &recipe_row(PICKED_RECIPE),
                when(|world| home_slot_makes(world, 2, PICKED_RECIPE)),
                BEAT_SECS,
            )
            .step("production sandbox: the name and Stop replace the table")
            .until(ui_node_present(PRODUCTION_RECIPE_NAME))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: check the picked slot's detail")
            .on_enter(|world: &mut World| {
                assert_the_name_in_place_of_the_table(world, "Frame");
                info!("production_sandbox: PASS a pick shows the recipe's name and Stop, no table");
            })
            .until(frames(1))
            .add()
            .click_named(
                "production sandbox: Stop slot 3",
                PRODUCTION_STOP,
                when(|world| {
                    books(world, HOME_ID).is_some_and(|books| books.slots[2].make.is_none())
                }),
                BEAT_SECS,
            )
            .step("production sandbox: the table comes back on the stopped slot")
            .until(ui_node_present(recipe_row(PICKED_RECIPE)))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: the pick and Stop landed")
            .on_enter(|_: &mut World| {
                info!("production_sandbox: PASS a recipe pick fills the empty slot and Stop empties it");
            })
            .until(frames(1))
            .add();
        head_round(script)
            .click_named(
                "production sandbox: filter Blocked",
                &format!("{PRODUCTION_STATE_PREFIX}Blocked"),
                when(|world| {
                    world
                        .get_resource::<ProductionRuntime>()
                        .is_some_and(|runtime| {
                            runtime.picked.as_ref().is_some_and(|key| key.slot == 1)
                        })
                }),
                BEAT_SECS,
            )
            .step("production sandbox: settle Blocked")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check Blocked")
            .on_enter(|world: &mut World| {
                let rows = rows_named(world, PRODUCTION_ROW_PREFIX);
                assert_eq!(
                    rows,
                    ["HOME-2"],
                    "production_sandbox: Blocked shows the Torpedo slot only"
                );
                info!("production_sandbox: PASS the State filter changes the rows");
            })
            .until(frames(1))
            .add()
            .click_named(
                "production sandbox: filter All",
                &format!("{PRODUCTION_STATE_PREFIX}All"),
                when(|world| {
                    world
                        .get_resource::<ProductionRuntime>()
                        .is_some_and(|runtime| runtime.picked.is_some())
                }),
                BEAT_SECS,
            )
            .step("production sandbox: settle All")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check the rows and the detail, and shoot")
            .on_enter(|world: &mut World| {
                assert_the_rows(world);
                assert_the_detail(world);
                shoot(world, PHOSPHOR_SHOT);
            })
            .until(shot_written(PHOSPHOR_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("production sandbox: switch to the Hardware theme")
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = HARDWARE_THEME_ID.to_string();
            })
            .until(frames(THEME_FRAMES))
            .add()
            .step("production sandbox: shoot Hardware")
            .on_enter(|world: &mut World| shoot(world, HARDWARE_SHOT))
            .until(shot_written(HARDWARE_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("production sandbox: open HOME on the Stations tab")
            .on_enter(|world: &mut World| {
                world.resource_mut::<StationsRuntime>().picked =
                    Some(StationPickType::Owned(body_id(HOME_ID)));
                station_void::open_pane(world, InterfacePaneType::Stations);
            })
            .until(ui_node_present(STATIONS_BUY_SLOT))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: Stations in the Phosphor theme")
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
            })
            .until(frames(THEME_FRAMES))
            .add()
            .step("production sandbox: check HOME's Stations Production block and shoot")
            .on_enter(|world: &mut World| {
                assert!(
                    live(world, STATIONS_BUY_SLOT),
                    "production_sandbox: the + row takes a press while the player can pay"
                );
                assert_the_stations_production(world);
                shoot(world, STATIONS_SHOT);
            })
            .until(shot_written(STATIONS_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("production sandbox: set the balance one credit short of slot 4")
            .on_enter(|world: &mut World| {
                let credits_cr = ships_stations_void::player_credits(world);
                world.insert_resource(HeldCredits(credits_cr));
                set_player_credits(world, slot_price(world, 3) - 1);
            })
            .until(when(|world| {
                world
                    .try_query::<(&Name, Has<bevy::ui::InteractionDisabled>)>()
                    .is_some_and(|mut rows| {
                        rows.iter(world)
                            .any(|(name, disabled)| name.as_str() == STATIONS_BUY_SLOT && disabled)
                    })
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: settle the short + row")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: shoot the short + row")
            .on_enter(|world: &mut World| shoot(world, STATIONS_SHORT_SHOT))
            .until(shot_written(STATIONS_SHORT_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("production sandbox: set the balance back and the Hardware theme")
            .on_enter(|world: &mut World| {
                let held = world
                    .remove_resource::<HeldCredits>()
                    .expect("production_sandbox: the balance was held");
                set_player_credits(world, held.0);
                world.resource_mut::<SelectedUiTheme>().0 = HARDWARE_THEME_ID.to_string();
            })
            .until(when(|world| {
                world
                    .try_query::<(&Name, Has<bevy::ui::InteractionDisabled>)>()
                    .is_some_and(|mut rows| {
                        rows.iter(world)
                            .any(|(name, disabled)| name.as_str() == STATIONS_BUY_SLOT && !disabled)
                    })
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: settle the Hardware theme")
            .until(frames(THEME_FRAMES))
            .add()
            .step("production sandbox: hold the balance before the Stations arm")
            .on_enter(|world: &mut World| {
                let credits_cr = ships_stations_void::player_credits(world);
                world.insert_resource(HeldCredits(credits_cr));
            })
            .until(frames(1))
            .add()
            .click_named(
                "production sandbox: arm the Stations + row",
                STATIONS_BUY_SLOT,
                ui_node_present(SLOT_BUY_CONFIRM),
                BEAT_SECS,
            )
            .step("production sandbox: settle the armed Stations + row")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check the armed Stations + row and shoot")
            .on_enter(|world: &mut World| {
                assert_nothing_bought(world, 3, "the first press on the Stations +");
                assert_the_ask_is_in(world, STATIONS_BUY_SLOT);
                shoot(world, STATIONS_ARMED_SHOT);
            })
            .until(shot_written(STATIONS_ARMED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .click_named(
                "production sandbox: cancel the Stations buy with its X",
                SLOT_BUY_CANCEL,
                nova_autopilot::prelude::not(ui_node_present(SLOT_BUY_CONFIRM)),
                BEAT_SECS,
            )
            .step("production sandbox: settle the Stations X")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check the Stations X")
            .on_enter(|world: &mut World| assert_nothing_bought(world, 3, "the Stations X"))
            .until(frames(1))
            .add()
            .click_named(
                "production sandbox: arm the Stations + row for Esc",
                STATIONS_BUY_SLOT,
                ui_node_present(SLOT_BUY_CONFIRM),
                BEAT_SECS,
            )
            .step("production sandbox: Esc cancels the Stations buy")
            .on_enter(press_key(KeyCode::Escape))
            .until(nova_autopilot::prelude::not(ui_node_present(
                SLOT_BUY_CONFIRM,
            )))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: let the Stations Esc up")
            .on_enter(release_key(KeyCode::Escape))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check the Stations Esc")
            .on_enter(|world: &mut World| {
                assert_nothing_bought(world, 3, "Esc in Stations");
                assert!(
                    live(world, STATIONS_BUY_SLOT),
                    "production_sandbox: Esc keeps the Stations pane open"
                );
            })
            .until(frames(1))
            .add()
            .click_named(
                "production sandbox: arm the Stations + row for a short balance",
                STATIONS_BUY_SLOT,
                ui_node_present(SLOT_BUY_CONFIRM),
                BEAT_SECS,
            )
            .step("production sandbox: a short balance cancels the Stations buy")
            .on_enter(|world: &mut World| set_player_credits(world, slot_price(world, 3) - 1))
            .until(nova_autopilot::prelude::not(ui_node_present(
                SLOT_BUY_CONFIRM,
            )))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: set the balance back after the short arm")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    ships_stations_void::player_credits(world),
                    slot_price(world, 3) - 1,
                    "production_sandbox: a short balance spends nothing"
                );
                let held = world.resource::<HeldCredits>().0;
                set_player_credits(world, held);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check the short balance")
            .on_enter(|world: &mut World| {
                assert_nothing_bought(world, 3, "a short balance");
                assert!(
                    rows_named(world, SLOT_BUY_CONFIRM).is_empty(),
                    "production_sandbox: the balance back arms nothing"
                );
                info!(
                    "production_sandbox: PASS the X, Esc and a short balance cancel the \
                     Stations buy and spend nothing"
                );
            })
            .until(frames(1))
            .add()
            .click_named(
                "production sandbox: arm the Stations + row again",
                STATIONS_BUY_SLOT,
                ui_node_present(SLOT_BUY_CONFIRM),
                BEAT_SECS,
            )
            .click_named(
                "production sandbox: buy HOME's fourth slot with the Stations check",
                SLOT_BUY_CONFIRM,
                when(|world| books(world, HOME_ID).is_some_and(|books| books.slots.len() == 4)),
                BEAT_SECS,
            )
            .step("production sandbox: check the one debit")
            .on_enter(|world: &mut World| {
                let held = world
                    .remove_resource::<HeldCredits>()
                    .expect("production_sandbox: the balance was held");
                let quote_cr = slot_price(world, 3);
                assert_eq!(
                    ships_stations_void::player_credits(world),
                    held.0 - quote_cr,
                    "production_sandbox: the Stations check spends the quote once"
                );
                info!("production_sandbox: PASS the Stations check buys one slot at {quote_cr} cr");
            })
            .until(frames(1))
            .add()
            .step("production sandbox: the + row stays past the list")
            .until(ui_node_present(STATIONS_BUY_SLOT))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: check the fifth slot's price")
            .on_enter(|_: &mut World| {
                assert_eq!(
                    STATION_ECONOMY.next_slot_price_cr(4),
                    Some(35_000),
                    "production_sandbox: past the list a slot adds the last step"
                );
                info!("production_sandbox: PASS the + row stays up for slot 5 at 35,000 cr");
            })
            .until(frames(1))
            .add()
            .click_named(
                "production sandbox: show HOME in Production",
                STATIONS_SHOW_PRODUCTION,
                ui_node_present(format!("{PRODUCTION_ROW_PREFIX}HOME-4")),
                BEAT_SECS,
            )
            .step("production sandbox: settle HOME's slots")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check HOME's slots")
            .on_enter(|world: &mut World| {
                let rows = rows_named(world, PRODUCTION_ROW_PREFIX);
                assert_eq!(
                    rows,
                    ["HOME-1", "HOME-2", "HOME-3", "HOME-4"],
                    "production_sandbox: Show in Production lists HOME's four slots only"
                );
                info!(
                    "production_sandbox: PASS the + row buys slot 4 and Show in Production lists \
                     HOME's slots"
                );
            })
            .until(frames(1))
            .add()
            .step("production sandbox: hold the balance before the arm")
            .on_enter(|world: &mut World| {
                let credits_cr = ships_stations_void::player_credits(world);
                world.insert_resource(HeldCredits(credits_cr));
            })
            .until(frames(1))
            .add()
            .click_named(
                "production sandbox: arm HOME's + row",
                &add_row(),
                ui_node_present(SLOT_BUY_CONFIRM),
                BEAT_SECS,
            )
            .step("production sandbox: settle the armed buy")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check the armed buy and shoot")
            .on_enter(|world: &mut World| {
                assert_the_armed_buy(world);
                shoot(world, ARMED_SHOT);
            })
            .until(shot_written(ARMED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .click_named(
                "production sandbox: cancel the armed buy with its X",
                SLOT_BUY_CANCEL,
                nova_autopilot::prelude::not(ui_node_present(SLOT_BUY_CONFIRM)),
                BEAT_SECS,
            )
            .step("production sandbox: settle the X")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check the X cancel")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    books(world, HOME_ID).map(|books| books.slots.len()),
                    Some(4),
                    "production_sandbox: the X buys nothing"
                );
                let held = world
                    .remove_resource::<HeldCredits>()
                    .expect("production_sandbox: the balance was held");
                assert_eq!(
                    ships_stations_void::player_credits(world),
                    held.0,
                    "production_sandbox: the X spends nothing"
                );
                assert!(
                    rows_named(world, SLOT_BUY_CONFIRM).is_empty(),
                    "production_sandbox: the X disarms the buy"
                );
                info!(
                    "production_sandbox: PASS the X cancels an armed slot buy and spends nothing"
                );
            })
            .until(frames(1))
            .add()
            .click_named(
                "production sandbox: arm HOME's + row for Esc",
                &add_row(),
                ui_node_present(SLOT_BUY_CONFIRM),
                BEAT_SECS,
            )
            .step("production sandbox: settle the arm for Esc")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: Esc cancels the armed buy")
            .on_enter(press_key(KeyCode::Escape))
            .until(nova_autopilot::prelude::not(ui_node_present(
                SLOT_BUY_CONFIRM,
            )))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: let Esc up")
            .on_enter(release_key(KeyCode::Escape))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check the cancel")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    books(world, HOME_ID).map(|books| books.slots.len()),
                    Some(4),
                    "production_sandbox: Esc buys nothing"
                );
                assert!(
                    rows_named(world, SLOT_BUY_CONFIRM).is_empty(),
                    "production_sandbox: Esc takes the check down"
                );
                info!("production_sandbox: PASS Esc cancels an armed slot buy and spends nothing");
            })
            .until(frames(1))
            .add()
            .click_named(
                "production sandbox: arm HOME's + row again",
                &add_row(),
                ui_node_present(SLOT_BUY_CONFIRM),
                BEAT_SECS,
            )
            .step("production sandbox: settle the third arm")
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "production sandbox: buy the slot with the check",
                SLOT_BUY_CONFIRM,
                when(|world| books(world, HOME_ID).is_some_and(|books| books.slots.len() == 5)),
                BEAT_SECS,
            )
            .step("production sandbox: settle the bought slot")
            .until(ui_node_present(format!("{PRODUCTION_ROW_PREFIX}HOME-5")))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: check the bought slot")
            .on_enter(|world: &mut World| {
                assert!(
                    rows_named(world, SLOT_BUY_CONFIRM).is_empty(),
                    "production_sandbox: the check disarms the buy"
                );
                assert_eq!(
                    rows_named(world, PRODUCTION_ROW_PREFIX),
                    ["HOME-1", "HOME-2", "HOME-3", "HOME-4", "HOME-5"],
                    "production_sandbox: the check adds HOME's fifth slot"
                );
                info!("production_sandbox: PASS the check buys the armed slot once");
            })
            .until(frames(1))
            .add()
            .step("production sandbox: quote HOME's sixth slot")
            .on_enter(|world: &mut World| {
                let quote_cr = slot_price(world, 5);
                let cursor = world
                    .resource::<Messages<StationLedgerCommand>>()
                    .get_cursor_current();
                let credits_cr = ships_stations_void::player_credits(world);
                world.insert_resource(RapidBuy {
                    quote_cr,
                    credits_cr,
                    cursor,
                    buys: Vec::new(),
                });
            })
            .until(frames(1))
            .add()
            // Press, release, press, release on four frames in a row, as
            // `double_click_named` does, with the first press checked between.
            .step("production sandbox: double press HOME's + row")
            .on_enter(click_named(add_row()))
            .each(|world: &mut World, _, frame| {
                read_buys(world);
                match frame {
                    1 => release_mouse(MouseButton::Left)(world),
                    2 => {
                        info!(
                            "production_sandbox: the second press lands with the check {}",
                            if rows_named(world, SLOT_BUY_CONFIRM).is_empty() {
                                "not up"
                            } else {
                                "up"
                            }
                        );
                        click_named(add_row())(world);
                    }
                    3 => {
                        assert_the_first_press_spent_nothing(world);
                        release_mouse(MouseButton::Left)(world);
                    }
                    _ => {}
                }
            })
            .until(and(frames(4), pointer_released()))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: the double press buys slot 6")
            .each(|world: &mut World, _, _| read_buys(world))
            .until(ui_node_present(format!("{PRODUCTION_ROW_PREFIX}HOME-6")))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: settle the double press")
            .each(|world: &mut World, _, _| read_buys(world))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check the double press")
            .on_enter(assert_one_buy_at_the_quote)
            .until(frames(1))
            .add()
            .step("production sandbox: open OUTPOST's slot")
            .on_enter(|world: &mut World| pick(world, OUTPOST_ID, 0))
            .until(ui_node_present(PRODUCTION_STOP))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "production sandbox: Stop OUTPOST's slot",
                PRODUCTION_STOP,
                when(|world| {
                    books(world, OUTPOST_ID).is_some_and(|books| books.slots[0].make.is_none())
                }),
                BEAT_SECS,
            )
            .step("production sandbox: OUTPOST's table comes back")
            .until(ui_node_present(recipe_row(OUTPOST_RECIPE)))
            .deadline(BEAT_SECS)
            .add()
            .step("production sandbox: settle OUTPOST's slot")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("production sandbox: check OUTPOST's recipe table")
            .on_enter(assert_the_t1_picker)
            .until(frames(1))
            .add()
            .step("production sandbox: shoot the picker in Hardware")
            .on_enter(|world: &mut World| shoot(world, PICKER_HARDWARE_SHOT))
            .until(shot_written(PICKER_HARDWARE_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("production sandbox: switch to the Phosphor theme")
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
            })
            .until(frames(THEME_FRAMES))
            .add()
            .step("production sandbox: shoot the picker in Phosphor")
            .on_enter(|world: &mut World| shoot(world, PICKER_PHOSPHOR_SHOT))
            .until(shot_written(PICKER_PHOSPHOR_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}
