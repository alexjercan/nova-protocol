//! Opening and closing the TAB interface, and the modal prompt's visible text
//! state.

use super::*;

#[test]
fn tab_opens_and_closes_the_interface() {
    let mut app = toggle_app();
    assert_eq!(pause_state(&app), PauseStates::Unpaused);
    press_tab(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Interface,
        "Tab from Unpaused opens the interface"
    );
    press_tab(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "Tab inside the interface closes it"
    );
    open_commands(&mut app);
    press_tab(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Commands,
        "Tab inside the command modal is the prompt's completion"
    );
}

/// Tab is inert with no ship on the field. `Playing` also covers the editor's
/// build mode, and a Tab there used to arm the freeze axis over a scene the
/// interface cannot draw for: the press looked like it did nothing, then Play
/// opened straight into it.
#[test]
fn tab_does_not_open_the_interface_without_a_ship() {
    let mut app = toggle_app();
    for ship in app
        .world_mut()
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .iter(app.world())
        .collect::<Vec<_>>()
    {
        app.world_mut().despawn(ship);
    }

    press_tab(&mut app);

    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "no ship, no interface - and no stuck freeze state either"
    );
}

/// A void world that lists no interface feature has no interface: TAB in
/// flight opens nothing, and a run with no features at all is the same.
#[test]
fn tab_does_not_open_the_interface_when_the_run_shows_no_feature() {
    let mut app = toggle_app();
    app.insert_resource(InterfaceFeatures::from_list(&[]));
    press_tab(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "an empty interface list refuses TAB"
    );

    app.world_mut().remove_resource::<InterfaceFeatures>();
    press_tab(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "no running scenario, no interface"
    );
}

#[test]
fn tab_completes_a_command_in_the_modal() {
    let mut app = toggle_app();
    init_terminal_input_resources(&mut app);
    app.add_systems(
        Update,
        handle_terminal_keyboard.run_if(in_state(GameStates::Playing)),
    );

    open_commands(&mut app);
    press_text(&mut app, "he");
    press_tab(&mut app);

    let terminal = app.world().resource::<CommandTerminal>();
    assert_eq!(terminal.prompt(), "help");
    assert_eq!(terminal.cursor(), 4);
}

#[test]
fn terminal_ignores_text_typed_before_the_modal_opens() {
    let mut app = toggle_app();
    init_terminal_input_resources(&mut app);
    app.add_systems(
        Update,
        handle_terminal_keyboard.run_if(in_state(GameStates::Playing)),
    );

    press_text(&mut app, "flight");
    assert_eq!(
        app.world().resource::<CommandTerminal>().prompt(),
        "",
        "keyboard text typed during flight is drained but not inserted"
    );

    open_commands(&mut app);
    assert_eq!(
        app.world().resource::<CommandTerminal>().prompt(),
        "",
        "opening the modal does not replay stale flight text into the prompt"
    );
}

#[test]
fn keyboard_input_updates_visible_prompt_text() {
    let mut app = toggle_app();
    init_terminal_input_resources(&mut app);
    app.add_systems(
        Update,
        (handle_terminal_keyboard, rebuild_terminal_ui)
            .chain()
            .run_if(in_state(GameStates::Playing)),
    );
    spawn_nova_os_shell(&mut app);

    open_commands(&mut app);
    press_text(&mut app, "he");

    let prompt = app
        .world_mut()
        .query_filtered::<&Text, With<NovaOsTerminalPromptMarker>>()
        .single(app.world())
        .expect("one visible prompt text entity");
    assert_eq!(
        prompt.0, "he",
        "typed text left of the caret, no baked-in `|`"
    );

    let ghost = app
        .world_mut()
        .query_filtered::<&Text, With<NovaOsTerminalGhostMarker>>()
        .single(app.world())
        .expect("one visible ghost text entity");
    assert_eq!(
        ghost.0, "lp",
        "completion continues inline with no leading space (fish-style)"
    );
}

#[test]
fn nova_os_inline_completion_is_same_line_continuation() {
    // The ghost, the before-cursor and after-cursor prompt pieces must all
    // render with `NoWrap` so a completion never wraps below the input line
    // (the reported "completion appears below the line" bug).
    let mut terminal = CommandTerminal::default();
    type_text(&mut terminal, "hel");
    assert_eq!(prompt_before_cursor(&terminal), "hel");
    assert_eq!(prompt_after_cursor(&terminal), "");
    assert_eq!(
        prompt_completion_ghost(&terminal),
        "p",
        "ghost is the raw suffix, no leading space"
    );

    // With the caret moved into the middle, the block caret splits the typed
    // text: `he` renders left of it, `lp` (from a full `help`) to its right.
    type_text(&mut terminal, "p");
    terminal.move_cursor_left();
    terminal.move_cursor_left();
    assert_eq!(prompt_before_cursor(&terminal), "he");
    assert_eq!(prompt_after_cursor(&terminal), "lp");

    let mut app = toggle_app();
    init_terminal_input_resources(&mut app);
    app.add_systems(
        Update,
        (handle_terminal_keyboard, rebuild_terminal_ui)
            .chain()
            .run_if(in_state(GameStates::Playing)),
    );
    spawn_nova_os_shell(&mut app);
    open_commands(&mut app);
    press_text(&mut app, "hel");

    for marker_layout in app
        .world_mut()
        .query_filtered::<&TextLayout, Or<(
            With<NovaOsTerminalPromptMarker>,
            With<NovaOsTerminalPromptAfterMarker>,
            With<NovaOsTerminalGhostMarker>,
        )>>()
        .iter(app.world())
    {
        assert_eq!(
            marker_layout.linebreak,
            LineBreak::NoWrap,
            "prompt/ghost pieces must not wrap to a line below the input"
        );
    }
}

