//! Under-fire memory and the evade clocks: who recently hit this ship
//! ([`AIThreat`]) and where the evade cycle is ([`AIEvade`]). The behavior
//! state machine reads both to decide when to jink.

use core::time::Duration;

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::*;

#[cfg(test)]
use super::acquisition::update_ai_target;
#[cfg(test)]
use super::behavior::update_behavior_state;
#[cfg(test)]
use super::maneuver::{ai_evade_direction, ai_evade_leg, update_combat_flight};
#[cfg(test)]
use crate::input::targeting::update_sensor_contacts;
use crate::prelude::*;

/// How long (s) a hostile hit stays "recent" for the threat model: within
/// this window the ship counts as under fire and the attacker biases target
/// selection.
const AI_THREAT_DAMAGE_MEMORY_SECS: f32 = 3.0;
/// Range (u) inside which a hostile holding its nose on me counts as a
/// threat even before a shot lands. Kept just past the guns' fire gate
/// (180 u): a nose on me further out cannot hurt me yet. Tracks the gate, so
/// it moves with any `projectile_lifetime` change - see AI_FIRE_RANGE_FACTOR
/// in `guns.rs`.
pub(super) const AI_THREAT_AIM_RANGE: f32 = 200.0;
/// Aim cone (cos) for the aiming-at-me signal: the hostile's hull forward
/// against the bearing to my anchor. A cheap proxy - turrets can aim off
/// the hull axis - accepted as such; true incoming-projectile detection is
/// the follow-up if evasion feels blind.
pub(super) const AI_THREAT_AIM_COS: f32 = 0.95;
/// Jink legs in one evade cycle.
///
/// A COUNT, not a duration: each leg is over when the hull has actually
/// carried itself off the line (`ai_evade_leg` in `maneuver.rs`), so the
/// cycle lasts as long as the hull takes. Three legs is a weave - out, across
/// and back - and an odd count leaves the ship off the line it started on.
pub(super) const AI_EVADE_LEGS: u32 = 3;
/// FLOOR (s) on the refractory period after an evade cycle, before a threat
/// can trigger the next one.
///
/// Without a refractory period a hostile that keeps its nose on the ship
/// would re-trigger Evade every frame and the standoff orbit would never be
/// seen; with one a fight reads as jink bursts with engage windows between
/// them. The window itself is one jink leg's own deadline
/// (`update_behavior_state`), so it scales with the hull the way the cycle
/// does - this is only the floor under a hull whose legs are quick.
const AI_EVADE_COOLDOWN_SECS: f32 = 1.5;
/// Distance discount for the ship that recently damaged me: whoever is
/// shooting me steals the pick from comparably distant hostiles.
pub(super) const AI_THREAT_ATTACKER_DISCOUNT: f32 = 0.5;

/// The ship's under-fire memory: how recently a hostile hit landed and who
/// fired it. Written by `on_damage_track_threat`, ticked by
/// `update_behavior_state`; drives the Engage -> Evade transition and the
/// attacker bias in `pick_ai_target`. Required by [`AISpaceshipMarker`].
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct AIThreat {
    /// Time left in the recent-damage memory; ready = not under fire.
    pub(crate) damage_memory: Cooldown,
    /// The ship root behind the remembered damage (a hit's source resolved
    /// through [`ProjectileOwner`]). May be despawned by read time; the
    /// picker simply no longer finds it, while the memory still evades.
    ///
    /// Skipped by serde: an `Entity` does not survive a save. `freeze_ai`
    /// keeps the attacker by its id beside this record, and the thaw names
    /// the live ship with that id again
    /// ([`resolve_thawed_ship_refs`](super::resolve_thawed_ship_refs)).
    #[cfg_attr(feature = "serde", serde(skip))]
    pub(crate) attacker: Option<Entity>,
}

impl Default for AIThreat {
    fn default() -> Self {
        Self {
            // A fresh Cooldown is ready: a freshly spawned ship has not been shot yet.
            damage_memory: Cooldown::new(AI_THREAT_DAMAGE_MEMORY_SECS),
            attacker: None,
        }
    }
}

impl AIThreat {
    /// Remember a hostile hit: restart the memory window and note the
    /// attacker. An unattributed hit (no resolvable owner) keeps the
    /// previous attacker - the shooter most likely has not changed.
    pub(crate) fn record(&mut self, attacker: Option<Entity>) {
        self.damage_memory.trigger();
        self.attacker = attacker.or(self.attacker);
    }

    /// Whether a hostile hit landed within the memory window.
    pub(crate) fn recently_damaged(&self) -> bool {
        !self.damage_memory.ready()
    }

    /// Whether the ship is under fire: a hostile hit landed within the memory
    /// window. The threat check a non-combatant flies by, since it scans
    /// nothing.
    pub fn under_fire(&self) -> bool {
        self.recently_damaged()
    }

    /// The remembered attacker, while the memory window is open.
    pub(crate) fn recent_attacker(&self) -> Option<Entity> {
        self.recently_damaged().then_some(self.attacker).flatten()
    }
}

/// Hit points one attacker must deal a Neutral ship, net of what has drained,
/// before the Neutral answers it.
///
/// Sized against the shipped weapons and hulls: a PDC round lands 4 and a PDC
/// fires 100 a second, so one short burst crosses it, while a single round or
/// a scrape does not. It is half of a light hull plate (60). A bump is priced
/// by its speed and the mass behind it: square on, two hulls of 54 sections
/// cross it at about 35 m/s, and two of 180 at about 22 m/s.
pub const NEUTRAL_RETALIATION_THRESHOLD: f32 = 30.0;

/// Hit points per second that drain from each attacker's tally on a Neutral
/// ship.
///
/// The drain is what separates sustained fire from incidents: a weapon fills
/// the tally far faster than this, while bumps spread over minutes never add
/// up to the threshold.
pub(crate) const NEUTRAL_PROVOCATION_DRAIN: f32 = 10.0;

/// How much each ship has hurt this one lately, toward
/// [`NEUTRAL_RETALIATION_THRESHOLD`]. Written by `on_damage_track_threat` on
/// a Neutral ship only; required by [`AISpaceshipMarker`].
///
/// Each tally drains at [`NEUTRAL_PROVOCATION_DRAIN`], applied when the next
/// hit lands rather than every frame, so a ship nobody touches costs nothing.
/// Frozen with the rest of the AI state by each attacker's id
/// ([`FrozenProvocationTally`]); the thaw names the live ship with that id
/// again, with the tally's age kept
/// ([`resolve_thawed_ship_refs`](super::resolve_thawed_ship_refs)).
#[derive(Component, Debug, Clone, Default, Reflect)]
#[reflect(Component)]
pub struct AIProvocation {
    tallies: Vec<ProvocationTally>,
}

/// One attacker's undrained damage and the virtual time it was last updated.
#[derive(Debug, Clone, Copy, Reflect)]
struct ProvocationTally {
    attacker: Entity,
    damage: f32,
    at: f32,
}

