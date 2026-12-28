//! The pause axis: the ESC toggle and both clocks, overlay spawn/despawn,
//! retry and back-to-menu, and the TAB interface and command modal as more
//! variants of the same freeze rather than separate ones.

use bevy::{
    prelude::*,
    state::app::StatesPlugin,
    ui_widgets::Activate,
    window::{CursorGrabMode, CursorOptions, PrimaryWindow},
};
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;

use super::support::{
    app, clocks_paused, cue_app, dummy_scenario, dummy_scenarios, enter_playing, find_named,
    fixture_start, mods_app, observe_load_scenario, pause_state, press_escape, LoadedScenario,
    PlayedCues, TEST_BACKDROP_ID, TEST_ROLE_IDS,
};
use crate::{
    mods::ModsPanel,
    pause::{toggle_pause, FocusPause},
    scenarios::ScenariosPanel,
    settings::{FocusPauseSetting, SettingsPanel},
};

#[test]
fn the_escape_pause_toggle_blips_on_both_directions() {
    let mut app = cue_app();
    app.add_plugins(StatesPlugin);
    app.init_state::<PauseStates>();
    app.init_resource::<ButtonInput<KeyCode>>();
    // Bare (no in_state run condition): drive the toggle directly.
    app.add_systems(Update, toggle_pause);

    let tap_escape = |app: &mut App| {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::Escape);
        keys.clear();
        app.update();
    };

    tap_escape(&mut app); // open
    assert_eq!(pause_state(&app), PauseStates::Paused);
    tap_escape(&mut app); // close
    assert_eq!(pause_state(&app), PauseStates::Unpaused);

    assert_eq!(
        app.world().resource::<PlayedCues>().0,
        2,
        "ESC open and ESC close each blip once"
    );
}

/// Escape is a BACK gesture before it is a pause gesture. While a scene
/// surface claims it - the editor's parts gallery, an armed part - the overlay
/// must stay down, or one press both backs out AND stacks a pause panel over
/// whatever is left.
#[test]
fn a_scene_surface_that_owns_escape_keeps_the_pause_overlay_down() {
    let mut app = cue_app();
    app.add_plugins(StatesPlugin);
    app.init_state::<PauseStates>();
    app.init_resource::<ButtonInput<KeyCode>>();
    app.init_resource::<EscapeOwner>();
    app.add_systems(Update, toggle_pause);

    let tap_escape = |app: &mut App| {
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Escape);
        app.update();
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::Escape);
        keys.clear();
        app.update();
    };

    app.world_mut().resource_mut::<EscapeOwner>().0 = true;
    tap_escape(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "a claimed Escape must not reach the pause menu"
    );
    assert_eq!(
        app.world().resource::<PlayedCues>().0,
        0,
        "and must not blip the overlay cue either"
    );

    // Delivery guard: the identical press pauses once the claim is released.
    app.world_mut().resource_mut::<EscapeOwner>().0 = false;
    tap_escape(&mut app);
    assert_eq!(pause_state(&app), PauseStates::Paused);
}

/// Delivery-guarded per press: ESC pauses, freezes both clocks, and a
/// second press resumes and unfreezes.
#[test]
fn escape_toggles_pause_and_both_clocks() {
    let mut app = app();
    app.insert_resource(dummy_scenarios());
    enter_playing(&mut app);
    assert_eq!(pause_state(&app), PauseStates::Unpaused);
    assert_eq!(clocks_paused(&app), (false, false));

    press_escape(&mut app);
    assert_eq!(pause_state(&app), PauseStates::Paused);
    assert_eq!(clocks_paused(&app), (true, true), "both clocks freeze");

    press_escape(&mut app);
    assert_eq!(pause_state(&app), PauseStates::Unpaused);
    assert_eq!(clocks_paused(&app), (false, false), "both clocks resume");
}

