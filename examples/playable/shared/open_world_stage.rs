//! Staging for the hand-played open-world examples: start New Game as the
//! Create World modal does, wait for the window to stream in and the start
//! to dock the player at its starting station, undock, jump the player to
//! the origin, choose a generated station in the origin's window, and berth
//! the player there until the dock takes.
//!
//! Include it with `#[path = "shared/open_world_stage.rs"] mod
//! open_world_stage;`. [`isolate_the_profile`] runs first in `main`;
//! [`OpenWorldStartPlugin`] starts the world; the rest are `&mut World`
//! helpers an example's own phase machine calls. Nothing here saves: the
//! session has no save folder, as `station_docked_sandbox` has none.

#![allow(
    dead_code,
    reason = "each example uses part of the shared staging, and an include compiles it per example"
)]

use avian3d::prelude::{
    AngularVelocity, Collider, ColliderOf, ColliderTransform, LinearVelocity, Position,
    RigidBodyColliders, Rotation, Sensor, SpatialQuery, SpatialQueryFilter,
};
use bevy::{ecs::system::SystemState, prelude::*};
use nova_protocol::prelude::*;
use nova_world::prelude::{desired_sectors, SectorRoot, WorldClock, WorldConfig};

/// Point this run's settings and saves at a folder of its own under
/// `target/example-profiles/`, so no player's saved world is in the way and
/// nothing this run does touches it. Call it first in `main`.
pub fn isolate_the_profile(crate_name: &str) {
    let profile = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
        "target/example-profiles/{crate_name}-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .expect("the clock is after 1970")
            .as_nanos(),
    ));
    std::env::set_var(nova_assets::storage::CONFIG_ROOT_ENV, &profile);
    // Saves land here too: an editor walk's Ctrl+S is a real save.
    if std::env::var_os(nova_assets::mod_cache::MOD_CACHE_ROOT_ENV).is_none() {
        std::env::set_var(
            nova_assets::mod_cache::MOD_CACHE_ROOT_ENV,
            profile.join("data"),
        );
    }
}

/// Starts New Game on `seed` as start role `role` the first time the main
/// menu comes up, with no save folder. A later Back to Main Menu stays on
/// the menu.
pub struct OpenWorldStartPlugin {
    /// The world seed.
    pub seed: u32,
    /// The start role id.
    pub role: String,
}

/// The start this run asked for, and whether it started.
#[derive(Resource, Clone, Debug)]
pub struct OpenWorldStart {
    /// The world seed.
    pub seed: u32,
    /// The start role id.
    pub role: String,
    /// New Game was started.
    pub started: bool,
}

impl Plugin for OpenWorldStartPlugin {
    fn build(&self, app: &mut App) {
        app.insert_resource(OpenWorldStart {
            seed: self.seed,
            role: self.role.clone(),
            started: false,
        });
        app.add_systems(OnEnter(GameStates::MainMenu), start_the_world);
    }
}

/// Start New Game as the Create World modal does, once.
///
/// # Panics
///
/// On a role no loaded mod authors: the list of known roles is in the
/// message.
fn start_the_world(
    mut commands: Commands,
    mut start: ResMut<OpenWorldStart>,
    roles: Res<GameStartRoles>,
    loaded: Res<LoadedSectionPacks>,
    styles: Res<GameStyles>,
    items: Res<GameItems>,
    consumables: Res<GameConsumables>,
    profiles: Res<GameTradeProfiles>,
    mut mode: ResMut<GameMode>,
    mut pick: ResMut<NewGameScenario>,
    mut state: ResMut<NextState<GameStates>>,
) {
    if start.started {
        return;
    }
    let role = StartRoleDesignId::from(start.role.as_str());
    if roles.get_role(&role).is_none() {
        let known: Vec<&str> = roles.0.iter().map(|role| role.id.as_str()).collect();
        panic!("open world stage: no start role '{role}'; the roles are {known:?}");
    }
    let session = start_session(
        start.seed,
        role,
        &loaded,
        &styles,
        &items,
        &consumables,
        &profiles,
    )
    .unwrap_or_else(|refusal| panic!("open world stage: seed {} refused: {refusal}", start.seed));
    info!(
        "open world stage: the start docks at '{}' at {:?}",
        session.start.id, session.start.position
    );
    commands.insert_resource(session);
    pick.0 = None;
    *mode = GameMode::NewGame;
    state.set(GameStates::Playing);
    start.started = true;
    info!(
        "open world stage: New Game on seed {} as '{}', no save folder",
        start.seed, start.role
    );
}

