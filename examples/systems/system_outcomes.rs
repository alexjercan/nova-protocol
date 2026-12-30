//! system_outcomes: the whole outcome arc, composed and walked in a live app.
//!
//! Die -> the Defeat overlay -> Retry -> a demonstrably CLEAN reload -> kill
//! the hostile -> the objective completes and the CHECKPOINT lands -> the
//! scene of the victory plays under the overlay and the game freezes at its end
//! -> Continue -> the next scenario is loaded. Five systems (chaining, Defeat,
//! Retry reload-clean, Victory + CHECKPOINT, `OnOutcome`) that are each pinned
//! headlessly in unit tests, here in ONE rendered run through the real buttons.
//!
//! The fixtures are two ~50-line `ScenarioConfig` values built in Rust, not
//! shipped story RON: the compiler catches scenario-grammar changes, and the
//! run never needs touching when the campaign is rebalanced. Neither is
//! shipped content, so neither reaches a player's Scenarios picker.
//!
//! A CHECKPOINT is not a type. It is `Outcome(Victory)` plus a LINGERING
//! `NextScenario` queued in the same handler, observable as
//! `NovaEventWorld::next_scenario` and released by exactly what the overlay's
//! Continue/Retry button calls.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_outcomes --features debug
//! # look for: `outcomes: defeat overlay up, retrying`,
//! #           `outcomes: reload is clean`,
//! #           `outcomes: victory + checkpoint queued for 'outcome_probe_b'`,
//! #           `outcomes: the victory scene froze at its end`,
//! #           `outcomes: chained into outcome_probe_b`,
//! #           `autopilot: cycle complete, no panic`
//! ```

use bevy::prelude::*;
use clap::Parser;
use nova_authoring::scenario_helpers::number;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "system_outcomes")]
#[command(version = "1.0.0")]
#[command(about = "The composed outcome arc: Defeat, Retry, Victory, CHECKPOINT and the chain. Autopilot-only correctness range", long_about = None)]
struct Cli;

/// The scenario the run boots into and retries.
const SCENARIO_A: &str = "outcome_probe_a";

/// The chain target the CHECKPOINT queues.
const SCENARIO_B: &str = "outcome_probe_b";

/// The scenario object ids the script kills and waits on.
const PLAYER_ID: &str = "player_ship";
const HOSTILE_ID: &str = "hostile";

/// The objective scenario A posts and completes on the kill.
const OBJECTIVE_ID: &str = "clear_the_hostile";

/// How long the scene of the victory plays, on the scenario clock.
const VICTORY_SCENE_SECS: f64 = 3.0;

