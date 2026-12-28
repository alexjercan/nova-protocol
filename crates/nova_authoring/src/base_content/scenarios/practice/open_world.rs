//! The practice levels of RESEARCH, STATIONS AND FLEET and FACTIONS: what a
//! pilot does once the ship is not enough any more.

use super::*;
use crate::base_content::{
    items,
    scenarios::{
        staging::{
            stage::*,
            world::{HIRE, HOLD, OWNER, PEACE, RESEARCH, SALVAGE, WORKSHOP},
        },
        tutorial::range::trainer_at,
        HINT_DOCK, HINT_RADAR, HINT_RCS, HINT_STOP,
    },
    ships::LIGHT_FREIGHTER_SHIP_ID,
};

/// Start a research node and fly on while it runs.
pub(crate) const PRACTICE_RESEARCH_ID: &str = "base/practice_research";
/// Refurbish a wreck.
pub(crate) const PRACTICE_REFURBISH_ID: &str = "base/practice_refurbish";
/// Hire one of a station's ships.
pub(crate) const PRACTICE_HIRE_ID: &str = "base/practice_hire";
/// Order a hired ship to wait and to come back.
pub(crate) const PRACTICE_ORDERS_ID: &str = "base/practice_orders";
/// Buy a station.
pub(crate) const PRACTICE_OWNER_ID: &str = "base/practice_owner";
/// Give a station's production slot a recipe.
pub(crate) const PRACTICE_PRODUCTION_ID: &str = "base/practice_production";
/// Buy a ceasefire from an enemy.
pub(crate) const PRACTICE_PEACE_ID: &str = "base/practice_peace";

/// The keys of a level that starts in front of a free port.
const AT_THE_PORT: &[&str] = &[
    HINT_INTERFACE,
    HINT_LOOK,
    HINT_DRIVE,
    HINT_ROLL,
    HINT_STOP,
    HINT_RCS,
    HINT_RADAR,
    HINT_DOCK,
];

pub(super) fn levels() -> Vec<Practice> {
    vec![
        research(),
        refurbish(),
        hire(),
        orders(),
        owner(),
        production(),
        peace(),
    ]
}

/// A light freighter that stops, locks, slides and docks.
fn freighter(credits: u32) -> Pilot {
    let mut pilot = Pilot::new(
        LIGHT_FREIGHTER_SHIP_ID,
        ShipCapabilities {
            stop_enabled: true,
            lock_enabled: true,
            rcs_enabled: true,
            dock_enabled: true,
            ..NO_VERBS
        },
    );
    pilot.credits = credits;
    pilot
}

/// Dock with `station`, with every key the approach needs.
fn dock(station: &'static str, line: &'static str) -> Step {
    Step::new("DOCK with the station.")
        .say(line)
        .hint(HINT_RADAR)
        .hint(HINT_RCS)
        .hint(HINT_DOCK)
        .at(station, "STATION")
        .on(EventConfig::OnDocked, [trainer_at(station)])
}

/// "Your first research": the queue runs on while the ship flies.
fn research() -> Practice {
    const PACKS: &str = "packs";
    const DONE: &str = "researched";
    let lap = Mark {
        id: "lap",
        label: "LAP",
        position: RESEARCH.off(1_900.0, 900.0),
        area: Meters(300.0),
    };
    let mut stage = vec![RESEARCH
        .inbound(freighter(0).carry(items::RESEARCH_PACK, 8), 600.0, 500.0)
        .spawn()];
    stage.extend(RESEARCH.light("practice_research", -20.0, NOON));
    Practice {
        id: PRACTICE_RESEARCH_ID,
        name: "Your first research",
        description: "Start a research and fly a lap while it runs.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Research lesson complete.",
        world: RESEARCH.world(&[InterfaceFeatureType::Research]),
        keys: &[HINT_INTERFACE, HINT_LOOK, HINT_DRIVE, HINT_STOP],
        watches: vec![watch(
            PACKS,
            EntityProperty::Items(items::RESEARCH_PACK.into()),
        )],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 210.0,
                height: 80.0,
                from: 150.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome Cadet, today you'll be a scientist. Don't worry, the computer does the \
                 math.",
            ],
        },
        steps: vec![
            Step::new("In Research, start Point Defence.")
                .open([set_number(DONE, 0.0)])
                .say(
                    "I put eight research packs in your cargo. Open Research, click Point \
                     Defence and press Research.",
                )
                .hint(HINT_INTERFACE)
                .on(
                    EventConfig::OnUpdate,
                    [
                        // Zero is the watch before it has read the cargo.
                        number_greater_than(PACKS, 0.5),
                        number_less_than(PACKS, 7.5),
                    ],
                )
                .then("See? One pack is gone already. It keeps eating them until it's done."),
            Step::new("Stop at LAP.")
                .say(
                    "This takes two more minutes. Don't stare at it, fly a lap! Go to the mark \
                     and {key:autopilot_stop} there.",
                )
                .hint(HINT_DRIVE)
                .hint(HINT_STOP)
                .stop_in(&lap)
                .then("Nice lap!"),
            Step::new("Let the research finish.")
                .say("Not done yet? Open Research, it shows how far it is.")
                .hint(HINT_INTERFACE)
                .once_true(&format!("{DONE} > 0.5")),
        ],
        // A slow lap ends after the research does.
        asides: [always(
            EventConfig::OnResearched,
            vec![],
            vec![set_number(DONE, 1.0)],
        )]
        .into_iter()
        .chain(parking(&lap.gate_id()))
        .collect(),
        fails: vec![RESEARCH.edge()],
        endings: Ending::plain(Some(
            "Point Defence is yours now, the gun and the bullets. Not bad for one lap!",
        )),
    }
}

