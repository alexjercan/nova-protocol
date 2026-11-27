//! map_sectors_sandbox: the Map tab by hand, its Local and Sectors views and
//! the short detail panel, docked at SHOP with HOME, a station you own, 4 km
//! off.
//!
//! The void is `shared/ships_stations_void.rs`'s base cast, whose module doc
//! lists its DISCLOSED FIXTURE STATE, with this example's chart on top, landed
//! once the player docks at SHOP and HOME is the player's:
//!
//! - the chart holds three visited cells: the origin, where SHOP and HOME
//!   stand, [`ROCK_CELL`] with an asteroid field and [`STONE_CELL`] with
//!   rocks only. They draw on the focused layer with the unvisited cells
//!   round them;
//! - the chart holds SHOP, kept by a civilization the seed reads Neutral,
//!   found first (`STN-1`), and HOME, owned (`STN-2`);
//! - the chart holds a found wreck in [`STONE_CELL`], which the Sectors view
//!   does not draw;
//! - the player holds [`HELD_JOBS`], two procurements whose poster's id
//!   stands in [`STONE_CELL`], and SHOP's board posts [`POSTED_JOBS`]. No
//!   body stands for that poster: a held job marks the cell its id names;
//! - an asteroid, `AST-1`, floats [`ROCK_AT`] off SHOP;
//! - [`ChartSectorEdge`] is [`SECTOR_EDGE`], as a streamed world sets it.
//!
//! What to try:
//!
//! 1. `Tab`, then the Map tab: the Local view. Click HOME's blip: the detail
//!    panel heads `STN-2 HOME` with the station icon, Station, Owned and
//!    Living, then Sector, Distance and Route, then Open in. Station opens
//!    the Stations page on HOME. Click `AST-1` or a ship: the head leads with
//!    the icon its blip draws;
//! 2. `C`, or Sectors in the top-left switch: the cells, the stations and
//!    one job glyph in each cell with a job, and no wreck. `Z` and `X`, or
//!    the `-` and `+` of the layer stepper, step the focused layer. Click a
//!    cell: its detail reads its sector and when you visited it. Click the
//!    job glyph north of SHOP: the detail lists both held jobs, Assigned,
//!    with Jobs in Open in. Click the job glyph by SHOP: its two posted jobs,
//!    Available. Click `STN-1`: SHOP's detail reads its Standing and offers
//!    Station, since you are docked there;
//! 3. undock and open the Map again: `STN-1` no longer offers Station.
//!
//! ```text
//! nix develop --command cargo run --example map_sectors_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk picks HOME in the Local view and reads its detail, its station icon
//! and its Station row; picks `AST-1` and a ship and finds each one's icon
//! in the head; switches to Sectors and finds no wreck label, no job code
//! and one job mark in each of the two cells with jobs; clicks
//! [`ROCK_CELL`] and reads its detail with no Station row; clicks the job
//! mark of [`STONE_CELL`] and reads both held jobs and nothing more; picks
//! `STN-1` and reads its Standing and its Station row; then undocks, picks
//! `STN-1` again and finds no Station row. With `NOVA_CAPTURE=1` it shoots
//! `map-local`, `map-jobs-local-asteroid`, `map-jobs-sectors`,
//! `map-sectors-cell`, `map-jobs-stack` and `map-sectors-station`, each
//! `-phosphor.png` and `-hardware.png`, then exits.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/ships_stations_void.rs"]
mod ships_stations_void;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;
use ships_stations_void::{body_id, Staging, HOME_ID, SHOP_ID};

#[derive(Parser)]
#[command(name = "map_sectors_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "The Map tab by hand: Local and Sectors views and the short detail panel",
    long_about = None
)]
struct Cli;

