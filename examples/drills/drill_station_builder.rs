//! drill_station_builder: a station the player owns, built out, shot up,
//! mended and stripped back.
//!
//! The player buys the station it is docked at and takes its helm by the
//! Stations pane's Switch, so the refit verbs work on the station's own hull.
//! Sections go on one by one, each for its recipe out of the station's stock.
//! Spare ones are shot off, struck from the design and put back on the same
//! socket, then everything comes off again for its parts. At the end the
//! player takes its ship back and has its blocks rebuilt from the shelf.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Boot, Drill, DRILL_SEED};
use nova_protocol::{
    nova_interface::{
        deals::prelude::{ShipSwitchCommand, StationBuyCommand},
        hull::prelude::{run_section_rebuild, LostSectionRemoveCommand, SectionDeleteCommand},
    },
    prelude::*,
};

/// Enough for any station.
const PURSE: u32 = 2_000_000_000;
/// What goes on, one after the other. No drive: a station takes none.
const PARTS: [&str; 10] = [
    "base/light_hull_section",
    "base/pdc_kinetic_turret_section",
    "base/reinforced_hull_section",
    "base/cargo_hull_section",
    "base/truss_hull_section",
    "base/basic_controller_section",
    "base/tank_hull_section",
    "base/solar_panel_section",
    "base/pdc_twin_kinetic_turret_section",
    "base/docking_port_section",
];
const DRIVE: &str = "base/basic_thruster_section";
/// What any one of [`PARTS`] is built from, and more.
const LOT: [(&str, u32); 8] = [
    ("base/Frame", 4),
    ("base/Panel", 6),
    ("base/ArmorPlate", 4),
    ("base/Circuit", 4),
    ("base/Mechanism", 4),
    ("base/Capacitor", 4),
    ("base/Composite", 4),
    ("base/Nozzle", 4),
];
/// Sockets one step tries for a part: each try plans the whole refit.
const TRIES: usize = 16;
/// Sections shot off and mended in one round.
const ROUND: f32 = 3.0;

/// One section the drill put on.
#[derive(Clone)]
struct Mounted {
    id: String,
    part: &'static str,
    host: String,
    socket: String,
}

