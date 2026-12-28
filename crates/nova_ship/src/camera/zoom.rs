//! The player's chase-camera zoom: how far the wheel has dollied the chase rig
//! out from its hull-cleared framing.
//!
//! A level is a multiple of the active mode's hull-cleared rig distance, so
//! 1.0 is the ordinary framing and the closest permitted view. The wheel
//! observers add lines to [`ChaseZoom`]; [`update_camera_rig`](super::framing)
//! drains them each frame, because it is the only per-frame writer of the chase
//! offset and a level applied anywhere else would be overwritten.

use bevy::prelude::*;

/// The farthest manual zoom level: 8x the mode's hull-cleared rig distance.
/// At 8x a carrier sits whole in frame, and a skiff stays visible at its
/// centre.
pub(crate) const CHASE_ZOOM_MAX: f32 = 8.0;

/// How much one wheel line multiplies the camera distance: the fourth root of
/// 2, so four lines double the distance and twelve go from 1x to the cap.
const CHASE_ZOOM_FACTOR_PER_LINE: f32 = 1.189_207_1;

/// Session chase-camera dolly: lives for the app run. A saved world keeps
/// `manual` in its [`CameraView`](super::CameraView).
///
/// Normal and FreeLook share `manual`, so the level survives a mode switch and
/// a respawn. Turret ignores every level and keeps the authored combat rig. A
/// planned ORBIT opens on its survey framing; the first wheel line there starts
/// `orbit` from that distance, and the orbit's end drops it, so the manual
/// level comes back untouched.
#[derive(Resource, Debug, Clone, Copy, PartialEq)]
pub struct ChaseZoom {
    pub(crate) manual: f32,
    pub(crate) orbit: Option<OrbitZoom>,
    /// Wheel lines not yet applied, positive toward the ship.
    pub(crate) pending_lines: f32,
}

impl Default for ChaseZoom {
    fn default() -> Self {
        Self {
            manual: 1.0,
            orbit: None,
            pending_lines: 0.0,
        }
    }
}

/// The wheel's override of a planned ORBIT's survey framing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct OrbitZoom {
    level: f32,
    /// The farthest level for this orbit: [`CHASE_ZOOM_MAX`], or the survey
    /// level at the first wheel line when that is farther. The survey is not
    /// clamped down to the manual cap, so wheel-out stops where it started.
    ceiling: f32,
}

/// A wheel delta that is NaN or infinite. Refused so that one bad event cannot
/// poison the session level.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct NonFiniteZoomInput(f32);

/// Pure: the level after `lines` (positive = toward the ship), clamped to
/// `[1, ceiling]`.
fn chase_zoom_step(level: f32, lines: f32, ceiling: f32) -> Result<f32, NonFiniteZoomInput> {
    if !lines.is_finite() {
        return Err(NonFiniteZoomInput(lines));
    }
    // min-then-max, not clamp: `f32::clamp` panics when min > max.
    Ok((level * CHASE_ZOOM_FACTOR_PER_LINE.powf(-lines))
        .min(ceiling)
        .max(1.0))
}

impl ChaseZoom {
    /// The shared Normal/FreeLook level, for a camera that opens before any
    /// frame has run the rig.
    pub fn manual(&self) -> f32 {
        self.manual
    }

    /// Drain the pending lines into the right level and return the rig scale
    /// for this frame. `turret` keeps the authored combat rig and drops the
    /// lines. `survey` is the planned ORBIT's survey scale, `None` outside a
    /// planned orbit.
    pub(crate) fn drain_scale(&mut self, turret: bool, survey: Option<f32>) -> f32 {
        let lines = std::mem::take(&mut self.pending_lines);
        if survey.is_none() {
            self.orbit = None;
        }
        if turret {
            return 1.0;
        }
        let step = |level: f32, ceiling: f32| {
            chase_zoom_step(level, lines, ceiling).unwrap_or_else(|err| {
                error!(
                    "ChaseZoom: refusing wheel delta {}; keeping level {level}",
                    err.0
                );
                level
            })
        };
        match survey {
            None => {
                self.manual = step(self.manual, CHASE_ZOOM_MAX);
                self.manual
            }
            Some(survey) if lines == 0.0 => self.orbit.map_or(survey, |orbit| orbit.level),
            Some(survey) => {
                let orbit = self.orbit.get_or_insert(OrbitZoom {
                    level: survey,
                    ceiling: survey.max(CHASE_ZOOM_MAX),
                });
                orbit.level = step(orbit.level, orbit.ceiling);
                orbit.level
            }
        }
    }
}
