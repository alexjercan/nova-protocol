//! The TAB interface's Inventory pane: what the player ship carries, what
//! a partner source holds, the recipes that run here, and the moves and
//! crafts between them. The Craft list and the Craft panel come from
//! `crate::craft`.
//!
//! The pane splits into the lists panel and the detail column. The lists
//! panel's head holds the category filter, one for all three lists; a
//! filter changes the rows only. Under it stand three equal lists: Your ship
//! with its hold meter, the Target with the shown source's hold meter, and
//! Craft (`crate::craft`). A row is dense: icon, name and
//! `xN`; its figures are in its hover. The Target's head holds one select
//! that picks the other side ([`verbs::partner_sources`]): the docked
//! partner's hold (Market while it trades), its Storage, each own ship hold
//! docked beside the player, and each station the player owns and is not
//! docked at, read live or frozen ([`OwnedStocks`]). A station read away is
//! read only. The Target head shows the shown source's balance where it has
//! one. At a wreck the player may loot, with the docked partner shown, Take
//! all stands beside the strip block's Cargo meter and Take credits beside
//! the wreck's balance, or both in a full-width row over the lists where the
//! block is hidden. With no source the Target list reads `No target.` only. The
//! three heads share one row and the three tables the row under it, so the
//! tables start level however a head wraps.
//!
//! The detail column shows the picked row's detail, or the Craft panel for
//! a recipe; with nothing picked, the player ship's hold: the ship's name
//! and hull class, then one row per filter category with its items, weight
//! and value. At its foot stands the one In progress panel
//! with its Cancel verbs (`crate::craft`), only while the craft queue holds
//! a step. The detail and the queue scroll apart.
//!
//! The pane fits its width (`layout`): every list beside the detail column
//! while each list keeps its minimum, else one list beside it, else one part
//! at a time. Below the full fit a Ship / Target / Craft switch picks the
//! list. In the one-part layout a row pick shows the detail and the switch
//! shows a list again, with the pick and the draft kept.
//!
//! Every item verb is in the detail panel. A row of your ship shows the verb that
//! moves it to the Target; a row of the Target shows the verb that brings it
//! aboard. The rule is by ownership (`verbs`): a partner the player does not
//! own trades, Sell and Buy; everything else, an owned station, an own ship,
//! any Storage and a wreck, moves stock by Give and Take. The item detail
//! is two boxes, each its own panel: the item's head (icon, name, holder,
//! category tag, Weight each, Ref price, description), then, while the row
//! offers a verb, the action box. The action box heads with the verb alone. Under it: one amount row (field, "/ stock", meter,
//! Max, the verb), the price a trade moves and Weight; then Use for a
//! consumable of your ship (`use_item`). The verb writes an [`InventoryActionCommand`];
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
//! amount row, the Weight past the target's room with the room beside it,
//! or the price a buyer cannot pay with the buyer's balance beside it.
//!
//! A click on an item row picks it. A double click also moves one of its
//! item by the verb the pick offers (Buy, Sell, Give or Take), and a
//! Shift+click the most that verb's check passes; each moves only while the
//! verb would, as the verb's command. A row with no verb (a station read
//! away) or with Jettison moves nothing on a click. The pick is one for the
//! pane: an item row of either item list or a recipe row of the Craft list
//! (`InventoryPickType`). Each list sorts by name only, either way.
//! `viewer_next` and `viewer_prev` step the pick through the shown item
//! rows, your ship's first.
//!
//! Docked with a wreck the player may loot, Take all writes a
//! [`TakeAllCommand`]: [`apply_take_all_commands`] takes as much of every
//! stack as the hold has room for, then as much of a dead station's
//! storage, then the credits. Over the lists, the strip block strips the
//! whole hull; while one list shows, it stands over the Target list only
//! (see the `strip` module).
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `verbs` | The verb rule by ownership and the Target select's order. |
//! | `items` | The body, the head, the item lists, the detail and their sync. |
//! | `layout` | The fit to the width and the Ship / Target / Craft switch. |
//! | `act` | The resolver and the handlers that apply a move. |
//! | `strip` | The strip block, the strip action handler and the strip timer. |
//! | `use_item` | The detail's Use verb for a consumable item. |

mod act;
mod items;
mod layout;
mod strip;
mod use_item;
mod verbs;

use bevy::prelude::*;
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::{
    GameItems, ItemCategoryType, ItemDesignId, ItemStorageType, ItemTradeType, ItemTransferType,
    RecipeDesignId,
};
use nova_ship::prelude::ConsumableUseRequest;
use nova_ui::{
    input_mode::prelude::{in_input_mode, InputMode},
    widget::DoubleClick,
};

pub(crate) use self::{act::*, items::*, layout::*, strip::*, use_item::*, verbs::*};
pub use self::{
    items::{
        INVENTORY_DETAIL, INVENTORY_DRAFT_CONFIRM, INVENTORY_DRAFT_PRICE, INVENTORY_FILTER_PREFIX,
        INVENTORY_PANE, INVENTORY_TAKE_ALL, INVENTORY_TAKE_CREDITS, INVENTORY_TARGET,
        INVENTORY_TOTAL_WEIGHT,
    },
    layout::INVENTORY_LIST_PREFIX,
    strip::{
        HullStripCommand, INVENTORY_REFURBISH_BUTTON, INVENTORY_REFURBISH_PROGRESS,
        INVENTORY_STRIP_BLOCK, INVENTORY_STRIP_BUTTON, INVENTORY_STRIP_PROGRESS,
    },
    use_item::INVENTORY_USE_BUTTON,
};

