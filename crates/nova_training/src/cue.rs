//! The order lesson cues show in during a run: which lessons the run cued,
//! the one on the card, and the ones that wait for it.
//!
//! PURE: the detectors and the card live in `nova_menu`'s `LessonCuePlugin`,
//! which feeds this queue each [`LessonSignalType`] it sees and the seconds
//! the card stood on screen. Keeping the rules here keeps them testable
//! without an app.

use std::collections::{BTreeSet, VecDeque};

use bevy::prelude::*;

use crate::{
    catalog::{LessonId, LessonSignalType, TrainingCatalog},
    progress::{LessonStatus, TrainingProgress},
};

/// How long a cue card stands on screen before it steps aside for the next
/// one, in seconds of the card on screen. Long enough to read the card and
/// use the verb; a lesson the player did not use stays in the handbook.
pub const CUE_SHOW_SECS: f32 = 90.0;

/// How long a completed cue card stays up with its `done` tag, in seconds of
/// the card on screen.
pub const CUE_DONE_HOLD_SECS: f32 = 3.0;

/// The lesson on the cue card.
#[derive(Clone, Debug, PartialEq)]
pub struct ShowingCue {
    /// The lesson.
    pub lesson: LessonId,
    /// Seconds the card stood on screen.
    pub shown_secs: f32,
    /// Seconds on screen since the lesson completed, while it is completed.
    pub done_secs: Option<f32>,
}

impl ShowingCue {
    /// Whether the card has stood its time.
    fn is_spent(&self) -> bool {
        match self.done_secs {
            Some(done) => done >= CUE_DONE_HOLD_SECS,
            None => self.shown_secs >= CUE_SHOW_SECS,
        }
    }
}

/// The run's lesson cues.
///
/// A lesson is CUED the first time its `shown_on` fires in a run, unless it
/// is completed already. A cued lesson waits its turn and then shows on the
/// card, one at a time, oldest first, and showing marks it read. Its
/// `done_on` completes it once it is cued, on the card or still waiting; a
/// waiting lesson that completes leaves the queue without showing. A
/// lesson's `done_on` before its `shown_on` completes nothing: a docked
/// start or a Load does not prove the dock it restores.
#[derive(Resource, Default, Debug, Clone, PartialEq)]
pub struct LessonCueQueue {
    cued: BTreeSet<LessonId>,
    waiting: VecDeque<LessonId>,
    showing: Option<ShowingCue>,
}

impl LessonCueQueue {
    /// Apply one signal: complete every cued lesson it is the `done_on` of,
    /// then cue every lesson it is the `shown_on` of. Returns the lessons it
    /// completed.
    pub fn signal(
        &mut self,
        signal: LessonSignalType,
        catalog: &TrainingCatalog,
        progress: &mut TrainingProgress,
    ) -> Vec<LessonId> {
        let mut completed = Vec::new();
        for lesson in catalog.lessons() {
            let Some(cue) = lesson.cue else {
                continue;
            };
            if cue.done_on == signal
                && self.cued.contains(&lesson.id)
                && progress.mark_completed(&lesson.id)
            {
                completed.push(lesson.id.clone());
                match &mut self.showing {
                    Some(showing) if showing.lesson == lesson.id => {
                        showing.done_secs.get_or_insert(0.0);
                    }
                    _ => self.waiting.retain(|id| *id != lesson.id),
                }
            }
            if cue.shown_on == signal
                && progress.status(&lesson.id) != LessonStatus::Completed
                && self.cued.insert(lesson.id.clone())
            {
                self.waiting.push_back(lesson.id.clone());
            }
        }
        completed
    }

    /// Advance the card by `secs` of time. A hidden card does not age and
    /// does not take the next lesson, so a cue is never spent off screen.
    /// When the card is free, the oldest waiting lesson takes it and is
    /// marked read.
    pub fn advance(&mut self, secs: f32, visible: bool, progress: &mut TrainingProgress) {
        if !visible {
            return;
        }
        if let Some(showing) = &mut self.showing {
            showing.shown_secs += secs;
            if let Some(done) = &mut showing.done_secs {
                *done += secs;
            }
            if showing.is_spent() {
                self.showing = None;
            }
        }
        if self.showing.is_none() {
            if let Some(lesson) = self.waiting.pop_front() {
                progress.mark_viewed(&lesson);
                self.showing = Some(ShowingCue {
                    lesson,
                    shown_secs: 0.0,
                    done_secs: None,
                });
            }
        }
    }