impl AIProvocation {
    /// Every tally, its attacker by id, aged against `now` (virtual
    /// seconds). A tally whose attacker is gone or has no id names nothing a
    /// thaw could find, as the live tally no longer meets a live attacker.
    pub(super) fn freeze(&self, world: &World, now: f32) -> Vec<FrozenProvocationTally> {
        self.tallies
            .iter()
            .filter_map(|tally| {
                Some(FrozenProvocationTally {
                    attacker: ship_id(world, tally.attacker)?,
                    damage: tally.damage,
                    seconds_ago: now - tally.at,
                })
            })
            .collect()
    }

    /// Whether no attacker has a tally.
    pub(super) fn is_empty(&self) -> bool {
        self.tallies.is_empty()
    }

    /// Put back a frozen tally on its live `attacker`, aged against `now`.
    pub(super) fn thaw(&mut self, attacker: Entity, frozen: &FrozenProvocationTally, now: f32) {
        self.tallies.push(ProvocationTally {
            attacker,
            damage: frozen.damage,
            at: now - frozen.seconds_ago,
        });
    }

    /// Add `amount` hit points from `attacker` at `now` (virtual seconds) and
    /// return whether that attacker's tally has reached the threshold.
    ///
    /// Every tally drains first, and an empty one is forgotten, so an attacker
    /// that despawned does not linger in the list.
    pub(crate) fn provoke(&mut self, attacker: Entity, amount: f32, now: f32) -> bool {
        for tally in &mut self.tallies {
            // A hit from the fixed step can read a clock a step behind one
            // from Update; a negative interval drains nothing.
            let elapsed = (now - tally.at).max(0.0);
            tally.damage = (tally.damage - NEUTRAL_PROVOCATION_DRAIN * elapsed).max(0.0);
            tally.at = tally.at.max(now);
        }
        self.tallies.retain(|tally| tally.damage > 0.0);
        let index = match self
            .tallies
            .iter()
            .position(|tally| tally.attacker == attacker)
        {
            Some(index) => index,
            None => {
                self.tallies.push(ProvocationTally {
                    attacker,
                    damage: 0.0,
                    at: now,
                });
                self.tallies.len() - 1
            }
        };
        let tally = &mut self.tallies[index];
        tally.damage += amount;
        tally.damage >= NEUTRAL_RETALIATION_THRESHOLD
    }
}

/// The evade cycle's state: how many jink legs are left to fly, the leg being
/// flown and its liveness deadline, and the refractory period before the next
/// cycle. Managed by `update_behavior_state`; `update_combat_flight` reads
/// `Self::leg` to fly the current jink. Required by [`AISpaceshipMarker`].
#[derive(Component, Debug, Clone, Reflect)]
#[reflect(Component)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct AIEvade {
    /// Legs left to fly in the current cycle. Set to [`AI_EVADE_LEGS`] on
    /// entering Evade and counted down as each leg is flown; zero is what
    /// decays the state back to Engage.
    pub(crate) legs_left: u32,
    /// Liveness deadline for the leg being flown, armed per leg from the
    /// hull's own authority (`ai_evade_leg`). A leg normally ends on the
    /// clearance it ACHIEVED; this is what moves on a hull that cannot.
    pub(crate) leg_deadline: Cooldown,
    /// Where the ship stood when the current leg began, as an offset from the
    /// target: the leg is over once it has moved its clearance from here, and
    /// an offset (not a world position) is what makes that true of a target
    /// that is running as well.
    pub(crate) leg_origin: Vec3,
    /// Refractory period after an evade cycle. Triggered on leaving Evade;
    /// starts ready so a fresh ship's first threat evades immediately.
    pub(crate) cooldown: Cooldown,
    /// The jink pattern leg currently being flown (see
    /// [`ai_evade_direction`]). Advances monotonically, wrapping.
    pub(crate) leg: u32,
}

impl Default for AIEvade {
    fn default() -> Self {
        Self {
            // No cycle running: entering Evade is what stocks the legs.
            legs_left: 0,
            // Armed per leg, so the length it is constructed with is never used.
            leg_deadline: Cooldown::new(0.0),
            leg_origin: Vec3::ZERO,
            // A fresh Cooldown is ready, so the first threat evades immediately.
            cooldown: Cooldown::new(AI_EVADE_COOLDOWN_SECS),
            leg: 0,
        }
    }
}

/// Who is behind a hit, as [`resolve_damage_attacker`] walks it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DamageAttacker {
    /// The attacking ship root, or `None` when nobody is to blame (an
    /// asteroid, debris).
    pub ship: Option<Entity>,
    /// The allegiance governing the hit: the projectile's, copied at
    /// launch, or the rammer's own.
    pub allegiance: Option<Allegiance>,
    /// Whether the hit is weapon fire: a round, a torpedo or a blast with a
    /// [`ProjectileOwner`]. A ram, a scrape or a rock is not.
    pub weapon: bool,
}

/// Resolve a damage source (the hitting collider the impact path puts in
/// `HealthApplyDamage.source`) to the attacking ship root and the
/// allegiance governing the hit, walking `ChildOf` ancestors: a turret
/// bullet carries [`ProjectileOwner`] on the collider itself, a torpedo
/// warhead on its projectile root, a detonation blast on the blast entity.
/// With no owner anywhere (a ram), the attacker is the source's own ship
/// root, if it has one.
///
/// Shared with the kill credit and the music: who beat a hull, who gets the
/// stinger and whether a fight started are one question, so they go through
/// one walk.
pub fn resolve_damage_attacker(
    source: Entity,
    q_owner: &Query<&ProjectileOwner>,
    q_allegiance: &Query<&Allegiance>,
    q_parent: &Query<&ChildOf>,
    q_ship_root: &Query<(), With<SpaceshipRootMarker>>,
) -> DamageAttacker {
    let mut allegiance = None;
    let mut entity = source;
    loop {
        if let Ok(&ProjectileOwner(owner)) = q_owner.get(entity) {
            // The projectile copies the shooter's allegiance at launch, so
            // the hit stays classifiable even if the owner died mid-flight.
            let allegiance = allegiance.or_else(|| q_allegiance.get(entity).ok().copied());
            return DamageAttacker {
                ship: Some(owner),
                allegiance,
                weapon: true,
            };
        }
        if allegiance.is_none() {
            allegiance = q_allegiance.get(entity).ok().copied();
        }
        let Ok(&ChildOf(parent)) = q_parent.get(entity) else {
            // Topmost ancestor, no owner anywhere: a direct body-to-body
            // hit. A ship root is its own attacker; anything else
            // (asteroid, debris) has nobody to blame.
            return DamageAttacker {
                ship: q_ship_root.get(entity).is_ok().then_some(entity),
                allegiance,
                weapon: false,
            };
        };
        entity = parent;
    }
}

/// Fired on the ship whose provocation tally for `shooter` crossed
/// [`NEUTRAL_RETALIATION_THRESHOLD`]: the world layer stamps the ship's
/// civilization provoked when the shooter is the player.
#[derive(Event, Debug, Clone, Copy)]
pub struct ShipProvoked {
    /// The ship root whose tally crossed the threshold.
    pub ship: Entity,
    /// The ship root that provoked it.
    pub shooter: Entity,
}

/// How long after its last attributed hit a ship root still counts as the
/// one that beat a hull ([`LastAttacker::recent`]). Long enough for a hull
/// to drift dead after the hit that killed its last drive or weapon, short
/// enough that a hull hit once and left is not credited to its first
/// shooter when something else takes it out later.
pub const LAST_ATTACKER_WINDOW: Duration = Duration::from_secs(30);

