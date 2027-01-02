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
            marks::{Mark, Trail},
            pacing::{read_secs, talk},
            practice::training_station,
            staging::{
                after_beat, before_beat,
                cast::{trainer_at, wake_drone, ID_TRAINER, PLAYER, WICK},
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
/// How many of [`COVER`] the ship has passed.
const PASSED: &str = "cover_passed";
/// One while the ship is docked to a wreck.
const DOCKED: &str = "docked";
/// One when the ship has left the volume round the supply wreck with the cargo.
const UNDER_WAY: &str = "under_way";

const SCAN: Mark = Mark {
    id: "yard_scan",
    label: "SCAN AREA",
    position: Meters3::new(0.0, 0.0, -640.0),
    area: Meters(160.0),
};
/// Far enough from the first wreck to turn the ship, and on the straight way to
/// the first place of [`COVER`].
const CLEAR_OF_WRECK: Mark = Mark {
    id: "yard_clear_of_wreck",
    label: "CLEAR",
    position: Meters3::new(40.0, 0.0, -1_500.0),
    area: Meters(60.0),
};
/// The sentries of the yard. The first one watches the way to the fourth place
/// of [`COVER`], the second one the rest.
const SENTRIES: [(&str, Meters3); 2] = [
    ("yard_sentry", Meters3::new(1_300.0, 20.0, -4_150.0)),
    ("yard_far_sentry", Meters3::new(-1_400.0, 60.0, -7_350.0)),
];
/// How far a sentry can see and shoot, in meters.
const SENTRY_RANGE: f32 = 2_000.0;
/// The seconds a sentry needs to detect a ship. A fast ship crosses the open
/// space between two asteroids in less. One that flies on without a stop in
/// cover takes its suspicion along, and is detected in the next open space.
const SENTRY_DETECTS_IN: f32 = 9.0;
/// The covered places on the way to the supply wreck, and the middle of the
/// asteroid that stands between each one and the sentry in range. The cover
/// changes sides after the third.
const COVER: [(&str, Meters3, Meters3); 5] = [
    (
        "cover_1",
        Meters3::new(100.0, 0.0, -2_550.0),
        Meters3::new(330.0, 0.0, -2_850.0),
    ),
    (
        "cover_2",
        Meters3::new(-140.0, 40.0, -3_650.0),
        Meters3::new(220.0, 40.0, -3_770.0),
    ),
    (
        "cover_3",
        Meters3::new(150.0, -40.0, -4_750.0),
        Meters3::new(490.0, -20.0, -4_570.0),
    ),
    (
        "cover_4",
        Meters3::new(-80.0, 30.0, -5_850.0),
        Meters3::new(-330.0, 40.0, -6_140.0),
    ),
    (
        "cover_5",
        Meters3::new(130.0, 0.0, -6_950.0),
        Meters3::new(-240.0, 10.0, -7_050.0),
    ),
];
/// How far the asteroids of [`COVER`] reach.
const COVER_REACH: f32 = 240.0;
const SUPPLY_WRECK_AT: Meters3 = Meters3::new(-150.0, 0.0, -8_050.0);
/// The volume round the supply wreck. The chapter is won outside of it.
const SUPPLY_SPACE: &str = "supply_space";
const SUPPLY_SPACE_RADIUS: f32 = 800.0;
/// The direction of the next chapter, out of range of both sentries.
const DEPOT_COURSE: &str = "depot_course";
const DEPOT_COURSE_AT: Meters3 = Meters3::new(450.0, 700.0, -25_000.0);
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
const COVER_BEAT: f64 = 11.0;
const LOOT_BEAT: f64 = 13.0;
const LAST_BEAT: f64 = 15.0;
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
                    "I will scan the scrapyard for a hull that matches ours.\n\
                     {goal}Fly to SCAN AREA.{/goal}",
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
                Beat::new("").reach(&SCAN),
                Beat::new("")
                    .say("Scanning nearby wrecks.\n{goal}Wait for the scan.{/goal}")
                    .open(scan(assets))
                    .on(EventConfig::OnUpdate, [number_greater_than(SCANNED, 0.5)]),
                Beat::new("")
                    .after(2.0, &[])
                    .say("Match found: one bulk hauler with 24 hull plates.\n{goal}Lock WRECK.{/goal}")
                    .ribbon(&["RADAR"])
                    .at(WRECK, "WRECK")
                    .on(EventConfig::OnTravelLockStart, [trainer_at(WRECK)]),
                Beat::new("")
                    .say("Target locked.\n{goal}Move closer to the wreck.{/goal}")
                    .ribbon(&["RCS"])
                    .at(WRECK, "WRECK")
                    .open([APPROACH.raise_gate()])
                    .close([despawn_object(APPROACH.gate_id())])
                    .on(EventConfig::OnEnter, [APPROACH.entered_by(ID_TRAINER)]),
                Beat::new("")
                    .say("Distance is sufficient.\n{goal}Stop the ship.{/goal}")
                    .ribbon(&["STOP"])
                    .close([
                        EventActionConfig::ReleaseCamera(ReleaseCameraActionConfig),
                        EventActionConfig::ResumePlayerControl(ResumePlayerControlActionConfig),
                    ])
                    .on(EventConfig::OnCinematicFinished, [scene(DOCKING)]),
                Beat::new("Press {key:dock} when the ports align.")
                    .say("Maximum contact speed: 5 meters per second.\n{goal}Dock with the wreck.{/goal}")
                    .ribbon(&["RCS", "DOCK"])
                    .at(WRECK, "WRECK")
                    .on(EventConfig::OnDocked, [trainer_at(WRECK)]),
                Beat::new(
                    "Open Inventory with {key:interface_toggle}. Select an item, set the slider to \
                     max, and press Take.",
                )
                .say(
                    "Docking complete. We can use the rounds when we have a gun.\n\
                     {goal}Take hull plates and PDC rounds.{/goal}",
                )
                .ribbon(&["INTERFACE"])
                .on(
                    EventConfig::OnUpdate,
                    [
                        number_greater_than(PLATES, 0.5),
                        number_greater_than(ROUNDS, 0.5),
                    ],
                ),
                Beat::new("Open Hull. Select a damaged section and press Repair.")
                    .say("I marked the damaged sections.\n{goal}Repair the hull.{/goal}")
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
                    .say("The hull is stable.\n{goal}Undock from the wreck.{/goal}")
                    .ribbon(&["INTERFACE", "DOCK"])
                    .on(EventConfig::OnUpdate, [number_less_than(DOCKED, 0.5)]),
                Beat::new("")
                    .after(1.5, &[])
                    .say("We are too close to turn.\n{goal}Move clear of the wreck.{/goal}")
                    .ribbon(&["RCS"])
                    .reach(&CLEAR_OF_WRECK),
                Beat::new("Wait in cover until the detection bar is empty.")
                .after(
                    3.0,
                    &[
                        (PLAYER, "What else can we use here?"),
                        (
                            WICK,
                            "One more wreck has rations, credits, and ship parts. Distance: \
                                 6.5 kilometers.",
                        ),
                    ],
                )
                .say(
                    "Warning. Two yard sentries still have power. Their guns have a range of \
                     2 kilometers.\n{goal}Follow the markers through cover.{/goal}",
                )
                .ribbon(&["STOP"])
                .chat(
                    8.0,
                    &[
                        (PLAYER, "Who do they guard this place for?"),
                        (WICK, "Nobody. They did not receive an order to stop."),
                    ],
                )
                .open(cover().raise())
                .close([set_number(PASSED, COVER.len() as f64)])
                .on(
                    EventConfig::OnEnter,
                    [cover().marks[COVER.len() - 1].entered_by(ID_TRAINER)],
                ),
                Beat::new("")
                    .say("The supply wreck is ahead. Stay behind the asteroids.\n{goal}Dock with the supply wreck.{/goal}")
                    .ribbon(&["DOCK"])
                    .at(SUPPLY_WRECK, "WRECK")
                    .on(EventConfig::OnDocked, [trainer_at(SUPPLY_WRECK)]),
                Beat::new("Open Inventory and press Take all.")
                    .say("Docking complete.\n{goal}Take the supplies.{/goal}")
                    .on(
                        EventConfig::OnUpdate,
                        [
                            number_greater_than(RATIONS, 0.5),
                            number_greater_than(COMPONENTS, 0.5),
                            number_greater_than(CREDITS, 0.5),
                        ],
                    ),
                Beat::new("")
                    .after(
                        1.5,
                        &[
                            (WICK, "Cargo secured. Nothing else here is useful."),
                            (PLAYER, "Did you find a construction bay?"),
                            (
                                WICK,
                                "One signal found. Service Depot 12, a bot station at the edge of \
                                 the scrapyard. Flight time: three hours.",
                            ),
                            (PLAYER, "Let's head there."),
                        ],
                    )
                    .say("Course is set.\n{goal}Undock from the supply wreck.{/goal}")
                    .ribbon(&["INTERFACE", "DOCK"])
                    .on(EventConfig::OnUpdate, [number_less_than(DOCKED, 0.5)]),
                Beat::new("Slide clear of the wreck before you turn.")
                .say("No sentries ahead.\n{goal}Fly toward SERVICE DEPOT 12.{/goal}")
                .ribbon(&["RCS", "GOTO"])
                // As far away as the last marker of the first chapter: the ship
                // is still on the way when the chapter ends.
                .open([spawn_object(ScenarioObjectConfig {
                    base: base(
                        DEPOT_COURSE,
                        "SERVICE DEPOT 12",
                        DEPOT_COURSE_AT,
                        Quat::IDENTITY,
                    ),
                    kind: ScenarioObjectKind::Beacon(BeaconConfig {
                        label: "SERVICE DEPOT 12".to_string(),
                        radius: Meters(20.0),
                        color: Color::srgb(0.3, 0.9, 1.0),
                        area_radius: None,
                        lock_signature: Some(Meters(800.0)),
                    }),
                })])
                .at(DEPOT_COURSE, "SERVICE DEPOT 12")
                .on(EventConfig::OnUpdate, [number_greater_than(UNDER_WAY, 0.5)]),
            ],
            asides: [
                cover().follow(),
                on_the_way(),
                SENTRIES.map(|(id, _)| wakes(id)).into(),
                vec![
                    flag(REPAIRED, EventConfig::OnRepaired, entity(ID_TRAINER)),
                    docking_brief(),
                    // The player can undock, and fly off, while WICK still talks.
                    docked_is(EventConfig::OnDocked, 1.0),
                    docked_is(EventConfig::OnUndocked, 0.0),
                    once(
                        UNDER_WAY,
                        EventConfig::OnExit,
                        vec![entity_pair(SUPPLY_SPACE, ID_TRAINER), after_beat(LOOT_BEAT)],
                        vec![set_number(UNDER_WAY, 1.0)],
                    ),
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
                (
                    "plates_wreck_lost",
                    (
                        EventConfig::OnDestroyed,
                        vec![entity(WRECK), before_beat(REPAIR_BEAT)],
                    ),
                    "The wreck with the plates and rounds was destroyed. Starting again.",
                ),
                (
                    "supply_wreck_lost",
                    (
                        EventConfig::OnDestroyed,
                        vec![entity(SUPPLY_WRECK), before_beat(LOOT_BEAT + 0.5)],
                    ),
                    "The wreck with the supplies was destroyed. Starting again.",
                ),
            ],
            won: (
                &[
                    (PLAYER, "Three hours. I could take a nap."),
                    (
                        WICK,
                        "You slept for 31 years. I recommend that you stay awake.",
                    ),
                ],
                "You repaired the ship and recovered supplies.",
            ),
        },
    }
}

