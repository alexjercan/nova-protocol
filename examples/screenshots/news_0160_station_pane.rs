//! news_0160_station_pane: the v0.16.0 news still of a station's deals, now
//! the Ships pane under For hire, docked at the starting station of a seeded
//! Ally civilization, just after a hire (`news-0160-station-pane.png`).
//!
//! The world starts the way the Create World modal starts it, on
//! [`WORLD_SEED`] as `industrial`, with no save folder, and the start docks
//! the tug at its starting station. The walk stays there: on this seed it
//! is a Refit station that sells [`SALES`] hull, hires out [`HIRES`]
//! escorts or more, and belongs to a civilization the seed drew Ally with no
//! record of the player's yet, so its stance is the seed's alone. No other
//! seeded Ally station that hires two escorts stood round the origin on
//! seeds 1 to 40, and no starting station on those seeds parks more than one
//! hull for sale: the tug holds the port it keeps free. The seed is pinned
//! for that station; a seed that gives it up stops the run, naming what it
//! saw.
//!
//! DISCLOSED FIXTURE STATE: once docked, the player's balance is set to
//! [`FIXTURE_CREDITS`], as `system_station_hire` sets it, so the hire and
//! every price on the pane are affordable.
//!
//! The walk opens the interface with the real key, selects the Ships tab,
//! filters For hire, picks the first escort's row and clicks its Hire. The
//! shot follows the hire: the station's hull for sale and its next worker
//! in the table, and the picked offer's Buy in the detail. Before the shot
//! it asserts the hired escort flies STBD in the fleet, and that the rows
//! and the Buy stand inside their panels.
//!
//! The old pane's Buy station, hull cards and fleet slot boxes are gone:
//! Buy station is on the Stations pane, and the fleet slots no longer
//! draw, so the still no longer shows or checks them.
//!
//! Two run modes, both under the autopilot (`NOVA_AUTOPILOT`):
//! - `NOVA_AUTOPILOT=1` alone: the smoke path - the whole walk with its
//!   asserts, capturing nothing.
//! - `NOVA_AUTOPILOT=1 NOVA_CAPTURE=1`: also write the PNG, staged under
//!   `NOVA_CAPTURE_DIR`.
//!
//! ```text
//! NOVA_CAPTURE_DIR=target/news-0160-shots NOVA_AUTOPILOT=1 NOVA_CAPTURE=1 \
//!   cargo run --example news_0160_station_pane --features debug
//! ```

#[path = "../playable/shared/open_world_stage.rs"]
mod open_world_stage;

use std::sync::Arc;

use bevy::{ecs::system::RunSystemOnce, prelude::*};
use clap::Parser;
use nova_protocol::{
    nova_debug::harness::{AutopilotPlugin, Predicate},
    nova_interface::{
        pane::InterfacePaneType,
        ships::prelude::{
            ShipKeyType, ShipsRuntime, SHIPS_BUY, SHIPS_DETAIL, SHIPS_HIRE, SHIPS_JOB_PREFIX,
            SHIPS_ROW_PREFIX,
        },
    },
    prelude::*,
};
use open_world_stage::{body_by_id, the_player, window_settled};

#[derive(Parser)]
#[command(name = "news_0160_station_pane")]
#[command(version = "1.0.0")]
#[command(
    about = "Capture the v0.16.0 station deals on the Ships pane at a seeded Ally Refit station, \
             just after a hire",
    long_about = None
)]
struct Cli {
    /// The world seed. Another seed must still start the tug at a seeded
    /// Ally Refit station that sells one hull and hires out two escorts.
    #[arg(long, default_value_t = WORLD_SEED)]
    seed: u32,
}

/// The seed the figure plays.
const WORLD_SEED: u32 = 23;

/// The start role the walk flies.
const ROLE: &str = "industrial";

/// Hulls for sale the station must park: the figure shows one row.
const SALES: usize = 1;

