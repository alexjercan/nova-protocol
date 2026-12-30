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
/// Collect three loose canisters.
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

/// Counts every piece cut since the level started.
const PIECES: &str = "pieces";

/// "Mining ore": one iron rock, close by.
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
    stage.push(set_number(PIECES, 0.0));
    stage.extend(light("practice_cut", at(0.0, 0.0, -400.0), -30.0, DUSK));

    Practice {
        id: PRACTICE_CUT_ID,
        name: "Mining ore",
        description: "Bring a mining tug close to a rock and hold the beam on it.",
        lost: "Your tug was destroyed. Starting again.",
        won: "Mining lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_STOP, HINT_RCS, HINT_MINE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "vein",
                radius: 920.0,
                height: 155.0,
                from: -22.0,
                sweep: 9.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to use the mining drill.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Mine the asteroid.")
                .say("Fly close to the asteroid, turn the ship to face it, and hold {key:mine}.")
                .hint(HINT_DRIVE)
                .hint(HINT_MINE)
                .at("vein", "IRON")
                .on(EventConfig::OnMined, [entity_pair("vein", ID_TRAINER)]),
            Step::new("Mine five pieces of ore.")
                .say("Good. Keep mining and give me five pieces.")
                .hint(HINT_MINE)
                .once_true(&format!("{PIECES} > 4.5")),
        ],
        asides: vec![
            always(
                EventConfig::OnMined,
                vec![entity_pair("vein", ID_TRAINER)],
                vec![increment_variable(PIECES)],
            ),
            nudge(
                "missed_the_rock",
                1,
                (EventConfig::OnMiningMissed, vec![entity(ID_TRAINER)]),
                "The beam does not reach the asteroid. Turn the front of your ship to the \
                 asteroid and fly closer.",
            ),
        ],
        fails: vec![],
        endings: Ending::plain(Some("Look at that hole. Good work, Cadet.")),
    }
}

/// The canisters in "Picking up": ore and place. Each holds an ore of its own,
/// so the ore in the hold tells which canisters are in. Nothing else in the
/// level gives these ores. They are far enough apart that the cargo intake
/// cannot pull in two from one place.
const CANISTERS: [(&str, Meters3); 3] = [
    (items::IRON_ORE, at(0.0, 40.0, -200.0)),
    (items::CARBON_ORE, at(190.0, 20.0, -330.0)),
    (items::STONE_ORE, at(-190.0, -10.0, -340.0)),
];

/// The variables that hold how much of each [`CANISTERS`] ore is in the tug.
const CANISTER_ORE_HELD: [&str; 3] = ["iron_held", "carbon_held", "stone_held"];

/// "Picking up": three loose canisters close to the tug.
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
    stage.extend(CANISTERS.map(|(ore, position)| {
        EventActionConfig::SpawnCanister(SpawnCanisterActionConfig {
            item: ore.into(),
            count: 10,
            position,
        })
    }));
    stage.extend(light("practice_pickup", at(0.0, 0.0, -400.0), 45.0, COLD));

    Practice {
        id: PRACTICE_PICKUP_ID,
        name: "Picking up",
        description: "Collect three loose canisters with the cargo intake of a mining tug.",
        lost: "Your tug was destroyed. Starting again.",
        won: "Pickup lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_ROLL, HINT_STOP, HINT_RCS],
        watches: CANISTER_ORE_HELD
            .into_iter()
            .zip(CANISTERS)
            .map(|(variable, (ore, _))| watch(variable, EntityProperty::Items(ore.into())))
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
                "Welcome, Cadet. In this lesson, you will learn how to use the cargo intake.",
                "That's the cargo intake. It is used to pick up items.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Pick up a canister.")
                .say(
                    "Fly close to a canister and turn the top of your ship to it. The cargo \
                     intake is on top.",
                )
                .hint(HINT_DRIVE)
                .hint(HINT_ROLL)
                .on(EventConfig::OnPickedUp, [entity(ID_TRAINER)]),
            Step::new("Pick up two more canisters.")
                .say("Good. Now pick up two more. Move slowly, so you don't push them away.")
                .hint(HINT_RCS)
                // Read from the hold, so a canister that came in early counts.
                .on(
                    EventConfig::OnUpdate,
                    CANISTER_ORE_HELD.map(|held| when(&format!("{held} > 0"))),
                ),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Nice catch. The ore that you mine comes in canisters too.",
        )),
    }
}

