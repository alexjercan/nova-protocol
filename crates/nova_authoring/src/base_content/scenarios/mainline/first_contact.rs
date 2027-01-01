//! Close call: past a raider patrol to a station that builds, and out again
//! under torpedo fire.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;
use nova_sound::prelude::SoundCategoryType;

use super::{
    detection_calls, first_suspicion, flag, playlist, red_alert, slow_morning, watch,
    ALARM_CALL_SECONDS, DETECTED, FIRST_CONTACT_ID, LOST, SPOTTED,
};
use crate::{
    base_content::{
        items,
        research::PDC_AMMO,
        scenarios::{
            marks::{Mark, Trail},
            pacing::{line_secs, read_secs, talk},
            staging::{
                after_beat, before_beat,
                cast::{trainer_at, ID_TRAINER, PLAYER, WICK},
                in_beat,
                level::{void, Beat, Chapter, Level, Opening},
                once,
                stage::*,
            },
        },
        sections::{
            BASIC_CONTROLLER_SECTION_ID, PDC_KINETIC_TURRET_SECTION_ID, REINFORCED_HULL_SECTION_ID,
        },
        ships::{
            raider_with_tube, turret_damage, CONVOY_TRANSPORT_LOST_IDS, CONVOY_WRECK_BOW_SHIP_ID,
            CONVOY_WRECK_STERN_SHIP_ID, FREIGHTER_DERELICT_SHIP_ID, RAIDER_SHIP_ID,
            RAIDER_TUBE_SECTION_ID,
        },
        styles::STATION_STYLE_ID,
        BaseContentAssets,
    },
    scenario_helpers::prelude::*,
};

const DEPOT: &str = "service_depot_12";
const DEPOT_AT: Meters3 = Meters3::new(-300.0, 0.0, -6_600.0);
/// The volume round the station that the patrol does not reach.
const PAST_PATROL: &str = "past_the_patrol";
/// The volume of the whole mission, from the arrival to past [`OPEN_SPACE`]. A
/// ship that drifts out of it cannot come back.
const MISSION_SPACE: &str = "mission_space";
const MISSION_SPACE_AT: Meters3 = Meters3::new(-500.0, 0.0, -4_000.0);
/// The structure the ship has left, in percent.
const STRUCTURE: &str = "structure";
/// Below this much [`STRUCTURE`] the ship is lost. It can break apart and keep
/// an engine that it cannot steer with, which no other rule calls a defeat.
const STRUCTURE_LOST: f64 = 60.0;
/// How the station stands: its dock is on the side away from the patrol.
const DEPOT_TURN: f32 = std::f32::consts::FRAC_PI_2;
/// The signal lights on the station's hull, in its own axes: where the mounting
/// plate sits, and which way is out. Four stand round the dock, two beside it,
/// two on the tower, two on the arms, two at their ends, and one under the keel.
const LAMPS: [(Meters3, Vec3); 13] = [
    (Meters3::new(-20.0, 11.0, -40.0), Vec3::NEG_Z),
    (Meters3::new(20.0, 11.0, -40.0), Vec3::NEG_Z),
    (Meters3::new(20.0, -11.0, -40.0), Vec3::NEG_Z),
    (Meters3::new(-20.0, -11.0, -40.0), Vec3::NEG_Z),
    (Meters3::new(-30.0, 5.0, -25.0), Vec3::NEG_X),
    (Meters3::new(30.0, 5.0, -25.0), Vec3::X),
    (Meters3::new(-80.0, 10.0, 10.0), Vec3::Y),
    (Meters3::new(80.0, 10.0, 10.0), Vec3::Y),
    (Meters3::new(-90.0, 0.0, 10.0), Vec3::NEG_X),
    (Meters3::new(90.0, 0.0, 10.0), Vec3::X),
    (Meters3::new(-10.0, 50.0, 0.0), Vec3::Y),
    (Meters3::new(10.0, 50.0, 0.0), Vec3::Y),
    (Meters3::new(0.0, -40.0, 0.0), Vec3::NEG_Y),
];
/// The color of the lamps while the bay is closed, and when it is open.
const CLOSED: Color = Color::srgb(1.0, 0.08, 0.05);
const OPEN: Color = Color::srgb(0.1, 1.0, 0.25);
/// The way out, on the far side of the station from the raiders.
const OPEN_SPACE: Mark = Mark {
    id: "open_space",
    label: "OPEN SPACE",
    position: Meters3::new(-2_100.0, 420.0, -13_500.0),
    area: Meters(350.0),
};
const PATROL: [&str; 3] = ["patrol_1", "patrol_2", "patrol_3"];
/// How long the raiders stop at the places of their way: at the two ends, where
/// they are far from half of the crossings.
const PATROL_STOPS: [f32; 4] = [10.0, 0.0, 10.0, 0.0];
/// The covered places on the way to the station, each close to a large asteroid
/// that stands between it and the raiders, and the middle of that asteroid. The
/// open space between two of them takes longer to cross than a raider needs to
/// detect the ship. The cover changes sides in the middle.
const COVER: [(&str, Meters3, Meters3); 5] = [
    (
        "cover_1",
        Meters3::new(40.0, 0.0, 3_450.0),
        Meters3::new(560.0, 20.0, 3_450.0),
    ),
    (
        "cover_2",
        Meters3::new(-60.0, 60.0, 1_850.0),
        Meters3::new(450.0, 40.0, 1_850.0),
    ),
    (
        "cover_3",
        Meters3::new(60.0, -40.0, 250.0),
        Meters3::new(590.0, -60.0, 250.0),
    ),
    (
        "cover_4",
        Meters3::new(-20.0, 20.0, -1_450.0),
        Meters3::new(-540.0, 30.0, -1_450.0),
    ),
    (
        "cover_5",
        Meters3::new(90.0, 0.0, -3_100.0),
        Meters3::new(-440.0, -30.0, -3_100.0),
    ),
];
/// How far the asteroids of [`COVER`] reach. Their ships pass outside of it.
const COVER_REACH: f32 = 450.0;
/// How many of [`COVER`] the ship has passed.
const PASSED: &str = "cover_passed";
/// The number of the task that flies along [`COVER`].
const COVER_BEAT: f64 = 1.0;
/// The raiders of the ambush, behind the ship on its way to [`OPEN_SPACE`] and
/// clear of the station, so the point defense has a clear shot. They have no pilot, because only a
/// scripted ship takes a scripted torpedo launch.
const HUNTERS: [(&str, Meters3); 2] = [
    ("hunter_1", Meters3::new(-1_000.0, 330.0, -4_700.0)),
    ("hunter_2", Meters3::new(-650.0, 250.0, -4_600.0)),
];

