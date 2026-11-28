//! What is bolted TO a ship as opposed to what a ship is MADE of.
//!
//! A [`SectionFixture`] hangs off a section, takes damage and comes off, and
//! never speaks for the structure it is attached to. Skin plates and the
//! greebles standing on them are the two kinds; change this module when the
//! line between structure and dressing moves.
//!
//! # Coming off is the whole of a fixture's death
//!
//! [`shed_dead_fixtures`] is the other half of the marker. Structure dies
//! through the integrity graph and a fixture is deliberately not in it, so
//! without this a spent plate would sit at zero health still stopping rounds.
//! There is no fireball and no wreck: a plate leaving IS the damage read, and
//! what it uncovers is the hull behind it.

use std::ops::Range;

use avian3d::prelude::{
    AngularVelocity, CenterOfMass, Collider, ComputeMassProperties3d, LinearVelocity,
    NoAutoCenterOfMass, RigidBody,
};
use bevy::prelude::*;
use bevy_rand::prelude::{GlobalRng, WyRand};
use nova_gameplay::prelude::{
    inherited_motion, random_unit_vector, HealthIsolated, HealthZeroMarker, TempEntity,
};
use rand::RngExt;

use super::skin_style::ShipStyle;

/// The fixture marker and the marker a shed one carries.
pub mod prelude {
    pub use super::{SectionFixture, ShedFixtureMarker};
}

/// How long a shed fixture drifts before it despawns.
///
/// Shorter than the 30 seconds a wreck gets, because a hull wears hundreds of
/// fixtures against a handful of sections: a raked ship sheds more cladding in
/// one pass than it has parts to lose in its whole life. Long enough to watch a
/// plate leave and lose it against the stars.
const SHED_LIFETIME_SECS: f32 = 12.0;

/// How fast a fixture is pushed off the hull, on top of whatever the ship was
/// already doing. World units per second at the physics boundary this feeds,
/// so 30 to 70 m/s.
///
/// OVER a section's kick, because a plate has to clear a silhouette a section
/// does not: one hit strips dozens of plates off a single hull, and below a
/// section's speed they hang on the surface they came from as a crust the ship
/// cannot be read through for about a second - which is exactly the second a
/// player is reading the target. A sheet is the lighter thing anyway, so the
/// same blast throws it further.
const SHED_KICK: Range<f32> = 3.0..7.0;

/// How many fixtures may come off in one TICK.
///
/// Shedding a plate is cheap to decide and expensive to APPLY: each one leaves
/// its parent, drops its collider and gains eight components - a marker, a
/// world pose, a body, a stated centre of mass and the flag that pins it, a
/// velocity, a spin and a despawn timer - which is an archetype move per plate.
/// A hull wears hundreds: a shipped arena logs one clad in 166 plates carrying
/// 97 pieces of decor, and decor is a fixture too. A torpedo can kill dozens of
/// them at once.
///
/// Overflow is DEFERRED, never dropped - a plate whose health hit zero must
/// come off eventually or the hull keeps wearing a dead one. Nothing extra is
/// needed to make that happen: shedding is what removes `ChildOf`, so a
/// fixture one tick skipped still matches the query on the next.
///
/// The cap is per FIXED-STEP tick, and that is what bounds the backlog in
/// TIME. Health empties on the fixed step, so draining there too means 24
/// fixtures a TICK rather than 24 a frame. What a hull actually gets is the
/// lesser of 24 a tick and [`SHED_FRAME_CAP`] a frame: at the default 64 Hz
/// the frame ceiling is slack above 32 fps, where a hull stripped to the last
/// of those 263 fixtures clears in about a sixth of a second, and below that
/// it binds - 0.55 s at 10 fps, 1.37 s at the 4 fps `max_delta` floor. So the
/// tick is what the cap is EXPRESSED in; a renderer slow enough to reach the
/// frame ceiling still slows the drain.
///
/// It does NOT bound the archetype moves one frame pays, which is why
/// [`ShedBudget`] sits on top of it. Bevy banks up to `Time<Virtual>`'s
/// `max_delta` of fixed steps into a single frame - 0.25 s, or 16 steps, since
/// nothing in shipping code lowers it - and the frame that banks the most is
/// the collapse frame this cap exists to protect. Without the frame ceiling
/// one such frame performs 16 x 24 = 384 `try_remove` + `try_insert` pairs.
/// `crates/nova_gameplay/src/integrity/spew.rs` states the same rule for the
/// same reason.
///
/// A deferred plate is not only a queue entry either. It keeps its `Collider`
/// until it is shed, so a piercing round crossing it still burns one of its
/// layers and pays that plate's MAX health over the pierce multiplier, dead or
/// not. The backlog is charged in rounds as well as in ticks.
const SHED_TICK_CAP: usize = 24;

