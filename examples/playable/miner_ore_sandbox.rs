//! miner_ore_sandbox: a miner's Ore select by hand, docked at SHOP with
//! HOME, a station you own 4 km off, and rocks of three ores near HOME.
//!
//! The void is `shared/ships_stations_void.rs`'s base cast, whose module doc
//! lists its DISCLOSED FIXTURE STATE, with this example's rocks on top. They
//! spawn with the void through [`VoidExtras`], and once HOME's runs are set
//! each takes a `GeneratedBodyId`, as the generator writes them:
//!
//! - [`CARBON_ROCK`], the rock nearest HOME;
//! - [`IRON_NEAR`] and [`IRON_FAR`], two metal rocks, the first nearer HOME;
//! - [`ICE_ROCK`], an ice rock.
//!
//! What to try:
//!
//! 1. `Tab`, then the Ships tab: pick the Home Lighter. Its Job is Patrol and
//!    no Ore row shows. Pick Mine: the Ore row shows under Job on Nearest,
//!    and the Lighter cuts at the carbon rock, the nearest;
//! 2. open Ore: Nearest, then Carbon ore, Iron ore and Water ice, each with
//!    the Raw glyph in its own tone. Pick Iron ore: the Lighter cuts at the
//!    nearer metal rock. Click the lit Mine: nothing changes;
//! 3. pick Job Idle: no Ore row shows. Pick Mine again: Ore is back on
//!    Nearest and the Lighter cuts at the carbon rock. Pick Iron ore again;
//! 4. shoot the nearer metal rock to pieces: the Lighter takes the far one.
//!    Shoot that too: its Job turns Idle and no Ore row shows. It never
//!    takes the carbon or the ice rock;
//! 5. pick Mine: it starts on Nearest and cuts at the carbon rock.
//!
//! ```text
//! nix develop --command cargo run --example miner_ore_sandbox --features debug
//! ```
//!
//! No deadline ends the run unless `NOVA_AUTOPILOT=1` is set. Then a smoke
//! walk picks the Home Lighter and finds no Ore row on Patrol; clicks Job
//! Mine and asserts one Nearest order, the run at the carbon rock and the Ore
//! row; reads the Ore select's options, icons and tones; opens it by a click
//! in each theme; clicks Iron ore and asserts the run cuts at the nearer metal
//! rock; clicks the lit Mine and asserts the click lands, raises no order and
//! keeps Iron ore and the run; clicks Job Idle and asserts the books keep Iron
//! ore with no Ore row, then Job Mine and asserts the one click raises a
//! Nearest order and the run cuts at the carbon rock; picks Iron ore again;
//! closes the interface, removes the nearer metal rock and asserts the run
//! moves to the far one; removes that, asserts the run turns Idle, and opens
//! the pane again to assert no Ore row with Mine on; clicks Mine and asserts a
//! Nearest order, the run at the carbon rock and no `Choose ore` text in the
//! UI. With `NOVA_CAPTURE=1` it shoots `mineore-open`, `mineore-picked`,
//! `mineore-lit`, `mineore-idle`, `mineore-mine`, `mineore-again`,
//! `mineore-gone` and `mineore-nearest`, each `-phosphor.png` and
//! `-hardware.png`, and exits.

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
use nova_protocol::prelude::*;
use ships_stations_void::{body_id, staged, Staging, VoidExtras};

#[derive(Parser)]
#[command(name = "miner_ore_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "A miner's Ore select by hand: a station you own with rocks of three ores near it",
    long_about = None
)]
struct Cli;