/// The pause overlay spawns with its buttons and despawns on resume.
#[test]
fn pause_overlay_spawns_and_despawns() {
    let mut app = app();
    app.insert_resource(dummy_scenarios());
    enter_playing(&mut app);
    press_escape(&mut app);

    let find = |app: &mut App, name: &str| {
        let mut q = app.world_mut().query::<(Entity, &Name)>();
        q.iter(app.world())
            .find(|(_, n)| n.as_str() == name)
            .map(|(e, _)| e)
    };
    assert!(find(&mut app, "Resume Button").is_some());
    let back = find(&mut app, "Back To Menu Button").expect("back button exists");

    // Resume via the real button, then the overlay must be gone.
    let resume = find(&mut app, "Resume Button").unwrap();
    app.world_mut().trigger(Activate { entity: resume });
    app.update();
    app.update();
    assert_eq!(pause_state(&app), PauseStates::Unpaused);
    assert!(
        find(&mut app, "Pause Overlay").is_none(),
        "overlay despawns"
    );
    // The back button entity died with the overlay.
    assert!(app.world().get_entity(back).is_err());
}

/// Opening the TAB interface frees the cursor and lets the world go on, without
/// spawning the pause menu.
#[test]
fn entering_interface_runs_the_world_frees_cursor_and_shows_no_pause_menu() {
    let mut app = app();
    app.insert_resource(dummy_scenarios());
    // A window whose cursor starts grabbed (flight state), so freeing it is
    // observable.
    let window = app
        .world_mut()
        .spawn((
            bevy::window::Window::default(),
            bevy::window::PrimaryWindow,
            CursorOptions {
                grab_mode: CursorGrabMode::Locked,
                visible: false,
                ..default()
            },
        ))
        .id();
    enter_playing(&mut app);
    assert_eq!(clocks_paused(&app), (false, false));

    // The TAB pane drives the shared freeze axis to Interface.
    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Interface);
    app.update();

    assert_eq!(
        clocks_paused(&app),
        (false, false),
        "the world goes on behind the interface"
    );
    let cursor = app.world().get::<CursorOptions>(window).unwrap();
    assert_eq!(
        cursor.grab_mode,
        CursorGrabMode::None,
        "the interface frees the cursor"
    );
    assert!(cursor.visible, "the interface shows the cursor");

    let mut cursor = app.world_mut().get_mut::<CursorOptions>(window).unwrap();
    cursor.grab_mode = CursorGrabMode::Locked;
    cursor.visible = false;
    app.update();
    let cursor = app.world().get::<CursorOptions>(window).unwrap();
    assert_eq!(cursor.grab_mode, CursorGrabMode::None);
    assert!(
        cursor.visible,
        "the interface keeps the cursor after reclamation"
    );

    // The interface is NOT the pause menu: no pause overlay spawns.
    let mut q = app.world_mut().query::<(&Name,)>();
    let has_pause_overlay = q
        .iter(app.world())
        .any(|(n,)| n.as_str() == "Pause Overlay");
    assert!(
        !has_pause_overlay,
        "opening the interface must not spawn the pause menu overlay"
    );
}

/// ESC over the TAB interface belongs to the interface, not the pause menu.
#[test]
fn escape_does_not_menu_toggle_the_interface() {
    let mut app = app();
    app.insert_resource(InterfaceTimeType::Stops);
    app.insert_resource(dummy_scenarios());
    enter_playing(&mut app);
    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Interface);
    app.update();
    assert_eq!(pause_state(&app), PauseStates::Interface);
    assert_eq!(clocks_paused(&app), (true, true));

    press_escape(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Interface,
        "the interface owns ESC before gameplay resumes"
    );
    assert_eq!(
        clocks_paused(&app),
        (true, true),
        "the pause menu toggle does not release the interface freeze"
    );
    let has_pause_overlay = app
        .world_mut()
        .query::<(&Name,)>()
        .iter(app.world())
        .any(|(n,)| n.as_str() == "Pause Overlay");
    assert!(
        !has_pause_overlay,
        "ESC over the interface must not spawn the pause menu overlay"
    );
}

