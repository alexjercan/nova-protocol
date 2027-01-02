//! The pick camera: one render-to-texture camera per open Map that films the
//! picked body into the detail panel's image well.
//!
//! It is posed by the target inset's rule (`nova_hud::preview::pose`): on
//! the line from the body toward the player, pulled back by the body's
//! collider sphere, so the well shows the face the player sees. The camera
//! films when the filmed body or its pose changes, until a frame is drawn
//! with every pipeline compiled ([`CompilingPipelines`]), then stops. While
//! the world runs behind the interface ([`InterfaceTimeType::Runs`]) a body
//! that moves is filmed again; while it stops, one still is the true state.
//!
//! A pick with no live body to film reads its icon in the well instead
//! ([`picture_body`]): a body that is not `InsetZoomable` (a beacon), a
//! Sectors station out of the streamed window or a cell. A body
//! that despawns falls back on the next rebuild, so the well never shows a
//! stale picture.
//!
//! Touch this module when changing what the image well films or when.

use avian3d::prelude::{ColliderAabb, ComputedCenterOfMass, Sensor};
use bevy::{
    camera::{ImageRenderTarget, RenderTarget},
    ecs::system::SystemParam,
    prelude::*,
};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_hud::prelude::{
    inset_camera_pose, zoomable_framing_radius, InsetZoomable, INSET_CLEAR_COLOR,
};
use nova_scenario::prelude::{AsteroidLod, AsteroidLodTier, LodNearPin, PlanetLod, PlanetLodTier};
use nova_ship::prelude::*;

use super::{app::MapRuntime, MapChartMarkType, MAP_CAMERA_ORDER};

/// The pick camera's render target, in pixels: the well's 336 x 168 logical
/// px at UI scale 2, so the picture stays sharp there.
pub(crate) const MAP_PICTURE_PX: UVec2 = UVec2::new(672, 336);

/// The pick camera renders before the map camera, so the well and the view
/// both read this frame's images.
const MAP_PICTURE_ORDER: isize = MAP_CAMERA_ORDER - 1;

/// The `Name` of the pick camera, for walks.
pub const MAP_PICTURE_CAMERA: &str = "MapPictureCamera";

/// The pick camera, and the body and pose its image holds.
#[derive(Component, Default)]
pub(crate) struct MapPictureCamera {
    /// The body and pose of the last still; none while the well shows an
    /// icon, so the next pick of a body renders again.
    shot: Option<(Entity, Transform)>,
    /// How many frames the camera has filmed the shot.
    frames: u32,
}

/// The pick camera bundle, inactive until there is a body to film. It
/// renders the world's layer with the world's post-processing, so the
/// picture looks as the body does in flight.
pub(crate) fn map_picture_camera(image: Handle<Image>) -> impl Bundle {
    (
        MapPictureCamera::default(),
        LodNearPin::default(),
        Name::new(MAP_PICTURE_CAMERA),
        Camera3d::default(),
        Camera {
            order: MAP_PICTURE_ORDER,
            clear_color: ClearColorConfig::Custom(INSET_CLEAR_COLOR),
            is_active: false,
            ..default()
        },
        RenderTarget::Image(ImageRenderTarget {
            handle: image,
            scale_factor: 1.0,
        }),
        Transform::default(),
        PostProcessingCamera,
    )
}

/// The live body a pick's picture films, if any: the Local pick, or the
/// station a Sectors station mark names while it streams (`streamed`), when
/// that body is `zoomable`. `None` for a Sectors cell, a station
/// out of the window, a body that is not zoomable and one that despawned.
pub(crate) fn picture_body(
    chart_view: bool,
    selected: Option<Entity>,
    chart_selected: Option<&MapChartMarkType>,
    zoomable: impl Fn(Entity) -> bool,
    streamed: impl Fn(&GeneratedBodyId) -> Option<Entity>,
) -> Option<Entity> {
    let body = if chart_view {
        match chart_selected? {
            MapChartMarkType::Station(id) => streamed(id)?,
            MapChartMarkType::Cell(_) => return None,
        }
    } else {
        selected?
    };
    zoomable(body).then_some(body)
}

