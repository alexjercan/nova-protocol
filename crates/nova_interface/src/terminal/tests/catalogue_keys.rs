//! TAB and Esc in the Ship pane at a refit dock. The Catalogue is a view of
//! the Ship page, not an overlay: TAB is the interface's key there as in
//! every pane, and Esc steps back one layer per press, the Catalogue view
//! one of them.

use nova_ship::prelude::HeldPart;
use nova_ui::prelude::InputMode;

use super::*;
use crate::{
    pane::InterfacePaneType,
    ship::{ShipRuntime, ShipViewType},
};

/// The toggle rig with the back-out owner before the toggle, as the plugins
/// order them, open on the Ship pane docked at a refit in `view`.
fn ship_rig(view: ShipViewType) -> App {
    let mut app = toggle_app();
    app.add_message::<KeyboardInput>();
    app.init_resource::<InputMode>();
    app.init_resource::<HeldPart>();
    app.insert_resource(InterfacePaneType::Ship);
    app.add_systems(
        Update,
        close_surface_from_menu_keys.before(toggle_interface),
    );
    press_tab(&mut app);
    assert_eq!(pause_state(&app), PauseStates::Interface);
    app.insert_resource(ShipRuntime {
        refits: true,
        view,
        ..default()
    });
    app
}

/// One key press, released before the next frame.
fn tap(app: &mut App, key: KeyCode) {
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(key);
    app.update();
    let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
    keys.release(key);
    keys.clear();
    app.update();
}

/// TAB in the Catalogue view closes the interface like anywhere else.
#[test]
fn tab_closes_the_interface_from_the_catalogue_view() {
    let mut app = ship_rig(ShipViewType::Catalogue);

    press_tab(&mut app);

    assert_eq!(pause_state(&app), PauseStates::Unpaused);
}

/// Every layer the Ship pane can stack, from the innermost out: the part in
/// hand, the Catalogue view, the interface. Each Esc takes exactly one.
#[test]
fn escape_steps_back_one_layer_per_press_from_the_catalogue_to_the_interface() {
    let mut app = ship_rig(ShipViewType::Catalogue);
    app.insert_resource(HeldPart(Some("gun_0".to_string())));
    app.update();

    let layers = |app: &App| {
        (
            app.world().resource::<HeldPart>().0.is_some(),
            app.world().resource::<ShipRuntime>().view,
            pause_state(app) == PauseStates::Interface,
        )
    };
    for (press, expected) in [
        ("the part in hand", (false, ShipViewType::Catalogue, true)),
        ("the catalogue", (false, ShipViewType::Sections, true)),
        ("the interface", (false, ShipViewType::Sections, false)),
    ] {
        tap(&mut app, KeyCode::Escape);
        assert_eq!(layers(&app), expected, "one Esc leaves {press} alone");
    }
}