    /// The lesson on the card, if any.
    pub fn showing(&self) -> Option<&ShowingCue> {
        self.showing.as_ref()
    }

    /// The lessons that wait for the card, oldest first.
    pub fn waiting(&self) -> impl Iterator<Item = &LessonId> {
        self.waiting.iter()
    }

    /// Whether the run cued `lesson`.
    pub fn is_cued(&self, lesson: &str) -> bool {
        self.cued.contains(lesson)
    }

    /// Forget the run: a new run cues every lesson again.
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use nova_gameplay::prelude::AssetRef;
    use LessonSignalType::{
        FleetJoined, FleetOrdered, JobAccepted, JobBoardDocked, JobDone, StationDocked,
        StationLocked,
    };

    use super::*;
    use crate::catalog::{Lesson, LessonCategory, LessonCue, LessonMedia};

    fn cued(id: &str, order: i32, shown_on: LessonSignalType, done_on: LessonSignalType) -> Lesson {
        Lesson {
            id: id.to_string(),
            category: LessonCategory::OpenWorld,
            order,
            title: id.to_string(),
            media: LessonMedia::Image {
                image: AssetRef::from("self://training/x.webp"),
                alt: "a still".to_string(),
            },
            body: "body".to_string(),
            actions: vec![],
            wiki_path: "wiki/".to_string(),
            practice: None,
            proven_by: vec![],
            cue: Some(LessonCue { shown_on, done_on }),
            field_notes: vec![],
        }
    }

    /// A dock lesson, a take-a-job lesson and a fleet lesson.
    fn catalog() -> TrainingCatalog {
        TrainingCatalog::new([
            cued("dock", 10, StationLocked, StationDocked),
            cued("jobs", 20, JobBoardDocked, JobAccepted),
            cued("fleet", 30, FleetJoined, FleetOrdered),
        ])
    }

    fn showing(queue: &LessonCueQueue) -> Option<&str> {
        queue.showing().map(|cue| cue.lesson.as_str())
    }

    #[test]
    fn a_shown_on_signal_puts_its_lesson_on_the_card_and_marks_it_read() {
        let (catalog, mut progress, mut queue) = (
            catalog(),
            TrainingProgress::default(),
            LessonCueQueue::default(),
        );
        queue.signal(StationLocked, &catalog, &mut progress);
        assert_eq!(showing(&queue), None, "the card takes a lesson on advance");
        queue.advance(0.0, true, &mut progress);
        assert_eq!(showing(&queue), Some("dock"));
        assert_eq!(progress.status("dock"), LessonStatus::Viewed);
    }

    #[test]
    fn a_done_on_signal_completes_only_a_lesson_the_run_cued() {
        let (catalog, mut progress, mut queue) = (
            catalog(),
            TrainingProgress::default(),
            LessonCueQueue::default(),
        );
        assert!(queue
            .signal(StationDocked, &catalog, &mut progress)
            .is_empty());
        assert_eq!(progress.status("dock"), LessonStatus::New);
        queue.signal(StationLocked, &catalog, &mut progress);
        queue.advance(0.0, true, &mut progress);
        assert_eq!(
            queue.signal(StationDocked, &catalog, &mut progress),
            vec!["dock".to_string()]
        );
        assert_eq!(progress.status("dock"), LessonStatus::Completed);
    }

    /// The card holds its `done` tag for the hold, then takes the next
    /// waiting lesson.
    #[test]
    fn a_completed_card_holds_its_done_tag_then_takes_the_next_lesson() {
        let (catalog, mut progress, mut queue) = (
            catalog(),
            TrainingProgress::default(),
            LessonCueQueue::default(),
        );
        queue.signal(StationLocked, &catalog, &mut progress);
        queue.signal(FleetJoined, &catalog, &mut progress);
        queue.advance(0.0, true, &mut progress);
        queue.signal(StationDocked, &catalog, &mut progress);
        queue.advance(CUE_DONE_HOLD_SECS * 0.5, true, &mut progress);
        assert_eq!(showing(&queue), Some("dock"));
        assert!(queue.showing().is_some_and(|cue| cue.done_secs.is_some()));
        queue.advance(CUE_DONE_HOLD_SECS, true, &mut progress);
        assert_eq!(showing(&queue), Some("fleet"));
    }

