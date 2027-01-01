//! Spare Parts: find a matching transport wreck, then salvage supplies under cover.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;
use nova_sound::prelude::SoundCategoryType;

use super::{
    detection_calls, first_suspicion, flag, playlist, slow_morning_after_the_raid, watch, DETECTED,
    FIRST_CONTACT_ID, LOST, SCRAPYARD_ID, SPOTTED,
};
use crate::{
    base_content::{
        items,
        scenarios::{
            marks::Mark,
            pacing::{read_secs, talk},
            practice::training_station,
            staging::{
                before_beat,
                cast::{trainer_at, ID_TRAINER, PLAYER, WICK},
                in_beat,
                level::{void, Beat, Chapter, Level, Opening},
                once,
                stage::*,
            },
        },
        sections::{BASIC_CONTROLLER_SECTION_ID, REINFORCED_HULL_SECTION_ID},
        ships::{
            section_offset, turret_damage, BLOCK_PORT_COLLAR_SECTION_ID, BULK_HAULER_WRECK_SHIP_ID,
            CONVOY_TRANSPORT_SHIP_ID, CONVOY_WRECK_BOW_SHIP_ID, CONVOY_WRECK_STERN_SHIP_ID,
            FREIGHTER_DERELICT_SHIP_ID,
        },
        BaseContentAssets,
    },
    scenario_helpers::prelude::*,
};

const WRECK: &str = "second_helping";
const SUPPLY_WRECK: &str = "yard_supply_wreck";
const PLATES: &str = "plates";
const ROUNDS: &str = "rounds";
const REPAIRED: &str = "repaired";
const SCANNED: &str = "scanned";
const RATIONS: &str = "rations";
const COMPONENTS: &str = "components";
const CREDITS: &str = "credits";

const SCAN: Mark = Mark {
    id: "yard_scan",
    label: "SCAN AREA",
    position: Meters3::new(0.0, 0.0, -640.0),
    area: Meters(160.0),
};
/// Far enough from the first wreck to turn the ship, and on the straight way to
/// [`COVER`].
const CLEAR_OF_WRECK: Mark = Mark {
    id: "yard_clear_of_wreck",
    label: "CLEAR",
    position: Meters3::new(40.0, 0.0, -1_500.0),
    area: Meters(60.0),
};
const COVER: Mark = Mark {
    id: "yard_cover",
    label: "COVER",
    position: Meters3::new(100.0, 0.0, -2_500.0),
    area: Meters(140.0),
};
const APPROACH: Mark = Mark {
    id: "wreck_approach",
    label: "WRECK APPROACH",
    position: Meters3::new(-45.0, 0.0, -1_460.0),
    area: Meters(90.0),
};
const DOCKING: &str = "wreck_docking_brief";
/// The numbers of the tasks that something beside the script asks about.
const STOP_BEAT: f64 = 5.0;
const REPAIR_BEAT: f64 = 8.0;
const LAST_BEAT: f64 = 13.0;
/// Where the ship comes in, and how fast.
const ARRIVAL_AT: Meters3 = Meters3::new(0.0, 0.0, 1_500.0);
const ARRIVAL_SPEED: f32 = 130.0;

