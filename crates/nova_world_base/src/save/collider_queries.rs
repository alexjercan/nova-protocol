//! The child collider poses and tree leaves read before the first resumed physics step.

use std::collections::{HashMap, HashSet};

use avian3d::{
    collider_tree::{ColliderTreeProxyKey, ColliderTrees},
    collision::collider::collider_transform::ColliderTransform,
    prelude::{
        Collider, ColliderDisabled, ColliderOf, Position, RigidBody, RigidBodyColliders, Rotation,
    },
};
use bevy::{
    prelude::*,
    tasks::{ComputeTaskPool, TaskPool},
};
use nova_events::prelude::{EntityId, SectorCoord};
use nova_gameplay::prelude::{
    collider_path, walk_collider_path, PriorColliderQueries, PriorColliderQuery,
    PriorColliderScale, SavedPathStep, SavedTargetRef,
};
use nova_ship::prelude::{cargo_intake_of_trigger, cargo_intake_trigger_of};
use nova_world::prelude::{FrozenSectors, SectorRoot, SectorSnapshotError};
use serde::{Deserialize, Serialize};

use super::{
    contacts::{LiveBodies, SavedContactSiteType},
    controls::saved_target,
};

/// The query state of live bodies, separate from cells materialized for the first time on Load.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedColliderQueries {
    // The frozen ledger mixes live and off-window cells. A newly materialized
    // cell has no prior query poses, so it must not count as a missing row.
    pub(super) live_sectors: Vec<SectorCoord>,
    /// Prior query data of the enabled child colliders in scope, those of one
    /// body in the order they attached to it. avian wakes and rests a body's
    /// contacts and sums its mass in that order, so a Load puts it back.
    pub rows: Vec<SavedColliderQuery>,
}

/// The exact prior query state of one enabled child collider.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedColliderQuery {
    pub(super) key: ColliderKey,
    pub(super) state: PriorColliderQuery,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ColliderKey {
    pub(super) body: SavedTargetRef,
    pub(super) path: Vec<SavedPathStep>,
    pub(super) site: SavedContactSiteType,
}

/// The rows one task of a freeze reads.
const ROWS_PER_TASK: usize = 512;

/// Every enabled child collider with its body and its tree leaf.
fn query_children(world: &mut World) -> Vec<(Entity, Entity, ColliderTreeProxyKey)> {
    world
        .query_filtered::<(Entity, &ColliderOf, &ColliderTreeProxyKey), (
            With<Collider>,
            Without<RigidBody>,
            Without<ColliderDisabled>,
        )>()
        .iter(world)
        .map(|(entity, of, key)| (entity, of.body, *key))
        .collect()
}

