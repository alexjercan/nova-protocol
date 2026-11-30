use bevy::ecs::system::RunSystemOnce;
use nova_gameplay::test_support::test_items;

use super::*;
use crate::icons::InterfaceIcons;

/// A ship recipe: 1 iron ore and 1 stone ore make 100 PDC rounds in 8 s.
fn ship_rounds() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/pdc_round"),
        inputs: vec![
            (ItemDesignId::from(ItemRoleType::IronOre), 1),
            (ItemDesignId::from(ItemRoleType::StoneOre), 1),
        ],
        output: (ItemDesignId::from(ItemRoleType::PdcRound), 100),
        duration_secs: 8.0,
        site: CraftSiteType::Ship,
        tier: CraftTierType::T1,
    }
}

/// A T3 station recipe: 2 iron ore make 1 rail slug in 10 s for a 10 cr
/// fee, at a station of advancement 0.5 or more.
fn station_slug() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/rail_slug"),
        inputs: vec![(ItemDesignId::from(ItemRoleType::IronOre), 2)],
        output: (ItemDesignId::from(ItemRoleType::RailSlug), 1),
        duration_secs: 10.0,
        site: CraftSiteType::Station { fee_cr: 10 },
        tier: CraftTierType::T3,
    }
}

/// Craft lists only the recipes that run where the ship is: a ship recipe
/// always; a station recipe only docked at a Craft station that reaches its
/// floor. Below the floor and undocked it has no row.
#[test]
fn a_station_recipe_shows_only_docked_at_a_craft_station_that_reaches_its_floor() {
    let items = test_items();
    let recipes = GameRecipes::new([ship_rounds(), station_slug()]);
    let site = |station: Option<f32>| CraftSite {
        ship: Entity::PLACEHOLDER,
        partner: None,
        sources: vec![CraftSourceType::Ship],
        stocks: CraftStocks {
            station: station.map(|advancement| CraftStationAt {
                advancement,
                owned: false,
            }),
            stocks: vec![Default::default()],
            own_cr: 100,
            ..default()
        },
        load_g: (0, 400_000),
        free_g: 400_000,
    };
    let ids = |site: &CraftSite| -> Vec<RecipeDesignId> {
        shown_recipes(&recipes, &items, site, None)
            .into_iter()
            .map(|recipe| recipe.id.clone())
            .collect()
    };
    assert_eq!(ids(&site(Some(0.25))), [ship_rounds().id]);
    assert_eq!(ids(&site(Some(0.5))), [ship_rounds().id, station_slug().id]);
    assert_eq!(ids(&site(Some(0.9))), [ship_rounds().id, station_slug().id]);
    assert_eq!(ids(&site(None)), [ship_rounds().id]);
}

/// An undocked player ship with 4 iron ore, 2 stone ore and 100 cr.
fn spawn_player(world: &mut World) -> Entity {
    let hold = ShipInventory::new(
        &test_items(),
        400_000,
        [
            (ItemDesignId::from(ItemRoleType::IronOre), 4),
            (ItemDesignId::from(ItemRoleType::StoneOre), 2),
        ],
    );
    world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            hold,
            ShipCredits(100),
        ))
        .id()
}

/// A ship recipe: 2 iron ore make 1 hull plate in 8 s.
fn ship_plate() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/hull_plate"),
        inputs: vec![(ItemDesignId::from(ItemRoleType::IronOre), 2)],
        output: (ItemDesignId::from(ItemRoleType::HullPlate), 1),
        duration_secs: 8.0,
        site: CraftSiteType::Ship,
        tier: CraftTierType::T1,
    }
}

/// A ship recipe: 2 hull plates make 1 section panel in 6 s.
fn ship_panel() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/section_panel"),
        inputs: vec![(ItemDesignId::from(ItemRoleType::HullPlate), 2)],
        output: (ItemDesignId::from("Panel"), 1),
        duration_secs: 6.0,
        site: CraftSiteType::Ship,
        tier: CraftTierType::T1,
    }
}

