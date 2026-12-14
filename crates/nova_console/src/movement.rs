//! The Cheat commands that place a hull: `teleport`, `dock` and `undock`.
//!
//! Each one checks everything it can refuse for before it writes, so a
//! refusal leaves every hull where it was.

use bevy::prelude::*;
use nova_command::prelude::*;
use nova_events::prelude::{Meters, Meters3, SectorCoord};
use nova_gameplay::prelude::*;
use nova_scenario::prelude::StationBerth;
use nova_ship::prelude::*;
use nova_world::prelude::*;

use crate::lookup::{self, Resolved};

const CLASS: CommandClass = CommandClass::Cheat;

/// A hull a `teleport` line may move, where it stands now, and how far it
/// reaches from its centre of mass, in engine units.
struct Traveller {
    ship: Entity,
    id: String,
    pose: HullPose,
    reach: f32,
}

/// The ship a `teleport` line names, refused when something else decides
/// where it stands.
fn traveller(world: &mut World, name: &str, ship_id: &str) -> Result<Traveller, CommandResult> {
    let ship = lookup::ship(world, ship_id).or_error(name, CLASS)?;
    let id = lookup::ship_id(world, ship);
    let held = if world.get::<StationMarker>(ship).is_some() {
        Some("is a station and does not move".to_string())
    } else if world.get::<DockedShip>(ship).is_some() {
        Some(format!("is docked; `undock {id}` first"))
    } else if world.get::<StationBerth>(ship).is_some() {
        Some("waits for its berth at a station".to_string())
    } else {
        None
    };
    if let Some(held) = held {
        return Err(refused(name, format!("{id} {held}")));
    }
    let (pose, reach) = stance(world, name, ship, &id)?;
    Ok(Traveller {
        ship,
        id,
        pose,
        reach,
    })
}

/// Where a live hull stands and how far it reaches from its centre of mass.
fn stance(
    world: &World,
    name: &str,
    ship: Entity,
    id: &str,
) -> Result<(HullPose, f32), CommandResult> {
    HullPose::of(world, ship)
        .zip(world.get::<HullEnvelopeRadius>(ship).map(|reach| reach.0))
        .ok_or_else(|| {
            CommandResult::error(
                name,
                Some(CLASS),
                format!("{name}: '{id}' has no measured hull; the world is inconsistent"),
            )
        })
}

fn refused(name: &str, detail: String) -> CommandResult {
    CommandResult::refused(name, CLASS, format!("{name}: {detail}"))
}

/// Why `hull` may not stand in `pose`, or `None` when it fits there.
fn blocked(world: &mut World, hull: &Traveller, pose: &HullPose) -> Option<String> {
    // A fixed scene streams no sectors, so all of it is loaded.
    if let Some(edge) = world.get_resource::<ChartSectorEdge>().map(|edge| edge.0) {
        let centre = Meters3::from_engine(pose.centre());
        match sector_spot(world, edge, centre, Meters::from_engine(hull.reach)) {
            Ok(()) => {}
            Err(SectorSpotFaultType::Unloaded(coord)) => {
                return Some(format!("{} is not loaded", coord.slug()));
            }
            // Under the scope no body the player does not own is named: its
            // id would confirm that it is there.
            Err(SectorSpotFaultType::Held(_)) if lookup::scoped(world) => {
                return Some("another body is to stand there".to_string());
            }
            Err(SectorSpotFaultType::Held(id)) => return Some(format!("{id} is to stand there")),
        }
    }
    let body = body_in_the_way(world, hull.ship, pose.position, pose.rotation)?;
    if lookup::scoped(world) && !lookup::ships(world).iter().any(|(ship, _)| *ship == body) {
        return Some("another body is in the way".to_string());
    }
    Some(format!("{} is in the way", lookup::ship_id(world, body)))
}

