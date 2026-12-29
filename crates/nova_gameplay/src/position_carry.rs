//! Exact motion for a body far from the world origin.
//!
//! avian keeps a body's [`Position`] in `f32` and adds each step's motion to
//! it once, at the end of the step. A step whose motion along an axis is
//! under half the `f32` quantum of that axis rounds away, and the body does
//! not move. The quantum grows with the distance from the origin: 0.002 u at
//! 25,000 u, 0.0156 u at 190,000 u (a civilization with two stations) and
//! 0.031 u at 400,000 u (where advancement saturates). At 64 Hz, a body at
//! 190,000 u that moves slower than 0.5 u/s along that axis does not move at
//! all, whatever its [`LinearVelocity`] reads. A DOCK final close, an RCS
//! hold and a contact that the solver pushes apart all move that slowly.
//!
//! [`PositionCarryPlugin`] keeps the part of each step's motion that the
//! rounding drops, and adds it to the next step's motion, before the solver
//! runs. Over many steps a body moves exactly as its velocity says, one
//! quantum at a time. The contact and joint constraints read the body's
//! motion from the solver body's delta, so they also see the carried part.
//!
//! A position written outside the solver (a jump, a scripted pose) is a new
//! pose. The carry of that body is dropped.
//!
//! A save keeps each body's physics state past its pose and velocity as a
//! [`FrozenPhysicsBody`]: the carry, the sleep timer, whether the body
//! sleeps and avian's computed mass, centre of mass and inertia. Its thaw
//! also writes the saved pose into `Position` and `Rotation` bit for bit,
//! places the body's colliders, with their scale, pose and bounds in the
//! spatial query tree, before the first fixed tick and holds the saved mass
//! through the first step. Left to avian, a spawned body takes
//! its rotation from the `GlobalTransform` matrix, which rounds it and can
//! flip the quaternion's sign, and its first tick reads a mass that has its
//! colliders at the body's origin. avian's own weighing then sums the
//! colliders in the order they attached, which differs from the order of
//! the saved world, and rounds the sum differently; the loaded world then
//! drifts off the world that was saved. A ray cast in the first tick, such as
//! a mining beam's, would read colliders avian had not yet scaled or posed,
//! with their bounds from the spawn: a beam held on a rock missed it.

use avian3d::{
    collider_tree::{ColliderTreeProxyKey, ColliderTreeType, ColliderTrees},
    collision::collider::{collider_transform::ColliderTransform, EnlargedAabb},
    dynamics::{
        rigid_body::mass_properties::MassPropertySystems,
        solver::{
            apply_joint_graph_changes,
            islands::{BodyIslandNode, SleepBody},
            solver_body::{SolverBodies, SolverBodyIndex},
        },
    },
    math::SymmetricTensor,
    prelude::*,
    schedule::LastPhysicsTick,
};
use bevy::{
    ecs::{change_detection::DetectChangesMut, relationship::RelationshipTarget},
    platform::collections::HashMap,
    prelude::*,
};

/// The position carry plugin.
pub mod prelude {
    pub use super::{
        rounded_away, FrozenMass, FrozenPhysicsBody, PositionCarry, PositionCarryPlugin,
        PriorColliderQueries, PriorColliderQuery, PriorColliderScale,
    };
}

/// Carries the motion that `f32` rounding drops from one physics step to the
/// next, for every rigid body. Add it after `PhysicsPlugins`.
pub struct PositionCarryPlugin;

impl Plugin for PositionCarryPlugin {
    fn build(&self, app: &mut App) {
        app.register_required_components::<RigidBody, PositionCarry>();
        app.add_observer(place_own_collider);
        app.add_systems(
            PhysicsSchedule,
            (
                carry_into_the_step
                    .after(SolverSystems::PrepareSolverBodies)
                    .before(SolverSystems::PrepareJoints),
                carry_out_of_the_step
                    .after(SolverSystems::Finalize)
                    .before(SolverSystems::StoreContactImpulses),
                sleep_thawed_bodies
                    .after(apply_joint_graph_changes)
                    .before(SolverSystems::PrepareSolverBodies),
            )
                .in_set(PhysicsStepSystems::Solver),
        );
        // After avian weighs the body again for its new colliders, in the
        // schedule `PhysicsPlugins` runs in.
        app.add_systems(
            FixedPostUpdate,
            restore_thawed_mass
                .in_set(PhysicsSystems::Prepare)
                .after(MassPropertySystems::UpdateComputedMassProperties),
        );
        app.add_systems(
            FixedFirst,
            (
                place_thawed_colliders,
                settle_thawed_colliders,
                restore_prior_collider_queries.run_if(resource_exists::<PriorColliderQueries>),
                weigh_thawed_bodies,
                restore_thawed_sleep,
            )
                .chain(),
        );
    }
}

