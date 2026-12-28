//! loot_kill_sandbox: a beaten raider leaves a few canisters close together,
//! and a section shot off it leaves none.
//!
//! The player flies a small two-section ship with no cargo intake, so no
//! canister is pulled away. A parked Neutral `raider`, its hold full of
//! iron ore, stands 150 m ahead. Neutral, it never fires on the player, and
//! its 10 m engage range keeps it from closing.
//!
//! What to try:
//!
//! 1. press `1`: the raider loses its outermost section and drops nothing;
//!    the section's parts wait in the raider's salvage pool;
//! 2. press `2`: every section dies and the raider is destroyed. Its hold,
//!    its pool and every section's parts leave in one drop of at most three
//!    canisters, born one after another off the dead root. The raider was
//!    never neutralized, so the kill has the ship's whole budget of three.
//!
//! ```text
//! nix develop --command cargo run --example loot_kill_sandbox --features debug
//! ```
//!
//! The diagnostics (`F3`) show the raider's sections, hold and pool, and the
//! canisters in flight and waiting.
//!
//! Under `NOVA_AUTOPILOT=1` a smoke walk presses `1`, checks that no
//! canister or drop exists 60 frames later and that the pool holds the
//! section's parts, presses `2`, waits for every canister to leave its drop,
//! and checks that there are one to three canisters holding exactly the
//! hold, the pool and every remaining section's parts. Then it holds the
//! clock, poses the camera on the canisters, and with `NOVA_CAPTURE=1` shoots
//! `loot-kill-{phosphor,hardware}.png`. Unset, no walk and no deadline run.

use std::collections::BTreeMap;

use bevy::prelude::*;
use clap::Parser;
use diagnostics::DiagnosticsPanel;
use nova_probe::fixtures::{self, prelude::*};
use nova_protocol::{nova_debug::diagnostics, prelude::*};

#[derive(Parser)]
#[command(name = "loot_kill_sandbox")]
#[command(version = "1.0.0")]
#[command(
    about = "A destroyed raider leaves at most three canisters; a lost section leaves none",
    long_about = None
)]
struct Cli;

/// Scenario id of the player ship.
const PLAYER_ID: &str = "loot_kill_player";
/// Scenario id of the raider.
const RAIDER_ID: &str = "loot_kill_raider";
/// The catalog design the raider flies.
const RAIDER_DESIGN: &str = "base/raider";
/// How far ahead of the player the raider stands, in meters.
const RAIDER_STANDOFF_M: f32 = 150.0;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(sandbox_plugin).build();
    app.add_plugins(diagnostics::DiagnosticsHintPlugin::new(
        "press 1 to shoot a section off the raider, 2 to destroy it",
    ));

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

fn sandbox_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), load_the_sandbox);
    // A void scene has no session, so the loader gives it no rules and a
    // destroyed ship would drop no cargo. This one takes the rules of the open
    // world.
    app.add_systems(
        Update,
        (|nova: Res<GameNovaWorld>, mut rules: ResMut<ActiveEngineRules>| {
            *rules = nova.rules_for("", true);
        })
        .run_if(resource_exists::<GameNovaWorld>.and_then(resource_added::<ActiveEngineRules>)),
    );
    app.add_systems(
        Update,
        (read_the_keys, draw_the_panel)
            .chain()
            .run_if(in_state(GameStates::Playing)),
    );
}

fn load_the_sandbox(world: &mut World) {
    let scenario = sandbox(world);
    world.trigger(LoadScenario::strict(scenario));
}

/// The raider: the catalog design, parked and Neutral, its hold full of iron
/// ore. An Enemy one shoots the player down from 150 m.
fn raider(world: &World) -> SpaceshipConfig {
    let items = world.resource::<GameItems>();
    let ore = items.design(&ItemDesignId::from("base/IronOre"));
    let design = ShipDesignSource::prototype(RAIDER_DESIGN);
    let (hull, _) = resolve_ship_design(
        &design,
        world.resource::<GameShipDesigns>(),
        world.resource::<GameSections>(),
    );
    SpaceshipConfig {
        design,
        controller: SpaceshipController::AI(AIControllerConfig {
            engage_range: Some(Meters(10.0)),
            ..default()
        }),
        allegiance: Some(Allegiance::Neutral),
        inventory: ShipInventoryStock::new([(
            ore.id.clone(),
            hull.cargo_capacity_g() / ore.mass_g,
        )]),
        ..default()
    }
}

fn object(id: &str, name: &str, position: Meters3, ship: SpaceshipConfig) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: id.to_string(),
            name: name.to_string(),
            position,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(ship),
    }
}