pub(super) fn chapter(assets: &BaseContentAssets) -> Chapter {
    Chapter {
        voice: WICK,
        music: playlist(
            &["base/little_blue_speck", "base/uncharted"],
            MusicInCombatType::Yield,
        ),
        opening: Opening {
            title: "SPARE PARTS",
            lines: ["Location: Scrapyard", "Later that day"],
            camera: Meters3::new(-240.0, 135.0, 380.0),
            talk: vec![
                (WICK, "We are at the scrapyard. Reducing speed."),
                (PLAYER, "It looks abandoned."),
                (
                    WICK,
                    "This scrapyard was closed 12 years ago. The company left the wrecks here.",
                ),
                (PLAYER, "How is the leak?"),
                (
                    WICK,
                    "We are at 2.5 percent oxygen. We need approximately 10 hull plates to get \
                     stable.",
                ),
                (
                    WICK,
                    "I will scan the scrapyard for a hull that matches ours. {goal}Repair the \
                     ship.{/goal}",
                ),
            ],
            shots: vec![],
            arrives_facing: Some(SCAN.position),
            cues: vec![],
        },
        next: Some(FIRST_CONTACT_ID),
        level: Level {
            id: SCRAPYARD_ID,
            name: "Spare parts",
            description: "Repair your ship and salvage supplies while using rocks as cover \
                        from the yard sentries.",
            lost: LOST,
            world: void(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Inventory]),
            watches: vec![
                watch(PLATES, EntityProperty::Items(items::HULL_PLATE.into())),
                watch(ROUNDS, EntityProperty::Items(items::PDC_ROUND.into())),
                watch(RATIONS, EntityProperty::Items(items::RATIONS.into())),
                watch(COMPONENTS, EntityProperty::Items(items::MECHANISM.into())),
                watch(CREDITS, EntityProperty::Credits),
                watch(DETECTED, EntityProperty::Detection),
            ],
            stage: yard(assets),
            beats: vec![
                Beat::new("Fly to the SCAN AREA marker.").reach(&SCAN),
                Beat::new("")
                    .say("Scanning nearby wrecks for a hull that matches ours...")
                    .open(scan(assets))
                    .on(EventConfig::OnUpdate, [number_greater_than(SCANNED, 0.5)]),
                Beat::new("Hold {key:radar_hold} on the wreck to lock it.")
                    .after(2.0, &[])
                    .say("Match found: one bulk hauler. Hull plates on board: 24. Lock it.")
                    .ribbon(&["RADAR"])
                    .at(WRECK, "WRECK")
                    .on(EventConfig::OnTravelLockStart, [trainer_at(WRECK)]),
                Beat::new("Hold {key:rcs_modifier} and move the {look} to slide closer.")
                    .say("Target locked. Bring us near its dock.")
                    .ribbon(&["RCS"])
                    .at(WRECK, "WRECK")
                    .open([APPROACH.raise_gate()])
                    .close([despawn_object(APPROACH.gate_id())])
                    .on(EventConfig::OnEnter, [APPROACH.entered_by(ID_TRAINER)]),
                Beat::new("Press {key:autopilot_stop} to stop.")
                    .say("Distance is sufficient.")
                    .ribbon(&["STOP"])
                    .close([
                        EventActionConfig::ReleaseCamera(ReleaseCameraActionConfig),
                        EventActionConfig::ResumePlayerControl(ResumePlayerControlActionConfig),
                    ])
                    .on(EventConfig::OnCinematicFinished, [scene(DOCKING)]),
                Beat::new("Slide in with {key:rcs_modifier}. Press {key:dock} when the docks align.")
                    .say("Take us in slowly. Maximum contact speed: 5 meters per second.")
                    .ribbon(&["RCS", "DOCK"])
                    .at(WRECK, "WRECK")
                    .on(EventConfig::OnDocked, [trainer_at(WRECK)]),
                Beat::new(
                    "Press {key:interface_toggle} and open Inventory. Select an item, move the \
                     slider to the right, and press Take.",
                )
                .say(
                    "Docking complete. Take the hull plates and the PDC rounds. We can use the \
                     rounds when we have a gun.",
                )
                .ribbon(&["INTERFACE"])
                .on(
                    EventConfig::OnUpdate,
                    [number_greater_than(PLATES, 0.5), number_greater_than(ROUNDS, 0.5)],
                ),
                Beat::new("Open Hull. Select a damaged section and press Repair.")
                    .say("Now close the leak. I marked the damaged sections.")
                    .on(EventConfig::OnUpdate, [number_greater_than(REPAIRED, 0.5)]),
                Beat::new("Close the interface. Press {key:dock} to undock.")
                    .after(
                        3.0,
                        &[
                            (WICK, "Leak closed. Oxygen is at 3.1 percent and rising."),
                            (PLAYER, "What about the missing sections?"),
                            (
                                WICK,
                                "Repair is not possible. They must be rebuilt in a construction \
                                 bay. I am searching for a signal.",
                            ),
                        ],
                    )
                    .say("The hull is stable. {goal}Search the scrapyard for supplies.{/goal}")
                    .ribbon(&["INTERFACE", "DOCK"])
                    .on(EventConfig::OnUndocked, [trainer_at(WRECK)]),
                Beat::new("Hold {key:rcs_modifier} and move the {look} to slide clear.")
                    .after(1.5, &[])
                    .say("We are too close to turn. Use RCS to move clear of the wreck.")
                    .ribbon(&["RCS"])
                    .reach(&CLEAR_OF_WRECK),
                Beat::new("Fly to COVER. Keep the asteroid between us and the sentry.")
                    .after(
                        3.0,
                        &[
                            (PLAYER, "What else can we use here?"),
                            (
                                WICK,
                                "One more wreck has rations, credits, and ship parts. Distance: \
                                 2.2 kilometers.",
                            ),
                        ],
                    )
                    .say("Warning. One yard sentry still has power. Its gun has a range of 2 kilometers.")
                    .chat(
                        8.0,
                        &[
                            (PLAYER, "Who does it guard this place for?"),
                            (WICK, "Nobody. It did not receive an order to stop."),
                        ],
                    )
                    .open(yard_sentries())
                    .reach(&COVER),
                Beat::new("Press {key:dock} when the docks align.")
                    .say("The supply wreck is ahead. Stay behind the asteroids.")
                    .ribbon(&["DOCK"])
                    .at(SUPPLY_WRECK, "WRECK")
                    .on(EventConfig::OnDocked, [trainer_at(SUPPLY_WRECK)]),
                Beat::new("Open Inventory and press Take all.")
                    .say("Docking complete. Take everything.")
                    .on(
                        EventConfig::OnUpdate,
                        [
                            number_greater_than(RATIONS, 0.5),
                            number_greater_than(COMPONENTS, 0.5),
                            number_greater_than(CREDITS, 0.5),
                        ],
                    ),
            ],
            asides: [
                vec![
                    flag(REPAIRED, EventConfig::OnRepaired, entity(ID_TRAINER)),
                    docking_brief(),
                    first_suspicion(
                        LAST_BEAT + 1.0,
                        "Warning. The sentry is searching for us. Get out of its sight before it \
                         locks onto us.",
                    ),
                ],
                detection_calls(
                    LAST_BEAT + 1.0,
                    [
                        "Alert. Enemy lock confirmed. Move to cover immediately.",
                        "Alert. Gun fire incoming. Nearest cover: the asteroids.",
                        "Lock detected. Put an asteroid between us and the gun.",
                    ],
                    [
                        "Enemy lock lost. Continue.",
                        "Line of sight: zero. The enemy lost our position.",
                        "The sentry stopped its search. We can continue.",
                    ],
                ),
            ]
            .concat(),
            fails: vec![
                ("plates_wreck_lost", (EventConfig::OnDestroyed, vec![entity(WRECK), before_beat(REPAIR_BEAT)]),
                 "The wreck with the plates and rounds was destroyed. Starting again."),
                ("supply_wreck_lost", (EventConfig::OnDestroyed, vec![entity(SUPPLY_WRECK), before_beat(LAST_BEAT + 1.0)]),
                 "The wreck with the supplies was destroyed. Starting again."),
            ],
            won: (
                &[
                    (WICK, "Cargo secured. Nothing else here is useful."),
                    (PLAYER, "Did you find a construction bay?"),
                    (WICK, "One signal found. Service Depot 12, a bot station at the edge of the scrapyard. Flight time: three hours."),
                    (PLAYER, "Let's head there."),
                ],
                "You repaired the ship and recovered supplies.",
            ),
        },
    }
}

