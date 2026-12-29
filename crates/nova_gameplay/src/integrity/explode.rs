//! The visual side of destruction: a destroyed [`ExplodableEntity`] DETACHES.
//! It stops being part of its parent, becomes a body of its own carrying the
//! art and the collider it already had, takes a kick and a spin, and despawns
//! on a timer. Reacts to the destruction events fired by the integrity glue
//! rather than deciding when something dies.
//!
//! # Nothing computes geometry when something dies
//!
//! A death moves entities and clones a collider handle. That is the whole
//! mechanism, and it is why this module has no fragment budget and no spawn
//! queue: there is nothing left to ration.
//!
//! What was here instead was a random-plane slicer, and it was both the largest
//! single item in the death frame and wrong three ways at once - every plane
//! passed through the WORLD ORIGIN at every recursion level, so a piece sitting
//! off to one side was cut by a plane outside itself and came back as a sliver
//! or as an uncut lump flying nowhere, and it drew from the thread RNG, so no
//! two deaths were alike. Fixing it would have cost the same milliseconds.
//!
//! # The finale is decided ONCE
//!
//! Destructibility is SEMANTIC - it is [`ExplodableEntity`] plus a destroy
//! marker, and never where a `Mesh3d` happens to sit. A section carries health,
//! a collider and the marker on a gameplay root while its art hangs off
//! `SectionRenderOf` descendants under a gltf `WorldAssetRoot`, so anything
//! gated on `Mesh3d` at the gameplay entity found nothing on every section ever
//! shipped. Detaching asks about neither: the children come across whatever
//! they are, and the COLLIDER is what says a body can be one.
//!
//! # It takes its plates and its greebles down with it
//!
//! Every direct child moves, not just the meshed ones. A section's skin plates
//! and their greebles are parented to it, so they ride the wreck out still
//! bolted on, which is both what a piece breaking off a hull looks like and the
//! cheaper of the two options - detaching each of them as a body of its own
//! multiplies the piece count by everything a section wears.
//!
//! A plate that dies on its OWN, with the section behind it still standing,
//! leaves the same way and is not this module's - `nova_ship`'s fixture layer
//! sheds it, off [`inherited_motion`] and [`random_unit_vector`] so a hull
//! coming apart and a hull being stripped draw their kicks from one stream.
//!
//! # Born inside the body it left
//!
//! A piece starts exactly where it was, which is inside the collider of the
//! structure it was part of. A dynamic body spawned interpenetrating another is
//! a problem the solver fixes by shoving them apart, hard. So it takes the same
//! [`ChunkGrace`] a carved rock chunk takes: kinematic and colliderless until it
//! has drifted clear, then dynamic and gravity-affected. See
//! [`chunk`](super::chunk).
//!
//! Touch this module to change how wrecks come apart (kick, spin, lifetime).
//! Health, disable, and destroy bookkeeping lives in the generic
//! [`core`](super::core) integrity layer; structure owners publish its graph.

use avian3d::{collision::collider::EnlargedAabb, prelude::*};
use bevy::prelude::*;
use bevy_rand::prelude::*;
use nova_events::prelude::*;
use rand::RngExt;

use super::components::prelude::*;
use crate::{
    integrity::{
        chunk::prelude::{clearance_scale, ChunkGrace, CHUNK_CLEARANCE},
        health::prelude::{Health, HealthZeroMarker, HealthZeroedBy},
        neutralize::prelude::DefeatedMarker,
    },
    juice::prelude::QuietDestroyMarker,
    lifetime::TempEntity,
    prelude::{DamageLevel, PlayerSpaceshipMarker, SpaceshipRootMarker},
};

/// `ExplodableEntity`, `DetachedPieceMarker`, and the two pieces of a detach
/// that anything shedding debris off a live body needs: `inherited_motion` and
/// `random_unit_vector`.
pub mod prelude {
    pub use super::{
        default_detached_piece_health, inherited_motion, random_unit_vector, DetachedPieceMarker,
        ExplodableEntity, WreckageSectionMarker, WRECKAGE_INTEGRITY_SHARE,
    };
}

/// How long a detached piece survives before it despawns.
///
/// A detached piece starts kinematic and colliderless, then becomes a dynamic
/// body after its grace. Without this timer, pieces persist until scenario
/// teardown; an unattended scene that keeps destroying things (a menu backdrop,
/// a long mission) accumulates physics bodies without bound. Long enough to
/// watch the wreck drift apart, short enough to keep the body count flat.
const PIECE_LIFETIME_SECS: f32 = 30.0;

