//! drill_scenario_author: a scenario written here, with every word it can use.
//!
//! One handler listens to each event kind and counts it, handlers with each
//! filter kind count what they let through, and one long sequence turns over
//! and over through the actions: orders, jobs of the hold, scenes, spawns and
//! timers. The drill then does to the world what the events are about. The
//! counts the scenario kept are held against the events the game fired.

#[path = "../shared/drill/mod.rs"]
pub mod drill;

use std::collections::BTreeMap;

use bevy::prelude::*;
use drill::{encounter_range::the_player, kit, mark, Beat, Boot, Drill};
use nova_authoring::scenario_helpers::prelude::*;
use nova_protocol::{
    nova_events::{engine::GameEvent, prelude::ShipOrderKind},
    nova_interface::pane::InterfacePaneType,
    prelude::*,
};

const PLATE: &str = "base/HullPlate";
const KIT: &str = "base/RepairKit";
/// What one turn of the script pays, gives and takes back.
const PAY: i32 = 125;
const GIVEN: u32 = 5;
const TAKEN: u32 = 2;
/// The steps of the script that are counted.
const STEPS: usize = 14;
/// The rings the player is put into, and their radius.
const RINGS: usize = 3;
const RING: Meters = Meters(150.0);
/// Kinds a void scenario can not reach: they need a generated world or a save.
/// The game refuses to start one that listens to a kind of the first sort.
const OUT_OF_REACH: [EventConfig; 13] = [
    EventConfig::OnJobAccepted,
    EventConfig::OnJobDone,
    EventConfig::OnJobHandedIn,
    EventConfig::OnJobDropped,
    EventConfig::OnGoalStepDone,
    EventConfig::OnGoalStepHandedIn,
    EventConfig::OnRelationChanged,
    EventConfig::OnSectorEntered,
    EventConfig::OnRefurbished,
    EventConfig::OnResearched,
    EventConfig::OnStationOrder,
    EventConfig::OnFleetOrder,
    EventConfig::OnResume,
];
/// Kinds the script and the drill make happen between them.
const PROVOKED: [EventConfig; 27] = [
    EventConfig::OnStart,
    EventConfig::OnUpdate,
    EventConfig::OnTimerEnd,
    EventConfig::OnEnter,
    EventConfig::OnExit,
    EventConfig::OnDamage,
    EventConfig::OnDefeated,
    EventConfig::OnDestroyed,
    EventConfig::OnNeutralized,
    EventConfig::OnActionRefused,
    EventConfig::OnCinematicFinished,
    EventConfig::OnCinematicSkipped,
    EventConfig::OnGotoStart,
    EventConfig::OnGotoComplete,
    EventConfig::OnStopComplete,
    EventConfig::OnTravelLockStart,
    EventConfig::OnTravelLockEnd,
    EventConfig::OnCombatLockStart,
    EventConfig::OnCombatLockEnd,
    EventConfig::OnDocked,
    EventConfig::OnUndocked,
    EventConfig::OnShipOrderComplete,
    EventConfig::OnShipOrderCanceled,
    EventConfig::OnShipOrderFailed,
    EventConfig::OnCreditsChanged,
    EventConfig::OnItemUsed,
    EventConfig::OnInterfaceOpened,
];

/// What the game fired and what the drill did, since the scenario started.
#[derive(Resource, Default)]
struct Fired {
    kinds: BTreeMap<String, u32>,
    /// Rings the player was put into and taken out of.
    entered: u32,
    left: u32,
    /// Ships and rocks the drill broke.
    disarmed: u32,
    rocks: u32,
    /// The balance and the plates before the first turn.
    credits: u32,
    plates: u32,
    /// Ships that lost their drives under an order.
    crippled: u32,
}

