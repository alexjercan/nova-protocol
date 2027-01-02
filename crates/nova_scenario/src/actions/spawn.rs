//! Spawning and despawning scenario objects: the single-object config, the
//! scatter field, and the trigger area.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::{
    AssetRef, CargoCanister, CargoCanisterIdAllocator, GameItems, ItemDesignId, SpaceshipRootMarker,
};
use nova_ship::prelude::{cargo_canister, GameSections, StructuralCollapseMarker};

use crate::prelude::*;

/// Destroy a scoped ship through the same health path as lethal damage.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DestroyShipActionConfig {
    /// The scenario ID of the ship to destroy.
    #[reflect(@Names::Object)]
    pub id: String,
}

impl EventAction<NovaEventWorld> for DestroyShipActionConfig {
    fn action(&self, world: &mut NovaEventWorld, _: &GameEventInfo) {
        let id = self.id.clone();
        world.push_command(move |commands| {
            commands.queue(move |world: &mut World| {
                let ships = scoped_entities(world, &id);
                for ship in ships {
                    let mut ship = world.entity_mut(ship);
                    if ship.contains::<SpaceshipRootMarker>() && !ship.contains::<StationMarker>() {
                        if !ship.contains::<StructuralCollapseMarker>() {
                            ship.insert(StructuralCollapseMarker::default());
                        }
                        return;
                    }
                }
                warn!("DestroyShip: no ship with id '{id}'");
            });
        });
    }
}

/// Spawn one loose cargo canister at rest, the canister that mined ore comes
/// in. A cargo intake collects it.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SpawnCanisterActionConfig {
    /// The item in the canister. An id no loaded bundle defines is a lint
    /// error.
    pub item: ItemDesignId,
    /// Units in the canister. Zero, and more than one canister holds, are lint
    /// errors.
    pub count: u32,
    /// Where the canister appears, in meters.
    pub position: Meters3,
}

impl EventAction<NovaEventWorld> for SpawnCanisterActionConfig {
    fn action(&self, world: &mut NovaEventWorld, _: &GameEventInfo) {
        let config = self.clone();
        debug!("SpawnCanister: {} {}", config.count, config.item);
        world.push_command(move |commands| {
            commands.queue(move |world: &mut World| {
                let canister =
                    CargoCanister::new(world.resource::<GameItems>(), &config.item, config.count);
                let id = world.resource_mut::<CargoCanisterIdAllocator>().mint();
                world.spawn((
                    cargo_canister(
                        canister,
                        Transform::from_translation(config.position.to_engine()),
                        Vec3::ZERO,
                        AssetRef::from(MINED_CANISTER_MESH),
                    ),
                    id,
                    ScenarioScopedMarker,
                ));
            });
        });
    }
}

/// Despawn the scenario object whose [`EntityId`] matches `id` (recursive,
/// so the object's whole child hierarchy goes with it). The complement of
/// `SpawnScenarioObject`, e.g. a trigger area the script removes once entered.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DespawnScenarioObjectActionConfig {
    /// The `EntityId` of the scoped object to despawn.
    #[reflect(@Names::Object)]
    pub id: String,
}

impl DespawnScenarioObjectActionConfig {
    /// Construct from a string slice.
    pub fn new(id: &str) -> Self {
        Self { id: id.to_string() }
    }
}

impl EventAction<NovaEventWorld> for DespawnScenarioObjectActionConfig {
    fn action(&self, world: &mut NovaEventWorld, _: &GameEventInfo) {
        let id = self.id.clone();
        trace!("DespawnScenarioObject: despawning '{}'", id);

        // The id -> Entity lookup needs world access, which push_command's
        // `&mut Commands` does not have - so the command queues a Command
        // closure that resolves and despawns in one step. `scoped_entities`
        // owns the scoping rule this depends on.
        world.push_command(move |commands| {
            commands.queue(move |world: &mut World| {
                let matches = scoped_entities(world, &id);
                if matches.is_empty() {
                    warn!(
                        "DespawnScenarioObject: no entity with id '{}'; check the scenario \
                         for a typo or a double despawn",
                        id
                    );
                }
                for entity in matches {
                    // get_entity_mut, not entity_mut: an earlier recursive
                    // despawn in this loop may have taken a matched descendant
                    // with it.
                    if let Ok(entity_mut) = world.get_entity_mut(entity) {
                        entity_mut.despawn();
                    }
                }
            });
        });
    }
}

/// A spawnable scenario object: the shared base (id, name, transform) plus the
/// kind-specific config that picks what to spawn.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScenarioObjectConfig {
    /// The shared base fields every scenario object carries.
    pub base: BaseScenarioObjectConfig,
    /// Which kind of object to spawn and its per-kind config.
    pub kind: ScenarioObjectKind,
}

/// The fields every scenario object shares, regardless of kind: identity and
/// initial pose.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BaseScenarioObjectConfig {
    /// The object's scenario `EntityId`.
    #[reflect(@Names::NewObject)]
    pub id: String,
    /// The object's display name.
    pub name: String,
    /// The object's initial world position.
    pub position: Meters3,
    /// The object's initial world rotation.
    pub rotation: Quat,
}

/// Build the shared bundle every scenario object spawns with: scoped marker,
/// identity, transform, and visibility.
///
/// Deliberately carries NO body: a body is a per-kind decision, and three of the
/// five kinds are static. Each kind's bundle declares its own `RigidBody`.
///
/// The `GlobalTransform` is SEEDED rather than left to bevy's requirement
/// default, so the object knows where it is on the frame it spawns instead of
/// on the frame after. A scenario object is a root, so its world pose IS its
/// transform and the seed is exactly what `TransformSystems::Propagate` writes
/// at the end of this same frame. Anything that reads a world pose before that
/// pass would otherwise read the ORIGIN for one frame - audibly so for the
/// audio engine, which places its emitters in `PostUpdate` ahead of Propagate
/// on purpose, and would hear a ship three kilometers out at full volume in
/// the middle of the stereo field for its first frame.
pub fn base_scenario_object(config: &BaseScenarioObjectConfig) -> impl Bundle {
    // Engine boundary: a Bevy transform counts world units.
    let transform =
        Transform::from_translation(config.position.to_engine()).with_rotation(config.rotation);
    (
        ScenarioScopedMarker,
        Name::new(config.name.clone()),
        EntityId::new(config.id.clone()),
        transform,
        GlobalTransform::from(transform),
        Visibility::Visible,
    )
}

/// Which kind of scenario object to spawn, carrying that kind's config.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ScenarioObjectKind {
    /// An invisible authored point publishing a deterministic gravity well
    /// (camera framing, orbit targets) with no mesh, collider, or BodyRadius.
    Anchor(AnchorConfig),
    /// A destructible mobile rock that responds to wells but never sources one.
    Asteroid(AsteroidConfig),
    /// A ship built from sections, with a controller (None/Player/AI).
    Spaceship(SpaceshipConfig),
    /// A nav waypoint with an automatic HUD chip.
    Beacon(BeaconConfig),
    /// A decorative non-physics ice field of GPU-batched small ice shards.
    IceField(IceFieldConfig),
    /// A dust or gas cloud: ships fly through it and hide in it.
    Cloud(CloudConfig),
    /// An authored light - the scene's own key, rim, fill or lamp. A scene that
    /// spawns none renders black; the engine no longer supplies one.
    Light(LightConfig),
    /// A world: a seeded planet type with a gravity well. An asteroid with a
    /// big radius is a rock; this is the body that reads as somewhere.
    Planet(PlanetConfig),
    /// A station: a catalog [`StationDesign`] parked here, with no driver.
    Station(StationConfig),
}

impl EventAction<NovaEventWorld> for ScenarioObjectConfig {
    fn action(&self, world: &mut NovaEventWorld, _info: &GameEventInfo) {
        // The scatter's rule for one rock. The lint and the load gate refuse an
        // unknown kind in authored content; an action built in code reaches
        // here without either, and its rock would spawn a collider, gravity
        // and a lock signature with no mesh to show them. Scattered copies pass
        // here too, after the scatter's own mix check.
        if let ScenarioObjectKind::Asteroid(asteroid) = &self.kind {
            if !is_asteroid_kind(&asteroid.kind) {
                error!(
                    "SpawnScenarioObject: asteroid '{}' is made of '{}', which is not a kind; \
                     nothing spawned. Author one of {:?}.",
                    self.base.id, asteroid.kind, ASTEROID_KINDS
                );
                return;
            }
        }
        // Rust callers can bypass content lint; refuse non-finite motion
        // before either dynamic body reaches the physics integrator.
        let motion = match &self.kind {
            ScenarioObjectKind::Asteroid(asteroid) => Some(("asteroid", asteroid.initial_velocity)),
            ScenarioObjectKind::Spaceship(ship) => Some(("ship", ship.initial_velocity)),
            ScenarioObjectKind::Station(station) => Some(("station", station.initial_velocity)),
            _ => None,
        };
        if let Some((object, velocity)) = motion.filter(|(_, velocity)| !velocity.is_finite()) {
            error!(
                "SpawnScenarioObject: {object} '{}' authors an initial_velocity of {:?} m/s; \
                 nothing spawned. Author a finite velocity (including an intentional zero).",
                self.base.id,
                velocity.get()
            );
            return;
        }
        if let ScenarioObjectKind::IceField(ice_field) = &self.kind {
            if let Err(err) = ice_field.validate() {
                error!(
                    "SpawnScenarioObject: ice field '{}' is invalid ({err}); nothing spawned.",
                    self.base.id
                );
                return;
            }
        }
        if let ScenarioObjectKind::Cloud(cloud) = &self.kind {
            if let Err(err) = cloud.validate() {
                error!(
                    "SpawnScenarioObject: cloud '{}' is invalid ({err}); nothing spawned.",
                    self.base.id
                );
                return;
            }
        }
        if let ScenarioObjectKind::Spaceship(ship) = &self.kind {
            if !ship.initial_spin_degrees.is_finite() {
                error!(
                    "SpawnScenarioObject: ship '{}' authors an initial_spin_degrees of {:?}; \
                     nothing spawned. Author a finite spin.",
                    self.base.id, ship.initial_spin_degrees
                );
                return;
            }
        }
        let config = self.clone();
        // Per OBJECT, so it scales with what a scenario authors. The batch this
        // belongs to is summarised with a count by `on_load_scenario` (a whole
        // scenario's objects) and by `ScatterObjectsConfig` (one field).
        trace!("SpawnScenarioObject: spawning '{}'", config.base.id);

        world.push_command(move |commands| {
            if let ScenarioObjectKind::Spaceship(ship) = &config.kind {
                let base = config.base.clone();
                let id = config.base.id.clone();
                let ship = ship.clone();
                // Queued with world access, in this batch: whether the ship
                // spawns fresh or thaws a saved one is decided by a resource,
                // which a `Commands` closure cannot read. The root spawn moves
                // into this closure too (D-T7 id-rule gate), so a bad section
                // id is caught before anything exists to spawn partially.
                commands.queue(move |world: &mut World| {
                    spawn_scenario_spaceship(world, &base, &id, ship);
                });
                return;
            }
            if let ScenarioObjectKind::Station(station) = &config.kind {
                let base = config.base.clone();
                let id = config.base.id.clone();
                let station = station.clone();
                // Queued with world access for the same reason: the design is
                // read from a resource, and an unknown id must be refused
                // before a root exists.
                commands.queue(move |world: &mut World| {
                    spawn_scenario_station(world, &base, &id, &station);
                });
                return;
            }

            // The authored seam, and the only production one: `base_scenario_object`
            // is shared with `nova_world`'s streamed cells, whose ids nobody wrote.
            let mut entity_commands = commands.spawn((
                base_scenario_object(&config.base),
                ScenarioAddressableMarker,
            ));

            match &config.kind {
                ScenarioObjectKind::Anchor(config) => {
                    entity_commands.insert(anchor_scenario_object(config.clone()));
                }
                ScenarioObjectKind::Asteroid(asteroid) => {
                    // The rock builds its own collider node here, in this
                    // batch, so the body never meets a physics tick without
                    // it - see `asteroid_scenario_object`. The seed resolves
                    // at the call site because a command has no RNG to draw
                    // from: authored wins, else it derives from the id.
                    let seed = asteroid
                        .seed
                        .unwrap_or_else(|| asteroid_seed_from_id(&config.base.id));
                    asteroid_scenario_object(&mut entity_commands, asteroid.clone(), seed);
                }
                ScenarioObjectKind::Spaceship(_) | ScenarioObjectKind::Station(_) => {
                    unreachable!("the Spaceship and Station arms return above before this spawn")
                }
                ScenarioObjectKind::Beacon(config) => {
                    entity_commands.insert(beacon_scenario_object(config.clone()));
                }
                ScenarioObjectKind::IceField(config) => {
                    ice_field_scenario_object(&mut entity_commands, config.clone());
                }
                ScenarioObjectKind::Cloud(cloud) => {
                    cloud_scenario_object(&mut entity_commands, cloud);
                }
                ScenarioObjectKind::Light(config) => {
                    entity_commands.insert(light_scenario_object(config.clone()));
                }
                ScenarioObjectKind::Planet(planet) => {
                    // Same shape as the rock above and for the same reason:
                    // the body builds its collider child in THIS batch. No
                    // seed to resolve here - unlike a rock, a planet names its
                    // own, because which world it is belongs to the author.
                    planet_scenario_object(&mut entity_commands, planet.clone());
                }
            }
        });
    }
}

