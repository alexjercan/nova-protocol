//! Per-turret point defense: which inbound torpedo each individual mount is
//! defending against.
//!
//! [`AIPointDefenseTarget`] is per-SHIP, so every turret on a hull swings onto
//! the same torpedo. The obvious complaint about that is overkill, but the real
//! defect is IDLENESS: a turret handed a target under its own hull cannot
//! depress far enough to engage it, so it contributes nothing while a torpedo it
//! COULD have hit flies in unopposed.
//!
//! So the rule is not "spread the fire out", it is **never assign a turret a
//! target it cannot engage**. Splitting falls out of that for free, and a hull
//! whose mounts can all see one torpedo still puts all of them on it.
//!
//! DWELL is mandatory. Slew time is real: a mount that re-decides every tick
//! swings between targets and hits nothing. A turret holds its torpedo until it
//! dies, leaves its arc, or something far more urgent turns up.
//!
//! CONTROLLER-AGNOSTIC. This pass sat under `input/ai/` for historical reasons
//! only - nothing in it reads a behavior state, a threat memory or an AI
//! target. It assigns PLAYER mounts too; which of the player's mounts it may
//! touch is the one thing [`ownership`](super::ownership) decides.

use std::collections::{HashMap, HashSet};

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;

use super::ownership::PointDefenseMount;
use crate::{
    input::ai::{AIPointDefenseRange, AI_POINT_DEFENSE_RANGE},
    prelude::*,
};

/// The inbound torpedo THIS turret is defending against, or `None` when there
/// is nothing it can reach.
///
/// `None` is a real answer, not an absence: a turret carrying this component
/// and holding `None` has been told there is nothing in its arc worth swinging
/// onto, and goes back to the ship's primary target rather than falling back on
/// the ship-wide point-defense pick. That fallback IS the dogpile.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Eq, Deref, DerefMut, Reflect)]
#[reflect(Component)]
pub struct TurretDefenseTarget(pub Option<Entity>);

/// Whether a ship's own turrets can aim at the torpedo that arrives first, on
/// the root of every ship that defends itself.
#[derive(Component, Debug, Clone, Copy, Default, PartialEq, Reflect)]
#[reflect(Component)]
pub struct PointDefenseBlock {
    /// Whether no turret that is free to fire can aim at that torpedo.
    pub blocked: bool,
    /// Seconds the block has lasted.
    pub seconds: f32,
}

/// How long a block must last before it is reported. A turret loses and finds
/// its target within a few ticks while a torpedo weaves along the edge of its
/// arc, and that is nothing a pilot has to answer.
const POINT_DEFENSE_BLOCK_SECS: f32 = 0.5;

/// How much more imminent a rival torpedo must be before it takes a mount off
/// the one it is already tracking: half the time to impact.
///
/// This is the dwell knob, and it is deliberately blunt. Anything close to 1.0
/// re-decides on noise, which costs a slew every time and lands nothing. At 0.5
/// a turret only breaks off for a threat arriving in half the time - a torpedo
/// about to connect while the one it is tracking is still crossing the
/// envelope.
const AI_PD_URGENCY_FACTOR: f32 = 0.5;

/// Radians shaved off both ends of a turret's arc when ACQUIRING (never when
/// holding): about 3 degrees. A torpedo sitting exactly on the depression floor
/// would otherwise be picked up and dropped on alternate frames as it drifts
/// across the limit, which is the same swinging-and-hitting-nothing that dwell
/// exists to prevent.
const AI_PD_ARC_MARGIN: f32 = 0.05;

/// One torpedo, as a threat to one particular hull.
struct PointDefenseThreat {
    /// The torpedo.
    entity: Entity,
    /// Where it is now - what the turret has to bear on.
    position: Vec3,
    /// Seconds until it arrives, closing speed permitting. Lower is more
    /// urgent; a torpedo not closing on this hull is `f32::MAX`, so it sorts
    /// last without needing a separate tier.
    time_to_impact: f32,
    /// Whether a turret may be given it. One aimed at this hull is kept beyond
    /// the range too, but only to warn the pilot while there is time to turn.
    in_range: bool,
    /// Whether it comes for this hull: it is aimed at it, or it is aimed at
    /// nothing and closes in. One that passes on its way to another ship is no
    /// reason to turn this one.
    comes_here: bool,
}

