//! The combat transients a save keeps: what is in flight when the world is
//! saved, and how a Load brings it back.
//!
//! A save freezes every live top-level [`TempEntity`] body by its kind. A
//! body in a multi-frame process makes the save wait, and a body this module
//! has no record for fails the save, so no transient is dropped without a
//! decision. Known visual effects, including sparks with kinematic bodies,
//! are not saved.
//!
//! A Load keeps the records in [`ResumedTransients`] and holds the clocks
//! ([`FreezeOwner::WorldResume`]) until every desired sector is live and every
//! saved reference resolves, the player's saved controls
//! ([`super::controls`]) and the fleet's saved orders
//! ([`super::fleet_orders`]) with them. It then spawns them all on one
//! frame, restores the controls and the orders, names the ship each thawed
//! ship record names by id (its last attacker, an AI's threat, grudges and
//! retaliation: `resolve_thawed_ship_refs`) and releases the clocks. A Load
//! that cannot get there within [`WORLD_RESUME_SECONDS_MAX`] real seconds is
//! refused ([`WorldResumeRefused`]).

use std::{collections::HashMap, time::Duration};

use avian3d::prelude::RigidBody;
use bevy::{
    ecs::{
        query::QueryFilter,
        system::{RunSystemOnce, SystemState},
    },
    prelude::*,
};
use bevy_rand::prelude::{GlobalRng, WyRand};
use nova_events::prelude::EntityId;
use nova_gameplay::prelude::{
    resumed_lifetime, walk_collider_path, CargoCanisterRuntimeId, CarvedChunkMarker, Clocks,
    DetachedPieceMarker, FreezeOwner, FrozenRake, ImpactSparkMarker, NovaBlast,
    RailgunSlugProjectileMarker, RoundRake, RoundVelocity, SavedBodyRef, SavedLifetime, SavedOwner,
    SavedPathFault, SavedPathStep, SavedSectionRef, SavedTargetRef, SpaceshipRootMarker,
    TempEntity, TorpedoProjectileMarker, TransientFreezeFault, TurretBulletProjectileMarker,
    UnsettledBody,
};
use nova_scenario::prelude::{
    freeze_rock_chunk, restore_music, thaw_rock_chunk, AsteroidSurfaceMaterial, FrozenRockChunk,
    SavedMusic,
};
use nova_ship::prelude::{
    freeze_detached_piece, freeze_round, freeze_shed_fixture, freeze_torpedo,
    resolve_thawed_ship_refs, thaw_detached_piece, thaw_round, thaw_shed_fixture, thaw_torpedo,
    DamageSparkMarker, FrozenDetachedPiece, FrozenRound, FrozenShedFixture, FrozenTorpedo,
    PlaceholderArt, SavedTorpedoTarget, ShedFixtureMarker, SkinAssets, TorpedoTargetEntity,
};
use nova_world::prelude::{
    desired_sectors, live_sectors, CurrentSector, SectorCoord, SectorRoot, SectorSnapshotError,
    WorldConfig,
};
use serde::{Deserialize, Serialize};

use super::{
    combat::{apply_combat, resolve_combat, SavedShipCombat},
    controls::{apply_controls, resolve_controls, SavedControls},
    dock_forecasts::{apply_dock_forecasts, resolve_dock_forecasts, SavedDockForecast},
    fleet_orders::{apply_saved_fleet_orders, resolve_saved_fleet_orders, SavedFleetOrder},
    ship_legs::{apply_ship_legs, resolve_ship_legs, SavedShipLeg},
    ship_orders::{apply_ship_orders, resolve_ship_orders, SavedShipOrder},
    ResumedWorld, WorldSaveSession,
};
use crate::{GameStyles, NovaLayeredWorld};

/// The real seconds a Load may take to bring its window and transients back
/// before it is refused. A hosted runner fills the 125-cell window at about
/// 1.8 fps, which can take more than 69 s with steady progress.
pub const WORLD_RESUME_SECONDS_MAX: f32 = 240.0;

/// One saved transient: its remaining lifetime and its body.
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrozenTransient {
    /// The authored lifetime and what is left of it.
    pub lifetime: SavedLifetime,
    /// The body, by kind.
    pub body: FrozenTransientType,
}

/// A saved transient body, by kind.
#[derive(Debug, Serialize, Deserialize)]
pub enum FrozenTransientType {
    /// A turret round or a railgun slug.
    Round(FrozenRound),
    /// A torpedo in flight.
    Torpedo(Box<FrozenTorpedo>),
    /// A plate or a piece of decor shed off a live hull.
    ShedFixture(FrozenShedFixture),
    /// A chunk carved off a rock.
    RockChunk(FrozenRockChunk),
    /// A section that came off a destroyed ship, wearing its art.
    DetachedPiece(FrozenDetachedPiece),
}