/// Spawn the player ship as the start role the [`OpenWorldSession`] names.
///
/// New Game's open world authors it in place of a fixed player ship. The ship
/// is the role's catalog hull, named after that design, with the role's kit
/// and [`start_role_bindings`]. It spawns in the open space of the session's
/// [`StartingStation`], facing it, carrying a [`StationBerth`] so the
/// world berths it there; the pose is the session's, not authored, since the
/// station is the seed's. It spawns through the same path as a
/// `SpawnScenarioObject` ship, so a Load thaws the saved ship in its place,
/// where it was and without the marker; the Load restores its saved dock
/// once the window is back. The lint refuses it outside
/// a `Generated((seed: None))` world, the one world the session seeds.
/// Strict RON: `SpawnStartRole(())`.
///
/// The ship's id is no authored name. A New Game mints its permanent
/// generated id in the start station's cell ([`OwnedHullIdAllocator`]); a
/// Load thaws the controlled ship under its saved id.
#[derive(Clone, Debug, Default, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StartRoleSpawnConfig;

impl EventAction<NovaEventWorld> for StartRoleSpawnConfig {
    fn action(&self, world: &mut NovaEventWorld, _info: &GameEventInfo) {
        trace!("SpawnStartRole: spawning the start ship");
        // Queued with world access: the session and the catalogs are
        // resources, which a `Commands` closure cannot read.
        world.push_command(move |commands| {
            commands.queue(move |world: &mut World| match start_role_ship(world) {
                // A Load of a world where the player controls a station:
                // the station thaws with its cell and takes the control.
                Ok(_) if world.contains_resource::<ResumedStationControl>() => {
                    debug!("SpawnStartRole: the player controls a station; no ship spawns");
                }
                Ok((mut base, ship, station)) => {
                    // A Load thaws the ship the player controlled, under
                    // its own id: a Switch moves control between hulls.
                    let resumed = world
                        .get_resource::<ResumedSpaceship>()
                        .map(|resumed| resumed.id.0.clone());
                    let minted = match resumed {
                        Some(id) => {
                            base.id = id;
                            None
                        }
                        None => {
                            let id = world
                                .resource_mut::<OwnedHullIdAllocator>()
                                .mint(station.origin)
                                .expect("a new world has owned hull ids left to mint");
                            base.id = id.to_string();
                            Some(id)
                        }
                    };
                    let id = base.id.clone();
                    let root = spawn_scenario_spaceship(world, &base, &id, ship);
                    if let Some(minted) = minted {
                        world.entity_mut(root).insert((
                            minted,
                            StationBerth {
                                station,
                                purpose: StationBerthType::Start,
                            },
                        ));
                    }
                }
                Err(cause) => {
                    error!("SpawnStartRole: the start ship not spawned: {cause}");
                }
            });
        });
    }
}

/// The start ship: the session's role, its hull and its kit, with an empty
/// id the caller fills, and the session's start station.
///
/// # Errors
///
/// No [`OpenWorldSession`], a role [`GameStartRoles`] does not hold, a hull
/// the ship catalog does not hold, or no catalog at all.
fn start_role_ship(
    world: &World,
) -> Result<(BaseScenarioObjectConfig, SpaceshipConfig, GeneratedBodyId), String> {
    let session = world.get_resource::<OpenWorldSession>().ok_or_else(|| {
        "no OpenWorldSession names a start role; start the world through New Game or Load"
            .to_string()
    })?;
    let role = world
        .get_resource::<GameStartRoles>()
        .and_then(|roles| roles.get_role(&session.role))
        .ok_or_else(|| format!("start role '{}' is not in the loaded content", session.role))?;
    let (Some(designs), Some(sections)) = (
        world.get_resource::<GameShipDesigns>(),
        world.get_resource::<GameSections>(),
    ) else {
        return Err(format!(
            "start role '{}': no ship or section catalog is loaded",
            role.id
        ));
    };
    let prototype = designs.get_design(&role.hull).ok_or_else(|| {
        format!(
            "start role '{}' names hull '{}', which is not in the ship catalog",
            role.id, role.hull
        )
    })?;
    let design = ShipDesignSource::Inline(prototype.design.clone());
    let (hull, _) = resolve_ship_design(&design, designs, sections);
    let (inventory, credits) = match &role.cargo {
        Some(table) => {
            use bevy_rand::prelude::WyRand;
            use rand::SeedableRng;
            let consts = world
                .get_resource::<nova_gameplay::prelude::GameCargoConsts>()
                .cloned()
                .unwrap_or_default();
            let seed = nova_gameplay::prelude::Fnv64::new()
                .write(&session.seed.to_le_bytes())
                .write(b"start_role_cargo")
                .write(role.id.as_str().as_bytes())
                .finish();
            let mut rng = WyRand::seed_from_u64(seed);
            table.roll(&consts, 0.0, &mut rng)
        }
        None => (role.kit.stock.clone(), role.kit.credits),
    };
    let start = &session.start;
    let facing = (start.position.get() - start.spawn.get()).normalize_or(Vec3::NEG_Z);
    let base = BaseScenarioObjectConfig {
        id: String::new(),
        name: prototype.name.clone(),
        position: start.spawn,
        rotation: Quat::from_rotation_arc(Vec3::NEG_Z, facing),
    };
    let ship = SpaceshipConfig {
        section_damage: default(),
        design,
        look: ShipLook::styled(role.style.clone()),
        controller: SpaceshipController::Player(PlayerControllerConfig {
            input_mapping: start_role_bindings(&hull),
            docked_at: None,
        }),
        capabilities: default(),
        initial_spin_degrees: Vec3::ZERO,
        initial_velocity: MetersPerSecond3::ZERO,
        allegiance: None,
        inventory,
        lootable: false,
        credits,
    };
    Ok((base, ship, start.id.clone()))
}

/// Build the scenario station `id` on a fresh root spawned from `base`, from
/// the catalog design `config` names or its inline design.
///
/// # Panics
///
/// `config.design` names no loaded [`StationDesign`], or a design whose hull
/// carries a [`ShipDesignError::ReservedSectionId`] or
/// [`ShipDesignError::DuplicateSectionId`]: the content gate (`lint_scenario`
/// and `lint_station_design`) refuses both before a load, so nothing should
/// reach this function carrying either.
fn spawn_scenario_station(
    world: &mut World,
    base: &BaseScenarioObjectConfig,
    id: &str,
    config: &StationConfig,
) {
    let Some(design) = world
        .resource::<GameStationDesigns>()
        .resolve(&config.design)
        .cloned()
    else {
        panic!(
            "spawn_scenario_station: object '{id}' names a station design no loaded content \
             declares; the content gate should have refused it: {:?}",
            config.design
        );
    };
    let id_errors = section_id_errors(&design.hull);
    if !id_errors.is_empty() {
        let errors = id_errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        panic!(
            "spawn_scenario_station: object '{id}' has a station design the content gate should \
             have refused: {errors}"
        );
    }
    let mut commands = world.commands();
    let mut entity_commands =
        commands.spawn((base_scenario_object(base), ScenarioAddressableMarker));
    station_scenario_object(&mut entity_commands, &design, config);
    world.flush();
}

/// Build the scenario ship `id` on a fresh root spawned from `base`: thawed
/// from the [`ResumedSpaceship`] that names `id`, or fresh from `config`.
/// Returns the root.
///
/// A resumed ship takes its name, pose and motion from the record; the
/// authored object only gave it its id and its addressability. A record for
/// another id stays for the spawn that names it.
///
/// The root is spawned HERE, after the design is checked, rather than by the
/// caller: the content gate (`nova_assets::merge::section_errors`, the
/// scenario lint) already refuses a reserved (`/`) or duplicate section id in
/// `config.design`, so nothing should ever reach this function carrying one -
/// but if it does, no root exists for a caller to find half-built.
///
/// # Panics
///
/// `config.design` carries a [`ShipDesignError::ReservedSectionId`] or
/// [`ShipDesignError::DuplicateSectionId`] (D-T7 id-rule gate). An unknown
/// `Prototype` id is NOT a panic here - it resolves the way
/// `insert_spaceship_sections` always has, by logging and flying with
/// whatever design did resolve.
pub(crate) fn spawn_scenario_spaceship(
    world: &mut World,
    base: &BaseScenarioObjectConfig,
    id: &str,
    config: SpaceshipConfig,
) -> Entity {
    let id_errors = match &config.design {
        ShipDesignSource::Inline(design) => section_id_errors(design),
        ShipDesignSource::Prototype { id: design_id, .. } => world
            .resource::<GameShipDesigns>()
            .get_design(design_id)
            .map(|prototype| section_id_errors(&prototype.design))
            .unwrap_or_default(),
    };
    if !id_errors.is_empty() {
        let errors = id_errors
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("; ");
        panic!(
            "spawn_scenario_spaceship: object '{id}' names a ship design the content gate \
             should have refused: {errors}"
        );
    }

    let resumed = match world.remove_resource::<ResumedSpaceship>() {
        Some(resumed) if resumed.id.0 == id => Some(resumed),
        other => {
            if let Some(other) = other {
                world.insert_resource(other);
            }
            None
        }
    };
    let mut commands = world.commands();
    let mut entity_commands =
        commands.spawn((base_scenario_object(base), ScenarioAddressableMarker));
    let root = entity_commands.id();
    match resumed {
        Some(ResumedSpaceship {
            name,
            transform,
            motion: (linear, angular),
            ship,
            fleet,
            terms,
            ..
        }) => {
            debug!("SpawnScenarioObject: '{id}' thaws its saved ship");
            if let Ok(generated) = id.parse::<GeneratedBodyId>() {
                entity_commands.insert(generated);
            }
            entity_commands.insert(FlownTerms(terms));
            // The saved pose before the thaw: the body's `Rotation` and the
            // helm seed read the root `Transform` when the ship is added, and
            // the authored pose there swung the hull on Load. The motion
            // after: the spawn bundle seeds zero velocity.
            entity_commands.insert((Name::new(name), transform, GlobalTransform::from(transform)));
            thaw_ship(&mut entity_commands, ship);
            entity_commands.insert((LinearVelocity(linear), AngularVelocity(angular)));
            let leader = entity_commands.id();
            for escort in fleet {
                thaw_fleet_escort(&mut commands, escort, leader);
            }
        }
        None => {
            // A player ship a scenario spawns is the player's own hull.
            if matches!(config.controller, SpaceshipController::Player(_)) {
                entity_commands.insert(FlownTerms(FlownTermsType::Own));
            }
            entity_commands.insert(spaceship_scenario_object(config.clone()));
        }
    }
    world.flush();
    root
}

