//! What the HUD does when the objectives change. This module diffs
//! [`GameObjectives`] by id each time it changes.
//!
//! - A completed objective plays `UiSfx::ObjectiveComplete`. It draws nothing:
//!   the next line of the story says what comes now.
//! - A new objective that a spoken line gives ([`StoryLine::objective`]) makes
//!   no sound of its own. The dialogue box shows it in gold, with the sound of
//!   a line.
//! - Any other new objective shows as a notice in the same place
//!   ([`HudNotice::objective`]). A handoff keeps the completion sound. An
//!   objective added by itself has its own sound.
//!
//! The Comms tab lists every objective. GameObjectives is write-on-diff
//! (nova_scenario's state_to_world), so `resource_changed` here means a REAL
//! change, not the per-frame pulse.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;

#[cfg(doc)]
use super::comms_panel::StoryLine;
use super::{
    comms_panel::StoryFeed,
    hud_notice::{HudNotice, HudNoticeCueType},
};

/// `ObjectiveFeedbackPlugin`.
pub mod prelude {
    pub use super::ObjectiveFeedbackPlugin;
}

/// Answers each [`GameObjectives`] change: one chime for completions, and a
/// [`HudNotice`] for each new objective that nobody says.
///
/// Registers [`HudNotice`] and [`StoryFeed`], and runs
/// `objective_change_feedback` in Update within [`super::NovaHudSystems`].
#[derive(Default)]
pub struct ObjectiveFeedbackPlugin;

impl Plugin for ObjectiveFeedbackPlugin {
    fn build(&self, app: &mut App) {
        trace!("ObjectiveFeedbackPlugin: build");

        // Owned by `HudNoticePlugin` and `CommsPanelPlugin`; registered here as
        // well so the feedback stands alone. A second registration is a no-op.
        app.add_message::<HudNotice>();
        app.init_resource::<StoryFeed>();
        app.add_systems(
            Update,
            objective_change_feedback
                .run_if(resource_changed::<GameObjectives>)
                .in_set(super::NovaHudSystems),
        );
    }
}

/// Diff the objective ids against the previous list. The snapshot starts empty,
/// so a scenario's opening objective is new. A Load of a saved world takes the
/// restored list as heard ([`ClockFreeze::is_resuming`]).
fn objective_change_feedback(
    mut commands: Commands,
    mut notices: MessageWriter<HudNotice>,
    objectives: Res<GameObjectives>,
    feed: Res<StoryFeed>,
    freeze: Option<Res<ClockFreeze>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut snapshot: Local<Vec<String>>,
) {
    let before = std::mem::replace(
        &mut *snapshot,
        objectives
            .objectives
            .iter()
            .map(|objective| objective.id.clone())
            .collect(),
    );
    // A transition to an EMPTY list is scenario teardown (death restart, quit
    // to menu - NovaEventWorld.clear() empties the resource), not a sweep of
    // completions: dying must not play the success chime. Mid-scenario the list
    // never empties - a chapter's final handler completes its last beat and
    // posts "done" in one action list.
    if snapshot.is_empty() || ClockFreeze::is_resuming(freeze.as_deref()) {
        return;
    }

    let completed = before.iter().any(|id| !snapshot.contains(id));
    if let (true, Some(bank)) = (completed, &bank) {
        commands.trigger(PlaySound::ui(
            bank.get(UiSfx::ObjectiveComplete),
            SoundCategoryType::Objective,
        ));
    }
    for new in &objectives.objectives {
        let said = feed
            .0
            .iter()
            .any(|line| line.objective.as_deref() == Some(new.id.as_str()));
        if !said && !before.contains(&new.id) {
            let mut notice = HudNotice::objective(new.message.clone());
            if completed {
                notice.cue = HudNoticeCueType::Silent;
            }
            notices.write(notice);
        }
    }
}
