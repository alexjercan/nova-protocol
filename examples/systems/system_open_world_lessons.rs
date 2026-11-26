//! system_open_world_lessons: four open-world lessons cued in a void, each
//! shown on the lesson cue card and completed by the verb it teaches.
//!
//! The void is `shared/ships_stations_void.rs`'s: SHOP, a living station the
//! player docks at and does not own, with one worker on offer; HOME, a
//! station the player owns 4 km off; and the Escort, a ship in the
//! player's fleet. `shared/lesson_cues.rs` adds an INERT training record and
//! `LessonCuePlugin`, and an `OpenWorldSession` once the staging docked, so
//! only the walk's own presses count (the void streams nothing). Both module
//! docs list the DISCLOSED FIXTURE STATE. The subjects are the detectors,
//! the queue and the card (`nova_menu::lesson_cue`), driven by the panes'
//! own controls and the dock.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: opening Ships shows the deals lesson and a worker buy completes it` | the Ships tab shows `world_station_deals`; Buy on SHOP's worker under For hire completes it and the card draws `done` |
//! | 2 | `outcome: a bought worker shows the fleet lesson and a fleet order completes it` | the bought worker joining the fleet shows `world_fleet`; Hold on the Escort's Ships row completes it |
//! | 3 | `outcome: a bought station shows the books lesson and a transfer completes it` | Buy station on SHOP's Stations row shows `world_station_books`; a typed amount moved In on SHOP's Credits completes it |
//! | 4 | `outcome: a station lock shows the dock lesson and a DOCK completes it` | undocked, a travel lock on HOME shows `world_dock_station`; the dock at HOME completes it |
//!
//! Each card is checked drawn on screen before its verb and drawn `done`
//! after it, and each lesson reads Completed in the record. With
//! `NOVA_CAPTURE=1` it shoots `lesson-cue-ships.png`,
//! `lesson-cue-fleet.png` and `lesson-cue-dock.png`.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_open_world_lessons --features debug
//! # look for: `open world lessons: PASS a station lock shows the dock lesson`,
//! #           `autopilot: cycle complete, no panic`
//! ```

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "../playable/shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "../playable/shared/lesson_cues.rs"]
mod lesson_cues;
#[path = "../playable/shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "../playable/shared/ships_stations_void.rs"]
mod ships_stations_void;
#[path = "../playable/shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "system_open_world_lessons")]
#[command(version = "1.0.0")]
#[command(
    about = "Open-world lesson cues in a void: the fleet, station books, station deals and \
             station dock lessons shown and completed. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins((ships_stations_void::plugin, lesson_cues::plugin))
        .build();

    #[cfg(feature = "debug")]
    {
        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
                bevy::ecs::error::panic,
            ));
        }
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(walk::script());
    }

    app.run()
}