/// Share of intact section integrity carried by loose wreckage.
pub const WRECKAGE_INTEGRITY_SHARE: f32 = 0.25;

/// A section on a severed fragment. It keeps graph cleanup when destroyed.
#[derive(Component)]
#[require(QuietDestroyMarker)]
pub struct WreckageSectionMarker;

/// Integrity of a light hull piece when an older save has no recorded pool.
pub fn default_detached_piece_health() -> Health {
    Health::new(15.0)
}

/// How fast a piece born at the SURFACE of a structure is pushed away from its
/// middle, in world units per second, on top of whatever that structure was
/// already doing.
///
/// The pair with [`CHUNK_GRACE_SECS`](super::chunk::CHUNK_GRACE_SECS): the
/// slowest of these carries a piece exactly [`CHUNK_CLEARANCE`] in that window,
/// which is what the window is for. A piece born deeper takes both figures
/// multiplied by [`clearance_scale`], so the pair still closes on the distance
/// THAT piece has to cross.
const PIECE_KICK: std::ops::Range<f32> = 2.0..5.0;

/// How fast a piece tumbles as it leaves, in radians per second.
///
/// The tumble is what carries the read. A whole section coming off is one rigid
/// shape, so what tells destruction from disassembly is that it leaves spinning
/// rather than sliding.
const PIECE_SPIN: std::ops::Range<f32> = 1.0..4.0;

/// Marker component to indicate that an entity can be exploded.
#[derive(Component, Clone, Debug, Default, Reflect)]
pub struct ExplodableEntity;

/// Tags a piece that came off a destroyed [`ExplodableEntity`]: the body it was
/// part of, now a body of its own, wearing the art it already had.
///
/// It NAMES the body it left, which is already despawned by the time anything
/// sees this. That is what lets an observer attribute wreckage to the death that
/// produced it: deaths overlap - a collapsing structure destroys every section
/// it has left in one frame - so counting bodies over a window blames one death
/// for another's pieces.
#[derive(Component, Debug, Clone, Reflect)]
pub struct DetachedPieceMarker(pub Entity);

pub(super) struct ExplodablePlugin;

impl Plugin for ExplodablePlugin {
    fn build(&self, app: &mut App) {
        trace!("ExplodablePlugin: build");

        app.add_observer(on_add_explodable_entity);
        app.add_observer(on_destroyed_entity);
        app.add_observer(detach_destroyed_body);
        app.add_observer(despawn_depleted_piece);
        app.add_observer(despawn_destroyed_that_does_not_detach);
    }
}

fn despawn_depleted_piece(
    add: On<Add<HealthZeroMarker>>,
    mut commands: Commands,
    pieces: Query<(), With<DetachedPieceMarker>>,
) {
    if pieces.contains(add.entity) {
        commands.entity(add.entity).try_despawn();
    }
}

/// A unit vector drawn off the seeded stream, uniformly over the sphere.
///
/// Public because a wreck is not the only thing that leaves tumbling: cladding
/// shed off a live hull takes its kick and its spin from the same stream, and
/// two implementations of this would put the two on different distributions.
pub fn random_unit_vector(rng: &mut impl RngExt) -> Vec3 {
    let height: f32 = rng.random_range(-1.0..1.0);
    let angle: f32 = rng.random_range(0.0..std::f32::consts::TAU);
    let ring = (1.0 - height * height).max(0.0).sqrt();
    Vec3::new(ring * angle.cos(), ring * angle.sin(), height).normalize_or(Vec3::Y)
}

/// Where the nearest moving body at or above `entity` is, and how fast a point
/// standing at `at` is travelling with it. `None` when nothing in the chain
/// moves.
///
/// A section carries no velocity of its own: it is a child of the ship's rigid
/// body, and avian keeps the velocity there. So a piece's inheritance is a
/// walk, not a lookup.
///
/// The velocity is `v + omega x r`, not `v`. Without the second term a ship
/// dying at speed leaves its pieces hanging where it was hit while the wreck
/// flies out from under them, which reads as debris being spawned rather than
/// shed.
pub fn inherited_motion(
    entity: Entity,
    at: Vec3,
    q_parents: &Query<&ChildOf>,
    q_motion: &Query<(&GlobalTransform, &LinearVelocity, Option<&AngularVelocity>)>,
) -> Option<(Vec3, Vec3)> {
    let mut current = entity;
    loop {
        if let Ok((frame, linear, angular)) = q_motion.get(current) {
            let centre = frame.translation();
            let spin = angular.map_or(Vec3::ZERO, |angular| angular.0);
            return Some((centre, linear.0 + spin.cross(at - centre)));
        }
        current = q_parents.get(current).ok()?.0;
    }
}

