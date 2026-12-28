//! A pure `.nova` chapter played against live, headless ECS entities.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
    time::Duration,
};

use avian3d::prelude::{Gravity, PhysicsPlugins};
use bevy::{prelude::*, time::TimeUpdateStrategy};
use bevy_rand::prelude::{EntropyPlugin, WyRand};
use nova_assets::{prelude::NOVA_WORLD_ISSUES_KEY, test_support as fixture};
use nova_events::{
    prelude::{CommandsGameEventExt, EntityId, GameEventsPlugin, GeneratedBodyId},
    OnHullDamageEvent, OnHullDamageEventInfo,
};
use nova_gameplay::{
    integrity::NovaIntegrityPlugin, prelude::*, transform::prelude::SmoothLookRotationPlugin,
};
use nova_scenario::{
    prelude::*,
    test_support::{
        open_scenario_run, record_spent_handlers, register_bridged_events, settle_spawns,
    },
};
use nova_ship::{flight::prelude::*, prelude::*};

const SCENARIO: &str = "frontier/belt_convoy";
const BASE: &str = r#"
section base/miner {
  name = "Mining Beam"
  description = "Cuts solid rock."
  integrity = 70
  density = 1
  collider = cuboid(1, 1, 1)
  link_points = [
    socket(id = "positive_x", pos = (0.5, 0, 0), normal = (1, 0, 0)),
    socket(id = "negative_x", pos = (-0.5, 0, 0), normal = (-1, 0, 0)),
    socket(id = "positive_y", pos = (0, 0.5, 0), normal = (0, 1, 0)),
    socket(id = "negative_y", pos = (0, -0.5, 0), normal = (0, -1, 0)),
    socket(id = "positive_z", pos = (0, 0, 0.5), normal = (0, 0, 1)),
  ]
  kind = mining(range_m = 180, pulse_interval = 0.5s, carve_radius_cells = 1.5)
}
asteroid base/metal_asteroid {
  kind = metal
}
cargo base/metal_asteroid_drop {
  items = [{ item = base/iron_ore, qty = 4..6 }]
}
world {
  on OnAsteroidMined {
    filter asteroid(id = base/metal_asteroid)
    spawn_canister(cargo = base/metal_asteroid_drop)
  }
}
cargo base/foundry_cargo {
  credits = 15000..25000
  items = [
    { item = base/iron_ore, qty = 12..24 },
    { item = base/iron_plate, qty = 16..24 },
    { item = base/steel, qty = 6..10 },
  ]
}
cargo base/convoy_kit {
  credits = 1500
  items = [
    { item = base/iron_plate, qty = 20 },
    { item = base/carbon, qty = 4 },
    { item = base/repair_kit, qty = 2 },
    { item = base/steel, qty = 2 },
  ]
}
cargo base/raider_hold {
  items = [{ item = base/carbon, qty = 7 }]
}
job base/ore_delivery {
  name = "Ore Delivery"
  kind = delivery
  weight = 10
  items = [base/iron_ore]
  qty = 4..6
  reward_cr = round(qty * item_ask_cr * 1.35)
}
job base/raid {
  name = "Raider stopped"
  kind = raid_ships
  weight = 0
  reward_cr = count * 500
}
world {
  on OnDamage once base/raider_collapse {
    filter entity(id = "raider"), expr(hp_fraction < 0.5)
    narrative_cue(text = "Raider hull failing.")
    destroy_ship(id = "raider")
    narrative_cue(text = "Raider breaking up.")
  }
  on OnDestroyed {
    filter entity(type = ship)
    spawn_canister(cargo = entity.cargo)
  }
  on OnNeutralized {
    filter entity(id = "raider")
    objective(id = "board_raider", text = "Board the disarmed raider.")
  }
  on OnDestroyed {
    filter entity(id = "raider")
    objective_complete(id = "board_raider")
  }
  on OnItemUsed {
    filter item(id = base/repair_kit)
    narrative_cue(text = "Kit used.")
  }
  on OnItemUsed once base/first_kit_used {
    filter item(id = base/repair_kit)
    narrative_cue(text = "First kit used.")
  }
  on OnAsteroidMined {
    filter asteroid(id = base/metal_asteroid)
    narrative_cue(text = "Rock cut.")
  }
  on OnAsteroidMined once base/first_rock_cut {
    filter asteroid(id = base/metal_asteroid)
    narrative_cue(text = "First rock cut.")
  }
}
"#;
const FRONTIER: &str = r#"
ship frontier/mining_courier {
  name = "Belt Courier"
  sections = [
    { id = "bridge", section = base/controller, pos = (0, 0, 0) },
    { id = "hold", section = base/hull, pos = (0, 0, 1) },
    { id = "beam", section = base/miner, pos = (0, 0, -1) },
    { id = "scoop", section = base/intake, pos = (-1, 0, 0) },
    { id = "drive", section = frontier/ion_thruster, pos = (1.05, 0, 0), rot = (0, 0, 90) },
  ]
}
start_role frontier/convoy_guard {
  name = "Convoy Guard"
  icon = star
  difficulty = 1
  description = "Protect the foundry."
  lore = "Escort the belt convoy."
  ship = frontier/mining_courier
  style = base/industrial
  cargo = base/convoy_kit
  goal {
    title = "Clear the Belt"
    steps = [raid = 1 x base/raid]
  }
}
scenario frontier/belt_convoy {
  name = "Belt Convoy"
  description = "Protect the foundry and mine the belt."
  role = chapter
  cubemap = "skyboxes/belt.ktx2"
  world = generated(seed = none, bounds = none, extent = unbounded, interface = [map, sectors, hull, inventory, comms])
  on OnStart once start {
    spawn_ship(id = "player", ship = frontier/mining_courier, style = base/industrial, cargo = base/convoy_kit, controller = player, pos = (0, 0, 0))
    spawn_ship(id = "raider", ship = base/courier, style = base/industrial, cargo = base/raider_hold, controller = ai(engage_delay = 6s), pos = (600, 150, -3200))
    spawn_station(id = "foundry", station = base/outpost, style = base/industrial, cargo = base/foundry_cargo, pos = (0, 0, -2400))
    spawn_asteroid(id = "iron_rock", asteroid = base/metal_asteroid, radius_m = 30, pos = (0, 0, -85))
  }
  on OnResume once reenter {
    spawn_ship(id = "player", ship = frontier/mining_courier, style = base/industrial, controller = player, pos = (0, 0, 0))
  }
}
"#;

