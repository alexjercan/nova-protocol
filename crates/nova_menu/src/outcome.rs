//! The in-play modal overlays: the win/lose outcome frame and the content
//! gate's FAILED TO START report, plus the cursor and pause they own.

use bevy::{
    prelude::*,
    render::view::ColorGrading,
    ui::UiScale,
    ui_widgets::{observe, Activate},
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use nova_gameplay::prelude::*;
use nova_hud::prelude::{OutcomeBand, OutcomeScreen};
use nova_input::prelude::{InputBindings, InputDeviceType};
use nova_scenario::prelude::*;
use nova_sound::prelude::*;
use nova_ui::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use nova_world_base::prelude::WorldSaveSession;

#[cfg(not(target_arch = "wasm32"))]
use crate::leave::{begin_leave, LeaveTarget};
use crate::{
    pause::{focus_lost, on_back_to_menu, FocusPause},
    widgets::{button, dialog_buttons, dialog_list, dialog_node, dialog_span, dialog_text},
};

/// How much of the scene's light a defeat takes.
const DEFEAT_VEIL: f32 = 0.28;
/// How much of the scene's colour a defeat leaves.
const DEFEAT_SATURATION: f32 = 0.35;

/// Seconds the bars of a defeat take to slam shut.
const DEFEAT_BAR_SECS: f32 = 0.16;

/// Resolved primary button for Slot 1 of the fixed right-hand outcome stack.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OutcomePrimaryActionType {
    /// Victory with a queued next chapter.
    Continue,
    /// Defeat with a queued retry.
    Retry,
    /// Defeat in a saved open world with no queued retry.
    #[cfg(not(target_arch = "wasm32"))]
    LoadLastSave,
}

impl OutcomePrimaryActionType {
    fn label(self) -> &'static str {
        match self {
            Self::Continue => "Continue",
            Self::Retry => "Retry",
            #[cfg(not(target_arch = "wasm32"))]
            Self::LoadLastSave => "Load last save",
        }
    }
}

/// Fixed 2-slot button layout for the lower-third outcome overlay:
/// - Slot 1: `Continue` / `Retry` / `Load last save`, or an empty spacer of the
///   exact same height so `Main Menu` never moves when there is no next chapter.
/// - Slot 2: `Main Menu` (always second).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OutcomeButtonSlots {
    pub(crate) slot_1: Option<OutcomePrimaryActionType>,
    pub(crate) slot_2_label: &'static str,
}

impl OutcomeButtonSlots {
    pub(crate) fn resolve(kind: ScenarioOutcomeKind, queued: bool, load_last_save: bool) -> Self {
        let slot_1 = if queued {
            Some(match kind {
                ScenarioOutcomeKind::Victory => OutcomePrimaryActionType::Continue,
                ScenarioOutcomeKind::Defeat => OutcomePrimaryActionType::Retry,
            })
        } else {
            #[cfg(not(target_arch = "wasm32"))]
            {
                load_last_save.then_some(OutcomePrimaryActionType::LoadLastSave)
            }
            #[cfg(target_arch = "wasm32")]
            {
                let _ = load_last_save;
                None
            }
        };
        Self {
            slot_1,
            slot_2_label: "Main Menu",
        }
    }
}

/// Marker for the outcome overlay root (see `sync_outcome_overlay`). Carries
/// the primary action and size snapshots the overlay was built against, so the
/// sync can rebuild when a later event queues a `NextScenario` or when the
/// window changes its size.
#[derive(Component)]
pub(crate) struct OutcomeOverlay {
    pub(crate) outcome: ScenarioOutcomeKind,
    slot_1: Option<OutcomePrimaryActionType>,
    pub(crate) scale: CinematicScale,
}

/// How the parts of one outcome arrive. VICTORY rolls in; DEFEAT slams shut.
struct OutcomeMotion {
    bar_secs: f32,
    bar_ease: EaseType,
    words: EntrancePart,
    late: EntrancePart,
    buttons: EntrancePart,
}

impl OutcomeMotion {
    fn of(outcome: ScenarioOutcomeKind, scale: &CinematicScale, banner: &str) -> Self {
        let rise = |delay, secs| {
            EntrancePart::new(delay, secs, EaseType::Settle)
                .from(px(0), scale.px(12.0))
                .fade()
        };
        match outcome {
            ScenarioOutcomeKind::Victory => Self {
                bar_secs: 0.5,
                bar_ease: EaseType::Out,
                words: EntrancePart::new(0.35, 0.5, EaseType::Settle)
                    .from(scale.px(-20.0), px(0))
                    .wipe(cinematic_wipe_width(banner, scale)),
                late: rise(0.75, 0.35),
                buttons: rise(0.6, 0.3),
            },
            ScenarioOutcomeKind::Defeat => Self {
                bar_secs: DEFEAT_BAR_SECS,
                bar_ease: EaseType::In,
                words: EntrancePart::new(0.2, 0.22, EaseType::Drop)
                    .from(px(0), scale.px(-26.0))
                    .fade(),
                late: EntrancePart::new(0.6, 0.5, EaseType::Ease).fade(),
                buttons: EntrancePart::new(0.45, 0.3, EaseType::Ease).fade(),
            },
        }
    }

