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
            "Your ship turns to where you look. Hold Free Look {key:free_look} to look around and \
             leave the ship alone. Hold combat mode {key:combat_stance} for a close and clear view \
             that aims your weapons.",
            "wiki/keybinds#targeting-and-camera",
            PRACTICE_CAMERA_ID,
            &["Hold Free Look to look around without turning the ship."],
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
            "See the glow on the sphere around your ship? That's the way you move. Your nose can \
             point somewhere else, the glow does not care. The number next to it is how fast you \
             go. No glow means you stand still.",
            "wiki/hud#flight-readouts",
            &["The glow around your ship shows the way you move, not the way you point."],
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
            "Hold the thruster key {key:main_drive} to push the ship forward. Let go, and you keep \
             your speed. To slow down, turn around and push the other way.",
            "wiki/flight-autopilot#manual-flight",
            PRACTICE_THRUSTERS_ID,
            &["Let go of the thruster and you keep your speed. Nothing slows you down out here."],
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
            "Press STOP {key:autopilot_stop} and the ship brakes for you, all the way down to \
             zero. The faster you go, the more room it needs.",
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            PRACTICE_STOP_ID,
            &["The faster you go, the more room STOP needs."],
        ),
        drill(
            "flight_goto",
            LessonCategory::BasicFlight,
            50,
            "GOTO",
            looping("flight_goto", "a ship that turns to a locked place and flies there"),
            "Hold {key:radar_hold} on something to lock it, then press GOTO \
             {key:autopilot_goto}. The ship flies there and brakes by itself. It's good for long \
             flights, so sit back.",
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            PRACTICE_GOTO_ID,
            &["Long way to go? Lock it and press GOTO."],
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
            "Planets and moons pull on your ship when you get close. The yellow glow shows which \
             way. The closer you are, the harder it pulls. Fly far enough away and it stops.",
            "wiki/gravity-wells#sphere-of-influence",
            &["A yellow glow around your ship means that something pulls on you."],
        ),
        drill(
            "flight_orbit",
            LessonCategory::BasicFlight,
            70,
            "ORBIT",
            looping("flight_orbit", "a ship that flies a circle around a moon"),
            "Close enough to a planet or a moon to feel its pull? Press ORBIT \
             {key:autopilot_orbit} and the ship flies circles around it, for as long as you like.",
            "wiki/flight-autopilot#the-autopilot-flies-the-hull",
            PRACTICE_ORBIT_ID,
            &["ORBIT only works where a planet or a moon pulls on you."],
        ),
    ]
}