    #[test]
    fn cards_show_one_at_a_time_oldest_first() {
        let (catalog, mut progress, mut queue) = (
            catalog(),
            TrainingProgress::default(),
            LessonCueQueue::default(),
        );
        queue.signal(FleetJoined, &catalog, &mut progress);
        queue.signal(StationLocked, &catalog, &mut progress);
        queue.advance(0.0, true, &mut progress);
        assert_eq!(showing(&queue), Some("fleet"));
        assert_eq!(queue.waiting().collect::<Vec<_>>(), ["dock"]);
        assert_eq!(progress.status("dock"), LessonStatus::New);
        queue.advance(CUE_SHOW_SECS, true, &mut progress);
        assert_eq!(showing(&queue), Some("dock"));
        assert_eq!(
            progress.status("fleet"),
            LessonStatus::Viewed,
            "a spent card is not done"
        );
    }

    /// A lesson the player uses while it waits completes and never shows.
    #[test]
    fn a_waiting_lesson_that_completes_leaves_the_queue() {
        let (catalog, mut progress, mut queue) = (
            catalog(),
            TrainingProgress::default(),
            LessonCueQueue::default(),
        );
        queue.signal(StationLocked, &catalog, &mut progress);
        queue.advance(0.0, true, &mut progress);
        queue.signal(FleetJoined, &catalog, &mut progress);
        queue.signal(FleetOrdered, &catalog, &mut progress);
        assert_eq!(progress.status("fleet"), LessonStatus::Completed);
        assert_eq!(queue.waiting().count(), 0);
    }

    #[test]
    fn a_completed_lesson_and_a_cued_one_are_never_cued_again() {
        let catalog = catalog();
        let mut progress = TrainingProgress::seeded([], ["dock".to_string()]);
        let mut queue = LessonCueQueue::default();
        queue.signal(StationLocked, &catalog, &mut progress);
        assert!(!queue.is_cued("dock"));
        queue.signal(FleetJoined, &catalog, &mut progress);
        queue.advance(CUE_SHOW_SECS, true, &mut progress);
        queue.advance(CUE_SHOW_SECS, true, &mut progress);
        queue.signal(FleetJoined, &catalog, &mut progress);
        queue.advance(0.0, true, &mut progress);
        assert_eq!(showing(&queue), None, "fleet was cued once this run");
    }

    /// A hidden card neither ages nor takes a lesson.
    #[test]
    fn a_hidden_card_does_not_age() {
        let (catalog, mut progress, mut queue) = (
            catalog(),
            TrainingProgress::default(),
            LessonCueQueue::default(),
        );
        queue.signal(StationLocked, &catalog, &mut progress);
        queue.advance(CUE_SHOW_SECS, false, &mut progress);
        assert_eq!(showing(&queue), None);
        assert_eq!(progress.status("dock"), LessonStatus::New);
        queue.advance(0.0, true, &mut progress);
        queue.advance(CUE_SHOW_SECS * 2.0, false, &mut progress);
        assert!(queue.showing().is_some_and(|cue| cue.shown_secs == 0.0));
    }

    #[test]
    fn one_signal_completes_one_lesson_and_cues_the_next() {
        let catalog = TrainingCatalog::new([
            cued("take", 10, JobBoardDocked, JobAccepted),
            cued("target", 20, JobAccepted, JobDone),
        ]);
        let (mut progress, mut queue) = (TrainingProgress::default(), LessonCueQueue::default());
        queue.signal(JobBoardDocked, &catalog, &mut progress);
        queue.advance(0.0, true, &mut progress);
        queue.signal(JobAccepted, &catalog, &mut progress);
        assert_eq!(progress.status("take"), LessonStatus::Completed);
        assert_eq!(queue.waiting().collect::<Vec<_>>(), ["target"]);
    }
}
