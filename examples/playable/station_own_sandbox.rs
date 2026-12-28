//! station_own_sandbox: start docked at a living station with the credits to
//! buy it, buy it, and check it is the player's.
//!
//! Boots the shipped app and starts New Game on a pinned seed as the
//! scavenger, as the Create World modal does after the role page, but
//! without a save folder: nothing this run does is saved. When the origin's
//! window has streamed in, it picks the nearest generated station that is
//! living and on the Neutral side, outside the origin's cell. The player
//! jumps beside it and is put on a berth at its collar each frame until the
//! dock takes.
//! Then the fixture lands, once: the station's civilization is warmed to
//! Ally by merits, the way a player who hands in its jobs would, since the
//! buy gate needs an Ally; the player's balance is set to the station's
//! price plus [`SPARE_CREDITS`], to buy the station and then trade at it.
//!
//! What to try:
//!
//! 1. TAB opens the interface; the Stations tab's docked station names the
//!    price, and Buy station buys it from its civilization;
//! 2. the station's label then reads the owned name, the Player side and
//!    OWNED, and the ring turns the player's colour;
//! 3. the Inventory tab: a Buy from the bought station moves no credits;
//! 4. The arrow keys step to the Map, and `C` there draws the chart: once the chart
//!    records the station, its mark selects it and the Map panel tags it
//!    Station and Owned;
//! 5. undock (the docking key), fly off and dock again: the station admits
//!    the player on any side.
//!
//! ```text
//! nix develop --command cargo run --example station_own_sandbox --features debug
//! ```
//!
//! The diagnostics (`F3`, on at start) label the station with its name, its
//! side and its price or OWNED, ring it in its side's colour and draw a line
//! to each ship within [`NEARBY_RANGE`], coloured by how the station's guns
//! read it: red hostile, green own, grey neutral. The panel keeps the
//! player's balance, and the next key is hinted. Detail (`Shift+F3`) lists
//! the station's civilization, marker, chart entry, its admission answer for
//! the player and for an Enemy-flagged ship, and what a Buy of one unit of
//! its first stock item pays.
//!
//! Under `NOVA_AUTOPILOT=1` a smoke walk shoots each Stations state, all
//! with `NOVA_CAPTURE=1`:
//!
//! - `station-own-sandbox-none.png`: undocked on the way, no station owned,
//!   the list holds no row;
//! - `station-own-sandbox-affordable.png`: docked, Buy station enabled with
//!   the price beside it;
//! - `station-own-sandbox-unaffordable.png`: the balance set one credit
//!   short, Buy station disabled and the price red; the balance is then set
//!   back;
//! - `station-own-sandbox-armed.png`: after Buy station, green Confirm in
//!   its box and red Cancel beside it;
//! - `station-own-sandbox-cancelled.png`: Cancel puts Buy station back and
//!   buys nothing;
//! - `station-own-sandbox-bought.png`: Buy station, then Confirm: the
//!   station is owned, on the Player side and named as the player's;
//! - `station-own-sandbox-owned-hardware.png`: the Hardware theme, Buy
//!   station hidden for the owned station;
//! - `station-own-sandbox-owned-remote.png`: undocked beside it, the
//!   station listed as owned with its hub, no Buy station;
//! - `station-own-sandbox.png`: the interface closed.
//!
//! Unset, no walk and no deadline run.

#[path = "shared/open_world_stage.rs"]
mod open_world_stage;

use bevy::prelude::*;
use clap::Parser;
use diagnostics::{palette, DiagnosticsGizmos, DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};
use open_world_stage::{
    advance_station_dock, warm_to_ally, OpenWorldStartPlugin, StationDock, StationDockPhaseType,
};

#[derive(Parser)]
#[command(name = "station_own_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "Start docked at a living Neutral station, warm its civilization to Ally by merits, \
             with the credits to buy it, buy it, and check it is the player's",
    long_about = None
)]
struct Cli;