/// What the station asks for its construction bay.
const PERMIT_LINE: &str = "{goal}Rebuild the ship.{/goal} The station bots ask for a construction \
                           permit. We do not have one.";

const TORPEDOES: &str = "torpedoes";
const VIEW: &str = "view";
const LAUNCHED: &str = "launched";
const HACKED: &str = "hacked";
const REBUILT: &str = "rebuilt";
const PDC_PLACED: &str = "pdc_placed";
/// One when the ship has left the volume round the station after the undocking.
const CLEAR: &str = "clear_of_the_station";
/// One when the talk on the way out is over.
const TALKED: &str = "talked";
/// The numbers of the tasks that something beside the script asks about.
const UNDOCK_BEAT: f64 = 6.0;
const TORPEDO_BEAT: f64 = 8.0;
/// Where the ship comes in, and how fast. It stops about 1,250 m further on.
const ARRIVAL_AT: Meters3 = Meters3::new(0.0, 0.0, 6_100.0);
const ARRIVAL_SPEED: f32 = 130.0;

pub(super) fn chapter(assets: &BaseContentAssets) -> Chapter {
    Chapter {
        voice: WICK,
        music: playlist(
            &["base/the_hunter", "base/intense_electronic_action"],
            MusicInCombatType::Keep,
        ),
        opening: Opening {
            title: "CLOSE CALL",
            lines: ["Location: Scrapyard outskirts", "3 hours later"],
            camera: Meters3::new(270.0, 110.0, 260.0),
            talk: vec![
                (WICK, "Service Depot 12 is ahead. Reducing speed."),
                (
                    WICK,
                    "Bots operate the station. Its construction bay can rebuild our missing \
                     sections.",
                ),
                (PLAYER, "How about those ships?"),
                (
                    WICK,
                    "Raiders. Three ships. Their base is near. They search this area for ships to \
                     loot.",
                ),
                (PLAYER, "How do we get past them? We have no gun."),
                (
                    WICK,
                    "Use the asteroids as cover. Without line of sight, they cannot detect us.",
                ),
            ],
            // The raiders are on screen from the question about them to the end
            // of the answer.
            shots: vec![
                (
                    2,
                    raider_shot(PATROL[0], Meters3::new(-120.0, 50.0, -150.0)),
                ),
                (3, raider_shot(PATROL[1], Meters3::new(-130.0, 45.0, 150.0))),
                (
                    4,
                    EventActionConfig::SetCameraAnchor(SetCameraAnchorActionConfig {
                        anchor: ID_TRAINER.to_string(),
                        offset: Meters3::new(-190.0, 70.0, 210.0),
                        frame: CameraOffsetFrame::World,
                        look_at: CameraLookAtConfig::Object(ID_TRAINER.to_string()),
                        blend: None,
                    }),
                ),
            ],
            arrives_facing: Some(DEPOT_AT),
            cues: vec![],
        },
        next: None,
        level: Level {
            id: FIRST_CONTACT_ID,
            name: "Close call",
            description: "Slip past a raider patrol, rebuild your ship at a station, and escape.",
            lost: LOST,
            world: void(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Refit]),
            watches: vec![
                watch(DETECTED, EntityProperty::Detection),
                watch(TORPEDOES, EntityProperty::IncomingTorpedoes),
                watch(STRUCTURE, EntityProperty::Hull),
                WatchConfig {
                    variable: VIEW.to_string(),
                    query: QueryConfig::Scenario(ScenarioQuery {
                        property: ScenarioProperty::View,
                    }),
                },
            ],
            stage: outskirts(assets),
            beats: vec![
                Beat::new("Press {key:autopilot_stop} to stop in cover.")
                    .say(
                        "Course is marked from asteroid to asteroid. {goal}Get to the \
                         station.{/goal} Cross the open space when no raider is near.",
                    )
                    .ribbon(&["STOP"])
                    .open(cover().raise())
                    .close([
                        set_number(PASSED, COVER.len() as f64),
                        detach_objective_marker(DEPOT),
                    ])
                    .on(EventConfig::OnEnter, [entity_pair(PAST_PATROL, ID_TRAINER)]),
                Beat::new("Press {key:dock} when the docks align.")
                    .say("The patrol is behind us. Take us to the station and dock.")
                    .ribbon(&["DOCK"])
                    .at(DEPOT, "STATION")
                    .on(EventConfig::OnDocked, [trainer_at(DEPOT)]),
                Beat::new("")
                    .after(2.0, &[(PLAYER, "We are docked. Now what?")])
                    .say(PERMIT_LINE)
                    .open([hack(assets)])
                    .on(EventConfig::OnUpdate, [number_greater_than(HACKED, 0.5)]),
                Beat::new("Open Hull. Select each missing section and press Rebuild.")
                    .after(1.0, &[])
                    .say(
                        "Access granted. The station computer now has a permit for us. The parts \
                         are free.",
                    )
                    .on(
                        EventConfig::OnUpdate,
                        [number_greater_than(
                            REBUILT,
                            CONVOY_TRANSPORT_LOST_IDS.len() as f64 - 0.5,
                        )],
                    ),
                Beat::new(
                    "In Hull, open Catalogue and select a PDC. Click a place where it turns green.",
                )
                .after(2.0, &[])
                .say(
                    "All sections are complete. Now add a PDC. It can shoot down torpedoes, but \
                     it cannot win a fight.",
                )
                .on(
                    EventConfig::OnUpdate,
                    [number_greater_than(PDC_PLACED, 0.5)],
                ),
                Beat::new("Close the interface. Press {key:dock} to undock.")
                    .after(2.0, &[])
                    .say("PDC online. 1,500 rounds loaded. {goal}Escape from the raiders.{/goal}")
                    .ribbon(&["INTERFACE", "DOCK"])
                    .on(EventConfig::OnUndocked, [trainer_at(DEPOT)]),
                Beat::new("Fly round the station to the OPEN SPACE marker.")
                    .after(3.0, &[(PLAYER, "Where to now?")])
                    .say("Open space, on the far side of the station. Raiders do not go that far.")
                    .chat(
                        12.0,
                        &[
                            (PLAYER, "She flies better already."),
                            (WICK, "All four drives are online. Thrust: 100 percent."),
                        ],
                    )
                    .chat(
                        14.0,
                        &[
                            (PLAYER, "Any sign of the raiders?"),
                            (WICK, "Negative. My radar shows nothing."),
                        ],
                    )
                    .chat(6.0, &[])
                    .heard(TALKED)
                    // The mark stays up until the ship is there.
                    .open(OPEN_SPACE.raise())
                    .on(
                        EventConfig::OnUpdate,
                        [
                            number_greater_than(TALKED, 0.5),
                            number_greater_than(CLEAR, 0.5),
                        ],
                    ),
                Beat::new("Keep the ship moving.")
                    .say("Alert. Raider contact. Torpedoes incoming.")
                    .say("I control the PDC now.")
                    .open(ambush(assets))
                    .on(
                        EventConfig::OnUpdate,
                        [
                            number_greater_than(LAUNCHED, 0.5),
                            number_less_than(TORPEDOES, 0.5),
                        ],
                    ),
                Beat::new("Fly to the OPEN SPACE marker.")
                    .after(3.0, &[])
                    .say("All torpedoes are gone.")
                    .chat(
                        12.0,
                        &[
                            (PLAYER, "How is everybody in cryo-sleep?"),
                            (WICK, "40 of 40 are stable. Nobody woke up."),
                        ],
                    )
                    .open([OPEN_SPACE.raise_gate()])
                    .close(OPEN_SPACE.clear())
                    .on(EventConfig::OnEnter, [OPEN_SPACE.entered_by(ID_TRAINER)]),
            ],
            asides: [
                cover().follow(),
                on_the_way(),
                vec![first_suspicion(
                    3.0,
                    "Warning. A raider is searching for us. Put an asteroid between us before it \
                     locks onto us.",
                )],
                detection_calls(
                    3.0,
                    [
                        "Alert. Enemy lock confirmed. Move to cover immediately.",
                        "Alert. Raiders on an intercept course. Move to cover.",
                        "Lock detected. Stay out of sight until they stop the search.",
                    ],
                    [
                        "Enemy lock lost. Continue.",
                        "Line of sight: zero. The enemy lost our position.",
                        "The raiders stopped their search. We can continue.",
                    ],
                ),
                vec![
                    once(
                        "clear_of_the_station",
                        EventConfig::OnExit,
                        vec![
                            entity_pair(PAST_PATROL, ID_TRAINER),
                            after_beat(UNDOCK_BEAT),
                        ],
                        vec![set_number(CLEAR, 1.0)],
                    ),
                    ScenarioEventConfig {
                        label: None,
                        position: None,
                        name: EventConfig::OnRebuilt,
                        once: None,
                        filters: vec![entity(ID_TRAINER)],
                        actions: vec![increment_variable(REBUILT)],
                    },
                    // A player can place it while sections are still missing.
                    ScenarioEventConfig {
                        filters: vec![
                            entity(ID_TRAINER),
                            field_is("part", PDC_KINETIC_TURRET_SECTION_ID),
                        ],
                        ..flag(PDC_PLACED, EventConfig::OnAdded, entity(ID_TRAINER))
                    },
                    ScenarioEventConfig {
                        label: None,
                        position: None,
                        name: EventConfig::OnPointDefenseBlocked,
                        once: None,
                        filters: vec![entity(ID_TRAINER), in_beat(TORPEDO_BEAT)],
                        actions: vec![comms(WICK, "The PDC has no clear shot. Turn the ship.")],
                    },
                    once(
                        "leave_the_pdc",
                        EventConfig::OnUpdate,
                        vec![
                            in_beat(TORPEDO_BEAT),
                            EventFilterConfig::Expression(ExpressionFilterConfig(
                                format!("{VIEW} == \"combat\"")
                                    .parse()
                                    .expect("the condition parses"),
                            )),
                        ],
                        vec![comms(WICK, "I control the PDC. Keep flying.")],
                    ),
                ],
            ]
            .concat(),
            fails: vec![
                (
                    "station_lost",
                    (
                        EventConfig::OnDestroyed,
                        vec![entity(DEPOT), before_beat(UNDOCK_BEAT)],
                    ),
                    "The station was destroyed. Starting again.",
                ),
                (
                    "ship_broke_up",
                    (
                        EventConfig::OnUpdate,
                        vec![number_less_than(STRUCTURE, STRUCTURE_LOST)],
                    ),
                    "Your ship broke apart. Starting again.",
                ),
                (
                    "ship_drifted_away",
                    (
                        EventConfig::OnExit,
                        vec![entity_pair(MISSION_SPACE, ID_TRAINER)],
                    ),
                    "Your ship drifted away. Starting again.",
                ),
            ],
            won: (
                &[
                    (WICK, "No pursuit detected. We lost them."),
                    (PLAYER, "Where to next?"),
                    (
                        WICK,
                        "Home is nine years away, and I cannot put you back into cryo-sleep. \
                         Recommendation: find a company station and report the attack.",
                    ),
                ],
                "To be continued.",
            ),
        },
    }
}

