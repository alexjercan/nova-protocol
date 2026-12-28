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
//! fires one `OnMined` with the corner count and no item.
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
            Err(refusal) => info!("pulse_mining_beams: {section:?} refused: {refusal:?}"),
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

#[cfg(test)]
mod tests {
    use avian3d::prelude::*;
    use bevy_rand::prelude::*;
    use nova_events::prelude::*;
    use nova_gameplay::test_support::{
        settle, test_asteroid_rules, test_items, unfinished_integrity_physics_app,
    };

    use super::*;
    use crate::{
        actions::scoped_entities,
        objects::{asteroid_carve::SEED_DUE_STEPS, asteroid_kind::KIND_ROCK},
        prelude::*,
        test_support::drain_spawns,
    };

    /// Frames a seed, remesh or drain may take before the test calls it hung.
    /// A cap that names a hang, not a budget.
    const FRAME_CAP: usize = 20_000;

    /// Every pulse, in order: the section that pulsed and what it did.
    #[derive(Resource, Default)]
    struct Pulses(Vec<(Entity, Result<u32, MiningRefusalType>)>);

    impl Pulses {
        fn paid(&self) -> u32 {
            self.0.iter().filter_map(|(_, outcome)| outcome.ok()).sum()
        }

        fn of(&self, section: Entity) -> Vec<Result<u32, MiningRefusalType>> {
            self.0
                .iter()
                .filter(|(each, _)| *each == section)
                .map(|(_, outcome)| *outcome)
                .collect()
        }
    }

    /// How many validated remeshes and exhaustions the rocks reported.
    #[derive(Resource, Default)]
    struct Remeshes(u32);

    /// Every `OnMined` payload fired, in order.
    #[derive(Resource, Default)]
    struct Mined(Vec<serde_json::Value>);

    impl Mined {
        /// The `count` of each event, in order.
        fn counts(&self) -> Vec<u32> {
            self.0
                .iter()
                .map(|data| u32::try_from(data["count"].as_u64().unwrap()).unwrap())
                .collect()
        }
    }

    /// The corners of each pulse that flipped any, in order: the pulses that
    /// must each fire one `OnMined`.
    fn mined_pulses(pulses: &Pulses) -> Vec<u32> {
        pulses
            .0
            .iter()
            .filter_map(|(_, outcome)| outcome.ok().filter(|corners| *corners > 0))
            .collect()
    }

    /// Every sound played, in order: its category, whether it was placed at a
    /// live beam hit, whether it was placed at an emitter face, and the path
    /// it loads.
    #[derive(Resource, Default)]
    struct Played(Vec<(SoundCategoryType, bool, bool, Option<String>)>);

    #[test]
    fn a_custom_asteroid_carves_and_reports_but_only_active_rules_pay() {
        let generated = |seed| {
            ScenarioWorldType::Generated(GeneratedWorldConfig {
                seed,
                bounds: None,
                extent: WorldExtentType::Unbounded,
                interface: InterfaceFeatureType::ALL.to_vec(),
            })
        };
        let unpaid = cut_custom_asteroid(ScenarioWorldType::void(&[]), false, false);
        for (shape, local, reward) in [
            (generated(Some(42)), false, false),
            (generated(None), false, true),
            (ScenarioWorldType::void(&[]), true, true),
        ] {
            assert_eq!(
                unpaid,
                cut_custom_asteroid(shape, local, reward),
                "scope cannot change the cut"
            );
        }
    }

