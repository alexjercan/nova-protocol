//! avian's contact state across a save, and the order each step's new
//! contact pairs take.
//!
//! avian keeps state from one step to the next that no component holds: the
//! [`ContactGraph`] (each pair's id, which collider is first, its manifolds
//! and the impulses that warm-start the next solve), the [`ConstraintGraph`]
//! colour each touching manifold solves in, each collider's loose
//! broad-phase bound ([`EnlargedAabb`]) and the colliders the next broad
//! phase queries ([`MovedProxies`]). A world built again from its
//! components has none of it: a contact across a save then solves in
//! another order, from cold impulses, and the bodies part in the last bits.
//! [`snapshot_contacts`] reads it at a step boundary and [`CarriedContacts`]
//! puts it back before the next step.
//!
//! The broad phase finds new pairs by walking its tree. The tree's shape and
//! proxy ids follow the order colliders came and went, which a world built
//! again does not share, so it would number and orient a new pair
//! otherwise. `order_new_pairs` numbers and orients each step's new pairs
//! by their colliders' poses and bounds, which both worlds share.

use std::{
    cmp::Reverse,
    collections::{BTreeSet, BinaryHeap, HashMap},
};

use avian3d::{
    collider_tree::{ColliderTreeProxyKey, ColliderTrees, MovedProxies},
    collision::{
        broad_phase::BroadPhaseSystems,
        collider::EnlargedAabb,
        contact_types::{
            ContactEdge, ContactEdgeFlags, ContactGraph, ContactId, ContactManifold, ContactPair,
            ContactPairFlags, ContactPoint, ContactRecyclingCache, PackedFeatureId,
        },
        narrow_phase::{ContactStatusChange, ContactStatusChangeQueue},
    },
    data_structures::{graph::EdgeIndex, pair_key::PairKey},
    dynamics::solver::{
        constraint_graph::{
            ConstraintGraph, COLOR_OVERFLOW_INDEX, DYNAMIC_COLOR_COUNT, GRAPH_COLOR_COUNT,
        },
        islands::{BodyIslandNode, PhysicsIslands},
        FlushContactStatusChangeQueue,
    },
    prelude::*,
};
use bevy::{
    ecs::{entity::EntityHashMap, entity_disabling::Disabled, system::SystemState},
    prelude::*,
};

/// The contact carry plugin, its snapshot and its restore.
pub mod prelude {
    pub use super::{
        snapshot_contacts, CarriedBound, CarriedContacts, CarriedManifold, CarriedManifoldHandle,
        CarriedPair, CarriedPoint, CarriedRecycling, ContactCarryPlugin, ContactCarrySystems,
        ContactSnapshot,
    };
}

/// Orders each step's new contact pairs, and puts [`CarriedContacts`] back
/// before the step that follows a Load. Add it after `PhysicsPlugins`.
pub struct ContactCarryPlugin;

/// The system that puts [`CarriedContacts`] back, before
/// [`PhysicsStepSystems::First`]. A Load resolves its saved contacts before
/// it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ContactCarrySystems;

impl Plugin for ContactCarryPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<NewPairMark>();
        app.configure_sets(
            PhysicsSchedule,
            ContactCarrySystems.before(PhysicsStepSystems::First),
        );
        app.add_systems(
            PhysicsSchedule,
            (
                // The set runs before the step's first set. avian leaves
                // one system unordered with it, the private
                // `update_contact_softness`, which reads the solver config
                // and clocks and writes the softness coefficients; the
                // restore touches none of them.
                restore_carried_contacts
                    .run_if(resource_exists::<CarriedContacts>)
                    .in_set(ContactCarrySystems)
                    .ambiguous_with_all(),
                mark_new_pairs
                    .in_set(PhysicsStepSystems::BroadPhase)
                    .before(BroadPhaseSystems::CollectCollisions),
                order_new_pairs
                    .in_set(PhysicsStepSystems::BroadPhase)
                    .after(BroadPhaseSystems::CollectCollisions),
            ),
        );
    }
}

/// avian's contact state at a step boundary, each collider named by `K`.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct ContactSnapshot<K> {
    /// One past the highest contact id avian has used. Every id below it
    /// that no pair holds is free, and avian hands out the lowest free id
    /// first.
    pub slots: u32,
    /// Every pair, in an order whose insertion builds each collider's edge
    /// list again as avian walks it: waking, sleeping and removing a
    /// collider walk that list.
    pub pairs: Vec<CarriedPair<K>>,
    /// The awake pairs' ids, in avian's order.
    pub active: Vec<u32>,
    /// The sleeping pairs' ids, in avian's order.
    pub sleeping: Vec<u32>,
    /// Each of the [`GRAPH_COLOR_COUNT`] constraint colours' manifolds, in
    /// order. The overflow colour solves its manifolds one by one in this
    /// order.
    pub colours: Vec<Vec<CarriedManifoldHandle>>,
    /// Every collider's loose broad-phase bound.
    pub bounds: Vec<CarriedBound<K>>,
    /// The colliders the next broad phase queries, in query order.
    pub moved: Vec<K>,
}

/// One contact pair, whole.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct CarriedPair<K> {
    /// The pair's contact id.
    pub id: u32,
    /// Its colliders, first one first: the normal points from the first.
    pub colliders: [K; 2],
    /// [`ContactEdgeFlags`] bits.
    pub edge_flags: u8,
    /// [`ContactPairFlags`] bits.
    pub pair_flags: u16,
    /// The extra speculative distance asked for the next step.
    pub speculative_distance: f32,
    /// The poses the pair's contacts were last computed at.
    pub recycling: Option<CarriedRecycling>,
    /// The contact surfaces, with each point's warm-start impulses.
    pub manifolds: Vec<CarriedManifold>,
    /// Whether the pair links its bodies' physics island.
    pub island: bool,
}

/// A [`ContactRecyclingCache`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[expect(missing_docs, reason = "the fields mirror ContactRecyclingCache's")]
pub struct CarriedRecycling {
    pub rotation1: Quat,
    pub rotation2: Quat,
    pub relative_translation: Vec3,
    pub relative_rotation: Quat,
}

/// A [`ContactManifold`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[expect(missing_docs, reason = "the fields mirror ContactManifold's")]
pub struct CarriedManifold {
    pub points: Vec<CarriedPoint>,
    pub normal: Vec3,
    pub friction: f32,
    pub restitution: f32,
    pub tangent_velocity: Vec3,
}