impl FrozenTransient {
    /// # Errors
    ///
    /// A lifetime that is not finite, not positive, or has more left than
    /// its total, a pose or velocity that is not finite, a torpedo part
    /// health outside `(0, max]`, a chunk mesh that cannot be drawn, or a
    /// piece node whose parent comes after it.
    pub(crate) fn validate(&self) -> Result<(), String> {
        let SavedLifetime { total, remaining } = self.lifetime;
        if !(total.is_finite() && total > 0.0 && (0.0..=total).contains(&remaining)) {
            return Err(format!(
                "a lifetime of {remaining} s left of {total} s is not a lifetime"
            ));
        }
        match &self.body {
            FrozenTransientType::Round(round) => {
                let flight = &round.flight;
                if !(flight.translation.is_finite()
                    && flight.rotation.is_finite()
                    && flight.velocity.is_finite())
                {
                    return Err("a round's pose or velocity is not finite".to_string());
                }
                if let Some(rake) = &flight.rake {
                    let times =
                        std::iter::once(rake.clock).chain(rake.armed.iter().map(|(_, at)| *at));
                    if !(rake.radius.is_finite() && rake.radius >= 0.0)
                        || times
                            .into_iter()
                            .any(|time| !(time.is_finite() && time >= 0.0))
                    {
                        return Err(
                            "a slug's rake radius, clock or arming time is not a finite \
                             non-negative number"
                                .to_string(),
                        );
                    }
                }
            }
            FrozenTransientType::Torpedo(torpedo) => {
                if !(torpedo.translation.is_finite()
                    && torpedo.rotation.is_finite()
                    && torpedo.linear.is_finite()
                    && torpedo.angular.is_finite()
                    && torpedo.steering.is_finite())
                {
                    return Err("a torpedo's pose, velocity or steering is not finite".to_string());
                }
                let max = torpedo.config.projectile_health;
                for (part, health) in [
                    ("controller", torpedo.controller_health),
                    ("thruster", torpedo.thruster_health),
                ] {
                    if !(health.is_finite() && health > 0.0 && health <= max) {
                        return Err(format!(
                            "a torpedo's {part} health {health} is not in (0, {max}]"
                        ));
                    }
                }
            }
            FrozenTransientType::ShedFixture(shed) => {
                if !(shed.translation.is_finite()
                    && shed.rotation.is_finite()
                    && shed.linear.is_finite()
                    && shed.angular.is_finite())
                {
                    return Err("a shed fixture's pose or velocity is not finite".to_string());
                }
            }
            FrozenTransientType::RockChunk(chunk) => chunk.validate()?,
            FrozenTransientType::DetachedPiece(piece) => piece.validate()?,
        }
        Ok(())
    }
}

/// How far a Load is: the live sectors of the window it waits for, both
/// zero until the world arms. Exists while the Load holds the clocks; the
/// Loading screen shows it.
#[derive(Resource, Debug, Clone, Copy, PartialEq, Eq)]
pub struct WorldResumeProgress {
    /// The desired sectors that are live.
    pub live: usize,
    /// The sectors of the window.
    pub desired: usize,
}

/// A Load that did not come back: the clocks are released and no transient
/// spawned. The menu drops the session and marks the world's Load row
/// refused, with `reason` in the log; nothing was written.
#[derive(Resource, Debug, Clone, PartialEq, Eq)]
pub struct WorldResumeRefused {
    /// The world folder.
    pub slug: String,
    /// What did not come back.
    pub reason: String,
}

/// The saved transients, player controls and fleet orders of a Load,
/// waiting for their window. Removed when they are back, when the Load is refused, or when the
/// session ends.
#[derive(Resource, Debug)]
pub(crate) struct ResumedTransients {
    pub(super) transients: Vec<FrozenTransient>,
    pub(super) controls: SavedControls,
    pub(super) fleet_orders: Vec<SavedFleetOrder>,
    pub(super) combat: Vec<SavedShipCombat>,
    pub(super) ship_orders: Vec<SavedShipOrder>,
    pub(super) ship_legs: Vec<SavedShipLeg>,
    pub(super) dock_forecasts: Vec<SavedDockForecast>,
    /// The shared seeded random stream the save kept.
    pub(super) rng: WyRand,
    /// The saved music, put back on the frame the clocks are released, so
    /// the song plays on from its saved place as play goes on.
    music: SavedMusic,
    /// `Time<Real>` elapsed when the Load began.
    started: Duration,
}

/// Keep `transients`, `controls`, `fleet_orders`, `ship_orders`,
/// `ship_legs`, `combat`, `dock_forecasts`, `rng` and `music` for the window
/// this Load streams, and hold the clocks until they are back.
pub(crate) fn hold_resumed_transients(
    world: &mut World,
    transients: Vec<FrozenTransient>,
    controls: SavedControls,
    (fleet_orders, (ship_orders, ship_legs), combat, dock_forecasts): (
        Vec<SavedFleetOrder>,
        (Vec<SavedShipOrder>, Vec<SavedShipLeg>),
        Vec<SavedShipCombat>,
        Vec<SavedDockForecast>,
    ),
    rng: WyRand,
    music: SavedMusic,
) {
    let started = world.resource::<Time<Real>>().elapsed();
    world.insert_resource(ResumedTransients {
        transients,
        controls,
        fleet_orders,
        combat,
        ship_orders,
        ship_legs,
        dock_forecasts,
        rng,
        music,
        started,
    });
    // The window is not known until the world arms.
    world.insert_resource(WorldResumeProgress {
        live: 0,
        desired: 0,
    });
    world.remove_resource::<WorldResumeRefused>();
    world
        .run_system_once(|mut clocks: Clocks| clocks.hold(FreezeOwner::WorldResume))
        .expect("the clocks exist wherever a world is resumed");
}

