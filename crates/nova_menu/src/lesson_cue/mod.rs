//! Open-world lesson cues: the detectors that turn play into
//! [`LessonSignalType`]s, the run's [`LessonCueQueue`], and the card that
//! shows the lesson on screen.
//!
//! A lesson with a `cue` shows on the card the first time its `shown_on`
//! fires in a run and completes when its `done_on` fires after that (see
//! [`LessonCueQueue`] for the rules). The detectors read events and state the
//! owning crates already raise, so no owner learns about lessons. Signals
//! count only while an [`OpenWorldSession`] stands: a written scenario
//! teaches through its own script, and its stations and jobs cue nothing.
//!
//! [`LessonCueSystems`] order the three steps in `Update`: `Detect` writes
//! [`LessonSignal`]s, `Apply` feeds them to the queue, `Card` ages the card
//! and redraws it. Observer detectors write in the frame their event fires,
//! so `Apply` reads them that frame or the next.
//!
//! `NovaMenuPlugin` adds [`LessonCuePlugin`]; a slim app adds it beside
//! `TrainingProgressPlugin`, which owns the record it writes.

mod card;
mod detect;

#[cfg(test)]
mod tests;

use bevy::prelude::*;
pub use card::{LessonCueCard, LESSON_CUE_CARD_NAME, LESSON_CUE_DONE_NAME};
use nova_gameplay::prelude::*;
use nova_scenario::prelude::OpenWorldSession;
use nova_training::prelude::*;
use nova_world_base::prelude::{FleetOrderCommand, StationLedgerCommand};

/// One fact of play a lesson cue may wait for, raised by a detector.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct LessonSignal(pub LessonSignalType);

/// The lesson cue steps, in `Update`, in this order.
#[derive(SystemSet, Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LessonCueSystems {
    /// The state detectors write [`LessonSignal`]s.
    Detect,
    /// The signals reach the [`LessonCueQueue`].
    Apply,
    /// The card ages and redraws.
    Card,
}

/// Adds the lesson cue detectors, the queue and the card. Needs
/// `TrainingProgressPlugin` for the record and a `TrainingCatalog`.
pub struct LessonCuePlugin;

impl Plugin for LessonCuePlugin {
    fn build(&self, app: &mut App) {
        app.add_message::<LessonSignal>();
        // The commands the detectors read. Each owner registers its own in
        // the full game; registering here too lets a slim app stand without
        // that owner, and `add_message` keeps the first registration.
        app.add_message::<StationLedgerCommand>();
        app.add_message::<FleetOrderCommand>();
        app.add_message::<HireContractCommand>();
        app.init_resource::<LessonCueQueue>();
        app.init_resource::<detect::LessonCueWatch>();
        app.init_resource::<card::LessonCueDrawn>();
        app.configure_sets(
            Update,
            (
                LessonCueSystems::Detect,
                LessonCueSystems::Apply,
                LessonCueSystems::Card,
            )
                .chain()
                .run_if(in_state(GameStates::Playing)),
        );
        detect::add_detectors(app);
        app.add_systems(Update, apply_lesson_signals.in_set(LessonCueSystems::Apply));
        card::add_card(app);
        app.add_systems(OnExit(GameStates::Playing), forget_the_run);
    }
}

/// Feed this frame's signals to the queue. Off the open world the signals
/// are read and dropped.
pub(crate) fn apply_lesson_signals(
    mut signals: MessageReader<LessonSignal>,
    session: Option<Res<OpenWorldSession>>,
    catalog: Option<Res<TrainingCatalog>>,
    mut progress: ResMut<TrainingProgress>,
    mut queue: ResMut<LessonCueQueue>,
) {
    let (Some(_), Some(catalog)) = (session, catalog) else {
        signals.clear();
        return;
    };
    for LessonSignal(signal) in signals.read().copied() {
        let before: Vec<LessonId> = queue.waiting().cloned().collect();
        for lesson in queue.signal(signal, &catalog, &mut progress) {
            info!("lesson cue: '{lesson}' done on {signal:?}");
        }
        for lesson in queue.waiting().filter(|id| !before.contains(id)) {
            info!("lesson cue: '{lesson}' cued on {signal:?}");
        }
    }
}

/// A run that ends takes its cues with it: the next run cues every lesson
/// that is not completed again.
fn forget_the_run(mut queue: ResMut<LessonCueQueue>, mut watch: ResMut<detect::LessonCueWatch>) {
    queue.clear();
    *watch = detect::LessonCueWatch::default();
}
