//! The TAB interface vocabulary: every named action the interface and its panes
//! answer to, as plain data.
//!
//! The interface itself is `nova_interface`'s. The names live here, under it,
//! because message text names them too: the content lint checks a key token
//! against every action the game has, and it cannot see `nova_interface`.
//!
//! These are the DEFAULTS, not the live table - `nova_interface`'s plugin
//! registers them into [`InputBindings`](nova_input::prelude::InputBindings) at
//! build, and every reader looks them up by name from there, so a rebind moves
//! the interface with it.
//!
//! None of these are `bevy_enhanced_input` rigs. A rig spawns with the player
//! ship, and the interface has to answer while the flight keys are off.

use bevy::prelude::*;
use nova_input::prelude::*;

/// The interface vocabulary.
pub mod prelude {
    pub use super::interface_bindings;
}

/// Opening and closing the interface, plus the shared controls its panes read.
///
/// The two viewers share the orbit, reframe and cycle verbs deliberately: `map`
/// and `ship` are the same instrument pointed at different subjects, and a
/// player who learns to fly one has learned the other. Only the verbs that act
/// on the subject are per-pane - and `map_goto` and `hull_mates` may share a key
/// for the same reason, because only one pane is on screen at a time.
///
/// Three firing contexts, and the split is what makes the shared keys legal.
/// `interface_toggle` is `Always` - it has to open the interface from wherever
/// the player is. The orbit, cycle and pane-switch verbs are `Viewer`: live
/// while the interface owns the screen, quiet under the command modal, where
/// the keyboard is typing. The per-pane verbs are `InterfacePane`, so `map_goto`
/// and `hull_mates` can both hold `G` without colliding, and `viewer_next` and
/// a future `map_next` could not.
///
/// # What the pad reaches
///
/// `Viewer` does not overlap `Flight`, so the viewer verbs REUSE the flight
/// rig's buttons rather than hunting for spare ones: the D-pad orbits, the
/// triggers dolly, the bumpers step the selection, the left stick press
/// reframes. Only the two `Always` actions (the interface toggle on Right Thumb,
/// the HUD cycle on View) are off limits, plus the fixed Menu pause chord.
///
/// A pad runs out before the pane verbs do. `InterfacePane` overlaps `Viewer`, so
/// only the two face buttons the camera does not use are left: Y switches the
/// pane, and A goes to what each pane does MOST. `map_chart`, `hull_repair`,
/// `hull_rebind` and `hull_delete` stay keyboard-only
/// rather than take a camera verb's button away.
pub fn interface_bindings() -> Vec<ActionBinding> {
    use InputSource::{Gamepad, Keyboard};
    vec![
        // RightThumb, and only RightThumb: this is `Always`, so it collides
        // with every context at once.
        ActionBinding::new("interface_toggle", "SYSTEM", "Open Interface")
            .context(ActionContext::Always)
            .keyboard([Keyboard(KeyCode::Tab)])
            .gamepad([Gamepad(GamepadButton::RightThumb)]),
        ActionBinding::new("interface_next_tab", "INTERFACE", "Next Pane")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::ArrowRight)])
            .gamepad([Gamepad(GamepadButton::North)]),
        // Keyboard only: the pad has no free button, and Y comes round to
        // every pane.
        ActionBinding::new("interface_prev_tab", "INTERFACE", "Previous Pane")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::ArrowLeft)]),
        // The shared viewer controls. `map` and `ship` both drive an orbit
        // camera over a schematic, so they answer the same verbs.
        ActionBinding::new("viewer_orbit_left", "INTERFACE", "Turn Left")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::KeyQ)])
            .gamepad([Gamepad(GamepadButton::DPadLeft)]),
        ActionBinding::new("viewer_orbit_right", "INTERFACE", "Turn Right")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::KeyE)])
            .gamepad([Gamepad(GamepadButton::DPadRight)]),
        ActionBinding::new("viewer_orbit_up", "INTERFACE", "Tilt Up")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::KeyR)])
            .gamepad([Gamepad(GamepadButton::DPadUp)]),
        ActionBinding::new("viewer_orbit_down", "INTERFACE", "Tilt Down")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::KeyF)])
            .gamepad([Gamepad(GamepadButton::DPadDown)]),
        ActionBinding::new("viewer_pan_forward", "INTERFACE", "Pan Forward")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::KeyW)])
            .gamepad([Gamepad(GamepadButton::RightTrigger2)]),
        ActionBinding::new("viewer_pan_back", "INTERFACE", "Pan Back")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::KeyS)])
            .gamepad([Gamepad(GamepadButton::LeftTrigger2)]),
        ActionBinding::new("viewer_pan_left", "INTERFACE", "Pan Left")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::KeyA)])
            .gamepad([Gamepad(GamepadButton::West)]),
        ActionBinding::new("viewer_pan_right", "INTERFACE", "Pan Right")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::KeyD)])
            .gamepad([Gamepad(GamepadButton::East)]),
        ActionBinding::new("viewer_reframe", "INTERFACE", "Reset View")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::KeyT)])
            .gamepad([Gamepad(GamepadButton::LeftThumb)]),
        ActionBinding::new("viewer_next", "INTERFACE", "Select Next")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::BracketRight)])
            .gamepad([Gamepad(GamepadButton::RightTrigger)]),
        ActionBinding::new("viewer_prev", "INTERFACE", "Select Previous")
            .context(ActionContext::Viewer)
            .keyboard([Keyboard(KeyCode::BracketLeft)])
            .gamepad([Gamepad(GamepadButton::LeftTrigger)]),
        // What each pane does to the thing it has selected.
        ActionBinding::new("map_goto", "MAP", "Go to")
            .context(ActionContext::InterfacePane("map"))
            .keyboard([Keyboard(KeyCode::KeyG)])
            .gamepad([Gamepad(GamepadButton::South)]),
        // Keyboard only: the pad's two free face buttons are pane switch and
        // GOTO, and the Local / Sectors switch sits over the view.
        ActionBinding::new("map_chart", "MAP", "Sectors View")
            .context(ActionContext::InterfacePane("map"))
            .keyboard([Keyboard(KeyCode::KeyC)]),
        // Z/X are flight autopilot keys, but Flight is quiet while the Map
        // owns the screen; the Sectors view alone reads these pane actions.
        ActionBinding::new("map_layer_down", "MAP", "Layer Down")
            .context(ActionContext::InterfacePane("map"))
            .keyboard([Keyboard(KeyCode::KeyZ)]),
        ActionBinding::new("map_layer_up", "MAP", "Layer Up")
            .context(ActionContext::InterfacePane("map"))
            .keyboard([Keyboard(KeyCode::KeyX)]),
        ActionBinding::new("hull_mates", "HULL", "Mates Overlay")
            .context(ActionContext::InterfacePane("hull"))
            .keyboard([Keyboard(KeyCode::KeyG)])
            .gamepad([Gamepad(GamepadButton::South)]),
        ActionBinding::new("hull_repair", "HULL", "Repair Section")
            .context(ActionContext::InterfacePane("hull"))
            .keyboard([Keyboard(KeyCode::KeyP)]),
        ActionBinding::new("hull_rebind", "HULL", "Rebind Section Key")
            .context(ActionContext::InterfacePane("hull"))
            .keyboard([Keyboard(KeyCode::KeyB)]),
        ActionBinding::new("hull_delete", "HULL", "Delete Section")
            .context(ActionContext::InterfacePane("hull"))
            .keyboard([Keyboard(KeyCode::Delete)]),
        // With a part in hand the tilt keys roll it and cycle its mating
        // socket, as the editor's R and F do. They FOLLOW the tilt keys: the
        // Hull pane reads one or the other by whether a part is in hand, so
        // one rebind moves both and they never need a row of their own.
        ActionBinding::new("hull_part_roll", "HULL", "Roll Part")
            .follows("viewer_orbit_up")
            .context(ActionContext::InterfacePane("hull"))
            .keyboard([Keyboard(KeyCode::KeyR)])
            .gamepad([Gamepad(GamepadButton::DPadUp)]),
        ActionBinding::new("hull_part_socket", "HULL", "Cycle Part Socket")
            .follows("viewer_orbit_down")
            .context(ActionContext::InterfacePane("hull"))
            .keyboard([Keyboard(KeyCode::KeyF)])
            .gamepad([Gamepad(GamepadButton::DPadDown)]),
        // The editor's pipette: the section under the pointer puts its part in
        // hand. It follows the turn key the Hull pane leaves to the pad, and
        // is read off the desk only, as the pad has no pointer to aim with.
        ActionBinding::new("hull_pick", "HULL", "Pick Part")
            .follows("viewer_orbit_left")
            .context(ActionContext::InterfacePane("hull"))
            .keyboard([Keyboard(KeyCode::KeyQ)])
            .gamepad([Gamepad(GamepadButton::DPadLeft)]),
    ]
}
