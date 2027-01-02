//! Scenario pacing primitives for the mainline scenarios.
//!
//! The ENGINE holds every delay here: a handler starts a `Sequence`, and the
//! chain is owned by the handler that started it, so a line costs no scenario
//! variable. The clock pauses behind menus and the outcome overlay, so a gap
//! measures play time, not wall time.

use nova_hud::prelude::comms_line_secs;
use nova_scenario::prelude::*;

use crate::scenario_helpers::prelude::*;

/// Seconds the message and its hint need on screen, rounded up to a tenth.
pub(crate) fn read_secs(line: &str, hint: Option<&str>) -> f64 {
    (f64::from(comms_line_secs(line, hint)) * 10.0).ceil() / 10.0
}

/// The quiet between two lines of a conversation, in seconds.
const BREATH_SECS: f64 = 2.0;

/// Seconds from `line` to the line after it: it is read, then nobody speaks for
/// a moment.
pub(crate) fn line_secs(line: &str, hint: Option<&str>) -> f64 {
    read_secs(line, hint) + BREATH_SECS
}

/// A conversation as sequence steps: the first line `first_at` seconds after
/// the step before it, and every other line a breath after the one before it
/// has been read. Each line is `(speaker, words)`.
pub(crate) fn talk(first_at: f64, lines: &[(&str, &str)]) -> Vec<SequenceStepConfig> {
    let mut after = first_at;
    lines
        .iter()
        .map(|(speaker, words)| {
            let said = step(after, vec![comms(*speaker, *words)]);
            after = line_secs(words, None);
            said
        })
        .collect()
}

// --- the ending --------------------------------------------------------------

/// How long the world plays on under a VICTORY or DEFEAT screen, so that the
/// player sees the ship or the target blow up.
const OUTCOME_SCENE_SECS: f64 = 2.5;

/// The world plays on for a moment under the screen of one of the two
/// outcomes, seen from where the camera is. Then the game stops.
pub(crate) fn outcome_scene(victory: bool) -> ScenarioEventConfig {
    let key = if victory { "victory" } else { "defeat" };
    ScenarioEventConfig {
        label: None,
        position: None,
        name: EventConfig::OnOutcome,
        once: Some(format!("{key}_shown").into()),
        filters: vec![EventFilterConfig::Expression(ExpressionFilterConfig(
            format!("event.victory == {victory}")
                .parse()
                .expect("the condition parses"),
        ))],
        actions: vec![cinematic(
            key,
            false,
            vec![step(OUTCOME_SCENE_SECS, vec![])],
        )],
    }
}
