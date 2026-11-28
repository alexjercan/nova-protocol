//! Each DOCK approach's held field forecast, as a save keeps it.
//!
//! The autopilot steps a DOCK approach's forecast of the field again only
//! every second, and it leads the next forecast with the station spin it
//! measures from this one ([`DockForecast`]). A Load that started with none
//! would step a new forecast on its first tick, from the field one tick past
//! the save, and the approach would plan its leg and pick its corridor
//! against other paths than the saved world. The record keeps each forecast
//! whole, with its age, and names its station and every path body by its
//! durable key ([`SavedTargetRef`]). The Load puts it back on the frame the
//! window, its transients and the ships' legs are back.

use std::collections::HashMap;

use bevy::prelude::*;
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::{SavedTargetRef, SpaceshipRootMarker};
use nova_ship::prelude::{DockForecast, DockForecasts};
use nova_world::prelude::SectorSnapshotError;
use serde::{Deserialize, Serialize};

use super::{
    controls::{resolve_target, saved_target, Faults, LiveRef},
    transients::{live_by_id, Resolve},
};

/// One ship's held DOCK forecast, by the ship's id.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedDockForecast {
    /// The ship that flies the approach.
    pub ship: EntityId,
    /// The forecast, its station and path bodies by durable key.
    pub forecast: DockForecast<SavedTargetRef>,
}

/// # Errors
///
/// A forecast of a ship the save does not keep, two forecasts of one ship
/// and an age no session wrote.
pub(crate) fn validate_dock_forecasts(
    forecasts: &[SavedDockForecast],
    ship: &dyn Fn(&str) -> bool,
) -> Result<(), String> {
    let mut seen = std::collections::BTreeSet::new();
    for saved in forecasts {
        let id = saved.ship.0.as_str();
        if !ship(id) {
            return Err(format!("the dock forecast of '{id}' names no saved ship"));
        }
        if !seen.insert(id) {
            return Err(format!("the ship '{id}' has two saved dock forecasts"));
        }
        if !saved.forecast.is_finite() {
            return Err(format!(
                "the dock forecast of '{id}' has a reading no session wrote"
            ));
        }
    }
    Ok(())
}

/// Every held DOCK forecast, in ship id order.
///
/// # Errors
///
/// [`SectorSnapshotError::NoDurableId`] for a ship or a body with no
/// durable key, and [`saved_target`]'s for a station or a path body a Load
/// could not find again.
pub(crate) fn freeze_dock_forecasts(
    world: &World,
    transients: &HashMap<Entity, usize>,
) -> Result<Vec<SavedDockForecast>, SectorSnapshotError> {
    let mut saved = Vec::new();
    for (ship, forecast) in world.resource::<DockForecasts>().iter() {
        let id = world.get::<EntityId>(ship).cloned().ok_or_else(|| {
            SectorSnapshotError::NoDurableId {
                label: format!("the ship of a dock forecast: {ship}"),
            }
        })?;
        let what = format!("the dock forecast of '{}'", id.0);
        let forecast = forecast
            .clone()
            .try_map(|body| saved_target(world, transients, &what, body))?;
        saved.push(SavedDockForecast { ship: id, forecast });
    }
    saved.sort_by(|a, b| a.ship.0.cmp(&b.ship.0));
    Ok(saved)
}

/// The saved forecasts of a Load resolved against the live window.
///
/// # Errors
///
/// [`Resolve::Wait`] while a ship, station or path body is not in the
/// window yet; [`Resolve::Refuse`] for an ambiguous key.
pub(crate) fn resolve_dock_forecasts(
    world: &mut World,
    forecasts: &[SavedDockForecast],
) -> Result<Vec<(Entity, DockForecast<LiveRef>)>, Resolve> {
    let mut faults = Faults::default();
    let mut resolved = Vec::new();
    for saved in forecasts {
        let ship = faults.by_id(
            "a docking ship",
            &saved.ship,
            live_by_id::<With<SpaceshipRootMarker>>(world, &saved.ship),
        );
        let what = format!("the dock forecast of '{}'", saved.ship.0);
        let forecast = saved
            .forecast
            .clone()
            .try_map(|body| resolve_target(world, &mut faults, &what, &body).ok_or(()));
        if let (Some(ship), Ok(forecast)) = (ship, forecast) {
            resolved.push((ship, forecast));
        }
    }
    faults.into_result().map(|()| resolved)
}

/// Hold each resolved forecast again, with `spawned` the transients this
/// frame spawned in save order.
pub(crate) fn apply_dock_forecasts(
    world: &mut World,
    forecasts: Vec<(Entity, DockForecast<LiveRef>)>,
    spawned: &[Entity],
) {
    let mut held = world.resource_mut::<DockForecasts>();
    for (ship, forecast) in forecasts {
        let forecast = forecast
            .try_map(|body| Ok::<_, std::convert::Infallible>(body.entity(spawned)))
            .unwrap_or_else(|never| match never {});
        held.insert(ship, forecast);
    }
}
