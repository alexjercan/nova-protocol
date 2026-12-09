//! Asserted ECS examples for the whole-hull strip: the order the sections
//! come off in, the hold that holds a strip, the demolition that releases
//! the player, and the undock that stops it.

use std::{collections::BTreeMap, time::Duration};

use bevy::time::TimeUpdateStrategy;
use nova_events::prelude::EntityId;
use nova_gameplay::{prelude::*, test_support::test_items};
use nova_ship::prelude::*;

use super::*;

/// Game seconds each update advances: the virtual clock's own clamp, so no
/// step is cut short.
const STEP_SECS: f32 = 0.25;

/// The strip app: the strip systems, the real docking release, and a
/// stand-in for `nova_ship`'s section removal that records what came off.
fn strip_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f32(
        STEP_SECS,
    )));
    app.insert_resource(test_items());
    app.init_resource::<TakenOrder>();
    app.add_message::<HullStripCommand>();
    app.add_plugins(DockingSectionPlugin { render: false });
    // The docking release spawns an `UndockSeparation` with
    // `JointCollisionDisabled`, whose avian `on_add` hook reads `JointGraph`.
    // Physics is not in this app, so the resource is inserted here.
    app.init_resource::<avian3d::dynamics::joints::joint_graph::JointGraph>();
    app.add_observer(
        |request: On<SectionStripRequest>,
         mut order: ResMut<TakenOrder>,
         mut commands: Commands| {
            order.0.push(request.entity);
            commands.entity(request.entity).despawn();
        },
    );
    app.add_systems(
        Update,
        (apply_hull_strip_commands, advance_hull_strip).chain(),
    );
    // A first update of zero seconds, so every later one is a whole step.
    app.update();
    app
}

/// The sections `SectionStripRequest` took off, in order.
#[derive(Resource, Default)]
struct TakenOrder(Vec<Entity>);

/// The wreck: the berth port joined to hull A, hull A to hull B and to
/// turret C. Each hull and the port strip into one circuit in 3 s, the
/// turret into three circuits and a mechanism in 8 s.
struct Wreck {
    root: Entity,
    berth: Entity,
    a: Entity,
    b: Entity,
    c: Entity,
}

fn recipe(circuits: u32, mechanisms: u32) -> BuildRecipe {
    let mut parts = BTreeMap::from([("Circuit".into(), circuits)]);
    if mechanisms > 0 {
        parts.insert("Mechanism".into(), mechanisms);
    }
    BuildRecipe {
        credits: 10,
        parts,
        strip_yield: 0.5,
        strip_keep: None,
    }
}

fn design_section(id: &str, kind: SectionKind, build: BuildRecipe) -> DesignSection {
    DesignSection {
        id: id.to_string(),
        position: Vec3::ZERO,
        rotation: Quat::IDENTITY,
        config: SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                build,
                ..default()
            },
            kind,
        },
    }
}

/// A player with a hold of `capacity_g` docked port to port with an empty
/// wreck.
fn dock_with_a_wreck(world: &mut World, capacity_g: u32) -> (Entity, Wreck) {
    dock_with_a_loaded_wreck(world, capacity_g, [], 0)
}

