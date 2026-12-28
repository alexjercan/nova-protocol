//! ADVANCED FLIGHT: roll, RCS, matched speed, taking over, and docking.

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
            "Hold {key:roll_left} or {key:roll_right} to spin your ship around its nose. You keep \
             flying the same way, just tilted. It helps you fit through narrow places.",
            "wiki/flight-autopilot#manual-flight",
            PRACTICE_ROLL_ID,
            &["Roll tilts your ship and does not change where you are going."],
        ),
        drill(
            "flight_rcs",
            LessonCategory::AdvancedFlight,
            20,
            "RCS",
            looping("flight_rcs", "a long tug that slides sideways through a narrow rack"),
            "RCS are small jets for small moves. Hold {key:rcs_modifier} and push the {look}: the \
             ship slides and the nose stays put. The mouse wheel moves you up and down.",
            "wiki/flight-autopilot#rcs-fine-docking-thrusters",
            PRACTICE_RCS_ID,
            &["RCS slides your ship sideways, up or down without turning it."],
        ),
        drill(
            "flight_match",
            LessonCategory::AdvancedFlight,
            30,
            "Match speed",
            looping("flight_match", "a ship that comes to rest beside a freighter in flight"),
            "Want to fly next to a moving ship? Lock it, hold {key:rcs_modifier} and press \
             {key:autopilot_stop}. You get the same speed, so it looks like you both stand still.",
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            PRACTICE_MATCH_ID,
            &["Lock a moving ship, hold RCS and press STOP to fly at its speed."],
        ),
        drill(
            "flight_cancel",
            LessonCategory::AdvancedFlight,
            40,
            "Taking over",
            looping("flight_cancel", "a ship on a GOTO that is taken over and turns away"),
            "STOP, GOTO and ORBIT fly the ship until they are done. Press CANCEL \
             {key:autopilot_off} to take over right away. Hold the thruster key and you take over \
             too.",
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            PRACTICE_CANCEL_ID,
            &["The computer flies, but you are the pilot. CANCEL takes over any time."],
        ),
        slide(
            "flight_ports",
            LessonCategory::AdvancedFlight,
            50,
            "Docking ports",
            still("flight_ports", "a ship in front of a free port, with a cross on each of the two docking ports"),
            "Ships connect at their docking ports, the round rings on the hull. Lock a ship and get \
             close: a cross shows up on each port. Bring the crosses face to face, slowly. Green \
             means you can dock.",
            "wiki/hud#docking-sight",
            &["Both ships need a docking port, or there is nothing to dock with."],
        ),
        drill(
            "flight_dock",
            LessonCategory::AdvancedFlight,
            60,
            "Docking",
            looping("flight_dock", "a ship that slides the last meters to another one and docks"),
            "Lock the ship, get close on RCS, and press DOCK {key:dock} when the crosses are green. \
             The two ships hold on to each other. Press it again to let go.",
            "wiki/hud#docking-sight",
            PRACTICE_DOCK_ID,
            &["Slow down before you dock. The last meters are for RCS."],
        ),
        drill(
            "flight_helm",
            LessonCategory::AdvancedFlight,
            70,
            "HELM",
            looping("flight_helm", "two docked ships that fly as one behind a single thruster"),
            "Two docked ships have two pilots, so nobody steers. Press HELM {key:dock_helm} to take \
             over both. Now you can tow the other ship home. You are heavier, so brake early.",
            "wiki/sections/docking#what-the-clamp-holds",
            PRACTICE_HELM_ID,
            &["Take the helm of a docked pair to tow the other ship."],
        ),
    ]
}
