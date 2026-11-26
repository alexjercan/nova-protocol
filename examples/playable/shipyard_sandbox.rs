//! shipyard_sandbox: dock at a station whose hulls for sale wait at sale spots
//! beside it, with a hull you bought there docked at another port, in your
//! fleet, to Switch to.
//!
//! Boots the shipped app and starts New Game on a pinned seed as the
//! scavenger, as the Create World modal does, but without a save folder. When
//! the origin's window has streamed in, it picks the nearest generated
//! station that is living, not on the Enemy side, offers Refit and sells
//! hulls, waits for its hulls to park, and berths the player at the port the
//! station keeps for it until the dock takes. Then the fixture lands, once:
//!
//! - the player holds [`PLAYER_CREDITS`] and [`HELD_COUNT`] more
//!   [`HELD_ITEM`] in its hold;
//! - the first hull for sale is bought through [`HullBuyCommand`], the
//!   message the Ships tab's Buy button writes;
//! - the bought hull joins the player's fleet at its sale spot, as the
//!   player's own, and the player stays docked in the ship it flies, with
//!   the hold it had;
//! - the bought hull is berthed and docked at a free port whose berth is
//!   clear of every other body, as a fleet Dock order at an owned station
//!   would dock it.
//!
//! From there it is yours. Nothing ends the run.
//!
//! What to try:
//!
//! 1. open the interface (`TAB`), Ships tab: each parked hull for sale is a
//!    For sale row at the end of the table; pick one for its price, Info
//!    and Buy. The bought hull lists above the offers as a fleet ship, with
//!    Switch, since it is docked at your station;
//! 2. Switch to it: you take its helm at its port, and the hull you flew
//!    parks at yours, still yours, with its hold; its row shows Switch to
//!    go back;
//! 3. buy another hull at its full price: it joins your fleet where it
//!    waits and follows you; you stay in the ship you fly. With both fleet
//!    sides held, Buy reads FLEET FULL;
//! 4. Ships tab, **For hire**: a row per station worker docked here or
//!    flying no order near; Buy one at its hull price and it leaves the
//!    station's roster as your own ship, or Hire it for a shift's job fee;
//!    either way it joins your fleet and follows you;
//! 5. Info on any offer: the hull in the Ship view, read-only; right-drag
//!    turns it, the wheel zooms, a click selects a section; Close goes back
//!    to the Ships tab;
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
//! station, labelled with its price and distance; each worker on offer a
//! green ring (red if it docked), the same way. The panel counts the ports,
//! the owned and free ones, the hulls for sale against the sale count, and
//! the workers on offer and the fleet. `Shift+F3` lists each port's
//! holder, each hull's price, default keys and hold, each worker's hull
//! price, distance, flying or DOCKED and side, and the fleet.
//!
//! Under `NOVA_AUTOPILOT=1` a smoke walk waits for the fixture,
//! checks the buy charged the full price, the station holds one hull for
//! sale per port but [`STATION_PORT_SURPLUS`], less the one bought, each
//! undocked at its spot, the bought hull a fleet ship of the player's,
//! docked, and the player still in its ship, and shoots
//! `shipyard-sandbox.png` and the Ships tab as `shipyard-sandbox-ships.png`.
//! It then opens Info on the first offer (a hull still for sale, else a
//! worker for hire: Info shows only on offers; it stops the run when the
//! station offers neither), checks no refit control shows,
//! selects another section and closes, shooting `shipyard-sandbox-info.png`,
//! `shipyard-sandbox-info-section.png` and
//! `shipyard-sandbox-info-closed.png`, and checks the Ship tab shows the
//! player ship with its Catalogue again (`shipyard-sandbox-ship-after-info.png`).
//! Last it picks the bought ship's row and Switches to it: the credits do
//! not move, the player flies the bought hull docked at its port, and the
//! old ship parks there, owned, with its hold. It shoots the bought ship's
//! row before (`shipyard-sandbox-switch-before.png`) and the old ship's
//! row after (`shipyard-sandbox-switch-after.png`), all with
//! `NOVA_CAPTURE=1`. The old pane's turning hull cards are gone, so
//! the walk no longer shoots them turned.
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
        deals::prelude::HullBuyCommand,
        pane::InterfacePaneType,
        ship::{ShipRuntime, ShipViewSubject},
        ships::prelude::{
            ShipKeyType, ShipsRuntime, HULL_INFO_CLOSE, SHIPS_DETAIL, SHIPS_INFO, SHIPS_ROW_PREFIX,
            SHIPS_SWITCH,
        },
    },
    prelude::*,
};
use open_world_stage::{advance_station_dock, the_player, OpenWorldStartPlugin, StationDock};

