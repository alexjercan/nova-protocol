//! World poses for a physics step, without the drawn detail.
//!
//! avian needs current [`GlobalTransform`]s and [`ColliderTransform`]s before
//! each fixed step. It gets them from bevy's full propagation and from a
//! second walk of its own over every hierarchy. A slow frame runs many steps,
//! so it pays for both walks many times:
//!
//! - bevy's walk poses every entity of a hull that moved. Most of them are
//!   plating and decoration meshes that nothing reads before they are drawn,
//!   and `PostUpdate` poses them again. Its workers also spin on one shared
//!   queue.
//! - avian's walk uses one thread below 4096 hierarchies, and visits each
//!   collider whether it moved or not.
//!
//! [`StepPosesPlugin`] replaces both with one walk. It keeps a list of the
//! parts of each hierarchy that a step reads, visits the hierarchies that
//! changed and gives each worker a few branches at a time. A part that is only
//! drawn, with nothing but drawn parts below it, is not in the list and waits
//! for `PostUpdate`. **Read the pose of a drawn part only after the
//! propagation in `PostUpdate`**: in a fixed step it is the pose last drawn.

use core::{
    ops::Range,
    sync::atomic::{AtomicUsize, Ordering},
};

use avian3d::{
    collision::collider::{collider_transform::ColliderTransform, ColliderMarker},
    physics_transform::PhysicsTransformSystems,
    prelude::*,
};
use bevy::{
    ecs::{
        entity::{EntityHashMap, EntityHashSet},
        schedule::ScheduleCleanupPolicy,
    },
    prelude::*,
    tasks::ComputeTaskPool,
    transform::{
        components::TransformTreeChanged,
        systems::{mark_dirty_trees, sync_simple_transforms},
    },
};

/// The step poses plugin.
pub mod prelude {
    pub use super::StepPosesPlugin;
}

/// Poses what a physics step reads, in place of avian's own two walks. Add it
/// after `PhysicsPlugins`, whose systems it takes out of
/// [`PhysicsTransformSystems::Propagate`].
pub struct StepPosesPlugin;

impl Plugin for StepPosesPlugin {
    fn build(&self, app: &mut App) {
        app.remove_systems_in_set(
            FixedPostUpdate,
            PhysicsTransformSystems::Propagate,
            ScheduleCleanupPolicy::RemoveSystemsOnly,
        )
        .expect("PhysicsPlugins is added before StepPosesPlugin");
        app.init_resource::<StepTrees>().add_systems(
            FixedPostUpdate,
            (
                mark_dirty_trees,
                mark_new_colliders,
                note_changed_branches,
                pose_the_step,
                sync_simple_transforms,
            )
                .chain()
                .in_set(PhysicsTransformSystems::Propagate),
        );
    }
}

/// What decides whether a fixed step reads the pose of a part.
type PartQuery<'w, 's> = Query<
    'w,
    's,
    (
        Has<Mesh3d>,
        Has<ColliderMarker>,
        Has<Position>,
        Option<&'static Children>,
    ),
    With<TransformTreeChanged>,
>;

/// A part of a hierarchy that a step reads, or that carries one.
#[derive(Clone, Copy)]
struct StepNode {
    entity: Entity,
    /// How many of the nodes that follow in the list stand below this one.
    below: usize,
}

/// The parts of one hierarchy that a step reads, each before the parts below
/// it. The root itself is not in the list.
#[derive(Default)]
struct StepTree {
    nodes: Vec<StepNode>,
    /// Whole branches of the root, about [`NODES_PER_TURN`] nodes at a time.
    turns: Vec<Range<usize>>,
    /// Children of the root with a change somewhere in their branch.
    stale: EntityHashSet,
    /// The list no longer matches the hierarchy.
    is_stale: bool,
}

/// The [`StepTree`] of each hierarchy that moved, by its root.
#[derive(Resource, Default)]
struct StepTrees(EntityHashMap<StepTree>);

