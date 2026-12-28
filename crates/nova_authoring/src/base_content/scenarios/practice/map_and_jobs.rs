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
    vec![map(assets), visit(), delivery(assets)]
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
        description: "The radar is dead. Find the Daisy on the Map and let the ship fly there.",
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
                "Welcome Cadet, bad news: your radar is dead. Good news: you still have a Map.",
            ],
        },
        steps: vec![
            Step::new("Open the interface.")
                .say(
                    "Four of our ships are parked out here, and I left my lunch on the Daisy. \
                     Press {key:interface_toggle}",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnInterfaceOpened, []),
            Step::new("On the Map, pick the Daisy and press Go to.")
                .say(
                    "This is the Map. Click a ship, or press {key:viewer_next} to go through them. \
                     When you see the Daisy, press Go to.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnGotoComplete, [trainer_at("daisy")]),
        ],
        asides: vec![
            wrong(
                "found_the_duke",
                "duke",
                "That's the Duke. Nobody left a lunch there. Look for the Daisy on the Map.",
            ),
            wrong(
                "found_the_donkey",
                "donkey",
                "Cadet, that's the Donkey. The Daisy, please. Read the name before you press Go to.",
            ),
            wrong(
                "found_the_dorothy",
                "dorothy",
                "Dorothy, Daisy, I get it. Close, but no lunch. Back to the Map.",
            ),
        ],
        fails: vec![],
        endings: Ending::plain(Some(
            "There she is, and I can smell the noodles. No radar, no problem.",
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
        description: "Fly to a station where people live, find a free port, and dock.",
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
                "Welcome Cadet, that's a real station out there. People live on it, so wave when \
                 you come in.",
            ],
        },
        steps: vec![
            Step::new("Lock the station.")
                .say("Point at the station and hold {key:radar_hold}")
                .hint(HINT_RADAR)
                .at(VISIT.station, "STATION")
                .on(EventConfig::OnTravelLockStart, [trainer_at(VISIT.station)])
                .then("Got it. They like visitors here. Not everybody does, but that's for later."),
            Step::new("Go to the station and DOCK.")
                .say(
                    "Use {key:autopilot_goto} to get near. Then look for a port with no ship at \
                     it and park there, like you did with the Aunt Rosa.",
                )
                .hint(HINT_GOTO)
                .hint(HINT_RCS)
                .hint(HINT_DOCK)
                .at(VISIT.station, "STATION")
                .on(EventConfig::OnDocked, [trainer_at(VISIT.station)])
                .then(
                    "And we're in! Docked is where things happen: jobs, trade, repairs. We'll do \
                     them all.",
                ),
            Step::new("Leave the station.")
                .say("Enough sightseeing. Press {key:dock} to let go.")
                .hint(HINT_DOCK)
                .on(EventConfig::OnUndocked, [trainer_at(VISIT.station)]),
        ],
        asides: vec![],
        fails: vec![VISIT.edge()],
        endings: Ending::plain(Some(
            "And you didn't break anything. They might even let you come back.",
        )),
    }
}

/// "Your first job": the station is out of water, and there is ice outside.
fn delivery(assets: &BaseContentAssets) -> Practice {
    const KEY: &str = "water";
    const ICE: &str = "ice_rock";
    const HELD: &str = "ice";
    let posted = || field_is("post_key", KEY);
    let tug = Pilot::new(MINING_TUG_SHIP_ID, VISITOR);
    let mut stage = vec![
        DELIVERY.berth(tug, TUG_COLLAR).spawn(),
        rock(
            &assets.asteroid_texture,
            ICE,
            RockType::Ice,
            200.0,
            31,
            DELIVERY.off(900.0, 500.0),
        ),
    ];
    stage.extend(DELIVERY.light("practice_delivery", -40.0, COLD));
    Practice {
        id: PRACTICE_DELIVERY_ID,
        name: "Your first job",
        description: "Take a job from a station, get the goods, and collect your money.",
        lost: "Your tug was destroyed. Starting again.",
        won: "Job lesson complete.",
        world: DELIVERY.world(&[InterfaceFeatureType::Jobs]),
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
            HINT_MINE,
        ],
        watches: vec![watch(HELD, EntityProperty::Items(items::WATER_ICE.into()))],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 180.0,
                height: 60.0,
                from: 20.0,
                sweep: 100.0,
            },
            says: vec![
                "Welcome Cadet, today you earn your own money. This station pays well, and it \
                 needs somebody with a mining tug.",
            ],
        },
        steps: vec![
            Step::new("DOCK with the station.")
                .say("There's a free port right next to you. Slide over and dock.")
                .hint(HINT_RCS)
                .hint(HINT_DOCK)
                .at(DELIVERY.station, "STATION")
                .on(EventConfig::OnDocked, [trainer_at(DELIVERY.station)])
                .close([EventActionConfig::PostJob(PostJobActionConfig {
                    // Under `OnDocked` the subject is the hull docked with.
                    station: "$id".to_string(),
                    key: KEY.to_string(),
                    item: items::WATER_ICE.into(),
                    count: 5,
                    reward_cr: 1_200,
                })]),
            Step::new("In Jobs, accept the water ice job.")
                .say(
                    "Their water tank is empty. Press {key:interface_toggle}, go to Jobs, find \
                     the one that wants 5 water ice, and press the check at the end of it.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnJobAccepted, [posted()])
                .then("It's yours now, and it stays in Jobs until you're done. No rush."),
            Step::new("Cut the ice rock.")
                .say(
                    "There's a rock of ice right outside. Let go with {key:dock}, fly over and \
                     hold {key:mine}",
                )
                .hint(HINT_DOCK)
                .hint(HINT_MINE)
                .at(ICE, "ICE")
                .on(EventConfig::OnMined, [entity_pair(ICE, ID_TRAINER)])
                .times(4),
            Step::new("Collect 5 water ice.")
                .say("That's plenty! Turn your cargo door to the canisters and get them aboard.")
                .hint(HINT_ROLL)
                .hint(HINT_RCS)
                .once_true(&format!("{HELD} > 4.5"))
                .then("Good, that's enough ice for everybody's tea."),
            Step::new("Go back to the station and DOCK.")
                .say("Now bring it home. You get paid where you took the job, always.")
                .hint(HINT_GOTO)
                .hint(HINT_DOCK)
                .at(DELIVERY.station, "STATION")
                .on(EventConfig::OnDocked, [trainer_at(DELIVERY.station)]),
            Step::new("In Jobs, hand in the ice.")
                .say("Open Jobs again. Your job says Done, so press the green credit next to it.")
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnJobHandedIn, [posted()]),
        ],
        asides: vec![],
        fails: vec![
            DELIVERY.edge(),
            (
                "dropped_the_job",
                (EventConfig::OnJobDropped, vec![posted()]),
                "You dropped the job. Starting again.",
            ),
        ],
        endings: Ending::plain(Some(
            "Twelve hundred credits! First round is on you, Cadet.",
        )),
    }
}