/// Every live top-level transient body, frozen, and the index each frozen
/// body has in that list.
///
/// # Errors
///
/// [`SectorSnapshotError::Unsettled`] while a Load still waits for its saved
/// transients, while a blast resolves, and while a body is mid-process.
/// [`SectorSnapshotError::NoDurableId`] when a transient points at a live
/// body with no id. [`SectorSnapshotError::InvalidSavedState`] for a
/// top-level transient with a physics body that has no record here: the
/// save fails like every other save fault, and the last save is kept.
pub(crate) fn freeze_transients(
    world: &mut World,
) -> Result<(Vec<FrozenTransient>, HashMap<Entity, usize>), SectorSnapshotError> {
    let coord = world.resource::<CurrentSector>().0;
    let unsettled = |label: String, reason: &'static str| SectorSnapshotError::Unsettled {
        label,
        coord,
        reason: UnsettledBody { reason },
    };
    // Before anything else: a save now would write the window without the
    // transients the Load has not spawned yet, over the save that has them.
    if world.contains_resource::<ResumedTransients>() {
        return Err(unsettled(
            "the saved transients".to_string(),
            "the world is still resuming",
        ));
    }
    let bodies: Vec<(Entity, String, TransientKind)> = world
        .query_filtered::<(Entity, NameOrEntity, TransientKindQuery), (With<TempEntity>, Without<ChildOf>)>()
        .iter(world)
        .map(|(entity, name, kind)| (entity, name.to_string(), kind.kind()))
        .collect();
    // A torpedo can track another saved transient, which it names by its
    // index in the list this freeze writes: the bodies in order, less the
    // visual ones. A blast fails the whole freeze, so it shifts no index.
    let indices: HashMap<Entity, usize> = bodies
        .iter()
        .filter(|(.., kind)| *kind != TransientKind::Visual)
        .enumerate()
        .map(|(index, (entity, ..))| (*entity, index))
        .collect();
    let world: &World = world;
    let target = |target: Entity| {
        let Ok(body) = world.get_entity(target) else {
            return Ok(None);
        };
        if let Some(id) = body.get::<EntityId>() {
            Ok(Some(SavedTargetRef::Body(SavedBodyRef(id.clone()))))
        } else if let Some(&id) = body.get::<CargoCanisterRuntimeId>() {
            Ok(Some(SavedTargetRef::Canister(id)))
        } else if let Some(&index) = indices.get(&target) {
            Ok(Some(SavedTargetRef::Transient(index)))
        } else {
            Err(TransientFreezeFault::NoDurableId {
                label: body.get::<Name>().map_or_else(
                    || format!("target {target}"),
                    |name| format!("target '{name}'"),
                ),
            })
        }
    };
    let mut frozen = Vec::new();
    for (entity, label, kind) in bodies {
        let body = match kind {
            TransientKind::Visual => continue,
            TransientKind::Round => {
                freeze_round(world, entity, &target).map(FrozenTransientType::Round)
            }
            TransientKind::Blast => {
                return Err(unsettled(label, "a blast is resolving"));
            }
            TransientKind::Torpedo => freeze_torpedo(world, entity, target)
                .map(Box::new)
                .map(FrozenTransientType::Torpedo),
            TransientKind::ShedFixture => {
                freeze_shed_fixture(world, entity).map(FrozenTransientType::ShedFixture)
            }
            TransientKind::RockChunk => {
                freeze_rock_chunk(world, entity).map(FrozenTransientType::RockChunk)
            }
            TransientKind::DetachedPiece => {
                freeze_detached_piece(world, entity).map(FrozenTransientType::DetachedPiece)
            }
            TransientKind::Unknown => {
                return Err(SectorSnapshotError::InvalidSavedState {
                    reason: format!(
                        "'{label}' is a transient with a physics body and no save record"
                    ),
                });
            }
        };
        let body = body.map_err(|fault| match fault {
            TransientFreezeFault::Unsettled(reason) => SectorSnapshotError::Unsettled {
                label: label.clone(),
                coord,
                reason,
            },
            TransientFreezeFault::NoDurableId { label: reference } => {
                SectorSnapshotError::NoDurableId {
                    label: format!("'{label}': {reference}"),
                }
            }
        })?;
        let lifetime = SavedLifetime::of(world, entity)
            .expect("a TempEntity body has its countdown from the frame it spawned");
        frozen.push(FrozenTransient { lifetime, body });
    }
    Ok((frozen, indices))
}

/// What a top-level transient body is, for the save.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TransientKind {
    Round,
    Blast,
    Torpedo,
    ShedFixture,
    RockChunk,
    DetachedPiece,
    /// A physics body with no record.
    Unknown,
    /// No physics: a spark, a light, an effect.
    Visual,
}

