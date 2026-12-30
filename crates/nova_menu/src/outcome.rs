//! The in-play modal overlays: the win/lose outcome frame and the content
//! gate's FAILED TO START report, plus the cursor and pause they own.

use bevy::{
    prelude::*,
    ui_widgets::{observe, Activate},
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use nova_gameplay::prelude::*;
use nova_hud::prelude::OutcomeScreen;
use nova_input::prelude::{InputBindings, InputDeviceType};
use nova_scenario::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::{window_root, REPORT_Z},
    theme,
    theme::UiColorType,
    widget::{panel, ButtonVariant, KeyChipLabel, ThemedRadius, ThemedText},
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

/// Marker for the outcome overlay root (see `sync_outcome_overlay`). Carries
/// the queued-switch snapshot the overlay was built against, so the sync can
/// rebuild when a LATER event queues a NextScenario under a shown outcome -
/// otherwise the buttons/hint would say Main Menu while Enter actually
/// releases the queued switch.
#[derive(Component)]
pub(crate) struct OutcomeOverlay {
    pub(crate) queued: bool,
}

/// Spawn/despawn the win/lose overlay to mirror [`CurrentOutcome`]. Rebuilds
/// from scratch on outcome change OR when the queued-switch snapshot goes
/// stale - an outcome flips at most once per scenario, so there is nothing
/// worth diffing. The overlay dies with the outcome (scenario teardown
/// clears the resource) and with the Playing state (`DespawnOnExit`),
/// whichever comes first.
pub(crate) fn sync_outcome_overlay(
    mut commands: Commands,
    outcome: Res<CurrentOutcome>,
    world: Option<Res<NovaEventWorld>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    bindings: Res<InputBindings>,
    device: Res<InputDeviceType>,
    #[cfg(not(target_arch = "wasm32"))] saved: Option<Res<WorldSaveSession>>,
    q_existing: Query<(Entity, &OutcomeOverlay)>,
) {
    // What Continue means is whatever the scenario queued: a Victory pairs it
    // with the next chapter, a Defeat with a retry of itself. Nothing queued
    // means the story ends here and the only road is back to the menu.
    let queued = world
        .as_ref()
        .is_some_and(|world| world.next_scenario.is_some());
    let stale = q_existing
        .iter()
        .any(|(_, overlay)| overlay.queued != queued);
    if !outcome.is_changed() && !stale {
        return;
    }
    for (entity, _) in q_existing.iter() {
        commands.entity(entity).despawn();
    }
    let Some(config) = outcome.0.as_ref() else {
        return;
    };

    let (banner, accent) = match config.outcome {
        ScenarioOutcomeKind::Victory => ("VICTORY", theme::semantic::OBJECTIVE),
        ScenarioOutcomeKind::Defeat => ("DEFEAT", theme::semantic::THREAT),
    };

    // A DEFEAT gets a voice; a victory does not, and the asymmetry is the
    // point. The game has no per-objective failure - an objective is either on
    // the panel or gone, and gone is completion (`nova_hud::objective_feedback`)
    // - so a run ending badly is the only real failure the player can be told
    // about, and it currently arrives in silence. A victory does not: the last
    // objective clearing has already chimed `objective_complete` a beat
    // earlier, and stacking the fanfare on top of it would be the same event
    // twice. If per-objective failure is ever a mechanic, this cue moves there
    // and the banner keeps whatever the panel does not cover.
    //
    // Gated on the OUTCOME changing, not on the rebuild: a queued-switch
    // restack tears the overlay down and builds it again against the same
    // defeat, and a cue that followed the rebuild would sound twice for one
    // loss.
    if outcome.is_changed() && matches!(config.outcome, ScenarioOutcomeKind::Defeat) {
        if let Some(bank) = bank.as_ref() {
            commands.trigger(PlaySound::ui(
                bank.get(UiSfx::ObjectiveFail),
                SoundCategoryType::Objective,
            ));
        }
    }
    let primary = queued.then_some(match config.outcome {
        ScenarioOutcomeKind::Victory => "Continue",
        ScenarioOutcomeKind::Defeat => "Retry",
    });
    // A Defeat in a saved world with nothing queued (the open world's death)
    // offers the last save, through the pause menu's Load last save. The
    // advance input still goes to the menu. The web build keeps no saved worlds.
    #[cfg(not(target_arch = "wasm32"))]
    let load_last_save =
        !queued && saved.is_some() && matches!(config.outcome, ScenarioOutcomeKind::Defeat);
    let message = config.message.clone();
    // The advance input runs the primary button, else Main Menu. That button
    // names the key the player has bound; a missing action draws no chip.
    let advance_key = bindings
        .get("scenario_advance")
        .map(|action| action.hint_display(*device));
    let primary_key = primary.and(advance_key.as_deref());
    let menu_key = if primary.is_none() {
        advance_key.as_deref()
    } else {
        None
    };

    commands
        .spawn((
            OutcomeOverlay { queued },
            OutcomeScreen,
            DespawnOnExit(GameStates::Playing),
            Name::new("Outcome Overlay"),
            // Same modal rule as the pause overlay: nothing beneath this
            // (HUD, editor panels) may receive clicks through it.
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
            // Below the pause overlay as a defensive ordering, though the two no
            // longer coexist: a shown outcome holds its own pause and the panel is
            // reconciled away, so neither can stack over the other.
            GlobalZIndex(REPORT_Z),
        ))
        .with_children(|parent| {
            parent
                .spawn((
                    Name::new("Outcome Panel"),
                    dialog_node(320.0),
                    ThemedRadius::panel(),
                    panel(),
                ))
                .with_children(|parent| {
                    parent
                        .spawn(dialog_text("Outcome Text"))
                        .with_children(|parent| {
                            parent.spawn((
                                Name::new("Outcome Banner"),
                                dialog_span(banner, 32.0),
                                TextColor(accent),
                            ));
                            if let Some(message) = message {
                                parent.spawn((
                                    Name::new("Outcome Message"),
                                    dialog_span(message, 16.0),
                                    TextColor(Color::NONE),
                                    ThemedText::new(UiColorType::TextBody),
                                ));
                            }
                        });
                    parent
                        .spawn(dialog_buttons("Outcome Buttons"))
                        .with_children(|parent| {
                            if let Some(primary) = primary {
                                parent.spawn((
                                    Name::new("Outcome Primary Button"),
                                    button_variant(primary, ButtonVariant::Default, primary_key),
                                    observe(on_outcome_advance),
                                ));
                            }
                            #[cfg(not(target_arch = "wasm32"))]
                            if load_last_save {
                                parent.spawn((
                                    Name::new("Outcome Primary Button"),
                                    button("Load last save"),
                                    observe(on_retry),
                                ));
                            }
                            parent.spawn((
                                Name::new("Outcome Menu Button"),
                                button_variant("Main Menu", ButtonVariant::Default, menu_key),
                                observe(on_back_to_menu),
                            ));
                        });
                });
        });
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
