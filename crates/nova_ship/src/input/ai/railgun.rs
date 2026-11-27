//! AI railgun shots: the commit envelope (bore alignment plus reach) and the
//! per-gun cadence on top of the lance's own reload.
//!
//! The AI never flies a setup run for the lance. It fires only when its normal
//! engagement orbit carries the fixed bore across the ship it is fighting and
//! every gate in [`commit_is_open`] holds: the per-gun cadence has elapsed, the
//! charge is Ready, the magazine is not empty, the ship engages and is not in
//! Evade, the target is a ship inside [`AI_RAILGUN_REACH_FACTOR`] of the slug's
//! reach, the bore is inside that target's hit cone, and the line of fire is
//! clear. An AI lance hit is therefore one the orbit offers, never one the AI
//! plans.
//!
//! The alignment gate is TIGHT where the torpedo's is loose, and the reason is
//! the difference between the two weapons: a torpedo turns after launch, so a
//! rough bearing is enough, while a slug goes exactly where the hull pointed
//! when the charge finished. A loose gate here would mean a raider spending
//! its one shell down an empty line every reload. So the gate is the target's
//! own angular size - [`on_target_cone`] - and not a fixed angle: a carrier is
//! a wide thing to miss and a skiff is a narrow one, and one number cannot be
//! right for both.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_gameplay::prelude::*;

use super::{guns::ai_line_of_fire_blocked, maneuver::ai_target_anchor};
use crate::prelude::*;

/// Per-gun commit cadence (s) on top of the lance's own reload. Keeps an AI
/// lance to deliberate, spaced shots even when a long orbit holds the bore on
/// a target: the reload is the gun's floor, this is the pilot's. Playtest
/// knob.
const AI_RAILGUN_COOLDOWN_SECS: f32 = 14.0;

/// Fraction of the slug's own reach the AI will commit inside.
///
/// The slug expires on `slug_lifetime`, so `slug_speed * slug_lifetime` is
/// the hard reach; committing well inside it leaves room for the target to
/// open the range during the charge and the flight.
const AI_RAILGUN_REACH_FACTOR: f32 = 0.6;

/// Per-gun AI commit state. Lazily inserted by
/// [`update_railgun_section_input`] on lances whose ship is AI-controlled -
/// an Add-observer would race the root's `AISpaceshipMarker`, which lands
/// after the child sections spawn. Frozen with its section, so a thawed or
/// loaded lance waits out the rest of its pacing.
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct AIRailgun {
    /// Time until this gun may commit again. A fresh [`Cooldown`] is READY, so
    /// the first shot of a fight comes as soon as the envelope opens.
    cooldown: Cooldown,
}

impl Default for AIRailgun {
    fn default() -> Self {
        Self {
            cooldown: Cooldown::new(AI_RAILGUN_COOLDOWN_SECS),
        }
    }
}

/// The geometric half of the commit: the target inside
/// [`AI_RAILGUN_REACH_FACTOR`] of the slug's reach, with the BORE - not the
/// hull's nose, not the anchor bearing - on it. Pure, for unit testing.
///
/// `hit_radius` is how wide the target actually is, so the bore gate is the
/// angle that still lands on THAT hull at THAT range, shared with the turrets
/// through [`on_target_cone`]. The commit is still crude in the way the module
/// says: the bore is on the target NOW, and the shell leaves a charge later.
fn ai_railgun_envelope(to_target: Vec3, bore: Vec3, reach: f32, hit_radius: f32) -> bool {
    let distance = to_target.length();
    if distance <= f32::EPSILON || distance > reach * AI_RAILGUN_REACH_FACTOR {
        return false;
    }
    bore.angle_between(to_target) <= on_target_cone(Some(hit_radius), distance)
}

