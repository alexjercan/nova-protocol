//! The practice levels of SHIPBUILDING: what a design flies like. A heavy
//! ship, a long ship, and the test flight of a new one.

use super::*;
use crate::base_content::{
    scenarios::{
        staging::{level::void, stage::*},
        HINT_STOP,
    },
    sections::BASIC_THRUSTER_SECTION_ID,
    ships::*,
    BaseContentAssets,
};

/// A heavy ship with one thruster, parked twice.
pub(crate) const PRACTICE_HEAVY_ID: &str = "base/practice_heavy";
/// A slalom with a ship that is 400 meters long.
pub(crate) const PRACTICE_LONG_ID: &str = "base/practice_long";
/// Push it, stop it, turn it.
pub(crate) const PRACTICE_TEST_FLIGHT_ID: &str = "base/practice_test_flight";

pub(super) fn levels(assets: &BaseContentAssets) -> Vec<Practice> {
    vec![heavy(), long(assets), test_flight(assets)]
}

/// Thrust, and STOP to brake with.
const HAND_FLOWN: ShipCapabilities = ShipCapabilities {
    stop_enabled: true,
    ..NO_VERBS
};

/// One section of a design built for a level.
fn cell(id: impl Into<String>, at: IVec3, prototype: &str) -> SpaceshipSectionConfig {
    SpaceshipSectionConfig {
        id: id.into(),
        position: at.as_vec3(),
        rotation: Quat::IDENTITY,
        source: SectionSource::prototype(prototype),
    }
}

/// "Heavy ships": sixty blocks and one drive.
fn heavy() -> Practice {
    const HOME: Meters3 = at(420.0, 40.0, 100.0);
    const YARD: Meters3 = at(-300.0, 0.0, -2_600.0);
    const PIER: Meters3 = at(1_500.0, 150.0, -1_500.0);
    let mut cells = Vec::new();
    for x in -1..=1 {
        for y in -1..=1 {
            for z in -3..=3 {
                let place = IVec3::new(x, y, z);
                cells.push(if place == IVec3::ZERO {
                    cell("bridge", place, BASIC_CONTROLLER_SECTION_ID)
                } else {
                    cell(
                        format!("cell_{x}_{y}_{z}"),
                        place,
                        REINFORCED_HULL_SECTION_ID,
                    )
                });
            }
        }
    }
    cells.push(cell(
        "drive",
        IVec3::new(0, 0, 4),
        BASIC_THRUSTER_SECTION_ID,
    ));

    let mut stage = vec![
        Pilot::new(SALVAGE_HAULER_SHIP_ID, HAND_FLOWN)
            .built(ships::inline_design(cells))
            .spawn(),
        training_station(STATION, "Training Station", HOME),
        Hull::new(
            "yard",
            "Old Bess",
            SALVAGE_HAULER_SHIP_ID,
            YARD + at(0.0, 380.0, 0.0),
        )
        .turned(Quat::from_rotation_y(0.6))
        .spawn(),
        Hull::new(
            "pier",
            "Mule",
            MINING_TUG_SHIP_ID,
            PIER + at(0.0, 330.0, 0.0),
        )
        .turned(Quat::from_rotation_y(-1.2))
        .spawn(),
        world(
            "heavy_world",
            "Anvil",
            PlanetType::DustWorld,
            41,
            1_900.0,
            100.0,
            at(-4_600.0, -1_400.0, -6_200.0),
        ),
    ];
    stage.extend(light("practice_heavy", at(0.0, 0.0, -1_500.0), 40.0, DUSK));

    let slow_at = |task: &str, id: &'static str, label: &'static str, place: Meters3| {
        let gate = format!("{id}_box");
        Step::new(task)
            .hint(HINT_STOP)
            .at(id, label)
            .open([set_number(VAR_IN_YARD, 0.0), area(&gate, place, 360.0)])
            .close([despawn_object(gate)])
            .on(
                EventConfig::OnStopComplete,
                [entity(ID_TRAINER), number_equals(VAR_IN_YARD, 1.0)],
            )
    };
    let asides = ["yard_box", "pier_box"]
        .into_iter()
        .flat_map(|gate| {
            [(EventConfig::OnEnter, 1.0), (EventConfig::OnExit, 0.0)].map(|(event, inside)| {
                always(
                    event,
                    vec![entity_pair(gate, ID_TRAINER)],
                    vec![set_number(VAR_IN_YARD, inside)],
                )
            })
        })
        .collect();

    Practice {
        id: PRACTICE_HEAVY_ID,
        name: "Heavy ships",
        description: "Deliver a heavy ship with one thruster.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Heavy ships lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_STOP],
        watches: vec![watch("speed", EntityProperty::Speed)],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 190.0,
                height: 70.0,
                from: -30.0,
                sweep: 120.0,
            },
            says: vec![
                "This is the Brick, Cadet. It has 62 hull blocks and one thruster. \
                 Somebody thought that was a good idea.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Get up to 40 m/s.")
                .say("Hold {key:main_drive} until you reach 40 meters per second.")
                .hint(HINT_DRIVE)
                .once_true("speed > 40")
                .then("Every block weighs something, and one thruster has to push all of it."),
            slow_at("STOP next to the Old Bess.", "yard", "OLD BESS", YARD).say(
                "Park next to the Old Bess. This ship takes a long time to slow down, so press \
                 {key:autopilot_stop} early.",
            ),
            slow_at("STOP next to the Mule.", "pier", "MULE", PIER)
                .say("The delivery point has changed. Park next to the Mule."),
        ],
        asides,
        fails: vec![],
        endings: Ending::plain(Some(
            "When you add hull blocks, add thrusters to keep the ship from taking longer to \
             speed up and slow down.",
        )),
    }
}

