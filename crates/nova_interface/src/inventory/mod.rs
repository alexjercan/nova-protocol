//! The TAB interface's Inventory pane: what the player ship carries, what
//! a partner source holds, and the moves between them; the Craft view sits
//! behind the same pane (`crate::craft`).
//!
//! The Items view splits into the table panel and the detail panel. The
//! table panel's head holds the Items and Craft switch and the category
//! filter; a filter changes the rows, never the columns. Under it stand two
//! tables: Your ship (Item, Have, Weight, Value at the reference bid) with
//! its hold meter, and the Target (Item, Stock, Price, vs Ref). The Target
//! table's head holds one select that picks the other side
//! ([`verbs::partner_sources`]): the docked partner's hold (Market while it
//! trades), its Storage, each own ship hold docked beside the player, and
//! each station the player owns and is not docked at, read live or frozen
//! ([`OwnedStocks`]). A station read away is read only. At a wreck the
//! player may loot, the head also holds Take credits and Take all.
//!
//! With nothing picked, the detail panel shows the player ship's hold: the
//! ship, Hold, Items and Value, the hold bar, then one row per filter
//! category with its items, weight and value.
//!
//! Under the detail panel, in the same column, stands the Craft view's In
//! progress panel with its Cancel verbs (`crate::craft`), only while the
//! craft queue holds a step. The detail and the queue scroll apart.
//!
//! Every item verb is in the detail panel. A row of your ship shows the verb that
//! moves it to the Target; a row of the Target shows the verb that brings it
//! aboard. The rule is by ownership (`verbs`): a partner the player does not
//! own trades, Sell and Buy; everything else, an owned station, an own ship,
//! any Storage and a wreck, moves stock by Give and Take. The move section
//! heads with the verb, the Target and the balance the move acts against
//! (the buyer's credits, or the room it fills). Under it: one amount row
//! (field, "/ stock", meter, Max, the verb), the price a trade moves and
//! Weight. Use for a consumable of your ship sits in the detail's verbs
//! (`use_item`). The verb writes an [`InventoryActionCommand`];
//! [`apply_inventory_action_commands`] moves the items, and for a trade the
//! credits, by the
//! [`plan_item_transfer`](nova_gameplay::prelude::plan_item_transfer),
//! [`plan_item_trade`](nova_gameplay::prelude::plan_item_trade),
//! [`plan_item_storage`](nova_gameplay::prelude::plan_item_storage) or
//! [`plan_item_jettison`](nova_gameplay::prelude::plan_item_jettison) rule, or
//! refuses with no change. Undocked with a live cargo intake, a row of your
//! ship offers Jettison.
//!
//! The pane writes no result or refusal line. A move shows in the rows and
//! the balances. The verb is disabled while the move would be refused, and
//! the figure that blocks it turns to the danger tone: the "/ stock" of the
//! amount row, the Weight past the target's room, or the price a buyer
//! cannot pay.
//!
//! A double click on a row picks it and moves the whole stack by its verb,
//! or one unit with Shift held; it writes the same command the verb does.
//! Jettison has no double click. `viewer_next` and `viewer_prev` step the
//! pick through the shown rows, your ship's first.
//!
//! Docked with a wreck the player may loot, Take all writes a
//! [`TakeAllCommand`]: [`apply_take_all_commands`] takes as much of every
//! stack as the hold has room for, then as much of a dead station's
//! storage, then the credits. Over the tables, the strip block strips the
//! whole hull (see the `strip` module).
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `verbs` | The verb rule by ownership and the Target select's order. |
//! | `items` | The Items view: head, tables, detail panel and their sync. |
//! | `act` | The resolver and the handlers that apply a move. |
//! | `strip` | The strip block, the strip action handler and the strip timer. |
//! | `use_item` | The detail's Use verb for a consumable item. |

mod act;
mod items;
mod strip;
mod use_item;
mod verbs;

#[cfg(test)]
mod tests;

use bevy::prelude::*;
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::{
    GameItems, ItemCategoryType, ItemDesignId, ItemStorageType, ItemTradeType, ItemTransferType,
};
use nova_ship::prelude::ConsumableUseRequest;
use nova_ui::{
    input_mode::prelude::{in_input_mode, InputMode},
    prelude::TableSort,
    widget::DoubleClick,
};

