//! The Inventory pane's verb rule: which places the Target select lists,
//! what a row of each offers, and the word a verb reads. Pure, so the rule
//! is tested without a world.
//!
//! The rule is by ownership, with two verb pairs. A market the player does
//! not own trades: Sell and Buy. Everything else moves by Give and Take: a
//! station or an own ship the player owns, a wreck the player may loot, and
//! a station's Storage, which holds only the player's items. A station the
//! player owns and is not docked at reads only: its rows offer nothing.
//!
//! Touch this module when changing what a row offers or how a verb reads.

use bevy::prelude::*;

use super::{InventoryActionType, InventorySideType, InventoryStoreType};

/// What the docked partner lets the player ship do, read once per pass.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct PartnerTerms {
    /// It is neutralized or lootable: Take from it. A derelict station is.
    pub(crate) lootable: bool,
    /// It trades: Buy from it and Sell to it. A ship trades unless it is
    /// lootable or one of the player's own; a station trades only while it is
    /// living and is not the player's.
    pub(crate) trades: bool,
    /// It is a living station.
    pub(crate) stores: bool,
    /// The player owns it: a station the player bought, or an own ship.
    /// Its stock moves by Give and Take.
    pub(crate) owned: bool,
    /// It is one of the player's own ships: the partner table lists it as a
    /// hold source, not as the partner.
    pub(crate) own: bool,
    /// The own ship holds docked beside the player, from
    /// [`InventoryShips::own_holds`](super::InventoryShips::own_holds).
    pub(crate) holds: Vec<Entity>,
}

/// The places the Target select lists, in its order: the docked partner's
/// hold (not an own ship's, which is a hold place), its Storage, each own
/// ship hold docked beside the player, then each station the player owns
/// and is not docked at, by `remote`.
pub(crate) fn partner_sources(
    terms: Option<&PartnerTerms>,
    remote: impl IntoIterator<Item = InventorySideType>,
) -> Vec<InventorySideType> {
    let mut sources = Vec::new();
    if let Some(terms) = terms {
        if !terms.own {
            sources.push(InventorySideType::Partner);
        }
        if terms.stores {
            sources.push(InventorySideType::Storage);
        }
        sources.extend(
            terms
                .holds
                .iter()
                .map(|ship| InventorySideType::Hold(*ship)),
        );
    }
    sources.extend(remote);
    sources
}

/// The action a row offers. A row of the player's ship moves its stack to
/// `source`: Sell to a partner that trades, Give to a partner the player
/// owns or may loot (or any other partner that takes it), Store into a
/// Storage or an own ship hold; undocked (`terms` is `None`) with a live
/// cargo intake, Jettison. A row of the source moves its stack to the
/// player: Buy from a trader, Take from a partner the player owns or may
/// loot, Withdraw from a Storage or an own ship hold. A station the player
/// owns and is not docked at reads only: neither its rows nor a row of the
/// player's ship toward it offer anything.
pub(crate) fn offered_action(
    side: &InventorySideType,
    source: Option<&InventorySideType>,
    terms: Option<&PartnerTerms>,
    has_intake: bool,
) -> Option<InventoryActionType> {
    use InventoryActionType::{Buy, Give, Jettison, Sell, Store, Take, Withdraw};
    let Some(terms) = terms else {
        return (*side == InventorySideType::Own && has_intake).then_some(Jettison);
    };
    let movable = |source: &InventorySideType| -> bool {
        match source {
            InventorySideType::Partner => !terms.own,
            InventorySideType::Storage => terms.stores,
            InventorySideType::Hold(ship) => terms.holds.contains(ship),
            InventorySideType::Own | InventorySideType::Station(_) => false,
        }
    };
    let (row, toward) = match side {
        InventorySideType::Own => (source?, true),
        other => (other, false),
    };
    if !movable(row) {
        return None;
    }
    Some(match (row, toward) {
        (InventorySideType::Partner, true) if terms.trades => Sell,
        (InventorySideType::Partner, true) => Give,
        (InventorySideType::Partner, false) if terms.lootable || terms.owned => Take,
        (InventorySideType::Partner, false) if terms.trades => Buy,
        (InventorySideType::Partner, false) => return None,
        (InventorySideType::Storage, true) => Store(InventoryStoreType::Station),
        (InventorySideType::Storage, false) => Withdraw(InventoryStoreType::Station),
        (InventorySideType::Hold(ship), true) => Store(InventoryStoreType::Ship(*ship)),
        (InventorySideType::Hold(ship), false) => Withdraw(InventoryStoreType::Ship(*ship)),
        (InventorySideType::Own | InventorySideType::Station(_), _) => return None,
    })
}

/// The verb word of `action`: Sell and Buy with a market, Jettison, and
/// Give or Take for every other move, so the pane shows two verb pairs.
pub(crate) fn action_word(action: InventoryActionType) -> &'static str {
    match action {
        InventoryActionType::Buy => "Buy",
        InventoryActionType::Sell => "Sell",
        InventoryActionType::Jettison => "Jettison",
        InventoryActionType::Give | InventoryActionType::Store(_) => "Give",
        InventoryActionType::Take | InventoryActionType::Withdraw(_) => "Take",
    }
}
