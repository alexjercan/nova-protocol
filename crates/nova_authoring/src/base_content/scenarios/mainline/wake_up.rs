//! Cold start: the first flight, through the wreck of the convoy to open space.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_scenario::prelude::*;

use super::{playlist, red_alert, slow_morning_after_the_raid, LOST, SCRAPYARD_ID, WAKE_UP_ID};
use crate::{
    base_content::{
        scenarios::{
            marks::Mark,
            pacing::read_secs,
            staging::{
                cast::{trainer_at, ID_TRAINER, PLAYER, WICK},
                level::{void, Beat, Chapter, Level, Opening, OPENING_FIRST_AT},
                stage::*,
            },
            HINT_DRIVE, HINT_GOTO, HINT_RADAR, HINT_RCS, HINT_ROLL, HINT_STOP,
        },
        sections::REINFORCED_HULL_SECTION_ID,
        ships::{
            CONVOY_WRECK_BOW_SHIP_ID, CONVOY_WRECK_STERN_SHIP_ID, DEBRIS_PLATE_SHIP_ID,
            FREIGHTER_DERELICT_SHIP_ID,
        },
        BaseContentAssets,
    },
    scenario_helpers::prelude::*,
};

/// WICK's first line. The alarm rings through it.
const ALERT_LINE: &str = "Alert! Oxygen is at a critical level. The ship has a leak!";

/// The player's order. The alarm rings through it, and stops when WICK obeys.
const ORDER_LINE: &str = "WICK, give me a report! And turn the alarm off.";

/// The red light and the alarm, from the moment the title card is gone until
/// WICK's next line. The clear is for a player who passes the lines faster.
fn alert(assets: &BaseContentAssets) -> Vec<(f64, EventActionConfig)> {
    let seconds = read_secs(ALERT_LINE) + read_secs(ORDER_LINE);
    vec![
        (OPENING_FIRST_AT, red_alert(assets, seconds)),
        (
            OPENING_FIRST_AT + seconds,
            EventActionConfig::ClearScreenEffect(ClearScreenEffectActionConfig),
        ),
    ]
}