/// The one player ship, if exactly one stands.
pub fn the_player(world: &mut World) -> Option<Entity> {
    let mut players = world.query_filtered::<Entity, With<PlayerSpaceshipMarker>>();
    let mut players = players.iter(world);
    let player = players.next()?;
    players.next().is_none().then_some(player)
}

/// The world's cell edge, once the world is armed.
pub fn sector_edge(world: &World) -> Option<Meters> {
    world
        .get_resource::<WorldConfig<NovaLayeredWorld>>()
        .map(|config| config.sector_edge)
}

/// The cell `position` (engine units) stands in.
pub fn cell_of(world: &World, position: Vec3) -> Option<SectorCoord> {
    sector_edge(world).map(|edge| SectorCoord::containing(Meters3::from_engine(position), edge))
}

/// Whether the world is armed around one player ship and the live set is
/// exactly the window around `centre`.
pub fn window_is(world: &mut World, centre: SectorCoord) -> bool {
    let Some(radius) = world
        .get_resource::<WorldConfig<NovaLayeredWorld>>()
        .map(|config| config.active_radius)
    else {
        return false;
    };
    if the_player(world).is_none() {
        return false;
    }
    let live: std::collections::BTreeSet<SectorCoord> = world
        .query::<&SectorRoot>()
        .iter(world)
        .map(|root| root.0)
        .collect();
    live == desired_sectors(centre, radius)
}

/// Whether the window around the player's own cell has streamed in.
pub fn window_settled(world: &mut World) -> bool {
    let Some(player) = the_player(world) else {
        return false;
    };
    let Some(cell) = world
        .get::<Position>(player)
        .and_then(|position| cell_of(world, position.0))
    else {
        return false;
    };
    window_is(world, cell)
}

/// One generated station as the chooser sees it.
pub struct StationCandidate<'a> {
    /// Its generated id.
    pub id: &'a GeneratedBodyId,
    /// Where it stands, engine units.
    pub position: Vec3,
    /// What it offers, if anything.
    pub services: Option<&'a StationServices>,
    /// It is a dead station.
    pub derelict: bool,
    /// Its side.
    pub allegiance: Option<&'a Allegiance>,
    /// It sells hulls, or is about to.
    pub sells_hulls: bool,
    /// It keeps live workers, which it hires out as escorts.
    pub keeps_workers: bool,
}

impl StationCandidate<'_> {
    /// A living station that offers `service`.
    pub fn offers_service(&self, service: StationServiceType) -> bool {
        station_offers(self.services, self.derelict, service)
    }

    /// Not on the Enemy side.
    pub fn not_enemy(&self) -> bool {
        self.allegiance != Some(&Allegiance::Enemy)
    }
}

/// The chosen station: its id, its cell and where it stood.
#[derive(Clone, Debug)]
pub struct ChosenStation {
    /// Its generated id.
    pub id: GeneratedBodyId,
    /// The cell it stands in.
    pub cell: SectorCoord,
    /// Where it stood when chosen.
    pub position: Meters3,
}

/// Whether `station` holds, or is about to hold, a hull for sale.
pub fn station_sells_hulls(world: &World, station: Entity) -> bool {
    let parked = world.get::<ParkedHulls>(station).is_some_and(|parked| {
        parked
            .iter()
            .any(|hull| world.get::<ParkedHullType>(hull) == Some(&ParkedHullType::Sale))
    });
    let pending = world
        .get::<PendingParkedHulls>(station)
        .is_some_and(|pending| {
            pending.0.iter().any(|hull| match hull {
                PendingParkedHull::Offer(_) => true,
                PendingParkedHull::Frozen(frozen) => frozen.terms() == ParkedHullType::Sale,
            })
        });
    parked || pending
}

/// The player's cell, once the player stands in an armed world.
pub fn player_cell(world: &mut World) -> Option<SectorCoord> {
    let player = the_player(world)?;
    let at = world.get::<Position>(player)?.0;
    cell_of(world, at)
}