/// The ship root whose fire or ram last damaged this ship root, and when,
/// for the rules that ask who beat a hull: the open world records an
/// offence and a hull taken off it. Stamped by
/// [`on_damage_stamp_attacker`] on every attributed hit, so it names the
/// last hitter and not the one that did the most. Frozen by the attacker's
/// id and the hit's age ([`FrozenLastAttacker`]): a hull that thaws, or
/// comes back from a Load, names the same live ship with the same time left
/// in its window.
#[derive(Component, Debug, Clone, Copy, PartialEq, Reflect)]
#[reflect(Component)]
pub struct LastAttacker {
    /// The ship root behind the last attributed hit.
    pub attacker: Entity,
    /// `Time<Virtual>::elapsed_secs_f64` when that hit landed. Negative on a
    /// hull thawed into a virtual clock that has run less than the hit's age.
    pub at: f64,
}

impl LastAttacker {
    /// The attacker, while its last hit landed at most
    /// [`LAST_ATTACKER_WINDOW`] before `now` (virtual seconds): the ship
    /// root a defeat at `now` is credited to. `None` once the window has
    /// passed.
    pub fn recent(&self, now: f64) -> Option<Entity> {
        ((now - self.at).max(0.0) <= LAST_ATTACKER_WINDOW.as_secs_f64()).then_some(self.attacker)
    }
}

/// A [`LastAttacker`] in a frozen ship record: the attacker by its id, and
/// how long before the freeze its hit landed, virtual seconds.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenLastAttacker {
    /// The attacking ship root's id.
    pub attacker: EntityId,
    /// Virtual seconds from the hit to the freeze.
    pub seconds_ago: f64,
}

/// One [`AIProvocation`] tally in a frozen AI record: the attacker by its
/// id, the undrained damage and its age at the freeze, virtual seconds.
#[derive(Debug, Clone)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenProvocationTally {
    /// The attacking ship root's id.
    pub attacker: EntityId,
    /// The damage not yet drained when the tally was last updated.
    pub damage: f32,
    /// Virtual seconds from that update to the freeze.
    pub seconds_ago: f32,
}

/// The id of the live ship root `ship`; `None` when it is gone or has no
/// id. A frozen record names a ship by this: no `Entity` survives a freeze.
pub(super) fn ship_id(world: &World, ship: Entity) -> Option<EntityId> {
    world.get_entity(ship).ok()?.get::<EntityId>().cloned()
}

/// `ship`'s [`LastAttacker`] as its frozen record keeps it, or the one its
/// thaw has not resolved yet. `None` when it was never hit, or when its
/// attacker is gone or has no id: no thaw could name that attacker again,
/// as no live hull meets it again.
///
/// # Panics
///
/// When the ship carries a [`LastAttacker`] in a world with no
/// `Time<Virtual>`: the stamp read that clock.
pub fn freeze_last_attacker(world: &World, ship: Entity) -> Option<FrozenLastAttacker> {
    let root = world.entity(ship);
    if let Some(ThawedLastAttacker(pending)) = root.get::<ThawedLastAttacker>() {
        return Some(pending.clone());
    }
    let last = root.get::<LastAttacker>()?;
    let now = world
        .get_resource::<Time<Virtual>>()
        .expect("a stamped hull lives in a world with a virtual clock")
        .elapsed_secs_f64();
    Some(FrozenLastAttacker {
        attacker: ship_id(world, last.attacker)?,
        seconds_ago: now - last.at,
    })
}

/// Give a thawing ship root its frozen [`LastAttacker`]. It names its
/// attacker once a live ship root with that id stands
/// ([`resolve_thawed_ship_refs`](super::resolve_thawed_ship_refs)).
pub fn thaw_last_attacker(ship: &mut EntityCommands, frozen: FrozenLastAttacker) {
    ship.insert(ThawedLastAttacker(frozen));
}

/// A thawed ship root's [`LastAttacker`] whose attacker is not named by a
/// live entity yet.
#[derive(Component, Debug, Clone)]
pub(crate) struct ThawedLastAttacker(pub(crate) FrozenLastAttacker);

/// Stamp the damaged ship root with the ship root that hit it and the
/// virtual clock ([`LastAttacker`]), resolved as [`on_damage_track_threat`]
/// resolves a shooter. A hit with no source, a self-hit (the ship's own
/// blast) and a source with no ship root behind it (a rock) stamp nothing.
pub(super) fn on_damage_stamp_attacker(
    damage: On<HealthApplyDamage>,
    mut commands: Commands,
    time: Res<Time<Virtual>>,
    mut q_root: Query<Option<&mut LastAttacker>, With<SpaceshipRootMarker>>,
    q_owner: Query<&ProjectileOwner>,
    q_allegiance: Query<&Allegiance>,
    q_parent: Query<&ChildOf>,
    q_ship_root: Query<(), With<SpaceshipRootMarker>>,
) {
    if damage.amount <= 0.0 {
        return;
    }
    let ship = damage.entity;
    let Ok(stamped) = q_root.get_mut(ship) else {
        return;
    };
    let Some(source) = damage.source else {
        return;
    };
    let attacker =
        resolve_damage_attacker(source, &q_owner, &q_allegiance, &q_parent, &q_ship_root).ship;
    let Some(attacker) = attacker.filter(|attacker| *attacker != ship) else {
        return;
    };
    let stamp = LastAttacker {
        attacker,
        at: time.elapsed_secs_f64(),
    };
    match stamped {
        // In place: a stream of rounds would otherwise queue an insert per
        // hit.
        Some(mut stamped) => {
            stamped.set_if_neq(stamp);
        }
        // A blast hits every section it reaches in one flush, and the hull can
        // be gone before the last of its hits lands.
        None => {
            commands.entity(ship).try_insert(stamp);
        }
    }
}

