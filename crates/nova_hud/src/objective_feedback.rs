//! Objective change feedback: the objectives panel swaps text silently, so
//! completions and new postings were easy to miss mid-flight. This module
//! diffs [`GameObjectives`] by id each time it changes and answers with one
//! UI sound per change kind - `UiSfx::ObjectiveComplete` for removals,
//! `UiSfx::ObjectiveNew` for additions, both non-positional one-shots.
//!
//! A completion also posts the finished objective's line to the HUD notice
//! column ([`HudNotice::objective_done`]), struck through in the objective
//! amber, under the stack its chip just left (`objective_stack`). The line is
//! silent: the chime above is its sound. A posting draws nothing here: the
//! stack's chip is the posting.
//!
//! GameObjectives is write-on-diff (nova_scenario's state_to_world), so
//! `resource_changed` here means a REAL change, not the per-frame pulse.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;

use super::hud_notice::HudNotice;

/// `ObjectiveFeedbackPlugin`.
pub mod prelude {
    pub use super::ObjectiveFeedbackPlugin;
}

/// Feedback tunables, a resource for the inspector and a future settings
/// screen.
#[derive(Resource, Clone, Debug, Reflect)]
#[reflect(Resource)]
pub struct ObjectiveFeedbackSettings {
    /// Seconds between a completion cue and the new-objective cue when
    /// both land in one change - the chime gets its moment before the
    /// posting blip. Pure additions stay immediate.
    pub new_cue_delay_secs: f32,
}

impl Default for ObjectiveFeedbackSettings {
    fn default() -> Self {
        Self {
            new_cue_delay_secs: 1.0,
        }
    }
}

/// The held-back new-objective cue: set when a completion and an addition
/// land in the same change, played by `play_pending_new_cue` when the
/// timer runs out. A further change while pending refreshes it (latest
/// change wins, cues never stack).
#[derive(Resource, Clone, Debug, Default, Reflect)]
#[reflect(opaque, Debug)]
struct NewCueState {
    /// Some = a new-objective cue is waiting out the post-completion
    /// delay.
    pending: Option<Timer>,
}

/// Answers each [`GameObjectives`] change with a UI cue per completion and
/// per addition, and posts a [`HudNotice`] line per completion.
///
/// Registers [`ObjectiveFeedbackSettings`] and [`HudNotice`], inits the
/// settings and the pending-cue state, and runs `objective_change_feedback` and `play_pending_new_cue`
/// (chained) in Update within [`super::NovaHudSystems`].
#[derive(Default)]
pub struct ObjectiveFeedbackPlugin;

impl Plugin for ObjectiveFeedbackPlugin {
    fn build(&self, app: &mut App) {
        trace!("ObjectiveFeedbackPlugin: build");

        // Owned by `HudNoticePlugin`; registered here as well so the feedback
        // stands alone. A second registration is a no-op.
        app.add_message::<HudNotice>();
        app.register_type::<ObjectiveFeedbackSettings>();
        app.init_resource::<ObjectiveFeedbackSettings>();
        app.init_resource::<NewCueState>();
        app.register_type::<NewCueState>();
        app.add_systems(
            Update,
            (
                objective_change_feedback.run_if(resource_changed::<GameObjectives>),
                play_pending_new_cue,
            )
                .chain()
                .in_set(super::NovaHudSystems),
        );
    }
}

