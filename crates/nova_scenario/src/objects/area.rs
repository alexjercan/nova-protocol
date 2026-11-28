//! Trigger volumes: a collider that reports enter/exit as scenario events.
//!
//! Occupancy is refcounted per (area, body) pair because a compound body
//! reports one collision per child collider - a bare start/stop would fire
//! `on_enter` once per part.
//!
//! A world save keeps which body stands in which area, by id. A Load counts
//! each one inside again on its first contact and fires no second `OnEnter`.
//!
//! Touch this module when changing when an area counts as entered or left.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::{CommandsGameEventExt, *};

/// `ScenarioAreaMarker` and `ScenarioAreaPlugin`.
pub mod prelude {
    pub use super::{ScenarioAreaMarker, ScenarioAreaPlugin};
}

/// Marks a scenario trigger volume: a sensor collider whose overlaps the area
/// plugin turns into `OnEnter`/`OnExit` events under the area's scenario id.
/// Inserted by `CreateScenarioArea` (and by crates/beacons doubling as their own
/// trigger); requires a [`Collider`] and [`Sensor`].
#[derive(Component, Debug, Clone, Reflect)]
#[require(Collider, Sensor)]
pub struct ScenarioAreaMarker;

/// Per-(area, body) SET of the colliders currently overlapping, so a compound
/// body entering an area fires exactly one `OnEnter` and one `OnExit`.
///
/// A spaceship is ONE rigid body wearing many section colliders, so avian fires
/// a separate `CollisionStart`/`CollisionEnd` per section collider that touches
/// an area sensor (empirically 3+ for the old trainer, 18 for a small modelled
/// craft, 90+ for a
/// skinned block ship). Without this, an `OnEnter` handler that is not
/// idempotent - a `despawn + reached += 1` - runs once PER section collider,
/// despawning the area several times and over-counting the tally. Collapsing
/// the burst: `OnEnter` fires when the set fills, `OnExit` when it empties.
///
/// A SET, not a count. A ship loses colliders while it is inside an area - a
/// destroyed section despawns, and so does every skin plate riding it - and
/// avian fires no `CollisionEnd` for a collider that no longer exists. A counter
/// therefore only ever climbed: measured over one menu duel, a block gunship
/// took 270 starts against 149 ends, so its tally stood at 121 and the area
/// could never report it leaving. Membership is repairable where a count is not:
/// [`forget_collider_occupancy`] drops a dead collider from every set it is in,
/// and the surviving sections still drive the set to empty when the ship
/// finally leaves.
#[derive(Resource, Clone, Default, Debug, Reflect)]
#[reflect(opaque, Debug)]
struct AreaOccupancy(
    bevy::platform::collections::HashMap<
        (Entity, Entity),
        bevy::platform::collections::HashSet<Entity>,
    >,
);

/// The (area id, body id) pairs a Load put back inside, waiting for the
/// contact that counts each one: that contact fires no `OnEnter`, as the
/// saved run already reported the entry. Each pair holds the physics steps
/// that ran while its area and its body were both live.
///
/// A pair goes when its contact comes, when its area or its body despawns,
/// or after [`RESUMED_OCCUPANT_STEPS`] steps with both live and no contact:
/// then the body loaded outside its area, which an exact Load never does, so
/// that is an error, and its next real entry reports `OnEnter`.
#[derive(Resource, Default)]
struct ResumedAreaOccupants(std::collections::BTreeMap<(String, String), u32>);

/// The physics steps a resumed pair waits with its area and its body both
/// live. The contact of a body inside its area is reported on the first
/// step both colliders take part in; the second step covers a body whose
/// collider joins the broad phase one step late.
const RESUMED_OCCUPANT_STEPS: u32 = 2;

/// Every body inside an area, by id, sorted: the counted ones and the ones a
/// Load put back that wait for their contact. Empty in a world with no area
/// tracker.
pub(crate) fn saved_area_occupants(world: &World) -> Vec<crate::resume::SavedAreaOccupant> {
    let mut pairs = std::collections::BTreeSet::new();
    if let Some(occupancy) = world.get_resource::<AreaOccupancy>() {
        for ((area, body), colliders) in &occupancy.0 {
            if colliders.is_empty() {
                continue;
            }
            if let (Some(area), Some(body)) =
                (world.get::<EntityId>(*area), world.get::<EntityId>(*body))
            {
                pairs.insert((area.0.clone(), body.0.clone()));
            }
        }
    }
    if let Some(resumed) = world.get_resource::<ResumedAreaOccupants>() {
        pairs.extend(resumed.0.keys().cloned());
    }
    pairs
        .into_iter()
        .map(|(area, body)| crate::resume::SavedAreaOccupant { area, body })
        .collect()
}

