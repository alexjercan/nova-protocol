//! notice_column_sandbox: read the HUD notices at the bottom of the screen: a
//! MATCH refusal, an objective in gold, a pickup, a goal line, and the queue
//! that shows them one at a time.
//!
//! The player's hull is the tender from `shared/docking_pair.rs`, alone in a
//! void. Each key raises the real event its poster reads:
//!
//! | Key | Event | Line |
//! | - | - | - |
//! | `1` | a MATCH press with no target | `MATCH: NO TARGET` |
//! | `2` | the scenario posts an objective | `Deliver 20 iron ore to Home`, gold with a gold border |
//! | `3` | the intake takes 4 iron ore, to 16 aboard | `+ 4`, the raw icon and `IRON ORE (16)` |
//! | `4` | the role goal's first step reads met | `GOAL-1 done: hand in`, amber |
//! | `5` | a `DOCK` press with nothing in reach | `DOCK: TOO FAR` |
//!
//! THE EVENTS ARE DISCLOSED FIXTURE STATE: no MATCH runs, no canister flies
//! and no goal runs. What to do: press one key and read its line. Then press
//! `1`, `2`, `3` and `4` fast: each line waits for its turn, and a line leaves
//! early while another one waits. The objective keeps its full reading time.
//! Press a key again while its line shows: the line stays, with no sound.
//!
//! ```text
//! nix develop --command cargo run --example notice_column_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk shows each line alone, asserts its words and its tone and holds the
//! virtual clock for it. Last it raises all of them together and asserts that
//! each has its turn, in order. `NOVA_CAPTURE=1` shoots each line in the
//! phosphor and the hardware theme as `notices-<line>-<theme>.png`.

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
/// The objective `2` posts.
const OBJECTIVE_ID: &str = "deliver";
const OBJECTIVE_MESSAGE: &str = "Deliver 20 iron ore to Home";
/// What `3` takes.
const PICKUP_COUNT: u32 = 4;
const PICKUP_HOLD_TOTAL: u32 = 16;

/// The intro line.
const INTRO: &str = "Press 1 to 5 for a line each. Press some fast: they take turns.";

