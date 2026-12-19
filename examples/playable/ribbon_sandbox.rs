//! ribbon_sandbox: watch the keybind ribbon at the bottom of the screen show
//! and hide by itself.
//!
//! The player's hull is the tender from `shared/docking_pair.rs`, alone in a
//! void. The ribbon setting starts at Auto.
//!
//! What to do, watching the bottom of the screen:
//!
//! 1. at start the ribbon shows and its `Tab INTERFACE` chip pulses gold: Tab
//!    was never opened in this world;
//! 2. press Tab, then Tab again: the pulse stops, and the ribbon shows for
//!    3 s, fades, and is gone;
//! 3. press F4: a spotlight on STOP brings the whole ribbon back, STOP
//!    pulsing, until F4 again clears it;
//! 4. Esc, Settings, Interface: set Keybind ribbon to Off; with the spotlight
//!    on, only `X STOP` shows; Shown keeps the ribbon up all the time.
//!
//! The diagnostics layer (F3) is on at start: the setting, the show window
//! and the Tab latch as the HUD holds them.
//!
//! ```text
//! nix develop --command cargo run --example ribbon_sandbox --features debug
//! ```
//!
//! The run keeps its own settings file under `target/example-profiles`, so
//! the setting a hand run picks never reaches the player's own.
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk takes the states above in order, the Settings row through the real
//! pause menu, and asserts the chips on the row in each.
//! `NOVA_CAPTURE=1` shoots each state in the phosphor and the hardware theme
//! as `ribbon-<state>-<theme>.png`.

#[path = "shared/docking_pair.rs"]
#[expect(dead_code, reason = "the sandbox flies the tender and never the spar")]
mod docking_pair;

use bevy::prelude::*;
use diagnostics::{DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

/// The player's ship name.
const PLAYER_NAME: &str = "Tender";
/// The scenario id of the hull the player flies.
const PLAYER_ID: &str = "player_spaceship";
/// The verb the F4 spotlight points at.
const SPOTLIT_VERB: &str = "STOP";

/// The intro line.
const INTRO: &str =
    "Watch the keybind ribbon: Tab twice, F4 spotlights STOP, Esc > Settings > Interface sets it.";

fn main() -> bevy::app::AppExit {
    // This run's own settings file, set before the app reads it.
    std::env::set_var(
        nova_assets::storage::CONFIG_ROOT_ENV,
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/example-profiles/{}-{}",
            env!("CARGO_CRATE_NAME"),
            std::process::id(),
        )),
    );
    // The menu brings Esc's pause menu and its Settings panel, where the
    // ribbon row lives.
    let mut app = AppBuilder::new()
        .with_game_plugins((ribbon_plugin, NovaMenuPlugin))
        .build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.add_systems(
        PostUpdate,
        draw_the_ribbon
            .in_set(DiagnosticsSystems)
            .run_if(in_state(GameStates::Playing)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Startup, force_capture_resolution);
    }
    app.add_plugins(smoke::script());

    app.run()
}

fn ribbon_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(
        Update,
        toggle_the_spotlight.run_if(in_state(GameStates::Playing)),
    );
}

fn load_the_void(mut commands: Commands, game_assets: Res<GameAssets>) {
    let player = ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: PLAYER_ID.to_string(),
            name: PLAYER_NAME.to_string(),
            position: Meters3::ZERO,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            look: ShipLook::styled("base/industrial"),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            ..default()
        }),
    };
    let mut actions = vec![EventActionConfig::SpawnScenarioObject(player)];
    actions.extend(ThreePointRig::around("rig", Meters3::ZERO, 1.0).actions());
    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "Ribbon Sandbox".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "ribbon_sandbox".to_string(),
            "Ribbon Sandbox".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

/// F4 sets and clears the spotlight on STOP, the way a tutorial beat does.
fn toggle_the_spotlight(keys: Res<ButtonInput<KeyCode>>, mut emphasis: ResMut<HintEmphasis>) {
    if !keys.just_pressed(KeyCode::F4) {
        return;
    }
    if emphasis.contains(SPOTLIT_VERB) {
        emphasis.clear(SPOTLIT_VERB);
    } else {
        emphasis.set(SPOTLIT_VERB);
    }
}

/// The verbs on the ribbon now, in [`DOCK_VERBS`] order.
fn ribbon_row(world: &World) -> Vec<&'static str> {
    let Some(mut chips) = world.try_query::<(&DockChip, &Node)>() else {
        return Vec::new();
    };
    let mut row: Vec<(usize, &'static str)> = chips
        .iter(world)
        .filter(|(_, node)| node.display != Display::None)
        .map(|(chip, _)| (chip.0, DOCK_VERBS[chip.0]))
        .collect();
    row.sort_unstable();
    row.into_iter().map(|(_, verb)| verb).collect()
}

