//! Freeze/thaw of a section's durable runtime state, for a streamed sector
//! that despawns a live ship and later rebuilds it.
//!
//! A freeze reads a section (and the plates and decor bolted to it) straight
//! off the live `World` into a [`FrozenSection`], a value with no `Entity`
//! anywhere in it, so the caller can despawn the body it came from. A thaw
//! applies that value onto a freshly spawned section in the SAME command
//! batch its own spawner builds it in, overriding the fresh (full-health,
//! fully-clad) state the batch would otherwise leave.
//!
//! [`freeze_section`] refuses (returns [`UnsettledBody`]) while a multi-frame
//! destruction process is still running on the section or one of its
//! fixtures - see the function's doc for the exact conditions - so the
//! caller's only job on a refusal is to ask again next frame.

use avian3d::prelude::{
    AngularVelocity, CenterOfMass, Collider, LinearVelocity, NoAutoCenterOfMass, RigidBody,
};
use bevy::prelude::*;
use nova_gameplay::prelude::{
    collider_path, AssetRef, CargoCanister, Cooldown, DerelictDormantMarker, FrozenPhysicsBody,
    Health, HealthZeroMarker, HealthZeroedBy, IntegrityDestroyMarker, IntegrityDisabledMarker,
    ItemDesignId, SavedBodyKey, SavedColliderRef, SavedTargetRef, SectionInactiveMarker,
    TransientFreezeFault, UnsettledBody, WRECKAGE_INTEGRITY_SHARE,
};

use super::{
    ammo::prelude::{SectionAmmo, SectionReload, SuspendedSectionAmmo},
    cargo_intake_section::prelude::CargoIntakeEjectionQueue,
    controller_section::prelude::ControllerSectionRotationInput,
    fixture::prelude::ShedFixtureMarker,
    mining_section::prelude::{MiningEmitter, MiningPulseClock, MiningSectionHeld},
    railgun_section::prelude::RailgunCharge,
    section_animation::prelude::{
        FrozenSectionAnimations, SectionAnimationRigDirty, SectionAnimations,
    },
    shell_shape::prelude::ShellShape,
    shell_skin::{frozen_plate_body, ShipSkinMarker},
    skin_decor::{frozen_decor_body, DecorColliderSize, ShipDecorMarker},
    skin_style::{DecorTintType, ShipStyle},
    thruster_section::{ThrusterPresentationThrottle, ThrusterSectionInput},
    torpedo_section::{TorpedoSectionSpawnerEntity, TorpedoSectionSpawnerFireState},
    turret_section::prelude::{FrozenTurretHinges, FrozenTurretMuzzles, TurretStow},
};
use crate::{
    input::{ai::prelude::AIRailgun, point_defense::prelude::PointDefenseMount},
    ship_audio::prelude::{frozen_hum, ResumedHum},
};

/// `FrozenSection`, `freeze_section`, `thaw_section`, and the shed-fixture
/// transient pair.
pub mod prelude {
    pub use super::{
        freeze_section, freeze_shed_fixture, thaw_section, thaw_shed_fixture, FrozenFixture,
        FrozenSection, FrozenShedFixture, FrozenZeroedByType,
    };
}

/// A fixture still bolted on when its body froze: a skin plate on a section,
/// or a decoration on a plate.
///
/// Recursive: a plate's own `children` is where its frozen decor lives, so
/// one [`FrozenSection::fixtures`] walk captures a whole cladding tree.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenFixture {
    kind: FrozenFixtureKind,
    pose: Transform,
    health: Health,
    children: Vec<FrozenFixture>,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
enum FrozenFixtureKind {
    Plate(ShellShape),
    Decor {
        name: String,
        model: AssetRef<WorldAsset>,
        tint: DecorTintType,
        collider_size: Vec3,
    },
}

/// A section's durable runtime state when its body froze.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenSection {
    health: Health,
    inactive: bool,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    dormant: bool,
    ammo: Option<SectionAmmo>,
    suspended_ammo: Option<SuspendedSectionAmmo>,
    reload: Option<SectionReload>,
    ejection_queue: Option<CargoIntakeEjectionQueue>,
    turret_stow: Option<TurretStow>,
    railgun_charge: Option<RailgunCharge>,
    /// An AI lance's pacing between commits.
    ai_railgun: Option<AIRailgun>,
    /// A torpedo bay's launch cooldown, kept on its spawner.
    bay_cooldown: Option<Cooldown>,
    animations: FrozenSectionAnimations,
    hinges: FrozenTurretHinges,
    /// A turret's muzzle fire cooldowns.
    muzzles: FrozenTurretMuzzles,
    /// A player turret's point-defence ownership and its release grace.
    point_defense: Option<PointDefenseMount>,
    /// A live mining emitter's deploy state, held key and pulse clock.
    mining: Option<FrozenMiningEmitter>,
    /// A thruster's spooled [`ThrusterSectionInput`]: the helm spools the
    /// next tick's throttle from it.
    throttle: Option<f32>,
    /// The plume and hum envelope. Absence means it starts at zero.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    presentation_throttle: Option<f32>,
    /// A controller's commanded attitude, [`ControllerSectionRotationInput`]:
    /// each helm steers the next tick's command from it.
    heading: Option<Quat>,
    /// A thruster's drive hum intensity; `None` while the drive never
    /// burned ([`frozen_hum`]).
    hum: Option<f32>,
    fixtures: Vec<FrozenFixture>,
}

/// A live mining emitter when its section froze.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
struct FrozenMiningEmitter {
    /// [`MiningEmitter::is_deployed`].
    deployed: bool,
    /// [`MiningSectionHeld`]: an AI MINE order holds it while it aims.
    held: bool,
    /// [`MiningPulseClock`]: game seconds to the next pulse; `None` before
    /// the first pulse of a deploy.
    pulse_in: Option<f32>,
}

impl FrozenSection {
    /// Reduce the pool in saves written before severing weakened fragments.
    pub(super) fn cap_wreckage_health(&mut self, intact_health: f32) {
        let wreckage_max = intact_health * WRECKAGE_INTEGRITY_SHARE;
        if self.health.max > wreckage_max {
            self.health.current *= wreckage_max / self.health.max;
            self.health.max = wreckage_max;
        }
    }

