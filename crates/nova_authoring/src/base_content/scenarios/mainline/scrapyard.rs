//! The scrapyard: supplies from a wreck, a repair, and a gun with a key.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;
use nova_ship::prelude::SectionKindPatch;

use super::{flag, playlist, slow_morning, FIRST_CONTACT_ID, LOST, SCRAPYARD_ID};
use crate::{
    base_content::{
        items,
        scenarios::{
            staging::{
                before_beat,
                cast::{trainer_at, wake_drone, ID_TRAINER, WICK},
                level::{void, Beat, Chapter, Level, Opening},
                stage::*,
            },
            HINT_AIM, HINT_DOCK, HINT_GOTO, HINT_INTERFACE, HINT_RADAR, HINT_RCS,
        },
        sections::{BASIC_CONTROLLER_SECTION_ID, REINFORCED_HULL_SECTION_ID},
        ships::{turret_magazine, DEBRIS_PLATE_SHIP_ID, FREIGHTER_DERELICT_SHIP_ID},
        BaseContentAssets,
    },
    scenario_helpers::prelude::*,
};

pub(super) fn chapter(assets: &BaseContentAssets) -> Chapter {
    const WRECK: &str = "second_helping";
    const SENTRY: &str = "yard_sentry";
    const PLATES: &str = "plates";
    const ROUNDS: &str = "rounds";
    const GUN_KEY: &str = "gun_key";
    const SENTRY_DOWN: &str = "sentry_down";

    let mut weak = turret_magazine(120);
    if let Some(SectionKindPatch::Turret(turret)) = &mut weak.config.kind {
        // Enough to mark a plate, too little to break one.
        turret.bullet_damage = Some(1.5);
    }
    let mut stage = vec![
        slow_morning().spawn(),
        // Turned round on the port side, so the two collars face each other when
        // the player flies up beside it.
        Hull::new(
            WRECK,
            "Second Helping",
            FREIGHTER_DERELICT_SHIP_ID,
            Meters3::new(-120.0, 0.0, -1_500.0),
        )
        .turned(Quat::from_rotation_y(std::f32::consts::PI))
        .derelict()
        .carry(items::HULL_PLATE, 6)
        .carry(items::PDC_ROUND, 1_500)
        .spawn(),
        Block::new(
            SENTRY,
            "Yard Sentry",
            REINFORCED_HULL_SECTION_ID,
            IVec3::new(3, 1, 3),
            Meters3::new(260.0, 110.0, -2_120.0),
        )
        .part("bridge", IVec3::ONE - IVec3::Y, BASIC_CONTROLLER_SECTION_ID)
        .patched_gun("gun", IVec3::new(1, 0, 2), weak)
        .side(Allegiance::Neutral)
        .flown_by(AIControllerConfig {
            leash: Some(Meters(200.0)),
            ..Default::default()
        })
        .spawn(),
        Hull::new(
            "yard_wreck_1",
            "Paid In Full",
            FREIGHTER_DERELICT_SHIP_ID,
            Meters3::new(-900.0, 240.0, -1_900.0),
        )
        .turned(Quat::from_euler(EulerRot::YXZ, 0.9, 0.4, 0.6))
        .derelict()
        .spawn(),
        Hull::new(
            "yard_wreck_2",
            "Minor Delay",
            FREIGHTER_DERELICT_SHIP_ID,
            Meters3::new(760.0, -260.0, -1_350.0),
        )
        .turned(Quat::from_euler(EulerRot::YXZ, -0.6, 0.2, -0.9))
        .derelict()
        .spawn(),
        field(
            &assets.asteroid_texture,
            "yard_rock_",
            RockType::Metal,
            34,
            (16.0, 52.0),
            Meters3::new(-2_800.0, -1_800.0, -5_200.0),
            Meters3::new(2_800.0, 1_500.0, -2_900.0),
        ),
        set_number(GUN_KEY, 0.0),
        set_number(SENTRY_DOWN, 0.0),
    ];
    stage.extend(
        [
            ("yard_plate_1", Meters3::new(-520.0, 130.0, -1_250.0), 0.5),
            ("yard_plate_2", Meters3::new(480.0, -120.0, -1_100.0), 1.7),
            ("yard_plate_3", Meters3::new(-640.0, -160.0, -1_750.0), -0.9),
            ("yard_plate_4", Meters3::new(560.0, 190.0, -1_800.0), 2.4),
        ]
        .map(|(id, position, lean)| {
            Hull::new(id, "Hull Plate", DEBRIS_PLATE_SHIP_ID, position)
                .turned(Quat::from_euler(EulerRot::YXZ, lean, lean * 0.7, 0.2))
                .spawn()
        }),
    );
    stage.extend(light(
        "main_02",
        Meters3::new(0.0, 0.0, -1_500.0),
        65.0,
        COLD,
    ));
    let held = |variable: &str, item: &'static str| WatchConfig {
        variable: variable.to_string(),
        query: QueryConfig::Entity(EntityQuery {
            filter: EntityQueryFilter {
                id: ID_TRAINER.to_string(),
            },
            property: EntityProperty::Items(item.into()),
        }),
    };
    Chapter {
        voice: WICK,
        music: playlist(
            &["base/little_blue_speck", "base/uncharted"],
            MusicInCombatType::Yield,
        ),
        opening: Opening {
            title: "THE SCRAPYARD",
            lines: ["The same day", "Nobody has worked here for years."],
            camera: Meters3::new(-150.0, 50.0, 170.0),
            talk: vec![
                (
                    WICK,
                    "This is the scrapyard. Everything here is broken, so we fit in well.",
                ),
                (
                    WICK,
                    "The wreck ahead still has supplies on board. We need them more than it does.",
                ),
            ],
            cues: vec![],
        },
        next: Some(FIRST_CONTACT_ID),
        level: Level {
            id: SCRAPYARD_ID,
            name: "The scrapyard",
            description: "Dock with a wreck, take supplies, repair your ship, and get your gun \
                          working.",
            lost: LOST,
            world: void(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Inventory]),
            watches: vec![
                held(PLATES, items::HULL_PLATE),
                held(ROUNDS, items::PDC_ROUND),
            ],
            stage,
            beats: vec![
                Beat::new("DOCK with the wreck.")
                    .say(
                        "Lock the wreck with {key:radar_hold} and press {key:autopilot_goto} to \
                         fly to it.",
                    )
                    .say(
                        "Turn your docking port to its port. Move closer with RCS, then press \
                         {key:dock}.",
                    )
                    .hint(HINT_RADAR)
                    .hint(HINT_GOTO)
                    .hint(HINT_RCS)
                    .hint(HINT_DOCK)
                    .at(WRECK, "SECOND HELPING")
                    .on(EventConfig::OnDocked, [trainer_at(WRECK)]),
                // The cargo is the proof of both tasks: Take all moves both
                // items with one press.
                Beat::new("Take the hull plates.")
                    .say(
                        "Press {key:interface_toggle} and open Inventory. Select the hull plates \
                         and press Take.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnUpdate, [number_greater_than(PLATES, 0.5)]),
                Beat::new("Take the PDC rounds.")
                    .say(
                        "Now take the PDC rounds. We have a gun, but we have no spare rounds for \
                         it.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnUpdate, [number_greater_than(ROUNDS, 0.5)]),
                Beat::new("Undock.")
                    .say("Press {key:dock} to undock.")
                    .hint(HINT_DOCK)
                    .on(EventConfig::OnUndocked, [trainer_at(WRECK)]),
                Beat::new("Wait until the sentry hits your ship.")
                    .say(
                        "An old sentry just woke up. It thinks we are stealing. Its rounds are \
                         weak, so stay calm.",
                    )
                    // The player reads the line before the first round.
                    .open([sequence(
                        "sentry_wakes",
                        vec![step(6.0, vec![wake_drone(SENTRY)])],
                    )])
                    .at(SENTRY, "SENTRY")
                    .on(EventConfig::OnDamage, [entity(ID_TRAINER)])
                    // A sentry that is gone already cannot hit anybody.
                    .on(
                        EventConfig::OnUpdate,
                        [number_greater_than(SENTRY_DOWN, 0.5)],
                    ),
                Beat::new("In Hull, repair a damaged section.")
                    .say(
                        "Open Hull and select a yellow section. Press {key:hull_repair} to repair \
                         it.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnRepaired, [entity(ID_TRAINER)])
                    .on(
                        EventConfig::OnUpdate,
                        [number_greater_than(SENTRY_DOWN, 0.5)],
                    ),
                Beat::new("In Hull, give PDC-1 a key.")
                    .say(
                        "Select the gun, PDC-1, and press Rebind. Then press the key you want to \
                         use.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnUpdate, [number_greater_than(GUN_KEY, 0.5)]),
                Beat::new("Defeat the sentry.")
                    .say(
                        "Close the interface. Hold {key:combat_stance} and lock the sentry with \
                         {key:radar_hold}. Then hold your new key to fire.",
                    )
                    .hint(HINT_AIM)
                    .hint(HINT_RADAR)
                    .at(SENTRY, "SENTRY")
                    .on(
                        EventConfig::OnUpdate,
                        [number_greater_than(SENTRY_DOWN, 0.5)],
                    ),
            ],
            asides: vec![
                flag(GUN_KEY, EventConfig::OnSectionBound, entity(ID_TRAINER)),
                flag(SENTRY_DOWN, EventConfig::OnDefeated, entity(SENTRY)),
            ],
            fails: vec![(
                "wreck_destroyed",
                (
                    EventConfig::OnDestroyed,
                    vec![entity(WRECK), before_beat(4.0)],
                ),
                "You destroyed the wreck with the supplies. Starting again.",
            )],
            won: (
                &[(
                    WICK,
                    "We have a gun that works. Please do not tell the passengers how recent that \
                   is.",
                )],
                "Your ship is repaired and armed.",
            ),
        },
    }
}