/// Retry needs something to reload: over a live scenario the pause
/// overlay offers it, in the editor's build mode (CurrentScenario is
/// None there) it does not. The Resume button pins that the overlay
/// itself spawned in both rigs.
#[test]
fn pause_overlay_offers_retry_only_over_a_live_scenario() {
    // A paused rig with the given loader state (the editor's build mode
    // holds a CurrentScenario of None; scenario play holds Some).
    let paused_app = |current: CurrentScenario| {
        let mut app = app();
        app.insert_resource(dummy_scenarios());
        app.insert_resource(current);
        enter_playing(&mut app);
        press_escape(&mut app);
        app
    };

    let mut editor_shape = paused_app(CurrentScenario(None));
    assert!(find_named(&mut editor_shape, "Resume Button").is_some());
    assert!(
        find_named(&mut editor_shape, "Pause Retry Button").is_none(),
        "no scenario loaded: nothing to retry"
    );

    let mut scenario_shape = paused_app(CurrentScenario(Some(dummy_scenario("live_run").1)));
    assert!(find_named(&mut scenario_shape, "Resume Button").is_some());
    assert!(
        find_named(&mut scenario_shape, "Pause Retry Button").is_some(),
        "a live scenario earns the Retry button"
    );
}

/// The Retry button reloads the CURRENT scenario (the same config the
/// loader holds) and unpauses: overlay gone, both clocks running. The New
/// Game session stays, so a retried open world streams the same seed.
#[test]
fn pause_retry_reloads_the_current_scenario_keeps_the_session_and_unpauses() {
    let mut app = app();
    app.insert_resource(dummy_scenarios());
    app.insert_resource(CurrentScenario(Some(dummy_scenario("live_run").1)));
    let session = OpenWorldSession {
        seed: 9,
        role: TEST_ROLE_IDS[0].into(),
        start: fixture_start(),
    };
    app.insert_resource(session.clone());
    observe_load_scenario(&mut app);
    enter_playing(&mut app);
    press_escape(&mut app);
    assert_eq!(clocks_paused(&app), (true, true));

    let retry = find_named(&mut app, "Pause Retry Button").expect("retry button");
    app.world_mut().trigger(Activate { entity: retry });
    app.update();
    app.update();

    assert_eq!(
        app.world().resource::<LoadedScenario>().0.as_deref(),
        Some("live_run"),
        "Retry re-triggers LoadScenario with the live config"
    );
    assert_eq!(
        app.world().get_resource::<OpenWorldSession>(),
        Some(&session),
        "Retry keeps the session"
    );
    assert_eq!(pause_state(&app), PauseStates::Unpaused);
    assert_eq!(clocks_paused(&app), (false, false), "both clocks resume");
    assert!(
        find_named(&mut app, "Pause Overlay").is_none(),
        "the overlay despawns with the pause state"
    );
}

/// Retry is the same launch: a run Mod Editor Play started retries as an
/// editor Play load, and any other run retries strictly.
#[test]
fn pause_retry_keeps_the_launch_the_run_was_started_for() {
    #[derive(Resource, Default)]
    struct Launches(Vec<HullAdmissionType>);

    let retried = |launch: HullAdmissionType| {
        let mut app = app();
        app.insert_resource(dummy_scenarios());
        app.insert_resource(CurrentScenario(Some(dummy_scenario("live_run").1)));
        app.insert_resource(LaunchAdmission(launch));
        app.init_resource::<Launches>();
        app.add_observer(|load: On<LoadScenario>, mut launches: ResMut<Launches>| {
            launches.0.push(load.1);
        });
        enter_playing(&mut app);
        press_escape(&mut app);
        let retry = find_named(&mut app, "Pause Retry Button").expect("retry button");
        app.world_mut().trigger(Activate { entity: retry });
        app.update();
        app.world_mut().remove_resource::<Launches>().unwrap().0
    };

    assert_eq!(
        retried(HullAdmissionType::EditorPlay),
        vec![HullAdmissionType::EditorPlay]
    );
    assert_eq!(
        retried(HullAdmissionType::Strict),
        vec![HullAdmissionType::Strict]
    );
}

