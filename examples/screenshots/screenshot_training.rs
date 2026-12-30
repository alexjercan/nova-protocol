//! screenshot_training: the Training handbook, the `Lessons` row that opens it,
//! the first-launch prompt in the corner, a lesson's media frame, and the
//! handbook a player comes back to from a practice, driven through the shipped
//! app (`editor_app`). The walk asserts that the arrow keys step through the
//! list and keep the row in view, that Enter starts the practice, and that
//! leaving a practice opens its lesson.
//!
//! FIVE frames per run (the return on both themes), and the run is repeated at
//! the supported narrow window with `--narrow`: the handbook is a layout claim, and a layout claim
//! that has only been looked at on a desk monitor has not been checked. The
//! narrow size is nova_core's `MIN_WINDOW_WIDTH` x `MIN_WINDOW_HEIGHT` - the
//! floor below which no layout is asked to cope.
//!
//! Two run modes, both under the autopilot (`NOVA_AUTOPILOT`):
//! - `NOVA_AUTOPILOT=1` alone: the smoke path - open the handbook, select a
//!   lesson, exit clean, capturing nothing.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also write the PNGs (staged under
//!   `NOVA_CAPTURE_DIR`).
//!
//! Without `--narrow`, `NOVA_CAPTURE_SIZE` and `NOVA_CAPTURE_UI_SCALE` set the
//! window and the interface scale. The walk asserts that three lines of the
//! lesson fit and that the text stays inside its box. At 640x600 that holds only
//! up to 100%: above it the action strip wraps and takes the room.
//!
//! Capture (windowed, real GPU), both widths:
//! ```text
//! NOVA_CAPTURE_DIR=target/shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example screenshot_training --features debug
//! NOVA_CAPTURE_DIR=target/shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example screenshot_training --features debug -- --narrow
//! ```

#[cfg(feature = "debug")]
use bevy::{prelude::*, window::PrimaryWindow};
use clap::Parser;
use nova_protocol::prelude::*;
#[cfg(feature = "debug")]
use nova_training::prelude::{TrainingCatalog, TrainingProgress};
#[cfg(feature = "debug")]
#[cfg(feature = "debug")]
use nova_ui::{
    theme::{ActiveUiTheme, SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    widget::Selected,
};

// The pointer gestures, shared with the other menu walks.
#[cfg(feature = "debug")]
#[path = "shared/ui_walk.rs"]
mod ui_walk;
#[cfg(feature = "debug")]
use ui_walk::{rect_within, Gestures};

#[derive(Parser)]
#[command(name = "screenshot_training")]
#[command(version = "1.0.0")]
#[command(about = "Capture the Training handbook, the first-pilot card and a lesson visual. Autopilot-only: a scripted pointer walk over the real menu", long_about = None)]
struct Cli {
    /// Shoot at the supported narrow window instead of the capture 16:9.
    #[arg(long)]
    narrow: bool,
}

/// The lesson the visual frame shot selects: a loop tip that also carries a
/// binding chip and a Practice button, so the shot holds every part of the tip
/// layout at once.
#[cfg(feature = "debug")]
const VISUAL_LESSON_ROW: &str = "Lesson Row: flight_camera";

/// The line height of a lesson's text with a key icon in it, in logical pixels.
#[cfg(feature = "debug")]
const LESSON_LINE_H: f32 = 21.0;

/// The viewport the lesson rows scroll in.
#[cfg(feature = "debug")]
const LESSON_LIST: &str = "Training List";

/// The pause menu's leave to the main menu.
#[cfg(feature = "debug")]
const BACK_TO_MENU_BUTTON: &str = "Back To Menu Button";

/// Presses of Down in the arrow-key steps: enough to leave the first view of the
/// list at every size the walk runs at.
#[cfg(feature = "debug")]
const DOWN_PRESSES: usize = 24;

/// The themes the return is shot on, by id and file tag.
#[cfg(feature = "debug")]
const THEMES: [(&str, &str); 2] = [
    (PHOSPHOR_THEME_ID, "phosphor"),
    (HARDWARE_THEME_ID, "hardware"),
];

/// Frames a theme switch gets to re-tint.
#[cfg(feature = "debug")]
const THEME_FRAMES: u32 = 4;

/// The window a `--narrow` run is pinned to: nova_core's native floor.
#[cfg(feature = "debug")]
const NARROW_RESOLUTION: (u32, u32) = (MIN_WINDOW_WIDTH as u32, MIN_WINDOW_HEIGHT as u32);

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();

    // The same app the game/binary runs (main menu over the ambience backdrop).
    let mut app = editor_app(true, None);

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
                bevy::ecs::error::panic,
            ));
        }
        app.add_systems(Startup, hide_dev_overlays);
        if cli.narrow {
            app.add_systems(Startup, force_narrow_window);
        } else {
            app.add_systems(Startup, force_capture_resolution);
        }
        app.add_plugins(training_script(cli.narrow));
    }

    let _ = cli;
    app.run()
}

