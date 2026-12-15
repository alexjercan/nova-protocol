//! notice_column_sandbox: read the HUD notice column under the objective
//! stack: a sector line, a completed objective struck through, a pickup, a
//! goal line, and the cap of three.
//!
//! The player's hull is the tender from `shared/docking_pair.rs`, alone in a
//! void with two objectives. The second objective's chip is held, so the
//! stack always shows a chip over the column. Each key raises the real event
//! its poster reads:
//!
//! | Key | Event | Line |
//! | - | - | - |
//! | `1` | the open world's sector crossing into (4, -2, 0) | `SECTOR (4, -2, 0)` and a dim `- FIRST VISIT` tail |
//! | `2` | the first objective completes | `DELIVER 20 IRON ORE TO HOME`, amber, struck through |
//! | `3` | the intake takes 4 iron ore, to 16 aboard | `+ 4`, the raw icon and `IRON ORE (16)` |
//! | `4` | the role goal's first step reads met | `GOAL-1 done: hand in`, amber |
//! | `5` | a `DOCK` press with nothing in reach | `DOCK: TOO FAR` |
//!
//! THE EVENTS ARE DISCLOSED FIXTURE STATE: no cell is crossed, no canister
//! flies and no goal runs. `2` completes the objective the way a scenario
//! handler does. What to do: press `1`, `2` and `3`, and read the three
//! lines under the held chip, oldest first. Press `4`: the pickup goes first
//! even though older text notices still show. Each line holds 4 s and fades.
//! Press a key again while its line shows: it moves to the bottom and holds
//! again, with no sound. `3` also adds to the pickup amount.
//!
//! ```text
//! nix develop --command cargo run --example notice_column_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk raises the events, asserts the order, the tones, the strike, the
//! place under the stack and the cap, and holds the virtual clock for each
//! state. `NOVA_CAPTURE=1` shoots each state in the phosphor and the hardware
//! theme as `notices-<state>-<theme>.png`.

#[path = "shared/docking_pair.rs"]
#[expect(dead_code, reason = "the sandbox flies the tender and never the spar")]
mod docking_pair;

use bevy::prelude::*;
use diagnostics::{DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};
use nova_world::prelude::SectorCrossed;

/// The player's ship name.
const PLAYER_NAME: &str = "Tender";
/// The scenario id of the hull the player flies.
const PLAYER_ID: &str = "player_spaceship";
/// The objective `2` completes.
const DONE_ID: &str = "deliver";
const DONE_MESSAGE: &str = "Deliver 20 iron ore to Home";
/// The objective whose chip the stack holds.
const HELD_ID: &str = "hold";
const HELD_MESSAGE: &str = "Hold station and read the column";
/// The cell `1` crosses into.
const SECTOR: SectorCoord = SectorCoord::new(4, -2, 0);
/// What `3` takes.
const PICKUP_COUNT: u32 = 4;
const PICKUP_HOLD_TOTAL: u32 = 16;

/// The intro line.
const INTRO: &str = "Press 1, 2, 3 for three lines under the objective chip; 4 pushes the pickup out; 5 adds a refusal.";