/// Back to Main Menu from a paused game: lands in MainMenu, unpaused,
/// clocks running, and the ambience backdrop load fired (which is what
/// tears the gameplay scenario down).
#[test]
fn back_to_menu_unpauses_and_reloads_the_ambience() {
    let mut app = app();
    app.insert_resource(dummy_scenarios());
    observe_load_scenario(&mut app);
    enter_playing(&mut app);
    press_escape(&mut app);
    assert_eq!(
        clocks_paused(&app),
        (true, true),
        "paused before backing out"
    );

    let back = {
        let mut q = app.world_mut().query::<(Entity, &Name)>();
        q.iter(app.world())
            .find(|(_, n)| n.as_str() == "Back To Menu Button")
            .map(|(e, _)| e)
            .expect("back button exists")
    };
    app.world_mut().trigger(Activate { entity: back });
    app.update();
    app.update();

    assert_eq!(
        *app.world().resource::<State<GameStates>>().get(),
        GameStates::MainMenu
    );
    assert_eq!(pause_state(&app), PauseStates::Unpaused);
    assert_eq!(clocks_paused(&app), (false, false));
    assert_eq!(
        app.world().resource::<LoadedScenario>().0.as_deref(),
        Some(TEST_BACKDROP_ID)
    );
}

/// Both full-screen overlay roots must carry an explicit GlobalZIndex above
/// the default 0, so they stack over the bottom-right menu card
/// deterministically (sibling z-order otherwise falls back to Entity ordering,
/// whose ids the despawned ambience scene recycles). The RENDERED order is only
/// visually verifiable; this pins the component.
#[test]
fn overlay_roots_carry_an_explicit_z_index() {
    let mut app = mods_app();
    let mods_root = {
        let mut q = app.world_mut().query_filtered::<Entity, With<ModsPanel>>();
        q.single(app.world()).expect("one mods panel root")
    };
    let settings_root = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, With<SettingsPanel>>();
        q.single(app.world()).expect("one settings panel root")
    };
    let scenarios_root = {
        let mut q = app
            .world_mut()
            .query_filtered::<Entity, With<ScenariosPanel>>();
        q.single(app.world()).expect("one scenarios panel root")
    };
    for (name, root) in [
        ("mods", mods_root),
        ("settings", settings_root),
        ("scenarios", scenarios_root),
    ] {
        let z = app
            .world()
            .get::<GlobalZIndex>(root)
            .unwrap_or_else(|| panic!("the {name} overlay root carries a GlobalZIndex"));
        assert!(
            z.0 > 0,
            "the {name} overlay must stack above the menu card (z = {})",
            z.0
        );
    }
}

/// A playing rig with a window of its own, so focus can be taken from it, on
/// the player's default: Pause when unfocused OFF.
fn windowed_scenario_app_keeping_the_default() -> (App, Entity) {
    let mut app = app();
    app.insert_resource(dummy_scenarios());
    app.insert_resource(CurrentScenario(Some(dummy_scenario("live_run").1)));
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    enter_playing(&mut app);
    (app, window)
}

/// Switch Pause when unfocused ON, as the settings row does. After the
/// startup load, so a saved store cannot overwrite it. Takes effect on the
/// next frame; fewer than `SETTINGS_SAVE_DEBOUNCE_FRAMES` follow in every
/// caller, so the shared fixture store is never written.
fn opt_in_to_the_focus_pause(app: &mut App) {
    *app.world_mut().resource_mut::<FocusPauseSetting>() = FocusPauseSetting::Pause;
}

/// [`windowed_scenario_app_keeping_the_default`] with the focus pause opted in
/// and applied, so a policy a test inserts afterwards is not overwritten.
fn windowed_scenario_app() -> (App, Entity) {
    let (mut app, window) = windowed_scenario_app_keeping_the_default();
    opt_in_to_the_focus_pause(&mut app);
    app.update();
    assert_eq!(*app.world().resource::<FocusPause>(), FocusPause(true));
    (app, window)
}

