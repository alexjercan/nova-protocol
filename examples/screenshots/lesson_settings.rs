//! lesson_settings: the pictures of the SETTINGS lessons that show a screen of
//! the main menu.
//!
//! One pointer walk over the real menu (`shared/ui_walk.rs`): a screen that
//! would not open for a player does not open here either. Each picture first
//! asserts the row its lesson talks about.
//!
//! `NOVA_AUTOPILOT=1` walks and records nothing. With `NOVA_CAPTURE=1` it also
//! writes the pictures under `NOVA_CAPTURE_DIR`;
//! `scripts/capture-lesson-media.sh` runs it that way and encodes them:
//! ```text
//! NOVA_CAPTURE_DIR=target/lesson-shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example lesson_settings --features debug
//! ```

#[cfg(feature = "debug")]
use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[cfg(feature = "debug")]
#[path = "shared/ui_walk.rs"]
mod ui_walk;
#[cfg(feature = "debug")]
use nova_protocol::nova_debug::harness::AutopilotPlugin;
#[cfg(feature = "debug")]
use nova_ui::widget::{Selected, TextFieldValue};
#[cfg(feature = "debug")]
use ui_walk::{hide_menu_version, Gestures};

#[derive(Parser)]
#[command(name = "lesson_settings")]
#[command(version = "1.0.0")]
#[command(about = "Record the handbook's pictures of the menu screens", long_about = None)]
struct Cli;

/// The scenario the picker shows: every install has it.
#[cfg(feature = "debug")]
const SCENARIO_ROW: &str = "Scenario Row: base/main_01_wake_up";
/// The mod the Mods screen shows: the base game, which the lesson names.
#[cfg(feature = "debug")]
const MOD_ROW: &str = "Mod Row: base";
/// The key that waits for a press.
#[cfg(feature = "debug")]
const REBIND_CHIP: &str = "Rebind: main_drive Desk";

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();

    // This run's own settings and saved worlds, set before the app reads
    // them: neither a player's settings nor an earlier run's world may be in
    // its way, and the clicks below change settings.
    std::env::set_var(
        nova_assets::storage::CONFIG_ROOT_ENV,
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/example-profiles/{}-{}-{}",
            env!("CARGO_CRATE_NAME"),
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock is after 1970")
                .as_nanos(),
        )),
    );

    // The same app the game binary runs: the main menu over its live backdrop.
    let mut app = editor_app(true, None);

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
                bevy::ecs::error::panic,
            ));
        }
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
        app.add_plugins(the_walk());
    }

    app.run()
}

/// How much larger the interface is drawn, so that a reader can read it.
#[cfg(feature = "debug")]
const READING_SCALE: f32 = 1.5;

/// Fail unless the screen has marked the row called `name`. After a missed
/// click the picture would still look right.
#[cfg(feature = "debug")]
fn assert_selected(name: &'static str) -> impl Fn(&mut World) + Send + Sync + 'static {
    move |world: &mut World| {
        assert!(
            world
                .query_filtered::<&Name, With<Selected>>()
                .iter(world)
                .any(|selected| selected.as_str() == name),
            "the click on `{name}` did not land"
        );
    }
}

#[cfg(feature = "debug")]
trait MenuShots: Sized {
    /// Let the screen settle, run `proof`, then take `<lesson>.png`.
    fn still(
        self,
        lesson: &'static str,
        proof: impl Fn(&mut World) + Send + Sync + 'static,
    ) -> Self;
}

#[cfg(feature = "debug")]
impl MenuShots for AutopilotPlugin<GameStates> {
    fn still(
        self,
        lesson: &'static str,
        proof: impl Fn(&mut World) + Send + Sync + 'static,
    ) -> Self {
        let file = format!("{lesson}.png");
        let written = file.clone();
        self.step(format!("settle before {lesson}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("shoot {lesson}"))
            .on_enter(move |world: &mut World| {
                proof(world);
                // Before each picture: other states raise this chrome again.
                hide_hud(world);
                hide_menu_version(world);
                shoot(world, &file);
            })
            .until(shot_written(written))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}

#[cfg(feature = "debug")]
fn the_walk() -> AutopilotPlugin<GameStates> {
    AutopilotPlugin::<GameStates>::new()
        .step("reach the main menu")
        .enter(GameStates::Loading)
        .until(state_is(GameStates::MainMenu))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        // The handbook shows these pictures small.
        .step("make the interface bigger")
        .on_enter(|world: &mut World| world.insert_resource(UiScale(READING_SCALE)))
        .add()
        .step("settle the menu and its backdrop")
        .until(frames(SETTLE_FRAMES))
        .add()
        .click("open the scenarios", "Scenarios Button")
        .click("select a scenario", SCENARIO_ROW)
        .still("settings_scenarios", assert_selected(SCENARIO_ROW))
        .click("leave the scenarios", "Scenarios Back Button")
        .click("open the mods", "Mods Button")
        .click("select the base game", MOD_ROW)
        .still("settings_mods", assert_selected(MOD_ROW))
        .click("leave the mods", "Mods Back Button")
        .click("open Settings", "Settings Button")
        .click("open the Audio tab", "Settings Tab: Audio")
        .still("settings_audio", assert_named_visible("Master Volume Row"))
        .click("open the Graphics tab", "Settings Tab: Graphics")
        .still("settings_graphics", assert_named_visible("Graphics Row"))
        .click("open the Interface tab", "Settings Tab: Interface")
        .still("settings_interface", assert_named_visible("UI Scale Row"))
        .click("wait for the key", "Next Message On key")
        .still("settings_messages", assert_selected("Next Message On key"))
        .click("stop the world", "World In Tab Stops")
        .still("settings_world", assert_selected("World In Tab Stops"))
        .click("open the Controls tab", "Settings Tab: Controls")
        .click("click a key", REBIND_CHIP)
        .still("settings_keys", assert_selected(REBIND_CHIP))
        // Escape on a waiting key only stops the wait.
        .step("press Escape")
        .on_enter(press_key(KeyCode::Escape))
        .until(frames(1))
        .add()
        .step("release Escape")
        .on_enter(release_key(KeyCode::Escape))
        .until(frames(SETTLE_FRAMES))
        .add()
        // A run that ends in a menu looks like an app that died while it
        // loaded: `reached_playing` asks every harnessed example for a flight.
        .click("close Settings", "Settings Back Button")
        .click("start a new game", "New Game Button")
        .step("name the world")
        .on_enter(|world: &mut World| {
            let mut fields = world.query::<(&Name, &mut TextFieldValue)>();
            let (_, mut value) = fields
                .iter_mut(world)
                .find(|(name, _)| name.as_str() == "World Name Field")
                .expect("the window has a name field");
            value.0 = "Probe World".to_string();
        })
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("the seed is drawn")
        .until(world_seed_drawn())
        .deadline(BEAT_DEADLINE_SECS)
        .add()
        .click("go on to the start role", "World Next Button")
        .click("create the world", "Create World Button")
        .step("reach the first flight")
        .until(state_is(GameStates::Playing))
        .deadline(STEP_DEADLINE_SECS)
        .add()
}