/// The bodies a picture can film: every zoomable one, and the streamed
/// stations by their generated id.
#[derive(SystemParam)]
pub(crate) struct PictureBodies<'w, 's> {
    zoomable: Query<'w, 's, (), With<InsetZoomable>>,
    stations: Query<'w, 's, (Entity, &'static GeneratedBodyId), With<StationMarker>>,
}

impl PictureBodies<'_, '_> {
    /// The body the pick in `runtime` films ([`picture_body`]).
    pub(crate) fn of(&self, runtime: &MapRuntime) -> Option<Entity> {
        picture_body(
            runtime.chart,
            runtime.selected,
            runtime.chart_selected.as_ref(),
            |body| self.zoomable.contains(body),
            |id| {
                self.stations
                    .iter()
                    .find(|(_, each)| *each == id)
                    .map(|(body, _)| body)
            },
        )
    }
}

/// Whether `body` carries a planet or asteroid mesh child that has not yet
/// settled at full `Near` detail.
fn body_lod_upgrading(
    body: Entity,
    q_children: &Query<&Children>,
    q_planet_lod: &Query<&PlanetLod>,
    q_asteroid_lod: &Query<&AsteroidLod>,
) -> bool {
    let Ok(children) = q_children.get(body) else {
        return false;
    };
    children.iter().any(|child| {
        q_planet_lod
            .get(child)
            .is_ok_and(|lod| lod.active_tier() != PlanetLodTier::Near)
            || q_asteroid_lod
                .get(child)
                .is_ok_and(|lod| lod.active_tier() != Some(AsteroidLodTier::Near))
    })
}

/// Pose the pick camera on the body the pick films and render one still
/// when that body or its pose changes; stop the camera after the still and
/// while the pick has no body to film.
#[expect(
    clippy::type_complexity,
    reason = "the body and player anchors are disjoint from the camera by filter"
)]
pub(crate) fn film_map_pick(
    runtime: Res<MapRuntime>,
    pipelines: Res<CompilingPipelines>,
    bodies: PictureBodies,
    q_anchor: Query<(&Transform, Option<&ComputedCenterOfMass>), Without<MapPictureCamera>>,
    q_player: Query<
        (&Transform, Option<&ComputedCenterOfMass>),
        (
            With<SpaceshipRootMarker>,
            With<PlayerSpaceshipMarker>,
            Without<MapPictureCamera>,
        ),
    >,
    q_children: Query<&Children>,
    q_aabb: Query<&ColliderAabb, Without<Sensor>>,
    q_planet_lod: Query<&PlanetLod>,
    q_asteroid_lod: Query<&AsteroidLod>,
    mut q_camera: Query<(
        &mut MapPictureCamera,
        &mut LodNearPin,
        &mut Camera,
        &mut Transform,
        &mut Projection,
    )>,
) {
    let Ok((mut film, mut pin, mut camera, mut transform, mut projection)) = q_camera.single_mut()
    else {
        return;
    };
    let shot = runtime
        .active
        .then(|| bodies.of(&runtime))
        .flatten()
        .and_then(|body| {
            let (at, com) = q_anchor.get(body).ok()?;
            let anchor = live_structure_anchor(at, com);
            // The own ship filmed, or no player: a fixed bearing keeps the
            // pose finite.
            let player = q_player
                .iter()
                .next()
                .map(|(at, com)| live_structure_anchor(at, com))
                .unwrap_or(anchor + Vec3::Z);
            let radius = zoomable_framing_radius(body, anchor, &q_children, &q_aabb);
            Some((
                body,
                inset_camera_pose(anchor, player, radius),
                anchor,
                radius,
            ))
        });
    let Some((body, pose, anchor, radius)) = shot else {
        pin.0 = None;
        film.shot = None;
        camera.is_active = false;
        return;
    };
    pin.0 = Some(body);
    let upgrading = body_lod_upgrading(body, &q_children, &q_planet_lod, &q_asteroid_lod);
    if film.shot == Some((body, pose)) {
        if upgrading {
            // Keep filming until the Near mesh lands so the well does not
            // freeze on a coarse Far/pool mesh.
            camera.is_active = true;
            film.frames = 0;
        } else if camera.is_active {
            film.frames += 1;
            // The still is in the image: stop.
            if pipelines.drawn_after(film.frames) {
                camera.is_active = false;
            }
        }
        return;
    }
    *transform = pose;
    // Deep enough for the whole body and what stands behind it: a world's
    // far side lies past the default far plane.
    if let Projection::Perspective(perspective) = &mut *projection {
        perspective.far = (pose.translation.distance(anchor) + 2.0 * radius)
            .max(PerspectiveProjection::default().far);
    }
    camera.is_active = true;
    film.shot = Some((body, pose));
    film.frames = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn film_map_pick_pins_body_and_waits_for_near_lod_before_stopping() {
        let mut app = App::new();
        app.init_resource::<MapRuntime>();
        app.init_resource::<CompilingPipelines>();
        app.add_systems(Update, film_map_pick);

        let cam = app
            .world_mut()
            .spawn(map_picture_camera(Handle::default()))
            .id();
        let body = app
            .world_mut()
            .spawn((InsetZoomable, Transform::from_translation(Vec3::X * 5000.0)))
            .id();
        let lod_child = app
            .world_mut()
            .spawn((ChildOf(body), AsteroidLod::default()))
            .id();

        {
            let mut runtime = app.world_mut().resource_mut::<MapRuntime>();
            runtime.active = true;
            runtime.selected = Some(body);
        }

        // While the child LOD is still not Near, the camera stays active and
        // pins the picked body instead of stopping after RENDER_LAG_FRAMES.
        for _ in 0..8 {
            app.update();
            assert_eq!(
                app.world().get::<LodNearPin>(cam),
                Some(&LodNearPin(Some(body)))
            );
            assert!(
                app.world().get::<Camera>(cam).unwrap().is_active,
                "pick camera must keep filming while Near LOD is still loading"
            );
            assert_eq!(app.world().get::<MapPictureCamera>(cam).unwrap().frames, 0);
        }

        // Once the body is no longer upgrading, the pick camera films its
        // final frames and stops.
        app.world_mut()
            .entity_mut(lod_child)
            .remove::<AsteroidLod>();
        for _ in 0..6 {
            app.update();
        }
        assert!(
            !app.world().get::<Camera>(cam).unwrap().is_active,
            "pick camera must stop once Near LOD is settled and drawn"
        );
        assert_eq!(
            app.world().get::<LodNearPin>(cam),
            Some(&LodNearPin(Some(body)))
        );

        // Closing the Map releases the pin so the distant body can step back down.
        app.world_mut().resource_mut::<MapRuntime>().active = false;
        app.update();
        assert_eq!(app.world().get::<LodNearPin>(cam), Some(&LodNearPin(None)));
    }
}
