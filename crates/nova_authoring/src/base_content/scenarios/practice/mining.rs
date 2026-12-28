//! The practice levels of MINING: cut a rock, pick up what comes out, and
//! find the rock with the right ore in it.

use super::*;
use crate::base_content::{
    items,
    scenarios::{
        staging::{level::void, stage::*},
        tutorial::range::ID_TRAINER,
        HINT_RCS, HINT_STOP,
    },
    ships::*,
    BaseContentAssets,
};

/// Hold the beam on one iron rock.
pub(crate) const PRACTICE_CUT_ID: &str = "base/practice_cut";
/// Bring in the cargo of an ore barge that breaks up.
pub(crate) const PRACTICE_PICKUP_ID: &str = "base/practice_pickup";
/// Fill an order of two ores out of four rocks.
pub(crate) const PRACTICE_ORES_ID: &str = "base/practice_ores";

/// What a miner has: the thrusters, STOP and the small jets.
const MINER: ShipCapabilities = ShipCapabilities {
    stop_enabled: true,
    rcs_enabled: true,
    ..NO_VERBS
};

pub(super) fn levels(assets: &BaseContentAssets) -> Vec<Practice> {
    vec![cut(assets), pickup(assets), ores(assets)]
}

/// "Cutting ore": one iron rock, close by.
fn cut(assets: &BaseContentAssets) -> Practice {
    let mut stage = vec![
        Pilot::new(MINING_TUG_SHIP_ID, MINER).spawn(),
        rock(
            &assets.asteroid_texture,
            "vein",
            RockType::Metal,
            220.0,
            17,
            at(20.0, 10.0, -460.0),
        ),
        world(
            "cut_world",
            "Slag",
            PlanetType::BarrenRock,
            44,
            1_500.0,
            100.0,
            at(-2_800.0, -500.0, -5_600.0),
        ),
    ];
    stage.extend(light("practice_cut", at(0.0, 0.0, -400.0), -30.0, DUSK));

    Practice {
        id: PRACTICE_CUT_ID,
        name: "Cutting ore",
        description: "Bring a mining tug close to a rock and hold the beam on it.",
        lost: "Your tug was destroyed. Starting again.",
        won: "Cutting lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_STOP, HINT_RCS, HINT_MINE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "vein",
                radius: 560.0,
                height: 180.0,
                from: 30.0,
                sweep: 100.0,
            },
            says: vec![
                "Welcome Cadet, that rock is full of iron. In this drill you will learn how to get \
                 it out.",
            ],
        },
        steps: vec![
            Step::new("Get close and cut the rock.")
                .say(
                    "Fly up to it, slowly. Under 100 meters, point your nose at the rock and hold \
                     {key:mine}",
                )
                .hint(HINT_DRIVE)
                .hint(HINT_MINE)
                .at("vein", "IRON")
                .on(EventConfig::OnMined, [entity_pair("vein", ID_TRAINER)])
                .then(
                    "There it goes! The beam doesn't aim, you do. Where the nose points, it cuts.",
                ),
            Step::new("Cut five pieces of ore.")
                .say("Keep holding it and move your nose over the rock. Give me five pieces.")
                .hint(HINT_MINE)
                .on(EventConfig::OnMined, [entity_pair("vein", ID_TRAINER)])
                .times(5),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some("Look at that hole! You were born for this, Cadet.")),
    }
}

/// The three pieces of the barge in "Picking up": id, ore, place, turn.
///
/// Three small wrecks and not one big one: a wreck packs its cargo into as few
/// canisters as it can, and the hold of the tug must take all of it. Each
/// carries an ore of its own, so the ore in the hold tells which canisters are
/// in. Nothing else in the level gives these ores.
const BARGE: [(&str, &str, Meters3, f32); 3] = [
    ("penny_bow", items::IRON_ORE, at(10.0, 30.0, -400.0), 0.4),
    ("penny_hold", items::CARBON_ORE, at(75.0, 5.0, -450.0), 1.5),
    (
        "penny_tail",
        items::STONE_ORE,
        at(-60.0, -10.0, -460.0),
        2.6,
    ),
];

/// The variables that hold how much of each [`BARGE`] ore is in the tug.
const BARGE_ORE_HELD: [&str; 3] = ["iron_held", "carbon_held", "stone_held"];