/// The work of the builders.
#[derive(Resource, Default)]
struct Site {
    station: Option<Entity>,
    ship: Option<Entity>,
    /// The design before the first add.
    first: BTreeSet<String>,
    on: Vec<Mounted>,
    parts: BTreeSet<&'static str>,
    /// The parts that found no socket on a whole lap round the hull.
    placeless: BTreeSet<&'static str>,
    next: usize,
    cursor: usize,
    adds: u32,
    drives_refused: u32,
    /// The section that is off for the moment.
    off: Option<Mounted>,
    shot: u32,
    struck: u32,
    mended: u32,
    /// The part that is coming off, and what came back in all.
    coming: Option<&'static str>,
    removed: u32,
    came_back: u32,
    /// The ship's block that is off, and the balances before its rebuild.
    rebuilt: u32,
    faults: Vec<String>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_station_builder",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/military",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Site>();
    })
    .act("a guest at the station", 15.0, kit::watch_the_nodes)
    .enter(kit::know_everything)
    .act("a station of its own", 25.0, |world, beat| {
        if beat.every(0.5) {
            take_the_station(world);
        }
    })
    .check("the helm moves to the station", |world| {
        let player = the_player(world);
        let site = world.resource::<Site>();
        let owned = player.is_some_and(|player| {
            world.get::<StationMarker>(player).is_some()
                && world.get::<OwnedStationMarker>(player).is_some()
        });
        let left = site.ship.is_some_and(|ship| {
            world.get::<PlayerSpaceshipMarker>(ship).is_none()
                && world.get::<DockedShip>(ship).is_some()
        });
        kit::claim(
            owned && left && player == site.station,
            format!("at the helm of a station {owned}, the ship left at its dock {left}"),
        )
    })
    .act("built out", 75.0, |world, beat| {
        if beat.every(0.6) {
            build_one(world);
        }
        if beat.every(10.0) {
            ask_for_a_drive(world);
        }
    })
    .enter(|world| {
        let first = design_ids(world);
        world.resource_mut::<Site>().first = first;
    })
    .check("every kind of part goes on for its recipe", |world| {
        let site = world.resource::<Site>();
        let read = format!(
            "{} sections of {} kinds {:?}, faults {:?}",
            site.adds,
            site.parts.len(),
            site.parts,
            site.faults
        );
        kit::claim(
            site.adds >= 30 && site.parts.len() >= 8 && site.faults.is_empty(),
            read,
        )
    })
    .check("a station takes no drive", |world| {
        let refused = world.resource::<Site>().drives_refused;
        let drives = the_player(world)
            .and_then(|player| world.get::<ShipDesignSections>(player))
            .map_or(0, |design| {
                design
                    .0
                    .iter()
                    .filter(|section| section.config.base.id == DRIVE)
                    .count()
            });
        kit::claim(
            refused >= 7 && drives == 0,
            format!("{refused} drives refused, {drives} on the hull"),
        )
    })
    .check("the built hull is its design", agree)
    .act("shot and mended", 75.0, |world, beat| {
        if beat.every(ROUND) {
            shoot_one_off(world, beat.count(ROUND));
        }
        if kit::moment(beat, ROUND, 1.0) {
            strike_it(world);
        }
        if kit::moment(beat, ROUND, 2.0) {
            mend_it(world);
        }
    })
    .check("each lost section goes back on its socket", |world| {
        let site = world.resource::<Site>();
        let (shot, struck, mended) = (site.shot, site.struck, site.mended);
        let faults = site.faults.clone();
        let hull = agree(world);
        kit::claim(
            shot >= 20 && struck == shot && mended == shot && faults.is_empty() && hull.is_ok(),
            format!("{shot} shot, {struck} struck, {mended} mended, {hull:?}, faults {faults:?}"),
        )
    })
    .act("stripped back", 50.0, |world, beat| {
        if beat.every(0.5) {
            strip_one(world);
        }
    })
    .check("the station is what it was, and the parts paid", |world| {
        let now = design_ids(world);
        let site = world.resource::<Site>();
        let read = format!(
            "{} sections of {} at first, {} taken off, {} parts back, faults {:?}",
            now.len(),
            site.first.len(),
            site.removed,
            site.came_back,
            site.faults
        );
        let ok = now == site.first
            && site.removed == site.adds
            && site.came_back >= site.removed
            && site.faults.is_empty();
        kit::claim(ok, read)
    })
    .act("back in the ship", 10.0, |world, beat| {
        let (station, ship) = {
            let site = world.resource::<Site>();
            (site.station, site.ship)
        };
        if let (true, Some(target)) = (beat.every(1.0), ship) {
            if the_player(world) == station {
                world.write_message(ShipSwitchCommand { target });
            }
        }
    })
    .check("the ship takes the helm back", |world| {
        let player = the_player(world);
        let site = world.resource::<Site>();
        let kept = site
            .station
            .is_some_and(|station| world.get::<OwnedStationMarker>(station).is_some());
        kit::claim(
            player.is_some() && player == site.ship && kept,
            format!(
                "ship at the helm {}, station kept {kept}",
                player == site.ship
            ),
        )
    })
    .act("the ship rebuilt from the shelf", 60.0, |world, beat| {
        if beat.every(ROUND) {
            shoot_a_block(world, beat.count(ROUND));
        }
        if kit::moment(beat, ROUND, 1.5) {
            rebuild_from_the_shelf(world);
        }
    })
    .enter(|world| world.resource_mut::<Site>().faults.clear())
    .check("a rebuild buys its parts from the station", |world| {
        let site = world.resource::<Site>();
        let read = format!("{} blocks rebuilt, faults {:?}", site.rebuilt, site.faults);
        kit::claim(site.rebuilt >= 15 && site.faults.is_empty(), read)
    })
    .check("the ship is its design again", agree)
    .hold("nothing to build", 10.0)
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// Buy the docked station, then take its helm. One step a call.
fn take_the_station(world: &mut World) {
    if world
        .resource::<Site>()
        .station
        .is_some_and(|station| the_player(world) == Some(station))
    {
        return;
    }
    let Some((station, name)) = kit::docked_at(world) else {
        kit::dock_at_the_nearest_station(world);
        return;
    };
    if world.get::<OwnedStationMarker>(station).is_some() {
        let ship = the_player(world);
        let mut site = world.resource_mut::<Site>();
        site.station = Some(station);
        site.ship = ship;
        world.write_message(ShipSwitchCommand { target: station });
        mark(world, format!("to the helm of {name}"));
        return;
    }
    if let Some(civilization) = kit::civilization_of(world, station) {
        if kit::relation_of(world, civilization) != RelationType::Ally {
            kit::set_relation(world, civilization, RelationType::Ally);
            return;
        }
    }
    kit::set_credits(world, PURSE);
    world.write_message(StationBuyCommand);
}

