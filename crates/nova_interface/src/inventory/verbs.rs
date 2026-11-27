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
    /// living, offers Trade and is not the player's.
    pub(crate) trades: bool,
    /// It is a living station that offers Storage.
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

#[cfg(test)]
mod tests {
    use super::*;

    fn station(owned: bool) -> PartnerTerms {
        PartnerTerms {
            trades: !owned,
            stores: true,
            owned,
            ..default()
        }
    }

    #[test]
    fn a_partner_the_player_owns_offers_give_and_take_and_never_sell_or_buy() {
        let mule = Entity::from_raw_u32(7).expect("a valid index");
        let owned_station = PartnerTerms {
            holds: vec![mule],
            ..station(true)
        };
        let own_ship = PartnerTerms {
            owned: true,
            own: true,
            holds: vec![mule],
            ..default()
        };
        for terms in [&owned_station, &own_ship] {
            let sources = partner_sources(Some(terms), []);
            assert!(!sources.is_empty());
            for source in &sources {
                for side in [&InventorySideType::Own, source] {
                    let action = offered_action(side, Some(source), Some(terms), false)
                        .unwrap_or_else(|| panic!("{side:?} toward {source:?} offers a verb"));
                    let word = action_word(action);
                    assert!(
                        word == "Give" || word == "Take",
                        "{side:?} toward {source:?} at {terms:?} reads {word}"
                    );
                }
            }
        }
        assert_eq!(
            partner_sources(Some(&own_ship), []),
            [InventorySideType::Hold(mule)],
            "an own ship partner is a hold source, not a partner"
        );
    }

    #[test]
    fn a_station_the_player_does_not_own_sells_and_buys_and_its_storage_gives_and_takes() {
        let terms = station(false);
        let words = |source: InventorySideType| {
            [&InventorySideType::Own, &source].map(|side| {
                offered_action(side, Some(&source), Some(&terms), false).map(action_word)
            })
        };
        assert_eq!(
            words(InventorySideType::Partner),
            [Some("Sell"), Some("Buy")]
        );
        assert_eq!(
            words(InventorySideType::Storage),
            [Some("Give"), Some("Take")]
        );
    }

    #[test]
    fn a_wreck_the_player_may_loot_gives_and_takes() {
        let terms = PartnerTerms {
            lootable: true,
            ..default()
        };
        let source = InventorySideType::Partner;
        let actions = [&InventorySideType::Own, &source]
            .map(|side| offered_action(side, Some(&source), Some(&terms), false));
        assert_eq!(
            actions,
            [
                Some(InventoryActionType::Give),
                Some(InventoryActionType::Take)
            ]
        );
    }

    #[test]
    fn a_station_the_player_owns_away_reads_only() {
        let remote = InventorySideType::Station(nova_events::prelude::GeneratedBodyId::new(
            nova_events::prelude::SectorCoord::ORIGIN,
            "home",
            0,
        ));
        let docked = station(false);
        for terms in [Some(&docked), None] {
            assert_eq!(
                offered_action(&remote, Some(&remote), terms, true),
                None,
                "a remote station's row offers nothing"
            );
        }
        assert_eq!(
            offered_action(&InventorySideType::Own, Some(&remote), Some(&docked), true),
            None,
            "nothing moves toward a remote station"
        );
        assert_eq!(
            partner_sources(Some(&docked), [remote.clone()]).last(),
            Some(&remote),
            "remote stations close the Target list"
        );
    }

    #[test]
    fn undocked_a_ship_with_an_intake_jettisons_and_one_without_offers_nothing() {
        let own = &InventorySideType::Own;
        assert_eq!(
            offered_action(own, None, None, true),
            Some(InventoryActionType::Jettison)
        );
        assert_eq!(offered_action(own, None, None, false), None);
    }
}
