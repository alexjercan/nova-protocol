//! shipyard_sandbox: dock at a station whose hulls for sale wait at sale spots
//! beside it, with the ship you flew before a buy docked at its port, still
//! yours.
//!
//! Boots the shipped app and starts New Game on a pinned seed as the
//! scavenger, as the Create World modal does, but without a save folder. When
//! the origin's window has streamed in, it picks the nearest generated
//! station that is living, not on the Enemy side, offers Refit, sells hulls
//! and has escorts for hire, waits for its hulls to park, and berths the
//! player at a free port until the dock takes. Then the fixture lands, once:
//!
//! - the player holds [`PLAYER_CREDITS`] and [`HELD_COUNT`] more
//!   [`HELD_ITEM`] in its hold;
//! - the first hull for sale is bought through [`HullBuyCommand`], the
//!   message the Station tab's Buy button writes;
//! - the player flies the bought hull from its sale spot, undocked, and the
//!   old ship stays docked at the port the player held, still the player's,
//!   with the hold it had;
//! - the bought hull is berthed and docked at a free port, as the player
//!   flying back would dock it.
//!
//! From there it is yours. Nothing ends the run.
//!
//! What to try:
//!
//! 1. open the interface (`TAB`), Station tab: **Ships for sale** shows a
//!    card per parked hull, each with the hull's own model turning, its name
//!    and length, and its price beside Info and Buy; after a buy, **Your
//!    ships** lists above it the old ship's card with Board and no price;
//! 2. Inventory tab: the old ship's hold lists as storage while you are
//!    docked;
//! 3. buy another hull at its full price: you fly it from its sale spot and
//!    the hull you flew stays docked, still yours; or Board the old ship for
//!    free: you take its helm at its port and the hull you flew parks at
//!    yours;
//! 4. Station tab, **Escorts for hire**: a card per escort, the same way;
//!    each escort coasts beside the station, undocked and Neutral; Hire one
//!    and it joins your fleet and follows you;
//! 5. Info on any card: the hull in the Ship view, read-only; right-drag
//!    turns it, the wheel zooms, a click selects a section; Close goes back
//!    to the Station tab;
//! 6. undock (`D`) and fly clear: your ships stay docked and inert, the
//!    hulls for sale wait at their spots above and below the station.
//!
//! ```text
//! nix develop --command cargo run --example shipyard_sandbox --features debug
//! ```
//!
//! The diagnostics (`F3`) mark every docking port of the station, coloured
//! and labelled by what holds it: free (green), the player (cyan), a ship the
//! player owns (violet), anything else (red). A line runs from each held port
//! to the hull on it, and a ring marks each owned ship. Each hull for sale
//! gets a yellow ring at its spot (red if it docked) and a line from the
//! station, labelled with its price and distance; each escort for hire a
//! green ring (red if it docked), the same way. The panel counts the ports,
//! the owned and free ones, the hulls for sale against the sale count, and
//! the escorts for hire and hired. `Shift+F3` lists each port's holder, each
//! hull's price, default keys and hold, each escort's price, distance,
//! coasting or DOCKED and side, and the hired escorts.
//!
//! Under `NOVA_AUTOPILOT=1` a smoke walk waits for the fixture,
//! checks the buy charged the full price, the station holds one hull for
//! sale per port but [`STATION_PORT_SURPLUS`], less the one bought, each
//! undocked at its spot, the old ship docked, owned, and escorts for hire
//! coast undocked, and shoots
//! `shipyard-sandbox.png` and the Station tab's cards as
//! `shipyard-sandbox-cards.png`, then again as
//! `shipyard-sandbox-cards-turned.png` once the hulls have turned. It then
//! opens Info on the first parked hull (the old ship, owned, after the
//! buy), checks no refit control shows,
//! selects another section and closes, shooting `shipyard-sandbox-info.png`,
//! `shipyard-sandbox-info-section.png` and
//! `shipyard-sandbox-info-closed.png`, and checks the Ship tab shows the
//! player ship with its Catalogue again (`shipyard-sandbox-ship-after-info.png`).
//! Last it Boards the old ship from its card: the credits do not move, the
//! player flies the old ship again and the bought hull parks, owned. It
//! shoots the old ship's card before (`shipyard-sandbox-board-before.png`)
//! and the bought hull's card after (`shipyard-sandbox-board-after.png`),
//! all with `NOVA_CAPTURE=1`.
//! Unset, no walk and no deadline run.

#[path = "shared/open_world_stage.rs"]
mod open_world_stage;

use std::collections::HashMap;

use avian3d::prelude::ComputedCenterOfMass;
use bevy::prelude::*;
use clap::Parser;
use diagnostics::{palette, DiagnosticsGizmos, DiagnosticsPanel, DiagnosticsSystems};
use nova_input::prelude::InputSource;
use nova_protocol::{
    nova_debug::diagnostics,
    nova_interface::{
        pane::InterfacePaneType,
        ship::{ShipRuntime, ShipViewSubject},
        station::{HullBuyCommand, HULL_INFO_CLOSE},
    },
    prelude::*,
};
use open_world_stage::{advance_station_dock, the_player, OpenWorldStartPlugin, StationDock};

#[derive(Parser)]
#[command(name = "shipyard_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Dock at a generated station whose hulls for sale wait beside it, with your old ship \
             docked at its port to board for free",
    long_about = None
)]
struct Cli;

