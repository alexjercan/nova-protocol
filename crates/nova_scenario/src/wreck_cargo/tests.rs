use std::collections::BTreeSet;

use avian3d::prelude::*;
use bevy_rand::prelude::*;
use nova_gameplay::test_support::{settle, test_items, unfinished_integrity_physics_app};

use super::*;
use crate::{
    loader::prelude::ScenarioScopedMarker,
    mining::{MinedOreDrop, MiningPlugin},
};

/// Frames a drop may take to drain before the test calls it hung. A cap that
/// names a hang, not a budget.
const FRAME_CAP: usize = 20_000;

/// One canister's stacks, in id order.
type Stacks = Vec<(String, u32)>;

/// Every drop as it spawned: the drop, its parent, its world position and
/// its waiting canisters front first.
#[derive(Resource, Default)]
struct Drops(Vec<(Entity, Option<Entity>, Vec3, Vec<Stacks>)>);

fn stacks(canister: &CargoCanister) -> Stacks {
    canister
        .stacks()
        .map(|(item, count)| (item.to_string(), count))
        .collect()
}

fn wreck_app() -> App {
    let mut app = unfinished_integrity_physics_app();
    app.add_plugins((
        ShipIntegrityPlugin,
        MiningPlugin { render: false },
        WreckCargoPlugin,
    ));
    // The destroy path's debris observers need material assets and the
    // global rng even in a headless run.
    app.init_asset::<StandardMaterial>();
    app.add_plugins(EntropyPlugin::<WyRand>::default());
    app.init_resource::<CargoCanisterIdAllocator>();
    app.insert_resource(test_items());
    app.insert_resource(GameRecipes::new([
        nova_gameplay::test_support::test_section_recipe(
            "wreck_hull",
            &[("Panel", 3), ("ArmorPlate", 7), ("Composite", 4)],
        ),
    ]));
    app.init_resource::<GameSalvageConsts>();
    app.init_resource::<Drops>();
    app.add_observer(
        |add: On<Add<MinedOreDrop>>,
         q_drops: Query<(&MinedCanisterQueue, &GlobalTransform, Option<&ChildOf>)>,
         mut drops: ResMut<Drops>| {
            let (queue, frame, child_of) = q_drops.get(add.entity).expect("a drop has its queue");
            drops.0.push((
                add.entity,
                child_of.map(ChildOf::parent),
                frame.translation(),
                queue.canisters().map(stacks).collect(),
            ));
        },
    );
    app.finish();
    app
}

/// A ship of `sections` unit cubes in a line along +X from its root, at
/// `(2, 0, 0)` in a sector placed at `(100, 0, 0)`, holding `hold`. Returns
/// the sector, the root and the sections.
fn spawn_ship(
    app: &mut App,
    sections: usize,
    hold: &[(ItemDesignId, u32)],
) -> (Entity, Entity, Vec<Entity>) {
    let items = test_items();
    let world = app.world_mut();
    let sector = world
        .spawn((Transform::from_xyz(100.0, 0.0, 0.0), Visibility::default()))
        .id();
    let root = world
        .spawn((
            RigidBody::Dynamic,
            Transform::from_xyz(2.0, 0.0, 0.0),
            Visibility::default(),
            ChildOf(sector),
            SpaceshipRootMarker,
            ShipInventory::new(&items, 10_000_000, hold.iter().cloned()),
        ))
        .id();
    let config = SectionConfig {
        base: BaseSectionConfig {
            id: "wreck_hull".into(),
            strip_yield: Some(0.3),
            ..default()
        },
        kind: SectionKind::Hull(HullSectionConfig::default()),
    };
    let sections = (0..sections)
        .map(|i| {
            world
                .spawn((
                    ChildOf(root),
                    SectionMarker,
                    SectionBuildConfig(config.clone()),
                    Transform::from_translation(Vec3::X * i as f32),
                    SectionLinkPoints(unit_cube_link_points()),
                    ConnectedTo::default(),
                    Collider::cuboid(1.0, 1.0, 1.0),
                    ColliderDensity(1.0),
                    Health::new(100.0),
                ))
                .id()
        })
        .collect();
    settle(app);
    (sector, root, sections)
}

