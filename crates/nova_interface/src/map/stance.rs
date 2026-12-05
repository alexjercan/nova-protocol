//! The Map's read-only Standing: where every civilization the player has met
//! stands.
//!
//! With nothing picked in Sectors the detail panel's Standing section lists
//! one row per met civilization ([`CivilizationStances::met`]): its name, its
//! seeded advancement and its table stance tag ([`standing_rows`]). What
//! moves a standing, and the Ceasefire that ends a war, live on the Factions
//! pane; the Map holds no verb.
//!
//! Touch this module when changing what the Standing section shows.

use nova_gameplay::prelude::*;
use nova_world_base::prelude::standing;

use crate::factions::advancement_percent;

/// One civilization's standing, as the Standing section draws it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StandingRowView {
    /// The civilization's name.
    pub(crate) name: String,
    /// Its seeded advancement, in whole percent.
    pub(crate) advancement: u32,
    /// Its table stance.
    pub(crate) table: StanceType,
}

/// The Standing rows: one per met civilization, in [`CivilizationId`] order.
pub(crate) fn standing_rows(stances: &CivilizationStances, now: f64) -> Vec<StandingRowView> {
    stances
        .met()
        .iter()
        .map(|civilization| StandingRowView {
            name: civilization.name(),
            advancement: advancement_percent(civilization),
            table: standing(stances, civilization, now).table,
        })
        .collect()
}
