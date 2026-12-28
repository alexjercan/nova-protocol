//! The low-ammo warning: the player ship's hold reserve of each ammunition
//! item its live weapons reload from, measured against one magazine.
//!
//! The line is per ITEM, not per weapon: every mount that reloads from PDC
//! rounds draws on the same hold stack. It is the largest magazine among the
//! player's live mounts of that item, and never under [`AMMO_RESERVE_FLOOR`],
//! so a one-shell lance warns at its last spare slug, not after it. LOW is a
//! reserve under that line: the next empty magazine will not refill whole.
//! DRY is an empty reserve: what is in the magazines is all that is left.
//!
//! [`track_player_ammo_reserve`] keeps the level of each item on the player
//! root in [`AmmoReserveWarnings`] and triggers [`AmmoReserveCrossed`] on a
//! WORSENING edge only. The first reading of an item (a spawn, a Load, a
//! rebuilt mount, unlimited ammunition switched off) records its level and
//! says nothing: no reserve crossed a line, so a start kit under one
//! magazine is not news. A restock that lifts
//! the reserve to or over the line clears the level, so the next drain warns
//! again; one that lifts it only off zero leaves LOW, so the next empty
//! hold warns DRY again.
//!
//! A weapon with no [`SectionReload`] never draws on the hold (authored
//! unlimited, reload disabled, or the unlimited cheat), so it sets no line.
//! A disabled section can never fire again and sets none either.

use std::collections::BTreeMap;

use bevy::prelude::*;
use nova_gameplay::prelude::{
    ItemDesignId, PlayerSpaceshipMarker, SectionInactiveMarker, ShipInventory, SpaceshipRootMarker,
};

use super::ammo::{SectionAmmo, SectionReload};

/// The warning rule, its record on the player root and its event.
pub mod prelude {
    pub use super::{
        ammo_reserve_warning, AmmoReserveCrossed, AmmoReserveWarningType, AmmoReserveWarnings,
        AMMO_RESERVE_FLOOR,
    };
}

/// The fewest rounds the LOW line ever sits at, so a one-round magazine still
/// warns while one spare is left.
pub const AMMO_RESERVE_FLOOR: u32 = 2;

/// How short a hold reserve is. Ordered by severity: `Low < Dry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
pub enum AmmoReserveWarningType {
    /// Under one full magazine, but not empty.
    Low,
    /// Empty: no reload can land.
    Dry,
}

/// The warning for `reserve` rounds in the hold against a `magazine` of the
/// item: `Dry` at zero, `Low` under `max(magazine, AMMO_RESERVE_FLOOR)`, and
/// `None` at or over that line.
pub fn ammo_reserve_warning(reserve: u32, magazine: u32) -> Option<AmmoReserveWarningType> {
    if reserve == 0 {
        Some(AmmoReserveWarningType::Dry)
    } else if reserve < magazine.max(AMMO_RESERVE_FLOOR) {
        Some(AmmoReserveWarningType::Low)
    } else {
        None
    }
}

/// The last warning level of each ammunition item the player's live weapons
/// reload from, on the player ship root. An item no live weapon uses has no
/// entry. Written by [`track_player_ammo_reserve`]; the HUD gauge flash reads
/// it to drop a crossing the reserve already undid.
#[derive(Component, Clone, Debug, Default, PartialEq)]
pub struct AmmoReserveWarnings(BTreeMap<ItemDesignId, Option<AmmoReserveWarningType>>);

impl AmmoReserveWarnings {
    /// The warning on `item`, `None` when its reserve is at or over the line
    /// or no live weapon uses it.
    pub fn warning(&self, item: &ItemDesignId) -> Option<AmmoReserveWarningType> {
        self.0.get(item).copied().flatten()
    }
}

/// The player's hold reserve of `item` just crossed into `warning`.
///
/// Triggered once per worsening edge by [`track_player_ammo_reserve`]: into
/// LOW, into DRY, or straight to DRY when one change empties a reserve that
/// was over the line.
#[derive(Event, Clone, Debug, PartialEq)]
pub struct AmmoReserveCrossed {
    /// The player ship root.
    pub ship: Entity,
    /// The ammunition item.
    pub item: ItemDesignId,
    /// The level it crossed into.
    pub warning: AmmoReserveWarningType,
    /// Rounds of `item` left in the hold.
    pub reserve: u32,
}

/// Read the player's reserve of every item its live weapons reload from,
/// record the levels in [`AmmoReserveWarnings`] and trigger
/// [`AmmoReserveCrossed`] on each worsening edge.
///
/// In Update [`SpaceshipSectionSystems`](super::SpaceshipSectionSystems): the
/// reserve drains in the FixedUpdate reload pass and fills from market,
/// job and cheat flows in Update, and a level read every frame sees both.
pub fn track_player_ammo_reserve(
    mut commands: Commands,
    mut q_player: Query<
        (Entity, &ShipInventory, Option<&mut AmmoReserveWarnings>),
        (With<PlayerSpaceshipMarker>, With<SpaceshipRootMarker>),
    >,
    q_weapons: Query<(&SectionAmmo, &SectionReload, &ChildOf), Without<SectionInactiveMarker>>,
) {
    for (ship, inventory, recorded) in &mut q_player {
        let mut magazines: BTreeMap<ItemDesignId, u32> = BTreeMap::new();
        for (ammo, reload, &ChildOf(parent)) in &q_weapons {
            if parent != ship {
                continue;
            }
            let line = magazines.entry(reload.item.clone()).or_default();
            *line = (*line).max(ammo.capacity);
        }
        let mut levels = BTreeMap::new();
        for (item, magazine) in magazines {
            let reserve = inventory.count(&item);
            let warning = ammo_reserve_warning(reserve, magazine);
            let previous = recorded
                .as_ref()
                .and_then(|recorded| recorded.0.get(&item).copied());
            if let (Some(previous), Some(crossed)) = (previous, warning) {
                if warning > previous {
                    debug!("ammo_warning: {item} {crossed:?} at {reserve} rounds");
                    commands.trigger(AmmoReserveCrossed {
                        ship,
                        item: item.clone(),
                        warning: crossed,
                        reserve,
                    });
                }
            }
            levels.insert(item, warning);
        }
        match recorded {
            Some(mut recorded) => {
                if recorded.0 != levels {
                    recorded.0 = levels;
                }
            }
            None => {
                commands.entity(ship).insert(AmmoReserveWarnings(levels));
            }
        }
    }
}