/// A [`ContactPoint`], with its two feature ids' packed bits.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
#[expect(missing_docs, reason = "the fields mirror ContactPoint's")]
pub struct CarriedPoint {
    pub anchor1: Vec3,
    pub anchor2: Vec3,
    pub point: Vec3,
    pub penetration: f32,
    pub base_penetration: f32,
    pub normal_impulse: f32,
    pub normal_speed: f32,
    pub warm_start_normal_impulse: f32,
    pub warm_start_tangent_impulse: Vec2,
    pub feature_ids: [u32; 2],
}

/// One manifold of a pair in a constraint colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct CarriedManifoldHandle {
    /// The pair's contact id.
    pub contact: u32,
    /// The manifold's index in the pair.
    pub manifold: usize,
}

/// A collider's [`EnlargedAabb`].
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(
    feature = "serde",
    derive(serde::Serialize, serde::Deserialize),
    serde(deny_unknown_fields)
)]
pub struct CarriedBound<K> {
    /// The collider.
    pub collider: K,
    /// The bound's low corner.
    pub min: Vec3,
    /// The bound's high corner.
    pub max: Vec3,
}

/// A snapshot to put back before the next physics step, by
/// [`ContactCarrySystems`]. The world must hold no contact pair then: a
/// Load's first step, before any broad phase.
#[derive(Resource, Debug)]
pub struct CarriedContacts(pub ContactSnapshot<Entity>);

impl<K> Default for ContactSnapshot<K> {
    /// No contact: a world with no collider in reach of another.
    fn default() -> Self {
        Self {
            slots: 0,
            pairs: Vec::new(),
            active: Vec::new(),
            sleeping: Vec::new(),
            colours: vec![Vec::new(); GRAPH_COLOR_COUNT],
            bounds: Vec::new(),
            moved: Vec::new(),
        }
    }
}

impl<K> ContactSnapshot<K> {
    /// Every collider the snapshot names, once per mention.
    pub fn colliders(&self) -> impl Iterator<Item = &K> {
        self.pairs
            .iter()
            .flat_map(|pair| &pair.colliders)
            .chain(self.bounds.iter().map(|bound| &bound.collider))
            .chain(&self.moved)
    }

    /// The same snapshot with each collider named by `name`.
    ///
    /// # Errors
    ///
    /// The first error `name` returns.
    pub fn try_map<L, E>(
        self,
        mut name: impl FnMut(K) -> Result<L, E>,
    ) -> Result<ContactSnapshot<L>, E> {
        let pairs = self
            .pairs
            .into_iter()
            .map(|pair| {
                let [first, second] = pair.colliders;
                Ok(CarriedPair {
                    id: pair.id,
                    colliders: [name(first)?, name(second)?],
                    edge_flags: pair.edge_flags,
                    pair_flags: pair.pair_flags,
                    speculative_distance: pair.speculative_distance,
                    recycling: pair.recycling,
                    manifolds: pair.manifolds,
                    island: pair.island,
                })
            })
            .collect::<Result<_, E>>()?;
        let bounds = self
            .bounds
            .into_iter()
            .map(|bound| {
                Ok(CarriedBound {
                    collider: name(bound.collider)?,
                    min: bound.min,
                    max: bound.max,
                })
            })
            .collect::<Result<_, E>>()?;
        let moved = self
            .moved
            .into_iter()
            .map(&mut name)
            .collect::<Result<_, E>>()?;
        Ok(ContactSnapshot {
            slots: self.slots,
            pairs,
            active: self.active,
            sleeping: self.sleeping,
            colours: self.colours,
            bounds,
            moved,
        })
    }

    /// # Errors
    ///
    /// A pair id at or past `slots` or held twice, awake and sleeping lists
    /// that are not the pairs' ids once each, not [`GRAPH_COLOR_COUNT`]
    /// colours, and a colour manifold of no pair or held twice.
    pub fn validate(&self) -> Result<(), String> {
        let mut ids = BTreeSet::new();
        for pair in &self.pairs {
            if pair.id >= self.slots {
                return Err(format!(
                    "contact {} is past the {} contact slots",
                    pair.id, self.slots
                ));
            }
            if !ids.insert(pair.id) {
                return Err(format!("two contact pairs have the id {}", pair.id));
            }
        }
        let mut listed: Vec<u32> = self.active.iter().chain(&self.sleeping).copied().collect();
        listed.sort_unstable();
        if !listed.iter().copied().eq(ids.iter().copied()) {
            return Err("the awake and sleeping contacts are not every pair once".to_string());
        }
        if self.colours.len() != GRAPH_COLOR_COUNT {
            return Err(format!(
                "{} constraint colours, not {GRAPH_COLOR_COUNT}",
                self.colours.len()
            ));
        }
        let manifolds: HashMap<u32, usize> = self
            .pairs
            .iter()
            .map(|pair| (pair.id, pair.manifolds.len()))
            .collect();
        let mut held = BTreeSet::new();
        for handle in self.colours.iter().flatten() {
            if manifolds
                .get(&handle.contact)
                .is_none_or(|&count| handle.manifold >= count)
            {
                return Err(format!(
                    "a constraint colour holds manifold {} of contact {}, which has none such",
                    handle.manifold, handle.contact
                ));
            }
            if !held.insert((handle.contact, handle.manifold)) {
                return Err(format!(
                    "two constraint colours hold manifold {} of contact {}",
                    handle.manifold, handle.contact
                ));
            }
        }
        Ok(())
    }
}