#[derive(bevy::ecs::query::QueryData)]
struct TransientKindQuery {
    round: Has<TurretBulletProjectileMarker>,
    slug: Has<RailgunSlugProjectileMarker>,
    blast: Has<NovaBlast>,
    torpedo: Has<TorpedoProjectileMarker>,
    shed: Has<ShedFixtureMarker>,
    chunk: Has<CarvedChunkMarker>,
    piece: Has<DetachedPieceMarker>,
    damage_spark: Has<DamageSparkMarker>,
    impact_spark: Has<ImpactSparkMarker>,
    swept: Has<RoundVelocity>,
    body: Has<avian3d::prelude::RigidBody>,
}

impl TransientKindQueryItem<'_, '_> {
    fn kind(&self) -> TransientKind {
        if self.round || self.slug {
            TransientKind::Round
        } else if self.blast {
            TransientKind::Blast
        } else if self.torpedo {
            TransientKind::Torpedo
        } else if self.shed {
            TransientKind::ShedFixture
        } else if self.chunk {
            TransientKind::RockChunk
        } else if self.piece {
            TransientKind::DetachedPiece
        } else if self.damage_spark || self.impact_spark {
            TransientKind::Visual
        } else if self.swept || self.body {
            TransientKind::Unknown
        } else {
            TransientKind::Visual
        }
    }
}

/// Why a saved id does not name one live body.
#[derive(Debug)]
pub(super) enum TransientRefFault {
    /// No live body has it yet.
    Missing,
    /// More than one live body has it.
    Ambiguous(usize),
}

/// The one live body matching `filter` with the id `id`.
pub(super) fn live_by_id<F: QueryFilter>(
    world: &mut World,
    id: &EntityId,
) -> Result<Entity, TransientRefFault> {
    let matches: Vec<Entity> = world
        .query_filtered::<(Entity, &EntityId), F>()
        .iter(world)
        .filter(|(_, live)| live.0 == id.0)
        .map(|(entity, _)| entity)
        .collect();
    match matches.as_slice() {
        [entity] => Ok(*entity),
        [] => Err(TransientRefFault::Missing),
        many => Err(TransientRefFault::Ambiguous(many.len())),
    }
}

/// The desired sectors of the armed window that are not live, and the size
/// of the window. `None` while the world is not armed or its saved ledger is
/// not restored yet.
fn window_still_missing(world: &mut World) -> Option<(Vec<SectorCoord>, usize)> {
    if world.contains_resource::<ResumedWorld>() {
        return None;
    }
    let radius = world
        .get_resource::<WorldConfig<NovaLayeredWorld>>()?
        .active_radius;
    let centre = world.get_resource::<CurrentSector>()?.0;
    let desired = desired_sectors(centre, radius);
    let live = live_sectors(world.query::<(Entity, &SectorRoot)>().iter(world));
    let missing = desired
        .iter()
        .filter(|coord| !live.contains_key(coord))
        .copied()
        .collect();
    Some((missing, desired.len()))
}

/// Both resolutions, or every reason either waits on, or the first refusal.
fn both<A, B>(a: Result<A, Resolve>, b: Result<B, Resolve>) -> Result<(A, B), Resolve> {
    match (a, b) {
        (Ok(a), Ok(b)) => Ok((a, b)),
        (Err(Resolve::Refuse(reason)), _) | (_, Err(Resolve::Refuse(reason))) => {
            Err(Resolve::Refuse(reason))
        }
        (a, b) => Err(Resolve::Wait(
            a.err()
                .into_iter()
                .chain(b.err())
                .flat_map(|fault| match fault {
                    Resolve::Wait(reasons) => reasons,
                    Resolve::Refuse(_) => unreachable!("a refusal is matched above"),
                })
                .collect(),
        )),
    }
}

