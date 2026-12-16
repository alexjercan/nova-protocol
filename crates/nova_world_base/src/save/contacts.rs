//! avian's contact state, as a save keeps it.
//!
//! A contact pair's id, its first collider, its manifolds and the impulses
//! that warm-start its next solve live in avian's contact graph, not on any
//! component ([`ContactSnapshot`]). A Load that started with none would
//! find every pair again in its first step, in another order and from cold
//! impulses, and the bodies touching across the save would part from the
//! world that never exited in the last bits. The record keeps the snapshot
//! whole and names each collider by its body's durable key
//! ([`SavedTargetRef`]) and the path from that body down to it. The Load
//! puts it back before its first physics step, when every collider the
//! window, its transients and its intakes hold is live.

use std::collections::HashMap;

use avian3d::prelude::{ColliderOf, PhysicsSchedule, RigidBody};
use bevy::prelude::*;
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::{
    collider_path, snapshot_contacts, walk_collider_path, CargoCanisterRuntimeId, CarriedContacts,
    ContactCarrySystems, ContactSnapshot, SavedBodyRef, SavedPathStep, SavedTargetRef,
};
use nova_ship::prelude::{cargo_intake_of_trigger, cargo_intake_trigger_of, ParkedHulls};
use nova_world::prelude::SectorSnapshotError;
use serde::{Deserialize, Serialize};

use super::controls::saved_target;

/// avian's contact state at the save, each collider named for a Load.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedContacts {
    /// The bodies the colliders hang off.
    pub bodies: Vec<SavedTargetRef>,
    /// The colliders the snapshot names, by index.
    pub colliders: Vec<SavedContactCollider>,
    /// The contact state, each collider by its index in `colliders`.
    pub contacts: ContactSnapshot<usize>,
}

/// One collider of [`SavedContacts`].
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedContactCollider {
    /// The body, by its index in [`SavedContacts::bodies`].
    pub body: usize,
    /// The path from the body down to the collider, or to the intake of an
    /// intake trigger; empty for the body itself.
    pub path: Vec<SavedPathStep>,
    /// What the path names.
    pub site: SavedContactSiteType,
}

/// What a [`SavedContactCollider`] path names.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SavedContactSiteType {
    /// The collider itself.
    Collider,
    /// A cargo intake, whose trigger is the collider. A trigger has no id of
    /// its own and hangs off no ship.
    IntakeTrigger,
}

/// # Errors
///
/// A snapshot avian could not have written, a collider of no saved body, a
/// snapshot collider the record does not name, and a body `target` refuses.
pub(crate) fn validate_contacts(
    saved: &SavedContacts,
    target: &dyn Fn(&str, &SavedTargetRef) -> Result<(), String>,
) -> Result<(), String> {
    saved.contacts.validate()?;
    for body in &saved.bodies {
        target("the body of a saved contact", body)?;
    }
    if let Some(collider) = saved
        .colliders
        .iter()
        .find(|collider| collider.body >= saved.bodies.len())
    {
        return Err(format!(
            "a saved contact collider names body {}, past the {} saved",
            collider.body,
            saved.bodies.len()
        ));
    }
    if let Some(index) = saved
        .contacts
        .colliders()
        .find(|&&index| index >= saved.colliders.len())
    {
        return Err(format!(
            "the saved contacts name collider {index}, past the {} saved",
            saved.colliders.len()
        ));
    }
    Ok(())
}

/// The body a collider hangs off: its [`ColliderOf`] body, or for an
/// intake, the nearest of it and its ancestors with a [`RigidBody`].
fn body_of(world: &World, entity: Entity) -> Option<Entity> {
    if let Some(of) = world.get::<ColliderOf>(entity) {
        return Some(of.body);
    }
    let mut at = entity;
    while world.get::<RigidBody>(at).is_none() {
        at = world.get::<ChildOf>(at)?.parent();
    }
    Some(at)
}

/// avian's contact state now, each collider named for a Load.
///
/// # Errors
///
/// [`SectorSnapshotError::NoDurableId`] for a collider that hangs off no
/// body or under none, and [`saved_target`]'s for a body a Load could not
/// find again.
pub(crate) fn freeze_contacts(
    world: &World,
    transients: &HashMap<Entity, usize>,
) -> Result<SavedContacts, SectorSnapshotError> {
    let mut bodies: Vec<SavedTargetRef> = Vec::new();
    let mut body_index: HashMap<Entity, usize> = HashMap::new();
    let mut colliders: Vec<SavedContactCollider> = Vec::new();
    let mut collider_index: HashMap<Entity, usize> = HashMap::new();
    let no_id = |collider: Entity, why: &str| SectorSnapshotError::NoDurableId {
        label: format!(
            "the contact collider '{}', which {why}",
            world
                .get::<Name>(collider)
                .map_or_else(|| collider.to_string(), ToString::to_string)
        ),
    };
    let contacts = snapshot_contacts(world).try_map(|collider| {
        if let Some(&index) = collider_index.get(&collider) {
            return Ok(index);
        }
        let (site, entity) = match cargo_intake_of_trigger(world, collider) {
            Some(intake) => (SavedContactSiteType::IntakeTrigger, intake),
            None => (SavedContactSiteType::Collider, collider),
        };
        let body = body_of(world, entity).ok_or_else(|| no_id(collider, "hangs off no body"))?;
        let path = collider_path(world, body, entity)
            .ok_or_else(|| no_id(collider, "is not under its body"))?;
        let body = match body_index.get(&body) {
            Some(&index) => index,
            None => {
                let what = format!("the body of the contact collider {collider}");
                bodies.push(saved_target(world, transients, &what, body)?);
                body_index.insert(body, bodies.len() - 1);
                bodies.len() - 1
            }
        };
        colliders.push(SavedContactCollider { body, path, site });
        collider_index.insert(collider, colliders.len() - 1);
        Ok(colliders.len() - 1)
    })?;
    Ok(SavedContacts {
        bodies,
        colliders,
        contacts,
    })
}