/// The world seed: `system_station_buy`'s, whose window around the
/// origin holds a living Neutral station that sells hulls.
const SANDBOX_SEED: u32 = 10;
/// The start role the player flies.
const SANDBOX_ROLE: &str = "scavenger";
/// The player's balance once docked: past any hull's price.
const PLAYER_CREDITS: u32 = 1_000_000;
/// The cargo the fixture adds to the hold, so the old ship parks with some.
const HELD_ITEM: &str = "SectionPanel";
const HELD_COUNT: u32 = 2;
/// The radius of a port's marker, world units.
const PORT_MARK: f32 = 0.6;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    open_world_stage::isolate_the_profile(env!("CARGO_CRATE_NAME"));

    let mut app = nova_protocol::prelude::editor_app(true, None);
    app.add_plugins(OpenWorldStartPlugin {
        seed: SANDBOX_SEED,
        role: SANDBOX_ROLE.into(),
    });
    app.init_resource::<Sandbox>();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "A shipyard station: hulls for sale wait beside it, escorts for hire coast beside it.",
    ));
    app.add_systems(
        Update,
        drive_the_sandbox.run_if(in_state(GameStates::Playing)),
    );
    app.add_systems(
        PostUpdate,
        draw_the_shipyard
            .in_set(DiagnosticsSystems)
            .after(TransformSystems::Propagate)
            .run_if(in_state(GameStates::Playing)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Update, open_world_stage::hold_the_walk_clock);
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
    }
    app.add_plugins(smoke::script());

    app.run()
}

/// Where the sandbox's setup stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SandboxPhaseType {
    /// Streaming in and docking at the station.
    #[default]
    Docking,
    /// Docked; the buy is asked for.
    Buying,
    /// The player takes the bought hull at its spot and the old ship docks.
    Bought,
    /// The bought hull is berthed and docked at a free port.
    Returning,
    /// The player is docked in the bought hull. The run is the player's.
    Ready,
}

/// The sandbox's setup.
#[derive(Resource, Default, Debug)]
struct Sandbox {
    phase: SandboxPhaseType,
    dock: StationDock,
    /// The bought hull's price, as the buy plans it.
    price_cr: Option<u32>,
}

/// The chosen station, once it stands.
fn chosen_station(world: &mut World) -> Option<Entity> {
    let chosen = world.resource::<Sandbox>().dock.station.clone()?;
    open_world_stage::body_by_id(world, &chosen.id)
}

/// The hulls `station` lists of terms `hire` or not, in park order: the
/// escorts for hire coasting beside it, or the hulls for sale at their spots
/// and the player's own ships docked at its ports.
fn listed_hulls(world: &World, station: Entity, hire: bool) -> Vec<Entity> {
    world
        .get::<ParkedHulls>(station)
        .map_or_else(Vec::new, |parked| parked.iter().collect())
        .into_iter()
        .filter(|hull| {
            matches!(
                world.get::<ParkedHullType>(*hull),
                Some(ParkedHullType::Hire { .. })
            ) == hire
        })
        .collect()
}

/// The hulls of `station` for sale or owned, in park order: the Station
/// tab's hull cards, in card order.
fn parked_hulls(world: &World, station: Entity) -> Vec<Entity> {
    listed_hulls(world, station, false)
}

/// Every ship the player owns at `station` is docked, and no hull for sale
/// is.
fn hulls_in_place(world: &World, station: Entity) -> bool {
    parked_hulls(world, station).iter().all(|hull| {
        world.get::<DockedShip>(*hull).is_some()
            == (world.get::<ParkedHullType>(*hull) == Some(&ParkedHullType::Owned))
    })
}

/// Advance the setup one phase at a time.
fn drive_the_sandbox(world: &mut World) {
    let phase = world.resource::<Sandbox>().phase;
    match phase {
        SandboxPhaseType::Docking => {
            let mut dock = std::mem::take(&mut world.resource_mut::<Sandbox>().dock);
            let docked = advance_station_dock(
                world,
                &mut dock,
                "living, non-Enemy station with Refit that sells hulls and hires escorts",
                |station| {
                    station.offers_service(StationServiceType::Refit)
                        && station.not_enemy()
                        && station.sells_hulls
                        && station.hires_escorts
                },
            );
            world.resource_mut::<Sandbox>().dock = dock;
            if let Some((player, _)) = docked {
                let items = world.resource::<GameItems>().clone();
                if let Some(mut hold) = world.get_mut::<ShipInventory>(player) {
                    hold.add(&items, &HELD_ITEM.into(), HELD_COUNT);
                }
                if let Some(mut credits) = world.get_mut::<ShipCredits>(player) {
                    credits.0 = PLAYER_CREDITS;
                }
                info!(
                    "shipyard sandbox: docked; the player holds {PLAYER_CREDITS} cr and \
                     {HELD_COUNT} more {HELD_ITEM}"
                );
                world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Buying;
            }
        }
        SandboxPhaseType::Buying => {
            let (Some(player), Some(station)) = (the_player(world), chosen_station(world)) else {
                return;
            };
            let Some(hull) = parked_hulls(world, station)
                .into_iter()
                .find(|hull| world.get::<ParkedHullType>(*hull) == Some(&ParkedHullType::Sale))
            else {
                panic!("shipyard sandbox: the station parks no hull for sale");
            };
            assert!(
                world.get::<DockedShip>(player).is_some(),
                "shipyard sandbox: the player is docked"
            );
            let price_cr = world.get::<ShipDesignSections>(hull).map(|design| {
                let price = hull_price_cr(
                    world.resource::<GameItems>(),
                    design.0.iter().map(|section| &section.config.base.build),
                );
                u32::try_from(price).expect("shipyard sandbox: the price fits")
            });
            info!(
                "shipyard sandbox: buying '{}' for {price_cr:?} cr",
                world.get::<Name>(hull).map_or("?", Name::as_str)
            );
            world.write_message(HullBuyCommand { hull });
            let mut sandbox = world.resource_mut::<Sandbox>();
            sandbox.price_cr = price_cr;
            sandbox.phase = SandboxPhaseType::Bought;
        }
        SandboxPhaseType::Bought => {
            let (Some(player), Some(station)) = (the_player(world), chosen_station(world)) else {
                return;
            };
            let parked_old = parked_hulls(world, station)
                .iter()
                .any(|hull| world.get::<OwnedShipMarker>(*hull).is_some());
            if world.get::<DockedShip>(player).is_none()
                && parked_old
                && hulls_in_place(world, station)
            {
                info!(
                    "shipyard sandbox: the player flies the bought hull from its spot, the old \
                     ship docked; docking it at a free port"
                );
                world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Returning;
            }
        }
        SandboxPhaseType::Returning => {
            let (Some(player), Some(station)) = (the_player(world), chosen_station(world)) else {
                return;
            };
            if world.get::<DockedShip>(player).is_some() {
                world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Ready;
                info!(
                    "shipyard sandbox: the bought hull is docked and the old ship parked; the run \
                     is yours"
                );
            } else {
                open_world_stage::berth_and_dock(world, player, station);
            }
        }
        SandboxPhaseType::Ready => {}
    }
}

