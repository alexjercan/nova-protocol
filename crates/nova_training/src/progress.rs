//! What the player has done with the handbook: which lessons they have READ
//! and which ones a real outcome has PROVEN.

use std::collections::BTreeSet;

use bevy::prelude::*;

use crate::catalog::{Lesson, LessonId};

/// The player's handbook record.
///
/// Two SETS, not one flag with two meanings. Opening a page is the only thing
/// reading a page can claim, so it writes [`Self::viewed`]; a scenario outcome
/// or a practice assertion is what writes [`Self::completed`]. The player sees
/// one state, [`Self::is_done`], and the lesson decides which set answers it.
///
/// Sets are `BTreeSet<LessonId>`: an explicit id list, ordered, so a persisted
/// record round-trips byte-for-byte and an unknown id is a value somebody can
/// look at rather than a bit position. `nova_menu`'s `TrainingProgressPlugin`
/// owns persistence; nothing here writes a file.
///
/// What the player ANSWERED is not in here. Whether the menu still offers
/// the first mission is a menu setting (`nova_menu`'s `TrainingPromptSetting`),
/// kept with the other things the player switched, rather than a flag riding
/// along with what they have learned.
#[derive(Resource, Default, Debug, Clone, PartialEq, Eq)]
pub struct TrainingProgress {
    viewed: BTreeSet<LessonId>,
    completed: BTreeSet<LessonId>,
}

impl TrainingProgress {
    /// A record seeded with these ids. `completed` implies viewed, the same
    /// rule [`Self::mark_completed`] enforces, so a hand-written or migrated
    /// record cannot describe a lesson proven but unread.
    pub fn seeded(
        viewed: impl IntoIterator<Item = LessonId>,
        completed: impl IntoIterator<Item = LessonId>,
    ) -> Self {
        let mut progress = Self::default();
        for id in viewed {
            progress.mark_viewed(&id);
        }
        for id in completed {
            progress.mark_completed(&id);
        }
        progress
    }

    /// Record that the player opened this lesson. `true` when that was news.
    pub fn mark_viewed(&mut self, id: &str) -> bool {
        self.viewed.insert(id.to_string())
    }

    /// Record that an outcome PROVED this lesson. `true` when that was news.
    ///
    /// Also marks it viewed: there is no way to prove a lesson without having
    /// been shown it.
    pub fn mark_completed(&mut self, id: &str) -> bool {
        self.viewed.insert(id.to_string());
        self.completed.insert(id.to_string())
    }

    /// Whether the handbook marks this lesson `done`.
    ///
    /// A lesson that a scenario proves is done only when that outcome came: a
    /// player who only read it has not done it. A lesson that nothing proves is
    /// done when it was read.
    pub fn is_done(&self, lesson: &Lesson) -> bool {
        if lesson.proven_by.is_empty() {
            self.is_viewed(&lesson.id)
        } else {
            self.is_completed(&lesson.id)
        }
    }

    /// Whether the player opened this lesson.
    pub fn is_viewed(&self, id: &str) -> bool {
        self.viewed.contains(id)
    }

    /// Whether an outcome proved this lesson.
    pub fn is_completed(&self, id: &str) -> bool {
        self.completed.contains(id)
    }

    /// Every viewed id, in order.
    pub fn viewed(&self) -> impl Iterator<Item = &LessonId> {
        self.viewed.iter()
    }

    /// Every completed id, in order.
    pub fn completed(&self) -> impl Iterator<Item = &LessonId> {
        self.completed.iter()
    }
}

#[cfg(test)]
mod tests {
    use nova_gameplay::prelude::AssetRef;

    use super::*;
    use crate::catalog::{LessonCategory, LessonMedia};

    fn lesson(proven_by: &[&str]) -> Lesson {
        Lesson {
            id: "start".to_string(),
            category: LessonCategory::StartHere,
            order: 0,
            title: "start".to_string(),
            media: LessonMedia::Image {
                image: AssetRef::from("self://training/x.png"),
                alt: "a still".to_string(),
            },
            body: "body".to_string(),
            actions: vec![],
            wiki_path: "wiki/".to_string(),
            practice: None,
            proven_by: proven_by.iter().map(|id| (*id).to_string()).collect(),
            field_notes: vec![],
        }
    }

    #[test]
    fn a_lesson_nothing_proves_is_done_when_it_is_read() {
        let mut progress = TrainingProgress::default();
        assert!(!progress.is_done(&lesson(&[])));
        progress.mark_viewed("start");
        assert!(progress.is_done(&lesson(&[])));
    }

    #[test]
    fn a_practice_lesson_is_done_only_when_an_outcome_proved_it() {
        let mut progress = TrainingProgress::default();
        progress.mark_viewed("start");
        assert!(!progress.is_done(&lesson(&["range"])));
        progress.mark_completed("start");
        assert!(progress.is_done(&lesson(&["range"])));
    }

    #[test]
    fn marking_the_same_lesson_twice_is_not_news() {
        let mut progress = TrainingProgress::default();
        assert!(progress.mark_viewed("start"));
        assert!(!progress.mark_viewed("start"));
        assert!(progress.mark_completed("start"));
        assert!(!progress.mark_completed("start"));
    }
}
