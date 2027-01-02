//! The main menu: the game's front door.
//!
//! `NovaMenuPlugin` owns [`GameStates::MainMenu`]: a small panel anchored to the
//! bottom-right of the screen with the game title and New Game / Sandbox /
//! Settings / Exit buttons, drawn over a live ambient scene - the
//! `menu_ambience` scenario (nova_assets), where an AI ship flies a real
//! thruster-driven orbit around a planetoid's gravity well (its
//! AIControllerConfig orbit directive engages the ORBIT autopilot), watched by a
//! fixed cinematic camera with the status bar hidden. New Game opens the world
//! setup modal, whose Create starts the open world on the typed seed. Create and
//! Sandbox write [`GameMode`] and hand off to [`GameStates::Playing`]; the
//! editor (`nova_editor`) only comes up in `Sandbox` mode, and the menu's own
//! `OnEnter(Playing)` system loads the New Game scenario in `NewGame` mode.
//!
//! `nova_core`'s `AppBuilder` adds this plugin (and routes `Loading -> MainMenu`
//! instead of `Loading -> Playing`) only for the default editor app; examples
//! that supply their own game plugins never see the menu.
#![warn(missing_docs)]

use bevy::{
    prelude::*,
    state::state::{StateTransition, StateTransitionSystems},
};
use nova_assets::prelude::{GameAssets, ModQuarantine, ReloadContent};
use nova_command::prelude::CommandTerminal;
use nova_gameplay::prelude::*;
use nova_hud::prelude::{HudVisibility, MessageNextType, RibbonModeType, StatusBarSetting};
use nova_input::prelude::MouseInvertY;
use nova_interface::prelude::NovaOsCloseTransition;
use nova_scenario::prelude::{CurrentOutcome, ScenarioStartFailure, UnloadScenario};
use nova_sound::prelude::SoundSwitchType;
use nova_ui::{
    prelude::{in_input_mode, InputMode},
    theme::{SelectedUiTheme, UiThemeSystems},
    widget::{button_on_setting, TextFieldSystems},
};

/// Glob-import surface: `use nova_menu::prelude::*` brings [`NovaMenuPlugin`]
/// and [`NewGameScenario`] into scope.
pub mod prelude {
    #[cfg(not(target_arch = "wasm32"))]
    pub use super::load_screen::{
        run_world_load, worlds_view, WorldLoadRefusalType, WorldRowStateType, WorldRowView,
    };
    pub use super::{
        ambience::MENU_BACKDROP_ENV,
        pause::FocusPause,
        settings::{
            FieldNoteSetting, FocusPauseSetting, TrainingPromptSetting, UiScaleSetting,
            VsyncSetting, WindowModeSetting, SETTINGS_PANEL_H, SETTINGS_PANEL_MAX_H_PCT,
            SETTINGS_PANEL_MAX_W, SETTINGS_PANEL_WIDTH_PCT,
        },
        settings_store::{
            load_settings, save_settings, GraphicsPresetSetting, PersistedSettings,
            SettingsStoreAccess, SettingsStorePlugin, SettingsStoreRoot,
        },
        training_store::{
            allow_training_saves, load_training, save_training, PersistedTraining,
            TrainingProgressPlugin, TrainingStoreAccess,
        },
        world_setup::{run_new_world, NewWorldDone, NewWorldRefusalType, SeedStart},
        NewGameScenario, NovaMenuPlugin, SurfaceCursorPlugin,
    };
}

mod achievements;
mod ambience;
mod back_out;
#[cfg(not(target_arch = "wasm32"))]
mod leave;
#[cfg(not(target_arch = "wasm32"))]
mod load_screen;
mod menu_fit;
mod menu_keys;
mod menu_ui;
mod mods;
mod outcome;
mod pause;
mod portal;
mod preview;
mod safe_mode;
#[cfg(not(target_arch = "wasm32"))]
mod save_status;
mod scenarios;
mod settings;
mod settings_store;
mod training;
mod training_store;
mod widgets;
mod world_setup;
#[cfg(not(target_arch = "wasm32"))]
mod world_stopped;