/// avian's contact state now, at a step boundary.
///
/// A collider removed since the last step queued its touching pairs'
/// constraint removals for the next step ([`ContactStatusChangeQueue`]).
/// The colours and island links are read as that step will find them once
/// it applies the queue.
pub fn snapshot_contacts(world: &World) -> ContactSnapshot<Entity> {
    let graph = world.resource::<ContactGraph>();
    let slots = u32::try_from(graph.edges.raw_edges().len()).expect("avian ids are u32");

    let mut colours = world.resource::<ConstraintGraph>().clone();
    let mut linked: HashMap<u32, bool> = HashMap::new();
    if let Some(queue) = world.get_resource::<ContactStatusChangeQueue>() {
        for change in queue.iter() {
            match *change {
                ContactStatusChange::StartedGeneratingConstraints(contact) => {
                    if let Some((_, pair)) = graph.get_by_id(contact) {
                        for _ in 0..pair.manifolds.len() {
                            colours.push_manifold(pair);
                        }
                        linked.insert(contact.0, pair.body1.is_some() && pair.body2.is_some());
                    }
                }
                ContactStatusChange::StoppedGeneratingConstraints {
                    contact_id,
                    body1,
                    body2,
                } => {
                    colours.remove_contact(contact_id, body1, body2);
                    linked.insert(contact_id.0, false);
                }
                ContactStatusChange::ManifoldCountChanged {
                    contact,
                    body1,
                    body2,
                    delta,
                } => {
                    if delta > 0 {
                        if let Some((_, pair)) = graph.get_by_id(contact) {
                            for _ in 0..delta {
                                colours.push_manifold(pair);
                            }
                        }
                    } else {
                        for _ in 0..delta.unsigned_abs() {
                            colours.pop_manifold(contact, body1, body2);
                        }
                    }
                }
            }
        }
    }
    let islands = world.get_resource::<PhysicsIslands>();
    let island = |id: u32| {
        linked.get(&id).copied().unwrap_or_else(|| {
            islands.is_some_and(|islands| islands.contact_node(ContactId(id)).is_some())
        })
    };

    let pairs = insertion_order(graph)
        .into_iter()
        .map(|id| {
            let (edge, pair) = graph.get_by_id(ContactId(id)).expect("a live contact id");
            CarriedPair {
                id,
                colliders: [edge.collider1, edge.collider2],
                edge_flags: edge.flags.bits(),
                pair_flags: pair.flags.bits(),
                speculative_distance: pair.speculative_distance,
                recycling: pair.recycling_cache.as_ref().map(|cache| CarriedRecycling {
                    rotation1: cache.rotation1,
                    rotation2: cache.rotation2,
                    relative_translation: cache.relative_translation,
                    relative_rotation: cache.relative_rotation,
                }),
                manifolds: pair.manifolds.iter().map(carry_manifold).collect(),
                island: island(id),
            }
        })
        .collect();
    let order = |pairs: &[ContactPair]| pairs.iter().map(|pair| pair.contact_id.0).collect();

    let trees = world.resource::<ColliderTrees>();
    let moved = world
        .resource::<MovedProxies>()
        .proxies()
        .iter()
        .filter_map(|&key| trees.get_proxy(key).map(|proxy| proxy.collider))
        .collect();
    let bounds = world
        .try_query::<(Entity, &EnlargedAabb)>()
        .map(|mut query| {
            query
                .iter(world)
                .map(|(collider, bound)| CarriedBound {
                    collider,
                    min: bound.get().min,
                    max: bound.get().max,
                })
                .collect()
        })
        .unwrap_or_default();

    ContactSnapshot {
        slots,
        pairs,
        active: order(graph.active_pairs()),
        sleeping: order(graph.sleeping_pairs()),
        colours: colours
            .colors
            .iter()
            .map(|colour| {
                colour
                    .manifold_handles
                    .iter()
                    .map(|handle| CarriedManifoldHandle {
                        contact: handle.contact_id.0,
                        manifold: handle.manifold_index,
                    })
                    .collect()
            })
            .collect(),
        bounds,
        moved,
    }
}

fn carry_manifold(manifold: &ContactManifold) -> CarriedManifold {
    CarriedManifold {
        points: manifold
            .points
            .iter()
            .map(|point| CarriedPoint {
                anchor1: point.anchor1,
                anchor2: point.anchor2,
                point: point.point,
                penetration: point.penetration,
                base_penetration: point.base_penetration,
                normal_impulse: point.normal_impulse,
                normal_speed: point.normal_speed,
                warm_start_normal_impulse: point.warm_start_normal_impulse,
                warm_start_tangent_impulse: point.warm_start_tangent_impulse,
                feature_ids: [point.feature_id1.0, point.feature_id2.0],
            })
            .collect(),
        normal: manifold.normal,
        friction: manifold.friction,
        restitution: manifold.restitution,
        tangent_velocity: manifold.tangent_velocity,
    }
}

fn restore_manifold(manifold: &CarriedManifold) -> ContactManifold {
    let points = manifold.points.iter().map(|point| {
        let mut live =
            ContactPoint::new(point.anchor1, point.anchor2, point.point, point.penetration);
        live.base_penetration = point.base_penetration;
        live.normal_impulse = point.normal_impulse;
        live.normal_speed = point.normal_speed;
        live.warm_start_normal_impulse = point.warm_start_normal_impulse;
        live.warm_start_tangent_impulse = point.warm_start_tangent_impulse;
        live.feature_id1 = PackedFeatureId(point.feature_ids[0]);
        live.feature_id2 = PackedFeatureId(point.feature_ids[1]);
        live
    });
    let mut live = ContactManifold::new(points, manifold.normal);
    live.friction = manifold.friction;
    live.restitution = manifold.restitution;
    live.tangent_velocity = manifold.tangent_velocity;
    live
}

/// The live pairs' ids in an order whose insertion builds every collider's
/// edge list again. avian puts a new edge at the head of both its
/// colliders' lists, one for the pairs a collider is first in and one for
/// the pairs it is second in, so each list is newest first. The order
/// meets every list, the lowest id first where the lists leave it free.
fn insertion_order(graph: &ContactGraph) -> Vec<u32> {
    let live: Vec<&ContactEdge> = graph.edges.all_edge_weights().collect();
    let mut after: HashMap<u32, Vec<u32>> = HashMap::new();
    let mut waiting: HashMap<u32, usize> = live.iter().map(|edge| (edge.id.0, 0)).collect();
    let colliders: BTreeSet<Entity> = live
        .iter()
        .flat_map(|edge| [edge.collider1, edge.collider2])
        .collect();
    for collider in colliders {
        let Some(node) = graph.entity_to_node(collider) else {
            continue;
        };
        let edges: Vec<&ContactEdge> = graph.edges.edge_weights(node).collect();
        for first in [true, false] {
            let list: Vec<u32> = edges
                .iter()
                .filter(|edge| {
                    if first {
                        edge.collider1 == collider
                    } else {
                        edge.collider2 == collider
                    }
                })
                .map(|edge| edge.id.0)
                .collect();
            for newer in list.windows(2) {
                // `newer[1]` went in before `newer[0]`.
                after.entry(newer[1]).or_default().push(newer[0]);
                *waiting.get_mut(&newer[0]).expect("a live id") += 1;
            }
        }
    }
    let mut ready: BinaryHeap<Reverse<u32>> = waiting
        .iter()
        .filter(|(_, &count)| count == 0)
        .map(|(&id, _)| Reverse(id))
        .collect();
    let mut order = Vec::with_capacity(live.len());
    while let Some(Reverse(id)) = ready.pop() {
        order.push(id);
        for &next in after.get(&id).into_iter().flatten() {
            let count = waiting.get_mut(&next).expect("a live id");
            *count -= 1;
            if *count == 0 {
                ready.push(Reverse(next));
            }
        }
    }
    debug_assert_eq!(
        order.len(),
        live.len(),
        "avian's edge lists come from one insertion order"
    );
    order
}

