//! START HERE: five slides, nothing to fly.

use nova_training::prelude::{Lesson, LessonCategory};

use super::{slide, still};

pub(super) fn lessons() -> Vec<Lesson> {
    vec![
        slide(
            "start_units",
            LessonCategory::StartHere,
            10,
            "Units",
            still(
                "start_units",
                "a ship under way behind a raider, with the distance and the speed on the HUD",
            ),
            "Distance is in meters, and in kilometers when it gets far. Speed is in meters per \
             second. One block of a ship is 10 meters wide, so that's your ruler, Cadet.",
            "wiki/glossary#units",
            &["One block of a ship is 10 meters wide."],
        ),
        slide(
            "start_hud",
            LessonCategory::StartHere,
            20,
            "The HUD",
            still(
                "start_hud",
                "a ship in flight with the task at the top, the speed beside the ship, the \
                 target at the top right and the keys at the bottom",
            ),
            "This is what you see when you fly. Your task is at the top. Your speed is next to \
             your ship. The thing you locked is in the top right corner. Your keys are at the \
             bottom.",
            "wiki/hud",
            &["Lost? Your task is always at the top of the screen."],
        ),
        slide(
            "start_keys",
            LessonCategory::StartHere,
            30,
            "The keys",
            still(
                "start_keys",
                "the row of keys along the bottom of the screen, each one with its name",
            ),
            "The bar at the bottom shows the keys you can use right now. When something new is \
             possible, its key shows up there. In a lesson the bar only has the keys of that \
             lesson.",
            "wiki/hud#flight-readouts",
            &["No idea what to press? Look at the bar at the bottom of the screen."],
        ),
        slide(
            "start_messages",
            LessonCategory::StartHere,
            40,
            "Messages",
            still(
                "start_messages",
                "the instructor's face and words in the message box at the bottom of the screen",
            ),
            "When somebody talks to you, it shows up down here. The next message comes by itself \
             when you had the time to read. Too slow for you? Press {key:message_next}",
            "wiki/hud#what-is-on-screen-and-when",
            &["Messages move on by themselves when you had the time to read them."],
        ),
        // Esc is no binding of the table: the game reserves it, so it is
        // spelled out.
        slide(
            "start_pause",
            LessonCategory::StartHere,
            50,
            "Pause and Retry",
            still(
                "start_pause",
                "the pause menu over a stopped flight: Resume, Retry, Settings, Back to Main \
                 Menu and Exit",
            ),
            "Need a break? Esc, or Start on a gamepad, stops everything. From there you can go on, \
             leave, or press Retry to start again. Nobody counts your retries, Cadet.",
            "wiki/getting-started#launch-and-start",
            &["Retry in the pause menu starts the level again."],
        ),
    ]
}