/// The beacons of [`COVER`].
fn cover() -> Trail {
    Trail {
        marks: COVER
            .map(|(id, position, _)| Mark {
                id,
                label: "",
                position,
                area: Meters(140.0),
            })
            .into(),
        passed: PASSED,
        beat: COVER_BEAT,
    }
}

/// What WICK says at the places of [`COVER`], and the station as the last mark.
/// He keeps quiet when a raider has detected the ship: then the way is to hide.
fn on_the_way() -> Vec<ScenarioEventConfig> {
    let call = |index: usize, line: &str| {
        once(
            format!("{}_call", COVER[index].0),
            EventConfig::OnEnter,
            vec![
                cover().marks[index].entered_by(ID_TRAINER),
                in_beat(COVER_BEAT),
                number_equals(SPOTTED, 0.0),
            ],
            vec![comms(WICK, line)],
        )
    };
    vec![
        call(
            0,
            "One raider patrols on the right. Wait here until it is far away, then cross.",
        ),
        call(
            2,
            "The other two raiders patrol on the left. The next cover is on their side.",
        ),
        call(4, "Last crossing. The station is 3 kilometers ahead."),
        once(
            "cover_over",
            EventConfig::OnEnter,
            vec![
                cover().marks[COVER.len() - 1].entered_by(ID_TRAINER),
                in_beat(COVER_BEAT),
            ],
            vec![
                set_number(PASSED, COVER.len() as f64),
                attach_objective_marker(DEPOT, "STATION"),
            ],
        ),
    ]
}