/// The ship sends scan pulses over the yard, and [`SCANNED`] goes up when the
/// match has stood on the wreck. The player keeps the helm.
fn scan(assets: &BaseContentAssets) -> Vec<EventActionConfig> {
    const PULSES: u32 = 3;
    /// One pulse, in seconds. `ship_scan.wav` fits into it.
    const PULSE_SECONDS: f64 = 3.2;
    let call = || {
        play_sound(
            assets.ship_scan_sound.clone(),
            SoundCategoryType::Scan,
            SoundAtConfig::Ui,
        )
    };
    // The match on the wreck comes on top, and takes as long as a pulse.
    let calls = PULSES + 1;
    let mut steps = vec![step(0.0, vec![call()])];
    steps.extend((1..calls).map(|_| step(PULSE_SECONDS, vec![call()])));
    steps.push(step(PULSE_SECONDS, vec![set_number(SCANNED, 1.0)]));
    vec![
        EventActionConfig::ShipScan(ShipScanActionConfig {
            ship: ID_TRAINER.to_string(),
            seconds: (PULSE_SECONDS * f64::from(calls)) as f32,
            pulses: PULSES,
            target: Some(WRECK.to_string()),
            color: Color::srgb(0.21, 1.0, 0.47),
        }),
        sequence("scan_the_wrecks", steps),
    ]
}

/// The docking port of `ship`, a spawn of `design`, from in front of its hatch.
fn port_shot(ship: &str, design: &str) -> EventActionConfig {
    let port = section_offset(design, BLOCK_PORT_COLLAR_SECTION_ID);
    EventActionConfig::SetCameraAnchor(SetCameraAnchorActionConfig {
        anchor: ship.to_string(),
        offset: port + Meters3::new(-42.0, 14.0, -26.0),
        frame: CameraOffsetFrame::Local,
        look_at: CameraLookAtConfig::Offset(port),
        blend: None,
    })
}

