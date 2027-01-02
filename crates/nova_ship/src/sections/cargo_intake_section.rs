//! The cargo intake section: an accordion door that takes in drifting cargo
//! canisters and drops the player's jettisoned stock.
//!
//! Each live intake owns a trigger: a detached static avian [`Sensor`] box
//! that fills the capture gap in front of the authored collider's local -Z
//! face ([`cargo_intake_face`]), `aperture_width` by `aperture_height` across
//! it. It is not a child collider of the ship: hulls have no collision layer
//! of their own, so a sensor in the ship's compound would join it for mass,
//! bullets, locks and overlap reads. Weapons and sight lines already pass through every
//! `Sensor`. The fixed pass writes the trigger's pose from the ship's
//! physics pose before physics steps, so a take reads the pose the step
//! detects with, and again after avian's writeback, so the step ends with the
//! trigger on the ship's new pose. The trigger carries
//! `TransformInterpolation`, as a ship root does, so both ease between the
//! same two step poses and the rendered trigger stays on the rendered door
//! face. The intake's despawn takes the trigger with it.
//!
//! - reach: the canister centre is in front of the face and within
//!   `pull_range` of its centre ([`CargoPickupPair::in_reach`]). The door,
//!   the pull and the HUD's canister label and pickup line read this one
//!   rule.
//! - door: a canister in reach with at least one whole item that fits the
//!   hold's free mass, and that the intake did not drop, or a waiting drop,
//!   opens the door.
//! - take: an avian contact point has nonnegative penetration into the
//!   trigger. Speculative separated contacts do not count. Speed, rotation
//!   and the door play no part. The report is one physics step old, and a
//!   canister that closes on the face ends its step against the face, inside
//!   the trigger, so a fast head-on canister is still reported.
//! - pull: a tractor beam on a canister in reach with at least one whole
//!   item that fits the hold's free mass after this pass's takes, from the
//!   tick it comes in reach. Each fixed tick it steers the canister's
//!   velocity relative to the intake toward `pull_speed` straight at the
//!   trigger centre, slowed near the centre so it stops there, and changes
//!   it by at most [`CARGO_BEAM_ACCELERATION`] times the tick. The same
//!   bound drags off any other relative drift, so the canister converges
//!   without overshoot; a ship that pulls away faster leaves it behind, out
//!   of reach, where the beam lets it go on its last velocity. Its spin is
//!   kept. A pulled canister is on [`CARGO_BEAM_LAYER`] and touches only the
//!   triggers, so it passes through any hull on its way and pushes none; a
//!   canister the beam lets go is back on the default layer and collides
//!   again. The door does not gate the pull: the door starts to open on the
//!   same tick, and a canister that reaches the trigger before the door is
//!   open is taken through the shut door, as any take is. A remainder the
//!   hold has no room for is no longer pulled. A canister in reach of two
//!   intakes goes to the nearer face centre, then the first intake by ship and
//!   section id. A
//!   canister the intake dropped carries [`CargoCanisterJettisoned`] and is
//!   not pulled until it is out of every intake's `pull_range`.
//!
//! The same fixed pass publishes [`CargoPickupReadiness`] for every live
//! intake/canister pair, including canisters out of reach. Each pair's
//! `ready` flag is the take decision and its `in_reach` flag the reach. A pair carries no pose: the pass reads
//! raw fixed-tick poses, so a reader on the render clock recomputes the face
//! with [`cargo_intake_face`] from rendered poses. A zero-health canister is
//! destroyed rather than offered to the intake or shown as a pickup
//! candidate.
//!
//! A take moves every whole item that fits the hold's free mass into the
//! ship's [`ShipInventory`] by [`CargoCanister::take_fitting`], so a full
//! hold takes nothing. The rest stays in the same canister entity with the
//! same [`CargoCanisterRuntimeId`]; an emptied canister is despawned. A
//! canister in two triggers goes to the first intake by ship and section id,
//! and the next intake sees only what is left. Each intake takes from
//! canisters in runtime id order.
//! A jettison waits on the intake in a [`CargoIntakeEjectionQueue`]. The
//! intake drops the front canister once its door is fully open and no
//! canister is near the birth point, so the next waits until the last drifts
//! clear. The canister is born through `Commands` with its near side past
//! the trigger, moving away, so it is taken back only if it turns and enters
//! the trigger again.
//!
//! The door, the drop and the take each trigger an event
//! ([`CargoIntakeDoorMoved`], [`CargoCanisterEjected`],
//! [`CargoCanisterTaken`]) that the ship's audio voices.

use std::collections::VecDeque;

use avian3d::prelude::*;
use bevy::prelude::*;
use bevy_transform_interpolation::{RotationEasingState, TranslationEasingState};
use nova_events::{prelude::EntityId, units::prelude::*};
use nova_gameplay::{asset_ref::AssetRef, prelude::*, transient_light::prelude::LightFlash};

use super::local_pose_in_root;
use crate::{physics::prelude::rigid_body_point_velocity, prelude::*};

/// The `cargo_intake_section` spawners, its face helper, config, marker,
/// ejection queue, events, the canister bundle and
/// `CargoIntakeSectionPlugin` with `CargoIntakeSystems`.
pub mod prelude {
    pub use super::{
        cargo_canister, cargo_intake_face, cargo_intake_of_trigger, cargo_intake_section,
        cargo_intake_trigger_of, freeze_canister, preview_cargo_intake_section, thaw_canister,
        CargoCanisterEjected, CargoCanisterJettisoned, CargoCanisterTaken, CargoIntakeDoorMoved,
        CargoIntakeEjectionQueue, CargoIntakeSectionConfig, CargoIntakeSectionConfigHelper,
        CargoIntakeSectionMarker, CargoIntakeSectionPlugin, CargoIntakeSystems, CargoPickupPair,
        CargoPickupReadiness, FrozenCanister, TakenStack, CARGO_CANISTER_SIZE,
    };
}

