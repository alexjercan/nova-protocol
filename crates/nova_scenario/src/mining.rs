//! Mining: a ship's mining sections cut ore out of the asteroid their beams
//! meet and drop it as cargo canisters.
//!
//! Each live mining section pulses on its own clock while its emitter is fully
//! deployed ([`MiningEmitter::is_deployed`]): at once, then every authored
//! `pulse_interval_seconds` of game time. Its checks run in
//! [`MiningRefusalType`] order. The ray straight out of the emitter face
//! ([`mining_emitter_face`]) must meet an asteroid's collider within the
//! section's `reach`. The nearest rock it meets is the target; at an equal
//! distance the lower authored [`EntityId`] wins, a rock with one before a
//! rock without, then the lower [`Entity::to_bits`]. The ray is cast against
//! asteroids alone, so nothing else stops or takes the beam, and the ship's
//! travel lock plays no part. A pulse takes a sphere of `carve_radius_cells`
//! field cells out of the rock's [`AsteroidField`] where the beam meets solid
//! material. Matching engine `OnAsteroidMined` handlers roll their cargo tables
//! once per corner flipped from solid to empty. With no handler the same cut
//! pays nothing. A corner a hit or an earlier pulse already emptied flips nothing,
//! so a combat carve never yields cargo and a pulse into an empty crater
//! yields none. A refused pulse changes nothing. A pulse that flips corners
//! fires one `OnMined` with the corner count and no item. A pulse that is off
//! target fires one `OnMiningMissed`.
//!
//! While a deployed emitter's checks pass, [`MiningBeamHit`] holds where its
//! beam meets the rock, and a rendered app draws the beam to that point. Every
//! pulse that passes its checks plays the section's authored `pulse_sound` at
//! the hit, and a rendered app flares the beam and throws a fixed burst of
//! sparks off the hit. Every refused pulse plays the section's authored
//! `refusal_sound` at the emitter face and draws nothing. The beam, its flare
//! and the sparks are art: they read the pulse and the hit and never change
//! what the pulse cut.
//!
//! An untouched rock has no field. The first pulse asks for one with
//! [`AsteroidFieldSeedRequest`], waits the few steps it takes and fires when it
//! lands. A pulse that comes due while a remesh is in flight waits the same
//! way, so no pulse writes a field that a finished remesh would replace, and
//! none is lost to a slow cut.
//!
//! An AI ship's beam cuts straight into its own hold: the pulse's rolled
//! cargo goes into the ship's [`ShipInventory`] item by item, in id order,
//! while the hold has room for a whole item, and drops no canister. What
//! the hold has no room for is owed to the rock like a player's. A pulse
//! that put any unit into the hold triggers [`MinedIntoHold`] on the ship
//! with exactly those units: owed units are not in it, and a later intake
//! pickup of their canister is not a cut.
//!
//! Owed cargo stays on the rock node as [`MinedOre`] until
//! [`AsteroidRemeshed`] says the carve is drawn and collided with. Then it
//! becomes whole canisters of at most `CARGO_CANISTER_MAX_MASS_G`, queued
//! first in, first out in a [`MinedCanisterQueue`] on the same node. The queue
//! drops one canister at a time, back along the beam at the first place where a
//! canister-sized box is clear of the rock, so ore cut deep in a narrow hole
//! comes out at its mouth. When another solid collider or canister is in that
//! place, the canister takes the nearest free one beside or behind it
//! ([`birth_places`]), so each cut lets its ore out at once. A rock that runs
//! out of material hands its queue to a drop entity at its last pose, which
//! drains the same way.
//!
//! Owed ore and queued canisters freeze with their rock or drop when a
//! streamed sector retires, and come back with it: see [`freeze_ore_drop`]
//! and the asteroid freeze in `objects::asteroid`. A scenario unload discards
//! them.

use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    f32::consts::TAU,
};

use avian3d::{
    collision::collider::contact_query::intersection_test,
    prelude::{
        AngularVelocity, Collider, ColliderAabb, LinearVelocity, Position, Rotation, Sensor,
        SimpleCollider, SpatialQuery, SpatialQueryFilter,
    },
};
use bevy::{
    light::NotShadowCaster,
    pbr::{Material, MaterialPlugin},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
    shape::{Aabb3d, RayCast3d},
};
use bevy_hanabi::prelude::*;
use bevy_rand::prelude::{GlobalRng, WyRand};
use nova_events::prelude::{
    CommandsGameEventExt, EntityId, EntityTypeName, MinedEventInfo, OnMinedEvent,
    OnMiningMissedEvent, OnStopCompleteEventInfo,
};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;

use crate::{
    loader::prelude::ScenarioScopedMarker,
    objects::{
        asteroid::{AsteroidDesignId, AsteroidMarker},
        asteroid_carve::{
            AsteroidCarveSystems, AsteroidField, AsteroidFieldSeedRequest, AsteroidFieldSeeding,
            AsteroidRemesh, AsteroidRemeshed,
        },
    },
};

/// `MiningPlugin`, its system set, the pulse event, the beam hit and the
/// mined canister model.
pub mod prelude {
    pub use super::{
        freeze_ore_drop, thaw_ore_drop, FrozenOreDrop, MinedCanisterQueue, MinedIntoHold, MinedOre,
        MinedOreDrop, MiningBeamHit, MiningPlugin, MiningPulse, MiningRefusalType, MiningSystems,
        MINED_CANISTER_MESH,
    };
}

/// The one generic canister model every mined canister wears. A path under
/// the asset root, as the base bundle's `self://gltf/cargo_canister_cuboid.glb`
/// resolves; a failed load panics.
pub const MINED_CANISTER_MESH: &str = "base/gltf/cargo_canister_cuboid.glb#Scene0";

/// How far off the mined surface a canister is born, in engine units, and how
/// much further out each next try is while the rock is in the way.
const MINED_CANISTER_OFFSET: f32 = 1.0;

/// How far beside the beam the first ring of spare birth places stands, in
/// engine units; the second ring stands at twice that. More than a canister's
/// diagonal, so neighbours on a ring do not crowd each other.
const MINED_CANISTER_RING: f32 = 1.3;

/// How many steps of [`MINED_CANISTER_OFFSET`] back along the beam have spare
/// birth places. Enough to pass a ship that stands right at the rock.
const MINED_CANISTER_ROWS: u32 = 8;

/// How fast a new canister drifts away, in engine units per second,
/// on top of the rock's own motion at the birth point.
const MINED_CANISTER_SPEED: f32 = 0.2;

/// The drawn beam's radius, in engine units: the halo's edge, about twice the
/// emitter lens. The shader fades the halo to nothing there. Art only.
const MINING_BEAM_RADIUS: f32 = 0.09;

