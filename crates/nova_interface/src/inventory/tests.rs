//! Tests for the Inventory pane: the moves the action handlers apply, and
//! live-tree tests of the pane through window picking: the item lists and
//! their filter, the verb rule by ownership, a refused verb, a station read
//! away and the narrow layouts.

use std::{collections::VecDeque, time::Duration};

use bevy::{
    ecs::system::RunSystemOnce,
    state::app::StatesPlugin,
    time::TimeUpdateStrategy,
    ui::{ComputedNode, UiGlobalTransform},
};
use nova_gameplay::{prelude::*, test_support::test_items};
use nova_input::prelude::RegisterInputActions;
use nova_ship::prelude::{
    CargoIntakeEjectionQueue, CargoIntakeSectionMarker, DockedHelmType, DockedShip,
    DockingConnection,
};
use nova_sound::prelude::*;
use nova_ui::{
    prelude::{AmountSlider, Select, SliderBlock, TooltipCard, VerbGate},
    theme::UiColorType,
    widget::ThemedText,
};

use super::*;
use crate::{
    icons::InterfaceIcons,
    observe::{FactView, InventoryPaneView, ItemListView, VerbStateType},
    pane::InterfacePaneType,
    pointer_rig::{
        click_at, hear_ui_cues, pane_pointer_rig, settle, take_cues, track_node_churn,
        PanePointerRig,
    },
};

/// Build the pane body under `parent` through the production builder.
fn spawn_inventory_body(app: &mut App, parent: Entity) {
    app.world_mut()
        .run_system_once_with(
            |parent: In<Entity>, mut commands: Commands, icons: Res<InterfaceIcons>| {
                commands
                    .entity(*parent)
                    .with_children(|body| inventory_body(body, &icons));
            },
            parent,
        )
        .expect("building the Inventory pane body");
}

/// A 400 kg hold carrying `plates` hull plates of 10 kg.
fn hold(plates: u32) -> ShipInventory {
    ShipInventory::new(
        &test_items(),
        400_000,
        [(ItemDesignId::from(ItemRoleType::HullPlate), plates)],
    )
}

/// A player ship carrying `plates` hull plates.
fn spawn_player(world: &mut World, plates: u32) -> Entity {
    world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            Name::new("NOVA"),
            hold(plates),
        ))
        .id()
}

/// Dock `player` with a new ship named `name` carrying `plates` hull plates.
fn dock_partner(world: &mut World, player: Entity, name: &str, plates: u32) -> Entity {
    let partner = world
        .spawn((
            SpaceshipRootMarker,
            Name::new(name.to_string()),
            hold(plates),
        ))
        .id();
    let connection = world
        .spawn(DockingConnection {
            first_ship: player,
            first_section: Entity::PLACEHOLDER,
            second_ship: partner,
            second_section: Entity::PLACEHOLDER,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    for (ship, drives) in [(player, false), (partner, true)] {
        world.entity_mut(ship).insert(DockedShip {
            connection,
            helm: Quat::IDENTITY,
            drives,
        });
    }
    partner
}

/// The window-space centre of the first node matching `pick`.
fn centre_of<C: Component>(world: &mut World, pick: impl Fn(&C) -> bool) -> Vec2 {
    let (node, xf) = world
        .query::<(&C, &ComputedNode, &UiGlobalTransform)>()
        .iter(world)
        .find(|(each, ..)| pick(each))
        .map(|(_, node, xf)| (node.size(), xf.translation))
        .expect("the node is laid out");
    assert!(node.x > 0.0 && node.y > 0.0, "the node has no area");
    xf
}

fn inventory_rig() -> (PanePointerRig, Entity) {
    inventory_rig_with(|_| {})
}

/// [`inventory_rig`], with `before` run on the app before the pane spawns.
fn inventory_rig_with(before: impl FnOnce(&mut App)) -> (PanePointerRig, Entity) {
    let mut rig = pane_pointer_rig();
    rig.app
        .init_resource::<nova_scenario::prelude::OwnedHullIdAllocator>();
    before(&mut rig.app);
    // The kit's gates, amount rows and short tones live in `NovaUiPlugin`,
    // which goes in before any button, as in the game.
    if !rig.app.is_plugin_added::<nova_ui::NovaUiPlugin>() {
        rig.app.add_plugins(nova_ui::NovaUiPlugin);
    }
    rig.app.add_plugins(StatesPlugin);
    rig.app.insert_state(PauseStates::Interface);
    rig.app.insert_resource(InterfacePaneType::Inventory);
    // Real time in fixed 100 ms frames: a `click_at` is twelve frames, so two
    // of them are never one double click, which would move an item.
    rig.app
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            100,
        )));
    rig.app
        .register_input_actions(crate::bindings::interface_bindings());
    rig.app.insert_resource(InterfaceIcons::blank());
    rig.app.insert_resource(test_items());
    rig.app.init_resource::<crate::craft::CraftRuntime>();
    rig.app
        .init_resource::<crate::terminal::NovaOsCloseTransition>();
    rig.app.add_plugins(InventoryPanePlugin);
    hear_ui_cues(&mut rig.app);
    track_node_churn(&mut rig.app);
    let content_root = rig.content_root;
    spawn_inventory_body(&mut rig.app, content_root);
    let player = spawn_player(rig.app.world_mut(), 12);
    settle(&mut rig.app);
    (rig, player)
}

/// Every hull plate `ship` carries.
fn plates(world: &World, ship: Entity) -> u32 {
    world
        .get::<ShipInventory>(ship)
        .expect("a ship root carries a ShipInventory")
        .count(&ItemDesignId::from(ItemRoleType::HullPlate))
}

#[test]
fn confirm_moves_items_between_docked_ships_and_a_refusal_changes_nothing() {
    use InventoryActionType::{Give, Take};

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.insert_resource(test_items());
    app.init_resource::<InventoryRuntime>();
    app.add_message::<InventoryActionCommand>();
    app.add_systems(Update, apply_inventory_action_commands);
    hear_ui_cues(&mut app);
    let player = spawn_player(app.world_mut(), 12);
    let partner = dock_partner(app.world_mut(), player, "Derelict", 8);
    let total = |app: &App| plates(app.world(), player) + plates(app.world(), partner);

    // Write one confirmed command with its draft open, and run it.
    let confirm = |app: &mut App, action, quantity: u32| {
        let command = InventoryActionCommand {
            action,
            item: ItemDesignId::from(ItemRoleType::HullPlate),
            quantity,
        };
        app.world_mut().resource_mut::<InventoryRuntime>().draft = Some(InventoryDraft {
            action,
            item: ItemDesignId::from(ItemRoleType::HullPlate),
            quantity,
        });
        app.world_mut().write_message(command);
        app.update();
        let draft_open = app.world().resource::<InventoryRuntime>().draft.is_some();
        (take_cues(app), draft_open)
    };
    let moved = || (vec![UiSfx::MenuSelect], false);
    let refused = || (vec![UiSfx::EditorDeny], true);

    // A live ship that was never neutralized: Take is stealing, Give is fine.
    assert_eq!(confirm(&mut app, Take, 3), refused());
    assert_eq!(
        (plates(app.world(), player), plates(app.world(), partner)),
        (12, 8)
    );
    assert_eq!(confirm(&mut app, Give, 2), moved());
    assert_eq!(
        (plates(app.world(), player), plates(app.world(), partner)),
        (10, 10)
    );

    // Lootable: Take moves; each bad quantity refuses with nothing moved.
    app.world_mut()
        .entity_mut(partner)
        .insert(LootableShipMarker);
    assert_eq!(confirm(&mut app, Take, 3), moved());
    assert_eq!(
        (plates(app.world(), player), plates(app.world(), partner)),
        (13, 7)
    );
    assert_eq!(confirm(&mut app, Take, 0), refused());
    assert_eq!(confirm(&mut app, Take, 8), refused());
    assert_eq!(confirm(&mut app, Give, 14), refused());
    assert_eq!(
        (plates(app.world(), player), plates(app.world(), partner)),
        (13, 7)
    );

    // Neutralized, not lootable: Take moves the whole stack and drops it.
    app.world_mut()
        .entity_mut(partner)
        .remove::<LootableShipMarker>()
        .insert(NeutralizedMarker);
    assert_eq!(confirm(&mut app, Take, 7), moved());
    assert!(app
        .world()
        .get::<ShipInventory>(partner)
        .unwrap()
        .is_empty());
    assert_eq!(total(&app), 20);

    // A target without the room refuses the whole move.
    app.world_mut().entity_mut(partner).insert(hold(39));
    assert_eq!(confirm(&mut app, Give, 2), refused());
    assert_eq!(
        (plates(app.world(), player), plates(app.world(), partner)),
        (20, 39)
    );
    app.world_mut()
        .entity_mut(partner)
        .insert(ShipInventory::default());

    // A command that arrives after the undock moves nothing.
    app.world_mut().entity_mut(player).remove::<DockedShip>();
    assert_eq!(confirm(&mut app, Give, 1), refused());
    assert_eq!(plates(app.world(), player), 20);
}

/// The moves a held recovery counts.
#[derive(Resource, Default)]
struct HeardTransfers(Vec<ItemsTransferred>);

/// A Take or a Give that moves items raises one [`ItemsTransferred`] with
/// the partner and the units moved; a refused one raises none.
#[test]
fn a_moved_take_or_give_reports_its_partner_and_units_and_a_refusal_reports_none() {
    use InventoryActionType::{Give, Take};

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.insert_resource(test_items());
    app.init_resource::<InventoryRuntime>();
    app.init_resource::<HeardTransfers>();
    app.add_message::<InventoryActionCommand>();
    app.add_systems(Update, apply_inventory_action_commands);
    app.add_observer(
        |event: On<ItemsTransferred>, mut heard: ResMut<HeardTransfers>| {
            heard.0.push(event.event().clone());
        },
    );
    hear_ui_cues(&mut app);
    let player = spawn_player(app.world_mut(), 12);
    let partner = dock_partner(app.world_mut(), player, "Derelict", 8);
    app.world_mut()
        .entity_mut(partner)
        .insert(LootableShipMarker);
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    let mut confirm = |action, quantity: u32| {
        app.world_mut().resource_mut::<InventoryRuntime>().draft = Some(InventoryDraft {
            action,
            item: plate.clone(),
            quantity,
        });
        app.world_mut().write_message(InventoryActionCommand {
            action,
            item: plate.clone(),
            quantity,
        });
        app.update();
        std::mem::take(&mut app.world_mut().resource_mut::<HeardTransfers>().0)
    };

    let heard = |transfer, count| ItemsTransferred {
        partner,
        transfer,
        item: ItemDesignId::from(ItemRoleType::HullPlate),
        count,
    };
    assert_eq!(confirm(Take, 3), [heard(ItemTransferType::Take, 3)]);
    assert_eq!(confirm(Give, 1), [heard(ItemTransferType::Give, 1)]);
    assert!(confirm(Take, 40).is_empty(), "a refused Take reports none");
}

