//! Scenario-flow actions: how a scenario ends and what comes next.

use bevy::prelude::*;
use nova_events::prelude::*;

use crate::prelude::*;

/// Which way a scenario ended. The variant picks the overlay's banner and
/// styling (gold VICTORY / red DEFEAT); everything else about the ending
/// stays the author's composition.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ScenarioOutcomeKind {
    /// The player won: the overlay shows the gold VICTORY banner.
    Victory,
    /// The player lost: the overlay shows the red DEFEAT banner.
    Defeat,
}

/// Declare the scenario's outcome: show the win/lose overlay. The first outcome
/// is final. Presentation only - what happens NEXT stays composed from the existing vocabulary: pair
/// with `NextScenario(linger: true)` so [Enter] continues (Victory) or
/// retries (Defeat); with nothing queued, [Enter] returns to the main menu.
/// In strict RON the optional message is written with its variant:
/// `Outcome((outcome: Defeat, message: Some("...")))`, never a bare string.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OutcomeActionConfig {
    /// Victory or Defeat.
    pub outcome: ScenarioOutcomeKind,
    /// Optional flavor line under the banner.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub message: Option<String>,
    /// Timed overlay: after this many REAL seconds (the overlay pauses virtual
    /// time) the banner advances the queued LINGERING chain exactly as if
    /// Continue were pressed. Strict RON: `auto_advance_secs: Some(6.0)`.
    /// Absent = wait for the player; meaningless without a queued lingering
    /// NextScenario.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub auto_advance_secs: Option<f64>,
}

impl OutcomeActionConfig {
    /// Construct with a message.
    pub fn new(outcome: ScenarioOutcomeKind, message: &str) -> Self {
        Self {
            outcome,
            message: Some(message.to_string()),
            auto_advance_secs: None,
        }
    }
}

/// The currently-declared scenario outcome, `None` while a scenario is in
/// play. Written by [`OutcomeActionConfig`], cleared by scenario teardown
/// (both the load and unload paths), read by the outcome overlay in
/// `nova_menu` and by the Enter handler's return-to-menu fallback.
#[derive(Resource, Debug, Default, Clone, PartialEq, Reflect)]
pub struct CurrentOutcome(pub Option<OutcomeActionConfig>);

/// Whether the world plays on under a shown outcome: `true` while a cinematic
/// that an `OnOutcome` handler started still runs. The outcome screen freezes
/// the game when this is `false`.
#[derive(Resource, Debug, Default, Clone, Copy, PartialEq, Eq, Reflect)]
pub struct OutcomePlaysOn(pub bool);

impl EventAction<NovaEventWorld> for OutcomeActionConfig {
    fn action(&self, world: &mut NovaEventWorld, _: &GameEventInfo) {
        world.declare_outcome(self.clone());
    }
}

/// The engine's own handler action behind every `OnOutcome` handler: it tells
/// the world that the event was dispatched, so a handler that starts no
/// cinematic does not hold the freeze off.
#[derive(Clone, Debug)]
pub(crate) struct OutcomeAnsweredAction;

impl EventAction<NovaEventWorld> for OutcomeAnsweredAction {
    fn action(&self, world: &mut NovaEventWorld, _: &GameEventInfo) {
        world.outcome_was_answered();
    }
}

/// Put an `Outcome` ahead of the actions that run beside it. The outcome
/// decides whose `NextScenario` counts (`NovaEventWorld::queue_next_scenario`),
/// so the order that an author wrote the two in must not matter. A `PickOne`
/// that can pick an `Outcome` counts as one.
pub(crate) fn outcome_first(actions: &mut [EventActionConfig]) {
    actions.sort_by_key(|action| {
        !action
            .outcomes()
            .iter()
            .any(|action| matches!(action, EventActionConfig::Outcome(_)))
    });
}

/// Runtime cap on the delayed cut (panic-proofing Timer construction);
/// content_lint warns above [`NEXT_SCENARIO_DELAY_WARN_SECS`] already.
pub const NEXT_SCENARIO_DELAY_MAX_SECS: f32 = 300.0;
/// The authored range content_lint considers sane for a delayed cut.
pub const NEXT_SCENARIO_DELAY_WARN_SECS: f32 = 60.0;
/// Runtime cap on the timed banner (same panic-proofing).
pub const OUTCOME_AUTO_ADVANCE_MAX_SECS: f64 = 300.0;