fn replace(root: &Path, path: &str, change: impl FnOnce(String) -> String) {
    let source = fs::read_to_string(root.join(path)).unwrap();
    fixture::write_asset(root, path, &change(source));
}

/// Load the chapter and open its run: fresh, or resumed from `resumed`.
fn load(resumed: Option<SavedScenario>) -> (tempfile::TempDir, App) {
    let dir = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    let root = dir.path();
    fixture::write_base_and_frontier(root);
    replace(root, "base/world.nova", |s| s + BASE);
    fixture::add_base_art(
        root,
        &(fixture::mining_art("base/miner") + &fixture::asteroid_art("base/metal_asteroid")),
    );
    replace(root, "base/research.nova", |s| {
        s.replace(
            "unlock_recipe(base/steel),",
            "unlock_recipe(base/steel), mod_stat(storage_cap, 15%), salvage_recovery(25%),",
        ) + r#"
research base/lab_speed {
  name = "Lab Speed"
  description = "Repeatable research speed tuning."
  needs = [base/metallurgy]
  repeats = true
  repeat_scale = 1.0 + 0.5 * level
  cost {
    2 x base/iron_plate duration 5s
  }
  effects = [
    approach_stat(research_time, 20%),
  ]
}
"#
    });
    replace(root, "mods/frontier/frontier.nova", |s| {
        s.replace(
            "item = frontier/ion_core\n  health",
            "item = base/steel\n  health",
        ) + FRONTIER
    });
    replace(root, "mods/frontier/section_art.content.ron", |s| {
        s.replacen(
            "[",
            &format!(
                "[{}",
                fixture::ship_art("frontier/mining_courier").replace("self://", "dep://base/")
            ),
            1,
        )
    });
    let mut app = fixture::load_catalog_and_merge(root, &["base", "frontier"]);
    let world = app.world();
    let issues = world.resource::<ContentIssues>();
    for id in [
        NOVA_WORLD_ISSUES_KEY,
        SCENARIO,
        "frontier/convoy_guard",
        "frontier/mining_courier",
    ] {
        assert!(
            issues.errors(id).is_empty(),
            "{id}: {:?}",
            issues.errors(id)
        );
    }
    let globals = &world.resource::<GlobalEventHandlers>().0;
    assert_eq!(
        globals
            .iter()
            .map(|global| global.config.name)
            .collect::<Vec<_>>(),
        [
            EventConfig::OnDamage,
            EventConfig::OnNeutralized,
            EventConfig::OnDestroyed,
            EventConfig::OnItemUsed,
            EventConfig::OnItemUsed,
            EventConfig::OnMined,
            EventConfig::OnMined,
        ],
        "only the dispatched global handlers reach the scenario dispatcher"
    );
    let damage = &globals[0].config;
    assert_eq!(damage.once, Some("base/raider_collapse".into()));
    assert!(
        matches!(
            damage.actions.as_slice(),
            [
                EventActionConfig::NarrativeCue(NarrativeCueActionConfig { text: failing, .. }),
                EventActionConfig::DestroyShip(DestroyShipActionConfig { id }),
                EventActionConfig::NarrativeCue(NarrativeCueActionConfig { text: breaking, .. }),
            ] if failing == "Raider hull failing." && id == "raider" && breaking == "Raider breaking up."
        ),
        "the dispatched OnDamage keeps its authored action order: {:?}",
        damage.actions
    );
    let scenario = world.resource::<GameScenarios>().0[SCENARIO].clone();
    app.add_plugins((
        TransformPlugin,
        bevy::mesh::MeshPlugin,
        PhysicsPlugins::default(),
        NovaIntegrityPlugin,
        SmoothLookRotationPlugin,
        PDControllerPlugin,
        SpaceshipSectionPlugin { render: false },
        SpaceshipPlugin,
        NovaFlightPlugin,
    ));
    app.add_plugins((
        AsteroidPlugin { render: false },
        AsteroidCarvePlugin,
        MiningPlugin { render: false },
        WreckCargoPlugin,
        GameEventsPlugin::<NovaEventWorld>::default(),
        EntropyPlugin::<WyRand>::with_seed(42u64.to_ne_bytes()),
    ));
    app.init_asset::<StandardMaterial>();
    app.init_asset::<AudioSource>();
    app.init_resource::<CargoCanisterIdAllocator>();
    app.init_resource::<GameObjectives>();
    app.init_resource::<PlayerResearch>();
    app.init_resource::<GeneratedMarks>();
    record_spent_handlers(&mut app);
    register_bridged_events(&mut app);
    app.insert_resource(Gravity(Vec3::ZERO));
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_millis(
        50,
    )));
    app.finish();
    app.cleanup();
    open_scenario_run(&mut app, &scenario, resumed);
    settle_spawns(&mut app);
    (dir, app)
}