/// Buy and Sell move items one way and the exact price the other way, in
/// one run; every refusal moves neither. Items and credits both conserve.
#[test]
fn confirm_trades_items_for_credits_and_a_refusal_changes_nothing() {
    use InventoryActionType::{Buy, Sell};

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.insert_resource(test_items());
    app.init_resource::<InventoryRuntime>();
    app.add_message::<InventoryActionCommand>();
    app.add_systems(Update, apply_inventory_action_commands);
    hear_ui_cues(&mut app);
    let player = spawn_player(app.world_mut(), 12);
    let partner = dock_partner(app.world_mut(), player, "Trader", 8);
    app.world_mut().entity_mut(player).insert(ShipCredits(100));
    app.world_mut()
        .entity_mut(partner)
        .insert(ShipCredits(1_000));
    let state = |app: &App| {
        let credits = |ship| app.world().get::<ShipCredits>(ship).unwrap().0;
        (
            plates(app.world(), player),
            credits(player),
            plates(app.world(), partner),
            credits(partner),
        )
    };
    let confirm = |app: &mut App, action, quantity: u32| {
        app.world_mut().resource_mut::<InventoryRuntime>().draft = Some(InventoryDraft {
            action,
            item: ItemDesignId::from(ItemRoleType::HullPlate),
            quantity,
        });
        app.world_mut().write_message(InventoryActionCommand {
            action,
            item: ItemDesignId::from(ItemRoleType::HullPlate),
            quantity,
        });
        app.update();
        let draft_open = app.world().resource::<InventoryRuntime>().draft.is_some();
        let (items, player_cr, partner_items, partner_cr) = state(app);
        assert_eq!(items + partner_items, 20, "items conserve");
        assert_eq!(player_cr + partner_cr, 1_100, "credits conserve");
        (take_cues(app), draft_open)
    };
    let traded = || (vec![UiSfx::MenuSelect], false);
    let refused = || (vec![UiSfx::EditorDeny], true);

    // A hull plate asks 40 cr and bids 30 cr.
    assert_eq!(confirm(&mut app, Buy, 2), traded());
    assert_eq!(state(&app), (14, 20, 6, 1_080));
    assert_eq!(confirm(&mut app, Buy, 1), refused());
    assert_eq!(confirm(&mut app, Sell, 3), traded());
    assert_eq!(state(&app), (11, 110, 9, 990));
    assert_eq!(confirm(&mut app, Sell, 12), refused());
    assert_eq!(confirm(&mut app, Buy, 10), refused());
    assert_eq!(confirm(&mut app, Sell, 0), refused());

    // The buyer's hold binds before its credits.
    app.world_mut()
        .entity_mut(partner)
        .insert(ShipInventory::new(
            &test_items(),
            100_000,
            [(ItemDesignId::from(ItemRoleType::HullPlate), 9)],
        ));
    assert_eq!(confirm(&mut app, Sell, 2), refused());

    // A lootable ship is a wreck, not a market.
    app.world_mut()
        .entity_mut(partner)
        .insert(LootableShipMarker);
    assert_eq!(confirm(&mut app, Buy, 1), refused());
    assert_eq!(state(&app), (11, 110, 9, 990));
}

/// At a living station, the player's row opens Store and
/// the storage row Withdraw; Confirm moves items between the hold and the
/// station's storage with no credits and reports each move on the player; a
/// store past the cap and a withdraw past the hold refuse with no change. A
/// derelict station offers no service: its rows open Give and Take, and a
/// Store or Buy against it refuses.
#[test]
fn a_living_station_stores_and_withdraws_and_a_derelict_one_only_loots() {
    use InventoryActionType::{Buy, Store, Withdraw};
    let station_store = Store(InventoryStoreType::Station);
    let station_withdraw = Withdraw(InventoryStoreType::Station);

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.insert_resource(test_items());
    app.init_resource::<InventoryRuntime>();
    app.add_message::<InventoryActionCommand>();
    app.add_systems(Update, apply_inventory_action_commands);
    hear_ui_cues(&mut app);
    let player = spawn_player(app.world_mut(), 12);
    let station = dock_partner(app.world_mut(), player, "Waystation", 1);
    app.world_mut().entity_mut(player).insert(ShipCredits(100));
    app.world_mut().entity_mut(station).insert((
        ShipCredits(1_000),
        StationMarker,
        StationBuilds(Vec::new()),
        StationStorage::new(100_000),
    ));
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    let stored = |app: &App| {
        app.world()
            .get::<StationStorage>(station)
            .expect("a station root carries StationStorage")
            .count(&plate)
    };
    let credits = |app: &App| {
        (
            app.world().get::<ShipCredits>(player).unwrap().0,
            app.world().get::<ShipCredits>(station).unwrap().0,
        )
    };
    let offers = |app: &mut App| {
        app.world_mut()
            .run_system_once(|ships: InventoryShips| {
                let pair = ships.pair().expect("one player ship");
                let terms = ships.partner_terms(pair);
                let toward = if terms.as_ref().is_some_and(|terms| terms.stores) {
                    InventorySideType::Storage
                } else {
                    InventorySideType::Partner
                };
                [
                    (InventorySideType::Own, toward),
                    (InventorySideType::Partner, InventorySideType::Partner),
                    (InventorySideType::Storage, InventorySideType::Storage),
                ]
                .map(|(side, source)| offered_action(&side, Some(&source), terms.as_ref(), false))
            })
            .expect("reading the offers")
    };
    let confirm = |app: &mut App, action, quantity: u32| {
        app.world_mut().resource_mut::<InventoryRuntime>().draft = Some(InventoryDraft {
            action,
            item: plate.clone(),
            quantity,
        });
        app.world_mut().write_message(InventoryActionCommand {
            action,
            item: plate.clone(),
            quantity,
        });
        app.update();
        assert_eq!(
            plates(app.world(), player) + stored(app),
            12,
            "items conserve"
        );
        assert_eq!(credits(app), (100, 1_000), "no credits move");
        let draft_open = app.world().resource::<InventoryRuntime>().draft.is_some();
        (take_cues(app), draft_open)
    };
    let moved = || (vec![UiSfx::MenuSelect], false);
    let refused = || (vec![UiSfx::EditorDeny], true);

    assert_eq!(
        offers(&mut app),
        [Some(station_store), Some(Buy), Some(station_withdraw)]
    );
    assert_eq!(confirm(&mut app, station_store, 5), moved());
    assert_eq!((plates(app.world(), player), stored(&app)), (7, 5));
    assert_eq!(confirm(&mut app, station_withdraw, 2), moved());
    assert_eq!((plates(app.world(), player), stored(&app)), (9, 3));
    assert_eq!(
        app.world()
            .get::<ShipInventoryReports>(player)
            .expect("a ship root carries ShipInventoryReports")
            .0,
        vec![
            ShipInventoryReport::Stored {
                station,
                item: plate.clone(),
                count: 5,
            },
            ShipInventoryReport::Withdrawn {
                station,
                item: plate.clone(),
                count: 2,
            },
        ]
    );
    // 3 plates stored leave 70 kg of the 100 kg cap: 8 plates are 80 kg.
    assert_eq!(confirm(&mut app, station_store, 8), refused());
    assert_eq!(confirm(&mut app, station_withdraw, 4), refused());
    // The hold binds a withdraw: 9 plates in a 95 kg hold leave 5 kg.
    app.world_mut()
        .entity_mut(player)
        .insert(ShipInventory::new(
            &test_items(),
            95_000,
            [(plate.clone(), 9)],
        ));
    assert_eq!(confirm(&mut app, station_withdraw, 1), refused());
    assert_eq!((plates(app.world(), player), stored(&app)), (9, 3));

    // A dead station offers nothing: it is loot.
    app.world_mut()
        .entity_mut(station)
        .insert((DerelictShipMarker, LootableShipMarker));
    assert_eq!(
        offers(&mut app),
        [
            Some(InventoryActionType::Give),
            Some(InventoryActionType::Take),
            None
        ]
    );
    assert_eq!(confirm(&mut app, station_store, 1), refused());
    assert_eq!((plates(app.world(), player), stored(&app)), (9, 3));
}

/// Dock the rig's player at a living station named Waystation, with `cap_g`
/// of storage and one hull plate of stock.
fn dock_station(rig: &mut PanePointerRig, player: Entity, cap_g: u32) -> Entity {
    let world = rig.app.world_mut();
    let station = dock_partner(world, player, "Waystation", 1);
    world.entity_mut(player).insert(ShipCredits(100));
    world.entity_mut(station).insert((
        ShipCredits(1_000),
        StationMarker,
        StationBuilds(Vec::new()),
        StationStorage::new(cap_g),
    ));
    settle(&mut rig.app);
    take_cues(&mut rig.app);
    station
}

/// The window centre of the row of `item` in `side`'s column.
fn row_at(rig: &mut PanePointerRig, side: InventorySideType, item: &ItemDesignId) -> Vec2 {
    centre_of::<InventoryRow>(rig.app.world_mut(), |row| {
        row.side == side && row.item == *item
    })
}

/// Add `count` of `item` to the hold of `ship`.
fn load(app: &mut App, ship: Entity, item: &ItemDesignId, count: u32) {
    app.world_mut()
        .get_mut::<ShipInventory>(ship)
        .expect("a ship root carries a ShipInventory")
        .add(&test_items(), item, count);
}

