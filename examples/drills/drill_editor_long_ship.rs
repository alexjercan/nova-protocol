//! drill_editor_long_ship: a ship of over 100 sections, built by hand.
//!
//! The parts are taken out of the gallery by keyboard and clicked onto the
//! hull one at a time, with the pointer, as a builder does. The whole build is
//! then undone and redone step by step and compared at every length, sections
//! are cut and brought back, the mod is saved, closed and opened from disk
//! twice, and the ship is flown twice. What it is after is a history that
//! loses a step, a file that loses a section, and a hull that does not fly as
//! it was drawn.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_protocol::prelude::*;

const CONTROLLER: &str = "base/basic_controller_section";
const THRUSTER: &str = "base/basic_thruster_section";
const TURRET: &str = "base/pdc_kinetic_turret_section";
/// The parts, in the order they go on, and how many of each.
const PARTS: [(&str, u32); 6] = [
    ("base/reinforced_hull_section", 36),
    ("base/light_hull_section", 25),
    ("base/tank_hull_section", 18),
    ("base/cargo_hull_section", 18),
    (THRUSTER, 5),
    (TURRET, 5),
];
/// Sections the finished ship has: the founding controller and the parts.
const WHOLE: usize = 108;
/// Cells of the hull block along X, Y and Z, from the controller on.
const BLOCK: IVec3 = IVec3::new(7, 2, 7);
/// The faces the Iso view looks at.
const SEEN_FACES: [Vec3; 3] = [Vec3::X, Vec3::Y, Vec3::Z];
/// Frames an aim gets to be solved before the next face is tried.
const AIM_FRAMES: u32 = 12;
/// Real seconds a gesture may take before it is started again.
const PATIENCE: f32 = 6.0;
/// Round trips to disk, and flights.
const ROUND_TRIPS: u32 = 2;
const FLIGHTS: u32 = 2;