/// Put a save's area occupants back to wait for their contacts, replacing the
/// ones an earlier run left. A fresh run passes none.
pub(crate) fn resume_area_occupants(
    world: &mut World,
    occupants: &[crate::resume::SavedAreaOccupant],
) {
    world.insert_resource(ResumedAreaOccupants(
        occupants
            .iter()
            .map(|occupant| ((occupant.area.clone(), occupant.body.clone()), 0))
            .collect(),
    ));
}

/// Count one physics step for every resumed pair whose area and body are
/// both live, and drop each pair that reached [`RESUMED_OCCUPANT_STEPS`]
/// with no contact, with an error. A pair whose side is gone is dropped
/// with no error: the side despawned, as a live run would drop its row.
/// Runs after the step's collision events, so a contact of this step has
/// already taken its pair.
fn settle_resumed_area_occupants(
    mut resumed: ResMut<ResumedAreaOccupants>,
    q_areas: Query<&EntityId, With<ScenarioAreaMarker>>,
    q_bodies: Query<&EntityId, Without<ScenarioAreaMarker>>,
) {
    if resumed.0.is_empty() {
        return;
    }
    let areas: std::collections::BTreeSet<&str> = q_areas.iter().map(|id| id.0.as_str()).collect();
    let bodies: std::collections::BTreeSet<&str> =
        q_bodies.iter().map(|id| id.0.as_str()).collect();
    resumed.0.retain(|(area, body), steps| {
        if !areas.contains(area.as_str()) || !bodies.contains(body.as_str()) {
            return true;
        }
        *steps += 1;
        if *steps < RESUMED_OCCUPANT_STEPS {
            return true;
        }
        error!(
            "nova_scenario: the Load put '{body}' inside the area '{area}', but it loaded \
             outside it; its next entry reports OnEnter"
        );
        false
    });
}

/// Turns [`ScenarioAreaMarker`] sensor overlaps into scenario `OnEnter`/`OnExit`
/// events, deduping a compound body's many section colliders to one enter/exit.
/// Adds the per-area wiring observer plus the occupancy-cleanup observer (all
/// observer-driven, no scheduled systems).
pub struct ScenarioAreaPlugin;

impl Plugin for ScenarioAreaPlugin {
    fn build(&self, app: &mut App) {
        trace!("AreaPlugin: build");

        app.init_resource::<AreaOccupancy>();
        app.register_type::<AreaOccupancy>();
        app.init_resource::<ResumedAreaOccupants>();
        app.add_observer(wire_area_collisions);
        app.add_observer(forget_body_occupancy);
        app.add_observer(forget_resumed_occupant);
        app.add_systems(
            PhysicsSchedule,
            settle_resumed_area_occupants
                .after(avian3d::collision::narrow_phase::CollisionEventSystems),
        );
        app.add_observer(forget_collider_occupancy);
        app.add_observer(rekey_severed_occupancy);
    }
}

/// Drop every occupancy row an entity is part of when it leaves the world,
/// from EITHER side of the pair: an area despawned on pickup, or a body
/// destroyed while still inside a live area. avian fires no `CollisionEnd` for
/// a despawned collider, so without this the pair keeps a non-zero count
/// forever and the next body to occupy that area never drives it back to zero.
///
/// Keyed on [`EntityId`] because that is what both collision handlers require
/// of the non-area side, and areas carry it too (`q_area` requires it) - so one
/// observer covers both sides. Scenario teardown despawns every scoped entity,
/// so this is also what clears the table between scenarios.
///
/// `Despawn`, NOT `Remove`: this is now reachable from every entity in the game
/// rather than from areas only, and a bare `remove::<EntityId>()` on a LIVE
/// body would drop its row while it is still physically inside the sensor -
/// after which [`on_collision_end_event`]'s missing-row guard swallows the real
/// exit and the area never fires `OnExit` for it.
///
/// PRUNE ONLY: the row is dropped silently, so a body destroyed inside an area
/// fires no `OnExit` for ITSELF. The only `OnExitEvent` is on the 1 -> 0
/// transition in [`on_collision_end_event`]. What this restores is the NEXT
/// body's ability to reach zero at all.
fn forget_body_occupancy(despawn: On<Despawn<EntityId>>, mut occupancy: ResMut<AreaOccupancy>) {
    occupancy
        .0
        .retain(|(area, other), _| *area != despawn.entity && *other != despawn.entity);
}

/// Drop every resumed pair a despawned area or body is a side of: the pair
/// can never meet its contact, as a live run's row goes with the despawn.
fn forget_resumed_occupant(
    despawn: On<Despawn<EntityId>>,
    q_id: Query<&EntityId>,
    mut resumed: ResMut<ResumedAreaOccupants>,
) {
    if resumed.0.is_empty() {
        return;
    }
    let Ok(id) = q_id.get(despawn.entity) else {
        return;
    };
    resumed
        .0
        .retain(|(area, body), _| *area != id.0 && *body != id.0);
}

