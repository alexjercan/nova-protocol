//! The STATION content kind and the station scenario object.
//!
//! A station is a hull that never flies: a [`ShipDesign`] with a docking port
//! and a flight computer, no thruster, parked where the scenario placed it.
//! It is authored as a [`StationDesign`], either once in the catalog as a
//! [`StationDesignPrototype`] spawned by id or inline in the spawn, as the
//! open world writes its generated stations ([`StationDesignSource`]). The
//! spawn builds the same root a spaceship gets - the dock, the trade, the
//! sever and the freeze all query `SpaceshipRootMarker` - and adds
//! [`StationMarker`] and [`StationStorage`] over it. Every living station
//! offers every station service; a dead one offers none. A living station is
//! AI-driven: its turrets aim, defend and answer fire, and with no thruster
//! the AI never flies it. A dead station has no driver.
//!
//! The body is a dynamic thrusterless hull, never `RigidBody::Static`:
//! gravity pulls it and a ram shoves it. Its Controller section parks its
//! target attitude on the spawn rotation and drives the root with PD torque
//! alone (`controller_section::insert_controller_section_target` and
//! `sync_controller_section_forces`), so a hit that spins the hull is damped
//! back onto the parked attitude within [`STATION_LEVEL_TOLERANCE_RAD`].
//! Its place is held by its post: [`assign_station_post`] derives a
//! [`StationPost`] from the authored position and velocity on the first
//! fixed tick - a circular orbit of the well that holds it, or a fixed point
//! in flat space, moved onto the station's centre of mass - and a living
//! station rides back onto it on its RCS
//! (`nova_ship`'s `station_keeping_system`), pushing every hull docked at it
//! along. A dead station keeps its post and nothing reads it, so a docked
//! player tows it freely. Thrust stays zero because only a Thruster section
//! writes thrust and the station lint refuses one (`lint::station`).
//!
//! A station takes damage, collapses and is destroyed as a ship is: below
//! [`STATION_COLLAPSE_THRESHOLD`] of its pool (a sever that
//! leaves the kept half there included) it is peeled apart and its root
//! destroyed, and its hold and the player's storage drop as canisters
//! (`wreck_cargo`). A living station that is neutralized - its last turret
//! or its last flight computer lost - turns into a dead station
//! ([`on_station_neutralized_turn_derelict`]) first, and a dead station can
//! still be shot apart.
//!
//! Where a cluster has a planet its station orbits it: the generator spawns
//! it with [`station_orbit_velocity`], the circular speed the gravity layer
//! itself integrates. A station authored in a well with any other velocity,
//! or out of every well with a velocity at all, has no post: the scenario
//! lint refuses it ([`derive_station_post`]) and the spawn panics.

use std::collections::BTreeMap;

use avian3d::prelude::{ComputedCenterOfMass, LinearVelocity, Position, Rotation};
use bevy::prelude::*;
use nova_events::prelude::{
    EntityId, EntityTypeName, Meters3, MetersPerSecond3, DERELICT_STATION_TYPE_NAME,
    LIVING_STATION_TYPE_NAME,
};
use nova_gameplay::prelude::{
    circular_orbit_speed, well_accel, Allegiance, AuthoredStationMarket, CivilizationId,
    DerelictDormantMarker, DerelictShipMarker, GameCargoConsts, GameResearchTree, GravitySettings,
    GravityWell, ItemDesignId, LootableShipMarker, NeutralizedMarker, OwnedStationMarker,
    ResearchNodeDesignId, ResearchStatType, RetaliationTarget, SectionInactiveMarker,
    SectionMarker, ShipInventory, ShipInventoryStock, SpaceshipRootMarker,
    StationPosterCivilization, StationResearch, UnsettledBody,
};
pub use nova_gameplay::prelude::{
    GameRecipes, StationAdvancement, StationBuilds, StationDesignId, StationKeptPort,
    StationMarker, StationStorage,
};
use nova_ship::prelude::{
    AISpaceshipMarker, GameSections, SectionBuildConfig, SectionKind, ShipCapabilities,
    StationPdcReserve, StationPost, StructuralCollapseThreshold,
};

use crate::objects::{
    parked_hulls::prelude::{freeze_parked_hulls, FrozenParkedHull, PendingParkedHulls},
    ship_design::prelude::{
        resolve_ship_design, GameShipDesigns, ShipDesign, ShipDesignSource, ShipLook,
        HULL_SECTION_CARGO_G,
    },
    spaceship::{
        derelict_keeps_live,
        prelude::{
            freeze_ship, spaceship_scenario_object, thaw_ship, AIControllerConfig, FrozenShip,
            SpaceshipConfig, SpaceshipController,
        },
    },
};

/// Glob-import surface for the station content kind and object.
pub mod prelude {
    pub use super::{
        derive_station_post, freeze_station, queue_station_builds, refurbishment_post,
        station_orbit_velocity, station_scenario_object, station_well, thaw_station, FrozenStation,
        GameStationDesigns, StationAdvancement, StationBuilds, StationConfig, StationDesign,
        StationDesignId, StationDesignPrototype, StationDesignSource, StationKeptPort,
        StationMarker, StationStorage, STATION_COLLAPSE_THRESHOLD, STATION_LEVEL_TOLERANCE_RAD,
        STATION_POST_CIRCULAR_TOLERANCE,
    };
}