/// A player with a hold of `capacity_g` docked port to port with a wreck
/// whose hold carries `stacks` and whose balance is `credits_cr`.
fn dock_with_a_loaded_wreck(
    world: &mut World,
    capacity_g: u32,
    stacks: impl IntoIterator<Item = (ItemDesignId, u32)>,
    credits_cr: u32,
) -> (Entity, Wreck) {
    let items = test_items();
    let player = world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            ShipInventory::new(&items, capacity_g, []),
            ShipInventoryReports::default(),
            ShipCredits(0),
        ))
        .id();
    let player_port = world.spawn((DockingSectionMarker, ChildOf(player))).id();
    let root = world
        .spawn((
            SpaceshipRootMarker,
            LootableShipMarker,
            EntityId("wreck".to_string()),
            ShipInventory::new(&items, 10_000_000, stacks),
            ShipInventoryReports::default(),
            ShipCredits(credits_cr),
            ShipDesignSections(vec![
                design_section(
                    "port",
                    SectionKind::Docking(DockingSectionConfig::default()),
                    recipe(2, 0),
                ),
                design_section(
                    "hull_a",
                    SectionKind::Hull(HullSectionConfig::default()),
                    recipe(2, 0),
                ),
                design_section(
                    "hull_b",
                    SectionKind::Hull(HullSectionConfig::default()),
                    recipe(2, 0),
                ),
                design_section(
                    "pdc",
                    SectionKind::Turret(TurretSectionConfig::default()),
                    recipe(6, 2),
                ),
            ]),
        ))
        .id();
    let section = |world: &mut World, id: &str| {
        world
            .spawn((
                SectionMarker,
                EntityId(id.to_string()),
                Health::new(100.0),
                ChildOf(root),
            ))
            .id()
    };
    let (berth, a, b, c) = (
        section(world, "port"),
        section(world, "hull_a"),
        section(world, "hull_b"),
        section(world, "pdc"),
    );
    world
        .entity_mut(berth)
        .insert((DockingSectionMarker, ConnectedTo(vec![a])));
    world.entity_mut(a).insert(ConnectedTo(vec![berth, b, c]));
    world.entity_mut(b).insert(ConnectedTo(vec![a]));
    world.entity_mut(c).insert(ConnectedTo(vec![a]));
    let connection = world
        .spawn(DockingConnection {
            first_ship: player,
            first_section: player_port,
            second_ship: root,
            second_section: berth,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    world.entity_mut(player_port).insert(DockedPort(connection));
    world.entity_mut(berth).insert(DockedPort(connection));
    world.entity_mut(player).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
    (
        player,
        Wreck {
            root,
            berth,
            a,
            b,
            c,
        },
    )
}

fn job(app: &App, player: Entity) -> Option<&HullStripJob> {
    app.world().get::<HullStripJob>(player)
}

fn hold(app: &App, player: Entity) -> &ShipInventory {
    app.world()
        .get::<ShipInventory>(player)
        .expect("the player has a hold")
}

/// Run updates until `done`, at most `limit`; the number run.
fn run_until(app: &mut App, limit: u32, done: impl Fn(&App) -> bool) -> u32 {
    for frame in 0..limit {
        if done(app) {
            return frame;
        }
        app.update();
    }
    panic!("not done after {limit} updates");
}

#[test]
fn a_whole_hull_strip_takes_the_berth_last_then_releases_the_player_and_demolishes_the_wreck() {
    let mut app = strip_app();
    let (player, wreck) = dock_with_a_wreck(app.world_mut(), 1_000_000);
    app.world_mut().write_message(HullStripCommand);
    app.update();
    let total = job(&app, player).expect("the strip starts").total_secs;
    assert_eq!(total, 3.0 + 3.0 + 3.0 + 8.0);

    let frames = run_until(&mut app, 200, |app| {
        app.world().get_entity(wreck.root).is_err()
    });

    // B and C are both two hops out; B wins the tie by code (HULL-2 before
    // PDC-1). Then A, and the berth comes off with the wreck.
    assert_eq!(
        app.world().resource::<TakenOrder>().0,
        vec![wreck.b, wreck.c, wreck.a]
    );
    // The strip ran on the game clock: no sooner than its planned time.
    assert!(frames as f32 * STEP_SECS >= total - STEP_SECS);
    assert!(app.world().get_entity(wreck.berth).is_err());
    assert!(app.world().get::<DockedShip>(player).is_none());
    assert!(job(&app, player).is_none());
    let hold = hold(&app, player);
    assert_eq!(hold.count(&"Circuit".into()), 6);
    assert_eq!(hold.count(&"Mechanism".into()), 1);
    let reports = &app
        .world()
        .get::<ShipInventoryReports>(player)
        .expect("the player keeps reports")
        .0;
    let sections: Vec<&str> = reports
        .iter()
        .filter_map(|report| match report {
            ShipInventoryReport::Stripped { hull, section, .. } => {
                assert_eq!(hull, "wreck");
                Some(section.as_str())
            }
            _ => None,
        })
        .collect();
    assert_eq!(sections, ["HULL-2", "PDC-1", "HULL-1", "DOCK-1"]);
}

/// The parts of the sections a wreck lost before it was docked wait in its
/// pool and come off with the berth: the port's report carries them, the
/// hold gains them once, and the wreck leaves with nothing in it.
#[test]
fn the_berth_brings_the_parts_of_the_sections_the_wreck_lost_before() {
    let mut app = strip_app();
    let (player, wreck) = dock_with_a_wreck(app.world_mut(), 1_000_000);
    let mechanism = ItemDesignId::from("Mechanism");
    app.world_mut()
        .get_mut::<ShipSalvage>(wreck.root)
        .expect("a ship root carries its pool")
        .add(&mechanism, 3);
    app.world_mut().write_message(HullStripCommand);
    run_until(&mut app, 200, |app| {
        app.world().get_entity(wreck.root).is_err()
    });

    let hold = hold(&app, player);
    assert_eq!(hold.count(&"Circuit".into()), 6);
    assert_eq!(
        hold.count(&mechanism),
        1 + 3,
        "the turret's mechanism and the pool's"
    );
    let reports = &app
        .world()
        .get::<ShipInventoryReports>(player)
        .expect("the player keeps reports")
        .0;
    let port = reports
        .iter()
        .find_map(|report| match report {
            ShipInventoryReport::Stripped { section, parts, .. } if section == "DOCK-1" => {
                Some(parts.clone())
            }
            _ => None,
        })
        .expect("the port comes off last");
    assert_eq!(port, [(mechanism, 3), ("Circuit".into(), 1)].into());
}

#[test]
fn a_full_hold_holds_the_strip_at_a_finished_section_until_there_is_room() {
    let mut app = strip_app();
    // Room for hull B's one 10 kg circuit, not for the turret's 70 kg.
    let (player, wreck) = dock_with_a_wreck(app.world_mut(), 15_000);
    app.world_mut().write_message(HullStripCommand);
    app.update();
    run_until(&mut app, 200, |app| {
        job(app, player).is_some_and(|job| job.paused.is_some())
    });
    let job_now = job(&app, player).expect("the strip holds, it does not stop");
    assert_eq!(
        job_now.paused,
        Some(HullStripPauseType::HoldFull {
            need_g: 70_000,
            free_g: 5_000
        })
    );
    assert_eq!(
        job_now.step.as_ref().map(|step| step.section),
        Some(wreck.c)
    );
    let progress = job_now.progress();
    for _ in 0..5 {
        app.update();
    }
    let held = job(&app, player).expect("still held");
    assert_eq!(held.progress(), progress, "a held strip does not advance");
    assert!(app.world().get_entity(wreck.c).is_ok());
    assert_eq!(hold(&app, player).count(&"Circuit".into()), 1);

    // Room appears: the turret comes off at once and the strip goes on.
    let items = test_items();
    let roomy = ShipInventory::new(
        &items,
        1_000_000,
        hold(&app, player)
            .stacks()
            .map(|(item, count)| (item.clone(), count))
            .collect::<Vec<_>>(),
    );
    app.world_mut().entity_mut(player).insert(roomy);
    app.update();
    assert!(app.world().get_entity(wreck.c).is_err());
    assert_eq!(job(&app, player).and_then(|job| job.paused), None);
}

#[test]
fn an_undock_stops_the_strip_and_keeps_what_it_took() {
    let mut app = strip_app();
    let (player, wreck) = dock_with_a_wreck(app.world_mut(), 1_000_000);
    app.world_mut().write_message(HullStripCommand);
    app.update();
    run_until(&mut app, 200, |app| {
        app.world().get_entity(wreck.b).is_err()
    });
    app.world_mut()
        .trigger(DockingReleaseRequest { entity: player });
    app.update();
    assert!(job(&app, player).is_none());
    assert!(app.world().get_entity(wreck.root).is_ok());
    for kept in [wreck.berth, wreck.a, wreck.c] {
        assert!(app.world().get_entity(kept).is_ok());
    }
}

/// A tree whose one node, granted as a start role grants it, recovers 40
/// percent of the parts a strip loses.
fn recover_forty_percent(app: &mut App) {
    let root = ResearchNodeDesign {
        id: "base/root".into(),
        name: "Root".to_string(),
        about: "The root.".to_string(),
        tier: CraftTierType::T1,
        needs: Vec::new(),
        units: 0,
        unit_secs: 0.0,
        packs: BTreeMap::new(),
        effects: Vec::new(),
        repeats: false,
        generation: ResearchGenerationType::Always { threshold: 0.0 },
    };
    let salvage = ResearchNodeDesign {
        id: "base/salvage".into(),
        name: "Salvage".to_string(),
        needs: vec![root.id.clone()],
        units: 1,
        unit_secs: 1.0,
        packs: [("ResearchPack".into(), 1)].into(),
        effects: vec![ResearchEffectType::SalvageRecovery { percent: 40 }],
        ..root.clone()
    };
    let grant = salvage.id.clone();
    let tree = GameResearchTree::new([root, salvage]);
    let research = PlayerResearch::new(&tree, &[grant]);
    app.insert_resource(tree).insert_resource(research);
}

/// At 40 percent, the wreck's sections lose 6 circuits and 1 mechanism. The
/// whole strip pays floor(6 * 0.4) = 2 circuits, where a share of each
/// section alone would pay 1 (the turret's 3). A strip stopped after hull B
/// and the turret keeps the circuit their 4 lost were paid and drops the
/// rest; a new strip counts only the 2 circuits the sections left lose,
/// which pay no whole one.
#[test]
fn salvage_recovery_pays_the_whole_hull_once_and_a_new_strip_counts_only_what_is_left() {
    let mut app = strip_app();
    recover_forty_percent(&mut app);
    let (player, wreck) = dock_with_a_wreck(app.world_mut(), 1_000_000);
    app.world_mut().write_message(HullStripCommand);
    app.update();
    assert_eq!(
        job(&app, player).expect("the strip starts").recovery,
        StripRecovery::new(0.4)
    );
    run_until(&mut app, 200, |app| {
        app.world().get_entity(wreck.root).is_err()
    });
    let whole = hold(&app, player);
    assert_eq!(whole.count(&"Circuit".into()), 6 + 2);
    assert_eq!(whole.count(&"Mechanism".into()), 1);

    let mut app = strip_app();
    recover_forty_percent(&mut app);
    let (player, wreck) = dock_with_a_wreck(app.world_mut(), 1_000_000);
    app.world_mut().write_message(HullStripCommand);
    app.update();
    run_until(&mut app, 200, |app| {
        app.world().get_entity(wreck.c).is_err()
    });
    let stopped = job(&app, player).expect("the strip still runs");
    assert_eq!(
        stopped.recovery.lost,
        [("Circuit".into(), 4), ("Mechanism".into(), 1)].into()
    );
    assert_eq!(stopped.recovery.paid, [("Circuit".into(), 1)].into());
    // An undock stops a strip by removing its job; this one stays docked so
    // a new strip can start on the same wreck.
    app.world_mut().entity_mut(player).remove::<HullStripJob>();
    app.world_mut().write_message(HullStripCommand);
    app.update();
    assert_eq!(
        job(&app, player).expect("a new strip starts").recovery,
        StripRecovery::new(0.4),
        "a new strip counts no section the stopped one took"
    );
    run_until(&mut app, 200, |app| {
        app.world().get_entity(wreck.root).is_err()
    });
    assert_eq!(hold(&app, player).count(&"Circuit".into()), 6 + 1);
}

/// Strip takes the wreck's whole hold and balance before its first section.
/// With no room for all of it, the press moves nothing at all and starts no
/// strip.
#[test]
fn a_strip_takes_the_whole_hold_first_or_does_nothing() {
    let plate = ItemDesignId::from(ItemRoleType::HullPlate.id());
    // Six 10 kg plates: 60 kg, and the strip's 80 kg of parts after them.
    let loot = || [(plate.clone(), 6)];

    let mut app = strip_app();
    let (player, wreck) = dock_with_a_loaded_wreck(app.world_mut(), 59_999, loot(), 50);
    app.world_mut().write_message(HullStripCommand);
    app.update();
    assert!(job(&app, player).is_none(), "no room: no strip");
    assert!(hold(&app, player).is_empty(), "no room: no partial take");
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(0))
    );
    assert_eq!(
        app.world()
            .get::<ShipInventory>(wreck.root)
            .map(|hold| hold.count(&plate)),
        Some(6)
    );

    let mut app = strip_app();
    let (player, wreck) = dock_with_a_loaded_wreck(app.world_mut(), 1_000_000, loot(), 50);
    app.world_mut().write_message(HullStripCommand);
    app.update();
    assert!(job(&app, player).is_some(), "the strip starts");
    assert_eq!(hold(&app, player).count(&plate), 6);
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(50))
    );
    run_until(&mut app, 200, |app| {
        app.world().get_entity(wreck.root).is_err()
    });
}