fn restore_carried_contacts(world: &mut World) {
    let Some(CarriedContacts(snapshot)) = world.remove_resource::<CarriedContacts>() else {
        return;
    };
    match restore_contacts(world, snapshot) {
        Ok(()) => world.insert_resource(RestoredMark),
        Err(reason) => {
            error!("restore_carried_contacts: the saved contacts are not back: {reason}");
        }
    }
}

/// The saved contacts went back in this step.
#[derive(Resource)]
struct RestoredMark;

/// Whether the saved contacts went back in this step; read once.
pub(crate) fn take_restored_mark(world: &mut World) -> bool {
    world.remove_resource::<RestoredMark>().is_some()
}

/// Mark every awake pair asleep, or clear the mark again. avian puts a
/// body's pairs to sleep only when they do not read as asleep already.
pub(crate) fn mask_awake_pairs(world: &mut World, asleep: bool) {
    let mut graph = world.resource_mut::<ContactGraph>();
    let ids: Vec<ContactId> = graph
        .active_pairs()
        .iter()
        .map(|pair| pair.contact_id)
        .collect();
    for id in ids {
        let edge = graph
            .get_edge_mut_by_id(id)
            .expect("an awake pair has an edge");
        edge.flags.set(ContactEdgeFlags::SLEEPING, asleep);
    }
}

/// Put `snapshot` back into a world that holds no contact pair.
///
/// # Errors
///
/// A world that holds a pair, a pair of colliders that are not live, and a
/// snapshot avian's own rules could not have written.
pub fn restore_contacts(
    world: &mut World,
    snapshot: ContactSnapshot<Entity>,
) -> Result<(), String> {
    snapshot.validate()?;
    let held = world.resource::<ContactGraph>().edges.edge_count();
    if held != 0 {
        return Err(format!("the world already holds {held} contact pairs"));
    }
    // avian unlinks the constraints of a despawned pair in the next step. A
    // Load from the pause menu takes no step between the two worlds.
    FlushContactStatusChangeQueue.apply(world);
    if world
        .resource::<ConstraintGraph>()
        .colors
        .iter()
        .any(|colour| !colour.manifold_handles.is_empty())
    {
        return Err("the world already holds contact constraints".to_string());
    }
    world.resource_mut::<ContactGraph>().clear();
    world.resource_mut::<ConstraintGraph>().clear();

    restore_bounds(world, &snapshot)?;
    world.resource_scope(|world, mut graph: Mut<ContactGraph>| {
        restore_graph(world, &mut graph, &snapshot)
    })?;
    world.resource_scope(|world, mut constraints: Mut<ConstraintGraph>| {
        restore_colours(
            world.resource::<ContactGraph>(),
            &mut constraints,
            &snapshot.colours,
        )
    })?;

    if world.contains_resource::<PhysicsIslands>() {
        let mut state: SystemState<(
            ResMut<PhysicsIslands>,
            Res<ContactGraph>,
            Query<&mut BodyIslandNode, Or<(With<Disabled>, Without<Disabled>)>>,
        )> = SystemState::new(world);
        let (mut islands, graph, mut nodes) = state
            .get_mut(world)
            .map_err(|error| format!("the physics islands are not readable: {error}"))?;
        let mut linked: Vec<u32> = snapshot
            .pairs
            .iter()
            .filter(|pair| pair.island)
            .map(|pair| pair.id)
            .collect();
        linked.sort_unstable();
        for id in linked {
            islands.add_contact(ContactId(id), &mut nodes, &graph);
        }
    }

    let mut touching: Vec<(u32, [Entity; 2])> = snapshot
        .pairs
        .iter()
        .filter(|pair| pair.edge_flags & ContactEdgeFlags::TOUCHING.bits() != 0)
        .map(|pair| (pair.id, pair.colliders))
        .collect();
    touching.sort_unstable_by_key(|(id, _)| *id);
    for (_, [first, second]) in touching {
        for (collider, other) in [(first, second), (second, first)] {
            if let Some(mut colliding) = world.get_mut::<CollidingEntities>(collider) {
                colliding.insert(other);
            }
        }
    }
    Ok(())
}

/// Each collider's loose bound, in its component and in its tree, and the
/// colliders the next broad phase queries.
fn restore_bounds(world: &mut World, snapshot: &ContactSnapshot<Entity>) -> Result<(), String> {
    let proxy = |world: &World, trees: &ColliderTrees, collider: Entity| {
        world
            .get::<ColliderTreeProxyKey>(collider)
            .copied()
            .filter(|&key| {
                trees
                    .get_proxy(key)
                    .is_some_and(|proxy| proxy.collider == collider)
            })
            .ok_or_else(|| format!("collider {collider} has no broad-phase proxy"))
    };
    world.resource_scope(|world, mut trees: Mut<ColliderTrees>| {
        for bound in &snapshot.bounds {
            let aabb = ColliderAabb {
                min: bound.min,
                max: bound.max,
            };
            let Some(mut loose) = world.get_mut::<EnlargedAabb>(bound.collider) else {
                // avian leaves the bound on a body whose collider was removed,
                // and a shed plate comes back from a Load with neither.
                if world.get::<ColliderMarker>(bound.collider).is_none() {
                    continue;
                }
                return Err(format!("collider {} has no loose bound", bound.collider));
            };
            *loose = EnlargedAabb::new(aabb);
            // A disabled collider keeps its bound and has no proxy.
            if let Ok(key) = proxy(world, &trees, bound.collider) {
                trees
                    .tree_for_type_mut(key.tree_type())
                    .resize_proxy_aabb(key.id(), aabb.into());
            }
        }
        let keys = snapshot
            .moved
            .iter()
            .map(|&collider| proxy(world, &trees, collider))
            .collect::<Result<Vec<_>, _>>()?;
        let mut moved = world.resource_mut::<MovedProxies>();
        moved.clear();
        for tree in trees.iter_trees_mut() {
            tree.moved_proxies.clear();
        }
        for key in keys {
            if moved.insert(key) {
                trees
                    .tree_for_type_mut(key.tree_type())
                    .moved_proxies
                    .push(key.id());
            }
        }
        Ok(())
    })
}