/// Workers for hire the station must offer: the hire takes the first, and
/// the list only shows while one is left.
const HIRES: usize = 2;

/// Disclosed fixture state: the player's balance once docked.
const FIXTURE_CREDITS: u32 = 1_000_000;

/// The Ships table's panel, which holds the rows.
const SHIPS_TABLE_PANEL: &str = "ShipsTablePanel";

/// The still this producer writes.
const SHOT_FILE: &str = "news-0160-station-pane.png";

/// Real seconds the world gets to start, stream and dock the tug on a
/// software rasterizer.
const SETUP_SECS: f32 = 600.0;

/// Real seconds a beat gets.
const BEAT_SECS: f32 = 60.0;

/// Frames the pane gets to draw its lists and hull views before the hire.
const PANE_FRAMES: u32 = 10;

/// Real seconds a frame capture gets on a software rasterizer.
const SHOT_SECS: f32 = 120.0;

fn main() -> bevy::app::AppExit {
    let cli = Cli::parse();
    open_world_stage::isolate_the_profile(env!("CARGO_CRATE_NAME"));

    let mut app = editor_app(true, None);
    app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
        bevy::ecs::error::panic,
    ));
    app.add_plugins(open_world_stage::OpenWorldStartPlugin {
        seed: cli.seed,
        role: ROLE.to_string(),
    });
    app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
    app.add_systems(Startup, (force_capture_resolution, hide_dev_overlays));
    app.add_systems(
        Update,
        open_world_stage::hold_the_walk_clock.run_if(in_state(GameStates::Playing)),
    );
    app.add_plugins(script());
    app.run()
}

/// The starting station, once the window is in, the start docked the tug
/// there and its hulls are parked.
#[derive(Resource)]
struct Docked(Entity);

/// The escort the walk hires, and the offers the still shows after it.
#[derive(Resource, Clone, Debug)]
struct Hired {
    /// The escort the walk hires.
    worker: Entity,
    /// Its ship name, its row's name after [`SHIPS_ROW_PREFIX`].
    name: String,
    /// The next worker for hire's ship name.
    next: String,
    /// The hull for sale's name.
    sale: String,
}

fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
    Arc::new(check)
}

/// The one player ship, if exactly one stands.
fn player(world: &World) -> Option<Entity> {
    let mut players = world.try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?;
    let mut players = players.iter(world);
    let player = players.next()?;
    players.next().is_none().then_some(player)
}

/// The docked starting station.
fn station(world: &World) -> Entity {
    world
        .get_resource::<Docked>()
        .expect("station pane: docked at the starting station")
        .0
}

/// The starting station, once it stands.
fn start_station(world: &mut World) -> Option<Entity> {
    let id = world.get_resource::<OpenWorldSession>()?.start.id.clone();
    body_by_id(world, &id)
}

/// Record the starting station once the window is in, the tug is docked
/// and the station's hulls are parked.
fn record_the_dock(world: &mut World) {
    if world.contains_resource::<Docked>() {
        return;
    }
    let docked = the_player(world).is_some_and(|player| world.get::<DockedShip>(player).is_some());
    let Some(station) = start_station(world) else {
        return;
    };
    if docked && world.get::<PendingParkedHulls>(station).is_none() && window_settled(world) {
        world.insert_resource(Docked(station));
    }
}

/// Disclosed fixture state: [`FIXTURE_CREDITS`] in the player's balance.
fn set_the_balance(world: &mut World) {
    let player = player(world).expect("station pane: one player ship");
    world
        .get_mut::<ShipCredits>(player)
        .expect("station pane: the player has a balance")
        .0 = FIXTURE_CREDITS;
    info!("station pane: fixture sets the balance to {FIXTURE_CREDITS} cr");
}

/// The hulls for sale `station` parks.
fn for_sale(world: &World, station: Entity) -> Vec<Entity> {
    world
        .get::<ParkedHulls>(station)
        .map_or_else(Vec::new, |parked| {
            parked
                .iter()
                .filter(|hull| world.get::<ParkedHullType>(*hull) == Some(&ParkedHullType::Sale))
                .collect()
        })
}

