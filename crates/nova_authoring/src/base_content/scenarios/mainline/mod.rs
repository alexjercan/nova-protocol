//! The mainline campaign, The Long Way Home: the last ship of a civilian
//! convoy, its computer WICK, and forty sleeping passengers in the middle of a
//! war.
//!
//! Each scenario teaches one small group of controls and starts the next one.
//! The first is the scenario that the first-launch card offers. A ship does not
//! carry over between scenarios: every one hands the player the same hull in
//! the state its story needs.

use nova_scenario::prelude::*;
use nova_ship::prelude::ShipCapabilities;

mod first_contact;
mod scrapyard;
mod wake_up;

use super::staging::{helm, stage::Pilot};
use crate::base_content::{ships::SALVAGE_HAULER_SHIP_ID, BaseContentAssets};

/// The first flight. `base.bundle.nova` names it as `training_scenario`.
pub(crate) const WAKE_UP_ID: &str = "base/main_01_wake_up";
/// Supplies, a repair and a gun with a key.
pub(crate) const SCRAPYARD_ID: &str = "base/main_02_scrapyard";
/// The first fight against a ship.
pub(crate) const FIRST_CONTACT_ID: &str = "base/main_03_first_contact";

/// The campaign, in play order.
pub(crate) const CHAPTERS: [&str; 3] = [WAKE_UP_ID, SCRAPYARD_ID, FIRST_CONTACT_ID];

/// Whether the player can cut ore or empty a hull in `id`: the ship has a
/// mining beam in all of them, and the first flight has nothing to use it on.
pub(crate) fn mines_and_loots(id: &str) -> bool {
    [SCRAPYARD_ID, FIRST_CONTACT_ID].contains(&id)
}

/// The DEFEAT text of a lost ship.
const LOST: &str = "Your ship was destroyed. Starting again.";

/// The helm of these scenarios: everything but ORBIT, which has nothing to
/// circle here.
const HELM: ShipCapabilities = helm(true, true, true, true, false);

/// The ship the player flies in every scenario.
fn slow_morning() -> Pilot {
    Pilot::new(SALVAGE_HAULER_SHIP_ID, HELM).named("Slow Morning")
}

/// The songs of a scenario, in order.
fn playlist(tracks: &[&str], in_combat: MusicInCombatType) -> ScenarioMusicPolicy {
    ScenarioMusicPolicy::Playlist {
        tracks: tracks.iter().map(|track| (*track).into()).collect(),
        order: MusicPlaylistOrderType::Ordered,
        in_combat,
    }
}

/// A flag that goes up when `event` happens, in any task. A player can be ahead
/// of the script, and what is done early must still count.
fn flag(variable: &str, event: EventConfig, filter: EventFilterConfig) -> ScenarioEventConfig {
    ScenarioEventConfig {
        label: None,
        position: None,
        name: event,
        once: Some(variable.into()),
        filters: vec![filter],
        actions: vec![crate::scenario_helpers::prelude::set_number(variable, 1.0)],
    }
}

/// Every scenario of the campaign, in play order.
pub(crate) fn catalog(assets: &BaseContentAssets) -> Vec<ScenarioConfig> {
    [
        wake_up::chapter(assets),
        scrapyard::chapter(assets),
        first_contact::chapter(assets),
    ]
    .into_iter()
    .map(|chapter| chapter.build(assets.cubemap.clone()))
    .collect()
}