fn hit(app: &mut App, target: Entity, amount: f32) {
    app.world_mut().trigger(HealthApplyDamage {
        entity: target,
        source: None,
        amount,
    });
}

/// Run frames until `drop` has let every canister out, and return each
/// canister born meanwhile in birth order: its runtime id, its stacks and
/// where it stood on the first frame it was seen.
fn drain(app: &mut App, drop: Entity) -> Vec<(CargoCanisterRuntimeId, Stacks, Vec3)> {
    let mut born: Vec<(Entity, CargoCanisterRuntimeId, Stacks, Vec3)> = Vec::new();
    for _ in 0..FRAME_CAP {
        app.update();
        let world = app.world_mut();
        let fresh: Vec<_> = world
            .query::<(
                Entity,
                &CargoCanister,
                &CargoCanisterRuntimeId,
                &GlobalTransform,
            )>()
            .iter(world)
            .filter(|(canister, ..)| !born.iter().any(|(each, ..)| each == canister))
            .map(|(canister, contents, id, frame)| {
                (canister, *id, stacks(contents), frame.translation())
            })
            .collect();
        for (canister, ..) in &fresh {
            assert!(
                world.get::<ScenarioScopedMarker>(*canister).is_some(),
                "a wreck canister belongs to the scenario"
            );
        }
        born.extend(fresh);
        if world.get_entity(drop).is_err() {
            return born
                .into_iter()
                .map(|(_, id, stacks, at)| (id, stacks, at))
                .collect();
        }
    }
    panic!("the drop never drained");
}

/// A loaded ship that collapses is destroyed whole and leaves ONE drop where
/// its root stood, under the root's sector: every stack of its hold plus
/// `floor(0.3 * count)` of each part of all six sections it peeled, which
/// waited in its pool, 1300 kg packed in item id order into a full 1000 kg
/// canister and a 300 kg one.
/// Panels round down to none. The drop lets the canisters out first in,
/// first out, each with its own id.
#[test]
fn a_ship_destroyed_whole_drops_its_hold_and_its_sections_parts_in_one_drop() {
    let mut app = wreck_app();
    let hold = [
        (ItemDesignId::from("IronOre"), 25),
        (ItemDesignId::from("PdcRound"), 300),
        (ItemDesignId::from("HullPlate"), 3),
    ];
    let (sector, root, sections) = spawn_ship(&mut app, 6, &hold);
    // Each section down to four percent: 24 of a pinned 600 is under the
    // default collapse threshold with every section still standing, so the
    // collapse peels the whole ship.
    for section in &sections {
        hit(&mut app, *section, 96.0);
    }
    for _ in 0..60 {
        if app.world().get_entity(root).is_err() {
            break;
        }
        app.update();
    }
    assert!(app.world().get_entity(root).is_err(), "the ship never died");
    for _ in 0..4 {
        app.update();
    }

    let drops = &app.world().resource::<Drops>().0;
    let [(drop, parent, at, canisters)] = &drops[..] else {
        panic!("a ship destroyed whole leaves one drop: {drops:?}");
    };
    assert_eq!(*parent, Some(sector), "the drop stays in the root's sector");
    assert!(at.distance(Vec3::new(102.0, 0.0, 0.0)) < 1e-3, "{at}");
    // Six sections: 6 composites and 12 armor plates, 960 kg, then the hold's 30 kg of
    // plates and the one 10 kg ore that still fits.
    let expected = vec![
        vec![
            ("ArmorPlate".to_string(), 12),
            ("Composite".to_string(), 6),
            ("HullPlate".to_string(), 3),
            ("IronOre".to_string(), 1),
        ],
        vec![("IronOre".to_string(), 24), ("PdcRound".to_string(), 300)],
    ];
    assert_eq!(canisters, &expected);
    let drop = *drop;

    let born = drain(&mut app, drop);
    let contents: Vec<Stacks> = born.iter().map(|(_, stacks, _)| stacks.clone()).collect();
    assert_eq!(contents, expected, "first in, first out, nothing lost");
    let mut ids: Vec<u64> = born.iter().map(|(id, ..)| id.0).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), expected.len(), "every canister has its own id");
    assert_eq!(app.world().resource::<Drops>().0.len(), 1, "no second drop");
}