/// The share of its hull pool at which a station collapses: half, above the
/// ship default, so a station comes apart sooner, a sever that cuts away
/// half of it included. The station spawn and thaw insert it on every
/// station; no design authors it.
pub const STATION_COLLAPSE_THRESHOLD: f32 = 0.5;

/// How far off its parked attitude a settled station may rest, in radians.
///
/// 0.03 rad is eight times the residual the controller leaves after a 0.5 rad
/// nudge (`system_station_body` settles 0.0038 rad off spawn), so float noise
/// and one fixed step of integration never fail it, and well under the
/// 0.1 rad a proof turns the hull before it counts as moved, so a hull that
/// never recovered cannot pass. On the 30 m waystation it is a 0.45 m sway of
/// the collar: not a thing a docking approach notices.
pub const STATION_LEVEL_TOLERANCE_RAD: f32 = 0.03;

/// How far an authored station velocity may differ from the circular speed
/// of the well that holds it, as a fraction of that speed, in magnitude and
/// in its radial component. Room for a number copied from
/// [`station_orbit_velocity`] and rounded in RON, and for one fixed step of
/// the pull before the post is read; a tenth off is an ellipse the keeper
/// would spend its magazine on, and is refused.
pub const STATION_POST_CIRCULAR_TOLERANCE: f32 = 0.05;

/// The well that holds a station at `position`: the centre and `mu` of the
/// well whose pull there is strongest, by the rule the force system applies
/// to a body with no incumbent well (`dominant_well_acceleration`, see
/// `nova_gameplay::gravity`). `None` in flat space. `wells` are each a
/// centre and its well, engine units.
pub fn station_well(
    position: Vec3,
    wells: &[(Vec3, GravityWell)],
    settings: &GravitySettings,
) -> Option<(Vec3, f32)> {
    wells
        .iter()
        .filter_map(|(centre, well)| {
            let offset = *centre - position;
            offset.try_normalize()?;
            let accel = well_accel(
                well.mu,
                offset.length(),
                well.body_radius,
                well.soi_radius,
                settings.fade_fraction,
                settings.surface_margin,
            );
            (accel > 0.0).then_some((*centre, well.mu, accel))
        })
        .max_by(|a, b| a.2.total_cmp(&b.2))
        .map(|(centre, mu, _)| (centre, mu))
}

/// The post a station at `position` with `velocity` holds, engine units:
/// held by `well` (its centre and `mu`, see [`station_well`]) it rides a
/// circular orbit, so the velocity must be tangential at the circular speed
/// within [`STATION_POST_CIRCULAR_TOLERANCE`]; in flat space it stands at
/// rest, so the velocity must be zero. The lint and the spawn both apply
/// this rule, the lint as an error and the spawn as a panic.
///
/// # Errors
///
/// The authored fault, worded for the author.
pub fn derive_station_post(
    position: Vec3,
    velocity: Vec3,
    well: Option<(Vec3, f32)>,
) -> Result<StationPost, String> {
    let Some((centre, mu)) = well else {
        if velocity != Vec3::ZERO {
            return Err(format!(
                "stands outside every well with a velocity of {:?} m/s; a station out of a well \
                 authors (0.0, 0.0, 0.0)",
                MetersPerSecond3::from_engine(velocity).get()
            ));
        }
        return Ok(StationPost::Fixed { position });
    };
    let radial = position - centre;
    let radius = radial.length();
    let Some(radial_direction) = radial.try_normalize() else {
        return Err("stands on the centre of a well; no orbit exists there".to_string());
    };
    let circular = circular_orbit_speed(mu, radius);
    let speed = velocity.length();
    let tolerance = STATION_POST_CIRCULAR_TOLERANCE * circular;
    if (speed - circular).abs() > tolerance || velocity.dot(radial_direction).abs() > tolerance {
        return Err(format!(
            "moves at {:.2} m/s with {:.2} m/s along its radial, {:.0} m from a well whose \
             circular speed there is {:.2} m/s; a station in a well authors \
             station_orbit_velocity (within {:.0} percent, tangential)",
            MetersPerSecond3::from_engine(velocity).get().length(),
            MetersPerSecond3::from_engine(radial_direction * velocity.dot(radial_direction))
                .get()
                .length(),
            nova_events::prelude::Meters::from_engine(radius).0,
            MetersPerSecond3::from_engine(radial_direction * circular)
                .get()
                .length(),
            STATION_POST_CIRCULAR_TOLERANCE * 100.0
        ));
    }
    let Some(normal) = radial.cross(velocity).try_normalize() else {
        return Err("has no orbit plane: its velocity is not tangential".to_string());
    };
    Ok(StationPost::Orbit {
        centre,
        radius,
        normal,
    })
}

