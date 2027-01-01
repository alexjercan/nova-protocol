//! The practice levels of INVENTORY, CRAFTING AND TRADING: what goes over
//! board, what comes aboard, what it is worth, and what it can be made into.

use super::*;
use crate::base_content::{
    items,
    scenarios::{
        staging::{cast::trainer_at, level::void, stage::*, world::MARKET},
        HINT_DOCK, HINT_RADAR, HINT_RCS, HINT_STOP,
    },
    ships::*,
    BaseContentAssets,
};

/// Drop the stone and keep the cake.
pub(crate) const PRACTICE_JETTISON_ID: &str = "base/practice_jettison";
/// Take the cargo of a wreck.
pub(crate) const PRACTICE_LOOT_ID: &str = "base/practice_loot";
/// Take the wreck itself.
pub(crate) const PRACTICE_STRIP_ID: &str = "base/practice_strip";
/// Sell a cargo and buy another with the money.
pub(crate) const PRACTICE_MARKET_ID: &str = "base/practice_market";
/// Turn raw ice and ore into a medkit.
pub(crate) const PRACTICE_CRAFT_ID: &str = "base/practice_craft";

pub(super) fn levels(assets: &BaseContentAssets) -> Vec<Practice> {
    vec![
        jettison(assets),
        loot(assets),
        strip(assets),
        market(),
        craft(assets),
    ]
}

/// The verbs of a ship that docks with what stands beside it.
const DOCKER: ShipCapabilities = ShipCapabilities {
    stop_enabled: true,
    lock_enabled: true,
    rcs_enabled: true,
    dock_enabled: true,
    ..NO_VERBS
};

/// The key row of a level that starts with a dock.
const DOCKER_KEYS: &[&str] = &[
    HINT_INTERFACE,
    HINT_LOOK,
    HINT_DRIVE,
    HINT_ROLL,
    HINT_STOP,
    HINT_RCS,
    HINT_RADAR,
    HINT_DOCK,
];

/// A derelict on the port side of a freighter at the origin, turned round so
/// that the two collars face each other over 40 m.
fn beside(id: &'static str, name: &'static str) -> Hull {
    Hull::new(id, name, FREIGHTER_DERELICT_SHIP_ID, at(-90.0, 0.0, -40.0))
        .turned(Quat::from_rotation_y(std::f32::consts::PI))
        .derelict()
}

/// "Jettison": jettison stone ore while keeping rations.
fn jettison(assets: &BaseContentAssets) -> Practice {
    let mut stage = vec![
        Pilot::new(LIGHT_FREIGHTER_SHIP_ID, NO_VERBS)
            .carry(items::STONE_ORE, 40)
            .carry(items::RATIONS, 12)
            .spawn(),
        training_station(STATION, "Training Station", at(520.0, 80.0, -900.0)),
        world(
            "jettison_world",
            "Frosting",
            PlanetType::IceWorld,
            72,
            1_900.0,
            100.0,
            at(-2_200.0, 1_300.0, -5_800.0),
        ),
        field(
            &assets.asteroid_texture,
            "jettison_rock_",
            RockType::Stone,
            24,
            (14.0, 40.0),
            at(-2_000.0, -1_500.0, -3_600.0),
            at(2_600.0, -500.0, -1_400.0),
        ),
    ];
    stage.extend(light(
        "practice_jettison",
        at(0.0, 0.0, -500.0),
        -70.0,
        NOON,
    ));
    Practice {
        id: PRACTICE_JETTISON_ID,
        name: "Jettison",
        description: "Jettison stone ore from your cargo hold while keeping your rations.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Jettison lesson complete.",
        world: void(&[InterfaceFeatureType::Inventory]),
        keys: &[HINT_INTERFACE, HINT_LOOK],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 190.0,
                height: 70.0,
                from: 60.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to jettison cargo from your \
                 ship.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Open the interface.")
                .say(
                    "Your cargo hold has 40 stone ore and 12 rations. Press \
                     {key:interface_toggle} to open the interface.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnInterfaceOpened, []),
            Step::new("In Inventory, jettison the stone. Keep the rations.")
                .say(
                    "Open Inventory and select the stone ore. Press Max to select all of it, then \
                     press Jettison. Keep the rations.",
                )
                .hint(HINT_INTERFACE)
                .on(
                    EventConfig::OnJettisoned,
                    [entity(ID_TRAINER), field_is("item", items::STONE_ORE)],
                )
                .then("The stone ore is out of your hold."),
        ],
        asides: vec![],
        fails: vec![(
            "threw_the_lunch",
            (
                EventConfig::OnJettisoned,
                vec![entity(ID_TRAINER), field_is("item", items::RATIONS)],
            ),
            "You jettisoned the rations. Read the item name first and jettison only the stone ore.",
        )],
        endings: Ending::plain(Some(
            "Good work, Cadet. Your cargo hold is lighter and you kept the rations.",
        )),
    }
}

