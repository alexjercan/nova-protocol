//! station_workers_sandbox: hire a station's workers, and buy the station
//! to take over the rest.
//!
//! One shipped waystation, HOME, stands in a void with three catalog light
//! freighters 500 m off it, at rest: its workers. Your tender spawns on
//! HOME's berth and docks. HOME'S SIDE AND WORKERS ARE DISCLOSED FIXTURE
//! STATE: HOME flies the Player side, as an Ally relation sets it, and each
//! freighter wears a generated id, an Idle assignment to HOME and its
//! civilization's market, as the open world's generator writes them. A
//! shift lasts [`SHIFT_SECS`] of play here, not the price table's hour. You
//! hold [`PLAYER_CREDITS`], enough for the station.
//!
//! What to do:
//!
//! 1. `Tab`, then the Ships tab, Job filter **For hire**: the three rows,
//!    each with one shift's fee. Pick one: **Info**, then **Hire** with the
//!    fee;
//! 2. Hire one, then its confirm: it joins your fleet and the Ships table as a Fleet row;
//!    its detail shows **Dismiss**. Each shift's end pays the next fee while
//!    your balance covers it; when it does not, the hire ends and the worker
//!    is back on the list. **Dismiss** ends it at once;
//! 3. with one worker hired, the Stations tab, **Buy station** on HOME: its
//!    books open with the worker it kept, that worker turns to
//!    your side, and the hired one stays in your fleet as your own ship with
//!    no more fees.
//!
//! The diagnostics layer (F3) is on at start: a label on each worker with
//! what it is now, and the panel with your balance, HOME's balance and each
//! hire's shift.
//!
//! ```text
//! nix develop --command cargo run --example station_workers_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk opens the Ships tab on For hire, picks the first offer and clicks its
//! Hire, checks that the confirm stands in Hire's box and cancels with
//! nobody hired. Then it double clicks Hire, checks that the worker
//! joined the fleet under one contract, shoots `station-workers-sandbox.png`
//! with `NOVA_CAPTURE=1`, and exits.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/station_void.rs"]
mod station_void;

use std::collections::BTreeMap;

use bevy::prelude::*;
use clap::Parser;
use diagnostics::{palette, DiagnosticsPanel};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

#[derive(Parser)]
#[command(name = "station_workers_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Hire a station's workers from the Ships pane, and buy the station from the \
             Stations pane to take over the rest",
    long_about = None
)]
struct Cli;

/// Scenario ids.
const HOME_ID: &str = "home";
const WORKER_IDS: [&str; 3] = ["worker_a", "worker_b", "worker_c"];

/// Where the bodies stand. The void turns HOME so its collar faces +Z,
/// where the player spawns on the berth; the workers stand on its other
/// sides.
const HOME_AT: Meters3 = Meters3::new(0.0, 0.0, 0.0);
const WORKER_AT: [Meters3; 3] = [
    Meters3::new(-500.0, 0.0, 0.0),
    Meters3::new(500.0, 0.0, 0.0),
    Meters3::new(0.0, 0.0, -500.0),
];

/// The catalog hull the workers fly.
const WORKER_HULL: &str = "light_freighter";

/// The player's balance.
const PLAYER_CREDITS: u32 = 50_000_000;

/// Play seconds one hired shift lasts in this sandbox.
const SHIFT_SECS: f32 = 60.0;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(sandbox_plugin).build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "Ships > For hire: hire HOME's workers. Stations > Buy station takes the rest.",
    ));
    app.add_systems(
        PostUpdate,
        draw_the_workers
            .in_set(diagnostics::DiagnosticsSystems)
            .after(TransformSystems::Propagate)
            .run_if(in_state(GameStates::Playing)),
    );
    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.add_plugins(smoke::script());
    app.run()
}

fn sandbox_plugin(app: &mut App) {
    station_void::stand_in_for_the_open_world(app);
    app.add_plugins(StationFleetPlugin);
    app.init_resource::<WorldClock>();
    app.init_resource::<Staging>();
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(
        Update,
        (advance_world_clock, land_the_fixture, dock_at_home)
            .chain()
            .run_if(in_state(GameStates::Playing)),
    );
}

fn load_the_void(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    ships: Res<GameShipDesigns>,
) {
    let mut objects = vec![station_void::waystation(HOME_ID, "HOME", HOME_AT)];
    for (index, (id, at)) in WORKER_IDS.iter().zip(WORKER_AT).enumerate() {
        objects.push(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: (*id).to_string(),
                name: format!("Worker {}", index + 1),
                position: at,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                design: ShipDesignSource::Inline(kit::catalog_ship(&ships, WORKER_HULL)),
                controller: SpaceshipController::AI(AIControllerConfig::default()),
                allegiance: Some(Allegiance::Neutral),
                credits: 0,
                ..default()
            }),
        });
    }
    objects.push(station_void::player(
        "Tender",
        station_void::tender_berth(HOME_AT),
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            credits: PLAYER_CREDITS,
            ..default()
        },
    ));
    commands.trigger(LoadScenario(station_void::void(
        "station_workers_sandbox",
        "Station Workers Sandbox",
        objects,
        &[(HOME_AT, 1.0)],
        &game_assets,
    )));
}

