//! The award path end to end: gate, once-only, persistence across a restart,
//! and the platform mirror's startup union and in-play push.

use std::{
    collections::BTreeSet,
    sync::{Arc, Mutex},
};

use bevy::prelude::*;
use nova_events::prelude::{
    EventKind, GameEvent, JobEventInfo, JobHandedInEventInfo, OnJobHandedInEvent,
};
use nova_gameplay::prelude::{GameMode, PlayerKillConfirmed, PlayerSpaceshipMarker};
use nova_hud::prelude::{HudNotice, HudNoticeLineType, HudNoticeType};
use nova_ship::prelude::DockClamped;

use crate::prelude::*;

/// Every [`AchievementUnlocked`] the app wrote, in order.
#[derive(Resource, Default)]
struct Written(Vec<AchievementType>);

fn collect_written(mut unlocked: MessageReader<AchievementUnlocked>, mut written: ResMut<Written>) {
    written.0.extend(unlocked.read().map(|message| message.0));
}

/// The text of every [`HudNotice`] the app wrote, in order.
#[derive(Resource, Default)]
struct Notices(Vec<String>);

fn collect_notices(mut notices: MessageReader<HudNotice>, mut seen: ResMut<Notices>) {
    seen.0
        .extend(notices.read().map(|notice| match &notice.line {
            HudNoticeLineType::Text { text, kind, .. } => {
                assert_eq!(*kind, HudNoticeType::Job, "an unlock posts in the job tone");
                text.clone()
            }
            HudNoticeLineType::Pickup(_) => panic!("an unlock posts a text line"),
        }));
}

/// A unique temp root per test, so nothing reaches the developer's profile.
fn temp_root(name: &str) -> std::path::PathBuf {
    let root = std::env::temp_dir().join(format!("nova_achievements_{name}"));
    let _ = std::fs::remove_dir_all(&root);
    root
}

fn app_at(root: &std::path::Path, access: AchievementStoreAccess, mode: GameMode) -> App {
    let mut app = App::new();
    app.insert_resource(AchievementStoreRoot(Some(root.to_path_buf())));
    app.insert_resource(mode);
    app.add_plugins(AchievementsPlugin { access });
    app.init_resource::<Written>();
    app.init_resource::<Notices>();
    app.add_systems(
        Update,
        (collect_written, collect_notices).after(AchievementsSystems::Publish),
    );
    app
}

fn written(app: &App) -> &[AchievementType] {
    &app.world().resource::<Written>().0
}

/// A player hull and one of its ports.
fn player_port(app: &mut App) -> Entity {
    let hull = app.world_mut().spawn(PlayerSpaceshipMarker).id();
    app.world_mut().spawn(ChildOf(hull)).id()
}

fn dock(app: &mut App, port: Entity) {
    let partner = app.world_mut().spawn_empty().id();
    app.world_mut().trigger(DockClamped {
        entity: port,
        partner,
    });
    app.update();
}

/// The Done-when of the task, without Steam: a dock unlocks `first_dock`
/// once, a second dock writes nothing, and the next boot loads it.
#[test]
fn an_unlock_is_written_once_and_survives_a_restart() {
    let root = temp_root("restart");
    let mut first = app_at(&root, AchievementStoreAccess::ReadWrite, GameMode::NewGame);
    first.update();
    let port = player_port(&mut first);
    dock(&mut first, port);
    dock(&mut first, port);
    assert_eq!(written(&first), [AchievementType::FirstDock]);
    assert_eq!(
        first.world().resource::<Notices>().0,
        ["ACHIEVEMENT UNLOCKED: CLEARED FOR DEPARTURE"],
        "one notice for one unlock"
    );

    let mut second = app_at(&root, AchievementStoreAccess::Read, GameMode::NewGame);
    second.update();
    assert!(second
        .world()
        .resource::<AchievementProgress>()
        .is_unlocked(AchievementType::FirstDock));
    let port = player_port(&mut second);
    dock(&mut second, port);
    assert!(written(&second).is_empty(), "a loaded unlock is not new");
    let _ = std::fs::remove_dir_all(&root);
}

/// The Sandbox editor and a scripted run award nothing.
#[test]
fn the_sandbox_and_a_scripted_run_award_nothing() {
    for (name, access, mode) in [
        (
            "sandbox",
            AchievementStoreAccess::ReadWrite,
            GameMode::Sandbox,
        ),
        ("inert", AchievementStoreAccess::Inert, GameMode::NewGame),
    ] {
        let root = temp_root(name);
        let mut app = app_at(&root, access, mode);
        app.update();
        let port = player_port(&mut app);
        dock(&mut app, port);
        assert!(written(&app).is_empty(), "{name} awarded");
        assert_eq!(
            load_achievements(&AchievementStoreRoot(Some(root.clone()))),
            None
        );
        let _ = std::fs::remove_dir_all(&root);
    }
}