/// Whether the ship is in the parking place of the live step.
const VAR_IN_YARD: &str = "in_yard";

/// "Long ships": a spine of forty blocks, and gates to bend it through.
fn long(assets: &BaseContentAssets) -> Practice {
    const GATES: [Mark; 3] = [
        Mark {
            id: "gate_1",
            label: "GATE 1",
            position: at(700.0, 0.0, -1_700.0),
            area: Meters(190.0),
        },
        Mark {
            id: "gate_2",
            label: "GATE 2",
            position: at(-700.0, 200.0, -2_700.0),
            area: Meters(190.0),
        },
        Mark {
            id: "gate_3",
            label: "GATE 3",
            position: at(600.0, -200.0, -3_800.0),
            area: Meters(190.0),
        },
    ];
    let mut cells: Vec<_> = (-20..=19)
        .map(|z| {
            let place = IVec3::new(0, 0, z);
            if z == 0 {
                cell("bridge", place, BASIC_CONTROLLER_SECTION_ID)
            } else {
                cell(format!("spine_{z}"), place, LIGHT_HULL_SECTION_ID)
            }
        })
        .collect();
    for (id, x) in [("drive_port", -1), ("drive_starboard", 1)] {
        cells.push(cell(
            format!("{id}_arm"),
            IVec3::new(x, 0, 19),
            LIGHT_HULL_SECTION_ID,
        ));
        cells.push(cell(id, IVec3::new(x, 0, 20), BASIC_THRUSTER_SECTION_ID));
    }

    let mut stage = vec![
        Pilot::new(LIGHT_FREIGHTER_SHIP_ID, HAND_FLOWN)
            .built(ships::inline_design(cells))
            .spawn(),
        world(
            "long_world",
            "Ribbon",
            PlanetType::Temperate,
            52,
            1_500.0,
            100.0,
            at(3_900.0, 700.0, -6_400.0),
        ),
        field(
            &assets.asteroid_texture,
            "long_rock_",
            RockType::Stone,
            28,
            (16.0, 50.0),
            at(-2_600.0, -1_700.0, -5_200.0),
            at(2_600.0, -800.0, -900.0),
        ),
    ];
    stage.extend(light("practice_long", at(0.0, 0.0, -2_000.0), -100.0, NOON));

    Practice {
        id: PRACTICE_LONG_ID,
        name: "Long ships",
        description: "Fly a 400-meter ship to three gates.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Long ships lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_STOP],
        watches: vec![watch("spin", EntityProperty::Spin)],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 380.0,
                height: 120.0,
                from: 60.0,
                sweep: 100.0,
            },
            says: vec![
                "This is the Noodle, Cadet. It is 400 meters long. You will fly it to \
                 three gates.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Turn the ship.")
                .say("Use the {look} to turn the ship and watch how slowly it turns.")
                .hint(HINT_LOOK)
                .held(1.0, "spin > 4")
                .then(
                    "The ends of a long ship move farther in a turn. The flight computer limits \
                     turn acceleration to reduce strain on the hull.",
                ),
            Step::new("Fly to Gate 1.")
                .say("Start turning early so you have time to line up with the gate.")
                .hint(HINT_DRIVE)
                .reach(&GATES[0]),
            Step::new("Fly to Gate 2.")
                .say("Keep your speed low. Use {key:autopilot_stop} if you need to stop.")
                .hint(HINT_STOP)
                .reach(&GATES[1]),
            Step::new("Fly to Gate 3.").reach(&GATES[2]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "A shorter ship can turn faster. Keep that in mind when you build your own ship.",
        )),
    }
}