/// The workers `station` hires out.
fn for_hire(world: &mut World, station: Entity) -> Vec<Entity> {
    world
        .run_system_once(move |workers: StationWorkersOnOffer| workers.of(station))
        .expect("station pane: the hire list reads the world")
}

/// Assert the docked station is the figure's subject before the hire, and
/// name the escort the walk hires and the offers the still shows.
fn assert_the_station(world: &mut World) {
    let station = station(world);
    let civ = world
        .get::<TraderMarket>(station)
        .expect("station pane: the station prices goods")
        .civilization;
    assert_eq!(
        seeded_stance(&civ),
        StanceType::Ally,
        "station pane: '{}' is not seeded Ally",
        civ.name()
    );
    assert!(
        world
            .resource::<CivilizationStances>()
            .record(&civ)
            .is_none(),
        "station pane: the player moved '{}' before the shot",
        civ.name()
    );
    let sale = for_sale(world, station);
    let hires = for_hire(world, station);
    assert_eq!(
        sale.len(),
        SALES,
        "station pane: {} hull(s) for sale, not {SALES}",
        sale.len()
    );
    assert!(
        hires.len() >= HIRES,
        "station pane: {} worker(s) for hire, not {HIRES}",
        hires.len()
    );
    let name_of = |entity: Entity| {
        world
            .get::<Name>(entity)
            .expect("station pane: an offer is named")
            .to_string()
    };
    let name = name_of(hires[0]);
    let next = name_of(hires[1]);
    let sale_name = name_of(sale[0]);
    info!(
        "station pane: '{}' of seeded Ally '{}', {} hull(s) for sale, {} worker(s) for hire; \
         hiring '{name}'",
        world
            .get::<Name>(station)
            .map_or_else(String::new, ToString::to_string),
        civ.name(),
        sale.len(),
        hires.len()
    );
    world.insert_resource(Hired {
        worker: hires[0],
        name,
        next,
        sale: sale_name,
    });
}

/// The fleet's escorts, side and name.
fn fleet(world: &World) -> Vec<(&'static str, String)> {
    let Some(player) = player(world) else {
        return Vec::new();
    };
    world
        .try_query_filtered::<(&AIFollow, &Name), With<PlayerFleetMarker>>()
        .map(|mut fleet| {
            fleet
                .iter(world)
                .filter(|(follow, _)| follow.leader == player)
                .map(|(follow, name)| (fleet_side_label(follow.side), name.to_string()))
                .collect()
        })
        .unwrap_or_default()
}

/// The name of the Ships table row of the ship named `name`.
fn ship_row(name: &str) -> String {
    format!("{SHIPS_ROW_PREFIX}{name}")
}

/// Whether the node `name` lays out inside the panel named `panel`.
fn in_the_panel(world: &World, name: &str, panel: &str) -> bool {
    match (ui_node_rect(world, name), ui_node_rect(world, panel)) {
        (Some(node), Some(panel)) => node.min.y >= panel.min.y && node.max.y <= panel.max.y,
        _ => false,
    }
}

/// What the frame must show after the hire: the escort flies STBD, its row
/// left For hire, the sale hull's and the next worker's rows stand inside
/// the table panel, and the picked offer's Buy inside the detail.
fn the_pane_reads(world: &World) -> Result<(), String> {
    let hired = world.get_resource::<Hired>().ok_or("no hire recorded")?;
    let fleet = fleet(world);
    if fleet != [("STBD", hired.name.clone())] {
        return Err(format!("the fleet is {fleet:?}"));
    }
    if ui_node_rect(world, &ship_row(&hired.name)).is_some() {
        return Err(format!("'{}' still shows For hire", hired.name));
    }
    for name in [ship_row(&hired.sale), ship_row(&hired.next)] {
        if !in_the_panel(world, &name, SHIPS_TABLE_PANEL) {
            return Err(format!("'{name}' is not inside the Ships table panel"));
        }
    }
    if !in_the_panel(world, SHIPS_BUY, SHIPS_DETAIL) {
        return Err(format!("'{SHIPS_BUY}' is not inside the Ships detail"));
    }
    Ok(())
}