#[test]
fn nova_os_block_caret_is_absolute_and_tracks_measured_text_width() {
    // The block caret is ABSOLUTE (so it never advances the row and pushes the
    // ghost a cell right) and is positioned at the MEASURED rendered width of
    // the typed-before text - so it sits ON the first after-cursor /
    // completion-ghost letter regardless of the font's glyph advance (owner
    // playtest: "at the same position as the caret we have the first letter
    // that can be used"). `position_nova_os_block_caret` copies the before-text
    // node's `ComputedNode` width (converted to logical px) onto the caret.
    let mut app = toggle_app();
    init_terminal_input_resources(&mut app);
    app.add_systems(
        Update,
        (handle_terminal_keyboard, rebuild_terminal_ui)
            .chain()
            .run_if(in_state(GameStates::Playing)),
    );
    spawn_nova_os_shell(&mut app);
    open_commands(&mut app);
    press_text(&mut app, "hel");

    let (caret_entity, caret) = app
        .world_mut()
        .query_filtered::<(Entity, &Node), With<NovaOsTerminalCaretMarker>>()
        .single(app.world())
        .map(|(e, n)| (e, n.clone()))
        .expect("one block caret");
    assert_eq!(
        caret.position_type,
        PositionType::Absolute,
        "the caret is absolute so it never advances the row (would push the ghost right)"
    );

    // MinimalPlugins runs no UI layout, so stamp a known rendered width on the
    // before-text node (as the layout pass would) and a 2x scale factor to
    // prove the physical->logical conversion. The caret must copy that width.
    let before_entity = app
        .world_mut()
        .query_filtered::<Entity, With<NovaOsTerminalPromptMarker>>()
        .single(app.world())
        .expect("one before-cursor prompt text");
    // A width deliberately NOT a multiple of the old `chars * 0.6em` cell
    // (16 * 0.6 = 9.6px), so the asserted number itself proves the caret is
    // measure-derived rather than char-derived.
    app.world_mut()
        .entity_mut(before_entity)
        .insert(ComputedNode {
            size: Vec2::new(50.0, 18.0),
            inverse_scale_factor: 0.5,
            ..ComputedNode::DEFAULT
        });

    app.world_mut()
        .run_system_once(position_nova_os_block_caret)
        .expect("caret positioner runs");

    let caret_left = app
        .world()
        .entity(caret_entity)
        .get::<Node>()
        .expect("caret node")
        .left;
    assert_eq!(
        caret_left,
        Val::Px(25.0),
        "the caret lands on the MEASURED typed-text width (50.0 physical * 0.5 \
         scale = 25.0 logical px, not any `chars * 9.6` cell step)"
    );
}
/// The gamepad right-stick click (`RightThumb`) opens and closes the interface
/// too. Narrowing the pad button away fails this.
#[test]
fn pad_opens_and_closes_the_interface() {
    let mut app = toggle_app();
    assert_eq!(pause_state(&app), PauseStates::Unpaused);

    press_pad(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Interface,
        "the right-stick click opens the interface"
    );
    press_pad(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "the right-stick click closes the interface"
    );
}

#[test]
fn tab_is_inert_while_the_pause_menu_owns_the_freeze() {
    let mut app = toggle_app();
    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Paused);
    app.update();
    press_tab(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Paused,
        "Tab does nothing while the pause menu is up"
    );
}

/// One Escape press, released before the next frame.
fn press_escape(app: &mut App) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(KeyCode::Escape);
    keys.clear();
    app.update();
}