fn entity(world: &mut World, id: &str) -> Entity {
    let mut query = world.query::<(Entity, &EntityId)>();
    let matches: Vec<_> = query
        .iter(world)
        .filter_map(|(e, key)| (key.0 == id).then_some(e))
        .collect();
    assert_eq!(matches.len(), 1, "live entity {id}");
    matches[0]
}

fn count(world: &World, body: Entity, item: &str) -> u32 {
    world
        .get::<ShipInventory>(body)
        .unwrap()
        .count(&item.into())
}

fn credits(world: &World, body: Entity) -> u32 {
    world.get::<ShipCredits>(body).unwrap().0
}

fn damage(world: &mut World, body: Entity, amount: f32, source: Option<Entity>) {
    world.trigger(HealthApplyDamage {
        entity: body,
        amount,
        source,
    });
}

fn canister_count(world: &mut World, item: &str) -> u32 {
    let item = ItemDesignId::from(item);
    let mut canisters = world.query::<&CargoCanister>();
    canisters
        .iter(world)
        .flat_map(CargoCanister::stacks)
        .filter_map(|(id, count)| (*id == item).then_some(count))
        .sum()
}

fn tick_until(app: &mut App, label: &str, mut reached: impl FnMut(&mut World) -> bool) {
    let deadline = std::time::Instant::now() + Duration::from_secs(15);
    while !reached(app.world_mut()) {
        assert!(std::time::Instant::now() < deadline, "{label}");
        app.update();
        std::thread::yield_now();
    }
}