/// The first step's name, so `loop_from` restarts the cycle at the scene
/// reload without repeating the string.
#[cfg(feature = "debug")]
const LOAD_STEP: &str = "load the outcome probe";

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    // NovaMenuPlugin explicitly: the outcome overlay and its buttons live in
    // nova_menu, and `with_game_plugins` turns the menu plugin OFF (it also
    // owns the boot-into-MainMenu handoff, which this run must not take - it
    // goes Loading -> Playing). The plugin is built to stand alone in slim
    // apps, so adding it without the menu boot is supported, not a hack.
    let mut app = AppBuilder::new()
        .with_game_plugins((custom_plugin, NovaMenuPlugin))
        .build();

    // Headless smoke-test harness: strictly linear beats, each waiting on a
    // world predicate the arc itself produces (an outcome, an overlay entity, a
    // re-seeded variable, a loaded scenario id) rather than on a guessed
    // duration. A shown outcome PAUSES virtual time, so a wall-clock beat after
    // the overlay would measure nothing; every beat past the kill is a world
    // observation for that reason as much as for llvmpipe.
    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_screenshot(
            nova_protocol::nova_debug::harness::AutopilotPlugin::<GameStates>::new()
                // Both fixtures seed `player_down`, so waiting for the ship AND
                // the seed is also the gate a looped scene reload needs: the
                // old cycle's variables outlive the load replacing them
                // (ScenarioLoaded fires BEFORE OnStart runs).
                .step(LOAD_STEP)
                .enter(GameStates::Loading)
                .until(and(
                    player_ship_present(),
                    scenario_variable_is("player_down", 0.0),
                ))
                .deadline(30.0)
                .add()
                // The scene is live again: close the reload interval so a frame
                // capture excludes it. A no-op on the first cycle.
                .step("close the reload interval")
                .on_enter(nova_probe::capture_reload_end)
                .add()
                // LOSE first. Overkill on the ship ROOT is the production
                // damage entry point; the declarative alternative (a scenario
                // action that damages the player) does not exist.
                .step("die to the overkill")
                .on_enter(kill_object(PLAYER_ID))
                .until(defeat_overlay_up())
                .deadline(20.0)
                .add()
                .step("report the defeat overlay")
                .on_enter(report_defeat_overlay)
                .add()
                // Only the victory has a scene, so the defeat stands still.
                .step("freeze behind the defeat")
                .until(game_is_frozen())
                .deadline(5.0)
                .add()
                // Retry through the real button. The reload is clean when the
                // outcome is gone, a FRESH player ship is up, the hostile is
                // back and the death latch has been re-seeded to zero - the
                // last one is what proves OnStart ran again rather than the old
                // event world surviving.
                .step("retry into a clean reload")
                .on_enter(activate_named("Outcome Primary Button"))
                .until(and(
                    and(outcome_cleared(), player_ship_present()),
                    and(
                        object_present(HOSTILE_ID),
                        scenario_variable_is("player_down", 0.0),
                    ),
                ))
                .deadline(20.0)
                .add()
                .step("report the clean reload")
                .on_enter(report_clean_reload)
                .add()
                // WIN. The kill completes the objective and posts
                // Victory + the lingering chain - the CHECKPOINT.
                .step("kill the hostile")
                .on_enter(kill_object(HOSTILE_ID))
                .until(victory_overlay_up())
                .deadline(20.0)
                .add()
                .step("report the victory checkpoint")
                .on_enter(report_victory_checkpoint)
                .add()
                .step("play the victory scene to its end")
                .on_enter(report_live_scene)
                .until(game_is_frozen())
                .deadline(20.0)
                .add()
                .step("report the frozen scene")
                .on_enter(report_frozen_scene)
                .add()
                // Continue through the same button, and end on B actually being
                // the loaded scenario rather than on the switch being queued.
                .step("continue into the chained scenario")
                .on_enter(activate_named("Outcome Primary Button"))
                .until(and(
                    current_scenario_is(SCENARIO_B),
                    scenario_variable_is("in_probe_b", 1.0),
                ))
                .deadline(20.0)
                .add()
                // The script's last beat: `nova_screenshot` appends the
                // capture beat behind it, and the driver reports done after
                // that - so a clean pass ends here rather than idling out a
                // runway.
                .step("report the chain")
                .on_enter(report_chain)
                .add()
                // Enrolled in capture looping: when a SCREENSHOT capture outlives
                // the script the scene reloads and the arc replays, so what is
                // shot is the live arc rather than an idle tail.
                .loop_from(LOAD_STEP)
                .on_loop(reload_the_probe),
        ));
        app.add_plugins(assert_scenario_loaded(SCENARIO_A));
        // Run-timeline recorder (inert unless NOVA_PROBE_TIMELINE names an output
        // path): the beats below push markers, so an armed run reads
        // "die -> retry -> kill -> continue" beside the scenario's own events.
        // `hostile_down` is one-way across the run. `player_down` is not: Retry
        // intentionally re-seeds it to 0.
        // No frame-time claim. Every arc this range walks ENDS - in a defeat
        // frame, in a victory frame - and a shown outcome stops `Time<Virtual>`,
        // which a capture correctly refuses to measure. The window would have to
        // close before the first death, four frames into a 180-frame warmup.
        app.add_plugins(
            nova_probe::NovaProbePlugin::default()
                .monotonic(["hostile_down"])
                .without_frametime(),
        );
    }

    app.run()
}