/// The motion a body's last step lost to `f32` rounding, and the pose the
/// step started from.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Reflect)]
#[reflect(Component)]
pub struct PositionCarry {
    /// The motion the last step dropped, engine units. Each axis is at most
    /// half that axis's quantum at the body's position.
    pub remainder: Vec3,
    /// The position the solver wrote at the end of the last step. A different
    /// [`Position`] at the next step was written by someone else.
    written: Vec3,
    /// The position at the start of the running step.
    start: Vec3,
    /// The rotation at the start of the running step.
    start_rotation: Rotation,
    /// The step's start was kept for this body: the solver moves it this
    /// step.
    in_step: bool,
}

impl PositionCarry {
    /// The motion the next step adds to a body now at `position`: none when
    /// someone else wrote the position since the last step.
    pub fn pending(&self, position: Vec3) -> Vec3 {
        if position == self.written {
            self.remainder
        } else {
            Vec3::ZERO
        }
    }

    /// The carry of a body thawed at `position` and `rotation` with
    /// `remainder` still to move: the next step adds it, as it would have in
    /// the saved world. A body at rest started its last step where it is.
    fn thawed(remainder: Vec3, position: Vec3, rotation: Quat) -> Self {
        Self {
            remainder,
            written: position,
            start: position,
            start_rotation: Rotation(rotation),
            in_step: false,
        }
    }
}

/// A rigid body's physics state past its pose and velocity, as a save keeps
/// it. Every saved body record carries one, so a Load plays its next step as
/// the saved world would have.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenPhysicsBody {
    /// [`PositionCarry::remainder`]: the motion the last step rounded away,
    /// engine units.
    pub carry: Vec3,
    /// avian's [`SleepTimer`], seconds the body has been still.
    pub still_for: f32,
    /// Whether the body sleeps ([`Sleeping`]).
    pub asleep: bool,
    /// avian's computed mass properties.
    pub mass: FrozenMass,
}

/// avian's computed mass properties of a body, as a save keeps them.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenMass {
    /// [`ComputedMass::inverse`], per kilogram.
    pub inverse_mass: f32,
    /// [`ComputedCenterOfMass`], body frame, engine units.
    pub center_of_mass: Vec3,
    /// [`ComputedAngularInertia::inverse_tensor`]: `m00`, `m01`, `m02`,
    /// `m11`, `m12`, `m22`.
    pub inverse_inertia: [f32; 6],
}

impl FrozenMass {
    fn of(body: EntityRef) -> Self {
        let mass = body
            .get::<ComputedMass>()
            .expect("avian requires a computed mass on a rigid body");
        let center = body
            .get::<ComputedCenterOfMass>()
            .expect("avian requires a computed centre of mass on a rigid body");
        let inertia = body
            .get::<ComputedAngularInertia>()
            .expect("avian requires a computed inertia on a rigid body")
            .inverse_tensor();
        Self {
            inverse_mass: mass.inverse(),
            center_of_mass: center.0,
            inverse_inertia: [
                inertia.m00,
                inertia.m01,
                inertia.m02,
                inertia.m11,
                inertia.m12,
                inertia.m22,
            ],
        }
    }

    fn components(self) -> (ComputedMass, ComputedCenterOfMass, ComputedAngularInertia) {
        let [m00, m01, m02, m11, m12, m22] = self.inverse_inertia;
        (
            ComputedMass::from_inverse(self.inverse_mass),
            ComputedCenterOfMass(self.center_of_mass),
            ComputedAngularInertia::from_inverse_tensor(SymmetricTensor::new(
                m00, m01, m02, m11, m12, m22,
            )),
        )
    }
}

impl FrozenPhysicsBody {
    /// The physics state of `body`, or `None` for a body avian does not
    /// simulate (no [`RigidBody`]).
    ///
    /// A body thawed since the last physics step reads as its thawed record
    /// where the step has yet to put it back: a save made between a Load
    /// and the first step writes what the Load read, not avian's weighing
    /// of the new colliders or the awake state of a body not yet asleep.
    pub fn of(body: EntityRef) -> Option<Self> {
        let thawed = body.get::<ThawedSleep>();
        body.contains::<RigidBody>().then(|| Self {
            carry: body
                .get::<PositionCarry>()
                .map_or(Vec3::ZERO, |carry| carry.remainder),
            still_for: thawed
                .and_then(|sleep| sleep.still_for)
                .or_else(|| body.get::<SleepTimer>().map(|timer| timer.0))
                .unwrap_or(0.0),
            asleep: thawed.map_or_else(|| body.contains::<Sleeping>(), |sleep| sleep.asleep),
            mass: body
                .get::<ThawedMass>()
                .map_or_else(|| FrozenMass::of(body), |ThawedMass(saved)| *saved),
        })
    }

