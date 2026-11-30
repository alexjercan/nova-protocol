//! crafting_tree: refine ore at a T1 station, assemble parts on the ship,
//! then dock at a T2 station and refit a light hull from the parts.
//!
//! Two stations stand in a void: DEPOT, the shipped waystation design that
//! holds only the research root (T1), and WAYSTATION, the shipped waystation
//! with its authored research (T2). DEPOT IS DISCLOSED FIXTURE STATE: the
//! shipped waystation design with its research cut to the root, so one hull
//! shape serves both tiers. The player's
//! hull is the tender from `shared/docking_pair.rs`, docked at DEPOT. THE
//! HOLD AND THE BALANCE ARE DISCLOSED FIXTURE STATE: 12 iron ore, 4 stone
//! ore, 2 water ice, 4 carbon ore and 400 cr, no refined goods. THE PANES
//! ARE DISCLOSED FIXTURE STATE: the void shows every interface feature, as
//! a generated world does, so the Hull pane offers Refit.
//!
//! What to do:
//!
//! 1. press Tab, open the Inventory tab and click Craft: the head reads
//!    STATION T1; Steel and every T2 or T3 recipe show dim with the tier
//!    chip and Can make `-`, and a pick of one leaves Make disabled;
//! 2. pick Panel and Make: the chain refines the iron plate, the water and
//!    the ceramic at the station first, then assembles the panel; make a
//!    Frame the same way;
//! 3. close Tab: the queue runs only while you fly;
//! 4. press D to undock, then G: the staging berths the tender at
//!    WAYSTATION and docks. There the head reads STATION T2 and Steel is
//!    live;
//! 5. open the Hull tab and add a light hull section at a free socket: it
//!    takes the Frame and the Panel from the hold and 80 cr.
//!
//! ```text
//! nix develop --command cargo run --example crafting_tree --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk checks the staging, opens the Craft view at DEPOT, checks that
//! Steel is dim with Make disabled, makes a Panel and a Frame from ore,
//! closes the interface until the queue is done, undocks, docks at
//! WAYSTATION, checks that Steel is live with Make ready, and adds a light
//! hull section from the crafted parts through the Hull pane's add command.
//! `NOVA_CAPTURE=1` shoots the Craft view with Steel picked at T1 and at T2,
//! each in Phosphor and Hardware.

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

/// DEPOT's park, meters.
const T1_POSITION: Meters3 = Meters3::new(0.0, 0.0, -150.0);
/// WAYSTATION's park, meters: far enough that the two berths stand clear.
const T2_POSITION: Meters3 = Meters3::new(900.0, 0.0, -150.0);
/// The stations' scenario ids and names.
const T1_ID: &str = "depot";
const T1_NAME: &str = "DEPOT";
const T2_ID: &str = "waystation";
const T2_NAME: &str = "WAYSTATION";
/// The player's ship name.
const PLAYER_NAME: &str = "Tender";
/// The fixture hold: ore for a Panel, a Frame and a Steel.
const HOLD: [(&str, u32); 4] = [
    ("IronOre", 12),
    ("StoneOre", 4),
    ("WaterIce", 2),
    ("CarbonOre", 4),
];
/// The fixture balance.
const CREDITS: u32 = 400;

/// The intro line.
const INTRO: &str = "Docked at a T1 station with ore: Tab, Inventory, Craft, make a Panel and a \
                     Frame, close Tab; D undocks, G docks at the T2 station.";

fn main() -> bevy::app::AppExit {
    let mut app = AppBuilder::new().with_game_plugins(tree_plugin).build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(INTRO));
    app.add_systems(
        PostUpdate,
        draw_the_tree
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

fn tree_plugin(app: &mut App) {
    app.init_resource::<Staging>();
    station_void::stand_in_for_the_open_world(app);
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_void);
    app.add_systems(
        Update,
        (ask_for_the_t2_dock, stage_the_dock)
            .chain()
            .run_if(in_state(GameStates::Playing)),
    );
}

