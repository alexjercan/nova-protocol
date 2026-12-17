//! A station destroyed while one of its workers is held back from spawning
//! releases that worker for good. The shipped headless app runs a New Game
//! open world over the base content. The player stands on a worker's spot in
//! a fresh cell, so the worker is held, and the worker's station is
//! destroyed. The leave save writes the worker's descriptor with no station.
//! A second shipped app opens the save through the production Load path and
//! plays past the handback. The player steps clear, the worker spawns as no
//! station's worker, and the next save writes.

use std::{path::Path, time::Duration};

use avian3d::prelude::{AngularVelocity, LinearVelocity, Position};
use bevy::{prelude::*, time::TimeUpdateStrategy, window::PrimaryWindow};
use nova_assets::prelude::LoadedSectionPacks;
use nova_core::AppBuilder;
use nova_events::prelude::{GeneratedBodyId, Meters, Meters3, SectorCoord, WorldExtentType};
use nova_gameplay::prelude::{
    ClockFreeze, FreezeOwner, GameCargoTables, GameItems, GameMode, GameRecipes, GameResearchTree,
    GameStates, IntegrityDisabledMarker, IntegrityEnvelope, IntegrityRoot, PlayerSpaceshipMarker,
    SpaceshipRootMarker, StationAssignment, StationMarker,
};
use nova_menu::prelude::NewGameScenario;
use nova_scenario::prelude::{OpenWorldSession, RockDesigns};
use nova_ship::prelude::{DockedShip, DockingReleaseRequest, GameStyles};
use nova_world::prelude::{
    generate_sector, CurrentSector, FrozenBodyType, NovaWorldSystems, PendingSectorShip, SectorJob,
    WorldConfig, WorldObserver,
};
use nova_world_base::prelude::{
    create_world, open_world, resume_world, starting_station, NovaLayeredWorld, SaveContent,
    WorldSaveSession, WorldSaveStatus,
};

const STEP: Duration = Duration::from_micros(15_625);
const SEED: u32 = 42;
const ROLE: &str = "base/bounty_hunter";

fn shipped_app() -> App {
    let mut app = AppBuilder::headless().build();
    app.insert_resource(TimeUpdateStrategy::ManualDuration(STEP));
    app.world_mut().spawn((
        Window {
            resolution: (1280, 720).into(),
            ..default()
        },
        PrimaryWindow,
    ));
    app.add_systems(
        Update,
        finish_sector_jobs
            .after(NovaWorldSystems::Request)
            .before(NovaWorldSystems::Collect),
    );
    app.finish();
    app.cleanup();
    app
}

fn finish_sector_jobs(jobs: Query<&SectorJob>) {
    while jobs.iter().any(|job| !job.is_finished()) {
        std::thread::sleep(Duration::from_micros(100));
    }
}

fn game_state(app: &App) -> GameStates {
    app.world().resource::<State<GameStates>>().get().clone()
}

fn update_until(app: &mut App, what: &str, done: impl Fn(&mut App) -> bool) {
    for _ in 0..20_000 {
        if done(app) {
            return;
        }
        app.update();
        std::thread::sleep(Duration::from_micros(200));
    }
    panic!("{what} never happened");
}

fn boot() -> App {
    let mut app = shipped_app();
    update_until(&mut app, "the main menu", |app| {
        game_state(app) == GameStates::MainMenu
    });
    app
}

fn player(app: &mut App) -> Option<Entity> {
    app.world_mut()
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .iter(app.world())
        .next()
}

fn armed(app: &App) -> bool {
    app.world()
        .contains_resource::<WorldConfig<NovaLayeredWorld>>()
}

fn hand_off_to_play(app: &mut App) {
    app.world_mut().resource_mut::<NewGameScenario>().0 = None;
    *app.world_mut().resource_mut::<GameMode>() = GameMode::NewGame;
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
}

fn new_game(app: &mut App, worlds: &Path) {
    let world = app.world();
    let generator = NovaLayeredWorld::from_loaded(
        world.resource::<LoadedSectionPacks>(),
        world.resource::<GameStyles>(),
        world.resource::<GameItems>(),
        world.resource::<GameRecipes>(),
        world.resource::<GameResearchTree>(),
        world.resource::<GameCargoTables>(),
        world.resource::<RockDesigns>(),
        WorldExtentType::Unbounded,
    )
    .expect("the base content builds the generator");
    let start = starting_station(SEED, &generator).expect("the seed has a start");
    let (folder, lock) = create_world(worlds, "Held").unwrap();
    app.insert_resource(WorldSaveSession::created(
        folder,
        lock,
        "Held".to_string(),
        SEED,
        ROLE.into(),
    ));
    app.insert_resource(OpenWorldSession {
        seed: SEED,
        role: ROLE.into(),
        start,
    });
    hand_off_to_play(app);
}

