//! MINING: why, cutting, picking up, and the kinds of rock.

use nova_training::prelude::{Lesson, LessonCategory};

use super::{drill, looping, slide, still};
use crate::base_content::scenarios::practice::{
    PRACTICE_CUT_ID, PRACTICE_ORES_ID, PRACTICE_PICKUP_ID,
};

pub(super) fn lessons() -> Vec<Lesson> {
    vec![
        slide(
            "mining_why",
            LessonCategory::Mining,
            10,
            "Why mine?",
            still("mining_why", "a mining tug in front of a big rock"),
            "Rocks are full of ore. You can sell it, or make things out of it. All you need is a \
             ship with a mining beam and a cargo door. The Mining Tug has both.",
            "wiki/sections/mining-beam",
            &["Rocks are full of ore, and ore is money."],
        ),
        drill(
            "mining_cut",
            LessonCategory::Mining,
            20,
            "Cutting ore",
            looping("mining_cut", "a green beam that cuts a hole into a rock"),
            "Get closer than 100 meters, point your nose at the rock and hold {key:mine}. The beam \
             cuts where your nose points. Ore comes out in canisters.",
            "wiki/sections/mining-beam#cutting-ore",
            PRACTICE_CUT_ID,
            &["The mining beam only reaches 100 meters. Get close."],
        ),
        drill(
            "mining_pickup",
            LessonCategory::Mining,
            30,
            "Picking up",
            looping("mining_pickup", "a canister that floats into the open door of a ship"),
            "Ore floats around in canisters. Get within 120 meters and turn your cargo door to one. \
             The door opens and pulls it in. No room left? Then it stays outside.",
            "wiki/sections/cargo-intake#taking-a-canister-in",
            PRACTICE_PICKUP_ID,
            &["Turn your cargo door to a canister and the ship pulls it in."],
        ),
        drill(
            "mining_ores",
            LessonCategory::Mining,
            40,
            "What's in a rock?",
            still("mining_ores", "four rocks of different colors side by side"),
            "Every kind of rock holds one kind of ore. Metal rocks give iron, ice gives water, \
             black rocks give carbon, and stone gives, well, stone. Look before you cut.",
            "wiki/sections/mining-beam#where-the-ore-goes",
            PRACTICE_ORES_ID,
            &["Metal rocks give iron, ice gives water, black rocks give carbon."],
        ),
    ]
}
