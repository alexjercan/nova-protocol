//! Minimum-fit restoration of an existing authored hull. The world owns the
//! dock, payment and lifetime transaction; this module owns section writes.

use std::{
    cmp::Ordering,
    collections::{BTreeMap, BTreeSet},
};

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::{nova_lang::ast::RefurbishmentConsts, prelude::*};
use nova_ship::prelude::*;

use super::{
    spaceship::{insert_ai_directives, spawn_design_section, SpaceshipController},
    station::{station_ai, station_capabilities, station_type_name},
    switch::{free_fleet_side, join_fleet},
};

/// Refurbishment's interface to the world transaction.
pub mod prelude {
    pub use super::{
        check_refurbishment_fit, plan_refurbishment_fit, restore_refurbished_hull, OWNED_SHIP_NAME,
    };
}

/// Add the commissioning parts `consts` names to the real repair `parts`:
/// a ship tops up to `ship_min_units` from `ship_basket`, one each in turn;
/// an intact station takes one `station_part`. A larger repair, or a
/// station that needs any real work, is charged that work alone.
fn commission(
    parts: &mut BTreeMap<ItemDesignId, u32>,
    station: bool,
    consts: &RefurbishmentConsts,
) {
    if station {
        if parts.is_empty() {
            parts.insert(consts.station_part.as_str().into(), 1);
        }
        return;
    }
    let units: u32 = parts.values().sum();
    let short = consts.ship_min_units.saturating_sub(units) as usize;
    for part in consts.ship_basket.iter().cycle().take(short) {
        *parts.entry(part.as_str().into()).or_default() += 1;
    }
}

/// The name a refurbished ship carries in place of its wreck or job name,
/// until the player renames it. A refurbished station takes
/// [`OWNED_STATION_NAME`], as a bought one does.
pub const OWNED_SHIP_NAME: &str = "Owned ship";

/// A design section as the live hull holds it: its entity, or `None` where
/// it is lost, and the patch its damage takes, by the section's
/// `hull_repair` rule.
#[derive(Clone)]
struct Part {
    entity: Option<Entity>,
    plates: u32,
    plate: Option<ItemDesignId>,
}

/// The credits `parts` cost at each item's reference ask.
fn price<'a>(items: &GameItems, parts: impl IntoIterator<Item = (&'a ItemDesignId, u32)>) -> u64 {
    parts
        .into_iter()
        .map(|(id, count)| items.design(id).reference_price().buy_cr(count))
        .sum()
}