use achievements::{
    achievements_details_dirty, achievements_list_dirty, refresh_achievements_details,
    refresh_achievements_list, sync_achievement_rows, SelectedAchievement,
};
use ambience::{
    advance_menu_backdrop, hide_hud_chrome, load_menu_ambience, restore_hud_chrome,
    stage_menu_camera, unload_menu_ambience,
};
use back_out::back_out_of_the_menu_screen;
#[cfg(not(target_arch = "wasm32"))]
use load_screen::{
    end_faulted_world, poll_world_checks, poll_world_open, refresh_continue, refresh_load_details,
    refresh_load_list, refuse_resumed_world, SelectedWorldSlug, WorldChecks, WorldDeleteStep,
    WorldListings, WorldOpen,
};
use menu_fit::{fit_menu, MenuRoomType};
use menu_keys::{menu_has_the_keys, show_keyed_row, step_menu_with_keys};
use menu_ui::{setup_menu_ui, start_new_game_scenario};
use mods::{
    mod_details_dirty, mods_list_dirty, refresh_mod_details, refresh_mods_list,
    sync_mod_checkboxes, ModsActiveTab, SelectedModId,
};
use nova_achievements::prelude::{
    allow_achievement_saves, AchievementStoreRoot, AchievementsPlugin,
};
use nova_training::prelude::{FieldNoteRotation, TrainingCatalog};
#[cfg(not(target_arch = "wasm32"))]
use nova_world_base::prelude::{WorldResumeRefused, WorldSaveSession, WorldSectorFaulted};
use outcome::{
    advance_unqueued_outcome, animate_outcome_overlay, auto_advance_outcome, clear_start_failure,
    drain_the_defeat_scene, refresh_outcome_keys, regrab_cursor_on_player_spawn,
    sync_outcome_cursor, sync_outcome_overlay, sync_outcome_pause, sync_start_failure_cursor,
    sync_start_failure_overlay,
};
use pause::{
    apply_focus_pause_setting, force_unpause, hold_clocks_for_pause_menu,
    keep_frozen_cursor_released, open_command_shell, pause_on_focus_loss, reconcile_pause_overlay,
    release_clocks_for_pause_menu, release_cursor, restore_cursor, toggle_pause, FocusPause,
};
use portal::{
    disarm_uninstall_on_other_press, drive_update_choreography, UninstallStep, UpdateRequested,
};
#[cfg(not(target_arch = "wasm32"))]
use save_status::sync_save_notice;
pub use scenarios::NewGameScenario;
use scenarios::{
    poll_scenario_thumbnail, refresh_scenario_details, refresh_scenarios_list,
    scenario_details_dirty, scenarios_list_dirty, CollapsedCampaigns, PendingScenarioThumbnail,
    SelectedScenarioId,
};
use settings::{
    apply_settings_rebind, disarm_reset_on_other_press, on_graphics_field, on_graphics_preset,
    on_sensitivity_slider_change, on_volume_slider_change, refresh_settings_tab,
    settings_tab_dirty, sync_sensitivity_slider, sync_volume_slider, FieldNoteSetting,
    FocusPauseSetting, PendingRebind, ResetBindingsStep, SettingsActiveTab, SettingsControlsGroup,
    TrainingPromptSetting, UiScaleSetting, VsyncSetting, WindowModeSetting,
};
use settings_store::SettingsStorePlugin;
use training::{
    advance_lesson_loops, poll_lesson_media, practise_with_the_key, refresh_training_details,
    refresh_training_list, reopen_practised_lesson, show_selected_lesson, step_lesson_with_keys,
    sync_lesson_rows, sync_menu_aside, training_details_dirty, training_list_dirty,
    PendingLessonMedia, PractisedLesson, SelectedLesson, ShowSelectedLesson,
};
use training_store::TrainingProgressPlugin;
use widgets::refresh_back_keys;

/// The cursor rule for the frozen surfaces every game app has: the TAB
/// interface, the command modal and the debug window (`PauseStates::Debug`)
/// free the cursor on the way in and give flight its lock back on the way
/// out, and a frozen surface keeps it free against a flight reconciler that
/// runs later in the frame. This is the one owner of the cursor in those
/// states; `nova_debug` does not touch it.
///
/// [`NovaMenuPlugin`] adds it. `nova_core`'s `AppBuilder` adds it to an app
/// with its own game plugins unless that app already has it, alone or through
/// [`NovaMenuPlugin`]: that app has no menu screens, but it has the TAB
/// interface, and without this rule the interface opens over a locked,
/// hidden cursor.
pub struct SurfaceCursorPlugin;

