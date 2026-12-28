//! The practice levels of BASIC FLIGHT: look around, thrust, STOP, GOTO and
//! ORBIT.

use super::*;
use crate::base_content::{
    scenarios::{
        staging::{level::void, stage::*},
        tutorial::range::ID_TRAINER,
        HINT_GOTO, HINT_ORBIT, HINT_RADAR, HINT_STOP,
    },
    ships::*,
    BaseContentAssets,
};

/// Turn the ship, Free Look, and combat mode.
pub(crate) const PRACTICE_CAMERA_ID: &str = "base/practice_camera";
/// Thrust, slow down by hand, and a course of three beacons.
pub(crate) const PRACTICE_THRUSTERS_ID: &str = "base/practice_thrusters";
/// STOP on the move, then in three parking bays.
pub(crate) const PRACTICE_STOP_ID: &str = "base/practice_stop";
/// Two long GOTO legs and the way home.
pub(crate) const PRACTICE_GOTO_ID: &str = "base/practice_goto";
/// One lap around a moon.
pub(crate) const PRACTICE_ORBIT_ID: &str = "base/practice_orbit";

const BEACON_INK: Color = Color::srgb(0.3, 0.9, 1.0);

pub(super) fn levels(assets: &BaseContentAssets) -> Vec<Practice> {
    vec![
        camera(),
        thrusters(assets),
        stop(assets),
        goto(assets),
        orbit(),
    ]
}

/// "Camera": a ship at rest in the traffic around the station. There is
/// something to look at on every side, and nowhere to go.
fn camera() -> Practice {
    let mut stage = vec![
        Pilot::new(LIGHT_FREIGHTER_SHIP_ID, NO_VERBS).spawn(),
        training_station(STATION, "Training Station", at(380.0, 40.0, -620.0)),
        world(
            "camera_world",
            "Harbor",
            PlanetType::Temperate,
            27,
            1_600.0,
            100.0,
            at(-3_400.0, -700.0, -4_600.0),
        ),
        Hull::new("tug", "Mule", MINING_TUG_SHIP_ID, at(-420.0, 60.0, -300.0))
            .turned(Quat::from_rotation_y(-0.9))
            .under_way(6.0)
            .spawn(),
        Hull::new(
            "hauler",
            "Old Bess",
            SALVAGE_HAULER_SHIP_ID,
            at(-150.0, -90.0, 520.0),
        )
        .turned(Quat::from_rotation_y(1.7))
        .spawn(),
        Hull::new(
            "patrol",
            "Watchful",
            PATROL_PICKET_SHIP_ID,
            at(520.0, 180.0, 260.0),
        )
        .turned(Quat::from_rotation_y(0.4))
        .under_way(9.0)
        .spawn(),
    ];
    stage.extend(light("practice_camera", at(0.0, 0.0, -400.0), 25.0, NOON));

    Practice {
        id: PRACTICE_CAMERA_ID,
        name: "Camera",
        description: "Turn the ship, look around with Free Look, and use combat mode.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Camera lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_FREE_LOOK, HINT_AIM],
        watches: vec![watch("spin", EntityProperty::Spin)],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 170.0,
                height: 60.0,
                from: 200.0,
                sweep: 140.0,
            },
            says: vec![
                "Welcome Cadet, in this drill you will learn how to control the camera movement in \
                 your spaceship",
            ],
        },
        steps: vec![
            Step::new("Turn your ship.")
                .say(
                    "Let's start with some basics, move the {look} to apply some rotation on the \
                     ship.",
                )
                .hint(HINT_LOOK)
                .held(0.5, "spin > 5")
                .then(
                    "The ship will rotate to match the camera forward direction, you just have to \
                     look where you want it to point towards.",
                ),
            Step::new("Hold Free Look and look around.")
                .say("Now try holding Free Look {key:free_look} while you do it.")
                .hint(HINT_FREE_LOOK)
                .held(2.0, "scenario.view == \"free_look\"")
                .then(
                    "Now the ship no longer moves, use this when you need to scan the area.",
                ),
            Step::new("Hold combat mode and look around.")
                .say(
                    "And last, combat mode {key:combat_stance}, this gives you a clear and focused \
                     look and works the same as free mode, but it also aims your weapons, if you'd \
                     have any!",
                )
                .hint(HINT_AIM)
                .held(2.0, "scenario.view == \"combat\""),
        ],
        fails: vec![],
        asides: vec![],
        endings: Ending::plain(None),
    }
}

