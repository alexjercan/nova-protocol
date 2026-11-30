//! Freeze/thaw of an AI ship's behavior-state progress, for a streamed
//! sector that despawns a live ship and later rebuilds it, and for a save.
//!
//! A fresh spawn wires an AI controller from the ship's authored config the
//! same way it always has; [`thaw_ai`] is applied AFTER that wiring, in the
//! SAME command batch, so its inserts override the fresh ones.
//!
//! A record names every other ship by its [`EntityId`]: no `Entity` survives
//! the despawn a freeze follows its capture with. A thawed ship carries the
//! ids it names until [`resolve_thawed_ship_refs`] finds the live ship roots
//! with them. A Load resolves them on the frame its window is back, before
//! its clocks run; a sector thaw resolves them at the end of its frame, and
//! an id no live ship root holds then names nothing, as a ship that froze
//! away names nothing in a live fight.

use std::collections::HashMap;

use bevy::prelude::*;
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::{ClockFreeze, FreezeOwner, RetaliationTarget, SpaceshipRootMarker};

use super::{
    acquisition::AIPointDefenseRange,
    behavior::{AIBehaviorState, AIEngageRange, AILeash, AIPatrolRoute},
    follow::FollowFeed,
    threat::{
        ship_id, AIEvade, AIProvocation, AIThreat, FrozenLastAttacker, FrozenProvocationTally,
        LastAttacker, ThawedLastAttacker,
    },
    AIEngageGrace, AISpaceshipMarker,
};
// The rest of what `release_ai_control` takes off.
use super::{
    acquisition::{AIPointDefenseTarget, AIPrey, AITarget},
    behavior::AIOrbitDirective,
    follow::AIFollow,
    maneuver::AIStandoffClearance,
    mission::AIOrderInterruption,
    passive::AIWaypointSlack,
    AINonCombatant,
};
use crate::{
    flight::prelude::{FlightArrivalStandoff, FlightAvoidMargin},
    input::targeting::prelude::{SensorContacts, SensorRange},
};

/// An AI-controlled ship's behavior-state progress when its body froze: not
/// the config it was built from, which the fresh spawn already reapplies.
///
/// [`AITarget`](super::AITarget) and [`AIPointDefenseTarget`](super::AIPointDefenseTarget)
/// are absent: they name live bodies of the window. A ship that streams out
/// leaves its fight behind, and picks again from sensor contacts when it
/// streams back. A world save keeps the picks of every live ship in its own
/// record (`nova_world_base`'s `SavedShipCombat`), which its Load puts back.
///
/// A follower keeps what it saw of its leader ([`FollowFeed`]): the lagged
/// leader speed, how long the leader has held its motion, and whether it
/// undocked under the leader's lock. A thaw that dropped it would seed the
/// speed from the follower's own, restart the trim settle and hold still
/// for a dock the follower already left.
///
/// The engage range and the point-defence range come back as the ship had
/// them, a script's retune or clear included: the fresh spawn wires the
/// authored ones, and a thaw that kept those would undo the script.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenAI {
    behavior: AIBehaviorState,
    patrol: Option<AIPatrolRoute>,
    engage_grace: Option<AIEngageGrace>,
    threat: AIThreat,
    evade: AIEvade,
    leash: Option<AILeash>,
    follow_feed: Option<FollowFeed>,
    /// [`AIEngageRange`], engine units; `None` on a ship with none.
    engage_range: Option<f32>,
    /// [`AIPointDefenseRange`], engine units; `None` on a ship with none.
    pd_range: Option<f32>,
    refs: FrozenAIRefs,
}

/// The ships a frozen AI record names, by id.
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub(crate) struct FrozenAIRefs {
    /// The ship behind the remembered damage ([`AIThreat`]'s attacker).
    threat_attacker: Option<EntityId>,
    /// Every attacker's undrained tally ([`AIProvocation`]).
    provocation: Vec<FrozenProvocationTally>,
    /// The ship a Neutral answers ([`RetaliationTarget`]).
    retaliation: Option<EntityId>,
}

impl FrozenAIRefs {
    fn is_empty(&self) -> bool {
        self.threat_attacker.is_none() && self.provocation.is_empty() && self.retaliation.is_none()
    }
}

/// A thawed AI ship's [`FrozenAIRefs`] whose ships are not named by a live
/// entity yet.
#[derive(Component, Debug, Clone)]
pub(crate) struct ThawedAIRefs(FrozenAIRefs);