/// Change the window's focus and run the two frames the answer takes: the one
/// that reads the window and asks for the pause, and the one the state
/// transition lands on.
fn set_focus(app: &mut App, window: Entity, focused: bool) {
    app.world_mut().get_mut::<Window>(window).unwrap().focused = focused;
    app.update();
    app.update();
}

/// Alt-tab keeps the run going unless the player asked otherwise: the focus
/// pause is opt-in, and switching the row on mid-run is the policy from the
/// next frame.
#[test]
fn with_pause_when_unfocused_off_losing_the_window_keeps_play_running() {
    let (mut app, window) = windowed_scenario_app_keeping_the_default();
    assert_eq!(
        *app.world().resource::<FocusPauseSetting>(),
        FocusPauseSetting::KeepRunning,
        "a fresh install keeps running on alt-tab"
    );

    set_focus(&mut app, window, false);

    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "the default keeps flying while unfocused"
    );
    assert_eq!(clocks_paused(&app), (false, false));

    // Delivery guard: the identical focus loss pauses once the row is on.
    opt_in_to_the_focus_pause(&mut app);
    app.update();
    app.update();
    assert_eq!(pause_state(&app), PauseStates::Paused);
}

/// With the focus pause opted in, alt-tabbing out of a fight pauses it, and
/// alt-tabbing back does not resume:
/// the player left, and what they come back to is the pause menu they would
/// have opened themselves, with Resume under the pointer.
#[test]
fn losing_the_window_pauses_play_and_regaining_it_never_resumes() {
    let (mut app, window) = windowed_scenario_app();
    assert_eq!(pause_state(&app), PauseStates::Unpaused);
    assert_eq!(clocks_paused(&app), (false, false));

    set_focus(&mut app, window, false);

    assert_eq!(pause_state(&app), PauseStates::Paused, "focus loss pauses");
    assert_eq!(clocks_paused(&app), (true, true), "both clocks freeze");
    assert!(
        find_named(&mut app, "Pause Overlay").is_some(),
        "it is the ORDINARY pause menu, with its own Resume"
    );

    set_focus(&mut app, window, true);
    app.update();

    assert_eq!(
        pause_state(&app),
        PauseStates::Paused,
        "coming back must not drop the player into a running fight"
    );
    assert_eq!(clocks_paused(&app), (true, true));
}

/// A run that enters `Playing` already unfocused sees no focus EDGE, and is
/// owed the pause all the same: the player who alt-tabbed during the load is
/// the same player.
#[test]
fn entering_play_while_already_unfocused_still_pauses() {
    let mut app = app();
    app.insert_resource(dummy_scenarios());
    app.insert_resource(CurrentScenario(Some(dummy_scenario("live_run").1)));
    app.world_mut().spawn((
        Window {
            focused: false,
            ..default()
        },
        PrimaryWindow,
    ));

    enter_playing(&mut app);
    opt_in_to_the_focus_pause(&mut app);
    app.update();
    app.update();

    assert_eq!(pause_state(&app), PauseStates::Paused);
}

/// A scripted run drives a display nobody is looking at. Pausing it would
/// freeze every harnessed walk on its first frame, so the policy is off there -
/// and the same switch is what lets this test prove the pause is really the
/// policy's doing.
#[test]
fn a_scripted_run_ignores_focus() {
    let (mut app, window) = windowed_scenario_app();
    app.insert_resource(FocusPause(false));

    set_focus(&mut app, window, false);

    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "a harness run keeps flying while unfocused"
    );

    // Delivery guard: the identical focus loss pauses under the shipped policy.
    app.insert_resource(FocusPause(true));
    app.update();
    app.update();
    assert_eq!(pause_state(&app), PauseStates::Paused);
}

