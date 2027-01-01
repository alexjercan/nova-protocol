//! The mainline campaign, The Long Way Home: the last ship of a civilian
//! convoy, its computer WICK, and forty sleeping passengers in the middle of a
//! war.
//!
//! Each scenario teaches one small group of controls and starts the next one.
//! The first is the scenario that the first-launch card offers. All are flown in
//! the damaged transport. The ship does not carry over between scenarios: every
//! one hands it to the player in the state its story needs.

use bevy::prelude::*;
use nova_scenario::prelude::*;
use nova_ship::prelude::ShipCapabilities;

mod first_contact;
mod scrapyard;
mod wake_up;

use super::staging::{
    before_beat,
    cast::{ID_TRAINER, WICK},
    helm, once,
    stage::Pilot,
};
use crate::{
    base_content::{
        ships::{CONVOY_TRANSPORT_DAMAGED, CONVOY_TRANSPORT_LOST_IDS, CONVOY_TRANSPORT_SHIP_ID},
        BaseContentAssets,
    },
    scenario_helpers::prelude::*,
};

/// The first flight. `base.bundle.nova` names it as `training_scenario`.
pub(crate) const WAKE_UP_ID: &str = "base/main_01_wake_up";
/// Salvage, repairs and a route past active sentries.
pub(crate) const SCRAPYARD_ID: &str = "base/main_02_scrapyard";
/// A raider patrol, a station that builds, and a way out under fire.
pub(crate) const FIRST_CONTACT_ID: &str = "base/main_03_first_contact";

/// The campaign, in play order.
pub(crate) const CHAPTERS: [&str; 3] = [WAKE_UP_ID, SCRAPYARD_ID, FIRST_CONTACT_ID];

/// Whether the player can cut ore or empty a hull in `id`: the transport of the
/// first flight has no mining beam.
pub(crate) fn mines_and_loots(id: &str) -> bool {
    [SCRAPYARD_ID, FIRST_CONTACT_ID].contains(&id)
}

/// The DEFEAT text of a lost ship.
const LOST: &str = "Your ship was destroyed. Starting again.";

/// The helm of these scenarios: everything but ORBIT, which has nothing to
/// circle here.
const HELM: ShipCapabilities = helm(true, true, true, true, false);

/// What the player's ship is called, whatever hull it is.
const SLOW_MORNING: &str = "Slow Morning";

/// The ship the player flies: the convoy transport without what the raid tore
/// away. By the last mission this is all that is left to rebuild.
fn slow_morning() -> Pilot {
    Pilot::new(CONVOY_TRANSPORT_SHIP_ID, HELM)
        .named(SLOW_MORNING)
        .without(&CONVOY_TRANSPORT_LOST_IDS)
}

/// One call of `ship_alert.wav`, in seconds.
const ALARM_CALL_SECONDS: f64 = 1.28;

/// The red light and the ship's alarm for `seconds`, one pulse for each call.
fn red_alert(assets: &BaseContentAssets, seconds: f64) -> EventActionConfig {
    EventActionConfig::ScreenEffect(ScreenEffectActionConfig {
        effect: ScreenEffectType::Alert,
        color: Color::srgb(1.0, 0.1, 0.08),
        intensity: 0.8,
        seconds: seconds as f32,
        pulses: (seconds / ALARM_CALL_SECONDS).round() as u32,
        sound: Some(assets.ship_alert_sound.clone()),
    })
}

/// [`slow_morning`] as the raid left it, before anyone repairs it.
fn slow_morning_after_the_raid() -> Pilot {
    slow_morning().damaged(&CONVOY_TRANSPORT_DAMAGED)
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
        actions: vec![set_number(variable, 1.0)],
    }
}

/// The variable that holds how far the player's ship is detected, in percent.
const DETECTED: &str = "detected";
/// One from the moment somebody detects the ship until everybody has lost it.
const SPOTTED: &str = "spotted";

/// A watch on one `property` of the player's ship.
fn watch(variable: &str, property: EntityProperty) -> WatchConfig {
    WatchConfig {
        variable: variable.to_string(),
        query: QueryConfig::Entity(EntityQuery {
            filter: EntityQueryFilter {
                id: ID_TRAINER.to_string(),
            },
            property,
        }),
    }
}

/// What WICK says each time somebody detects the ship, and each time they lose
/// it again, until beat `until`. The level watches [`DETECTED`] and starts with
/// [`SPOTTED`] at zero.
fn detection_calls(until: f64, spotted: [&str; 3], lost: [&str; 3]) -> Vec<ScenarioEventConfig> {
    let call = |filters: [EventFilterConfig; 2], now: f64, lines: [&str; 3]| ScenarioEventConfig {
        label: None,
        position: None,
        name: EventConfig::OnUpdate,
        once: None,
        filters: filters.into_iter().chain([before_beat(until)]).collect(),
        actions: vec![
            set_number(SPOTTED, now),
            EventActionConfig::PickOne(PickOneActionConfig {
                choices: lines.map(|line| comms(WICK, line)).into(),
            }),
        ],
    };
    vec![
        call(
            [
                number_equals(SPOTTED, 0.0),
                number_greater_than(DETECTED, 99.5),
            ],
            1.0,
            spotted,
        ),
        call(
            [number_equals(SPOTTED, 1.0), number_less_than(DETECTED, 0.5)],
            0.0,
            lost,
        ),
    ]
}

/// WICK's warning the first time that somebody starts to detect the ship, before
/// beat `until`. The level watches [`DETECTED`].
fn first_suspicion(until: f64, line: &str) -> ScenarioEventConfig {
    once(
        "first_suspicion",
        EventConfig::OnUpdate,
        vec![number_greater_than(DETECTED, 10.0), before_beat(until)],
        vec![comms(WICK, line)],
    )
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