/// Drop a dead COLLIDER from every occupancy set it is in - the sub-body twin of
/// [`forget_body_occupancy`], and what keeps a damaged ship able to leave an
/// area at all.
///
/// A ship sheds colliders while it flies: a destroyed section despawns, and its
/// skin plates go with it. avian fires no `CollisionEnd` for a collider that no
/// longer exists, so without this the set keeps entries that nothing can ever
/// remove and the body never reads as having left. The menu duel is the case
/// that found it - two ships trading fire inside a trigger volume, neither able
/// to trip its own exit.
///
/// PRUNE ONLY, like its sibling: an emptied set is dropped silently rather than
/// reported as an `OnExit`, because a body that lost its last collider inside an
/// area did not leave it.
///
/// Global, but it declines on an empty table first: a scenario with no areas
/// pays one resource read per collider despawn.
fn forget_collider_occupancy(despawn: On<Despawn<Collider>>, mut occupancy: ResMut<AreaOccupancy>) {
    if occupancy.0.is_empty() {
        return;
    }

    occupancy.0.retain(|_, colliders| {
        colliders.remove(&despawn.entity);
        !colliders.is_empty()
    });
}

/// Move a collider's occupancy to the body it now belongs to, when a sever
/// hands it to a new one.
///
/// A ship that breaks up inside an area does not lose its colliders: avian
/// re-links each severed section to the wreck body the split spawned, and from
/// then on reports that collider's `CollisionEnd` against the WRECK. The row
/// filed under the ship still holds it, nothing will ever take it out again,
/// and the ship can no longer drive its own set to empty - the dead end
/// [`forget_collider_occupancy`] closes for a section that DIED, reached
/// instead by one that changed hands.
///
/// PRUNE ONLY, like both siblings: no `OnEnter` for the body that gained the
/// collider and no `OnExit` for the one that lost it. Neither body crossed
/// anything; the hull came apart around them, and the only `OnEnter`/`OnExit`
/// are still the collision handlers' own 0 -> 1 and 1 -> 0 transitions.
///
/// Global, and it declines on an empty table first, so a scenario with no areas
/// pays one resource read per collider spawned.
fn rekey_severed_occupancy(
    insert: On<Insert<ColliderOf>>,
    mut occupancy: ResMut<AreaOccupancy>,
    q_collider_of: Query<&ColliderOf>,
) {
    if occupancy.0.is_empty() {
        return;
    }
    let collider = insert.entity;
    let Ok(&ColliderOf { body }) = q_collider_of.get(collider) else {
        return;
    };

    let mut moved = Vec::new();
    occupancy.0.retain(|(area, owner), colliders| {
        if *owner == body || !colliders.remove(&collider) {
            return true;
        }
        moved.push(*area);
        !colliders.is_empty()
    });
    for area in moved {
        occupancy
            .0
            .entry((area, body))
            .or_default()
            .insert(collider);
    }
}

/// Arm a fresh area for collision reporting and bind its two handlers TO THAT
/// AREA.
///
/// Bound to the area, never a global `add_observer`: a global one dispatches
/// every collision anywhere in the world into this crate - 23,363 invocations
/// in four seconds of a headless duel that contains no areas at all, declined
/// on the first query. An entity observer costs nothing in a scenario with no
/// areas and scales with the areas, not with the world.
///
/// Scoping is also what makes `collider1` meaningful below. avian fires the
/// event once per side that has [`CollisionEventsEnabled`], with that side as
/// the target, so an observer bound to the area only ever sees the arm where
/// the area IS `collider1`.
fn wire_area_collisions(add: On<Add<ScenarioAreaMarker>>, mut commands: Commands) {
    let entity = add.entity;
    trace!("wire_area_collisions: entity {:?}", entity);

    commands
        .entity(entity)
        .insert(CollisionEventsEnabled)
        .observe(on_collision_start_event)
        .observe(on_collision_end_event);
}