/// A boot that earned nothing writes no file.
#[test]
fn a_boot_that_earned_nothing_writes_no_file() {
    let root = temp_root("quiet");
    let mut app = app_at(&root, AchievementStoreAccess::ReadWrite, GameMode::NewGame);
    app.update();
    app.update();
    assert_eq!(
        load_achievements(&AchievementStoreRoot(Some(root.clone()))),
        None
    );
    let _ = std::fs::remove_dir_all(&root);
}

fn hand_in(app: &mut App, kind: &str) {
    let info = JobHandedInEventInfo::new(
        JobEventInfo {
            kind: kind.to_string(),
            ..JobEventInfo::default()
        },
        "player".to_string(),
    );
    app.world_mut()
        .trigger(GameEvent::new(OnJobHandedInEvent::name(), info.into()));
    app.update();
}

/// Tiers unlock as the career count reaches each, and the count persists.
#[test]
fn contract_tiers_unlock_as_the_career_count_reaches_them() {
    let root = temp_root("contracts");
    let mut app = app_at(&root, AchievementStoreAccess::ReadWrite, GameMode::NewGame);
    app.update();
    for _ in 0..5 {
        hand_in(&mut app, "Delivery");
    }
    hand_in(&mut app, "Distress");
    assert_eq!(
        written(&app),
        [
            AchievementType::FirstContract,
            AchievementType::Contractor5,
            AchievementType::GoodSamaritan
        ]
    );
    let saved = load_achievements(&AchievementStoreRoot(Some(root.clone()))).expect("saved");
    assert_eq!(saved.career.contracts_handed_in, 6);
    let _ = std::fs::remove_dir_all(&root);
}

/// A railgun kill is a kill and a railgun kill; another kill is only a kill.
#[test]
fn a_railgun_kill_unlocks_the_railgun_achievement() {
    let root = temp_root("railgun");
    let mut app = app_at(&root, AchievementStoreAccess::Read, GameMode::NewGame);
    app.update();
    for railgun in [false, true] {
        let ship = app.world_mut().spawn_empty().id();
        app.world_mut().trigger(PlayerKillConfirmed {
            ship,
            at: Vec3::ZERO,
            railgun,
        });
        app.update();
    }
    assert_eq!(
        written(&app),
        [AchievementType::FirstBlood, AchievementType::Railgunner]
    );
    assert_eq!(
        app.world()
            .resource::<AchievementProgress>()
            .career
            .ships_defeated,
        2
    );
}

/// A platform that records every call it gets.
#[derive(Default)]
struct FakePlatform {
    achieved: Mutex<BTreeSet<String>>,
    calls: Mutex<Vec<String>>,
    commits: Mutex<usize>,
}

struct FakeRemote(Arc<FakePlatform>);

impl RemoteAchievements for FakeRemote {
    fn is_achieved(&self, id: &str) -> Option<bool> {
        Some(self.0.achieved.lock().unwrap().contains(id))
    }

    fn achieve(&self, id: &str) -> bool {
        self.0.calls.lock().unwrap().push(id.to_string());
        self.0.achieved.lock().unwrap().insert(id.to_string());
        true
    }

    fn commit(&self) {
        *self.0.commits.lock().unwrap() += 1;
    }
}

/// The Done-when of the task, with a platform: startup unions both ways with
/// no notice for a pulled unlock, and an in-play unlock reaches the platform
/// once however often its trigger repeats.
#[test]
fn the_platform_mirror_unions_at_startup_and_takes_each_unlock_once() {
    let root = temp_root("remote");
    save_achievements(
        &AchievementStoreRoot(Some(root.clone())),
        &PersistedAchievements {
            unlocked: vec!["mayday".to_string()],
            career: CareerCounters::default(),
        },
    );
    let platform = Arc::new(FakePlatform::default());
    platform
        .achieved
        .lock()
        .unwrap()
        .insert("wingman".to_string());

    let mut app = app_at(&root, AchievementStoreAccess::ReadWrite, GameMode::NewGame);
    app.insert_resource(AchievementRemote(Box::new(FakeRemote(platform.clone()))));
    app.update();
    let progress = app.world().resource::<AchievementProgress>();
    assert!(progress.is_unlocked(AchievementType::Wingman), "pulled");
    assert!(progress.is_unlocked(AchievementType::Mayday));
    assert_eq!(*platform.calls.lock().unwrap(), ["mayday"], "pushed");
    assert!(written(&app).is_empty(), "a sync awards nothing new");
    assert!(
        app.world().resource::<Notices>().0.is_empty(),
        "a sync posts no notice"
    );

    let port = player_port(&mut app);
    dock(&mut app, port);
    dock(&mut app, port);
    assert_eq!(*platform.calls.lock().unwrap(), ["mayday", "first_dock"]);
    assert_eq!(*platform.commits.lock().unwrap(), 2);
    let _ = std::fs::remove_dir_all(&root);
}