pub(crate) use self::{act::*, items::*, strip::*, use_item::*, verbs::*};
pub use self::{
    items::{
        INVENTORY_DETAIL, INVENTORY_DRAFT_CONFIRM, INVENTORY_DRAFT_PRICE, INVENTORY_FILTER_PREFIX,
        INVENTORY_PANE, INVENTORY_TAKE_ALL, INVENTORY_TAKE_CREDITS, INVENTORY_TARGET,
        INVENTORY_TOTAL_WEIGHT, INVENTORY_VIEW_PREFIX,
    },
    strip::{
        HullStripCommand, INVENTORY_STRIP_BLOCK, INVENTORY_STRIP_BUTTON, INVENTORY_STRIP_PROGRESS,
    },
    use_item::INVENTORY_USE_BUTTON,
};

/// Glob-import surface: `use nova_interface::inventory::prelude::*`.
pub mod prelude {
    pub use super::{
        items::{
            category_color, INVENTORY_DETAIL, INVENTORY_DRAFT_CONFIRM, INVENTORY_DRAFT_PRICE,
            INVENTORY_FILTER_PREFIX, INVENTORY_PANE, INVENTORY_TAKE_ALL, INVENTORY_TAKE_CREDITS,
            INVENTORY_TARGET, INVENTORY_TOTAL_WEIGHT, INVENTORY_VIEW_PREFIX,
        },
        strip::{
            HullStripCommand, INVENTORY_STRIP_BLOCK, INVENTORY_STRIP_BUTTON,
            INVENTORY_STRIP_PROGRESS,
        },
        use_item::INVENTORY_USE_BUTTON,
        InventoryRuntime,
    };
}

/// Drives the Inventory pane's columns and inspector.
pub(crate) struct InventoryPanePlugin;

impl Plugin for InventoryPanePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<InventoryRuntime>();
        app.add_message::<InventoryActionCommand>();
        app.add_message::<CreditTakeCommand>();
        app.add_message::<TakeAllCommand>();
        app.add_message::<HullStripCommand>();
        // Owned by `nova_ship`; registered here as well so the pane stands
        // alone. A second registration is a no-op.
        app.add_message::<ConsumableUseRequest>();
        // Every pane system reads the item catalog, which lands only at the mod
        // merge and never on a refused base game; the set runs from boot.
        app.configure_sets(
            Update,
            InventoryPaneSystems.run_if(resource_exists::<GameItems>),
        );
        app.init_resource::<OwnedStocks>();
        app.add_systems(
            Update,
            (
                inventory_keys.run_if(in_input_mode(InputMode::Normal)),
                apply_inventory_action_commands,
                apply_credit_take_commands,
                apply_take_all_commands,
                apply_hull_strip_commands,
                // Runs with the pane shut too: a strip goes on in flight.
                advance_hull_strip,
                read_owned_stocks,
                update_inventory_view,
                sync_inventory_draft,
                update_inventory_use_button,
                scroll_inventory_pane,
                update_strip_block,
                crate::ships::close_pane_popups(crate::pane::InterfacePaneType::Inventory),
            )
                .chain()
                .in_set(InventoryPaneSystems),
        );
    }
}

/// System set for the Inventory pane's per-frame work.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct InventoryPaneSystems;

/// Which table a row belongs to, and for the partner table which source.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum InventorySideType {
    /// The player ship.
    Own,
    /// The hold of the ship or station the player ship is docked with.
    Partner,
    /// The storage of the living station the player ship is docked with.
    Storage,
    /// The hold of one of the player's own ships docked beside the player
    /// (see `InventoryShips::own_holds`).
    Hold(Entity),
    /// A station the player owns and is not docked at, read only.
    Station(GeneratedBodyId),
}

/// Where a Store puts items and a Withdraw takes them from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum InventoryStoreType {
    /// The docked station's [`StationStorage`](nova_gameplay::prelude::StationStorage).
    Station,
    /// The hold of one of the player's own ships.
    Ship(Entity),
}

/// What the Inventory pane shows: the category filter, the partner source,
/// the picked row and the open draft.
///
/// Kept while the interface is closed, like the pane itself. A pick that no
/// longer names a shown row, a source no longer listed, and a draft the pick
/// no longer offers, are cleared by [`update_inventory_view`].
#[derive(Resource, Clone, PartialEq, Debug)]
pub struct InventoryRuntime {
    /// The one category the rows show; `None` shows every category.
    pub(crate) filter: Option<ItemCategoryType>,
    /// The partner table's source; `None`, or a source no longer listed,
    /// takes the first. A verb on a row of the player's ship moves to it.
    pub(crate) source: Option<InventorySideType>,
    /// The row the detail panel shows; `None` shows the hold summary. The
    /// view opens with nothing picked and never picks a row by itself.
    pub(crate) selected: Option<(InventorySideType, ItemDesignId)>,
    /// The move the picked row offers, with its amount.
    pub(crate) draft: Option<InventoryDraft>,
    /// The sort of Your ship's table.
    pub(crate) own_sort: Option<TableSort>,
    /// The sort of the partner table.
    pub(crate) partner_sort: Option<TableSort>,
    /// The row the last click landed on, for a double click.
    pub(crate) click: DoubleClick<(InventorySideType, ItemDesignId)>,
    /// The parts last built.
    pub(crate) view: ItemsView,
}