/// The cell edge the chart reads, as a streamed world's config sets it.
const SECTOR_EDGE: Meters = Meters(32_000.0);
/// A visited cell east of the origin, with an asteroid field.
const ROCK_CELL: SectorCoord = SectorCoord::new(1, 0, 0);
/// A visited cell north of the origin, with rocks only, a found wreck and
/// the two held jobs.
const STONE_CELL: SectorCoord = SectorCoord::new(0, 0, -1);
/// The held procurements: item, count, reward. Their poster's id stands in
/// [`STONE_CELL`].
const HELD_JOBS: [(&str, u32, u32); 2] = [("IronOre", 4, 146), ("HullPlate", 3, 233)];
/// The procurements SHOP's board posts: item, count, reward.
const POSTED_JOBS: [(&str, u32, u32); 2] = [("Rations", 6, 88), ("CarbonOre", 9, 120)];
/// Where the asteroid floats off SHOP.
const ROCK_AT: Meters3 = Meters3::new(1_500.0, 0.0, 1_200.0);

/// A procurement of `count` `item` posted by `poster` in its board `slot`.
fn procurement(
    poster: &GeneratedBodyId,
    slot: u32,
    (item, count, reward): (&str, u32, u32),
) -> Job {
    Job {
        id: JobId::slot(poster.clone(), slot, 0),
        kind: JobType::Procure {
            item: ItemDesignId::from(item),
            count,
        },
        target: poster.clone(),
        leg_m: 0,
        threat: 0,
        reward: JobReward::flat(reward),
    }
}

