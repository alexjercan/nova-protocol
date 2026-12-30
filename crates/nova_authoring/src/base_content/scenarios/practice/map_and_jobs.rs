//! The practice levels of MAP AND JOBS: a flight ordered from the Map, the
//! first visit to a station, and one job from the offer to the pay.

use super::*;
use crate::base_content::{
    items,
    scenarios::{
        staging::{
            level::void,
            stage::*,
            world::{DELIVERY, VISIT},
        },
        tutorial::range::trainer_at,
        HINT_DOCK, HINT_GOTO, HINT_RADAR, HINT_RCS, HINT_STOP,
    },
    ships::*,
    BaseContentAssets,
};

/// Find one ship among four on the Map and fly there from it.
pub(crate) const PRACTICE_MAP_ID: &str = "base/practice_map";
/// Fly up to a living station, dock, and leave.
pub(crate) const PRACTICE_VISIT_ID: &str = "base/practice_visit";
/// Accept a job, get the goods, hand them in.
pub(crate) const PRACTICE_DELIVERY_ID: &str = "base/practice_delivery";

/// The port collar of the mining tug, in the hull's own frame.
const TUG_COLLAR: Vec3 = Vec3::new(-20.0, 0.0, -10.0);

pub(super) fn levels(assets: &BaseContentAssets) -> Vec<Practice> {
    vec![map(assets), visit(), delivery()]
}

/// Every verb a visit to a station needs.
const VISITOR: ShipCapabilities = ShipCapabilities {
    stop_enabled: true,
    goto_enabled: true,
    lock_enabled: true,
    rcs_enabled: true,
    dock_enabled: true,
    ..NO_VERBS
};

/// "Flying from the Map": four parked ships, and the radar is dead.
fn map(assets: &BaseContentAssets) -> Practice {
    let parked = |id: &'static str, name: &'static str, hull: &'static str, place, turn: f32| {
        Hull::new(id, name, hull, place)
            .turned(Quat::from_rotation_y(turn))
            .spawn()
    };
    let mut stage = vec![
        Pilot::new(
            PATROL_PICKET_SHIP_ID,
            ShipCapabilities {
                stop_enabled: true,
                goto_enabled: true,
                ..NO_VERBS
            },
        )
        .spawn(),
        parked(
            "daisy",
            "Daisy",
            LIGHT_FREIGHTER_SHIP_ID,
            at(2_900.0, 700.0, -4_300.0),
            1.9,
        ),
        parked(
            "duke",
            "Duke",
            SALVAGE_HAULER_SHIP_ID,
            at(-2_200.0, -300.0, -3_400.0),
            0.4,
        ),
        parked(
            "donkey",
            "Donkey",
            MINING_TUG_SHIP_ID,
            at(200.0, 1_000.0, -5_900.0),
            2.8,
        ),
        parked(
            "dorothy",
            "Dorothy",
            LIGHT_FREIGHTER_SHIP_ID,
            at(-900.0, -900.0, 3_600.0),
            5.0,
        ),
        field(
            &assets.asteroid_texture,
            "map_rock_",
            RockType::Carbon,
            60,
            (22.0, 80.0),
            at(-3_800.0, -1_900.0, -7_400.0),
            at(3_800.0, 1_900.0, -1_400.0),
        ),
    ];
    stage.extend(light("practice_map", at(0.0, 0.0, -3_000.0), 100.0, COLD));

    let wrong = |handler, id: &str, words| {
        nudge(
            handler,
            2,
            (EventConfig::OnGotoComplete, vec![trainer_at(id)]),
            words,
        )
    };
    Practice {
        id: PRACTICE_MAP_ID,
        name: "Flying from the Map",
        description: "The radar is off. Find the Daisy on the Map and fly to it.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Map lesson complete.",
        world: void(&[]),
        keys: &[HINT_INTERFACE, HINT_LOOK, HINT_DRIVE, HINT_STOP],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 260.0,
                height: 90.0,
                from: 40.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to use the map to navigate.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Open the interface.")
                .say(
                    "Your radar is off, and four of our ships are parked out here. I left my \
                     lunch on the Daisy. Press {key:interface_toggle}.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnInterfaceOpened, []),
            Step::new("On the Map, pick the Daisy and press Go to.")
                .say(
                    "This is the Map. Click a ship, or press {key:viewer_next} to switch between \
                     them. Select the Daisy and press Go to.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnGotoComplete, [trainer_at("daisy")]),
        ],
        asides: vec![
            wrong(
                "found_the_duke",
                "duke",
                "That is the Duke. Look for the Daisy on the Map.",
            ),
            wrong(
                "found_the_donkey",
                "donkey",
                "That is the Donkey. Select the Daisy on the Map and press Go to.",
            ),
            wrong(
                "found_the_dorothy",
                "dorothy",
                "That is the Dorothy. Go back to the Map and select the Daisy.",
            ),
        ],
        fails: vec![],
        endings: Ending::plain(Some(
            "You reached the Daisy. You can always use the Map to fly to known ships and stations.",
        )),
    }
}