/// Record hostile hits into the damaged ship's [`AIThreat`], point an armed
/// Neutral ship's [`RetaliationTarget`] at the ship that hit it, and fire
/// [`ShipProvoked`] once an attacker's tally crosses
/// [`NEUTRAL_RETALIATION_THRESHOLD`].
///
/// `HealthApplyDamage` propagates from the hit section up through `ChildOf`
/// to the ship root, so this fires once the event reaches an entity
/// carrying `AIThreat` - the AI root. Only hits whose resolved relation is
/// hostile count: the ship's own torpedo blast catching it (blast damage
/// deliberately affects the owner) must not spook it into evading itself.
///
/// A Neutral ship tallies every other ship's damage in its [`AIProvocation`],
/// whatever that ship's side, and a Player-aligned ship tallies the player's
/// own hits on it the same way. Rams count as well as fire, so a scrape is
/// forgiven and a burst of fire is not. Once one attacker's tally reaches
/// [`NEUTRAL_RETALIATION_THRESHOLD`], [`ShipProvoked`] fires on the damaged
/// ship so the world layer can stamp its civilization provoked when the
/// shooter is the player. A Neutral ship then answers that ship as well: the
/// latest ship over the threshold replaces the one before in
/// [`RetaliationTarget`], and the hit counts as hostile through
/// [`ship_hostility`]; an unarmed Neutral stays out of the fight and answers
/// nobody. Any other side keeps its allegiance rule: a Player-aligned ship
/// hit by the player does not turn on it, but its civilization is told.
///
/// A docked Neutral ship provoked by a third ship records it and stays
/// docked; its fire waits for the undock. Provoked by the player, armed or
/// not, it lets go of the dock at once, which ends the trade: the inventory
/// pair is read from the dock every frame, and a transfer applies whole or
/// not at all. A Neutral station provoked by the player lets go of the
/// player's own dock and keeps every other hull docked at it.
#[expect(
    clippy::too_many_arguments,
    reason = "one hit resolved to its shooter, its relation and the dock it ends"
)]
pub(super) fn on_damage_track_threat(
    damage: On<HealthApplyDamage>,
    mut commands: Commands,
    time: Res<Time<Virtual>>,
    mut q_ship: Query<
        (
            &Allegiance,
            &mut AIThreat,
            &mut AIProvocation,
            Has<AINonCombatant>,
            Has<DockedShip>,
            Option<&StationDocks>,
        ),
        With<AISpaceshipMarker>,
    >,
    q_connections: Query<&DockingConnection>,
    mut q_retaliation: Query<&mut RetaliationTarget>,
    q_civilization: Query<&CivilizationHostility>,
    q_owner: Query<&ProjectileOwner>,
    q_allegiance: Query<&Allegiance>,
    q_parent: Query<&ChildOf>,
    q_ship_root: Query<(), With<SpaceshipRootMarker>>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
) {
    // A zero amount is a hit on a corpse (`on_damage` zeroes absorbed damage), not
    // fire worth reacting to.
    if damage.amount <= 0.0 {
        return;
    }
    let ship = damage.entity;
    let Ok((own_allegiance, mut threat, mut provocation, non_combatant, docked, docks)) =
        q_ship.get_mut(ship)
    else {
        return;
    };
    let Some(source) = damage.source else {
        return;
    };
    let DamageAttacker {
        ship: attacker,
        allegiance: attacker_allegiance,
        ..
    } = resolve_damage_attacker(source, &q_owner, &q_allegiance, &q_parent, &q_ship_root);
    let shooter = attacker.filter(|attacker| *attacker != ship && q_ship_root.contains(*attacker));
    let tracked = shooter.filter(|&shooter| {
        *own_allegiance == Allegiance::Neutral
            || (*own_allegiance == Allegiance::Player && q_player.contains(shooter))
    });
    let provoked =
        tracked.filter(|&shooter| provocation.provoke(shooter, damage.amount, time.elapsed_secs()));
    if let Some(shooter) = provoked {
        commands.trigger(ShipProvoked { ship, shooter });
        if *own_allegiance == Allegiance::Neutral && !non_combatant {
            if let Ok(mut answering) = q_retaliation.get_mut(ship) {
                if answering.0 != Some(shooter) {
                    answering.0 = Some(shooter);
                }
            }
        }
        if q_player.contains(shooter) {
            let shooter_docked_here = docks.is_some_and(|docks| {
                docks.iter().any(|connection| {
                    q_connections
                        .get(connection)
                        .is_ok_and(|connection| connection.joins(shooter))
                })
            });
            if docked {
                commands.trigger(DockingReleaseRequest { entity: ship });
            } else if shooter_docked_here {
                commands.trigger(DockingReleaseRequest { entity: shooter });
            }
        }
    }
    let own = HostilityParty {
        entity: ship,
        allegiance: Some(own_allegiance),
        retaliation: q_retaliation.get(ship).ok(),
        civilization: q_civilization.get(ship).ok(),
    };
    let other = HostilityParty {
        entity: attacker.unwrap_or(Entity::PLACEHOLDER),
        allegiance: attacker_allegiance.as_ref(),
        retaliation: attacker.and_then(|attacker| q_retaliation.get(attacker).ok()),
        civilization: attacker.and_then(|attacker| q_civilization.get(attacker).ok()),
    };
    let hostile = ship_hostility(own, other) == HostilityType::Hostile;
    if hostile {
        threat.record(attacker);
    }
}

/// Let go of a [`RetaliationTarget`] the ship can no longer answer: the
/// target is gone or neutralized, the ship itself is out of the fight or no
/// longer Neutral (a scripted `SetAllegiance`), or the ship or its target is
/// beyond the ship's [`AILeash`]. The ship then reads
/// its calm side again and goes back to its routine; another hit may name a
/// target anew. Runs first in the AI chain, so the same frame's pick no
/// longer chases a released target.
pub(super) fn release_retaliation_target(
    mut q_ship: Query<
        (
            &Transform,
            Option<&ComputedCenterOfMass>,
            &Allegiance,
            &mut RetaliationTarget,
            Option<&AILeash>,
            Has<AINonCombatant>,
        ),
        With<AISpaceshipMarker>,
    >,
    q_target: Query<
        (
            &Transform,
            Option<&ComputedCenterOfMass>,
            Has<NeutralizedMarker>,
        ),
        With<SpaceshipRootMarker>,
    >,
) {
    for (transform, com, allegiance, mut answering, leash, non_combatant) in &mut q_ship {
        let Some(target) = answering.0 else {
            continue;
        };
        let keep = !non_combatant
            && *allegiance == Allegiance::Neutral
            && q_target
                .get(target)
                .is_ok_and(|(t_transform, t_com, neutralized)| {
                    let inside = |anchor: Vec3| {
                        leash.is_none_or(|leash| anchor.distance(leash.center) <= leash.radius)
                    };
                    !neutralized
                        && inside(live_structure_anchor(transform, com))
                        && inside(live_structure_anchor(t_transform, t_com))
                });
        if !keep {
            answering.0 = None;
        }
    }
}

#[cfg(test)]
mod threat_tests {
    // Damage attribution into the threat memory: the weapon populates
    // HealthApplyDamage.source with the hitting collider, and the observer
    // resolves it to the firing ship root through ProjectileOwner.
    use super::*;

    fn threat_world() -> (World, Entity) {
        let mut world = crate::input::ai::ai_test_world();
        world.init_resource::<Time<Virtual>>();
        world.add_observer(on_damage_track_threat);
        let ship = world
            .spawn((AISpaceshipMarker, RigidBody::Dynamic, Transform::default()))
            .id();
        (world, ship)
    }

    fn hit(world: &mut World, ship: Entity, source: Entity) {
        hit_for(world, ship, source, 10.0);
    }

    fn hit_for(world: &mut World, ship: Entity, source: Entity, amount: f32) {
        world.trigger(HealthApplyDamage {
            entity: ship,
            source: Some(source),
            amount,
        });
    }

    /// One shipped PDC round's damage.
    const PDC_ROUND: f32 = 4.0;

    fn recent_attacker(world: &World, ship: Entity) -> Option<Entity> {
        world
            .entity(ship)
            .get::<AIThreat>()
            .unwrap()
            .recent_attacker()
    }

