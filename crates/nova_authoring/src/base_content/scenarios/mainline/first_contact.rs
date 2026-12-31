//! Close call: past a raider patrol to a station that builds, and out again
//! under torpedo fire.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;
use nova_sound::prelude::SoundCategoryType;

use super::{
    detection_calls, flag, playlist, red_alert, slow_morning, watch, ALARM_CALL_SECONDS, DETECTED,
    FIRST_CONTACT_ID, LOST, SPOTTED,
};
use crate::{
    base_content::{
        items,
        research::PDC_AMMO,
        scenarios::{
            marks::Mark,
            pacing::{read_secs, talk},
            staging::{
                after_beat, before_beat,
                cast::{trainer_at, ID_TRAINER, PLAYER, WICK},
                in_beat,
                level::{void, Beat, Chapter, Level, Opening},
                once,
                stage::*,
            },
            HINT_DOCK, HINT_INTERFACE,
        },
        sections::{
            BASIC_CONTROLLER_SECTION_ID, PDC_KINETIC_TURRET_SECTION_ID, REINFORCED_HULL_SECTION_ID,
        },
        ships::{
            raider_with_tube, turret_damage, CONVOY_TRANSPORT_LOST_IDS, CONVOY_WRECK_BOW_SHIP_ID,
            CONVOY_WRECK_STERN_SHIP_ID, DEBRIS_PLATE_SHIP_ID, RAIDER_SHIP_ID,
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
const LAMP_RED: &str = "depot_lamp_red";
const LAMP_GREEN: &str = "depot_lamp_green";
/// The way out, on the far side of the station from the raiders.
const OPEN_SPACE: Mark = Mark {
    id: "open_space",
    label: "OPEN SPACE",
    position: Meters3::new(-2_100.0, 420.0, -13_500.0),
    area: Meters(350.0),
};
const PATROL: [&str; 2] = ["patrol_1", "patrol_2"];
/// The raiders of the ambush, behind the ship on its way to [`OPEN_SPACE`] and
/// clear of the station, so the point defense has a clear shot. They have no pilot, because only a
/// scripted ship takes a scripted torpedo launch.
const HUNTERS: [(&str, Meters3); 2] = [
    ("hunter_1", Meters3::new(-1_000.0, 330.0, -4_700.0)),
    ("hunter_2", Meters3::new(-650.0, 250.0, -4_600.0)),
];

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
/// Where the ship comes in, and how fast.
const ARRIVAL_AT: Meters3 = Meters3::new(0.0, 0.0, 1_500.0);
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
                (
                    WICK,
                    "Service Depot 12 is right ahead. I am slowing us down.",
                ),
                (
                    WICK,
                    "Bots manage the station. We can use its construction bay to rebuild our \
                     missing sections.",
                ),
                (PLAYER, "How about those ships?"),
                (
                    WICK,
                    "Raiders. They have a base nearby. They are looking for ships to loot.",
                ),
                (PLAYER, "How do we get past them? We have no gun."),
                (
                    WICK,
                    "We should use the asteroids as cover until we get to the station.",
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
                WatchConfig {
                    variable: VIEW.to_string(),
                    query: QueryConfig::Scenario(ScenarioQuery {
                        property: ScenarioProperty::View,
                    }),
                },
            ],
            stage: outskirts(assets),
            beats: vec![
                Beat::new("Get past the raider patrol.")
                    .say("Keep the large asteroids between us and the raiders. Take your time.")
                    .chat(
                        10.0,
                        &[
                            (PLAYER, "What if they see us?"),
                            (
                                WICK,
                                "Then we hide and wait. They lose interest after a while.",
                            ),
                        ],
                    )
                    .at(DEPOT, "STATION")
                    .at(PATROL[0], "RAIDER")
                    .at(PATROL[1], "RAIDER")
                    .on(EventConfig::OnEnter, [entity_pair(PAST_PATROL, ID_TRAINER)]),
                Beat::new("Dock with the station.")
                    .say("The patrol is behind us. Take us to the station and dock.")
                    .hint(HINT_DOCK)
                    .at(DEPOT, "STATION")
                    .on(EventConfig::OnDocked, [trainer_at(DEPOT)]),
                Beat::new("Wait for WICK.")
                    .after(1.5, &[(PLAYER, "We are docked. Now what?")])
                    .open([hack(assets)])
                    .on(EventConfig::OnUpdate, [number_greater_than(HACKED, 0.5)]),
                Beat::new("In Hull, rebuild the missing sections.")
                    .say(
                        "Done. It now thinks that we have paid. The construction bay is open, and \
                         the parts are free.",
                    )
                    .say("Open Hull, select a missing section, and press Rebuild.")
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnUpdate,
                        [number_greater_than(
                            REBUILT,
                            CONVOY_TRANSPORT_LOST_IDS.len() as f64 - 0.5,
                        )],
                    ),
                Beat::new("In Hull, open Catalogue and place a PDC.")
                    .say(
                        "Choose where to place the PDC. You can see where it fits when it turns \
                         green, then click to place it.",
                    )
                    .say(
                        "The PDC is a defensive weapon. It will help us get away. According to my \
                         calculations, we are outgunned.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnUpdate,
                        [number_greater_than(PDC_PLACED, 0.5)],
                    ),
                Beat::new("Undock from the station.")
                    .after(1.5, &[])
                    .say("I have loaded it with the rounds from the scrapyard.")
                    .say("The ship is complete again. Undock, and we will leave.")
                    .hint(HINT_DOCK)
                    .on(EventConfig::OnUndocked, [trainer_at(DEPOT)]),
                Beat::new("Fly to open space.")
                    .after(
                        2.5,
                        &[
                            (PLAYER, "Where to now?"),
                            (
                                WICK,
                                "Open space, on the far side of the station. The raiders do not \
                                 go that far.",
                            ),
                        ],
                    )
                    .chat(
                        5.0,
                        &[
                            (PLAYER, "She flies better already."),
                            (WICK, "She has both drives again. I missed the second one."),
                        ],
                    )
                    .chat(
                        6.0,
                        &[
                            (PLAYER, "Any sign of the raiders?"),
                            (WICK, "None. It is quiet. I do not like it."),
                        ],
                    )
                    .chat(4.0, &[])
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
                Beat::new("Survive the torpedoes.")
                    .say("Alert! The raiders have found us. Torpedoes incoming!")
                    .say("I am taking over the PDC. Leave it to me and keep us moving!")
                    .open(ambush(assets))
                    .on(
                        EventConfig::OnUpdate,
                        [
                            number_greater_than(LAUNCHED, 0.5),
                            number_less_than(TORPEDOES, 0.5),
                        ],
                    ),
                Beat::new("Escape from the raiders.")
                    .after(
                        2.0,
                        &[
                            (WICK, "That was the whole salvo."),
                            (PLAYER, "Will they shoot again?"),
                            (
                                WICK,
                                "They have to reload first. Keep going, straight to the mark.",
                            ),
                        ],
                    )
                    .chat(
                        6.0,
                        &[
                            (PLAYER, "How is everybody in cryo-sleep?"),
                            (WICK, "All forty are fine. They slept through it."),
                        ],
                    )
                    .open([OPEN_SPACE.raise_gate()])
                    .close(OPEN_SPACE.clear())
                    .on(EventConfig::OnEnter, [OPEN_SPACE.entered_by(ID_TRAINER)]),
            ],
            asides: [
                detection_calls(
                    3.0,
                    [
                        "They have seen us. Get behind an asteroid!",
                        "The raiders are coming our way. Find cover!",
                        "We are spotted. Put an asteroid between us and them!",
                    ],
                    [
                        "They lost us. Let's keep moving.",
                        "They cannot see us anymore. Stay close to the asteroids.",
                        "They gave up the search. We can go on.",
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
                        actions: vec![comms(
                            WICK,
                            "The PDC cannot aim at that torpedo from here. Turn the ship!",
                        )],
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
                        vec![comms(WICK, "Leave the PDC to me!")],
                    ),
                ],
            ]
            .concat(),
            fails: vec![(
                "station_lost",
                (
                    EventConfig::OnDestroyed,
                    vec![entity(DEPOT), before_beat(UNDOCK_BEAT)],
                ),
                "The station was destroyed. Starting again.",
            )],
            won: (
                &[
                    (WICK, "We lost them."),
                    (PLAYER, "Where to next?"),
                    (
                        WICK,
                        "Home is nine years away, and I cannot put you back into cryo-sleep. We \
                         should find a company station and report the attack.",
                    ),
                ],
                "To be continued.",
            ),
        },
    }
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

