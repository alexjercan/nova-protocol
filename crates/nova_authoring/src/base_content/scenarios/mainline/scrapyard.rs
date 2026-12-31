//! Spare Parts: find a matching transport wreck, then salvage supplies under cover.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;

use super::{flag, playlist, slow_morning, FIRST_CONTACT_ID, LOST, SCRAPYARD_ID};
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
            HINT_DOCK, HINT_INTERFACE,
        },
        sections::{BASIC_CONTROLLER_SECTION_ID, REINFORCED_HULL_SECTION_ID},
        ships::{
            section_offset, turret_damage, BLOCK_PORT_COLLAR_SECTION_ID, BULK_HAULER_WRECK_SHIP_ID,
            CONVOY_TRANSPORT_SHIP_ID, CONVOY_WRECK_BOW_SHIP_ID, CONVOY_WRECK_STERN_SHIP_ID,
            DEBRIS_PLATE_SHIP_ID, FREIGHTER_DERELICT_SHIP_ID,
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
const COVER: Mark = Mark {
    id: "yard_cover",
    label: "COVER",
    position: Meters3::new(-1_100.0, 0.0, -2_500.0),
    area: Meters(140.0),
};
const APPROACH: Mark = Mark {
    id: "wreck_approach",
    label: "WRECK APPROACH",
    position: Meters3::new(-45.0, 0.0, -1_460.0),
    area: Meters(90.0),
};
const DOCKING: &str = "wreck_docking_brief";
const STOP_BEAT: f64 = 5.0;

pub(super) fn chapter(assets: &BaseContentAssets) -> Chapter {
    let watch = |variable: &str, property| WatchConfig {
        variable: variable.to_string(),
        query: QueryConfig::Entity(EntityQuery {
            filter: EntityQueryFilter {
                id: ID_TRAINER.to_string(),
            },
            property,
        }),
    };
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
                (WICK, "This is the scrapyard. My scan shows several wrecks inside."),
                (
                    WICK,
                    "Fly closer so I can check for a hull that matches ours. We need plates \
                        to repair the damage.",
                ),
            ],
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
            ],
            stage: yard(assets),
            beats: vec![
                Beat::new("Fly deeper into the scrapyard.")
                    .say("Fly to the scan area. I will check the wrecks as we get closer.")
                    .reach(&SCAN),
                Beat::new("Wait for the scan.")
                    .say("Scanning nearby wrecks for matching hull plates...")
                    .open(scan(assets))
                    .on(EventConfig::OnUpdate, [number_greater_than(SCANNED, 0.5)]),
                Beat::new("Lock the wreck.")
                    .say("I found a wreck that matches our hull.")
                    .say("Lock it and let's move closer with RCS.")
                    .at(WRECK, "WRECK")
                    .on(EventConfig::OnTravelLockStart, [trainer_at(WRECK)]),
                Beat::new("Move closer to the wreck with RCS.")
                    .at(WRECK, "WRECK")
                    .open([APPROACH.raise_gate()])
                    .close([despawn_object(APPROACH.gate_id())])
                    .on(EventConfig::OnEnter, [APPROACH.entered_by(ID_TRAINER)]),
                Beat::new("Stop near the wreck.")
                    .say("We are close enough. Let's stop the ship.")
                    .close([
                        EventActionConfig::ReleaseCamera(ReleaseCameraActionConfig),
                        EventActionConfig::ResumePlayerControl(ResumePlayerControlActionConfig),
                    ])
                    .on(EventConfig::OnCinematicFinished, [scene(DOCKING)]),
                Beat::new("Dock with the wreck.")
                    .say("Take us in slowly with RCS, and press {key:dock} when the docks are aligned.")
                    .hint(HINT_DOCK)
                    .at(WRECK, "WRECK")
                    .on(EventConfig::OnDocked, [trainer_at(WRECK)]),
                Beat::new("Take the hull plates and PDC rounds.")
                    .say(
                        "Press {key:interface_toggle} and open Inventory. Select the hull plates, \
                        move the slider all the way to the right, and press Take.",
                    )
                    .say("Take the PDC rounds too. Keep them for when we have a working gun.")
                    .hint(HINT_INTERFACE)
                    .on(
                        EventConfig::OnUpdate,
                        [number_greater_than(PLATES, 0.5), number_greater_than(ROUNDS, 0.5)],
                    ),
                Beat::new("Repair a damaged section in Hull.")
                    .say("Open Hull, select a damaged section, and press Repair.")
                    .on(EventConfig::OnUpdate, [number_greater_than(REPAIRED, 0.5)]),
                Beat::new("Undock from the wreck.")
                    .say("The missing sections still need to be rebuilt.")
                    .say("We need a construction bay for that. We do not have one. I will start a scan to see if I can pick up a signal.")
                    .say("Close the interface and press {key:dock} to undock.")
                    .hint(HINT_DOCK)
                    .on(EventConfig::OnUndocked, [trainer_at(WRECK)]),
                Beat::new("Fly behind the asteroid.")
                    .say("I found rations, credits, and ship parts in another wreck.")
                    .say(
                        "The yard sentry is active. Fly to COVER and keep the asteroid between \
                        us and the gun.",
                    )
                    .open(yard_sentries())
                    .reach(&COVER),
                Beat::new("Dock with the supply wreck.")
                    .say("Stay on this side of the asteroids. The supply wreck is ahead.")
                    .at(SUPPLY_WRECK, "WRECK")
                    .on(EventConfig::OnDocked, [trainer_at(SUPPLY_WRECK)]),
                Beat::new("Take the rations, credits, and ship parts.")
                    .say("Open Inventory and use Take all to collect the supplies from the wreck.")
                    .on(
                        EventConfig::OnUpdate,
                        [
                            number_greater_than(RATIONS, 0.5),
                            number_greater_than(COMPONENTS, 0.5),
                            number_greater_than(CREDITS, 0.5),
                        ],
                    ),
            ],
            asides: vec![
                flag(REPAIRED, EventConfig::OnRepaired, entity(ID_TRAINER)),
                docking_brief(),
            ],
            fails: vec![
                ("plates_wreck_lost", (EventConfig::OnDestroyed, vec![entity(WRECK), before_beat(8.0)]),
                 "The wreck with the plates and rounds was destroyed. Starting again."),
                ("supply_wreck_lost", (EventConfig::OnDestroyed, vec![entity(SUPPLY_WRECK), before_beat(13.0)]),
                 "The wreck with the supplies was destroyed. Starting again."),
            ],
            won: (
                &[
                    (WICK, "That is all we can use here."),
                    (PLAYER, "How is the construction bay scan looking?"),
                    (WICK, "There is a small bot station at the edge of the scrapyard — Service Depot 12. It is about three hours away."),
                    (PLAYER, "Let's head there."),
                ],
                "You repaired the ship and recovered supplies.",
            ),
        },
    }
}

