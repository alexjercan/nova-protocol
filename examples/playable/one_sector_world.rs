//! one_sector_world: the example mod's one-sector generated world, to fly by hand.
//!
//! Boots the shipped app (via [`editor_app`]), enables the example mod, and
//! starts its `example/bounds` chapter the way the Scenarios list does. The
//! chapter authors `extent: Sectors([(x: 0, y: 0, z: 0)])` on seed 1701: the
//! generator fills cell (0, 0, 0) as the open world would and leaves every
//! other cell empty. The window still streams its 5x5x5 roots round the
//! player; only the one cell holds bodies.
//!
//! DISCLOSED FIXTURE STATE: the chapter's `interface` leaves the Sectors view
//! out, as one cell is no chart to a player. This example shows every feature,
//! so that the view can be seen with one cell.
//!
//! Try: TAB, Map: the Local view plots what the cell holds. `C` for
//! Sectors: one cell, framed at the centre, and no layer stepper. A click
//! past its face picks nothing. Fly out past the `bounds` sphere for the
//! chapter's own OnExit outcome.
//!
//! With `NOVA_AUTOPILOT=1` a smoke walk waits for the window, checks that no
//! root outside the extent holds a body, reports what the cell holds, waits
//! for a living station's board when the cell holds one and checks that every
//! job of it stays in the cell, then opens the Map and the Sectors view and
//! checks the view draws the one cell with no layer stepper.
//! `NOVA_CAPTURE=1` shoots `one-sector-map-phosphor.png`,
//! `one-sector-map-hardware.png`, `one-sector-sectors-phosphor.png` and
//! `one-sector-sectors-hardware.png`. Unset, no walk and no deadline run.

use std::collections::BTreeMap;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::{nova_debug::diagnostics, prelude::*};
use nova_world::prelude::{SectorClusterTypes, SectorRoot, WorldConfig};

#[derive(Parser)]
#[command(name = "one_sector_world")]
#[command(version = "1.0.0")]
#[command(
    about = "The example mod's one-sector generated world: one cell holds bodies, every other \
             cell streams empty, and the Sectors view draws the one cell",
    long_about = None
)]
struct Cli;

/// The mod and the chapter under test, as the example mod ships them.
const EXAMPLE_MOD: &str = "example";
const SCENARIO: &str = "example/bounds";
/// The seed `example/bounds` authors.
const SEED: u32 = 1701;

/// What the sandbox is for, for the diagnostics intro.
const INTRO: &str = "One sector. TAB, Map, C: the Sectors view draws the one cell.";

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();

    // This run's own settings: the example mod starts disabled on a fresh
    // profile, and no player's enabled set or saved world may be in the way.
    std::env::set_var(
        nova_assets::storage::CONFIG_ROOT_ENV,
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!(
            "target/example-profiles/{}-{}-{}",
            env!("CARGO_CRATE_NAME"),
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("the clock is after 1970")
                .as_nanos(),
        )),
    );

    let mut app = editor_app(true, None);
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.add_systems(
        Update,
        start_the_chapter.run_if(in_state(GameStates::MainMenu)),
    );
    app.add_systems(PreUpdate, show_every_feature);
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

/// Swap in every interface feature each time the loader's own list lands.
fn show_every_feature(features: Option<ResMut<InterfaceFeatures>>) {
    if let Some(mut features) = features.filter(|features| features.is_changed()) {
        features.set_if_neq(InterfaceFeatures::every());
    }
}