    /// Thaw onto a body spawned with its saved `Transform`, which holds
    /// avian's pose, after its rigid body is in place: that pose as
    /// `Position` and `Rotation` bit for bit, the `Transform` avian's
    /// writeback gives it, the carry, the sleep state and the mass. The first
    /// fixed tick places the body's colliders, puts its mass and its sleep
    /// back before any fixed system reads them, and holds the mass through
    /// the first step.
    pub fn thaw(self) -> impl EntityCommand {
        move |mut body: EntityWorldMut| {
            let Some(&saved) = body.get::<Transform>() else {
                return;
            };
            let (position, rotation) = (saved.translation, saved.rotation);
            let transform = written_back(&body, saved);
            body.insert((
                Position(position),
                Rotation(rotation),
                transform,
                PositionCarry::thawed(self.carry, position, rotation),
                ThawedSleep {
                    still_for: Some(self.still_for),
                    asleep: self.asleep,
                },
                ThawedMass(self.mass),
            ));
        }
    }
}

/// The `Transform` avian's writeback gives a child body at the pose
/// `saved` holds: the pose put through the parent's frame, as avian's
/// `position_to_transform` computes it. The round trip through the matrix
/// rounds the rotation and can flip its sign, and the saved world's
/// `Transform` carries that rounding; readers of the `Transform` and the
/// `GlobalTransform` see it.
fn written_back(body: &EntityWorldMut, saved: Transform) -> Transform {
    let Some(parent) = body.get::<ChildOf>().map(ChildOf::parent) else {
        return saved;
    };
    let world = body.world();
    let Some(global) = world.get::<GlobalTransform>(parent) else {
        return saved;
    };
    let parent_transform = global.compute_transform();
    let parent_position = world
        .get::<Position>(parent)
        .map_or(parent_transform.translation, |position| position.0);
    let parent_rotation = world
        .get::<Rotation>(parent)
        .map_or(parent_transform.rotation, |rotation| rotation.0);
    let parent = GlobalTransform::from(
        Transform::from_translation(parent_position)
            .with_rotation(parent_rotation)
            .with_scale(parent_transform.scale),
    );
    let local = GlobalTransform::from(
        Transform::from_translation(saved.translation).with_rotation(saved.rotation),
    )
    .reparented_to(&parent);
    Transform {
        translation: local.translation,
        rotation: local.rotation,
        scale: saved.scale,
    }
}

/// A thawed body's saved mass, held until avian has weighed the body for its
/// first step.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct ThawedMass(FrozenMass);

/// A thawed body's sleep state, held until its first physics step.
#[derive(Component, Clone, Copy, Debug)]
struct ThawedSleep {
    /// The saved [`SleepTimer`], until a pass has put it back.
    still_for: Option<f32>,
    asleep: bool,
}

/// Place a body's own collider at the body itself. avian works the placement
/// out from the body's global pose and its inverse, so it kept a rounding of
/// the pose the body had when the collider attached, which a Load cannot
/// repeat.
fn place_own_collider(
    attached: On<Insert<ColliderOf>>,
    mut q_collider: Query<(&ColliderOf, &mut ColliderTransform)>,
) {
    if let Ok((collider_of, mut placed)) = q_collider.get_mut(attached.entity) {
        if collider_of.body == attached.entity {
            placed.set_if_neq(ColliderTransform::default());
        }
    }
}

/// Place each collider of a thawed body in the body's frame, as avian's
/// collider transform pass would, before the first fixed tick reads the body.
///
/// avian weighs a body when its colliders attach, with each collider still at
/// the body's origin, and places the colliders only in the physics step, after
/// `FixedUpdate`. A loaded ship's first tick then read a wrong mass and centre
/// of mass, and flew that tick on another thrust authority and hull radius
/// than the saved world. The same arithmetic as avian keeps the two equal bit
/// for bit, down to the sign of a zero: avian copies the pose of a root
/// body's direct child as it stands and composes only below it, so an
/// identity product here turned a saved `-0.0` into `0.0`. The write
/// compares bits, not values: a spawn can place a collider at `0.0` where
/// the frame product reads `-0.0`, which `==` takes as equal, and avian
/// then keeps the spawn's sign where the saved world kept the product's.
fn place_thawed_colliders(
    q_thawed: Query<(&Transform, Option<&ChildOf>, &Children), With<ThawedSleep>>,
    q_parent: Query<&Transform>,
    q_node: Query<(&Transform, Option<&Children>, Has<RigidBody>)>,
    mut q_collider: Query<&mut ColliderTransform>,
) {
    /// How a frame places its children: avian's `propagate_collider_transforms`
    /// for the children of a hierarchy root, and its recursion below that.
    #[derive(Clone, Copy)]
    enum Frame {
        Root(Vec3),
        Inner(ColliderTransform),
    }
    fn bits(at: &ColliderTransform) -> [u32; 10] {
        let [x, y, z] = at.translation.to_array();
        let [i, j, k, w] = at.rotation.to_array();
        let [a, b, c] = at.scale.to_array();
        [x, y, z, i, j, k, w, a, b, c].map(f32::to_bits)
    }
    fn place(
        frame: Frame,
        children: &Children,
        q_node: &Query<(&Transform, Option<&Children>, Has<RigidBody>)>,
        q_collider: &mut Query<&mut ColliderTransform>,
    ) {
        for &child in children {
            let Ok((transform, grandchildren, is_body)) = q_node.get(child) else {
                continue;
            };
            if is_body {
                continue;
            }
            let local = ColliderTransform::from(*transform);
            let placed = match frame {
                Frame::Root(scale) => ColliderTransform {
                    translation: scale * local.translation,
                    rotation: local.rotation,
                    scale: scale * local.scale,
                },
                Frame::Inner(frame) => ColliderTransform {
                    translation: frame.transform_point(local.translation),
                    rotation: frame.rotation * local.rotation,
                    scale: frame.scale * local.scale,
                },
            };
            if let Ok(mut collider) = q_collider.get_mut(child) {
                if bits(&collider) != bits(&placed) {
                    *collider = placed;
                }
            }
            if let Some(grandchildren) = grandchildren {
                place(Frame::Inner(placed), grandchildren, q_node, q_collider);
            }
        }
    }
    for (transform, parent, children) in &q_thawed {
        let frame = match parent.and_then(|parent| q_parent.get(parent.parent()).ok()) {
            None => Frame::Root(transform.scale),
            Some(parent) => Frame::Inner(ColliderTransform {
                scale: parent.scale * transform.scale,
                ..default()
            }),
        };
        place(frame, children, &q_node, &mut q_collider);
    }
}

