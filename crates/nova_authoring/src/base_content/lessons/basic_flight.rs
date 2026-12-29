//! BASIC FLIGHT: look, thrust, and the three orders of the flight computer.

use nova_training::prelude::{Lesson, LessonCategory};

use super::{drill, looping, slide};
use crate::base_content::scenarios::practice::{
    PRACTICE_CAMERA_ID, PRACTICE_GOTO_ID, PRACTICE_ORBIT_ID, PRACTICE_STOP_ID,
    PRACTICE_THRUSTERS_ID,
};

pub(super) fn lessons() -> Vec<Lesson> {
    vec![
        drill(
            "flight_camera",
            LessonCategory::BasicFlight,
            10,
            "Camera",
            looping("flight_camera", "the view turning around a ship that holds still"),
            "Move the mouse to turn the camera. Your ship turns to face the same direction. \
             Hold **Free Look** ({key:free_look}) to move the camera without turning the ship.",
            "wiki/keybinds#targeting-and-camera",
            PRACTICE_CAMERA_ID,
            &["Hold Free Look when you want to check behind your ship."],
        ),
        slide(
            "flight_velocity",
            LessonCategory::BasicFlight,
            20,
            "Velocity HUD",
            looping(
                "flight_velocity",
                "the glow of the sphere around a ship swinging from one side to the other while \
                 the nose holds still, with the speed beside it",
            ),
            "The blue velocity indicator shows your direction of travel. Your ship can face a \
             different direction while it moves.",
            "wiki/hud#flight-readouts",
            &["Check the blue velocity indicator to see which direction your ship is actually moving."],
        ),
        drill(
            "flight_thrusters",
            LessonCategory::BasicFlight,
            30,
            "Thrusters",
            looping(
                "flight_thrusters",
                "the thruster going dark while the ship keeps its speed",
            ),
            "Hold **Thruster** ({key:main_drive}) to accelerate forward. Outside gravity, your \
             ship keeps moving at the same speed after you release the key. To brake manually, \
             turn the ship to face opposite your direction of travel and fire the thruster.",
            "wiki/flight-autopilot#manual-flight",
            PRACTICE_THRUSTERS_ID,
            &["Outside gravity, your ship keeps moving at the same speed after you release the key."],
        ),
        drill(
            "flight_stop",
            LessonCategory::BasicFlight,
            40,
            "STOP",
            looping(
                "flight_stop",
                "a ship that turned around by itself and brakes with its thruster",
            ),
            "Press **STOP** ({key:autopilot_stop}) to brake automatically. The autopilot turns \
             the ship and fires the thruster until your speed reaches zero.",
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            PRACTICE_STOP_ID,
            &["A faster ship needs more distance to stop, so press STOP early."],
        ),
        drill(
            "flight_goto",
            LessonCategory::BasicFlight,
            50,
            "GOTO",
            looping("flight_goto", "a ship that turns to a locked place and flies there"),
            "1. Center the target on the screen and hold **RADAR** ({key:radar_hold}) until you \
             get a target lock.\n\
             2. Press **GOTO** ({key:autopilot_goto}).\n\n\
             **GOTO** flies your ship toward the locked target and brakes automatically at a \
             safe distance.",
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            PRACTICE_GOTO_ID,
            &["GOTO flies your ship toward the locked target and brakes automatically at a safe distance."],
        ),
        slide(
            "flight_gravity",
            LessonCategory::BasicFlight,
            60,
            "Gravity wells",
            looping(
                "flight_gravity",
                "a ship with its thruster off that falls to a planet, with a yellow glow on the \
                 side of the pull",
            ),
            "Planets and moons have **gravity** that pulls your ship toward them. The yellow \
             indicator shows the direction of gravity. Gravity is stronger when you are close \
             and weaker the further away you go.",
            "wiki/gravity-wells#sphere-of-influence",
            &["The yellow indicator shows the direction of gravity."],
        ),
        drill(
            "flight_orbit",
            LessonCategory::BasicFlight,
            70,
            "ORBIT",
            looping("flight_orbit", "a ship that flies a circle around a moon"),
            "When you are close to a planet, press **ORBIT** ({key:autopilot_orbit}) to hold an \
             orbit. Your ship stays in orbit until you cancel it.",
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            PRACTICE_ORBIT_ID,
            &["Press ORBIT when the yellow gravity indicator appears if you want to stay safely around a planet."],
        ),
    ]
}