/// Give every turret on a PILOTED ship - AI or player - a defense slot to be
/// assigned.
///
/// A separate system rather than a `#[require]` on the turret, because the
/// turret section is a ship-layer type that must not know who flies it, and
/// rather than an observer, because a turret's ship is only knowable once it is
/// parented.
///
/// An UNPILOTED hull (a bare example rig, a drifting prop) gets no slot: the
/// slot is what makes a mount answerable to a computer, and those hulls have
/// nobody aboard.
#[expect(
    clippy::type_complexity,
    reason = "the ship filter names both piloted markers"
)]
pub(super) fn insert_turret_defense_target(
    mut commands: Commands,
    q_turret: Query<(Entity, &ChildOf), (With<TurretSectionMarker>, Without<TurretDefenseTarget>)>,
    q_ship: Query<
        (),
        (
            With<SpaceshipRootMarker>,
            Or<(With<AISpaceshipMarker>, With<PlayerSpaceshipMarker>)>,
        ),
    >,
) {
    for (turret, ChildOf(ship)) in &q_turret {
        if q_ship.contains(*ship) {
            commands
                .entity(turret)
                .insert(TurretDefenseTarget::default());
            commands
                .entity(*ship)
                .insert_if_new(PointDefenseBlock::default());
        }
    }
}

/// Whether `turret` can swing its muzzle onto `position`.
///
/// A turret whose joint tree the arc solver did not recognise carries no
/// [`TurretSectionArc`] and bears anywhere - fail-open, so an exotic mod mount
/// keeps defending its ship instead of silently standing down.
fn bears_on(
    turret: &GlobalTransform,
    arc: Option<&TurretSectionArc>,
    position: Vec3,
    margin: f32,
) -> bool {
    let Some(arc) = arc else {
        return true;
    };
    let (_, rotation, mount) = turret.to_scale_rotation_translation();
    arc.bears_on(rotation, position - mount, margin)
}

/// Whether the line from a mount at `origin` to a torpedo at `target` runs
/// through the hull docked to its ship, `partner`. Point defense is exempt
/// from the line-of-fire gate, so this is what keeps a mount from shooting
/// the ship it holds. Sensor colliders are transparent, as they are to rounds.
fn masked_by_partner(
    spatial: &SpatialQuery,
    q_sensor: &Query<(), With<Sensor>>,
    q_collider_of: &Query<&ColliderOf>,
    partner: Option<Entity>,
    origin: Vec3,
    target: Vec3,
) -> bool {
    let Some(partner) = partner else {
        return false;
    };
    let to_target = target - origin;
    let Ok(direction) = Dir3::new(to_target) else {
        return false;
    };
    spatial
        .cast_ray_predicate(
            origin,
            direction,
            to_target.length(),
            true,
            &SpatialQueryFilter::default(),
            &|collider| {
                !q_sensor.contains(collider)
                    && q_collider_of
                        .get(collider)
                        .is_ok_and(|of| of.body == partner)
            },
        )
        .is_some()
}

/// Whether the computer may put a target on this mount.
///
/// A mount with NO ownership slot is an AI ship's, and the AI holds its whole
/// battery all the time. A mount that HAS one is on the player's hull, where
/// the computer is only ever the third tier of
/// [`MountAuthority`](super::ownership::MountAuthority).
fn computer_may_assign(mount: Option<&PointDefenseMount>) -> bool {
    mount.is_none_or(PointDefenseMount::computer_owns)
}

