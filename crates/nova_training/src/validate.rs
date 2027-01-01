//! Pure validation over authored lessons: the checks that decide whether a
//! lesson is well-formed, and whether the range its Practice button names is
//! really a practice range.
//!
//! PURE, and deliberately engine-free of the scenario crate: the caller hands
//! in the scenario ids it knows and which of them declare `role: Lesson`, so
//! the same function serves the offline `content lint` walk (which reads a mod
//! tree off disk) and the runtime bundle merge (which is the only place a
//! cross-mod reference is decidable at all).

use std::collections::HashSet;

use nova_input::prelude::{message_parts, MessagePart};

use crate::{
    body::lesson_blocks,
    catalog::{body_words, Lesson, LessonId, LessonMedia, LESSON_BODY_MAX_WORDS},
    facts::{wrap_note_lines, FIELD_NOTE_LINES, FIELD_NOTE_LINE_CHARS},
};

/// How bad a finding is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LessonSeverity {
    /// The lesson is not usable: the handbook must not offer it as authored.
    Error,
    /// Worth fixing, but the lesson still draws.
    Warn,
}

/// One finding about one lesson.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LessonIssue {
    /// How bad it is.
    pub severity: LessonSeverity,
    /// The lesson the finding is about - the key a report groups on.
    pub lesson: LessonId,
    /// The whole message, already naming the lesson.
    pub message: String,
}

impl LessonIssue {
    /// An Error-level finding.
    pub fn error(lesson: &str, message: String) -> Self {
        Self {
            severity: LessonSeverity::Error,
            lesson: lesson.to_string(),
            message,
        }
    }

    /// A Warn-level finding.
    pub fn warn(lesson: &str, message: String) -> Self {
        Self {
            severity: LessonSeverity::Warn,
            lesson: lesson.to_string(),
            message,
        }
    }
}

/// Lint one lesson against the scenarios the caller knows about.
///
/// `known_scenarios` is every registered scenario id (base plus every enabled
/// bundle); `practice_ranges` is the subset of those that declare
/// `role: Lesson`; `launchable` is every scenario a player can actually start,
/// which is everything that is not a menu backdrop. `is_key` says whether the
/// game has an action of that name. All four are the caller's, because none of
/// them is decidable from a lesson alone.
///
/// Checks:
/// - an empty id, title, body, wiki path or media alt text is an Error - a
///   required field that is present but blank draws a blank screen;
/// - a body over [`LESSON_BODY_MAX_WORDS`] is an Error: it teaches more than one
///   thing;
/// - a body with Markdown the handbook does not draw is an Error
///   ([`lesson_blocks`]): the page would show the marks;
/// - an action no part of the game has, in `actions` or in a key token of the
///   body, is an Error: the page would draw a key that does not exist;
/// - a loop with an empty grid, no frames, more frames than cells, or a
///   non-positive rate is an Error - all four play nothing;
/// - a `practice` naming a scenario no bundle provides is an Error, the same
///   class as a campaign's dangling member;
/// - a `practice` naming a scenario that is NOT a practice range is an Error:
///   a lesson hands off to a focused range built for it, and a Practice button
///   that launched a campaign chapter would be a lesson pretending to be one;
/// - a `proven_by` naming a scenario no bundle provides is an Error, and one
///   naming a menu BACKDROP is an Error: a lesson is proven by a flight the
///   player can be sent on, and scenery nobody launches would leave a lesson
///   that can never be completed;
/// - a duplicate inside `proven_by` is an Error - the same claim twice is an
///   authoring slip, not two ways to prove the lesson;
/// - a field note that does not wrap onto the slot's lines is an Error - the
///   loading screen cannot scroll, so a note over the box is a note that
///   pushes the panel around.
pub fn lint_lesson(
    lesson: &Lesson,
    known_scenarios: &HashSet<String>,
    practice_ranges: &HashSet<String>,
    launchable: &HashSet<String>,
    is_key: &dyn Fn(&str) -> bool,
) -> Vec<LessonIssue> {
    let id = lesson.id.as_str();
    let mut issues = Vec::new();

    for (field, value) in [
        ("id", id),
        ("title", lesson.title.as_str()),
        ("body", lesson.body.as_str()),
        ("wiki_path", lesson.wiki_path.as_str()),
        ("media alt text", lesson.media.alt()),
    ] {
        if value.trim().is_empty() {
            issues.push(LessonIssue::error(
                id,
                format!("lesson '{id}' has an empty {field}"),
            ));
        }
    }

    let words = body_words(&lesson.body);
    if words > LESSON_BODY_MAX_WORDS {
        issues.push(LessonIssue::error(
            id,
            format!(
                "lesson '{id}' spells {words} words, over the limit of {LESSON_BODY_MAX_WORDS}; \
                 a tip that needs more than that is two tips"
            ),
        ));
    }

    if let Err(why) = lesson_blocks(&lesson.body) {
        issues.push(LessonIssue::error(
            id,
            format!("lesson '{id}' has a body that {why}"),
        ));
    }

    let mut named: Vec<&str> = lesson.actions.iter().map(String::as_str).collect();
    match message_parts(&lesson.body) {
        Ok(parts) if parts.contains(&MessagePart::Goal) => issues.push(LessonIssue::error(
            id,
            format!("lesson '{id}' has a {{goal}} in its body; only a message gives an objective"),
        )),
        Ok(parts) => named.extend(parts.into_iter().filter_map(|part| match part {
            MessagePart::Key(action) => Some(action),
            _ => None,
        })),
        Err(why) => issues.push(LessonIssue::error(
            id,
            format!("lesson '{id}' has a body that {why}"),
        )),
    }
    for action in named {
        if !is_key(action) {
            issues.push(LessonIssue::error(
                id,
                format!(
                    "lesson '{id}' names the key of {action:?}, which is no action of the game"
                ),
            ));
        }
    }

    if let LessonMedia::Loop {
        columns,
        rows,
        frames,
        frames_per_second,
        ..
    } = &lesson.media
    {
        let cells = u64::from(*columns) * u64::from(*rows);
        if cells == 0 {
            issues.push(LessonIssue::error(
                id,
                format!("lesson '{id}' has a loop sheet with a {columns}x{rows} grid, which holds no frames"),
            ));
        } else if *frames == 0 {
            issues.push(LessonIssue::error(
                id,
                format!("lesson '{id}' has a loop sheet declaring 0 frames"),
            ));
        } else if u64::from(*frames) > cells {
            issues.push(LessonIssue::error(
                id,
                format!(
                    "lesson '{id}' has a loop sheet declaring {frames} frames, more than the \
                     {cells} its {columns}x{rows} grid holds"
                ),
            ));
        }
        if frames_per_second.is_nan() || *frames_per_second <= 0.0 {
            issues.push(LessonIssue::error(
                id,
                format!(
                    "lesson '{id}' has a loop sheet at {frames_per_second} frames per second, \
                     which never advances"
                ),
            ));
        }
    }

    for note in &lesson.field_notes {
        if wrap_note_lines(note).is_none() {
            issues.push(LessonIssue::error(
                id,
                format!(
                    "lesson '{id}' has a field note that does not fit {FIELD_NOTE_LINES} lines \
                     of {FIELD_NOTE_LINE_CHARS}: {note:?}"
                ),
            ));
        }
    }

    if let Some(scenario) = &lesson.practice {
        if !known_scenarios.contains(scenario) {
            issues.push(LessonIssue::error(
                id,
                format!(
                    "lesson '{id}' practises in scenario '{scenario}', which no bundle provides"
                ),
            ));
        } else if !practice_ranges.contains(scenario) {
            issues.push(LessonIssue::error(
                id,
                format!(
                    "lesson '{id}' practises in scenario '{scenario}', which is not a practice \
                     range; a lesson hands off to a focused scenario authored for it - declare \
                     that scenario `role: Lesson`"
                ),
            ));
        }
    }

    // What may claim this lesson. Unlike `practice`, a CHAPTER is welcome here:
    // one flight of a story can prove several lessons at once.
    let mut seen: HashSet<&str> = HashSet::new();
    for scenario in &lesson.proven_by {
        if !seen.insert(scenario.as_str()) {
            issues.push(LessonIssue::error(
                id,
                format!("lesson '{id}' names scenario '{scenario}' twice in `proven_by`"),
            ));
            continue;
        }
        if !known_scenarios.contains(scenario) {
            issues.push(LessonIssue::error(
                id,
                format!(
                    "lesson '{id}' is proven by scenario '{scenario}', which no bundle provides"
                ),
            ));
        } else if !launchable.contains(scenario) {
            issues.push(LessonIssue::error(
                id,
                format!(
                    "lesson '{id}' is proven by scenario '{scenario}', which is a menu backdrop; \
                     a lesson is proven by a flight the player can be sent on, and nothing \
                     launches scenery"
                ),
            ));
        }
    }

    issues
}