/// The pairs under their saved ids, each collider's edge lists in their
/// saved order, and the awake and sleeping lists in theirs.
///
/// avian hands a new edge the lowest free id. Every slot first holds a
/// stand-in edge; freeing one stand-in just before a pair goes in hands the
/// pair that slot, whatever order the pairs go in.
fn restore_graph(
    world: &World,
    graph: &mut ContactGraph,
    snapshot: &ContactSnapshot<Entity>,
) -> Result<(), String> {
    let body = |collider: Entity| world.get::<ColliderOf>(collider).map(|of| of.body);
    let stand_in = graph.edges.add_node(Entity::PLACEHOLDER);
    for _ in 0..snapshot.slots {
        graph.edges.add_edge(
            stand_in,
            stand_in,
            ContactEdge::new(Entity::PLACEHOLDER, Entity::PLACEHOLDER),
        );
    }
    for carried in &snapshot.pairs {
        let [first, second] = carried.colliders;
        for collider in [first, second] {
            if world.get::<ColliderMarker>(collider).is_none() {
                return Err(format!(
                    "contact {} names {collider}, which is no live collider",
                    carried.id
                ));
            }
        }
        let (body1, body2) = (body(first), body(second));
        let mut flags = ContactEdgeFlags::from_bits_retain(carried.edge_flags);
        flags.remove(ContactEdgeFlags::SLEEPING);
        let mut edge = ContactEdge::new(first, second);
        edge.body1 = body1;
        edge.body2 = body2;
        edge.flags = flags;
        graph.edges.remove_edge(EdgeIndex(carried.id));
        let id = graph.add_edge_and_key_with(
            edge,
            PairKey::new(first.index_u32(), second.index_u32()),
            |pair| {
                pair.body1 = body1;
                pair.body2 = body2;
                pair.manifolds = carried.manifolds.iter().map(restore_manifold).collect();
                pair.speculative_distance = carried.speculative_distance;
                pair.recycling_cache =
                    carried
                        .recycling
                        .as_ref()
                        .map(|cache| ContactRecyclingCache {
                            rotation1: cache.rotation1,
                            rotation2: cache.rotation2,
                            relative_translation: cache.relative_translation,
                            relative_rotation: cache.relative_rotation,
                        });
                pair.flags = ContactPairFlags::from_bits_retain(carried.pair_flags);
            },
        );
        if id != Some(ContactId(carried.id)) {
            return Err(format!(
                "contact {} went in as {id:?}: two pairs of one collider pair",
                carried.id
            ));
        }
    }
    let ids: BTreeSet<u32> = snapshot.pairs.iter().map(|pair| pair.id).collect();
    for free in (0..snapshot.slots).filter(|id| !ids.contains(id)) {
        graph.edges.remove_edge(EdgeIndex(free));
    }
    graph.edges.remove_node_with(stand_in, |_, _| {});

    // Sleep each pair in the saved order. A collider sleeps every awake
    // edge of its own, so its other awake edges read as asleep meanwhile.
    for &id in &snapshot.sleeping {
        let collider = graph
            .get_edge_by_id(ContactId(id))
            .expect("every pair went in")
            .collider1;
        let others: Vec<ContactId> = graph
            .contact_edges_with(collider)
            .filter(|edge| !edge.is_sleeping() && edge.id.0 != id)
            .map(|edge| edge.id)
            .collect();
        let mask = |graph: &mut ContactGraph, asleep: bool| {
            for &other in &others {
                let edge = graph.get_edge_mut_by_id(other).expect("a live edge");
                edge.flags.set(ContactEdgeFlags::SLEEPING, asleep);
            }
        };
        mask(graph, true);
        graph.sleep_entity_with(collider, |_, _| {}, |_| true);
        mask(graph, false);
    }
    if !graph
        .sleeping_pairs()
        .iter()
        .map(|pair| pair.contact_id.0)
        .eq(snapshot.sleeping.iter().copied())
    {
        return Err("the sleeping contacts did not go back in their order".to_string());
    }

    for (slot, &id) in snapshot.active.iter().enumerate() {
        let at = graph
            .get_edge_by_id(ContactId(id))
            .filter(|edge| !edge.is_sleeping())
            .ok_or_else(|| format!("contact {id} is not awake"))?
            .pair_index;
        if at != slot {
            let other = graph.active_pairs()[slot].contact_id;
            graph.active_pairs_mut().swap(slot, at);
            graph
                .get_edge_mut_by_id(ContactId(id))
                .expect("a live edge")
                .pair_index = slot;
            graph
                .get_edge_mut_by_id(other)
                .expect("a live edge")
                .pair_index = at;
        }
    }
    for carried in &snapshot.pairs {
        graph
            .get_edge_mut_by_id(ContactId(carried.id))
            .expect("every pair went in")
            .flags = ContactEdgeFlags::from_bits_retain(carried.edge_flags);
    }
    Ok(())
}

/// Each colour's manifolds in their saved order and colour.
///
/// avian appends a manifold to its colour, and fills the gap of a removed one
/// with the colour's last. So every place first holds a stand-in, and a
/// manifold that goes in lands in the place of the stand-in removed after it,
/// whatever order the manifolds go in.
fn restore_colours(
    graph: &ContactGraph,
    constraints: &mut ConstraintGraph,
    colours: &[Vec<CarriedManifoldHandle>],
) -> Result<(), String> {
    let mut places = Vec::new();
    for (colour, handles) in colours.iter().enumerate() {
        for (local, handle) in handles.iter().enumerate() {
            let (_, pair) = graph.get_by_id(ContactId(handle.contact)).ok_or_else(|| {
                format!(
                    "colour {colour} holds contact {}, which is gone",
                    handle.contact
                )
            })?;
            places.push((handle, colour, local, pair));
        }
    }

    // A body and contact ids of no pair.
    let free_body = places
        .iter()
        .flat_map(|(_, _, _, pair)| [pair.body1, pair.body2])
        .flatten()
        .map(|body| body.index_u32() + 1)
        .max()
        .unwrap_or(0);
    let free_body = Entity::from_raw_u32(free_body).expect("fewer bodies than u32::MAX");
    let first_id = places
        .iter()
        .map(|(handle, ..)| handle.contact + 1)
        .max()
        .unwrap_or(0);
    let mut stand_ins = HashMap::new();
    for (id, &(_, colour, local, pair)) in (first_id..).zip(&places) {
        let mut stand_in = ContactPair::new(free_body, free_body, ContactId(id));
        stand_in.body1 = Some(free_body);
        stand_in.body2 = Some(free_body);
        // Its flags say which colours it may go in.
        stand_in.flags = pair.flags;
        stand_in.manifolds = vec![ContactManifold::new([], Vec3::Y)];
        push_in_colour(constraints, &stand_in, colour)?;
        constraints.colors[colour]
            .body_set
            .unset(free_body.index_u32() as usize);
        stand_ins.insert((colour, local), stand_in.contact_id);
    }

    places.sort_unstable_by_key(|(handle, ..)| (handle.contact, handle.manifold));
    for (handle, colour, local, pair) in places {
        push_in_colour(constraints, pair, colour)?;
        constraints.pop_manifold(stand_ins[&(colour, local)], free_body, free_body);
        let handles = constraints.contact_handles(pair.contact_id);
        let live = handles.last().expect("a manifold went in");
        if live.local_index != local || handles.len() != handle.manifold + 1 {
            return Err(format!(
                "manifold {} of contact {} went in at {}:{}, not {colour}:{local}",
                handle.manifold, handle.contact, live.color_index, live.local_index
            ));
        }
    }
    Ok(())
}