/// Whether the chart fixture landed.
#[derive(Resource, Default, Debug)]
struct MapStaging {
    landed: bool,
}

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(ships_stations_void::plugin)
        .build();
    app.init_resource::<MapStaging>();
    app.add_systems(
        Update,
        stage_the_chart.run_if(in_state(GameStates::Playing)),
    );
    if std::env::var_os("NOVA_AUTOPILOT").is_none() {
        app.add_plugins(
            nova_protocol::nova_debug::diagnostics::DiagnosticsHintPlugin::new(
                "Tab, then Map: click HOME. C for Sectors: click a cell, then STN-1.",
            ),
        );
    } else {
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

/// The first civilization on seed 0 whose seed reads it Neutral: SHOP's
/// keeper, so its Standing reads a tag and no fine stands.
fn neutral_civilization() -> CivilizationId {
    (0..64)
        .map(|x| CivilizationId {
            world_seed: 0,
            node: [x, 0, 0],
        })
        .find(|civilization| seeded_stance(civilization) == StanceType::Neutral)
        .expect("map_sectors_sandbox: seed 0 keeps a Neutral civilization in 64 nodes")
}

/// Once the player is docked at SHOP and HOME is the player's: chart the
/// three cells, both stations and the wreck, hold [`HELD_JOBS`], post
/// [`POSTED_JOBS`] on SHOP's board, float the asteroid and set the cell
/// edge.
fn stage_the_chart(world: &mut World) {
    let staging = world.resource::<Staging>();
    if !staging.docked || !staging.owned || world.resource::<MapStaging>().landed {
        return;
    }
    world.resource_mut::<MapStaging>().landed = true;
    let now = world.resource::<WorldClock>().play_seconds;
    world.insert_resource(ChartSectorEdge(SECTOR_EDGE));
    if !world.contains_resource::<Chart>() {
        world.init_resource::<Chart>();
    }
    let civilization = neutral_civilization();
    let mut chart = world.resource_mut::<Chart>();
    chart.visit(SectorCoord::ORIGIN, vec![ClusterType::AsteroidRich], now);
    chart.visit(ROCK_CELL, vec![ClusterType::AsteroidRich], now);
    chart.visit(STONE_CELL, vec![ClusterType::RockOnly], now);
    for (id, name, owned, civilization) in [
        (SHOP_ID, "SHOP", false, Some(civilization)),
        (HOME_ID, "HOME", true, None),
    ] {
        chart.record_station(
            &body_id(id),
            false,
            owned,
            civilization,
            StationSummary {
                name: name.to_string(),
                services: vec![StationServiceType::Jobs],
                stock: Vec::new(),
                stored: Vec::new(),
            },
            now,
        );
    }
    chart.find_wreck(
        &GeneratedBodyId::new(STONE_CELL, "cluster_0_0_n1_wreck", 0),
        now,
    );
    let poster = GeneratedBodyId::new(STONE_CELL, "cluster_0_0_n1_station", 0);
    let mut jobs = world.resource_mut::<Jobs>();
    for (slot, job) in HELD_JOBS.into_iter().enumerate() {
        jobs.accept(procurement(&poster, slot as u32, job));
    }
    let shop_id = body_id(SHOP_ID);
    let board = JobBoard(
        POSTED_JOBS
            .into_iter()
            .enumerate()
            .map(|(slot, job)| procurement(&shop_id, slot as u32, job))
            .collect(),
    );
    let shop = ships_stations_void::staged(world, SHOP_ID)
        .expect("map_sectors_sandbox: SHOP stands once the player docks");
    world.entity_mut(shop).insert(board);
    world.spawn((
        Name::new("Ice asteroid"),
        EntityTypeName::new(ASTEROID_TYPE_NAME),
        Transform::from_translation(ROCK_AT.to_engine()),
        Visibility::default(),
    ));
    info!("map_sectors_sandbox: the chart, the jobs and the asteroid are staged");
}

mod smoke {
    use std::sync::Arc;

    use bevy::ui_widgets::Activate;
    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            map::prelude::{map_sectors_cell_point, MAP_OPEN_STATIONS},
            pane::InterfacePaneType,
        },
    };
    use nova_ui::{
        prelude::Selected,
        theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    };

    use super::*;

    /// Seconds the walk gives the void to load, land and dock.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a view gets to settle before its check and its shot.
    const SETTLE_FRAMES: u32 = 20;
    /// Frames a theme switch gets to repaint.
    const THEME_FRAMES: u32 = 30;
    /// The detail panel's scrolled body.
    const MAP_PANEL_BODY: &str = "MapPanelBody";
    /// SHOP's and HOME's chart codes, in found order.
    const SHOP_CODE: &str = "STN-1";
    const HOME_CODE: &str = "STN-2";
    /// The job marks: the held jobs' cell and SHOP's posted jobs' cell.
    const HELD_MARK: &str = "MapChartMarkJOBS (0, 0, -1)";
    const POSTED_MARK: &str = "MapChartMarkJOBS (0, 0, 0)";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The texts and spans under the node named `name`, in tree order.
    fn texts_under(world: &World, name: &str) -> Vec<String> {
        let Some(mut named) = world.try_query::<(Entity, &Name)>() else {
            return Vec::new();
        };
        let Some(root) = named
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
        else {
            return Vec::new();
        };
        let mut stack = vec![root];
        let mut out = Vec::new();
        while let Some(entity) = stack.pop() {
            if let Some(text) = world.get::<Text>(entity) {
                out.push(text.0.clone());
            }
            if let Some(span) = world.get::<TextSpan>(entity) {
                out.push(span.0.clone());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        out
    }

    /// The detail panel reads every word of `words`.
    fn the_detail_reads(words: &'static [&'static str]) -> Arc<Predicate> {
        when(move |world| {
            let shown = texts_under(world, MAP_PANEL_BODY);
            words
                .iter()
                .all(|word| shown.iter().any(|text| text == word))
        })
    }

    /// Whether a node named `name` stands.
    fn stands(world: &World, name: &str) -> bool {
        world
            .try_query::<&Name>()
            .is_some_and(|mut names| names.iter(world).any(|each| each.as_str() == name))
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

    /// Assert the detail reads every word of `words` and the Station row
    /// stands exactly when `station_row`.
    fn assert_the_detail(world: &World, what: &str, words: &[&str], station_row: bool) {
        let shown = texts_under(world, MAP_PANEL_BODY);
        for word in words {
            assert!(
                shown.iter().any(|text| text == word),
                "map_sectors_sandbox: {what} reads {word}: {shown:?}"
            );
        }
        assert_eq!(
            stands(world, MAP_OPEN_STATIONS),
            station_row,
            "map_sectors_sandbox: {what}: the Station row stands only for the docked or an \
             owned station: {shown:?}"
        );
    }

    /// The names of every node whose name starts with `prefix`.
    fn names_starting(world: &World, prefix: &str) -> Vec<String> {
        world
            .try_query::<&Name>()
            .map_or_else(Vec::new, |mut names| {
                names
                    .iter(world)
                    .filter(|each| each.as_str().starts_with(prefix))
                    .map(|each| each.as_str().to_string())
                    .collect()
            })
    }

    /// Activate the Local blip labelled `code`, as a click does. A station's
    /// blip reads its chart code.
    fn pick_the_blip(world: &mut World, code: &str) {
        pick_the_blip_where(world, code, |text| text == code);
    }

    /// Activate the first Local blip whose label `reads`, as a click does.
    fn pick_the_blip_where(world: &mut World, code: &str, reads: impl Fn(&str) -> bool) {
        let labels: Vec<Entity> = world
            .query::<(Entity, &Text)>()
            .iter(world)
            .filter(|(_, text)| reads(&text.0))
            .map(|(entity, _)| entity)
            .collect();
        let blip = labels
            .into_iter()
            .find_map(|mut at| loop {
                if world.get::<bevy::ui_widgets::Button>(at).is_some() {
                    break Some(at);
                }
                match world.get::<ChildOf>(at) {
                    Some(parent) => at = parent.parent(),
                    None => break None,
                }
            })
            .unwrap_or_else(|| panic!("map_sectors_sandbox: no Map blip draws '{code}'"));
        world.trigger(Activate { entity: blip });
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
            .step(format!("map sandbox: shoot {phosphor}"))
            .on_enter(move |world: &mut World| shoot(world, phosphor))
            .until(shot_written(phosphor))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("map sandbox: switch to the Hardware theme")
            .on_enter(theme(HARDWARE_THEME_ID))
            .until(frames(THEME_FRAMES))
            .add()
            .step(format!("map sandbox: shoot {hardware}"))
            .on_enter(move |world: &mut World| shoot(world, hardware))
            .until(shot_written(hardware))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("map sandbox: switch back to the Phosphor theme")
            .on_enter(theme(PHOSPHOR_THEME_ID))
            .until(frames(THEME_FRAMES))
            .add()
    }

    /// Press and release the key action `action`, one frame each.
    fn tap(
        script: AutopilotPlugin<GameStates>,
        action: &'static str,
        landed: Arc<Predicate>,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("map sandbox: press {action}"))
            .on_enter(press_action(action))
            .until(frames(1))
            .add()
            .step(format!("map sandbox: let {action} up"))
            .on_enter(release_action(action))
            .until(landed)
            .deadline(BEAT_SECS)
            .add()
    }

    /// Open the Map tab, wait for its viewport, and switch to Sectors.
    fn open_the_sectors(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let script = script
            .step("map sandbox: open the Map tab")
            .on_enter(|world: &mut World| station_void::open_pane(world, InterfacePaneType::Map))
            .until(and(the_view_is("MapViewLocal"), frames(SETTLE_FRAMES)))
            .deadline(BEAT_SECS)
            .add();
        tap(
            script,
            "map_chart",
            and(
                the_view_is("MapViewSectors"),
                ui_node_present(format!("MapChartMark{SHOP_CODE}")),
            ),
        )
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new();
        if std::env::var_os("NOVA_AUTOPILOT").is_none() {
            return script;
        }
        let script = script
            .step("map sandbox: load the void, dock and stage the chart")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<MapStaging>()
                    .is_some_and(|staging| staging.landed)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Staging>()))
            .deadline(LOAD_SECS)
            .add()
            .step("map sandbox: open the Map tab")
            .on_enter(|world: &mut World| station_void::open_pane(world, InterfacePaneType::Map))
            .until(and(the_view_is("MapViewLocal"), frames(SETTLE_FRAMES)))
            .deadline(BEAT_SECS)
            .add()
            .step("map sandbox: pick HOME in the Local view")
            .on_enter(|world: &mut World| pick_the_blip(world, HOME_CODE))
            .until(and(
                the_detail_reads(&[HOME_CODE, "HOME"]),
                frames(SETTLE_FRAMES),
            ))
            .diagnose(|world| format!("{:?}", texts_under(world, MAP_PANEL_BODY)))
            .deadline(BEAT_SECS)
            .add()
            .step("map sandbox: check HOME's detail")
            .on_enter(|world: &mut World| {
                assert_the_detail(
                    world,
                    "HOME, owned, in the Local view",
                    &[
                        HOME_CODE, "HOME", "STATION", "OWNED", "Living", "Sector", "Distance",
                        "Route", "OPEN IN",
                    ],
                    true,
                );
                assert!(
                    stands(world, "MapDetailIconStation"),
                    "map_sectors_sandbox: HOME's head leads with the station icon"
                );
                info!(
                    "map_sectors_sandbox: PASS the Local view picks HOME, its short detail \
                     offers Station as it is owned"
                );
            })
            .until(frames(1))
            .add();
        let script = shoot_both(script, "map-local-phosphor.png", "map-local-hardware.png")
            .step("map sandbox: pick the asteroid in the Local view")
            .on_enter(|world: &mut World| pick_the_blip(world, "AST-1"))
            .until(and(
                the_detail_reads(&["AST-1", "Ice asteroid"]),
                frames(SETTLE_FRAMES),
            ))
            .diagnose(|world| format!("{:?}", texts_under(world, MAP_PANEL_BODY)))
            .deadline(BEAT_SECS)
            .add()
            .step("map sandbox: check the asteroid's head")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    names_starting(world, "MapDetailIcon"),
                    vec!["MapDetailIconAsteroid".to_string()],
                    "map_sectors_sandbox: the asteroid's head leads with the asteroid icon"
                );
                info!("map_sectors_sandbox: PASS a picked asteroid's head shows the asteroid icon");
            })
            .until(frames(1))
            .add();
        let script = shoot_both(
            script,
            "map-jobs-local-asteroid-phosphor.png",
            "map-jobs-local-asteroid-hardware.png",
        )
        .step("map sandbox: pick a ship in the Local view")
        .on_enter(|world: &mut World| {
            pick_the_blip_where(world, "a ship", |text| {
                ["ALLY-", "NEU-", "HOST-"]
                    .iter()
                    .any(|prefix| text.starts_with(prefix))
            });
        })
        .until(and(
            when(|world| stands(world, "MapDetailIconShip")),
            frames(SETTLE_FRAMES),
        ))
        .diagnose(|world| {
            format!(
                "{:?} {:?}",
                names_starting(world, "MapDetailIcon"),
                texts_under(world, MAP_PANEL_BODY)
            )
        })
        .deadline(BEAT_SECS)
        .add()
        .step("map sandbox: check the ship's head")
        .on_enter(|world: &mut World| {
            assert_eq!(
                names_starting(world, "MapDetailIcon"),
                vec!["MapDetailIconShip".to_string()],
                "map_sectors_sandbox: a ship's head leads with the ship icon"
            );
            info!("map_sectors_sandbox: PASS a picked ship's head shows the ship icon");
        })
        .until(frames(1))
        .add();
        let script = tap(
            script,
            "map_chart",
            and(
                the_view_is("MapViewSectors"),
                ui_node_present(format!("MapChartMark{SHOP_CODE}")),
            ),
        )
        .step("map sandbox: settle the Sectors view")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("map sandbox: check the Sectors marks")
        .on_enter(|world: &mut World| {
            let marks = names_starting(world, "MapChartMark");
            let mut jobs: Vec<&String> = marks
                .iter()
                .filter(|name| name.starts_with("MapChartMarkJOBS"))
                .collect();
            jobs.sort();
            assert_eq!(
                jobs,
                vec![HELD_MARK, POSTED_MARK],
                "map_sectors_sandbox: one job mark in each cell with jobs: {marks:?}"
            );
            assert!(
                marks.iter().all(|name| name.starts_with("MapChartMarkJOBS")
                    || name.starts_with("MapChartMarkSTN-")
                    || name.starts_with("MapChartMark(")),
                "map_sectors_sandbox: Sectors draws stations and job marks only: {marks:?}"
            );
            let texts: Vec<String> = world
                .query::<&Text>()
                .iter(world)
                .map(|text| text.0.clone())
                .collect();
            assert!(
                !texts
                    .iter()
                    .any(|text| text == "Wreck" || text.starts_with("WRK")),
                "map_sectors_sandbox: no wreck mark, no wreck legend row: {texts:?}"
            );
            for mark in [HELD_MARK, POSTED_MARK] {
                let label = texts_under(world, mark);
                assert!(
                    label.iter().all(String::is_empty),
                    "map_sectors_sandbox: {mark} draws its glyph alone: {label:?}"
                );
            }
            let shop = texts_under(world, &format!("MapChartMark{SHOP_CODE}"));
            assert_eq!(
                shop,
                vec![SHOP_CODE.to_string()],
                "map_sectors_sandbox: SHOP's label reads its code with no job count"
            );
            info!(
                "map_sectors_sandbox: PASS Sectors draws one job mark per cell with jobs and \
                 no wreck"
            );
        })
        .until(frames(1))
        .add();
        let script = shoot_both(
            script,
            "map-jobs-sectors-phosphor.png",
            "map-jobs-sectors-hardware.png",
        )
        .step("map sandbox: aim at the rock cell")
        .on_enter(|world: &mut World| {
            let at = map_sectors_cell_point(world, ROCK_CELL)
                .expect("map_sectors_sandbox: the rock cell is in the Sectors view");
            move_cursor(at)(world);
        })
        .until(frames(2))
        .add()
        .step("map sandbox: press on the rock cell")
        .on_enter(press_mouse(MouseButton::Left))
        .until(pointer_pressed())
        .deadline(BEAT_SECS)
        .add()
        .step("map sandbox: release on the rock cell")
        .on_enter(release_mouse(MouseButton::Left))
        .until(and(
            the_detail_reads(&["1, 0, 0", "Visited"]),
            frames(SETTLE_FRAMES),
        ))
        .diagnose(|world| format!("{:?}", texts_under(world, MAP_PANEL_BODY)))
        .deadline(BEAT_SECS)
        .add()
        .step("map sandbox: check the cell's detail")
        .on_enter(|world: &mut World| {
            assert_the_detail(
                world,
                "the rock cell",
                &[
                    "1, 0, 0",
                    "SECTOR",
                    "Asteroids",
                    "Visited",
                    "Distance",
                    "Route",
                ],
                false,
            );
            info!(
                "map_sectors_sandbox: PASS the Sectors view picks a cell, its detail reads the \
                 visit and offers no Station"
            );
        })
        .until(frames(1))
        .add();
        let script = shoot_both(
            script,
            "map-sectors-cell-phosphor.png",
            "map-sectors-cell-hardware.png",
        )
        .click_named(
            "map sandbox: pick the held jobs' mark",
            HELD_MARK,
            the_detail_reads(&["146", "233"]),
            BEAT_SECS,
        )
        .step("map sandbox: settle the held jobs' detail")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("map sandbox: check the held jobs' detail")
        .on_enter(|world: &mut World| {
            assert_the_detail(
                world,
                "the held jobs' mark",
                &[
                    "0, 0, -1",
                    "JOBS",
                    "146",
                    "233",
                    "Assigned",
                    "Jobs here",
                    "2",
                ],
                false,
            );
            let shown = texts_under(world, MAP_PANEL_BODY);
            assert!(
                !shown.iter().any(|text| text == "88" || text == "120"),
                "map_sectors_sandbox: SHOP's posted jobs stay off the held jobs' mark: {shown:?}"
            );
            assert!(stands(world, "MapMarkJob-1") && !stands(world, "MapMarkJob-2"));
            assert!(stands(world, "MapDetailIconJob"));
            info!("map_sectors_sandbox: PASS one job mark for two held jobs lists both, Assigned");
        })
        .until(frames(1))
        .add();
        let script = shoot_both(
            script,
            "map-jobs-stack-phosphor.png",
            "map-jobs-stack-hardware.png",
        )
        .click_named(
            "map sandbox: pick SHOP's jobs' mark",
            POSTED_MARK,
            the_detail_reads(&["88", "120"]),
            BEAT_SECS,
        )
        .step("map sandbox: settle SHOP's jobs' detail")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("map sandbox: check SHOP's jobs' detail")
        .on_enter(|world: &mut World| {
            assert_the_detail(
                world,
                "SHOP's jobs' mark",
                &["0, 0, 0", "88", "120", "Available", "Jobs here", "2"],
                false,
            );
            info!("map_sectors_sandbox: PASS SHOP's posted jobs stack on one mark, Available");
        })
        .until(frames(1))
        .add()
        .click_named(
            "map sandbox: pick SHOP in the Sectors view",
            &format!("MapChartMark{SHOP_CODE}"),
            the_detail_reads(&[SHOP_CODE, "SHOP"]),
            BEAT_SECS,
        )
        .step("map sandbox: settle SHOP's detail")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("map sandbox: check SHOP's detail docked")
        .on_enter(|world: &mut World| {
            assert_the_detail(
                world,
                "SHOP, docked, in the Sectors view",
                &[
                    SHOP_CODE, "SHOP", "STATION", "Living", "Standing", "NEUTRAL", "Found",
                    "OPEN IN",
                ],
                true,
            );
            info!(
                "map_sectors_sandbox: PASS the Sectors view picks SHOP, docked, its short detail \
                 offers Station"
            );
        })
        .until(frames(1))
        .add();
        let script = shoot_both(
            script,
            "map-sectors-station-phosphor.png",
            "map-sectors-station-hardware.png",
        )
        .step("map sandbox: close the interface and undock")
        .on_enter(|world: &mut World| {
            world
                .resource_mut::<NextState<PauseStates>>()
                .set(PauseStates::Unpaused);
            let player = station_void::player_root(world).expect("the player flies");
            world.trigger(DockingReleaseRequest { entity: player });
        })
        .until(and(
            when(|world| {
                world
                    .try_query_filtered::<(), (With<PlayerSpaceshipMarker>, With<DockedShip>)>()
                    .is_some_and(|mut docked| docked.iter(world).next().is_none())
            }),
            frames(SETTLE_FRAMES),
        ))
        .deadline(BEAT_SECS)
        .add();
        open_the_sectors(script)
            .click_named(
                "map sandbox: pick SHOP undocked",
                &format!("MapChartMark{SHOP_CODE}"),
                the_detail_reads(&[SHOP_CODE, "SHOP"]),
                BEAT_SECS,
            )
            .step("map sandbox: settle SHOP's detail undocked")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("map sandbox: check SHOP's detail undocked")
            .on_enter(|world: &mut World| {
                assert_the_detail(
                    world,
                    "SHOP, undocked, in the Sectors view",
                    &[SHOP_CODE, "SHOP", "OPEN IN"],
                    false,
                );
                info!(
                    "map_sectors_sandbox: PASS undocked, SHOP's detail offers no Station: only \
                     the docked or an owned station links to the Stations page"
                );
            })
            .until(frames(1))
            .add()
    }
}
