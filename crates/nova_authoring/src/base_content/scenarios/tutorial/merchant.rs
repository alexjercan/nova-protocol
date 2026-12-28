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
                    "So you bought my old freighter. Marlow, retired. I throw in some advice for \
                     free, because the ship was not worth what you paid.",
                ),
                (PLAYER, "You said it was a good ship."),
                (MARLOW, "I said it was a ship. Come on, there is money to make."),
            ],
        },
        next: Some(MERCHANT_CONVOY_ID),
        level: Level {
            id: MERCHANT_CARGO_ID,
            name: "First cargo",
            description: "Sell, buy, deliver, and fly your first orbit with an old freighter.",
            lost: "The freighter is lost. Marlow knows another one.",
            world: port.world(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Inventory, InterfaceFeatureType::Jobs]),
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
                    "A port is right beside you. Lock the station, slide over with RCS, and press \
                     DOCK when the crosses are green.",
                )
                .close([
                    EventActionConfig::PostJob(PostJobActionConfig {
                        // Under `OnDocked` the subject is the hull docked with.
                        station: "$id".to_string(),
                        key: KEY.to_string(),
                        item: items::RATIONS.into(),
                        count: 20,
                        reward_cr: 2_500,
                    }),
                ]),
                Beat::new("In Inventory, sell your iron plates.")
                    .say(
                        "I left iron plates aboard. Open Inventory, pick them, look at the total, \
                         and press Sell.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnTraded,
                        [entity(port.station), field_is("trade", "Sell")],
                    ),
                Beat::new("Buy anything on the station's side.")
                    .say(
                        "Never fly empty. Pick something on their side and press Buy. Prices differ \
                         from station to station, and the difference is your bread.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnTraded,
                        [entity(port.station), field_is("trade", "Buy")],
                    ),
                Beat::new("In Jobs, accept the job for rations.")
                    .say(
                        "They also need 20 rations for supper. Open Jobs and press the check at the \
                         end of the row.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnJobAccepted, [posted()]),
                Beat::new("Let go, lock MARLOW'S REST and use GOTO.")
                    .say(
                        "I know where rations are, but first I show you something. Let go of the \
                         station, lock the small moon out there, and press GOTO.",
                    )
                    .hint(HINT_DOCK)
                    .hint(HINT_RADAR)
                    .hint(HINT_GOTO)
                    .at(MOON, "MARLOW'S REST")
                    .on(EventConfig::OnGotoComplete, [trainer_at(MOON)]),
                Beat::new("Press ORBIT now.")
                    .say("It pulls you down. Press ORBIT, quickly, and look out of the window.")
                    .hint(HINT_ORBIT)
                    .at(MOON, "MARLOW'S REST")
                    .on(EventConfig::OnOrbitStable, [trainer_at(MOON)]),
                Beat::new("Dock with the Supply Barge.")
                    .say(
                        "Named after me. I paid for it. An orbit is free, and nobody finds you \
                         there. Now to work: lock the Supply Barge, GOTO, and dock with it.",
                    )
                    .hint(HINT_RADAR)
                    .hint(HINT_GOTO)
                    .hint(HINT_DOCK)
                    .at(DEPOT, "SUPPLY BARGE")
                    .on(EventConfig::OnDocked, [trainer_at(DEPOT)]),
                Beat::new("In Inventory, take 20 rations.")
                    .say(
                        "It is mine, and nobody is aboard, so nobody asks for money. Open \
                         Inventory, pick the rations, set the amount to 20, and press Take.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnUpdate, [number_greater_than(RATIONS, 19.5)]),
                Beat::new("Go back and dock with the station.")
                    .say("Supper is waiting. Lock the station, use GOTO, and dock.")
                    .hint(HINT_RADAR)
                    .hint(HINT_GOTO)
                    .hint(HINT_DOCK)
                    .at(port.station, "STATION")
                    .on(EventConfig::OnDocked, [trainer_at(port.station)]),
                Beat::new("In Jobs, hand the rations in.")
                    .say("Open Jobs and press Hand in, at the end of the row.")
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnJobHandedIn, [posted()]),
            ],
            asides: vec![],
            fails: vec![
                port.edge(),
                (
                    "dropped_the_job",
                    (EventConfig::OnJobDropped, vec![posted()]),
                    "You dropped the job. Starting the chapter again.",
                ),
            ],
            won: (
                "Paid. You are a trader now. A captain called Sade looks for somebody with a gun \
                 and a good heart. I told her you have one of the two.",
                "First cargo delivered.",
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
                    "Captain Sade, of the Long Table. I carry seed for a whole colony, and I carry \
                     no guns. That is your half of the deal.",
                ),
                (PLAYER, "What waits on the road?"),
                (CAPTAIN_SADE, "People who like seed. Stay with me."),
            ],
        },
        next: Some(MERCHANT_FLAG_ID),
        level: Level {
            id: MERCHANT_CONVOY_ID,
            name: "The Salt Road",
            description: "Escort an unarmed freighter through two ambushes.",
            lost: "Your ship is lost. Starting the chapter again.",
            world: void(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Inventory]),
            watches: vec![],
            stage,
            beats: vec![
                Beat::new("Lock the Long Table.")
                    .say("I do not stop for anybody. Hold RADAR on me with your weapons lowered.")
                    .hint(HINT_RADAR)
                    .at(FRIEND, "LONG TABLE")
                    .on(EventConfig::OnTravelLockStart, [trainer_at(FRIEND)]),
                Beat::new("Match speed: hold RCS and give the STOP order.")
                    .say(
                        "Now hold RCS and give the STOP order. Your ship takes my speed and stays \
                         beside me.",
                    )
                    .hint(HINT_RCS)
                    .hint(HINT_STOP)
                    .at(FRIEND, "LONG TABLE")
                    .on(EventConfig::OnMatchComplete, [trainer_at(FRIEND)]),
                Beat::new("Defeat both raiders.")
                    .say(
                        "Nice and close. Oh no. Two of them, and they pretend to be asleep. Raise \
                         your weapons, lock one, and keep them off me.",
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
                        "A third one follows us and wants cargo, not a fight. So give it cargo. \
                         Open Inventory, pick your stone ore, and press Jettison.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnJettisoned,
                        [entity(ID_TRAINER), field_is("item", items::STONE_ORE)],
                    ),
                Beat::new("Lock the toll ship and launch torpedoes.")
                    .say(
                        "It stopped for plain stone. I love this road. Now the toll ship, \
                         ahead of us. Nobody has flown it for years, but it is full of mines. Red \
                         lock, then hold the launch key, from far away.",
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
                    .say("The road is open. Go ahead of me to the lighthouse and see that it is safe.")
                    .hint(HINT_DRIVE)
                    .reach(&LIGHTHOUSE),
            ],
            asides: vec![],
            fails: vec![(
                "lost_the_friend",
                (EventConfig::OnDestroyed, vec![entity(FRIEND)]),
                "The Long Table is lost, and the seed with it. Stay close to her.",
            )],
            won: (
                "We are through. You could do this for others, with your own ships and your own \
                 flag. Think about it. I would work for you.",
                "The seed arrives.",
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
            note: "All our savings, and a grudge.",
            camera: at(160.0, 70.0, 170.0),
            talk: vec![
                (
                    CAPTAIN_SADE,
                    "There it is. Good docks, good crew, and owners who want to sell. There is one \
                     problem. They hate you.",
                ),
                (
                    MARLOW,
                    "That is my fault. I sold them a ship once. Do not worry, they take money like \
                     everybody.",
                ),
            ],
        },
        next: None,
        level: Level {
            id: MERCHANT_FLAG_ID,
            name: "Your own flag",
            description: "Buy a peace, hire a ship, and take over a station.",
            lost: "They shot you down. Buy the ceasefire first, and do not hit their ships.",
            world: port.world(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Inventory, InterfaceFeatureType::Ships, InterfaceFeatureType::Stations, InterfaceFeatureType::Production, InterfaceFeatureType::Factions]),
            watches: vec![],
            stage,
            beats: vec![
                Beat::new("In Factions, buy a ceasefire.")
                    .say(
                        "Stop here: their guns reach 2 kilometers. Open Factions and pick the row \
                         that says Enemy. Press Ceasefire, and they are neutral again.",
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
                Beat::new("Fly in and DOCK with the station.")
                    .from(
                        MARLOW,
                        "See? Friends again, almost. Lock the station, use GOTO, and dock at a \
                         free port. Smile.",
                    )
                    .hint(HINT_RADAR)
                    .hint(HINT_GOTO)
                    .hint(HINT_DOCK)
                    .at(port.station, "STATION")
                    .on(EventConfig::OnDocked, [trainer_at(port.station)])
                    .close([relation(RelationType::Ally)]),
                Beat::new("In Ships, hire a ship.")
                    .say(
                        "I talked to their captains, and they like you better now. Open Ships, pick \
                         a row marked For hire, press Hire, and then the check.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnEscortHired, [entity(ID_TRAINER)]),
                Beat::new("In Stations, buy this station.")
                    .say(
                        "A fleet of two. Now the big one, and it takes most of our savings. Open \
                         Stations, press Buy station, and then Confirm.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnStationBought, [entity(ID_TRAINER)]),
                Beat::new("Put credits in the station's balance.")
                    .from(
                        MARLOW,
                        "It is yours, and so are its bills. A station pays its own crew and its own \
                         recipes. Type an amount and press In.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnStationOrder, ordered("Transfer")),
                Beat::new("In Production, pick a recipe for a slot.")
                    .from(
                        MARLOW,
                        "Money that sleeps is sad money. Open Production, pick a slot of this \
                         station, and give it something to make.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnStationOrder, ordered("Make")),
                Beat::new("Press DOCK to let go.")
                    .say("It runs without you now. Let go, and let us see your fleet fly.")
                    .hint(HINT_DOCK)
                    .on(EventConfig::OnUndocked, [trainer_at(port.station)]),
                Beat::new("In Ships, order your hired ship to Hold.")
                    .say(
                        "Open Ships and pick the ship you hired. Hold makes it wait here and guard \
                         your new home.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnFleetOrder, [field_is("order", "Hold")]),
            ],
            asides: vec![],
            fails: vec![port.edge()],
            won: (
                "A station, a warship, and a flag. Marlow is crying. He says it is dust. Where do \
                 we go next, boss?",
                "You fly your own flag.",
            ),
        },
    }
}