/// "A ship for free": a dead freighter that needs some love.
fn refurbish() -> Practice {
    const WRECK: &str = "tired_heron";
    let mut pilot = SALVAGE.moored(freighter(0));
    for part in [items::FRAME, items::PANEL, items::MECHANISM, items::NOZZLE] {
        pilot = pilot.carry(part, 6);
    }
    let berth = pilot.position;
    let turn = pilot.rotation;
    // Far enough from the station that its traffic does not come near.
    let aside = Meters3(SALVAGE.out.normalize() * 1_400.0);
    pilot.position = berth + aside;
    let mut stage = vec![
        pilot.spawn(),
        // Turned round on the port side, so the two collars face each other.
        Hull::new(
            WRECK,
            "Tired Heron",
            LIGHT_FREIGHTER_SHIP_ID,
            berth + aside + Meters3(turn * Vec3::new(-90.0, 0.0, -40.0)),
        )
        .turned(turn * Quat::from_rotation_y(std::f32::consts::PI))
        .derelict()
        .spawn(),
    ];
    stage.extend(SALVAGE.light("practice_refurbish", 160.0, DUSK));
    Practice {
        id: PRACTICE_REFURBISH_ID,
        name: "A ship for free",
        description: "Fix a dead freighter and keep it.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Refurbish lesson complete.",
        world: SALVAGE.world(&[InterfaceFeatureType::Inventory]),
        keys: AT_THE_PORT,
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: WRECK,
                radius: 230.0,
                height: 70.0,
                from: 30.0,
                sweep: 120.0,
            },
            says: vec![
                "Welcome Cadet, meet the Tired Heron. Nobody has flown it for years. I think it \
                 only needs some love.",
            ],
        },
        steps: vec![
            Step::new("DOCK with the Tired Heron.")
                .say("It's right next to you. Lock it, slide over and dock, like with a station.")
                .hint(HINT_RADAR)
                .hint(HINT_RCS)
                .hint(HINT_DOCK)
                .at(WRECK, "TIRED HERON")
                .on(EventConfig::OnDocked, [trainer_at(WRECK)]),
            Step::new("In Inventory, refurbish the wreck. Stay docked.")
                .say(
                    "I packed all the parts it needs. Open Inventory, press Refurbish, and stay \
                     docked until it's done.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnRefurbished, [entity(WRECK)]),
        ],
        asides: vec![],
        fails: vec![
            SALVAGE.edge(),
            (
                "lost_the_wreck",
                (EventConfig::OnDestroyed, vec![entity(WRECK)]),
                "The Tired Heron is gone. Starting again.",
            ),
        ],
        endings: Ending::plain(Some(
            "The lights are on! It's yours now. You have two ships, Cadet, that's a fleet!",
        )),
    }
}