/// The raider `ship` under way, from `offset`.
fn raider_shot(ship: &str, offset: Meters3) -> EventActionConfig {
    EventActionConfig::SetCameraAnchor(SetCameraAnchorActionConfig {
        anchor: ship.to_string(),
        offset,
        frame: CameraOffsetFrame::World,
        look_at: CameraLookAtConfig::Object(ship.to_string()),
        blend: None,
    })
}

/// WICK talks the station's computer into a free construction bay, after
/// [`PERMIT_LINE`].
fn hack(assets: &BaseContentAssets) -> EventActionConfig {
    const MOMENT: &str = "I will negotiate with its computer. Please wait.";
    /// A moment of silence before the computer starts.
    const BREATH: f64 = 1.2;
    /// The two clean notes at the end of `station_hack.wav`.
    const GIVES_IN: f64 = 7.0;
    /// The lamps change one after the other.
    const LAMP_GAP: f64 = 0.12;
    let mut steps = talk(line_secs(PERMIT_LINE), &[(WICK, MOMENT)]);
    steps.push(step(
        read_secs(MOMENT) + BREATH,
        vec![play_sound(
            assets.station_hack_sound.clone(),
            SoundCategoryType::Cockpit,
            SoundAtConfig::Ui,
        )],
    ));
    steps.push(step(
        GIVES_IN,
        vec![
            EventActionConfig::SetStationPriceMultiplier(SetStationPriceMultiplierActionConfig {
                station: DEPOT.to_string(),
                multiplier: 0.0,
            }),
            EventActionConfig::GrantResearch(GrantResearchActionConfig {
                node: PDC_AMMO.into(),
            }),
        ],
    ));
    steps.extend((0..LAMPS.len()).map(|index| {
        step(
            LAMP_GAP,
            vec![
                despawn_object(lamp_id("red", index)),
                lamp("green", index, OPEN),
            ],
        )
    }));
    steps.push(step(0.8, vec![set_number(HACKED, 1.0)]));
    sequence("hack_the_station", steps)
}

