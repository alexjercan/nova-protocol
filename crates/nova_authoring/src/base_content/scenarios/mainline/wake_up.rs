//! Cold start: the first flight, through the wreck of the convoy to open space.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_scenario::prelude::*;

use super::{playlist, red_alert, slow_morning_after_the_raid, LOST, SCRAPYARD_ID, WAKE_UP_ID};
use crate::{
    base_content::{
        scenarios::{
            marks::Mark,
            pacing::line_secs,
            staging::{
                cast::{trainer_at, ID_TRAINER, PLAYER, WICK},
                in_beat,
                level::{void, Beat, Chapter, Level, Opening, OPENING_FIRST_AT},
                once,
                stage::*,
            },
            HINT_DRIVE, HINT_GOTO, HINT_RADAR, HINT_RCS, HINT_ROLL, HINT_STOP,
        },
        ships::{CONVOY_WRECK_BOW_SHIP_ID, CONVOY_WRECK_STERN_SHIP_ID, FREIGHTER_DERELICT_SHIP_ID},
        BaseContentAssets,
    },
    scenario_helpers::prelude::*,
};

/// WICK's first line. The alarm rings through it.
const ALERT_LINE: &str = "Alert. Oxygen level: critical. Hull leak detected.";

/// The player's order. The alarm rings through it, and stops when WICK obeys.
const ORDER_LINE: &str = "WICK, give me a report! And turn the alarm off.";

const OPEN_SPACE: &str = "open_space";
const WRECKAGE: Mark = Mark {
    id: "mark_wreckage",
    label: "WRECKAGE",
    position: Meters3::new(-420.0, 120.0, -850.0),
    area: Meters(95.0),
};
/// Where the way through the wreck field starts. [`path_frame`] gives its
/// axes.
const FIELD_START: Meters3 = Meters3::new(-649.0, 186.0, -1_312.0);
/// The beacons of that way, from [`FIELD_START`]. They wind round the middle
/// of the field, where the obstacles are.
const PATH: [(&str, &str, Vec3); 10] = [
    ("path_1", "1/10", Vec3::new(0.0, 0.0, 0.0)),
    ("path_2", "2/10", Vec3::new(110.0, 30.0, -200.0)),
    ("path_3", "3/10", Vec3::new(150.0, -40.0, -410.0)),
    ("path_4", "4/10", Vec3::new(60.0, -110.0, -620.0)),
    ("path_5", "5/10", Vec3::new(-80.0, -110.0, -820.0)),
    ("path_6", "6/10", Vec3::new(-170.0, -20.0, -1_020.0)),
    ("path_7", "7/10", Vec3::new(-130.0, 90.0, -1_230.0)),
    ("path_8", "8/10", Vec3::new(10.0, 130.0, -1_440.0)),
    ("path_9", "9/10", Vec3::new(130.0, 70.0, -1_650.0)),
    ("path_10", "10/10", Vec3::new(120.0, -10.0, -1_880.0)),
];
/// How many beacons of [`PATH`] the ship has passed.
const PASSED: &str = "path_passed";
/// The number of the task that flies along [`PATH`].
const PATH_BEAT: f64 = 3.0;

/// The axes of the way through the wreck field: ahead is -Z.
fn path_frame() -> Quat {
    facing((FIELD_START - WRECKAGE.position).0)
}

/// The place `offset` from [`FIELD_START`].
fn in_field(offset: Vec3) -> Meters3 {
    FIELD_START + Meters3(path_frame() * offset)
}

/// The beacons of [`PATH`] as marks.
fn path_marks() -> [Mark; PATH.len()] {
    PATH.map(|(id, label, offset)| Mark {
        id,
        label,
        position: in_field(offset),
        area: Meters(45.0),
    })
}

/// Every beacon of the path and its gate, and the HUD on the first one.
fn raise_path() -> Vec<EventActionConfig> {
    let marks = path_marks();
    marks
        .iter()
        .flat_map(|mark| [mark.beacon(), mark.raise_gate()])
        .chain([marks[0].point_at()])
        .collect()
}

/// The HUD goes from beacon to beacon, and a beacon that the ship has passed
/// goes out. A ship that misses one can take the next.
fn follow_path() -> Vec<ScenarioEventConfig> {
    let marks = path_marks();
    let mut handlers = Vec::new();
    for (index, mark) in marks.iter().enumerate() {
        let passed = index as f64 + 1.0;
        handlers.push(once(
            format!("{}_out", mark.id),
            EventConfig::OnUpdate,
            vec![number_greater_than(PASSED, passed - 0.5)],
            mark.clear(),
        ));
        if let Some(next) = marks.get(index + 1) {
            handlers.push(once(
                format!("{}_passed", mark.id),
                EventConfig::OnEnter,
                vec![
                    mark.entered_by(ID_TRAINER),
                    in_beat(PATH_BEAT),
                    number_less_than(PASSED, passed - 0.5),
                ],
                vec![set_number(PASSED, passed), next.point_at()],
            ));
        }
    }
    handlers
}

