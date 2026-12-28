//! WASD camera controller using bevy_enhanced_input for input handling.
//!
//! This plugin works together with the [`WASDCamera`] component from the
//! sibling [`wasd`](super::wasd) rig. It sets up input bindings for:
//! - WASD movement
//! - Mouse look for yaw and pitch
//! - Vertical movement using the space and shift keys
//! - Enable/disable mouse look using the right mouse button
//!
//! The plugin converts user input into updates to the [`WASDCameraInput`] component,
//! which can then be processed by the `WASDCameraPlugin` to update camera transform.

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use nova_input::prelude::{mouse_sensitivity, MousePath};

use super::wasd::{WASDCamera, WASDCameraInput, WASDCameraProfile};

/// Glob-import surface for the WASD camera input controller.
pub mod prelude {
    pub use super::{WASDCameraController, WASDCameraControllerPlugin};
}

/// Component that marks an entity as having a WASD camera controller.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
pub struct WASDCameraController;

/// Internal marker component used to define the input context.
#[derive(Component, Debug, Clone)]
struct WASDCameraInputMarker;

/// Component that tracks whether mouse look is currently enabled.
#[derive(Component, Clone, Copy, Debug, Default, Deref, DerefMut, Reflect)]
struct WASDCameraLookEnabled(bool);

/// Input action for movement along the horizontal plane.
#[derive(InputAction)]
#[action_output(Vec2)]
struct WASDCameraInputMove;

/// Input action for mouse look (yaw and pitch).
#[derive(InputAction)]
#[action_output(Vec2)]
struct WASDCameraInputLook;

/// Input action to enable or disable mouse look.
#[derive(InputAction)]
#[action_output(bool)]
struct WASDCameraInputEnableLook;

/// Input action for vertical movement (space/up and shift/down).
#[derive(InputAction)]
#[action_output(f32)]
struct WASDCameraInputVertical;

/// Plugin that sets up WASD camera controls.
///
/// Automatically initializes input bindings, updates the [`WASDCameraInput`]
/// component from player input, and manages enabling/disabling mouse look.
pub struct WASDCameraControllerPlugin;

impl Plugin for WASDCameraControllerPlugin {
    fn build(&self, app: &mut App) {
        trace!("WASDCameraControllerPlugin: build");

        app.add_input_context::<WASDCameraInputMarker>();

        app.add_observer(setup_wasd_camera);
        app.add_observer(destroy_wasd_camera);

        app.add_observer(on_wasd_input);
        app.add_observer(on_wasd_input_completed);
        app.add_observer(on_mouse_input);
        app.add_observer(on_mouse_input_completed);
        app.add_observer(on_enable_look_input);
        app.add_observer(on_enable_look_input_completed);
        app.add_observer(on_vertical_input);
        app.add_observer(on_vertical_input_completed);
    }
}

/// Initializes a new WASD camera entity with its profile and input bindings.
///
/// The PROFILE is what the rig is built from, so a camera that was flown with
/// the ramp off keeps it off across every remove-and-reinsert the editor's
/// framing, the gallery's park and a scripted scenario pose make. A camera that
/// carries none gets the stock profile and keeps it from then on.
fn setup_wasd_camera(
    insert: On<Insert<WASDCameraController>>,
    mut commands: Commands,
    q_profile: Query<&WASDCameraProfile>,
) {
    let entity = insert.entity;
    trace!("setup_wasd_camera: entity {:?}", entity);

    let profile = q_profile.get(entity).copied().unwrap_or_default();

    commands.entity(entity).insert((
        Camera3d::default(),
        profile,
        profile.0,
        WASDCameraLookEnabled(false),
        WASDCameraInputMarker,
        related!(
            Actions<WASDCameraInputMarker>[
                (
                    Name::new("Input: WASD Camera Move"),
                    Action::<WASDCameraInputMove>::new(),
                    Bindings::spawn((
                        Spawn((Binding::from(KeyCode::KeyD), Scale::splat(1.0))),
                        Spawn((Binding::from(KeyCode::KeyA), Negate::all(), Scale::splat(1.0))),
                        Spawn((Binding::from(KeyCode::KeyW), SwizzleAxis::YXZ, Scale::splat(1.0))),
                        Spawn((
                            Binding::from(KeyCode::KeyS),
                            Negate::all(),
                            SwizzleAxis::YXZ,
                            Scale::splat(1.0),
                        )),
                        Spawn((Binding::from(GamepadAxis::LeftStickX), Scale::splat(1.0))),
                        Spawn((
                            Binding::from(GamepadAxis::LeftStickY),
                            SwizzleAxis::YXZ,
                            Scale::splat(1.0),
                        )),
                    )),
                ),
                (
                    Name::new("Input: WASD Camera Look"),
                    Action::<WASDCameraInputLook>::new(),
                    Bindings::spawn((
                        Spawn((
                            Binding::mouse_motion(),
                            mouse_sensitivity(MousePath::FreeCamera),
                            Negate::none(),
                        )),
                        Spawn((
                            Binding::from(GamepadAxis::RightStickX),
                            Scale::splat(1.0),
                            Negate::none(),
                        )),
                        Spawn((
                            Binding::from(GamepadAxis::RightStickY),
                            SwizzleAxis::YXZ,
                            Scale::splat(1.0),
                            Negate::none(),
                        )),
                    )),
                ),
                (
                    Name::new("Input: WASD Camera Enable Look"),
                    Action::<WASDCameraInputEnableLook>::new(),
                    related!(Bindings[Binding::from(MouseButton::Right)]),
                ),
                (
                    Name::new("Input: WASD Camera Vertical"),
                    Action::<WASDCameraInputVertical>::new(),
                    Bindings::spawn((
                        Spawn(Binding::from(KeyCode::Space)),
                        Spawn((Binding::from(KeyCode::ShiftLeft), Negate::all())),
                    )),
                ),
            ]
        ),
    ));
}

