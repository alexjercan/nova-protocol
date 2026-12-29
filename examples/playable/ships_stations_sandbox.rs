//! ships_stations_sandbox: the Ships and Stations panes by hand, docked at
//! a station you do not own, with two stations you own, their workers, your
//! fleet and the docked station's workers for hire.
//!
//! The void is `shared/ships_stations_void.rs`'s full cast, whose module doc
//! lists the DISCLOSED FIXTURE STATE: SHOP, a living station you dock at and
//! do not own, with three workers on offer and the Shop Guard you hire; HOME, a station you own 4 km off, with a trader and a
//! patrol on its books and a slot making Graphite; OUTPOST, a station you
//! own 7 km off, short of its picket's fee; and the Escort, your own ship in
//! your fleet on no roster.
//!
//! What to try:
//!
//! 1. `Tab`, then the Ships tab: every ship you own or hire in one table,
//!    SHOP's offers muted at its end. Pick a row: its verbs are in the detail
//!    panel. Job leads: an own ship's Mine, Trade, Patrol, Idle and Fleet, its
//!    job lit. The Escort: Fleet lit, Order Follow / Hold under it; Idle homes
//!    it at the nearest owned station, HOME, and it flies there to dock. The
//!    Shop Guard, a hire: Fleet only, Order and Dismiss. HOME's Hauler: Trade
//!    lit; Fleet takes it into the fleet, Station moves it to OUTPOST. Then
//!    HOME's Trade targets: type a Target, remove an item with the mark at its
//!    row's end so HOME's traders never trade it, or press + Add item under
//!    the rows: a popup lists the items to add, a pick keeps one at 10 and
//!    closes the popup, Escape or a press outside closes it with no change;
//!    Next run reads what its next run sells or buys. The Home Lighter's Job:
//!    Idle sends it home to wait. Patrol stays on though it was HOME's only
//!    patrol: a patrol flies a loop round its station. Mine is off: no rock
//!    stands near HOME. Patrol again flies it home first to start the run and
//!    pay its fee; Station OUTPOST flies it a loop round OUTPOST;
//! 2. the Job filter's For hire: only SHOP's offers. The Escort and the
//!    Guard hold both fleet sides, so Hire reads FLEET FULL; Dismiss the
//!    Guard and it turns live: Hire with its fee per shift, and Info;
//! 3. the Station and State selects narrow the table; the columns stay;
//! 4. the Stations tab: SHOP leads, Docked, with Buy station and Open in.
//!    Pick HOME: Credits with an amount, Max, In and Out from anywhere; type
//!    an amount past HOME's balance and Out turns off with HOME's figure red.
//!    Production lists its slots; Show in Production opens them on the
//!    Production tab. Show in Ships opens the Ships pane with HOME picked;
//! 5. OUTPOST's balance reads red in the list: it is short of its picket's
//!    fee, so the picket goes Idle with a HUD notice. Move credits In, then
//!    give it Patrol again: that run pays its fee at the gate.
//!
//! The diagnostics layer (F3) is on at start: the panel keeps your balance,
//! each station's balance and books, and the fleet's orders.
//!
//! ```text
//! nix develop --command cargo run --example ships_stations_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk waits for the full cast, opens the Stations tab first in Hardware,
//! then in Phosphor, and shoots Buy station as it first paints
//! (`stations-buy-first-<theme>.png`), checks each pane's rows and shoots
//! `ships-game.png`, `ships-forhire-game.png`, `stations-owned-game.png`,
//! `stations-docked-game.png`, `ships-trader-game.png`, the trader's detail
//! after a Remove in both themes (`ships-trader-removed-<theme>-game.png`),
//! the Ships table under All and under For hire and HOME's Credits picker in
//! both themes (`ships-polish-all-<theme>.png`,
//! `ships-polish-forhire-<theme>.png`, `stations-polish-credits-<theme>.png`)
//! and `ships-idle-game.png` with `NOVA_CAPTURE=1`, opens Add item and closes
//! it with Escape (no change), puts Frame back with a search and a
//! pick (kept at 10), puts the Home Lighter back on Patrol and Moves it to OUTPOST. Then it
//! walks Job by clicks: the Home Hauler to Fleet, Idle at HOME, onto Trade, and
//! shoots each in both themes
//! (`ships-assign-follow-<theme>.png`, `ships-assign-home-<theme>.png`,
//! `ships-assign-job-<theme>.png`). Last it hires the Shop Hauler, checks
//! that its Job offers Fleet only (`ships-assign-hire-<theme>.png`),
//! undocks the player from SHOP,
//! docks the Hauler to the player's ship, checks that its detail shows Switch
//! and shoots it in both themes (`ships-switch-<theme>.png`), presses
//! Switch until the player's root takes the hire's name, and exits.
//! `system_ships_stations` walks every verb.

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
use diagnostics::DiagnosticsPanel;
use nova_protocol::{nova_debug::diagnostics, prelude::*};
use ships_stations_void::{books, credits_of, player_credits, HOME_ID, OUTPOST_ID, SHOP_ID};

#[derive(Parser)]
#[command(name = "ships_stations_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "The Ships and Stations panes by hand: docked at a station you do not own, with two \
             stations, their workers and your fleet",
    long_about = None
)]
struct Cli;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(ships_stations_void::full_plugin)
        .build();
    // The script reads a world that stands still behind the TAB interface.
    app.insert_resource(InterfaceTimeType::Stops);
    // The walk's frames are the panes alone: the books panel stands over
    // the Ships table's left edge, so it shows in hand play only.
    let driven = std::env::var_os("NOVA_AUTOPILOT").is_some();
    if !driven && !nova_protocol::nova_debug::harness::capturing() {
        app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
            "Tab: Ships lists your ships and SHOP's offers; Stations runs HOME and OUTPOST.",
        ));
        app.add_systems(
            PostUpdate,
            draw_the_books
                .in_set(diagnostics::DiagnosticsSystems)
                .run_if(in_state(GameStates::Playing)),
        );
    }
    if driven {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
        if smoke::tabs_loop() {
            app.add_plugins(nova_protocol::nova_debug::harness::LoopCapturePlugin::default());
        }
    }
    app.add_plugins(smoke::script());
    app.run()
}