/// Both ships from behind the player's ship, wherever it stopped.
fn both_ships_shot(offset: Meters3, blend: Option<CameraBlendConfig>) -> EventActionConfig {
    EventActionConfig::SetCameraAnchor(SetCameraAnchorActionConfig {
        anchor: ID_TRAINER.to_string(),
        offset,
        frame: CameraOffsetFrame::World,
        look_at: CameraLookAtConfig::Object(WRECK.to_string()),
        blend,
    })
}

/// The scene that shows the two ports: the player's, the wreck's, then a move
/// back that ends with both ships in view.
fn docking_brief() -> ScenarioEventConfig {
    const ALIGN: &str = "Align our docking port with the port on the wreck.";
    const GUIDE: &str =
        "At close range, I will draw a trajectory. Follow it to bring the ports together.";
    // The cut to the wreck comes on "with the port on the wreck".
    let own_port = read_secs(ALIGN) / 2.0;
    let mut steps = talk(0.6, &[(WICK, ALIGN)]);
    steps.push(step(
        own_port,
        vec![port_shot(WRECK, BULK_HAULER_WRECK_SHIP_ID)],
    ));
    steps.push(step(
        read_secs(ALIGN) - own_port,
        vec![
            both_ships_shot(Meters3::new(40.0, 65.0, 150.0), None),
            comms(WICK, GUIDE),
        ],
    ));
    // A move starts from a shot that is already on screen.
    let hold = 0.5;
    steps.push(step(
        hold,
        vec![both_ships_shot(
            Meters3::new(110.0, 170.0, 380.0),
            Some(CameraBlendConfig {
                seconds: 3.5,
                easing: CameraEasing::Smooth,
            }),
        )],
    ));
    steps.push(step(read_secs(GUIDE) - hold, vec![]));
    once(
        "show_wreck_docking_ports",
        EventConfig::OnStopComplete,
        vec![entity(ID_TRAINER), in_beat(STOP_BEAT)],
        vec![
            EventActionConfig::SuspendPlayerControl(SuspendPlayerControlActionConfig),
            EventActionConfig::ZeroShipMotion(ZeroShipMotionActionConfig {
                id: ID_TRAINER.to_owned(),
            }),
            port_shot(ID_TRAINER, CONVOY_TRANSPORT_SHIP_ID),
            cinematic(DOCKING, true, steps),
        ],
    )
}