fn main() -> AppExit {
    Drill::new("drill_scenario_author", Boot::scene(scene))
        .setup(|app| {
            app.init_resource::<Fired>();
            kit::play_by_the_world_rules(app);
            app.add_observer(|event: On<GameEvent>, mut fired: ResMut<Fired>| {
                // The menu's own backdrop is a scenario too.
                if event.name() == "onstart" {
                    fired.kinds.clear();
                }
                *fired.kinds.entry(event.name().to_string()).or_default() += 1;
            });
        })
        .act("the script turns alone", 70.0, |world, beat| {
            if beat.every(10.0) {
                report(world);
            }
        })
        .enter(|world| {
            let player = the_player(world).expect("the scene has a player");
            let credits = kit::purse(world);
            let plates = kit::held(world, &PLATE.into());
            let mut fired = world.resource_mut::<Fired>();
            fired.credits = credits;
            fired.plates = plates;
            kit::steady(world, &[player]);
        })
        .check("the script came round", |world| {
            let (begun, ended) = (number_of(world, "turns"), number_of(world, "turned"));
            kit::claim(
                ended >= 1 && begun - ended <= 1,
                format!("{begun} turns begun, {ended} ended"),
            )
        })
        .act("in and out of the rings", 50.0, ring_to_ring)
        .check("each ring counted the player", the_rings_agree)
        .act("ships and rocks break", 60.0, break_things)
        .check("filters let through what they name", the_filters_agree)
        .act("the pilot's own events", 80.0, fly_by_hand)
        .enter(|world| {
            park_at_home(world);
            use_a_kit(world);
        })
        .act("docked and let go", 30.0, |world, beat| {
            if beat.every(6.0) {
                kit::sh(world, "cheats enable");
                kit::sh(world, "dock @player yard");
            }
            if kit::moment(beat, 6.0, 3.5) {
                kit::undock(world);
            }
            if beat.every(10.0) {
                report(world);
            }
        })
        .act("the last turns", 30.0, |world, beat| {
            if beat.every(10.0) {
                report(world);
            }
        })
        .enter(park_at_home)
        .check("every event reached its handler", every_event_was_heard)
        .check("every kind provoked was fired", |world| {
            let fired = &world.resource::<Fired>().kinds;
            let silent: Vec<&str> = PROVOKED
                .iter()
                .map(|kind| kind.name())
                .filter(|name| !fired.contains_key(&name.to_lowercase()))
                .collect();
            kit::claim(
                silent.is_empty(),
                format!(
                    "{} kinds fired of {}, silent: {silent:?}",
                    fired.len(),
                    EventConfig::COUNT
                ),
            )
        })
        .check("every step ran once a turn", |world| {
            let steps: Vec<u32> = (0..STEPS)
                .map(|step| number_of(world, &format!("step_{step}")))
                .collect();
            let ended = number_of(world, "turned");
            let ok = ended >= 3
                && steps.iter().all(|ran| *ran == ended || *ran == ended + 1)
                && steps.windows(2).all(|pair| pair[0] >= pair[1]);
            kit::claim(ok, format!("{ended} turns, steps {steps:?}"))
        })
        .check("the purse and the hold add up", the_script_paid)
        .check("a cancelled timer never rang", |world| {
            let (never, once) = (number_of(world, "never"), number_of(world, "once"));
            kit::claim(
                never == 0 && once == 1,
                format!("cancelled timer rang {never} times, the once handler {once} times"),
            )
        })
        .run()
}

/// Read a number the scenario keeps.
fn number_of(world: &World, key: &str) -> u32 {
    match world.resource::<NovaEventWorld>().get_variable(key) {
        Some(VariableLiteral::Number(value)) => *value as u32,
        other => panic!("drill: the scenario has no number '{key}', it has {other:?}"),
    }
}

fn heard(kind: EventConfig) -> String {
    format!("heard_{}", kind.name().to_lowercase())
}

/// A handler for `name` that runs `actions` where `filters` pass.
fn on(
    name: EventConfig,
    filters: Vec<EventFilterConfig>,
    actions: Vec<EventActionConfig>,
) -> ScenarioEventConfig {
    ScenarioEventConfig {
        label: None,
        position: None,
        name,
        once: None,
        filters,
        actions,
    }
}

fn type_named(name: &str) -> EventFilterConfig {
    EventFilterConfig::Entity(EntityFilterConfig {
        type_name: Some(name.to_string()),
        ..default()
    })
}

fn order_named(order: &str, kind: ShipOrderKind) -> EventFilterConfig {
    EventFilterConfig::ShipOrder(ShipOrderFilterConfig {
        order: Some(order.to_string()),
        ship: Some("picket".to_string()),
        kind: Some(kind),
    })
}

fn ring_at(ring: usize) -> Meters3 {
    Meters3::new(1_500.0 + 800.0 * ring as f32, 0.0, 0.0)
}