pub(super) fn chapter(assets: &BaseContentAssets) -> Chapter {
    /// The variable the lean of the wings is watched in.
    const BANK: &str = "bank";
    const OPEN_SPACE: &str = "open_space";
    const WRECKAGE: Mark = Mark {
        id: "mark_wreckage",
        label: "WRECKAGE",
        position: Meters3::new(-420.0, 120.0, -850.0),
        area: Meters(95.0),
    };
    const GAP: Mark = Mark {
        id: "mark_gap",
        label: "GAP",
        position: Meters3::new(-660.0, 190.0, -1_335.0),
        area: Meters(45.0),
    };
    // What is left of the convoy. The way from the start to WRECKAGE, through
    // GAP and on to OPEN SPACE stays clear.
    let wrecks = [
        (
            "wreck_1",
            "Warm Blanket",
            CONVOY_WRECK_BOW_SHIP_ID,
            Meters3::new(222.0, 40.0, -421.0),
            0.9,
        ),
        (
            "wreck_2",
            "Warm Blanket",
            CONVOY_WRECK_STERN_SHIP_ID,
            Meters3::new(480.0, 60.0, -110.0),
            -0.7,
        ),
        (
            "wreck_3",
            "Long Winter",
            CONVOY_WRECK_STERN_SHIP_ID,
            Meters3::new(-900.0, 240.0, -620.0),
            -1.9,
        ),
        (
            "wreck_4",
            "Long Winter",
            CONVOY_WRECK_BOW_SHIP_ID,
            Meters3::new(-1_120.0, 90.0, -940.0),
            2.4,
        ),
        (
            "wreck_5",
            "Second Chance",
            FREIGHTER_DERELICT_SHIP_ID,
            Meters3::new(760.0, 60.0, -720.0),
            2.3,
        ),
        (
            "wreck_6",
            "Quiet Night",
            CONVOY_WRECK_BOW_SHIP_ID,
            Meters3::new(980.0, 330.0, -1_500.0),
            -2.6,
        ),
    ]
    .map(|(id, name, design, position, lean)| {
        Hull::new(id, name, design, position)
            .turned(Quat::from_euler(EulerRot::YXZ, lean, 0.3, lean * 0.5))
            .derelict()
            .spawn()
    });
    let plates = [
        ("debris_1", Meters3::new(110.0, -140.0, -260.0), 0.4),
        ("debris_2", Meters3::new(300.0, 130.0, -480.0), 1.9),
        ("debris_3", Meters3::new(230.0, -130.0, -140.0), -0.8),
        ("debris_4", Meters3::new(520.0, -40.0, -440.0), 2.6),
        ("debris_5", Meters3::new(700.0, -10.0, 60.0), 1.2),
        ("debris_6", Meters3::new(340.0, -60.0, -40.0), -2.1),
        ("debris_7", Meters3::new(560.0, 180.0, -820.0), 0.9),
        ("debris_8", Meters3::new(-820.0, 60.0, -420.0), -1.5),
        ("debris_9", Meters3::new(-1_020.0, 310.0, -800.0), 2.2),
        ("debris_10", Meters3::new(-760.0, -60.0, -1_050.0), 0.2),
        ("debris_11", Meters3::new(140.0, -190.0, -520.0), 1.5),
        ("debris_12", Meters3::new(-240.0, -210.0, -420.0), -0.3),
    ]
    .map(|(id, position, lean)| {
        Hull::new(id, "Hull Plate", DEBRIS_PLATE_SHIP_ID, position)
            .turned(Quat::from_euler(EulerRot::YXZ, lean, lean * 0.7, 0.2))
            .spawn()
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
            Meters3::new(-1_250.0, 1_400.0, 400.0),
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
    // Two torn hold walls form a 48 m vertical slot. The transport's
    // docking collars span 50 m upright. Its 40 m height fits after a roll.
    let gap_frame = facing((GAP.position - WRECKAGE.position).0);
    let at_gap = |offset: Vec3| GAP.position + Meters3(gap_frame * offset);
    for (id, side) in [("gap_port_wall", -1), ("gap_starboard_wall", 1)] {
        let outward = |cells: i32| if side < 0 { -cells } else { 1 };
        stage.push(
            Block::new(
                id,
                "Broken Cargo Hold",
                REINFORCED_HULL_SECTION_ID,
                IVec3::new(1, 13, 3),
                at_gap(Vec3::new(29.0 * side as f32, 0.0, 185.0)),
            )
            .joined(IVec3::new(outward(8), 0, 0), IVec3::new(8, 8, 2))
            .joined(IVec3::new(outward(5), 8, 1), IVec3::new(5, 3, 1))
            .joined(IVec3::new(outward(2), 11, 0), IVec3::new(2, 1, 2))
            .turned(gap_frame)
            .spawn(),
        );
    }
    // The large rocks continue the ridge around the hold walls. Leave the
    // approach open in front of the slot and the flight path clear beyond it.
    for (id, seed, reach, offset) in [
        ("gap_port_ridge", 3, 235.0, Vec3::new(-305.0, 18.0, 95.0)),
        (
            "gap_starboard_ridge",
            8,
            240.0,
            Vec3::new(315.0, -40.0, 90.0),
        ),
        ("gap_roof", 11, 185.0, Vec3::new(20.0, 235.0, 140.0)),
        ("gap_floor", 17, 195.0, Vec3::new(-12.0, -242.0, 112.0)),
        ("gap_port_far", 23, 205.0, Vec3::new(-615.0, 75.0, -115.0)),
        (
            "gap_starboard_far",
            29,
            220.0,
            Vec3::new(605.0, 105.0, -120.0),
        ),
        ("gap_roof_far", 35, 155.0, Vec3::new(-160.0, 382.0, -105.0)),
        ("gap_floor_far", 42, 170.0, Vec3::new(185.0, -375.0, -150.0)),
    ] {
        stage.push(rock(
            &assets.asteroid_texture,
            id,
            RockType::Stone,
            reach,
            seed,
            at_gap(offset),
        ));
    }
    stage.extend(wrecks);
    stage.extend(plates);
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
                    "Reading journal logs... We departed from the Alpha mining colony 31 years \
                     ago with five ships. We are nine years from...",
                ),
                (PLAYER, "WICK, what happened to the ship?"),
                (
                    WICK,
                    "Raiders attacked the convoy six hours ago, while everybody was in \
                     cryo-sleep.",
                ),
                (
                    PLAYER,
                    "What is the status of the other ships? Do we have radio contact?",
                ),
                (
                    WICK,
                    "They are destroyed. The Slow Morning is the only ship left. Forty crew are \
                     still asleep on board.",
                ),
                (
                    PLAYER,
                    "There must be survivors in the wreckage. Can you find anyone?",
                ),
                (
                    WICK,
                    "I scanned every wreck and found no life signs. I am sorry.",
                ),
                (
                    PLAYER,
                    "Okay... How do we fix the leak? And how do we get home?",
                ),
                (
                    WICK,
                    "My scan shows an old scrapyard near here. We can find parts there and close \
                     the leak.",
                ),
                (
                    WICK,
                    "I can only follow the planned route. A person must take the controls to \
                     change it, so I woke you.",
                ),
                (PLAYER, "All right. I have the controls."),
            ],
            cues: alert(assets),
        },
        next: Some(SCRAPYARD_ID),
        level: Level {
            id: WAKE_UP_ID,
            name: "Cold start",
            description: "Wake up on a damaged ship and fly it out of an asteroid belt.",
            lost: LOST,
            world: void(&[]),
            watches: vec![WatchConfig {
                variable: BANK.to_string(),
                query: QueryConfig::Entity(EntityQuery {
                    filter: EntityQueryFilter {
                        id: ID_TRAINER.to_string(),
                    },
                    property: EntityProperty::Bank,
                }),
            }],
            stage,
            beats: vec![
                Beat::new("Fly past the wreckage.")
                    .say(
                        "Let's get out of this asteroid belt first. Move the {look} to turn the \
                         ship, and hold {key:main_drive} to fly forward.",
                    )
                    .hint(HINT_DRIVE)
                    .reach(&WRECKAGE),
                Beat::new("Press STOP.")
                    .say(
                        "There is a narrow gap between the wreck plates. Press {key:autopilot_stop} \
                         to stop the ship.",
                    )
                    .hint(HINT_STOP)
                    .on(EventConfig::OnStopComplete, [entity(ID_TRAINER)]),
                Beat::new("Roll the ship.")
                    .say(
                        "The docking ports are too wide to fit. Hold {key:roll_left} or \
                         {key:roll_right} to turn the ship on its side.",
                    )
                    .hint(HINT_ROLL)
                    .on(EventConfig::OnUpdate, [number_greater_than(BANK, 75.0)]),
                Beat::new("Move through the gap with RCS.")
                    .say("Hold {key:rcs_modifier} and move the {look} to pass through the middle \
                         of the gap.")
                    .hint(HINT_RCS)
                    .reach(&GAP),
                Beat::new("Lock the open space ahead.")
                    .say(
                        "I can see open space behind the last asteroids. Point the ship there \
                         and hold {key:radar_hold}.",
                    )
                    .hint(HINT_RADAR)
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
                    .on(EventConfig::OnTravelLockStart, [trainer_at(OPEN_SPACE)]),
                Beat::new("GOTO open space.")
                    .say(
                        "Press {key:autopilot_goto}, and the autopilot will fly us out of the \
                         asteroid belt.",
                    )
                    .hint(HINT_GOTO)
                    .at(OPEN_SPACE, "OPEN SPACE")
                    .on(EventConfig::OnGotoStart, [trainer_at(OPEN_SPACE)]),
            ],
            asides: vec![],
            fails: vec![],
            won: (
                &[
                    (PLAYER, "How far is the scrapyard?"),
                    (WICK, "A few hours. I will slow the leak as much as I can."),
                ],
                "You left the asteroid belt.",
            ),
        },
    }
}
