//! Close call: past a raider patrol to a station that builds, and out again
//! under torpedo fire.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;
use nova_sound::prelude::SoundCategoryType;

use super::{flag, playlist, slow_morning, FIRST_CONTACT_ID, LOST};
use crate::{
    base_content::{
        items,
        research::PDC_AMMO,
        scenarios::{
            marks::Mark,
            pacing::{read_secs, talk},
            staging::{
                before_beat,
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
    position: Meters3::new(-1_500.0, 300.0, -10_400.0),
    area: Meters(350.0),
};
const PATROL: [&str; 2] = ["patrol_1", "patrol_2"];
/// The raiders of the ambush, on the side of the station where its dock is, so
/// the point defense has a clear shot. They have no pilot, because only a
/// scripted ship takes a scripted torpedo launch.
const HUNTERS: [(&str, Meters3); 2] = [
    ("hunter_1", Meters3::new(-600.0, 420.0, -2_900.0)),
    ("hunter_2", Meters3::new(-150.0, 300.0, -2_700.0)),
];

const DETECTED: &str = "detected";
const SPOTTED: &str = "spotted";
const TORPEDOES: &str = "torpedoes";
const VIEW: &str = "view";
const LAUNCHED: &str = "launched";
const HACKED: &str = "hacked";
const REBUILT: &str = "rebuilt";
const PDC_PLACED: &str = "pdc_placed";
/// The numbers of the tasks that something beside the script asks about.
const UNDOCK_BEAT: f64 = 6.0;
const TORPEDO_BEAT: f64 = 7.0;

pub(super) fn chapter(assets: &BaseContentAssets) -> Chapter {
    let watch = |variable: &str, property| WatchConfig {
        variable: variable.to_string(),
        query: QueryConfig::Entity(EntityQuery {
            filter: EntityQueryFilter {
                id: ID_TRAINER.to_string(),
            },
            property,
        }),
    };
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
                    "The station is right ahead and is managed by bots. We can use the \
                     construction bay to rebuild our missing sections.",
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
                        "The PDC is a defensive weapon - it will help us get away. According to my \
                         calculations, we are outgunned.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnUpdate, [number_greater_than(PDC_PLACED, 0.5)]),
                Beat::new("Undock from the station.")
                    .say("I have loaded it with the rounds from the scrapyard.")
                    .say("The ship is complete again. Undock, and we will leave.")
                    .hint(HINT_DOCK)
                    .on(EventConfig::OnUndocked, [trainer_at(DEPOT)]),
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
                    .open([
                        comms(PLAYER, "Is there a safe place to run to?"),
                        comms(
                            WICK,
                            "Open space, on the far side of the station. They will not follow us \
                             that far.",
                        ),
                    ])
                    .reach(&OPEN_SPACE),
            ],
            asides: [
                patrol_calls(),
                vec![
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

/// What WICK says each time the patrol detects the ship or loses it again. The
/// variable `spotted` holds which of the two comes next.
fn patrol_calls() -> Vec<ScenarioEventConfig> {
    let call = |filters: Vec<EventFilterConfig>, now: f64, lines: [&str; 3]| ScenarioEventConfig {
        label: None,
        position: None,
        name: EventConfig::OnUpdate,
        once: None,
        filters: [filters, vec![before_beat(3.0)]].concat(),
        actions: vec![
            set_number(SPOTTED, now),
            EventActionConfig::PickOne(PickOneActionConfig {
                choices: lines.map(|line| comms(WICK, line)).into(),
            }),
        ],
    };
    vec![
        call(
            vec![
                number_equals(SPOTTED, 0.0),
                number_greater_than(DETECTED, 99.5),
            ],
            1.0,
            [
                "They have seen us. Get behind an asteroid!",
                "The raiders are coming our way. Find cover!",
                "We are spotted. Put an asteroid between us and them!",
            ],
        ),
        call(
            vec![number_equals(SPOTTED, 1.0), number_less_than(DETECTED, 0.5)],
            0.0,
            [
                "They lost us. Let's keep moving.",
                "They cannot see us anymore. Stay close to the asteroids.",
                "They gave up the search. We can go on.",
            ],
        ),
    ]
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
    let mut actions = vec![
        play_sound(
            assets.ship_alert_sound.clone(),
            SoundCategoryType::Alarm,
            SoundAtConfig::Ui,
        ),
        EventActionConfig::ScreenEffect(ScreenEffectActionConfig {
            effect: ScreenEffectType::Alert,
            color: Color::srgb(1.0, 0.1, 0.08),
            intensity: 0.8,
            seconds: 4.0,
            pulses: 4,
        }),
    ];
    // They come on slowly and pass above the station: the ship outruns them.
    actions.extend(HUNTERS.map(|(id, position)| {
        let way = (DEPOT_AT + Meters3::new(0.0, 500.0, 0.0)).0 - position.0;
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
        slow_morning().carry(items::PDC_ROUND, 1_500).spawn(),
        depot(),
        lamp(LAMP_RED, Color::srgb(1.0, 0.2, 0.15)),
        area(PAST_PATROL, DEPOT_AT, 1_900.0),
        set_number(SPOTTED, 0.0),
        set_number(LAUNCHED, 0.0),
        set_number(HACKED, 0.0),
        set_number(REBUILT, 0.0),
        set_number(PDC_PLACED, 0.0),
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
                    detection_cooldown_seconds: Some(5.0),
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
            .derelict()
            .config();
        wreck.base.id = format!("outskirts_wreck_{index}");
        stage.push(spawn_object(wreck));
    }
    stage.extend(light("main_03", at(0.0, 0.0, -2_500.0), -110.0, COLD));
    stage
}