fn scene(world: &World) -> ScenarioConfig {
    let mut scenario = kit::void_scene(
        world,
        "drill_author",
        vec![
            kit::armed_player(world, "me", "base/light_freighter", Meters3::ZERO),
            kit::ai_ship(
                "picket",
                "base/patrol_picket",
                Allegiance::Neutral,
                Meters3::new(-800.0, 0.0, -400.0),
            ),
            kit::beacon("buoy", Meters3::new(0.0, 0.0, -600.0)),
            kit::station(
                "yard",
                Allegiance::Neutral,
                Meters3::new(0.0, -4_000.0, 0.0),
            ),
        ],
    );
    let counters = EventConfig::ALL
        .into_iter()
        .map(heard)
        .chain((0..STEPS).map(|step| format!("step_{step}")))
        .chain((0..RINGS).flat_map(|ring| [format!("in_{ring}"), format!("out_{ring}")]))
        .chain(
            [
                "turns",
                "turned",
                "never",
                "once",
                "paid",
                "refused",
                "rocks_gone",
                "others_gone",
                "either_gone",
                "prey_defeated",
                "scenes",
            ]
            .map(str::to_string),
        );
    let mut start: Vec<EventActionConfig> = counters.map(|key| set_number(key, 0.0)).collect();
    start.extend((0..RINGS).map(|ring| {
        EventActionConfig::CreateScenarioArea(ScenarioAreaConfig {
            id: format!("ring_{ring}"),
            name: format!("Ring {ring}"),
            position: ring_at(ring),
            rotation: Quat::IDENTITY,
            radius: RING,
        })
    }));
    start.push(start_timer("again", 2.0));
    // The seeds go first, so that no handler reads a number that is not there.
    scenario
        .events
        .insert(0, on(EventConfig::OnStart, vec![], start));
    scenario.events.extend(
        EventConfig::ALL
            .into_iter()
            .filter(|kind| !OUT_OF_REACH.contains(kind))
            .map(|kind| on(kind, vec![], vec![increment_variable(heard(kind))])),
    );
    scenario.events.extend(filtered_handlers());
    scenario.events.push(on(
        EventConfig::OnTimerEnd,
        vec![timer("again")],
        vec![sequence("script", script(world))],
    ));
    scenario
}

/// Handlers that let only a part of their events through, one for each filter
/// kind and combination.
fn filtered_handlers() -> Vec<ScenarioEventConfig> {
    let rock = || type_named("asteroid");
    let mut handlers = vec![
        on(
            EventConfig::OnDestroyed,
            vec![rock()],
            vec![increment_variable("rocks_gone")],
        ),
        on(
            EventConfig::OnDestroyed,
            vec![EventFilterConfig::Conditional(
                ConditionalFilterConfig::not(rock()),
            )],
            vec![increment_variable("others_gone")],
        ),
        on(
            EventConfig::OnDestroyed,
            vec![EventFilterConfig::Conditional(ConditionalFilterConfig::or(
                rock(),
                EventFilterConfig::Conditional(ConditionalFilterConfig::not(rock())),
            ))],
            vec![increment_variable("either_gone")],
        ),
        on(
            EventConfig::OnNeutralized,
            vec![EventFilterConfig::Conditional(
                ConditionalFilterConfig::and(
                    type_named("spaceship"),
                    // The script breaks this one, not the drill.
                    EventFilterConfig::Conditional(ConditionalFilterConfig::not(entity("victim"))),
                ),
            )],
            vec![increment_variable("prey_defeated")],
        ),
        on(
            EventConfig::OnTimerEnd,
            vec![timer("cancelled")],
            vec![increment_variable("never")],
        ),
        // Sums what the events say, to hold against the balance.
        on(
            EventConfig::OnCreditsChanged,
            vec![entity("me")],
            vec![set_variable(
                "paid",
                VariableExpressionNode::new_add(
                    VariableTermNode::new_factor(VariableFactorNode::new_name("paid")),
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_event_field("delta_cr"),
                    )),
                ),
            )],
        ),
        on(
            EventConfig::OnActionRefused,
            vec![EventFilterConfig::Expression(ExpressionFilterConfig(
                VariableConditionNode::new_equals(
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_event_field("reason"),
                    )),
                    VariableExpressionNode::new_term(VariableTermNode::new_factor(
                        VariableFactorNode::new_literal(VariableLiteral::String(
                            "short_items".to_string(),
                        )),
                    )),
                ),
            ))],
            vec![increment_variable("refused")],
        ),
        on(
            EventConfig::OnCinematicFinished,
            vec![scene_named("arrival")],
            vec![
                EventActionConfig::ReleaseCamera(ReleaseCameraActionConfig),
                EventActionConfig::ResumePlayerControl(ResumePlayerControlActionConfig),
                increment_variable("scenes"),
            ],
        ),
    ];
    handlers.push(ScenarioEventConfig {
        once: Some("only_once".into()),
        ..on(
            EventConfig::OnUpdate,
            vec![],
            vec![increment_variable("once")],
        )
    });
    for ring in 0..RINGS {
        for (kind, key) in [(EventConfig::OnEnter, "in"), (EventConfig::OnExit, "out")] {
            handlers.push(on(
                kind,
                vec![entity_pair(format!("ring_{ring}"), "me")],
                vec![increment_variable(format!("{key}_{ring}"))],
            ));
        }
    }
    handlers
}