/// How far a piece standing at `at` has to travel to be outside the structure
/// it came off, world units: how deep it is buried, plus its own reach, plus
/// [`CHUNK_CLEARANCE`] of daylight past the skin.
///
/// The burial depth is what the structure has left about the piece:
/// [`IntegrityEnvelope`] is how far that structure reaches from its centre of
/// mass, so the piece is that much less however far out it already stands. A
/// body that publishes no envelope is read as reaching no further than the
/// piece - a lone collider or a drifting wreck buries nothing.
fn escape_clearance(
    entity: Entity,
    at: Vec3,
    piece_reach: f32,
    q_parents: &Query<&ChildOf>,
    q_structure: &Query<(&GlobalTransform, &ComputedCenterOfMass, &IntegrityEnvelope)>,
) -> f32 {
    let mut current = entity;
    let buried = loop {
        if let Ok((frame, center_of_mass, envelope)) = q_structure.get(current) {
            let middle = frame.transform_point(center_of_mass.0);
            break (**envelope - at.distance(middle)).max(0.0);
        }
        match q_parents.get(current) {
            Ok(parent) => current = parent.0,
            Err(_) => break 0.0,
        }
    };
    buried + piece_reach + CHUNK_CLEARANCE.to_engine()
}

/// Despawn a destroyed entity that [`detach_destroyed_body`] does not own.
///
/// The detach despawns everything it runs on, which is every destroyed
/// [`ExplodableEntity`] that is not an [`IntegrityRoot`]. This reaper covers the
/// rest, and it must: a zero-health node left standing keeps its collider live
/// and its capabilities working.
///
/// Two kinds reach it. Destructible things that are not explodable - skin plates
/// and other fixtures, which come off with the section they are bolted to - and
/// integrity roots, which the detach deliberately skips. Recursive, so a
/// section's gltf children go with it; `try_despawn` because a sibling reaction
/// can have taken the entity already.
fn despawn_destroyed_that_does_not_detach(
    add: On<Add<IntegrityDestroyMarker>>,
    mut commands: Commands,
    q_destroyed: Query<
        (
            Has<ExplodableEntity>,
            Has<IntegrityRoot>,
            Has<WreckageSectionMarker>,
        ),
        With<IntegrityDestroyMarker>,
    >,
) {
    let entity = add.entity;
    let Ok((explodable, is_root, wreckage)) = q_destroyed.get(entity) else {
        return;
    };
    if explodable && !is_root && !wreckage {
        // The detach owns this one and despawns it once its piece is standing.
        return;
    }

    trace!(
        "despawn_destroyed_that_does_not_detach: despawning {:?}",
        entity
    );
    commands.entity(entity).try_despawn();
}

fn on_add_explodable_entity(
    add: On<Add<ExplodableEntity>>,
    mut commands: Commands,
    q_explode: Query<&ChildOf, With<ExplodableEntity>>,
) {
    let entity = add.entity;
    trace!("on_add_explodable_entity: entity {:?}", entity);

    let Ok(ChildOf(parent)) = q_explode.get(entity) else {
        return;
    };

    trace!(
        "on_add_explodable_entity: entity {:?} is child of {:?}, adding ExplodableEntity to parent",
        entity,
        *parent
    );

    commands.entity(*parent).insert(ExplodableEntity);
}