/// Dock an own ship named `name` with `plates` hull plates at `station`.
fn dock_own_ship_at(
    world: &mut World,
    station: Entity,
    name: &str,
    owned: impl Bundle,
    plates: u32,
) -> Entity {
    let escort = world
        .spawn((
            SpaceshipRootMarker,
            owned,
            Name::new(name.to_string()),
            hold(plates),
        ))
        .id();
    let connection = world
        .spawn(DockingConnection {
            first_ship: escort,
            first_section: Entity::PLACEHOLDER,
            second_ship: station,
            second_section: Entity::PLACEHOLDER,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    world.entity_mut(escort).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
    escort
}

#[test]
fn take_credits_moves_the_whole_balance_once_and_a_refusal_changes_nothing() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.insert_resource(test_items());
    app.init_resource::<InventoryRuntime>();
    app.add_message::<CreditTakeCommand>();
    app.add_systems(Update, apply_credit_take_commands);
    hear_ui_cues(&mut app);
    let player = spawn_player(app.world_mut(), 12);
    let partner = dock_partner(app.world_mut(), player, "Derelict", 8);
    app.world_mut().entity_mut(player).insert(ShipCredits(100));
    app.world_mut().entity_mut(partner).insert(ShipCredits(500));
    let credits = |app: &App, ship| app.world().get::<ShipCredits>(ship).unwrap().0;
    let take = |app: &mut App| {
        app.world_mut().write_message(CreditTakeCommand);
        app.update();
        take_cues(app)
    };

    // A live ship that was never neutralized is not robbed.
    assert_eq!(take(&mut app), vec![UiSfx::EditorDeny]);
    assert_eq!((credits(&app, player), credits(&app, partner)), (100, 500));

    // Lootable: one click takes the whole balance and zeros the partner.
    app.world_mut()
        .entity_mut(partner)
        .insert(LootableShipMarker);
    assert_eq!(take(&mut app), vec![UiSfx::MenuSelect]);
    assert_eq!((credits(&app, player), credits(&app, partner)), (600, 0));

    // Repeating the action against the zeroed balance refuses again.
    assert_eq!(take(&mut app), vec![UiSfx::EditorDeny]);
    assert_eq!((credits(&app, player), credits(&app, partner)), (600, 0));

    // An overflowing take refuses without moving anything.
    app.world_mut()
        .entity_mut(player)
        .insert(ShipCredits(u32::MAX - 2));
    app.world_mut().entity_mut(partner).insert(ShipCredits(3));
    assert_eq!(take(&mut app), vec![UiSfx::EditorDeny]);
    assert_eq!(
        (credits(&app, player), credits(&app, partner)),
        (u32::MAX - 2, 3)
    );
}

/// The partner column's Take credits button shows only while the partner is
/// eligible (neutralized or lootable) and holds a credit above zero, even
/// with an empty hold, and never for an intact trading partner.
fn take_all_app(
    plates: u32,
    stacks: &[(ItemDesignId, u32)],
    credits: u32,
) -> (App, Entity, Entity) {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.insert_resource(test_items());
    app.init_resource::<InventoryRuntime>();
    app.add_message::<TakeAllCommand>();
    app.add_systems(Update, apply_take_all_commands);
    hear_ui_cues(&mut app);
    let player = spawn_player(app.world_mut(), plates);
    // The stand-in hold is replaced by `stacks` at once.
    let partner = dock_partner(app.world_mut(), player, "Derelict", 1);
    app.world_mut().entity_mut(player).insert(ShipCredits(100));
    app.world_mut().entity_mut(partner).insert((
        ShipCredits(credits),
        ShipInventory::new(&test_items(), 400_000, stacks.iter().cloned()),
    ));
    (app, player, partner)
}

/// Press Take all once: the cues it left.
fn take_all(app: &mut App) -> Vec<UiSfx> {
    app.world_mut().write_message(TakeAllCommand);
    app.update();
    take_cues(app)
}

/// What `ship` holds: its stacks and its credits.
fn holds(app: &App, ship: Entity) -> (Vec<(ItemDesignId, u32)>, u32) {
    let world = app.world();
    (
        world
            .get::<ShipInventory>(ship)
            .unwrap()
            .stacks()
            .map(|(item, count)| (item.clone(), count))
            .collect(),
        world.get::<ShipCredits>(ship).unwrap().0,
    )
}

/// Take all moves every stack and the whole balance of a lootable partner in
/// one press, leaving it empty; a partner that is not neutralized or lootable
/// is never robbed, and an emptied one refuses a second press.
#[test]
fn take_all_moves_every_stack_and_the_credits_from_a_lootable_partner() {
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    let rations = ItemDesignId::from(ItemRoleType::Rations);
    let (mut app, player, partner) =
        take_all_app(12, &[(plate.clone(), 8), (rations.clone(), 5)], 500);

    assert_eq!(take_all(&mut app), vec![UiSfx::EditorDeny]);
    assert_eq!(holds(&app, player), (vec![(plate.clone(), 12)], 100));

    app.world_mut()
        .entity_mut(partner)
        .insert(LootableShipMarker);
    assert_eq!(take_all(&mut app), vec![UiSfx::MenuSelect]);
    assert_eq!(holds(&app, player), (vec![(plate, 20), (rations, 5)], 600));
    assert_eq!(holds(&app, partner), (vec![], 0));

    assert_eq!(take_all(&mut app), vec![UiSfx::EditorDeny]);
}

/// With room for only part of the wreck's hold, Take all takes what fits and
/// the credits and names what stayed; pressed again with the hold full, it
/// refuses and moves nothing.
#[test]
fn take_all_with_a_nearly_full_hold_takes_what_fits_and_names_what_stayed() {
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    // 380 of 400 kg: room for two 10 kg plates.
    let (mut app, player, partner) = take_all_app(38, &[(plate.clone(), 8)], 50);
    app.world_mut()
        .entity_mut(partner)
        .insert(LootableShipMarker);

    assert_eq!(take_all(&mut app), vec![UiSfx::MenuSelect]);
    assert_eq!(holds(&app, player), (vec![(plate.clone(), 40)], 150));
    assert_eq!(holds(&app, partner), (vec![(plate.clone(), 6)], 0));

    assert_eq!(take_all(&mut app), vec![UiSfx::EditorDeny]);
    assert_eq!(holds(&app, player), (vec![(plate.clone(), 40)], 150));
    assert_eq!(holds(&app, partner), (vec![(plate, 6)], 0));
}

/// The strip block over the partner column and its Take all button show
/// only while docked with a wreck the player may loot: never at an intact
/// ship or a living station, and again once that station is derelict.
#[test]
fn confirm_jettisons_through_the_intake_and_a_refusal_changes_nothing() {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.insert_resource(test_items());
    app.init_resource::<InventoryRuntime>();
    app.add_message::<InventoryActionCommand>();
    app.add_systems(Update, apply_inventory_action_commands);
    hear_ui_cues(&mut app);
    let player = spawn_player(app.world_mut(), 12);
    let command = |quantity: u32| InventoryActionCommand {
        action: InventoryActionType::Jettison,
        item: ItemDesignId::from(ItemRoleType::HullPlate),
        quantity,
    };
    // Write confirmed commands with their draft open, and run them.
    let confirm = |app: &mut App, quantities: &[u32]| {
        for &quantity in quantities {
            app.world_mut().resource_mut::<InventoryRuntime>().draft = Some(InventoryDraft {
                action: InventoryActionType::Jettison,
                item: ItemDesignId::from(ItemRoleType::HullPlate),
                quantity,
            });
            app.world_mut().write_message(command(quantity));
        }
        app.update();
        let draft_open = app.world().resource::<InventoryRuntime>().draft.is_some();
        (take_cues(app), draft_open)
    };
    let dropped = || (vec![UiSfx::MenuSelect], false);
    let refused = || (vec![UiSfx::EditorDeny], true);
    let queue = |app: &App, intake: Entity| {
        app.world()
            .get::<CargoIntakeEjectionQueue>(intake)
            .map(|queue| {
                queue
                    .0
                    .iter()
                    .map(|canister| canister.total_mass_g(&test_items()))
                    .collect()
            })
    };

    assert_eq!(confirm(&mut app, &[4]), refused());
    assert_eq!(plates(app.world(), player), 12);

    let intake = app
        .world_mut()
        .spawn((ChildOf(player), CargoIntakeSectionMarker))
        .id();
    assert_eq!(confirm(&mut app, &[0]), refused());
    assert_eq!(confirm(&mut app, &[13]), refused());
    assert_eq!(plates(app.world(), player), 12);
    assert_eq!(queue(&app, intake), None);

    // The stack leaves the hold and waits on the intake in the same run; a
    // second jettison in that run merges into the waiting canister.
    assert_eq!(
        confirm(&mut app, &[4, 1]),
        (vec![UiSfx::MenuSelect, UiSfx::MenuSelect], false)
    );
    assert_eq!(plates(app.world(), player), 7);
    assert_eq!(queue(&app, intake), Some(vec![50_000]));
    assert_eq!(confirm(&mut app, &[1]), dropped());
    assert_eq!(plates(app.world(), player), 6);
    assert_eq!(queue(&app, intake), Some(vec![60_000]));

    // Confirm removes the whole quantity at once and tops up the waiting
    // 190 kg canister: all 39 plates fit under the 1,000 kg canister cap.
    app.world_mut().entity_mut(player).insert(hold(39));
    app.world_mut()
        .entity_mut(intake)
        .insert(CargoIntakeEjectionQueue(VecDeque::from([
            CargoCanister::new(
                &test_items(),
                &ItemDesignId::from(ItemRoleType::HullPlate),
                19,
            ),
        ])));
    assert_eq!(confirm(&mut app, &[40]), refused());
    assert_eq!(plates(app.world(), player), 39);
    assert_eq!(queue(&app, intake), Some(vec![190_000]));
    assert_eq!(confirm(&mut app, &[39]), dropped());
    assert_eq!(plates(app.world(), player), 0);
    assert_eq!(queue(&app, intake), Some(vec![580_000]));
    app.world_mut()
        .entity_mut(intake)
        .remove::<CargoIntakeEjectionQueue>();
    app.world_mut().entity_mut(player).insert(hold(12));

    // A disabled intake is no intake, and a docked ship drops nothing.
    app.world_mut()
        .entity_mut(intake)
        .insert(SectionInactiveMarker);
    assert_eq!(confirm(&mut app, &[1]), refused());
    app.world_mut()
        .entity_mut(intake)
        .remove::<SectionInactiveMarker>();
    dock_partner(app.world_mut(), player, "Derelict", 8);
    assert_eq!(confirm(&mut app, &[1]), refused());
    assert_eq!(plates(app.world(), player), 12);
    assert_eq!(queue(&app, intake), None);
}

/// Before the mod merge publishes the item catalog, the pane's systems wait
/// and the app runs on; once the catalog lands, a confirmed jettison moves
/// the stock into the intake's queue.
#[test]
fn the_inventory_pane_waits_for_the_merged_item_catalog() {
    let (mut rig, player) = inventory_rig();
    let catalog = rig
        .app
        .world_mut()
        .remove_resource::<GameItems>()
        .expect("the rig starts with a catalog");
    let intake = rig
        .app
        .world_mut()
        .spawn((ChildOf(player), CargoIntakeSectionMarker))
        .id();
    settle(&mut rig.app);
    assert_eq!(plates(rig.app.world(), player), 12);

    rig.app.insert_resource(catalog);
    let jettison = InventoryActionType::Jettison;
    let item = ItemDesignId::from(ItemRoleType::HullPlate);
    rig.app.world_mut().resource_mut::<InventoryRuntime>().draft = Some(InventoryDraft {
        action: jettison,
        item: item.clone(),
        quantity: 4,
    });
    rig.app.world_mut().write_message(InventoryActionCommand {
        action: jettison,
        item,
        quantity: 4,
    });
    rig.app.update();
    assert_eq!(plates(rig.app.world(), player), 8);
    let queued: Vec<u32> = rig
        .app
        .world()
        .get::<CargoIntakeEjectionQueue>(intake)
        .expect("the jettison queues a canister on the intake")
        .0
        .iter()
        .map(|canister| canister.total_mass_g(&test_items()))
        .collect();
    assert_eq!(queued, [40_000]);
}

/// An item only the content catalog defines, which no engine code names,
/// leaves the hold through a jettison into the intake's waiting canister and
/// trades at its authored prices. Count and credits are conserved.
#[test]
fn a_catalog_only_item_jettisons_sells_and_buys_through_the_pane_commands() {
    use InventoryActionType::{Buy, Jettison, Sell};

    let core = ItemDesignId::from("fixture_core");
    let items = GameItems::new(test_items().iter().cloned().chain([ItemDesign {
        id: core.clone(),
        name: "Fixture core".to_string(),
        about: "A catalog-only item for tests.".to_string(),
        category: ItemCategoryType::Parts,
        mass_g: 5_000,
        market: ItemMarketType::Traded {
            lot: 1,
            ask_cr: 60,
            bid_cr: 45,
        },
    }]));
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.insert_resource(items.clone());
    app.init_resource::<InventoryRuntime>();
    app.add_message::<InventoryActionCommand>();
    app.add_systems(Update, apply_inventory_action_commands);
    hear_ui_cues(&mut app);
    let stock = |count: u32| ShipInventory::new(&items, 400_000, [(core.clone(), count)]);
    // `hold` refuses a zero stack, so both ships start with one plate and
    // take a core-only hold in its place.
    let player = spawn_player(app.world_mut(), 1);
    app.world_mut()
        .entity_mut(player)
        .insert((stock(6), ShipCredits(100)));
    let intake = app
        .world_mut()
        .spawn((ChildOf(player), CargoIntakeSectionMarker))
        .id();
    let confirm = |app: &mut App, action, quantity: u32| {
        app.world_mut().resource_mut::<InventoryRuntime>().draft = Some(InventoryDraft {
            action,
            item: core.clone(),
            quantity,
        });
        app.world_mut().write_message(InventoryActionCommand {
            action,
            item: core.clone(),
            quantity,
        });
        app.update();
        take_cues(app)
    };
    let done = || vec![UiSfx::MenuSelect];
    let held = |app: &App, ship: Entity| {
        let hold = app.world().get::<ShipInventory>(ship).unwrap();
        let credits = app.world().get::<ShipCredits>(ship).unwrap().0;
        (hold.count(&core), hold.used_g(&items), credits)
    };
    let queued = |app: &App| -> Vec<(Vec<(ItemDesignId, u32)>, u32)> {
        app.world()
            .get::<CargoIntakeEjectionQueue>(intake)
            .expect("a jettison queues on the intake")
            .0
            .iter()
            .map(|canister| {
                let stacks = canister
                    .stacks()
                    .map(|(item, count)| (item.clone(), count))
                    .collect();
                (stacks, canister.total_mass_g(&items))
            })
            .collect()
    };

    assert_eq!(confirm(&mut app, Jettison, 2), done());
    assert_eq!(held(&app, player), (4, 20_000, 100));
    assert_eq!(queued(&app), [(vec![(core.clone(), 2)], 10_000)]);

    // The core asks 60 cr and bids 45 cr.
    let partner = dock_partner(app.world_mut(), player, "Trader", 1);
    app.world_mut()
        .entity_mut(partner)
        .insert((stock(4), ShipCredits(1_000)));
    assert_eq!(confirm(&mut app, Sell, 3), done());
    assert_eq!(held(&app, player), (1, 5_000, 235));
    assert_eq!(held(&app, partner), (7, 35_000, 865));
    assert_eq!(confirm(&mut app, Buy, 2), done());
    assert_eq!(held(&app, player), (3, 15_000, 115));
    assert_eq!(held(&app, partner), (5, 25_000, 985));
    assert_eq!(queued(&app), [(vec![(core.clone(), 2)], 10_000)]);
}

/// A generated wreck as the open world spawns it, docked through the real
/// docking systems and looted and restocked through the pane's own transfer
/// system.
mod generated_wreck {
    use nova_events::prelude::{Meters, Meters3, MetersPerSecond3};
    use nova_gameplay::test_support::{settle as settle_physics, unfinished_integrity_physics_app};
    use nova_scenario::prelude::{
        resolve_ship_design, spaceship_scenario_object, GameShipDesigns, ShipDesignPrototype,
        ShipDesignSource, SpaceshipConfig, SpaceshipController, SpaceshipPlugin,
    };
    use nova_ship::{
        flight::prelude::NovaFlightPlugin,
        prelude::{
            DockingConnectionRequest, FactionPaletteConfig, GameSections, GameStyles,
            PDControllerPlugin, SectionConfig, ShipCapabilities, ShipStyleConfig,
            SpaceshipSectionPlugin,
        },
    };
    use nova_world::{materialize_sector, prelude::*, ObserverBody};
    use nova_world_base::prelude::{
        generate_wreck, ship_stock, ShipLayoutRequest, ShipMiningType, ShipPartFamilyType,
        ShipPartPack, ShipPartSnapshot, ShipSpareDriveType,
    };
    use serde::Deserialize;

    use super::*;

    /// The open world's player hull and the collar it docks on, facing -X.
    const WARSHIP: &str = "line_warship";
    const PLAYER_COLLAR: &str = "port_collar";
    /// Face-to-face gap at capture, cells: inside the one-cell capture
    /// distance.
    const GAP: f32 = 0.5;
    /// What the player carries before the dock.
    const PLAYER_PLATES: u32 = 12;

    #[derive(Deserialize)]
    #[expect(
        clippy::large_enum_variant,
        reason = "each catalog entry is parsed once and moved out"
    )]
    enum Entry {
        Section(SectionConfig),
        Ship(ShipDesignPrototype),
        Style(ShipStyleConfig),
        Palette(FactionPaletteConfig),
    }

    /// The shipped section, ship, style and palette catalogs: a generated
    /// hull wears its role's style in its civilization's palette, which the
    /// skin resolves against the loaded catalog.
    fn catalog() -> (Vec<SectionConfig>, Vec<ShipDesignPrototype>, GameStyles) {
        let load = |path: &str| -> Vec<Entry> {
            let file = format!("{}/../../assets/base/{path}", env!("CARGO_MANIFEST_DIR"));
            ron::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap()
        };
        let (mut sections, mut ships, mut styles, mut palettes) =
            (Vec::new(), Vec::new(), Vec::new(), Vec::new());
        for entry in load("sections/base.content.ron")
            .into_iter()
            .chain(load("ships/base.content.ron"))
            .chain(load("styles/base.content.ron"))
            .chain(load("palettes/base.content.ron"))
        {
            match entry {
                Entry::Section(section) => sections.push(section),
                Entry::Ship(ship) => ships.push(ship),
                Entry::Style(style) => styles.push(style),
                Entry::Palette(palette) => palettes.push(palette),
            }
        }
        (sections, ships, GameStyles::new(styles, palettes))
    }

    /// One entry of the shipped research catalog.
    #[derive(Deserialize)]
    enum ResearchEntry {
        ResearchPack(serde::de::IgnoredAny),
        ResearchNode(ResearchNodeDesign),
    }

    /// The shipped research tree: it decides which parts a civilization
    /// knows, so a generated wreck's hull.
    fn research() -> GameResearchTree {
        let file = format!(
            "{}/../../assets/base/research/base.content.ron",
            env!("CARGO_MANIFEST_DIR")
        );
        let entries: Vec<ResearchEntry> =
            ron::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
        GameResearchTree::new(entries.into_iter().filter_map(|entry| match entry {
            ResearchEntry::ResearchNode(node) => Some(node),
            ResearchEntry::ResearchPack(_) => None,
        }))
    }

    /// A generator whose every cell holds one ship.
    #[derive(Clone, Debug)]
    struct OneShip(SectorShip);

    impl SectorGenerator for OneShip {
        fn validate(&self, _geometry: WorldGeometry) -> Result<(), SectorFault> {
            Ok(())
        }

        fn generate(&self, input: SectorGenerationInput) -> Result<SectorManifest, SectorFault> {
            Ok(SectorManifest {
                coord: input.coord,
                cluster_types: Vec::new(),
                asteroids: Vec::new(),
                planets: Vec::new(),
                ships: vec![self.0.clone()],
                stations: Vec::new(),
            })
        }
    }

    /// How many of `item` `ship` carries.
    fn count(world: &World, ship: Entity, item: &ItemDesignId) -> u32 {
        world
            .get::<ShipInventory>(ship)
            .expect("a ship root carries a ShipInventory")
            .count(item)
    }

    /// Write one confirmed command with its draft open, run it, and return
    /// whether it moved: a move closes the draft.
    fn confirm(
        app: &mut App,
        action: InventoryActionType,
        item: ItemDesignId,
        quantity: u32,
    ) -> bool {
        let command = InventoryActionCommand {
            action,
            item: item.clone(),
            quantity,
        };
        app.world_mut().resource_mut::<InventoryRuntime>().draft = Some(InventoryDraft {
            action,
            item,
            quantity,
        });
        app.world_mut().write_message(command);
        app.update();
        app.world().resource::<InventoryRuntime>().draft.is_none()
    }

    #[test]
    fn a_docked_generated_wreck_gives_its_stock_by_take_and_takes_it_back_by_give() {
        let (sections, ships, styles) = catalog();
        let snapshot = ShipPartSnapshot::build(
            &[ShipPartPack {
                id: "base".to_string(),
                dependencies: Vec::new(),
                sections: sections.clone(),
            }],
            &styles.palettes,
            &research(),
        )
        .unwrap_or_else(|faults| panic!("the base snapshot builds: {faults:?}"));

        // An armored wreck: its weapons spawn inactive, and it must still
        // not read as neutralized.
        let request = ShipLayoutRequest {
            seed: 3,
            civilization: CivilizationId {
                world_seed: 7,
                node: [0, 0, 0],
            },
            role: ShipRoleType::Armored,
            advancement: 0.5,
            size: ShipSizeType::Advancement,
            spare_drive: ShipSpareDriveType::Without,
            mining: ShipMiningType::Drawn,
        };
        let wreck =
            generate_wreck(&snapshot, request).unwrap_or_else(|failure| panic!("{failure}"));
        let stock = ship_stock(
            &snapshot,
            &test_items(),
            &wreck.design,
            request.role,
            SectorShipConditionType::Derelict,
            request.advancement,
            5,
        )
        .expect("a wreck's hull holds its role's lightest item");
        let (drawn_item, drawn) = stock
            .stacks()
            .next()
            .map(|(item, count)| (item.clone(), count))
            .expect("ship_stock never returns empty stock");
        let dock = wreck
            .design
            .sections
            .iter()
            .filter(|section| {
                snapshot
                    .parts()
                    .iter()
                    .find(|part| part.id() == section.source.prototype_id())
                    .is_some_and(|part| part.family == ShipPartFamilyType::Docking)
            })
            .max_by(|a, b| a.position.x.total_cmp(&b.position.x))
            .expect("every generated ship docks")
            .position;
        assert!(dock.x > 0.0, "the wreck's starboard dock faces +X");

        let edge = Meters(32_000.0);
        let centre = SectorCoord::ORIGIN.centre(edge);
        let config = WorldConfig {
            seed: 7,
            sector_edge: edge,
            active_radius: 1,
            generator: OneShip(SectorShip {
                id: sector_id(SectorCoord::ORIGIN, "ship", 0),
                position: centre,
                rotation: Quat::IDENTITY,
                clearance: wreck.clearance,
                condition: SectorShipConditionType::Derelict,
                civilization: request.civilization,
                role: request.role,
                spawn: SpaceshipConfig {
                    design: ShipDesignSource::Inline(wreck.design.clone()),
                    controller: SpaceshipController::None,
                    initial_velocity: MetersPerSecond3::ZERO,
                    allegiance: Some(Allegiance::Neutral),
                    capabilities: ShipCapabilities::default(),
                    inventory: stock,
                    lootable: true,
                    credits: 0,
                },
                market: None,
                assignment: None,
            }),
        };
        let prepared =
            prepare_sector(config, SectorCoord::ORIGIN).expect("one valid wreck prepares");

        let mut app = unfinished_integrity_physics_app();
        app.add_plugins((
            PDControllerPlugin,
            SpaceshipSectionPlugin { render: false },
            SpaceshipPlugin,
            NovaFlightPlugin,
        ));
        app.insert_resource(GameSections(sections));
        app.insert_resource(GameShipDesigns(ships));
        app.insert_resource(styles);
        app.insert_resource(test_items());
        app.init_resource::<nova_gameplay::inventory::CargoCanisterIdAllocator>();
        app.init_resource::<InventoryRuntime>();
        app.add_message::<InventoryActionCommand>();
        app.add_systems(Update, apply_inventory_action_commands);
        hear_ui_cues(&mut app);
        app.finish();

        // The world spawns the wreck, with the observer far from it.
        let loaded = app.world().resource::<GameSections>().clone();
        let world = app.world_mut();
        materialize_sector(
            &mut world.commands(),
            prepared,
            &loaded,
            ObserverBody {
                position: centre + Meters3::new(0.0, 0.0, 10_000.0),
                reach: Meters::ZERO,
            },
            &WorldClock::default(),
        );
        world.flush();
        let wreck = world
            .query_filtered::<Entity, With<DerelictShipMarker>>()
            .single(world)
            .expect("the world spawned one wreck");

        // The player's port collar square to the wreck's dock, GAP apart.
        let (warship, errors) = resolve_ship_design(
            &ShipDesignSource::prototype(WARSHIP),
            app.world().resource::<GameShipDesigns>(),
            app.world().resource::<GameSections>(),
        );
        assert!(errors.is_empty(), "{errors:?}");
        let collar = warship
            .sections
            .iter()
            .find(|section| section.id == PLAYER_COLLAR)
            .expect("the warship has a port collar")
            .position;
        let player = app
            .world_mut()
            .spawn((
                Transform::from_translation(
                    centre.to_engine() + dock + Vec3::X * (1.0 + GAP) - collar,
                ),
                spaceship_scenario_object(SpaceshipConfig {
                    design: ShipDesignSource::prototype(WARSHIP),
                    controller: SpaceshipController::None,
                    initial_velocity: MetersPerSecond3::ZERO,
                    allegiance: None,
                    capabilities: default(),
                    inventory: ShipInventoryStock::new([(
                        ItemDesignId::from(ItemRoleType::HullPlate),
                        PLAYER_PLATES,
                    )]),
                    lootable: false,
                    credits: 0,
                }),
            ))
            .id();
        settle_physics(&mut app);
        settle_physics(&mut app);
        app.world_mut()
            .entity_mut(player)
            .insert(PlayerSpaceshipMarker);
        app.world_mut().trigger(DockingConnectionRequest {
            entity: player,
            target: wreck,
        });
        app.update();
        assert!(
            app.world().get::<DockedShip>(player).is_some(),
            "the real dock with the wreck was refused"
        );
        settle_physics(&mut app);

        let entity = app.world().entity(wreck);
        assert!(entity.contains::<LootableShipMarker>());
        assert!(!entity.contains::<NeutralizedMarker>());
        assert_eq!(entity.get::<Allegiance>(), Some(&Allegiance::Neutral));
        assert_eq!(
            count(app.world(), wreck, &drawn_item),
            drawn,
            "the wreck spawns its stock"
        );
        let held = |app: &App| {
            (
                count(app.world(), player, &drawn_item),
                count(app.world(), wreck, &drawn_item),
            )
        };
        let before_take = held(&app).0;

        assert!(confirm(
            &mut app,
            InventoryActionType::Take,
            drawn_item.clone(),
            drawn
        ));
        assert_eq!(held(&app), (before_take + drawn, 0));
        assert!(confirm(
            &mut app,
            InventoryActionType::Give,
            drawn_item.clone(),
            1
        ));
        assert_eq!(held(&app), (before_take + drawn - 1, 1));
    }
}

