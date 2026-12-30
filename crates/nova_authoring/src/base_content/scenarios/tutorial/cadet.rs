//! The first story: a cadet and a rusty trainer.
//!
//! Three chapters. Basic Training hands the helm over one verb at a time and
//! ends in a fight. The second is a loose wreck: match its speed, dock, take
//! the pair in tow, and decide what becomes of it. In the third the cadet
//! wakes a dead station, runs it, and defends it.

use super::{range::*, *};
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
            HINT_DOCK, HINT_GOTO, HINT_ORBIT, HINT_RADAR, HINT_RCS, HINT_STOP,
        },
        ships::{self, section_health, LIGHT_FREIGHTER_SHIP_ID, TRAINING_PICKET_SHIP_ID},
        BaseContentAssets,
    },
    scenario_helpers::prelude::*,
};

const FLEET_YEAR: &str = "Year 2 of the reserve school";
/// The variable the lean of the wings is watched in.
const BANK: &str = "bank";
/// The trainer's port collar in the hull's own frame.
const COLLAR: Vec3 = Vec3::new(-20.0, 0.0, 0.0);

/// The five verbs the flight computer adds to the hand controls, each granted
/// by the task that teaches it.
#[derive(Clone, Copy)]
enum VerbType {
    Stop,
    Rcs,
    Lock,
    Goto,
    Orbit,
}

fn grant(verb: VerbType) -> [EventActionConfig; 1] {
    let id = ID_TRAINER.to_string();
    let enabled = true;
    [match verb {
        VerbType::Stop => {
            EventActionConfig::SetShipCapabilityStop(SetShipCapabilityStopActionConfig {
                id,
                enabled,
            })
        }
        VerbType::Rcs => {
            EventActionConfig::SetShipCapabilityRcs(SetShipCapabilityRcsActionConfig {
                id,
                enabled,
            })
        }
        VerbType::Lock => {
            EventActionConfig::SetShipCapabilityLock(SetShipCapabilityLockActionConfig {
                id,
                enabled,
            })
        }
        VerbType::Goto => {
            EventActionConfig::SetShipCapabilityGoto(SetShipCapabilityGotoActionConfig {
                id,
                enabled,
            })
        }
        VerbType::Orbit => {
            EventActionConfig::SetShipCapabilityOrbit(SetShipCapabilityOrbitActionConfig {
                id,
                enabled,
            })
        }
    }]
}

/// The trainer of the later chapters: the same armoured picket, every verb
/// handed over.
fn trainer_seven() -> Pilot {
    let mut pilot = Pilot::new(TRAINING_PICKET_SHIP_ID, helm(true, true, true, true, true))
        .key(TRAINER_GUN, guns());
    for section in ships::picket_section_ids() {
        pilot = pilot.patch(&section, section_health(TRAINER_SECTION_HEALTH));
    }
    pilot
}

/// Spawn two range drones and wake them when the warning has been read.
///
/// They spawn with the task and not with the chapter, so that no early shot
/// can take one before anybody asks for it.
pub(super) fn raiders(
    key: &str,
    warning: f64,
    ships: [ScenarioObjectConfig; 2],
) -> Vec<EventActionConfig> {
    let wake: Vec<EventActionConfig> = ships.iter().map(|ship| wake_drone(&ship.base.id)).collect();
    ships
        .into_iter()
        .map(EventActionConfig::SpawnScenarioObject)
        .chain([sequence(key, vec![step(warning, wake)])])
        .collect()
}