fn on_destroyed_entity(
    add: On<Add<IntegrityDestroyMarker>>,
    mut commands: Commands,
    q_info: Query<
        (
            &EntityId,
            &EntityTypeName,
            Has<SpaceshipRootMarker>,
            Has<DefeatedMarker>,
            Has<PlayerSpaceshipMarker>,
        ),
        (With<IntegrityDestroyMarker>, Without<WreckageSectionMarker>),
    >,
) {
    let entity = add.entity;
    trace!("on_destroyed_entity: entity {:?}", entity);

    let Ok((id, type_name, is_ship, already_defeated, controlled)) = q_info.get(entity) else {
        return;
    };

    // One line per destroyed entity, and a collapse destroys a hundred at once.
    // `IntegrityCorePlugin`'s frame tally reports the count and the types; this
    // is the per-entity detail behind it. A SHIP dying is the exception: one
    // line per ship in a scenario, and the line a combat log is read for.
    trace!(
        "on_destroyed_entity: entity {:?} destroyed (id: {:?}, type: {:?})",
        entity,
        id,
        type_name
    );
    let id = id.to_string();
    let type_name = type_name.to_string();
    if is_ship && !already_defeated {
        debug!("on_destroyed_entity: ship {entity:?} destroyed (id: {id}, type: {type_name})");
        // Persist the exact-once guard through the rest of this frame. This
        // also prevents neutralization detection from reporting a second
        // defeat if destruction and section loss converge in one update.
        // try_insert: the reaper above observes this same Add event and observer
        // order is unspecified, so its queued despawn can land before this
        // insert; a plain insert then panics at apply time. A root despawned
        // mid-batch cannot be defeated twice, so losing the marker is harmless -
        // the events below still fire either way.
        commands.entity(entity).try_insert(DefeatedMarker);
        commands.fire::<OnDefeatedEvent>(OnDefeatedEventInfo {
            id: id.clone(),
            type_name: type_name.clone(),
        });
    }
    commands.fire::<OnDestroyedEvent>(OnDestroyedEventInfo {
        id,
        type_name,
        controlled,
    });
}