/// The rocks' scenario ids, kinds and places. HOME stands at
/// `(0, 0, -4000)`: the carbon rock 2.2 km off it, the near metal rock 3 km,
/// the far metal rock 5.8 km and the ice rock 5.9 km.
const CARBON_ROCK: &str = "carbon_rock";
const IRON_NEAR: &str = "iron_near";
const IRON_FAR: &str = "iron_far";
const ICE_ROCK: &str = "ice_rock";
const ROCKS: [(&str, &str, &str, Meters3); 4] = [
    (
        CARBON_ROCK,
        "Carbon asteroid",
        KIND_CARBON,
        Meters3::new(-2_000.0, 0.0, -5_000.0),
    ),
    (
        IRON_NEAR,
        "Metal asteroid",
        KIND_METAL,
        Meters3::new(0.0, 0.0, -7_000.0),
    ),
    (
        IRON_FAR,
        "Far metal asteroid",
        KIND_METAL,
        Meters3::new(3_000.0, 0.0, -9_000.0),
    ),
    (
        ICE_ROCK,
        "Ice asteroid",
        KIND_ICE,
        Meters3::new(-3_000.0, 1_000.0, -9_000.0),
    ),
];
const ROCK_RADIUS: Meters = Meters(60.0);
const ROCK_SEED: u32 = 17;

/// The rocks, spawned with the void.
fn rocks() -> Vec<ScenarioObjectConfig> {
    ROCKS
        .into_iter()
        .map(|(id, name, kind, position)| ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: id.to_string(),
                name: name.to_string(),
                position,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                radius: ROCK_RADIUS,
                initial_velocity: MetersPerSecond3::ZERO,
                texture: AssetRef::Path(ASTEROID_TEXTURE_PATH.to_string()),
                kind: kind.into(),
                destroy_sound: None,
                lock_signature: None,
                seed: Some(ROCK_SEED),
            }),
        })
        .collect()
}

/// Whether the rocks wear their ids.
#[derive(Resource, Default, Debug)]
struct RockStaging {
    landed: bool,
}

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new()
        .with_game_plugins(ships_stations_void::plugin)
        .build();
    app.init_resource::<RockStaging>();
    app.insert_resource(VoidExtras(rocks()));
    app.add_systems(Update, land_the_rocks.run_if(in_state(GameStates::Playing)));
    if std::env::var_os("NOVA_AUTOPILOT").is_none() {
        app.add_plugins(
            nova_protocol::nova_debug::diagnostics::DiagnosticsHintPlugin::new(
                "Tab, Ships: pick the Home Lighter, Job Mine, then Ore.",
            ),
        );
    } else {
        app.insert_resource(bevy::ecs::error::FallbackErrorHandler(
            bevy::ecs::error::panic,
        ));
        app.add_systems(
            Startup,
            nova_protocol::nova_debug::harness::force_capture_resolution,
        );
        smoke::listen(&mut app);
    }
    app.add_plugins(smoke::script());
    app.run()
}

/// Once HOME's runs are set: each rock takes its generated id.
fn land_the_rocks(world: &mut World) {
    if !world.resource::<Staging>().booked || world.resource::<RockStaging>().landed {
        return;
    }
    let Some(roots) = ROCKS
        .iter()
        .map(|(id, ..)| staged(world, id))
        .collect::<Option<Vec<Entity>>>()
    else {
        return;
    };
    for ((id, ..), root) in ROCKS.iter().zip(roots) {
        world.entity_mut(root).insert(body_id(id));
    }
    world.resource_mut::<RockStaging>().landed = true;
    info!("miner ore sandbox: the rocks landed");
}

mod smoke {
    use std::sync::Arc;

    use bevy::ui_widgets::Activate;
    use nova_protocol::{
        nova_debug::harness::{shoot, AutopilotPlugin, Predicate, SHOT_DEADLINE_SECS},
        nova_interface::{
            pane::InterfacePaneType,
            ships::prelude::{
                ShipJobFilterType, ShipKeyType, ShipsRuntime, SHIPS_ORE, SHIPS_ROW_PREFIX,
                SHIPS_WORKER_JOB_PREFIX,
            },
        },
    };
    use nova_ui::{
        prelude::{Select, SelectIcons, Selected, Tooltip},
        theme::{ActiveUiTheme, SelectedUiTheme, UiColorType},
    };
    use ships_stations_void::{HOME_ID, HOME_WORKER_IDS};

    use super::*;