/// The saved contacts of a Load and the transients its restore spawned in
/// save order, until the first physics step puts them back.
#[derive(Resource, Debug)]
pub(crate) struct ResumedContacts {
    saved: SavedContacts,
    spawned: Vec<Entity>,
}

/// Hold `saved` for the Load's first physics step.
pub(crate) fn apply_contacts(world: &mut World, saved: SavedContacts, spawned: &[Entity]) {
    world.insert_resource(ResumedContacts {
        saved,
        spawned: spawned.to_vec(),
    });
}

/// Put the Load's saved contacts back in its first physics step, before
/// avian reads them.
pub(crate) fn plugin(app: &mut App) {
    app.add_systems(
        PhysicsSchedule,
        // Ordered before the restore, which runs before the step; see
        // `ContactCarrySystems` for the one avian system it shares no order
        // with.
        resume_contacts
            .run_if(resource_exists::<ResumedContacts>)
            .before(ContactCarrySystems)
            .ambiguous_with_all(),
    );
}

/// Name every saved collider live and hand the contacts to the restore.
///
/// The Load is past its last wait here: every body resolved when its
/// transients did, and every collider is spawned. A collider that names no
/// live entity is a save the Load cannot meet, and fails loudly.
fn resume_contacts(world: &mut World) {
    let Some(ResumedContacts { saved, spawned }) = world.remove_resource::<ResumedContacts>()
    else {
        return;
    };
    match resolve_contacts(world, saved, &spawned) {
        Ok(contacts) => world.insert_resource(CarriedContacts(contacts)),
        Err(reason) => error!("resume_contacts: the saved contacts are not back: {reason}"),
    }
}

/// The live bodies by id, and the live canisters by runtime id, read once.
pub(super) struct LiveBodies {
    by_id: HashMap<String, Vec<Entity>>,
    canisters: HashMap<CargoCanisterRuntimeId, Vec<Entity>>,
}

impl LiveBodies {
    pub(super) fn read(world: &mut World) -> Self {
        let mut by_id: HashMap<String, Vec<Entity>> = HashMap::new();
        for (entity, id) in world
            .query_filtered::<(Entity, &EntityId), With<RigidBody>>()
            .iter(world)
        {
            by_id.entry(id.0.clone()).or_default().push(entity);
        }
        let mut canisters: HashMap<CargoCanisterRuntimeId, Vec<Entity>> = HashMap::new();
        for (entity, &id) in world
            .query::<(Entity, &CargoCanisterRuntimeId)>()
            .iter(world)
        {
            canisters.entry(id).or_default().push(entity);
        }
        Self { by_id, canisters }
    }

    fn one(found: Option<&Vec<Entity>>, what: impl Fn() -> String) -> Result<Entity, String> {
        match found.map(Vec::as_slice) {
            Some([entity]) => Ok(*entity),
            None | Some([]) => Err(format!("{} is not live", what())),
            Some(many) => Err(format!("{} live bodies are {}", many.len(), what())),
        }
    }

    pub(super) fn body(
        &self,
        world: &World,
        saved: &SavedTargetRef,
        spawned: &[Entity],
    ) -> Result<Entity, String> {
        match saved {
            SavedTargetRef::Body(SavedBodyRef(id)) => {
                Self::one(self.by_id.get(&id.0), || format!("the body '{}'", id.0))
            }
            SavedTargetRef::Canister(id) => {
                Self::one(self.canisters.get(id), || format!("the canister {}", id.0))
            }
            SavedTargetRef::Transient(index) => spawned
                .get(*index)
                .copied()
                .ok_or_else(|| format!("the transient {index} did not spawn")),
            SavedTargetRef::Parked {
                station: SavedBodyRef(id),
                index,
            } => {
                let station =
                    Self::one(self.by_id.get(&id.0), || format!("the station '{}'", id.0))?;
                world
                    .get::<ParkedHulls>(station)
                    .and_then(|hulls| hulls.iter().nth(*index))
                    .ok_or_else(|| format!("hull {index} parked at '{}' is not parked", id.0))
            }
        }
    }
}

fn resolve_contacts(
    world: &mut World,
    saved: SavedContacts,
    spawned: &[Entity],
) -> Result<ContactSnapshot<Entity>, String> {
    let live = LiveBodies::read(world);
    let bodies = saved
        .bodies
        .iter()
        .map(|body| live.body(world, body, spawned))
        .collect::<Result<Vec<_>, _>>()?;
    let colliders = saved
        .colliders
        .iter()
        .map(|collider| {
            let body = bodies[collider.body];
            let entity = walk_collider_path(world, body, &collider.path)
                .map_err(|fault| format!("collider {:?} under {body}: {fault:?}", collider.path))?;
            match collider.site {
                SavedContactSiteType::Collider => Ok(entity),
                SavedContactSiteType::IntakeTrigger => cargo_intake_trigger_of(world, entity)
                    .ok_or_else(|| format!("the intake {entity} has no trigger")),
            }
        })
        .collect::<Result<Vec<_>, String>>()?;
    saved
        .contacts
        .try_map(|index| Ok::<_, String>(colliders[index]))
}
