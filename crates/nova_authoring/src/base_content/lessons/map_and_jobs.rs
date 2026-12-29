//! MAP AND JOBS: the interface, the Map, the people of the open world, and
//! how to earn money with them.

use nova_training::prelude::{Lesson, LessonCategory};

use super::{drill, slide, still};
use crate::base_content::scenarios::practice::{
    PRACTICE_DELIVERY_ID, PRACTICE_MAP_ID, PRACTICE_VISIT_ID,
};

pub(super) fn lessons() -> Vec<Lesson> {
    vec![
        slide(
            "map_open",
            LessonCategory::MapAndJobs,
            10,
            "Open the interface",
            still(
                "map_open",
                "the interface over the cockpit, with its row of panes on top",
            ),
            "Press {key:interface_toggle} to open the interface, then click **Map**. Game time \
             continues while the interface is open.",
            "wiki/interface#opening-and-closing",
            &["Game time continues while the interface is open."],
        ),
        slide(
            "map_messages",
            LessonCategory::MapAndJobs,
            20,
            "Earlier messages",
            still("map_messages", "the Comms pane with every line said so far"),
            "To read earlier messages, press {key:interface_toggle} to open the interface and \
             select the **Comms** tab.",
            "wiki/interface#comms",
            &["Select the Comms tab to read earlier messages."],
        ),
        slide(
            "map_read",
            LessonCategory::MapAndJobs,
            30,
            "Reading the Map",
            still(
                "map_read",
                "the Map with ships, a planet and a station around the player",
            ),
            "The Map starts centered on your ship. **Blue** marks allies, **red** marks \
             enemies, and **gold** marks objectives. Click a marker to see its details.",
            "wiki/interface#the-map",
            &["Press Reframe to center the Map on your ship again."],
        ),
        drill(
            "map_goto",
            LessonCategory::MapAndJobs,
            40,
            "Flying from the Map",
            still(
                "map_goto",
                "a ship picked on the Map, with Go to below its name",
            ),
            "Select an object on the Map and press **Go to**. The autopilot flies your ship \
             there and avoids obstacles on the way. You do not need a radar lock.",
            "wiki/interface#the-map",
            PRACTICE_MAP_ID,
            &["Select an object on the Map and press Go to."],
        ),
        slide(
            "map_sectors",
            LessonCategory::MapAndJobs,
            50,
            "The big map",
            still(
                "map_sectors",
                "the Sectors view with the sectors visited so far",
            ),
            "The **Sectors** view shows the world map. It marks visited sectors and shows the \
             important features in each sector.\n\n\
             To travel farther, open the **Sectors** view, select a sector, and press **Go \
             to**. You can choose any sector on the Map, even one that is far away.",
            "wiki/interface#the-map",
            &["The Sectors view shows the world map."],
        ),
        drill(
            "map_visit",
            LessonCategory::MapAndJobs,
            60,
            "Visiting a station",
            still(
                "map_visit",
                "a ship on its way to a station with four docking arms",
            ),
            "You can dock at Ally and Neutral stations, unless they are in a fight. Every station \
             reserves one port for you.",
            "wiki/sections/docking#who-lets-you-dock",
            PRACTICE_VISIT_ID,
            &["Every station reserves one port for you."],
        ),
        slide(
            "map_people",
            LessonCategory::MapAndJobs,
            70,
            "Ship roles",
            still(
                "map_people",
                "a locked ship with its people and its job in the name",
            ),
            "Ships in **New Game** have one of four roles:\n\n\
             - **Civilian**: Unarmed.\n\
             - **Industrial**: Unarmed, with a cargo intake and sometimes mining beams.\n\
             - **Scavenger**: A light armed ship.\n\
             - **Armored**: A heavily armed ship.\n\n\
             Extinct civilizations leave derelict wrecks. Dock with a derelict to loot it.",
            "wiki/ships#generated-ships",
            &["Dock with a derelict to loot it."],
        ),
        slide(
            "map_jobs",
            LessonCategory::MapAndJobs,
            80,
            "Station jobs",
            still("map_jobs", "the Jobs pane with three offers of a station"),
            "Dock at a station and open the **Jobs** tab.\n\n\
             - **Delivery**: Deliver the requested items to the station.\n\
             - **Salvage**: Collect the requested items from a wreck into your cargo.\n\
             - **Escort**: Protect the assigned ship from enemies.\n\
             - **Distress**: Dock with the ship that sent a distress call.\n\
             - **Supply**: Deliver the requested items to a ship that needs help.\n\
             - **Bounty**: Neutralize the bounty target.\n\n\
             Unaccepted job offers expire after some time. Once you accept a job, it has no \
             time limit.",
            "wiki/interface#jobs",
            &["Once you accept a job, it has no time limit."],
        ),
        drill(
            "map_delivery",
            LessonCategory::MapAndJobs,
            90,
            "Your first job",
            still(
                "map_delivery",
                "a finished job in the Jobs pane, ready to hand in",
            ),
            "Fly back to the station that offered the job and dock. Open **Jobs** and press \
             **Hand in** to collect your credits.",
            "wiki/interface#jobs",
            PRACTICE_DELIVERY_ID,
            &["Follow the gold marker in the flight HUD to your next job objective."],
        ),
        slide(
            "map_hail",
            LessonCategory::MapAndJobs,
            100,
            "Distress calls",
            still("map_hail", "a gold DISTRESS CALL chip over a ship that needs help"),
            "A gold **DISTRESS CALL** marker shows a ship that needs help and offers you a job. \
             The job appears at the top of the **Jobs** tab. You can accept a distress call \
             without docking, but the offer expires after a few minutes. You receive the reward \
             automatically when you complete the job.",
            "wiki/interface#a-hail-job",
            &["Click the X button to decline a distress call with no penalty."],
        ),
        slide(
            "map_goal",
            LessonCategory::MapAndJobs,
            110,
            "Starting role goal",
            still(
                "map_goal",
                "the goal of a new game below the jobs in the Jobs pane",
            ),
            "When you start a **New Game**, you choose a role. Your role gives you a **goal** \
             at the bottom of the **Jobs** tab. When you complete a step, press **Hand in** to \
             collect the reward.",
            "wiki/interface#jobs",
            &["Each starting role gives you a different path and set of objectives in a New Game."],
        ),
    ]
}
