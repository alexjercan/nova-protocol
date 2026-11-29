//! map_sectors_sandbox: the Map tab by hand, its Local and Sectors views and
//! the short detail panel, docked at SHOP with HOME, a station you own, 4 km
//! off.
//!
//! The void is `shared/ships_stations_void.rs`'s base cast, whose module doc
//! lists its DISCLOSED FIXTURE STATE, with this example's chart on top, landed
//! once the player docks at SHOP and HOME is the player's:
//!
//! - the chart holds four visited cells: the origin, where SHOP and HOME
//!   stand, [`ROCK_CELL`] with an asteroid field, [`STONE_CELL`] with
//!   rocks only and [`FAR_CELL`]. They draw on the focused layer with the
//!   unvisited cells round them;
//! - the chart holds SHOP, kept by a civilization the seed reads Neutral,
//!   found first (`STN-1`), HOME, owned (`STN-2`), and FAR in
//!   [`FAR_CELL`] (`STN-3`), out of the streamed window: no body stands
//!   for it;
//! - the chart holds a found wreck in [`STONE_CELL`], which the Sectors view
//!   does not draw;
//! - the player holds a recovery of SHOP's, `JOB-1`, on the Drifting spar,
//!   a wreck standing [`WRECK_AT`] off SHOP that wears its generated id,
//!   then [`HELD_JOBS`], two procurements whose poster's id stands in
//!   [`STONE_CELL`], `JOB-2` and `JOB-3`. SHOP's board posts
//!   [`POSTED_JOBS`]. No body stands for the procurements' poster: a held
//!   job marks the cell its id names;
//! - a real ice asteroid, `AST-1`, floats [`ROCK_AT`] off SHOP, and a real
//!   planet, `PLN-1`, stands [`PLANET_AT`] off it, its well short of every
//!   ship. Both spawn with the void through [`VoidExtras`];
//! - [`ChartSectorEdge`] is [`SECTOR_EDGE`] and [`ChartExtent`] is
//!   unbounded, as the open world sets them.
//!
//! What to try:
//!
//! 1. `Tab`, then the Map tab: the Local view. Click HOME's blip: the detail
//!    panel heads `STN-2 HOME` with the station icon, Station, Owned and
//!    Living, the image well with a still of HOME, then Sector, Distance and
//!    Route, then Open in. Station opens the Stations page on HOME. Click
//!    `AST-1`, `PLN-1` or a ship: the head leads with the icon its blip
//!    draws, the well shows the body;
//! 2. `C`, or Sectors in the top-left switch: the cells, the stations and
//!    one job glyph in each cell with a job, and no wreck. `Z` and `X`, or
//!    the `-` and `+` of the layer stepper, step the focused layer. Click a
//!    cell: its detail reads its sector and when you visited it, its well
//!    the cell's icon. Click the job glyph north of SHOP: the detail lists
//!    both held jobs by `JOB-n`, Assigned, each with a Jobs verb, its well
//!    the job icon. Click the job glyph by SHOP: the recovery, Assigned,
//!    and its two posted jobs, Available. Click
//!    `STN-3`: FAR's well shows the station icon, as no body streams for it.
//!    Click `STN-1`: SHOP's detail reads its Standing and offers Station,
//!    since you are docked there, its well a still of SHOP;
//! 3. undock and open the Map again: `STN-1` no longer offers Station;
//! 4. in the Local view click the wreck's blip, `JOB-1`: the head names the
//!    recovery, the wreck stands in its Target row, and Open in's `JOB-1`
//!    row opens Jobs with the recovery picked. Its Show on map opens
//!    Sectors on the job glyph by SHOP with the recovery's row lit.
//!
//! ```text
//! nix develop --command cargo run --example map_sectors_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk picks HOME in the Local view and reads its detail, its station icon
//! and its Station row; picks `AST-1`, `PLN-1` and a ship and finds each
//! one's icon in the head; switches to Sectors and finds no wreck label, no
//! job code and one job mark in each of the two cells with jobs; clicks
//! [`ROCK_CELL`] and reads its detail with no Station row; clicks the job
//! mark of [`STONE_CELL`] and reads both held jobs by code with no reward
//! and nothing more; reads the recovery and SHOP's offers under SHOP's
//! mark; picks `STN-3`; picks `STN-1` and reads its Standing and its
//! Station row; then undocks, picks `STN-1` again and finds no Station row.
//! Back in the Local view it picks `JOB-1`, reads the job head and its
//! Target row, clicks Open in's Jobs and finds the recovery picked on the
//! Jobs page, its row lit and its head reading `JOB-1`, then clicks Show on
//! map and finds SHOP's job mark with the recovery's row lit. At each pick it
//! asserts the image well's source: a still from the pick camera, which
//! then stops, for HOME, the ship, the asteroid, the planet and SHOP; the
//! pick's icon for the cell, the job mark and FAR. With `NOVA_CAPTURE=1` it
//! shoots `mapdetail-station`, `mapdetail-asteroid`, `mapdetail-ship`,
//! `mapdetail-planet`, `map-jobs-sectors`, `mapdetail-cell`,
//! `mapdetail-jobmark`, `mapdetail-farstation`, `map-sectors-station`,
//! `mapjobs-wreck`, `mapjobs-jobs` and `mapjobs-showonmap`, each
//! `-phosphor.png` and `-hardware.png`, then exits.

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
use ships_stations_void::{body_id, Staging, VoidExtras, HOME_ID, SHOP_ID};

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
/// The scenario id of the wreck the held recovery names.
const WRECK_ID: &str = "map_wreck";
/// Where the wreck drifts off SHOP, in the Local view's frame.
const WRECK_AT: Meters3 = Meters3::new(-900.0, 300.0, 900.0);
/// The Hull plate the recovery asks for, all of it aboard the wreck.
const RECOVER_COUNT: u32 = 3;
/// The procurements SHOP's board posts: item, count, reward.
const POSTED_JOBS: [(&str, u32, u32); 2] = [("Rations", 6, 88), ("CarbonOre", 9, 120)];
/// A visited cell west of the origin, where FAR stands out of the streamed
/// window.
const FAR_CELL: SectorCoord = SectorCoord::new(-1, 0, 0);
/// Where the asteroid floats off SHOP, its radius and its shape.
const ROCK_AT: Meters3 = Meters3::new(1_500.0, 0.0, 1_200.0);
const ROCK_RADIUS: Meters = Meters(60.0);
const ROCK_SEED: u32 = 17;
/// Where the planet stands off SHOP, 7 km out, and its size and surface.
const PLANET_AT: Meters3 = Meters3::new(-6_000.0, 2_000.0, 3_000.0);
const PLANET_RADIUS: Meters = Meters(1_500.0);
const PLANET_SEED: u32 = 4_711;
/// The planet's mass parameter (mu), world units cubed per second squared:
/// its sphere of influence stops at 490 world units (4.9 km), short of
/// every ship of the void.
const PLANET_MASS: f32 = 60_000.0;