pub(super) fn freeze_collider_queries(
    world: &mut World,
    transients: &HashMap<Entity, usize>,
) -> Result<SavedColliderQueries, SectorSnapshotError> {
    let mut live_sectors: Vec<_> = world
        .query::<&SectorRoot>()
        .iter(world)
        .map(|root| root.0)
        .collect();
    live_sectors.sort_unstable();
    let mut children = query_children(world);
    let attached: HashMap<Entity, usize> = world
        .query::<&RigidBodyColliders>()
        .iter(world)
        .flat_map(|colliders| colliders.into_iter().enumerate())
        .map(|(order, collider)| (collider, order))
        .collect();
    children.sort_by_key(|(collider, ..)| attached.get(collider).copied());
    let world: &World = world;
    let row =
        |&(entity, parent, proxy): &(Entity, Entity, ColliderTreeProxyKey)| -> Result<SavedColliderQuery, SectorSnapshotError> {
            let invalid = |reason: &str| SectorSnapshotError::InvalidSavedState {
                reason: format!("prior query collider {entity:?} of {parent:?}: {reason}"),
            };
            if proxy == ColliderTreeProxyKey::PLACEHOLDER {
                return Err(invalid("has no attached query proxy"));
            }
            let (site, child) = cargo_intake_of_trigger(world, entity)
                .map_or((SavedContactSiteType::Collider, entity), |intake| {
                    (SavedContactSiteType::IntakeTrigger, intake)
                });
            let path = collider_path(world, parent, child)
                .ok_or_else(|| invalid("has no path from its body"))?;
            if !walk_collider_path(world, parent, &path).is_ok_and(|found| found == child) {
                return Err(invalid("its saved child path is ambiguous"));
            }
            let body = saved_target(
                world,
                transients,
                "the body of a prior query collider",
                parent,
            )?;
            let position = world
                .get::<Position>(entity)
                .ok_or_else(|| invalid("has no position"))?
                .0;
            let rotation = world
                .get::<Rotation>(entity)
                .ok_or_else(|| invalid("has no rotation"))?
                .0;
            let shape = world.get::<Collider>(entity).unwrap();
            let placed = world
                .get::<ColliderTransform>(entity)
                .ok_or_else(|| invalid("has no local placement"))?;
            let effective = shape.scale();
            let scale = if effective.to_array().map(f32::to_bits)
                == placed.scale.to_array().map(f32::to_bits)
            {
                PriorColliderScale::Placed
            } else {
                PriorColliderScale::Exact(effective)
            };
            let trees = world.resource::<ColliderTrees>();
            if !trees
                .get_proxy(proxy)
                .is_some_and(|leaf| leaf.collider == entity)
            {
                return Err(invalid("its query proxy names a different collider"));
            }
            let envelope = trees
                .tree_for_type(proxy.tree_type())
                .get_proxy_aabb(proxy.id())
                .ok_or_else(|| invalid("has no query-tree leaf"))?;
            Ok(SavedColliderQuery {
                key: ColliderKey { body, path, site },
                state: PriorColliderQuery {
                    position,
                    rotation,
                    scale,
                    proxy_min: Vec3::from_array(envelope.min.to_array()),
                    proxy_max: Vec3::from_array(envelope.max.to_array()),
                },
            })
        };
    // A window holds many thousand colliders, and a row only reads the world.
    // The scope answers in spawn order, so the rows keep the attach order.
    let batches = ComputeTaskPool::get_or_init(TaskPool::default).scope(|scope| {
        let row = &row;
        for batch in children.chunks(ROWS_PER_TASK) {
            scope.spawn(async move { batch.iter().map(row).collect::<Result<Vec<_>, _>>() });
        }
    });
    let mut rows = Vec::with_capacity(children.len());
    for batch in batches {
        rows.extend(batch?);
    }
    Ok(SavedColliderQueries { live_sectors, rows })
}

pub(super) fn validate_collider_queries(
    saved: &SavedColliderQueries,
    sectors: &FrozenSectors,
    target: &dyn Fn(&str, &SavedTargetRef) -> Result<(), String>,
) -> Result<(), String> {
    let mut live = HashSet::new();
    for &coord in &saved.live_sectors {
        if !live.insert(coord) || !sectors.get(coord).is_some_and(|cell| cell.is_visited()) {
            return Err(format!(
                "prior query collider checkpoint names a duplicate or unsaved live sector {coord}"
            ));
        }
    }
    let mut keys = HashSet::new();
    for SavedColliderQuery { key, state } in &saved.rows {
        target("the body of a prior query collider", &key.body)?;
        let body = match &key.body {
            SavedTargetRef::Body(id) => (0, id.0 .0.as_str(), 0),
            SavedTargetRef::Parked { station, index } => (1, station.0 .0.as_str(), *index as u64),
            SavedTargetRef::Canister(id) => (2, "", id.0),
            SavedTargetRef::Transient(index) => (3, "", *index as u64),
        };
        let path: Vec<_> = key
            .path
            .iter()
            .map(|step| match step {
                SavedPathStep::Id(id) => (true, Some(id.0.as_str()), 0),
                SavedPathStep::Nth { name, index } => (false, name.as_deref(), *index),
            })
            .collect();
        let reason = if !keys.insert((body, path, key.site)) {
            "duplicate key"
        } else if key.path.is_empty()
            || key
                .path
                .iter()
                .any(|step| matches!(step, SavedPathStep::Id(id) if id.0.is_empty()))
        {
            "invalid child path"
        } else if !state.position.is_finite()
            || !state.rotation.is_finite()
            || (state.rotation.length_squared() - 1.0).abs() > 0.0001
        {
            "invalid pose"
        } else if matches!(state.scale, PriorColliderScale::Exact(scale) if !scale.is_finite() || !scale.abs().cmpgt(Vec3::ZERO).all())
        {
            "invalid exact scale"
        } else if !state.proxy_min.is_finite()
            || !state.proxy_max.is_finite()
            || !state.proxy_min.cmple(state.proxy_max).all()
            || !(state.proxy_max - state.proxy_min).is_finite()
            || !(state.proxy_max + state.proxy_min).is_finite()
        {
            "invalid proxy bounds"
        } else {
            continue;
        };
        return Err(format!("prior query collider {key:?}: {reason}"));
    }
    Ok(())
}