impl Plugin for SurfaceCursorPlugin {
    fn build(&self, app: &mut App) {
        for surface in [
            PauseStates::Interface,
            PauseStates::Commands,
            PauseStates::Debug,
        ] {
            app.add_systems(OnEnter(surface), release_cursor);
            app.add_systems(OnExit(surface), restore_cursor);
        }
        app.add_systems(
            PostUpdate,
            keep_frozen_cursor_released.run_if(in_state(GameStates::Playing)),
        );
    }
}

/// The main-menu plugin: owns [`GameStates::MainMenu`] and the settings/mods/
/// scenarios screens.
///
/// On `OnEnter(MainMenu)` it loads the ambient backdrop scenario and builds the
/// menu UI; `Update` runs the button/colour, settings-sync, mods-screen refresh
/// and update-choreography systems; the world setup modal's Create and the
/// Sandbox button write [`GameMode`] and hand off to [`GameStates::Playing`].
/// Added by `nova_core`'s `AppBuilder` only for the default editor app.
pub struct NovaMenuPlugin;

impl Plugin for NovaMenuPlugin {
    fn build(&self, app: &mut App) {
        // HudVisibility is owned by another plugin in the assembled app.
        // init_resource is idempotent, so initing it here too lets the menu
        // plugin stand alone in slim and headless-test apps.
        app.init_resource::<HudVisibility>();
        app.init_resource::<ModsActiveTab>();
        app.init_resource::<SelectedModId>();
        app.init_resource::<SelectedScenarioId>();
        app.init_resource::<NewGameScenario>();
        app.init_resource::<PendingScenarioThumbnail>();
        app.init_resource::<ambience::MenuCameraMemory>();
        app.init_resource::<ambience::MenuBackdropRotation>();
        // The backdrop's `BackdropDone` flag lives on the scenario event
        // world, which `GameEventsPlugin` owns in the assembled app. Initing
        // it here too lets the menu stand alone in slim and headless rigs.
        app.init_resource::<nova_scenario::prelude::NovaEventWorld>();
        app.init_resource::<CollapsedCampaigns>();
        #[cfg(not(target_arch = "wasm32"))]
        if !app.world().contains_resource::<world_setup::WorldsRoot>() {
            app.insert_resource(world_setup::WorldsRoot(nova_assets::storage::worlds_root()));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            app.init_resource::<WorldListings>();
            app.init_resource::<WorldChecks>();
            app.init_resource::<WorldOpen>();
            app.init_resource::<SelectedWorldSlug>();
            app.init_resource::<WorldDeleteStep>();
        }
        // The handbook's material and the player's record of it. The CATALOG is
        // merged content: `register_bundles` inserts the base bundle's lessons
        // plus every enabled mod's over this empty default, so a rig with no
        // asset stack (slim apps, headless tests) still has the resource the
        // screen reads. The RECORD belongs to `TrainingProgressPlugin`, which
        // owns the resource and both directions of its store; adding it under
        // a guard is what keeps the menu standing alone in a slim rig.
        app.init_resource::<TrainingCatalog>();
        // The session's field-note rotation, shared with the loading screens'
        // own slot so a note the player just read on a load does not come
        // straight back on the menu. `LoadingScreenPlugin` inits the same
        // resource; whoever gets there first wins, and init_resource is
        // idempotent, which is what lets the menu stand alone.
        app.init_resource::<FieldNoteRotation>();
        if !app.is_plugin_added::<TrainingProgressPlugin>() {
            app.add_plugins(TrainingProgressPlugin::default());
        }
        // The handbook is where a lesson is read, so the menu is what turns a
        // reading progress store into a writing one - the same bargain the
        // settings panel strikes with `allow_settings_saves`.
        training_store::allow_training_saves(app);
        app.init_resource::<MenuRoomType>();
        app.init_resource::<SelectedLesson>();
        app.init_resource::<PendingLessonMedia>();
        app.init_resource::<UpdateRequested>();
        // Ungated by menu state on purpose - an update started from the
        // menu must complete even if the player closes it mid-flight.
        app.add_systems(Update, drive_update_choreography);
        // The editor and gameplay want the same app-global UI wiring; whoever
        // gets there first adds it.
        if !app.is_plugin_added::<nova_ui::NovaUiPlugin>() {
            app.add_plugins(nova_ui::NovaUiPlugin);
        }

        // The store owns the settings resources and the load that fills them.
        // `AppBuilder` adds it to every app, menu or not, so it is normally
        // already here; adding it under a guard is what keeps the menu standing
        // alone in slim and headless-test rigs.
        if !app.is_plugin_added::<SettingsStorePlugin>() {
            app.add_plugins(SettingsStorePlugin::from_env());
        }
        // The panel below is what earns the store its write direction: this is
        // where a player asks for a setting to be KEPT. An app without one
        // reads the file and leaves it alone.
        settings_store::allow_settings_saves(app);
        // The achievement record lives beside the settings and the training
        // record, so the settings root override redirects it too. Read after
        // the settings store is in, and inserted before the plugin's own
        // `init_resource`, so a test root wins.
        if !app.world().contains_resource::<AchievementStoreRoot>() {
            let root = app
                .world()
                .get_resource::<settings_store::SettingsStoreRoot>()
                .and_then(|root| root.0.clone());
            app.insert_resource(AchievementStoreRoot(root));
        }
        if !app.is_plugin_added::<AchievementsPlugin>() {
            app.add_plugins(AchievementsPlugin::default());
        }
        // The shipped game is the app that keeps the record, the same bargain
        // as the training record above.
        allow_achievement_saves(app);
        app.init_resource::<SelectedAchievement>();
        app.init_resource::<SettingsActiveTab>();
        app.init_resource::<SettingsControlsGroup>();
        app.init_resource::<PendingRebind>();
        // A destructive button asks twice. The step resources outlive a screen,
        // so a menu entry or a pause drops an ask the player walked away from.
        app.init_resource::<ResetBindingsStep>();
        app.init_resource::<UninstallStep>();
        app.add_observer(disarm_reset_on_other_press);
        app.add_observer(disarm_uninstall_on_other_press);
        app.add_systems(OnEnter(GameStates::MainMenu), disarm_confirmations);
        app.add_systems(OnEnter(PauseStates::Paused), disarm_confirmations);
        app.add_observer(on_volume_slider_change);
        app.add_observer(on_sensitivity_slider_change);
        app.add_observer(on_graphics_preset);
        app.add_observer(on_graphics_field);
        app.add_observer(button_on_setting::<SelectedUiTheme>);
        app.add_observer(button_on_setting::<WindowModeSetting>);
        app.add_observer(button_on_setting::<VsyncSetting>);
        app.add_observer(button_on_setting::<TrainingPromptSetting>);
        app.add_observer(button_on_setting::<FieldNoteSetting>);
        app.add_observer(button_on_setting::<RibbonModeType>);
        app.add_observer(button_on_setting::<StatusBarSetting>);
        app.add_observer(button_on_setting::<MessageNextType>);
        app.add_observer(button_on_setting::<InterfaceTimeType>);
        app.add_observer(button_on_setting::<FocusPauseSetting>);
        app.add_observer(button_on_setting::<UiScaleSetting>);
        app.add_observer(button_on_setting::<MouseInvertY>);
        app.add_observer(button_on_setting::<SoundSwitchType>);
        app.add_systems(Update, (sync_volume_slider, sync_sensitivity_slider));
        // Ungated by menu state: the SAME body is the pause overlay's, which
        // only exists while playing.
        app.add_systems(
            Update,
            (
                // The capture runs FIRST: a rebind taken this frame is what the
                // rows redraw from, so the chip stops prompting on the same
                // frame the key lands rather than a frame later.
                (
                    apply_settings_rebind,
                    refresh_settings_tab.run_if(settings_tab_dirty),
                )
                    .chain(),
            ),
        );

        app.add_systems(
            OnEnter(GameStates::MainMenu),
            (
                load_menu_ambience,
                ambience::spawn_menu_ui_camera,
                setup_menu_ui,
                hide_hud_chrome,
            ),
        );
        // EVERY exit from the menu unloads the backdrop, so no exit path
        // can leak a simulating scenario. OnExit runs before OnEnter(Playing),
        // so New Game's LoadScenario still lands after this unload.
        app.add_systems(
            OnExit(GameStates::MainMenu),
            (restore_hud_chrome, unload_menu_ambience),
        );
        app.add_systems(
            Update,
            (
                // Cut first, so the camera a cut's load spawns is staged in the
                // same frame instead of showing the loader's default pose.
                (advance_menu_backdrop, stage_menu_camera).chain(),
                sync_mod_checkboxes,
            )
                .run_if(in_state(GameStates::MainMenu)),
        );
        // After the field's own systems, so a name or seed typed this frame is refused
        // or accepted before anything repaints the field. The role details
        // rebuild on the frame a role is selected or the modal opens. The
        // preview runs first so its `SeedStart` lands before the check reads it.
        app.add_systems(
            Update,
            (
                world_setup::refresh_seed_preview
                    .after(TextFieldSystems)
                    .before(world_setup::read_world_setup),
                world_setup::read_world_setup.after(TextFieldSystems),
                // A keyed role lands in the details on its own frame.
                world_setup::step_start_role_with_keys
                    .run_if(in_input_mode(InputMode::Normal))
                    .before(world_setup::refresh_start_role_details),
                world_setup::refresh_start_role_details,
                world_setup::sync_world_setup_tag,
                world_setup::gate_new_game,
                world_setup::isolate_role_hull_wheel
                    .before(nova_ui::screen::scroll_viewports)
                    .before(preview::drive_menu_preview_orbits)
                    .before(back_out_of_the_menu_screen),
            )
                .run_if(in_state(GameStates::MainMenu)),
        );
        // The menu's 3D previews: the shared hull turntables,
        // then the menu's own scenes, built the frame a preview node appears
        // or changes and sized to the node once it is laid out. Project labels
        // after the shared turntable has moved. The
        // interface adds the same preview plugin; one app keeps one.
        if !app.is_plugin_added::<nova_hud::prelude::PreviewPlugin>() {
            app.add_plugins(nova_hud::prelude::PreviewPlugin);
        }
        app.add_message::<bevy::input::mouse::MouseMotion>();
        app.add_message::<bevy::input::mouse::MouseWheel>();
        app.add_systems(
            Update,
            (
                preview::build_menu_previews,
                preview::sync_menu_preview_lights,
                preview::drive_menu_preview_orbits,
                preview::drive_menu_preview_cameras,
                preview::resize_menu_preview_targets,
                preview::project_menu_preview_labels.after(nova_hud::prelude::PreviewSystems),
            )
                .chain()
                .run_if(in_state(GameStates::MainMenu)),
        );
        // Safe mode's one report, owed on the front door once per recovery.
        // `resource_exists`-gated: a menu rig without the content pipeline has
        // no quarantine to report.
        app.add_systems(
            Update,
            safe_mode::sync_mod_report_overlay
                .run_if(in_state(GameStates::MainMenu))
                .run_if(resource_exists::<ModQuarantine>),
        );
        // Chained so a default selection made while rebuilding the list is
        // rendered by the details refresh in the SAME frame.
        app.add_systems(
            Update,
            (
                refresh_mods_list.run_if(mods_list_dirty),
                refresh_mod_details.run_if(mod_details_dirty),
            )
                .chain()
                .run_if(in_state(GameStates::MainMenu)),
        );
        // Same same-frame chain rule as the mods screen above.
        app.add_systems(
            Update,
            (
                poll_scenario_thumbnail,
                refresh_scenarios_list.run_if(scenarios_list_dirty),
                refresh_scenario_details.run_if(scenario_details_dirty),
            )
                .chain()
                .run_if(in_state(GameStates::MainMenu)),
        );
        // The Load picker's list and details, chained the same way: the list
        // writes the default/repaired selection, the details pane renders it
        // in the same frame. Each runs off `resource_changed`, not a dirty
        // function - nothing here has a live registry to watch, only the
        // three resources `on_load_screen`, `poll_world_open`, the delete
        // flow and `poll_world_checks` write. Continue redraws last, from the
        // same `WorldListings` a delete or a refusal wrote this frame.
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            (
                poll_world_checks,
                poll_world_open,
                refresh_load_list.run_if(resource_changed::<WorldListings>),
                refresh_load_details.run_if(
                    resource_changed::<WorldListings>
                        .or_else(resource_changed::<SelectedWorldSlug>)
                        .or_else(resource_changed::<WorldDeleteStep>),
                ),
                refresh_continue.run_if(resource_changed::<WorldListings>),
            )
                .chain()
                .run_if(in_state(GameStates::MainMenu)),
        );
        // After every system that spawns a part of the menu and before the
        // kit paints, so a new part shows its size on its first frame.
        let fit = fit_menu
            .before(sync_menu_aside)
            .before(UiThemeSystems)
            .run_if(in_state(GameStates::MainMenu));
        #[cfg(not(target_arch = "wasm32"))]
        let fit = fit.after(refresh_continue);
        app.add_systems(Update, fit);
        // Ungated by menu state: a Load resume can be refused, or a sector
        // can fault after handback, while still `Playing`, and the teardown
        // that lands the player in `MainMenu` has to run from there.
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            (
                refuse_resumed_world.run_if(resource_exists::<WorldResumeRefused>),
                end_faulted_world.run_if(resource_exists::<WorldSectorFaulted>),
            ),
        );
        // The World stopped report a faulted world owes, drawn once the
        // teardown above lands on the menu.
        #[cfg(not(target_arch = "wasm32"))]
        app.init_resource::<world_stopped::WorldStoppedReport>()
            .add_systems(
                Update,
                world_stopped::sync_world_stopped_overlay.run_if(in_state(GameStates::MainMenu)),
            );
        // Same same-frame chain rule again: the list writes the default
        // selection, the details pane renders it in the same frame.
        app.add_systems(
            Update,
            (
                poll_lesson_media,
                reopen_practised_lesson.run_if(resource_exists::<PractisedLesson>),
                (practise_with_the_key, step_lesson_with_keys)
                    .chain()
                    .run_if(in_input_mode(InputMode::Normal)),
                refresh_training_list.run_if(training_list_dirty),
                sync_lesson_rows,
                refresh_training_details.run_if(training_details_dirty),
                advance_lesson_loops,
                sync_menu_aside,
            )
                .chain()
                .run_if(in_state(GameStates::MainMenu)),
        );
        app.add_systems(
            PostUpdate,
            show_selected_lesson
                .after(bevy::ui::UiSystems::Layout)
                .run_if(resource_exists::<ShowSelectedLesson>),
        );
        // The list writes the default selection; the details pane renders it
        // in the same frame.
        app.add_systems(
            Update,
            (
                refresh_achievements_list.run_if(achievements_list_dirty),
                sync_achievement_rows,
                refresh_achievements_details.run_if(achievements_details_dirty),
            )
                .chain()
                .run_if(in_state(GameStates::MainMenu)),
        );
        // Before a window's own keys, so the Enter that opens it is over there.
        app.add_systems(
            Update,
            step_menu_with_keys
                .before(practise_with_the_key)
                .run_if(menu_has_the_keys())
                .run_if(in_state(GameStates::MainMenu)),
        );
        app.add_systems(
            PostUpdate,
            show_keyed_row
                .after(bevy::ui::UiSystems::Layout)
                .run_if(in_state(GameStates::MainMenu)),
        );
        app.add_systems(Update, refresh_back_keys);
        app.add_systems(
            OnEnter(GameStates::Playing),
            start_new_game_scenario.run_if(resource_equals(GameMode::NewGame)),
        );

        // Update systems keep running while paused - pausing Time<Virtual>
        // zeroes deltas, it does not stop schedules - which is exactly what lets
        // the overlay stay interactive.
        // The pause axis, in the order its decisions are made: the player's own
        // gesture, then the window's, then the panel that mirrors whatever they
        // settled on. Ordered rather than left to chance because all three read
        // and write the same `NextState` in one frame - a panel reconciled
        // before the gesture that opened it would appear a frame late, and a
        // focus pause that landed after it would find it already built.
        //
        // `toggle_pause` runs before the rebind capture: an armed chip answers
        // Escape by disarming, and the pause must still find it armed.
        app.add_systems(
            Update,
            (toggle_pause, pause_on_focus_loss, reconcile_pause_overlay)
                .chain()
                .before(apply_settings_rebind)
                .run_if(in_state(GameStates::Playing)),
        );
        // Escape on the main menu backs out of the open screen. Before the
        // rebind capture, for the same reason as `toggle_pause`.
        app.add_systems(
            Update,
            back_out_of_the_menu_screen
                .before(apply_settings_rebind)
                .run_if(in_state(GameStates::MainMenu)),
        );
        // The focus policy this process runs under, derived from the player's
        // setting. A range can still insert its own: the derivation only runs
        // when the setting moves.
        app.init_resource::<FocusPause>();
        // Ungated: the row also lives in the main menu's settings, and a choice
        // made there must be the policy the next run starts on. Before the
        // focus check, so a toggle and a focus loss on one frame agree.
        app.add_systems(
            Update,
            apply_focus_pause_setting.before(pause_on_focus_loss),
        );
        // The command shell opens over every surface, so its key is NOT gated
        // on Playing the way the pause overlay's is. It IS gated on the CRT
        // existing: a menu-only rig has no monitor to open. The input mode is
        // checked inside the system, which must read every frame.
        app.add_systems(
            Update,
            open_command_shell.run_if(
                resource_exists::<CommandTerminal>
                    .and_then(resource_exists::<NovaOsCloseTransition>),
            ),
        );
        app.add_systems(
            OnEnter(PauseStates::Paused),
            (hold_clocks_for_pause_menu, release_cursor),
        );
        app.add_systems(
            OnExit(PauseStates::Paused),
            (release_clocks_for_pause_menu, restore_cursor),
        );
        // The command modal, and an interface that stops time, freeze the same
        // clocks, through `InterfacePlugin`. `;` opens the modal over the pause menu too, so
        // `Paused <-> Commands` is a live transition: the `Paused` hooks run
        // on the way in and again on the way back, rebuilding the overlay the
        // CRT covered.
        app.add_plugins(SurfaceCursorPlugin);
        // Leaving gameplay ENDS the scenario, whatever the exit path and
        // whichever screen comes next. The teardown used to ride the menu's own
        // backdrop load, which made it a property of where the player landed
        // rather than of what they left - and the content restart below does
        // not land in the menu at all.
        app.add_systems(
            OnExit(GameStates::Playing),
            (force_unpause, end_gameplay_scenario),
        );
        // A saved world's ways out wait on its leave save. The overlay reads
        // what the drive just decided, so a finished leave draws no frame of
        // an overlay for a world already gone. The close answer is ungated:
        // the menu, the editor and a scenario quit at once.
        #[cfg(not(target_arch = "wasm32"))]
        {
            app.add_systems(
                Update,
                (
                    leave::drive_pending_leave.run_if(resource_exists::<leave::PendingLeave>),
                    leave::sync_leave_overlay,
                )
                    .chain()
                    .run_if(in_state(GameStates::Playing)),
            );
            // `WindowPlugin` registers it in the game; a headless rig has none.
            app.add_message::<bevy::window::WindowCloseRequested>();
            app.add_systems(Update, leave::on_window_close_requested);
            // [Enter] over a Defeat goes to the menu without a leave. A spent
            // session saves nothing more, and its lock must not outlive the
            // game it ended in. A write still in flight keeps the lock until
            // that write ends.
            app.add_systems(
                OnExit(GameStates::Playing),
                |mut commands: Commands, session: Option<Res<WorldSaveSession>>| {
                    commands.remove_resource::<leave::PendingLeave>();
                    if session.is_some_and(|session| session.is_spent()) {
                        commands.remove_resource::<WorldSaveSession>();
                    }
                },
            );
        }
        // The message this plugin writes below. `nova_assets` owns it and adds
        // it too, which is a no-op the second time - declared here so a rig
        // that stands the menu up without the content pipeline still runs.
        app.add_message::<ReloadContent>();
        // Coming back to the menu is where the game catches up with what is on
        // disk. A scenario just played, or a document just built and saved, may
        // have written content the merge has no reason to notice - and the menu
        // is where a player goes looking for it. The restart is what makes the
        // Scenarios picker, the campaign list and the ship catalog agree.
        app.add_systems(
            OnExit(GameStates::Playing),
            |mut reload: MessageWriter<ReloadContent>| {
                reload.write(ReloadContent);
            },
        );
        // ...and the restart goes THROUGH the loading screen, not through the
        // menu. See `restart_through_loading`.
        app.add_systems(
            StateTransition,
            restart_through_loading
                .before(StateTransitionSystems::DependentTransitions)
                .run_if(resource_exists::<GameAssets>),
        );
        #[cfg(not(target_arch = "wasm32"))]
        app.add_systems(
            Update,
            sync_save_notice.run_if(in_state(GameStates::Playing)),
        );

        app.add_observer(advance_unqueued_outcome);

        // `resource_exists`-gated - headless rigs without the scenario
        // loader have no CurrentOutcome.
        app.add_systems(
            Update,
            (
                (
                    sync_outcome_overlay,
                    refresh_outcome_keys,
                    animate_outcome_overlay,
                )
                    .chain(),
                sync_outcome_cursor,
                sync_outcome_pause,
                auto_advance_outcome,
            )
                .run_if(in_state(GameStates::Playing))
                .run_if(resource_exists::<CurrentOutcome>),
        );
        app.add_systems(
            Update,
            drain_the_defeat_scene.after(animate_outcome_overlay),
        );
        // Playing-only - the menu's backdrop draw filters broken scenarios
        // out of the pick instead of reporting them.
        app.add_systems(
            Update,
            (sync_start_failure_overlay, sync_start_failure_cursor)
                .run_if(in_state(GameStates::Playing))
                .run_if(resource_exists::<ScenarioStartFailure>),
        );
        // The loader plugin also inits this; repeated here so menu-only
        // rigs do not panic on the OnEnter clear.
        app.init_resource::<ScenarioStartFailure>();
        app.add_systems(OnEnter(GameStates::MainMenu), clear_start_failure);
        app.add_observer(regrab_cursor_on_player_spawn);
    }
}