#[test]
fn a_damage_handler_breaks_the_hull_and_destroyed_controls_its_cargo() {
    use nova_lang::{
        compile::{compile_world, ModPackage},
        parser::parse_nova,
    };
    for ejects in [false, true] {
        let mut app = wreck_app();
        let mut source = String::from(
            r#"
on OnDamage once {
  filter entity(type = ship, id = "raider"), expr(hp_fraction < 0.5)
  destroy_ship(id = "raider")
}
"#,
        );
        if ejects {
            source.push_str(
                r#"
on OnDestroyed {
  filter entity(type = ship)
  spawn_canister(cargo = entity.cargo)
}
"#,
            );
        }
        app.insert_resource(GameNovaWorld(
            compile_world(&[ModPackage {
                id: "demo".into(),
                dependencies: vec![],
                files: vec![parse_nova(&source).unwrap()],
            }])
            .unwrap(),
        ));
        let (_, root, sections) = spawn_ship(&mut app, 2, &[("IronOre".into(), 7)]);
        app.world_mut()
            .entity_mut(root)
            .insert(EntityId("raider".into()));
        for &section in &sections {
            hit(&mut app, section, 50.0);
        }
        app.update();
        assert!(app.world().get::<StructuralCollapseMarker>(root).is_none());
        hit(&mut app, sections[0], 1.0);
        for _ in 0..60 {
            if app.world().get_entity(root).is_err() {
                break;
            }
            app.update();
        }
        assert!(
            app.world().get_entity(root).is_err(),
            "the matched handler did not break the hull"
        );
        let drops = &app.world().resource::<Drops>().0;
        assert_eq!(drops.len(), usize::from(ejects));
        if ejects {
            assert!(drops[0]
                .3
                .iter()
                .flatten()
                .any(|(id, qty)| id == "IronOre" && *qty == 7));
        }
    }
}

/// The engine `OnDamage` collapse spends a `once` handler in the run's
/// [`SpentGlobalHandlers`], by its global handler index: a second ship it
/// matches is not collapsed while that index is spent, and is once the set is
/// emptied as a fresh run empties it. A handler without `once` collapses
/// every ship it matches and never spends.
#[test]
fn a_once_damage_collapse_spends_its_global_index_for_the_run() {
    use nova_lang::{
        compile::{compile_world, ModPackage},
        parser::parse_nova,
    };
    let source = r#"
on OnDamage once {
  filter entity(type = ship, id = "raider"), expr(hp_fraction < 0.5)
  destroy_ship(id = "raider")
}
on OnDamage {
  filter entity(type = ship, id = "escort"), expr(hp_fraction < 0.5)
  destroy_ship(id = "escort")
}
"#;
    let mut app = wreck_app();
    app.insert_resource(GameNovaWorld(
        compile_world(&[ModPackage {
            id: "demo".into(),
            dependencies: vec![],
            files: vec![parse_nova(source).unwrap()],
        }])
        .unwrap(),
    ));
    // Damage a fresh two-section ship `id` past half its hull and report
    // whether the collapse broke it.
    let breaks = |app: &mut App, id: &str| {
        let (_, root, sections) = spawn_ship(app, 2, &[]);
        app.world_mut().entity_mut(root).insert(EntityId(id.into()));
        for &section in &sections {
            hit(app, section, 51.0);
        }
        for _ in 0..60 {
            if app.world().get_entity(root).is_err() {
                return true;
            }
            app.update();
        }
        false
    };
    let spent = |app: &App| app.world().resource::<SpentGlobalHandlers>().0.clone();

    assert!(
        breaks(&mut app, "raider"),
        "the once collapse breaks the first raider"
    );
    assert_eq!(spent(&app), BTreeSet::from([0]));
    assert!(
        !breaks(&mut app, "raider"),
        "a spent once collapse leaves a second raider whole"
    );
    assert!(breaks(&mut app, "escort"));
    assert!(
        breaks(&mut app, "escort"),
        "a collapse without once breaks every match"
    );
    assert_eq!(
        spent(&app),
        BTreeSet::from([0]),
        "a collapse without once never spends"
    );

    app.world_mut()
        .resource_mut::<SpentGlobalHandlers>()
        .0
        .clear();
    assert!(
        breaks(&mut app, "raider"),
        "an emptied set, as a fresh run has, arms the once collapse again"
    );
    assert_eq!(spent(&app), BTreeSet::from([0]));
}