/// Removes input components and bindings when the WASD camera controller is
/// removed, stashing the live settings so putting the rig back restores them.
///
/// [`WASDCameraProfile`] deliberately SURVIVES: it is the settings, and the rig
/// coming off is not the camera changing its mind about them.
fn destroy_wasd_camera(
    remove: On<Remove<WASDCameraController>>,
    mut commands: Commands,
    q_camera: Query<&WASDCamera>,
) {
    let entity = remove.entity;
    trace!("destroy_wasd_camera: entity {:?}", entity);

    let mut camera = commands.entity(entity);
    if let Ok(live) = q_camera.get(entity) {
        // TRY, because the commonest way a rig comes off is the camera being
        // DESPAWNED - leaving the editor scene takes the whole stage with it -
        // and there is no entity left to stash a profile on.
        camera.try_insert(WASDCameraProfile(*live));
    }
    camera.try_remove::<(
        Actions<WASDCameraInputMarker>,
        WASDCamera,
        WASDCameraLookEnabled,
        WASDCameraInputMarker,
    )>();
}

/// Updates horizontal movement based on WASD input.
fn on_wasd_input(fire: On<Fire<WASDCameraInputMove>>, mut q_input: Query<&mut WASDCameraInput>) {
    for mut input in &mut q_input {
        input.wasd = fire.value;
    }
}

/// Resets horizontal movement when input is completed.
fn on_wasd_input_completed(
    _: On<Complete<WASDCameraInputMove>>,
    mut q_input: Query<&mut WASDCameraInput>,
) {
    for mut input in &mut q_input {
        input.wasd = Vec2::ZERO;
    }
}

/// Updates mouse look if enabled.
fn on_mouse_input(
    fire: On<Fire<WASDCameraInputLook>>,
    mut q_input: Query<(&mut WASDCameraInput, &WASDCameraLookEnabled)>,
) {
    for (mut input, enabled) in &mut q_input {
        if !**enabled {
            continue;
        }
        input.pan = fire.value;
    }
}

/// Resets mouse look when input is completed.
fn on_mouse_input_completed(
    _: On<Complete<WASDCameraInputLook>>,
    mut q_input: Query<&mut WASDCameraInput>,
) {
    for mut input in &mut q_input {
        input.pan = Vec2::ZERO;
    }
}

/// Enables mouse look when the enable input is fired.
fn on_enable_look_input(
    _: On<Fire<WASDCameraInputEnableLook>>,
    mut q_look_enabled: Query<&mut WASDCameraLookEnabled>,
) {
    for mut look_enabled in &mut q_look_enabled {
        **look_enabled = true;
    }
}

/// Disables mouse look and resets pan when enable input completes.
fn on_enable_look_input_completed(
    _: On<Complete<WASDCameraInputEnableLook>>,
    mut q_look_enabled: Query<(&mut WASDCameraInput, &mut WASDCameraLookEnabled)>,
) {
    for (mut input, mut look_enabled) in &mut q_look_enabled {
        input.pan = Vec2::ZERO;
        **look_enabled = false;
    }
}

/// Updates vertical movement based on space/shift input.
fn on_vertical_input(
    fire: On<Fire<WASDCameraInputVertical>>,
    mut q_input: Query<&mut WASDCameraInput>,
) {
    for mut input in &mut q_input {
        input.vertical = fire.value;
    }
}

/// Resets vertical movement when input is completed.
fn on_vertical_input_completed(
    _: On<Complete<WASDCameraInputVertical>>,
    mut q_input: Query<&mut WASDCameraInput>,
) {
    for mut input in &mut q_input {
        input.vertical = 0.0;
    }
}
