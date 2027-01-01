//! The player's chase camera and where it points the ship. Derives the camera
//! mode ([`SpaceshipCameraControlMode`]: normal / free-look / turret) and the
//! weapons-raised stance ([`WeaponsRaised`]) each frame from held inputs, and
//! exposes the live look ray ([`ActiveLookRay`]), where the player is steering
//! from the hull, and the screen-centre ray ([`ScreenCentreRay`]) the radar
//! and the component fine-lock pick with.
//!
//! Touch this module for camera framing and look-input routing. Gameplay
//! consumers should read [`WeaponsRaised`], [`ActiveLookRay`] or
//! [`ScreenCentreRay`], never the raw camera enum.
//!
//! Nova owns the rigs the controller is built on, too: [`chase`], [`skybox`],
//! [`post`], [`wasd`] and [`wasd_controller`]. The trauma shake rig they
//! compose with is [`nova_gameplay::shake`] - it is fed by combat juice, not by
//! the camera, so it sits outside this module. The private `authority` submodule
//! orders it against these, and holding the rigs here keeps that ordering
//! contract module-local rather than a cross-crate promise.

use bevy::prelude::*;
use bevy_enhanced_input::prelude::*;
use nova_input::prelude::*;

use crate::input::bindings::camera_bindings;

mod authority;
pub mod chase;
mod framing;
mod handback;
mod mode;
mod obstruction;
pub mod post;
mod resume;
mod rig;
pub mod skybox;
mod speed_fov;
pub mod wasd;
pub mod wasd_controller;
mod zoom;

pub use self::{
    authority::{CameraAuthorityPlugin, CameraAuthoritySystems},
    framing::{chase_camera_opening_pose, CAMERA_HULL_CLEARANCE},
    handback::CameraHandbackBlend,
    mode::{SpaceshipCameraControlMode, WeaponsRaised},
    obstruction::ChaseCameraObstructionState,
    resume::{
        fixed_overstep, restore_fixed_overstep, CameraView, CameraViewFault, ResumedCameraView,
        SavedCameraHandbackType, ShownBodyPose,
    },
    rig::{
        ActiveLookRay, CentreRay, ScreenCentreRay, SpaceshipCameraController,
        SpaceshipCameraFreeLookInputMarker, SpaceshipCameraInputMarker,
        SpaceshipCameraNormalInputMarker, SpaceshipCameraTurretInputMarker,
        SpaceshipRotationInputActiveMarker,
    },
    speed_fov::ChaseSpeedFovSuppressed,
    zoom::ChaseZoom,
};
use self::{
    framing::{update_camera_rig, update_chase_camera_input},
    handback::on_autopilot_disengaged,
    mode::{
        apply_roll_input, derive_control_mode_and_raised, on_rotation_input,
        on_rotation_input_completed, sync_spaceship_control_mode,
    },
    rig::{
        destroy_camera_controller, insert_camera_controller, insert_camera_freelook,
        insert_camera_turret, insert_player_input, rebuild_player_input_on_rebind,
    },
};
pub(crate) use self::{
    mode::action_held,
    rig::{CombatInput, PlayerInputMarker},
};

/// Glob-import surface: `use nova_gameplay::camera::prelude::*` re-exports the
/// public API of this module and of the six rigs it is built on.
pub mod prelude {
    pub use super::{
        chase::prelude::*, chase_camera_opening_pose, fixed_overstep, post::prelude::*,
        restore_fixed_overstep, skybox::prelude::*, wasd::prelude::*, wasd_controller::prelude::*,
        ActiveLookRay, CameraAuthorityPlugin, CameraAuthoritySystems, CameraHandbackBlend,
        CameraView, CameraViewFault, CentreRay, ChaseCameraObstructionState,
        ChaseSpeedFovSuppressed, ChaseZoom, NovaCameraSystems, ResumedCameraView,
        SavedCameraHandbackType, ScreenCentreRay, ShownBodyPose, SpaceshipCameraControlMode,
        SpaceshipCameraController, SpaceshipCameraControllerPlugin,
        SpaceshipCameraFreeLookInputMarker, SpaceshipCameraInputMarker,
        SpaceshipCameraNormalInputMarker, SpaceshipCameraTurretInputMarker,
        SpaceshipRotationInputActiveMarker, WeaponsRaised, CAMERA_HULL_CLEARANCE,
    };
}