/// "Looting a wreck": what a dead freighter still has aboard.
fn loot(assets: &BaseContentAssets) -> Practice {
    const WRECK: &str = "forgotten_sock";
    const FOOD: &str = "food";
    let mut stage = vec![
        Pilot::new(LIGHT_FREIGHTER_SHIP_ID, DOCKER).spawn(),
        beside(WRECK, "Forgotten Sock")
            .carry(items::CIRCUIT, 6)
            .carry(items::RATIONS, 20)
            .carry(items::WATER, 8)
            .spawn(),
        world(
            "loot_world",
            "Pale",
            PlanetType::BarrenRock,
            19,
            1_600.0,
            100.0,
            at(1_800.0, 1_400.0, -5_400.0),
        ),
        field(
            &assets.asteroid_texture,
            "loot_rock_",
            RockType::Ice,
            24,
            (12.0, 38.0),
            at(-2_800.0, -1_400.0, -4_000.0),
            at(900.0, 1_400.0, -1_800.0),
        ),
    ];
    stage.extend(light("practice_loot", at(-50.0, 0.0, 0.0), -130.0, COLD));
    Practice {
        id: PRACTICE_LOOT_ID,
        name: "Looting a wreck",
        description: "Dock with a derelict freighter and transfer its cargo to your ship.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Loot lesson complete.",
        world: void(&[InterfaceFeatureType::Inventory]),
        keys: DOCKER_KEYS,
        watches: vec![watch(FOOD, EntityProperty::Items(items::RATIONS.into()))],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: WRECK,
                radius: 230.0,
                height: 80.0,
                from: 145.0,
                sweep: 36.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to loot cargo from a wreck.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("DOCK with the Forgotten Sock.")
                .say("The derelict freighter Forgotten Sock is on your left. Lock it, move over, and dock.")
                .hint(HINT_RADAR)
                .hint(HINT_RCS)
                .hint(HINT_DOCK)
                .at(WRECK, "FORGOTTEN SOCK")
                .on(EventConfig::OnDocked, [trainer_at(WRECK)]),
            Step::new("In Inventory, take the circuits.")
                .say(
                    "Press {key:interface_toggle} and open Inventory. You can see the wreck's \
                     cargo beside yours. Select the circuits and press Take.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnTaken, [field_is("item", items::CIRCUIT)])
                .then("Good. Now take the rations as well."),
            Step::new("Take the rations too.")
                .say("Select the rations and press Take, or press Take all to transfer everything.")
                .hint(HINT_INTERFACE)
                // Take all in the step before took them too, so the cargo is
                // the proof, not the press.
                .once_true(&format!("{FOOD} > 19.5")),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Good work, Cadet. You cleared the wreck's cargo hold.",
        )),
    }
}

/// "Taking a wreck apart": an empty hull is still worth its own parts.
fn strip(assets: &BaseContentAssets) -> Practice {
    const WRECK: &str = "bare_bones";
    let mut stage = vec![
        Pilot::new(LIGHT_FREIGHTER_SHIP_ID, DOCKER).spawn(),
        beside(WRECK, "Bare Bones").spawn(),
        rock(
            &assets.asteroid_texture,
            "strip_rock",
            RockType::Metal,
            380.0,
            88,
            at(330.0, -120.0, -520.0),
        ),
        field(
            &assets.asteroid_texture,
            "strip_belt_",
            RockType::Metal,
            40,
            (14.0, 50.0),
            at(-2_600.0, -900.0, -4_600.0),
            at(2_600.0, 900.0, -1_500.0),
        ),
    ];
    stage.extend(light("practice_strip", at(-50.0, 0.0, 0.0), 35.0, DUSK));
    Practice {
        id: PRACTICE_STRIP_ID,
        name: "Taking a wreck apart",
        description: "Dock with an empty wreck and strip sections from its hull.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Strip lesson complete.",
        world: void(&[InterfaceFeatureType::Inventory, InterfaceFeatureType::Strip]),
        keys: DOCKER_KEYS,
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: WRECK,
                radius: 330.0,
                height: 92.0,
                from: -10.0,
                sweep: 18.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to strip parts from a wreck.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("DOCK with the Bare Bones.")
                .say("Lock the derelict Bare Bones, move over, and dock.")
                .hint(HINT_RADAR)
                .hint(HINT_RCS)
                .hint(HINT_DOCK)
                .at(WRECK, "BARE BONES")
                .on(EventConfig::OnDocked, [trainer_at(WRECK)]),
            Step::new("In Inventory, press Strip and get five sections.")
                .say(
                    "Open Inventory and press Strip. Stay docked while your crew removes five \
                     sections from the wreck.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnStripped, [entity(ID_TRAINER)])
                .times(5),
        ],
        asides: vec![nudge(
            "left_the_strip",
            2,
            (EventConfig::OnUndocked, vec![trainer_at(WRECK)]),
            "You undocked, so stripping stopped. Dock again and press Strip to continue.",
        )],
        fails: vec![],
        endings: Ending::plain(Some(
            "Good work, Cadet. You stripped five sections from the wreck.",
        )),
    }
}