    fn cut_custom_asteroid(shape: ScenarioWorldType, local: bool, reward: bool) -> Vec<u32> {
        use nova_lang::{
            compile::{compile_world, ModPackage},
            parser::parse_nova,
        };
        let handler = "on OnAsteroidMined { filter asteroid(id = demo/rock) spawn_canister(cargo = demo/drop) }";
        let local_handler = if local { handler } else { "" };
        let world_shape = match &shape {
            ScenarioWorldType::Void(_) => "void(interface = [])",
            ScenarioWorldType::Generated(world) if world.seed.is_some() => {
                "generated(seed = 42, bounds = none, extent = unbounded)"
            }
            ScenarioWorldType::Generated(_) => {
                "generated(seed = none, bounds = none, extent = unbounded)"
            }
        };
        let file = parse_nova(&format!(r#"
item demo/ore {{ name = "Ore", description = "Ore", category = material, mass_g = 600, target_price_cr = 10 }}
asteroid demo/rock {{ kind = rock }}
cargo demo/drop {{ items = [{{ item = demo/ore, qty = 4 }}] }}
world {{ {handler} }}
scenario demo/cut {{
  name = "Cut"
  description = "Cut fixture."
  role = chapter
  cubemap = "skyboxes/test.ktx2"
  world = {world_shape}
  {local_handler}
}}
"#)).unwrap();
        let mut app = mining_app();
        let (rock, node) = spawn_rock_at(
            &mut app,
            "demo/rock",
            KIND_ROCK,
            Meters(200.0),
            Meters3::ZERO,
        );
        app.world_mut()
            .entity_mut(rock)
            .insert(AsteroidDesignId("demo/rock".into()));
        let mut items = test_items().iter().cloned().collect::<Vec<_>>();
        let mut ore = test_items()
            .design(&ItemDesignId::from("base/StoneOre"))
            .clone();
        let id = ItemDesignId::from("demo/ore");
        ore.id = id.clone();
        items.push(ore);
        let world = app.world_mut();
        world.insert_resource(GameItems::new(items));
        world.insert_resource(GameNovaWorld(
            compile_world(&[ModPackage {
                id: "demo".into(),
                namespace: "demo".into(),
                dependencies: vec![],
                external: Vec::new(),
                files: vec![file],
            }])
            .unwrap(),
        ));
        let scenario = ScenarioConfig::new("demo/cut", "Cut", "skyboxes/test.ktx2".into(), shape);
        crate::loader::spawn_scenario_handlers(world, &scenario, None);
        let ship = spawn_player(&mut app, node, 2.0);
        let emitter = spawn_emitter(&mut app, ship, Vec3::ZERO, 0.0, 0.1);
        app.world_mut()
            .entity_mut(emitter)
            .insert(MiningSectionHeld(true));
        let mut released = false;
        for _ in 0..FRAME_CAP {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(1));
            let paid = app.world().resource::<Pulses>().paid();
            if paid > 0 && !released {
                app.world_mut()
                    .entity_mut(emitter)
                    .insert(MiningSectionHeld(false));
                released = true;
            }
            let world = app.world_mut();
            let pending = world.query::<&MinedOre>().iter(world).count()
                + world.query::<&MinedCanisterQueue>().iter(world).count();
            if released && pending == 0 && world.resource::<Remeshes>().0 > 0 {
                break;
            }
        }
        let cut = app.world().resource::<Pulses>().paid();
        assert!(cut > 1, "delivery guard: the pulses cut {cut} corner(s)");
        assert_eq!(
            drifting(app.world_mut(), &id),
            if reward { 4 * cut } else { 0 }
        );
        assert_eq!(canisters(app.world_mut()).is_empty(), !reward);
        assert_eq!(ore_in_world(app.world_mut(), &"base/StoneOre".into()), 0);
        assert!(app.world().resource::<Remeshes>().0 > 0);
        let corners = mined_pulses(app.world().resource::<Pulses>());
        let mined = app.world().resource::<Mined>();
        assert!(
            !corners.is_empty(),
            "delivery guard: no pulse flipped corners"
        );
        assert_eq!(mined.counts(), corners);
        for data in &mined.0 {
            assert_eq!(data["id"], "demo/rock");
            assert_eq!(data["other_id"], "player");
            assert_eq!(data["asteroid"], "demo/rock");
            assert!(data.get("item").is_none(), "{data}");
        }
        corners
    }

    fn mining_app() -> App {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins((
            AsteroidPlugin { render: false },
            AsteroidCarvePlugin,
            SectionAnimationPlugin,
            MiningSectionPlugin { render: false },
            MiningPlugin { render: false },
            // Mining rolls its cargo tables from the one seeded GlobalRng.
            EntropyPlugin::<WyRand>::with_seed(0u64.to_ne_bytes()),
        ));
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        // Not pulled in by MiningPlugin itself: only NovaGameplayPlugin owns
        // it in a real app, which this minimal rig never adds.
        app.init_resource::<CargoCanisterIdAllocator>();
        app.init_resource::<Pulses>();
        app.init_resource::<Remeshes>();
        app.init_resource::<Played>();
        app.init_resource::<Mined>();
        app.insert_resource(test_items());
        app.insert_resource(test_asteroid_rules());
        app.init_asset::<AudioSource>();
        app.add_observer(|pulse: On<MiningPulse>, mut pulses: ResMut<Pulses>| {
            pulses.0.push((pulse.entity, pulse.outcome));
        });
        app.add_observer(|event: On<GameEvent>, mut mined: ResMut<Mined>| {
            if event.name() == OnMinedEvent::name() {
                mined
                    .0
                    .push(event.info().data.clone().expect("OnMined has a payload"));
            }
        });
        app.add_observer(
            |sfx: On<PlaySound>,
             server: Res<AssetServer>,
             q_hits: Query<&MiningBeamHit>,
             q_faces: Query<(&GlobalTransform, &SectionCollider), With<MiningSectionMarker>>,
             mut played: ResMut<Played>| {
                let at_hit = q_hits.iter().any(|hit| sfx.at == SoundAt::Point(hit.at));
                let at_face = q_faces.iter().any(|(frame, collider)| {
                    let (_, rotation, position) = frame.to_scale_rotation_translation();
                    let (face, _) = mining_emitter_face(position, rotation, *collider);
                    sfx.at == SoundAt::Point(face)
                });
                let path = server.get_path(sfx.sound.id()).map(|path| path.to_string());
                played.0.push((sfx.category, at_hit, at_face, path));
            },
        );
        app.add_observer(|_: On<AsteroidRemeshed>, mut remeshes: ResMut<Remeshes>| {
            remeshes.0 += 1;
        });
        app.finish();
        app
    }

    /// A separate, smaller rig for the one test that kills a mining section.
    ///
    /// `freeze_detached_piece` refuses a piece with no `DetachedPieceSource`,
    /// and `stamp_detached_piece_source` - the only thing that stamps one -
    /// is registered inside `SpaceshipSectionPlugin`, not exposed any
    /// narrower, so this pulls that plugin in instead of the bare
    /// `MiningSectionPlugin` the other mining tests share.
    ///
    /// `MiningPlugin { render: true }` is not added: it also wires
    /// `check_mined_canister_mesh`, a headless safety check that loads a real
    /// glb this harness carries no asset source for. The laser observer only
    /// needs `Assets<MiningBeamMaterial>` to exist, not the material's own
    /// `MaterialPlugin`, so both are registered by hand.
    ///
    /// Kept apart from [`mining_app`] so none of this reaches the rest of
    /// this module's tests.
    fn mining_render_app() -> App {
        let mut app = unfinished_integrity_physics_app();
        app.add_plugins((
            AsteroidPlugin { render: false },
            AsteroidCarvePlugin,
            SpaceshipSectionPlugin { render: false },
            MiningPlugin { render: false },
            // The destroyed-section wreck path needs the one seeded GlobalRng
            // `detach_destroyed_body` requires to leave a piece behind.
            EntropyPlugin::<WyRand>::with_seed(0u64.to_ne_bytes()),
        ));
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<CargoCanisterIdAllocator>();
        app.insert_resource(test_items());
        app.insert_resource(test_asteroid_rules());
        app.init_asset::<AudioSource>();
        app.init_asset::<MiningBeamMaterial>();
        app.add_observer(insert_mining_beam_laser);
        app.add_observer(despawn_mining_beam_on_destroy);
        app.finish();
        app
    }

    /// An authored 200 m rock of `kind` at the origin: its root and its field
    /// node.
    fn spawn_rock(app: &mut App, kind: &str) -> (Entity, Entity) {
        spawn_rock_at(app, "rock", kind, Meters(200.0), Meters3::ZERO)
    }

    /// An authored rock `id` of `kind` and `radius` at `position`: its root
    /// and its field node.
    fn spawn_rock_at(
        app: &mut App,
        id: &str,
        kind: &str,
        radius: Meters,
        position: Meters3,
    ) -> (Entity, Entity) {
        let authored = ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: id.to_string(),
                name: "Rock".to_string(),
                position,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                design: AsteroidDesignId(format!("base/{}", kind)),
                kind: kind.into(),
                destroy_sound: None,
                radius,
                // A path, as authored content names it: the frozen rock's
                // round trip below writes it.
                texture: AssetRef::from("base/textures/asteroid.png"),
                initial_velocity: MetersPerSecond3::ZERO,
                seed: None,
                lock_signature: None,
            }),
        };
        authored.action(
            &mut app.world_mut().resource_mut::<NovaEventWorld>(),
            &GameEventInfo::default(),
        );
        drain_spawns(app.world_mut());
        settle(app);
        let [root] = scoped_entities(app.world_mut(), id)[..] else {
            panic!("the authored id must resolve to one rock");
        };
        let node = app
            .world()
            .get::<Children>(root)
            .expect("the rock has its field node")
            .iter()
            .find(|child| app.world().get::<DamageMarks>(*child).is_some())
            .expect("the field node takes marks");
        (root, node)
    }

    /// The provisional base emitter's stats, pulsing every `interval` seconds.
    fn emitter_config(interval: f32) -> MiningSectionConfig {
        MiningSectionConfig {
            render_mesh: AssetRef::default(),
            render_mesh_transform: None,
            pulse_sound: AssetRef::from("base/sounds/mining_pulse.wav"),
            refusal_sound: AssetRef::from("base/sounds/radar_deny.wav"),
            door_open_sound: AssetRef::from("base/sounds/mining_door_open.wav"),
            door_close_sound: AssetRef::from("base/sounds/mining_door_close.wav"),
            reach: Meters(100.0),
            pulse_interval_seconds: interval,
            carve_radius_cells: 1.5,
        }
    }

    /// A player ship `player` with no travel lock whose centre is `gap`
    /// engine units plus half a cell off the rock collider's `+X` bound.
    fn spawn_player(app: &mut App, node: Entity, gap: f32) -> Entity {
        let aabb = *app
            .world()
            .get::<ColliderAabb>(node)
            .expect("the field node carries the rock's collider");
        let centre = aabb.center();
        app.world_mut()
            .spawn((
                PlayerSpaceshipMarker,
                EntityId("player".to_string()),
                EntityTypeName("spaceship".to_string()),
                Transform::from_xyz(aabb.max.x + gap + 0.5, centre.y, centre.z),
                Visibility::default(),
            ))
            .id()
    }

    /// A one-cell emitter at `offset` on `ship` whose -Z face turns by `aim`
    /// about Y from facing -X, the rock's side. No tracks, so it deploys the
    /// frame its ship holds the key.
    fn spawn_emitter(app: &mut App, ship: Entity, offset: Vec3, aim: f32, interval: f32) -> Entity {
        spawn_emitter_of(app, ship, offset, aim, emitter_config(interval))
    }

    fn spawn_emitter_of(
        app: &mut App,
        ship: Entity,
        offset: Vec3,
        aim: f32,
        config: MiningSectionConfig,
    ) -> Entity {
        let facing_rock = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let emitter = app
            .world_mut()
            .spawn((
                mining_section(config),
                SectionAnimations::default(),
                SectionCollider::Cuboid { size: Vec3::ONE },
                Transform::from_translation(offset)
                    .with_rotation(Quat::from_rotation_y(aim) * facing_rock),
                ChildOf(ship),
            ))
            .id();
        settle(app);
        emitter
    }

    /// Ore of `item` the world holds anywhere between a pulse and a hold:
    /// owed on a rock, queued for birth, or drifting in a canister.
    fn ore_in_world(world: &mut World, item: &ItemDesignId) -> u32 {
        let owed: u32 = world
            .query::<&MinedOre>()
            .iter(world)
            .map(|owed| owed.stock.get(item).copied().unwrap_or(0))
            .sum();
        let queued: u32 = world
            .query::<&MinedCanisterQueue>()
            .iter(world)
            .flat_map(MinedCanisterQueue::canisters)
            .map(|canister| held(canister, item))
            .sum();
        owed + queued + drifting(world, item)
    }

    fn held(canister: &CargoCanister, item: &ItemDesignId) -> u32 {
        canister
            .stacks()
            .filter(|(each, _)| *each == item)
            .map(|(_, count)| count)
            .sum()
    }

    fn drifting(world: &mut World, item: &ItemDesignId) -> u32 {
        world
            .query::<&CargoCanister>()
            .iter(world)
            .map(|canister| held(canister, item))
            .sum()
    }

    fn canisters(world: &mut World) -> Vec<Entity> {
        world
            .query_filtered::<Entity, With<CargoCanister>>()
            .iter(world)
            .collect()
    }

    /// A pulse that comes due while the rock is being cut is not lost: it
    /// fires once, as the cut lands, and takes its material.
    #[test]
    fn a_pulse_due_during_a_cut_fires_when_the_cut_lands() {
        let mut app = mining_app();
        let (_, node) = spawn_rock(&mut app, KIND_ROCK);
        // Inside the rock's box: the untouched rock collides as its hull, which
        // stands well over the surface that the first cut uncovers.
        let ship = spawn_player(&mut app, node, -1.0);
        // An interval no run below reaches, so each pulse is one set here.
        let [upper, lower] =
            [0.2, -0.2].map(|up| spawn_emitter(&mut app, ship, Vec3::Y * up, 0.0, 1000.0));
        for emitter in [upper, lower] {
            app.world_mut()
                .entity_mut(emitter)
                .insert(MiningSectionHeld(true));
        }
        let run_until = |app: &mut App, what: &str, done: fn(&World, Entity) -> bool| {
            for _ in 0..FRAME_CAP {
                if done(app.world(), node) {
                    return;
                }
                app.update();
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            panic!("never: {what}");
        };
        app.update();
        run_until(&mut app, "the field is there", |world, node| {
            world.get::<AsteroidField>(node).is_some()
        });
        app.world_mut()
            .entity_mut(upper)
            .insert(MiningPulseClock(0.0));
        run_until(&mut app, "the first cut starts", |world, node| {
            world.get::<AsteroidRemesh>(node).is_some()
        });

        let before = app.world().resource::<Pulses>().of(lower).len();
        app.world_mut()
            .entity_mut(lower)
            .insert(MiningPulseClock(0.0));
        app.update();
        assert!(app.world().get::<AsteroidRemesh>(node).is_some());
        assert_eq!(
            app.world().resource::<Pulses>().of(lower).len(),
            before,
            "it pulsed into a rock that is being cut"
        );
        assert_eq!(app.world().get::<MiningPulseClock>(lower).unwrap().0, 0.0);

        run_until(&mut app, "the first cut lands", |world, node| {
            world.get::<AsteroidRemesh>(node).is_none()
        });
        for _ in 0..3 {
            app.update();
        }
        let pulses = app.world().resource::<Pulses>().of(lower);
        assert_eq!(pulses.len(), before + 1, "{pulses:?}");
        assert!(
            pulses[before].is_ok_and(|corners| corners > 0),
            "{pulses:?}"
        );
    }

    /// Held gunfire keeps a rock in one cut after the other. A due pulse of a
    /// beam on the same rock gets in before each next cut.
    #[test]
    fn a_beam_digs_a_rock_that_is_shot_all_the_time() {
        const CUTS: u32 = 8;
        let mut app = mining_app();
        let (_, node) = spawn_rock(&mut app, KIND_ROCK);
        let ship = spawn_player(&mut app, node, -1.0);
        let config = MiningSectionConfig {
            // A dig here is most of the authored reach deep: this beam has to
            // meet the floor of its own hole for all of the cuts.
            reach: Meters(2_000.0),
            // Shorter than the shortest cut, so a pulse is due at each landing.
            ..emitter_config(0.01)
        };
        let emitter = spawn_emitter_of(&mut app, ship, Vec3::ZERO, 0.0, config);
        app.world_mut()
            .entity_mut(emitter)
            .insert(MiningSectionHeld(true));
        let dug = |app: &App| mined_pulses(app.world().resource::<Pulses>()).len() as u32;
        // The cuts and digs from the first dig on, once the beam is out.
        let mut first = None;
        for shot in 0..FRAME_CAP {
            // A new crater each frame, away from the beam.
            let turn = shot as f32 * 0.1;
            app.world_mut()
                .get_mut::<DamageMarks>(node)
                .expect("the node takes marks")
                .0
                .push(DamageMark {
                    at: Vec3::new(-0.5, turn.sin(), turn.cos()).normalize(),
                    radius: 0.02,
                });
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(1));
            let cuts = app.world().resource::<Remeshes>().0;
            if first.is_none() && dug(&app) > 0 {
                first = Some((cuts, dug(&app)));
            }
            if first.is_some_and(|(before, _)| cuts >= before + CUTS) {
                break;
            }
        }
        let (_, before) = first.expect("delivery guard: the beam digs");
        let digs = dug(&app) - before;
        assert!(
            digs >= CUTS - 1,
            "{digs} digs during {CUTS} cuts: {:?}",
            app.world().resource::<Pulses>().of(emitter)
        );
    }

    /// Two emitters held on an untouched rock each ask for its field and take
    /// nothing, then owe one stone ore per flipped corner, pulsing in the
    /// same frames. No canister exists before a validated remesh, every
    /// canister holds only stone ore, and at every frame the ore owed, queued
    /// and drifting equals what the pulses reported. Each pulse that flipped
    /// corners fired one `OnMined` with that count and no item; the asking
    /// pulses fired none.
    #[test]
    fn mined_ore_is_paid_per_flipped_corner_only_after_the_remesh_lands() {
        let mut app = mining_app();
        let (_, node) = spawn_rock(&mut app, KIND_ROCK);
        let ship = spawn_player(&mut app, node, 5.0);
        let upper = spawn_emitter(&mut app, ship, Vec3::Y, 0.0, 1.0);
        let lower = spawn_emitter(&mut app, ship, Vec3::NEG_Y, 0.0, 1.0);
        for emitter in [upper, lower] {
            app.world_mut()
                .entity_mut(emitter)
                .insert(MiningSectionHeld(true));
        }

        app.update();
        assert!(
            app.world().resource::<Pulses>().0.is_empty(),
            "the first pulses on an untouched rock wait for its field"
        );

        let mut released = false;
        for _ in 0..FRAME_CAP {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(1));
            let paid = app.world().resource::<Pulses>().paid();
            let world = app.world_mut();
            assert_eq!(
                ore_in_world(world, &ItemDesignId::from("base/StoneOre")),
                paid
            );
            let drifting_now = canisters(world);
            if !drifting_now.is_empty() {
                assert!(
                    world.resource::<Remeshes>().0 > 0,
                    "a canister was born before any remesh landed"
                );
            }
            if paid > 0 && !released {
                for emitter in [upper, lower] {
                    world.entity_mut(emitter).insert(MiningSectionHeld(false));
                }
                released = true;
            }
            let pending = world.query::<&MinedOre>().iter(world).count()
                + world.query::<&MinedCanisterQueue>().iter(world).count();
            if released && pending == 0 && !drifting_now.is_empty() {
                break;
            }
        }

        let pulses = app.world().resource::<Pulses>();
        let paid = pulses.paid();
        assert!(paid > 0, "the held beams never took material");
        let mined = app.world().resource::<Mined>();
        assert_eq!(mined.counts(), mined_pulses(pulses));
        for data in &mined.0 {
            assert_eq!(data["asteroid"], "base/rock");
            assert!(data.get("item").is_none(), "{data}");
        }
        for emitter in [upper, lower] {
            assert!(
                pulses
                    .of(emitter)
                    .iter()
                    .any(|outcome| outcome.is_ok_and(|corners| corners > 0)),
                "{emitter:?} never took material: {:?}",
                pulses.of(emitter)
            );
        }
        let world = app.world_mut();
        assert_eq!(drifting(world, &ItemDesignId::from("base/StoneOre")), paid);
        let mut minted = Vec::new();
        for canister in canisters(world) {
            let id = world
                .get::<CargoCanisterRuntimeId>(canister)
                .expect("each mined canister has a runtime id")
                .0;
            assert!(!minted.contains(&id), "mining reused canister id {id}");
            minted.push(id);
            let held: Vec<_> = world
                .get::<CargoCanister>(canister)
                .unwrap()
                .stacks()
                .collect();
            assert!(
                held.iter()
                    .all(|(item, _)| *item == &ItemDesignId::from("base/StoneOre")),
                "{held:?}"
            );
            assert!(world.get::<ScenarioScopedMarker>(canister).is_some());
        }
    }

    /// A beam that swings cuts a narrow hole with bent walls, and its last pulse
    /// lands on one of them. All the ore comes out: none stays on the rock.
    #[test]
    fn ore_cut_off_the_wall_of_a_narrow_hole_comes_out() {
        let stone = ItemDesignId::from("base/StoneOre");
        let mut app = mining_app();
        let (_, node) = spawn_rock_at(&mut app, "rock", KIND_ROCK, Meters(25.0), Meters3::ZERO);
        let ship = spawn_player(&mut app, node, 1.0);
        let emitter = spawn_emitter(&mut app, ship, Vec3::ZERO, 0.0, 0.1);
        let mut out = 0;
        for frame in 0..4_000 {
            app.world_mut()
                .entity_mut(emitter)
                .insert(MiningSectionHeld(frame < 3_000));
            let phase = frame as f32 / 128.0;
            app.world_mut()
                .get_mut::<Transform>(ship)
                .expect("the ship has a place")
                .rotation = Quat::from_rotation_y(phase.sin() * 0.2)
                * Quat::from_rotation_z(phase.cos() * 0.15);
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(1));
            // Each canister is taken as it comes out, so none is in the way.
            out += drifting(app.world_mut(), &stone);
            for canister in canisters(app.world_mut()) {
                app.world_mut().despawn(canister);
            }
        }
        let paid = app.world().resource::<Pulses>().paid();
        assert!(paid > 50, "the beam cut only {paid}");
        let left = ore_in_world(app.world_mut(), &stone);
        assert_eq!((out, left), (paid, 0), "ore out and ore left on the rock");
    }

    /// An AI ship's held beam cuts its ore straight into its own hold, and
    /// only the corners past the hold's room are owed to the rock. The hold
    /// has room for one unit and the first cut flips more corners than that:
    /// at every frame the hold and the ore the world holds together equal
    /// what the pulses reported, no canister exists while the hold has room,
    /// and the hold stops at one. `MinedIntoHold` reports exactly the units
    /// the hold took, never the owed rest.
    #[test]
    fn an_ai_ships_beam_cuts_ore_into_its_hold_until_the_hold_is_full() {
        let mut app = mining_app();
        let (_, node) = spawn_rock(&mut app, KIND_ROCK);
        let ship = spawn_player(&mut app, node, 5.0);
        let ore = ItemDesignId::from("base/StoneOre");
        let items = test_items();
        let room = 1;
        let hold = ShipInventory::new(&items, items.design(&ore).mass_g * room, []);
        app.world_mut()
            .entity_mut(ship)
            .remove::<PlayerSpaceshipMarker>()
            .insert((AISpaceshipMarker, hold));
        let emitter = spawn_emitter(&mut app, ship, Vec3::ZERO, 0.0, 1.0);
        app.world_mut()
            .entity_mut(emitter)
            .insert(MiningSectionHeld(true));
        #[derive(Resource, Default)]
        struct Reported(Vec<MinedIntoHold>);
        app.init_resource::<Reported>().add_observer(
            |cut: On<MinedIntoHold>, mut log: ResMut<Reported>| {
                log.0.push(cut.event().clone());
            },
        );

        let held = |world: &World| world.get::<ShipInventory>(ship).unwrap().count(&ore);
        let reported = |world: &World| -> u32 {
            world
                .resource::<Reported>()
                .0
                .iter()
                .inspect(|cut| assert_eq!(cut.entity, ship))
                .flat_map(|cut| &cut.stacks)
                .map(|(item, count)| {
                    assert_eq!(item, &ore);
                    *count
                })
                .sum()
        };
        for _ in 0..FRAME_CAP {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(1));
            let paid = app.world().resource::<Pulses>().paid();
            let in_hold = held(app.world());
            assert_eq!(
                reported(app.world()),
                in_hold,
                "a report is what the hold took"
            );
            let world = app.world_mut();
            assert_eq!(in_hold + ore_in_world(world, &ore), paid);
            if in_hold < room {
                assert!(
                    canisters(world).is_empty(),
                    "a canister was born while the hold had room"
                );
            }
            if paid > room {
                break;
            }
        }
        assert_eq!(held(app.world()), room, "the hold fills to its room");
        assert!(
            app.world().resource::<Pulses>().paid() > room,
            "the beam kept cutting past the hold's room"
        );
    }

    /// Three emitters on one held ship: one aimed at the rock, one turned
    /// away from it pulsing twice as often, and one destroyed. Each deployed
    /// emitter pulses on its own clock and aim: the aimed one takes material
    /// and carries a beam hit, the turned one refuses every pulse as off
    /// target and carries none, and the destroyed one never pulses. Released,
    /// neither pulses again and no hit is left.
    #[test]
    fn every_deployed_emitter_pulses_on_its_own_aim_and_clock() {
        let mut app = mining_app();
        // Too thick for one cut to pierce, so the beam still meets it after.
        let (_, node) = spawn_rock_at(&mut app, "rock", KIND_ROCK, Meters(25.0), Meters3::ZERO);
        let ship = spawn_player(&mut app, node, 1.0);
        let aimed = spawn_emitter(&mut app, ship, Vec3::ZERO, 0.0, 1.0);
        let turned = spawn_emitter(&mut app, ship, Vec3::Y, std::f32::consts::PI, 0.5);
        let destroyed = spawn_emitter(&mut app, ship, Vec3::NEG_Y, 0.0, 1.0);
        app.world_mut()
            .entity_mut(destroyed)
            .insert(SectionInactiveMarker);
        for emitter in [aimed, turned, destroyed] {
            app.world_mut()
                .entity_mut(emitter)
                .insert(MiningSectionHeld(true));
        }

        for _ in 0..FRAME_CAP {
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(1));
            let pulses = app.world().resource::<Pulses>();
            if pulses.paid() > 0 && pulses.of(turned).len() > 1 {
                break;
            }
        }
        let pulses = app.world().resource::<Pulses>();
        let from_aimed = pulses.of(aimed);
        let from_turned = pulses.of(turned);
        assert!(from_aimed.iter().all(Result::is_ok), "{from_aimed:?}");
        assert!(pulses.paid() > 0, "the aimed emitter never took material");
        assert!(
            from_turned
                .iter()
                .all(|outcome| *outcome == Err(MiningRefusalType::OffTarget)),
            "{from_turned:?}"
        );
        assert!(
            from_turned.len() > from_aimed.len(),
            "the faster clock pulsed no more: {} vs {}",
            from_turned.len(),
            from_aimed.len()
        );
        assert!(pulses.of(destroyed).is_empty());
        assert!(app.world().get::<MiningBeamHit>(aimed).is_some());
        assert!(app.world().get::<MiningBeamHit>(turned).is_none());
        assert!(app.world().get::<MiningBeamHit>(destroyed).is_none());

        for emitter in [aimed, turned, destroyed] {
            app.world_mut()
                .entity_mut(emitter)
                .insert(MiningSectionHeld(false));
        }
        let before = app.world().resource::<Pulses>().0.len();
        for _ in 0..120 {
            app.update();
        }
        assert_eq!(app.world().resource::<Pulses>().0.len(), before);
        assert!(app.world().get::<MiningBeamHit>(aimed).is_none());
    }

    /// A held ship's emitters play one sound for every pulse, in the world as
    /// a Mining sound: the authored pulse sound at the beam's hit
    /// for a pulse that passes its checks, and the authored refusal sound at
    /// the emitter face for a refused one. The turned emitter refuses every
    /// pulse, and its held key plays the refusal once a pulse, not a frame.
    #[test]
    fn only_a_pulse_that_passes_its_checks_plays_the_pulse_sound() {
        let mut app = mining_app();
        let (_, node) = spawn_rock(&mut app, KIND_ROCK);
        let ship = spawn_player(&mut app, node, 5.0);
        let aimed = spawn_emitter(&mut app, ship, Vec3::ZERO, 0.0, 1.0);
        let turned = spawn_emitter(&mut app, ship, Vec3::Y, std::f32::consts::PI, 0.5);
        for emitter in [aimed, turned] {
            app.world_mut()
                .entity_mut(emitter)
                .insert(MiningSectionHeld(true));
        }

        // Three game seconds and a little: four pulses from the aimed emitter,
        // the first of which cuts through the small rock, and seven from the
        // turned one.
        for _ in 0..185 {
            app.update();
        }
        let pulses = &app.world().resource::<Pulses>().0;
        let passed = pulses.iter().filter(|(_, outcome)| outcome.is_ok()).count();
        let refused = pulses.len() - passed;
        assert!(passed >= 1, "{pulses:?}");
        assert!(refused >= 1, "{pulses:?}");
        let played = &app.world().resource::<Played>().0;
        assert_eq!(played.len(), pulses.len(), "{played:?}");
        let mut pulse_sounds = 0;
        for (category, at_hit, at_face, path) in played {
            assert_eq!(*category, SoundCategoryType::Mining);
            match path.as_deref() {
                Some("base/sounds/mining_pulse.wav") => {
                    assert!(*at_hit, "a pulse sound was not placed at the beam hit");
                    pulse_sounds += 1;
                }
                Some("base/sounds/radar_deny.wav") => {
                    assert!(
                        *at_face,
                        "a refusal sound was not placed at the emitter face"
                    );
                }
                other => panic!("a pulse played {other:?}"),
            }
        }
        assert_eq!(pulse_sounds, passed, "{played:?}");
    }

    /// A weapon's crater remeshes the rock like a pulse does, and pays
    /// nothing: no ore is owed, queued or drifting after it lands.
    #[test]
    fn a_combat_carve_remeshes_the_rock_and_pays_no_ore() {
        let mut app = mining_app();
        let (_, node) = spawn_rock(&mut app, KIND_ROCK);
        app.world_mut()
            .get_mut::<DamageMarks>(node)
            .expect("the node takes marks")
            .0
            .push(DamageMark {
                at: Vec3::X,
                radius: 0.3,
            });

        for _ in 0..FRAME_CAP {
            if app.world().resource::<Remeshes>().0 > 0 {
                break;
            }
            app.update();
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(
            app.world().resource::<Remeshes>().0 > 0,
            "delivery guard: the crater must remesh"
        );
        app.update();
        let world = app.world_mut();
        for item in [
            "base/StoneOre",
            "base/IronOre",
            "base/WaterIce",
            "base/CarbonOre",
        ] {
            let item = ItemDesignId::from(item);
            assert_eq!(ore_in_world(world, &item), 0, "{item:?}");
        }
        assert!(world.resource::<Mined>().0.is_empty());
    }

    /// A 5 m rock `near` of `near_kind` whose centre is 35 m off the `+X`
    /// surface, on the `X` axis, of a 200 m rock `far` of `far_kind` at the
    /// origin: the near and far field nodes.
    fn spawn_rock_pair(app: &mut App, near_kind: &str, far_kind: &str) -> (Entity, Entity) {
        let (_, far) = spawn_rock_at(app, "far", far_kind, Meters(200.0), Meters3::ZERO);
        let world = app.world();
        let bound = world.get::<ColliderAabb>(far).unwrap().max.x;
        let (_, rotation, position) = world
            .get::<GlobalTransform>(far)
            .unwrap()
            .to_scale_rotation_translation();
        let (distance, _) = world
            .get::<Collider>(far)
            .unwrap()
            .cast_ray(
                position,
                rotation,
                Vec3::X * (bound + 1.0),
                Vec3::NEG_X,
                f32::MAX,
                true,
            )
            .expect("the X axis meets the far rock");
        let surface = Meters::from_engine(bound + 1.0 - distance);
        let (_, near) = spawn_rock_at(
            app,
            "near",
            near_kind,
            Meters(5.0),
            Meters3::new(surface.get() + 35.0, 0.0, 0.0),
        );
        let gap = app.world().get::<ColliderAabb>(near).unwrap().min.x - surface.to_engine();
        assert!(
            gap > 0.5,
            "delivery guard: the rocks must not touch, gap {gap}"
        );
        (near, far)
    }

    /// The emitter's face ray: its origin and direction.
    fn beam_ray(app: &App, emitter: Entity) -> (Vec3, Vec3) {
        let world = app.world();
        let frame = world.get::<GlobalTransform>(emitter).unwrap();
        let collider = world.get::<SectionCollider>(emitter).unwrap();
        let (_, rotation, position) = frame.to_scale_rotation_translation();
        mining_emitter_face(position, rotation, *collider)
    }

    /// How far along the emitter's face ray it meets the rock `node`'s
    /// collider within the emitter's reach, or `None` for a miss.
    fn beam_distance(app: &App, emitter: Entity, node: Entity) -> Option<f32> {
        let (origin, direction) = beam_ray(app, emitter);
        let world = app.world();
        let reach = world
            .get::<MiningSectionConfigHelper>(emitter)
            .unwrap()
            .reach
            .to_engine();
        let (_, rotation, position) = world
            .get::<GlobalTransform>(node)
            .unwrap()
            .to_scale_rotation_translation();
        world
            .get::<Collider>(node)
            .unwrap()
            .cast_ray(position, rotation, origin, direction, reach, true)
            .map(|(distance, _)| distance)
    }

    /// Whether a pulse asked the rock `node` for its field: the request, the
    /// seed it starts, or the field it lands.
    fn asked_for_field(app: &App, node: Entity) -> bool {
        let world = app.world();
        world.get::<AsteroidFieldSeedRequest>(node).is_some()
            || world.get::<AsteroidFieldSeeding>(node).is_some()
            || world.get::<AsteroidField>(node).is_some()
    }

    /// With no travel lock, an emitter whose beam meets two ore rocks within
    /// reach mines the nearer one: its first pulse asks for that rock's field
    /// and its beam hit lies on that rock. The rock behind is never asked.
    #[test]
    fn the_nearest_asteroid_on_the_beam_takes_the_pulse_without_a_lock() {
        let mut app = mining_app();
        let (near, far) = spawn_rock_pair(&mut app, KIND_ROCK, KIND_ROCK);
        let ship = spawn_player(&mut app, near, 1.0);
        let emitter = spawn_emitter(&mut app, ship, Vec3::ZERO, 0.0, 1.0);
        let to_near = beam_distance(&app, emitter, near).expect("the beam meets the near rock");
        let to_far = beam_distance(&app, emitter, far)
            .expect("delivery guard: the beam meets the far rock within reach");
        assert!(to_near < to_far, "{to_near} vs {to_far}");

        app.world_mut()
            .entity_mut(emitter)
            .insert(MiningSectionHeld(true));
        app.update();
        assert!(
            app.world().resource::<Pulses>().of(emitter).is_empty(),
            "the first pulse waits for the field"
        );
        let (origin, _) = beam_ray(&app, emitter);
        let hit = app
            .world()
            .get::<MiningBeamHit>(emitter)
            .expect("the beam meets the near rock")
            .at;
        assert!(
            (hit.distance(origin) - to_near).abs() < 1e-3,
            "the hit {hit} is not on the near rock"
        );
        assert!(
            asked_for_field(&app, near),
            "the near rock was never asked for its field"
        );
        assert!(
            !asked_for_field(&app, far),
            "the rock behind was asked for its field"
        );
    }

    /// Eight ore rocks ringed 80 m about the beam within reach of the emitter
    /// face, and an ore rock behind the target: the beam still takes the
    /// nearest rock on it and asks no other rock for its field.
    #[test]
    fn a_dense_field_leaves_the_nearest_rock_on_the_beam_the_target() {
        let mut app = mining_app();
        let (near, far) = spawn_rock_pair(&mut app, KIND_ROCK, KIND_ROCK);
        let centre = app
            .world()
            .get::<GlobalTransform>(near)
            .unwrap()
            .translation();
        let ring: Vec<Entity> = (0..8)
            .map(|step| {
                let angle = step as f32 * std::f32::consts::FRAC_PI_4;
                let across = Meters3::new(0.0, 80.0 * angle.cos(), 80.0 * angle.sin());
                let at = Meters3::from_engine(centre) + across;
                let id = format!("ring_{step}");
                let (_, node) = spawn_rock_at(&mut app, &id, KIND_ROCK, Meters(5.0), at);
                node
            })
            .collect();
        let ship = spawn_player(&mut app, near, 1.0);
        let emitter = spawn_emitter(&mut app, ship, Vec3::ZERO, 0.0, 1.0);
        let (origin, _) = beam_ray(&app, emitter);
        let reach = emitter_config(1.0).reach.to_engine();
        for &rock in &ring {
            let world = app.world();
            let (_, rotation, position) = world
                .get::<GlobalTransform>(rock)
                .unwrap()
                .to_scale_rotation_translation();
            let apart = world
                .get::<Collider>(rock)
                .unwrap()
                .distance_to_point(position, rotation, origin, true);
            assert!(
                apart < reach,
                "delivery guard: ring rock {rock:?} is {apart} from the face"
            );
            assert!(beam_distance(&app, emitter, rock).is_none());
        }
        let to_near = beam_distance(&app, emitter, near).expect("the beam meets the near rock");
        let to_far = beam_distance(&app, emitter, far)
            .expect("delivery guard: the beam meets the far rock within reach");
        assert!(to_near < to_far, "{to_near} vs {to_far}");

        app.world_mut()
            .entity_mut(emitter)
            .insert(MiningSectionHeld(true));
        app.update();
        assert!(
            app.world().resource::<Pulses>().of(emitter).is_empty(),
            "the first pulse waits for the field"
        );
        let hit = app
            .world()
            .get::<MiningBeamHit>(emitter)
            .expect("the beam meets the near rock")
            .at;
        assert!(
            (hit.distance(origin) - to_near).abs() < 1e-3,
            "the hit {hit} is not on the near rock"
        );
        assert!(asked_for_field(&app, near));
        for rock in ring.into_iter().chain([far]) {
            assert!(
                !asked_for_field(&app, rock),
                "{rock:?} was asked for its field"
            );
        }
    }

    /// With no rock on the beam within reach, a pulse is off target. A
    /// refused pulse asks for no field, owes nothing and leaves no beam hit.
    /// It plays the authored refusal sound once, at the emitter face.
    #[test]
    fn a_refused_pulse_changes_nothing() {
        fn pulse_once(app: &mut App, emitter: Entity) -> Result<u32, MiningRefusalType> {
            app.world_mut()
                .entity_mut(emitter)
                .insert(MiningSectionHeld(false));
            app.update();
            let before = app.world().resource::<Played>().0.len();
            app.world_mut()
                .entity_mut(emitter)
                .insert(MiningSectionHeld(true));
            app.update();
            let played = &app.world().resource::<Played>().0[before..];
            assert_eq!(played.len(), 1, "{played:?}");
            let (_, _, at_face, path) = &played[0];
            assert!(
                *at_face,
                "a refusal sound was not placed at the emitter face"
            );
            assert_eq!(path.as_deref(), Some("base/sounds/radar_deny.wav"));
            *app.world()
                .resource::<Pulses>()
                .of(emitter)
                .last()
                .expect("a deployed emitter pulses at once")
        }
        fn untouched(app: &mut App, node: Entity, emitter: Entity) {
            let world = app.world();
            assert!(world.get::<AsteroidFieldSeedRequest>(node).is_none());
            assert!(world.get::<AsteroidField>(node).is_none());
            assert!(world.get::<MinedOre>(node).is_none());
            assert!(world.get::<MiningBeamHit>(emitter).is_none());
            assert!(world.resource::<Mined>().0.is_empty());
        }

        let mut app = mining_app();
        let (_, node) = spawn_rock(&mut app, KIND_ROCK);
        let reach = emitter_config(1.0).reach.to_engine();
        let ship = spawn_player(&mut app, node, reach + 5.0);
        let emitter = spawn_emitter(&mut app, ship, Vec3::ZERO, 0.0, 1.0);
        assert_eq!(
            pulse_once(&mut app, emitter),
            Err(MiningRefusalType::OffTarget)
        );
        untouched(&mut app, node, emitter);

        let mut app = mining_app();
        let (_, node) = spawn_rock(&mut app, KIND_ROCK);
        let ship = spawn_player(&mut app, node, 5.0);
        let emitter = spawn_emitter(&mut app, ship, Vec3::ZERO, std::f32::consts::PI, 1.0);
        assert_eq!(
            pulse_once(&mut app, emitter),
            Err(MiningRefusalType::OffTarget)
        );
        untouched(&mut app, node, emitter);
    }

    /// A rock that runs out of material while every birth place of its
    /// canisters is blocked hands them to a drop that keeps them all and waits. Once the
    /// places clear, the drop lets them out first in, first out, one at a
    /// time, and despawns with the last: all 205 ore, none lost. A trigger area
    /// round the whole place never blocks the point.
    #[test]
    fn an_exhausted_rock_keeps_blocked_canisters_until_the_birth_places_clear() {
        let iron = ItemDesignId::from("base/IronOre");
        let mut app = mining_app();
        let sector = app
            .world_mut()
            .spawn((Transform::from_xyz(3.0, 0.0, 0.0), Visibility::default()))
            .id();
        let root = app
            .world_mut()
            .spawn((Transform::default(), Visibility::default(), ChildOf(sector)))
            .id();
        let node = app
            .world_mut()
            .spawn((
                Transform::default(),
                Visibility::default(),
                ChildOf(root),
                MinedOre {
                    stock: [(iron.clone(), 205)].into(),
                    at: Vec3::new(0.5, 0.0, 0.0),
                    normal: Vec3::X,
                },
            ))
            .id();
        let birth = Vec3::new(4.5, 0.0, 0.0);
        let blocker = app
            .world_mut()
            .spawn((
                RigidBody::Static,
                Collider::sphere(20.0),
                Transform::from_translation(birth),
            ))
            .id();
        app.world_mut().spawn((
            RigidBody::Static,
            Collider::sphere(50.0),
            Sensor,
            Transform::default(),
        ));
        settle(&mut app);

        app.world_mut().trigger(AsteroidRemeshed {
            entity: node,
            exhausted: true,
        });
        app.world_mut().entity_mut(root).despawn();
        for _ in 0..120 {
            app.update();
        }

        let world = app.world_mut();
        assert!(
            canisters(world).is_empty(),
            "a blocked birth spawned a canister"
        );
        let drops: Vec<_> = world
            .query_filtered::<(Entity, &MinedCanisterQueue, &ChildOf, &GlobalTransform), With<MinedOreDrop>>()
            .iter(world)
            .map(|(drop, queue, child_of, frame)| {
                let counts: Vec<u32> = queue
                    .canisters()
                    .map(|canister| held(canister, &iron))
                    .collect();
                (drop, counts, child_of.parent(), frame.translation())
            })
            .collect();
        let [(drop, counts, parent, at)] = &drops[..] else {
            panic!("the exhausted rock must leave one drop: {drops:?}");
        };
        assert_eq!(counts, &[100, 100, 5]);
        assert_eq!(*parent, sector);
        assert!(at.distance(Vec3::new(3.0, 0.0, 0.0)) < 1e-5, "{at}");
        assert!(world.get::<ScenarioScopedMarker>(*drop).is_some());
        let drop = *drop;

        world.entity_mut(blocker).despawn();
        let mut born = Vec::new();
        for _ in 0..FRAME_CAP {
            app.update();
            let world = app.world_mut();
            for canister in canisters(world) {
                if !born.iter().any(|(each, _)| *each == canister) {
                    let count = held(world.get::<CargoCanister>(canister).unwrap(), &iron);
                    assert!(world.get::<ScenarioScopedMarker>(canister).is_some());
                    born.push((canister, count));
                }
            }
            if world.get_entity(drop).is_err() {
                break;
            }
        }
        assert!(
            app.world().get_entity(drop).is_err(),
            "the drop never drained"
        );
        let counts: Vec<u32> = born.iter().map(|(_, count)| *count).collect();
        assert_eq!(counts, [100, 100, 5], "first in, first out, one at a time");
    }

    /// Every pulse that meets a rock cuts ore and lets out a canister of its
    /// own, the first one on an untouched rock too. The beam swings through a
    /// narrow hole and nobody takes a canister, so each one finds the last
    /// still in the way; none is born inside the rock.
    #[test]
    fn every_pulse_into_a_rock_lets_out_a_canister() {
        let stone = ItemDesignId::from("base/StoneOre");
        let mut app = mining_app();
        let (_, node) = spawn_rock_at(&mut app, "rock", KIND_ROCK, Meters(25.0), Meters3::ZERO);
        let ship = spawn_player(&mut app, node, 1.0);
        let emitter = spawn_emitter(&mut app, ship, Vec3::ZERO, 0.0, 1.0);
        let mut seen = Vec::new();
        for frame in 0..1_300 {
            app.world_mut()
                .entity_mut(emitter)
                .insert(MiningSectionHeld(frame < 1_200));
            let phase = frame as f32 / 128.0;
            app.world_mut()
                .get_mut::<Transform>(ship)
                .expect("the ship has a place")
                .rotation =
                Quat::from_rotation_y(phase.sin() * 0.2) * Quat::from_rotation_z(phase.cos() * 0.2);
            app.update();
            for canister in canisters(app.world_mut()) {
                if seen.contains(&canister) {
                    continue;
                }
                seen.push(canister);
                let world = app.world();
                let at = world.get::<Transform>(canister).unwrap().translation;
                let to_rock = world
                    .get::<GlobalTransform>(node)
                    .unwrap()
                    .affine()
                    .inverse();
                let field = world.get::<AsteroidField>(node).unwrap().solid();
                let depth = field.value_at(to_rock.transform_point3(at));
                assert!(
                    depth > 0.0,
                    "a canister was born in the rock at {at}: {depth}"
                );
            }
        }
        let pulses = app.world().resource::<Pulses>().of(emitter);
        assert!(pulses.len() > 15, "{pulses:?}");
        assert!(
            pulses
                .iter()
                .all(|outcome| outcome.is_ok_and(|corners| corners > 0)),
            "{pulses:?}"
        );
        assert_eq!(seen.len(), pulses.len(), "one canister for each pulse");
        let paid = app.world().resource::<Pulses>().paid();
        assert_eq!(drifting(app.world_mut(), &stone), paid);
    }

    /// What one frame of the carve chain leaves on `rock`: its whole frozen
    /// record (field, landed trimesh, seed or remesh in flight and the frames
    /// it has left) and every chunk the chain has thrown.
    fn carve_frame(world: &mut World, rock: Entity) -> String {
        let record = ron::to_string(&freeze_asteroid(world, rock).expect("the rock freezes"))
            .expect("a frozen rock writes");
        let mut chunks: Vec<String> = world
            .query_filtered::<Entity, With<RockChunkSurface>>()
            .iter(world)
            .collect::<Vec<_>>()
            .into_iter()
            .map(|chunk| {
                ron::to_string(&freeze_rock_chunk(world, chunk).expect("a chunk freezes"))
                    .expect("a frozen chunk writes")
            })
            .collect();
        chunks.sort();
        format!("{record}\n{}", chunks.join("\n"))
    }

    /// Frames a carve run covers: a seed and its remesh land, then a second
    /// crater's remesh lands on the surface the first left.
    const CARVE_RUN_FRAMES: usize = 8 * SEED_DUE_STEPS as usize;

    /// One carve run: a crater on frame 0 and a second on frame
    /// `CARVE_RUN_FRAMES / 2`, and, when `freeze_at` names a frame, the rock
    /// frozen through a written save and thawed after it. Returns
    /// [`carve_frame`] after every simulated frame.
    fn carve_run(freeze_at: Option<usize>) -> Vec<String> {
        let mut app = mining_app();
        let (mut rock, mut node) = spawn_rock(&mut app, KIND_ROCK);
        let mut frames = Vec::new();
        for frame in 0..CARVE_RUN_FRAMES {
            if frame == 0 || frame == CARVE_RUN_FRAMES / 2 {
                app.world_mut()
                    .get_mut::<DamageMarks>(node)
                    .expect("the node takes marks")
                    .0
                    .push(DamageMark {
                        at: if frame == 0 { Vec3::X } else { Vec3::Y },
                        radius: 0.3,
                    });
            }
            app.update();
            frames.push(carve_frame(app.world_mut(), rock));
            if freeze_at != Some(frame) {
                continue;
            }
            let world = app.world_mut();
            let frozen = freeze_asteroid(world, rock).expect("the rock freezes mid-carve");
            let pose = *world.get::<Transform>(rock).expect("the rock has a pose");
            let linear = *world.get::<LinearVelocity>(rock).expect("the rock moves");
            let angular = *world.get::<AngularVelocity>(rock).expect("the rock turns");
            world.entity_mut(rock).despawn();
            let frozen: FrozenAsteroid =
                ron::from_str(&ron::to_string(&frozen).expect("a frozen rock writes"))
                    .expect("a frozen rock reads");
            let geometry = prepare_frozen_asteroid(&frozen);
            rock = {
                let mut commands = world.commands();
                let mut thawed = commands.spawn((pose, Visibility::default(), linear, angular));
                thaw_asteroid(&mut thawed, frozen, geometry);
                thawed.id()
            };
            world.flush();
            node = world
                .get::<Children>(rock)
                .expect("the thawed rock has its field node")
                .iter()
                .find(|child| world.get::<DamageMarks>(*child).is_some())
                .expect("the field node takes marks");
            // A Load holds the clock while the thawed world takes its first
            // frame: no simulated time passes, so no job counts down.
            world.resource_mut::<Time<Virtual>>().pause();
            app.update();
            app.world_mut().resource_mut::<Time<Virtual>>().unpause();
        }
        frames
    }

    /// A rock saved and loaded on any frame of a carve - seed in flight,
    /// remesh in flight, or a landed crater with the next remesh in flight -
    /// holds the same field, trimesh, chunks and job countdown on every later
    /// frame as the rock that was never saved.
    #[test]
    fn a_rock_loaded_mid_carve_lands_each_crater_on_the_frame_it_was_due() {
        let reference = carve_run(None);
        for (state, shown) in [
            ("a seed in flight", "pending_seed:Some"),
            ("a remesh in flight", "remesh:Some"),
            ("a landed crater", "landed:Some"),
        ] {
            assert!(
                reference.iter().any(|frame| frame.contains(shown)),
                "delivery guard: the run must hold {state}"
            );
        }
        assert!(
            reference
                .iter()
                .any(|frame| frame.contains("landed:Some") && frame.contains("remesh:Some")),
            "delivery guard: the second crater must remesh a landed surface"
        );
        for freeze_at in 0..CARVE_RUN_FRAMES - 1 {
            let loaded = carve_run(Some(freeze_at));
            for (frame, (loaded, reference)) in loaded.iter().zip(&reference).enumerate() {
                assert!(
                    loaded == reference,
                    "loaded on frame {freeze_at}, the rock differs on frame {frame}:\n\
                     loaded:    {loaded}\nreference: {reference}"
                );
            }
        }
    }

    /// A rock still owed ore and a drop still waiting on blocked birth places
    /// both freeze with their sector and come back owing the same: nothing of
    /// either is in the world while frozen, the rock is owed its unpaid
    /// corners again, and the drop drains its queue as it would have.
    #[test]
    fn owed_ore_and_a_waiting_drop_come_back_from_a_frozen_sector() {
        let iron = ItemDesignId::from("base/IronOre");
        let mut app = mining_app();
        let (rock, node) = spawn_rock(&mut app, KIND_ROCK);
        let owed = MinedOre {
            stock: [(iron.clone(), 12)].into(),
            at: Vec3::new(0.5, 0.0, 0.0),
            normal: Vec3::X,
        };
        app.world_mut().entity_mut(node).insert(owed.clone());

        // A drop far from the rock, its birth places blocked.
        let sector = app
            .world_mut()
            .spawn((Transform::from_xyz(100.0, 0.0, 0.0), Visibility::default()))
            .id();
        let exhausted = app
            .world_mut()
            .spawn((Transform::default(), Visibility::default(), ChildOf(sector)))
            .id();
        let exhausted_node = app
            .world_mut()
            .spawn((
                Transform::default(),
                Visibility::default(),
                ChildOf(exhausted),
                MinedOre {
                    stock: [(iron.clone(), 205)].into(),
                    at: Vec3::new(0.5, 0.0, 0.0),
                    normal: Vec3::X,
                },
            ))
            .id();
        let blocker = app
            .world_mut()
            .spawn((
                RigidBody::Static,
                Collider::sphere(20.0),
                Transform::from_xyz(101.5, 0.0, 0.0),
            ))
            .id();
        settle(&mut app);
        app.world_mut().trigger(AsteroidRemeshed {
            entity: exhausted_node,
            exhausted: true,
        });
        app.world_mut().entity_mut(exhausted).despawn();
        for _ in 0..120 {
            app.update();
        }
        let world = app.world_mut();
        let [drop] = world
            .query_filtered::<Entity, With<MinedOreDrop>>()
            .iter(world)
            .collect::<Vec<_>>()[..]
        else {
            panic!("the exhausted rock must leave one drop");
        };
        assert_eq!(ore_in_world(world, &iron), 12 + 205);

        let frozen_rock = freeze_asteroid(world, rock).expect("a settled rock freezes");
        let frozen_drop = freeze_ore_drop(world, drop);
        let drop_pose = *world.get::<Transform>(drop).unwrap();
        world.entity_mut(rock).despawn();
        world.entity_mut(drop).despawn();
        assert_eq!(
            ore_in_world(world, &iron),
            0,
            "frozen ore must not stay in the world"
        );

        // A saved world writes both records and reads them back whole.
        let frozen_rock: FrozenAsteroid =
            ron::from_str(&ron::to_string(&frozen_rock).unwrap()).unwrap();
        let frozen_drop: FrozenOreDrop =
            ron::from_str(&ron::to_string(&frozen_drop).unwrap()).unwrap();
        let geometry = prepare_frozen_asteroid(&frozen_rock);
        let rock = {
            let mut commands = world.commands();
            let mut thawed = commands.spawn((Transform::default(), Visibility::default()));
            thaw_asteroid(&mut thawed, frozen_rock, geometry);
            thawed.id()
        };
        let drop = world
            .spawn((
                drop_pose,
                Visibility::default(),
                ChildOf(sector),
                thaw_ore_drop(frozen_drop),
            ))
            .id();
        world.flush();
        settle(&mut app);

        let world = app.world_mut();
        let node = world
            .get::<Children>(rock)
            .expect("the thawed rock has its field node")
            .iter()
            .find(|child| world.get::<DamageMarks>(*child).is_some())
            .expect("the field node takes marks");
        assert_eq!(
            world.get::<MinedOre>(node),
            Some(&owed),
            "the rock is owed the same ore"
        );
        assert_eq!(ore_in_world(world, &iron), 12 + 205);

        world.entity_mut(blocker).despawn();
        let mut born = Vec::new();
        for _ in 0..FRAME_CAP {
            app.update();
            let world = app.world_mut();
            for canister in canisters(world) {
                if !born.iter().any(|(each, _)| *each == canister) {
                    let count = held(world.get::<CargoCanister>(canister).unwrap(), &iron);
                    born.push((canister, count));
                }
            }
            if world.get_entity(drop).is_err() {
                break;
            }
        }
        assert!(
            app.world().get_entity(drop).is_err(),
            "the thawed drop never drained"
        );
        let counts: Vec<u32> = born.iter().map(|(_, count)| *count).collect();
        assert_eq!(counts, [100, 100, 5], "the thawed drop pays its queue once");
    }

    /// A destroyed mining section's wreck freezes clean. The wreck detach
    /// reparents every child - the drawn beam among them - onto the piece
    /// before despawning the section, and a piece's freeze refuses to save a
    /// raw mesh node that names no saved art type, so the beam must not ride
    /// along.
    #[test]
    fn a_destroyed_mining_section_freezes_without_its_beam_laser() {
        let mut app = mining_render_app();
        let ship = app
            .world_mut()
            .spawn((Name::new("ship"), RigidBody::Dynamic, Transform::default()))
            .id();
        let section = app
            .world_mut()
            .spawn((
                ChildOf(ship),
                Transform::default(),
                base_section(BaseSectionConfig {
                    id: "mining_fixture".to_string(),
                    name: "Mining section".to_string(),
                    health: 10.0,
                    collider: Some(SectionCollider::Cuboid { size: Vec3::ONE }),
                    ..Default::default()
                }),
                mining_section(emitter_config(1.0)),
            ))
            .id();
        settle(&mut app);

        let laser = {
            let mut lasers = app
                .world_mut()
                .query_filtered::<Entity, With<MiningBeamLaser>>();
            let found: Vec<_> = lasers.iter(app.world()).collect();
            assert_eq!(
                found.len(),
                1,
                "a live emitter wears exactly one beam laser"
            );
            found[0]
        };
        assert_eq!(
            app.world().get::<ChildOf>(laser).map(|child_of| child_of.0),
            Some(section),
            "the laser is a child of the emitter section"
        );

        app.world_mut()
            .entity_mut(section)
            .insert(IntegrityDestroyMarker);
        app.update();

        let piece = {
            let mut pieces = app
                .world_mut()
                .query_filtered::<Entity, With<DetachedPieceMarker>>();
            let found: Vec<_> = pieces.iter(app.world()).collect();
            assert_eq!(
                found.len(),
                1,
                "the destroyed section leaves exactly one wreck piece"
            );
            found[0]
        };

        freeze_detached_piece(app.world(), piece)
            .expect("a detached piece has no unsettled process");

        let mut lasers = app
            .world_mut()
            .query_filtered::<Entity, With<MiningBeamLaser>>();
        assert_eq!(
            lasers.iter(app.world()).count(),
            0,
            "no beam laser survives the section it was destroyed with"
        );
    }
}
