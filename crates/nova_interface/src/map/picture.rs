//! The pick camera: one render-to-texture camera per open Map that films the
//! picked body into the detail panel's image well.
//!
//! It is posed by the target inset's rule (`nova_hud::preview::pose`): on
//! the line from the body toward the player, pulled back by the body's
//! collider sphere, so the well shows the face the player sees. The sim is
//! paused while the interface shows, so one still is the true state: the
//! camera films when the filmed body or its pose changes, until a frame is
//! drawn with every pipeline compiled ([`CompilingPipelines`]), then stops.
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
    mut q_camera: Query<(
        &mut MapPictureCamera,
        &mut Camera,
        &mut Transform,
        &mut Projection,
    )>,
) {
    let Ok((mut film, mut camera, mut transform, mut projection)) = q_camera.single_mut() else {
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
        film.shot = None;
        camera.is_active = false;
        return;
    };
    if film.shot == Some((body, pose)) {
        if camera.is_active {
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
    use nova_events::prelude::SectorCoord;

    use super::*;

    fn station_id() -> GeneratedBodyId {
        GeneratedBodyId::new(SectorCoord::ORIGIN, "station", 0)
    }

    #[test]
    fn a_local_pick_films_its_body_only_while_it_is_zoomable() {
        let body = Entity::from_raw_u32(7).expect("a valid index");
        let films = |zoomable: bool| picture_body(false, Some(body), None, |_| zoomable, |_| None);
        assert_eq!(films(true), Some(body));
        // A beacon, or a body that despawned: the icon.
        assert_eq!(films(false), None);
        assert_eq!(picture_body(false, None, None, |_| true, |_| None), None);
    }

    #[test]
    fn a_sectors_station_films_only_while_it_streams() {
        let body = Entity::from_raw_u32(9).expect("a valid index");
        let mark = MapChartMarkType::Station(station_id());
        let streamed = picture_body(true, None, Some(&mark), |_| true, |_| Some(body));
        assert_eq!(streamed, Some(body));
        let far = picture_body(true, None, Some(&mark), |_| true, |_| None);
        assert_eq!(far, None, "a far station reads its icon");
    }

    #[test]
    fn a_sectors_cell_never_films() {
        let body = Entity::from_raw_u32(3).expect("a valid index");
        let mark = MapChartMarkType::Cell(SectorCoord::ORIGIN);
        assert_eq!(
            picture_body(true, Some(body), Some(&mark), |_| true, |_| Some(body)),
            None,
            "a cell reads its icon"
        );
    }
}