fn custom_plugin(app: &mut App) {
    // On assets-Loaded, not on Playing: `assert_scenario_loaded` checks the load
    // happened by OnEnter(Playing), and loading in that same schedule is an
    // unordered race against the check.
    app.add_systems(OnEnter(GameAssetsStates::Loaded), setup_probe);
}

/// Register BOTH fixtures in [`GameScenarios`], then boot into A.
///
/// The registration is load-bearing, not tidiness: a queued `NextScenario`
/// carries only an id, and the switch resolves it against this resource -
/// unloading to the menu on a miss. Without it, the Retry requeue and the
/// Continue chain would each silently drop out of the run. A shipped scenario
/// reaches the resource through the content-bundle merge; a code-built one has
/// to put itself there.
fn setup_probe(
    mut commands: Commands,
    mut scenarios: ResMut<GameScenarios>,
    game_assets: Res<GameAssets>,
) {
    let a = outcome_probe_a(&game_assets);
    let b = outcome_probe_b(&game_assets);
    scenarios.insert(a.id.clone(), a.clone());
    scenarios.insert(b.id.clone(), b);
    commands.trigger(LoadScenario::strict(a));
}

/// Filter an event down to one scenario object id.
fn by_id(id: &str) -> EventFilterConfig {
    EventFilterConfig::Entity(EntityFilterConfig {
        id: Some(id.to_string()),
        type_name: None,
        ..default()
    })
}