/// THE finale: take the destroyed body off its parent and let it tumble away.
///
/// An [`IntegrityRoot`] is excluded. `ExplodableEntity` propagates to parents
/// (see [`on_add_explodable_entity`]), so a root carries it too - and a root is
/// by definition the entity whose descendants are its integrity NODES rather
/// than its own art. Detaching it would take the whole structure off at once and
/// bypass every node's own death.
///
/// The test is `IntegrityRoot` rather than `SpaceshipRootMarker` because there
/// is more than one kind of root and the others are not spaceships: a severed
/// wreck body carries `ShipWreckFragmentMarker` and no ship marker at all, and
/// an asteroid's root is a husk whose collider, health and mesh live on a child
/// node. Naming the concept instead of one of its cases also keeps this layer
/// free of anything `nova_ship` owns.
///
/// A body with NO collider cannot become one, so it leaves nothing behind and
/// says so. That is a deliberate refusal rather than a gap: a burst of generic
/// cubes on this branch would look like SOMETHING, which makes a body that
/// silently failed to come apart indistinguishable from one that came apart
/// badly. The `system_destruction_finale` range asserts this branch never runs
/// on shipped content.
///
/// Despawns the body on every path. It is the only thing that despawns a
/// destroyed explodable, so an early return leaves a zero-health wreck standing
/// with a live collider.
///
/// The shared RNG is `Option<Single>` for exactly that reason. A plain `Single`
/// that matches nothing - no global RNG, or two of them - skips the WHOLE
/// observer, which is the one thing this path may never do. Production has one
/// seeded `GlobalRng` (`NovaGameplayPlugin`) and game code creates no local or
/// fallback randomness, so the empty arm is an assembly error: it says so once
/// per process, leaves no debris, and still takes the dead body and its
/// collider off the ship.
fn detach_destroyed_body(
    add: On<Add<IntegrityDestroyMarker>>,
    mut commands: Commands,
    q_dying: Query<
        (
            &GlobalTransform,
            Option<&Collider>,
            Option<&Children>,
            Option<&Name>,
            Option<&Health>,
        ),
        (
            With<ExplodableEntity>,
            With<IntegrityDestroyMarker>,
            Without<IntegrityRoot>,
            Without<WreckageSectionMarker>,
        ),
    >,
    q_parents: Query<&ChildOf>,
    q_children: Query<&Children>,
    q_motion: Query<(&GlobalTransform, &LinearVelocity, Option<&AngularVelocity>)>,
    q_structure: Query<(&GlobalTransform, &ComputedCenterOfMass, &IntegrityEnvelope)>,
    mut rng: Option<Single<&mut WyRand, With<GlobalRng>>>,
    mut broken_rng_reported: Local<bool>,
) {
    let entity = add.entity;
    trace!("detach_destroyed_body: entity {:?}", entity);

    let Ok((frame, collider, children, name, health)) = q_dying.get(entity) else {
        return;
    };

    let Some(rng) = rng.as_deref_mut() else {
        if !*broken_rng_reported {
            *broken_rng_reported = true;
            error!(
                "detach_destroyed_body: no single seeded GlobalRng in this app - destroyed \
                 bodies leave no debris. Every death from here on is silently plain; this \
                 is reported once."
            );
        }
        commands.entity(entity).try_despawn();
        return;
    };

    let Some(collider) = collider.cloned() else {
        error!(
            "detach_destroyed_body: {entity:?} died with no collider to detach as \
             - nothing was left behind"
        );
        commands.entity(entity).try_despawn();
        return;
    };

    let transform = frame.compute_transform();
    // How the structure was moving, so its pieces leave with it. A section is a
    // child of the rigid body rather than the body itself, so this walks up for
    // the nearest thing that has a velocity at all.
    let (centre, drift) = inherited_motion(entity, transform.translation, &q_parents, &q_motion)
        .unwrap_or((transform.translation, Vec3::ZERO));
    // Outward from the middle of the structure, so a ship comes apart instead of
    // every piece sliding the same way.
    let kick = random_unit_vector(&mut *rng);
    let away =
        Dir3::new(transform.translation - centre).unwrap_or(Dir3::new(kick).unwrap_or(Dir3::Y));
    // A piece is born inside the structure, and how far inside decides both
    // halves of its escape: a section deep in a capital is thrown harder and
    // stays a ghost longer, in the one proportion that still lands it outside
    // as its grace runs out.
    let aabb = collider.aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
    let clearance = escape_clearance(
        entity,
        transform.translation,
        aabb.max.abs().max(aabb.min.abs()).length(),
        &q_parents,
        &q_structure,
    );
    let urgency = clearance_scale(clearance);

    let piece_health = match health {
        Some(health) => Health::new(health.max * WRECKAGE_INTEGRITY_SHARE),
        None => default_detached_piece_health(),
    };
    let piece = commands
        .spawn((
            piece_health,
            DetachedPieceMarker(entity),
            Name::new(match name {
                Some(name) => format!("Wreck of {name}"),
                None => format!("Wreck of {entity}"),
            }),
            transform,
            Visibility::Visible,
            // Kinematic and colliderless to begin with - it is standing inside
            // the structure it was bolted to. `ChunkGrace` makes it dynamic and
            // gravity-affected only once it has drifted clear.
            RigidBody::Kinematic,
            // The shape's own centre, stated because the piece has no collider
            // for avian to derive it from until its grace runs out.
            CenterOfMass(collider.center_of_mass()),
            NoAutoCenterOfMass,
            LinearVelocity(drift + away * (rng.random_range(PIECE_KICK) * urgency)),
            AngularVelocity(random_unit_vector(&mut *rng) * rng.random_range(PIECE_SPIN)),
            ChunkGrace::new(collider, clearance),
            TempEntity(PIECE_LIFETIME_SECS),
        ))
        .id();

    // The art comes WITH it, which is the whole mechanism: nothing is meshed,
    // sliced or copied, the children simply belong to the piece now and keep the
    // local transforms and materials they already had.
    //
    // Their COLLIDERS do not come with them. avian attaches every collider under
    // a rigid body to that body, and a section wears a plate per face and a
    // handful of greebles per plate, each carrying a compound of its own - so a
    // wreck that kept them is a body with dozens of shapes on it, times every
    // section a collapse kills at once. Measured on the arena's worst frame, that
    // is the difference between 85 ms and 736 ms. The section's own collider is
    // the shape the wreck is, and it is enough to fly into.
    if let Some(children) = children {
        let mut stack: Vec<Entity> = children.iter().collect();
        for child in &stack {
            // try_insert: observer order on this same Add is unspecified, and
            // another destroy observer (the mining beam's) may already have
            // despawned a runtime-only child in this same flush.
            commands.entity(*child).try_insert(ChildOf(piece));
        }
        while let Some(node) = stack.pop() {
            // With what avian requires beside a collider: the mass left behind
            // would still weigh on the piece. The health goes too, since
            // nothing can hit a node with no collider.
            commands
                .entity(node)
                .try_remove::<(
                    Collider,
                    ColliderMarker,
                    ColliderAabb,
                    EnlargedAabb,
                    ColliderAabbMargin,
                    ColliderDensity,
                    ColliderMassProperties,
                    ColliderTransform,
                    CollisionLayers,
                    Position,
                    Rotation,
                )>()
                .try_remove::<(
                    CollisionEventsEnabled,
                    Health,
                    HealthZeroMarker,
                    HealthZeroedBy,
                    DamageLevel,
                )>();
            if let Ok(grandchildren) = q_children.get(node) {
                stack.extend(grandchildren.iter());
            }
        }
    }

    trace!("detach_destroyed_body: {entity:?} left as {piece:?}");
    // Queued after the reparent, so the children are no longer descendants by
    // the time the recursive despawn reads them.
    commands.entity(entity).try_despawn();
}
