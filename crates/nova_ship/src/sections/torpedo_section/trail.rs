//! A torpedo's flight trail: a faint ribbon of exhaust left in the sky behind
//! a lit drive, so a salvo's paths stay readable after the torpedoes have
//! moved on.
//!
//! The ribbon is a chain of short world-space boxes, one per sample, each
//! stretched from the last sample to the torpedo's tail. A segment is
//! unparented and has no physics body, so it stays where it was laid down,
//! outlives the torpedo, and is a visual transient to the save (a top-level
//! [`TempEntity`] with no body is never frozen) and to sector streaming
//! (despawned with the window like an impact spark). It only thins with age:
//! its length stays the ground the torpedo covered.
//!
//! The length of the trail in seconds comes from
//! [`GraphicsBudget::trail_seconds`]: none on the Low tier.

use bevy::light::NotShadowCaster;

use super::*;

/// Seconds between trail samples: each sample lays one segment.
const TRAIL_SAMPLE_SECS: f32 = 0.05;

/// A new segment's width, world units (2 m): about the torpedo's body.
const TRAIL_WIDTH: f32 = 0.2;

/// How far behind the torpedo's centre the trail starts, world units: the
/// nozzle end of a 2-unit body.
const TRAIL_TAIL_OFFSET: f32 = 1.0;

/// The trail's colour, added to what is behind it. Faint and cold: a trail
/// says where a torpedo went, and anything brighter would hide the target
/// the torpedo is going to.
const TRAIL_COLOR: LinearRgba = LinearRgba::new(0.22, 0.28, 0.38, 1.0);

/// A torpedo whose lit drive is laying a trail. Inserted on
/// [`TorpedoIgnited`], or by [`thaw_torpedo`] for a torpedo saved with its
/// drive lit. The trail stops when the motor burns out or the torpedo is shot down.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub(super) struct TorpedoTrailEmitter {
    /// The tail position the last segment ended at. `None` until the first
    /// sample after ignition.
    last: Option<Vec3>,
    /// Seconds since the last sample.
    since: f32,
}

/// One piece of a torpedo trail, in world space.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component)]
pub(super) struct TorpedoTrailSegment {
    /// The segment's length, world units. Fixed for its life.
    length: f32,
}

/// The one mesh and material every trail segment is drawn with: a unit cube,
/// scaled per segment, and one unlit additive material.
#[derive(Resource, Debug)]
pub(super) struct TorpedoTrailAssets {
    mesh: Handle<Mesh>,
    material: Handle<StandardMaterial>,
}

impl FromWorld for TorpedoTrailAssets {
    fn from_world(world: &mut World) -> Self {
        let mesh = world
            .resource_mut::<Assets<Mesh>>()
            .add(Cuboid::new(1.0, 1.0, 1.0));
        let material = world
            .resource_mut::<Assets<StandardMaterial>>()
            .add(StandardMaterial {
                base_color: Color::LinearRgba(TRAIL_COLOR),
                alpha_mode: bevy::prelude::AlphaMode::Add,
                unlit: true,
                // Fog would add its own colour to a glow.
                fog_enabled: false,
                ..default()
            });
        Self { mesh, material }
    }
}

/// A segment's width at `age` seconds of a `life`-second life: full at birth,
/// thinning linearly to nothing at the end.
pub(super) fn trail_width(age: f32, life: f32) -> f32 {
    if life <= 0.0 {
        return 0.0;
    }
    TRAIL_WIDTH * (1.0 - age / life).clamp(0.0, 1.0)
}

/// Start the trail on a torpedo whose drive just lit.
pub(super) fn on_torpedo_ignited_trail(ignited: On<TorpedoIgnited>, mut commands: Commands) {
    commands
        .entity(ignited.torpedo)
        .try_insert(TorpedoTrailEmitter::default());
}

/// Lay a segment behind every emitting torpedo each [`TRAIL_SAMPLE_SECS`].
///
/// A shot-down torpedo stops laying trail on the frame it is marked: the
/// ribbon ends where it broke up. On a budget with no trail the emitter still
/// tracks the tail, so a trail turned on mid-flight starts from where the
/// torpedo is and not from where it lit.
pub(super) fn emit_torpedo_trail(
    time: Res<Time>,
    budget: Option<Res<GraphicsBudget>>,
    assets: Res<TorpedoTrailAssets>,
    mut q_emitter: Query<
        (&Transform, &TorpedoFuel, &mut TorpedoTrailEmitter),
        (
            With<TorpedoProjectileMarker>,
            Without<TorpedoShotDownMarker>,
        ),
    >,
    mut commands: Commands,
) {
    let life = budget
        .as_deref()
        .copied()
        .unwrap_or_default()
        .trail_seconds();
    let dt = time.delta_secs();
    for (transform, fuel, mut emitter) in &mut q_emitter {
        if fuel.0 == 0.0 {
            continue;
        }
        let tail = transform.translation - transform.forward() * TRAIL_TAIL_OFFSET;
        let Some(last) = emitter.last else {
            emitter.last = Some(tail);
            emitter.since = 0.0;
            continue;
        };
        emitter.since += dt;
        if emitter.since < TRAIL_SAMPLE_SECS {
            continue;
        }
        emitter.since = 0.0;
        emitter.last = Some(tail);
        let span = tail - last;
        let length = span.length();
        if life <= 0.0 || length <= f32::EPSILON {
            continue;
        }
        commands.spawn((
            Name::new("Torpedo Trail Segment"),
            TorpedoTrailSegment { length },
            Mesh3d(assets.mesh.clone()),
            MeshMaterial3d(assets.material.clone()),
            // Long on Z: `looking_to` points -Z along the span.
            Transform::from_translation(last + span * 0.5)
                .looking_to(span / length, Vec3::Y)
                .with_scale(Vec3::new(TRAIL_WIDTH, TRAIL_WIDTH, length)),
            NotShadowCaster,
            TempEntity(life),
        ));
    }
}

/// Thin every segment by [`trail_width`] over its [`TempEntity`] life. The
/// width only: the length is the ground the torpedo covered, and shrinking it
/// would open gaps in the ribbon.
pub(super) fn fade_torpedo_trail(
    mut q_segment: Query<(&TorpedoTrailSegment, &TempEntityState, &mut Transform)>,
) {
    for (segment, state, mut transform) in &mut q_segment {
        let width = trail_width(state.elapsed_secs(), state.duration().as_secs_f32());
        transform.scale = Vec3::new(width, width, segment.length);
    }
}