/// Drop every destructive ask that waits on its Confirm.
fn disarm_confirmations(
    mut reset: ResMut<ResetBindingsStep>,
    mut uninstall: ResMut<UninstallStep>,
) {
    if *reset != ResetBindingsStep::Idle {
        *reset = ResetBindingsStep::Idle;
    }
    if *uninstall != UninstallStep::Idle {
        *uninstall = UninstallStep::Idle;
    }
}

/// End the scenario the player is leaving.
///
/// `OnExit(GameStates::Playing)` is the one gate every way out passes through -
/// the pause menu's Back, the editor's File menu, the outcome frame's Main
/// Menu, the scenario-advance key - so the teardown belongs here rather than on
/// whatever screen happens to be next. Before this, the menu's backdrop load
/// was the de-facto owner, and the two paths that do not load a backdrop (the
/// no-clean-backdrop fallback, and the content restart that goes straight to
/// the loading screen) left gameplay simulating behind the next screen.
fn end_gameplay_scenario(mut commands: Commands) {
    commands.trigger(UnloadScenario);
}

/// Send a departure from gameplay through the LOADING screen instead of through
/// the menu.
///
/// The reload itself is unconditional and stays that way (see the
/// `OnExit(Playing)` writer above): leaving the editor or a scenario is where
/// the game catches up with what is on disk. What this removes is the disposable
/// menu in the middle of it. `Playing -> MainMenu` used to build the whole front
/// door - the menu panel, its UI camera, the next ambience backdrop and
/// the scenario load behind it - one frame before `restart_for_content` threw it
/// all away and started the boot load. The player saw the flash; the machine
/// paid for a scenario nobody watched.
///
/// Rewriting the pending state rather than changing the four call sites keeps
/// "back to the front door" as what each of them means, and keeps the reload
/// policy in the one crate that owns it. `boot_into_the_game` (nova_core) puts
/// the player in the menu when the load finishes, so the destination is
/// unchanged - only the route is.
///
/// Gated on [`GameAssets`]: an app with no content pipeline has no restart to
/// come back from, and redirecting it into `Loading` would strand it there.
fn restart_through_loading(
    current: Res<State<GameStates>>,
    mut next: ResMut<NextState<GameStates>>,
) {
    if *current.get() != GameStates::Playing {
        return;
    }
    if !matches!(*next, NextState::Pending(GameStates::MainMenu)) {
        return;
    }
    *next = NextState::Pending(GameStates::Loading);
}