/// The beam's halo and core colours, HDR so the camera's bloom takes them.
const MINING_BEAM_GLOW: LinearRgba = LinearRgba::rgb(0.2, 1.9, 1.0);
const MINING_BEAM_CORE: LinearRgba = LinearRgba::rgb(2.4, 6.0, 4.0);

/// Game seconds a pulse's flare takes to fade, which is also how long its
/// slug takes to run from the emitter face to the rock.
const MINING_BEAM_FLASH_SECONDS: f32 = 0.35;

/// Sparks one pulse throws off the hit.
const MINING_SPARK_COUNT: f32 = 14.0;

/// Sparks one emitter's effect holds in flight. Over twice what one pulse
/// throws, so a new pulse is not starved by the last one's tail; a pulse rate
/// fast enough to fill it drops sparks, never grows the pool.
const MINING_SPARK_CAPACITY: u32 = 32;

/// The throw: a cone about the way back to the emitter, in radians off its
/// axis, and a speed band in engine units per second. The hit is on the floor
/// of the crater earlier pulses cut, so the cone is narrow and the throw hard
/// enough to carry a spark out of the bore.
const MINING_SPARK_CONE: f32 = 0.45;
const MINING_SPARK_SPEED_MIN: f32 = 5.0;
const MINING_SPARK_SPEED_MAX: f32 = 10.0;

/// How fast a spark slows, per second of its speed.
const MINING_SPARK_DRAG: f32 = 3.5;

/// A spark's life in game seconds, drawn per spark.
const MINING_SPARK_LIFETIME_MIN: f32 = 0.3;
const MINING_SPARK_LIFETIME_MAX: f32 = 0.6;

/// A spark's streak at birth, along and across its flight, in engine units.
/// It shrinks to nothing over its life.
const MINING_SPARK_LENGTH: f32 = 0.35;
const MINING_SPARK_WIDTH: f32 = 0.04;

/// The spark effect's per-burst properties: the way back to the emitter and
/// two axes across it, all in world space. The effect simulates in global
/// space, which carries the emitter's translation and not its rotation.
const SPARK_OUTWARD_PROPERTY: &str = "outward";
const SPARK_RIGHT_PROPERTY: &str = "right";
const SPARK_UP_PROPERTY: &str = "up";

/// Why a pulse takes nothing, in check order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MiningRefusalType {
    /// The ray out of the emitter face meets no asteroid within the
    /// section's `reach`.
    OffTarget,
}

/// One pulse of one mining section's beam, triggered on that section.
///
/// `Ok` carries the corners the pulse flipped, whether or not they pay cargo. It is
/// zero while the rock's field seeds or remeshes, and when the beam met no
/// material.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct MiningPulse {
    /// The mining section that pulsed.
    pub entity: Entity,
    /// What the pulse did.
    pub outcome: Result<u32, MiningRefusalType>,
}

/// The units one pulse cut straight into an AI ship's hold, triggered on
/// that ship. The units its hold had no room for are owed to the rock and
/// are not in it.
#[derive(EntityEvent, Clone, Debug, PartialEq, Eq)]
pub struct MinedIntoHold {
    /// The ship whose beam cut and whose hold took the units.
    pub entity: Entity,
    /// Per item, in id order, the units added; never zero.
    pub stacks: Vec<(ItemDesignId, u32)>,
}

/// Where a deployed emitter's beam meets its target ore rock, in world
/// space. On the mining section while every pulse check passes; absent
/// otherwise.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct MiningBeamHit {
    /// The point on the rock's collider the beam reaches.
    pub at: Vec3,
}

/// Cargo a rock node owes for corners mined since its last validated
/// remesh. Never empty.
#[derive(Component, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct MinedOre {
    /// The rolled items no hold took, by item.
    stock: BTreeMap<ItemDesignId, u32>,
    /// The last pulse's surface point, in the node's local frame.
    at: Vec3,
    /// The way out from there, back along the beam, in the node's local
    /// rotation. The beam came in that way, so no rock closes it.
    normal: Vec3,
}

impl MinedOre {
    /// Every item the rock owes.
    pub(crate) fn items(&self) -> impl Iterator<Item = &ItemDesignId> {
        self.stock.keys()
    }

    /// Add `later`'s stock and take its surface point.
    fn absorb(&mut self, later: MinedOre) {
        for (item, count) in later.stock {
            *self.stock.entry(item).or_default() += count;
        }
        self.at = later.at;
        self.normal = later.normal;
    }
}

/// Canisters waiting to be born off a mined rock, first in, first out. On a
/// rock node, or on the drop entity a rock that ran out of material leaves.
/// Never empty: the ejector removes the queue with its last canister.
#[derive(Component, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct MinedCanisterQueue {
    waiting: VecDeque<MinedCanister>,
}

impl MinedCanisterQueue {
    /// `canisters` waiting to leave from `at` along `normal`, both in the
    /// owner's frame, in order. `None` for no canisters: a queue is never
    /// empty.
    pub(crate) fn leaving(
        canisters: impl IntoIterator<Item = CargoCanister>,
        at: Vec3,
        normal: Vec3,
    ) -> Option<Self> {
        let waiting: VecDeque<MinedCanister> = canisters
            .into_iter()
            .map(|canister| MinedCanister {
                canister,
                at,
                normal,
            })
            .collect();
        (!waiting.is_empty()).then_some(Self { waiting })
    }

    /// The canisters still waiting, front first.
    pub fn canisters(&self) -> impl Iterator<Item = &CargoCanister> {
        self.waiting.iter().map(|waiting| &waiting.canister)
    }
}

/// One waiting canister and where it leaves from, in its owner's frame.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
struct MinedCanister {
    canister: CargoCanister,
    at: Vec3,
    normal: Vec3,
}

/// Marks the entity a rock that ran out of material hands its queue to. It
/// carries the rock's last pose and despawns once the queue drains. A
/// destroyed ship or section leaves its cargo in one too (see
/// [`crate::wreck_cargo`]).
///
/// PUBLIC so a streamed sector can find one among the entities it is about to
/// despawn and freeze it with [`freeze_ore_drop`] - a drop is its own entity,
/// not a child of any live rock, so nothing else would name it.
#[derive(Component, Clone, Copy, Debug)]
pub struct MinedOreDrop;

/// The velocity the body a drop came from had at the drop's point when it
/// died, which every canister born off the drop inherits.
///
/// A drop stays where the body died, under its sector, but a wreck-cargo drop
/// from a section of a moving hull that lives on must not leave its canisters
/// at rest in that hull's path: the hull would ram them on the next frame.
/// Runtime only: a frozen drop thaws far from the hull and lets its canisters
/// out at rest.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub(crate) struct MinedDropDrift(pub(crate) Vec3);

