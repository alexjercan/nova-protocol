//! Minimum-fit restoration of an existing authored hull. The world owns the
//! dock, payment and lifetime transaction; this module owns section writes.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use super::{
    spaceship::{insert_ai_directives, spawn_design_section, SpaceshipController},
    station::{station_ai, station_capabilities, station_type_name},
    switch::{free_fleet_side, join_fleet},
};

/// Refurbishment's interface to the world transaction.
pub mod prelude {
    pub use super::{
        plan_refurbishment_fit, restore_refurbished_hull, RefurbishmentFit,
        RefurbishmentSectionType, OWNED_SHIP_NAME, REFURBISHMENT_SECONDS_PER_UNIT,
        REFURBISHMENT_SHIP_BASKET, REFURBISHMENT_SHIP_MIN_UNITS, REFURBISHMENT_STATION_PART,
    };
}

/// The exact section work and hold debit agreed when refurbishment starts.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct RefurbishmentFit {
    /// A missing section by design ID and a surviving section by design ID and plate count.
    pub work: BTreeMap<String, RefurbishmentSectionType>,
    /// The minimum fit selected, including sound systems with no replacement work.
    pub systems: BTreeSet<String>,
    /// The complete debit, without any credits.
    pub parts: BTreeMap<ItemDesignId, u32>,
}

/// The work a selected section needs.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RefurbishmentSectionType {
    /// Rebuild the missing section at its authored socket for its item recipe.
    Replace,
    /// Fit this many plates on a surviving required system.
    Patch(u32),
}

/// Game seconds of work per required item unit. Three seconds a unit keeps a
/// one-part commission short and makes a heavy rebuild visibly longer.
pub const REFURBISHMENT_SECONDS_PER_UNIT: f64 = 3.0;

/// The fewest item units a ship's refurbishment takes. A ship whose real
/// patches and replacements come to fewer is topped up from
/// [`REFURBISHMENT_SHIP_BASKET`]; a larger repair is charged as it is.
pub const REFURBISHMENT_SHIP_MIN_UNITS: u32 = 10;

/// The T1 parts that top up a ship's refurbishment, one each in turn. Each
/// is a crafted role ([`ItemRoleType::crafted`]), so the base game keeps a
/// recipe for it, and each comes from carried ore on any ship.
pub const REFURBISHMENT_SHIP_BASKET: [ItemRoleType; 4] = [
    ItemRoleType::Frame,
    ItemRoleType::Panel,
    ItemRoleType::Mechanism,
    ItemRoleType::Nozzle,
];

/// The one part an intact station takes to commission. A station that
/// needs any real work is charged that work alone.
pub const REFURBISHMENT_STATION_PART: ItemRoleType = ItemRoleType::Frame;

/// Add the commissioning parts to the real repair `parts`: a ship tops up
/// to [`REFURBISHMENT_SHIP_MIN_UNITS`] from [`REFURBISHMENT_SHIP_BASKET`],
/// an intact station takes one [`REFURBISHMENT_STATION_PART`].
fn commission(parts: &mut BTreeMap<ItemDesignId, u32>, station: bool) {
    if station {
        if parts.is_empty() {
            parts.insert(REFURBISHMENT_STATION_PART.into(), 1);
        }
        return;
    }
    let units: u32 = parts.values().sum();
    let short = REFURBISHMENT_SHIP_MIN_UNITS.saturating_sub(units) as usize;
    for role in REFURBISHMENT_SHIP_BASKET.iter().cycle().take(short) {
        *parts.entry((*role).into()).or_default() += 1;
    }
}

/// The name a refurbished ship carries in place of its wreck or job name,
/// until the player renames it. A refurbished station takes
/// [`OWNED_STATION_NAME`], as a bought one does.
pub const OWNED_SHIP_NAME: &str = "Owned ship";

impl RefurbishmentFit {
    /// The item units the debit takes: the sum of every required count.
    pub fn units(&self) -> u32 {
        self.parts.values().sum()
    }

    /// Game seconds of work: [`REFURBISHMENT_SECONDS_PER_UNIT`] times
    /// [`Self::units`]. The quote, the live countdown and the saved remainder
    /// all read this one rule. A plan always debits at least one unit, so no
    /// baseline time is needed.
    pub fn seconds(&self) -> f64 {
        REFURBISHMENT_SECONDS_PER_UNIT * f64::from(self.units())
    }
}

#[derive(Clone, Copy)]
struct Part {
    entity: Option<Entity>,
    plates: u32,
}

fn price(items: &GameItems, parts: &BTreeMap<ItemDesignId, u32>) -> u64 {
    parts
        .iter()
        .map(|(id, count)| items.design(id).traded_price().buy_cr(*count))
        .sum()
}