fn on_collision_start_event(
    collision: On<CollisionStart>,
    mut commands: Commands,
    mut occupancy: ResMut<AreaOccupancy>,
    mut resumed: ResMut<ResumedAreaOccupants>,
    q_area: Query<&EntityId, With<ScenarioAreaMarker>>,
    q_other: Query<(&EntityId, &EntityTypeName)>,
) {
    trace!(
        "on_collision_start_event: collision between {:?} and {:?}",
        collision.collider1,
        collision.body2
    );

    // Bound to the area by `wire_area_collisions`, so the event target IS the
    // area; the other side is whatever body owns `collider2`.
    let area = collision.collider1;
    let Ok(area_id) = q_area.get(area) else {
        return;
    };
    let Some(other) = collision.body2 else {
        return;
    };
    let Ok((other_id, other_type_name)) = q_other.get(other) else {
        return;
    };

    // One rigid body can present many colliders (a ship's sections), so avian
    // fires a CollisionStart per collider pair. Only the FIRST contact for this
    // (area, body) pair is a real entry - record the rest without re-firing.
    let colliders = occupancy.0.entry((area, other)).or_default();
    if !colliders.insert(collision.collider2) || colliders.len() > 1 {
        return;
    }
    // The saved run reported this entry before the save.
    if !resumed.0.is_empty()
        && resumed
            .0
            .remove(&(area_id.0.clone(), other_id.0.clone()))
            .is_some()
    {
        return;
    }

    commands.fire::<OnEnterEvent>(OnEnterEventInfo {
        id: area_id.0.clone(),
        other_id: other_id.0.clone(),
        other_type_name: other_type_name.0.clone(),
    });
}

fn on_collision_end_event(
    collision: On<CollisionEnd>,
    mut commands: Commands,
    mut occupancy: ResMut<AreaOccupancy>,
    q_area: Query<&EntityId, With<ScenarioAreaMarker>>,
    q_other: Query<(&EntityId, &EntityTypeName)>,
) {
    trace!(
        "on_collision_end_event: collision between {:?} and {:?}",
        collision.collider1,
        collision.body2
    );

    // Bound to the area, like the start handler.
    let area = collision.collider1;
    let Ok(area_id) = q_area.get(area) else {
        return;
    };
    let Some(other) = collision.body2 else {
        return;
    };
    let Ok((other_id, other_type_name)) = q_other.get(other) else {
        return;
    };

    // Mirror the start handler: only the LAST collider leaving is a real exit.
    // If we have no record (a start we never saw, or a collider already pruned
    // by its despawn), stay silent.
    let Some(colliders) = occupancy.0.get_mut(&(area, other)) else {
        return;
    };
    if !colliders.remove(&collision.collider2) || !colliders.is_empty() {
        return;
    }
    occupancy.0.remove(&(area, other));

    commands.fire::<OnExitEvent>(OnExitEventInfo {
        id: area_id.0.clone(),
        other_id: other_id.0.clone(),
        other_type_name: other_type_name.0.clone(),
    });
}

#[cfg(test)]
mod tests {
    use core::time::Duration;

    use avian3d::prelude::{ColliderDensity, Gravity, LinearVelocity, PhysicsPlugins};
    use bevy::time::TimeUpdateStrategy;
    use nova_events::prelude::{EventHandler, GameEventsPlugin};
    use nova_gameplay::prelude::GameObjectives;

    use super::*;
    use crate::prelude::*;