/// The editor's build mode is a workbench, not a fight: alt-tabbing to a
/// reference image and coming back to a pause panel over the parts gallery
/// helps nobody. A live scenario is what makes the run interactive gameplay.
#[test]
fn the_build_mode_workbench_does_not_pause_on_focus_loss() {
    let mut app = app();
    app.insert_resource(dummy_scenarios());
    app.insert_resource(CurrentScenario(None));
    let window = app
        .world_mut()
        .spawn((Window::default(), PrimaryWindow))
        .id();
    enter_playing(&mut app);
    opt_in_to_the_focus_pause(&mut app);

    set_focus(&mut app, window, false);

    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "no scenario, no gameplay pause"
    );

    // Delivery guard: the same rig with a scenario loaded does pause.
    app.insert_resource(CurrentScenario(Some(dummy_scenario("live_run").1)));
    app.update();
    app.update();
    assert_eq!(pause_state(&app), PauseStates::Paused);
}

/// A windowless run - `--norender`, an offscreen rig - has no focus to lose and
/// behaves as focused. Nothing may pause a run that has no window to alt-tab
/// away from.
#[test]
fn a_windowless_run_never_pauses_on_focus() {
    let mut app = app();
    app.insert_resource(dummy_scenarios());
    app.insert_resource(CurrentScenario(Some(dummy_scenario("live_run").1)));
    enter_playing(&mut app);
    app.update();

    assert_eq!(pause_state(&app), PauseStates::Unpaused);
}

/// Focus loss does not replace the open command modal with a pause panel.
#[test]
fn focus_loss_leaves_commands_the_active_modal() {
    let (mut app, window) = windowed_scenario_app();
    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Commands);
    app.update();

    set_focus(&mut app, window, false);

    assert_eq!(pause_state(&app), PauseStates::Commands);
    assert!(
        find_named(&mut app, "Pause Overlay").is_none(),
        "the command modal keeps the screen"
    );
}

/// The command shell opens over the MAIN MENU too, and there it is a surface
/// over a cinematic backdrop rather than over a game: the menu's ambience
/// scenario keeps flying beneath it. The modal's freeze is for GAMEPLAY, so
/// it is taken in `Playing` and nowhere else.
#[test]
fn the_command_shell_over_the_menu_leaves_the_backdrop_flying() {
    let mut app = app();
    app.insert_resource(dummy_scenarios());
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::MainMenu);
    app.update();
    assert_eq!(clocks_paused(&app), (false, false));

    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Commands);
    app.update();

    assert_eq!(pause_state(&app), PauseStates::Commands);
    assert_eq!(
        clocks_paused(&app),
        (false, false),
        "the menu's backdrop is the menu's own scene: a shell opened over it \
         must not stop it"
    );

    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Unpaused);
    app.update();
    assert_eq!(
        clocks_paused(&app),
        (false, false),
        "and closing it leaves them where it found them"
    );
}

/// A `;` typed into a focused field does not open the command shell later,
/// when the field lets the keyboard go. A frozen world runs no fixed step,
/// and without one Bevy keeps every message, so a reader that skipped the
/// semicolon while the field held the keyboard used to read it on the first
/// Normal frame: closing the Nova Debug window opened the shell.
#[test]
fn a_semicolon_typed_into_a_field_does_not_open_the_shell_when_the_field_lets_go() {
    use bevy::{
        ecs::message::{MessageRegistry, ShouldUpdateMessages},
        input::{keyboard::KeyboardInput, ButtonState},
    };
    use nova_interface::{nova_command::prelude::CommandTerminal, prelude::NovaOsCloseTransition};
    use nova_ui::input_mode::prelude::{ClaimKeyboard, InputMode};

    let mut app = app();
    app.init_resource::<CommandTerminal>();
    app.init_resource::<NovaOsCloseTransition>();
    app.add_message::<KeyboardInput>();
    enter_playing(&mut app);
    // What `TimePlugin` sets: messages update only after a fixed step, and
    // a frozen world runs none.
    app.world_mut()
        .resource_mut::<MessageRegistry>()
        .should_update = ShouldUpdateMessages::Waiting;

    let window = app.world_mut().spawn_empty().id();
    let semicolon = KeyboardInput {
        key_code: KeyCode::Semicolon,
        logical_key: bevy::input::keyboard::Key::Character(";".into()),
        state: ButtonState::Pressed,
        text: Some(";".into()),
        repeat: false,
        window,
    };
    app.world_mut().write_message(semicolon.clone());
    // The focused field claims the keyboard each frame it holds it.
    for _ in 0..3 {
        app.world_mut()
            .write_message(ClaimKeyboard(InputMode::Insert));
        app.update();
    }
    assert_eq!(*app.world().resource::<InputMode>(), InputMode::Insert);
    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "the field takes the semicolon"
    );

    // The field lets go: no claim, so the keyboard is Normal again.
    app.update();
    assert_eq!(*app.world().resource::<InputMode>(), InputMode::Normal);
    app.update();
    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "the semicolon went into the field, not to the shell"
    );

    // A semicolon typed now is the gesture.
    app.world_mut().write_message(semicolon);
    app.update();
    app.update();
    assert_eq!(pause_state(&app), PauseStates::Commands);
}