/// Action that queues a switch to another scenario.
#[derive(Clone, Debug, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct NextScenarioActionConfig {
    /// The id of the scenario to switch to.
    #[reflect(@Names::Scenario)]
    pub scenario_id: String,
    /// When true, defer the switch until something releases it (the
    /// scenario-advance input or the outcome overlay's Continue/Retry).
    pub linger: bool,
    /// Delayed non-lingering switch: with `linger: false`, hold the cut for
    /// this many seconds while the world keeps playing - the middle gear
    /// between the hard cut and the modal overlay. Strict RON: `delay:
    /// Some(4.0)`. Ticks on virtual (pause-frozen) time; non-positive or absent
    /// = instant. Meaningless with `linger: true` (the overlay's Continue is
    /// the release; see `OutcomeActionConfig::auto_advance_secs` for a timed
    /// overlay).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub delay: Option<f32>,
}

impl EventAction<NovaEventWorld> for NextScenarioActionConfig {
    fn action(&self, world: &mut NovaEventWorld, _: &GameEventInfo) {
        debug!(
            "NextScenario: queuing scenario '{}' (linger: {}, delay: {:?})",
            self.scenario_id, self.linger, self.delay
        );
        if !world.queue_next_scenario(self.clone()) {
            return;
        }
        // Arm the delayed cut only for the non-lingering shape; a fresh queue
        // always resets the clock (last request wins wholesale). Finite-check
        // and cap before Timer::from_seconds - an authored 1e30 parses fine and
        // would PANIC Duration::from_secs_f32; content_lint warns outside (0,
        // 60].
        world.next_scenario_delay = match self.delay {
            Some(delay) if !self.linger && delay > 0.0 && delay.is_finite() => Some(
                Timer::from_seconds(delay.min(NEXT_SCENARIO_DELAY_MAX_SECS), TimerMode::Once),
            ),
            _ => None,
        };
    }
}

/// Action that reports a menu backdrop's act as finished. Strict RON:
/// `BackdropDone(())`.
///
/// The menu owns what plays next, so the backdrop names no successor: the
/// menu reads the flag this raises and draws the next backdrop from its own
/// rotation. Lint requires one in every `role: Backdrop` scenario and refuses
/// it anywhere else.
#[derive(Clone, Debug, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BackdropDoneActionConfig;

impl EventAction<NovaEventWorld> for BackdropDoneActionConfig {
    fn action(&self, world: &mut NovaEventWorld, _: &GameEventInfo) {
        debug!("BackdropDone: the backdrop's act is finished");
        world.mark_backdrop_done();
    }
}

#[cfg(test)]
mod tests {
    use nova_gameplay::prelude::GameObjectives;
    use nova_hud::prelude::*;

    use super::*;

    /// The transition-pacing fields parse in their documented strict-RON shapes
    /// and default when omitted.
    #[cfg(feature = "serde")]
    #[test]
    fn transition_pacing_ron_parses_and_defaults() {
        let delayed = r#"NextScenario((scenario_id: "x", linger: false, delay: Some(4.0)))"#;
        let parsed: EventActionConfig = ron::from_str(delayed).expect("delay syntax parses");
        let EventActionConfig::NextScenario(next) = &parsed else {
            panic!("NextScenario variant");
        };
        assert_eq!(next.delay, Some(4.0));

        let plain = r#"NextScenario((scenario_id: "x", linger: true))"#;
        let parsed: EventActionConfig = ron::from_str(plain).expect("omitted delay parses");
        let EventActionConfig::NextScenario(next) = &parsed else {
            panic!("NextScenario variant");
        };
        assert_eq!(next.delay, None);

        let timed = r#"Outcome((outcome: Victory, auto_advance_secs: Some(6.0)))"#;
        let parsed: EventActionConfig = ron::from_str(timed).expect("auto_advance parses");
        let EventActionConfig::Outcome(outcome) = &parsed else {
            panic!("Outcome variant");
        };
        assert_eq!(outcome.auto_advance_secs, Some(6.0));
        assert_eq!(outcome.message, None);
    }