/// A destroyed station drops the player's storage with its stock: the
/// stored stacks join the hold in the one drop, so a station blown apart
/// loses the player nothing that a canister can carry.
#[test]
fn a_destroyed_station_drops_the_players_storage_with_its_stock() {
    let mut app = wreck_app();
    let items = test_items();
    let hold = [(ItemDesignId::from("IronOre"), 5)];
    let (_, root, sections) = spawn_ship(&mut app, 2, &hold);
    let mut storage = StationStorage::new(10_000_000);
    storage.add(&items, &ItemDesignId::from("HullPlate"), 2);
    storage.add(&items, &ItemDesignId::from("IronOre"), 3);
    app.world_mut()
        .entity_mut(root)
        .insert((StationMarker, storage));

    for section in &sections {
        hit(&mut app, *section, 100.0);
    }
    for _ in 0..60 {
        if app.world().get_entity(root).is_err() {
            break;
        }
        app.update();
    }
    assert!(
        app.world().get_entity(root).is_err(),
        "the station never died"
    );

    let drops = &app.world().resource::<Drops>().0;
    let mut root_drop = BTreeMap::<String, u32>::new();
    for (item, count) in drops
        .iter()
        .flat_map(|(.., canisters)| canisters.iter().flatten())
    {
        if item == "HullPlate" || item == "IronOre" {
            *root_drop.entry(item.clone()).or_default() += count;
        }
    }
    assert_eq!(
        root_drop,
        [("HullPlate".to_string(), 2), ("IronOre".to_string(), 8)].into(),
        "the stored plates and ore leave with the stock: {drops:?}"
    );
}

/// Every item of every drop so far, summed.
fn dropped(app: &App) -> BTreeMap<String, u32> {
    let mut total = BTreeMap::new();
    for (item, count) in app
        .world()
        .resource::<Drops>()
        .0
        .iter()
        .flat_map(|(.., canisters)| canisters.iter().flatten())
    {
        *total.entry(item.clone()).or_default() += count;
    }
    total
}

/// What the ship's pool holds.
fn pool(app: &App, root: Entity) -> BTreeMap<String, u32> {
    app.world()
        .get::<ShipSalvage>(root)
        .expect("a ship root carries its pool")
        .stacks()
        .map(|(item, count)| (item.to_string(), count))
        .collect()
}

/// `count` sections' parts share, `floor(0.3 * count)` of each part: no
/// panel, two armor plates and one composite a section.
fn parts(count: u32) -> BTreeMap<String, u32> {
    [
        ("Composite".to_string(), count),
        ("ArmorPlate".to_string(), 2 * count),
    ]
    .into()
}

fn add(mut a: BTreeMap<String, u32>, b: &BTreeMap<String, u32>) -> BTreeMap<String, u32> {
    for (item, count) in b {
        *a.entry(item.clone()).or_default() += count;
    }
    a
}

