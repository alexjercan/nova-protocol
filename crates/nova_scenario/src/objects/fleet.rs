//! The player's fleet: station workers hired at a station, and ships the
//! player owns, which follow the player ship from sector to sector.
//!
//! [`join_station_ship`] answers a [`FleetJoinRequest`] once the hire rule
//! moved the credits: the station's worker spawns again where it stood as
//! the player's escort, under its name, with [`PlayerFleetMarker`] and an
//! [`AIFollow`] order on the player. It keeps its [`StationAssignment`] and
//! its [`HullIdentity`], and carries its [`HireContract`], whose shifts
//! `nova_world_base` runs. The fleet record keeps the identity, so a Load
//! thaws the escort as the hull it was. An
//! escort the player owns ([`OwnedShipMarker`]) is a hull it left by a
//! Switch or a worker of a station it bought. The player keeps control of
//! the hull it controls: it takes another one only by a Switch
//! (`crate::objects::switch`).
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
    /// The hire of a hired escort, or `None` for one the player owns.
    pub contract: Option<HireContract>,
    /// The [`HullIdentity`] it carried, or `None` for a hull the player
    /// renamed or bought, which reads its own name.
    pub identity: Option<HullIdentity>,
}

/// Registers the join and the release.
pub struct FleetPlugin;

impl Plugin for FleetPlugin {
    fn build(&self, app: &mut App) {
        app.register_type::<PlayerFleetMarker>();
        app.add_observer(join_station_ship);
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
        let identity = body.get::<HullIdentity>().copied();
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
            identity,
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
        identity,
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
    if let Some(identity) = identity {
        entity.insert(identity);
    }
}

/// A hired escort carries its `contract`; one with none is the player's
/// own ship.
fn join_terms(entity: &mut EntityCommands, contract: Option<HireContract>) {
    match contract {
        Some(contract) => entity.insert(contract),
        None => entity.insert(OwnedShipMarker),
    };
}

/// Take a station's worker into the player's fleet, as a Ships pane hire
/// asks once the hire rule moved the credits. The
/// join needs the whole world, so it runs as a queued command
/// ([`make_joined_escort`]).
fn join_station_ship(join: On<FleetJoinRequest>, mut commands: Commands) {
    let join = join.event().clone();
    commands.queue(move |world: &mut World| make_joined_escort(world, join));
}

/// The join a [`FleetJoinRequest`] asks for.
///
/// The ship freezes and despawns, and its record spawns again where it
/// stood, at its velocity, under its name: Player-sided, every capability
/// on, an AI with an [`ESCORT_LEASH`] leash, its hold and damage as they
/// were. The worker keeps its own id, its run and market
/// ([`FrozenShip::hired`]) and its [`HullIdentity`], and carries the
/// contract. A dock it held is let go with the despawned port.
///
/// # Panics
///
/// On a ship that is no worker of the station with a generated id, and on a
/// ship mid-process: the Ships pane raises the request for a ship it lists
/// on offer that frame.
fn make_joined_escort(world: &mut World, join: FleetJoinRequest) {
    let FleetJoinRequest {
        entity: leader,
        station,
        ship: hull,
        side,
        contract,
    } = join;
    let station_id = world
        .get::<GeneratedBodyId>(station)
        .cloned()
        .unwrap_or_else(|| panic!("join_station_ship: station {station:?} has no generated id"));
    assert!(
        world
            .get::<StationAssignment>(hull)
            .is_some_and(|assignment| assignment.station == station_id),
        "join_station_ship: {hull:?} is no worker of station {station:?}"
    );
    let escort = world
        .get::<GeneratedBodyId>(hull)
        .cloned()
        .unwrap_or_else(|| panic!("join_station_ship: worker {hull:?} has no generated id"));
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
    // The frozen record keeps no identity; the hire keeps the hull it was.
    let identity = body.get::<HullIdentity>().copied();
    let ship = freeze_ship(world, hull)
        .unwrap_or_else(|reason| panic!("join_station_ship: '{name}' cannot freeze: {reason}"));
    world.entity_mut(hull).despawn();
    info!("join_station_ship: '{escort}' ({name}) joins the fleet of {leader:?}, hired");
    let pose = Transform::from_translation(position).with_rotation(rotation);
    let joined = spawn_fleet_escort(
        world,
        (escort, name),
        pose,
        ship,
        AIFollow { leader, side },
        Some(contract),
    );
    let mut joined = world.entity_mut(joined);
    joined.insert((velocity, spin));
    if let Some(identity) = identity {
        joined.insert(identity);
    }
}

/// Spawn the ship record `ship` as an escort of the player's fleet under
/// `escort` and its name, at `pose`, following as `follow` says:
/// Player-sided, every capability on, an AI with an [`ESCORT_LEASH`]
/// leash. With no `contract` it is the player's own
/// ([`FrozenShip::owned`], [`OwnedShipMarker`]); under `contract` it is
/// hired ([`FrozenShip::hired`]). The caller sets its motion: the spawn
/// bundle seeds zero velocity.
pub(crate) fn spawn_fleet_escort(
    world: &mut World,
    (escort, name): (GeneratedBodyId, String),
    pose: Transform,
    ship: FrozenShip,
    follow: AIFollow,
    contract: Option<HireContract>,
) -> Entity {
    let mut commands = world.commands();
    let mut entity = commands.spawn((
        base_scenario_object(&BaseScenarioObjectConfig {
            id: escort.to_string(),
            name,
            // Engine boundary: a scenario pose counts meters.
            position: Meters3::from_engine(pose.translation),
            rotation: pose.rotation,
        }),
        escort,
    ));
    // The pose before the thaw: the body's `Rotation` reads the root
    // `Transform` when the ship is added.
    let controller = SpaceshipController::AI(AIControllerConfig {
        leash: Some(ESCORT_LEASH),
        ..AIControllerConfig::default()
    });
    let ship = match contract {
        Some(_) => ship.hired(controller),
        None => ship.owned(controller),
    };
    thaw_ship(&mut entity, ship);
    entity.insert((PlayerFleetMarker, follow));
    join_terms(&mut entity, contract);
    let id = entity.id();
    world.flush();
    id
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
