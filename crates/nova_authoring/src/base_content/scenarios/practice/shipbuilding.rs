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

/// A brick with one small thruster, parked twice.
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
        description: "Deliver a very heavy ship that has one very small thruster.",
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
                "Welcome Cadet, this is the Brick. Sixty blocks of hull and one little thruster. \
                 Somebody thought that was a good idea.",
            ],
        },
        steps: vec![
            Step::new("Get up to 40 m/s.")
                .say("Hold {key:main_drive} and get us to 40 meters per second. Bring a book.")
                .hint(HINT_DRIVE)
                .once_true("speed > 40")
                .then("Every block weighs something, and one thruster has to push all of it."),
            slow_at("STOP next to the Old Bess.", "yard", "OLD BESS", YARD).say(
                "Now park next to the Old Bess. It brakes as badly as it speeds up, so press \
                 {key:autopilot_stop} early.",
            ),
            slow_at("STOP next to the Mule.", "pier", "MULE", PIER)
                .say("Not bad! They want it next to the Mule after all. Sorry, Cadet."),
        ],
        asides,
        fails: vec![],
        endings: Ending::plain(Some(
            "Delivered! When you build your own, more blocks means more thrusters. Please.",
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
        description: "Fly a ship of 400 meters through three gates.",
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
                "Welcome Cadet, meet the Noodle. 400 meters long, and you get to fly it around \
                 corners.",
            ],
        },
        steps: vec![
            Step::new("Turn the ship.")
                .say("Before we go anywhere, move the {look} and watch how long she takes to turn.")
                .hint(HINT_LOOK)
                .held(1.0, "spin > 4")
                .then(
                    "The ends of a long ship have a long way to go. Turn too fast and it would \
                     snap, so the ship doesn't let you.",
                ),
            Step::new("Fly through Gate 1.")
                .say("Three gates, left and right. Start turning before you think you have to.")
                .hint(HINT_DRIVE)
                .pass(&GATES[0]),
            Step::new("Fly through Gate 2.")
                .say("Keep it slow. {key:autopilot_stop} is not cheating.")
                .hint(HINT_STOP)
                .pass(&GATES[1]),
            Step::new("Fly through Gate 3.").pass(&GATES[2]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "You got a noodle through three gates! Build short if you want to turn fast.",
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
        description: "Take a new ship out and see how it runs, stops and turns.",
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
                radius: 110.0,
                height: 35.0,
                from: 160.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome Cadet, this one left the shipyard an hour ago and the paint is still \
                 wet. You get to find out if it flies.",
            ],
        },
        steps: vec![
            Step::new("Get up to 120 m/s.")
                .say("First, does it run? Hold {key:main_drive} until we do 120 meters per second.")
                .hint(HINT_DRIVE)
                .once_true("speed > 120")
                .then("Oh, it runs!"),
            Step::new("STOP the ship.")
                .say("Does it stop? Press {key:autopilot_stop} and look how much room it needs.")
                .hint(HINT_STOP)
                .on(EventConfig::OnStopComplete, [entity(ID_TRAINER)])
                .then("Remember that distance. That's how early you brake with this ship."),
            Step::new("Turn as hard as you can.")
                .say("And does it turn? Throw the {look} around, as hard as you can.")
                .hint(HINT_LOOK)
                .held(0.5, "spin > 25"),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Runs, stops, turns, and nothing fell off. Do this with every ship you build, before \
             somebody shoots at it.",
        )),
    }
}