    /// Whether this surviving section was working when frozen.
    pub fn working(&self) -> bool {
        !self.inactive && self.health.current > 0.0
    }
    /// Each canister waiting on this section's intake, in ejection order.
    pub fn ejection_canisters(&self) -> impl Iterator<Item = &CargoCanister> {
        self.ejection_queue.iter().flat_map(|queue| queue.0.iter())
    }

    /// Every item id the section holds: its reload's, a suspended reload's
    /// and each waiting ejection canister's. A save checks them against the
    /// loaded item catalog before it writes or opens.
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> {
        let suspended = self
            .suspended_ammo
            .as_ref()
            .and_then(|ammo| ammo.reload.as_ref());
        self.reload
            .iter()
            .chain(suspended)
            .map(|reload| &reload.item)
            .chain(
                self.ejection_canisters()
                    .flat_map(|canister| canister.stacks().map(|(item, _)| item)),
            )
    }
}

/// Whether `entity` is a fixture [`freeze_fixture`]/[`spawn_frozen_fixture`]
/// know how to handle: a skin plate or a piece of decor. Everything else
/// under a section or a plate (render children like `SkinSurfaceMarker`
/// meshes) is re-derived by the dressing observers and is not part of the
/// frozen record.
fn is_fixture(world: &World, entity: Entity) -> bool {
    world.get::<ShipSkinMarker>(entity).is_some() || world.get::<ShipDecorMarker>(entity).is_some()
}

/// Capture `entity` (a plate or a piece of decor) and every fixture bolted
/// onto IT, recursively.
///
/// # Errors
///
/// [`UnsettledBody`] when `entity` carries [`HealthZeroMarker`]: it already
/// hit zero but has not yet been shed (dropped from `ChildOf`) or despawned,
/// a backlog [`fixture`](super::fixture) bounds per frame rather than
/// draining in one tick. Freezing it would carry a dead plate into the thaw
/// instead of letting the shed finish.
///
/// # Panics
///
/// When `entity` is neither a [`ShipSkinMarker`] plate nor a [`ShipDecorMarker`]
/// piece of decor, is missing the `Transform`/`Health` every fixture of
/// either kind carries, or (decor only) is missing [`DecorColliderSize`] -
/// callers only ever reach this through [`is_fixture`]'s filter, so that
/// would mean a fixture body changed shape out from under this module.
fn freeze_fixture(world: &World, entity: Entity) -> Result<FrozenFixture, UnsettledBody> {
    if world.get::<HealthZeroMarker>(entity).is_some() {
        return Err(UnsettledBody {
            reason: "fixture shed backlog: a dead plate or decor not yet despawned",
        });
    }

    let kind = if let Some(ShipSkinMarker(shape)) = world.get::<ShipSkinMarker>(entity) {
        FrozenFixtureKind::Plate(*shape)
    } else if let Some(ShipDecorMarker { model, tint }) = world.get::<ShipDecorMarker>(entity) {
        let Some(name) = world.get::<Name>(entity) else {
            panic!("freeze_fixture: decor {entity:?} carries no Name");
        };
        let Some(DecorColliderSize(collider_size)) = world.get::<DecorColliderSize>(entity) else {
            panic!("freeze_fixture: decor {entity:?} carries no DecorColliderSize");
        };
        FrozenFixtureKind::Decor {
            name: name.as_str().to_string(),
            model: model.clone(),
            tint: *tint,
            collider_size: *collider_size,
        }
    } else {
        panic!("freeze_fixture: entity {entity:?} is neither a skin plate nor a piece of decor");
    };

    let Some(pose) = world.get::<Transform>(entity) else {
        panic!("freeze_fixture: fixture {entity:?} carries no Transform");
    };
    let Some(health) = world.get::<Health>(entity) else {
        panic!("freeze_fixture: fixture {entity:?} carries no Health");
    };

    Ok(FrozenFixture {
        kind,
        pose: *pose,
        health: health.clone(),
        children: freeze_fixtures(world, entity)?,
    })
}

/// Capture every direct fixture child of `parent` (a section or a plate), in
/// child order.
fn freeze_fixtures(world: &World, parent: Entity) -> Result<Vec<FrozenFixture>, UnsettledBody> {
    let Some(children) = world.get::<Children>(parent) else {
        return Ok(Vec::new());
    };
    children
        .iter()
        .filter(|child| is_fixture(world, *child))
        .map(|child| freeze_fixture(world, child))
        .collect()
}