/// The red light and the alarm, from the moment the title card is gone until
/// WICK's next line. The clear is for a player who passes the lines faster.
fn alert(assets: &BaseContentAssets) -> Vec<(f64, EventActionConfig)> {
    let seconds = line_secs(ALERT_LINE) + line_secs(ORDER_LINE);
    vec![
        (OPENING_FIRST_AT, red_alert(assets, seconds)),
        (
            OPENING_FIRST_AT + seconds,
            EventActionConfig::ClearScreenEffect(ClearScreenEffectActionConfig),
        ),
    ]
}

pub(super) fn chapter(assets: &BaseContentAssets) -> Chapter {
    // What is left of the convoy. It breaks up further, away from the way from
    // the start to WRECKAGE.
    const LANE: Meters3 = Meters3::new(-300.0, 90.0, -650.0);
    let wrecks = [
        (
            "Warm Blanket",
            CONVOY_WRECK_BOW_SHIP_ID,
            Meters3::new(222.0, 40.0, -421.0),
            0.9,
        ),
        (
            "Warm Blanket",
            CONVOY_WRECK_STERN_SHIP_ID,
            Meters3::new(480.0, 60.0, -110.0),
            -0.7,
        ),
        (
            "Long Winter",
            CONVOY_WRECK_STERN_SHIP_ID,
            Meters3::new(-900.0, 240.0, -620.0),
            -1.9,
        ),
        (
            "Long Winter",
            CONVOY_WRECK_BOW_SHIP_ID,
            Meters3::new(-1_120.0, 90.0, -940.0),
            2.4,
        ),
        (
            "Second Chance",
            FREIGHTER_DERELICT_SHIP_ID,
            Meters3::new(760.0, 60.0, -720.0),
            2.3,
        ),
        (
            "Quiet Night",
            CONVOY_WRECK_BOW_SHIP_ID,
            Meters3::new(980.0, 330.0, -1_500.0),
            -2.6,
        ),
    ]
    .into_iter()
    .enumerate()
    .flat_map(|(index, (name, design, position, lean))| {
        let mut wreck = Hull::new("wreck", name, design, position)
            .turned(Quat::from_euler(EulerRot::YXZ, lean, 0.3, lean * 0.5))
            .battered(index)
            .adrift(index, LANE, MetersPerSecond(0.8), 2.5 + index as f32 * 0.4)
            .derelict()
            .config();
        wreck.base.id = format!("wreck_{}", index + 1);
        let mut pieces = torn_off("torn", index, position);
        pieces.push(spawn_object(wreck));
        pieces
    });
    let rocks = |prefix, kind, count, radius, min, max| {
        field(
            &assets.asteroid_texture,
            prefix,
            kind,
            count,
            radius,
            min,
            max,
        )
    };
    let mut stage = vec![
        slow_morning_after_the_raid().spawn(),
        // Far enough away that no flight brings them closer.
        world(
            "far_giant",
            "Tempest",
            PlanetType::GasGiant,
            12,
            8_000.0,
            100.0,
            Meters3::new(43_300.0, -1_500.0, -12_000.0),
        ),
        world(
            "far_moon",
            "Pearl",
            PlanetType::IceWorld,
            5,
            1_300.0,
            100.0,
            Meters3::new(31_000.0, 1_200.0, -15_100.0),
        ),
        world(
            "far_dust",
            "Rust",
            PlanetType::DustWorld,
            31,
            4_000.0,
            100.0,
            Meters3::new(-24_000.0, 7_000.0, -32_000.0),
        ),
        rocks(
            "wake_rock_",
            RockType::Carbon,
            34,
            (16.0, 56.0),
            Meters3::new(-3_200.0, -2_200.0, -4_600.0),
            Meters3::new(3_200.0, -800.0, 1_800.0),
        ),
        rocks(
            "wake_east_",
            RockType::Stone,
            30,
            (6.0, 24.0),
            Meters3::new(800.0, -650.0, -4_600.0),
            Meters3::new(3_400.0, 1_000.0, 400.0),
        ),
        rocks(
            "wake_west_",
            RockType::Metal,
            30,
            (6.0, 24.0),
            Meters3::new(-3_400.0, -650.0, -4_600.0),
            Meters3::new(-1_950.0, 1_400.0, 400.0),
        ),
        // Small ones close to the ship, under the way out.
        rocks(
            "wake_low_",
            RockType::Stone,
            16,
            (2.0, 7.0),
            Meters3::new(-700.0, -420.0, -900.0),
            Meters3::new(900.0, -190.0, 200.0),
        ),
    ];
    stage.push(set_number(PASSED, 0.0));
    // The wreck field. Large rocks close it in on all sides.
    for (index, (reach, offset)) in [
        (170.0, Vec3::new(-256.0, 45.0, -120.0)),
        (180.0, Vec3::new(343.0, 125.0, -260.0)),
        (160.0, Vec3::new(-45.0, 256.0, -420.0)),
        (190.0, Vec3::new(0.0, -355.0, -560.0)),
        (150.0, Vec3::new(-256.0, -45.0, -700.0)),
        (200.0, Vec3::new(199.0, 167.0, -880.0)),
        (160.0, Vec3::new(-260.0, 219.0, -1050.0)),
        (180.0, Vec3::new(130.0, -225.0, -1180.0)),
        (190.0, Vec3::new(-225.0, -130.0, -1420.0)),
        (170.0, Vec3::new(60.0, 340.0, -1560.0)),
        (140.0, Vec3::new(260.0, 0.0, -1000.0)),
        (170.0, Vec3::new(-251.0, 67.0, -1750.0)),
    ]
    .into_iter()
    .enumerate()
    {
        let kind = [RockType::Stone, RockType::Carbon][index % 2];
        stage.push(rock(
            &assets.asteroid_texture,
            &format!("field_wall_{index}"),
            kind,
            reach,
            3 + index as u32 * 5,
            in_field(offset),
        ));
    }
    // What stands in the middle, so that no straight line leads through. None
    // of it drifts into the path; the wrecks only tumble.
    for (index, (along, blocker)) in [
        (-330.0, None),
        (-515.0, Some(CONVOY_WRECK_STERN_SHIP_ID)),
        (-720.0, None),
        (-920.0, Some(CONVOY_WRECK_BOW_SHIP_ID)),
        (-1_125.0, None),
        (-1_335.0, Some(CONVOY_WRECK_STERN_SHIP_ID)),
        (-1_545.0, Some(CONVOY_WRECK_BOW_SHIP_ID)),
    ]
    .into_iter()
    .enumerate()
    {
        let position = in_field(Vec3::new(0.0, 0.0, along));
        let id = format!("field_middle_{index}");
        let Some(design) = blocker else {
            stage.push(rock(
                &assets.asteroid_texture,
                &id,
                RockType::Metal,
                58.0,
                90 + index as u32,
                position,
            ));
            continue;
        };
        let lean = index as f32 * 1.1;
        let mut wreck = Hull::new("wreck", "Wreck", design, position)
            .turned(Quat::from_euler(EulerRot::YXZ, lean, 0.5, lean * 0.5))
            .battered(index)
            .adrift(index, position, MetersPerSecond(0.0), 3.5)
            .derelict()
            .config();
        wreck.base.id = id;
        stage.push(spawn_object(wreck));
        stage.push(spawn_object(ScenarioObjectConfig {
            base: base(
                &format!("field_lamp_{index}"),
                "Emergency Lamp",
                position + Meters3(path_frame() * Vec3::new(0.0, 58.0, 30.0)),
                Quat::IDENTITY,
            ),
            kind: ScenarioObjectKind::Light(LightConfig::Point {
                intensity: 220_000.0,
                range: Meters(230.0),
                radius: Meters(4.0),
                bulb: Some(Meters(1.2)),
                color: Color::srgb(1.0, 0.55, 0.2),
                shadows: false,
            }),
        }));
    }
    let way: Vec<Meters3> = [Meters3::ZERO, WRECKAGE.position]
        .into_iter()
        .chain(path_marks().iter().map(|mark| mark.position))
        .collect();
    stage.extend(junk(&assets.asteroid_texture, "junk_", &way, 42.0, 62.0));
    stage.extend(wrecks);
    stage.extend(light(
        "main_01",
        Meters3::new(0.0, 0.0, -700.0),
        150.0,
        DUSK,
    ));
    Chapter {
        voice: WICK,
        music: playlist(
            &["base/ambient_soundtrack", "base/hidden_nebula"],
            MusicInCombatType::Yield,
        ),
        opening: Opening {
            title: "COLD START",
            lines: ["Location: Deep Space", "31 years since departure"],
            camera: Meters3::new(-290.0, 85.0, 168.0),
            talk: vec![
                (WICK, ALERT_LINE),
                (PLAYER, ORDER_LINE),
                (
                    WICK,
                    "Alarm off. Reading journal. Departure: Alpha mining colony, 31 years ago, \
                     with five ships. Time to destination: nine years and...",
                ),
                (PLAYER, "WICK, what happened to the ship?"),
                (
                    WICK,
                    "Raiders attacked the convoy 6 hours and 12 minutes ago. All crews were in \
                     cryo-sleep.",
                ),
                (
                    PLAYER,
                    "What is the status of the other ships? Do we have radio contact?",
                ),
                (
                    WICK,
                    "Negative. Four of five ships are destroyed. The Slow Morning is the only \
                     ship left. Crew in cryo-sleep: 40.",
                ),
                (
                    PLAYER,
                    "There must be survivors in the wreckage. Can you find anyone?",
                ),
                (WICK, "I scanned all wrecks three times. Life signs: zero."),
                (
                    PLAYER,
                    "Okay... How do we fix the leak? And how do we get home?",
                ),
                (
                    WICK,
                    "There is an old scrapyard in range. Probability of usable parts: 87 percent.",
                ),
                (
                    WICK,
                    "I can only follow the planned route. A course change needs a person at the \
                     controls. That is why I woke you.",
                ),
                (PLAYER, "All right. I have the controls."),
            ],
            shots: vec![],
            arrives_facing: None,
            cues: alert(assets),
        },
        next: Some(SCRAPYARD_ID),
        level: Level {
            id: WAKE_UP_ID,
            name: "Cold start",
            description: "Wake up on a damaged ship and fly it out of an asteroid belt.",
            lost: LOST,
            world: void(&[]),
            watches: vec![],
            stage,
            beats: vec![
                Beat::new("Move the {look} to turn. Hold {key:main_drive} to fly forward.")
                    .goal("Leave the asteroid belt")
                    .say(
                        "Controls transferred. First, we must leave this asteroid belt. Fly to my \
                         marker.",
                    )
                    .hint(HINT_DRIVE)
                    .reach(&WRECKAGE),
                Beat::new("Press {key:autopilot_stop} to stop.")
                    .say("The way ahead is blocked. Stop the ship.")
                    .hint(HINT_STOP)
                    .on(EventConfig::OnStopComplete, [entity(ID_TRAINER)]),
                Beat::new(
                    "Hold {key:roll_left} or {key:roll_right} to roll. Hold {key:rcs_modifier} \
                     and move the {look} to slide.",
                )
                .after(
                    1.5,
                    &[
                        (PLAYER, "Give me a clear path."),
                        (WICK, "Calculating. One path found. Width: 90 meters."),
                    ],
                )
                .say("Follow my markers. Roll and side thrust can help you in the narrow parts.")
                .hint(HINT_ROLL)
                .hint(HINT_RCS)
                .open(raise_path())
                .close([set_number(PASSED, PATH.len() as f64)])
                .on(
                    EventConfig::OnEnter,
                    [path_marks()[PATH.len() - 1].entered_by(ID_TRAINER)],
                ),
                Beat::new(
                    "Hold {key:radar_hold} on the marker to lock it. Then press \
                     {key:autopilot_goto}.",
                )
                .after(4.0, &[])
                .say(
                    "We are out of the wreck field. We can use the autopilot now. Get a lock on \
                     my marker, and it will take us there.",
                )
                .hint(HINT_RADAR)
                .hint(HINT_GOTO)
                // So far away that the ship is still on the way when the
                // chapter ends. The radar finds a plain beacon at 12 km at
                // most, so this one is louder.
                .open([spawn_object(ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: OPEN_SPACE.to_string(),
                        name: "OPEN SPACE".to_string(),
                        position: Meters3::new(-660.0, 700.0, -17_000.0),
                        rotation: Quat::IDENTITY,
                    },
                    kind: ScenarioObjectKind::Beacon(BeaconConfig {
                        label: "OPEN SPACE".to_string(),
                        radius: Meters(20.0),
                        color: Color::srgb(0.3, 0.9, 1.0),
                        area_radius: None,
                        lock_signature: Some(Meters(800.0)),
                    }),
                })])
                .at(OPEN_SPACE, "OPEN SPACE")
                .on(EventConfig::OnGotoStart, [trainer_at(OPEN_SPACE)]),
            ],
            asides: follow_path(),
            fails: vec![],
            won: (
                &[
                    (PLAYER, "How far is the scrapyard?"),
                    (WICK, "Four hours. I will slow the leak as much as I can."),
                ],
                "You left the asteroid belt.",
            ),
        },
    }
}