/// Read the live topology and choose a deterministic minimum working fit.
/// Missing optional systems are never path material. A missing structural
/// section can be used only to join a required system to the surviving berth.
/// The final layout must still pass the ordinary socket and berth checks.
/// `None` in a world with no `consts refurbishment`, or where a damaged
/// section has no `hull_repair` rule to patch it.
pub fn plan_refurbishment_fit(
    world: &World,
    target: Entity,
    berth: Entity,
) -> Option<RefurbishmentFit> {
    let root = world.get_entity(target).ok()?;
    if unsettled_structure(world, target).is_some() || root.contains::<HealthZeroMarker>() {
        return None;
    }
    let design = root.get::<ShipDesignSections>()?;
    let items = world.get_resource::<GameItems>()?;
    let recipes = world.get_resource::<GameRecipes>()?;
    let repairs = world.get_resource::<GameHullRepairs>()?;
    let consts = world
        .get_resource::<GameNovaWorld>()?
        .world()
        .refurbishment
        .as_ref()?;
    let children = root.get::<Children>()?;
    let mut live = BTreeMap::new();
    for child in children.iter() {
        let part = world.entity(child);
        if !part.contains::<SectionMarker>() {
            continue;
        }
        let id = &part.get::<EntityId>()?.0;
        let health = part.get::<Health>()?;
        if health.current.partial_cmp(&0.0) != Some(Ordering::Greater)
            || part.contains::<IntegrityDisabledMarker>()
        {
            return None;
        }
        let section = design.get(id)?;
        let missing = (health.max - health.current).max(0.0);
        let (plates, plate) = if missing > 0.0 {
            let rule = repairs.resolve(&section.config.base.id)?;
            let plates = (f64::from(missing) / rule.health).ceil() as u32;
            (plates, Some(ItemDesignId::from(rule.item.as_str())))
        } else {
            (0, None)
        };
        if live
            .insert(
                id.as_str(),
                Part {
                    entity: Some(child),
                    plates,
                    plate,
                },
            )
            .is_some()
        {
            return None;
        }
    }
    let sections = &design.0;
    let berth_id = &world.get::<EntityId>(berth)?.0;
    let index = |id: &str| sections.iter().position(|section| section.id == id);
    let start = index(berth_id)?;
    let existing: Vec<_> = sections
        .iter()
        .map(|section| {
            live.get(section.id.as_str()).cloned().unwrap_or(Part {
                entity: None,
                plates: 0,
                plate: None,
            })
        })
        .collect();
    let place: Vec<_> = sections
        .iter()
        .map(|section| PlacedSectionLinkPoints {
            position: section.position,
            rotation: section.rotation,
            link_points: &section.config.base.link_points,
        })
        .collect();
    let mut edges = vec![Vec::new(); sections.len()];
    for mate in derive_link_point_graph(&place).ok()? {
        edges[mate.a.section_index].push(mate.b.section_index);
        edges[mate.b.section_index].push(mate.a.section_index);
    }
    let station = root.contains::<StationMarker>();
    let kept = if station {
        root.get::<StationPost>()?;
        root.get::<RcsBudget>()?;
        root.get::<StationStorage>()?;
        root.get::<StationBuilds>()?;
        let kept = index(&root.get::<StationKeptPort>()?.0)?;
        if !matches!(sections[kept].config.kind, SectionKind::Docking(_)) {
            return None;
        }
        Some(kept)
    } else {
        None
    };
    // A section with no assembly recipe cannot be rebuilt, so it is never
    // path material.
    let part_recipe = |at: usize| {
        recipes
            .section_recipe(&sections[at].config.base.id)
            .map_or(&[][..], |recipe| &recipe.inputs[..])
    };
    let work_cost = |at: usize| match &existing[at] {
        Part { entity: None, .. } => price(
            items,
            part_recipe(at).iter().map(|(id, count)| (id, *count)),
        ),
        Part {
            plates,
            plate: Some(plate),
            ..
        } => items.design(plate).reference_price().buy_cr(*plates),
        Part { plate: None, .. } => 0,
    };
    // Search from the real berth. Only a replacement hull can bridge a gap.
    let path = |goal: usize, already: &BTreeSet<usize>| -> Option<Vec<usize>> {
        let mut open = BTreeSet::from([(0_u64, 0_usize, start)]);
        let mut visited = vec![false; sections.len()];
        let mut parent = vec![None; sections.len()];
        let mut distance = vec![(u64::MAX, usize::MAX); sections.len()];
        distance[start] = (0, 0);
        while let Some((cost, hops, at)) = open.pop_first() {
            if std::mem::replace(&mut visited[at], true) {
                continue;
            }
            if at == goal {
                let mut out = vec![at];
                while let Some(prev) = parent[*out.last()?] {
                    out.push(prev);
                }
                return Some(out);
            }
            for &next in &edges[at] {
                let missing = existing[next].entity.is_none();
                if missing
                    && (part_recipe(next).is_empty()
                        || (next != goal
                            && !already.contains(&next)
                            && !matches!(sections[next].config.kind, SectionKind::Hull(_))))
                {
                    continue;
                }
                let add = if missing && next != goal && !already.contains(&next) {
                    work_cost(next)
                } else {
                    0
                };
                let score = (cost + add, hops + 1);
                if score < distance[next] {
                    distance[next] = score;
                    parent[next] = Some(at);
                    open.insert((score.0, score.1, next));
                }
            }
        }
        None
    };
    let add_path = |selected: &mut BTreeSet<usize>, goal| -> Option<()> {
        for at in path(goal, selected)? {
            if at == goal || existing[at].entity.is_none() {
                selected.insert(at);
            }
        }
        Some(())
    };
    let controllers = sections
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s.config.kind, SectionKind::Controller(_)))
        .map(|(i, _)| i);
    let drives: Vec<_> = sections
        .iter()
        .enumerate()
        .filter(|(_, s)| matches!(s.config.kind, SectionKind::Thruster(_)))
        .map(|(i, _)| i)
        .collect();
    let healthy_drive = |at: usize| {
        existing[at].entity.is_some_and(|entity| {
            !world.entity(entity).contains::<SectionInactiveMarker>()
                || (world.entity(entity).contains::<DerelictDormantMarker>()
                    && existing[at].plates == 0)
        })
    };
    let measure = |selected: &BTreeSet<usize>| {
        let mut result = ShipMeasure::of_working(
            sections
                .iter()
                .enumerate()
                .filter(|(at, _)| existing[*at].entity.is_some() || selected.contains(at))
                .map(|(at, section)| {
                    (&section.config, selected.contains(&at) || healthy_drive(at))
                }),
        );
        result.mass += root
            .get::<ShipInventory>()
            .map_or(0.0, |hold| hold.used_g(items) as f32 / 1_000_000.0);
        result
    };
    let mut best = None;
    for controller in controllers {
        let mut selected = BTreeSet::new();
        if add_path(&mut selected, controller).is_none() {
            continue;
        }
        // A station arm may use the controller itself as part of its link
        // to the berth. Build the controller chain before choosing the berth chain.
        if kept.is_some_and(|port| add_path(&mut selected, port).is_none()) {
            continue;
        }
        if !station {
            loop {
                let fit = measure(&selected);
                if fit.thrust >= fit.needed_thrust() && fit.thrust > 0.0 {
                    break;
                }
                let next = drives
                    .iter()
                    .filter(|&&drive| !selected.contains(&drive) && !healthy_drive(drive))
                    .filter_map(|&drive| {
                        let mut with = selected.clone();
                        add_path(&mut with, drive)?;
                        let gain = measure(&with).thrust - fit.thrust;
                        let cost = with
                            .difference(&selected)
                            .map(|&at| work_cost(at))
                            .sum::<u64>();
                        (gain > 0.0).then_some((cost as f32 / gain, drive, with))
                    })
                    .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
                let Some((_, _, with)) = next else {
                    break;
                };
                selected = with;
            }
            let fit = measure(&selected);
            if fit.thrust <= 0.0 || fit.thrust < fit.needed_thrust() {
                continue;
            }
        }
        let mut work = BTreeMap::new();
        let mut parts = BTreeMap::new();
        let systems = selected.iter().map(|&at| sections[at].id.clone()).collect();
        for at in selected {
            let id = sections[at].id.clone();
            match &existing[at] {
                Part { entity: None, .. } => {
                    work.insert(id, RefurbishmentSectionType::Replace);
                    for (item, count) in part_recipe(at) {
                        *parts.entry(item.clone()).or_default() += count;
                    }
                }
                Part {
                    plates,
                    plate: Some(plate),
                    ..
                } => {
                    work.insert(id, RefurbishmentSectionType::Patch(*plates));
                    *parts.entry(plate.clone()).or_default() += plates;
                }
                Part { plate: None, .. } => {}
            }
        }
        // Rank on the whole debit, commissioning included, so a cheap
        // repair topped up to the minimum is weighed as it will be charged.
        commission(&mut parts, station, consts);
        let cost = price(items, parts.iter().map(|(id, count)| (id, *count)));
        if best.as_ref().is_none_or(|(old, _, _, _)| cost < *old) {
            best = Some((cost, work, parts, systems));
        }
    }
    let (_, work, parts, systems) = best?;
    Some(RefurbishmentFit {
        work,
        parts,
        systems,
    })
}