#[derive(Parser)]
#[command(name = "shipyard_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Dock at a generated station whose hulls for sale wait beside it, with a hull you \
             bought docked at another port to Switch to",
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
/// The cargo the fixture adds to the hold, so the old ship parks with some
/// after a Switch.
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
    // The player takes the kept port, leaving the others for the bought hull.
    app.insert_resource(Sandbox {
        dock: StationDock {
            kept_berth: true,
            ..default()
        },
        ..default()
    });
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "A shipyard station: hulls for sale wait beside it, its workers sell or hire out as escorts.",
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
    /// The bought hull joins the fleet at its spot.
    Bought,
    /// The bought hull is berthed and docked at a free port.
    Berthing,
    /// The bought hull is docked beside the player. The run is the
    /// player's.
    Ready,
}

/// The sandbox's setup.
#[derive(Resource, Default, Debug)]
struct Sandbox {
    phase: SandboxPhaseType,
    dock: StationDock,
    /// The bought hull's price, as the buy plans it.
    price_cr: Option<u32>,
    /// The bought hull's name, and its root once it joined the fleet.
    bought_name: Option<String>,
    bought: Option<Entity>,
    /// The name of the ship the player flies at the buy.
    flown: Option<String>,
}

/// The chosen station, once it stands.
fn chosen_station(world: &mut World) -> Option<Entity> {
    let chosen = world.resource::<Sandbox>().dock.station.clone()?;
    open_world_stage::body_by_id(world, &chosen.id)
}

/// The hulls of `station` for sale or owned, in park order.
fn parked_hulls(world: &World, station: Entity) -> Vec<Entity> {
    world
        .get::<ParkedHulls>(station)
        .map_or_else(Vec::new, |parked| parked.iter().collect())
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
                "living, non-Enemy station with Refit that sells hulls",
                |station| {
                    station.offers_service(StationServiceType::Refit)
                        && station.not_enemy()
                        && station.sells_hulls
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
            let bought_name = world.get::<Name>(hull).map(ToString::to_string);
            let flown = world.get::<Name>(player).map(ToString::to_string);
            let mut sandbox = world.resource_mut::<Sandbox>();
            sandbox.price_cr = price_cr;
            sandbox.bought_name = bought_name;
            sandbox.flown = flown;
            sandbox.phase = SandboxPhaseType::Bought;
        }
        SandboxPhaseType::Bought => {
            let name = world.resource::<Sandbox>().bought_name.clone();
            let joined = world
                .query_filtered::<(Entity, &Name), (With<PlayerFleetMarker>, With<OwnedShipMarker>)>()
                .iter(world)
                .find(|(_, found)| Some(found.as_str()) == name.as_deref())
                .map(|(entity, _)| entity);
            if let Some(bought) = joined {
                info!(
                    "shipyard sandbox: '{}' joined the fleet at its spot; docking it at a free \
                     port",
                    name.unwrap_or_default()
                );
                let mut sandbox = world.resource_mut::<Sandbox>();
                sandbox.bought = Some(bought);
                sandbox.phase = SandboxPhaseType::Berthing;
            }
        }
        SandboxPhaseType::Berthing => {
            let (Some(bought), Some(station)) =
                (world.resource::<Sandbox>().bought, chosen_station(world))
            else {
                return;
            };
            if world.get::<DockedShip>(bought).is_some() {
                world.resource_mut::<Sandbox>().phase = SandboxPhaseType::Ready;
                info!("shipyard sandbox: the bought hull is docked beside you; the run is yours");
            } else {
                open_world_stage::berth_and_dock_clear(world, bought, station);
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
    on_offer: StationWorkersOnOffer,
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
    let parked: Vec<Entity> = parked.map_or_else(Vec::new, |parked| parked.iter().collect());
    keys.retain(|hull, _| parked.contains(hull));
    let hires = on_offer.of(station);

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
                            (false, _) if q_fleet.contains(ship) => PortHolderType::Owned(name),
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
                    "yours {name}: Switch free, hold [{}]{docked}",
                    cargo.join(", ")
                ));
                panel.detail(format!("    keys on board: {bindings}"));
                panel.label_tinted(centre, "yours, Switch free", color);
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
        let state = if docked.is_some() { "DOCKED" } else { "flying" };
        let side = match q_sides.get(*hull) {
            Ok(Some(side)) => format!("{side:?}"),
            _ => "no side".to_string(),
        };
        let price = design.map_or(0, |design| worker_hull_cr(&items, &design.0));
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
            "worker {name}: buy {price} cr, {away:.0} m, {state}, {side}"
        ));
        panel.label_tinted(centre, format!("buy {price} cr, {away:.0} m"), color);
    }
    let fleet: Vec<&str> = q_fleet.iter().map(Name::as_str).collect();
    panel.line(format!(
        "escorts: {} on offer, {} in the fleet",
        hires.len(),
        fleet.len()
    ));
    panel.detail(format!("fleet: {fleet:?}"));
    if q_player.iter().any(|docked| docked) {
        panel.hint("TAB", "buy a hull, Switch, buy or hire a worker");
        panel.hint("D", "undock");
    }
}

