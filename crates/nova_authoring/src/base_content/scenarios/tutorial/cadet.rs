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
            note: "First day in the seat.",
            camera: Meters3::new(-140.0, 50.0, 160.0),
            talk: vec![
                (
                    RANGE_CONTROL,
                    "Good morning, cadet. This is the gunnery range. Today you learn to fly, and \
                     then to shoot.",
                ),
                (
                    CHIEF_ADLER,
                    "Chief Adler, from the hangar. Your ship is Trainer Seven. It has more rust \
                     than paint, but it always comes home.",
                ),
                (PLAYER, "Trainer Seven is ready. I think."),
            ],
        },
        next: Some(CADET_WRECK_ID),
        level: Level {
            id: TUTORIAL_SCENARIO_ID,
            name: "Basic Training",
            description: "Learn every control of a rusty trainer, one at a time, then fight two \
                          drones.",
            lost: "Trainer Seven is lost. The chief has another one.",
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
                Beat::new("Turn to mark ALPHA and fly to it.")
                    .say(
                        "Mark ALPHA is ahead of you on the left. Move the mouse to turn the nose \
                         to it, then hold {key:main_drive} to thrust.",
                    )
                    .say("The drive pushes only where the nose points. Let go of it when you are fast enough.")
                    .hint(HINT_DRIVE)
                    .reach(&ALPHA),
                Beat::new("Give the STOP order.")
                    .say(
                        "You are at ALPHA, and you still move: out here nothing slows you down. \
                         Give the STOP order and take your hands off the drive.",
                    )
                    .open(grant(VerbType::Stop))
                    .hint(HINT_STOP)
                    .on(EventConfig::OnStopComplete, [entity(ID_TRAINER)]),
                Beat::new("Roll the ship onto its side.")
                    .say(
                        "At rest. Now roll. The two roll keys turn the ship around its own nose. \
                         Hold one until the wings stand upright.",
                    )
                    .hint(HINT_ROLL)
                    .on(EventConfig::OnUpdate, [number_greater_than(BANK, 60.0)]),
                Beat::new("Roll back until the wings are level.")
                    .from(
                        CHIEF_ADLER,
                        "Hear that? Only a loose spanner. Now roll back until she is level.",
                    )
                    .hint(HINT_ROLL)
                    .on(EventConfig::OnUpdate, [number_less_than(BANK, 15.0)]),
                Beat::new("Use RCS to slide to mark BRAVO.")
                    .say(
                        "The small jets are called RCS. Hold the RCS key and move the mouse: the \
                         ship slides and does not turn. The mouse wheel moves it up and down.",
                    )
                    .say("Slide to mark BRAVO. Be gentle, the jets are strong.")
                    .open(grant(VerbType::Rcs))
                    .hint(HINT_RCS)
                    .reach(&BRAVO),
                Beat::new("Hold RADAR on the planetoid to lock it.")
                    .say(
                        "That is flying by hand. The flight computer can do more, but it needs a \
                         target. Point the view at the planetoid and hold RADAR until the white \
                         lock closes.",
                    )
                    .open(grant(VerbType::Lock))
                    .hint(HINT_RADAR)
                    .at(ID_PLANETOID, PLANETOID_LABEL)
                    .on(EventConfig::OnTravelLockStart, [trainer_at(ID_PLANETOID)]),
                Beat::new("Press GOTO and let the computer fly.")
                    .say(
                        "Locked. Now press GOTO. The computer turns, burns, and stops close to \
                         the target. If you touch the drive, you have the helm again.",
                    )
                    .open(grant(VerbType::Goto))
                    .hint(HINT_GOTO)
                    .at(ID_PLANETOID, PLANETOID_LABEL)
                    .on(EventConfig::OnGotoComplete, [trainer_at(ID_PLANETOID)]),
                Beat::new("Press ORBIT now.")
                    .say(
                        "The planetoid pulls you down. Press ORBIT, and the computer flies a ring \
                         around it.",
                    )
                    .open(grant(VerbType::Orbit))
                    .hint(HINT_ORBIT)
                    .at(ID_PLANETOID, PLANETOID_LABEL)
                    .on(EventConfig::OnOrbitStable, [trainer_at(ID_PLANETOID)]),
                Beat::new("Go back to the range: lock CHARLIE, then GOTO.")
                    .say(
                        "A clean orbit. It costs no fuel and it goes on until you do something \
                         else. Now come back: lock the buoy CHARLIE and use GOTO.",
                    )
                    .hint(HINT_RADAR)
                    .hint(HINT_GOTO)
                    .reach(&MARK_CHARLIE),
                Beat::new("Raise your weapons and lock Target 1.")
                    .say(
                        "Now the gun. Raise your weapons and hold RADAR on Target 1. With the \
                         weapons up, the lock is red and the gun follows it.",
                    )
                    .open([target(1)])
                    .hint(HINT_AIM)
                    .hint(HINT_RADAR)
                    .at(&target_id(1), &target_label(1))
                    .on(EventConfig::OnCombatLockStart, [trainer_at(target_id(1))]),
                Beat::new("Shoot Target 1 to pieces.")
                    .say("Fire. Short bursts: the gun has 500 rounds and then it must reload.")
                    .hint(HINT_AIM)
                    .hint(HINT_FIRE)
                    .at(&target_id(1), &target_label(1))
                    .on(EventConfig::OnDestroyed, [entity(target_id(1))]),
                Beat::new("Destroy Target 2 and Target 3.")
                    .say(
                        "One down. Two more stand further out. The gun reaches 2 kilometers, so \
                         go closer when your rounds fall short.",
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
                        "Good shooting. Now two that shoot back. They are light, and their guns \
                         are nearly empty. Lock one, keep moving, and fire.",
                    )
                    .from(CHIEF_ADLER, "Bring my ship back in one piece, cadet. Or in two large ones.")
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
                    (EventConfig::OnCombatLockStart, vec![trainer_at(ID_PLANETOID)]),
                    RANGE_CONTROL,
                    "That lock is red, for the gun. Lower your weapons and hold RADAR again: the \
                     computer flies only to a white lock.",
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
                "Both drones are out. You can fly and you can shoot, cadet. Tomorrow you get real \
                 work.",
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
            note: "Something large is loose.",
            camera: Meters3::new(150.0, 60.0, 170.0),
            talk: vec![
                (
                    RANGE_CONTROL,
                    "Trainer Seven, an old freighter drifts through our lane. Nobody is aboard. \
                     Go and catch it before it hits something.",
                ),
                (
                    CHIEF_ADLER,
                    "The Grey Mule. I served on her. Bring her in, cadet, and be polite.",
                ),
            ],
        },
        next: Some(CADET_STATION_ID),
        level: Level {
            id: CADET_WRECK_ID,
            name: "The Grey Mule",
            description: "Catch a drifting wreck, tow it in, and decide what becomes of it.",
            lost: "Trainer Seven is lost. Come in slower.",
            world: port.world(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Inventory]),
            watches: vec![],
            stage,
            beats: vec![
                Beat::new("Lock the wreck Grey Mule.")
                    .say(
                        "There she is, moving at 9 meters per second. Hold RADAR on her with your \
                         weapons lowered.",
                    )
                    .hint(HINT_RADAR)
                    .at(WRECK, "GREY MULE")
                    .on(EventConfig::OnTravelLockStart, [trainer_at(WRECK)]),
                Beat::new("Match her speed: hold RCS and give the STOP order.")
                    .say(
                        "STOP alone would stop you in space, and she would leave. Hold the RCS key \
                         and then give the STOP order. Your ship takes the speed of the locked \
                         ship.",
                    )
                    .hint(HINT_RCS)
                    .hint(HINT_STOP)
                    .at(WRECK, "GREY MULE")
                    .on(EventConfig::OnMatchComplete, [trainer_at(WRECK)]),
                Beat::new("Bring port to port with RCS, then DOCK.")
                    .say(
                        "Now she stands still beside you, and both of you move. Your docking port \
                         is on your left side. Hers is on her left too.",
                    )
                    .say(
                        "Close to her you see a cross on each port. Turn until they face each \
                         other, slide in with RCS, and press DOCK when they are green.",
                    )
                    .hint(HINT_RCS)
                    .hint(HINT_DOCK)
                    .at(WRECK, "GREY MULE")
                    .on(EventConfig::OnDocked, [trainer_at(WRECK)]),
                Beat::new("Tow the Grey Mule to the YARD.")
                    .say(
                        "Docked. A wreck has no pilot, so you have the helm of both ships now. \
                         Tow her to the YARD. The pair is heavy: turn early and slow down early.",
                    )
                    .hint(HINT_DRIVE)
                    .reach(&yard),
                Beat::new("In Inventory, take something out of her cargo.")
                    .from(
                        CHIEF_ADLER,
                        "Good towing. There should be circuits in her cargo. Open the interface, \
                         go to Inventory, pick them on her side, and press Take.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnTaken, [entity(WRECK)]),
                Beat::new("Your choice: Strip her for parts, or Refurbish her.")
                    .from(
                        CHIEF_ADLER,
                        "Now decide, cadet. Strip takes her apart, and you keep the parts. \
                         Refurbish spends the parts in your cargo, and then she flies again, for \
                         you.",
                    )
                    .say("Both buttons are in Inventory. Stay docked until the work is done.")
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
                    "You let go of her. Lock her, match her speed, and dock again.",
                ),
                word(
                    "stripped_her",
                    6,
                    (EventConfig::OnStripped, vec![entity(ID_TRAINER)]),
                    CHIEF_ADLER,
                    "Goodbye, old girl. Those parts will keep other ships alive.",
                ),
                word(
                    "refurbished_her",
                    6,
                    (EventConfig::OnRefurbished, vec![entity(WRECK)]),
                    CHIEF_ADLER,
                    "Listen to that. She runs. In Ships you can switch to her or give her orders.",
                ),
            ],
            fails: vec![
                port.edge(),
                (
                    "broke_the_mule",
                    (EventConfig::OnDestroyed, vec![entity(WRECK)]),
                    "The Grey Mule is lost. Come in slower than 5 meters per second.",
                ),
            ],
            won: (
                "The lane is clear, and the choice was yours to make. Get some sleep. We have a \
                 bigger wreck for you.",
                "The Grey Mule is in.",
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
            note: "No light in any window.",
            camera: Meters3::new(130.0, 70.0, 180.0),
            talk: vec![
                (
                    RANGE_CONTROL,
                    "Trainer Seven, this station has been dark for ten years. Your charts use \
                     another name, but to the fleet it is the Old Watch. We want it back, and \
                     cheap. So we send you.",
                ),
                (
                    CHIEF_ADLER,
                    "I put two frames in your cargo. The hull is whole, so one frame brings the \
                     power back.",
                ),
            ],
        },
        next: None,
        level: Level {
            id: CADET_STATION_ID,
            name: "The Old Watch",
            description: "Wake a dead station, make it yours, set it to work, and defend it.",
            lost: "Trainer Seven is lost. Starting the chapter again.",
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
                    "You wait right at a free port. Lock the station, slide over with RCS, and \
                     press DOCK when the crosses are green.",
                ),
                Beat::new("In Inventory, refurbish the station.")
                    .from(
                        CHIEF_ADLER,
                        "Open Inventory and press Refurbish. The frame goes in, the reactor wakes \
                         up, and the station is yours.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnRefurbished, [entity(station)]),
                Beat::new("In Stations, put credits in its balance.")
                    .say(
                        "It has power, and it has an owner: you. A station pays its own crew and \
                         its own recipes. Open Stations, type an amount, and press In. The \
                         pencil there gives it its old name back.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnStationOrder, ordered("Transfer")),
                Beat::new("In Production, pick a recipe for a slot.")
                    .say(
                        "Now give it work. Open Production, pick a slot of this station, and pick \
                         a recipe. It makes that again and again from its own cargo.",
                    )
                    .hint(HINT_INTERFACE)
                    .on(EventConfig::OnStationOrder, ordered("Make")),
                Beat::new("Press DOCK to let go of the station.")
                    .say(
                        "It works for you now, also while you are away. Wait. Radar shows two \
                         contacts, and they do not answer. Let go of the station and turn to them.",
                    )
                    .hint(HINT_DOCK)
                    .on(EventConfig::OnUndocked, [trainer_at(station)]),
                Beat::new("Defend the station: defeat both raiders.")
                    .say(
                        "Raiders. They saw the lights come on. Raise your weapons, lock one, and \
                         stay between them and the station.",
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
                "The Old Watch has light, work, and somebody who defends it. You are not a cadet \
                 any more, captain.",
                "The Old Watch is yours.",
            ),
        },
    }
}
