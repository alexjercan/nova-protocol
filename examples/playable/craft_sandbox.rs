//! craft_sandbox: start docked at a station that offers Craft, with
//! materials and credits aboard, and run recipes from the Craft view of the Inventory tab.
//!
//! The shipped waystation (`block_waystation`) stands in a void; Craft is
//! one of its services, so the Station recipes its research opens (T1 core
//! and T2 metallurgy) run here as well as the Ship recipes; rail slugs (T3,
//! the railgun node it lacks) are not listed. The player's hull is the
//! tender from `shared/docking_pair.rs`.
//! THE HOLD, THE BALANCE AND THE RESEARCH ARE DISCLOSED FIXTURE STATE: 8
//! iron plate, 4 graphite, 2 ceramic and 300 cr, and no silicon, so the
//! circuit card reads `0 / 0`; the player holds Point Defence, Structural
//! parts and Hull Repair, so PDC rounds, panels, hull plates and repair kits
//! craft on board for no fee.
//!
//! What to do:
//!
//! 1. press Tab, open the Inventory tab and click Craft in the Items / Craft
//!    switch at the left of its head;
//! 2. click a recipe row: the Craft panel shows the time, the cost, the
//!    step chain, first step on top, and the Raw table: where each input
//!    comes from in craft order, then the item asked for, last;
//! 3. set the batches under the card, or Max for every batch the stocks and
//!    the balance cover; click Craft: the inputs leave the hold and the chain
//!    joins In progress, the crafts it needs first above it;
//! 4. Esc or Items returns to the Items view;
//! 5. close Tab: the queue runs only while you fly, front step first, and
//!    the speed chip shows the front step as a diamond in a ring.
//!
//! A recipe the stocks cannot cover, the circuit here, reads `0 / 0` with
//! an empty meter, and Max and Craft are disabled; its chain and Raw table
//! show what one craft takes, the stone ore it lacks in the danger tone. A repair kit with only
//! materials aboard queues its hull plates and panel first. Press D to
//! undock: the head's chip reads SHIP, every recipe the player's research
//! does not run on board leaves the list, and a queued Station step waits
//! and shows Dock. Cancel on a step the player asked for refunds what
//! its chain holds, not the fee. The diagnostics layer (F3) is on at start:
//! a panel line with the hold and the balance, and the queue.
//!
//! ```text
//! nix develop --command cargo run --example craft_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk checks the staging, opens the Inventory tab, clicks Craft, checks
//! the recipe rows, sets two batches of PDC rounds on the slider and makes
//! them, checks the hull plate's Raw order, picks the repair kit and makes
//! it, presses Esc back to the Items
//! view, closes the interface until the whole chain is done, reopens the
//! Craft view, double-clicks the circuit at `0 / 0` and checks that it only
//! picks it, forces Craft's gate Ready on the circuit and checks that a
//! press and a double click in that frame start nothing, double-clicks the
//! steel and checks one steel queued, undocks, checks that only the Ship
//! recipes are listed and the steel step shows Dock, and cancels it. `NOVA_CAPTURE=1`
//! shoots the Items view, then in Phosphor and Hardware the circuit at
//! `0 / 0`, the hull plate card, the repair kit card with its Raw table, the
//! queued chain and the undocked view.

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
const HOLD: [(&str, u32); 3] = [("IronPlate", 8), ("Graphite", 4), ("Ceramic", 2)];
/// The fixture balance.
const CREDITS: u32 = 300;
/// The fixture research: the nodes that open the PDC round and repair kit
/// chain on board.
const RESEARCH: [&str; 3] = ["base/pdc_ammo", "base/structural_parts", "base/hull_repair"];

/// The intro line.
const INTRO: &str =
    "Docked with materials: Tab, Inventory, Craft, click a recipe, set the batches, Craft, close Tab.";
// The fixture covers a repair kit from materials: 2 iron plate make 2 hull
// plates and an iron plate and a ceramic a panel.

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
/// until the dock takes; then give the player the fixture research.
fn stage_the_dock(world: &mut World) {
    if world.resource::<Staging>().docked {
        return;
    }
    if station_void::berth_and_dock_at(world, STATION_ID) {
        world.resource_mut::<Staging>().docked = true;
        let tree = world.resource::<GameResearchTree>().clone();
        let mut research = PlayerResearch::new(&tree, &[]);
        research
            .done
            .extend(RESEARCH.map(ResearchNodeDesignId::from));
        world.insert_resource(research);
        info!("craft_sandbox: docked at {STATION_NAME}; TAB opens the interface");
    }
}