/// "Buying and selling": an empty purse, so the sale comes first.
fn market() -> Practice {
    let freighter = Pilot::new(LIGHT_FREIGHTER_SHIP_ID, DOCKER).carry(items::IRON_PLATE, 30);
    let mut stage = vec![MARKET.moored(freighter).spawn()];
    stage.extend(MARKET.light("practice_market", 55.0, DUSK));
    let traded = |way: &str| [entity(MARKET.station), field_is("trade", way)];
    Practice {
        id: PRACTICE_MARKET_ID,
        name: "Buying and selling",
        description: "Dock at a station, sell your iron plates, and buy an item.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Trade lesson complete.",
        world: MARKET.world(&[InterfaceFeatureType::Inventory]),
        keys: DOCKER_KEYS,
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 200.0,
                height: 60.0,
                from: 40.0,
                sweep: 100.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to trade at a station.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("DOCK with the station.")
                .say("You carry 30 iron plates and have zero credits. Dock at the free port next to you.")
                .hint(HINT_RADAR)
                .hint(HINT_RCS)
                .hint(HINT_DOCK)
                .at(MARKET.station, "STATION")
                .on(EventConfig::OnDocked, [trainer_at(MARKET.station)]),
            Step::new("In Inventory, sell iron plates.")
                .say(
                    "Open Inventory and select your iron plates. Choose how many to sell and \
                     press Sell.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnTraded, traded("Sell"))
                .then("Good. You now have credits to spend."),
            Step::new("Buy something from the station.")
                .say("Select any item on the station's side and press Buy.")
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnTraded, traded("Buy")),
        ],
        asides: vec![],
        fails: vec![MARKET.edge()],
        endings: Ending::plain(Some(
            "Good work, Cadet. You can now buy and sell goods at any station.",
        )),
    }
}

/// "Making things": raw cargo, no station, and somebody who needs a medkit.
fn craft(assets: &BaseContentAssets) -> Practice {
    let mut stage = vec![
        Pilot::new(MINING_TUG_SHIP_ID, NO_VERBS)
            .carry(items::WATER_ICE, 6)
            .carry(items::CARBON_ORE, 6)
            .spawn(),
        rock(
            &assets.asteroid_texture,
            "craft_rock",
            RockType::Metal,
            640.0,
            5,
            at(-420.0, -160.0, -900.0),
        ),
        world(
            "craft_world",
            "Copper",
            PlanetType::DustWorld,
            3,
            1_700.0,
            100.0,
            at(2_300.0, 900.0, -5_200.0),
        ),
        field(
            &assets.asteroid_texture,
            "craft_belt_",
            RockType::Metal,
            40,
            (14.0, 48.0),
            at(-2_800.0, -1_100.0, -4_800.0),
            at(2_800.0, 700.0, -1_800.0),
        ),
    ];
    stage.extend(light("practice_craft", at(0.0, 0.0, -500.0), -15.0, NOON));
    Practice {
        id: PRACTICE_CRAFT_ID,
        name: "Making things",
        description: "Craft a medkit from water ice and carbon ore in your cargo hold.",
        lost: "Your tug was destroyed. Starting again.",
        won: "Crafting lesson complete.",
        world: void(&[InterfaceFeatureType::Inventory, InterfaceFeatureType::Craft]),
        keys: &[HINT_INTERFACE, HINT_LOOK],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 170.0,
                height: 50.0,
                from: 190.0,
                sweep: 120.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to craft items on your ship.",
            ],
            during: vec![],
        },
        steps: vec![Step::new("In Inventory, open Craft and make a medkit.")
            .say(
                "You have water ice and carbon ore in your hold. Open Inventory, switch to Craft, \
                 select the medkit, and press Craft.",
            )
            .hint(HINT_INTERFACE)
            .on(
                EventConfig::OnCrafted,
                [entity(ID_TRAINER), field_is("recipe", "base/medkit")],
            )
            .then(
                "The crafter built the intermediate parts automatically and finished the medkit.",
            )],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Good work, Cadet. You can craft supplies anywhere as long as you have the materials.",
        )),
    }
}
