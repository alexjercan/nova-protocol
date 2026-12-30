//! The in-play modal overlays: the win/lose outcome frame and the content
//! gate's FAILED TO START report, plus the cursor and pause they own.

use bevy::{
    prelude::*,
    ui_widgets::{observe, Activate},
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use nova_gameplay::prelude::*;
use nova_hud::prelude::{OutcomeBand, OutcomeScreen};
use nova_input::prelude::{InputBindings, InputDeviceType};
use nova_scenario::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::{window_root, REPORT_Z},
    theme,
    theme::{ActiveUiTheme, UiColorType},
    widget::{metrics, panel, ButtonVariant, KeyChipLabel, ThemedRadius, ThemedText},
};
#[cfg(not(target_arch = "wasm32"))]
use nova_world_base::prelude::WorldSaveSession;

#[cfg(not(target_arch = "wasm32"))]
use crate::pause::on_retry;
use crate::{
    pause::{focus_lost, on_back_to_menu, FocusPause},
    widgets::{
        button, button_variant, dialog_buttons, dialog_list, dialog_node, dialog_span, dialog_text,
    },
};

/// Logical viewport width below which the lower-third outcome bar stacks its
/// right-hand button column under the text block (e.g. `640x600 @ 150%`).
const OUTCOME_NARROW_WIDTH_PX: f32 = 760.0;

/// Fixed button height inside the right-hand outcome button stack so Slot 1
/// (or its empty spacer) and Slot 2 (`Main Menu`) never shift vertically.
const OUTCOME_SLOT_HEIGHT_PX: f32 = 40.0;
const OUTCOME_SLOT_GAP_PX: f32 = 8.0;
const OUTCOME_BUTTON_COL_W_PX: f32 = 228.0;