/// Settings is a layer of the pause overlay: Escape peels it off and the game
/// stays paused, and only the next Escape resumes.
#[test]
fn escape_closes_pause_settings_before_it_resumes() {
    use crate::settings::PauseSettingsPanel;

    let mut app = app();
    enter_playing(&mut app);
    press_escape(&mut app);
    assert_eq!(pause_state(&app), PauseStates::Paused);

    let settings = find_named(&mut app, "Pause Settings Button").expect("pause Settings button");
    app.world_mut().trigger(Activate { entity: settings });
    app.update();
    let panel = app
        .world_mut()
        .query_filtered::<Entity, With<PauseSettingsPanel>>()
        .single(app.world())
        .expect("one pause Settings panel");
    assert_ne!(
        *app.world().get::<Visibility>(panel).expect("a UI node"),
        Visibility::Hidden,
        "the Settings button opens the panel"
    );

    press_escape(&mut app);
    assert_eq!(
        *app.world().get::<Visibility>(panel).expect("a UI node"),
        Visibility::Hidden,
        "Escape closes the panel"
    );
    assert_eq!(
        pause_state(&app),
        PauseStates::Paused,
        "and the game stays paused"
    );

    press_escape(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "the next Escape resumes"
    );
}

/// The pad's B button is Back for the Settings layer and nothing more: with
/// no screen to close it leaves the pause as it is.
#[test]
fn the_pad_back_button_closes_pause_settings_and_never_resumes() {
    use crate::settings::PauseSettingsPanel;

    fn press_pad_back(app: &mut App, pad: Entity) {
        let digital = |app: &mut App, press: bool| {
            let mut pad = app.world_mut().entity_mut(pad);
            let mut pad = pad.get_mut::<Gamepad>().expect("the pad was spawned");
            if press {
                pad.digital_mut().press(GamepadButton::East);
            } else {
                pad.digital_mut().release(GamepadButton::East);
                pad.digital_mut().clear();
            }
        };
        digital(app, true);
        app.update();
        digital(app, false);
        app.update();
    }

    let mut app = app();
    enter_playing(&mut app);
    press_escape(&mut app);
    let settings = find_named(&mut app, "Pause Settings Button").expect("pause Settings button");
    app.world_mut().trigger(Activate { entity: settings });
    app.update();
    let panel = app
        .world_mut()
        .query_filtered::<Entity, With<PauseSettingsPanel>>()
        .single(app.world())
        .expect("one pause Settings panel");
    assert_ne!(
        *app.world().get::<Visibility>(panel).expect("a UI node"),
        Visibility::Hidden,
        "delivery guard: the panel is open"
    );
    let pad = app.world_mut().spawn(Gamepad::default()).id();

    press_pad_back(&mut app, pad);
    assert_eq!(
        *app.world().get::<Visibility>(panel).expect("a UI node"),
        Visibility::Hidden,
        "B closes the panel"
    );
    assert_eq!(pause_state(&app), PauseStates::Paused);

    press_pad_back(&mut app, pad);
    assert_eq!(
        pause_state(&app),
        PauseStates::Paused,
        "B with no screen open does not resume"
    );
}