/// Settle colliders at ordinary thaw, before `FixedUpdate` can query them.
/// Avian attaches a proxy before it knows the child's final scale and pose.
/// Load then replaces the settled pose and proxy with their prior query state:
/// the last solver step advanced the body, but not the child collider.
#[expect(
    clippy::type_complexity,
    reason = "a collider's shape, pose, bounds and tree proxy are settled together"
)]
fn settle_thawed_colliders(
    q_thawed: Query<
        (&Position, &Rotation, &RigidBodyColliders),
        (With<ThawedSleep>, With<RigidBody>),
    >,
    mut q_children: Query<
        (
            &ColliderTransform,
            &mut Collider,
            &mut Position,
            &mut Rotation,
            &mut ColliderAabb,
            &mut EnlargedAabb,
            &mut ColliderAabbMargin,
            Option<&CollisionMargin>,
            &ColliderTreeProxyKey,
        ),
        (Without<RigidBody>, Without<ColliderDisabled>),
    >,
    mut q_roots: Query<
        (
            &Collider,
            &Position,
            &Rotation,
            &mut ColliderAabb,
            &mut EnlargedAabb,
            &mut ColliderAabbMargin,
            Option<&CollisionMargin>,
            &ColliderTreeProxyKey,
        ),
        (
            With<ThawedSleep>,
            With<RigidBody>,
            Without<ColliderDisabled>,
        ),
    >,
    mut trees: ResMut<ColliderTrees>,
    narrow_phase: Res<NarrowPhaseConfig>,
    length_unit: Res<PhysicsLengthUnit>,
) {
    let tolerance = length_unit.0 * narrow_phase.contact_tolerance;
    let mut bound = |collider: &Collider,
                     (position, rotation): (Vec3, Rotation),
                     (mut aabb, mut enlarged, mut margin): (
        Mut<ColliderAabb>,
        Mut<EnlargedAabb>,
        Mut<ColliderAabbMargin>,
    ),
                     collision_margin: Option<&CollisionMargin>,
                     key: ColliderTreeProxyKey| {
        let growth = tolerance + collision_margin.map_or(0.0, |margin| margin.0);
        *aabb = collider.aabb(position, rotation, growth);
        *margin =
            ColliderAabbMargin::from_bounding_radius(collider.bounding_radius(), length_unit.0);
        let grow_by = match key.tree_type() {
            ColliderTreeType::Dynamic | ColliderTreeType::Kinematic => margin.0,
            ColliderTreeType::Static | ColliderTreeType::Standalone => tolerance,
        };
        if enlarged.update(&aabb, grow_by) {
            let tree = trees.tree_for_type_mut(key.tree_type());
            tree.bvh.init_primitives_to_nodes_if_uninit();
            tree.resize_proxy_aabb(key.id(), enlarged.get().into());
        }
    };
    for (&body_position, &body_rotation, colliders) in &q_thawed {
        for collider in colliders {
            if let Ok((shape, position, rotation, aabb, enlarged, margin, collision_margin, key)) =
                q_roots.get_mut(collider)
            {
                bound(
                    shape,
                    (position.0, *rotation),
                    (aabb, enlarged, margin),
                    collision_margin,
                    *key,
                );
                continue;
            }
            let Ok((
                placed,
                mut shape,
                mut position,
                mut rotation,
                aabb,
                enlarged,
                margin,
                collision_margin,
                key,
            )) = q_children.get_mut(collider)
            else {
                continue;
            };
            if placed.scale != shape.scale() {
                shape.set_scale(placed.scale, 10);
            }
            position.set_if_neq(Position(
                body_position.0 + body_rotation * placed.translation,
            ));
            rotation.set_if_neq(Rotation((body_rotation.0 * placed.rotation).normalize()));
            bound(
                &shape,
                (position.0, *rotation),
                (aabb, enlarged, margin),
                collision_margin,
                *key,
            );
        }
    }
}