/// Escape with a part in hand in the Hull pane puts the part away and does
/// nothing else: the interface stays open. With the hand empty, the next
/// Escape closes the interface as before.
#[test]
fn escape_puts_a_held_part_away_before_it_closes_the_interface() {
    let mut app = toggle_app();
    app.add_systems(
        Update,
        close_surface_from_menu_keys.before(toggle_interface),
    );
    app.insert_resource(crate::pane::InterfacePaneType::Hull);
    app.insert_resource(nova_ship::prelude::HeldPart(Some("pdc".to_string())));
    press_tab(&mut app);
    assert_eq!(pause_state(&app), PauseStates::Interface);

    press_escape(&mut app);
    assert_eq!(
        app.world().resource::<nova_ship::prelude::HeldPart>().0,
        None,
        "Escape empties the hand"
    );
    assert_eq!(
        pause_state(&app),
        PauseStates::Interface,
        "the press that empties the hand leaves the interface open"
    );

    press_escape(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Unpaused,
        "with the hand empty, Escape closes the interface"
    );
}

/// A toggle rig with the interface open on `pane` and the back-out owner in
/// place.
fn escape_rig(pane: crate::pane::InterfacePaneType) -> App {
    let mut app = toggle_app();
    app.add_systems(
        Update,
        close_surface_from_menu_keys.before(toggle_interface),
    );
    app.insert_resource(pane);
    press_tab(&mut app);
    assert_eq!(pause_state(&app), PauseStates::Interface);
    app
}

/// Escape with a drop confirm up in the Jobs pane cancels the confirm and
/// leaves the interface open. With no confirm, the next Escape closes it.
#[test]
fn escape_backs_out_of_a_jobs_ask_before_it_closes_the_interface() {
    let mut app = escape_rig(crate::pane::InterfacePaneType::Jobs);
    app.init_resource::<crate::jobs::JobsRuntime>();
    app.world_mut()
        .resource_mut::<crate::jobs::JobsRuntime>()
        .confirm_drop = Some(nova_gameplay::prelude::JobId::slot(
        nova_events::prelude::GeneratedBodyId::new(
            nova_events::prelude::SectorCoord::ORIGIN,
            "cluster_0_0_0_station",
            0,
        ),
        0,
        0,
    ));

    press_escape(&mut app);
    let jobs = app.world().resource::<crate::jobs::JobsRuntime>();
    assert!(
        jobs.confirm_drop.is_none() && jobs.confirm_refresh.is_none(),
        "Escape cancels the confirm"
    );
    assert_eq!(
        pause_state(&app),
        PauseStates::Interface,
        "the press that cancels the confirm leaves the interface open"
    );

    press_escape(&mut app);
    assert_eq!(pause_state(&app), PauseStates::Unpaused);
}

/// Escape over the Craft view returns to the Inventory view and leaves the
/// interface open. With the view closed, the next Escape closes it.
#[test]
fn escape_returns_from_the_craft_view_to_the_inventory_before_it_closes_the_interface() {
    let mut app = escape_rig(crate::pane::InterfacePaneType::Inventory);
    app.init_resource::<crate::craft::CraftRuntime>();
    app.world_mut()
        .resource_mut::<crate::craft::CraftRuntime>()
        .open();

    press_escape(&mut app);
    assert!(
        !app.world()
            .resource::<crate::craft::CraftRuntime>()
            .is_open(),
        "Escape closes the Craft view"
    );
    assert_eq!(
        (
            pause_state(&app),
            *app.world().resource::<crate::pane::InterfacePaneType>()
        ),
        (
            PauseStates::Interface,
            crate::pane::InterfacePaneType::Inventory
        ),
        "the press that closes the view leaves the Inventory open"
    );

    press_escape(&mut app);
    assert_eq!(pause_state(&app), PauseStates::Unpaused);
}

/// Escape while a text field has the keyboard belongs to the field, which
/// reverts and blurs itself: the interface stays open.
#[test]
fn escape_in_a_focused_field_keeps_the_interface_open() {
    let mut app = escape_rig(crate::pane::InterfacePaneType::Inventory);
    app.insert_resource(nova_ui::input_mode::prelude::InputMode::Insert);

    press_escape(&mut app);
    assert_eq!(
        pause_state(&app),
        PauseStates::Interface,
        "a focused field answers Escape, not the interface"
    );

    app.insert_resource(nova_ui::input_mode::prelude::InputMode::Normal);
    press_escape(&mut app);
    assert_eq!(pause_state(&app), PauseStates::Unpaused);
}

/// Escape over an offer hull's Info goes back to the Ships pane, as the
/// header's Close does, and only the next Escape closes the interface.
#[test]
fn escape_closes_the_hull_info_before_the_interface() {
    let mut app = escape_rig(crate::pane::InterfacePaneType::Hull);
    let hull = app.world_mut().spawn_empty().id();
    app.insert_resource(crate::hull::HullViewSubject(
        crate::hull::HullSubjectType::Info(hull),
    ));

    press_escape(&mut app);
    assert_eq!(
        *app.world().resource::<crate::pane::InterfacePaneType>(),
        crate::pane::InterfacePaneType::Ships,
        "Escape returns from the hull Info to the Ships pane"
    );
    assert_eq!(pause_state(&app), PauseStates::Interface);

    press_escape(&mut app);
    assert_eq!(pause_state(&app), PauseStates::Unpaused);
}