/// The station nearest the player that `accept` takes, outside the player's
/// cell and never the session's starting station, with ties broken by id.
pub fn nearest_station(
    world: &mut World,
    accept: impl Fn(&StationCandidate<'_>) -> bool,
) -> Option<ChosenStation> {
    let edge = sector_edge(world)?;
    let home = player_cell(world)?;
    let player = the_player(world)?;
    let at = Meters3::from_engine(world.get::<Position>(player)?.0);
    let start = world
        .get_resource::<OpenWorldSession>()
        .map(|session| session.start.id.clone());
    let workers: Vec<GeneratedBodyId> = world
        .query::<&StationAssignment>()
        .iter(world)
        .map(|assignment| assignment.station.clone())
        .collect();
    let mut q_stations = world.query_filtered::<(
        Entity,
        &GeneratedBodyId,
        &Position,
        Option<&StationServices>,
        Has<DerelictShipMarker>,
        Option<&Allegiance>,
    ), With<StationMarker>>();
    let world: &World = world;
    let mut stations: Vec<(f32, GeneratedBodyId, Vec3)> = q_stations
        .iter(world)
        .filter(|(station, id, position, services, derelict, allegiance)| {
            accept(&StationCandidate {
                id,
                position: position.0,
                services: *services,
                derelict: *derelict,
                allegiance: *allegiance,
                sells_hulls: station_sells_hulls(world, *station),
                keeps_workers: workers.contains(id),
            }) && SectorCoord::containing(Meters3::from_engine(position.0), edge) != home
                && start.as_ref() != Some(*id)
        })
        .map(|(_, id, position, ..)| {
            (
                Meters3::from_engine(position.0).distance(at).get(),
                id.clone(),
                position.0,
            )
        })
        .collect();
    stations.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let (distance, id, at) = stations.into_iter().next()?;
    let position = Meters3::from_engine(at);
    let cell = SectorCoord::containing(position, edge);
    info!("open world stage: chose station '{id}' in cell {cell}, {distance:.0} m out");
    Some(ChosenStation { id, cell, position })
}

/// The entity wearing generated id `id`, if one does.
pub fn body_by_id(world: &mut World, id: &GeneratedBodyId) -> Option<Entity> {
    world
        .query::<(Entity, &GeneratedBodyId)>()
        .iter(world)
        .find(|(_, worn)| *worn == id)
        .map(|(entity, _)| entity)
}

/// Jump `ship` to `at`, at rest.
pub fn jump_to(world: &mut World, ship: Entity, at: Meters3) {
    world.entity_mut(ship).insert((
        Position(at.to_engine()),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
}

/// Jump `ship` to `at`, at rest, bow along `forward` (engine axes), with the
/// flight rig on the same heading: left on the old heading, the rig turns the
/// hull back the moment the jump lands.
pub fn jump_facing(world: &mut World, ship: Entity, at: Meters3, forward: Vec3) {
    let up = if forward.cross(Vec3::Y).length_squared() < 1e-6 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let turn = Transform::IDENTITY.looking_to(forward, up).rotation;
    world.entity_mut(ship).insert((
        Position(at.to_engine()),
        Rotation(turn),
        LinearVelocity::ZERO,
        AngularVelocity::ZERO,
    ));
    let rigs: Vec<Entity> = world
        .query_filtered::<Entity, With<PointRotationOutput>>()
        .iter(world)
        .collect();
    for rig in rigs {
        world.entity_mut(rig).insert((
            PointRotation {
                initial_rotation: turn,
            },
            PointRotationOutput(turn),
        ));
    }
}

/// Jump `ship` `distance` from `target` toward the origin, at rest, so the
/// target's window streams in around it.
pub fn park_beside(world: &mut World, ship: Entity, target: Meters3, distance: Meters) {
    let toward_origin = (-target.get()).normalize_or(Vec3::X);
    jump_to(
        world,
        ship,
        Meters3(target.get() + toward_origin * distance.get()),
    );
}

/// `section`'s position and rotation in `root`'s frame, by its mount chain.
pub fn local_pose(world: &World, section: Entity, root: Entity) -> (Vec3, Quat) {
    let (mut position, mut rotation, mut at) = (Vec3::ZERO, Quat::IDENTITY, section);
    while at != root {
        let transform = world
            .get::<Transform>(at)
            .expect("open world stage: a mounted section has a transform");
        position = transform.translation + transform.rotation * position;
        rotation = transform.rotation * rotation;
        at = world
            .get::<ChildOf>(at)
            .expect("open world stage: a section's chain reaches its root")
            .parent();
    }
    (position, rotation)
}

/// The free, live docking ports mounted on `root`, lowest first.
pub fn free_ports(world: &mut World, root: Entity) -> Vec<Entity> {
    let ports: Vec<Entity> = world
        .query_filtered::<Entity, (
            With<DockingSectionMarker>,
            Without<DockedPort>,
            Without<SectionInactiveMarker>,
        )>()
        .iter(world)
        .collect();
    let mut ports: Vec<Entity> = ports
        .into_iter()
        .filter(|port| {
            let mut at = *port;
            while let Some(parent) = world.get::<ChildOf>(at).map(ChildOf::parent) {
                if parent == root {
                    return true;
                }
                at = parent;
            }
            false
        })
        .collect();
    ports.sort();
    ports
}

/// The free port `station` keeps for the player ([`StationKeptPort`]), if
/// it has one.
pub fn kept_port(world: &mut World, station: Entity) -> Option<Entity> {
    let kept = world.get::<StationKeptPort>(station)?.0.clone();
    free_ports(world, station)
        .into_iter()
        .find(|port| world.get::<EntityId>(*port).is_some_and(|id| id.0 == kept))
}

/// The free port of `target` that faces most squarely away from its root, so
/// a berth sets the ship outside the hull. The lowest port can face into the
/// station, where a berth crushes both hulls.
pub fn outward_port(world: &mut World, target: Entity) -> Option<Entity> {
    free_ports(world, target)
        .into_iter()
        .map(|port| {
            let (at, rotation) = local_pose(world, port, target);
            let facing = (rotation * Vec3::NEG_Z).dot(at.normalize_or_zero());
            (port, facing)
        })
        .max_by(|a, b| a.1.total_cmp(&b.1).then_with(|| b.0.cmp(&a.0)))
        .map(|(port, _)| port)
}

/// Put `ship` on the berth at `target`'s outward port, moving and turning
/// with it, and point the mouse rig where the berth points the hull. Returns
/// whether the hull and its rendered transform already stood on the berth
/// before the call.
///
/// A dock request reads the port faces from the transforms. A request on the
/// frame of a move joins the hulls at the old pose, and the joint then throws
/// both hulls. A staging that moves a hull in reach of a port waits for
/// `true` before it asks to dock.
///
/// # Panics
///
/// On a target or a ship with no free docking port.
pub fn berth(world: &mut World, ship: Entity, target: Entity) -> bool {
    let target_port = outward_port(world, target);
    berth_at(world, ship, target, target_port)
}

/// [`berth_and_dock`] at the free port of `target` whose berth sets `ship`
/// clear of every other body, the port that faces most squarely away from
/// `target`'s root first. A berth is a teleport: at a port beside a docked
/// hull a wide hull lands inside it and the contact breaks both docks. A
/// station's kept port is left out for a ship that is not the player's, as
/// the station refuses it there. Call it each frame until the dock takes.
///
/// # Panics
///
/// On a ship with no free docking port, or when every free port's berth
/// meets another body.
pub fn berth_and_dock_clear(world: &mut World, ship: Entity, target: Entity) {
    let own_port = free_ports(world, ship)
        .into_iter()
        .next()
        .expect("open world stage: the ship has a free docking port");
    let position = world.get::<Position>(target).expect("a target stands").0;
    let rotation = world.get::<Rotation>(target).expect("a target stands").0;
    let (own_at, own_rot) = local_pose(world, own_port, ship);
    let kept = world
        .get::<StationKeptPort>(target)
        .filter(|_| world.get::<PlayerSpaceshipMarker>(ship).is_none())
        .map(|kept| kept.0.clone());
    let mut ports: Vec<(Entity, f32)> = free_ports(world, target)
        .into_iter()
        .filter(|port| {
            kept.is_none() || world.get::<EntityId>(*port).map(|id| &id.0) != kept.as_ref()
        })
        .map(|port| {
            let (at, turn) = local_pose(world, port, target);
            (port, (turn * Vec3::NEG_Z).dot(at.normalize_or_zero()))
        })
        .collect();
    ports.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let shapes: Vec<(Entity, Collider, Vec3, Quat)> = world
        .get::<RigidBodyColliders>(ship)
        .into_iter()
        .flat_map(|colliders| colliders.iter())
        .filter(|collider| world.get::<Sensor>(*collider).is_none())
        .filter_map(|collider| {
            let shape = world.get::<Collider>(collider)?.clone();
            let local = world.get::<ColliderTransform>(collider)?;
            Some((collider, shape, local.translation, local.rotation))
        })
        .collect();
    let excluded: Vec<Entity> = shapes
        .iter()
        .map(|(collider, ..)| *collider)
        .chain(
            world
                .get::<RigidBodyColliders>(target)
                .into_iter()
                .flat_map(|colliders| colliders.iter()),
        )
        .collect();
    let berths: Vec<(Entity, Vec3, Quat)> = ports
        .iter()
        .map(|(port, _)| {
            let (port_at, port_rot) = local_pose(world, *port, target);
            let (at, turn) =
                parked_hull_pose((position, rotation), (port_at, port_rot), (own_at, own_rot));
            (*port, at, turn)
        })
        .collect();
    let mut state = SystemState::<SpatialQuery>::new(world);
    let query = state
        .get(world)
        .expect("open world stage: the spatial query is readable");
    let filter = SpatialQueryFilter::default().with_excluded_entities(excluded);
    let mut refused = Vec::new();
    let mut clear = None;
    for (port, at, turn) in berths {
        let hits: Vec<Entity> = shapes
            .iter()
            .flat_map(|(_, shape, offset, local)| {
                query.shape_intersections(shape, at + turn * *offset, turn * *local, &filter)
            })
            .filter(|hit| world.get::<Sensor>(*hit).is_none())
            .map(|hit| world.get::<ColliderOf>(hit).map_or(hit, |of| of.body))
            .collect();
        if hits.is_empty() {
            clear = Some(port);
            break;
        }
        refused.push((port, hits));
    }
    let Some(port) = clear else {
        panic!("open world stage: every free port's berth meets another body: {refused:?}");
    };
    berth_at(world, ship, target, Some(port));
    world.trigger(DockingConnectionRequest {
        entity: ship,
        target,
    });
}

/// [`berth`] at `target_port` of `target`.
fn berth_at(world: &mut World, ship: Entity, target: Entity, target_port: Option<Entity>) -> bool {
    let (Some(target_port), Some(own_port)) =
        (target_port, free_ports(world, ship).into_iter().next())
    else {
        panic!("open world stage: the target or the ship has no free docking port");
    };
    let position = world.get::<Position>(target).expect("a target stands").0;
    let rotation = world.get::<Rotation>(target).expect("a target stands").0;
    let velocity = world
        .get::<LinearVelocity>(target)
        .map_or(Vec3::ZERO, |v| v.0);
    let spin = world
        .get::<AngularVelocity>(target)
        .map_or(Vec3::ZERO, |w| w.0);
    let (port_at, port_rot) = local_pose(world, target_port, target);
    let (own_at, own_rot) = local_pose(world, own_port, ship);
    let (at, turn) = parked_hull_pose((position, rotation), (port_at, port_rot), (own_at, own_rot));
    let stands = |found_at: Vec3, found_turn: Quat| {
        found_at.distance(at) < BERTH_TOLERANCE && found_turn.angle_between(turn) < BERTH_TOLERANCE
    };
    let settled = world
        .get::<Position>(ship)
        .zip(world.get::<Rotation>(ship))
        .is_some_and(|(found_at, found_turn)| stands(found_at.0, found_turn.0))
        && world.get::<GlobalTransform>(ship).is_some_and(|shown| {
            let (_, shown_turn, shown_at) = shown.to_scale_rotation_translation();
            stands(shown_at, shown_turn)
        });
    world.entity_mut(ship).insert((
        Position(at),
        Rotation(turn),
        LinearVelocity(velocity),
        AngularVelocity(spin),
    ));
    // Left on the spawn heading, the rig turns the hull back through the
    // station the moment it undocks. The rig is the player's: another
    // ship's berth leaves it.
    let rigs: Vec<Entity> = if world.get::<PlayerSpaceshipMarker>(ship).is_some() {
        world
            .query_filtered::<Entity, With<PointRotationOutput>>()
            .iter(world)
            .collect()
    } else {
        Vec::new()
    };
    for rig in rigs {
        world.entity_mut(rig).insert((
            PointRotation {
                initial_rotation: turn,
            },
            PointRotationOutput(turn),
        ));
    }
    settled
}

/// How close to its berth, in engine units and in radians, a hull and its
/// rendered transform stand for [`berth`] to call the hull settled.
const BERTH_TOLERANCE: f32 = 0.05;

/// [`berth`], then ask to dock. Call it each frame until the dock takes.
///
/// # Panics
///
/// On a target or a ship with no free docking port.
pub fn berth_and_dock(world: &mut World, ship: Entity, target: Entity) {
    berth(world, ship, target);
    world.trigger(DockingConnectionRequest {
        entity: ship,
        target,
    });
}

/// Where a station dock stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StationDockPhaseType {
    /// The window around the start is streaming in and the start is docking
    /// the player at its starting station.
    #[default]
    Streaming,
    /// The player was asked to let go of the starting station.
    Undocking,
    /// The player jumped to the origin, the spawn before the docked start;
    /// the origin's window is streaming in.
    Returning,
    /// The player jumped beside the station; its window is streaming in.
    Jumped,
    /// The player is put on the berth each frame until the dock takes.
    Docking,
    /// Docked.
    Docked,
}

/// A dock at the nearest generated station `accept` takes, driven one phase
/// per call by [`advance_station_dock`].
#[derive(Clone, Debug, Default)]
pub struct StationDock {
    /// Where the dock stands.
    pub phase: StationDockPhaseType,
    /// The chosen station.
    pub station: Option<ChosenStation>,
    /// Berth the player at the station's kept port when it is free, as a
    /// new game starts docked at it, so the other ports stay free for an AI
    /// ship. Off, the player takes the outward port.
    pub kept_berth: bool,
}

/// How far from the station the player parks before the berth.
const PARK_DISTANCE: Meters = Meters(2_000.0);

/// Advance `dock` one step: once the start's window is in and the start has
/// docked the player at its starting station, undock, jump to the origin,
/// choose the station once the origin's window is in, park beside it, wait
/// for its window and for the player's own ships there to dock, then berth
/// the player
/// each call until the dock takes. Returns the player and the station once
/// docked.
///
/// # Panics
///
/// When the origin's window holds no station `accept` takes outside the
/// origin's cell: `what` names the station the example needs.
pub fn advance_station_dock(
    world: &mut World,
    dock: &mut StationDock,
    what: &str,
    accept: impl Fn(&StationCandidate<'_>) -> bool,
) -> Option<(Entity, Entity)> {
    match dock.phase {
        StationDockPhaseType::Streaming => {
            let player = the_player(world)?;
            if window_settled(world) && world.get::<DockedShip>(player).is_some() {
                // The start docked the player at its starting station; the
                // example stages a station of its own.
                world.trigger(DockingReleaseRequest { entity: player });
                dock.phase = StationDockPhaseType::Undocking;
            }
            None
        }
        StationDockPhaseType::Undocking => {
            let player = the_player(world)?;
            if world.get::<DockedShip>(player).is_none() {
                // Stations are a civilization apart: the station an example
                // wants never streams in round the start.
                jump_to(world, player, Meters3::ZERO);
                dock.phase = StationDockPhaseType::Returning;
            }
            None
        }
        StationDockPhaseType::Returning => {
            let player = the_player(world)?;
            if window_is(world, SectorCoord::ORIGIN) {
                let chosen = nearest_station(world, accept).unwrap_or_else(|| {
                    panic!("open world stage: the origin's window holds no {what}")
                });
                park_beside(world, player, chosen.position, PARK_DISTANCE);
                dock.station = Some(chosen);
                dock.phase = StationDockPhaseType::Jumped;
            }
            None
        }
        StationDockPhaseType::Jumped => {
            let chosen = dock.station.clone()?;
            // Every ship the player owns at the station takes its port
            // first, so the berth takes a port left free. A hull for sale
            // waits at its spot and an escort for hire coasts; neither docks.
            let stands = body_by_id(world, &chosen.id).is_some_and(|station| {
                world.get::<Position>(station).is_some()
                    && world.get::<PendingParkedHulls>(station).is_none()
                    && world.get::<ParkedHulls>(station).is_none_or(|parked| {
                        parked.iter().all(|hull| {
                            world.get::<ParkedHullType>(hull) != Some(&ParkedHullType::Owned)
                                || world.get::<DockedShip>(hull).is_some()
                        })
                    })
            });
            if window_is(world, chosen.cell) && stands {
                dock.phase = StationDockPhaseType::Docking;
            }
            None
        }
        StationDockPhaseType::Docking => {
            let chosen = dock.station.clone()?;
            let player = the_player(world)?;
            let station = body_by_id(world, &chosen.id)?;
            if world.get::<DockedShip>(player).is_some() {
                dock.phase = StationDockPhaseType::Docked;
                Some((player, station))
            } else {
                match dock.kept_berth.then(|| kept_port(world, station)).flatten() {
                    Some(port) => {
                        berth_at(world, player, station, Some(port));
                        world.trigger(DockingConnectionRequest {
                            entity: player,
                            target: station,
                        });
                    }
                    None => berth_and_dock(world, player, station),
                }
                None
            }
        }
        StationDockPhaseType::Docked => {
            let chosen = dock.station.clone()?;
            Some((the_player(world)?, body_by_id(world, &chosen.id)?))
        }
    }
}

/// Warm the station's civilization to Ally the way a player does: one merit
/// per handed-in job, `MERIT_STEP` merits per step. Nothing when it is Ally.
/// `label` prefixes its messages with the calling example's name.
///
/// # Panics
///
/// On a station with no [`TraderMarket`], or a civilization that never warms
/// to Ally in twice its step: `label` names the caller in the message.
pub fn warm_to_ally(world: &mut World, station: Entity, label: &str) {
    let civ = world
        .get::<TraderMarket>(station)
        .unwrap_or_else(|| panic!("{label}: the chosen station prices goods"))
        .civilization;
    let now = world.resource::<WorldClock>().play_seconds;
    let seeded = seeded_stance(&civ);
    let mut stances = world.resource_mut::<CivilizationStances>();
    let mut merits = 0;
    while stances.effective(&civ, seeded, now) != StanceType::Ally {
        record_merit(&mut stances, civ, now);
        merits += 1;
        assert!(
            merits <= 2 * MERIT_STEP,
            "{label}: '{}' never warmed to Ally",
            civ.name()
        );
    }
    info!(
        "{label}: '{}' warmed to Ally after {merits} merit(s)",
        civ.name()
    );
}

/// Hold the virtual clock's clamp every frame under the software rasterizer:
/// its frames are seconds long, and a scenario load hands `Time<Virtual>`
/// back at its default. Add it only under `NOVA_AUTOPILOT`.
pub fn hold_the_walk_clock(mut time: ResMut<Time<Virtual>>) {
    let clamp = std::time::Duration::from_secs(1);
    if time.max_delta() != clamp {
        time.set_max_delta(clamp);
    }
}

/// Open the hub row `row`: press it to mark it, then Enter. A double click on a
/// software GPU spans two frames that each outlast the double-click window, so
/// a walk takes the keyboard's way to the same open.
pub fn open_hub_row(
    script: nova_debug::harness::AutopilotPlugin<GameStates>,
    label: &str,
    row: &str,
    landed: std::sync::Arc<nova_debug::harness::Predicate>,
    secs: f32,
) -> nova_debug::harness::AutopilotPlugin<GameStates> {
    use nova_debug::prelude::{frames, pointer_released, press_key, release_key};
    script
        .click_named(
            &format!("{label}: mark the row"),
            row,
            pointer_released(),
            secs,
        )
        .step(format!("{label}: press Enter"))
        .on_enter(press_key(KeyCode::Enter))
        .until(landed)
        .deadline(secs)
        .add()
        .step(format!("{label}: let Enter go"))
        .on_enter(release_key(KeyCode::Enter))
        .until(frames(2))
        .add()
}