/// Basic Training: every control of the ship, then the gun.
pub(super) fn basic_training(assets: &BaseContentAssets) -> Chapter {
    const ALPHA: Mark = Mark {
        id: "mark_alpha",
        label: "ALPHA",
        position: Meters3::new(-420.0, 120.0, -850.0),
        area: Meters(230.0),
    };
    const BRAVO: Mark = Mark {
        id: "mark_bravo",
        label: "BRAVO",
        position: Meters3::new(-60.0, 120.0, -850.0),
        area: Meters(110.0),
    };
    // A drone is out by its defeat or by its exit, and its wreck can still
    // coast over the range edge. One flag for each drone counts it one time.
    let counted =
        |handler: &'static str, event: EventConfig, id: &str, filter: EventFilterConfig| {
            ScenarioEventConfig {
                label: None,
                position: None,
                name: event,
                once: Some(handler.into()),
                filters: vec![filter],
                actions: vec![set_number(drone_down_var(id), 1.0)],
            }
        };

    let mut stage: Vec<EventActionConfig> = [trainer(), planetoid()]
        .into_iter()
        .chain(lights("tutorial"))
        .map(EventActionConfig::SpawnScenarioObject)
        .collect();
    stage.extend(belts(&assets.asteroid_texture));
    stage.push(raise_range_boundary());
    stage.extend(DRONES.map(|(id, _, _)| set_number(drone_down_var(id), 0.0)));

    let target = |nth: usize| EventActionConfig::SpawnScenarioObject(target_hulk(nth));
    Chapter {
        voice: RANGE_CONTROL,
        opening: Opening {
            place: "FLEET GUNNERY RANGE",
            when: FLEET_YEAR,
            note: "Your first flight.",
            camera: Meters3::new(-140.0, 50.0, 160.0),
            talk: vec![
                (
                    RANGE_CONTROL,
                    "Welcome, Cadet. This is the gunnery range. Today you learn how to fly and how \
                     to shoot.",
                ),
                (
                    CHIEF_ADLER,
                    "This is Chief Adler. Your ship is called Trainer Seven. It is old, but it \
                     works.",
                ),
                (PLAYER, "Trainer Seven is ready."),
            ],
        },
        next: Some(CADET_WRECK_ID),
        level: Level {
            id: TUTORIAL_SCENARIO_ID,
            name: "Basic Training",
            description: "Learn to fly, stop, roll, use RCS and the autopilot, and shoot. Then \
                          fight two drones.",
            lost: "Your ship was destroyed. Starting again.",
            world: void(&[InterfaceFeatureType::Hull]),
            watches: vec![WatchConfig {
                variable: BANK.to_string(),
                query: QueryConfig::Entity(EntityQuery {
                    filter: EntityQueryFilter {
                        id: ID_TRAINER.to_string(),
                    },
                    property: EntityProperty::Bank,
                }),
            }],
            stage,
            beats: vec![
                Beat::new("Fly to ALPHA.")
                    .say(
                        "ALPHA is ahead of you on the left. Move the {look} to point your ship at \
                         it, then hold {key:main_drive} to fly there.",
                    )
                    .say("Let go of {key:main_drive} when you are fast enough. Your ship keeps its \
                          speed.")
                    .hint(HINT_DRIVE)
                    .reach(&ALPHA),
                Beat::new("Stop your ship.")
                    .say(
                        "You are at ALPHA, but your ship still moves. Press {key:autopilot_stop} \
                         to stop it.",
                    )
                    .open(grant(VerbType::Stop))
                    .hint(HINT_STOP)
                    .on(EventConfig::OnStopComplete, [entity(ID_TRAINER)]),
                Beat::new("Roll your ship onto its side.")
                    .say(
                        "Hold {key:roll_left} or {key:roll_right} to roll your ship onto its side.",
                    )
                    .hint(HINT_ROLL)
                    .on(EventConfig::OnUpdate, [number_greater_than(BANK, 60.0)]),
                Beat::new("Roll back until your ship is level.")
                    .from(
                        CHIEF_ADLER,
                        "Good. Now roll back until your ship is level.",
                    )
                    .hint(HINT_ROLL)
                    .on(EventConfig::OnUpdate, [number_less_than(BANK, 15.0)]),
                Beat::new("Use RCS to fly to BRAVO.")
                    .say(
                        "RCS moves your ship without turning it. Hold {key:rcs_modifier} and move \
                         the {look} to fly to BRAVO.",
                    )
                    .say("To move up or down, hold {key:rcs_modifier} and use the mouse wheel.")
                    .open(grant(VerbType::Rcs))
                    .hint(HINT_RCS)
                    .reach(&BRAVO),
                Beat::new("Lock the planetoid.")
                    .say(
                        "The autopilot can fly for you, but it needs a target. Point at the \
                         planetoid and hold {key:radar_hold} to lock it.",
                    )
                    .open(grant(VerbType::Lock))
                    .hint(HINT_RADAR)
                    .at(ID_PLANETOID, PLANETOID_LABEL)
                    .on(EventConfig::OnTravelLockStart, [trainer_at(ID_PLANETOID)]),
                Beat::new("Use GOTO to fly to the planetoid.")
                    .say(
                        "Press {key:autopilot_goto}. The autopilot flies to the planetoid and \
                         stops close to it.",
                    )
                    .open(grant(VerbType::Goto))
                    .hint(HINT_GOTO)
                    .at(ID_PLANETOID, PLANETOID_LABEL)
                    .on(EventConfig::OnGotoComplete, [trainer_at(ID_PLANETOID)]),
                Beat::new("Orbit the planetoid.")
                    .say(
                        "The gravity of the planetoid pulls your ship. Press {key:autopilot_orbit} \
                         to fly around it.",
                    )
                    .open(grant(VerbType::Orbit))
                    .hint(HINT_ORBIT)
                    .at(ID_PLANETOID, PLANETOID_LABEL)
                    .on(EventConfig::OnOrbitStable, [trainer_at(ID_PLANETOID)]),
                Beat::new("Fly back to CHARLIE.")
                    .say(
                        "Now fly back to the range. Lock CHARLIE with {key:radar_hold} and press \
                         {key:autopilot_goto}.",
                    )
                    .hint(HINT_RADAR)
                    .hint(HINT_GOTO)
                    .reach(&MARK_CHARLIE),
                Beat::new("Lock Target 1 in combat mode.")
                    .say(
                        "Now you learn how to shoot. Point at Target 1. Hold {key:combat_stance} \
                         and {key:radar_hold} to get a combat lock.",
                    )
                    .open([target(1)])
                    .hint(HINT_AIM)
                    .hint(HINT_RADAR)
                    .at(&target_id(1), &target_label(1))
                    .on(EventConfig::OnCombatLockStart, [trainer_at(target_id(1))]),
                Beat::new("Destroy Target 1.")
                    .say("Hold {key:fire} to shoot. Your gun has 500 rounds. When it is empty, it \
                          reloads.")
                    .hint(HINT_AIM)
                    .hint(HINT_FIRE)
                    .at(&target_id(1), &target_label(1))
                    .on(EventConfig::OnDestroyed, [entity(target_id(1))]),
                Beat::new("Destroy Target 2 and Target 3.")
                    .say(
                        "Now destroy the other two targets. Your gun reaches 2 km, so fly closer \
                         if you are too far away.",
                    )
                    .open([target(2), target(3)])
                    .hint(HINT_FIRE)
                    .at(&target_id(2), &target_label(2))
                    .at(&target_id(3), &target_label(3))
                    .on(EventConfig::OnDestroyed, [entity(target_id(2))])
                    .on(EventConfig::OnDestroyed, [entity(target_id(3))])
                    .times(2),
                Beat::new("Defeat both drones.")
                    .say(
                        "Good shooting. Now fight two drones that shoot back. Lock one, keep \
                         moving, and hold {key:fire}.",
                    )
                    .from(CHIEF_ADLER, "The drones have little ammunition. Keep moving, so they \
                                        hit you less.")
                    .open(raiders(
                        "drones_wake",
                        9.0,
                        DRONES.map(|(id, name, position)| drone(id, name, position)),
                    ))
                    .hint(HINT_AIM)
                    .hint(HINT_FIRE)
                    .at(DRONES[0].0, "DRONE 1")
                    .at(DRONES[1].0, "DRONE 2")
                    .on(
                        EventConfig::OnUpdate,
                        DRONES.map(|(id, _, _)| number_greater_than(drone_down_var(id), 0.5)),
                    ),
            ],
            asides: vec![
                word(
                    "red_lock_on_the_planetoid",
                    6,
                    (
                        EventConfig::OnCombatLockStart,
                        vec![trainer_at(ID_PLANETOID)],
                    ),
                    RANGE_CONTROL,
                    "This is a combat lock. The autopilot needs a travel lock. Leave combat mode \
                     and hold {key:radar_hold} again.",
                ),
                counted(
                    "drone_1_defeated",
                    EventConfig::OnDefeated,
                    DRONES[0].0,
                    entity(DRONES[0].0),
                ),
                counted(
                    "drone_2_defeated",
                    EventConfig::OnDefeated,
                    DRONES[1].0,
                    entity(DRONES[1].0),
                ),
                counted(
                    "drone_1_left",
                    EventConfig::OnExit,
                    DRONES[0].0,
                    drone_left_range(DRONES[0].0),
                ),
                counted(
                    "drone_2_left",
                    EventConfig::OnExit,
                    DRONES[1].0,
                    drone_left_range(DRONES[1].0),
                ),
            ],
            fails: vec![],
            won: (
                "Good work, Cadet. Now you know how to fly and how to shoot.",
                "Basic Training complete.",
            ),
        },
    }
}

