//! Contacts that must go before avian drops them itself.
//!
//! avian writes the two bodies of a contact pair once, when the broad phase
//! makes the pair. A collider that changes body keeps its pairs, and each one
//! still names the body the collider left. The solver then pushes that body,
//! and panics when both bodies a pair names are gone by the time its colliders
//! touch. Sections change body whenever a hull breaks in two.
//! [`ContactDropPlugin`] drops such pairs; the next broad phase makes them
//! again with the bodies the colliders have now.

use avian3d::{
    collision::{
        contact_types::ContactId,
        narrow_phase::{ContactStatusChange, ContactStatusChangeQueue},
    },
    data_structures::pair_key::PairKey,
    prelude::*,
};
use bevy::{
    ecs::{entity_disabling::Disabled, system::SystemParam},
    prelude::*,
};

/// The contact drop plugin and its system parameter.
pub mod prelude {
    pub use super::{ContactDrop, ContactDropPlugin};
}

/// Drops the contact pairs of a collider that changes body.
pub struct ContactDropPlugin;

impl Plugin for ContactDropPlugin {
    fn build(&self, app: &mut App) {
        app.add_observer(drop_contacts_of_a_past_body);
    }
}

/// Takes contact pairs out of the [`ContactGraph`], and queues each touching
/// one for the solver to unlink from its constraint graph and island.
#[derive(SystemParam)]
pub struct ContactDrop<'w, 's> {
    graph: ResMut<'w, ContactGraph>,
    changes: ResMut<'w, ContactStatusChangeQueue>,
    colliding: Query<'w, 's, &'static mut CollidingEntities, Allow<Disabled>>,
    ended: MessageWriter<'w, CollisionEnd>,
}

impl ContactDrop<'_, '_> {
    /// The pairs `collider` is in.
    pub fn contacts_with(&self, collider: Entity) -> impl Iterator<Item = &ContactEdge> {
        self.graph.contact_edges_with(collider)
    }

    /// Drop one pair, as avian does when its colliders part.
    pub fn drop_contact(&mut self, contact_id: ContactId) {
        let Some(edge) = self.graph.get_edge_by_id(contact_id) else {
            return;
        };
        let (collider1, collider2) = (edge.collider1, edge.collider2);
        let (body1, body2) = (edge.body1, edge.body2);

        if edge.is_touching() {
            if edge.events_enabled() {
                self.ended.write(CollisionEnd {
                    collider1,
                    collider2,
                    body1,
                    body2,
                });
            }
            for (entity, other) in [(collider1, collider2), (collider2, collider1)] {
                if let Ok(mut entities) = self.colliding.get_mut(entity) {
                    entities.remove(&other);
                }
            }
            if let (Some(body1), Some(body2)) = (body1, body2) {
                self.changes
                    .push(ContactStatusChange::StoppedGeneratingConstraints {
                        contact_id,
                        body1,
                        body2,
                    });
            }
        }
        let pair_key = PairKey::new(collider1.index_u32(), collider2.index_u32());
        self.graph.remove_edge_by_id(&pair_key, contact_id);
    }
}

fn drop_contacts_of_a_past_body(
    attached: On<Insert<ColliderOf>>,
    q_colliders: Query<&ColliderOf>,
    mut contacts: ContactDrop,
) {
    let collider = attached.entity;
    let Ok(&ColliderOf { body }) = q_colliders.get(collider) else {
        return;
    };
    let past: Vec<ContactId> = contacts
        .contacts_with(collider)
        .filter(|edge| {
            let named = if edge.collider1 == collider {
                edge.body1
            } else {
                edge.body2
            };
            named != Some(body)
        })
        .map(|edge| edge.id)
        .collect();
    for contact_id in past {
        contacts.drop_contact(contact_id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::unfinished_integrity_physics_app;

    /// Two bodies whose colliders are near enough for a contact pair but do
    /// not touch. Each collider moves to a body of its own, as a section does
    /// when its hull breaks, the first bodies go, and only then do the
    /// colliders meet.
    #[test]
    fn colliders_that_left_dead_bodies_still_collide() {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(ContactDropPlugin);
        app.finish();
        let body = |x: f32| {
            (
                RigidBody::Dynamic,
                GravityScale(0.0),
                Transform::from_xyz(x, 0.0, 0.0),
            )
        };
        let (left, right) = (-0.52, 0.52);
        let mut pairs = Vec::new();
        for x in [left, right] {
            let hull = app.world_mut().spawn(body(x)).id();
            let section = app
                .world_mut()
                .spawn((Collider::cuboid(1.0, 1.0, 1.0), ChildOf(hull)))
                .id();
            pairs.push((hull, section));
        }
        for _ in 0..3 {
            app.update();
        }
        let [(hull1, section1), (hull2, section2)] = pairs[..] else {
            unreachable!()
        };
        let graph = app.world().resource::<ContactGraph>();
        let (edge, _) = graph.get(section1, section2).expect("the pair is made");
        assert!(!edge.is_touching(), "the sections do not touch yet");

        let mut wrecks = Vec::new();
        for (section, x, speed) in [(section1, left, 1.0), (section2, right, -1.0)] {
            let wreck = app
                .world_mut()
                .spawn((body(x), LinearVelocity(Vec3::X * speed)))
                .id();
            app.world_mut().entity_mut(section).insert(ChildOf(wreck));
            wrecks.push(wreck);
        }
        app.world_mut().despawn(hull1);
        app.world_mut().despawn(hull2);
        for _ in 0..30 {
            app.update();
        }

        let graph = app.world().resource::<ContactGraph>();
        let (edge, _) = graph.get(section1, section2).expect("the sections meet");
        assert!(edge.is_touching());
        let mut named = [edge.body1, edge.body2];
        named.sort();
        wrecks.sort();
        assert_eq!(named, [Some(wrecks[0]), Some(wrecks[1])]);
    }
}
