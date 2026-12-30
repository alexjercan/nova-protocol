//! The third story: a trader who starts with one freighter.
//!
//! Money first: goods, a delivery, and an orbit on the way. Then a convoy
//! that needs guns. Last a flag of one's own: a bought peace, hired guns, and
//! a station that works for its owner.

use nova_gameplay::prelude::*;

use super::{cadet::raiders, range::*, *};
use crate::{
    base_content::{
        items,
        scenarios::{
            marks::Mark,
            staging::{
                helm,
                level::{void, Beat, Chapter, Level, Opening},
                stage::*,
            },
            HINT_DOCK, HINT_GOTO, HINT_ORBIT, HINT_RADAR, HINT_RCS, HINT_STOP,
        },
        ships::{FREIGHTER_DERELICT_SHIP_ID, LIGHT_FREIGHTER_SHIP_ID, PATROL_PICKET_SHIP_ID},
        BaseContentAssets,
    },
    scenario_helpers::prelude::*,
};

const SEASON: &str = "Trading season, week 1";

const fn at(x: f32, y: f32, z: f32) -> Meters3 {
    Meters3::new(x, y, z)
}

fn freighter() -> Pilot {
    Pilot::new(LIGHT_FREIGHTER_SHIP_ID, helm(true, true, true, true, true))
}