/// "Thrusters": from point A to point B by hand, between loose rocks, and the
/// report on the paint at the end.
fn thrusters(assets: &BaseContentAssets) -> Practice {
    const HOME: Meters3 = at(0.0, -40.0, 420.0);
    const BEACONS: [(&str, &str, Meters3); 3] = [
        ("beacon_1", "BEACON 1", at(760.0, 120.0, -1_000.0)),
        ("beacon_2", "BEACON 2", at(-420.0, 330.0, -1_900.0)),
        ("beacon_3", "BEACON 3", at(-1_350.0, -120.0, -700.0)),
    ];
    let fly_to = |nth: usize| {
        let (id, label, place) = BEACONS[nth];
        Step::new(format!("Fly to Beacon {}.", nth + 1))
            .hint(HINT_DRIVE)
            .arrive(id, label, place, 110.0)
    };

    let mut stage = vec![
        Pilot::new(LIGHT_FREIGHTER_SHIP_ID, NO_VERBS).spawn(),
        training_station(STATION, "Training Station", HOME),
        rock(
            &assets.asteroid_texture,
            "course_middle",
            RockType::Stone,
            170.0,
            7,
            at(-260.0, 40.0, -950.0),
        ),
        field(
            &assets.asteroid_texture,
            "course_rock_",
            RockType::Stone,
            26,
            (10.0, 26.0),
            at(-1_500.0, -260.0, -1_750.0),
            at(900.0, 420.0, -620.0),
        ),
        world(
            "course_world",
            "Ember",
            PlanetType::DustWorld,
            31,
            1_500.0,
            100.0,
            at(3_600.0, 300.0, -5_200.0),
        ),
    ];
    stage.extend(BEACONS.map(|(id, label, place)| buoy(id, label, BEACON_INK, place)));
    stage.extend(light(
        "practice_thrusters",
        at(-200.0, 0.0, -900.0),
        140.0,
        DUSK,
    ));

    Practice {
        id: PRACTICE_THRUSTERS_ID,
        name: "Thrusters",
        description: "Fly a course of three beacons with the thruster and nothing else.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Thrusters lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE],
        watches: vec![
            watch("speed", EntityProperty::Speed),
            watch("hull", EntityProperty::Hull),
        ],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "course_middle",
                radius: 2_100.0,
                height: 900.0,
                from: 20.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome Cadet, in this drill you will learn how to move the ship from point A to \
                 point B",
            ],
        },
        steps: vec![
            Step::new("Hold the thruster key.")
                .say("Let's start with some simple stuff, hold the thruster key to gain some velocity")
                .hint(HINT_DRIVE)
                .once_true("speed > 35"),
            Step::new("Slow down to under 5 m/s.")
                .say(
                    "Now let go. As you can see, in this game the ship will not slow down on it's \
                     own, you need to manually do that, let's see you handle it.",
                )
                .hint(HINT_DRIVE)
                .once_true("speed < 5"),
            fly_to(0).say(
                "Perfect! Now let's see if you can point the ship to the right location. Get us to \
                 Beacon 1",
            ),
            fly_to(1).say("Good job! Now let's finish the course and get back to the Station"),
            fly_to(2),
            Step::new("Fly back to the Station.")
                .hint(HINT_DRIVE)
                .arrive(STATION, "STATION", HOME, 260.0),
        ],
        fails: vec![],
        asides: vec![],
        endings: vec![
            Ending {
                when: vec![when("hull > 99.9")],
                line: Some("Very nice flying Cadet, no scratches on the ship is a first!"),
            },
            Ending {
                when: vec![when("hull > 70")],
                line: Some(
                    "Decent flying Cadet, we lost some lost some paint, but it's still a pass.",
                ),
            },
            Ending {
                when: vec![],
                line: Some("Close call Cadet, you'll make a great copilot one day!"),
            },
        ],
    }
}

