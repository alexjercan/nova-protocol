//! What every live ship was fighting when the world saved: an AI ship's
//! picks and its combat stance, and each turret's defence pick and target
//! track.
//!
//! Each of these holds an `Entity` and has memory: an AI ship keeps its pick
//! against a slightly nearer rival, a turret keeps the torpedo it swung onto
//! until another is twice as close, and a track keeps the filtered course it
//! leads. A Load that left them to the next pick would choose again with no
//! history, and the fight would go on differently from the one saved. The
//! record names each body by its durable key ([`SavedTargetRef`]), and the
//! Load resolves them on the frame the window and its transients are back.
//!
//! A pick of a body that is gone at the save is saved as no pick: every
//! reader treats a dead pick as none on its next look.

use std::collections::HashMap;

use bevy::prelude::*;
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::{SavedTargetRef, SpaceshipRootMarker, TurretSectionMarker};
use nova_ship::prelude::{
    AIPointDefenseTarget, AISpaceshipMarker, AITarget, CombatLock, PointDefenseBlock,
    TurretDefenseTarget, TurretSectionTargetTrack, WeaponsHot, WeaponsRaised,
};
use nova_world::prelude::SectorSnapshotError;
use serde::{Deserialize, Serialize};

use super::{
    controls::{live_section, resolve_target, saved_target, Faults, LiveRef},
    transients::{live_by_id, Resolve},
};

/// One live ship's fight, by the ship's id.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedShipCombat {
    /// The ship's id.
    pub ship: EntityId,
    /// An AI ship's picks and stance; `None` on a ship no AI flies.
    pub ai: Option<SavedAICombat>,
    /// Each turret section's aim, by section id.
    pub turrets: Vec<SavedTurretAim>,
}

/// An AI ship's picks and combat stance.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedAICombat {
    /// The primary target ([`AITarget`]).
    pub target: Option<SavedTargetRef>,
    /// The torpedo the guns defend against ([`AIPointDefenseTarget`]).
    pub defense: Option<SavedTargetRef>,
    /// The mirrored combat lock ([`CombatLock`]).
    pub lock: Option<SavedTargetRef>,
    /// The raised stance ([`WeaponsRaised`]).
    pub raised: bool,
    /// The weapons safety ([`WeaponsHot`]).
    pub hot: bool,
}

/// One turret section's aim.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SavedTurretAim {
    /// The section's id within its ship.
    pub section: EntityId,
    /// Whether the mount holds a defence pick at all
    /// ([`TurretDefenseTarget`]): a mount with none falls back to the ship's
    /// target.
    pub defends: bool,
    /// The torpedo the mount defends against.
    pub defense: Option<SavedTargetRef>,
    /// The body the track follows.
    pub tracking: Option<SavedTargetRef>,
    /// The track's filtered velocity, engine units per second.
    pub velocity: Option<Vec3>,
    /// The track's filtered acceleration, engine units per second squared.
    pub acceleration: Vec3,
}

/// The fight of every live ship root with an id that an AI flies or that
/// carries a turret, in id order.
///
/// # Errors
///
/// [`saved_target`]'s, for a pick that a Load could not find again.
pub(crate) fn freeze_combat(
    world: &mut World,
    transients: &HashMap<Entity, usize>,
) -> Result<Vec<SavedShipCombat>, SectorSnapshotError> {
    let ships: Vec<(Entity, EntityId)> = world
        .query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>()
        .iter(world)
        .map(|(entity, id)| (entity, id.clone()))
        .collect();
    let world = &*world;
    // A pick of a body that is gone is no pick.
    let pick = |what: &str, entity: Option<Entity>| match entity {
        Some(entity) if world.get_entity(entity).is_ok() => {
            saved_target(world, transients, what, entity).map(Some)
        }
        _ => Ok(None),
    };
    let mut saved = Vec::new();
    for (ship, id) in ships {
        let root = world.entity(ship);
        let ai = if root.contains::<AISpaceshipMarker>() {
            Some(SavedAICombat {
                target: pick("an AI target", root.get::<AITarget>().and_then(|t| t.0))?,
                defense: pick(
                    "an AI defence target",
                    root.get::<AIPointDefenseTarget>().and_then(|t| t.0),
                )?,
                lock: pick(
                    "an AI combat lock",
                    root.get::<CombatLock>().and_then(|l| l.0),
                )?,
                raised: root.get::<WeaponsRaised>().is_some_and(|raised| raised.0),
                hot: root.get::<WeaponsHot>().is_some_and(|hot| hot.0),
            })
        } else {
            None
        };
        let mut turrets = Vec::new();
        for &child in root.get::<Children>().into_iter().flatten() {
            let section = world.entity(child);
            if !section.contains::<TurretSectionMarker>() {
                continue;
            }
            let (Some(section_id), Some(track)) = (
                section.get::<EntityId>(),
                section.get::<TurretSectionTargetTrack>(),
            ) else {
                continue;
            };
            let defense = section.get::<TurretDefenseTarget>();
            turrets.push(SavedTurretAim {
                section: section_id.clone(),
                defends: defense.is_some(),
                defense: pick("a turret defence target", defense.and_then(|d| d.0))?,
                tracking: pick("a turret track", track.tracking())?,
                velocity: track.velocity(),
                acceleration: track.acceleration(),
            });
        }
        if ai.is_some() || !turrets.is_empty() {
            saved.push(SavedShipCombat {
                ship: id,
                ai,
                turrets,
            });
        }
    }
    saved.sort_by(|a, b| a.ship.0.cmp(&b.ship.0));
    Ok(saved)
}