/// Pull each AI ship's railgun triggers: write [`RailgunSectionInput`] on its
/// lances when the commit envelope is open.
///
/// The per-ship gates match the bay's - an Engage-like state (Evade excluded:
/// a jinking hull cannot hold a bore through a charge) and a SHIP target, since
/// a torpedo is the guns' problem and not worth a shell. Per ship, the line of
/// fire must be clear, so no lance is spent on the cover in front of it. Per
/// gun: the cadence elapsed and the envelope open.
///
/// The trigger is HELD while the envelope stays open, exactly as the bay's is,
/// and the cadence is burned by [`on_railgun_fired_burn_ai_cadence`] when a
/// shell actually leaves. This system runs in `Update` while
/// `charge_and_fire_railgun` consumes the trigger in `FixedUpdate`, so a
/// one-frame pulse would be missed entirely on any frame that runs no fixed
/// step - above the 64 Hz fixed rate that is most frames, and each miss used
/// to cost a full cadence for a shot that never happened.
#[expect(
    clippy::type_complexity,
    reason = "one query per railgun lifecycle stage"
)]
pub(super) fn update_railgun_section_input(
    time: Res<Time>,
    mut commands: Commands,
    q_missing: Query<(Entity, &ChildOf), (With<RailgunSectionMarker>, Without<AIRailgun>)>,
    mut q_section: Query<
        (
            &mut RailgunSectionInput,
            &mut AIRailgun,
            &RailgunEngineFigures,
            &RailgunCharge,
            Option<&SectionAmmo>,
            &GlobalTransform,
            &ChildOf,
        ),
        (
            With<RailgunSectionMarker>,
            // A disabled lance cannot fire, so it must not be pulled on either.
            Without<SectionInactiveMarker>,
        ),
    >,
    q_spaceship: Query<
        (
            Entity,
            &Transform,
            Option<&ComputedCenterOfMass>,
            &AIBehaviorState,
            &AITarget,
        ),
        (With<SpaceshipRootMarker>, With<AISpaceshipMarker>),
    >,
    q_target: Query<(&Transform, Option<&ComputedCenterOfMass>)>,
    q_target_hit_radius: Query<&TargetHitRadius>,
    q_ship_root: Query<(), With<SpaceshipRootMarker>>,
    spatial: SpatialQuery,
    q_sensor: Query<(), With<Sensor>>,
    q_collider_of: Query<&ColliderOf>,
) {
    for (section, ChildOf(parent)) in &q_missing {
        if q_spaceship.contains(*parent) {
            commands.entity(section).insert(AIRailgun::default());
        }
    }

    let dt = time.delta_secs();
    for (mut input, mut gun, figures, charge, ammo, section_pose, &ChildOf(spaceship)) in
        &mut q_section
    {
        gun.cooldown.tick(dt);
        let commit = commit_is_open(
            &gun,
            figures,
            charge,
            ammo,
            section_pose,
            spaceship,
            &q_spaceship,
            &q_target,
            &q_target_hit_radius,
            &q_ship_root,
            &spatial,
            &q_sensor,
            &q_collider_of,
        );
        // HELD, not pulsed, and released explicitly the moment any gate shuts -
        // the bay's rule, for the bay's reason. `set_if_neq` by hand, so a
        // steady decision does not dirty the component every frame.
        if **input != commit {
            **input = commit;
        }
    }
}

/// Whether this lance's commit envelope is open THIS frame. Split out so the
/// gates read as one decision rather than as an early-return chain that has to
/// leave the trigger in the right state on every exit.
#[expect(
    clippy::too_many_arguments,
    reason = "the gates the commit reads, passed rather than re-queried"
)]
fn commit_is_open(
    gun: &AIRailgun,
    figures: &RailgunEngineFigures,
    charge: &RailgunCharge,
    ammo: Option<&SectionAmmo>,
    section_pose: &GlobalTransform,
    spaceship: Entity,
    q_spaceship: &Query<
        (
            Entity,
            &Transform,
            Option<&ComputedCenterOfMass>,
            &AIBehaviorState,
            &AITarget,
        ),
        (With<SpaceshipRootMarker>, With<AISpaceshipMarker>),
    >,
    q_target: &Query<(&Transform, Option<&ComputedCenterOfMass>)>,
    q_target_hit_radius: &Query<&TargetHitRadius>,
    q_ship_root: &Query<(), With<SpaceshipRootMarker>>,
    spatial: &SpatialQuery,
    q_sensor: &Query<(), With<Sensor>>,
    q_collider_of: &Query<&ColliderOf>,
) -> bool {
    let Ok((ship, transform, com, state, target)) = q_spaceship.get(spaceship) else {
        return false;
    };
    if !gun.cooldown.ready() {
        return false;
    }
    // Already committed: nothing to decide until the shell is away.
    if *charge != RailgunCharge::Ready {
        return false;
    }
    // An empty magazine cannot commit, so pulling on one would burn the cadence
    // on a shot the section refuses to take.
    if ammo.is_some_and(SectionAmmo::is_empty) {
        return false;
    }
    if !state.engages() || *state == AIBehaviorState::Evade {
        return false;
    }
    let Some(target_ship) = (**target).filter(|&target| q_ship_root.contains(target)) else {
        return false;
    };
    let Some(target_anchor) = ai_target_anchor(Some(target_ship), q_target) else {
        return false;
    };

    // The BORE, read off the section's own pose. A lance cannot traverse,
    // so this is the ship's heading through the mount it was bolted on
    // with - and a lance bolted on sideways points sideways, which is the
    // builder's problem and not something the AI corrects for.
    let bore = section_pose.rotation() * Vec3::NEG_Z;
    let own_anchor = live_structure_anchor(transform, com);
    // A hull whose size this ship has not measured is not a shot: the commit
    // is "the slug lands on that", and that sentence needs a width.
    let Ok(hit_radius) = q_target_hit_radius.get(target_ship) else {
        return false;
    };
    if !ai_railgun_envelope(
        target_anchor - own_anchor,
        bore,
        figures.reach,
        **hit_radius,
    ) {
        return false;
    }
    !ai_line_of_fire_blocked(
        spatial,
        q_sensor,
        q_collider_of,
        ship,
        target_ship,
        own_anchor,
        target_anchor,
    )
}

