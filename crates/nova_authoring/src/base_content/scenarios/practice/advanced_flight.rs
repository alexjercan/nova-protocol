//! The practice levels of ADVANCED FLIGHT: roll, RCS, matched speed, a canceled
//! autopilot, docking and the helm.

use super::*;
use crate::base_content::{
    scenarios::{
        marks::Mark,
        staging::{
            cast::{trainer_at, ID_TRAINER},
            level::void,
            stage::*,
        },
        HINT_DOCK, HINT_GOTO, HINT_RADAR, HINT_RCS, HINT_STOP,
    },
    sections::REINFORCED_HULL_SECTION_ID,
    ships::*,
    BaseContentAssets,
};

/// Roll a wide ship through three slots.
pub(crate) const PRACTICE_ROLL_ID: &str = "base/practice_roll";
/// Move through a cargo rack that is too narrow to turn in.
pub(crate) const PRACTICE_RCS_ID: &str = "base/practice_rcs";
/// Match a ship that leaves, then one that comes from the other way.
pub(crate) const PRACTICE_MATCH_ID: &str = "base/practice_match";
/// Cancel a GOTO on the way.
pub(crate) const PRACTICE_CANCEL_ID: &str = "base/practice_cancel";
/// Dock, and let go again.
pub(crate) const PRACTICE_DOCK_ID: &str = "base/practice_dock";
/// Take the helm of a docked pair and tow it.
pub(crate) const PRACTICE_HELM_ID: &str = "base/practice_helm";

pub(super) fn levels(assets: &BaseContentAssets) -> Vec<Practice> {
    vec![
        roll(),
        rcs(),
        match_speed(assets),
        cancel(assets),
        dock(assets),
        helm(),
    ]
}

/// "Roll": a wide interceptor and three slots it only fits on edge. Each slot
/// leans another way.
fn roll() -> Practice {
    /// Half the width of a slot, to the face of its walls. The ship is 70 m
    /// wide.
    const HALF_GAP: f32 = 30.0;
    /// How far behind the middle of its walls a gate stands, so that a ship
    /// that has left the gate has left the walls.
    const BEHIND: Meters3 = at(0.0, 0.0, 14.0);
    const SLOTS: [(Mark, f32); 3] = [
        (
            Mark {
                id: "slot_1",
                label: "SLOT 1",
                position: at(0.0, 0.0, -700.0),
                area: Meters(8.0),
            },
            0.0,
        ),
        (
            Mark {
                id: "slot_2",
                label: "SLOT 2",
                position: at(0.0, 0.0, -1_500.0),
                area: Meters(8.0),
            },
            45.0,
        ),
        (
            Mark {
                id: "slot_3",
                label: "SLOT 3",
                position: at(0.0, 0.0, -2_300.0),
                area: Meters(8.0),
            },
            -30.0,
        ),
    ];
    let slot = |(mark, lean): &(Mark, f32)| {
        let turn = Quat::from_rotation_z(lean.to_radians());
        [(-1.0, "port"), (1.0, "starboard")].map(|(side, wall)| {
            Block::new(
                format!("{}_{wall}", mark.id),
                "Slipway Wall",
                REINFORCED_HULL_SECTION_ID,
                IVec3::new(3, 15, 2),
                mark.position + BEHIND + Meters3(turn * Vec3::X * side * (HALF_GAP + 15.0)),
            )
            .turned(turn)
            .spawn()
        })
    };
    let mut stage = vec![
        Pilot::new(INTERCEPTOR_SHIP_ID, NO_VERBS).spawn(),
        world(
            "roll_world",
            "Slate",
            PlanetType::BarrenRock,
            40,
            1_500.0,
            100.0,
            at(-1_200.0, 2_300.0, -6_500.0),
        ),
    ];
    stage.extend(SLOTS.iter().flat_map(slot));
    stage.extend(light("practice_roll", at(0.0, 0.0, -1_000.0), -10.0, NOON));

    Practice {
        id: PRACTICE_ROLL_ID,
        name: "Roll",
        description: "Roll a wide ship to fit through three narrow slots.",
        lost: "Your ship hit a wall. Starting again.",
        won: "Roll lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_ROLL],
        watches: vec![watch("bank", EntityProperty::Bank)],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 240.0,
                height: 75.0,
                from: 38.0,
                sweep: -56.0,
            },
            says: vec!["Welcome, Cadet. In this lesson, you learn how to do a barrel roll."],
            during: vec![],
        },
        steps: vec![
            Step::new("Roll your ship.")
                .say("Hold {key:roll_left} or {key:roll_right} to roll your ship.")
                .hint(HINT_ROLL)
                .once_true("bank > 20"),
            Step::new("Roll to fit through Slot 1.")
                .say("Try to match the opening in front of you.")
                .hint(HINT_ROLL)
                .pass(&SLOTS[0].0),
            Step::new("Roll to fit through Slot 2.")
                .say("Now roll to match the next opening.")
                .hint(HINT_ROLL)
                .pass(&SLOTS[1].0),
            Step::new("Roll to fit through Slot 3.")
                .say("Roll to match the last opening.")
                .hint(HINT_ROLL)
                .pass(&SLOTS[2].0),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Drill completed. Good job. Use roll whenever you need to change your ship's \
             rotation.",
        )),
    }
}