/// How many nodes a worker takes at a time. A hull carries its sections
/// directly under its root, up to thousands of them, so whole hulls would
/// leave most workers waiting for the largest one.
const NODES_PER_TURN: usize = 64;

impl StepTree {
    /// List the hierarchy again. A branch without a change is copied, because
    /// a hull under fire loses a few plates of thousands on every step.
    fn list_again(&mut self, children: &[Entity], q_parts: &PartQuery) {
        let old = core::mem::take(&mut self.nodes);
        let mut branches = EntityHashMap::<&[StepNode]>::default();
        let mut rest = &old[..];
        while let Some(top) = rest.first() {
            let (branch, others) = rest.split_at(top.below + 1);
            if !self.stale.contains(&top.entity) {
                branches.insert(top.entity, branch);
            }
            rest = others;
        }

        self.nodes.reserve(old.len());
        self.turns.clear();
        let mut start = 0;
        for &child in children {
            match branches.get(&child) {
                Some(branch) => self.nodes.extend_from_slice(branch),
                None => list_branch(child, q_parts, &mut self.nodes),
            }
            if self.nodes.len() - start >= NODES_PER_TURN {
                self.turns.push(start..self.nodes.len());
                start = self.nodes.len();
            }
        }
        if start < self.nodes.len() {
            self.turns.push(start..self.nodes.len());
        }
        self.stale.clear();
        self.is_stale = false;
    }
}

/// Append `part` and what a step reads below it. A drawn part with only drawn
/// parts below it appends nothing.
fn list_branch(part: Entity, q_parts: &PartQuery, nodes: &mut Vec<StepNode>) {
    let Ok((is_drawn, is_collider, is_body, children)) = q_parts.get(part) else {
        return;
    };
    let at = nodes.len();
    nodes.push(StepNode {
        entity: part,
        below: 0,
    });
    for &child in children.into_iter().flatten() {
        list_branch(child, q_parts, nodes);
    }
    let below = nodes.len() - at - 1;
    if below == 0 && is_drawn && !is_collider && !is_body {
        nodes.pop();
    } else {
        nodes[at].below = below;
    }
}

type RootQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Ref<'static, Transform>,
        &'static mut GlobalTransform,
        Ref<'static, TransformTreeChanged>,
    ),
    (With<Children>, Without<ChildOf>),
>;

type NodeQuery<'w, 's> = Query<
    'w,
    's,
    (
        Ref<'static, Transform>,
        &'static mut GlobalTransform,
        Ref<'static, TransformTreeChanged>,
        Option<&'static mut ColliderTransform>,
        Has<RigidBody>,
    ),
    With<ChildOf>,
>;

/// Where a node's children stand: in the world, and in the frame of the body
/// that carries them.
#[derive(Clone, Copy)]
struct Frame {
    world: GlobalTransform,
    body: BodyFrame,
    /// Something above the children changed, so each of them is posed again.
    changed: bool,
}

/// avian composes the children of a hierarchy's root without the root's own
/// pose, and everything below them with their parent's.
#[derive(Clone, Copy)]
enum BodyFrame {
    Root(Vec3),
    Inner(ColliderTransform),
}

impl BodyFrame {
    fn place(&self, local: &Transform, is_body: bool) -> ColliderTransform {
        let scale = match self {
            BodyFrame::Root(scale) => *scale,
            BodyFrame::Inner(frame) => frame.scale,
        } * local.scale;
        if is_body {
            return ColliderTransform { scale, ..default() };
        }
        match self {
            BodyFrame::Root(root) => ColliderTransform {
                translation: root * local.translation,
                rotation: local.rotation,
                scale,
            },
            BodyFrame::Inner(frame) => ColliderTransform {
                translation: frame.transform_point(local.translation),
                rotation: frame.rotation * local.rotation,
                scale,
            },
        }
    }
}