/// Burn the AI cadence when a shell actually LEAVES, not when the commit is
/// decided: a lance ignored - because the frame ran no fixed step, or because
/// the section refused - never spends its pilot's cooldown. The bay's rule
/// (`a bay ignored never burns the cooldown`), for the bay's reason.
pub(super) fn on_railgun_fired_burn_ai_cadence(
    fired: On<RailgunFired>,
    mut q_gun: Query<&mut AIRailgun>,
) {
    if let Ok(mut gun) = q_gun.get_mut(fired.entity) {
        gun.cooldown.trigger();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The gate is about the BORE and the reach, and it is tight on purpose:
    /// a shot lands a charge later along the line the hull holds then.
    #[test]
    fn the_commit_envelope_wants_the_bore_on_the_target_and_the_target_in_reach() {
        let reach = 1_000.0;
        let ahead = Vec3::NEG_Z * 400.0;
        let carrier = 19.4;

        assert!(
            ai_railgun_envelope(ahead, Vec3::NEG_Z, reach, carrier),
            "bore on the target, well inside reach"
        );
        assert!(
            !ai_railgun_envelope(Vec3::NEG_Z * 900.0, Vec3::NEG_Z, reach, carrier),
            "past the commit fraction of the slug's reach"
        );
        // ~11 degrees off: at 400u that is ~78u of miss, past the far side of
        // anything that flies.
        let off_axis = Quat::from_rotation_y(0.2) * Vec3::NEG_Z;
        assert!(
            !ai_railgun_envelope(ahead, off_axis, reach, carrier),
            "the bore is off the target's line"
        );
        assert!(
            !ai_railgun_envelope(Vec3::ZERO, Vec3::NEG_Z, reach, carrier),
            "a degenerate bearing is not a shot"
        );
    }

    /// The whole point of deriving the gate: the same bearing error that still
    /// lands on a carrier flies past a skiff, so the two hulls must answer
    /// differently.
    #[test]
    fn a_skiff_is_a_narrower_thing_to_commit_on_than_a_carrier() {
        let reach = 1_000.0;
        let distance = 400.0;
        // 2 degrees off the bore: 14u of miss at this range. A carrier is 19.4u
        // of arm and eats it; a 4.8u skiff is long gone.
        let bore = Quat::from_rotation_y(0.035) * Vec3::NEG_Z;
        let to_target = Vec3::NEG_Z * distance;

        assert!(
            ai_railgun_envelope(to_target, bore, reach, 19.4),
            "a carrier is still under the bore"
        );
        assert!(
            !ai_railgun_envelope(to_target, bore, reach, 4.8),
            "a skiff is not"
        );
    }

    /// A section frozen mid-pacing and mid-launch-cooldown thaws with the
    /// same time left on both: a Load does not hand an AI lance a free
    /// commit, nor a bay a free launch.
    #[test]
    fn a_thawed_section_keeps_its_ai_lance_pacing_and_bay_cooldown() {
        use nova_gameplay::prelude::Health;

        use crate::sections::{
            frozen::prelude::{freeze_section, thaw_section},
            section_animation::prelude::SectionAnimations,
            torpedo_section::{TorpedoSectionSpawnerEntity, TorpedoSectionSpawnerFireState},
        };

        let mut world = World::new();
        let spawn_section = |world: &mut World| {
            let spawner = world
                .spawn(TorpedoSectionSpawnerFireState(Cooldown::new(1.0)))
                .id();
            world
                .spawn((
                    Health::new(100.0),
                    SectionAnimations::new(Vec::new()),
                    TorpedoSectionSpawnerEntity(spawner),
                ))
                .id()
        };
        let section = spawn_section(&mut world);
        let mut pacing = AIRailgun::default();
        pacing.cooldown.trigger_for(9.5);
        world.entity_mut(section).insert(pacing);
        let spawner = world.get::<TorpedoSectionSpawnerEntity>(section).unwrap().0;
        world
            .get_mut::<TorpedoSectionSpawnerFireState>(spawner)
            .unwrap()
            .trigger_for(0.25);

        let frozen = freeze_section(&world, section).expect("a settled section freezes");
        let thawed = spawn_section(&mut world);
        thaw_section(&mut world.commands().entity(thawed), frozen);
        world.flush();

        assert_eq!(
            world.get::<AIRailgun>(thawed).unwrap().cooldown.remaining(),
            9.5
        );
        let spawner = world.get::<TorpedoSectionSpawnerEntity>(thawed).unwrap().0;
        assert_eq!(
            world
                .get::<TorpedoSectionSpawnerFireState>(spawner)
                .unwrap()
                .remaining(),
            0.25
        );
    }
}