/// System set holding the camera-rig sync and look-input systems, ordered after
/// the hud set by [`SpaceshipSystems`](nova_gameplay::plugin::SpaceshipSystems).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct NovaCameraSystems;

/// Wires the player chase camera, its mode/stance derivation and the look ray.
/// Added by [`NovaGameplayPlugin`](nova_gameplay::plugin::NovaGameplayPlugin).
pub struct SpaceshipCameraControllerPlugin;

impl Plugin for SpaceshipCameraControllerPlugin {
    fn build(&self, app: &mut App) {
        trace!("SpaceshipCameraControllerPlugin: build");

        app.register_input_actions(camera_bindings());

        app.init_resource::<SpaceshipCameraControlMode>();
        app.init_resource::<ChaseZoom>();
        app.add_input_context::<PlayerInputMarker>();

        app.add_observer(insert_camera_controller);
        app.add_observer(insert_camera_freelook);
        app.add_observer(insert_camera_turret);
        app.add_observer(insert_player_input);
        app.add_systems(
            Update,
            rebuild_player_input_on_rebind.run_if(resource_changed::<InputBindings>),
        );
        app.add_observer(destroy_camera_controller);
        app.add_observer(speed_fov::restore_chase_speed_fov);

        app.add_observer(on_autopilot_disengaged);

        app.add_observer(on_rotation_input);
        app.add_observer(on_rotation_input_completed);

        app.register_type::<WeaponsRaised>();
        app.register_type::<ChaseCameraObstructionState>();

        app.add_systems(
            Update,
            // Read the outgoing rig before the mode system replaces it.
            (
                // Only derive the combat/free-look mode while the player has the
                // helm: under the interface (or the pause menu), RMB must NOT flip
                // the ship into Turret/combat stance - it belongs to whatever
                // owns the screen (e.g. the map's orbit drag). Freezing the
                // derivation holds the last mode; it re-reads held inputs on
                // unpause.
                // A Load's hold keeps the saved mode the same way.
                derive_control_mode_and_raised
                    .run_if(in_state(nova_gameplay::PauseStates::Unpaused))
                    .run_if(|freeze: Option<Res<nova_gameplay::freeze::ClockFreeze>>| {
                        !nova_gameplay::freeze::ClockFreeze::is_resuming(freeze.as_deref())
                    }),
                update_chase_camera_input,
                sync_spaceship_control_mode,
                apply_roll_input,
                update_camera_rig,
            )
                .chain()
                .in_set(NovaCameraSystems),
        );

        app.add_systems(
            PostUpdate,
            (
                // A scenario can move the hull or release the shot after Update.
                update_chase_camera_input
                    .run_if(any_with_component::<chase::ChaseCameraCut>)
                    .before(chase::ChaseCameraSystems::Sync),
                obstruction::avoid_chase_camera_obstruction
                    .run_if(resource_exists::<avian3d::collider_tree::ColliderTrees>)
                    .after(chase::ChaseCameraSystems::Sync),
            )
                .in_set(CameraAuthoritySystems::Solve),
        );
        app.add_systems(
            PostUpdate,
            speed_fov::update_chase_speed_fov
                .in_set(CameraAuthoritySystems::Solve)
                .before(bevy::camera::CameraUpdateSystems),
        );

        // Every camera-Transform writer in the app - nova's three rigs and
        // nova's scripted pose - is ordered by this one chain. Guarded because
        // nova_scenario adds it too when it is the only camera consumer, and
        // plugin add order between the two crates is the app's business.
        if !app.is_plugin_added::<CameraAuthorityPlugin>() {
            app.add_plugins(CameraAuthorityPlugin);
        }
    }
}
