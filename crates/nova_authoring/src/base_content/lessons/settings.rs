//! SETTINGS: make the game fit the player.

use nova_training::prelude::{Lesson, LessonCategory};

use super::{looping, slide, still};

pub(super) fn lessons() -> Vec<Lesson> {
    vec![
        slide(
            "settings_keys",
            LessonCategory::Settings,
            10,
            "Change any key",
            still("settings_keys", "the Controls tab with one key waiting for a new press"),
            "Don't like a key? In Settings, open Controls, click it and press the one you want. \
             These lessons will show your new key from then on. Pretty neat, right?",
            "wiki/settings#controls",
            &["You can change almost every key in Settings."],
        ),
        slide(
            "settings_mouse",
            LessonCategory::Settings,
            20,
            "Mouse too fast?",
            looping("settings_mouse", "the MOUSE group with its Look, RCS and Free Camera sliders"),
            "Under Controls there's a page called MOUSE. Look is how fast your view and your ship \
             turn, RCS is for sliding. Invert Y is there too, for the people who like it that \
             way.",
            "wiki/settings#mouse",
            &["Look changes how fast the mouse turns your view."],
        ),
        slide(
            "settings_graphics",
            LessonCategory::Settings,
            30,
            "Slow computer?",
            still("settings_graphics", "the Graphics tab with its Low, Medium and High presets"),
            "Game not smooth? Go to Graphics and pick Medium or Low. If only the shaking bothers \
             you, you can turn off just that.",
            "wiki/settings#graphics-quality",
            &["A lower graphics preset makes the game faster."],
        ),
        slide(
            "settings_audio",
            LessonCategory::Settings,
            40,
            "Too loud?",
            still("settings_audio", "the four sliders of the Audio tab"),
            "Four sliders: Master is everything, Interface is the clicks, Effects is the booms, \
             Music is the music. Yes, you can turn off the music. No, I won't be sad.",
            "wiki/settings#audio",
            &["Master changes every sound at once."],
        ),
        slide(
            "settings_interface",
            LessonCategory::Settings,
            50,
            "Bigger letters",
            still("settings_interface", "the Interface tab with the theme and the UI scale"),
            "Text too small? UI scale makes everything bigger. And Theme changes how the whole \
             thing looks. Try them both, you can't break anything.",
            "wiki/settings#interface",
            &["UI scale makes the text bigger."],
        ),
        slide(
            "settings_messages",
            LessonCategory::Settings,
            60,
            "Do I talk too fast?",
            still("settings_messages", "the Next message row, set to On key"),
            "Set Next message to On key and I wait until you press {key:message_next}. On Auto I \
             go on by myself when you had time to read.",
            "wiki/settings#interface",
            &["Next message can wait for your key."],
        ),
        slide(
            "settings_world",
            LessonCategory::Settings,
            70,
            "Stop the world",
            still("settings_world", "the World in Tab row, set to Stops"),
            "You want to read your cargo list in peace? Set World in Tab to Stops, and time \
             stands still while the big screen is open.",
            "wiki/settings#interface",
            &["World in Tab can stop time while you read."],
        ),
        slide(
            "settings_scenarios",
            LessonCategory::Settings,
            80,
            "More to play",
            still("settings_scenarios", "the scenario picker with a campaign open"),
            "Scenarios in the main menu has short missions and whole stories. The big one, Open \
             World, is under New Game.",
            "wiki/scenarios#what-a-scenario-places",
            &["Scenarios has missions and stories."],
        ),
        slide(
            "settings_mods",
            LessonCategory::Settings,
            90,
            "Mods",
            still("settings_mods", "the Mods screen, with the base game and a mod to switch on"),
            "Other people make ships, weapons and missions too. You switch them on in Mods. You \
             can make your own, by the way: even the base game is just a mod.",
            "create/mod-files",
            &["Switch mods on in the main menu."],
        ),
        slide(
            "settings_console",
            LessonCategory::Settings,
            100,
            "The secret console",
            looping("settings_console", "NOVA COMMANDS open over a flight"),
            "Press `;` and you get a command line, like in the old days. `help` shows what it can \
             do and Tab finishes your words. Time stops while it's open. Escape brings you back.",
            "wiki/commands#getting-in-and-out",
            &["Press `;` for the console. Type `help`."],
        ),
        slide(
            "settings_cheats",
            LessonCategory::Settings,
            110,
            "Cheating",
            still("settings_cheats", "the console refusing a cheat until cheats are armed"),
            "The console can cheat for you: more money, more stuff, bullets that never run out. You have to arm it \
             first, and the game remembers that you did. I won't tell anybody.",
            "wiki/commands#cheats",
            &["The game marks a run where you cheated."],
        ),
    ]
}