/// The beacons of [`COVER`].
fn cover() -> Trail {
    Trail {
        marks: COVER
            .map(|(id, position, _)| Mark {
                id,
                label: "",
                position,
                area: Meters(140.0),
            })
            .into(),
        passed: PASSED,
        beat: COVER_BEAT,
    }
}

/// What WICK says at the places of [`COVER`]. He keeps quiet when a sentry has
/// detected the ship: then the way is to hide.
fn on_the_way() -> Vec<ScenarioEventConfig> {
    [
        (
            0,
            "The first sentry is on the right. It needs 9 seconds to detect us. Cross the open \
             space fast, then hide.",
        ),
        (
            3,
            "The second sentry is on the left. The next asteroids are on its side.",
        ),
    ]
    .map(|(index, line)| {
        once(
            format!("{}_call", COVER[index].0),
            EventConfig::OnEnter,
            vec![
                cover().marks[index].entered_by(ID_TRAINER),
                in_beat(COVER_BEAT),
                number_equals(SPOTTED, 0.0),
            ],
            vec![comms(WICK, line)],
        )
    })
    .into()
}

/// The volume that `sentry` watches.
fn sentry_space(sentry: &str) -> String {
    format!("{sentry}_space")
}

/// A sentry ignores everybody until the ship flies into its range. From then on
/// it is an enemy, and its detection bar fills while it sees the ship.
fn wakes(sentry: &str) -> ScenarioEventConfig {
    once(
        format!("{sentry}_wakes"),
        EventConfig::OnEnter,
        vec![entity_pair(sentry_space(sentry), ID_TRAINER)],
        vec![wake_drone(sentry)],
    )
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

/// Keep [`DOCKED`] up to date. An undock task reads it, so an undock before the
/// task is up still counts.
fn docked_is(event: EventConfig, docked: f64) -> ScenarioEventConfig {
    ScenarioEventConfig {
        label: None,
        position: None,
        name: event,
        once: None,
        // The ship that asked for the dock is the second one of the event.
        filters: vec![EventFilterConfig::Entity(EntityFilterConfig {
            other_id: Some(ID_TRAINER.to_string()),
            ..default()
        })],
        actions: vec![set_number(DOCKED, docked)],
    }
}

/// The scene that shows the two ports: the player's, the wreck's, then a move
/// back that ends with both ships in view.
fn docking_brief() -> ScenarioEventConfig {
    const ALIGN: &str = "Align our docking port with the port on the wreck.";
    const GUIDE: &str =
        "At close range, I will draw a trajectory. Follow it to bring the ports together.";
    // The cut to the wreck comes on "with the port on the wreck".
    let own_port = read_secs(ALIGN, None) / 2.0;
    let mut steps = talk(0.6, &[(WICK, ALIGN)]);
    steps.push(step(
        own_port,
        vec![port_shot(WRECK, BULK_HAULER_WRECK_SHIP_ID)],
    ));
    steps.push(step(
        read_secs(ALIGN, None) - own_port,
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
    steps.push(step(read_secs(GUIDE, None) - hold, vec![]));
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
        SUPPLY_WRECK_AT,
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
        set_number(PASSED, 0.0),
        set_number(DOCKED, 0.0),
        set_number(UNDER_WAY, 0.0),
        area(SUPPLY_SPACE, SUPPLY_WRECK_AT, SUPPLY_SPACE_RADIUS),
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
        // Between the second sentry and the supply wreck, and the way out of it.
        rock(
            texture,
            "yard_supply_rock",
            RockType::Carbon,
            280.0,
            61,
            at(-590.0, 25.0, -7_800.0),
        ),
        rock(
            texture,
            "yard_exit_rock",
            RockType::Stone,
            250.0,
            62,
            at(-420.0, 30.0, -8_650.0),
        ),
        training_station(
            "yard_depot",
            "Abandoned Depot",
            at(2_150.0, 180.0, -4_400.0),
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
            24,
            (15.0, 56.0),
            at(-2_500.0, 500.0, -9_200.0),
            at(2_500.0, 1_400.0, -630.0),
        ),
        field(
            texture,
            "yard_lower_",
            RockType::Carbon,
            28,
            (20.0, 72.0),
            at(-2_800.0, -1_850.0, -9_500.0),
            at(2_800.0, -600.0, -570.0),
        ),
        field(
            texture,
            "yard_outer_",
            RockType::Stone,
            8,
            (110.0, 220.0),
            at(-5_400.0, -3_200.0, -15_500.0),
            at(5_400.0, 3_200.0, -11_400.0),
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
    stage.extend(sentries());
    stage.extend(crossing(texture));
    // Clear of the way: round the old platform, between the first sentry and the
    // longest open space, and beside the course to the depot. None may stand in
    // the line to a wreck or the depot: the player has to lock them.
    stage.extend([
        cloud(
            "yard_platform_dust",
            CloudType::Dust,
            400.0,
            21,
            at(-1_050.0, 60.0, -2_150.0),
        ),
        cloud(
            "yard_crossing_dust",
            CloudType::Dust,
            320.0,
            22,
            at(700.0, 30.0, -4_050.0),
        ),
        cloud(
            "yard_exit_gas",
            CloudType::Gas,
            700.0,
            23,
            at(1_750.0, 250.0, -10_400.0),
        ),
    ]);
    for (index, (id, position)) in [
        ("yard_wreck_1", at(-900.0, 240.0, -1_900.0)),
        ("yard_wreck_2", at(760.0, -260.0, -1_350.0)),
        ("yard_wreck_3", at(1_180.0, 140.0, -2_180.0)),
        ("yard_wreck_4", at(-430.0, 110.0, -3_080.0)),
        ("yard_wreck_5", at(-400.0, -190.0, -4_260.0)),
        ("yard_wreck_6", at(430.0, 230.0, -650.0)),
        ("yard_wreck_7", at(-390.0, 180.0, -5_240.0)),
        ("yard_wreck_8", at(420.0, -130.0, -6_420.0)),
        ("yard_wreck_9", at(450.0, 160.0, -7_520.0)),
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
                // It drifts away from the way through the yard.
                .adrift(
                    index,
                    at(0.0, 0.0, position.0.z),
                    MetersPerSecond(0.8),
                    2.5 + index as f32 * 0.4,
                )
                .derelict()
                .spawn(),
        );
        // The wrecks along the second half of the crossing stand in its
        // wreckage already.
        if position.0.z > -5_000.0 {
            stage.extend(torn_off("yard_torn", index, position));
        }
    }
    for (id, position) in [
        ("yard_wreck_lamp", at(410.0, 250.0, -580.0)),
        ("yard_depot_lamp", at(2_150.0, 220.0, -4_350.0)),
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

/// The sentries of [`SENTRIES`], with the volume that wakes each one.
fn sentries() -> Vec<EventActionConfig> {
    SENTRIES
        .iter()
        .flat_map(|&(id, position)| {
            let sentry = Block::new(
                id,
                "Yard Sentry",
                REINFORCED_HULL_SECTION_ID,
                IVec3::new(3, 1, 3),
                position,
            )
            .part("bridge", IVec3::new(1, 0, 1), BASIC_CONTROLLER_SECTION_ID)
            .patched_gun("gun", IVec3::new(1, 0, 2), turret_damage(1.5))
            .side(Allegiance::Neutral)
            .flown_by(AIControllerConfig {
                engage_range: Some(Meters(SENTRY_RANGE)),
                detection_seconds: Some(SENTRY_DETECTS_IN),
                leash: Some(Meters(200.0)),
                ..Default::default()
            })
            .spawn();
            [sentry, area(&sentry_space(id), position, SENTRY_RANGE)]
        })
        .collect()
}

/// The way from asteroid to asteroid: the cover, and what floats between it.
fn crossing(texture: &AssetRef<Image>) -> Vec<EventActionConfig> {
    let at = Meters3::new;
    let kinds = [RockType::Metal, RockType::Carbon, RockType::Stone];
    let mut stage: Vec<_> = COVER
        .into_iter()
        .enumerate()
        .map(|(index, (id, _, middle))| {
            rock(
                texture,
                &format!("{id}_rock"),
                kinds[index % 3],
                COVER_REACH,
                60 + index as u32,
                middle,
            )
        })
        .collect();
    // Cover halfway to the supply wreck, for a ship that did not stop at the
    // last place.
    stage.push(rock(
        texture,
        "wreck_cover_rock",
        RockType::Metal,
        200.0,
        66,
        at(-360.0, 20.0, -7_470.0),
    ));
    // Asteroids to fly around, too small to hide the ship for long.
    for (index, (reach, position)) in [
        (110.0, at(-240.0, 80.0, -2_330.0)),
        (120.0, at(-420.0, -60.0, -3_820.0)),
        (100.0, at(270.0, 130.0, -4_170.0)),
        (130.0, at(-230.0, 60.0, -4_880.0)),
        (110.0, at(310.0, 90.0, -5_330.0)),
        (120.0, at(260.0, -70.0, -5_980.0)),
        (130.0, at(450.0, 40.0, -7_050.0)),
        (120.0, at(330.0, 90.0, -8_350.0)),
    ]
    .into_iter()
    .enumerate()
    {
        stage.push(rock(
            texture,
            &format!("crossing_rock_{index}"),
            kinds[(index + 1) % 3],
            reach,
            80 + index as u32,
            position,
        ));
    }
    let way: Vec<Meters3> = [CLEAR_OF_WRECK.position]
        .into_iter()
        .chain(COVER.map(|(_, place, _)| place))
        .chain([SUPPLY_WRECK_AT])
        .collect();
    for (index, leg) in way.windows(2).enumerate() {
        // Clear of the places where the ship stops, turns or docks.
        let along = (leg[1].0 - leg[0].0).normalize() * 230.0;
        let open = [Meters3(leg[0].0 + along), Meters3(leg[1].0 - along)];
        stage.extend(junk(
            texture,
            &format!("crossing_{index}_"),
            &open,
            100.0,
            58.0,
        ));
    }
    stage
}
