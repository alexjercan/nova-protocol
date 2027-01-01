//! What the practice levels and the mainline campaign are built from: the actors
//! and the light ([`stage`]), the generated stations ([`world`]), and the
//! script of a story chapter ([`level`]).
//!
//! The script of a practice level is in `super::practice`.

use bevy::prelude::*;
use nova_gameplay::prelude::{AssetRef, HandlerDesignId};
use nova_scenario::prelude::*;
use nova_ship::prelude::ShipCapabilities;

use super::pacing::{line_secs, outcome_scene, read_secs, talk};
use crate::scenario_helpers::prelude::*;

pub(crate) mod cast;
pub(crate) mod level;
pub(crate) mod stage;
pub(crate) mod world;

use cast::{apply_portraits, ID_TRAINER};

/// What the player's ship is called in a practice flight. The campaign gives it
/// a name.
const PLAYER_SHIP: &str = "Your ship";

// --- the shape of a chapter --------------------------------------------------

/// Which beat is live. Every handler is guarded by it, so a chapter cannot be
/// flown out of order - and, past [`BEAT_DONE`], cannot be re-entered at all.
const VAR_BEAT: &str = "beat";

/// The beat a WON or LOST chapter parks on. Past every guard: the outro cannot fire
/// twice, and a ship lost while the banner is coming up is not a defeat on a
/// chapter the player already flew.
const BEAT_DONE: f64 = 90.0;

/// The outro's sequence key. A chapter has one outro.
const OUTRO: &str = "drill_outro";

fn advance(beat: f64) -> EventActionConfig {
    set_variable(VAR_BEAT, number(beat))
}

pub(crate) fn in_beat(beat: f64) -> EventFilterConfig {
    number_equals(VAR_BEAT, beat)
}

/// True until the numbered beat starts.
pub(crate) fn before_beat(beat: f64) -> EventFilterConfig {
    number_less_than(VAR_BEAT, beat)
}

/// True once the numbered beat is done, in the quiet after it too.
pub(crate) fn after_beat(beat: f64) -> EventFilterConfig {
    number_greater_than(VAR_BEAT, beat + 0.25)
}

/// A handler that fires once, for the beat it belongs to.
pub(crate) fn once(
    id: impl Into<HandlerDesignId>,
    event: EventConfig,
    filters: Vec<EventFilterConfig>,
    actions: Vec<EventActionConfig>,
) -> ScenarioEventConfig {
    ScenarioEventConfig {
        label: None,
        position: None,
        name: event,
        once: Some(id.into()),
        filters,
        actions,
    }
}

fn on_start(actions: Vec<EventActionConfig>) -> ScenarioEventConfig {
    once("start", EventConfig::OnStart, vec![], actions)
}

/// What ends a level: the objective it just paid off, the lines that say so,
/// each with its speaker, and the VICTORY banner when they have been read, with the
/// chapter `next` queued behind the banner when there is one. With none the
/// overlay offers Main Menu alone, which is where the handbook is.
fn finish(
    objective: &str,
    lines: &[(&str, &str)],
    banner: &str,
    next: Option<&str>,
) -> Vec<EventActionConfig> {
    let mut ending = vec![EventActionConfig::Outcome(OutcomeActionConfig::new(
        ScenarioOutcomeKind::Victory,
        banner,
    ))];
    ending.extend(next.map(|next| {
        EventActionConfig::NextScenario(NextScenarioActionConfig {
            scenario_id: next.to_string(),
            linger: true,
            delay: None,
        })
    }));
    let mut actions = vec![complete_objective(objective), advance(BEAT_DONE)];
    let ((speaker, first), rest) = lines.split_first().expect("an ending says something");
    actions.push(comms(*speaker, *first));
    let mut outro = talk(line_secs(first, None), rest);
    outro.push(step(read_secs(lines[lines.len() - 1].1, None), ending));
    actions.push(sequence(OUTRO, outro));
    actions
}

/// The other ending: the ship is gone. DEFEAT queues the chapter itself, so
/// the overlay's Retry is another run at it rather than a trip back through
/// the menu.
fn lose(handler: &str, id: &str, message: &str, event: EventConfig) -> ScenarioEventConfig {
    once(
        handler,
        event,
        vec![entity(ID_TRAINER), number_less_than(VAR_BEAT, BEAT_DONE)],
        defeat(id, message),
    )
}

/// The DEFEAT banner over the chapter `id`, with the chapter queued behind it.
/// The chapter plays on for a moment under the banner, so no beat may be live.
fn defeat(id: &str, message: &str) -> Vec<EventActionConfig> {
    vec![
        advance(BEAT_DONE),
        EventActionConfig::EndTalk(EndTalkActionConfig),
        EventActionConfig::Outcome(OutcomeActionConfig::new(
            ScenarioOutcomeKind::Defeat,
            message,
        )),
        EventActionConfig::NextScenario(NextScenarioActionConfig {
            scenario_id: id.to_string(),
            linger: true,
            delay: None,
        }),
    ]
}

/// A chapter's shell: its id, name and description, and both ways it can be
/// lost.
fn shell(
    id: &str,
    name: &str,
    description: &str,
    cubemap: AssetRef<Image>,
    lost: &str,
    world: ScenarioWorldType,
    mut events: Vec<ScenarioEventConfig>,
) -> ScenarioConfig {
    events.push(lose(
        "trainer_destroyed",
        id,
        lost,
        EventConfig::OnDestroyed,
    ));
    events.push(lose(
        "trainer_neutralized",
        id,
        lost,
        EventConfig::OnNeutralized,
    ));
    events.extend([true, false].map(outcome_scene));
    apply_portraits(&mut events);
    ScenarioConfig {
        description: description.to_string(),
        events,
        ..ScenarioConfig::new(id, name, cubemap, world)
    }
}

/// The helm a story hands over, written as the verbs it KEEPS. Point defence
/// and docking always work.
pub(crate) const fn helm(
    stop: bool,
    rcs: bool,
    lock: bool,
    goto: bool,
    orbit: bool,
) -> ShipCapabilities {
    ShipCapabilities {
        stop_enabled: stop,
        rcs_enabled: rcs,
        lock_enabled: lock,
        goto_enabled: goto,
        orbit_enabled: orbit,
        point_defense_enabled: true,
        dock_enabled: true,
    }
}
