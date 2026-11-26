//! The player's fleet: station workers bought or hired at a station, which
//! follow the player ship from sector to sector.
//!
//! [`join_station_worker`] answers a [`WorkerJoinRequest`] once the deal rule
//! moved the credits: the station's worker spawns again where it stood as
//! the player's, under its own id and name, with [`PlayerFleetMarker`] and
//! an [`AIFollow`] order on the player. A bought worker leaves its roster
//! and is an [`OwnedShipMarker`] ship; a hired one keeps its
//! [`StationAssignment`] and carries its [`HireContract`], whose shifts
//! `nova_world_base` runs.
//!
//! A fleet escort belongs to no sector. The streaming layer never adopts or
//! freezes it, and the world save keeps it in the player's record as a
//! [`FleetEscort`] ([`freeze_fleet`]); a Load thaws it beside the player
//! ([`thaw_fleet_escort`]). [`release_neutralized_escort`] takes a
//! neutralized escort out of the fleet for good: the wreck is then a sector's
//! body like any other.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use crate::{
    actions::{base_scenario_object, BaseScenarioObjectConfig},
    loader::prelude::ScenarioScopedMarker,
    objects::spaceship::prelude::{
        freeze_ship, thaw_ship, AIControllerConfig, FrozenShip, SpaceshipController,
    },
};

/// The fleet record and its freeze and thaw, and the fleet plugin.
pub mod prelude {
    pub use super::{freeze_fleet, thaw_fleet_escort, FleetEscort, FleetPlugin, ESCORT_LEASH};
}

/// How far (3 km) an escort chases a hostile from its leader before it breaks
/// off and returns to its slot.
pub const ESCORT_LEASH: Meters = Meters(3_000.0);

/// One fleet escort as the world save keeps it.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FleetEscort {
    /// The escort's scenario id.
    pub id: EntityId,
    /// The name it shows.
    pub name: String,
    /// Its pose, in engine units, from its physics pose.
    pub transform: Transform,
    /// Its linear and angular velocity, in engine units.
    pub motion: (Vec3, Vec3),
    /// The fleet slot it holds, one of [`FLEET_SIDES`].
    pub side: Vec3,
    /// The ship itself.
    pub ship: FrozenShip,
    /// The hire of a hired escort, or `None` for a bought one: the player's
    /// own ship.
    pub contract: Option<HireContract>,
}

/// Registers the join and the release.
pub struct FleetPlugin;

impl Plugin for FleetPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<PlayerFleetMarker>();
        app.add_observer(join_station_worker);
        app.add_observer(release_neutralized_escort);
    }
}

/// Freeze every fleet escort, in id order.
///
/// # Errors
///
/// The escort's label and its [`UnsettledBody`] while one cannot freeze yet,
/// see [`freeze_ship`].
///
/// # Panics
///
/// On an escort with no id, no name or no follow order: the hire and the
/// thaw give it all three, and a neutralized escort has left the fleet.
pub fn freeze_fleet(world: &mut World) -> Result<Vec<FleetEscort>, (String, UnsettledBody)> {
    let escorts: Vec<Entity> = world
        .query_filtered::<Entity, With<PlayerFleetMarker>>()
        .iter(world)
        .collect();
    let mut fleet = Vec::with_capacity(escorts.len());
    for escort in escorts {
        let body = world.entity(escort);
        let id = body
            .get::<EntityId>()
            .cloned()
            .unwrap_or_else(|| panic!("freeze_fleet: escort {escort} has no scenario id"));
        let name = body
            .get::<Name>()
            .unwrap_or_else(|| panic!("freeze_fleet: escort '{}' has no name", id.0))
            .to_string();
        let side = body
            .get::<AIFollow>()
            .unwrap_or_else(|| panic!("freeze_fleet: escort '{}' has no follow order", id.0))
            .side;
        let mut transform = *body
            .get::<Transform>()
            .unwrap_or_else(|| panic!("freeze_fleet: escort '{}' has no transform", id.0));
        // The physics pose, not the interpolated transform that trails it.
        if let Some((position, rotation)) = body.get::<Position>().zip(body.get::<Rotation>()) {
            transform.translation = position.0;
            transform.rotation = rotation.0;
        }
        let motion = (
            body.get::<LinearVelocity>()
                .map_or(Vec3::ZERO, |linear| linear.0),
            body.get::<AngularVelocity>()
                .map_or(Vec3::ZERO, |angular| angular.0),
        );
        let contract = body.get::<HireContract>().copied();
        let ship =
            freeze_ship(world, escort).map_err(|reason| (format!("escort '{}'", id.0), reason))?;
        fleet.push(FleetEscort {
            id,
            name,
            transform,
            motion,
            side,
            ship,
            contract,
        });
    }
    fleet.sort_by(|a, b| a.id.0.cmp(&b.id.0));
    Ok(fleet)
}

/// Spawn the saved escort `escort` where and as it was saved, in the fleet of
/// `leader`, following it on its side.
pub fn thaw_fleet_escort(commands: &mut Commands, escort: FleetEscort, leader: Entity) {
    let FleetEscort {
        id,
        name,
        transform,
        motion: (linear, angular),
        side,
        ship,
        contract,
    } = escort;
    let mut entity = commands.spawn((
        ScenarioScopedMarker,
        Name::new(name),
        transform,
        GlobalTransform::from(transform),
        Visibility::Visible,
    ));
    if let Ok(generated) = id.0.parse::<GeneratedBodyId>() {
        entity.insert(generated);
    }
    entity.insert(id);
    // The pose before the thaw, as the player's: the body's `Rotation` reads
    // the root `Transform` when the ship is added. The motion after: the
    // spawn bundle seeds zero velocity.
    thaw_ship(&mut entity, ship);
    entity.insert((
        LinearVelocity(linear),
        AngularVelocity(angular),
        PlayerFleetMarker,
        AIFollow { leader, side },
    ));
    join_terms(&mut entity, contract);
}

