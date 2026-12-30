//! Replay: feed a recorded audit's wire lines to a fresh game and check
//! that the world ends where the audit says it did. This is the channel's
//! replay guarantee applied to a whole run; with `--record` it is the
//! agent's run as a movie.
//!
//! Two plays of one seed are not byte-identical once rounds fly (how many
//! rounds land drifts between processes), so the verdict has a `close`
//! grade: same tick, same outcome, same contacts by map code and wreck
//! state, the player's position and health and each contact's range within
//! tolerance. The fingerprint is cut from the player view, so it holds no
//! enemy health; a New Game's world seed is checked apart from it, from
//! the recorded score and the replayed line's `diagnostics`.

use std::{path::Path, process::ExitCode};

use serde_json::{json, Value};

use crate::{
    audit::{BenchEvent, Bus},
    cli::ReplayOptions,
    game::{
        game_exe, GameChannel, GameConfig, GameProcess, PlayTarget, BOOT_TIMEOUT, STEP_TIMEOUT,
    },
    movie,
    observation::condense,
    paths,
};

/// What the audit holds that a replay needs.
#[derive(Debug, Clone, PartialEq)]
pub struct Recording {
    /// The exact target the run was launched with.
    pub target: PlayTarget,
    /// The seed, when the run fixed one.
    pub seed: Option<u64>,
    /// Every wire line, in order.
    pub lines: Vec<Value>,
    /// The last observation the run recorded.
    pub last: Option<Value>,
    /// The world seed the run's final score recorded, for a New Game.
    pub world_seed: Option<u64>,
}

/// Read a recording out of an audit file's text.
pub fn recording(text: &str) -> Result<Recording, String> {
    let mut target = None;
    let mut seed = None;
    let mut lines = Vec::new();
    let mut last = None;
    let mut world_seed = None;
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let event: BenchEvent = serde_json::from_str(line)
            .map_err(|error| format!("audit line {}: {error}", index + 1))?;
        match event {
            BenchEvent::RunStart {
                target: run_target,
                seed: run_seed,
                ..
            } => {
                target = Some(run_target);
                seed = run_seed;
            }
            BenchEvent::ChannelOut { line } => lines.push(line),
            BenchEvent::ChannelIn {
                tick,
                mut observation,
                ..
            } => {
                observation["tick"] = json!(tick);
                last = Some(observation);
            }
            BenchEvent::RunEnd { score, .. } => world_seed = score["world_seed"].as_u64(),
            _ => {}
        }
    }
    Ok(Recording {
        target: target.ok_or("the audit has no run_start event")?,
        seed,
        lines,
        last,
        world_seed,
    })
}

/// The fields a replay compares: where the player ended and how it fared,
/// and where each contact stood and whether it was a wreck.
pub fn fingerprint(observation: &Value) -> Value {
    let contacts: Vec<Value> = observation["contacts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|contact| {
            json!({
                "code": contact["code"],
                "distance_m": contact["distance_m"],
                "wreck": contact["wreck"],
            })
        })
        .collect();
    json!({
        "tick": observation["tick"],
        "scenario": observation["scenario"],
        "me": {
            "position_m": observation["me"]["position_m"],
            "health": observation["me"]["health"],
        },
        "contacts": contacts,
        "outcome": observation["outcome"],
    })
}

/// How a replay's end compares with the recording's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Byte for byte.
    Match,
    /// Same tick, outcome, contacts and wrecks; positions, ranges and the
    /// player's health within tolerance.
    Close,
    /// Something else happened.
    Mismatch,
}

impl Verdict {
    /// The word the run ends on.
    pub fn label(self) -> &'static str {
        match self {
            Self::Match => "replay_match",
            Self::Close => "replay_close",
            Self::Mismatch => "replay_mismatch",
        }
    }
}

/// Relative tolerance on a number for [`Verdict::Close`].
const CLOSE_RELATIVE: f64 = 0.05;
/// Absolute tolerance in meters, so a ship at rest may still jitter.
const CLOSE_ABSOLUTE: f64 = 10.0;

