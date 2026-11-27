//! craft_sandbox: start docked at a station that offers Craft, with ore and
//! credits aboard, and run recipes from the Craft view of the Inventory tab.
//!
//! The shipped waystation (`block_waystation`) stands in a void; Craft is
//! one of its services, so its Station recipes at or below its advancement
//! (0.25) run here as well as the Ship recipes; rail slugs (0.5) have no
//! row. The player's hull is the tender from `shared/docking_pair.rs`.
//! THE HOLD AND THE BALANCE ARE DISCLOSED FIXTURE STATE: 12 iron ore, 6
//! stone ore, 6 carbon ore and 300 cr, and no alloy plate, so the torpedo
//! row can make 0.
//!
//! What to do:
//!
//! 1. press Tab, open the Inventory tab and click Craft in the Items / Craft
//!    switch at the left of its head;
//! 2. click a recipe row: the Craft panel shows the recipe card with what the
//!    hold has of each input, the fee of a Station recipe and the time;
//! 3. set the batches under the card, or Max for every batch the hold and the
//!    balance cover; click Make;
//! 4. Esc or Items returns to the Items view;
//! 5. close Tab: the job runs only while you fly, and the chip under the RCS
//!    chip shows it. Each batch takes its inputs and fee and adds its output.
//!
//! A recipe the hold cannot cover, the torpedo here, reads `0 / 0` with an
//! empty meter, and Max and Make are disabled. Press D to undock: the
//! Station recipes leave the table, and a running Station job stops. The diagnostics layer (F3) is on at
//! start: a panel line with the hold and the balance, and the running job.
//!
//! ```text
//! nix develop --command cargo run --example craft_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk checks the staging, opens the Inventory tab, clicks Craft, checks the
//! recipe rows, sets two batches on the slider, starts them, presses Esc
//! back to the Items view, closes the interface until the first batch lands,
//! reopens the Craft view on the running job, then undocks and checks that
//! only Ship recipes show. `NOVA_CAPTURE=1` shoots the Items view, the
//! torpedo at `0 / 0`, the card at two batches, the running job and the
//! undocked table; the `0 / 0` and undocked frames again in Hardware.

#[expect(dead_code, reason = "this example flies the tender and moors no spar")]
#[path = "shared/docking_pair.rs"]
mod docking_pair;
#[path = "shared/open_world_stage.rs"]
mod open_world_stage;
#[path = "shared/station_void.rs"]
mod station_void;

use bevy::prelude::*;
use diagnostics::{DiagnosticsPanel, DiagnosticsSystems};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

/// The waystation's park, meters.
const STATION_POSITION: Meters3 = Meters3::new(0.0, 0.0, -150.0);
/// The station's scenario id and name.
const STATION_ID: &str = "waystation";
const STATION_NAME: &str = "WAYSTATION";
/// The player's ship name.
const PLAYER_NAME: &str = "Tender";
/// The fixture hold.
const HOLD: [(&str, u32); 3] = [("IronOre", 12), ("StoneOre", 6), ("CarbonOre", 6)];
/// The fixture balance.
const CREDITS: u32 = 300;

/// The intro line.
const INTRO: &str =
    "Docked with ore: Tab, Inventory, Craft, click a recipe, set the batches, Make, close Tab.";

fn main() -> bevy::app::AppExit {
    let mut app = AppBuilder::new().with_game_plugins(craft_plugin).build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.add_systems(
        PostUpdate,
        draw_the_craft
            .in_set(DiagnosticsSystems)
            .after(TransformSystems::Propagate)
            .run_if(in_state(GameStates::Playing)),
    );

    if std::env::var_os("NOVA_AUTOPILOT").is_some() {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(Startup, force_capture_resolution);
    }
    app.add_plugins(smoke::script());

    app.run()
}

fn craft_plugin(app: &mut App) {
    app.init_resource::<Staging>();
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(Update, stage_the_dock.run_if(in_state(GameStates::Playing)));
}