/// Whether `target` still takes the accepted `fit` as it stands: the hull is
/// settled and alive, every live section is sound, each section to replace
/// is still lost, and each other selected system is still live. It reads
/// topology and health only, not the current repair, recipe, thrust or
/// commissioning terms, so tuning alone cannot end accepted work.
///
/// # Errors
///
/// A reference the current content cannot resolve: a target with no ship
/// design, a fit section its design lacks, or a part the item catalog lacks.
/// The caller refuses a Load on it; it is not lost readiness.
pub fn check_refurbishment_fit(
    world: &World,
    target: Entity,
    fit: &RefurbishmentFit,
) -> Result<bool, String> {
    let Ok(root) = world.get_entity(target) else {
        return Ok(false);
    };
    let design = root
        .get::<ShipDesignSections>()
        .ok_or("the target has no ship design")?;
    if let Some(id) = fit.systems.iter().find(|id| design.get(id).is_none()) {
        return Err(format!("the target's design has no section '{id}'"));
    }
    let items = world.resource::<GameItems>();
    if let Some(item) = fit.parts.keys().find(|item| items.get(item).is_none()) {
        return Err(format!("the part '{item}' is not a loaded item"));
    }
    if unsettled_structure(world, target).is_some() || root.contains::<HealthZeroMarker>() {
        return Ok(false);
    }
    let mut live = BTreeSet::new();
    for child in root.get::<Children>().into_iter().flatten() {
        let part = world.entity(*child);
        if !part.contains::<SectionMarker>() {
            continue;
        }
        let (Some(id), Some(health)) = (part.get::<EntityId>(), part.get::<Health>()) else {
            return Ok(false);
        };
        if health.current.partial_cmp(&0.0) != Some(Ordering::Greater)
            || part.contains::<IntegrityDisabledMarker>()
            || !live.insert(id.0.as_str())
        {
            return Ok(false);
        }
    }
    Ok(fit.systems.iter().all(|id| {
        let lost = matches!(fit.work.get(id), Some(RefurbishmentSectionType::Replace));
        live.contains(id.as_str()) != lost
    }))
}