    /// Every attributed hit restamps the hull with its attacker and the
    /// virtual clock, and the stamp names the attacker for the window only.
    #[test]
    fn an_attributed_hit_stamps_the_last_attacker_for_the_window() {
        let mut world = World::new();
        world.init_resource::<Time<Virtual>>();
        world.add_observer(on_damage_stamp_attacker);
        let hull = world.spawn(SpaceshipRootMarker).id();
        let first = world.spawn(SpaceshipRootMarker).id();
        let second = world.spawn(SpaceshipRootMarker).id();
        let now = |world: &World| world.resource::<Time<Virtual>>().elapsed_secs_f64();
        let stamp = |world: &World| *world.get::<LastAttacker>(hull).expect("the hull was hit");

        let round = world.spawn(ProjectileOwner(first)).id();
        hit(&mut world, hull, round);
        world.flush();
        assert_eq!(stamp(&world).recent(now(&world)), Some(first));

        world
            .resource_mut::<Time<Virtual>>()
            .advance_by(LAST_ATTACKER_WINDOW);
        assert_eq!(
            stamp(&world).recent(now(&world)),
            Some(first),
            "the window's last moment still names the attacker"
        );
        world
            .resource_mut::<Time<Virtual>>()
            .advance_by(Duration::from_millis(1));
        assert_eq!(stamp(&world).recent(now(&world)), None, "the window passed");

        let round = world.spawn(ProjectileOwner(second)).id();
        hit(&mut world, hull, round);
        world.flush();
        assert_eq!(
            stamp(&world).recent(now(&world)),
            Some(second),
            "a later hit restamps the hull"
        );
        hit(&mut world, hull, hull);
        world.flush();
        assert_eq!(
            stamp(&world).attacker,
            second,
            "the hull's own blast stamps nothing"
        );
    }

    /// One blast can take a hull nobody hit before: the hull is gone by the
    /// time its stamp lands, and a plain insert would panic there.
    #[test]
    fn a_first_hit_that_takes_the_hull_stamps_nothing() {
        let mut world = World::new();
        world.init_resource::<Time<Virtual>>();
        world.add_observer(|damage: On<HealthApplyDamage>, mut commands: Commands| {
            commands.entity(damage.entity).despawn();
        });
        world.add_observer(on_damage_stamp_attacker);
        let hull = world.spawn(SpaceshipRootMarker).id();
        let shooter = world.spawn(SpaceshipRootMarker).id();
        let round = world.spawn(ProjectileOwner(shooter)).id();

        hit(&mut world, hull, round);
        world.flush();

        assert!(world.get_entity(hull).is_err(), "the hit took the hull");
    }

    #[test]
    fn a_bullet_hit_records_its_owner_as_the_attacker() {
        // Turret bullet: root and collider are one entity, the owner sits
        // right on the source.
        let (mut world, ship) = threat_world();
        let player = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();
        let bullet = world
            .spawn((ProjectileOwner(player), Allegiance::Player))
            .id();

        hit(&mut world, ship, bullet);

        assert_eq!(recent_attacker(&world, ship), Some(player));
    }

    #[test]
    fn a_warhead_section_resolves_through_its_projectile_root() {
        // Torpedo contact damage: the source is the warhead child section;
        // the owner (and copied allegiance) live on the projectile root.
        let (mut world, ship) = threat_world();
        let player = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();
        let torpedo = world
            .spawn((
                TorpedoProjectileMarker,
                RigidBody::Dynamic,
                ProjectileOwner(player),
                Allegiance::Player,
            ))
            .id();
        let warhead = world.spawn(ChildOf(torpedo)).id();

        hit(&mut world, ship, warhead);

        assert_eq!(recent_attacker(&world, ship), Some(player));
    }

    #[test]
    fn a_hit_on_a_section_propagates_to_the_root_threat() {
        // The production path: the weapon triggers the event on the HIT SECTION and
        // it propagates through ChildOf to the root. The observer must catch
        // it at the root hop.
        let (mut world, ship) = threat_world();
        let section = world.spawn(ChildOf(ship)).id();
        let player = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();
        let bullet = world
            .spawn((ProjectileOwner(player), Allegiance::Player))
            .id();

        hit(&mut world, section, bullet);

        assert_eq!(
            recent_attacker(&world, ship),
            Some(player),
            "a section hit must reach the root's threat memory"
        );
    }

    #[test]
    fn a_self_blast_is_not_a_threat() {
        // Blast damage deliberately reaches the owner (see ProjectileHooks):
        // a ship caught in its own torpedo's blast must not spook itself.
        let (mut world, ship) = threat_world();
        let blast = world.spawn((ProjectileOwner(ship), Allegiance::Enemy)).id();

        hit(&mut world, ship, blast);

        assert_eq!(recent_attacker(&world, ship), None);
        assert!(
            !world
                .entity(ship)
                .get::<AIThreat>()
                .unwrap()
                .recently_damaged(),
            "an own-relation hit must not open the threat window"
        );
    }

    #[test]
    fn a_hostile_ram_blames_the_rammer() {
        // No ProjectileOwner anywhere up the chain: a body-to-body hit. The
        // source's own ship root is the attacker.
        let (mut world, ship) = threat_world();
        let rammer = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();
        let rammer_section = world.spawn(ChildOf(rammer)).id();

        hit(&mut world, ship, rammer_section);

        assert_eq!(recent_attacker(&world, ship), Some(rammer));
    }

    fn answering(world: &World, ship: Entity) -> Option<Entity> {
        world.entity(ship).get::<RetaliationTarget>().unwrap().0
    }

    fn shot(world: &mut World, owner: Entity, side: Allegiance) -> Entity {
        world.spawn((ProjectileOwner(owner), side)).id()
    }

    /// An armed Neutral ship answers the ship that hit it, whatever that
    /// ship's side, and the latest shooter replaces the one before.
    #[test]
    fn an_armed_neutral_answers_the_latest_ship_that_hit_it() {
        let (mut world, ship) = threat_world();
        world.entity_mut(ship).insert(Allegiance::Neutral);
        let player = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();
        let raider = world.spawn((SpaceshipRootMarker, Allegiance::Enemy)).id();

        let bullet = shot(&mut world, player, Allegiance::Player);
        hit_for(&mut world, ship, bullet, NEUTRAL_RETALIATION_THRESHOLD);
        assert_eq!(answering(&world, ship), Some(player));
        assert_eq!(
            recent_attacker(&world, ship),
            Some(player),
            "the hit it answers counts as hostile"
        );

        let round = shot(&mut world, raider, Allegiance::Enemy);
        hit_for(&mut world, ship, round, NEUTRAL_RETALIATION_THRESHOLD);
        assert_eq!(
            answering(&world, ship),
            Some(raider),
            "the latest shooter replaces the one before"
        );
    }

    /// An unarmed Neutral stays out of the fight, and a Player-aligned ship
    /// the player hits stays allied: neither answers.
    #[test]
    fn an_unarmed_neutral_and_an_ally_hit_by_the_player_answer_nobody() {
        let (mut world, hauler) = threat_world();
        world
            .entity_mut(hauler)
            .insert((Allegiance::Neutral, AINonCombatant));
        let ally = world
            .spawn((
                AISpaceshipMarker,
                Allegiance::Player,
                RigidBody::Dynamic,
                Transform::default(),
            ))
            .id();
        let player = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();

        for ship in [hauler, ally] {
            let bullet = shot(&mut world, player, Allegiance::Player);
            hit_for(&mut world, ship, bullet, NEUTRAL_RETALIATION_THRESHOLD);
            assert_eq!(answering(&world, ship), None, "{ship:?} answers nobody");
            assert_eq!(
                recent_attacker(&world, ship),
                None,
                "{ship:?} reads no hostile hit"
            );
        }
    }