/// [`lint_lesson`] over a whole set.
pub fn lint_lessons<'a>(
    lessons: impl IntoIterator<Item = &'a Lesson>,
    known_scenarios: &HashSet<String>,
    practice_ranges: &HashSet<String>,
    launchable: &HashSet<String>,
    is_key: &dyn Fn(&str) -> bool,
) -> Vec<LessonIssue> {
    lessons
        .into_iter()
        .flat_map(|lesson| {
            lint_lesson(lesson, known_scenarios, practice_ranges, launchable, is_key)
        })
        .collect()
}

/// The one thing only a SET can answer: a practice range nothing sends the
/// player to.
///
/// `owned` is the ranges the caller is answerable for - the merge judges every
/// installed range, and the offline walk judges the ones each bundle ships -
/// while `lessons` is every lesson that could reach them, because a mod's
/// lesson may practise in a base range. The two sets are separate for exactly
/// that reason: a caller that judged base's ranges against its own lessons
/// would report every base range as unreachable.
///
/// A Warn rather than an Error - an unreachable range costs a load nobody
/// pays, and a mod may ship one ahead of the lesson that uses it - but it is
/// almost always a renamed id.
pub fn unused_practice_ranges<'a>(
    lessons: impl IntoIterator<Item = &'a Lesson>,
    owned: &HashSet<String>,
) -> Vec<LessonIssue> {
    let practised: HashSet<&str> = lessons
        .into_iter()
        .filter_map(|lesson| lesson.practice.as_deref())
        .collect();
    let mut orphans: Vec<&String> = owned
        .iter()
        .filter(|range| !practised.contains(range.as_str()))
        .collect();
    orphans.sort();
    orphans
        .into_iter()
        .map(|range| {
            LessonIssue::warn(
                range,
                format!(
                    "scenario '{range}' declares `role: Lesson` but no lesson practises in it; \
                     the Scenarios picker renders no row for one, so nothing can reach it"
                ),
            )
        })
        .collect()
}