/// The child collider state a query reads before the next physics sync.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct PriorColliderQuery {
    /// World-space position Avian's query actually uses.
    pub position: Vec3,
    /// Exact Avian rotation, not reconstructed from a render transform.
    pub rotation: Quat,
    /// A shape scale is usually rebuilt from placement; pending scale changes
    /// can leave a different scale in the query shape.
    pub scale: PriorColliderScale,
    /// Bounds of the actual query-tree leaf, including its retained padding.
    pub proxy_min: Vec3,
    /// Bounds of the actual query-tree leaf, including its retained padding.
    pub proxy_max: Vec3,
}

/// The scale used by the prior query, relative to rebuilt collider placement.
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum PriorColliderScale {
    /// The rebuilt placement determines the effective shape scale.
    Placed,
    /// The query shape still had this scale before the pending scale sync.
    Exact(Vec3),
}

/// Validated live targets for one Load's first fixed tick, with a prepared
/// scaled shape only for colliders whose query scale differs from placement.
/// The colliders of one body come in the order they attached to it in the saved
/// world.
#[derive(Resource, Debug)]
pub struct PriorColliderQueries(pub Vec<(Entity, PriorColliderQuery, Option<Collider>)>);

// Use the rebuilt shape; only the query pose and historical proxy envelope
// differ. Avian takes the child pose back at its normal next physics sync.
fn restore_prior_collider_queries(world: &mut World) {
    let rows = world.remove_resource::<PriorColliderQueries>().unwrap();
    let tolerance = world.resource::<PhysicsLengthUnit>().0
        * world.resource::<NarrowPhaseConfig>().contact_tolerance;
    restore_attach_order(world, rows.0.iter().map(|(collider, ..)| *collider));
    for (entity, row, scaled) in rows.0 {
        let mut collider = world.entity_mut(entity);
        if let Some(scaled) = scaled {
            *collider.get_mut::<Collider>().unwrap() = scaled;
        }
        let collision_margin = collider
            .get::<CollisionMargin>()
            .map_or(0.0, |margin| margin.0);
        let key = *collider.get::<ColliderTreeProxyKey>().unwrap();
        let shape = collider.get::<Collider>().unwrap();
        let tight = shape.aabb(row.position, row.rotation, tolerance + collision_margin);
        let envelope = ColliderAabb {
            min: row.proxy_min,
            max: row.proxy_max,
        };
        collider.insert((
            Position(row.position),
            Rotation(row.rotation),
            tight,
            EnlargedAabb::new(envelope),
        ));
        let mut trees = world.resource_mut::<ColliderTrees>();
        let tree = trees.tree_for_type_mut(key.tree_type());
        tree.bvh.init_primitives_to_nodes_if_uninit();
        tree.resize_proxy_aabb(key.id(), envelope.into());
    }
}

/// Put the collider list of each body in the order of `colliders`. avian wakes
/// and rests a body's contacts in list order, and the order of the active
/// contacts is the order the solver takes them in. A collider that `colliders`
/// does not name goes first: it is the body's own, which attaches with the body.
fn restore_attach_order(world: &mut World, colliders: impl Iterator<Item = Entity>) {
    let mut order: HashMap<Entity, HashMap<Entity, usize>> = HashMap::default();
    for collider in colliders {
        if let Some(of) = world.get::<ColliderOf>(collider) {
            let attached = order.entry(of.body).or_default();
            attached.insert(collider, attached.len());
        }
    }
    for (body, attached) in order {
        if let Some(mut list) = world.get_mut::<RigidBodyColliders>(body) {
            list.collection_mut_risky()
                .sort_by_key(|collider| attached.get(collider).copied());
        }
    }
}

/// Put each thawed body's saved mass back, before the first fixed tick
/// reads it.
fn weigh_thawed_bodies(
    mut q_thawed: Query<
        (
            &ThawedMass,
            &mut ComputedMass,
            &mut ComputedCenterOfMass,
            &mut ComputedAngularInertia,
        ),
        With<ThawedSleep>,
    >,
) {
    for (ThawedMass(saved), mut mass, mut center, mut inertia) in &mut q_thawed {
        (*mass, *center, *inertia) = saved.components();
    }
}

