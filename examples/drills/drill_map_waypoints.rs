//! drill_map_waypoints: waypoints set on the Sectors view, flown, changed on
//! the way and cleared, over many sectors.
//!
//! A chart GOTO names a station or a cell the window may not hold. The drill
//! first docks round the stations to have a chart, then picks its marks one
//! after the other in the Map pane and orders Go to, changes its mind on the
//! way, and ends legs with the pane's Stop, with the shell and with the helm.
//! Then it flies short legs to the centres of many cells to their end, and
//! has stations stream in under a leg that is on the way to them. What it is
//! after is a mark in the wrong place, a waypoint that outlives its leg, and
//! a leg that never finds the hull it was meant for.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeSet;

use bevy::prelude::*;
use drill::{
    encounter_range::{body_wearing, park_player, the_player},
    kit, mark, Boot, Drill, DRILL_SEED,
};
use nova_protocol::{nova_interface::pane::InterfacePaneType, prelude::*};
use nova_world::prelude::WorldConfig;

/// Game seconds per real second on a leg.
const WARP: f32 = 6.0;
/// How far short of a cell's centre a leg starts.
const LEG: Meters = Meters(2_500.0);
/// How near its mark a leg has to end, when nothing stands on the mark: the
/// autopilot's 500 m, and room for the hull and its settling.
const NEAR: Meters = Meters(700.0);
/// Map layers the pane is stepped through in one step of the drill.
const LAYERS_A_STEP: i32 = 4;
/// How far from a station a hand-off starts, and where the station streams in.
const AWAY: Meters = Meters(260_000.0);
const CLOSE: Meters = Meters(9_000.0);

/// A mark that is being picked in the pane.
struct Pick {
    station: GeneratedBodyId,
    steps: u32,
    /// Map layers left to go, up or down, once the view is framed.
    layers: Option<i32>,
    pressed: bool,
}

impl Pick {
    fn of(station: GeneratedBodyId) -> Self {
        Self {
            station,
            steps: 0,
            layers: None,
            pressed: false,
        }
    }
}

/// The run's own notes.
#[derive(Resource, Default)]
struct Notes {
    pick: Option<Pick>,
    /// Waypoints set in the pane, and those set over another.
    set: u32,
    changed: u32,
    /// Legs ended by the pane's Stop, the shell and the helm.
    stopped: [u32; 3],
    marks: BTreeSet<String>,
    /// The leg of the moment: its cell, its mark and its steps so far.
    leg: Option<(SectorCoord, Vec3, u32)>,
    /// Marks the autopilot told it had reached.
    reached: Vec<Vec3>,
    legs: u32,
    beside: u32,
    cells: BTreeSet<SectorCoord>,
    flown_m: f64,
    /// How far off its mark the farthest leg ended, in meters.
    farthest: f32,
    /// The hand-off of the moment: the station and its steps so far.
    bound: Option<(GeneratedBodyId, u32)>,
    handed: BTreeSet<String>,
    handoffs: u32,
    faults: Vec<String>,
}

