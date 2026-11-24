//! station_ports_sandbox: a busy first-ring station keeps its last free
//! docking port for the player, and the way into it clear.
//!
//! New Game on a pinned seed starts the player docked at the session's
//! starting station, a first-ring station with `4 + floor(6a)` = 4 ports.
//! The station parks one hull for sale per port but the
//! [`STATION_FREE_PORTS`] kept free, and the start berths the player at one
//! of the free ones. The sandbox then:
//!
//! 1. undocks the player and holds it at rest well off the station, on the
//!    side no port faces, so it blocks no approach;
//! 2. sends the nearest AI ships in, one at a time: each is put at rest off
//!    a free port and given the Dock order a station visit gives, so the AI
//!    helm flies the corridor and docks, while its berth leaves the player a
//!    free port it can reach;
//! 3. stops at the first AI ship the station keeps out: with one port free
//!    it refuses it ([`DockRefusalType::StationOccupied`]); with more free,
//!    a berth at any of them would stand in the corridor of the last free
//!    port the player can reach ([`DockCorridors::keeps_off_every_pair`]).
//!    That ship waits on its Dock order, moved off the station, and the
//!    station admits the player.
//!
//! On seed 13 the station's two free ports stand so close that a visitor
//! docked at either would block the other for the player's hull, so no
//! visitor docks and the first one waits.
//!
//! Then the run is the player's: lock the station and `DOCK`, a free port
//! takes you. The overlay marks each port by its holder (free, you, sale,
//! visitor, other traffic), labels the waiting visitor, and the panel reads
//! the station's admission answer to the waiting visitor and to the player.
//!
//! With `NOVA_AUTOPILOT=1` a smoke walk checks the staging (a free port,
//! every visitor docked, the waiting visitor kept out and the player
//! admitted), shoots `station-ports-sandbox-visitors.png`, gives the player
//! a Dock order off a free port, checks the player docked and the waiting
//! visitor still out, and shoots `station-ports-sandbox.png`, with
//! `NOVA_CAPTURE=1`. Unset, no walk and no deadline run.

#[path = "shared/open_world_stage.rs"]
mod open_world_stage;

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position, Rotation};
use bevy::{ecs::system::SystemState, prelude::*};
use clap::Parser;
use diagnostics::{palette, DiagnosticsGizmos, DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};
use open_world_stage::{free_ports, jump_facing, the_player, window_settled, OpenWorldStartPlugin};

#[derive(Parser)]
#[command(name = "station_ports_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Start at a busy first-ring station: AI visitors dock at its free ports where they \
             block no way in, the next one waits, and the last free port stays yours",
    long_about = None
)]
struct Cli;

/// The world seed: `system_station_visits`'s, whose start window holds AI
/// traffic near the starting station.
const SANDBOX_SEED: u32 = 13;
/// The start role the player flies.
const SANDBOX_ROLE: &str = "scavenger";
/// The ports of a first-ring station: `4 + floor(6a)` with `a < 1/6`.
const RING_ONE_PORTS: usize = 4;
/// How far past the station's hull radius the player waits, engine units:
/// clear of every corridor a visitor flies, inside the station's window.
const WAIT_OFF: f32 = 50.0;
/// How far off a port's face a ship is put before its Dock order, engine
/// units.
const APPROACH_OFF: f32 = 15.0;
/// How far past the station's hull radius the refused visitor is put, on
/// the player's side, engine units: clear of every docked hull and corridor.
const REFUSED_OFF: f32 = 30.0;
/// The radius of a port's marker, engine units.
const PORT_MARK: f32 = 0.6;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    open_world_stage::isolate_the_profile(env!("CARGO_CRATE_NAME"));

    let mut app = nova_protocol::prelude::editor_app(true, None);
    app.add_plugins(OpenWorldStartPlugin {
        seed: SANDBOX_SEED,
        role: SANDBOX_ROLE.into(),
    });
    app.init_resource::<Sandbox>();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "A busy station: AI visitors hold its ports, and the last free one stays yours.",
    ));
    app.add_systems(
        Update,
        drive_the_sandbox.run_if(in_state(GameStates::Playing)),
    );
    app.add_systems(
        PostUpdate,
        draw_the_ports
            .in_set(DiagnosticsSystems)
            .after(TransformSystems::Propagate)
            .run_if(in_state(GameStates::Playing)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Update, open_world_stage::hold_the_walk_clock);
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.add_plugins(smoke::script());

    app.run()
}

