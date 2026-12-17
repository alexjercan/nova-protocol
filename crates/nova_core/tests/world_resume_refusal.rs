//! A Load whose window never fills is refused past
//! `WORLD_RESUME_SECONDS_MAX`, releasing the clocks instead of holding it
//! forever. Case one is an unfilled sector window; case two is a saved
//! owner id with no live ship. Between them, a sector that faults under the
//! cover refuses the Load on that frame instead of at the bound, and a sector
//! that faults after the Load handed the world back ends it: the write
//! started before the fault commits, nothing after it is written, and the
//! lock is held until that write ends.
//!
//! The rig is the production path (`NovaMenuPlugin`'s Retry pipeline,
//! `LoadingScreenPlugin`'s progress line, `nova_world_base`'s real restore)
//! through its `test_support` fixture, reaching the `pub(crate)` `WorldsRoot`
//! via `NOVA_CONFIG_ROOT`, the lever `NovaMenuPlugin::build` reads first.

use std::{
    sync::{mpsc, Arc, Condvar, Mutex},
    time::Duration,
};

use bevy::{
    prelude::*,
    state::app::StatesPlugin,
    time::{TimePlugin, TimeUpdateStrategy},
    ui_widgets::Activate,
};
use bevy_rand::prelude::{EntropyPlugin, WyRand};
use nova_assets::prelude::LoadedSectionPacks;
use nova_core::loading_screen::LoadingScreenPlugin;
use nova_gameplay::prelude::{
    resumed_lifetime, AssetRef, ClockFreeze, DamageType, FreezeOwner, FrozenRoundFlight,
    GameEncounters, GameItems, GameMode, GameNovaWorld, GameRecipes, GameResearchTree, GameStates,
    PauseStates, PlayerSpaceshipMarker, ProjectileDamage, SavedLifetime, SavedOwner,
};
use nova_menu::prelude::NovaMenuPlugin;
use nova_scenario::prelude::{
    CurrentScenario, GameScenarios, GameShipDesigns, GameStartRoles, InterfaceFeatureType,
    ScenarioConfig, ScenarioWorldType, TrainingStart,
};
use nova_ship::prelude::{thaw_round, FrozenRound, GameSections, RoundSourceType};
use nova_world::prelude::{
    CurrentSector, SectorCoord, SectorFault, SectorFaults, SectorRoot, WorldConfig,
};
use nova_world_base::{
    prelude::{
        create_world, open_world, NovaLayeredWorld, RegisteredScenarios, ResumedWorld,
        WorldRefusal, WorldResumeProgress, WorldResumeRefused, WorldSaveSession, WorldSaveState,
        WorldSaveStatus, WORLD_RESUME_SECONDS_MAX,
    },
    test_support::{arm_save_fixture, WorldSaveTestPlugin, FIXTURE_ROLE_ID},
};

