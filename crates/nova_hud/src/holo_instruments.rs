//! World-space holo instruments: the expansion of the language the ORBIT ring
//! piloted - thin unlit NAV_CYAN geometry the flight computer "projects" into
//! space.
//!
//! - **Trajectory ribbon**: the part of the leg's [`FlightPrediction`] the
//!   ship has not flown yet, as thin cylinder segments from the point the
//!   path follows on the rendered hull (its centre of mass, or its docked
//!   pair's) to the point the leg ends at. It is only ever the
//!   predicted path: with no prediction there is no ribbon.

use std::time::Duration;

use bevy::{light::NotShadowCaster, prelude::*};
use nova_gameplay::markers::prelude::*;
use nova_ship::flight::prelude::*;

use super::NAV_CYAN;

/// `HoloInstrumentsPlugin` and the trajectory-ribbon component.
pub mod prelude {
    pub use super::{HoloInstrumentsPlugin, TrajectoryRibbonSegment};
}

/// Ribbon segment tube radius, world units.
const RIBBON_RADIUS: f32 = 0.06;

/// Most segments the ribbon draws. A leg predicted to its arrival has eight
/// points a second; the ribbon keeps its sharpest bends and drops the rest,
/// so the entity count stays bounded.
const RIBBON_SEGMENTS: usize = 60;

/// One segment of the trajectory ribbon. Public for tests and future
/// consumers.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TrajectoryRibbonSegment {
    /// The ship whose leg this segment renders.
    pub ship: Entity,
    /// Segment index along the path (0 = from the ship).
    pub index: usize,
}

/// Shared meshes and materials for the trajectory ribbon and ORBIT instruments.
#[derive(Resource, Default)]
pub(crate) struct HoloAssets {
    /// Unit cylinder (radius RIBBON_RADIUS, height 1) for ribbon segments.
    segment_mesh: Option<Handle<Mesh>>,
    material: Option<Handle<StandardMaterial>>,
}

impl HoloAssets {
    pub(crate) fn segment_mesh(&mut self, meshes: &mut Assets<Mesh>) -> Handle<Mesh> {
        self.segment_mesh
            .get_or_insert_with(|| meshes.add(Cylinder::new(RIBBON_RADIUS, 1.0)))
            .clone()
    }

    pub(crate) fn material(
        &mut self,
        materials: &mut Assets<StandardMaterial>,
    ) -> Handle<StandardMaterial> {
        self.material
            .get_or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: NAV_CYAN,
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    fog_enabled: false,
                    ..default()
                })
            })
            .clone()
    }
}

/// Draws the world-space trajectory ribbon for the predicted flight path.
#[derive(Default)]
pub struct HoloInstrumentsPlugin;

impl Plugin for HoloInstrumentsPlugin {
    fn build(&self, app: &mut App) {
        trace!("HoloInstrumentsPlugin: build");

        app.init_resource::<HoloAssets>();

        app.register_type::<TrajectoryRibbonSegment>();

        app.add_systems(Update, sync_trajectory_ribbon.in_set(super::NovaHudSystems));
    }
}

/// The Y-up unit cylinder stretched onto a world segment. Shared with the
/// radius spoke in maneuver_instruments.
pub(crate) fn segment_transform(from: Vec3, to: Vec3) -> Transform {
    let axis = to - from;
    let length = axis.length().max(f32::EPSILON);
    Transform {
        translation: (from + to) * 0.5,
        rotation: Quat::from_rotation_arc(Vec3::Y, axis / length),
        scale: Vec3::new(1.0, length, 1.0),
    }
}

/// Whether point `index` of `prediction` is still ahead of the ship at the
/// `Time<Fixed>` elapsed time `now`. Point `i` is the state `i` sample
/// intervals after the seed, except the last point, which is the state at
/// [`FlightPrediction::final_point_time`]; a point the ship has reached is
/// behind it.
fn is_ahead(prediction: &FlightPrediction, now: Duration, index: usize) -> bool {
    let flown = prediction.seed_age(now).as_secs_f32();
    let point_time = if index + 1 == prediction.points.len() {
        prediction.final_point_time
    } else {
        index as f32 * prediction.sample_interval
    };
    point_time > flown
}

/// Own the ribbon: one thin segment per span of the path from the rendered
/// ship through the prediction points still ahead of it, decimated to at most
/// [`RIBBON_SEGMENTS`] pooled segments. The ribbon is the predicted path and
/// nothing else: a ship with no prediction, or with every point flown, has no
/// ribbon. Updated every frame (the ship end moves every tick).
fn sync_trajectory_ribbon(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut assets: ResMut<HoloAssets>,
    time: Res<Time<Fixed>>,
    // The ribbon's ship end must meet the RENDERED hull: the eased root
    // Transform, not raw avian Position, lifted to the point every prediction
    // point is, the prediction's flown point. Rotation and translation only:
    // avian ignores render scale.
    q_ship: Query<
        (Entity, &Transform, &FlightPrediction),
        (
            With<PlayerSpaceshipMarker>,
            Without<TrajectoryRibbonSegment>,
        ),
    >,
    mut q_segment: Query<(Entity, &TrajectoryRibbonSegment, &mut Transform)>,
) {
    let now = time.elapsed();
    let path = q_ship
        .iter()
        .next()
        .and_then(|(ship, transform, prediction)| {
            let ahead = prediction
                .points
                .iter()
                .enumerate()
                .filter(|&(index, _)| is_ahead(prediction, now, index))
                .map(|(_, point)| *point);
            let points = decimate_path(
                &std::iter::once(
                    transform.rotation * prediction.flown_point + transform.translation,
                )
                .chain(ahead)
                .collect::<Vec<_>>(),
                RIBBON_SEGMENTS + 1,
            );
            (points.len() > 1).then_some((ship, points))
        });

    let Some((ship, points)) = path else {
        for (entity, ..) in &q_segment {
            commands.entity(entity).despawn();
        }
        return;
    };

    let wanted = points.len() - 1;
    let mut present = vec![false; wanted];
    for (entity, segment, mut transform) in &mut q_segment {
        if segment.ship != ship || segment.index >= wanted {
            commands.entity(entity).despawn();
            continue;
        }
        present[segment.index] = true;
        *transform = segment_transform(points[segment.index], points[segment.index + 1]);
    }
    for (index, _) in present
        .iter()
        .enumerate()
        .filter(|(_, in_place)| !**in_place)
    {
        commands.spawn((
            Name::new("TrajectoryRibbonSegment"),
            crate::HudTier::Instrument,
            TrajectoryRibbonSegment { ship, index },
            Mesh3d(assets.segment_mesh(&mut meshes)),
            NotShadowCaster,
            MeshMaterial3d(assets.material(&mut materials)),
            segment_transform(points[index], points[index + 1]),
            // Inherited, as the HUD's visibility pass writes on a shown
            // root: a root spawned `Visible` would read so until the next
            // pause change.
            Visibility::Inherited,
        ));
    }
}