/// Whether the fixture landed and the player docked.
#[derive(Resource, Default)]
struct Staging {
    landed: bool,
    docked: bool,
}

/// The generated id the fixture gives each body.
fn body_id(stem: &str) -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::ORIGIN, stem, 0)
}

/// The scenario object with this id.
fn root(world: &mut World, id: &str) -> Option<Entity> {
    let mut objects = world.query::<(Entity, &EntityId)>();
    objects
        .iter(world)
        .find(|(_, entity_id)| entity_id.0 == id)
        .map(|(entity, _)| entity)
}

/// Once HOME and its workers carry their holds: ids, HOME's side, the
/// workers' assignments and market, the shift length.
fn land_the_fixture(world: &mut World) {
    if world.resource::<Staging>().landed {
        return;
    }
    let weighed = |world: &mut World, id: &str| {
        root(world, id).filter(|root| {
            world.get::<ShipInventory>(*root).is_some() && world.get::<HullRadius>(*root).is_some()
        })
    };
    let Some(home) = weighed(world, HOME_ID) else {
        return;
    };
    let workers: Vec<Option<Entity>> = WORKER_IDS.iter().map(|id| weighed(world, id)).collect();
    if workers.iter().any(Option::is_none) {
        return;
    }
    world
        .entity_mut(home)
        .insert((body_id(HOME_ID), Allegiance::Player));
    for (id, worker) in WORKER_IDS.iter().zip(workers.into_iter().flatten()) {
        world.entity_mut(worker).insert((
            body_id(id),
            StationAssignment {
                station: body_id(HOME_ID),
                run: WorkerRunType::Idle,
            },
            TraderMarket {
                cluster: ClusterType::RockOnly,
                civilization: CivilizationId {
                    world_seed: 1,
                    node: [0, 0, 0],
                },
                role_preference: [1.0, 1.0, 0.0, 0.0],
                target: BTreeMap::new(),
                profile: None,
            },
        ));
    }
    world
        .resource_mut::<GamePriceTable>()
        .0
        .stations
        .patrol_shift_seconds = SHIFT_SECS;
    world.resource_mut::<Staging>().landed = true;
    info!("station_workers_sandbox: HOME keeps three workers; a shift is {SHIFT_SECS} s");
}

/// Dock the player at HOME once, after the fixture.
fn dock_at_home(world: &mut World) {
    let staging = world.resource::<Staging>();
    if !staging.landed || staging.docked {
        return;
    }
    if station_void::berth_and_dock_at(world, HOME_ID) {
        world.resource_mut::<Staging>().docked = true;
        info!("station_workers_sandbox: docked at HOME");
    }
}