/// "RCS": a cargo rack, seen from the front like a maze. The tug is 100 m long,
/// 40 m wide and 20 m high, and each lane leaves it 15 m on both sides, so it
/// cannot turn in there: only a move to the side, up or down gets it out.
fn rcs() -> Practice {
    /// The bars on each side of the way through, by their left, right, bottom
    /// and top edge in cells. The bars of a side are one body.
    const SIDES: [(&str, [[i32; 4]; 5]); 2] = [
        (
            "rack_low",
            [
                [6, 28, -3, -2],
                [27, 28, -2, 10],
                [28, 33, 9, 10],
                [33, 34, -9, 10],
                [34, 50, -9, -8],
            ],
        ),
        (
            "rack_high",
            [
                [6, 20, 3, 4],
                [19, 20, 4, 15],
                [19, 42, 15, 16],
                [41, 42, -3, 15],
                [42, 50, -3, -2],
            ],
        ),
    ];
    const DEEP: i32 = 3;
    const CORNERS: [Mark; 5] = [
        corner("corner_1", "1", at(240.0, 0.0, 0.0)),
        corner("corner_2", "2", at(240.0, 120.0, 0.0)),
        corner("corner_3", "3", at(380.0, 120.0, 0.0)),
        corner("corner_4", "4", at(380.0, -60.0, 0.0)),
        corner("corner_5", "EXIT", at(580.0, -60.0, 0.0)),
    ];
    const fn corner(id: &'static str, label: &'static str, position: Meters3) -> Mark {
        Mark {
            id,
            label,
            position,
            area: Meters(16.0),
        }
    }

    let mut stage = vec![
        Pilot::new(
            MINING_TUG_SHIP_ID,
            ShipCapabilities {
                rcs_enabled: true,
                ..NO_VERBS
            },
        )
        .spawn(),
        world(
            "rcs_world",
            "Ember",
            PlanetType::Volcanic,
            3,
            1_300.0,
            100.0,
            at(1_900.0, -1_200.0, -5_000.0),
        ),
    ];
    stage.extend(SIDES.map(|(id, [first, bars @ ..])| {
        let low = |[left, _, bottom, _]: [i32; 4]| IVec3::new(left, bottom, 0);
        let size =
            |[left, right, bottom, top]: [i32; 4]| IVec3::new(right - left, top - bottom, DEEP);
        // The place of a block is the centre of its middle cell.
        let middle = low(first) + (size(first) - IVec3::ONE) / 2;
        let place = at(
            middle.x as f32 * 10.0 + 5.0,
            middle.y as f32 * 10.0 + 5.0,
            0.0,
        );
        bars.into_iter()
            .fold(
                Block::new(
                    id,
                    "Cargo Rack",
                    REINFORCED_HULL_SECTION_ID,
                    size(first),
                    place,
                ),
                |rack, bar| rack.joined(low(bar) - low(first), size(bar)),
            )
            .moored(IVec3::new(10, 0, 1))
            .spawn()
    }));
    stage.extend(light("practice_rcs", at(300.0, 0.0, 0.0), 10.0, DUSK));

    let leg = |nth: usize, task: &'static str| Step::new(task).hint(HINT_RCS).reach(&CORNERS[nth]);
    Practice {
        id: PRACTICE_RCS_ID,
        name: "RCS",
        description: "Move a long tug through a cargo rack. There is no room to turn.",
        lost: "Your tug came apart in the rack. Starting again.",
        won: "RCS lesson complete.",
        world: void(&[]),
        keys: &[HINT_RCS],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "rack_low",
                radius: 850.0,
                height: 95.0,
                from: -10.0,
                sweep: 20.0,
            },
            says: vec![
                "Welcome, Cadet. In this drill, you learn how to move the ship without using the \
                 main thrusters. There is no room to turn here, so use RCS.",
            ],
            during: vec![],
        },
        steps: vec![
            leg(0, "Move right to 1.")
                .say(
                    "Hold {key:rcs_modifier} and push the {look} to the right. The ship starts to \
                     move.",
                )
                .then(
                    "Remember, nothing slows you down in space. To stop moving, counter with RCS \
                     in the other direction.",
                ),
            leg(1, "Move up to 2.")
                .say("Now we need to go up. Hold {key:rcs_modifier} and use the mouse wheel."),
            leg(2, "Move right to 3.").say("You're a natural. Now just continue."),
            leg(3, "Move down to 4.").say("Good. Now continue to 4."),
            leg(4, "Move right to the exit.").say("You are close. Keep going."),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Well done, Cadet. I have seen captains cry in that gap.",
        )),
    }
}