fn craft_app() -> App {
    let mut app = App::new();
    app.add_plugins(MinimalPlugins);
    app.insert_resource(InterfaceIcons::blank());
    app.insert_resource(test_items());
    app.insert_resource(GameRecipes::new([
        ship_rounds(),
        station_slug(),
        ship_plate(),
        ship_panel(),
    ]));
    app.init_resource::<CraftRuntime>();
    nova_gameplay::test_support::show_every_interface_feature(&mut app);
    app.add_message::<CraftStartCommand>();
    app.add_systems(
        Update,
        (
            apply_craft_start_commands,
            update_craft_view,
            sync_craft_view,
        )
            .chain(),
    );
    app.world_mut().resource_mut::<CraftRuntime>().open();
    let root = app.world_mut().spawn(Node::default()).id();
    app.world_mut()
        .run_system_once_with(
            |parent: In<Entity>, mut commands: Commands, icons: Res<InterfaceIcons>| {
                commands
                    .entity(*parent)
                    .with_children(|pane| craft_body(pane, &icons));
            },
            root,
        )
        .expect("building the Craft view");
    app
}

/// The Recipes rows of the view as drawn: Makes and Can make.
fn rows(world: &mut World) -> Vec<(String, String)> {
    let table = named(world, CRAFT_RECIPES);
    let mut rows = Vec::new();
    for child in world.get::<Children>(table).unwrap().to_vec() {
        if world
            .get::<Name>(child)
            .is_some_and(|name| name.starts_with("CraftRow-"))
        {
            let texts = texts_of(world, child);
            rows.push((texts[0].clone(), texts.last().unwrap().clone()));
        }
    }
    rows
}

/// Every text under `root`, depth first.
fn texts_of(world: &mut World, root: Entity) -> Vec<String> {
    let mut texts = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if let Some(text) = world.get::<Text>(entity) {
            texts.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter().rev());
        }
    }
    texts
}

/// Undocked, the ship recipe's row reads the batches the hold covers, the
/// station recipe has no row, and the first row is picked. The columns
/// carry no Where.
#[test]
fn undocked_only_ship_recipes_show_and_the_first_is_picked() {
    let mut app = craft_app();
    spawn_player(app.world_mut());
    app.update();
    app.update();
    let world = app.world_mut();
    assert_eq!(
        rows(world),
        [
            ("Hull plate".to_string(), "2".to_string()),
            ("PDC round x100".to_string(), "2".to_string()),
            ("Panel".to_string(), "1".to_string()),
        ]
    );
    assert_eq!(
        world.resource::<CraftRuntime>().selected(),
        Some(&ship_plate().id),
    );
}

/// The queue's step of `ship`, in order: recipe, batches, parent and
/// held inputs.
fn steps(
    world: &World,
    ship: Entity,
) -> Vec<(RecipeDesignId, u32, Option<u32>, Vec<(String, u32)>)> {
    world
        .get::<ShipCraftQueue>(ship)
        .map_or_else(Vec::new, |queue| {
            queue
                .steps
                .iter()
                .map(|step| {
                    (
                        step.recipe.clone(),
                        step.queued,
                        step.parent,
                        step.held
                            .iter()
                            .map(|(item, count)| (item.to_string(), *count))
                            .collect(),
                    )
                })
                .collect()
        })
}

fn count(world: &World, ship: Entity, item: &str) -> u32 {
    world
        .get::<ShipInventory>(ship)
        .unwrap()
        .count(&ItemDesignId::from(item))
}

/// Make on a ship recipe queues it and its inputs leave the hold; a station
/// recipe made undocked is refused and takes nothing.
#[test]
fn make_queues_a_ship_recipe_in_flight_and_refuses_a_station_recipe_undocked() {
    let mut app = craft_app();
    let ship = spawn_player(app.world_mut());
    app.update();

    app.world_mut().write_message(CraftStartCommand {
        recipe: station_slug().id,
        batches: 1,
    });
    app.update();
    assert!(app.world().get::<ShipCraftQueue>(ship).is_none());
    assert_eq!(count(app.world(), ship, "IronOre"), 4);

    app.world_mut().write_message(CraftStartCommand {
        recipe: ship_rounds().id,
        batches: 2,
    });
    app.update();
    assert_eq!(
        steps(app.world(), ship),
        [(
            ship_rounds().id,
            2,
            None,
            vec![("IronOre".to_string(), 2), ("StoneOre".to_string(), 2)]
        )]
    );
    assert_eq!(count(app.world(), ship, "IronOre"), 2);
    assert_eq!(count(app.world(), ship, "StoneOre"), 0);
}

