//! Directional sound: how a world voice reaches the listener's two ears.
//!
//! bevy's spatial audio hands the mixing to rodio, which pans by comparing the
//! emitter's distance to each ear and folds its own `1/d^2` loudness law into
//! the same number. That law is not the category's distance fade, so the
//! emitter is NOT parked at the source. It is parked on a sphere of FIXED radius
//! [`SPATIAL_EMITTER_RADIUS`] around the listener, in the true bearing
//! direction: rodio's distance term is then the same for every cue at every
//! range, its output is a pure left/right split, and [`pan_compensation`]
//! divides even that split's own loudness back out. Every dB of falloff is
//! ours.
//!
//! The ears stand still. The one bevy `SpatialListener` is an engine entity
//! ([`sound_ears`]) fixed at the world origin, facing `-Z`, and every emitter
//! is parked on its bearing around THAT, at [`emitter_point`]. The camera
//! enters only through the bearing, which the engine resolves in the same
//! pass that parks the emitter, so rodio pans from exactly the geometry the
//! engine published in [`VoiceMix`](super::VoiceMix). Ears on the camera
//! could not: bevy reads their pose after transform propagation and the
//! engine parks emitters before it, so every frame the camera moved, the
//! ears had left the sphere the emitters sat on. A fast camera swing then
//! stepped each voice's per-ear gain by several dB a frame, heard as
//! crackle.
//!
//! The radius is not free. rodio's "difference" term is inverted - it gives the
//! FAR ear the larger factor - so the correct side only wins because the
//! `1/d^2` term is steeper, which it stops being once the emitter is far enough
//! out that the two ear distances are nearly equal. Keeping the radius close to
//! the ear gap is what makes the pan land on the right side at all; see
//! `a_source_on_the_left_is_louder_in_the_left_ear`.
//!
//! Engine units throughout: the ear gap, the emitter sphere and every range
//! quoted below are world units, one of which is 10 m. They are rig geometry
//! measured against bevy transforms, not anything a creator authors.

use bevy::prelude::*;

/// Distance between the listener's two ears, in world units, on the listener's
/// local X axis. Paired with [`SPATIAL_EMITTER_RADIUS`]: the two together are
/// the pan law, and neither is meaningful alone.
pub const SPATIAL_EAR_GAP: f32 = 2.0;

/// Radius of the sphere every exterior emitter is parked on, in world units.
///
/// Held at `1.25 x` the ear gap. Larger and rodio's inverted difference term
/// starts to win, panning cues to the wrong side; smaller and the near ear
/// crosses the `1/d^2` clamp at distance 1, which flattens the pan to nothing.
pub const SPATIAL_EMITTER_RADIUS: f32 = 2.5;

/// The engine's ears: the one `SpatialListener` in the app, spawned once by
/// [`NovaSoundPlugin`](super::NovaSoundPlugin) at the world origin. Nothing
/// moves it; see the module doc for why it is not the camera.
pub fn sound_ears() -> impl Bundle {
    (
        Name::new("Sound Ears"),
        SpatialListener::new(SPATIAL_EAR_GAP),
        Transform::IDENTITY,
    )
}

/// The unit direction from the listener to `source`, in LISTENER-LOCAL space
/// (`+X` right, `+Y` up, `-Z` forward). A source sitting exactly on the
/// listener reads as dead ahead.
pub fn local_bearing(listener: &GlobalTransform, source: Vec3) -> Vec3 {
    listener
        .affine()
        .inverse()
        .transform_point3(source)
        .normalize_or(Vec3::NEG_Z)
}

/// The world point to park the emitter at for a source on `bearing`: fixed
/// radius, true direction, around the [`sound_ears`] at the origin.
pub fn emitter_point(bearing: Vec3) -> Vec3 {
    bearing * SPATIAL_EMITTER_RADIUS
}

/// The `(left, right)` gains rodio applies to an emitter parked by
/// [`emitter_point`] on `bearing`.
///
/// A mirror of `rodio::source::Spatial::set_positions`, kept here so
/// [`pan_compensation`] can divide the bearing-dependent part of them back out
/// and so the pan law is something a test can read rather than something only
/// the speakers know.
pub fn pan_gains(bearing: Vec3) -> (f32, f32) {
    let emitter = bearing * SPATIAL_EMITTER_RADIUS;
    let half_gap = SPATIAL_EAR_GAP / 2.0;
    let left_distance = (Vec3::X * -half_gap).distance(emitter);
    let right_distance = (Vec3::X * half_gap).distance(emitter);

    let lean = (left_distance - right_distance) / SPATIAL_EAR_GAP;
    let left_lean = ((lean + 1.0) / 4.0 + 0.5).min(1.0);
    let right_lean = ((-lean + 1.0) / 4.0 + 0.5).min(1.0);

    (
        left_lean * (1.0 / left_distance.powi(2)).min(1.0),
        right_lean * (1.0 / right_distance.powi(2)).min(1.0),
    )
}

/// The sink-volume factor that cancels the bearing-dependent LOUDNESS of
/// [`pan_gains`] while leaving its left/right RATIO - the pan itself - intact.
///
/// The two ears end up at RMS 1, which is exactly where a non-spatial voice
/// sits, so placing a cue in the world changes where it sits in the stereo
/// field and nothing else.
pub fn pan_compensation(bearing: Vec3) -> f32 {
    let (left, right) = pan_gains(bearing);
    let power = ((left * left + right * right) / 2.0).sqrt();
    if power > f32::EPSILON {
        1.0 / power
    } else {
        1.0
    }
}
