//! HULL AND SHIP: what the Hull pane says, how to mend a ship, and how to
//! change one.

use nova_training::prelude::{Lesson, LessonCategory};

use super::{drill, slide, still};
use crate::base_content::scenarios::practice::{
    PRACTICE_REBIND_ID, PRACTICE_REFIT_ID, PRACTICE_REPAIR_ID, PRACTICE_RESCUE_ID,
};

pub(super) fn lessons() -> Vec<Lesson> {
    vec![
        slide(
            "hull_read",
            LessonCategory::Hull,
            10,
            "How bad is it?",
            still(
                "hull_read",
                "the Hull pane of a ship with green sections and a few yellow ones",
            ),
            "Hull shows your ship, block by block. Yellow has scratches, red is nearly gone, and \
             a dark hole is where something used to be. Click a block to see what it is and how \
             it feels.",
            "wiki/interface#the-hull",
            &["In Hull, red blocks are nearly gone."],
        ),
        drill(
            "hull_repair",
            LessonCategory::Hull,
            20,
            "Fixing your ship",
            still(
                "hull_repair",
                "a damaged section with a repair running on it",
            ),
            "Got scratches? Click the block in Hull and press {key:hull_repair}. Your crew puts \
             hull plates on it, one after the other, even while you fly. The plates come out of \
             your cargo.",
            "wiki/interface#the-hull",
            PRACTICE_REPAIR_ID,
            &["Repairs use hull plates from your cargo."],
        ),
        slide(
            "hull_kit",
            LessonCategory::Hull,
            30,
            "The quick fix",
            still("hull_kit", "a repair kit in Inventory with its Use button"),
            "No time for plates? A repair kit works on your damage for you. Pick one in \
             Inventory and press Use. One kit at a time, please.",
            "wiki/interface#using-a-repair-kit",
            &["Use a repair kit from Inventory."],
        ),
        drill(
            "hull_rebind",
            LessonCategory::Hull,
            40,
            "A key for your gun",
            still("hull_rebind", "a gun in Hull that waits for its new key"),
            "Every gun can have its own key, and thrusters can too. Click it in Hull, press \
             Rebind, press the key. Done.",
            "wiki/interface#rebinding-a-section",
            PRACTICE_REBIND_ID,
            &["Give any gun its own key in Hull."],
        ),
        drill(
            "hull_add",
            LessonCategory::Hull,
            50,
            "Adding a part",
            still("hull_add", "a docking port held over a ship in Hull"),
            "You don't need the editor to change your ship. Dock with a station, open Hull, then \
             Catalogue, and put a new part right on it.",
            "wiki/interface#adding-a-section",
            PRACTICE_REFIT_ID,
            &["Stations let you add parts to your ship."],
        ),
        slide(
            "hull_remove",
            LessonCategory::Hull,
            60,
            "Taking a part off",
            still(
                "hull_remove",
                "a picked section with the red Remove button below it",
            ),
            "Don't like a part? Pick it in Hull at a station and press Remove. You get some of \
             what it was made of back. If the ship would fall apart without it, the game won't \
             let you.",
            "wiki/interface#deleting-a-section",
            &["Remove gives you some of a part's materials back."],
        ),
        slide(
            "hull_rebuild",
            LessonCategory::Hull,
            70,
            "Something is missing",
            still(
                "hull_rebuild",
                "a lost section picked in Hull with its Rebuild button",
            ),
            "Plates fix scratches, not holes. When a whole block is shot off, dock with a \
             station, click the dark hole in Hull, and press Rebuild.",
            "wiki/interface#the-hull",
            &["Only a station can rebuild a lost part."],
        ),
        drill(
            "hull_rescue",
            LessonCategory::Hull,
            80,
            "Help!",
            still(
                "hull_rescue",
                "a ship with no thrusters left and the Call SOS warning on top",
            ),
            "No thrusters, no computer, no way home? Open Hull and press Call SOS. The nearest \
             station that doesn't hate you pulls you in and fixes the worst of it. They send you \
             the bill.",
            "wiki/interface#the-hull",
            PRACTICE_RESCUE_ID,
            &["Stranded? Call SOS from Hull."],
        ),
    ]
}
