//! Wake up: the first flight, through the wreck of the convoy to a beacon.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_scenario::prelude::*;

use super::{playlist, slow_morning, LOST, SCRAPYARD_ID, WAKE_UP_ID};
use crate::{
    base_content::{
        scenarios::{
            marks::Mark,
            staging::{
                cast::{trainer_at, ID_TRAINER, PLAYER, WICK},
                level::{void, Beat, Chapter, Level, Opening},
                stage::*,
            },
            HINT_DRIVE, HINT_GOTO, HINT_RADAR, HINT_RCS, HINT_ROLL, HINT_STOP,
        },
        ships::{DEBRIS_PLATE_SHIP_ID, FREIGHTER_DERELICT_SHIP_ID},
        BaseContentAssets,
    },
    scenario_helpers::prelude::*,
};

pub(super) fn chapter(assets: &BaseContentAssets) -> Chapter {
    /// The variable the lean of the wings is watched in.
    const BANK: &str = "bank";
    const SHELTER: &str = "shelter";
    const ALPHA: Mark = Mark {
        id: "mark_alpha",
        label: "ALPHA",
        position: Meters3::new(-420.0, 120.0, -850.0),
        area: Meters(230.0),
    };
    const BRAVO: Mark = Mark {
        id: "mark_bravo",
        label: "BRAVO",
        position: Meters3::new(-60.0, 120.0, -850.0),
        area: Meters(110.0),
    };
    // What is left of the convoy, beside the way to the beacon.
    let wrecks = [
        (
            "wreck_1",
            "Warm Blanket",
            Meters3::new(640.0, -180.0, -620.0),
            0.7,
        ),
        (
            "wreck_2",
            "Long Winter",
            Meters3::new(-1_050.0, 260.0, -700.0),
            -1.1,
        ),
        (
            "wreck_3",
            "Second Chance",
            Meters3::new(820.0, 420.0, -1_250.0),
            2.3,
        ),
    ]
    .map(|(id, name, position, lean)| {
        Hull::new(id, name, FREIGHTER_DERELICT_SHIP_ID, position)
            .turned(Quat::from_euler(EulerRot::YXZ, lean, 0.3, lean * 0.5))
            .derelict()
            .spawn()
    });
    let plates = [
        ("debris_1", Meters3::new(480.0, -60.0, -760.0), 0.4),
        ("debris_2", Meters3::new(700.0, 40.0, -480.0), 1.9),
        ("debris_3", Meters3::new(-900.0, 90.0, -560.0), -0.8),
        ("debris_4", Meters3::new(-1_180.0, 380.0, -880.0), 2.6),
        ("debris_5", Meters3::new(620.0, 300.0, -1_080.0), 1.2),
    ]
    .map(|(id, position, lean)| {
        Hull::new(id, "Hull Plate", DEBRIS_PLATE_SHIP_ID, position)
            .turned(Quat::from_euler(EulerRot::YXZ, lean, lean * 0.7, 0.2))
            .spawn()
    });
    let mut stage = vec![
        slow_morning().spawn(),
        buoy(
            SHELTER,
            "SHELTER",
            Color::srgb(1.0, 0.75, 0.35),
            Meters3::new(300.0, 500.0, -5_000.0),
        ),
        field(
            &assets.asteroid_texture,
            "wake_rock_",
            RockType::Carbon,
            34,
            (16.0, 56.0),
            Meters3::new(-3_200.0, -2_200.0, -4_600.0),
            Meters3::new(3_200.0, -800.0, 1_800.0),
        ),
    ];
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
            place: "DEEP SPACE",
            when: "41 days after the attack",
            note: "One ship is left.",
            camera: Meters3::new(-150.0, 45.0, 190.0),
            talk: vec![
                (
                    WICK,
                    "Good morning. I am WICK, the computer of this ship. You were asleep for a \
                     long time.",
                ),
                (
                    WICK,
                    "Raiders attacked the convoy. This is the only ship left. Forty people are \
                     still asleep on board.",
                ),
                (PLAYER, "Why did you wake me?"),
                (
                    WICK,
                    "The ship needs a pilot, and you were the easiest to wake.",
                ),
            ],
        },
        next: Some(SCRAPYARD_ID),
        level: Level {
            id: WAKE_UP_ID,
            name: "Wake up",
            description: "Wake up on a damaged ship and learn to fly it.",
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
                Beat::new("Fly to ALPHA.")
                    .say(
                        "Move the {look} to turn the ship. Point it at ALPHA and hold \
                         {key:main_drive}.",
                    )
                    .hint(HINT_DRIVE)
                    .reach(&ALPHA),
                Beat::new("Press STOP.")
                    .say(
                        "The thruster works. I am as surprised as you are. Press \
                         {key:autopilot_stop} to brake.",
                    )
                    .hint(HINT_STOP)
                    .on(EventConfig::OnStopComplete, [entity(ID_TRAINER)]),
                Beat::new("Roll the ship.")
                    .say("Hold {key:roll_left} or {key:roll_right} to roll.")
                    .hint(HINT_ROLL)
                    .on(EventConfig::OnUpdate, [number_greater_than(BANK, 60.0)]),
                Beat::new("Move to BRAVO with RCS.")
                    .say(
                        "Hold {key:rcs_modifier} and move the {look} to slide sideways. Move to \
                         BRAVO.",
                    )
                    .hint(HINT_RCS)
                    .reach(&BRAVO),
                Beat::new("Lock SHELTER.")
                    .say("There is a beacon far ahead. Point at it and hold {key:radar_hold}.")
                    .hint(HINT_RADAR)
                    .at(SHELTER, "SHELTER")
                    .on(EventConfig::OnTravelLockStart, [trainer_at(SHELTER)]),
                Beat::new("GOTO SHELTER.")
                    .say(
                        "Press {key:autopilot_goto}. The autopilot flies there and stops. I will \
                         take the credit.",
                    )
                    .hint(HINT_GOTO)
                    .at(SHELTER, "SHELTER")
                    .on(EventConfig::OnGotoComplete, [trainer_at(SHELTER)]),
            ],
            asides: vec![],
            fails: vec![],
            won: (
                &["We are at the beacon. Nobody is here, but there is a scrapyard nearby. That is \
                   good news for a ship like ours."],
                "You reached the beacon.",
            ),
        },
    }
}