/// One section shot off a ship that keeps flying drops no canister: its
/// parts share waits in the ship's pool, and the hold stays aboard.
#[test]
fn a_section_shot_off_drops_no_canister_and_pools_its_parts_share() {
    let mut app = wreck_app();
    let hold = [(ItemDesignId::from("IronOre"), 25)];
    let (_, root, sections) = spawn_ship(&mut app, 4, &hold);
    let held = app.world().get::<ShipInventory>(root).cloned();

    hit(&mut app, sections[3], 100.0);
    for _ in 0..10 {
        app.update();
    }

    assert!(app.world().get_entity(root).is_ok(), "the ship still flies");
    assert!(app.world().get_entity(sections[3]).is_err());
    assert_eq!(app.world().get::<ShipInventory>(root).cloned(), held);
    assert!(
        app.world().resource::<Drops>().0.is_empty(),
        "a lost section drops nothing"
    );
    let world = app.world_mut();
    assert_eq!(
        world
            .query_filtered::<(), With<CargoCanister>>()
            .iter(world)
            .count(),
        0
    );
    assert_eq!(pool(&app, root), parts(1));
}

/// A ship shot apart section by section, then killed, leaves one drop of at
/// most three canisters close together: its 4000 kg hold and every lost
/// section's parts share, nothing lost. Today's per-section drops left one
/// canister per section and one more for the hold.
#[test]
fn a_kill_after_section_losses_leaves_one_drop_of_three_canisters_with_every_item() {
    let mut app = wreck_app();
    let hold = [
        (ItemDesignId::from("IronOre"), 400),
        (ItemDesignId::from("PdcRound"), 300),
    ];
    let (sector, root, sections) = spawn_ship(&mut app, 6, &hold);
    for section in sections.iter().rev() {
        hit(&mut app, *section, 100.0);
        app.update();
        if app.world().get_entity(root).is_ok() {
            assert!(app.world().resource::<Drops>().0.is_empty());
        }
    }
    for _ in 0..60 {
        if app.world().get_entity(root).is_err() {
            break;
        }
        app.update();
    }
    assert!(app.world().get_entity(root).is_err(), "the ship never died");
    for _ in 0..4 {
        app.update();
    }

    let drops = &app.world().resource::<Drops>().0;
    let [(drop, parent, at, canisters)] = &drops[..] else {
        panic!("a kill leaves one drop: {drops:?}");
    };
    assert_eq!(*parent, Some(sector));
    assert!(at.distance(Vec3::new(102.0, 0.0, 0.0)) < 1e-3, "{at}");
    assert_eq!(canisters.len(), SHIP_DROP_MAX_CANISTERS, "{canisters:?}");
    let expected = add(
        [("IronOre".to_string(), 400), ("PdcRound".to_string(), 300)].into(),
        &parts(6),
    );
    assert_eq!(dropped(&app), expected, "the hold and every part, once");
    let drop = *drop;

    let born = drain(&mut app, drop);
    assert_eq!(born.len(), SHIP_DROP_MAX_CANISTERS);
    // Born one after another from one point and drifting the same way: once
    // the last is out, the three stand within a few canister lengths.
    let world = app.world_mut();
    let at: Vec<Vec3> = world
        .query_filtered::<&GlobalTransform, With<CargoCanister>>()
        .iter(world)
        .map(GlobalTransform::translation)
        .collect();
    assert_eq!(at.len(), SHIP_DROP_MAX_CANISTERS);
    for a in &at {
        for b in &at {
            assert!(a.distance(*b) < 5.0, "{a} and {b} are not grouped: {at:?}");
        }
    }
}

/// A four-section enemy AI ship holding 25 ore and 300 PDC rounds, its
/// envelope 2 units, that lost its last section (one parts share in its
/// pool), then neutralized. `port` makes its third section a live docking
/// port. Returns the app, the root and the sections still on it.
fn neutralized_raider(side: Allegiance, port: bool) -> (App, Entity, Vec<Entity>) {
    neutralized_raider_holding(side, port, 25)
}

/// [`neutralized_raider`] with `ore` iron ore in place of its 25.
fn neutralized_raider_holding(
    side: Allegiance,
    port: bool,
    ore: u32,
) -> (App, Entity, Vec<Entity>) {
    let mut app = wreck_app();
    let hold = [
        (ItemDesignId::from("IronOre"), ore),
        (ItemDesignId::from("PdcRound"), 300),
    ];
    let (_, root, mut sections) = spawn_ship(&mut app, 4, &hold);
    if port {
        app.world_mut()
            .entity_mut(sections[2])
            .insert(DockingSectionMarker);
    }
    app.world_mut()
        .entity_mut(root)
        .insert((AISpaceshipMarker, side, HullEnvelopeRadius(2.0)));
    hit(&mut app, sections[3], 100.0);
    sections.pop();
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(pool(&app, root), parts(1));
    assert!(app.world().resource::<Drops>().0.is_empty());
    app.world_mut().entity_mut(root).insert(NeutralizedMarker);
    (app, root, sections)
}