/// The panel: the ribbon state as the HUD holds it.
fn draw_the_ribbon(
    mut panel: ResMut<DiagnosticsPanel>,
    mode: Res<RibbonModeType>,
    show: Res<RibbonShow>,
    latch: Res<RibbonTabLatch>,
    emphasis: Res<HintEmphasis>,
) {
    panel.line(format!("Setting: {}", mode.label()));
    panel.line(format!(
        "Show window: {:.1} s left ({:?})",
        show.left_secs, show.cause
    ));
    panel.line(format!(
        "Tab opened: {}",
        if latch.0 { "yes" } else { "no" }
    ));
    let mut spotlit: Vec<&String> = emphasis.verbs().collect();
    spotlit.sort();
    panel.line(format!("Spotlight: {spotlit:?}"));
    panel.hint("Tab", "open and close the interface");
    panel.hint("F4", "spotlight STOP");
    panel.hint("Esc", "Settings > Interface > Keybind ribbon");
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{
        not, AutopilotPlugin, Predicate, BEAT_DEADLINE_SECS, SHOT_DEADLINE_SECS,
    };
    use nova_ui::theme::{ActiveUiTheme, SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID};

    use super::*;

    /// Seconds the walk gives the void to load.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a state or a theme gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 10;
    /// The themes each state is shot in, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (PHOSPHOR_THEME_ID, "phosphor"),
        (HARDWARE_THEME_ID, "hardware"),
    ];

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn pause_state(world: &World) -> PauseStates {
        *world.resource::<State<PauseStates>>().get()
    }

    /// Assert the row for `what` with `check`, and log it.
    fn assert_row(world: &mut World, what: &str, check: impl Fn(&[&'static str]) -> bool) {
        let row = ribbon_row(world);
        assert!(check(&row), "ribbon_sandbox: the {what} row reads {row:?}");
        info!("ribbon_sandbox: PASS the {what} row reads {row:?}");
    }

    /// Hold the virtual clock, so a window does not run out while two shots
    /// take seconds on a software GPU.
    fn hold_the_clock(world: &mut World) {
        world.resource_mut::<Time<Virtual>>().pause();
    }

    fn let_the_clock_go(world: &mut World) {
        world.resource_mut::<Time<Virtual>>().unpause();
    }

    /// Shoot the screen in `state` in both themes, then go back to phosphor.
    fn shoot_both(
        script: AutopilotPlugin<GameStates>,
        state: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let mut script = script;
        for (theme, tag) in THEMES {
            let shot = format!("ribbon-{state}-{tag}.png");
            let written = shot.clone();
            script = script
                .step(format!("ribbon sandbox: switch to {tag} for {state}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("ribbon sandbox: settle {tag} for {state}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("ribbon sandbox: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(written))
                .deadline(SHOT_DEADLINE_SECS)
                .add();
        }
        script
            .step(format!("ribbon sandbox: back to phosphor after {state}"))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
            })
            .until(when(|world| {
                world.resource::<ActiveUiTheme>().id() == PHOSPHOR_THEME_ID
            }))
            .deadline(BEAT_SECS)
            .add()
    }

    /// Press and release `action`, then wait for `until`.
    fn tap(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        action: &'static str,
        until: Arc<Predicate>,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("ribbon sandbox: {label}: press {action}"))
            .on_enter(press_action(action))
            .until(frames(1))
            .add()
            .step(format!("ribbon sandbox: {label}: let {action} up"))
            .on_enter(release_action(action))
            .until(until)
            .deadline(BEAT_SECS)
            .add()
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("ribbon sandbox: load the void")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .try_query_filtered::<(), With<PlayerSpaceshipMarker>>()
                    .is_some_and(|mut query| query.iter(world).next().is_some())
                    && ribbon_row(world).contains(&"INTERFACE")
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("ribbon sandbox: settle the void")
            .until(frames(SETTLE_FRAMES))
            .add()
            // A new world: the latch is clear, so INTERFACE pulses and holds
            // the ribbon up past the world-start window.
            .step("ribbon sandbox: check the new world")
            .on_enter(|world: &mut World| {
                assert_eq!(*world.resource::<RibbonModeType>(), RibbonModeType::Auto);
                assert!(!world.resource::<RibbonTabLatch>().0, "Tab never opened");
                assert_row(world, "new world", |row| {
                    row.contains(&"INTERFACE") && row.contains(&"ROLL") && row.contains(&"STOP")
                });
                hold_the_clock(world);
            })
            .add();
        // Closing Tab never cuts a longer window, so the world-start window
        // runs down first. The unopened Tab holds it at the fade.
        let script = shoot_both(script, "newworld")
            .step("ribbon sandbox: let the world-start window run down")
            .on_enter(let_the_clock_go)
            .until(when(|world| {
                world.resource::<RibbonShow>().cause == RibbonShowCauseType::Held
                    && ribbon_row(world).contains(&"INTERFACE")
            }))
            .deadline(BEAT_SECS)
            .add();
        let script = tap(
            script,
            "open Tab",
            "interface_toggle",
            when(|world| pause_state(world) == PauseStates::Interface),
        )
        .step("ribbon sandbox: check the latch")
        .on_enter(|world: &mut World| {
            assert!(world.resource::<RibbonTabLatch>().0, "Tab sets the latch");
            info!("ribbon_sandbox: PASS Tab sets the latch");
        })
        .add();
        let script = tap(
            script,
            "close Tab",
            "interface_toggle",
            when(|world| pause_state(world) == PauseStates::Unpaused),
        )
        .step("ribbon sandbox: check the Tab close window")
        .on_enter(|world: &mut World| {
            hold_the_clock(world);
            let show = *world.resource::<RibbonShow>();
            assert!(
                show.cause == RibbonShowCauseType::TabClosed
                    && show.left_secs > 0.0
                    && show.left_secs <= TAB_CLOSED_SECS,
                "ribbon_sandbox: closing Tab opens the 3 s window, not {show:?}"
            );
            assert_row(world, "Tab closed", |row| {
                row.contains(&"INTERFACE") && row.contains(&"STOP")
            });
        })
        .add();
        let script = shoot_both(script, "tabclosed")
            .step("ribbon sandbox: let the window run out")
            .on_enter(let_the_clock_go)
            .until(when(|world| {
                world.resource::<RibbonShow>().left_secs == 0.0 && ribbon_row(world).is_empty()
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("ribbon sandbox: check the hidden ribbon")
            .on_enter(|world: &mut World| {
                assert_row(world, "hidden", <[_]>::is_empty);
            })
            .add();
        let script = shoot_both(script, "hidden")
            .step("ribbon sandbox: spotlight STOP")
            .on_enter(|world: &mut World| {
                world.resource_mut::<HintEmphasis>().set(SPOTLIT_VERB);
            })
            .until(when(|world| ribbon_row(world).contains(&SPOTLIT_VERB)))
            .deadline(BEAT_SECS)
            .add()
            .step("ribbon sandbox: check the spotlight")
            .on_enter(|world: &mut World| {
                assert_row(world, "spotlight", |row| {
                    row.contains(&SPOTLIT_VERB) && row.contains(&"DRIVE")
                });
            })
            .add();
        let script = shoot_both(script, "spotlight")
            .step("ribbon sandbox: Esc opens the pause menu")
            .on_enter(press_key(KeyCode::Escape))
            .until(ui_node_present("Resume Button"))
            .deadline(BEAT_DEADLINE_SECS)
            .add()
            .step("ribbon sandbox: let Esc go")
            .on_enter(release_key(KeyCode::Escape))
            .add()
            .click_named(
                "ribbon sandbox: open the pause Settings panel",
                "Pause Settings Button",
                ui_node_present("Pause Settings Back Button"),
                BEAT_DEADLINE_SECS,
            )
            .click_named(
                "ribbon sandbox: show the Interface tab",
                "Settings Tab: Interface",
                ui_node_present("Keybind Ribbon Row"),
                BEAT_DEADLINE_SECS,
            );
        let script = shoot_both(script, "settings")
            .click_named(
                "ribbon sandbox: set the ribbon Off",
                "Keybind Ribbon Off",
                when(|world| *world.resource::<RibbonModeType>() == RibbonModeType::Off),
                BEAT_DEADLINE_SECS,
            )
            .step("ribbon sandbox: settle the Off choice")
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = shoot_both(script, "settings-off")
            .click_named(
                "ribbon sandbox: close the pause Settings panel",
                "Pause Settings Back Button",
                not(ui_node_present("Pause Settings Back Button")),
                BEAT_DEADLINE_SECS,
            )
            .click_named(
                "ribbon sandbox: resume",
                "Resume Button",
                when(|world| pause_state(world) == PauseStates::Unpaused),
                BEAT_DEADLINE_SECS,
            )
            .step("ribbon sandbox: settle the flight")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ribbon sandbox: check Off with the spotlight")
            .on_enter(|world: &mut World| {
                assert_row(world, "Off", |row| row == [SPOTLIT_VERB]);
            })
            .add();
        shoot_both(script, "off")
            .step("ribbon sandbox: clear the spotlight")
            .on_enter(|world: &mut World| {
                world.resource_mut::<HintEmphasis>().clear(SPOTLIT_VERB);
            })
            .until(when(|world| ribbon_row(world).is_empty()))
            .deadline(BEAT_SECS)
            .add()
            .step("ribbon sandbox: check Off with no spotlight")
            .on_enter(|world: &mut World| {
                assert_row(world, "Off, no spotlight", <[_]>::is_empty);
            })
            .add()
    }
}
