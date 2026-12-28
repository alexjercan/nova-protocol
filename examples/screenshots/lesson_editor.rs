//! lesson_editor: the pictures of the SHIPBUILDING lessons that show the ship
//! editor.
//!
//! One walk builds one small ship and shoots it on the way, so each picture
//! shows the ship the lesson before it left. `--armed` builds another ship, for
//! `build_guns` alone: a railgun looks along the face it sits on, and the first
//! ship has its thrusters there.
//!
//! Every gesture is a pointer gesture of a player (`shared/ui_walk.rs`), and
//! each stage counts its sections before the picture is taken: a missed face
//! would leave another ship than the one the lesson talks about.
//!
//! `NOVA_AUTOPILOT=1` walks and records nothing. With `NOVA_CAPTURE=1` it also
//! writes the pictures under `NOVA_CAPTURE_DIR`;
//! `scripts/capture-lesson-media.sh` runs it that way and encodes them:
//! ```text
//! NOVA_CAPTURE_DIR=target/lesson-shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example lesson_editor --features debug
//! ```

#[cfg(feature = "debug")]
use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[cfg(feature = "debug")]
#[path = "shared/lesson.rs"]
mod lesson;
#[cfg(feature = "debug")]
#[path = "shared/ui_walk.rs"]
mod ui_walk;
#[cfg(feature = "debug")]
use lesson::{lesson_profile, LESSON_GRID};
#[cfg(feature = "debug")]
use nova_protocol::nova_debug::harness::{AutopilotPlugin, Predicate};
#[cfg(feature = "debug")]
use ui_walk::{
    aim_at_face, count_sections, pose_editor_camera, the_build_camera_is_posed,
    the_editor_is_inside_a_ship, the_section_landed, BuildTally, Gestures, EDITOR_EYE, EDITOR_LOOK,
};

#[derive(Parser)]
#[command(name = "lesson_editor")]
#[command(version = "1.0.0")]
#[command(about = "Record the handbook's pictures of the ship editor", long_about = None)]
struct Cli {
    /// Build the armed ship and shoot `build_guns` only.
    #[arg(long)]
    armed: bool,
}

/// The loop of "Adding a part".
#[cfg(feature = "debug")]
const PLACE_LESSON: &str = "build_place";

#[cfg(feature = "debug")]
const CONTROLLER: &str = "base/basic_controller_section";
#[cfg(feature = "debug")]
const HULL: &str = "base/reinforced_hull_section";
#[cfg(feature = "debug")]
const THRUSTER: &str = "base/basic_thruster_section";

/// Cells the loop rests the armed block on each face.
#[cfg(feature = "debug")]
const FACE_CELLS: u32 = 5;

/// The interface scale of the pictures that are about numbers and keys. At
/// three the panels leave no room for the ship.
#[cfg(feature = "debug")]
const READING_SCALE: f32 = 2.0;

/// How close the camera has to be to a pose before the picture is taken.
/// Compared against the camera Transform, so it is in engine units.
#[cfg(feature = "debug")]
const POSE_EPSILON: f32 = 1e-2;

fn main() -> bevy::app::AppExit {
    let _cli = Cli::parse();

    // The same app the game's Sandbox button opens.
    let mut app = editor_app(true, None);
    app.insert_resource(EditorOpensScratch);

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(nova_protocol::nova_debug::harness::LoopCapturePlugin::new(
            lesson_profile(),
        ));
        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
                bevy::ecs::error::panic,
            ));
        }
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_plugins(if _cli.armed {
            armed_ship()
        } else {
            small_ship()
        });
    }

    app.run()
}