/// Push `pair`'s next manifold into `colour`.
fn push_in_colour(
    constraints: &mut ConstraintGraph,
    pair: &ContactPair,
    colour: usize,
) -> Result<(), String> {
    let (Some(body1), Some(body2)) = (pair.body1, pair.body2) else {
        return Err(format!(
            "contact {} has a constraint but not two bodies",
            pair.contact_id.0
        ));
    };
    let static1 = pair.flags.contains(ContactPairFlags::STATIC1);
    let static2 = pair.flags.contains(ContactPairFlags::STATIC2);
    let index = |body: Entity| body.index_u32() as usize;
    let (candidates, bodies): (Vec<usize>, Vec<usize>) = if !static1 && !static2 {
        (
            (0..DYNAMIC_COLOR_COUNT).collect(),
            vec![index(body1), index(body2)],
        )
    } else if !static1 {
        (
            (1..COLOR_OVERFLOW_INDEX).rev().collect(),
            vec![index(body1)],
        )
    } else if !static2 {
        (
            (1..COLOR_OVERFLOW_INDEX).rev().collect(),
            vec![index(body2)],
        )
    } else {
        (Vec::new(), Vec::new())
    };
    let mut stand_ins = Vec::new();
    for candidate in candidates {
        if candidate == colour {
            break;
        }
        let set = &mut constraints.colors[candidate].body_set;
        if bodies.iter().all(|&body| !set.get(body)) {
            set.set_and_grow(bodies[0]);
            stand_ins.push(candidate);
        }
    }
    constraints.push_manifold(pair);
    for candidate in stand_ins {
        constraints.colors[candidate].body_set.unset(bodies[0]);
    }
    let live = constraints
        .contact_handles(pair.contact_id)
        .last()
        .map(|handle| handle.color_index as usize);
    if live != Some(colour) {
        return Err(format!(
            "a manifold of contact {} went in colour {live:?}, not {colour}",
            pair.contact_id.0
        ));
    }
    Ok(())
}

/// How many pairs were awake before this step's broad phase added its new
/// ones at the end of the list.
#[derive(Resource, Default)]
struct NewPairMark(usize);

fn mark_new_pairs(graph: Res<ContactGraph>, mut mark: ResMut<NewPairMark>) {
    mark.0 = graph.active_pairs().len();
}

/// A collider's place in the order of new pairs: its pose and its bound,
/// bit for bit.
type ColliderKey = [u32; 13];

fn collider_key(
    colliders: &Query<(&Position, &Rotation, &ColliderAabb)>,
    collider: Entity,
) -> ColliderKey {
    let Ok((position, rotation, aabb)) = colliders.get(collider) else {
        return [u32::MAX; 13];
    };
    let mut key = [0; 13];
    let values = position
        .0
        .to_array()
        .into_iter()
        .chain(rotation.0.to_array())
        .chain(aabb.min.to_array())
        .chain(aabb.max.to_array());
    for (slot, value) in key.iter_mut().zip(values) {
        *slot = value.to_bits();
    }
    key
}

/// The place of each collider of `edges` among them, by [`ColliderKey`].
/// Colliders with the same key share a place.
///
/// A pile-up makes thousands of pairs in one step out of a few hundred
/// colliders, so the long keys are built and compared once per collider and
/// the pairs are ordered by these places.
fn collider_places(
    colliders: &Query<(&Position, &Rotation, &ColliderAabb)>,
    edges: &[NewPair],
) -> EntityHashMap<u32> {
    let mut places: EntityHashMap<u32> = edges
        .iter()
        .flat_map(|new| [new.edge.collider1, new.edge.collider2])
        .map(|collider| (collider, 0))
        .collect();
    let mut keys: Vec<(ColliderKey, Entity)> = places
        .keys()
        .map(|&collider| (collider_key(colliders, collider), collider))
        .collect();
    keys.sort_unstable();
    let mut place = 0;
    for (index, (key, collider)) in keys.iter().enumerate() {
        if index > 0 && keys[index - 1].0 != *key {
            place += 1;
        }
        places.insert(*collider, place);
    }
    places
}

/// What [`order_new_pairs`] keeps of a pair it takes out: a new pair has no
/// manifolds yet.
struct NewPair {
    edge: ContactEdge,
    body1: Option<Entity>,
    body2: Option<Entity>,
    flags: ContactPairFlags,
}