/// The first cargo: sell, buy, deliver, and an orbit on the way out.
pub(super) fn first_cargo(_assets: &BaseContentAssets) -> Chapter {
    const KEY: &str = "supper";
    const RATIONS: &str = "rations";
    const DEPOT: &str = "supply_barge";
    const MOON: &str = "marlows_rest";
    let port = super::MERCHANT_CARGO;
    let posted = || field_is("post_key", KEY);
    let mut pilot = port.moored(freighter().carry(items::IRON_PLATE, 24));
    pilot.credits = 400;
    let mut stage = vec![
        pilot.spawn(),
        Hull::new(
            DEPOT,
            "Supply Barge",
            LIGHT_FREIGHTER_SHIP_ID,
            port.off(1_500.0, -600.0),
        )
        .turned(Quat::from_rotation_y(0.5))
        .derelict()
        .carry(items::RATIONS, 30)
        .spawn(),
        // Heavy enough to hold an orbit, like the planetoid of the range.
        world(
            MOON,
            "Marlow's Rest",
            PlanetType::BarrenRock,
            64,
            600.0,
            10_000.0,
            port.off(5_200.0, 1_500.0),
        ),
    ];
    stage.extend(port.light("merchant_cargo", 65.0, NOON));
    Chapter {
        voice: MARLOW,
        opening: Opening {
            place: "THE EXCHANGE",
            when: SEASON,
            note: "One freighter, 400 credits.",
            camera: at(-160.0, 60.0, 170.0),
            talk: vec![
                (
                    MARLOW,
                    "I am Marlow. You bought my old freighter, and I will show you how to earn \
                     credits with it.",
                ),
                (PLAYER, "Where do I start?"),
                (
                    MARLOW,
                    "At this station. You will sell cargo, buy goods, and take a delivery \
                          job.",
                ),
            ],
        },
        next: Some(MERCHANT_CONVOY_ID),
        level: Level {
            id: MERCHANT_CARGO_ID,
            name: "First cargo",
            description: "Sell and buy goods, accept a delivery job, enter orbit, and hand in the \
                          cargo.",
            lost: "Your ship was destroyed. Starting again.",
            world: port.world(&[
                InterfaceFeatureType::Hull,
                InterfaceFeatureType::Inventory,
                InterfaceFeatureType::Jobs,
            ]),
            watches: vec![WatchConfig {
                variable: RATIONS.to_string(),
                query: QueryConfig::Entity(EntityQuery {
                    filter: EntityQueryFilter {
                        id: ID_TRAINER.to_string(),
                    },
                    property: EntityProperty::Items(items::RATIONS.into()),
                }),
            }],
            stage,
            beats: vec![
                port.dock_beat(
                    "Hold {key:radar_hold} to lock the station. Hold {key:rcs_modifier} to slide \
                     to the port. Press {key:dock} when the crosses are green.",
                )
                .close([EventActionConfig::PostJob(PostJobActionConfig {
                    // Under `OnDocked` the subject is the hull docked with.
                    station: "$id".to_string(),
                    key: KEY.to_string(),
                    item: items::RATIONS.into(),
                    count: 20,
                    reward_cr: 2_500,
                })]),
                Beat::new("In Inventory, sell your iron plates.")
                    .say(
                        "Press {key:interface_toggle} and open Inventory. Select your iron plates \
                         and press Sell.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnTraded,
                        [entity(port.station), field_is("trade", "Sell")],
                    ),
                Beat::new("Buy anything on the station's side.")
                    .say(
                        "Select an item on the station's side and press Buy. Prices differ \
                         between stations, so you can sell it for more somewhere else.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnTraded,
                        [entity(port.station), field_is("trade", "Buy")],
                    ),
                Beat::new("In Jobs, accept the job for rations.")
                    .say(
                        "The station needs 20 rations. Open Jobs and press the check mark at the \
                         end of the row.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnJobAccepted, [posted()]),
                Beat::new("Undock, lock MARLOW'S REST and use GOTO.")
                    .say(
                        "Press {key:dock} to undock. Lock Marlow's Rest with {key:radar_hold}, \
                         then press {key:autopilot_goto} to fly there.",
                    )
                    .hint(HINT_DOCK)
                    .hint(HINT_RADAR)
                    .hint(HINT_GOTO)
                    .at(MOON, "MARLOW'S REST")
                    .on(EventConfig::OnGotoComplete, [trainer_at(MOON)]),
                Beat::new("Enter orbit around MARLOW'S REST.")
                    .say(
                        "Press {key:autopilot_orbit} now. The moon's gravity pulls your ship \
                          down, and an orbit keeps you at a safe height.",
                    )
                    .hint(HINT_ORBIT)
                    .at(MOON, "MARLOW'S REST")
                    .on(EventConfig::OnOrbitStable, [trainer_at(MOON)]),
                Beat::new("Dock with the Supply Barge.")
                    .say(
                        "You are in orbit. Now lock the Supply Barge with {key:radar_hold}, press \
                         {key:autopilot_goto}, and dock with {key:dock}.",
                    )
                    .hint(HINT_RADAR)
                    .hint(HINT_GOTO)
                    .hint(HINT_DOCK)
                    .at(DEPOT, "SUPPLY BARGE")
                    .on(EventConfig::OnDocked, [trainer_at(DEPOT)]),
                Beat::new("In Inventory, take 20 rations.")
                    .say(
                        "Open Inventory and select the rations. Set the amount to 20 and press \
                         Take. The barge is mine, so they are free.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnUpdate, [number_greater_than(RATIONS, 19.5)]),
                Beat::new("Go back and dock with the station.")
                    .say(
                        "Lock the station with {key:radar_hold}, press {key:autopilot_goto}, and \
                          dock with {key:dock}.",
                    )
                    .hint(HINT_RADAR)
                    .hint(HINT_GOTO)
                    .hint(HINT_DOCK)
                    .at(port.station, "STATION")
                    .on(EventConfig::OnDocked, [trainer_at(port.station)]),
                Beat::new("In Jobs, hand the rations in.")
                    .say("In Jobs, hand in the rations. The button is at the end of the row.")
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnJobHandedIn, [posted()]),
            ],
            asides: vec![],
            fails: vec![
                port.edge(),
                (
                    "dropped_the_job",
                    (EventConfig::OnJobDropped, vec![posted()]),
                    "You dropped the job. Starting again.",
                ),
            ],
            won: (
                "The station paid you for the delivery. Captain Sade needs an escort for her \
                 freighter, and I gave her your name.",
                "You delivered the rations.",
            ),
        },
    }
}

/// The convoy: a slow friend, two ambushes, and cargo thrown overboard.
pub(super) fn convoy(assets: &BaseContentAssets) -> Chapter {
    const FRIEND: &str = "long_table";
    const SPEED: f32 = 14.0;
    const LIGHTHOUSE: Mark = Mark {
        id: "lighthouse",
        label: "LIGHTHOUSE",
        position: at(-500.0, 150.0, -6_200.0),
        area: Meters(420.0),
    };
    let mut stage = vec![
        Pilot::new(PATROL_PICKET_SHIP_ID, helm(true, true, true, true, false))
            .key(TRAINER_GUN, guns())
            .key("pdc_dorsal", guns())
            .key("torpedo_keel", tube_key())
            .carry(items::PDC_ROUND, 3_000)
            .carry(items::TORPEDO, 8)
            .carry(items::STONE_ORE, 8)
            .spawn(),
        Hull::new(
            FRIEND,
            "Long Table",
            LIGHT_FREIGHTER_SHIP_ID,
            at(260.0, 40.0, -420.0),
        )
        .side(Allegiance::Player)
        .under_way(SPEED)
        .spawn(),
        world(
            "convoy_world",
            "Saltmarsh",
            PlanetType::Temperate,
            51,
            2_000.0,
            100.0,
            at(-4_200.0, -900.0, -8_600.0),
        ),
        field(
            &assets.asteroid_texture,
            "convoy_rock_",
            RockType::Ice,
            44,
            (20.0, 66.0),
            at(-3_600.0, -1_900.0, -7_000.0),
            at(3_600.0, -500.0, 600.0),
        ),
    ];
    stage.extend(light("merchant_convoy", at(0.0, 0.0, -2_500.0), 75.0, DUSK));
    Chapter {
        voice: CAPTAIN_SADE,
        opening: Opening {
            place: "THE SALT ROAD",
            when: "Trading season, week 9",
            note: "Two ships, one of them armed.",
            camera: at(-150.0, 45.0, 190.0),
            talk: vec![
                (
                    CAPTAIN_SADE,
                    "I am Captain Sade of the Long Table. I carry seed for a colony, and my ship \
                     has no guns.",
                ),
                (PLAYER, "What do you need me to do?"),
                (
                    CAPTAIN_SADE,
                    "Raiders attack ships on this route. Stay close and protect my \
                                ship.",
                ),
            ],
        },
        next: Some(MERCHANT_FLAG_ID),
        level: Level {
            id: MERCHANT_CONVOY_ID,
            name: "The Salt Road",
            description: "Match speed with a freighter, defeat two raiders, jettison cargo, and \
                          destroy a ship with torpedoes.",
            lost: "Your ship was destroyed. Starting again.",
            world: void(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Inventory]),
            watches: vec![],
            stage,
            beats: vec![
                Beat::new("Lock the Long Table.")
                    .say(
                        "Point at the Long Table and hold {key:radar_hold} to get a travel lock. \
                          Do not hold {key:combat_stance}.",
                    )
                    .hint(HINT_RADAR)
                    .at(FRIEND, "LONG TABLE")
                    .on(EventConfig::OnTravelLockStart, [trainer_at(FRIEND)]),
                Beat::new("Match speed with the LONG TABLE.")
                    .say(
                        "Hold {key:rcs_modifier} and press {key:autopilot_stop} to match my \
                         speed. Your ship then stays beside me.",
                    )
                    .hint(HINT_RCS)
                    .hint(HINT_STOP)
                    .at(FRIEND, "LONG TABLE")
                    .on(EventConfig::OnMatchComplete, [trainer_at(FRIEND)]),
                Beat::new("Defeat both raiders.")
                    .say(
                        "Two raiders are ahead. Hold {key:combat_stance}, lock one with \
                         {key:radar_hold}, and hold {key:fire}.",
                    )
                    .open(raiders(
                        "ambush",
                        9.0,
                        [
                            drone("raider_1", "Low Tide", at(1_700.0, 300.0, -2_800.0)),
                            drone("raider_2", "High Tide", at(-1_600.0, -200.0, -3_000.0)),
                        ],
                    ))
                    .hint(HINT_AIM)
                    .hint(HINT_RADAR)
                    .hint(HINT_FIRE)
                    .at("raider_1", "LOW TIDE")
                    .at("raider_2", "HIGH TIDE")
                    .on(EventConfig::OnDefeated, [entity("raider_1")])
                    .on(EventConfig::OnDefeated, [entity("raider_2")])
                    .times(2),
                Beat::new("In Inventory, jettison your stone ore.")
                    .say(
                        "Open Inventory, select your stone ore, and press Jettison. Another \
                         raider follows us, and it will stop for the cargo.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnJettisoned,
                        [entity(ID_TRAINER), field_is("item", items::STONE_ORE)],
                    ),
                Beat::new("Lock the toll ship and launch torpedoes.")
                    .say(
                        "Hold {key:combat_stance} and lock the Toll Ship with {key:radar_hold}. \
                         Hold {key:torpedo} to launch. Stay far away, because it is full of \
                         mines.",
                    )
                    .open([Hull::new(
                        "toll_ship",
                        "Toll Ship",
                        FREIGHTER_DERELICT_SHIP_ID,
                        at(-300.0, 200.0, -4_600.0),
                    )
                    .side(Allegiance::Enemy)
                    .turned(Quat::from_rotation_y(1.1))
                    .spawn()])
                    .hint(HINT_AIM)
                    .hint(HINT_RADAR)
                    .hint(HINT_TORPEDO)
                    .at("toll_ship", "TOLL SHIP")
                    .on(EventConfig::OnDestroyed, [entity("toll_ship")]),
                Beat::new("Fly on to the LIGHTHOUSE.")
                    .say(
                        "Fly to the Lighthouse ahead of me. I need to know that the route is \
                          safe.",
                    )
                    .hint(HINT_DRIVE)
                    .reach(&LIGHTHOUSE),
            ],
            asides: vec![],
            fails: vec![(
                "lost_the_friend",
                (EventConfig::OnDestroyed, vec![entity(FRIEND)]),
                "The Long Table was destroyed. Starting again.",
            )],
            won: (
                "We are through. If you buy your own station one day, I will work for you.",
                "You brought the Long Table through.",
            ),
        },
    }
}

