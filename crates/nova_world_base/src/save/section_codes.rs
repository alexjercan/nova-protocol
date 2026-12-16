//! Checkpoint held Hull pane codes without making them part of sector thaw.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use nova_gameplay::prelude::{SavedBodyRef, SavedTargetRef, SpaceshipRootMarker};
use nova_scenario::prelude::{resolve_ship_design, FrozenShip, GameShipDesigns, SectionId};
use nova_ship::prelude::{GameSections, ShipDesignSections, ShipSectionCodes};
use nova_world::prelude::{FrozenBodyType, SectorSnapshotError};
use serde::{Deserialize, Serialize};

use super::{
    controls::{saved_target, Faults},
    transients::{live_by_id, Resolve},
    WorldSaveState,
};

/// The exact codes held on one design-backed root at the checkpoint.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedHullSectionCodes {
    /// The saved ship or station's durable id, independent of control.
    pub hull: SavedBodyRef,
    /// Design-local ids and positive indices, including lost sections.
    pub sections: Vec<(SectionId, u32)>,
}

pub(super) fn freeze_section_codes(
    world: &mut World,
) -> Result<Vec<SavedHullSectionCodes>, SectorSnapshotError> {
    let mut query = world.query::<(Entity, &ShipSectionCodes, Option<&ShipDesignSections>)>();
    let mut rows = Vec::new();
    for (entity, map, design) in query.iter(world) {
        let label = format!("held section codes on {entity}");
        let target = saved_target(world, &Default::default(), &label, entity)?;
        let SavedTargetRef::Body(hull) = target else {
            return Err(SectorSnapshotError::NoDurableId { label });
        };
        let sections = design
            .ok_or_else(|| "the hull has no design".to_string())
            .and_then(|design| map.checkpoint(design))
            .map_err(|why| SectorSnapshotError::InvalidSavedState {
                reason: format!("held section codes for '{}': {why}", hull.0 .0),
            })?;
        rows.push(SavedHullSectionCodes { hull, sections });
    }
    rows.sort_by(|a, b| a.hull.0 .0.cmp(&b.hull.0 .0));
    Ok(rows)
}

/// Check against the same effective design a thaw uses, not the live or
/// surviving children. Global saved id validation runs first.
pub(super) fn check_section_codes(
    state: &WorldSaveState,
    designs: &GameShipDesigns,
    sections: &GameSections,
) -> Result<(), String> {
    if state.hull_section_codes.is_empty() {
        return Ok(());
    }
    let mut hulls: BTreeMap<String, &FrozenShip> = state
        .player
        .controlled_ship()
        .map(|(id, ship)| (id.to_string(), ship))
        .into_iter()
        .chain(
            state
                .player
                .fleet
                .iter()
                .map(|escort| (escort.id.0.clone(), &escort.ship)),
        )
        .collect();
    for (_, sector) in state.sectors.iter() {
        for body in sector.each_body() {
            match (body.id(), body.body()) {
                (Some(id), FrozenBodyType::Ship(ship)) => {
                    hulls.insert(id.to_string(), ship);
                }
                (Some(id), FrozenBodyType::Station(station, _)) => {
                    hulls.insert(id.to_string(), station.ship());
                    for parked in station.parked() {
                        hulls.insert(parked.id().to_string(), parked.ship());
                    }
                }
                _ => {}
            }
        }
    }
    let mut seen = BTreeSet::new();
    for row in &state.hull_section_codes {
        let id = row.hull.0 .0.as_str();
        let fail = |why| format!("held section codes for '{id}': {why}");
        if !seen.insert(id) {
            return Err(fail("repeated hull row".to_string()));
        }
        let ship = hulls
            .get(id)
            .ok_or_else(|| fail("not a saved ship or station".to_string()))?;
        let (design, errors) = resolve_ship_design(ship.design(), designs, sections);
        if !errors.is_empty() {
            return Err(fail(format!("cannot resolve the hull design: {errors:?}")));
        }
        ShipSectionCodes::from_checkpoint(
            design
                .sections
                .iter()
                .map(|section| (section.id.as_str(), section.config.kind.class())),
            &row.sections,
        )
        .map_err(fail)?;
    }
    Ok(())
}

pub(super) fn resolve_section_codes(
    world: &mut World,
    rows: &[SavedHullSectionCodes],
) -> Result<Vec<(Entity, ShipSectionCodes)>, Resolve> {
    let mut faults = Faults::default();
    let mut maps = Vec::with_capacity(rows.len());
    for row in rows {
        let SavedBodyRef(id) = &row.hull;
        let what = format!("held section codes for '{}'", id.0);
        let Some(hull) = faults.by_id(
            &what,
            id,
            live_by_id::<With<SpaceshipRootMarker>>(world, id),
        ) else {
            continue;
        };
        let Some(design) = world.get::<ShipDesignSections>(hull) else {
            faults.wait(format!("{what}: its design is not spawned yet"));
            continue;
        };
        match ShipSectionCodes::from_checkpoint(
            design
                .0
                .iter()
                .map(|section| (section.id.as_str(), section.config.kind.class())),
            &row.sections,
        ) {
            Ok(codes) => maps.push((hull, codes)),
            Err(why) => faults.refuse(format!("{what}: {why}")),
        }
    }
    faults.into_result()?;
    Ok(maps)
}