/// avian guesses the [`ColliderTransform`] of a collider that was just
/// attached from poses that can be a step old. Mark its hierarchy, so the walk
/// reaches it although nothing moved.
fn mark_new_colliders(
    q_new: Query<Entity, Added<ColliderTransform>>,
    q_parents: Query<&ChildOf>,
    mut q_trees: Query<&mut TransformTreeChanged>,
) {
    for collider in &q_new {
        for node in core::iter::once(collider).chain(q_parents.iter_ancestors(collider)) {
            if let Ok(mut tree) = q_trees.get_mut(node) {
                tree.set_changed();
            }
        }
    }
}

/// Mark the branches whose list can differ from the one kept.
///
/// A part that loses its [`Mesh3d`], or gets its first [`Transform`] after its
/// parent got it as a child, is not seen here: its list stays as it was until
/// something else in the branch changes.
fn note_changed_branches(
    q_changed: Query<Entity, Or<(Changed<Children>, Added<ColliderMarker>, Added<Position>)>>,
    q_parents: Query<&ChildOf>,
    mut trees: ResMut<StepTrees>,
) {
    for part in &q_changed {
        let mut branch = None;
        let mut root = part;
        while let Ok(child_of) = q_parents.get(root) {
            branch = Some(root);
            root = child_of.parent();
        }
        // A hierarchy without a list gets a whole one when it first moves.
        if let Some(tree) = trees.0.get_mut(&root) {
            tree.is_stale = true;
            tree.stale.extend(branch);
        }
    }
}

/// Some branches of one root, posed by one worker.
struct Branches<'a> {
    root: Entity,
    nodes: &'a [StepNode],
    frame: Frame,
}

fn pose_the_step(
    mut changed: Local<Vec<(Entity, Frame)>>,
    mut trees: ResMut<StepTrees>,
    mut q_roots: RootQuery,
    q_children: Query<&Children>,
    q_parts: PartQuery,
    q_parents: Query<&ChildOf>,
    q_nodes: NodeQuery,
) {
    let trees = &mut trees.0;
    trees.retain(|&root, _| q_roots.contains(root));
    changed.clear();
    for (root, transform, mut world, tree) in &mut q_roots {
        if !tree.is_changed() {
            continue;
        }
        let pose = GlobalTransform::from(*transform);
        let frame = Frame {
            world: pose,
            body: BodyFrame::Root(transform.scale),
            changed: world.set_if_neq(pose) || transform.is_changed(),
        };
        changed.push((root, frame));
    }
    for (root, _) in &changed {
        let tree = trees.entry(*root).or_insert_with(|| StepTree {
            is_stale: true,
            ..default()
        });
        if tree.is_stale {
            let children = q_children.get(*root).map_or(&[][..], |children| children);
            tree.list_again(children, &q_parts);
        }
    }
    let turns: Vec<Branches> = changed
        .iter()
        .flat_map(|&(root, frame)| {
            let tree = &trees[&root];
            tree.turns.iter().map(move |turn| Branches {
                root,
                nodes: &tree.nodes[turn.clone()],
                frame,
            })
        })
        .collect();
    if turns.is_empty() {
        return;
    }

    let next = AtomicUsize::new(0);
    let work = || {
        while let Some(turn) = turns.get(next.fetch_add(1, Ordering::Relaxed)) {
            // SAFETY: `next` gives each turn to one worker, and `turn.root` is
            // a root. A list names each part once.
            unsafe { pose_nodes(turn.root, turn.nodes, turn.frame, &q_parents, &q_nodes) };
        }
    };
    let pool = ComputeTaskPool::get();
    pool.scope(|scope| {
        for _ in 1..pool.thread_num().min(turns.len()) {
            scope.spawn(async { work() });
        }
        work();
    });
}

