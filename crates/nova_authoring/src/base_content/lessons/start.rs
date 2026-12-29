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
            "**Distance** is measured in meters (m), and in kilometers (km) when it gets far. \
             **Speed** is measured in meters per second (m/s). Ships are built from **blocks**, \
             and one block is 10 m wide.",
            "wiki/glossary#units",
            &["Multiply the number of blocks along a ship by 10 to get its length in meters."],
        ),
        slide(
            "start_hud",
            LessonCategory::StartHere,
            20,
            "The HUD",
            still(
                "start_hud",
                "a ship behind a locked freighter, with the objective at the top, the speed \
                 beside the ship, the target at the top right and the keys at the bottom",
            ),
            "The **HUD** shows your speed. It also shows your current objective at the top of the \
             screen, your locked target in the top right corner, and the available keys at the \
             bottom.\n\n\
             The HUD shows most indicators only when they apply. For example, the target display \
             appears after you lock a target.",
            "wiki/hud",
            &["Check the objective at the top of the screen if you are not sure what to do next."],
        ),
        slide(
            "start_keys",
            LessonCategory::StartHere,
            30,
            "Keybinds",
            still(
                "start_keys",
                "the row of keys along the bottom of the screen, each one with its name",
            ),
            "The **keybind ribbon** at the bottom of the screen shows the keys you can use right \
             now.\n\n\
             A **lit key** shows an action currently in use. A **dark key** shows an action that \
             is unavailable right now.\n\n\
             When you play a scenario, a key may be highlighted in **gold** to show that it is \
             relevant to the current objective.\n\n\
             By default, the keybind ribbon fades out after a few seconds. To keep it visible, \
             open Settings, Interface, and set **Keybind ribbon** to **Shown**.",
            "wiki/hud#flight-readouts",
            &["Look at the keybind ribbon at the bottom of the screen to check which keys are available."],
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
            "Messages appear at the bottom of the screen. The game advances to the next message \
             when the reading time ends or when you press {key:message_next}. If the message is \
             still appearing, press {key:message_next} once to show the full text and press \
             {key:message_next} again to go to the next message.",
            "wiki/hud#what-is-on-screen-and-when",
            &["The game advances to the next message when the reading time ends."],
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
            "Press Esc, or the Start button on a gamepad, to pause the game and open the pause \
             menu.\n\n\
             - **Resume**: Closes the menu. Esc does the same.\n\
             - **Retry**: Starts the level again. In a saved world the button reads **Load last \
             save**.\n\
             - **Settings**: Opens the settings.\n\
             - **Back to Main Menu**: Ends the level and opens the main menu.\n\
             - **Exit**: Closes the game.",
            "wiki/getting-started#launch-and-start",
            &["Select Retry in the pause menu if you want to restart the level."],
        ),
    ]
}
