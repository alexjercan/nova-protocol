//! The three tutorial stories. Each one teaches the whole game, in its own
//! order and with its own people: a cadet who learns to fly first, a castaway
//! who learns to repair first, and a trader who learns to earn first.
//!
//! A story is a campaign of three chapters, so a player can stop after any of
//! them and start again there. The first chapter of the cadet's story is the
//! scenario that the first-launch card offers.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_scenario::prelude::*;

mod cadet;
mod castaway;
mod merchant;
pub(crate) mod range;
#[cfg(test)]
mod tests;

use super::staging::world::Haven;
use crate::base_content::BaseContentAssets;

/// The scenario id Basic Training runs under. `base.bundle.ron` names it as
/// `training_scenario`, and the base lessons practise on it.
pub(crate) const TUTORIAL_SCENARIO_ID: &str = "base/tutorial";
/// The cadet's second chapter: a loose wreck.
pub(crate) const CADET_WRECK_ID: &str = "base/cadet_wreck";
/// The cadet's third chapter: a dead station.
pub(crate) const CADET_STATION_ID: &str = "base/cadet_station";
/// The castaway's first chapter: a ship that does not work.
pub(crate) const CASTAWAY_ADRIFT_ID: &str = "base/castaway_adrift";
/// The castaway's second chapter: the first harbour.
pub(crate) const CASTAWAY_HARBOUR_ID: &str = "base/castaway_harbour";
/// The castaway's third chapter: a borrowed warship.
pub(crate) const CASTAWAY_RECKONING_ID: &str = "base/castaway_reckoning";
/// The trader's first chapter: goods, a delivery, and an orbit.
pub(crate) const MERCHANT_CARGO_ID: &str = "base/merchant_cargo";
/// The trader's second chapter: a convoy.
pub(crate) const MERCHANT_CONVOY_ID: &str = "base/merchant_convoy";
/// The trader's third chapter: a fleet and a station.
pub(crate) const MERCHANT_FLAG_ID: &str = "base/merchant_flag";

/// The cadet's story, in order.
pub(crate) const CADET_CHAPTERS: [&str; 3] =
    [TUTORIAL_SCENARIO_ID, CADET_WRECK_ID, CADET_STATION_ID];
/// The castaway's story, in order.
pub(crate) const CASTAWAY_CHAPTERS: [&str; 3] = [
    CASTAWAY_ADRIFT_ID,
    CASTAWAY_HARBOUR_ID,
    CASTAWAY_RECKONING_ID,
];
/// The trader's story, in order.
pub(crate) const MERCHANT_CHAPTERS: [&str; 3] =
    [MERCHANT_CARGO_ID, MERCHANT_CONVOY_ID, MERCHANT_FLAG_ID];

/// Whether `id` is a chapter of one of the stories.
pub(crate) fn is_chapter(id: &str) -> bool {
    [CADET_CHAPTERS, CASTAWAY_CHAPTERS, MERCHANT_CHAPTERS]
        .iter()
        .flatten()
        .any(|chapter| *chapter == id)
}

/// Whether `id` is a chapter in which the player can cut ore or empty a hull.
/// Basic Training is a gunnery range: it has neither.
pub(crate) fn mines_and_loots(id: &str) -> bool {
    is_chapter(id) && id != TUTORIAL_SCENARIO_ID
}

// --- voices ------------------------------------------------------------------

/// The instructor who served on every old hull the cadet meets.
pub(crate) const CHIEF_ADLER: &str = "Chief Adler";
/// The machine that runs the castaway's ship.
const WICK: &str = "Wick";
/// The harbour master.
const INES: &str = "Ines";
/// The retired trader who sold the player a freighter.
const MARLOW: &str = "Marlow";
/// The captain of the Long Table.
const CAPTAIN_SADE: &str = "Captain Sade";

// --- key hints ---------------------------------------------------------------

const HINT_DRIVE: &str = "DRIVE";
const HINT_ROLL: &str = "ROLL";
const HINT_AIM: &str = "AIM";
const HINT_FIRE: &str = "FIRE";
const HINT_MINE: &str = "MINE";
const HINT_RAILGUN: &str = "RAILGUN";
const HINT_TORPEDO: &str = "TORPEDO";
const HINT_INTERFACE: &str = "INTERFACE";