#[test]
fn a_session_seeded_nova_world_plays_on_live_entities() {
    let (_assets, mut app) = load(None);
    let world = app.world_mut();
    let player = entity(world, "player");
    let raider = entity(world, "raider");
    let station = entity(world, "foundry");
    let rock = entity(world, "iron_rock");
    let beam = entity(world, "beam");
    let drive = entity(world, "drive");
    let hull = world
        .get::<Children>(player)
        .unwrap()
        .iter()
        .find(|child| {
            world
                .get::<EntityId>(*child)
                .is_some_and(|id| id.0 == "hold")
        })
        .unwrap();
    assert!(world.get::<PlayerSpaceshipMarker>(player).is_some());
    assert!(world.get::<AISpaceshipMarker>(raider).is_some());
    assert!(world.get::<StationMarker>(station).is_some());
    assert_eq!(world.get::<StationKeptPort>(station).unwrap().0, "port");
    // 1 hull section * 100_000 g + 15% StorageCap bonus from base/metallurgy.
    assert_eq!(
        world.get::<StationStorage>(station).unwrap().cap_g(),
        115_000
    );
    assert!(world.get::<GeneratedBodyId>(station).is_none());
    assert!(world.get::<OwnedStationMarker>(station).is_none());
    assert_eq!(
        world.get::<AsteroidDesignId>(rock).unwrap().0,
        "base/metal_asteroid"
    );
    assert!((15_000..=25_000).contains(&credits(world, station)));
    let market = &world.get::<AuthoredStationMarket>(station).unwrap().0;
    assert_eq!(market["base/iron_plate"], 20);
    assert_eq!(market["base/steel"], 8);
    assert!((16..=24).contains(&count(world, station, "base/iron_plate")));

    world.init_resource::<CutPulses>();
    world.add_observer(move |pulse: On<MiningPulse>, mut cut: ResMut<CutPulses>| {
        if pulse.entity == beam {
            if let Ok(corners) = pulse.outcome {
                if corners > 0 {
                    cut.hits += 1;
                    cut.corners += corners;
                }
            }
        }
    });
    world.entity_mut(beam).insert(MiningSectionHeld(true));
    tick_until(&mut app, "the beam did not cut twice", |world| {
        world.resource::<CutPulses>().hits >= 2
    });
    app.world_mut()
        .entity_mut(beam)
        .insert(MiningSectionHeld(false));

    tick_until(
        &mut app,
        "the cut rock did not emit its authored ore",
        |world| {
            let count = canister_count(world, "base/iron_ore");
            let upper = 6 * world.resource::<CutPulses>().corners;
            // A canister can contain several corner rolls. Some cargo can still
            // be queued after the first canister leaves.
            count > 0 && (4..=upper).contains(&count)
        },
    );
    research_and_craft(&mut app, player);
    let cut = app.world().resource::<CutPulses>().hits;
    assert!(
        cut > 1,
        "delivery guard: the once handler needs a second cut, cut {cut}"
    );
    assert_eq!(cues(app.world(), "Rock cut."), cut);
    assert_eq!(cues(app.world(), "First rock cut."), 1);
    trade(app.world_mut(), player, station);
    repair(&mut app, player, hull, drive);
    use_last_kit(&mut app, player, hull);

    let gun = entity(app.world_mut(), "gun");
    let max = app.world().get::<Health>(gun).unwrap().max;
    damage(app.world_mut(), gun, max, Some(player));
    tick_until(
        &mut app,
        "the raider did not stand down after losing its gun",
        |world| world.get::<NeutralizedMarker>(raider).is_some(),
    );
    tick_until(
        &mut app,
        "global OnNeutralized did not post its objective",
        |world| objective_ids(world) == ["board_raider"],
    );
    let health = app.world().get::<Health>(raider).unwrap();
    assert!(health.current > health.max * 0.5, "above threshold");
    assert_eq!(count(app.world(), raider, "base/carbon"), 7);
    charter(app.world_mut(), player, station, raider);

    let ratio = health_fraction_scale(app.world(), raider);
    let sections = app.world().get::<Children>(raider).unwrap().to_vec();
    for child in sections {
        if let Some(health) = app.world().get::<Health>(child) {
            let hit = health.current * ratio;
            damage(app.world_mut(), child, hit, Some(player));
        }
    }
    // The dispatcher runs the handler in the frame of the damage pulse: the
    // cues post in authored order and the collapse starts at 49% of the hull,
    // far above the 10% the engine collapses a ship at on its own.
    let story_before = cues(app.world(), "Raider hull failing.");
    app.update();
    assert!(
        app.world()
            .get::<StructuralCollapseMarker>(raider)
            .is_some(),
        "the dispatched destroy_ship did not start the collapse in the pulse frame"
    );
    let story: Vec<&str> = app
        .world()
        .resource::<NovaEventWorld>()
        .story_messages()
        .iter()
        .map(|cue| cue.text.as_str())
        .filter(|text| text.starts_with("Raider"))
        .collect();
    assert_eq!(story_before, 0);
    assert_eq!(story, ["Raider hull failing.", "Raider breaking up."]);
    tick_until(
        &mut app,
        "destroy_ship did not remove the raider",
        |world| world.get_entity(raider).is_err(),
    );
    tick_until(
        &mut app,
        "OnDestroyed did not eject the raider hold",
        |world| {
            let carbon = canister_count(world, "base/carbon");
            if carbon == 0 {
                return false;
            }
            assert_eq!(carbon, 7);
            true
        },
    );
    tick_until(
        &mut app,
        "global OnDestroyed did not complete the objective",
        |world| objective_ids(world).is_empty(),
    );
    assert_eq!(
        cues(app.world(), "Raider hull failing."),
        1,
        "the once OnDamage handler fired again on the collapse"
    );
    let damage = HandlerDesignId::from("base/raider_collapse");
    let scenario = app.world().resource::<GameScenarios>().0[SCENARIO].clone();
    let saved = SavedScenario::capture(&scenario, app.world(), Default::default());
    assert!(
        saved.spent_global_handlers.contains(&damage),
        "the fired once OnDamage handler is not spent by its id: {:?}",
        saved.spent_global_handlers
    );
    drop(app);

    // A Load of that save does not build the spent handler: a hull pulse on
    // a ship it matches posts no cue.
    let (_assets, mut app) = load(Some(saved));
    let built: BTreeSet<HandlerDesignId> = {
        let world = app.world_mut();
        world
            .query::<&GlobalHandlerId>()
            .iter(world)
            .map(|id| id.0.clone())
            .collect()
    };
    assert!(!built.contains(&damage), "{built:?}");
    let failing = cues(app.world(), "Raider hull failing.");
    app.world_mut()
        .commands()
        .fire::<OnHullDamageEvent>(OnHullDamageEventInfo {
            id: "raider".to_string(),
            type_name: "spaceship".to_string(),
            hp_fraction: 0.2,
        });
    app.update();
    app.update();
    assert_eq!(
        cues(app.world(), "Raider hull failing."),
        failing,
        "the spent once OnDamage handler ran after the Load"
    );
}