/// The alarm, and one salvo from the two raiders that found the ship.
fn ambush(assets: &BaseContentAssets) -> Vec<EventActionConfig> {
    let mut actions = vec![red_alert(assets, ALARM_CALL_SECONDS * 4.0)];
    // They come on slowly: the ship outruns them.
    actions.extend(HUNTERS.map(|(id, position)| {
        let way = OPEN_SPACE.position.0 - position.0;
        let mut hunter = Hull::new(id, "Raider", RAIDER_SHIP_ID, position)
            .turned(facing(way))
            .under_way(35.0)
            .side(Allegiance::Enemy)
            .config();
        if let ScenarioObjectKind::Spaceship(ship) = &mut hunter.kind {
            ship.design = raider_with_tube();
        }
        spawn_object(hunter)
    }));
    let launch = |ship: &str| {
        EventActionConfig::ForceTorpedoFire(ForceTorpedoFireActionConfig {
            ship: ship.to_string(),
            section: RAIDER_TUBE_SECTION_ID.to_string(),
            target: ID_TRAINER.to_string(),
        })
    };
    let salvo = vec![
        step(2.0, vec![launch(HUNTERS[0].0)]),
        step(2.5, vec![launch(HUNTERS[1].0)]),
        // Time for the last one to leave its tube and be counted.
        step(3.0, vec![set_number(LAUNCHED, 1.0)]),
    ];
    actions.push(sequence("salvo", salvo));
    actions
}