/// Spawn the saved transients and restore the player's saved controls once
/// the exact desired window is live and every saved reference resolves, then
/// release the clocks. Past
/// [`WORLD_RESUME_SECONDS_MAX`] real seconds, refuse the Load instead.
///
/// Runs after streaming, so the sector spawns of this frame are applied,
/// and after the player's sensor pass, so the restored locks first meet it
/// on the next frame, with the floors they held.
pub(crate) fn restore_resumed_transients(world: &mut World) {
    let Some(slug) = world
        .get_resource::<WorldSaveSession>()
        .map(|session| session.folder().slug.clone())
    else {
        // The session ended under the Load: nothing is left to resume into.
        end_resume(world);
        return;
    };
    let window = window_still_missing(world);
    if let Some((missing, desired)) = &window {
        world.insert_resource(WorldResumeProgress {
            live: desired - missing.len(),
            desired: *desired,
        });
    }
    let waiting = match window {
        None => vec!["the world is not armed yet".to_string()],
        Some((missing, _)) if !missing.is_empty() => {
            let cells: Vec<String> = missing.iter().map(ToString::to_string).collect();
            vec![format!("the sectors {} are not live", cells.join(", "))]
        }
        Some(_) => {
            let resumed = world.resource::<ResumedTransients>();
            let (controls, (orders, ship_orders, legs), (combat, forecasts), rng) = (
                resumed.controls.clone(),
                (
                    resumed.fleet_orders.clone(),
                    resumed.ship_orders.clone(),
                    resumed.ship_legs.clone(),
                ),
                (resumed.combat.clone(), resumed.dock_forecasts.clone()),
                resumed.rng.clone(),
            );
            match (
                resolve_all(world),
                resolve_controls(world, &controls),
                both(
                    resolve_saved_fleet_orders(world, &orders),
                    both(
                        resolve_ship_orders(world, &ship_orders),
                        resolve_ship_legs(world, &legs),
                    ),
                ),
                both(
                    resolve_combat(world, &combat),
                    resolve_dock_forecasts(world, &forecasts),
                ),
            ) {
                (
                    Ok(refs),
                    Ok(controls),
                    Ok((orders, (ship_orders, legs))),
                    Ok((combat, forecasts)),
                ) => {
                    // Taken first: the transients' spawn takes the resource.
                    let music =
                        std::mem::take(&mut world.resource_mut::<ResumedTransients>().music);
                    let spawned = match spawn_resumed(world, refs) {
                        Ok(spawned) => spawned,
                        Err(reason) => {
                            refuse(world, slug, reason);
                            return;
                        }
                    };
                    apply_controls(world, controls, &spawned);
                    apply_saved_fleet_orders(world, orders);
                    apply_ship_orders(world, ship_orders);
                    // After every order: a leg the AI flies over an order
                    // replaces the none the order put back.
                    apply_ship_legs(world, legs, &spawned);
                    apply_combat(world, combat, &spawned);
                    apply_dock_forecasts(world, forecasts, &spawned);
                    // The stream goes on from the draw the save stopped at,
                    // on the frame play resumes.
                    let mut global = world.query_filtered::<&mut WyRand, With<GlobalRng>>();
                    *global
                        .single_mut(world)
                        .expect("a resumed world has its one seeded GlobalRng") = rng;
                    // Every ship a thawed record names stands now: the window
                    // is live and the player and its fleet are spawned.
                    resolve_thawed_ship_refs(world, true);
                    restore_music(world, music);
                    end_resume(world);
                    return;
                }
                (Err(Resolve::Refuse(reason)), ..)
                | (_, Err(Resolve::Refuse(reason)), ..)
                | (_, _, Err(Resolve::Refuse(reason)), _)
                | (.., Err(Resolve::Refuse(reason))) => {
                    refuse(world, slug, reason);
                    return;
                }
                (transients, controls, orders, combat) => {
                    [transients.err(), controls.err(), orders.err(), combat.err()]
                        .into_iter()
                        .flatten()
                        .flat_map(|fault| match fault {
                            Resolve::Wait(reasons) => reasons,
                            Resolve::Refuse(_) => unreachable!("a refusal is matched above"),
                        })
                        .collect()
                }
            }
        }
    };
    let started = world.resource::<ResumedTransients>().started;
    let elapsed = world
        .resource::<Time<Real>>()
        .elapsed()
        .saturating_sub(started);
    if elapsed.as_secs_f32() > WORLD_RESUME_SECONDS_MAX {
        let reason = format!(
            "the world did not come back within {WORLD_RESUME_SECONDS_MAX} s: {}",
            waiting.join("; ")
        );
        refuse(world, slug, reason);
    }
}

pub(super) enum Resolve {
    /// A reference does not resolve yet.
    Wait(Vec<String>),
    /// A reference can never resolve.
    Refuse(String),
}

/// The live bodies one saved transient points at.
struct ResolvedRefs {
    /// The shooter of a round or torpedo. A dead shooter, and every kind
    /// with no shooter, gets a handle that names no entity.
    owner: Entity,
    /// A torpedo's live bay.
    section: Option<Entity>,
    /// A torpedo's live tracked body or canister. A tracked transient
    /// resolves after the spawn, from the spawned list.
    target: Option<Entity>,
    /// A raking slug's armed bodies and charged colliders.
    rake: Option<ResolvedRake>,
}

/// A body a saved reference names: live in the window now, or a saved
/// transient this Load spawns, by its index.
#[derive(Clone, Copy, Debug)]
enum Anchor {
    Live(Entity),
    Spawned(usize),
}

/// A raking slug's saved rake, its bodies and colliders resolved as far as
/// the live window goes. A collider under a saved transient keeps its path
/// until that transient is spawned.
struct ResolvedRake {
    armed: Vec<(Anchor, f32)>,
    charged: Vec<(Anchor, Vec<SavedPathStep>)>,
}

/// The body `target` names.
fn resolve_anchor(world: &mut World, target: &SavedTargetRef) -> Result<Anchor, Resolve> {
    match target {
        SavedTargetRef::Transient(index) => Ok(Anchor::Spawned(*index)),
        SavedTargetRef::Body(SavedBodyRef(id)) => match live_by_id::<With<RigidBody>>(world, id) {
            Ok(entity) => Ok(Anchor::Live(entity)),
            Err(TransientRefFault::Missing) => Err(Resolve::Wait(vec![format!(
                "the body '{}' is not in the window",
                id.0
            )])),
            Err(TransientRefFault::Ambiguous(count)) => Err(Resolve::Refuse(format!(
                "{count} live bodies have the id '{}'",
                id.0
            ))),
        },
        SavedTargetRef::Canister(id) => {
            let canisters: Vec<Entity> = world
                .query::<(Entity, &CargoCanisterRuntimeId)>()
                .iter(world)
                .filter(|(_, live)| **live == *id)
                .map(|(entity, _)| entity)
                .collect();
            match canisters.as_slice() {
                [canister] => Ok(Anchor::Live(*canister)),
                [] => Err(Resolve::Wait(vec![format!(
                    "the canister {} is not in the window",
                    id.0
                )])),
                many => Err(Resolve::Refuse(format!(
                    "{} live canisters have the runtime id {}",
                    many.len(),
                    id.0
                ))),
            }
        }
    }
}

