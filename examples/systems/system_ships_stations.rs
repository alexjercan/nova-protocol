//! system_ships_stations: the TAB interface's Ships and Stations tabs, from
//! a dock at a station the player does not own, to a station the player
//! owns 4 km off, the fleet's orders, and back undocked.
//!
//! The void is `shared/ships_stations_void.rs`'s base cast: SHOP, a living
//! station the player does not own, where the player's tender docks; HOME, a
//! station the player owns 4 km off with two workers on its books, a running
//! slot, and a trader and a patrol at work; and the Escort, an owned ship in
//! the player's fleet on no roster. Its module doc lists the DISCLOSED
//! FIXTURE STATE. Nothing streams: the subjects are the Stations pane
//! (`nova_interface::stations`), the Ships pane (`nova_interface::ships`),
//! the station ledger's Transfer, Make and Assign (`StationLedgerCommand`)
//! and the fleet orders (`FleetOrderCommand`), all driven through the panes'
//! controls.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: the stations list pins the docked station and lists the owned stations` | docked at SHOP, the list reads SHOP then HOME, SHOP tagged Docked; SHOP's detail shows Buy station |
//! | 2 | `outcome: a remote owned station takes a typed transfer and refuses one it cannot pay` | at HOME, a typed 10,000 moves In from the player to HOME; a typed amount past HOME's balance disables Out |
//! | 3 | `outcome: a remote owned station takes recipe edits` | Show in Production opens HOME's slots; slot 1's recipe select switches it to Docking collar and back to Alloy plate |
//! | 4 | `outcome: an owned escort holds and follows from the Ships pane` | the Escort's Hold puts a `fleet_hold` helm order on it; Follow takes it off |
//! | 5 | `outcome: an assign puts an owned ship on a roster for its fee` | the Escort's Assign puts it on HOME's Trade run, off the fleet, Repeat off, and HOME pays its fee |
//! | 6 | `outcome: a bought docked station turns into its books in place` | Buy station on SHOP makes SHOP the player's, and the same row's detail shows Credits with In |
//! | 7 | `outcome: undocked the stations list leads with the owned stations` | after an undock no row is tagged Docked and the first row is an owned station |
//!
//! With `NOVA_CAPTURE=1` it shoots each state:
//! `ships-stations-docked-unowned.png`, `ships-stations-remote.png`,
//! `ships-stations-fleet.png`, `ships-stations-docked-owned.png` and
//! `ships-stations-undocked.png`.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_ships_stations --features debug
//! # look for: `ships stations: PASS undocked the list leads with the owned stations`,
//! #           `autopilot: cycle complete, no panic`
//! ```

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "../playable/shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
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
#[command(name = "system_ships_stations")]
#[command(version = "1.0.0")]
#[command(
    about = "The Ships and Stations tabs docked at a station you do not own, at a station you \
             own from afar, the fleet's orders, after buying the docked station, and undocked. \
             Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(ships_stations_void::plugin)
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
            production::prelude::PRODUCTION_RECIPE,
            ships::prelude::{
                SHIPS_ASSIGN, SHIPS_ASSIGN_PICK, SHIPS_FOLLOW, SHIPS_HOLD, SHIPS_ROW_PREFIX,
            },
            stations::prelude::{
                STATIONS_CREDITS, STATIONS_DETAIL, STATIONS_IN, STATIONS_OUT, STATIONS_ROW_PREFIX,
                STATIONS_SHOW_PRODUCTION,
            },
        },
        nova_world_base::prelude::FLEET_HOLD_KEY,
    };
    use nova_ui::prelude::TextFieldValue;

    use super::{
        ships_stations_void::{
            body_id, credits_of, escort, home_books, player_credits, staged, Staging, ESCORT_ID,
            HOME_CREDITS, HOME_ID, HOME_RECIPE, PLAYER_CREDITS, SHOP_ID,
        },
        *,
    };

    /// Real seconds the void gets to load, land and dock on lavapipe.
    const LOAD_SECS: f32 = 180.0;
    /// Real seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames the lists get to settle before a check or a shot.
    const SETTLE_FRAMES: u32 = 10;
    /// The amount the walk types and moves In.
    const MOVED_CR: u32 = 10_000;
    /// An amount past HOME's balance after the move, within the player's.
    const PAST_HOME_CR: u32 = 1_000_000;
    /// The recipe the walk switches HOME's slot to and back from.
    const OTHER_RECIPE: &str = "base/docking_collar";

    const DOCKED_UNOWNED_SHOT: &str = "ships-stations-docked-unowned.png";
    const STATION_REMOTE_SHOT: &str = "ships-stations-remote.png";
    const FLEET_SHOT: &str = "ships-stations-fleet.png";
    const DOCKED_OWNED_SHOT: &str = "ships-stations-docked-owned.png";
    const UNDOCKED_SHOT: &str = "ships-stations-undocked.png";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn station_row(name: &str) -> String {
        format!("{STATIONS_ROW_PREFIX}{name}")
    }

    fn ship_row(name: &str) -> String {
        format!("{SHIPS_ROW_PREFIX}{name}")
    }

    /// The Stations list's rows, top down, by station name.
    /// A query's order is the entities' storage order, so this walks the
    /// list's children instead.
    fn station_rows(world: &World) -> Vec<String> {
        let Some(mut named) = world.try_query::<(Entity, &Name)>() else {
            return Vec::new();
        };
        let Some(list) = named
            .iter(world)
            .find(|(_, name)| name.as_str() == "StationsList")
            .map(|(entity, _)| entity)
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut stack = vec![list];
        while let Some(entity) = stack.pop() {
            if let Some(row) = world
                .get::<Name>(entity)
                .and_then(|name| name.as_str().strip_prefix(STATIONS_ROW_PREFIX))
            {
                out.push(row.to_string());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        out
    }

    /// The texts under the UI node named `name`, depth first.
    fn texts_under(world: &World, name: &str) -> Vec<String> {
        let Some(mut named) = world.try_query::<(Entity, &Name)>() else {
            return Vec::new();
        };
        let Some(root) = named
            .iter(world)
            .find(|(_, found)| found.as_str() == name)
            .map(|(entity, _)| entity)
        else {
            return Vec::new();
        };
        let mut out = Vec::new();
        let mut stack = vec![root];
        while let Some(entity) = stack.pop() {
            if let Some(text) = world.get::<Text>(entity) {
                out.push(text.0.clone());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        out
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
                .expect("ships stations: the Credits field is up");
            let mut value = world
                .get_mut::<TextFieldValue>(entity)
                .expect("ships stations: the Credits field holds a value");
            value.0 = amount.to_string();
        }
    }

    /// The Escort's helm order key, if it holds one.
    fn escort_order(world: &World) -> Option<String> {
        let escort = escort(world)?;
        world
            .get::<ShipHelmOrder>(escort)
            .map(|order| order.key.clone())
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

    /// Whether HOME's first slot runs `recipe`.
    fn home_makes(world: &World, recipe: &str) -> bool {
        home_books(world)
            .and_then(|books| books.slots.first()?.make.as_ref())
            .is_some_and(|make| make.to_string() == recipe)
    }

    /// The name of a select's list row for `option`.
    fn option(option: &str) -> String {
        format!("Select Option {option}")
    }

    fn shoot_step(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        shot: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("ships stations: settle before {label}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("ships stations: shoot {label}"))
            .on_enter(move |world: &mut World| shoot(world, shot))
            .until(shot_written(shot))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }

    /// Claim 1.
    fn assert_the_list(world: &mut World) {
        let rows = station_rows(world);
        assert_eq!(
            rows,
            ["SHOP", "HOME"],
            "ships stations: SHOP leads, then HOME"
        );
        let shop = texts_under(world, &station_row("SHOP"));
        assert!(
            shop.iter().any(|t| t == "DOCKED") && !shop.iter().any(|t| t == "OWNED"),
            "ships stations: SHOP is docked and not owned: {shop:?}"
        );
        let home = texts_under(world, &station_row("HOME"));
        assert!(
            home.iter().any(|t| t == "OWNED") && !home.iter().any(|t| t == "DOCKED"),
            "ships stations: HOME is owned and not docked: {home:?}"
        );
        assert!(
            ui_node_rect(world, STATION_BUY_BUTTON).is_some(),
            "ships stations: SHOP's detail shows Buy station"
        );
        nova_probe::probe_marker(
            world,
            "outcome: the stations list pins the docked station and lists the owned stations",
            serde_json::json!({ "rows": rows }),
        );
        info!("ships stations: PASS the list pins the docked station: {rows:?}");
    }

    /// Claim 2.
    fn assert_the_transfer(world: &mut World) {
        assert_eq!(
            player_credits(world),
            PLAYER_CREDITS - MOVED_CR,
            "ships stations: the player paid the typed amount"
        );
        assert_eq!(credits_of(world, HOME_ID), HOME_CREDITS + MOVED_CR);
        assert_eq!(
            disabled(world, STATIONS_OUT),
            Some(true),
            "ships stations: HOME cannot pay {PAST_HOME_CR} Out"
        );
        assert_eq!(disabled(world, STATIONS_IN), Some(false));
        nova_probe::probe_marker(
            world,
            "outcome: a remote owned station takes a typed transfer and refuses one it cannot pay",
            serde_json::json!({ "moved_cr": MOVED_CR, "refused_cr": PAST_HOME_CR }),
        );
        info!("ships stations: PASS HOME took {MOVED_CR} cr from 4 km off");
    }

    /// Claim 3.
    fn assert_the_edits(world: &mut World) {
        assert!(home_makes(world, HOME_RECIPE));
        nova_probe::probe_marker(
            world,
            "outcome: a remote owned station takes recipe edits",
            serde_json::json!({ "via": OTHER_RECIPE }),
        );
        info!("ships stations: PASS HOME's slot took two recipe picks");
    }

    /// Claim 4.
    fn assert_follow(world: &mut World) {
        assert_eq!(
            escort_order(world),
            None,
            "ships stations: Follow clears Hold"
        );
        nova_probe::probe_marker(
            world,
            "outcome: an owned escort holds and follows from the Ships pane",
            serde_json::json!({ "hold_key": FLEET_HOLD_KEY }),
        );
        info!("ships stations: PASS the Escort held and followed again");
    }

    /// HOME's balance before the assign.
    #[derive(Resource)]
    struct BeforeAssign(u32);

    /// Claim 5. HOME's own workers may start a run, and pay its fee, in
    /// the same beat, so the drop is at least the Escort's fee.
    fn assert_the_assign(world: &mut World) {
        let before = world.resource::<BeforeAssign>().0;
        let record = home_books(world)
            .and_then(|books| books.workers.get(&body_id(ESCORT_ID)))
            .cloned()
            .expect("ships stations: HOME's books name the Escort");
        let escort = escort(world).expect("ships stations: the Escort is up");
        assert!(
            !record.repeat && record.fee_cr > 0,
            "ships stations: one run, Repeat off: {record:?}"
        );
        assert!(
            before.saturating_sub(credits_of(world, HOME_ID)) >= record.fee_cr,
            "ships stations: HOME paid the Escort's fee"
        );
        assert_eq!(
            world
                .get::<StationAssignment>(escort)
                .map(|a| a.run.clone()),
            Some(WorkerRunType::Trade),
            "ships stations: the Escort works HOME's Trade run"
        );
        assert!(
            world.get::<PlayerFleetMarker>(escort).is_none(),
            "ships stations: the Escort left the fleet"
        );
        nova_probe::probe_marker(
            world,
            "outcome: an assign puts an owned ship on a roster for its fee",
            serde_json::json!({ "fee_cr": record.fee_cr }),
        );
        info!(
            "ships stations: PASS the Escort joined HOME's roster for {} cr",
            record.fee_cr
        );
    }

    /// Claim 6.
    fn assert_owned_in_place(world: &mut World) {
        let shop = staged(world, SHOP_ID).expect("ships stations: SHOP is up");
        assert!(world.get::<OwnedStationMarker>(shop).is_some());
        // A bought station drops its civilization's name for
        // OWNED_STATION_NAME, so its row is renamed with it.
        let row = texts_under(world, &station_row(OWNED_STATION_NAME));
        assert!(
            row.iter().any(|t| t == "DOCKED") && row.iter().any(|t| t == "OWNED"),
            "ships stations: the bought station still leads, docked and owned: {row:?}"
        );
        assert_eq!(
            station_rows(world).first().map(String::as_str),
            Some(OWNED_STATION_NAME)
        );
        assert!(ui_node_rect(world, STATIONS_IN).is_some());
        assert!(
            ui_node_rect(world, STATION_BUY_BUTTON).is_none(),
            "ships stations: no Buy station on an owned station"
        );
        nova_probe::probe_marker(
            world,
            "outcome: a bought docked station turns into its books in place",
            serde_json::json!({ "row": row }),
        );
        info!("ships stations: PASS the bought SHOP leads as {OWNED_STATION_NAME} with its books");
    }

    /// Claim 7.
    fn assert_undocked(world: &mut World) {
        let rows = station_rows(world);
        let texts: Vec<String> = rows
            .iter()
            .flat_map(|row| texts_under(world, &station_row(row)))
            .collect();
        assert!(
            texts.iter().all(|text| text != "DOCKED"),
            "ships stations: no row is docked: {texts:?}"
        );
        assert!(
            texts_under(world, &station_row(&rows[0]))
                .iter()
                .any(|t| t == "OWNED"),
            "ships stations: row 0 is an owned station: {rows:?}"
        );
        nova_probe::probe_marker(
            world,
            "outcome: undocked the stations list leads with the owned stations",
            serde_json::json!({ "rows": rows }),
        );
        info!("ships stations: PASS undocked the list leads with the owned stations");
    }

    /// The walk.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("ships stations: load the void, land the fixture and dock")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.docked)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Staging>()))
            .deadline(LOAD_SECS)
            .add()
            .step("ships stations: open the Stations tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Stations);
            })
            .until(ui_node_present(station_row("HOME")))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations: settle the list")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations: check the list")
            .on_enter(assert_the_list)
            .add();
        let script = shoot_step(script, "docked at SHOP", DOCKED_UNOWNED_SHOT)
            .click_named(
                "ships stations: pick HOME",
                &station_row("HOME"),
                ui_node_present(STATIONS_IN),
                BEAT_SECS,
            )
            .step("ships stations: type the amount")
            .on_enter(type_amount(MOVED_CR))
            .until(when(|world| disabled(world, STATIONS_IN) == Some(false)))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "ships stations: move credits in",
                STATIONS_IN,
                when(|world| player_credits(world) == PLAYER_CREDITS - MOVED_CR),
                BEAT_SECS,
            )
            .step("ships stations: type an amount past HOME's balance")
            .on_enter(type_amount(PAST_HOME_CR))
            .until(when(|world| disabled(world, STATIONS_OUT) == Some(true)))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations: check the transfer")
            .on_enter(assert_the_transfer)
            .add();
        let script = shoot_step(script, "HOME from afar", STATION_REMOTE_SHOT)
            .click_named(
                "ships stations: show HOME in Production",
                STATIONS_SHOW_PRODUCTION,
                ui_node_present(PRODUCTION_RECIPE),
                BEAT_SECS,
            )
            .click_named(
                "ships stations: open the slot's recipe list",
                PRODUCTION_RECIPE,
                ui_node_present(option("Docking collar")),
                BEAT_SECS,
            )
            .click_named(
                "ships stations: run Docking collar",
                &option("Docking collar"),
                when(|world| home_makes(world, OTHER_RECIPE)),
                BEAT_SECS,
            )
            .click_named(
                "ships stations: open the slot's recipe list again",
                PRODUCTION_RECIPE,
                ui_node_present(option("Alloy plate")),
                BEAT_SECS,
            )
            .click_named(
                "ships stations: run Alloy plate again",
                &option("Alloy plate"),
                when(|world| home_makes(world, HOME_RECIPE)),
                BEAT_SECS,
            )
            .step("ships stations: check the edits")
            .on_enter(assert_the_edits)
            .add()
            .step("ships stations: open the Ships tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Ships);
            })
            .until(ui_node_present(ship_row("Escort")))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "ships stations: pick the Escort",
                &ship_row("Escort"),
                ui_node_present(SHIPS_HOLD),
                BEAT_SECS,
            )
            .click_named(
                "ships stations: hold the Escort",
                SHIPS_HOLD,
                when(|world| escort_order(world).as_deref() == Some(FLEET_HOLD_KEY)),
                BEAT_SECS,
            );
        let script = shoot_step(script, "the fleet", FLEET_SHOT)
            .click_named(
                "ships stations: the Escort follows again",
                SHIPS_FOLLOW,
                when(|world| escort_order(world).is_none()),
                BEAT_SECS,
            )
            .step("ships stations: check Follow")
            .on_enter(assert_follow)
            .add()
            .step("ships stations: note HOME's balance")
            .on_enter(|world: &mut World| {
                let before = credits_of(world, HOME_ID);
                world.insert_resource(BeforeAssign(before));
            })
            .add()
            .click_named(
                "ships stations: open the Assign list",
                SHIPS_ASSIGN_PICK,
                ui_node_present(option("HOME Trade")),
                BEAT_SECS,
            )
            .click_named(
                "ships stations: pick HOME's Trade run",
                &option("HOME Trade"),
                when(|world| disabled(world, SHIPS_ASSIGN) == Some(false)),
                BEAT_SECS,
            )
            .click_named(
                "ships stations: assign the Escort",
                SHIPS_ASSIGN,
                when(|world| {
                    home_books(world)
                        .is_some_and(|books| books.workers.contains_key(&body_id(ESCORT_ID)))
                }),
                BEAT_SECS,
            )
            .step("ships stations: let the assign land")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations: check the assign")
            .on_enter(assert_the_assign)
            .add()
            .step("ships stations: back to the Stations tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Stations);
            })
            .until(ui_node_present(station_row("SHOP")))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "ships stations: pick SHOP",
                &station_row("SHOP"),
                ui_node_present(STATION_BUY_BUTTON),
                BEAT_SECS,
            )
            .click_named(
                "ships stations: ask to buy SHOP",
                STATION_BUY_BUTTON,
                ui_node_present(STATION_BUY_ASK),
                BEAT_SECS,
            )
            .click_named(
                "ships stations: confirm the buy",
                STATION_BUY_BUTTON,
                when(|world| {
                    staged(world, SHOP_ID)
                        .is_some_and(|shop| world.get::<OwnedStationMarker>(shop).is_some())
                }),
                BEAT_SECS,
            )
            .step("ships stations: the same row turns owned")
            .until(ui_node_present(STATIONS_IN))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations: settle the owned row")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations: check the owned row")
            .on_enter(assert_owned_in_place)
            .add();
        let script = shoot_step(script, "SHOP bought", DOCKED_OWNED_SHOT)
            .step("ships stations: close the interface and undock")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
                let player =
                    station_void::player_root(world).expect("ships stations: the player is up");
                world.trigger(DockingReleaseRequest { entity: player });
            })
            .until(when(|world| !player_docked(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations: reopen the Stations tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Stations);
            })
            .until(ui_node_present(STATIONS_DETAIL))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations: settle the undocked list")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations: check the undocked list")
            .on_enter(assert_undocked)
            .add();
        shoot_step(script, "undocked", UNDOCKED_SHOT)
    }
}
