//! The delay on ordinary ship acquisition. A remembered contact can keep the
//! observer alert, but only a clear current contact can be targeted.

use bevy::prelude::*;

/// How many times slower suspicion drains out of sight than it builds in sight.
const SUSPICION_DRAIN_FACTOR: f32 = 2.0;
/// The same for an observer that has detected its contact and searches for it.
const ALERT_DRAIN_FACTOR: f32 = 5.0;

/// Suspicion of one ship. At full suspicion the observer has detected it, and
/// stays alert until the suspicion has drained to nothing. An alerted observer
/// detects any other hostile at one look, and holds that one instead.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
#[reflect(Component)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AIDetection {
    seconds_to_detect: f32,
    progress: f32,
    alerted: bool,
    #[cfg_attr(feature = "serde", serde(skip))]
    pub(super) contact: Option<Entity>,
}

impl AIDetection {
    /// Start with no contact or suspicion. Omitting the component gives
    /// instant acquisition. Wire only validated, positive buildup times.
    pub fn new(seconds_to_detect: f32) -> Self {
        assert!(seconds_to_detect.is_finite() && seconds_to_detect > 0.0);
        Self {
            seconds_to_detect,
            progress: 0.0,
            alerted: false,
            contact: None,
        }
    }

    /// The share of the detection timer aimed at this ship.
    pub fn progress_for(&self, ship: Entity) -> f32 {
        if self.contact == Some(ship) {
            self.progress
        } else {
            0.0
        }
    }

    /// Whether this ship was detected and the observer has not given up on it.
    pub fn alerted_to(&self, ship: Entity) -> bool {
        self.alerted && self.contact == Some(ship)
    }

    /// Whether some contact was detected, in sight or not.
    pub(super) fn alerted(&self) -> bool {
        self.alerted
    }

    pub(super) fn alert_on(&mut self, ship: Entity) {
        self.contact = Some(ship);
        self.progress = 1.0;
        self.alerted = true;
    }

    pub(super) fn clear(&mut self) {
        self.contact = None;
        self.progress = 0.0;
        self.alerted = false;
    }

    /// Update from this frame's in-range, visible contact. Return a ship only
    /// when it is visible and fully detected.
    pub(super) fn observe(&mut self, visible: Option<Entity>, dt: f32) -> Option<Entity> {
        let share = dt / self.seconds_to_detect;
        if let Some(ship) = visible {
            if self.contact != Some(ship) && !self.alerted {
                self.clear();
                self.contact = Some(ship);
            }
            self.progress += share;
            // One look is enough for an observer that searches.
            if self.alerted || self.progress >= 1.0 {
                self.alert_on(ship);
            }
            return self.alerted.then_some(ship);
        }

        if self.contact.is_some() {
            self.progress -= share
                / if self.alerted {
                    ALERT_DRAIN_FACTOR
                } else {
                    SUSPICION_DRAIN_FACTOR
                };
            if self.progress <= 0.0 {
                self.clear();
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suspicion_fills_in_the_open_and_drains_at_half_the_rate_behind_cover() {
        let ship = World::new().spawn_empty().id();
        let mut detection = AIDetection::new(4.0);

        assert_eq!(detection.observe(Some(ship), 2.0), None);
        assert_eq!(detection.progress_for(ship), 0.5);
        assert_eq!(detection.observe(None, 2.0), None);
        assert_eq!(detection.progress_for(ship), 0.25);
        assert_eq!(detection.observe(Some(ship), 3.0), Some(ship));
        assert!(detection.alerted_to(ship));
    }

    #[test]
    fn an_alert_drains_five_times_slower_and_one_look_fills_it_again() {
        let ship = World::new().spawn_empty().id();
        let mut detection = AIDetection::new(2.0);

        assert_eq!(detection.observe(Some(ship), 2.0), Some(ship));
        assert_eq!(detection.observe(None, 5.0), None);
        assert_eq!(detection.progress_for(ship), 0.5);
        assert!(detection.alerted_to(ship), "the observer still searches");
        assert_eq!(detection.observe(Some(ship), 0.0), Some(ship));
        assert_eq!(detection.progress_for(ship), 1.0);
        assert_eq!(detection.observe(None, 10.0), None);
        assert!(!detection.alerted_to(ship), "the observer gave up");
        assert_eq!(detection.observe(Some(ship), 1.0), None);
    }

    #[test]
    fn an_alerted_observer_takes_the_next_hostile_at_one_look() {
        let mut world = World::new();
        let [first, second] = [(); 2].map(|()| world.spawn_empty().id());
        let mut detection = AIDetection::new(4.0);

        assert_eq!(detection.observe(Some(first), 2.0), None);
        assert_eq!(detection.observe(Some(second), 2.0), None);
        assert_eq!(detection.progress_for(second), 0.5, "a new suspicion");
        assert_eq!(detection.observe(Some(second), 2.0), Some(second));
        assert_eq!(detection.observe(Some(first), 0.0), Some(first));
        assert!(detection.alerted_to(first));
    }

    #[test]
    fn only_a_configured_observer_delays_acquisition() {
        use avian3d::prelude::RigidBody;
        use nova_gameplay::prelude::{PlayerSpaceshipMarker, SpaceshipRootMarker};

        use crate::{
            input::ai::{ai_test_world, sense_and_pick},
            prelude::*,
        };

        let mut world = ai_test_world();
        let observer = world
            .spawn((AISpaceshipMarker, RigidBody::Dynamic, Transform::default()))
            .id();
        let sentry = world
            .spawn((
                AISpaceshipMarker,
                RigidBody::Dynamic,
                Transform::from_xyz(0.0, 0.0, 50.0),
                AIDetection::new(4.0),
            ))
            .id();
        let ship = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                RigidBody::Dynamic,
                Transform::from_xyz(50.0, 0.0, 0.0),
            ))
            .id();

        for seconds in [1, 3] {
            world
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs(seconds));
            sense_and_pick(&mut world);
            assert_eq!(world.get::<AITarget>(observer).unwrap().0, Some(ship));
            let expected = (seconds == 3).then_some(ship);
            assert_eq!(world.get::<AITarget>(sentry).unwrap().0, expected);
        }
    }