/// The hold a strip takes first moves through the Take path: it raises one
/// `ItemsTransferred` per stack off the wreck, which a held recovery of
/// that wreck counts as it counts an Inventory Take.
#[test]
fn a_strip_reports_the_hold_it_takes_as_a_take_off_the_wreck() {
    let plate = ItemDesignId::from(ItemRoleType::HullPlate.id());
    let mut app = strip_app();
    app.init_resource::<HeardTransfers>();
    app.add_observer(
        |event: On<ItemsTransferred>, mut heard: ResMut<HeardTransfers>| {
            heard.0.push(event.event().clone());
        },
    );
    let (_, wreck) = dock_with_a_loaded_wreck(app.world_mut(), 1_000_000, [(plate.clone(), 6)], 0);
    app.world_mut().write_message(HullStripCommand);
    app.update();
    let heard = &app.world().resource::<HeardTransfers>().0;
    assert_eq!(heard.len(), 1, "{heard:?}");
    assert_eq!(heard[0].partner, wreck.root);
    assert_eq!(heard[0].transfer, ItemTransferType::Take);
    assert_eq!(heard[0].item, plate);
    assert_eq!(heard[0].count, 6);
}

/// Every `ItemsTransferred` raised, in order.
#[derive(Resource, Default)]
struct HeardTransfers(Vec<ItemsTransferred>);