fn sandbox(world: &World) -> ScenarioConfig {
    let player = fixtures::ship(
        world.resource::<GameSections>(),
        SpaceshipController::Player(PlayerControllerConfig::default()),
        &[
            SectionSpec::new(
                "loot_kill_computer",
                "base/basic_controller_section",
                Vec3::ZERO,
            ),
            SectionSpec::new(
                "loot_kill_hull",
                "base/reinforced_hull_section",
                Vec3::new(0.0, 0.0, 1.0),
            ),
        ],
    );
    let objects = vec![
        object(PLAYER_ID, "Player", Meters3::ZERO, player),
        object(
            RAIDER_ID,
            "Raider",
            Meters3::new(0.0, 0.0, -RAIDER_STANDOFF_M),
            raider(world),
        ),
    ];
    ScenarioConfig {
        description: "A parked laden raider ahead of a player with no intake".to_string(),
        events: fixtures::spawn_on_start(
            [
                objects,
                ThreePointRig::around("loot kill", Meters3::ZERO, 20.0).objects(),
            ]
            .concat(),
        ),
        ..ScenarioConfig::new(
            "loot_kill_sandbox".to_string(),
            "Loot Kill Sandbox".to_string(),
            world.resource::<GameAssets>().cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// The ship root carrying scenario id `id`.
fn ship_by_id(world: &World, id: &str) -> Option<Entity> {
    world
        .try_query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>()
        .and_then(|mut query| {
            query
                .iter(world)
                .find(|(_, live)| live.0 == id)
                .map(|(entity, _)| entity)
        })
}

/// The raider's live sections.
fn raider_sections(world: &World) -> Vec<Entity> {
    let Some(raider) = ship_by_id(world, RAIDER_ID) else {
        return Vec::new();
    };
    world
        .get::<Children>(raider)
        .map_or(Vec::new(), |children| {
            children
                .iter()
                .filter(|child| world.get::<SectionMarker>(*child).is_some())
                .collect()
        })
}

fn kill(world: &mut World, section: Entity) {
    world.trigger(HealthApplyDamage {
        entity: section,
        source: None,
        amount: 1e6,
    });
}

/// Shoot off the raider section farthest from its root, a leaf that takes
/// no other section with it.
fn shoot_one_section(world: &mut World) {
    let section = raider_sections(world).into_iter().max_by(|a, b| {
        let reach = |section: &Entity| {
            world
                .get::<Transform>(*section)
                .map_or(0.0, |transform| transform.translation.length())
        };
        reach(a).total_cmp(&reach(b))
    });
    if let Some(section) = section {
        kill(world, section);
        info!("loot kill sandbox: shot off {section:?}");
    }
}

/// Kill every section the raider has left.
fn destroy_the_raider(world: &mut World) {
    for section in raider_sections(world) {
        kill(world, section);
    }
    info!("loot kill sandbox: every raider section hit");
}

/// `1` shoots one section off; `2` destroys the raider.
fn read_the_keys(world: &mut World) {
    let keys = world.resource::<ButtonInput<KeyCode>>();
    let (one, two) = (
        keys.just_pressed(KeyCode::Digit1),
        keys.just_pressed(KeyCode::Digit2),
    );
    if one {
        shoot_one_section(world);
    }
    if two {
        destroy_the_raider(world);
    }
}

/// Every item the canisters in flight hold, summed.
fn canister_items(world: &mut World) -> BTreeMap<ItemDesignId, u32> {
    let mut total = BTreeMap::new();
    for canister in world.query::<&CargoCanister>().iter(world) {
        for (item, count) in canister.stacks() {
            *total.entry(item.clone()).or_default() += count;
        }
    }
    total
}

fn count(stacks: &BTreeMap<ItemDesignId, u32>) -> u32 {
    stacks.values().sum()
}

/// The panel: the raider's sections, hold and pool, and the canisters.
fn draw_the_panel(world: &mut World) {
    let raider = ship_by_id(world, RAIDER_ID);
    let sections = raider_sections(world).len();
    let held = raider
        .and_then(|raider| world.get::<ShipInventory>(raider))
        .map_or(0, |hold| hold.stacks().map(|(_, count)| count).sum::<u32>());
    let pooled = raider
        .and_then(|raider| world.get::<ShipSalvage>(raider))
        .map_or(0, |pool| pool.stacks().map(|(_, count)| count).sum::<u32>());
    let canisters = world
        .query_filtered::<(), With<CargoCanister>>()
        .iter(world)
        .count();
    let drops = world
        .query_filtered::<(), With<MinedOreDrop>>()
        .iter(world)
        .count();
    let mut panel = world.resource_mut::<DiagnosticsPanel>();
    panel.hint("1", "shoot a section off the raider");
    panel.hint("2", "destroy the raider");
    panel.line(match raider {
        Some(_) => format!("raider: {sections} sections, hold {held} items, pool {pooled} items"),
        None => "raider: destroyed".to_string(),
    });
    panel.line(format!(
        "canisters in flight: {canisters}, drops waiting: {drops}"
    ));
}

mod smoke {
    use std::{collections::BTreeMap, sync::Arc};

    use bevy::prelude::*;
    use nova_protocol::{
        nova_debug::harness::{pose_camera, shoot, AutopilotPlugin, Predicate},
        prelude::*,
    };
    use nova_ui::theme::{ActiveUiTheme, SelectedUiTheme};

    use super::{
        canister_items, count, destroy_the_raider, raider_sections, ship_by_id, shoot_one_section,
        PLAYER_ID, RAIDER_ID,
    };

    /// Real seconds the load may take on lavapipe.
    const LOAD_DEADLINE: f32 = 600.0;
    /// Real seconds a beat or a shot may take on lavapipe.
    const BEAT_DEADLINE: f32 = 300.0;
    /// Frames a lost section gets to drop something, if it wrongly would.
    const QUIET_FRAMES: u32 = 60;
    /// Frames the scene gets to settle before a shot.
    const SETTLE_FRAMES: u32 = 6;
    /// Frames a theme switch gets to re-tint.
    const THEME_FRAMES: u32 = 4;
    /// The themes the kill is shot on, by id and file tag.
    const THEMES: [(&str, &str); 2] = [
        (nova_ui::theme::PHOSPHOR_THEME_ID, "phosphor"),
        (nova_ui::theme::HARDWARE_THEME_ID, "hardware"),
    ];

    /// Every item the kill must drop: the hold, the pool and each remaining
    /// section's parts share, read the frame `2` was pressed.
    #[derive(Resource, Clone)]
    struct Owed(BTreeMap<ItemDesignId, u32>);

    fn when(check: impl Fn(&World) -> bool + Send + Sync + 'static) -> Arc<Predicate> {
        Arc::new(check)
    }

    fn cast_staged(world: &World) -> bool {
        ship_by_id(world, PLAYER_ID).is_some() && !raider_sections(world).is_empty()
    }

    fn cargo_bodies(world: &mut World) -> (usize, usize) {
        let canisters = world
            .query_filtered::<(), With<CargoCanister>>()
            .iter(world)
            .count();
        let drops = world
            .query_filtered::<(), With<MinedOreDrop>>()
            .iter(world)
            .count();
        (canisters, drops)
    }

    /// The lost section left no canister and no drop; its parts are in the
    /// raider's pool.
    fn assert_nothing_dropped(world: &mut World) {
        let raider = ship_by_id(world, RAIDER_ID).expect("loot_kill_sandbox: the raider lives");
        assert!(
            world.get::<NeutralizedMarker>(raider).is_none(),
            "loot_kill_sandbox: one lost section neutralized the raider; pick another"
        );
        let (canisters, drops) = cargo_bodies(world);
        let pooled: u32 = world
            .get::<ShipSalvage>(raider)
            .expect("a ship root carries its pool")
            .stacks()
            .map(|(_, count)| count)
            .sum();
        assert_eq!(
            (canisters, drops),
            (0, 0),
            "loot_kill_sandbox: a lost section dropped cargo"
        );
        assert!(
            pooled > 0,
            "loot_kill_sandbox: the lost section's parts never pooled"
        );
        nova_probe::probe_marker(
            world,
            "outcome: a lost section drops no canister and pools its parts",
            serde_json::json!({ "canisters": canisters, "drops": drops, "pooled": pooled }),
        );
        info!("loot kill sandbox: PASS one section lost, 0 canisters, {pooled} items pooled");
    }

    /// Note what the kill owes, then kill.
    fn press_two(world: &mut World) {
        let raider = ship_by_id(world, RAIDER_ID).expect("loot_kill_sandbox: the raider lives");
        let mut owed: BTreeMap<ItemDesignId, u32> = BTreeMap::new();
        let hold = world.get::<ShipInventory>(raider).expect("a hold");
        let pool = world.get::<ShipSalvage>(raider).expect("a pool");
        for (item, count) in hold.stacks().chain(pool.stacks()) {
            *owed.entry(item.clone()).or_default() += count;
        }
        for section in raider_sections(world) {
            let SectionBuildConfig(config) = world
                .get::<SectionBuildConfig>(section)
                .expect("loot_kill_sandbox: a catalog section has a recipe");
            let base = &config.base;
            let Some(recipe) = world.resource::<GameRecipes>().section_recipe(&base.id) else {
                continue;
            };
            let yield_ = base.strip_yield.unwrap_or_else(|| {
                world.resource::<GameSalvageConsts>().0.default_strip_yield as f32
            });
            for (item, count) in
                section_strip_parts_at(&recipe.inputs, yield_, base.strip_keep.as_ref(), 1.0)
            {
                *owed.entry(item.clone()).or_default() += count;
            }
        }
        world.insert_resource(Owed(owed));
        destroy_the_raider(world);
    }

    /// The raider is gone and every canister has left its drop.
    fn kill_drained(world: &World) -> bool {
        ship_by_id(world, RAIDER_ID).is_none()
            && world
                .try_query_filtered::<(), With<MinedOreDrop>>()
                .is_some_and(|mut query| query.iter(world).next().is_none())
            && world
                .try_query_filtered::<(), With<CargoCanister>>()
                .is_some_and(|mut query| query.iter(world).next().is_some())
    }

    /// One to three canisters, holding exactly what the kill owed.
    fn assert_the_kill(world: &mut World) {
        let (canisters, _) = cargo_bodies(world);
        let dropped = canister_items(world);
        let Owed(owed) = world.resource::<Owed>().clone();
        assert!(
            (1..=SHIP_DROP_MAX_CANISTERS).contains(&canisters),
            "loot_kill_sandbox: the kill left {canisters} canisters"
        );
        assert_eq!(
            dropped, owed,
            "loot_kill_sandbox: the kill's canisters hold other than the hold, pool and parts"
        );
        nova_probe::probe_marker(
            world,
            "outcome: a kill leaves at most three canisters holding every item",
            serde_json::json!({ "canisters": canisters, "items": count(&dropped) }),
        );
        info!(
            "loot kill sandbox: PASS the kill left {canisters} canisters holding {} items",
            count(&dropped)
        );
    }

    /// Pose the camera 60 m off the canisters' centre, looking at it.
    fn frame_the_canisters(world: &mut World) {
        let at: Vec<Vec3> = world
            .query_filtered::<&GlobalTransform, With<CargoCanister>>()
            .iter(world)
            .map(GlobalTransform::translation)
            .collect();
        let centre = at.iter().sum::<Vec3>() / at.len() as f32;
        let eye = centre + Vec3::new(4.0, 2.0, 5.0);
        pose_camera(
            world,
            Meters3::from_engine(eye),
            Meters3::from_engine(centre),
        );
    }

    fn set_virtual_paused(paused: bool) -> impl Fn(&mut World) + Send + Sync + 'static {
        move |world: &mut World| {
            let mut time = world.resource_mut::<Time<Virtual>>();
            if paused {
                time.pause();
            } else {
                time.unpause();
            }
        }
    }

    pub(super) fn script() -> AutopilotPlugin<GameStates> {
        let mut script = AutopilotPlugin::<GameStates>::new()
            .step("loot kill sandbox: load the cast")
            .enter(GameStates::Loading)
            .until(and(
                and(state_is(GameStates::Playing), player_ship_present()),
                when(cast_staged),
            ))
            .deadline(LOAD_DEADLINE)
            .add()
            .step("loot kill sandbox: shoot one section off")
            .on_enter(shoot_one_section)
            .until(frames(QUIET_FRAMES))
            .add()
            .step("loot kill sandbox: nothing dropped")
            .on_enter(assert_nothing_dropped)
            .add()
            .step("loot kill sandbox: destroy the raider")
            .on_enter(press_two)
            .until(when(kill_drained))
            .deadline(BEAT_DEADLINE)
            .add()
            .step("loot kill sandbox: check the kill")
            .on_enter(assert_the_kill)
            .add()
            .step("loot kill sandbox: hold the clock and frame the canisters")
            .on_enter(|world: &mut World| {
                set_virtual_paused(true)(world);
                frame_the_canisters(world);
            })
            .until(frames(SETTLE_FRAMES))
            .add();
        for (theme, tag) in THEMES {
            let shot = format!("loot-kill-{tag}.png");
            let written = shot.clone();
            script = script
                .step(format!("loot kill sandbox: switch to {tag}"))
                .on_enter(move |world: &mut World| {
                    world.resource_mut::<SelectedUiTheme>().0 = theme.to_string();
                })
                .until(when(move |world| {
                    world.resource::<ActiveUiTheme>().id() == theme
                }))
                .deadline(BEAT_DEADLINE)
                .add()
                .step(format!("loot kill sandbox: settle {tag}"))
                .until(frames(THEME_FRAMES))
                .add()
                .step(format!("loot kill sandbox: shoot {shot}"))
                .on_enter(move |world: &mut World| shoot(world, &shot))
                .until(shot_written(written))
                .deadline(BEAT_DEADLINE)
                .add();
        }
        script
            .step("loot kill sandbox: back to the default theme")
            .on_enter(|world: &mut World| {
                *world.resource_mut::<SelectedUiTheme>() = SelectedUiTheme::default();
            })
            .until(frames(THEME_FRAMES))
            .add()
    }
}
