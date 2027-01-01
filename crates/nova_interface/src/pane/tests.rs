use super::*;

/// Press and release a key through the window's keyboard messages.
fn press_key(app: &mut App, key_code: KeyCode) {
    use bevy::input::{
        keyboard::{Key, KeyboardInput},
        ButtonState,
    };

    let logical_key = match key_code {
        KeyCode::ArrowLeft => Key::ArrowLeft,
        KeyCode::ArrowRight => Key::ArrowRight,
        KeyCode::Tab => Key::Tab,
        other => panic!("{other:?} is no pane key"),
    };

    for state in [ButtonState::Pressed, ButtonState::Released] {
        app.world_mut().write_message(KeyboardInput {
            key_code,
            logical_key: logical_key.clone(),
            state,
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }
}

#[test]
fn an_arrow_in_a_focused_text_field_does_not_switch_panes() {
    use bevy::{input::InputPlugin, state::app::StatesPlugin};
    use nova_gameplay::PauseStates;
    use nova_input::prelude::RegisterInputActions;
    use nova_ui::{
        prelude::{in_input_mode, InputMode, TextFieldFocused},
        NovaUiPlugin,
    };

    // nova_ui's real arbiter and the pane switch under the plugin's own gate.
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, InputPlugin, NovaUiPlugin));
    app.insert_state(PauseStates::Interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    app.insert_resource(InterfacePaneType::Inventory);
    nova_gameplay::test_support::show_every_interface_feature(&mut app);
    app.add_systems(
        Update,
        step_interface_pane.run_if(in_input_mode(InputMode::Normal)),
    );
    let field = app.world_mut().spawn(TextFieldFocused::at_end("1")).id();
    app.update();

    press_key(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        *app.world().resource::<InterfacePaneType>(),
        InterfacePaneType::Inventory,
        "an arrow in the focused quantity field moves the caret, not the pane"
    );

    app.world_mut()
        .entity_mut(field)
        .remove::<TextFieldFocused>();
    app.update();
    press_key(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        *app.world().resource::<InterfacePaneType>(),
        InterfacePaneType::Jobs,
        "with the field let go, the arrow switches panes again"
    );
}

fn interface_toggle_app(pause: PauseStates) -> App {
    use bevy::{input::InputPlugin, state::app::StatesPlugin};
    use nova_input::prelude::RegisterInputActions;

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, InputPlugin))
        .insert_state(pause)
        .init_resource::<InterfacePaneType>()
        .add_systems(Update, toggle_interface);
    app.register_input_actions(nova_hud::prelude::interface_bindings());
    nova_gameplay::test_support::show_every_interface_feature(&mut app);
    app.world_mut().spawn(PlayerSpaceshipMarker);
    app.update();
    app
}

fn pause(app: &App) -> PauseStates {
    *app.world().resource::<State<PauseStates>>().get()
}

#[test]
fn tab_opens_the_interface_only_after_the_cutscene_and_title_card_clear() {
    use nova_hud::prelude::{ScreenCorner, TitleCard};

    let mut app = interface_toggle_app(PauseStates::Unpaused);
    app.insert_resource(CinematicPrompt {
        playing: true,
        skip_action: None,
    });
    press_key(&mut app, KeyCode::Tab);
    assert_eq!(pause(&app), PauseStates::Unpaused, "cutscene is playing");

    app.world_mut().resource_mut::<CinematicPrompt>().playing = false;
    app.insert_resource(CinematicTitle {
        card: Some(TitleCard {
            corner: ScreenCorner::TopLeft,
            scene: String::new(),
            location: "Cold Start".to_owned(),
            date: String::new(),
            note: String::new(),
            age: 0.0,
            seconds: 1.0,
        }),
    });
    press_key(&mut app, KeyCode::Tab);
    assert_eq!(pause(&app), PauseStates::Unpaused, "title card is up");

    app.world_mut().resource_mut::<CinematicTitle>().card = None;
    press_key(&mut app, KeyCode::Tab);
    assert_eq!(pause(&app), PauseStates::Interface);
}

#[test]
fn tab_can_open_the_interface_again_after_the_hud_is_restored() {
    let mut app = interface_toggle_app(PauseStates::Unpaused);
    app.insert_resource(HudVisibility::Cinematic);
    press_key(&mut app, KeyCode::Tab);
    assert_eq!(pause(&app), PauseStates::Unpaused);

    app.insert_resource(HudVisibility::On);
    press_key(&mut app, KeyCode::Tab);
    assert_eq!(pause(&app), PauseStates::Interface);
}

#[test]
fn tab_can_close_the_interface_when_a_cutscene_starts_behind_it() {
    let mut app = interface_toggle_app(PauseStates::Interface);
    app.insert_resource(CinematicPrompt {
        playing: true,
        skip_action: None,
    });
    press_key(&mut app, KeyCode::Tab);
    assert_eq!(pause(&app), PauseStates::Unpaused);
}

#[test]
fn tab_opens_the_interface_without_a_hud_plugin() {
    let mut app = interface_toggle_app(PauseStates::Unpaused);
    press_key(&mut app, KeyCode::Tab);
    assert_eq!(pause(&app), PauseStates::Interface);
}