/// Give every station root without a post the one its authored position and
/// velocity define ([`derive_station_post`]), living or dead, so a thaw and a
/// freeze always find one. In the physics step's prepare, after avian weighs
/// the body, on the first step a station's avian pose is real: avian seeds
/// `Position::PLACEHOLDER` until the body resolves its `Transform`, and its
/// centre of mass is not real before its colliders are weighed; a post
/// written from either would be permanent. A thawed station carries its
/// frozen post and is skipped.
///
/// The authored motion names the root, as the lint reads it; the post is
/// moved onto the station's centre of mass ([`post_at_center_of_mass`]),
/// which the well pulls and the keeper holds, and an orbiting station gets
/// the circular velocity of that post.
///
/// # Panics
///
/// On a station whose authored motion defines no post. The scenario lint
/// refuses the same authoring first (`lint::scenario`); a generated station
/// is placed on its orbit or at rest by the generator. The wells are the
/// ones up on this tick: a station spawned before its well is authored
/// wrong (it flies straight until the well appears) and panics here, which
/// the lint cannot see because it does not order triggers.
pub(crate) fn assign_station_post(
    settings: Res<GravitySettings>,
    mut commands: Commands,
    mut q_station: Query<
        (
            Entity,
            &Position,
            &Rotation,
            &ComputedCenterOfMass,
            &mut LinearVelocity,
            Option<&EntityId>,
            Option<&Name>,
        ),
        (With<StationMarker>, Without<StationPost>),
    >,
    q_wells: Query<(&Position, &GravityWell)>,
) {
    if q_station.is_empty() {
        return;
    }
    let wells: Vec<(Vec3, GravityWell)> = q_wells
        .iter()
        .map(|(position, well)| (position.0, well.clone()))
        .collect();
    for (station, position, rotation, center_of_mass, mut velocity, id, name) in &mut q_station {
        if !position.0.is_finite() || position.0 == Position::PLACEHOLDER.0 {
            continue;
        }
        let well = station_well(position.0, &wells, &settings);
        let center = position.0 + rotation.0 * center_of_mass.0;
        match derive_station_post(position.0, velocity.0, well)
            .and_then(|post| post_at_center_of_mass(post, center, well))
        {
            Ok((post, held)) => {
                debug!(
                    "assign_station_post: station {station:?} holds {post:?} with its centre of \
                     mass {:?} off its root",
                    center_of_mass.0
                );
                if velocity.0 != held {
                    velocity.0 = held;
                }
                commands.entity(station).insert(post);
            }
            Err(fault) => {
                let label = id
                    .map(|id| id.0.clone())
                    .or_else(|| name.map(ToString::to_string))
                    .unwrap_or_else(|| station.to_string());
                panic!("assign_station_post: station '{label}' {fault}");
            }
        }
    }
}

/// Keep a valid station post. A wreck towed into a different well, or out
/// of its old well, needs a post the resumed keeper can actually hold.
pub fn refurbishment_post(world: &mut World, station: Entity) -> Option<StationPost> {
    let position = world.get::<Position>(station)?.0;
    let rotation = world.get::<Rotation>(station)?.0;
    let centre = position + rotation * world.get::<ComputedCenterOfMass>(station)?.0;
    let post = *world.get::<StationPost>(station)?;
    if !(centre.is_finite() && position != Position::PLACEHOLDER.0) {
        return None;
    }
    let wells = world
        .query_filtered::<(&Position, &GravityWell), Without<SpaceshipRootMarker>>()
        .iter(world)
        .map(|(at, well)| (at.0, well.clone()))
        .collect::<Vec<_>>();
    let well = station_well(centre, &wells, world.resource::<GravitySettings>());
    match (post, well) {
        (StationPost::Fixed { position }, None) if position.is_finite() => Some(post),
        (
            StationPost::Orbit {
                centre: old,
                radius,
                normal,
            },
            Some((centre, _)),
        ) if old == centre && radius.is_finite() && radius > 0.0 && normal.is_normalized() => {
            Some(post)
        }
        (_, None) => Some(StationPost::Fixed { position: centre }),
        (_, Some((at, mu))) => {
            let motion = station_orbit_velocity(mu, at, centre)?.to_engine();
            derive_station_post(centre, motion, well).ok()
        }
    }
}

/// `post`, derived from the station's root, moved onto its centre of mass at
/// `center`, with the velocity the centre holds on it, engine units: an
/// `Orbit` becomes the ring of the same `well` (its centre and `mu`) through
/// `center`, in the plane nearest the authored one, ridden at the circular
/// speed; a `Fixed` post stands at `center`, at rest.
///
/// # Errors
///
/// A centre of mass on the authored orbit's axis, where no plane through it
/// is nearest: a hull that reaches past its own well's centre.
fn post_at_center_of_mass(
    post: StationPost,
    center: Vec3,
    well: Option<(Vec3, f32)>,
) -> Result<(StationPost, Vec3), String> {
    let (centre, normal, mu) = match (post, well) {
        (StationPost::Fixed { .. }, _) => {
            return Ok((StationPost::Fixed { position: center }, Vec3::ZERO));
        }
        (StationPost::Orbit { centre, normal, .. }, Some((_, mu))) => (centre, normal, mu),
        (StationPost::Orbit { .. }, None) => {
            return Err("is posted on an orbit with no well to hold it".to_string());
        }
    };
    let radial = center - centre;
    let (Some(radial_direction), Some(normal)) = (
        radial.try_normalize(),
        (normal - radial * normal.dot(radial) / radial.length_squared()).try_normalize(),
    ) else {
        return Err(format!(
            "has its centre of mass at {:?}, on the axis of its orbit of the well at {:?}",
            Meters3::from_engine(center),
            Meters3::from_engine(centre)
        ));
    };
    let radius = radial.length();
    Ok((
        StationPost::Orbit {
            centre,
            radius,
            normal,
        },
        normal.cross(radial_direction) * circular_orbit_speed(mu, radius),
    ))
}