/// The Ships pane has the escort the walk hires picked, and drew its Hire.
fn the_escort_is_picked(world: &World) -> bool {
    let Some(hired) = world.get_resource::<Hired>() else {
        return false;
    };
    world
        .get_resource::<ShipsRuntime>()
        .is_some_and(|runtime| runtime.picked == Some(ShipKeyType::Ship(hired.worker)))
        && ui_node_rect(world, SHIPS_HIRE).is_some()
}

/// The Ships table shows the row of the escort the walk hires.
fn the_escort_row_shows(world: &World) -> bool {
    world
        .get_resource::<Hired>()
        .is_some_and(|hired| ui_node_rect(world, &ship_row(&hired.name)).is_some())
}

/// The interface is open on `pane`.
fn the_interface_shows(pane: InterfacePaneType) -> Arc<Predicate> {
    when(move |world| {
        world
            .get_resource::<State<PauseStates>>()
            .is_some_and(|pause| *pause.get() == PauseStates::Interface)
            && world.get_resource::<InterfacePaneType>() == Some(&pane)
    })
}

/// The walk: wait at the starting station, open the Ships tab on For hire,
/// pick the escort, hire and shoot the pane.
fn script() -> AutopilotPlugin<GameStates> {
    AutopilotPlugin::<GameStates>::new()
        .step("station pane: the window streams in and the start docks")
        // `window_settled` reads through a query state and needs the world
        // mutably, which a predicate never has, so each frame records it.
        .each(|world: &mut World, _, _| record_the_dock(world))
        .until(when(|world| world.contains_resource::<Docked>()))
        .deadline(SETUP_SECS)
        .add()
        .step("station pane: check the station")
        .on_enter(|world: &mut World| {
            hide_status_bar(world);
            set_the_balance(world);
            assert_the_station(world);
        })
        .add()
        .step("station pane: press the interface key")
        .on_enter(press_action("interface_toggle"))
        .until(frames(1))
        .add()
        .step("station pane: let the interface key up")
        .on_enter(release_action("interface_toggle"))
        .until(when(|world| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == PauseStates::Interface)
        }))
        .deadline(BEAT_SECS)
        .add()
        .click_named(
            "station pane: open the Ships tab",
            "InterfaceTabShips",
            and(
                the_interface_shows(InterfacePaneType::Ships),
                ui_node_present(format!("{SHIPS_JOB_PREFIX}For hire")),
            ),
            BEAT_SECS,
        )
        .click_named(
            "station pane: filter For hire",
            &format!("{SHIPS_JOB_PREFIX}For hire"),
            when(the_escort_row_shows),
            BEAT_SECS,
        )
        // The escort's name is the world's, not known when the script is
        // built, so the walk picks its row as a click on it does.
        .step("station pane: pick the first escort")
        .on_enter(|world: &mut World| {
            let worker = world.resource::<Hired>().worker;
            world.resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(worker));
        })
        .until(when(the_escort_is_picked))
        .deadline(BEAT_SECS)
        .add()
        .step("station pane: settle the table and the detail")
        .until(frames(PANE_FRAMES))
        .add()
        .click_named(
            "station pane: hire the first escort",
            SHIPS_HIRE,
            when(|world| the_pane_reads(world).is_ok()),
            BEAT_SECS,
        )
        .step("station pane: shoot the pane")
        .on_enter(|world: &mut World| {
            if let Err(why) = the_pane_reads(world) {
                panic!("station pane: {why}");
            }
            shoot(world, SHOT_FILE);
        })
        .until(shot_written(SHOT_FILE))
        .deadline(SHOT_SECS)
        .add()
}