/// "Match speed": two ships on one lane, in opposite directions. The speed
/// taken from the first is the wrong one twice over for the second.
fn match_speed(assets: &BaseContentAssets) -> Practice {
    // RCS alone flies a MATCH, and its supply is 300 m/s. The second match
    // takes the sum of both speeds.
    const EARLY_SPEED: f64 = 60.0;
    const LATE_SPEED: f64 = 80.0;
    // 1 once the ship coasts at its speed.
    const EARLY_COASTS: &str = "early_coasts";
    const LATE_COASTS: &str = "late_coasts";

    let mut stage = vec![
        Pilot::new(
            INTERCEPTOR_SHIP_ID,
            ShipCapabilities {
                lock_enabled: true,
                stop_enabled: true,
                rcs_enabled: true,
                ..NO_VERBS
            },
        )
        .spawn(),
        // Both cross in front of the player, so that their way shows.
        Hull::new(
            "outbound",
            "Early Tide",
            LIGHT_FREIGHTER_SHIP_ID,
            at(-1_000.0, 40.0, -700.0),
        )
        .turned(facing(Vec3::X))
        .spawn(),
        Hull::new(
            "inbound",
            "Late Tide",
            SALVAGE_HAULER_SHIP_ID,
            at(6_000.0, 90.0, -1_300.0),
        )
        .turned(facing(Vec3::NEG_X))
        .spawn(),
        world(
            "lane_world",
            "Lantern",
            PlanetType::Temperate,
            23,
            1_500.0,
            100.0,
            at(3_800.0, -500.0, -4_800.0),
        ),
        field(
            &assets.asteroid_texture,
            "lane_rock_",
            RockType::Stone,
            30,
            (14.0, 40.0),
            at(-3_200.0, -1_400.0, -6_000.0),
            at(-1_500.0, 1_400.0, 800.0),
        ),
        set_number(EARLY_COASTS, 0.0),
        set_number(LATE_COASTS, 0.0),
    ];
    stage.extend(light("practice_match", at(0.0, 0.0, -2_000.0), 45.0, NOON));

    let lock = |task: &'static str, id: &'static str, label: &'static str| {
        Step::new(task)
            .hint(HINT_RADAR)
            .at(id, label)
            .on(EventConfig::OnTravelLockStart, [trainer_at(id)])
    };
    // A match with a ship that still gains speed does not last, so it does not
    // count.
    let matched = |task: &'static str, id: &'static str, label: &'static str, coasts: &str| {
        Step::new(task)
            .hint(HINT_RCS)
            .hint(HINT_STOP)
            .at(id, label)
            .on(
                EventConfig::OnMatchComplete,
                [trainer_at(id), number_equals(coasts, 1.0)],
            )
    };
    // Far enough that the ship never starts to brake before it coasts.
    let leaves = |ship: &'static str, position: Meters3| {
        EventActionConfig::MoveShipTo(MoveShipToActionConfig {
            order: format!("{ship}_leaves"),
            ship: ship.to_string(),
            position,
            arrival_standoff: None,
        })
    };
    // A ship keeps its speed when its order is taken away.
    let coasts = |ship: &'static str, variable: &'static str, speed: f64, coasts: &'static str| {
        once(
            coasts,
            EventConfig::OnUpdate,
            vec![number_greater_than(variable, speed)],
            vec![
                EventActionConfig::ClearShipOrder(ClearShipOrderActionConfig {
                    ship: ship.to_string(),
                }),
                set_number(coasts, 1.0),
            ],
        )
    };
    Practice {
        id: PRACTICE_MATCH_ID,
        name: "Match speed",
        description: "Match the speed of a ship that leaves, then of one that comes from the \
                      other way.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Match speed lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_RADAR, HINT_RCS, HINT_STOP],
        watches: vec![
            watch_on("early_speed", "outbound", EntityProperty::Speed),
            watch_on("late_speed", "inbound", EntityProperty::Speed),
        ],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 220.0,
                height: 45.0,
                from: 64.0,
                sweep: -16.0,
            },
            says: vec![
                "Welcome, Cadet. In this drill, you learn how to match speed with another ship.",
            ],
            during: vec![],
        },
        steps: vec![
            lock("Lock the Early Tide.", "outbound", "EARLY TIDE")
                .open([leaves("outbound", at(60_000.0, 40.0, -700.0))])
                .say(
                    "The Early Tide is leaving. Point at it and hold {key:radar_hold} to lock it.",
                ),
            matched(
                "Match the speed of the Early Tide.",
                "outbound",
                "EARLY TIDE",
                EARLY_COASTS,
            )
            .say(
                "It moves and you stand still. To match its speed, hold {key:rcs_modifier} and \
                 press {key:autopilot_stop}.",
            )
            .then("Looks like it stopped, right? You both have the same speed."),
            lock("Lock the Late Tide.", "inbound", "LATE TIDE")
                .open([leaves("inbound", at(-60_000.0, 90.0, -1_300.0))])
                .say("The Late Tide comes from the other way. Lock it with {key:radar_hold}."),
            matched(
                "Match the speed of the Late Tide.",
                "inbound",
                "LATE TIDE",
                LATE_COASTS,
            )
            .say("Now match speed with it. This one takes a bit longer."),
        ],
        asides: vec![
            coasts("outbound", "early_speed", EARLY_SPEED, EARLY_COASTS),
            coasts("inbound", "late_speed", LATE_SPEED, LATE_COASTS),
        ],
        fails: vec![],
        endings: Ending::plain(Some(
            "Use this every time you want to get close to something that moves.",
        )),
    }
}

