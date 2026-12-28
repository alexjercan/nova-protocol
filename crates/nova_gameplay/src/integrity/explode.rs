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

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_rand::prelude::*;
use nova_events::prelude::*;
use rand::RngExt;

use super::components::prelude::*;
use crate::{
    integrity::{
        chunk::prelude::{clearance_scale, ChunkGrace, CHUNK_CLEARANCE},
        health::prelude::{Health, HealthZeroMarker},
        neutralize::prelude::DefeatedMarker,
    },
    juice::prelude::QuietDestroyMarker,
    lifetime::TempEntity,
    prelude::{PlayerSpaceshipMarker, SpaceshipRootMarker},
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
            // The shape's own centre, stated because nothing else here can be
            // trusted to give it. Avian turns a body about its centre of mass
            // and derives that from what hangs off the body - and the art about
            // to be reparented onto this piece keeps `ColliderMassProperties`
            // and `ColliderTransform` after its `Collider` is stripped, both
            // still expressed in the DEAD SHIP's frame. Averaged in, they put
            // the pivot out where the hull's origin was. `NoAutoCenterOfMass`
            // says this value is the whole answer.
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
            commands.entity(node).try_remove::<Collider>();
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{gravity::prelude::GravityAffected, integrity::chunk::prelude::CarvedChunkPlugin};

    #[derive(Resource, Default)]
    struct FiredEvents(Vec<&'static str>);

    fn destruction_event_app() -> App {
        let mut app = App::new();
        app.init_resource::<FiredEvents>();
        app.add_observer(on_destroyed_entity);
        app.add_observer(|event: On<GameEvent>, mut fired: ResMut<FiredEvents>| {
            fired.0.push(event.name());
        });
        app
    }

    #[test]
    fn direct_ship_destruction_defeats_before_it_destroys() {
        let mut app = destruction_event_app();
        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                EntityId::new("ship"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
            ))
            .id();

        app.world_mut()
            .entity_mut(ship)
            .insert(IntegrityDestroyMarker);

        assert_eq!(
            app.world().resource::<FiredEvents>().0,
            [OnDefeatedEvent::name(), OnDestroyedEvent::name()]
        );
        assert!(
            app.world().entity(ship).contains::<DefeatedMarker>(),
            "direct destruction persists the exact-once guard"
        );
    }

    /// Bevy gives no ordering between two observers of one Add event, so the
    /// reaper can queue the root's despawn BEFORE this observer's
    /// `DefeatedMarker` insert. Model that exact queue shape: a despawn already
    /// queued ahead of the observer pass. The marker insert must tolerate the
    /// dead root (a plain insert panics at command-apply time and takes down the
    /// whole frame - the 2026-08-13 "The Raid" crash), and the defeat/destroy
    /// events must still reach the scenario.
    #[test]
    fn defeat_survives_a_sibling_observer_despawning_the_root() {
        let mut app = destruction_event_app();
        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                EntityId::new("raider"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
            ))
            .id();

        app.world_mut().commands().entity(ship).try_despawn();
        app.world_mut()
            .entity_mut(ship)
            .insert(IntegrityDestroyMarker);

        assert!(!app.world().entities().contains(ship));
        assert_eq!(
            app.world().resource::<FiredEvents>().0,
            [OnDefeatedEvent::name(), OnDestroyedEvent::name()],
            "the scenario still hears a kill whose root died mid-batch"
        );
    }

    #[test]
    fn destroying_an_already_defeated_wreck_does_not_defeat_it_twice() {
        let mut app = destruction_event_app();
        let wreck = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                DefeatedMarker,
                EntityId::new("wreck"),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
            ))
            .id();

        app.world_mut()
            .entity_mut(wreck)
            .insert(IntegrityDestroyMarker);

        assert_eq!(
            app.world().resource::<FiredEvents>().0,
            [OnDestroyedEvent::name()]
        );
    }

    /// The whole finale, wired the way the game wires it.
    fn finale_app(seed: u64) -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.init_asset::<Mesh>();
        app.init_asset::<StandardMaterial>();
        app.add_plugins(EntropyPlugin::<WyRand>::with_seed(seed.to_ne_bytes()));
        app.add_plugins(CarvedChunkPlugin);
        app.add_plugins(ExplodablePlugin);
        app
    }

    /// A body that draws the way every shipped section draws: nothing on the
    /// gameplay entity, art two levels down, and the authored collider on the
    /// gameplay entity itself. Returns the gameplay root and its art node.
    fn body_drawing_through_descendants(app: &mut App, parts: usize) -> (Entity, Entity) {
        let mesh = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(Mesh::from(Cuboid::new(1.0, 1.0, 1.0)));

        let root = app
            .world_mut()
            .spawn((
                ExplodableEntity,
                Collider::cuboid(1.0, 1.0, 1.0),
                Transform::default(),
                GlobalTransform::IDENTITY,
            ))
            .id();
        // The `SectionRenderOf` child a section spawns, standing in for the
        // gltf scene root; the meshes hang under IT, not under the root.
        let art = app
            .world_mut()
            .spawn((
                ChildOf(root),
                Transform::default(),
                GlobalTransform::IDENTITY,
            ))
            .id();
        for part in 0..parts {
            let offset = Vec3::X * part as f32;
            app.world_mut().spawn((
                ChildOf(art),
                Mesh3d(mesh.clone()),
                Transform::from_translation(offset),
                GlobalTransform::from_translation(offset),
            ));
        }
        (root, art)
    }

    /// Every detached body on the field.
    fn wreckage(app: &mut App) -> Vec<Entity> {
        app.world_mut()
            .query_filtered::<Entity, With<DetachedPieceMarker>>()
            .iter(app.world())
            .collect()
    }

    /// THE mechanism. A section's art is not meshed, sliced or copied: the
    /// entities that were drawing it belong to the wreck now, which is what
    /// makes a death cost nothing.
    #[test]
    fn a_dead_body_takes_its_own_art_with_it() {
        let mut app = finale_app(7);
        let (body, art) = body_drawing_through_descendants(&mut app, 3);

        app.world_mut()
            .entity_mut(body)
            .insert(IntegrityDestroyMarker);
        app.update();

        let pieces = wreckage(&mut app);
        assert_eq!(pieces.len(), 1, "a section leaves exactly one body");
        let piece = pieces[0];
        assert_eq!(
            app.world().get::<ChildOf>(art).map(|parent| parent.0),
            Some(piece),
            "the art it was drawing with belongs to the wreck now"
        );
        assert!(
            app.world().get::<TempEntity>(piece).is_some(),
            "and the wreck despawns on a timer rather than accumulating"
        );
        assert!(
            !app.world().entities().contains(body),
            "the dead section itself is gone"
        );
    }

    /// The finale is the ONLY thing that despawns a destroyed explodable, so
    /// it may never be skipped - and a plain `Single` parameter that matches
    /// nothing skips the whole observer.
    ///
    /// Production has exactly one seeded `GlobalRng`
    /// (`the_production_assembly_provides_exactly_one_global_rng`), and game
    /// code creates no local or fallback randomness, so an app with none - or
    /// with two - is an assembly error rather than a mode to support. What it
    /// must not be is SILENT: the old shape left the zero-health section
    /// standing with a live collider on a hull the player then flew into.
    #[test]
    fn a_destroyed_body_is_taken_off_its_hull_even_with_no_global_rng() {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.init_asset::<Mesh>();
        app.init_asset::<StandardMaterial>();
        // No `EntropyPlugin`: the broken assembly, stated.
        app.add_plugins(CarvedChunkPlugin);
        app.add_plugins(ExplodablePlugin);
        let (body, _) = body_drawing_through_descendants(&mut app, 2);

        app.world_mut()
            .entity_mut(body)
            .insert(IntegrityDestroyMarker);
        app.update();

        assert!(
            !app.world().entities().contains(body),
            "the dead body and its collider come off the hull whatever the RNG does"
        );
        assert!(
            wreckage(&mut app).is_empty(),
            "and nothing randomised is invented to replace it"
        );
    }

    #[test]
    fn a_detached_section_gets_gravity_only_after_grace() {
        let mut app = finale_app(7);
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            Duration::from_secs_f32(super::super::chunk::CHUNK_GRACE_SECS * 0.6),
        ));
        let (body, _) = body_drawing_through_descendants(&mut app, 1);

        app.world_mut()
            .entity_mut(body)
            .insert(IntegrityDestroyMarker);
        app.update();

        let piece = *wreckage(&mut app).first().expect("the section detached");
        assert_eq!(
            app.world().get::<RigidBody>(piece),
            Some(&RigidBody::Kinematic),
            "a detached section starts kinematic"
        );
        assert!(
            app.world().get::<ChunkGrace>(piece).is_some(),
            "the section keeps its grace while it drifts clear"
        );
        assert!(
            app.world().get::<GravityAffected>(piece).is_none(),
            "it does not feel gravity inside the body it left"
        );

        app.update();
        assert!(
            app.world().get::<GravityAffected>(piece).is_none(),
            "gravity stays off before the grace expires"
        );
        for _ in 0..120 {
            if app.world().get::<ChunkGrace>(piece).is_none() {
                break;
            }
            app.update();
        }

        assert_eq!(
            app.world().get::<RigidBody>(piece),
            Some(&RigidBody::Dynamic),
            "the grace transition makes the section dynamic"
        );
        assert!(
            app.world().get::<Collider>(piece).is_some(),
            "and restores its collider"
        );
        assert!(
            app.world().get::<GravityAffected>(piece).is_some(),
            "it opts into gravity in the same landing transition"
        );
        assert!(
            app.world().get::<ChunkGrace>(piece).is_none(),
            "the grace ends with the landing"
        );
    }

    /// A wreck is ONE shape: the section's own. avian attaches every collider
    /// under a rigid body to that body, and a section wears a plate per face
    /// with greebles on each, so a wreck that kept their colliders is a compound
    /// of dozens - times every section a collapse kills at once. That was
    /// measured at 736 ms against 85 ms on the arena's worst frame.
    #[test]
    fn a_wreck_carries_only_the_shape_the_section_was() {
        let mut app = finale_app(7);
        let (body, art) = body_drawing_through_descendants(&mut app, 2);
        // A skin plate with its own collider, the way a section wears one.
        let plate = app
            .world_mut()
            .spawn((
                ChildOf(body),
                Collider::cuboid(1.0, 0.1, 1.0),
                Transform::default(),
                GlobalTransform::IDENTITY,
            ))
            .id();
        // And a greeble bolted to the plate, which is where they hang.
        app.world_mut().spawn((
            ChildOf(plate),
            Collider::cuboid(0.2, 0.2, 0.2),
            Transform::default(),
            GlobalTransform::IDENTITY,
        ));

        app.world_mut()
            .entity_mut(body)
            .insert(IntegrityDestroyMarker);
        app.update();

        let piece = *wreckage(&mut app).first().expect("the section detached");
        let colliders = app
            .world_mut()
            .query_filtered::<(), With<Collider>>()
            .iter(app.world())
            .count();
        assert_eq!(
            colliders, 0,
            "nothing under the wreck may keep a collider before the grace lands"
        );
        assert!(
            app.world().get::<ChunkGrace>(piece).is_some(),
            "and the one shape it does get is still waiting on the grace"
        );
        assert_eq!(
            app.world().get::<ChildOf>(art).map(|parent| parent.0),
            Some(piece),
            "delivery guard: the art still came across"
        );
    }

    /// A body with no collider cannot become a body of its own. It leaves
    /// NOTHING and is still taken off the field, because a burst of generic
    /// cubes here would make a silent failure look like a working finale.
    #[test]
    fn a_body_with_no_collider_leaves_nothing_and_is_still_reaped() {
        let mut app = finale_app(7);
        let body = app
            .world_mut()
            .spawn((
                ExplodableEntity,
                Transform::default(),
                GlobalTransform::IDENTITY,
            ))
            .id();

        app.world_mut()
            .entity_mut(body)
            .insert(IntegrityDestroyMarker);
        app.update();

        assert_eq!(wreckage(&mut app).len(), 0, "there was no body to detach");
        assert!(
            !app.world().entities().contains(body),
            "and it is despawned rather than left standing at zero health"
        );
    }

    /// A root carries `ExplodableEntity` by propagation, and its descendants are
    /// whole integrity NODES rather than its own art. Detaching it would take
    /// the entire structure off in one piece and rob every node of its own
    /// death.
    ///
    /// Run over BOTH kinds of root, because the exclusion used to name
    /// `SpaceshipRootMarker` and there is more than one root: a severed wreck
    /// body carries `ShipWreckFragmentMarker` and no ship marker at all.
    #[test]
    fn no_kind_of_root_detaches_the_structure_hanging_off_it() {
        for ship in [true, false] {
            let mut app = finale_app(7);
            let (root, _) = body_drawing_through_descendants(&mut app, 2);
            // An IntegrityRoot either way; only one of the two is a spaceship.
            app.world_mut().entity_mut(root).insert(IntegrityRoot);
            if ship {
                app.world_mut().entity_mut(root).insert(SpaceshipRootMarker);
            }

            app.world_mut()
                .entity_mut(root)
                .insert(IntegrityDestroyMarker);
            app.update();

            assert_eq!(
                wreckage(&mut app).len(),
                0,
                "a root leaves nothing of its own (spaceship: {ship})"
            );
            assert!(
                !app.world().entities().contains(root),
                "but the reaper still takes it - nothing else would (spaceship: {ship})"
            );
        }
    }

    /// A body's wreck leaves WITH it. Without the inherited motion a ship dying
    /// at speed leaves its pieces hanging where it was hit while the wreck
    /// carries on out from under them, which reads as debris being spawned
    /// rather than shed.
    ///
    /// The velocity is read at the SHIP, not at the section: a section is a
    /// child of the rigid body and has none of its own.
    #[test]
    fn a_bodys_piece_leaves_with_the_body() {
        let mut app = finale_app(7);
        let ship = app
            .world_mut()
            .spawn((
                Transform::default(),
                GlobalTransform::IDENTITY,
                LinearVelocity(Vec3::Z * 40.0),
            ))
            .id();
        let (body, _) = body_drawing_through_descendants(&mut app, 1);
        app.world_mut().entity_mut(body).insert(ChildOf(ship));

        app.world_mut()
            .entity_mut(body)
            .insert(IntegrityDestroyMarker);
        app.update();

        let pieces = wreckage(&mut app);
        assert_eq!(pieces.len(), 1, "delivery guard: it came apart");
        let velocity = app
            .world()
            .get::<LinearVelocity>(pieces[0])
            .expect("a wreck carries a velocity")
            .0;
        assert!(
            velocity.z > 30.0,
            "a piece must carry the ship's drift, not just its own kick: {velocity}"
        );
    }

    /// Destructible but not explodable: a skin plate comes off with the section
    /// it is bolted to rather than becoming a body. Nothing in the finale claims
    /// it, so the reaper must, or it stands at zero health with a live collider.
    #[test]
    fn a_destructible_that_is_not_explodable_is_still_reaped() {
        let mut app = finale_app(7);
        let plate = app
            .world_mut()
            .spawn((Transform::default(), GlobalTransform::IDENTITY))
            .id();

        app.world_mut()
            .entity_mut(plate)
            .insert(IntegrityDestroyMarker);
        app.update();

        assert!(!app.world().entities().contains(plate));
        assert_eq!(wreckage(&mut app).len(), 0, "and it does not detach");
    }

    /// The kick and the tumble come off the SEEDED stream, so the same death
    /// plays the same way twice. The slicer this replaced drew from the thread
    /// RNG, which made every section death a different one.
    #[test]
    fn the_same_death_tumbles_the_same_way_twice() {
        let leaving = |seed: u64| {
            let mut app = finale_app(seed);
            let (body, _) = body_drawing_through_descendants(&mut app, 1);
            app.world_mut()
                .entity_mut(body)
                .insert(IntegrityDestroyMarker);
            app.update();
            let piece = *wreckage(&mut app).first().expect("the section detached");
            (
                app.world().get::<LinearVelocity>(piece).unwrap().0,
                app.world().get::<AngularVelocity>(piece).unwrap().0,
            )
        };

        let (velocity, spin) = leaving(20260818);
        assert_eq!(
            (velocity, spin),
            leaving(20260818),
            "the same seed must produce the same death"
        );
        assert!(
            spin.length() > 0.5,
            "delivery guard: a wreck leaves tumbling, not sliding ({spin})"
        );
        assert_ne!(
            (velocity, spin),
            leaving(4242),
            "delivery guard: the tumble is drawn from the stream at all"
        );
    }

    /// A structure of `envelope` world units about the origin, with one
    /// destructible unit-cube section standing `at` units out along x. Returns
    /// the piece the section leaves as.
    fn piece_off_a_structure(app: &mut App, envelope: f32, at: f32) -> Entity {
        let body = app
            .world_mut()
            .spawn((
                IntegrityRoot,
                IntegrityEnvelope(envelope),
                ComputedCenterOfMass::default(),
                LinearVelocity::default(),
                Transform::default(),
                GlobalTransform::IDENTITY,
            ))
            .id();
        let section = app
            .world_mut()
            .spawn((
                ChildOf(body),
                ExplodableEntity,
                Collider::cuboid(1.0, 1.0, 1.0),
                Transform::from_translation(Vec3::X * at),
                GlobalTransform::from_translation(Vec3::X * at),
            ))
            .id();
        app.world_mut()
            .entity_mut(section)
            .insert(IntegrityDestroyMarker);
        app.update();
        app.world_mut()
            .query::<(Entity, &DetachedPieceMarker)>()
            .iter(app.world())
            .find_map(|(piece, came_off)| (came_off.0 == section).then_some(piece))
            .expect("the section detached")
    }

    /// The thing the item is about: a section buried in a capital used to go
    /// rigid while it was still standing in 2 000 others, because the kick and
    /// the window were cut against a hull ten times smaller.
    #[test]
    fn a_piece_buried_deep_is_thrown_out_of_what_buried_it() {
        let mut app = finale_app(20260912);
        let deep = piece_off_a_structure(&mut app, 20.0, 14.0);
        let shallow = piece_off_a_structure(&mut app, 2.0, 2.0);

        let window = |piece: Entity, app: &App| {
            app.world()
                .get::<ChunkGrace>(piece)
                .expect("a piece waits out a grace")
                .remaining()
        };
        let speed =
            |piece: Entity, app: &App| app.world().get::<LinearVelocity>(piece).unwrap().0.length();

        assert!(
            window(deep, &app) > 1.8 * window(shallow, &app),
            "six units of structure over the piece is a much longer ghost: {} against {}",
            window(deep, &app),
            window(shallow, &app)
        );
        assert!(
            speed(deep, &app) > speed(shallow, &app),
            "and a harder shove, so it is out rather than merely late: {} against {}",
            speed(deep, &app),
            speed(shallow, &app)
        );
    }

    /// The two figures are one pair, and this is the arithmetic that makes them
    /// one: the SLOWEST piece is exactly clear as its window runs out.
    #[test]
    fn the_slowest_piece_is_clear_the_moment_it_goes_rigid() {
        for clearance in [1.0, 2.0, 7.9, 30.0, 120.0] {
            let urgency = clearance_scale(clearance);
            let travelled =
                PIECE_KICK.start * urgency * (super::super::chunk::CHUNK_GRACE_SECS * urgency);
            assert!(
                travelled >= clearance - 1.0e-4,
                "a piece with {clearance} units to cross covers {travelled}"
            );
        }
    }

    /// A body with nothing above it buries nothing: a lone rock's piece, or a
    /// piece off a wreck that has already come apart, leaves at the flat pair
    /// plus its own reach.
    #[test]
    fn a_piece_off_a_body_that_publishes_no_envelope_clears_only_itself() {
        let mut app = finale_app(20260912);
        let (body, _) = body_drawing_through_descendants(&mut app, 1);
        app.world_mut()
            .entity_mut(body)
            .insert(IntegrityDestroyMarker);
        app.update();
        let piece = *wreckage(&mut app).first().expect("the section detached");

        let reach = Collider::cuboid(1.0, 1.0, 1.0)
            .aabb(Vec3::ZERO, Quat::IDENTITY, 0.0)
            .max
            .length();
        let expected = super::super::chunk::CHUNK_GRACE_SECS
            * clearance_scale(reach + CHUNK_CLEARANCE.to_engine());
        assert!(
            (app.world().get::<ChunkGrace>(piece).unwrap().remaining() - expected).abs() < 1.0e-5,
            "an unburied piece crosses its own reach and the flat clearance, nothing more"
        );
    }
}