/// "STOP": a run through the ice, and three parking bays that get smaller. A
/// ship that only flies through a bay has not parked.
fn stop(assets: &BaseContentAssets) -> Practice {
    const BAYS: [(&str, &str, Meters3, f32); 3] = [
        ("bay_1", "BAY 1", at(300.0, 60.0, -2_300.0), 320.0),
        ("bay_2", "BAY 2", at(-900.0, -200.0, -2_900.0), 240.0),
        ("bay_3", "BAY 3", at(-1_500.0, 260.0, -1_600.0), 170.0),
    ];
    let gate = |id: &str| format!("{id}_box");
    let park = |nth: usize| {
        let (id, label, place, radius) = BAYS[nth];
        Step::new(format!("STOP inside Bay {}.", nth + 1))
            .hint(HINT_STOP)
            .at(id, label)
            .open([set_number(VAR_PARKED, 0.0), area(&gate(id), place, radius)])
            .close([despawn_object(gate(id))])
            .on(EventConfig::OnStopComplete, parked())
    };
    let asides = BAYS
        .iter()
        .flat_map(|(id, ..)| parking(&gate(id)))
        .collect();

    let mut stage = vec![
        Pilot::new(
            INTERCEPTOR_SHIP_ID,
            ShipCapabilities {
                stop_enabled: true,
                ..NO_VERBS
            },
        )
        .spawn(),
        world(
            "stop_world",
            "Frost",
            PlanetType::IceWorld,
            11,
            1_400.0,
            100.0,
            at(2_800.0, -900.0, -6_000.0),
        ),
        field(
            &assets.asteroid_texture,
            "stop_ice_",
            RockType::Ice,
            40,
            (12.0, 40.0),
            at(-2_400.0, -1_500.0, -4_200.0),
            at(1_400.0, -520.0, -900.0),
        ),
    ];
    stage.extend(BAYS.map(|(id, label, place, _)| buoy(id, label, BEACON_INK, place)));
    stage.extend(light(
        "practice_stop",
        at(-400.0, 0.0, -2_000.0),
        -70.0,
        COLD,
    ));

    Practice {
        id: PRACTICE_STOP_ID,
        name: "STOP",
        description: "Let the flight computer brake for you, then park in three bays.",
        lost: "Your ship was destroyed. Starting again.",
        won: "STOP lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_STOP],
        watches: vec![watch("speed", EntityProperty::Speed)],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "bay_2",
                radius: 2_600.0,
                height: 700.0,
                from: -20.0,
                sweep: 80.0,
            },
            says: vec![
                "Welcome Cadet, braking by hand gets old fast. In this drill the ship does it for \
                 you.",
            ],
        },
        steps: vec![
            Step::new("Get up to 60 m/s.")
                .say("First we need something to stop. Give me 60 meters per second.")
                .hint(HINT_DRIVE)
                .once_true("speed > 60"),
            Step::new("Press STOP.")
                .say("Now press {key:autopilot_stop} once and take your hands off.")
                .hint(HINT_STOP)
                .on(EventConfig::OnStopComplete, [entity(ID_TRAINER)])
                .then("See? It turns the ship around, burns, and we stand still."),
            park(0).say(
                "Your turn to pick the spot. Fly to Bay 1 and STOP inside it. Flying through does \
                 not count.",
            ),
            park(1).say(
                "Nice parking! Bay 2 is a bit smaller. The faster you go, the earlier you have to \
                 press it.",
            ),
            park(2).say("One more. Bay 3 is a tight one, so take it slow."),
        ],
        fails: vec![],
        asides,
        endings: Ending::plain(Some("Parked like you own the place. Good work, Cadet.")),
    }
}

