//! Line of sight for the lock: a radio link, and what stops it.
//!
//! A lock is a radio link between the scanner and the body it holds, so a body
//! that is opaque to radar ([`RadarOccluder`]) standing on that line breaks it.
//! The rule is one ray, asked at collection time, so the radar pick, lock
//! validity and the threat set cannot disagree about what the ship can see.
//!
//! It lives here rather than in the player's targeting because the AI's own
//! acquisition asks the same question of the same world: a hostile cannot
//! pick a ship it has no line to either.

use avian3d::prelude::*;
use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::Meters;

use crate::prelude::*;

/// How near a ship or a torpedo must be for the scanner to find it through a
/// cloud. At this range the pilot sees it in the dust by eye.
const CLOUD_BURN_THROUGH: Meters = Meters(200.0);

/// The spatial half of the lock scanner: what stands between the ship and a
/// body it might otherwise lock.
///
/// A [`SystemParam`] rather than a free function taking six arguments, because
/// every caller needs the same three world reads and none of them needs to
/// know that a ray cast is how the question is answered.
#[derive(SystemParam)]
pub(crate) struct RadarScan<'w, 's> {
    spatial: SpatialQuery<'w, 's>,
    /// Every collider that stops radar. The marker rides the COLLIDER (see
    /// [`RadarOccluder`]), which is what the ray meets.
    occluders: Query<'w, 's, &'static RadarOccluder>,
    /// Which body a collider belongs to - avian's own mapping, the same one
    /// the AI's line-of-FIRE gate reads, so a nested collider resolves to
    /// the body a lock actually names.
    collider_of: Query<'w, 's, &'static ColliderOf>,
}

impl RadarScan<'_, '_> {
    /// Whether a body that stops radar stands between `scanner` at `origin` and
    /// the target `body` at `at`. `hides_in_clouds` says whether a
    /// [`RadarOccluder::Cloud`] stops the signal to this target. It does so only
    /// beyond [`CLOUD_BURN_THROUGH`].
    ///
    /// Neither end of the line blocks itself. For the target that is what makes
    /// a rock lockable at all: the ray to its centre goes through its own hull
    /// to get there. For the scanner it is not yet load-bearing - no ship hull
    /// carries [`RadarOccluder`] today - but `origin` is INSIDE the scanner's
    /// own hull, and a solid cast from inside a collider returns distance zero,
    /// so the day a hull occludes (a picket screening its wingman) every ship
    /// would blind itself instantly. The sibling line-of-FIRE gate excludes the
    /// shooter for the same reason.
    pub(crate) fn is_occluded(
        &self,
        scanner: Entity,
        origin: Vec3,
        at: Vec3,
        body: Entity,
        hides_in_clouds: bool,
    ) -> bool {
        let reach = at - origin;
        let Ok(direction) = Dir3::new(reach) else {
            // The scanner is standing on the body. Nothing can be between them.
            return false;
        };
        let hides_in_clouds = hides_in_clouds && reach.length() > CLOUD_BURN_THROUGH.to_engine();
        self.spatial
            .cast_ray_predicate(
                origin,
                direction,
                reach.length(),
                // Solid: a ray that starts inside an occluder is inside cover,
                // not looking out of a hollow shell.
                true,
                &SpatialQueryFilter::default(),
                &|collider| self.stops_radar_between(collider, scanner, body, hides_in_clouds),
            )
            .is_some()
    }

    /// Whether `collider` is opaque to radar on the line from `scanner` to
    /// `body` - which the colliders of either end are not.
    ///
    /// An occluding collider avian cannot attribute to a body counts as
    /// cover: failing closed loses a lock, failing open locks through a
    /// world.
    fn stops_radar_between(
        &self,
        collider: Entity,
        scanner: Entity,
        body: Entity,
        hides_in_clouds: bool,
    ) -> bool {
        match self.occluders.get(collider) {
            Ok(RadarOccluder::Solid) => {}
            Ok(RadarOccluder::Cloud) if hides_in_clouds => {}
            _ => return false,
        }
        let Ok(owner) = self.collider_of.get(collider).map(|of| of.body) else {
            return true;
        };
        owner != body && owner != scanner
    }
}