/// Put each thawed body's saved mass back over the weighing avian gave it in
/// its first step, for its new colliders.
fn restore_thawed_mass(
    mut commands: Commands,
    mut q_thawed: Query<(
        Entity,
        &ThawedMass,
        &mut ComputedMass,
        &mut ComputedCenterOfMass,
        &mut ComputedAngularInertia,
    )>,
) {
    for (entity, ThawedMass(saved), mut mass, mut center, mut inertia) in &mut q_thawed {
        (*mass, *center, *inertia) = saved.components();
        commands.entity(entity).remove::<ThawedMass>();
    }
}

/// Put back each thawed body's sleep timer, where avian has given it one,
/// and date its pose and velocity writes to the last step when it slept in
/// the saved world, before any fixed system of the tick runs.
///
/// The timer goes back first: a force a fixed system applies in the tick
/// resets it, as in the saved world. avian wakes a sleeping body whose pose
/// or velocity changed since the last step, and a thaw writes both, so the
/// writes are dated to the last step: in the saved world they are the state
/// that step left. A fixed system that moves the body later in the tick
/// wakes it, as in the saved world.
fn restore_thawed_sleep(
    last_step: Res<LastPhysicsTick>,
    mut q_thawed: Query<(
        &mut ThawedSleep,
        Option<&mut SleepTimer>,
        &mut Position,
        &mut Rotation,
        &mut LinearVelocity,
        &mut AngularVelocity,
    )>,
) {
    let last_step = last_step.0;
    for (mut sleep, timer, mut position, mut rotation, mut linear, mut angular) in &mut q_thawed {
        if let (Some(still_for), Some(mut timer)) = (sleep.still_for, timer) {
            timer.0 = still_for;
            timer.set_last_changed(last_step);
            sleep.still_for = None;
        }
        if !sleep.asleep {
            continue;
        }
        position.set_last_changed(last_step);
        rotation.set_last_changed(last_step);
        linear.set_last_changed(last_step);
        angular.set_last_changed(last_step);
    }
}

/// Put back the sleep timer of each thawed body that had none before its
/// first step, and put a body that slept back to sleep, after the step has
/// found its contacts and before the solver moves a body.
///
/// avian gives a body thawed since the last step its solver slot, island
/// and [`SleepTimer`] in the step, when [`restore_thawed_sleep`] has run.
/// The saved world's sleeping bodies keep their touching contacts in one
/// sleeping island; a thaw brings them back with no contacts, and avian
/// wakes a sleeping island that a new touching contact joins. So the body
/// stays awake until the narrow phase and the island pass have joined its
/// contacts, and then sleeps with them, as it slept in the saved world. The
/// timer write is dated to the last step, as [`restore_thawed_sleep`] dates
/// the pose.
///
/// When the step put the saved contacts back
/// ([`crate::contact_carry::CarriedContacts`]), every pair already sleeps or
/// wakes as it did in the saved world. Putting a body to sleep would move
/// its awake pairs to the sleeping list and drop their constraints, so the
/// awake pairs read as asleep while the bodies go to sleep.
fn sleep_thawed_bodies(world: &mut World) {
    let restored = crate::contact_carry::take_restored_mark(world);
    if restored {
        crate::contact_carry::mask_awake_pairs(world, true);
    }
    sleep_thawed(world);
    if restored {
        crate::contact_carry::mask_awake_pairs(world, false);
    }
}

fn sleep_thawed(world: &mut World) {
    let last_step = world.resource::<LastPhysicsTick>().0;
    let thawed: Vec<(Entity, ThawedSleep)> = world
        .query::<(Entity, &ThawedSleep)>()
        .iter(world)
        .map(|(entity, sleep)| (entity, *sleep))
        .collect();
    for (entity, sleep) in thawed {
        let mut body = world.entity_mut(entity);
        body.remove::<ThawedSleep>();
        if let (Some(still_for), Some(mut timer)) = (sleep.still_for, body.get_mut::<SleepTimer>())
        {
            timer.0 = still_for;
            timer.set_last_changed(last_step);
        }
        // A body avian gives no island never sleeps.
        if !(sleep.asleep && body.contains::<BodyIslandNode>()) {
            continue;
        }
        if let Err(error) = SleepBody(entity).apply(world) {
            error!("sleep_thawed_bodies: {error}");
        }
    }
}

/// Add each body's carried motion to its solver body before the solver runs,
/// and keep the pose the step starts from. A body whose position was written
/// since the last step drops its carry.
fn carry_into_the_step(
    mut solver_bodies: ResMut<SolverBodies>,
    mut q_bodies: Query<(
        Entity,
        &SolverBodyIndex,
        &Position,
        &Rotation,
        &mut PositionCarry,
    )>,
) {
    for (entity, index, position, rotation, mut carry) in &mut q_bodies {
        // A body that fell asleep keeps its index until avian's commands
        // remove it, and another body may hold that slot by then.
        if solver_bodies.get_entity(*index) != Some(entity) {
            continue;
        }
        let Some(body) = solver_bodies.get_mut(*index) else {
            continue;
        };
        if position.0 != carry.written {
            carry.remainder = Vec3::ZERO;
        }
        carry.start = position.0;
        carry.start_rotation = *rotation;
        carry.in_step = true;
        body.delta_position += carry.remainder;
    }
}

