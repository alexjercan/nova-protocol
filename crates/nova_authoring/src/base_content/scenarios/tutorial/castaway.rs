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
            place: "NOWHERE",
            when: DAYS,
            note: "One ship left of the convoy.",
            camera: at(150.0, 40.0, -170.0),
            talk: vec![
                (
                    WICK,
                    "Good morning. I am Wick, the machine that runs this ship. The raiders took \
                     the convoy 41 days ago. You slept, and I kept you warm.",
                ),
                (PLAYER, "Wick. What still works?"),
                (WICK, "Less than I would like. Something out there woke up. It has a gun."),
            ],
        },
        next: Some(CASTAWAY_HARBOUR_ID),
        level: Level {
            id: CASTAWAY_ADRIFT_ID,
            name: "Adrift",
            description: "Wake up on a broken hauler. Fix the gun, dig for iron, and mend the \
                          hull.",
            lost: "The hauler is lost. Wick remembers another way.",
            world: void(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Inventory, InterfaceFeatureType::Craft]),
            watches: vec![],
            stage,
            beats: vec![
                Beat::new("Open the interface.")
                    .say(
                        "First, look at your own ship. Open the interface. The world does not wait \
                         while it is open, but you can still hear me.",
                    )
                    .open([sequence(
                        "sentry_wakes",
                        vec![step(7.0, vec![wake_drone(SENTRY)])],
                    )])
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnInterfaceOpened, []),
                Beat::new("In Hull, pick the gun PDC-1 and Rebind it.")
                    .say(
                        "Go to Hull. The gun on your back is healthy, but no key fires it. Pick \
                         PDC-1, press Rebind, and then press the key or button you want.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnSectionBound, [entity(ID_TRAINER)]),
                Beat::new("Silence the raider sentry.")
                    .say(
                        "It has a key now. The sentry stands ahead, a little to the right. Raise \
                         your weapons, hold RADAR on it, and fire.",
                    )
                    .hint(HINT_AIM)
                    .hint(HINT_RADAR)
                    .at(SENTRY, "SENTRY")
                    .on(EventConfig::OnDefeated, [entity(SENTRY)]),
                Beat::new("Fly to the iron rock.")
                    .say(
                        "Quiet again. Thank you. It hit us, and our iron is gone. But we have a \
                         mining beam, and there is iron in the marked rock. Turn to it and hold \
                         the thruster.",
                    )
                    .hint(HINT_DRIVE)
                    .reach(&LEDGE),
                Beat::new("Give the STOP order.")
                    .say(
                        "Close enough. We still move, and I do not want to meet that rock. Give \
                         the STOP order, and I bring us to rest.",
                    )
                    .hint(HINT_STOP)
                    .on(EventConfig::OnStopComplete, [entity(ID_TRAINER)]),
                Beat::new("Cut three pieces of iron ore with the mining beam.")
                    .say(
                        "The beam comes out of the bow and reaches 100 meters. Use RCS to go \
                         closer, put the nose on the rock, and hold the beam.",
                    )
                    .hint(HINT_RCS)
                    .hint(HINT_MINE)
                    .at(VEIN, "IRON")
                    .on(EventConfig::OnMined, [entity_pair(VEIN, ID_TRAINER)])
                    .times(3),
                Beat::new("Bring a canister in: turn the cargo door to it.")
                    .say(
                        "The ore comes out in canisters. The cargo door is on top of the ship. Go \
                         within 120 meters and roll until the door looks at one.",
                    )
                    .hint(HINT_ROLL)
                    .hint(HINT_RCS)
                    .on(EventConfig::OnPickedUp, [entity(ID_TRAINER)]),
                Beat::new("In Inventory, open Craft and make an iron plate.")
                    .say(
                        "Now I can cook. Open Inventory, go to Craft, pick Iron plate, and press \
                         Craft. Every part of a ship starts with iron plate.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnCrafted,
                        [entity(ID_TRAINER), field_is("recipe", "base/iron_plate")],
                    ),
                Beat::new("In Hull, repair a damaged section.")
                    .say(
                        "Iron plate, still warm. And I kept six hull plates for a bad day. In \
                         Hull, pick a section that is not at full integrity and press Repair.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnRepaired, [entity(ID_TRAINER)]),
                Beat::new("On the Map, pick OBJ-1 and press Go to.")
                    .say(
                        "She holds air again. There is a relay buoy far ahead, and where there is \
                         a relay there are people. Open the Map, click the orange diamond \
                         marked OBJ-1, and press Go to.",
                    )
                    .hint(HINT_INTERFACE)
                    .at(RELAY, "RELAY")
                    .on(EventConfig::OnGotoComplete, [trainer_at(RELAY)]),
            ],
            asides: vec![],
            fails: vec![],
            won: (
                "The relay answers. There is a harbour, and somebody there is awake. Let us go and \
                 be polite.",
                "You are not adrift any more.",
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
            note: "Lights. Voices. Rules.",
            camera: at(-150.0, 50.0, 170.0),
            talk: vec![
                (
                    INES,
                    "Unknown hauler, this is Ines, harbour master. You look terrible. Are you \
                     here to trade, or to die on my doorstep?",
                ),
                (WICK, "To trade, please. We have ore, and we have no money at all."),
                (INES, "Then you are in the right place. Come in, slowly."),
            ],
        },
        next: Some(CASTAWAY_RECKONING_ID),
        level: Level {
            id: CASTAWAY_HARBOUR_ID,
            name: "The harbour",
            description: "Dock at a living station. Trade, take a job, fit a part, and start \
                          research.",
            lost: "The hauler is lost. Starting the chapter again.",
            world: port.world(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Refit, InterfaceFeatureType::Inventory, InterfaceFeatureType::Craft, InterfaceFeatureType::Jobs, InterfaceFeatureType::Research]),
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
                    .say("Hold RADAR on my station with your weapons lowered. Lowered, I said.")
                    .hint(HINT_RADAR)
                    .at(port.station, "HARBOUR")
                    .on(EventConfig::OnTravelLockStart, [trainer_at(port.station)]),
                Beat::new("Fly to a free port and DOCK.")
                    .say(
                        "GOTO brings you near. Then find a port with no ship at it. Turn your own \
                         port to it, use RCS for the last meters, and press DOCK.",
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
                        "Welcome. Open Inventory. Your cargo is on one side and mine on the other. \
                         Pick your stone, choose how many, and press Sell. Keep the iron.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnTraded,
                        [entity(port.station), field_is("trade", "Sell")],
                    ),
                Beat::new("In Jobs, accept the iron plate job.")
                    .say(
                        "Stone does not make you rich, but work does. I need four iron plates, and \
                         I pay well because I need them today. Open Jobs and press the check.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnJobAccepted, [posted()]),
                Beat::new("In Craft, make four iron plates.")
                    .from(
                        WICK,
                        "We have iron ore. Open Inventory, go to Craft, pick Iron plate, and make \
                         four. I like this harbour.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnUpdate, [number_greater_than(PLATES, 3.5)]),
                Beat::new("In Jobs, hand the plates in.")
                    .say("I hear hammering. Good. Open Jobs, and press Hand in at the end of the row.")
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnJobHandedIn, [posted()]),
                Beat::new("In Hull, open Catalogue and fit any part.")
                    .say(
                        "There is your pay. Now spend it here. Open Hull, then Catalogue. Pick a \
                         part, press Place, and move it over your ship.",
                    )
                    .say(
                        "Red means it does not fit there. Press F to turn it to its next side, or \
                         try another point. When it is green, click.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnAdded, [entity(ID_TRAINER)]),
                Beat::new("In Research, start Point Defence.")
                    .from(
                        WICK,
                        "I kept eight research packs under your bunk. Open Research, pick Point \
                         Defence, and press Research. A gun that thinks would be good company.",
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
                Beat::new("Press DOCK to let go.")
                    .say(
                        "One more thing. The people who took your convoy pass here to buy water. I \
                         know where they sleep, and I have an old warship. Let go, and we talk.",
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
                    "You dropped the job. Starting the chapter again.",
                ),
            ],
            won: (
                "Take my warship. Bring it back with the paint on, and bring me their flag.",
                "You have a harbour.",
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
            place: "THE KETTLE'S NEST",
            when: "Day 60 after the raid",
            note: "A borrowed ship, an old account.",
            camera: at(260.0, 90.0, 320.0),
            talk: vec![
                (INES, "That is their nest, behind the gate. Four of them, and one is the Black Kettle."),
                (WICK, "The Black Kettle shot at us first, 60 days ago. I kept the date."),
                (PLAYER, "Then we knock."),
            ],
        },
        next: None,
        level: Level {
            id: CASTAWAY_RECKONING_ID,
            name: "The reckoning",
            description: "Take a borrowed warship to the raiders. Use every weapon it has.",
            lost: "The warship is lost. Ines pretends she did not see it.",
            world: void(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Inventory]),
            watches: vec![],
            stage,
            beats: vec![
                Beat::new("Keep your weapons lowered until the salvo is over.")
                    .say(
                        "Torpedoes, four of them. Do nothing. Leave your weapons lowered and take \
                         no red lock: then the turrets shoot them down by themselves.",
                    )
                    .open([sequence("salvo", salvo)])
                    .on(EventConfig::OnTimerEnd, [timer(SALVO)]),
                Beat::new("Turn the bow to the GATE and fire the railgun.")
                    .say(
                        "None got through. Now the gate. The railgun fires where the bow points. \
                         Raise your weapons, put the sight line on the gate, press the railgun key \
                         once, and hold still.",
                    )
                    .open([
                        casket("gate", "Nest Gate", IVec3::new(5, 5, 2), at(200.0, 40.0, -1_700.0))
                            .spawn(),
                    ])
                    .hint(HINT_AIM)
                    .hint(HINT_RAILGUN)
                    .at("gate", "GATE")
                    .on(EventConfig::OnDefeated, [entity("gate")]),
                Beat::new("Lock the fuel barge and launch torpedoes.")
                    .say(
                        "The door is open. Behind it lies their fuel barge. Take a red lock on it \
                         and hold the launch key. A torpedo needs half a kilometer to arm, so do \
                         not go close.",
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
                Beat::new("Defeat the two raiders that come out.")
                    .say("They are awake. Two of them come for you. Lock one, and let your guns work.")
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
                Beat::new("Lock the Black Kettle, then scroll the lock onto its gun.")
                    .from(
                        WICK,
                        "There is the Black Kettle. Its drive is cold and it cannot run. Our \
                         friends from the convoy may be aboard, so please do not break it.",
                    )
                    .say(
                        "Come within a kilometer and stop. Take a red lock, then turn the mouse \
                         wheel until the lock sits on the gun.",
                    )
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
                Beat::new("Destroy the gun and leave the ship whole.")
                    .say("Good. Short bursts with the turrets, and stop when the gun is gone.")
                    .hint(HINT_FIRE)
                    .at(BOSS, "BLACK KETTLE")
                    .on(EventConfig::OnNeutralized, [entity(BOSS)]),
            ],
            asides: vec![word(
                "took_the_guns",
                1,
                (EventConfig::OnCombatLockStart, vec![]),
                INES,
                "You took a red lock, so the turrets follow you and not the torpedoes. Clear it \
                 and lower your weapons.",
            )],
            fails: vec![(
                "broke_the_kettle",
                (EventConfig::OnDestroyed, vec![entity(BOSS)]),
                "The Black Kettle is gone, with everybody aboard. Lock the gun first.",
            )],
            won: (
                "I hear voices on their radio. Eleven of ours, all alive. Bring everybody home. \
                 And you may keep the ship.",
                "The convoy comes home.",
            ),
        },
    }
}