/// One resolved turret aim.
struct ResolvedTurret {
    section: Entity,
    defends: bool,
    defense: Option<LiveRef>,
    tracking: Option<LiveRef>,
    velocity: Option<Vec3>,
    acceleration: Vec3,
}

/// One ship's resolved fight.
pub(crate) struct ResolvedCombat {
    ship: Entity,
    ai: Option<ResolvedAI>,
    turrets: Vec<ResolvedTurret>,
}

struct ResolvedAI {
    target: Option<LiveRef>,
    defense: Option<LiveRef>,
    lock: Option<LiveRef>,
    raised: bool,
    hot: bool,
}

/// Resolve the saved fights of a Load against the live window.
///
/// # Errors
///
/// [`Resolve::Wait`] while a ship, section or picked body is not in the
/// window yet; [`Resolve::Refuse`] for an ambiguous key or a turret section
/// the ship does not hold.
pub(crate) fn resolve_combat(
    world: &mut World,
    combat: &[SavedShipCombat],
) -> Result<Vec<ResolvedCombat>, Resolve> {
    let mut faults = Faults::default();
    let mut resolved = Vec::new();
    for saved in combat {
        let Some(ship) = faults.by_id(
            "a fighting ship",
            &saved.ship,
            live_by_id::<With<SpaceshipRootMarker>>(world, &saved.ship),
        ) else {
            continue;
        };
        let pick = |world: &mut World,
                    faults: &mut Faults,
                    what: &str,
                    target: &Option<SavedTargetRef>| {
            target
                .as_ref()
                .and_then(|target| resolve_target(world, faults, what, target))
        };
        let ai = saved.ai.as_ref().map(|ai| ResolvedAI {
            target: pick(world, &mut faults, "an AI target", &ai.target),
            defense: pick(world, &mut faults, "an AI defence target", &ai.defense),
            lock: pick(world, &mut faults, "an AI combat lock", &ai.lock),
            raised: ai.raised,
            hot: ai.hot,
        });
        let mut turrets = Vec::new();
        for aim in &saved.turrets {
            let defense = pick(world, &mut faults, "a turret defence target", &aim.defense);
            let tracking = pick(world, &mut faults, "a turret track", &aim.tracking);
            match live_section(world, ship, &aim.section) {
                Ok(section) => turrets.push(ResolvedTurret {
                    section,
                    defends: aim.defends,
                    defense,
                    tracking,
                    velocity: aim.velocity,
                    acceleration: aim.acceleration,
                }),
                Err(reason) => faults.refuse(format!("ship '{}': {reason}", saved.ship.0)),
            }
        }
        resolved.push(ResolvedCombat { ship, ai, turrets });
    }
    faults.into_result().map(|()| resolved)
}

/// Put the resolved fights back, with `spawned` the transients this frame
/// spawned in save order.
pub(crate) fn apply_combat(world: &mut World, combat: Vec<ResolvedCombat>, spawned: &[Entity]) {
    let live = |live: Option<LiveRef>| live.map(|live| live.entity(spawned));
    for ResolvedCombat { ship, ai, turrets } in combat {
        if let Some(ai) = ai {
            world.entity_mut(ship).insert((
                AITarget(live(ai.target)),
                AIPointDefenseTarget(live(ai.defense)),
                CombatLock(live(ai.lock)),
                WeaponsRaised(ai.raised),
                WeaponsHot(ai.hot),
            ));
        }
        for turret in turrets {
            let mut section = world.entity_mut(turret.section);
            section.insert(TurretSectionTargetTrack::restored(
                live(turret.tracking),
                turret.velocity,
                turret.acceleration,
            ));
            if turret.defends {
                section.insert(TurretDefenseTarget(live(turret.defense)));
                world
                    .entity_mut(ship)
                    .insert_if_new(PointDefenseBlock::default());
            }
        }
    }
}