/// Apply the preflighted fit to the existing root, bring dormant systems
/// back online and give the player title as an ordinary owned hull. A station
/// becomes owned as a bought one does ([`owned_station`]). A ship joins the
/// fleet of `leader` as the player's own ship, as a Switch leaves one: it
/// follows on a free fleet slot, leaves its cell and keeps its id, hold and
/// balance. Neither keeps its generated faction identity.
///
/// # Panics
///
/// On a ship with no free fleet slot. The caller owns the transaction and
/// must re-plan and check [`free_fleet_side`] just before this.
pub fn restore_refurbished_hull(
    world: &mut World,
    target: Entity,
    fit: &RefurbishmentFit,
    leader: Entity,
) {
    let design = world
        .get::<ShipDesignSections>(target)
        .expect("planned design")
        .clone();
    let station = world.get::<StationMarker>(target).is_some();
    let controller = if station {
        station_ai()
    } else {
        SpaceshipController::None
    };
    let mut live: BTreeMap<_, _> = world
        .entity(target)
        .get::<Children>()
        .expect("planned hull")
        .iter()
        .filter_map(|child| world.get::<EntityId>(child).map(|id| (id.0.clone(), child)))
        .collect();
    for (id, work) in &fit.work {
        match *work {
            RefurbishmentSectionType::Replace => {
                let mut cmd = world.commands();
                cmd.entity(target).with_children(|parent| {
                    let entity = spawn_design_section(
                        parent,
                        design.get(id).expect("planned section"),
                        &controller,
                        false,
                        &mut Vec::new(),
                        None,
                    );
                    live.insert(id.clone(), entity);
                });
            }
            RefurbishmentSectionType::Patch(_) => {
                let mut health = world.get_mut::<Health>(live[id]).expect("planned health");
                health.current = health.max;
            }
        }
    }
    world.flush();
    for entity in live.into_values() {
        let mut section = world.entity_mut(entity);
        if section.take::<DerelictDormantMarker>().is_some() {
            section.remove::<SectionInactiveMarker>();
        }
    }
    release_ai_control(world, target);
    cancel_ship_order(world, target);
    let mut root = world.entity_mut(target);
    root.remove::<(
        DerelictShipMarker,
        LootableShipMarker,
        NeutralizedMarker,
        WasArmedCombatant,
        HadFlightComputer,
        HadThruster,
        NeutralizedBrakeType,
        RetaliationTarget,
    )>();
    root.remove::<HullIdentity>();
    root.insert((RefurbishedHullMarker, controller.clone()));
    if let SpaceshipController::AI(ai) = controller {
        root.insert((
            owned_station(),
            station_capabilities(true),
            station_type_name(true),
        ));
        let spawn = root.get::<Transform>().expect("station pose").translation;
        let children: Vec<_> = root
            .get::<Children>()
            .expect("station sections")
            .iter()
            .collect();
        let armed = children.into_iter().any(|child| {
            let part = world.entity(child);
            !part.contains::<SectionInactiveMarker>()
                && (part.contains::<TurretSectionMarker>()
                    || part.contains::<TorpedoSectionMarker>()
                    || part.contains::<RailgunSectionMarker>())
        });
        insert_ai_directives(&mut world.commands().entity(target), &ai, armed, spawn);
        world.flush();
    } else {
        let side = free_fleet_side(world, target)
            .unwrap_or_else(|| panic!("refurbishment: no fleet slot for {target:?}"));
        // A fleet ship belongs to no cell: it travels with the player, and
        // the save keeps it in the player's fleet record.
        world
            .entity_mut(target)
            .remove::<ChildOf>()
            .insert((Allegiance::Player, Name::new(OWNED_SHIP_NAME)));
        join_fleet(world, target, leader, side, None);
    }
}