fn scene_named(key: &str) -> EventFilterConfig {
    nova_authoring::scenario_helpers::scene(key)
}

fn fly_to(order: &str, position: Meters3) -> EventActionConfig {
    EventActionConfig::MoveShipTo(MoveShipToActionConfig {
        order: order.to_string(),
        ship: "picket".to_string(),
        position,
        arrival_standoff: Some(Meters(60.0)),
    })
}

fn items(count: u32) -> TakeItemsActionConfig {
    TakeItemsActionConfig {
        ship: "me".to_string(),
        item: PLATE.into(),
        count,
    }
}

/// One turn of the script. Each step waits for what the step before it caused.
fn script(world: &World) -> Vec<SequenceStepConfig> {
    use EventConfig::{
        OnActionRefused, OnCinematicFinished, OnDestroyed, OnShipOrderCanceled, OnShipOrderComplete,
    };
    let route = |order: &str, kind| vec![order_named(order, kind)];
    let readout = |visible| {
        EventActionConfig::HudReadout(HudReadoutActionConfig {
            slot: "turns".to_string(),
            variable: "turns".to_string(),
            format: HudReadoutFormatConfig::Integer,
            label: Some("TURN".to_string()),
            visible,
        })
    };
    let mut steps = vec![
        step(
            0.5,
            vec![
                increment_variable("turns"),
                post_objective("turn", "See one turn through"),
                attach_objective_marker("buoy", "BUOY"),
                show_hint_emphasis("STOP"),
                readout(true),
                comms("Drill", "One more turn."),
                spawn_object(kit::rock(
                    world,
                    "pebble",
                    Meters3::new(-400.0, 600.0, 0.0),
                    Meters(20.0),
                    MetersPerSecond3::ZERO,
                )),
                spawn_object(kit::drifter(
                    "victim",
                    "base/interceptor",
                    Meters3::new(0.0, 900.0, -600.0),
                )),
                fly_to("out", Meters3::new(-800.0, 0.0, -650.0)),
            ],
        ),
        until_step(
            0.0,
            OnShipOrderComplete,
            route("out", ShipOrderKind::Move),
            60.0,
            vec![EventActionConfig::ForceAlign(ForceAlignActionConfig {
                order: "look".to_string(),
                ship: "picket".to_string(),
                look_at: Meters3::new(-800.0, 0.0, 400.0),
                tolerance_degrees: 5.0,
            })],
        ),
        until_step(
            0.0,
            OnShipOrderComplete,
            route("look", ShipOrderKind::Align),
            40.0,
            vec![fly_to("back", Meters3::new(-800.0, 0.0, -400.0))],
        ),
        until_step(
            0.0,
            OnShipOrderComplete,
            route("back", ShipOrderKind::Move),
            60.0,
            vec![EventActionConfig::StopShip(StopShipActionConfig {
                order: "halt".to_string(),
                ship: "picket".to_string(),
            })],
        ),
        until_step(
            0.0,
            OnShipOrderComplete,
            route("halt", ShipOrderKind::Stop),
            40.0,
            vec![EventActionConfig::PatrolShip(PatrolShipActionConfig {
                order: "round".to_string(),
                ship: "picket".to_string(),
                waypoints: vec![
                    Meters3::new(-1_800.0, 0.0, -400.0),
                    Meters3::new(-1_800.0, 0.0, 1_600.0),
                    Meters3::new(-800.0, 0.0, -400.0),
                ],
            })],
        ),
        step(
            2.0,
            vec![EventActionConfig::ClearShipOrder(
                ClearShipOrderActionConfig {
                    ship: "picket".to_string(),
                },
            )],
        ),
        until_step(
            0.0,
            OnShipOrderCanceled,
            route("round", ShipOrderKind::Patrol),
            10.0,
            vec![
                EventActionConfig::GrantCredits(GrantCreditsActionConfig {
                    ship: "me".to_string(),
                    amount: PAY,
                }),
                EventActionConfig::GiveItems(GiveItemsActionConfig {
                    ship: "me".to_string(),
                    item: PLATE.into(),
                    count: GIVEN,
                }),
                EventActionConfig::TakeItems(items(TAKEN)),
                EventActionConfig::TakeItems(items(60_000)),
            ],
        ),
        until_step(
            0.0,
            OnActionRefused,
            vec![],
            10.0,
            vec![cinematic("arrival", false, arrival())],
        ),
        until_step(
            0.0,
            OnCinematicFinished,
            vec![scene_named("arrival")],
            20.0,
            vec![cinematic(
                "aside",
                true,
                vec![
                    step(0.0, vec![comms("Drill", "Skip me.")]),
                    step(30.0, vec![increment_variable("never")]),
                ],
            )],
        ),
        step(
            2.5,
            vec![EventActionConfig::CancelCinematic(
                CancelCinematicActionConfig {
                    key: "aside".to_string(),
                },
            )],
        ),
        step(
            0.5,
            vec![
                EventActionConfig::SetAllegiance(SetAllegianceActionConfig {
                    id: "victim".to_string(),
                    allegiance: Allegiance::Enemy,
                }),
                EventActionConfig::SetInfiniteAmmo(SetInfiniteAmmoActionConfig {
                    id: "me".to_string(),
                    enabled: true,
                }),
                EventActionConfig::RefillAmmo(RefillAmmoActionConfig {
                    id: "me".to_string(),
                    section: None,
                }),
                start_timer("cancelled", 4.0),
            ],
        ),
        step(
            0.5,
            vec![EventActionConfig::DestroyShip(DestroyShipActionConfig {
                id: "victim".to_string(),
            })],
        ),
        until_step(
            0.0,
            OnDestroyed,
            vec![entity("victim")],
            20.0,
            vec![
                despawn_object("pebble"),
                EventActionConfig::TimerCancel(TimerCancelActionConfig {
                    key: "cancelled".to_string(),
                }),
                EventActionConfig::SetInfiniteAmmo(SetInfiniteAmmoActionConfig {
                    id: "me".to_string(),
                    enabled: false,
                }),
            ],
        ),
        step(
            0.5,
            vec![
                complete_objective("turn"),
                detach_objective_marker("buoy"),
                clear_hint_emphasis("STOP"),
                readout(false),
                increment_variable("turned"),
                start_timer("again", 1.0),
            ],
        ),
    ];
    assert_eq!(steps.len(), STEPS, "the script counts each of its steps");
    for (number, step) in steps.iter_mut().enumerate() {
        step.actions
            .insert(0, increment_variable(format!("step_{number}")));
    }
    steps
}