/// A scenario config with only the fields `CurrentScenario` needs: the Retry
/// path's "Pause Retry Button" only spawns over a `Some` scenario
/// (`nova_menu::pause::reconcile_pause_overlay`'s `live` check).
fn dummy_scenario(id: &str) -> ScenarioConfig {
    ScenarioConfig {
        description: "Test".to_string(),
        events: vec![],
        ..ScenarioConfig::new(
            id.to_string(),
            "Test".to_string(),
            AssetRef::default(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

fn find_named(app: &mut App, name: &str) -> Option<Entity> {
    let mut q = app.world_mut().query::<(Entity, &Name)>();
    q.iter(app.world())
        .find(|(_, n)| n.as_str() == name)
        .map(|(e, _)| e)
}

fn all_texts(app: &mut App) -> Vec<String> {
    let mut q = app.world_mut().query::<&Text>();
    q.iter(app.world()).map(|t| t.0.clone()).collect()
}

/// The same scan as [`all_texts`], but from `&App` so it can run inside an
/// [`update_until`] predicate.
fn texts_now(app: &App) -> Vec<String> {
    app.world()
        .iter_entities()
        .filter_map(|entity| entity.get::<Text>())
        .map(|text| text.0.clone())
        .collect()
}

/// The refusal tag of the selected world's Load details, once it renders.
/// The screen shows the refusal's kind; the reason goes to the log.
fn refusal_tag(app: &App) -> Option<String> {
    let tag = app.world().iter_entities().find(|entity| {
        entity
            .get::<Name>()
            .is_some_and(|name| name.as_str() == "Load World Details Refusal")
    })?;
    tag.get::<Children>()?
        .iter()
        .find_map(|child| app.world().get::<Text>(child).map(|text| text.0.clone()))
}

/// Whether a Load row wears the Invalid badge.
fn row_invalid(app: &App) -> bool {
    app.world().iter_entities().any(|entity| {
        entity
            .get::<Name>()
            .is_some_and(|name| name.as_str() == "Load World Row Invalid")
    })
}

/// The reason of the refusal the Load raised on this frame.
fn refused_reason(app: &App) -> String {
    app.world()
        .get_resource::<WorldResumeRefused>()
        .expect("the Load is refused on the frame it breaches its bound")
        .reason
        .clone()
}

fn press(app: &mut App, name: &str) {
    let entity = find_named(app, name).unwrap_or_else(|| panic!("no entity named '{name}'"));
    app.world_mut().trigger(Activate { entity });
    app.update();
}

/// Step frames with a tiny real-time tick, sleeping a little between them so
/// the save's background `IoTaskPool` write actually gets wall-clock time to
/// run (matches `nova_menu::tests::leave`'s own `update_until`).
fn update_until(app: &mut App, what: &str, done: impl Fn(&App) -> bool) {
    for _ in 0..2_000 {
        if done(app) {
            return;
        }
        app.update();
        std::thread::sleep(Duration::from_millis(1));
    }
    panic!("{what} never happened");
}

fn session(app: &App) -> Option<&WorldSaveSession> {
    app.world().get_resource::<WorldSaveSession>()
}

fn game_state(app: &App) -> GameStates {
    app.world().resource::<State<GameStates>>().get().clone()
}

fn files_bytes(dir: &std::path::Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            let bytes = std::fs::read(entry.path()).unwrap();
            (name, bytes)
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[test]
fn a_load_that_cannot_fill_its_window_is_refused_and_releases_the_clocks() {
    let config_root = tempfile::tempdir().unwrap();
    // This binary runs exactly one `#[test]`, so mutating the env is not a race.
    std::env::set_var(nova_assets::storage::CONFIG_ROOT_ENV, config_root.path());
    let worlds_root = config_root.path().join("worlds");

    let mut app = App::new();
    // `init_interface_icons` below draws its masks into `Assets<Image>`,
    // which `AssetPlugin` adds (`AppBuilder` orders it ahead of the menu in
    // production).
    app.add_plugins(bevy::asset::AssetPlugin::default());
    app.add_plugins(TimePlugin);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        16,
    )));
    app.add_plugins(StatesPlugin);
    // The menu backdrop's shared RNG entity; `nova_gameplay::plugin` adds this
    // in the production app, which this rig does not bring in whole.
    app.add_plugins(EntropyPlugin::<WyRand>::with_seed(42u64.to_ne_bytes()));
    app.init_state::<GameStates>();
    app.init_state::<PauseStates>();
    app.init_resource::<GameMode>();
    app.init_resource::<ButtonInput<KeyCode>>();
    app.init_resource::<ButtonInput<MouseButton>>();
    // The menu's back-key chips read the last input device with a hard `Res`;
    // `NovaInputPlugin` installs it in production.
    app.init_resource::<nova_input::prelude::InputDeviceType>();
    app.init_resource::<ClockFreeze>();
    // `load_menu_ambience` (`OnEnter(MainMenu)`) reads this with a hard `Res`;
    // empty is a legal "no clean backdrop" catalog.
    // The save names the open world's scenario; a Load checks it is registered.
    let mut scenarios = GameScenarios::default();
    scenarios.insert("open_world".to_string(), dummy_scenario("open_world"));
    app.insert_resource(scenarios);
    app.init_resource::<TrainingStart>();
    // The New Game modal's role details name each role's hull from the ship
    // catalog; empty is enough for a rig that never opens it.
    app.init_resource::<GameShipDesigns>();
    // `refresh_start_role_details` reads the section catalog with a hard
    // `Res`; empty is enough for a rig that never opens the role details.
    app.init_resource::<GameSections>();
    // `build_menu_previews` and `refresh_seed_preview` read the style
    // catalog with a hard `Res`; the fixture styles cover every role and
    // station archetype `arm_save_fixture` below also needs.
    app.insert_resource(nova_world_base::test_support::fixture_styles());
    // `refresh_load_list` reads the icon masks with a hard `Res`;
    // `InterfacePlugin` draws them from `AssetServer` in production, and
    // its fields are private to `nova_interface`, so this rig runs the same
    // `Startup` system instead of hand-building the resource.
    app.init_asset::<Image>();
    app.init_resource::<nova_gameplay::prelude::ItemCategoryIcons>();
    app.add_systems(Startup, nova_interface::prelude::init_interface_icons);

    app.add_plugins(LoadingScreenPlugin);
    app.add_plugins(NovaMenuPlugin);

    // Before the world arms: a scenario changing under an armed world is a
    // reload, and `reconcile_pause_overlay` only spawns "Pause Retry Button"
    // over a live scenario.
    app.insert_resource(CurrentScenario(Some(dummy_scenario("open_world"))));

    app.add_plugins(WorldSaveTestPlugin);
    // `NovaWorldPlugin` owns this; the rig has no streaming, so the fault
    // case below writes the one a worker would.
    app.init_resource::<SectorFaults>();
    arm_save_fixture(app.world_mut());
    // Captured before Retry removes it: `resume_world` always clears
    // `WorldConfig<NovaLayeredWorld>`, and the scenario loader that would
    // normally re-arm it is not part of this rig. See the re-arm below.
    let armed_config = app
        .world()
        .resource::<WorldConfig<NovaLayeredWorld>>()
        .clone();
    let packs = app.world().resource::<LoadedSectionPacks>().clone();

    let (folder, lock) = create_world(&worlds_root, "Resume").unwrap();
    let slug = folder.slug.clone();
    app.insert_resource(WorldSaveSession::created(
        folder,
        lock,
        "Resume".to_string(),
        42,
        FIXTURE_ROLE_ID.into(),
    ));
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
    app.update();
    update_until(&mut app, "the first save", |app| {
        session(app).is_some_and(|session| {
            session.is_idle() && *session.status() == WorldSaveStatus::Saved { generation: 1 }
        })
    });
    let before = files_bytes(&worlds_root.join(&slug));

    // ESC, then Retry ("Load last save"): the world was never listed by
    // `on_load_screen`, so this is exactly the New Game -> Retry gap D-T8
    // closes with a fresh re-read rather than a patch to a stale list.
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::Escape);
        keys.clear();
    }
    app.update();
    assert_eq!(pause_state(&app), PauseStates::Paused);
    assert!(
        find_named(&mut app, "Pause Retry Button").is_some(),
        "a live scenario offers Retry"
    );

    press(&mut app, "Pause Retry Button");
    // `PendingLeave` is private; `ResumedWorld` is the public signal that
    // `resume_world` ran, inserted first after it clears `WorldConfig`.
    update_until(&mut app, "the retry to resume the world", |app| {
        app.world().get_resource::<ResumedWorld>().is_some()
    });

    // Standing in for the scenario arm this rig has no loader for: a real
    // Load re-arms `WorldConfig` from the scenario (same seed, same
    // generator); here it is re-armed at `active_radius: 0` on purpose, so
    // the desired window is exactly the one sector (the origin) that this
    // rig never spawns a `SectorRoot` for - "a load that cannot fill its
    // window" without a generator or a streaming pipeline.
    app.world_mut().remove_resource::<ResumedWorld>();
    app.world_mut().insert_resource(WorldConfig {
        active_radius: 0,
        ..armed_config.clone()
    });
    app.update();
    // The loading screen's text animates a frame after `resume_world` fires
    // it, so wait for the line instead of assuming one `app.update()` covers both.
    update_until(&mut app, "the resume progress line to render", |app| {
        texts_now(app)
            .iter()
            .any(|text| text == "RESTORING SECTORS 0 / 1")
    });

    assert!(
        app.world()
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume),
        "the Load holds the clocks while its window is not live"
    );
    assert!(app.world().resource::<Time<Virtual>>().is_paused());
    let progress = *app.world().resource::<WorldResumeProgress>();
    assert_eq!(progress.live, 0);
    assert_eq!(progress.desired, 1);

    // Comfortably under `WORLD_RESUME_SECONDS_MAX` (240 s): still held.
    app.world_mut()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            WORLD_RESUME_SECONDS_MAX - 1.0,
        )));
    app.update();
    assert!(
        app.world()
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume),
        "still under the bound"
    );
    assert!(app.world().resource::<Time<Virtual>>().is_paused());
    assert!(app.world().get_resource::<WorldResumeRefused>().is_none());

    // Past the bound: refused on this frame.
    app.world_mut()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            2.0,
        )));
    app.update();
    // Still `Playing` this frame (`StateTransition` runs before `Update`):
    // proves `end_resume` released the clocks, not the later `OnExit` safety net.
    assert_eq!(game_state(&app), GameStates::Playing);
    assert!(
        !app.world()
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume),
        "the refusal releases the clocks on the frame it happens, before `OnExit(Playing)`'s own safety net could"
    );
    assert!(!app.world().resource::<Time<Virtual>>().is_paused());
    let reason = refused_reason(&app);
    assert!(
        reason.contains("did not come back within 240"),
        "the refusal names the unfilled window: {reason}"
    );

    // The Load list rebuilds only once `LoadPanel` exists (`OnEnter(MainMenu)`
    // UI), so drive frames until the MainMenu re-entry settles.
    update_until(&mut app, "the MainMenu transition to settle", |app| {
        game_state(app) == GameStates::MainMenu
            && app.world().get_resource::<WorldSaveSession>().is_none()
    });
    update_until(&mut app, "the refused Load row to render", |app| {
        row_invalid(app) && refusal_tag(app).is_some()
    });
    assert_eq!(
        refusal_tag(&app).as_deref(),
        Some("UNRESTORED"),
        "the selected world's details tag the refusal's kind"
    );

    assert!(
        !app.world()
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume),
        "the refusal releases the clocks"
    );
    assert!(!app.world().resource::<Time<Virtual>>().is_paused());
    assert!(app.world().get_resource::<WorldSaveSession>().is_none());
    assert!(app.world().get_resource::<WorldResumeRefused>().is_none());
    assert_eq!(game_state(&app), GameStates::MainMenu);

    let texts = all_texts(&mut app);
    assert!(
        !texts
            .iter()
            .any(|text| text.starts_with("RESTORING SECTORS")),
        "the progress line is empty once the resume ends"
    );
    assert!(
        app.world().get_resource::<WorldResumeProgress>().is_none(),
        "the progress resource is gone, which is what empties the line"
    );

    // The lock is free: a fresh open succeeds (and is dropped at once).
    {
        let opened = open_world(
            &worlds_root,
            &slug,
            &packs,
            app.world().resource::<GameStartRoles>(),
            app.world().resource::<GameItems>(),
            &RegisteredScenarios::of(app.world()),
            app.world().resource::<GameShipDesigns>(),
            app.world().resource::<GameRecipes>(),
            app.world().resource::<GameNovaWorld>().item_use_rules(),
            app.world().resource::<GameEncounters>(),
            app.world().resource::<GameResearchTree>(),
        );
        assert!(opened.is_ok(), "world.lock is free: {opened:?}");
    }

    assert_eq!(
        before,
        files_bytes(&worlds_root.join(&slug)),
        "nothing was written by the refused Load"
    );

    // === A sector fault under the cover ===
    //
    // The same unfilled window as case one, but a worker refuses the origin
    // cell while the Load still holds the clocks: the Load is refused on
    // that frame, naming the cell and the cause, not at the bound.
    app.world_mut()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            16,
        )));
    let (folder3, lock3) = create_world(&worlds_root, "Faulted").unwrap();
    let slug3 = folder3.slug.clone();
    app.insert_resource(WorldSaveSession::created(
        folder3,
        lock3,
        "Faulted".to_string(),
        42,
        FIXTURE_ROLE_ID.into(),
    ));
    app.world_mut()
        .insert_resource(CurrentSector(SectorCoord::ORIGIN));
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
    app.update();
    update_until(&mut app, "the faulted world's save", |app| {
        session(app).is_some_and(|session| {
            session.is_idle() && *session.status() == WorldSaveStatus::Saved { generation: 1 }
        })
    });
    let before3 = files_bytes(&worlds_root.join(&slug3));

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::Escape);
        keys.clear();
    }
    app.update();
    assert_eq!(pause_state(&app), PauseStates::Paused);
    press(&mut app, "Pause Retry Button");
    update_until(&mut app, "the retry to resume the faulted world", |app| {
        app.world().get_resource::<ResumedWorld>().is_some()
    });
    app.world_mut().remove_resource::<ResumedWorld>();
    app.world_mut().insert_resource(WorldConfig {
        active_radius: 0,
        ..armed_config.clone()
    });
    app.update();
    update_until(&mut app, "the faulted world's progress line", |app| {
        texts_now(app)
            .iter()
            .any(|text| text == "RESTORING SECTORS 0 / 1")
    });
    assert!(
        app.world()
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume),
        "the Load holds the clocks before the fault"
    );

    // What `collect_sector_jobs` keeps when the origin's worker refuses it.
    app.world_mut().resource_mut::<SectorFaults>().0.insert(
        SectorCoord::ORIGIN,
        SectorFault::Manifest {
            id: SectorCoord::ORIGIN.slug(),
            field: "coord",
            value: "(9, 9, 9), not the requested (0, 0, 0)".to_string(),
        },
    );
    app.update();
    assert_eq!(game_state(&app), GameStates::Playing);
    let reason = refused_reason(&app);
    assert!(
        reason.starts_with("the sector (0, 0, 0) could not be prepared: ")
            && reason.contains("has coord (9, 9, 9), not the requested (0, 0, 0)"),
        "the refusal names the cell and the cause: {reason}"
    );
    assert!(
        !app.world()
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume),
        "the refusal releases the clocks on the fault's frame"
    );
    assert!(!app.world().resource::<Time<Virtual>>().is_paused());
    assert!(
        app.world().get_resource::<WorldResumeProgress>().is_none(),
        "the cover comes down"
    );
    assert!(
        session(&app).is_none_or(WorldSaveSession::is_spent),
        "the refused Load saves nothing more"
    );

    update_until(&mut app, "the faulted MainMenu transition", |app| {
        game_state(app) == GameStates::MainMenu
            && app.world().get_resource::<WorldSaveSession>().is_none()
    });
    update_until(&mut app, "the faulted Load row to render", |app| {
        row_invalid(app) && refusal_tag(app).is_some()
    });
    assert_eq!(refusal_tag(&app).as_deref(), Some("UNRESTORED"));
    assert!(app.world().get_resource::<WorldResumeRefused>().is_none());
    {
        let opened = open_world(
            &worlds_root,
            &slug3,
            &packs,
            app.world().resource::<GameStartRoles>(),
            app.world().resource::<GameItems>(),
            &RegisteredScenarios::of(app.world()),
            app.world().resource::<GameShipDesigns>(),
            app.world().resource::<GameRecipes>(),
            app.world().resource::<GameNovaWorld>().item_use_rules(),
            app.world().resource::<GameEncounters>(),
            app.world().resource::<GameResearchTree>(),
        );
        assert!(opened.is_ok(), "world.lock is free: {opened:?}");
    }
    assert_eq!(
        before3,
        files_bytes(&worlds_root.join(&slug3)),
        "nothing was written over the save by the faulted Load"
    );
    // Standing in for `Cleanup`, which drops the faults on the next arm.
    app.world_mut().resource_mut::<SectorFaults>().0.clear();
    app.update();

    // === A sector fault after handback ===
    //
    // A Load that comes back hands the world over; then every IO thread is
    // held, so the next save's writer is in flight but cannot finish, and a
    // second crossing's snapshot waits for it. The fault spends the session
    // before that frame's save request; the menu then drops the session with
    // the writer still in flight.
    let (folder4, lock4) = create_world(&worlds_root, "Handback").unwrap();
    let slug4 = folder4.slug.clone();
    app.insert_resource(WorldSaveSession::created(
        folder4,
        lock4,
        "Handback".to_string(),
        42,
        FIXTURE_ROLE_ID.into(),
    ));
    app.world_mut()
        .insert_resource(CurrentSector(SectorCoord::ORIGIN));
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
    app.update();
    update_until(&mut app, "the handback world's save", |app| {
        session(app).is_some_and(|session| {
            session.is_idle() && *session.status() == WorldSaveStatus::Saved { generation: 1 }
        })
    });
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::Escape);
        keys.clear();
    }
    app.update();
    press(&mut app, "Pause Retry Button");
    update_until(&mut app, "the retry to resume the handback world", |app| {
        app.world().get_resource::<ResumedWorld>().is_some()
    });
    app.world_mut().remove_resource::<ResumedWorld>();
    app.world_mut().insert_resource(WorldConfig {
        active_radius: 0,
        ..armed_config.clone()
    });
    let root4 = app.world_mut().spawn(SectorRoot(SectorCoord::ORIGIN)).id();
    app.update();
    update_until(&mut app, "the Load to hand the world back", |app| {
        !app.world()
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume)
            && app.world().get_resource::<WorldResumeProgress>().is_none()
            && session(app).is_some_and(WorldSaveSession::is_idle)
    });
    assert!(app.world().get_resource::<WorldResumeRefused>().is_none());
    let WorldSaveStatus::Saved {
        generation: committed,
    } = *session(&app).expect("the Load's session").status()
    else {
        panic!("the Load's session has a save");
    };

    let pool = bevy::tasks::IoTaskPool::get();
    let gate = Arc::new((Mutex::new(false), Condvar::new()));
    let (started, held) = mpsc::channel();
    for _ in 0..pool.thread_num() {
        let gate = Arc::clone(&gate);
        let started = started.clone();
        pool.spawn(async move {
            started.send(()).unwrap();
            let (open, opened) = &*gate;
            let mut open = open.lock().unwrap();
            while !*open {
                open = opened.wait(open).unwrap();
            }
        })
        .detach();
    }
    for _ in 0..pool.thread_num() {
        held.recv_timeout(Duration::from_secs(10))
            .expect("every IO thread takes a hold");
    }

    let next = format!("state.{}.ron", committed + 1);
    let later = format!("state.{}.ron", committed + 2);
    let folder4 = worlds_root.join(&slug4);
    app.world_mut()
        .insert_resource(CurrentSector(SectorCoord::new(1, 0, 0)));
    app.update();
    assert!(
        session(&app).is_some_and(WorldSaveSession::is_writing),
        "the crossing's writer is in flight"
    );
    app.world_mut()
        .insert_resource(CurrentSector(SectorCoord::new(2, 0, 0)));
    app.update();
    assert!(
        session(&app).is_some_and(WorldSaveSession::is_writing),
        "the second crossing waits for the writer"
    );

    let cell = SectorCoord::new(3, 0, 0);
    let fault = SectorFault::Manifest {
        id: cell.slug(),
        field: "coord",
        value: "(9, 9, 9), not the requested (3, 0, 0)".to_string(),
    };
    app.world_mut()
        .resource_mut::<SectorFaults>()
        .0
        .insert(cell, fault.clone());
    app.world_mut().insert_resource(CurrentSector(cell));
    app.update();
    assert!(
        session(&app).is_none_or(WorldSaveSession::is_spent),
        "the fault spends the session on its frame"
    );
    assert!(app.world().get_resource::<WorldResumeRefused>().is_none());
    update_until(&mut app, "the faulted world to end", |app| {
        game_state(app) == GameStates::MainMenu
            && app.world().get_resource::<WorldSaveSession>().is_none()
    });
    assert!(app.world().get_resource::<WorldResumeRefused>().is_none());
    // The menu reports the world, the sector and the cause, says earlier
    // saves are kept, and marks no Load row Unrestored.
    app.update();
    let report: Vec<String> = [
        "World Stopped Banner",
        "World Stopped World",
        "World Stopped Sector",
        "World Stopped Cause",
        "World Stopped Saves",
    ]
    .into_iter()
    .map(|name| {
        let line = find_named(&mut app, name).unwrap_or_else(|| panic!("no '{name}'"));
        app.world().get::<Text>(line).unwrap().0.clone()
    })
    .collect();
    assert_eq!(
        report,
        [
            "WORLD STOPPED".to_string(),
            "Handback".to_string(),
            "Sector (3, 0, 0) could not be prepared.".to_string(),
            fault.to_string(),
            "Saves written before this are kept.".to_string(),
        ],
        "the World stopped report"
    );
    assert!(
        !all_texts(&mut app).iter().any(|text| text == "Unrestored"),
        "the faulted world's Load row is not marked Unrestored"
    );
    press(&mut app, "World Stopped Acknowledge Button");
    assert!(
        find_named(&mut app, "World Stopped Overlay").is_none(),
        "OK dismisses the report"
    );
    assert!(
        matches!(
            open_world(
                &worlds_root,
                &slug4,
                &packs,
                app.world().resource::<GameStartRoles>(),
                app.world().resource::<GameItems>(),
                &RegisteredScenarios::of(app.world()),
                app.world().resource::<GameShipDesigns>(),
                app.world().resource::<GameRecipes>(),
                app.world().resource::<GameNovaWorld>().item_use_rules(),
                app.world().resource::<GameEncounters>(),
                app.world().resource::<GameResearchTree>(),
            ),
            Err(WorldRefusal::Locked)
        ),
        "the write in flight keeps the world locked after the session is gone"
    );
    assert!(!folder4.join(&next).exists());

    {
        let (open, opened) = &*gate;
        *open.lock().unwrap() = true;
        opened.notify_all();
    }
    let mut reopened = None;
    for _ in 0..10_000 {
        match open_world(
            &worlds_root,
            &slug4,
            &packs,
            app.world().resource::<GameStartRoles>(),
            app.world().resource::<GameItems>(),
            &RegisteredScenarios::of(app.world()),
            app.world().resource::<GameShipDesigns>(),
            app.world().resource::<GameRecipes>(),
            app.world().resource::<GameNovaWorld>().item_use_rules(),
            app.world().resource::<GameEncounters>(),
            app.world().resource::<GameResearchTree>(),
        ) {
            Ok((_, _, header, _)) => {
                reopened = Some(header.generation);
                break;
            }
            Err(WorldRefusal::Locked) => std::thread::sleep(Duration::from_millis(1)),
            Err(refusal) => panic!("the handback world reopens: {refusal:?}"),
        }
    }
    assert_eq!(
        reopened,
        Some(committed + 1),
        "the write started before the fault commits, and frees the lock when it ends"
    );
    assert!(folder4.join(&next).exists());
    assert!(
        !folder4.join(&later).exists(),
        "the snapshot that waited and the fault's crossing are never written"
    );

    app.world_mut().despawn(root4);
    app.world_mut().resource_mut::<SectorFaults>().0.clear();
    app.update();

    // === Case two: a saved owner id with no live ship ===
    //
    // The fixture player outlives case one (this rig has no `nova_world`
    // `Cleanup` to despawn it). It fires a round that saves with
    // `SavedOwner::Ship`, then the owner is despawned so the resumed window
    // cannot find it - the same rig gap as case one, on a ship id instead of
    // a sector.
    //
    // Case one left `TimeUpdateStrategy` at 2 s/frame to breach its bound;
    // reset it, or every setup frame below would breach case two's bound too.
    app.world_mut()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
            16,
        )));

    let player = app
        .world_mut()
        .query_filtered::<Entity, With<PlayerSpaceshipMarker>>()
        .single(app.world())
        .expect("the fixture player is still alive");

    let flight = FrozenRoundFlight {
        translation: Vec3::new(3.0, 0.0, -10.0),
        rotation: Quat::IDENTITY,
        velocity: Vec3::new(0.0, 0.0, -80.0),
        damage: ProjectileDamage {
            amount: 20.0,
            power: 0.0,
            kind: DamageType::Kinetic,
        },
        allegiance: None,
        owner: SavedOwner::Gone,
        rake: None,
    };
    let frozen_round = FrozenRound {
        flight,
        source: RoundSourceType::Turret { render_mesh: None },
    };
    {
        let mut commands = app.world_mut().commands();
        let round = thaw_round(&mut commands, &frozen_round, player);
        commands
            .entity(round)
            .insert(resumed_lifetime(SavedLifetime {
                total: 2.0,
                remaining: 1.5,
            }));
    }
    app.world_mut().flush();

    let (folder2, lock2) = create_world(&worlds_root, "Resume2").unwrap();
    let slug2 = folder2.slug.clone();
    app.insert_resource(WorldSaveSession::created(
        folder2,
        lock2,
        "Resume2".to_string(),
        42,
        FIXTURE_ROLE_ID.into(),
    ));
    // Re-insert to mark it changed: this is not the app's first update, so
    // `request_world_save` would otherwise never see a reason to save.
    app.world_mut()
        .insert_resource(CurrentSector(SectorCoord::ORIGIN));
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
    app.update();
    update_until(&mut app, "the second save", |app| {
        session(app).is_some_and(|session| {
            session.is_idle() && *session.status() == WorldSaveStatus::Saved { generation: 1 }
        })
    });

    let state_text = std::fs::read_to_string(worlds_root.join(&slug2).join("state.1.ron")).unwrap();
    let state: WorldSaveState = ron::from_str(&state_text).unwrap();
    assert_eq!(state.transients.len(), 1, "the save recorded the round");
    let before2 = files_bytes(&worlds_root.join(&slug2));

    // Standing in for the `Cleanup` teardown and the missing scenario loader:
    // the owner never comes back.
    app.world_mut().despawn(player);

    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::Escape);
    app.update();
    {
        let mut keys = app.world_mut().resource_mut::<ButtonInput<KeyCode>>();
        keys.release(KeyCode::Escape);
        keys.clear();
    }
    app.update();
    assert_eq!(pause_state(&app), PauseStates::Paused);
    assert!(
        find_named(&mut app, "Pause Retry Button").is_some(),
        "a live scenario offers Retry"
    );

    press(&mut app, "Pause Retry Button");
    update_until(&mut app, "the retry to resume the world", |app| {
        app.world().get_resource::<ResumedWorld>().is_some()
    });

    app.world_mut().remove_resource::<ResumedWorld>();
    app.world_mut().insert_resource(WorldConfig {
        active_radius: 0,
        ..armed_config
    });
    app.world_mut().spawn(SectorRoot(SectorCoord::ORIGIN));
    app.update();
    update_until(
        &mut app,
        "the resume progress line to render (case two)",
        |app| {
            texts_now(app)
                .iter()
                .any(|text| text == "RESTORING SECTORS 1 / 1")
        },
    );

    assert!(
        app.world()
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume),
        "the Load holds the clocks while the owner is not in the window"
    );
    assert!(app.world().resource::<Time<Virtual>>().is_paused());
    let progress = *app.world().resource::<WorldResumeProgress>();
    assert_eq!(progress.live, 1);
    assert_eq!(progress.desired, 1);

    app.world_mut()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            WORLD_RESUME_SECONDS_MAX - 1.0,
        )));
    app.update();
    assert!(
        app.world()
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume),
        "still under the bound"
    );
    assert!(app.world().resource::<Time<Virtual>>().is_paused());
    assert!(app.world().get_resource::<WorldResumeRefused>().is_none());

    app.world_mut()
        .insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
            2.0,
        )));
    app.update();
    // Still `Playing` this frame: proves `end_resume` released the clocks,
    // not the later `OnExit` safety net.
    assert_eq!(game_state(&app), GameStates::Playing);
    assert!(
        !app.world()
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume),
        "the refusal releases the clocks on the frame it happens"
    );
    assert!(!app.world().resource::<Time<Virtual>>().is_paused());
    let reason = refused_reason(&app);
    assert!(
        reason.contains("the ship 'player' is not in the window"),
        "the refusal names the missing owner: {reason}"
    );

    update_until(
        &mut app,
        "the second MainMenu transition to settle",
        |app| {
            game_state(app) == GameStates::MainMenu
                && app.world().get_resource::<WorldSaveSession>().is_none()
        },
    );
    update_until(&mut app, "the refused Load row to render", |app| {
        row_invalid(app) && refusal_tag(app).is_some()
    });
    assert_eq!(
        refusal_tag(&app).as_deref(),
        Some("UNRESTORED"),
        "the selected world's details tag the refusal's kind"
    );

    assert!(
        !app.world()
            .resource::<ClockFreeze>()
            .is_held_by(FreezeOwner::WorldResume),
        "the refusal releases the clocks"
    );
    assert!(!app.world().resource::<Time<Virtual>>().is_paused());
    assert!(app.world().get_resource::<WorldSaveSession>().is_none());
    assert!(app.world().get_resource::<WorldResumeRefused>().is_none());
    assert_eq!(game_state(&app), GameStates::MainMenu);

    let texts2 = all_texts(&mut app);
    assert!(
        !texts2
            .iter()
            .any(|text| text.starts_with("RESTORING SECTORS")),
        "the progress line is empty once the resume ends"
    );
    assert!(
        app.world().get_resource::<WorldResumeProgress>().is_none(),
        "the progress resource is gone, which is what empties the line"
    );

    // The lock is free: a fresh open succeeds (and is dropped at once).
    {
        let opened = open_world(
            &worlds_root,
            &slug2,
            &packs,
            app.world().resource::<GameStartRoles>(),
            app.world().resource::<GameItems>(),
            &RegisteredScenarios::of(app.world()),
            app.world().resource::<GameShipDesigns>(),
            app.world().resource::<GameRecipes>(),
            app.world().resource::<GameNovaWorld>().item_use_rules(),
            app.world().resource::<GameEncounters>(),
            app.world().resource::<GameResearchTree>(),
        );
        assert!(opened.is_ok(), "world.lock is free: {opened:?}");
    }

    assert_eq!(
        before2,
        files_bytes(&worlds_root.join(&slug2)),
        "nothing was written by the refused Load"
    );
}

fn pause_state(app: &App) -> PauseStates {
    *app.world().resource::<State<PauseStates>>().get()
}