/// "GOTO": beacons too far away to fly to by hand.
fn goto(assets: &BaseContentAssets) -> Practice {
    const HOME: Meters3 = at(0.0, -40.0, 460.0);
    const NEAR: Meters3 = at(900.0, 300.0, -5_500.0);
    const FAR: Meters3 = at(-6_800.0, 700.0, -9_000.0);

    let mut stage = vec![
        Pilot::new(
            SALVAGE_HAULER_SHIP_ID,
            ShipCapabilities {
                lock_enabled: true,
                goto_enabled: true,
                ..NO_VERBS
            },
        )
        .spawn(),
        training_station(STATION, "Training Station", HOME),
        buoy("beacon_1", "BEACON 1", BEACON_INK, NEAR),
        buoy("beacon_2", "BEACON 2", BEACON_INK, FAR),
        world(
            "goto_world",
            "Veil",
            PlanetType::Greenhouse,
            17,
            1_700.0,
            100.0,
            at(-1_800.0, -3_400.0, -8_200.0),
        ),
        field(
            &assets.asteroid_texture,
            "goto_rock_",
            RockType::Metal,
            30,
            (18.0, 55.0),
            at(-7_600.0, -1_900.0, -9_800.0),
            at(1_600.0, -900.0, -4_000.0),
        ),
    ];
    stage.extend(light("practice_goto", at(0.0, 0.0, -5_000.0), -120.0, NOON));

    Practice {
        id: PRACTICE_GOTO_ID,
        name: "GOTO",
        description: "Lock a place that is far away and let the ship fly there.",
        lost: "Your ship was destroyed. Starting again.",
        won: "GOTO lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_RADAR, HINT_GOTO],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: STATION,
                radius: 420.0,
                height: 130.0,
                from: 150.0,
                sweep: -110.0,
            },
            says: vec![
                "Welcome Cadet, today's beacons are kilometers away. In this drill you will learn \
                 how to let the ship do the long flights.",
            ],
        },
        steps: vec![
            Step::new("Lock Beacon 1.")
                .say("Point at Beacon 1 and hold {key:radar_hold} until the lock is on it.")
                .hint(HINT_RADAR)
                .at("beacon_1", "BEACON 1")
                .on(
                    EventConfig::OnTravelLockStart,
                    [entity_pair("beacon_1", ID_TRAINER)],
                ),
            Step::new("Press GOTO.")
                .say("Now press {key:autopilot_goto} and keep your hands off, the ship knows the way.")
                .hint(HINT_GOTO)
                .at("beacon_1", "BEACON 1")
                .on(
                    EventConfig::OnGotoComplete,
                    [entity_pair("beacon_1", ID_TRAINER)],
                )
                .then(
                    "Half the way it speeds up, half the way it brakes, and it stops a bit short. \
                     That is great for long flights, and a waste of time for short ones.",
                ),
            Step::new("GOTO Beacon 2.")
                .say("Beacon 2 is even further out. Same thing: {key:radar_hold} on it, then {key:autopilot_goto}")
                .hint(HINT_RADAR)
                .hint(HINT_GOTO)
                .at("beacon_2", "BEACON 2")
                .on(
                    EventConfig::OnGotoComplete,
                    [entity_pair("beacon_2", ID_TRAINER)],
                ),
            Step::new("GOTO the Station.")
                .say("Look how far we came! Now take us home to the Station.")
                .hint(HINT_RADAR)
                .hint(HINT_GOTO)
                .at(STATION, "STATION")
                .on(
                    EventConfig::OnGotoComplete,
                    [entity_pair(STATION, ID_TRAINER)],
                ),
        ],
        fails: vec![],
        asides: vec![],
        endings: Ending::plain(Some(
            "Home again, and you barely touched the controls. Easy money, Cadet.",
        )),
    }
}

/// "ORBIT": a small moon with a well of its own.
fn orbit() -> Practice {
    const MOON: &str = "moon";
    const PLACE: Meters3 = at(0.0, -100.0, -2_300.0);
    /// Beside the moon and inside its pull, so that the ship flies past the
    /// moon. ORBIT needs a few seconds to turn the ship, and a ship that points
    /// at the moon hits it in that time.
    const GATE: Mark = Mark {
        id: "moon_gate",
        label: "BEACON",
        position: at(950.0, -100.0, -1_700.0),
        area: Meters(200.0),
    };

    let mut stage = vec![
        Pilot::new(
            PATROL_PICKET_SHIP_ID,
            ShipCapabilities {
                orbit_enabled: true,
                ..NO_VERBS
            },
        )
        .spawn(),
        world(
            MOON,
            "Cinder",
            PlanetType::Volcanic,
            9,
            260.0,
            5_600.0,
            PLACE,
        ),
    ];
    stage.extend(light("practice_orbit", PLACE, 170.0, DUSK));

    Practice {
        id: PRACTICE_ORBIT_ID,
        name: "ORBIT",
        description: "Fly into the pull of a moon and let the ship circle it.",
        lost: "Your ship hit the moon. Starting again.",
        won: "ORBIT lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_FREE_LOOK, HINT_DRIVE, HINT_ORBIT],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: MOON,
                radius: 1_300.0,
                height: 350.0,
                from: -40.0,
                sweep: 120.0,
            },
            says: vec![
                "Welcome Cadet, meet Cinder. In this drill you will learn how to go around a moon \
                 and not into it.",
            ],
        },
        steps: vec![
            Step::new("Fly to the beacon next to the moon.")
                .say("Never point at the moon itself! Fly to the beacon next to it.")
                .hint(HINT_DRIVE)
                .reach(&GATE),
            Step::new("Press ORBIT.")
                .say("Feel that? The moon pulls on us now. Press {key:autopilot_orbit}")
                .hint(HINT_ORBIT)
                .on(EventConfig::OnOrbitStable, [entity_pair(MOON, ID_TRAINER)])
                .then("And we're in orbit. The ship stays on this circle by itself."),
            Step::new("Go around the moon once.")
                .say("Lean back and enjoy one lap. You can look around while it flies.")
                .hint(HINT_FREE_LOOK)
                .on(EventConfig::OnOrbitLap, [entity_pair(MOON, ID_TRAINER)]),
        ],
        fails: vec![],
        asides: vec![],
        endings: Ending::plain(Some(
            "One lap, and we didn't hit anything. That's how you wait around a planet.",
        )),
    }
}