fn arrival() -> Vec<SequenceStepConfig> {
    vec![
        step(
            0.0,
            vec![
                EventActionConfig::SuspendPlayerControl(SuspendPlayerControlActionConfig),
                EventActionConfig::SetCamera(SetCameraActionConfig {
                    position: Meters3::new(300.0, 200.0, 400.0),
                    look_at: Meters3::ZERO,
                    blend: None,
                }),
                title(
                    ScreenCornerConfig::TopLeft,
                    "THE YARD",
                    "TODAY",
                    "One turn of the script.",
                    2.0,
                ),
            ],
        ),
        step(2.0, vec![comms("Drill", "That was the shot.")]),
    ]
}

fn report(world: &mut World) {
    let line = {
        let events = world.resource::<NovaEventWorld>();
        let fired = world.resource::<Fired>();
        let step = events.sequence_step("script");
        format!(
            "{} turns, script at step {step:?}, {} event kinds fired",
            number_of(world, "turned"),
            fired.kinds.len()
        )
    };
    mark(world, line);
}

fn park_at_home(world: &mut World) {
    kit::undock(world);
    drill::encounter_range::park_player(world, Meters3::ZERO, Vec3::NEG_Z, MetersPerSecond(0.0));
}

/// Two seconds in a ring, two seconds beside it.
fn ring_to_ring(world: &mut World, beat: Beat) {
    let round = beat.count(4.0) as usize;
    let ring = round % RINGS;
    if beat.every(4.0) {
        drill::encounter_range::park_player(
            world,
            ring_at(ring),
            Vec3::NEG_Z,
            MetersPerSecond(0.0),
        );
        world.resource_mut::<Fired>().entered += 1;
    }
    if kit::moment(beat, 4.0, 2.0) {
        let beside = ring_at(ring).get() + Vec3::Y * 500.0;
        drill::encounter_range::park_player(
            world,
            Meters3(beside),
            Vec3::NEG_Z,
            MetersPerSecond(0.0),
        );
        world.resource_mut::<Fired>().left += 1;
    }
}