/// Grade two fingerprints.
pub fn compare(expected: &Value, actual: &Value) -> Verdict {
    if expected == actual {
        return Verdict::Match;
    }
    if expected["tick"] != actual["tick"]
        || expected["outcome"] != actual["outcome"]
        || expected["scenario"] != actual["scenario"]
    {
        return Verdict::Mismatch;
    }
    let close = |a: &Value, b: &Value| -> bool {
        match (a.as_f64(), b.as_f64()) {
            (Some(a), Some(b)) => {
                (a - b).abs() <= CLOSE_ABSOLUTE
                    || (a - b).abs() <= CLOSE_RELATIVE * a.abs().max(b.abs())
            }
            _ => a == b,
        }
    };
    let me_close = (0..3).all(|axis| {
        close(
            &expected["me"]["position_m"][axis],
            &actual["me"]["position_m"][axis],
        )
    }) && close(
        &expected["me"]["health"]["current"],
        &actual["me"]["health"]["current"],
    );
    if !me_close {
        return Verdict::Mismatch;
    }
    let expected_contacts = expected["contacts"].as_array().cloned().unwrap_or_default();
    let actual_contacts = actual["contacts"].as_array().cloned().unwrap_or_default();
    if expected_contacts.len() != actual_contacts.len() {
        return Verdict::Mismatch;
    }
    let contacts_close = expected_contacts
        .iter()
        .zip(&actual_contacts)
        .all(|(a, b)| {
            a["code"] == b["code"]
                && a["wreck"] == b["wreck"]
                && close(&a["distance_m"], &b["distance_m"])
        });
    if contacts_close {
        Verdict::Close
    } else {
        Verdict::Mismatch
    }
}

/// Why a New Game replay is not the recorded world, or `None` when both
/// ends are the requested seed's declared New Game scenario (`selected`, the
/// replayed line's `diagnostics`) with a player ship. Each side is a (world
/// seed, last view) pair: the recorded seed is the final score's, the
/// replayed one the last line's `diagnostics`.
fn new_game_identity(
    world_seed: u32,
    selected: Option<&str>,
    recorded: (Option<u64>, Option<&Value>),
    replayed: (Option<u64>, Option<&Value>),
) -> Option<String> {
    let entered = |(seed, view): (Option<u64>, Option<&Value>)| {
        seed == Some(u64::from(world_seed))
            && view.is_some_and(|view| {
                selected.is_some_and(|id| view["scenario"].as_str() == Some(id))
                    && !view["me"].is_null()
            })
    };
    if entered(recorded) && entered(replayed) {
        return None;
    }
    let label = |seed: Option<u64>| seed.map_or("missing".into(), |seed| seed.to_string());
    let scenario = |view: Option<&Value>| view.map_or(Value::Null, |view| view["scenario"].clone());
    Some(format!(
        "expected the declared New Game scenario {} with a player and world seed {world_seed}; recorded scenario {} seed {}, replayed scenario {} seed {}",
        selected.unwrap_or("<missing>"),
        scenario(recorded.1),
        label(recorded.0),
        scenario(replayed.1),
        label(replayed.0)
    ))
}

