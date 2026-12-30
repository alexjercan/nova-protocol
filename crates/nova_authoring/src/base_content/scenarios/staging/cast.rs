//! Who speaks and who flies: the voices with their portraits, the player's ship
//! by id, and the filters and actions that name them.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;

use crate::{base_content::ships, scenario_helpers::prelude::*};

/// The instructor who served on every old hull the cadet meets.
pub(crate) const CHIEF_ADLER: &str = "Chief Adler";
/// The machine that runs the castaway's ship.
pub(crate) const WICK: &str = "Wick";
/// The harbour master.
pub(crate) const INES: &str = "Ines";
/// The retired trader who sold the player a freighter.
pub(crate) const MARLOW: &str = "Marlow";
/// The captain of the Long Table.
pub(crate) const CAPTAIN_SADE: &str = "Captain Sade";

/// Speaker label used by Basic Training and each practice range.
pub(crate) const RANGE_CONTROL: &str = "Range Control";

/// Speaker label for player dialogue cards.
pub(crate) const PLAYER: &str = "You";

/// Portrait lookup for the speakers of the ranges and the stories.
pub(crate) fn portrait(speaker: &str) -> Option<AssetRef<Image>> {
    let name = match speaker {
        RANGE_CONTROL => "range-control",
        PLAYER => "player",
        CHIEF_ADLER => "adler",
        WICK => "wick",
        INES => "ines",
        MARLOW => "marlow",
        CAPTAIN_SADE => "sade",
        _ => return None,
    };
    Some(AssetRef::from(format!("self://portraits/{name}.png")))
}

/// Give every cue on `events` the face of whoever speaks it.
///
/// A pass over the finished events rather than an argument to each line: the
/// speaker already says which face it is, and a scenario that authored the
/// icon by hand keeps it.
pub(crate) fn apply_portraits(events: &mut [ScenarioEventConfig]) {
    for event in events {
        for action in &mut event.actions {
            action.walk_mut(&mut |action| {
                if let EventActionConfig::NarrativeCue(cue) = action {
                    if cue.icon.is_none() {
                        cue.icon = portrait(&cue.speaker);
                    }
                }
            });
        }
    }
}

/// The id of the player's ship, which every helm event names.
pub(crate) const ID_TRAINER: &str = "trainer";
/// The one gun of the training picket, by the section id of its catalog entry.
pub(crate) const TRAINER_GUN: &str = ships::PICKET_GUN_SECTION_ID;

/// The player's ship paired with `id`: the shape a lock, a GOTO arrival, an orbit
/// and an area event all report, the target first.
pub(crate) fn trainer_at(id: impl Into<String>) -> EventFilterConfig {
    entity_pair(id, ID_TRAINER)
}

/// Wake one drone: the allegiance flip that turns a parked picket hostile.
pub(crate) fn wake_drone(id: &str) -> EventActionConfig {
    EventActionConfig::SetAllegiance(SetAllegianceActionConfig {
        id: id.to_string(),
        allegiance: Allegiance::Enemy,
    })
}
