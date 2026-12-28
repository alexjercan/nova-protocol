//! The base game's training handbook: the lessons the Lessons screen draws,
//! authored here and shipped as content like everything else.
//!
//! One lesson is one screen - a demonstration, a few lines, the actions it
//! names, a path into the player wiki, and sometimes somewhere to fly. The
//! handbook is the CONDENSED companion: the complete manual is the wiki, and
//! every lesson links into it rather than restating it.
//!
//! Four rules hold this file together:
//!
//! - A lesson never spells a key. Its text holds a token (`{key:free_look}`),
//!   and the screen draws the icon of the player's own binding there.
//! - A lesson practises in a RANGE, never in a chapter. `practice` may only
//!   name a `role: Lesson` scenario (`super::scenarios::practice`), which is
//!   what keeps the Practice button from dropping a reader into an hour of
//!   campaign. A lesson with nothing focused to fly carries `practice: None`
//!   rather than the nearest approximation.
//! - A `wiki_path` names a page the manual actually ships, with the anchor of
//!   the heading that carries the claim wherever there is one.
//!   `crates/nova_authoring/tests/lesson_wiki_links.rs` resolves every one of
//!   them against `web/src/`, so a renamed page or a retitled heading fails
//!   there instead of dead-ending a reader.
//! - A claim is written ONCE. A `field_notes` entry is the same fact the
//!   lesson teaches, cut to the two lines the menu card and the loading slot
//!   draw, and it carries its lesson with it so the card can open it.
//!
//! `order` is explicit and spaced by ten, so a lesson can be slipped between
//! two others (or by a mod) without renumbering the file.

use nova_training::prelude::{Lesson, LessonCategory, LessonMedia};

mod advanced_combat;
mod advanced_flight;
mod basic_flight;
mod combat;
mod hull;
mod inventory;
mod map_and_jobs;
mod mining;
mod open_world;
mod settings;
mod shipbuilding;
mod start;

/// Where a lesson's demonstration lives inside the base bundle. Listed in
/// `assets/base/base.bundle.ron` like every other base resource, so the
/// content gate can prove each one exists and a mod can reuse one through
/// `dep://base/training/<id>.webp`.
///
/// WEBP, not PNG. The pane draws a demonstration at its own width - about 900
/// logical pixels at a 1920 window - so a cell has to carry that many pixels
/// or the screen shows an upscale. At that size a lossless sheet of captured
/// footage is megabytes; the same sheet as WebP is a tenth of it. `nova_menu`
/// turns the decoder on (`bevy/webp`), and nothing else in the pipeline cares
/// which codec a demonstration arrives in.
fn media_path(id: &str) -> String {
    format!("self://training/{id}.webp")
}

/// A still frame.
fn still(id: &str, alt: &str) -> LessonMedia {
    LessonMedia::Image {
        image: media_path(id).into(),
        alt: alt.to_string(),
    }
}

/// A looping demonstration, as a sprite sheet.
///
/// One grid for every loop in the base handbook: 20 frames in a 4x5 sheet at
/// 10 fps, which is TWO SECONDS of motion. The grid is authored rather than
/// inferred because a sheet is just an image - nothing in the file says where
/// the cells are, and a guess would silently cut the frames wrong.
///
/// Two seconds, not one, because a demonstration has to show a THING HAPPEN.
/// One second is enough for a camera to drift over a pose, and not enough to
/// press a key, watch the lock charge and see the bracket land - which is the
/// only reason the loop is there. 10 fps rather than 12 keeps the sheet inside
/// the texture size every target supports.
///
/// Captured footage fills those cells at 960x540 each, so a 3840x2700 sheet -
/// one screen pixel per cell pixel at a 1920 window. A lesson still on
/// placeholder art carries a smaller sheet on the same grid; the cell size
/// follows the file.
fn looping(id: &str, alt: &str) -> LessonMedia {
    LessonMedia::Loop {
        sheet: media_path(id).into(),
        columns: 4,
        rows: 5,
        frames: 20,
        frames_per_second: 10.0,
        alt: alt.to_string(),
    }
}

/// One lesson. Every field is spelled at every call site on purpose: a missing
/// demonstration or a missing wiki path is visible in the table below rather
/// than defaulted in silence.
#[expect(
    clippy::too_many_arguments,
    reason = "one argument per authored field; a struct literal per lesson would be longer and \
              hide nothing"
)]
fn lesson(
    id: &str,
    category: LessonCategory,
    order: i32,
    title: &str,
    media: LessonMedia,
    body: &str,
    actions: &[&str],
    wiki_path: &str,
    practice: Option<&str>,
    proven_by: &[&str],
    field_notes: &[&str],
) -> Lesson {
    Lesson {
        id: id.to_string(),
        category,
        order,
        title: title.to_string(),
        media,
        body: body.to_string(),
        actions: actions.iter().map(|action| (*action).to_string()).collect(),
        wiki_path: wiki_path.to_string(),
        practice: practice.map(str::to_string),
        proven_by: proven_by.iter().map(|id| (*id).to_string()).collect(),
        field_notes: field_notes.iter().map(|n| (*n).to_string()).collect(),
    }
}

/// A lesson with nothing to fly: a picture and some words.
#[expect(
    clippy::too_many_arguments,
    reason = "one argument per authored field, the same table as `lesson`"
)]
fn slide(
    id: &str,
    category: LessonCategory,
    order: i32,
    title: &str,
    media: LessonMedia,
    body: &str,
    wiki_path: &str,
    field_notes: &[&str],
) -> Lesson {
    lesson(
        id,
        category,
        order,
        title,
        media,
        body,
        &[],
        wiki_path,
        None,
        &[],
        field_notes,
    )
}

/// A lesson with a practice level of its own. To win that level completes it.
#[expect(
    clippy::too_many_arguments,
    reason = "one argument per authored field, the same table as `lesson`"
)]
fn drill(
    id: &str,
    category: LessonCategory,
    order: i32,
    title: &str,
    media: LessonMedia,
    body: &str,
    wiki_path: &str,
    practice: &str,
    field_notes: &[&str],
) -> Lesson {
    lesson(
        id,
        category,
        order,
        title,
        media,
        body,
        &[],
        wiki_path,
        Some(practice),
        &[practice],
        field_notes,
    )
}

/// The base game's shipped lessons, in learning order.
pub(crate) fn lesson_catalog() -> Vec<Lesson> {
    start::lessons()
        .into_iter()
        .chain(basic_flight::lessons())
        .chain(advanced_flight::lessons())
        .chain(mining::lessons())
        .chain(combat::lessons())
        .chain(advanced_combat::lessons())
        .chain(shipbuilding::lessons())
        .chain(map_and_jobs::lessons())
        .chain(inventory::lessons())
        .chain(hull::lessons())
        .chain(open_world::lessons())
        .chain(settings::lessons())
        .collect()
}

#[cfg(test)]
mod tests {
    use nova_training::prelude::boot_field_notes;

    use super::*;

    /// The boot notes are compiled apart from the lessons, so nothing else
    /// notices when the lesson they quote is renamed.
    #[test]
    fn every_boot_note_quotes_a_lesson_of_the_base_handbook() {
        let lessons = lesson_catalog();
        for note in boot_field_notes() {
            assert!(
                lessons
                    .iter()
                    .any(|lesson| Some(&lesson.id) == note.lesson.as_ref()),
                "`{}` quotes {:?}, which the base handbook does not have",
                note.id,
                note.lesson
            );
        }
    }
}
