use avian3d::prelude::LinearVelocity;
use bevy::{camera::Projection, prelude::*};
use nova_events::prelude::MetersPerSecond;
use nova_gameplay::prelude::{PlayerSpaceshipMarker, SpaceshipRootMarker};

use super::{chase::ChaseCamera, wasd::WASDCamera};

const START_SPEED_MPS: f32 = 25.0;
const FULL_SPEED_MPS: f32 = 300.0;
const EASE_SECONDS: f32 = 0.25;
pub(super) const MAX_SPEED_FOV: f32 = 6.0_f32.to_radians();

/// Keep the base lens while a scripted shot owns the camera.
#[derive(Component, Default)]
pub struct ChaseSpeedFovSuppressed;

/// The chase lens's current widening and the original projection it restores.
#[derive(Component, Default)]
pub(super) struct ChaseSpeedFov {
    pub(super) extra: f32,
    base: Option<f32>,
}

fn speed_fov_target(speed: MetersPerSecond) -> f32 {
    let t = ((speed.0 - START_SPEED_MPS) / (FULL_SPEED_MPS - START_SPEED_MPS)).clamp(0.0, 1.0);
    MAX_SPEED_FOV * t * t * (3.0 - 2.0 * t)
}

pub(super) fn update_chase_speed_fov(
    time: Res<Time>,
    player: Query<&LinearVelocity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    mut cameras: Query<(
        &mut ChaseSpeedFov,
        &mut Projection,
        Has<ChaseCamera>,
        Has<WASDCamera>,
        Has<ChaseSpeedFovSuppressed>,
    )>,
) {
    let velocity = player.single().ok();
    let alpha = -(-time.delta_secs() / EASE_SECONDS).exp_m1();
    for (mut lens, mut projection, chase, wasd, suppressed) in &mut cameras {
        let Projection::Perspective(perspective) = projection.bypass_change_detection() else {
            *lens = ChaseSpeedFov::default();
            continue;
        };
        let active = chase && !wasd && !suppressed;
        if active {
            let speed = MetersPerSecond::from_engine(velocity.map_or(0.0, |v| v.length()));
            let target = speed_fov_target(speed);
            lens.extra = (lens.extra + (target - lens.extra) * alpha).clamp(0.0, MAX_SPEED_FOV);
            if target == 0.0 && lens.extra < 0.00005 {
                lens.extra = 0.0;
            }
        } else {
            lens.extra = 0.0;
        }
        let fov = if lens.extra > 0.0 {
            let base = *lens.base.get_or_insert(perspective.fov);
            base + lens.extra
        } else if let Some(base) = lens.base.take() {
            base
        } else {
            continue;
        };
        if perspective.fov != fov {
            perspective.fov = fov;
            projection.set_changed();
        }
    }
}

pub(super) fn restore_chase_speed_fov(
    remove: On<Remove<ChaseSpeedFov>>,
    lenses: Query<&ChaseSpeedFov>,
    mut projections: Query<&mut Projection>,
) {
    let Ok(lens) = lenses.get(remove.entity) else {
        return;
    };
    if let (Some(base), Ok(mut projection)) = (lens.base, projections.get_mut(remove.entity)) {
        if let Projection::Perspective(perspective) = projection.as_mut() {
            perspective.fov = base;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{f32::consts::FRAC_PI_3, time::Duration};

    use bevy::camera::PerspectiveProjection;

    use super::*;
    use crate::camera::prelude::{SpaceshipCameraController, WASDCameraInput, WASDCameraPlugin};

    fn spend_frame(app: &mut App) {
        app.world_mut()
            .resource_mut::<Time>()
            .advance_by(Duration::from_secs_f32(1.0 / 60.0));
        app.world_mut().run_schedule(PostUpdate);
    }

    fn field_of_view(app: &App, camera: Entity) -> f32 {
        let Some(Projection::Perspective(lens)) = app.world().get::<Projection>(camera) else {
            panic!("test camera must have a perspective lens");
        };
        lens.fov
    }

    fn camera_app() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.init_resource::<Time>();
        app.add_plugins(WASDCameraPlugin);
        app.add_observer(restore_chase_speed_fov);
        app.add_systems(PostUpdate, update_chase_speed_fov);
        let player = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                LinearVelocity::ZERO,
            ))
            .id();
        let camera = app
            .world_mut()
            .spawn((
                SpaceshipCameraController,
                Projection::Perspective(PerspectiveProjection {
                    fov: FRAC_PI_3,
                    ..default()
                }),
            ))
            .id();
        (app, player, camera)
    }

    #[test]
    fn chase_fov_stays_at_base_at_rest_and_eases_with_speed() {
        let (mut app, player, camera) = camera_app();
        spend_frame(&mut app);
        assert_eq!(field_of_view(&app, camera), FRAC_PI_3);
        assert_eq!(speed_fov_target(MetersPerSecond(20.0)), 0.0);
        assert_eq!(speed_fov_target(MetersPerSecond(600.0)), MAX_SPEED_FOV);

        app.world_mut()
            .entity_mut(player)
            .insert(LinearVelocity(Vec3::new(30.0, 0.0, 0.0)));
        spend_frame(&mut app);
        let first = field_of_view(&app, camera);
        assert!(first > FRAC_PI_3 && first < FRAC_PI_3 + MAX_SPEED_FOV);
        for _ in 0..180 {
            spend_frame(&mut app);
        }
        let fast = field_of_view(&app, camera);
        assert!((fast - (FRAC_PI_3 + MAX_SPEED_FOV)).abs() < 0.00001);

        app.world_mut()
            .entity_mut(player)
            .insert(LinearVelocity::ZERO);
        spend_frame(&mut app);
        assert!(field_of_view(&app, camera) < fast);
        assert!(field_of_view(&app, camera) > FRAC_PI_3);
        for _ in 0..180 {
            spend_frame(&mut app);
        }
        assert_eq!(field_of_view(&app, camera), FRAC_PI_3);
    }

    #[test]
    fn scripted_and_free_fly_cameras_use_the_original_lens() {
        let (mut app, player, camera) = camera_app();
        app.world_mut()
            .entity_mut(player)
            .insert(LinearVelocity(Vec3::new(30.0, 0.0, 0.0)));
        spend_frame(&mut app);
        assert!(field_of_view(&app, camera) > FRAC_PI_3);

        app.world_mut()
            .entity_mut(camera)
            .insert(ChaseSpeedFovSuppressed);
        spend_frame(&mut app);
        assert_eq!(field_of_view(&app, camera), FRAC_PI_3);
        app.world_mut()
            .entity_mut(camera)
            .remove::<ChaseSpeedFovSuppressed>();
        spend_frame(&mut app);
        assert!(field_of_view(&app, camera) > FRAC_PI_3);

        app.world_mut()
            .entity_mut(camera)
            .insert(WASDCamera::default());
        app.world_mut()
            .get_mut::<WASDCameraInput>(camera)
            .unwrap()
            .wasd = Vec2::Y;
        let start = app.world().get::<Transform>(camera).unwrap().translation;
        for _ in 0..120 {
            spend_frame(&mut app);
            assert_eq!(field_of_view(&app, camera), FRAC_PI_3);
        }
        let end = app.world().get::<Transform>(camera).unwrap().translation;
        assert!(end.distance(start) > 1.0);
        app.world_mut().entity_mut(camera).remove::<WASDCamera>();
        spend_frame(&mut app);
        assert!(field_of_view(&app, camera) > FRAC_PI_3);

        app.world_mut().entity_mut(camera).remove::<ChaseSpeedFov>();
        assert_eq!(field_of_view(&app, camera), FRAC_PI_3);
    }
}