#[cfg(test)]
mod tests {
    use avian3d::prelude::*;
    use bevy::{ecs::system::RunSystemOnce, prelude::*};
    use nova_events::prelude::Meters;
    use nova_gameplay::{
        prelude::*,
        test_support::{settle, unfinished_integrity_physics_app},
    };

    use super::{RadarOccluder, RadarScan};
    use crate::prelude::*;

    #[derive(Resource)]
    struct Sightline {
        scanner: Entity,
        origin: Vec3,
        at: Vec3,
        body: Entity,
        hides_in_clouds: bool,
        blocked: bool,
    }

    fn answer_the_sightline(scan: RadarScan, mut line: ResMut<Sightline>) {
        line.blocked = scan.is_occluded(
            line.scanner,
            line.origin,
            line.at,
            line.body,
            line.hides_in_clouds,
        );
    }

    fn spawn_cover(app: &mut App, at: Vec3, radius: f32, cover: RadarOccluder) -> Entity {
        let body = app
            .world_mut()
            .spawn((
                Name::new("cover"),
                RigidBody::Dynamic,
                Transform::from_translation(at),
            ))
            .id();
        app.world_mut().spawn((
            ChildOf(body),
            Transform::default(),
            Collider::sphere(radius),
            ColliderDensity(1.0),
            cover,
        ));
        body
    }

    fn spawn_contact(app: &mut App, at: Vec3) -> Entity {
        app.world_mut()
            .spawn((
                Name::new("contact"),
                SpaceshipRootMarker,
                AISpaceshipMarker,
                RigidBody::Dynamic,
                Transform::from_translation(at),
            ))
            .id()
    }

    fn blocked(app: &mut App, at: Vec3, body: Entity, hides_in_clouds: bool) -> bool {
        let scanner = app.world_mut().spawn(Name::new("scanner")).id();
        app.insert_resource(Sightline {
            scanner,
            origin: Vec3::ZERO,
            at,
            body,
            hides_in_clouds,
            blocked: false,
        });
        app.world_mut()
            .run_system_once(answer_the_sightline)
            .unwrap();
        app.world().resource::<Sightline>().blocked
    }

    #[test]
    fn a_rock_between_the_ship_and_a_contact_stops_the_radar() {
        let mut app = unfinished_integrity_physics_app();
        let contact = spawn_contact(&mut app, Vec3::new(0.0, 0.0, -400.0));
        let halfway = Vec3::new(0.0, 0.0, -200.0);
        spawn_cover(&mut app, halfway, 50.0, RadarOccluder::Solid);
        app.finish();
        settle(&mut app);
        for hides_in_clouds in [true, false] {
            assert!(blocked(
                &mut app,
                Vec3::new(0.0, 0.0, -400.0),
                contact,
                hides_in_clouds
            ));
        }
    }

    #[test]
    fn a_cloud_hides_only_what_hides_in_clouds_also_from_inside() {
        let at = Vec3::new(0.0, 0.0, -400.0);
        for cloud in [Vec3::new(0.0, 0.0, -200.0), Vec3::ZERO, at] {
            let mut app = unfinished_integrity_physics_app();
            let contact = spawn_contact(&mut app, at);
            spawn_cover(&mut app, cloud, 50.0, RadarOccluder::Cloud);
            app.finish();
            settle(&mut app);
            assert!(blocked(&mut app, at, contact, true), "cloud at {cloud}");
            assert!(!blocked(&mut app, at, contact, false), "cloud at {cloud}");
        }
    }

    #[test]
    fn a_ship_within_200_m_shows_through_a_cloud_and_not_through_a_rock() {
        for (away, cover, hidden) in [
            (Meters(190.0), RadarOccluder::Cloud, false),
            (Meters(210.0), RadarOccluder::Cloud, true),
            (Meters(190.0), RadarOccluder::Solid, true),
        ] {
            let at = Vec3::NEG_Z * away.to_engine();
            let mut app = unfinished_integrity_physics_app();
            let contact = spawn_contact(&mut app, at);
            spawn_cover(&mut app, at / 2.0, 4.0, cover);
            app.finish();
            settle(&mut app);
            assert_eq!(
                blocked(&mut app, at, contact, true),
                hidden,
                "{cover:?} at {away:?}"
            );
        }
    }
}