/// One gesture of the builder.
#[derive(Clone, Debug)]
enum Task {
    /// Press the button until it is there to be pressed.
    Press(&'static str),
    /// Take a part out of the gallery.
    Arm(&'static str),
    /// Click empty space with the first part.
    Found,
    /// Click the part in hand onto the hull.
    Place(&'static str),
    /// Put the part down.
    PutDown,
}

/// The builder at work: what is left to do and where it stands.
#[derive(Resource, Default)]
struct Builder {
    tasks: VecDeque<Task>,
    stage: u32,
    frames: u32,
    waited: f32,
    /// Faces passed over since the last part went on.
    skipped: usize,
    /// Sections the ship had when the click went down.
    before: usize,
    restarts: u32,
    refused: u32,
    placed: u32,
    /// The ship at each length it had, by count of sections.
    lengths: BTreeMap<usize, Vec<EditorSection>>,
    ship_id: String,
}

/// What the later acts counted.
#[derive(Resource, Default)]
struct Trials {
    undone: u32,
    redone: u32,
    compared: u32,
    passes: u32,
    back: bool,
    cuts: u32,
    cut: Option<(String, Vec<EditorSection>)>,
    step: u32,
    waited: f32,
    trips: u32,
    trip_sizes: Vec<usize>,
    flights: u32,
    flown: Vec<BTreeMap<String, u32>>,
    from: Option<Meters3>,
    moved: Vec<f32>,
    wrong: Vec<String>,
}

fn main() -> AppExit {
    Drill::new("drill_editor_long_ship", Boot::Menu)
        .setup(|app| {
            app.init_resource::<Builder>();
            app.init_resource::<Trials>();
            app.insert_resource(EditorOpensScratch);
        })
        .act("open the editor", 10.0, |world, beat| {
            if beat.every(0.5) && kit::on_the_menu(world) {
                kit::press(world, "Sandbox Button");
            }
        })
        .act("build the ship", 150.0, build)
        .enter(plan_the_build)
        .check("the ship has every part of the plan", |world| {
            let builder = world.resource::<Builder>();
            let read = format!(
                "{} parts clicked on, {} sections, {} faces refused, {} gestures begun again, \
                 {} left to do",
                builder.placed,
                ship_now(world).len(),
                builder.refused,
                builder.restarts,
                builder.tasks.len()
            );
            kit::claim(
                counts(&ship_now(world)) == planned() && builder.tasks.is_empty(),
                read,
            )
        })
        .check("no two sections share a place or an id", |world| {
            let ship = ship_now(world);
            let ids: BTreeSet<&str> = ship.iter().map(|part| part.id.as_str()).collect();
            let places: BTreeSet<[i32; 3]> = ship.iter().map(place_key).collect();
            let read = format!(
                "{} sections, {} ids, {} places",
                ship.len(),
                ids.len(),
                places.len()
            );
            kit::claim(
                ship.len() == WHOLE && ids.len() == ship.len() && places.len() == ship.len(),
                read,
            )
        })
        .act("undo and redo the whole build", 50.0, |world, beat| {
            if beat.every(0.08) {
                walk_the_history(world);
            }
        })
        .check("each step back and forward gave the ship it had", |world| {
            let trials = world.resource::<Trials>();
            let read = format!(
                "{} undone, {} redone, {} ships compared, {} whole passes; wrong: {:?}",
                trials.undone, trials.redone, trials.compared, trials.passes, trials.wrong
            );
            kit::claim(
                trials.wrong.is_empty() && trials.passes >= 1 && trials.compared as usize >= WHOLE,
                read,
            )
        })
        .act("cut sections and take it back", 25.0, |world, beat| {
            if beat.every(0.15) {
                cut_and_mend(world);
            }
        })
        .enter(redo_the_rest)
        .check("a cut takes one section, and undo returns it", |world| {
            let trials = world.resource::<Trials>();
            let read = format!("{} cuts; wrong: {:?}", trials.cuts, trials.wrong);
            kit::claim(trials.wrong.is_empty() && trials.cuts >= 10, read)
        })
        .act("save, close, open from disk", 45.0, |world, beat| {
            if beat.every(0.25) {
                round_trip(world, 0.25);
            }
        })
        .enter(|world| {
            redo_the_rest(world);
            start_over(world);
        })
        .check("the file gave the same ship back", |world| {
            let trials = world.resource::<Trials>();
            let read = format!(
                "{} trips to disk, {:?} sections came back; wrong: {:?}",
                trials.trips, trials.trip_sizes, trials.wrong
            );
            kit::claim(trials.wrong.is_empty() && trials.trips == ROUND_TRIPS, read)
        })
        .act("fly it and come back", 50.0, fly_it)
        .enter(start_over)
        .check("the ship that flew was the ship that was drawn", |world| {
            let trials = world.resource::<Trials>();
            let same = trials.flown.iter().all(|parts| *parts == planned());
            let read = format!(
                "{} flights, parts flown {:?}, moved {:?} m",
                trials.flights, trials.flown, trials.moved
            );
            kit::claim(trials.flights == FLIGHTS && same, read)
        })
        .check("its drives moved it", |world| {
            let moved = &world.resource::<Trials>().moved;
            let read = format!("{moved:?} m");
            kit::claim(
                !moved.is_empty() && moved.iter().all(|way| *way > 5.0),
                read,
            )
        })
        .run()
}

/// The parts of the finished ship, by prototype.
fn planned() -> BTreeMap<String, u32> {
    let mut parts: BTreeMap<String, u32> = PARTS
        .iter()
        .map(|(part, count)| (part.to_string(), *count))
        .collect();
    parts.insert(CONTROLLER.to_string(), 1);
    parts
}

fn counts(ship: &[EditorSection]) -> BTreeMap<String, u32> {
    let mut parts = BTreeMap::new();
    for section in ship {
        *parts.entry(section.prototype.clone()).or_insert(0) += 1;
    }
    parts
}

fn ship_now(world: &World) -> Vec<EditorSection> {
    world
        .get_resource::<EditorProbe>()
        .map(|probe| probe.ship.clone())
        .unwrap_or_default()
}

/// Where a section stands, in tenths of a cell.
fn place_key(section: &EditorSection) -> [i32; 3] {
    let at = (section.position * 10.0).round().as_ivec3();
    [at.x, at.y, at.z]
}

/// What differs between two ships: ids, parts and places.
fn differs(was: &[EditorSection], now: &[EditorSection]) -> Option<String> {
    if was.len() != now.len() {
        return Some(format!("{} sections became {}", was.len(), now.len()));
    }
    let by_id: BTreeMap<&str, &EditorSection> =
        now.iter().map(|part| (part.id.as_str(), part)).collect();
    was.iter().find_map(|old| {
        let Some(new) = by_id.get(old.id.as_str()) else {
            return Some(format!("{} is gone", old.id));
        };
        let turned = old.rotation.angle_between(new.rotation) > 0.01;
        let shifted = old.position.distance(new.position) > 1e-3;
        (turned || shifted || old.prototype != new.prototype)
            .then(|| format!("{} came back changed", old.id))
    })
}

// ---- The build ----

fn plan_the_build(world: &mut World) {
    let mut builder = world.resource_mut::<Builder>();
    let mut tasks = VecDeque::from([
        // The rails cover the edges of the hull in a small window.
        Task::Press("View Menu Button"),
        Task::Press("Hierarchy Panel Item"),
        Task::Press("View Menu Button"),
        Task::Press("Inspector Panel Item"),
        Task::Press("Add Menu Button"),
        Task::Press("Add Menu Ship"),
        Task::Press("Add New Ship"),
        Task::Arm(CONTROLLER),
        Task::Found,
    ]);
    let mut since_view = 0;
    for (part, count) in PARTS {
        tasks.push_back(Task::Arm(part));
        for _ in 0..count {
            // The hull outgrows the view it was framed for.
            if since_view % 8 == 0 {
                tasks.push_back(Task::Press("View Menu Button"));
                tasks.push_back(Task::Press("Iso View Item"));
            }
            since_view += 1;
            tasks.push_back(Task::Place(part));
        }
    }
    tasks.push_back(Task::PutDown);
    builder.tasks = tasks;
}

fn build(world: &mut World, beat: Beat) {
    let Some(task) = world.resource::<Builder>().tasks.front().cloned() else {
        // Done early: look at the whole hull from each side until the act ends.
        if beat.every(0.4) {
            let views = [
                "Front View Item",
                "Side View Item",
                "Top View Item",
                "Iso View Item",
            ];
            let n = beat.count(0.4) as usize;
            let button = if n.is_multiple_of(2) {
                "View Menu Button"
            } else {
                views[(n / 2) % views.len()]
            };
            kit::press(world, button);
        }
        return;
    };
    let done = match &task {
        Task::Press(button) => press_once(world, button),
        Task::Arm(part) => arm(world, part),
        Task::Found => found(world),
        Task::Place(part) => place(world, part),
        Task::PutDown => put_down(world),
    };
    let mut builder = world.resource_mut::<Builder>();
    builder.frames += 1;
    builder.waited += beat.dt;
    if done {
        builder.tasks.pop_front();
        rest(&mut builder);
    } else if builder.waited > PATIENCE {
        builder.restarts += 1;
        rest(&mut builder);
        let_go(world);
        warn!("drill: {task:?} is begun again");
    }
}

/// The next gesture begins from its first stage.
fn rest(builder: &mut Builder) {
    builder.stage = 0;
    builder.frames = 0;
    builder.waited = 0.0;
}

fn go_to_stage(world: &mut World, stage: u32) {
    let mut builder = world.resource_mut::<Builder>();
    builder.stage = stage;
    builder.frames = 0;
}

/// Let every key and button of the gestures come up.
fn let_go(world: &mut World) {
    for key in [
        KeyCode::Tab,
        KeyCode::Slash,
        KeyCode::Enter,
        KeyCode::Escape,
        KeyCode::Delete,
        KeyCode::F1,
    ] {
        release_key(key)(world);
    }
    release_mouse(MouseButton::Left)(world);
}

/// Press a button, then leave the bar a few frames to draw what it opened.
fn press_once(world: &mut World, button: &str) -> bool {
    let (stage, frames) = where_it_stands(world);
    if stage == 0 {
        if kit::press(world, button) {
            go_to_stage(world, 1);
        }
        return false;
    }
    frames >= 3
}

fn where_it_stands(world: &World) -> (u32, u32) {
    let builder = world.resource::<Builder>();
    (builder.stage, builder.frames)
}

/// Take `part` out of the gallery by keyboard: open it, filter it down to the
/// one id, focus the card, take it.
fn arm(world: &mut World, part: &str) -> bool {
    let probe = world.resource::<EditorProbe>().clone();
    if probe.inside.is_none() {
        return false;
    }
    let (stage, frames) = where_it_stands(world);
    let ready = match stage {
        0 => {
            press_key(KeyCode::Tab)(world);
            true
        }
        1 => probe.gallery_open,
        2 => probe.filter_focused,
        3 => probe.selected.as_deref() == Some(part),
        4 => ui_node_rect(world, "Gallery Focus Card").is_some() && frames >= 2,
        5 => frames >= 2,
        _ => probe.tool == EditorTool::Place(part.to_string()),
    };
    if !ready {
        return false;
    }
    match stage {
        0 => {}
        1 => {
            release_key(KeyCode::Tab)(world);
            press_key(KeyCode::Slash)(world);
        }
        2 => {
            release_key(KeyCode::Slash)(world);
            type_text(part)(world);
        }
        3 => press_key(KeyCode::Enter)(world),
        4 => release_key(KeyCode::Enter)(world),
        5 => press_key(KeyCode::Enter)(world),
        _ => {
            release_key(KeyCode::Enter)(world);
            return true;
        }
    }
    go_to_stage(world, stage + 1);
    false
}

/// Click a point of the stage with nothing under it, which founds the ship.
fn found(world: &mut World) -> bool {
    let (stage, frames) = where_it_stands(world);
    match stage {
        0 => {
            // A panel over one point is not over all of them.
            let turn = world.resource::<Builder>().skipped;
            let window = window_size(world);
            let spots = [(0.45, 0.70), (0.55, 0.65), (0.40, 0.35), (0.60, 0.40)];
            let (x, y) = spots[turn % spots.len()];
            move_cursor(Vec2::new(window.x * x, window.y * y))(world);
            go_to_stage(world, 1);
        }
        1 if frames >= 4 => {
            press_mouse(MouseButton::Left)(world);
            go_to_stage(world, 2);
        }
        2 if frames >= 1 => {
            release_mouse(MouseButton::Left)(world);
            go_to_stage(world, 3);
        }
        3 if ship_now(world).len() == 1 => {
            write_down_the_length(world);
            let inside = world.resource::<EditorProbe>().inside.clone();
            world.resource_mut::<Builder>().ship_id = inside.unwrap_or_default();
            return true;
        }
        3 if frames >= 20 => {
            world.resource_mut::<Builder>().skipped += 1;
            go_to_stage(world, 0);
        }
        _ => {}
    }
    false
}

/// Click `part` onto the next free face of the hull.
fn place(world: &mut World, part: &str) -> bool {
    let (stage, frames) = where_it_stands(world);
    match stage {
        0 => {
            let faces = free_faces(world, part);
            if faces.is_empty() {
                return false;
            }
            let turn = world.resource::<Builder>().skipped;
            if let Some(at) = aim_at(world, faces[turn % faces.len()]) {
                move_cursor(at)(world);
                go_to_stage(world, 1);
            } else {
                world.resource_mut::<Builder>().skipped += 1;
            }
        }
        // The solve of this aim, and not of the last one.
        1 if frames >= 3 => {
            let solved = matches!(
                &world.resource::<EditorProbe>().placement,
                EditorPlacement::Solved { prototype, .. } if prototype == part
            );
            if solved {
                let before = ship_now(world).len();
                world.resource_mut::<Builder>().before = before;
                press_mouse(MouseButton::Left)(world);
                go_to_stage(world, 2);
            } else if frames >= AIM_FRAMES {
                let mut builder = world.resource_mut::<Builder>();
                builder.skipped += 1;
                builder.refused += 1;
                go_to_stage(world, 0);
            }
        }
        2 if frames >= 1 => {
            release_mouse(MouseButton::Left)(world);
            go_to_stage(world, 3);
        }
        3 => {
            let before = world.resource::<Builder>().before;
            if ship_now(world).len() > before {
                let mut builder = world.resource_mut::<Builder>();
                builder.placed += 1;
                builder.skipped = 0;
                write_down_the_length(world);
                return true;
            }
            if frames >= 30 {
                world.resource_mut::<Builder>().skipped += 1;
                go_to_stage(world, 0);
            }
        }
        _ => {}
    }
    false
}

fn put_down(world: &mut World) -> bool {
    let (stage, frames) = where_it_stands(world);
    if stage == 0 {
        // With no part in hand Escape would leave the ship.
        if world.resource::<EditorProbe>().tool == EditorTool::Select {
            return true;
        }
        press_key(KeyCode::Escape)(world);
        go_to_stage(world, 1);
        return false;
    }
    release_key(KeyCode::Escape)(world);
    frames >= 3 && world.resource::<EditorProbe>().tool == EditorTool::Select
}

fn write_down_the_length(world: &mut World) {
    let ship = ship_now(world);
    world
        .resource_mut::<Builder>()
        .lengths
        .insert(ship.len(), ship);
}

/// The centres of the faces `part` may go on, nearest the controller first, a
/// hair inside the face so the aim does not land on its edge.
fn free_faces(world: &World, part: &str) -> Vec<Vec3> {
    let ship = ship_now(world);
    let taken: BTreeSet<[i32; 3]> = ship.iter().map(|part| cell_of(part.position)).collect();
    let faces: &[Vec3] = match part {
        // The bells look aft and the guns look up.
        THRUSTER => &[Vec3::Z],
        TURRET => &[Vec3::Y],
        _ => &SEEN_FACES,
    };
    let block = part != THRUSTER && part != TURRET;
    let mut free: Vec<(i32, Vec3)> = Vec::new();
    for section in ship
        .iter()
        .filter(|section| section.prototype != THRUSTER && section.prototype != TURRET)
    {
        for face in faces {
            let next = cell_of(section.position + *face);
            let inside = (0..BLOCK.x).contains(&next[0])
                && (0..BLOCK.y).contains(&next[1])
                && (0..BLOCK.z).contains(&next[2]);
            if inside == block && !taken.contains(&next) {
                free.push((next[0] + next[1] + next[2], section.position + *face * 0.49));
            }
        }
    }
    free.sort_by_key(|(reach, _)| *reach);
    free.into_iter().map(|(_, at)| at).collect()
}

fn cell_of(at: Vec3) -> [i32; 3] {
    let cell = at.round().as_ivec3();
    [cell.x, cell.y, cell.z]
}

fn window_size(world: &mut World) -> Vec2 {
    world
        .query::<&Window>()
        .iter(world)
        .next()
        .map_or(Vec2::new(1024.0, 768.0), |window| window.size())
}

/// The stage camera's view of a point of the ship. A thumbnail camera is a
/// `Camera3d` too, active while it takes its picture: the widest view is the
/// stage's.
fn aim_at(world: &mut World, point: Vec3) -> Option<Vec2> {
    let (camera, pose) = world
        .query_filtered::<(&Camera, &GlobalTransform), With<Camera3d>>()
        .iter(world)
        .filter(|(camera, _)| camera.is_active)
        .max_by_key(|(camera, _)| {
            camera
                .physical_viewport_size()
                .map_or(0, UVec2::element_product)
        })
        .map(|(camera, pose)| (camera.clone(), *pose))?;
    camera
        .world_to_viewport(&pose, point)
        .ok()
        .filter(|at| at.is_finite())
}

// ---- The history ----

/// One step back until the ship is its founding section, then forward to the
/// whole hull. Each ship on the way is compared with the one built.
fn walk_the_history(world: &mut World) {
    let ship = ship_now(world);
    let was = world
        .resource::<Builder>()
        .lengths
        .get(&ship.len())
        .cloned();
    let mut trials = world.resource_mut::<Trials>();
    match was.map(|was| differs(&was, &ship)) {
        Some(None) => trials.compared += 1,
        Some(Some(fault)) => {
            let line = format!("at {}: {fault}", ship.len());
            if trials.wrong.len() < 8 {
                trials.wrong.push(line);
            }
        }
        None => {}
    }
    if ship.len() <= 1 {
        trials.back = false;
    } else if ship.len() >= WHOLE {
        trials.passes += u32::from(!trials.back && trials.redone > 0);
        trials.back = true;
    }
    let back = trials.back;
    let pressed = kit::press(world, if back { "Undo Button" } else { "Redo Button" });
    let mut trials = world.resource_mut::<Trials>();
    if back {
        trials.undone += u32::from(pressed);
    } else {
        trials.redone += u32::from(pressed);
    }
}

/// Bring the whole hull back after the act stopped half way.
fn redo_the_rest(world: &mut World) {
    let (undone, redone) = {
        let trials = world.resource::<Trials>();
        (trials.undone, trials.redone)
    };
    mark(world, format!("{undone} steps undone, {redone} redone"));
    let mut trials = world.resource_mut::<Trials>();
    trials.step = 0;
    trials.waited = 0.0;
    trials.cut = None;
}

/// Mark a section by its row, delete it, look, undo it, look.
fn cut_and_mend(world: &mut World) {
    let ship = ship_now(world);
    let step = world.resource::<Trials>().step;
    match step {
        0 => {
            if ship.len() < WHOLE {
                kit::press(world, "Redo Button");
                return;
            }
            // The rows are drawn only while the rail is.
            if !world.resource::<EditorProbe>().shell.hierarchy {
                if !kit::press(world, "Hierarchy Panel Item") {
                    kit::press(world, "View Menu Button");
                }
                return;
            }
            let cuts = world.resource::<Trials>().cuts;
            // Not the controller: its row is the first.
            let section = &ship[1 + (cuts as usize * 13) % (ship.len() - 1)];
            if kit::press(world, &format!("Scene Row {}", section.id)) {
                let cut = (section.id.clone(), ship.clone());
                let mut trials = world.resource_mut::<Trials>();
                trials.cut = Some(cut);
                trials.step = 1;
            }
        }
        1 => {
            press_key(KeyCode::Delete)(world);
            world.resource_mut::<Trials>().step = 2;
        }
        2 => {
            release_key(KeyCode::Delete)(world);
            world.resource_mut::<Trials>().step = 3;
        }
        3 => {
            let Some((id, was)) = world.resource::<Trials>().cut.clone() else {
                return;
            };
            let gone = !ship.iter().any(|section| section.id == id);
            if ship.len() + 1 != was.len() || !gone {
                let line = format!("cut {id}: {} sections left, gone {gone}", ship.len());
                world.resource_mut::<Trials>().wrong.push(line);
            }
            kit::press(world, "Undo Button");
            world.resource_mut::<Trials>().step = 4;
        }
        _ => {
            let Some((id, was)) = world.resource::<Trials>().cut.clone() else {
                return;
            };
            let mut trials = world.resource_mut::<Trials>();
            if let Some(fault) = differs(&was, &ship) {
                trials.wrong.push(format!("cut {id} undone: {fault}"));
            }
            trials.cuts += 1;
            trials.step = 0;
        }
    }
}

// ---- The disk ----

fn start_over(world: &mut World) {
    let_go(world);
    let mut trials = world.resource_mut::<Trials>();
    trials.step = 0;
    trials.waited = 0.0;
}

fn next_step(world: &mut World, step: u32) {
    let mut trials = world.resource_mut::<Trials>();
    trials.step = step;
    trials.waited = 0.0;
}

/// Save, go to the main menu, open the mod from the hub, open the ship, and
/// compare it with the one that was built.
fn round_trip(world: &mut World, dt: f32) {
    let trials = world.resource::<Trials>();
    if trials.trips >= ROUND_TRIPS {
        return;
    }
    let step = trials.step;
    world.resource_mut::<Trials>().waited += dt;
    let probe = world.resource::<EditorProbe>().clone();
    match step {
        0 => {
            if probe.ship.len() < WHOLE && probe.inside.is_some() {
                kit::press(world, "Redo Button");
            } else if kit::press(world, "File Menu Button") {
                next_step(world, 1);
            }
        }
        1 => {
            if kit::press(world, "Save Item") {
                next_step(world, 2);
            }
        }
        2 => {
            // The first save asks for a name and offers one.
            if ui_node_rect(world, "File Window").is_some() {
                kit::press(world, "File Save Button");
            } else if probe.status.starts_with("saved") && !probe.dirty {
                mark(world, format!("status: {}", probe.status));
                // The next Sandbox opens the hub, which reads the disk.
                world.remove_resource::<EditorOpensScratch>();
                next_step(world, 3);
            }
        }
        3 => {
            if kit::on_the_menu(world) {
                kit::press(world, "Sandbox Button");
                next_step(world, 4);
            } else {
                kit::leave_for_the_menu(world);
            }
        }
        4 => {
            let row = hub_row(world);
            if let Some(row) = row {
                // The second press of a double opens the mod.
                kit::press(world, &row);
                kit::press(world, &row);
                next_step(world, 5);
            } else if kit::on_the_menu(world) {
                kit::press(world, "Sandbox Button");
            }
        }
        5 => {
            let id = world.resource::<Builder>().ship_id.clone();
            if probe.inside.as_deref() == Some(id.as_str()) && !probe.ship.is_empty() {
                let was = world.resource::<Builder>().lengths.get(&WHOLE).cloned();
                let fault = was.map_or(Some("no whole ship was built".to_string()), |was| {
                    differs(&was, &probe.ship)
                });
                let mut trials = world.resource_mut::<Trials>();
                trials.trips += 1;
                trials.trip_sizes.push(probe.ship.len());
                if let Some(fault) = fault {
                    let line = format!("trip {}: {fault}", trials.trips);
                    trials.wrong.push(line);
                }
                next_step(world, 0);
            } else if probe.inside.is_none() && probe.visible_ships.contains(&id) {
                if !probe.shell.hierarchy {
                    if !kit::press(world, "Hierarchy Panel Item") {
                        kit::press(world, "View Menu Button");
                    }
                    return;
                }
                let row = format!("Scene Row {id}");
                kit::press(world, &row);
                kit::press(world, "Open Ship Button");
            }
        }
        _ => {}
    }
}

/// The one mod this profile holds.
fn hub_row(world: &mut World) -> Option<String> {
    world
        .query::<(&Name, &InheritedVisibility)>()
        .iter(world)
        .find(|(name, seen)| seen.get() && name.as_str().starts_with("Hub Row "))
        .map(|(name, _)| name.as_str().to_string())
}

// ---- The flight ----

/// Play, count the parts of the ship that came up, burn, and go back.
fn fly_it(world: &mut World, beat: Beat) {
    let step = world.resource::<Trials>().step;
    world.resource_mut::<Trials>().waited += beat.dt;
    let waited = world.resource::<Trials>().waited;
    match step {
        0 if beat.every(0.5) => {
            release_key(KeyCode::F1)(world);
            if world.resource::<Trials>().flights >= FLIGHTS {
                return;
            }
            // Play is greyed inside a ship.
            kit::press(world, "Back Button");
            if world.resource::<EditorProbe>().can_play && kit::press(world, "Play Button") {
                next_step(world, 1);
            }
        }
        1 if waited > 4.0 => {
            let Some(player) = the_player(world) else {
                return;
            };
            let mut parts = BTreeMap::new();
            for section in live_ship_sections(world, player) {
                if let Some(built) = world.get::<SectionBuildConfig>(section) {
                    *parts.entry(built.0.base.id.clone()).or_insert(0) += 1;
                }
            }
            let from = kit::player_at(world);
            let mut trials = world.resource_mut::<Trials>();
            trials.flown.push(parts);
            trials.from = from;
            // The editor gives each engine a key of its own, and such an engine
            // does not answer to the main drive.
            press_key(KeyCode::Space)(world);
            next_step(world, 2);
        }
        2 if waited > 10.0 => {
            release_key(KeyCode::Space)(world);
            let at = kit::player_at(world);
            let mut trials = world.resource_mut::<Trials>();
            trials.flights += 1;
            let moved = at
                .zip(trials.from.take())
                .map_or(0.0, |(at, from)| (at - from).length().get());
            trials.moved.push(moved);
            press_key(KeyCode::F1)(world);
            next_step(world, 0);
        }
        _ => {}
    }
}