/// The world seed: `system_station_own`'s, whose window around the origin
/// holds a living Neutral station outside the origin's cell.
const SANDBOX_SEED: u32 = 10;
/// The start role the player spawns as: the scavenger's salvage hauler.
const SANDBOX_ROLE: &str = "base/scavenger";
/// What the player holds above the station's price, to trade at it after.
const SPARE_CREDITS: u32 = 50_000;
/// How far from the station a ship gets a hostility line, engine units:
/// 10 km.
const NEARBY_RANGE: f32 = 1_000.0;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    open_world_stage::isolate_the_profile(env!("CARGO_CRATE_NAME"));

    let mut app = nova_protocol::prelude::editor_app(true, None);
    app.add_plugins(OpenWorldStartPlugin {
        seed: SANDBOX_SEED,
        role: SANDBOX_ROLE.to_string(),
    });
    app.init_resource::<Sandbox>();
    let capture = nova_protocol::nova_debug::harness::capturing();
    if !capture {
        app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
            "buy the docked station, then trade with it and chart it",
        ));
    }
    app.add_systems(
        Update,
        drive_the_sandbox.run_if(in_state(GameStates::Playing)),
    );
    if !capture {
        app.add_systems(
            PostUpdate,
            draw_the_station
                .in_set(DiagnosticsSystems)
                .after(TransformSystems::Propagate)
                .run_if(in_state(GameStates::Playing)),
        );
    }

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Update, open_world_stage::hold_the_walk_clock);
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
        if smoke::station_loop() {
            app.add_plugins(nova_protocol::nova_debug::harness::LoopCapturePlugin::default());
        }
    }
    app.add_plugins(smoke::script());

    app.run()
}

/// The sandbox's setup: the dock, then the station once docked.
#[derive(Resource, Default, Debug)]
struct Sandbox {
    dock: StationDock,
    /// The docked station, once the fixture landed.
    station: Option<Entity>,
}

/// Dock at the station, then set the player's balance to its price plus
/// [`SPARE_CREDITS`], once.
fn drive_the_sandbox(world: &mut World) {
    if world.resource::<Sandbox>().station.is_some() {
        return;
    }
    let mut dock = world.resource::<Sandbox>().dock.clone();
    let docked = advance_station_dock(world, &mut dock, "living Neutral station", |station| {
        !station.derelict && station.allegiance == Some(&Allegiance::Neutral)
    });
    world.resource_mut::<Sandbox>().dock = dock;
    let Some((player, station)) = docked else {
        return;
    };
    warm_to_ally(world, station, "station own sandbox");
    let price = station_price(world, station);
    let credits = u32::try_from(price)
        .ok()
        .and_then(|price| price.checked_add(SPARE_CREDITS))
        .unwrap_or_else(|| panic!("station own sandbox: the {price} cr price fits a balance"));
    if let Some(mut balance) = world.get_mut::<ShipCredits>(player) {
        balance.0 = credits;
    }
    world.resource_mut::<Sandbox>().station = Some(station);
    info!(
        "station own sandbox: docked; fixture sets the balance to {credits} cr ({price} cr price)"
    );
}

/// The station's price: see [`station_price_cr`].
fn station_price(world: &World, station: Entity) -> u64 {
    let sections: Vec<&str> = world
        .get::<Children>(station)
        .map(|children| {
            children
                .iter()
                .filter_map(|child| world.get::<SectionBuildConfig>(child))
                .map(|config| config.0.base.id.as_str())
                .collect()
        })
        .unwrap_or_default();
    let empty = ShipInventory::default();
    station_price_cr(
        world.resource::<GameItems>(),
        world.resource::<GameRecipes>(),
        sections,
        world.get::<ShipInventory>(station).unwrap_or(&empty),
        world
            .get::<ShipCredits>(station)
            .map_or(0, |credits| credits.0),
    )
}

/// The colour of a side: the player's green, the Enemy's red, the Neutral
/// side's yellow and no side grey.
fn side_color(side: Option<&Allegiance>) -> Color {
    match side {
        Some(Allegiance::Player) => palette::OK,
        Some(Allegiance::Enemy) => palette::ALERT,
        Some(Allegiance::Neutral) => palette::TARGET,
        None => palette::MUTED,
    }
}