/// How many fixtures one FRAME may still shed.
///
/// A frame and not a fixed step, because the archetype moves are paid by the
/// frame: several fixed steps flush into one, and the longest frame banks the
/// most of them. [`SHED_TICK_CAP`] bounds the drain in TIME; this bounds what
/// one frame can be asked to do. Reset in `First`, spent by
/// [`shed_dead_fixtures`], and a resource rather than a `Local` because the
/// reset and the drain are different systems - the shape `integrity::spew`
/// uses for the emitters a frame has fired.
/// `integrity::pyre::PyreBudget` solves the same problem the other way up,
/// counting spent deaths UP against a cap: its observer admits an integrity
/// root past that cap and still counts it, so a countdown there would
/// underflow.
#[derive(Resource, Clone, Debug, Reflect)]
#[reflect(opaque, Debug)]
pub(crate) struct ShedBudget {
    left: usize,
}

impl Default for ShedBudget {
    fn default() -> Self {
        Self {
            left: SHED_FRAME_CAP,
        }
    }
}

/// The ceiling on fixtures shed in one frame.
///
/// Above [`SHED_TICK_CAP`], so an ordinary frame carrying one fixed step is
/// unaffected and only a frame that banked several steps is clamped. Overflow
/// is deferred on exactly the terms the per-tick cap defers it: shedding is
/// what removes `ChildOf`, so a fixture held back still matches the query next
/// frame.
///
/// It counts PLATES, not commands. [`shed_dead_fixtures`] also walks every
/// descendant of each plate and queues a `try_remove::<Collider>()` per node,
/// most of them no-ops, so a dressed plate is worth several of the archetype
/// moves this ceiling exists to bound. The ceiling bounds the plates; the
/// dressing rides along.
const SHED_FRAME_CAP: usize = SHED_TICK_CAP * 2;

/// Hand the frame its shed allowance back.
pub(crate) fn refill_shed_budget(mut budget: ResMut<ShedBudget>) {
    budget.left = SHED_FRAME_CAP;
}

/// How fast a shed fixture tumbles as it leaves, in radians per second.
///
/// Above a section's, and the difference is the read: a flat, light thing spins
/// up faster than the block of ship it was screwed to, which is what tells a
/// stripped patch of skin from a hull coming apart.
const SHED_SPIN: Range<f32> = 2.0..6.0;

/// Something attached to a section that is NOT part of the ship's structure.
///
/// A fixture has health, mass, a collider and a look, and that is the whole of
/// it. It is never a node in the integrity graph, never counted in a ship's
/// aggregate health, never in the editor palette, and never a
/// [`SectionMarker`](nova_gameplay::prelude::SectionMarker). The test for which
/// side of the line a thing falls on is CAPABILITY: if shooting it off should
/// cost the ship something it can do, it is a section, not a fixture. Cladding
/// costs the ship nothing but the cladding, so it is a fixture.
///
/// The marker earns its place because three systems must distinguish a fixture
/// from structure:
///
/// - `damage_cracks::owning_section` stops its ancestor walk at a fixture, so
///   cladding keeps its authored material instead of wearing the hull's damage.
///   A fixture's damage feedback is that it COMES OFF, and cracked cladding says
///   the ship is hurt when only its skin is.
/// - `build_ship_integrity_graph` derives connectivity from the link points of
///   everything marked a section, so a run of cladding would bridge two halves
///   of a ship that combat had already cut apart.
/// - a ship's aggregate health is the sum of its sections, and a clad ship
///   carries hundreds of plates against a handful of parts worth counting. The
///   hull bar would read the skin, not the ship.
///
/// A fixture requires [`HealthIsolated`] because it stands IN FRONT of the
/// section it hangs off rather than being part of it. Without that, a plate's
/// damage bubbles into the hull it is bolted to and cladding makes a ship take
/// more damage than going bare - and a piercing round that spends budget on the
/// plate and then hits the hull charges it twice over.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
#[require(HealthIsolated)]
pub struct SectionFixture;

/// Tags a fixture that has come off and is now drifting on its own, NAMING the
/// section it was bolted to.
///
/// Also the guard that keeps [`shed_dead_fixtures`] from shedding one twice:
/// the same absence it reads for that - a fixture with no parent left - is what
/// this records the answer to, so an observer can still ask which part of the
/// hull a piece of debris came off after the fact.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(Component)]
pub struct ShedFixtureMarker(pub Entity);