/// The panel: the hold, the balance and the queue.
fn draw_the_craft(
    mut panel: ResMut<DiagnosticsPanel>,
    items: Res<GameItems>,
    recipes: Res<GameRecipes>,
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
    match queue.and_then(|queue| queue.steps.first().map(|front| (queue, front))) {
        Some((queue, front)) => {
            let recipe = recipes.design(&front.recipe);
            panel.line(format!(
                "Queue: {} steps; {} batch {}/{}, {:.0}%; {:.1} s left",
                queue.steps.len(),
                front.recipe,
                front.done + 1,
                front.queued,
                front.progress(recipe) * 100.0,
                queue.remaining_secs(&recipes)
            ));
        }
        None => panel.line("Queue: none".to_string()),
    }
    panel.detail(format!(
        "Hold load: {} / {}",
        kg_text(u64::from(hold.used_g(&items))),
        kg_text(u64::from(hold.capacity_g()))
    ));
    if station_void::interface_up(pause.as_deref()) {
        panel.hint("Craft", "click a recipe, set the batches, Craft");
    } else if docked {
        panel.hint("TAB", "Inventory, Craft");
        panel.hint("D", "undock");
    } else {
        panel.hint("TAB", "Inventory, Craft: undocked, Ship recipes only");
    }
}

mod smoke {
    use std::sync::Arc;

    use bevy::{
        ui_widgets::{Activate, SliderRange},
        window::PrimaryWindow,
    };
    use nova_protocol::{
        nova_debug::harness::{AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            craft::prelude::*, inventory::INVENTORY_VIEW_PREFIX, pane::InterfacePaneType,
        },
    };
    use nova_ui::{
        prelude::{Amount, TableRow, ThemedText, TooltipPanel, VerbGate},
        theme::{SelectedUiTheme, UiColorType, HARDWARE_THEME_ID, PHOSPHOR_THEME_ID},
    };

    use super::*;

    /// The Craft view's mount of the craft queue.
    const CRAFT_PROGRESS: &str = "CraftProgressPanel";

    /// Seconds the walk gives the void to load and the dock to take.
    const LOAD_SECS: f32 = 120.0;
    /// Seconds any later beat may stall before the walk fails it.
    const BEAT_SECS: f32 = 60.0;
    /// Real seconds the 44 s chain may take under a software renderer.
    const CHAIN_SECS: f32 = 900.0;
    /// Frames the Craft view gets to build its rows and card.
    const SETTLE_FRAMES: u32 = 10;

    const PDC_RECIPE: &str = "base/pdc_round";
    /// The batches the walk sets on the slider and starts.
    const BATCHES: u32 = 2;
    /// Takes a silicon, which no stock holds.
    const CIRCUIT_RECIPE: &str = "base/circuit";
    /// Takes 2 hull plates and a panel, which the walk has none of.
    const REPAIR_KIT_RECIPE: &str = "base/repair_kit";
    /// Takes an iron plate, which the hold holds.
    const HULL_PLATE_RECIPE: &str = "base/hull_plate";
    /// A T2 Station recipe the waystation runs, for a fee of 8 cr.
    const STEEL_RECIPE: &str = "base/steel";
    /// The id the steel step takes: the done chain left no queue, so the
    /// next Craft starts a new one at 0.
    const STEEL_STEP: u32 = 0;
    /// T3: the railgun node opens it, which the waystation's research lacks.
    const RAIL_SLUG_RECIPE: &str = "base/rail_slug";

    /// The frames the capture path writes.
    const INVENTORY_SHOT: &str = "craft-sandbox-inventory.png";
    const IDLE_SHOT: &str = "craft-sandbox-idle.png";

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

    /// The player's queue steps: recipe, queued, done, the steps it feeds.
    fn steps(world: &World) -> Vec<(RecipeDesignId, u32, u32, Vec<u32>)> {
        world
            .try_query_filtered::<&ShipCraftQueue, With<PlayerSpaceshipMarker>>()
            .and_then(|mut query| query.iter(world).next().cloned())
            .map_or_else(Vec::new, |queue| {
                queue
                    .steps
                    .iter()
                    .map(|step| {
                        let feeds = step.feeds.keys().copied().collect();
                        (step.recipe.clone(), step.queued, step.done, feeds)
                    })
                    .collect()
            })
    }

    fn credits(world: &mut World) -> u32 {
        let player = player(world);
        world
            .get::<ShipCredits>(player)
            .expect("craft_sandbox: the player carries a balance")
            .0
    }

    fn picked(recipe: &'static str) -> Arc<Predicate> {
        when(move |world| {
            world.resource::<CraftRuntime>().selected() == Some(&RecipeDesignId::from(recipe))
        })
    }

    /// The content box of `entity` in window logical pixels, where the
    /// pointer lives.
    fn content_rect(world: &World, entity: Entity) -> Option<Rect> {
        let ui_scale = world.get_resource::<UiScale>().map_or(1.0, |scale| scale.0);
        let node = world.get::<ComputedNode>(entity)?;
        let centre = world.get::<UiGlobalTransform>(entity)?.translation;
        let scale = node.inverse_scale_factor() * ui_scale;
        let local = node.content_box();
        Some(Rect::from_corners(
            (centre + local.min) * scale,
            (centre + local.max) * scale,
        ))
    }