/// The canister body's full side lengths in world units (10 m each): long
/// axis X. Measured off `cargo_canister_cuboid.glb`, whose end caps are the
/// widest part.
pub const CARGO_CANISTER_SIZE: Vec3 = Vec3::new(0.94, 0.58, 0.58);

/// How far past the trigger a fresh canister's near side is born, in world
/// units, so the drop starts outside it.
const CARGO_CANISTER_CLEARANCE: f32 = 0.05;

/// The most a pull changes a canister's velocity relative to its intake in
/// one second: the beam's strength. Under any ship's flat-out acceleration,
/// so a ship that pulls away faster leaves the canister behind; at 8 m/s a
/// pull is up to speed in 2 s.
pub const CARGO_BEAM_ACCELERATION: MetersPerSecondSquared = MetersPerSecondSquared(4.0);

/// The collision layer of a canister in an intake's beam. Nothing else is a
/// member of it but the intake triggers, so a pulled canister passes through
/// hulls, rocks, rounds and other canisters and touches only a trigger.
const CARGO_BEAM_LAYER: u32 = 1 << 1;

/// A canister in a beam: in and filtering only [`CARGO_BEAM_LAYER`].
const CARGO_BEAM_LAYERS: CollisionLayers =
    CollisionLayers::from_bits(CARGO_BEAM_LAYER, CARGO_BEAM_LAYER);

/// A trigger: on the default layer every other body is on, for free
/// canisters, and on [`CARGO_BEAM_LAYER`], for pulled ones.
const CARGO_INTAKE_TRIGGER_LAYERS: CollisionLayers =
    CollisionLayers::from_bits(LayerMask::DEFAULT.0 | CARGO_BEAM_LAYER, LayerMask::ALL.0);

/// Authorable config for a cargo intake section. Every field is required.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct CargoIntakeSectionConfig {
    /// The intake's scene: the frame and the `intake_slat_` nodes the
    /// `IntakeDoor` track folds.
    #[reflect(ignore)]
    pub render_mesh: AssetRef<WorldAsset>,
    /// Optional transform applied to the render mesh only (never the collider
    /// the volumes stand on).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub render_mesh_transform: Option<RenderMeshTransform>,
    /// The scene of each canister this intake drops.
    pub canister_mesh: AssetRef<WorldAsset>,
    /// The door servo, played on both edges of its travel.
    pub door_sound: AssetRef<AudioSource>,
    /// Played as a canister leaves the door.
    pub eject_sound: AssetRef<AudioSource>,
    /// Played as a canister is taken into the hold.
    pub take_sound: AssetRef<AudioSource>,
    /// The trigger's depth out from the face plane. Less than `pull_range`.
    pub capture_gap: Meters,
    /// The trigger's width: the clear opening across the face, along the
    /// section's local X, with the door fully open.
    pub aperture_width: Meters,
    /// The trigger's height: the clear opening along the section's local Y.
    pub aperture_height: Meters,
    /// The speed a dropped canister leaves the face at, relative to the
    /// intake's own point velocity.
    pub eject_speed: MetersPerSecond,
    /// The intake's reach: how far from the face centre a canister in front
    /// of the face is pulled to the trigger, opens the door, and shows its
    /// label and pickup line. More than `capture_gap`.
    pub pull_range: Meters,
    /// The top speed the beam pulls a canister at toward the trigger,
    /// relative to the intake's own point velocity. The beam reaches it at
    /// [`CARGO_BEAM_ACCELERATION`].
    pub pull_speed: MetersPerSecond,
}

/// Tags a live or previewed cargo intake.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct CargoIntakeSectionMarker;

/// The intake's full config, kept on the section entity. Read-only via
/// `Deref`.
#[derive(Component, Clone, Debug, Deref, Reflect)]
pub struct CargoIntakeSectionConfigHelper(CargoIntakeSectionConfig);

/// Jettisoned canisters that wait on the intake for the door, dropped front
/// first. Already removed from the ship's inventory: they share the intake's
/// fate, as the inventory shares the ship's. Never empty: the intake removes
/// the queue as it drops the last canister.
#[derive(Component, Clone, Debug, PartialEq, Eq, Reflect)]
#[reflect(Component)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct CargoIntakeEjectionQueue(pub VecDeque<CargoCanister>);

/// On a canister an intake dropped: no intake pulls it or opens its door for
/// it. The pull removes it
/// once the canister centre is beyond every live intake's `pull_range`, so a
/// drop leaves its ship and can be pulled back in only after it was clear.
/// A take on contact still works. Saved as [`FrozenCanister`]'s `jettisoned`.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct CargoCanisterJettisoned;

/// An intake's door started to move: the change of its target, not of its
/// progress, as the torpedo bay's iris reports.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct CargoIntakeDoorMoved {
    /// The intake whose door moved.
    pub entity: Entity,
    /// True when the door is folding open, false when it is closing.
    pub opening: bool,
}

/// An intake dropped a canister.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct CargoCanisterEjected {
    /// The intake the canister left through.
    pub entity: Entity,
}

/// One stack a take moved into the hold.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TakenStack {
    /// The item taken.
    pub item: ItemDesignId,
    /// How many of it this take moved; never zero.
    pub count: u32,
    /// The ship's count of this item immediately after this transfer.
    pub hold_total: u32,
}

/// An intake took at least one item from a canister into its ship's hold.
#[derive(EntityEvent, Clone, Debug)]
pub struct CargoCanisterTaken {
    /// The intake that took it.
    pub entity: Entity,
    /// What came aboard, one entry per stack, in catalog id order. A take
    /// the hold's room cut short lists only what it moved.
    pub stacks: Vec<TakenStack>,
}

/// The last fixed intake pass's live intake/canister pairs. An absent pair is
/// not ready; preview and inactive intakes never publish pairs.
#[derive(Resource, Default, Debug)]
pub struct CargoPickupReadiness {
    /// Pairs ordered by ship id, intake section id, and canister runtime id.
    pub pairs: Vec<CargoPickupPair>,
}