/// The velocity a station spawns with to ride a circular orbit of the well at
/// `well_position` with strength `mu` (engine units, as `GravityWell::mu`),
/// placed at `station_position` (engine units).
///
/// The speed is the gravity layer's own [`circular_orbit_speed`], so the
/// station rides the rule the FixedUpdate pull integrates. The tangent is the
/// radial crossed with +Y, or +X when the radial is near +Y: the rule the
/// generated rocks seed with, without their per-id sign flip, so every
/// station in a cluster rides the same way round.
///
/// `None` when the station sits on the well's centre or the geometry is not
/// finite: no orbit exists there, and the caller refuses the placement.
pub fn station_orbit_velocity(
    mu: f32,
    well_position: Vec3,
    station_position: Vec3,
) -> Option<MetersPerSecond3> {
    let radial = (station_position - well_position).try_normalize()?;
    let axis = if radial.y.abs() < 0.8 {
        Vec3::Y
    } else {
        Vec3::X
    };
    let tangent = radial.cross(axis).try_normalize()?;
    let speed = circular_orbit_speed(mu, station_position.distance(well_position));
    let velocity = MetersPerSecond3::from_engine(tangent * speed);
    velocity.is_finite().then_some(velocity)
}

/// What a station IS, apart from any one spawn of it: its hull and the
/// research it holds. What it trades with and its advancement are the
/// spawn's ([`StationConfig`]).
///
/// Every field is required in RON. Storage capacity is derived from the hull's
/// `Hull` sections using [`GameCargoConsts`] (default [`HULL_SECTION_CARGO_G`]).
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct StationDesign {
    /// The hull: a docking port, a flight computer and plating, no thruster.
    pub hull: ShipDesign,
    /// The research nodes the station holds ([`StationResearch`]). They
    /// decide what it rebuilds ([`StationBuilds`]) and what it crafts,
    /// whatever parts the holds carry. They do not decide what the player
    /// places or what the Catalogue lists: the player's blueprints and
    /// fitting tier do (`SectionFitting`).
    /// Each a node of the merged tree, listed once, the root among them,
    /// closed under prerequisites. A generated station writes the set its
    /// civilization generates at its advancement.
    pub research: Vec<ResearchNodeDesignId>,
}

/// One authored station design in the catalog: an id, a name, what it is,
/// and the design it is.
///
/// Resolved by [`id`](StationDesignPrototype::id) out of
/// [`GameStationDesigns`], which the mod merge fills as it fills the ship
/// design catalog, so a mod's design with the id of a base one replaces it.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct StationDesignPrototype {
    /// The id a scenario spawns this design by.
    pub id: StationDesignId,
    /// The name a picker shows. A spawned station is named by the scenario
    /// object that placed it.
    pub name: String,
    /// What this station is, for a reader.
    pub about: String,
    /// The design itself.
    pub design: StationDesign,
}

/// Where a spawned station's [`StationDesign`] comes from.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
// Inline carries a whole hull next to Prototype's small id, and boxing it
// cannot compile here because the enum derives Reflect and bevy_reflect 0.19
// has no Reflect impl for Box<T>: the trade `ShipDesignSource` makes.
#[expect(
    clippy::large_enum_variant,
    reason = "spawn-time config, and bevy_reflect 0.19 cannot box the variant"
)]
pub enum StationDesignSource {
    /// A catalog design, by id, resolved against [`GameStationDesigns`].
    Prototype(StationDesignId),
    /// The design, whole: the open world's generated stations spawn this
    /// way, and a save keeps what the spawn built.
    Inline(StationDesign),
}

/// The loaded station-design catalog: every [`StationDesignPrototype`] the
/// enabled mods registered, in merge order. Filled by the mod merge
/// (`nova_assets`'s `register_bundles`) and read through
/// [`get_design`](GameStationDesigns::get_design).
#[derive(Resource, Clone, Debug, Deref, DerefMut, Default)]
pub struct GameStationDesigns(pub Vec<StationDesignPrototype>);

impl GameStationDesigns {
    /// The design `id` names, or `None` if nothing authored it.
    pub fn get_design(&self, id: &StationDesignId) -> Option<&StationDesignPrototype> {
        self.0.iter().find(|design| design.id == *id)
    }

    /// The design `source` spawns: the catalog design it names, or its
    /// inline design. `None` when it names an id nothing authored.
    pub fn resolve<'a>(&'a self, source: &'a StationDesignSource) -> Option<&'a StationDesign> {
        match source {
            StationDesignSource::Prototype(id) => {
                self.get_design(id).map(|prototype| &prototype.design)
            }
            StationDesignSource::Inline(design) => Some(design),
        }
    }
}

