//! The practice levels of RESEARCH, STATIONS AND FLEET and FACTIONS: what a
//! pilot does once the ship is not enough any more.

use super::*;
use crate::base_content::{
    items,
    scenarios::{
        staging::{
            cast::trainer_at,
            stage::*,
            world::{HIRE, HOLD, OWNER, PEACE, RESEARCH, SALVAGE, WORKSHOP},
        },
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
        description: "Start a research and keep flying while it runs.",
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
                radius: 560.0,
                height: 160.0,
                from: 43.0,
                sweep: 9.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to research new technology.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("In Research, start Point Defence.")
                .open([set_number(DONE, 0.0)])
                .say(
                    "You have eight research packs in your cargo. Open Research, select Point Defence, \
                     and press Research.",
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
                .then("The research runs now. It uses the packs from your cargo until it is done."),
            Step::new("Stop at LAP.")
                .say(
                    "The research takes about two more minutes, and you can fly while it runs. Fly to \
                     the mark and press {key:autopilot_stop} there.",
                )
                .hint(HINT_DRIVE)
                .hint(HINT_STOP)
                .stop_in(&lap),
            Step::new("Let the research finish.")
                .say("Good. Open Research to see how much is left, and wait until it is done.")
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
            "The research is done. Now you can use Point Defence. Good work, Cadet.",
        )),
    }
}

/// "A ship for free": a dead freighter and the parts it needs.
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
        description: "Refurbish a dead freighter and keep it.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Refurbish lesson complete.",
        world: SALVAGE.world(&[InterfaceFeatureType::Inventory, InterfaceFeatureType::Strip]),
        keys: AT_THE_PORT,
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: WRECK,
                radius: 310.0,
                height: 80.0,
                from: -66.0,
                sweep: 15.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to refurbish a wreck.",
                "When you refurbish a wreck, it becomes your ship.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("DOCK with the Tired Heron.")
                .say("The wreck next to you is the Tired Heron. Dock with it.")
                .hint(HINT_RADAR)
                .hint(HINT_RCS)
                .hint(HINT_DOCK)
                .at(WRECK, "TIRED HERON")
                .on(EventConfig::OnDocked, [trainer_at(WRECK)]),
            Step::new("In Inventory, refurbish the wreck. Stay docked.")
                .say(
                    "You have all the parts in your cargo. Open Inventory, press Refurbish, and stay \
                     docked until it is done.",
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
            "The Tired Heron works again, and it is your ship now. You have two ships, Cadet.",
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
                radius: 620.0,
                height: 165.0,
                from: 172.0,
                sweep: 18.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to hire a ship.",
                "Your freighter has no weapons. A hired ship can protect it.",
            ],
            during: vec![],
        },
        steps: vec![
            // A station hires out its ships to an ally only.
            dock(
                HIRE.station,
                "You can only hire ships from an Ally. Dock with this station.",
            )
            .close([EventActionConfig::SetRelation(SetRelationActionConfig {
                body: HIRE.station.to_string(),
                relation: RelationType::Ally,
            })]),
            Step::new("In Ships, hire a ship.")
                .say(
                    "Open Ships and select a ship that is For hire. Press Hire, then the check mark. \
                     You pay for it every hour.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnEscortHired, [entity(ID_TRAINER)]),
        ],
        asides: vec![],
        fails: vec![HIRE.edge()],
        endings: Ending::plain(Some(
            "The ship flies with you now, and it helps you in a fight.",
        )),
    }
}

/// "Fleet orders": one hired ship and the two orders it knows.
fn orders() -> Practice {
    let mut stage = vec![HOLD.moored(freighter(20_000)).spawn()];
    stage.extend(HOLD.light("practice_orders", -130.0, DUSK));
    Practice {
        id: PRACTICE_ORDERS_ID,
        name: "Fleet orders",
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
                radius: 580.0,
                height: 160.0,
                from: -10.0,
                sweep: 18.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to give orders to your ships.",
            ],
            during: vec![],
        },
        steps: vec![
            dock(
                HOLD.station,
                "First, you need a ship to give orders to. Dock with the station.",
            )
            .close([EventActionConfig::SetRelation(SetRelationActionConfig {
                body: HOLD.station.to_string(),
                relation: RelationType::Ally,
            })]),
            Step::new("Hire a ship.")
                .say("Open Ships and hire a ship.")
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnEscortHired, [entity(ID_TRAINER)]),
            Step::new("Undock.")
                .say("Good. Now undock from the station with {key:dock}.")
                .hint(HINT_DOCK)
                .on(EventConfig::OnUndocked, [trainer_at(HOLD.station)]),
            Step::new("In Ships, order it to Hold.")
                .say("Open Ships, select the ship you hired, and press Hold. The ship stays where it is.")
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnFleetOrder, [field_is("order", "Hold")]),
            Step::new("Order it to Follow.")
                .say("Good. Now press Follow. The ship flies with you again.")
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnFleetOrder, [field_is("order", "Follow")]),
        ],
        asides: vec![],
        fails: vec![HOLD.edge()],
        endings: Ending::plain(Some(
            "Use Hold to keep a ship in a safe place when you fly into danger.",
        )),
    }
}