/// Mining pulses of the player's beam that flipped corners.
#[derive(Resource, Default)]
struct CutPulses {
    hits: usize,
    corners: u32,
}

/// How many story cues read `text`.
fn cues(world: &World, text: &str) -> usize {
    world
        .resource::<NovaEventWorld>()
        .story_messages()
        .iter()
        .filter(|cue| cue.text == text)
        .count()
}

/// The second of two kits, asked for twice in one frame: one use starts and
/// takes one kit, the second is refused. Each started use runs the engine
/// repair once and fires the dispatched handler once; the `once` handler
/// stays spent after the first kit.
fn use_last_kit(app: &mut App, player: Entity, hull: Entity) {
    assert_eq!(cues(app.world(), "Kit used."), 1);
    assert_eq!(cues(app.world(), "First kit used."), 1);
    damage(app.world_mut(), hull, 50.0, None);
    let hp = app.world().get::<Health>(hull).unwrap().current;
    for _ in 0..2 {
        app.world_mut().write_message(ConsumableUseRequest {
            ship: player,
            item: "base/repair_kit".into(),
        });
    }
    app.update();
    assert_eq!(count(app.world(), player, "base/repair_kit"), 0);
    tick_until(app, "the last kit did not finish its repair", |world| {
        world.get::<ShipConsumableEffect>(player).is_none()
    });
    let healed = app.world().get::<Health>(hull).unwrap().current - hp;
    assert!(
        (healed - 40.0).abs() < 1e-3,
        "one kit heals 40, healed {healed}"
    );
    assert_eq!(cues(app.world(), "Kit used."), 2);
    assert_eq!(cues(app.world(), "First kit used."), 1);
}

fn objective_ids(world: &World) -> Vec<&str> {
    world
        .resource::<NovaEventWorld>()
        .objectives()
        .iter()
        .map(|objective| objective.id.as_str())
        .collect()
}

fn health_fraction_scale(world: &World, ship: Entity) -> f32 {
    let hp = world.get::<Health>(ship).unwrap();
    // Leave the standing sections at 49% of the original hull in aggregate.
    1.0 - 0.49 * hp.max / hp.current
}