fn the_rings_agree(world: &mut World) -> Result<String, String> {
    let of = |key: &str| -> Vec<u32> {
        (0..RINGS)
            .map(|ring| number_of(world, &format!("{key}_{ring}")))
            .collect()
    };
    let (entries, exits) = (of("in"), of("out"));
    let fired = world.resource::<Fired>();
    let ok = entries.iter().sum::<u32>() == fired.entered
        && exits.iter().sum::<u32>() == fired.left
        && entries.iter().all(|count| *count >= 3);
    kit::claim(
        ok,
        format!(
            "put in {} times and out {}, the rings counted {entries:?} in, {exits:?} out",
            fired.entered, fired.left
        ),
    )
}

/// A rock broken every three seconds, a ship disarmed every six, and a ship
/// under a helm order crippled every twelve.
fn break_things(world: &mut World, beat: Beat) {
    let last = beat.t > 54.0;
    if beat.every(3.0) && !last {
        let n = kit::next_number(world);
        let at = Meters3::new(600.0, 900.0, -300.0 * (n % 5) as f32);
        let rock = kit::rock(
            world,
            &format!("shard_{n}"),
            at,
            Meters(20.0),
            MetersPerSecond3::ZERO,
        );
        kit::spawn(world, &rock);
    }
    if kit::moment(beat, 3.0, 1.5) {
        break_the_shards(world);
    }
    if beat.every(6.0) && !last {
        let n = kit::next_number(world);
        let at = Meters3::new(-600.0, 1_500.0, 400.0 * (n % 7) as f32);
        let prey = kit::ai_ship(
            &format!("prey_{n}"),
            "base/interceptor",
            Allegiance::Neutral,
            at,
        );
        kit::spawn(world, &prey);
    }
    if kit::moment(beat, 12.0, 8.0) {
        for hull in kit::hulls_named(world, "prey_") {
            if world.get::<NeutralizedMarker>(hull).is_none() {
                kit::helm(
                    world,
                    hull,
                    "doomed",
                    ShipOrderDirective::Move {
                        position: Meters3::new(9_000.0, 1_500.0, 0.0).to_engine(),
                        arrival_standoff: None,
                    },
                );
                world.resource_mut::<Fired>().crippled += 1;
                break;
            }
        }
    }
    if kit::moment(beat, 6.0, 4.0) {
        for hull in kit::hulls_named(world, "prey_") {
            if world.get::<NeutralizedMarker>(hull).is_none() {
                kit::disarm(world, hull);
                world.resource_mut::<Fired>().disarmed += 1;
            }
        }
    }
    if beat.every(10.0) {
        report(world);
    }
}

/// Exhaust every shard at its middle, as a heavy hit does.
fn break_the_shards(world: &mut World) {
    let shards: Vec<(Entity, Vec3)> = world
        .query_filtered::<(Entity, &EntityId, &GlobalTransform), With<AsteroidMarker>>()
        .iter(world)
        .filter(|(_, id, _)| id.0.starts_with("shard_"))
        .map(|(rock, _, at)| (rock, at.translation()))
        .collect();
    for (rock, at) in shards {
        let Some(node) = world
            .get::<Children>(rock)
            .and_then(|children| children.iter().next())
        else {
            continue;
        };
        apply_damage(
            &mut world.commands(),
            node,
            None,
            2_000_000.0,
            DamageType::Kinetic,
            Some(at.into()),
        );
        world.flush();
        world.resource_mut::<Fired>().rocks += 1;
    }
}

