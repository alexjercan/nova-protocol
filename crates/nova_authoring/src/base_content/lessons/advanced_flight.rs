//! ADVANCED FLIGHT: roll, RCS, matched speed, canceling the autopilot, and docking.

use nova_training::prelude::{Lesson, LessonCategory};

use super::{drill, looping, slide, still};
use crate::base_content::scenarios::practice::{
    PRACTICE_CANCEL_ID, PRACTICE_DOCK_ID, PRACTICE_HELM_ID, PRACTICE_MATCH_ID, PRACTICE_RCS_ID,
    PRACTICE_ROLL_ID,
};

pub(super) fn lessons() -> Vec<Lesson> {
    vec![
        drill(
            "flight_roll",
            LessonCategory::AdvancedFlight,
            10,
            "Roll",
            looping("flight_roll", "a wide ship that rolls on its side and slips between two walls"),
            "Hold {key:roll_left} or {key:roll_right} to **roll** the ship to the left or \
             right. The ship keeps moving in the same direction.\n\n\
             You cannot roll while using Free Look, in combat mode, or while RCS or autopilot \
             is active.",
            "wiki/flight-autopilot#manual-flight",
            PRACTICE_ROLL_ID,
            &["Roll a wide ship to line it up with a narrow opening."],
        ),
        drill(
            "flight_rcs",
            LessonCategory::AdvancedFlight,
            20,
            "RCS",
            looping("flight_rcs", "a long tug that slides sideways through a narrow rack"),
            "**RCS** thrusters move the ship slowly without turning it. Hold {key:rcs_modifier} \
             and move the {look} to move sideways, forward, or back. Hold {key:rcs_modifier} \
             and scroll the mouse wheel to move up or down.\n\n\
             RCS has a limited supply. The bar below your speed shows how much RCS capacity \
             remains. The supply refills after you stop using RCS for a short time.",
            "wiki/flight-autopilot#rcs-fine-docking-thrusters",
            PRACTICE_RCS_ID,
            &["The RCS supply refills after you stop using RCS for a short time."],
        ),
        drill(
            "flight_match",
            LessonCategory::AdvancedFlight,
            30,
            "Match speed",
            looping("flight_match", "a ship that speeds up until it is as fast as the freighter beside it"),
            "Lock the ship, hold {key:rcs_modifier}, and press {key:autopilot_stop} to activate \
             **MATCH**. Your ship matches the target's speed and direction so the distance \
             between the ships stays steady.\n\n\
             **MATCH** uses only RCS. If the speed difference is large, use **GOTO** first.",
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            PRACTICE_MATCH_ID,
            &["Use MATCH before making your final approach to dock."],
        ),
        drill(
            "flight_cancel",
            LessonCategory::AdvancedFlight,
            40,
            "Cancel autopilot",
            looping("flight_cancel", "a ship on a GOTO that flies on at the same speed after a cancel"),
            "Press **CANCEL** ({key:autopilot_off}) or the **Thruster** key to turn off \
             autopilot. This cancels STOP, GOTO, ORBIT, and MATCH.",
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            PRACTICE_CANCEL_ID,
            &["Press CANCEL or the Thruster key to turn off autopilot."],
        ),
        slide(
            "flight_ports",
            LessonCategory::AdvancedFlight,
            50,
            "Docking ports",
            still("flight_ports", "a ship in front of a free port, with a cross on each of the two docking ports"),
            "Your ship and the other ship or station each need a free **docking port**.\n\n\
             Within 80 m, the HUD shows the **docking sight**: a cross on each port face and a \
             line between them. The crosses turn green when port alignment is inside the limit, \
             and the line turns green when gap, relative speed, and relative spin are inside \
             the limits.",
            "wiki/hud#docking-sight",
            &["Your ship and the other ship or station each need a free docking port."],
        ),
        drill(
            "flight_dock",
            LessonCategory::AdvancedFlight,
            60,
            "Docking",
            looping("flight_dock", "a ship that slides the last meters to another one and docks"),
            "1. Lock the ship or station and fly close to it.\n\
             2. Use **MATCH** to match its speed.\n\
             3. Use RCS to align the two docking crosses so they face each other.\n\
             4. When the crosses and the line between them turn green, press **DOCK** \
             ({key:dock}).\n\n\
             Both ships must move slowly and must not spin before docking. The docking ports \
             can connect at any roll angle.\n\n\
             Press {key:dock} again to undock.",
            "wiki/hud#docking-sight",
            PRACTICE_DOCK_ID,
            &["If DOCK is unavailable, reduce your speed and align the docking crosses."],
        ),
        drill(
            "flight_helm",
            LessonCategory::AdvancedFlight,
            70,
            "HELM",
            looping("flight_helm", "two docked ships that fly as one behind a single thruster"),
            "Dock with the ship and press **HELM** ({key:dock_helm}) to fly both ships \
             together. You can take the helm of a wreck immediately. You cannot take the helm \
             of an operating station.",
            "wiki/sections/docking#what-the-clamp-holds",
            PRACTICE_HELM_ID,
            &["Start braking earlier when you tow a ship because two docked ships have more mass."],
        ),
    ]
}
