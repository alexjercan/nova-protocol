//! The second story: a castaway and the voice of a machine.
//!
//! It opens with a ship that does not work, so it teaches the panes first: a
//! gun with no key, a hole in the hull, ore, and a recipe. The second chapter
//! is the first harbour. In the third the castaway takes a borrowed warship
//! to the people who did it.

use nova_gameplay::prelude::*;
use nova_ship::prelude::SectionKindPatch;

use super::{cadet::raiders, range::*, *};
use crate::{
    base_content::{
        items,
        scenarios::{
            marks::Mark,
            staging::{
                helm,
                level::{void, word, Beat, Chapter, Level, Opening},
                stage::*,
            },
            HINT_DOCK, HINT_GOTO, HINT_RADAR, HINT_RCS, HINT_STOP,
        },
        sections::{
            torpedo_bay::LANCE_TORPEDO_SECTION_ID, BASIC_CONTROLLER_SECTION_ID,
            REINFORCED_HULL_SECTION_ID,
        },
        ships::{
            picket_without_drives, turret_magazine, FREIGHTER_DERELICT_SHIP_ID,
            LINE_WARSHIP_PDC_IDS, LINE_WARSHIP_SHIP_ID, SALVAGE_HAULER_SHIP_ID,
            TRAINING_PICKET_SHIP_ID,
        },
        BaseContentAssets,
    },
    scenario_helpers::prelude::*,
};

const DAYS: &str = "Day 41 after the raid";

const fn at(x: f32, y: f32, z: f32) -> Meters3 {
    Meters3::new(x, y, z)
}