/// Capture `section`'s durable runtime state: its [`Health`], its
/// [`SectionInactiveMarker`] flag, its ammo/reload (or the suspended
/// magazine the unlimited-ammo cheat parked), any queued intake ejections,
/// its turret stow phase, its railgun charge, every animation track's
/// progress and target, its turret hinge angles, its muzzle fire cooldowns,
/// a player turret's point-defence ownership, a mining emitter's deploy
/// state, held key and pulse clock, a thruster's spooled throttle and its
/// drive hum, a controller's commanded attitude, and every fixture still
/// bolted to it.
///
/// Not captured because each re-derives within one frame of a fresh spawn,
/// from state this capture or the design already carries: [`HealthZeroMarker`]
/// and [`IntegrityDisabledMarker`] (both read straight off the restored
/// `Health`), `DamageLevel` (erosion's per-frame read of that same `Health`
/// fraction), and `ConnectedTo` (the integrity graph, rebuilt from link
/// points every spawn batch).
///
/// # Errors
///
/// [`UnsettledBody`] while a multi-frame destruction process has not
/// finished with this section: it carries [`HealthZeroMarker`] (just hit
/// zero, the disable observer has not run yet), [`IntegrityDisabledMarker`]
/// (disabled, awaiting its own destroy-or-shed decision) or
/// [`IntegrityDestroyMarker`] (queued for despawn), or any of its fixtures
/// carries [`HealthZeroMarker`] (see [`freeze_fixture`]). The caller keeps
/// the section live and asks again next frame.
pub fn freeze_section(world: &World, section: Entity) -> Result<FrozenSection, UnsettledBody> {
    if world.get::<HealthZeroMarker>(section).is_some() {
        return Err(UnsettledBody {
            reason: "section at zero health, awaiting its disable observer",
        });
    }
    if world.get::<IntegrityDisabledMarker>(section).is_some() {
        return Err(UnsettledBody {
            reason: "section disabled, awaiting a destroy-or-shed decision",
        });
    }
    if world.get::<IntegrityDestroyMarker>(section).is_some() {
        return Err(UnsettledBody {
            reason: "section queued for destruction",
        });
    }

    let Some(health) = world.get::<Health>(section) else {
        panic!("freeze_section: section {section:?} carries no Health");
    };
    let Some(animations) = world.get::<SectionAnimations>(section) else {
        panic!("freeze_section: section {section:?} carries no SectionAnimations");
    };

    Ok(FrozenSection {
        health: health.clone(),
        inactive: world.get::<SectionInactiveMarker>(section).is_some(),
        dormant: world.get::<DerelictDormantMarker>(section).is_some(),
        ammo: world.get::<SectionAmmo>(section).copied(),
        suspended_ammo: world.get::<SuspendedSectionAmmo>(section).cloned(),
        reload: world.get::<SectionReload>(section).cloned(),
        ejection_queue: world.get::<CargoIntakeEjectionQueue>(section).cloned(),
        turret_stow: world.get::<TurretStow>(section).copied(),
        railgun_charge: world.get::<RailgunCharge>(section).copied(),
        ai_railgun: world.get::<AIRailgun>(section).cloned(),
        bay_cooldown: world
            .get::<TorpedoSectionSpawnerEntity>(section)
            .and_then(|spawner| world.get::<TorpedoSectionSpawnerFireState>(spawner.0))
            .map(|fire| fire.0),
        animations: animations.freeze(),
        hinges: FrozenTurretHinges::freeze(world, section),
        muzzles: FrozenTurretMuzzles::freeze(world, section),
        point_defense: world.get::<PointDefenseMount>(section).copied(),
        mining: world
            .get::<MiningEmitter>(section)
            .map(|emitter| FrozenMiningEmitter {
                deployed: emitter.is_deployed(),
                held: world
                    .get::<MiningSectionHeld>(section)
                    .is_some_and(|held| held.0),
                pulse_in: world.get::<MiningPulseClock>(section).map(|clock| clock.0),
            }),
        throttle: world
            .get::<ThrusterSectionInput>(section)
            .map(|input| input.0),
        presentation_throttle: world
            .get::<ThrusterPresentationThrottle>(section)
            .map(|display| display.0)
            .filter(|&throttle| throttle != 0.0),
        heading: world
            .get::<ControllerSectionRotationInput>(section)
            .map(|input| input.0),
        // The lance's charge loop is not a hum: it is rebuilt from the
        // charge.
        hum: world
            .get::<nova_gameplay::prelude::ThrusterSectionMarker>(section)
            .and_then(|_| frozen_hum(world, section)),
        fixtures: freeze_fixtures(world, section)?,
    })
}

/// Spawn one frozen fixture (and its own frozen children, recursively) as a
/// child of `parent`.
fn spawn_frozen_fixture(parent: &mut ChildSpawnerCommands, frozen: FrozenFixture) {
    let mut spawned = match frozen.kind {
        FrozenFixtureKind::Plate(shape) => {
            parent.spawn(frozen_plate_body(shape, frozen.pose, frozen.health))
        }
        FrozenFixtureKind::Decor {
            name,
            model,
            tint,
            collider_size,
        } => parent.spawn(frozen_decor_body(
            name,
            ShipDecorMarker { model, tint },
            frozen.pose,
            frozen.health,
            collider_size,
        )),
    };
    spawned.with_children(|grandchildren| {
        for child in frozen.children {
            spawn_frozen_fixture(grandchildren, child);
        }
    });
}

/// Apply `frozen` onto `section`, a section entity spawned in the SAME
/// command batch its own spawner built it in: overrides the batch's fresh
/// (full-health, unclad-of-frozen-fixtures) state and spawns every frozen
/// fixture as a child.
///
/// The animation tracks and turret hinges land where they froze, so the
/// restored [`TurretStow`] phase, [`RailgunCharge`] and ejection queue read
/// cue progress that matches them. Each muzzle's fire cooldown has run the
/// time it had, so a thawed turret fires on the cadence it froze on. A
/// mining emitter keeps its deploy state, its held key and its pulse clock,
/// so its beam pulses on the cadence it froze on. A thruster keeps its
/// spooled throttle and a controller its commanded attitude, so the helm
/// steers on from them, not from the hull's attitude. A bay door re-steers from
/// that pose and follows its live trigger.
/// They restore in a queued command, which runs after the spawner's own
/// commands and the observers they fire have built the tracks and the joint
/// tree.
///
/// Ammo, reload, the suspended magazine and the ejection queue are each
/// removed when the frozen record held none, so a cheat or a queue the fresh
/// spawn does not know about never leaks forward; [`SectionInactiveMarker`]
/// is only ever inserted, never removed, because a derelict design's
/// spawn-time inactive flag is a second, independently valid source for it.
pub fn thaw_section(section: &mut EntityCommands, frozen: FrozenSection) {
    section.insert(frozen.health);
    if frozen.dormant {
        section.insert(DerelictDormantMarker);
    }
    if frozen.inactive {
        section.insert(SectionInactiveMarker);
    }
    match frozen.ammo {
        Some(ammo) => section.insert(ammo),
        None => section.remove::<SectionAmmo>(),
    };
    match frozen.reload {
        Some(reload) => section.insert(reload),
        None => section.remove::<SectionReload>(),
    };
    match frozen.suspended_ammo {
        Some(suspended) => section.insert(suspended),
        None => section.remove::<SuspendedSectionAmmo>(),
    };
    match frozen.ejection_queue {
        Some(queue) => section.insert(queue),
        None => section.remove::<CargoIntakeEjectionQueue>(),
    };
    if let Some(stow) = frozen.turret_stow {
        // The stow lift joint is code-built, so no scene ready marks the rig
        // that poses it; the armer queues this resolve on a fresh turret.
        section.insert((stow, SectionAnimationRigDirty));
    }
    if let Some(charge) = frozen.railgun_charge {
        section.insert(charge);
    }
    if let Some(pacing) = frozen.ai_railgun {
        section.insert(pacing);
    }
    if let Some(mount) = frozen.point_defense {
        section.insert(mount);
    }
    if let Some(mining) = frozen.mining {
        section.insert((
            MiningEmitter::thawed(mining.deployed),
            MiningSectionHeld(mining.held),
        ));
        match mining.pulse_in {
            Some(pulse_in) => section.insert(MiningPulseClock(pulse_in)),
            None => section.remove::<MiningPulseClock>(),
        };
    }
    if let Some(throttle) = frozen.throttle {
        section.insert(ThrusterSectionInput(throttle));
    }
    if let Some(throttle) = frozen.presentation_throttle {
        section.insert(ThrusterPresentationThrottle(throttle));
    }
    if let Some(hum) = frozen.hum {
        section.insert(ResumedHum(hum));
    }
    // After the spawn's own seed from the hull's attitude
    // (`insert_controller_section_target`), which ran with the spawn.
    if let Some(heading) = frozen.heading {
        section.insert(ControllerSectionRotationInput(heading));
    }
    let animations = frozen.animations;
    let hinges = frozen.hinges;
    let muzzles = frozen.muzzles;
    let bay_cooldown = frozen.bay_cooldown;
    section.queue(move |mut entity: EntityWorldMut| {
        let Some(mut thawed) = entity.get_mut::<SectionAnimations>() else {
            panic!("thaw_section: section carries no SectionAnimations");
        };
        thawed.thaw(&animations);
        let id = entity.id();
        // The bay's own spawn built its spawner by now, as it froze with one.
        let spawner = bay_cooldown.map(|cooldown| {
            let Some(spawner) = entity.get::<TorpedoSectionSpawnerEntity>() else {
                panic!("thaw_section: a bay frozen with a launch cooldown thawed with no spawner");
            };
            (spawner.0, cooldown)
        });
        entity.world_scope(|world| {
            hinges.thaw(world, id);
            muzzles.thaw(world, id);
            if let Some((spawner, cooldown)) = spawner {
                world
                    .entity_mut(spawner)
                    .insert(TorpedoSectionSpawnerFireState(cooldown));
            }
        });
    });
    section.with_children(|children| {
        for fixture in frozen.fixtures {
            spawn_frozen_fixture(children, fixture);
        }
    });
}