/// A volume to scatter objects within, for [`ScatterObjectsConfig`].
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ScatterRegion {
    /// An axis-aligned box; each object is placed uniformly per-axis in
    /// `[min, max]`.
    Box {
        /// The box's minimum corner.
        min: Meters3,
        /// The box's maximum corner.
        max: Meters3,
    },
    /// A horizontal annulus centred on `center`: uniform angle, radius in
    /// `[inner, outer]`, height in `[y_min, y_max]`, all relative to that
    /// centre.
    Ring {
        /// The annulus centre in world space.
        center: Meters3,
        /// The annulus inner radius.
        inner: Meters,
        /// The annulus outer radius.
        outer: Meters,
        /// The lower bound of the vertical (y) spread.
        y_min: Meters,
        /// The upper bound of the vertical (y) spread.
        y_max: Meters,
    },
}

impl ScatterRegion {
    /// Sample a position in the region. `random_in` guards empty ranges
    /// (`a >= b` yields `a`) so a degenerate authored region cannot panic.
    fn sample(&self, rng: &mut impl rand::Rng) -> Meters3 {
        fn random_in(rng: &mut impl rand::Rng, a: f32, b: f32) -> f32 {
            use rand::RngExt;
            if a < b {
                rng.random_range(a..b)
            } else {
                a
            }
        }
        match self {
            ScatterRegion::Box { min, max } => Meters3::new(
                random_in(rng, min.get().x, max.get().x),
                random_in(rng, min.get().y, max.get().y),
                random_in(rng, min.get().z, max.get().z),
            ),
            ScatterRegion::Ring {
                center,
                inner,
                outer,
                y_min,
                y_max,
            } => {
                let angle = random_in(rng, 0.0, std::f32::consts::TAU);
                let dist = random_in(rng, inner.get(), outer.get());
                *center
                    + Meters3::new(
                        angle.cos() * dist,
                        random_in(rng, y_min.get(), y_max.get()),
                        angle.sin() * dist,
                    )
            }
        }
    }
}

/// One body a scatter has placed: where it stands, and how far its own geometry
/// reaches from that point.
///
/// The RADIUS is what makes a field stop exploding as it spawns. A scattered
/// rock is a dynamic body whose collider reaches several times its authored
/// radius, so two of them placed a fixed centre distance apart still overlap
/// when both are large - and overlapping dynamic bodies are shoved apart on the
/// first physics step hard enough to damage each other. Carrying the reach lets
/// each PAIR be measured against both bodies instead of against one number
/// authored for the field's average rock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScatterPlacement {
    /// The body's centre.
    pub position: Meters3,
    /// How far the body's own geometry reaches from that centre. Zero for a
    /// kind with no body at all (a beacon, a light).
    pub radius: Meters,
}

/// The most objects one `ScatterObjects` action will spawn.
///
/// `count` is an unvalidated authored `u32`, and the spawn loop allocates an
/// entity per iteration - so without this an authored `count: 50000000` OOMs
/// from content that passed both the static lint and the runtime gate. An
/// anti-absurdity cap, not a quota: the densest shipped field is far below it.
pub const MAX_SCATTER_COUNT: u32 = 4096;

/// Spawn `count` copies of a template object scattered through a region, with a
/// deterministic seed so the layout is reproducible across loads. Each copy is a
/// clone of `template` with `base.id = "{id_prefix}{i}"` and a sampled position;
/// when `asteroid_radius` is set and the template is an asteroid, its radius is
/// randomized too, and its design and kind are drawn from `asteroid_designs`.
/// This is the declarative form of a procedural asteroid field.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScatterObjectsConfig {
    /// The id prefix each copy gets (`"{id_prefix}{i}"`).
    pub id_prefix: String,
    /// How many copies to spawn, capped at [`MAX_SCATTER_COUNT`].
    pub count: u32,
    /// The RNG seed, so the layout is reproducible across loads.
    pub seed: u64,
    /// The region copies are scattered within.
    pub region: ScatterRegion,
    /// The template object each copy clones.
    pub template: ScenarioObjectConfig,
    /// If set and `template.kind` is an asteroid, randomize each rock's radius in
    /// this `[lo, hi]` range.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub asteroid_radius: Option<(Meters, Meters)>,
    /// If `template.kind` is an asteroid, draw each rock's `.nova` asteroid
    /// and its KIND from this weighted mix of `(design, kind, weight)`,
    /// instead of taking the template's. The kind is the shading and equals
    /// the design's own kind; the lint and the load gate refuse another.
    ///
    /// Weights are relative counts, not percentages, so
    /// `[("base/rock", "rock", 24), ("base/carbon", "carbon", 5)]` reads as
    /// "mostly rock, some carbon" and keeps meaning that when a third entry
    /// is added. A field is not one rock: this is what lets a belt have
    /// character without hand-placing every body.
    ///
    /// Drawn from a stream of [`Self::seed`]'s own, so a field is the same
    /// field on every load, and so adding entries to an existing scatter does
    /// not move a single rock or change a single radius.
    ///
    /// REQUIRED, and empty ONLY for a template that is not an asteroid. A
    /// scattered asteroid field with no mix is a lint error and refuses to
    /// spawn: "what is this field made of" has no house answer, and forty rocks
    /// is the last place to guess one.
    pub asteroid_designs: Vec<(AsteroidDesignId, AsteroidKindId, u32)>,
    /// An ABSOLUTE minimum centre-to-centre distance between a copy of this
    /// scatter and EVERY body already scattered this scenario - this action's
    /// earlier copies and every earlier scatter's.
    ///
    /// A floor on top of the rule every scatter already keeps: no two bodies
    /// may interpenetrate, measured against BOTH bodies' own derived reach
    /// ([`ScatterPlacement::radius`]). The pair rule is what stops a field
    /// exploding as it spawns; this is for the breathing room a field wants
    /// beyond touching - a belt whose rocks should read as separate, an
    /// approach lane kept clear.
    ///
    /// Authored in meters, centre to centre, and it means exactly that: a value
    /// smaller than two bodies' combined reach changes nothing, because the
    /// pair rule is the wider of the two.
    ///
    /// A sample that cannot clear the placed copies within
    /// [`Self::SEPARATION_ATTEMPTS`] tries is DROPPED, so a region too small
    /// for `count` bodies yields fewer of them rather than an overlap.
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub min_separation: Option<Meters>,
}

impl ScatterObjectsConfig {
    /// Rejection-sampling budget per copy when [`Self::min_separation`] is set.
    /// Bounded so a hopeless region cannot hang the spawn; the layout stays
    /// deterministic because a rejected sample still advances the seeded RNG.
    pub const SEPARATION_ATTEMPTS: u32 = 64;

    /// One position clear of every `placed` body for a candidate whose own
    /// geometry reaches `reach`, or `None` when the budget runs out.
    ///
    /// Clear means at least `max(min_separation, placed reach + candidate
    /// reach)` from each, so the two rules compose: the pair rule keeps bodies
    /// from touching whatever their sizes, and an authored `min_separation`
    /// raises the floor where the field wants more room than that.
    ///
    /// A field of bodiless copies with no authored separation has nothing to
    /// clear, so the first sample is taken - exactly as before.
    fn sample_clear_of(
        &self,
        placed: &[ScatterPlacement],
        reach: Meters,
        rng: &mut impl rand::Rng,
    ) -> Option<Meters3> {
        let floor = self.min_separation.unwrap_or(Meters::ZERO);
        (0..Self::SEPARATION_ATTEMPTS)
            .map(|_| self.region.sample(rng))
            .find(|candidate| {
                placed.iter().all(|body| {
                    let clearance = floor.max(body.radius + reach);
                    clearance <= Meters::ZERO
                        || body.position.get().distance_squared(candidate.get())
                            >= clearance.squared()
                })
            })
    }
}

/// How far a scattered object's own body reaches from its centre, meters.
///
/// The DERIVED reach, not the authored designation radius: a rock's collider
/// stands several times its authored radius out, and the whole point of the
/// pair rule is that two bodies are measured as they will actually be built.
/// A rock resolves the same seed the spawn does, so the number here is the
/// number the physics step meets.
///
/// A kind with no body - a beacon, a crate, a light, an anchor - reaches
/// nothing and is placed anywhere an authored `min_separation` allows. A ship
/// or a station is not measured either: nothing scatters hulls, and a hull's
/// reach needs the catalogs a command has no access to.
fn body_reach(kind: &ScenarioObjectKind) -> Meters {
    match kind {
        ScenarioObjectKind::Asteroid(rock) => {
            // The seed is resolved onto the copy before this is asked, so
            // `unwrap_or_else` is the template's own id only for an unscattered
            // call.
            let seed = rock.seed.unwrap_or(0);
            rock.radius * rock_geometric_factor(seed)
        }
        ScenarioObjectKind::Planet(planet) => planet.body_radius(),
        ScenarioObjectKind::Cloud(cloud) => cloud.radius,
        ScenarioObjectKind::Anchor(_)
        | ScenarioObjectKind::Spaceship(_)
        | ScenarioObjectKind::Station(_)
        | ScenarioObjectKind::Beacon(_)
        | ScenarioObjectKind::IceField(_)
        | ScenarioObjectKind::Light(_) => Meters::ZERO,
    }
}

