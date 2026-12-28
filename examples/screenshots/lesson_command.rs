//! lesson_command: the pictures of the two lessons about NOVA COMMANDS.
//!
//! `settings_console` is a loop: a flight, `;` that brings the monitor up over
//! it, `help` typed at the prompt, and the answer. The camera holds and the
//! modal stops the game, so only the screen moves. `settings_cheats` is a still
//! of a cheat that the console refuses, because cheats are not armed.
//!
//! `;` goes in as the character a player types, whatever key the layout has it
//! on, and Enter is an edit the prompt reads off a `KeyboardInput` message.
//!
//! `NOVA_AUTOPILOT=1` walks and records nothing. With `NOVA_CAPTURE=1` it also
//! writes the pictures under `NOVA_CAPTURE_DIR`;
//! `scripts/capture-lesson-media.sh` runs it that way and encodes them:
//! ```text
//! NOVA_CAPTURE_DIR=target/lesson-shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example lesson_command --features debug
//! ```

#[path = "shared/computer.rs"]
mod computer;
#[cfg(feature = "debug")]
#[path = "shared/lesson.rs"]
mod lesson;

use bevy::prelude::*;
use clap::Parser;
use computer::interface_range;
#[cfg(feature = "debug")]
use computer::type_word;
#[cfg(feature = "debug")]
use lesson::{lesson_profile, LESSON_GRID};
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "lesson_command")]
#[command(version = "1.0.0")]
#[command(about = "Record the handbook's NOVA COMMANDS demonstrations", long_about = None)]
struct Cli;

/// The sheet for "The secret console".
#[cfg(feature = "debug")]
const CONSOLE_LESSON: &str = "settings_console";
/// The still for "Cheating".
#[cfg(feature = "debug")]
const CHEATS_SHOT: &str = "settings_cheats.png";

/// Cells of the loop that show the flight before `;` goes down.
#[cfg(feature = "debug")]
const FLIGHT_CELLS: u32 = 3;
/// Cells the typed line stands before Enter goes down.
#[cfg(feature = "debug")]
const LINE_CELLS: u32 = 3;

/// The command the lesson names.
#[cfg(feature = "debug")]
const HELP_LINE: &str = "help";
/// A cheat, typed before cheats are armed.
#[cfg(feature = "debug")]
const CHEAT_LINE: &str = "credits player_ship set 1000000";

/// The scrollback revision the last submitted line started from, so
/// [`the_shell_answered_since`] can tell this line's output from the last one's.
#[cfg(feature = "debug")]
#[derive(Resource)]
struct AnswerBaseline(u64);

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    // NovaMenuPlugin explicitly: the `;` gesture lives in nova_menu, and
    // `with_game_plugins` turns the menu plugin off. `;` IS the subject of this
    // producer, so the plugin has to be here; it stands alone in a slim app,
    // and the boot-into-MainMenu handoff it normally owns is not taken (this
    // run goes Loading -> Playing).
    let mut app = AppBuilder::new()
        .with_game_plugins((custom_plugin, NovaMenuPlugin))
        .build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(nova_protocol::nova_debug::harness::LoopCapturePlugin::new(
            lesson_profile(),
        ));
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_plugins(command_script());
        // The range is parked and the monitor is the subject, so nothing in it
        // may drift while the loop records - but only on a capture run, so a
        // plain `cargo run` is the range as it flies.
        app.add_systems(Update, freeze_bodies.run_if(capturing));
    }

    app.run()
}

fn custom_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), setup_range);
}

fn setup_range(mut commands: Commands, game_assets: Res<GameAssets>) {
    commands.trigger(LoadScenario::strict(interface_range(&game_assets)));
}

/// Advance once the pause axis is at `state`.
#[cfg(feature = "debug")]
fn the_pause_state_is(
    state: PauseStates,
) -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    resource_where::<State<PauseStates>>(move |pause| *pause.get() == state)
}

