//! trade_loop: dock with a trader and buy, sell and get refused through the
//! Inventory pane.
//!
//! The trade rule is proved by `plan_item_trade`'s unit tests and the pane's
//! ECS examples. Neither proves the loop a player runs: lock, dock, open the
//! pane, click a row and Confirm, and read both holds and both balances move
//! together. This is where that is answered.
//!
//! The tender berths with its bow port 5 m off the trader's port, square and
//! at rest, inside the one-cell capture distance. The trader is a live spar
//! that is not lootable, so the pane trades with it: Buy on its rows and Sell
//! beside Give on yours. Its credits pay for what you sell. It exists only in
//! this example: no shipped scenario carries it.
//!
//! What to do:
//!
//! 1. Put the trader in the middle of the screen and HOLD the radar key
//!    until the lock takes.
//! 2. look back down the port line, so the hull turns square to the trader,
//!    and press the dock key.
//! 3. press TAB and pick Inventory.
//! 4. click Rations on the trader's side and Confirm: you pay 8 cr.
//! 5. click Hull plate on your side, pick Sell, Max and Confirm: you earn
//!    120 cr.
//! 6. click Mechanism on the trader's side and Max: 248 cr is more than
//!    you hold, so the price shows red, Confirm is disabled, and a click on
//!    it moves nothing.
//!
//! ```text
//! cargo run --example trade_loop --features debug
//! ```
//!
//! Under `NOVA_AUTOPILOT=1` the script runs all six steps through the pane's
//! own named widgets. After each Confirm it waits for the tender's balance to
//! move, then checks both ships' stacks and credits and that no item or
//! credit was made or lost. On the refusal it waits for the red price and a
//! disabled Confirm, clicks it, and checks that nothing moved.
//! `NOVA_CAPTURE=1` also writes one frame per result.

#[path = "shared/docking_pair.rs"]
mod docking_pair;

use bevy::prelude::*;
#[cfg(feature = "debug")]
use bevy::ui::InteractionDisabled;
use clap::Parser;
use docking_pair::{spar, tender};
#[cfg(feature = "debug")]
use nova_protocol::nova_interface::pane::InterfacePaneType;
use nova_protocol::prelude::*;
#[cfg(feature = "debug")]
use nova_ui::{theme::UiColorType, widget::ThemedText};

#[derive(Parser)]
#[command(name = "trade_loop")]
#[command(version = "1.0.0")]
#[command(about = "Dock with a trader and buy, sell and get refused", long_about = None)]
struct Cli;

/// Scenario id of the hull the player flies.
const TENDER_ID: &str = "trade_tender";
/// Scenario id of the trader it docks with.
const TRADER_ID: &str = "trade_trader";

/// The player hull's name.
const TENDER_NAME: &str = "Tender";
/// The trader's name.
const TRADER_NAME: &str = "Trader";

/// The tender's spawn heading. The trader's port faces it down this line.
const TENDER_HEADING: Quat = Quat::IDENTITY;

/// Where the trader stands, in meters: straight ahead, turned to face the
/// tender. Both port faces stand 25 m off their hull's origin, so this leaves
/// a 5 m face gap, half the capture distance.
const TRADER_POSITION: Meters3 = Meters3::new(0.0, 0.0, -55.0);

/// What the tender carries at spawn: plates to sell.
const TENDER_STOCK: &[(&str, u32)] = &[("base/HullPlate", 4)];
/// The tender's credits at spawn: enough for Rations, short of two
/// mechanisms after the plates sell.
const TENDER_CREDITS: u32 = 100;
// XXX(merge887): the credits below and in `AFTER_BUY`, `AFTER_SELL` and
// `REFUSED_PRICE` (8, 120, 248 cr) are master's price-table values. Branch
// reference pricing quotes anchor x1.04 ask and x0.96 bid (Mechanism anchor
// 70: about 73 cr ask, so two cost less than 212 cr and Max may not refuse).
// Recheck every number, and the refusal item, against `PriceQuote::reference`
// once this compiles. Remove this note when the walk passes.
/// What the trader carries at spawn.
const TRADER_STOCK: &[(&str, u32)] = &[("base/Rations", 10), ("base/Mechanism", 2)];
/// The trader's credits at spawn: enough to buy the plates.
const TRADER_CREDITS: u32 = 1_000;