/// A dead station's storage, the player's own stored items, is loot a strip
/// takes whole first, after the hold, or refuses as it does the hold. The
/// stored part leaves one `Withdrawn` report per stack, and the station never
/// leaves the world with the storage in it.
#[test]
fn a_strip_takes_a_dead_stations_storage_first_or_does_nothing() {
    let items = test_items();
    let plate = ItemDesignId::from(ItemRoleType::HullPlate.id());
    // Six 10 kg plates stored: 60 kg, and the strip's 80 kg of parts after.
    let dead_station = |world: &mut World, capacity_g: u32| {
        let (player, wreck) = dock_with_a_wreck(world, capacity_g);
        let mut storage = StationStorage::new(100_000);
        storage.add(&items, &plate, 6);
        world.entity_mut(wreck.root).insert((
            StationMarker,
            DerelictShipMarker,
            StationServices(vec![StationServiceType::Storage]),
            StationBuilds(vec![]),
            storage,
        ));
        (player, wreck)
    };
    let stored = |app: &App, root: Entity| {
        app.world()
            .get::<StationStorage>(root)
            .expect("the station root keeps its storage")
            .count(&plate)
    };

    let mut app = strip_app();
    let (player, wreck) = dead_station(app.world_mut(), 59_999);
    app.world_mut().write_message(HullStripCommand);
    app.update();
    assert!(job(&app, player).is_none(), "no room: no strip");
    assert!(hold(&app, player).is_empty(), "no room: no partial take");
    assert_eq!(stored(&app, wreck.root), 6);

    let mut app = strip_app();
    let (player, wreck) = dead_station(app.world_mut(), 1_000_000);
    app.world_mut().write_message(HullStripCommand);
    app.update();
    assert!(job(&app, player).is_some(), "the strip starts");
    assert_eq!(stored(&app, wreck.root), 0);
    assert_eq!(hold(&app, player).count(&plate), 6);
    let withdrawn: Vec<&ShipInventoryReport> = app
        .world()
        .get::<ShipInventoryReports>(player)
        .expect("the player ship queues reports")
        .0
        .iter()
        .filter(|report| matches!(report, ShipInventoryReport::Withdrawn { .. }))
        .collect();
    assert_eq!(
        withdrawn,
        [&ShipInventoryReport::Withdrawn {
            station: wreck.root,
            item: plate.clone(),
            count: 6,
        }]
    );
    run_until(&mut app, 200, |app| {
        app.world().get_entity(wreck.root).is_err()
    });
}