/// Keep the motion the solver's write-back rounded away. The write-back adds
/// the solver body's delta and the shift of the centre of mass under the
/// step's rotation to the position (avian3d 0.8 `writeback_solver_bodies`);
/// the same sum, less the position's actual change, is the remainder. Far
/// out the two positions lie within a factor of two of each other, so their
/// difference is exact. [`rounded_away`] drops a remainder past one quantum,
/// so the carry never moves a body by more than rounding.
fn carry_out_of_the_step(
    solver_bodies: Res<SolverBodies>,
    mut q_bodies: Query<(
        Entity,
        &SolverBodyIndex,
        &Position,
        &Rotation,
        &ComputedCenterOfMass,
        &mut PositionCarry,
    )>,
) {
    for (entity, index, position, rotation, center_of_mass, mut carry) in &mut q_bodies {
        if !std::mem::take(&mut carry.in_step) || solver_bodies.get_entity(*index) != Some(entity) {
            continue;
        }
        let Some(body) = solver_bodies.get(*index) else {
            continue;
        };
        let old_world_com = carry.start_rotation * center_of_mass.0;
        let new_world_com = *rotation * center_of_mass.0;
        let motion = body.delta_position + (old_world_com - new_world_com);
        carry.remainder = rounded_away(motion, carry.start, position.0);
        carry.written = position.0;
        // Between steps the start is the pose this step wrote, so a body
        // that sleeps after a move does not keep the pose it moved from: a
        // thaw builds the carry from the saved pose
        // ([`PositionCarry::thawed`]).
        carry.start = position.0;
        carry.start_rotation = *rotation;
    }
}

