//! cloud_sandbox: dust and gas clouds, and what hides in them.
//!
//! The player's hull is the tender from `shared/docking_pair.rs`:
//!
//! | What | Where |
//! | - | - |
//! | `DUST` | 800 m ahead between stone rocks, and takes its colour from them |
//! | `RAIDER` | an Enemy hull with nobody at its helm, behind the dust: no lock |
//! | `SCOUT` | the same hull, in the open to the right: a lock |
//! | `DEPOT` | a station behind the dust: a lock, because clouds hide ships only |
//! | `GAS` | to the left beside a planet, and takes its colour from it |
//!
//! What to do:
//!
//! 1. hold the right mouse button and Ctrl on the scout: it locks; then on the
//!    raider in the dust: it does not;
//! 2. let the weapons down and hold Ctrl on the depot behind the dust: it
//!    locks, and G flies there through the cloud;
//! 3. fly round the dust: the raider comes back on the radar.
//!
//! ```text
//! nix develop --command cargo run --example cloud_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk asserts which of the three is in sight. `NOVA_CAPTURE=1` shoots each
//! view as `cloud-<view>.png`.

#[path = "shared/docking_pair.rs"]
#[expect(dead_code, reason = "the sandbox flies the tender and never the spar")]
mod docking_pair;
#[path = "../shared/waystation.rs"]
mod waystation;

use bevy::prelude::*;
use diagnostics::{DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

const PLAYER_ID: &str = "player_spaceship";
const RAIDER_ID: &str = "raider";
const SCOUT_ID: &str = "scout";
const DEPOT_ID: &str = "depot";

const DUST_POSITION: Meters3 = Meters3::new(0.0, 0.0, -800.0);
const DUST_RADIUS: Meters = Meters(400.0);
const GAS_POSITION: Meters3 = Meters3::new(-1_900.0, 100.0, -900.0);
const GAS_RADIUS: Meters = Meters(520.0);
const PLANET_POSITION: Meters3 = Meters3::new(-3_600.0, -200.0, -2_600.0);
const RAIDER_POSITION: Meters3 = Meters3::new(0.0, 0.0, -1_400.0);
const SCOUT_POSITION: Meters3 = Meters3::new(900.0, 0.0, -1_050.0);
const DEPOT_POSITION: Meters3 = Meters3::new(60.0, 0.0, -3_000.0);

/// The stone rocks round the dust: position, radius and seed.
const ROCKS: [(Meters3, Meters, u32); 6] = [
    (Meters3::new(-470.0, 90.0, -700.0), Meters(26.0), 3),
    (Meters3::new(430.0, -150.0, -620.0), Meters(18.0), 8),
    (Meters3::new(330.0, 260.0, -1_050.0), Meters(30.0), 12),
    (Meters3::new(-310.0, -260.0, -1_000.0), Meters(22.0), 21),
    (Meters3::new(-120.0, 290.0, -560.0), Meters(9.0), 34),
    // In the dust, beside the way to the raider. A rock reaches up to six times
    // its radius: a larger one here hides the depot too.
    (Meters3::new(-50.0, 12.0, -1_140.0), Meters(8.0), 45),
];

/// The intro line.
const INTRO: &str =
    "A dust cloud hides the raider, not the depot. Raise (RMB) and lock (Ctrl) the scout, then try the raider.";

fn main() -> bevy::app::AppExit {
    let mut app = AppBuilder::new().with_game_plugins(cloud_plugin).build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.add_systems(
        PostUpdate,
        draw_the_sight
            .in_set(DiagnosticsSystems)
            .run_if(in_state(GameStates::Playing)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Startup, force_capture_resolution);
    }
    app.add_plugins(smoke::script());

    app.run()
}

fn cloud_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_scene);
}

fn object(
    id: &str,
    name: &str,
    position: Meters3,
    kind: ScenarioObjectKind,
) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position,
            rotation: Quat::IDENTITY,
        },
        kind,
    }
}

fn tender(controller: SpaceshipController, allegiance: Option<Allegiance>) -> ScenarioObjectKind {
    ScenarioObjectKind::Spaceship(SpaceshipConfig {
        controller,
        look: ShipLook::styled("base/industrial"),
        design: ShipDesignSource::Inline(docking_pair::tender()),
        allegiance,
        ..default()
    })
}

fn cloud(radius: Meters, cloud_type: CloudType, seed: u32) -> ScenarioObjectKind {
    ScenarioObjectKind::Cloud(CloudConfig {
        radius,
        cloud_type,
        seed,
        color: CloudColorType::Nearby,
    })
}