/// A drop holding `queue`: its name, marker, scope and queue. The caller adds
/// its pose and the `ChildOf` of the sector it belongs to.
pub(crate) fn ore_drop(queue: MinedCanisterQueue) -> impl Bundle {
    (
        Name::new("Mined Ore Drop"),
        MinedOreDrop,
        ScenarioScopedMarker,
        queue,
    )
}

/// A [`MinedOreDrop`]'s whole state while its sector is frozen: its waiting
/// canister queue, which is the only thing a drop carries beyond its pose
/// (the caller keeps that separately, the same way it keeps an asteroid's).
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenOreDrop {
    queue: MinedCanisterQueue,
}

impl FrozenOreDrop {
    /// Every item id its waiting canisters hold.
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> {
        self.queue
            .canisters()
            .flat_map(|canister| canister.stacks().map(|(item, _)| item))
    }
}

/// Snapshot one ore drop's whole state so its sector can despawn it and
/// [`thaw_ore_drop`] can put the same drop back later.
///
/// # Panics
///
/// When `drop` is not a [`MinedOreDrop`] carrying a [`MinedCanisterQueue`] -
/// `release_mined_ore` never spawns one without the other, so this means the
/// caller resolved the wrong entity.
pub fn freeze_ore_drop(world: &World, drop: Entity) -> FrozenOreDrop {
    assert!(
        world.get::<MinedOreDrop>(drop).is_some(),
        "freeze_ore_drop: {drop:?} is not a MinedOreDrop"
    );
    let queue = world
        .get::<MinedCanisterQueue>(drop)
        .unwrap_or_else(|| panic!("freeze_ore_drop: {drop:?} has no MinedCanisterQueue"))
        .clone();
    FrozenOreDrop { queue }
}

/// Rebuild a frozen ore drop's bundle: its name, marker, scope and queue. The
/// caller adds the drop's last pose (`Transform`/`GlobalTransform`) and
/// `ChildOf` the sector it belonged to, the same fields `release_mined_ore`
/// gives a fresh one.
pub fn thaw_ore_drop(frozen: FrozenOreDrop) -> impl Bundle {
    ore_drop(frozen.queue)
}

/// The drawn beam, a child of its mining section.
#[derive(Component, Clone, Copy, Debug)]
struct MiningBeamLaser {
    /// 1 as a pulse lands, falling to 0 over [`MINING_BEAM_FLASH_SECONDS`].
    flash: f32,
}

/// Marks the spark emitter a rendered app gives each live mining section, a
/// child of the section.
#[derive(Component, Clone, Copy, Debug)]
struct MiningBeamSparks;

/// The drawn beam's look: an unlit, additive tube (`mining_beam.wesl`). One
/// per beam, since its length and flare are the beam's own.
#[derive(Asset, TypePath, AsBindGroup, Clone, Debug)]
struct MiningBeamMaterial {
    /// The halo's colour.
    #[uniform(0)]
    glow: LinearRgba,
    /// The core's colour.
    #[uniform(0)]
    core: LinearRgba,
    /// The beam's direction, face to hit, in world space.
    #[uniform(0)]
    axis: Vec3,
    /// The beam's length in engine units.
    #[uniform(0)]
    length: f32,
    /// The beam's [`MiningBeamLaser::flash`].
    #[uniform(0)]
    flash: f32,
}

impl Material for MiningBeamMaterial {
    fn fragment_shader() -> ShaderRef {
        "shaders/mining_beam.wesl".into()
    }

    fn alpha_mode(&self) -> bevy::prelude::AlphaMode {
        bevy::prelude::AlphaMode::Add
    }

    fn enable_prepass() -> bool {
        false
    }

    fn enable_shadows() -> bool {
        false
    }
}

/// The queries the pulse finds and reads its target rock through.
type RockQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        Option<&'static EntityId>,
        &'static AsteroidDesignId,
        &'static Children,
    ),
    With<AsteroidMarker>,
>;
type RockNodeQuery<'w, 's> = Query<
    'w,
    's,
    (
        &'static Collider,
        &'static GlobalTransform,
        Option<&'static mut AsteroidField>,
        Option<&'static MinedOre>,
        Has<AsteroidRemesh>,
        Has<AsteroidFieldSeeding>,
    ),
    With<DamageMarks>,
>;

/// Where a beam meets an ore rock.
struct BeamAim {
    /// The rock's root, which carries its scenario id.
    rock: Entity,
    /// The rock's field node.
    node: Entity,
    /// The `.nova` asteroid the rock is, which an engine handler names.
    design: AsteroidDesignId,
    /// Where the ray meets the rock's collider, in world space.
    at: Vec3,
}

