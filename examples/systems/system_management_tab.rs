//! system_management_tab: the TAB interface's Management tab, from a dock at
//! a station the player does not own, to a station and a ship the player
//! owns 4 km off, and back undocked.
//!
//! The void is `shared/management_void.rs`'s: SHOP, a living station the
//! player does not own, where the player's tender docks; HOME, a station the
//! player owns 4 km off with two workers on its books; and the Escort, an
//! owned ship in the player's fleet on no roster. Its module doc lists the
//! DISCLOSED FIXTURE STATE. Nothing streams: the subjects are the
//! Management pane (`nova_interface::management`), the station ledger's
//! Transfer and Assign (`StationLedgerCommand`) and the fleet orders
//! (`FleetOrderCommand`), all driven through the pane's buttons.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: the list pins the docked station and lists what the player owns` | docked at SHOP, row 0 is SHOP tagged DOCKED, row 1 is HOME, row 2 is the Escort; SHOP's row shows the Buy station button |
//! | 2 | `outcome: a remote owned station takes a transfer and disables the docked verbs` | HOME's detail shows Trade, Buy, Hire and Board disabled; its In button moves 1,000 cr from the player to HOME |
//! | 3 | `outcome: an owned escort holds and follows from the tab` | the Escort's Hold puts a `fleet_hold` helm order on it; Follow takes it off |
//! | 4 | `outcome: an assign puts an owned ship on a roster for one fee` | the Escort's Assign Trade at HOME takes it off the fleet onto HOME's books, Repeat off, and HOME pays the fee once |
//! | 5 | `outcome: a bought docked station turns into full management in place` | Buy station on SHOP's row makes SHOP the player's, and the same row's detail shows the Credits block and Trade ready |
//! | 6 | `outcome: undocked the list leads with the owned stations` | after an undock no row is tagged DOCKED, row 0 is an owned station, and its Trade is disabled |
//!
//! With `NOVA_CAPTURE=1` it shoots the tab in each state:
//! `management-docked-unowned.png`, `management-station-remote.png`,
//! `management-ship.png`, `management-docked-owned.png` and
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
    about = "The Management tab docked at a station you do not own, at a station and a ship you \
             own from afar, after buying the docked station, and undocked. Autopilot-only \
             correctness range",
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
                MANAGEMENT_ASSIGN_PREFIX, MANAGEMENT_FOLLOW, MANAGEMENT_HOLD, MANAGEMENT_PANEL,
                MANAGEMENT_ROW_PREFIX, MANAGEMENT_TRADE, MANAGEMENT_TRANSFER_IN, STATION_BUY_ASK,
                STATION_BUY_BUTTON,
            },
            pane::InterfacePaneType,
        },
        nova_world_base::prelude::FLEET_HOLD_KEY,
    };

    use super::{
        management_void::{
            body_id, credits_of, escort, home_books, player_credits, staged, Staging, ESCORT_ID,
            HOME_CREDITS, HOME_ID, PLAYER_CREDITS, SHOP_ID,
        },
        *,
    };

    /// Real seconds the void gets to load, land and dock on lavapipe.
    const LOAD_SECS: f32 = 180.0;
    /// Real seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames the lists get to settle before a check or a shot.
    const SETTLE_FRAMES: u32 = 10;
    /// What one press of In moves.
    const STEP_CR: u32 = 1_000;

    const DOCKED_UNOWNED_SHOT: &str = "management-docked-unowned.png";
    const STATION_REMOTE_SHOT: &str = "management-station-remote.png";
    const SHIP_SHOT: &str = "management-ship.png";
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

    /// Whether the named node lies inside the Management panel's box.
    fn in_panel(world: &World, name: &str) -> bool {
        match (
            ui_node_rect(world, name),
            ui_node_rect(world, MANAGEMENT_PANEL),
        ) {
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

    /// Claim 1: the docked station leads the list.
    fn assert_the_list(world: &mut World) {
        let rows: Vec<Vec<String>> = (0..3)
            .map(|index| texts_under(world, &row(index)))
            .collect();
        assert!(
            rows[0].iter().any(|text| text == "SHOP") && rows[0].iter().any(|t| t == "DOCKED"),
            "management tab: row 0 is SHOP, docked: {rows:?}"
        );
        assert!(
            rows[1].iter().any(|text| text == "HOME") && !rows[1].iter().any(|t| t == "DOCKED"),
            "management tab: row 1 is HOME: {rows:?}"
        );
        assert!(
            rows[2].iter().any(|text| text == "Escort"),
            "management tab: row 2 is the Escort: {rows:?}"
        );
        assert!(
            texts_under(world, &row(3)).is_empty(),
            "management tab: three rows, no more"
        );
        assert!(
            ui_node_rect(world, STATION_BUY_BUTTON).is_some(),
            "management tab: SHOP's row shows Buy station"
        );
        nova_probe::probe_marker(
            world,
            "outcome: the list pins the docked station and lists what the player owns",
            serde_json::json!({ "rows": rows }),
        );
        info!("management tab: PASS the list pins the docked station: {rows:?}");
    }

    /// Claim 2, the gates: HOME is remote, so the docked verbs are off.
    fn assert_the_remote_gates(world: &mut World) {
        for name in [
            MANAGEMENT_TRADE,
            "ManagementBuy",
            "ManagementHire",
            "ManagementBoard",
        ] {
            assert_eq!(
                disabled(world, name),
                Some(true),
                "management tab: '{name}' is up and disabled at a remote station"
            );
        }
        assert_eq!(disabled(world, MANAGEMENT_TRANSFER_IN), Some(false));
        info!("management tab: HOME's docked verbs are disabled");
    }

    /// Claim 2, the transfer.
    fn assert_the_transfer(world: &mut World) {
        assert_eq!(
            (credits_of(world, HOME_ID), player_credits(world)),
            (HOME_CREDITS + STEP_CR, PLAYER_CREDITS - STEP_CR),
            "management tab: [HOME, player] after one In"
        );
        nova_probe::probe_marker(
            world,
            "outcome: a remote owned station takes a transfer and disables the docked verbs",
            serde_json::json!({ "moved_cr": STEP_CR }),
        );
        info!("management tab: PASS HOME took {STEP_CR} cr from 4 km off");
    }

    /// Claim 3.
    fn assert_follow(world: &mut World) {
        assert_eq!(
            escort_order(world),
            None,
            "management tab: Follow clears Hold"
        );
        nova_probe::probe_marker(
            world,
            "outcome: an owned escort holds and follows from the tab",
            serde_json::json!({ "hold_key": FLEET_HOLD_KEY }),
        );
        info!("management tab: PASS the Escort held and followed again");
    }

    /// HOME's balance before the assign.
    #[derive(Resource)]
    struct BeforeAssign(u32);

    /// Claim 4.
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
        assert_eq!(
            credits_of(world, HOME_ID),
            before - record.fee_cr,
            "management tab: HOME paid one fee"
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
            "outcome: an assign puts an owned ship on a roster for one fee",
            serde_json::json!({ "fee_cr": record.fee_cr }),
        );
        info!(
            "management tab: PASS the Escort joined HOME's roster for {} cr",
            record.fee_cr
        );
    }

    /// Claim 5.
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

    /// Claim 6.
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
        assert_eq!(disabled(world, MANAGEMENT_TRADE), Some(true));
        nova_probe::probe_marker(
            world,
            "outcome: undocked the list leads with the owned stations",
            serde_json::json!({ "rows": rows }),
        );
        info!("management tab: PASS undocked the list leads with the owned stations");
    }

    /// Scroll the panel until `name` is in it.
    fn scroll_into_view(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        name: &'static str,
        lines: f32,
    ) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("management tab: scroll {label} into view"))
            .each(move |world, _, frame| {
                keep_hovering_named(MANAGEMENT_PANEL)(world);
                if frame % 2 == 1 && !in_panel(world, name) {
                    scroll_lines(lines)(world);
                }
            })
            .until(when(move |world| in_panel(world, name)))
            .deadline(BEAT_SECS)
            .add()
    }

    /// The walk.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("management tab: load the void, land the fixture and dock")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.docked)
                    && home_books(world).is_some_and(|books| books.workers.len() == 2)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Staging>()))
            .deadline(LOAD_SECS)
            .add()
            .step("management tab: open the Management tab")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Management);
            })
            .until(ui_node_present(row(2)))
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
                "management tab: move credits in",
                MANAGEMENT_TRANSFER_IN,
                when(|world| credits_of(world, HOME_ID) == HOME_CREDITS + STEP_CR),
                BEAT_SECS,
            )
            .step("management tab: check the transfer")
            .on_enter(assert_the_transfer)
            .add();
        let script = shoot_step(script, "HOME from afar", STATION_REMOTE_SHOT)
            .click_named(
                "management tab: pick the Escort",
                &row(2),
                ui_node_present(MANAGEMENT_HOLD),
                BEAT_SECS,
            )
            .click_named(
                "management tab: hold the Escort",
                MANAGEMENT_HOLD,
                when(|world| escort_order(world).as_deref() == Some(FLEET_HOLD_KEY)),
                BEAT_SECS,
            );
        let script = shoot_step(script, "the Escort on Hold", SHIP_SHOT)
            .click_named(
                "management tab: the Escort follows again",
                MANAGEMENT_FOLLOW,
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
            .add();
        let assign = format!("{MANAGEMENT_ASSIGN_PREFIX}0-Trade");
        let script = script
            .click_named(
                "management tab: assign the Escort to HOME's Trade run",
                &assign,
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
            .click_named(
                "management tab: pick SHOP",
                &row(0),
                ui_node_present(STATION_BUY_BUTTON),
                BEAT_SECS,
            );
        let script = scroll_into_view(script, "Buy station", STATION_BUY_BUTTON, -1.0)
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
        let script = scroll_into_view(script, "the head", MANAGEMENT_TRADE, 1.0);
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
            .until(ui_node_present(MANAGEMENT_TRADE))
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
