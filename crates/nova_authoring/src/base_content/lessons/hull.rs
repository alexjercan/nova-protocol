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
            "Hull damage",
            still(
                "hull_read",
                "the Hull pane of a ship with green sections and a few yellow ones",
            ),
            "Open the **Hull** tab. A **yellow** section is damaged. A **red** section is close \
             to destruction. A **dark** block marks a destroyed section. Click any section to \
             see its name and integrity.",
            "wiki/interface#the-hull",
            &["Repair a red flight computer first so you do not lose control of your ship."],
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
            "Select the damaged section in the **Hull** tab and press **Repair** \
             ({key:hull_repair}). Repairs use hull plates from your cargo, and you can repair \
             while in flight.",
            "wiki/interface#the-hull",
            PRACTICE_REPAIR_ID,
            &["Keep hull plates in your cargo so you can repair damaged sections during flight."],
        ),
        slide(
            "hull_kit",
            LessonCategory::Hull,
            30,
            "The quick fix",
            still("hull_kit", "a repair kit in Inventory with its Use button"),
            "A **repair kit** repairs sections faster. Select a repair kit in **Inventory** and \
             press **Use**.",
            "wiki/interface#using-a-repair-kit",
            &["Select a repair kit in Inventory and press Use."],
        ),
        drill(
            "hull_rebind",
            LessonCategory::Hull,
            40,
            "A key for your gun",
            still("hull_rebind", "a gun in Hull that waits for its new key"),
            "Select a turret, thruster, or mining beam in **Hull**. Press **Rebind** \
             ({key:hull_rebind}), then press the new key you want to assign.",
            "wiki/interface#rebinding-a-section",
            PRACTICE_REBIND_ID,
            &["Assign different keys to two turrets if you want to fire them separately."],
        ),
        drill(
            "hull_add",
            LessonCategory::Hull,
            50,
            "Adding a part at a station",
            still("hull_add", "a docking port held over a ship in Hull"),
            "Dock at a station, open **Hull**, and select **Catalogue**. Choose a section, \
             press **Place**, and move it over your ship. A green outline marks a valid \
             position, and a red outline marks an invalid position. Click to place the \
             section.\n\n\
             The Catalogue shows only sections you have unlocked.",
            "wiki/interface#adding-a-section",
            PRACTICE_REFIT_ID,
            &["Leave clear space in front of docking ports, cargo intakes, and turrets when placing sections."],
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
            "Dock at a station and select the section in **Hull**. Use **Remove** to take off the \
             section and recover some of its materials into your cargo. You cannot remove a section \
             if the ship would split.",
            "wiki/interface#deleting-a-section",
            &["You can remove a destroyed section anywhere without docking."],
        ),
        slide(
            "hull_rebuild",
            LessonCategory::Hull,
            70,
            "Rebuild",
            still(
                "hull_rebuild",
                "a lost section picked in Hull with its Rebuild button",
            ),
            "You cannot repair a destroyed section with hull plates. Dock at a station, select \
             the dark block in **Hull**, and press **Rebuild**.",
            "wiki/interface#the-hull",
            &["You cannot repair a destroyed section with hull plates."],
        ),
        drill(
            "hull_rescue",
            LessonCategory::Hull,
            80,
            "Call SOS",
            still(
                "hull_rescue",
                "a ship with no thrusters left and the Call SOS warning on top",
            ),
            "If damage leaves your ship unable to fly or dock, open **Hull** and press **Call \
             SOS**. The nearest friendly or neutral station brings your ship in and rebuilds \
             the sections needed for flight. The service costs credits, and the station still \
             helps you if you do not have enough credits to pay the full amount.",
            "wiki/interface#the-hull",
            PRACTICE_RESCUE_ID,
            &["Use Call SOS when hull damage destroys your thrusters or flight computer."],
        ),
    ]
}