/// The scenario/modding RON surface for a station object: WHICH design it
/// spawns, what this spawn holds and trades with, which side it is on,
/// whether it is a derelict and how it moves.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct StationConfig {
    /// Scarcity targets from the `.nova` cargo table, if one is selected.
    #[cfg_attr(feature = "serde", serde(skip))]
    pub market: Option<AuthoredStationMarket>,
    /// The design: a catalog design by id, or one written inline.
    pub design: StationDesignSource,
    /// What this spawn wears. Absent is the undressed hull, a valid look; a
    /// generated station wears its civilization's station style and palette.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "ShipLook::is_bare")
    )]
    pub look: ShipLook,
    /// This station's advancement, in `[0, 1]`: what the credit refill and
    /// generation read. A generated station writes its civilization's.
    pub advancement: f32,
    /// The stock its hold opens with, within the hull's hold.
    pub inventory: ShipInventoryStock,
    /// The credits it trades with at spawn.
    pub credits: u32,
    /// Which side the station belongs to. An Enemy or Player station fires
    /// on the sides hostile to it; a Neutral one only answers fire. A dead
    /// station is Neutral whatever this says.
    pub allegiance: Allegiance,
    /// A dead station: its systems spawn inactive and a docked ship may Take
    /// from its hold.
    pub derelict: bool,
    /// Explicit initial motion in meters per second. Zero means an intentional
    /// stationary start, not immunity to gravity.
    pub initial_velocity: MetersPerSecond3,
}

/// Build the station `design` on `entity` as `config` spawns it: the ship
/// root with the spawn's stock and credits, plus [`StationMarker`], the
/// design's [`StationResearch`], the [`StationBuilds`] that set opens
/// ([`queue_station_builds`]), the spawn's [`StationAdvancement`], an empty
/// [`StationStorage`], the first resolved docking section reserved for the
/// player, and a full [`StationPdcReserve`]. The caller resolves
/// `config.design` to `design`. A living station is AI-driven and defends
/// itself; a dead one has no driver, takes its loot marker and is Neutral.
///
/// A derelict's marker lands before the root marker, so the section spawn
/// reads it and builds the station's systems inactive.
pub fn station_scenario_object(
    entity: &mut EntityCommands,
    design: &StationDesign,
    config: &StationConfig,
) {
    if config.derelict {
        entity.insert(DerelictShipMarker);
    }
    let living = !config.derelict;
    if let Some(market) = config.market.as_ref().filter(|_| living) {
        entity.insert(market.clone());
    }
    let held = StationResearch(design.research.iter().cloned().collect());
    queue_station_builds(entity, &held);
    let hull = ShipDesignSource::Inline(design.hull.clone());
    let station_hull = hull.clone();
    let held_nodes = held.0.clone();
    entity.queue(move |mut station: EntityWorldMut| {
        let per_hull_g = station
            .world()
            .get_resource::<GameCargoConsts>()
            .map_or(HULL_SECTION_CARGO_G, |consts| {
                consts.0.hull_section_cargo_g.min(u64::from(u32::MAX)) as u32
            });
        let percent = station
            .world()
            .get_resource::<GameResearchTree>()
            .map_or(0, |tree| {
                tree.bonus(&held_nodes, &BTreeMap::new(), ResearchStatType::StorageCap)
            });
        let sections = station.world().resource::<GameSections>();
        let (resolved, _) =
            resolve_ship_design(&station_hull, &GameShipDesigns::default(), sections);
        let cap_g = resolved.cargo_capacity_g_with(per_hull_g);
        let kept_port = resolved
            .sections
            .into_iter()
            .find(|section| matches!(section.config.kind, SectionKind::Docking(_)))
            .map_or_else(String::new, |section| section.id);
        let mut storage = StationStorage::new(cap_g);
        storage.set_bonus(percent);
        station.insert((StationKeptPort(kept_port), storage));
    });
    entity.insert((
        spaceship_scenario_object(SpaceshipConfig {
            design: hull,
            look: config.look.clone(),
            controller: if living {
                station_ai()
            } else {
                SpaceshipController::None
            },
            initial_velocity: config.initial_velocity,
            allegiance: Some(if living {
                config.allegiance
            } else {
                Allegiance::Neutral
            }),
            capabilities: station_capabilities(living),
            inventory: config.inventory.clone(),
            lootable: config.derelict,
            credits: config.credits,
        }),
        StructuralCollapseThreshold::new(STATION_COLLAPSE_THRESHOLD),
        StationMarker,
        held,
        StationAdvancement(config.advancement),
        StationPdcReserve::full(),
    ));
    // Its own insert: the spaceship bundle above already names the hull
    // `spaceship`, and one bundle may not carry a component twice.
    entity.insert(station_type_name(living));
}

/// Queue the [`StationBuilds`] of a station that holds `held`: the
/// sections the set opens in the merged [`GameResearchTree`], in tree
/// order, read when the command applies. A rig that merged no content (the
/// editor sandbox, a headless test) has no tree, and a station there holds
/// no node and builds nothing.
///
/// # Panics
///
/// When the command applies, on a node the tree does not hold, or on any
/// node with no tree loaded: the station lint and Load refuse both first.
pub fn queue_station_builds(entity: &mut EntityCommands, held: &StationResearch) {
    let held = held.0.clone();
    entity.queue(move |mut station: EntityWorldMut| {
        let no_recipes = GameRecipes::default();
        let recipes = station
            .world()
            .get_resource::<GameRecipes>()
            .unwrap_or(&no_recipes);
        let builds = match station.world().get_resource::<GameResearchTree>() {
            Some(tree) => tree.sections(recipes, &held),
            None => {
                assert!(
                    held.is_empty(),
                    "a station holds research nodes {held:?} and no research tree is loaded"
                );
                GameResearchTree::default().sections(recipes, &held)
            }
        };
        station.insert(StationBuilds(builds));
    });
}