fn yard(assets: &BaseContentAssets) -> Vec<EventActionConfig> {
    let at = Meters3::new;
    let texture = &assets.asteroid_texture;
    let mut supplies = Hull::new(
        SUPPLY_WRECK,
        "Wreck",
        FREIGHTER_DERELICT_SHIP_ID,
        at(-250.0, 0.0, -3_650.0),
    )
    .turned(Quat::from_rotation_y(std::f32::consts::PI))
    .derelict()
    .carry(items::RATIONS, 24)
    .carry(items::MECHANISM, 4)
    .config();
    if let ScenarioObjectKind::Spaceship(ship) = &mut supplies.kind {
        ship.credits = 400;
    }

    let mut stage = vec![
        slow_morning_after_the_raid()
            .arriving(ARRIVAL_AT, ARRIVAL_SPEED)
            .spawn(),
        set_number(SPOTTED, 0.0),
        Hull::new(
            WRECK,
            "Wreck",
            BULK_HAULER_WRECK_SHIP_ID,
            at(-180.0, 0.0, -1_550.0),
        )
        .turned(Quat::from_rotation_y(std::f32::consts::PI))
        .derelict()
        .carry(items::HULL_PLATE, 24)
        .carry(items::PDC_ROUND, 1_500)
        .spawn(),
        spawn_object(supplies),
        rock(
            texture,
            "yard_cover_rock",
            RockType::Metal,
            460.0,
            60,
            at(670.0, 0.0, -2_740.0),
        ),
        rock(
            texture,
            "yard_supply_rock",
            RockType::Carbon,
            510.0,
            61,
            at(480.0, 0.0, -3_490.0),
        ),
        rock(
            texture,
            "yard_exit_rock",
            RockType::Stone,
            430.0,
            62,
            at(560.0, 30.0, -4_480.0),
        ),
        training_station(
            "yard_depot",
            "Abandoned Depot",
            at(2_320.0, 180.0, -3_550.0),
        ),
        training_station(
            "yard_platform",
            "Abandoned Sorting Platform",
            at(-1_020.0, -290.0, -2_370.0),
        ),
        field(
            texture,
            "yard_upper_",
            RockType::Metal,
            28,
            (15.0, 56.0),
            at(-2_500.0, 400.0, -5_200.0),
            at(2_500.0, 1_400.0, -630.0),
        ),
        field(
            texture,
            "yard_lower_",
            RockType::Carbon,
            32,
            (20.0, 72.0),
            at(-2_800.0, -1_650.0, -5_500.0),
            at(2_800.0, -450.0, -570.0),
        ),
        field(
            texture,
            "yard_outer_",
            RockType::Stone,
            8,
            (110.0, 220.0),
            at(-5_400.0, -3_200.0, -10_700.0),
            at(5_400.0, 3_200.0, -6_600.0),
        ),
        world(
            "yard_planet",
            "Tarn",
            PlanetType::IceWorld,
            29,
            4_600.0,
            100.0,
            at(7_500.0, 4_500.0, -18_000.0),
        ),
        world(
            "yard_moon",
            "Tarn's moon",
            PlanetType::BarrenRock,
            63,
            1_500.0,
            25.0,
            at(-9_200.0, -1_500.0, -15_000.0),
        ),
    ];
    // What drifts here drifts away from the way through the yard.
    const LANE: Meters3 = Meters3::new(0.0, 0.0, -2_000.0);
    for (index, (id, position)) in [
        ("yard_wreck_1", at(-900.0, 240.0, -1_900.0)),
        ("yard_wreck_2", at(760.0, -260.0, -1_350.0)),
        ("yard_wreck_3", at(1_180.0, 140.0, -2_180.0)),
        ("yard_wreck_4", at(-2_050.0, 200.0, -3_710.0)),
        ("yard_wreck_5", at(1_740.0, -200.0, -4_670.0)),
        ("yard_wreck_6", at(430.0, 230.0, -650.0)),
    ]
    .into_iter()
    .enumerate()
    {
        let turn = index as f32 * 0.83;
        let design = [CONVOY_WRECK_BOW_SHIP_ID, CONVOY_WRECK_STERN_SHIP_ID][index % 2];
        stage.push(
            Hull::new(id, "Wreck", design, position)
                .turned(Quat::from_euler(EulerRot::YXZ, turn, 0.4, turn * 0.5))
                .battered(index)
                .adrift(index, LANE, MetersPerSecond(0.8), 2.5 + index as f32 * 0.4)
                .derelict()
                .spawn(),
        );
        stage.extend(torn_off("yard_torn", index, position));
    }
    for (id, position) in [
        ("yard_wreck_lamp", at(410.0, 250.0, -580.0)),
        ("yard_depot_lamp", at(2_320.0, 220.0, -3_500.0)),
    ] {
        stage.push(spawn_object(ScenarioObjectConfig {
            base: base(id, "Emergency Lamp", position, Quat::IDENTITY),
            kind: ScenarioObjectKind::Light(LightConfig::Point {
                intensity: 95_000.0,
                range: Meters(200.0),
                radius: Meters(5.0),
                model: Some(signal_light("amber")),
                color: Color::srgb(1.0, 0.63, 0.32),
                shadows: false,
            }),
        }));
    }
    stage.extend(light("main_02", at(0.0, 0.0, -1_500.0), 65.0, DUSK));
    stage
}

fn yard_sentries() -> [EventActionConfig; 2] {
    // Both enter the scene with the task that warns about them. The first
    // wreck, where the player reads that warning, is out of their range.
    [
        (
            "yard_sentry",
            "Yard Sentry",
            Meters3::new(1_450.0, 20.0, -3_150.0),
        ),
        (
            "yard_depot_sentry",
            "Depot Sentry",
            Meters3::new(3_230.0, 80.0, -3_940.0),
        ),
    ]
    .map(|(id, name, position)| {
        Block::new(
            id,
            name,
            REINFORCED_HULL_SECTION_ID,
            IVec3::new(3, 1, 3),
            position,
        )
        .part("bridge", IVec3::new(1, 0, 1), BASIC_CONTROLLER_SECTION_ID)
        .patched_gun("gun", IVec3::new(1, 0, 2), turret_damage(1.5))
        .side(Allegiance::Enemy)
        .flown_by(AIControllerConfig {
            engage_range: Some(Meters(2_000.0)),
            detection_seconds: Some(10.0),
            leash: Some(Meters(200.0)),
            ..Default::default()
        })
        .spawn()
    })
}