fn design_ids(world: &World) -> BTreeSet<String> {
    the_player(world)
        .and_then(|player| world.get::<ShipDesignSections>(player))
        .map(|design| design.0.iter().map(|section| section.id.clone()).collect())
        .unwrap_or_default()
}

/// The live hull at the helm is its design, all in one piece.
fn agree(world: &mut World) -> Result<String, String> {
    let Some(player) = the_player(world) else {
        return Err("no hull at the helm".to_string());
    };
    let live: BTreeSet<String> = kit::section_ids(world).into_iter().collect();
    let design = design_ids(world);
    let (sections, joined) = kit::joined_sections(world, player);
    kit::claim(
        !live.is_empty() && live == design && sections == joined,
        format!(
            "{} live of {} designed, {joined} of {sections} joined",
            live.len(),
            design.len()
        ),
    )
}

/// What the recipe of `part` takes, by item.
fn recipe_of(world: &World, part: &str) -> BTreeMap<ItemDesignId, u32> {
    let mut takes = BTreeMap::new();
    if let Some(recipe) = world.resource::<GameRecipes>().section_recipe(part) {
        for (item, count) in &recipe.inputs {
            *takes.entry(item.clone()).or_default() += count;
        }
    }
    takes
}

fn stock_of(world: &World, hull: Entity) -> BTreeMap<ItemDesignId, u32> {
    world
        .get::<ShipInventory>(hull)
        .map(|hold| {
            hold.stacks()
                .map(|(item, count)| (item.clone(), count))
                .collect()
        })
        .unwrap_or_default()
}

/// What `before` has more of than `after`.
fn gone(
    before: &BTreeMap<ItemDesignId, u32>,
    after: &BTreeMap<ItemDesignId, u32>,
) -> BTreeMap<ItemDesignId, u32> {
    before
        .iter()
        .filter_map(|(item, had)| {
            let left = after.get(item).copied().unwrap_or(0);
            (*had > left).then(|| (item.clone(), had - left))
        })
        .collect()
}

/// Mount `part` and hold what it cost to its recipe.
fn mount(world: &mut World, host: &str, socket: &str, part: &'static str) -> Option<String> {
    let helm = the_player(world)?;
    let before = stock_of(world, helm);
    let purse = kit::purse(world);
    let id = kit::mount_part(world, host, socket, part).ok()?;
    let paid = gone(&before, &stock_of(world, helm));
    let due = recipe_of(world, part);
    if paid != due || kit::purse(world) != purse {
        let fault = format!("{part}: paid {paid:?} of {due:?}, purse {purse} moved");
        world.resource_mut::<Site>().faults.push(fault);
    }
    Some(id)
}