/// The type name a station wears: a living one and a dead one are two kinds
/// to an event filter, where a ship of any state is one. Inserted after the
/// spaceship bundle, which names every hull `spaceship`.
pub(crate) fn station_type_name(living: bool) -> EntityTypeName {
    EntityTypeName::new(if living {
        LIVING_STATION_TYPE_NAME
    } else {
        DERELICT_STATION_TYPE_NAME
    })
}

/// The AI a living station is driven by. No leash: the leash measures how far
/// the hull has moved from its spawn, and an orbiting station moves all the
/// time without leaving its post.
pub(crate) fn station_ai() -> SpaceshipController {
    SpaceshipController::AI(AIControllerConfig {
        leash: None,
        ..default()
    })
}

/// Turn a living station that has just been neutralized into a dead station:
/// derelict, lootable, Neutral, with no driver and every section but its
/// structure and docking ports switched off, as a station spawned dead is.
/// It keeps its place, its hold and its storage; nothing despawns.
///
/// Neutralization is the generic rule (`nova_gameplay::integrity::neutralize`):
/// an armed station loses its last weapon or its last flight computer, an
/// unarmed one its last flight computer. A station thawed already dead
/// carries [`DerelictShipMarker`] before its neutralized marker and is left
/// alone.
pub(crate) fn on_station_neutralized_turn_derelict(
    add: On<Add<NeutralizedMarker>>,
    mut commands: Commands,
    q_station: Query<Option<&Children>, (With<StationMarker>, Without<DerelictShipMarker>)>,
    q_section: Query<&SectionBuildConfig, (With<SectionMarker>, Without<SectionInactiveMarker>)>,
) {
    let station = add.entity;
    let Ok(children) = q_station.get(station) else {
        return;
    };
    info!("on_station_neutralized_turn_derelict: station {station:?} is dead");
    for child in children.into_iter().flatten() {
        if let Ok(config) = q_section.get(*child) {
            if !derelict_keeps_live(&config.0.kind) {
                commands
                    .entity(*child)
                    .insert((SectionInactiveMarker, DerelictDormantMarker));
            }
        }
    }
    commands
        .entity(station)
        .remove::<(AISpaceshipMarker, RetaliationTarget)>()
        .insert((
            DerelictShipMarker,
            LootableShipMarker,
            Allegiance::Neutral,
            SpaceshipController::None,
            station_capabilities(false),
            station_type_name(false),
        ));
}

/// What a station is permitted to do: receive a dock, and while it is
/// `living` defend itself and hold its post on its RCS; nothing a hull under
/// way does. The RCS flag gates `rcs_burn_system` alone: no helm reaches a
/// living station, and a dead one is towed, never pushed.
pub(crate) fn station_capabilities(living: bool) -> ShipCapabilities {
    ShipCapabilities {
        stop_enabled: false,
        goto_enabled: false,
        orbit_enabled: false,
        lock_enabled: false,
        rcs_enabled: living,
        point_defense_enabled: living,
        dock_enabled: true,
    }
}

/// A station frozen with its cell: its research and advancement, the hull record
/// a ship freezes to, its storage, the player's hulls parked at its ports,
/// whether the player owns it, the
/// post it holds and its PDC reserve.
///
/// `owned` is the one record of ownership: the live [`OwnedStationMarker`]
/// is frozen into it and thawed out of it, so a bought station stays the
/// player's across a retire, a thaw and a Load with no list beside it.
/// `post` is the one record of the post: a station frozen mid-return thaws
/// with its live pose and motion and finishes the return. It is `None` for a
/// station frozen before its first fixed tick: nothing has moved it, so
/// [`assign_station_post`] derives the same post after the thaw.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenStation {
    research: StationResearch,
    advancement: f32,
    kept_port: String,
    ship: FrozenShip,
    storage: StationStorage,
    parked: Vec<FrozenParkedHull>,
    owned: bool,
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    poster: Option<CivilizationId>,
    #[cfg_attr(
        feature = "serde",
        serde(
            default,
            skip_serializing_if = "Option::is_none",
            serialize_with = "serialize_derived_post",
            deserialize_with = "deserialize_derived_post"
        )
    )]
    post: Option<StationPost>,
    pdc_reserve: StationPdcReserve,
}

/// A derived post is written bare, as the shipped saves hold it: a station
/// with none leaves the field out.
#[cfg(feature = "serde")]
fn serialize_derived_post<S: serde::Serializer>(
    post: &Option<StationPost>,
    serializer: S,
) -> Result<S::Ok, S::Error> {
    serde::Serialize::serialize(
        &post.expect("a station with no post leaves the field out"),
        serializer,
    )
}

/// The reader of [`serialize_derived_post`].
#[cfg(feature = "serde")]
fn deserialize_derived_post<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<StationPost>, D::Error> {
    <StationPost as serde::Deserialize>::deserialize(deserializer).map(Some)
}

impl FrozenStation {
    /// The post the station holds, or `None` while no fixed tick has derived
    /// one from its pose and motion yet.
    pub fn post(&self) -> Option<StationPost> {
        self.post
    }