fn main() -> bevy::app::AppExit {
    let mut app = AppBuilder::new()
        .with_game_plugins(notice_column_plugin)
        .build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.add_systems(
        PostUpdate,
        draw_the_queue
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

fn notice_column_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(Update, read_the_keys.run_if(in_state(GameStates::Playing)));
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
        description: "Notice Column Sandbox".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "notice_column_sandbox".to_string(),
            "Notice Column Sandbox".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

/// The player's ship root, once it has spawned.
fn player(world: &World) -> Option<Entity> {
    world
        .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .and_then(|mut query| query.iter(world).next())
}

/// `1`: a MATCH press found no target.
fn press_match_without_target(world: &mut World) {
    world.write_message(MatchRefusal(MatchRefusalType::NoTarget));
}

/// `2`: the objective is posted, as a scenario handler posts it. A second
/// press completes it.
fn post_the_objective(world: &mut World) {
    let mut scenario = world.resource_mut::<NovaEventWorld>();
    let open = scenario
        .objectives()
        .iter()
        .any(|objective| objective.id == OBJECTIVE_ID);
    if open {
        scenario.remove_objective(OBJECTIVE_ID);
    } else {
        scenario.push_objective(ObjectiveActionConfig::new(OBJECTIVE_ID, OBJECTIVE_MESSAGE));
    }
}

/// `3`: a player section took [`PICKUP_COUNT`] iron ore, as the intake
/// reports a take.
fn take_the_ore(world: &mut World) {
    let Some(me) = player(world) else {
        return;
    };
    let section = world
        .query_filtered::<(Entity, &ChildOf), With<SectionMarker>>()
        .iter(world)
        .find(|(_, parent)| parent.parent() == me)
        .map(|(section, _)| section)
        .expect("notice_column_sandbox: the player hull has a section");
    world.trigger(CargoCanisterTaken {
        entity: section,
        stacks: vec![TakenStack {
            item: ItemDesignId::from("base/IronOre"),
            count: PICKUP_COUNT,
            hold_total: PICKUP_HOLD_TOTAL,
        }],
    });
}

/// `4`: the role goal's first step reads met.
fn meet_the_goal_step(world: &mut World) {
    world.trigger(GoalStepDone {
        step: 0,
        reward_cr: 3_000,
    });
}

/// `5`: a `DOCK` press found no port in reach.
fn press_dock_too_far(world: &mut World) {
    world.write_message(DockPressRefusal(DockPressRefusalType::TooFar));
}

/// The keys raise the events in the table at the top of the file.
fn read_the_keys(world: &mut World) {
    let keys: [(KeyCode, fn(&mut World)); 5] = [
        (KeyCode::Digit1, press_match_without_target),
        (KeyCode::Digit2, post_the_objective),
        (KeyCode::Digit3, take_the_ore),
        (KeyCode::Digit4, meet_the_goal_step),
        (KeyCode::Digit5, press_dock_too_far),
    ];
    for (key, raise) in keys {
        if world.resource::<ButtonInput<KeyCode>>().just_pressed(key) {
            raise(world);
        }
    }
}

/// The panel: the lines as the HUD holds them, the one on screen first.
fn draw_the_queue(world: &mut World) {
    let lines = hud_notice_lines(world);
    let mut panel = world.resource_mut::<DiagnosticsPanel>();
    if lines.is_empty() {
        panel.line("Notices: none");
    }
    for line in lines {
        panel.line(format!("{:?} at {:.1} s", line.line, line.age_secs));
    }
    panel.hint("1", "MATCH without a target");
    panel.hint("2", "post an objective");
    panel.hint("3", "take 4 iron ore");
    panel.hint("4", "goal step met");
    panel.hint("5", "DOCK too far");
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS};
    use nova_ui::theme::{
        ActiveUiTheme, SelectedUiTheme, UiColorType, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID,
    };

    use super::*;

    /// Seconds the walk gives the void to load.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a state or a theme gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 10;
    /// Virtual seconds a line needs to slide in.
    const SLID_IN_SECS: f32 = 0.5;
    /// The themes each line is shot in, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (PHOSPHOR_THEME_ID, "phosphor"),
        (HARDWARE_THEME_ID, "hardware"),
    ];

    /// One line of the walk.
    #[derive(Clone, Copy)]
    struct Case {
        /// The tag of its shots.
        tag: &'static str,
        /// What raises it.
        raise: fn(&mut World),
        /// The words of the box, with their tokens, and their tone.
        words: &'static str,
        tone: UiColorType,
        /// The whole line, as the queue reads it.
        line: &'static str,
    }

    const CASES: [Case; 5] = [
        Case {
            tag: "refusal",
            raise: press_match_without_target,
            words: "MATCH: NO TARGET",
            tone: UiColorType::TextHover,
            line: "MATCH: NO TARGET",
        },
        Case {
            tag: "objective",
            raise: post_the_objective,
            words: "{goal}Deliver 20 iron ore to Home{/goal}",
            tone: UiColorType::TextHover,
            line: OBJECTIVE_MESSAGE,
        },
        Case {
            tag: "pickup",
            raise: take_the_ore,
            words: "+ 4",
            tone: UiColorType::TextHover,
            line: "+ 4 IRON ORE (16)",
        },
        Case {
            tag: "goal",
            raise: meet_the_goal_step,
            words: "GOAL-1 done: hand in",
            tone: UiColorType::Accent,
            line: "GOAL-1 done: hand in",
        },
        Case {
            tag: "dock",
            raise: press_dock_too_far,
            words: "DOCK: TOO FAR",
            tone: UiColorType::TextHover,
            line: "DOCK: TOO FAR",
        },
    ];

    /// The lines that had their turn in the last beat, in order.
    #[derive(Resource, Default)]
    struct Turns(Vec<String>);

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn virtual_paused(paused: bool) -> impl Fn(&mut World) + Send + Sync + 'static {
        move |world: &mut World| {
            let mut time = world.resource_mut::<Time<Virtual>>();
            if paused {
                time.pause();
            } else {
                time.unpause();
            }
        }
    }

    /// The words of every box on screen.
    fn drawn(world: &mut World) -> Vec<(String, UiColorType)> {
        world
            .query_filtered::<&MessageText, With<HudNoticeText>>()
            .iter(world)
            .map(|words| (words.text.clone(), words.tone))
            .collect()
    }

    /// Show one line alone, check its box and shoot it in both themes.
    fn show(script: AutopilotPlugin<GameStates>, case: Case) -> AutopilotPlugin<GameStates> {
        let tag = case.tag;
        let mut script = script
            .step(format!("notices: raise the {tag} line"))
            .on_enter(case.raise)
            .until(when(|world| {
                hud_notice_lines(world)
                    .first()
                    .is_some_and(|line| line.age_secs >= SLID_IN_SECS)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("notices: hold the clock for the {tag} line"))
            .on_enter(virtual_paused(true))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("notices: check the {tag} line"))
            .on_enter(move |world: &mut World| {
                assert_eq!(
                    hud_notice_texts(world),
                    [case.line],
                    "notice_column_sandbox: the {tag} line is alone"
                );
                assert_eq!(
                    drawn(world),
                    [(case.words.to_string(), case.tone)],
                    "notice_column_sandbox: one box draws the {tag} line in its tone"
                );
                info!("notice_column_sandbox: PASS the {tag} line");
            })
            .add();
        for (theme, theme_tag) in THEMES {
            let shot = format!("notices-{tag}-{theme_tag}.png");
            let written = shot.clone();
            script = script
                .step(format!("notices: switch to {theme_tag} for {tag}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("notices: settle {theme_tag} for {tag}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("notices: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(written))
                .deadline(SHOT_DEADLINE_SECS)
                .add();
        }
        script
            .step(format!("notices: let the {tag} line go"))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
                virtual_paused(false)(world);
            })
            .until(when(|world| hud_notice_lines(world).is_empty()))
            .deadline(BEAT_SECS)
            .add()
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let mut script = AutopilotPlugin::<GameStates>::new()
            .step("notices: load the void")
            .enter(GameStates::Loading)
            .until(when(|world| {
                player(world).is_some()
                    && world
                        .try_query_filtered::<(), With<HudNoticeColumnMarker>>()
                        .is_some_and(|mut q| q.iter(world).next().is_some())
            }))
            .deadline(LOAD_SECS)
            .add();
        for case in CASES {
            script = show(script, case);
        }
        script = script
            .step("notices: start the queue")
            .on_enter(|world: &mut World| {
                world.insert_resource(Turns::default());
                // Still open from its own beat, where the next press completes it.
                world
                    .resource_mut::<NovaEventWorld>()
                    .remove_objective(OBJECTIVE_ID);
            })
            .add();
        // One event a beat: posters on the same frame join in their systems'
        // order, not in this one.
        for (index, case) in CASES.into_iter().enumerate() {
            script = script
                .step(format!("notices: queue the {} line", case.tag))
                .on_enter(case.raise)
                .until(when(move |world| {
                    hud_notice_lines(world).len() == index + 1
                }))
                .deadline(BEAT_SECS)
                .add();
        }
        script
            .step("notices: let each line have its turn")
            .each(|world: &mut World, _, _| {
                let Some(front) = hud_notice_lines(world).into_iter().next() else {
                    return;
                };
                let line = front.read(world);
                let boxes = drawn(world).len();
                assert!(
                    boxes <= 1,
                    "notice_column_sandbox: {boxes} boxes stand at the same time"
                );
                let mut turns = world.resource_mut::<Turns>();
                if front.age_secs > 0.0 && turns.0.last() != Some(&line) {
                    turns.0.push(line);
                }
            })
            .until(when(|world| hud_notice_lines(world).is_empty()))
            .deadline(BEAT_SECS)
            .add()
            .step("notices: check the turns")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    world.resource::<Turns>().0,
                    CASES.map(|case| case.line),
                    "notice_column_sandbox: each line has its turn, in order"
                );
                info!("notice_column_sandbox: PASS the lines take turns");
            })
            .add()
    }
}