/// Capture `ship`'s AI runtime state, or `None` when it carries no
/// [`AISpaceshipMarker`] (not an AI-flown ship).
///
/// The captured [`AIThreat`]'s attacker, its [`AIProvocation`] tallies and
/// its [`RetaliationTarget`] are kept by their ships' ids; one whose ship is
/// gone or has no id is dropped, as it names no live ship. A ship whose thaw
/// has not resolved its refs yet keeps those.
///
/// # Panics
///
/// When the ship carries provocation tallies in a world with no
/// `Time<Virtual>`: the tallies read that clock.
pub fn freeze_ai(world: &World, ship: Entity) -> Option<FrozenAI> {
    world.get::<AISpaceshipMarker>(ship)?;

    let mut threat = world
        .get::<AIThreat>(ship)
        .expect("freeze_ai: AISpaceshipMarker without its required AIThreat")
        .clone();
    let refs = match world.get::<ThawedAIRefs>(ship) {
        Some(ThawedAIRefs(pending)) => pending.clone(),
        None => FrozenAIRefs {
            threat_attacker: threat
                .attacker
                .and_then(|attacker| ship_id(world, attacker)),
            provocation: world
                .get::<AIProvocation>(ship)
                .filter(|provocation| !provocation.is_empty())
                .map(|provocation| {
                    let now = world
                        .get_resource::<Time<Virtual>>()
                        .expect("a provoked ship lives in a world with a virtual clock")
                        .elapsed_secs();
                    provocation.freeze(world, now)
                })
                .unwrap_or_default(),
            retaliation: world
                .get::<RetaliationTarget>(ship)
                .and_then(|target| target.0)
                .and_then(|target| ship_id(world, target)),
        },
    };
    threat.attacker = None;

    Some(FrozenAI {
        behavior: *world
            .get::<AIBehaviorState>(ship)
            .expect("freeze_ai: AISpaceshipMarker without its required AIBehaviorState"),
        patrol: world.get::<AIPatrolRoute>(ship).cloned(),
        engage_grace: world.get::<AIEngageGrace>(ship).cloned(),
        threat,
        evade: world
            .get::<AIEvade>(ship)
            .expect("freeze_ai: AISpaceshipMarker without its required AIEvade")
            .clone(),
        leash: world.get::<AILeash>(ship).cloned(),
        follow_feed: world.get::<FollowFeed>(ship).copied(),
        engage_range: world.get::<AIEngageRange>(ship).map(|range| range.0),
        pd_range: world.get::<AIPointDefenseRange>(ship).map(|range| range.0),
        refs,
    })
}

/// Apply `frozen` onto `ship`, a ship root spawned in the SAME command batch
/// its own spawner built it in, AFTER that spawner's own AI wiring: the
/// inserts here win. The ships the record names come back with
/// [`resolve_thawed_ship_refs`].
pub fn thaw_ai(ship: &mut EntityCommands, frozen: FrozenAI) {
    ship.insert(frozen.behavior);
    ship.insert(frozen.threat);
    ship.insert(frozen.evade);
    if let Some(patrol) = frozen.patrol {
        ship.insert(patrol);
    }
    if let Some(grace) = frozen.engage_grace {
        ship.insert(grace);
    }
    if let Some(leash) = frozen.leash {
        ship.insert(leash);
    }
    if let Some(feed) = frozen.follow_feed {
        ship.insert(feed);
    }
    match frozen.engage_range {
        Some(range) => ship.insert(AIEngageRange(range)),
        None => ship.remove::<AIEngageRange>(),
    };
    match frozen.pd_range {
        Some(range) => ship.insert(AIPointDefenseRange(range)),
        None => ship.remove::<AIPointDefenseRange>(),
    };
    if !frozen.refs.is_empty() {
        ship.insert(ThawedAIRefs(frozen.refs));
    }
}

/// Take the AI off `root`: its marker, everything the marker requires but
/// the side, every directive the spawn wires, and the state the AI systems
/// keep on it. A Switch runs it on the root the player takes control of,
/// before the player marker goes on, so no AI system reads that root again
/// and the player's targeting state replaces the AI's sensing.
pub fn release_ai_control(world: &mut World, root: Entity) {
    let Ok(mut entity) = world.get_entity_mut(root) else {
        return;
    };
    entity.remove::<(
        AISpaceshipMarker,
        RetaliationTarget,
        AIBehaviorState,
        AITarget,
        AIPointDefenseTarget,
        AIThreat,
        AIProvocation,
        AIEvade,
        SensorRange,
        SensorContacts,
    )>();
    entity.remove::<(
        AINonCombatant,
        AIPatrolRoute,
        AIOrbitDirective,
        AILeash,
        AIOrderInterruption,
        AIEngageGrace,
        AIEngageRange,
        AIStandoffClearance,
        AIPointDefenseRange,
        AIWaypointSlack,
        AIPrey,
        AIFollow,
        FollowFeed,
        ThawedAIRefs,
    )>();
    entity.remove::<(FlightAvoidMargin, FlightArrivalStandoff)>();
}