    #[derive(Resource, Default)]
    struct Provoked(Vec<(Entity, Entity)>);

    /// A Player-aligned ship the player damages past the threshold has its
    /// provocation tally cross and fires [`ShipProvoked`], naming the
    /// player as the shooter; its `RetaliationTarget` stays `None`, because
    /// only a Neutral answers back.
    #[test]
    fn a_player_aligned_ship_hit_past_the_threshold_tells_its_civilization_but_never_retaliates() {
        let (mut world, ally) = threat_world();
        world.entity_mut(ally).insert(Allegiance::Player);
        let player = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();
        world.init_resource::<Provoked>();
        world.add_observer(|provoked: On<ShipProvoked>, mut record: ResMut<Provoked>| {
            record.0.push((provoked.ship, provoked.shooter));
        });

        let bullet = shot(&mut world, player, Allegiance::Player);
        hit_for(&mut world, ally, bullet, NEUTRAL_RETALIATION_THRESHOLD);
        world.flush();

        assert_eq!(
            world.resource::<Provoked>().0,
            vec![(ally, player)],
            "the civilization is told the player provoked it"
        );
        assert_eq!(
            answering(&world, ally),
            None,
            "an ally never answers the player, provoked or not"
        );
    }

    /// Sustained fire on a Neutral makes it answer: one short PDC burst
    /// crosses the threshold, though no single round in it does.
    #[test]
    fn sustained_fire_on_a_neutral_makes_it_answer() {
        let (mut world, ship) = threat_world();
        world.entity_mut(ship).insert(Allegiance::Neutral);
        let player = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();

        // A quarter second of one PDC at 100 rounds a second.
        let burst = 25;
        for _ in 0..burst {
            let round = shot(&mut world, player, Allegiance::Player);
            hit_for(&mut world, ship, round, PDC_ROUND);
        }
        assert_eq!(answering(&world, ship), Some(player));
        assert_eq!(
            recent_attacker(&world, ship),
            Some(player),
            "and the burst reads as hostile fire"
        );
    }

    /// A single small hit leaves a Neutral calm: it neither answers nor reads
    /// the hit as hostile fire to evade.
    #[test]
    fn a_single_hit_under_the_threshold_leaves_a_neutral_calm() {
        let (mut world, ship) = threat_world();
        world.entity_mut(ship).insert(Allegiance::Neutral);
        let player = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();

        let round = shot(&mut world, player, Allegiance::Player);
        hit_for(&mut world, ship, round, PDC_ROUND);
        assert_eq!(answering(&world, ship), None);
        assert_eq!(recent_attacker(&world, ship), None);
    }

    /// Each attacker's tally drains, so hits spread far apart never add up,
    /// and one attacker's damage never counts toward another's.
    #[test]
    fn a_provocation_tally_drains_and_is_kept_per_attacker() {
        let first = Entity::from_raw_u32(7).unwrap();
        let second = Entity::from_raw_u32(8).unwrap();
        let half = NEUTRAL_RETALIATION_THRESHOLD * 0.5;
        let drained = NEUTRAL_RETALIATION_THRESHOLD / NEUTRAL_PROVOCATION_DRAIN;

        let mut provocation = AIProvocation::default();
        assert!(!provocation.provoke(first, half, 0.0));
        assert!(
            !provocation.provoke(second, half, 0.0),
            "the second attacker starts its own tally"
        );
        assert!(
            !provocation.provoke(first, half, drained),
            "the first half drained away before the second landed"
        );
        assert!(
            provocation.provoke(first, half, drained),
            "two halves together reach the threshold"
        );
    }

    #[derive(Resource, Default)]
    struct Released(Vec<Entity>);

    /// A docked Neutral keeps its dock under a third ship's fire and records
    /// the shooter; the player's hit ends the dock at once.
    #[test]
    fn the_player_hitting_a_docked_neutral_ends_the_dock() {
        let (mut world, hauler) = threat_world();
        world.entity_mut(hauler).insert((
            Allegiance::Neutral,
            DockedShip {
                connection: Entity::PLACEHOLDER,
                helm: Quat::IDENTITY,
                drives: false,
            },
        ));
        world.init_resource::<Released>();
        world.add_observer(
            |request: On<DockingReleaseRequest>, mut released: ResMut<Released>| {
                released.0.push(request.entity);
            },
        );
        let player = world
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();
        let raider = world.spawn((SpaceshipRootMarker, Allegiance::Enemy)).id();

        let round = shot(&mut world, raider, Allegiance::Enemy);
        hit_for(&mut world, hauler, round, NEUTRAL_RETALIATION_THRESHOLD);
        world.flush();
        assert!(
            world.resource::<Released>().0.is_empty(),
            "a third ship's fire leaves the dock"
        );
        assert_eq!(answering(&world, hauler), Some(raider), "and is recorded");

        let bullet = shot(&mut world, player, Allegiance::Player);
        hit_for(&mut world, hauler, bullet, NEUTRAL_RETALIATION_THRESHOLD);
        world.flush();
        assert_eq!(world.resource::<Released>().0, vec![hauler]);
        assert_eq!(answering(&world, hauler), Some(player));
    }

    /// A retaliation lasts while its target is alive, in the fight and inside
    /// the ship's territory.
    #[test]
    fn a_retaliation_is_released_on_target_loss_or_beyond_the_leash() {
        use bevy::ecs::system::RunSystemOnce;

        let mut world = World::new();
        let ship = world
            .spawn((
                AISpaceshipMarker,
                Allegiance::Neutral,
                Transform::default(),
                AILeash {
                    center: Vec3::ZERO,
                    radius: 100.0,
                },
            ))
            .id();
        let shooter = world
            .spawn((SpaceshipRootMarker, Transform::from_xyz(50.0, 0.0, 0.0)))
            .id();
        let answer = |world: &mut World| {
            world
                .entity_mut(ship)
                .insert(RetaliationTarget(Some(shooter)));
            world.run_system_once(release_retaliation_target).unwrap();
            answering(world, ship)
        };

        assert_eq!(answer(&mut world), Some(shooter), "inside the territory");

        world
            .entity_mut(shooter)
            .insert(Transform::from_xyz(150.0, 0.0, 0.0));
        assert_eq!(answer(&mut world), None, "the target left the territory");

        world
            .entity_mut(shooter)
            .insert(Transform::from_xyz(50.0, 0.0, 0.0));
        world
            .entity_mut(ship)
            .insert(Transform::from_xyz(-120.0, 0.0, 0.0));
        assert_eq!(answer(&mut world), None, "the ship left its territory");

        world.entity_mut(ship).insert(Transform::default());
        world.entity_mut(shooter).insert(NeutralizedMarker);
        assert_eq!(answer(&mut world), None, "the target is out of the fight");

        world.entity_mut(shooter).despawn();
        assert_eq!(answer(&mut world), None, "the target is gone");

        let shooter = world
            .spawn((SpaceshipRootMarker, Transform::from_xyz(50.0, 0.0, 0.0)))
            .id();
        world
            .entity_mut(ship)
            .insert((Allegiance::Enemy, RetaliationTarget(Some(shooter))));
        world.run_system_once(release_retaliation_target).unwrap();
        assert_eq!(
            answering(&world, ship),
            None,
            "a scripted side change ends the Neutral answer"
        );
    }