/// "Buying a station": thirty million credits and one station.
fn owner() -> Practice {
    let mut stage = vec![OWNER.moored(freighter(30_000_000)).spawn()];
    stage.extend(OWNER.light("practice_owner", -75.0, NOON));
    Practice {
        id: PRACTICE_OWNER_ID,
        name: "Buying a station",
        description: "Dock with a station and buy it.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Station lesson complete.",
        world: OWNER.world(&[InterfaceFeatureType::Stations]),
        keys: AT_THE_PORT,
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 660.0,
                height: 175.0,
                from: 197.0,
                sweep: 19.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to buy a station.",
                "You have thirty million credits for this lesson.",
            ],
            during: vec![],
        },
        steps: vec![
            dock(
                OWNER.station,
                "You must be docked with a station to buy it. Dock with this one.",
            ),
            Step::new("In Stations, buy this station.")
                .say("Open Stations, press Buy station, and then press Confirm.")
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnStationBought, [entity(ID_TRAINER)]),
        ],
        asides: vec![],
        fails: vec![OWNER.edge()],
        endings: Ending::plain(Some(
            "The station is yours now, with its cargo and its ships. Congratulations, Cadet.",
        )),
    }
}

/// "Putting a station to work": a station with an idle workshop.
fn production() -> Practice {
    let mut stage = vec![WORKSHOP.moored(freighter(30_000_000)).spawn()];
    stage.extend(WORKSHOP.light("practice_production", 40.0, COLD));
    Practice {
        id: PRACTICE_PRODUCTION_ID,
        name: "Putting a station to work",
        description: "Buy a station and choose what it makes.",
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
                "Welcome, Cadet. In this lesson, you will learn how to make items at your station.",
            ],
            during: vec![],
        },
        steps: vec![
            dock(
                WORKSHOP.station,
                "You can only choose what a station makes if you own it. Dock with this station.",
            ),
            Step::new("Buy the station.")
                .say("Now open Stations and buy the station.")
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnStationBought, [entity(ID_TRAINER)]),
            Step::new("In Production, pick a recipe for a slot.")
                .say(
                    "Open Production. Select an empty slot of your station, then select a recipe.",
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
            "If the slot says Blocked, the station needs the materials in red. When it has them, it \
             makes the item again and again, also when you are far away.",
        )),
    }
}

/// "Ceasefire": the station ahead turns on the player.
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
        name: "Ceasefire",
        description: "The faction ahead is your Enemy. Pay for a ceasefire, then fly to its station.",
        lost: "The station shot you down. Buy a ceasefire first, then fly in. Starting again.",
        won: "Peace lesson complete.",
        world: PEACE.world(&[InterfaceFeatureType::Factions]),
        keys: &[HINT_INTERFACE, HINT_LOOK, HINT_DRIVE, HINT_STOP],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 320.0,
                height: 75.0,
                from: 26.0,
                sweep: 13.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to make peace with a faction.",
                "Stations and ships belong to factions. If a faction is your Enemy, its stations \
                 and ships shoot at you.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("In Factions, buy a ceasefire.")
                .say(
                    "The station ahead belongs to an Enemy, so stay here. Open Factions, select the \
                     faction that says Enemy, and press Ceasefire. It costs credits.",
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
                    "The faction does not shoot at you now. Fly to the pier and press \
                     {key:autopilot_stop} there.",
                )
                .hint(HINT_DRIVE)
                .hint(HINT_STOP)
                .stop_in(&PIER),
        ],
        asides: parking(&PIER.gate_id()).into(),
        fails: vec![PEACE.edge()],
        endings: Ending::plain(Some(
            "Good work, Cadet. You can buy a ceasefire from anywhere, also when an Enemy follows you.",
        )),
    }
}