/// A ship's live anchor: its transform about its centre of mass.
fn anchor(transform: &GlobalTransform, com: Option<&ComputedCenterOfMass>) -> Vec3 {
    let transform = transform.compute_transform();
    live_structure_anchor(&transform, com)
}

/// The default keys of a hull's design, as the buy binds them: each weapon
/// and emitter by section id.
fn default_keys(
    design: &SpaceshipDesign,
    designs: &GameShipDesigns,
    sections: &GameSections,
) -> String {
    let (resolved, errors) = resolve_ship_design(&design.0, designs, sections);
    if !errors.is_empty() {
        return format!("unresolved: {errors:?}");
    }
    let keys: Vec<String> = start_role_bindings(&resolved)
        .into_iter()
        .map(|(section, sources)| {
            let first = sources
                .first()
                .map_or_else(|| "none".to_string(), InputSource::label);
            format!("{section} {first}")
        })
        .collect();
    if keys.is_empty() {
        "no weapons".to_string()
    } else {
        keys.join(", ")
    }
}

/// What holds a station port, for its colour and label.
enum PortHolderType {
    Free,
    Player,
    Owned(String),
    Other(String),
}

/// Every port of the chosen station by what holds it, the line from each
/// held port to its hull, a ring where each owned ship and each hull for
/// sale sits, and the panel rows that count them.
#[expect(
    clippy::too_many_arguments,
    reason = "one overlay reading the station, its ports, its connections, its parked hulls and \
              the catalogs that price and bind them"
)]
#[expect(
    clippy::type_complexity,
    reason = "the parked hull's pose, design and hold"
)]
fn draw_the_shipyard(
    mut gizmos: Gizmos<DiagnosticsGizmos>,
    mut panel: ResMut<DiagnosticsPanel>,
    mut keys: Local<HashMap<Entity, String>>,
    sandbox: Res<Sandbox>,
    items: Res<GameItems>,
    designs: Res<GameShipDesigns>,
    sections: Res<GameSections>,
    q_station: Query<(Entity, &GeneratedBodyId, &Children, Option<&ParkedHulls>)>,
    q_ports: Query<(&GlobalTransform, &EntityId, Option<&DockedPort>), With<DockingSectionMarker>>,
    q_connections: Query<&DockingConnection>,
    q_ships: Query<(
        &Name,
        &GlobalTransform,
        Option<&ComputedCenterOfMass>,
        Option<&HullRadius>,
        Option<&ParkedHullType>,
        Option<&ShipDesignSections>,
        Option<&ShipInventory>,
        Option<&SpaceshipDesign>,
        Has<PlayerSpaceshipMarker>,
        Option<&DockedShip>,
    )>,
    q_sides: Query<Option<&Allegiance>>,
    q_fleet: Query<&Name, With<PlayerFleetMarker>>,
    q_player: Query<Has<DockedShip>, With<PlayerSpaceshipMarker>>,
) {
    if sandbox.phase != SandboxPhaseType::Ready {
        panel.line(format!("setup: {:?}", sandbox.phase));
    }
    let Some(chosen) = sandbox.dock.station.as_ref() else {
        return;
    };
    let Some((station, _, children, parked)) =
        q_station.iter().find(|(_, id, ..)| **id == chosen.id)
    else {
        return;
    };
    let listed: Vec<Entity> = parked.map_or_else(Vec::new, |parked| parked.iter().collect());
    keys.retain(|hull, _| listed.contains(hull));
    let (hires, parked): (Vec<Entity>, Vec<Entity>) = listed.into_iter().partition(|hull| {
        q_ships.get(*hull).is_ok_and(|(.., terms, _, _, _, _, _)| {
            matches!(terms, Some(ParkedHullType::Hire { .. }))
        })
    });

    let mut ports = 0usize;
    let mut held = 0;
    for port in children.iter() {
        let Ok((at, id, docked)) = q_ports.get(port) else {
            continue;
        };
        ports += 1;
        let at = at.translation();
        let holder = docked
            .and_then(|docked| q_connections.get(docked.0).ok())
            .map(|connection| {
                let ship = if connection.first_ship == station {
                    connection.second_ship
                } else {
                    connection.first_ship
                };
                (ship, connection)
            });
        let state = match holder {
            None => PortHolderType::Free,
            Some((ship, _)) => {
                held += 1;
                match q_ships.get(ship) {
                    Ok((name, ship_at, com, .., terms, _, _, _, player, _)) => {
                        let name = name.to_string();
                        gizmos.line(at, anchor(ship_at, com), palette::MUTED);
                        match (player, terms) {
                            (true, _) => PortHolderType::Player,
                            (false, Some(ParkedHullType::Owned)) => PortHolderType::Owned(name),
                            (false, _) => PortHolderType::Other(name),
                        }
                    }
                    Err(_) => PortHolderType::Other(format!("{ship:?}")),
                }
            }
        };
        let (color, label) = match &state {
            PortHolderType::Free => (palette::OK, "free".to_string()),
            PortHolderType::Player => (palette::VELOCITY, "you".to_string()),
            PortHolderType::Owned(_) => (palette::ZONE, "yours".to_string()),
            PortHolderType::Other(name) => (palette::ALERT, name.clone()),
        };
        diagnostics::sphere(&mut gizmos, at, PORT_MARK, color);
        panel.label_tinted(at, label, color);
        let holder = match &state {
            PortHolderType::Free => "free".to_string(),
            PortHolderType::Player => "you".to_string(),
            PortHolderType::Owned(name) => format!("yours, {name}"),
            PortHolderType::Other(name) => name.clone(),
        };
        panel.detail(format!("port {}: {holder}", id.0));
    }

    let sales = parked
        .iter()
        .filter(|hull| {
            q_ships
                .get(**hull)
                .is_ok_and(|(.., terms, _, _, _, _, _)| terms == Some(&ParkedHullType::Sale))
        })
        .count();
    panel.line(format!(
        "ports {ports}: {} owned, {} free; {sales} for sale",
        parked.len() - sales,
        ports.saturating_sub(held),
    ));
    panel.detail(format!(
        "for sale {sales} of ports less {STATION_PORT_SURPLUS} ({}), connections held {held}",
        ports.saturating_sub(STATION_PORT_SURPLUS),
    ));

    let Ok((_, station_at, station_com, ..)) = q_ships.get(station) else {
        return;
    };
    let station_centre = anchor(station_at, station_com);
    for hull in &parked {
        let Ok((name, at, com, radius, terms, design, hold, source, _, docked)) =
            q_ships.get(*hull)
        else {
            continue;
        };
        let centre = anchor(at, com);
        let color = match terms {
            Some(ParkedHullType::Owned) => palette::ZONE,
            _ => palette::TARGET,
        };
        // An owned ship docks; a hull for sale waits at its spot.
        let in_place = docked.is_some() == (terms == Some(&ParkedHullType::Owned));
        let color = if in_place { color } else { palette::ALERT };
        let up = at.rotation() * Vec3::Y;
        diagnostics::ring(&mut gizmos, centre, up, radius.map_or(2.0, |r| r.0), color);
        let price = design.map_or(0, |design| {
            hull_price_cr(
                &items,
                design.0.iter().map(|section| &section.config.base.build),
            )
        });
        let bindings = match source {
            Some(source) => keys
                .entry(*hull)
                .or_insert_with(|| default_keys(source, &designs, &sections))
                .clone(),
            None => "no design".to_string(),
        };
        match terms {
            Some(ParkedHullType::Owned) => {
                let cargo: Vec<String> = hold
                    .map(|hold| {
                        hold.stacks()
                            .map(|(item, count)| format!("{count} {item}"))
                            .collect()
                    })
                    .unwrap_or_default();
                let docked = if docked.is_some() { "" } else { ", NOT DOCKED" };
                panel.detail(format!(
                    "yours {name}: board free, hold [{}]{docked}",
                    cargo.join(", ")
                ));
                panel.detail(format!("    keys on board: {bindings}"));
                panel.label_tinted(centre, "yours, board free", color);
            }
            _ => {
                let docked = if docked.is_some() { ", DOCKED" } else { "" };
                let away = Meters3::from_engine(centre)
                    .distance(Meters3::from_engine(station_centre))
                    .get();
                gizmos.line(station_centre, centre, palette::MUTED);
                panel.detail(format!("for sale {name}: {price} cr, {away:.0} m{docked}"));
                panel.detail(format!("    keys: {bindings}"));
                panel.label_tinted(centre, format!("{price} cr, {away:.0} m"), color);
            }
        }
    }

    for hull in &hires {
        let Ok((name, at, com, radius, _, design, _, _, _, docked)) = q_ships.get(*hull) else {
            continue;
        };
        let centre = anchor(at, com);
        let state = if docked.is_some() {
            "DOCKED"
        } else {
            "coasting"
        };
        let side = match q_sides.get(*hull) {
            Ok(Some(side)) => format!("{side:?}"),
            _ => "no side".to_string(),
        };
        let price = design.map_or(0, |design| escort_price_cr(&items, &design.0));
        let away = Meters3::from_engine(centre)
            .distance(Meters3::from_engine(station_centre))
            .get();
        gizmos.line(station_centre, centre, palette::MUTED);
        let up = at.rotation() * Vec3::Y;
        let color = if docked.is_some() {
            palette::ALERT
        } else {
            palette::OK
        };
        diagnostics::ring(&mut gizmos, centre, up, radius.map_or(2.0, |r| r.0), color);
        panel.detail(format!(
            "hire {name}: {price} cr, {away:.0} m, {state}, {side}"
        ));
        panel.label_tinted(centre, format!("hire {price} cr, {away:.0} m"), color);
    }
    let fleet: Vec<&str> = q_fleet.iter().map(Name::as_str).collect();
    panel.line(format!(
        "escorts: {} for hire, {} hired",
        hires.len(),
        fleet.len()
    ));
    panel.detail(format!("hired: {fleet:?}"));
    if q_player.iter().any(|docked| docked) {
        panel.hint("TAB", "buy, board or hire");
        panel.hint("D", "undock");
    }
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::nova_debug::harness::{shoot, AutopilotPlugin};

    use super::*;

    /// Seconds the world gets to start, stream, dock and buy on a software
    /// GPU.
    const SETUP_SECS: f32 = 900.0;
    /// Seconds a shot gets to land.
    const SHOT_SECS: f32 = 120.0;
    /// Frames the view gets before the shot.
    const SETTLE_FRAMES: u32 = 20;
    /// The PNG of the station with its parked hulls and the overlay.
    const SHOT: &str = "shipyard-sandbox.png";
    /// The PNGs of the Station tab's hull and escort cards, the second
    /// [`TURN_FRAMES`] after the first, so the hulls have turned.
    const CARDS_SHOT: &str = "shipyard-sandbox-cards.png";
    const CARDS_TURNED_SHOT: &str = "shipyard-sandbox-cards-turned.png";
    /// The PNGs of the Station tab's owned card: the old ship's before the
    /// board, the bought hull's after it.
    const BOARD_BEFORE_SHOT: &str = "shipyard-sandbox-board-before.png";
    const BOARD_AFTER_SHOT: &str = "shipyard-sandbox-board-after.png";
    /// The Station pane's panel, which scrolls under the wheel.
    const STATION_PANEL: &str = "StationPanel";
    /// Frames between the two card shots.
    const TURN_FRAMES: u32 = 30;
    /// The PNGs of Info on the first parked hull: as it opens, with another
    /// section selected, and back on the Station tab after Close.
    const INFO_SHOT: &str = "shipyard-sandbox-info.png";
    const INFO_SECTION_SHOT: &str = "shipyard-sandbox-info-section.png";
    const INFO_CLOSED_SHOT: &str = "shipyard-sandbox-info-closed.png";
    /// The PNG of the Ship tab after Info: the player ship, editable again.
    const SHIP_AFTER_INFO_SHOT: &str = "shipyard-sandbox-ship-after-info.png";
    /// The only buttons Info may show: the pane tabs, the view's Fit and
    /// Reset, and Close. Anything else is an edit.
    const INFO_BUTTONS: [&str; 8] = [
        "Map",
        "Ship",
        "Inventory",
        "Jobs",
        "Station",
        "Fit",
        "Reset",
        "Close",
    ];

    /// Click the button named `name`, as a pointer click would.
    fn click(world: &mut World, name: &str) {
        let button = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, found)| found.as_str() == name)
            .map(|(entity, _)| entity)
            .unwrap_or_else(|| panic!("shipyard sandbox: no button named '{name}'"));
        world.trigger(bevy::ui_widgets::Activate { entity: button });
    }

    /// The hull `HullInfo-0` shows: the first parked hull in card order, as
    /// the pane indexes its owned and for-sale cards together. After the buy
    /// that is the old ship, owned: the one sale hull went to the player.
    fn info_hull(world: &mut World) -> Entity {
        let station = chosen_station(world).expect("shipyard sandbox: the station stands");
        parked_hulls(world, station)
            .into_iter()
            .next()
            .expect("shipyard sandbox: a hull is parked")
    }

    /// The labels of the buttons on screen.
    fn shown_buttons(world: &mut World) -> Vec<String> {
        let buttons: Vec<Entity> = world
            .query_filtered::<(Entity, &ComputedNode, &InheritedVisibility), With<bevy::ui_widgets::Button>>()
            .iter(world)
            .filter(|(_, node, visible)| node.size().min_element() > 0.0 && visible.get())
            .map(|(entity, ..)| entity)
            .collect();
        let mut labels: Vec<String> = world
            .query::<(&Text, &ChildOf)>()
            .iter(world)
            .filter(|(_, parent)| buttons.contains(&parent.parent()))
            .map(|(text, _)| text.0.clone())
            .collect();
        labels.sort();
        labels
    }

    /// Info shows the first parked hull read-only: the Ship pane draws it,
    /// a section of it is selected, and no button but the view's and Close
    /// is on screen.
    fn assert_info_is_read_only(world: &mut World) {
        let hull = info_hull(world);
        assert_eq!(
            *world.resource::<InterfacePaneType>(),
            InterfacePaneType::Ship,
            "shipyard sandbox: Info opens the Ship pane"
        );
        assert_eq!(
            world.resource::<ShipViewSubject>().0,
            Some(hull),
            "shipyard sandbox: Info shows the hull of its card"
        );
        let selected = world
            .resource::<ShipRuntime>()
            .selected()
            .expect("shipyard sandbox: Info selects a section");
        assert_eq!(
            world.get::<ChildOf>(selected).map(ChildOf::parent),
            Some(hull),
            "shipyard sandbox: the selection is a section of the shown hull"
        );
        assert!(
            world.resource::<ShipRuntime>().delete_verdict().is_none(),
            "shipyard sandbox: Info offers no Delete"
        );
        assert!(
            world.resource::<HeldPart>().0.is_none(),
            "shipyard sandbox: Info holds no part"
        );
        let buttons = shown_buttons(world);
        info!("shipyard sandbox: Info shows the buttons {buttons:?}");
        assert!(
            buttons.contains(&"Close".to_string()),
            "shipyard sandbox: Info shows Close, got {buttons:?}"
        );
        let edits: Vec<&String> = buttons
            .iter()
            .filter(|label| !INFO_BUTTONS.contains(&label.as_str()))
            .collect();
        assert!(
            edits.is_empty(),
            "shipyard sandbox: Info shows no refit control, got {edits:?}"
        );
    }

    /// Click the last section badge of the shown hull: the selection moves to
    /// it.
    fn select_another_section(world: &mut World) {
        let before = world.resource::<ShipRuntime>().selected();
        let viewport = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, name)| name.as_str() == "ShipViewport")
            .map(|(entity, _)| entity)
            .expect("shipyard sandbox: the Ship view is on screen");
        let badge = world
            .get::<Children>(viewport)
            .expect("shipyard sandbox: the Ship view has section badges")
            .iter()
            .filter(|child| world.get::<bevy::ui_widgets::Button>(*child).is_some())
            .last()
            .expect("shipyard sandbox: a section badge");
        world.trigger(bevy::ui_widgets::Activate { entity: badge });
        let after = world.resource::<ShipRuntime>().selected();
        assert_ne!(
            after, before,
            "shipyard sandbox: a badge click selects its section"
        );
        info!("shipyard sandbox: Info selected {after:?}, was {before:?}");
    }

    /// The Ship tab after Info shows the player ship with its refit
    /// controls.
    fn assert_ship_tab_is_the_players(world: &mut World) {
        let player = the_player(world).expect("shipyard sandbox: one player ship");
        let selected = world
            .resource::<ShipRuntime>()
            .selected()
            .expect("shipyard sandbox: the Ship tab selects a section");
        assert_eq!(
            world.get::<ChildOf>(selected).map(ChildOf::parent),
            Some(player),
            "shipyard sandbox: the Ship tab shows the player ship after Info"
        );
        let buttons = shown_buttons(world);
        info!("shipyard sandbox: the Ship tab shows the buttons {buttons:?}");
        assert!(
            buttons.contains(&"Catalogue".to_string()),
            "shipyard sandbox: the Ship tab offers the Catalogue again, got {buttons:?}"
        );
    }

    /// Close went back to the Station tab and the Ship view shows the player
    /// ship again.
    fn assert_info_closed(world: &mut World) {
        assert_eq!(
            *world.resource::<InterfacePaneType>(),
            InterfacePaneType::Station,
            "shipyard sandbox: Close goes back to the Station tab"
        );
        assert_eq!(
            world.resource::<ShipViewSubject>().0,
            None,
            "shipyard sandbox: Close ends Info"
        );
    }

    /// The facts a board must keep or change.
    #[derive(Resource, Clone, Debug)]
    struct BeforeBoard {
        /// The player's and the station's balances.
        player_cr: u32,
        station_cr: u32,
        /// The owned hull boarded, its name and design.
        hull: Entity,
        name: String,
        design: Vec<String>,
        /// The name of the hull the player flew: the hull bought.
        flown: String,
        /// The connection the player held.
        released: Entity,
    }

    /// The chosen station, read without a mutable world, for a predicate.
    fn station_of(world: &World) -> Option<Entity> {
        let id = world
            .get_resource::<Sandbox>()?
            .dock
            .station
            .as_ref()?
            .id
            .clone();
        world
            .try_query::<(Entity, &GeneratedBodyId)>()?
            .iter(world)
            .find(|(_, worn)| **worn == id)
            .map(|(entity, _)| entity)
    }

    /// The player ship, read without a mutable world, for a predicate.
    fn player_of(world: &World) -> Option<Entity> {
        world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?
            .iter(world)
            .next()
    }

    /// The Board button of the first owned card, by card order.
    fn board_button(world: &World) -> String {
        let station = station_of(world).expect("shipyard sandbox: the station stands");
        let row = parked_hulls(world, station)
            .iter()
            .position(|hull| world.get::<ParkedHullType>(*hull) == Some(&ParkedHullType::Owned))
            .expect("shipyard sandbox: an owned ship is parked");
        format!("HullBoard-{row}")
    }

    /// Whether the first owned card's Board button lies inside the Station
    /// panel's box, where a shot shows it.
    fn board_button_in_view(world: &World) -> bool {
        let button = board_button(world);
        match (
            ui_node_rect(world, &button),
            ui_node_rect(world, STATION_PANEL),
        ) {
            (Some(button), Some(panel)) => {
                button.min.y >= panel.min.y && button.max.y <= panel.max.y
            }
            _ => false,
        }
    }

    /// The design ids of `ship`, sorted.
    fn design_ids(world: &World, ship: Entity) -> Vec<String> {
        let mut ids: Vec<String> = world
            .get::<ShipDesignSections>(ship)
            .expect("shipyard sandbox: the ship has a design")
            .0
            .iter()
            .map(|section| section.id.clone())
            .collect();
        ids.sort();
        ids
    }

    /// Record the facts before the board, then click Board on the old
    /// ship's card.
    fn board_the_old_ship(world: &mut World) {
        let player = the_player(world).expect("shipyard sandbox: one player ship");
        let station = chosen_station(world).expect("shipyard sandbox: the station stands");
        let hull = parked_hulls(world, station)
            .into_iter()
            .find(|hull| world.get::<ParkedHullType>(*hull) == Some(&ParkedHullType::Owned))
            .expect("shipyard sandbox: an owned ship is parked");
        let credits = |world: &World, ship: Entity| {
            world
                .get::<ShipCredits>(ship)
                .expect("shipyard sandbox: a balance")
                .0
        };
        let name = |world: &World, ship: Entity| {
            world
                .get::<Name>(ship)
                .expect("shipyard sandbox: a named ship")
                .to_string()
        };
        let before = BeforeBoard {
            player_cr: credits(world, player),
            station_cr: credits(world, station),
            hull,
            name: name(world, hull),
            design: design_ids(world, hull),
            flown: name(world, player),
            released: world
                .get::<DockedShip>(player)
                .expect("shipyard sandbox: the player is docked")
                .connection,
        };
        info!(
            "shipyard sandbox: boarding '{}' with {} cr, flying '{}'",
            before.name, before.player_cr, before.flown
        );
        world.insert_resource(before);
        let button = board_button(world);
        click(world, &button);
    }

    /// The board swapped the hulls: the player flies the old ship, docked
    /// through a new connection, every owned ship is docked and no hull for
    /// sale is.
    fn boarded(world: &World) -> bool {
        let Some(before) = world.get_resource::<BeforeBoard>() else {
            return false;
        };
        let (Some(player), Some(station)) = (player_of(world), station_of(world)) else {
            return false;
        };
        world.get::<Name>(player).map(Name::as_str) == Some(before.name.as_str())
            && world
                .get::<DockedShip>(player)
                .is_some_and(|docked| docked.connection != before.released)
            && hulls_in_place(world, station)
    }

    /// The board was free: neither balance moved, no buy was reported, the
    /// player flies the old ship with its hold, and the hull bought parks in
    /// its place, owned.
    fn assert_the_board(world: &mut World) {
        let before = world.resource::<BeforeBoard>().clone();
        let player = the_player(world).expect("shipyard sandbox: one player ship");
        let station = chosen_station(world).expect("shipyard sandbox: the station stands");
        assert_eq!(
            world.get::<ShipCredits>(player).map(|credits| credits.0),
            Some(before.player_cr),
            "shipyard sandbox: the board cost the player nothing"
        );
        assert_eq!(
            world.get::<ShipCredits>(station).map(|credits| credits.0),
            Some(before.station_cr),
            "shipyard sandbox: the board paid the station nothing"
        );
        assert_eq!(
            design_ids(world, player),
            before.design,
            "shipyard sandbox: the player flies the old ship again"
        );
        assert!(
            world.get_entity(before.hull).is_err(),
            "shipyard sandbox: the boarded hull is no longer parked"
        );
        let hold = world
            .get::<ShipInventory>(player)
            .expect("shipyard sandbox: the player has a hold");
        assert!(
            hold.stacks()
                .any(|(item, count)| item.as_str() == HELD_ITEM && count >= HELD_COUNT),
            "shipyard sandbox: the old ship's hold comes with it"
        );
        let left: Vec<Entity> = parked_hulls(world, station)
            .into_iter()
            .filter(|hull| {
                world.get::<Name>(*hull).map(Name::as_str) == Some(before.flown.as_str())
            })
            .collect();
        assert_eq!(
            left.len(),
            1,
            "shipyard sandbox: the hull bought parks once, as '{}'",
            before.flown
        );
        assert_eq!(
            world.get::<ParkedHullType>(left[0]),
            Some(&ParkedHullType::Owned),
            "shipyard sandbox: the hull bought parks as the player's own"
        );
        assert!(
            world.get::<OwnedShipMarker>(left[0]).is_some(),
            "shipyard sandbox: the hull bought is the player's own"
        );
        info!(
            "shipyard sandbox: PASS boarded '{}' for 0 cr ({} cr before and after); '{}' parked, \
             owned",
            before.name, before.player_cr, before.flown
        );
    }

    /// Open the Station tab and scroll the first owned card's Board button
    /// into view, then shoot `shot`.
    /// Whether the "Ships for sale" header is laid out on screen.
    fn sale_header_shown(world: &mut World) -> bool {
        world
            .query::<(&Text, &ComputedNode)>()
            .iter(world)
            .any(|(text, node)| text.0 == "SHIPS FOR SALE" && node.size().min_element() > 0.0)
    }

    /// Assert the owned card's Board button is laid out, and what the
    /// station's sale cards allow: with hulls still for sale, Board sits
    /// above every Buy button ("Your ships" above "Ships for sale"); with
    /// none left, as at a two-port station whose one sale hull the fixture
    /// bought, the "Ships for sale" header is off screen. Only the first
    /// branch proves the order.
    fn assert_owned_above_sale(world: &mut World) {
        let board = board_button(world);
        let board_rect =
            ui_node_rect(world, &board).expect("shipyard sandbox: the Board button is laid out");
        let buys: Vec<String> = world
            .query::<&Name>()
            .iter(world)
            .map(|name| name.as_str().to_owned())
            .filter(|name| name.starts_with("HullBuy-"))
            .collect();
        if buys.is_empty() {
            assert!(
                !sale_header_shown(world),
                "shipyard sandbox: no hull is for sale, so the Ships for sale header is hidden"
            );
            info!(
                "PASS {board} lists under Your ships with no hull for sale; the Ships for sale \
                 header is hidden, the order is not proved by this run"
            );
            return;
        }
        for buy in &buys {
            let buy_rect =
                ui_node_rect(world, buy).expect("shipyard sandbox: a Buy button is laid out");
            assert!(
                board_rect.max.y <= buy_rect.min.y,
                "shipyard sandbox: {board} ({board_rect:?}) lists below {buy} ({buy_rect:?})"
            );
        }
        info!(
            "PASS {board} lists under Your ships, above {} Buy buttons",
            buys.len()
        );
    }

    fn shoot_the_owned_card(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        shot: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("shipyard sandbox: open the Station tab ({label})"))
            .on_enter(|world: &mut World| {
                *world.resource_mut::<InterfacePaneType>() = InterfacePaneType::Station;
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            // The owned card can stand past the bottom of the panel: the
            // wheel over the panel scrolls it into view.
            .step(format!(
                "shipyard sandbox: scroll the Board card into view ({label})"
            ))
            .each(|world, _, frame| {
                keep_hovering_named(STATION_PANEL)(world);
                if frame % 2 == 1 && !board_button_in_view(world) {
                    scroll_lines(-1.0)(world);
                }
            })
            .until(Arc::new(board_button_in_view))
            .deadline(SHOT_SECS)
            .add()
            .step(format!("shipyard sandbox: settle the scroll ({label})"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!(
                "shipyard sandbox: check Your ships lists above Ships for sale ({label})"
            ))
            .on_enter(assert_owned_above_sale)
            .add()
            .step(format!("shipyard sandbox: shoot the Board card ({label})"))
            .on_enter(move |world: &mut World| shoot(world, shot))
            .until(shot_written(shot))
            .deadline(SHOT_SECS)
            .add()
    }

    fn ready(world: &World) -> bool {
        world
            .get_resource::<Sandbox>()
            .is_some_and(|sandbox| sandbox.phase == SandboxPhaseType::Ready)
    }

    /// The buy charged the full price, the station holds one hull for sale
    /// per port but [`STATION_PORT_SURPLUS`], less the one bought, each
    /// undocked at its spot, the old ship docked, owned, with its hold, and
    /// escorts for hire coast beside it, none docked.
    fn assert_the_shipyard(world: &mut World) {
        let player = the_player(world).expect("shipyard sandbox: one player ship");
        let station = chosen_station(world).expect("shipyard sandbox: the station stands");
        let price_cr = world
            .resource::<Sandbox>()
            .price_cr
            .expect("shipyard sandbox: the buy is priced");
        assert_eq!(
            world.get::<ShipCredits>(player).map(|credits| credits.0),
            Some(PLAYER_CREDITS - price_cr),
            "shipyard sandbox: the buy charged the full price, nothing for the old ship"
        );
        assert!(
            world.get::<DockedShip>(player).is_some(),
            "shipyard sandbox: the player is docked"
        );
        let ports = world
            .get::<Children>(station)
            .expect("shipyard sandbox: the station has sections")
            .iter()
            .filter(|section| world.get::<DockingSectionMarker>(*section).is_some())
            .count();
        let parked = parked_hulls(world, station);
        let sales: Vec<Entity> = parked
            .iter()
            .copied()
            .filter(|hull| world.get::<ParkedHullType>(*hull) == Some(&ParkedHullType::Sale))
            .collect();
        assert_eq!(
            sales.len() + 1,
            ports - STATION_PORT_SURPLUS,
            "shipyard sandbox: one hull for sale per port but the surplus, less the one bought"
        );
        assert!(
            sales
                .iter()
                .all(|hull| world.get::<SaleSpot>(*hull).is_some()),
            "shipyard sandbox: every hull for sale has a spot"
        );
        assert!(
            hulls_in_place(world, station),
            "shipyard sandbox: every owned ship is docked and no hull for sale is"
        );
        let old: Vec<Entity> = parked
            .iter()
            .copied()
            .filter(|hull| world.get::<OwnedShipMarker>(*hull).is_some())
            .collect();
        assert_eq!(old.len(), 1, "shipyard sandbox: one old ship parked");
        assert_eq!(
            world.get::<ParkedHullType>(old[0]),
            Some(&ParkedHullType::Owned),
            "shipyard sandbox: the old ship is listed as the player's own"
        );
        let hold = world
            .get::<ShipInventory>(old[0])
            .expect("shipyard sandbox: the old ship has a hold");
        assert!(
            hold.stacks()
                .any(|(item, count)| item.as_str() == HELD_ITEM && count >= HELD_COUNT),
            "shipyard sandbox: the old ship keeps the hold"
        );
        let hires = listed_hulls(world, station, true);
        assert!(
            !hires.is_empty(),
            "shipyard sandbox: escorts for hire coast"
        );
        assert!(
            hires
                .iter()
                .all(|hull| world.get::<DockedShip>(*hull).is_none()),
            "shipyard sandbox: no escort for hire is docked"
        );
        info!(
            "shipyard sandbox: PASS {ports} ports, {} for sale at their spots, the old ship \
             docked, {} escorts for hire coasting",
            sales.len(),
            hires.len()
        );
    }

    /// The smoke walk: the fixture lands, and a frame of the station with the
    /// diagnostics up is shot.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("shipyard sandbox: dock, buy a hull at its spot and dock it")
            .until(Arc::new(ready))
            .diagnose(|world| format!("{:?}", world.get_resource::<Sandbox>()))
            .deadline(SETUP_SECS)
            .add()
            .step("shipyard sandbox: check the shipyard")
            .on_enter(assert_the_shipyard)
            .add()
            .step("shipyard sandbox: settle the view")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("shipyard sandbox: shoot the shipyard")
            .on_enter(|world: &mut World| shoot(world, SHOT))
            .until(shot_written(SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("shipyard sandbox: open the Station tab")
            .on_enter(|world: &mut World| {
                *world.resource_mut::<InterfacePaneType>() = InterfacePaneType::Station;
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Interface);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("shipyard sandbox: shoot the cards")
            .on_enter(|world: &mut World| shoot(world, CARDS_SHOT))
            .until(shot_written(CARDS_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("shipyard sandbox: let the hulls turn")
            .until(frames(TURN_FRAMES))
            .add()
            .step("shipyard sandbox: shoot the turned cards")
            .on_enter(|world: &mut World| shoot(world, CARDS_TURNED_SHOT))
            .until(shot_written(CARDS_TURNED_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("shipyard sandbox: open Info on the first parked hull")
            .on_enter(|world: &mut World| click(world, "HullInfo-0"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("shipyard sandbox: check Info is read-only")
            .on_enter(assert_info_is_read_only)
            .add()
            .step("shipyard sandbox: shoot Info")
            .on_enter(|world: &mut World| shoot(world, INFO_SHOT))
            .until(shot_written(INFO_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("shipyard sandbox: select another section in Info")
            .on_enter(select_another_section)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("shipyard sandbox: check Info is still read-only")
            .on_enter(assert_info_is_read_only)
            .add()
            .step("shipyard sandbox: shoot the selected section")
            .on_enter(|world: &mut World| shoot(world, INFO_SECTION_SHOT))
            .until(shot_written(INFO_SECTION_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("shipyard sandbox: close Info")
            .on_enter(|world: &mut World| click(world, HULL_INFO_CLOSE))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("shipyard sandbox: check Info closed")
            .on_enter(assert_info_closed)
            .add()
            .step("shipyard sandbox: shoot the Station tab after Info")
            .on_enter(|world: &mut World| shoot(world, INFO_CLOSED_SHOT))
            .until(shot_written(INFO_CLOSED_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("shipyard sandbox: open the Ship tab after Info")
            .on_enter(|world: &mut World| {
                *world.resource_mut::<InterfacePaneType>() = InterfacePaneType::Ship;
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("shipyard sandbox: check the Ship tab is the player's")
            .on_enter(assert_ship_tab_is_the_players)
            .add()
            .step("shipyard sandbox: shoot the Ship tab after Info")
            .on_enter(|world: &mut World| shoot(world, SHIP_AFTER_INFO_SHOT))
            .until(shot_written(SHIP_AFTER_INFO_SHOT))
            .deadline(SHOT_SECS)
            .add();
        let script = shoot_the_owned_card(script, "before the board", BOARD_BEFORE_SHOT)
            .step("shipyard sandbox: board the old ship")
            .on_enter(board_the_old_ship)
            .until(Arc::new(boarded))
            .deadline(SETUP_SECS)
            .add()
            .step("shipyard sandbox: check the board")
            .on_enter(assert_the_board)
            .add();
        shoot_the_owned_card(script, "after the board", BOARD_AFTER_SHOT)
    }
}