/// Cargo and credits that reach the wreck during a strip, as a Give leaves
/// them, come off at the port: what fits at once, and the strip holds there
/// until the rest fits. The wreck never leaves the world with loot in it.
#[test]
fn a_strip_sweeps_what_the_wreck_holds_at_the_port_and_holds_until_it_fits() {
    let plate = ItemDesignId::from(ItemRoleType::HullPlate.id());
    let items = test_items();
    let mut app = strip_app();
    let (player, wreck) = dock_with_a_wreck(app.world_mut(), 1_000_000);
    app.world_mut().write_message(HullStripCommand);
    app.update();
    run_until(&mut app, 200, |app| {
        app.world().get_entity(wreck.b).is_err()
    });
    app.world_mut().entity_mut(wreck.root).insert((
        ShipInventory::new(&items, 10_000_000, [(plate.clone(), 6)]),
        ShipCredits(50),
    ));
    // Room for the 90 kg of parts before the port and 5 kg more: none for
    // one 10 kg plate.
    let with_capacity = |app: &App, capacity_g: u32| {
        ShipInventory::new(
            &items,
            capacity_g,
            hold(app, player)
                .stacks()
                .map(|(item, count)| (item.clone(), count))
                .collect::<Vec<_>>(),
        )
    };
    let tight = with_capacity(&app, 95_000);
    app.world_mut().entity_mut(player).insert(tight);
    run_until(&mut app, 200, |app| {
        job(app, player).is_some_and(|job| job.paused.is_some())
    });
    let held = job(&app, player).expect("the strip holds, it does not stop");
    assert_eq!(
        held.paused,
        Some(HullStripPauseType::HoldFull {
            need_g: 60_000,
            free_g: 5_000
        })
    );
    assert_eq!(
        held.step.as_ref().map(|step| step.section),
        Some(wreck.berth)
    );
    assert!(app.world().get_entity(wreck.root).is_ok());
    assert_eq!(hold(&app, player).count(&plate), 0);
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(50))
    );

    let roomy = with_capacity(&app, 1_000_000);
    app.world_mut().entity_mut(player).insert(roomy);
    run_until(&mut app, 200, |app| {
        app.world().get_entity(wreck.root).is_err()
    });
    assert_eq!(hold(&app, player).count(&plate), 6);
    assert_eq!(
        app.world().get::<ShipCredits>(player),
        Some(&ShipCredits(50))
    );
}