/// Read the live topology and choose a deterministic minimum working fit.
/// Missing optional systems are never path material. A missing structural
/// section can be used only to join a required system to the surviving berth.
/// The final layout must still pass the ordinary socket and berth checks.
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
    let children = root.get::<Children>()?;
    let mut live = BTreeMap::new();
    for child in children.iter() {
        let part = world.entity(child);
        if !part.contains::<SectionMarker>() {
            continue;
        }
        let id = &part.get::<EntityId>()?.0;
        let health = part.get::<Health>()?;
        if !(health.current > 0.0) || part.contains::<IntegrityDisabledMarker>() {
            return None;
        }
        let plates = ((health.max - health.current).max(0.0) / HULL_PLATE_HEALTH).ceil() as u32;
        if live
            .insert(
                id.as_str(),
                Part {
                    entity: Some(child),
                    plates,
                },
            )
            .is_some()
        {
            return None;
        }
        design.get(id)?;
    }
    let sections = &design.0;
    let berth_id = &world.get::<EntityId>(berth)?.0;
    let index = |id: &str| sections.iter().position(|section| section.id == id);
    let start = index(berth_id)?;
    let existing: Vec<_> = sections
        .iter()
        .map(|section| {
            live.get(section.id.as_str()).copied().unwrap_or(Part {
                entity: None,
                plates: 0,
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
    let plate = ItemDesignId::from(ItemRoleType::HullPlate);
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
    let part_recipe = |at: usize| &sections[at].config.base.build.parts;
    let work_cost = |at: usize| match existing[at] {
        Part { entity: None, .. } => price(items, part_recipe(at)),
        Part { plates, .. } => items.design(&plate).traded_price().buy_cr(plates),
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
            match existing[at] {
                Part { entity: None, .. } => {
                    work.insert(id, RefurbishmentSectionType::Replace);
                    for (item, count) in part_recipe(at) {
                        *parts.entry(item.clone()).or_default() += count;
                    }
                }
                Part { plates, .. } if plates > 0 => {
                    work.insert(id, RefurbishmentSectionType::Patch(plates));
                    *parts.entry(plate.clone()).or_default() += plates;
                }
                _ => {}
            }
        }
        // Rank on the whole debit, commissioning included, so a cheap
        // repair topped up to the minimum is weighed as it will be charged.
        commission(&mut parts, station);
        let cost = price(items, &parts);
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
    use super::*;

    fn fit(parts: &[(ItemRoleType, u32)]) -> RefurbishmentFit {
        RefurbishmentFit {
            work: BTreeMap::new(),
            systems: BTreeSet::new(),
            parts: parts
                .iter()
                .map(|(role, count)| (ItemDesignId::from(*role), *count))
                .collect(),
        }
    }

    #[test]
    fn work_time_grows_with_required_units_not_item_types() {
        let one = fit(&[(REFURBISHMENT_STATION_PART, 1)]);
        let small = fit(&[(ItemRoleType::HullPlate, 3)]);
        let large = fit(&[(ItemRoleType::HullPlate, 12)]);
        assert_eq!(one.seconds(), 3.0, "a commission part alone");
        assert_eq!(small.seconds(), 9.0);
        assert_eq!(large.seconds(), 36.0, "one item type, four times the units");
    }

    fn commissioned(parts: &[(ItemRoleType, u32)], station: bool) -> Vec<(&'static str, u32)> {
        let mut parts = fit(parts).parts;
        commission(&mut parts, station);
        ItemRoleType::ALL
            .into_iter()
            .filter_map(|role| Some((role.id(), *parts.get(&ItemDesignId::from(role))?)))
            .collect()
    }

    #[test]
    fn a_ship_tops_up_to_ten_units_and_a_station_takes_one_frame_only_when_intact() {
        assert_eq!(
            commissioned(&[], false),
            [("Frame", 3), ("Panel", 3), ("Mechanism", 2), ("Nozzle", 2)],
            "an intact ship takes the whole basket"
        );
        assert_eq!(
            commissioned(
                &[(ItemRoleType::HullPlate, 2), (ItemRoleType::Panel, 1)],
                false
            ),
            [
                ("HullPlate", 2),
                ("Frame", 2),
                ("Panel", 3),
                ("Mechanism", 2),
                ("Nozzle", 1)
            ],
            "a small repair keeps every real part and tops up the rest"
        );
        assert_eq!(
            commissioned(&[(ItemRoleType::HullPlate, 12)], false),
            [("HullPlate", 12)],
            "a large repair is charged as it is"
        );
        assert_eq!(commissioned(&[], true), [("Frame", 1)]);
        assert_eq!(
            commissioned(&[(ItemRoleType::Mechanism, 2)], true),
            [("Mechanism", 2)],
            "a station is charged its real work alone"
        );
    }
}