/// `teleport <ship> near <target>`: put a ship a formation gap off another
/// hull, moving as it moves. The side the ship is on now comes first.
pub fn teleport_near(world: &mut World, ship_id: &str, target_id: &str) -> Resolved {
    const NAME: &str = "teleport near";
    let hull = traveller(world, NAME, ship_id)?;
    let target = lookup::ship(world, target_id).or_error(NAME, CLASS)?;
    let target_id = lookup::ship_id(world, target);
    if target == hull.ship {
        return Err(refused(NAME, format!("{target_id} is the ship to move")));
    }
    let (lead, target_reach) = stance(world, NAME, target, &target_id)?;
    let gap = hull.reach + target_reach + AI_FOLLOW_GAP;
    let side = (hull.pose.centre() - lead.centre()).normalize_or_zero();
    let mut first = None;
    for side in [
        side,
        Vec3::X,
        Vec3::NEG_X,
        Vec3::Y,
        Vec3::NEG_Y,
        Vec3::Z,
        Vec3::NEG_Z,
    ] {
        if side == Vec3::ZERO {
            continue;
        }
        let pose = HullPose {
            position: lead.centre() + side * gap - hull.pose.rotation * hull.pose.centre_of_mass,
            velocity: lead.velocity,
            spin: lead.spin,
            ..hull.pose
        };
        let Some(reason) = blocked(world, &hull, &pose) else {
            move_hull(world, hull.ship, pose);
            return Ok(moved(NAME, format!("{} near {target_id}", hull.id)));
        };
        first.get_or_insert(reason);
    }
    let reason = first.expect("teleport near: six sides are always tried");
    Err(refused(
        NAME,
        format!("no clear place near {target_id}: {reason}"),
    ))
}

/// `teleport <ship> to <sector> <x> <y> <z>`: put a ship at rest, `x y z`
/// meters off the centre of a loaded sector.
pub fn teleport_to(world: &mut World, ship_id: &str, sector: &str, offset: [&str; 3]) -> Resolved {
    const NAME: &str = "teleport to";
    let Some(edge) = world.get_resource::<ChartSectorEdge>().map(|edge| edge.0) else {
        return Err(refused(
            NAME,
            "this scene has no sectors; use `teleport <ship> near <target>`".to_string(),
        ));
    };
    let hull = traveller(world, NAME, ship_id)?;
    let error =
        |detail: String| CommandResult::error(NAME, Some(CLASS), format!("{NAME}: {detail}"));
    let coord: SectorCoord = sector.parse().map_err(|_| {
        error(format!(
            "'{sector}' is not a sector; Tab lists the loaded ones"
        ))
    })?;
    let mut meters = [0.0_f32; 3];
    for (meters, typed) in meters.iter_mut().zip(offset) {
        *meters = typed
            .parse()
            .ok()
            .filter(|typed: &f32| typed.is_finite())
            .ok_or_else(|| error(format!("'{typed}' is not a distance in meters")))?;
    }
    let mut roots = world.query::<(Entity, &SectorRoot)>();
    if !loaded_sectors(roots.iter(world), world.resource::<FrozenSectors>()).contains(&coord) {
        return Err(refused(NAME, format!("{sector} is not loaded")));
    }
    let position = Meters3(coord.centre(edge).0 + Vec3::from_array(meters));
    if SectorCoord::containing(position, edge) != coord {
        return Err(refused(
            NAME,
            format!(
                "{} {} {} is outside {sector}, which reaches {:.0} m from its centre",
                offset[0],
                offset[1],
                offset[2],
                edge.get() / 2.0
            ),
        ));
    }
    let pose = HullPose {
        position: position.to_engine(),
        velocity: Vec3::ZERO,
        spin: Vec3::ZERO,
        ..hull.pose
    };
    if let Some(reason) = blocked(world, &hull, &pose) {
        return Err(refused(NAME, reason));
    }
    move_hull(world, hull.ship, pose);
    Ok(moved(
        NAME,
        format!(
            "{} to {sector} {} {} {}",
            hull.id, offset[0], offset[1], offset[2]
        ),
    ))
}

fn moved(name: &str, detail: String) -> CommandResult {
    let row = TerminalRow::warn(format!("Teleported {detail}."));
    CommandResult::ok(name, CLASS, detail).with_rows(vec![row])
}