/// Adrift: a hauler with a dead gun, a hole, and a hold full of ore.
pub(super) fn adrift(assets: &BaseContentAssets) -> Chapter {
    const SENTRY: &str = "raider_sentry";
    const VEIN: &str = "iron_rock";
    const RELAY: &str = "relay";
    const LEDGE: Mark = Mark {
        id: "ledge",
        label: "IRON ROCK",
        position: at(-500.0, -40.0, -760.0),
        area: Meters(240.0),
    };
    let mut last_rounds = turret_magazine(24);
    if let Some(SectionKindPatch::Turret(turret)) = &mut last_rounds.config.kind {
        // Enough to mark a plate, too little to break one.
        turret.bullet_damage = Some(4.0);
    }
    let mut stage = vec![
        Pilot::new(SALVAGE_HAULER_SHIP_ID, helm(true, true, true, true, false))
            .carry(items::PDC_ROUND, 1_500)
            .carry(items::HULL_PLATE, 6)
            .spawn(),
        Block::new(
            SENTRY,
            "Raider Sentry",
            REINFORCED_HULL_SECTION_ID,
            IVec3::new(3, 1, 3),
            at(240.0, 110.0, -640.0),
        )
        .part("bridge", IVec3::ONE - IVec3::Y, BASIC_CONTROLLER_SECTION_ID)
        .patched_gun("gun", IVec3::new(1, 0, 2), last_rounds)
        .side(Allegiance::Neutral)
        .flown_by(AIControllerConfig {
            leash: Some(Meters(200.0)),
            ..Default::default()
        })
        .spawn(),
        Hull::new(
            "old_convoy",
            "Long Winter",
            FREIGHTER_DERELICT_SHIP_ID,
            at(820.0, -260.0, -1_300.0),
        )
        .turned(Quat::from_rotation_z(0.8))
        .spawn(),
        rock(
            &assets.asteroid_texture,
            VEIN,
            RockType::Metal,
            180.0,
            27,
            at(-620.0, -60.0, -960.0),
        ),
        buoy(
            RELAY,
            "RELAY",
            Color::srgb(1.0, 0.75, 0.35),
            at(2_600.0, 700.0, -5_200.0),
        ),
        world(
            "adrift_world",
            "Cinder",
            PlanetType::Volcanic,
            83,
            1_900.0,
            100.0,
            at(-3_900.0, 1_300.0, -6_000.0),
        ),
        field(
            &assets.asteroid_texture,
            "adrift_rock_",
            RockType::Carbon,
            44,
            (16.0, 56.0),
            at(-3_200.0, -1_700.0, -4_600.0),
            at(3_200.0, -500.0, -300.0),
        ),
    ];
    stage.extend(light("castaway_adrift", at(0.0, 0.0, -900.0), 150.0, DUSK));
    Chapter {
        voice: WICK,
        opening: Opening {
            place: "DEEP SPACE",
            when: DAYS,
            note: "Your ship is the only one left.",
            camera: at(150.0, 40.0, -170.0),
            talk: vec![
                (
                    WICK,
                    "Hello. I am Wick, the computer of this ship. Raiders attacked your convoy 41 \
                     days ago. Only this ship is left.",
                ),
                (PLAYER, "What do we do now?"),
                (
                    WICK,
                    "First we get the ship working, then we look for help. Be careful, there is \
                     a raider sentry with a gun nearby.",
                ),
            ],
        },
        next: Some(CASTAWAY_HARBOUR_ID),
        level: Level {
            id: CASTAWAY_ADRIFT_ID,
            name: "Adrift",
            description: "Give your gun a key, mine iron, repair your ship, and fly to a relay.",
            lost: "Your ship was destroyed. Starting again.",
            world: void(&[
                InterfaceFeatureType::Hull,
                InterfaceFeatureType::Inventory,
                InterfaceFeatureType::Craft,
            ]),
            watches: vec![],
            stage,
            beats: vec![
                Beat::new("Open the interface.")
                    .say(
                        "Press {key:interface_toggle} to open the interface. The game does not \
                         pause while it is open.",
                    )
                    .open([sequence(
                        "sentry_wakes",
                        vec![step(7.0, vec![wake_drone(SENTRY)])],
                    )])
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnInterfaceOpened, []),
                Beat::new("In Hull, give PDC-1 a key.")
                    .say(
                        "Your gun works, but it has no key. Open Hull and select the gun, PDC-1. \
                         Press Rebind, then press the key you want to use.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnSectionBound, [entity(ID_TRAINER)]),
                Beat::new("Defeat the raider sentry.")
                    .say(
                        "Close the interface. The sentry is ahead, a little to the right. Hold \
                         {key:combat_stance} to aim and lock it with {key:radar_hold}.",
                    )
                    .say(
                        "Hold your new key to fire.",
                    )
                    .hint(HINT_AIM)
                    .hint(HINT_RADAR)
                    .at(SENTRY, "SENTRY")
                    .on(EventConfig::OnDefeated, [entity(SENTRY)]),
                Beat::new("Fly to the iron rock.")
                    .say(
                        "Good shooting. Now we need iron, and there is iron in the marked rock. \
                         Point your ship at it and hold {key:main_drive}.",
                    )
                    .hint(HINT_DRIVE)
                    .reach(&LEDGE),
                Beat::new("Press STOP.")
                    .say(
                        "You are close to the rock, but the ship is still moving. Press \
                         {key:autopilot_stop} to brake.",
                    )
                    .hint(HINT_STOP)
                    .on(EventConfig::OnStopComplete, [entity(ID_TRAINER)]),
                Beat::new("Mine three pieces of iron ore.")
                    .say(
                        "Hold {key:rcs_modifier} to move closer with RCS. The mining beam \
                         reaches 100 meters.",
                    )
                    .say(
                        "Turn the front of your ship to the rock and hold {key:mine}.",
                    )
                    .hint(HINT_RCS)
                    .hint(HINT_MINE)
                    .at(VEIN, "IRON")
                    .on(EventConfig::OnMined, [entity_pair(VEIN, ID_TRAINER)])
                    .times(3),
                Beat::new("Pick up a canister.")
                    .say(
                        "The ore comes out in canisters. Go within 120 meters of one.",
                    )
                    .say(
                        "Roll with {key:roll_left} and {key:roll_right} until the top of your \
                         ship faces it. The cargo intake is on top.",
                    )
                    .hint(HINT_ROLL)
                    .hint(HINT_RCS)
                    .on(EventConfig::OnPickedUp, [entity(ID_TRAINER)]),
                Beat::new("In Inventory, craft an iron plate.")
                    .say(
                        "You have iron ore now. Open Inventory, switch to Craft, select Iron \
                         plate, and press Craft. You need iron plates to make many ship parts.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnCrafted,
                        [entity(ID_TRAINER), field_is("recipe", "base/iron_plate")],
                    ),
                Beat::new("In Hull, repair a damaged section.")
                    .say(
                        "Now repair the ship. You have six hull plates in your cargo. Open Hull, \
                         select a yellow section, and press {key:hull_repair}.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnRepaired, [entity(ID_TRAINER)]),
                Beat::new("On the Map, pick OBJ-1 and press Go to.")
                    .say(
                        "Good. There is a relay far ahead, and we can ask for help there. Open the \
                         Map, select the orange diamond marked OBJ-1, and press Go to.",
                    )
                    .hint(HINT_INTERFACE)
                    .at(RELAY, "RELAY")
                    .on(EventConfig::OnGotoComplete, [trainer_at(RELAY)]),
            ],
            asides: vec![],
            fails: vec![],
            won: (
                "You reached the relay. It shows a station where we can trade and get help. We go \
                 there next.",
                "You reached the relay.",
            ),
        },
    }
}

/// The first harbour: trade, a job, a part, and the first research.
pub(super) fn harbour(_assets: &BaseContentAssets) -> Chapter {
    const KEY: &str = "patch_plates";
    const PACKS: &str = "packs";
    const PLATES: &str = "plates";
    let port = super::CASTAWAY_HARBOUR;
    let posted = || field_is("post_key", KEY);
    let mut stage = vec![port
        .inbound(
            Pilot::new(SALVAGE_HAULER_SHIP_ID, helm(true, true, true, true, true))
                .carry(items::IRON_ORE, 16)
                .carry(items::STONE_ORE, 10)
                .carry(items::RESEARCH_PACK, 8),
            1_500.0,
            260.0,
        )
        .spawn()];
    stage.extend(port.light("castaway_harbour", 40.0, NOON));
    Chapter {
        voice: INES,
        opening: Opening {
            place: "THE HARBOUR",
            when: DAYS,
            note: "A station where you can trade.",
            camera: at(-150.0, 50.0, 170.0),
            talk: vec![
                (
                    INES,
                    "Hello, this is Ines, the harbour master. What do you need?",
                ),
                (
                    WICK,
                    "We need money and parts for the ship. We have ore to sell.",
                ),
                (INES, "You can do both here. Come in and dock."),
            ],
        },
        next: Some(CASTAWAY_RECKONING_ID),
        level: Level {
            id: CASTAWAY_HARBOUR_ID,
            name: "The harbour",
            description: "Dock at a station, sell ore, do a job, add a part, and start research.",
            lost: "Your ship was destroyed. Starting again.",
            world: port.world(&[
                InterfaceFeatureType::Hull,
                InterfaceFeatureType::Refit,
                InterfaceFeatureType::Inventory,
                InterfaceFeatureType::Craft,
                InterfaceFeatureType::Jobs,
                InterfaceFeatureType::Research,
            ]),
            watches: [
                (PACKS, items::RESEARCH_PACK),
                // One press of Craft can make all the plates, so the task counts
                // the hold and not the presses.
                (PLATES, items::IRON_PLATE),
            ]
            .into_iter()
            .map(|(variable, item)| WatchConfig {
                variable: variable.to_string(),
                query: QueryConfig::Entity(EntityQuery {
                    filter: EntityQueryFilter {
                        id: ID_TRAINER.to_string(),
                    },
                    property: EntityProperty::Items(item.into()),
                }),
            })
            .collect(),
            stage,
            beats: vec![
                Beat::new("Lock the station.")
                    .say(
                        "Point at the station and hold {key:radar_hold}. Keep your weapons \
                         lowered.",
                    )
                    .hint(HINT_RADAR)
                    .at(port.station, "HARBOUR")
                    .on(EventConfig::OnTravelLockStart, [trainer_at(port.station)]),
                Beat::new("Go to the station and DOCK.")
                    .say(
                        "Press {key:autopilot_goto} to fly near the station. Find a free docking \
                         port and turn your own port to it.",
                    )
                    .say(
                        "Use RCS for the last meters, then press {key:dock}.",
                    )
                    .hint(HINT_GOTO)
                    .hint(HINT_RCS)
                    .hint(HINT_DOCK)
                    .at(port.station, "HARBOUR")
                    .on(EventConfig::OnDocked, [trainer_at(port.station)])
                    .close([
                        EventActionConfig::PostJob(PostJobActionConfig {
                            // Under `OnDocked` the subject is the hull docked with.
                            station: "$id".to_string(),
                            key: KEY.to_string(),
                            item: items::IRON_PLATE.into(),
                            count: 4,
                            reward_cr: 60_000,
                        }),
                    ]),
                Beat::new("In Inventory, sell stone ore.")
                    .say(
                        "Welcome. Press {key:interface_toggle} and open Inventory. Select your \
                         stone ore, choose how many to sell, and press Sell.",
                    )
                    .say(
                        "Keep the iron ore. You need it for a job.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnTraded,
                        [entity(port.station), field_is("trade", "Sell")],
                    ),
                Beat::new("In Jobs, accept the iron plate job.")
                    .say(
                        "You earn more with jobs. I need four iron plates. Open Jobs, find the job \
                         that asks for them, and accept it.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnJobAccepted, [posted()]),
                Beat::new("In Craft, make four iron plates.")
                    .from(
                        WICK,
                        "We have enough iron ore for this job. Open Inventory, switch to Craft, \
                         select Iron plate, and make four.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnUpdate, [number_greater_than(PLATES, 3.5)]),
                Beat::new("In Jobs, hand in the iron plates.")
                    .say("Good, you have the plates. Open Jobs and press the hand-in button next \
                         to the job to get paid.")
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnJobHandedIn, [posted()]),
                Beat::new("In Hull, open Catalogue and place any part.")
                    .say(
                        "You have credits now, so you can add a part to your ship. Open Hull and \
                         select Catalogue. Choose a part, press Place, and move it over your ship.",
                    )
                    .say(
                        "Green fits, red does not. Press {key:hull_part_socket} to turn the part, \
                         or try another place. Click to place it.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnAdded, [entity(ID_TRAINER)]),
                Beat::new("In Research, start Point Defence.")
                    .from(
                        WICK,
                        "You have eight research packs in your cargo. Open Research, select Point \
                         Defence, and press Research.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnUpdate,
                        [
                            // Zero is the watch before it has read the cargo.
                            number_greater_than(PACKS, 0.5),
                            // The first of the eight packs is in the laboratory.
                            number_less_than(PACKS, 7.5),
                        ],
                    ),
                Beat::new("Undock from the station.")
                    .say(
                        "I know where the raiders are who attacked your convoy. You can borrow \
                         my warship to fight them.",
                    )
                    .say(
                        "Press {key:dock} to undock when you are ready.",
                    )
                    .hint(HINT_DOCK)
                    .on(EventConfig::OnUndocked, [trainer_at(port.station)]),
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
                "Good work. Next, you take my warship and find the raiders.",
                "You finished your first job.",
            ),
        },
    }
}

/// The reckoning: every weapon of a warship, one after the other.
pub(super) fn reckoning(assets: &BaseContentAssets) -> Chapter {
    const SALVO: &str = "salvo_over";
    const BOSS: &str = "black_kettle";
    const TUBES: [(&str, Meters3); 2] = [
        ("tube_1", at(-2_900.0, 500.0, -4_300.0)),
        ("tube_2", at(2_600.0, 900.0, -4_700.0)),
    ];
    let mut pilot = Pilot::new(LINE_WARSHIP_SHIP_ID, helm(true, true, true, true, false))
        .key("railgun_spinal", rail_key())
        .key("torpedo_port", tube_key())
        .key("torpedo_starboard", tube_key())
        .carry(items::PDC_ROUND, 9_000)
        .carry(items::RAIL_SLUG, 20)
        .carry(items::TORPEDO, 16);
    for mount in LINE_WARSHIP_PDC_IDS {
        pilot = pilot.key(mount, guns());
    }
    let mut stage = vec![
        pilot.spawn(),
        world(
            "reckoning_world",
            "Verdict",
            PlanetType::DustWorld,
            12,
            2_100.0,
            100.0,
            at(3_300.0, -1_900.0, -7_800.0),
        ),
        field(
            &assets.asteroid_texture,
            "reckoning_rock_",
            RockType::Metal,
            40,
            (24.0, 80.0),
            at(-4_000.0, -2_200.0, -8_000.0),
            at(4_000.0, -700.0, -1_000.0),
        ),
    ];
    stage.extend(TUBES.map(|(id, position)| {
        Block::new(
            id,
            "Raider Tube",
            LANCE_TORPEDO_SECTION_ID,
            IVec3::ONE,
            position,
        )
        .side(Allegiance::Enemy)
        .spawn()
    }));
    stage.extend(light(
        "castaway_reckoning",
        at(0.0, 0.0, -1_800.0),
        -110.0,
        COLD,
    ));

    let launch = |tube: &str| {
        EventActionConfig::ForceTorpedoFire(ForceTorpedoFireActionConfig {
            ship: tube.to_string(),
            section: "cell_0_0_0".to_string(),
            target: ID_TRAINER.to_string(),
        })
    };
    let mut salvo: Vec<SequenceStepConfig> = [
        (10.0, "tube_1"),
        (3.0, "tube_2"),
        (3.0, "tube_1"),
        (3.0, "tube_2"),
    ]
    .into_iter()
    .map(|(after, tube)| step(after, vec![launch(tube)]))
    .collect();
    salvo.push(step(1.0, vec![start_timer(SALVO, 24.0)]));

    Chapter {
        voice: INES,
        opening: Opening {
            place: "RAIDER BASE",
            when: "Day 60 after the raid",
            note: "You fly a borrowed warship.",
            camera: at(260.0, 90.0, 320.0),
            talk: vec![
                (
                    INES,
                    "The raider base is ahead, behind a gate. These are the raiders who \
                     attacked your convoy.",
                ),
                (
                    WICK,
                    "Their main ship is the Black Kettle. People from your convoy are on board, \
                     so we must not destroy it.",
                ),
                (PLAYER, "Understood. Let's bring them home."),
            ],
        },
        next: None,
        level: Level {
            id: CASTAWAY_RECKONING_ID,
            name: "The reckoning",
            description: "Fight the raiders with a borrowed warship and learn to use all its \
                 weapons.",
            lost: "Your ship was destroyed. Starting again.",
            world: void(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Inventory]),
            watches: vec![],
            stage,
            beats: vec![
                Beat::new("Survive the torpedo salvo.")
                    .say(
                        "Four torpedoes are coming. Keep your weapons lowered and do not lock a \
                         target. Your turrets shoot the torpedoes down automatically.",
                    )
                    .open([sequence("salvo", salvo)])
                    .on(EventConfig::OnTimerEnd, [timer(SALVO)]),
                Beat::new("Destroy the gate with the railgun.")
                    .say(
                        "The torpedoes are gone. Now destroy the gate. The railgun is fixed to \
                         the bow, so point the ship at the gate.",
                    )
                    .say(
                        "Hold {key:combat_stance} to see the sight line. Press {key:railgun} and \
                         hold your aim until it fires.",
                    )
                    .open([casket(
                        "gate",
                        "Base Gate",
                        IVec3::new(5, 5, 2),
                        at(200.0, 40.0, -1_700.0),
                    )
                    .spawn()])
                    .hint(HINT_AIM)
                    .hint(HINT_RAILGUN)
                    .at("gate", "GATE")
                    .on(EventConfig::OnDefeated, [entity("gate")]),
                Beat::new("Destroy the fuel barge with torpedoes.")
                    .say(
                        "The next target is their fuel barge. Hold {key:combat_stance} and lock \
                         it with {key:radar_hold}.",
                    )
                    .say(
                        "Hold {key:torpedo} to launch. A torpedo needs 500 meters to arm, so \
                         keep your distance.",
                    )
                    .open([Hull::new(
                        "fuel_barge",
                        "Fuel Barge",
                        FREIGHTER_DERELICT_SHIP_ID,
                        at(-700.0, 120.0, -2_300.0),
                    )
                    .side(Allegiance::Enemy)
                    .turned(Quat::from_rotation_y(0.7))
                    .spawn()])
                    .hint(HINT_RADAR)
                    .hint(HINT_TORPEDO)
                    .at("fuel_barge", "FUEL BARGE")
                    .on(EventConfig::OnDestroyed, [entity("fuel_barge")]),
                Beat::new("Defeat the two raiders.")
                    .say(
                        "Two raiders are coming to attack you. Lock one and hold {key:fire}. Then \
                         do the same with the other one.",
                    )
                    .open(raiders(
                        "raiders_wake",
                        7.0,
                        [
                            drone("raider_1", "Tin Cup", at(1_500.0, 300.0, -3_400.0)),
                            drone("raider_2", "Bent Spoon", at(-1_700.0, -200.0, -3_600.0)),
                        ],
                    ))
                    .hint(HINT_AIM)
                    .hint(HINT_FIRE)
                    .at("raider_1", "TIN CUP")
                    .at("raider_2", "BENT SPOON")
                    .on(EventConfig::OnDefeated, [entity("raider_1")])
                    .on(EventConfig::OnDefeated, [entity("raider_2")])
                    .times(2),
                Beat::new("Lock the Black Kettle, then move the lock onto its gun.")
                    .from(
                        WICK,
                        "This is the Black Kettle. Its thrusters do not work, so it cannot run. \
                         People from your convoy are on board. Destroy only its gun.",
                    )
                    .say(
                        "Go within 1 kilometer and stop. Hold {key:combat_stance} and lock the \
                         ship with {key:radar_hold}.",
                    )
                    .say("Use the scroll wheel to move the lock onto the gun.")
                    .open([Hull::new(
                        BOSS,
                        "Black Kettle",
                        TRAINING_PICKET_SHIP_ID,
                        at(300.0, 60.0, -2_100.0),
                    )
                    // Its drive is cold: the loss of the gun alone ends the
                    // fight.
                    .built(picket_without_drives())
                    .side(Allegiance::Enemy)
                    .turned(Quat::from_rotation_y(2.3))
                    .spawn()])
                    .hint(HINT_AIM)
                    .hint(HINT_RADAR)
                    .at(BOSS, "BLACK KETTLE")
                    .on(
                        EventConfig::OnComponentLock,
                        [trainer_at(BOSS), field_is("section", TRAINER_GUN)],
                    ),
                Beat::new("Destroy the gun of the Black Kettle.")
                    .say(
                        "The gun is locked. Fire short bursts with {key:fire} and stop when the \
                         gun is destroyed.",
                    )
                    .hint(HINT_FIRE)
                    .at(BOSS, "BLACK KETTLE")
                    .on(EventConfig::OnNeutralized, [entity(BOSS)]),
            ],
            asides: vec![word(
                "took_the_guns",
                1,
                (EventConfig::OnCombatLockStart, vec![]),
                INES,
                "You have a combat lock, so your turrets do not shoot at the torpedoes. Tap \
                 {key:radar_hold} to clear it and lower your weapons.",
            )],
            fails: vec![(
                "broke_the_kettle",
                (EventConfig::OnDestroyed, vec![entity(BOSS)]),
                "You destroyed the Black Kettle with your people on board. Lock the gun and use \
                 short bursts. Starting again.",
            )],
            won: (
                "You did it. Eleven people from your convoy are on board, and they are all safe. \
                 You can keep the warship.",
                "You rescued the people from your convoy.",
            ),
        },
    }
}
