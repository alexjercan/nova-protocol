//! World-space holo instruments: the expansion of the language the ORBIT ring
//! piloted - thin unlit NAV_CYAN geometry the flight computer "projects" into
//! space.
//!
//! - **Trajectory ribbon**: the part of the leg's [`FlightPrediction`] the
//!   ship has not flown yet, as thin cylinder segments from the point the
//!   path follows on the rendered hull (its centre of mass, or its docked
//!   pair's) to the point the leg ends at. It is only ever the
//!   predicted path: with no prediction there is no ribbon.
//! - **Flip gate**: a ring at the predicted flip point, perpendicular to the
//!   predicted path, sized to fly through, until the leg first brakes.

use std::time::Duration;

use bevy::{light::NotShadowCaster, prelude::*};
use nova_events::units::prelude::*;
use nova_gameplay::markers::prelude::*;
use nova_ship::{flight::prelude::*, prelude::HullEnvelopeRadius};

use super::NAV_CYAN;

/// `HoloInstrumentsPlugin` with the flip-gate and trajectory-ribbon components.
pub mod prelude {
    pub use super::{FlipGateMarker, HoloInstrumentsPlugin, TrajectoryRibbonSegment};
}

/// Ribbon segment tube radius, world units.
const RIBBON_RADIUS: f32 = 0.06;

/// Most segments the ribbon draws. A leg predicted to its arrival has eight
/// points a second; the ribbon keeps its sharpest bends and drops the rest,
/// so the entity count stays bounded.
const RIBBON_SEGMENTS: usize = 60;

/// How far outside the hull's own physical envelope the flip gate's mouth
/// stands.
///
/// The gate is a promise the ship can fly through it, and a flip SWEEPS the
/// hull: the ship turns end for end about its centre of mass, so the volume it
/// needs is the containment sphere, not its cross-section. The ring was a fixed
/// 40 m, which the shipped salvage skiff does not fit through and the carrier
/// swallows whole. The same visual clearance the rest of the presentation layer
/// keeps outside a hull.
const GATE_CLEARANCE: Meters = Meters(5.0);

/// Flip gate tube thickness, world units. An INDICATOR size, not a hull size:
/// the ring reads as a drawn line at every hull scale, so it is authored here
/// and the mesh is rebuilt rather than scaled when the mouth changes.
const GATE_MINOR_RADIUS: f32 = 0.12;

/// One segment of the trajectory ribbon. Public for tests and future
/// consumers.
#[derive(Component, Debug, Clone, Reflect)]
pub struct TrajectoryRibbonSegment {
    /// The ship whose leg this segment renders.
    pub ship: Entity,
    /// Segment index along the path (0 = from the ship).
    pub index: usize,
}

/// The flip gate of an engaged leg.
#[derive(Component, Debug, Clone, Reflect)]
pub struct FlipGateMarker {
    /// The ship whose flip this gate marks.
    pub ship: Entity,
}

/// Shared meshes/materials for every holo element (the ribbon, the gate,
/// and the orbit ring in maneuver_instruments), created lazily
/// so the systems stay plain `Assets<_>` consumers and run headless in
/// tests. A Resource, not a per-system Local: one material per style keeps
/// the family batchable.
#[derive(Resource, Default)]
pub(crate) struct HoloAssets {
    /// Unit cylinder (radius RIBBON_RADIUS, height 1) for ribbon segments.
    segment_mesh: Option<Handle<Mesh>>,
    /// The flip gate's torus, with the mouth radius it was built at. Rebuilt
    /// rather than scaled: a scaled torus thickens its tube with its mouth, and
    /// the tube is an indicator width.
    gate_mesh: Option<(f32, Handle<Mesh>)>,
    material: Option<Handle<StandardMaterial>>,
}

impl HoloAssets {
    pub(crate) fn segment_mesh(&mut self, meshes: &mut Assets<Mesh>) -> Handle<Mesh> {
        self.segment_mesh
            .get_or_insert_with(|| meshes.add(Cylinder::new(RIBBON_RADIUS, 1.0)))
            .clone()
    }

