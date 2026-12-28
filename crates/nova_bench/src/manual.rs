//! What the agent is told: the pilot manual (the system prompt), the flight
//! manual's pages, the opening message and the one nudge. Every text is a
//! `.md` file beside this one, so a change to the wording is a doc edit.
//!
//! The split is by WHO NEEDS THE KNOWLEDGE. The manual holds how to drive the
//! game blind - the tools, the act-and-tick loop, the gesture verbs, the
//! view's field names, and the control-response constants that stand in for a
//! screen. The pages hold what the game IS, which a player with a screen
//! learns too. The test for one line: would a player ever need this? Turret
//! range, yes - a page. 27 pixels of `camera_rotate` per degree, never - the
//! manual, because an agent commits to an input for 60 to 300 ticks and has
//! to know what it will do before it does it.

use serde_json::Value;

use crate::game::PlayTarget;

/// The system prompt.
pub const MANUAL: &str = include_str!("manual.md");

/// The tools the referee answers, in the order the manual introduces them.
///
/// One source of truth: the pi spawn's `--tools` allowlist is built from this,
/// and a test holds the TypeScript relay to it. Nothing links the relay to the
/// referee at compile time - it is resolved by path at run time - so a tool
/// registered on one side and forgotten on the other would simply be absent,
/// with no error anywhere.
pub const TOOLS: &[&str] = &["observe", "act", "page", "finish"];

/// The tools as the `--tools` allowlist spells them.
pub fn tool_list() -> String {
    TOOLS.join(",")
}

/// The flight manual, by page name. Read one with the `page` tool.
pub const PAGES: &[(&str, &str)] = &[
    ("targeting", include_str!("pages/targeting.md")),
    ("weapons", include_str!("pages/weapons.md")),
    ("travel", include_str!("pages/travel.md")),
    ("orbit", include_str!("pages/orbit.md")),
    ("fighting", include_str!("pages/fighting.md")),
    ("docking", include_str!("pages/docking.md")),
    ("mining", include_str!("pages/mining.md")),
    ("cargo", include_str!("pages/cargo.md")),
];

/// One page by name, or `None` for a name that is not a page.
pub fn page(name: &str) -> Option<&'static str> {
    PAGES
        .iter()
        .find(|(page, _)| *page == name)
        .map(|(_, text)| *text)
}

/// The page names, as the error that lists them prints them.
pub fn page_names() -> String {
    PAGES
        .iter()
        .map(|(name, _)| *name)
        .collect::<Vec<_>>()
        .join(", ")
}

/// The goal when `--goal` is not given.
pub const DEFAULT_GOAL: &str = "Complete the scenario's objectives and reach the Victory outcome. \
Take as little damage as you can and do not waste ammunition.";

/// The default goal in an open world without scenario Victory objectives.
pub const NEW_GAME_GOAL: &str = "Create the requested New Game world, then fly and explore it. Report what you did and the state of your ship.";

/// What pi is told when it settles with the run still open.
pub const NUDGE: &str = "The run is not over: the referee has not declared an outcome and you \
have budget left. Keep playing with `act`, or call `finish` if you have reached the goal or \
cannot make progress.";

/// The first user message: the target, the goal, and the first view.
pub fn opening(target: &PlayTarget, goal: &str, first: &Value) -> String {
    let setup = match target {
        PlayTarget::Scenario(scenario) => format!("Scenario: {}", scenario.label()),
        PlayTarget::NewGame { world_seed } => format!(
            "New Game: from MainMenu click `New Game Button`. For each click, move with \
{{\"pointer\":{{\"to\":\"<target name>\"}}}}, then press and release left with separate acts \
{{\"pointer\":{{\"press\":\"left\"}}}} and {{\"pointer\":{{\"release\":\"left\"}}}}. \
Leave `World Name Field` on the `New World` it opens with. For `World Seed Field`, use its `ui.targets` rect [x,y,w,h] and move to \
[x+w-2,y+h/2] before clicking: the caret must be at the end, not the middle. Send ten \
{{\"key\":\"Backspace\"}} gestures (one per digit of any u32) to clear the prefilled value. \
Send {{\"text\":\"{world_seed}\"}}, then click `World Next Button`. It stays disabled while the \
seed's chart is drawn: if `Create World Button` does not show, click it again. Leave the start role it \
selects first, and click `Create World Button`. Do not append to the prefilled seed. Check game_state and scenario after Create; the referee confirms the world seed and refuses a different \
world. --seed is separate gameplay RNG, not the World Seed field."
        ),
    };
    format!(
        "{setup}\nGoal: {goal}\n\nYour first observation:\n```json\n{first:#}\n```\n\n\
Begin. Use only the {tools} tools. Call finish when the goal is reached or when you cannot \
make progress.",
        tools = TOOLS.join(", ")
    )
}