/// "Test flight": a small new ship, and the three things to try with one.
fn test_flight(assets: &BaseContentAssets) -> Practice {
    let ship = ships::inline_design(vec![
        cell("bridge", IVec3::ZERO, BASIC_CONTROLLER_SECTION_ID),
        cell("nose", IVec3::new(0, 0, -1), LIGHT_HULL_SECTION_ID),
        cell("tail", IVec3::new(0, 0, 1), LIGHT_HULL_SECTION_ID),
        cell("wing_port", IVec3::new(-1, 0, 1), LIGHT_HULL_SECTION_ID),
        cell("wing_starboard", IVec3::new(1, 0, 1), LIGHT_HULL_SECTION_ID),
        cell(
            "drive_port",
            IVec3::new(-1, 0, 2),
            BASIC_THRUSTER_SECTION_ID,
        ),
        cell(
            "drive_starboard",
            IVec3::new(1, 0, 2),
            BASIC_THRUSTER_SECTION_ID,
        ),
    ]);
    let mut stage = vec![
        Pilot::new(PATROL_PICKET_SHIP_ID, HAND_FLOWN)
            .built(ship)
            .spawn(),
        training_station(STATION, "Shipyard", at(-260.0, -60.0, 120.0)),
        world(
            "test_world",
            "Cinder",
            PlanetType::Volcanic,
            23,
            1_600.0,
            100.0,
            at(-3_800.0, 1_300.0, -7_400.0),
        ),
        field(
            &assets.asteroid_texture,
            "test_rock_",
            RockType::Metal,
            24,
            (14.0, 44.0),
            at(-1_800.0, -1_300.0, -6_000.0),
            at(1_800.0, -500.0, -1_200.0),
        ),
    ];
    stage.extend(light(
        "practice_test_flight",
        at(0.0, 0.0, -1_200.0),
        150.0,
        COLD,
    ));

    Practice {
        id: PRACTICE_TEST_FLIGHT_ID,
        name: "Test flight",
        description: "Test how a new ship speeds up, stops and turns.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Test flight lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_STOP],
        watches: vec![
            watch("speed", EntityProperty::Speed),
            watch("spin", EntityProperty::Spin),
        ],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 430.0,
                height: 120.0,
                from: 38.0,
                sweep: 15.0,
            },
            says: vec![
                "This ship just left the shipyard, Cadet. Test how it speeds up, stops and turns.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Get up to 120 m/s.")
                .say("Hold {key:main_drive} until you reach 120 meters per second.")
                .hint(HINT_DRIVE)
                .once_true("speed > 120"),
            Step::new("STOP the ship.")
                .say("Press {key:autopilot_stop} and watch how far the ship travels before it stops.")
                .hint(HINT_STOP)
                .on(EventConfig::OnStopComplete, [entity(ID_TRAINER)])
                .then("Remember that distance. That's how early you brake with this ship."),
            Step::new("Turn as hard as you can.")
                .say("Use the {look} to turn the ship as fast as it can turn.")
                .hint(HINT_LOOK)
                .held(0.5, "spin > 25"),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Test how each ship you build speeds up, stops and turns before you take it into combat.",
        )),
    }
}
