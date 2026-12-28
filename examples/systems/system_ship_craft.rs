//! system_ship_craft: a Ship recipe crafts in flight, and a Station recipe
//! refuses undocked and its queued step waits there.
//!
//! The player's hull floats alone in a void: a controller over a hull block
//! (the hold), a port on its nose and a drive on its tail. THE HOLD, THE
//! BALANCE AND THE RESEARCH ARE DISCLOSED FIXTURE STATE: two iron plate, one
//! graphite, 100 cr, and Point Defence (`base/pdc_ammo`), the node that opens
//! PDC rounds on board. The walk makes one batch of the base `base/pdc_round` recipe
//! through the Craft panel's command, lets the flight clock run it, then asks
//! for the base `base/steel` Station recipe, pushes a Station step onto
//! the undocked ship's queue and finally cancels it.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 0 | `outcome: a ship recipe crafts in flight` | the Make queued a one-batch step holding one iron plate and one graphite, taken from the hold; when the batch ended the hold had gained 40 PDC rounds, the balance did not move and the step ended `Crafted { batches: 1 }` |
//! | 1 | `outcome: a station recipe refuses undocked` | the Make was refused and queued nothing; a Station step pushed onto the queue with two iron plate and a graphite held waited over more than one batch of game time with no progress (a ship with no Craft dock waits, the Load gap), and a cancel refunded them and ended it `Cancelled { batches: 0 }` |
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_ship_craft --features debug
//! # look for: `ship craft probe: PASS a ship recipe crafted in flight`,
//! #           `ship craft probe: PASS a station recipe refused and its step waited undocked`,
//! #           `autopilot: cycle complete, no panic`
//! ```

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "system_ship_craft")]
#[command(version = "1.0.0")]
#[command(about = "One batch of PDC rounds crafts in flight on the game clock, and a Station recipe is refused undocked and its step waits. Autopilot-only correctness range", long_about = None)]
struct Cli;

/// The scenario id the void loads under.
const SCENARIO_ID: &str = "ship_craft_rig";
/// The player object id.
const PLAYER_ID: &str = "player_spaceship";

/// The base Ship recipe and the base Station recipe the walk runs.
const SHIP_RECIPE: &str = "base/pdc_round";
const STATION_RECIPE: &str = "base/steel";

/// The node that opens [`SHIP_RECIPE`] on board, which the fixture player
/// holds.
const POINT_DEFENCE: &str = "base/pdc_ammo";

/// Item ids of the base PDC round recipe: one iron plate and one graphite
/// make 40 rounds. The base steel takes two iron plate and a graphite.
const IRON: &str = "base/IronPlate";
const STONE: &str = "base/Graphite";
const ROUNDS: &str = "base/PdcRound";
/// What one batch of the round recipe makes.
const ROUNDS_MADE: u32 = 40;

/// The disclosed fixture hold and balance.
const HOLD_IRON: u32 = 2;
const HOLD_STONE: u32 = 1;
const PLAYER_CREDITS: u32 = 100;

/// Game seconds the pushed Station step must wait: above the base steel's
/// 12 s batch, so a batch would have ended had the step run.
const HOLD_SECS: f32 = 14.0;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(custom_plugin).build();

    #[cfg(feature = "debug")]
    {
        if std::env::var_os("NOVA_AUTOPILOT").is_some() {
            app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
                bevy::ecs::error::panic,
            ));
        }
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(walk::CraftWatchPlugin);
        app.add_plugins(walk::script());
    }

    app.run()
}

fn custom_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), setup_void);
}

fn setup_void(mut commands: Commands, game_assets: Res<GameAssets>) {
    let player = ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: PLAYER_ID.to_string(),
            name: "Player".to_string(),
            position: Meters3::ZERO,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(player_ship()),
    };
    commands.trigger(LoadScenario::strict(ScenarioConfig {
        description: "A lone player ship with ore aboard.".to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: [
                vec![EventActionConfig::SpawnScenarioObject(player)],
                ThreePointRig::around("rig", Meters3::ZERO, 1.0).actions(),
            ]
            .concat(),
        }],
        ..ScenarioConfig::new(
            SCENARIO_ID.to_string(),
            "Ship Craft Rig".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }));
}