/// `rake`'s bodies and its colliders in the live window. A collider under a
/// live body resolves here; one under a saved transient keeps its path.
fn resolve_rake(world: &mut World, rake: &FrozenRake) -> Result<ResolvedRake, Resolve> {
    let mut waiting = Vec::new();
    let anchor = |world: &mut World, target: &SavedTargetRef, waiting: &mut Vec<String>| {
        match resolve_anchor(world, target) {
            Ok(anchor) => Ok(Some(anchor)),
            Err(Resolve::Wait(reasons)) => {
                waiting.extend(reasons);
                Ok(None)
            }
            Err(refuse) => Err(refuse),
        }
    };
    let mut armed = Vec::with_capacity(rake.armed.len());
    for (body, at) in &rake.armed {
        if let Some(body) = anchor(world, body, &mut waiting)? {
            armed.push((body, *at));
        }
    }
    let mut charged = Vec::with_capacity(rake.charged.len());
    for collider in &rake.charged {
        match anchor(world, &collider.body, &mut waiting)? {
            Some(Anchor::Live(body)) => match walk_collider_path(world, body, &collider.path) {
                Ok(live) => charged.push((Anchor::Live(live), Vec::new())),
                Err(SavedPathFault::Missing) => waiting.push(format!(
                    "a collider a slug charged is not live under {body}: {:?}",
                    collider.path
                )),
                Err(SavedPathFault::Ambiguous) => {
                    return Err(Resolve::Refuse(format!(
                        "a collider a slug charged has more than one live match: {:?}",
                        collider.path
                    )));
                }
            },
            Some(spawned) => charged.push((spawned, collider.path.clone())),
            None => {}
        }
    }
    if waiting.is_empty() {
        Ok(ResolvedRake { armed, charged })
    } else {
        Err(Resolve::Wait(waiting))
    }
}