/// Seconds the harnessed walk gives the scenario to load.
#[cfg(feature = "debug")]
const LOAD_DEADLINE: f32 = 30.0;

/// Seconds any later beat may stall before the walk fails it.
#[cfg(feature = "debug")]
const STEP_DEADLINE: f32 = 20.0;

/// Seconds the script holds the radar key: past the gesture threshold and the
/// acquisition dwell, as in `docking_approach`.
#[cfg(feature = "debug")]
const LOCK_HOLD: f32 = 3.0;

/// Radians the tender may lie off [`TENDER_HEADING`] when the script presses
/// dock: half a degree, well inside the port's capture angle, so the dock
/// does not depend on how far the hull still has to turn.
#[cfg(feature = "debug")]
const PORT_LINE_TOLERANCE: f32 = 0.5 * std::f32::consts::PI / 180.0;

/// Radians per second the tender may still be turning at the dock key: the
/// same half a degree, so the hull has stopped, not only passed the line.
#[cfg(feature = "debug")]
const PORT_LINE_SPIN: f32 = 0.5 * std::f32::consts::PI / 180.0;

/// The form's price for the refused Buy: 2 mechanisms ask 248 cr.
#[cfg(feature = "debug")]
const REFUSED_PRICE: &str = "248 cr";

/// The frames the capture path writes, one per result. The Sell frame is the
/// 0.15.0 news still: both holds and balances after a checked Sell.
#[cfg(feature = "debug")]
const BUY_SHOT: &str = "trade-buy.png";
#[cfg(feature = "debug")]
const SELL_SHOT: &str = "news-0150-inventory-trade.png";
#[cfg(feature = "debug")]
const REFUSED_SHOT: &str = "trade-refused.png";

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(trade_plugin).build();

    #[cfg(feature = "debug")]
    {
        // Run timeline and engine invariants only: a pane walk holds no
        // steady-state load worth a frame-time claim.
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(trade_script());
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
    }

    app.run()
}

fn trade_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_trade);
}

fn load_trade(mut commands: Commands, game_assets: Res<GameAssets>) {
    commands.trigger(LoadScenario::strict(trade(&game_assets)));
}

fn ship_object(
    id: &str,
    name: &str,
    position: Meters3,
    rotation: Quat,
    ship: SpaceshipConfig,
) -> EventActionConfig {
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position,
            rotation,
        },
        kind: ScenarioObjectKind::Spaceship(ship),
    })
}

fn trade(game_assets: &GameAssets) -> ScenarioConfig {
    let tender = ship_object(
        TENDER_ID,
        TENDER_NAME,
        Meters3::ZERO,
        TENDER_HEADING,
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(tender()),
            inventory: ShipInventoryStock::new(
                TENDER_STOCK.iter().map(|&(id, count)| (id.into(), count)),
            ),
            credits: TENDER_CREDITS,
            ..default()
        },
    );
    // Live and not lootable: a docked ship the pane trades with rather than
    // takes from. Its credits pay for the Sell.
    let trader = ship_object(
        TRADER_ID,
        TRADER_NAME,
        TRADER_POSITION,
        Quat::from_rotation_y(std::f32::consts::PI),
        SpaceshipConfig {
            controller: SpaceshipController::None,
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(spar()),
            allegiance: Some(Allegiance::Neutral),
            inventory: ShipInventoryStock::new(
                TRADER_STOCK.iter().map(|&(id, count)| (id.into(), count)),
            ),
            lootable: false,
            credits: TRADER_CREDITS,
            ..default()
        },
    );

    ScenarioConfig {
        description: "A ported tender berthed at a trader".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: [
                vec![tender, trader],
                ThreePointRig::around("trade", TRADER_POSITION, 8.0).actions(),
            ]
            .concat(),
        }],
        ..ScenarioConfig::new(
            "trade_loop".to_string(),
            "Trade Loop".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// One ship's hold and balance as the walk expects them.
#[cfg(feature = "debug")]
struct Ledger {
    stacks: &'static [(&'static str, u32)],
    credits: u32,
}

/// The tender's and the trader's ledgers after the Buy.
#[cfg(feature = "debug")]
const AFTER_BUY: (Ledger, Ledger) = (
    Ledger {
        stacks: &[("base/HullPlate", 4), ("base/Rations", 1)],
        credits: 92,
    },
    Ledger {
        stacks: &[("base/Rations", 9), ("base/Mechanism", 2)],
        credits: 1_008,
    },
);