    /// The Outcome action's EFFECT through the production drain: the action
    /// queues a command on the event world, and the state sync applies it to
    /// the `CurrentOutcome` resource - fire -> drain -> assert on the world,
    /// not just the config struct.
    #[test]
    fn outcome_action_sets_current_outcome_through_the_drain() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentOutcome>();
        // state_to_world_system mirrors objectives unconditionally.
        app.init_resource::<GameObjectives>();

        let action = EventActionConfig::Outcome(OutcomeActionConfig::new(
            ScenarioOutcomeKind::Victory,
            "The belt is quiet again.",
        ));
        {
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            action.action(&mut world, &GameEventInfo::default());
        }
        // Nothing lands before the drain: the action only queues.
        assert_eq!(app.world().resource::<CurrentOutcome>().0, None);

        NovaEventWorld::state_to_world_system(app.world_mut());

        let current = app.world().resource::<CurrentOutcome>();
        assert_eq!(
            current.0.as_ref().map(|outcome| outcome.outcome),
            Some(ScenarioOutcomeKind::Victory),
            "the drained command writes the declared outcome"
        );
        assert_eq!(
            current
                .0
                .as_ref()
                .and_then(|outcome| outcome.message.as_deref()),
            Some("The belt is quiet again."),
        );
    }

    /// The overlay stops the clock, so a win that came at once would cut the
    /// last line of a chapter off. A loss does not wait. The first outcome is
    /// final, also while it waits.
    #[test]
    fn a_win_waits_for_the_last_line_and_a_loss_does_not() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentOutcome>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<StoryFeed>();
        app.init_resource::<CommsQueue>();
        fn declare(app: &mut App, outcome: ScenarioOutcomeKind) -> Option<ScenarioOutcomeKind> {
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            EventActionConfig::Outcome(OutcomeActionConfig::new(outcome, "Over."))
                .action(&mut world, &GameEventInfo::default());
            shown(app)
        }
        fn shown(app: &mut App) -> Option<ScenarioOutcomeKind> {
            NovaEventWorld::state_to_world_system(app.world_mut());
            let current = app.world().resource::<CurrentOutcome>();
            current.0.as_ref().map(|config| config.outcome)
        }

        let line = NarrativeCueActionConfig {
            objective: None,
            speaker: "Ines".to_string(),
            text: "Good work.".to_string(),
            hint: None,
            dwell: None,
            icon: None,
        };
        let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
        EventActionConfig::NarrativeCue(line.clone()).action(&mut world, &GameEventInfo::default());
        let won = declare(&mut app, ScenarioOutcomeKind::Victory);
        assert_eq!(won, None, "the line posted beside the win is not read yet");
        assert_eq!(shown(&mut app), None);

        let read = SavedCommsDisplay {
            seen: 1,
            ..default()
        };
        let feed = app.world().resource::<StoryFeed>().clone();
        restore_comms_display(app.world_mut(), feed.clone(), &read);
        assert_eq!(shown(&mut app), Some(ScenarioOutcomeKind::Victory));

        for (first, second, at_once) in [
            (
                ScenarioOutcomeKind::Victory,
                ScenarioOutcomeKind::Defeat,
                None,
            ),
            (
                ScenarioOutcomeKind::Defeat,
                ScenarioOutcomeKind::Victory,
                Some(ScenarioOutcomeKind::Defeat),
            ),
        ] {
            app.insert_resource(NovaEventWorld::default());
            app.world_mut().resource_mut::<CurrentOutcome>().0 = None;
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            EventActionConfig::NarrativeCue(line.clone())
                .action(&mut world, &GameEventInfo::default());
            restore_comms_display(app.world_mut(), feed.clone(), &SavedCommsDisplay::default());
            app.world_mut()
                .resource_mut::<NovaEventWorld>()
                .post_cinematic_title(CinematicTitleActionConfig {
                    corner: ScreenCornerConfig::TopLeft,
                    location: "The belt".to_string(),
                    date: String::new(),
                    note: String::new(),
                    seconds: 9.0,
                });
            assert_eq!(declare(&mut app, first), at_once);
            // The screen takes the title card down, and a loss the talk too.
            let up = app.world_mut().resource_mut::<NovaEventWorld>();
            assert_eq!(
                up.into_inner().cinematic_title().is_none(),
                at_once.is_some()
            );
            let talk = app.world().resource::<CommsQueue>();
            let feed_now = app.world().resource::<StoryFeed>();
            assert_eq!(!talk.has_more_to_say(feed_now), at_once.is_some());
            assert_eq!(declare(&mut app, second), at_once);
            restore_comms_display(app.world_mut(), feed.clone(), &read);
            assert_eq!(shown(&mut app), Some(first));
        }
    }

    /// A rig with the event engine, and `events` as the scenario's handlers.
    fn outcome_app(events: Vec<ScenarioEventConfig>) -> App {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<CurrentOutcome>();
        app.init_resource::<OutcomePlaysOn>();
        app.init_resource::<GameObjectives>();
        app.add_systems(PreUpdate, advance_scenario_sequences);
        let answers = events
            .iter()
            .any(|event| event.name == EventConfig::OnOutcome);
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .set_answers_outcome(answers);
        for event in events {
            app.world_mut().spawn(event.build_handler());
            for handler in event.gate_handlers() {
                app.world_mut().spawn(handler);
            }
        }
        app
    }

    fn run(app: &mut App, actions: Vec<EventActionConfig>) {
        let mut actions = actions;
        outcome_first(&mut actions);
        let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
        for action in actions {
            action.action(&mut world, &GameEventInfo::default());
        }
    }

    fn settle(app: &mut App, seconds: f64) {
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .advance_scenario_elapsed(seconds);
        for _ in 0..4 {
            app.update();
        }
    }

    fn ends(outcome: ScenarioOutcomeKind, next: &str, linger: bool) -> Vec<EventActionConfig> {
        vec![
            EventActionConfig::NextScenario(NextScenarioActionConfig {
                scenario_id: next.to_string(),
                linger,
                delay: (!linger).then_some(5.0),
            }),
            EventActionConfig::Outcome(OutcomeActionConfig::new(outcome, "Over.")),
        ]
    }

    fn plays_on(app: &App) -> bool {
        app.world().resource::<OutcomePlaysOn>().0
    }

    fn shown_kind(app: &App) -> Option<ScenarioOutcomeKind> {
        let current = app.world().resource::<CurrentOutcome>();
        current.0.as_ref().map(|config| config.outcome)
    }

    fn on_outcome(victory: bool, actions: Vec<EventActionConfig>) -> ScenarioEventConfig {
        let filter = format!("event.victory == {victory}");
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnOutcome,
            filters: vec![EventFilterConfig::Expression(ExpressionFilterConfig(
                filter.parse().expect("parses"),
            ))],
            actions,
            once: None,
        }
    }

    fn scene(seconds: f64) -> EventActionConfig {
        let step = |after| SequenceStepConfig {
            after: Some(after),
            ..default()
        };
        EventActionConfig::Cinematic(CinematicActionConfig {
            key: "ending".to_string(),
            skippable: true,
            steps: vec![step(0.0), step(seconds)],
        })
    }

    /// With nothing to answer it, the outcome freezes the game at once. A
    /// handler for the other ending, or one that starts no cinematic, does not
    /// hold the freeze off either.
    #[test]
    fn an_outcome_without_a_scene_of_its_own_freezes_the_game() {
        for events in [
            vec![],
            vec![on_outcome(false, vec![scene(9.0)])],
            vec![on_outcome(true, vec![])],
        ] {
            let mut app = outcome_app(events);
            run(&mut app, ends(ScenarioOutcomeKind::Victory, "next", true));
            settle(&mut app, 1.0);
            assert_eq!(shown_kind(&app), Some(ScenarioOutcomeKind::Victory));
            assert!(!plays_on(&app));
        }
    }

    /// The world plays on under the outcome while the handler's cinematic runs,
    /// and the player cannot skip it. A second ending changes neither the
    /// outcome nor what Continue leads to. The freeze comes with the last step.
    #[test]
    fn the_scene_of_an_outcome_plays_to_its_end_and_the_first_outcome_stays() {
        let mut app = outcome_app(vec![on_outcome(true, vec![scene(5.0)])]);
        run(&mut app, ends(ScenarioOutcomeKind::Victory, "next", true));
        settle(&mut app, 1.0);
        assert!(plays_on(&app));

        run(&mut app, ends(ScenarioOutcomeKind::Defeat, "retry", true));
        settle(&mut app, 2.0);
        assert!(plays_on(&app));
        let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
        assert_eq!(world.playing_cinematic(), Some("ending"));
        assert_eq!(world.skippable_cinematic(), None);
        assert!(!world.skip_cinematic());

        settle(&mut app, 5.0);
        assert!(!plays_on(&app));
        assert_eq!(shown_kind(&app), Some(ScenarioOutcomeKind::Victory));
        let world = app.world().resource::<NovaEventWorld>();
        let next = world.next_scenario.as_ref().expect("a queued scenario");
        assert_eq!(next.scenario_id, "next");
    }

    /// The flight instruments are hidden while a scene has the flight controls.
    /// The scene under an outcome screen must not hide them, or they go and come
    /// back when the game freezes.
    #[test]
    fn the_scene_of_an_outcome_leaves_the_flight_instruments_on_show() {
        let mut app = outcome_app(vec![on_outcome(true, vec![scene(5.0)])]);
        app.init_resource::<CinematicPrompt>();
        let hides = |app: &App| app.world().resource::<CinematicPrompt>().playing;

        run(&mut app, vec![scene(1.0)]);
        settle(&mut app, 0.5);
        assert!(hides(&app), "a scene of the story hides them");
        settle(&mut app, 1.0);
        assert!(!hides(&app));

        run(&mut app, ends(ScenarioOutcomeKind::Victory, "next", true));
        let mut played = false;
        for _ in 0..12 {
            app.world_mut()
                .resource_mut::<NovaEventWorld>()
                .advance_scenario_elapsed(1.0);
            app.update();
            let world = app.world().resource::<NovaEventWorld>();
            played |= world.playing_cinematic().is_some();
            assert!(!hides(&app));
        }
        assert!(played, "the scene of the outcome ran");
        assert_eq!(shown_kind(&app), Some(ScenarioOutcomeKind::Victory));
        assert!(
            !plays_on(&app),
            "the scene has ended and the game is frozen"
        );
    }

    /// The closing line comes first, then the screen, then the scene under it.
    #[test]
    fn a_win_with_a_scene_waits_for_the_last_line_too() {
        let mut app = outcome_app(vec![on_outcome(true, vec![scene(5.0)])]);
        app.init_resource::<StoryFeed>();
        app.init_resource::<CommsQueue>();
        let mut actions = ends(ScenarioOutcomeKind::Victory, "next", true);
        actions.push(EventActionConfig::NarrativeCue(NarrativeCueActionConfig {
            objective: None,
            speaker: "Ines".to_string(),
            text: "Good work.".to_string(),
            hint: None,
            dwell: None,
            icon: None,
        }));
        run(&mut app, actions);
        settle(&mut app, 1.0);
        assert_eq!(shown_kind(&app), None);

        let read = SavedCommsDisplay {
            seen: 1,
            ..default()
        };
        let feed = app.world().resource::<StoryFeed>().clone();
        restore_comms_display(app.world_mut(), feed, &read);
        settle(&mut app, 1.0);
        assert_eq!(shown_kind(&app), Some(ScenarioOutcomeKind::Victory));
        assert!(plays_on(&app));
    }

    /// A switch that does not linger goes ahead with no outcome screen and no
    /// outcome scene.
    #[test]
    fn a_switch_that_does_not_linger_shows_no_outcome() {
        let mut app = outcome_app(vec![on_outcome(false, vec![scene(9.0)])]);
        run(&mut app, ends(ScenarioOutcomeKind::Defeat, "next", false));
        settle(&mut app, 1.0);
        assert_eq!(shown_kind(&app), None);
        assert!(!plays_on(&app));
        let world = app.world().resource::<NovaEventWorld>();
        assert_eq!(world.playing_cinematic(), None);
        assert!(world.next_scenario.is_some());
    }

    /// Graceful degradation: a headless rig without the loader's
    /// `CurrentOutcome` resource must not panic when a script declares an
    /// outcome - the command drops.
    #[test]
    fn outcome_action_without_the_resource_does_not_panic_or_conjure_it() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        // Deliberately NO CurrentOutcome resource.

        let action = EventActionConfig::Outcome(OutcomeActionConfig {
            outcome: ScenarioOutcomeKind::Defeat,
            message: None,
            auto_advance_secs: None,
        });
        {
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            action.action(&mut world, &GameEventInfo::default());
        }
        NovaEventWorld::state_to_world_system(app.world_mut());
        assert!(
            app.world().get_resource::<CurrentOutcome>().is_none(),
            "the action must not conjure the resource it warns about"
        );
    }
}