/// Assign each PD-capable turret on a piloted ship its own inbound torpedo.
///
/// An [`AINonCombatant`] hull builds no threat list, so both passes below hand
/// its mounts `None` and a wreck neutralized mid-intercept lets go of the
/// torpedo it was tracking. Clearing beats skipping: a mount left on a stale
/// assignment would keep firing, which is the whole defect.
///
/// A mount carrying a [`PointDefenseMount`] (every turret on the PLAYER's hull)
/// is only the computer's while that slot says so. One condition, applied at
/// both passes: a mount the player holds is cleared and left alone, so taking a
/// mount back also takes back its claim on the torpedo, freeing it for a mount
/// that is still the computer's.
///
/// A mount on a docked ship is never given a torpedo whose line runs through
/// the hull it is docked to ([`masked_by_partner`]), at either pass.
///
/// The last pass answers a different question for the pilot, in
/// [`PointDefenseBlock`]: can any turret that is free to fire aim at the
/// torpedo that arrives first? It looks at a torpedo aimed at this hull from
/// any distance: inside the turrets' range a turn comes too late. A ship with no such turret is not blocked,
/// because no turn of the hull would help it.
#[expect(
    clippy::type_complexity,
    reason = "one query term per assignment input"
)]
pub(crate) fn update_turret_point_defense(
    q_torpedoes: Query<
        (
            Entity,
            &Transform,
            Option<&LinearVelocity>,
            Option<&Allegiance>,
            Option<&ProjectileOwner>,
            Option<&TorpedoTargetEntity>,
        ),
        (With<TorpedoProjectileMarker>, With<TorpedoTargetChosen>),
    >,
    q_terms: Query<HostilityTerms>,
    q_ship: Query<
        (
            Entity,
            &Transform,
            Option<&ComputedCenterOfMass>,
            &Allegiance,
            Option<&AIPointDefenseRange>,
        ),
        (
            With<SpaceshipRootMarker>,
            Or<(With<AISpaceshipMarker>, With<PlayerSpaceshipMarker>)>,
            Without<AINonCombatant>,
        ),
    >,
    mut q_turret: Query<
        (
            Entity,
            &GlobalTransform,
            Option<&TurretSectionArc>,
            &ChildOf,
            Option<&PointDefenseMount>,
            &mut TurretDefenseTarget,
            Has<SectionInactiveMarker>,
            Option<&SectionAmmo>,
        ),
        With<TurretSectionMarker>,
    >,
    mut q_block: Query<(Entity, &mut PointDefenseBlock)>,
    q_docked: Query<&DockedShip>,
    q_connection: Query<&DockingConnection>,
    spatial: SpatialQuery,
    q_sensor: Query<(), With<Sensor>>,
    q_collider_of: Query<&ColliderOf>,
) {
    let partner_of = |ship: Entity| {
        let connection = q_connection.get(q_docked.get(ship).ok()?.connection).ok()?;
        Some(if connection.first_ship == ship {
            connection.second_ship
        } else {
            connection.first_ship
        })
    };
    let masked = |ship: Entity, origin: Vec3, target: Vec3| {
        masked_by_partner(
            &spatial,
            &q_sensor,
            &q_collider_of,
            partner_of(ship),
            origin,
            target,
        )
    };
    // Threats are per-HULL, not global: the same torpedo is seconds from one
    // ship and merely nearby to another, and imminence is what the assignment
    // sorts on.
    let mut threats: HashMap<Entity, Vec<PointDefenseThreat>> = HashMap::new();
    // Where the torpedo that arrives first at each hull is, for the last pass.
    let mut first_arrivals: HashMap<Entity, Vec3> = HashMap::new();
    for (ship, transform, com, own_allegiance, pd_range) in &q_ship {
        let anchor = live_structure_anchor(transform, com);
        let range = pd_range.map_or(AI_POINT_DEFENSE_RANGE, |range| range.0);
        let own = ship_party(ship, Some(own_allegiance), &q_terms);
        let mut ship_threats: Vec<PointDefenseThreat> = q_torpedoes
            .iter()
            .filter_map(
                |(torpedo, t_transform, velocity, allegiance, owner, torpedo_target)| {
                    let threat = projectile_party(torpedo, allegiance, owner, &q_terms);
                    if ship_hostility(own, threat) != HostilityType::Hostile {
                        return None;
                    }
                    let position = t_transform.translation;
                    let separation = anchor - position;
                    let distance = separation.length();
                    let aimed_at = torpedo_target.map(|target| **target);
                    let in_range = distance <= range;
                    if distance <= f32::EPSILON || !(in_range || aimed_at == Some(ship)) {
                        return None;
                    }
                    // Time to impact off the CLOSING component, so a torpedo
                    // crossing the hull's bow is correctly less urgent than one
                    // driving straight at it even from the same distance. A
                    // torpedo hunting this ship by name and not yet closing (it
                    // is still turning onto course) still counts as arriving.
                    let closing = velocity
                        .map(|velocity| velocity.dot(separation / distance))
                        .unwrap_or(0.0);
                    let time_to_impact = if closing > f32::EPSILON {
                        distance / closing
                    } else if aimed_at == Some(ship) {
                        distance
                    } else {
                        f32::MAX
                    };
                    Some(PointDefenseThreat {
                        entity: torpedo,
                        position,
                        time_to_impact,
                        in_range,
                        comes_here: aimed_at
                            .map_or(closing > f32::EPSILON, |target| target == ship),
                    })
                },
            )
            .collect();
        ship_threats.sort_by(|a, b| a.time_to_impact.total_cmp(&b.time_to_impact));
        if let Some(first) = ship_threats.iter().find(|threat| threat.comes_here) {
            first_arrivals.insert(ship, first.position);
        }
        ship_threats.retain(|threat| threat.in_range);
        if !ship_threats.is_empty() {
            threats.insert(ship, ship_threats);
        }
    }

    // Torpedoes some mount is already on. Claims are what split the fire: a
    // free mount prefers a threat nobody has, and only doubles up once every
    // threat it can reach is already covered.
    let mut claimed: HashSet<Entity> = HashSet::new();

    // Pass one: DWELL. Every turret that can still work its current target
    // keeps it, and claims it, before any turret is allowed to choose.
    for (_, transform, arc, ChildOf(ship), mount, mut assignment, ..) in &mut q_turret {
        if !computer_may_assign(mount) {
            assignment.set_if_neq(TurretDefenseTarget(None));
            continue;
        }
        let Some(current) = **assignment else {
            continue;
        };
        let hold = threats
            .get(ship)
            .and_then(|threats| threats.iter().find(|threat| threat.entity == current))
            // Dead, out of range or no longer hostile: the pick is not a threat.
            .filter(|threat| {
                bears_on(transform, arc, threat.position, 0.0)
                    && !masked(*ship, transform.translation(), threat.position)
            })
            .is_some_and(|held| {
                // ...unless something far more urgent has turned up that this
                // mount can also reach.
                !threats[ship].iter().any(|rival| {
                    rival.entity != current
                        && rival.time_to_impact < held.time_to_impact * AI_PD_URGENCY_FACTOR
                        && bears_on(transform, arc, rival.position, AI_PD_ARC_MARGIN)
                        && !masked(*ship, transform.translation(), rival.position)
                })
            });
        if hold {
            claimed.insert(current);
        } else {
            assignment.set_if_neq(TurretDefenseTarget(None));
        }
    }

    // Pass two: fill the idle mounts, most imminent reachable threat first,
    // preferring one nobody has claimed.
    for (turret, transform, arc, ChildOf(ship), mount, mut assignment, ..) in &mut q_turret {
        if assignment.is_some() || !computer_may_assign(mount) {
            continue;
        }
        let pick = threats.get(ship).and_then(|threats| {
            threats
                .iter()
                .filter(|threat| {
                    bears_on(transform, arc, threat.position, AI_PD_ARC_MARGIN)
                        && !masked(*ship, transform.translation(), threat.position)
                })
                // `threats` is already sorted by imminence, so the first
                // unclaimed one wins outright and `min_by_key` only has to
                // break the claimed/unclaimed tier.
                .min_by_key(|threat| claimed.contains(&threat.entity))
                .map(|threat| threat.entity)
        });
        if let Some(pick) = pick {
            claimed.insert(pick);
        }
        if **assignment != pick {
            // Only on a real change, so the log reads as the assignment
            // DECISIONS a fight made rather than a per-frame dump.
            debug!("update_turret_point_defense: mount {turret:?} -> {pick:?}");
        }
        assignment.set_if_neq(TurretDefenseTarget(pick));
    }

    // Pass three: tell the pilot. Not read off the assignments: a turret busy
    // with a later torpedo still leaves the first one without an answer.
    let mut free: HashMap<Entity, bool> = HashMap::new();
    for (_, transform, arc, ChildOf(ship), mount, _, inactive, ammo) in &q_turret {
        if inactive || ammo.is_some_and(SectionAmmo::is_empty) || !computer_may_assign(mount) {
            continue;
        }
        let Some(&first) = first_arrivals.get(ship) else {
            continue;
        };
        *free.entry(*ship).or_default() |=
            bears_on(transform, arc, first, 0.0) && !masked(*ship, transform.translation(), first);
    }
    for (ship, mut block) in &mut q_block {
        let blocked = free.get(&ship) == Some(&false);
        if block.blocked != blocked {
            block.blocked = blocked;
        }
    }
}

