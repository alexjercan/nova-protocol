//! In-game ship edit cheats. Damage enters the integrity store, and whole
//! ship destruction starts the usual structural collapse. Neither bypasses
//! scenario destruction observers or the ordinary save owners.

use bevy::prelude::*;
use nova_command::prelude::*;
use nova_gameplay::prelude::*;
use nova_interface::hull::prelude::{run_section_add, run_section_rebuild, SectionAddCommand};
use nova_ship::sections::integrity::{
    unsettled_structure, StructuralCollapseMarker, StructuralCollapseThreshold,
};

use crate::lookup::{self, Resolved};

const CLASS: CommandClass = CommandClass::Cheat;

fn refuse(name: &str, why: impl std::fmt::Display) -> CommandResult {
    CommandResult::refused(name, CLASS, format!("{name}: {why}"))
}

fn success(name: &str, detail: String) -> CommandResult {
    CommandResult::ok(name, CLASS, detail.clone()).with_rows(vec![TerminalRow::warn(detail)])
}

fn playing(world: &World, name: &str) -> Result<(), CommandResult> {
    crate::actions::refuse_out_of_play(world, name, CLASS).map_or(Ok(()), Err)
}

fn live_hull(world: &mut World, name: &str, id: &str) -> Result<Entity, CommandResult> {
    playing(world, name)?;
    let ship = lookup::ship(world, id).or_error(name, CLASS)?;
    if unsettled_structure(world, ship).is_some() || world.get::<HealthZeroMarker>(ship).is_some() {
        return Err(refuse(name, "the hull is being severed or destroyed"));
    }
    Ok(ship)
}

fn controlled_refit_hull(world: &mut World, name: &str, id: &str) -> Result<Entity, CommandResult> {
    let hull = live_hull(world, name, id)?;
    if world.get::<PlayerSpaceshipMarker>(hull).is_none() {
        return Err(refuse(name, "Refit applies to the controlled hull only"));
    }
    Ok(hull)
}

/// Start the controlled hull's normal paid rebuild of a lost design section.
pub fn rebuild(world: &mut World, ship: &str, section: &str) -> Resolved {
    const NAME: &str = "section rebuild";
    controlled_refit_hull(world, NAME, ship)?;
    let result = run_section_rebuild(world, section).map_err(|why| refuse(NAME, why))?;
    Ok(success(NAME, format!("{section}: {result}")))
}

/// Place a catalog part on a named socket with the normal default mount.
pub fn add(
    world: &mut World,
    ship: &str,
    section: &str,
    socket: &str,
    prototype: &str,
) -> Resolved {
    const NAME: &str = "section add";
    controlled_refit_hull(world, NAME, ship)?;
    let id = run_section_add(
        world,
        SectionAddCommand {
            section: section.to_string(),
            point: socket.to_string(),
            prototype: prototype.to_string(),
            mount: Default::default(),
        },
    )
    .map_err(|why| refuse(NAME, why))?;
    Ok(success(
        NAME,
        format!("added {id} ({prototype}) at {section}/{socket}"),
    ))
}

/// Deal a final HP amount through the normal section integrity observer.
pub fn damage(world: &mut World, ship: &str, section: &str, amount: &str) -> Resolved {
    const NAME: &str = "section damage";
    let Some(amount) = amount
        .parse::<f32>()
        .ok()
        .filter(|n| n.is_finite() && *n > 0.0)
    else {
        return Err(CommandResult::error(
            NAME,
            Some(CLASS),
            "section damage: HP must be a positive finite number",
        ));
    };
    let hull = live_hull(world, NAME, ship)?;
    let target = lookup::section(world, hull, section).or_error(NAME, CLASS)?;
    let Some(health) = world
        .get::<Health>(target)
        .filter(|health| health.current > 0.0)
        .cloned()
    else {
        return Err(refuse(NAME, "the section has no remaining integrity"));
    };
    if world.get::<HealthZeroMarker>(target).is_some()
        || world.get::<IntegrityDisabledMarker>(target).is_some()
    {
        return Err(refuse(NAME, "the section is already disabled"));
    }
    let projected_section = health.current - amount.min(health.current);
    if projected_section == health.current {
        return Err(refuse(NAME, "the hit is too small to change integrity"));
    }
    if world.get::<PlayerSpaceshipMarker>(hull).is_some() {
        if projected_section <= 0.0 {
            return Err(refuse(
                NAME,
                "controlled hull damage must not sever a section",
            ));
        }
        let root = world
            .get::<Health>(hull)
            .ok_or_else(|| refuse(NAME, "no controlled hull integrity"))?;
        let (projected, max): (f32, f32) = world
            .get::<Children>(hull)
            .into_iter()
            .flat_map(|children| children.iter())
            .filter(|child| {
                world.get::<SectionMarker>(*child).is_some()
                    && world.get::<IntegrityRoot>(*child).is_none()
            })
            .filter_map(|child| world.get::<Health>(child).map(|health| (child, health)))
            .fold((0.0, 0.0), |(current, max), (child, health)| {
                let hp = if child == target {
                    projected_section
                } else {
                    health.current
                };
                (current + hp, max + health.max)
            });
        let max = max.max(root.max);
        let threshold = world
            .get::<StructuralCollapseThreshold>(hull)
            .copied()
            .unwrap_or_default()
            .0;
        if root.current <= amount || projected <= max * threshold {
            return Err(refuse(
                NAME,
                "controlled hull damage would start structural collapse",
            ));
        }
    }
    world.trigger(HealthApplyDamage {
        entity: target,
        source: None,
        amount,
    });
    world.flush();
    let after = world
        .get::<Health>(target)
        .map_or(0.0, |health| health.current);
    if after >= health.current {
        return Err(refuse(NAME, "no damage landed"));
    }
    Ok(success(
        NAME,
        format!(
            "{section}: {} HP damage, {after} HP left",
            health.current - after
        ),
    ))
}

/// Latch ordinary structural collapse. It removes the sections and then the
/// hull through the same chain as a collapse caused by damage.
pub fn destroy(world: &mut World, ship: &str) -> Resolved {
    const NAME: &str = "ship destroy";
    let hull = live_hull(world, NAME, ship)?;
    if world.get::<PlayerSpaceshipMarker>(hull).is_some() {
        return Err(refuse(NAME, "cannot destroy the controlled hull"));
    }
    if world.get::<StationMarker>(hull).is_some() {
        return Err(refuse(NAME, "cannot destroy a station with ship destroy"));
    }
    if !world
        .get::<Health>(hull)
        .is_some_and(|health| health.max > 0.0)
        || !world.get::<Children>(hull).is_some_and(|children| {
            children
                .iter()
                .any(|child| world.get::<SectionMarker>(child).is_some())
        })
    {
        return Err(refuse(NAME, "the hull has no live structure to collapse"));
    }
    let id = lookup::ship_id(world, hull);
    world
        .entity_mut(hull)
        .insert(StructuralCollapseMarker::default());
    world.flush();
    Ok(success(NAME, format!("{id}: structural collapse started")))
}