    #[test]
    fn an_alerted_observer_forgets_a_contact_that_flies_out_of_range() {
        use avian3d::prelude::RigidBody;
        use nova_gameplay::prelude::{PlayerSpaceshipMarker, SpaceshipRootMarker};

        use crate::{
            input::ai::{ai_test_world, sense_and_pick},
            prelude::*,
        };

        let mut world = ai_test_world();
        let sentry = world
            .spawn((
                AISpaceshipMarker,
                RigidBody::Dynamic,
                Transform::default(),
                AIEngageRange(100.0),
                AIDetection::new(1.0),
            ))
            .id();
        let ship = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                RigidBody::Dynamic,
                Transform::from_xyz(50.0, 0.0, 0.0),
            ))
            .id();

        // Detected close by, still held just past the range, lost beyond it.
        for (x, target, progress) in [
            (50.0, Some(ship), 1.0),
            (120.0, Some(ship), 1.0),
            (130.0, None, 0.8),
        ] {
            world.get_mut::<Transform>(ship).unwrap().translation.x = x;
            world
                .resource_mut::<Time>()
                .advance_by(std::time::Duration::from_secs(1));
            sense_and_pick(&mut world);
            assert_eq!(world.get::<AITarget>(sentry).unwrap().0, target, "at {x}");
            let detection = world.get::<AIDetection>(sentry).unwrap();
            assert_eq!(detection.progress_for(ship), progress, "at {x}");
        }
        world
            .resource_mut::<Time>()
            .advance_by(std::time::Duration::from_secs(5));
        sense_and_pick(&mut world);
        let detection = world.get::<AIDetection>(sentry).unwrap();
        assert_eq!(detection.progress_for(ship), 0.0);
    }

    #[test]
    fn thaw_restores_suspicion_for_the_contact_with_the_same_id() {
        use nova_events::prelude::EntityId;
        use nova_gameplay::prelude::SpaceshipRootMarker;

        use crate::prelude::{freeze_ai, resolve_thawed_ship_refs, thaw_ai, AISpaceshipMarker};

        let mut world = World::new();
        world.init_resource::<Time<Virtual>>();
        let target = world
            .spawn((SpaceshipRootMarker, EntityId::new("contact")))
            .id();
        let mut detection = AIDetection::new(4.0);
        detection.observe(Some(target), 1.0);
        let sentry = world.spawn((AISpaceshipMarker, detection)).id();
        let frozen = freeze_ai(&world, sentry).unwrap();

        world.despawn(target);
        world.despawn(sentry);
        let new_target = world
            .spawn((SpaceshipRootMarker, EntityId::new("contact")))
            .id();
        let new_sentry = world.spawn(AISpaceshipMarker).id();
        thaw_ai(&mut world.commands().entity(new_sentry), frozen);
        world.flush();
        resolve_thawed_ship_refs(&mut world, true);

        let detection = world.get::<AIDetection>(new_sentry).unwrap();
        assert_eq!(detection.progress_for(new_target), 0.25);
        assert_eq!(detection.progress_for(target), 0.0);
    }
}