/// Aim every deployed emitter, publish its [`MiningBeamHit`], and pulse the
/// ones whose clock is due. Owed ore from several pulses into one rock in one
/// frame is merged before it is written.
#[expect(
    clippy::type_complexity,
    reason = "each emitter with its config, pose, clock and hit"
)]
fn pulse_mining_beams(
    time: Res<Time>,
    mut commands: Commands,
    mut q_emitters: Query<
        (
            Entity,
            &ChildOf,
            &MiningEmitter,
            &MiningSectionConfigHelper,
            &SectionCollider,
            &GlobalTransform,
            Option<&mut MiningPulseClock>,
            Option<&MiningBeamHit>,
        ),
        (With<MiningSectionMarker>, Without<SectionInactiveMarker>),
    >,
    q_inactive: Query<
        Entity,
        (
            With<SectionInactiveMarker>,
            Or<(With<MiningPulseClock>, With<MiningBeamHit>)>,
        ),
    >,
    q_rocks: RockQuery,
    mut q_nodes: RockNodeQuery,
    q_ids: Query<(&EntityId, &EntityTypeName)>,
    mut q_holds: Query<
        &mut ShipInventory,
        (With<AISpaceshipMarker>, Without<PlayerSpaceshipMarker>),
    >,
    items: Res<GameItems>,
    nova: Option<Res<ActiveEngineRules>>,
    mut rng: Option<Single<&mut WyRand, With<GlobalRng>>>,
) {
    for section in &q_inactive {
        commands
            .entity(section)
            .remove::<(MiningPulseClock, MiningBeamHit)>();
    }
    let mut owed: HashMap<Entity, MinedOre> = HashMap::new();
    for (section, &ChildOf(ship), emitter, config, collider, frame, clock, hit) in &mut q_emitters {
        if !emitter.is_deployed() {
            if clock.is_some() || hit.is_some() {
                commands
                    .entity(section)
                    .remove::<(MiningPulseClock, MiningBeamHit)>();
            }
            continue;
        }
        let (_, rotation, position) = frame.to_scale_rotation_translation();
        let (origin, direction) = mining_emitter_face(position, rotation, *collider);
        let aim = aim_beam(
            origin,
            direction,
            config.reach.to_engine(),
            &q_rocks,
            &q_nodes,
        );
        match &aim {
            Ok(aim) => {
                let now = MiningBeamHit { at: aim.at };
                if hit != Some(&now) {
                    commands.entity(section).insert(now);
                }
            }
            Err(_) => {
                if hit.is_some() {
                    commands.entity(section).remove::<MiningBeamHit>();
                }
            }
        }

        let interval = config.pulse_interval_seconds;
        // A pulse that comes due while the rock is being cut, or has no field
        // yet, waits: its clock stands at zero until the job lands, and it owes
        // that one pulse.
        let (rock_is_busy, lacks_field) = aim
            .as_ref()
            .ok()
            .and_then(|aim| q_nodes.get(aim.node).ok())
            .map_or((false, false), |(_, _, field, _, remeshing, seeding)| {
                (remeshing || field.is_none(), field.is_none() && !seeding)
            });
        let due = match clock {
            Some(mut clock) => {
                clock.0 -= time.delta_secs();
                let due = clock.0 <= 0.0;
                if due && rock_is_busy {
                    clock.0 = 0.0;
                } else if due {
                    clock.0 += interval;
                }
                due
            }
            None => {
                let next = if rock_is_busy { 0.0 } else { interval };
                commands.entity(section).insert(MiningPulseClock(next));
                true
            }
        };
        if !due {
            continue;
        }
        if let (true, Ok(aim)) = (lacks_field, &aim) {
            commands.entity(aim.node).insert(AsteroidFieldSeedRequest);
        }
        if rock_is_busy {
            continue;
        }
        let mut held = Vec::new();
        let outcome = aim.as_ref().map_err(|&refusal| refusal).map(|aim| {
            carve(
                aim,
                direction,
                config.carve_radius_cells,
                &items,
                &mut commands,
                &mut q_nodes,
                (q_holds.get_mut(ship).ok().as_deref_mut(), &mut held),
                &mut owed,
                nova.as_deref(),
                rng.as_deref_mut().map(|rng| &mut **rng),
            )
        });
        match &outcome {
            Ok(corners) => debug!("pulse_mining_beams: {section:?} flipped {corners} corner(s)"),
            Err(refusal @ MiningRefusalType::OffTarget) => {
                info!("pulse_mining_beams: {section:?} refused: {refusal:?}");
                if let Ok((ship_id, ship_type_name)) = q_ids.get(ship) {
                    commands.fire::<OnMiningMissedEvent>(OnStopCompleteEventInfo {
                        id: ship_id.0.clone(),
                        type_name: ship_type_name.0.clone(),
                    });
                }
            }
        }
        if let (Ok(aim), Ok(corners)) = (&aim, &outcome) {
            if *corners > 0 {
                fire_on_mined(&mut commands, &q_ids, aim, ship, *corners);
            }
        }
        if !held.is_empty() {
            commands.trigger(MinedIntoHold {
                entity: ship,
                stacks: held,
            });
        }
        commands.trigger(MiningPulse {
            entity: section,
            outcome,
        });
    }
    for (node, ore) in owed {
        commands.entity(node).insert(ore);
    }
}

/// The checks of [`MiningRefusalType`] in order, for a beam leaving `origin`
/// along `direction` and reaching `reach` engine units.
fn aim_beam(
    origin: Vec3,
    direction: Vec3,
    reach: f32,
    q_rocks: &RockQuery,
    q_nodes: &RockNodeQuery,
) -> Result<BeamAim, MiningRefusalType> {
    let ray = RayCast3d::new(
        origin,
        Dir3::new(direction).expect("an emitter face points one way"),
        reach,
    );
    let (distance, _, rock, node, design) = q_rocks
        .iter()
        .filter_map(|(rock, id, design, children)| {
            let node = children.iter().find(|child| q_nodes.contains(*child))?;
            let (rock_collider, frame, ..) =
                q_nodes.get(node).expect("the node was found in this query");
            let (_, rock_rotation, rock_position) = frame.to_scale_rotation_translation();
            // Every deployed emitter scans every rock each frame. A hull's exact cast walks
            // its points many times over, its box at the same pose once, and
            // the box holds the whole collider: a ray that misses the box
            // within reach misses the rock.
            let bound = rock_collider.aabb(rock_position, rock_rotation, 0.0);
            ray.aabb_intersection_at(&Aabb3d {
                min: bound.min.into(),
                max: bound.max.into(),
            })?;
            let (distance, _) = rock_collider.cast_ray(
                rock_position,
                rock_rotation,
                origin,
                direction,
                reach,
                true,
            )?;
            Some((distance, id, rock, node, design))
        })
        .min_by(|a, b| {
            a.0.total_cmp(&b.0)
                .then_with(|| match (a.1, b.1) {
                    (Some(a), Some(b)) => a.0.cmp(&b.0),
                    (Some(_), None) => std::cmp::Ordering::Less,
                    (None, Some(_)) => std::cmp::Ordering::Greater,
                    (None, None) => std::cmp::Ordering::Equal,
                })
                .then_with(|| a.2.to_bits().cmp(&b.2.to_bits()))
        })
        .ok_or(MiningRefusalType::OffTarget)?;
    Ok(BeamAim {
        rock,
        node,
        design: design.clone(),
        at: origin + direction * distance,
    })
}

/// Fire `OnMined` for one pulse that flipped `corners`: the rock is the
/// passive subject, the ship whose beam cut it the other party. It names no
/// item, since the yield is the cargo the handlers rolled, and names the
/// `.nova` asteroid those handlers matched.
///
/// A rock or ship without a scenario id (a code-built fixture) is skipped
/// with a debug line, not a payload with empty keys: the entity filter fails
/// closed on an empty id, so such an event could never match a handler and
/// would only mislead a log reader.
fn fire_on_mined(
    commands: &mut Commands,
    q_ids: &Query<(&EntityId, &EntityTypeName)>,
    aim: &BeamAim,
    ship: Entity,
    corners: u32,
) {
    let (Ok((rock_id, _)), Ok((ship_id, ship_type_name))) = (q_ids.get(aim.rock), q_ids.get(ship))
    else {
        debug!(
            "pulse_mining_beams: rock {:?} or ship {ship:?} has no scenario id; OnMined skipped",
            aim.rock
        );
        return;
    };
    commands.fire::<OnMinedEvent>(MinedEventInfo {
        id: rock_id.0.clone(),
        other_id: ship_id.0.clone(),
        other_type_name: ship_type_name.0.clone(),
        item: None,
        count: corners,
        asteroid: Some(aim.design.0.clone()),
    });
}

