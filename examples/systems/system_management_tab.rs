//! system_management_tab: the TAB interface's Management tab, from a dock at
//! a station the player does not own, to a station the player owns 4 km
//! off, the fleet's orders in the Ship pane, and back undocked.
//!
//! The void is `shared/management_void.rs`'s: SHOP, a living station the
//! player does not own, where the player's tender docks; HOME, a station the
//! player owns 4 km off with two workers on its books, a running line, keep
//! targets over and under its hold, and a trader and a patrol at work; and
//! the Escort, an owned ship in the player's fleet on no roster. Its module
//! doc lists the DISCLOSED FIXTURE STATE. Nothing streams: the subjects are
//! the Management pane (`nova_interface::management`), the Ship pane's Fleet
//! block (`nova_interface::ship`), the station ledger's Transfer, Keep, Make
//! and Assign (`StationLedgerCommand`) and the fleet orders
//! (`FleetOrderCommand`), all driven through the panes' controls.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: the list pins the docked station and lists the owned stations` | docked at SHOP, row 0 is SHOP tagged DOCKED, row 1 is HOME with its ships and hold, and no ship has a row; SHOP's row shows the Buy station button |
//! | 2 | `outcome: a remote owned station takes a picked transfer and hides the docked verbs` | HOME's detail has no Trade and no docked blocks; with the 10,000 step picked, In moves 10,000 cr from the player to HOME |
//! | 3 | `outcome: a remote owned station takes keep and recipe edits` | HOME's Hull plate `+` raises its keep target 30 to 40; the Production list switches the line to Docking collar and back to Alloy plate |
//! | 4 | `outcome: an owned escort holds and follows from the Ship pane` | the Fleet block's Hold puts a `fleet_hold` helm order on the Escort; Follow takes it off |
//! | 5 | `outcome: an assign puts an owned ship on a roster for its fee` | the Fleet block's Assign list puts the Escort on HOME's Trade run, off the fleet, Repeat off, and HOME pays its fee |
//! | 6 | `outcome: a bought docked station turns into full management in place` | Buy station on SHOP's row makes SHOP the player's, and the same row's detail shows the Credits block and Trade |
//! | 7 | `outcome: undocked the list leads with the owned stations` | after an undock no row is tagged DOCKED, row 0 is an owned station, and no Trade shows |
//!
//! With `NOVA_CAPTURE=1` it shoots each state:
//! `management-docked-unowned.png`, `management-station-remote.png`,
//! `management-fleet.png`, `management-docked-owned.png` and
//! `management-undocked.png`.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_management_tab --features debug
//! # look for: `management tab: PASS undocked the list leads with the owned stations`,
//! #           `autopilot: cycle complete, no panic`
//! ```

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "../playable/shared/docking_pair.rs"]
mod docking_pair;
#[path = "../screenshots/shared/kit.rs"]
mod kit;
#[path = "../playable/shared/management_void.rs"]
mod management_void;
#[path = "../playable/shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "../playable/shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "system_management_tab")]
#[command(version = "1.0.0")]
#[command(
    about = "The Management tab docked at a station you do not own, at a station you own from \
             afar, the fleet in the Ship pane, after buying the docked station, and undocked. \
             Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(management_void::plugin)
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
            management::{
                MANAGEMENT_KEEP_MORE_PREFIX, MANAGEMENT_MAKE, MANAGEMENT_PANEL,
                MANAGEMENT_ROW_PREFIX, MANAGEMENT_STEP_PREFIX, MANAGEMENT_TRADE,
                MANAGEMENT_TRANSFER_IN, STATION_BUY_ASK, STATION_BUY_BUTTON,
            },
            pane::InterfacePaneType,
            ship::{
                SHIP_FLEET, SHIP_FLEET_ASSIGN_PREFIX, SHIP_FLEET_FOLLOW_PREFIX,
                SHIP_FLEET_HOLD_PREFIX,
            },
        },
        nova_world_base::prelude::FLEET_HOLD_KEY,
    };

    use super::{
        management_void::{
            body_id, credits_of, escort, home_books, player_credits, staged, Staging, ESCORT_ID,
            HOME_ID, HOME_RECIPE, PLAYER_CREDITS, SHOP_ID,
        },
        *,
    };

    /// Real seconds the void gets to load, land and dock on lavapipe.
    const LOAD_SECS: f32 = 180.0;
    /// Real seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames the lists get to settle before a check or a shot.
    const SETTLE_FRAMES: u32 = 10;
    /// The Credits step the walk picks, and what one In then moves.
    const STEP_INDEX: usize = 1;
    const STEP_CR: u32 = 10_000;
    /// The keep target HOME's Hull plate starts at, and one `+` later.
    const HULL_PLATE_KEEP: (u32, u32) = (30, 40);
    /// The recipe the walk switches the line to and back from.
    const OTHER_RECIPE: &str = "base/docking_collar";
    /// The Ship pane's scrolling panel.
    const SHIP_PANEL: &str = "ShipPanel";

    const DOCKED_UNOWNED_SHOT: &str = "management-docked-unowned.png";
    const STATION_REMOTE_SHOT: &str = "management-station-remote.png";
    const FLEET_SHOT: &str = "management-fleet.png";
    const DOCKED_OWNED_SHOT: &str = "management-docked-owned.png";
    const UNDOCKED_SHOT: &str = "management-undocked.png";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn row(index: usize) -> String {
        format!("{MANAGEMENT_ROW_PREFIX}{index}")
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

    /// Whether the named node lies inside the box of the node `panel`.
    fn in_panel(world: &World, panel: &str, name: &str) -> bool {
        match (ui_node_rect(world, name), ui_node_rect(world, panel)) {
            (Some(node), Some(panel)) => node.min.y >= panel.min.y && node.max.y <= panel.max.y,
            _ => false,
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

    /// HOME's keep target for Hull plate.
    fn hull_plate_keep(world: &World) -> Option<u32> {
        home_books(world)?
            .keep
            .get(&ItemDesignId::from(ItemRoleType::HullPlate.id()))
            .copied()
    }

    /// Whether HOME's line runs `recipe`.
    fn home_makes(world: &World, recipe: &str) -> bool {
        home_books(world)
            .and_then(|books| books.make.as_ref())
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
            .step(format!("management tab: settle before {label}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("management tab: shoot {label}"))
            .on_enter(move |world: &mut World| shoot(world, shot))
            .until(shot_written(shot))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
    }

    /// Claim 1: the docked station leads the list; ships have no row.
    fn assert_the_list(world: &mut World) {
        let rows: Vec<Vec<String>> = (0..2)
            .map(|index| texts_under(world, &row(index)))
            .collect();
        assert!(
            rows[0].iter().any(|text| text == "SHOP") && rows[0].iter().any(|t| t == "DOCKED"),
            "management tab: row 0 is SHOP, docked: {rows:?}"
        );
        assert!(
            rows[1].iter().any(|text| text == "HOME")
                && rows[1].iter().any(|t| t == "ships")
                && rows[1].iter().any(|t| t == "hold")
                && !rows[1].iter().any(|t| t == "DOCKED"),
            "management tab: row 1 is HOME with its figures: {rows:?}"
        );
        assert!(
            texts_under(world, &row(2)).is_empty(),
            "management tab: two station rows, no ship row"
        );
        assert!(
            ui_node_rect(world, STATION_BUY_BUTTON).is_some(),
            "management tab: SHOP's row shows Buy station"
        );
        nova_probe::probe_marker(
            world,
            "outcome: the list pins the docked station and lists the owned stations",
            serde_json::json!({ "rows": rows }),
        );
        info!("management tab: PASS the list pins the docked station: {rows:?}");
    }

    /// Claim 2, the gates: HOME is remote, so the docked verbs are gone.
    fn assert_the_remote_gates(world: &mut World) {
        assert!(
            disabled(world, MANAGEMENT_TRADE).is_none(),
            "management tab: no Trade at a remote station"
        );
        assert!(
            ui_node_rect(world, STATION_BUY_BUTTON).is_none(),
            "management tab: the docked blocks are hidden at a remote station"
        );
        assert_eq!(disabled(world, MANAGEMENT_TRANSFER_IN), Some(false));
        let detail = texts_under(world, "ManagementDetail");
        for word in ["SHIPS", "PRODUCTION", "STOCK", "Alloy plate", "Hull plate"] {
            assert!(
                detail.iter().any(|t| t == word),
                "management tab: HOME's detail shows '{word}': {detail:?}"
            );
        }
        info!("management tab: HOME's docked verbs are hidden");
    }

    /// Claim 2, the transfer.
    fn assert_the_transfer(world: &mut World) {
        assert_eq!(
            player_credits(world),
            PLAYER_CREDITS - STEP_CR,
            "management tab: the player paid one step"
        );
        nova_probe::probe_marker(
            world,
            "outcome: a remote owned station takes a picked transfer and hides the docked verbs",
            serde_json::json!({ "moved_cr": STEP_CR }),
        );
        info!("management tab: PASS HOME took {STEP_CR} cr from 4 km off");
    }

    /// Claim 3.
    fn assert_the_edits(world: &mut World) {
        assert_eq!(hull_plate_keep(world), Some(HULL_PLATE_KEEP.1));
        assert!(home_makes(world, HOME_RECIPE));
        nova_probe::probe_marker(
            world,
            "outcome: a remote owned station takes keep and recipe edits",
            serde_json::json!({ "keep": HULL_PLATE_KEEP, "via": OTHER_RECIPE }),
        );
        info!("management tab: PASS HOME took a keep edit and two recipe picks");
    }

    /// Claim 4.
    fn assert_follow(world: &mut World) {
        assert_eq!(
            escort_order(world),
            None,
            "management tab: Follow clears Hold"
        );
        nova_probe::probe_marker(
            world,
            "outcome: an owned escort holds and follows from the Ship pane",
            serde_json::json!({ "hold_key": FLEET_HOLD_KEY }),
        );
        info!("management tab: PASS the Escort held and followed again");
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
            .expect("management tab: HOME's books name the Escort");
        let escort = escort(world).expect("management tab: the Escort is up");
        assert!(
            !record.repeat && record.fee_cr > 0,
            "management tab: one run, Repeat off: {record:?}"
        );
        assert!(
            before.saturating_sub(credits_of(world, HOME_ID)) >= record.fee_cr,
            "management tab: HOME paid the Escort's fee"
        );
        assert_eq!(
            world
                .get::<StationAssignment>(escort)
                .map(|a| a.run.clone()),
            Some(WorkerRunType::Trade),
            "management tab: the Escort works HOME's Trade run"
        );
        assert!(
            world.get::<PlayerFleetMarker>(escort).is_none(),
            "management tab: the Escort left the fleet"
        );
        nova_probe::probe_marker(
            world,
            "outcome: an assign puts an owned ship on a roster for its fee",
            serde_json::json!({ "fee_cr": record.fee_cr }),
        );
        info!(
            "management tab: PASS the Escort joined HOME's roster for {} cr",
            record.fee_cr
        );
    }

    /// Claim 6.
    fn assert_owned_in_place(world: &mut World) {
        let shop = staged(world, SHOP_ID).expect("management tab: SHOP is up");
        assert!(world.get::<OwnedStationMarker>(shop).is_some());
        let head = texts_under(world, &row(0));
        assert!(
            head.iter().any(|t| t == "DOCKED"),
            "management tab: the bought station still leads, docked: {head:?}"
        );
        assert_eq!(disabled(world, MANAGEMENT_TRADE), Some(false));
        assert!(ui_node_rect(world, MANAGEMENT_TRANSFER_IN).is_some());
        assert!(
            ui_node_rect(world, STATION_BUY_BUTTON).is_none(),
            "management tab: no Buy station on an owned station"
        );
        nova_probe::probe_marker(
            world,
            "outcome: a bought docked station turns into full management in place",
            serde_json::json!({ "row": head }),
        );
        info!("management tab: PASS the bought SHOP shows its books on the same row");
    }

    /// Claim 7.
    fn assert_undocked(world: &mut World) {
        let rows: Vec<Vec<String>> = (0..2)
            .map(|index| texts_under(world, &row(index)))
            .collect();
        assert!(
            rows.iter().flatten().all(|text| text != "DOCKED"),
            "management tab: no row is docked: {rows:?}"
        );
        assert!(
            rows[0]
                .iter()
                .any(|t| t == "HOME" || t == OWNED_STATION_NAME),
            "management tab: row 0 is an owned station: {rows:?}"
        );
        assert!(
            disabled(world, MANAGEMENT_TRADE).is_none(),
            "management tab: no Trade undocked"
        );
        nova_probe::probe_marker(
            world,
            "outcome: undocked the list leads with the owned stations",
            serde_json::json!({ "rows": rows }),
        );
        info!("management tab: PASS undocked the list leads with the owned stations");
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
            .step(format!("management tab: scroll {label} into view"))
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
        let hull_plate_more = format!(
            "{MANAGEMENT_KEEP_MORE_PREFIX}{}",
            ItemRoleType::HullPlate.id()
        );
        let script = AutopilotPlugin::<GameStates>::new()
            .step("management tab: load the void, land the fixture and dock")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.docked)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Staging>()))
            .deadline(LOAD_SECS)
            .add()
            .step("management tab: open the Management tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Management);
            })
            .until(ui_node_present(row(1)))
            .deadline(BEAT_SECS)
            .add()
            .step("management tab: settle the list")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("management tab: check the list")
            .on_enter(assert_the_list)
            .add();
        let script = shoot_step(script, "docked at SHOP", DOCKED_UNOWNED_SHOT)
            .click_named(
                "management tab: pick HOME",
                &row(1),
                ui_node_present(MANAGEMENT_TRANSFER_IN),
                BEAT_SECS,
            )
            .step("management tab: settle HOME's detail")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("management tab: check HOME's gates")
            .on_enter(assert_the_remote_gates)
            .add()
            .click_named(
                "management tab: pick the 10,000 step",
                &format!("{MANAGEMENT_STEP_PREFIX}{STEP_INDEX}"),
                when(|world| {
                    world
                        .get_resource::<nova_protocol::nova_interface::management::ManagementRuntime>()
                        .is_some_and(|runtime| runtime.transfer_step == STEP_INDEX)
                }),
                BEAT_SECS,
            )
            .click_named(
                "management tab: move credits in",
                MANAGEMENT_TRANSFER_IN,
                when(|world| player_credits(world) == PLAYER_CREDITS - STEP_CR),
                BEAT_SECS,
            )
            .step("management tab: check the transfer")
            .on_enter(assert_the_transfer)
            .add();
        let script = scroll_into_view(
            script,
            "Hull plate's keep",
            MANAGEMENT_PANEL,
            hull_plate_more.clone(),
            -1.0,
        )
        .click_named(
            "management tab: raise Hull plate's keep",
            &hull_plate_more,
            when(|world| hull_plate_keep(world) == Some(HULL_PLATE_KEEP.1)),
            BEAT_SECS,
        );
        let script = scroll_into_view(script, "the head", MANAGEMENT_PANEL, row(1), 1.0);
        let script = shoot_step(script, "HOME from afar", STATION_REMOTE_SHOT)
            .click_named(
                "management tab: open the Production list",
                MANAGEMENT_MAKE,
                ui_node_present(option("Docking collar")),
                BEAT_SECS,
            )
            .click_named(
                "management tab: run Docking collar",
                &option("Docking collar"),
                when(|world| home_makes(world, OTHER_RECIPE)),
                BEAT_SECS,
            )
            .click_named(
                "management tab: open the Production list again",
                MANAGEMENT_MAKE,
                ui_node_present(option("Alloy plate")),
                BEAT_SECS,
            )
            .click_named(
                "management tab: run Alloy plate again",
                &option("Alloy plate"),
                when(|world| home_makes(world, HOME_RECIPE)),
                BEAT_SECS,
            )
            .step("management tab: check the edits")
            .on_enter(assert_the_edits)
            .add()
            .step("management tab: open the Ship pane")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Ship);
            })
            .until(ui_node_present(SHIP_PANEL))
            .deadline(BEAT_SECS)
            .add();
        let hold = format!("{SHIP_FLEET_HOLD_PREFIX}0");
        let follow = format!("{SHIP_FLEET_FOLLOW_PREFIX}0");
        let assign = format!("{SHIP_FLEET_ASSIGN_PREFIX}0");
        let script = scroll_into_view(script, "the Fleet block", SHIP_PANEL, assign.clone(), -1.0)
            .click_named(
                "management tab: hold the Escort",
                &hold,
                when(|world| escort_order(world).as_deref() == Some(FLEET_HOLD_KEY)),
                BEAT_SECS,
            );
        let script = scroll_into_view(
            script,
            "the Fleet block",
            SHIP_PANEL,
            SHIP_FLEET.into(),
            -1.0,
        );
        let script = shoot_step(script, "the fleet", FLEET_SHOT)
            .click_named(
                "management tab: the Escort follows again",
                &follow,
                when(|world| escort_order(world).is_none()),
                BEAT_SECS,
            )
            .step("management tab: check Follow")
            .on_enter(assert_follow)
            .add()
            .step("management tab: note HOME's balance")
            .on_enter(|world: &mut World| {
                let before = credits_of(world, HOME_ID);
                world.insert_resource(BeforeAssign(before));
            })
            .add()
            .click_named(
                "management tab: open the Assign list",
                &assign,
                ui_node_present(option("HOME Trade")),
                BEAT_SECS,
            )
            .click_named(
                "management tab: assign the Escort to HOME's Trade run",
                &option("HOME Trade"),
                when(|world| {
                    home_books(world)
                        .is_some_and(|books| books.workers.contains_key(&body_id(ESCORT_ID)))
                }),
                BEAT_SECS,
            )
            .step("management tab: let the assign land")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("management tab: check the assign")
            .on_enter(assert_the_assign)
            .add()
            .step("management tab: back to the Management tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Management);
            })
            .until(ui_node_present(row(0)))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "management tab: pick SHOP",
                &row(0),
                ui_node_present(STATION_BUY_BUTTON),
                BEAT_SECS,
            );
        let script = scroll_into_view(
            script,
            "Buy station",
            MANAGEMENT_PANEL,
            STATION_BUY_BUTTON.into(),
            -1.0,
        )
        .click_named(
            "management tab: ask to buy SHOP",
            STATION_BUY_BUTTON,
            ui_node_present(STATION_BUY_ASK),
            BEAT_SECS,
        )
        .click_named(
            "management tab: confirm the buy",
            STATION_BUY_BUTTON,
            when(|world| {
                staged(world, SHOP_ID)
                    .is_some_and(|shop| world.get::<OwnedStationMarker>(shop).is_some())
            }),
            BEAT_SECS,
        )
        .step("management tab: the same row turns owned")
        .until(ui_node_present(MANAGEMENT_TRANSFER_IN))
        .deadline(BEAT_SECS)
        .add()
        .step("management tab: settle the owned row")
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("management tab: check the owned row")
        .on_enter(assert_owned_in_place)
        .add();
        let script = scroll_into_view(
            script,
            "the head",
            MANAGEMENT_PANEL,
            MANAGEMENT_TRADE.into(),
            1.0,
        );
        let script = shoot_step(script, "SHOP bought", DOCKED_OWNED_SHOT)
            .step("management tab: close the interface and undock")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
                let player =
                    station_void::player_root(world).expect("management tab: the player is up");
                world.trigger(DockingReleaseRequest { entity: player });
            })
            .until(when(|world| !player_docked(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("management tab: reopen the Management tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Management);
            })
            .until(ui_node_present(MANAGEMENT_TRANSFER_IN))
            .deadline(BEAT_SECS)
            .add()
            .step("management tab: settle the undocked list")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("management tab: check the undocked list")
            .on_enter(assert_undocked)
            .add();
        shoot_step(script, "undocked", UNDOCKED_SHOT)
    }
}