/// One Make of a panel with only ore aboard queues the plates first, the
/// panel after them, and the Takes table reads the ore from the ship and
/// the plates made first.
#[test]
fn one_make_queues_the_craftable_prerequisites_first() {
    let mut app = craft_app();
    let ship = spawn_player(app.world_mut());
    app.update();
    app.world_mut().resource_mut::<CraftRuntime>().selected = Some(ship_panel().id);
    app.update();
    app.update();
    let takes = named(app.world_mut(), CRAFT_TAKES);
    let texts = texts_of(app.world_mut(), takes);
    assert_eq!(
        texts,
        [
            "Item",
            "Ship",
            "Make",
            "Buy",
            "Hull plate",
            "-",
            "2",
            "-",
            "Iron ore",
            "4",
            "-",
            "-",
        ]
    );
    app.world_mut().write_message(CraftStartCommand {
        recipe: ship_panel().id,
        batches: 1,
    });
    app.update();
    app.update();
    assert_eq!(
        steps(app.world(), ship),
        [
            (
                ship_plate().id,
                2,
                Some(1),
                vec![("IronOre".to_string(), 4)]
            ),
            (ship_panel().id, 1, None, vec![]),
        ]
    );
    assert_eq!(count(app.world(), ship, "IronOre"), 0);
    let plate_row = named(app.world_mut(), &craft_step_name(0));
    assert_eq!(
        texts_of(app.world_mut(), plate_row)[..2],
        ["Hull plate", "0"]
    );
    assert!(app
        .world_mut()
        .query::<&Name>()
        .iter(app.world())
        .any(|name| name.as_str() == craft_cancel_name(1)));
    assert!(!app
        .world_mut()
        .query::<&Name>()
        .iter(app.world())
        .any(|name| name.as_str() == craft_cancel_name(0)));
}

/// Docked at a trader that offers Craft, a Make buys what the own stocks
/// lack at the trader's quote with no confirm: the items leave the trader's
/// hold into the queue, and the price moves from the ship to the trader.
#[test]
fn a_make_buys_what_the_stocks_lack_from_the_docked_market_at_its_quote() {
    let mut app = craft_app();
    let ship = spawn_player(app.world_mut());
    let world = app.world_mut();
    world.entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [(ItemDesignId::from(ItemRoleType::StoneOre), 2)],
    ));
    let trader = world
        .spawn((
            SpaceshipRootMarker,
            StationMarker,
            StationServices(vec![StationServiceType::Trade, StationServiceType::Craft]),
            StationAdvancement(0.0),
            StationStorage::new(0),
            ShipInventory::new(
                &test_items(),
                400_000,
                [(ItemDesignId::from(ItemRoleType::IronOre), 10)],
            ),
            ShipCredits(0),
        ))
        .id();
    let connection = world
        .spawn(DockingConnection {
            first_ship: ship,
            first_section: Entity::PLACEHOLDER,
            second_ship: trader,
            second_section: Entity::PLACEHOLDER,
            helm: DockedHelmType::Station(trader),
            measurement_fault: false,
        })
        .id();
    world.entity_mut(ship).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
    app.update();
    app.world_mut().write_message(CraftStartCommand {
        recipe: ship_rounds().id,
        batches: 2,
    });
    app.update();
    let world = app.world();
    assert_eq!(
        steps(world, ship),
        [(
            ship_rounds().id,
            2,
            None,
            vec![("IronOre".to_string(), 2), ("StoneOre".to_string(), 2)]
        )]
    );
    assert_eq!(count(world, trader, "IronOre"), 8);
    assert_eq!(world.get::<ShipCredits>(ship), Some(&ShipCredits(68)));
    assert_eq!(world.get::<ShipCredits>(trader), Some(&ShipCredits(32)));
}