/// The tender's and the trader's ledgers after the Sell, and after the refused
/// Buy, which moves nothing.
#[cfg(feature = "debug")]
const AFTER_SELL: (Ledger, Ledger) = (
    Ledger {
        stacks: &[("base/Rations", 1)],
        credits: 212,
    },
    Ledger {
        stacks: &[
            ("base/HullPlate", 4),
            ("base/Rations", 9),
            ("base/Mechanism", 2),
        ],
        credits: 888,
    },
);

/// The ship root with scenario id `id`.
#[cfg(feature = "debug")]
fn ship(world: &mut World, id: &str) -> Entity {
    let mut roots = world.query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>();
    roots
        .iter(world)
        .find(|(_, entity_id)| entity_id.0 == id)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("trade_loop: no ship {id}"))
}

/// A ship's stacks in item order and its credits, read from the ECS.
#[cfg(feature = "debug")]
fn read_ledger(world: &mut World, id: &str) -> (Vec<(ItemDesignId, u32)>, u32) {
    let root = ship(world, id);
    let stacks = world
        .get::<ShipInventory>(root)
        .unwrap_or_else(|| panic!("trade_loop: {id} has no ShipInventory"))
        .stacks()
        .map(|(item, count)| (item.clone(), count))
        .collect();
    let credits = world
        .get::<ShipCredits>(root)
        .unwrap_or_else(|| panic!("trade_loop: {id} has no ShipCredits"))
        .0;
    (stacks, credits)
}

/// Assert both ships hold exactly `expected`, and that the pair holds every
/// item and credit it spawned with: a trade moves stock and credits, it never
/// makes or loses them.
#[cfg(feature = "debug")]
fn check_ledgers(world: &mut World, stage: &str, expected: &(Ledger, Ledger)) {
    let tender = read_ledger(world, TENDER_ID);
    let trader = read_ledger(world, TRADER_ID);
    for (name, (stacks, credits), want) in [
        (TENDER_NAME, &tender, &expected.0),
        (TRADER_NAME, &trader, &expected.1),
    ] {
        let stacks: Vec<(&str, u32)> = stacks
            .iter()
            .map(|(id, count)| (id.as_str(), *count))
            .collect();
        assert_eq!(
            stacks.as_slice(),
            want.stacks,
            "trade_loop {stage}: {name} stacks"
        );
        assert_eq!(*credits, want.credits, "trade_loop {stage}: {name} credits");
    }
    assert_eq!(
        tender.1 + trader.1,
        TENDER_CREDITS + TRADER_CREDITS,
        "trade_loop {stage}: credits made or lost"
    );
    for item in TENDER_STOCK
        .iter()
        .chain(TRADER_STOCK)
        .map(|(item, _)| *item)
    {
        let held_wanted = |stacks: &[(&str, u32)]| {
            stacks
                .iter()
                .filter(|(held, _)| *held == item)
                .map(|(_, count)| count)
                .sum::<u32>()
        };
        let held_actual = |stacks: &[(ItemDesignId, u32)]| {
            stacks
                .iter()
                .filter(|(held, _)| held.as_str() == item)
                .map(|(_, count)| count)
                .sum::<u32>()
        };
        let spawned = held_wanted(TENDER_STOCK) + held_wanted(TRADER_STOCK);
        assert_eq!(
            held_actual(&tender.0) + held_actual(&trader.0),
            spawned,
            "trade_loop {stage}: {item:?} made or lost"
        );
    }
}

/// The ledgers the scenario spawned, checked once the pair is docked.
#[cfg(feature = "debug")]
fn check_spawned(world: &mut World) {
    let spawned = (
        Ledger {
            stacks: TENDER_STOCK,
            credits: TENDER_CREDITS,
        },
        Ledger {
            stacks: TRADER_STOCK,
            credits: TRADER_CREDITS,
        },
    );
    check_ledgers(world, "before the trades", &spawned);
}

/// The tender's rotation and spin speed, radians per second; `None` before
/// the player ship spawns.
#[cfg(feature = "debug")]
fn tender_pose(world: &World) -> Option<(Quat, f32)> {
    let mut tender = world.try_query_filtered::<
        (&Transform, &avian3d::prelude::AngularVelocity),
        With<PlayerSpaceshipMarker>,
    >()?;
    tender
        .iter(world)
        .next()
        .map(|(transform, spin)| (transform.rotation, spin.0.length()))
}