/// The real asteroid, the planet and the wreck, spawned with the void.
fn bodies() -> Vec<ScenarioObjectConfig> {
    vec![
        ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: WRECK_ID.to_string(),
                name: "Drifting spar".to_string(),
                position: WRECK_AT,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                controller: SpaceshipController::None,
                design: ShipDesignSource::Inline(docking_pair::spar()),
                allegiance: Some(Allegiance::Neutral),
                inventory: station_void::stock(&[("HullPlate", RECOVER_COUNT)]),
                lootable: true,
                ..default()
            }),
        },
        ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "ice_rock".to_string(),
                name: "Ice asteroid".to_string(),
                position: ROCK_AT,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                radius: ROCK_RADIUS,
                initial_velocity: MetersPerSecond3::ZERO,
                texture: AssetRef::Path(ASTEROID_TEXTURE_PATH.to_string()),
                kind: KIND_ICE.into(),
                destroy_sound: None,
                lock_signature: None,
                seed: Some(ROCK_SEED),
            }),
        },
        ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "temperate_world".to_string(),
                name: "Temperate world".to_string(),
                position: PLANET_AT,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Planet(PlanetConfig::new(
                PlanetType::Temperate,
                PLANET_RADIUS,
                PLANET_SEED,
                PLANET_MASS,
            )),
        },
    ]
}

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
    app.insert_resource(VoidExtras(bodies()));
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
/// four cells, the three stations and the found wreck, give the standing
/// wreck its generated id, hold SHOP's recovery on it and [`HELD_JOBS`],
/// post [`POSTED_JOBS`] on SHOP's board and set the cell edge.
fn stage_the_chart(world: &mut World) {
    let staging = world.resource::<Staging>();
    if !staging.docked || !staging.owned || world.resource::<MapStaging>().landed {
        return;
    }
    world.resource_mut::<MapStaging>().landed = true;
    let now = world.resource::<WorldClock>().play_seconds;
    world.insert_resource(ChartSectorEdge(SECTOR_EDGE));
    world.insert_resource(ChartExtent(WorldExtentType::Unbounded));
    if !world.contains_resource::<Chart>() {
        world.init_resource::<Chart>();
    }
    let civilization = neutral_civilization();
    let mut chart = world.resource_mut::<Chart>();
    chart.visit(SectorCoord::ORIGIN, vec![ClusterType::AsteroidRich], now);
    chart.visit(ROCK_CELL, vec![ClusterType::AsteroidRich], now);
    chart.visit(STONE_CELL, vec![ClusterType::RockOnly], now);
    chart.visit(FAR_CELL, vec![ClusterType::RockOnly], now);
    for (id, name, owned, civilization) in [
        (body_id(SHOP_ID), "SHOP", false, Some(civilization)),
        (body_id(HOME_ID), "HOME", true, None),
        (far_station(), "FAR", false, Some(civilization)),
    ] {
        chart.record_station(
            &id,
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
    let shop_id = body_id(SHOP_ID);
    // The recovery names the wreck by the id the body wears.
    let wreck = ships_stations_void::staged(world, WRECK_ID)
        .expect("map_sectors_sandbox: the wreck stands once the player docks");
    world.entity_mut(wreck).insert(body_id(WRECK_ID));
    let mut jobs = world.resource_mut::<Jobs>();
    jobs.accept(Job {
        id: JobId::slot(shop_id.clone(), POSTED_JOBS.len() as u32, 0),
        kind: JobType::Recover {
            wreck: body_id(WRECK_ID),
            wreck_name: "Drifting spar".to_string(),
            item: ItemDesignId::from(ItemRoleType::HullPlate),
            count: RECOVER_COUNT,
        },
        target: shop_id.clone(),
        leg_m: 0,
        threat: 0,
        reward: JobReward::flat(420),
    });
    for (slot, job) in HELD_JOBS.into_iter().enumerate() {
        jobs.accept(procurement(&poster, slot as u32, job));
    }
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
    info!("map_sectors_sandbox: the chart and the jobs are staged");
}

/// FAR's generated id: a station of [`FAR_CELL`] no body stands for.
fn far_station() -> GeneratedBodyId {
    GeneratedBodyId::new(FAR_CELL, "cluster_n1_0_0_station", 0)
}

mod smoke {
    use std::sync::Arc;

    use bevy::ui_widgets::Activate;
    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            jobs::prelude::{JOBS_ASSIGNED_ROW_PREFIX, JOBS_DETAIL, JOB_SHOW_ON_MAP},
            map::prelude::{
                map_sectors_cell_point, MAP_DETAIL_WELL, MAP_MARK_JOB_OPEN_PREFIX,
                MAP_MARK_JOB_PREFIX, MAP_OPEN_JOB_PREFIX, MAP_OPEN_STATIONS, MAP_PICTURE_CAMERA,
            },
            pane::InterfacePaneType,
        },
    };
    use nova_ui::{
        prelude::{ImageWellIcon, ImageWellPicture, Selected, VerbGate},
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
    /// FAR's chart code: found third.
    const FAR_CODE: &str = "STN-3";
    /// The scenario ids of the real asteroid and the planet.
    const ROCK_ID: &str = "ice_rock";
    const PLANET_ID: &str = "temperate_world";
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

    /// The codes of the texts in `shown` that open with `prefix` and go on
    /// with a title: `JOB-2  Bring 4 Iron ore` reads `JOB-2`.
    fn rows_opening_with(shown: &[String], prefix: &str) -> Vec<String> {
        shown
            .iter()
            .filter(|text| text.starts_with(prefix))
            .filter_map(|text| text.split_once("  ").map(|(code, _)| code.to_string()))
            .collect()
    }

    /// The gate of the verb named `name`, if it stands.
    fn verb_gate(world: &World, name: &str) -> Option<VerbGate> {
        world
            .try_query::<(&Name, &VerbGate)>()
            .and_then(|mut verbs| {
                verbs
                    .iter(world)
                    .find(|(each, _)| each.as_str() == name)
                    .map(|(_, gate)| gate.clone())
            })
    }

    /// Whether the node named `name` stands lit.
    fn lit(world: &World, name: &str) -> bool {
        world
            .try_query::<(&Name, Has<Selected>)>()
            .is_some_and(|mut nodes| {
                nodes
                    .iter(world)
                    .any(|(each, lit)| each.as_str() == name && lit)
            })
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

    /// Where the image well's content comes from.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum WellSourceType {
        /// The pick camera's still of the picked body.
        Render,
        /// The pick's icon, as it has no live body to film.
        Icon,
    }

    /// The pick camera: whether it renders this frame, its pose and its image.
    fn the_pick_camera(world: &World) -> Option<(bool, GlobalTransform, Handle<Image>)> {
        let mut cameras = world.try_query::<(
            &Name,
            &Camera,
            &GlobalTransform,
            &bevy::camera::RenderTarget,
        )>()?;
        cameras
            .iter(world)
            .find(|(name, ..)| name.as_str() == MAP_PICTURE_CAMERA)
            .and_then(|(_, camera, pose, target)| match target {
                bevy::camera::RenderTarget::Image(image) => {
                    Some((camera.is_active, *pose, image.handle.clone()))
                }
                _ => None,
            })
    }

    /// What the image well under the pick's head shows, and the image of
    /// a picture.
    fn the_well(world: &World) -> Option<(WellSourceType, Option<Handle<Image>>)> {
        let mut named = world.try_query::<(&Name, &Children)>()?;
        let (_, children) = named
            .iter(world)
            .find(|(name, _)| name.as_str() == MAP_DETAIL_WELL)?;
        let child = world.entity(*children.first()?);
        if child.contains::<ImageWellPicture>() {
            Some((
                WellSourceType::Render,
                child.get::<ImageNode>().map(|node| node.image.clone()),
            ))
        } else if child.contains::<ImageWellIcon>() {
            Some((WellSourceType::Icon, None))
        } else {
            None
        }
    }

    /// The well shows `want` and the pick camera stands still: a render's
    /// still is in the image, an icon's camera is off.
    fn the_well_settles(want: WellSourceType) -> Arc<Predicate> {
        when(move |world| {
            the_well(world).is_some_and(|(source, _)| source == want)
                && the_pick_camera(world).is_some_and(|(active, ..)| !active)
        })
    }

    /// Assert the image well shows `want`. A render shows the pick camera's
    /// own image, and the camera stands stopped, posed on `body` (a
    /// scenario id) when one is named.
    fn assert_the_well(world: &World, what: &str, want: WellSourceType, body: Option<&str>) {
        let (source, image) = the_well(world)
            .unwrap_or_else(|| panic!("map_sectors_sandbox: {what} has an image well"));
        assert_eq!(source, want, "map_sectors_sandbox: {what}'s well");
        let (active, pose, target) = the_pick_camera(world)
            .unwrap_or_else(|| panic!("map_sectors_sandbox: the Map has its pick camera"));
        assert!(
            !active,
            "map_sectors_sandbox: {what}: the pick camera stops after its still"
        );
        if want == WellSourceType::Icon {
            return;
        }
        assert_eq!(
            image,
            Some(target),
            "map_sectors_sandbox: {what}'s well shows the pick camera's image"
        );
        let Some(body) = body else {
            return;
        };
        let at = ships_stations_void::staged(world, body)
            .and_then(|entity| world.get::<GlobalTransform>(entity))
            .unwrap_or_else(|| panic!("map_sectors_sandbox: {body} stands"))
            .translation();
        let to = (at - pose.translation()).normalize();
        assert!(
            pose.forward().dot(to) > 0.85,
            "map_sectors_sandbox: {what}: the pick camera looks at {body}: forward {:?}, to {to:?}",
            pose.forward()
        );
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
                and(
                    the_detail_reads(&[HOME_CODE, "HOME"]),
                    the_well_settles(WellSourceType::Render),
                ),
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
                assert_the_well(world, "HOME", WellSourceType::Render, Some(HOME_ID));
                info!(
                    "map_sectors_sandbox: PASS the Local view picks HOME, its short detail \
                     offers Station as it is owned, its well a still of HOME"
                );
            })
            .until(frames(1))
            .add();
        let script = shoot_both(
            script,
            "mapdetail-station-phosphor.png",
            "mapdetail-station-hardware.png",
        )
        .step("map sandbox: pick the asteroid in the Local view")
        .on_enter(|world: &mut World| pick_the_blip(world, "AST-1"))
        .until(and(
            and(
                the_detail_reads(&["AST-1", "Ice asteroid"]),
                the_well_settles(WellSourceType::Render),
            ),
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
            assert_the_well(world, "AST-1", WellSourceType::Render, Some(ROCK_ID));
            info!(
                "map_sectors_sandbox: PASS a picked asteroid's head shows the asteroid icon, \
                     its well a still of the rock"
            );
        })
        .until(frames(1))
        .add();
        let script = shoot_both(
            script,
            "mapdetail-asteroid-phosphor.png",
            "mapdetail-asteroid-hardware.png",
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
            and(
                when(|world| stands(world, "MapDetailIconShip")),
                the_well_settles(WellSourceType::Render),
            ),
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
            assert_the_well(world, "a ship", WellSourceType::Render, None);
            info!(
                "map_sectors_sandbox: PASS a picked ship's head shows the ship icon, its well a \
                 still of the ship"
            );
        })
        .until(frames(1))
        .add();
        let script = shoot_both(
            script,
            "mapdetail-ship-phosphor.png",
            "mapdetail-ship-hardware.png",
        )
        .step("map sandbox: pick the planet in the Local view")
        .on_enter(|world: &mut World| pick_the_blip(world, "PLN-1"))
        .until(and(
            and(
                the_detail_reads(&["PLN-1", "Temperate world"]),
                the_well_settles(WellSourceType::Render),
            ),
            frames(SETTLE_FRAMES),
        ))
        .diagnose(|world| format!("{:?}", texts_under(world, MAP_PANEL_BODY)))
        .deadline(BEAT_SECS)
        .add()
        .step("map sandbox: check the planet's head and well")
        .on_enter(|world: &mut World| {
            assert_eq!(
                names_starting(world, "MapDetailIcon"),
                vec!["MapDetailIconPlanet".to_string()],
                "map_sectors_sandbox: the planet's head leads with the planet icon"
            );
            assert_the_well(world, "PLN-1", WellSourceType::Render, Some(PLANET_ID));
            info!(
                "map_sectors_sandbox: PASS a picked planet's head shows the planet icon, its \
                 well a still of the world"
            );
        })
        .until(frames(1))
        .add();
        let script = shoot_both(
            script,
            "mapdetail-planet-phosphor.png",
            "mapdetail-planet-hardware.png",
        );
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
            and(
                the_detail_reads(&["1, 0, 0", "Visited"]),
                the_well_settles(WellSourceType::Icon),
            ),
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
            assert_the_well(world, "the rock cell", WellSourceType::Icon, None);
            info!(
                "map_sectors_sandbox: PASS the Sectors view picks a cell, its detail reads the \
                 visit and offers no Station, its well the cell's icon"
            );
        })
        .until(frames(1))
        .add();
        let script = shoot_both(
            script,
            "mapdetail-cell-phosphor.png",
            "mapdetail-cell-hardware.png",
        )
        .click_named(
            "map sandbox: pick the held jobs' mark",
            HELD_MARK,
            and(
                when(|world| stands(world, &format!("{MAP_MARK_JOB_OPEN_PREFIX}1"))),
                the_detail_reads(&["0, 0, -1"]),
            ),
            BEAT_SECS,
        )
        .step("map sandbox: settle the held jobs' detail")
        .until(and(
            the_well_settles(WellSourceType::Icon),
            frames(SETTLE_FRAMES),
        ))
        .deadline(BEAT_SECS)
        .add()
        .step("map sandbox: check the held jobs' detail")
        .on_enter(|world: &mut World| {
            assert_the_detail(
                world,
                "the held jobs' mark",
                &["0, 0, -1", "JOBS", "Assigned"],
                false,
            );
            let shown = texts_under(world, MAP_PANEL_BODY);
            assert_eq!(
                rows_opening_with(&shown, "JOB-"),
                vec!["JOB-2", "JOB-3"],
                "map_sectors_sandbox: the held jobs' rows read their codes: {shown:?}"
            );
            for gone in ["146", "233", "88", "120", "Jobs here"] {
                assert!(
                    !shown.iter().any(|text| text == gone),
                    "map_sectors_sandbox: the held jobs' mark reads no {gone}: no reward, no \
                     Jobs here row, no posted job: {shown:?}"
                );
            }
            assert!(
                stands(world, &format!("{MAP_MARK_JOB_PREFIX}1"))
                    && !stands(world, &format!("{MAP_MARK_JOB_PREFIX}2"))
            );
            assert!(stands(world, "MapDetailIconJob"));
            assert_the_well(world, "the held jobs' mark", WellSourceType::Icon, None);
            info!(
                "map_sectors_sandbox: PASS one job mark for two held jobs lists both by code, \
                 Assigned, each with a Jobs verb and no reward, its well the job icon"
            );
        })
        .until(frames(1))
        .add();
        let script = shoot_both(
            script,
            "mapdetail-jobmark-phosphor.png",
            "mapdetail-jobmark-hardware.png",
        )
        .click_named(
            "map sandbox: pick SHOP's jobs' mark",
            POSTED_MARK,
            and(
                when(|world| stands(world, &format!("{MAP_MARK_JOB_OPEN_PREFIX}2"))),
                the_detail_reads(&["0, 0, 0"]),
            ),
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
                &["0, 0, 0", "Assigned", "Available"],
                false,
            );
            let shown = texts_under(world, MAP_PANEL_BODY);
            assert_eq!(
                rows_opening_with(&shown, "JOB-"),
                vec!["JOB-1"],
                "map_sectors_sandbox: the held recovery reads its code, the offers none: \
                 {shown:?}"
            );
            for gone in ["88", "120", "420", "Jobs here"] {
                assert!(
                    !shown.iter().any(|text| text == gone),
                    "map_sectors_sandbox: SHOP's jobs' mark reads no {gone}: {shown:?}"
                );
            }
            for row in 0..3 {
                assert_eq!(
                    verb_gate(world, &format!("{MAP_MARK_JOB_OPEN_PREFIX}{row}")),
                    Some(VerbGate::Ready),
                    "map_sectors_sandbox: docked at SHOP, row {row}'s Jobs verb is ready"
                );
            }
            info!(
                "map_sectors_sandbox: PASS SHOP's mark stacks the held recovery by code and its \
                 posted jobs, Available, each with a ready Jobs verb"
            );
        })
        .until(frames(1))
        .add()
        .click_named(
            "map sandbox: pick FAR in the Sectors view",
            &format!("MapChartMark{FAR_CODE}"),
            the_detail_reads(&[FAR_CODE, "FAR"]),
            BEAT_SECS,
        )
        .step("map sandbox: settle FAR's detail")
        .until(and(
            the_well_settles(WellSourceType::Icon),
            frames(SETTLE_FRAMES),
        ))
        .deadline(BEAT_SECS)
        .add()
        .step("map sandbox: check FAR's well")
        .on_enter(|world: &mut World| {
            assert!(
                stands(world, "MapDetailIconStation"),
                "map_sectors_sandbox: FAR's head leads with the station icon"
            );
            assert_the_well(world, "FAR, out of the window", WellSourceType::Icon, None);
            info!(
                "map_sectors_sandbox: PASS a found station out of the streamed window reads its \
                 icon in the well"
            );
        })
        .until(frames(1))
        .add();
        let script = shoot_both(
            script,
            "mapdetail-farstation-phosphor.png",
            "mapdetail-farstation-hardware.png",
        )
        .click_named(
            "map sandbox: pick SHOP in the Sectors view",
            &format!("MapChartMark{SHOP_CODE}"),
            the_detail_reads(&[SHOP_CODE, "SHOP"]),
            BEAT_SECS,
        )
        .step("map sandbox: settle SHOP's detail")
        .until(and(
            the_well_settles(WellSourceType::Render),
            frames(SETTLE_FRAMES),
        ))
        .deadline(BEAT_SECS)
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
            assert_the_well(
                world,
                "SHOP, streamed",
                WellSourceType::Render,
                Some(SHOP_ID),
            );
            info!(
                "map_sectors_sandbox: PASS the Sectors view picks SHOP, docked, its short detail \
                 offers Station, its well a still of SHOP as it streams"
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
        let script = open_the_sectors(script)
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
            .add();
        job_links(script)
    }

    /// The job links: pick the wreck's `JOB-1` blip in the Local view, read
    /// the job head, open Jobs from its Open in row, then Show on map back
    /// to SHOP's job mark with the recovery's row lit.
    fn job_links(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let open_row = format!("{MAP_OPEN_JOB_PREFIX}JOB-1");
        let lit_row = format!("{MAP_MARK_JOB_PREFIX}0");
        let assigned = format!("{JOBS_ASSIGNED_ROW_PREFIX}0");
        let script = tap(script, "map_chart", the_view_is("MapViewLocal"))
            .step("map sandbox: pick the wreck's blip")
            .on_enter(|world: &mut World| pick_the_blip(world, "JOB-1"))
            .until(and(
                and(
                    the_detail_reads(&["JOB-1", "Target", "Drifting spar"]),
                    the_well_settles(WellSourceType::Render),
                ),
                frames(SETTLE_FRAMES),
            ))
            .diagnose(|world| format!("{:?}", texts_under(world, MAP_PANEL_BODY)))
            .deadline(BEAT_SECS)
            .add()
            .step("map sandbox: check the wreck's job head")
            .on_enter({
                let open_row = open_row.clone();
                move |world: &mut World| {
                    assert_the_detail(
                        world,
                        "the wreck a held recovery marks",
                        &[
                            "JOB-1",
                            "RECOVER",
                            "Assigned",
                            "Target",
                            "Drifting spar",
                            "NEUTRAL",
                            "Distance",
                            "Bearing",
                            "Reward",
                            "420",
                            "Hand in at",
                            "SHOP",
                            "OPEN IN",
                        ],
                        false,
                    );
                    let shown = texts_under(world, MAP_PANEL_BODY);
                    assert!(
                        !shown.iter().any(|text| text == "Objective"),
                        "map_sectors_sandbox: the Objective fact row is gone: {shown:?}"
                    );
                    assert_eq!(
                        rows_opening_with(&shown, "JOB-"),
                        vec!["JOB-1"],
                        "map_sectors_sandbox: one Open in row per job: {shown:?}"
                    );
                    // The row's title is wider than its cell: it ends in the
                    // ellipsis, cut from the whole title, not mid-glyph.
                    let whole =
                        format!("JOB-1  Recover {RECOVER_COUNT} Hull plate from Drifting spar");
                    assert!(
                        shown.iter().any(|text| text
                            .strip_suffix("...")
                            .is_some_and(
                                |kept| kept.len() > "JOB-1  ".len() && whole.starts_with(kept)
                            )),
                        "map_sectors_sandbox: the Open in title {whole:?} ends in '...': \
                         {shown:?}"
                    );
                    assert!(stands(world, &open_row));
                    assert_the_well(world, "the wreck", WellSourceType::Render, Some(WRECK_ID));
                    info!(
                        "map_sectors_sandbox: PASS the wreck's blip reads JOB-1, its head names \
                         the recovery, the wreck stands in its Target row, one Open in row links \
                         the job, its title cut to its cell with '...'"
                    );
                }
            })
            .until(frames(1))
            .add();
        let script = shoot_both(
            script,
            "mapjobs-wreck-phosphor.png",
            "mapjobs-wreck-hardware.png",
        )
        .click_named(
            "map sandbox: Open in's Jobs on the recovery",
            &open_row,
            and(
                when({
                    let assigned = assigned.clone();
                    move |world| {
                        world
                            .get_resource::<InterfacePaneType>()
                            .is_some_and(|pane| *pane == InterfacePaneType::Jobs)
                            && lit(world, &assigned)
                    }
                }),
                frames(SETTLE_FRAMES),
            ),
            BEAT_SECS,
        )
        .step("map sandbox: check the Jobs pick")
        .on_enter(move |world: &mut World| {
            let row = texts_under(world, &assigned);
            assert!(
                row.iter()
                    .any(|text| text.starts_with("JOB-1  ") && text.contains("Drifting spar")),
                "map_sectors_sandbox: the lit Assigned row is the recovery, by its code: {row:?}"
            );
            let detail = texts_under(world, JOBS_DETAIL);
            assert!(
                detail.iter().any(|text| text == "JOB-1"),
                "map_sectors_sandbox: the Jobs detail head reads JOB-1: {detail:?}"
            );
            info!(
                "map_sectors_sandbox: PASS Open in's Jobs opens the Jobs page with the recovery \
                 picked, its row and its head reading JOB-1"
            );
        })
        .until(frames(1))
        .add();
        let script = shoot_both(
            script,
            "mapjobs-jobs-phosphor.png",
            "mapjobs-jobs-hardware.png",
        )
        .click_named(
            "map sandbox: Show on map from the recovery",
            JOB_SHOW_ON_MAP,
            and(
                and(
                    the_view_is("MapViewSectors"),
                    when({
                        let lit_row = lit_row.clone();
                        move |world| lit(world, &lit_row)
                    }),
                ),
                frames(SETTLE_FRAMES),
            ),
            BEAT_SECS,
        )
        .step("map sandbox: check the lit row")
        .on_enter(move |world: &mut World| {
            let shown = texts_under(world, MAP_PANEL_BODY);
            assert!(
                shown.iter().any(|text| text == "0, 0, 0"),
                "map_sectors_sandbox: Show on map opens SHOP's job mark: {shown:?}"
            );
            let row = texts_under(world, &lit_row);
            assert!(
                row.iter().any(|text| text.starts_with("JOB-1  ")),
                "map_sectors_sandbox: the lit row is the recovery's: {row:?}"
            );
            let others: Vec<String> = (1..3)
                .map(|row| format!("{MAP_MARK_JOB_PREFIX}{row}"))
                .filter(|row| lit(world, row))
                .collect();
            assert!(
                others.is_empty(),
                "map_sectors_sandbox: only the recovery's row is lit: {others:?}"
            );
            info!(
                "map_sectors_sandbox: PASS Show on map opens Sectors on SHOP's job mark with the \
                 recovery's row lit"
            );
        })
        .until(frames(1))
        .add();
        shoot_both(
            script,
            "mapjobs-showonmap-phosphor.png",
            "mapjobs-showonmap-hardware.png",
        )
    }
}