#[test]
fn the_strip_block_counts_sections_and_parts_and_names_a_held_strip() {
    let block_text = |app: &mut App, field: StripBlockField| {
        let mut q = app
            .world_mut()
            .query::<(&StripBlockField, &Text, &ThemedText)>();
        q.iter(app.world())
            .find(|(each, ..)| **each == field)
            .map(|(_, text, themed)| (text.0.clone(), themed.color))
            .expect("the block has every field")
    };
    let block_tiles = |app: &mut App| {
        let mut q = app.world_mut().query::<&StripYieldTiles>();
        q.single(app.world()).expect("one tile row").0.clone()
    };
    let step_row_shown = |app: &mut App| {
        let mut q = app
            .world_mut()
            .query_filtered::<&Node, With<StripStepRow>>();
        let shown: Vec<bool> = q
            .iter(app.world())
            .map(|node| node.display != Display::None)
            .collect();
        assert_eq!(shown.len(), 4, "the step row's four cells");
        assert!(shown.iter().all(|each| *each == shown[0]), "{shown:?}");
        shown[0]
    };
    let mut app = strip_app();
    app.insert_resource(InterfaceIcons::blank());
    app.init_resource::<InventoryRuntime>();
    app.add_systems(Update, update_strip_block.after(advance_hull_strip));
    app.world_mut()
        .commands()
        .spawn(Node::default())
        .with_children(spawn_strip_block);
    // Room for hull B's one 10 kg circuit, not for the turret's 70 kg.
    let (player, wreck) = dock_with_a_wreck(app.world_mut(), 15_000);
    app.update();

    // Ready: no step row, and each tile shows the plan alone.
    assert_eq!(block_text(&mut app, StripBlockField::Sections).0, "0 / 4");
    assert!(block_text(&mut app, StripBlockField::Time)
        .0
        .ends_with("to strip"));
    assert!(!step_row_shown(&mut app));
    let ready = block_tiles(&mut app);
    let circuit = ItemDesignId::from("Circuit");
    let planned = ready
        .iter()
        .find(|tile| tile.item == circuit)
        .expect("the hull gives circuits")
        .planned;
    assert!(ready.iter().all(|tile| tile.yielded.is_none()));

    // One section off: the circuit it gave counts against the same plan.
    app.world_mut().write_message(HullStripCommand);
    app.update();
    run_until(&mut app, 200, |app| {
        app.world().get_entity(wreck.b).is_err()
    });
    app.update();
    assert_eq!(block_text(&mut app, StripBlockField::Sections).0, "1 / 4");
    assert!(step_row_shown(&mut app));
    let running = block_tiles(&mut app);
    let tile = running
        .iter()
        .find(|tile| tile.item == circuit)
        .expect("the circuit tile stays");
    assert_eq!((tile.yielded, tile.planned), (Some(1), planned));

    // The turret's parts do not fit: the block names the held strip.
    run_until(&mut app, 200, |app| {
        job(app, player).is_some_and(|job| job.paused.is_some())
    });
    app.update();
    assert_eq!(
        block_text(&mut app, StripBlockField::Time),
        ("Cargo full".to_string(), UiColorType::Danger)
    );
    let (cargo_text, cargo_color) = block_text(&mut app, StripBlockField::Cargo);
    assert!(cargo_text.contains("  +"), "{cargo_text}");
    assert_eq!(cargo_color, UiColorType::Danger);
    let mut q = app.world_mut().query::<(&StripBlockFill, &ThemedFill)>();
    let cargo_fill = q
        .iter(app.world())
        .find(|(fill, _)| **fill == StripBlockFill::Cargo)
        .map(|(_, themed)| themed.color);
    assert_eq!(cargo_fill, Some(UiColorType::Danger));
}