/// Entrance animation durations (real seconds) for Victory (smooth slide-up)
/// and Defeat (brisk heavy drop-in).
const VICTORY_ENTRANCE_SECS: f32 = 0.45;
const DEFEAT_ENTRANCE_SECS: f32 = 0.18;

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

    /// Whether the `scenario_advance` key (Enter) drives this button.
    fn uses_advance_key(self) -> bool {
        match self {
            Self::Continue | Self::Retry => true,
            #[cfg(not(target_arch = "wasm32"))]
            Self::LoadLastSave => false,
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
/// the queued-switch and narrow-layout snapshots the overlay was built against,
/// so the sync can rebuild when a later event queues a `NextScenario` or when
/// the window crosses the narrow breakpoint.
#[derive(Component)]
pub(crate) struct OutcomeOverlay {
    pub(crate) queued: bool,
    pub(crate) narrow: bool,
}

/// Entrance animation state attached to the lower-third outcome band.
#[derive(Component)]
pub(crate) struct OutcomeEntrance {
    elapsed: f32,
    duration: f32,
    from_y: f32,
}

/// Spawn/despawn the lower-third win/lose overlay to mirror [`CurrentOutcome`].
/// Rebuilds from scratch on outcome change, when the queued-switch snapshot goes
/// stale, or when the viewport crosses [`OUTCOME_NARROW_WIDTH_PX`]. The overlay
/// dies with the outcome (scenario teardown clears the resource) and with the
/// Playing state (`DespawnOnExit`), whichever comes first.
#[expect(
    clippy::too_many_arguments,
    reason = "ECS queries + theme/audio/window"
)]
pub(crate) fn sync_outcome_overlay(
    mut commands: Commands,
    outcome: Res<CurrentOutcome>,
    world: Option<Res<NovaEventWorld>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    theme: Option<Res<ActiveUiTheme>>,
    bindings: Res<InputBindings>,
    device: Res<InputDeviceType>,
    q_window: Query<&Window, With<PrimaryWindow>>,
    #[cfg(not(target_arch = "wasm32"))] saved: Option<Res<WorldSaveSession>>,
    q_existing: Query<(Entity, &OutcomeOverlay)>,
) {
    // What Continue means is whatever the scenario queued: a Victory pairs it
    // with the next chapter, a Defeat with a retry of itself. Nothing queued
    // means the story ends here and Slot 1 stays empty so Main Menu never moves.
    let queued = world
        .as_ref()
        .is_some_and(|world| world.next_scenario.is_some());
    let narrow = q_window
        .iter()
        .next()
        .is_some_and(|win| win.width() < OUTCOME_NARROW_WIDTH_PX);
    let stale = q_existing
        .iter()
        .any(|(_, overlay)| overlay.queued != queued || overlay.narrow != narrow);
    if !outcome.is_changed() && !stale {
        return;
    }
    let is_rebuild = !outcome.is_changed() && !q_existing.is_empty();
    for (entity, _) in q_existing.iter() {
        commands.entity(entity).despawn();
    }
    let Some(config) = outcome.0.as_ref() else {
        return;
    };

    let (banner, accent, sfx, entrance_secs, from_y) = match config.outcome {
        ScenarioOutcomeKind::Victory => (
            "VICTORY",
            theme::semantic::OBJECTIVE,
            UiSfx::ScenarioVictory,
            VICTORY_ENTRANCE_SECS,
            64.0,
        ),
        ScenarioOutcomeKind::Defeat => (
            "DEFEAT",
            theme::semantic::THREAT,
            UiSfx::ScenarioDefeat,
            DEFEAT_ENTRANCE_SECS,
            28.0,
        ),
    };

    // Gated on the OUTCOME changing, not on rebuilds: a queued-switch restack
    // or window resize tears the overlay down and rebuilds it for the same
    // outcome, so the cue must only fire once per outcome.
    if outcome.is_changed() {
        if let Some(bank) = bank.as_ref() {
            commands.trigger(PlaySound::ui(bank.get(sfx), SoundCategoryType::Objective));
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    let load_last_save =
        !queued && saved.is_some() && matches!(config.outcome, ScenarioOutcomeKind::Defeat);
    #[cfg(target_arch = "wasm32")]
    let load_last_save = false;

    let slots = OutcomeButtonSlots::resolve(config.outcome, queued, load_last_save);
    let message = config.message.clone();

    // The advance input runs the primary button when queued, else Main Menu.
    let advance_key = bindings
        .get("scenario_advance")
        .map(|action| action.hint_display(*device));
    let primary_uses_advance = slots
        .slot_1
        .is_some_and(OutcomePrimaryActionType::uses_advance_key);
    let primary_key = primary_uses_advance
        .then_some(advance_key.as_deref())
        .flatten();
    let menu_key = (!primary_uses_advance)
        .then_some(advance_key.as_deref())
        .flatten();

    let band_bg = theme
        .as_deref()
        .map(|t| t.color(UiColorType::Background).with_alpha(0.95))
        .unwrap_or_else(|| Color::srgba(0.0, 0.0, 0.0, 0.95));
    let band_border = theme
        .as_deref()
        .map(|t| t.color(UiColorType::Accent).with_alpha(0.40))
        .unwrap_or_else(|| accent.with_alpha(0.40));

    let pad_x = if narrow { 20.0 } else { 56.0 };
    let pad_y = if narrow { 18.0 } else { 28.0 };
    let banner_size = if narrow { 36.0 } else { 56.0 };
    let message_size = if narrow { 14.0 } else { 17.0 };

    commands
        .spawn((
            OutcomeOverlay { queued, narrow },
            OutcomeScreen,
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
            Node {
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::FlexEnd,
                align_items: AlignItems::Stretch,
                ..window_root()
            },
            GlobalZIndex(REPORT_Z),
        ))
        .with_children(|parent| {
            // Subtle top cinematic letterbox bar on wide viewports.
            if !narrow {
                parent.spawn((
                    Name::new("Outcome Top Bar"),
                    Node {
                        position_type: PositionType::Absolute,
                        top: Val::Px(0.0),
                        left: Val::Px(0.0),
                        right: Val::Px(0.0),
                        height: Val::Px(32.0),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.84)),
                ));
            }

            // Lower-third outcome band. On a rebuild (e.g. NextScenario arriving
            // late or viewport crossing the narrow breakpoint), start already
            // settled so the entrance motion does not replay.
            let initial_elapsed = if is_rebuild { entrance_secs } else { 0.0 };
            let initial_y = if is_rebuild { 0.0 } else { from_y };
            parent
                .spawn((
                    Name::new("Outcome Panel"),
                    OutcomeBand,
                    OutcomeEntrance {
                        elapsed: initial_elapsed,
                        duration: entrance_secs,
                        from_y,
                    },
                    UiTransform::from_translation(Val2::px(0.0, initial_y)),
                    Node {
                        width: Val::Percent(100.0),
                        flex_direction: if narrow {
                            FlexDirection::Column
                        } else {
                            FlexDirection::Row
                        },
                        align_items: if narrow {
                            AlignItems::Stretch
                        } else {
                            AlignItems::FlexEnd
                        },
                        justify_content: JustifyContent::SpaceBetween,
                        column_gap: Val::Px(36.0),
                        row_gap: Val::Px(16.0),
                        padding: UiRect::axes(Val::Px(pad_x), Val::Px(pad_y)),
                        border: UiRect::top(Val::Px(1.0)),
                        ..default()
                    },
                    BackgroundColor(band_bg),
                    BorderColor::all(band_border),
                ))
                .with_children(|parent| {
                    // Left column: accent rule + banner + message (decoupled from buttons).
                    parent
                        .spawn((
                            Name::new("Outcome Text"),
                            Node {
                                flex_direction: FlexDirection::Column,
                                flex_grow: 1.0,
                                flex_shrink: 1.0,
                                min_width: Val::Px(0.0),
                                row_gap: Val::Px(metrics::GAP_S),
                                padding: UiRect::left(Val::Px(18.0)),
                                border: UiRect::left(Val::Px(5.0)),
                                ..default()
                            },
                            BorderColor::all(accent),
                        ))
                        .with_children(|parent| {
                            parent.spawn((
                                Name::new("Outcome Banner"),
                                dialog_span(banner, banner_size),
                                TextColor(accent),
                            ));
                            if let Some(message) = message {
                                parent.spawn((
                                    Name::new("Outcome Message"),
                                    dialog_span(message, message_size),
                                    TextColor(Color::NONE),
                                    ThemedText::new(UiColorType::TextBody),
                                ));
                            }
                        });

                    // Right column: fixed 2-slot button stack. Slot 1 is always
                    // Continue/Retry/Load or an empty spacer of the exact same
                    // height, so Main Menu always sits in Slot 2.
                    parent
                        .spawn((
                            Name::new("Outcome Buttons"),
                            Node {
                                width: if narrow {
                                    Val::Percent(100.0)
                                } else {
                                    Val::Px(OUTCOME_BUTTON_COL_W_PX)
                                },
                                flex_shrink: 0.0,
                                flex_direction: FlexDirection::Column,
                                align_items: AlignItems::Stretch,
                                row_gap: Val::Px(OUTCOME_SLOT_GAP_PX),
                                ..default()
                            },
                        ))
                        .with_children(|parent| {
                            // Slot 1
                            if let Some(action) = slots.slot_1 {
                                let label = action.label();
                                match action {
                                    OutcomePrimaryActionType::Continue
                                    | OutcomePrimaryActionType::Retry => {
                                        parent.spawn((
                                            Name::new("Outcome Primary Button"),
                                            button_variant(
                                                label,
                                                ButtonVariant::Default,
                                                primary_key,
                                            ),
                                            observe(on_outcome_advance),
                                        ));
                                    }
                                    #[cfg(not(target_arch = "wasm32"))]
                                    OutcomePrimaryActionType::LoadLastSave => {
                                        parent.spawn((
                                            Name::new("Outcome Primary Button"),
                                            button(label),
                                            observe(on_retry),
                                        ));
                                    }
                                }
                            } else {
                                parent.spawn((
                                    Name::new("Outcome Primary Spacer"),
                                    Node {
                                        height: Val::Px(OUTCOME_SLOT_HEIGHT_PX),
                                        width: Val::Percent(100.0),
                                        ..default()
                                    },
                                ));
                            }

                            // Slot 2 (always Main Menu)
                            parent.spawn((
                                Name::new("Outcome Menu Button"),
                                button_variant(
                                    slots.slot_2_label,
                                    ButtonVariant::Default,
                                    menu_key,
                                ),
                                observe(on_back_to_menu),
                            ));
                        });
                });
        });
}

/// Smoothly ease the lower-third outcome band into place on the real clock
/// (virtual time is paused while the outcome overlay is up).
pub(crate) fn animate_outcome_overlay(
    time: Option<Res<Time<Real>>>,
    mut q_panel: Query<(&mut OutcomeEntrance, &mut UiTransform)>,
) {
    let Some(time) = time else {
        return;
    };
    let dt = time.delta_secs();
    for (mut entrance, mut transform) in &mut q_panel {
        if entrance.elapsed >= entrance.duration {
            if transform.translation != Val2::ZERO {
                transform.translation = Val2::ZERO;
            }
            continue;
        }
        entrance.elapsed = (entrance.elapsed + dt).min(entrance.duration);
        let t = (entrance.elapsed / entrance.duration).clamp(0.0, 1.0);
        // Cubic ease-out for a crisp landing.
        let eased = 1.0 - (1.0 - t).powi(3);
        let y = entrance.from_y * (1.0 - eased);
        transform.translation = Val2::px(0.0, y);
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
            .query::<&OutcomeEntrance>()
            .single(app.world())
            .expect("OutcomeEntrance present after rebuild");
        assert!(
            entrance.elapsed >= entrance.duration,
            "rebuild must not restart entrance animation"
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
