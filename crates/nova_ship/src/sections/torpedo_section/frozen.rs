//! Save/restore of a torpedo in flight: [`freeze_torpedo`] reads a live
//! projectile into a [`FrozenTorpedo`] and [`thaw_torpedo`] spawns one back
//! through [`spawn_torpedo`] - the same bay-launch bundle a live shot uses,
//! so a resumed torpedo is built the one way the section knows how to build
//! one.
//!
//! What a thaw does NOT do, because a thaw is not a launch: it never
//! triggers [`TorpedoLaunched`] (the launch cues answer that event, and a
//! resumed torpedo was not just fired) and it never inserts
//! [`TorpedoTargetEntity`]. The entity a [`SavedTorpedoTarget::Tracking`]
//! points at may not exist yet on the frame a torpedo thaws (every saved
//! transient and body of the window spawns across the same restore pass),
//! so the save collector resolves `target` and inserts
//! `TorpedoTargetEntity` itself once every transient has landed - the
//! two-phase restore [`SavedTargetRef`] exists for.

use super::*;
use crate::{
    sections::thruster_section::ThrusterPresentationThrottle,
    ship_audio::prelude::{frozen_hum, ResumedHum},
};

/// A torpedo in flight, as a save keeps it.
///
/// `config` is carried whole rather than looked up through `section`: a
/// torpedo outlives the bay that fired it (see [`TorpedoLaunchConfig`]'s own
/// doc), so a dead bay at freeze time would otherwise leave nothing to
/// rebuild the warhead's guidance, blast and child-section durability from.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FrozenTorpedo {
    /// The bay config this torpedo was launched under.
    pub config: TorpedoSectionConfig,
    /// The ship that fired it, or [`SavedOwner::Gone`].
    pub owner: SavedOwner,
    /// The launching bay, by (ship id, section id). `None` when the bay had
    /// already died by freeze time - the live state a dead
    /// [`TorpedoSectionPartOf`] already degrades to.
    pub section: Option<SavedSectionRef>,
    /// Where the torpedo was.
    pub translation: Vec3,
    /// Which way it was facing.
    pub rotation: Quat,
    /// Its linear velocity.
    pub linear: Vec3,
    /// Its angular velocity.
    pub angular: Vec3,
    /// The shooter's copied `Allegiance`, if it carried one.
    pub allegiance: Option<Allegiance>,
    /// Its arming state.
    pub arming: TorpedoArming,
    /// Its cold-launch countdown, or `None` once it had ignited.
    pub cold: Option<TorpedoColdLaunch>,
    /// Seconds of main-drive burn remaining, including zero after burnout.
    #[cfg_attr(feature = "serde", serde(default = "default_torpedo_burn_time"))]
    pub fuel: f32,
    /// Its launch-time targeting decision.
    pub target: SavedTorpedoTarget,
    /// Its current steering command.
    pub steering: Vec3,
    /// Its terminal-weave state.
    pub weave: TorpedoWeave,
    /// Whether its drive had already lit (`cold.is_none()`) - kept
    /// alongside `cold` rather than derived from it, so a reader of the
    /// record does not have to know that rule to ask the question.
    pub ignited: bool,
    /// The `Health.current` of its [`TorpedoControllerMarker`] child at
    /// freeze time.
    pub controller_health: f32,
    /// The `Health.current` of its [`TorpedoThrusterMarker`] child at
    /// freeze time.
    pub thruster_health: f32,
    /// The drive hum intensity of that thruster; `None` while it never
    /// burned ([`frozen_hum`]).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub thruster_hum: Option<f32>,
    /// The drive's plume and hum envelope. Absence means it starts at zero.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub thruster_presentation_throttle: Option<f32>,
}

/// A live body a saved torpedo was tracking, by the key the save already has
/// for its kind, and the live meanings [`update_target_position`] gives each.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SavedTorpedoTarget {
    /// No targeting system had processed this torpedo yet: no
    /// [`TorpedoTargetChosen`] at all. Lasts at most the one frame between
    /// launch and the commit system's next pass.
    Unchosen,
    /// The targeting system ran and found no lock: [`TorpedoTargetChosen`]
    /// alone. The torpedo flies straight for life.
    DumbFire,
    /// A live target was locked and is (or was, pending its own restore)
    /// resolvable. `last` is the most recent [`TorpedoTargetPosition`], if
    /// [`update_target_position`] had run at least once before the save.
    Tracking {
        /// The tracked body, by its saved key.
        target: SavedTargetRef,
        /// The last known position, if one was ever set.
        last: Option<Vec3>,
    },
    /// The target died before the save: the entity link is gone, or still
    /// names the despawned target because [`update_target_position`] has
    /// not run since. Only the frozen position remains.
    Frozen(Vec3),
}