/// "Cancel autopilot": a GOTO that is too long to wait for, canceled on the way.
fn cancel(assets: &BaseContentAssets) -> Practice {
    // Far enough that a player who reads every line is still on the way.
    const RELAY: Meters3 = at(0.0, 0.0, -16_000.0);

    let mut stage = vec![
        Pilot::new(
            PATROL_PICKET_SHIP_ID,
            // No STOP: it would end the GOTO with no cancel.
            ShipCapabilities {
                lock_enabled: true,
                goto_enabled: true,
                ..NO_VERBS
            },
        )
        .spawn(),
        // A beacon and no hull: the radar does not find a ship this far away.
        // The radar finds a plain beacon at 12 km at most, so this one is louder.
        spawn_object(ScenarioObjectConfig {
            base: base("relay", "RELAY 9", RELAY, Quat::IDENTITY),
            kind: ScenarioObjectKind::Beacon(BeaconConfig {
                label: "RELAY 9".to_string(),
                radius: Meters(20.0),
                color: Color::srgb(1.0, 0.5, 0.2),
                area_radius: None,
                lock_signature: Some(Meters(700.0)),
            }),
        }),
        area("on_the_way", at(0.0, 0.0, -1_100.0), 500.0),
        field(
            &assets.asteroid_texture,
            "relay_rock_",
            RockType::Carbon,
            40,
            (20.0, 60.0),
            at(-2_000.0, -1_300.0, -17_800.0),
            at(2_000.0, 1_300.0, -16_500.0),
        ),
    ];
    stage.extend(light(
        "practice_cancel",
        at(0.0, 0.0, -8_000.0),
        100.0,
        COLD,
    ));

    Practice {
        id: PRACTICE_CANCEL_ID,
        name: "Cancel autopilot",
        description: "Start a GOTO to a faraway relay and cancel it on the way.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Cancel autopilot lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_RADAR, HINT_GOTO, HINT_CANCEL],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 200.0,
                height: 50.0,
                from: 40.0,
                sweep: -65.0,
            },
            says: vec!["Welcome, Cadet. In this lesson, you learn how to cancel autopilot orders."],
            during: vec![],
        },
        steps: vec![
            Step::new("Lock Relay 9.")
                .say("Relay 9 is far away, straight ahead. Lock it with {key:radar_hold}.")
                .hint(HINT_RADAR)
                .at("relay", "RELAY 9")
                .on(EventConfig::OnTravelLockStart, [trainer_at("relay")]),
            Step::new("Start a GOTO to Relay 9.")
                .say("Press {key:autopilot_goto} to fly there.")
                .hint(HINT_GOTO)
                .at("relay", "RELAY 9")
                .on(EventConfig::OnEnter, [trainer_at("on_the_way")]),
            Step::new("Cancel the autopilot.")
                .say("Now cancel the run with {key:autopilot_off} or any thrust key.")
                .hint(HINT_CANCEL)
                .on(EventConfig::OnAutopilotCanceled, [entity(ID_TRAINER)]),
        ],
        asides: vec![],
        fails: vec![(
            "reached_the_relay",
            (EventConfig::OnGotoComplete, vec![trainer_at("relay")]),
            "The ship reached Relay 9. Cancel the autopilot on the way.",
        )],
        endings: Ending::plain(Some(
            "Well done, Cadet. You can cancel an autopilot order at any time.",
        )),
    }
}

