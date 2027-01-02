//! industrial_props_sandbox: the base game's seven industrial props, to fly
//! round and through.
//!
//! | What | Where |
//! | - | - |
//! | lane lights | twelve, in pairs: a channel straight ahead, 600 m long |
//! | direction buoy | at the end of the channel: its arrows point right, to the work site |
//! | drill rig, pump line, work mast, light line, space buoy | the work site, around a rock, each turned its own way |
//! | a derelict freighter | to the left, past the channel: a real wreck, for comparison |
//!
//! What to do:
//!
//! 1. hold Space or W and fly down the channel, then follow the arrow to the work site;
//! 2. look for the markers: the wreck has a grey triangle, and no prop has one;
//! 3. try to lock a prop with Ctrl: the radar does not see it. Shots and your
//!    hull still hit it.
//!
//! ```text
//! nix develop --command cargo run --example industrial_props_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a walk flies
//! into the channel and asserts that the sensors have the wreck and no prop.
//! `NOVA_CAPTURE=1` shoots `props-helm.png`, `props-overview.png` and
//! `props-work-site.png`.

use bevy::prelude::*;
use diagnostics::{DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

const PLAYER_ID: &str = "player_spaceship";
const WRECK_ID: &str = "wreck";
const WRECK_POSITION: Meters3 = Meters3::new(-330.0, -20.0, -640.0);

/// The channel: how many pairs of lane lights, the distance of the first one
/// and between two, and how far each light stands from the middle.
const LANE_PAIRS: u8 = 6;
const LANE_START: f32 = -120.0;
const LANE_STEP: f32 = -100.0;
const LANE_HALF_WIDTH: f32 = 45.0;

/// The middle of the work site.
const SITE: Meters3 = Meters3::new(110.0, 0.0, -745.0);

/// The props past the channel: design, position and turn in degrees about X, Y
/// and Z. The mast, the rig and the pump line stand out from the rock on three
/// sides: space has no common up.
const SITE_PROPS: [(&str, Meters3, Vec3); 6] = [
    // The arrows point to the lamp on top, so a quarter turn points them right.
    (
        "base/direction_buoy",
        Meters3::new(-20.0, 8.0, -690.0),
        Vec3::new(0.0, 0.0, -90.0),
    ),
    (
        "base/drill_rig",
        Meters3::new(110.0, 22.0, -745.0),
        Vec3::new(0.0, -130.0, 0.0),
    ),
    (
        "base/pump_line",
        Meters3::new(168.0, -3.0, -745.0),
        Vec3::new(-50.0, -75.0, 0.0),
    ),
    (
        "base/work_mast",
        Meters3::new(45.0, -15.0, -750.0),
        Vec3::new(0.0, 165.0, -60.0),
    ),
    (
        "base/light_line",
        Meters3::new(120.0, -28.0, -670.0),
        Vec3::new(25.0, 75.0, 0.0),
    ),
    (
        "base/space_buoy",
        Meters3::new(215.0, 95.0, -800.0),
        Vec3::new(20.0, -15.0, 35.0),
    ),
];

/// The stone rocks: position, radius and seed. The first one is under the drill.
const ROCKS: [(Meters3, Meters, u32); 3] = [
    (Meters3::new(110.0, -53.0, -753.0), Meters(12.0), 21),
    (Meters3::new(470.0, -20.0, -860.0), Meters(18.0), 8),
    (Meters3::new(-260.0, 80.0, -1_040.0), Meters(22.0), 12),
];

const INTRO: &str =
    "Fly down the lane (Space), then follow the arrow to the work site. No prop has a marker or a lock.";

fn main() -> bevy::app::AppExit {
    let mut app = AppBuilder::new()
        .with_game_plugins(|app: &mut App| {
            app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_scene);
        })
        .build();
    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
    } else {
        app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
        app.add_systems(
            PostUpdate,
            draw_the_contacts
                .in_set(DiagnosticsSystems)
                .run_if(in_state(GameStates::Playing)),
        );
    }
    app.add_plugins(walk::script());

    app.run()
}