fn main() -> bevy::app::AppExit {
    let mut app = AppBuilder::new()
        .with_game_plugins(notice_column_plugin)
        .build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.add_systems(
        PostUpdate,
        draw_the_column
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
    actions.extend([
        EventActionConfig::Objective(ObjectiveActionConfig::new(DONE_ID, DONE_MESSAGE)),
        EventActionConfig::Objective(ObjectiveActionConfig::new(HELD_ID, HELD_MESSAGE)),
        EventActionConfig::ObjectiveChipHold(ObjectiveChipHoldActionConfig {
            id: HELD_ID.to_string(),
        }),
    ]);
    commands.trigger(LoadScenario(ScenarioConfig {
        description: "Notice Column Sandbox".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: false,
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

/// `1`: the open world's observer crossed into [`SECTOR`].
fn cross_the_sector(world: &mut World) {
    world.write_message(SectorCrossed {
        from: SectorCoord::ORIGIN,
        to: SECTOR,
    });
}

/// `2`: the first objective completes, as a scenario handler completes it.
fn complete_the_objective(world: &mut World) {
    world
        .resource_mut::<NovaEventWorld>()
        .remove_objective(DONE_ID);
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
        (KeyCode::Digit1, cross_the_sector),
        (KeyCode::Digit2, complete_the_objective),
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

/// The panel: the column's lines as the HUD holds them.
fn draw_the_column(world: &mut World) {
    let lines = hud_notice_lines(world);
    let mut panel = world.resource_mut::<DiagnosticsPanel>();
    if lines.is_empty() {
        panel.line("Notice column: none");
    }
    for line in lines {
        panel.line(format!("{:?} at {:.1} s", line.line, line.age_secs));
    }
    panel.hint("1", "sector crossing");
    panel.hint("2", "complete the objective");
    panel.hint("3", "take 4 iron ore");
    panel.hint("4", "goal step met");
    panel.hint("5", "DOCK too far");
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS};
    use nova_ui::{
        hud::ChipTone,
        prelude::bottom_edge_px,
        theme::{ActiveUiTheme, SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    };

    use super::*;

    /// Seconds the walk gives the void to load.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a state or a theme gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 10;
    /// Virtual seconds the fade state waits before its newest line posts, so
    /// the older lines fade while it holds.
    const FADE_LEAD_SECS: f32 = 2.0;
    /// The themes each state is shot in, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (PHOSPHOR_THEME_ID, "phosphor"),
        (HARDWARE_THEME_ID, "hardware"),
    ];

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

    /// The column's lines as `(kind, whole line)`, oldest first.
    fn kinds(world: &World) -> Vec<(Option<HudNoticeType>, String)> {
        hud_notice_lines(world)
            .into_iter()
            .map(|line| {
                let kind = match &line.line {
                    HudNoticeLineType::Text { kind, .. } => Some(*kind),
                    HudNoticeLineType::Pickup(_) => None,
                };
                (kind, line.read(world))
            })
            .collect()
    }

    /// The drawn line chips under the column, top first: each with its
    /// texts, their colors and whether the chip's strike rule is drawn.
    fn drawn(world: &mut World) -> Vec<Vec<(String, Color, bool)>> {
        let column = world
            .query_filtered::<&Children, With<HudNoticeColumnMarker>>()
            .iter(world)
            .next()
            .map(|children| children.iter().collect::<Vec<_>>())
            .unwrap_or_default();
        column
            .into_iter()
            .filter(|chip| world.get::<HudNoticeLineMarker>(*chip).is_some())
            .map(|chip| {
                let parts = world
                    .get::<Children>(chip)
                    .map(|parts| parts.iter().collect::<Vec<_>>())
                    .unwrap_or_default();
                // A rule that lays out under a pixel does not draw, so the
                // rule counts only at a whole pixel high and across the text.
                let struck = parts.iter().any(|part| {
                    world.get::<HudNoticeStrike>(*part).is_some()
                        && world
                            .get::<ComputedNode>(*part)
                            .is_some_and(|rule| rule.size().y >= 1.0 && rule.size().x > 1.0)
                });
                parts
                    .into_iter()
                    .filter_map(|word| {
                        let text = world.get::<Text>(word)?;
                        let color = world.get::<TextColor>(word)?;
                        Some((text.0.clone(), color.0, struck))
                    })
                    .collect()
            })
            .collect()
    }

    /// Assert the drawn column matches the lines in order, each word in its
    /// tone at full strength, only the completed objective struck, and the
    /// column standing under the stack's last chip.
    fn assert_the_column(world: &mut World, what: &str, want: &[(Option<HudNoticeType>, &str)]) {
        let shown = kinds(world);
        let want: Vec<(Option<HudNoticeType>, String)> = want
            .iter()
            .map(|(kind, line)| (*kind, (*line).to_string()))
            .collect();
        assert_eq!(
            shown, want,
            "notice_column_sandbox: the {what} column holds its lines in order"
        );
        let theme = world.resource::<ActiveUiTheme>().clone();
        let chips = drawn(world);
        assert_eq!(
            chips.len(),
            want.len(),
            "notice_column_sandbox: the {what} column draws a chip per line: {chips:?}"
        );
        for ((kind, line), words) in want.iter().zip(&chips) {
            let tone = match kind {
                Some(HudNoticeType::Plain) | None => ChipTone::Readout,
                Some(HudNoticeType::Job | HudNoticeType::ObjectiveDone) => ChipTone::Amber,
            };
            let read: Vec<&str> = words.iter().map(|(text, ..)| text.as_str()).collect();
            assert_eq!(
                read.join(" "),
                *line,
                "notice_column_sandbox: the {what} chip reads its line"
            );
            for (index, (text, color, struck)) in words.iter().enumerate() {
                let ink = if index == 0 {
                    tone.text(&theme)
                } else {
                    tone.unit(&theme)
                };
                assert_eq!(
                    *color, ink,
                    "notice_column_sandbox: '{text}' draws in its tone's ink"
                );
                assert_eq!(
                    *struck,
                    *kind == Some(HudNoticeType::ObjectiveDone),
                    "notice_column_sandbox: only a completed objective is struck: '{text}'"
                );
            }
        }
        let stack_bottom = world
            .query_filtered::<(&Node, &ComputedNode), With<ObjectiveStackHudMarker>>()
            .iter(world)
            .map(|(node, computed)| (bottom_edge_px(node, computed), computed.size().y))
            .next()
            .expect("notice_column_sandbox: the objective stack stands");
        assert!(
            stack_bottom.1 > 0.0,
            "notice_column_sandbox: the held chip shows in the stack"
        );
        let column_top = world
            .query_filtered::<&Node, With<HudNoticeColumnMarker>>()
            .iter(world)
            .next()
            .map(|node| node.top)
            .expect("notice_column_sandbox: the column stands");
        assert!(
            matches!(column_top, Val::Px(top) if top > stack_bottom.0),
            "notice_column_sandbox: the column {column_top:?} stands under the stack's \
             bottom {}",
            stack_bottom.0
        );
        info!("notice_column_sandbox: PASS the {what} column reads {shown:?}");
    }

    /// Shoot the column in `state` in both themes, then go back to phosphor.
    fn shoot_both(
        script: AutopilotPlugin<GameStates>,
        state: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let mut script = script;
        for (theme, tag) in THEMES {
            let shot = format!("notices-{state}-{tag}.png");
            let written = shot.clone();
            script = script
                .step(format!(
                    "notice column sandbox: switch to {tag} for {state}"
                ))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("notice column sandbox: settle {tag} for {state}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("notice column sandbox: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(written))
                .deadline(SHOT_DEADLINE_SECS)
                .add();
        }
        script
            .step(format!(
                "notice column sandbox: back to phosphor after {state}"
            ))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
            })
            .until(when(|world| {
                world.resource::<ActiveUiTheme>().id() == PHOSPHOR_THEME_ID
            }))
            .deadline(BEAT_SECS)
            .add()
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let sector = format!("SECTOR {SECTOR} - FIRST VISIT");
        let done = DONE_MESSAGE.to_uppercase();
        let pickup = format!("+ {PICKUP_COUNT} IRON ORE ({PICKUP_HOLD_TOTAL})");
        let goal = "GOAL-1 done: hand in".to_string();
        let column = [
            (Some(HudNoticeType::Plain), sector.clone()),
            (Some(HudNoticeType::ObjectiveDone), done.clone()),
            (None, pickup),
        ];
        let capped = [
            (Some(HudNoticeType::Plain), sector),
            (Some(HudNoticeType::ObjectiveDone), done),
            (Some(HudNoticeType::Job), goal),
        ];
        let script = AutopilotPlugin::<GameStates>::new()
            .step("notice column sandbox: load the void")
            .enter(GameStates::Loading)
            .until(when(|world| {
                player(world).is_some()
                    && world
                        .try_query_filtered::<(), With<HudNoticeColumnMarker>>()
                        .is_some_and(|mut q| q.iter(world).next().is_some())
                    && world
                        .get_resource::<GameObjectives>()
                        .is_some_and(|objectives| objectives.objectives.len() == 2)
            }))
            .deadline(LOAD_SECS)
            .add()
            // One event a beat, as the keys raise them: posters on the
            // same frame join in their systems' order, not in this one.
            .step("notice column sandbox: cross the sector")
            .on_enter(cross_the_sector)
            .until(when(|world| hud_notice_lines(world).len() == 1))
            .deadline(BEAT_SECS)
            .add()
            .step("notice column sandbox: complete the objective")
            .on_enter(complete_the_objective)
            .until(when(|world| hud_notice_lines(world).len() == 2))
            .deadline(BEAT_SECS)
            .add()
            .step("notice column sandbox: take the ore")
            .on_enter(take_the_ore)
            .until(when(|world| hud_notice_lines(world).len() == 3))
            .deadline(BEAT_SECS)
            .add()
            .step("notice column sandbox: hold the clock for the column")
            .on_enter(virtual_paused(true))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("notice column sandbox: check the column")
            .on_enter(move |world: &mut World| {
                let want: Vec<_> = column
                    .iter()
                    .map(|(kind, line)| (*kind, line.as_str()))
                    .collect();
                assert_the_column(world, "first", &want);
            })
            .add();
        let script = shoot_both(script, "column")
            .step("notice column sandbox: a fourth line")
            .on_enter(meet_the_goal_step)
            .until(when(|world| {
                hud_notice_lines(world).last().is_some_and(|line| {
                    matches!(
                        line.line,
                        HudNoticeLineType::Text {
                            kind: HudNoticeType::Job,
                            ..
                        }
                    )
                })
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("notice column sandbox: settle the capped column")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("notice column sandbox: check the cap")
            .on_enter(move |world: &mut World| {
                let want: Vec<_> = capped
                    .iter()
                    .map(|(kind, line)| (*kind, line.as_str()))
                    .collect();
                assert_the_column(world, "capped", &want);
            })
            .add();
        let script = shoot_both(script, "cap")
            .step("notice column sandbox: let the lines age")
            .on_enter(virtual_paused(false))
            .until(when(|world| {
                hud_notice_lines(world)
                    .first()
                    .is_some_and(|line| line.age_secs >= FADE_LEAD_SECS)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("notice column sandbox: a refusal joins, then the oldest fade")
            .on_enter(press_dock_too_far)
            // The first frame past the dwell holds the clock: each frame
            // moves virtual time 0.25 s at most, inside the 0.4 s fade.
            .each(|world: &mut World, _, _| {
                let fading = hud_notice_lines(world)
                    .first()
                    .is_some_and(|line| line.age_secs > 4.0);
                if fading {
                    world.resource_mut::<Time<Virtual>>().pause();
                }
            })
            .until(when(|world| world.resource::<Time<Virtual>>().is_paused()))
            .deadline(BEAT_SECS)
            .add()
            .step("notice column sandbox: settle the fade")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("notice column sandbox: check the fade")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    hud_notice_texts(world),
                    [
                        DONE_MESSAGE.to_uppercase(),
                        "GOAL-1 done: hand in".to_string(),
                        "DOCK: TOO FAR".to_string(),
                    ],
                    "notice_column_sandbox: with no pickup, the refusal pushed the sector line out"
                );
                let alphas: Vec<f32> = drawn(world)
                    .iter()
                    .map(|words| words[0].1.alpha())
                    .collect();
                let rest = alphas[2];
                assert!(
                    alphas[0] > 0.0 && alphas[0] < rest && rest > 0.0,
                    "notice_column_sandbox: the oldest line fades while the newest holds: \
                     {alphas:?}"
                );
                info!("notice_column_sandbox: PASS the oldest line fades: {alphas:?}");
            })
            .add();
        shoot_both(script, "fade")
    }
}