/// The leave save's outcome: the new generation, or the failure text.
fn leave_save(app: &mut App) -> Result<u64, String> {
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::ZERO));
    let before = match app.world().resource::<WorldSaveSession>().status() {
        WorldSaveStatus::Saved { generation } => *generation,
        _ => 0,
    };
    app.world_mut()
        .resource_mut::<WorldSaveSession>()
        .request_leave()
        .expect("no leave save is live");
    update_until(app, "the leave save to end", |app| {
        let session = app.world().resource::<WorldSaveSession>();
        match session.status() {
            WorldSaveStatus::Saved { generation } => session.is_idle() && *generation > before,
            WorldSaveStatus::Failed(_) => true,
            _ => false,
        }
    });
    app.insert_resource(TimeUpdateStrategy::ManualDuration(STEP));
    match app.world().resource::<WorldSaveSession>().status() {
        WorldSaveStatus::Saved { generation } => Ok(*generation),
        WorldSaveStatus::Failed(reason) => Err(reason.clone()),
        other => Err(format!("unexpected status {other:?}")),
    }
}

fn place(app: &mut App, ship: Entity, at: Meters3) {
    let at = at.to_engine();
    let mut body = app.world_mut().entity_mut(ship);
    body.insert((
        Position(at),
        LinearVelocity(Vec3::ZERO),
        AngularVelocity(Vec3::ZERO),
    ));
    body.get_mut::<Transform>().unwrap().translation = at;
}

/// The held entry of `worker`, with the station its descriptor names.
fn held(app: &mut App, worker: &GeneratedBodyId) -> Option<Option<GeneratedBodyId>> {
    app.world_mut()
        .query::<&PendingSectorShip>()
        .iter(app.world())
        .find(|held| held.ship().id == *worker)
        .map(|held| {
            held.ship()
                .assignment
                .as_ref()
                .map(|work| work.station.clone())
        })
}

fn live_body(app: &mut App, id: &GeneratedBodyId) -> Option<Entity> {
    app.world_mut()
        .query::<(Entity, &GeneratedBodyId)>()
        .iter(app.world())
        .find(|(_, body)| *body == id)
        .map(|(entity, _)| entity)
}

