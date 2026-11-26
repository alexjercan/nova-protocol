//! ECS tests for the lesson cues: a real event reaches the queue through the
//! detectors, the card draws it, and the done signal completes it.

use std::time::Duration;

use bevy::{state::app::StatesPlugin, time::TimeUpdateStrategy};
use nova_events::prelude::{GeneratedBodyId, Meters3, SectorCoord};
use nova_gameplay::prelude::*;
use nova_scenario::prelude::{OpenWorldSession, StartingStation};
use nova_training::prelude::*;
use nova_world_base::prelude::StationLedgerCommand;

use super::*;

/// A stance lesson, a station books lesson and a deals lesson.
fn catalog() -> TrainingCatalog {
    let cued = |id: &str, order: i32, shown_on, done_on| Lesson {
        id: id.to_string(),
        category: LessonCategory::OpenWorld,
        order,
        title: format!("Title of {id}"),
        media: LessonMedia::Image {
            image: AssetRef::from("self://training/x.webp"),
            alt: "a still".to_string(),
        },
        body: "Body.".to_string(),
        actions: vec![],
        wiki_path: "wiki/".to_string(),
        practice: None,
        proven_by: vec![],
        cue: Some(LessonCue { shown_on, done_on }),
        field_notes: vec![],
    };
    TrainingCatalog::new([
        cued(
            "stance",
            10,
            LessonSignalType::StanceDropped,
            LessonSignalType::StanceRaised,
        ),
        cued(
            "books",
            20,
            LessonSignalType::StationOwned,
            LessonSignalType::StationBooksChanged,
        ),
        cued(
            "deals",
            30,
            LessonSignalType::ManagementOpened,
            LessonSignalType::StationDeal,
        ),
    ])
}

/// A session no generator picked.
fn session() -> OpenWorldSession {
    OpenWorldSession {
        seed: 7,
        role: "miner".into(),
        start: StartingStation {
            id: GeneratedBodyId::new(SectorCoord::ORIGIN, "station", 0),
            position: Meters3::new(0.0, 0.0, 0.0),
            spawn: Meters3::new(1_000.0, 0.0, 0.0),
        },
    }
}

/// The plugin on a headless app in `Playing`, each update one second of real
/// time, with or without an open-world session.
fn app(open_world: bool) -> App {
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs(1)));
    app.init_state::<GameStates>();
    app.init_state::<PauseStates>();
    app.insert_resource(catalog());
    app.init_resource::<TrainingProgress>();
    if open_world {
        app.insert_resource(session());
    }
    app.add_plugins(LessonCuePlugin);
    app.world_mut()
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
    app.update();
    app
}

fn civilization() -> CivilizationId {
    CivilizationId {
        world_seed: 7,
        node: [0, 0, 0],
    }
}

fn stance_step(app: &mut App, from: StanceType, to: StanceType) {
    app.world_mut().trigger(StanceChanged(StanceStep {
        civilization: civilization(),
        from,
        to,
    }));
    app.update();
    app.update();
}

fn status(app: &App, lesson: &str) -> LessonStatus {
    app.world().resource::<TrainingProgress>().status(lesson)
}

/// The card on screen: its lesson, whether it draws `done`, and whether it
/// is visible.
fn card(app: &mut App) -> Option<(LessonId, bool, bool)> {
    let mut cards = app
        .world_mut()
        .query::<(&LessonCueCard, &Visibility, &Name)>();
    let found: Vec<_> = cards
        .iter(app.world())
        .map(|(card, visibility, name)| {
            assert_eq!(name.as_str(), LESSON_CUE_CARD_NAME);
            (
                card.lesson.clone(),
                card.done,
                *visibility != Visibility::Hidden,
            )
        })
        .collect();
    assert!(found.len() <= 1, "one card at a time: {found:?}");
    found.into_iter().next()
}

#[test]
fn a_stance_drop_shows_the_card_and_a_stance_rise_completes_it() {
    let mut app = app(true);
    stance_step(&mut app, StanceType::Neutral, StanceType::Enemy);
    assert_eq!(card(&mut app), Some(("stance".to_string(), false, true)));
    assert_eq!(status(&app, "stance"), LessonStatus::Viewed);

    stance_step(&mut app, StanceType::Enemy, StanceType::Neutral);
    assert_eq!(status(&app, "stance"), LessonStatus::Completed);
    assert_eq!(card(&mut app), Some(("stance".to_string(), true, true)));

    for _ in 0..=CUE_DONE_HOLD_SECS as usize {
        app.update();
    }
    assert_eq!(card(&mut app), None, "the done card steps aside");
}

/// The pause menu hides the card, and a hidden card does not age.
#[test]
fn the_pause_menu_hides_the_card_and_stops_its_clock() {
    let mut app = app(true);
    stance_step(&mut app, StanceType::Neutral, StanceType::Enemy);
    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Paused);
    for _ in 0..=CUE_SHOW_SECS as usize {
        app.update();
    }
    assert_eq!(card(&mut app), Some(("stance".to_string(), false, false)));
    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Interface);
    app.update();
    assert_eq!(card(&mut app), Some(("stance".to_string(), false, true)));
}

#[test]
fn signals_off_the_open_world_cue_nothing() {
    let mut app = app(false);
    stance_step(&mut app, StanceType::Neutral, StanceType::Enemy);
    stance_step(&mut app, StanceType::Enemy, StanceType::Neutral);
    assert_eq!(card(&mut app), None);
    assert_eq!(status(&app, "stance"), LessonStatus::New);
}

/// A station turned the player's cues the books lesson; the Management
/// pane's read of the books (`Settle`) completes nothing, a keep target does.
#[test]
fn a_change_to_an_owned_stations_books_completes_the_books_lesson() {
    let mut app = app(true);
    app.world_mut().spawn(OwnedStationMarker);
    app.update();
    app.update();
    assert_eq!(card(&mut app), Some(("books".to_string(), false, true)));

    let station = GeneratedBodyId::new(SectorCoord::ORIGIN, "home", 0);
    app.world_mut().write_message(StationLedgerCommand::Settle {
        station: station.clone(),
    });
    app.update();
    app.update();
    assert_eq!(status(&app, "books"), LessonStatus::Viewed);

    app.world_mut().write_message(StationLedgerCommand::Keep {
        station,
        item: ItemDesignId::from("IronOre"),
        count: 10,
    });
    app.update();
    app.update();
    assert_eq!(status(&app, "books"), LessonStatus::Completed);
}

/// A deal paid in the open interface completes the deals lesson at once.
/// The interface holds the fixed tick that turns the report into a game
/// event, so the lesson must not wait for the pane to close.
#[test]
fn a_deal_paid_with_the_interface_open_completes_the_deals_lesson() {
    let mut app = app(true);
    app.world_mut()
        .resource_mut::<NextState<PauseStates>>()
        .set(PauseStates::Interface);
    app.world_mut()
        .write_message(LessonSignal(LessonSignalType::ManagementOpened));
    let player = app
        .world_mut()
        .spawn((PlayerSpaceshipMarker, ShipInventoryReports::default()))
        .id();
    app.update();
    app.update();
    assert_eq!(status(&app, "deals"), LessonStatus::Viewed);

    app.world_mut()
        .get_mut::<ShipInventoryReports>(player)
        .expect("the player ship carries reports")
        .0
        .push(ShipInventoryReport::StationBought {
            station: "home".to_string(),
            price_cr: 1_000,
        });
    app.update();
    app.update();
    assert_eq!(status(&app, "deals"), LessonStatus::Completed);
}