/// Enable the example mod on the first menu frame, then start
/// [`SCENARIO`] as the Scenarios list does once the merge registers it. A
/// later Back to Main Menu stays on the menu.
fn start_the_chapter(world: &mut World, mut started: Local<bool>) {
    if *started {
        return;
    }
    if !world.resource::<EnabledMods>().0.contains(EXAMPLE_MOD) {
        world
            .resource_mut::<EnabledMods>()
            .0
            .insert(EXAMPLE_MOD.to_string());
        return;
    }
    let Some(scenario) = world.resource::<GameScenarios>().get(SCENARIO) else {
        return;
    };
    assert!(
        scenario.picker_lists(),
        "a fixed-seed chapter is a picker row"
    );
    *started = true;
    world.resource_mut::<NewGameScenario>().0 = Some(SCENARIO.to_string());
    *world.resource_mut::<GameMode>() = GameMode::NewGame;
    world
        .resource_mut::<NextState<GameStates>>()
        .set(GameStates::Playing);
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{map::prelude::map_sectors_cells, pane::InterfacePaneType},
    };
    use nova_ui::{
        prelude::Selected,
        theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    };

    use super::*;

    /// Seconds a load, a stream or a board gets on a software-rendered GPU.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a view gets to settle before its check and its shot.
    const VIEW_FRAMES: u32 = 20;
    /// Frames a theme switch gets to repaint.
    const THEME_FRAMES: u32 = 30;
    /// How many cells the open world keeps live: radius 2 is a 5x5x5 window.
    const LIVE_SECTORS: usize = 125;

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// Every generated body standing, by the cell that generated it.
    fn bodies_by_cell(world: &World) -> BTreeMap<SectorCoord, Vec<String>> {
        let mut cells: BTreeMap<SectorCoord, Vec<String>> = BTreeMap::new();
        if let Some(mut bodies) = world.try_query::<&GeneratedBodyId>() {
            for id in bodies.iter(world) {
                cells.entry(id.origin).or_default().push(id.stem.clone());
            }
        }
        cells
    }

    /// The living stations the one cell generated: each posts jobs.
    fn jobs_stations(world: &World) -> Vec<Entity> {
        world
            .try_query_filtered::<(Entity, &GeneratedBodyId, Has<DerelictShipMarker>), With<StationMarker>>()
            .map_or_else(Vec::new, |mut stations| {
                stations
                    .iter(world)
                    .filter(|(_, id, derelict)| id.origin == SectorCoord::ORIGIN && !derelict)
                    .map(|(entity, _, _)| entity)
                    .collect()
            })
    }

    /// Every living station of the cell has posted its board.
    fn the_boards_posted(world: &World) -> bool {
        jobs_stations(world)
            .into_iter()
            .all(|station| world.get::<JobBoard>(station).is_some())
    }

    /// The view switch lights `name`: `MapViewLocal` or `MapViewSectors`.
    fn the_view_is(name: &'static str) -> Arc<Predicate> {
        when(move |world| {
            world
                .try_query::<(&Name, Has<Selected>)>()
                .is_some_and(|mut options| {
                    options
                        .iter(world)
                        .any(|(each, lit)| each.as_str() == name && lit)
                })
        })
    }

    /// The layer stepper's display: the parent of the `MapLayer` number.
    fn stepper_display(world: &mut World) -> Option<Display> {
        let mut texts = world.query::<(&Name, &ChildOf)>();
        let parent = texts
            .iter(world)
            .find(|(name, _)| name.as_str() == "MapLayer")
            .map(|(_, parent)| parent.parent())?;
        world.get::<Node>(parent).map(|node| node.display)
    }

    fn theme(id: &'static str) -> impl Fn(&mut World) {
        move |world: &mut World| {
            world.resource_mut::<SelectedUiTheme>().0 = id.to_string();
        }
    }

    /// Shoot `<stem>-phosphor.png`, switch to Hardware, shoot
    /// `<stem>-hardware.png`, switch back.
    fn shoot_both(
        script: AutopilotPlugin<GameStates>,
        phosphor: &'static str,
        hardware: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("one_sector: shoot {phosphor}"))
            .on_enter(move |world: &mut World| shoot(world, phosphor))
            .until(shot_written(phosphor))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("one_sector: switch to the Hardware theme")
            .on_enter(theme(HARDWARE_THEME_ID))
            .until(frames(THEME_FRAMES))
            .add()
            .step(format!("one_sector: shoot {hardware}"))
            .on_enter(move |world: &mut World| shoot(world, hardware))
            .until(shot_written(hardware))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("one_sector: switch back to the Phosphor theme")
            .on_enter(theme(PHOSPHOR_THEME_ID))
            .until(frames(THEME_FRAMES))
            .add()
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new();
        if std::env::var_os("NOVA_AUTOPILOT").is_none() {
            return script;
        }
        let script = script
            .step("one_sector: start the chapter")
            .until(state_is(GameStates::Playing))
            .deadline(LOAD_SECS)
            .add()
            .step("one_sector: the window streams round the player")
            .until(when(|world| {
                world.contains_resource::<WorldConfig<NovaLayeredWorld>>()
                    && world
                        .try_query_filtered::<(), With<SectorRoot>>()
                        .is_some_and(|mut roots| roots.iter(world).count() == LIVE_SECTORS)
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("one_sector: let the cell settle")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("one_sector: only the extent holds bodies")
            .on_enter(assert_the_extent)
            .add()
            .step("one_sector: the cell's boards post")
            .until(when(the_boards_posted))
            .deadline(LOAD_SECS)
            .add()
            .step("one_sector: every job stays in the cell")
            .on_enter(assert_the_boards)
            .add()
            .step("one_sector: open the Map tab")
            .on_enter(|world: &mut World| {
                *world.resource_mut::<InterfacePaneType>() = InterfacePaneType::Map;
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Interface);
            })
            .until(and(the_view_is("MapViewLocal"), frames(VIEW_FRAMES)))
            .deadline(BEAT_SECS)
            .add();
        let script = shoot_both(
            script,
            "one-sector-map-phosphor.png",
            "one-sector-map-hardware.png",
        )
        .step("one_sector: press map_chart")
        .on_enter(press_action("map_chart"))
        .until(frames(1))
        .add()
        .step("one_sector: let map_chart up")
        .on_enter(release_action("map_chart"))
        .until(and(
            and(
                the_view_is("MapViewSectors"),
                when(|world| !map_sectors_cells(world).is_empty()),
            ),
            frames(VIEW_FRAMES),
        ))
        .deadline(BEAT_SECS)
        .add()
        .step("one_sector: the Sectors view draws the one cell")
        .on_enter(assert_the_sectors_view)
        .add();
        shoot_both(
            script,
            "one-sector-sectors-phosphor.png",
            "one-sector-sectors-hardware.png",
        )
    }

    /// The world armed on the chapter's seed and extent, the interface reads
    /// the same extent, and no root outside the one cell holds a body.
    fn assert_the_extent(world: &mut World) {
        let config = world.resource::<WorldConfig<NovaLayeredWorld>>();
        assert_eq!(config.seed, SEED, "the world arms on the chapter's seed");
        let one = WorldExtentType::Sectors(vec![SectorCoord::ORIGIN]);
        assert_eq!(config.generator.extent(), &one);
        assert_eq!(
            world.get_resource::<ChartExtent>(),
            Some(&ChartExtent(one)),
            "the chart reads the armed extent"
        );
        let cells = bodies_by_cell(world);
        let outside: Vec<_> = cells
            .iter()
            .filter(|(cell, _)| **cell != SectorCoord::ORIGIN)
            .collect();
        assert!(
            outside.is_empty(),
            "one_sector: bodies stand outside the extent: {outside:?}"
        );
        let mut held: BTreeMap<String, usize> = BTreeMap::new();
        for stem in cells.get(&SectorCoord::ORIGIN).into_iter().flatten() {
            *held.entry(stem.clone()).or_default() += 1;
        }
        let clusters = world
            .try_query::<(&SectorRoot, &SectorClusterTypes)>()
            .and_then(|mut roots| {
                roots
                    .iter(world)
                    .find(|(root, _)| root.0 == SectorCoord::ORIGIN)
                    .map(|(_, clusters)| format!("{:?}", clusters.0))
            })
            .unwrap_or_default();
        info!("one_sector: cell (0, 0, 0) of seed {SEED} holds {held:?}, clusters {clusters}");
        info!("one_sector: PASS no root outside the extent holds a body");
    }

    /// Every living station of the cell posted a full board, and every job of
    /// it names bodies of the cell only.
    fn assert_the_boards(world: &mut World) {
        let stations = jobs_stations(world);
        if stations.is_empty() {
            info!("one_sector: the cell holds no living station; no board to check");
            return;
        }
        for station in stations {
            let board = world
                .get::<JobBoard>(station)
                .expect("the board posted")
                .0
                .clone();
            assert_eq!(
                board.len(),
                JOBS_PER_BOARD as usize,
                "a board posts every slot"
            );
            for job in &board {
                let spawned = job.spawned_bodies();
                for body in spawned.iter().chain(job.located_body()) {
                    assert_eq!(
                        body.origin,
                        SectorCoord::ORIGIN,
                        "one_sector: '{}' names a body of another cell",
                        job.id
                    );
                }
            }
            let kinds: Vec<&str> = board.iter().map(|job| job.kind.label()).collect();
            info!("one_sector: a board posts {kinds:?}");
        }
        info!("one_sector: PASS every job of the cell's boards stays in the cell");
    }

    /// The Sectors view draws the one cell and no layer stepper.
    fn assert_the_sectors_view(world: &mut World) {
        assert_eq!(map_sectors_cells(world), [SectorCoord::ORIGIN]);
        assert_eq!(
            stepper_display(world),
            Some(Display::None),
            "one layer shows no stepper"
        );
        info!("one_sector: PASS the Sectors view draws one cell and no layer stepper");
    }
}
