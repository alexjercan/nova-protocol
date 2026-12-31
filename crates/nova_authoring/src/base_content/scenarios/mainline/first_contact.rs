//! First contact: a raider scout, and the first look at the war around.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;

use super::{flag, playlist, slow_morning, FIRST_CONTACT_ID, LOST};
use crate::{
    base_content::{
        items,
        scenarios::{
            staging::{
                cast::{trainer_at, wake_drone, WICK},
                level::{void, Beat, Chapter, Level, Opening},
                stage::*,
            },
            HINT_AIM, HINT_FIRE, HINT_RADAR,
        },
        BaseContentAssets,
    },
    scenario_helpers::prelude::*,
};

pub(super) fn chapter(assets: &BaseContentAssets) -> Chapter {
    const SCRAP: &str = "scrap_plate";
    const RAIDER: &str = "final_notice";
    const RAIDER_DOWN: &str = "raider_down";
    let mut stage = vec![
        slow_morning()
            .key("pdc_dorsal", guns())
            .carry(items::PDC_ROUND, 3_000)
            .carry(items::HULL_PLATE, 6)
            .spawn(),
        target(SCRAP, "Scrap Plate", Meters3::new(-60.0, 90.0, -600.0)).spawn(),
        field(
            &assets.asteroid_texture,
            "edge_rock_",
            RockType::Metal,
            36,
            (18.0, 60.0),
            Meters3::new(900.0, -1_600.0, -5_200.0),
            Meters3::new(4_200.0, 1_600.0, -400.0),
        ),
        set_number(RAIDER_DOWN, 0.0),
    ];
    stage.extend(light(
        "main_03",
        Meters3::new(0.0, 0.0, -800.0),
        -110.0,
        COLD,
    ));
    Chapter {
        voice: WICK,
        music: playlist(
            &["base/the_hunter", "base/intense_electronic_action"],
            MusicInCombatType::Keep,
        ),
        opening: Opening {
            title: "EDGE OF THE SCRAPYARD",
            lines: ["Three hours later", "Someone heard the shots."],
            camera: Meters3::new(150.0, 60.0, 170.0),
            talk: vec![
                (
                    WICK,
                    "A ship is coming. It is not answering me, and I was very polite.",
                ),
                (WICK, "Let's check the gun before it gets here."),
            ],
            cues: vec![],
        },
        next: None,
        level: Level {
            id: FIRST_CONTACT_ID,
            name: "First contact",
            description: "A raider scout finds you. Lock it, fire, and stop it.",
            lost: LOST,
            world: void(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Inventory]),
            watches: vec![],
            stage,
            beats: vec![
                Beat::new("Destroy the scrap plate.")
                    .say(
                        "Hold {key:combat_stance}, point at the plate and hold {key:radar_hold} \
                         to lock it. Hold {key:fire} to shoot.",
                    )
                    .hint(HINT_AIM)
                    .hint(HINT_RADAR)
                    .hint(HINT_FIRE)
                    .at(SCRAP, "SCRAP PLATE")
                    .on(EventConfig::OnDefeated, [entity(SCRAP)]),
                Beat::new("Lock the raider.")
                    .say(
                        "They call themselves the Iron Choir. They say that our ship belongs to \
                         them now.",
                    )
                    .say(
                        "I do not like that offer. Hold {key:combat_stance} and lock the raider \
                         with {key:radar_hold}.",
                    )
                    // It comes with the task, so that no early shot can take it
                    // before anybody asks for it, and it attacks when both
                    // lines have been read.
                    .open([
                        spawn_object(drone(
                            RAIDER,
                            "Final Notice",
                            Meters3::new(-700.0, 350.0, -3_400.0),
                        )),
                        sequence("raider_wakes", vec![step(10.0, vec![wake_drone(RAIDER)])]),
                    ])
                    .hint(HINT_AIM)
                    .hint(HINT_RADAR)
                    .at(RAIDER, "RAIDER")
                    .on(EventConfig::OnCombatLockStart, [trainer_at(RAIDER)])
                    // Shot down without a lock.
                    .on(
                        EventConfig::OnUpdate,
                        [number_greater_than(RAIDER_DOWN, 0.5)],
                    ),
                Beat::new("Defeat the raider.")
                    .say(
                        "Hold {key:fire}. The gun aims at the locked target. Fly closer if your \
                         rounds do not reach it.",
                    )
                    .hint(HINT_FIRE)
                    .at(RAIDER, "RAIDER")
                    .on(
                        EventConfig::OnUpdate,
                        [number_greater_than(RAIDER_DOWN, 0.5)],
                    ),
            ],
            asides: vec![flag(RAIDER_DOWN, EventConfig::OnDefeated, entity(RAIDER))],
            fails: vec![],
            won: (
                &[
                    (WICK, "It is over. I read the raider's logs. Four factions are at war here, and we \
                     are in the middle."),
                    (WICK, "The logs also list a second convoy ship. It was captured, and it was not \
                     destroyed. We should talk about that."),
                ],
                "You defeated the raider scout.",
            ),
        },
    }
}