/// Take this step's new pairs out and put them back in the order of their
/// colliders' keys, the lower key first in each pair. avian hands them the
/// same ids back, the lowest to the first, so a pair's id and orientation
/// follow its colliders, not the broad phase's tree.
///
/// Two colliders with the same pose and bound keep the tree's order between
/// them.
fn order_new_pairs(
    mut graph: ResMut<ContactGraph>,
    mark: Res<NewPairMark>,
    colliders: Query<(&Position, &Rotation, &ColliderAabb)>,
) {
    let count = graph.active_pairs().len();
    if count <= mark.0 {
        return;
    }
    let mut new: Vec<NewPair> = Vec::with_capacity(count - mark.0);
    for index in (mark.0..count).rev() {
        let id = graph.active_pairs()[index].contact_id;
        let (edge, pair) = graph.get_by_id(id).expect("an awake pair has an edge");
        let taken = NewPair {
            edge: edge.clone(),
            body1: pair.body1,
            body2: pair.body2,
            flags: pair.flags,
        };
        graph.remove_edge_by_id(
            &PairKey::new(
                taken.edge.collider1.index_u32(),
                taken.edge.collider2.index_u32(),
            ),
            id,
        );
        new.push(taken);
    }
    new.reverse();
    let places = collider_places(&colliders, &new);
    // The index last keeps the tree's order between pairs of equal places.
    let mut order: Vec<(u32, u32, usize)> = Vec::with_capacity(new.len());
    for (
        index,
        NewPair {
            edge, body1, body2, ..
        },
    ) in new.iter_mut().enumerate()
    {
        let (mut place1, mut place2) = (places[&edge.collider1], places[&edge.collider2]);
        if place2 < place1 {
            std::mem::swap(&mut place1, &mut place2);
            std::mem::swap(&mut edge.collider1, &mut edge.collider2);
            std::mem::swap(&mut edge.body1, &mut edge.body2);
            std::mem::swap(body1, body2);
        }
        order.push((place1, place2, index));
    }
    order.sort_unstable();
    for (_, _, index) in order {
        let NewPair {
            edge,
            body1,
            body2,
            flags,
        } = &new[index];
        let mut fresh = ContactEdge::new(edge.collider1, edge.collider2);
        fresh.body1 = edge.body1;
        fresh.body2 = edge.body2;
        fresh.flags = edge.flags;
        graph.add_edge_and_key_with(
            fresh,
            PairKey::new(edge.collider1.index_u32(), edge.collider2.index_u32()),
            |fresh| {
                fresh.body1 = *body1;
                fresh.body2 = *body2;
                fresh.flags = *flags;
            },
        );
    }
}

// The test reads the snapshot back from RON, as a save does.
#[cfg(all(test, feature = "serde"))]
mod tests {
    use bevy::time::TimeUpdateStrategy;

    use super::*;
    use crate::{position_carry::FrozenPhysicsBody, test_support::integrity_physics_app};

    /// A floor, a box resting on it and a box sliding on that box.
    const BODIES: [(RigidBody, Vec3, Vec3, Vec3); 3] = [
        (
            RigidBody::Static,
            Vec3::new(0.0, -0.5, 0.0),
            Vec3::new(20.0, 1.0, 20.0),
            Vec3::ZERO,
        ),
        (
            RigidBody::Dynamic,
            Vec3::new(0.0, 0.5, 0.0),
            Vec3::ONE,
            Vec3::ZERO,
        ),
        (
            RigidBody::Dynamic,
            Vec3::new(0.1, 1.5, 0.0),
            Vec3::ONE,
            Vec3::new(0.5, 0.0, 0.0),
        ),
    ];

