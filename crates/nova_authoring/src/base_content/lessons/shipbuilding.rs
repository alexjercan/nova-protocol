//! SHIPBUILDING: the editor, what a ship needs, and what a design flies like.

use nova_training::prelude::{Lesson, LessonCategory};

use super::{drill, looping, slide, still};
use crate::base_content::scenarios::practice::{
    PRACTICE_HEAVY_ID, PRACTICE_LONG_ID, PRACTICE_TEST_FLIGHT_ID,
};

pub(super) fn lessons() -> Vec<Lesson> {
    vec![
        slide(
            "build_blocks",
            LessonCategory::Shipbuilding,
            10,
            "Ships are made of blocks",
            still(
                "build_blocks",
                "a ship in the editor with one of its blocks selected",
            ),
            "You build a ship from blocks called **sections**, and each type of section has its \
             own function.",
            "wiki/sections#what-every-section-shares",
            &["Each type of section has its own function."],
        ),
        slide(
            "build_editor",
            LessonCategory::Shipbuilding,
            20,
            "The editor",
            still(
                "build_editor",
                "a ship alone in the Ship editor, with the bar on top",
            ),
            "1. Select **Sandbox** in the main menu. This opens the Mod Hub, which lists your \
             mods.\n\
             2. Open a mod, or select **New** to create one from a template.\n\
             3. Double-click a ship in the scene or in the **Assets** tab.\n\n\
             Hold the right mouse button and move the mouse to rotate the camera around the \
             ship. Scroll the mouse wheel to zoom in or out.",
            "wiki/keybinds#editor",
            &["Double-click a ship in the scene or in the Assets tab."],
        ),
        slide(
            "build_place",
            LessonCategory::Shipbuilding,
            30,
            "Adding a part",
            looping(
                "build_place",
                "a hull block that snaps to a ship and is placed",
            ),
            "1. Select **Parts** in the top bar, or press Tab, to open the parts gallery.\n\
             2. Select a section and move it over your ship. The section snaps to the nearest \
             free side.\n\
             3. Press R to rotate the section. Press F to attach it by a different side.\n\
             4. Click to place the section.\n\n\
             To move a section that is already on the ship, point at it and press Q to pick it \
             up. To delete a section, select it and press Del.",
            "wiki/keybinds#editor",
            &["Press Ctrl+Z to undo an edit."],
        ),
        slide(
            "build_needs",
            LessonCategory::Shipbuilding,
            40,
            "What a ship needs",
            still(
                "build_needs",
                "a small ship: one computer, some hull, two thrusters",
            ),
            "A ship needs a flight computer and at least one thruster to fly. The other \
             sections depend on what you want the ship to do.\n\n\
             - **Flight computer**: Controls the ship. You cannot fly a ship without a flight \
             computer.\n\
             - **Thruster**: Accelerates the ship.",
            "wiki/sections/controller",
            &["You cannot fly a ship without a flight computer."],
        ),
        slide(
            "build_doors",
            LessonCategory::Shipbuilding,
            50,
            "Doors need space",
            still(
                "build_doors",
                "a docking port on the side of a ship, with nothing in front of it",
            ),
            "- **Docking port**: Connects your ship to a station or another ship. Leave the \
             space in front of it clear.\n\
             - **Cargo intake**: Collects canisters. Leave the space in front of it clear.",
            "wiki/sections/docking#variants",
            &["Leave clear space in front of docking ports, cargo intakes, and turrets when placing sections."],
        ),
        slide(
            "build_guns",
            LessonCategory::Shipbuilding,
            60,
            "Where to put guns",
            still(
                "build_guns",
                "a turret on the top of a ship and a railgun in its nose",
            ),
            "- **Turret**: Fires at targets. Place turrets above and below the hull to cover \
             both sides.\n\
             - **Railgun**: Fires at long range. Mount it facing forward because it cannot \
             turn.",
            "wiki/sections/turret#what-it-can-bear-on",
            &["Place turrets above and below the hull to cover both sides."],
        ),
        slide(
            "build_keys",
            LessonCategory::Shipbuilding,
            70,
            "A key for every part",
            still(
                "build_keys",
                "a thruster selected in the editor, with its key beside it",
            ),
            "The editor assigns a key to each new turret and thruster automatically. To change \
             the key, select the section, open the **Ship** menu, select **Rebind Key**, and \
             press the new key.\n\n\
             If you want to fire two turrets separately, give each turret its own key.",
            "wiki/keybinds#editor",
            &["If you want to fire two turrets separately, give each turret its own key."],
        ),
        slide(
            "build_numbers",
            LessonCategory::Shipbuilding,
            80,
            "The five numbers",
            still(
                "build_numbers",
                "the numbers of a ship: Turn, Mass, Thrust, Integrity and Parts",
            ),
            "The **Hierarchy** panel shows the **Turn**, **Mass**, **Thrust**, **Integrity**, \
             and **Parts** of your ship while you build. The line below these stats shows what \
             limits the turn speed.",
            "wiki/keybinds#the-build-readout",
            &["The line below these stats shows what limits the turn speed."],
        ),
        drill(
            "build_heavy",
            LessonCategory::Shipbuilding,
            90,
            "Heavy ships",
            looping(
                "build_heavy",
                "a big square ship that speeds up very slowly",
            ),
            "Every section adds mass, and your thrusters must move all of it. If you add more \
             thrusters, the ship accelerates faster. Each thruster also adds mass, so each \
             extra thruster helps a little less than the one before.",
            "wiki/sections/thruster",
            PRACTICE_HEAVY_ID,
            &["If you add more thrusters, the ship accelerates faster."],
        ),
        drill(
            "build_long",
            LessonCategory::Shipbuilding,
            100,
            "Long ships",
            looping(
                "build_long",
                "a very long thin ship that speeds up toward a gate",
            ),
            "Long ships turn slowly. To make a ship turn faster, make it shorter. On most \
             ships, a second flight computer does not increase the turn speed.",
            "wiki/sections/controller#what-sets-how-hard-a-ship-turns",
            PRACTICE_LONG_ID,
            &["To make a ship turn faster, make it shorter."],
        ),
        slide(
            "build_crooked",
            LessonCategory::Shipbuilding,
            110,
            "Uneven thrusters",
            still("build_crooked", "a ship with a thruster on one side only"),
            "You can place thrusters on only one side of the ship. The flight computer keeps \
             the ship flying straight, but the ship has less thrust.",
            "wiki/sections/thruster#balancing-thrust-through-the-hull",
            &["You can place thrusters on only one side of the ship."],
        ),
        slide(
            "build_spare",
            LessonCategory::Shipbuilding,
            120,
            "A spare computer",
            still("build_spare", "a ship with two flight computers"),
            "Place a second flight computer inside the hull as a spare. You can still fly if \
             the first one is destroyed.",
            "wiki/sections/controller#stacking-controllers",
            &["Place a second flight computer inside the hull as a spare."],
        ),
        slide(
            "build_skin",
            LessonCategory::Shipbuilding,
            130,
            "Ship Skin",
            looping(
                "build_skin",
                "bare blocks, then plates that close over them",
            ),
            "Open the **Ship** tab at the bottom of the screen and turn on **Ship Skin** to \
             cover your sections with armor plates. The plates absorb some weapon damage, but \
             they also add mass.",
            "wiki/keybinds#the-inspector",
            &["Turn on Ship Skin to cover your sections with armor plates."],
        ),
        slide(
            "build_generate",
            LessonCategory::Shipbuilding,
            140,
            "Generate a ship",
            looping(
                "build_generate",
                "a small ship that is replaced by a new random one",
            ),
            "Select **Generate** in the **Ship** tab to create a complete ship. To get a \
             different ship, select **Reroll** and then select **Generate** again.",
            "wiki/keybinds#generate-a-hull",
            &["Generate replaces all sections of the ship that is open in the editor."],
        ),
        drill(
            "build_test_flight",
            LessonCategory::Shipbuilding,
            150,
            "Test flight",
            looping(
                "build_test_flight",
                "a small new ship that turns around to stop near asteroids",
            ),
            "1. Select the **Back to** button in the top bar to return to the scenario. You \
             cannot select **Play** while a ship is open in the Ship Editor.\n\
             2. Select **Play** to start the scenario and fly your ship. Test how it \
             accelerates, brakes, and turns.\n\
             3. Press F1 to return to the editor. To change the ship, double-click it again.",
            "wiki/flight-autopilot#the-hull-decides-the-handling",
            PRACTICE_TEST_FLIGHT_ID,
            &["You cannot select Play while a ship is open in the Ship Editor."],
        ),
    ]
}