/// Glob-import surface: `use nova_interface::inventory::prelude::*`.
pub mod prelude {
    pub use super::{
        act::{
            listed_goods, market_view, run_trade, trade_refusal_reason, MarketRowView, MarketView,
            TradeDone, TradeRefusalType,
        },
        items::{
            INVENTORY_DETAIL, INVENTORY_DRAFT_CONFIRM, INVENTORY_DRAFT_PRICE,
            INVENTORY_FILTER_PREFIX, INVENTORY_PANE, INVENTORY_TAKE_ALL, INVENTORY_TAKE_CREDITS,
            INVENTORY_TARGET, INVENTORY_TOTAL_WEIGHT,
        },
        layout::INVENTORY_LIST_PREFIX,
        strip::{
            HullStripCommand, INVENTORY_REFURBISH_BUTTON, INVENTORY_REFURBISH_PROGRESS,
            INVENTORY_STRIP_BLOCK, INVENTORY_STRIP_BUTTON, INVENTORY_STRIP_PROGRESS,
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
        app.init_resource::<RefurbishmentRead>();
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
                update_inventory_view.run_if(crate::pane::no_button_held),
                fit_inventory_pane,
                sync_inventory_draft,
                read_use_gate.pipe(update_inventory_use_button),
                scroll_inventory_pane,
                show_new_pick_from_top,
                (update_strip_block, show_strip_work).chain(),
                read_refurbishment,
                update_refurbishment,
                place_loot_row,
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

/// The one row of the three lists the detail shows.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) enum InventoryPickType {
    /// An item row of Your ship or of the Target.
    Item(InventorySideType, ItemDesignId),
    /// A recipe row of Craft.
    Recipe(RecipeDesignId),
}

/// What the Inventory pane shows: the category filter of every list, the
/// partner source, the pick, the open draft and each list's name sort.
///
/// Kept while the interface is closed, like the pane itself. An item pick
/// that no longer names a shown row, a source no longer listed, and a draft
/// the pick no longer offers, are cleared by [`update_inventory_view`]; a
/// recipe pick no longer listed, or any recipe pick in a run that hides
/// Craft, is cleared by `crate::craft`.
#[derive(Resource, Clone, PartialEq, Debug, Default)]
pub struct InventoryRuntime {
    /// The one category every list shows; `None` shows every category.
    pub(crate) filter: Option<ItemCategoryType>,
    /// The partner table's source; `None`, or a source no longer listed,
    /// takes the first. A verb on a row of the player's ship moves to it.
    pub(crate) source: Option<InventorySideType>,
    /// The row the detail shows; `None` shows the hold summary. The pane
    /// opens with nothing picked and never picks a row by itself.
    pub(crate) selected: Option<InventoryPickType>,
    /// The move the picked item row offers, with its amount.
    pub(crate) draft: Option<InventoryDraft>,
    /// Your ship's rows run from Z to A.
    pub(crate) own_descending: bool,
    /// The partner's rows run from Z to A.
    pub(crate) partner_descending: bool,
    /// The list the switch shows while one list fits; a row pick moves it
    /// to the pick's list.
    pub(crate) list: InventoryListType,
    /// While one part fits: the detail shows in place of the list. A row
    /// pick sets it; the switch clears it.
    pub(crate) detail_shown: bool,
    /// How the pane fits its last measured width.
    pub(crate) layout: InventoryLayoutType,
    /// The item row the last click landed on, for a double click.
    pub(crate) click: DoubleClick<(InventorySideType, ItemDesignId)>,
    /// The parts last built.
    pub(crate) view: ItemsView,
}

impl InventoryRuntime {
    /// Show the stock of the station the player owns, `station`, in the
    /// partner table: its hold while docked there, else read only.
    pub fn show_station(&mut self, station: GeneratedBodyId) {
        self.source = Some(InventorySideType::Station(station));
    }

    /// Pick `pick`'s row: the switch moves to its list and, while one part
    /// fits, the detail shows.
    pub(crate) fn pick(&mut self, pick: InventoryPickType) {
        self.list = InventoryListType::of(&pick);
        self.detail_shown = true;
        self.selected = Some(pick);
    }

    /// The picked recipe, while the pick is a Craft row.
    pub fn picked_recipe(&self) -> Option<&RecipeDesignId> {
        match &self.selected {
            Some(InventoryPickType::Recipe(recipe)) => Some(recipe),
            Some(InventoryPickType::Item(..)) | None => None,
        }
    }

    /// The picked item row and its side, while the pick is one.
    pub(crate) fn picked_item(&self) -> Option<(&InventorySideType, &ItemDesignId)> {
        match &self.selected {
            Some(InventoryPickType::Item(side, item)) => Some((side, item)),
            Some(InventoryPickType::Recipe(_)) | None => None,
        }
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
/// detail's verb and applied by [`apply_inventory_action_commands`].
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
/// loot row's Take credits verb and applied by
/// [`apply_credit_take_commands`]. No item and no quantity: the balance moves
/// whole on one click, unlike an item Take or Give.
#[derive(Message, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct CreditTakeCommand;

/// Take everything the docked lootable partner holds, written only by the
/// loot row's Take all verb and applied by
/// [`apply_take_all_commands`]: as much of each stack as fits, of the hold
/// then of a dead station's storage, then the credits.
#[derive(Message, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct TakeAllCommand;