/// A live bay section's [`SavedSectionRef`], or `None` for a dead one.
///
/// # Errors
///
/// [`TransientFreezeFault::NoDurableId`] when the section is alive but
/// carries no [`EntityId`] - every spawned section gets one, so this is a
/// programming error elsewhere, not a normal save-time condition, and the
/// fault surfaces it as a visible failed save rather than a silent `None`.
fn saved_section_ref(
    world: &World,
    section: Entity,
) -> Result<Option<SavedSectionRef>, TransientFreezeFault> {
    let Ok(body) = world.get_entity(section) else {
        return Ok(None);
    };
    let section_id = body
        .get::<EntityId>()
        .ok_or_else(|| TransientFreezeFault::NoDurableId {
            label: format!("torpedo bay {section}"),
        })?;
    let &ChildOf(ship) = body.get::<ChildOf>().unwrap_or_else(|| {
        panic!("saved_section_ref: bay {section} carries no ChildOf; every bay is a direct child of its ship")
    });
    let ship_id = world
        .get::<EntityId>(ship)
        .ok_or_else(|| TransientFreezeFault::NoDurableId {
            label: format!("ship {ship}"),
        })?;
    Ok(Some(SavedSectionRef {
        ship: ship_id.clone(),
        section: section_id.clone(),
    }))
}

/// The `Health.current` of `torpedo`'s direct child marked `M`
/// ([`TorpedoControllerMarker`] or [`TorpedoThrusterMarker`]), named `label`
/// in a panic message.
///
/// # Errors
///
/// [`TransientFreezeFault::Unsettled`] while the part is at zero or carries
/// [`HealthZeroMarker`]. `on_damage` zeroes the pool at once, and the torpedo
/// gets its [`TorpedoShotDownMarker`] two flushes later. A record saved in
/// between could never load, because a Load refuses a part at zero.
///
/// # Panics
///
/// If `torpedo` has no children, no child marked `M`, or that child carries
/// no [`Health`] - [`spawn_torpedo`] always gives both marked children one.
fn part_health<M: Component>(
    world: &World,
    torpedo: Entity,
    label: &str,
) -> Result<f32, TransientFreezeFault> {
    let children = world.get::<Children>(torpedo).unwrap_or_else(|| {
        panic!("freeze_torpedo: torpedo {torpedo} has no children; every launched torpedo spawns a controller and a thruster")
    });
    let part = children
        .iter()
        .find(|&child| world.get::<M>(child).is_some())
        .unwrap_or_else(|| panic!("freeze_torpedo: torpedo {torpedo} carries no {label}"));
    let health = world
        .get::<Health>(part)
        .unwrap_or_else(|| panic!("freeze_torpedo: torpedo {torpedo}'s {label} carries no Health"))
        .current;
    if health <= 0.0 || world.get::<HealthZeroMarker>(part).is_some() {
        return Err(TransientFreezeFault::Unsettled(UnsettledBody {
            reason: "a torpedo part is being destroyed",
        }));
    }
    Ok(health)
}