    #[test]
    fn the_memory_decays_and_unattributed_hits_keep_the_shooter() {
        let attacker = Entity::from_raw_u32(7).unwrap();
        let mut threat = AIThreat::default();
        assert!(!threat.recently_damaged(), "spawns with no memory");

        threat.record(Some(attacker));
        assert_eq!(threat.recent_attacker(), Some(attacker));

        // A later hit that could not be attributed keeps the known shooter:
        // the most likely source has not changed.
        threat.record(None);
        assert_eq!(threat.recent_attacker(), Some(attacker));

        threat
            .damage_memory
            .tick(AI_THREAT_DAMAGE_MEMORY_SECS + 0.01);
        assert_eq!(threat.recent_attacker(), None, "the window closed");
    }
}

#[cfg(test)]
mod evade_tests {
    // The evade cycle through the real acquisition -> transition pipeline,
    // with real time (the manual-duration harness the rotation tests use).
    use core::time::Duration;

    use bevy::{ecs::system::RunSystemOnce, time::TimeUpdateStrategy};

    use super::*;

    /// What the rigs' hulls can do. Spawned explicitly, because the evade
    /// cycle is planned from it: a hull the authority pass has never weighed
    /// has nothing to jink with and is not allowed to try.
    const RIG: FlightAuthority = FlightAuthority {
        linear_acceleration: 20.0,
        turn_rate: 0.5,
        tracking_lag: 0.5,
    };

    fn evade_app() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            1.0 / 60.0,
        )));
        app.add_observer(on_damage_track_threat);
        // Acquisition reads the collider tree for line of sight; this rig
        // spawns no colliders, so an empty one is the right answer.
        app.init_resource::<avian3d::collider_tree::ColliderTrees>();
        // The sensor pass reads the shipped lock settings.
        app.init_resource::<TargetingSettings>();
        app.add_systems(
            Update,
            (
                crate::sections::signature::publish_ship_signatures,
                update_sensor_contacts,
                update_ai_target,
                update_behavior_state,
            )
                .chain(),
        );

        // Inside engage range, NOT aiming at the ship (default forward -Z,
        // the ship is at -X of the player): only the damage signal fires.
        let player = app
            .world_mut()
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                RigidBody::Dynamic,
                Transform::from_translation(Vec3::new(300.0, 0.0, 0.0)),
            ))
            .id();
        let ship = app
            .world_mut()
            .spawn((
                AISpaceshipMarker,
                RigidBody::Dynamic,
                Transform::default(),
                RIG,
            ))
            .id();
        (app, ship, player)
    }

    fn state_of(app: &App, ship: Entity) -> AIBehaviorState {
        *app.world().get::<AIBehaviorState>(ship).unwrap()
    }

    #[test]
    fn a_hit_breaks_engage_into_evade_and_the_cycle_decays_back() {
        let (mut app, ship, player) = evade_app();

        // Settle into Engage on the acquired hostile.
        app.update();
        app.update();
        assert_eq!(state_of(&app, ship), AIBehaviorState::Engage);

        // A hostile bullet lands.
        let bullet = app
            .world_mut()
            .spawn((ProjectileOwner(player), Allegiance::Player))
            .id();
        app.world_mut().trigger(HealthApplyDamage {
            entity: ship,
            source: Some(bullet),
            amount: 10.0,
        });

        app.update();
        assert_eq!(
            state_of(&app, ship),
            AIBehaviorState::Evade,
            "getting shot breaks Engage into Evade"
        );

        // Mid-cycle the state holds...
        for _ in 0..60 {
            app.update();
        }
        assert_eq!(state_of(&app, ship), AIBehaviorState::Evade);

        // ...and once every leg is over the cycle decays back to Engage. This
        // rig has no physics, so the hull never achieves a leg and every one
        // of them runs to its liveness deadline - which is the case the
        // deadline exists for. The damage memory is shorter than the cycle
        // and the player is not aiming, so nothing re-triggers.
        let cycle = ai_evade_leg(0.0, RIG).deadline * AI_EVADE_LEGS as f32;
        for _ in 0..((cycle * 60.0) as usize + 30) {
            app.update();
        }
        assert_eq!(
            state_of(&app, ship),
            AIBehaviorState::Engage,
            "a cycle whose legs are all out of time decays back to Engage"
        );
    }

    #[test]
    fn a_hostile_holding_its_nose_on_me_triggers_evade_without_a_hit() {
        // The second cheap signal: inside aim range with the hostile's hull
        // forward on my anchor. Driven through the real systems with a
        // zero-delta Time - entry does not need elapsed time.
        let mut world = crate::input::ai::ai_test_world();
        world.init_resource::<Time>();
        let ship = world
            .spawn((
                AISpaceshipMarker,
                RigidBody::Dynamic,
                Transform::default(),
                RIG,
            ))
            .id();
        world.spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            RigidBody::Dynamic,
            // Well inside the aim range, expressed against the constant: the
            // range moves whenever turret reach does.
            Transform::from_translation(Vec3::new(AI_THREAT_AIM_RANGE * 0.5, 0.0, 0.0))
                .looking_at(Vec3::ZERO, Vec3::Y),
        ));

        crate::input::ai::sense_and_pick(&mut world);
        world.run_system_once(update_behavior_state).unwrap();

        assert_eq!(
            *world.entity(ship).get::<AIBehaviorState>().unwrap(),
            AIBehaviorState::Evade,
            "a hostile's guns on me inside aim range is a threat"
        );
    }

    #[test]
    fn a_hull_with_nothing_left_to_jink_with_fights_on_instead() {
        // The item's other half: a jink leg is a displacement, so a hull with
        // no drive cannot fly one. It used to enter Evade anyway and sit
        // there for the whole cycle wallowing; now it stays in Engage, and a
        // ship that loses its drives mid-cycle is taken back out.
        let (mut app, ship, player) = evade_app();
        app.world_mut().entity_mut(ship).remove::<FlightAuthority>();
        app.update();
        app.update();
        assert_eq!(state_of(&app, ship), AIBehaviorState::Engage);

        let bullet = app
            .world_mut()
            .spawn((ProjectileOwner(player), Allegiance::Player))
            .id();
        app.world_mut().trigger(HealthApplyDamage {
            entity: ship,
            source: Some(bullet),
            amount: 10.0,
        });
        app.update();
        assert_eq!(
            state_of(&app, ship),
            AIBehaviorState::Engage,
            "a hull with no drive has no leg to fly, so being shot cannot put it in Evade"
        );

        // Give it its drive back and the same threat evades at once.
        app.world_mut().entity_mut(ship).insert(RIG);
        app.world_mut().trigger(HealthApplyDamage {
            entity: ship,
            source: Some(bullet),
            amount: 10.0,
        });
        app.update();
        assert_eq!(
            state_of(&app, ship),
            AIBehaviorState::Evade,
            "and the gate is the authority, not the threat"
        );

        // Losing it again mid-cycle ends the cycle rather than parking there.
        app.world_mut().entity_mut(ship).remove::<FlightAuthority>();
        app.update();
        assert_eq!(
            state_of(&app, ship),
            AIBehaviorState::Engage,
            "a hull that loses its drive mid-jink comes out of Evade"
        );
    }

    #[test]
    fn beyond_aim_range_a_pointed_nose_is_not_a_threat() {
        // Same geometry outside AI_THREAT_AIM_RANGE (still inside engage
        // range): the nose cannot hurt me yet, so the ship keeps engaging.
        let mut world = crate::input::ai::ai_test_world();
        world.init_resource::<Time>();
        let ship = world
            .spawn((
                AISpaceshipMarker,
                RigidBody::Dynamic,
                Transform::default(),
                RIG,
            ))
            .id();
        world.spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            RigidBody::Dynamic,
            Transform::from_translation(Vec3::new(AI_THREAT_AIM_RANGE + 100.0, 0.0, 0.0))
                .looking_at(Vec3::ZERO, Vec3::Y),
        ));

        crate::input::ai::sense_and_pick(&mut world);
        world.run_system_once(update_behavior_state).unwrap();

        assert_eq!(
            *world.entity(ship).get::<AIBehaviorState>().unwrap(),
            AIBehaviorState::Engage
        );
    }

    #[test]
    fn an_evading_ship_flies_the_jink_not_the_pursuit_vector() {
        // Target dead ahead at -Z, far outside the standoff band: Engage
        // would fly straight at it. Evade must not - the jink leg points
        // well off the line of sight, and the hull's own attitude has
        // nothing to do with it now that the computer flies the leg.
        let mut world = crate::input::ai::ai_test_world();
        let target = world
            .spawn((
                SpaceshipRootMarker,
                PlayerSpaceshipMarker,
                RigidBody::Dynamic,
                Transform::from_translation(Vec3::new(0.0, 0.0, -1000.0)),
            ))
            .id();
        let ship = world
            .spawn((
                AISpaceshipMarker,
                RigidBody::Dynamic,
                AIBehaviorState::Evade,
                AITarget(Some(target)),
                Transform::default(),
                LinearVelocity(Vec3::ZERO),
                RIG,
            ))
            .id();
        // An engine and a flight computer: the driver hands a maneuver only
        // to a hull that can fly one.
        world.spawn((
            ChildOf(ship),
            ThrusterSectionMarker,
            ThrusterSectionInput(0.0),
        ));
        world.spawn((
            ChildOf(ship),
            ControllerSectionMarker,
            ControllerSectionRotationInput::default(),
            PDController {
                frequency: 4.0,
                damping_ratio: 4.0,
                max_angular_acceleration: 10.0,
                sustained_angular_speed: f32::INFINITY,
            },
        ));

        world.run_system_once(update_combat_flight).unwrap();

        let Some(AutopilotAction::MatchVelocity { velocity, .. }) =
            world.entity(ship).get::<Autopilot>().map(|ap| ap.action)
        else {
            panic!("an evading ship must hand the computer a velocity to hold");
        };
        let jink = ai_evade_direction(Vec3::new(0.0, 0.0, -1000.0), 0);
        assert_eq!(
            velocity,
            jink * ai_evade_leg(0.0, RIG).speed,
            "the leg is flown, not the pursuit vector"
        );
        assert!(
            velocity.normalize().dot(Vec3::NEG_Z) < 0.5,
            "and it points well off the line of sight, got {velocity:?}"
        );
    }
}