fn sector_of(world: &World, mut body: Entity) -> Option<SectorCoord> {
    loop {
        if let Some(root) = world.get::<SectorRoot>(body) {
            return Some(root.0);
        }
        body = world.get::<ChildOf>(body)?.parent();
    }
}

pub(super) fn resolve_collider_queries(
    world: &mut World,
    saved: SavedColliderQueries,
    spawned: &[Entity],
) -> Result<PriorColliderQueries, String> {
    let live_bodies = LiveBodies::read(world);
    let live_sectors: HashSet<_> = saved.live_sectors.into_iter().collect();
    let mut expected = query_children(world)
        .into_iter()
        .filter(|&(_, body, _)| {
            sector_of(world, body).is_none_or(|coord| live_sectors.contains(&coord))
        })
        .map(|(entity, body, proxy)| (entity, (body, proxy)))
        .collect::<HashMap<_, _>>();
    let mut resolved = Vec::with_capacity(saved.rows.len());
    let trees = world.get_resource::<ColliderTrees>();
    for SavedColliderQuery { key, state } in saved.rows {
        let fault = |why: &str| format!("prior query collider {key:?}: {why}");
        let body = live_bodies
            .body(world, &key.body, spawned)
            .map_err(|why| fault(&why))?;
        let child = walk_collider_path(world, body, &key.path)
            .map_err(|why| fault(&format!("cannot resolve child: {why:?}")))?;
        let entity = match key.site {
            SavedContactSiteType::Collider if cargo_intake_of_trigger(world, child).is_none() => {
                child
            }
            SavedContactSiteType::Collider => {
                return Err(fault("names an intake trigger as an ordinary collider"))
            }
            SavedContactSiteType::IntakeTrigger => cargo_intake_trigger_of(world, child)
                .ok_or_else(|| fault("its intake has no trigger"))?,
        };
        let Some((parent, proxy)) = expected.remove(&entity) else {
            return Err(fault(
                "not an enabled child collider, or more than one row names it",
            ));
        };
        if parent != body
            || proxy == ColliderTreeProxyKey::PLACEHOLDER
            || !trees
                .and_then(|trees| trees.get_proxy(proxy))
                .is_some_and(|leaf| leaf.collider == entity)
            || world.get::<Position>(entity).is_none()
            || world.get::<Rotation>(entity).is_none()
        {
            return Err(fault("wrong rigid body or no attached query proxy"));
        }
        let scaled = match state.scale {
            PriorColliderScale::Placed => None,
            PriorColliderScale::Exact(scale) => {
                let mut shape = world.get::<Collider>(entity).unwrap().clone();
                shape.set_scale(scale, 10);
                if shape.scale().to_array().map(f32::to_bits) != scale.to_array().map(f32::to_bits)
                {
                    return Err(fault("cannot rebuild the effective query scale"));
                }
                Some(shape)
            }
        };
        resolved.push((entity, state, scaled));
    }
    if let Some((&child, &(body, _))) = expected.iter().next() {
        let id = world.get::<EntityId>(body);
        let path = collider_path(world, body, child);
        return Err(format!(
            "prior query collider {child:?} at {path:?} of {body:?} {id:?} has no saved row ({} missing)",
            expected.len()
        ));
    }
    Ok(PriorColliderQueries(resolved))
}
