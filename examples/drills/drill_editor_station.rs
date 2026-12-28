//! drill_editor_station: a scenario with stations in it, made in the editor
//! and played.
//!
//! The drill opens a blank scenario, builds a flown ship and a hull, marks the
//! hull as a station, is refused while the hull has no port, puts the port on,
//! lays rocks, beacons and a light at typed positions, and plays. Then it goes
//! back, copies the station, moves the copy, and plays again. What it is after
//! is a station that does not come up as one, an object that stands somewhere
//! else than it was put, and a second Play that keeps the first one's bodies.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::{BTreeMap, VecDeque};

use avian3d::prelude::Position;
use bevy::{input::keyboard::Key, prelude::*};
use drill::{
    encounter_range::{berth_and_dock, the_player},
    kit, mark, Beat, Boot, Drill,
};
use nova_protocol::prelude::*;

const CONTROLLER: &str = "base/basic_controller_section";
const HULL: &str = "base/reinforced_hull_section";
const PORT: &str = "base/docking_port_section";
/// Real seconds a gesture may take before it is started again.
const PATIENCE: f32 = 6.0;
/// Objects laid by hand: the role, the Add list, the row, and where it is
/// typed to stand, in meters.
const OBJECTS: [(&str, &str, &str, Vec3); 7] = [
    (
        "sun",
        "Add Menu Lights",
        "Add Light",
        Vec3::new(400.0, 900.0, 300.0),
    ),
    (
        "rock a",
        "Add Menu Objects",
        "Add Asteroid",
        Vec3::new(1500.0, 0.0, -400.0),
    ),
    (
        "rock b",
        "Add Menu Objects",
        "Add Asteroid",
        Vec3::new(-1400.0, 250.0, -900.0),
    ),
    (
        "rock c",
        "Add Menu Objects",
        "Add Asteroid",
        Vec3::new(300.0, -1300.0, 1200.0),
    ),
    (
        "beacon a",
        "Add Menu Markers",
        "Add Beacon",
        Vec3::new(2200.0, 100.0, 0.0),
    ),
    (
        "beacon b",
        "Add Menu Markers",
        "Add Beacon",
        Vec3::new(-2300.0, -50.0, 700.0),
    ),
    (
        "beacon c",
        "Add Menu Markers",
        "Add Beacon",
        Vec3::new(0.0, 2100.0, -1600.0),
    ),
];
/// Where the station and its copy stand, in meters.
const FIRST_STATION: Vec3 = Vec3::new(0.0, 0.0, -700.0);
const SECOND_STATION: Vec3 = Vec3::new(900.0, 200.0, 800.0);