    /// The research nodes the station holds, its [`StationResearch`].
    pub fn research(&self) -> &StationResearch {
        &self.research
    }

    /// The station's advancement, its [`StationAdvancement`].
    pub fn advancement(&self) -> f32 {
        self.advancement
    }

    /// The hull record: sections, hold, damage and balance.
    pub fn ship(&self) -> &FrozenShip {
        &self.ship
    }

    /// The hull record, to change: an owned station's ledger settles its
    /// hold and balance while it stands frozen.
    pub fn ship_mut(&mut self) -> &mut FrozenShip {
        &mut self.ship
    }

    /// The store the station froze with.
    pub fn storage(&self) -> &StationStorage {
        &self.storage
    }

    /// The hold, the balance and the store, to change, and the station's
    /// own research set, to read: an owned station's ledger settles them
    /// while it stands frozen.
    pub fn books_mut(
        &mut self,
    ) -> (
        &mut ShipInventory,
        &mut u32,
        &StationResearch,
        &mut StationStorage,
    ) {
        let (hold, credits) = self.ship.books_mut();
        (hold, credits, &self.research, &mut self.storage)
    }

    /// The player's hulls parked at the station's ports.
    pub fn parked(&self) -> &[FrozenParkedHull] {
        &self.parked
    }

    /// How many of `item` the player owns here: in the hold and the storage
    /// of a station of their own, and in their hulls parked at any station.
    pub fn player_stock(&self, item: &ItemDesignId) -> u32 {
        let own = if self.owned {
            self.ship
                .inventory()
                .count(item)
                .saturating_add(self.storage.count(item))
        } else {
            0
        };
        self.parked.iter().fold(own, |sum, hull| {
            sum.saturating_add(hull.ship().inventory().count(item))
        })
    }

    /// Take up to `count` of `item` out of what [`Self::player_stock`]
    /// counts. Returns how many it took.
    pub fn take_player_stock(&mut self, item: &ItemDesignId, count: u32) -> u32 {
        let mut left = count;
        let mut holds: Vec<&mut ShipInventory> = Vec::new();
        if self.owned {
            let stored = left.min(self.storage.count(item));
            if stored > 0 {
                self.storage.remove(item, stored);
                left -= stored;
            }
            holds.push(self.ship.books_mut().0);
        }
        holds.extend(self.parked.iter_mut().map(FrozenParkedHull::hold_mut));
        for hold in holds {
            let taken = left.min(hold.count(item));
            if taken > 0 {
                hold.remove(item, taken);
                left -= taken;
            }
        }
        count - left
    }

    /// Name the parked hull at `at` of [`Self::parked`] `name`, as the
    /// player renames it. `None` when no hull is parked there.
    pub fn rename_parked(&mut self, at: usize, name: String) -> Option<()> {
        self.parked.get_mut(at)?.set_name(name);
        Some(())
    }

    /// Whether the player owns the station.
    pub fn owned(&self) -> bool {
        self.owned
    }

    /// The rounds the station keeps for its PDC turrets.
    pub fn pdc_reserve(&self) -> &StationPdcReserve {
        &self.pdc_reserve
    }

    /// Every item id the station holds: its hull's, its storage's and its
    /// parked hulls'.
    pub fn item_ids(&self) -> impl Iterator<Item = &ItemDesignId> {
        self.ship
            .item_ids()
            .chain(self.storage.item_ids())
            .chain(self.parked.iter().flat_map(|hull| hull.ship().item_ids()))
    }
}

/// Freeze a station: its hull as [`freeze_ship`] records it, with its
/// research, advancement, kept port, storage, parked hulls
/// ([`freeze_parked_hulls`]), whether it carries [`OwnedStationMarker`] and
/// its [`StationPdcReserve`].
///
/// # Errors
///
/// [`UnsettledBody`] while the hull is collapsing, being destroyed or
/// mid-sever, see [`freeze_ship`], or while a parked hull cannot freeze.
///
/// # Panics
///
/// On an entity that carries no [`StationMarker`], no [`StationResearch`],
/// no [`StationAdvancement`], no [`StationKeptPort`], no [`StationStorage`]
/// or no [`StationPdcReserve`]: not a station root this module spawned.
pub fn freeze_station(world: &World, station: Entity) -> Result<FrozenStation, UnsettledBody> {
    let root = world.entity(station);
    if !root.contains::<StationMarker>() {
        panic!("freeze_station: {station} is not a station root");
    }
    let Some(research) = root.get::<StationResearch>() else {
        panic!("freeze_station: station {station} has no research");
    };
    let Some(advancement) = root.get::<StationAdvancement>() else {
        panic!("freeze_station: station {station} has no advancement");
    };
    let Some(kept_port) = root.get::<StationKeptPort>() else {
        panic!("freeze_station: station {station} has no kept port");
    };
    let Some(storage) = root.get::<StationStorage>() else {
        panic!("freeze_station: station {station} has no storage");
    };
    let Some(pdc_reserve) = root.get::<StationPdcReserve>() else {
        panic!("freeze_station: station {station} has no PDC reserve");
    };
    Ok(FrozenStation {
        research: research.clone(),
        advancement: advancement.0,
        kept_port: kept_port.0.clone(),
        ship: freeze_ship(world, station)?,
        storage: storage.clone(),
        parked: freeze_parked_hulls(world, station)?,
        owned: root.contains::<OwnedStationMarker>(),
        poster: root
            .get::<StationPosterCivilization>()
            .map(|poster| poster.0),
        post: root.get::<StationPost>().copied(),
        pdc_reserve: *pdc_reserve,
    })
}