/// A beaten enemy with no port to dock at gives up its hold and its pool
/// in one drop off the hull's top, one unit past its envelope; the hull
/// keeps every section. A section shot off later waits in the pool, and the
/// kill drops it: two payouts in all, every item once.
#[test]
fn a_neutralized_ship_with_no_dock_section_pays_out_once_and_its_kill_pays_the_rest() {
    let (mut app, root, sections) = neutralized_raider(Allegiance::Enemy, false);
    for _ in 0..10 {
        app.update();
    }

    let hold = app.world().get::<ShipInventory>(root).expect("a hold");
    assert!(hold.is_empty(), "the hold surrendered: {hold:?}");
    assert!(pool(&app, root).is_empty(), "the pool left with it");
    assert!(app.world().get::<SalvageReleasedMarker>(root).is_some());
    let drops = &app.world().resource::<Drops>().0;
    let [(drop, parent, at, canisters)] = &drops[..] else {
        panic!("a surrender leaves one drop: {drops:?}");
    };
    assert_eq!(
        *parent,
        app.world().get::<ChildOf>(root).map(ChildOf::parent),
        "the drop stays in the hull's sector"
    );
    // Sections at x 0..2 from the root at 102: the centre of mass is at 103.
    assert!(at.distance(Vec3::new(103.0, 2.0, 0.0)) < 1e-3, "{at}");
    let expected = vec![vec![
        ("ArmorPlate".to_string(), 2),
        ("Composite".to_string(), 1),
        ("IronOre".to_string(), 25),
        ("PdcRound".to_string(), 300),
    ]];
    assert_eq!(canisters, &expected);
    let drop = *drop;
    let born = drain(&mut app, drop);
    let contents: Vec<Stacks> = born.iter().map(|(_, stacks, _)| stacks.clone()).collect();
    assert_eq!(contents, expected, "nothing lost");
    for section in &sections {
        assert!(
            app.world().get_entity(*section).is_ok(),
            "the sections stay on the hull"
        );
    }

    hit(&mut app, sections[2], 100.0);
    for _ in 0..60 {
        app.update();
    }
    assert_eq!(app.world().resource::<Drops>().0.len(), 1, "no second drop");
    assert_eq!(pool(&app, root), parts(1), "a later loss waits in the pool");

    for section in &sections[..2] {
        hit(&mut app, *section, 100.0);
        app.update();
    }
    for _ in 0..60 {
        if app.world().get_entity(root).is_err() {
            break;
        }
        app.update();
    }
    assert!(app.world().get_entity(root).is_err(), "the hull never died");
    assert_eq!(app.world().resource::<Drops>().0.len(), 2);
    assert_eq!(
        dropped(&app),
        add(
            [("IronOre".to_string(), 25), ("PdcRound".to_string(), 300),].into(),
            &parts(4)
        ),
        "the hold and all four sections' parts, each once"
    );
}