fn the_filters_agree(world: &mut World) -> Result<String, String> {
    let read = |key: &str| number_of(world, key);
    let (rocks, others, either) = (read("rocks_gone"), read("others_gone"), read("either_gone"));
    let all = read(&heard(EventConfig::OnDestroyed));
    let prey = read("prey_defeated");
    let fired = world.resource::<Fired>();
    let ok = fired.rocks >= 12
        && fired.disarmed >= 6
        && rocks == fired.rocks
        && rocks + others == all
        && either == all
        && prey == fired.disarmed;
    kit::claim(
        ok,
        format!(
            "{} rocks broken, asteroid filter {rocks}, not {others}, or {either} of {all}; {} \
             ships disarmed, and-filter {prey}",
            fired.rocks, fired.disarmed
        ),
    )
}

fn use_a_kit(world: &mut World) {
    let Some(ship) = the_player(world) else {
        return;
    };
    kit::sh(world, "cheats enable");
    kit::sh(world, &format!("give @player {KIT} 1"));
    for section in live_ship_sections(world, ship) {
        if let Some(mut health) = world.get_mut::<Health>(section) {
            health.current = health.current.min(health.max * 0.7);
        }
    }
    world.write_message(ConsumableUseRequest {
        ship,
        item: KIT.into(),
    });
}

/// Lock, fly there by GOTO, stop, open a pane, and leave each scene that can
/// be left. A leg has a whole round to end in; every second round stops it.
fn fly_by_hand(world: &mut World, beat: Beat) {
    let round = beat.t % 20.0;
    let stopped = beat.count(20.0) % 2 == 1;
    let (body, combat) = match round {
        r if r < 5.0 => (kit::body_named(world, "buoy"), false),
        r if r < 14.0 => (None, false),
        r if r < 18.0 => (kit::hull_named(world, "picket"), true),
        _ => (None, false),
    };
    // A lock takes longer the farther the body is, up to 1.5 s.
    if body.is_some() {
        kit::reach_for(world, body, combat, round % 2.4 > 0.2);
    } else {
        kit::rest_the_radar(world);
    }
    if kit::moment(beat, 20.0, 5.5) {
        kit::sh(world, "goto");
    }
    if stopped && kit::moment(beat, 20.0, 7.0) {
        kit::sh(world, "stop");
    }
    // A short press of the radar key lets go of the lock. A leg under way
    // keeps its own.
    let let_go = stopped && kit::moment(beat, 20.0, 10.0);
    if let_go || kit::moment(beat, 20.0, 18.4) {
        kit::hold(world, "radar_clear");
    }
    if kit::moment(beat, 20.0, 19.0) {
        kit::open_pane(world, InterfacePaneType::Inventory);
    }
    if kit::moment(beat, 20.0, 19.5) {
        kit::show(world, PauseStates::Unpaused);
    }
    let live = world
        .resource::<NovaEventWorld>()
        .skippable_cinematic()
        .is_some();
    kit::drive(world, "cinematic_skip", live);
    if beat.every(10.0) {
        report(world);
    }
}

fn every_event_was_heard(world: &mut World) -> Result<String, String> {
    let fired = world.resource::<Fired>().kinds.clone();
    let mut wrong = vec![];
    let mut total = 0;
    for kind in EventConfig::ALL {
        if OUT_OF_REACH.contains(&kind) {
            continue;
        }
        let sent = fired.get(&kind.name().to_lowercase()).copied().unwrap_or(0);
        let got = number_of(world, &heard(kind));
        total += got;
        // An event of the last frame may still stand in the queue.
        if got > sent || sent - got > 1 || (sent > 0 && got == 0) {
            wrong.push(format!("{} fired {sent}, heard {got}", kind.name()));
        }
    }
    kit::claim(
        wrong.is_empty() && total > 1_000,
        format!("{total} events heard, wrong: {wrong:?}"),
    )
}

fn the_script_paid(world: &mut World) -> Result<String, String> {
    let paid_turns = number_of(world, "step_6");
    let refused = number_of(world, "refused");
    let summed = number_of(world, "paid");
    let credits = kit::purse(world);
    let plates = kit::held(world, &PLATE.into());
    let fired = world.resource::<Fired>();
    // The docks may charge nothing and the drill trades nothing, so the grants
    // are the only income.
    let (earned, stored) = (
        credits.saturating_sub(fired.credits),
        plates.saturating_sub(fired.plates),
    );
    let ok = paid_turns >= 3
        && earned == paid_turns * PAY as u32
        && summed == earned
        && stored == paid_turns * (GIVEN - TAKEN)
        && refused == paid_turns;
    kit::claim(
        ok,
        format!(
            "{paid_turns} paid turns: {earned} cr earned, {summed} cr by the events, {stored} \
             plates kept, {refused} refused"
        ),
    )
}