/// Settle `research` to `now` on the packs in `hold`, and take what it spends.
fn settle_from(
    research: &mut PlayerResearch,
    now: f64,
    tree: &GameResearchTree,
    hold: &mut ShipInventory,
) -> ResearchSettle {
    let mut packs = ResearchPacks::default();
    for (item, count) in hold.stacks() {
        packs.add(item, count);
    }
    let done = research.settle(now, tree, &mut packs);
    for (item, count) in &done.spent {
        hold.remove(item, *count);
    }
    done
}

fn research_and_craft(app: &mut App, player: Entity) {
    let world = app.world_mut();
    let node = ResearchNodeDesignId::from("base/metallurgy");
    let steel = RecipeDesignId::from("base/steel");
    let plates = count(world, player, "base/iron_plate");
    world.resource_scope(|world, mut progress: Mut<PlayerResearch>| {
        world.resource_scope(|world, tree: Mut<GameResearchTree>| {
            assert!(!tree.recipe_unlocked(&steel, &progress.held()));
            progress.set_queue(vec![node.clone()]);
            let mut hold = world.get_mut::<ShipInventory>(player).unwrap();
            let first = settle_from(&mut progress, 6.0, &tree, &mut hold);
            assert_eq!(first.units, 1);
            assert!(first.completed.is_empty());
            assert_eq!(
                settle_from(&mut progress, 60.0, &tree, &mut hold).completed,
                std::slice::from_ref(&node)
            );
            // Exercise formula repeat_scale (1.0 + 0.5 * level: 2 -> 3 plates) and approach_stat.
            let repeat = ResearchNodeDesignId::from("base/lab_speed");
            assert_eq!(progress.next_units(&tree, &repeat), Some(2));
            progress.set_queue(vec![repeat.clone()]);
            assert_eq!(
                settle_from(&mut progress, 70.0, &tree, &mut hold).completed,
                std::slice::from_ref(&repeat)
            );
            assert_eq!(progress.level(&repeat), 1);
            assert_eq!(progress.next_units(&tree, &repeat), Some(3));
            // Exercise parallel multi-pack cost lines on frontier/ion_drives
            // (10 x research_pack @ 20s and 4 x ion_core @ 30s running in parallel).
            let items = world.resource::<GameItems>().clone();
            let mut lab_hold = ShipInventory::new(
                &items,
                10_000_000,
                [
                    (ItemDesignId::from("base/research_pack"), 10),
                    (ItemDesignId::from("frontier/ion_core"), 4),
                ],
            );
            let mut parallel = PlayerResearch::default();
            parallel.done.insert(node.clone());
            parallel.done.insert("base/propulsion".into());
            parallel.set_queue(vec!["frontier/ion_drives".into()]);
            let mid = settle_from(&mut parallel, 120.0, &tree, &mut lab_hold);
            // At 120s: 6 research_packs (120/20) and all 4 ion_cores (120/30) consumed in parallel.
            assert_eq!(mid.units, 10);
            assert!(mid.completed.is_empty());
            assert_eq!(lab_hold.count(&"frontier/ion_core".into()), 0);
            assert_eq!(lab_hold.count(&"base/research_pack".into()), 4);
            assert_eq!(
                settle_from(&mut parallel, 200.0, &tree, &mut lab_hold).completed,
                ["frontier/ion_drives".into()]
            );
            let held = progress.held();
            assert!(tree.recipe_unlocked(&steel, &held));
            assert_eq!(
                tree.bonus(&held, &progress.levels, ResearchStatType::StorageCap),
                15
            );
            assert!(tree.scale(&held, &progress.levels, ResearchStatType::ResearchTime) < 1.0);
            assert_eq!(tree.salvage_recovery(&held, &progress.levels), 0.25);
        });
    });
    assert_eq!(count(world, player, "base/iron_plate"), plates - 12);
    let recipes = world.resource::<GameRecipes>();
    let research = world.resource::<PlayerResearch>().held();
    let plan = plan_craft(
        recipes,
        &[(recipes.design(&steel), 1)],
        &CraftStocks {
            ship: ship_recipes(recipes, world.resource::<GameResearchTree>(), &research),
            station: None,
            stocks: vec![world
                .get::<ShipInventory>(player)
                .unwrap()
                .stacks()
                .map(|(id, count)| (id.clone(), count))
                .collect()],
            market: BTreeMap::new(),
            station_cr: None,
            own_cr: 0,
        },
    )
    .unwrap();
    assert_eq!(plan.cost_cr(), 0);
    let assembly = recipes.section_recipe("base/hull").unwrap();
    assert_eq!(assembly.id.as_str(), "base/assemble_hull");
    assert_eq!(assembly.output, RecipeOutput::Section("base/hull".into()));
    assert_eq!(
        craft_batches_max(assembly, world.get::<ShipInventory>(player).unwrap()),
        2
    );
    let mut queue = ShipCraftQueue::default();
    queue.push(&plan.steps, None);
    let initial_steel = count(world, player, "base/steel");
    let initial_cr = credits(world, player);
    let mut hold = world.get_mut::<ShipInventory>(player).unwrap();
    for take in &plan.takes {
        hold.remove(&take.item, take.from[0]);
    }
    world.entity_mut(player).insert(queue);
    tick_until(app, "the ship craft queue did not produce steel", |world| {
        count(world, player, "base/steel") == initial_steel + 1
    });
    assert_eq!(credits(app.world(), player), initial_cr);
    assert_eq!(count(app.world(), player, "base/carbon"), 3);

    let world = app.world_mut();
    let inputs = world
        .resource::<GameRecipes>()
        .section_recipe("base/hull")
        .unwrap()
        .inputs
        .clone();
    let before = count(world, player, "base/iron_plate");
    let mut hold = world.get_mut::<ShipInventory>(player).unwrap();
    for (item, quantity) in &inputs {
        hold.remove(item, *quantity);
    }
    world.trigger(SectionAddRequest {
        entity: player,
        section: "assembled_hull".into(),
        prototype: "base/hull".into(),
        position: Vec3::new(0.0, 0.0, 2.0),
        rotation: Quat::IDENTITY,
        bindings: None,
    });
    world.flush();
    let assembled = entity(world, "assembled_hull");
    assert_eq!(world.get::<ChildOf>(assembled).unwrap().parent(), player);
    assert_eq!(count(world, player, "base/iron_plate"), before - 4);
    assert_eq!(credits(world, player), initial_cr);
}