/// "Picking up": an ore barge in three pieces, and its cargo.
fn pickup(assets: &BaseContentAssets) -> Practice {
    let mut stage = vec![
        Pilot::new(MINING_TUG_SHIP_ID, MINER).spawn(),
        field(
            &assets.asteroid_texture,
            "pickup_rock_",
            RockType::Ice,
            30,
            (16.0, 52.0),
            at(-2_400.0, -1_400.0, -4_400.0),
            at(2_400.0, 1_400.0, -1_400.0),
        ),
    ];
    stage.extend(BARGE.map(|(id, ore, place, turn)| {
        Hull::new(id, "Lucky Penny", DEBRIS_PLATE_SHIP_ID, place)
            .turned(Quat::from_euler(EulerRot::YXZ, turn, turn * 0.7, 0.3))
            .carry(ore, 10)
            .spawn()
    }));
    stage.extend(light("practice_pickup", at(0.0, 0.0, -400.0), 45.0, COLD));

    Practice {
        id: PRACTICE_PICKUP_ID,
        name: "Picking up",
        description: "An ore barge breaks up ahead of you. Collect what it leaves.",
        lost: "Your tug was destroyed. Starting again.",
        won: "Pickup lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_ROLL, HINT_STOP, HINT_RCS],
        watches: BARGE_ORE_HELD
            .into_iter()
            .zip(BARGE)
            .map(|(variable, (_, ore, ..))| watch(variable, EntityProperty::Items(ore.into())))
            .collect(),
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 170.0,
                height: 110.0,
                from: 200.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome Cadet, see the door on top of your tug? That's the cargo intake. It eats \
                 canisters.",
            ],
        },
        steps: vec![
            Step::new("Turn your cargo door to a canister.")
                .say(
                    "And there goes the Lucky Penny. Not so lucky. Get close to a canister and \
                     turn the top of your ship to it.",
                )
                .hint(HINT_DRIVE)
                .hint(HINT_ROLL)
                .open(BARGE.map(|(id, ..)| {
                    EventActionConfig::DestroyShip(DestroyShipActionConfig { id: id.to_string() })
                }))
                .on(EventConfig::OnPickedUp, [entity(ID_TRAINER)])
                .then("Gulp. From 120 meters and closer, the door pulls it in all by itself."),
            Step::new("Bring in two more.")
                .say("Two more, please. Small moves, or you push them around.")
                .hint(HINT_RCS)
                // Not counted from `OnPickedUp`: it fires for each kind of item
                // in a canister, and a canister pulled in while the last line
                // is still up would be missed for good.
                .on(
                    EventConfig::OnUpdate,
                    BARGE_ORE_HELD.map(|held| when(&format!("{held} > 0"))),
                ),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Nice catch. Your own ore comes out in canisters too, so now you can take it home.",
        )),
    }
}

/// "What's in a rock": four rocks and an order for two of them.
fn ores(assets: &BaseContentAssets) -> Practice {
    let lode = |id: &str, kind: RockType, reach: f32, seed: u32, position: Meters3| {
        rock(&assets.asteroid_texture, id, kind, reach, seed, position)
    };
    let mut stage = vec![
        Pilot::new(MINING_TUG_SHIP_ID, MINER).spawn(),
        lode("iron", RockType::Metal, 170.0, 5, at(-420.0, 40.0, -420.0)),
        lode("ice", RockType::Ice, 180.0, 31, at(-130.0, -60.0, -760.0)),
        lode("stone", RockType::Stone, 170.0, 12, at(250.0, 60.0, -760.0)),
        lode(
            "carbon",
            RockType::Carbon,
            180.0,
            23,
            at(520.0, -30.0, -400.0),
        ),
        world(
            "ores_world",
            "Mosaic",
            PlanetType::Greenhouse,
            63,
            1_700.0,
            100.0,
            at(1_800.0, 1_900.0, -6_000.0),
        ),
    ];
    stage.extend(light("practice_ores", at(0.0, 0.0, -500.0), 10.0, NOON));

    let cut = |task: &'static str, id: &'static str| {
        Step::new(task)
            .hint(HINT_MINE)
            .on(EventConfig::OnMined, [entity_pair(id, ID_TRAINER)])
            .times(2)
    };
    let wrong = |handler, step, id: &str, words| {
        nudge(
            handler,
            step,
            (EventConfig::OnMined, vec![entity_pair(id, ID_TRAINER)]),
            words,
        )
    };
    Practice {
        id: PRACTICE_ORES_ID,
        name: "What's in a rock",
        description: "Find the ice and the carbon among four rocks.",
        lost: "Your tug was destroyed. Starting again.",
        won: "Ore lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_STOP, HINT_RCS, HINT_MINE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "ice",
                radius: 1_300.0,
                height: 420.0,
                from: -30.0,
                sweep: 60.0,
            },
            says: vec![
                "Welcome Cadet, four rocks, four kinds of ore. The cook needs water and the \
                 workshop needs carbon.",
            ],
        },
        steps: vec![
            cut("Cut two pieces of ice.", "ice")
                .say("Water first. Ice is the pale blue rock. Cut two pieces out of it."),
            cut("Cut two pieces of carbon.", "carbon")
                .say("Now carbon. That's the black one, hard to miss and hard to see."),
        ],
        asides: vec![
            wrong(
                "not_ice_iron",
                1,
                "iron",
                "That's iron. The cook can't make tea with iron.",
            ),
            wrong(
                "not_ice_stone",
                1,
                "stone",
                "That's just stone. Look for the pale blue one.",
            ),
            wrong(
                "not_ice_carbon",
                1,
                "carbon",
                "That's the carbon already. Water first, please.",
            ),
            wrong(
                "not_carbon_iron",
                2,
                "iron",
                "That's iron. Carbon is the black one.",
            ),
            wrong(
                "not_carbon_stone",
                2,
                "stone",
                "That's just stone. Carbon is the black one.",
            ),
        ],
        fails: vec![],
        endings: Ending::plain(Some(
            "Tea for everyone! Know your rocks, and you never fly home with the wrong ore.",
        )),
    }
}