    /// The gate torus with a `major` mouth radius, rebuilt when the hull it is
    /// sized for changes. One hull flies a leg at a time, so one cached mesh is
    /// the whole working set; a hull shedding sections rebuilds it as rarely as
    /// its envelope actually moves.
    fn gate_mesh(&mut self, meshes: &mut Assets<Mesh>, major: f32) -> Handle<Mesh> {
        if let Some((built, handle)) = &self.gate_mesh {
            if *built == major {
                return handle.clone();
            }
        }
        let handle = meshes.add(Torus::new(
            major - GATE_MINOR_RADIUS,
            major + GATE_MINOR_RADIUS,
        ));
        self.gate_mesh = Some((major, handle.clone()));
        handle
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
                    ..default()
                })
            })
            .clone()
    }
}

/// Draws the world-space holo instruments: the trajectory ribbon along the
/// predicted leg and the flip gate ring at its predicted flip point.
/// Inits `HoloAssets`, registers [`TrajectoryRibbonSegment`]/[`FlipGateMarker`],
/// and runs `sync_trajectory_ribbon` and `sync_flip_gate` in Update within
/// [`super::NovaHudSystems`].
#[derive(Default)]
pub struct HoloInstrumentsPlugin;

impl Plugin for HoloInstrumentsPlugin {
    fn build(&self, app: &mut App) {
        trace!("HoloInstrumentsPlugin: build");

        app.init_resource::<HoloAssets>();

        app.register_type::<TrajectoryRibbonSegment>()
            .register_type::<FlipGateMarker>();

        app.add_systems(
            Update,
            (sync_trajectory_ribbon, sync_flip_gate).in_set(super::NovaHudSystems),
        );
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

/// Own the flip gate: a fly-through ring at the prediction's flip point,
/// facing along the predicted path there. Gone once the ship reaches that
/// point, when the prediction does not brake, and when the ship has no
/// prediction. Gone for the rest of the order once
/// [`Autopilot::flip_marker_consumed`] is set, so a replan that puts a flip
/// ahead again after the brake does not bring the ring back.
fn sync_flip_gate(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut assets: ResMut<HoloAssets>,
    time: Res<Time<Fixed>>,
    q_ship: Query<
        (
            Entity,
            &Autopilot,
            &FlightPrediction,
            Option<&HullEnvelopeRadius>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
    mut q_gate: Query<(Entity, &FlipGateMarker, &mut Transform, &mut Mesh3d)>,
) {
    let flip = q_ship
        .iter()
        .next()
        .filter(|(_, autopilot, ..)| !autopilot.flip_marker_consumed)
        .and_then(|(ship, _, prediction, envelope)| {
            let index = prediction
                .flip_index
                .filter(|&index| is_ahead(prediction, time.elapsed(), index))?;
            // The path's direction at the flip point: the chord between its
            // neighbours, one-sided at either end of the prediction.
            let points = &prediction.points;
            let along = (points[(index + 1).min(points.len() - 1)]
                - points[index.saturating_sub(1)])
            .try_normalize()?;
            // A hull that has not been measured yet gets no gate. The ring is a
            // fly-through promise, and one drawn at a guessed mouth is a
            // promise about a hull nothing has looked at.
            let envelope = envelope?;
            Some((
                ship,
                points[index],
                along,
                **envelope + GATE_CLEARANCE.to_engine(),
            ))
        });

    let Some((ship, flip, along, major)) = flip else {
        for (entity, _, _, _) in &q_gate {
            commands.entity(entity).despawn();
        }
        return;
    };

    // The torus lies in the XZ plane (normal Y); face it down the path so
    // the ship flies through it.
    let rotation = Quat::from_rotation_arc(Vec3::Y, along);
    let mesh = assets.gate_mesh(&mut meshes, major);
    let mut found = false;
    for (entity, gate, mut transform, mut gate_mesh) in &mut q_gate {
        if gate.ship != ship {
            commands.entity(entity).despawn();
            continue;
        }
        found = true;
        if transform.translation != flip || transform.rotation != rotation {
            transform.translation = flip;
            transform.rotation = rotation;
        }
        // A hull that lost the section holding its envelope re-sizes its gate
        // mid-leg; without this the live ring keeps the old mouth forever.
        if gate_mesh.0 != mesh {
            gate_mesh.0 = mesh.clone();
        }
    }
    if !found {
        commands.spawn((
            Name::new("FlipGateHolo"),
            crate::HudTier::Instrument,
            FlipGateMarker { ship },
            Mesh3d(mesh),
            NotShadowCaster,
            MeshMaterial3d(assets.material(&mut materials)),
            Transform::from_translation(flip).with_rotation(rotation),
            // As a ribbon segment.
            Visibility::Inherited,
        ));
    }
}
