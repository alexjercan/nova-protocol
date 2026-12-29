use super::*;

/// Press and release an arrow key through the keyboard messages a window
/// writes, one frame each.
fn press_arrow(app: &mut App, key_code: KeyCode) {
    use bevy::input::{
        keyboard::{Key, KeyboardInput},
        ButtonState,
    };

    let logical_key = match key_code {
        KeyCode::ArrowLeft => Key::ArrowLeft,
        KeyCode::ArrowRight => Key::ArrowRight,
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

    press_arrow(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        *app.world().resource::<InterfacePaneType>(),
        InterfacePaneType::Inventory,
        "an arrow in the focused quantity field moves the caret, not the pane"
    );

    app.world_mut()
        .entity_mut(field)
        .remove::<TextFieldFocused>();
    app.update();
    press_arrow(&mut app, KeyCode::ArrowRight);
    assert_eq!(
        *app.world().resource::<InterfacePaneType>(),
        InterfacePaneType::Jobs,
        "with the field let go, the arrow switches panes again"
    );
}