fn load_the_scene(mut commands: Commands, game_assets: Res<GameAssets>) {
    let enemy = || tender(SpaceshipController::None, Some(Allegiance::Enemy));
    let depot = ScenarioObjectKind::Station(StationConfig {
        look: ShipLook::default(),
        market: None,
        design: StationDesignSource::Prototype("base/block_waystation".into()),
        advancement: waystation::ADVANCEMENT,
        inventory: waystation::stock(),
        credits: waystation::CREDITS,
        allegiance: Allegiance::Neutral,
        derelict: false,
        initial_velocity: MetersPerSecond3::ZERO,
    });
    let mut objects = vec![
        object(
            PLAYER_ID,
            "Tender",
            Meters3::ZERO,
            tender(
                SpaceshipController::Player(PlayerControllerConfig::default()),
                None,
            ),
        ),
        object(
            "dust",
            "DUST",
            DUST_POSITION,
            cloud(DUST_RADIUS, CloudType::Dust, 5),
        ),
        object(
            "gas",
            "GAS",
            GAS_POSITION,
            cloud(GAS_RADIUS, CloudType::Gas, 11),
        ),
        object(
            "world",
            "WORLD",
            PLANET_POSITION,
            ScenarioObjectKind::Planet(PlanetConfig::new(
                PlanetType::Temperate,
                Meters(900.0),
                7,
                4_000.0,
            )),
        ),
        object(RAIDER_ID, "RAIDER", RAIDER_POSITION, enemy()),
        object(SCOUT_ID, "SCOUT", SCOUT_POSITION, enemy()),
        object(DEPOT_ID, "DEPOT", DEPOT_POSITION, depot),
    ];
    objects.extend(ROCKS.iter().map(|(position, radius, seed)| {
        object(
            &format!("rock_{seed}"),
            "ROCK",
            *position,
            ScenarioObjectKind::Asteroid(AsteroidConfig {
                design: AsteroidDesignId(format!("base/{KIND_ROCK}")),
                radius: *radius,
                initial_velocity: MetersPerSecond3::ZERO,
                texture: game_assets.asteroid_texture.clone().into(),
                kind: KIND_ROCK.into(),
                destroy_sound: None,
                lock_signature: None,
                seed: Some(*seed),
            }),
        )
    }));
    let mut actions: Vec<EventActionConfig> = objects
        .into_iter()
        .map(EventActionConfig::SpawnScenarioObject)
        .collect();
    actions.extend(ThreePointRig::around("rig", DUST_POSITION, 1.0).actions());
    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "Cloud Sandbox".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions,
        }],
        ..ScenarioConfig::new(
            "cloud_sandbox".to_string(),
            "Cloud Sandbox".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

/// Whether the player's sensors have `id`, and with a clear line to it.
fn sight(world: &World, id: &str) -> Option<bool> {
    let body = world
        .try_query::<(Entity, &EntityId)>()?
        .iter(world)
        .find(|(_, found)| found.0 == id)
        .map(|(entity, _)| entity)?;
    let mut player = world.try_query_filtered::<&SensorContacts, With<PlayerSpaceshipMarker>>()?;
    let contacts = player.iter(world).next()?;
    contacts.get(body).map(|_| contacts.in_sight(body))
}

/// The panel: what the radar makes of the three bodies.
fn draw_the_sight(world: &mut World) {
    let lines = [RAIDER_ID, SCOUT_ID, DEPOT_ID].map(|id| {
        let word = match sight(world, id) {
            Some(true) => "in sight",
            Some(false) => "hidden",
            None => "out of range",
        };
        format!("{id}: {word}")
    });
    let mut panel = world.resource_mut::<DiagnosticsPanel>();
    for line in lines {
        panel.line(line);
    }
    panel.hint("RMB", "raise the weapons: a combat lock");
    panel.hint("Ctrl", "hold on a target to lock it");
    panel.hint("G", "GOTO");
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{
        pose_camera, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS,
    };

    use super::*;

    /// Seconds the walk gives the scene to load and the sensors to answer.
    const LOAD_SECS: f32 = 120.0;
    /// Frames a view gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 20;
    /// The views after the one from the helm: name, camera and what it looks at.
    const VIEWS: [(&str, Meters3, Meters3); 6] = [
        ("dust", Meters3::new(520.0, 260.0, 320.0), DUST_POSITION),
        (
            "dust-edge",
            Meters3::new(160.0, 60.0, -330.0),
            Meters3::new(-60.0, 0.0, -800.0),
        ),
        (
            "dust-inside",
            Meters3::new(40.0, 30.0, -900.0),
            RAIDER_POSITION,
        ),
        ("raider", Meters3::new(120.0, 50.0, -1_560.0), DUST_POSITION),
        ("gas", Meters3::new(-1_500.0, 350.0, 700.0), GAS_POSITION),
        (
            "gas-inside",
            Meters3::new(-1_850.0, 120.0, -860.0),
            PLANET_POSITION,
        ),
    ];

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn shot(script: AutopilotPlugin<GameStates>, view: &str) -> AutopilotPlugin<GameStates> {
        let path = format!("cloud-{view}.png");
        let written = path.clone();
        script
            .step(format!("cloud sandbox: settle {view}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("cloud sandbox: shoot {path}"))
            .on_enter(move |world: &mut World| shoot(world, &path))
            .until(shot_written(written))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("cloud sandbox: load until the sensors have all three")
            .enter(GameStates::Loading)
            .until(when(|world| {
                [RAIDER_ID, SCOUT_ID, DEPOT_ID]
                    .iter()
                    .all(|id| sight(world, id).is_some())
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("cloud sandbox: settle the sensors")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("cloud sandbox: the dust hides the ship and not the station")
            .on_enter(|world: &mut World| {
                let seen = [RAIDER_ID, SCOUT_ID, DEPOT_ID].map(|id| sight(world, id));
                assert_eq!(
                    seen,
                    [Some(false), Some(true), Some(true)],
                    "cloud_sandbox: raider, scout and depot in sight"
                );
                info!("cloud_sandbox: PASS the dust hides the raider only");
            })
            .add();
        // The posed views show the clouds alone.
        let script = shot(script, "helm")
            .step("cloud sandbox: hide the text")
            .on_enter(|world: &mut World| {
                hide_hud(world);
                press_key(diagnostics::DIAGNOSTICS_TOGGLE_KEY)(world);
            })
            .add()
            .step("cloud sandbox: let the key go")
            .on_enter(release_key(diagnostics::DIAGNOSTICS_TOGGLE_KEY))
            .add();
        VIEWS.iter().fold(script, |script, &(view, at, look_at)| {
            let script = script
                .step(format!("cloud sandbox: stand at {view}"))
                .on_enter(move |world: &mut World| pose_camera(world, at, look_at))
                .add();
            shot(script, view)
        })
    }
}
