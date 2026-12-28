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
            "Your ship's computer",
            still(
                "map_open",
                "the interface over the cockpit, with its row of panes on top",
            ),
            "{key:interface_toggle} opens the big screen: map, cargo, jobs, everything. \
             {key:interface_next_tab} goes to the next page. Careful, the world does NOT wait \
             while you read. So maybe not in the middle of a fight.",
            "wiki/interface#opening-and-closing",
            &["The world goes on while the interface is open."],
        ),
        slide(
            "map_messages",
            LessonCategory::MapAndJobs,
            20,
            "Missed a message?",
            still("map_messages", "the Comms pane with every line said so far"),
            "I talk a lot, I know. {key:message_next} skips to the next line. And when you \
             skipped too much, open Comms: everything anybody ever told you is in there, with \
             what you still have to do.",
            "wiki/interface#comms",
            &["Comms keeps every message you got."],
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
            "You're in the middle, everything else is around you. Blue is a friend, red is not, \
             gold is where you have to go. Click on something and the Map tells you its name and \
             how far it is.",
            "wiki/interface#the-map",
            &["On the Map, gold is where you have to go."],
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
            "You don't have to see a thing to fly there. Pick it on the Map, press Go to, and \
             close the Map. The ship does the rest, even with a broken radar.",
            "wiki/interface#the-map",
            PRACTICE_MAP_ID,
            &["Go to on the Map works without a radar lock."],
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
            "The open world is cut into sectors, big boxes of space. Press Sectors on the Map to \
             see them all. The ones you visited are filled in, the others are a surprise. Every \
             station you find stays on it.",
            "wiki/interface#the-map",
            &["Every station you find stays on the Sectors map."],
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
            "Stations are where people live, and where the money is. Fly up, find a port with no \
             ship at it, and dock. They always keep one free for you.",
            "wiki/sections/docking#who-lets-you-dock",
            PRACTICE_VISIT_ID,
            &["Every station keeps one docking port free for you."],
        ),
        slide(
            "map_people",
            LessonCategory::MapAndJobs,
            70,
            "Who are these people?",
            still(
                "map_people",
                "a locked ship with its people and its job in the name",
            ),
            "Lock a ship and read its name. First comes who it belongs to, then what it does, \
             like Halurmar / Scavenger. If it says derelict, nobody's home anymore, and what's \
             inside is yours to take.",
            "wiki/ships#generated-ships",
            &["The name of a ship says who owns it and what it does."],
        ),
        slide(
            "map_jobs",
            LessonCategory::MapAndJobs,
            80,
            "What kind of work?",
            still("map_jobs", "the Jobs pane with three offers of a station"),
            "Every station with people has three jobs for you. Bring something, get something \
             out of a wreck, keep a ship safe, or get rid of one. An offer goes away after 20 \
             minutes, a job you took never does.",
            "wiki/interface#jobs",
            &["A job you accepted never runs out."],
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
            "Dock, open Jobs and press the check to take one. Do the work, come back to the same \
             station, and press the green credit. That's how you get rich. Slowly.",
            "wiki/interface#jobs",
            PRACTICE_DELIVERY_ID,
            &["You get paid at the station that gave you the job."],
        ),
        slide(
            "map_hail",
            LessonCategory::MapAndJobs,
            100,
            "Somebody is calling",
            still("map_hail", "a gold DISTRESS CALL chip over a ship that needs help"),
            "Sometimes a gold DISTRESS CALL sign pops up while you fly. That's a ship in trouble. You \
             find its job in Jobs, and you can say yes from right where you are. But they only \
             wait five minutes, so make up your mind.",
            "wiki/interface#a-hail-job",
            &["You can accept a distress call without docking."],
        ),
        slide(
            "map_goal",
            LessonCategory::MapAndJobs,
            110,
            "No idea what to do?",
            still(
                "map_goal",
                "the goal of a new game below the jobs in the Jobs pane",
            ),
            "When you start a New Game you pick who you are, and that comes with a goal. It's at \
             the bottom of Jobs, one step at a time. Finished one? Press Hand in and get your \
             reward, wherever you are.",
            "wiki/interface#jobs",
            &["Your goal pays from anywhere: press Hand in in Jobs."],
        ),
    ]
}