/// `dock <ship> <target> [port]`: put a ship at a clear berth of another hull
/// and clamp it there.
pub fn dock(world: &mut World, ship_id: &str, target_id: &str, port: Option<&str>) -> Resolved {
    const NAME: &str = "dock";
    let ship = lookup::ship(world, ship_id).or_error(NAME, CLASS)?;
    let target = lookup::ship(world, target_id).or_error(NAME, CLASS)?;
    let (ship_id, target_id) = (lookup::ship_id(world, ship), lookup::ship_id(world, target));
    let port = match port {
        None => None,
        Some(port_id) => {
            let port = lookup::section(world, target, port_id).or_error(NAME, CLASS)?;
            if world.get::<DockingSectionMarker>(port).is_none() {
                return Err(CommandResult::error(
                    NAME,
                    Some(CLASS),
                    format!("{NAME}: '{port_id}' on {target_id} is not a docking port"),
                ));
            }
            Some(port)
        }
    };
    // Only a generated world saves its docks, and it keeps some pairs only.
    if ship != target
        && world.contains_resource::<ChartSectorEdge>()
        && !new_dock_is_kept(world, ship, target)
    {
        return Err(refused(
            NAME,
            format!("no save keeps a dock of {ship_id} to {target_id}"),
        ));
    }
    let connection = dock_at_clear_port(world, ship, target, port)
        .map_err(|refusal| refused(NAME, dock_refusal(world, refusal, &ship_id, &target_id)))?;
    let [hull_port, target_port] = [connection.first_section, connection.second_section]
        .map(|port| lookup::ship_id(world, port));
    Ok(CommandResult::ok(
        NAME,
        CLASS,
        format!("{ship_id} {hull_port} to {target_id} {target_port}"),
    )
    .with_rows(vec![TerminalRow::warn(format!(
        "Docked {ship_id} {hull_port} to {target_id} {target_port}."
    ))]))
}

/// A dock refusal as the player reads it.
fn dock_refusal(
    world: &World,
    refusal: ClearDockRefusalType,
    ship_id: &str,
    target_id: &str,
) -> String {
    let id = |hull: Entity| lookup::ship_id(world, hull);
    match refusal {
        ClearDockRefusalType::SameHull => format!("{ship_id} cannot dock with itself"),
        ClearDockRefusalType::MovesStation => {
            format!("{ship_id} is a station and does not move")
        }
        ClearDockRefusalType::Docked(hull) => {
            format!("{0} is docked; `undock {0}` first", id(hull))
        }
        ClearDockRefusalType::Parked(hull) => {
            format!("{} is parked at another station", id(hull))
        }
        ClearDockRefusalType::Admission(DockRefusalType::Combat) => {
            format!("{target_id} is fighting or an Enemy")
        }
        ClearDockRefusalType::Admission(
            DockRefusalType::EnemyStation | DockRefusalType::HostileStation,
        ) => format!("{target_id} is an Enemy"),
        ClearDockRefusalType::Admission(DockRefusalType::StationOccupied) => {
            format!("{target_id} has no free docking port for {ship_id}")
        }
        ClearDockRefusalType::NoFreePort(hull) => format!("{} has no free docking port", id(hull)),
        ClearDockRefusalType::PortHeld => "that port is in use".to_string(),
        ClearDockRefusalType::PortKept => "that port is kept for the player".to_string(),
        ClearDockRefusalType::NoClearPose => {
            format!("{ship_id} fits at no free port of {target_id}")
        }
    }
}

/// `undock <ship>`: the release the ship's own `DOCK` key asks for.
pub fn undock(world: &mut World, ship_id: &str) -> Resolved {
    const NAME: &str = "undock";
    let ship = lookup::ship(world, ship_id).or_error(NAME, CLASS)?;
    let ship_id = lookup::ship_id(world, ship);
    if world.get::<DockedShip>(ship).is_none() {
        // A station is a hub: each ship docked at it holds its own dock.
        return Err(refused(
            NAME,
            if world.get::<StationMarker>(ship).is_some() {
                format!("{ship_id} is a station; undock the ship docked at it")
            } else {
                format!("{ship_id} is not docked")
            },
        ));
    }
    world.trigger(DockingReleaseRequest { entity: ship });
    world.flush();
    if world.get::<DockedShip>(ship).is_some() {
        return Err(CommandResult::error(
            NAME,
            Some(CLASS),
            format!("{NAME}: {ship_id} did not let go; the world is inconsistent"),
        ));
    }
    Ok(
        CommandResult::ok(NAME, CLASS, format!("{ship_id} undocked"))
            .with_rows(vec![TerminalRow::warn(format!("Undocked {ship_id}."))]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fixed_scene_refuses_a_sector_and_names_the_form_that_works_there() {
        let mut world = World::new();
        let result = lookup::answered(teleport_to(
            &mut world,
            "@player",
            "sector_0_0_0",
            ["0", "0", "0"],
        ));
        assert_eq!(result.status, CommandStatus::Refused);
        assert!(result.detail.contains("teleport <ship> near <target>"));
    }
}