fn main() -> AppExit {
    Drill::new(
        "drill_map_waypoints",
        Boot::OpenWorld {
            seed: DRILL_SEED,
            role: "base/bounty_hunter",
            save: false,
        },
    )
    .setup(|app| {
        app.init_resource::<Notes>();
        app.init_resource::<kit::Round>();
        app.add_observer(
            |done: On<Insert<PlayerAutopilotCompleted>>,
             ships: Query<&PlayerAutopilotCompleted>,
             mut notes: ResMut<Notes>| {
                if let Ok(PlayerAutopilotCompleted {
                    action: AutopilotAction::GotoPos { position },
                }) = ships.get(done.entity)
                {
                    notes.reached.push(*position);
                }
            },
        );
    })
    .act("a guest at the station", 15.0, kit::watch_the_nodes)
    .act("a chart to fly by", 45.0, |world, beat| {
        if beat.every(0.5) {
            kit::tour(world);
        }
    })
    .check("the chart holds stations", |world| {
        let found = world.resource::<Chart>().stations().len();
        kit::claim(found >= 3, format!("{found} stations on the chart"))
    })
    .act("set, changed and stopped", 95.0, |world, beat| {
        if beat.every(0.25) {
            set_and_change(world);
        }
    })
    .enter(stand_amid_the_stations)
    .check("the pane sets each waypoint it is asked for", |world| {
        let notes = world.resource::<Notes>();
        kit::claim(
            notes.set >= 15
                && notes.changed >= 6
                && notes.marks.len() >= 3
                && notes.faults.is_empty(),
            format!(
                "{} waypoints set at {} stations, {} over another, faults {:?}",
                notes.set,
                notes.marks.len(),
                notes.changed,
                notes.faults
            ),
        )
    })
    .check("a stopped leg leaves no waypoint", |world| {
        let [pane, shell, helm] = world.resource::<Notes>().stopped;
        kit::claim(
            pane >= 2 && shell >= 2 && helm >= 2,
            format!("ended {pane} by the pane, {shell} by the shell, {helm} by the helm"),
        )
    })
    .act("cell by cell", 95.0, |world, beat| {
        if beat.every(0.25) {
            fly_a_leg(world);
        }
    })
    .enter(|world| {
        world.resource_mut::<Notes>().faults.clear();
        kit::show(world, PauseStates::Unpaused);
        kit::sh(world, "stop");
        kit::go_to_open_space(world);
        kit::warp(world, WARP);
    })
    .check("a leg ends at the centre of its cell", |world| {
        let chart = world.resource::<Chart>();
        let notes = world.resource::<Notes>();
        let unseen: Vec<String> = notes
            .cells
            .iter()
            .filter(|cell| !chart.has_visited(**cell))
            .map(ToString::to_string)
            .collect();
        kit::claim(
            notes.legs >= 8
                && notes.cells.len() >= 8
                && unseen.is_empty()
                && notes.faults.is_empty(),
            format!(
                "{} legs ended on the mark in {} cells over {:.0} m, {} beside a body on the \
                 mark, the farthest {:.0} m off, not on the chart {unseen:?}, faults {:?}",
                notes.legs,
                notes.cells.len(),
                notes.flown_m,
                notes.beside,
                notes.farthest,
                notes.faults
            ),
        )
    })
    .act("stations that stream in", 60.0, |world, beat| {
        if beat.every(0.25) {
            meet_a_station(world);
        }
    })
    .enter(|world| {
        kit::warp(world, 1.0);
        world.resource_mut::<Notes>().faults.clear();
        world.resource_mut::<Notes>().pick = None;
    })
    .check("a leg is handed to the station it is for", |world| {
        let notes = world.resource::<Notes>();
        kit::claim(
            notes.handoffs >= 3 && notes.handed.len() >= 2 && notes.faults.is_empty(),
            format!(
                "{} hand-offs at {} stations, faults {:?}",
                notes.handoffs,
                notes.handed.len(),
                notes.faults
            ),
        )
    })
    .hold("no leg to fly", 10.0)
    .enter(|world| {
        kit::show(world, PauseStates::Unpaused);
        kit::sh(world, "stop");
    })
    .check("the UI is back to its size", kit::the_nodes_came_back)
    .check("one player ship flies", kit::one_player_flies)
    .run()
}

/// The cell the player ship is in.
fn player_cell(world: &mut World) -> Option<SectorCoord> {
    let at = kit::player_at(world)?;
    let edge = world
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .sector_edge;
    Some(SectorCoord::containing(at, edge))
}