/// One gesture of the builder.
#[derive(Clone, Debug)]
enum Task {
    /// Press the button once it is there.
    Press(&'static str),
    /// Press the button, and give the node that appears this role.
    Mint(&'static str, &'static str),
    /// Press the tree row of the node with this role, once or as a double.
    Row(&'static str, bool),
    Arm(&'static str),
    Found,
    /// Click the part in hand onto the face of the section standing there.
    Place(Vec3, Vec3),
    /// The same with a port, its hatch out.
    Port(Vec3, Vec3),
    PutDown,
    /// Type meters into one axis of the marked node's position.
    Type(usize, f32),
    /// Wait for an inspector row to say this, and write down that it did.
    Reads(&'static str, &'static str),
    /// Wait for the status line to say this, and write down that it did.
    Says(&'static str),
}

#[derive(Resource, Default)]
struct Builder {
    tasks: VecDeque<Task>,
    stage: u32,
    frames: u32,
    waited: f32,
    turns: u32,
    before: Vec<String>,
    restarts: u32,
    done: u32,
    nodes: BTreeMap<&'static str, String>,
    heard: Vec<String>,
}

#[derive(Resource, Default)]
struct Plays {
    step: u32,
    waited: f32,
    next: usize,
    plays: u32,
    /// Docks held with each station, by its node id, for each play.
    docks: Vec<BTreeMap<String, u32>>,
    stations: Vec<usize>,
    objects: Vec<usize>,
    lost: Vec<String>,
}

fn main() -> AppExit {
    Drill::new("drill_editor_station", Boot::Menu)
        .setup(|app| {
            app.init_resource::<Builder>();
            app.init_resource::<Plays>();
            app.insert_resource(EditorOpensScratch);
        })
        .act("open the editor", 10.0, |world, beat| {
            if beat.every(0.5) && kit::on_the_menu(world) {
                kit::press(world, "Sandbox Button");
            }
        })
        .act("the ship and a hull that is no station yet", 70.0, build)
        .enter(plan_the_hulls)
        .check("a hull with no port was refused", |world| {
            let builder = world.resource::<Builder>();
            let read = format!(
                "heard {:?}, {} gestures left, {} begun again",
                builder.heard,
                builder.tasks.len(),
                builder.restarts
            );
            let heard = |word: &str| builder.heard.iter().any(|line| line.contains(word));
            kit::claim(
                heard("no Docking section") && heard("cannot be a station") && heard("ready"),
                read,
            )
        })
        .act("lay the scenario", 60.0, build)
        .enter(plan_the_objects)
        .check("each node stands where it was typed", |world| {
            typed_places(world, &[("station", FIRST_STATION)])
        })
        .act("play it, and dock", 50.0, play_and_dock)
        .enter(start_the_plays)
        .check("the station came up and took the ship", |world| {
            the_play_held(world, 0, 1)
        })
        .act("copy the station", 50.0, |world, beat| {
            // The flown ship is still up from the play before.
            if ui_node_rect(world, "File Menu Button").is_some() {
                release_key(KeyCode::F1)(world);
                build(world, beat);
            } else if beat.every(0.5) {
                back_to_the_editor(world);
            }
        })
        .enter(plan_the_copy)
        .check("the copy stands beside the first", |world| {
            typed_places(
                world,
                &[("station", FIRST_STATION), ("copy", SECOND_STATION)],
            )
        })
        .act("play it with both", 60.0, play_and_dock)
        .enter(start_the_plays)
        .check("both stations came up and took the ship", |world| {
            the_play_held(world, 1, 2)
        })
        .act("back in the editor", 20.0, |world, beat| {
            if beat.every(0.5) {
                back_to_the_editor(world);
            }
        })
        .check("the document outlived the plays", |world| {
            typed_places(
                world,
                &[("station", FIRST_STATION), ("copy", SECOND_STATION)],
            )
        })
        .check("no body of a play is left", |world| {
            let ships = kit::count::<With<PlayerSpaceshipMarker>>(world);
            let stations = kit::count::<With<StationMarker>>(world);
            let open = ui_node_rect(world, "File Menu Button").is_some();
            let read = format!("{ships} flown ships, {stations} stations, editor up {open}");
            kit::claim(ships == 0 && stations == 0 && open, read)
        })
        .run()
}

// ---- The plans ----

fn plan(world: &mut World, tasks: Vec<Task>) {
    let mut builder = world.resource_mut::<Builder>();
    builder.tasks = tasks.into();
    rest(&mut builder);
}

fn plan_the_hulls(world: &mut World) {
    let aft = Vec3::Z;
    plan(
        world,
        vec![
            Task::Press("File Menu Button"),
            Task::Press("New Scenario Item"),
            // The flown ship: a controller, a hull behind it and a port.
            Task::Press("Add Menu Button"),
            Task::Press("Add Menu Ship"),
            Task::Mint("Add New Ship", "flown"),
            Task::Arm(CONTROLLER),
            Task::Found,
            Task::Arm(HULL),
            Task::Place(Vec3::ZERO, aft),
            Task::Arm(PORT),
            Task::Port(aft, aft),
            Task::PutDown,
            Task::Press("Back Button"),
            // The hull to be a station, with no port on it.
            Task::Press("Add Menu Button"),
            Task::Press("Add Menu Ship"),
            Task::Mint("Add New Ship", "station"),
            Task::Arm(CONTROLLER),
            Task::Found,
            Task::Arm(HULL),
            Task::Place(Vec3::ZERO, aft),
            // The far one first: the near one stands in front of its face.
            Task::Place(Vec3::ZERO, Vec3::Y),
            Task::Place(aft, Vec3::Y),
            Task::PutDown,
            Task::Press("Back Button"),
            Task::Row("station", false),
            Task::Press("Inspector Flag Station"),
            Task::Reads("Station Check", "no Docking section"),
            Task::Press("Play Button"),
            Task::Says("cannot be a station"),
            // The port goes on, and the same hull is good.
            Task::Row("station", true),
            Task::Arm(PORT),
            Task::Port(aft, aft),
            Task::PutDown,
            Task::Press("Back Button"),
            Task::Row("station", false),
            Task::Reads("Station Check", "ready"),
        ],
    );
}

fn plan_the_objects(world: &mut World) {
    let mut tasks = stand_at("station", FIRST_STATION);
    for (role, list, row, at) in OBJECTS {
        tasks.push(Task::Press("Add Menu Button"));
        tasks.push(Task::Press(list));
        tasks.push(Task::Mint(row, role));
        tasks.extend(stand_at(role, at));
    }
    plan(world, tasks);
}

fn plan_the_copy(world: &mut World) {
    let mut tasks = vec![
        Task::Row("station", false),
        Task::Press("Edit Menu Button"),
        Task::Mint("Duplicate Item", "copy"),
    ];
    tasks.extend(stand_at("copy", SECOND_STATION));
    tasks.push(Task::Reads("Station Check", "ready"));
    // Then the copy is taken back and brought again, to end where it was.
    for _ in 0..4 {
        tasks.push(Task::Press("Undo Button"));
    }
    for _ in 0..4 {
        tasks.push(Task::Press("Redo Button"));
    }
    plan(world, tasks);
}

fn stand_at(role: &'static str, at: Vec3) -> Vec<Task> {
    vec![
        Task::Row(role, false),
        Task::Type(0, at.x),
        Task::Type(1, at.y),
        Task::Type(2, at.z),
    ]
}

// ---- The gestures ----

fn build(world: &mut World, beat: Beat) {
    let Some(task) = world.resource::<Builder>().tasks.front().cloned() else {
        // Done early: look at the document from each side until the act ends.
        if beat.every(0.4) {
            let views = ["Front View Item", "Top View Item", "Iso View Item"];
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
    let done = match task.clone() {
        Task::Press(button) => press_once(world, button),
        Task::Mint(button, role) => mint(world, button, role),
        Task::Row(role, open) => row(world, role, open),
        Task::Arm(part) => arm(world, part),
        Task::Found => found(world),
        Task::Place(host, face) => place(world, host, face),
        Task::Port(host, face) => port(world, host, face),
        Task::PutDown => put_down(world),
        Task::Type(axis, meters) => type_meters(world, axis, meters),
        Task::Reads(label, words) => {
            let said = reading(world, label);
            hear(world, said, words)
        }
        Task::Says(words) => {
            let said = world.resource::<EditorProbe>().status.clone();
            hear(world, said, words)
        }
    };
    let mut builder = world.resource_mut::<Builder>();
    builder.frames += 1;
    builder.waited += beat.dt;
    if done {
        builder.tasks.pop_front();
        builder.done += 1;
        builder.turns = 0;
        rest(&mut builder);
    } else if builder.waited > PATIENCE {
        builder.restarts += 1;
        rest(&mut builder);
        let_go(world);
        warn!("drill: {task:?} is begun again");
    }
}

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

fn where_it_stands(world: &World) -> (u32, u32) {
    let builder = world.resource::<Builder>();
    (builder.stage, builder.frames)
}

fn let_go(world: &mut World) {
    for key in [
        KeyCode::Tab,
        KeyCode::Slash,
        KeyCode::Enter,
        KeyCode::Escape,
        KeyCode::KeyF,
        KeyCode::F1,
    ] {
        release_key(key)(world);
    }
    release_mouse(MouseButton::Left)(world);
}

fn hear(world: &mut World, said: String, words: &str) -> bool {
    if !said.contains(words) {
        return false;
    }
    mark(world, format!("the editor says: {said}"));
    world.resource_mut::<Builder>().heard.push(said);
    true
}

fn reading(world: &World, label: &str) -> String {
    world
        .resource::<EditorProbe>()
        .inspector
        .iter()
        .find(|(row, _)| row == label)
        .map(|(_, reading)| reading.clone())
        .unwrap_or_default()
}

fn node_of(world: &World, role: &str) -> String {
    world
        .resource::<Builder>()
        .nodes
        .get(role)
        .cloned()
        .unwrap_or_default()
}

/// Press a button, then leave the editor a few frames to draw what it opened.
fn press_once(world: &mut World, button: &str) -> bool {
    let (stage, frames) = where_it_stands(world);
    if stage == 0 {
        if kit::press(world, button) {
            go_to_stage(world, 1);
        }
        return false;
    }
    frames >= 4
}

/// Press a row that adds a node, and learn the id it was given.
fn mint(world: &mut World, button: &str, role: &'static str) -> bool {
    let probe = world.resource::<EditorProbe>().clone();
    if where_it_stands(world).0 == 0 {
        world.resource_mut::<Builder>().before = probe.context_nodes;
        if kit::press(world, button) {
            go_to_stage(world, 1);
        }
        return false;
    }
    let before = &world.resource::<Builder>().before;
    // A new ship is entered at once, so its id is the document's.
    let fresh = probe.inside.clone().or_else(|| {
        probe
            .context_nodes
            .iter()
            .find(|node| !before.contains(node))
            .cloned()
    });
    let Some(id) = fresh else {
        return false;
    };
    world.resource_mut::<Builder>().nodes.insert(role, id);
    true
}

/// Press a node's row in the tree. The second press of a double opens a ship.
fn row(world: &mut World, role: &str, open: bool) -> bool {
    let id = node_of(world, role);
    let probe = world.resource::<EditorProbe>().clone();
    let there = if open {
        probe.inside.as_deref() == Some(id.as_str())
    } else {
        probe.selected_node.as_deref() == Some(id.as_str())
    };
    let (stage, frames) = where_it_stands(world);
    if stage == 0 {
        let name = format!("Scene Row {id}");
        if kit::press(world, &name) {
            if open {
                kit::press(world, &name);
            }
            go_to_stage(world, 1);
        }
        return false;
    }
    there && frames >= 3
}

/// Take `part` out of the gallery by keyboard.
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
    let ship = world.resource::<EditorProbe>().ship.len();
    match stage {
        0 => {
            let window = world
                .query::<&Window>()
                .iter(world)
                .next()
                .map_or(Vec2::new(1024.0, 768.0), |window| window.size());
            // A panel over one point is not over all of them.
            let turn = world.resource::<Builder>().turns as usize;
            let spots = [(0.45, 0.70), (0.50, 0.60), (0.42, 0.35), (0.55, 0.30)];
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
        3 if ship == 1 => return true,
        3 if frames >= 20 => {
            world.resource_mut::<Builder>().turns += 1;
            go_to_stage(world, 0);
        }
        _ => {}
    }
    false
}

/// Click the part in hand onto the `face` of the section standing at `host`.
fn place(world: &mut World, host: Vec3, face: Vec3) -> bool {
    let (stage, frames) = where_it_stands(world);
    let probe = world.resource::<EditorProbe>().clone();
    let there = probe
        .ship
        .iter()
        .any(|section| section.position.distance(host + face) < 0.3);
    match stage {
        0 => {
            if there {
                return true;
            }
            if let Some(at) = aim_at(world, host + face * 0.49) {
                move_cursor(at)(world);
                go_to_stage(world, 1);
            }
        }
        1 if frames >= 3 && matches!(probe.placement, EditorPlacement::Solved { .. }) => {
            press_mouse(MouseButton::Left)(world);
            go_to_stage(world, 2);
        }
        2 if frames >= 1 => {
            release_mouse(MouseButton::Left)(world);
            go_to_stage(world, 3);
        }
        3 if there => return true,
        _ => {}
    }
    false
}

/// Put a port on a face with its hatch out. Its natural mate may turn the
/// hatch along the face: the port is taken back, F walks to the next socket,
/// and it goes on again.
fn port(world: &mut World, host: Vec3, face: Vec3) -> bool {
    let (stage, frames) = where_it_stands(world);
    match stage {
        0..=3 => {
            if place(world, host, face) {
                go_to_stage(world, 4);
            }
        }
        4 => {
            let hatch = world
                .resource::<EditorProbe>()
                .ship
                .iter()
                .find(|section| section.position.distance(host + face) < 0.3)
                .map(|section| section.rotation * Vec3::NEG_Z);
            if hatch.is_some_and(|hatch| hatch.dot(face) > 0.99) {
                return true;
            }
            if kit::press(world, "Undo Button") {
                go_to_stage(world, 5);
            }
        }
        5 if frames >= 4 => {
            press_key(KeyCode::KeyF)(world);
            go_to_stage(world, 6);
        }
        6 if frames >= 1 => {
            release_key(KeyCode::KeyF)(world);
            let mut builder = world.resource_mut::<Builder>();
            builder.turns += 1;
            builder.waited = 0.0;
            go_to_stage(world, 0);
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

/// Click an axis box of the position row, clear it, type meters, Enter.
fn type_meters(world: &mut World, axis: usize, meters: f32) -> bool {
    let (stage, frames) = where_it_stands(world);
    let field = format!("Inspector Field Position {}", ["X", "Y", "Z"][axis]);
    match stage {
        0 => {
            if frames >= 3 && ui_node_rect(world, &field).is_some() {
                hover_named(field)(world);
                go_to_stage(world, 1);
            }
        }
        1 if frames >= 3 => {
            press_mouse(MouseButton::Left)(world);
            go_to_stage(world, 2);
        }
        2 if frames >= 1 => {
            release_mouse(MouseButton::Left)(world);
            go_to_stage(world, 3);
        }
        3 if frames >= 2 && world.resource::<EditorProbe>().inspector_focused => {
            press_edit_key(Key::End)(world);
            for _ in 0..14 {
                press_edit_key(Key::Backspace)(world);
            }
            type_text(format!("{meters}"))(world);
            press_edit_key(Key::Enter)(world);
            go_to_stage(world, 4);
        }
        4 if frames >= 3 => {
            return reading(world, "Position")
                .split(", ")
                .nth(axis)
                .and_then(|word| word.parse::<f32>().ok())
                .is_some_and(|read| (read - meters).abs() < 0.5);
        }
        _ => {}
    }
    false
}

/// The stage camera's view of a point of the open ship. A thumbnail camera is
/// a `Camera3d` too, active while it takes its picture: the widest view is the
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

// ---- What the document says ----

/// The objects and the hulls in `hulls` stand where their numbers put them.
fn typed_places(world: &mut World, hulls: &[(&str, Vec3)]) -> Result<String, String> {
    let places: BTreeMap<String, Vec3> = world
        .resource::<EditorProbe>()
        .node_positions
        .iter()
        .cloned()
        .collect();
    let wanted = OBJECTS
        .iter()
        .map(|(role, _, _, at)| (*role, *at))
        .chain(hulls.iter().copied());
    let mut wrong = Vec::new();
    let mut right = 0;
    for (role, meters) in wanted {
        let id = node_of(world, role);
        let want = Meters3(meters).to_engine();
        match places.get(&id) {
            Some(at) if at.distance(want) < 0.1 => right += 1,
            at => wrong.push(format!("{role} `{id}` at {at:?}, typed {want:?}")),
        }
    }
    let read = format!("{right} nodes stand where they were typed; wrong: {wrong:?}");
    kit::claim(wrong.is_empty(), read)
}

// ---- The plays ----

fn start_the_plays(world: &mut World) {
    let_go(world);
    let mut plays = world.resource_mut::<Plays>();
    plays.step = 0;
    plays.waited = 0.0;
    plays.next = 0;
}

fn next_step(world: &mut World, step: u32) {
    let mut plays = world.resource_mut::<Plays>();
    plays.step = step;
    plays.waited = 0.0;
}

/// The stations of the running play, by node id.
fn stations(world: &mut World) -> Vec<(String, Entity)> {
    let mut found: Vec<(String, Entity)> = world
        .query_filtered::<(&EntityId, Entity), With<StationMarker>>()
        .iter(world)
        .map(|(id, entity)| (id.0.clone(), entity))
        .collect();
    found.sort();
    found
}

/// Play the document, look at what came up, then dock at each station in turn
/// until the act ends.
fn play_and_dock(world: &mut World, beat: Beat) {
    world.resource_mut::<Plays>().waited += beat.dt;
    let (step, waited) = {
        let plays = world.resource::<Plays>();
        (plays.step, plays.waited)
    };
    match step {
        0 if beat.every(0.5) => {
            // Back steps out of a ship, but from the scenario itself it opens
            // the document this one was opened over, and Play would fly that.
            if !world.resource::<EditorProbe>().can_play {
                kit::press(world, "Back Button");
            } else if kit::press(world, "Play Button") {
                next_step(world, 1);
            }
        }
        1 if waited > 4.0 && the_player(world).is_some() => {
            look_at_the_play(world);
            next_step(world, 2);
        }
        2 => {
            let found = stations(world);
            if found.is_empty() {
                return;
            }
            let next = world.resource::<Plays>().next % found.len();
            berth_and_dock(world, found[next].1);
            next_step(world, 3);
        }
        3 if waited > 1.5 => {
            // The ship is held, or the request was refused: then it is asked
            // for again from a fresh berth.
            if let Some(partner) = docked_station(world) {
                let mut plays = world.resource_mut::<Plays>();
                if let Some(docks) = plays.docks.last_mut() {
                    *docks.entry(partner).or_insert(0) += 1;
                }
                plays.next += 1;
                kit::undock(world);
            }
            next_step(world, 4);
        }
        4 if waited > 1.0 => next_step(world, 2),
        _ => {}
    }
}

/// The node id of the station the flown ship is docked with.
fn docked_station(world: &mut World) -> Option<String> {
    let player = the_player(world)?;
    let connection = world.get::<DockedShip>(player)?.connection;
    let connection = *world.get::<DockingConnection>(connection)?;
    stations(world)
        .into_iter()
        .find(|(_, station)| [connection.first_ship, connection.second_ship].contains(station))
        .map(|(id, _)| id)
}

/// Count the stations and compare each object's place with its numbers.
fn look_at_the_play(world: &mut World) {
    let up = stations(world);
    let bodies: BTreeMap<String, Vec3> = world
        .query::<(&EntityId, &GlobalTransform)>()
        .iter(world)
        .map(|(id, pose)| (id.0.clone(), pose.translation()))
        .collect();
    let mut stood = 0;
    let mut lost = Vec::new();
    for (role, _, _, meters) in OBJECTS {
        let id = node_of(world, role);
        let want = Meters3(meters).to_engine();
        match bodies.get(&id) {
            Some(at) if at.distance(want) < 2.0 => stood += 1,
            at => lost.push(format!("{role} `{id}` at {at:?}, typed {want:?}")),
        }
    }
    for (id, station) in &up {
        let role = [("station", FIRST_STATION), ("copy", SECOND_STATION)]
            .into_iter()
            .find(|(role, _)| node_of(world, role) == *id);
        let at = world.get::<Position>(*station).map(|at| at.0);
        let right = role
            .zip(at)
            .is_some_and(|((_, meters), at)| at.distance(Meters3(meters).to_engine()) < 2.0);
        if !right {
            lost.push(format!("station `{id}` stands at {at:?}"));
        }
    }
    let mut plays = world.resource_mut::<Plays>();
    plays.plays += 1;
    plays.stations.push(up.len());
    plays.objects.push(stood);
    plays.docks.push(BTreeMap::new());
    plays.lost.extend(lost);
}

fn the_play_held(world: &mut World, play: usize, wanted: usize) -> Result<String, String> {
    let plays = world.resource::<Plays>();
    let docks = plays.docks.get(play).cloned().unwrap_or_default();
    let read = format!(
        "play {}: {:?} stations, {:?} objects of {}, docks {docks:?}; lost: {:?}",
        play + 1,
        plays.stations.get(play),
        plays.objects.get(play),
        OBJECTS.len(),
        plays.lost
    );
    kit::claim(
        plays.stations.get(play) == Some(&wanted)
            && plays.objects.get(play) == Some(&OBJECTS.len())
            && plays.lost.is_empty()
            && docks.len() == wanted
            && docks.values().all(|docks| *docks >= 3),
        read,
    )
}

/// F1, down on one call and up on the next.
fn back_to_the_editor(world: &mut World) {
    if ui_node_rect(world, "File Menu Button").is_some() {
        release_key(KeyCode::F1)(world);
        return;
    }
    let down = world
        .resource::<ButtonInput<KeyCode>>()
        .pressed(KeyCode::F1);
    if down {
        release_key(KeyCode::F1)(world);
    } else {
        press_key(KeyCode::F1)(world);
    }
}