#[cfg(test)]
mod contact_retaliation_tests {
    // A collision against a Neutral AI hull, end to end: avian solves the
    // contact, the integrity core prices it, and the threat observer decides
    // whether the Neutral answers the ship that touched it.
    use nova_events::prelude::MetersPerSecond;
    use nova_gameplay::test_support::{settle, unfinished_integrity_physics_app};

    use super::*;

    /// A Neutral station-sized hull at the origin and a player hull a tenth
    /// of a unit off its +Z face. Returns the app, the station root, its hull
    /// collider and the player root.
    fn contact_app() -> (App, Entity, Entity, Entity) {
        let mut app = unfinished_integrity_physics_app();
        app.finish();
        app.add_observer(on_damage_track_threat);
        let station = app
            .world_mut()
            .spawn((
                AISpaceshipMarker,
                Allegiance::Neutral,
                RigidBody::Dynamic,
                Transform::default(),
            ))
            .id();
        let hull = app
            .world_mut()
            .spawn((
                ChildOf(station),
                Collider::cuboid(8.0, 8.0, 8.0),
                ColliderDensity(1.0),
                Health::new(130.0),
            ))
            .id();
        let player = app
            .world_mut()
            .spawn((
                PlayerSpaceshipMarker,
                RigidBody::Dynamic,
                Transform::from_xyz(0.0, 0.0, 4.0 + 1.0 + 0.1),
            ))
            .id();
        app.world_mut().spawn((
            ChildOf(player),
            Collider::cuboid(2.0, 2.0, 4.0),
            ColliderDensity(1.0),
            Health::new(60.0),
        ));
        settle(&mut app);
        (app, station, hull, player)
    }

    /// Fly the player at `velocity` (engine units per second) for two
    /// seconds of fixed steps, long enough to touch and part.
    fn fly(app: &mut App, player: Entity, velocity: Vec3) {
        app.world_mut().get_mut::<LinearVelocity>(player).unwrap().0 = velocity;
        for _ in 0..120 {
            app.update();
        }
    }

    fn lost(app: &App, hull: Entity) -> f32 {
        let health = app.world().get::<Health>(hull).unwrap();
        health.max - health.current
    }

    fn answering(app: &App, station: Entity) -> Option<Entity> {
        app.world().get::<RetaliationTarget>(station).unwrap().0
    }

    /// A glancing scrape, sliding along the face at 30 m/s and closing on it
    /// at 8 m/s, costs the Neutral nothing, so it does not answer.
    #[test]
    fn a_low_speed_scrape_costs_a_neutral_nothing_and_it_does_not_answer() {
        let (mut app, station, hull, player) = contact_app();
        fly(
            &mut app,
            player,
            Vec3::new(
                MetersPerSecond(30.0).to_engine(),
                0.0,
                -MetersPerSecond(8.0).to_engine(),
            ),
        );
        assert_eq!(lost(&app, hull), 0.0, "the scrape cost hit points");
        assert_eq!(answering(&app, station), None);
    }

    /// A hard ram, 50 m/s straight into the face, damages the Neutral, and
    /// the damage provokes it like fire does.
    #[test]
    fn a_hard_ram_damages_a_neutral_and_it_answers_the_rammer() {
        let (mut app, station, hull, player) = contact_app();
        fly(
            &mut app,
            player,
            Vec3::new(0.0, 0.0, -MetersPerSecond(50.0).to_engine()),
        );
        assert!(lost(&app, hull) > 0.0, "a hard ram cost nothing");
        assert_eq!(
            answering(&app, station),
            Some(player),
            "ram damage counts toward the threshold like fire"
        );
    }
}