/// A beaten enemy with a live port drops its pool and keeps its hold for
/// the player to dock and take, until the port goes inactive: then the hold
/// surrenders alone. A beaten Neutral hull drops its pool and keeps its hold
/// whatever it carries.
#[test]
fn a_neutralized_ship_drops_its_pool_and_keeps_its_hold_while_it_has_a_live_port_or_is_not_an_enemy(
) {
    let held: BTreeMap<String, u32> =
        [("IronOre".to_string(), 25), ("PdcRound".to_string(), 300)].into();
    let (mut app, root, sections) = neutralized_raider(Allegiance::Enemy, true);
    for _ in 0..10 {
        app.update();
    }
    assert!(!app.world().get::<ShipInventory>(root).unwrap().is_empty());
    assert_eq!(app.world().resource::<Drops>().0.len(), 1);
    assert_eq!(dropped(&app), parts(1), "the pool alone");

    app.world_mut()
        .entity_mut(sections[2])
        .insert(SectionInactiveMarker);
    for _ in 0..10 {
        app.update();
    }
    assert!(
        app.world().get::<ShipInventory>(root).unwrap().is_empty(),
        "a dead port leaves no way in"
    );
    assert_eq!(app.world().resource::<Drops>().0.len(), 2);
    assert_eq!(dropped(&app), add(held.clone(), &parts(1)));

    let (mut app, root, _) = neutralized_raider(Allegiance::Neutral, false);
    for _ in 0..10 {
        app.update();
    }
    assert!(!app.world().get::<ShipInventory>(root).unwrap().is_empty());
    assert_eq!(app.world().resource::<Drops>().0.len(), 1);
    assert_eq!(dropped(&app), parts(1));
}

/// A neutralize drop off a moving hull leaves canisters that move with the
/// hull: left at rest, they sit in its path and it rams its own salvage on
/// the next frame.
#[test]
fn a_neutralize_drop_off_a_moving_ship_keeps_its_speed() {
    let (mut app, root, _) = neutralized_raider(Allegiance::Enemy, false);
    let velocity = Vec3::new(0.0, 0.0, 5.0);
    app.world_mut()
        .get_mut::<LinearVelocity>(root)
        .expect("a dynamic root has a velocity")
        .0 = velocity;
    for _ in 0..4 {
        app.update();
    }
    let drops = &app.world().resource::<Drops>().0;
    let [(drop, ..)] = &drops[..] else {
        panic!("one neutralize drop: {drops:?}");
    };
    let drop = *drop;
    drain(&mut app, drop);

    let world = app.world_mut();
    let velocities: Vec<Vec3> = world
        .query_filtered::<&LinearVelocity, With<CargoCanister>>()
        .iter(world)
        .map(|linear| linear.0)
        .collect();
    assert!(!velocities.is_empty(), "the drop let its canisters out");
    for canister in velocities {
        assert!(
            (canister.z - velocity.z).abs() < 0.1,
            "a canister left at {canister} beside a ship moving at {velocity}"
        );
    }
}

/// A severed wreck fragment has no hold and no death of its own: each lost
/// section's parts wait in its pool, and the last one takes them all out in
/// one drop where it died.
#[test]
fn a_wreck_fragment_drops_its_pool_once_with_its_last_section() {
    let mut app = wreck_app();
    let world = app.world_mut();
    let sector = world
        .spawn((Transform::from_xyz(100.0, 0.0, 0.0), Visibility::default()))
        .id();
    let fragment = world
        .spawn((
            RigidBody::Dynamic,
            Transform::from_xyz(2.0, 0.0, 0.0),
            Visibility::default(),
            ChildOf(sector),
            ShipWreckFragmentMarker,
        ))
        .id();
    let config = SectionConfig {
        base: BaseSectionConfig {
            id: "wreck_hull".into(),
            strip_yield: Some(0.3),
            ..default()
        },
        kind: SectionKind::Hull(HullSectionConfig::default()),
    };
    let sections: Vec<Entity> = (0..2)
        .map(|i| {
            world
                .spawn((
                    ChildOf(fragment),
                    SectionMarker,
                    SectionBuildConfig(config.clone()),
                    Transform::from_translation(Vec3::X * i as f32),
                    ConnectedTo::default(),
                    Collider::cuboid(1.0, 1.0, 1.0),
                    ColliderDensity(1.0),
                    Health::new(100.0),
                ))
                .id()
        })
        .collect();
    settle(&mut app);

    hit(&mut app, sections[1], 100.0);
    for _ in 0..10 {
        app.update();
    }
    assert!(
        app.world().resource::<Drops>().0.is_empty(),
        "a lost section drops nothing"
    );
    assert_eq!(pool(&app, fragment), parts(1));

    hit(&mut app, sections[0], 100.0);
    for _ in 0..10 {
        app.update();
    }
    let drops = &app.world().resource::<Drops>().0;
    let [(_, parent, at, _)] = &drops[..] else {
        panic!("the last section drops the pool once: {drops:?}");
    };
    assert_eq!(*parent, Some(sector));
    assert!(at.distance(Vec3::new(102.0, 0.0, 0.0)) < 1e-3, "{at}");
    assert_eq!(dropped(&app), parts(2), "both sections' parts, once");
}