/// Report a [`PointDefenseBlock`] once it has lasted
/// [`POINT_DEFENSE_BLOCK_SECS`], one time per block.
pub(super) fn report_point_defense_block(
    time: Res<Time>,
    mut commands: Commands,
    mut q_ship: Query<(&mut PointDefenseBlock, Option<&EntityId>)>,
) {
    for (mut block, id) in &mut q_ship {
        if !block.blocked {
            if block.seconds != 0.0 {
                block.seconds = 0.0;
            }
            continue;
        }
        let before = block.seconds;
        if before >= POINT_DEFENSE_BLOCK_SECS {
            continue;
        }
        block.seconds += time.delta_secs();
        if block.seconds < POINT_DEFENSE_BLOCK_SECS {
            continue;
        }
        let Some(id) = id else {
            continue;
        };
        debug!("report_point_defense_block: ship '{}'", id.0);
        commands.fire::<OnPointDefenseBlockedEvent>(OnStopCompleteEventInfo {
            id: id.0.clone(),
            type_name: SPACESHIP_TYPE_NAME.to_owned(),
        });
    }
}

#[cfg(test)]
mod tests {
    use bevy::time::TimeUpdateStrategy;

    use super::*;

    #[derive(Resource, Default)]
    struct Reports(Vec<String>);