/// Where the sandbox's setup stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SandboxPhaseType {
    /// Streaming in; the start docks the player at its starting station.
    #[default]
    Streaming,
    /// The player was asked to let go of the station.
    Undocking,
    /// AI visitors fly in and dock, one at a time, until the station keeps
    /// one out.
    Visiting,
    /// A visitor the station keeps out waits. The run is the player's.
    Ready,
}

/// The sandbox's setup.
#[derive(Resource, Default, Debug)]
struct Sandbox {
    phase: SandboxPhaseType,
    /// The starting station.
    station: Option<Entity>,
    /// The visitor flying in.
    pending: Option<Entity>,
    /// The visitors docked at the station.
    visitors: Vec<Entity>,
    /// AI ships whose Dock order failed.
    failed: Vec<Entity>,
    /// The visitor the station keeps out: refused its last free port, or
    /// kept off every free port that would block the player's way in.
    refused: Option<Entity>,
    /// The walk asked the sandbox to dock the player.
    dock_player: bool,
    /// The player holds its Dock order.
    player_ordered: bool,
}

/// Every live docking port mounted on `root`, held or free.
fn station_ports(world: &mut World, root: Entity) -> Vec<Entity> {
    let ports: Vec<Entity> = world
        .query_filtered::<Entity, (With<DockingSectionMarker>, Without<SectionInactiveMarker>)>()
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

/// The position of `root` in avian's frame.
fn position(world: &World, root: Entity) -> Vec3 {
    world
        .get::<Position>(root)
        .expect("station ports sandbox: a hull stands")
        .0
}

/// A port's face in the world and the axis it faces out along.
fn port_face(world: &World, port: Entity) -> (Vec3, Vec3) {
    let at = world
        .get::<GlobalTransform>(port)
        .expect("station ports sandbox: a port stands");
    (at.translation(), at.rotation() * Vec3::NEG_Z)
}

/// The station `ship` is docked to, and the station's port in the
/// connection.
fn docked_port(world: &World, ship: Entity) -> Option<(Entity, Entity)> {
    let connection = world.get::<DockedShip>(ship)?.connection;
    let connection = world.get::<DockingConnection>(connection)?;
    Some(if connection.first_ship == ship {
        (connection.second_ship, connection.second_section)
    } else {
        (connection.first_ship, connection.first_section)
    })
}

/// Whether `ship` is docked at `station`.
fn docked_at(world: &World, ship: Entity, station: Entity) -> bool {
    docked_port(world, ship).is_some_and(|(holder, _)| holder == station)
}

/// The AI ships that could visit `station`, nearest first: alive, undocked,
/// under no order and on no visit, not parked or offered at a station, on
/// no Enemy side, not turned away by the station, with a free docking port.
fn visitor_candidates(world: &mut World, station: Entity, skip: &[Entity]) -> Vec<Entity> {
    let station_at = position(world, station);
    let ships: Vec<(Entity, Vec3, Option<Allegiance>, GeneratedBodyId)> = world
        .query_filtered::<(Entity, &Position, Option<&Allegiance>, &GeneratedBodyId), (
            With<AISpaceshipMarker>,
            With<SpaceshipRootMarker>,
            Without<ParkedHull>,
            Without<ParkedHullType>,
            Without<StationMarker>,
            Without<DerelictShipMarker>,
            Without<NeutralizedMarker>,
            Without<DockedShip>,
            Without<ShipHelmOrder>,
        )>()
        .iter(world)
        .map(|(ship, position, side, id)| (ship, position.0, side.copied(), id.clone()))
        .collect();
    let visits = world.resource::<StationVisits>().clone();
    let mut admission = SystemState::<DockAdmission>::new(world);
    let admission = admission
        .get(world)
        .expect("station ports sandbox: the admission queries stand");
    let mut ships: Vec<(Entity, f32)> = ships
        .into_iter()
        .filter(|(ship, _, side, id)| {
            !skip.contains(ship)
                && visits.pending(id).is_none()
                && *side != Some(Allegiance::Enemy)
                && !admission.turns_away(*ship, station)
        })
        .map(|(ship, at, ..)| (ship, at.distance(station_at)))
        .collect();
    ships.retain(|(ship, _)| !free_ports(world, *ship).is_empty());
    ships.sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    ships.into_iter().map(|(ship, _)| ship).collect()
}

/// Put `ship` at rest beside `station` at `at`, bow on the station.
fn put_off_station(world: &mut World, ship: Entity, station: Entity, at: Vec3) {
    let toward = (position(world, station) - at).normalize_or(Vec3::NEG_Z);
    let up = if toward.cross(Vec3::Y).length_squared() < 1e-6 {
        Vec3::Z
    } else {
        Vec3::Y
    };
    let velocity = world
        .get::<LinearVelocity>(station)
        .map_or(Vec3::ZERO, |v| v.0);
    world.entity_mut(ship).insert((
        Position(at),
        Rotation(Transform::IDENTITY.looking_to(toward, up).rotation),
        LinearVelocity(velocity),
        AngularVelocity::ZERO,
    ));
}

/// Give `ship` the Dock order a station visit gives: the helm flies the
/// corridor and asks for the capture as the player's `DOCK` does, and waits
/// while the station refuses.
fn order_to_dock(world: &mut World, ship: Entity, station: Entity, key: String) {
    let mut entity = world.entity_mut(ship);
    if !entity.contains::<ShipOrderReports>() {
        entity.insert(ShipOrderReports::default());
    }
    entity.insert((
        ShipHelmOrder::new(key, ShipOrderDirective::Dock { station }),
        ShipOrderHelmAuthority,
    ));
}

/// The axis off `station` that faces away from its ports most: of the
/// station's six axes, the one whose largest agreement with a port's facing
/// is least.
fn portless_side(world: &mut World, station: Entity) -> Vec3 {
    let turn = world
        .get::<Rotation>(station)
        .expect("station ports sandbox: the station stands")
        .0;
    let facings: Vec<Vec3> = station_ports(world, station)
        .into_iter()
        .map(|port| port_face(world, port).1)
        .collect();
    [
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ]
    .into_iter()
    .map(|axis| turn * axis)
    .min_by(|a, b| {
        let worst = |axis: &Vec3| {
            facings
                .iter()
                .map(|facing| facing.dot(*axis))
                .fold(f32::MIN, f32::max)
        };
        worst(a).total_cmp(&worst(b))
    })
    .expect("six axes")
}

/// A station's hull radius, engine units.
fn reach(world: &World, station: Entity) -> f32 {
    world.get::<HullRadius>(station).map_or(0.0, |r| r.0)
}

/// Advance the setup one phase at a time, and dock the player once the walk
/// asks.
fn drive_the_sandbox(world: &mut World) {
    let phase = world.resource::<Sandbox>().phase;
    match phase {
        SandboxPhaseType::Streaming => {
            let Some(player) = the_player(world) else {
                return;
            };
            if !window_settled(world) {
                return;
            }
            let Some(start) = world
                .get_resource::<OpenWorldSession>()
                .map(|session| session.start.id.clone())
            else {
                return;
            };
            let Some(station) = open_world_stage::body_by_id(world, &start) else {
                return;
            };
            let Some((holder, _)) = docked_port(world, player) else {
                return;
            };
            assert_eq!(
                holder, station,
                "station ports sandbox: the start docks the player at its starting station"
            );
            let mut sandbox = world.resource_mut::<Sandbox>();
            sandbox.station = Some(station);
            sandbox.phase = SandboxPhaseType::Undocking;
            world.trigger(DockingReleaseRequest { entity: player });
            info!("station ports sandbox: docked at the starting station '{start}'; undocking");
        }
        SandboxPhaseType::Undocking => {
            let (Some(player), Some(station)) =
                (the_player(world), world.resource::<Sandbox>().station)
            else {
                return;
            };
            if world.get::<DockedShip>(player).is_some() {
                return;
            }
            let side = portless_side(world, station);
            let wait = position(world, station) + side * (reach(world, station) + WAIT_OFF);
            jump_facing(world, player, Meters3::from_engine(wait), -side);
            let ports = station_ports(world, station).len();
            let free = free_ports(world, station).len();
            world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Visiting;
            info!(
                "station ports sandbox: the player waits off the station; {free} of {ports} ports \
                 free; visitors fly in"
            );
        }
        SandboxPhaseType::Visiting => visit(world),
        SandboxPhaseType::Ready => {
            let sandbox = world.resource::<Sandbox>();
            let (Some(station), true, false) =
                (sandbox.station, sandbox.dock_player, sandbox.player_ordered)
            else {
                return;
            };
            let Some(player) = the_player(world) else {
                return;
            };
            let Some(port) = free_ports(world, station).first().copied() else {
                panic!("station ports sandbox: no port is free for the player");
            };
            let (face, out) = port_face(world, port);
            jump_facing(
                world,
                player,
                Meters3::from_engine(face + out * APPROACH_OFF),
                -out,
            );
            order_to_dock(
                world,
                player,
                station,
                "station ports sandbox: the player docks".to_string(),
            );
            world.resource_mut::<Sandbox>().player_ordered = true;
            info!("station ports sandbox: the player is ordered to dock at a free port");
        }
    }
}

/// How many collider pairs of `ship`, where it stands, overlap the hulls
/// parked at `station`, both in the station's frame.
fn parked_overlaps(world: &World, station: Entity, ship: Entity) -> usize {
    let (Some(design), Some(&ShipSkin(skin))) = (
        world.get::<ShipDesignSections>(ship),
        world.get::<ShipSkin>(ship),
    ) else {
        return 0;
    };
    let (Some(station_at), Some(station_turn), Some(at), Some(turn)) = (
        world.get::<Position>(station),
        world.get::<Rotation>(station),
        world.get::<Position>(ship),
        world.get::<Rotation>(ship),
    ) else {
        return 0;
    };
    let into_station = station_turn.0.inverse();
    let own = design_envelope(
        &design.0,
        skin,
        (into_station * (at.0 - station_at.0), into_station * turn.0),
    );
    let parked = parked_envelopes(world, station);
    own.iter()
        .map(|a| {
            parked
                .iter()
                .filter(|b| section_colliders_overlap(*a, **b))
                .count()
        })
        .sum()
}

/// Whether `station` keeps `ship` off every free port: docked at any, it
/// would block the last free port the player can reach.
fn kept_off_every_port(world: &mut World, ship: Entity, station: Entity) -> bool {
    let mut corridors = SystemState::<DockCorridors>::new(world);
    corridors
        .get(world)
        .expect("station ports sandbox: the corridor queries stand")
        .keeps_off_every_pair(ship, station)
}

/// Put the visitor the station keeps out on the side no port faces, clear
/// of the docked hulls, where nothing it does blocks a corridor, and hand the
/// run to the player.
fn keep_out(world: &mut World, ship: Entity, station: Entity) {
    let side = portless_side(world, station);
    let at = position(world, station) + side * (reach(world, station) + REFUSED_OFF);
    put_off_station(world, ship, station, at);
    let mut sandbox = world.resource_mut::<Sandbox>();
    sandbox.refused = Some(ship);
    sandbox.pending = None;
    sandbox.phase = SandboxPhaseType::Ready;
    info!(
        "station ports sandbox: {} visitor(s) docked, {ship:?} waits on its Dock order; a free \
         port is yours",
        sandbox.visitors.len()
    );
}

/// One step of the visits: watch the visitor flying in, or send the next
/// one in, or, with one port free, send in the visitor the station refuses.
/// A visitor the station keeps off every free port waits instead of docking.
fn visit(world: &mut World) {
    let Some(station) = world.resource::<Sandbox>().station else {
        return;
    };
    if let Some(ship) = world.resource::<Sandbox>().pending {
        if kept_off_every_port(world, ship, station) {
            info!(
                "station ports sandbox: visitor {ship:?} is kept off every free port: docked at \
                 any, it would block the last free port you can reach"
            );
            keep_out(world, ship, station);
        } else if docked_at(world, ship, station) {
            let mut sandbox = world.resource_mut::<Sandbox>();
            sandbox.visitors.push(ship);
            sandbox.pending = None;
            let overlaps = parked_overlaps(world, station, ship);
            info!(
                "station ports sandbox: visitor {ship:?} docked; its envelope overlaps {overlaps} \
                 collider pair(s) of the hulls parked at the station"
            );
        } else if world.get::<ShipHelmOrder>(ship).is_none() {
            let mut sandbox = world.resource_mut::<Sandbox>();
            sandbox.failed.push(ship);
            sandbox.pending = None;
            warn!("station ports sandbox: visitor {ship:?} lost its Dock order; sending another");
        }
        return;
    }
    let skip: Vec<Entity> = {
        let sandbox = world.resource::<Sandbox>();
        sandbox
            .visitors
            .iter()
            .chain(&sandbox.failed)
            .copied()
            .collect()
    };
    let Some(ship) = visitor_candidates(world, station, &skip).first().copied() else {
        panic!("station ports sandbox: no AI ship is left to send in; pick another seed");
    };
    let free = free_ports(world, station);
    if free.len() <= 1 {
        order_to_dock(
            world,
            ship,
            station,
            "station ports sandbox: the refused visitor".to_string(),
        );
        keep_out(world, ship, station);
        return;
    }
    let (face, out) = port_face(world, free[0]);
    put_off_station(world, ship, station, face + out * APPROACH_OFF);
    let key = format!(
        "station ports sandbox: visitor {}",
        world.resource::<Sandbox>().visitors.len()
    );
    order_to_dock(world, ship, station, key);
    world.resource_mut::<Sandbox>().pending = Some(ship);
    info!("station ports sandbox: visitor {ship:?} flies in on a Dock order");
}

/// What holds a port.
enum PortHolderType {
    Free,
    Player,
    Sale,
    Visitor,
    Other,
}

/// Every port of the starting station by what holds it, a line from each
/// held port to its hull, the waiting visitor's label, and the panel rows
/// that count them and read the station's admission answers.
#[expect(
    clippy::too_many_arguments,
    reason = "one overlay reading the station, its ports, its connections, its hulls and its \
              admission"
)]
fn draw_the_ports(
    mut gizmos: Gizmos<DiagnosticsGizmos>,
    mut panel: ResMut<DiagnosticsPanel>,
    sandbox: Res<Sandbox>,
    admission: DockAdmission,
    corridors: DockCorridors,
    q_children: Query<&Children>,
    q_ports: Query<(&GlobalTransform, Option<&DockedPort>), With<DockingSectionMarker>>,
    q_connections: Query<&DockingConnection>,
    q_ships: Query<(
        Entity,
        &GlobalTransform,
        Option<&ParkedHullType>,
        Has<PlayerSpaceshipMarker>,
        Has<DockedShip>,
    )>,
) {
    if sandbox.phase != SandboxPhaseType::Ready {
        panel.line(format!("setup: {:?}", sandbox.phase));
    }
    let Some(station) = sandbox.station else {
        return;
    };
    let ports: Vec<Entity> = q_children
        .iter_descendants(station)
        .filter(|entity| q_ports.contains(*entity))
        .collect();
    let mut free = 0;
    for port in &ports {
        let Ok((at, docked)) = q_ports.get(*port) else {
            continue;
        };
        let at = at.translation();
        let holder = docked
            .and_then(|docked| q_connections.get(docked.0).ok())
            .map(|connection| {
                if connection.first_ship == station {
                    connection.second_ship
                } else {
                    connection.first_ship
                }
            });
        let state = match holder.and_then(|ship| q_ships.get(ship).ok()) {
            None if holder.is_none() => PortHolderType::Free,
            None => PortHolderType::Other,
            Some((ship, ship_at, terms, player, _)) => {
                gizmos.line(at, ship_at.translation(), palette::MUTED);
                match (player, terms) {
                    (true, _) => PortHolderType::Player,
                    (false, Some(ParkedHullType::Sale | ParkedHullType::Owned)) => {
                        PortHolderType::Sale
                    }
                    _ if sandbox.visitors.contains(&ship) => PortHolderType::Visitor,
                    _ => PortHolderType::Other,
                }
            }
        };
        let (color, label) = match state {
            PortHolderType::Free => {
                free += 1;
                (palette::OK, "free")
            }
            PortHolderType::Player => (palette::VELOCITY, "you"),
            PortHolderType::Sale => (palette::TARGET, "sale"),
            PortHolderType::Visitor => (palette::ZONE, "visitor"),
            PortHolderType::Other => (palette::ALERT, "other"),
        };
        diagnostics::sphere(&mut gizmos, at, PORT_MARK, color);
        panel.label_tinted(at, label, color);
    }
    panel.line(format!(
        "ports {}, free {free}, visitors {}",
        ports.len(),
        sandbox.visitors.len()
    ));
    if let Some(refused) = sandbox.refused {
        let answer = admission.refusal(refused, station);
        let kept_off = corridors.keeps_off_every_pair(refused, station);
        panel.line(format!(
            "waiting visitor: {answer:?}, kept off every free port: {kept_off}"
        ));
        if let Ok((_, at, _, _, docked)) = q_ships.get(refused) {
            let label = if docked { "docked" } else { "waiting" };
            panel.label_tinted(at.translation(), label, palette::ALERT);
        }
    }
    let player = q_ships.iter().find(|(_, _, _, player, _)| *player);
    if let Some((player, _, _, _, docked)) = player {
        panel.line(format!("to you: {:?}", admission.refusal(player, station)));
        if !docked && sandbox.phase == SandboxPhaseType::Ready {
            panel.hint("DOCK", "lock the station: a free port is yours");
        }
    }
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{shoot, AutopilotPlugin};

    use super::*;

    /// Seconds the world gets to start, stream, undock and dock the
    /// visitors on a software GPU.
    const SETUP_SECS: f32 = 1200.0;
    /// Seconds the player's Dock order gets.
    const DOCK_SECS: f32 = 600.0;
    /// Seconds a shot gets to land.
    const SHOT_SECS: f32 = 120.0;
    /// Frames the view gets before a shot.
    const SETTLE_FRAMES: u32 = 20;
    /// The PNG of the station with the visitors docked and the player off it.
    const VISITORS_SHOT: &str = "station-ports-sandbox-visitors.png";
    /// The PNG of the station with the player docked at a free port.
    const SHOT: &str = "station-ports-sandbox.png";

    fn ready(world: &World) -> bool {
        world
            .get_resource::<Sandbox>()
            .is_some_and(|sandbox| sandbox.phase == SandboxPhaseType::Ready)
    }

    fn player_docked(world: &World) -> bool {
        let Some(station) = world
            .get_resource::<Sandbox>()
            .and_then(|sandbox| sandbox.station)
        else {
            return false;
        };
        let Some(mut players) = world.try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        else {
            return false;
        };
        players
            .iter(world)
            .next()
            .is_some_and(|player| docked_at(world, player, station))
    }

    /// The station's ports, its free ones and its docked hulls for sale.
    fn census(world: &mut World, station: Entity) -> (usize, usize, usize) {
        let ports = station_ports(world, station).len();
        let free = free_ports(world, station).len();
        let sales = world
            .get::<ParkedHulls>(station)
            .into_iter()
            .flat_map(|parked| parked.iter())
            .filter(|hull| world.get::<ParkedHullType>(*hull) == Some(&ParkedHullType::Sale))
            .filter(|hull| world.get::<DockedShip>(*hull).is_some())
            .count();
        (ports, free, sales)
    }

    /// The station has the first ring's ports, one hull for sale per port
    /// but the free ones, every visitor docked to it and a port free. It
    /// keeps the waiting visitor out, `StationOccupied` at its last free port
    /// or off every free port whose berth would block the player's way in,
    /// and answers the player nothing.
    fn assert_the_visitors(world: &mut World) {
        let player = the_player(world).expect("station ports sandbox: one player ship");
        let sandbox = world.resource::<Sandbox>();
        let station = sandbox
            .station
            .expect("station ports sandbox: the station stands");
        let refused = sandbox
            .refused
            .expect("station ports sandbox: a visitor waits");
        let visitors = sandbox.visitors.clone();
        let (ports, free, sales) = census(world, station);
        assert_eq!(
            ports, RING_ONE_PORTS,
            "station ports sandbox: a first-ring station has {RING_ONE_PORTS} ports"
        );
        assert_eq!(
            sales + STATION_FREE_PORTS,
            ports,
            "station ports sandbox: the station sells a hull at every port but the free ones"
        );
        for visitor in &visitors {
            assert!(
                docked_at(world, *visitor, station),
                "station ports sandbox: visitor {visitor:?} is docked at the station"
            );
        }
        assert!(
            free >= 1,
            "station ports sandbox: the visitors leave a port free"
        );
        assert!(
            world.get::<DockedShip>(refused).is_none()
                && world.get::<ShipHelmOrder>(refused).is_some(),
            "station ports sandbox: the refused visitor waits on its Dock order, undocked"
        );
        let kept_off = kept_off_every_port(world, refused, station);
        let mut admission = SystemState::<DockAdmission>::new(world);
        let admission = admission
            .get(world)
            .expect("station ports sandbox: the admission queries stand");
        let refusal = admission.refusal(refused, station);
        if free == 1 {
            assert_eq!(
                refusal,
                Some(DockRefusalType::StationOccupied),
                "station ports sandbox: the station refuses an AI ship its last free port"
            );
        } else {
            assert!(
                refusal.is_none() && kept_off,
                "station ports sandbox: with {free} ports free the station keeps the AI ship off \
                 every one whose berth would block the player's way in ({refusal:?})"
            );
        }
        assert_eq!(
            admission.refusal(player, station),
            None,
            "station ports sandbox: the station admits the player at a free port"
        );
        info!(
            "station ports sandbox: PASS {ports} ports, {sales} for sale, {} visitor(s) docked, \
             {free} free; the waiting AI visitor is kept out ({refusal:?}, kept off every free \
             port: {kept_off}) and the player admitted",
            visitors.len()
        );
    }

    /// The player docked, every visitor stays docked and the waiting visitor
    /// is still out.
    fn assert_the_dock(world: &mut World) {
        let player = the_player(world).expect("station ports sandbox: one player ship");
        let sandbox = world.resource::<Sandbox>();
        let station = sandbox
            .station
            .expect("station ports sandbox: the station stands");
        let refused = sandbox.refused;
        let visitors = sandbox.visitors.clone();
        assert!(
            docked_at(world, player, station),
            "station ports sandbox: the player docked at the station"
        );
        for visitor in &visitors {
            assert!(
                docked_at(world, *visitor, station),
                "station ports sandbox: visitor {visitor:?} stays docked"
            );
        }
        assert!(
            refused.is_some_and(|refused| world.get::<DockedShip>(refused).is_none()),
            "station ports sandbox: the waiting visitor never docked"
        );
        let (ports, free, _) = census(world, station);
        info!(
            "station ports sandbox: PASS the player docked at the station; {free} of {ports} \
             ports free"
        );
    }

    /// The smoke walk: the visitors dock and one waits, the station is
    /// shot, the player docks at a free port, and the station is shot
    /// again.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        AutopilotPlugin::<GameStates>::new()
            .step("station ports sandbox: undock and dock the visitors")
            .until(Arc::new(ready))
            .diagnose(|world| format!("{:?}", world.get_resource::<Sandbox>()))
            .deadline(SETUP_SECS)
            .add()
            .step("station ports sandbox: check the visitors")
            .on_enter(assert_the_visitors)
            .add()
            .step("station ports sandbox: settle the view")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station ports sandbox: shoot the visitors")
            .on_enter(|world: &mut World| shoot(world, VISITORS_SHOT))
            .until(shot_written(VISITORS_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("station ports sandbox: dock the player at a free port")
            .on_enter(|world: &mut World| {
                world.resource_mut::<Sandbox>().dock_player = true;
            })
            .until(Arc::new(player_docked))
            .diagnose(|world| format!("{:?}", world.get_resource::<Sandbox>()))
            .deadline(DOCK_SECS)
            .add()
            .step("station ports sandbox: check the dock")
            .on_enter(assert_the_dock)
            .add()
            .step("station ports sandbox: settle the docked view")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station ports sandbox: shoot the station")
            .on_enter(|world: &mut World| shoot(world, SHOT))
            .until(shot_written(SHOT))
            .deadline(SHOT_SECS)
            .add()
    }
}