/// Carve one pulse into the rock `aim` meets, which has its field and no
/// remesh in flight: march a sphere of `radius_cells` along the beam
/// `direction` until it flips solid corners. Returns the corners
/// flipped, and rolls the rock's cargo tables once per corner. An AI ship's
/// `hold` takes what it has room for and `held` lists it; the rest is owed
/// in `owed`.
#[expect(
    clippy::too_many_arguments,
    reason = "the pulse, the rock, the cutting ship's hold and the cargo owed"
)]
fn carve(
    aim: &BeamAim,
    direction: Vec3,
    radius_cells: f32,
    items: &GameItems,
    commands: &mut Commands,
    q_nodes: &mut RockNodeQuery,
    (hold, held): (Option<&mut ShipInventory>, &mut Vec<(ItemDesignId, u32)>),
    owed: &mut HashMap<Entity, MinedOre>,
    nova: Option<&ActiveEngineRules>,
    rng: Option<&mut WyRand>,
) -> u32 {
    let (_, frame, field, mined, ..) = q_nodes
        .get_mut(aim.node)
        .expect("the node was found in this query");
    let mut field = field.expect("a pulse waits for the rock's field");
    let (_, rock_rotation, _) = frame.to_scale_rotation_translation();
    let to_local = frame.affine().inverse();
    let at = to_local.transform_point3(aim.at);
    let local_direction = (rock_rotation.inverse() * direction).normalize_or_zero();
    let cell = field.solid().cell_size();
    let radius = radius_cells * cell;
    // The collider a pristine rock carries is the convex hull of its surface,
    // so the hit can stand over a hollow. March the sphere along the beam,
    // one cell a step, until it meets solid material. An empty step flips
    // nothing and removes nothing.
    let steps = (2.0 * field.solid().half_extent() / cell).ceil() as u32;
    let corners = (0..=steps)
        .map(|step| at + local_direction * (step as f32 * cell))
        .find_map(|centre| {
            let flipped = field.mine(centre, radius);
            (flipped > 0).then_some(flipped)
        })
        .unwrap_or(0);
    if corners == 0 {
        return 0;
    }
    commands.trigger(CarveSpew {
        entity: aim.node,
        at: aim.at,
        radius: radius * frame.scale().max_element(),
        kind: DamageType::Kinetic,
    });
    let Some(tables) = nova.and_then(|world| world.asteroid_mined_tables(aim.design.as_str()))
    else {
        return corners;
    };
    let rng = rng.expect("mining rolls cargo from the seeded GlobalRng");
    let mut stock = BTreeMap::<ItemDesignId, u32>::new();
    for _ in 0..corners {
        for table in &tables {
            for (item, count) in GameNovaWorld::roll_cargo_items(table, rng) {
                *stock.entry(item).or_default() += count;
            }
        }
    }
    if let Some(hold) = hold {
        let cut = held;
        for (item, count) in &mut stock {
            let room = hold.free_g(items) / items.design(item).mass_g.max(1);
            let held = (*count).min(room);
            if held > 0 {
                hold.add(items, item, held);
                *count -= held;
                cut.push((item.clone(), held));
            }
        }
        stock.retain(|_, count| *count > 0);
    }
    if !stock.is_empty() {
        let pulse = MinedOre {
            stock,
            at,
            normal: -local_direction,
        };
        match owed.get_mut(&aim.node) {
            Some(pending) => pending.absorb(pulse),
            None => {
                let mut total = mined.cloned().unwrap_or(MinedOre {
                    stock: BTreeMap::new(),
                    ..pulse.clone()
                });
                total.absorb(pulse);
                owed.insert(aim.node, total);
            }
        }
    }
    corners
}

/// The emitter's own beam and spark node ids, held so a kill can despawn them
/// by id regardless of observer order against `detach_destroyed_body`: the
/// wreck detach reparents every child onto the wreck piece before despawning
/// the section, and the piece's freeze refuses to save a raw mesh node that
/// names no saved art type (`frozen_piece::collect_art_nodes`), which is
/// exactly what the beam is.
#[derive(Component, Debug)]
struct MiningBeamNodes {
    laser: Entity,
    sparks: Option<Entity>,
}

/// Give every new live emitter its drawn beam, hidden, and its idle spark
/// emitter. An app with no particle effects gets the beam alone.
fn insert_mining_beam_laser(
    add: On<Add<MiningEmitter>>,
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<MiningBeamMaterial>>,
    effects: Option<ResMut<Assets<EffectAsset>>>,
    mut mesh: Local<Option<Handle<Mesh>>>,
    mut sparks: Local<Option<Handle<EffectAsset>>>,
) {
    let mesh = mesh
        .get_or_insert_with(|| {
            meshes.add(
                Cylinder::new(MINING_BEAM_RADIUS, 1.0)
                    .mesh()
                    .resolution(24)
                    .without_caps(),
            )
        })
        .clone();
    let laser = commands
        .spawn((
            Name::new("Mining Beam"),
            MiningBeamLaser { flash: 0.0 },
            Mesh3d(mesh),
            MeshMaterial3d(materials.add(MiningBeamMaterial {
                glow: MINING_BEAM_GLOW,
                core: MINING_BEAM_CORE,
                axis: Vec3::Y,
                length: 1.0,
                flash: 0.0,
            })),
            NotShadowCaster,
            Transform::default(),
            Visibility::Hidden,
            ChildOf(add.entity),
        ))
        .id();
    let Some(mut effects) = effects else {
        commands.entity(add.entity).insert(MiningBeamNodes {
            laser,
            sparks: None,
        });
        return;
    };
    let effect = sparks
        .get_or_insert_with(|| effects.add(build_spark_effect()))
        .clone();
    let sparks_entity = commands
        .spawn((
            Name::new("Mining Beam Sparks"),
            MiningBeamSparks,
            ParticleEffect::new(effect),
            EffectProperties::default(),
            EffectSpawner::new(&idle_spark_spawner()),
            Transform::default(),
            ChildOf(add.entity),
        ))
        .id();
    commands.entity(add.entity).insert(MiningBeamNodes {
        laser,
        sparks: Some(sparks_entity),
    });
}