/// "Visiting a station": the first one with people in it.
fn visit() -> Practice {
    let freighter = Pilot::new(LIGHT_FREIGHTER_SHIP_ID, VISITOR);
    let mut stage = vec![VISIT.inbound(freighter, 1_500.0, 260.0).spawn()];
    stage.extend(VISIT.light("practice_visit", 20.0, NOON));
    Practice {
        id: PRACTICE_VISIT_ID,
        name: "Visiting a station",
        description: "Fly to a station, find a free port, and dock.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Station lesson complete.",
        world: VISIT.world(&[]),
        keys: &[
            HINT_INTERFACE,
            HINT_LOOK,
            HINT_DRIVE,
            HINT_ROLL,
            HINT_STOP,
            HINT_RCS,
            HINT_RADAR,
            HINT_GOTO,
            HINT_DOCK,
        ],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 240.0,
                height: 70.0,
                from: 330.0,
                sweep: 90.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to visit and dock at a station.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Lock the station.")
                .say("Point at the station and hold {key:radar_hold}.")
                .hint(HINT_RADAR)
                .at(VISIT.station, "STATION")
                .on(EventConfig::OnTravelLockStart, [trainer_at(VISIT.station)])
                .then("Good. You have the station locked."),
            Step::new("Go to the station and DOCK.")
                .say(
                    "Press {key:autopilot_goto} to fly near the station. Find a free docking port \
                     and dock.",
                )
                .hint(HINT_GOTO)
                .hint(HINT_RCS)
                .hint(HINT_DOCK)
                .at(VISIT.station, "STATION")
                .on(EventConfig::OnDocked, [trainer_at(VISIT.station)])
                .then(
                    "You are docked. At a station, you can take jobs, trade, and repair your ship.",
                ),
            Step::new("Leave the station.")
                .say("Press {key:dock} to undock and leave the station.")
                .hint(HINT_DOCK)
                .on(EventConfig::OnUndocked, [trainer_at(VISIT.station)]),
        ],
        asides: vec![],
        fails: vec![VISIT.edge()],
        endings: Ending::plain(Some(
            "Good work, Cadet. You can now visit and leave any friendly station.",
        )),
    }
}

/// "Your first job": docked at the station with 5 water ice already aboard.
fn delivery() -> Practice {
    const KEY: &str = "water";
    let posted = || field_is("post_key", KEY);
    let tug = Pilot::new(MINING_TUG_SHIP_ID, VISITOR)
        .carry(items::WATER_ICE, 5)
        .docked_at(DELIVERY.station);
    let mut stage = vec![DELIVERY.berth(tug, TUG_COLLAR).spawn()];
    stage.extend(DELIVERY.light("practice_delivery", -40.0, COLD));
    Practice {
        id: PRACTICE_DELIVERY_ID,
        name: "Your first job",
        description: "Accept a job at a station and hand in your cargo for credits.",
        lost: "Your tug was destroyed. Starting again.",
        won: "Job lesson complete.",
        world: DELIVERY.world(&[InterfaceFeatureType::Jobs]),
        keys: &[HINT_INTERFACE, HINT_LOOK, HINT_DOCK],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 640.0,
                height: 155.0,
                from: 64.0,
                sweep: 16.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to accept and complete a \
                 station job.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("In Jobs, accept the water ice job.")
                .say(
                    "You are docked at the station and already carry 5 water ice. Press \
                     {key:interface_toggle}, open Jobs, find the job that asks for 5 water ice, \
                     and accept it.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnJobAccepted, [posted()])
                .then(
                    "You accepted the job. Because you already have 5 water ice in cargo, it is \
                     ready to hand in.",
                ),
            Step::new("In Jobs, hand in the ice.")
                .say(
                    "In Jobs, press the hand-in button next to your completed job to deliver the \
                     ice and collect your credits.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnJobHandedIn, [posted()]),
        ],
        asides: vec![once(
            "post_delivery_job",
            EventConfig::OnDocked,
            vec![trainer_at(DELIVERY.station)],
            vec![EventActionConfig::PostJob(PostJobActionConfig {
                // Under `OnDocked` the subject is the hull docked with.
                station: "$id".to_string(),
                key: KEY.to_string(),
                item: items::WATER_ICE.into(),
                count: 5,
                reward_cr: 1_200,
            })],
        )],
        fails: vec![
            DELIVERY.edge(),
            (
                "dropped_the_job",
                (EventConfig::OnJobDropped, vec![posted()]),
                "You dropped the job. Starting again.",
            ),
        ],
        endings: Ending::plain(Some("Job complete. You earned 1,200 credits.")),
    }
}