/// "Hiring a ship": an unarmed freighter and a friendly station.
fn hire() -> Practice {
    let mut stage = vec![HIRE.moored(freighter(20_000)).spawn()];
    stage.extend(HIRE.light("practice_hire", 100.0, COLD));
    Practice {
        id: PRACTICE_HIRE_ID,
        name: "Hiring a ship",
        description: "Hire one of a station's ships to fly with you.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Hiring lesson complete.",
        world: HIRE.world(&[InterfaceFeatureType::Ships]),
        keys: AT_THE_PORT,
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 220.0,
                height: 90.0,
                from: 60.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome Cadet, your freighter has no guns at all. So let's pay somebody who \
                 has some.",
            ],
        },
        steps: vec![
            // A station hires out its ships to an ally only.
            dock(
                HIRE.station,
                "This station likes us, and only friends can hire here. Go and dock with it.",
            )
            .close([EventActionConfig::SetRelation(SetRelationActionConfig {
                body: HIRE.station.to_string(),
                relation: RelationType::Ally,
            })]),
            Step::new("In Ships, hire a ship.")
                .say(
                    "Open Ships and click a ship that says For hire. Press Hire, then the check \
                     mark. You pay for one hour.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnEscortHired, [entity(ID_TRAINER)]),
        ],
        asides: vec![],
        fails: vec![HIRE.edge()],
        endings: Ending::plain(Some(
            "You're the boss now! It follows you and shoots back when somebody shoots at you.",
        )),
    }
}

/// "Stay! Come here!": one hired ship and the two orders it knows.
fn orders() -> Practice {
    let mut stage = vec![HOLD.moored(freighter(20_000)).spawn()];
    stage.extend(HOLD.light("practice_orders", -130.0, DUSK));
    Practice {
        id: PRACTICE_ORDERS_ID,
        name: "Stay! Come here!",
        description: "Tell a hired ship to wait, then call it back.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Orders lesson complete.",
        world: HOLD.world(&[InterfaceFeatureType::Ships]),
        keys: AT_THE_PORT,
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 190.0,
                height: 110.0,
                from: 240.0,
                sweep: 120.0,
            },
            says: vec![
                "Welcome Cadet, today you give the orders and somebody else has to listen. Enjoy \
                 it while it lasts.",
            ],
        },
        steps: vec![
            dock(
                HOLD.station,
                "First we need somebody to boss around. Dock with the station.",
            )
            .close([EventActionConfig::SetRelation(SetRelationActionConfig {
                body: HOLD.station.to_string(),
                relation: RelationType::Ally,
            })]),
            Step::new("Hire a ship.")
                .say("You know how this goes: Ships, For hire, Hire. Take the one you like.")
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnEscortHired, [entity(ID_TRAINER)]),
            Step::new("Undock.")
                .say("There it is! Let go of the station with {key:dock}, so you can both move.")
                .hint(HINT_DOCK)
                .on(EventConfig::OnUndocked, [trainer_at(HOLD.station)]),
            Step::new("In Ships, order it to Hold.")
                .say("Now click your new friend in Ships and press Hold. It will wait right there.")
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnFleetOrder, [field_is("order", "Hold")]),
            Step::new("Order it to Follow.")
                .say("Look, it listens! And now call it back with Follow.")
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnFleetOrder, [field_is("order", "Follow")]),
        ],
        asides: vec![],
        fails: vec![HOLD.edge()],
        endings: Ending::plain(Some(
            "Hold is great when you go somewhere dangerous and want your friends in one piece.",
        )),
    }
}

/// "Buying a station": thirty million credits and nothing else to do.
fn owner() -> Practice {
    let mut stage = vec![OWNER.moored(freighter(30_000_000)).spawn()];
    stage.extend(OWNER.light("practice_owner", -75.0, NOON));
    Practice {
        id: PRACTICE_OWNER_ID,
        name: "Buying a station",
        description: "You have thirty million credits. Buy the whole station.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Station lesson complete.",
        world: OWNER.world(&[InterfaceFeatureType::Stations]),
        keys: AT_THE_PORT,
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 260.0,
                height: 120.0,
                from: 90.0,
                sweep: 130.0,
            },
            says: vec![
                "Welcome Cadet, somebody made a mistake and there are thirty million credits on \
                 your account. Quick, let's spend them!",
            ],
        },
        steps: vec![
            dock(
                OWNER.station,
                "See that station? No, we're not going shopping there. We're buying it. Dock!",
            ),
            Step::new("In Stations, buy this station.")
                .say("Open Stations, press Buy station, and then Confirm. Don't look at the price.")
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnStationBought, [entity(ID_TRAINER)]),
        ],
        asides: vec![],
        fails: vec![OWNER.edge()],
        endings: Ending::plain(Some(
            "It's all yours: the walls, the cargo and the ships. Your mom would be so proud!",
        )),
    }
}