/// Despawn the destroyed emitter's drawn beam and spark emitter by id before
/// the wreck detach can carry them onto the piece. Targeting ids rather than
/// the current child tree means this does not depend on running before or
/// after `detach_destroyed_body`: whichever runs first, the beam is gone by
/// the time anything freezes the piece.
fn despawn_mining_beam_on_destroy(
    add: On<Add<IntegrityDestroyMarker>>,
    mut commands: Commands,
    q_nodes: Query<&MiningBeamNodes>,
) {
    let Ok(nodes) = q_nodes.get(add.entity) else {
        return;
    };
    commands.entity(nodes.laser).try_despawn();
    if let Some(sparks) = nodes.sparks {
        commands.entity(sparks).try_despawn();
    }
}

/// The idle spawner every spark emitter is minted with: one burst, held until
/// a pulse resets it.
fn idle_spark_spawner() -> SpawnerSettings {
    SpawnerSettings::once(MINING_SPARK_COUNT.into()).with_emit_on_start(false)
}

/// The spark graph: a cone of short, hot streaks thrown back off the hit
/// toward the emitter, slowing, shrinking and cooling to nothing.
fn build_spark_effect() -> EffectAsset {
    let writer = ExprWriter::new();

    let outward = writer.prop(writer.add_property(SPARK_OUTWARD_PROPERTY, Vec3::Y.into()));
    let right = writer.prop(writer.add_property(SPARK_RIGHT_PROPERTY, Vec3::X.into()));
    let up = writer.prop(writer.add_property(SPARK_UP_PROPERTY, Vec3::Z.into()));

    let turn = writer.rand(ScalarType::Float) * writer.lit(TAU);
    let lean = writer.rand(ScalarType::Float) * writer.lit(MINING_SPARK_CONE);
    let sideways = (right * turn.clone().cos() + up * turn.sin()) * lean.clone().sin();
    let direction = outward * lean.cos() + sideways;
    let speed = writer
        .lit(MINING_SPARK_SPEED_MIN)
        .uniform(writer.lit(MINING_SPARK_SPEED_MAX));
    let lifetime = writer
        .lit(MINING_SPARK_LIFETIME_MIN)
        .uniform(writer.lit(MINING_SPARK_LIFETIME_MAX));

    let init_pos = SetAttributeModifier::new(Attribute::POSITION, writer.lit(Vec3::ZERO).expr());
    let init_vel = SetAttributeModifier::new(Attribute::VELOCITY, (direction * speed).expr());
    let init_age = SetAttributeModifier::new(Attribute::AGE, writer.lit(0.).expr());
    let init_lifetime = SetAttributeModifier::new(Attribute::LIFETIME, lifetime.expr());
    let drag = LinearDragModifier::new(writer.lit(MINING_SPARK_DRAG).expr());

    // White-hot at the hit, the beam's green as it flies, gone at the end.
    let mut color = bevy_hanabi::Gradient::new();
    color.add_key(0.0, Vec4::new(6.0, 9.0, 6.5, 1.0));
    color.add_key(0.3, Vec4::new(1.0, 4.2, 2.2, 1.0));
    color.add_key(1.0, Vec4::new(0.0, 0.6, 0.3, 0.0));
    let mut size = bevy_hanabi::Gradient::new();
    size.add_key(0.0, Vec3::new(MINING_SPARK_LENGTH, MINING_SPARK_WIDTH, 1.0));
    size.add_key(1.0, Vec3::new(0.0, 0.0, 1.0));

    EffectAsset::new(MINING_SPARK_CAPACITY, idle_spark_spawner(), writer.finish())
        .with_name("mining_beam_sparks")
        .with_simulation_space(SimulationSpace::Global)
        .with_alpha_mode(bevy_hanabi::AlphaMode::Add)
        .init(init_pos)
        .init(init_vel)
        .init(init_age)
        .init(init_lifetime)
        .update(drag)
        .render(OrientModifier::new(OrientMode::AlongVelocity))
        .render(ColorOverLifetimeModifier {
            gradient: color,
            blend: ColorBlendMode::default(),
            mask: ColorBlendMask::default(),
        })
        .render(SizeOverLifetimeModifier {
            gradient: size,
            screen_space_size: false,
        })
}

/// Stretch each drawn beam from its emitter face to its [`MiningBeamHit`] and
/// fade its flare, or hide it when the section has none.
fn draw_mining_beams(
    time: Res<Time>,
    mut materials: ResMut<Assets<MiningBeamMaterial>>,
    mut q_lasers: Query<(
        &ChildOf,
        &mut MiningBeamLaser,
        &MeshMaterial3d<MiningBeamMaterial>,
        &mut Transform,
        &mut Visibility,
    )>,
    q_sections: Query<(&GlobalTransform, &SectionCollider, Option<&MiningBeamHit>)>,
) {
    for (&ChildOf(section), mut laser, material, mut transform, mut visibility) in &mut q_lasers {
        let Ok((frame, collider, hit)) = q_sections.get(section) else {
            continue;
        };
        let (face, _) = mining_emitter_face(Vec3::ZERO, Quat::IDENTITY, *collider);
        let Some((target, direction)) = hit.and_then(|hit| {
            let target = frame.affine().inverse().transform_point3(hit.at);
            (target - face)
                .try_normalize()
                .map(|direction| (target, direction))
        }) else {
            laser.flash = 0.0;
            visibility.set_if_neq(Visibility::Hidden);
            continue;
        };
        let length = face.distance(target);
        transform.set_if_neq(Transform {
            translation: (face + target) * 0.5,
            rotation: Quat::from_rotation_arc(Vec3::Y, direction),
            scale: Vec3::new(1.0, length, 1.0),
        });
        visibility.set_if_neq(Visibility::Inherited);
        laser.flash = (laser.flash - time.delta_secs() / MINING_BEAM_FLASH_SECONDS).max(0.0);
        let axis = frame.rotation() * direction;
        // Written only on a change, so a steady beam re-uploads nothing.
        let now = (axis, length, laser.flash);
        let drawn = materials
            .get(&material.0)
            .map(|drawn| (drawn.axis, drawn.length, drawn.flash));
        if drawn != Some(now) {
            if let Some(mut drawn) = materials.get_mut(&material.0) {
                (drawn.axis, drawn.length, drawn.flash) = now;
            }
        }
    }
}