mod smoke {
    use std::sync::Arc;

    use bevy::ecs::system::RunSystemOnce;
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
    /// The PNG of the Ships tab: the fleet, the old ship parked and the
    /// station's offers.
    const SHIPS_SHOT: &str = "shipyard-sandbox-ships.png";
    /// The PNGs of the Ships tab with an owned ship picked: the bought
    /// ship's before the Switch, the old ship's after it.
    const SWITCH_BEFORE_SHOT: &str = "shipyard-sandbox-switch-before.png";
    const SWITCH_AFTER_SHOT: &str = "shipyard-sandbox-switch-after.png";
    /// The Ships table's panel, which scrolls under the wheel.
    const TABLE_PANEL: &str = "ShipsTablePanel";
    /// The PNGs of Info on the first offer: as it opens, with another
    /// section selected, and back on the Ships tab after Close.
    const INFO_SHOT: &str = "shipyard-sandbox-info.png";
    const INFO_SECTION_SHOT: &str = "shipyard-sandbox-info-section.png";
    const INFO_CLOSED_SHOT: &str = "shipyard-sandbox-info-closed.png";
    /// The PNG of the Ship tab after Info: the player ship, editable again.
    const SHIP_AFTER_INFO_SHOT: &str = "shipyard-sandbox-ship-after-info.png";
    /// The only buttons Info may show: the pane tabs, the view's Fit and
    /// Reset, and Close. Anything else is an edit.
    const INFO_BUTTONS: [&str; 9] = [
        "Map",
        "Ship",
        "Inventory",
        "Jobs",
        "Ships",
        "Stations",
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

    /// The offer Info opens on, chosen when the walk picks it.
    #[derive(Resource, Clone, Copy, Debug)]
    struct InfoTarget(Entity);

    /// The hull Info shows.
    fn info_hull(world: &mut World) -> Entity {
        world
            .get_resource::<InfoTarget>()
            .expect("shipyard sandbox: the walk picked an offer for Info")
            .0
    }

    /// Pick the first offer on the Ships tab: a hull still for sale, else a
    /// worker for hire. Only an offer has Info, and after the buy a two-port
    /// station may sell no hull.
    ///
    /// # Panics
    ///
    /// When the station offers no hull and no worker.
    fn pick_the_info_offer(world: &mut World) {
        let station = chosen_station(world).expect("shipyard sandbox: the station stands");
        let sale = parked_hulls(world, station)
            .into_iter()
            .find(|hull| world.get::<ParkedHullType>(*hull) == Some(&ParkedHullType::Sale));
        let target = sale
            .or_else(|| {
                world
                    .run_system_once(move |workers: StationWorkersOnOffer| workers.of(station))
                    .expect("shipyard sandbox: the hire list reads the world")
                    .first()
                    .copied()
            })
            .expect("shipyard sandbox: the station offers no hull or worker to open Info on");
        info!(
            "shipyard sandbox: Info on '{}'",
            world.get::<Name>(target).map_or("?", Name::as_str)
        );
        world.insert_resource(InfoTarget(target));
        world.resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(target));
    }