/// Put the player in the middle of the charted stations, on their middle
/// layer: the Sectors view opens on the cells around the player, and a mark
/// far off to the side is out of the picture.
fn stand_amid_the_stations(world: &mut World) {
    kit::go_to_open_space(world);
    let cells: Vec<SectorCoord> = world
        .resource::<Chart>()
        .stations()
        .iter()
        .map(|station| station.id.origin)
        .collect();
    let middle = |axis: fn(&SectorCoord) -> i32| {
        let all = cells.iter().map(axis);
        let (low, high) = (all.clone().min(), all.max());
        (low.unwrap_or_default() + high.unwrap_or_default()) / 2
    };
    let cell = SectorCoord::new(middle(|c| c.x), middle(|c| c.y), middle(|c| c.z));
    let edge = world
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .sector_edge;
    let from = kit::dice_direction(1);
    park_player(
        world,
        Meters3(cell.centre(edge).get() + from * LEG.get()),
        from.any_orthonormal_vector(),
        MetersPerSecond(0.0),
    );
}

fn waypoint(world: &World) -> Option<Waypoint> {
    world.get::<Waypoint>(the_player(world)?).cloned()
}

fn fail(world: &mut World, what: String) {
    mark(world, what.clone());
    world.resource_mut::<Notes>().faults.push(what);
}

/// One step of picking a mark in the pane and ordering Go to. True on the
/// step that pressed Go to.
fn order_goto(world: &mut World) -> bool {
    let Some(mut pick) = world.resource_mut::<Notes>().pick.take() else {
        return false;
    };
    pick.steps += 1;
    let code = world.resource::<Chart>().station_code(&pick.station);
    let mut ordered = false;
    match pick.steps {
        1 => kit::open_pane(world, InterfacePaneType::Map),
        2 => {
            kit::press(world, "MapViewSectors");
        }
        3 => {
            kit::press(world, "MapReframe");
            pick.layers = player_cell(world).map(|here| pick.station.origin.y - here.y);
        }
        // The view shows one layer, the player's at first.
        _ if pick.layers.is_some_and(|left| left != 0) => {
            let left = pick.layers.unwrap_or_default();
            let step = left.clamp(-LAYERS_A_STEP, LAYERS_A_STEP);
            let button = if step < 0 {
                "MapLayerDown"
            } else {
                "MapLayerUp"
            };
            for _ in 0..step.abs() {
                kit::press(world, button);
            }
            pick.layers = Some(left - step);
        }
        _ if !pick.pressed => {
            if let Some(code) = code {
                pick.pressed = kit::press(world, &format!("MapChartMark{code}"));
            }
        }
        _ => {
            ordered = kit::press(world, "MapGoto");
            // The mark was the picked one already, so the press let it go.
            pick.pressed = ordered || pick.steps % 4 != 0;
        }
    }
    if pick.steps > 24 && !ordered {
        fail(world, format!("{} could not be picked", pick.station));
        return false;
    }
    world.resource_mut::<Notes>().pick = Some(pick);
    ordered
}

/// Set a waypoint in the pane, now and then over the one that is flown, and
/// end every third in one of the three ways.
fn set_and_change(world: &mut World) {
    let done = world
        .resource::<Notes>()
        .pick
        .as_ref()
        .is_some_and(|pick| pick.steps >= 100);
    if world.resource::<Notes>().pick.is_none() {
        let set = world.resource::<Notes>().set;
        let flown = waypoint(world).map(|waypoint| waypoint.target);
        let stations: Vec<GeneratedBodyId> = world
            .resource::<Chart>()
            .stations()
            .iter()
            .map(|station| station.id.clone())
            .filter(|id| flown != Some(WaypointTargetType::Station(id.clone())))
            .collect();
        let Some(station) = kit::pick(&stations, set, 1).cloned() else {
            return;
        };
        world.resource_mut::<Notes>().pick = Some(Pick::of(station));
        return;
    }
    if !done {
        let before = waypoint(world).is_some();
        if order_goto(world) {
            let mut notes = world.resource_mut::<Notes>();
            notes.changed += u32::from(before);
            if let Some(pick) = &mut notes.pick {
                // From here the steps are those of reading and ending the leg.
                pick.steps = 100;
            }
        }
        return;
    }
    read_and_end(world);
}