/// Pin the primary window to [`NARROW_RESOLUTION`]. A run without `--narrow`
/// takes [`force_capture_resolution`].
#[cfg(feature = "debug")]
fn force_narrow_window(mut windows: Query<&mut Window, With<PrimaryWindow>>) {
    if let Ok(mut window) = windows.single_mut() {
        let (width, height) = NARROW_RESOLUTION;
        window.resolution.set(width as f32, height as f32);
        window.resizable = false;
    }
}

/// The one selected lesson row.
#[cfg(feature = "debug")]
fn selected_lesson_row(world: &mut World) -> String {
    let rows: Vec<String> = world
        .query_filtered::<&Name, With<Selected>>()
        .iter(world)
        .filter(|name| name.as_str().starts_with("Lesson Row: "))
        .map(|name| name.to_string())
        .collect();
    assert_eq!(rows.len(), 1, "one lesson row is selected, not {rows:?}");
    rows[0].clone()
}

/// The selected row is the `at`th of the list, and it is in view.
#[cfg(feature = "debug")]
fn assert_selected_row(world: &mut World, at: usize) {
    let ids: Vec<String> = world
        .resource::<TrainingCatalog>()
        .by_category()
        .into_iter()
        .flat_map(|(_, lessons)| lessons)
        .map(|lesson| format!("Lesson Row: {}", lesson.id))
        .collect();
    let row = selected_lesson_row(world);
    assert_eq!(row, ids[at], "the selected row is not row {at} of the list");
    assert_row_in_view(world, &row);
}

/// `row` stands whole inside the list.
#[cfg(feature = "debug")]
fn assert_row_in_view(world: &mut World, row: &str) {
    let list = ui_node_rect(world, LESSON_LIST).expect("the lesson list is laid out");
    let rect = ui_node_rect(world, row).expect("the row is laid out");
    assert!(
        rect_within(list, rect),
        "`{row}` at {rect:?} is not in view in the list at {list:?}"
    );
    info!("training walk: PASS `{row}` is selected and in view");
}

/// The lesson can be read: three lines of it fit in the text box, and the
/// title and the Practice button stay inside the box.
#[cfg(feature = "debug")]
fn assert_lesson_is_readable(world: &mut World) {
    let scale = world.resource::<UiScale>().0;
    let rect = |name: &str| {
        ui_node_rect(world, name).unwrap_or_else(|| panic!("`{name}` is not laid out"))
    };
    let (text_box, body) = (rect("Lesson Text Box"), rect("Lesson Body"));
    for name in [
        "Lesson Details Title",
        "Lesson Body",
        "Lesson Practice Button",
    ] {
        assert!(
            rect_within(text_box, rect(name)),
            "`{name}` at {:?} leaves the text box at {text_box:?}",
            rect(name)
        );
    }
    let lines = body.height() / (LESSON_LINE_H * scale);
    assert!(
        lines >= 3.0,
        "the text box shows {lines:.1} lines of the lesson, and needs 3"
    );
    info!("training walk: PASS the lesson shows {lines:.1} lines");
}