/// One candidate measured by the same fixed pass that decides a take.
#[derive(Clone, Copy, Debug)]
pub struct CargoPickupPair {
    /// Ship carrying the intake.
    pub ship: Entity,
    /// Live intake section.
    pub intake: Entity,
    /// Live canister candidate, including candidates out of reach.
    pub canister: Entity,
    /// True when the canister centre is in this intake's reach: in front of
    /// its face and within `pull_range` of the face centre, on this pass's
    /// poses.
    pub in_reach: bool,
    /// True exactly when this pass takes at least one item of this candidate
    /// through this intake.
    pub ready: bool,
}

/// On an intake's trigger: the intake that owns it.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(opaque, Debug)]
#[relationship(relationship_target = CargoIntakeTrigger)]
struct CargoIntakeTriggerOf(Entity);

/// On a live intake: its trigger, despawned with the intake.
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[reflect(opaque, Debug)]
#[relationship_target(relationship = CargoIntakeTriggerOf, linked_spawn)]
struct CargoIntakeTrigger(Entity);

/// The live intake whose trigger `trigger` is. A trigger has no durable id;
/// a save names it by its intake.
pub fn cargo_intake_of_trigger(world: &World, trigger: Entity) -> Option<Entity> {
    world
        .get::<CargoIntakeTriggerOf>(trigger)
        .map(|&CargoIntakeTriggerOf(intake)| intake)
}

/// The trigger of the live intake `intake`, once it is spawned.
pub fn cargo_intake_trigger_of(world: &World, intake: Entity) -> Option<Entity> {
    world
        .get::<CargoIntakeTrigger>(intake)
        .map(|&CargoIntakeTrigger(trigger)| trigger)
}