/// Put the next part on the first socket that takes it.
fn build_one(world: &mut World) {
    let (part, cursor) = {
        let mut site = world.resource_mut::<Site>();
        if site.placeless.len() == PARTS.len() {
            return;
        }
        while site.placeless.contains(PARTS[site.next % PARTS.len()]) {
            site.next += 1;
        }
        (PARTS[site.next % PARTS.len()], site.cursor)
    };
    let sockets: Vec<(String, String)> = the_player(world)
        .and_then(|player| world.get::<ShipDesignSections>(player))
        .into_iter()
        .flat_map(|design| &design.0)
        .flat_map(|section| {
            section
                .config
                .base
                .link_points
                .iter()
                .map(|point| (section.id.clone(), point.id.clone()))
        })
        .collect();
    if sockets.is_empty() {
        return;
    }
    kit::load_the_hold(world, &LOT);
    for tried in 0..TRIES {
        let (host, socket) = sockets[(cursor + tried) % sockets.len()].clone();
        let Some(id) = mount(world, &host, &socket, part) else {
            continue;
        };
        let mut site = world.resource_mut::<Site>();
        site.adds += 1;
        site.next += 1;
        site.cursor = cursor + tried + 1;
        site.parts.insert(part);
        site.on.push(Mounted {
            id,
            part,
            host,
            socket,
        });
        return;
    }
    // Give a part one lap round the hull, then go on without it.
    let mut site = world.resource_mut::<Site>();
    site.cursor += TRIES;
    if site.cursor / sockets.len() != cursor / sockets.len() {
        site.next += 1;
        site.placeless.insert(part);
        mark(world, format!("no socket takes {part}"));
    }
}

/// Ask for a drive on every socket of the last section that went on.
fn ask_for_a_drive(world: &mut World) {
    let last = world
        .resource::<Site>()
        .on
        .last()
        .map(|mounted| (mounted.host.clone(), mounted.socket.clone()))
        .or_else(|| {
            let id = kit::section_ids(world).first()?.clone();
            Some((id, "positive_y".to_string()))
        });
    let Some((host, socket)) = last else {
        return;
    };
    kit::load_the_hold(world, &LOT);
    match kit::mount_part(world, &host, &socket, DRIVE) {
        Ok(id) => mark(world, format!("the station took the drive {id}")),
        Err(why) if why.contains("NoDrive") => {
            world.resource_mut::<Site>().drives_refused += 1;
        }
        Err(why) => mark(world, format!("no drive for another reason: {why}")),
    }
}

/// Shoot off one of the drill's sections that nothing hangs on.
fn shoot_one_off(world: &mut World, round: u32) {
    let Some(player) = the_player(world) else {
        return;
    };
    let spare = kit::spare_sections(world, player);
    let mounted = world.resource::<Site>().on.clone();
    let hosts: BTreeSet<&str> = mounted.iter().map(|one| one.host.as_str()).collect();
    let loose: Vec<(Mounted, Entity)> = mounted
        .iter()
        .filter(|one| !hosts.contains(one.id.as_str()))
        .filter_map(|one| {
            let section = kit::own_section(world, &one.id)?;
            spare.contains(&section).then(|| (one.clone(), section))
        })
        .collect();
    let Some((lost, section)) = kit::pick(&loose, round, 0).cloned() else {
        return;
    };
    kit::kill(world, section);
    let mut site = world.resource_mut::<Site>();
    site.shot += 1;
    site.on.retain(|one| one.id != lost.id);
    site.off = Some(lost);
}

/// A lost section holds its socket until it is struck from the design.
fn strike_it(world: &mut World) {
    let Some(section) = world
        .resource::<Site>()
        .off
        .as_ref()
        .map(|off| off.id.clone())
    else {
        return;
    };
    if kit::own_section(world, &section).is_some() {
        let fault = format!("{section} still stands");
        world.resource_mut::<Site>().faults.push(fault);
        return;
    }
    world.write_message(LostSectionRemoveCommand { section });
    world.resource_mut::<Site>().struck += 1;
}

fn mend_it(world: &mut World) {
    let Some(off) = world.resource_mut::<Site>().off.take() else {
        return;
    };
    kit::load_the_hold(world, &LOT);
    match mount(world, &off.host, &off.socket, off.part) {
        Some(id) => {
            let mut site = world.resource_mut::<Site>();
            site.mended += 1;
            site.on.push(Mounted { id, ..off });
        }
        None => {
            let fault = format!("{} does not go back on {}", off.part, off.host);
            world.resource_mut::<Site>().faults.push(fault);
        }
    }
}