/// A fixture already shed off its ship when its body froze: debris drifting
/// on its own [`TempEntity`](nova_gameplay::prelude::TempEntity) countdown,
/// outside the section/plate tree [`FrozenSection`] walks and with no
/// `ChildOf` of its own.
///
/// `style` is the [`ShipStyle`] the ship wore at the moment this fixture
/// was shed - the durable key a ship names its look by -
/// stamped onto the fixture by `shed_dead_fixtures` (`fixture.rs`) at that
/// moment rather than read here: shedding drops the fixture's only `ChildOf`
/// path to that ancestor, so by the time a save freezes the drifting debris
/// there is no ancestor left to walk.
///
/// Carries no countdown of its own: this fixture's remaining
/// [`TempEntity`] time is kept on the save collector's own
/// `FrozenTransient::lifetime`, the same as a resumed round's.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenShedFixture {
    /// The fixture's own shape, pose and health, and every fixture still
    /// bolted to it (a greeble riding a shed plate).
    pub fixture: FrozenFixture,
    /// The look this fixture's ship wore when it was shed: its style and
    /// faction palette.
    pub style: ShipStyle,
    /// World translation at the moment it froze.
    pub translation: Vec3,
    /// World rotation at the moment it froze.
    pub rotation: Quat,
    /// Linear velocity it was drifting with.
    pub linear: Vec3,
    /// Angular velocity it was tumbling with.
    pub angular: Vec3,
    /// Its body state past pose and velocity: the motion the last step
    /// rounded away, its sleep and its mass. A Load moves the drifting body
    /// on by the same `f32` steps as the world that never exited.
    pub physics: FrozenPhysicsBody,
    /// The pivot `shed_dead_fixtures` gave it: its collider's centre as the
    /// live, world-scaled collider had it, body frame, engine units. A
    /// collider rebuilt from the shape alone rounds it to another ulp.
    pub center_of_mass: Vec3,
    /// The section or plate its [`ShedFixtureMarker`] names, by its body and
    /// the path down to it. `None` when that died before the save: the live
    /// marker then holds a handle that names no entity, and so does the
    /// thawed one.
    pub shed_from: Option<SavedColliderRef>,
    /// What its [`HealthZeroedBy`] names.
    pub zeroed_by: FrozenZeroedByType,
}

/// A shed fixture's [`HealthZeroedBy`] as a save keeps it.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FrozenZeroedByType {
    /// No source: the fixture was zeroed outside a damage event.
    NoSource,
    /// The source died before the save. It thaws to a handle that names no
    /// entity, as the live component held.
    Gone,
    /// The live collider that zeroed it.
    Collider(SavedColliderRef),
}

/// `entity` by its body and the path from that body down to it: the body is
/// the nearest of `entity` and its ancestors with a [`RigidBody`], keyed by
/// `key`. A round has none, and is its own body when the save keeps it as a
/// transient. `Ok(None)` when `entity` is gone.
///
/// # Errors
///
/// [`TransientFreezeFault::NoDurableId`] when `entity` is live under neither
/// a rigid body nor a saved transient, or `key` has no durable key for its
/// body.
fn saved_entity_ref(
    world: &World,
    entity: Entity,
    key: &SavedBodyKey,
) -> Result<Option<SavedColliderRef>, TransientFreezeFault> {
    if world.get_entity(entity).is_err() {
        return Ok(None);
    }
    let mut body = entity;
    while world.get::<RigidBody>(body).is_none() {
        let Some(&ChildOf(parent)) = world.get::<ChildOf>(body) else {
            if let Ok(Some(SavedTargetRef::Transient(_))) = key(body) {
                break;
            }
            return Err(TransientFreezeFault::NoDurableId {
                label: format!("entity {entity}, which hangs off no rigid body"),
            });
        };
        body = parent;
    }
    let Some(saved) = key(body)? else {
        return Ok(None);
    };
    let path = collider_path(world, body, entity).expect("`body` is an ancestor of `entity`");
    Ok(Some(SavedColliderRef { body: saved, path }))
}