/// Name the ships every thawed ship root's record names by id: its
/// [`LastAttacker`], and an AI ship's [`AIThreat`] attacker, its
/// [`AIProvocation`] tallies and its [`RetaliationTarget`], each on the live
/// ship root with that id, with the ages the record kept on the virtual
/// clock.
///
/// With `settle` false, a ref whose ship is not live yet waits for a later
/// call; with `settle` true, it is dropped, as it names no ship in the
/// window. A Load calls it settled on the frame its window and transients
/// are back.
pub fn resolve_thawed_ship_refs(world: &mut World, settle: bool) {
    let mut ids: HashMap<String, Option<Entity>> = HashMap::new();
    for (entity, id) in world
        .query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>()
        .iter(world)
    {
        // Two live roots with one id name neither.
        ids.entry(id.0.clone())
            .and_modify(|seen| *seen = None)
            .or_insert(Some(entity));
    }
    let live = |id: &EntityId| ids.get(&id.0).copied().flatten();
    let virtual_time = world
        .get_resource::<Time<Virtual>>()
        .map_or(0.0, Time::elapsed_secs_f64);

    let attacked: Vec<(Entity, FrozenLastAttacker)> = world
        .query::<(Entity, &ThawedLastAttacker)>()
        .iter(world)
        .map(|(entity, pending)| (entity, pending.0.clone()))
        .collect();
    for (ship, pending) in attacked {
        match live(&pending.attacker) {
            Some(attacker) => {
                world
                    .entity_mut(ship)
                    .remove::<ThawedLastAttacker>()
                    .insert(LastAttacker {
                        attacker,
                        at: virtual_time - pending.seconds_ago,
                    });
            }
            None if settle => {
                world.entity_mut(ship).remove::<ThawedLastAttacker>();
            }
            None => {}
        }
    }

    let thawed: Vec<(Entity, FrozenAIRefs)> = world
        .query::<(Entity, &ThawedAIRefs)>()
        .iter(world)
        .map(|(entity, pending)| (entity, pending.0.clone()))
        .collect();
    for (ship, mut pending) in thawed {
        let mut root = world.entity_mut(ship);
        if let Some(attacker) = pending.threat_attacker.as_ref().and_then(live) {
            if let Some(mut threat) = root.get_mut::<AIThreat>() {
                threat.attacker = Some(attacker);
            }
            pending.threat_attacker = None;
        }
        let mut waiting = Vec::new();
        for tally in std::mem::take(&mut pending.provocation) {
            match (live(&tally.attacker), root.get_mut::<AIProvocation>()) {
                (Some(attacker), Some(mut provocation)) => {
                    provocation.thaw(attacker, &tally, virtual_time as f32);
                }
                _ => waiting.push(tally),
            }
        }
        pending.provocation = waiting;
        if let Some(target) = pending.retaliation.as_ref().and_then(live) {
            root.insert(RetaliationTarget(Some(target)));
            pending.retaliation = None;
        }
        if settle || pending.is_empty() {
            root.remove::<ThawedAIRefs>();
        } else {
            root.insert(ThawedAIRefs(pending));
        }
    }
}

/// Resolve the refs of every ship root thawed this frame
/// ([`resolve_thawed_ship_refs`]); settled unless a Load holds the clocks,
/// since its window may not be live yet and the Load settles them itself.
pub(super) fn resolve_thawed_ship_refs_system(world: &mut World) {
    let loading = world
        .get_resource::<ClockFreeze>()
        .is_some_and(|freeze| freeze.is_held_by(FreezeOwner::WorldResume));
    resolve_thawed_ship_refs(world, !loading);
}

/// Whether any thawed ship root still waits for a ship its record names.
pub(super) fn any_thawed_ship_refs(
    attacked: Query<(), With<ThawedLastAttacker>>,
    refs: Query<(), With<ThawedAIRefs>>,
) -> bool {
    !attacked.is_empty() || !refs.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frozen AI ship's remembered attacker and its undrained grudge come
    /// back on the same live ship after its thaw: the next 10 hit points from
    /// that ship cross the retaliation threshold as they would have before.
    #[test]
    fn a_thawed_ai_ship_keeps_its_attacker_and_grudge() {
        let mut world = crate::input::ai::ai_test_world();
        world.init_resource::<Time<Virtual>>();
        let shooter = world
            .spawn((SpaceshipRootMarker, EntityId("shooter".to_string())))
            .id();
        let ship = world
            .spawn((AISpaceshipMarker, EntityId("hull".to_string())))
            .id();
        let now = world.resource::<Time<Virtual>>().elapsed_secs();
        world
            .get_mut::<AIThreat>(ship)
            .unwrap()
            .record(Some(shooter));
        assert!(!world
            .get_mut::<AIProvocation>(ship)
            .unwrap()
            .provoke(shooter, 20.0, now));

        let frozen = freeze_ai(&world, ship).expect("an AI ship freezes");
        world.entity_mut(ship).despawn();
        let ship = world
            .spawn((AISpaceshipMarker, EntityId("hull".to_string())))
            .id();
        thaw_ai(&mut world.commands().entity(ship), frozen);
        world.flush();
        resolve_thawed_ship_refs(&mut world, true);

        assert_eq!(
            world.get::<AIThreat>(ship).unwrap().recent_attacker(),
            Some(shooter),
            "the thawed ship remembers who hit it"
        );
        assert!(
            world
                .get_mut::<AIProvocation>(ship)
                .unwrap()
                .provoke(shooter, 10.0, now),
            "the 20 undrained hit points are still owed"
        );
        assert!(world.get::<ThawedAIRefs>(ship).is_none());
    }
}