    /// Seconds the walk gives the void to load, land and dock.
    const LOAD_SECS: f32 = 240.0;
    /// Seconds one beat gets.
    const BEAT_SECS: f32 = 120.0;
    /// Frames a pane gets to settle before its check and its shot.
    const SETTLE_FRAMES: u32 = 20;
    /// The themes each frame is shot in, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (nova_ui::theme::PHOSPHOR_THEME_ID, "phosphor"),
        (nova_ui::theme::HARDWARE_THEME_ID, "hardware"),
    ];
    /// The ores in reach of HOME, by item id.
    const ORES: [&str; 3] = ["CarbonOre", "IronOre", "WaterIce"];
    /// The ores in reach of HOME once both metal rocks are gone.
    const ORES_WITHOUT_METAL: [&str; 2] = ["CarbonOre", "WaterIce"];

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    /// What the walk's clicks did since the last [`forget`].
    #[derive(Resource, Default)]
    struct Heard {
        /// The name of every activated node.
        activated: Vec<String>,
        /// Every Job and Ore order raised.
        orders: Vec<StationLedgerCommand>,
    }

    /// Record the walk's activations and orders in [`Heard`].
    pub(super) fn listen(app: &mut App) {
        app.init_resource::<Heard>();
        app.add_observer(
            |activate: On<Activate>, names: Query<&Name>, mut heard: ResMut<Heard>| {
                if let Ok(name) = names.get(activate.entity) {
                    heard.activated.push(name.to_string());
                }
            },
        );
        app.add_systems(
            Last,
            |mut orders: MessageReader<StationLedgerCommand>, mut heard: ResMut<Heard>| {
                heard.orders.extend(
                    orders
                        .read()
                        .filter(|order| {
                            matches!(
                                order,
                                StationLedgerCommand::Job { .. } | StationLedgerCommand::Ore { .. }
                            )
                        })
                        .cloned(),
                );
            },
        );
    }

    /// Start [`Heard`] afresh before a click.
    fn forget(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        script
            .step("miner ore sandbox: forget earlier clicks")
            .on_enter(|world: &mut World| *world.resource_mut::<Heard>() = Heard::default())
            .until(frames(1))
            .add()
    }

    /// The Ore order for the Home Lighter.
    fn ore_order(ore: MineOreType) -> StationLedgerCommand {
        StationLedgerCommand::Ore {
            station: body_id(HOME_ID),
            worker: body_id(HOME_WORKER_IDS[1]),
            ore,
        }
    }

    /// No text and no hover hint in the UI reads `Choose ore`.
    fn assert_no_choose_ore(world: &mut World) {
        let mut texts: Vec<String> = world
            .query::<&Text>()
            .iter(world)
            .map(|text| text.0.clone())
            .collect();
        assert!(!texts.is_empty(), "miner_ore_sandbox: the UI holds texts");
        texts.extend(
            world
                .query::<&Tooltip>()
                .iter(world)
                .map(|hint| hint.0.clone()),
        );
        let drafts: Vec<&String> = texts
            .iter()
            .filter(|text| text.to_lowercase().contains("choose ore"))
            .collect();
        assert!(
            drafts.is_empty(),
            "miner_ore_sandbox: no Choose ore text exists, {drafts:?}"
        );
    }

    /// One click on Job Mine put the Lighter on Nearest: one Nearest order
    /// and no other, the books on Nearest, the run at the carbon rock, Mine
    /// lit and the Ore row on Nearest.
    fn assert_mine_on_nearest(world: &mut World, from: &str, in_reach: &[&str]) {
        let heard = world.resource::<Heard>();
        let mine = format!("{SHIPS_WORKER_JOB_PREFIX}Mine");
        assert_eq!(
            heard.activated,
            [mine],
            "miner_ore_sandbox: one click, on Job Mine, from {from}"
        );
        assert_eq!(
            heard.orders,
            [ore_order(MineOreType::Nearest)],
            "miner_ore_sandbox: Mine from {from} raises one Nearest order"
        );
        assert!(
            mines(world, CARBON_ROCK, &MineOreType::Nearest),
            "miner_ore_sandbox: Mine from {from} cuts at the carbon rock on Nearest, run {:?}, \
             books {:?}",
            lighter_run(world),
            lighter_ore(world)
        );
        assert!(
            lit(world, "Mine") && !lit(world, "Idle") && up(world, SHIPS_ORE),
            "miner_ore_sandbox: Mine is lit and the Ore row shows after Mine from {from}"
        );
        assert_ore_select(world, in_reach, 0);
        assert_no_choose_ore(world);
        let row = texts_under(world, &format!("{SHIPS_ROW_PREFIX}Home Lighter"));
        info!(
            "miner_ore_sandbox: PASS one click on Mine from {from}: a Nearest order, the books on \
             Nearest, the run at the carbon rock, the Ore row, no Choose ore; row {row:?}"
        );
    }

    /// The Home Lighter's run.
    fn lighter_run(world: &World) -> Option<WorkerRunType> {
        let lighter = staged(world, HOME_WORKER_IDS[1])?;
        Some(world.get::<StationAssignment>(lighter)?.run.clone())
    }

    /// The ore HOME's books keep for the Home Lighter.
    fn lighter_ore(world: &World) -> Option<MineOreType> {
        let books = ships_stations_void::books(world, HOME_ID)?;
        Some(books.workers.get(&body_id(HOME_WORKER_IDS[1]))?.ore.clone())
    }

    /// The Home Lighter cuts at `rock`, its books keeping `ore`.
    fn mines(world: &World, rock: &str, ore: &MineOreType) -> bool {
        lighter_run(world)
            == Some(WorkerRunType::Mine {
                site: body_id(rock),
            })
            && lighter_ore(world).as_ref() == Some(ore)
    }

    /// The Ore pick for Iron ore.
    fn iron() -> MineOreType {
        MineOreType::Ore(ItemDesignId::from("IronOre"))
    }

    /// The node named `name`.
    fn ui_entity(world: &mut World, name: &str) -> Option<Entity> {
        let mut named = world.query::<(Entity, &Name)>();
        named
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
    }

    /// A node named `name` is up.
    fn up(world: &mut World, name: &str) -> bool {
        ui_entity(world, name).is_some()
    }

    /// The Job option `job` is lit.
    fn lit(world: &mut World, job: &str) -> bool {
        let option = format!("{SHIPS_WORKER_JOB_PREFIX}{job}");
        ui_entity(world, &option).is_some_and(|entity| world.entity(entity).contains::<Selected>())
    }

    /// The texts under the node named `name`, in tree order.
    fn texts_under(world: &mut World, name: &str) -> Vec<String> {
        let Some(root) = ui_entity(world, name) else {
            return Vec::new();
        };
        let mut stack = vec![root];
        let mut out = Vec::new();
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

    /// The display name of the item `id`.
    fn item_name(world: &World, id: &str) -> String {
        world
            .resource::<GameItems>()
            .iter()
            .find(|design| design.id == ItemDesignId::from(id))
            .map(|design| design.name.clone())
            .expect("the item is in the catalogue")
    }

    /// The name of the open Ore list's row `label`.
    fn option(label: &str) -> String {
        format!("Select Option {label}")
    }

    /// The Ore select lists Nearest, then the ores `in_reach` by item name,
    /// each with an icon, Nearest without one, and picks `chosen`.
    fn assert_ore_select(world: &mut World, in_reach: &[&str], chosen: usize) {
        let ore = ui_entity(world, SHIPS_ORE).expect("the Ore select is up");
        let mut want: Vec<String> = in_reach.iter().map(|id| item_name(world, id)).collect();
        want.sort();
        want.insert(0, "Nearest".to_string());
        let select = world.get::<Select>(ore).expect("Ore is a select");
        assert_eq!(
            select.options, want,
            "miner_ore_sandbox: Ore lists Nearest, then each ore in reach by name"
        );
        assert_eq!(
            select.chosen, chosen,
            "miner_ore_sandbox: Ore picks the run's ore"
        );
        let icons = world.get::<SelectIcons>(ore).expect("Ore shows item icons");
        let iconed: Vec<bool> = icons.0.iter().map(Option::is_some).collect();
        let mut icons_wanted = vec![true; want.len()];
        icons_wanted[0] = false;
        assert_eq!(
            iconed, icons_wanted,
            "miner_ore_sandbox: each ore shows its item icon, Nearest none"
        );
        let tones: Vec<UiColorType> = icons.0.iter().flatten().map(|icon| icon.tone).collect();
        let distinct: std::collections::BTreeSet<&str> =
            tones.iter().map(|tone| tone.name()).collect();
        assert_eq!(
            distinct.len(),
            tones.len(),
            "miner_ore_sandbox: each ore shows its own tone, {tones:?}"
        );
        info!(
            "miner_ore_sandbox: PASS Ore lists Nearest, then {:?} in tones {:?}, on {}",
            &want[1..],
            tones,
            want[chosen]
        );
    }

    /// Open the Ore list by a click and shoot it in each of [`THEMES`] as
    /// `mineore-open-{theme}.png`. A click on Nearest, already picked,
    /// closes it again with no new job.
    fn shoot_open(mut script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        for (theme, tag) in THEMES {
            let shot = format!("mineore-open-{tag}.png");
            let wait = shot.clone();
            script = script
                .step(format!("miner ore sandbox: switch to {tag}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("miner ore sandbox: settle {tag}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .click_named(
                    &format!("miner ore sandbox: open Ore in {tag}"),
                    SHIPS_ORE,
                    ui_node_present(option("Nearest")),
                    BEAT_SECS,
                )
                .step(format!("miner ore sandbox: settle the open list in {tag}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("miner ore sandbox: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(&wait))
                .deadline(SHOT_DEADLINE_SECS)
                .add()
                .click_named(
                    &format!("miner ore sandbox: close Ore in {tag}"),
                    &option("Nearest"),
                    when(|world| {
                        let row = option("Nearest");
                        world.try_query::<&Name>().is_some_and(|mut names| {
                            !names.iter(world).any(|name| name.as_str() == row)
                        })
                    }),
                    BEAT_SECS,
                )
                .step(format!("miner ore sandbox: Nearest holds in {tag}"))
                .on_enter(|world: &mut World| {
                    assert!(
                        mines(world, CARBON_ROCK, &MineOreType::Nearest),
                        "miner_ore_sandbox: a click on the picked Nearest gives no new job"
                    );
                })
                .until(frames(1))
                .add();
        }
        script
            .step("miner ore sandbox: open list back to the default theme")
            .on_enter(|world: &mut World| {
                *world.resource_mut::<SelectedUiTheme>() = SelectedUiTheme::default();
            })
            .until(frames(SETTLE_FRAMES))
            .add()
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
                .step(format!("miner ore sandbox: {prefix} in {tag}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_SECS)
                .add()
                .step(format!("miner ore sandbox: settle {prefix} in {tag}"))
                .until(frames(SETTLE_FRAMES))
                .add()
                .step(format!("miner ore sandbox: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(&wait))
                .deadline(SHOT_DEADLINE_SECS)
                .add();
        }
        script
            .step(format!(
                "miner ore sandbox: {prefix} back to the default theme"
            ))
            .on_enter(|world: &mut World| {
                *world.resource_mut::<SelectedUiTheme>() = SelectedUiTheme::default();
            })
            .until(frames(SETTLE_FRAMES))
            .add()
    }

    /// Remove the rock `id`, as a player who shoots it to pieces leaves it.
    fn remove_rock(world: &mut World, id: &str) {
        let rock = staged(world, id).expect("the rock is up");
        world.entity_mut(rock).despawn();
        info!("miner ore sandbox: the rock '{id}' is gone");
    }

    /// Pick the Home Lighter on the Ships pane, all ships listed, and open
    /// the pane.
    fn pick_the_lighter(world: &mut World) {
        world
            .resource_mut::<ShipsRuntime>()
            .show(ShipJobFilterType::All, None);
        let lighter = staged(world, HOME_WORKER_IDS[1]).expect("the Home Lighter is up");
        world.resource_mut::<ShipsRuntime>().picked = Some(ShipKeyType::Ship(lighter));
        station_void::open_pane(world, InterfacePaneType::Ships);
    }

    /// Open Ore and click Iron ore: the books keep Iron ore and the run cuts
    /// at the nearer metal rock. Shot as `{shot}`.
    fn pick_iron(
        script: AutopilotPlugin<GameStates>,
        when_picked: &'static str,
        shot: &'static str,
    ) -> AutopilotPlugin<GameStates> {
        let iron_row = option("Iron ore");
        let script = forget(script)
            .click_named(
                &format!("miner ore sandbox: open Ore {when_picked}"),
                SHIPS_ORE,
                ui_node_present(iron_row.clone()),
                BEAT_SECS,
            )
            .click_named(
                &format!("miner ore sandbox: pick Iron ore {when_picked}"),
                &iron_row,
                when(|world| mines(world, IRON_NEAR, &iron())),
                BEAT_SECS,
            )
            .step(format!("miner ore sandbox: settle Iron ore {when_picked}"))
            .until(frames(SETTLE_FRAMES))
            .add()
            .step(format!("miner ore sandbox: check Iron ore {when_picked}"))
            .on_enter(move |world: &mut World| {
                assert_eq!(
                    world.resource::<Heard>().orders,
                    [ore_order(iron())],
                    "miner_ore_sandbox: the Iron ore pick raises one order"
                );
                assert_ore_select(world, &ORES, 2);
                info!(
                    "miner_ore_sandbox: PASS Iron ore {when_picked}: the books on Iron ore, the \
                     run at the nearer metal rock, past the carbon one"
                );
            })
            .until(frames(1))
            .add();
        shoot_in_themes(script, shot)
    }

    /// A click on the lit Mine of the Iron ore miner: it lands, raises no
    /// order and keeps Iron ore and the run.
    fn lit_mine_round(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let mine = format!("{SHIPS_WORKER_JOB_PREFIX}Mine");
        let heard = mine.clone();
        let want = mine.clone();
        let script = forget(script)
            .click_named(
                "miner ore sandbox: click the lit Mine",
                &mine,
                when(move |world| world.resource::<Heard>().activated.contains(&heard)),
                BEAT_SECS,
            )
            .step("miner ore sandbox: settle the lit Mine")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("miner ore sandbox: check the lit Mine")
            .on_enter(move |world: &mut World| {
                assert_eq!(
                    world.resource::<Heard>().activated,
                    [want.clone()],
                    "miner_ore_sandbox: one click, on the lit Mine"
                );
                assert_eq!(
                    world.resource::<Heard>().orders,
                    [],
                    "miner_ore_sandbox: the lit Mine raises no order"
                );
                assert!(
                    mines(world, IRON_NEAR, &iron()),
                    "miner_ore_sandbox: the lit Mine keeps Iron ore and the run, run {:?}, books \
                     {:?}",
                    lighter_run(world),
                    lighter_ore(world)
                );
                assert!(lit(world, "Mine"), "miner_ore_sandbox: Mine stays lit");
                assert_ore_select(world, &ORES, 2);
                info!(
                    "miner_ore_sandbox: PASS a click on the lit Mine raises no order and keeps \
                     Iron ore at the nearer metal rock"
                );
            })
            .until(frames(1))
            .add();
        shoot_in_themes(script, "mineore-lit")
    }

    /// Job Idle on the Iron ore miner, then Job Mine again: Idle shows no
    /// Ore row with Iron ore on the books, and one click on Mine goes back to
    /// Nearest, each state shot as `mineore-idle` and `mineore-mine`.
    fn idle_mine_round(script: AutopilotPlugin<GameStates>) -> AutopilotPlugin<GameStates> {
        let (idle, mine) = (
            format!("{SHIPS_WORKER_JOB_PREFIX}Idle"),
            format!("{SHIPS_WORKER_JOB_PREFIX}Mine"),
        );
        let script = script
            .click_named(
                "miner ore sandbox: Job Idle",
                &idle,
                when(|world| lighter_run(world) == Some(WorkerRunType::Idle)),
                BEAT_SECS,
            )
            .step("miner ore sandbox: settle Idle")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("miner ore sandbox: check Idle")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    lighter_ore(world),
                    Some(iron()),
                    "miner_ore_sandbox: the books keep Iron ore on Idle"
                );
                assert!(
                    lit(world, "Idle") && !up(world, SHIPS_ORE),
                    "miner_ore_sandbox: no Ore row shows on Idle"
                );
                assert!(
                    staged(world, IRON_NEAR).is_some(),
                    "miner_ore_sandbox: Iron ore is in reach"
                );
                let row = texts_under(world, &format!("{SHIPS_ROW_PREFIX}Home Lighter"));
                info!(
                    "miner_ore_sandbox: PASS Idle keeps Iron ore on the books with no Ore row; \
                     row {row:?}"
                );
            })
            .until(frames(1))
            .add();
        let script = forget(shoot_in_themes(script, "mineore-idle"))
            .click_named(
                "miner ore sandbox: Job Mine from Idle",
                &mine,
                when(|world| mines(world, CARBON_ROCK, &MineOreType::Nearest)),
                BEAT_SECS,
            )
            .step("miner ore sandbox: settle Mine from Idle")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("miner ore sandbox: check Mine from Idle")
            .on_enter(|world: &mut World| {
                assert_mine_on_nearest(world, "Idle with Iron ore", &ORES)
            })
            .until(frames(1))
            .add();
        shoot_in_themes(script, "mineore-mine")
    }

    /// The smoke walk. Inert unless `NOVA_AUTOPILOT` is set.
    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let mine = format!("{SHIPS_WORKER_JOB_PREFIX}Mine");
        let script = AutopilotPlugin::<GameStates>::new()
            .step("miner ore sandbox: load the void, dock and land the rocks")
            .enter(GameStates::Loading)
            .until(when(|world| {
                world
                    .get_resource::<Staging>()
                    .is_some_and(|staging| staging.docked)
                    && world
                        .get_resource::<RockStaging>()
                        .is_some_and(|rocks| rocks.landed)
            }))
            .diagnose(|world| format!("{:?}", world.get_resource::<Staging>()))
            .deadline(LOAD_SECS)
            .add()
            .step("miner ore sandbox: pick the Home Lighter")
            .on_enter(pick_the_lighter)
            .until(ui_node_present(mine.clone()))
            .deadline(BEAT_SECS)
            .add()
            .step("miner ore sandbox: settle the Lighter")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("miner ore sandbox: no Ore row on Patrol")
            .on_enter(|world: &mut World| {
                assert_eq!(
                    lighter_run(world),
                    Some(WorkerRunType::Patrol),
                    "miner_ore_sandbox: the Home Lighter starts on Patrol"
                );
                assert!(
                    !up(world, SHIPS_ORE),
                    "miner_ore_sandbox: no Ore row shows off Mine"
                );
                info!("miner_ore_sandbox: PASS no Ore row shows on Patrol");
            })
            .until(frames(1))
            .add();
        let script = forget(script)
            .click_named(
                "miner ore sandbox: Job Mine",
                &mine,
                when(|world| mines(world, CARBON_ROCK, &MineOreType::Nearest)),
                BEAT_SECS,
            )
            .step("miner ore sandbox: the Ore row shows")
            .until(ui_node_present(SHIPS_ORE))
            .deadline(BEAT_SECS)
            .add()
            .step("miner ore sandbox: settle Mine")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("miner ore sandbox: check Nearest")
            .on_enter(|world: &mut World| assert_mine_on_nearest(world, "Patrol", &ORES))
            .until(frames(1))
            .add();
        let script = pick_iron(shoot_open(script), "first", "mineore-picked");
        let script = idle_mine_round(lit_mine_round(script));
        let script = pick_iron(script, "again", "mineore-again");
        let script = script
            .step("miner ore sandbox: close the interface")
            .on_enter(|world: &mut World| {
                world
                    .resource_mut::<NextState<PauseStates>>()
                    .set(PauseStates::Unpaused);
            })
            .until(when(|world| {
                !station_void::interface_up(world.get_resource::<State<PauseStates>>())
            }))
            .deadline(BEAT_SECS)
            .add()
            .step("miner ore sandbox: the near metal rock goes")
            .on_enter(|world: &mut World| remove_rock(world, IRON_NEAR))
            .until(when(|world| mines(world, IRON_FAR, &iron())))
            .diagnose(|world| format!("the Home Lighter flies {:?}", lighter_run(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("miner ore sandbox: check the far metal rock")
            .on_enter(|_: &mut World| {
                info!("miner_ore_sandbox: PASS a gone rock moves the run to the next metal rock");
            })
            .until(frames(1))
            .add()
            .step("miner ore sandbox: the far metal rock goes")
            .on_enter(|world: &mut World| remove_rock(world, IRON_FAR))
            .until(when(|world| {
                lighter_run(world) == Some(WorkerRunType::Idle)
            }))
            .diagnose(|world| format!("the Home Lighter flies {:?}", lighter_run(world)))
            .deadline(BEAT_SECS)
            .add()
            .step("miner ore sandbox: check Idle")
            .on_enter(|world: &mut World| {
                let carbon = staged(world, CARBON_ROCK).is_some();
                let ice = staged(world, ICE_ROCK).is_some();
                assert!(
                    carbon && ice,
                    "miner_ore_sandbox: the carbon and ice rocks still stand"
                );
                let books = ships_stations_void::books(world, HOME_ID).expect("HOME's books");
                assert!(
                    books.workers.contains_key(&body_id(HOME_WORKER_IDS[1])),
                    "miner_ore_sandbox: the Lighter stays on HOME's books"
                );
                assert_eq!(
                    lighter_ore(world),
                    Some(iron()),
                    "miner_ore_sandbox: the books keep Iron ore with no metal rock left"
                );
                info!(
                    "miner_ore_sandbox: PASS with no metal rock left the run turns Idle, past \
                     the carbon and ice rocks"
                );
            })
            .until(frames(1))
            .add()
            .step("miner ore sandbox: open the Lighter again")
            .on_enter(pick_the_lighter)
            .until(ui_node_present(mine.clone()))
            .deadline(BEAT_SECS)
            .add()
            .step("miner ore sandbox: settle the Idle Lighter")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("miner ore sandbox: check Idle with no metal rock")
            .on_enter(|world: &mut World| {
                let mine = format!("{SHIPS_WORKER_JOB_PREFIX}Mine");
                let button = ui_entity(world, &mine).expect("the Job Mine option is up");
                assert!(
                    !world
                        .entity(button)
                        .contains::<bevy::ui::InteractionDisabled>(),
                    "miner_ore_sandbox: Mine is on while a rock of any ore is in reach"
                );
                assert!(
                    lit(world, "Idle") && !up(world, SHIPS_ORE),
                    "miner_ore_sandbox: no Ore row shows on Idle"
                );
                assert_eq!(
                    (lighter_run(world), lighter_ore(world)),
                    (Some(WorkerRunType::Idle), Some(iron())),
                    "miner_ore_sandbox: the Lighter is Idle with Iron ore on the books"
                );
                assert_no_choose_ore(world);
                info!(
                    "miner_ore_sandbox: PASS no metal rock left: the Job is Idle with no Ore row \
                     and Mine is on"
                );
            })
            .until(frames(1))
            .add();
        let script = forget(shoot_in_themes(script, "mineore-gone"))
            .click_named(
                "miner ore sandbox: Job Mine with no metal rock",
                &mine,
                when(|world| mines(world, CARBON_ROCK, &MineOreType::Nearest)),
                BEAT_SECS,
            )
            .step("miner ore sandbox: settle the last Mine")
            .until(frames(SETTLE_FRAMES))
            .add()
            .step("miner ore sandbox: check the last Mine")
            .on_enter(|world: &mut World| {
                assert_mine_on_nearest(world, "Idle with no metal rock", &ORES_WITHOUT_METAL);
            })
            .until(frames(1))
            .add();
        shoot_in_themes(script, "mineore-nearest")
    }
}