/// After Go to: read the waypoint, fly it a moment, and end it by turns.
fn read_and_end(world: &mut World) {
    let Some(mut pick) = world.resource_mut::<Notes>().pick.take() else {
        return;
    };
    let step = pick.steps - 100;
    pick.steps += 1;
    let set = world.resource::<Notes>().set;
    let way = (set / 3) as usize % 3;
    let ends = set % 3 == 2;
    match step {
        1 => {
            let wanted = WaypointTargetType::Station(pick.station.clone());
            let found = waypoint(world);
            if found.as_ref().map(|waypoint| &waypoint.target) != Some(&wanted) {
                fail(world, format!("asked for {}, got {found:?}", pick.station));
            }
            let id = pick.station.to_string();
            let seen = world
                .resource::<kit::Round>()
                .stops
                .get(&id)
                .map(|stop| stop.at);
            // Where the round saw it stand is where the leg has to go.
            if let (Some(waypoint), Some(seen)) = (found, seen) {
                let off = Meters3::from_engine(waypoint.mark).distance(seen);
                if off.get() > 1_000.0 {
                    fail(world, format!("the mark of {id} is {:.0} m off", off.get()));
                }
            }
            world.resource_mut::<Notes>().marks.insert(id);
        }
        2 if !ends => {
            world.resource_mut::<Notes>().set += 1;
            return;
        }
        2 => match way {
            0 => {
                kit::press(world, "MapCancel");
            }
            1 => {
                kit::show(world, PauseStates::Unpaused);
                kit::sh(world, "stop");
            }
            _ => {
                kit::show(world, PauseStates::Unpaused);
                kit::hold(world, "main_drive");
            }
        },
        5.. => {
            kit::release(world, "main_drive");
            if let Some(left) = waypoint(world) {
                fail(world, format!("ended way {way}, still flies {left:?}"));
            }
            let mut notes = world.resource_mut::<Notes>();
            notes.stopped[way] += 1;
            notes.set += 1;
            return;
        }
        _ => {}
    }
    world.resource_mut::<Notes>().pick = Some(pick);
}

/// One leg after the other: from short of the next cell's centre to its end.
/// The pane picks a cell by a click in its picture only, so the drill puts on
/// the ship what Go to on a cell does.
fn fly_a_leg(world: &mut World) {
    let (Some(player), Some(at)) = (the_player(world), kit::player_at(world)) else {
        return;
    };
    let edge = world
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .sector_edge;
    let Some((cell, goal, steps)) = world.resource::<Notes>().leg else {
        let n = world.resource::<Notes>().legs + world.resource::<Notes>().beside;
        let here = SectorCoord::containing(at, edge);
        // Up a stair of cells, so no two legs share one.
        let cell = match n % 3 {
            0 => here.offset(1, 0, 0),
            1 => here.offset(0, 0, 1),
            _ => here.offset(0, 1, 0),
        };
        let centre = cell.centre(edge);
        let from = kit::dice_direction(n);
        park_player(
            world,
            Meters3(centre.get() + from * LEG.get()),
            from.any_orthonormal_vector(),
            MetersPerSecond(0.0),
        );
        let goal = centre.to_engine();
        world.entity_mut(player).insert((
            Waypoint {
                target: WaypointTargetType::Sector(cell),
                mark: goal,
            },
            Autopilot::engage(AutopilotAction::GotoPos { position: goal }),
        ));
        world.resource_mut::<Notes>().leg = Some((cell, goal, 0));
        return;
    };
    if waypoint(world).is_some() && steps < 64 {
        world.resource_mut::<Notes>().leg = Some((cell, goal, steps + 1));
        return;
    }
    let off = at.distance(Meters3::from_engine(goal)).get();
    let told = world.resource::<Notes>().reached.contains(&goal);
    let mut fault = None;
    {
        let mut notes = world.resource_mut::<Notes>();
        notes.leg = None;
        notes.farthest = notes.farthest.max(off);
        if !told {
            notes.beside += 1;
            fault = Some(format!("the leg to {cell} ended {off:.0} m off its mark"));
        } else if off <= NEAR.get() {
            notes.legs += 1;
            notes.cells.insert(cell);
            notes.flown_m += f64::from(LEG.get() - off);
        } else {
            notes.beside += 1;
        }
    }
    if let Some(fault) = fault {
        kit::sh(world, "stop");
        fail(world, fault);
    }
}