/// Scenario A: one player ship, one killable hostile, one objective, and the
/// two `OnDestroyed` handlers that turn a death into a Defeat-with-Retry and
/// the kill into a Victory-with-CHECKPOINT.
///
/// `auto_advance_secs` is deliberately absent from both outcomes: an overlay
/// that advances its own chain after N seconds would let the run pass without
/// the script's `Activate` ever being the cause - a vacuous proof of the exact
/// path this example exists to walk.
fn outcome_probe_a(game_assets: &GameAssets) -> ScenarioConfig {
    let ship = SpaceshipConfig {
        allegiance: None,
        controller: SpaceshipController::Player(PlayerControllerConfig::default()),
        design: ShipDesignSource::Inline(ShipDesign {
            sections: vec![
                SpaceshipSectionConfig {
                    id: "controller".to_string(),
                    position: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    source: SectionSource::prototype("base/basic_controller_section"),
                },
                SpaceshipSectionConfig {
                    id: "hull".to_string(),
                    position: Vec3::new(0.0, 0.0, 1.0),
                    rotation: Quat::IDENTITY,
                    source: SectionSource::prototype("base/reinforced_hull_section"),
                },
            ],
            ..default()
        }),
        ..default()
    };

    let hostile = SpaceshipConfig {
        controller: SpaceshipController::None,
        allegiance: Some(Allegiance::Enemy),
        design: ShipDesignSource::Inline(ShipDesign {
            sections: vec![SpaceshipSectionConfig {
                id: "target_hull".to_string(),
                position: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                source: SectionSource::prototype("base/light_hull_section"),
            }],
            ..default()
        }),
        ..default()
    };

    let events = vec![
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: vec![
                EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: PLAYER_ID.to_string(),
                        name: "Player Ship".to_string(),
                        position: Meters3::ZERO,
                        rotation: Quat::IDENTITY,
                    },
                    kind: ScenarioObjectKind::Spaceship(ship),
                }),
                EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: HOSTILE_ID.to_string(),
                        name: "Hostile".to_string(),
                        position: Meters3::new(0.0, 0.0, -400.0),
                        rotation: Quat::IDENTITY,
                    },
                    kind: ScenarioObjectKind::Spaceship(hostile),
                }),
                EventActionConfig::Objective(ObjectiveActionConfig::new(
                    OBJECTIVE_ID,
                    "Destroy the hostile",
                )),
                // The two latches. Seeded here and NOWHERE else, so their value
                // after a reload is the proof that OnStart ran again.
                EventActionConfig::VariableSet(VariableSetActionConfig {
                    key: "player_down".to_string(),
                    expression: number(0.0),
                }),
                EventActionConfig::VariableSet(VariableSetActionConfig {
                    key: "hostile_down".to_string(),
                    expression: number(0.0),
                }),
            ]
            // The scene lights itself: the engine spawns no light, so a
            // scenario that authors none renders black.
            .into_iter()
            .chain(ThreePointRig::around("arena", Meters3::ZERO, 2.0).actions())
            .collect(),
        },
        // The DEFEAT path. The requeue of A is what makes the overlay show a
        // Retry button at all: `primary` is None unless something is queued.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnDestroyed,
            once: None,
            filters: vec![by_id(PLAYER_ID)],
            actions: vec![
                EventActionConfig::VariableSet(VariableSetActionConfig {
                    key: "player_down".to_string(),
                    expression: number(1.0),
                }),
                EventActionConfig::Outcome(OutcomeActionConfig::new(
                    ScenarioOutcomeKind::Defeat,
                    "Hull breached.",
                )),
                EventActionConfig::NextScenario(NextScenarioActionConfig {
                    scenario_id: SCENARIO_A.to_string(),
                    linger: true,
                    delay: None,
                }),
            ],
        },
        // The VICTORY path, and the CHECKPOINT: `Outcome(Victory)` plus a
        // LINGERING `NextScenario` in the same handler. `linger: true` is
        // required rather than stylistic - the scenario lint warns on an
        // `Outcome` composed with a non-lingering switch, because the instant
        // cut tears the scenario down before the overlay can show.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnDestroyed,
            once: None,
            filters: vec![by_id(HOSTILE_ID)],
            actions: vec![
                EventActionConfig::VariableSet(VariableSetActionConfig {
                    key: "hostile_down".to_string(),
                    expression: number(1.0),
                }),
                EventActionConfig::ObjectiveComplete(ObjectiveCompleteActionConfig {
                    id: OBJECTIVE_ID.to_string(),
                }),
                EventActionConfig::Outcome(OutcomeActionConfig::new(
                    ScenarioOutcomeKind::Victory,
                    "Hostile cleared.",
                )),
                EventActionConfig::NextScenario(NextScenarioActionConfig {
                    scenario_id: SCENARIO_B.to_string(),
                    linger: true,
                    delay: None,
                }),
            ],
        },
        // The scene of the victory. Authored skippable: the engine must refuse
        // the skip under an outcome all the same.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnOutcome,
            once: None,
            filters: vec![EventFilterConfig::Expression(ExpressionFilterConfig(
                "event.victory == true".parse().expect("a condition"),
            ))],
            actions: vec![EventActionConfig::Cinematic(CinematicActionConfig {
                key: "victory_scene".to_string(),
                skippable: true,
                steps: vec![
                    SequenceStepConfig {
                        after: Some(0.0),
                        actions: vec![EventActionConfig::SetCameraAnchor(
                            SetCameraAnchorActionConfig {
                                anchor: PLAYER_ID.to_string(),
                                offset: Meters3::new(60.0, 25.0, 60.0),
                                frame: CameraOffsetFrame::World,
                                look_at: CameraLookAtConfig::Anchor,
                                blend: None,
                            },
                        )],
                        ..default()
                    },
                    SequenceStepConfig {
                        after: Some(VICTORY_SCENE_SECS),
                        ..default()
                    },
                ],
            })],
        },
    ];

    ScenarioConfig {
        description: "Die for the Defeat overlay, kill for the Victory checkpoint.".to_string(),
        events,
        ..ScenarioConfig::new(
            SCENARIO_A.to_string(),
            "Outcome Probe A".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// Scenario B: the chain target. One object and one variable seeded on
/// `OnStart`, so the chain's ARRIVAL is observable rather than inferred from
/// the switch having been queued.
fn outcome_probe_b(game_assets: &GameAssets) -> ScenarioConfig {
    let events = vec![ScenarioEventConfig {
        label: None,
        position: None,
        name: EventConfig::OnStart,
        once: None,
        filters: vec![],
        actions: vec![
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "chain_marker".to_string(),
                    name: "Chain Marker".to_string(),
                    position: Meters3::new(0.0, 0.0, -300.0),
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Beacon(BeaconConfig {
                    label: "ARRIVED".to_string(),
                    radius: Meters(15.0),
                    color: Color::srgb(0.3, 0.9, 0.9),
                    area_radius: None,
                    lock_signature: None,
                }),
            }),
            EventActionConfig::VariableSet(VariableSetActionConfig {
                key: "in_probe_b".to_string(),
                expression: number(1.0),
            }),
        ],
    }];

    ScenarioConfig {
        description: "The chain target, so the CHECKPOINT's arrival is observable.".to_string(),
        events,
        ..ScenarioConfig::new(
            SCENARIO_B.to_string(),
            "Outcome Probe B".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// Restart the cycle on an autopilot loop: mark the reload interval and
/// re-trigger scenario A. The step after the loop point closes the interval
/// once the fixture has re-seeded itself.
///
/// The loader has inserted the game assets before this loop point.
#[cfg(feature = "debug")]
fn reload_the_probe(world: &mut World) {
    let scenario = outcome_probe_a(world.resource::<GameAssets>());
    nova_probe::capture_reload_begin(world);
    world.trigger(LoadScenario::strict(scenario));
}

/// The live outcome kind, if one is declared.
#[cfg(feature = "debug")]
fn outcome_kind(world: &World) -> Option<ScenarioOutcomeKind> {
    world
        .get_resource::<CurrentOutcome>()
        .and_then(|outcome| outcome.0.as_ref())
        .map(|config| config.outcome)
}

/// The entity carrying `name`, if any - how the script finds the real overlay
/// button instead of clicking screen coordinates.
#[cfg(feature = "debug")]
fn entity_by_name(world: &mut World, name: &str) -> Option<Entity> {
    let mut query = world.query::<(Entity, &Name)>();
    query
        .iter(world)
        .find(|(_, live)| live.as_str() == name)
        .map(|(entity, _)| entity)
}

/// Advance once `kind` is declared AND the overlay's primary button exists.
///
/// Never the outcome alone: the outcome resource lands a frame before the
/// overlay spawns (a PostUpdate write, synced next Update), so gating on the
/// resource is a race against the button the next beat presses.
///
/// The button rather than the overlay, because the overlay is not enough. Both
/// spawn in one command batch (`crates/nova_menu/src/outcome.rs`), so there is
/// no lag BETWEEN them - but the button is conditional on something being
/// queued, so an overlay can exist without one. Waiting on the button makes a
/// fixture that forgets its lingering `NextScenario` stall on a named step
/// instead of panicking in the next beat's `activate_named`.
#[cfg(feature = "debug")]
fn outcome_overlay_up(
    kind: ScenarioOutcomeKind,
) -> std::sync::Arc<dyn Fn(&World) -> bool + Send + Sync> {
    std::sync::Arc::new(move |world: &World| {
        outcome_kind(world) == Some(kind)
            && world.try_query::<&Name>().is_some_and(|mut query| {
                query
                    .iter(world)
                    .any(|name| name.as_str() == "Outcome Primary Button")
            })
    })
}

#[cfg(feature = "debug")]
fn defeat_overlay_up() -> std::sync::Arc<dyn Fn(&World) -> bool + Send + Sync> {
    outcome_overlay_up(ScenarioOutcomeKind::Defeat)
}

#[cfg(feature = "debug")]
fn victory_overlay_up() -> std::sync::Arc<dyn Fn(&World) -> bool + Send + Sync> {
    outcome_overlay_up(ScenarioOutcomeKind::Victory)
}

/// Advance once no outcome is declared - the first half of "the reload is
/// clean", since scenario teardown is what clears it.
#[cfg(feature = "debug")]
fn outcome_cleared() -> std::sync::Arc<dyn Fn(&World) -> bool + Send + Sync> {
    std::sync::Arc::new(|world: &World| outcome_kind(world).is_none())
}

/// Advance once a scenario-scoped object carries `id`.
#[cfg(feature = "debug")]
fn object_present(id: &'static str) -> std::sync::Arc<dyn Fn(&World) -> bool + Send + Sync> {
    std::sync::Arc::new(move |world: &World| {
        world
            .try_query_filtered::<&EntityId, With<ScenarioScopedMarker>>()
            .is_some_and(|mut query| query.iter(world).any(|live| live.0 == id))
    })
}

/// Advance once `id` is the LOADED scenario - the chain's arrival, not its
/// queueing.
#[cfg(feature = "debug")]
fn current_scenario_is(id: &'static str) -> std::sync::Arc<dyn Fn(&World) -> bool + Send + Sync> {
    std::sync::Arc::new(move |world: &World| {
        world
            .get_resource::<CurrentScenario>()
            .and_then(|current| current.0.as_ref())
            .is_some_and(|live| live.id == id)
    })
}

/// Kill the scenario object `id` with an overkill through the production damage
/// entry point, aimed at the node that actually carries the `Health`.
///
/// The range uses ships on both sides. Walking to the nearest health bearer
/// keeps the helper valid while their aggregate pools finish assembling.
#[cfg(feature = "debug")]
fn kill_object(id: &'static str) -> impl Fn(&mut World) + Send + Sync + 'static {
    move |world: &mut World| {
        let root = {
            let mut query =
                world.query_filtered::<(Entity, &EntityId), With<ScenarioScopedMarker>>();
            query
                .iter(world)
                .find(|(_, live)| live.0 == id)
                .map(|(entity, _)| entity)
        };
        let root = root.unwrap_or_else(|| panic!("outcomes: no scenario object '{id}' to kill"));
        let target = health_bearer(world, root)
            .unwrap_or_else(|| panic!("outcomes: scenario object '{id}' carries no Health"));
        let t = world.resource::<Time>().elapsed_secs();
        nova_probe::probe_marker(world, "beat: kill", serde_json::json!({ "t": t, "id": id }));
        world.trigger(HealthApplyDamage {
            entity: target,
            source: None,
            amount: 1e6,
        });
    }
}

/// The nearest `Health`-carrying node at or beneath `entity`, depth first.
#[cfg(feature = "debug")]
fn health_bearer(world: &World, entity: Entity) -> Option<Entity> {
    if world.get::<Health>(entity).is_some() {
        return Some(entity);
    }
    let children: Vec<Entity> = world
        .get::<Children>(entity)
        .map(|children| children.iter().collect())
        .unwrap_or_default();
    children
        .into_iter()
        .find_map(|child| health_bearer(world, child))
}

/// Press the overlay button named `name` the way the widget layer does.
/// Deliberately not a `click_at` on screen coordinates: this run proves the
/// mechanics behind the button, and a coordinate click would make it a layout
/// test that fails for unrelated reasons.
#[cfg(feature = "debug")]
fn activate_named(name: &'static str) -> impl Fn(&mut World) + Send + Sync + 'static {
    move |world: &mut World| {
        let button = entity_by_name(world, name)
            .unwrap_or_else(|| panic!("outcomes: the overlay has no '{name}'"));
        let t = world.resource::<Time>().elapsed_secs();
        nova_probe::probe_marker(
            world,
            "beat: activate",
            serde_json::json!({ "t": t, "button": name }),
        );
        world.trigger(bevy::ui_widgets::Activate { entity: button });
    }
}

/// The Defeat arc's first landmark, reported where the next beat's button is
/// already known to exist - the step's predicate held the Defeat outcome and
/// the button before this ran.
#[cfg(feature = "debug")]
fn report_defeat_overlay(world: &mut World) {
    let t = world.resource::<Time>().elapsed_secs();
    nova_probe::probe_marker(world, "beat: defeat overlay", serde_json::json!({ "t": t }));
    nova_probe::probe_marker(
        world,
        "outcome: the defeat overlay comes up on death",
        serde_json::json!({}),
    );
    info!("outcomes: defeat overlay up, retrying");
}

/// The Retry landed on a genuinely fresh scenario: the step's predicate already
/// held the ship, the hostile and the re-seeded latch, so this only records it
/// and pins the one thing a predicate cannot - that no outcome survived.
#[cfg(feature = "debug")]
fn report_clean_reload(world: &mut World) {
    assert!(
        outcome_kind(world).is_none(),
        "outcomes: the Retry reload must clear the outcome"
    );
    nova_probe::probe_marker(
        world,
        "outcome: the retry reload clears the outcome",
        serde_json::json!({}),
    );
    info!("outcomes: reload is clean - fresh ship, hostile back, latch re-seeded");
}

/// The CHECKPOINT, asserted where it is observable: the objective left the HUD
/// list and a LINGERING switch to B is queued next to the Victory.
#[cfg(feature = "debug")]
fn report_victory_checkpoint(world: &mut World) {
    let objectives = world.resource::<GameObjectives>();
    assert!(
        !objectives
            .objectives
            .iter()
            .any(|objective| objective.id == OBJECTIVE_ID),
        "outcomes: the kill must complete objective '{OBJECTIVE_ID}'"
    );
    let next = world
        .resource::<NovaEventWorld>()
        .next_scenario
        .clone()
        .expect("outcomes: a Victory CHECKPOINT queues the next scenario");
    assert_eq!(
        next.scenario_id, SCENARIO_B,
        "outcomes: the CHECKPOINT must queue the chain target"
    );
    assert!(
        next.linger,
        "outcomes: the queued switch must LINGER, or the overlay never shows"
    );
    nova_probe::probe_marker(
        world,
        "outcome: the kill completes the objective",
        serde_json::json!({}),
    );
    nova_probe::probe_marker(
        world,
        "outcome: the checkpoint queues the chain target",
        serde_json::json!({}),
    );
    nova_probe::probe_marker(
        world,
        "outcome: the queued switch lingers",
        serde_json::json!({}),
    );
    info!("outcomes: victory + checkpoint queued for '{SCENARIO_B}'");
}

/// Advance once the game stands still behind the overlay.
#[cfg(feature = "debug")]
fn game_is_frozen() -> std::sync::Arc<dyn Fn(&World) -> bool + Send + Sync> {
    std::sync::Arc::new(|world: &World| {
        *world.resource::<State<PauseStates>>().get() == PauseStates::Paused
            && world.resource::<Time<Virtual>>().is_paused()
    })
}

/// When the victory scene was first seen, on the clock that a freeze stops.
#[cfg(feature = "debug")]
#[derive(Resource)]
struct VictorySceneSeen(f32);

/// The overlay is up and the world still runs under it.
#[cfg(feature = "debug")]
fn report_live_scene(world: &mut World) {
    assert!(
        world.resource::<OutcomePlaysOn>().0,
        "outcomes: the victory scene must play under the overlay"
    );
    assert!(
        !world.resource::<Time<Virtual>>().is_paused(),
        "outcomes: the clocks must run while the victory scene plays"
    );
    let now = world.resource::<Time<Virtual>>().elapsed_secs();
    world.insert_resource(VictorySceneSeen(now));
}

/// The scene ran for its authored time, then the game froze with the overlay
/// still up.
#[cfg(feature = "debug")]
fn report_frozen_scene(world: &mut World) {
    let seen = world.resource::<VictorySceneSeen>().0;
    let played = world.resource::<Time<Virtual>>().elapsed_secs() - seen;
    assert!(
        f64::from(played) > VICTORY_SCENE_SECS / 2.0,
        "outcomes: the game froze {played} s into the victory scene"
    );
    assert_eq!(outcome_kind(world), Some(ScenarioOutcomeKind::Victory));
    nova_probe::probe_marker(
        world,
        "outcome: the victory scene plays under the overlay, then the game freezes",
        serde_json::json!({ "played": played }),
    );
    info!("outcomes: the victory scene froze at its end, {played:.1} s after the overlay");
}

/// The script's last beat: Continue actually loaded B.
#[cfg(feature = "debug")]
fn report_chain(world: &mut World) {
    nova_probe::probe_marker(
        world,
        "outcome: continue loads the chained scenario",
        serde_json::json!({}),
    );
    info!("outcomes: chained into {SCENARIO_B}");
    let t = world.resource::<Time>().elapsed_secs();
    nova_probe::probe_marker(
        world,
        "beat: done",
        serde_json::json!({ "t": t, "scenario": SCENARIO_B }),
    );
}