#[cfg(test)]
mod tests {
    use nova_lang::ast::SlashId;

    use super::*;

    fn fit(parts: &[(&str, u32)]) -> RefurbishmentFit {
        RefurbishmentFit {
            work: BTreeMap::new(),
            systems: BTreeSet::new(),
            parts: parts
                .iter()
                .map(|&(id, count)| (ItemDesignId::from(id), count))
                .collect(),
        }
    }

    /// The base game's commissioning parts.
    fn consts() -> RefurbishmentConsts {
        RefurbishmentConsts {
            ship_min_units: 10,
            ship_basket: ["base/Frame", "base/Panel", "base/Mechanism", "base/Nozzle"]
                .map(SlashId::new)
                .to_vec(),
            station_part: SlashId::new("base/Frame"),
            span: Default::default(),
        }
    }

    #[test]
    fn work_time_grows_with_required_units_not_item_types() {
        let one = fit(&[("base/Frame", 1)]);
        let small = fit(&[("base/HullPlate", 3)]);
        let large = fit(&[("base/HullPlate", 12)]);
        assert_eq!(one.seconds(), 3.0, "a commission part alone");
        assert_eq!(small.seconds(), 9.0);
        assert_eq!(large.seconds(), 36.0, "one item type, four times the units");
    }

    fn commissioned(parts: &[(&str, u32)], station: bool) -> Vec<(String, u32)> {
        let mut parts = fit(parts).parts;
        commission(&mut parts, station, &consts());
        parts
            .into_iter()
            .map(|(id, count)| (id.as_str().to_owned(), count))
            .collect()
    }

    fn named(parts: &[(&str, u32)]) -> Vec<(String, u32)> {
        let mut parts: Vec<_> = parts
            .iter()
            .map(|&(id, count)| (id.to_owned(), count))
            .collect();
        parts.sort();
        parts
    }

    #[test]
    fn a_ship_tops_up_to_ten_units_and_a_station_takes_one_frame_only_when_intact() {
        assert_eq!(
            commissioned(&[], false),
            named(&[
                ("base/Frame", 3),
                ("base/Panel", 3),
                ("base/Mechanism", 2),
                ("base/Nozzle", 2)
            ]),
            "an intact ship takes the whole basket"
        );
        assert_eq!(
            commissioned(&[("base/HullPlate", 2), ("base/Panel", 1)], false),
            named(&[
                ("base/HullPlate", 2),
                ("base/Frame", 2),
                ("base/Panel", 3),
                ("base/Mechanism", 2),
                ("base/Nozzle", 1)
            ]),
            "a small repair keeps every real part and tops up the rest"
        );
        assert_eq!(
            commissioned(&[("base/HullPlate", 12)], false),
            named(&[("base/HullPlate", 12)]),
            "a large repair is charged as it is"
        );
        assert_eq!(commissioned(&[], true), named(&[("base/Frame", 1)]));
        assert_eq!(
            commissioned(&[("base/Mechanism", 2)], true),
            named(&[("base/Mechanism", 2)]),
            "a station is charged its real work alone"
        );
    }
}