/// Log how far centring the trader turned the tender off the port line.
#[cfg(feature = "debug")]
fn log_tender_turn(world: &mut World) {
    if let Some((rotation, spin)) = tender_pose(world) {
        info!(
            "trade: centring the trader turned the tender {:.2} deg off the port line, \
             spin {:.2} deg/s",
            rotation.angle_between(TENDER_HEADING).to_degrees(),
            spin.to_degrees()
        );
    }
}

/// Advance once the tender lies on [`TENDER_HEADING`] and has stopped turning.
#[cfg(feature = "debug")]
fn tender_square_to_the_port_line() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate>
{
    std::sync::Arc::new(|world: &World| {
        tender_pose(world).is_some_and(|(rotation, spin)| {
            rotation.angle_between(TENDER_HEADING) <= PORT_LINE_TOLERANCE && spin <= PORT_LINE_SPIN
        })
    })
}

/// Advance once the interface shows `pane`.
#[cfg(feature = "debug")]
fn the_interface_shows(
    pane: InterfacePaneType,
) -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(move |world: &World| {
        world
            .get_resource::<State<PauseStates>>()
            .is_some_and(|pause| *pause.get() == PauseStates::Interface)
            && world
                .get_resource::<InterfacePaneType>()
                .is_some_and(|shown| *shown == pane)
    })
}

/// Click the draft form's Confirm and wait for the tender's balance to read
/// `credits`.
#[cfg(feature = "debug")]
fn confirm(
    script: nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates>,
    label: &str,
    credits: u32,
) -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    script.click_named(
        &format!("{label}: confirm"),
        "InventoryDraftConfirm",
        std::sync::Arc::new(move |world: &World| {
            world
                .try_query::<(&EntityId, &ShipCredits)>()
                .is_some_and(|mut ships| {
                    ships
                        .iter(world)
                        .any(|(id, held)| id.0 == TENDER_ID && held.0 == credits)
                })
        }),
        STEP_DEADLINE,
    )
}

/// Advance once the draft form's price reads `wanted` in the danger tone.
#[cfg(feature = "debug")]
fn price_refused(
    wanted: &'static str,
) -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    std::sync::Arc::new(move |world: &World| {
        world
            .try_query::<(&Name, &Text, &ThemedText)>()
            .is_some_and(|mut texts| {
                texts.iter(world).any(|(name, text, themed)| {
                    name.as_str() == "InventoryDraftPrice"
                        && text.0 == wanted
                        && themed.color == UiColorType::Danger
                })
            })
    })
}

/// Whether the draft form's Confirm carries [`InteractionDisabled`].
#[cfg(feature = "debug")]
fn confirm_disabled(world: &World) -> bool {
    world
        .try_query::<(&Name, Has<InteractionDisabled>)>()
        .and_then(|mut buttons| {
            buttons
                .iter(world)
                .find(|(name, _)| name.as_str() == "InventoryDraftConfirm")
                .map(|(_, disabled)| disabled)
        })
        .expect("trade_loop: the draft form has a Confirm")
}

/// Write the capture of one result and wait for it.
#[cfg(feature = "debug")]
fn shoot_result(
    script: nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates>,
    label: &str,
    path: &'static str,
) -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    script
        .step(format!("shoot the {label}"))
        .on_enter(move |world: &mut World| shoot(world, path))
        .until(shot_written(path))
        .deadline(STEP_DEADLINE)
        .add()
}