    /// Where the node called `name` can be seen and scrolled from.
    struct Reach {
        /// The node's own box.
        target: Rect,
        /// The window part every clipping ancestor leaves it.
        shown: Rect,
        /// The nearest ancestor that scrolls it on the wheel.
        viewport: Option<Entity>,
    }

    impl Reach {
        /// The whole node is on screen, so a click lands on it.
        fn whole(&self) -> bool {
            self.target.min.y >= self.shown.min.y - 0.5
                && self.target.max.y <= self.shown.max.y + 0.5
                && self.target.min.x >= self.shown.min.x - 0.5
                && self.target.max.x <= self.shown.max.x + 0.5
        }
    }

    /// The ancestors of `entity`, nearest first.
    fn ancestors(world: &World, entity: Entity) -> impl Iterator<Item = Entity> + '_ {
        std::iter::successors(world.get::<ChildOf>(entity).map(ChildOf::parent), |at| {
            world.get::<ChildOf>(*at).map(ChildOf::parent)
        })
    }

    /// The window part that every clipping ancestor of `entity` leaves.
    fn clip_of(world: &World, entity: Entity) -> Option<Rect> {
        let window = world
            .try_query_filtered::<&Window, With<PrimaryWindow>>()?
            .iter(world)
            .next()?;
        let screen = Rect::new(0.0, 0.0, window.width(), window.height());
        Some(
            ancestors(world, entity)
                .filter(|at| {
                    world
                        .get::<Node>(*at)
                        .is_some_and(|node| node.overflow.y != OverflowAxis::Visible)
                })
                .filter_map(|at| content_rect(world, at))
                .fold(screen, |shown, clip| shown.intersect(clip)),
        )
    }

    /// The entity named `name` under the node named `panel`. The Craft view
    /// and the Items view mount the craft queue under the same names, so a
    /// queue node is looked up in the panel on screen.
    fn node_in(world: &World, panel: &str, name: &str) -> Option<Entity> {
        let root = world
            .try_query::<(Entity, &Name)>()?
            .iter(world)
            .find(|(_, each)| each.as_str() == panel)
            .map(|(entity, _)| entity)?;
        let mut stack = vec![root];
        while let Some(entity) = stack.pop() {
            if world
                .get::<Name>(entity)
                .is_some_and(|each| each.as_str() == name)
            {
                return Some(entity);
            }
            if let Some(children) = world.get::<Children>(entity) {
                stack.extend(children.iter());
            }
        }
        None
    }

    /// The visible node called `name`, under the node named `panel` if one
    /// is given.
    fn reach(world: &World, panel: Option<&str>, name: &str) -> Option<Reach> {
        let target = match panel {
            Some(panel) => node_in(world, panel, name).filter(|entity| {
                world
                    .get::<InheritedVisibility>(*entity)
                    .is_some_and(|shown| shown.get())
            })?,
            None => world
                .try_query::<(Entity, &Name, &InheritedVisibility)>()?
                .iter(world)
                .find(|(_, each, shown)| each.as_str() == name && shown.get())
                .map(|(entity, ..)| entity)?,
        };
        let viewport = ancestors(world, target).find(|at| {
            world
                .get::<Node>(*at)
                .is_some_and(|node| node.overflow.y == OverflowAxis::Scroll)
        });
        Some(Reach {
            target: content_rect(world, target)?,
            shown: clip_of(world, target)?,
            viewport,
        })
    }

    /// Why the node called `name` is not wholly on screen: nothing visible
    /// carries the name, no wheel viewport holds it, or its viewport is at
    /// the end it must travel to.
    fn reach_diagnosis(world: &World, panel: Option<&str>, name: &str) -> String {
        let Some(reach) = reach(world, panel, name) else {
            return format!("nothing visible is named `{name}`");
        };
        let Some(viewport) = reach.viewport else {
            return format!(
                "no wheel viewport holds `{name}` {:?}; its ancestors show only {:?}",
                reach.target, reach.shown
            );
        };
        if reach_of(world, viewport).is_none() {
            return format!(
                "`{name}` {:?} sits in a viewport {:?} that its ancestors clip away entirely \
                 ({:?} shows): no wheel reaches it",
                reach.target,
                content_rect(world, viewport),
                clip_of(world, viewport)
            );
        }
        let offset = world
            .get::<ScrollPosition>(viewport)
            .map(|scroll| scroll.0.y);
        format!(
            "`{name}` {:?} outside {:?}; its viewport {:?} sits at offset {offset:?}",
            reach.target,
            reach.shown,
            content_rect(world, viewport)
        )
    }

    /// The beats that bring a node into view before a click.
    trait IntoView {
        /// Wheel the viewport that holds the node called `name` until the
        /// whole node is on screen, the pointer over the viewport's shown
        /// part as a player's is. A node already on screen passes at once.
        fn into_view(self, label: &str, name: String) -> Self;

        /// [`IntoView::into_view`] for the node called `name` under the node
        /// named `panel`.
        fn into_view_in(self, label: &str, panel: &'static str, name: String) -> Self;
    }

    impl IntoView for AutopilotPlugin<GameStates> {
        fn into_view(self, label: &str, name: String) -> Self {
            wheel_into_view(self, label, None, name)
        }

        fn into_view_in(self, label: &str, panel: &'static str, name: String) -> Self {
            wheel_into_view(self, label, Some(panel), name)
        }
    }

    fn wheel_into_view(
        script: AutopilotPlugin<GameStates>,
        label: &str,
        panel: Option<&'static str>,
        name: String,
    ) -> AutopilotPlugin<GameStates> {
        let (wheel, done, diagnose) = (name.clone(), name.clone(), name);
        script
            .step(format!("{label}: wheel it into view"))
            .each(move |world, _, frame| {
                let Some(reach) = reach(world, panel, &wheel) else {
                    return;
                };
                let Some(viewport) = reach.viewport.filter(|_| !reach.whole()) else {
                    return;
                };
                let Some(over) = reach_of(world, viewport) else {
                    return;
                };
                move_cursor(over.center())(world);
                // A notch every other frame lands on the hover the
                // previous frame registered.
                if frame % 2 == 1 {
                    let lines = if reach.target.max.y > reach.shown.max.y {
                        -1.0
                    } else {
                        1.0
                    };
                    scroll_lines(lines)(world);
                }
            })
            .until(when(move |world| {
                reach(world, panel, &done).is_some_and(|reach| reach.whole())
            }))
            .diagnose(move |world| reach_diagnosis(world, panel, &diagnose))
            .deadline(BEAT_SECS)
            .add()
    }

    /// The shown part of a viewport, where the pointer must be for the wheel
    /// to move it.
    fn reach_of(world: &World, viewport: Entity) -> Option<Rect> {
        let shown = content_rect(world, viewport)?.intersect(clip_of(world, viewport)?);
        (!shown.is_empty()).then_some(shown)
    }

    /// Every text under the UI node named `name`, depth first.
    fn texts_under(world: &mut World, name: &str) -> Vec<String> {
        let root = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
            .unwrap_or_else(|| panic!("craft_sandbox: a node named {name}"));
        texts_of(world, root)
    }

    /// Every text under `root`, depth first.
    fn texts_of(world: &World, root: Entity) -> Vec<String> {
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

    /// The drawn texts under the node named `name`, depth first: a tile's
    /// hidden tooltip panel repeats its name, so the walk skips each
    /// [`TooltipPanel`].
    fn drawn_texts_under(world: &mut World, name: &str) -> Vec<String> {
        let root = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
            .unwrap_or_else(|| panic!("craft_sandbox: a node named {name}"));
        let mut texts = Vec::new();
        let mut stack = vec![root];
        while let Some(entity) = stack.pop() {
            if world.get::<TooltipPanel>(entity).is_some() {
                continue;
            }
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

    /// The Raw table's rows as drawn: the item's name, and whether a count
    /// takes the danger tone.
    fn raw_rows(world: &mut World) -> Vec<(String, bool)> {
        let raw = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, name)| name.as_str() == CRAFT_RAW)
            .map(|(entity, _)| entity)
            .expect("craft_sandbox: the Raw table is drawn");
        let rows: Vec<Entity> = world
            .get::<Children>(raw)
            .map(|children| children.to_vec())
            .unwrap_or_default()
            .into_iter()
            .filter(|row| world.get::<TableRow>(*row).is_some())
            .collect();
        rows.into_iter()
            .map(|row| {
                let (mut name, mut danger) = (None, false);
                let mut stack = vec![row];
                while let Some(entity) = stack.pop() {
                    if let Some(text) = world.get::<Text>(entity) {
                        name.get_or_insert_with(|| text.0.clone());
                    }
                    danger |= world
                        .get::<ThemedText>(entity)
                        .is_some_and(|themed| themed.color == UiColorType::Danger);
                    if let Some(children) = world.get::<Children>(entity) {
                        stack.extend(children.iter().rev());
                    }
                }
                (name.unwrap_or_default(), danger)
            })
            .collect()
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
        assert!(
            steps(world).is_empty(),
            "craft_sandbox: no queue at the start"
        );
        station_void::assert_at_rest(world, player, station);
        info!("craft_sandbox: PASS staged docked with the fixture hold");
    }

    /// The Recipes rows' recipe ids, sorted.
    fn listed_rows(world: &mut World) -> Vec<RecipeDesignId> {
        let mut listed: Vec<RecipeDesignId> = world
            .query::<&Name>()
            .iter(world)
            .filter_map(|name| {
                let id = name.as_str().strip_prefix("CraftRow-")?;
                Some(RecipeDesignId::from(id))
            })
            .collect();
        listed.sort();
        listed
    }

    /// The recipe rows: exactly the base recipes the docked station's
    /// research opens and every Ship recipe, the circuit among them though
    /// no silicon is aboard; the waystation lacks the railgun node, so the
    /// T3 rail slug is not listed.
    fn assert_the_rows(world: &mut World) {
        let (research, advancement) = world
            .query_filtered::<(&StationResearch, &StationAdvancement), With<StationMarker>>()
            .single(world)
            .map(|(research, advancement)| (research.clone(), *advancement))
            .expect("craft_sandbox: one station");
        let station = CraftStationAt::new(
            world.resource::<GameResearchTree>(),
            &research,
            advancement,
            None,
        );
        let recipes = world.resource::<GameRecipes>().clone();
        let shown = listed_rows(world);
        let mut want: Vec<RecipeDesignId> = recipes
            .0
            .values()
            .filter(|recipe| recipe.runs_at(&station))
            .map(|recipe| recipe.id.clone())
            .collect();
        want.sort();
        assert_eq!(
            shown, want,
            "craft_sandbox: the rows are the recipes the station can run"
        );
        for (recipe, listed) in [
            (PDC_RECIPE, true),
            (CIRCUIT_RECIPE, true),
            (RAIL_SLUG_RECIPE, false),
        ] {
            assert_eq!(
                shown.contains(&RecipeDesignId::from(recipe)),
                listed,
                "craft_sandbox: {recipe} listed"
            );
        }
        let chip = texts_under(world, CRAFT_SITE_CHIP);
        assert_eq!(chip, ["STATION T2"], "craft_sandbox: the head's site chip");
        let page = texts_under(world, CRAFT_PAGE);
        let head = page
            .iter()
            .position(|text| text == "RECIPES")
            .expect("craft_sandbox: the Recipes head");
        assert!(
            page.get(head + 1)
                .is_none_or(|next| next.trim().parse::<u32>().is_err()),
            "craft_sandbox: the Recipes head carries no count: {:?}",
            &page[head..(head + 2).min(page.len())]
        );
        info!(
            "craft_sandbox: PASS the rows: {} recipes the station runs, {chip:?}, head RECIPES",
            shown.len()
        );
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

    /// The circuit, short of silicon, reads `0 / 0`: a short amount row,
    /// and Craft disabled.
    fn assert_the_zero_state(world: &mut World) {
        let amount = batch_amount(world);
        assert_eq!(
            amount,
            Amount {
                value: 0,
                min: 1,
                max: 0
            },
            "craft_sandbox: no silicon reads 0 / 0"
        );
        let make = world
            .query::<(&Name, &VerbGate)>()
            .iter(world)
            .find(|(name, _)| name.as_str() == CRAFT_BUTTON)
            .map(|(_, gate)| gate.clone());
        assert_eq!(
            make,
            Some(VerbGate::Disabled),
            "craft_sandbox: Craft is disabled at 0"
        );
        info!("craft_sandbox: PASS the circuit reads 0 / 0 with Craft disabled");
        let rows = raw_rows(world);
        assert_eq!(
            rows,
            [
                ("Stone ore".to_string(), true),
                ("Graphite".to_string(), false),
                ("Iron plate".to_string(), false),
                ("Silicon".to_string(), false),
                ("Circuit".to_string(), false),
            ],
            "craft_sandbox: at 0 / 0 Raw shows one circuit in craft order, the stone ore short"
        );
        info!("craft_sandbox: PASS at 0 / 0 Raw shows one circuit, the stone ore short: {rows:?}");
    }

    /// Undocked, the head's chip reads SHIP and only the Ship recipes the
    /// player's research runs on board are listed.
    fn assert_undocked_rows(world: &mut World) {
        let recipes = world.resource::<GameRecipes>().clone();
        let held = world.resource::<PlayerResearch>().held();
        let ship: Vec<RecipeDesignId> =
            ship_recipes(&recipes, world.resource::<GameResearchTree>(), &held)
                .into_iter()
                .collect();
        let shown = listed_rows(world);
        assert_eq!(
            shown, ship,
            "craft_sandbox: undocked, the rows are the Ship recipes run on board"
        );
        let chip = texts_under(world, CRAFT_SITE_CHIP);
        assert_eq!(chip, ["SHIP"], "craft_sandbox: the undocked head's chip");
        info!(
            "craft_sandbox: PASS undocked, {} Ship recipes listed and the head reads SHIP",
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
    /// [`BATCHES`], from the slider's laid-out box and its range: 8 iron
    /// plate and 4 graphite cover 4 batches of PDC rounds.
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
            SliderRange::new(1.0, 4.0),
            "craft_sandbox: the hold covers 4 batches of PDC rounds"
        );
        let x = rect.min.x + rect.width() * range.thumb_position(BATCHES as f32);
        move_cursor(Vec2::new(x, rect.center().y))(world);
    }

    /// The card at [`BATCHES`]: the batch field and the total time follow
    /// the slider, and Craft is ready.
    fn assert_the_card(world: &mut World) {
        let field = batch_amount(world);
        assert_eq!(
            (field.value, field.max),
            (BATCHES, 4),
            "craft_sandbox: two of four batches"
        );
        let card = texts_under(world, "CraftCardPanel");
        for line in ["PDC round x150", "16 s"] {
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
        assert_eq!(make, Some(VerbGate::Ready), "craft_sandbox: Craft is ready");
        info!("craft_sandbox: PASS the slider set {BATCHES} batches: {card:?}");
    }

    /// The view queued two batches of PDC rounds, and their inputs left
    /// the hold.
    fn assert_the_job(world: &mut World) {
        assert_eq!(
            steps(world),
            [(RecipeDesignId::from(PDC_RECIPE), BATCHES, 0, vec![])],
            "craft_sandbox: two batches of PDC rounds are queued"
        );
        assert_eq!(
            (held(world, "IronPlate"), held(world, "Graphite")),
            (6, 2),
            "craft_sandbox: the inputs leave at Craft"
        );
        info!("craft_sandbox: PASS the view queued 2 batches of PDC rounds");
    }

    /// The names of the Raw rows, top first.
    fn raw_names(world: &mut World) -> Vec<String> {
        raw_rows(world).into_iter().map(|(name, _)| name).collect()
    }

    /// The hull plate card at one batch: the Raw table reads the iron plate
    /// it takes, then the hull plate asked for, last.
    fn assert_the_hull_plate(world: &mut World) {
        let names = raw_names(world);
        assert_eq!(
            names,
            ["Iron plate", "Hull plate"],
            "craft_sandbox: the hull plate's Raw rows run in craft order"
        );
        info!("craft_sandbox: PASS the hull plate's Raw rows run in craft order: {names:?}");
    }

    /// The repair kit card: the Raw table runs in craft order, the materials
    /// the chain takes from the ship, then the hull plates and the panel made
    /// first, then the kit asked for, last. The step chain runs in the same
    /// order: the plate step on top, then the panel step, then the kit step.
    fn assert_the_raw(world: &mut World) {
        let names = raw_names(world);
        assert_eq!(
            names,
            ["Iron plate", "Ceramic", "Hull plate", "Panel", "Repair kit"],
            "craft_sandbox: the repair kit's Raw rows run in craft order"
        );
        info!("craft_sandbox: PASS the repair kit's Raw table: {names:?}");
        let chain: Vec<String> = drawn_texts_under(world, CRAFT_CHAIN)
            .into_iter()
            .filter(|text| names.contains(text))
            .collect();
        assert_eq!(
            chain,
            [
                "Iron plate",
                "Hull plate",
                "Iron plate",
                "Ceramic",
                "Panel",
                "Hull plate",
                "Panel",
                "Repair kit",
            ],
            "craft_sandbox: the step chain runs in craft order, the kit step last"
        );
        info!("craft_sandbox: PASS the repair kit's step chain runs in craft order: {chain:?}");
    }

    /// One Craft queued the repair kit's hull plates and panel before it,
    /// behind the PDC rounds, and their materials left the hold.
    fn assert_the_chain(world: &mut World) {
        let queue: Vec<(RecipeDesignId, u32, Vec<u32>)> = steps(world)
            .into_iter()
            .map(|(recipe, queued, _, feeds)| (recipe, queued, feeds))
            .collect();
        assert_eq!(
            queue,
            [
                (RecipeDesignId::from(PDC_RECIPE), BATCHES, vec![]),
                (RecipeDesignId::from("base/hull_plate"), 2, vec![3]),
                (RecipeDesignId::from("base/panel"), 1, vec![3]),
                (RecipeDesignId::from(REPAIR_KIT_RECIPE), 1, vec![]),
            ],
            "craft_sandbox: the repair kit queues its plates and panel first"
        );
        assert_eq!(
            (held(world, "IronPlate"), held(world, "Ceramic")),
            (3, 1),
            "craft_sandbox: the chain's materials left at Craft"
        );
        for id in 0..4 {
            assert!(
                world
                    .query::<&Name>()
                    .iter(world)
                    .any(|name| name.as_str() == craft_step_name(id)),
                "craft_sandbox: step {id} has an In progress row"
            );
        }
        info!("craft_sandbox: PASS one Craft queued the repair kit chain");
    }

    /// The whole queue ran on the flight clock: the rounds and the repair
    /// kit are in the hold, the plates and the panel went into the kit, and
    /// no fee was paid.
    fn assert_the_chain_done(world: &mut World) {
        assert!(steps(world).is_empty(), "craft_sandbox: the queue is done");
        let hold = [
            "PdcRound",
            "RepairKit",
            "HullPlate",
            "Panel",
            "IronPlate",
            "Ceramic",
        ]
        .map(|id| held(world, id));
        assert_eq!(
            hold,
            [300, 1, 0, 0, 3, 1],
            "craft_sandbox: the chain made 300 rounds and a repair kit"
        );
        assert_eq!(
            credits(world),
            CREDITS,
            "craft_sandbox: Ship recipes take no fee"
        );
        info!("craft_sandbox: PASS the queued chain completed: {hold:?}");
    }

    /// A double click on the circuit, at `0 / 0` with Craft disabled, picks
    /// it and queues nothing.
    fn assert_the_refused_double(world: &mut World) {
        assert_eq!(
            world.resource::<CraftRuntime>().selected(),
            Some(&RecipeDesignId::from(CIRCUIT_RECIPE)),
            "craft_sandbox: the double click picked the circuit"
        );
        assert!(
            steps(world).is_empty(),
            "craft_sandbox: a double click on a disabled Craft queues nothing: {:?}",
            steps(world)
        );
        info!("craft_sandbox: PASS a double click with Craft disabled only picks");
    }

    /// The entity of the node named `name`.
    fn entity_named(world: &mut World, name: &str) -> Entity {
        world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
            .unwrap_or_else(|| panic!("craft_sandbox: no node named {name}"))
    }

    /// A Craft drawn Ready for a state that is gone starts nothing. With the
    /// circuit picked at `0 / 0`, Craft's gate is forced Ready, as a button
    /// drawn for another recipe or count would read before its next sync.
    /// In that same frame a press on Craft and a double click on the row
    /// write no [`CraftStartCommand`]: each checks the live plan, not the
    /// drawn gate.
    fn assert_a_stale_ready_craft_starts_nothing(world: &mut World) {
        let craft = entity_named(world, CRAFT_BUTTON);
        let circuit = entity_named(world, &row(CIRCUIT_RECIPE));
        *world
            .get_mut::<VerbGate>(craft)
            .expect("craft_sandbox: Craft has a gate") = VerbGate::Ready;
        let before = world
            .resource::<bevy::ecs::message::Messages<CraftStartCommand>>()
            .len();
        world.trigger(Activate { entity: craft });
        world.trigger(Activate { entity: circuit });
        world.trigger(Activate { entity: circuit });
        world.flush();
        let after = world
            .resource::<bevy::ecs::message::Messages<CraftStartCommand>>()
            .len();
        assert_eq!(
            after, before,
            "craft_sandbox: a stale Ready Craft and a double click write no start"
        );
        assert_eq!(
            world.resource::<CraftRuntime>().selected(),
            Some(&RecipeDesignId::from(CIRCUIT_RECIPE)),
            "craft_sandbox: the circuit stays picked"
        );
        info!("craft_sandbox: PASS a stale Ready Craft and a double click start nothing");
    }

    /// The steel queued once at the waystation for its fee, by a double click
    /// on its row at the amount row's one batch.
    fn assert_the_steel(world: &mut World) {
        assert_eq!(
            steps(world),
            [(RecipeDesignId::from(STEEL_RECIPE), 1, 0, vec![])],
            "craft_sandbox: one steel is queued"
        );
        assert_eq!(
            (
                held(world, "IronPlate"),
                held(world, "Graphite"),
                credits(world)
            ),
            (1, 1, CREDITS - 8),
            "craft_sandbox: the steel took its materials and its fee at Craft"
        );
        info!("craft_sandbox: PASS a double click queued one steel for 8 cr");
    }

    /// Undocked, the steel step waits and shows Dock.
    fn assert_the_dock_chip(world: &mut World) {
        let step = node_in(world, CRAFT_PROGRESS, &craft_step_name(STEEL_STEP))
            .expect("craft_sandbox: the steel step is drawn on the Craft view");
        let row = texts_of(world, step);
        assert!(
            row.contains(&"Dock".to_string()),
            "craft_sandbox: the undocked Station step shows Dock: {row:?}"
        );
        info!("craft_sandbox: PASS the undocked steel step shows Dock: {row:?}");
    }

    /// Cancel refunded the steel's materials and kept the fee.
    fn assert_the_cancel(world: &mut World) {
        assert_eq!(
            (
                held(world, "IronPlate"),
                held(world, "Graphite"),
                credits(world)
            ),
            (3, 2, CREDITS - 8),
            "craft_sandbox: Cancel refunds items, not credits"
        );
        info!("craft_sandbox: PASS Cancel refunded the steel's materials");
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
            .until(ui_node_present(row(CIRCUIT_RECIPE)))
            .deadline(BEAT_SECS)
            .add()
            .step("craft sandbox: settle the view")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: check the rows")
            .on_enter(assert_the_rows)
            .until(frames(1))
            .add()
            .into_view("craft sandbox: pick the circuit row", row(CIRCUIT_RECIPE))
            .click_named(
                "craft sandbox: pick the circuit row",
                &row(CIRCUIT_RECIPE),
                picked(CIRCUIT_RECIPE),
                BEAT_SECS,
            )
            .step("craft sandbox: settle the circuit card")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: the circuit reads 0 / 0")
            .on_enter(assert_the_zero_state)
            .until(frames(1))
            .add();
        let script = shots(script, "craft-zero")
            .into_view("craft sandbox: pick the PDC round row", row(PDC_RECIPE))
            .click_named(
                "craft sandbox: pick the PDC round row",
                &row(PDC_RECIPE),
                picked(PDC_RECIPE),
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
            .into_view(
                "craft sandbox: aim at two batches on the slider",
                CRAFT_SLIDER.to_string(),
            )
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
            .into_view("craft sandbox: make", CRAFT_BUTTON.to_string())
            .click_named(
                "craft sandbox: make",
                CRAFT_BUTTON,
                when(|world| !steps(world).is_empty()),
                BEAT_SECS,
            )
            .step("craft sandbox: check the job")
            .on_enter(assert_the_job)
            .until(frames(1))
            .add()
            .into_view(
                "craft sandbox: pick the hull plate row",
                row(HULL_PLATE_RECIPE),
            )
            .click_named(
                "craft sandbox: pick the hull plate row",
                &row(HULL_PLATE_RECIPE),
                picked(HULL_PLATE_RECIPE),
                BEAT_SECS,
            )
            .step("craft sandbox: settle the hull plate card")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: check the hull plate's Raw order")
            .on_enter(assert_the_hull_plate)
            .until(frames(1))
            .add();
        let script = shots(script, "craft-hull-plate")
            .into_view(
                "craft sandbox: pick the repair kit row",
                row(REPAIR_KIT_RECIPE),
            )
            .click_named(
                "craft sandbox: pick the repair kit row",
                &row(REPAIR_KIT_RECIPE),
                picked(REPAIR_KIT_RECIPE),
                BEAT_SECS,
            )
            .step("craft sandbox: settle the repair kit card")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: check the repair kit takes")
            .on_enter(assert_the_raw)
            .until(frames(1))
            .add();
        let script = shots(script, "craft-takes")
            .into_view(
                "craft sandbox: make the repair kit",
                CRAFT_BUTTON.to_string(),
            )
            .click_named(
                "craft sandbox: make the repair kit",
                CRAFT_BUTTON,
                when(|world| steps(world).len() == 4),
                BEAT_SECS,
            )
            .step("craft sandbox: settle the queue")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: check the chain")
            .on_enter(assert_the_chain)
            .until(frames(1))
            .add();
        let script = shots(script, "craft-queue")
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
            .step("craft sandbox: close the interface until the chain is done")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
            })
            .until(when(|world| steps(world).is_empty()))
            .deadline(CHAIN_SECS)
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
            .until(ui_node_present(row(STEEL_RECIPE)))
            .deadline(BEAT_SECS)
            .add()
            .step("craft sandbox: check the done chain")
            .on_enter(assert_the_chain_done)
            .until(frames(1))
            .add()
            .into_view(
                "craft sandbox: double-click the circuit row",
                row(CIRCUIT_RECIPE),
            )
            .double_click_named(
                "craft sandbox: double-click the circuit row",
                &row(CIRCUIT_RECIPE),
                BEAT_SECS,
            )
            .step("craft sandbox: let the circuit's double click land")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: the disabled circuit only picks")
            .on_enter(assert_the_refused_double)
            .until(frames(1))
            .add()
            .step("craft sandbox: a stale Ready Craft starts nothing")
            .on_enter(assert_a_stale_ready_craft_starts_nothing)
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: the stale press queued nothing")
            .on_enter(assert_the_refused_double)
            .until(frames(1))
            .add()
            .into_view(
                "craft sandbox: double-click the steel row",
                row(STEEL_RECIPE),
            )
            .double_click_named(
                "craft sandbox: double-click the steel row",
                &row(STEEL_RECIPE),
                BEAT_SECS,
            )
            .step("craft sandbox: the steel is queued")
            .until(when(|world| !steps(world).is_empty()))
            .deadline(BEAT_SECS)
            .add()
            // Frames past the first step, so a second start would show.
            .step("craft sandbox: settle the steel")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("craft sandbox: check the steel")
            .on_enter(assert_the_steel)
            .until(frames(1))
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
            .step("craft sandbox: undocked, every Station recipe row is dim")
            .on_enter(assert_undocked_rows)
            .until(frames(1))
            .add()
            .step("craft sandbox: the steel step shows Dock")
            .on_enter(assert_the_dock_chip)
            .until(frames(1))
            .add();
        shots(script, "craft-undocked")
            .into_view_in(
                "craft sandbox: cancel the steel",
                CRAFT_PROGRESS,
                craft_cancel_name(STEEL_STEP),
            )
            .click_named(
                "craft sandbox: cancel the steel",
                &craft_cancel_name(STEEL_STEP),
                when(|world| steps(world).is_empty()),
                BEAT_SECS,
            )
            .step("craft sandbox: check the cancel")
            .on_enter(assert_the_cancel)
            .add()
    }
}