/// The player's hull: a controller over a hull block (the hold), a port on
/// its nose and a drive on its tail, with the fixture hold and balance.
fn player_ship() -> SpaceshipConfig {
    let section =
        |id: &str, prototype: &str, position: Vec3, rotation: Quat| SpaceshipSectionConfig {
            id: id.to_string(),
            position,
            rotation,
            source: SectionSource::prototype(prototype),
        };
    SpaceshipConfig {
        allegiance: None,
        controller: SpaceshipController::Player(PlayerControllerConfig::default()),
        design: ShipDesignSource::Inline(ShipDesign {
            sections: vec![
                section(
                    "controller",
                    "base/basic_controller_section",
                    Vec3::ZERO,
                    Quat::IDENTITY,
                ),
                section(
                    "hold",
                    "base/reinforced_hull_section",
                    Vec3::NEG_Y,
                    Quat::IDENTITY,
                ),
                section(
                    "port",
                    "base/docking_port_section",
                    Vec3::NEG_Z,
                    Quat::IDENTITY,
                ),
                section(
                    "drive",
                    "base/basic_thruster_section",
                    Vec3::Z,
                    Quat::IDENTITY,
                ),
            ],
            ..default()
        }),
        inventory: ShipInventoryStock::new([(IRON.into(), HOLD_IRON), (STONE.into(), HOLD_STONE)]),
        credits: PLAYER_CREDITS,
        ..default()
    }
}

#[cfg(feature = "debug")]
mod walk {
    use std::sync::Arc;

    use nova_protocol::{
        nova_debug::harness::{AutopilotPlugin, Predicate},
        nova_interface::craft::prelude::*,
    };

    use super::*;

    /// Seconds a load or a beat gets on a software-rendered GPU.
    const SESSION_SECS: f32 = 120.0;

    /// Every craft job end the run saw.
    #[derive(Resource, Default, Debug)]
    struct CraftWatch(Vec<CraftJobEnded>);

    /// The game time the Station step was pushed.
    #[derive(Resource)]
    struct ForcedAt(f32);

    pub(super) struct CraftWatchPlugin;

    impl Plugin for CraftWatchPlugin {
        fn build(&self, app: &mut App) {
            app.init_resource::<CraftWatch>();
            app.add_systems(
                Update,
                (|mut ends: MessageReader<CraftJobEnded>, mut watch: ResMut<CraftWatch>| {
                    for end in ends.read() {
                        info!("ship craft probe: {end:?}");
                        watch.0.push(end.clone());
                    }
                })
                .after(CraftJobSystems),
            );
        }
    }

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn player_root(world: &World) -> Option<Entity> {
        let mut players = world.try_query_filtered::<Entity, With<PlayerSpaceshipMarker>>()?;
        players.iter(world).next()
    }

    fn player(world: &World) -> Entity {
        player_root(world).expect("ship craft probe: the player is up")
    }

    /// The player's iron plate, graphite and PDC rounds.
    fn hold(world: &World) -> (u32, u32, u32) {
        let hold = world
            .get::<ShipInventory>(player(world))
            .expect("ship craft probe: every ship carries a hold");
        (
            hold.count(&IRON.into()),
            hold.count(&STONE.into()),
            hold.count(&ROUNDS.into()),
        )
    }

    fn credits(world: &World) -> u32 {
        world
            .get::<ShipCredits>(player(world))
            .expect("ship craft probe: every ship carries a balance")
            .0
    }

    /// The player's queue steps: recipe, queued, done, held inputs.
    fn steps(world: &World) -> Vec<(RecipeDesignId, u32, u32, Vec<(ItemDesignId, u32)>)> {
        world
            .get::<ShipCraftQueue>(player(world))
            .map_or_else(Vec::new, |queue| {
                queue
                    .steps
                    .iter()
                    .map(|step| {
                        (
                            step.recipe.clone(),
                            step.queued,
                            step.done,
                            step.held
                                .iter()
                                .map(|(item, count)| (item.clone(), *count))
                                .collect(),
                        )
                    })
                    .collect()
            })
    }

    fn ends(world: &World) -> usize {
        world.resource::<CraftWatch>().0.len()
    }