/// The torpedo `entity` is flying, as a value a save can keep.
///
/// `target` resolves a live [`TorpedoTargetEntity`] to its saved key (a
/// ship/rock/wreck id, a canister runtime id, or another saved transient's
/// index - see [`SavedTargetRef`]); the caller owns that resolution because
/// it depends on the whole save's transient list, not on this one torpedo.
/// It returns `None` for a despawned target. The freeze then saves the state
/// [`update_target_position`] leaves when it drops that link: frozen on the
/// last known position, or dumb-fire with none. A save cannot wait for that
/// pass, because the pause gate stops it while a leave save settles.
///
/// # Errors
///
/// [`TransientFreezeFault::Unsettled`] for a torpedo whose body was just shot
/// down ([`TorpedoShotDownMarker`]) and is awaiting removal - the kill is
/// already queued, so a snapshot taken here would save a torpedo that is
/// about to not exist. The same while a part is being destroyed (see
/// [`part_health`]). Otherwise, whatever [`SavedOwner::of`],
/// [`saved_section_ref`] or `target` returns.
///
/// # Panics
///
/// If `entity` carries no [`ProjectileOwner`], [`TorpedoSectionPartOf`],
/// [`Transform`], [`LinearVelocity`], [`TorpedoLaunchConfig`],
/// [`TorpedoArming`], [`TorpedoWeave`] or [`TorpedoSteering`] - every
/// launched torpedo spawns with all seven, so a live one missing any is a
/// bare test spawn, not a save-time condition. Also if `entity` has no
/// [`TorpedoControllerMarker`] or [`TorpedoThrusterMarker`] child, or either
/// child carries no [`Health`] - [`spawn_torpedo`] always gives it both.
pub fn freeze_torpedo(
    world: &World,
    entity: Entity,
    target: impl Fn(Entity) -> Result<Option<SavedTargetRef>, TransientFreezeFault>,
) -> Result<FrozenTorpedo, TransientFreezeFault> {
    if world.get::<TorpedoShotDownMarker>(entity).is_some() {
        return Err(TransientFreezeFault::Unsettled(UnsettledBody {
            reason: "a shot-down torpedo is awaiting removal",
        }));
    }

    let &ProjectileOwner(owner_entity) =
        world.get::<ProjectileOwner>(entity).unwrap_or_else(|| {
            panic!(
                "freeze_torpedo: torpedo {entity} carries no ProjectileOwner; every launched \
             torpedo spawns with one"
            )
        });
    let owner = SavedOwner::of(world, owner_entity)?;

    let &TorpedoSectionPartOf(part_of) =
        world
            .get::<TorpedoSectionPartOf>(entity)
            .unwrap_or_else(|| {
                panic!("freeze_torpedo: torpedo {entity} carries no TorpedoSectionPartOf")
            });
    let section = saved_section_ref(world, part_of)?;

    let transform = world
        .get::<Transform>(entity)
        .copied()
        .unwrap_or_else(|| panic!("freeze_torpedo: torpedo {entity} carries no Transform"));
    let &LinearVelocity(linear) = world
        .get::<LinearVelocity>(entity)
        .unwrap_or_else(|| panic!("freeze_torpedo: torpedo {entity} carries no LinearVelocity"));
    // Zero for a torpedo that never picked one up (avian's required
    // component defaults it, so this is only ever a bare test spawn away
    // from always being present).
    let angular = world
        .get::<AngularVelocity>(entity)
        .map_or(Vec3::ZERO, |velocity| velocity.0);

    let config = world
        .get::<TorpedoLaunchConfig>(entity)
        .unwrap_or_else(|| {
            panic!("freeze_torpedo: torpedo {entity} carries no TorpedoLaunchConfig")
        })
        .0
        .clone();

    let arming = world
        .get::<TorpedoArming>(entity)
        .cloned()
        .unwrap_or_else(|| panic!("freeze_torpedo: torpedo {entity} carries no TorpedoArming"));
    let weave = world
        .get::<TorpedoWeave>(entity)
        .cloned()
        .unwrap_or_else(|| panic!("freeze_torpedo: torpedo {entity} carries no TorpedoWeave"));
    let &TorpedoSteering(steering) = world
        .get::<TorpedoSteering>(entity)
        .unwrap_or_else(|| panic!("freeze_torpedo: torpedo {entity} carries no TorpedoSteering"));

    let cold = world.get::<TorpedoColdLaunch>(entity).copied();
    let ignited = cold.is_none();

    let controller_health =
        part_health::<TorpedoControllerMarker>(world, entity, "a TorpedoControllerMarker child")?;
    let thruster_health =
        part_health::<TorpedoThrusterMarker>(world, entity, "a TorpedoThrusterMarker child")?;

    let tracked = match world.get::<TorpedoTargetEntity>(entity) {
        Some(&TorpedoTargetEntity(target_entity)) => target(target_entity)?,
        None => None,
    };
    let last = world
        .get::<TorpedoTargetPosition>(entity)
        .map(|position| position.0);
    let target_state = match (tracked, last) {
        (Some(target), last) => SavedTorpedoTarget::Tracking { target, last },
        (None, Some(position)) => SavedTorpedoTarget::Frozen(position),
        (None, None) if world.get::<TorpedoTargetChosen>(entity).is_some() => {
            SavedTorpedoTarget::DumbFire
        }
        (None, None) => SavedTorpedoTarget::Unchosen,
    };

    let drive = torpedo_drive(world, entity);
    Ok(FrozenTorpedo {
        config,
        owner,
        section,
        translation: transform.translation,
        rotation: transform.rotation,
        linear,
        angular,
        allegiance: world.get::<Allegiance>(entity).copied(),
        arming,
        cold,
        fuel: world
            .get::<TorpedoFuel>(entity)
            .expect("live torpedo fuel")
            .0,
        target: target_state,
        steering,
        weave,
        ignited,
        controller_health,
        thruster_health,
        thruster_hum: frozen_hum(world, drive),
        thruster_presentation_throttle: world
            .get::<ThrusterPresentationThrottle>(drive)
            .map(|display| display.0)
            .filter(|&throttle| throttle != 0.0),
    })
}

