//! management_tab_sandbox: the Management tab by hand, docked at a station
//! you do not own, with a station you own 4 km off and a ship in your fleet.
//!
//! The void is `shared/management_void.rs`'s, whose module doc lists the
//! DISCLOSED FIXTURE STATE: SHOP, a living station you dock at and do not
//! own; HOME, a station you own 4 km off, with a trader and a patrol on its
//! books, a line making Alloy plate and keep targets over and under its
//! hold; and the Escort, your own ship in your fleet on no roster.
//!
//! What to try:
//!
//! 1. `Tab`, then the Management tab: SHOP leads the station list tagged
//!    DOCKED, with what it sells, its Workers and Buy station; HOME follows
//!    with its ships at work, its hold fill and its balance;
//! 2. pick HOME: Credits with a step and In and Out; Ships with each ship's
//!    job, state, cargo, fee and Repeat; Production with its recipe list,
//!    its bar and its inputs against the hold; Stock with each item's keep
//!    target, `-` and `+`, what the trader sells and buys, and Add item.
//!    Trade, Buy, Hire and Board do not show: you are not docked there;
//! 3. the Ship pane's Fleet block: Hold stops the Escort where it is, Follow
//!    brings it back, Dock at sends it to HOME; Assign to puts it on HOME's
//!    books for its fee from HOME's balance;
//! 4. back in Management, pick SHOP and Buy station: the same row turns into
//!    SHOP's books;
//! 5. undock (the docking key) and open the tab again: the owned stations
//!    lead the list.
//!
//! The diagnostics layer (F3) is on at start: the panel keeps your balance,
//! HOME's balance and roster, and the Escort's helm order.
//!
//! ```text
//! nix develop --command cargo run --example management_tab_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk opens the Management tab once docked, checks SHOP leads the list,
//! shoots `management-tab-sandbox.png` with `NOVA_CAPTURE=1`, and exits.
//! `system_management_tab` walks every verb.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "shared/management_void.rs"]
mod management_void;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use clap::Parser;
use diagnostics::DiagnosticsPanel;
use management_void::{credits_of, escort, home_books, player_credits, HOME_ID, SHOP_ID};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

#[derive(Parser)]
#[command(name = "management_tab_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "The Management tab by hand: docked at a station you do not own, with a station and \
             a ship you own 4 km off",
    long_about = None
)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(management_void::plugin)
        .build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "Tab, Management: SHOP docked, HOME yours from afar. Ship pane: your fleet.",
    ));
    app.add_systems(
        PostUpdate,
        draw_the_books
            .in_set(diagnostics::DiagnosticsSystems)
            .run_if(in_state(GameStates::Playing)),
    );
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

/// The balances, HOME's roster and the Escort's helm order on the panel.
fn draw_the_books(world: &mut World) {
    let mut lines = vec![
        format!("Your ship: {} cr", player_credits(world)),
        format!("SHOP: {} cr", credits_of(world, SHOP_ID)),
        format!("HOME: {} cr", credits_of(world, HOME_ID)),
    ];
    if let Some(books) = home_books(world) {
        for (worker, record) in &books.workers {
            lines.push(format!(
                "  {worker}: fee {} cr, Repeat {}, {}",
                record.fee_cr,
                if record.repeat { "on" } else { "off" },
                if record.short { "short" } else { "paid" }
            ));
        }
    }
    let order = escort(world).map(|escort| {
        world
            .get::<ShipHelmOrder>(escort)
            .map_or("follow".to_string(), |order| order.key.clone())
    });
    if let Some(order) = order {
        lines.push(format!("Escort: {order}"));
    }
    let mut panel = world.resource_mut::<DiagnosticsPanel>();
    for line in lines {
        panel.line(line);
    }
}

mod smoke {
    use std::sync::Arc;

    use management_void::Staging;
    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{management::MANAGEMENT_ROW_PREFIX, pane::InterfacePaneType},
    };

    use super::*;

    /// Seconds the walk gives the void to load, land and dock.
    const LOAD_SECS: f32 = 180.0;
    /// Seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames the list gets to settle before the check and the shot.
    const SETTLE_FRAMES: u32 = 10;
    /// The frame the walk shoots.
    const SHOT: &str = "management-tab-sandbox.png";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The first row is SHOP's, tagged DOCKED.
    fn assert_shop_leads(world: &mut World) {
        let first = format!("{MANAGEMENT_ROW_PREFIX}0");
        let mut named = world.query::<(Entity, &Name)>();
        let row = named
            .iter(world)
            .find(|(_, name)| name.as_str() == first)
            .map(|(entity, _)| entity)
            .expect("management_tab_sandbox: the list has a first row");
        let mut texts = Vec::new();
        let mut stack = vec![row];
        while let Some(entity) = stack.pop() {
            if let Some(text) = world.get::<Text>(entity) {
                texts.push(text.0.clone());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter());
            }
        }
        assert!(
            texts.iter().any(|t| t == "SHOP") && texts.iter().any(|t| t == "DOCKED"),
            "management_tab_sandbox: SHOP leads the list, docked: {texts:?}"
        );
        info!("management_tab_sandbox: PASS SHOP leads the list, docked");
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        AutopilotPlugin::<GameStates>::new()
            .step("management tab sandbox: load the void and dock")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.docked)
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("management tab sandbox: open the Management tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Management);
            })
            .until(ui_node_present(format!("{MANAGEMENT_ROW_PREFIX}1")))
            .deadline(BEAT_SECS)
            .add()
            .step("management tab sandbox: settle the list")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("management tab sandbox: check the list")
            .on_enter(assert_shop_leads)
            .add()
            .step("management tab sandbox: shoot the pane")
            .on_enter(|world: &mut World| shoot(world, SHOT))
            .until(shot_written(SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }
}