/// Order a leg to a station that is out of the window, then come close
/// enough for it to stream in.
fn meet_a_station(world: &mut World) {
    let Some((station, steps)) = world.resource::<Notes>().bound.clone() else {
        let done = world.resource::<Notes>().handoffs;
        let known: Vec<GeneratedBodyId> = world
            .resource::<Chart>()
            .stations()
            .iter()
            .map(|station| station.id.clone())
            .collect();
        let Some(id) = known.get(done as usize % known.len().max(1)).cloned() else {
            return;
        };
        let stop = world
            .resource::<kit::Round>()
            .stops
            .get(&id.to_string())
            .map(|stop| stop.at);
        let Some(at) = stop else {
            return;
        };
        kit::show(world, PauseStates::Unpaused);
        kit::sh(world, "stop");
        let away = Meters3(at.get() + Vec3::Y * AWAY.get());
        park_player(world, away, Vec3::Y, MetersPerSecond(0.0));
        world.resource_mut::<Notes>().bound = Some((id, 0));
        return;
    };
    let live = body_wearing(world, &station);
    if steps == 0 {
        // The window has to let go of the station first.
        if live.is_none() {
            let mut notes = world.resource_mut::<Notes>();
            notes.bound = Some((station.clone(), 1));
            notes.pick = Some(Pick::of(station));
        }
        return;
    }
    if world.resource::<Notes>().pick.is_some() {
        if order_goto(world) {
            world.resource_mut::<Notes>().pick = None;
            world.resource_mut::<Notes>().bound = Some((station, 2));
        }
        return;
    }
    let (Some(player), Some(at)) = (the_player(world), waypoint(world)) else {
        if steps > 3 {
            fail(world, format!("the waypoint to {station} is lost"));
            world.resource_mut::<Notes>().bound = None;
        } else {
            world.resource_mut::<Notes>().bound = Some((station, steps + 1));
        }
        return;
    };
    let flown = world.get::<Autopilot>(player).map(|pilot| pilot.action);
    if steps == 4 {
        let blind =
            matches!(flown, Some(AutopilotAction::GotoPos { position }) if position == at.mark);
        if !blind {
            fail(world, format!("the leg to a frozen {station} is {flown:?}"));
        }
        kit::show(world, PauseStates::Unpaused);
        let near = Meters3(Meters3::from_engine(at.mark).get() + Vec3::Y * CLOSE.get());
        park_player(world, near, Vec3::NEG_Y, MetersPerSecond(0.0));
    }
    if steps > 4 {
        let lock = world.get::<TravelLock>(player).and_then(|lock| lock.0);
        let handed = live.is_some()
            && matches!(flown, Some(AutopilotAction::Goto { target }) if Some(target) == live)
            && lock == live;
        if handed {
            let mut notes = world.resource_mut::<Notes>();
            notes.handoffs += 1;
            notes.handed.insert(station.to_string());
            notes.bound = None;
            return;
        }
        if steps > 60 {
            fail(
                world,
                format!("{station} (live {live:?}) is not flown to: {flown:?}, lock {lock:?}"),
            );
            world.resource_mut::<Notes>().bound = None;
            return;
        }
    }
    world.resource_mut::<Notes>().bound = Some((station, steps + 1));
}