/// The entity named `name`.
fn named(world: &mut World, name: &str) -> Entity {
    world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, each)| each.as_str() == name)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("no node named {name}"))
}

/// Click the centre of the node named `name`.
fn click_named(rig: &mut PanePointerRig, name: &str) {
    let entity = named(rig.app.world_mut(), name);
    let at = rig
        .app
        .world()
        .get::<UiGlobalTransform>(entity)
        .expect("the node is laid out")
        .translation;
    click_at(rig, at);
}

/// Every text under `root`, in tree order, each with its spans joined: a
/// Whether `entity` draws nothing a player reads as the node's text: a
/// hidden part, such as the copy that sizes a row's name, or a hover panel.
fn shown_nowhere(world: &World, entity: Entity) -> bool {
    world.get::<Visibility>(entity) == Some(&Visibility::Hidden)
        || world.get::<nova_ui::widget::TooltipPanel>(entity).is_some()
}

/// figure and its unit read `40 kg`.
fn texts_under(world: &mut World, root: Entity) -> Vec<String> {
    let mut texts = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if shown_nowhere(world, entity) {
            continue;
        }
        if let Some(text) = world.get::<Text>(entity) {
            let mut line = text.0.clone();
            if let Some(children) = world.get::<Children>(entity) {
                for child in children {
                    if let Some(span) = world.get::<TextSpan>(*child) {
                        line.push_str(&span.0);
                    }
                }
            }
            if !line.is_empty() {
                texts.push(line);
            }
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter().rev());
        }
    }
    texts
}