/// Drive the recording against a fresh game and compare the end.
pub fn replay(options: &ReplayOptions) -> Result<ExitCode, String> {
    let text = std::fs::read_to_string(&options.audit)
        .map_err(|error| format!("could not read {}: {error}", options.audit.display()))?;
    let recording = recording(&text)?;
    let root = paths::repo_root();
    let out = options.out.clone().unwrap_or_else(|| {
        options
            .audit
            .parent()
            .unwrap_or(Path::new("."))
            .join("replay")
    });
    let profile_dir = out.join("profile");
    std::fs::create_dir_all(&profile_dir)
        .map_err(|error| format!("could not create {}: {error}", out.display()))?;
    let bus = Bus::open(&out.join("audit.jsonl"), options.ui)?;
    bus.emit(BenchEvent::RunStart {
        target: recording.target.clone(),
        agent: "replay".into(),
        goal: format!("replay {}", options.audit.display()),
        seed: recording.seed,
        budget: json!({ "ticks": null, "turns": null, "deadline": null }),
        run_dir: out.display().to_string(),
    });
    let config = GameConfig {
        exe: game_exe()?,
        root,
        target: recording.target.clone(),
        seed: recording.seed,
        record: options.record.clone(),
        profile_dir,
        log_path: out.join("game.log"),
    };
    let mut game = GameProcess::spawn(&config)?;
    let held = std::collections::BTreeSet::new();
    let mut selected = None;
    let driven = (|| -> Result<(Option<Value>, Option<u64>), String> {
        let mut last = None;
        let mut seed = None;
        let mut first = true;
        for line in &recording.lines {
            bus.emit(BenchEvent::ChannelOut { line: line.clone() });
            game.send(line)?;
            let bare = line
                .as_object()
                .is_some_and(|object| object.len() == 1 && object.contains_key("tick"));
            if !bare {
                continue;
            }
            let timeout = if first { BOOT_TIMEOUT } else { STEP_TIMEOUT };
            first = false;
            let answer = game.read_answer(timeout)?;
            selected = answer.snapshot["diagnostics"]["new_game_scenario"]
                .as_str()
                .map(str::to_owned);
            let tick = line["tick"].as_u64().unwrap_or(0);
            seed = answer.snapshot["diagnostics"]["world_seed"].as_u64();
            let mut observation = condense(&answer.snapshot, &held, &[]);
            observation["tick"] = json!(tick);
            bus.emit(BenchEvent::ChannelIn {
                tick,
                observation: observation.clone(),
                raw: None,
                errors: answer.errors,
            });
            last = Some(observation);
        }
        Ok((last, seed))
    })();
    let closed = game.close();
    let (last, replayed_seed) = match (driven, closed) {
        (Ok(driven), Ok(())) => driven,
        (Ok((last, _)), Err(error)) => {
            bus.emit(BenchEvent::RunEnd {
                reason: Verdict::Mismatch.label().into(),
                score: json!({
                    "verdict": Verdict::Mismatch.label(),
                    "expected": recording.last.as_ref().map(fingerprint).unwrap_or(Value::Null),
                    "actual": last.as_ref().map(fingerprint).unwrap_or(Value::Null),
                    "error": error,
                }),
            });
            return Err(format!("game close failed: {error}"));
        }
        (Err(drive), Err(close)) => {
            return Err(format!(
                "replay failed: {drive}; game close failed: {close}"
            ));
        }
        (Err(error), Ok(())) => return Err(error),
    };
    let expected = recording
        .last
        .as_ref()
        .map(fingerprint)
        .unwrap_or(Value::Null);
    let actual = last.as_ref().map(fingerprint).unwrap_or(Value::Null);
    let identity_error = match &recording.target {
        PlayTarget::Scenario(_) => None,
        PlayTarget::NewGame { world_seed } => new_game_identity(
            *world_seed,
            selected.as_deref(),
            (recording.world_seed, recording.last.as_ref()),
            (replayed_seed, last.as_ref()),
        ),
    };
    let verdict = if identity_error.is_some() {
        Verdict::Mismatch
    } else {
        compare(&expected, &actual)
    };
    let reason = verdict.label();
    bus.emit(BenchEvent::RunEnd {
        reason: reason.into(),
        score: json!({ "verdict": reason, "expected": expected, "actual": actual }),
    });
    let movie = options
        .record
        .as_deref()
        .map(|frames| movie::report(&bus, frames, &out.join("audit.jsonl")))
        .transpose()?;
    println!("{}\n{reason}", out.display());
    if let Some(error) = identity_error {
        println!("{error}");
    }
    if verdict != Verdict::Match {
        println!("expected {expected}\nactual   {actual}");
    }
    if let Some(line) = movie {
        println!("{line}");
    }
    Ok(if verdict == Verdict::Mismatch {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::ScenarioTarget;

    #[test]
    fn a_recording_keeps_the_scenario_the_wire_and_the_last_view() {
        let text = [
            r#"{"t":0.0,"event":"run_start","target":{"Scenario":{"Id":"base/main_01_wake_up"}},"agent":"baseline","goal":"g","seed":7,"budget":{},"run_dir":"/r"}"#,
            r#"{"t":0.1,"event":"channel_out","line":{"tick":1}}"#,
            r#"{"t":0.2,"event":"channel_in","tick":1,"observation":{"tick":1,"me":null}}"#,
            r#"{"t":0.3,"event":"agent_text","text":"hi"}"#,
            r#"{"t":0.4,"event":"channel_out","line":{"tick":2,"input":"x","phase":"start"}}"#,
            r#"{"t":0.5,"event":"channel_out","line":{"tick":31}}"#,
            r#"{"t":0.6,"event":"channel_in","tick":31,"observation":{"me":{"position_m":[1,2,3]}}}"#,
        ]
        .join("\n");
        let recording = recording(&text).unwrap();
        assert_eq!(
            recording.target,
            PlayTarget::Scenario(ScenarioTarget::Id("base/main_01_wake_up".into()))
        );
        assert_eq!(recording.seed, Some(7));
        assert_eq!(recording.lines.len(), 3);
        let last = recording.last.unwrap();
        assert_eq!(last["me"]["position_m"], json!([1, 2, 3]));
        assert_eq!(last["tick"], 31);
        assert!(super::recording("").is_err());
    }

    #[test]
    fn a_replay_that_drifts_a_little_is_close_and_a_different_end_is_a_mismatch() {
        let end = |range: f64, wreck: bool, tick: u64| {
            json!({
                "tick": tick,
                "me": { "position_m": [0.0, 5.3, -1506.6], "health": { "current": 10260.0, "max": 10260.0 } },
                "contacts": [{ "code": "ENEMY-1", "distance_m": range, "wreck": wreck }],
                "outcome": { "kind": "Victory", "message": "" }
            })
        };
        assert_eq!(
            compare(&end(1111.8, true, 661), &end(1111.8, true, 661)),
            Verdict::Match
        );
        assert_eq!(
            compare(&end(1111.8, true, 661), &end(1150.0, true, 661)),
            Verdict::Close
        );
        assert_eq!(
            compare(&end(1111.8, true, 661), &end(1111.8, false, 661)),
            Verdict::Mismatch
        );
        assert_eq!(
            compare(&end(1111.8, true, 661), &end(1111.8, true, 691)),
            Verdict::Mismatch
        );
        assert_eq!(
            compare(&end(1111.8, true, 661), &end(2000.0, true, 661)),
            Verdict::Mismatch,
            "a contact that ended elsewhere"
        );
    }

    #[test]
    fn replay_refuses_a_different_new_game_seed_even_if_the_ship_matches() {
        let view = json!({"tick": 31, "scenario": "fixture/frontier",
            "me": {"position_m": [0, 0, 0], "health": {"current": 100}}, "contacts": [], "outcome": null});
        let both = |selected, recorded, replayed| {
            new_game_identity(
                42,
                selected,
                (recorded, Some(&view)),
                (replayed, Some(&view)),
            )
        };
        assert_eq!(both(Some("fixture/frontier"), Some(42), Some(42)), None);
        assert_eq!(
            both(Some("fixture/frontier"), Some(42), Some(43)).unwrap(),
            "expected the declared New Game scenario fixture/frontier with a player and world seed 42; recorded scenario \"fixture/frontier\" seed 42, replayed scenario \"fixture/frontier\" seed 43"
        );
        assert_eq!(
            both(Some("fixture/frontier"), None, Some(42)).unwrap(),
            "expected the declared New Game scenario fixture/frontier with a player and world seed 42; recorded scenario \"fixture/frontier\" seed missing, replayed scenario \"fixture/frontier\" seed 42"
        );
        assert!(both(Some("fixture/other"), Some(42), Some(42)).is_some());
        assert!(both(None, Some(42), Some(42)).is_some());
    }

    #[test]
    fn the_fingerprint_keeps_positions_health_and_the_outcome_only() {
        let print = fingerprint(&json!({
            "tick": 5,
            "me": { "position_m": [1, 2, 3], "health": { "current": 1, "max": 2 }, "speed_mps": 9 },
            "contacts": [{ "code": "ENEMY-1", "distance_m": 10, "wreck": false, "bearing_deg": [1, 2] }],
            "outcome": null
        }));
        assert_eq!(print["me"]["position_m"], json!([1, 2, 3]));
        assert!(print["me"].get("speed_mps").is_none());
        assert!(print["contacts"][0].get("bearing_deg").is_none());
    }
}