/// A flag of one's own: peace, a hired gun, and a station.
pub(super) fn own_flag(_assets: &BaseContentAssets) -> Chapter {
    let port = super::MERCHANT_FLAG;
    let ordered = |order: &str| [entity(port.station), field_is("order", order)];
    let relation = |relation: RelationType| {
        EventActionConfig::SetRelation(SetRelationActionConfig {
            body: port.station.to_string(),
            relation,
        })
    };
    let mut pilot = port.inbound(freighter(), 4_500.0, 0.0);
    pilot.credits = 120_000;
    let mut stage = vec![pilot.spawn()];
    stage.extend(port.light("merchant_flag", -60.0, COLD));
    Chapter {
        voice: CAPTAIN_SADE,
        opening: Opening {
            place: "A STATION FOR SALE",
            when: "Trading season, year 6",
            note: "120,000 credits, and a hostile station.",
            camera: at(160.0, 70.0, 170.0),
            talk: vec![
                (
                    CAPTAIN_SADE,
                    "This station is for sale, and you have enough credits to buy it. Its owners \
                     are hostile to you.",
                ),
                (
                    MARLOW,
                    "You can pay them for a ceasefire. After that you can dock there.",
                ),
            ],
        },
        next: None,
        level: Level {
            id: MERCHANT_FLAG_ID,
            name: "Your own flag",
            description: "Buy a ceasefire, hire a ship, buy a station, and start its production.",
            lost: "Your ship was destroyed. Starting again.",
            world: port.world(&[
                InterfaceFeatureType::Hull,
                InterfaceFeatureType::Inventory,
                InterfaceFeatureType::Ships,
                InterfaceFeatureType::Stations,
                InterfaceFeatureType::Production,
                InterfaceFeatureType::Factions,
            ]),
            watches: vec![],
            stage,
            beats: vec![
                Beat::new("In Factions, buy a ceasefire.")
                    .say(
                        "Press {key:interface_toggle} and open Factions. Select the row that says \
                         Enemy and press Ceasefire. Do not fly closer before that, because their \
                         guns reach 2 kilometers.",
                    )
                    // The station has to stand before its civilization can turn.
                    .open([sequence(
                        "the_grudge",
                        vec![step(3.0, vec![relation(RelationType::Enemy)])],
                    )])
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnCreditsChanged,
                        [entity(ID_TRAINER), field_is("cause", "Ceasefire")],
                    ),
                Beat::new("Dock with the station.")
                    .from(
                        MARLOW,
                        "Lock the station with {key:radar_hold}, press {key:autopilot_goto}, and \
                         dock with {key:dock}. They are neutral now and will not shoot.",
                    )
                    .hint(HINT_RADAR)
                    .hint(HINT_GOTO)
                    .hint(HINT_DOCK)
                    .at(port.station, "STATION")
                    .on(EventConfig::OnDocked, [trainer_at(port.station)])
                    .close([relation(RelationType::Ally)]),
                Beat::new("In Ships, hire a ship.")
                    .say(
                        "Open Ships and select a ship that is For hire. Press Hire, then the \
                         check mark.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnEscortHired, [entity(ID_TRAINER)]),
                Beat::new("In Stations, buy this station.")
                    .say(
                        "Open Stations and press Buy station, then Confirm. This costs most of \
                         your credits.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnStationBought, [entity(ID_TRAINER)]),
                Beat::new("Put credits in the station's balance.")
                    .from(
                        MARLOW,
                        "Type an amount and press In to give the station credits. It pays its \
                         crew and its recipes from its own balance.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnStationOrder, ordered("Transfer")),
                Beat::new("In Production, pick a recipe for a slot.")
                    .from(
                        MARLOW,
                        "Open Production, select a slot of this station, and choose a recipe. The \
                         station then makes that item for you.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnStationOrder, ordered("Make")),
                Beat::new("Undock from the station.")
                    .say("Press {key:dock} to undock. The station keeps working without you.")
                    .hint(HINT_DOCK)
                    .on(EventConfig::OnUndocked, [trainer_at(port.station)]),
                Beat::new("In Ships, order your hired ship to Hold.")
                    .say(
                        "Open Ships, select the ship you hired, and press Hold. It then stays \
                         here and guards the station.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnFleetOrder, [field_is("order", "Hold")]),
            ],
            asides: vec![],
            fails: vec![port.edge()],
            won: (
                "You own a station, and a hired ship guards it.",
                "You bought your first station.",
            ),
        },
    }
}