    fn start(recipe: &'static str) -> impl Fn(&mut World) + Send + Sync + 'static {
        move |world: &mut World| {
            world.write_message(CraftStartCommand {
                ask: CraftAskType::Recipe {
                    recipe: RecipeDesignId::from(recipe),
                    batches: 1,
                },
            });
        }
    }

    /// Disclosed fixture state: the player holds Point Defence, so PDC
    /// rounds craft on board.
    fn hold_point_defence(world: &mut World) {
        let tree = world.resource::<GameResearchTree>().clone();
        let mut research = PlayerResearch::new(&tree, &[]);
        research.done.insert(POINT_DEFENCE.into());
        world.insert_resource(research);
    }

    fn assert_the_fixture(world: &mut World) {
        hold_point_defence(world);
        assert_eq!(hold(world), (HOLD_IRON, HOLD_STONE, 0));
        assert_eq!(credits(world), PLAYER_CREDITS);
        assert!(
            world.get::<DockedShip>(player(world)).is_none(),
            "ship craft probe: the player is undocked"
        );
        assert!(steps(world).is_empty());
    }

    /// The Make queued one batch holding its inputs, which left the hold.
    fn assert_the_start(world: &mut World) {
        // The flight clock runs, so the step may already hold elapsed time.
        assert_eq!(
            steps(world),
            [(
                RecipeDesignId::from(SHIP_RECIPE),
                1,
                0,
                vec![(STONE.into(), 1), (IRON.into(), 1)]
            )],
            "ship craft probe: one batch of PDC rounds is queued with its inputs"
        );
        assert_eq!(
            hold(world),
            (HOLD_IRON - 1, HOLD_STONE - 1, 0),
            "ship craft probe: the inputs leave at Make"
        );
    }

    /// Claim 0: the batch turned its inputs into rounds and ended crafted;
    /// the balance did not move.
    fn assert_the_craft(world: &mut World) {
        assert_eq!(
            hold(world),
            (HOLD_IRON - 1, HOLD_STONE - 1, ROUNDS_MADE),
            "ship craft probe: one batch spent one iron plate and one graphite for {ROUNDS_MADE} rounds"
        );
        assert_eq!(credits(world), PLAYER_CREDITS, "ship craft probe: no fee");
        assert!(steps(world).is_empty(), "ship craft probe: the step ended");
        let end = world.resource::<CraftWatch>().0[0].clone();
        assert_eq!(
            (end.recipe.clone(), end.end.clone()),
            (
                RecipeDesignId::from(SHIP_RECIPE),
                CraftJobEndType::Crafted { batches: 1 }
            ),
            "ship craft probe: the job ended crafted"
        );
        info!(
            "ship craft probe: PASS a ship recipe crafted in flight: hold {:?}",
            hold(world)
        );
        let elapsed = world.resource::<Time>().elapsed_secs();
        nova_probe::probe_marker(
            world,
            "outcome: a ship recipe crafts in flight",
            serde_json::json!({ "t": elapsed, "rounds": ROUNDS_MADE }),
        );
    }

    /// The Station recipe's Make was refused undocked: nothing queued.
    fn assert_the_refused_start(world: &mut World) {
        assert!(
            steps(world).is_empty(),
            "ship craft probe: no Station step queues undocked"
        );
    }

    /// The Station step a Make queued at a dock before the ship left it.
    fn station_step(recipes: &GameRecipes) -> CraftPlanStep {
        CraftPlanStep {
            recipe: STATION_RECIPE.into(),
            terms: CraftBatchTerms::of(recipes.design(&STATION_RECIPE.into())),
            mode: CraftModeType::Station,
            batches: 1,
            feeds: Default::default(),
            held: [(IRON.into(), 2), (STONE.into(), 1)].into(),
            bought: Default::default(),
        }
    }

    fn push_station_step(world: &mut World) {
        let player = player(world);
        let mut queue = ShipCraftQueue::default();
        queue.push(&[station_step(world.resource::<GameRecipes>())], None);
        world.entity_mut(player).insert(queue);
        let now = world.resource::<Time>().elapsed_secs();
        world.insert_resource(ForcedAt(now));
    }

    fn held_long_enough(world: &World) -> bool {
        world
            .get_resource::<ForcedAt>()
            .is_some_and(|at| world.resource::<Time>().elapsed_secs() - at.0 >= HOLD_SECS)
    }

    /// A ship with no Craft dock leaves a Station step waiting: no
    /// progress, its inputs held, no end. A Load spawns a docked ship
    /// before its dock, so the tick cannot tell this ship from one mid Load.
    fn assert_the_hold(world: &mut World) {
        let queue = world
            .get::<ShipCraftQueue>(player(world))
            .expect("ship craft probe: the Station step is queued");
        assert_eq!(
            (queue.steps.len(), queue.steps[0].elapsed_secs),
            (1, 0.0),
            "ship craft probe: the Station step waits undocked with no progress"
        );
        assert_eq!(
            steps(world),
            [(
                STATION_RECIPE.into(),
                1,
                0,
                vec![(STONE.into(), 1), (IRON.into(), 2)]
            )]
        );
        assert_eq!(
            ends(world),
            1,
            "ship craft probe: the waiting step did not end"
        );
        assert_eq!(hold(world), (HOLD_IRON - 1, HOLD_STONE - 1, ROUNDS_MADE));
        assert_eq!(credits(world), PLAYER_CREDITS);
    }

    fn cancel_the_step(world: &mut World) {
        let entity = player(world);
        let step = world
            .get::<ShipCraftQueue>(entity)
            .expect("ship craft probe: the Station step is queued")
            .steps[0]
            .id;
        world.trigger(CraftJobCancelRequest { entity, step });
    }

    /// Claim 1: the waiting Station step cancels with no batch and refunds
    /// what it held.
    fn assert_the_cancel(world: &mut World) {
        assert!(
            steps(world).is_empty(),
            "ship craft probe: the Station step ended"
        );
        let end = world.resource::<CraftWatch>().0[1].clone();
        assert_eq!(
            (end.recipe, end.end),
            (
                RecipeDesignId::from(STATION_RECIPE),
                CraftJobEndType::Cancelled { batches: 0 }
            ),
            "ship craft probe: the waiting Station step cancels with no batch"
        );
        assert_eq!(
            hold(world),
            (HOLD_IRON + 1, HOLD_STONE, ROUNDS_MADE),
            "ship craft probe: the cancel refunds the held iron plate and graphite"
        );
        assert_eq!(credits(world), PLAYER_CREDITS);
        info!("ship craft probe: PASS a station recipe refused and its step waited undocked");
        let elapsed = world.resource::<Time>().elapsed_secs();
        nova_probe::probe_marker(
            world,
            "outcome: a station recipe refuses undocked",
            serde_json::json!({ "t": elapsed }),
        );
    }

    /// The walk. Every beat waits on a world value, so a slow load delays it
    /// instead of truncating it.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        AutopilotPlugin::<GameStates>::new()
            .step("ship craft: load the void")
            .enter(GameStates::Loading)
            .until(when(|world| {
                player_root(world)
                    .is_some_and(|player| world.get::<ShipInventory>(player).is_some())
            }))
            .deadline(SESSION_SECS)
            .add()
            .step("ship craft: check the fixture")
            .on_enter(assert_the_fixture)
            .until(frames(1))
            .add()
            .step("ship craft: make one batch of PDC rounds")
            .on_enter(start(SHIP_RECIPE))
            .until(when(|world| !steps(world).is_empty()))
            .deadline(SESSION_SECS)
            .add()
            .step("ship craft: check the start")
            .on_enter(assert_the_start)
            .until(frames(1))
            .add()
            .step("ship craft: run the batch on the flight clock")
            .until(when(|world| ends(world) >= 1))
            .deadline(SESSION_SECS)
            .add()
            .step("ship craft: check the craft")
            .on_enter(assert_the_craft)
            .until(frames(1))
            .add()
            .step("ship craft: ask for a Station recipe undocked")
            .on_enter(start(STATION_RECIPE))
            // The start command is read the frame after it is written; a
            // refused start leaves no world value to wait on.
            .until(frames(3))
            .add()
            .step("ship craft: check the refused start")
            .on_enter(assert_the_refused_start)
            .until(frames(1))
            .add()
            .step("ship craft: push a Station step onto the undocked ship")
            .on_enter(push_station_step)
            .until(when(held_long_enough))
            .deadline(SESSION_SECS)
            .add()
            .step("ship craft: check the hold")
            .on_enter(assert_the_hold)
            .until(frames(1))
            .add()
            .step("ship craft: cancel the waiting Station step")
            .on_enter(cancel_the_step)
            .until(when(|world| ends(world) >= 2))
            .deadline(SESSION_SECS)
            .add()
            .step("ship craft: check the cancel")
            .on_enter(assert_the_cancel)
            .add()
    }
}