/// One table's rows, each as the texts of its cells.
fn table_rows(world: &mut World, side: TableSideType) -> Vec<Vec<String>> {
    let scroll = world
        .query::<(Entity, &SectionScroll)>()
        .iter(world)
        .find(|(_, scroll)| scroll.0 == side)
        .map(|(entity, _)| entity)
        .expect("the pane has a table per side");
    let mut rows = Vec::new();
    let mut stack = vec![scroll];
    while let Some(entity) = stack.pop() {
        if world.get::<InventoryRow>(entity).is_some() {
            rows.push(texts_under(world, entity));
            continue;
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter().rev());
        }
    }
    rows
}

/// One table's column heads.
fn table_heads(world: &mut World, side: TableSideType) -> Vec<String> {
    let scroll = world
        .query::<(Entity, &SectionScroll)>()
        .iter(world)
        .find(|(_, scroll)| scroll.0 == side)
        .map(|(entity, _)| entity)
        .expect("the pane has a table per side");
    let head = world
        .query_filtered::<(Entity, &ChildOf), With<nova_ui::prelude::TableHead>>()
        .iter(world)
        .find(|(_, parent)| {
            world
                .get::<ChildOf>(parent.parent())
                .is_some_and(|table| table.parent() == scroll)
        })
        .map(|(entity, _)| entity)
        .expect("the table has a head row");
    texts_under(world, head)
}

/// The Target column's head texts.
fn target_head(world: &mut World) -> Vec<String> {
    let head = world
        .query::<(Entity, &SectionHead)>()
        .iter(world)
        .find(|(_, head)| head.0 == TableSideType::Partner)
        .map(|(entity, _)| entity)
        .expect("the pane has a Target column");
    texts_under(world, head)
}

/// The hover of the row of `item` on `side`.
fn row_hover(world: &mut World, side: &InventorySideType, item: &ItemDesignId) -> TooltipCard {
    let row = named(world, &row_name(side, item));
    world
        .get::<TooltipCard>(row)
        .expect("an item row has a hover")
        .clone()
}

/// Every text of the detail panel.
fn detail_texts(world: &mut World) -> Vec<String> {
    let panel = named(world, INVENTORY_DETAIL);
    texts_under(world, panel)
}

/// The detail's verb label and whether it is ready.
fn verb(world: &mut World) -> Option<(String, VerbGate)> {
    let confirm = world
        .query_filtered::<Entity, With<InventoryDraftConfirm>>()
        .iter(world)
        .next()?;
    let gate = world.get::<VerbGate>(confirm).cloned()?;
    Some((texts_under(world, confirm).join(" "), gate))
}

/// Pick the row of `item` on `side`, as a click does.
fn pick(rig: &mut PanePointerRig, side: InventorySideType, item: &ItemDesignId) {
    let at = row_at(rig, side, item);
    click_at(rig, at);
}

/// The Target select's options, in the order it drops.
fn target_options(world: &mut World) -> Vec<String> {
    let select = named(world, INVENTORY_TARGET);
    world
        .get::<Select>(select)
        .expect("the Target select carries its options")
        .options
        .clone()
}

/// Open the Target select and click its option `label`, as the player does.
fn choose_target(rig: &mut PanePointerRig, label: &str) {
    click_named(rig, INVENTORY_TARGET);
    click_named(rig, &format!("Select Option {label}"));
}

/// A row reads its name and `xN`, its figures in its hover. One filter
/// changes the rows of every list. Undocked, the Target column reads `No
/// target.` only.
#[test]
fn a_filter_changes_the_rows_and_a_row_hovers_its_figures() {
    let (mut rig, player) = inventory_rig();
    let rations = ItemDesignId::from(ItemRoleType::Rations);
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    load(&mut rig.app, player, &rations, 5);
    settle(&mut rig.app);

    let world = rig.app.world_mut();
    assert_eq!(target_head(world), ["No target."]);
    assert_eq!(table_heads(world, TableSideType::Own), ["Item ^"]);
    assert_eq!(
        table_rows(world, TableSideType::Own)[1],
        ["Rations".to_string(), "x5".to_string()]
    );
    assert_eq!(
        table_rows(world, TableSideType::Own)
            .iter()
            .map(|row| row[0].clone())
            .collect::<Vec<_>>(),
        ["Hull plate", "Rations"]
    );

    dock_partner(rig.app.world_mut(), player, "Picket", 40);
    settle(&mut rig.app);
    let world = rig.app.world_mut();
    assert_eq!(table_heads(world, TableSideType::Partner), ["Item ^"]);
    assert_eq!(
        table_rows(world, TableSideType::Partner)[0],
        ["Hull plate".to_string(), "x40".to_string()]
    );
    let hover = row_hover(world, &InventorySideType::Partner, &plate);
    assert!(
        hover.blocks.is_empty(),
        "a row hovers no Stack or price block"
    );
    let ask = test_items()
        .design(&plate)
        .reference_price()
        .expect("a hull plate trades")
        .ask_cr;
    let price = hover
        .item
        .facts
        .iter()
        .find(|fact| fact.label == "Price")
        .expect("the card reads its Price");
    assert_eq!(
        (
            price.value.as_str(),
            price.unit.as_str(),
            price.note.text().as_str()
        ),
        (ask.to_string().as_str(), "cr", "")
    );

    click_named(&mut rig, &format!("{INVENTORY_FILTER_PREFIX}Food"));
    let world = rig.app.world_mut();
    assert_eq!(
        table_rows(world, TableSideType::Own)
            .iter()
            .map(|row| row[0].clone())
            .collect::<Vec<_>>(),
        ["Rations"]
    );
    assert!(table_rows(world, TableSideType::Partner).is_empty());
}

