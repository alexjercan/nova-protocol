//! `nova_input` is the bindings registry: the one table that says which named
//! player actions exist, what each is called on screen, and which physical
//! sources it occupies.
//!
//! It is a LEAF on purpose - bevy, `bevy_enhanced_input` and, behind the
//! `serde` feature the save file needs, serde. The
//! rigs (`nova_ship`, `nova_scenario`) are BUILT FROM it, and every rebind
//! surface (`nova_menu`, `nova_editor`, `nova_interface`) reads it, so it has to
//! sit below all of them. A crate that also held the process channel would
//! have to sit above `nova_scenario` too, and `nova_scenario` already depends
//! on `nova_ship`: that is a cycle, which is why the channel is its own crate.
//!
//! The table is a RESOURCE rather than a property of a rig entity because the
//! settings panel renders in the main menu, where no rig exists - the flight
//! rig spawns with the player ship.
//!
//! Defaults are pure data: each owning crate exposes its action list as a
//! plain function, and [`NovaInputPlugin`] is what turns those into the live
//! [`InputBindings`]. Offline consumers - the content lint has no world - call
//! the plain function instead.
//!
//! [`dispatch`] rides here for the same reason: driving an action by name is a
//! lookup in this table plus a press, so it belongs where the table lives.
#![warn(missing_docs)]

pub mod context;
pub mod device;
pub mod dispatch;
pub mod message;
pub mod poll;
pub mod registry;
pub mod sensitivity;
pub mod source;

use bevy::prelude::*;

use crate::{
    context::ActiveContexts, device::InputDeviceType, registry::InputBindings,
    sensitivity::prelude::MouseSensitivityPlugin,
};

/// Installs the empty [`InputBindings`] table, the active-device tracker and
/// the mouse sensitivities.
/// Every crate that owns actions registers into the table from its own plugin's
/// `build`, so it is complete before the first frame and stays populated with
/// no ship in the world.
pub struct NovaInputPlugin;

impl Plugin for NovaInputPlugin {
    fn build(&self, app: &mut App) {
        install(app);
        app.register_type::<InputDeviceType>();
        // In `PostUpdate`: a press edge lives through the frame it lands in,
        // a scripted one included (it is synthesized in `PreUpdate`), so the
        // tracker sees every press. The new answer is then the same for every
        // `Update` reader of the next frame, with no ordering between them.
        app.add_systems(PostUpdate, device::track_input_device);
        app.add_plugins(MouseSensitivityPlugin);
    }
}

/// The resources every entry point installs.
///
/// [`poll::InputSources`] takes bevy's two button resources as NON-optional,
/// and this crate defines that parameter, so this crate guarantees they are
/// there: a headless app carries no `InputPlugin`, and leaving the guarantee
/// to consumers had one of them inserting the resources for the whole tree
/// while the next one's tests did it by hand.
fn install(app: &mut App) {
    app.init_resource::<InputBindings>();
    app.init_resource::<ActiveContexts>();
    app.init_resource::<InputDeviceType>();
    app.init_resource::<ButtonInput<KeyCode>>();
    app.init_resource::<ButtonInput<MouseButton>>();
}

/// Register actions into [`InputBindings`] from a plugin's `build`.
pub trait RegisterInputActions {
    /// Add these actions to the table, creating it if this runs before
    /// [`NovaInputPlugin`]. Plugin order is not a constraint on purpose: a
    /// rig's actions belong to the rig's own plugin, and a test app that adds
    /// one plugin should get exactly that plugin's actions.
    fn register_input_actions(
        &mut self,
        actions: impl IntoIterator<Item = registry::ActionBinding>,
    ) -> &mut Self;
}

impl RegisterInputActions for App {
    fn register_input_actions(
        &mut self,
        actions: impl IntoIterator<Item = registry::ActionBinding>,
    ) -> &mut Self {
        install(self);
        let mut table = self.world_mut().resource_mut::<InputBindings>();
        for action in actions {
            table.register(action);
        }
        self
    }
}

/// Glob-import surface: `use nova_input::prelude::*` brings the registry, the
/// action record, the physical-source vocabulary and the plugin into scope.
pub mod prelude {
    pub use super::{
        context::{ActionContext, ActiveContexts},
        device::InputDeviceType,
        dispatch,
        dispatch::{DispatchError, DrivenPresses, InputPhase, SynthesizedGamepad},
        message::{message_goal, message_parts, message_parts_or_words, MessagePart},
        poll::InputSources,
        registry::{
            captured_binds, rebind_verdict, wire_name, ActionAxes, ActionBinding, BindingChip,
            BindingSpec, ConflictRule, GamepadStick, InputBindings, PointerRule, RebindPolicy,
            RebindRefusalType, RebindSurface, RebindVerdict, WheelDirection,
        },
        sensitivity::{
            apply_mouse_sensitivity, mouse_sensitivity, MouseInvertY, MousePath, MouseSensitivity,
            MouseSensitivityPlugin, MouseSensitivityRange, MouseSensitivitySystems,
        },
        source::{
            binding_source, gamepad_label, key_symbol, keyboard_label, modifier_pair,
            source_bindings, source_label, InputSource,
        },
        NovaInputPlugin, RegisterInputActions,
    };
}