/// Take the last section off, and read what the one before gave back.
fn strip_one(world: &mut World) {
    let Some(player) = the_player(world) else {
        return;
    };
    if let Some(part) = world.resource_mut::<Site>().coming.take() {
        let back = stock_of(world, player);
        let due = recipe_of(world, part);
        // The strip rule gives back a share of the recipe, never more.
        let more = back
            .iter()
            .any(|(item, count)| *count > due.get(item).copied().unwrap_or(0));
        let mut site = world.resource_mut::<Site>();
        site.came_back += back.values().sum::<u32>();
        if more {
            site.faults
                .push(format!("{part}: {back:?} back of {due:?}"));
        }
    }
    let Some(last) = world.resource_mut::<Site>().on.pop() else {
        return;
    };
    let Some(target) = kit::own_section(world, &last.id) else {
        let fault = format!("{} was not on the hull", last.id);
        world.resource_mut::<Site>().faults.push(fault);
        return;
    };
    kit::load_the_hold(world, &[]);
    world.write_message(SectionDeleteCommand { target });
    let mut site = world.resource_mut::<Site>();
    site.coming = Some(last.part);
    site.removed += 1;
}

/// Shoot off a spare hull block of a kind the station builds.
fn shoot_a_block(world: &mut World, round: u32) {
    let Some(player) = the_player(world) else {
        return;
    };
    let builds: Vec<String> = world
        .resource::<Site>()
        .station
        .and_then(|station| world.get::<StationBuilds>(station))
        .map(|builds| builds.0.clone())
        .unwrap_or_default();
    let blocks: BTreeSet<String> = world
        .get::<ShipDesignSections>(player)
        .into_iter()
        .flat_map(|design| &design.0)
        .filter(|section| {
            matches!(section.config.kind, SectionKind::Hull(_))
                && builds.contains(&section.config.base.id)
        })
        .map(|section| section.id.clone())
        .collect();
    let spare: Vec<Entity> = kit::spare_sections(world, player)
        .into_iter()
        .filter(|section| {
            world
                .get::<EntityId>(*section)
                .is_some_and(|id| blocks.contains(&id.0))
        })
        .collect();
    if let Some(block) = kit::pick(&spare, round, 1) {
        kit::kill(world, *block);
    }
}

/// Rebuild every lost block with an empty hold, so the station sells all of
/// its parts: what leaves the shelf is the recipe, and what leaves the purse
/// is in the station's balance.
fn rebuild_from_the_shelf(world: &mut World) {
    let (Some(player), Some(station)) = (the_player(world), world.resource::<Site>().station)
    else {
        return;
    };
    let live = kit::section_ids(world);
    let lost: Vec<(String, String)> = world
        .get::<ShipDesignSections>(player)
        .into_iter()
        .flat_map(|design| &design.0)
        .filter(|section| !live.contains(&section.id))
        .map(|section| (section.id.clone(), section.config.base.id.clone()))
        .collect();
    for (id, part) in lost {
        kit::load_the_hold(world, &[]);
        kit::set_credits(world, 1_000_000);
        let items = world.resource::<GameItems>().clone();
        if let Some(mut shelf) = world.get_mut::<ShipInventory>(station) {
            let capacity = shelf.capacity_g();
            *shelf = ShipInventory::restore(&items, capacity, []);
            for (item, count) in LOT {
                shelf.add(&items, &ItemDesignId::from(item), count);
            }
        }
        let balance = |world: &World| {
            world
                .get::<ShipCredits>(station)
                .map_or(0, |credits| u64::from(credits.0))
        };
        let shelf = stock_of(world, station);
        let (own, theirs) = (u64::from(kit::purse(world)), balance(world));
        let done = run_section_rebuild(world, &id);
        world.flush();
        let sold = gone(&shelf, &stock_of(world, station));
        let due = recipe_of(world, &part);
        let (own_now, theirs_now) = (u64::from(kit::purse(world)), balance(world));
        let right = done == Ok("rebuilt")
            && sold == due
            && own_now < own
            && own + theirs == own_now + theirs_now;
        let mut site = world.resource_mut::<Site>();
        if right {
            site.rebuilt += 1;
        } else {
            site.faults.push(format!(
                "{id}: {done:?}, {sold:?} of {due:?}, own {own} to {own_now}, \
                 theirs {theirs} to {theirs_now}"
            ));
        }
    }
}
