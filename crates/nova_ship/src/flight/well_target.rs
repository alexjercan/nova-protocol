//! Which gravity well an orbit circles, and the one resolver the scripted
//! ORBIT order and the AI's passive orbit routine both read the live world
//! through.
//!
//! One resolver because the two callers must agree on what a target means:
//! an authored id that reached a streamed planetoid in one of them and not the
//! other would make the same RON line orbit different bodies depending on who
//! flies the ship.
//!
//! Engine units: well positions are avian `Position` and radii are world
//! units. The scripted order runs in `FixedUpdate` and passes the root's
//! avian `Position`: there a `Transform` is the eased render pose, and a
//! moving ship read off it can rank a different well at an engage or resume
//! boundary. The passive AI runs in `Update` and passes the root's
//! `Transform` translation, the pose it steers from; an orderable root is
//! top-level, so that is world space. A docked driver passes its pair's
//! `DockedAssembly` centre of mass in both callers, and a docked root with no
//! assembly ranks nothing. Both callers pass the root's own [`DominantWell`]:
//! the gravity system measures dominance per root, not per docked pair.

use avian3d::prelude::*;
use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::*;
use nova_gameplay::prelude::*;

use super::{orbit_radius_band, BodyRadius, FlightSettings};

/// Which gravity well an orbit order or an AI orbit routine circles.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum WellTargetType {
    /// The scenario id of one well the scenario spawned by name.
    ///
    /// Resolves only against wells carrying [`ScenarioAddressableMarker`], so
    /// a body a generator named - a streamed sector's planetoid - never
    /// answers to an id an author wrote. Two addressable wells with the id are
    /// refused rather than picked between.
    Authored(String),
    /// The loaded well whose gravity owns the ship when the orbit engages,
    /// else the loaded well whose surface is nearest the ship; either only
    /// among wells with a stable band ORBIT can plan.
    ///
    /// The ship's [`DominantWell`] wins when it has such a band: a ship
    /// nearer a small world's surface but inside a big neighbour's stronger
    /// pull circles the big one. With no dominant well, or one ORBIT cannot
    /// plan a band around, the nearest surface wins. Any loaded well
    /// qualifies, streamed or authored. Ties on surface distance fall to the
    /// lower [`EntityId`]; a tie on both is refused.
    ///
    /// The pick does not make the ring safe: the band ORBIT plans around the
    /// picked well can still cross a neighbour's sphere of influence or body.
    ///
    /// Ranked again at EVERY engage, not once per target: an ORBIT order
    /// resumed after an interruption and an AI routine back from a fight each
    /// take the well nearest the ship at that moment, which can be another
    /// well than the one before. An engaged ring is never re-ranked.
    NearestToShip,
}

impl std::fmt::Display for WellTargetType {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WellTargetType::Authored(id) => write!(f, "authored well '{id}'"),
            WellTargetType::NearestToShip => write!(f, "nearest orbitable well"),
        }
    }
}

/// Why a [`WellTargetType`] resolved to no well.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum WellTargetFault {
    /// No loaded well answers the target. A normal state while a well has not
    /// spawned or streamed in yet.
    Missing(WellTargetType),
    /// More than one loaded well answers the target equally. An authoring
    /// fault: picking one would depend on spawn order.
    Ambiguous {
        /// The target that matched more than once.
        target: WellTargetType,
        /// How many wells matched it.
        count: usize,
    },
}

impl std::fmt::Display for WellTargetFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            WellTargetFault::Missing(target) => {
                write!(f, "{target} matches no loaded gravity well")
            }
            WellTargetFault::Ambiguous { target, count } => {
                write!(f, "{target} matches {count} loaded gravity wells equally")
            }
        }
    }
}

/// Every loaded gravity well a [`WellTargetType`] can resolve against.
///
/// Ship roots are never wells, the same rule the ORBIT autopilot's own well
/// lookup states: it would read a ship target as "well gone" and disengage.
#[derive(SystemParam)]
pub(crate) struct LiveWells<'w, 's> {
    wells: Query<
        'w,
        's,
        (
            Entity,
            &'static EntityId,
            &'static Position,
            &'static GravityWell,
            Option<&'static BodyRadius>,
            Has<ScenarioAddressableMarker>,
        ),
        Without<SpaceshipRootMarker>,
    >,
    gravity: Res<'w, GravitySettings>,
    flight: Res<'w, FlightSettings>,
}

impl LiveWells<'_, '_> {
    /// The one well `target` names in the live world for a ship at
    /// `ship_position` whose gravity is owned by `dominant`, the ship's
    /// [`DominantWell`].
    pub(crate) fn resolve(
        &self,
        target: &WellTargetType,
        ship_position: Vec3,
        dominant: Option<Entity>,
    ) -> Result<Entity, WellTargetFault> {
        match target {
            WellTargetType::Authored(wanted) => {
                let mut matches = self
                    .wells
                    .iter()
                    .filter(|(_, id, _, _, _, addressable)| *addressable && id.0 == *wanted)
                    .map(|(entity, ..)| entity);
                match (matches.next(), matches.count()) {
                    (None, _) => Err(WellTargetFault::Missing(target.clone())),
                    (Some(entity), 0) => Ok(entity),
                    (Some(_), rest) => Err(WellTargetFault::Ambiguous {
                        target: target.clone(),
                        count: rest + 1,
                    }),
                }
            }
            WellTargetType::NearestToShip => {
                let mut ranked: Vec<(f32, &str, Entity)> = self
                    .wells
                    .iter()
                    .filter_map(|(entity, id, position, well, body, _)| {
                        // The same geometric radius the ORBIT plan clears: a
                        // generated rock's mesh reaches past its nominal
                        // designation radius.
                        let radius = well.body_radius.max(body.map_or(0.0, |body| **body));
                        let banded = GravityWell {
                            body_radius: radius,
                            ..well.clone()
                        };
                        orbit_radius_band(&banded, &self.gravity, &self.flight)?;
                        // A non-finite distance is a well avian has not placed
                        // yet (its `Position` placeholder is `Vec3::MAX`) or a
                        // broken one. Neither ranks, and either would slip
                        // past the tie check below.
                        let surface = ship_position.distance(position.0) - radius;
                        surface
                            .is_finite()
                            .then_some((surface, id.0.as_str(), entity))
                    })
                    .collect();
                if let Some(dominant) =
                    dominant.filter(|dominant| ranked.iter().any(|(.., entity)| entity == dominant))
                {
                    return Ok(dominant);
                }
                ranked.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(b.1)));
                let Some(&(surface, id, entity)) = ranked.first() else {
                    return Err(WellTargetFault::Missing(target.clone()));
                };
                let tied = ranked
                    .iter()
                    .take_while(|(other_surface, other_id, _)| {
                        *other_surface == surface && *other_id == id
                    })
                    .count();
                if tied > 1 {
                    return Err(WellTargetFault::Ambiguous {
                        target: target.clone(),
                        count: tied,
                    });
                }
                Ok(entity)
            }
        }
    }
}