/// The steps these walks are made of, next to the gestures they share with
/// the other editor walks.
#[cfg(feature = "debug")]
trait EditorShots: Sized {
    /// From the main menu into a new, blank ship.
    fn open_a_blank_ship(self) -> Self;
    /// Put the armed part down, so that no free socket is drawn on the ship.
    fn put_down(self, beat: &str) -> Self;
    /// Fail unless the ship has exactly `count` sections.
    fn has_sections(self, count: usize) -> Self;
    /// Put the camera on the bearing of the build pose, `stand_off` times as
    /// far from `look`.
    fn stand_at(self, look: Meters3, stand_off: f32) -> Self;
    /// Select the section at `on` with a click on its `face`. No face aims at
    /// the middle, for a part that does not fill its cell.
    fn mark(self, on: Vec3, face: Vec3) -> Self;
    /// Select the ship's docking port. It does not fill its cell, so the click
    /// goes to where the port itself stands.
    fn mark_the_port(self) -> Self;
    /// Take `<lesson>.png`.
    fn still(self, lesson: &'static str) -> Self;
    /// The same with the interface at [`READING_SCALE`]. It goes back after:
    /// the gestures aim at the panels where they stand at scale one.
    fn still_to_read(self, lesson: &'static str) -> Self;
}

#[cfg(feature = "debug")]
impl EditorShots for AutopilotPlugin<GameStates> {
    fn open_a_blank_ship(self) -> Self {
        self.step("reach the main menu")
            .enter(GameStates::Loading)
            .until(state_is(GameStates::MainMenu))
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .click("leave for the editor", "Sandbox Button")
            .step("reach the editor")
            .until(state_is(GameStates::Playing))
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step("pose the editor camera off the axis")
            .on_enter(pose_editor_camera)
            .until(the_build_camera_is_posed())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .click("open the Add menu", "Add Menu Button")
            .click("open Add > Ship", "Add Menu Ship")
            .click("create the ship", "Add New Ship")
            .step("the blank ship is entered")
            .until(the_editor_is_inside_a_ship())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            // Bare blocks: the lessons talk about computers and thrusters, and
            // the plates cover them. "Ship skin" has its own lesson.
            .click("open the Ship tab", "Browser Tab Ship")
            .click("take the plates off", "Ship Skin Toggle")
            .click("open the Assets tab", "Browser Tab Assets")
    }

    fn put_down(self, beat: &str) -> Self {
        self.step(format!("{beat}: press Escape to put the part down"))
            .on_enter(press_key(KeyCode::Escape))
            .until(editor_tool_is(EditorTool::Select))
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("{beat}: release Escape"))
            .on_enter(release_key(KeyCode::Escape))
            .add()
    }

    fn has_sections(self, count: usize) -> Self {
        self.step(format!("the ship has {count} sections"))
            .on_enter(move |world: &mut World| assert_eq!(count_sections(world), count))
            .add()
    }

    fn stand_at(self, look: Meters3, stand_off: f32) -> Self {
        let eye = look + Meters3((EDITOR_EYE - EDITOR_LOOK).0 * stand_off);
        self.step("move the camera")
            .on_enter(move |world: &mut World| {
                let camera = world
                    .query_filtered::<Entity, With<Camera3d>>()
                    .iter(world)
                    .next()
                    .expect("the editor is up, so it has a 3D camera");
                // The editor camera writes its Transform every frame. Only a
                // pinned pose holds.
                world.entity_mut(camera).insert(ScriptedCameraPose {
                    position: eye,
                    look_at: look,
                });
            })
            .until(std::sync::Arc::new(move |world: &World| {
                world
                    .try_query_filtered::<&Transform, With<Camera3d>>()
                    .is_some_and(|mut cameras| {
                        cameras
                            .iter(world)
                            .any(|at| at.translation.abs_diff_eq(eye.to_engine(), POSE_EPSILON))
                    })
            }))
            .deadline(STEP_DEADLINE_SECS)
            .add()
    }

    fn mark(self, on: Vec3, face: Vec3) -> Self {
        self.step("point at the section")
            .on_enter(move |world: &mut World| {
                let at = aim_at_face(world, on, face);
                move_cursor(at)(world);
            })
            .until(the_pointer_is_on_a_section())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step("press to select it")
            .on_enter(press_mouse(MouseButton::Left))
            .until(pointer_pressed())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step("release")
            .on_enter(release_mouse(MouseButton::Left))
            .until(and(
                pointer_released(),
                resource_where::<EditorProbe>(|editor| editor.selected_node.is_some()),
            ))
            .deadline(STEP_DEADLINE_SECS)
            .add()
    }

    fn mark_the_port(self) -> Self {
        self.step("point at the port")
            .on_enter(|world: &mut World| {
                let port = world
                    .query_filtered::<&GlobalTransform, With<DockingSectionMarker>>()
                    .iter(world)
                    .next()
                    .expect("the ship has a port")
                    .translation();
                info!("lesson editor: the port stands at {port}");
                let at = aim_at_face(world, port, Vec3::ZERO);
                move_cursor(at)(world);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("press to select the port")
            .on_enter(press_mouse(MouseButton::Left))
            .until(pointer_pressed())
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step("release over the port")
            .on_enter(release_mouse(MouseButton::Left))
            .until(and(
                pointer_released(),
                resource_where::<EditorProbe>(|editor| editor.selected_node.is_some()),
            ))
            .deadline(STEP_DEADLINE_SECS)
            .add()
    }

    fn still(self, lesson: &'static str) -> Self {
        let file = format!("{lesson}.png");
        let written = file.clone();
        self.step(format!("settle before {lesson}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("shoot {lesson}"))
            .on_enter(move |world: &mut World| {
                hide_hud(world);
                shoot(world, &file);
            })
            .until(shot_written(written))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }

    fn still_to_read(self, lesson: &'static str) -> Self {
        self.step("make the interface bigger")
            .on_enter(|world: &mut World| world.insert_resource(UiScale(READING_SCALE)))
            .add()
            .still(lesson)
            .step("make the interface small again")
            .on_enter(|world: &mut World| world.insert_resource(UiScale(1.0)))
            .until(frames(SETTLE_FRAMES))
            .add()
    }
}

/// Whether the pointer is over a section of the ship. A press on empty space
/// selects nothing.
#[cfg(feature = "debug")]
fn the_pointer_is_on_a_section() -> std::sync::Arc<Predicate> {
    std::sync::Arc::new(|world: &World| {
        world
            .try_query::<&bevy::picking::pointer::PointerInteraction>()
            .and_then(|mut pointers| {
                pointers
                    .iter(world)
                    .filter_map(|interaction| interaction.get_nearest_hit())
                    .map(|(entity, _)| *entity)
                    .next()
            })
            .is_some_and(|hit| world.get::<SectionMarker>(hit).is_some())
    })
}

/// Hold the armed part over a face of the ship.
#[cfg(feature = "debug")]
fn hover_the_face(on: Vec3, face: Vec3) -> impl Fn(&mut World) + Send + Sync + 'static {
    move |world: &mut World| {
        let at = aim_at_face(world, on, face);
        move_cursor(at)(world);
    }
}

#[cfg(feature = "debug")]
fn small_ship() -> AutopilotPlugin<GameStates> {
    let at = Vec3::new;
    AutopilotPlugin::<GameStates>::new()
        .open_a_blank_ship()
        .arm("arm the computer", CONTROLLER)
        .found("found the ship")
        .arm("arm the hull", HULL)
        .place("hull behind the computer", Vec3::ZERO, Vec3::X)
        .place("hull beside it", at(1.0, 0.0, 0.0), Vec3::Z)
        .arm("arm the thruster", THRUSTER)
        .place("first thruster", at(1.0, 0.0, 0.0), Vec3::X)
        .place("second thruster", at(1.0, 0.0, 1.0), Vec3::X)
        .put_down("the smallest ship")
        .has_sections(5)
        .stand_at(Meters3::new(10.0, 0.0, 5.0), 0.75)
        .still("build_needs")
        .arm("arm the hull for the loop", HULL)
        .stand_at(Meters3::new(8.0, 3.0, 5.0), 0.75)
        // The block rests on two faces before it is placed on the third, so
        // the loop shows that it snaps by itself.
        .step("hold the block over the computer")
        .on_enter(hover_the_face(Vec3::ZERO, Vec3::Z))
        .until(editor_placement_solved())
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("open the sheet")
        .on_enter(|world: &mut World| sheet_start(world, PLACE_LESSON, LESSON_GRID))
        .until(frames(FACE_CELLS))
        .add()
        .step("move the block to the top of the computer")
        .on_enter(hover_the_face(Vec3::ZERO, Vec3::Y))
        .until(frames(FACE_CELLS))
        .add()
        .step("move the block to the top of the hull")
        .on_enter(hover_the_face(at(1.0, 0.0, 0.0), Vec3::Y))
        .until(frames(FACE_CELLS))
        .add()
        .step("press to place it")
        .on_enter(|world: &mut World| {
            let count = count_sections(world);
            world.insert_resource(BuildTally(count));
            press_mouse(MouseButton::Left)(world);
        })
        .until(pointer_pressed())
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("release")
        .on_enter(release_mouse(MouseButton::Left))
        .until(and(the_section_landed(), sheet_written(PLACE_LESSON)))
        .deadline(60.0)
        .add()
        .place("hull beside the computer", Vec3::ZERO, Vec3::Z)
        .put_down("the bigger ship")
        .has_sections(7)
        .stand_at(Meters3::new(6.0, 2.0, 5.0), 1.0)
        .still("build_editor")
        .stand_at(Meters3::new(12.0, -12.0, 5.0), 1.2)
        .still_to_read("build_numbers")
        .stand_at(Meters3::new(10.0, 4.0, 5.0), 0.8)
        .mark(at(1.0, 1.0, 0.0), Vec3::Y)
        .still("build_blocks")
        .stand_at(Meters3::new(10.0, -10.0, 5.0), 1.2)
        .mark(at(2.0, 0.0, 1.0), Vec3::Y)
        .still_to_read("build_keys")
        .arm("arm the docking port", "base/docking_port_section")
        .stand_at(Meters3::new(10.0, 2.0, 10.0), 0.8)
        .place("port on the side", at(0.0, 0.0, 1.0), Vec3::Z)
        .put_down("the port")
        .has_sections(8)
        .mark_the_port()
        .still("build_doors")
        .arm("arm the second computer", CONTROLLER)
        .stand_at(Meters3::new(10.0, 12.0, 5.0), 0.9)
        .place("computer on the top block", at(1.0, 1.0, 0.0), Vec3::Y)
        .put_down("the second computer")
        .has_sections(9)
        .mark(at(1.0, 2.0, 0.0), Vec3::ZERO)
        .still("build_spare")
        .arm("arm the hull for the arm", HULL)
        .place("first block of the arm", at(1.0, 0.0, 1.0), Vec3::Z)
        .place("second block of the arm", at(1.0, 0.0, 2.0), Vec3::Z)
        .arm("arm the thruster for the arm", THRUSTER)
        .place("thruster on the arm", at(1.0, 0.0, 3.0), Vec3::X)
        .put_down("the crooked ship")
        .has_sections(12)
        .stand_at(Meters3::new(10.0, 3.0, 14.0), 1.25)
        .still("build_crooked")
}

#[cfg(feature = "debug")]
fn armed_ship() -> AutopilotPlugin<GameStates> {
    let at = Vec3::new;
    AutopilotPlugin::<GameStates>::new()
        .open_a_blank_ship()
        .arm("arm the computer", CONTROLLER)
        .found("found the ship")
        .arm("arm the hull", HULL)
        .place("first hull", Vec3::ZERO, Vec3::X)
        .place("second hull", at(1.0, 0.0, 0.0), Vec3::X)
        .arm("arm the turret", "base/pdc_kinetic_turret_section")
        .place("turret on the top", at(1.0, 0.0, 0.0), Vec3::Y)
        .arm("arm the railgun", "base/railgun_lance_section")
        .place("railgun on the nose", at(2.0, 0.0, 0.0), Vec3::X)
        .put_down("the armed ship")
        .has_sections(5)
        .stand_at(Meters3::new(24.0, 4.0, 0.0), 0.75)
        .still("build_guns")
}