/// Capture a shed fixture `entity` drifting on its own: the same fixture
/// shape, pose and health [`freeze_fixture`] captures for a bolted-on one,
/// plus the world pose, the drift it inherited when it came off, the style
/// it was stamped with at shed time, its body physics, the section it came
/// off and what zeroed it, each by the body key `key` gives.
///
/// # Errors
///
/// [`TransientFreezeFault::NoDurableId`] from `key`, or for a live section
/// or source under no rigid body.
///
/// [`TransientFreezeFault::Unsettled`] when one of `entity`'s OWN fixture
/// children (a greeble still bolted to a shed plate) carries
/// [`HealthZeroMarker`] and has not yet been shed in its own right - see
/// [`freeze_fixture`]. `entity` itself is never refused on that marker: once
/// shed, a fixture has no `ChildOf` left to leave, so a dead one would sit at
/// zero health forever and block every later save.
///
/// # Panics
///
/// When `entity` is neither a [`ShipSkinMarker`] plate nor a
/// [`ShipDecorMarker`] piece of decor, or is missing the `Transform`,
/// `Health`, [`ShipStyle`], `LinearVelocity` or `AngularVelocity` every shed
/// fixture carries once `shed_dead_fixtures` has stamped it - callers only
/// ever reach this through the transient classification that reads
/// [`ShedFixtureMarker`] off the same entity, so a missing component means a
/// shed fixture's own bundle changed shape out from under this module.
pub fn freeze_shed_fixture(
    world: &World,
    entity: Entity,
    key: &SavedBodyKey,
) -> Result<FrozenShedFixture, TransientFreezeFault> {
    let kind = if let Some(ShipSkinMarker(shape)) = world.get::<ShipSkinMarker>(entity) {
        FrozenFixtureKind::Plate(*shape)
    } else if let Some(ShipDecorMarker { model, tint }) = world.get::<ShipDecorMarker>(entity) {
        let Some(name) = world.get::<Name>(entity) else {
            panic!("freeze_shed_fixture: decor {entity:?} carries no Name");
        };
        let Some(DecorColliderSize(collider_size)) = world.get::<DecorColliderSize>(entity) else {
            panic!("freeze_shed_fixture: decor {entity:?} carries no DecorColliderSize");
        };
        FrozenFixtureKind::Decor {
            name: name.as_str().to_string(),
            model: model.clone(),
            tint: *tint,
            collider_size: *collider_size,
        }
    } else {
        panic!(
            "freeze_shed_fixture: entity {entity:?} is neither a skin plate nor a piece of decor"
        );
    };

    let Some(pose) = world.get::<Transform>(entity) else {
        panic!("freeze_shed_fixture: shed fixture {entity:?} carries no Transform");
    };
    let Some(health) = world.get::<Health>(entity) else {
        panic!("freeze_shed_fixture: shed fixture {entity:?} carries no Health");
    };
    let Some(style) = world.get::<ShipStyle>(entity) else {
        panic!("freeze_shed_fixture: shed fixture {entity:?} carries no ShipStyle");
    };
    let Some(LinearVelocity(linear)) = world.get::<LinearVelocity>(entity) else {
        panic!("freeze_shed_fixture: shed fixture {entity:?} carries no LinearVelocity");
    };
    let Some(AngularVelocity(angular)) = world.get::<AngularVelocity>(entity) else {
        panic!("freeze_shed_fixture: shed fixture {entity:?} carries no AngularVelocity");
    };
    let Some(CenterOfMass(center_of_mass)) = world.get::<CenterOfMass>(entity) else {
        panic!("freeze_shed_fixture: shed fixture {entity:?} carries no CenterOfMass");
    };
    let Some(&ShedFixtureMarker(shed_from)) = world.get::<ShedFixtureMarker>(entity) else {
        panic!("freeze_shed_fixture: shed fixture {entity:?} carries no ShedFixtureMarker");
    };
    let Some(&HealthZeroedBy(zeroed_by)) = world.get::<HealthZeroedBy>(entity) else {
        panic!("freeze_shed_fixture: shed fixture {entity:?} carries no HealthZeroedBy");
    };
    let zeroed_by = match zeroed_by {
        None => FrozenZeroedByType::NoSource,
        Some(source) => saved_entity_ref(world, source, key)?
            .map_or(FrozenZeroedByType::Gone, FrozenZeroedByType::Collider),
    };

    Ok(FrozenShedFixture {
        fixture: FrozenFixture {
            kind,
            pose: *pose,
            health: health.clone(),
            children: freeze_fixtures(world, entity).map_err(TransientFreezeFault::Unsettled)?,
        },
        style: style.clone(),
        translation: pose.translation,
        rotation: pose.rotation,
        linear: *linear,
        angular: *angular,
        physics: FrozenPhysicsBody::of(world.entity(entity)).unwrap_or_else(|| {
            panic!("freeze_shed_fixture: shed fixture {entity:?} carries no RigidBody")
        }),
        center_of_mass: *center_of_mass,
        shed_from: saved_entity_ref(world, shed_from, key)?,
        zeroed_by,
    })
}