/// Diff the objective ids against the previous frame's list: removals are
/// completions, additions are new postings, and each kind gets its cue. Each
/// completion posts its struck line. The snapshot starts empty, so a scenario's opening objective plays the
/// "new" cue once on load - correct, it IS new. A Load of a saved world
/// takes the restored list as heard: it plays and posts nothing
/// ([`ClockFreeze::is_resuming`]).
fn objective_change_feedback(
    mut commands: Commands,
    mut notices: MessageWriter<HudNotice>,
    objectives: Res<GameObjectives>,
    freeze: Option<Res<ClockFreeze>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    settings: Res<ObjectiveFeedbackSettings>,
    mut new_cue: ResMut<NewCueState>,
    mut snapshot: Local<Vec<Objective>>,
) {
    // A transition to an EMPTY list is scenario teardown (death restart,
    // quit to menu - NovaEventWorld.clear() empties the resource), not a
    // sweep of completions: dying must not play the success chime or strike
    // through the objectives you failed.
    // Mid-scenario the list never empties - a chapter's final handler
    // completes its last beat and posts "done" in one action list.
    if objectives.objectives.is_empty() {
        *snapshot = Vec::new();
        new_cue.pending = None;
        return;
    }

    if ClockFreeze::is_resuming(freeze.as_deref()) {
        *snapshot = objectives.objectives.clone();
        return;
    }

    let completed: Vec<&Objective> = snapshot
        .iter()
        .filter(|old| !objectives.objectives.iter().any(|new| new.id == old.id))
        .collect();
    for done in &completed {
        notices.write(HudNotice::objective_done(&done.message));
    }
    let added = objectives
        .objectives
        .iter()
        .any(|new| !snapshot.iter().any(|old| old.id == new.id));

    if let Some(bank) = &bank {
        // One cue per change kind per frame: a complete+re-add tally swap
        // plays both once, not per objective.
        if !completed.is_empty() {
            commands.trigger(PlaySound::ui(
                bank.get(UiSfx::ObjectiveComplete),
                SoundCategoryType::Objective,
            ));
            // A chime just played: restart any pending blip's clock, or a
            // completion-only change late in the window would land the
            // blip right on this chime's tail - the exact masking this
            // delay exists to prevent.
            if let Some(timer) = new_cue.pending.as_mut() {
                timer.reset();
            }
        }
        if added {
            if completed.is_empty() {
                // Nothing finished in this change: the posting blip plays
                // immediately.
                commands.trigger(PlaySound::ui(
                    bank.get(UiSfx::ObjectiveNew),
                    SoundCategoryType::Objective,
                ));
            } else {
                // The completion chime just played - hold the posting blip
                // back so the two cues do not mask each other. Latest change
                // wins if one was already pending.
                new_cue.pending = Some(Timer::from_seconds(
                    settings.new_cue_delay_secs.max(0.0),
                    TimerMode::Once,
                ));
            }
        }
    }

    *snapshot = objectives.objectives.clone();
}