/// Flare the drawn beam and throw a burst of sparks off the hit, on every
/// pulse that passes its checks. A tier with particles off throws no sparks.
fn flash_mining_beam(
    pulse: On<MiningPulse>,
    tier: Option<Res<GraphicsBudget>>,
    q_sections: Query<(
        &GlobalTransform,
        &SectionCollider,
        &MiningBeamHit,
        &Children,
    )>,
    mut q_lasers: Query<&mut MiningBeamLaser>,
    mut q_sparks: Query<
        (&mut Transform, &mut EffectProperties, &mut EffectSpawner),
        With<MiningBeamSparks>,
    >,
) {
    if pulse.outcome.is_err() {
        return;
    }
    let Ok((frame, collider, hit, children)) = q_sections.get(pulse.entity) else {
        return;
    };
    let sparks = tier.as_deref().is_none_or(|tier| tier.particles);
    let (_, rotation, position) = frame.to_scale_rotation_translation();
    let (face, _) = mining_emitter_face(position, rotation, *collider);
    // Hanabi carries a new particle's velocity through the emitter's whole
    // transform, and the sparks emitter is a child of the section. The fan's
    // basis is therefore handed in the SECTION's frame, as its origin is:
    // handed in world space it was turned a second time, and the sparks left
    // back up the beam only from a section that stood unrotated in the world.
    let to_section = frame.affine().inverse();
    let outward = to_section
        .transform_vector3(face - hit.at)
        .normalize_or(Vec3::Y);
    let (right, up) = outward.any_orthonormal_pair();
    let local_hit = to_section.transform_point3(hit.at);
    for child in children.iter() {
        if let Ok(mut laser) = q_lasers.get_mut(child) {
            laser.flash = 1.0;
        }
        if !sparks {
            continue;
        }
        if let Ok((mut transform, mut properties, mut spawner)) = q_sparks.get_mut(child) {
            transform.translation = local_hit;
            properties.set(SPARK_OUTWARD_PROPERTY, outward.into());
            properties.set(SPARK_RIGHT_PROPERTY, right.into());
            properties.set(SPARK_UP_PROPERTY, up.into());
            spawner.reset();
        }
    }
}

/// Play one sound per pulse: the section's pulse sound at its hit for a pulse
/// that passes its checks, its refusal sound at the emitter face for a refused
/// one. In the world on every ship, the player's own included.
fn play_mining_pulse_sfx(
    pulse: On<MiningPulse>,
    asset_server: Res<AssetServer>,
    q_sections: Query<(
        &MiningSectionConfigHelper,
        &GlobalTransform,
        &SectionCollider,
        Option<&MiningBeamHit>,
    )>,
    mut commands: Commands,
) {
    let Ok((config, frame, collider, hit)) = q_sections.get(pulse.entity) else {
        return;
    };
    let (sound, at) = match (pulse.outcome, hit) {
        (Ok(_), Some(hit)) => (&config.pulse_sound, hit.at),
        (Ok(_), None) => return,
        (Err(_), _) => {
            let (_, rotation, position) = frame.to_scale_rotation_translation();
            let (face, _) = mining_emitter_face(position, rotation, *collider);
            (&config.refusal_sound, face)
        }
    };
    commands.trigger(PlaySound {
        sound: sound.resolve(&asset_server),
        category: SoundCategoryType::Mining,
        at: SoundAt::Point(at),
    });
}

/// Turn the ore a rock owes into queued canisters once its carve is drawn and
/// collided with; hand an exhausted rock's queue to a drop at its last pose.
fn release_mined_ore(
    remeshed: On<AsteroidRemeshed>,
    mut commands: Commands,
    mut q_nodes: Query<(
        &GlobalTransform,
        &ChildOf,
        Option<&MinedOre>,
        Option<&mut MinedCanisterQueue>,
    )>,
    q_parents: Query<&ChildOf>,
    q_frames: Query<&GlobalTransform>,
    items: Res<GameItems>,
) {
    let node = remeshed.entity;
    let Ok((frame, &ChildOf(root), owed, queue)) = q_nodes.get_mut(node) else {
        return;
    };
    let mut waiting = queue.map_or_else(VecDeque::new, |queue| queue.waiting.clone());
    if let Some(owed) = owed {
        waiting.extend(
            CargoCanister::pack(&items, &owed.stock)
                .into_iter()
                .map(|canister| MinedCanister {
                    canister,
                    at: owed.at,
                    normal: owed.normal,
                }),
        );
        commands.entity(node).remove::<MinedOre>();
    }
    if waiting.is_empty() {
        return;
    }
    let queue = MinedCanisterQueue { waiting };
    if !remeshed.exhausted {
        commands.entity(node).insert(queue);
        return;
    }
    // The rock is despawned after this: its queue moves to a drop that keeps
    // the rock's last pose, under the rock's own parent so a sector retirement
    // still takes it.
    let parent = q_parents.get(root).ok().map(|&ChildOf(parent)| parent);
    let local = match parent.and_then(|parent| q_frames.get(parent).ok()) {
        Some(parent_frame) => frame.reparented_to(parent_frame),
        None => frame.compute_transform(),
    };
    let mut drop = commands.spawn((ore_drop(queue), local, *frame));
    if let Some(parent) = parent {
        drop.insert(ChildOf(parent));
    }
}

/// The spare places for a canister that finds `birth` taken, nearest first,
/// each with the point on the beam it stands beside: on the beam behind
/// `birth`, and on two rings round it, all facing out along `facing`'s X.
fn birth_places(birth: Vec3, facing: Quat) -> Vec<(Vec3, Vec3)> {
    let mut places: Vec<(Vec3, Vec3)> = (0..MINED_CANISTER_ROWS)
        .flat_map(|row| {
            let beam = birth + facing * Vec3::X * (row as f32 * MINED_CANISTER_OFFSET);
            [(0.0, 1), (1.0, 6), (2.0, 12)]
                .into_iter()
                .flat_map(move |(ring, count)| {
                    (0..count).map(move |place| {
                        let round = Quat::from_rotation_x(TAU * place as f32 / count as f32);
                        let beside = round * Vec3::Y * (ring * MINED_CANISTER_RING);
                        (beam + facing * beside, beam)
                    })
                })
        })
        .collect();
    places.sort_by(|(a, _), (b, _)| {
        a.distance_squared(birth)
            .total_cmp(&b.distance_squared(birth))
    });
    places
}