/// WICK's sensors sweep the yard, and [`SCANNED`] goes up when they are done.
/// The player keeps the helm.
fn scan(assets: &BaseContentAssets) -> Vec<EventActionConfig> {
    /// One call of `ship_scan.wav`, in seconds.
    const SWEEP_SECONDS: f64 = 2.4;
    const SWEEPS: u32 = 2;
    let seconds = SWEEP_SECONDS * f64::from(SWEEPS);
    vec![
        EventActionConfig::ScreenEffect(ScreenEffectActionConfig {
            effect: ScreenEffectType::Scan,
            color: Color::srgb(0.25, 0.9, 1.0),
            intensity: 0.7,
            seconds: seconds as f32,
            pulses: SWEEPS,
            sound: Some(assets.ship_scan_sound.clone()),
        }),
        sequence(
            "scan_the_wrecks",
            vec![step(seconds, vec![set_number(SCANNED, 1.0)])],
        ),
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
    const ALIGN: &str = "Line up your docking port with the port on the wreck.";
    const GUIDE: &str = "When you are close, the ship computer draws a trajectory. Follow it to bring the ports together.";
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
    let mut pilot = slow_morning().config();
    if let ScenarioObjectKind::Spaceship(ship) = &mut pilot.kind {
        ship.section_damage.insert(
            "plate_19".into(),
            SectionDamageType::Damaged { health: 0.4 },
        );
    }
    let mut supplies = Hull::new(
        SUPPLY_WRECK,
        "Wreck",
        FREIGHTER_DERELICT_SHIP_ID,
        at(-1_450.0, 0.0, -3_650.0),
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
        spawn_object(pilot),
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
            at(-530.0, 0.0, -2_740.0),
        ),
        rock(
            texture,
            "yard_supply_rock",
            RockType::Carbon,
            510.0,
            61,
            at(-720.0, 0.0, -3_490.0),
        ),
        rock(
            texture,
            "yard_exit_rock",
            RockType::Stone,
            430.0,
            62,
            at(-640.0, 30.0, -4_480.0),
        ),
        training_station(
            "yard_depot",
            "Abandoned Depot",
            at(1_120.0, 180.0, -3_550.0),
        ),
        training_station(
            "yard_platform",
            "Abandoned Sorting Platform",
            at(-2_220.0, -290.0, -2_370.0),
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
                .derelict()
                .spawn(),
        );
        for piece in 0..4 {
            let angle = turn + piece as f32 * std::f32::consts::FRAC_PI_2;
            let drift = Vec3::new(
                angle.cos() * 145.0,
                30.0 + piece as f32 * 48.0,
                angle.sin() * 145.0,
            );
            let mut plate = Hull::new(
                "yard_plate",
                "Hull Plate",
                DEBRIS_PLATE_SHIP_ID,
                position + Meters3(drift),
            )
            .turned(Quat::from_euler(EulerRot::YXZ, angle, angle * 0.7, 0.2))
            .config();
            plate.base.id = format!("yard_plate_{index}_{piece}");
            stage.push(spawn_object(plate));
        }
    }
    for (id, position) in [
        ("yard_wreck_lamp", at(410.0, 250.0, -580.0)),
        ("yard_depot_lamp", at(1_120.0, 220.0, -3_500.0)),
    ] {
        stage.push(spawn_object(ScenarioObjectConfig {
            base: base(id, "Emergency Lamp", position, Quat::IDENTITY),
            kind: ScenarioObjectKind::Light(LightConfig::Point {
                intensity: 95_000.0,
                range: Meters(200.0),
                radius: Meters(5.0),
                color: Color::srgb(1.0, 0.63, 0.32),
                shadows: false,
            }),
        }));
    }
    stage.extend(light("main_02", at(0.0, 0.0, -1_500.0), 65.0, DUSK));
    stage
}

fn yard_sentries() -> [EventActionConfig; 2] {
    // Both sentries enter the scene after undocking from the first wreck.
    // The depot sentry can see that wreck from its post.
    [
        (
            "yard_sentry",
            "Yard Sentry",
            Meters3::new(250.0, 20.0, -3_150.0),
        ),
        (
            "yard_depot_sentry",
            "Depot Sentry",
            Meters3::new(2_030.0, 80.0, -3_940.0),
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
            detection_seconds: Some(6.0),
            leash: Some(Meters(200.0)),
            ..Default::default()
        })
        .spawn()
    })
}