/// The live bodies every saved transient points at, in order, and the
/// render resources and styles the records need.
fn resolve_all(world: &mut World) -> Result<Vec<ResolvedRefs>, Resolve> {
    type Refs = (
        Option<SavedOwner>,
        Option<SavedSectionRef>,
        Option<SavedTargetRef>,
        Option<FrozenRake>,
    );
    let transients = &world.resource::<ResumedTransients>().transients;
    let mut needs: Vec<(&'static str, bool)> = Vec::new();
    let refs: Vec<Refs> = transients
        .iter()
        .map(|transient| match &transient.body {
            FrozenTransientType::Round(round) => (
                Some(round.flight.owner.clone()),
                None,
                None,
                round.flight.rake.clone(),
            ),
            FrozenTransientType::Torpedo(torpedo) => {
                let target = match &torpedo.target {
                    SavedTorpedoTarget::Tracking { target, .. } => Some(target.clone()),
                    _ => None,
                };
                (
                    Some(torpedo.owner.clone()),
                    torpedo.section.clone(),
                    target,
                    None,
                )
            }
            FrozenTransientType::ShedFixture(_)
            | FrozenTransientType::RockChunk(_)
            | FrozenTransientType::DetachedPiece(_) => (None, None, None, None),
        })
        .collect();
    // A saved style or palette the pinned catalog does not have is invalid
    // authoring and refuses first; a missing render resource is this game's
    // fault.
    let styles = world.get_resource::<GameStyles>();
    for (index, transient) in transients.iter().enumerate() {
        let look = match &transient.body {
            FrozenTransientType::ShedFixture(shed) => Some(&shed.style),
            FrozenTransientType::DetachedPiece(piece) => Some(piece.style()),
            _ => None,
        };
        let Some(look) = look else {
            continue;
        };
        if let Some(style) = &look.style {
            if styles.and_then(|styles| styles.get_style(style)).is_none() {
                return Err(Resolve::Refuse(format!(
                    "transient {index} wears the style '{style}', which is not loaded"
                )));
            }
        }
        if let Some(palette) = &look.palette {
            if styles
                .and_then(|styles| styles.get_palette(&palette.id))
                .is_none()
            {
                return Err(Resolve::Refuse(format!(
                    "transient {index} wears the palette '{}', which is not loaded",
                    palette.id
                )));
            }
        }
    }
    let has = |kind: fn(&FrozenTransientType) -> bool| {
        transients.iter().any(|transient| kind(&transient.body))
    };
    if has(|body| matches!(body, FrozenTransientType::RockChunk(_))) {
        needs.extend([
            ("AssetServer", world.contains_resource::<AssetServer>()),
            ("Assets<Mesh>", world.contains_resource::<Assets<Mesh>>()),
            (
                "Assets<AsteroidSurfaceMaterial>",
                world.contains_resource::<Assets<AsteroidSurfaceMaterial>>(),
            ),
        ]);
    }
    if has(|body| matches!(body, FrozenTransientType::DetachedPiece(_))) {
        needs.extend([
            ("AssetServer", world.contains_resource::<AssetServer>()),
            (
                "PlaceholderArt",
                world.contains_resource::<PlaceholderArt>(),
            ),
            ("SkinAssets", world.contains_resource::<SkinAssets>()),
            ("Assets<Mesh>", world.contains_resource::<Assets<Mesh>>()),
            (
                "Assets<StandardMaterial>",
                world.contains_resource::<Assets<StandardMaterial>>(),
            ),
        ]);
    }
    if let Some((name, _)) = needs.iter().find(|(_, present)| !present) {
        return Err(Resolve::Refuse(format!(
            "this game has no {name} to rebuild the saved transients with"
        )));
    }

    let mut resolved = Vec::with_capacity(refs.len());
    let mut waiting = Vec::new();
    for (owner, section, target, rake) in refs {
        // An owner that died before the save thaws to a handle that names
        // no entity, as the live projectile held.
        let owner = match owner {
            Some(SavedOwner::Ship(id)) => {
                match live_by_id::<With<SpaceshipRootMarker>>(world, &id) {
                    Ok(entity) => entity,
                    Err(TransientRefFault::Missing) => {
                        waiting.push(format!("the ship '{}' is not in the window", id.0));
                        Entity::PLACEHOLDER
                    }
                    Err(TransientRefFault::Ambiguous(count)) => {
                        return Err(Resolve::Refuse(format!(
                            "{count} live ships have the id '{}'",
                            id.0
                        )));
                    }
                }
            }
            Some(SavedOwner::Gone) | None => Entity::PLACEHOLDER,
        };
        let section = match section {
            None => None,
            Some(SavedSectionRef { ship, section }) => {
                match live_by_id::<With<SpaceshipRootMarker>>(world, &ship) {
                    Ok(ship_entity) => {
                        let bays: Vec<Entity> = world
                            .query::<(Entity, &EntityId, &ChildOf)>()
                            .iter(world)
                            .filter(|(_, id, parent)| {
                                id.0 == section.0 && parent.parent() == ship_entity
                            })
                            .map(|(entity, ..)| entity)
                            .collect();
                        match bays.as_slice() {
                            [bay] => Some(*bay),
                            [] => {
                                waiting.push(format!(
                                    "the section '{}' of the ship '{}' is not live",
                                    section.0, ship.0
                                ));
                                None
                            }
                            many => {
                                return Err(Resolve::Refuse(format!(
                                    "{} live sections of the ship '{}' have the id '{}'",
                                    many.len(),
                                    ship.0,
                                    section.0
                                )));
                            }
                        }
                    }
                    Err(TransientRefFault::Missing) => {
                        waiting.push(format!("the ship '{}' is not in the window", ship.0));
                        None
                    }
                    Err(TransientRefFault::Ambiguous(count)) => {
                        return Err(Resolve::Refuse(format!(
                            "{count} live ships have the id '{}'",
                            ship.0
                        )));
                    }
                }
            }
        };
        let target = match target {
            None | Some(SavedTargetRef::Transient(_)) => None,
            Some(target) => match resolve_anchor(world, &target) {
                Ok(Anchor::Live(entity)) => Some(entity),
                Ok(Anchor::Spawned(_)) => unreachable!("a transient target is matched above"),
                Err(Resolve::Wait(reasons)) => {
                    waiting.extend(reasons);
                    None
                }
                Err(refuse) => return Err(refuse),
            },
        };
        let rake = match rake.map(|rake| resolve_rake(world, &rake)).transpose() {
            Ok(rake) => rake,
            Err(Resolve::Wait(reasons)) => {
                waiting.extend(reasons);
                None
            }
            Err(refuse) => return Err(refuse),
        };
        resolved.push(ResolvedRefs {
            owner,
            section,
            target,
            rake,
        });
    }
    if waiting.is_empty() {
        Ok(resolved)
    } else {
        waiting.sort();
        waiting.dedup();
        Err(Resolve::Wait(waiting))
    }
}

/// The render resources a thaw borrows. `resolve_all` checks that each one
/// the saved records need exists.
type ThawResources<'w, 's> = (
    Commands<'w, 's>,
    Option<Res<'w, AssetServer>>,
    Option<Res<'w, PlaceholderArt>>,
    Option<Res<'w, GameStyles>>,
    Option<ResMut<'w, SkinAssets>>,
    Option<ResMut<'w, Assets<Mesh>>>,
    Option<ResMut<'w, Assets<StandardMaterial>>>,
    Option<ResMut<'w, Assets<AsteroidSurfaceMaterial>>>,
);

/// Spawn every saved transient with its references and remaining lifetime,
/// then link each tracking torpedo to its target. Both passes queue on one
/// command buffer, applied once, so no tick sees a torpedo without its
/// target. Each raking slug then gets its saved rake, before any tick.
/// Returns the spawned bodies in save order.
///
/// # Errors
///
/// From [`resume_rakes`]: the Load is refused.
fn spawn_resumed(world: &mut World, mut refs: Vec<ResolvedRefs>) -> Result<Vec<Entity>, String> {
    let ResumedTransients { transients, .. } = world
        .remove_resource::<ResumedTransients>()
        .expect("run only with saved transients");
    let mut state = SystemState::<ThawResources>::new(world);
    let (
        mut commands,
        asset_server,
        placeholder,
        styles,
        mut skin_assets,
        mut meshes,
        mut materials,
        mut rock_materials,
    ) = state
        .get_mut(world)
        .expect("every thaw resource is an optional borrow");
    let checked = "resolve_all checks the resources the records need";
    let mut spawned = Vec::with_capacity(transients.len());
    let mut rakes = Vec::new();
    for (transient, refs) in transients.iter().zip(&refs) {
        let entity = match &transient.body {
            FrozenTransientType::Round(round) => thaw_round(&mut commands, round, refs.owner),
            FrozenTransientType::Torpedo(torpedo) => {
                thaw_torpedo(&mut commands, torpedo, refs.owner, refs.section)
            }
            FrozenTransientType::ShedFixture(shed) => thaw_shed_fixture(&mut commands, shed),
            FrozenTransientType::RockChunk(chunk) => thaw_rock_chunk(
                &mut commands,
                meshes.as_mut().expect(checked),
                rock_materials.as_mut().expect(checked),
                asset_server.as_ref().expect(checked),
                chunk,
            ),
            FrozenTransientType::DetachedPiece(piece) => thaw_detached_piece(
                &mut commands,
                asset_server.as_ref().expect(checked),
                placeholder.as_ref().expect(checked),
                styles.as_deref(),
                skin_assets.as_mut().expect(checked),
                meshes.as_mut().expect(checked),
                materials.as_mut().expect(checked),
                piece,
            ),
        };
        commands
            .entity(entity)
            .insert(resumed_lifetime(transient.lifetime));
        spawned.push(entity);
    }
    for ((transient, refs), &slug) in transients.iter().zip(refs.iter_mut()).zip(&spawned) {
        if let (FrozenTransientType::Round(round), Some(rake)) = (&transient.body, refs.rake.take())
        {
            let frozen = round
                .flight
                .rake
                .clone()
                .expect("resolve_all resolves a rake only for a slug that saved one");
            rakes.push((slug, frozen, rake));
        }
    }
    for ((transient, refs), &torpedo) in transients.iter().zip(&refs).zip(&spawned) {
        let FrozenTransientType::Torpedo(record) = &transient.body else {
            continue;
        };
        let SavedTorpedoTarget::Tracking { target, .. } = &record.target else {
            continue;
        };
        let target = match target {
            SavedTargetRef::Transient(index) => spawned[*index],
            SavedTargetRef::Body(_) | SavedTargetRef::Canister(_) => refs
                .target
                .expect("resolve_all resolves every live target before the spawn"),
        };
        commands.entity(torpedo).insert(TorpedoTargetEntity(target));
    }
    state.apply(world);
    resume_rakes(world, rakes, &spawned)?;
    info!(
        "nova_world_base: the saved world is back with {} transient(s)",
        transients.len()
    );
    Ok(spawned)
}

/// Give each spawned raking slug its saved rake. Runs after the spawn is
/// applied: a collider under a saved transient exists only then.
///
/// # Errors
///
/// A collider path under a spawned transient that names no one live
/// collider: the thaw did not rebuild the tree the save walked.
fn resume_rakes(
    world: &mut World,
    rakes: Vec<(Entity, FrozenRake, ResolvedRake)>,
    spawned: &[Entity],
) -> Result<(), String> {
    let at = |anchor: Anchor| match anchor {
        Anchor::Live(entity) => entity,
        Anchor::Spawned(index) => spawned[index],
    };
    for (slug, frozen, rake) in rakes {
        let armed = rake
            .armed
            .into_iter()
            .map(|(body, armed_at)| (at(body), armed_at))
            .collect();
        let mut charged = Vec::with_capacity(rake.charged.len());
        for (body, path) in rake.charged {
            let collider = walk_collider_path(world, at(body), &path).map_err(|fault| {
                format!("a collider a slug charged is {fault:?} under its thawed body: {path:?}")
            })?;
            charged.push(collider);
        }
        world
            .entity_mut(slug)
            .insert(RoundRake::resumed(&frozen, armed, charged));
    }
    Ok(())
}

/// Refuse the Load: no transient spawns, the clocks run, and the menu takes
/// the session down.
///
/// Drops any save `request_world_save` queued for the resumed config's
/// re-arm before `end_resume` clears [`ResumedTransients`]: `save_systems()`
/// runs later in this same chained `Update`, and without this a stale
/// Crossing save would see the "still resuming" guard gone and write a save
/// for a Load that was just refused.
fn refuse(world: &mut World, slug: String, reason: String) {
    warn!("nova_world_base: the Load of '{slug}' is refused: {reason}");
    world.insert_resource(WorldResumeRefused { slug, reason });
    world
        .resource_mut::<WorldSaveSession>()
        .drop_wanted("the Load was refused; nothing to save");
    end_resume(world);
}

/// Drop what the Load kept and release its hold.
fn end_resume(world: &mut World) {
    world.remove_resource::<ResumedTransients>();
    world.remove_resource::<WorldResumeProgress>();
    world
        .run_system_once(|mut clocks: Clocks| clocks.release(FreezeOwner::WorldResume))
        .expect("the clocks exist wherever a world is resumed");
}