/// The [`TorpedoThrusterMarker`] child of `torpedo`: its drive.
///
/// # Panics
///
/// If `torpedo` has none - [`spawn_torpedo`] always gives it one.
pub fn torpedo_drive(world: &World, torpedo: Entity) -> Entity {
    world
        .get::<Children>(torpedo)
        .into_iter()
        .flatten()
        .copied()
        .find(|&child| world.get::<TorpedoThrusterMarker>(child).is_some())
        .unwrap_or_else(|| panic!("torpedo_drive: torpedo {torpedo} carries no drive"))
}

/// Spawns the thawed torpedo and returns it.
///
/// Carries `Allegiance` when the record had one (via [`spawn_torpedo`], the
/// same conditional insert a live launch uses). Writes [`TorpedoTargetChosen`]
/// for every target state but [`SavedTorpedoTarget::Unchosen`] - a dumb-fire,
/// a tracking lock and a lost-target freeze had each already made that
/// decision live, and leaving it unwritten would let the next targeting pass
/// (filtered on `Without<TorpedoTargetChosen>`, same as a fresh launch)
/// re-target a torpedo whose lock already died. Writes
/// [`TorpedoTargetPosition`] for `Tracking` (when `last` is set) and
/// `Frozen`. Never writes [`TorpedoTargetEntity`]: see this module's doc.
///
/// Writes `record.controller_health`/`record.thruster_health` onto the
/// spawned [`TorpedoControllerMarker`]/[`TorpedoThrusterMarker`] children's
/// [`Health::current`] once [`spawn_torpedo`]'s own spawn commands have
/// landed (a deferred world closure, the same way the railgun section
/// reaches a just-spawned child), replacing the full-HP default
/// [`spawn_torpedo`] gives both from `record.config.projectile_health`. No
/// clamping.
pub fn thaw_torpedo(
    commands: &mut Commands,
    record: &FrozenTorpedo,
    owner: Entity,
    section: Option<Entity>,
) -> Entity {
    let torpedo = spawn_torpedo(
        commands,
        TorpedoLaunch {
            config: &record.config,
            owner,
            section,
            spawner: None,
            translation: record.translation,
            rotation: record.rotation,
            linear: record.linear,
            angular: record.angular,
            allegiance: record.allegiance,
            arming: record.arming.clone(),
            cold: record.cold,
            fuel: record.fuel,
            steering: record.steering,
            weave: record.weave.clone(),
        },
    );

    // The trail starts on the live ignition, and a thaw is no ignition: no
    // sound, flare or light. A torpedo saved with its drive lit gets the
    // emitter here, and lays trail from where it is thawed.
    if record.cold.is_none() {
        commands
            .entity(torpedo)
            .insert(TorpedoTrailEmitter::default());
    }

    let controller_health = record.controller_health;
    let thruster_health = record.thruster_health;
    let thruster_hum = record.thruster_hum;
    let thruster_presentation_throttle = record.thruster_presentation_throttle;
    commands.queue(move |world: &mut World| {
        let Some(children) = world
            .get::<Children>(torpedo)
            .map(|children| children.iter().collect::<Vec<Entity>>())
        else {
            return;
        };
        for child in children {
            if world.get::<TorpedoControllerMarker>(child).is_some() {
                if let Some(mut health) = world.get_mut::<Health>(child) {
                    health.current = controller_health;
                }
            } else if world.get::<TorpedoThrusterMarker>(child).is_some() {
                if let Some(mut health) = world.get_mut::<Health>(child) {
                    health.current = thruster_health;
                }
                if let Some(throttle) = thruster_presentation_throttle {
                    world
                        .entity_mut(child)
                        .insert(ThrusterPresentationThrottle(throttle));
                }
                if let Some(hum) = thruster_hum {
                    world.entity_mut(child).insert(ResumedHum(hum));
                }
            }
        }
    });

    match &record.target {
        SavedTorpedoTarget::Unchosen => {}
        SavedTorpedoTarget::DumbFire => {
            commands.entity(torpedo).insert(TorpedoTargetChosen);
        }
        SavedTorpedoTarget::Tracking { last, .. } => {
            commands.entity(torpedo).insert(TorpedoTargetChosen);
            if let Some(last) = *last {
                commands.entity(torpedo).insert(TorpedoTargetPosition(last));
            }
        }
        SavedTorpedoTarget::Frozen(position) => {
            commands
                .entity(torpedo)
                .insert((TorpedoTargetChosen, TorpedoTargetPosition(*position)));
        }
    }

    torpedo
}
