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
            "Open Settings, **Controls**. Click a keybind and press the new key. You can rebind \
             almost all controls. Press **Reset Defaults** to restore the default keybinds.",
            "wiki/settings#controls",
            &["A red keybind means another action already uses that key."],
        ),
        slide(
            "settings_mouse",
            LessonCategory::Settings,
            20,
            "Mouse too fast?",
            looping("settings_mouse", "the MOUSE group with its Look, RCS and Free Camera sliders"),
            "Open Settings, **Controls**, **MOUSE**. **Look** changes camera turning \
             sensitivity, **RCS** changes mouse sensitivity for RCS movement, and **Invert Y** \
             reverses vertical mouse movement.",
            "wiki/settings#mouse",
            &["Lower the Look value if camera movement turns your ship too quickly."],
        ),
        slide(
            "settings_graphics",
            LessonCategory::Settings,
            30,
            "Slow computer?",
            still("settings_graphics", "the Graphics tab with its Low, Medium and High presets"),
            "Open Settings, **Graphics**, and choose the **Medium** or **Low** preset. You can \
             also turn off **Camera shake** here.",
            "wiki/settings#graphics-quality",
            &["Lower the Resolution if the game still runs slowly after changing the graphics preset."],
        ),
        slide(
            "settings_audio",
            LessonCategory::Settings,
            40,
            "Too loud?",
            still("settings_audio", "the four sliders of the Audio tab"),
            "Open Settings, **Audio**. **Master** changes overall volume. **Interface**, \
             **Effects**, and **Music** adjust each sound category separately.",
            "wiki/settings#audio",
            &["Use the Music slider to lower or mute only the music."],
        ),
        slide(
            "settings_interface",
            LessonCategory::Settings,
            50,
            "Bigger letters",
            still("settings_interface", "the Interface tab with the theme and the UI scale"),
            "Open Settings, **Interface**:\n\n\
             - **UI scale**: Changes the size of text and interface panels.\n\
             - **Keybind ribbon**: Set to **Shown** to keep the keybind ribbon visible.",
            "wiki/settings#interface",
            &["UI scale changes the size of text and interface panels."],
        ),
        slide(
            "settings_messages",
            LessonCategory::Settings,
            60,
            "Do I talk too fast?",
            still("settings_messages", "the Next message row, set to On key"),
            "Open Settings, **Interface**:\n\n\
             - **Next message**: Set to **On key** to keep each message on screen until you \
             press {key:message_next}.",
            "wiki/settings#interface",
            &["Set Next message to On key to keep each message on screen."],
        ),
        slide(
            "settings_world",
            LessonCategory::Settings,
            70,
            "Stop the world",
            still("settings_world", "the World in Tab row, set to Stops"),
            "To pause game time while the interface is open, open Settings, Interface, and set \
             **World in Tab** to **Stops**.",
            "wiki/settings#interface",
            &["Set World in Tab to Stops to pause game time while the interface is open."],
        ),
        slide(
            "settings_scenarios",
            LessonCategory::Settings,
            80,
            "More to play",
            still("settings_scenarios", "the scenario picker with a campaign open"),
            "In the main menu, select **Scenarios** to play the tutorial stories and Season 1. \
             Select **New Game** to start an open world.",
            "wiki/scenarios#what-a-scenario-places",
            &["Select a tutorial story under Scenarios if you are new to the game."],
        ),
        slide(
            "settings_mods",
            LessonCategory::Settings,
            90,
            "Mods",
            still("settings_mods", "the Mods screen, with the base game and a mod to switch on"),
            "In the main menu, select **Mods** to browse ships, weapons, and scenarios created \
             by other players.",
            "create/mod-files",
            &["Select Mods to browse ships, weapons, and scenarios created by other players."],
        ),
        slide(
            "settings_console",
            LessonCategory::Settings,
            100,
            "The secret console",
            looping("settings_console", "NOVA COMMANDS open over a flight"),
            "Press `;` to open the command console. Game time pauses while it is open. Type \
             `help` to list available commands, and press Esc to close the console.",
            "wiki/commands#getting-in-and-out",
            &["Type help to list available commands."],
        ),
        slide(
            "settings_cheats",
            LessonCategory::Settings,
            110,
            "Cheating",
            still("settings_cheats", "the console refusing a cheat until cheats are armed"),
            "Type `cheats enable` to enable cheat commands. Enabling cheats permanently marks \
             the current run as using cheats.",
            "wiki/commands#cheats",
            &["Enabling cheats permanently marks the current run as using cheats."],
        ),
    ]
}