/// The entity named `name`.
fn named(world: &mut World, name: &str) -> Entity {
    world
        .query::<(Entity, &Name)>()
        .iter(world)
        .find(|(_, each)| each.as_str() == name)
        .map(|(entity, _)| entity)
        .unwrap_or_else(|| panic!("a node named {name}"))
}

/// The batch amount row runs from 1 to the batches the hold covers; a move
/// of it sets the count, the card's totals and the batches Make queues.
/// The queued step is an In progress row, and Make is disabled once the
/// hold covers no more.
#[test]
fn the_batch_amount_sets_the_batches_make_queues() {
    let mut app = craft_app();
    let ship = spawn_player(app.world_mut());
    app.update();
    app.world_mut().resource_mut::<CraftRuntime>().selected = Some(ship_rounds().id);
    app.update();
    app.update();
    let row = app
        .world_mut()
        .query_filtered::<Entity, With<CraftBatchAmount>>()
        .single(app.world())
        .expect("the Craft panel has one amount row");
    assert_eq!(
        app.world().get::<Amount>(row),
        Some(&Amount {
            value: 1,
            min: 1,
            max: 2
        }),
        "2 stone ore cover 2 batches of PDC rounds"
    );

    app.world_mut().trigger(AmountChanged {
        entity: row,
        value: 2,
    });
    app.update();
    app.update();
    assert_eq!(app.world().resource::<CraftRuntime>().batches(), 2);
    let card = named(app.world_mut(), "CraftCardPanel");
    let texts = texts_of(app.world_mut(), card);
    for line in ["16 s", "8 s each"] {
        assert!(texts.contains(&line.to_string()), "{line:?} in {texts:?}");
    }
    let make = named(app.world_mut(), CRAFT_BUTTON);
    assert_eq!(app.world().get::<VerbGate>(make), Some(&VerbGate::Ready));

    app.world_mut().trigger(Activate { entity: make });
    app.update();
    app.update();
    assert_eq!(steps(app.world(), ship).len(), 1);
    assert_eq!(steps(app.world(), ship)[0].1, 2);
    assert_eq!(app.world().get::<VerbGate>(make), Some(&VerbGate::Disabled));
    let job = named(app.world_mut(), &craft_step_name(0));
    let texts = texts_of(app.world_mut(), job);
    assert_eq!(texts[..2], ["PDC round x100", "0"]);
}

/// Owner report 2026-11-27: a recipe the player cannot make read 1 / 1 with
/// a full meter. With no ore aboard the picked recipe can make none: its
/// amount row reads 0 / 0, a short row with an empty meter and Max
/// disabled, and Make is disabled.
#[test]
fn a_recipe_the_ship_can_make_none_of_reads_zero_of_zero_and_make_is_disabled() {
    let mut app = craft_app();
    let ship = spawn_player(app.world_mut());
    app.world_mut()
        .entity_mut(ship)
        .insert(ShipInventory::new(&test_items(), 400_000, []));
    app.update();
    app.update();
    assert!(app
        .world_mut()
        .query::<&Name>()
        .iter(app.world())
        .all(|name| name.as_str() != CRAFT_TAKES));
    let row = app
        .world_mut()
        .query_filtered::<Entity, With<CraftBatchAmount>>()
        .single(app.world())
        .expect("the Craft panel has one amount row");
    let amount = *app.world().get::<Amount>(row).unwrap();
    assert_eq!(
        amount,
        Amount {
            value: 0,
            min: 1,
            max: 0
        }
    );
    assert!(amount.is_short());
    assert_eq!(app.world().resource::<CraftRuntime>().batches(), 0);
    let make = named(app.world_mut(), CRAFT_BUTTON);
    assert_eq!(app.world().get::<VerbGate>(make), Some(&VerbGate::Disabled));
}