fn lamp_id(state: &str, index: usize) -> String {
    format!("depot_lamp_{state}_{index}")
}

/// Lamp `index` of [`LAMPS`] in `state`, which is the name of its model, with
/// the `color` of its light.
fn lamp(state: &str, index: usize, color: Color) -> EventActionConfig {
    let (place, out) = LAMPS[index];
    let turn = Quat::from_rotation_y(DEPOT_TURN);
    spawn_object(ScenarioObjectConfig {
        base: base(
            &lamp_id(state, index),
            "Station Lamp",
            DEPOT_AT + Meters3(turn * place.0),
            turn * Quat::from_rotation_arc(Vec3::Y, out),
        ),
        kind: ScenarioObjectKind::Light(LightConfig::Point {
            intensity: 60_000.0,
            range: Meters(60.0),
            radius: Meters(1.0),
            model: Some(signal_light(state)),
            color,
            shadows: false,
        }),
    })
}

/// Service Depot 12: a bot yard with parts on its shelves and one dock, on the
/// side away from the patrol.
fn depot() -> EventActionConfig {
    let mut depot = Block::new(
        DEPOT,
        "Service Depot 12",
        REINFORCED_HULL_SECTION_ID,
        IVec3::new(5, 3, 7),
        DEPOT_AT,
    )
    // A tower on the roof, a keel, and an arm to each side.
    .joined(IVec3::new(1, 3, 2), IVec3::new(3, 3, 3))
    .joined(IVec3::new(1, -2, 1), IVec3::new(3, 2, 5))
    .joined(IVec3::new(-6, 1, 3), IVec3::new(6, 1, 3))
    .joined(IVec3::new(5, 1, 3), IVec3::new(6, 1, 3))
    .part(
        "tower_computer",
        IVec3::new(2, 3, 3),
        BASIC_CONTROLLER_SECTION_ID,
    )
    .turned(Quat::from_rotation_y(DEPOT_TURN))
    .moored(IVec3::new(2, 1, 1))
    .config();
    if let ScenarioObjectKind::Station(station) = &mut depot.kind {
        station.look = ShipLook::styled(STATION_STYLE_ID);
        station.inventory = ShipInventoryStock::new(
            [
                (items::FRAME, 20),
                (items::PANEL, 40),
                (items::MECHANISM, 10),
                // The lost drive needs one.
                (items::NOZZLE, 4),
                (items::HULL_PLATE, 20),
            ]
            .map(|(item, count)| (item.into(), count)),
        );
    }
    spawn_object(depot)
}

