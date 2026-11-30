use std::time::Duration;

use avian3d::prelude::Rotation;
use bevy::time::TimeUpdateStrategy;
use nova_gameplay::{
    shake::{CameraShake, CameraShakeInput, CameraShakeOutput, CameraShakePlugin},
    transform::prelude::PointRotationPlugin,
};

use super::*;
use crate::{
    camera::{
        authority::{CameraAuthorityPlugin, CameraAuthoritySystems},
        chase::{ChaseCamera, ChaseCameraInput, ChaseCameraPlugin, ChaseCameraState},
        framing::{update_camera_rig, update_chase_camera_input, BurnPush},
        mode::SpaceshipCameraControlMode,
        rig::{
            destroy_camera_controller, insert_camera_controller, insert_camera_freelook,
            insert_camera_turret, SpaceshipCameraController, SpaceshipCameraFreeLookInputMarker,
            SpaceshipCameraNormalInputMarker, SpaceshipCameraTurretInputMarker,
            SpaceshipRotationInputActiveMarker,
        },
        zoom::{ChaseZoom, CHASE_ZOOM_MAX},
    },
    prelude::HullEnvelopeRadius,
};

fn camera_app(with_shake: bool) -> App {
    let mut app = App::new();
    app.init_resource::<crate::sections::prelude::StationHelm>();
    app.add_plugins((
        MinimalPlugins,
        TransformPlugin,
        ChaseCameraPlugin,
        PointRotationPlugin,
    ));
    if with_shake {
        app.add_plugins(CameraShakePlugin);
    }
    app.add_plugins(CameraAuthorityPlugin);
    app.init_resource::<SpaceshipCameraControlMode>();
    app.init_resource::<ChaseZoom>();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        1.0 / 60.0,
    )));
    app.add_observer(insert_camera_controller);
    app.add_observer(insert_camera_freelook);
    app.add_observer(insert_camera_turret);
    app.add_observer(destroy_camera_controller);
    app.add_systems(
        Update,
        (update_chase_camera_input, update_camera_rig).chain(),
    );
    app
}

fn only_entity_with<M: Component>(world: &mut World) -> Entity {
    let mut query = world.query_filtered::<Entity, With<M>>();
    let entities: Vec<Entity> = query.iter(world).collect();
    assert_eq!(
        entities.len(),
        1,
        "expected one entity with {}",
        std::any::type_name::<M>()
    );
    entities[0]
}

/// The view's anchor is the base solve's: the chase smoothing's anchor, and
/// the translation the solve wrote, exactly.
fn assert_anchor_is_the_solve(world: &World, camera: Entity, view: &CameraView) {
    let state = world
        .get::<ChaseCameraState>(camera)
        .expect("chase camera state");
    assert_eq!(
        view.anchor, state.anchor_pos,
        "the anchor is the smoothing's"
    );
    assert_eq!(
        view.anchor,
        state.solved.expect("a solved pose").translation,
        "the solve stands the camera at the anchor"
    );
}

fn quaternion_distance(left: Quat, right: Quat) -> f32 {
    (left - right).length().min((left + right).length())
}

fn assert_transform_close(actual: &Transform, expected: &Transform) {
    assert!(
        (actual.translation - expected.translation).length() < 1e-4,
        "translation {:?} differs from chase solve {:?}",
        actual.translation,
        expected.translation
    );
    assert!(
        quaternion_distance(actual.rotation, expected.rotation) < 1e-4,
        "rotation {:?} differs from chase solve {:?}",
        actual.rotation,
        expected.rotation
    );
}

fn chase_sync_pose(world: &World, camera: Entity) -> Transform {
    let chase = world.get::<ChaseCamera>(camera).expect("chase camera");
    let input = world
        .get::<ChaseCameraInput>(camera)
        .expect("chase camera input");
    let state = world
        .get::<ChaseCameraState>(camera)
        .expect("chase camera state");
    let mut pose = *world.get::<Transform>(camera).expect("camera transform");
    pose.translation = state.anchor_pos;
    let focus = input.anchor_pos
        + input.anchor_rot * Vec3::NEG_Z * chase.focus_offset.z
        + input.anchor_rot * Vec3::Y * chase.focus_offset.y
        + input.anchor_rot * Vec3::X * chase.focus_offset.x;
    pose.look_at(focus, input.anchor_rot * Vec3::Y);
    pose
}