/// WICK talks the station's computer into a free construction bay.
fn hack(assets: &BaseContentAssets) -> EventActionConfig {
    const PERMIT: &str = "The station bots want a permit, and more credits than we have.";
    const MOMENT: &str = "Give me a moment, I will figure it out with its computer.";
    /// The two clean notes at the end of the sound.
    const GIVES_IN: f64 = 2.0;
    let mut steps = talk(0.4, &[(WICK, PERMIT), (WICK, MOMENT)]);
    steps.push(step(
        read_secs(MOMENT),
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
            despawn_object(LAMP_RED),
            lamp(LAMP_GREEN, Color::srgb(0.25, 1.0, 0.4)),
            set_number(HACKED, 1.0),
        ],
    ));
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

/// A light that hangs in front of the station's dock: red while the bay is
/// closed, green when it is open.
fn lamp(id: &str, color: Color) -> EventActionConfig {
    spawn_object(ScenarioObjectConfig {
        base: base(
            id,
            "Dock Light",
            DEPOT_AT + Meters3::new(-90.0, 45.0, 0.0),
            Quat::IDENTITY,
        ),
        kind: ScenarioObjectKind::Light(LightConfig::Point {
            intensity: 260_000.0,
            range: Meters(260.0),
            radius: Meters(4.0),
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
    .turned(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2))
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

/// Everything that stands in the outskirts at the start: the way to the station
/// on the left, a wall of large asteroids beside it, and the patrol behind the
/// wall.
fn outskirts(assets: &BaseContentAssets) -> Vec<EventActionConfig> {
    let at = Meters3::new;
    let texture = &assets.asteroid_texture;
    let patrol = [
        at(1_200.0, 40.0, -1_900.0),
        at(1_600.0, 160.0, -2_900.0),
        at(1_100.0, 60.0, -3_800.0),
        at(850.0, -60.0, -2_850.0),
    ];
    let mut stage = vec![
        slow_morning()
            .carry(items::PDC_ROUND, 1_500)
            .arriving(ARRIVAL_AT, ARRIVAL_SPEED)
            .spawn(),
        depot(),
        lamp(LAMP_RED, Color::srgb(1.0, 0.2, 0.15)),
        area(PAST_PATROL, DEPOT_AT, 1_900.0),
        set_number(SPOTTED, 0.0),
        set_number(LAUNCHED, 0.0),
        set_number(HACKED, 0.0),
        set_number(REBUILT, 0.0),
        set_number(PDC_PLACED, 0.0),
        set_number(CLEAR, 0.0),
        set_number(TALKED, 0.0),
    ];
    for (index, id) in PATROL.into_iter().enumerate() {
        // Half a loop apart.
        let mut route = patrol.to_vec();
        route.rotate_left(index * 2);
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
                    // Short of the wall: a chase through it ends on a rock.
                    leash: Some(Meters(900.0)),
                    engage_range: Some(Meters(2_300.0)),
                    detection_seconds: Some(6.0),
                    ..Default::default()
                })
                .spawn(),
        );
    }
    // The wall. A rock is smaller than its reach on most sides, so gaps stay
    // open between two of them.
    for (index, (kind, reach, position)) in [
        (RockType::Metal, 450.0, at(300.0, 0.0, -1_250.0)),
        (RockType::Stone, 380.0, at(1_050.0, 90.0, -950.0)),
        (RockType::Carbon, 500.0, at(60.0, -30.0, -2_300.0)),
        (RockType::Metal, 480.0, at(140.0, 40.0, -3_350.0)),
        (RockType::Stone, 520.0, at(380.0, -40.0, -4_450.0)),
        (RockType::Metal, 360.0, at(1_250.0, 120.0, -4_900.0)),
        (RockType::Carbon, 420.0, at(-1_650.0, 60.0, -1_900.0)),
        (RockType::Stone, 460.0, at(-1_750.0, -90.0, -3_600.0)),
        (RockType::Metal, 330.0, at(-1_450.0, 140.0, -5_100.0)),
    ]
    .into_iter()
    .enumerate()
    {
        stage.push(rock(
            texture,
            &format!("wall_rock_{index}"),
            kind,
            reach,
            70 + index as u32,
            position,
        ));
    }
    stage.extend([
        field(
            texture,
            "outskirts_high_",
            RockType::Stone,
            30,
            (12.0, 60.0),
            at(-3_000.0, 520.0, -6_200.0),
            at(3_200.0, 1_700.0, 200.0),
        ),
        field(
            texture,
            "outskirts_low_",
            RockType::Carbon,
            34,
            (14.0, 70.0),
            at(-3_000.0, -1_800.0, -6_200.0),
            at(3_200.0, -520.0, 200.0),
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
    // What drifts here drifts away from the covered way past the patrol.
    const LANE: Meters3 = Meters3::new(-750.0, 0.0, -2_500.0);
    for (index, (design, position)) in [
        (CONVOY_WRECK_STERN_SHIP_ID, at(-1_000.0, 170.0, -900.0)),
        (CONVOY_WRECK_BOW_SHIP_ID, at(-1_150.0, -190.0, -2_700.0)),
        (CONVOY_WRECK_STERN_SHIP_ID, at(1_900.0, 260.0, -4_400.0)),
        (DEBRIS_PLATE_SHIP_ID, at(-260.0, 150.0, -520.0)),
        (DEBRIS_PLATE_SHIP_ID, at(210.0, -120.0, -380.0)),
        (DEBRIS_PLATE_SHIP_ID, at(-860.0, 210.0, -1_700.0)),
        (DEBRIS_PLATE_SHIP_ID, at(-950.0, -160.0, -3_900.0)),
        (DEBRIS_PLATE_SHIP_ID, at(-760.0, 190.0, -4_700.0)),
    ]
    .into_iter()
    .enumerate()
    {
        let turn = index as f32 * 1.3;
        let mut wreck = Hull::new("wreck", "Wreck", design, position)
            .turned(Quat::from_euler(EulerRot::YXZ, turn, 0.4, turn * 0.5))
            .adrift(index, LANE, MetersPerSecond(0.8), 3.0 + index as f32)
            .derelict()
            .config();
        wreck.base.id = format!("outskirts_wreck_{index}");
        stage.push(spawn_object(wreck));
    }
    stage.extend(light("main_03", at(0.0, 0.0, -2_500.0), -110.0, COLD));
    stage
}