/// "Docking": one approach by hand, beside a supply ship that lies still.
fn dock(assets: &BaseContentAssets) -> Practice {
    const DEPOT: &str = "supply_ship";

    let mut stage = vec![
        Pilot::new(
            LIGHT_FREIGHTER_SHIP_ID,
            ShipCapabilities {
                lock_enabled: true,
                rcs_enabled: true,
                stop_enabled: true,
                dock_enabled: true,
                ..NO_VERBS
            },
        )
        .spawn(),
        Hull::new(
            DEPOT,
            "Aunt Rosa",
            LIGHT_FREIGHTER_SHIP_ID,
            at(-230.0, 40.0, -330.0),
        )
        .turned(Quat::from_rotation_y(std::f32::consts::PI - 0.3))
        .crewed()
        .spawn(),
        world(
            "dock_world",
            "Haven",
            PlanetType::Temperate,
            8,
            1_800.0,
            100.0,
            at(2_600.0, -800.0, -6_000.0),
        ),
        field(
            &assets.asteroid_texture,
            "dock_rock_",
            RockType::Stone,
            24,
            (16.0, 46.0),
            at(-3_000.0, -1_400.0, -5_000.0),
            at(-1_000.0, 1_400.0, -2_400.0),
        ),
    ];
    stage.extend(light("practice_dock", at(-100.0, 0.0, -300.0), 20.0, NOON));

    Practice {
        id: PRACTICE_DOCK_ID,
        name: "Docking",
        description: "Dock with a supply ship, then undock.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Docking lesson complete.",
        world: void(&[]),
        keys: &[
            HINT_LOOK, HINT_DRIVE, HINT_ROLL, HINT_STOP, HINT_RCS, HINT_RADAR, HINT_DOCK,
        ],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: DEPOT,
                // The docking port of the ship looks out at 73 degrees.
                radius: 830.0,
                height: 75.0,
                from: 56.0,
                sweep: 22.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you learn how to dock.",
                "This is the Aunt Rosa, our supply ship.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Lock the Aunt Rosa.")
                .say("Lock the Aunt Rosa and get close to it.")
                .hint(HINT_RADAR)
                .at(DEPOT, "AUNT ROSA")
                .on(EventConfig::OnTravelLockStart, [trainer_at(DEPOT)]),
            Step::new("Dock with the Aunt Rosa.")
                .say(
                    "Match the orientation and position of the docking ports between the two \
                     ships. The HUD shows when you are aligned. When it turns green, press \
                     {key:dock}.",
                )
                .hint(HINT_RCS)
                .hint(HINT_DOCK)
                .at(DEPOT, "AUNT ROSA")
                .on(EventConfig::OnDocked, [trainer_at(DEPOT)])
                .then("The two ships are docked. Now we are ready to transfer supplies."),
            Step::new("Undock from the Aunt Rosa.")
                .say("To undock, press {key:dock} again.")
                .hint(HINT_DOCK)
                .on(EventConfig::OnUndocked, [trainer_at(DEPOT)]),
        ],
        asides: vec![],
        fails: vec![(
            "broke_the_supply_ship",
            (EventConfig::OnDestroyed, vec![entity(DEPOT)]),
            "You broke the Aunt Rosa. Come in slower.",
        )],
        endings: Ending::plain(Some("Nice docking, Cadet. Not a single scratch.")),
    }
}