/// Drop the front canister of every queue at its birth point, or at the
/// nearest free one of its [`birth_places`]. A place is free when no solid
/// collider is inside a canister-sized box there and no canister centre is
/// within a canister diagonal of it. A sensor is not solid: a trigger area
/// round the rock would else hold its ore for good. One canister per queue per
/// frame; a queue with no free place at all waits. The rock itself never
/// blocks its queue: the birth point is the first one on the way out where it
/// leaves the box room.
#[expect(
    clippy::type_complexity,
    reason = "each queue with its owner's pose and the rock's motion"
)]
fn eject_mined_canisters(
    mut commands: Commands,
    spatial: SpatialQuery,
    mut q_queues: Query<(
        Entity,
        &mut MinedCanisterQueue,
        &GlobalTransform,
        Has<MinedOreDrop>,
        Option<&ChildOf>,
        Option<&MinedDropDrift>,
    )>,
    q_motion: Query<(&GlobalTransform, &LinearVelocity, &AngularVelocity)>,
    q_rocks: Query<(&Collider, &Position, &Rotation, &ColliderAabb)>,
    q_canisters: Query<&GlobalTransform, With<CargoCanister>>,
    q_sensors: Query<(), With<Sensor>>,
    q_carved: Query<(), With<AsteroidField>>,
    mut canister_ids: ResMut<CargoCanisterIdAllocator>,
) {
    let size = CARGO_CANISTER_SIZE;
    let shape = Collider::cuboid(size.x, size.y, size.z);
    let mut born: Vec<Vec3> = Vec::new();
    for (owner, mut queue, frame, drop, child_of, drift) in &mut q_queues {
        let front = queue
            .waiting
            .front()
            .expect("a MinedCanisterQueue is never empty");
        let (_, rotation, _) = frame.to_scale_rotation_translation();
        let normal = rotation * front.normal;
        let cut = frame.transform_point(front.at);
        let facing = Quat::from_rotation_arc(Vec3::X, normal);
        let mut birth = cut + normal * MINED_CANISTER_OFFSET;
        if let Ok((rock, position, rotation, bounds)) = q_rocks.get(owner) {
            let across = (bounds.max - bounds.min).length();
            let tries = (across / MINED_CANISTER_OFFSET) as u32 + 2;
            birth = (1..=tries)
                .map(|step| cut + normal * (step as f32 * MINED_CANISTER_OFFSET))
                .find(|at| {
                    !intersection_test(rock, position.0, *rotation, &shape, *at, facing)
                        .expect("a rock and a box can be tested against each other")
                })
                .expect("a rock ends inside its own bounds");
        }
        let is_free = |at: Vec3| {
            let crowded = q_canisters
                .iter()
                .map(GlobalTransform::translation)
                .chain(born.iter().copied())
                .any(|centre| centre.distance(at) < size.length());
            !crowded
                && spatial
                    .shape_intersections(&shape, at, facing, &SpatialQueryFilter::default())
                    .iter()
                    .all(|&hit| q_sensors.contains(hit))
        };
        // A carved rock's collider is only its surface, so a box deep inside
        // the solid touches nothing: rock between the beam and the place says
        // the place is in there.
        let is_in_rock = |at: Vec3, beam: Vec3| {
            Dir3::new_and_length(at - beam).is_ok_and(|(way, distance)| {
                spatial
                    .cast_ray_predicate(
                        beam,
                        way,
                        distance,
                        true,
                        &SpatialQueryFilter::default(),
                        &|hit| q_carved.contains(hit),
                    )
                    .is_some()
            })
        };
        let place = if is_free(birth) {
            Some(birth)
        } else {
            birth_places(birth, facing)
                .into_iter()
                .find(|&(at, beam)| is_free(at) && !is_in_rock(at, beam))
                .map(|(at, _)| at)
        };
        let Some(birth) = place else {
            trace!("eject_mined_canisters: {owner:?} waits, cut {cut}, no room near {birth}");
            continue;
        };
        let rock_velocity = match (drop, child_of) {
            (false, Some(&ChildOf(root))) => {
                q_motion
                    .get(root)
                    .map_or(Vec3::ZERO, |(pose, linear, angular)| {
                        rigid_body_point_velocity(linear.0, angular.0, pose.translation(), birth)
                    })
            }
            _ => drift.map_or(Vec3::ZERO, |drift| drift.0),
        };
        let MinedCanister { canister, .. } =
            queue.waiting.pop_front().expect("the front was read above");
        commands.spawn((
            cargo_canister(
                canister,
                Transform::from_translation(birth).with_rotation(facing),
                rock_velocity + normal * MINED_CANISTER_SPEED,
                AssetRef::from(MINED_CANISTER_MESH),
            ),
            canister_ids.mint(),
            ScenarioScopedMarker,
        ));
        born.push(birth);
        if queue.waiting.is_empty() {
            if drop {
                commands.entity(owner).despawn();
            } else {
                commands.entity(owner).remove::<MinedCanisterQueue>();
            }
        }
    }
}

/// Panic when the mined canister model fails to load: a canister that draws
/// nothing hides ore in plain sight.
fn check_mined_canister_mesh(
    asset_server: Res<AssetServer>,
    mut handle: Local<Option<Handle<WorldAsset>>>,
    mut loaded: Local<bool>,
) {
    if *loaded {
        return;
    }
    let handle =
        handle.get_or_insert_with(|| AssetRef::from(MINED_CANISTER_MESH).resolve(&asset_server));
    match asset_server.load_state(handle.id()) {
        bevy::asset::LoadState::Loaded => *loaded = true,
        bevy::asset::LoadState::Failed(error) => {
            panic!("mined canister mesh {MINED_CANISTER_MESH} failed to load: {error}")
        }
        _ => {}
    }
}

/// System set for the beam pulse, the drawn beam and the canister ejector, on
/// `Update` after [`MiningSectionSystems`], whose deploy state the pulse reads.
/// It runs between the two [`AsteroidCarveSystems`]: a pulse only changes a
/// field with no remesh in flight, and a rock under held gunfire is free only
/// from the landing of one cut to the start of the next.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct MiningSystems;

/// Adds the mining sections' beams, their pulse sound, the ore release and
/// the canister ejector.
#[derive(Default, Clone, Debug)]
pub struct MiningPlugin {
    /// Whether the beam and its sparks are drawn and the mined canister model
    /// is loaded and checked (false on headless rigs, which draw none of it).
    pub render: bool,
}

impl Plugin for MiningPlugin {
    fn build(&self, app: &mut App) {
        trace!("MiningPlugin: build");

        app.add_observer(release_mined_ore);
        // Audio, not render: registered regardless of the render flag.
        app.add_observer(play_mining_pulse_sfx);
        app.configure_sets(
            Update,
            MiningSystems
                .after(MiningSectionSystems)
                .after(AsteroidCarveSystems::Land)
                .before(AsteroidCarveSystems::Start),
        );
        app.add_systems(
            Update,
            (pulse_mining_beams, eject_mined_canisters)
                .chain()
                .in_set(MiningSystems),
        );
        if self.render {
            app.add_plugins(MaterialPlugin::<MiningBeamMaterial>::default());
            app.add_observer(insert_mining_beam_laser);
            app.add_observer(despawn_mining_beam_on_destroy);
            app.add_observer(flash_mining_beam);
            app.add_systems(
                Update,
                (
                    draw_mining_beams
                        .after(pulse_mining_beams)
                        .in_set(MiningSystems),
                    check_mined_canister_mesh,
                ),
            );
        }
    }
}