fn load_the_void(mut commands: Commands, game_assets: Res<GameAssets>) {
    let player = station_void::player(
        PLAYER_NAME,
        station_void::tender_berth(STATION_POSITION),
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            inventory: station_void::stock(&HOLD),
            credits: CREDITS,
            ..default()
        },
    );
    commands.trigger(LoadScenario(station_void::void(
        "craft_sandbox",
        "Craft Sandbox",
        vec![
            station_void::waystation(STATION_ID, STATION_NAME, STATION_POSITION),
            player,
        ],
        &[(STATION_POSITION, 1.0)],
        &game_assets,
    )));
}

/// Whether the first dock was staged. The staging stops there, so the player
/// can undock and fly.
#[derive(Resource, Default)]
struct Staging {
    docked: bool,
}

/// Put the player on the waystation's berth and ask to dock, each frame
/// until the dock takes.
fn stage_the_dock(world: &mut World) {
    if world.resource::<Staging>().docked {
        return;
    }
    if station_void::berth_and_dock_at(world, STATION_ID) {
        world.resource_mut::<Staging>().docked = true;
        info!("craft_sandbox: docked at {STATION_NAME}; TAB opens the interface");
    }
}

/// The panel: the hold, the balance and the running job.
fn draw_the_craft(
    mut panel: ResMut<DiagnosticsPanel>,
    items: Res<GameItems>,
    recipes: Res<GameRecipes>,
    pause: Option<Res<State<PauseStates>>>,
    q_player: Query<
        (
            &ShipInventory,
            &ShipCredits,
            Option<&ShipCraftJob>,
            Has<DockedShip>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
) {
    let Ok((hold, credits, job, docked)) = q_player.single() else {
        return;
    };
    let held: Vec<String> = hold
        .stacks()
        .map(|(item, count)| format!("{count} {}", items.design(item).name))
        .collect();
    panel.line(format!("Hold: {}; {} cr", held.join(", "), credits.0));
    match job {
        Some(job) => {
            let recipe = recipes.design(&job.recipe);
            panel.line(format!(
                "Job: {} batch {}/{}, {:.0}%, {:.1} s left",
                job.recipe,
                job.done + 1,
                job.queued,
                job.progress(recipe) * 100.0,
                job.remaining_secs(recipe)
            ));
        }
        None => panel.line("Job: none".to_string()),
    }
    panel.detail(format!(
        "Hold load: {} / {}",
        kg_text(u64::from(hold.used_g(&items))),
        kg_text(u64::from(hold.capacity_g()))
    ));
    if station_void::interface_up(pause.as_deref()) {
        panel.hint("Craft", "click a recipe, set the batches, Make");
    } else if docked {
        panel.hint("TAB", "Inventory, Craft");
        panel.hint("D", "undock");
    } else {
        panel.hint("TAB", "Inventory, Craft: undocked, only Ship recipes show");
    }
}

mod smoke {
    use std::sync::Arc;

    use bevy::ui_widgets::SliderRange;
    use nova_protocol::{
        nova_debug::harness::{AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            craft::prelude::*, inventory::INVENTORY_VIEW_PREFIX, pane::InterfacePaneType,
        },
    };
    use nova_ui::{
        prelude::{Amount, VerbGate},
        theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    };

    use super::*;

    /// Seconds the walk gives the void to load and the dock to take.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 60.0;
    /// Real seconds the first 8 s batch may take under a software renderer.
    const BATCH_SECS: f32 = 240.0;
    /// Frames the Craft view gets to build its rows and card.
    const SETTLE_FRAMES: u32 = 10;

    const PDC_RECIPE: &str = "base/pdc_round";
    /// The batches the walk sets on the slider and starts.
    const BATCHES: u32 = 2;
    const TORPEDO_RECIPE: &str = "base/torpedo";
    /// Needs station advancement 0.5, above the waystation's 0.25.
    const RAIL_SLUG_RECIPE: &str = "base/rail_slug";

    /// The frames the capture path writes.
    const INVENTORY_SHOT: &str = "craft-sandbox-inventory.png";
    const IDLE_SHOT: &str = "craft-sandbox-idle.png";
    const RUNNING_SHOT: &str = "craft-sandbox-running.png";

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn row(recipe: &str) -> String {
        craft_row_name(&RecipeDesignId::from(recipe))
    }

    fn switch(view: &str) -> String {
        format!("{INVENTORY_VIEW_PREFIX}{view}")
    }

    fn player(world: &mut World) -> Entity {
        station_void::player_root(world).expect("craft_sandbox: a player")
    }

    fn held(world: &mut World, id: &str) -> u32 {
        let player = player(world);
        world
            .get::<ShipInventory>(player)
            .expect("craft_sandbox: the player carries a hold")
            .count(&ItemDesignId::from(id))
    }

    fn job(world: &World) -> Option<ShipCraftJob> {
        world
            .try_query_filtered::<&ShipCraftJob, With<PlayerSpaceshipMarker>>()
            .and_then(|mut query| query.iter(world).next().cloned())
    }

    /// Every text under the UI node named `name`, depth first.
    fn texts_under(world: &mut World, name: &str) -> Vec<String> {
        let root = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
            .unwrap_or_else(|| panic!("craft_sandbox: a node named {name}"));
        let mut texts = Vec::new();
        let mut stack = vec![root];
        while let Some(entity) = stack.pop() {
            if let Some(text) = world.get::<Text>(entity) {
                texts.push(text.0.clone());
            }
            if let Some(span) = world.get::<TextSpan>(entity) {
                texts.push(span.0.clone());
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter().rev());
            }
        }
        texts
    }

    /// The staging: docked at the waystation, which offers Craft, with the
    /// fixture hold and balance and no job.
    fn assert_the_staging(world: &mut World) {
        let station = station_void::station_root(world, STATION_ID)
            .expect("craft_sandbox: the waystation is up");
        assert!(
            station_void::docked_at(world, STATION_ID),
            "craft_sandbox: the player starts docked at the waystation"
        );
        let services = world
            .get::<StationServices>(station)
            .expect("craft_sandbox: a station root carries its services");
        assert!(
            services.0.contains(&StationServiceType::Craft),
            "craft_sandbox: the waystation must offer Craft: {services:?}"
        );
        for (id, count) in HOLD {
            assert_eq!(held(world, id), count, "craft_sandbox: {id} aboard");
        }
        let player = player(world);
        assert_eq!(
            world.get::<ShipCredits>(player).map(|credits| credits.0),
            Some(CREDITS)
        );
        assert!(job(world).is_none(), "craft_sandbox: no job at the start");
        station_void::assert_at_rest(world, player, station);
        info!("craft_sandbox: PASS staged docked with the fixture hold");
    }

    /// The recipe rows: PDC rounds can make 6 batches and torpedoes 0, for
    /// want of alloy plate, and every base recipe the docked station's
    /// advancement runs has a row: at the waystation's 0.25 the rail slug,
    /// at 0.5, has none.
    fn assert_the_rows(world: &mut World) {
        let rounds = texts_under(world, &row(PDC_RECIPE));
        assert_eq!(
            rounds.last().map(String::as_str),
            Some("6"),
            "craft_sandbox: the hold covers 6 batches of PDC rounds: {rounds:?}"
        );
        let torpedo = texts_under(world, &row(TORPEDO_RECIPE));
        assert_eq!(
            torpedo.last().map(String::as_str),
            Some("0"),
            "craft_sandbox: no alloy plate, no torpedo: {torpedo:?}"
        );
        let shown = world
            .query::<&Name>()
            .iter(world)
            .filter(|name| name.as_str().starts_with("CraftRow-"))
            .count();
        let advancement = world
            .query_filtered::<&StationAdvancement, With<StationMarker>>()
            .single(world)
            .expect("craft_sandbox: one station")
            .0;
        let runs = world
            .resource::<GameRecipes>()
            .0
            .values()
            .filter(|recipe| recipe.site.runs_at(Some(advancement)))
            .count();
        assert_eq!(
            shown, runs,
            "craft_sandbox: every base recipe the station runs shows"
        );
        assert!(
            world
                .query::<&Name>()
                .iter(world)
                .all(|name| name.as_str() != row(RAIL_SLUG_RECIPE)),
            "craft_sandbox: the waystation at {advancement} shows no rail slug row"
        );
        info!("craft_sandbox: PASS the rows: {rounds:?}, {torpedo:?}");
    }

    /// The batch amount row's [`Amount`], on the row that holds the
    /// [`CRAFT_BATCHES`] field.
    fn batch_amount(world: &mut World) -> Amount {
        let mut entity = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, name)| name.as_str() == CRAFT_BATCHES)
            .map(|(entity, _)| entity)
            .expect("craft_sandbox: the batch field");
        loop {
            if let Some(amount) = world.get::<Amount>(entity) {
                return *amount;
            }
            entity = world
                .get::<ChildOf>(entity)
                .expect("craft_sandbox: the batch field sits in an amount row")
                .parent();
        }
    }

    /// The torpedo, short of alloy plate, reads `0 / 0`: a short amount row,
    /// and Make disabled.
    fn assert_the_zero_state(world: &mut World) {
        let amount = batch_amount(world);
        assert_eq!(
            amount,
            Amount {
                value: 0,
                min: 1,
                max: 0
            },
            "craft_sandbox: no alloy plate reads 0 / 0"
        );
        let make = world
            .query::<(&Name, &VerbGate)>()
            .iter(world)
            .find(|(name, _)| name.as_str() == CRAFT_BUTTON)
            .map(|(_, gate)| gate.clone());
        assert_eq!(
            make,
            Some(VerbGate::Disabled),
            "craft_sandbox: Make is disabled at 0"
        );
        info!("craft_sandbox: PASS the torpedo reads 0 / 0 with Make disabled");
    }

    /// Undocked, only Ship recipes have a row.
    fn assert_undocked_rows(world: &mut World) {
        let recipes = world.resource::<GameRecipes>().clone();
        let shown: Vec<String> = world
            .query::<&Name>()
            .iter(world)
            .filter_map(|name| name.as_str().strip_prefix("CraftRow-").map(str::to_string))
            .collect();
        assert!(
            !shown.is_empty(),
            "craft_sandbox: Ship recipes show undocked"
        );
        for id in &shown {
            assert_eq!(
                recipes.design(&RecipeDesignId::from(id.as_str())).site,
                CraftSiteType::Ship,
                "craft_sandbox: undocked, {id} must not show"
            );
        }
        info!(
            "craft_sandbox: PASS undocked, only the {} Ship recipes show",
            shown.len()
        );
    }

    /// Settle, shoot `{stem}.png` in Phosphor, then `{stem}-hardware.png` in
    /// Hardware, then go back to Phosphor.
    fn shots(
        script: AutopilotPlugin<GameStates>,
        stem: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let phosphor: &'static str = Box::leak(format!("{stem}.png").into_boxed_str());
        let hardware: &'static str = Box::leak(format!("{stem}-hardware.png").into_boxed_str());
        script
            .step(format!("craft sandbox: settle {stem}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("craft sandbox: shoot {stem}"))
            .on_enter(move |world: &mut World| shoot(world, phosphor))
            .until(shot_written(phosphor))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step(format!("craft sandbox: {stem} in Hardware"))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = HARDWARE_THEME_ID.to_string();
            })
            .until(frames(30))
            .add()
            .step(format!("craft sandbox: shoot {stem} in Hardware"))
            .on_enter(move |world: &mut World| shoot(world, hardware))
            .until(shot_written(hardware))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step(format!("craft sandbox: {stem} back in Phosphor"))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
            })
            .until(frames(30))
            .add()
    }

    /// Put the pointer on the batch slider's track where it reads
    /// [`BATCHES`], from the slider's laid-out box and its range: 12 iron ore
    /// and 6 stone ore cover 6 batches of PDC rounds.
    fn aim_the_slider(world: &mut World) {
        let rect =
            ui_node_rect(world, CRAFT_SLIDER).expect("craft_sandbox: the slider is laid out");
        let range = world
            .query::<(&Name, &SliderRange)>()
            .iter(world)
            .find(|(name, _)| name.as_str() == CRAFT_SLIDER)
            .map(|(_, range)| *range)
            .expect("craft_sandbox: the slider carries its range");
        assert_eq!(
            range,
            SliderRange::new(1.0, 6.0),
            "craft_sandbox: the hold covers 6 batches of PDC rounds"
        );
        let x = rect.min.x + rect.width() * range.thumb_position(BATCHES as f32);
        move_cursor(Vec2::new(x, rect.center().y))(world);
    }

    /// The card at [`BATCHES`]: the batch field, the total time and the
    /// time of each batch follow the slider, and Make is ready.
    fn assert_the_card(world: &mut World) {
        let field = batch_amount(world);
        assert_eq!(
            (field.value, field.max),
            (BATCHES, 6),
            "craft_sandbox: two of six batches"
        );
        let card = texts_under(world, "CraftCardPanel");
        for line in ["PDC round", "16 s", "8 s each", "Weight after"] {
            assert!(
                card.contains(&line.to_string()),
                "craft_sandbox: the card reads {line:?}: {card:?}"
            );
        }
        let make = world
            .query::<(&Name, &VerbGate)>()
            .iter(world)
            .find(|(name, _)| name.as_str() == CRAFT_BUTTON)
            .map(|(_, gate)| gate.clone());
        assert_eq!(make, Some(VerbGate::Ready), "craft_sandbox: Make is ready");
        info!("craft_sandbox: PASS the slider set {BATCHES} batches: {card:?}");
    }

    /// The view started two batches of PDC rounds and took nothing yet.
    fn assert_the_job(world: &mut World) {
        let job = job(world).expect("craft_sandbox: a job runs");
        assert_eq!(
            (job.recipe, job.queued, job.done),
            (RecipeDesignId::from(PDC_RECIPE), BATCHES, 0),
            "craft_sandbox: two batches of PDC rounds run"
        );
        assert_eq!(
            held(world, "IronOre"),
            12,
            "craft_sandbox: a start takes nothing"
        );
        info!("craft_sandbox: PASS the view started 2 batches of PDC rounds");
    }

    /// One batch landed: its inputs left the hold and its rounds entered it,
    /// and the In progress row reads one of two batches done.
    fn assert_the_first_batch(world: &mut World) {
        assert_eq!(
            held(world, "IronOre"),
            11,
            "craft_sandbox: one iron ore spent"
        );
        assert_eq!(
            held(world, "StoneOre"),
            5,
            "craft_sandbox: one stone ore spent"
        );
        assert_eq!(
            held(world, "PdcRound"),
            100,
            "craft_sandbox: 100 rounds made"
        );
        let row = texts_under(world, CRAFT_JOB_ROW);
        assert!(
            row.contains(&"1".to_string()) && row.contains(&" / 2".to_string()),
            "craft_sandbox: the job row reads one of two batches done: {row:?}"
        );
        info!("craft_sandbox: PASS the first batch landed; the row reads {row:?}");
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("craft sandbox: load the void and dock")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.docked)
            }))
            .deadline(LOAD_SECS)
            .add()
            .step("craft sandbox: check the staging")
            .on_enter(assert_the_staging)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: open the Inventory pane")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Inventory);
            })
            .until(ui_node_present(switch("Craft")))
            .deadline(BEAT_SECS)
            .add()
            .step("craft sandbox: settle the Inventory pane")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: shoot the Items view")
            .on_enter(|world: &mut World| shoot(world, INVENTORY_SHOT))
            .until(shot_written(INVENTORY_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .click_named(
                "craft sandbox: open the Craft view",
                &switch("Craft"),
                when(|world| world.resource::<CraftRuntime>().is_open()),
                BEAT_SECS,
            )
            .step("craft sandbox: the Craft view shows")
            .until(ui_node_present(row(TORPEDO_RECIPE)))
            .deadline(BEAT_SECS)
            .add()
            .step("craft sandbox: settle the view")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: check the rows")
            .on_enter(assert_the_rows)
            .until(frames(1))
            .add()
            .click_named(
                "craft sandbox: pick the torpedo row",
                &row(TORPEDO_RECIPE),
                when(|world| {
                    world.resource::<CraftRuntime>().selected()
                        == Some(&RecipeDesignId::from(TORPEDO_RECIPE))
                }),
                BEAT_SECS,
            )
            .step("craft sandbox: settle the torpedo card")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: the torpedo reads 0 / 0")
            .on_enter(assert_the_zero_state)
            .until(frames(1))
            .add();
        let script = shots(script, "craft-zero")
            .click_named(
                "craft sandbox: pick the PDC round row",
                &row(PDC_RECIPE),
                when(|world| {
                    world.resource::<CraftRuntime>().selected()
                        == Some(&RecipeDesignId::from(PDC_RECIPE))
                }),
                BEAT_SECS,
            )
            .step("craft sandbox: settle the card")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: the batch slider is up")
            .until(ui_node_present(CRAFT_SLIDER))
            .diagnose(ui_node_diagnosis(CRAFT_SLIDER))
            .deadline(BEAT_SECS)
            .add()
            .step("craft sandbox: aim at two batches on the slider")
            .on_enter(aim_the_slider)
            .until(pointer_over_node(CRAFT_SLIDER))
            .diagnose(pointer_hover_diagnosis(CRAFT_SLIDER))
            .deadline(BEAT_SECS)
            .add()
            .step("craft sandbox: press the slider track")
            .on_enter(press_mouse(MouseButton::Left))
            .until(when(|world| {
                world.resource::<CraftRuntime>().batches() == BATCHES
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("craft sandbox: let the slider go")
            .on_enter(release_mouse(MouseButton::Left))
            .until(pointer_released())
            .deadline(BEAT_SECS)
            .add()
            .step("craft sandbox: settle the card at two batches")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: check the card")
            .on_enter(assert_the_card)
            .until(frames(1))
            .add()
            .step("craft sandbox: shoot the card at two batches")
            .on_enter(|world: &mut World| shoot(world, IDLE_SHOT))
            .until(shot_written(IDLE_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .click_named(
                "craft sandbox: make",
                CRAFT_BUTTON,
                when(|world| job(world).is_some()),
                BEAT_SECS,
            )
            .step("craft sandbox: check the job")
            .on_enter(assert_the_job)
            .until(frames(1))
            .add()
            .step("craft sandbox: Esc returns to the Items view")
            .on_enter(press_key(KeyCode::Escape))
            .until(when(|world| {
                !world.resource::<CraftRuntime>().is_open()
                    && *world.resource::<InterfacePaneType>() == InterfacePaneType::Inventory
                    && station_void::interface_up(world.get_resource::<State<PauseStates>>())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("craft sandbox: let Esc up")
            .on_enter(release_key(KeyCode::Escape))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: the Esc left the Items view open")
            .on_enter(|world: &mut World| {
                assert!(
                    station_void::interface_up(world.get_resource::<State<PauseStates>>())
                        && *world.resource::<InterfacePaneType>() == InterfacePaneType::Inventory
                        && !world.resource::<CraftRuntime>().is_open(),
                    "craft_sandbox: Esc closes the Craft view, not the interface"
                );
                info!("craft_sandbox: PASS Esc returned to the Items view");
            })
            .until(frames(1))
            .add()
            .step("craft sandbox: close the interface until the first batch lands")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
            })
            .until(when(|world| job(world).is_some_and(|job| job.done >= 1)))
            .deadline(BATCH_SECS)
            .add()
            .step("craft sandbox: reopen the Inventory pane")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Inventory);
            })
            .until(ui_node_present(switch("Craft")))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                "craft sandbox: reopen the Craft view",
                &switch("Craft"),
                when(|world| world.resource::<CraftRuntime>().is_open()),
                BEAT_SECS,
            )
            .step("craft sandbox: the Craft view is back")
            .until(ui_node_present(CRAFT_JOB_ROW))
            .deadline(BEAT_SECS)
            .add()
            .step("craft sandbox: settle the running job")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: check the first batch")
            .on_enter(assert_the_first_batch)
            .until(frames(1))
            .add()
            .step("craft sandbox: shoot the running job")
            .on_enter(|world: &mut World| shoot(world, RUNNING_SHOT))
            .until(shot_written(RUNNING_SHOT))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step("craft sandbox: undock")
            .on_enter(|world: &mut World| {
                let player = player(world);
                world.trigger(DockingReleaseRequest { entity: player });
            })
            .until(when(|world| {
                world
                    .try_query_filtered::<(), (With<PlayerSpaceshipMarker>, With<DockedShip>)>()
                    .is_some_and(|mut docked| docked.iter(world).next().is_none())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("craft sandbox: settle the undocked Craft view")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: undocked, only Ship recipes show")
            .on_enter(assert_undocked_rows)
            .until(frames(1))
            .add();
        shots(script, "craft-undocked")
    }
}