/// A hull neutralized the frame every section it has left dies pays out
/// once, in its destruction drop: the neutralize payout skips a hull with no
/// section standing.
#[test]
fn a_ship_neutralized_as_it_is_killed_outright_drops_once() {
    let (mut app, root, sections) = neutralized_raider(Allegiance::Enemy, false);
    for section in &sections {
        hit(&mut app, *section, 100.0);
    }
    for _ in 0..60 {
        if app.world().get_entity(root).is_err() {
            break;
        }
        app.update();
    }
    assert!(app.world().get_entity(root).is_err(), "the hull never died");
    for _ in 0..4 {
        app.update();
    }
    assert_eq!(app.world().resource::<Drops>().0.len(), 1, "one payout");
    assert_eq!(
        dropped(&app),
        add(
            [("IronOre".to_string(), 25), ("PdcRound".to_string(), 300),].into(),
            &parts(4)
        )
    );
}

/// Every canister the drops so far packed.
fn canisters_dropped(app: &App) -> usize {
    app.world()
        .resource::<Drops>()
        .0
        .iter()
        .map(|(.., canisters)| canisters.len())
        .sum()
}

/// Kill every section in `sections` and run until `root` is gone.
fn kill_all(app: &mut App, root: Entity, sections: &[Entity]) {
    for section in sections {
        hit(app, *section, 100.0);
    }
    for _ in 0..60 {
        if app.world().get_entity(root).is_err() {
            break;
        }
        app.update();
    }
    assert!(app.world().get_entity(root).is_err(), "the hull never died");
    for _ in 0..4 {
        app.update();
    }
}

/// A ship's neutralize and destruction drops share one budget of three
/// canisters. A light neutralize drop of one canister leaves two for a
/// 4 t kill: three in all. A 4 t surrender spends all three, and the kill
/// still gets one: four in all, the most a ship ever drops. No item is lost
/// either way.
#[test]
fn a_ships_neutralize_and_kill_drops_share_three_canisters_and_never_pass_four() {
    let rounds = ("PdcRound".to_string(), 300);

    // A live port: the neutralize drop is the pool alone.
    let (mut app, root, sections) = neutralized_raider_holding(Allegiance::Enemy, true, 400);
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(canisters_dropped(&app), 1);
    assert_eq!(
        app.world()
            .get::<ShipSalvage>(root)
            .unwrap()
            .dropped_canisters(),
        1
    );
    kill_all(&mut app, root, &sections);
    assert_eq!(app.world().resource::<Drops>().0.len(), 2);
    assert_eq!(canisters_dropped(&app), SHIP_DROP_MAX_CANISTERS);
    let held: BTreeMap<String, u32> = [("IronOre".to_string(), 400), rounds.clone()].into();
    assert_eq!(dropped(&app), add(held.clone(), &parts(4)));

    // No port: the surrender takes the 4 t hold in three canisters.
    let (mut app, root, sections) = neutralized_raider_holding(Allegiance::Enemy, false, 400);
    for _ in 0..10 {
        app.update();
    }
    assert_eq!(canisters_dropped(&app), SHIP_DROP_MAX_CANISTERS);
    kill_all(&mut app, root, &sections);
    let drops = &app.world().resource::<Drops>().0;
    assert_eq!(drops.len(), 2);
    assert_eq!(drops[1].3.len(), 1, "the spent budget still leaves one");
    assert_eq!(canisters_dropped(&app), SHIP_DROP_MAX_CANISTERS + 1);
    assert_eq!(dropped(&app), add(held, &parts(4)));
}