#[cfg(feature = "debug")]
mod walk {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            deals::prelude::{STATION_BUY_ASK, STATION_BUY_BUTTON},
            pane::InterfacePaneType,
            ships::prelude::{
                SHIPS_BUY, SHIPS_DETAIL, SHIPS_HOLD, SHIPS_JOB_PREFIX, SHIPS_ROW_PREFIX,
            },
            stations::prelude::{STATIONS_CREDITS, STATIONS_DETAIL, STATIONS_IN},
        },
    };
    use nova_training::prelude::LessonStatus;
    use nova_ui::prelude::TextFieldValue;

    use super::{
        lesson_cues::{card, card_done, card_shows, session_open, status},
        ships_stations_void::{staged, Staging, HOME_ID, SHOP_ID},
        *,
    };

    /// Real seconds the void gets to load, land and dock on lavapipe.
    const LOAD_SECS: f32 = 180.0;
    /// Real seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames the panes get to settle before a click or a shot.
    const SETTLE_FRAMES: u32 = 10;
    /// The amount the walk types and moves In on SHOP's Credits.
    const MOVED_CR: u32 = 1_000;

    const FLEET_SHOT: &str = "lesson-cue-fleet.png";
    const SHIPS_SHOT: &str = "lesson-cue-ships.png";
    const DOCK_SHOT: &str = "lesson-cue-dock.png";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The Ships pane's Job filter option labelled `label`.
    fn job(label: &str) -> String {
        format!("{SHIPS_JOB_PREFIX}{label}")
    }

    /// The Ships row of the ship named `name`.
    fn ship_row(name: &str) -> String {
        format!("{SHIPS_ROW_PREFIX}{name}")
    }

    /// Whether the UI node named `name` is up and disabled.
    fn disabled(world: &World, name: &str) -> Option<bool> {
        let mut nodes = world.try_query::<(&Name, Has<bevy::ui::InteractionDisabled>)>()?;
        nodes
            .iter(world)
            .find(|(found, _)| found.as_str() == name)
            .map(|(_, disabled)| disabled)
    }

    /// Type `amount` into the Credits field, as a player types it.
    fn type_amount(amount: u32) -> impl Fn(&mut World) + Send + Sync + 'static {
        move |world: &mut World| {
            let field = format!("{STATIONS_CREDITS}Field");
            let mut named = world.query::<(Entity, &Name)>();
            let entity = named
                .iter(world)
                .find(|(_, name)| name.as_str() == field)
                .map(|(entity, _)| entity)
                .expect("open world lessons: the Credits field is up");
            let mut value = world
                .get_mut::<TextFieldValue>(entity)
                .expect("open world lessons: the Credits field holds a value");
            value.0 = amount.to_string();
        }
    }

    /// Whether the named node lies inside the box of the node `panel`.
    fn in_panel(world: &World, panel: &str, name: &str) -> bool {
        match (ui_node_rect(world, name), ui_node_rect(world, panel)) {
            (Some(node), Some(panel)) => node.min.y >= panel.min.y && node.max.y <= panel.max.y,
            _ => false,
        }
    }

    /// Whether the player is docked at anything.
    fn player_docked(world: &World) -> bool {
        let mut players =
            match world.try_query_filtered::<Has<DockedShip>, With<PlayerSpaceshipMarker>>() {
                Some(query) => query,
                None => return false,
            };
        players.iter(world).next().unwrap_or(false)
    }

    fn shoot_step(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        shot: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("open world lessons: settle before {label}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("open world lessons: shoot {label}"))
            .on_enter(move |world: &mut World| shoot(world, shot))
            .until(shot_written(shot))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }

    /// Wait for the card to show `lesson`, not yet done.
    fn await_card(
        script: AutopilotPlugin<GameStates>,
        lesson: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("open world lessons: the card shows {lesson}"))
            .until(when(move |world| card_shows(world, lesson)))
            .diagnose(|world| format!("card {:?}", card(world)))
            .deadline(BEAT_SECS)
            .add()
            .step(format!(
                "open world lessons: check {lesson} is read, not done"
            ))
            .on_enter(move |world: &mut World| {
                assert_eq!(
                    status(world, lesson),
                    LessonStatus::Viewed,
                    "open world lessons: a shown card marks {lesson} read"
                );
                info!("open world lessons: the card shows {lesson}");
            })
            .add()
    }

    /// Wait for the card to draw `lesson` done, then check the record and
    /// write the claim's `outcome:` marker.
    fn await_done(
        script: AutopilotPlugin<GameStates>,
        lesson: &'static str,
        marker: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("open world lessons: the card draws {lesson} done"))
            .until(when(move |world| card_done(world, lesson)))
            .diagnose(move |world| {
                format!(
                    "card {:?}, {lesson} {:?}",
                    card(world),
                    status(world, lesson)
                )
            })
            .deadline(BEAT_SECS)
            .add()
            .step(format!("open world lessons: check {lesson} completed"))
            .on_enter(move |world: &mut World| {
                assert_eq!(
                    status(world, lesson),
                    LessonStatus::Completed,
                    "open world lessons: {lesson} is completed in the record"
                );
                nova_probe::probe_marker(world, marker, serde_json::json!({ "lesson": lesson }));
                let claim = marker.split_once(": ").map_or(marker, |(_, claim)| claim);
                info!("open world lessons: PASS {claim}");
            })
            .add()
    }

    /// Scroll the panel `panel` until `name` is in it.
    fn scroll_into_view(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        panel: &'static str,
        name: String,
        lines: f32,
    ) -> AutopilotPlugin<GameStates> {
        let check = name.clone();
        script
            .step(format!("open world lessons: scroll {label} into view"))
            .each(move |world, _, frame| {
                keep_hovering_named(panel)(world);
                if frame % 2 == 1 && !in_panel(world, panel, &name) {
                    scroll_lines(lines)(world);
                }
            })
            .until(when(move |world| in_panel(world, panel, &check)))
            .deadline(BEAT_SECS)
            .add()
    }

    /// The walk.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("open world lessons: load the void, land the fixture and dock")
            .enter(GameStates::Loading)
            .until(when(session_open))
            .diagnose(|world| format!("{:?}", world.get_resource::<Staging>()))
            .deadline(LOAD_SECS)
            .add()
            .step("open world lessons: settle the session")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("open world lessons: no card before a verb")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    card(world),
                    None,
                    "open world lessons: the staging cued nothing"
                );
            })
            .add()
            // Claim 1: the Ships tab shows the deals lesson.
            .step("open world lessons: open the Ships tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Ships);
            })
            .until(ui_node_present(job("For hire")))
            .deadline(BEAT_SECS)
            .add();
        let script = await_card(script, "world_station_deals")
            .click_named(
                "open world lessons: show SHOP's offers",
                &job("For hire"),
                ui_node_present(ship_row("Shop Hauler")),
                BEAT_SECS,
            )
            .click_named(
                "open world lessons: pick SHOP's worker",
                &ship_row("Shop Hauler"),
                ui_node_present(SHIPS_BUY),
                BEAT_SECS,
            );
        let script = scroll_into_view(
            script,
            "SHOP's worker's Buy",
            SHIPS_DETAIL,
            SHIPS_BUY.into(),
            -1.0,
        );
        let script = shoot_step(script, "the deals card over Ships", SHIPS_SHOT).click_named(
            "open world lessons: buy SHOP's worker",
            SHIPS_BUY,
            when(|world| status(world, "world_station_deals") == LessonStatus::Completed),
            BEAT_SECS,
        );
        let script = await_done(
            script,
            "world_station_deals",
            "outcome: opening Ships shows the deals lesson and a worker buy completes it",
        );
        // Claim 2: the bought worker joined the fleet, which queued the
        // fleet lesson behind the deals card.
        let script = await_card(script, "world_fleet")
            .click_named(
                "open world lessons: show the fleet",
                &job("Fleet"),
                ui_node_present(ship_row("Escort")),
                BEAT_SECS,
            )
            .click_named(
                "open world lessons: pick the Escort",
                &ship_row("Escort"),
                ui_node_present(SHIPS_HOLD),
                BEAT_SECS,
            );
        let script = scroll_into_view(
            script,
            "the Escort's Hold",
            SHIPS_DETAIL,
            SHIPS_HOLD.into(),
            -1.0,
        );
        let script = shoot_step(script, "the fleet card over Ships", FLEET_SHOT).click_named(
            "open world lessons: hold the Escort",
            SHIPS_HOLD,
            when(|world| status(world, "world_fleet") == LessonStatus::Completed),
            BEAT_SECS,
        );
        let script = await_done(
            script,
            "world_fleet",
            "outcome: a bought worker shows the fleet lesson and a fleet order completes it",
        );
        // Claim 3: Buy station turns SHOP the player's, which shows the
        // books lesson; In on its Credits completes it.
        let script = script
            .step("open world lessons: open the Stations tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Stations);
            })
            .until(ui_node_present(STATION_BUY_BUTTON))
            .deadline(BEAT_SECS)
            .add();
        let script = scroll_into_view(
            script,
            "Buy station",
            STATIONS_DETAIL,
            STATION_BUY_BUTTON.into(),
            -1.0,
        )
        .click_named(
            "open world lessons: ask to buy SHOP",
            STATION_BUY_BUTTON,
            ui_node_present(STATION_BUY_ASK),
            BEAT_SECS,
        )
        .click_named(
            "open world lessons: confirm the buy",
            STATION_BUY_BUTTON,
            when(|world| {
                staged(world, SHOP_ID)
                    .is_some_and(|shop| world.get::<OwnedStationMarker>(shop).is_some())
            }),
            BEAT_SECS,
        );
        let script = await_card(script, "world_station_books")
            .step("open world lessons: SHOP's Credits block is up")
            .until(ui_node_present(STATIONS_IN))
            .deadline(BEAT_SECS)
            .add();
        let script = scroll_into_view(
            script,
            "SHOP's Credits",
            STATIONS_DETAIL,
            STATIONS_IN.into(),
            1.0,
        )
        .step("open world lessons: type the amount")
        .on_enter(type_amount(MOVED_CR))
        .until(when(|world| disabled(world, STATIONS_IN) == Some(false)))
        .deadline(BEAT_SECS)
        .add()
        .click_named(
            "open world lessons: move credits in",
            STATIONS_IN,
            when(|world| status(world, "world_station_books") == LessonStatus::Completed),
            BEAT_SECS,
        );
        let script = await_done(
            script,
            "world_station_books",
            "outcome: a bought station shows the books lesson and a transfer completes it",
        );
        // Claim 4: undocked, a lock on HOME shows the dock lesson; the dock
        // completes it.
        let script = script
            .step("open world lessons: close the interface and undock")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
                let player =
                    station_void::player_root(world).expect("open world lessons: the player is up");
                world.trigger(DockingReleaseRequest { entity: player });
            })
            .until(when(|world| !player_docked(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("open world lessons: travel-lock HOME")
            .on_enter(|world: &mut World| {
                let player =
                    station_void::player_root(world).expect("open world lessons: the player is up");
                let home = staged(world, HOME_ID).expect("open world lessons: HOME is up");
                world.entity_mut(player).insert(TravelLock(Some(home)));
            })
            .add();
        let script = await_card(script, "world_dock_station");
        let script = shoot_step(script, "the dock card in flight", DOCK_SHOT)
            .step("open world lessons: dock at HOME")
            .each(|world, _, _| {
                station_void::berth_and_dock_at(world, HOME_ID);
            })
            .until(when(|world| {
                status(world, "world_dock_station") == LessonStatus::Completed
            }))
            .diagnose(|world| format!("card {:?}", card(world)))
            .deadline(BEAT_SECS)
            .add();
        await_done(
            script,
            "world_dock_station",
            "outcome: a station lock shows the dock lesson and a DOCK completes it",
        )
    }
}