/// A side as the panel reads it: its name, or `none`.
fn side_text(side: Option<&Allegiance>) -> String {
    side.map_or("none".to_string(), |side| format!("{side:?}"))
}

/// The colour of a hostility: hostile red, own green, neutral grey.
fn hostility_color(hostility: HostilityType) -> Color {
    match hostility {
        HostilityType::Hostile => palette::ALERT,
        HostilityType::Own => palette::OK,
        HostilityType::Neutral => palette::MUTED,
    }
}

/// The station ringed by side, a line to each nearby ship by how the
/// station's guns read it, and the panel reading the ownership facts.
#[expect(
    clippy::too_many_arguments,
    reason = "one panel reading the station, the player, the chart and the admission"
)]
fn draw_the_station(
    mut gizmos: Gizmos<DiagnosticsGizmos>,
    mut panel: ResMut<DiagnosticsPanel>,
    sandbox: Res<Sandbox>,
    chart: Option<Res<Chart>>,
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    pricing: Option<Res<GamePricingConsts>>,
    admission: DockAdmission,
    q_station: Query<(
        &GlobalTransform,
        &HullRadius,
        &GeneratedBodyId,
        &Name,
        Option<&Allegiance>,
        HostilityTerms,
        Has<OwnedStationMarker>,
        Has<DerelictShipMarker>,
        &ShipCredits,
        &ShipInventory,
        Option<&TraderMarket>,
        &Children,
    )>,
    q_sections: Query<&SectionBuildConfig>,
    q_player: Query<(Entity, &ShipCredits), With<PlayerSpaceshipMarker>>,
    q_ships: Query<
        (
            Entity,
            &GlobalTransform,
            Option<&Allegiance>,
            HostilityTerms,
        ),
        With<SpaceshipRootMarker>,
    >,
) {
    let Some(station) = sandbox.station else {
        panel.line(format!("setup: {:?}", sandbox.dock.phase));
        return;
    };
    let Ok((
        transform,
        radius,
        id,
        name,
        side,
        (retaliation, civilization),
        owned,
        derelict,
        station_cr,
        stock,
        market,
        children,
    )) = q_station.get(station)
    else {
        panel.line("the station is gone from the window");
        return;
    };
    let centre = transform.translation();
    let station_party = HostilityParty {
        entity: station,
        allegiance: side,
        retaliation,
        civilization,
    };

    // The ring faces the player, so it reads as a circle from the chase
    // camera.
    let player = q_player.single().ok();
    let facing = player
        .and_then(|(player, _)| q_ships.get(player).ok())
        .map_or(Vec3::Y, |(_, at, ..)| at.translation() - centre);
    diagnostics::ring(
        &mut gizmos,
        centre,
        facing,
        radius.0 * 1.1,
        side_color(side),
    );
    for (ship, at, ship_side, (ship_retaliation, ship_civilization)) in &q_ships {
        let at = at.translation();
        if ship == station || at.distance(centre) > NEARBY_RANGE {
            continue;
        }
        let hostility = ship_hostility(
            station_party,
            HostilityParty {
                entity: ship,
                allegiance: ship_side,
                retaliation: ship_retaliation,
                civilization: ship_civilization,
            },
        );
        gizmos.line(centre, at, hostility_color(hostility));
    }

    let civilization = if owned {
        "none (the player's)".to_string()
    } else {
        name.as_str()
            .strip_suffix(" station")
            .unwrap_or("-")
            .to_string()
    };
    panel.detail(format!("station: {} ({id})", name.as_str()));
    panel.detail(format!(
        "side: {}   civilization: {civilization}   OwnedStationMarker: {}",
        side_text(side),
        if owned { "yes" } else { "no" }
    ));
    panel.detail("civilization warmed to Ally by merits at the dock, before the buy".to_string());
    let charted = chart
        .as_deref()
        .and_then(|chart| chart.station(id))
        .map_or("not charted".to_string(), |entry| {
            format!("owned {}, derelict {}", entry.owned, entry.derelict)
        });
    panel.detail(format!("chart: {charted}"));

    let enemy_hostile = ship_hostility(
        station_party,
        HostilityParty {
            entity: Entity::PLACEHOLDER,
            allegiance: Some(&Allegiance::Enemy),
            retaliation: None,
            civilization: None,
        },
    ) == HostilityType::Hostile;
    let enemy_flagged =
        station_admission(side.copied(), derelict, false, owned, enemy_hostile).err();
    let for_player = player.and_then(|(player, _)| admission.refusal(player, station));
    panel.detail(format!(
        "admission: the player {}   an Enemy-flagged ship at a free port {}",
        admits(for_player),
        admits(enemy_flagged)
    ));

    let player_cr = player.map_or(0, |(_, credits)| credits.0);
    panel.line(format!("you: {player_cr} cr"));
    if owned {
        panel.hint("← →", "to the Map, then C for the chart");
    } else {
        panel.hint("TAB", "Stations tab > Buy station");
    }
    let (Some(items), Some(recipes)) = (items.as_deref(), recipes.as_deref()) else {
        panel.label_tinted(
            centre,
            format!("{}\n{}", name.as_str(), side_text(side)),
            side_color(side),
        );
        return;
    };
    let sections = children
        .iter()
        .filter_map(|child| q_sections.get(child).ok())
        .map(|config| config.0.base.id.as_str());
    let price = station_price_cr(items, recipes, sections, stock, station_cr.0);
    panel.label_tinted(
        centre,
        format!(
            "{}\n{}   {}",
            name.as_str(),
            side_text(side),
            if owned {
                "OWNED".to_string()
            } else {
                format!("{price} cr")
            }
        ),
        side_color(side),
    );
    panel.detail(format!(
        "price: {price} cr ({})   player: {player_cr} cr   station: {} cr",
        if owned { "owned" } else { "for sale" },
        station_cr.0
    ));
    let sample = stock
        .stacks()
        .next()
        .map_or("the hold is empty".to_string(), |(item, _)| {
            let design = items.design(item);
            let quote = match (market, pricing.as_deref()) {
                // `price` names the station's sale price here.
                (Some(market), Some(table)) => {
                    nova_protocol::prelude::price(table, design, &market.target, stock.count(item))
                }
                (Some(_), None) => return "the price table is not loaded".to_string(),
                (None, Some(table)) => PriceQuote::reference(table, design),
                (None, None) => PriceQuote::reference(&GamePricingConsts::default(), design),
            };
            let (prices, pays) = if owned {
                (TradePriceType::Owned, 0)
            } else {
                (TradePriceType::Market(quote.price), quote.price.buy_cr(1))
            };
            format!(
                "{prices:?}: a Buy of 1 {item} pays {pays} cr (ask {}, bid {})",
                quote.price.ask_cr, quote.price.bid_cr
            )
        });
    panel.detail(format!("trade prices: {sample}"));
}