/// Rebuild a frozen station on `entity`, which the caller spawned with its
/// pose, identity and parent. The hull thaws through [`thaw_ship`]; the
/// marker, the research set with the [`StationBuilds`] it
/// opens ([`queue_station_builds`]), the kept port, the storage, the post, the PDC reserve as it froze
/// (`nova_world_base` catches up the play time it stood frozen), the parked hulls to park
/// again ([`PendingParkedHulls`]) and, for an owned station,
/// [`OwnedStationMarker`] land beside it. The caller inserts the
/// velocity after this.
pub fn thaw_station(entity: &mut EntityCommands, frozen: FrozenStation) {
    let FrozenStation {
        research: held,
        advancement,
        kept_port,
        ship,
        storage,
        parked,
        owned,
        poster,
        post,
        pdc_reserve,
    } = frozen;
    let living = !ship.is_derelict();
    thaw_ship(entity, ship);
    queue_station_builds(entity, &held);
    entity.insert((
        StructuralCollapseThreshold::new(STATION_COLLAPSE_THRESHOLD),
        StationMarker,
        held,
        StationAdvancement(advancement),
        StationKeptPort(kept_port),
        storage,
        pdc_reserve,
    ));
    if let Some(post) = post {
        entity.insert(post);
    }
    entity.insert(station_type_name(living));
    if !parked.is_empty() {
        entity.insert(PendingParkedHulls(parked));
    }
    if owned {
        entity.insert(OwnedStationMarker);
    }
    if let Some(poster) = poster {
        entity.insert(StationPosterCivilization(poster));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The orbit velocity is the gravity layer's circular speed on a tangent:
    /// it is perpendicular to the radial, its magnitude is `sqrt(mu / r)`,
    /// and a station placed on the well's centre gets no orbit at all.
    #[test]
    fn station_orbit_velocity_is_the_circular_tangent_speed() {
        let well = Vec3::new(10.0, -5.0, 2.0);
        let station = well + Vec3::new(45.0, 0.0, 0.0);
        let mu = 4000.0;

        let velocity = station_orbit_velocity(mu, well, station)
            .expect("a station off the centre gets an orbit")
            .to_engine();

        let radial = station - well;
        assert!(
            velocity.dot(radial).abs() < 1e-3,
            "the orbit velocity {velocity:?} is not tangent to the radial {radial:?}"
        );
        let expected = circular_orbit_speed(mu, radial.length());
        assert!(
            (velocity.length() - expected).abs() < 1e-3,
            "the orbit speed is {} not {expected}",
            velocity.length()
        );
        assert!(
            station_orbit_velocity(mu, well, well).is_none(),
            "a station on the well's centre must get no orbit"
        );
    }

    /// The post follows the authored motion: the generator's circular
    /// velocity in a well is an orbit of that well on that radius and plane,
    /// rest in flat space is a fixed point, and anything else is refused.
    #[test]
    fn a_station_post_is_an_orbit_in_a_well_a_fixed_point_at_rest_and_refused_otherwise() {
        let settings = GravitySettings::default();
        let well = GravityWell::from_mass(4000.0, 21.1, &settings);
        let centre = Vec3::new(10.0, -5.0, 2.0);
        let wells = [(centre, well.clone())];
        let station = centre + Vec3::new(45.0, 0.0, 0.0);
        let velocity = station_orbit_velocity(4000.0, centre, station)
            .expect("an orbit exists off the centre")
            .to_engine();

        let held = station_well(station, &wells, &settings);
        assert_eq!(held, Some((centre, 4000.0)), "the planet holds the station");
        let post = derive_station_post(station, velocity, held).expect("circular is a post");
        let StationPost::Orbit {
            centre: at,
            radius,
            normal,
        } = post
        else {
            panic!("a station in a well orbits, got {post:?}");
        };
        assert_eq!(at, centre);
        assert!((radius - 45.0).abs() < 1e-3, "radius {radius}");
        assert!(
            normal.dot((station - centre).cross(velocity).normalize()) > 0.999,
            "the plane is r x v: {normal:?}"
        );

        let far = centre + Vec3::X * (well.soi_radius * 2.0);
        assert_eq!(
            station_well(far, &wells, &settings),
            None,
            "outside the reach no well holds it"
        );
        assert_eq!(
            derive_station_post(far, Vec3::ZERO, None),
            Ok(StationPost::Fixed { position: far }),
            "at rest in flat space the post is the point"
        );
        assert!(
            derive_station_post(far, Vec3::X, None).is_err(),
            "a velocity out of a well has no post"
        );
        assert!(
            derive_station_post(station, velocity * 1.1, held).is_err(),
            "a tenth over circular has no post"
        );
        assert!(
            derive_station_post(station, Vec3::X * velocity.length(), held).is_err(),
            "a radial velocity at circular speed has no post"
        );
        assert!(
            derive_station_post(station, Vec3::ZERO, held).is_err(),
            "rest in a well has no post: the station would fall"
        );
    }
}