    /// An area spawned AROUND an already-present body fires OnEnter - IF it
    /// carries the full production bundle: during this pin's discovery a
    /// Collider WITHOUT a RigidBody registered no contact pair at all,
    /// silently. With `RigidBody::Static` (what CreateScenarioArea spawns)
    /// avian starts the fresh overlapping pair even at full containment, so a
    /// scenario may create a trigger at a player already inside it and the beat
    /// still advances instead of soft-locking (the shakedown coast ring's
    /// sizing leans on this).
    #[test]
    fn an_area_spawned_around_a_body_fires_on_enter() {
        // The proven salvage-pipeline rig shape: zero gravity, manual fixed
        // steps, ScenarioAreaPlugin only.
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            PhysicsPlugins::default(),
        ));
        app.insert_resource(Gravity(Vec3::ZERO));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.02,
        )));
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_plugins(ScenarioAreaPlugin);
        app.finish();

        let mut handler = EventHandler::<NovaEventWorld>::from(crate::events::EventConfig::OnEnter);
        handler.add_filter(EventFilterConfig::Entity(EntityFilterConfig {
            id: Some("ring".to_string()),
            other_id: Some("ship".to_string()),
            ..Default::default()
        }));
        handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
            key: "entered".to_string(),
            expression: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                VariableFactorNode::new_literal(VariableLiteral::Boolean(true)),
            )),
        }));
        app.world_mut().spawn(handler);
        let entered = |app: &App| -> bool {
            matches!(
                app.world()
                    .resource::<NovaEventWorld>()
                    .get_variable("entered"),
                Some(VariableLiteral::Boolean(true))
            )
        };

        // The body exists FIRST, settled, at what will be the area's
        // CENTER (full containment - the hardest case).
        app.world_mut().spawn((
            EntityId::new("ship".to_string()),
            EntityTypeName::new(SPACESHIP_TYPE_NAME),
            RigidBody::Dynamic,
            Collider::sphere(0.5),
            ColliderDensity(1.0),
            Transform::IDENTITY,
        ));
        for _ in 0..5 {
            app.update();
        }
        assert!(!entered(&app), "delivery guard: nothing before the spawn");

        // The exact production bundle CreateScenarioArea spawns.
        app.world_mut().spawn((
            ScenarioAreaMarker,
            EntityId::new("ring".to_string()),
            RigidBody::Static,
            Collider::sphere(50.0),
            Sensor,
            Transform::IDENTITY,
        ));
        for _ in 0..25 {
            app.update();
        }
        assert!(
            entered(&app),
            "spawning a trigger around a body must fire OnEnter (fresh contact pair)"
        );
    }

    /// A body that DESPAWNS inside a live area must take its occupancy row with
    /// it. avian fires no `CollisionEnd` for a despawned collider, so the row
    /// would otherwise stay at its non-zero count forever and the area could
    /// never be driven back to empty - the `OnExit` a scenario gates on would
    /// never fire again for that area.
    #[test]
    fn a_body_despawned_inside_an_area_drops_its_occupancy() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            PhysicsPlugins::default(),
        ));
        app.insert_resource(Gravity(Vec3::ZERO));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.02,
        )));
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_plugins(ScenarioAreaPlugin);
        app.finish();

        let ship = app
            .world_mut()
            .spawn((
                EntityId::new("ship".to_string()),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                RigidBody::Dynamic,
                Collider::sphere(0.5),
                ColliderDensity(1.0),
                Transform::IDENTITY,
            ))
            .id();
        app.world_mut().spawn((
            ScenarioAreaMarker,
            EntityId::new("ring".to_string()),
            RigidBody::Static,
            Collider::sphere(50.0),
            Sensor,
            Transform::IDENTITY,
        ));
        for _ in 0..25 {
            app.update();
        }
        assert!(
            !app.world().resource::<AreaOccupancy>().0.is_empty(),
            "delivery guard: the body must be counted as inside first"
        );

        app.world_mut().entity_mut(ship).despawn();
        app.update();

        assert!(
            app.world().resource::<AreaOccupancy>().0.is_empty(),
            "the despawned body's row must not outlive it"
        );
    }

    /// A compound body that LOSES a collider inside an area must still be able
    /// to leave it. A ship sheds colliders as it is shot apart - destroyed
    /// sections despawn, and their skin plates go with them - and avian fires no
    /// `CollisionEnd` for a collider that no longer exists. The counter this
    /// replaced could only climb: a block gunship fighting inside a menu-duel
    /// trigger volume took 270 starts against 149 ends, so the area never
    /// reported it leaving and an out-of-bounds rule built on `OnExit` never
    /// fired.
    #[test]
    fn a_compound_body_that_loses_a_collider_can_still_leave() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            PhysicsPlugins::default(),
        ));
        app.insert_resource(Gravity(Vec3::ZERO));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.02,
        )));
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_plugins(ScenarioAreaPlugin);
        app.finish();

        let mut handler = EventHandler::<NovaEventWorld>::from(crate::events::EventConfig::OnExit);
        handler.add_filter(EventFilterConfig::Entity(EntityFilterConfig {
            id: Some("ring".to_string()),
            other_id: Some("ship".to_string()),
            ..Default::default()
        }));
        handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
            key: "left".to_string(),
            expression: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                VariableFactorNode::new_literal(VariableLiteral::Boolean(true)),
            )),
        }));
        app.world_mut().spawn(handler);
        let left = |app: &App| -> bool {
            matches!(
                app.world()
                    .resource::<NovaEventWorld>()
                    .get_variable("left"),
                Some(VariableLiteral::Boolean(true))
            )
        };

        let ship = app
            .world_mut()
            .spawn((
                EntityId::new("ship".to_string()),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                RigidBody::Dynamic,
                Transform::IDENTITY,
            ))
            .id();
        let sections: Vec<Entity> = [-0.4_f32, 0.0, 0.4]
            .into_iter()
            .map(|dx| {
                app.world_mut()
                    .spawn((
                        Collider::sphere(0.5),
                        ColliderDensity(1.0),
                        Transform::from_xyz(dx, 0.0, 0.0),
                        ChildOf(ship),
                    ))
                    .id()
            })
            .collect();
        app.world_mut().spawn((
            ScenarioAreaMarker,
            EntityId::new("ring".to_string()),
            RigidBody::Static,
            Collider::sphere(50.0),
            Sensor,
            Transform::IDENTITY,
        ));
        for _ in 0..25 {
            app.update();
        }
        assert!(
            !app.world().resource::<AreaOccupancy>().0.is_empty(),
            "delivery guard: the whole body must be counted as inside first"
        );

        // One section is shot off INSIDE the area: its collider despawns and
        // avian will never report an end for it.
        app.world_mut().entity_mut(sections[0]).despawn();
        app.update();
        assert!(!left(&app), "losing a section is not leaving");

        // The rest of the ship flies out.
        app.world_mut()
            .entity_mut(ship)
            .insert(LinearVelocity(Vec3::new(200.0, 0.0, 0.0)));
        for _ in 0..60 {
            app.update();
        }

        assert!(
            left(&app),
            "a body that lost a collider inside the area must still fire OnExit"
        );
    }

    /// A section SEVERED inside an area moves to a rigid body of its own, and
    /// the occupancy row has to move with it. avian re-links the collider to
    /// the wreck and reports that collider's end against the WRECK, so a row
    /// still filed under the ship keeps an entry nothing can ever remove - the
    /// same dead end the shed-collider case has, reached by a ship breaking up
    /// rather than by a section dying.
    #[test]
    fn a_section_severed_inside_an_area_leaves_with_the_body_it_joins() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            PhysicsPlugins::default(),
        ));
        app.insert_resource(Gravity(Vec3::ZERO));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.02,
        )));
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_plugins(ScenarioAreaPlugin);
        app.finish();

        let mut handler = EventHandler::<NovaEventWorld>::from(crate::events::EventConfig::OnExit);
        handler.add_filter(EventFilterConfig::Entity(EntityFilterConfig {
            id: Some("ring".to_string()),
            other_id: Some("ship".to_string()),
            ..Default::default()
        }));
        handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
            key: "left".to_string(),
            expression: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                VariableFactorNode::new_literal(VariableLiteral::Boolean(true)),
            )),
        }));
        app.world_mut().spawn(handler);
        let left = |app: &App| -> bool {
            matches!(
                app.world()
                    .resource::<NovaEventWorld>()
                    .get_variable("left"),
                Some(VariableLiteral::Boolean(true))
            )
        };

        let ship = app
            .world_mut()
            .spawn((
                EntityId::new("ship".to_string()),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                RigidBody::Dynamic,
                Transform::IDENTITY,
            ))
            .id();
        let sections: Vec<Entity> = [-0.4_f32, 0.0, 0.4]
            .into_iter()
            .map(|dx| {
                app.world_mut()
                    .spawn((
                        Collider::sphere(0.5),
                        ColliderDensity(1.0),
                        Transform::from_xyz(dx, 0.0, 0.0),
                        ChildOf(ship),
                    ))
                    .id()
            })
            .collect();
        app.world_mut().spawn((
            ScenarioAreaMarker,
            EntityId::new("ring".to_string()),
            RigidBody::Static,
            Collider::sphere(50.0),
            Sensor,
            Transform::IDENTITY,
        ));
        for _ in 0..25 {
            app.update();
        }
        assert!(
            !app.world().resource::<AreaOccupancy>().0.is_empty(),
            "delivery guard: the whole body must be counted as inside first"
        );

        // The hull parts company INSIDE the area: one section becomes the
        // wreck's collider instead of the ship's, exactly as avian re-links it
        // when a component detaches.
        let wreck = app
            .world_mut()
            .spawn((RigidBody::Dynamic, Transform::IDENTITY))
            .id();
        app.world_mut()
            .entity_mut(sections[0])
            .insert(ChildOf(wreck));
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(
            app.world().get::<ColliderOf>(sections[0]).map(|of| of.body),
            Some(wreck),
            "delivery guard: avian has to re-link the severed collider"
        );
        assert!(!left(&app), "shedding a section is not leaving");

        // What is left of the ship flies out. The severed collider stays
        // behind, and its end will be reported against the wreck.
        app.world_mut()
            .entity_mut(ship)
            .insert(LinearVelocity(Vec3::new(200.0, 0.0, 0.0)));
        for _ in 0..60 {
            app.update();
        }

        assert!(
            left(&app),
            "a body that lost a collider to a sever must still fire OnExit"
        );
    }

    /// A COMPOUND body - one rigid body wearing many section colliders, like a
    /// spaceship - must fire exactly ONE OnEnter, not one per collider. Regression
    /// for an 18-section modelled hull triple-triggering an area handler
    /// (despawning it several times and over-counting the tally). Counts
    /// OnEnter deliveries by incrementing a variable each fire.
    #[test]
    fn a_compound_body_fires_one_on_enter() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            PhysicsPlugins::default(),
        ));
        app.insert_resource(Gravity(Vec3::ZERO));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.02,
        )));
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_plugins(ScenarioAreaPlugin);
        app.finish();

        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .insert_variable("enters".to_string(), VariableLiteral::Number(0.0));
        let mut handler = EventHandler::<NovaEventWorld>::from(crate::events::EventConfig::OnEnter);
        handler.add_filter(EventFilterConfig::Entity(EntityFilterConfig {
            id: Some("ring".to_string()),
            other_id: Some("ship".to_string()),
            ..Default::default()
        }));
        // enters = enters + 1 on every OnEnter delivery.
        handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
            key: "enters".to_string(),
            expression: VariableExpressionNode::new_add(
                VariableTermNode::new_factor(VariableFactorNode::new_name("enters".to_string())),
                VariableExpressionNode::new_term(VariableTermNode::new_factor(
                    VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                )),
            ),
        }));
        app.world_mut().spawn(handler);
        let enters = |app: &App| -> f64 {
            match app
                .world()
                .resource::<NovaEventWorld>()
                .get_variable("enters")
            {
                Some(VariableLiteral::Number(n)) => *n,
                _ => -1.0,
            }
        };

        // A compound body: ONE rigid body wearing three section colliders (as a
        // ship's sections all share the ship's rigid body).
        let ship = app
            .world_mut()
            .spawn((
                EntityId::new("ship".to_string()),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                RigidBody::Dynamic,
                Transform::IDENTITY,
            ))
            .id();
        for dx in [-0.4_f32, 0.0, 0.4] {
            app.world_mut().spawn((
                Collider::sphere(0.5),
                ColliderDensity(1.0),
                Transform::from_xyz(dx, 0.0, 0.0),
                ChildOf(ship),
            ));
        }
        for _ in 0..5 {
            app.update();
        }
        assert_eq!(enters(&app), 0.0, "no area yet");

        app.world_mut().spawn((
            ScenarioAreaMarker,
            EntityId::new("ring".to_string()),
            RigidBody::Static,
            Collider::sphere(50.0),
            Sensor,
            Transform::IDENTITY,
        ));
        for _ in 0..25 {
            app.update();
        }
        assert_eq!(
            enters(&app),
            1.0,
            "a compound body fires exactly one OnEnter, not one per section collider"
        );
    }

    /// A count of one scenario event, `key += 1` on every `event` that names
    /// the area `ring` and the body `ship`.
    fn ring_counter(app: &mut App, event: crate::events::EventConfig, key: &str) {
        let mut handler = EventHandler::<NovaEventWorld>::from(event);
        handler.add_filter(EventFilterConfig::Entity(EntityFilterConfig {
            id: Some("ring".to_string()),
            other_id: Some("ship".to_string()),
            ..Default::default()
        }));
        handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
            key: key.to_string(),
            expression: VariableExpressionNode::new_add(
                VariableTermNode::new_factor(VariableFactorNode::new_name(key.to_string())),
                VariableExpressionNode::new_term(VariableTermNode::new_factor(
                    VariableFactorNode::new_literal(VariableLiteral::Number(1.0)),
                )),
            ),
        }));
        app.world_mut().spawn(handler);
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .insert_variable(key.to_string(), VariableLiteral::Number(0.0));
    }

    fn ring_count(app: &App, key: &str) -> f64 {
        match app.world().resource::<NovaEventWorld>().get_variable(key) {
            Some(VariableLiteral::Number(n)) => *n,
            other => panic!("{key} count missing: {other:?}"),
        }
    }

    /// The physics rig every occupancy proof runs on.
    fn occupancy_rig() -> App {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            PhysicsPlugins::default(),
        ));
        app.insert_resource(Gravity(Vec3::ZERO));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.02,
        )));
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_plugins(ScenarioAreaPlugin);
        app.finish();
        ring_counter(&mut app, crate::events::EventConfig::OnEnter, "enters");
        ring_counter(&mut app, crate::events::EventConfig::OnExit, "exits");
        app
    }

    /// The area `ring` and the body `ship` inside it, as a scenario spawns
    /// them and as a Load spawns them back.
    fn spawn_ring_and_ship(app: &mut App) -> Entity {
        app.world_mut().spawn((
            ScenarioAreaMarker,
            EntityId::new("ring".to_string()),
            RigidBody::Static,
            Collider::sphere(50.0),
            Sensor,
            Transform::IDENTITY,
        ));
        app.world_mut()
            .spawn((
                EntityId::new("ship".to_string()),
                EntityTypeName::new(SPACESHIP_TYPE_NAME),
                RigidBody::Dynamic,
                Collider::sphere(0.5),
                ColliderDensity(1.0),
                Transform::from_xyz(10.0, 0.0, 0.0),
            ))
            .id()
    }

    /// A body saved inside an area loads inside it: the entry was reported
    /// before the save, so the Load fires no second `OnEnter`, and the body
    /// leaving fires the one `OnExit`. A second save equals the first.
    #[test]
    fn a_body_saved_inside_an_area_loads_inside_it_without_a_second_enter() {
        let mut app = occupancy_rig();
        spawn_ring_and_ship(&mut app);
        for _ in 0..25 {
            app.update();
        }
        assert_eq!(ring_count(&app, "enters"), 1.0, "the run reports the entry");
        let saved = saved_area_occupants(app.world());
        assert_eq!(
            saved,
            vec![crate::resume::SavedAreaOccupant {
                area: "ring".to_string(),
                body: "ship".to_string(),
            }]
        );

        // The Load: a fresh world, the same two bodies where they were.
        let mut app = occupancy_rig();
        app.world_mut()
            .resource_mut::<NovaEventWorld>()
            .insert_variable("enters".to_string(), VariableLiteral::Number(1.0));
        resume_area_occupants(app.world_mut(), &saved);
        assert_eq!(
            saved_area_occupants(app.world()),
            saved,
            "a save before the contact keeps the pair"
        );
        let ship = spawn_ring_and_ship(&mut app);
        for _ in 0..25 {
            app.update();
        }
        assert_eq!(
            ring_count(&app, "enters"),
            1.0,
            "a body loaded inside the area it was saved in fires no second OnEnter"
        );
        assert_eq!(
            saved_area_occupants(app.world()),
            saved,
            "a second save equals the first"
        );

        app.world_mut()
            .entity_mut(ship)
            .insert(LinearVelocity(Vec3::new(200.0, 0.0, 0.0)));
        for _ in 0..50 {
            app.update();
        }
        assert_eq!(
            ring_count(&app, "exits"),
            1.0,
            "and leaving fires one OnExit"
        );
    }

    /// A Load puts back the bodies a save counted inside an area. One that is
    /// inside meets its contact and reports no second `OnEnter`. One that
    /// loaded outside never meets its contact: its pair is dropped after the
    /// physics steps that would have reported it, so nothing is left over,
    /// and its next real entry reports `OnEnter`.
    #[test]
    fn a_resumed_area_occupant_that_loaded_outside_is_dropped_and_enters_again() {
        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            PhysicsPlugins::default(),
        ));
        app.insert_resource(Gravity(Vec3::ZERO));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.02,
        )));
        app.add_plugins(GameEventsPlugin::<NovaEventWorld>::default());
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.add_plugins(ScenarioAreaPlugin);
        app.finish();

        let mut handler = EventHandler::<NovaEventWorld>::from(crate::events::EventConfig::OnEnter);
        handler.add_filter(EventFilterConfig::Entity(EntityFilterConfig {
            id: Some("ring".to_string()),
            ..Default::default()
        }));
        handler.add_action(EventActionConfig::VariableSet(VariableSetActionConfig {
            key: "entered".to_string(),
            expression: VariableExpressionNode::new_term(VariableTermNode::new_factor(
                VariableFactorNode::new_literal(VariableLiteral::Boolean(true)),
            )),
        }));
        app.world_mut().spawn(handler);
        let entered = |app: &App| -> bool {
            matches!(
                app.world()
                    .resource::<NovaEventWorld>()
                    .get_variable("entered"),
                Some(VariableLiteral::Boolean(true))
            )
        };
        let pair = |body: &str| crate::resume::SavedAreaOccupant {
            area: "ring".to_string(),
            body: body.to_string(),
        };
        resume_area_occupants(app.world_mut(), &[pair("inside"), pair("outside")]);
        let ship = |app: &mut App, id: &str, at: Vec3| {
            app.world_mut()
                .spawn((
                    EntityId::new(id.to_string()),
                    EntityTypeName::new(SPACESHIP_TYPE_NAME),
                    RigidBody::Dynamic,
                    Collider::sphere(0.5),
                    ColliderDensity(1.0),
                    Transform::from_translation(at),
                ))
                .id()
        };
        ship(&mut app, "inside", Vec3::ZERO);
        let outside = ship(&mut app, "outside", Vec3::new(500.0, 0.0, 0.0));
        app.world_mut().spawn((
            ScenarioAreaMarker,
            EntityId::new("ring".to_string()),
            RigidBody::Static,
            Collider::sphere(50.0),
            Sensor,
            Transform::IDENTITY,
        ));
        for _ in 0..25 {
            app.update();
        }
        assert!(!entered(&app), "the body inside reports no second entry");
        assert!(
            app.world().resource::<ResumedAreaOccupants>().0.is_empty(),
            "no resumed pair is left over"
        );
        assert_eq!(
            saved_area_occupants(app.world()),
            vec![pair("inside")],
            "a save counts only the body inside"
        );

        app.world_mut()
            .entity_mut(outside)
            .insert(Position(Vec3::ZERO));
        for _ in 0..25 {
            app.update();
        }
        assert!(entered(&app), "its next real entry reports OnEnter");
    }
}