#[derive(Component, Clone, Debug, Deref, Reflect)]
struct CargoIntakeSectionRenderMesh(#[reflect(ignore)] AssetRef<WorldAsset>);

#[derive(Component, Clone, Debug, Deref, Reflect)]
struct CargoCanisterRenderMesh(#[reflect(ignore)] AssetRef<WorldAsset>);

/// A live cargo intake.
pub fn cargo_intake_section(config: CargoIntakeSectionConfig) -> impl Bundle {
    trace!("cargo_intake_section: config {:?}", config);

    preview_cargo_intake_section(config)
}

/// The render-only half of an intake, for editor views. The runtime system
/// reads only intakes on a spaceship root, so a preview never takes or drops.
pub fn preview_cargo_intake_section(config: CargoIntakeSectionConfig) -> impl Bundle {
    trace!("preview_cargo_intake_section: config {:?}", config);

    (
        CargoIntakeSectionMarker,
        SectionClass::CargoIntake,
        SectionRenderMeshTransform(config.render_mesh_transform),
        CargoIntakeSectionRenderMesh(config.render_mesh.clone()),
        CargoIntakeSectionConfigHelper(config),
    )
}

const CARGO_CANISTER_HEALTH: f32 = 20.0;

/// A drifting cargo canister holding `canister`, at `transform` and moving at
/// `velocity` in world units per second.
pub fn cargo_canister(
    canister: CargoCanister,
    transform: Transform,
    velocity: Vec3,
    mesh: AssetRef<WorldAsset>,
) -> impl Bundle {
    (
        Name::new("Cargo Canister"),
        canister,
        transform,
        Visibility::Visible,
        RigidBody::Dynamic,
        // Avian sleeps a body under 1.5 m/s after half a second and freezes
        // it in place, so a slow drift would stop short of a trigger.
        SleepingDisabled,
        Collider::cuboid(
            CARGO_CANISTER_SIZE.x,
            CARGO_CANISTER_SIZE.y,
            CARGO_CANISTER_SIZE.z,
        ),
        ColliderDensity(1.0),
        Health::new(CARGO_CANISTER_HEALTH),
        // Seeded like a launched torpedo: a body spawned mid-tick misses
        // FixedFirst, so without a `start` its first rendered frame would show
        // the raw pose while the ship it leaves renders eased.
        (
            TransformInterpolation,
            TranslationEasingState {
                start: Some(transform.translation),
                end: None,
            },
            RotationEasingState {
                start: Some(transform.rotation),
                end: None,
            },
        ),
        LinearVelocity(velocity),
        CargoCanisterRenderMesh(mesh),
    )
}

/// A drifting canister's runtime state when its body froze: its own runtime
/// id (never re-minted by a thaw), contents, health and render model.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenCanister {
    id: CargoCanisterRuntimeId,
    contents: CargoCanister,
    health: Health,
    mesh: AssetRef<WorldAsset>,
    /// Whether it still carries [`CargoCanisterJettisoned`].
    jettisoned: bool,
}

impl FrozenCanister {
    /// Reserve an authored canister before its collider and mesh spawn.
    pub fn fresh(
        id: CargoCanisterRuntimeId,
        contents: CargoCanister,
        mesh: AssetRef<WorldAsset>,
    ) -> Self {
        Self {
            id,
            contents,
            health: Health::new(CARGO_CANISTER_HEALTH),
            mesh,
            jettisoned: false,
        }
    }

    /// The canister's durable runtime id, the key a saved torpedo target
    /// resolves against on thaw.
    #[must_use]
    pub fn id(&self) -> CargoCanisterRuntimeId {
        self.id
    }

    /// Every item id the canister holds.
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> {
        self.contents.stacks().map(|(item, _)| item)
    }

    /// The stacks the canister froze with, as the save checks them against
    /// the canister cap.
    #[must_use]
    pub fn contents(&self) -> &CargoCanister {
        &self.contents
    }
}

/// Capture `canister`'s id, contents, health, model and jettison mark.
///
/// # Errors
///
/// [`UnsettledBody`] when `canister` carries [`HealthZeroMarker`]:
/// [`despawn_destroyed_canister`] is about to remove it, so there is nothing
/// left for a thaw to usefully rebuild.
///
/// # Panics
///
/// When `canister` is not a drifting [`CargoCanister`] with its runtime id
/// and render mesh - the shape every [`cargo_canister`] spawn carries.
pub fn freeze_canister(world: &World, canister: Entity) -> Result<FrozenCanister, UnsettledBody> {
    if world.get::<HealthZeroMarker>(canister).is_some() {
        return Err(UnsettledBody {
            reason: "canister at zero health, awaiting despawn",
        });
    }

    let Some(id) = world.get::<CargoCanisterRuntimeId>(canister) else {
        panic!("freeze_canister: entity {canister:?} carries no CargoCanisterRuntimeId");
    };
    let Some(contents) = world.get::<CargoCanister>(canister) else {
        panic!("freeze_canister: entity {canister:?} carries no CargoCanister");
    };
    let Some(health) = world.get::<Health>(canister) else {
        panic!("freeze_canister: entity {canister:?} carries no Health");
    };
    let Some(CargoCanisterRenderMesh(mesh)) = world.get::<CargoCanisterRenderMesh>(canister) else {
        panic!("freeze_canister: entity {canister:?} carries no CargoCanisterRenderMesh");
    };

    Ok(FrozenCanister {
        id: *id,
        contents: contents.clone(),
        health: health.clone(),
        mesh: mesh.clone(),
        jettisoned: world.get::<CargoCanisterJettisoned>(canister).is_some(),
    })
}

/// Rebuild on `entity` the canister with its own runtime id (never
/// re-minted), contents, health, model and jettison mark, at `transform`
/// moving at `velocity` in world units per second.
pub fn thaw_canister(
    entity: &mut EntityCommands,
    frozen: FrozenCanister,
    transform: Transform,
    velocity: Vec3,
) {
    if frozen.jettisoned {
        entity.insert(CargoCanisterJettisoned);
    }
    entity.insert((
        Name::new("Cargo Canister"),
        frozen.contents,
        frozen.id,
        transform,
        Visibility::Visible,
        RigidBody::Dynamic,
        SleepingDisabled,
        Collider::cuboid(
            CARGO_CANISTER_SIZE.x,
            CARGO_CANISTER_SIZE.y,
            CARGO_CANISTER_SIZE.z,
        ),
        ColliderDensity(1.0),
        frozen.health,
        (
            TransformInterpolation,
            TranslationEasingState {
                start: Some(transform.translation),
                end: None,
            },
            RotationEasingState {
                start: Some(transform.rotation),
                end: None,
            },
        ),
        LinearVelocity(velocity),
        CargoCanisterRenderMesh(frozen.mesh),
    ));
}

/// The centre and outward normal of the door face of an intake at `position`
/// with `rotation`: the collider's local -Z face. The centre is in the units
/// and frame of `position`; the normal is a unit vector in that frame. The
/// collider is not scaled, so the pose must carry no scale: no ship root or
/// section entity is scaled, only render-mesh children.
pub fn cargo_intake_face(
    position: Vec3,
    rotation: Quat,
    collider: SectionCollider,
) -> (Vec3, Vec3) {
    let normal = rotation * Vec3::NEG_Z;
    (position + normal * collider.aabb_half_extents().z, normal)
}

/// Whether a canister centre at `at` is in the reach of an intake whose face
/// centre is `face_centre` with outward `normal`: in front of the face and
/// within `range` of its centre, in the same units and frame.
fn in_pull_reach(at: Vec3, face_centre: Vec3, normal: Vec3, range: f32) -> bool {
    let offset = at - face_centre;
    offset.dot(normal) >= 0.0 && offset.length() <= range
}

/// The world pose of the trigger of an intake at `position` with `rotation`:
/// the centre of the capture gap in front of the door face, square to it.
fn cargo_intake_trigger_pose(
    position: Vec3,
    rotation: Quat,
    collider: SectionCollider,
    config: &CargoIntakeSectionConfig,
) -> (Vec3, Quat) {
    let (face, normal) = cargo_intake_face(position, rotation, collider);
    (
        face + normal * (config.capture_gap.to_engine() * 0.5),
        rotation,
    )
}

/// Keep one trigger on every live intake on a spaceship root, posed from the
/// ship's physics pose; despawn the trigger of an intake that is inactive or
/// off a ship.
///
/// Runs before physics steps and again after avian's writeback. The pose is
/// written to `Transform` as well as `Position` and `Rotation`: writeback
/// has already run when the second pass does, and the interpolation's end
/// state is read from `Transform` in `FixedLast`. Posed only before the
/// step, the trigger ended each step one step behind the ship and, with no
/// easing, jumped there once per step while the ship eased.
fn sync_cargo_intake_triggers(
    mut commands: Commands,
    q_ships: Query<(&Position, &Rotation), With<SpaceshipRootMarker>>,
    q_intakes: Query<
        (
            Entity,
            Option<&ChildOf>,
            &CargoIntakeSectionConfigHelper,
            &SectionCollider,
            Has<SectionInactiveMarker>,
            Option<&CargoIntakeTrigger>,
        ),
        With<CargoIntakeSectionMarker>,
    >,
    mut q_triggers: Query<
        (
            &mut Position,
            &mut Rotation,
            &mut Transform,
            &mut ColliderTransform,
        ),
        (With<CargoIntakeTriggerOf>, Without<SpaceshipRootMarker>),
    >,
    q_chain: Query<(&Transform, &ChildOf), Without<CargoIntakeTriggerOf>>,
) {
    for (intake, child_of, config, collider, inactive, trigger) in &q_intakes {
        let pose = child_of.filter(|_| !inactive).and_then(|&ChildOf(ship)| {
            let (position, rotation) = q_ships.get(ship).ok()?;
            let (local_position, local_rotation) = local_pose_in_root(intake, ship, &q_chain)?;
            Some(cargo_intake_trigger_pose(
                position.0 + rotation.0 * local_position,
                rotation.0 * local_rotation,
                *collider,
                config,
            ))
        });
        match (pose, trigger) {
            (Some((translation, rotation)), Some(&CargoIntakeTrigger(trigger))) => {
                let Ok((mut position, mut trigger_rotation, mut transform, mut offset)) =
                    q_triggers.get_mut(trigger)
                else {
                    error!(
                        "sync_cargo_intake_triggers: trigger {trigger:?} of intake {intake:?} \
                         has no pose"
                    );
                    continue;
                };
                position.0 = translation;
                trigger_rotation.0 = rotation;
                transform.translation = translation;
                transform.rotation = rotation;
                // The trigger is its own body, so its collider sits at no
                // offset. avian's collider hook takes the offset from the
                // global transforms instead, which rounds a few ulps off
                // identity by the pose at the hook, so a Load would pose the
                // sensor a hair off the trigger that never froze.
                if *offset != ColliderTransform::default() {
                    *offset = ColliderTransform::default();
                }
            }
            (Some((translation, rotation)), None) => {
                spawn_cargo_intake_trigger(&mut commands, intake, config, translation, rotation);
            }
            (None, Some(&CargoIntakeTrigger(trigger))) => {
                commands.entity(trigger).despawn();
            }
            (None, None) => {}
        }
    }
}

/// Queue the trigger of `intake`, unless the intake is gone when the queue
/// applies.
///
/// A ship can die in the frame its intake is due a trigger. A trigger
/// spawned for a gone intake would stay in the world with no intake to
/// despawn it, and no save could name it.
fn spawn_cargo_intake_trigger(
    commands: &mut Commands,
    intake: Entity,
    config: &CargoIntakeSectionConfigHelper,
    translation: Vec3,
    rotation: Quat,
) {
    let trigger = cargo_intake_trigger(intake, config, translation, rotation);
    commands
        .entity(intake)
        .queue_silenced(move |mut intake: EntityWorldMut| {
            intake.world_scope(|world| {
                world.spawn(trigger);
            });
        });
}

/// The sensor body of `intake`'s trigger, at `translation` and `rotation`.
fn cargo_intake_trigger(
    intake: Entity,
    config: &CargoIntakeSectionConfigHelper,
    translation: Vec3,
    rotation: Quat,
) -> impl Bundle {
    (
        Name::new("Cargo Intake Trigger"),
        CargoIntakeTriggerOf(intake),
        RigidBody::Static,
        Collider::cuboid(
            config.aperture_width.to_engine(),
            config.aperture_height.to_engine(),
            config.capture_gap.to_engine(),
        ),
        Sensor,
        CARGO_INTAKE_TRIGGER_LAYERS,
        TransformInterpolation,
        Transform::from_translation(translation).with_rotation(rotation),
    )
}

/// Give every live intake on a spaceship root that has no trigger its
/// trigger before the next fixed tick.
///
/// A Load thaws its ships in frames that run no tick. Spawned only inside
/// the tick, a thawed intake's trigger would join one tick late: the tick's
/// first pass would build it after the interpolation took its start pose,
/// and the world that never exited had the trigger and its start pose on
/// that tick.
fn spawn_cargo_intake_triggers(
    mut commands: Commands,
    q_ships: Query<(&Position, &Rotation), With<SpaceshipRootMarker>>,
    q_intakes: Query<
        (
            Entity,
            &ChildOf,
            &CargoIntakeSectionConfigHelper,
            &SectionCollider,
        ),
        (
            With<CargoIntakeSectionMarker>,
            Without<SectionInactiveMarker>,
            Without<CargoIntakeTrigger>,
        ),
    >,
    q_chain: Query<(&Transform, &ChildOf), Without<CargoIntakeTriggerOf>>,
) {
    for (intake, &ChildOf(ship), config, collider) in &q_intakes {
        let Ok((position, rotation)) = q_ships.get(ship) else {
            continue;
        };
        let Some((local_position, local_rotation)) = local_pose_in_root(intake, ship, &q_chain)
        else {
            continue;
        };
        let (translation, rotation) = cargo_intake_trigger_pose(
            position.0 + rotation.0 * local_position,
            rotation.0 * local_rotation,
            *collider,
            config,
        );
        spawn_cargo_intake_trigger(&mut commands, intake, config, translation, rotation);
    }
}

/// One canister as the intake pass reads it.
struct CanisterRead {
    entity: Entity,
    id: CargoCanisterRuntimeId,
    canister: CargoCanister,
    position: Vec3,
    /// Dropped by an intake and not yet clear of every reach: it opens no
    /// door.
    jettisoned: bool,
    /// Emptied and despawned by this pass.
    taken: bool,
    /// Gave up items this pass; a remainder is written back after every
    /// intake has run.
    changed: bool,
}

/// Processing order shared by takes and equal-distance beam picks.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum IntakeOrder<'a> {
    Identified { ship: &'a str, section: &'a str },
    Anonymous(Entity),
}

