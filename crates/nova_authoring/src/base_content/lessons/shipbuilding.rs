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
            "A ship is a pile of blocks that hold on to each other, and we call them sections. \
             Every one has a single job: hull, thruster, gun, computer. Shoot one off and only \
             that job is gone.",
            "wiki/sections#what-every-section-shares",
            &["Every section of a ship has one job."],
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
            "Pick Sandbox in the main menu, then double click a ship to open it. Hold the right \
             mouse button to look around it, and use the wheel to get closer.",
            "wiki/keybinds#editor",
            &["Double click a ship in the editor to work on it."],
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
            "Press Parts and pick one. Move it over your ship and it snaps on by itself. R turns \
             it, F takes its next side, and a click puts it there. Made a mess? Ctrl+Z.",
            "wiki/keybinds#editor",
            &["In the editor, R turns the part you hold and F takes its next side."],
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
            "Two things: a flight computer that steers, and a thruster that pushes. Everything \
             else is up to you. No computer means nobody is flying, no matter how pretty she is.",
            "wiki/sections/controller",
            &["No flight computer, no steering."],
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
            "Want to dock? Add a docking port. Want to pick things up? Add a cargo intake. Both \
             are doors, so put them on the outside and keep the space in front of them free.",
            "wiki/sections/docking#variants",
            &["Keep the space in front of a docking port free."],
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
            "A turret looks everywhere but down through its own ship, so put one on top and one \
             below. A railgun can't turn at all. It shoots where you mount it, so mount it \
             forward.",
            "wiki/sections/turret#what-it-can-bear-on",
            &["A turret can't shoot through its own ship."],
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
            "New guns and thrusters get a key by themselves. Want another one? Select the part, \
             open the Ship menu, pick Rebind Key and press it. Two guns on two keys is a nice \
             trick.",
            "wiki/keybinds#editor",
            &["Every gun and thruster can have its own key."],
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
            "Turn, Mass, Thrust, Integrity, Parts: they change with every block you add. The \
             line below them tells you what holds your turning back, and what to do about it.",
            "wiki/keybinds#the-build-readout",
            &["The numbers in the editor change with every block you add."],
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
            "Every block weighs something, and your thrusters push all of it. More weight means \
             slow to start and slow to stop. More thrusters fix that. Come and fly a bad idea.",
            "wiki/sections/thruster",
            PRACTICE_HEAVY_ID,
            &["Added a lot of hull? Add thrusters too."],
        ),
        drill(
            "build_long",
            LessonCategory::Shipbuilding,
            100,
            "Long ships",
            looping(
                "build_long",
                "a very long thin ship that turns through a gate",
            ),
            "Long ships turn slowly. The ends have to swing around, and metal only takes so much. \
             Another computer won't help here, a shorter ship will.",
            "wiki/sections/controller#what-sets-how-hard-a-ship-turns",
            PRACTICE_LONG_ID,
            &["Short ships turn faster than long ones."],
        ),
        slide(
            "build_crooked",
            LessonCategory::Shipbuilding,
            110,
            "Crooked is fine",
            still("build_crooked", "a ship with a thruster on one side only"),
            "All thrusters on one side? She still flies straight, the computer sorts it out. It \
             holds some of them back for that, so you lose a bit of push.",
            "wiki/sections/thruster#balancing-thrust-through-the-hull",
            &["Lopsided ships fly straight, but with less push."],
        ),
        slide(
            "build_spare",
            LessonCategory::Shipbuilding,
            120,
            "A spare computer",
            still("build_spare", "a ship with two flight computers"),
            "Lose your only flight computer and you're a passenger. So take two and hide them \
             deep inside. A second one also helps a very heavy ship to turn.",
            "wiki/sections/controller#stacking-controllers",
            &["A second flight computer is a good spare."],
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
            "Tired of naked blocks? Open the Ship tab at the bottom and switch on Ship Skin. It \
             puts plates on everything you build. They stop a few shots, but they weigh something \
             too.",
            "wiki/keybinds#the-inspector",
            &["Ship Skin puts plates over everything you build."],
        ),
        slide(
            "build_generate",
            LessonCategory::Shipbuilding,
            140,
            "Out of ideas?",
            looping(
                "build_generate",
                "a small ship that is replaced by a new random one",
            ),
            "Press Generate in the Ship tab and you get a whole ship. Don't like it? Reroll Seed \
             and try again. It replaces the ship you're in, and you can change every block after.",
            "wiki/keybinds#generate-a-hull",
            &["Generate builds a whole ship for you."],
        ),
        drill(
            "build_test_flight",
            LessonCategory::Shipbuilding,
            150,
            "Test flight",
            looping(
                "build_test_flight",
                "a small new ship that flies past a shipyard",
            ),
            "Press Play in the editor and fly what you built. Three questions: does it run, does \
             it stop, does it turn? Find out before somebody shoots at it.",
            "wiki/flight-autopilot#the-hull-decides-the-handling",
            PRACTICE_TEST_FLIGHT_ID,
            &["Press Play in the editor to test your ship."],
        ),
    ]
}