/// Rebuild a shed fixture `record` froze: the same body [`spawn_frozen_fixture`]
/// builds for a bolted-on fixture, with no `ChildOf` and the debris state
/// `shed_dead_fixtures` (`fixture.rs`) gives a freshly shed one - kinematic,
/// pivoted on the collider centre it was shed with, carrying the velocity it drifted
/// with and its saved body physics, and marked spent with [`HealthZeroMarker`]
/// as every shed fixture is (`shed_dead_fixtures` sheds only marked ones), and with no `Collider` left on it or on any greeble it carries
/// (`docs/sections.md` says why shed debris is untouchable).
///
/// [`ShipStyle`] rides in the SAME initial bundle as the plate or decor
/// marker, not a later `insert`: the `Add` observer that dresses a plate
/// fires the moment its marker lands, and a thawed fixture has no ancestor to
/// walk, so the style has to already be there for it to find.
///
/// Carries no [`TempEntity`](nova_gameplay::prelude::TempEntity) countdown: a
/// save collector inserts one from its own `FrozenTransient::lifetime` once
/// every transient's refs have resolved, the same as it does for a resumed
/// round. Its [`ShedFixtureMarker`] and [`HealthZeroedBy`] name no entity
/// until the collector resolves the record's `shed_from` and `zeroed_by`,
/// after every saved transient is spawned: either can name another one.
pub fn thaw_shed_fixture(commands: &mut Commands, record: &FrozenShedFixture) -> Entity {
    // The scale is the one the shed's world pose decomposed to, a hair off
    // 1.0 on some axes; the world that never exited draws the plate with it.
    let pose = Transform::from_translation(record.translation)
        .with_rotation(record.rotation)
        .with_scale(record.fixture.pose.scale);
    let style = record.style.clone();
    let mut entity = match &record.fixture.kind {
        FrozenFixtureKind::Plate(shape) => commands.spawn((
            frozen_plate_body(*shape, pose, record.fixture.health.clone()),
            style,
            ShedFixtureMarker(Entity::PLACEHOLDER),
            HealthZeroMarker,
            RigidBody::Kinematic,
            NoAutoCenterOfMass,
            LinearVelocity(record.linear),
            AngularVelocity(record.angular),
        )),
        FrozenFixtureKind::Decor {
            name,
            model,
            tint,
            collider_size,
        } => commands.spawn((
            frozen_decor_body(
                name.clone(),
                ShipDecorMarker {
                    model: model.clone(),
                    tint: *tint,
                },
                pose,
                record.fixture.health.clone(),
                *collider_size,
            ),
            style,
            ShedFixtureMarker(Entity::PLACEHOLDER),
            HealthZeroMarker,
            RigidBody::Kinematic,
            NoAutoCenterOfMass,
            LinearVelocity(record.linear),
            AngularVelocity(record.angular),
        )),
    };
    let children = record.fixture.children.clone();
    entity.with_children(|spawned| {
        for child in children {
            spawn_frozen_fixture(spawned, child);
        }
    });
    // Queued after `with_children` so the greebles exist when the walk below
    // strips their colliders.
    let (physics, center) = (record.physics, record.center_of_mass);
    entity.queue(move |mut entity: EntityWorldMut| {
        entity.insert(CenterOfMass(center)).remove::<Collider>();
        let mut greebles: Vec<Entity> = entity
            .get::<Children>()
            .map(|children| children.iter().collect())
            .unwrap_or_default();
        entity.world_scope(|world| {
            while let Some(node) = greebles.pop() {
                let mut node = world.entity_mut(node);
                node.remove::<Collider>();
                if let Some(children) = node.get::<Children>() {
                    greebles.extend(children.iter());
                }
            }
        });
    });
    // After the collider is gone: the saved mass replaces the one avian
    // weighs from the bundle, which the world that never exited weighed
    // while the fixture still hung off its section.
    entity.queue(physics.thaw());
    entity.id()
}

#[cfg(all(test, feature = "serde"))]
mod tests {
    use super::*;

    /// A frozen plate's collider rebuilds from the `ShellShape` it carries,
    /// and a frozen decoration's rebuilds from the `DecorColliderSize` riding
    /// beside it - neither carries avian's own `Collider` across the freeze,
    /// since that type has no serde impl - and both land with the exact
    /// bounds they had before the freeze. The authored collider size itself
    /// also survives the RON round trip unchanged.
    #[test]
    fn a_frozen_plate_and_decor_thaw_with_the_colliders_they_froze_with() {
        use avian3d::prelude::{Collider, SimpleCollider};

        use crate::sections::{
            shell_shape::prelude::{ShellEdgeType, FULL},
            shell_skin::{plate_body, SkinPlate},
            skin_decor::decor_body,
            skin_style::StyleFixtureConfig,
        };

        let mut world = World::new();
        let section = world.spawn(Name::new("section")).id();

        let shape = ShellShape::new(FULL, [FULL; 4], [ShellEdgeType::Plain; 4], [FULL; 4])
            .expect("a legal shape");
        let plate = SkinPlate {
            cell: IVec3::ZERO,
            anchor: IVec3::NEG_Y,
            shape,
            rotation: Quat::IDENTITY,
        };
        let plate_entity = world
            .spawn((plate_body(&plate, Transform::IDENTITY), ChildOf(section)))
            .id();

        let collider_size = Vec3::new(0.3, 1.25, 0.7);
        let fixture = StyleFixtureConfig {
            id: "greeble".to_string(),
            model: AssetRef::from("self://gltf/greebles/placeholder_block.glb#Scene0".to_string()),
            health: 10.0,
            collider: collider_size,
            tint: DecorTintType::Baked,
        };
        let decor_entity = world
            .spawn((
                decor_body(&fixture, Transform::IDENTITY),
                ChildOf(plate_entity),
            ))
            .id();

        let original_plate_aabb = world
            .get::<Collider>(plate_entity)
            .expect("a plate carries a collider")
            .aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
        let original_decor_aabb = world
            .get::<Collider>(decor_entity)
            .expect("a decoration carries a collider")
            .aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);

        let frozen = freeze_fixtures(&world, section).expect("a settled plate and decor freeze");
        let written = ron::to_string(&frozen).expect("a frozen fixture serializes");
        let frozen: Vec<FrozenFixture> = ron::from_str(&written).expect("and parses back");

        let thaw_root = world.spawn_empty().id();
        let mut commands = world.commands();
        commands.entity(thaw_root).with_children(|children| {
            for fixture in frozen {
                spawn_frozen_fixture(children, fixture);
            }
        });
        world.flush();

        let thawed_plate = world
            .get::<Children>(thaw_root)
            .expect("the plate thawed back as a child of the root")
            .iter()
            .find(|&entity| world.get::<ShipSkinMarker>(entity).is_some())
            .expect("a thawed plate among the root's children");
        let thawed_decor = world
            .get::<Children>(thawed_plate)
            .expect("the decoration thawed back as a child of the plate")
            .iter()
            .next()
            .expect("the plate's one thawed decoration");

        assert_eq!(
            world
                .get::<DecorColliderSize>(thawed_decor)
                .expect("the thawed decoration carries its collider size"),
            &DecorColliderSize(collider_size),
            "the authored collider size did not survive the freeze/thaw round trip",
        );

        let thawed_plate_aabb = world
            .get::<Collider>(thawed_plate)
            .expect("the thawed plate carries a collider")
            .aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
        assert_eq!(thawed_plate_aabb.min, original_plate_aabb.min);
        assert_eq!(thawed_plate_aabb.max, original_plate_aabb.max);