impl EventAction<NovaEventWorld> for ScatterObjectsConfig {
    fn action(&self, world: &mut NovaEventWorld, info: &GameEventInfo) {
        use rand::{Rng, RngExt, SeedableRng};
        let mut rng = rand::rngs::StdRng::seed_from_u64(self.seed);
        // Per-rock silhouette seeds come from a SEPARATE stream: drawing them
        // from the position RNG would shift every layout authored before
        // silhouettes became deterministic. The salt only decorrelates the two
        // streams; any fixed value works.
        const SILHOUETTE_SALT: u64 = 0x51E0_0E77_E5EE_D000;
        let mut silhouette_rng = rand::rngs::StdRng::seed_from_u64(self.seed ^ SILHOUETTE_SALT);
        // A THIRD stream, for the same reason: a field that gains a kind mix
        // must keep every position and every radius it already had.
        const KIND_SALT: u64 = 0x00C0_DE0F_A57E_401D;
        let mut kind_rng = rand::rngs::StdRng::seed_from_u64(self.seed ^ KIND_SALT);
        // A FOURTH, for the same reason and one more: a rock's size is now
        // known BEFORE its position, because the pair rule measures the body it
        // is about to place. Drawn from the position stream it would advance
        // with every rejected attempt, so the same rock would change size
        // depending on how crowded the field around it happened to be.
        const RADIUS_SALT: u64 = 0x2A15_ED0B_0D1E_5000;
        let mut radius_rng = rand::rngs::StdRng::seed_from_u64(self.seed ^ RADIUS_SALT);
        // Always the authored count, never thinned by a graphics-quality
        // tier - scatter is gameplay content (asteroid / debris fields).
        // Bounded, though: `count` is an unvalidated authored u32 driving a
        // spawn loop, so an absurd one OOMs from data that passed every gate.
        let count = self.count.min(MAX_SCATTER_COUNT);
        if count != self.count {
            warn!(
                "ScatterObjects: '{}' asks for {} objects; clamped to {MAX_SCATTER_COUNT}",
                self.id_prefix, self.count
            );
        }
        // An asteroid field says what it is made of, in ids this build knows,
        // or it does not spawn. The lint catches both in shipped content; a
        // mod's content can reach the runtime without ever meeting the lint,
        // and a field of forty rocks is exactly the wrong place to invent a
        // default. Weights alone are not the check: a mix of one UNKNOWN id at
        // weight 1 clears a weight test, spawns the full count, and every body
        // then refuses to render - a field of invisible colliders.
        if matches!(self.template.kind, ScenarioObjectKind::Asteroid(_)) {
            let drawn: Vec<&AsteroidKindId> = self
                .asteroid_designs
                .iter()
                .filter(|(_, _, weight)| *weight > 0)
                .map(|(_, kind, _)| kind)
                .collect();
            let unknown: Vec<&AsteroidKindId> = drawn
                .iter()
                .copied()
                .filter(|kind| !is_asteroid_kind(kind))
                .collect();
            if drawn.is_empty() || !unknown.is_empty() {
                error!(
                    "ScatterObjects: '{}' scatters asteroids with no usable kind mix ({} drawable, \
                     unknown kinds {unknown:?}); nothing spawned. Author `asteroid_designs` with \
                     at least one entry of a kind in {:?} at a nonzero weight.",
                    self.id_prefix,
                    drawn.len() - unknown.len(),
                    ASTEROID_KINDS
                );
                return;
            }
        }

        let mix: Vec<((&AsteroidDesignId, &AsteroidKindId), u32)> = self
            .asteroid_designs
            .iter()
            .map(|(design, kind, weight)| ((design, kind), *weight))
            .collect();
        // Seeded with what earlier scatters placed, so abutting sibling fields
        // (a belt's knots) cannot drop rocks into each other.
        let mut placed: Vec<ScatterPlacement> = world.scatter_placements().to_vec();
        let mut dropped = 0u32;
        for i in 0..count {
            let mut object = self.template.clone();
            object.base.id = format!("{}{}", self.id_prefix, i);
            object.base.name = format!("{} {}", self.template.base.name, i);
            // Drawn per index, before the drop check, so copy N keeps its
            // silhouette even when an earlier copy is dropped by separation.
            let silhouette_seed = silhouette_rng.next_u32();
            // Drawn per index too, and unconditionally, so copy N keeps its
            // kind whether or not this scatter is mixed and whether or not an
            // earlier copy was dropped.
            let kind_draw = kind_rng.random_range(0.0f32..1.0);
            // Drawn per index and before the placement, so the body the pair
            // rule measures is the body that spawns.
            let radius_draw = self.asteroid_radius.map(|(lo, hi)| {
                if lo < hi {
                    Meters(radius_rng.random_range(lo.get()..hi.get()))
                } else {
                    lo
                }
            });
            if let ScenarioObjectKind::Asteroid(asteroid) = &mut object.kind {
                // An authored template seed means "every copy identical" and
                // is kept; the default is a stable per-rock silhouette.
                asteroid.seed = asteroid.seed.or(Some(silhouette_seed));
                // The mix is the field's answer, so it REPLACES whatever the
                // template said. The guard above proved it has weight.
                if let Some(&(design, kind)) = mix_pick(&mix, kind_draw) {
                    asteroid.design = design.clone();
                    asteroid.kind = kind.clone();
                }
                if let Some(radius) = radius_draw {
                    asteroid.radius = radius;
                }
            }
            let reach = body_reach(&object.kind);
            let Some(position) = self.sample_clear_of(&placed, reach, &mut rng) else {
                dropped += 1;
                trace!(
                    "ScatterObjects: dropped '{}{}' - no position clearing a {} m body \
                     against a {} m floor in {} attempts",
                    self.id_prefix,
                    i,
                    reach.get(),
                    self.min_separation.unwrap_or_default().get(),
                    Self::SEPARATION_ATTEMPTS
                );
                continue;
            };
            let placement = ScatterPlacement {
                position,
                radius: reach,
            };
            placed.push(placement);
            world.push_scatter_placement(placement);
            object.base.position = position;

            // Reuse the ordinary spawn path so scatter and SpawnScenarioObject
            // stay identical in how they build an object.
            object.action(world, info);
        }

        // ONE line for the whole field, after the fact, so it can report what
        // actually landed rather than what was asked for. The per-copy spawn
        // and drop lines are at trace; a reader chasing which copy went missing
        // turns them on, and everyone else gets the two numbers that say
        // whether the field came out as authored.
        debug!(
            "ScatterObjects: scattered {} of {} '{}' object(s), {} dropped for separation (seed {})",
            count - dropped,
            count,
            self.id_prefix,
            dropped,
            self.seed
        );
    }
}

/// A spherical sensor zone that drives `OnEnter`/`OnExit` when a body crosses
/// its boundary.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScenarioAreaConfig {
    /// The area's scenario `EntityId` (the `id` reported by `OnEnter`/`OnExit`).
    #[reflect(@Names::NewObject)]
    pub id: String,
    /// The area's display name.
    pub name: String,
    /// The area's world position (sphere centre).
    pub position: Meters3,
    /// The area's world rotation.
    pub rotation: Quat,
    /// The sphere radius.
    pub radius: Meters,
}

impl ScenarioAreaConfig {
    /// The area a generated world's `bounds` block authors, under
    /// [`BOUNDS_AREA_ID`]: the sphere at its absolute position, unrotated.
    pub fn bounds(bounds: &ScenarioBoundsConfig) -> Self {
        Self {
            id: BOUNDS_AREA_ID.to_string(),
            name: "World Bounds".to_string(),
            position: bounds.position,
            rotation: Quat::IDENTITY,
            radius: bounds.radius,
        }
    }

    /// Queue the sensor on `world`. The ONE spawn path for an area, whether a
    /// handler's `CreateScenarioArea` or the loader's bounds asked for it, so
    /// both carry the same bundle and die with the scenario.
    pub fn queue(&self, world: &mut NovaEventWorld) {
        let config = self.clone();
        debug!(
            "CreateScenarioArea: creating area '{}' (radius: {} m)",
            config.id,
            config.radius.get()
        );

        world.push_command(move |commands| {
            commands.spawn((
                ScenarioScopedMarker,
                ScenarioAddressableMarker,
                ScenarioAreaMarker,
                Name::new(config.name.clone()),
                EntityId::new(config.id.clone()),
                // Engine boundary: the trigger volume is a Bevy transform
                // and an avian collider, both in world units.
                Transform::from_translation(config.position.to_engine())
                    .with_rotation(config.rotation),
                RigidBody::Static,
                Collider::sphere(config.radius.to_engine()),
                Sensor,
                Visibility::Visible,
            ));
        });
    }
}

impl EventAction<NovaEventWorld> for ScenarioAreaConfig {
    fn action(&self, world: &mut NovaEventWorld, _info: &GameEventInfo) {
        self.queue(world);
    }
}

#[cfg(test)]
mod tests {
    use nova_gameplay::prelude::*;

    use super::*;
    // Apply EVERY queued command: the production sync drains under a per-frame
    // time budget, so a rig asserting on a whole multi-object batch runs it to
    // settled. Shared with nova_authoring's beat walks, which need the same
    // thing through an `App`.
    use crate::test_support::drain_spawns as drain;

    /// The one-frame origin bug the audio engine hears: `SoundSystems` places
    /// its emitters in `PostUpdate` BEFORE `TransformSystems::Propagate` - so
    /// that no cue is ever heard at the wrong volume for a frame - which means
    /// a freshly spawned object's `GlobalTransform` has never been propagated
    /// when the mix reads it. Left at the requirement default it reads as the
    /// world origin, and a ship burning three kilometers out arrives at full
    /// volume, centre-panned, for exactly one frame.
    ///
    /// No `TransformPlugin` here on purpose: the assert is about the pose
    /// BEFORE anything propagates.
    #[test]
    fn a_scenario_object_knows_where_it_is_on_the_frame_it_spawns() {
        let mut world = World::new();
        let at = Meters3::new(-30_000.0, 400.0, 1_200.0);
        let facing = Quat::from_rotation_y(std::f32::consts::FRAC_PI_3);
        let object = world
            .spawn(base_scenario_object(&BaseScenarioObjectConfig {
                id: "raider".to_string(),
                name: "Raider".to_string(),
                position: at,
                rotation: facing,
            }))
            .id();

        let pose = world
            .get::<GlobalTransform>(object)
            .expect("a scenario object carries a world pose");
        assert_eq!(
            pose.translation(),
            at.to_engine(),
            "not the origin, not next frame"
        );
        assert!(pose.rotation().angle_between(facing) < 1e-5);
    }