fn object(
    id: &str,
    position: Meters3,
    turn_degrees: Vec3,
    kind: ScenarioObjectKind,
) -> EventActionConfig {
    let turn = turn_degrees * std::f32::consts::PI / 180.0;
    EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: id.to_string(),
            position,
            rotation: Quat::from_euler(EulerRot::YXZ, turn.y, turn.x, turn.z),
        },
        kind,
    })
}

/// A ship of the base catalog. Only the player's ship has a pilot, and only
/// the wreck takes a side.
fn ship(
    design: &str,
    controller: SpaceshipController,
    allegiance: Option<Allegiance>,
) -> ScenarioObjectKind {
    ScenarioObjectKind::Spaceship(SpaceshipConfig {
        controller,
        design: ShipDesignSource::Prototype {
            id: design.into(),
            section_patches: default(),
        },
        look: ShipLook::styled("base/industrial"),
        allegiance,
        ..default()
    })
}

fn load_the_scene(mut commands: Commands, assets: Res<GameAssets>) {
    let mut actions = vec![
        object(
            PLAYER_ID,
            Meters3::ZERO,
            Vec3::ZERO,
            ship(
                "base/interceptor",
                SpaceshipController::Player(PlayerControllerConfig::default()),
                None,
            ),
        ),
        object(
            WRECK_ID,
            WRECK_POSITION,
            Vec3::new(12.0, 70.0, 20.0),
            ship(
                "base/freighter_derelict",
                SpaceshipController::None,
                Some(Allegiance::Neutral),
            ),
        ),
    ];
    for pair in 0..LANE_PAIRS {
        for (side, x) in [("port", -LANE_HALF_WIDTH), ("starboard", LANE_HALF_WIDTH)] {
            let z = LANE_START + LANE_STEP * f32::from(pair);
            actions.push(object(
                &format!("lane_{side}_{pair}"),
                Meters3::new(x, 0.0, z),
                Vec3::ZERO,
                ship("base/lane_light", SpaceshipController::None, None),
            ));
        }
    }
    for (design, position, turn) in SITE_PROPS {
        actions.push(object(
            design.trim_start_matches("base/"),
            position,
            turn,
            ship(design, SpaceshipController::None, None),
        ));
    }
    for (position, radius, seed) in ROCKS {
        actions.push(object(
            &format!("rock_{seed}"),
            position,
            Vec3::ZERO,
            ScenarioObjectKind::Asteroid(AsteroidConfig {
                design: "base/rock".into(),
                kind: KIND_ROCK.into(),
                destroy_sound: None,
                radius,
                texture: assets.asteroid_texture.clone().into(),
                initial_velocity: MetersPerSecond3::ZERO,
                seed: Some(seed),
                lock_signature: None,
            }),
        ));
    }
    actions.extend(ThreePointRig::around("rig", SITE, 1.0).actions());
    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "The industrial props, to fly round and through.".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "industrial_props_sandbox".to_string(),
            "Industrial Props Sandbox".to_string(),
            assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

/// What the player's sensors make of the scene.
struct Contacts {
    /// The props in the world.
    props: usize,
    /// The props among the contacts.
    seen_props: usize,
    /// Whether the wreck is a contact.
    wreck: bool,
}

fn contacts(world: &mut World) -> Option<Contacts> {
    let seen: Vec<Entity> = world
        .query_filtered::<&SensorContacts, With<PlayerSpaceshipMarker>>()
        .iter(world)
        .next()?
        .iter()
        .map(|contact| contact.entity)
        .collect();
    let props: Vec<Entity> = world
        .query_filtered::<Entity, With<PropHullMarker>>()
        .iter(world)
        .collect();
    let wreck = world
        .query::<(Entity, &EntityId)>()
        .iter(world)
        .any(|(body, id)| id.0 == WRECK_ID && seen.contains(&body));
    Some(Contacts {
        props: props.len(),
        seen_props: props.iter().filter(|prop| seen.contains(prop)).count(),
        wreck,
    })
}

/// The panel: what the radar makes of the props and of the wreck.
fn draw_the_contacts(world: &mut World) {
    let Some(found) = contacts(world) else {
        return;
    };
    let wreck = if found.wreck { "yes" } else { "no" };
    let mut panel = world.resource_mut::<DiagnosticsPanel>();
    panel.line(format!(
        "props on the radar: {} of {}",
        found.seen_props, found.props
    ));
    panel.line(format!("wreck on the radar: {wreck}"));
    panel.hint("Space", "fly down the lane");
    panel.hint("Ctrl", "hold on a prop: no lock");
}

mod walk {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{
        pose_camera, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS,
    };

    use super::*;

    const LOAD_SECS: f32 = 120.0;
    /// Seconds the flight into the channel may take in a slow run.
    const FLIGHT_SECS: f32 = 120.0;
    /// Frames a view gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 30;
    /// How far down the channel the shot from the helm is.
    const HELM_Z: f32 = -60.0;
    /// The posed views: file, camera and what it looks at.
    const VIEWS: [(&str, Meters3, Meters3); 2] = [
        (
            "props-overview.png",
            Meters3::new(-100.0, 110.0, -470.0),
            Meters3::new(70.0, -5.0, -730.0),
        ),
        (
            "props-work-site.png",
            Meters3::new(95.0, 42.0, -600.0),
            Meters3::new(118.0, 6.0, -745.0),
        ),
    ];

    fn ship_is_past(z: f32) -> Arc<Predicate> {
        Arc::new(move |world: &World| {
            world
                .try_query_filtered::<&Transform, With<PlayerSpaceshipMarker>>()
                .is_some_and(|mut ships| {
                    ships
                        .iter(world)
                        .any(|at| Meters3::from_engine(at.translation).0.z < z)
                })
        })
    }

    fn shot(
        script: AutopilotPlugin<GameStates>,
        path: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("props sandbox: shoot {path}"))
            .on_enter(move |world: &mut World| shoot(world, path))
            .until(shot_written(path))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }

    /// The walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("props sandbox: load")
            .enter(GameStates::Loading)
            .until(and(
                and(scenario_is_built(), scenario_camera_present()),
                player_ship_present(),
            ))
            .deadline(LOAD_SECS)
            .add()
            .step("props sandbox: settle")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("props sandbox: the sensors have the wreck and no prop")
            .on_enter(|world: &mut World| {
                hide_status_bar(world);
                let found = contacts(world).expect("the player's ship has sensors");
                assert_eq!(
                    found.props,
                    usize::from(LANE_PAIRS) * 2 + SITE_PROPS.len(),
                    "industrial_props_sandbox: every prop stands"
                );
                assert_eq!(
                    (found.seen_props, found.wreck),
                    (0, true),
                    "industrial_props_sandbox: props and wreck among the contacts"
                );
                info!("industrial_props_sandbox: PASS the radar has the wreck and no prop");
            })
            .add()
            .step("props sandbox: burn into the channel")
            .on_enter(press_action("main_drive"))
            .until(ship_is_past(HELM_Z))
            .deadline(FLIGHT_SECS)
            .add();
        let script = shot(script, "props-helm.png")
            .step("props sandbox: let go and hide the HUD")
            .on_enter(|world: &mut World| {
                release_action("main_drive")(world);
                hide_hud(world);
            })
            .add();
        VIEWS
            .into_iter()
            .fold(script, |script, (path, at, look_at)| {
                let script = script
                    .step(format!("props sandbox: frame {path}"))
                    .on_enter(move |world: &mut World| pose_camera(world, at, look_at))
                    .until(frames(SETTLE_FRAMES))
                    .add();
                shot(script, path)
            })
    }
}