/// "HELM": a freighter with a dead drive, and the station that can fix it.
fn helm() -> Practice {
    const PATIENT: &str = "stalled_freighter";
    const YARD: Meters3 = at(420.0, -60.0, -2_100.0);
    const BERTH: Mark = Mark {
        id: "berth",
        label: "BERTH",
        position: at(120.0, 0.0, -1_600.0),
        area: Meters(170.0),
    };

    let mut stage = vec![
        Pilot::new(
            LIGHT_FREIGHTER_SHIP_ID,
            ShipCapabilities {
                lock_enabled: true,
                rcs_enabled: true,
                stop_enabled: true,
                dock_enabled: true,
                ..NO_VERBS
            },
        )
        .spawn(),
        Hull::new(
            PATIENT,
            "Patient Anna",
            LIGHT_FREIGHTER_SHIP_ID,
            at(210.0, -20.0, -260.0),
        )
        .turned(Quat::from_rotation_y(0.25))
        .crewed()
        .spawn(),
        training_station(STATION, "Repair Yard", YARD),
        world(
            "helm_world",
            "Copper",
            PlanetType::DustWorld,
            14,
            1_500.0,
            100.0,
            at(-3_000.0, 900.0, -5_200.0),
        ),
    ];
    stage.extend(light("practice_helm", at(200.0, 0.0, -900.0), -40.0, DUSK));

    Practice {
        id: PRACTICE_HELM_ID,
        name: "HELM",
        description: "Dock with a ship that cannot fly and tow it to the repair yard.",
        lost: "Your ship was destroyed. Starting again.",
        won: "HELM lesson complete.",
        world: void(&[]),
        keys: &[
            HINT_LOOK, HINT_DRIVE, HINT_ROLL, HINT_STOP, HINT_RCS, HINT_RADAR, HINT_DOCK, HINT_HELM,
        ],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: PATIENT,
                radius: 920.0,
                height: 130.0,
                from: -8.0,
                sweep: 20.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you learn how to take control of another ship.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Dock with the Patient Anna.")
                .say("First, dock with the ship.")
                .hint(HINT_RADAR)
                .hint(HINT_RCS)
                .hint(HINT_DOCK)
                .at(PATIENT, "PATIENT ANNA")
                .on(EventConfig::OnDocked, [trainer_at(PATIENT)]),
            Step::new("Take the helm.")
                .say("Now we are docked. To take over the ship, press {key:dock_helm}.")
                .hint(HINT_HELM)
                .on(EventConfig::OnHelmTaken, [trainer_at(PATIENT)]),
            Step::new("Tow the Patient Anna to the berth.")
                .say("Now you can fly both ships together. Take them to the repair yard.")
                .hint(HINT_DRIVE)
                .reach(&BERTH),
        ],
        asides: vec![nudge(
            "lost_the_tow",
            3,
            (EventConfig::OnUndocked, vec![trainer_at(PATIENT)]),
            "Oops, you let her go. Dock again and take the helm.",
        )],
        fails: vec![(
            "broke_the_patient",
            (EventConfig::OnDestroyed, vec![entity(PATIENT)]),
            "The Patient Anna is lost. Come in slower.",
        )],
        endings: Ending::plain(Some("Good job, Cadet. The crew says thanks.")),
    }
}