    /// A bar that comes in from `from` percent of its own height.
    fn bar(&self, from: f32) -> EntrancePart {
        EntrancePart::new(0.0, self.bar_secs, self.bar_ease).from(px(0), percent(from))
    }
}

/// The story and the scenario the outcome belongs to, for the line over the
/// banner: `Tutorial: The Castaway / Adrift`, or the scenario's name alone.
fn outcome_scene(scenario: Option<&ScenarioConfig>, campaigns: Option<&GameCampaigns>) -> String {
    let Some(scenario) = scenario else {
        return String::new();
    };
    match campaigns.and_then(|campaigns| campaigns.of_scenario(&scenario.id)) {
        Some(campaign) => format!("{} / {}", campaign.name, scenario.name),
        None => scenario.name.clone(),
    }
}

/// Spawn/despawn the lower-third win/lose overlay to mirror [`CurrentOutcome`].
/// Rebuilds from scratch on outcome change, when the queued-switch snapshot goes
/// stale, or when the window changes its size. The overlay dies with the outcome
/// (scenario teardown clears the resource) and with the Playing state
/// (`DespawnOnExit`), whichever comes first.
#[expect(
    clippy::too_many_arguments,
    reason = "ECS queries + theme/audio/window"
)]
pub(crate) fn sync_outcome_overlay(
    mut commands: Commands,
    outcome: Res<CurrentOutcome>,
    world: Option<Res<NovaEventWorld>>,
    scenario: Option<Res<CurrentScenario>>,
    campaigns: Option<Res<GameCampaigns>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    theme: Option<Res<ActiveUiTheme>>,
    bindings: Res<InputBindings>,
    device: Res<InputDeviceType>,
    ui_scale: Option<Res<UiScale>>,
    q_window: Query<&Window, With<PrimaryWindow>>,
    #[cfg(not(target_arch = "wasm32"))] saved: Option<Res<WorldSaveSession>>,
    q_existing: Query<(Entity, &OutcomeOverlay, &CinematicEntrance)>,
) {
    // What Continue means is whatever the scenario queued: a Victory pairs it
    // with the next chapter, a Defeat with a retry of itself. Nothing queued
    // means the story ends here and Slot 1 stays empty so Main Menu never moves.
    let queued = world
        .as_ref()
        .is_some_and(|world| world.next_scenario.is_some());
    let slots = outcome.0.as_ref().map(|config| {
        #[cfg(not(target_arch = "wasm32"))]
        let load_last_save = saved
            .as_deref()
            .is_some_and(WorldSaveSession::has_committed_save)
            && config.outcome == ScenarioOutcomeKind::Defeat;
        #[cfg(target_arch = "wasm32")]
        let load_last_save = false;
        OutcomeButtonSlots::resolve(config.outcome, queued, load_last_save)
    });
    let scale = CinematicScale::of(q_window.iter().next(), ui_scale.as_deref());
    let stale = q_existing.iter().any(|(_, overlay, _)| {
        overlay.slot_1 != slots.and_then(|slots| slots.slot_1) || overlay.scale != scale
    });
    if !outcome.is_changed() && !stale {
        return;
    }
    // A rebuild for the same outcome goes on where the old overlay was, so the
    // entrance does not play again.
    let age = if outcome.is_changed() {
        0.0
    } else {
        q_existing
            .iter()
            .map(|(_, _, entrance)| entrance.age)
            .fold(0.0, f32::max)
    };
    for (entity, ..) in q_existing.iter() {
        commands.entity(entity).despawn();
    }
    let Some(config) = outcome.0.as_ref() else {
        return;
    };

    let ink = |color| {
        theme
            .as_deref()
            .map_or(Color::WHITE, |theme| theme.color(color))
    };
    let (banner, accent, sfx) = match config.outcome {
        ScenarioOutcomeKind::Victory => (
            "VICTORY",
            theme::semantic::OBJECTIVE,
            UiSfx::ScenarioVictory,
        ),
        ScenarioOutcomeKind::Defeat => ("DEFEAT", ink(UiColorType::Danger), UiSfx::ScenarioDefeat),
    };
    let motion = OutcomeMotion::of(config.outcome, &scale, banner);

    // Gated on the OUTCOME changing, not on rebuilds: a queued-switch restack
    // or window resize tears the overlay down and rebuilds it for the same
    // outcome, so the cue must only fire once per outcome.
    if outcome.is_changed() {
        if let Some(bank) = bank.as_ref() {
            commands.trigger(PlaySound::ui(bank.get(sfx), SoundCategoryType::Objective));
        }
    }

    let slots = slots.expect("a declared outcome has button slots");
    let scene = outcome_scene(
        scenario.as_deref().and_then(|current| current.0.as_ref()),
        campaigns.as_deref(),
    );

    // The advance input runs Slot 1 when present, else Main Menu.
    let advance_key = bindings
        .get("scenario_advance")
        .map(|action| action.hint_display(*device));
    let slot_button = |label: &str, advances: bool| {
        let mut spec = ButtonSpec::cinematic(label, scale);
        spec.key = advance_key.clone().filter(|_| advances);
        (
            nova_ui::widget::button(spec),
            UiTransform::default(),
            motion.buttons,
        )
    };

    commands
        .spawn((
            OutcomeOverlay {
                outcome: config.outcome,
                slot_1: slots.slot_1,
                scale,
            },
            OutcomeScreen,
            CinematicEntrance::at(age),
            DespawnOnExit(GameStates::Playing),
            Name::new("Outcome Overlay"),
            // Same modal rule as the pause overlay: nothing beneath this
            // (HUD, editor panels) may receive clicks through it, while the
            // upper two-thirds remain completely unobstructed for the live or
            // frozen 3D scene.
            Pickable {
                should_block_lower: true,
                is_hoverable: false,
            },
            window_root(),
            GlobalZIndex(REPORT_Z),
        ))
        .with_children(|parent| {
            // A defeat takes the light out of the scene behind it.
            if config.outcome == ScenarioOutcomeKind::Defeat {
                parent.spawn((
                    Name::new("Outcome Veil"),
                    Node {
                        position_type: PositionType::Absolute,
                        ..window_root()
                    },
                    BackgroundColor(cinematic_shade(DEFEAT_VEIL)),
                    UiTransform::default(),
                    EntrancePart::new(0.0, motion.bar_secs, motion.bar_ease).fade(),
                    Pickable::IGNORE,
                ));
            }
            parent.spawn((
                Name::new("Outcome Top Bar"),
                cinematic_bar(CinematicBarType::TopLetterbox, &scale),
                motion.bar(-101.0),
            ));
            parent.spawn((
                Name::new("Outcome Panel"),
                OutcomeBand,
                cinematic_bar(CinematicBarType::LowerThird, &scale),
                motion.bar(130.0),
            ));

            let (window, column) = cinematic_words(&scale, accent, false);
            parent
                .spawn((window, motion.words))
                .with_children(|parent| {
                    parent
                        .spawn((Name::new("Outcome Text"), column))
                        .with_children(|parent| {
                            if !scene.is_empty() {
                                parent.spawn((
                                    Name::new("Outcome Scene"),
                                    cinematic_line(
                                        CinematicLineType::Eyebrow,
                                        &scene,
                                        ink(UiColorType::TextSecondary),
                                        &scale,
                                    ),
                                ));
                            }
                            parent.spawn((
                                Name::new("Outcome Banner"),
                                cinematic_line(CinematicLineType::Title, banner, accent, &scale),
                            ));
                            if let Some(message) = config.message.as_ref() {
                                parent.spawn((
                                    Name::new("Outcome Message"),
                                    cinematic_line(
                                        CinematicLineType::Message,
                                        message,
                                        ink(UiColorType::TextBody),
                                        &scale,
                                    ),
                                    motion.late,
                                ));
                            }
                        });
                });

            // Two fixed slots, apart from the words: slot 1 is Continue, Retry
            // or Load, or a spacer of the same height, so Main Menu never moves.
            parent
                .spawn((
                    Name::new("Outcome Buttons"),
                    cinematic_button_column(&scale),
                ))
                .with_children(|parent| {
                    match slots.slot_1 {
                        Some(
                            action @ (OutcomePrimaryActionType::Continue
                            | OutcomePrimaryActionType::Retry),
                        ) => {
                            parent.spawn((
                                Name::new("Outcome Primary Button"),
                                slot_button(action.label(), true),
                                observe(on_outcome_advance),
                            ));
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        Some(action @ OutcomePrimaryActionType::LoadLastSave) => {
                            parent.spawn((
                                Name::new("Outcome Primary Button"),
                                slot_button(action.label(), true),
                                observe(on_outcome_load_last_save),
                            ));
                        }
                        None => {
                            parent.spawn((
                                Name::new("Outcome Primary Spacer"),
                                ButtonSpec::cinematic("", scale).footprint(),
                            ));
                        }
                    }
                    parent.spawn((
                        Name::new("Outcome Menu Button"),
                        slot_button(slots.slot_2_label, slots.slot_1.is_none()),
                        observe(on_back_to_menu),
                    ));
                });
        });
}

/// Age the entrance on the real clock (virtual time is paused while the
/// outcome overlay is up).
pub(crate) fn animate_outcome_overlay(
    time: Option<Res<Time<Real>>>,
    mut q_overlay: Query<&mut CinematicEntrance, With<OutcomeOverlay>>,
) {
    let Some(time) = time else {
        return;
    };
    for mut entrance in &mut q_overlay {
        entrance.age += time.delta_secs();
    }
}

/// The saturation a scene camera had before the defeat took its colour.
#[derive(Component)]
pub(crate) struct ColourBeforeDefeat(f32);

/// Drain the colour out of the scene with the bars of a DEFEAT, and give it
/// back when the overlay is gone. The veil over the scene takes its light.
///
/// Runs in every state: a camera that outlives the overlay must not stay grey.
pub(crate) fn drain_the_defeat_scene(
    mut commands: Commands,
    q_overlay: Query<(&OutcomeOverlay, &CinematicEntrance)>,
    mut q_camera: Query<
        (Entity, &mut ColorGrading, Option<&ColourBeforeDefeat>),
        With<ScenarioCameraMarker>,
    >,
) {
    let drained = q_overlay
        .iter()
        .find(|(overlay, _)| overlay.outcome == ScenarioOutcomeKind::Defeat)
        .map(|(_, entrance)| EaseType::In.at(entrance.age / DEFEAT_BAR_SECS));
    for (camera, mut grading, before) in &mut q_camera {
        match (drained, before) {
            (Some(share), before) => {
                let full = before.map_or(grading.global.post_saturation, |before| before.0);
                if before.is_none() {
                    commands.entity(camera).insert(ColourBeforeDefeat(full));
                }
                let wanted = full * 1.0_f32.lerp(DEFEAT_SATURATION, share);
                if grading.global.post_saturation != wanted {
                    grading.global.post_saturation = wanted;
                }
            }
            (None, Some(before)) => {
                grading.global.post_saturation = before.0;
                commands.entity(camera).remove::<ColourBeforeDefeat>();
            }
            (None, None) => {}
        }
    }
}

/// Repaint the advance key on a shown overlay's buttons after a rebind or a
/// device change. In place: a rebuild would despawn a button between a press
/// and its release and drop the click, and a mouse press after pad use is
/// itself a device change.
pub(crate) fn refresh_outcome_keys(
    bindings: Res<InputBindings>,
    device: Res<InputDeviceType>,
    q_overlay: Query<Entity, With<OutcomeOverlay>>,
    q_children: Query<&Children>,
    mut q_label: Query<&mut Text, With<KeyChipLabel>>,
) {
    if !bindings.is_changed() && !device.is_changed() {
        return;
    }
    // A missing action drew no chip, so there is none to repaint.
    let Some(key) = bindings
        .get("scenario_advance")
        .map(|action| action.hint_display(*device))
    else {
        return;
    };
    for overlay in &q_overlay {
        for node in q_children.iter_descendants(overlay) {
            if let Ok(mut text) = q_label.get_mut(node) {
                if text.0 != key {
                    text.0.clone_from(&key);
                }
            }
        }
    }
}

/// Resolve scenario advance when there is no queued chapter or retry.
pub(crate) fn advance_unqueued_outcome(
    _: On<AdvanceUnqueuedOutcome>,
    #[cfg(not(target_arch = "wasm32"))] outcome: Res<CurrentOutcome>,
    #[cfg(not(target_arch = "wasm32"))] saved: Option<Res<WorldSaveSession>>,
    #[cfg(not(target_arch = "wasm32"))] mut commands: Commands,
    unsaved: Option<ResMut<UnsavedWork>>,
    mut game_state: Option<ResMut<NextState<GameStates>>>,
) {
    #[cfg(not(target_arch = "wasm32"))]
    if outcome
        .0
        .as_ref()
        .is_some_and(|config| config.outcome == ScenarioOutcomeKind::Defeat)
        && saved
            .as_deref()
            .is_some_and(WorldSaveSession::has_committed_save)
    {
        begin_leave(LeaveTarget::Retry, &mut commands);
        return;
    }
    if unsaved.is_some_and(|mut work| work.stops(GuardedLeave::MainMenu)) {
        return;
    }
    if let Some(state) = game_state.as_deref_mut() {
        state.set(GameStates::MainMenu);
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn on_outcome_load_last_save(
    _: On<Activate>,
    saved: Option<Res<WorldSaveSession>>,
    mut commands: Commands,
) {
    if saved
        .as_deref()
        .is_some_and(WorldSaveSession::has_committed_save)
    {
        begin_leave(LeaveTarget::Retry, &mut commands);
    }
}

/// The outcome overlay's Continue/Retry button: release the lingering
/// `NextScenario` the scenario queued next to its `Outcome` action - the
/// same mechanism the Enter key drives through the loader.
pub(crate) fn on_outcome_advance(
    _activate: On<Activate>,
    mut world: Option<ResMut<NovaEventWorld>>,
) {
    if let Some(world) = world.as_deref_mut() {
        world.release_lingering_next();
    }
}

/// The timed overlay: an outcome declared with `auto_advance_secs` advances its queued
/// LINGERING chain by itself after N REAL seconds - the overlay pauses virtual time, so
/// the wall clock is the only one still moving - via exactly the Continue button's
/// release. The local clock re-arms per outcome (reset on any CurrentOutcome change)
/// and idles when no lingering chain waits (nothing to advance).
///
/// The wall clock keeps running when the window does not have focus, and that
/// is the authored behavior: the cutscene beat the timer paces is the scenario
/// speaking, not the player acting. What the player is owed is the world on the
/// other side of it, which `sync_outcome_pause` hands to the pause menu rather
/// than to a fight nobody is watching.
pub(crate) fn auto_advance_outcome(
    // Optional: headless rigs run without TimePlugin (the menu tests feed
    // their clocks by hand) - no wall clock, no auto-advance.
    time: Option<Res<Time<Real>>>,
    outcome: Res<CurrentOutcome>,
    mut world: Option<ResMut<NovaEventWorld>>,
    mut clock: Local<Option<Timer>>,
) {
    let Some(time) = time else {
        return;
    };
    if outcome.is_changed() {
        *clock = None;
    }
    let Some(secs) = outcome.0.as_ref().and_then(|o| o.auto_advance_secs) else {
        *clock = None;
        return;
    };
    let Some(world) = world.as_deref_mut() else {
        return;
    };
    if !world.next_scenario.as_ref().is_some_and(|next| next.linger) {
        *clock = None;
        return;
    }
    // Finite-check and cap before Timer::from_seconds: an authored 1e300
    // parses fine and `as f32` is inf, which panics Duration construction.
    if !secs.is_finite() {
        *clock = None;
        return;
    }
    let capped = secs.clamp(0.0, nova_scenario::prelude::OUTCOME_AUTO_ADVANCE_MAX_SECS) as f32;
    let timer = clock.get_or_insert_with(|| Timer::from_seconds(capped, TimerMode::Once));
    if timer.tick(time.delta()).just_finished() {
        world.release_lingering_next();
        *clock = None;
    }
}

/// Marker for the FAILED TO START overlay root (runtime content gate).
#[derive(Component)]
pub(crate) struct StartFailureOverlay;

/// Marker for the 2D camera the report is drawn on. Its own component rather
/// than the overlay's, so counting overlays counts modals.
#[derive(Component)]
pub(crate) struct StartFailureCamera;

/// Show the Wesnoth-style refusal report: banner, the scenario's name, one
/// line per content error, and the only road out - Main Menu. Mirrors the
/// outcome overlay's modal shell.
///
/// The report brings its own 2D camera. A refusal ENDS the scenario it was
/// asked to replace, and the scenario camera dies with it, so unlike the
/// outcome overlay this modal has nothing left to be drawn on - the same reason
/// the boot loading screen owns one.
pub(crate) fn sync_start_failure_overlay(
    mut commands: Commands,
    failure: Res<ScenarioStartFailure>,
    q_existing: Query<Entity, Or<(With<StartFailureOverlay>, With<StartFailureCamera>)>>,
) {
    if !failure.is_changed() {
        return;
    }
    for entity in q_existing.iter() {
        commands.entity(entity).despawn();
    }
    let Some(report) = failure.0.as_ref() else {
        return;
    };

    commands.spawn((
        Name::new("Start Failure Camera"),
        StartFailureCamera,
        DespawnOnExit(GameStates::Playing),
        Camera2d,
        bevy::ui::IsDefaultUiCamera,
    ));

    commands
        .spawn((
            StartFailureOverlay,
            DespawnOnExit(GameStates::Playing),
            Name::new("Start Failure Overlay"),
            Pickable {
                should_block_lower: true,
                is_hoverable: false,
            },
            Node {
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..window_root()
            },
            nova_ui::widget::scrim(),
            // Same layer as the outcome overlay (which a refusal clears).
            GlobalZIndex(REPORT_Z),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Name::new("Start Failure Panel"),
                    dialog_node(380.0),
                    ThemedRadius::panel(),
                    panel(),
                ))
                .with_children(|parent| {
                    parent
                        .spawn(dialog_text("Start Failure Text"))
                        .with_children(|parent| {
                            parent.spawn((
                                Name::new("Start Failure Banner"),
                                dialog_span("FAILED TO START", 28.0),
                                TextColor(theme::semantic::THREAT),
                            ));
                            parent.spawn((
                                Name::new("Start Failure Scenario"),
                                dialog_span(report.scenario_name.clone(), 16.0),
                                TextColor(Color::NONE),
                                ThemedText::new(UiColorType::TextBody),
                            ));
                            parent
                                .spawn(dialog_list("Start Failure Issues"))
                                .with_children(|parent| {
                                    for message in &report.messages {
                                        parent.spawn((
                                            Name::new("Start Failure Issue"),
                                            dialog_span(message.clone(), 13.0),
                                            TextColor(Color::NONE),
                                            ThemedText::new(UiColorType::TextMuted),
                                        ));
                                    }
                                });
                        });
                    parent
                        .spawn(dialog_buttons("Start Failure Buttons"))
                        .with_children(|parent| {
                            parent.spawn((
                                Name::new("Start Failure Menu Button"),
                                button("Main Menu"),
                                observe(on_back_to_menu),
                            ));
                        });
                });
        });
}

/// Menu entry clears any stale refusal report (its overlay died with the
/// Playing state; the resource must not re-show it next run).
pub(crate) fn clear_start_failure(mut failure: ResMut<ScenarioStartFailure>) {
    failure.0 = None;
}

/// Free the cursor while the outcome overlay is up (its buttons need a
/// pointer, exactly like the pause overlay). Re-grabbing after a Retry is
/// not this system's job: the old player ship is gone by the time the
/// outcome shows, so the regrab rides the NEXT ship's spawn
/// (`regrab_cursor_on_player_spawn`).
pub(crate) fn sync_outcome_cursor(
    outcome: Res<CurrentOutcome>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if outcome.is_changed() && outcome.0.is_some() {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}

/// Free the cursor while the FAILED TO START report is up, for the same reason
/// the outcome overlay frees it: the report is a modal with a button on it, and
/// the refusal that raised it tore the flight the grab belonged to down.
///
/// Nothing re-grabs behind it. A refusal spawns no ship, so
/// `regrab_cursor_on_player_spawn` never fires, and the one way out of the
/// report leaves `Playing`, where the menu's own cursor handling takes over.
pub(crate) fn sync_start_failure_cursor(
    failure: Res<ScenarioStartFailure>,
    mut cursor: Single<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if failure.is_changed() && failure.0.is_some() {
        cursor.grab_mode = CursorGrabMode::None;
        cursor.visible = true;
    }
}

/// Freeze the simulation while the win/lose overlay is up, exactly like the pause menu.
/// A scene of the scenario's `OnOutcome` handler plays first ([`OutcomePlaysOn`]), and
/// the freeze comes when it ends. Mirror [`CurrentOutcome`] into [`PauseStates`] so
/// entering it fires the same
/// `OnEnter(Paused)` freeze (`pause_clocks` + the `Unpaused` set-gates) that ESC does,
/// and clearing it releases the pause. The overlay's own input stays live because it is
/// a modal over a paused world (the pause overlay is interactive the same way): the
/// buttons dispatch through observers, and the advance input is re-allowed under an
/// outcome by `decide_advance`.
///
/// `CurrentOutcome` says when the pause ends: teardown clears it on Continue/Retry
/// (the queued switch still processes - `state_to_world_system` runs in PostUpdate
/// ungated by pause), and this unpauses on the next frame. The Main Menu / Enter-to-
/// menu paths leave `Playing`, where `force_unpause` already resets the pause, so those
/// need no explicit unpause here.
pub(crate) fn sync_outcome_pause(
    outcome: Res<CurrentOutcome>,
    // Headless rigs without the scenario loader have none: the freeze is at once.
    plays_on: Option<Res<OutcomePlaysOn>>,
    current: Res<State<PauseStates>>,
    policy: Option<Res<FocusPause>>,
    q_window: Query<&Window, With<PrimaryWindow>>,
    mut next: ResMut<NextState<PauseStates>>,
) {
    let scene_ended = plays_on.as_ref().is_some_and(|state| state.is_changed());
    if !outcome.is_changed() && !scene_ended {
        return;
    }
    if outcome.0.is_some() {
        // Either way the outcome takes the screen from whatever was open over it,
        // such as the TAB interface.
        next.set(if plays_on.is_some_and(|state| state.0) {
            PauseStates::Unpaused
        } else {
            PauseStates::Paused
        });
    } else if *current.get() == PauseStates::Paused {
        // An authored `auto_advance_secs` runs on the wall clock, so a timed
        // outcome advances while the player is in another window - and the
        // scenario it advances INTO would then get its first frames with
        // nobody watching. The pause is transferred rather than released: the
        // state never leaves `Paused`, so the clocks are never unheld, and
        // `reconcile_pause_overlay` hands the screen to the ordinary pause menu
        // in the same frame. The new scenario waits for Resume.
        if focus_lost(policy.as_deref(), q_window.iter().next()) {
            return;
        }
        // Only an outcome-driven pause can be live here: the ESC toggle is
        // suppressed while an outcome is shown, so a set outcome is the only
        // reason we could be Paused when it clears.
        next.set(PauseStates::Unpaused);
    }
}

/// Re-grab the cursor when a player ship spawns during play: a Retry reloads the
/// scenario WITHOUT a state transition, so the editor's OnEnter(Scenario) grab never
/// re-fires and the cursor the outcome overlay freed would leak into the replay. Same
/// guards as `restore_cursor` (Playing only), plus unpaused - a spawn cannot race the
/// pause overlay's freed cursor. Grabs unconditionally now, debug builds included; the
/// F11 inspector reclaims it via nova_debug's `sync_inspector_cursor`.
pub(crate) fn regrab_cursor_on_player_spawn(
    _add: On<Add<PlayerSpaceshipMarker>>,
    // A Switch is no spawn: it is made from the interface, which keeps the
    // cursor.
    switch: Option<Res<PlayerControlSwitch>>,
    game_state: Res<State<GameStates>>,
    pause: Res<State<PauseStates>>,
    outcome: Option<Res<CurrentOutcome>>,
    // A plain Query, not Single: an observer must stay a no-op in headless
    // rigs with no window (Single's skip-when-unsatisfied is a system
    // guarantee; not verified for observers, so don't lean on it here).
    mut q_cursor: Query<&mut CursorOptions, With<PrimaryWindow>>,
) {
    if switch.is_some_and(|switch| switch.active()) {
        return;
    }
    if *game_state.get() != GameStates::Playing || pause.get().blocks_flight() {
        return;
    }
    // Symmetric with restore_cursor: never grab out from under a live outcome
    // overlay. Teardown clears the outcome before a Retry's ship respawns, so
    // this is a belt-and-braces guard, not the normal path.
    if outcome.is_some_and(|outcome| outcome.0.is_some()) {
        return;
    }
    let Ok(mut cursor) = q_cursor.single_mut() else {
        return;
    };
    cursor.grab_mode = CursorGrabMode::Locked;
    cursor.visible = false;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn outcome_button_slots_keep_main_menu_in_slot_2_with_or_without_primary() {
        let with_next = OutcomeButtonSlots::resolve(ScenarioOutcomeKind::Victory, true, false);
        assert_eq!(with_next.slot_1, Some(OutcomePrimaryActionType::Continue));
        assert_eq!(with_next.slot_2_label, "Main Menu");

        let standalone = OutcomeButtonSlots::resolve(ScenarioOutcomeKind::Victory, false, false);
        assert_eq!(standalone.slot_1, None);
        assert_eq!(standalone.slot_2_label, "Main Menu");

        let defeat_retry = OutcomeButtonSlots::resolve(ScenarioOutcomeKind::Defeat, true, false);
        assert_eq!(defeat_retry.slot_1, Some(OutcomePrimaryActionType::Retry));
        assert_eq!(defeat_retry.slot_2_label, "Main Menu");
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn saved_world_outcome_shows_the_enter_badge_and_requests_reload() {
        use nova_events::prelude::SectorCoord;
        use nova_world_base::prelude::{create_world, WorldSaveHeader, WORLD_SAVE_VERSION};

        let root = tempfile::tempdir().unwrap();
        let (folder, lock) = create_world(root.path(), "Outcome test").unwrap();
        let header = WorldSaveHeader {
            format: WORLD_SAVE_VERSION.to_string(),
            name: "Outcome test".into(),
            seed: 1,
            role: "base/cadet".into(),
            game_version: nova_info::APP_VERSION.into(),
            saved_at_unix: 0,
            generation: 1,
            player_sector: SectorCoord::ORIGIN,
            credits: 0,
            play_seconds: 0.0,
            hull: "Test ship".into(),
            fleet: default(),
            objectives: vec![],
            chart: default(),
        };
        let mut app = defeat_outcome_app();
        app.insert_resource(WorldSaveSession::opened(folder, lock, &header));
        app.update();
        let world = app.world_mut();
        let primary = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find_map(|(entity, name)| {
                (name.as_str() == "Outcome Primary Button").then_some(entity)
            })
            .expect("the saved defeat has a Load last save button");
        use bevy::ecs::system::RunSystemOnce as _;
        let has_enter_badge = world
            .run_system_once(
                move |children: Query<&Children>, labels: Query<&Text, With<KeyChipLabel>>| {
                    children.iter_descendants(primary).any(|entity| {
                        labels
                            .get(entity)
                            .is_ok_and(|text| text.0.eq_ignore_ascii_case("Enter"))
                    })
                },
            )
            .unwrap();
        assert!(has_enter_badge);

        world.trigger(AdvanceUnqueuedOutcome);
        world.flush();
        assert_eq!(
            world.resource::<crate::leave::PendingLeave>().target,
            LeaveTarget::Retry
        );
        assert!(matches!(
            world.resource::<NextState<GameStates>>(),
            NextState::Unchanged
        ));
    }

    #[test]
    fn outcome_advance_without_a_save_uses_main_menu() {
        let mut app = defeat_outcome_app();
        app.world_mut().trigger(AdvanceUnqueuedOutcome);
        app.world_mut().flush();
        assert!(matches!(
            app.world().resource::<NextState<GameStates>>(),
            NextState::Pending(GameStates::MainMenu)
        ));
        #[cfg(not(target_arch = "wasm32"))]
        assert!(!app
            .world()
            .contains_resource::<crate::leave::PendingLeave>());
    }

    fn defeat_outcome_app() -> App {
        let mut app = App::new();
        app.insert_resource(CurrentOutcome(Some(OutcomeActionConfig::new(
            ScenarioOutcomeKind::Defeat,
            "Your ship was destroyed.",
        ))));
        app.init_resource::<NextState<GameStates>>();
        app.init_resource::<NextState<PauseStates>>();
        app.insert_resource(InputBindings::from_actions(scenario_bindings()));
        app.init_resource::<InputDeviceType>();
        app.add_observer(advance_unqueued_outcome);
        app.add_systems(Update, sync_outcome_overlay);
        app
    }

    #[test]
    fn a_defeat_drains_the_scene_and_gives_its_colour_back() {
        let mut app = App::new();
        app.add_systems(Update, drain_the_defeat_scene);
        let camera = app
            .world_mut()
            .spawn((ScenarioCameraMarker, ColorGrading::default()))
            .id();
        let overlay = app
            .world_mut()
            .spawn((
                OutcomeOverlay {
                    outcome: ScenarioOutcomeKind::Defeat,
                    slot_1: Some(OutcomePrimaryActionType::Retry),
                    scale: CinematicScale::REFERENCE,
                },
                CinematicEntrance::at(1.0),
            ))
            .id();
        let saturation = |app: &App| {
            app.world()
                .get::<ColorGrading>(camera)
                .unwrap()
                .global
                .post_saturation
        };
        app.update();
        app.update();
        assert_eq!(saturation(&app), DEFEAT_SATURATION);
        app.world_mut().despawn(overlay);
        app.update();
        assert_eq!(saturation(&app), 1.0);
    }

    #[test]
    fn outcome_overlay_spawns_spacer_in_slot_1_when_standalone_and_voices_once() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.init_asset::<AudioSource>();
        app.init_resource::<CurrentOutcome>();
        app.init_resource::<InputBindings>();
        app.init_resource::<InputDeviceType>();
        app.insert_resource(SoundBank::load(
            app.world().resource::<AssetServer>(),
            UI_SFX_FILES,
        ));

        #[derive(Resource, Default)]
        struct Played(usize);
        app.init_resource::<Played>();
        app.add_observer(|_ev: On<PlaySound>, mut played: ResMut<Played>| {
            played.0 += 1;
        });
        app.add_systems(Update, sync_outcome_overlay);

        app.world_mut().resource_mut::<CurrentOutcome>().0 = Some(OutcomeActionConfig::new(
            ScenarioOutcomeKind::Victory,
            "Lesson complete.",
        ));
        app.update();

        assert_eq!(app.world().resource::<Played>().0, 1);

        // Verify Outcome Buttons has 2 children: Slot 1 spacer, then Slot 2 Main Menu.
        let buttons_entity = app
            .world_mut()
            .query::<(Entity, &Name)>()
            .iter(app.world())
            .find(|(_, name)| name.as_str() == "Outcome Buttons")
            .map(|(e, _)| e)
            .expect("Outcome Buttons spawned");
        let children: Vec<String> = app
            .world()
            .get::<Children>(buttons_entity)
            .expect("buttons children")
            .iter()
            .filter_map(|child| app.world().get::<Name>(child).map(|n| n.to_string()))
            .collect();
        assert_eq!(
            children,
            vec!["Outcome Primary Spacer", "Outcome Menu Button"]
        );

        // Updating again without changing CurrentOutcome does not re-trigger sound.
        app.update();
        assert_eq!(app.world().resource::<Played>().0, 1);

        app.world_mut()
            .query::<&mut CinematicEntrance>()
            .single_mut(app.world_mut())
            .expect("the overlay is present")
            .age = 2.0;

        // Queuing a NextScenario after the outcome is already shown rebuilds
        // Slot 1 into the primary button without re-playing the sound or
        // restarting the entrance motion.
        let mut events = NovaEventWorld::default();
        events.next_scenario = Some(NextScenarioActionConfig {
            scenario_id: "next_lesson".into(),
            delay: None,
            linger: true,
        });
        app.insert_resource(events);
        app.update();

        assert_eq!(app.world().resource::<Played>().0, 1);
        let entrance = app
            .world_mut()
            .query::<&CinematicEntrance>()
            .single(app.world())
            .expect("the overlay is present after the rebuild");
        assert_eq!(
            entrance.age, 2.0,
            "a rebuild must not play the entrance again"
        );
        let buttons_entity = app
            .world_mut()
            .query::<(Entity, &Name)>()
            .iter(app.world())
            .find(|(_, name)| name.as_str() == "Outcome Buttons")
            .map(|(e, _)| e)
            .expect("Outcome Buttons present after rebuild");
        let children: Vec<String> = app
            .world()
            .get::<Children>(buttons_entity)
            .expect("buttons children")
            .iter()
            .filter_map(|child| app.world().get::<Name>(child).map(|n| n.to_string()))
            .collect();
        assert_eq!(
            children,
            vec!["Outcome Primary Button", "Outcome Menu Button"]
        );
    }
}