/// A strip demolishes the station and every hull parked there with it, so it
/// refuses while a ship the player owns is parked at a dead station, and at
/// the player's own dead station: nothing moves and the hull stays.
#[test]
fn a_strip_refuses_while_your_ship_is_parked_there_and_at_your_own_station() {
    let items = test_items();
    let plate = ItemDesignId::from(ItemRoleType::HullPlate.id());
    let dead_station = |app: &mut App| {
        let (player, wreck) = dock_with_a_loaded_wreck(app.world_mut(), 1_000_000, [], 50);
        app.world_mut().entity_mut(wreck.root).insert((
            StationMarker,
            DerelictShipMarker,
            StationServices(vec![]),
            StationBuilds(vec![]),
            StationStorage::new(100_000),
        ));
        (player, wreck)
    };
    let refused = |app: &mut App, player: Entity, wreck: &Wreck| {
        app.world_mut().write_message(HullStripCommand);
        app.update();
        assert!(job(app, player).is_none(), "refused: no strip");
        assert!(hold(app, player).is_empty(), "refused: no loot moves");
        assert_eq!(
            app.world().get::<ShipCredits>(wreck.root),
            Some(&ShipCredits(50))
        );
        for _ in 0..80 {
            app.update();
        }
        assert!(
            app.world().get_entity(wreck.root).is_ok(),
            "the station stays"
        );
    };

    let mut app = strip_app();
    let (player, wreck) = dead_station(&mut app);
    let hull = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            ParkedHull(wreck.root),
            OwnedShipMarker,
            ShipInventory::new(&items, 400_000, [(plate.clone(), 5)]),
            ShipCredits(0),
        ))
        .id();
    refused(&mut app, player, &wreck);
    assert_eq!(
        app.world()
            .get::<ShipInventory>(hull)
            .expect("the parked hull keeps its hold")
            .count(&plate),
        5
    );
    assert!(app.world().get::<OwnedShipMarker>(hull).is_some());

    let mut app = strip_app();
    let (player, wreck) = dead_station(&mut app);
    app.world_mut()
        .entity_mut(wreck.root)
        .insert(OwnedStationMarker);
    refused(&mut app, player, &wreck);
    assert!(app.world().get::<OwnedStationMarker>(wreck.root).is_some());
}