/// "Making things": a station with an idle workshop.
fn production() -> Practice {
    let mut stage = vec![WORKSHOP.moored(freighter(30_000_000)).spawn()];
    stage.extend(WORKSHOP.light("practice_production", 40.0, COLD));
    Practice {
        id: PRACTICE_PRODUCTION_ID,
        name: "Putting a station to work",
        description: "Buy a station and tell it what to make.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Production lesson complete.",
        world: WORKSHOP.world(&[
            InterfaceFeatureType::Stations,
            InterfaceFeatureType::Production,
        ]),
        keys: AT_THE_PORT,
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 240.0,
                height: 60.0,
                from: 300.0,
                sweep: 120.0,
            },
            says: vec![
                "Welcome Cadet, this station has a workshop, and everybody in there is asleep. \
                 Let's change that.",
            ],
        },
        steps: vec![
            dock(
                WORKSHOP.station,
                "They only listen to the owner, so we have to buy it first. Dock with it.",
            ),
            Step::new("Buy the station.")
                .say("You've done this before: Stations, Buy station, Confirm.")
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnStationBought, [entity(ID_TRAINER)]),
            Step::new("In Production, pick a recipe for a slot.")
                .say(
                    "Now open Production. Click a slot of your station, then click what it should \
                     make.",
                )
                .hint(HINT_INTERFACE)
                .on(
                    EventConfig::OnStationOrder,
                    [entity(WORKSHOP.station), field_is("order", "Make")],
                ),
        ],
        asides: vec![],
        fails: vec![WORKSHOP.edge()],
        endings: Ending::plain(Some(
            "Does it say Blocked? Then the station still needs the stuff in red. Once it has \
             that, it makes this again and again, even when you're far away.",
        )),
    }
}

/// "Saying sorry": the station ahead turns on the player.
fn peace() -> Practice {
    const PIER: Mark = Mark {
        id: "pier",
        label: "PIER",
        position: at(-4_000.0, -1_206.0, 3_030.0),
        area: Meters(400.0),
    };
    let mut stage = vec![PEACE.inbound(freighter(60_000), 6_500.0, 0.0).spawn()];
    stage.extend(PEACE.light("practice_peace", 130.0, DUSK));
    Practice {
        id: PRACTICE_PEACE_ID,
        name: "Saying sorry",
        description: "A station is angry with you. Pay for peace and fly in.",
        lost: "They shot you down. Say sorry first, then fly in.",
        won: "Peace lesson complete.",
        world: PEACE.world(&[InterfaceFeatureType::Factions]),
        keys: &[HINT_INTERFACE, HINT_LOOK, HINT_DRIVE, HINT_STOP],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 200.0,
                height: 70.0,
                from: 160.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome Cadet, I may have said something bad about the people over there. Over \
                 the radio. They think it was you.",
            ],
        },
        steps: vec![
            Step::new("In Factions, buy a ceasefire.")
                .say(
                    "Stay here, their guns are big! Open Factions, click the ones that say Enemy \
                     and press Ceasefire. It costs money, but it works from here.",
                )
                .hint(HINT_INTERFACE)
                // The station has to stand before its civilization can turn.
                .open([sequence(
                    "turns_on_you",
                    vec![step(
                        4.0,
                        vec![EventActionConfig::SetRelation(SetRelationActionConfig {
                            body: PEACE.station.to_string(),
                            relation: RelationType::Enemy,
                        })],
                    )],
                )])
                .on(
                    EventConfig::OnCreditsChanged,
                    [entity(ID_TRAINER), field_is("cause", "Ceasefire")],
                ),
            Step::new("Stop at the PIER.")
                .say(
                    "They took it! Now fly to the pier, slowly, and {key:autopilot_stop} there. \
                     And smile.",
                )
                .hint(HINT_DRIVE)
                .hint(HINT_STOP)
                .stop_in(&PIER),
        ],
        asides: parking(&PIER.gate_id()).into(),
        fails: vec![PEACE.edge()],
        endings: Ending::plain(Some(
            "Nobody shot at us! Peace is cheaper than a new ship, remember that.",
        )),
    }
}