/// Play the held-back new-objective cue once its post-completion delay
/// runs out (see [`NewCueState`]).
fn play_pending_new_cue(
    time: Res<Time>,
    mut commands: Commands,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut new_cue: ResMut<NewCueState>,
) {
    let Some(timer) = new_cue.pending.as_mut() else {
        return;
    };
    if !timer.tick(time.delta()).is_finished() {
        return;
    }
    new_cue.pending = None;
    if let Some(bank) = &bank {
        commands.trigger(PlaySound::ui(
            bank.get(UiSfx::ObjectiveNew),
            SoundCategoryType::Objective,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feedback_app() -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_message::<HudNotice>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<ObjectiveFeedbackSettings>();
        app.init_resource::<NewCueState>();
        app.add_systems(
            Update,
            (
                objective_change_feedback.run_if(resource_changed::<GameObjectives>),
                play_pending_new_cue,
            )
                .chain(),
        );
        app
    }

    /// Which cue a PlaySound trigger carried, resolved by handle identity.
    #[derive(Resource, Default)]
    struct CueCounts {
        complete: usize,
        new: usize,
    }

    /// The feedback rig plus a real SoundBank and a PlaySound capture, so
    /// tests can assert WHICH cue played and WHEN.
    fn sfx_app() -> App {
        let mut app = feedback_app();
        app.add_plugins(bevy::asset::AssetPlugin::default());
        app.init_asset::<AudioSource>();
        let bank = SoundBank::load(
            app.world().resource::<AssetServer>(),
            nova_sound::UI_SFX_FILES,
        );
        app.insert_resource(bank);
        app.init_resource::<CueCounts>();
        app.add_observer(
            |sfx: On<PlaySound>, bank: Res<SoundBank<UiSfx>>, mut counts: ResMut<CueCounts>| {
                if sfx.sound == bank.get(UiSfx::ObjectiveComplete) {
                    counts.complete += 1;
                } else if sfx.sound == bank.get(UiSfx::ObjectiveNew) {
                    counts.new += 1;
                }
            },
        );
        app
    }

    /// A completion and a posting in ONE change (every shakedown beat
    /// handler does exactly this): the chime plays immediately, the
    /// posting blip waits out the configured delay so the two cues do
    /// not mask each other. Delivery guards: the blip
    /// has NOT played at half the delay, and a pure posting (no
    /// completion) stays immediate.
    #[test]
    fn the_posting_blip_waits_out_the_delay_after_a_chime() {
        use core::time::Duration;

        use bevy::time::TimeUpdateStrategy;

        let mut app = sfx_app();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.2,
        )));

        // A pure posting: immediate blip.
        app.world_mut().resource_mut::<GameObjectives>().objectives =
            vec![Objective::new("b1", "Burn for Beacon 1")];
        app.update();
        app.update();
        let counts = |app: &App| {
            let counts = app.world().resource::<CueCounts>();
            (counts.complete, counts.new)
        };
        assert_eq!(counts(&app), (0, 1), "a pure posting blips immediately");

        // Beat transition: complete b1, post b2 in one change.
        app.world_mut().resource_mut::<GameObjectives>().objectives =
            vec![Objective::new("b2", "Find Beacon 2")];
        app.update();
        assert_eq!(
            counts(&app),
            (1, 1),
            "the chime is immediate; the blip is held back"
        );

        // Half the 1.0s delay (2-3 ticks at 0.2s): still held.
        app.update();
        app.update();
        assert_eq!(
            counts(&app),
            (1, 1),
            "delivery guard: the blip must not fire before the delay"
        );

        // Ride out the rest of the delay: the blip lands.
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(counts(&app), (1, 2), "the blip plays after the delay");
    }

    /// A completion chimes and a still-active objective does not. Delivery
    /// guard: the diff must key on REMOVAL, not on any change to the list.
    #[test]
    fn completing_an_objective_chimes_and_the_others_stay_quiet() {
        let mut app = sfx_app();

        app.world_mut().resource_mut::<GameObjectives>().objectives = vec![
            Objective::new("b1", "Burn for Beacon 1"),
            Objective::new("b2", "Find Beacon 2"),
        ];
        app.update();
        assert_eq!(
            app.world().resource::<CueCounts>().complete,
            0,
            "posting two objectives is not completing one"
        );

        // Complete b1 (remove it), keep b2.
        app.world_mut().resource_mut::<GameObjectives>().objectives =
            vec![Objective::new("b2", "Find Beacon 2")];
        app.update();
        assert_eq!(
            app.world().resource::<CueCounts>().complete,
            1,
            "the completed objective chimes once"
        );
    }

    /// A completion posts its struck line with the objective's words and
    /// draws nothing of its own; a posting and a teardown post nothing.
    #[test]
    fn a_completion_posts_its_struck_line_and_nothing_else_does() {
        let mut app = feedback_app();
        let posted = |app: &mut App| -> Vec<HudNotice> {
            app.world_mut()
                .resource_mut::<Messages<HudNotice>>()
                .drain()
                .collect()
        };

        app.world_mut().resource_mut::<GameObjectives>().objectives =
            vec![Objective::new("b1", "Burn for Beacon 1")];
        app.update();
        assert!(posted(&mut app).is_empty(), "a posting is the stack's chip");

        app.world_mut().resource_mut::<GameObjectives>().objectives =
            vec![Objective::new("b2", "Find Beacon 2")];
        app.update();
        assert_eq!(
            posted(&mut app),
            [HudNotice::objective_done("Burn for Beacon 1")]
        );

        app.world_mut().resource_mut::<GameObjectives>().objectives = Vec::new();
        app.update();
        assert!(
            posted(&mut app).is_empty(),
            "a teardown strikes nothing through"
        );

        let mut q = app.world_mut().query::<&Text>();
        assert_eq!(
            q.iter(app.world()).count(),
            0,
            "the line is the notice column's to draw"
        );
    }

    /// Scenario teardown empties GameObjectives (death restart, quit to
    /// menu): that transition is a silent reset, NOT a sweep of
    /// completions - no chime for objectives the player failed. Delivery
    /// guard: a real single completion right after the reset still chimes,
    /// proving the snapshot re-armed.
    #[test]
    fn teardown_to_empty_is_a_silent_reset() {
        let mut app = sfx_app();

        app.world_mut().resource_mut::<GameObjectives>().objectives = vec![
            Objective::new("b1", "Burn for Beacon 1"),
            Objective::new("b2", "Find Beacon 2"),
        ];
        app.update();

        // Teardown: the whole list empties at once.
        app.world_mut().resource_mut::<GameObjectives>().objectives = Vec::new();
        app.update();
        assert_eq!(
            app.world().resource::<CueCounts>().complete,
            0,
            "dying must not celebrate the objectives it failed"
        );

        // The restarted run behaves normally: post one, complete it.
        app.world_mut().resource_mut::<GameObjectives>().objectives =
            vec![Objective::new("b1", "Burn for Beacon 1")];
        app.update();
        app.world_mut().resource_mut::<GameObjectives>().objectives =
            vec![Objective::new("b2", "Find Beacon 2")];
        app.update();
        assert_eq!(
            app.world().resource::<CueCounts>().complete,
            1,
            "a real completion after the reset still chimes"
        );
    }

    /// A tally swap (complete + re-add of the SAME id in one change) is
    /// not a completion: same id present before and after means no chime.
    #[test]
    fn a_message_swap_of_the_same_id_is_not_a_completion() {
        let mut app = sfx_app();

        app.world_mut().resource_mut::<GameObjectives>().objectives =
            vec![Objective::new("b3", "Crates: 0/3")];
        app.update();
        app.world_mut().resource_mut::<GameObjectives>().objectives =
            vec![Objective::new("b3", "Crates: 1/3")];
        app.update();

        assert_eq!(
            app.world().resource::<CueCounts>().complete,
            0,
            "same-id message swaps are progress, not completion"
        );
        // The same-id swap is not a fresh posting either way; the chip it
        // re-posts is `objective_stack`'s business (and its own tests').
    }
}