/// The part of a step's `motion` that the `f32` write-back rounded away
/// when it moved a body from `start` to `end`: what the next step carries.
/// A remainder past one quantum on an axis is no rounding (the step did not
/// move the body as its motion says), and that axis carries nothing. A
/// mirror of the step, such as the flight prediction, carries with it.
pub fn rounded_away(motion: Vec3, start: Vec3, end: Vec3) -> Vec3 {
    let remainder = motion - (end - start);
    let quantum = end.abs() * f32::EPSILON;
    Vec3::select(remainder.abs().cmple(quantum), remainder, Vec3::ZERO)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{integrity_physics_app, settle};

    /// How far a body at `at` moving at `velocity` travels in `ticks`
    /// updates.
    fn crawl(at: Vec3, velocity: Vec3, ticks: usize) -> Vec3 {
        let mut app = integrity_physics_app();
        let body = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::from_translation(at),
                Collider::cuboid(1.0, 1.0, 1.0),
            ))
            .id();
        settle(&mut app);
        app.world_mut()
            .entity_mut(body)
            .insert((Position(at), LinearVelocity(velocity)));
        for _ in 0..ticks {
            app.update();
        }
        app.world().get::<Position>(body).unwrap().0 - at
    }

    /// At 190,000 u the `f32` quantum is 0.0156 u. A 0.2 u/s crawl moves
    /// 0.0031 u per 64 Hz step, under half the quantum, and without the
    /// carry the body never moves. With it, the body covers the distance its
    /// velocity says, to within one quantum.
    #[test]
    fn a_slow_body_far_from_the_origin_moves_as_its_velocity_says() {
        let at = Vec3::new(0.0, 190_000.0, 0.0);
        let quantum = f32::from_bits(at.y.to_bits() + 1) - at.y;
        let velocity = Vec3::new(0.0, -0.2, 0.0);
        assert!(
            (velocity.y / 64.0).abs() < quantum / 2.0,
            "the step is under half the quantum"
        );
        let moved = crawl(at, velocity, 600);
        let expected = velocity * 10.0;
        assert!(
            (moved - expected).length() <= quantum,
            "moved {moved:?} in 10 s, expected {expected:?} within {quantum}"
        );
    }

    /// Two bodies that slept touching thaw asleep and stay asleep: the
    /// thaw's first step finds their contact before it puts them to sleep,
    /// so the new contact wakes nothing, and each keeps its saved timer.
    #[test]
    fn a_touching_pair_that_slept_thaws_asleep() {
        let mut app = integrity_physics_app();
        let poses = [Vec3::ZERO, Vec3::new(2.0, 0.0, 0.0)];
        let spawn = |app: &mut App, at: Vec3| {
            app.world_mut()
                .spawn((
                    RigidBody::Dynamic,
                    Transform::from_translation(at),
                    Collider::cuboid(2.0, 2.0, 2.0),
                ))
                .id()
        };
        let pair = poses.map(|at| spawn(&mut app, at));
        for _ in 0..120 {
            app.update();
        }
        let touching = |app: &App, [a, b]: [Entity; 2]| {
            app.world()
                .resource::<ContactGraph>()
                .get(a, b)
                .is_some_and(|(_, pair)| pair.is_touching())
        };
        assert!(
            pair.iter()
                .all(|&body| app.world().get::<Sleeping>(body).is_some()),
            "the pair falls asleep"
        );
        assert!(touching(&app, pair), "the pair sleeps touching");
        let saved = pair.map(|body| {
            let world = app.world();
            (
                *world.get::<Transform>(body).unwrap(),
                FrozenPhysicsBody::of(world.entity(body)).unwrap(),
            )
        });
        for body in pair {
            app.world_mut().despawn(body);
        }
        let thawed = saved.map(|(transform, physics)| {
            let body = spawn(&mut app, transform.translation);
            app.world_mut()
                .commands()
                .entity(body)
                .queue(physics.thaw());
            app.world_mut().flush();
            body
        });
        for _ in 0..3 {
            app.update();
        }
        assert!(touching(&app, thawed), "the thawed pair touches again");
        for (body, (_, physics)) in thawed.into_iter().zip(saved) {
            assert!(
                app.world().get::<Sleeping>(body).is_some(),
                "a thawed body that slept stays asleep"
            );
            assert_eq!(
                app.world().get::<SleepTimer>(body).unwrap().0,
                physics.still_for
            );
        }
    }

    /// A ray cast in a thawed body's first tick finds its scaled child
    /// collider where the saved world had it: a mining beam held on a loaded
    /// rock reads the same hit as the world that never exited.
    #[test]
    fn a_first_tick_ray_finds_a_thawed_scaled_collider() {
        #[derive(Resource, Default)]
        struct Hits(Vec<Option<f32>>);
        let mut app = integrity_physics_app();
        app.init_resource::<Hits>();
        let pose = Transform::from_xyz(40.0, -12.0, 7.0).with_rotation(Quat::from_rotation_y(0.6));
        let local = Transform::from_xyz(0.0, 0.0, 3.0).with_scale(Vec3::splat(4.0));
        let target = pose.transform_point(local.translation);
        let origin = target - Vec3::X * 20.0;
        app.add_systems(
            FixedUpdate,
            move |spatial: SpatialQuery, mut hits: ResMut<Hits>| {
                let hit =
                    spatial.cast_ray(origin, Dir3::X, 40.0, true, &SpatialQueryFilter::default());
                hits.0.push(hit.map(|hit| hit.distance));
            },
        );
        let spawn = |app: &mut App, pose: Transform| {
            app.world_mut()
                .spawn((RigidBody::Dynamic, pose))
                .with_child((Collider::sphere(1.0), local))
                .id()
        };
        let body = spawn(&mut app, pose);
        settle(&mut app);
        let saved = *app.world().resource::<Hits>().0.last().unwrap();
        assert!(
            saved.is_some_and(|distance| (distance - 16.0).abs() < 1e-3),
            "the settled ray meets the scaled sphere: {saved:?}"
        );
        let frozen = {
            let world = app.world();
            (
                *world.get::<Transform>(body).unwrap(),
                FrozenPhysicsBody::of(world.entity(body)).unwrap(),
            )
        };
        app.world_mut().entity_mut(body).despawn();

        let thawed = spawn(&mut app, frozen.0);
        app.world_mut()
            .commands()
            .entity(thawed)
            .queue(frozen.1.thaw());
        app.world_mut().flush();
        app.world_mut().resource_mut::<Hits>().0.clear();
        app.update();
        assert_eq!(app.world().resource::<Hits>().0.first(), Some(&saved));
    }

    /// A position written outside the solver drops the carry: the body
    /// starts again from exactly the written pose.
    #[test]
    fn a_written_position_drops_the_carry() {
        let mut app = integrity_physics_app();
        let at = Vec3::new(0.0, 190_000.0, 0.0);
        let body = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::from_translation(at),
                Collider::cuboid(1.0, 1.0, 1.0),
                LinearVelocity(Vec3::new(0.0, 0.1, 0.0)),
            ))
            .id();
        for _ in 0..30 {
            app.update();
        }
        assert_ne!(
            app.world().get::<PositionCarry>(body).unwrap().remainder,
            Vec3::ZERO,
            "a crawl far out carries motion"
        );
        app.world_mut()
            .entity_mut(body)
            .insert((Position(at), LinearVelocity::ZERO));
        app.update();
        assert_eq!(app.world().get::<Position>(body).unwrap().0, at);
        assert_eq!(
            app.world().get::<PositionCarry>(body).unwrap().remainder,
            Vec3::ZERO
        );
    }
}