/// At a station the player does not own, the Target select lists its
/// Market and its Storage: a row of the player's ship sells to the Market
/// and gives to the Storage, and the Market's row buys. Once the player owns
/// the station, the same rows read Give and Take, and no word of a trade is
/// left in the detail.
#[test]
fn an_owned_station_shows_give_and_take_and_never_sell_or_buy() {
    use InventorySideType::{Own, Partner};

    let (mut rig, player) = inventory_rig();
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    let station = dock_station(&mut rig, player, 100_000);
    assert_eq!(
        target_options(rig.app.world_mut()),
        ["Waystation Market", "Waystation Storage"]
    );
    pick(&mut rig, Own, &plate);
    assert_eq!(
        verb(rig.app.world_mut()).map(|(word, _)| word),
        Some("Sell".to_string())
    );
    choose_target(&mut rig, "Waystation Storage");
    assert_eq!(
        verb(rig.app.world_mut()).map(|(word, _)| word),
        Some("Give".to_string())
    );
    choose_target(&mut rig, "Waystation Market");
    pick(&mut rig, Partner, &plate);
    assert_eq!(
        verb(rig.app.world_mut()).map(|(word, _)| word),
        Some("Buy".to_string())
    );

    rig.app
        .world_mut()
        .entity_mut(station)
        .insert(OwnedStationMarker);
    settle(&mut rig.app);
    assert_eq!(
        target_options(rig.app.world_mut()),
        ["Waystation", "Waystation Storage"]
    );
    pick(&mut rig, Own, &plate);
    let world = rig.app.world_mut();
    let texts = detail_texts(world);
    assert_eq!(verb(world).map(|(word, _)| word), Some("Give".to_string()));
    for word in [
        "Sell",
        "Buy",
        "Store",
        "Withdraw",
        "Total income",
        "Total cost",
    ] {
        assert!(
            !texts.iter().any(|text| text == word),
            "{word} in {texts:?}"
        );
    }
    pick(&mut rig, Partner, &plate);
    assert_eq!(
        verb(rig.app.world_mut()).map(|(word, _)| word),
        Some("Take".to_string())
    );
    choose_target(&mut rig, "Waystation Storage");
    pick(&mut rig, Own, &plate);
    assert_eq!(
        verb(rig.app.world_mut()).map(|(word, _)| word),
        Some("Give".to_string())
    );
}

/// The verb is disabled, and the figure that blocks it turns to the danger
/// tone, while the move would be refused: a buy the balance cannot pay,
/// with the balance beside the price, since the move head names none.
#[test]
fn the_verb_is_disabled_while_the_move_would_be_refused() {
    use InventorySideType::Partner;

    let (mut rig, player) = inventory_rig();
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    let station = dock_station(&mut rig, player, 100_000);
    rig.app.world_mut().entity_mut(station).insert(hold(30));
    settle(&mut rig.app);
    pick(&mut rig, Partner, &plate);
    assert_eq!(
        verb(rig.app.world_mut()),
        Some(("Buy".to_string(), VerbGate::Ready))
    );
    rig.app
        .world_mut()
        .entity_mut(player)
        .insert(ShipCredits(0));
    settle(&mut rig.app);
    let world = rig.app.world_mut();
    assert_eq!(verb(world), Some(("Buy".to_string(), VerbGate::Disabled)));
    let price = named(world, INVENTORY_DRAFT_PRICE);
    assert_eq!(
        world.get::<ThemedText>(price).map(|themed| themed.color),
        Some(UiColorType::Danger)
    );
    let unit: Vec<String> = world
        .get::<Children>(price)
        .into_iter()
        .flatten()
        .filter_map(|child| world.get::<TextSpan>(*child))
        .map(|span| span.0.clone())
        .collect();
    assert_eq!(unit, [" cr, balance 0"]);
}

/// A station the player owns and is not docked at closes the Target list
/// and reads only: its rows show, and they offer no verb.
#[test]
fn a_station_the_player_owns_away_is_a_read_only_source() {
    use nova_events::prelude::{GeneratedBodyId, SectorCoord};
    use nova_world_base::prelude::{StationLedger, StationLedgers};

    let (mut rig, player) = inventory_rig();
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    let home = GeneratedBodyId::new(SectorCoord::ORIGIN, "home", 0);
    let mut ledgers = StationLedgers::default();
    ledgers.open(home.clone(), StationLedger::open(0.0));
    rig.app.insert_resource(ledgers);
    rig.app.world_mut().spawn((
        SpaceshipRootMarker,
        StationMarker,
        OwnedStationMarker,
        home.clone(),
        Name::new("HOME"),
        ShipCredits(900),
        hold(7),
        StationResearch::default(),
        StationAdvancement(0.0),
        GlobalTransform::default(),
    ));
    dock_station(&mut rig, player, 100_000);
    rig.app
        .world_mut()
        .resource_mut::<InventoryRuntime>()
        .show_station(home.clone());
    settle(&mut rig.app);
    let world = rig.app.world_mut();
    assert_eq!(
        target_options(world),
        ["Waystation Market", "Waystation Storage", "HOME"]
    );
    let rows = table_rows(world, TableSideType::Partner);
    assert_eq!(rows[0], ["Hull plate".to_string(), "x7".to_string()]);
    pick(&mut rig, InventorySideType::Station(home), &plate);
    assert_eq!(verb(rig.app.world_mut()), None);
    pick(&mut rig, InventorySideType::Own, &plate);
    assert_eq!(verb(rig.app.world_mut()), None, "nothing moves toward it");
}

/// An own ship docked beside the player is a Target: picked in the select,
/// the move of a row of the player's ship into it reads Give, and its row
/// brings the stack back by Take.
#[test]
fn an_own_ship_docked_beside_the_player_gives_and_takes() {
    use InventorySideType::{Hold, Own};

    let (mut rig, player) = inventory_rig();
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    let station = dock_station(&mut rig, player, 100_000);
    let mule = dock_own_ship_at(rig.app.world_mut(), station, "Mule-3", OwnedShipMarker, 4);
    settle(&mut rig.app);
    assert_eq!(
        target_options(rig.app.world_mut()),
        ["Waystation Market", "Waystation Storage", "Mule-3"]
    );
    choose_target(&mut rig, "Mule-3");
    pick(&mut rig, Own, &plate);
    // The move head names only its verb; the select names the Target.
    assert!(!detail_texts(rig.app.world_mut()).contains(&"Mule-3".to_string()));
    assert_eq!(
        verb(rig.app.world_mut()).map(|(word, _)| word),
        Some("Give".to_string())
    );
    click_named(&mut rig, "InventoryDraftConfirm");
    assert_eq!(
        (
            plates(rig.app.world(), player),
            plates(rig.app.world(), mule)
        ),
        (11, 5)
    );
    pick(&mut rig, Hold(mule), &plate);
    assert_eq!(
        verb(rig.app.world_mut()).map(|(word, _)| word),
        Some("Take".to_string())
    );
}

/// The meter of the move section's amount row, as each frame ends: the
/// colour of every block of the slider, in order. A frame with no amount
/// row records nothing.
#[derive(Resource, Default)]
struct DraftMeterFrames(Vec<Vec<Color>>);

fn record_draft_meter(
    sliders: Query<(&Name, &Children), With<AmountSlider>>,
    blocks: Query<(&SliderBlock, &BackgroundColor)>,
    mut frames: ResMut<DraftMeterFrames>,
) {
    for (name, kids) in &sliders {
        if name.as_str() != "InventoryDraftSlider" {
            continue;
        }
        let mut meter: Vec<(usize, Color)> = kids
            .iter()
            .filter_map(|kid| blocks.get(kid).ok())
            .map(|(block, colour)| (block.0, colour.0))
            .collect();
        meter.sort_by_key(|(index, _)| *index);
        frames
            .0
            .push(meter.into_iter().map(|(_, colour)| colour).collect());
    }
}

/// Owner report 2026-11-27: a click on Sell or Store made the amount meter
/// flicker full. A new Target or a confirmed move rebuilds the move section,
/// and the rebuilt amount row must show the amount it holds from its first
/// frame: one of twelve plates is an empty meter on every frame.
#[test]
fn a_new_target_or_a_confirmed_move_never_flickers_the_amount_meter_full() {
    use InventorySideType::Own;

    let (mut rig, player) = inventory_rig();
    rig.app.init_resource::<DraftMeterFrames>();
    rig.app.add_systems(Last, record_draft_meter);
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    dock_station(&mut rig, player, 100_000);
    pick(&mut rig, Own, &plate);
    settle(&mut rig.app);
    let steady = rig
        .app
        .world()
        .resource::<DraftMeterFrames>()
        .0
        .last()
        .cloned()
        .expect("the move section shows an amount row");
    assert!(
        steady.len() > 1 && steady.first() == steady.last(),
        "one of twelve lights no block: {steady:?}"
    );
    rig.app
        .world_mut()
        .resource_mut::<DraftMeterFrames>()
        .0
        .clear();

    choose_target(&mut rig, "Waystation Storage");
    settle(&mut rig.app);
    choose_target(&mut rig, "Waystation Market");
    settle(&mut rig.app);
    click_named(&mut rig, INVENTORY_DRAFT_CONFIRM);
    settle(&mut rig.app);
    assert_eq!(plates(rig.app.world(), player), 11, "the Sell went through");

    let frames = &rig.app.world().resource::<DraftMeterFrames>().0;
    assert!(!frames.is_empty());
    for (index, frame) in frames.iter().enumerate() {
        let lit = frame
            .iter()
            .zip(&steady)
            .filter(|(shown, unlit)| shown != unlit)
            .count();
        assert_eq!(
            (frame.len(), lit),
            (steady.len(), 0),
            "frame {index} of {} lights {lit} of {} blocks",
            frames.len(),
            frame.len()
        );
    }
}