/// The [`ShipStyle`] the nearest ancestor of `start` wears, or the undressed look
/// when none of its ancestors carries one - the same walk [`shell_skin::dress_skin_plate`](super::shell_skin::dress_skin_plate)
/// makes through its private `worn_style`, reimplemented here because shedding
/// is the one caller that must run it BEFORE dropping the only path to that
/// ancestor (`ChildOf`): once a fixture is shed it has no parent left, and a
/// later save freezing the drifting debris would have nothing to walk.
fn ancestor_ship_style(
    start: Entity,
    q_parents: &Query<&ChildOf>,
    q_style: &Query<&ShipStyle>,
) -> ShipStyle {
    let mut current = start;
    loop {
        if let Ok(style) = q_style.get(current) {
            return style.clone();
        }
        let Ok(ChildOf(parent)) = q_parents.get(current) else {
            return ShipStyle::default();
        };
        current = *parent;
    }
}

/// Take a spent fixture off the ship and let it tumble away.
///
/// The same finale a destroyed section gets from
/// [`explode`](nova_gameplay::integrity::explode): off the parent, out along
/// the hull normal, spinning, gone on a timer. It inherits
/// the ship's motion through [`inherited_motion`] for the reason that module
/// gives - a plate that kept only its position hangs in space while the ship
/// flies out from under it, which reads as debris being spawned rather than
/// shed.
///
/// # It is the SAME ENTITY, not a wreck built to look like it
///
/// A section detaches by spawning a body and moving its art onto it, because a
/// section's art hangs off descendants and the gameplay entity is despawned. A
/// fixture is the opposite shape: a plate carries its meshes as children and a
/// greeble carries its model on itself, so the cheapest and most faithful
/// detach is to cut the entity loose where it stands - drop `ChildOf`, promote
/// its world transform to a local one, and give it a body. Nothing is spawned,
/// copied or re-dressed, and its greebles ride it out still bolted on.
///
/// # It leaves its collider behind, but keeps where the collider stood
///
/// Shed cladding is DEBRIS, not material: kinematic, colliderless, and
/// untouchable for the seconds it lives - the same claim
/// [`spew`](nova_gameplay::integrity::spew) makes for its shards, and the
/// opposite of the one a carved chunk makes. A hull wears hundreds of
/// plates and every plate wears greebles, so the alternative is a dynamic body
/// per plate carrying a compound per greeble, which is the cost that already
/// forced a dying section to strip the colliders off everything it takes with
/// it. Flying through a sheet of tumbling cladding costs the read nothing.
///
/// The shape is still needed for one number: the PIVOT. Avian turns a body
/// about its centre of mass, and taking the collider away does not take the
/// centre with it: `ColliderMassProperties` and `ColliderTransform` OUTLIVE a
/// removed `Collider`, and that transform is the pose the plate held in the
/// SHIP's frame. So a piece cut loose from a hull inherits a centre of mass
/// tens of meters away, out where the hull's origin used to be, and swings
/// around it on a wire.
///
/// The fix is to state the centre and to say that it is the whole answer: the
/// collider's own centre, read before it goes, plus [`NoAutoCenterOfMass`] so
/// the stale props and the greebles still riding the plate are not averaged
/// back in. A fixture is authored around the face it MOUNTS ON rather than its
/// middle - a plate hangs off the floor of its cell, a greeble stands with its
/// foot at the origin - so that centre is not the entity origin either.
///
/// # On the fixed step, in the phase the deaths actually arrive in
///
/// Health empties on the fixed step, so this drains on it too and the rate is
/// the TICK rate. In `Update` the drain rate was the frame rate, and the frames
/// a backlog forms in are the worst ones the game has - see [`SHED_TICK_CAP`]
/// for what that costs.
///
/// The PHASE has to be `FixedPostUpdate`, not `FixedUpdate`. `HealthZeroMarker`
/// is raised by the `on_damage` observer, and all THREE production triggers of
/// it land no later than the physics step: `advance_rounds`
/// (`NovaRoundSystems`) and `resolve_nova_blast_hits` (`NovaDamageSystems`)
/// run in `FixedPostUpdate` after `PhysicsSystems::Last`, and ram damage
/// (`nova_gameplay::integrity::core::on_impact_collision_deal_damage`)
/// observes avian's `CollisionStart`, raised inside
/// `PhysicsStepSystems::Finalize` and so earlier still. `ShipSkinPlugin`
/// orders this after the two named SETS; the ram case needs no ordering of its
/// own, being inside the step both sets already follow.
/// From `FixedUpdate` a plate killed in tick N was first seen in tick N+1 and
/// stayed visibly bolted on one extra step; ordering after both sets puts the
/// shed in the same step as the round that earned it, which is what the old
/// `Update` placement had. No ordering against `IntegritySystems` is stated or
/// needed: that set is in `Update`, and every write below is already a `try_`,
/// which covers the race an ordering would.
pub(crate) fn shed_dead_fixtures(
    mut commands: Commands,
    q_dead: Query<
        (Entity, &GlobalTransform, &ChildOf, &Collider),
        (With<SectionFixture>, With<HealthZeroMarker>),
    >,
    q_parents: Query<&ChildOf>,
    q_children: Query<&Children>,
    q_motion: Query<(&GlobalTransform, &LinearVelocity, Option<&AngularVelocity>)>,
    q_style: Query<&ShipStyle>,
    // `Option<Single>`, like the turret's spread: a plain `Single` that matches
    // nothing - no global RNG, or two of them - skips the whole system, and a
    // dead plate that is never shed keeps its collider bolted to the hull
    // forever. Production has exactly one seeded `GlobalRng` and game code
    // creates no fallback randomness, so the empty arm is an assembly error:
    // it says so once per process and the plate still comes OFF, unthrown.
    mut rng: Option<Single<&mut WyRand, With<GlobalRng>>>,
    mut broken_rng_reported: Local<bool>,
    // Held across ticks rather than allocated per fixture: the descendant walk
    // below sits inside a loop the cap already lets reach two dozen plates.
    mut greebles: Local<Vec<Entity>>,
    mut budget: ResMut<ShedBudget>,
) {
    let allowance = SHED_TICK_CAP.min(budget.left);
    if allowance == 0 {
        return;
    }
    let Some(rng) = rng.as_deref_mut() else {
        if !*broken_rng_reported {
            *broken_rng_reported = true;
            error!(
                "shed_dead_fixtures: no single seeded GlobalRng in this app - dead cladding \
                 is removed instead of thrown clear. Reported once."
            );
        }
        let mut shed = 0usize;
        for (fixture, ..) in q_dead.iter().take(allowance) {
            shed += 1;
            commands.entity(fixture).try_despawn();
        }
        budget.left -= shed;
        return;
    };
    let mut shed = 0usize;
    for (fixture, frame, ChildOf(section), collider) in q_dead.iter().take(allowance) {
        shed += 1;
        let transform = frame.compute_transform();
        // Outward from the middle of the ship, which for cladding is the way it
        // already faces: a plate stands on the hull's outer surface, so this is
        // its own normal without anything having to read one.
        let (centre, drift) =
            inherited_motion(fixture, transform.translation, &q_parents, &q_motion)
                .unwrap_or((transform.translation, Vec3::ZERO));
        let toss = random_unit_vector(&mut *rng);
        let away =
            Dir3::new(transform.translation - centre).unwrap_or(Dir3::new(toss).unwrap_or(Dir3::Y));
        // Stamped now, while `fixture` still has the `ChildOf` chain up to the
        // ship it is leaving: a save freezing it later, once it is drifting
        // debris with no parent, has no ancestor left to read a style from.
        let style = ancestor_ship_style(fixture, &q_parents, &q_style);

        // Every write here is a `try_`: the section this plate hangs off may
        // have died in the same frame, and `explode` despawns what it takes
        // with it. The query saw a live fixture, the command lands after that
        // despawn, and a plate that went down with its section needs no send-off.
        commands
            .entity(fixture)
            // Dropping `ChildOf` is what sheds it, and it is also the guard:
            // a fixture already off the ship has no parent to leave and so
            // never matches this query again. Both go in one removal, which is
            // one archetype move rather than two.
            .try_remove::<(ChildOf, Collider)>()
            .try_insert((
                ShedFixtureMarker(*section),
                // The world pose it was standing at, now that there is no
                // parent frame to be local to.
                transform,
                RigidBody::Kinematic,
                CenterOfMass(collider.center_of_mass()),
                NoAutoCenterOfMass,
                LinearVelocity(drift + away * rng.random_range(SHED_KICK)),
                AngularVelocity(random_unit_vector(&mut *rng) * rng.random_range(SHED_SPIN)),
                TempEntity(SHED_LIFETIME_SECS),
                style,
            ));

        // The greebles on a plate come with it, and their colliders do not -
        // avian attaches every collider under a body to that body, and a plate
        // that kept its dressing's shapes would be a debris body carrying a
        // compound per piece.
        greebles.clear();
        if let Ok(children) = q_children.get(fixture) {
            greebles.extend(children.iter());
        }
        while let Some(node) = greebles.pop() {
            commands.entity(node).try_remove::<Collider>();
            if let Ok(grandchildren) = q_children.get(node) {
                greebles.extend(grandchildren.iter());
            }
        }
    }
    budget.left -= shed;
}