    /// A ship at the origin with one turret on its back that cannot aim below
    /// its own hull, and one hostile torpedo that flies at the ship.
    fn rig(torpedo_from: Vec3) -> (App, Entity, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(
            core::time::Duration::from_millis(100),
        ));
        app.init_resource::<Reports>();
        app.init_resource::<avian3d::collider_tree::ColliderTrees>();
        app.add_observer(|event: On<GameEvent>, mut reports: ResMut<Reports>| {
            if event.event().name() == OnPointDefenseBlockedEvent::name() {
                let data = event.event().info().data.clone().expect("a payload");
                reports
                    .0
                    .push(data["id"].as_str().expect("an id").to_owned());
            }
        });
        app.add_systems(
            Update,
            (update_turret_point_defense, report_point_defense_block).chain(),
        );
        let ship = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                EntityId::new("player"),
                Transform::default(),
                Allegiance::Player,
                PointDefenseBlock::default(),
            ))
            .id();
        let turret = app
            .world_mut()
            .spawn((
                TurretSectionMarker,
                TurretDefenseTarget::default(),
                PointDefenseMount {
                    authority: crate::prelude::MountAuthority::FlightComputer,
                    ..default()
                },
                TurretSectionArc::from_tree(&TurretSectionConfig::default().root)
                    .expect("a plain mount has an arc"),
                SectionAmmo::new(10),
                GlobalTransform::from(Transform::from_xyz(0.0, 1.0, 0.0)),
                ChildOf(ship),
            ))
            .id();
        let torpedo = app
            .world_mut()
            .spawn((
                TorpedoProjectileMarker,
                TorpedoTargetChosen,
                TorpedoTargetEntity(ship),
                Allegiance::Enemy,
                Transform::from_translation(torpedo_from),
                LinearVelocity(-torpedo_from.normalize() * 10.0),
            ))
            .id();
        (app, ship, turret, torpedo)
    }

    fn run(app: &mut App, ticks: usize) -> usize {
        for _ in 0..ticks {
            app.update();
        }
        app.world().resource::<Reports>().0.len()
    }

    #[test]
    fn a_torpedo_under_the_hull_is_reported_once_until_the_turret_can_aim_again() {
        let (mut app, _, _, torpedo) = rig(Vec3::NEG_Y * 100.0);
        assert_eq!(run(&mut app, 3), 0, "a short block is no report");
        assert_eq!(run(&mut app, 20), 1, "one report for the whole block");
        assert_eq!(app.world().resource::<Reports>().0, ["player"]);

        let place = |app: &mut App, at: Vec3| {
            app.world_mut()
                .get_mut::<Transform>(torpedo)
                .unwrap()
                .translation = at;
        };
        place(&mut app, Vec3::Y * 100.0);
        assert_eq!(run(&mut app, 10), 1, "the turret has a clear shot");
        place(&mut app, Vec3::NEG_Y * 100.0);
        assert_eq!(run(&mut app, 10), 2, "a new block is a new report");
    }

    #[test]
    fn a_torpedo_beyond_the_turrets_range_is_reported_but_not_shot_at() {
        let far = AI_POINT_DEFENSE_RANGE * 4.0;
        let (mut app, ship, turret, torpedo) = rig(Vec3::NEG_Y * far);
        assert_eq!(run(&mut app, 20), 1, "aimed at the ship");

        app.world_mut()
            .get_mut::<Transform>(torpedo)
            .unwrap()
            .translation = Vec3::Y * far;
        run(&mut app, 3);
        assert!(!app.world().get::<PointDefenseBlock>(ship).unwrap().blocked);
        let assigned = app.world().get::<TurretDefenseTarget>(turret).unwrap();
        assert_eq!(assigned.0, None, "in the arc, but out of range");
    }

    /// Turning the hull helps none of these, so none of them is a block.
    #[test]
    fn a_ship_no_turn_can_help_reports_no_block() {
        type Change = fn(&mut World, Entity, Entity);
        let cases: [(&str, Change); 4] = [
            ("an empty magazine", |world, turret, _| {
                world.get_mut::<SectionAmmo>(turret).unwrap().rounds = 0;
            }),
            ("a broken turret", |world, turret, _| {
                world.entity_mut(turret).insert(SectionInactiveMarker);
            }),
            ("a turret the player aims", |world, turret, _| {
                world
                    .get_mut::<PointDefenseMount>(turret)
                    .unwrap()
                    .authority = crate::prelude::MountAuthority::PlayerManual;
            }),
            ("a torpedo for another ship", |world, _, torpedo| {
                let other = world.spawn_empty().id();
                world.entity_mut(torpedo).insert(TorpedoTargetEntity(other));
            }),
        ];
        for (what, change) in cases {
            let (mut app, _, turret, torpedo) = rig(Vec3::NEG_Y * 100.0);
            change(app.world_mut(), turret, torpedo);
            assert_eq!(run(&mut app, 20), 0, "{what}");
        }
    }
}