/// Advance once the modal's introduction has finished revealing itself and the
/// prompt is ready to be typed at.
#[cfg(feature = "debug")]
fn the_introduction_has_landed() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    use nova_protocol::nova_interface::nova_command::prelude::CommandTerminal;
    resource_where::<CommandTerminal>(|terminal| {
        terminal.is_revealed() && !terminal.has_pending_boot_rows()
    })
}

/// Mark the scrollback and submit the line, so [`the_shell_answered_since`]
/// answers for THIS line.
#[cfg(feature = "debug")]
fn submit_and_mark(world: &mut World) {
    use nova_protocol::nova_interface::nova_command::prelude::CommandTerminal;
    let before = world
        .get_resource::<CommandTerminal>()
        .map_or(0, |terminal| terminal.scrollback_revision());
    world.insert_resource(AnswerBaseline(before));
    press_edit_key(bevy::input::keyboard::Key::Enter)(world);
}

/// Advance once the shell has PRINTED something since [`submit_and_mark`] and
/// has no command left to run - the honest end of "run a command".
///
/// The revision, not the row count: an answer that scrolls the oldest rows off
/// the top would leave the count unchanged.
#[cfg(feature = "debug")]
fn the_shell_answered_since() -> std::sync::Arc<nova_protocol::nova_debug::harness::Predicate> {
    use nova_protocol::nova_interface::nova_command::prelude::CommandTerminal;
    std::sync::Arc::new(|world: &World| {
        let before = world
            .get_resource::<AnswerBaseline>()
            .map_or(0, |mark| mark.0);
        world
            .get_resource::<CommandTerminal>()
            .is_some_and(|terminal| {
                terminal.scrollback_revision() > before && !terminal.has_pending_command()
            })
    })
}

/// Raise the monitor over the flight and type at it.
#[cfg(feature = "debug")]
fn command_script() -> nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates> {
    nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
        .step("load the range")
        .enter(GameStates::Loading)
        .until(player_ship_present())
        .deadline(30.0)
        .add()
        .step("settle the range")
        .until(elapsed(2.0))
        .add()
        // OPENING NOVA COMMANDS: the instruments are up, because the cell
        // before the key has to look like flying rather than like a blank sky.
        // The status bar carries the build's own commit and the capture rig's
        // frame rate, and it draws OVER the monitor, so it goes with them.
        .step("raise the instruments and drop the status bar")
        .on_enter(|world: &mut World| {
            if let Some(mut hud) = world.get_resource_mut::<HudVisibility>() {
                *hud = HudVisibility::On;
            }
            hide_status_bar(world);
        })
        .until(elapsed(0.5))
        .add()
        .step("open the sheet on the flight")
        .on_enter(|world: &mut World| sheet_start(world, CONSOLE_LESSON, LESSON_GRID))
        .until(frames(FLIGHT_CELLS))
        .add()
        .step("type the semicolon")
        .on_enter(type_text(";"))
        .until(and(
            the_pause_state_is(PauseStates::Commands),
            the_introduction_has_landed(),
        ))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("type the command")
        .on_enter(|world: &mut World| type_word(world, HELP_LINE))
        .until(and(
            nova_os_command_line_reads(HELP_LINE),
            frames(LINE_CELLS),
        ))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        // A sheet that closed before the answer would show a line that does
        // nothing, so the last cells must hold the answer.
        .step("run it and hold the answer")
        .on_enter(submit_and_mark)
        .until(and(
            the_shell_answered_since(),
            sheet_written(CONSOLE_LESSON),
        ))
        .deadline(60.0)
        .add()
        .step("type a cheat")
        .on_enter(|world: &mut World| type_word(world, CHEAT_LINE))
        .until(nova_os_command_line_reads(CHEAT_LINE))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("run the cheat")
        .on_enter(submit_and_mark)
        .until(and(the_shell_answered_since(), frames(SETTLE_FRAMES)))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("shoot the refusal")
        .on_enter(|world: &mut World| shoot(world, CHEATS_SHOT))
        .until(shot_written(CHEATS_SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
}