/// A resumed camera opens the chase at its saved anchor, so every loaded
/// frame shows the pose the saved world's own next frames show, bit for bit;
/// a later respawn opens the Normal rig at identity.
#[test]
fn a_resumed_camera_plays_on_exactly_as_the_camera_that_never_saved() {
    fn move_and_turn_ship(
        time: Res<Time>,
        mut ship: Single<&mut Transform, With<PlayerSpaceshipMarker>>,
    ) {
        let dt = time.delta_secs();
        ship.translation += Vec3::new(2.0, -0.5, 1.0) * dt;
        ship.rotation = Quat::from_rotation_y(0.7 * dt) * ship.rotation;
    }
    let ship_app = || {
        let mut app = camera_app(false);
        app.add_systems(Update, move_and_turn_ship.before(update_chase_camera_input));
        app
    };
    let ship_bundle = |pose: Transform| {
        (
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            HullEnvelopeRadius(6.0),
            BurnPush::default(),
            pose,
        )
    };
    let camera_pose = |app: &App, camera: Entity| *app.world().get::<Transform>(camera).unwrap();

    // The world that never exits: a camera that has eased behind a moving,
    // turning ship, with a steer and a zoom of its own.
    let mut saved = ship_app();
    let ship_rotation = Quat::from_euler(EulerRot::YXZ, 0.35, -0.2, 0.1);
    let ship = saved
        .world_mut()
        .spawn(ship_bundle(
            Transform::from_translation(Vec3::new(42.0, -7.0, 19.0)).with_rotation(ship_rotation),
        ))
        .id();
    saved.world_mut().resource_mut::<ChaseZoom>().manual = 3.0;
    let camera = saved.world_mut().spawn(SpaceshipCameraController).id();
    for _ in 0..6 {
        saved.update();
    }
    let normal = only_entity_with::<SpaceshipCameraNormalInputMarker>(saved.world_mut());
    saved
        .world_mut()
        .get_mut::<PointRotation>(normal)
        .unwrap()
        .initial_rotation = ship_rotation * Quat::from_rotation_y(0.65);
    for _ in 0..4 {
        saved.update();
    }
    let view = CameraView::capture(saved.world_mut()).expect("the camera is ready");
    let ship_at_save = *saved.world().get::<Transform>(ship).unwrap();
    let mut expected = Vec::new();
    for _ in 0..40 {
        saved.update();
        expected.push(camera_pose(&saved, camera));
    }
    assert!(
        expected[0].translation != view.anchor,
        "the chase still eases on the frame after the save"
    );

    // The loaded world: the ship at its saved pose, the camera from the view.
    // Its first update has zero delta, as a Load's clock hold does.
    let mut loaded = ship_app();
    loaded.update();
    loaded.world_mut().spawn(ship_bundle(ship_at_save));
    loaded.insert_resource(ResumedCameraView(view));
    let resumed = loaded.world_mut().spawn(SpaceshipCameraController).id();
    for (frame, expected) in expected.iter().enumerate() {
        loaded.update();
        assert_eq!(
            camera_pose(&loaded, resumed),
            *expected,
            "loaded frame {frame} shows the saved world's pose"
        );
    }
    for (rig, look, what) in [
        (
            only_entity_with::<SpaceshipCameraNormalInputMarker>(loaded.world_mut()),
            view.steer,
            "the Normal rig opens at the saved steer",
        ),
        (
            only_entity_with::<SpaceshipCameraFreeLookInputMarker>(loaded.world_mut()),
            view.free_look,
            "the FreeLook rig opens at the saved look",
        ),
        (
            only_entity_with::<SpaceshipCameraTurretInputMarker>(loaded.world_mut()),
            view.turret,
            "the Turret rig opens at the saved look",
        ),
    ] {
        assert_eq!(
            loaded
                .world()
                .get::<PointRotation>(rig)
                .unwrap()
                .initial_rotation,
            look,
            "{what}"
        );
    }
    assert_eq!(loaded.world().resource::<ChaseZoom>().manual(), 3.0);
    assert!(!loaded.world().contains_resource::<ResumedCameraView>());

    // A death respawn consumes no second saved view and opens the default rig.
    loaded
        .world_mut()
        .entity_mut(resumed)
        .remove::<SpaceshipCameraController>();
    loaded.update();
    loaded
        .world_mut()
        .entity_mut(resumed)
        .insert(SpaceshipCameraController);
    loaded.update();
    let normal = only_entity_with::<SpaceshipCameraNormalInputMarker>(loaded.world_mut());
    assert_eq!(
        loaded
            .world()
            .get::<PointRotation>(normal)
            .unwrap()
            .initial_rotation,
        Quat::IDENTITY,
        "a respawn opens the Normal rig at identity"
    );
    let expected_chase = chase_sync_pose(loaded.world(), resumed);
    assert_transform_close(&camera_pose(&loaded, resumed), &expected_chase);
}