/// Pose `nodes`, the listed parts below `parent`.
///
/// # Safety
///
/// `parent` is a root or a part this walk reached from one, `nodes` names no
/// entity twice, and no other caller got the same `parent` with one of the
/// same nodes.
unsafe fn pose_nodes(
    parent: Entity,
    mut nodes: &[StepNode],
    frame: Frame,
    q_parents: &Query<&ChildOf>,
    q_nodes: &NodeQuery,
) {
    while let Some((node, rest)) = nodes.split_first() {
        let (below, others) = rest.split_at(node.below);
        nodes = others;
        // A list can still name a part that has moved to another parent.
        if !q_parents
            .get(node.entity)
            .is_ok_and(|child_of| child_of.parent() == parent)
        {
            continue;
        }
        // SAFETY: a part has one parent, and the check above follows that
        // parent up to one root. So only this call reaches the part, although
        // an old list of another hierarchy may name it too.
        let Ok((local, mut world, tree, collider, is_body)) =
            (unsafe { q_nodes.get_unchecked(node.entity) })
        else {
            continue;
        };
        if !frame.changed && !tree.is_changed() {
            continue;
        }

        let pose = frame.world.mul_transform(*local);
        let moved = world.set_if_neq(pose);
        let placed = frame.body.place(&local, is_body);
        if let Some(mut collider) = collider {
            collider.set_if_neq(placed);
        }
        if !below.is_empty() {
            let frame = Frame {
                world: pose,
                body: BodyFrame::Inner(placed),
                changed: frame.changed || moved || local.is_changed(),
            };
            // SAFETY: this call alone reached `node`, and `below` is a part of
            // a list that names no entity twice.
            unsafe { pose_nodes(node.entity, below, frame, q_parents, q_nodes) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::unfinished_integrity_physics_app;

    /// A spinning hull with a scaled mount, a turning gun on it, a nested
    /// body and a drawn plate. Returns the app and the parts in spawn order.
    fn hull_app(ours: bool) -> (App, [Entity; 6]) {
        let mut app = unfinished_integrity_physics_app();
        if ours {
            app.add_plugins(StepPosesPlugin);
        }
        app.finish();
        let world = app.world_mut();
        let at = |x: f32, y: f32, z: f32| {
            Transform::from_xyz(x, y, z).with_rotation(Quat::from_euler(EulerRot::XYZ, x, y, z))
        };
        let hull = world
            .spawn((
                RigidBody::Dynamic,
                at(3.0, -1.0, 2.0),
                LinearVelocity(Vec3::new(4.0, 1.0, -2.0)),
                AngularVelocity(Vec3::new(0.3, 1.1, 0.2)),
            ))
            .id();
        let mount = world
            .spawn((
                ChildOf(hull),
                at(0.5, 1.5, 0.0).with_scale(Vec3::splat(1.5)),
                Collider::cuboid(1.0, 1.0, 1.0),
                ColliderDensity(1.0),
            ))
            .id();
        let joint = world.spawn((ChildOf(mount), at(0.0, 0.7, 0.1))).id();
        let gun = world
            .spawn((
                ChildOf(joint),
                at(0.0, 0.2, 0.9),
                Collider::cuboid(0.2, 0.2, 1.0),
                ColliderDensity(1.0),
            ))
            .id();
        let pod = world
            .spawn((
                ChildOf(hull),
                at(-4.0, 0.0, 0.0),
                RigidBody::Kinematic,
                Collider::sphere(0.5),
            ))
            .id();
        let plate = world
            .spawn((ChildOf(mount), at(0.0, 0.6, 0.0), Mesh3d::default()))
            .id();
        (app, [hull, mount, joint, gun, pod, plate])
    }

    fn poses(app: &App, parts: &[Entity]) -> Vec<(GlobalTransform, Option<ColliderTransform>)> {
        parts
            .iter()
            .map(|&part| {
                let part = app.world().entity(part);
                (
                    *part.get::<GlobalTransform>().unwrap(),
                    part.get::<ColliderTransform>().copied(),
                )
            })
            .collect()
    }

    #[test]
    fn the_walk_poses_a_hull_exactly_as_avian_does() {
        let (mut ours, parts) = hull_app(true);
        let (mut avians, theirs) = hull_app(false);
        for step in 0..40 {
            for (app, parts) in [(&mut ours, &parts), (&mut avians, &theirs)] {
                let world = app.world_mut();
                // The joint turns on some steps only, so the walk also meets
                // hulls with nothing but their own motion to pass down.
                if step % 3 == 0 {
                    let mut joint = world.get_mut::<Transform>(parts[2]).unwrap();
                    joint.rotate_y(0.1);
                }
                if step == 20 {
                    world
                        .entity_mut(parts[2])
                        .insert((Collider::sphere(0.3), ColliderDensity(1.0)));
                }
                app.update();
            }
            assert_eq!(
                poses(&ours, &parts),
                poses(&avians, &theirs),
                "after step {step}"
            );
        }
    }

    #[test]
    fn a_drawn_leaf_waits_for_the_frame_and_a_collider_does_not() {
        let (mut app, parts) = hull_app(true);
        for _ in 0..4 {
            app.update();
        }
        let before = poses(&app, &parts);
        app.world_mut()
            .get_mut::<Transform>(parts[0])
            .unwrap()
            .translation += Vec3::X;
        app.world_mut().run_schedule(FixedPostUpdate);
        let after = poses(&app, &parts);
        assert_ne!(before[3], after[3], "the gun is posed for the step");
        assert_eq!(before[5], after[5], "the plate keeps the drawn pose");
        app.world_mut().run_schedule(PostUpdate);
        assert_ne!(
            before[5],
            poses(&app, &parts)[5],
            "the frame poses the plate"
        );
    }

    /// Parts change parents, come and go while the hull flies.
    #[test]
    fn the_walk_follows_a_hull_that_changes_shape() {
        let (mut ours, parts) = hull_app(true);
        let (mut avians, theirs) = hull_app(false);
        let (mut parts, mut theirs) = (parts.to_vec(), theirs.to_vec());
        for step in 0..60 {
            for (app, parts) in [(&mut ours, &mut parts), (&mut avians, &mut theirs)] {
                let [hull, mount, joint, gun, pod, plate] = parts[..6] else {
                    unreachable!("a hull app starts with six parts");
                };
                let world = app.world_mut();
                match step {
                    // A drawn part gets a collider below it.
                    8 => {
                        let bump = world.spawn((
                            ChildOf(plate),
                            Transform::from_xyz(0.0, 0.3, 0.0),
                            Mesh3d::default(),
                            Collider::sphere(0.1),
                            ColliderDensity(1.0),
                        ));
                        parts.push(bump.id());
                    }
                    // The last child of the joint goes to another branch.
                    16 => {
                        world.entity_mut(gun).insert(ChildOf(mount));
                    }
                    // A whole branch goes under another one, and back.
                    24 => {
                        world.entity_mut(mount).insert(ChildOf(pod));
                    }
                    32 => {
                        world.entity_mut(mount).insert(ChildOf(hull));
                    }
                    40 => {
                        world.entity_mut(joint).insert(ChildOf(gun));
                    }
                    _ => {}
                }
                app.update();
            }
            assert_eq!(
                poses(&ours, &parts),
                poses(&avians, &theirs),
                "after step {step}"
            );
        }
    }

    #[test]
    fn a_plate_with_drawn_decoration_is_not_listed_and_one_with_a_collider_is() {
        let (mut app, [hull, mount, _, _, _, plate]) = hull_app(true);
        let decoration = app
            .world_mut()
            .spawn((ChildOf(plate), Transform::default(), Mesh3d::default()))
            .id();
        for _ in 0..4 {
            app.update();
        }
        let is_listed = |app: &App, part: Entity| {
            app.world().resource::<StepTrees>().0[&hull]
                .nodes
                .iter()
                .any(|node| node.entity == part)
        };
        assert!(is_listed(&app, mount));
        assert!(!is_listed(&app, plate));
        assert!(!is_listed(&app, decoration));

        app.world_mut()
            .entity_mut(decoration)
            .insert(Collider::sphere(0.1));
        app.update();
        app.update();
        assert!(is_listed(&app, plate), "the plate carries a collider");
        assert!(is_listed(&app, decoration));
    }
}