    /// The Ships tab has the Info offer picked and drew its Info.
    fn info_offer_picked(world: &World) -> bool {
        let Some(target) = world.get_resource::<InfoTarget>() else {
            return false;
        };
        world.resource::<ShipsRuntime>().picked == Some(ShipKeyType::Ship(target.0))
            && ui_node_rect(world, SHIPS_INFO).is_some()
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
            "shipyard sandbox: Info shows the hull of its offer"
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

    /// Close went back to the Ships tab and the Ship view shows the player
    /// ship again.
    fn assert_info_closed(world: &mut World) {
        assert_eq!(
            *world.resource::<InterfacePaneType>(),
            InterfacePaneType::Ships,
            "shipyard sandbox: Close goes back to the Ships tab"
        );
        assert_eq!(
            world.resource::<ShipViewSubject>().0,
            None,
            "shipyard sandbox: Close ends Info"
        );
    }

    /// The facts a Switch must keep or change.
    #[derive(Resource, Clone, Debug)]
    struct BeforeSwitch {
        /// The player's and the station's balances.
        player_cr: u32,
        station_cr: u32,
        /// The owned ship switched to, its name and design.
        target: Entity,
        name: String,
        design: Vec<String>,
        /// The name of the hull the player flew.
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

    /// The owned ship the walk picks: the bought fleet ship before the
    /// Switch, the first owned hull parked at the station after it.
    #[derive(Resource, Clone, Copy, Debug)]
    struct OwnedPick(Entity);

    /// The bought fleet ship.
    fn bought_ship(world: &World) -> Entity {
        world
            .resource::<Sandbox>()
            .bought
            .expect("shipyard sandbox: the bought hull joined the fleet")
    }

    /// The first owned hull parked at the station, in park order.
    fn owned_hull(world: &World) -> Entity {
        let station = station_of(world).expect("shipyard sandbox: the station stands");
        parked_hulls(world, station)
            .into_iter()
            .find(|hull| world.get::<ParkedHullType>(*hull) == Some(&ParkedHullType::Owned))
            .expect("shipyard sandbox: an owned ship is parked")
    }

    /// The Ships table row of `ship`.
    fn ship_row(world: &World, ship: Entity) -> String {
        let name = world
            .get::<Name>(ship)
            .expect("shipyard sandbox: a named ship");
        format!("{SHIPS_ROW_PREFIX}{name}")
    }

    /// Whether the node `name` lies inside the box of the panel `panel`.
    fn in_panel(world: &World, name: &str, panel: &str) -> bool {
        match (ui_node_rect(world, name), ui_node_rect(world, panel)) {
            (Some(node), Some(panel)) => node.min.y >= panel.min.y && node.max.y <= panel.max.y,
            _ => false,
        }
    }

    /// The picked owned ship.
    fn owned_pick(world: &World) -> Entity {
        world
            .get_resource::<OwnedPick>()
            .expect("shipyard sandbox: the walk picked an owned ship")
            .0
    }

    /// The Ships tab has the owned ship picked and drew its Switch.
    fn owned_ship_picked(world: &World) -> bool {
        world.resource::<ShipsRuntime>().picked == Some(ShipKeyType::Ship(owned_pick(world)))
            && ui_node_rect(world, SHIPS_SWITCH).is_some()
    }

    /// Whether the owned ship's row lies inside the table panel and its
    /// Switch inside the detail, where a shot shows them.
    fn switch_in_view(world: &World) -> bool {
        let row = ship_row(world, owned_pick(world));
        in_panel(world, &row, TABLE_PANEL) && in_panel(world, SHIPS_SWITCH, SHIPS_DETAIL)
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

    /// Record the facts before the Switch, then click Switch on the bought
    /// ship's row, picked.
    fn switch_to_the_bought_ship(world: &mut World) {
        let player = the_player(world).expect("shipyard sandbox: one player ship");
        let station = chosen_station(world).expect("shipyard sandbox: the station stands");
        let target = bought_ship(world);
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
        let before = BeforeSwitch {
            player_cr: credits(world, player),
            station_cr: credits(world, station),
            target,
            name: name(world, target),
            design: design_ids(world, target),
            flown: name(world, player),
            released: world
                .get::<DockedShip>(player)
                .expect("shipyard sandbox: the player is docked")
                .connection,
        };
        info!(
            "shipyard sandbox: switching to '{}' with {} cr, flying '{}'",
            before.name, before.player_cr, before.flown
        );
        assert_eq!(
            world.resource::<ShipsRuntime>().picked,
            Some(ShipKeyType::Ship(target)),
            "shipyard sandbox: the bought ship's row is picked"
        );
        world.insert_resource(before);
        click(world, SHIPS_SWITCH);
    }

    /// The Switch swapped the hulls: the player flies the bought hull,
    /// docked through a new connection, every owned ship parked at the
    /// station is docked and no hull for sale is.
    fn switched(world: &World) -> bool {
        let Some(before) = world.get_resource::<BeforeSwitch>() else {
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
            && parked_hulls(world, station)
                .iter()
                .any(|hull| world.get::<OwnedShipMarker>(*hull).is_some())
    }

    /// The Switch was free: neither balance moved, no buy was reported, the
    /// player flies the bought hull, it left the fleet, and the old ship
    /// parks in its place with its hold, owned.
    fn assert_the_switch(world: &mut World) {
        let before = world.resource::<BeforeSwitch>().clone();
        let player = the_player(world).expect("shipyard sandbox: one player ship");
        let station = chosen_station(world).expect("shipyard sandbox: the station stands");
        assert_eq!(
            world.get::<ShipCredits>(player).map(|credits| credits.0),
            Some(before.player_cr),
            "shipyard sandbox: the Switch cost the player nothing"
        );
        assert_eq!(
            world.get::<ShipCredits>(station).map(|credits| credits.0),
            Some(before.station_cr),
            "shipyard sandbox: the Switch paid the station nothing"
        );
        assert_eq!(
            design_ids(world, player),
            before.design,
            "shipyard sandbox: the player flies the bought hull"
        );
        assert!(
            world.get_entity(before.target).is_err(),
            "shipyard sandbox: the bought ship's root is gone from the fleet"
        );
        let fleet = world
            .query_filtered::<&Name, With<PlayerFleetMarker>>()
            .iter(world)
            .filter(|name| name.as_str() == before.name)
            .count();
        assert_eq!(
            fleet, 0,
            "shipyard sandbox: the fleet no longer lists the bought ship"
        );
        let left: Vec<Entity> = parked_hulls(world, station)
            .into_iter()
            .filter(|hull| {
                world.get::<Name>(*hull).map(Name::as_str) == Some(before.flown.as_str())
            })
            .collect();
        let [old] = left[..] else {
            panic!(
                "shipyard sandbox: the old ship parks once, as '{}': {left:?}",
                before.flown
            );
        };
        assert_eq!(
            world.get::<ParkedHullType>(old),
            Some(&ParkedHullType::Owned),
            "shipyard sandbox: the old ship parks as the player's own"
        );
        assert!(
            world.get::<OwnedShipMarker>(old).is_some() && world.get::<DockedShip>(old).is_some(),
            "shipyard sandbox: the old ship is the player's own, docked"
        );
        let hold = world
            .get::<ShipInventory>(old)
            .expect("shipyard sandbox: the old ship has a hold");
        assert!(
            hold.stacks()
                .any(|(item, count)| item.as_str() == HELD_ITEM && count >= HELD_COUNT),
            "shipyard sandbox: the old ship keeps its hold"
        );
        info!(
            "shipyard sandbox: PASS switched to '{}' for 0 cr ({} cr before and after); '{}' \
             parked, owned, docked, with its hold",
            before.name, before.player_cr, before.flown
        );
    }

    /// Assert the owned ship's row is laid out, and what the station's sale
    /// rows allow: with hulls still for sale, the owned row sits above every
    /// For sale row (the offers list at the table's end); with none left, as
    /// at a two-port station whose one sale hull the fixture bought, no For
    /// sale row shows. Only the first branch proves the order.
    fn assert_owned_above_sale(world: &mut World) {
        let owned = ship_row(world, owned_pick(world));
        let owned_rect =
            ui_node_rect(world, &owned).expect("shipyard sandbox: the owned row is laid out");
        let station = chosen_station(world).expect("shipyard sandbox: the station stands");
        let sales: Vec<String> = parked_hulls(world, station)
            .into_iter()
            .filter(|hull| world.get::<ParkedHullType>(*hull) == Some(&ParkedHullType::Sale))
            .map(|hull| ship_row(world, hull))
            .collect();
        if sales.is_empty() {
            info!("PASS {owned} lists with no hull for sale; the order is not proved by this run");
            return;
        }
        for sale in &sales {
            let sale_rect =
                ui_node_rect(world, sale).expect("shipyard sandbox: a For sale row is laid out");
            assert!(
                owned_rect.max.y <= sale_rect.min.y,
                "shipyard sandbox: {owned} ({owned_rect:?}) lists below {sale} ({sale_rect:?})"
            );
        }
        info!("PASS {owned} lists above {} For sale rows", sales.len());
    }

    /// Open the Ships tab with the owned ship `pick` names picked, scroll
    /// its row into view, check it lists above the For sale rows and shows
    /// Switch, then shoot `shot`.
    fn shoot_the_owned_row(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        pick: fn(&World) -> Entity,
        shot: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!(
                "shipyard sandbox: pick the owned ship on the Ships tab ({label})"
            ))
            .on_enter(move |world: &mut World| {
                let ship = pick(world);
                world.insert_resource(OwnedPick(ship));
                world.resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(ship));
                *world.resource_mut::<InterfacePaneType>() = InterfacePaneType::Ships;
            })
            .until(Arc::new(owned_ship_picked))
            .deadline(SHOT_SECS)
            .add()
            .step(format!("shipyard sandbox: settle the Ships tab ({label})"))
            .until(frames(SETTLE_FRAMES))
            .add()
            // The owned row can stand past the bottom of the table: the
            // wheel over the table scrolls it into view.
            .step(format!(
                "shipyard sandbox: scroll the owned row into view ({label})"
            ))
            .each(|world, _, frame| {
                keep_hovering_named(TABLE_PANEL)(world);
                if frame % 2 == 1 && !switch_in_view(world) {
                    scroll_lines(-1.0)(world);
                }
            })
            .until(Arc::new(switch_in_view))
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
            .step(format!("shipyard sandbox: shoot the owned row ({label})"))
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
    /// undocked at its spot, the bought hull flies in the fleet as the
    /// player's own, and the player still flies its ship with its hold.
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
            "shipyard sandbox: no hull for sale is docked"
        );
        assert!(
            parked
                .iter()
                .all(|hull| world.get::<OwnedShipMarker>(*hull).is_none()),
            "shipyard sandbox: a buy parks no ship of the player's"
        );
        let sandbox = world.resource::<Sandbox>();
        let (bought, flown) = (
            sandbox
                .bought
                .expect("shipyard sandbox: the bought hull joined"),
            sandbox.flown.clone(),
        );
        assert!(
            world.get::<PlayerFleetMarker>(bought).is_some()
                && world.get::<OwnedShipMarker>(bought).is_some()
                && world.get::<HireContract>(bought).is_none(),
            "shipyard sandbox: the bought hull is a fleet ship of the player's own"
        );
        assert_eq!(
            world.get::<Name>(player).map(ToString::to_string),
            flown,
            "shipyard sandbox: the player stays in the ship it flies"
        );
        let hold = world
            .get::<ShipInventory>(player)
            .expect("shipyard sandbox: the player has a hold");
        assert!(
            hold.stacks()
                .any(|(item, count)| item.as_str() == HELD_ITEM && count >= HELD_COUNT),
            "shipyard sandbox: the player keeps its hold"
        );
        info!(
            "shipyard sandbox: PASS {ports} ports, {} for sale at their spots, the bought hull in \
             the fleet, the player still in '{}'",
            sales.len(),
            flown.unwrap_or_default()
        );
    }

    /// The smoke walk: the fixture lands, and a frame of the station with the
    /// diagnostics up is shot.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("shipyard sandbox: dock, buy a hull at its spot and dock it beside")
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
            .step("shipyard sandbox: open the Ships tab")
            .on_enter(|world: &mut World| {
                *world.resource_mut::<InterfacePaneType>() = InterfacePaneType::Ships;
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Interface);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("shipyard sandbox: shoot the Ships tab")
            .on_enter(|world: &mut World| shoot(world, SHIPS_SHOT))
            .until(shot_written(SHIPS_SHOT))
            .deadline(SHOT_SECS)
            .add()
            .step("shipyard sandbox: pick the first offer")
            .on_enter(pick_the_info_offer)
            .until(Arc::new(info_offer_picked))
            .deadline(SHOT_SECS)
            .add()
            .step("shipyard sandbox: settle the offer's detail")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("shipyard sandbox: open Info on the offer")
            .on_enter(|world: &mut World| click(world, SHIPS_INFO))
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
            .step("shipyard sandbox: shoot the Ships tab after Info")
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
        let script =
            shoot_the_owned_row(script, "before the Switch", bought_ship, SWITCH_BEFORE_SHOT)
                .step("shipyard sandbox: switch to the bought ship")
                .on_enter(switch_to_the_bought_ship)
                .until(Arc::new(switched))
                .deadline(SETUP_SECS)
                .add()
                .step("shipyard sandbox: check the Switch")
                .on_enter(assert_the_switch)
                .add();
        shoot_the_owned_row(script, "after the Switch", owned_hull, SWITCH_AFTER_SHOT)
    }
}