/// A hired escort carries its `contract`; a bought one, with none, is the
/// player's own ship.
fn join_terms(entity: &mut EntityCommands, contract: Option<HireContract>) {
    match contract {
        Some(contract) => entity.insert(contract),
        None => entity.insert(OwnedShipMarker),
    };
}

/// Take a station's worker into the player's fleet, as a Management pane buy
/// or hire asks once the deal rule moved the credits. The join needs the
/// whole world, so it runs as a queued command ([`make_joined_escort`]).
fn join_station_worker(join: On<WorkerJoinRequest>, mut commands: Commands) {
    let join = join.event().clone();
    commands.queue(move |world: &mut World| make_joined_escort(world, join));
}

/// The join a [`WorkerJoinRequest`] asks for.
///
/// The worker freezes and despawns, and its record spawns again where it
/// stood, at its velocity, under its own id and name: Player-sided, every
/// capability on, an AI with an [`ESCORT_LEASH`] leash, its hold and damage
/// as they were. A bought worker leaves its station's roster
/// ([`FrozenShip::bought`]); a hired one keeps its run and market
/// ([`FrozenShip::hired`]) and carries the contract. A dock it held is let
/// go with the despawned port.
///
/// # Panics
///
/// On a worker that is not assigned to the station, carries no generated id,
/// or is mid-process: the Management pane raises the request for a worker it
/// lists on offer that frame.
fn make_joined_escort(world: &mut World, join: WorkerJoinRequest) {
    let WorkerJoinRequest {
        entity: leader,
        station,
        worker: hull,
        side,
        contract,
    } = join;
    let station_id = world.get::<GeneratedBodyId>(station).cloned();
    assert!(
        station_id.is_some()
            && world
                .get::<StationAssignment>(hull)
                .map(|assignment| &assignment.station)
                == station_id.as_ref(),
        "join_station_worker: {hull:?} is no worker of station {station:?}"
    );
    let escort = world
        .get::<GeneratedBodyId>(hull)
        .cloned()
        .unwrap_or_else(|| panic!("join_station_worker: worker {hull:?} has no generated id"));
    let body = world.entity(hull);
    let name = body
        .get::<Name>()
        .map_or_else(String::new, ToString::to_string);
    let position = body.get::<Position>().map_or_else(
        || {
            body.get::<Transform>()
                .map_or(Vec3::ZERO, |t| t.translation)
        },
        |p| p.0,
    );
    let rotation = body.get::<Rotation>().map_or_else(
        || {
            body.get::<Transform>()
                .map_or(Quat::IDENTITY, |t| t.rotation)
        },
        |r| r.0,
    );
    let velocity = body.get::<LinearVelocity>().copied().unwrap_or_default();
    let spin = body.get::<AngularVelocity>().copied().unwrap_or_default();
    let ship = freeze_ship(world, hull)
        .unwrap_or_else(|reason| panic!("join_station_worker: '{name}' cannot freeze: {reason}"));
    world.entity_mut(hull).despawn();
    let deal = if contract.is_some() {
        "hired"
    } else {
        "bought"
    };
    info!("join_station_worker: '{escort}' ({name}) joins the fleet of {leader:?}, {deal}");
    let mut commands = world.commands();
    let mut entity = commands.spawn((
        base_scenario_object(&BaseScenarioObjectConfig {
            id: escort.to_string(),
            name,
            // Engine boundary: a scenario pose counts meters.
            position: Meters3::from_engine(position),
            rotation,
        }),
        escort,
    ));
    // The pose before the thaw: the body's `Rotation` reads the root
    // `Transform` when the ship is added. The motion after: the spawn bundle
    // seeds zero velocity.
    let controller = SpaceshipController::AI(AIControllerConfig {
        leash: Some(ESCORT_LEASH),
        ..AIControllerConfig::default()
    });
    let ship = match contract {
        Some(_) => ship.hired(controller),
        None => ship.bought(controller),
    };
    thaw_ship(&mut entity, ship);
    entity.insert((velocity, spin, PlayerFleetMarker, AIFollow { leader, side }));
    join_terms(&mut entity, contract);
    world.flush();
}

/// Take a neutralized escort out of the fleet for good: it stops following,
/// it is no longer the player's ([`OwnedShipMarker`]) or hired
/// ([`HireContract`]), and without [`PlayerFleetMarker`] the streaming layer
/// gives the wreck to the cell it drifts in, and the save keeps it there.
fn release_neutralized_escort(
    neutralized: On<Add<NeutralizedMarker>>,
    mut commands: Commands,
    q_escort: Query<&EntityId, With<PlayerFleetMarker>>,
) {
    let Ok(id) = q_escort.get(neutralized.entity) else {
        return;
    };
    info!(
        "release_neutralized_escort: '{}' is lost from the fleet",
        id.0
    );
    commands
        .entity(neutralized.entity)
        .try_remove::<(PlayerFleetMarker, OwnedShipMarker, HireContract, AIFollow)>();
}