impl<'a> IntakeOrder<'a> {
    fn of(ids: &'a Query<&EntityId>, ship: Entity, intake: Entity) -> Self {
        match (ids.get(ship), ids.get(intake)) {
            (Ok(ship), Ok(section)) => Self::Identified {
                ship: &ship.0,
                section: &section.0,
            },
            // An id-less fragment cannot be saved as a named hull. Let any
            // live intake it carries keep working after the identified ones.
            _ => Self::Anonymous(intake),
        }
    }
}

/// Run every live intake on a spaceship root: steer its door from the
/// canisters in reach and the hold's free mass before this pass's takes, take the whole items that fit the hold
/// from every canister overlapping its trigger, and drop the front of its
/// ejection queue once the door is open and no canister is near the birth
/// point.
///
/// A missing `IntakeDoor` track counts as an open door, as a doorless torpedo
/// bay launches at once: content lint requires the track, so only a
/// code-built fixture can lack one.
fn run_cargo_intakes(
    mut commands: Commands,
    mut q_ships: Query<
        (
            &Position,
            &Rotation,
            &LinearVelocity,
            &AngularVelocity,
            &ComputedCenterOfMass,
            &mut ShipInventory,
            &mut ShipInventoryReports,
        ),
        With<SpaceshipRootMarker>,
    >,
    mut q_intakes: Query<
        (
            Entity,
            &ChildOf,
            &CargoIntakeSectionConfigHelper,
            &SectionCollider,
            &mut SectionAnimations,
            Option<&CargoIntakeTrigger>,
            Option<&mut CargoIntakeEjectionQueue>,
        ),
        (
            With<CargoIntakeSectionMarker>,
            Without<SectionInactiveMarker>,
        ),
    >,
    mut q_canisters: Query<
        (
            Entity,
            &CargoCanisterRuntimeId,
            &mut CargoCanister,
            &Position,
            &Health,
            Has<CargoCanisterJettisoned>,
        ),
        Without<HealthZeroMarker>,
    >,
    q_chain: Query<(&Transform, &ChildOf)>,
    q_ids: Query<&EntityId>,
    collisions: Collisions,
    mut readiness: ResMut<CargoPickupReadiness>,
    mut canister_ids: ResMut<CargoCanisterIdAllocator>,
    items: Res<GameItems>,
) {
    readiness.pairs.clear();
    let mut canisters: Vec<CanisterRead> = q_canisters
        .iter()
        .filter(|(.., health, _)| health.current > 0.0)
        .map(
            |(entity, &id, canister, position, _, jettisoned)| CanisterRead {
                entity,
                id,
                canister: canister.clone(),
                position: position.0,
                jettisoned,
                taken: false,
                changed: false,
            },
        )
        .collect();
    canisters.sort_unstable_by_key(|read| read.id.0);

    let mut intakes: Vec<_> = q_intakes
        .iter()
        .map(|(intake, &ChildOf(ship), ..)| (IntakeOrder::of(&q_ids, ship, intake), intake))
        .collect();
    intakes.sort_unstable_by_key(|&(order, _)| order);
    for (_, intake) in intakes {
        let Ok((_, &ChildOf(ship), config, collider, mut animations, trigger, mut ejections)) =
            q_intakes.get_mut(intake)
        else {
            continue;
        };
        let Ok((position, rotation, lin_vel, ang_vel, center, mut inventory, mut reports)) =
            q_ships.get_mut(ship)
        else {
            continue;
        };
        let Some((local_position, local_rotation)) = local_pose_in_root(intake, ship, &q_chain)
        else {
            error!("run_cargo_intakes: intake {intake:?} is not a descendant of ship {ship:?}");
            continue;
        };
        let intake_position = position.0 + rotation.0 * local_position;
        let intake_rotation = rotation.0 * local_rotation;
        let center_of_mass = position.0 + rotation.0 * center.0;
        let point_velocity =
            |point: Vec3| rigid_body_point_velocity(lin_vel.0, ang_vel.0, center_of_mass, point);
        let (face_centre, normal) = cargo_intake_face(intake_position, intake_rotation, *collider);
        let reach = config.pull_range.to_engine();
        let in_reach = |at: Vec3| in_pull_reach(at, face_centre, normal, reach);

        // A drop is not pulled, so it does not hold the door open either.
        let wanted = ejections.is_some()
            || canisters.iter().any(|read| {
                !read.taken
                    && !read.jettisoned
                    && in_reach(read.position)
                    && read.canister.fits_any(&items, inventory.free_g(&items))
            });
        let target = if wanted { 1.0 } else { 0.0 };
        if let Some(was) = animations.cue_target(SectionAnimationCue::IntakeDoor) {
            if was != target {
                commands.trigger(CargoIntakeDoorMoved {
                    entity: intake,
                    opening: target > was,
                });
            }
        }
        animations.set_cue(SectionAnimationCue::IntakeDoor, target);
        let open = animations
            .cue_progress(SectionAnimationCue::IntakeDoor)
            .is_none_or(|progress| progress >= 1.0);

        for read in canisters.iter_mut().filter(|read| !read.taken) {
            let ready = trigger.is_some_and(|&CargoIntakeTrigger(trigger)| {
                collisions.get(trigger, read.entity).is_some_and(|pair| {
                    pair.manifolds.iter().any(|manifold| {
                        manifold.points.iter().any(|point| point.penetration >= 0.0)
                    })
                })
            }) && read.canister.fits_any(&items, inventory.free_g(&items));
            readiness.pairs.push(CargoPickupPair {
                ship,
                intake,
                canister: read.entity,
                in_reach: in_reach(read.position),
                ready,
            });
            if !ready {
                continue;
            }
            let mut stacks = Vec::new();
            for (item, count) in read.canister.take_fitting(&items, inventory.free_g(&items)) {
                inventory.add(&items, &item, count);
                let hold_total = inventory.count(&item);
                reports.0.push(ShipInventoryReport::PickedUp {
                    canister: read.id,
                    item: item.clone(),
                    count,
                });
                stacks.push(TakenStack {
                    item,
                    count,
                    hold_total,
                });
            }
            commands.trigger(CargoCanisterTaken {
                entity: intake,
                stacks,
            });
            read.changed = true;
            if read.canister.is_empty() {
                commands.entity(read.entity).despawn();
                read.taken = true;
            }
        }

        let birth = face_centre
            + normal
                * (CARGO_CANISTER_SIZE.z * 0.5
                    + config.capture_gap.to_engine()
                    + CARGO_CANISTER_CLEARANCE);
        // Two canisters whose centres are a full diagonal apart cannot overlap.
        let birth_clear = canisters.iter().all(|read| {
            read.taken || read.position.distance(birth) >= CARGO_CANISTER_SIZE.length()
        });
        if let Some(queue) = ejections.as_mut().filter(|_| open && birth_clear) {
            let canister = queue
                .0
                .pop_front()
                .expect("a CargoIntakeEjectionQueue is never empty");
            if queue.0.is_empty() {
                commands.entity(intake).remove::<CargoIntakeEjectionQueue>();
            }
            let velocity = point_velocity(birth) + normal * config.eject_speed.to_engine();
            let id = canister_ids.mint();
            for (item, count) in canister.stacks() {
                reports.0.push(ShipInventoryReport::Jettisoned {
                    canister: id,
                    item: item.clone(),
                    count,
                });
            }
            commands.spawn((
                cargo_canister(
                    canister,
                    Transform::from_translation(birth).with_rotation(intake_rotation),
                    velocity,
                    config.canister_mesh.clone(),
                ),
                id,
                CargoCanisterJettisoned,
            ));
            commands.trigger(CargoCanisterEjected { entity: intake });
        }
    }

    for read in canisters
        .into_iter()
        .filter(|read| read.changed && !read.taken)
    {
        let (_, _, mut canister, ..) = q_canisters
            .get_mut(read.entity)
            .expect("run_cargo_intakes: a canister read this pass left the query");
        *canister = read.canister;
    }
}