/// The driven walk: menu (with the corner prompt up) -> the handbook -> a
/// lesson whose tip is a visual.
///
/// The settings store is inert under the autopilot, so every run is a FRESH
/// install: the prompt is up, and the walk opens the handbook the way a player
/// who already answered it would - through the menu card's `Lessons` row.
#[cfg(feature = "debug")]
fn training_script(
    narrow: bool,
) -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    let suffix = if narrow { "-narrow" } else { "" };
    let name = move |stem: &str| format!("{stem}{suffix}.png");
    // The HUD chrome is dropped right before each shot rather than once at
    // Startup, because other states re-raise it. `shoot` is the capture gate:
    // unarmed, this whole walk runs and writes nothing.
    let shot = |path: String| {
        move |world: &mut World| {
            hide_hud(world);
            shoot(world, &path);
        }
    };

    let mut script = nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("reach the main menu")
        .enter(GameStates::Loading)
        .until(state_is(GameStates::MainMenu))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("settle the menu and its ambience backdrop")
        .until(frames(SETTLE_FRAMES))
        .add()
        // The front door: the prompt bottom-left, the menu card opposite.
        .step("the corner prompt and the Lessons row are up")
        .on_enter(|world: &mut World| {
            // `assert_named_visible` resolves a LAID-OUT, inherited-visible
            // node, so a card spawned but hidden behind a modal fails here
            // rather than producing a plausible-looking shot of the menu.
            assert_named_visible("Training Prompt")(world);
            assert_named_visible("Training Prompt Start")(world);
            assert_named_visible("Lessons Button")(world);
            // The corner's second notice, drawn from the SHIPPED catalog: a
            // build whose lessons carry no field note would fail here.
            assert_named_visible("Menu Field Note")(world);
            // And both of its actions: the way into the lesson the fact came
            // from, and the way to switch the notes off where they stand.
            assert_named_visible("Menu Field Note Lesson Button")(world);
            assert_named_visible("Menu Field Note Dismiss")(world);
        })
        .add()
        .step("capture the front door")
        .on_enter(shot(name("training-menu")))
        .until(shot_written(name("training-menu")))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .click("open the handbook", "Lessons Button")
        .step("settle the handbook")
        .until(frames(SETTLE_FRAMES))
        .add()
        // The corner must be OFF the screen behind the modal: the modal is 85
        // percent of the window, so a card at the edge would otherwise be
        // visible and clickable beside a screen that owns the input.
        .step("the modal owns the screen")
        .on_enter(|world: &mut World| {
            assert!(
                ui_node_rect(world, "Menu Aside").is_none(),
                "the bottom-left corner is still laid out and clickable beside \
                 a modal that owns the screen"
            );
        })
        .add()
        .step("capture the lesson list")
        .on_enter(shot(name("training-lessons")))
        .until(shot_written(name("training-lessons")))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("the handbook opens on the first lesson, not yet read")
        .on_enter(|world: &mut World| {
            assert_selected_row(world, 0);
            assert_eq!(world.resource::<TrainingProgress>().viewed().count(), 0);
        })
        .add();

    for press in 1..=DOWN_PRESSES {
        script = script
            .step(format!("press Down, {press}"))
            .on_enter(press_key(KeyCode::ArrowDown))
            .add()
            .step(format!("let Down go, {press}"))
            .on_enter(release_key(KeyCode::ArrowDown))
            .add();
    }
    script = script
        .step("settle the arrow steps")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("Down walked the list and marked what it passed")
        .on_enter(|world: &mut World| {
            assert_selected_row(world, DOWN_PRESSES);
            assert_eq!(
                world.resource::<TrainingProgress>().viewed().count(),
                DOWN_PRESSES + 1,
                "each lesson the keys passed was on screen"
            );
        })
        .add()
        .step("press Up")
        .on_enter(press_key(KeyCode::ArrowUp))
        .add()
        .step("let Up go")
        .on_enter(release_key(KeyCode::ArrowUp))
        .add()
        .step("settle the step back")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("Up went one lesson back")
        .on_enter(|world: &mut World| assert_selected_row(world, DOWN_PRESSES - 1))
        .add()
        .click_scrolled(
            "select a lesson with a visual",
            VISUAL_LESSON_ROW,
            LESSON_LIST,
        )
        .step("settle the lesson's details pane")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("the visual lesson is the selected row")
        .on_enter(|world: &mut World| {
            // The screen's OWN record of which click landed, not a restatement
            // of what the beat intended: a missed click leaves the pane on the
            // previous lesson and the shot would still look plausible.
            let selected = world
                .query_filtered::<&Name, With<Selected>>()
                .iter(world)
                .any(|name| name.as_str() == VISUAL_LESSON_ROW);
            assert!(
                selected,
                "the click on `{VISUAL_LESSON_ROW}` never landed: the list has \
                 not marked that row Selected, so the details pane shows the \
                 PREVIOUS lesson"
            );
            assert_named_visible("Lesson Media Frame")(world);
        })
        .add()
        .step("capture the lesson visual")
        .on_enter(shot(name("training-lesson-visual")))
        .until(shot_written(name("training-lesson-visual")))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
        .step("the lesson can be read")
        .on_enter(assert_lesson_is_readable)
        .add()
        .step("start the practice with Enter")
        .on_enter(press_key(KeyCode::Enter))
        .until(state_is(GameStates::Playing))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("let Enter go")
        .on_enter(release_key(KeyCode::Enter))
        .add()
        .step("the practice is loaded")
        .until(std::sync::Arc::new(|world: &World| {
            world
                .get_resource::<CurrentScenario>()
                .is_some_and(|current| current.0.is_some())
        }))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("settle the practice")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("open the pause menu")
        .on_enter(press_key(KeyCode::Escape))
        .until(ui_node_present(BACK_TO_MENU_BUTTON))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("let Escape go")
        .on_enter(release_key(KeyCode::Escape))
        .add()
        .click("leave the practice", BACK_TO_MENU_BUTTON)
        .step("reach the main menu again")
        .until(state_is(GameStates::MainMenu))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("settle the menu")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("the handbook is open on the lesson of the practice")
        .on_enter(|world: &mut World| {
            assert_named_visible("Training Panel")(world);
            assert_eq!(selected_lesson_row(world), VISUAL_LESSON_ROW);
            assert_row_in_view(world, VISUAL_LESSON_ROW);
            assert!(
                ui_node_rect(world, "Lesson Status: flight_camera").is_none(),
                "a practice that was left is not done"
            );
        })
        .add();

    for (theme, tag) in THEMES {
        let file = name(&format!("training-return-{tag}"));
        let written = file.clone();
        script = script
            .step(format!("switch to the {tag} theme"))
            .on_enter(move |world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
            })
            .until(std::sync::Arc::new(move |world: &World| {
                world.resource::<ActiveUiTheme>().id() == theme
            }))
            .deadline(STEP_DEADLINE_SECS)
            .add()
            .step(format!("settle the {tag} theme"))
            .until(frames(THEME_FRAMES))
            .add()
            .step(format!("capture the return on {tag}"))
            .on_enter(shot(file))
            .until(shot_written(written))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
    }

    script
}