/// A captured view follows the base chase solve, not shake or a scripted
/// override, and keeps each rig's look as it is.
#[test]
fn a_captured_view_is_the_base_solve_s_anchor_without_shake_or_a_scripted_pose() {
    fn pin_scripted_pose(mut camera: Single<&mut Transform, With<SpaceshipCameraController>>) {
        camera.translation = Vec3::new(130.0, -48.0, 76.0);
        camera.rotation = Quat::from_euler(EulerRot::YXZ, 1.3, -0.7, 0.4);
    }

    let mut app = camera_app(true);
    let ship_rotation = Quat::from_euler(EulerRot::YXZ, -0.55, 0.25, 0.18);
    app.world_mut().spawn((
        SpaceshipRootMarker,
        PlayerSpaceshipMarker,
        BurnPush::default(),
        Transform::from_translation(Vec3::new(-24.0, 13.0, 37.0)).with_rotation(ship_rotation),
        Rotation(ship_rotation),
    ));
    let camera = app.world_mut().spawn(SpaceshipCameraController).id();
    for _ in 0..80 {
        app.update();
    }
    let normal = only_entity_with::<SpaceshipCameraNormalInputMarker>(app.world_mut());
    let free = only_entity_with::<SpaceshipCameraFreeLookInputMarker>(app.world_mut());
    let turret = only_entity_with::<SpaceshipCameraTurretInputMarker>(app.world_mut());
    let normal_steer = Quat::from_euler(EulerRot::YXZ, 0.42, -0.17, 0.08);
    app.world_mut()
        .get_mut::<PointRotation>(normal)
        .unwrap()
        .initial_rotation = normal_steer;
    for _ in 0..3 {
        app.update();
    }

    // Normal play: the base solve and the propagated rendered frame agree.
    let normal_view = CameraView::capture(app.world_mut()).expect("normal camera is ready");
    assert_anchor_is_the_solve(app.world(), camera, &normal_view);
    assert_eq!(
        app.world()
            .get::<GlobalTransform>(camera)
            .unwrap()
            .translation(),
        normal_view.anchor,
        "in normal play the rendered camera stands at the anchor"
    );
    let output = |app: &App, rig: Entity| **app.world().get::<PointRotationOutput>(rig).unwrap();
    assert_eq!(
        (normal_view.steer, normal_view.free_look, normal_view.turret),
        (
            output(&app, normal),
            output(&app, free),
            output(&app, turret)
        ),
        "each look is its rig's output as it is"
    );

    // FreeLook changes the solved pose.
    let free_look = Quat::from_euler(EulerRot::YXZ, 1.15, -0.4, 0.2);
    app.world_mut()
        .resource_mut::<SpaceshipCameraControlMode>()
        .clone_from(&SpaceshipCameraControlMode::FreeLook);
    app.world_mut()
        .entity_mut(normal)
        .remove::<SpaceshipRotationInputActiveMarker>();
    app.world_mut()
        .entity_mut(free)
        .insert(SpaceshipRotationInputActiveMarker);
    app.world_mut()
        .get_mut::<PointRotation>(free)
        .unwrap()
        .initial_rotation = free_look;
    for _ in 0..40 {
        app.update();
    }
    let free_view = CameraView::capture(app.world_mut()).expect("free-look camera is ready");
    assert_anchor_is_the_solve(app.world(), camera, &free_view);
    assert!(
        (free_view.anchor - normal_view.anchor).length() > 1.0,
        "FreeLook must produce a pose distinct from Normal"
    );

    // Turret uses its distinct combat distance; capture follows that solved pose.
    app.world_mut()
        .resource_mut::<SpaceshipCameraControlMode>()
        .clone_from(&SpaceshipCameraControlMode::Turret);
    app.world_mut()
        .entity_mut(free)
        .remove::<SpaceshipRotationInputActiveMarker>();
    app.world_mut()
        .entity_mut(turret)
        .insert(SpaceshipRotationInputActiveMarker);
    app.world_mut()
        .get_mut::<PointRotation>(turret)
        .unwrap()
        .initial_rotation = normal_steer;
    for _ in 0..40 {
        app.update();
    }
    let turret_view = CameraView::capture(app.world_mut()).expect("turret camera is ready");
    assert_anchor_is_the_solve(app.world(), camera, &turret_view);
    assert!(
        (turret_view.anchor - normal_view.anchor).length() > 1.0,
        "Turret must use its distinct combat distance"
    );

    // Return to Normal and shake the actual rendered Transform. The private
    // solved pose remains the unshaken capture source.
    app.world_mut()
        .resource_mut::<SpaceshipCameraControlMode>()
        .clone_from(&SpaceshipCameraControlMode::Normal);
    app.world_mut()
        .entity_mut(turret)
        .remove::<SpaceshipRotationInputActiveMarker>();
    app.world_mut()
        .entity_mut(normal)
        .insert(SpaceshipRotationInputActiveMarker);
    app.world_mut().entity_mut(camera).insert(CameraShake {
        decay: 0.0,
        max_offset: Vec3::splat(3.0),
        max_kick: Vec3::splat(0.5),
        ..default()
    });
    app.world_mut()
        .get_mut::<CameraShakeInput>(camera)
        .unwrap()
        .add_trauma = 1.0;
    let mut shaken = false;
    for _ in 0..12 {
        app.update();
        let output = app.world().get::<CameraShakeOutput>(camera).unwrap();
        let live =
            output.offset.length() > 1e-4 || output.kick.angle_between(Quat::IDENTITY) > 1e-4;
        let solved = app
            .world()
            .get::<ChaseCameraState>(camera)
            .unwrap()
            .solved
            .unwrap();
        let rendered = app.world().get::<GlobalTransform>(camera).unwrap();
        if live
            && ((rendered.translation() - solved.translation).length() > 1e-4
                || quaternion_distance(rendered.rotation(), solved.rotation) > 1e-4)
        {
            shaken = true;
            break;
        }
    }
    assert!(
        shaken,
        "live trauma must move the rendered camera off the solve"
    );
    let solved = app
        .world()
        .get::<ChaseCameraState>(camera)
        .unwrap()
        .solved
        .unwrap();
    let shake_view = CameraView::capture(app.world_mut()).expect("shaken camera is ready");
    assert_eq!(shake_view.anchor, solved.translation, "shake is not saved");

    // A later scripted writer changes what renders, not the base capture.
    app.add_systems(
        PostUpdate,
        pin_scripted_pose.in_set(CameraAuthoritySystems::Override),
    );
    app.update();
    let scripted_solved = app
        .world()
        .get::<ChaseCameraState>(camera)
        .unwrap()
        .solved
        .unwrap();
    let scripted_global = app.world().get::<GlobalTransform>(camera).unwrap();
    assert!(
        (scripted_global.translation() - scripted_solved.translation).length() > 1.0,
        "the scripted Override must replace the rendered pose"
    );
    let scripted_view = CameraView::capture(app.world_mut()).expect("overridden camera is ready");
    assert_eq!(
        scripted_view.anchor, scripted_solved.translation,
        "a scripted pose is not saved"
    );

    // Each missing prerequisite is explicitly not ready.
    app.world_mut()
        .get_mut::<ChaseCameraState>(camera)
        .unwrap()
        .solved = None;
    assert!(
        CameraView::capture(app.world_mut()).is_none(),
        "no solve means no capture"
    );
    app.update();
    app.world_mut()
        .entity_mut(normal)
        .remove::<SpaceshipCameraNormalInputMarker>();
    app.update();
    assert!(
        CameraView::capture(app.world_mut()).is_none(),
        "no Normal rig means no capture"
    );
    app.world_mut()
        .entity_mut(camera)
        .remove::<SpaceshipCameraController>();
    app.update();
    assert!(
        CameraView::capture(app.world_mut()).is_none(),
        "no controller means no capture"
    );
}

