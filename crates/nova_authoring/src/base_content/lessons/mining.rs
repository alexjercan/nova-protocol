//! MINING: why, mining, picking up, and the kinds of rock.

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
            "Mining equipment",
            still("mining_why", "a mining tug in front of a big rock"),
            "Use a mining beam to mine ore from asteroids. Collect the ore with a cargo intake, \
             then sell it or use it for crafting.\n\n\
             Your ship needs a **mining beam** to mine ore and a **cargo intake** to collect \
             ore canisters. The Mining Tug has both sections.",
            "wiki/sections/mining-beam",
            &["Unlock the mining beam in Research, then dock at a station to add it to your ship."],
        ),
        drill(
            "mining_cut",
            LessonCategory::Mining,
            20,
            "Mining ore",
            looping("mining_cut", "a green mining beam that makes a hole in a rock"),
            "Fly within 100 m of an asteroid. Point the mining beam at the asteroid and hold \
             {key:mine}. The mining beam points straight ahead, so turn your ship to aim \
             it.\n\n\
             When the mining beam misses or the asteroid is out of range, you hear an error \
             sound. This means you need to move closer or adjust your aim.",
            "wiki/sections/mining-beam#cutting-ore",
            PRACTICE_CUT_ID,
            &["If the mining beam misses, check your aim and move within 100 m of the asteroid."],
        ),
        drill(
            "mining_pickup",
            LessonCategory::Mining,
            30,
            "Picking up",
            looping("mining_pickup", "a canister that floats into the open door of a ship"),
            "Mined ore drifts away from the asteroid in **canisters**. Point your **cargo \
             intake** at a canister and fly toward it. The door opens and the canister goes \
             into your cargo.",
            "wiki/sections/cargo-intake#taking-a-canister-in",
            PRACTICE_PICKUP_ID,
            &["If the cargo intake does not collect a canister, check whether your cargo is full."],
        ),
        drill(
            "mining_ores",
            LessonCategory::Mining,
            40,
            "Asteroid ore types",
            still("mining_ores", "four rocks of different colors side by side"),
            "Each type of asteroid yields one type of ore.\n\n\
             - **Metal**: Iron ore\n\
             - **Ice**: Water ice\n\
             - **Carbon**: Carbon ore\n\
             - **Rock**: Stone ore",
            "wiki/sections/mining-beam#where-the-ore-goes",
            PRACTICE_ORES_ID,
            &["Check the asteroid type before you start mining to get the ore you need."],
        ),
    ]
}