/// Count the pieces of ice and of carbon that the tug picked up. One pulse of
/// the beam gives one canister with several ore in it, so the ore in the hold is
/// not the number of pieces.
const ICE_PIECES: &str = "ice_pieces";
const CARBON_PIECES: &str = "carbon_pieces";

/// "Asteroid ore types": four rocks and an order for two of them.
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
    stage.extend([ICE_PIECES, CARBON_PIECES].map(|pieces| set_number(pieces, 0.0)));
    stage.extend(light("practice_ores", at(0.0, 0.0, -500.0), 10.0, NOON));

    let collect = |task: &'static str, pieces: &str| {
        Step::new(task)
            .hint(HINT_MINE)
            .once_true(&format!("{pieces} > 1.5"))
    };
    let count = |ore: &str, pieces: &str| {
        always(
            EventConfig::OnPickedUp,
            vec![
                entity(ID_TRAINER),
                when(&format!("event.item == \"{ore}\"")),
            ],
            vec![increment_variable(pieces)],
        )
    };
    let mined = |handler, step, id: &str, words| {
        nudge(
            handler,
            step,
            (EventConfig::OnMined, vec![entity_pair(id, ID_TRAINER)]),
            words,
        )
    };
    Practice {
        id: PRACTICE_ORES_ID,
        name: "Asteroid ore types",
        description: "Find the ice and the carbon among four rocks, and pick up both.",
        lost: "Your tug was destroyed. Starting again.",
        won: "Ore lesson complete.",
        world: void(&[]),
        keys: &[
            HINT_LOOK, HINT_DRIVE, HINT_ROLL, HINT_STOP, HINT_RCS, HINT_MINE,
        ],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "ice",
                radius: 1_420.0,
                height: 315.0,
                from: -6.0,
                sweep: 12.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn the different types of asteroids.",
                "The cook needs water, and the workshop needs carbon.",
            ],
            during: vec![],
        },
        steps: vec![
            collect("Mine two pieces of ice and pick them up.", ICE_PIECES).say(
                "Let's get the water first. Move close to the pale blue rock and mine two pieces.",
            ),
            collect("Mine two pieces of carbon and pick them up.", CARBON_PIECES)
                .say("Now the carbon. Move close to the dark rock and mine two pieces."),
        ],
        asides: vec![
            count(items::WATER_ICE, ICE_PIECES),
            count(items::CARBON_ORE, CARBON_PIECES),
            mined(
                "pick_up_ice",
                1,
                "ice",
                "That's water ice. Now pick it up with the cargo intake.",
            ),
            mined(
                "pick_up_carbon",
                2,
                "carbon",
                "That's carbon. Pick it up with the cargo intake too.",
            ),
            mined(
                "not_ice_iron",
                1,
                "iron",
                "That's iron. Look for the pale blue rock.",
            ),
            mined(
                "not_ice_stone",
                1,
                "stone",
                "That's just stone. Look for the pale blue rock.",
            ),
            mined(
                "not_ice_carbon",
                1,
                "carbon",
                "That's carbon. Get the water first.",
            ),
            mined(
                "not_carbon_iron",
                2,
                "iron",
                "That's iron. Look for the dark rock.",
            ),
            mined(
                "not_carbon_stone",
                2,
                "stone",
                "That's just stone. Look for the dark rock.",
            ),
        ],
        fails: vec![],
        endings: Ending::plain(Some(
            "Good work, Cadet. Now you know which asteroid to mine.",
        )),
    }
}
