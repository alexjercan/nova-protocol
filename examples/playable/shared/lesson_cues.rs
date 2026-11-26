//! Lesson cues over `shared/ships_stations_void.rs`, shared by
//! `open_world_lessons_sandbox` and `system_open_world_lessons`.
//!
//! Include it with `#[path = "shared/lesson_cues.rs"] mod lesson_cues;`
//! beside `mod ships_stations_void;` and its own includes.
//!
//! DISCLOSED FIXTURE STATE, on top of the void's:
//!
//! - once the void's staging docks the player at SHOP, an `OpenWorldSession`
//!   stands (seed 1, the `industrial` start role, SHOP as the start), so the
//!   cues count from then on as they do after New Game. Not before: the
//!   staging's own fleet join, station turn and ledger commands are not the
//!   player's, and would cue and complete lessons nobody played. The void is
//!   a `Void` scenario, so the session streams nothing and saves nothing:
//!   `sync_open_world` disarms on a void, and the save needs a world config;
//! - the training record is INERT: it loads nothing and writes nothing, so
//!   every lesson is new on each run and the owner's record stays untouched;
//! - `LessonCuePlugin` runs the detectors, the queue and the card, as
//!   `NovaMenuPlugin` adds them in the game.

#![allow(
    dead_code,
    reason = "each example uses part of the shared staging, and an include compiles it per example"
)]

use bevy::prelude::*;
use nova_protocol::prelude::*;
use nova_training::prelude::{LessonCueQueue, LessonStatus, TrainingProgress};

/// The open-world lessons the void lets a player meet, in the order the
/// walk reaches them.
pub const VOID_LESSONS: [&str; 4] = [
    "world_station_deals",
    "world_fleet",
    "world_station_books",
    "world_dock_station",
];

/// Add the cues: the inert record, the cue plugin and, once the staging
/// docked, the session.
pub fn plugin(app: &mut App) {
    app.add_plugins(TrainingProgressPlugin {
        access: TrainingStoreAccess::Inert,
    });
    app.add_plugins(LessonCuePlugin);
    app.init_resource::<SeenCards>();
    app.add_systems(
        PostUpdate,
        note_the_card.run_if(in_state(GameStates::Playing)),
    );
    app.add_systems(
        Update,
        open_the_session.run_if(in_state(GameStates::Playing)),
    );
}

/// Insert the session once the staging docked the player at SHOP.
fn open_the_session(
    mut commands: Commands,
    staging: Res<super::ships_stations_void::Staging>,
    session: Option<Res<OpenWorldSession>>,
) {
    if !staging.docked || session.is_some() {
        return;
    }
    commands.insert_resource(OpenWorldSession {
        seed: 1,
        role: "industrial".into(),
        start: StartingStation {
            id: GeneratedBodyId::new(SectorCoord::ORIGIN, super::ships_stations_void::SHOP_ID, 0),
            position: super::ships_stations_void::SHOP_AT,
            spawn: super::ships_stations_void::SHOP_AT,
        },
    });
    info!("lesson cues: the open-world session stands; cues count from here");
}

/// Whether the session stands.
pub fn session_open(world: &World) -> bool {
    world.contains_resource::<OpenWorldSession>()
}

/// Every card a frame drew on screen, as `(lesson, done)`. A done card
/// stands only [`CUE_DONE_HOLD_SECS`] of real time, a frame or two on
/// lavapipe, so a walk reads what was drawn rather than racing the card.
#[derive(Resource, Default, Debug)]
pub struct SeenCards(pub Vec<(String, bool)>);

/// Note the card on screen this frame: visible, and drawn done only when
/// its `done` tag node is up.
fn note_the_card(
    cards: Query<(Entity, &LessonCueCard, &Visibility)>,
    children: Query<&Children>,
    names: Query<&Name>,
    mut seen: ResMut<SeenCards>,
) {
    for (root, card, visibility) in &cards {
        if *visibility == Visibility::Hidden {
            continue;
        }
        let tagged = children.iter_descendants(root).any(|node| {
            names
                .get(node)
                .is_ok_and(|name| name.as_str() == LESSON_CUE_DONE_NAME)
        });
        let entry = (card.lesson.clone(), card.done && tagged);
        if seen.0.last() != Some(&entry) {
            info!("lesson cues: the card draws {entry:?}");
            seen.0.push(entry);
        }
    }
}

/// The lesson on the cue card now, and whether it is completed.
pub fn card(world: &World) -> Option<(String, bool)> {
    let showing = world.get_resource::<LessonCueQueue>()?.showing()?;
    Some((showing.lesson.clone(), showing.done_secs.is_some()))
}

/// Whether a frame drew the card of `lesson` on screen before it was done.
pub fn card_shows(world: &World, lesson: &str) -> bool {
    world
        .get_resource::<SeenCards>()
        .is_some_and(|seen| seen.0.iter().any(|(id, done)| id == lesson && !done))
}

/// Whether a frame drew the card of `lesson` with its `done` tag.
pub fn card_done(world: &World, lesson: &str) -> bool {
    world
        .get_resource::<SeenCards>()
        .is_some_and(|seen| seen.0.iter().any(|(id, done)| id == lesson && *done))
}

/// The record's status of `lesson`.
pub fn status(world: &World, lesson: &str) -> LessonStatus {
    world
        .get_resource::<TrainingProgress>()
        .map_or(LessonStatus::New, |progress| progress.status(lesson))
}