/// One live intake as the pull reads it.
struct PullingIntake<'a> {
    order: IntakeOrder<'a>,
    ship: Entity,
    face_centre: Vec3,
    normal: Vec3,
    trigger_centre: Vec3,
    range: f32,
    /// The beam's top speed toward the trigger, relative to the intake.
    speed: f32,
    /// The intake's point velocity at its trigger centre.
    velocity: Vec3,
}

/// Pull every canister in an intake's reach whose hold has room for it
/// toward that intake's trigger centre with a bounded beam, put it on the
/// beam layer, put every other canister on the default layer, and clear the
/// jettison mark of every canister out of every reach.
///
/// Runs after [`run_cargo_intakes`]: the chain's sync point has despawned
/// each canister taken whole, and the hold's free mass is the one after this
/// pass's takes. Runs before avian steps, which moves the canister on the new
/// velocity. The door plays no part: the take pass opens it for the same
/// canisters.
#[expect(
    clippy::type_complexity,
    reason = "ship motion and hold, intake pose, canister motion"
)]
fn pull_canisters_to_intakes(
    mut commands: Commands,
    q_ships: Query<
        (
            &Position,
            &Rotation,
            &LinearVelocity,
            &AngularVelocity,
            &ComputedCenterOfMass,
            &ShipInventory,
        ),
        (With<SpaceshipRootMarker>, Without<CargoCanister>),
    >,
    q_intakes: Query<
        (
            Entity,
            &ChildOf,
            &CargoIntakeSectionConfigHelper,
            &SectionCollider,
        ),
        (
            With<CargoIntakeSectionMarker>,
            Without<SectionInactiveMarker>,
        ),
    >,
    mut q_canisters: Query<
        (
            Entity,
            &CargoCanister,
            &Position,
            &Health,
            &mut LinearVelocity,
            &CollisionLayers,
            Has<CargoCanisterJettisoned>,
        ),
        (Without<HealthZeroMarker>, Without<SpaceshipRootMarker>),
    >,
    q_chain: Query<(&Transform, &ChildOf)>,
    q_ids: Query<&EntityId>,
    items: Res<GameItems>,
    time: Res<Time>,
) {
    let acceleration = CARGO_BEAM_ACCELERATION.to_engine();
    let max_change = acceleration * time.delta_secs();
    let mut pulling = Vec::new();
    for (intake, &ChildOf(ship), config, collider) in &q_intakes {
        let Ok((position, rotation, lin_vel, ang_vel, center, _)) = q_ships.get(ship) else {
            continue;
        };
        let Some((local_position, local_rotation)) = local_pose_in_root(intake, ship, &q_chain)
        else {
            continue;
        };
        let intake_position = position.0 + rotation.0 * local_position;
        let intake_rotation = rotation.0 * local_rotation;
        let (face_centre, normal) = cargo_intake_face(intake_position, intake_rotation, *collider);
        let trigger_centre = face_centre + normal * (config.capture_gap.to_engine() * 0.5);
        let center_of_mass = position.0 + rotation.0 * center.0;
        pulling.push(PullingIntake {
            order: IntakeOrder::of(&q_ids, ship, intake),
            ship,
            face_centre,
            normal,
            trigger_centre,
            range: config.pull_range.to_engine(),
            speed: config.pull_speed.to_engine(),
            velocity: rigid_body_point_velocity(
                lin_vel.0,
                ang_vel.0,
                center_of_mass,
                trigger_centre,
            ),
        });
    }
    pulling.sort_unstable_by_key(|pull| pull.order);

    for (canister, contents, position, health, mut velocity, &layers, jettisoned) in
        &mut q_canisters
    {
        if health.current <= 0.0 {
            continue;
        }
        let at = position.0;
        if jettisoned {
            set_canister_layers(&mut commands, canister, layers, CollisionLayers::default());
            if pulling
                .iter()
                .all(|pull| at.distance(pull.face_centre) > pull.range)
            {
                commands
                    .entity(canister)
                    .remove::<CargoCanisterJettisoned>();
            }
            continue;
        }
        // Nearest face first. A tie keeps the first intake in processing order.
        let mut best: Option<(&PullingIntake<'_>, f32)> = None;
        for pull in &pulling {
            if !in_pull_reach(at, pull.face_centre, pull.normal, pull.range) {
                continue;
            }
            let Ok((.., inventory)) = q_ships.get(pull.ship) else {
                continue;
            };
            if !contents.fits_any(&items, inventory.free_g(&items)) {
                continue;
            }
            let distance = at.distance(pull.face_centre);
            if best.is_none_or(|(_, nearest)| distance < nearest) {
                best = Some((pull, distance));
            }
        }
        let Some((pull, _)) = best else {
            set_canister_layers(&mut commands, canister, layers, CollisionLayers::default());
            continue;
        };
        set_canister_layers(&mut commands, canister, layers, CARGO_BEAM_LAYERS);
        // The speed it can still shed before the centre, so it stops there.
        let offset = pull.trigger_centre - at;
        let speed = pull
            .speed
            .min((2.0 * acceleration * offset.length()).sqrt());
        let wanted = pull.velocity + offset.normalize_or_zero() * speed;
        let change = (wanted - velocity.0).clamp_length_max(max_change);
        velocity.0 += change;
    }
}

/// Put `canister`, now on `layers`, on `wanted`. `CollisionLayers` is
/// immutable in avian, so this replaces it, and only on a change.
fn set_canister_layers(
    commands: &mut Commands,
    canister: Entity,
    layers: CollisionLayers,
    wanted: CollisionLayers,
) {
    if layers != wanted {
        commands.entity(canister).insert(wanted);
    }
}

/// Brightness of the take blink, in lumens, and how far it reaches in world
/// units (50 m): the door and the plating around it. The torpedo launch
/// puff's level; a take is a small event on the hull.
const TAKE_LIGHT_LUMENS: f32 = 20_000.0;
const TAKE_LIGHT_RANGE: f32 = 5.0;

/// How long the take blink burns, in seconds.
const TAKE_LIGHT_SECS: f32 = 0.2;

/// Light the player's intake when it takes: one warm blink at the door, the
/// visual half of the take sound. Budgeted by the transient-light cap only;
/// nothing here reads the graphics tier. Another hull's take is not lit:
/// the player cannot tell its door from here.
fn on_canister_taken_light(
    taken: On<CargoCanisterTaken>,
    q_intakes: Query<&GlobalTransform, With<CargoIntakeSectionMarker>>,
    q_child_of: Query<&ChildOf>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    mut commands: Commands,
) {
    let Ok(at) = q_intakes.get(taken.entity) else {
        return;
    };
    if !q_child_of
        .iter_ancestors(taken.entity)
        .any(|hull| q_player.contains(hull))
    {
        return;
    }
    commands.trigger(LightFlash {
        at: at.translation(),
        color: Color::srgb(1.0, 0.78, 0.5),
        peak_intensity: TAKE_LIGHT_LUMENS,
        range: TAKE_LIGHT_RANGE,
        duration: TAKE_LIGHT_SECS,
    });
}

/// Spawn an intake's scene.
fn insert_cargo_intake_section_render(
    add: On<Add<CargoIntakeSectionMarker>>,
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    q_intakes: Query<(&CargoIntakeSectionRenderMesh, &SectionRenderMeshTransform)>,
) {
    let entity = add.entity;
    let Ok((render_mesh, render_mesh_transform)) = q_intakes.get(entity) else {
        error!("insert_cargo_intake_section_render: entity {entity:?} not found in q_intakes");
        return;
    };
    let transform = render_mesh_transform
        .map(RenderMeshTransform::to_transform)
        .unwrap_or_default();
    commands.entity(entity).insert(children![(
        Name::new("Cargo Intake Section Body"),
        transform,
        SectionRenderOf(entity),
        WorldAssetRoot(render_mesh.resolve(&asset_server)),
    )]);
}

fn despawn_destroyed_canister(
    add: On<Add<HealthZeroMarker>>,
    mut commands: Commands,
    canisters: Query<(), With<CargoCanister>>,
) {
    if canisters.contains(add.entity) {
        commands.entity(add.entity).despawn();
    }
}

/// Spawn a canister's scene.
fn insert_cargo_canister_render(
    add: On<Add<CargoCanister>>,
    mut commands: Commands,
    asset_server: Res<AssetServer>,
    q_canisters: Query<&CargoCanisterRenderMesh>,
) {
    let entity = add.entity;
    let Ok(render_mesh) = q_canisters.get(entity) else {
        error!("insert_cargo_canister_render: entity {entity:?} not found in q_canisters");
        return;
    };
    commands.entity(entity).insert(children![(
        Name::new("Cargo Canister Body"),
        WorldAssetRoot(render_mesh.resolve(&asset_server)),
    )]);
}

/// System set for the trigger sync, the intake pass and the pull, on the
/// fixed clock with the other section systems, so a trigger pose, a take, a
/// drop and a pull land before physics steps.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CargoIntakeSystems;

/// Adds cargo intakes: their triggers, the door driver, takes and drops,
/// the pull, readiness, and (when `render`) the intake and canister scenes.
#[derive(Default)]
pub struct CargoIntakeSectionPlugin {
    /// Whether the render-side half is added (false on headless servers).
    pub render: bool,
}

impl Plugin for CargoIntakeSectionPlugin {
    fn build(&self, app: &mut App) {
        trace!("CargoIntakeSectionPlugin: build");

        app.register_type::<CargoIntakeSectionMarker>();
        app.register_type::<CargoIntakeTrigger>();
        app.register_type::<CargoIntakeTriggerOf>();
        app.register_type::<CargoIntakeEjectionQueue>();
        app.register_type::<CargoCanisterJettisoned>();
        app.register_type::<CargoCanister>();
        app.init_resource::<CargoPickupReadiness>();
        app.add_observer(despawn_destroyed_canister);

        app.configure_sets(
            FixedUpdate,
            CargoIntakeSystems.in_set(super::SpaceshipSectionSystems),
        );
        app.add_systems(
            FixedUpdate,
            (
                sync_cargo_intake_triggers,
                run_cargo_intakes,
                pull_canisters_to_intakes,
            )
                .chain()
                .in_set(CargoIntakeSystems),
        );
        // The step's end pose, which the trigger's interpolation eases to.
        app.add_systems(
            FixedPostUpdate,
            sync_cargo_intake_triggers.after(PhysicsSystems::Writeback),
        );
        app.add_systems(Update, spawn_cargo_intake_triggers);

        if self.render {
            app.add_observer(insert_cargo_intake_section_render);
            app.add_observer(insert_cargo_canister_render);
            app.add_observer(on_canister_taken_light);
        }
    }
}

#[cfg(test)]
mod tests;