fn trade(world: &mut World, player: Entity, station: Entity) {
    let items = world.resource::<GameItems>().clone();
    let pricing = world.resource::<GamePricingConsts>().clone();
    let targets = world
        .get::<AuthoredStationMarket>(station)
        .unwrap()
        .0
        .clone();
    let plate = ItemDesignId::from("base/iron_plate");
    let design = items.design(&plate);
    assert_eq!(design.target_price_cr, 39);
    assert_eq!(items.design(&"base/steel".into()).target_price_cr, 67);
    let stock = count(world, station, "base/iron_plate");
    let quote = price(&pricing, design, &targets, stock);
    assert!(quote.price.bid_cr < quote.price.ask_cr);
    let buy = quote_bulk_buy_cr(&pricing, design, &targets, stock, 4);
    let sell = quote_bulk_sell_cr(&pricing, design, &targets, stock - 4, 4);
    assert!(sell < buy);
    let own_cr = credits(world, player);
    let station_cr = credits(world, station);
    let own_stock = count(world, player, "base/iron_plate");
    let mut query = world.query::<(&mut ShipInventory, &mut ShipCredits)>();
    let [(mut own, mut own_balance), (mut partner, mut partner_balance)] =
        query.get_many_mut(world, [player, station]).unwrap();
    let planned = plan_item_trade(
        &items,
        ItemTradeType::Buy,
        Some(TradePriceType::Scarcity {
            pricing: &pricing,
            design,
            targets: &targets,
            stock,
        }),
        false,
        &plate,
        Some(4),
        &own,
        own_cr,
        &partner,
        station_cr,
    )
    .unwrap();
    assert_eq!(u64::from(planned.price_cr), buy);
    let receipt = apply_market_orders(
        &items,
        &pricing,
        &targets,
        false,
        &[
            MarketOrder {
                item: plate.clone(),
                side: ItemTradeType::Buy,
                quantity: 4,
            },
            MarketOrder {
                item: plate,
                side: ItemTradeType::Sell,
                quantity: 4,
            },
        ],
        &mut own,
        &mut own_balance.0,
        &mut partner,
        &mut partner_balance.0,
    );
    assert_eq!(
        receipt
            .iter()
            .map(|line| (line.count, line.price_cr))
            .collect::<Vec<_>>(),
        [(4, buy as u32), (4, sell as u32)]
    );
    assert_eq!(count(world, player, "base/iron_plate"), own_stock);
    assert_eq!(count(world, station, "base/iron_plate"), stock);
    assert_eq!(
        u64::from(credits(world, player)),
        u64::from(own_cr) - buy + sell
    );
    assert_eq!(
        u64::from(credits(world, station)),
        u64::from(station_cr) + buy - sell
    );
}