impl Default for InventoryRuntime {
    fn default() -> Self {
        Self {
            filter: None,
            source: None,
            selected: None,
            draft: None,
            own_sort: Some(TableSort::ascending(0)),
            partner_sort: Some(TableSort::ascending(0)),
            click: DoubleClick::default(),
            view: ItemsView::default(),
        }
    }
}

impl InventoryRuntime {
    /// Show the stock of the station the player owns, `station`, in the
    /// partner table: its hold while docked there, else read only.
    pub fn show_station(&mut self, station: GeneratedBodyId) {
        self.source = Some(InventorySideType::Station(station));
    }
}

/// What an Inventory pane form does with its items.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum InventoryActionType {
    /// Move items from the docked partner to the player ship.
    Take,
    /// Move items from the player ship to the docked partner.
    Give,
    /// Move items from the trading partner to the player ship, paying its ask.
    Buy,
    /// Move items from the player ship to the trading partner, paid its bid.
    Sell,
    /// Queue items from the player ship as canisters on its cargo intake.
    Jettison,
    /// Move items from the player ship into the station's storage or an own
    /// ship's hold.
    Store(InventoryStoreType),
    /// Move items from the station's storage or an own ship's hold to the
    /// player ship.
    Withdraw(InventoryStoreType),
}

impl InventoryActionType {
    /// The transfer this action is, or `None` for any other action.
    pub(crate) fn transfer(self) -> Option<ItemTransferType> {
        match self {
            Self::Take => Some(ItemTransferType::Take),
            Self::Give => Some(ItemTransferType::Give),
            Self::Buy | Self::Sell | Self::Jettison | Self::Store(_) | Self::Withdraw(_) => None,
        }
    }

    /// The trade this action is, or `None` for any other action.
    pub(crate) fn trade(self) -> Option<ItemTradeType> {
        match self {
            Self::Buy => Some(ItemTradeType::Buy),
            Self::Sell => Some(ItemTradeType::Sell),
            Self::Take | Self::Give | Self::Jettison | Self::Store(_) | Self::Withdraw(_) => None,
        }
    }

    /// The storage move this action is and where, or `None` for any other
    /// action.
    pub(crate) fn storage(self) -> Option<(ItemStorageType, InventoryStoreType)> {
        match self {
            Self::Store(target) => Some((ItemStorageType::Store, target)),
            Self::Withdraw(target) => Some((ItemStorageType::Withdraw, target)),
            Self::Take | Self::Give | Self::Buy | Self::Sell | Self::Jettison => None,
        }
    }
}

/// An action waiting for its quantity to be confirmed.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct InventoryDraft {
    /// What the draft or command does with its items.
    pub(crate) action: InventoryActionType,
    /// The item to move.
    pub(crate) item: ItemDesignId,
    /// The quantity the amount row sets, from one to the source stock when
    /// it was set. The stock can fall under it afterwards.
    pub(crate) quantity: u32,
}

/// A confirmed action on the player ship's inventory, written by the
/// detail's verb and a double click, and applied by [`apply_inventory_action_commands`].
#[derive(Message, Clone, PartialEq, Eq, Debug)]
pub(crate) struct InventoryActionCommand {
    /// What the draft or command does with its items.
    pub(crate) action: InventoryActionType,
    /// The item to move.
    pub(crate) item: ItemDesignId,
    /// The quantity.
    pub(crate) quantity: u32,
}

/// Take the docked partner's whole credit balance, written only by the
/// partner table's Take credits verb and applied by
/// [`apply_credit_take_commands`]. No item and no quantity: the balance moves
/// whole on one click, unlike an item Take or Give.
#[derive(Message, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CreditTakeCommand;

/// Take everything the docked lootable partner holds, written only by the
/// partner table's Take all verb and applied by
/// [`apply_take_all_commands`]: as much of each stack as fits, of the hold
/// then of a dead station's storage, then the credits.
#[derive(Message, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TakeAllCommand;