#[cfg(test)]
mod tests {
    use bevy::time::TimeUpdateStrategy;
    use bevy_rand::prelude::EntropyPlugin;
    use nova_gameplay::prelude::{Health, HealthApplyDamage, NovaHealthPlugin};

    use super::*;

    /// A ship-shaped rig: a moving rigid body, a section under it, and a
    /// fixture bolted to the section a metre out along `offset`.
    ///
    /// The clock is stated, because the drain is on the fixed step and real
    /// deltas between test frames are microseconds - left alone, `app.update()`
    /// would run no tick at all. The FIRST frame of a manual clock still has a
    /// delta of zero (`bevy_time`'s `update_with_instant` returns early while
    /// `last_update` is `None`), which is what the warm-up `app.update()` below
    /// absorbs; every frame after it is exactly one timestep, so a frame here
    /// is exactly one drain and the cap can be counted.
    fn shed_app(offset: Vec3) -> (App, Entity, Entity) {
        shed_app_with_rng(offset, true)
    }

    /// The same rig, with the seeded `GlobalRng` optional: `false` builds the
    /// broken assembly the shed has to survive.
    fn shed_app_with_rng(offset: Vec3, rng: bool) -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, TransformPlugin, NovaHealthPlugin));
        if rng {
            app.add_plugins(EntropyPlugin::<WyRand>::with_seed(7u64.to_ne_bytes()));
        }
        app.init_resource::<ShedBudget>();
        app.add_systems(First, refill_shed_budget);
        app.add_systems(FixedPostUpdate, shed_dead_fixtures);
        let timestep = app.world().resource::<Time<Fixed>>().timestep();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(timestep));

        let ship = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                LinearVelocity(Vec3::X * 10.0),
                Transform::default(),
                GlobalTransform::IDENTITY,
            ))
            .id();
        let section = app
            .world_mut()
            .spawn((ChildOf(ship), Transform::default()))
            .id();
        let fixture = app
            .world_mut()
            .spawn((
                ChildOf(section),
                SectionFixture,
                Health::new(10.0),
                Collider::cuboid(1.0, 1.0, 1.0),
                Transform::from_translation(offset),
            ))
            .id();
        app.update();
        (app, section, fixture)
    }

    fn kill(app: &mut App, entity: Entity) {
        app.world_mut().trigger(HealthApplyDamage {
            entity,
            source: None,
            amount: 1000.0,
        });
        app.update();
    }

    /// A broken assembly does not bolt dead cladding to the hull forever.
    ///
    /// The shed needs the shared `GlobalRng` only to decide which way a plate
    /// tumbles. Taking it as a plain `Single` meant that an app with no global
    /// RNG - or two of them - skipped the WHOLE system, and every spent plate
    /// kept its collider on the ship for the rest of the run. The plate now
    /// comes off unthrown, and the broken contract is reported once.
    #[test]
    fn a_spent_fixture_comes_off_even_with_no_global_rng() {
        let (mut app, section, fixture) = shed_app_with_rng(Vec3::Y * 2.0, false);

        kill(&mut app, fixture);
        app.update();

        assert!(
            app.world().get_entity(fixture).is_err(),
            "a dead plate must not keep its collider bolted to the hull"
        );
        assert!(
            app.world()
                .get::<Children>(section)
                .is_none_or(|children| !children.contains(&fixture)),
            "and must not still hang off the section it clad"
        );
    }

    /// A spent plate leaves the hull as a body of its own rather than being
    /// deleted where it stands. It is the SAME entity, so the meshes drawing it
    /// come along without anything having to rebuild them.
    #[test]
    fn a_spent_fixture_comes_off_the_ship_still_wearing_its_own_art() {
        let (mut app, section, fixture) = shed_app(Vec3::Y * 2.0);
        let art = app
            .world_mut()
            .spawn((ChildOf(fixture), Transform::default()))
            .id();

        kill(&mut app, fixture);

        let world = app.world();
        assert!(
            world.get::<ChildOf>(fixture).is_none(),
            "a dead plate is still bolted to the hull",
        );
        assert_eq!(
            world.get::<ShedFixtureMarker>(fixture).map(|shed| shed.0),
            Some(section),
            "shed cladding cannot say which part it came off",
        );
        assert_eq!(
            world.get::<ChildOf>(art).map(|parent| parent.0),
            Some(fixture),
            "the meshes drawing the plate did not come off with it",
        );
        assert!(
            world.get_entity(section).is_ok(),
            "the section behind the cladding died with it",
        );
    }

    /// The pose survives the cut: a plate two units up the hull is still two
    /// units up the hull once it has no parent to be local to.
    #[test]
    fn a_shed_fixture_keeps_the_place_it_was_standing() {
        let (mut app, _, fixture) = shed_app(Vec3::Y * 2.0);
        kill(&mut app, fixture);

        assert_eq!(
            app.world().get::<Transform>(fixture).unwrap().translation,
            Vec3::Y * 2.0,
        );
    }

    /// A plate leaves with the ship, not with the frame it was hit in. Without
    /// the inheritance the hull flies out from under its own cladding.
    #[test]
    fn a_shed_fixture_leaves_carrying_the_ships_motion() {
        let (mut app, _, fixture) = shed_app(Vec3::Y * 2.0);
        kill(&mut app, fixture);

        let world = app.world();
        let velocity = world.get::<LinearVelocity>(fixture).unwrap().0;
        assert!(
            velocity.x >= 10.0,
            "shed cladding lost the ship's 10 u/s of drift: {velocity}",
        );
        // Outward: the plate stands up the +Y face, so that is the way it goes.
        assert!(velocity.y > 0.0, "cladding shed INTO the hull: {velocity}");
        assert!(
            world.get::<AngularVelocity>(fixture).unwrap().0.length() >= SHED_SPIN.start,
            "shed cladding slid off instead of tumbling",
        );
    }

    /// Debris, not material. A body that kept its shapes would be a plate per
    /// collider and a greeble per compound, times every plate a burst strips.
    #[test]
    fn shed_cladding_takes_no_colliders_with_it() {
        let (mut app, _, fixture) = shed_app(Vec3::Y * 2.0);
        let greeble = app
            .world_mut()
            .spawn((
                ChildOf(fixture),
                SectionFixture,
                Collider::cuboid(0.2, 0.2, 0.2),
                Transform::default(),
            ))
            .id();

        kill(&mut app, fixture);

        let world = app.world();
        assert!(world.get::<Collider>(fixture).is_none());
        assert!(
            world.get::<Collider>(greeble).is_none(),
            "a greeble riding the wreck kept a shape on the debris body",
        );
        assert!(world.get::<TempEntity>(fixture).is_some(), "debris forever");
    }

    /// A shed piece tumbles about ITSELF. A fixture is authored around the face
    /// it mounts on, so a body left to avian's default centre swings about a
    /// point clear of the piece instead of spinning where it stands.
    #[test]
    fn shed_cladding_tumbles_about_the_shape_it_was_wearing() {
        let (mut app, section, _) = shed_app(Vec3::Y * 2.0);
        // A plate's collider in miniature: a thin box hanging off the floor of
        // its cell, which is nowhere near the entity carrying it.
        let seat = Vec3::Y * -0.4;
        let plate = app
            .world_mut()
            .spawn((
                ChildOf(section),
                SectionFixture,
                Health::new(10.0),
                Collider::compound(vec![(
                    seat,
                    Quat::IDENTITY,
                    Collider::cuboid(1.0, 0.2, 1.0),
                )]),
                Transform::default(),
            ))
            .id();
        app.update();

        kill(&mut app, plate);

        let pivot = app
            .world()
            .get::<CenterOfMass>(plate)
            .expect("shed cladding was given no centre of mass")
            .0;
        assert!(
            pivot.distance(seat) < 1.0e-4,
            "shed cladding spins about {pivot} instead of the plate at {seat}",
        );
    }

    /// A shed plate turns about its own seat, not about the hull it came off.
    ///
    /// The live solver, because this cannot be seen without it. Taking a
    /// `Collider` away leaves `ColliderMassProperties` and `ColliderTransform`
    /// behind, still holding the pose the plate had in the SHIP's frame, and
    /// avian averages those into the body's centre of mass. Unchecked, a plate
    /// two units up the hull pivots about a point two units further up again -
    /// and on a real hull that is tens of meters, which reads as debris
    /// swinging on a wire.
    #[test]
    fn a_shed_plate_turns_about_its_seat_and_not_about_the_hull_it_left() {
        use avian3d::prelude::ComputedCenterOfMass;
        use nova_gameplay::test_support::{settle, unfinished_integrity_physics_app};

        let mut app = unfinished_integrity_physics_app();
        app.add_plugins(EntropyPlugin::<WyRand>::with_seed(7u64.to_ne_bytes()));
        app.init_resource::<ShedBudget>();
        app.add_systems(First, refill_shed_budget);
        app.add_systems(FixedPostUpdate, shed_dead_fixtures);
        app.finish();

        let ship = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Collider::cuboid(1.0, 1.0, 1.0),
                LinearVelocity(Vec3::X * 10.0),
                Transform::default(),
            ))
            .id();
        let section = app
            .world_mut()
            .spawn((ChildOf(ship), Transform::default()))
            .id();
        // A plate standing two units up the hull, clad the way the skin lays
        // one: the box hangs off the floor of its cell, not on the entity.
        let seat = Vec3::Y * -0.4;
        let plate = app
            .world_mut()
            .spawn((
                ChildOf(section),
                SectionFixture,
                Health::new(10.0),
                Collider::compound(vec![(
                    seat,
                    Quat::IDENTITY,
                    Collider::cuboid(1.0, 0.2, 1.0),
                )]),
                Transform::from_translation(Vec3::Y * 2.0),
            ))
            .id();
        // A greeble rides it out. Its own stale collider props would otherwise
        // be averaged into the plate's centre alongside the plate's.
        app.world_mut().spawn((
            ChildOf(plate),
            SectionFixture,
            Health::new(5.0),
            Collider::cuboid(0.2, 0.2, 0.2),
            Transform::from_translation(Vec3::Y * 0.1),
        ));
        settle(&mut app);

        kill(&mut app, plate);

        assert!(
            app.world()
                .get::<ComputedCenterOfMass>(plate)
                .expect("a shed plate is not a solver body")
                .0
                .distance(seat)
                < 1.0e-3,
            "the plate turns about the hull's frame, not its own seat",
        );

        let pose = |app: &App| {
            app.world()
                .get::<GlobalTransform>(plate)
                .expect("the shed plate went away")
                .compute_transform()
        };

        // How far a path bends away from the straight line between its own
        // ends. Measured this way rather than against `velocity * elapsed`
        // because physics runs on its own fixed step: a kick sampled per app
        // frame does not predict where the solver actually put the body, and
        // the question here is only whether the path is STRAIGHT.
        let bend = |path: &[Vec3]| {
            let (Some(first), Some(last)) = (path.first(), path.last()) else {
                return 0.0;
            };
            let Ok(along) = Dir3::new(*last - *first) else {
                return 0.0;
            };
            path.iter()
                .map(|at| (*at - *first).reject_from(*along).length())
                .fold(0.0, f32::max)
        };

        let mut seat_path = vec![pose(&app).transform_point(seat)];
        let mut origin_path = vec![pose(&app).translation];
        for _ in 0..30 {
            app.update();
            seat_path.push(pose(&app).transform_point(seat));
            origin_path.push(pose(&app).translation);
        }

        // Asserted as a PAIR. The seat runs straight because the plate turns
        // around it; the origin corkscrews because it is the thing being swung
        // through a radius of 0.4. Testing only the first half would pass a
        // plate that never turned at all.
        assert!(
            bend(&seat_path) < 1.0e-4,
            "the plate's seat bends {} off the line it was kicked along",
            bend(&seat_path),
        );
        assert!(
            bend(&origin_path) > 0.05,
            "the plate did not turn: its origin ran straight, bending only {}",
            bend(&origin_path),
        );
    }

    /// The shed runs ONCE. A fixture keeps its health pool and its marker after
    /// it comes off, so a query that only asked those two would re-kick the
    /// same piece of debris every frame.
    #[test]
    fn a_fixture_is_shed_once_and_then_left_alone() {
        let (mut app, _, fixture) = shed_app(Vec3::Y * 2.0);
        kill(&mut app, fixture);
        let velocity = app.world().get::<LinearVelocity>(fixture).unwrap().0;

        app.update();

        assert_eq!(
            app.world().get::<LinearVelocity>(fixture).unwrap().0,
            velocity,
            "shed cladding was kicked a second time",
        );
    }

    /// The cap bounds the work in a tick without ever losing a plate: a hull
    /// that loses its whole skin at once sheds it over several ticks, and the
    /// count that comes off is the count that was killed.
    #[test]
    fn a_hull_stripped_all_at_once_sheds_over_several_ticks_and_loses_nothing() {
        let (mut app, section, _) = shed_app(Vec3::Y * 2.0);
        let plates: Vec<Entity> = (0..SHED_TICK_CAP * 2 + 3)
            .map(|i| {
                app.world_mut()
                    .spawn((
                        ChildOf(section),
                        SectionFixture,
                        Health::new(10.0),
                        Collider::cuboid(1.0, 1.0, 1.0),
                        #[expect(
                            clippy::cast_precision_loss,
                            reason = "a test index spread along an axis"
                        )]
                        Transform::from_translation(Vec3::Y * (2.0 + i as f32)),
                    ))
                    .id()
            })
            .collect();
        app.update();
        for plate in &plates {
            app.world_mut().trigger(HealthApplyDamage {
                entity: *plate,
                source: None,
                amount: 1000.0,
            });
        }

        let shed_so_far = |app: &App| {
            plates
                .iter()
                .filter(|plate| app.world().get::<ShedFixtureMarker>(**plate).is_some())
                .count()
        };

        app.update();
        assert_eq!(
            shed_so_far(&app),
            SHED_TICK_CAP,
            "a tick with more dead plates than the cap sheds exactly the cap",
        );

        // Exactly the ticks the cap needs and not one more, so this asserts
        // the drain RATE rather than outlasting it.
        let ticks = plates.len().div_ceil(SHED_TICK_CAP);
        for _ in 2..ticks {
            app.update();
        }
        assert_eq!(
            shed_so_far(&app),
            SHED_TICK_CAP * (ticks - 1),
            "every tick before the last sheds exactly the cap",
        );

        app.update();
        assert_eq!(
            shed_so_far(&app),
            plates.len(),
            "a plate the cap deferred was never shed at all",
        );
    }

    /// The phase, not just the clock. Every production raiser of
    /// `HealthZeroMarker` triggers from `FixedPostUpdate` after the physics
    /// step, so a shed registered in `FixedUpdate` reads a marker one whole
    /// tick after the round that earned it and the plate stays visibly bolted
    /// on for the extra step. This stands in for the round sweep: same
    /// schedule, same phase, same observer path.
    #[test]
    fn a_plate_killed_by_the_tick_comes_off_in_that_tick() {
        let (mut app, _, section) = shed_app(Vec3::ZERO);
        let plate = app
            .world_mut()
            .spawn((
                ChildOf(section),
                SectionFixture,
                Health::new(10.0),
                Collider::cuboid(1.0, 1.0, 1.0),
                Transform::default(),
            ))
            .id();
        app.update();

        #[derive(Resource)]
        struct Kill(Entity);
        app.insert_resource(Kill(plate));
        app.add_systems(
            FixedPostUpdate,
            (|mut commands: Commands, kill: Res<Kill>| {
                commands.trigger(HealthApplyDamage {
                    entity: kill.0,
                    source: None,
                    amount: 1000.0,
                });
            })
            .before(shed_dead_fixtures),
        );

        app.update();

        assert!(
            app.world().get::<ShedFixtureMarker>(plate).is_some(),
            "the plate comes off in the step its health emptied, not the next one",
        );
    }

    /// A long frame banks several fixed steps, and the archetype moves are
    /// paid by the frame that banks them. The per-tick cap alone does not
    /// bound that: at `Time<Virtual>`'s default 0.25 s `max_delta` one frame
    /// can carry 16 steps, and the frame that carries the most is the collapse
    /// frame the cap exists to protect.
    #[test]
    fn a_frame_that_banks_several_fixed_steps_still_pays_for_one_frame() {
        let (mut app, _, section) = shed_app(Vec3::ZERO);
        let timestep = app.world().resource::<Time<Fixed>>().timestep();
        let plates: Vec<Entity> = (0..SHED_FRAME_CAP * 2)
            .map(|_| {
                app.world_mut()
                    .spawn((
                        ChildOf(section),
                        SectionFixture,
                        Health::new(10.0),
                        Collider::cuboid(1.0, 1.0, 1.0),
                        Transform::default(),
                    ))
                    .id()
            })
            .collect();
        app.update();
        for plate in &plates {
            app.world_mut().trigger(HealthApplyDamage {
                entity: *plate,
                source: None,
                amount: 1000.0,
            });
        }

        // One frame carrying eight fixed steps. Without the frame ceiling this
        // sheds 8 x SHED_TICK_CAP.
        app.insert_resource(TimeUpdateStrategy::ManualDuration(timestep * 8));
        app.update();

        let shed = plates
            .iter()
            .filter(|plate| app.world().get::<ShedFixtureMarker>(**plate).is_some())
            .count();
        assert_eq!(
            shed, SHED_FRAME_CAP,
            "a frame banking eight steps sheds one frame's worth, not eight ticks' worth",
        );
    }
}