/// Everything that stands in the outskirts at the start: the covered way to the
/// station, wreckage and small asteroids in the open parts of it, and the
/// raiders. One patrols on the right of the first half, two on the left of the
/// second.
fn outskirts(assets: &BaseContentAssets) -> Vec<EventActionConfig> {
    let at = Meters3::new;
    let texture = &assets.asteroid_texture;
    let right = [
        at(1_750.0, 60.0, 3_000.0),
        at(2_050.0, 0.0, 1_200.0),
        at(1_750.0, -40.0, -600.0),
        at(1_500.0, 40.0, 1_200.0),
    ];
    let left = [
        at(-1_750.0, 60.0, -800.0),
        at(-2_050.0, 0.0, -2_550.0),
        at(-1_750.0, -40.0, -4_300.0),
        at(-1_500.0, 40.0, -2_550.0),
    ];
    let mut stage = vec![
        slow_morning()
            .carry(items::PDC_ROUND, 1_500)
            .arriving(ARRIVAL_AT, ARRIVAL_SPEED)
            .spawn(),
        depot(),
        area(PAST_PATROL, DEPOT_AT, 1_900.0),
        area(MISSION_SPACE, MISSION_SPACE_AT, 13_000.0),
        set_number(SPOTTED, 0.0),
        set_number(PASSED, 0.0),
        set_number(LAUNCHED, 0.0),
        set_number(HACKED, 0.0),
        set_number(REBUILT, 0.0),
        set_number(PDC_PLACED, 0.0),
        set_number(CLEAR, 0.0),
        set_number(TALKED, 0.0),
    ];
    stage.extend((0..LAMPS.len()).map(|index| lamp("red", index, CLOSED)));
    // The first one starts at the far end of its way. The other two fly as a
    // pair, one beside and behind the other.
    let wing = Vec3::new(-180.0, 90.0, 260.0);
    for (id, patrol, first) in [
        (PATROL[0], right, 2),
        (PATROL[1], left, 0),
        (PATROL[2], left.map(|place| Meters3(place.0 + wing)), 0),
    ] {
        let mut route = patrol.to_vec();
        route.rotate_left(first);
        let mut stops = PATROL_STOPS;
        stops.rotate_left(first);
        let start = route[0];
        let way = route[1].0 - start.0;
        stage.push(
            Hull::new(id, "Raider", RAIDER_SHIP_ID, start)
                .turned(facing(way))
                .side(Allegiance::Enemy)
                .patch("pdc_port", turret_damage(1.5))
                .patch("pdc_starboard", turret_damage(1.5))
                .flown_by(AIControllerConfig {
                    patrol: route,
                    patrol_stops: stops.to_vec(),
                    // As far as the covered way, and short of the station.
                    leash: Some(Meters(3_200.0)),
                    engage_range: Some(Meters(2_100.0)),
                    detection_seconds: Some(6.0),
                    ..Default::default()
                })
                .spawn(),
        );
    }
    for (index, (id, _, middle)) in COVER.into_iter().enumerate() {
        stage.push(rock(
            texture,
            &format!("{id}_rock"),
            [RockType::Metal, RockType::Stone, RockType::Carbon][index % 3],
            COVER_REACH,
            70 + index as u32,
            middle,
        ));
    }
    // Small asteroids and wreckage float in the open parts of the way, clear of
    // the large asteroids.
    let way: Vec<Meters3> = [at(0.0, 0.0, ARRIVAL_AT.0.z - 1_250.0)]
        .into_iter()
        .chain(COVER.map(|(_, place, _)| place))
        .chain([at(-500.0, 0.0, -4_700.0)])
        .collect();
    for (index, leg) in way.windows(2).enumerate() {
        let along = (leg[1].0 - leg[0].0).normalize();
        let end = |edge: bool| if edge { COVER_REACH + 30.0 } else { 120.0 };
        let open = [
            Meters3(leg[0].0 + along * end(index > 0)),
            Meters3(leg[1].0 - along * end(index + 1 < way.len() - 1)),
        ];
        stage.extend(junk(texture, &format!("open_{index}_"), &open, 62.0, 58.0));
    }
    // Asteroids to fly around, too small to hide the ship for long.
    for (index, (reach, position)) in [
        (120.0, at(-310.0, 60.0, 4_250.0)),
        (100.0, at(290.0, -90.0, 4_100.0)),
        (130.0, at(-330.0, -60.0, 2_780.0)),
        (110.0, at(270.0, 130.0, 2_560.0)),
        (140.0, at(340.0, 60.0, 1_120.0)),
        (110.0, at(-290.0, -110.0, 960.0)),
        (130.0, at(330.0, 90.0, -520.0)),
        (120.0, at(-60.0, 300.0, -760.0)),
        (140.0, at(350.0, -40.0, -2_180.0)),
        (110.0, at(-230.0, 150.0, -2_330.0)),
        (130.0, at(170.0, 90.0, -3_960.0)),
        (110.0, at(-560.0, -130.0, -3_980.0)),
        // Far off the way, behind the raiders.
        (420.0, at(-1_500.0, 120.0, 3_600.0)),
        (380.0, at(-1_250.0, -160.0, 1_500.0)),
        (460.0, at(3_000.0, 200.0, 2_300.0)),
        (400.0, at(2_900.0, -240.0, 200.0)),
        (440.0, at(1_650.0, 140.0, -2_200.0)),
        (390.0, at(1_450.0, -120.0, -3_900.0)),
        (450.0, at(-3_100.0, 160.0, -2_000.0)),
        (360.0, at(-3_000.0, -200.0, -3_900.0)),
    ]
    .into_iter()
    .enumerate()
    {
        stage.push(rock(
            texture,
            &format!("open_rock_{index}"),
            [RockType::Stone, RockType::Carbon, RockType::Metal][index % 3],
            reach,
            90 + index as u32,
            position,
        ));
    }
    stage.extend([
        field(
            texture,
            "outskirts_high_",
            RockType::Stone,
            46,
            (12.0, 60.0),
            at(-3_000.0, 800.0, -6_200.0),
            at(3_200.0, 1_900.0, 5_200.0),
        ),
        field(
            texture,
            "outskirts_low_",
            RockType::Carbon,
            50,
            (14.0, 70.0),
            at(-3_000.0, -2_000.0, -6_200.0),
            at(3_200.0, -800.0, 5_200.0),
        ),
        field(
            texture,
            "outskirts_far_",
            RockType::Metal,
            10,
            (90.0, 200.0),
            at(2_400.0, -1_500.0, -9_500.0),
            at(6_500.0, 1_800.0, -1_500.0),
        ),
        // The worlds of the first scenarios, from another place.
        world(
            "far_giant",
            "Tempest",
            PlanetType::GasGiant,
            12,
            8_000.0,
            100.0,
            at(-31_000.0, 3_500.0, -33_000.0),
        ),
        world(
            "far_moon",
            "Pearl",
            PlanetType::IceWorld,
            5,
            1_300.0,
            100.0,
            at(-20_500.0, 6_200.0, -26_000.0),
        ),
        world(
            "far_dust",
            "Rust",
            PlanetType::DustWorld,
            31,
            4_000.0,
            100.0,
            at(33_000.0, -4_000.0, -24_000.0),
        ),
    ]);
    // Large wrecks beside the way: what the raiders left of other ships.
    let wrecks = [
        (CONVOY_WRECK_BOW_SHIP_ID, at(-260.0, -150.0, 3_050.0)),
        (FREIGHTER_DERELICT_SHIP_ID, at(-330.0, 60.0, 1_050.0)),
        (CONVOY_WRECK_STERN_SHIP_ID, at(330.0, -200.0, -700.0)),
        (FREIGHTER_DERELICT_SHIP_ID, at(-250.0, -210.0, -2_250.0)),
        (CONVOY_WRECK_BOW_SHIP_ID, at(360.0, 130.0, -4_250.0)),
    ];
    for (index, (_, position)) in wrecks.into_iter().enumerate() {
        stage.extend(torn_off("outskirts_torn", index, position));
    }
    for (index, (design, position)) in wrecks.into_iter().enumerate() {
        let turn = index as f32 * 1.3;
        let mut wreck = Hull::new("wreck", "Wreck", design, position)
            .turned(Quat::from_euler(EulerRot::YXZ, turn, 0.4, turn * 0.5))
            .battered(index)
            .adrift(
                index,
                at(0.0, 0.0, position.0.z),
                MetersPerSecond(0.8),
                3.0 + index as f32,
            )
            .derelict()
            .config();
        wreck.base.id = format!("outskirts_wreck_{index}");
        stage.push(spawn_object(wreck));
    }
    stage.extend(light("main_03", at(0.0, 0.0, -2_500.0), -110.0, COLD));
    stage
}