/// The shipped waystation design that holds only the research root.
fn depot(stations: &GameStationDesigns, tree: &GameResearchTree) -> StationDesign {
    let mut design = stations
        .get_design(&BLOCK_WAYSTATION_STATION_ID.into())
        .expect("crafting_tree: the base waystation is in the catalog")
        .design
        .clone();
    design.research = vec![tree
        .root()
        .expect("crafting_tree: the merged tree has a root")
        .id
        .clone()];
    design
}

fn load_the_void(
    mut commands: Commands,
    game_assets: Res<GameAssets>,
    stations: Res<GameStationDesigns>,
    tree: Res<GameResearchTree>,
) {
    let player = station_void::player(
        PLAYER_NAME,
        station_void::tender_berth(T1_POSITION),
        SpaceshipConfig {
            controller: SpaceshipController::Player(PlayerControllerConfig::default()),
            design: ShipDesignSource::Inline(docking_pair::tender()),
            inventory: station_void::stock(&HOLD),
            credits: CREDITS,
            ..default()
        },
    );
    commands.trigger(LoadScenario(station_void::void(
        "crafting_tree",
        "Crafting Tree",
        vec![
            station_void::station(
                T1_ID,
                T1_NAME,
                T1_POSITION,
                StationDesignSource::Inline(depot(&stations, &tree)),
            ),
            station_void::waystation(T2_ID, T2_NAME, T2_POSITION),
            player,
        ],
        &[(T1_POSITION, 1.0), (T2_POSITION, 1.0)],
        &game_assets,
    )));
}

/// Which station the staging docks the player at, and whether that dock
/// took. The staging stops once it holds, so the player can undock and fly.
#[derive(Resource, Default)]
struct Staging {
    /// `false` stages DEPOT, `true` WAYSTATION.
    at_t2: bool,
    docked: bool,
}

/// G, undocked: stage the dock at WAYSTATION.
fn ask_for_the_t2_dock(
    keys: Res<ButtonInput<KeyCode>>,
    mut staging: ResMut<Staging>,
    q_docked: Query<(), (With<PlayerSpaceshipMarker>, With<DockedShip>)>,
) {
    if keys.just_pressed(KeyCode::KeyG) && q_docked.is_empty() && !staging.at_t2 {
        staging.at_t2 = true;
        staging.docked = false;
    }
}

/// Put the player on the staged station's berth and ask to dock, each frame
/// until the dock takes.
fn stage_the_dock(world: &mut World) {
    let (at_t2, docked) = {
        let staging = world.resource::<Staging>();
        (staging.at_t2, staging.docked)
    };
    if docked {
        return;
    }
    let (id, name) = if at_t2 {
        (T2_ID, T2_NAME)
    } else {
        (T1_ID, T1_NAME)
    };
    if station_void::berth_and_dock_at(world, id) {
        world.resource_mut::<Staging>().docked = true;
        info!("crafting_tree: docked at {name}; TAB opens the interface");
    }
}

/// The panel: the dock, the hold, the balance and the queue.
fn draw_the_tree(
    mut panel: ResMut<DiagnosticsPanel>,
    items: Res<GameItems>,
    staging: Res<Staging>,
    pause: Option<Res<State<PauseStates>>>,
    q_player: Query<
        (
            &ShipInventory,
            &ShipCredits,
            Option<&ShipCraftQueue>,
            Has<DockedShip>,
        ),
        With<PlayerSpaceshipMarker>,
    >,
) {
    let Ok((hold, credits, queue, docked)) = q_player.single() else {
        return;
    };
    let held: Vec<String> = hold
        .stacks()
        .map(|(item, count)| format!("{count} {}", items.design(item).name))
        .collect();
    panel.line(format!("Hold: {}; {} cr", held.join(", "), credits.0));
    panel.line(format!(
        "Queue: {} steps",
        queue.map_or(0, |queue| queue.steps.len())
    ));
    if station_void::interface_up(pause.as_deref()) {
        panel.hint("Craft", "pick a recipe, Make");
    } else if docked {
        panel.hint("TAB", "Inventory, Craft");
        panel.hint("D", "undock");
    } else if !staging.at_t2 {
        panel.hint("G", "dock at WAYSTATION (T2)");
    }
}