/// The balances and each owned station's books on the panel.
fn draw_the_books(world: &mut World) {
    let mut lines = vec![
        format!("Your ship: {} cr", player_credits(world)),
        format!("SHOP: {} cr", credits_of(world, SHOP_ID)),
    ];
    for id in [HOME_ID, OUTPOST_ID] {
        lines.push(format!("{id}: {} cr", credits_of(world, id)));
        if let Some(books) = books(world, id) {
            for (worker, record) in &books.workers {
                lines.push(format!(
                    "  {worker}: fee {} cr, {}, {}",
                    record.fee_cr,
                    if record.due { "due" } else { "not due" },
                    if record.run.is_some() {
                        "run kept"
                    } else {
                        "no run"
                    }
                ));
            }
        }
    }
    let mut panel = world.resource_mut::<DiagnosticsPanel>();
    for line in lines {
        panel.line(line);
    }
}

mod smoke {
    use std::sync::{Arc, Mutex};

    use avian3d::prelude::{AngularVelocity, LinearVelocity, Position};
    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            deals::prelude::STATION_BUY_BUTTON,
            pane::InterfacePaneType,
            ships::prelude::{
                ShipJobFilterType, ShipKeyType, ShipsRuntime, KEEP_ADD_COUNT, SHIPS_DISMISS,
                SHIPS_HIRE, SHIPS_ORDER_PREFIX, SHIPS_ROW_PREFIX, SHIPS_STATION, SHIPS_SWITCH,
                SHIPS_TARGET_ADD, SHIPS_TARGET_PREFIX, SHIPS_TARGET_REMOVE_PREFIX,
                SHIPS_WORKER_JOB_PREFIX,
            },
            stations::prelude::{
                StationPickType, StationsRuntime, STATIONS_CREDITS, STATIONS_ROW_PREFIX,
            },
        },
    };
    use nova_ui::{
        prelude::{Selected, TextFieldValue},
        theme::{ActiveUiTheme, SelectedUiTheme},
        widget::TextFieldFocused,
    };
    use ships_stations_void::{
        body_id, staged, Staging, HOME_AT, HOME_KEEP, HOME_WORKER_IDS, OUTPOST_AT, SHOP_WORKER_ID,
    };

    use super::*;

    /// Seconds the walk gives the void to load, land, dock and hire.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds one UI beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// The amount the walk types into HOME's Credits field.
    const CREDITS_TYPED: u32 = 12_500;
    /// The nines the walk types there first, one a frame: more digits than
    /// any balance in the void has.
    const TOP_KEYS: u32 = 12;
    /// How far from a station a loop fitted round it may stand, metres: the
    /// patrol radius past the void station's clearance, with room to spare.
    const LOOP_REACH: f32 = 3_000.0;
    /// Frames a pane gets to settle before its check and its shot.
    const SETTLE_FRAMES: u32 = 20;
    /// How far the walk moves the undocked player off SHOP, metres, so a
    /// hull berthed at its port stands clear of the station.
    const CLEAR_OF_SHOP_M: f32 = 1_000.0;
    /// The frames the walk shoots.
    /// The v0.19.0 post's tour of the panes, recorded when
    /// `NOVA_TABS_LOOP` is set: Tab over flight, then Right through every pane.
    /// The run ends after it.
    const TABS_LOOP: &str = "news-0190-tab-tour";
    /// Frames the tour holds flight before Tab and each pane after it shows.
    const TABS_HOLD_FRAMES: u32 = 45;
    /// The panes after Map, in the order Right steps through them.
    const TABS_AFTER_MAP: [InterfacePaneType; 9] = [
        InterfacePaneType::Hull,
        InterfacePaneType::Inventory,
        InterfacePaneType::Jobs,
        InterfacePaneType::Ships,
        InterfacePaneType::Stations,
        InterfacePaneType::Production,
        InterfacePaneType::Research,
        InterfacePaneType::Factions,
        InterfacePaneType::Comms,
    ];
    /// Seconds a loop encode may take.
    const TABS_LOOP_SECS: f32 = 600.0;

    /// Whether this run records [`TABS_LOOP`] and ends there.
    pub(super) fn tabs_loop() -> bool {
        std::env::var_os("NOVA_TABS_LOOP").is_some()
    }

    fn pane_is(pane: InterfacePaneType) -> Arc<Predicate> {
        when(move |world| {
            world
                .get_resource::<State<PauseStates>>()
                .is_some_and(|pause| *pause.get() == PauseStates::Interface)
                && world.get_resource::<InterfacePaneType>() == Some(&pane)
        })
    }

    /// The tour: flight, Tab onto Map, then Right through every pane, each
    /// through the real keyboard path.
    fn tab_tour(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let mut script = script
            .step("ships stations sandbox: close the interface for the tour")
            .on_enter(|world: &mut World| {
                if let Some(mut overlays) = world
                    .get_resource_mut::<nova_protocol::nova_debug::hud::overlays::DebugOverlays>(
                ) {
                    overlays.diagnostics = false;
                }
                nova_protocol::nova_debug::harness::hide_status_bar(world);
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
            })
            .until(when(|world| {
                world
                    .get_resource::<State<PauseStates>>()
                    .is_some_and(|pause| *pause.get() != PauseStates::Interface)
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: open the tour over flight")
            .on_enter(|world: &mut World| loop_start(world, TABS_LOOP))
            .until(frames(TABS_HOLD_FRAMES))
            .add()
            .step("ships stations sandbox: press the interface key")
            .on_enter(press_action("interface_toggle"))
            .until(frames(1))
            .add()
            .step("ships stations sandbox: let the interface key up")
            .on_enter(release_action("interface_toggle"))
            .until(pane_is(InterfacePaneType::Map))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: hold the Map pane")
            .until(frames(TABS_HOLD_FRAMES))
            .add();
        for pane in TABS_AFTER_MAP {
            script = script
                .step(format!(
                    "ships stations sandbox: Right to the {pane:?} pane"
                ))
                .on_enter(press_key(KeyCode::ArrowRight))
                .until(pane_is(pane))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("ships stations sandbox: let Right up on {pane:?}"))
                .on_enter(release_key(KeyCode::ArrowRight))
                .until(frames(1))
                .add()
                .step(format!("ships stations sandbox: hold the {pane:?} pane"))
                .until(frames(TABS_HOLD_FRAMES))
                .add();
        }
        script
            .step("ships stations sandbox: close the tour")
            .on_enter(|world: &mut World| loop_end(world, TABS_LOOP))
            .until(loop_written(TABS_LOOP))
            .deadline(TABS_LOOP_SECS)
            .add()
    }

    const SHIPS_SHOT: &str = "ships-game.png";
    const FOR_HIRE_SHOT: &str = "ships-forhire-game.png";
    const OWNED_SHOT: &str = "stations-owned-game.png";
    const DOCKED_SHOT: &str = "stations-docked-game.png";
    const TRADER_SHOT: &str = "ships-trader-game.png";
    const IDLE_SHOT: &str = "ships-idle-game.png";
    /// The item the walk takes off HOME's Trade targets and puts back.
    const REMOVED_ITEM: &str = "base/Frame";
    /// The themes the removed row is shot on, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (nova_ui::theme::PHOSPHOR_THEME_ID, "phosphor"),
        (nova_ui::theme::HARDWARE_THEME_ID, "hardware"),
    ];

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// The full cast stands: docked at SHOP and the Shop Guard hired.
    fn cast_stands(world: &World) -> bool {
        let staged_up = world
            .get_resource::<Staging>()
            .is_some_and(|staging| staging.docked && staging.hired);
        let guard_hired = ships_stations_void::joined(world, ships_stations_void::GUARD_ID)
            .is_some_and(|guard| world.get::<HireContract>(guard).is_some());
        staged_up && guard_hired
    }

    /// The names of every node named with `prefix`, in tree order from each
    /// UI root. A query's order is the entities' storage order, not the
    /// list's.
    fn rows_named(world: &mut World, prefix: &str) -> Vec<String> {
        let mut roots = world.query_filtered::<Entity, (With<Node>, Without<ChildOf>)>();
        let mut stack: Vec<Entity> = roots.iter(world).collect();
        stack.reverse();
        let mut out = Vec::new();
        while let Some(entity) = stack.pop() {
            if let Some(row) = world
                .get::<Name>(entity)
                .and_then(|name| name.as_str().strip_prefix(prefix))
            {
                out.push(row.to_string());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        out
    }

    /// Under All the table lists the fleet, the workers and an offer.
    fn assert_all_rows(world: &mut World) {
        let rows = rows_named(world, SHIPS_ROW_PREFIX);
        for name in [
            "Escort",
            "Shop Guard",
            "Home Hauler",
            "Home Lighter",
            "Outpost Picket",
            "Shop Hauler",
        ] {
            assert!(
                rows.iter().any(|row| row == name),
                "ships_stations_sandbox: All lists {name}: {rows:?}"
            );
        }
        info!("ships_stations_sandbox: PASS All lists the fleet, the workers and an offer");
    }

    /// Under For hire the table lists SHOP's offers only.
    fn assert_for_hire_rows(world: &mut World) {
        let rows = rows_named(world, SHIPS_ROW_PREFIX);
        let mut want: Vec<String> = ["Shop Hauler", "Shop Tug", "Shop Picket"]
            .into_iter()
            .map(str::to_string)
            .collect();
        want.sort();
        // The dismissed Guard is back on offer only while it waits within
        // SHOP's reach, so its row may or may not show.
        let mut have: Vec<String> = rows.into_iter().filter(|row| row != "Shop Guard").collect();
        have.sort();
        assert_eq!(
            have, want,
            "ships_stations_sandbox: For hire lists SHOP's offers only"
        );
        info!("ships_stations_sandbox: PASS For hire lists SHOP's offers only");
    }

    /// With a fleet side free, the Hire verb is live.
    fn assert_hire_live(world: &mut World) {
        let mut buttons = world.query::<(&Name, Has<bevy::ui::InteractionDisabled>)>();
        let disabled = buttons
            .iter(world)
            .find(|(name, _)| name.as_str() == SHIPS_HIRE)
            .map(|(_, disabled)| disabled);
        assert_eq!(
            disabled,
            Some(false),
            "ships_stations_sandbox: Hire is live with a fleet side free"
        );
        info!("ships_stations_sandbox: PASS Hire is live with a fleet side free");
    }

    /// The text of HOME's Credits field, and whether it has the keyboard.
    fn credits_field(world: &mut World) -> (String, bool) {
        let field = format!("{STATIONS_CREDITS}Field");
        world
            .query::<(&Name, &TextFieldValue, Has<TextFieldFocused>)>()
            .iter(world)
            .find(|(name, _, _)| name.as_str() == field)
            .map(|(_, value, focused)| (value.0.clone(), focused))
            .expect("ships_stations_sandbox: the Credits field is up")
    }

    /// Type past the top of HOME's Credits amount and go on typing, and have
    /// HOME gain an item under the typed amount: the field holds the top and
    /// keeps the keyboard.
    fn type_over_the_top(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let top = |world: &mut World| player_credits(world).max(credits_of(world, HOME_ID));
        script
            .click_named(
                "ships stations sandbox: click the Credits field",
                &format!("{STATIONS_CREDITS}Field"),
                frames(SETTLE_FRAMES),
                BEAT_SECS,
            )
            .step("ships stations sandbox: type past the top")
            .each(|world: &mut World, _, frame| {
                if frame < TOP_KEYS {
                    type_text("9")(world);
                }
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: type on at the top")
            .on_enter(type_text("7"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: HOME gains an item under the typed amount")
            .on_enter(move |world: &mut World| {
                let top = top(world).to_string();
                assert_eq!(
                    credits_field(world),
                    (top.clone(), true),
                    "ships_stations_sandbox: an amount typed past the top holds the top"
                );
                info!("ships_stations_sandbox: PASS typing past the top holds {top}");
                let home = staged(world, HOME_ID).expect("HOME stands");
                world.resource_scope(|world, items: Mut<GameItems>| {
                    world
                        .get_mut::<ShipInventory>(home)
                        .expect("HOME has a hold")
                        .add(&items, &ItemDesignId::from(REMOVED_ITEM), 1);
                });
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: the typed amount keeps the keyboard")
            .on_enter(move |world: &mut World| {
                let top = top(world).to_string();
                assert_eq!(
                    credits_field(world),
                    (top, true),
                    "ships_stations_sandbox: a new item at HOME keeps the typed amount"
                );
                info!("ships_stations_sandbox: PASS a new item keeps the Credits field's keyboard");
                press_edit_key(Key::Enter)(world);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// The Stations list leads with SHOP, then HOME and OUTPOST.
    fn assert_station_rows(world: &mut World) {
        let rows = rows_named(world, STATIONS_ROW_PREFIX);
        assert_eq!(
            rows,
            ["SHOP", "HOME", "OUTPOST"],
            "ships_stations_sandbox: SHOP leads the Stations list"
        );
        info!("ships_stations_sandbox: PASS SHOP leads the Stations list");
    }

    /// The button named `name` is up and live.
    fn live(world: &mut World, name: &str) -> bool {
        let mut buttons = world.query::<(&Name, Has<bevy::ui::InteractionDisabled>)>();
        buttons
            .iter(world)
            .any(|(each, disabled)| each.as_str() == name && !disabled)
    }

    /// The Home Hauler's detail lists a Target for each item HOME keeps,
    /// its Job lights Trade with Fleet live, and Station stands up between
    /// HOME and OUTPOST.
    fn assert_trader_detail(world: &mut World) {
        let targets = rows_named(world, SHIPS_TARGET_PREFIX);
        for (item, _) in HOME_KEEP {
            assert!(
                targets.iter().any(|target| target == item),
                "ships_stations_sandbox: Trade targets list {item}: {targets:?}"
            );
        }
        assert_eq!(
            rows_named(world, SHIPS_WORKER_JOB_PREFIX),
            ["Mine", "Trade", "Patrol", "Idle", "Fleet"],
            "ships_stations_sandbox: an own ship's Job lists the station jobs and Fleet"
        );
        assert!(
            picked(world, &job("Trade")) && live(world, &job("Fleet")),
            "ships_stations_sandbox: Trade is lit, Fleet live with a fleet side free"
        );
        assert!(
            up(world, SHIPS_STATION),
            "ships_stations_sandbox: Station stands up with two owned stations"
        );
        info!("ships_stations_sandbox: PASS the trader's detail lists HOME's targets and its Job");
    }

    /// The name of the Job option `word`.
    fn job(word: &str) -> String {
        format!("{SHIPS_WORKER_JOB_PREFIX}{word}")
    }

    /// The name of the Order option `word`.
    fn order(word: &str) -> String {
        format!("{SHIPS_ORDER_PREFIX}{word}")
    }

    /// The segmented option named `name` is up and picked.
    fn picked(world: &mut World, name: &str) -> bool {
        let mut options = world.query::<(&Name, Has<Selected>)>();
        options
            .iter(world)
            .any(|(each, selected)| each.as_str() == name && selected)
    }

    /// A node named `name` is up.
    fn up(world: &mut World, name: &str) -> bool {
        ui_entity(world, name).is_some()
    }

    /// HOME's target list holds [`REMOVED_ITEM`].
    fn listed(world: &World) -> bool {
        books(world, HOME_ID)
            .is_some_and(|books| books.keep.contains_key(&ItemDesignId::from(REMOVED_ITEM)))
    }

    /// Remove [`REMOVED_ITEM`] from HOME's Trade targets with a click on its
    /// row's remove mark, shoot the trader's detail without it in both
    /// themes, then Add item puts it back.
    fn remove_and_add_back(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let pick = format!("List Pick {REMOVED_ITEM}");
        let before = Arc::new(Mutex::new(Vec::<(String, u32)>::new()));
        let remove = format!("{SHIPS_TARGET_REMOVE_PREFIX}{REMOVED_ITEM}");
        let mut script = script.click_named(
            "ships stations sandbox: Remove Frame from HOME's targets",
            &remove,
            when(|world| !listed(world)),
            BEAT_SECS,
        );
        script = script
            .step("ships stations sandbox: settle Remove")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check the removed row")
            .on_enter(|world: &mut World| {
                let targets = rows_named(world, SHIPS_TARGET_PREFIX);
                assert!(
                    !targets.iter().any(|target| target == REMOVED_ITEM),
                    "ships_stations_sandbox: a removed item has no Trade targets row: {targets:?}"
                );
                assert!(
                    up(world, SHIPS_TARGET_ADD),
                    "ships_stations_sandbox: the Trade targets table keeps its Add item button"
                );
                info!(
                    "ships_stations_sandbox: PASS Remove takes Frame off HOME's \
                     target list"
                );
            })
            .until(frames(1))
            .add();
        for (theme, tag) in THEMES {
            let shot = format!("ships-trader-removed-{tag}-game.png");
            let wait = shot.clone();
            script = script
                .step(format!("ships stations sandbox: switch to {tag}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("ships stations sandbox: settle {tag}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("ships stations sandbox: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(&wait))
                .deadline(SHOT_DEADLINE_SECS)
                .add();
        }
        script
            .step("ships stations sandbox: back to the default theme")
            .on_enter(|world: &mut World| {
                *world.resource_mut::<SelectedUiTheme>() = SelectedUiTheme::default();
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: snapshot HOME's targets")
            .on_enter({
                let before = before.clone();
                move |world: &mut World| *before.lock().unwrap() = keep_snapshot(world)
            })
            .until(frames(1))
            .add()
            .click_named(
                "ships stations sandbox: open Add item",
                SHIPS_TARGET_ADD,
                ui_node_present(pick.clone()),
                BEAT_SECS,
            )
            .step("ships stations sandbox: Escape closes Add item")
            .on_enter(press_key(KeyCode::Escape))
            .until({
                let pick = pick.clone();
                when(move |world| !has_node(world, &pick))
            })
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: let Escape go")
            .on_enter(release_key(KeyCode::Escape))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check Escape sent nothing")
            .on_enter({
                let before = before.clone();
                move |world: &mut World| {
                    assert!(
                        !listed(world),
                        "ships_stations_sandbox: Escape on Add item keeps Frame off the list"
                    );
                    assert_eq!(
                        keep_snapshot(world),
                        *before.lock().unwrap(),
                        "ships_stations_sandbox: Escape on Add item leaves HOME's targets as they were"
                    );
                    let targets = rows_named(world, SHIPS_TARGET_PREFIX);
                    assert!(
                        !targets.iter().any(|target| target == REMOVED_ITEM),
                        "ships_stations_sandbox: Escape on Add item adds no Target row: {targets:?}"
                    );
                    info!(
                        "ships_stations_sandbox: PASS Escape closes the Add item popup and sends \
                         no Keep"
                    );
                }
            })
            .until(frames(1))
            .add()
            .click_named(
                "ships stations sandbox: open Add item again",
                SHIPS_TARGET_ADD,
                ui_node_present(pick.clone()),
                BEAT_SECS,
            )
            // The search brings Frame to the top of the list.
            .step("ships stations sandbox: search Frame")
            .on_enter(type_text("Frame"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "ships stations sandbox: pick Frame",
                &pick,
                when(listed),
                BEAT_SECS,
            )
            .step("ships stations sandbox: settle Add item")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check the row is back")
            .on_enter({
                let pick = pick.clone();
                move |world: &mut World| {
                    assert_eq!(
                        books(world, HOME_ID)
                            .and_then(|books| books.keep.get(&ItemDesignId::from(REMOVED_ITEM)))
                            .copied(),
                        Some(KEEP_ADD_COUNT),
                        "ships_stations_sandbox: the pick keeps Frame at {KEEP_ADD_COUNT}"
                    );
                    let mut expected = before.lock().unwrap().clone();
                    expected.push((REMOVED_ITEM.to_string(), KEEP_ADD_COUNT));
                    expected.sort();
                    assert_eq!(
                        keep_snapshot(world),
                        expected,
                        "ships_stations_sandbox: the pick changes only Frame"
                    );
                    assert!(
                        !has_node(world, &pick),
                        "ships_stations_sandbox: the pick closes the popup"
                    );
                    let targets = rows_named(world, SHIPS_TARGET_PREFIX);
                    assert!(
                        targets.iter().any(|target| target == REMOVED_ITEM),
                        "ships_stations_sandbox: Add item puts the row back: {targets:?}"
                    );
                    info!(
                        "ships_stations_sandbox: PASS Add item pick keeps Frame at \
                         {KEEP_ADD_COUNT}, closes the popup and puts the row back"
                    );
                }
            })
            .until(frames(1))
            .add()
    }

    /// HOME's Trade targets on the books, as sorted (item, count) pairs.
    fn keep_snapshot(world: &World) -> Vec<(String, u32)> {
        books(world, HOME_ID).map_or_else(Vec::new, |books| {
            books
                .keep
                .iter()
                .map(|(item, count)| (item.to_string(), *count))
                .collect()
        })
    }

    /// A node named `name` exists, laid out or not.
    fn has_node(world: &World, name: &str) -> bool {
        world
            .try_query::<&Name>()
            .is_some_and(|mut names| names.iter(world).any(|each| each.as_str() == name))
    }

    /// The node named `name`.
    fn ui_entity(world: &mut World, name: &str) -> Option<Entity> {
        let mut named = world.query::<(Entity, &Name)>();
        named
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
    }

    /// The Home Lighter's run.
    fn lighter_run(world: &World) -> Option<WorkerRunType> {
        let lighter = staged(world, HOME_WORKER_IDS[1])?;
        Some(world.get::<StationAssignment>(lighter)?.run.clone())
    }

    /// Shoot the pane as it stands in each of [`THEMES`] as
    /// `{prefix}-{theme}.png`, then go back to the default theme.
    fn shoot_in_themes(
        mut script: AutopilotPlugin<GameStates>,
        prefix: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        for (theme, tag) in THEMES {
            let shot = format!("{prefix}-{tag}.png");
            let wait = shot.clone();
            script = script
                .step(format!("ships stations sandbox: {prefix} in {tag}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("ships stations sandbox: settle {prefix} in {tag}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("ships stations sandbox: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(&wait))
                .deadline(SHOT_DEADLINE_SECS)
                .add();
        }
        script
            .step(format!(
                "ships stations sandbox: {prefix} back to the default theme"
            ))
            .on_enter(|world: &mut World| {
                *world.resource_mut::<SelectedUiTheme>() = SelectedUiTheme::default();
            })
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// Open the Stations tab for the first time in each of [`THEMES`],
    /// Hardware first, docked at SHOP, and shoot Buy station as the tab first
    /// paints it: `stations-buy-first-{theme}.png`. The interface closes
    /// between the two, so each open spawns the page afresh.
    fn shoot_first_buy(mut script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        for (theme, tag) in [THEMES[1], THEMES[0]] {
            let shot = format!("stations-buy-first-{tag}.png");
            let wait = shot.clone();
            script = script
                .step(format!(
                    "ships stations sandbox: {tag} before the Stations tab"
                ))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("ships stations sandbox: open Stations in {tag}"))
                .on_enter(|world: &mut World| {
                    station_void::open_pane(world, InterfacePaneType::Stations);
                })
                .until(ui_node_present(STATION_BUY_BUTTON))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("ships stations sandbox: settle Stations in {tag}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("ships stations sandbox: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(&wait))
                .deadline(SHOT_DEADLINE_SECS)
                .add()
                .step(format!("ships stations sandbox: close Stations in {tag}"))
                .on_enter(|world: &mut World| {
                    world
                        .resource_mut::<NextState<PauseStates>>()
                        .set(PauseStates::Unpaused);
                })
                .until(when(|world| {
                    !station_void::interface_up(world.get_resource::<State<PauseStates>>())
                }))
                .deadline(BEAT_SECS)
                .add();
        }
        script
            .step("ships stations sandbox: first Buy back to the default theme")
            .on_enter(|world: &mut World| {
                *world.resource_mut::<SelectedUiTheme>() = SelectedUiTheme::default();
            })
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// Open `pane` with the Ships filter on `job`.
    fn open_ships(world: &mut World, job: ShipJobFilterType) {
        world.resource_mut::<ShipsRuntime>().show(job, None);
        station_void::open_pane(world, InterfacePaneType::Ships);
    }

    /// Open the Stations pane on `pick`.
    fn open_stations(world: &mut World, pick: StationPickType) {
        world.resource_mut::<StationsRuntime>().picked = Some(pick);
        station_void::open_pane(world, InterfacePaneType::Stations);
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("ships stations sandbox: load the void, dock and hire")
            .enter(GameStates::Loading)
            .until(when(cast_stands))
            .diagnose(|world| {
                let guard = ships_stations_void::joined(world, ships_stations_void::GUARD_ID)
                    .map(|guard| world.get::<HireContract>(guard).is_some());
                format!(
                    "{:?}, guard hired {guard:?}",
                    world.get_resource::<Staging>()
                )
            })
            .deadline(LOAD_SECS)
            .add();
        if tabs_loop() {
            return tab_tour(script);
        }
        let script = shoot_first_buy(script)
            .step("ships stations sandbox: open the Ships tab")
            .on_enter(|world: &mut World| open_ships(world, ShipJobFilterType::All))
            .until(ui_node_present(format!("{SHIPS_ROW_PREFIX}Escort")))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: settle the table")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check and shoot All")
            .on_enter(|world: &mut World| {
                assert_all_rows(world);
                shoot(world, SHIPS_SHOT);
            })
            .until(shot_written(SHIPS_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
        let script = shoot_in_themes(script, "ships-polish-all")
            .step("ships stations sandbox: dismiss the Shop Guard")
            .on_enter(|world: &mut World| {
                // The Escort and the Guard hold both fleet sides; dismissing
                // the Guard frees one, so Hire is live in the For hire frame.
                // The full-fleet tag is system_station_hire's claim.
                let guard = ships_stations_void::joined(world, ships_stations_void::GUARD_ID)
                    .expect("the Shop Guard joined");
                world.write_message(HireDismissCommand { escort: guard });
            })
            .until(when(|world| {
                ships_stations_void::joined(world, ships_stations_void::GUARD_ID)
                    .is_none_or(|guard| world.get::<PlayerFleetMarker>(guard).is_none())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: filter For hire")
            .on_enter(|world: &mut World| {
                open_ships(world, ShipJobFilterType::ForHire);
                // A worker for hire, so the detail shows Hire and Info.
                let hauler = staged(world, SHOP_WORKER_ID).expect("the Shop Hauler is up");
                world.resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(hauler));
            })
            .until(ui_node_present(SHIPS_HIRE))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: settle For hire")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check and shoot For hire")
            .on_enter(|world: &mut World| {
                assert_for_hire_rows(world);
                assert_hire_live(world);
                shoot(world, FOR_HIRE_SHOT);
            })
            .until(shot_written(FOR_HIRE_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
        let script = shoot_in_themes(script, "ships-polish-forhire")
            .step("ships stations sandbox: open HOME on the Stations tab")
            .on_enter(|world: &mut World| {
                open_stations(world, StationPickType::Owned(body_id(HOME_ID)));
            })
            .until(ui_node_present(format!("{STATIONS_ROW_PREFIX}HOME")))
            .deadline(BEAT_SECS)
            .add();
        let script = type_over_the_top(script)
            .step("ships stations sandbox: type a Credits amount")
            .on_enter(|world: &mut World| {
                let field = format!("{STATIONS_CREDITS}Field");
                let mut fields = world.query::<(&Name, &mut TextFieldValue)>();
                let (_, mut value) = fields
                    .iter_mut(world)
                    .find(|(name, _)| name.as_str() == field)
                    .expect("the Credits field is up");
                value.0 = CREDITS_TYPED.to_string();
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check and shoot HOME")
            .on_enter(|world: &mut World| {
                assert_station_rows(world);
                shoot(world, OWNED_SHOT);
            })
            .until(shot_written(OWNED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
        let script = shoot_in_themes(script, "stations-polish-credits")
            .step("ships stations sandbox: pick SHOP")
            .on_enter(|world: &mut World| open_stations(world, StationPickType::Docked))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: shoot SHOP")
            .on_enter(|world: &mut World| shoot(world, DOCKED_SHOT))
            .until(shot_written(DOCKED_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("ships stations sandbox: pick the Home Hauler")
            .on_enter(|world: &mut World| {
                open_ships(world, ShipJobFilterType::All);
                let hauler = staged(world, HOME_WORKER_IDS[0]).expect("the Home Hauler is up");
                world.resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(hauler));
            })
            .until(ui_node_present(SHIPS_TARGET_ADD))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: settle the trader")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check and shoot the trader")
            .on_enter(|world: &mut World| {
                assert_trader_detail(world);
                shoot(world, TRADER_SHOT);
            })
            .until(shot_written(TRADER_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add();
        let script = remove_and_add_back(script)
            .step("ships stations sandbox: put the Home Lighter on Idle")
            .on_enter(|world: &mut World| {
                let lighter = staged(world, HOME_WORKER_IDS[1]).expect("the Home Lighter is up");
                world.resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(lighter));
                world.write_message(StationLedgerCommand::Job {
                    station: body_id(HOME_ID),
                    worker: body_id(HOME_WORKER_IDS[1]),
                    run: WorkerRunType::Idle,
                });
            })
            .until(when(|world| {
                lighter_run(world) == Some(WorkerRunType::Idle)
            }))
            .diagnose(|world| format!("the Home Lighter flies {:?}", lighter_run(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: settle Idle")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check and shoot Idle")
            .on_enter(|world: &mut World| {
                // A run's data comes from the station: Trade and Patrol need
                // nothing more, though the Lighter was HOME's only patrol.
                // Mine needs a rock near HOME, and the void has none.
                assert!(
                    live(world, &format!("{SHIPS_WORKER_JOB_PREFIX}Trade")),
                    "ships_stations_sandbox: an Idle worker can take a Trade run"
                );
                assert!(
                    live(world, &format!("{SHIPS_WORKER_JOB_PREFIX}Patrol")),
                    "ships_stations_sandbox: Patrol is live with no other patrol at HOME"
                );
                assert!(
                    !live(world, &format!("{SHIPS_WORKER_JOB_PREFIX}Mine")),
                    "ships_stations_sandbox: Mine is off with no rock near HOME"
                );
                assert!(
                    picked(world, &job("Idle")),
                    "ships_stations_sandbox: the Home Lighter's Job lights Idle"
                );
                info!("ships_stations_sandbox: PASS Job puts the Home Lighter on Idle");
                shoot(world, IDLE_SHOT);
            })
            .until(shot_written(IDLE_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("ships stations sandbox: put the Home Lighter back on Patrol")
            .on_enter(|world: &mut World| {
                world.write_message(StationLedgerCommand::Job {
                    station: body_id(HOME_ID),
                    worker: body_id(HOME_WORKER_IDS[1]),
                    run: WorkerRunType::Patrol,
                });
            })
            .until(when(|world| lighter_loop_round(world, HOME_ID, HOME_AT)))
            .diagnose(lighter_diagnosis)
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: Move the Home Lighter to OUTPOST")
            .on_enter(|world: &mut World| {
                info!(
                    "ships_stations_sandbox: PASS Patrol fits the Home Lighter's loop round \
                     HOME; its run starts at HOME's gate"
                );
                world.write_message(StationLedgerCommand::Move {
                    station: body_id(HOME_ID),
                    worker: body_id(HOME_WORKER_IDS[1]),
                    to: body_id(OUTPOST_ID),
                });
            })
            .until(when(|world| {
                lighter_loop_round(world, OUTPOST_ID, OUTPOST_AT)
            }))
            .diagnose(lighter_diagnosis)
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: the moved patrol works for OUTPOST")
            .on_enter(|_: &mut World| {
                info!(
                    "ships_stations_sandbox: PASS Move fits the Home Lighter's loop round \
                     OUTPOST; its run starts at OUTPOST's gate"
                );
            })
            .until(frames(1))
            .add();
        switch_to_a_hire(assign_a_worker(script))
    }

    /// The Home Hauler, a HOME trader.
    fn home_hauler(world: &World) -> Option<Entity> {
        staged(world, HOME_WORKER_IDS[0])
    }

    /// `ship` flies in the player's fleet.
    fn follows(world: &World, ship: Option<Entity>) -> bool {
        ship.is_some_and(|ship| world.get::<PlayerFleetMarker>(ship).is_some())
    }

    /// The worker `stem` is on `station`'s books and its ship works for it:
    /// its run, when it is.
    fn homed_run(
        world: &World,
        ship: Option<Entity>,
        stem: &str,
        station: &str,
    ) -> Option<WorkerRunType> {
        let ship = ship?;
        books(world, station)?.workers.get(&body_id(stem))?;
        let assignment = world.get::<StationAssignment>(ship)?;
        (assignment.station == body_id(station) && world.get::<PlayerFleetMarker>(ship).is_none())
            .then(|| assignment.run.clone())
    }

    /// The Home Hauler in the fleet: Fleet lit, Order Follow lit with Hold
    /// beside it, and the station jobs of HOME, the nearest owned station:
    /// Mine off with no rock near HOME.
    fn assert_follow_detail(world: &mut World) {
        assert_eq!(
            rows_named(world, SHIPS_WORKER_JOB_PREFIX),
            ["Mine", "Trade", "Patrol", "Idle", "Fleet"],
            "ships_stations_sandbox: an own fleet ship's Job lists the station jobs and Fleet"
        );
        assert!(
            picked(world, &job("Fleet")) && picked(world, &order("Follow")),
            "ships_stations_sandbox: Fleet and Follow are lit"
        );
        assert!(
            live(world, &order("Hold")) && !up(world, SHIPS_STATION),
            "ships_stations_sandbox: Hold stands beside Follow, and a fleet ship has no Station"
        );
        assert!(
            live(world, &job("Idle")) && !live(world, &job("Mine")),
            "ships_stations_sandbox: HOME's jobs: Idle live, Mine off"
        );
        info!("ships_stations_sandbox: PASS Fleet takes the Home Hauler into the fleet");
    }

    /// A ship homed at HOME: Idle lit, Fleet live, no Order.
    fn assert_home_detail(world: &mut World) {
        assert_eq!(
            rows_named(world, SHIPS_WORKER_JOB_PREFIX),
            ["Mine", "Trade", "Patrol", "Idle", "Fleet"],
            "ships_stations_sandbox: a station ship's Job lists the station jobs and Fleet"
        );
        assert!(
            picked(world, &job("Idle")),
            "ships_stations_sandbox: a newly homed ship is on Idle"
        );
        assert!(
            !up(world, &order("Hold")),
            "ships_stations_sandbox: a station ship has no Order"
        );
    }

    /// Pick `ship` on the Ships tab.
    fn pick(world: &mut World, ship: Entity) {
        world.resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(ship));
    }

    /// Walk the Home Hauler's Job by clicks: Fleet, Idle at HOME, then
    /// Trade; shoot each in both themes.
    fn assign_a_worker(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let script = script
            .step("ships stations sandbox: pick the Home Hauler")
            .on_enter(|world: &mut World| {
                let hauler = home_hauler(world).expect("the Home Hauler is up");
                pick(world, hauler);
            })
            .until(ui_node_present(job("Fleet")))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: settle the Home Hauler")
            .until(frames(SETTLE_FRAMES))
            .add()
            .click_named(
                "ships stations sandbox: Job Fleet",
                &job("Fleet"),
                when(|world| follows(world, home_hauler(world))),
                BEAT_SECS,
            )
            .step("ships stations sandbox: settle Follow")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check Follow")
            .on_enter(|world: &mut World| {
                assert!(
                    books(world, HOME_ID).is_some_and(|books| !books
                        .workers
                        .contains_key(&body_id(HOME_WORKER_IDS[0]))),
                    "ships_stations_sandbox: Fleet takes the Home Hauler off HOME's books"
                );
                assert_follow_detail(world);
            })
            .until(frames(1))
            .add();
        let script = shoot_in_themes(script, "ships-assign-follow")
            .click_named(
                "ships stations sandbox: Job Idle at HOME",
                &job("Idle"),
                when(|world| {
                    homed_run(world, home_hauler(world), HOME_WORKER_IDS[0], HOME_ID)
                        == Some(WorkerRunType::Idle)
                }),
                BEAT_SECS,
            )
            .step("ships stations sandbox: settle HOME")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check HOME")
            .on_enter(|world: &mut World| {
                assert_home_detail(world);
                info!("ships_stations_sandbox: PASS Idle homes the Home Hauler at HOME");
            })
            .until(frames(1))
            .add();
        let script = shoot_in_themes(script, "ships-assign-home")
            .click_named(
                "ships stations sandbox: Job Trade",
                &job("Trade"),
                when(|world| {
                    matches!(
                        homed_run(world, home_hauler(world), HOME_WORKER_IDS[0], HOME_ID),
                        Some(WorkerRunType::Trade)
                    )
                }),
                BEAT_SECS,
            )
            .step("ships stations sandbox: settle Trade")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check Trade")
            .on_enter(|world: &mut World| {
                assert!(
                    picked(world, &job("Trade")),
                    "ships_stations_sandbox: Job picks Trade"
                );
                info!("ships_stations_sandbox: PASS Job puts the homed Home Hauler on Trade");
            })
            .until(frames(1))
            .add();
        shoot_in_themes(script, "ships-assign-job")
    }

    /// Pick the hired Shop Hauler and shoot it: a hire's Job is Fleet only,
    /// with Order and its Dismiss.
    fn check_a_hire(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let script = script
            .step("ships stations sandbox: pick the hired Shop Hauler")
            .on_enter(|world: &mut World| {
                open_ships(world, ShipJobFilterType::All);
                let hauler = hired_hauler(world).expect("the Shop Hauler is hired");
                pick(world, hauler);
            })
            .until(ui_node_present(SHIPS_DISMISS))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: settle the hire")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check the hire")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    rows_named(world, SHIPS_WORKER_JOB_PREFIX),
                    ["Fleet"],
                    "ships_stations_sandbox: a hire's Job is Fleet only"
                );
                assert!(
                    picked(world, &job("Fleet")) && picked(world, &order("Follow")),
                    "ships_stations_sandbox: a hire's Fleet and Follow are lit"
                );
                assert!(
                    live(world, &order("Hold")),
                    "ships_stations_sandbox: a hire holds as an own ship does"
                );
                info!("ships_stations_sandbox: PASS a hire's Job is Fleet only, with Order");
            })
            .until(frames(1))
            .add();
        shoot_in_themes(script, "ships-assign-hire")
    }

    /// The hired Shop Hauler, once it flies in the fleet under a contract.
    fn hired_hauler(world: &World) -> Option<Entity> {
        ships_stations_void::joined(world, SHOP_WORKER_ID).filter(|hauler| {
            world.get::<HireContract>(*hauler).is_some()
                && world.get::<PlayerFleetMarker>(*hauler).is_some()
        })
    }

    /// Whether `ship` is docked with `partner`.
    fn docked_with(world: &World, ship: Entity, partner: Entity) -> bool {
        world
            .get::<DockedShip>(ship)
            .and_then(|docked| world.get::<DockingConnection>(docked.connection))
            .is_some_and(|connection| {
                [connection.first_ship, connection.second_ship].contains(&partner)
            })
    }

    /// The player's ship root.
    fn player(world: &World) -> Option<Entity> {
        let mut players = world.try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?;
        players.single(world).ok()
    }

    /// The hired Shop Hauler docked to the player's ship.
    fn hauler_docked_to_player(world: &World) -> bool {
        hired_hauler(world)
            .zip(player(world))
            .is_some_and(|(hauler, player)| docked_with(world, hauler, player))
    }

    /// Hire the Shop Hauler, dock it to the player's ship and shoot its
    /// detail with Switch: a hired ship docked to the player is a Switch
    /// target. SHOP has one collar and the player's tender one port, so the
    /// player first leaves SHOP for open space.
    fn switch_to_a_hire(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let script = script
            .step("ships stations sandbox: hire the Shop Hauler")
            .on_enter(|world: &mut World| {
                let hauler = staged(world, SHOP_WORKER_ID).expect("the Shop Hauler is up");
                world.write_message(
                    nova_protocol::nova_interface::deals::prelude::WorkerDealCommand {
                        worker: hauler,
                    },
                );
            })
            .until(when(|world| hired_hauler(world).is_some()))
            .deadline(BEAT_SECS)
            .add();
        let script = check_a_hire(script)
            .step("ships stations sandbox: undock the player from SHOP")
            .on_enter(|world: &mut World| {
                // The interface freezes the world; the docks need it running.
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
                let hauler = hired_hauler(world).expect("the Shop Hauler is hired");
                world.write_message(FleetOrderCommand {
                    ship: hauler,
                    order: FleetOrderType::Hold,
                });
                let player = player(world).expect("the player's ship stands");
                world.trigger(DockingReleaseRequest { entity: player });
            })
            .until(when(|world| {
                player(world).is_some_and(|player| world.get::<DockedShip>(player).is_none())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: move the player clear of SHOP")
            .on_enter(|world: &mut World| {
                let player = player(world).expect("the player's ship stands");
                let at = world
                    .get::<Position>(player)
                    .expect("the player has a pose")
                    .0
                    + Vec3::Y * Meters(CLEAR_OF_SHOP_M).to_engine();
                let mut ship = world.entity_mut(player);
                ship.insert((Position(at), LinearVelocity::ZERO, AngularVelocity::ZERO));
                ship.get_mut::<Transform>()
                    .expect("the player has a transform")
                    .translation = at;
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: dock the hired Shop Hauler to the player")
            .each(|world: &mut World, _, _| {
                if hauler_docked_to_player(world) {
                    return;
                }
                let (Some(hauler), Some(player)) = (hired_hauler(world), player(world)) else {
                    return;
                };
                open_world_stage::berth_and_dock_clear(world, hauler, player);
            })
            .until(when(hauler_docked_to_player))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: pick the hired Shop Hauler")
            .on_enter(|world: &mut World| {
                open_ships(world, ShipJobFilterType::All);
                let hauler = hired_hauler(world).expect("the Shop Hauler is hired");
                world.resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(hauler));
            })
            .until(ui_node_present(SHIPS_SWITCH))
            .deadline(BEAT_SECS)
            .add()
            .step("ships stations sandbox: settle Switch")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("ships stations sandbox: check Switch")
            .on_enter(|world: &mut World| {
                assert!(
                    hauler_docked_to_player(world),
                    "ships_stations_sandbox: the hired Shop Hauler stays docked to the player"
                );
                assert!(
                    live(world, SHIPS_SWITCH),
                    "ships_stations_sandbox: a hired ship docked to the player shows a live Switch"
                );
                info!(
                    "ships_stations_sandbox: PASS a hired ship docked to the player shows Switch"
                );
            })
            .until(frames(1))
            .add();
        shoot_in_themes(script, "ships-switch")
            .step("ships stations sandbox: note the hire's name")
            .on_enter(|world: &mut World| {
                let hauler = hired_hauler(world).expect("the Shop Hauler is hired");
                let name = world
                    .get::<Name>(hauler)
                    .expect("the Shop Hauler has a name")
                    .to_string();
                world.insert_resource(SwitchTargetName(name));
            })
            .until(frames(1))
            .add()
            .click_named(
                "ships stations sandbox: Switch into the hire",
                SHIPS_SWITCH,
                when(|world| {
                    let want = &world.resource::<SwitchTargetName>().0;
                    player(world)
                        .and_then(|player| world.get::<Name>(player))
                        .is_some_and(|name| name.as_str() == want)
                }),
                BEAT_SECS,
            )
            .step("ships stations sandbox: check the Switch")
            .on_enter(|_: &mut World| {
                info!("ships_stations_sandbox: PASS Switch flies the hire under its name");
            })
            .until(frames(1))
            .add()
    }

    /// The hire's name as Switch reads it, before the press: the player's
    /// root takes it.
    #[derive(Resource)]
    struct SwitchTargetName(String);

    /// The Home Lighter is on `station`'s books on a Patrol that started at
    /// the gate or waits for it, and its crew's loop circles `at`: every waypoint
    /// within the patrol radius past the station's clearance, the leash
    /// centred on the loop.
    fn lighter_loop_round(world: &World, station: &str, at: Meters3) -> bool {
        let Some(lighter) = staged(world, HOME_WORKER_IDS[1]) else {
            return false;
        };
        let Some(record) =
            books(world, station).and_then(|books| books.workers.get(&body_id(HOME_WORKER_IDS[1])))
        else {
            return false;
        };
        let Some(route) = world.get::<AIPatrolRoute>(lighter) else {
            return false;
        };
        let centre = at.to_engine();
        let reach = Meters(LOOP_REACH).to_engine();
        // Due, or past the gate with its timetable kept: the Patrol job landed,
        // not the Idle before.
        lighter_run(world) == Some(WorkerRunType::Patrol)
            && (record.due || record.run.is_some())
            && !record.refit_patrol
            && route.waypoints.len() >= 2
            && route
                .waypoints
                .iter()
                .all(|waypoint| waypoint.distance(centre) <= reach)
            && world
                .get::<AILeash>(lighter)
                .is_none_or(|leash| leash.center.distance(centre) <= reach)
    }

    /// Where the Home Lighter's run and loop stand.
    fn lighter_diagnosis(world: &World) -> String {
        let lighter = staged(world, HOME_WORKER_IDS[1]);
        let route = lighter.and_then(|lighter| world.get::<AIPatrolRoute>(lighter));
        let worker = body_id(HOME_WORKER_IDS[1]);
        let record = [HOME_ID, OUTPOST_ID].into_iter().find_map(|id| {
            books(world, id)
                .and_then(|books| books.workers.get(&worker))
                .map(|record| (id, record.due, record.refit_patrol))
        });
        format!(
            "the Home Lighter flies {:?}, books (station, due, refit) {record:?}, loop {:?}",
            lighter_run(world),
            route.map(|route| &route.waypoints)
        )
    }
}