/// Saved views refuse invalid anchors, looks and zoom levels, while accepting
/// both zoom endpoints.
#[test]
fn a_saved_view_refuses_a_non_finite_or_non_unit_view_or_an_out_of_range_zoom() {
    let valid = CameraView {
        anchor: Vec3::new(1.0, 2.0, 3.0),
        steer: Quat::IDENTITY,
        free_look: Quat::IDENTITY,
        turret: Quat::IDENTITY,
        zoom: 1.0,
        burn_push: BurnPush::default(),
    };

    for position in [Vec3::splat(f32::NAN), Vec3::new(f32::INFINITY, 0.0, 0.0)] {
        let invalid = CameraView {
            anchor: position,
            ..valid
        };
        assert!(matches!(
            invalid.validate(),
            Err(CameraViewFault::NonFinitePosition(_))
        ));
    }

    for rotation in [
        Quat::from_xyzw(0.0, 0.0, 0.0, 2.0),
        Quat::from_xyzw(f32::NAN, 0.0, 0.0, 1.0),
    ] {
        for invalid_look in [
            CameraView {
                steer: rotation,
                ..valid
            },
            CameraView {
                free_look: rotation,
                ..valid
            },
            CameraView {
                turret: rotation,
                ..valid
            },
        ] {
            assert!(matches!(
                invalid_look.validate(),
                Err(CameraViewFault::NonUnitRotation(_))
            ));
        }
    }

    for zoom in [0.5, f32::NAN, CHASE_ZOOM_MAX + 0.1] {
        let invalid = CameraView { zoom, ..valid };
        assert!(matches!(
            invalid.validate(),
            Err(CameraViewFault::ZoomOutOfRange(_))
        ));
    }

    assert!(CameraView { zoom: 1.0, ..valid }.validate().is_ok());
    assert!(CameraView {
        zoom: CHASE_ZOOM_MAX,
        ..valid
    }
    .validate()
    .is_ok());
}