// --- light -------------------------------------------------------------------

const NOON: Srgba = Srgba::new(1.0, 0.96, 0.90, 1.0);
const DUSK: Srgba = Srgba::new(1.0, 0.72, 0.46, 1.0);
const COLD: Srgba = Srgba::new(0.74, 0.88, 1.0, 1.0);

// --- stations ----------------------------------------------------------------

/// The first station of the cell at the origin. Every chapter flies there, each
/// on a seed of its own.
const ORIGIN_STATION: &str = "sector_0_0_0_cluster_0_0_0_station_0";

const fn at(x: f32, y: f32, z: f32) -> Meters3 {
    Meters3::new(x, y, z)
}

/// The station whose lane the Grey Mule drifts through. The area is wide: the
/// wreck moves on while the player learns to match it.
const CADET_WRECK: Haven = Haven {
    level: CADET_WRECK_ID,
    seed: 557,
    cell: [0, 0, 0],
    station: ORIGIN_STATION,
    heart: at(1_295.0, 1_521.0, -7_174.0),
    port: at(1_473.2, 1_520.6, -7_198.1),
    out: Vec3::new(0.99, 0.00, -0.13),
    radius: 8_700.0,
};
/// The station without power that the cadet wakes.
const CADET_STATION: Haven = Haven {
    level: CADET_STATION_ID,
    seed: 516,
    cell: [0, 0, 0],
    station: ORIGIN_STATION,
    heart: at(5_789.0, 4_083.0, 4_016.0),
    port: at(5_610.7, 4_083.3, 3_991.6),
    out: Vec3::new(-0.99, 0.00, -0.14),
    radius: 9_000.0,
};
/// The harbour that takes the castaway in.
const CASTAWAY_HARBOUR: Haven = Haven {
    level: CASTAWAY_HARBOUR_ID,
    seed: 521,
    cell: [0, 0, 0],
    station: ORIGIN_STATION,
    heart: at(7_685.0, -5_220.0, -2_214.0),
    port: at(7_506.4, -5_219.7, -2_190.7),
    out: Vec3::new(-0.99, 0.00, 0.13),
    radius: 8_000.0,
};
/// The exchange where the trader starts, with room for a moon beside it.
const MERCHANT_CARGO: Haven = Haven {
    level: MERCHANT_CARGO_ID,
    seed: 560,
    cell: [0, 0, 0],
    station: ORIGIN_STATION,
    heart: at(-3_724.0, -2_004.0, 3_402.0),
    port: at(-3_897.3, -2_004.2, 3_450.0),
    out: Vec3::new(-0.96, 0.00, 0.27),
    radius: 10_000.0,
};
/// The station that the trader buys. Its own trader has no trip to fly and waits
/// beside it for a hire, and no stranger is near to shoot it. It has no patrol
/// ship: a bump into a guard counts as an attack and ends the ceasefire.
const MERCHANT_FLAG: Haven = Haven {
    level: MERCHANT_FLAG_ID,
    seed: 1_220,
    cell: [0, 0, 0],
    station: ORIGIN_STATION,
    heart: at(-3_447.0, -2_961.0, 789.0),
    port: at(-3_361.8, -2_960.7, 630.8),
    out: Vec3::new(0.48, 0.00, -0.88),
    radius: 10_000.0,
};

/// Every living station the stories are written against.
#[cfg(test)]
pub(crate) const HAVENS: [Haven; 4] =
    [CADET_WRECK, CASTAWAY_HARBOUR, MERCHANT_CARGO, MERCHANT_FLAG];
/// The one that is dead when its chapter starts.
#[cfg(test)]
pub(crate) const DEAD_HAVEN: Haven = CADET_STATION;

/// The nine chapters, story by story.
pub(crate) fn catalog(assets: &BaseContentAssets) -> Vec<ScenarioConfig> {
    [
        cadet::basic_training(assets),
        cadet::grey_mule(assets),
        cadet::old_watch(assets),
        castaway::adrift(assets),
        castaway::harbour(assets),
        castaway::reckoning(assets),
        merchant::first_cargo(assets),
        merchant::convoy(assets),
        merchant::own_flag(assets),
    ]
    .into_iter()
    .map(|chapter| chapter.build(assets.cubemap.clone()))
    .collect()
}