mod smoke {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            craft::prelude::*, hull::SectionAddCommand, inventory::INVENTORY_VIEW_PREFIX,
            pane::InterfacePaneType,
        },
    };
    use nova_ui::{
        prelude::{TableRow, VerbGate},
        theme::{SelectedUiTheme, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    };

    use super::*;

    /// Seconds the walk gives the void to load and the dock to take.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 60.0;
    /// Real seconds the 46 s queue may take under a software renderer.
    const CHAIN_SECS: f32 = 900.0;
    /// Frames the Craft view gets to build its rows and card.
    const SETTLE_FRAMES: u32 = 10;
    /// Frames one add attempt waits for the section before the next socket.
    const ADD_FRAMES: u32 = 20;

    /// T2: dim at DEPOT, live at WAYSTATION.
    const STEEL_RECIPE: &str = "base/steel";
    /// A T1 Station recipe: live at both.
    const IRON_PLATE_RECIPE: &str = "base/iron_plate";
    const PANEL_RECIPE: &str = "base/panel";
    const FRAME_RECIPE: &str = "base/frame";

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
        station_void::player_root(world).expect("crafting_tree: a player")
    }

    fn held(world: &mut World, id: &str) -> u32 {
        let player = player(world);
        world
            .get::<ShipInventory>(player)
            .expect("crafting_tree: the player carries a hold")
            .count(&ItemDesignId::from(id))
    }

    fn credits(world: &mut World) -> u32 {
        let player = player(world);
        world
            .get::<ShipCredits>(player)
            .expect("crafting_tree: the player carries a balance")
            .0
    }

    /// The player's queue steps: recipe, batches, the steps it feeds.
    fn steps(world: &World) -> Vec<(String, u32, Vec<u32>)> {
        world
            .try_query_filtered::<&ShipCraftQueue, With<PlayerSpaceshipMarker>>()
            .and_then(|mut query| query.iter(world).next().cloned())
            .map_or_else(Vec::new, |queue| {
                queue
                    .steps
                    .iter()
                    .map(|step| {
                        let feeds = step.feeds.keys().copied().collect();
                        (step.recipe.to_string(), step.queued, feeds)
                    })
                    .collect()
            })
    }

    fn picked(recipe: &'static str) -> Arc<Predicate> {
        when(move |world| {
            world.resource::<CraftRuntime>().selected() == Some(&RecipeDesignId::from(recipe))
        })
    }

    /// Every text under the UI node named `name`, depth first.
    fn texts_under(world: &mut World, name: &str) -> Vec<String> {
        let root = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
            .unwrap_or_else(|| panic!("crafting_tree: a node named {name}"));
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

    /// Whether the Recipes row of `recipe` is dim.
    fn dim(world: &mut World, recipe: &str) -> bool {
        let name = row(recipe);
        world
            .query::<(&Name, &TableRow)>()
            .iter(world)
            .find(|(each, _)| each.as_str() == name)
            .map(|(_, row)| row.muted)
            .unwrap_or_else(|| panic!("crafting_tree: a row for {recipe}"))
    }

    fn make_gate(world: &mut World) -> Option<VerbGate> {
        world
            .query::<(&Name, &VerbGate)>()
            .iter(world)
            .find(|(name, _)| name.as_str() == CRAFT_BUTTON)
            .map(|(_, gate)| gate.clone())
    }

    /// The staging: docked at DEPOT, whose research opens T1 only, with the
    /// ore aboard.
    fn assert_the_staging(world: &mut World) {
        let depot = station_void::station_root(world, T1_ID).expect("crafting_tree: DEPOT is up");
        assert!(
            station_void::docked_at(world, T1_ID),
            "crafting_tree: the player starts docked at DEPOT"
        );
        let waystation =
            station_void::station_root(world, T2_ID).expect("crafting_tree: WAYSTATION is up");
        let tier = |world: &World, station: Entity| {
            world
                .get::<StationResearch>(station)
                .map(|held| world.resource::<GameResearchTree>().tier(&held.0))
        };
        assert_eq!(
            tier(world, depot),
            Some(CraftTierType::T1),
            "crafting_tree: DEPOT's research opens T1"
        );
        assert_eq!(
            tier(world, waystation),
            Some(CraftTierType::T2),
            "crafting_tree: WAYSTATION's research opens T2"
        );
        for (id, count) in HOLD {
            assert_eq!(held(world, id), count, "crafting_tree: {id} aboard");
        }
        assert_eq!(credits(world), CREDITS);
        assert!(steps(world).is_empty(), "crafting_tree: no queue at start");
        let player = player(world);
        station_void::assert_at_rest(world, player, depot);
        info!("crafting_tree: PASS staged docked at DEPOT (T1) with ore aboard");
    }

    /// At DEPOT the head reads STATION T1, Steel is dim with its T2 chip
    /// and Can make `-`, and a refining recipe is live.
    fn assert_t1_rows(world: &mut World) {
        let chip = texts_under(world, CRAFT_SITE_CHIP);
        assert_eq!(chip, ["STATION T1"], "crafting_tree: the head at DEPOT");
        assert!(dim(world, STEEL_RECIPE), "crafting_tree: Steel dim at T1");
        let steel = texts_under(world, &row(STEEL_RECIPE));
        assert!(
            steel.iter().any(|text| text == "T2") && steel.last().map(String::as_str) == Some("-"),
            "crafting_tree: the dim Steel row carries T2 and Can make -: {steel:?}"
        );
        assert!(
            !dim(world, IRON_PLATE_RECIPE),
            "crafting_tree: Iron plate live at T1"
        );
        info!("crafting_tree: PASS at T1 the head reads {chip:?} and Steel is dim: {steel:?}");
    }

    /// A pick of the dim Steel keeps Make disabled.
    fn assert_t1_steel_make(world: &mut World) {
        assert_eq!(
            make_gate(world),
            Some(VerbGate::Disabled),
            "crafting_tree: Make on the dim Steel"
        );
        info!("crafting_tree: PASS at T1 the picked Steel leaves Make disabled");
    }

    /// One Panel from ore queues one step per recipe, the refining first.
    fn assert_the_panel_chain(world: &mut World) {
        let card = texts_under(world, "CraftCardPanel");
        info!("crafting_tree: the panel card read {card:?}");
        assert_eq!(
            steps(world),
            [
                ("base/iron_plate".to_string(), 1, vec![3]),
                ("base/water".to_string(), 1, vec![2]),
                ("base/ceramic".to_string(), 1, vec![3]),
                (PANEL_RECIPE.to_string(), 1, vec![]),
            ],
            "crafting_tree: a Panel from ore refines its inputs first"
        );
        assert_eq!(
            (
                held(world, "IronOre"),
                held(world, "StoneOre"),
                held(world, "WaterIce")
            ),
            (10, 2, 1),
            "crafting_tree: the ore leaves at Make"
        );
        info!("crafting_tree: PASS one Make queued the Panel chain from ore");
    }

    /// The Frame joins behind the Panel chain: its plates, then the frame.
    fn assert_the_frame_chain(world: &mut World) {
        let queue = steps(world);
        assert_eq!(
            queue[4..],
            [
                ("base/iron_plate".to_string(), 2, vec![5]),
                (FRAME_RECIPE.to_string(), 1, vec![]),
            ],
            "crafting_tree: a Frame from ore refines its plates first: {queue:?}"
        );
        info!("crafting_tree: PASS one Make queued the Frame chain behind the Panel");
    }

    /// The queue ran on the flight clock: a Panel and a Frame are aboard and
    /// no refined good is left over.
    fn assert_the_parts(world: &mut World) {
        assert_eq!(
            (held(world, "Panel"), held(world, "Frame")),
            (1, 1),
            "crafting_tree: the queue made a Panel and a Frame"
        );
        for id in ["IronPlate", "Water", "Ceramic"] {
            assert_eq!(held(world, id), 0, "crafting_tree: no {id} left over");
        }
        assert_eq!(held(world, "IronOre"), 6, "crafting_tree: 6 iron ore left");
        info!(
            "crafting_tree: PASS the queue made a Panel and a Frame, {} cr left",
            credits(world)
        );
    }

    /// At WAYSTATION the head reads STATION T2, Steel is live with a count,
    /// and a pick of it leaves Make ready.
    fn assert_t2_rows(world: &mut World) {
        let chip = texts_under(world, CRAFT_SITE_CHIP);
        assert_eq!(
            chip,
            ["STATION T2"],
            "crafting_tree: the head at WAYSTATION"
        );
        assert!(!dim(world, STEEL_RECIPE), "crafting_tree: Steel live at T2");
        let steel = texts_under(world, &row(STEEL_RECIPE));
        assert!(
            steel
                .last()
                .is_some_and(|count| count.parse::<u32>().is_ok_and(|count| count > 0)),
            "crafting_tree: the live Steel row counts what the hold covers: {steel:?}"
        );
        info!("crafting_tree: PASS at T2 the head reads {chip:?} and Steel is live: {steel:?}");
    }

    fn assert_t2_steel_make(world: &mut World) {
        assert_eq!(
            make_gate(world),
            Some(VerbGate::Ready),
            "crafting_tree: Make on the live Steel"
        );
        info!("crafting_tree: PASS at T2 the picked Steel leaves Make ready");
    }

    /// The sockets a light hull section fits at, by the pane's rule, and the
    /// add's watch: the design length and the balance before it.
    #[derive(Resource, Default)]
    struct RefitTry {
        candidates: Vec<(String, String)>,
        at: usize,
        frames: u32,
        before: Option<(usize, u32)>,
    }

    /// List every free socket of a live section that a light hull fits at,
    /// in design order, and record the design length and the balance.
    fn list_the_sockets(world: &mut World) {
        let player = player(world);
        let live: Vec<String> = world
            .get::<Children>(player)
            .into_iter()
            .flatten()
            .filter(|child| world.get::<SectionMarker>(**child).is_some())
            .filter_map(|child| world.get::<EntityId>(*child).map(|id| id.0.clone()))
            .collect();
        let design = world
            .get::<ShipDesignSections>(player)
            .expect("crafting_tree: the player carries its design");
        let offered = world
            .resource::<GameSections>()
            .get_section(LIGHT_HULL_SECTION_ID)
            .expect("crafting_tree: the catalogue has the light hull");
        let placed: Vec<RefitPlacedSection<'_>> = design
            .0
            .iter()
            .map(|section| RefitPlacedSection {
                position: section.position,
                rotation: section.rotation,
                config: &section.config,
                working: true,
            })
            .collect();
        let live_indices: Vec<usize> = design
            .0
            .iter()
            .enumerate()
            .filter(|(_, section)| live.contains(&section.id))
            .map(|(index, _)| index)
            .collect();
        let mut candidates = Vec::new();
        for &index in &live_indices {
            let section = &design.0[index];
            for point in free_link_points(&placed, index) {
                if section_add_fit(
                    &placed,
                    &live_indices,
                    index,
                    point,
                    offered,
                    MountPose::default(),
                    &[],
                )
                .is_ok()
                {
                    candidates.push((
                        section.id.clone(),
                        section.config.base.link_points[point].id.clone(),
                    ));
                }
            }
        }
        assert!(
            !candidates.is_empty(),
            "crafting_tree: a light hull fits at a free socket of the tender"
        );
        let before = (design.0.len(), credits(world));
        info!(
            "crafting_tree: {} free sockets fit a light hull, first {:?}",
            candidates.len(),
            candidates[0]
        );
        world.insert_resource(RefitTry {
            candidates,
            at: 0,
            frames: 0,
            before: Some(before),
        });
    }

    fn design_len(world: &World) -> usize {
        world
            .try_query_filtered::<&ShipDesignSections, With<PlayerSpaceshipMarker>>()
            .and_then(|mut query| query.iter(world).next().map(|design| design.0.len()))
            .unwrap_or(0)
    }

    fn added(world: &World) -> bool {
        world
            .get_resource::<RefitTry>()
            .and_then(|watch| watch.before)
            .is_some_and(|(before, _)| design_len(world) > before)
    }

    /// Ask the pane to add the light hull at the next socket every
    /// [`ADD_FRAMES`] frames until one takes: the pane also refuses a part
    /// that meets the docked station, which the listing cannot see.
    fn ask_for_the_add(world: &mut World) {
        if added(world) {
            return;
        }
        let Some(mut watch) = world.get_resource_mut::<RefitTry>() else {
            return;
        };
        if watch.frames > 0 {
            watch.frames -= 1;
            return;
        }
        let Some((section, point)) = watch.candidates.get(watch.at).cloned() else {
            panic!("crafting_tree: no free socket took the light hull");
        };
        watch.at += 1;
        watch.frames = ADD_FRAMES;
        info!("crafting_tree: add the light hull at {section}/{point}");
        world.write_message(SectionAddCommand {
            section,
            point,
            prototype: LIGHT_HULL_SECTION_ID.to_string(),
            mount: MountPose::default(),
        });
    }

    /// The light hull took the crafted Frame and Panel and the price.
    fn assert_the_refit(world: &mut World) {
        let (len, before_cr) = world
            .resource::<RefitTry>()
            .before
            .expect("crafting_tree: the add recorded its watch");
        assert_eq!(
            design_len(world),
            len + 1,
            "crafting_tree: one section added"
        );
        assert_eq!(
            (held(world, "Frame"), held(world, "Panel")),
            (0, 0),
            "crafting_tree: the add took the crafted parts from the hold"
        );
        let paid = before_cr - credits(world);
        assert!(paid > 0, "crafting_tree: the add was paid for");
        info!("crafting_tree: PASS a light hull refit took the Frame, the Panel and {paid} cr");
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
            .step(format!("crafting tree: settle {stem}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("crafting tree: shoot {stem}"))
            .on_enter(move |world: &mut World| shoot(world, phosphor))
            .until(shot_written(phosphor))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step(format!("crafting tree: {stem} in Hardware"))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = HARDWARE_THEME_ID.to_string();
            })
            .until(frames(30))
            .add()
            .step(format!("crafting tree: shoot {stem} in Hardware"))
            .on_enter(move |world: &mut World| shoot(world, hardware))
            .until(shot_written(hardware))
            .deadline(SHOT_DEADLINE_SECS)
            .add()
            .step(format!("crafting tree: {stem} back in Phosphor"))
            .on_enter(|world: &mut World| {
                world.resource_mut::<SelectedUiTheme>().0 = PHOSPHOR_THEME_ID.to_string();
            })
            .until(frames(30))
            .add()
    }

    /// Open the Inventory pane and its Craft view, and wait for the rows.
    fn open_craft(script: AutopilotPlugin<GameStates>, at: &str) -> AutopilotPlugin<GameStates> {
        script
            .step(format!("crafting tree: open the Inventory pane at {at}"))
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Inventory);
            })
            .until(ui_node_present(switch("Craft")))
            .deadline(BEAT_SECS)
            .add()
            .click_named(
                &format!("crafting tree: open the Craft view at {at}"),
                &switch("Craft"),
                when(|world| world.resource::<CraftRuntime>().is_open()),
                BEAT_SECS,
            )
            .step(format!("crafting tree: the Craft view shows at {at}"))
            .until(ui_node_present(row(STEEL_RECIPE)))
            .deadline(BEAT_SECS)
            .add()
            .step(format!("crafting tree: settle the Craft view at {at}"))
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// Pick `recipe`'s row and let its card settle.
    fn pick(
        script: AutopilotPlugin<GameStates>,
        recipe: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        script
            .click_named(
                &format!("crafting tree: pick {recipe}"),
                &row(recipe),
                picked(recipe),
                BEAT_SECS,
            )
            .step(format!("crafting tree: settle the {recipe} card"))
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    fn docked_at(id: &'static str) -> Arc<Predicate> {
        when(move |world| {
            world
                .get_resource::<Staging>()
                .is_some_and(|staging| staging.docked && staging.at_t2 == (id == T2_ID))
        })
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let script = AutopilotPlugin::<GameStates>::new()
            .step("crafting tree: load the void and dock at DEPOT")
            .enter(GameStates::Loading)
            .until(docked_at(T1_ID))
            .deadline(LOAD_SECS)
            .add()
            .step("crafting tree: check the staging")
            .on_enter(assert_the_staging)
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = open_craft(script, T1_NAME)
            .step("crafting tree: check the T1 rows")
            .on_enter(assert_t1_rows)
            .until(frames(1))
            .add();
        let script = pick(script, STEEL_RECIPE)
            .step("crafting tree: the dim Steel leaves Make disabled")
            .on_enter(assert_t1_steel_make)
            .until(frames(1))
            .add();
        let script = shots(script, "crafting-tree-t1");
        let script = pick(script, PANEL_RECIPE)
            .click_named(
                "crafting tree: make the Panel",
                CRAFT_BUTTON,
                when(|world| steps(world).len() == 4),
                BEAT_SECS,
            )
            .step("crafting tree: check the Panel chain")
            .on_enter(assert_the_panel_chain)
            .until(frames(1))
            .add();
        let script = pick(script, FRAME_RECIPE)
            .click_named(
                "crafting tree: make the Frame",
                CRAFT_BUTTON,
                when(|world| steps(world).len() == 6),
                BEAT_SECS,
            )
            .step("crafting tree: check the Frame chain")
            .on_enter(assert_the_frame_chain)
            .until(frames(1))
            .add()
            .step("crafting tree: close the interface until the queue is done")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
            })
            .until(when(|world| steps(world).is_empty()))
            .deadline(CHAIN_SECS)
            .add()
            .step("crafting tree: check the parts")
            .on_enter(assert_the_parts)
            .until(frames(1))
            .add()
            .step("crafting tree: undock from DEPOT")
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
            .step("crafting tree: dock at WAYSTATION")
            .on_enter(|world: &mut World| {
                let mut staging = world.resource_mut::<Staging>();
                staging.at_t2 = true;
                staging.docked = false;
            })
            .until(docked_at(T2_ID))
            .deadline(BEAT_SECS)
            .add()
            .step("crafting tree: settle the T2 dock")
            .until(frames(SETTLE_FRAMES))
            .add();
        let script = open_craft(script, T2_NAME)
            .step("crafting tree: check the T2 rows")
            .on_enter(assert_t2_rows)
            .until(frames(1))
            .add();
        let script = pick(script, STEEL_RECIPE)
            .step("crafting tree: the live Steel leaves Make ready")
            .on_enter(assert_t2_steel_make)
            .until(frames(1))
            .add();
        shots(script, "crafting-tree-t2")
            .step("crafting tree: open the Hull pane")
            .on_enter(|world: &mut World| {
                station_void::open_pane(world, InterfacePaneType::Hull);
            })
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("crafting tree: list the sockets a light hull fits")
            .on_enter(list_the_sockets)
            .until(frames(1))
            .add()
            .step("crafting tree: add a light hull from the crafted parts")
            .each(|world, _, _| ask_for_the_add(world))
            .until(when(added))
            .deadline(BEAT_SECS)
            .add()
            .step("crafting tree: check the refit")
            .on_enter(assert_the_refit)
            .until(frames(1))
            .add()
    }
}