    /// The authored `SpaceshipConfig.allegiance` override, through the
    /// production spawn path: a NEUTRAL AI ship ends NEUTRAL even though
    /// `AISpaceshipMarker` requires `Allegiance = Enemy` - the spawn action's
    /// explicit insert wins over the requirement default regardless of command
    /// ordering (observer commands apply before the queue's remaining commands,
    /// and a plain insert overwrites). Companion delivery guard: the same spawn
    /// WITHOUT the override ends Enemy, so the Neutral assert cannot pass
    /// vacuously.
    #[test]
    fn authored_allegiance_overrides_the_controller_default() {
        fn spawn_ship(allegiance: Option<Allegiance>) -> Option<Allegiance> {
            let mut app = App::new();
            app.add_plugins(MinimalPlugins);
            app.add_plugins(crate::objects::spaceship::SpaceshipPlugin);
            assert_eq!(app.world().resource::<GameItems>().iter().count(), 0);
            app.init_resource::<NovaEventWorld>();
            app.init_resource::<GameObjectives>();
            app.insert_resource(nova_gameplay::test_support::test_items());

            let config = ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "ship".to_string(),
                    name: "Ship".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                    controller: SpaceshipController::AI(AIControllerConfig::default()),
                    allegiance,
                    ..default()
                }),
            };
            {
                let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
                EventActionConfig::SpawnScenarioObject(config)
                    .action(&mut world, &GameEventInfo::default());
            }
            NovaEventWorld::state_to_world_system(app.world_mut());
            app.update();

            let mut q = app
                .world_mut()
                .query_filtered::<&Allegiance, With<SpaceshipRootMarker>>();
            q.iter(app.world()).next().copied()
        }

        assert_eq!(
            spawn_ship(Some(Allegiance::Neutral)),
            Some(Allegiance::Neutral),
            "the authored override survives the AI marker's Enemy default"
        );
        assert_eq!(
            spawn_ship(None),
            Some(Allegiance::Enemy),
            "delivery guard: without the override the AI default applies"
        );
        // The ALLY variant: an AI-flown ship on the player's side - Lifeline's
        // convoy - rides the same path; the relation-model consequences are
        // pinned in nova_gameplay's ally_relation_tests.
        assert_eq!(
            spawn_ship(Some(Allegiance::Player)),
            Some(Allegiance::Player),
            "an authored Player allegiance survives the AI marker's Enemy default"
        );
    }

    /// A saved world's player comes back as it was saved, through the same
    /// authored spawn a New Game takes: the spawn of the saved id thaws the
    /// record instead of the authored ship. The ship keeps its scenario
    /// identity and its player controller, stands at the saved pose with the
    /// saved motion, and keeps its hold, its balance, its hurt section and
    /// the loss of its destroyed one. The record is a written save's: it
    /// reads back from text first.
    #[test]
    fn a_resumed_player_spawn_thaws_the_saved_ship() {
        use nova_gameplay::test_support::{settle, test_items};
        use nova_ship::prelude::{
            BaseSectionConfig, ControllerSectionConfig, ControllerSectionRotationInput,
            GameSections, HullSectionConfig, NovaFlightPlugin, PDControllerPlugin, SectionConfig,
            SectionKind, SpaceshipSectionPlugin,
        };

        fn app() -> App {
            let mut app = nova_gameplay::test_support::unfinished_integrity_physics_app();
            app.add_plugins((
                PDControllerPlugin,
                SpaceshipSectionPlugin { render: false },
                crate::objects::spaceship::SpaceshipPlugin,
                NovaFlightPlugin,
            ));
            app.insert_resource(GameSections(vec![
                SectionConfig {
                    base: BaseSectionConfig {
                        id: "test_hull".to_string(),
                        ..default()
                    },
                    kind: SectionKind::Hull(HullSectionConfig::default()),
                },
                SectionConfig {
                    base: BaseSectionConfig {
                        id: "test_controller".to_string(),
                        ..default()
                    },
                    kind: SectionKind::Controller(ControllerSectionConfig::default()),
                },
            ]));
            app.init_resource::<NovaEventWorld>();
            app.init_resource::<GameObjectives>();
            app.init_resource::<CargoCanisterIdAllocator>();
            app.insert_resource(test_items());
            app.finish();
            app
        }
        fn spawn_player(app: &mut App) -> Entity {
            let section = |id: &str, prototype: &str, at: Vec3| SpaceshipSectionConfig {
                id: id.into(),
                position: at,
                rotation: Quat::IDENTITY,
                source: SectionSource::prototype(prototype),
            };
            let config = ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "player".to_string(),
                    name: "Player".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                    design: ShipDesignSource::Inline(ShipDesign {
                        sections: vec![
                            section("fore", "test_hull", Vec3::ZERO),
                            section("aft", "test_hull", Vec3::Z),
                            section("helm", "test_controller", Vec3::NEG_Z),
                        ],
                        ..default()
                    }),
                    controller: SpaceshipController::Player(PlayerControllerConfig::default()),
                    credits: 100,
                    ..default()
                }),
            };
            {
                let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
                EventActionConfig::SpawnScenarioObject(config)
                    .action(&mut world, &GameEventInfo::default());
            }
            drain(app.world_mut());
            let world = app.world_mut();
            world
                .query_filtered::<Entity, With<SpaceshipRootMarker>>()
                .single(world)
                .expect("one ship spawns")
        }
        fn sections(world: &mut World, ship: Entity) -> Vec<(String, f32)> {
            let mut sections: Vec<(String, f32)> = world
                .query_filtered::<(&EntityId, &Health, &ChildOf), With<SectionMarker>>()
                .iter(world)
                .filter(|(_, _, child_of)| child_of.parent() == ship)
                .map(|(id, health, _)| (id.0.clone(), health.current))
                .collect();
            sections.sort_by(|a, b| a.0.cmp(&b.0));
            sections
        }

        let mut played = app();
        let ship = spawn_player(&mut played);
        settle(&mut played);
        let world = played.world_mut();
        for (section, id) in world
            .query_filtered::<(Entity, &EntityId, &ChildOf), With<SectionMarker>>()
            .iter(world)
            .filter(|(_, _, child_of)| child_of.parent() == ship)
            .map(|(entity, id, _)| (entity, id.0.clone()))
            .collect::<Vec<_>>()
        {
            if id == "aft" {
                world.entity_mut(section).despawn();
            } else {
                let mut health = world.get_mut::<Health>(section).unwrap();
                health.current = health.max * 0.4;
            }
        }
        let items = world.resource::<GameItems>().clone();
        world.get_mut::<ShipInventory>(ship).unwrap().add(
            &items,
            &ItemDesignId::from("base/IronOre"),
            3,
        );
        world.entity_mut(ship).insert(ShipCredits(555));
        settle(&mut played);
        let world = played.world_mut();
        // A heading neither the authored pose nor the resumed one holds:
        // the helm steers on from the command it froze with.
        let heading = Quat::from_rotation_x(0.3);
        let helm = world
            .query_filtered::<(Entity, &ChildOf), With<ControllerSectionRotationInput>>()
            .iter(world)
            .find(|(_, child_of)| child_of.parent() == ship)
            .map(|(helm, _)| helm)
            .expect("the ship has a helm");
        world
            .entity_mut(helm)
            .insert(ControllerSectionRotationInput(heading));
        let hold = world.get::<ShipInventory>(ship).cloned().unwrap();
        let saved_sections = sections(world, ship);
        assert_eq!(saved_sections.len(), 2, "the aft section is destroyed");
        let frozen = freeze_ship(world, ship).expect("a settled ship freezes");
        let frozen: FrozenShip = ron::from_str(&ron::to_string(&frozen).unwrap()).unwrap();

        let mut resumed = app();
        let pose =
            Transform::from_xyz(120.0, -4.5, 30.25).with_rotation(Quat::from_rotation_y(1.1));
        let motion = (Vec3::new(3.0, 0.0, -1.5), Vec3::new(0.0, 0.25, 0.0));
        resumed.insert_resource(ResumedSpaceship {
            id: EntityId::new("player".to_string()),
            name: "Player".to_string(),
            transform: pose,
            motion,
            ship: frozen,
            fleet: Vec::new(),
            terms: FlownTermsType::Own,
        });
        let ship = spawn_player(&mut resumed);
        let world = resumed.world_mut();
        assert!(
            !world.contains_resource::<ResumedSpaceship>(),
            "the spawn takes the record"
        );
        assert_eq!(world.get::<Transform>(ship), Some(&pose));
        // The body starts at the saved attitude and the helm at the saved
        // command, not at the authored pose: a seed from the authored pose
        // swung the hull on Load.
        let helm = world
            .query::<(&ControllerSectionRotationInput, &ChildOf)>()
            .iter(world)
            .find(|(_, child_of)| child_of.parent() == ship)
            .map(|(input, _)| input.0);
        assert_eq!(helm, Some(heading));
        // Avian reads the rotation back through the `GlobalTransform` affine.
        let body = world.get::<Rotation>(ship).map(|r| r.0).unwrap();
        assert!(
            body.abs_diff_eq(pose.rotation, 1e-6),
            "body {body:?} != saved {:?}",
            pose.rotation
        );
        assert_eq!(
            world.get::<LinearVelocity>(ship).map(|v| v.0),
            Some(motion.0)
        );
        assert_eq!(
            world.get::<AngularVelocity>(ship).map(|w| w.0),
            Some(motion.1)
        );
        settle(&mut resumed);
        let world = resumed.world_mut();
        let root = world.entity(ship);
        assert!(root.contains::<PlayerSpaceshipMarker>());
        assert!(root.contains::<ScenarioAddressableMarker>());
        assert_eq!(
            root.get::<EntityId>().map(|id| id.0.as_str()),
            Some("player")
        );
        assert_eq!(root.get::<ShipInventory>(), Some(&hold));
        assert_eq!(root.get::<ShipCredits>().copied(), Some(ShipCredits(555)));
        assert_eq!(sections(world, ship), saved_sections);
    }

    /// A ship spawned with `section_damage` stands as if it took the damage
    /// in play - the hurt section is hurt, the lost one is missing from a full
    /// pool and can be rebuilt - and nothing breaks to get it there.
    #[test]
    fn a_ship_spawned_damaged_stands_hurt_and_can_be_rebuilt() {
        use nova_gameplay::test_support::{settle, test_items};
        use nova_ship::prelude::{
            unit_cube_link_points, BaseSectionConfig, ControllerSectionConfig, HullSectionConfig,
            NovaFlightPlugin, PDControllerPlugin, SectionConfig, SectionKind,
            SectionRebuildRequest, SpaceshipSectionPlugin,
        };

        #[derive(Resource, Default)]
        struct Broken(usize);

        let mut app = nova_gameplay::test_support::unfinished_integrity_physics_app();
        app.add_plugins((
            PDControllerPlugin,
            SpaceshipSectionPlugin { render: false },
            crate::objects::spaceship::SpaceshipPlugin,
            NovaFlightPlugin,
        ));
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();
        app.init_resource::<CargoCanisterIdAllocator>();
        app.init_resource::<Broken>();
        app.insert_resource(test_items());
        app.add_observer(
            |_: On<Add<IntegrityDestroyMarker>>, mut broken: ResMut<Broken>| {
                broken.0 += 1;
            },
        );
        app.add_observer(|_: On<Add<HealthZeroMarker>>, mut broken: ResMut<Broken>| {
            broken.0 += 1;
        });
        app.finish();

        let section = |id: &str, kind: SectionKind, z: f32| SpaceshipSectionConfig {
            id: id.into(),
            position: Vec3::new(0.0, 0.0, z),
            rotation: Quat::IDENTITY,
            source: SectionSource::Inline(SectionConfig {
                base: BaseSectionConfig {
                    id: id.into(),
                    link_points: unit_cube_link_points(),
                    health: 100.0,
                    ..default()
                },
                kind,
            }),
        };
        let hull = || SectionKind::Hull(HullSectionConfig::default());
        let config = ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "player".to_string(),
                name: "Player".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                design: ShipDesignSource::Inline(ShipDesign {
                    sections: vec![
                        section("aft", hull(), 1.0),
                        section("fore", hull(), 0.0),
                        section(
                            "helm",
                            SectionKind::Controller(ControllerSectionConfig::default()),
                            -1.0,
                        ),
                    ],
                    ..default()
                }),
                section_damage: [
                    ("aft".to_string(), SectionDamageType::Destroyed),
                    (
                        "fore".to_string(),
                        SectionDamageType::Damaged { health: 0.4 },
                    ),
                ]
                .into(),
                controller: SpaceshipController::Player(PlayerControllerConfig::default()),
                ..default()
            }),
        };
        // As content holds it.
        let config: ScenarioObjectConfig =
            ron::from_str(&ron::to_string(&config).unwrap()).unwrap();
        {
            let mut world = app.world_mut().resource_mut::<NovaEventWorld>();
            EventActionConfig::SpawnScenarioObject(config)
                .action(&mut world, &GameEventInfo::default());
        }
        drain(app.world_mut());
        settle(&mut app);

        fn state(app: &mut App) -> (Entity, Vec<(String, f32, f32)>, (f32, f32)) {
            let world = app.world_mut();
            let (ship, pool) = world
                .query_filtered::<(Entity, &Health), With<SpaceshipRootMarker>>()
                .single(world)
                .map(|(ship, pool)| (ship, (pool.current, pool.max)))
                .expect("the one ship stands");
            let mut sections: Vec<_> = world
                .query_filtered::<(&EntityId, &Health), With<SectionMarker>>()
                .iter(world)
                .map(|(id, health)| (id.0.clone(), health.current, health.max))
                .collect();
            sections.sort_by(|a, b| a.0.cmp(&b.0));
            (ship, sections, pool)
        }
        let (ship, sections, pool) = state(&mut app);
        assert_eq!(
            sections,
            [
                ("fore".to_string(), 40.0, 100.0),
                ("helm".to_string(), 100.0, 100.0)
            ]
        );
        assert_eq!(pool, (140.0, 300.0), "the pool counts the lost section");
        assert_eq!(app.world().resource::<Broken>().0, 0, "nothing broke");

        app.world_mut().trigger(SectionRebuildRequest {
            entity: ship,
            section: "aft".to_string(),
        });
        settle(&mut app);
        let (_, sections, pool) = state(&mut app);
        assert_eq!(sections[0], ("aft".to_string(), 100.0, 100.0));
        assert_eq!(pool, (240.0, 300.0));
    }

    /// The behaviour the physics pair buys: a moving scenario body's Transform
    /// advances on EVERY render frame, not just on fixed physics ticks. 4 ms
    /// frames against the 15.6 ms tick mean at most one tick lands inside any
    /// 3-frame span - without easing at least two consecutive frames would show
    /// identical translations.
    ///
    /// Spawned as an ASTEROID, not as the bare base bundle: the body and the
    /// interpolation are a per-kind decision now, and the base carries neither.
    #[test]
    fn dynamic_scenario_bodies_move_between_fixed_ticks() {
        use core::time::Duration;

        use bevy::time::TimeUpdateStrategy;

        let mut app = App::new();
        // Mirrors the integrity physics harness: MeshPlugin because avian's
        // collider-from-mesh backend reads AssetEvent<Mesh> at startup.
        app.add_plugins((
            MinimalPlugins,
            TransformPlugin,
            bevy::asset::AssetPlugin::default(),
            bevy::mesh::MeshPlugin,
            PhysicsPlugins::default(),
        ));
        app.insert_resource(Gravity(Vec3::ZERO));
        app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            0.004,
        )));
        app.finish();

        let world = app.world_mut();
        let body = world
            .spawn((
                base_scenario_object(&BaseScenarioObjectConfig {
                    id: "mover".to_string(),
                    name: "Mover".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                }),
                Collider::cuboid(1.0, 1.0, 1.0),
                ColliderDensity(1.0),
            ))
            .id();
        {
            let mut commands = world.commands();
            let mut entity_commands = commands.entity(body);
            asteroid_scenario_object(
                &mut entity_commands,
                AsteroidConfig {
                    design: "base/rock".into(),
                    kind: KIND_ROCK.into(),
                    destroy_sound: None,
                    radius: Meters(10.0),
                    texture: AssetRef::default(),
                    initial_velocity: MetersPerSecond3::new(100.0, 0.0, 0.0),
                    seed: None,
                    lock_signature: None,
                },
                5,
            );
        }
        world.flush();

        // Warm up past two fixed ticks so the easing has start+end states.
        for _ in 0..10 {
            app.update();
        }

        // Four consecutive 4 ms frames: with easing every frame advances the
        // translation; stair-stepping would repeat a value.
        let mut positions = Vec::new();
        for _ in 0..4 {
            app.update();
            positions.push(app.world().get::<Transform>(body).unwrap().translation.x);
        }
        for pair in positions.windows(2) {
            assert!(
                pair[1] > pair[0],
                "translation must advance every render frame, got {positions:?}"
            );
        }
    }

    /// The despawn action removes exactly the scenario object whose id
    /// matches - and ONLY scenario-scoped entities: spaceship sections
    /// carry EntityId too (per-ship ids like "controller"), and an
    /// unscoped match would rip that section out of every ship.
    #[test]
    fn despawn_action_removes_the_scoped_object_by_id() {
        use nova_events::prelude::EventWorld;

        let mut world = World::new();
        world.init_resource::<NovaEventWorld>();
        world.init_resource::<GameObjectives>();

        let crate_1 = world
            .spawn((
                ScenarioScopedMarker,
                ScenarioAddressableMarker,
                EntityId::new("crate_1".to_string()),
            ))
            .id();
        let crate_2 = world
            .spawn((
                ScenarioScopedMarker,
                ScenarioAddressableMarker,
                EntityId::new("crate_2".to_string()),
            ))
            .id();
        // An unscoped entity with a colliding id - a stand-in for a ship
        // section - must survive.
        let section = world.spawn(EntityId::new("crate_1".to_string())).id();

        let action = DespawnScenarioObjectActionConfig::new("crate_1");
        let mut event_world = world.resource_mut::<NovaEventWorld>();
        action.action(&mut event_world, &GameEventInfo::default());

        // The action only queues; the drain in state_to_world applies it.
        NovaEventWorld::state_to_world_system(&mut world);

        assert!(
            world.get_entity(crate_1).is_err(),
            "the matching scoped object despawns"
        );
        assert!(
            world.get_entity(crate_2).is_ok(),
            "other scoped objects survive"
        );
        assert!(
            world.get_entity(section).is_ok(),
            "an unscoped entity with the same id (a ship section) survives"
        );
    }

    /// A missing id is a warning, not a crash: the drain must complete and
    /// unrelated entities survive (double-despawn / typo path).
    #[test]
    fn despawn_action_with_missing_id_is_harmless() {
        use nova_events::prelude::EventWorld;

        let mut world = World::new();
        world.init_resource::<NovaEventWorld>();
        world.init_resource::<GameObjectives>();

        let bystander = world
            .spawn((
                ScenarioScopedMarker,
                ScenarioAddressableMarker,
                EntityId::new("beacon_1".to_string()),
            ))
            .id();

        let action = DespawnScenarioObjectActionConfig::new("no_such_id");
        let mut event_world = world.resource_mut::<NovaEventWorld>();
        action.action(&mut event_world, &GameEventInfo::default());
        NovaEventWorld::state_to_world_system(&mut world);

        assert!(world.get_entity(bystander).is_ok());
    }

    /// Scatter is deterministic: the same seed yields the same layout every
    /// load (a data file must be reproducible), and samples stay in bounds.
    #[test]
    fn scatter_region_sampling_is_deterministic_and_bounded() {
        use rand::SeedableRng;

        let region = ScatterRegion::Box {
            min: Meters3::new(-100.0, -20.0, -100.0),
            max: Meters3::new(100.0, 20.0, 100.0),
        };

        let sample_10 = || {
            let mut rng = rand::rngs::StdRng::seed_from_u64(42);
            (0..10).map(|_| region.sample(&mut rng)).collect::<Vec<_>>()
        };
        let a = sample_10();
        let b = sample_10();
        assert_eq!(a, b, "same seed must produce the same positions");

        for placed in &a {
            let p = placed.get();
            assert!(p.x >= -100.0 && p.x <= 100.0, "x in box: {p:?}");
            assert!(p.y >= -20.0 && p.y <= 20.0, "y in box: {p:?}");
            assert!(p.z >= -100.0 && p.z <= 100.0, "z in box: {p:?}");
        }
    }

    /// A degenerate region (min == max on an axis) does not panic; it pins that
    /// axis to the value.
    #[test]
    fn scatter_region_degenerate_axis_does_not_panic() {
        use rand::SeedableRng;

        let region = ScatterRegion::Box {
            min: Meters3::new(50.0, 0.0, 50.0),
            max: Meters3::new(50.0, 0.0, 50.0),
        };
        let mut rng = rand::rngs::StdRng::seed_from_u64(1);
        let p = region.sample(&mut rng);
        assert_eq!(p, Meters3::new(50.0, 0.0, 50.0));
    }

    /// A ring with a non-zero centre samples the annulus AROUND that centre, not
    /// around the origin - what an authored belt around a distant body needs.
    #[test]
    fn scatter_region_ring_samples_around_its_center() {
        use rand::SeedableRng;

        let center = Meters3::new(5_000.0, -400.0, -5_600.0);
        let region = ScatterRegion::Ring {
            center,
            inner: Meters(6_200.0),
            outer: Meters(9_000.0),
            y_min: Meters(-1_600.0),
            y_max: Meters(1_600.0),
        };

        let mut rng = rand::rngs::StdRng::seed_from_u64(7);
        for _ in 0..64 {
            let p = region.sample(&mut rng);
            let offset = (p - center).get();
            let planar = Vec2::new(offset.x, offset.z).length();
            assert!(
                (6_200.0..=9_000.0).contains(&planar),
                "planar distance from centre out of the annulus: {planar} ({p:?})"
            );
            assert!(
                offset.y >= -1_600.0 && offset.y <= 1_600.0,
                "y spread: {p:?}"
            );
        }
    }

    /// The rule the scalar floor could not state: two bodies are measured
    /// against BOTH their reaches. A shallow belt's 450 m floor clears its own
    /// rocks and still drops one inside a deep belt's 240 m body, which is the
    /// field that explodes on its first physics step.
    #[test]
    fn a_pair_of_bodies_is_measured_against_both_of_them() {
        use rand::SeedableRng;

        // Two rocks whose reaches add to more than the authored floor.
        let floor = Meters(450.0);
        let standing = ScatterPlacement {
            position: Meters3::ZERO,
            radius: Meters(240.0),
        };
        let arriving = Meters(300.0);
        let apart = Meters(500.0);
        assert!(
            apart > floor && apart < standing.radius + arriving,
            "the gap has to pass the scalar rule and fail the pair rule"
        );

        // A region that can ONLY sample that gap, so the rule is what answers.
        let config = ScatterObjectsConfig {
            id_prefix: "rock_".to_string(),
            count: 1,
            seed: 7,
            region: ScatterRegion::Box {
                min: Meters3::new(apart.get(), 0.0, 0.0),
                max: Meters3::new(apart.get(), 0.0, 0.0),
            },
            template: ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "rock".to_string(),
                    name: "Rock".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Light(LightConfig::Directional {
                    illuminance: 1000.0,
                    color: Color::WHITE,
                    shadows: false,
                    aim: None,
                }),
            },
            asteroid_radius: None,
            asteroid_designs: vec![("base/rock".into(), KIND_ROCK.into(), 1)],
            min_separation: Some(floor),
        };

        let mut rng = rand::rngs::StdRng::seed_from_u64(config.seed);
        assert!(
            config
                .sample_clear_of(&[standing], Meters::ZERO, &mut rng)
                .is_some(),
            "a bodiless copy clears the scalar floor at {} m",
            apart.get()
        );
        assert!(
            config
                .sample_clear_of(&[standing], arriving, &mut rng)
                .is_none(),
            "but a {} m body there would stand inside the {} m one already placed",
            arriving.get(),
            standing.radius.get()
        );
    }

    /// A rock is the size it is drawn at whatever the field around it does.
    /// The radius comes from its own stream, so the attempts a crowded
    /// neighbourhood costs cannot resize it - which is what drawing it from the
    /// position stream did.
    #[test]
    fn a_scattered_rock_keeps_its_size_however_crowded_its_field_is() {
        let field = |count: u32, separation: Option<Meters>| ScatterObjectsConfig {
            id_prefix: "rock_".to_string(),
            count,
            seed: 909,
            region: ScatterRegion::Box {
                min: Meters3::new(-3_000.0, -300.0, -3_000.0),
                max: Meters3::new(3_000.0, 300.0, 3_000.0),
            },
            template: ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "rock".to_string(),
                    name: "Rock".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: "base/rock".into(),
                    kind: KIND_ROCK.into(),
                    destroy_sound: None,
                    radius: Meters(20.0),
                    texture: nova_gameplay::prelude::AssetRef::default(),
                    initial_velocity: MetersPerSecond3::ZERO,
                    seed: None,
                    lock_signature: None,
                }),
            },
            asteroid_radius: Some((Meters(10.0), Meters(60.0))),
            asteroid_designs: vec![("base/rock".into(), KIND_ROCK.into(), 1)],
            min_separation: separation,
        };

        let run = |config: &ScatterObjectsConfig| -> Vec<(String, f32)> {
            let mut world = World::new();
            world.init_resource::<NovaEventWorld>();
            world.init_resource::<GameObjectives>();
            {
                let mut event_world = world.resource_mut::<NovaEventWorld>();
                config.action(&mut event_world, &GameEventInfo::default());
            }
            drain(&mut world);
            let mut query =
                world.query_filtered::<(&EntityId, &AsteroidRadius), With<AsteroidMarker>>();
            let mut sizes: Vec<(String, f32)> = query
                .iter(&world)
                .map(|(id, radius)| (id.0.clone(), radius.0))
                .collect();
            sizes.sort_by(|a, b| a.0.cmp(&b.0));
            sizes
        };

        let open = run(&field(12, None));
        // The same twelve indices, now fighting a floor wide enough to cost
        // most of them their first samples.
        let crowded: Vec<(String, f32)> = run(&field(12, Some(Meters(2_000.0))));

        assert!(!crowded.is_empty(), "the crowded field still places rocks");
        for (id, size) in &crowded {
            let same = open
                .iter()
                .find(|(open_id, _)| open_id == id)
                .expect("the same ids are drawn either way");
            assert_eq!(
                same.1, *size,
                "'{id}' changed size when its neighbours crowded it"
            );
        }
    }

    /// `min_separation` is what keeps a scattered field from spawning inside
    /// itself: uniform sampling WILL put two bodies on top of each other, and
    /// two overlapping dynamic rocks are shoved apart hard enough to destroy
    /// each other on the first physics step. Sampled positions must respect it,
    /// and a region with no room drops copies rather than overlapping them.
    #[test]
    fn scatter_min_separation_is_respected_and_never_hangs() {
        use rand::SeedableRng;

        let scatter = |count: u32, min_separation: Option<Meters>| {
            let config = ScatterObjectsConfig {
                id_prefix: "rock_".to_string(),
                count,
                seed: 11,
                region: ScatterRegion::Box {
                    min: Meters3::new(-1_000.0, -200.0, -1_000.0),
                    max: Meters3::new(1_000.0, 200.0, 1_000.0),
                },
                template: ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: "rock".to_string(),
                        name: "Rock".to_string(),
                        position: Meters3::ZERO,
                        rotation: Quat::IDENTITY,
                    },
                    kind: ScenarioObjectKind::Light(LightConfig::Directional {
                        illuminance: 1000.0,
                        color: Color::WHITE,
                        shadows: false,
                        aim: None,
                    }),
                },
                asteroid_radius: None,
                asteroid_designs: vec![("base/rock".into(), KIND_ROCK.into(), 1)],
                min_separation,
            };
            let mut rng = rand::rngs::StdRng::seed_from_u64(config.seed);
            let mut placed: Vec<ScatterPlacement> = Vec::new();
            for _ in 0..config.count {
                if let Some(position) = config.sample_clear_of(&placed, Meters::ZERO, &mut rng) {
                    placed.push(ScatterPlacement {
                        position,
                        radius: Meters::ZERO,
                    });
                }
            }
            placed
                .into_iter()
                .map(|body| body.position)
                .collect::<Vec<_>>()
        };

        let placed = scatter(12, Some(Meters(400.0)));
        assert_eq!(placed.len(), 12, "the box has room for 12 at 400 m apart");
        for (i, a) in placed.iter().enumerate() {
            for b in placed.iter().skip(i + 1) {
                assert!(
                    a.distance(*b) >= Meters(400.0),
                    "two copies landed {:.1} m apart, under the 400 m separation",
                    a.distance(*b).get()
                );
            }
        }

        // A separation the region cannot satisfy drops the copies it cannot
        // place - it does not loop forever and does not overlap them.
        let crowded = scatter(40, Some(Meters(1_500.0)));
        assert!(
            crowded.len() < 40,
            "an impossible separation must drop copies, got all {} placed",
            crowded.len()
        );
        for (i, a) in crowded.iter().enumerate() {
            for b in crowded.iter().skip(i + 1) {
                assert!(a.distance(*b) >= Meters(1_500.0));
            }
        }

        // No separation authored: every copy is placed, as before the field.
        assert_eq!(scatter(40, None).len(), 40);
    }

    /// Separation holds ACROSS scatters, not just within one. A belt is
    /// authored as sibling knots whose boxes abut - if each scatter only
    /// checked its own copies, the seam between two knots would spawn rocks
    /// inside each other, which is the whole failure `min_separation` exists to
    /// prevent. Two scatters over the SAME box is the worst case.
    #[test]
    fn separation_holds_across_sibling_scatters() {
        let separation = Meters(400.0);
        let scatter = |id_prefix: &str, seed: u64| ScatterObjectsConfig {
            id_prefix: id_prefix.to_string(),
            count: 8,
            seed,
            region: ScatterRegion::Box {
                min: Meters3::new(-1_000.0, -200.0, -1_000.0),
                max: Meters3::new(1_000.0, 200.0, 1_000.0),
            },
            template: ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "rock".to_string(),
                    name: "Rock".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Light(LightConfig::Directional {
                    illuminance: 1000.0,
                    color: Color::WHITE,
                    shadows: false,
                    aim: None,
                }),
            },
            asteroid_radius: None,
            asteroid_designs: vec![("base/rock".into(), KIND_ROCK.into(), 1)],
            min_separation: Some(separation),
        };

        let mut event_world = NovaEventWorld::default();
        scatter("knot_a_", 11).action(&mut event_world, &GameEventInfo::default());
        let after_first = event_world.scatter_placements().len();
        scatter("knot_b_", 22).action(&mut event_world, &GameEventInfo::default());

        let placed = event_world.scatter_placements();
        assert_eq!(after_first, 8, "the first scatter placed all 8");
        assert_eq!(
            placed.len(),
            16,
            "both scatters placed all 8, got {placed:?}"
        );
        for (i, a) in placed.iter().enumerate() {
            for b in placed.iter().skip(i + 1) {
                assert!(
                    a.position.distance(b.position) >= separation,
                    "two copies landed {:.1} m apart, under the {:.0} m separation",
                    a.position.distance(b.position).get(),
                    separation.get()
                );
            }
        }

        // Teardown drops them, or the next load of the same scenario would
        // scatter around a field that no longer exists.
        event_world.clear();
        assert!(event_world.scatter_placements().is_empty());
    }

    /// `center` is required: a ring that omits it is refused at the parse, so
    /// an origin-centred belt is authored, not inferred.
    #[cfg(feature = "serde")]
    #[test]
    fn a_ring_without_a_center_does_not_deserialize() {
        let err = ron::from_str::<ScatterRegion>(
            "Ring(inner: 100.0, outer: 200.0, y_min: -10.0, y_max: 10.0)",
        )
        .expect_err("a ring without a centre is refused");
        assert!(
            err.to_string().contains("center"),
            "the refusal must name the missing field: {err}"
        );
    }

    #[cfg(feature = "serde")]
    #[test]
    fn scatter_objects_config_round_trips_through_ron() {
        let config = ScatterObjectsConfig {
            id_prefix: "rock_".to_string(),
            count: 12,
            seed: 7,
            region: ScatterRegion::Ring {
                center: Meters3::new(100.0, 0.0, -200.0),
                inner: Meters(1_000.0),
                outer: Meters(1_500.0),
                y_min: Meters(-200.0),
                y_max: Meters(200.0),
            },
            template: ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "rock".to_string(),
                    name: "Rock".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: "base/rock".into(),
                    kind: KIND_ROCK.into(),
                    destroy_sound: None,
                    radius: Meters(20.0),
                    texture: nova_gameplay::prelude::AssetRef::from("textures/asteroid.png"),
                    initial_velocity: MetersPerSecond3::ZERO,
                    seed: None,
                    lock_signature: None,
                }),
            },
            asteroid_radius: Some((Meters(10.0), Meters(30.0))),
            asteroid_designs: vec![("base/rock".into(), KIND_ROCK.into(), 1)],
            min_separation: None,
        };

        let ron = ron::to_string(&config).expect("serialize");
        let back: ScatterObjectsConfig = ron::from_str(&ron).expect("deserialize");
        assert_eq!(back.id_prefix, "rock_");
        assert_eq!(back.count, 12);
        assert_eq!(back.seed, 7);
        assert_eq!(
            back.asteroid_radius,
            Some((Meters(10.0), Meters(30.0))),
            "the pair round-trips as bare meters"
        );
        // The nested enum fields most likely to regress in a serde change: the
        // region variant and the template's asset ref must survive intact.
        match back.region {
            ScatterRegion::Ring {
                center,
                inner,
                outer,
                y_min,
                y_max,
            } => {
                assert_eq!(center, Meters3::new(100.0, 0.0, -200.0));
                assert_eq!(
                    (inner, outer, y_min, y_max),
                    (
                        Meters(1_000.0),
                        Meters(1_500.0),
                        Meters(-200.0),
                        Meters(200.0)
                    )
                );
            }
            other => panic!("region variant changed on round-trip: {other:?}"),
        }
        match &back.template.kind {
            ScenarioObjectKind::Asteroid(asteroid) => {
                assert_eq!(asteroid.texture.path(), Some("textures/asteroid.png"))
            }
            other => panic!("template kind changed on round-trip: {other:?}"),
        }
    }

    /// The scatter ACTION spawns exactly `count` scoped objects, each with an id
    /// under the prefix, a position inside the region, and a radius in range.
    /// Mirrors the despawn harness: fire into a `NovaEventWorld`, drain, assert on
    /// the world. Guards the spawn loop that only the windowed example exercised.
    #[test]
    fn scatter_action_spawns_count_objects_in_region() {
        // Room for eight sized bodies: a rock of this template reaches several
        // times its authored radius, and no two may interpenetrate.
        let region_min = Meters3::new(-2_000.0, -500.0, -2_000.0);
        let region_max = Meters3::new(2_000.0, 500.0, 2_000.0);
        let config = ScatterObjectsConfig {
            id_prefix: "rock_".to_string(),
            count: 8,
            seed: 123,
            region: ScatterRegion::Box {
                min: region_min,
                max: region_max,
            },
            template: ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "rock".to_string(),
                    name: "Rock".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: "base/rock".into(),
                    kind: KIND_ROCK.into(),
                    destroy_sound: None,
                    radius: Meters(20.0),
                    texture: nova_gameplay::prelude::AssetRef::default(),
                    initial_velocity: MetersPerSecond3::ZERO,
                    seed: None,
                    lock_signature: None,
                }),
            },
            asteroid_radius: Some((Meters(10.0), Meters(30.0))),
            asteroid_designs: vec![("base/rock".into(), KIND_ROCK.into(), 1)],
            min_separation: None,
        };

        let mut world = World::new();
        world.init_resource::<NovaEventWorld>();
        world.init_resource::<GameObjectives>();
        {
            let mut event_world = world.resource_mut::<NovaEventWorld>();
            config.action(&mut event_world, &GameEventInfo::default());
        }
        // The action only queues; the drain in state_to_world applies the spawns.
        drain(&mut world);

        let mut query = world
            .query_filtered::<(&EntityId, &Transform, &AsteroidRadius), With<AsteroidMarker>>();
        let mut ids: Vec<String> = Vec::new();
        let (min, max) = (region_min.get(), region_max.get());
        for (id, transform, radius) in query.iter(&world) {
            // The spawned pose is engine-side, so it crosses back to meet the
            // authored bounds.
            let p = Meters3::from_engine(transform.translation).get();
            assert!(p.x >= min.x && p.x <= max.x, "x in region: {p:?}");
            assert!(p.y >= min.y && p.y <= max.y, "y in region: {p:?}");
            assert!(p.z >= min.z && p.z <= max.z, "z in region: {p:?}");
            assert!(
                radius.0 >= 1.0 && radius.0 <= 3.0,
                "10 m to 30 m of authored radius is 1 to 3 world units: {}",
                radius.0
            );
            assert!(id.0.starts_with("rock_"), "id has the prefix: {}", id.0);
            ids.push(id.0.clone());
        }

        assert_eq!(ids.len(), 8, "scatter spawns exactly `count` objects");
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 8, "scattered ids are unique (no collision)");
    }

    /// Scatter fills each rock's silhouette seed deterministically from its
    /// own authored seed: the same action produces the same id -> seed map on
    /// every load, and an authored template seed (every copy identical) is
    /// kept. The seeds come from a stream SEPARATE from position sampling, so
    /// enabling them cannot shift layouts authored before the field existed.
    #[test]
    fn scatter_assigns_deterministic_silhouette_seeds() {
        let config = |template_seed: Option<u32>| ScatterObjectsConfig {
            id_prefix: "rock_".to_string(),
            count: 6,
            seed: 123,
            region: ScatterRegion::Box {
                min: Meters3::new(-2_000.0, -500.0, -2_000.0),
                max: Meters3::new(2_000.0, 500.0, 2_000.0),
            },
            template: ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "rock".to_string(),
                    name: "Rock".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: "base/rock".into(),
                    kind: KIND_ROCK.into(),
                    destroy_sound: None,
                    radius: Meters(20.0),
                    texture: nova_gameplay::prelude::AssetRef::default(),
                    initial_velocity: MetersPerSecond3::ZERO,
                    seed: template_seed,
                    lock_signature: None,
                }),
            },
            asteroid_radius: None,
            asteroid_designs: vec![("base/rock".into(), KIND_ROCK.into(), 1)],
            min_separation: None,
        };

        let run = |config: &ScatterObjectsConfig| -> Vec<(String, u32)> {
            let mut world = World::new();
            world.init_resource::<NovaEventWorld>();
            world.init_resource::<GameObjectives>();
            {
                let mut event_world = world.resource_mut::<NovaEventWorld>();
                config.action(&mut event_world, &GameEventInfo::default());
            }
            drain(&mut world);
            let mut query =
                world.query_filtered::<(&EntityId, &AsteroidSeed), With<AsteroidMarker>>();
            let mut seeds: Vec<(String, u32)> = query
                .iter(&world)
                .map(|(id, seed)| (id.0.clone(), **seed))
                .collect();
            seeds.sort();
            seeds
        };

        let derived = config(None);
        let first = run(&derived);
        assert_eq!(first.len(), 6);
        let distinct: std::collections::HashSet<_> = first.iter().map(|(_, seed)| *seed).collect();
        assert!(
            distinct.len() > 1,
            "per-rock seeds differ; identical copies are the AUTHORED case"
        );
        assert_eq!(first, run(&derived), "the id -> seed map is reproducible");

        let authored = run(&config(Some(42)));
        assert!(
            authored.iter().all(|(_, seed)| *seed == 42),
            "an authored template seed is kept on every copy: {authored:?}"
        );
    }

    /// A mixed field is reproducible and actually mixed: the same action gives
    /// the same id -> kind map on every load, every id in the mix lands on at
    /// least one rock, and an UNMIXED scatter keeps whatever the template
    /// authored. The proportions are asserted loosely - a weight is a relative
    /// count over a draw, not a quota - but the rare kind appearing at all is
    /// exact, because a mix whose rare kind never shows up is not a mix.
    #[test]
    fn scatter_draws_kinds_from_a_weighted_mix() {
        let config = |mix: Vec<(AsteroidKindId, u32)>| ScatterObjectsConfig {
            id_prefix: "rock_".to_string(),
            count: 60,
            seed: 4_711,
            region: ScatterRegion::Box {
                min: Meters3::new(-2_500.0, -200.0, -2_500.0),
                max: Meters3::new(2_500.0, 200.0, 2_500.0),
            },
            template: ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "rock".to_string(),
                    name: "Rock".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: "base/carbon".into(),
                    kind: KIND_CARBON.into(),
                    destroy_sound: None,
                    radius: Meters(20.0),
                    texture: nova_gameplay::prelude::AssetRef::default(),
                    initial_velocity: MetersPerSecond3::ZERO,
                    seed: None,
                    lock_signature: None,
                }),
            },
            asteroid_radius: None,
            asteroid_designs: mix
                .into_iter()
                .map(|(kind, weight)| (AsteroidDesignId(format!("base/{kind}")), kind, weight))
                .collect(),
            min_separation: None,
        };

        let run = |config: &ScatterObjectsConfig| -> Vec<(String, String)> {
            let mut world = World::new();
            world.init_resource::<NovaEventWorld>();
            world.init_resource::<GameObjectives>();
            {
                let mut event_world = world.resource_mut::<NovaEventWorld>();
                config.action(&mut event_world, &GameEventInfo::default());
            }
            drain(&mut world);
            let mut query =
                world.query_filtered::<(&EntityId, &AsteroidKind), With<AsteroidMarker>>();
            let mut kinds: Vec<(String, String)> = query
                .iter(&world)
                .map(|(id, kind)| (id.0.clone(), kind.0.to_string()))
                .collect();
            kinds.sort();
            kinds
        };

        let mix = vec![
            (KIND_ROCK.into(), 6),
            (KIND_ICE.into(), 3),
            (KIND_METAL.into(), 1),
        ];
        let mixed = config(mix);
        let first = run(&mixed);
        assert_eq!(first.len(), 60);
        assert_eq!(first, run(&mixed), "the id -> kind map is reproducible");

        for wanted in [KIND_ROCK, KIND_METAL, KIND_ICE] {
            assert!(
                first.iter().any(|(_, kind)| kind == wanted),
                "'{wanted}' is in the mix, so some rock is made of it: {first:?}"
            );
        }
        let stone = first.iter().filter(|(_, k)| k == KIND_ROCK).count();
        assert!(
            stone > 60 / 4,
            "six parts in ten is the majority kind, not a garnish: {stone} of 60"
        );

        // A field with no mix does not fall back to the template and does not
        // fall back to stone: it does not spawn. The lint refuses this
        // statically, and this is the runtime holding the same line for content
        // the lint never saw.
        let unmixed = run(&config(vec![]));
        assert!(
            unmixed.is_empty(),
            "an asteroid field with no kind mix spawns nothing: {unmixed:?}"
        );
        let zeroed = run(&config(vec![(KIND_ROCK.into(), 0)]));
        assert!(
            zeroed.is_empty(),
            "a mix that is all zero weight is no mix: {zeroed:?}"
        );
        // Weights are not the check - IDS are. A typo at a nonzero weight
        // clears any weight test and then loses the draw for a share of the
        // field, and those rocks reach the render path with no kind to shade
        // them: colliders, gravity and lock signatures, no mesh.
        let typo = run(&config(vec![(KIND_ROCK.into(), 6), ("granit".into(), 4)]));
        assert!(
            typo.is_empty(),
            "a mix naming a kind nobody ships spawns nothing: {typo:?}"
        );
    }

    /// A direct spawn holds the scatter's line: a rock that names a kind
    /// nobody ships spawns nothing. Before this refusal the rock spawned with
    /// its collider, gravity and lock signature and then the render path
    /// refused it a mesh - an invisible body in the flight path.
    #[test]
    fn a_direct_spawn_of_an_unknown_asteroid_kind_spawns_nothing() {
        let mut world = World::new();
        world.init_resource::<NovaEventWorld>();
        world.init_resource::<GameObjectives>();
        let config = ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "rock".to_string(),
                name: "Rock".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                design: "base/granit".into(),
                kind: "granit".into(),
                destroy_sound: None,
                radius: Meters(20.0),
                texture: nova_gameplay::prelude::AssetRef::default(),
                initial_velocity: MetersPerSecond3::ZERO,
                seed: None,
                lock_signature: None,
            }),
        };
        {
            let mut event_world = world.resource_mut::<NovaEventWorld>();
            config.action(&mut event_world, &GameEventInfo::default());
        }
        drain(&mut world);

        let mut spawned = world.query::<&EntityId>();
        let ids: Vec<String> = spawned.iter(&world).map(|id| id.0.clone()).collect();
        assert!(
            ids.is_empty(),
            "a rock of an unknown kind spawns no entity: {ids:?}"
        );
    }

    /// A Rust direct spawn that skipped lint refuses non-finite motion
    /// before building either kind of dynamic body.
    #[test]
    fn spawn_refuses_non_finite_motion_on_a_ship_or_asteroid() {
        for bad in [
            MetersPerSecond3::new(f32::NAN, 0.0, 0.0),
            MetersPerSecond3::new(0.0, f32::INFINITY, 0.0),
        ] {
            for kind in [
                ScenarioObjectKind::Spaceship(SpaceshipConfig {
                    controller: SpaceshipController::None,
                    initial_velocity: bad,
                    ..default()
                }),
                ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: "base/rock".into(),
                    radius: Meters(20.0),
                    initial_velocity: bad,
                    texture: AssetRef::default(),
                    kind: KIND_ROCK.into(),
                    destroy_sound: None,
                    lock_signature: None,
                    seed: None,
                }),
            ] {
                let mut world = World::new();
                world.init_resource::<NovaEventWorld>();
                world.init_resource::<GameObjectives>();
                let config = ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: "body".to_string(),
                        name: "Body".to_string(),
                        position: Meters3::ZERO,
                        rotation: Quat::IDENTITY,
                    },
                    kind,
                };
                {
                    let mut event_world = world.resource_mut::<NovaEventWorld>();
                    config.action(&mut event_world, &GameEventInfo::default());
                }
                drain(&mut world);

                let mut spawned = world.query::<&EntityId>();
                let ids: Vec<String> = spawned.iter(&world).map(|id| id.0.clone()).collect();
                assert!(
                    ids.is_empty(),
                    "a body with initial_velocity {bad:?} spawned: {ids:?}"
                );
            }
        }
    }

    /// Scatter is gameplay content, so it spawns the full authored count on
    /// EVERY graphics tier. Regression: even with the cheapest (Low)
    /// [`GraphicsBudget`] inserted and carried into the event world, the field
    /// is not thinned. Mirrors the full-count harness above with a Low budget
    /// inserted first, to prove the budget has no effect on scatter counts.
    #[test]
    fn scatter_action_ignores_graphics_budget() {
        use nova_gameplay::prelude::{GraphicsBudget, GraphicsQuality};

        let authored_count = 20u32;
        let config = ScatterObjectsConfig {
            id_prefix: "rock_".to_string(),
            count: authored_count,
            seed: 123,
            region: ScatterRegion::Box {
                min: Meters3::new(-2_000.0, -500.0, -2_000.0),
                max: Meters3::new(2_000.0, 500.0, 2_000.0),
            },
            template: ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "rock".to_string(),
                    name: "Rock".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                    design: "base/rock".into(),
                    kind: KIND_ROCK.into(),
                    destroy_sound: None,
                    radius: Meters(20.0),
                    texture: nova_gameplay::prelude::AssetRef::default(),
                    initial_velocity: MetersPerSecond3::ZERO,
                    seed: None,
                    lock_signature: None,
                }),
            },
            asteroid_radius: Some((Meters(10.0), Meters(30.0))),
            asteroid_designs: vec![("base/rock".into(), KIND_ROCK.into(), 1)],
            min_separation: None,
        };

        // The cheapest tier: if any preset were going to thin scatter, this is the
        // one that would. It must not.
        let low_budget = GraphicsBudget::for_quality(GraphicsQuality::Low);

        let mut world = World::new();
        world.init_resource::<NovaEventWorld>();
        world.init_resource::<GameObjectives>();
        world.insert_resource(low_budget);
        // Pulls the budget into the event world, exactly as the PostUpdate chain
        // does before the queue processes. This is a no-op now that scatter
        // ignores the budget - kept to prove that even a Low budget present in the
        // world does not thin the field.
        NovaEventWorld::world_to_state_system(&mut world);
        {
            let mut event_world = world.resource_mut::<NovaEventWorld>();
            config.action(&mut event_world, &GameEventInfo::default());
        }
        drain(&mut world);

        let mut query = world.query_filtered::<&EntityId, With<AsteroidMarker>>();
        let spawned = query.iter(&world).count();
        assert_eq!(
            spawned as u32, authored_count,
            "scatter spawns the full authored count ({authored_count}) even on Low - it is never thinned"
        );
    }

    /// Bypass proof (D-T7 id-rule gate, revision 3): a code-built
    /// `SpawnScenarioObject` skips every content check - no lint, nothing
    /// refuses it - so the runtime guard in `spawn_scenario_spaceship` is the
    /// only thing standing between a bad section id and a half-built ship. It
    /// must panic, naming the object and the error, BEFORE the root spawns.
    ///
    /// `catch_unwind` rather than `#[should_panic]`: the root-spawn move
    /// (section 4, D-T7 revision 3) put the root spawn and the check in the
    /// SAME command, so nothing else was queued for this object either way -
    /// catching the panic and then querying the same world proves the
    /// negative directly instead of taking it on faith from the message.
    #[test]
    fn a_code_built_ship_with_a_bad_section_id_panics_before_its_root_spawns() {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.add_plugins(crate::objects::spaceship::SpaceshipPlugin);
        app.init_resource::<NovaEventWorld>();
        app.init_resource::<GameObjectives>();

        let dup = |id: &str, z: f32| SpaceshipSectionConfig {
            id: id.to_string(),
            position: Vec3::new(0.0, 0.0, z),
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype("hull"),
        };
        let config = ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "bad_ship".to_string(),
                name: "Bad Ship".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                controller: SpaceshipController::AI(AIControllerConfig::default()),
                design: ShipDesignSource::Inline(ShipDesign {
                    sections: vec![dup("dup", 0.0), dup("dup", 1.0)],
                    ..default()
                }),
                ..default()
            }),
        };
        {
            let mut event_world = app.world_mut().resource_mut::<NovaEventWorld>();
            EventActionConfig::SpawnScenarioObject(config)
                .action(&mut event_world, &GameEventInfo::default());
        }

        let world = app.world_mut();
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            NovaEventWorld::state_to_world_system(world);
        }));
        let message = panicked
            .err()
            .and_then(|payload| payload.downcast::<String>().ok())
            .map(|message| *message)
            .unwrap_or_default();
        assert!(
            message.contains("bad_ship") && message.contains("twice"),
            "the panic names the object and the id-rule error: {message}"
        );
        assert!(
            scoped_entities(world, "bad_ship").is_empty(),
            "no root spawns for a design the panic refused"
        );
    }
}