/// The harnessed walk: lock, dock, open the Inventory pane and run the three
/// trades through its named widgets, checking the ECS after each.
#[cfg(feature = "debug")]
fn trade_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let script = nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the tender and the trader")
        .enter(GameStates::Loading)
        .until(and(state_is(GameStates::Playing), player_ship_present()))
        .deadline(LOAD_DEADLINE)
        .add()
        // The radar picks the body under the screen centre, so the script
        // aims there first, as a pilot does.
        .step("settle the chase camera on the trader")
        .on_enter(hide_status_bar)
        .each(keep_centred_on(scenario_object(TRADER_ID)))
        .until(elapsed(1.0))
        .add()
        .step("hold the radar onto the trader")
        .on_enter(press_action("radar_hold"))
        .each(keep_centred_on(scenario_object(TRADER_ID)))
        .until(elapsed(LOCK_HOLD))
        .add()
        .step("release the radar")
        .on_enter(release_action("radar_hold"))
        .until(elapsed(0.5))
        .add()
        // The hull follows the look, so centring the trader turned the tender
        // off the port line the scene lays out. Look back down it, as a pilot
        // does before the dock key, and wait for the hull to come square.
        .step("look back down the port line")
        .on_enter(log_tender_turn)
        .each(|world: &mut World, _, _| set_look_rotation(world, TENDER_HEADING))
        .until(tender_square_to_the_port_line())
        .deadline(STEP_DEADLINE)
        .add()
        .step("press the dock key")
        .on_enter(press_action("dock"))
        .until(frames(1))
        .add()
        .step("let the key up and wait for the dock")
        .on_enter(release_action("dock"))
        .until(any_entity::<(With<PlayerSpaceshipMarker>, With<DockedShip>)>())
        .deadline(STEP_DEADLINE)
        .add()
        .step("check the spawned holds and balances")
        .on_enter(check_spawned)
        .until(frames(1))
        .add()
        .step("press the interface key")
        .on_enter(press_action("interface_toggle"))
        .until(frames(1))
        .add()
        .step("let the key up and wait for the interface")
        .on_enter(release_action("interface_toggle"))
        .until(the_interface_shows(InterfacePaneType::Map))
        .deadline(STEP_DEADLINE)
        .add()
        .click_named(
            "open the Inventory pane",
            "InterfaceTabInventory",
            ui_node_present("InventoryRowPartnerRations"),
            STEP_DEADLINE,
        );

    // BUY: the trader's row opens Buy at one unit.
    let script = script.click_named(
        "buy: pick Rations",
        "InventoryRowPartnerRations",
        ui_node_present("InventoryDraftConfirm"),
        STEP_DEADLINE,
    );
    let script = confirm(script, "buy", AFTER_BUY.0.credits)
        .step("check the Buy")
        .on_enter(|world: &mut World| check_ledgers(world, "after the Buy", &AFTER_BUY))
        .until(frames(1))
        .add();
    let script = shoot_result(script, "Buy", BUY_SHOT);

    // SELL: the tender's row opens Sell to the trader's Market, and Max takes
    // the whole stock of four.
    let script = script
        .click_named(
            "sell: pick Hull plate",
            "InventoryRowOwnHullPlate",
            ui_node_present("InventoryDraftConfirm"),
            STEP_DEADLINE,
        )
        .click_named(
            "sell: max",
            "InventoryDraftMax",
            pointer_released(),
            STEP_DEADLINE,
        );
    let script = confirm(script, "sell", AFTER_SELL.0.credits)
        .step("check the Sell")
        .on_enter(|world: &mut World| check_ledgers(world, "after the Sell", &AFTER_SELL))
        .until(frames(1))
        .add();
    let script = shoot_result(script, "Sell", SELL_SHOT);

    // REFUSED: Max asks for both mechanisms, 248 cr against 212. One
    // mechanism, 124 cr, is affordable, so the red 248 cr price is the proof Max
    // set the quantity to two. The refusal disables Confirm; a real click on
    // it must send nothing.
    let script = script
        .click_named(
            "refused: pick Mechanism",
            "InventoryRowPartnerMechanism",
            ui_node_present("InventoryDraftConfirm"),
            STEP_DEADLINE,
        )
        .click_named(
            "refused: max",
            "InventoryDraftMax",
            and(
                price_refused(REFUSED_PRICE),
                std::sync::Arc::new(confirm_disabled),
            ),
            STEP_DEADLINE,
        )
        .click_named(
            "refused: click the disabled confirm",
            "InventoryDraftConfirm",
            pointer_released(),
            STEP_DEADLINE,
        )
        .step("let a sent command reach the holds")
        .until(frames(10))
        .add()
        .step("check the refusal moved nothing")
        .on_enter(|world: &mut World| {
            assert!(
                confirm_disabled(world),
                "trade_loop after the refused Buy: Confirm is enabled"
            );
            assert!(
                price_refused(REFUSED_PRICE)(world),
                "trade_loop after the refused Buy: the price is not red"
            );
            check_ledgers(world, "after the refused Buy", &AFTER_SELL);
        })
        .until(frames(1))
        .add();
    shoot_result(script, "refusal", REFUSED_SHOT)
}