fn repair(app: &mut App, player: Entity, hull: Entity, drive: Entity) {
    damage(app.world_mut(), hull, 50.0, None);
    let hp = app.world().get::<Health>(hull).unwrap().current;
    app.world_mut().write_message(ConsumableUseRequest {
        ship: player,
        item: "base/repair_kit".into(),
    });
    tick_until(app, "the consumable did not heal the hull", |world| {
        world.get::<Health>(hull).unwrap().current > hp
            && world.get::<ShipConsumableEffect>(player).is_none()
    });
    assert_eq!(count(app.world(), player, "base/repair_kit"), 1);
    damage(app.world_mut(), drive, 35.0, None);
    let world = app.world_mut();
    let rules = world.resource::<GameHullRepairs>();
    let mut jobs = ShipRepairJobs::default();
    for (id, design, item, section) in [
        ("hold", "base/hull", "base/iron_plate", hull),
        ("drive", "frontier/ion_thruster", "base/steel", drive),
    ] {
        let rule = resolve_repair_rule(design, Some(rules));
        assert_eq!(
            rule,
            if design == "base/hull" {
                (item.into(), 35.0, 2.0)
            } else {
                (item.into(), 70.0, 4.0)
            }
        );
        jobs.push(RepairJob::plates(
            id.to_owned(),
            section,
            id.to_owned(),
            1,
            rule,
        ));
    }
    let plate = count(world, player, "base/iron_plate");
    let steel = count(world, player, "base/steel");
    let hp = [hull, drive].map(|section| world.get::<Health>(section).unwrap().current);
    world.entity_mut(player).insert(jobs);
    tick_until(
        app,
        "the exact and wildcard jobs did not repair both sections",
        |world| {
            [hull, drive]
                .into_iter()
                .zip(hp)
                .all(|(section, before)| world.get::<Health>(section).unwrap().current > before)
        },
    );
    assert_eq!(count(app.world(), player, "base/iron_plate"), plate - 1);
    assert_eq!(count(app.world(), player, "base/steel"), steel - 1);
}

fn charter(world: &mut World, player: Entity, station: Entity, raider: Entity) {
    let designs = world.resource::<GameJobDesigns>();
    let ore = ItemDesignId::from("base/iron_ore");
    let market = world.get::<AuthoredStationMarket>(station).unwrap();
    let quote = price(
        world.resource::<GamePricingConsts>(),
        world.resource::<GameItems>().design(&ore),
        &market.0,
        count(world, station, "base/iron_ore"),
    );
    let ask = f64::from(quote.price.ask_cr);
    let delivery = designs.get(&"base/ore_delivery".into()).unwrap();
    assert_eq!(
        delivery
            .reward(&BTreeMap::from([("qty", 4.0), ("item_ask_cr", ask)]))
            .unwrap(),
        (4.0 * ask * 1.35).round() as u32
    );
    let role = world
        .resource::<GameStartRoles>()
        .get_role(&"frontier/convoy_guard".into())
        .unwrap();
    let mut facts = GoalFacts {
        completed: &[],
        owned_stations: 0,
        designs,
        hulls_taken: 0,
    };
    let mut record = GoalRecord::default();
    assert!(plan_goal_hand_in(&goal_progress(&role.name, &role.goal, &facts), &record, 0).is_err());
    facts.hulls_taken = u64::from(world.get::<NeutralizedMarker>(raider).is_some());
    let progress = goal_progress(&role.name, &role.goal, &facts);
    let before = credits(world, player);
    let at = world.resource::<Time>().elapsed_secs_f64();
    let mut payouts = world.query::<(&mut ShipCredits, &mut ShipInventoryReports)>();
    let (mut balance, mut reports) = payouts.get_mut(world, player).unwrap();
    let handed_in =
        apply_goal_hand_in(&progress, &mut record, 0, at, &mut balance, &mut reports).unwrap();
    assert_eq!(
        handed_in,
        GoalStepHandedIn {
            step: 0,
            reward_cr: 500
        }
    );
    assert_eq!(
        apply_goal_hand_in(&progress, &mut record, 0, at, &mut balance, &mut reports),
        Err(GoalHandInRefusalType::NotCurrent)
    );
    assert_eq!(balance.0, before + 500);
    assert_eq!(
        record.met_at(progress.steps.iter().map(|step| &step.id)),
        Some(at)
    );
    world.insert_resource(record);
    world.trigger(handed_in);
}