/// The Grey Mule: a wreck that will not stand still, and what to do with it.
pub(super) fn grey_mule(_assets: &BaseContentAssets) -> Chapter {
    const WRECK: &str = "grey_mule";
    const DRIFT: f32 = 9.0;
    let port = super::CADET_WRECK;
    let along = port.off(1.0, 0.0) - port.off(0.0, 0.0);
    let beside = port.off(0.0, 1.0) - port.off(0.0, 0.0);
    let start = port.off(1_900.0, 0.0);
    let yard = Mark {
        id: "breakers_yard",
        label: "YARD",
        position: start + Meters3(along.get() * 900.0 + beside.get() * 700.0),
        area: Meters(260.0),
    };
    // It leaves on the lane out from the station, so nothing is in its way.
    let mut wreck = Hull::new(
        WRECK,
        "Grey Mule",
        LIGHT_FREIGHTER_SHIP_ID,
        start + Meters3(along.get() * 320.0 - beside.get() * 160.0),
    )
    .turned(facing(along.get()))
    .derelict()
    .carry(items::WATER, 12)
    .carry(items::CIRCUIT, 4);
    wreck = wreck.under_way(DRIFT);

    let mut pilot = trainer_seven()
        .standing(start, along.get())
        .carry(items::PDC_ROUND, 300);
    // Enough parts to refurbish the wreck, so that both answers are open.
    for part in [items::FRAME, items::PANEL, items::MECHANISM, items::NOZZLE] {
        pilot = pilot.carry(part, 3);
    }
    // Plate for what a hard docking or the tow bends.
    pilot = pilot.carry(items::HULL_PLATE, 6);
    let mut stage = vec![pilot.spawn(), wreck.spawn()];
    stage.extend(port.light("cadet_wreck", 35.0, DUSK));
    Chapter {
        voice: RANGE_CONTROL,
        opening: Opening {
            place: "OUTER LANE",
            when: FLEET_YEAR,
            note: "A freighter drifts without a crew.",
            camera: Meters3::new(150.0, 60.0, 170.0),
            talk: vec![
                (
                    RANGE_CONTROL,
                    "Trainer Seven, an old freighter drifts through our lane. Nobody is aboard. \
                     Dock with it and tow it to the yard.",
                ),
                (
                    CHIEF_ADLER,
                    "The freighter is called the Grey Mule. I once worked on it.",
                ),
            ],
        },
        next: Some(CADET_STATION_ID),
        level: Level {
            id: CADET_WRECK_ID,
            name: "The Grey Mule",
            description: "Match speed with a drifting wreck, dock with it, and tow it. Then strip \
                          it or refurbish it.",
            lost: "Your ship was destroyed. Starting again.",
            world: port.world(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Inventory]),
            watches: vec![],
            stage,
            beats: vec![
                Beat::new("Lock the Grey Mule.")
                    .say(
                        "The Grey Mule moves at 9 m/s. Point at it and hold {key:radar_hold} to \
                         lock it.",
                    )
                    .hint(HINT_RADAR)
                    .at(WRECK, "GREY MULE")
                    .on(EventConfig::OnTravelLockStart, [trainer_at(WRECK)]),
                Beat::new("Match the speed of the Grey Mule.")
                    .say(
                        "Hold {key:rcs_modifier} and press {key:autopilot_stop} to match its \
                         speed.",
                    )
                    .hint(HINT_RCS)
                    .hint(HINT_STOP)
                    .at(WRECK, "GREY MULE")
                    .on(EventConfig::OnMatchComplete, [trainer_at(WRECK)]),
                Beat::new("Dock with the Grey Mule.")
                    .say(
                        "Fly close to the Grey Mule. Your docking port is on your left side. Its \
                         port is on its left side too.",
                    )
                    .say(
                        "Turn until the two ports face each other and move closer with RCS. When \
                         the HUD turns green, press {key:dock}.",
                    )
                    .hint(HINT_RCS)
                    .hint(HINT_DOCK)
                    .at(WRECK, "GREY MULE")
                    .on(EventConfig::OnDocked, [trainer_at(WRECK)]),
                Beat::new("Tow the Grey Mule to the YARD.")
                    .say(
                        "You are docked and fly both ships now. Together they are heavy, so slow \
                         down early. Fly to the YARD.",
                    )
                    .hint(HINT_DRIVE)
                    .reach(&yard),
                Beat::new("Take an item from the Grey Mule.")
                    .from(
                        CHIEF_ADLER,
                        "The Grey Mule has circuits in its cargo. Press {key:interface_toggle}, \
                         open Inventory, select the circuits, and press Take.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnTaken, [entity(WRECK)]),
                Beat::new("Strip or refurbish the Grey Mule.")
                    .from(
                        CHIEF_ADLER,
                        "Now you choose. Strip takes the ship apart and gives you its parts. \
                         Refurbish uses parts from your cargo, and the ship becomes yours.",
                    )
                    .say(
                        "Open Inventory and press Strip or Refurbish. Stay docked until it is \
                          done.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnStripped, [entity(ID_TRAINER)])
                    .on(EventConfig::OnRefurbished, [entity(WRECK)]),
            ],
            asides: vec![
                word(
                    "lost_the_tow",
                    4,
                    (EventConfig::OnUndocked, vec![trainer_at(WRECK)]),
                    RANGE_CONTROL,
                    "You undocked from the Grey Mule. Lock it, match its speed, and dock again.",
                ),
                word(
                    "stripped_her",
                    6,
                    (EventConfig::OnStripped, vec![entity(ID_TRAINER)]),
                    CHIEF_ADLER,
                    "The parts are in your cargo now.",
                ),
                word(
                    "refurbished_her",
                    6,
                    (EventConfig::OnRefurbished, vec![entity(WRECK)]),
                    CHIEF_ADLER,
                    "The Grey Mule is yours now. In Ships, you can switch to it or give it orders.",
                ),
            ],
            fails: vec![
                port.edge(),
                (
                    "broke_the_mule",
                    (EventConfig::OnDestroyed, vec![entity(WRECK)]),
                    "The Grey Mule was destroyed. Dock at less than 5 m/s.",
                ),
            ],
            won: (
                "Good work, Cadet. The lane is clear. Next, we have a station for you.",
                "You brought in the Grey Mule.",
            ),
        },
    }
}

/// The Old Watch: a dead station made alive, set to work, and defended.
pub(super) fn old_watch(_assets: &BaseContentAssets) -> Chapter {
    let port = super::CADET_STATION;
    let station = port.station;
    let ordered = |order: &str| [entity(station), field_is("order", order)];
    let mut pilot = port.berth(
        trainer_seven()
            .carry(items::PDC_ROUND, 1_000)
            .carry(items::FRAME, 2)
            .carry(items::IRON_PLATE, 4),
        COLLAR,
    );
    pilot.credits = 90_000;
    let mut stage = vec![pilot.spawn()];
    stage.extend(port.light("cadet_station", -30.0, COLD));
    let raider =
        |id: &str, name: &str, along: f32, beside: f32| drone(id, name, port.off(along, beside));
    Chapter {
        voice: RANGE_CONTROL,
        opening: Opening {
            place: "THE OLD WATCH",
            when: FLEET_YEAR,
            note: "A station without power.",
            camera: Meters3::new(130.0, 70.0, 180.0),
            talk: vec![
                (
                    RANGE_CONTROL,
                    "Trainer Seven, this station has had no power for ten years. Your map shows \
                     another name, but we call it the Old Watch. We want to use it again.",
                ),
                (
                    CHIEF_ADLER,
                    "I put two frames in your cargo. You need one to refurbish the station.",
                ),
            ],
        },
        next: None,
        level: Level {
            id: CADET_STATION_ID,
            name: "The Old Watch",
            description: "Refurbish a dead station, give it credits, start production, and defend \
                          it.",
            lost: "Your ship was destroyed. Starting again.",
            world: port.world(&[
                InterfaceFeatureType::Hull,
                InterfaceFeatureType::Inventory,
                InterfaceFeatureType::Ships,
                InterfaceFeatureType::Stations,
                InterfaceFeatureType::Production,
            ]),
            watches: vec![],
            stage,
            beats: vec![
                port.dock_beat(
                    "You are next to a free docking port. Lock the station and move closer with \
                     RCS. When the HUD turns green, press {key:dock}.",
                ),
                Beat::new("Refurbish the station.")
                    .from(
                        CHIEF_ADLER,
                        "Press {key:interface_toggle}, open Inventory, and press Refurbish. Then \
                         the station has power and is yours.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnRefurbished, [entity(station)]),
                Beat::new("Give the station credits.")
                    .say(
                        "The station needs credits to pay its crew and its production. Open \
                         Stations, type an amount, and press In.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnStationOrder, ordered("Transfer")),
                Beat::new("Start production.")
                    .say(
                        "Open Production. Select an empty slot of your station, then select a \
                         recipe. The station uses items from its own cargo.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnStationOrder, ordered("Make")),
                Beat::new("Undock from the station.")
                    .say(
                        "Two raiders are coming to attack the station. Press {key:dock} to undock.",
                    )
                    .hint(HINT_DOCK)
                    .on(EventConfig::OnUndocked, [trainer_at(station)]),
                Beat::new("Defeat both raiders.")
                    .say(
                        "Hold {key:combat_stance} and {key:radar_hold} to lock a raider, then hold \
                         {key:fire}.",
                    )
                    .open(raiders(
                        "raiders_wake",
                        10.0,
                        [
                            raider("raider_1", "Crow One", 2_900.0, 700.0),
                            raider("raider_2", "Crow Two", 3_300.0, -900.0),
                        ],
                    ))
                    .hint(HINT_AIM)
                    .hint(HINT_RADAR)
                    .hint(HINT_FIRE)
                    .at("raider_1", "CROW ONE")
                    .at("raider_2", "CROW TWO")
                    .on(EventConfig::OnDefeated, [entity("raider_1")])
                    .on(EventConfig::OnDefeated, [entity("raider_2")])
                    .times(2),
            ],
            asides: vec![],
            fails: vec![port.edge()],
            won: (
                "The station is safe, and you finished your training. Good work, Captain.",
                "The Old Watch is yours.",
            ),
        },
    }
}
