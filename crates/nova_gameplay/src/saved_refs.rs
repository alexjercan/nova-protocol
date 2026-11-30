//! Durable references a saved transient keeps to live bodies.
//!
//! A live transient points at other bodies by [`Entity`], which a save
//! cannot keep. A record keeps the body's [`EntityId`] instead, and a Load
//! resolves it against the bodies its window spawned. Ship and rock ids are
//! unique across a live window; section ids are unique only within a ship, so
//! a section reference pairs the two.
//!
//! The owner of `nova_world_base::save` resolves these references and refuses
//! a Load whose reference has no live match.

use bevy::prelude::*;
use nova_events::prelude::EntityId;

use crate::{inventory::CargoCanisterRuntimeId, lifetime::UnsettledBody};

/// The saved-reference records and the freeze fault.
pub mod prelude {
    pub use super::{
        collider_path, walk_collider_path, SavedBodyRef, SavedColliderRef, SavedOwner,
        SavedPathFault, SavedPathStep, SavedSectionRef, SavedTargetRef, TransientFreezeFault,
    };
}

/// The ship that fired a saved projectile.
///
/// `Gone` is not an absent owner. A projectile with no `ProjectileOwner` is
/// authorless, and its first collider consumes it. A projectile whose owner
/// died keeps a handle to a despawned entity: arming reads the launcher as
/// gone, the owner filter matches nothing, and the party comes from the
/// copied allegiance. `Gone` thaws to that same state.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SavedOwner {
    /// The live ship with this id.
    Ship(EntityId),
    /// The owner died before the save.
    Gone,
}

impl SavedOwner {
    /// The saved form of the owner handle `owner`.
    ///
    /// # Errors
    ///
    /// [`TransientFreezeFault::NoDurableId`] when `owner` is alive but has no
    /// [`EntityId`], so no Load could find it again.
    pub fn of(world: &World, owner: Entity) -> Result<Self, TransientFreezeFault> {
        let Ok(body) = world.get_entity(owner) else {
            return Ok(Self::Gone);
        };
        match body.get::<EntityId>() {
            Some(id) => Ok(Self::Ship(id.clone())),
            None => Err(TransientFreezeFault::NoDurableId {
                label: body.get::<Name>().map_or_else(
                    || format!("owner {owner}"),
                    |name| format!("owner '{name}'"),
                ),
            }),
        }
    }
}

/// A live body a saved transient points at, by its window-unique id.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SavedBodyRef(pub EntityId);

/// A live section a saved transient points at: its ship's id and its
/// ship-local section id.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SavedSectionRef {
    /// The id of the ship that holds the section.
    pub ship: EntityId,
    /// The section's id within that ship.
    pub section: EntityId,
}

/// A live body a saved torpedo tracks, by the key the save already has for
/// its kind.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SavedTargetRef {
    /// A ship, rock or severed wreck, by its window-unique id.
    Body(SavedBodyRef),
    /// A cargo canister, by its runtime id.
    Canister(CargoCanisterRuntimeId),
    /// Another saved transient (a torpedo, rock chunk, detached piece or
    /// shed fixture), by its index in the same save's transient list.
    Transient(usize),
    /// A hull parked at a station, which has no id: the station's id and
    /// the hull's place in its park order, which the station's record keeps.
    Parked {
        /// The station the hull is parked at.
        station: SavedBodyRef,
        /// The hull's index in the station's park order.
        index: usize,
    },
}

/// A live collider a saved transient points at: the body it hangs off, and
/// the path from that body down to it.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SavedColliderRef {
    /// The body the collider hangs off, by the key the save has for its kind.
    pub body: SavedTargetRef,
    /// The steps from the body down to the collider; empty when the body is
    /// its own collider.
    pub path: Vec<SavedPathStep>,
}

/// One step of a [`SavedColliderRef`] path: a child of the entity before it.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SavedPathStep {
    /// The child with this id, such as a section of a ship.
    Id(EntityId),
    /// The `index`th child, in child order, of the children with no
    /// [`EntityId`] and this name (`None`: no [`Name`]), such as a plate on a
    /// section. A freeze writes plates and decor in child order and a thaw
    /// spawns them in that order, so the index names the same piece.
    Nth {
        /// The name the child and its counted siblings share.
        name: Option<String>,
        /// The child's place among them.
        index: usize,
    },
}

/// The children of `parent` a [`SavedPathStep::Nth`] counts: no
/// [`EntityId`], the name `name`.
fn nth_siblings<'w>(
    world: &'w World,
    parent: Entity,
    name: Option<&'w str>,
) -> impl Iterator<Item = Entity> + 'w {
    world
        .get::<Children>(parent)
        .into_iter()
        .flat_map(|children| children.iter())
        .filter(move |&child| {
            world.get::<EntityId>(child).is_none()
                && world.get::<Name>(child).map(Name::as_str) == name
        })
}

/// The path from `body` down to `collider`, through [`ChildOf`]. `None`
/// when `collider` is not `body` and does not hang under it.
pub fn collider_path(world: &World, body: Entity, collider: Entity) -> Option<Vec<SavedPathStep>> {
    let mut path = Vec::new();
    let mut at = collider;
    while at != body {
        let parent = world.get::<ChildOf>(at)?.parent();
        let step = match world.get::<EntityId>(at) {
            Some(id) => SavedPathStep::Id(id.clone()),
            None => {
                let name = world.get::<Name>(at).map(Name::as_str);
                SavedPathStep::Nth {
                    name: name.map(str::to_string),
                    index: nth_siblings(world, parent, name).position(|sibling| sibling == at)?,
                }
            }
        };
        path.push(step);
        at = parent;
    }
    path.reverse();
    Some(path)
}

/// The live entity `path` names under `body`.
///
/// # Errors
///
/// [`SavedPathFault::Missing`] when a step names no live child yet, and
/// [`SavedPathFault::Ambiguous`] when an [`SavedPathStep::Id`] step names
/// more than one.
pub fn walk_collider_path(
    world: &World,
    body: Entity,
    path: &[SavedPathStep],
) -> Result<Entity, SavedPathFault> {
    let mut at = body;
    for step in path {
        at = match step {
            SavedPathStep::Id(id) => {
                let matches: Vec<Entity> = world
                    .get::<Children>(at)
                    .into_iter()
                    .flat_map(|children| children.iter())
                    .filter(|&child| {
                        world
                            .get::<EntityId>(child)
                            .is_some_and(|live| live.0 == id.0)
                    })
                    .collect();
                match matches[..] {
                    [child] => child,
                    [] => return Err(SavedPathFault::Missing),
                    _ => return Err(SavedPathFault::Ambiguous),
                }
            }
            SavedPathStep::Nth { name, index } => nth_siblings(world, at, name.as_deref())
                .nth(*index)
                .ok_or(SavedPathFault::Missing)?,
        };
    }
    Ok(at)
}

/// Why a saved collider path names no one live entity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SavedPathFault {
    /// A step names no live child yet.
    Missing,
    /// A step's id names more than one live child.
    Ambiguous,
}

/// Why a transient cannot be saved on this frame.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TransientFreezeFault {
    /// A multi-frame process still runs on it. The save waits.
    Unsettled(UnsettledBody),
    /// A live body it points at has no [`EntityId`]. The save fails visibly
    /// and keeps the last good save.
    NoDurableId {
        /// The reference, for the failure line.
        label: String,
    },
}

impl std::fmt::Display for TransientFreezeFault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Unsettled(reason) => write!(f, "{reason}"),
            Self::NoDurableId { label } => write!(f, "{label} has no durable id"),
        }
    }
}