/// The hold summary's category table: per category in filter order, the
/// stacks, their mass and their value at the reference bid; a category with
/// no stack reads zeros.
#[test]
fn the_hold_tally_sums_each_category_in_filter_order() {
    use ItemCategoryType::{Ammo, Contraband, Food, Material, Parts, Raw, Repair, Research};

    let items = test_items();
    let hold = ShipInventory::new(
        &items,
        2_400_000,
        [
            (ItemDesignId::from(ItemRoleType::HullPlate), 12),
            (ItemDesignId::from(ItemRoleType::Rations), 5),
            (ItemDesignId::from(ItemRoleType::IronOre), 60),
            (ItemDesignId::from(ItemRoleType::CarbonOre), 20),
            (ItemDesignId::from(ItemRoleType::PdcRound), 400),
            (ItemDesignId::from("ResearchPack"), 2),
        ],
    );
    let tally = hold_tally(&items, hold.stacks());
    let rows: Vec<(ItemCategoryType, usize, u64, Option<u64>)> = tally
        .iter()
        .map(|row| (row.category, row.items, row.grams, row.value_cr))
        .collect();
    assert_eq!(
        rows,
        [
            (Raw, 2, 800_000, Some(60 * 12 + 20 * 6)),
            (Material, 0, 0, Some(0)),
            (Repair, 1, 120_000, Some(12 * 30)),
            (Parts, 0, 0, Some(0)),
            (Ammo, 1, 80_000, Some(400 * 7 / 100)),
            (Food, 1, 10_000, Some(5 * 6)),
            (Contraband, 0, 0, Some(0)),
            // A craft-only pack has mass and no price, not a price of 0.
            (Research, 1, 2_000, None),
        ]
    );
}

/// With no trader quoting it, the Price reads one lot at the reference bid
/// alone, a price of 0 as `0 cr`, and a craft-only item as no price at all.
#[test]
fn the_price_tells_a_craft_only_item_from_a_price_of_zero() {
    use crate::price::{price_fact, ItemPriceType};

    let items = test_items();
    let read = |design: &ItemDesign| {
        let fact = price_fact(design, &ItemPriceType::Reference)
            .expect("a view off an owned station shows Price");
        assert_eq!(fact.label, "Price");
        [fact.value, fact.unit, fact.note.text()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" ")
    };
    let rounds = items.design(&ItemDesignId::from(ItemRoleType::PdcRound));
    assert_eq!(read(rounds), "7 cr / 100");
    let mut plate = items
        .design(&ItemDesignId::from(ItemRoleType::HullPlate))
        .clone();
    assert_eq!(read(&plate), "30 cr");
    plate.market = ItemMarketType::Traded {
        lot: 1,
        ask_cr: 40,
        bid_cr: 0,
    };
    assert_eq!(read(&plate), "0 cr");
    let pack = items.design(&ItemDesignId::from("ResearchPack"));
    assert_eq!(read(pack), "None (craft only)");
}

/// Decision 35: the view opens with nothing picked and the detail shows the
/// hold: the ship's name over the category table, with no Cargo tag, mass
/// row or Categories head. A pick lasts until its row leaves the shown rows,
/// here under a filter, and a click on the table area under the rows clears
/// it; either way the hold summary comes back.
#[test]
fn the_detail_shows_the_hold_until_a_pick_and_again_once_its_row_leaves() {
    let (mut rig, _player) = inventory_rig();
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    let summary = |world: &mut World| {
        let texts = detail_texts(world);
        texts.first().is_some_and(|text| text == "NOVA")
            && texts.iter().any(|text| text == "Category")
            && !texts.iter().any(|text| {
                // A tag and a block head draw their words in capitals.
                ["Cargo", "Categories"]
                    .iter()
                    .any(|word| text.eq_ignore_ascii_case(word))
                    || text == "Hull plate"
            })
    };
    let world = rig.app.world_mut();
    assert_eq!(world.resource::<InventoryRuntime>().selected, None);
    assert!(summary(world), "{:?}", detail_texts(world));

    pick(&mut rig, InventorySideType::Own, &plate);
    let world = rig.app.world_mut();
    assert!(detail_texts(world).contains(&"Hull plate".to_string()));
    assert!(!summary(world));

    click_named(&mut rig, &format!("{INVENTORY_FILTER_PREFIX}Food"));
    let world = rig.app.world_mut();
    assert_eq!(world.resource::<InventoryRuntime>().selected, None);
    assert!(summary(world), "{:?}", detail_texts(world));

    click_named(&mut rig, &format!("{INVENTORY_FILTER_PREFIX}All"));
    assert_eq!(
        rig.app.world().resource::<InventoryRuntime>().selected,
        None,
        "the pick does not come back with its row"
    );
    pick(&mut rig, InventorySideType::Own, &plate);
    let (scroll, size) = {
        let world = rig.app.world_mut();
        world
            .query::<(&SectionScroll, &ComputedNode, &UiGlobalTransform)>()
            .iter(world)
            .find(|(scroll, ..)| scroll.0 == TableSideType::Own)
            .map(|(_, node, xf)| (xf.translation, node.size()))
            .expect("Your ship's table is laid out")
    };
    click_at(&mut rig, scroll + Vec2::new(0.0, size.y / 2.0 - 4.0));
    let world = rig.app.world_mut();
    assert_eq!(world.resource::<InventoryRuntime>().selected, None);
    assert!(summary(world), "{:?}", detail_texts(world));
}

/// Narrow the pane's content to `width` logical px and settle the layout.
fn narrow(rig: &mut PanePointerRig, width: f32) {
    let root = rig.content_root;
    rig.app
        .world_mut()
        .get_mut::<Node>(root)
        .expect("the rig's content root is a node")
        .width = px(width);
    settle(&mut rig.app);
}

/// Whether the node marked `M` lays out.
fn laid_out<M: Component>(world: &mut World) -> bool {
    world
        .query_filtered::<&Node, With<M>>()
        .iter(world)
        .all(|node| node.display != Display::None)
}

/// The switch options that read Selected.
fn selected_lists(world: &mut World) -> Vec<String> {
    world
        .query_filtered::<&Name, With<nova_ui::prelude::Selected>>()
        .iter(world)
        .filter(|name| name.starts_with(INVENTORY_LIST_PREFIX))
        .map(|name| name.to_string())
        .collect()
}

/// In the one-part layout a row pick shows the detail alone, with no list
/// option Selected. A press on the same list's option shows the list again
/// with the pick and the draft kept.
#[test]
fn in_one_part_the_list_option_returns_from_the_detail_with_the_pick_and_draft_kept() {
    let (mut rig, player) = inventory_rig();
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    // A one-line description wider than the pane, as the base items have.
    let items = GameItems::new(test_items().iter().cloned().map(|mut design| {
        if design.id == plate {
            design.about = "Hull plate for tests. ".repeat(12);
        }
        design
    }));
    rig.app.insert_resource(items);
    dock_partner(rig.app.world_mut(), player, "Picket", 40);
    narrow(&mut rig, 380.0);
    let ship_option = format!("{INVENTORY_LIST_PREFIX}Ship");
    {
        let world = rig.app.world_mut();
        assert_eq!(
            world.resource::<InventoryRuntime>().layout,
            InventoryLayoutType::OneColumn
        );
        assert!(laid_out::<InventoryListsPanel>(world));
        assert!(!laid_out::<InventorySideColumn>(world));
        assert_eq!(selected_lists(world), [ship_option.clone()]);
    }

    pick(&mut rig, InventorySideType::Own, &plate);
    rig.app
        .world_mut()
        .resource_mut::<InventoryRuntime>()
        .draft
        .as_mut()
        .expect("a pick of an own row opens a draft")
        .quantity = 3;
    settle(&mut rig.app);
    {
        let world = rig.app.world_mut();
        assert!(!laid_out::<InventoryListsPanel>(world));
        assert!(laid_out::<InventorySideColumn>(world));
        assert!(laid_out::<InventorySwitchBar>(world), "the way back shows");
        assert!(selected_lists(world).is_empty());
        let side = world
            .query_filtered::<&ComputedNode, With<InventorySideColumn>>()
            .single(world)
            .expect("one side column");
        let side_w = side.size().x * side.inverse_scale_factor();
        assert!(side_w <= 380.0, "the detail fits the pane: {side_w}");
    }

    click_named(&mut rig, &ship_option);
    let world = rig.app.world_mut();
    assert!(laid_out::<InventoryListsPanel>(world));
    assert!(!laid_out::<InventorySideColumn>(world));
    assert_eq!(selected_lists(world), [ship_option]);
    let runtime = world.resource::<InventoryRuntime>();
    assert_eq!(
        runtime.selected,
        Some(InventoryPickType::Item(InventorySideType::Own, plate))
    );
    assert_eq!(runtime.draft.as_ref().map(|draft| draft.quantity), Some(3));
}

/// A run that hides Craft offers no Craft option and lays out no Craft
/// list, and a restored recipe pick is dropped on the first frame, so the
/// Craft panel never shows for it.
#[test]
fn a_run_without_craft_drops_a_restored_recipe_pick_and_offers_no_craft_list() {
    let recipe = RecipeDesignId::from("test/hull_plate");
    let (mut rig, _player) = inventory_rig_with(|app| {
        app.insert_resource(InterfaceFeatures::from_list(&[
            InterfaceFeatureType::Inventory,
        ]));
        app.insert_resource(GameRecipes::new([]));
        app.add_plugins(crate::craft::CraftViewPlugin);
    });
    {
        let mut runtime = rig.app.world_mut().resource_mut::<InventoryRuntime>();
        runtime.selected = Some(InventoryPickType::Recipe(recipe));
        runtime.list = InventoryListType::Craft;
    }
    narrow(&mut rig, 600.0);
    let world = rig.app.world_mut();
    let runtime = world.resource::<InventoryRuntime>();
    assert_eq!(runtime.selected, None);
    assert_eq!(runtime.list, InventoryListType::Ship);
    assert_eq!(runtime.layout, InventoryLayoutType::OneList);
    assert!(world
        .query::<&Name>()
        .iter(world)
        .all(|name| name.as_str() != format!("{INVENTORY_LIST_PREFIX}Craft")));
    assert!(world
        .query::<(&InventoryListColumn, &Node)>()
        .iter(world)
        .filter(|(column, _)| column.0 == InventoryListType::Craft)
        .all(|(_, node)| node.display == Display::None));
    assert!(!laid_out::<crate::craft::CraftCard>(world));
    assert!(laid_out::<InventoryItemDetail>(world));
}

/// The features of a run that shows the Inventory and Jobs panes, with no
/// Craft.
fn inventory_features() -> InterfaceFeatures {
    InterfaceFeatures::from_list(&[InterfaceFeatureType::Inventory, InterfaceFeatureType::Jobs])
}

/// The player view's Inventory block, read as the channel reads it.
fn observed(world: &mut World) -> InventoryPaneView {
    crate::observe::observe_pane(world)
        .expect("the interface is open on a shown pane")
        .inventory
        .expect("the Inventory pane has built its view")
}

/// The figures of `card` as the export writes them.
fn card_figures(card: &TooltipCard) -> Vec<(String, String, String, String)> {
    card.item
        .facts
        .iter()
        .map(|fact| {
            (
                fact.label.clone(),
                fact.value.clone(),
                fact.unit.clone(),
                fact.note.text(),
            )
        })
        .collect()
}