/// A label on each worker with what it is now, and the balances and the
/// shifts on the panel.
fn draw_the_workers(
    mut panel: ResMut<DiagnosticsPanel>,
    clock: Res<WorldClock>,
    workers: Query<
        (
            &Name,
            &GlobalTransform,
            &GeneratedBodyId,
            Option<&HireContract>,
            Option<&StationAssignment>,
            Has<PlayerFleetMarker>,
            Has<OwnedShipMarker>,
        ),
        Without<StationMarker>,
    >,
    player: Query<&ShipCredits, With<PlayerSpaceshipMarker>>,
    home: Query<(&ShipCredits, Has<OwnedStationMarker>), With<StationMarker>>,
    ledgers: Res<StationLedgers>,
) {
    if let Ok(credits) = player.single() {
        panel.line(format!("Your ship: {} cr", credits.0));
    }
    if let Ok((credits, owned)) = home.single() {
        let owner = if owned { "yours" } else { "not yours" };
        panel.line(format!("HOME: {} cr, {owner}", credits.0));
    }
    let books = ledgers.get(&body_id(HOME_ID));
    for (name, at, id, contract, assignment, fleet, owned) in &workers {
        let state = match (contract, fleet, owned) {
            (Some(contract), ..) => format!(
                "hired, {} cr a shift, {:.0} s left",
                contract.fee_cr,
                (contract.ends_at - clock.play_seconds).max(0.0),
            ),
            (None, true, true) => "your own, in the fleet".to_string(),
            (None, ..) if books.is_some_and(|books| books.workers.contains_key(id)) => {
                "on HOME's books".to_string()
            }
            (None, ..) if assignment.is_some() => "HOME's worker".to_string(),
            (None, ..) => continue,
        };
        panel.line(format!("{name}: {state}"));
        panel.label_tinted(at.translation(), format!("{name}\n{state}"), palette::OK);
    }
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            pane::InterfacePaneType,
            ships::prelude::{
                ShipJobFilterType, ShipsRuntime, SHIPS_HIRE, SHIPS_HIRE_CANCEL, SHIPS_HIRE_CONFIRM,
            },
        },
    };

    use super::*;

    /// Seconds the walk gives the void to load and dock.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames the lists get to settle before a click or the shot.
    const SETTLE_FRAMES: u32 = 10;
    /// The frame the walk shoots.
    const SHOT: &str = "station-workers-sandbox.png";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The hired escorts, by generated id.
    fn hired(world: &World) -> Vec<(GeneratedBodyId, HireContract)> {
        world
            .try_query_filtered::<(&GeneratedBodyId, &HireContract), With<PlayerFleetMarker>>()
            .map_or_else(Vec::new, |mut query| {
                query
                    .iter(world)
                    .map(|(id, contract)| (id.clone(), *contract))
                    .collect()
            })
    }

    /// Hire's box on screen before its first press.
    #[derive(Resource)]
    struct HireBox(Rect);

    /// The box on screen of the node named `name`.
    fn the_box(world: &World, name: &str) -> Rect {
        ui_node_rect(world, name)
            .unwrap_or_else(|| panic!("station_workers_sandbox: {name} is laid out"))
    }

    /// The first press put the confirm in Hire's box, with the cancel clear
    /// of it, and hired nobody.
    fn assert_the_confirm_stands_in_the_box(world: &mut World) {
        let hire = world.resource::<HireBox>().0;
        assert_eq!(
            the_box(world, SHIPS_HIRE_CONFIRM),
            hire,
            "station_workers_sandbox: the confirm takes Hire's box"
        );
        let cancel = the_box(world, SHIPS_HIRE_CANCEL);
        assert!(
            cancel.max.x <= hire.min.x,
            "station_workers_sandbox: the cancel {cancel:?} stands at the left of {hire:?}"
        );
        assert!(
            hired(world).is_empty(),
            "station_workers_sandbox: the first press hires nobody"
        );
        info!("station_workers_sandbox: PASS the confirm stands in Hire's {hire:?}");
    }

    /// The first worker joined the fleet on a contract for one shift.
    fn assert_the_hire(world: &mut World) {
        let hired = hired(world);
        let [(id, contract)] = hired.as_slice() else {
            panic!("station_workers_sandbox: one escort is hired: {hired:?}");
        };
        assert!(
            contract.fee_cr > 0,
            "station_workers_sandbox: the hire is for a fee: {contract:?}"
        );
        assert_eq!(contract.shift_seconds, f64::from(SHIFT_SECS));
        info!(
            "station_workers_sandbox: PASS the Hire button took '{id}' for {} cr a shift",
            contract.fee_cr
        );
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        AutopilotPlugin::<GameStates>::new()
            .step("station workers sandbox: load the void and dock")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.docked)
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("station workers sandbox: open the Ships tab on For hire")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<ShipsRuntime>()
                    .show(ShipJobFilterType::ForHire, None);
                station_void::open_pane(world, InterfacePaneType::Ships);
            })
            .until(ui_node_present(SHIPS_HIRE))
            .deadline(BEAT_SECS)
            .add()
            .step("station workers sandbox: settle the lists")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station workers sandbox: note Hire's box")
            .on_enter(|world: &mut World| {
                let hire = the_box(world, SHIPS_HIRE);
                world.insert_resource(HireBox(hire));
            })
            .add()
            .click_named(
                "station workers sandbox: ask to hire the first worker",
                SHIPS_HIRE,
                ui_node_present(SHIPS_HIRE_CONFIRM),
                BEAT_SECS,
            )
            .step("station workers sandbox: settle the ask")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station workers sandbox: the confirm stands in Hire's box")
            .on_enter(assert_the_confirm_stands_in_the_box)
            .add()
            .click_named(
                "station workers sandbox: cancel the hire",
                SHIPS_HIRE_CANCEL,
                ui_node_present(SHIPS_HIRE),
                BEAT_SECS,
            )
            .step("station workers sandbox: the cancel hires nobody")
            .on_enter(|world: &mut World| {
                assert!(
                    hired(world).is_empty(),
                    "station_workers_sandbox: the cancel hires nobody"
                );
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .double_click_named(
                "station workers sandbox: double click Hire",
                SHIPS_HIRE,
                BEAT_SECS,
            )
            .step("station workers sandbox: the double click hires")
            .until(when(|world| !hired(world).is_empty()))
            .deadline(BEAT_SECS)
            .add()
            .step("station workers sandbox: check the hire")
            .on_enter(assert_the_hire)
            .add()
            .step("station workers sandbox: settle the list")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("station workers sandbox: shoot the pane")
            .on_enter(|world: &mut World| shoot(world, SHOT))
            .until(shot_written(SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}