/// An admission answer as the panel reads it.
fn admits(refusal: Option<DockRefusalType>) -> String {
    refusal.map_or("admitted".to_string(), |refusal| {
        format!("refused ({refusal:?})")
    })
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            deals::prelude::{STATION_BUY_BUTTON, STATION_BUY_CANCEL_BUTTON},
            pane::InterfacePaneType,
            stations::prelude::{
                STATIONS_DETAIL, STATIONS_ROW_PREFIX, STATIONS_SHOW_ON_MAP, STATIONS_SWITCH,
            },
        },
    };
    use nova_ui::theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID};

    use super::*;

    /// Seconds the world gets to start, stream and dock on a software GPU.
    const SETUP_SECS: f32 = 600.0;
    /// Seconds one UI beat gets.
    const BEAT_SECS: f32 = 240.0;
    /// Frames the scene gets to settle before a scroll or the shot.
    const SETTLE_FRAMES: u32 = 10;
    /// The Stations pane's detail panel, which holds Buy station and
    /// scrolls under the wheel.
    const STATION_PANEL: &str = STATIONS_DETAIL;
    /// The frame the walk shoots.
    const SHOT: &str = "station-own-sandbox.png";
    /// The Stations pane undocked with no station owned: no row.
    const NONE_SHOT: &str = "station-own-sandbox-none.png";
    /// The docked public station, the player able to pay.
    const AFFORDABLE_SHOT: &str = "station-own-sandbox-affordable.png";
    /// The docked public station, the player one credit short.
    const UNAFFORDABLE_SHOT: &str = "station-own-sandbox-unaffordable.png";
    /// The armed buy: Cancel and Confirm.
    const ARMED_SHOT: &str = "station-own-sandbox-armed.png";
    /// Buy station back after Cancel.
    const CANCELLED_SHOT: &str = "station-own-sandbox-cancelled.png";
    /// The owned station from beside it, undocked.
    const REMOTE_SHOT: &str = "station-own-sandbox-owned-remote.png";
    /// The Stations pane the frame after the buy, in the default Phosphor
    /// theme.
    const BOUGHT_SHOT: &str = "station-own-sandbox-bought.png";
    /// The Stations pane of the owned station, Buy station hidden, in the
    /// Hardware theme.
    const OWNED_SHOT: &str = "station-own-sandbox-owned-hardware.png";
    /// Frames the theme switch gets to repaint before the shot.
    const THEME_FRAMES: u32 = 3;
    /// The v0.19.0 post's lead loop, recorded when `NOVA_STATION_LOOP` is
    /// set on an armed run: the bought station's detail, the Switch press
    /// and the station under the player's control.
    const STATION_LOOP: &str = "news-0190-switch-station";
    /// Frames of the bought station's detail before the Switch press.
    const STATION_LOOP_LEAD_FRAMES: u32 = 30;
    /// Seconds of the scene after the interface closes.
    const STATION_LOOP_SCENE_SECS: f32 = 5.0;
    /// Wheel lines out from the switch's framing: six lines are 2.8x the
    /// distance, the station, its port and its rocks in one frame.
    const STATION_LOOP_ZOOM_LINES: u32 = 6;
    /// Frames between two wheel lines, so the pull reads as a move.
    const STATION_LOOP_ZOOM_GAP_FRAMES: u32 = 6;

    /// Whether this run records [`STATION_LOOP`] and ends there.
    pub(super) fn station_loop() -> bool {
        std::env::var_os("NOVA_STATION_LOOP").is_some()
    }

    /// The lead loop: Switch onto the station just bought, close the
    /// interface and hold on the station the player now flies.
    fn record_the_switch(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let script = script
            .step("station own sandbox: open the station loop")
            .on_enter(|world: &mut World| {
                // The F3 labels and lines and the status bar are this
                // example's and a debug build's dress, not the game's.
                if let Some(mut overlays) = world
                    .get_resource_mut::<nova_protocol::nova_debug::hud::overlays::DebugOverlays>(
                ) {
                    overlays.diagnostics = false;
                }
                nova_protocol::nova_debug::harness::hide_status_bar(world);
                loop_start(world, STATION_LOOP);
            })
            .until(frames(STATION_LOOP_LEAD_FRAMES))
            .add()
            .click_named(
                "station own sandbox: switch to the bought station",
                STATIONS_SWITCH,
                when(|world| {
                    the_player(world)
                        .is_some_and(|player| world.get::<OwnedStationMarker>(player).is_some())
                }),
                BEAT_SECS,
            );
        let script = tap(
            script,
            "the interface key to fly the station",
            "interface_toggle",
            pause_is(PauseStates::Unpaused),
        );
        // The wheel pulls the chase camera back as a player would, a line at
        // a time, until the whole station and its rock are in the frame.
        let script = (0..STATION_LOOP_ZOOM_LINES).fold(script, |script, _| {
            script
                .step("station own sandbox: wheel the camera out")
                .on_enter(scroll_lines(-1.0))
                .until(frames(STATION_LOOP_ZOOM_GAP_FRAMES))
                .add()
        });
        script
            .step("station own sandbox: hold on the station")
            .until(elapsed(STATION_LOOP_SCENE_SECS))
            .add()
            .step("station own sandbox: close the station loop")
            .on_enter(|world: &mut World| loop_end(world, STATION_LOOP))
            .until(loop_written(STATION_LOOP))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn docked(world: &World) -> Option<Entity> {
        world.get_resource::<Sandbox>()?.station
    }

    fn pause_is(state: PauseStates) -> Arc<Predicate> {
        when(move |world| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == state)
        })
    }

    fn the_interface_shows(pane: InterfacePaneType) -> Arc<Predicate> {
        when(move |world| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == PauseStates::Interface)
                && world
                    .get_resource::<InterfacePaneType>()
                    .is_some_and(|shown| *shown == pane)
        })
    }

    /// Whether the named node lies inside the Stations detail panel's box, where a
    /// click lands on it.
    fn in_panel(world: &World, name: &str) -> bool {
        match (
            ui_node_rect(world, name),
            ui_node_rect(world, STATION_PANEL),
        ) {
            (Some(node), Some(panel)) => node.min.y >= panel.min.y && node.max.y <= panel.max.y,
            _ => false,
        }
    }

    /// Press and release a key action, one frame each.
    fn tap(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        action: &'static str,
        landed: Arc<Predicate>,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("station own sandbox: press {label}"))
            .on_enter(press_action(action))
            .until(frames(1))
            .add()
            .step(format!("station own sandbox: let {label} up"))
            .on_enter(release_action(action))
            .until(landed)
            .deadline(BEAT_SECS)
            .add()
    }

    fn the_player(world: &World) -> Option<Entity> {
        world
            .try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?
            .single(world)
            .ok()
    }

    fn player_docked(world: &World) -> bool {
        the_player(world).is_some_and(|player| world.get::<DockedShip>(player).is_some())
    }

    /// Whether the named node is disabled; `None` while no node has it.
    fn disabled(world: &World, name: &str) -> Option<bool> {
        world
            .try_query::<(&Name, Has<bevy::ui::InteractionDisabled>)>()?
            .iter(world)
            .find(|(found, _)| found.as_str() == name)
            .map(|(_, disabled)| disabled)
    }

    /// Whether any Stations list row stands.
    fn any_row(world: &World) -> bool {
        world.try_query::<&Name>().is_some_and(|mut names| {
            names
                .iter(world)
                .any(|name| name.as_str().starts_with(STATIONS_ROW_PREFIX))
        })
    }

    /// Set the player's balance to the docked station's price plus `spare`.
    fn set_the_balance(world: &mut World, spare: i64) {
        let station = docked(world).expect("station own sandbox: docked");
        let price = i64::try_from(station_price(world, station)).expect("a price fits an i64");
        let credits = u32::try_from(price + spare).expect("the balance fits a u32");
        let player = the_player(world).expect("station own sandbox: a player");
        world
            .get_mut::<ShipCredits>(player)
            .expect("station own sandbox: the player has a balance")
            .0 = credits;
        info!("station own sandbox: the balance is {credits} cr ({price} cr price)");
    }

    fn not_owned(world: &World) -> bool {
        docked(world).is_some_and(|station| world.get::<OwnedStationMarker>(station).is_none())
    }

    /// Buy station's box on screen before its first press.
    #[derive(Resource)]
    struct BuyBox(Rect);

    /// The box on screen of the node named `name`.
    fn the_box(world: &World, name: &str) -> Rect {
        ui_node_rect(world, name)
            .unwrap_or_else(|| panic!("station own sandbox: {name} is laid out"))
    }

    /// The first press put Confirm over all of Buy station's box, with Cancel
    /// clear of it, and bought nothing.
    fn assert_confirm_stands_in_the_box(world: &mut World) {
        let buy = world.resource::<BuyBox>().0;
        let confirm = the_box(world, STATION_BUY_BUTTON);
        assert!(
            confirm.contains(buy.min) && confirm.contains(buy.max),
            "station own sandbox: Confirm {confirm:?} covers Buy station's box {buy:?}"
        );
        let cancel = the_box(world, STATION_BUY_CANCEL_BUTTON);
        assert!(
            cancel.max.x <= buy.min.x,
            "station own sandbox: Cancel {cancel:?} stands at the left of Confirm {buy:?}"
        );
        assert!(
            not_owned(world),
            "station own sandbox: the first press buys nothing"
        );
        info!("station own sandbox: PASS Confirm {confirm:?} covers Buy station's {buy:?}");
    }

    /// Shoot `name` after the scene settles.
    fn shot(
        script: AutopilotPlugin<GameStates>,
        name: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("station own sandbox: settle before {name}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("station own sandbox: shoot {name}"))
            .on_enter(move |world: &mut World| shoot(world, name))
            .until(shot_written(name))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }

    /// Open the interface on the Stations tab.
    fn open_stations(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        tap(
            script,
            "the interface key",
            "interface_toggle",
            pause_is(PauseStates::Interface),
        )
        .click_named(
            "station own sandbox: open the Stations tab",
            "InterfaceTabStations",
            the_interface_shows(InterfacePaneType::Stations),
            BEAT_SECS,
        )
        .step("station own sandbox: settle the lists")
        .until(frames(SETTLE_FRAMES))
        .add()
    }

    /// The station is the player's: owned, on the Player side and named as
    /// the player's.
    fn assert_the_players(world: &mut World) {
        let station = docked(world).expect("station own sandbox: docked");
        assert!(
            world.get::<OwnedStationMarker>(station).is_some(),
            "station own sandbox: owned"
        );
        assert_eq!(
            world.get::<Allegiance>(station),
            Some(&Allegiance::Player),
            "station own sandbox: on the player's side"
        );
        assert_eq!(
            world.get::<Name>(station).map(Name::as_str),
            Some(OWNED_STATION_NAME),
            "station own sandbox: named as the player's"
        );
        info!("station own sandbox: PASS the bought station is the player's");
    }

    /// The smoke walk: the empty list on the way, then dock, the affordable
    /// and the unaffordable buy, Cancel, Confirm, the owned station docked
    /// and from beside it, and the overlay.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("station own sandbox: leave the starting station")
            .until(when(|world| {
                world.get_resource::<Sandbox>().is_some_and(|sandbox| {
                    matches!(
                        sandbox.dock.phase,
                        StationDockPhaseType::Returning | StationDockPhaseType::Jumped
                    )
                }) && !player_docked(world)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Sandbox>()))
            .deadline(SETUP_SECS)
            .add();
        let script = open_stations(script)
            .step("station own sandbox: no station qualifies for the list")
            .until(when(|world| !player_docked(world) && !any_row(world)))
            .deadline(BEAT_SECS)
            .add();
        let script = shot(script, NONE_SHOT);
        let script = tap(
            script,
            "the interface key to fly on",
            "interface_toggle",
            pause_is(PauseStates::Unpaused),
        )
        .step("station own sandbox: dock at the station")
        .until(when(|world| docked(world).is_some()))
        .diagnose(|world| format!("{:?}", world.get_resource::<Sandbox>()))
        .deadline(SETUP_SECS)
        .add()
        .step("station own sandbox: settle the dock")
        .until(frames(SETTLE_FRAMES))
        .add();
        let script = open_stations(script)
            .step("station own sandbox: scroll the buy into view")
            .each(|world, _, frame| {
                keep_hovering_named(STATION_PANEL)(world);
                if frame % 2 == 1 && !in_panel(world, STATION_BUY_BUTTON) {
                    scroll_lines(-1.0)(world);
                }
            })
            .until(when(|world| in_panel(world, STATION_BUY_BUTTON)))
            .deadline(BEAT_SECS)
            .add()
            .step("station own sandbox: Buy station is enabled while the player can pay")
            .until(when(|world| {
                disabled(world, STATION_BUY_BUTTON) == Some(false)
            }))
            .deadline(BEAT_SECS)
            .add();
        let script = shot(script, AFFORDABLE_SHOT)
            .step("station own sandbox: set the balance one credit short")
            .on_enter(|world: &mut World| set_the_balance(world, -1))
            .until(when(|world| {
                disabled(world, STATION_BUY_BUTTON) == Some(true)
            }))
            .deadline(BEAT_SECS)
            .add();
        let script = shot(script, UNAFFORDABLE_SHOT)
            .step("station own sandbox: set the balance back")
            .on_enter(|world: &mut World| {
                set_the_balance(world, i64::from(SPARE_CREDITS));
            })
            .until(when(|world| {
                disabled(world, STATION_BUY_BUTTON) == Some(false)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("station own sandbox: note Buy station's box")
            .on_enter(|world: &mut World| {
                let buy = the_box(world, STATION_BUY_BUTTON);
                world.insert_resource(BuyBox(buy));
            })
            .add()
            .click_named(
                "station own sandbox: ask to buy the station",
                STATION_BUY_BUTTON,
                ui_node_present(STATION_BUY_CANCEL_BUTTON),
                BEAT_SECS,
            );
        let script = shot(script, ARMED_SHOT)
            .step("station own sandbox: Confirm covers Buy station's box")
            .on_enter(assert_confirm_stands_in_the_box)
            .add()
            .click_named(
                "station own sandbox: cancel the buy",
                STATION_BUY_CANCEL_BUTTON,
                when(|world| {
                    !ui_node_present(STATION_BUY_CANCEL_BUTTON)(world)
                        && disabled(world, STATION_BUY_BUTTON) == Some(false)
                        && not_owned(world)
                }),
                BEAT_SECS,
            );
        let script = shot(script, CANCELLED_SHOT)
            .click_named(
                "station own sandbox: ask to buy the station again",
                STATION_BUY_BUTTON,
                ui_node_present(STATION_BUY_CANCEL_BUTTON),
                BEAT_SECS,
            )
            .click_named(
                "station own sandbox: confirm the buy",
                STATION_BUY_BUTTON,
                when(|world| {
                    docked(world)
                        .is_some_and(|station| world.get::<OwnedStationMarker>(station).is_some())
                }),
                BEAT_SECS,
            )
            .step("station own sandbox: check the station is the player's")
            .on_enter(assert_the_players)
            .add()
            .step("station own sandbox: shoot the panel after the buy")
            .on_enter(|world: &mut World| shoot(world, BOUGHT_SHOT))
            .until(shot_written(BOUGHT_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("station own sandbox: switch to the Hardware theme")
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = HARDWARE_THEME_ID.to_string();
            })
            .until(frames(THEME_FRAMES))
            .add()
            .step("station own sandbox: Buy station is hidden for the owned station")
            .until(when(|world| {
                world
                    .try_query::<(&Name, &Node)>()
                    .and_then(|mut query| {
                        query
                            .iter(world)
                            .find(|(name, _)| name.as_str() == STATION_BUY_BUTTON)
                            .map(|(_, node)| node.display == Display::None)
                    })
                    .unwrap_or(true)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("station own sandbox: shoot the owned station")
            .on_enter(|world: &mut World| shoot(world, OWNED_SHOT))
            .until(shot_written(OWNED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("station own sandbox: switch back to the Phosphor theme")
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
            })
            .until(frames(THEME_FRAMES))
            .add();
        if station_loop() {
            return record_the_switch(script);
        }
        let script = tap(
            script,
            "the interface key to undock",
            "interface_toggle",
            pause_is(PauseStates::Unpaused),
        );
        let script = tap(
            script,
            "the docking key",
            "dock",
            when(|world| !player_docked(world)),
        );
        let script = open_stations(script)
            .step("station own sandbox: the owned station's hub from beside it")
            .until(when(|world| {
                !player_docked(world)
                    && any_row(world)
                    && ui_node_present(STATIONS_SHOW_ON_MAP)(world)
                    && !ui_node_present(STATION_BUY_BUTTON)(world)
            }))
            .deadline(BEAT_SECS)
            .add();
        let script = shot(script, REMOTE_SHOT);
        tap(
            script,
            "the interface key again",
            "interface_toggle",
            pause_is(PauseStates::Unpaused),
        )
        .step("station own sandbox: settle")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("station own sandbox: shoot the overlay")
        .on_enter(|world: &mut World| shoot(world, SHOT))
        .until(shot_written(SHOT))
        .deadline(SHOT_DEADLINE_SECS)
        .add()
    }
}