        let thawed_decor_aabb = world
            .get::<Collider>(thawed_decor)
            .expect("the thawed decoration carries a collider")
            .aabb(Vec3::ZERO, Quat::IDENTITY, 0.0);
        assert_eq!(thawed_decor_aabb.min, original_decor_aabb.min);
        assert_eq!(thawed_decor_aabb.max, original_decor_aabb.max);
    }

    /// A plate (with a greeble bolted on) and a piece of decor shed off a
    /// STYLED ship through the real `shed_dead_fixtures` path, each saved and
    /// brought back, must keep the art they wore, the countdown they were
    /// partway through, and the pose they drifted to, come back as
    /// untouchable as they left - and each must freeze back to exactly the
    /// record it thawed from.
    #[test]
    fn a_resumed_shed_fixture_keeps_its_art_style_and_grace() {
        use bevy::time::TimeUpdateStrategy;
        use bevy_rand::prelude::{EntropyPlugin, WyRand};
        use nova_events::prelude::EntityId;
        use nova_gameplay::prelude::{
            resumed_lifetime, HealthApplyDamage, NovaHealthPlugin, SavedBodyRef, SavedLifetime,
            SavedPathStep, SavedTargetRef, TempEntityPlugin,
        };

        use crate::sections::{
            shell_shape::prelude::{ShellEdgeType, FULL},
            shell_skin::{plate_body, ShipSkinPlugin, SkinPlate},
            skin_decor::decor_body,
            skin_style::{
                GameStyles, ShipStyleConfig, StyleFixtureConfig, StylePalette, SurfaceFinish,
            },
        };

        let mut app = App::new();
        app.add_plugins((
            MinimalPlugins,
            bevy::asset::AssetPlugin::default(),
            TransformPlugin,
            NovaHealthPlugin,
            TempEntityPlugin,
            EntropyPlugin::<WyRand>::with_seed(11u64.to_ne_bytes()),
        ));
        app.init_asset::<Mesh>();
        app.init_asset::<StandardMaterial>();
        app.init_asset::<WorldAsset>();
        app.add_plugins(ShipSkinPlugin { render: true });

        // A distinctive finish neither `ShellSurface::colour()` default ever
        // produces, so finding it on the thawed plate's material proves the
        // STYLE was read, not the built-in look.
        let dyed = SurfaceFinish {
            color: Color::srgb(0.9, 0.2, 0.05),
            roughness: 0.4,
            metallic: 0.8,
        };
        app.insert_resource(GameStyles::new(
            vec![ShipStyleConfig {
                id: "raider".to_string(),
                name: "Raider".to_string(),
                palette: StylePalette {
                    top: dyed.clone(),
                    wall: dyed.clone(),
                },
                fixtures: Vec::new(),
                greeble_rules: default(),
            }],
            Vec::new(),
        ));

        let ship = app
            .world_mut()
            .spawn((
                Name::new("ship"),
                EntityId::new("ship"),
                RigidBody::Static,
                ShipStyle::plain("raider"),
            ))
            .id();
        let section = app
            .world_mut()
            .spawn((EntityId::new("hull"), ChildOf(ship)))
            .id();

        let shape = ShellShape::new(FULL, [FULL; 4], [ShellEdgeType::Plain; 4], [FULL; 4])
            .expect("a legal shape");
        let plate = SkinPlate {
            cell: IVec3::ZERO,
            anchor: IVec3::NEG_Y,
            shape,
            rotation: Quat::IDENTITY,
        };
        let plate_pose = Transform::from_translation(Vec3::new(1.0, 2.0, 3.0));
        let plate_entity = app
            .world_mut()
            .spawn((plate_body(&plate, plate_pose), ChildOf(section)))
            .id();

        let decor_collider = Vec3::new(0.3, 1.25, 0.7);
        let decor_cfg = StyleFixtureConfig {
            id: "greeble".to_string(),
            model: AssetRef::from("self://gltf/greebles/placeholder_block.glb#Scene0".to_string()),
            health: 10.0,
            collider: decor_collider,
            tint: DecorTintType::Baked,
        };
        let decor_pose = Transform::from_translation(Vec3::new(4.0, 5.0, 6.0));
        let decor_entity = app
            .world_mut()
            .spawn((decor_body(&decor_cfg, decor_pose), ChildOf(section)))
            .id();
        app.world_mut().spawn((
            decor_body(&decor_cfg, Transform::from_xyz(0.0, 0.5, 0.0)),
            ChildOf(plate_entity),
        ));

        // Fixed-step timing, as `fixture`'s own shed rig uses: the first
        // `ManualDuration` frame has a zero delta, so the warm-up update below
        // is what lets the SECOND one - the kill - run exactly one tick.
        let timestep = app.world().resource::<Time<Fixed>>().timestep();
        app.insert_resource(TimeUpdateStrategy::ManualDuration(timestep));
        app.update();

        // A round has no rigid body, and one that goes through a fixture flies
        // on. The save keeps it as a transient of its own.
        let round = app.world_mut().spawn_empty().id();
        for (entity, source) in [(plate_entity, None), (decor_entity, Some(round))] {
            app.world_mut().trigger(HealthApplyDamage {
                entity,
                source,
                amount: 1000.0,
            });
        }
        app.update();

        assert!(
            app.world().get::<ChildOf>(plate_entity).is_none(),
            "the real shed path must drop the plate's ChildOf"
        );
        assert!(
            app.world().get::<ChildOf>(decor_entity).is_none(),
            "the real shed path must drop the decoration's ChildOf"
        );

        let plate_pose_before = *app.world().get::<Transform>(plate_entity).unwrap();
        let plate_center_before = *app
            .world()
            .get::<CenterOfMass>(plate_entity)
            .expect("a shed plate pivots on its collider's centre");
        let decor_pose_before = *app.world().get::<Transform>(decor_entity).unwrap();
        let plate_lifetime_before = SavedLifetime::of(app.world(), plate_entity)
            .expect("a shed fixture is a TempEntity the moment it sheds");
        let decor_lifetime_before = SavedLifetime::of(app.world(), decor_entity)
            .expect("a shed fixture is a TempEntity the moment it sheds");

        // The save's key for a body: this rig's one round, and its one ship by
        // its id.
        let key = |body: Entity| {
            if body == round {
                return Ok(Some(SavedTargetRef::Transient(7)));
            }
            Ok(Some(SavedTargetRef::Body(SavedBodyRef(
                app.world()
                    .get::<EntityId>(body)
                    .expect("the rig's one body is the ship")
                    .clone(),
            ))))
        };
        let frozen_plate = {
            let written = ron::to_string(
                &freeze_shed_fixture(app.world(), plate_entity, &key)
                    .expect("a freshly shed plate is always settled"),
            )
            .expect("a frozen shed plate serializes");
            ron::from_str::<FrozenShedFixture>(&written).expect("and parses back")
        };
        let frozen_decor = {
            let written = ron::to_string(
                &freeze_shed_fixture(app.world(), decor_entity, &key)
                    .expect("a freshly shed decoration is always settled"),
            )
            .expect("a frozen shed decoration serializes");
            ron::from_str::<FrozenShedFixture>(&written).expect("and parses back")
        };

        app.world_mut().despawn(plate_entity);
        app.world_mut().despawn(decor_entity);

        // The collector carries no countdown on the frozen body itself: it
        // inserts one from its own `FrozenTransient::lifetime` after the
        // thaw, the same as it does for every other resumed transient.
        let thawed_plate = {
            let mut commands = app.world_mut().commands();
            let entity = thaw_shed_fixture(&mut commands, &frozen_plate);
            commands
                .entity(entity)
                .insert(resumed_lifetime(plate_lifetime_before));
            entity
        };
        app.world_mut().flush();
        let thawed_decor = {
            let mut commands = app.world_mut().commands();
            let entity = thaw_shed_fixture(&mut commands, &frozen_decor);
            commands
                .entity(entity)
                .insert(resumed_lifetime(decor_lifetime_before));
            entity
        };
        app.world_mut().flush();

        // Collider: a live shed fixture is debris with no collider on itself
        // or its greebles (`docs/sections.md`), and a thawed one must match.
        assert_eq!(frozen_plate.fixture.children.len(), 1);
        for thawed in [thawed_plate, thawed_decor] {
            let mut subtree = vec![thawed];
            while let Some(node) = subtree.pop() {
                assert!(
                    app.world().get::<Collider>(node).is_none(),
                    "thawed shed debris {node} must carry no Collider"
                );
                if let Some(children) = app.world().get::<Children>(node) {
                    subtree.extend(children.iter());
                }
            }
        }
        assert_eq!(
            app.world().get::<CenterOfMass>(thawed_plate),
            Some(&plate_center_before)
        );
        assert_eq!(
            app.world()
                .get::<DecorColliderSize>(thawed_decor)
                .expect("the thawed decoration carries its collider size"),
            &DecorColliderSize(decor_collider),
        );

        // Material: one of the thawed plate's dressed surfaces (top and wall
        // both dyed the same in this style; the floor keeps the engine's own
        // finish regardless of style, same as the original plate's floor
        // surface) wears the style's dye - proof the stamped `ShipStyle` was
        // there for `dress_skin_plate` to find on an ancestor-less entity.
        let materials = app.world().resource::<Assets<StandardMaterial>>();
        let wears_the_dye = app
            .world()
            .get::<Children>(thawed_plate)
            .expect("the thawed plate was dressed with surface children")
            .iter()
            .any(|child| {
                app.world()
                    .get::<MeshMaterial3d<StandardMaterial>>(child)
                    .and_then(|material| materials.get(&material.0))
                    .is_some_and(|material| material.base_color == dyed.color)
            });
        assert!(
            wears_the_dye,
            "a thawed plate with a stamped ShipStyle must dress at least one \
             surface in that style's colour"
        );

        // Lifetime and pose: the countdown a resumed transient is given
        // back, and where it was standing, both survive the RON round trip
        // unchanged.
        assert_eq!(
            SavedLifetime::of(app.world(), thawed_plate)
                .expect("the thawed plate carries its resumed countdown"),
            plate_lifetime_before
        );
        assert_eq!(
            SavedLifetime::of(app.world(), thawed_decor)
                .expect("the thawed decoration carries its resumed countdown"),
            decor_lifetime_before
        );
        assert_eq!(
            app.world().get::<Transform>(thawed_plate).unwrap(),
            &plate_pose_before
        );
        assert_eq!(
            app.world().get::<Transform>(thawed_decor).unwrap(),
            &decor_pose_before
        );

        // The record names the section by its ship and id, and the round by its
        // place among the saved transients. The thaw leaves the marker naming no entity
        // for the save collector to resolve.
        for frozen in [&frozen_plate, &frozen_decor] {
            let shed_from = frozen.shed_from.as_ref().expect("the section is live");
            assert!(
                matches!(&shed_from.body, SavedTargetRef::Body(SavedBodyRef(id)) if id.0 == "ship")
                    && matches!(&shed_from.path[..], [SavedPathStep::Id(id)] if id.0 == "hull"),
                "the shed record names its section by the ship and section ids: {shed_from:?}"
            );
        }
        assert!(matches!(
            frozen_plate.zeroed_by,
            FrozenZeroedByType::NoSource
        ));
        assert!(
            matches!(
                &frozen_decor.zeroed_by,
                FrozenZeroedByType::Collider(SavedColliderRef {
                    body: SavedTargetRef::Transient(7),
                    path,
                }) if path.is_empty()
            ),
            "the shed record names the round: {:?}",
            frozen_decor.zeroed_by
        );
        assert_eq!(
            app.world()
                .get::<ShedFixtureMarker>(thawed_plate)
                .unwrap()
                .0,
            Entity::PLACEHOLDER
        );
        assert_eq!(
            app.world()
                .get::<ShedFixtureMarker>(thawed_decor)
                .unwrap()
                .0,
            Entity::PLACEHOLDER
        );
        for thawed in [thawed_plate, thawed_decor] {
            assert!(
                app.world().get::<HealthZeroMarker>(thawed).is_some(),
                "a thawed shed fixture is spent, as the shed one was"
            );
        }

        // A resumed shed fixture, its marker resolved as the collector
        // resolves it, is saved again by the next save: it freezes back to
        // exactly the record it thawed from.
        for (thawed, source) in [(thawed_plate, None), (thawed_decor, Some(round))] {
            app.world_mut()
                .entity_mut(thawed)
                .insert((ShedFixtureMarker(section), HealthZeroedBy(source)));
        }
        let key = |body: Entity| {
            if body == round {
                return Ok(Some(SavedTargetRef::Transient(7)));
            }
            Ok(Some(SavedTargetRef::Body(SavedBodyRef(
                app.world()
                    .get::<EntityId>(body)
                    .expect("the rig's one body is the ship")
                    .clone(),
            ))))
        };
        for (thawed, frozen) in [(thawed_plate, &frozen_plate), (thawed_decor, &frozen_decor)] {
            assert_eq!(
                ron::to_string(
                    &freeze_shed_fixture(app.world(), thawed, &key)
                        .expect("a resumed shed fixture is settled"),
                )
                .expect("a re-frozen shed fixture serializes"),
                ron::to_string(frozen).expect("a frozen shed fixture serializes"),
            );
        }
    }
}