#[test]
fn a_destroyed_station_releases_its_held_worker_across_a_save_and_load() {
    let root = tempfile::tempdir().unwrap();
    std::env::set_var(nova_assets::storage::CONFIG_ROOT_ENV, root.path());
    std::env::set_var(
        "BEVY_ASSET_ROOT",
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../.."),
    );
    std::env::set_var("NOVA_SEED", "7");
    let worlds = root.path().join("worlds");

    // A: New Game, undock.
    let mut a = boot();
    new_game(&mut a, &worlds);
    update_until(&mut a, "the armed world", |app| {
        armed(app) && player(app).is_some()
    });
    let me = player(&mut a).unwrap();
    let observer = a
        .world_mut()
        .query_filtered::<Entity, With<WorldObserver>>()
        .single(a.world())
        .expect("one observer");
    assert_eq!(observer, me, "the observer is the player ship");
    update_until(&mut a, "the start dock", |app| {
        app.world().get::<DockedShip>(me).is_some()
    });
    for _ in 0..240 {
        a.update();
    }
    a.world_mut().trigger(DockingReleaseRequest { entity: me });
    update_until(&mut a, "the undock", |app| {
        app.world().get::<DockedShip>(me).is_none()
    });
    for _ in 0..120 {
        a.update();
    }
    let reach = Meters::from_engine(a.world().get::<IntegrityEnvelope>(me).unwrap().0);

    // A fresh cell with a living station and one of its intact workers that
    // stands clear of the station by more than the observer's reach.
    let config = a
        .world()
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .clone();
    let here = a.world().resource::<CurrentSector>().0;
    let mut found = None;
    'search: for k in 6..40 {
        for (dx, dy, dz) in [(k, 0, 0), (-k, 0, 0), (0, 0, k), (0, 0, -k)] {
            let coord = SectorCoord::new(here.x + dx, here.y + dy, here.z + dz);
            let Ok(description) = generate_sector(&config, coord) else {
                continue;
            };
            for worker in description.ships() {
                let Some(work) = &worker.assignment else {
                    continue;
                };
                let Some(station) = description
                    .stations()
                    .iter()
                    .find(|station| station.id == work.station && !station.spawn.derelict)
                else {
                    continue;
                };
                let gap = worker.position.distance(station.position).0;
                if gap > station.clearance.0 + reach.0 + 500.0 {
                    found = Some((coord, worker.clone(), station.clone()));
                    break 'search;
                }
            }
        }
    }
    let (_, worker, station) = found.expect("a fresh cell with a clear worker");

    // Stand on the worker's spot: its cell materializes with it held.
    place(&mut a, me, worker.position);
    let worker_id = worker.id.clone();
    let station_id = station.id.clone();
    update_until(&mut a, "the worker held and its station live", |app| {
        held(app, &worker_id).is_some() && live_body(app, &station_id).is_some()
    });
    assert_eq!(
        held(&mut a, &worker_id),
        Some(Some(station_id.clone())),
        "held with its assignment"
    );

    // Destroy the station the way integrity does: disable its root.
    let station_entity = live_body(&mut a, &station_id).unwrap();
    assert!(
        a.world().get::<IntegrityRoot>(station_entity).is_some(),
        "the station root is an integrity root"
    );
    assert!(a.world().get::<StationMarker>(station_entity).is_some());
    a.world_mut()
        .entity_mut(station_entity)
        .insert(IntegrityDisabledMarker);
    update_until(&mut a, "the station gone", |app| {
        live_body(app, &station_id).is_none()
    });
    for _ in 0..10 {
        a.update();
    }
    assert_eq!(
        held(&mut a, &worker_id),
        Some(None),
        "the worker is still held, released from its station"
    );

    let first = leave_save(&mut a).expect("the save of the released worker writes");
    drop(a);

    // B: reopen through the production Load path.
    let mut b = boot();
    let (folder, lock, header, state) = open_world(&worlds, "held", &SaveContent::of(b.world()))
        .expect("the save of the released worker opens");
    assert_eq!(header.generation, first);
    let stored: Vec<Option<GeneratedBodyId>> = state
        .sectors
        .iter()
        .flat_map(|(_, record)| record.each_body())
        .filter_map(|body| match body.body() {
            FrozenBodyType::PendingShip(ship) if ship.id == worker_id => {
                Some(ship.assignment.as_ref().map(|work| work.station.clone()))
            }
            _ => None,
        })
        .collect();
    assert_eq!(
        stored,
        vec![None],
        "the save holds the worker's descriptor, working for no station"
    );
    assert!(
        state
            .sectors
            .iter()
            .flat_map(|(_, record)| record.each_body())
            .all(|body| body.id() != Some(station_id.to_string().as_str())),
        "the destroyed station is not saved"
    );
    resume_world(b.world_mut(), folder, lock, &header, state);
    hand_off_to_play(&mut b);
    update_until(&mut b, "the loaded world playing", |app| {
        armed(app) && player(app).is_some()
    });
    update_until(&mut b, "the cell live", |app| {
        held(app, &worker_id).is_some() || live_body(app, &worker_id).is_some()
    });
    // Handback: the resume cover releases the clocks.
    update_until(&mut b, "the resume handback", |app| {
        !app.world()
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume)
    });
    for _ in 0..60 {
        b.update();
    }
    assert!(
        !b.world().resource::<WorldSaveSession>().is_spent(),
        "the Load handed back a live session"
    );
    assert_eq!(
        held(&mut b, &worker_id),
        Some(None),
        "the worker is held again as its descriptor, working for no station"
    );

    // Step clear of the worker so it spawns.
    let me = player(&mut b).unwrap();
    let away = worker.position + Meters3::new(worker.clearance.0 + reach.0 + 300.0, 0.0, 0.0);
    place(&mut b, me, away);
    update_until(&mut b, "the worker spawned", |app| {
        app.world_mut()
            .query_filtered::<&GeneratedBodyId, With<SpaceshipRootMarker>>()
            .iter(app.world())
            .any(|id| *id == worker_id)
    });
    for _ in 0..10 {
        b.update();
    }
    let spawned = live_body(&mut b, &worker_id).unwrap();
    assert!(
        b.world().get::<StationAssignment>(spawned).is_none(),
        "the worker spawns as no station's worker"
    );

    let next = leave_save(&mut b).expect("the save after the worker spawned writes");
    assert!(next > first, "the next save is a newer generation");
}