/// The figures of `facts` as a tuple list.
fn fact_figures(facts: &[FactView]) -> Vec<(String, String, String, String)> {
    facts
        .iter()
        .map(|fact| {
            (
                fact.label.clone(),
                fact.value.clone(),
                fact.unit.clone(),
                fact.note.clone(),
            )
        })
        .collect()
}

/// Assert each exported row is a drawn row of `side`'s table, with its
/// drawn name and count and its hover's figures.
fn assert_list_drawn(world: &mut World, side: TableSideType, list: &ItemListView) {
    let drawn = table_rows(world, side);
    assert_eq!(list.rows.len(), drawn.len(), "{side:?}: the drawn rows");
    for (row, texts) in list.rows.iter().zip(drawn) {
        assert!(
            texts.contains(&row.item),
            "{}: the name in {texts:?}",
            row.row
        );
        assert!(
            texts.contains(&row.count),
            "{}: the count in {texts:?}",
            row.row
        );
        let entity = named(world, &row.row);
        let card = world
            .get::<TooltipCard>(entity)
            .expect("an item row has a hover");
        assert_eq!(fact_figures(&row.facts), card_figures(card), "{}", row.row);
    }
}

/// The figure and the unit spans of the node named `name`, as drawn.
fn figure_of(world: &mut World, name: &str) -> (String, String) {
    let figure = named(world, name);
    let value = world.get::<Text>(figure).expect("a figure").0.clone();
    let unit: String = world
        .get::<Children>(figure)
        .into_iter()
        .flatten()
        .filter_map(|child| world.get::<TextSpan>(*child))
        .map(|span| span.0.clone())
        .collect();
    (value, unit.trim_start().to_string())
}

/// The player view's Inventory block is the pane's own last-built model:
/// docked at a station market with a Target row picked, both lists, the
/// Target select, the row hovers, the picked row and the Buy draft's verb
/// gate and Total cost are the ones drawn, a refusal included, and it
/// names no entity.
#[test]
fn the_inventory_export_reads_the_drawn_lists_and_buy_quote_docked_at_a_market() {
    use InventorySideType::Partner;

    let (mut rig, player) = inventory_rig();
    rig.app.insert_resource(inventory_features());
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    let station = dock_station(&mut rig, player, 100_000);
    rig.app.world_mut().entity_mut(station).insert(hold(30));
    settle(&mut rig.app);
    pick(&mut rig, Partner, &plate);

    let world = rig.app.world_mut();
    let view = observed(world);
    assert_list_drawn(world, TableSideType::Own, &view.ship);
    let target = view.target.as_ref().expect("docked, the Target lists");
    assert_list_drawn(world, TableSideType::Partner, target);
    let source = target.source.as_ref().expect("the Target has its select");
    assert_eq!(source.select, INVENTORY_TARGET);
    let labels: Vec<String> = source
        .options
        .iter()
        .map(|option| option.label.clone())
        .collect();
    assert_eq!(labels, target_options(world));
    assert_eq!(
        target.rows.iter().filter(|row| row.picked).count(),
        1,
        "the picked Target row"
    );
    let detail = view.detail.item.as_ref().expect("a row is picked");
    let action = detail.action.as_ref().expect("a market row offers Buy");
    let (word, gate) = verb(world).expect("the detail draws its verb");
    assert_eq!(
        (action.verb.verb, action.verb.state),
        (word.as_str(), VerbStateType::Ready)
    );
    assert_eq!(gate, VerbGate::Ready);
    assert_eq!(action.verb.button.as_deref(), Some(INVENTORY_DRAFT_CONFIRM));
    let price = action.price.as_ref().expect("a trade prices its move");
    assert_eq!(price.label, "Total cost");
    assert_eq!(
        (price.value.clone(), price.unit.clone()),
        figure_of(world, INVENTORY_DRAFT_PRICE)
    );
    named(world, &action.field);
    named(world, &action.max);

    let text = format!("{view:?}");
    for entity in [player, station] {
        assert!(!text.contains(&format!("{entity:?}")), "no entity: {text}");
    }

    world.entity_mut(player).insert(ShipCredits(0));
    settle(&mut rig.app);
    let world = rig.app.world_mut();
    let view = observed(world);
    let action = view.detail.item.and_then(|item| item.action).expect("Buy");
    assert_eq!(verb(world).map(|(_, gate)| gate), Some(VerbGate::Disabled));
    assert_eq!(action.verb.state, VerbStateType::Disabled);
    let price = action.price.expect("a trade prices its move");
    assert!(price.danger);
    assert_eq!(price.unit, "cr, balance 0");
    assert_eq!(
        (price.value, price.unit),
        figure_of(world, INVENTORY_DRAFT_PRICE)
    );
}

/// Undocked, the Inventory block lists no Target, no loot and the hold
/// summary, as the pane reads `No target.`.
#[test]
fn the_inventory_export_lists_no_target_undocked() {
    let (mut rig, _) = inventory_rig();
    rig.app.insert_resource(inventory_features());
    settle(&mut rig.app);

    let world = rig.app.world_mut();
    let view = observed(world);
    assert_eq!(view.target, None);
    assert!(view.loot.is_empty());
    assert!(target_head(world).contains(&"No target.".to_string()));
    assert_list_drawn(world, TableSideType::Own, &view.ship);
    let hold = view.detail.hold.expect("nothing picked: the hold summary");
    assert_eq!(hold.name, "NOVA");
    assert!(view.detail.item.is_none() && view.detail.recipe.is_none());
    assert!(view.craft.is_none(), "the run hides Craft");
}

/// The pane block is `null` while the interface is shut, while a pane the
/// run hides is up, and carries no Inventory block while another pane is.
#[test]
fn the_pane_export_is_null_unless_its_pane_is_open_and_shown() {
    let (mut rig, _) = inventory_rig();
    rig.app.insert_resource(inventory_features());
    settle(&mut rig.app);
    let world = rig.app.world_mut();
    assert!(crate::observe::observe_pane(world).is_some());

    world.insert_resource(InterfacePaneType::Jobs);
    let view = crate::observe::observe_pane(world).expect("Jobs is shown");
    assert_eq!(view.shown, "Jobs");
    assert_eq!(view.inventory, None, "no Inventory while Jobs is up");

    world.insert_resource(InterfacePaneType::Inventory);
    world.insert_resource(InterfaceFeatures::from_list(&[InterfaceFeatureType::Jobs]));
    assert_eq!(crate::observe::observe_pane(world), None, "a hidden pane");

    world.insert_resource(inventory_features());
    world
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Unpaused);
    settle(&mut rig.app);
    assert_eq!(
        crate::observe::observe_pane(rig.app.world_mut()),
        None,
        "the interface is shut"
    );
}

/// A trade run at once makes the change the pane's Confirm makes; a buy
/// past the player's credits names its balance and moves no item and no
/// credit; undocked, a trade refuses as not docked.
#[test]
fn a_trade_run_at_once_writes_what_confirm_writes_and_a_refusal_moves_nothing() {
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    let trade_app = || {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.insert_resource(test_items());
        app.init_resource::<InventoryRuntime>();
        app.add_message::<InventoryActionCommand>();
        app.add_systems(Update, apply_inventory_action_commands);
        let player = spawn_player(app.world_mut(), 12);
        let partner = dock_partner(app.world_mut(), player, "Trader", 8);
        app.world_mut().entity_mut(player).insert(ShipCredits(100));
        app.world_mut()
            .entity_mut(partner)
            .insert(ShipCredits(1_000));
        (app, player, partner)
    };
    let state = |app: &App, player, partner| {
        let credits = |ship| app.world().get::<ShipCredits>(ship).unwrap().0;
        (
            plates(app.world(), player),
            credits(player),
            plates(app.world(), partner),
            credits(partner),
        )
    };

    let (mut pane, pane_player, pane_partner) = trade_app();
    pane.world_mut().write_message(InventoryActionCommand {
        action: InventoryActionType::Buy,
        item: plate.clone(),
        quantity: 2,
    });
    pane.update();

    let (mut app, player, partner) = trade_app();
    // A hull plate asks 40 cr.
    assert_eq!(
        run_trade(app.world_mut(), ItemTradeType::Buy, &plate, 2),
        Ok(TradeDone {
            count: 2,
            price_cr: 80,
        })
    );
    assert_eq!(
        state(&app, player, partner),
        state(&pane, pane_player, pane_partner)
    );
    assert_eq!(state(&app, player, partner), (14, 20, 6, 1_080));

    assert_eq!(
        run_trade(app.world_mut(), ItemTradeType::Buy, &plate, 1),
        Err(TradeRefusalType::Trade(ItemTradeRefusalType::NoCredits {
            credits: 20
        }))
    );
    assert_eq!(state(&app, player, partner), (14, 20, 6, 1_080));

    app.world_mut().entity_mut(player).remove::<DockedShip>();
    assert_eq!(
        run_trade(app.world_mut(), ItemTradeType::Sell, &plate, 1),
        Err(TradeRefusalType::NotDocked)
    );
    assert_eq!(state(&app, player, partner), (14, 20, 6, 1_080));
}

/// The market read lists both holds at the prices a trade deals at, and a
/// trade names its item by the seller's list, in any case: an item the
/// seller does not list refuses, in words.
#[test]
fn the_market_lists_both_holds_at_the_trade_prices_and_a_trade_names_listed_goods() {
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default()));
    app.insert_resource(test_items());
    let player = spawn_player(app.world_mut(), 12);
    let partner = dock_partner(app.world_mut(), player, "Trader", 8);
    app.world_mut().entity_mut(player).insert(ShipCredits(100));
    app.world_mut()
        .entity_mut(partner)
        .insert(ShipCredits(1_000));

    let market = market_view(app.world_mut()).expect("docked at a trader");
    assert_eq!(
        (market.trader.as_str(), market.trader_cr, market.own_cr),
        ("Trader", 1_000, 100)
    );
    let [row] = market.rows.as_slice() else {
        panic!("one item on either side: {:?}", market.rows);
    };
    assert_eq!(
        (
            row.item.as_str(),
            row.trader_count,
            row.own_count,
            row.ask_cr,
            row.bid_cr
        ),
        ("Hull plate", 8, 12, Some(40), Some(30))
    );

    assert_eq!(
        listed_goods(app.world_mut(), ItemTradeType::Buy, "hull PLATE"),
        Ok(plate)
    );
    let missing = listed_goods(app.world_mut(), ItemTradeType::Sell, "Iron ore")
        .expect_err("the hold holds no ore");
    assert_eq!(missing, TradeRefusalType::NotListed);
    assert_eq!(
        trade_refusal_reason(ItemTradeType::Sell, &missing),
        "Your hold has no item of that name"
    );

    app.world_mut().entity_mut(player).remove::<DockedShip>();
    assert_eq!(
        market_view(app.world_mut()),
        Err(TradeRefusalType::NotDocked)
    );
}