    /// One physics step per update, under gravity.
    fn app() -> App {
        let mut app = integrity_physics_app();
        app.insert_resource(Gravity(Vec3::new(0.0, -9.81, 0.0)));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            Time::<Fixed>::default().timestep(),
        ));
        app
    }

    fn spawn(app: &mut App, body: RigidBody, at: Vec3, size: Vec3) -> Entity {
        app.world_mut()
            .spawn((
                body,
                Transform::from_translation(at),
                Collider::cuboid(size.x, size.y, size.z),
                SleepingDisabled,
            ))
            .id()
    }

    /// Each body's pose and velocity, bit for bit.
    fn motion(app: &App, bodies: &[Entity]) -> Vec<[u32; 13]> {
        bodies
            .iter()
            .map(|&body| {
                let world = app.world();
                let values = world
                    .get::<Position>(body)
                    .unwrap()
                    .0
                    .to_array()
                    .into_iter()
                    .chain(world.get::<Rotation>(body).unwrap().0.to_array())
                    .chain(world.get::<LinearVelocity>(body).unwrap().0.to_array())
                    .chain(world.get::<AngularVelocity>(body).unwrap().0.to_array());
                let mut bits = [0; 13];
                for (slot, value) in bits.iter_mut().zip(values) {
                    *slot = value.to_bits();
                }
                bits
            })
            .collect()
    }

    /// `snapshot` with each collider named by its place in `bodies`, its
    /// bounds in that order: the snapshot lists them in query order.
    fn named(snapshot: ContactSnapshot<Entity>, bodies: &[Entity]) -> ContactSnapshot<usize> {
        let mut named = snapshot
            .try_map(|collider| {
                bodies
                    .iter()
                    .position(|&body| body == collider)
                    .ok_or(collider)
            })
            .expect("every collider is a body");
        named.bounds.sort_by_key(|bound| bound.collider);
        named
    }

    /// A world built again from its saved bodies, with or without the
    /// saved contacts, after its first update (which steps nothing).
    fn loaded(
        saved: &[(RigidBody, Transform, Vec3, Vec3, Vec3, FrozenPhysicsBody)],
        contacts: Option<ContactSnapshot<usize>>,
    ) -> (App, Vec<Entity>) {
        let mut app = app();
        let bodies = load(&mut app, saved, contacts);
        app.update();
        (app, bodies)
    }

    /// The saved bodies spawned into `app`, their contacts for its next step.
    fn load(
        app: &mut App,
        saved: &[(RigidBody, Transform, Vec3, Vec3, Vec3, FrozenPhysicsBody)],
        contacts: Option<ContactSnapshot<usize>>,
    ) -> Vec<Entity> {
        let bodies: Vec<Entity> = saved
            .iter()
            .map(|&(body, transform, size, linear, angular, physics)| {
                let entity = spawn(app, body, transform.translation, size);
                let mut entity = app.world_mut().entity_mut(entity);
                entity.insert((transform, LinearVelocity(linear), AngularVelocity(angular)));
                let entity = entity.id();
                app.world_mut()
                    .commands()
                    .entity(entity)
                    .queue(physics.thaw());
                app.world_mut().flush();
                entity
            })
            .collect();
        if let Some(contacts) = contacts {
            let contacts = contacts
                .try_map(|index| bodies.get(index).copied().ok_or(index))
                .expect("every saved collider is a body");
            app.insert_resource(CarriedContacts(contacts));
        }
        bodies
    }

    /// avian fills the gap of a removed manifold with the colour's last one.
    /// Two pairs can so stand in each other's way in both their colours: no
    /// order of pushes alone gives that back.
    #[test]
    fn colours_that_no_push_order_writes_come_back() {
        let mut graph = ContactGraph::default();
        let mut constraints = ConstraintGraph::default();
        let mut world = World::new();
        for _ in 0..2 {
            let [first, second] = [(); 2].map(|()| world.spawn_empty().id());
            graph.add_edge_and_key_with(
                ContactEdge::new(first, second),
                PairKey::new(first.index_u32(), second.index_u32()),
                |pair| {
                    pair.body1 = Some(first);
                    pair.body2 = Some(second);
                    pair.manifolds = vec![ContactManifold::new([], Vec3::Y); 2];
                },
            );
        }
        let at = |contact, manifold| CarriedManifoldHandle { contact, manifold };
        let mut colours = vec![Vec::new(); GRAPH_COLOR_COUNT];
        colours[0] = vec![at(0, 1), at(1, 0)];
        colours[1] = vec![at(1, 1), at(0, 0)];

        assert_eq!(restore_colours(&graph, &mut constraints, &colours), Ok(()));

        for (colour, saved) in constraints.colors.iter().zip(&colours) {
            let live: Vec<_> = colour
                .manifold_handles
                .iter()
                .map(|handle| at(handle.contact_id.0, handle.manifold_index))
                .collect();
            assert_eq!(live, *saved, "each colour holds its manifolds in order");
        }
        for (_, pair) in [0, 1].map(|id| graph.get_by_id(ContactId(id)).expect("a pair")) {
            for (manifold, handle) in constraints
                .contact_handles(pair.contact_id)
                .iter()
                .enumerate()
            {
                let colour = &constraints.colors[handle.color_index as usize];
                assert_eq!(
                    colour.manifold_handles[handle.local_index].manifold_index, manifold,
                    "each pair finds its manifold where the colour holds it"
                );
                for body in [pair.body1, pair.body2].into_iter().flatten() {
                    assert!(
                        colour.body_set.get(body.index_u32() as usize),
                        "the colour is taken for the pair's bodies"
                    );
                }
            }
        }
    }

    /// A shed plate keeps avian's loose bound when its collider goes, and a
    /// Load brings the plate back with neither. The other contacts still come
    /// back; a live collider without its bound is a fault.
    #[test]
    fn a_bound_of_a_body_back_without_a_collider_does_not_stop_the_restore() {
        let mut app = app();
        spawn(&mut app, RigidBody::Static, Vec3::ZERO, Vec3::ONE);
        let shed = spawn(&mut app, RigidBody::Kinematic, Vec3::Y * 50.0, Vec3::ONE);
        app.update();
        app.world_mut().entity_mut(shed).remove::<Collider>();
        app.update();
        let snapshot = snapshot_contacts(app.world());
        assert!(snapshot.bounds.iter().any(|bound| bound.collider == shed));

        app.world_mut().despawn(shed);
        let back = app.world_mut().spawn(RigidBody::Kinematic).id();
        let snapshot = snapshot
            .try_map(|collider| Ok::<_, ()>(if collider == shed { back } else { collider }))
            .expect("every collider is live");
        assert_eq!(restore_contacts(app.world_mut(), snapshot.clone()), Ok(()));

        app.world_mut().entity_mut(back).insert(ColliderMarker);
        assert!(restore_contacts(app.world_mut(), snapshot).is_err());
    }

    /// Two boxes stacked on a floor, the top one sliding. A world built
    /// again from the saved bodies and their saved contacts steps bit for
    /// bit as the world that never exited; built from the bodies alone, its
    /// contacts start cold and the bodies part in the first step.
    #[test]
    fn a_loaded_contact_steps_as_the_world_that_never_exited() {
        let mut never = app();
        let bodies: Vec<Entity> = BODIES
            .iter()
            .map(|&(body, at, size, _)| spawn(&mut never, body, at, size))
            .collect();
        for (&body, &(_, _, _, velocity)) in bodies.iter().zip(&BODIES) {
            never
                .world_mut()
                .entity_mut(body)
                .insert(LinearVelocity(velocity));
        }
        for _ in 0..40 {
            never.update();
        }
        let graph = never.world().resource::<ContactGraph>();
        assert!(
            graph.edges.edge_count() == 2
                && graph.active_pairs().iter().all(|pair| pair.is_touching()
                    && pair
                        .manifolds
                        .iter()
                        .flat_map(|m| &m.points)
                        .any(|point| point.warm_start_normal_impulse != 0.0)),
            "the stack rests on its two warm contacts"
        );

        let saved: Vec<_> = bodies
            .iter()
            .zip(&BODIES)
            .map(|(&entity, &(body, _, size, _))| {
                let world = never.world();
                (
                    body,
                    *world.get::<Transform>(entity).unwrap(),
                    size,
                    world.get::<LinearVelocity>(entity).unwrap().0,
                    world.get::<AngularVelocity>(entity).unwrap().0,
                    FrozenPhysicsBody::of(world.entity(entity)).unwrap(),
                )
            })
            .collect();
        let contacts = named(snapshot_contacts(never.world()), &bodies);
        let text = ron::to_string(&contacts).expect("the contacts serialise");
        let read: ContactSnapshot<usize> = ron::from_str(&text).expect("the contacts read back");
        assert_eq!(read, contacts, "the contacts read back bit for bit");

        let (mut cold, cold_bodies) = loaded(&saved, None);
        let (mut warm, warm_bodies) = loaded(&saved, Some(read));

        // Load last save from the pause menu: the old world's bodies go and
        // the saved ones come with no step between.
        let (mut again, old_bodies) = loaded(&saved, Some(contacts.clone()));
        again.update();
        for body in old_bodies {
            again.world_mut().despawn(body);
        }
        let new_bodies = load(&mut again, &saved, None);
        let snapshot = contacts
            .clone()
            .try_map(|index| new_bodies.get(index).copied().ok_or(index))
            .expect("every saved collider is a body");
        assert_eq!(restore_contacts(again.world_mut(), snapshot), Ok(()));
        assert_eq!(
            named(snapshot_contacts(again.world()), &new_bodies),
            contacts,
            "a Load over a running world brings the saved contacts back"
        );
        assert_eq!(motion(&warm, &warm_bodies), motion(&never, &bodies));
        for step in 1..=30 {
            never.update();
            warm.update();
            cold.update();
            assert_eq!(
                motion(&warm, &warm_bodies),
                motion(&never, &bodies),
                "step {step}: the loaded world moves as the world that never exited"
            );
            assert_eq!(
                named(snapshot_contacts(warm.world()), &warm_bodies),
                named(snapshot_contacts(never.world()), &bodies),
                "step {step}: the loaded world's contacts are the saved world's"
            );
            if step == 1 {
                assert_ne!(
                    motion(&cold, &cold_bodies),
                    motion(&never, &bodies),
                    "without the saved contacts the first step solves cold"
                );
            }
        }
    }
}
