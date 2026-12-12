use bevy::ecs::system::RunSystemOnce;
use nova_gameplay::test_support::{test_items, test_spine_research, test_spine_tree};

use super::*;
use crate::icons::InterfaceIcons;

/// The recipes of `recipes` a hull runs on board with no node held: every
/// one [`craft_tree`] does not open.
fn aboard(recipes: &GameRecipes) -> BTreeSet<RecipeDesignId> {
    ship_recipes(recipes, &craft_tree(), &BTreeSet::new())
}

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
        station_fee_cr: 2,
        tier: CraftTierType::T1,
    }
}

/// A T3 station recipe: 2 iron ore make 1 rail slug in 10 s for a 10 cr
/// fee, at a station whose research holds the T3 spine node. The
/// [`craft_tree`] node `test/railgun` opens it on board.
fn station_slug() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/rail_slug"),
        inputs: vec![(ItemDesignId::from(ItemRoleType::IronOre), 2)],
        output: (ItemDesignId::from(ItemRoleType::RailSlug), 1),
        duration_secs: 10.0,
        station_fee_cr: 10,
        tier: CraftTierType::T3,
    }
}

/// Craft lists only the recipes that run where the ship is (owner,
/// 2026-11-30): a ship recipe always; a station recipe only docked at a
/// living station whose research opens it. Unopened or undocked it is not
/// listed, and its category is not a filter.
#[test]
fn a_station_recipe_its_research_does_not_open_is_not_listed() {
    let items = test_items();
    let recipes = GameRecipes::new([ship_rounds(), station_slug()]);
    let site = |station: Option<CraftTierType>| CraftSite {
        ship: Entity::PLACEHOLDER,
        partner: None,
        sources: vec![CraftSourceType::Ship],
        stocks: CraftStocks {
            ship: aboard(&recipes),
            station: station.map(|tier| {
                CraftStationAt::new(
                    &craft_tree(),
                    &test_spine_research(tier),
                    StationAdvancement(tier.floor()),
                    false,
                    None,
                )
            }),
            stocks: vec![Default::default()],
            own_cr: 100,
            ..default()
        },
        load_g: (0, 400_000),
        free_g: 400_000,
        trades: false,
    };
    let ids = |site: &CraftSite| -> Vec<RecipeDesignId> {
        shown_recipes(&recipes, &items, site, None)
            .into_iter()
            .map(|recipe| recipe.id.clone())
            .collect()
    };
    let (rounds, slug) = (ship_rounds().id, station_slug().id);
    assert_eq!(ids(&site(Some(CraftTierType::T2))), [rounds.clone()]);
    assert_eq!(ids(&site(Some(CraftTierType::T3))), [rounds.clone(), slug]);
    assert_eq!(ids(&site(None)), [rounds]);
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
        station_fee_cr: 2,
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
        station_fee_cr: 2,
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
    app.insert_resource(craft_tree());
    app.init_resource::<CraftRuntime>();
    app.init_resource::<InventoryRuntime>();
    app.init_resource::<ButtonInput<KeyCode>>();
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
    let root = app.world_mut().spawn(Node::default()).id();
    app.world_mut()
        .run_system_once_with(
            |parent: In<Entity>, mut commands: Commands, icons: Res<InterfaceIcons>| {
                let _ = icons;
                let heads = commands.spawn((Node::default(), ChildOf(*parent))).id();
                let bodies = commands.spawn((Node::default(), ChildOf(*parent))).id();
                spawn_craft_column(&mut commands, (heads, bodies));
                commands.entity(*parent).with_children(|pane| {
                    pane.spawn(Node::default()).with_children(|column| {
                        spawn_craft_card(column);
                        spawn_job_panel(
                            column,
                            (JobPanel, Name::new("InventoryProgressPanel")),
                            JobHead,
                            (JobRows, CraftViewport),
                        );
                    });
                });
            },
            root,
        )
        .expect("building the Craft list");
    app
}

/// The Craft rows as drawn: the name and the first input of the hover's
/// recipe.
fn rows(world: &mut World) -> Vec<(String, String)> {
    let table = named(world, CRAFT_RECIPES);
    let mut rows = Vec::new();
    for child in world.get::<Children>(table).unwrap().to_vec() {
        if world
            .get::<Name>(child)
            .is_some_and(|name| name.starts_with("CraftRow-"))
        {
            let texts = texts_of(world, child);
            let step = hovered_recipe(world, child);
            let first = format!("{} x{}", step.needs[0].name, step.needs[0].need);
            rows.push((texts[0].clone(), first));
        }
    }
    rows
}

/// The recipe in the hover of the Craft row `row`.
fn hovered_recipe(world: &World, row: Entity) -> RecipeChainStep {
    world
        .get::<TooltipCard>(row)
        .expect("a Craft row has a hover")
        .blocks[0]
        .recipe
        .clone()
        .expect("a Craft row's hover shows its recipe")
}

/// Every text under `root`, depth first.
fn texts_of(world: &mut World, root: Entity) -> Vec<String> {
    let mut texts = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        // A row's hover panel and the hidden copy that sizes its name.
        if world.get::<Visibility>(entity) == Some(&Visibility::Hidden)
            || world.get::<nova_ui::widget::TooltipPanel>(entity).is_some()
        {
            continue;
        }
        if let Some(text) = world.get::<Text>(entity) {
            texts.push(text.0.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter().rev());
        }
    }
    texts
}

/// Undocked, the ship recipes' rows read their output and hover their
/// inputs, no station recipe
/// is listed, the head's chip reads SHIP, and no row is picked.
#[test]
fn undocked_only_ship_recipes_are_listed_and_no_row_is_picked() {
    let mut app = craft_app();
    spawn_player(app.world_mut());
    app.update();
    app.update();
    let world = app.world_mut();
    assert_eq!(
        rows(world),
        [
            ("Hull plate".to_string(), "Iron ore x2".to_string()),
            ("PDC round".to_string(), "Iron ore x1".to_string()),
            ("Panel".to_string(), "Hull plate x2".to_string()),
        ]
    );
    assert_eq!(world.resource::<InventoryRuntime>().selected, None);
}

/// Whether the Recipes table lists `recipe`.
fn listed(world: &mut World, recipe: &RecipeDesignId) -> bool {
    let name = craft_row_name(recipe);
    world
        .query::<&Name>()
        .iter(world)
        .any(|each| each.as_str() == name)
}

/// A T2 station recipe: 2 iron plates and 1 graphite make 1 steel in 12 s
/// for an 8 cr fee. The [`craft_tree`] node `test/steel_smelting` opens it
/// on board.
fn station_steel() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/steel"),
        inputs: vec![
            (ItemDesignId::from("IronPlate"), 2),
            (ItemDesignId::from("Graphite"), 1),
        ],
        output: (ItemDesignId::from("Steel"), 1),
        duration_secs: 12.0,
        station_fee_cr: 8,
        tier: CraftTierType::T2,
    }
}

/// Dock `ship` at a living station at the advancement floor of `tier` that
/// holds the research spine to it.
fn dock_at_craft_station(world: &mut World, ship: Entity, tier: CraftTierType) -> Entity {
    let station = world
        .spawn((
            SpaceshipRootMarker,
            StationMarker,
            test_spine_research(tier),
            StationAdvancement(tier.floor()),
            StationStorage::new(0),
            ShipInventory::new(&test_items(), 400_000, []),
            ShipCredits(0),
        ))
        .id();
    let connection = world
        .spawn(DockingConnection {
            first_ship: ship,
            first_section: Entity::PLACEHOLDER,
            second_ship: station,
            second_section: Entity::PLACEHOLDER,
            helm: DockedHelmType::Station(station),
            measurement_fault: false,
        })
        .id();
    world.entity_mut(ship).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
    station
}

/// Docked at a T1 station with the plates and graphite for steel aboard,
/// Steel is not listed, and a pick of it is cleared. The T2 band marker in
/// the station's research changes neither. At the T2 advancement floor,
/// Steel is listed at x1 with T2 in its hover, and Craft on it is ready.
#[test]
fn steel_is_listed_at_a_t2_station_and_not_for_the_t2_band_marker() {
    let mut app = craft_app();
    app.insert_resource(GameRecipes::new([ship_plate(), station_steel()]));
    let ship = spawn_player(app.world_mut());
    let world = app.world_mut();
    world.entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [
            (ItemDesignId::from("IronPlate"), 2),
            (ItemDesignId::from("Graphite"), 1),
        ],
    ));
    let station = dock_at_craft_station(world, ship, CraftTierType::T1);
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(station_steel().id));
    app.update();
    app.update();
    let world = app.world_mut();
    assert!(!listed(world, &station_steel().id));
    assert_eq!(
        world.resource::<InventoryRuntime>().selected,
        None,
        "a pick of a recipe not listed is cleared, not moved"
    );

    app.world_mut()
        .entity_mut(station)
        .insert(test_spine_research(CraftTierType::T2));
    app.update();
    app.update();
    let world = app.world_mut();
    assert!(!listed(world, &station_steel().id));

    app.world_mut()
        .entity_mut(station)
        .insert(StationAdvancement(CraftTierType::T2.floor()));
    app.update();
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(station_steel().id));
    app.update();
    app.update();
    let world = app.world_mut();
    let row = named(world, &craft_row_name(&station_steel().id));
    assert_eq!(texts_of(world, row), ["Steel", "x1"]);
    let hover = world.get::<TooltipCard>(row).expect("a Craft row hovers");
    assert_eq!(hover.blocks[0].tag, "T2");
    assert_eq!(
        (
            hover.blocks[0].rows[0].value.as_str(),
            hover.blocks[0].rows[0].unit.as_str()
        ),
        ("8", "cr, fees 8")
    );
    let step = hovered_recipe(world, row);
    let needs: Vec<(&str, u32)> = step
        .needs
        .iter()
        .map(|need| (need.name.as_str(), need.need))
        .collect();
    assert_eq!(needs, [("Iron plate", 2), ("Graphite", 1)]);
    assert_eq!(step.over, "12 s");
    assert_eq!(world.resource::<CraftRuntime>().max_batches, 1);
    let make = named(world, CRAFT_BUTTON);
    assert_eq!(world.get::<VerbGate>(make), Some(&VerbGate::Ready));
}

/// The [`test_spine_tree`] with two T2 nodes: `test/steel_smelting`, which
/// opens [`station_steel`], and `test/railgun`, which opens
/// [`station_slug`]. The player holds neither unless a test grants it, so
/// both run only at a station that crafts them.
fn craft_tree() -> GameResearchTree {
    let opener = |id: &str, name: &str, recipe: RecipeDesignId| ResearchNodeDesign {
        id: ResearchNodeDesignId::from(id),
        name: name.to_string(),
        about: format!("Opens {recipe} for tests."),
        tier: CraftTierType::T2,
        needs: vec![ResearchNodeDesignId::from("base/t2")],
        units: 1,
        unit_secs: 1.0,
        packs: Default::default(),
        effects: vec![ResearchEffectType::UnlockRecipe(recipe)],
        repeats: false,
        generation: ResearchGenerationType::Always {
            threshold: CraftTierType::T2.floor(),
        },
    };
    GameResearchTree::new(test_spine_tree().iter().cloned().chain([
        opener("test/steel_smelting", "Steel smelting", station_steel().id),
        opener("test/railgun", "Railgun", station_slug().id),
    ]))
}

/// Owner policy, 2026-12-12: a recipe whose opener the player does not hold
/// runs at a station that crafts it for its fee; once the player holds the
/// opener it runs on board, free, docked there too. The card's Cost and the
/// credits a craft moves agree: 8 cr of fees before the node, none after.
#[test]
fn a_held_opener_moves_a_station_craft_on_board_and_the_debit_matches_the_cost() {
    let mut app = craft_app();
    app.insert_resource(GameRecipes::new([ship_plate(), station_steel()]));
    app.init_resource::<PlayerResearch>();
    let ship = spawn_player(app.world_mut());
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [
            (ItemDesignId::from("IronPlate"), 4),
            (ItemDesignId::from("Graphite"), 2),
        ],
    ));
    let station = dock_at_craft_station(app.world_mut(), ship, CraftTierType::T2);
    let craft = |app: &mut App| -> Option<String> {
        app.world_mut().resource_mut::<InventoryRuntime>().selected =
            Some(InventoryPickType::Recipe(station_steel().id));
        app.update();
        app.update();
        let (quote, _) = cost_and_credits(app.world_mut());
        app.world_mut().write_message(CraftStartCommand {
            ask: CraftAskType::Recipe {
                recipe: station_steel().id,
                batches: 1,
            },
        });
        app.update();
        quote
    };
    let credits = |app: &App| {
        (
            app.world().get::<ShipCredits>(ship).map(|cr| cr.0),
            app.world().get::<ShipCredits>(station).map(|cr| cr.0),
        )
    };

    assert_eq!(craft(&mut app), Some("8".to_string()));
    assert_eq!(credits(&app), (Some(92), Some(8)));

    app.world_mut()
        .resource_mut::<PlayerResearch>()
        .done
        .insert(ResearchNodeDesignId::from("test/steel_smelting"));
    assert_eq!(craft(&mut app), None);
    assert_eq!(credits(&app), (Some(92), Some(8)));
    let modes: Vec<CraftModeType> = app
        .world()
        .get::<ShipCraftQueue>(ship)
        .expect("both crafts queued")
        .steps
        .iter()
        .map(|step| step.mode)
        .collect();
    assert_eq!(modes, [CraftModeType::Station, CraftModeType::Ship]);
}

/// The Craft panel's Cost figure and its Raw Credits row's texts, `None`
/// for each that is not drawn.
fn cost_and_credits(world: &mut World) -> (Option<String>, Option<Vec<String>>) {
    let found: Vec<(Entity, bool)> = world
        .query::<(Entity, Option<&Name>, Option<&Text>)>()
        .iter(world)
        .filter_map(|(entity, name, text)| {
            if name.is_some_and(|name| name.as_str() == CRAFT_COST) {
                Some((entity, true))
            } else {
                text.is_some_and(|text| text.0 == "Credits")
                    .then_some((entity, false))
            }
        })
        .collect();
    let cost = found
        .iter()
        .find(|(_, cost)| *cost)
        .map(|(entity, _)| texts_of(world, *entity)[0].clone());
    let credits = found.iter().find(|(_, cost)| !*cost).map(|(label, _)| {
        let cell = world.get::<ChildOf>(*label).unwrap().parent();
        let line = world.get::<ChildOf>(cell).unwrap().parent();
        texts_of(world, line)
    });
    (cost, credits)
}

/// Owner direction, 2026-12-09: the Cost and the Raw Credits row follow
/// the craft's mode, not the dock. A free ship-mode craft shows neither,
/// undocked or docked. A station-mode craft shows both: the fee it pays,
/// beside the Buy word of the docked station's market, or a neutral 0 at
/// a station the player owns. A short unit leaves no quote: both read `-`,
/// with no Buy word. Once the player holds the recipe's opener the craft
/// runs on board and shows neither.
#[test]
fn cost_and_raw_credits_show_for_a_station_mode_craft_only() {
    let mut app = craft_app();
    app.insert_resource(GameRecipes::new([ship_rounds(), station_steel()]));
    app.init_resource::<PlayerResearch>();
    let ship = spawn_player(app.world_mut());
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [
            (ItemDesignId::from(ItemRoleType::IronOre), 4),
            (ItemDesignId::from(ItemRoleType::StoneOre), 2),
            (ItemDesignId::from("IronPlate"), 2),
            (ItemDesignId::from("Graphite"), 1),
        ],
    ));
    let shown = |app: &mut App, recipe: &RecipeDesign| {
        app.world_mut().resource_mut::<InventoryRuntime>().selected =
            Some(InventoryPickType::Recipe(recipe.id.clone()));
        app.update();
        app.update();
        cost_and_credits(app.world_mut())
    };
    let credits = |figure: &str| {
        Some(
            ["Credits", "Buy", figure, figure]
                .map(str::to_string)
                .to_vec(),
        )
    };

    assert_eq!(
        shown(&mut app, &ship_rounds()),
        (None, None),
        "free ship mode, undocked"
    );
    let station = dock_at_craft_station(app.world_mut(), ship, CraftTierType::T2);
    assert_eq!(
        shown(&mut app, &ship_rounds()),
        (None, None),
        "free ship mode, docked"
    );
    assert_eq!(
        shown(&mut app, &station_steel()),
        (Some("8".to_string()), credits("8")),
        "paid station mode"
    );
    app.world_mut()
        .entity_mut(station)
        .insert(OwnedStationMarker);
    assert_eq!(
        shown(&mut app, &station_steel()),
        (
            Some("0".to_string()),
            Some(vec!["Credits".to_string(), "0".to_string()])
        ),
        "free station mode at an owned station, with no market to buy from"
    );
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [(ItemDesignId::from("IronPlate"), 2)],
    ));
    assert_eq!(
        shown(&mut app, &station_steel()),
        (
            Some("-".to_string()),
            Some(vec!["Credits".to_string(), "-".to_string()])
        ),
        "unknown station quote"
    );
    app.world_mut()
        .resource_mut::<PlayerResearch>()
        .done
        .insert(ResearchNodeDesignId::from("test/steel_smelting"));
    assert_eq!(
        shown(&mut app, &station_steel()),
        (None, None),
        "free ship mode once the player holds the opener, docked"
    );
}

/// A queue step as a test reads it: recipe, batches, the steps it feeds
/// with the units each is owed, and the held inputs.
type StepRead = (RecipeDesignId, u32, Vec<(u32, u32)>, Vec<(String, u32)>);

/// The queue's steps of `ship`, in order.
fn steps(world: &World, ship: Entity) -> Vec<StepRead> {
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
                        step.feeds.iter().map(|(id, units)| (*id, *units)).collect(),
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

/// Craft on a ship recipe queues it and its inputs leave the hold; a station
/// recipe made undocked is refused and takes nothing.
#[test]
fn craft_queues_a_ship_recipe_in_flight_and_refuses_a_station_recipe_undocked() {
    let mut app = craft_app();
    let ship = spawn_player(app.world_mut());
    app.update();

    app.world_mut().write_message(CraftStartCommand {
        ask: CraftAskType::Recipe {
            recipe: station_slug().id,
            batches: 1,
        },
    });
    app.update();
    assert!(app.world().get::<ShipCraftQueue>(ship).is_none());
    assert_eq!(count(app.world(), ship, "IronOre"), 4);

    app.world_mut().write_message(CraftStartCommand {
        ask: CraftAskType::Recipe {
            recipe: ship_rounds().id,
            batches: 2,
        },
    });
    app.update();
    assert_eq!(
        steps(app.world(), ship),
        [(
            ship_rounds().id,
            2,
            vec![],
            vec![("IronOre".to_string(), 2), ("StoneOre".to_string(), 2)]
        )]
    );
    assert_eq!(count(app.world(), ship, "IronOre"), 2);
    assert_eq!(count(app.world(), ship, "StoneOre"), 0);
}

/// One craft of a panel with only ore aboard queues the plates first, the
/// panel after them, and the Raw table reads in craft order: the ore from
/// the ship, the plates made first, then the panel asked for.
#[test]
fn one_craft_queues_the_craftable_prerequisites_first() {
    let mut app = craft_app();
    let ship = spawn_player(app.world_mut());
    app.update();
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(ship_panel().id));
    app.update();
    app.update();
    let raw = named(app.world_mut(), CRAFT_RAW);
    let texts = texts_of(app.world_mut(), raw);
    assert_eq!(
        texts,
        [
            "Item",
            "Need",
            "Storage",
            "Craft",
            "Missing",
            "Iron ore",
            "4",
            "4",
            "-",
            "-",
            "Hull plate",
            "2",
            "-",
            "2",
            "-",
            "Panel",
            "1",
            "-",
            "1",
            "-",
        ]
    );
    app.world_mut().write_message(CraftStartCommand {
        ask: CraftAskType::Recipe {
            recipe: ship_panel().id,
            batches: 1,
        },
    });
    app.update();
    app.update();
    assert_eq!(
        steps(app.world(), ship),
        [
            (
                ship_plate().id,
                2,
                vec![(1, 2)],
                vec![("IronOre".to_string(), 4)]
            ),
            (ship_panel().id, 1, vec![], vec![]),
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

/// A ship recipe: 2 hull plates and 1 panel make 1 repair kit in 12 s.
fn ship_kit() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/repair_kit"),
        inputs: vec![
            (ItemDesignId::from(ItemRoleType::HullPlate), 2),
            (ItemDesignId::from("Panel"), 1),
        ],
        output: (ItemDesignId::from("RepairKit"), 1),
        duration_secs: 12.0,
        station_fee_cr: 2,
        tier: CraftTierType::T1,
    }
}

/// A kit takes hull plates twice, itself and through its panel: one craft
/// with only ore aboard queues one plate step of four batches that feeds
/// both. The Raw table names each input once in craft order, the ore, then
/// the plates made 4 and the panel, then the kit, and the step chain runs
/// in the same order: the plates on top, then the panel, then the kit, each
/// with what it uses and makes.
#[test]
fn a_merged_step_reads_once_in_the_raw_table_with_its_summed_make() {
    let mut app = craft_app();
    app.insert_resource(GameRecipes::new([ship_plate(), ship_panel(), ship_kit()]));
    let ship = spawn_player(app.world_mut());
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [(ItemDesignId::from(ItemRoleType::IronOre), 8)],
    ));
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(ship_kit().id));
    app.update();
    app.update();
    let raw = named(app.world_mut(), CRAFT_RAW);
    assert_eq!(
        texts_of(app.world_mut(), raw),
        [
            "Item",
            "Need",
            "Storage",
            "Craft",
            "Missing",
            "Iron ore",
            "8",
            "8",
            "-",
            "-",
            "Hull plate",
            "4",
            "-",
            "4",
            "-",
            "Panel",
            "1",
            "-",
            "1",
            "-",
            "Repair kit",
            "1",
            "-",
            "1",
            "-",
        ]
    );
    let chain =
        |ins: &[(&str, ItemCategoryType, u32)], out: (&str, ItemCategoryType, u32), secs| {
            ChainStepView {
                ins: ins
                    .iter()
                    .map(|(name, category, count)| (name.to_string(), *category, *count))
                    .collect(),
                out: (out.0.to_string(), out.1, out.2),
                secs,
            }
        };
    use ItemCategoryType::{Parts, Raw, Repair};
    let card = app.world().resource::<CraftRuntime>().view.card.clone();
    assert_eq!(
        card.flatten().map(|card| card.chain),
        Some(vec![
            chain(&[("Iron ore", Raw, 8)], ("Hull plate", Repair, 4), 32),
            chain(&[("Hull plate", Repair, 2)], ("Panel", Parts, 1), 6),
            chain(
                &[("Hull plate", Repair, 2), ("Panel", Parts, 1)],
                ("Repair kit", Repair, 1),
                12
            ),
        ])
    );
    named(app.world_mut(), CRAFT_CHAIN);
    app.world_mut().write_message(CraftStartCommand {
        ask: CraftAskType::Recipe {
            recipe: ship_kit().id,
            batches: 1,
        },
    });
    app.update();
    assert_eq!(
        steps(app.world(), ship),
        [
            (
                ship_plate().id,
                4,
                vec![(1, 2), (2, 2)],
                vec![("IronOre".to_string(), 8)]
            ),
            (ship_panel().id, 1, vec![(2, 1)], vec![]),
            (ship_kit().id, 1, vec![], vec![]),
        ]
    );
}

/// Docked at a living station, a craft buys what the own stocks
/// lack at the trader's quote with no confirm: the items leave the trader's
/// hold into the queue, and the price moves from the ship to the trader.
#[test]
fn a_craft_buys_what_the_stocks_lack_from_the_docked_market_at_its_quote() {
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
            test_spine_research(CraftTierType::T1),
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
        ask: CraftAskType::Recipe {
            recipe: ship_rounds().id,
            batches: 2,
        },
    });
    app.update();
    let world = app.world();
    assert_eq!(
        steps(world, ship),
        [(
            ship_rounds().id,
            2,
            vec![],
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
/// of it sets the count, the card's totals and the batches Craft queues.
/// The queued step is an In progress row, and Craft is disabled once the
/// hold covers no more.
#[test]
fn the_batch_amount_sets_the_batches_craft_queues() {
    let mut app = craft_app();
    let ship = spawn_player(app.world_mut());
    app.update();
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(ship_rounds().id));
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
    assert!(texts.contains(&"16 s".to_string()), "16 s in {texts:?}");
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

/// A double click on a recipe row queues one batch and a Shift+click queues
/// the most the hold covers. At x0 neither gesture writes a
/// `CraftStartCommand`, and the queue and the hold stay.
#[test]
fn a_double_click_queues_one_batch_a_shift_click_the_most_and_x0_neither() {
    #[derive(Resource, Default)]
    struct Written(usize);
    let mut app = craft_app();
    app.init_resource::<Written>();
    app.add_systems(
        Update,
        (|mut starts: MessageReader<CraftStartCommand>, mut written: ResMut<Written>| {
            written.0 += starts.read().count();
        })
        .before(apply_craft_start_commands),
    );
    let ship = spawn_player(app.world_mut());
    app.update();
    let rounds = ship_rounds().id;
    let double_click = |app: &mut App| {
        let row = named(app.world_mut(), &craft_row_name(&rounds));
        app.world_mut().trigger(Activate { entity: row });
        app.world_mut().trigger(Activate { entity: row });
        app.update();
        app.update();
    };
    let shift_click = |app: &mut App| {
        let row = named(app.world_mut(), &craft_row_name(&rounds));
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::ShiftLeft);
        app.world_mut().trigger(Activate { entity: row });
        app.world_mut()
            .resource_mut::<ButtonInput<KeyCode>>()
            .release(KeyCode::ShiftLeft);
        app.update();
        app.update();
    };

    double_click(&mut app);
    let world = app.world();
    assert_eq!(
        world.resource::<InventoryRuntime>().picked_recipe(),
        Some(&rounds)
    );
    assert_eq!(world.resource::<Written>().0, 1);
    let queued: Vec<u32> = steps(world, ship).iter().map(|step| step.1).collect();
    assert_eq!(
        queued,
        [1],
        "2 stone ore cover 2 batches; the double queues 1"
    );

    shift_click(&mut app);
    let world = app.world();
    assert_eq!(world.resource::<Written>().0, 2);
    let queued: Vec<u32> = steps(world, ship).iter().map(|step| step.1).collect();
    assert_eq!(queued, [1, 1], "the Shift+click queues the 1 batch left");
    assert_eq!(world.resource::<CraftRuntime>().max_batches, 0);

    let before = (
        steps(app.world(), ship),
        count(app.world(), ship, "IronOre"),
    );
    double_click(&mut app);
    shift_click(&mut app);
    let world = app.world();
    assert_eq!(world.resource::<Written>().0, 2, "x0 writes no command");
    assert_eq!((steps(world, ship), count(world, ship, "IronOre")), before);
}

/// Owner report 2026-11-27: a recipe the player cannot make read 1 / 1 with
/// a full meter. With no ore aboard the picked recipe can make none: its
/// amount row reads 0 / 0, a short row with an empty meter and Max
/// disabled, and Craft is disabled.
#[test]
fn a_recipe_the_ship_can_make_none_of_reads_zero_of_zero_and_craft_is_disabled() {
    let mut app = craft_app();
    let ship = spawn_player(app.world_mut());
    app.world_mut()
        .entity_mut(ship)
        .insert(ShipInventory::new(&test_items(), 400_000, []));
    app.update();
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(ship_rounds().id));
    app.update();
    app.update();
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

/// The amount row stops at what the hold has room for (owner, 2026-11-30):
/// plates made from ore in SHOP Storage add 10 kg a batch to a hold with
/// 35 kg free, so three batches fit though the ore covers fifty, and 10 kg
/// the queue still owes the hold leave two. Plates made from ore in the
/// hold itself free room, so the hold never stops them.
#[test]
fn the_batch_maximum_stops_at_the_holds_free_weight() {
    let items = test_items();
    let recipes = GameRecipes::new([ship_plate()]);
    let ore = ItemDesignId::from(ItemRoleType::IronOre);
    let site = |hold: u32, storage: u32| CraftSite {
        ship: Entity::PLACEHOLDER,
        partner: None,
        sources: vec![CraftSourceType::Ship, CraftSourceType::Storage],
        stocks: CraftStocks {
            ship: aboard(&recipes),
            stocks: vec![
                [(ore.clone(), hold)].into_iter().collect(),
                [(ore.clone(), storage)].into_iter().collect(),
            ],
            ..default()
        },
        load_g: (u64::from(hold) * 10_000, u64::from(hold) * 10_000 + 35_000),
        free_g: 35_000,
        trades: false,
    };
    let plate = ship_plate();
    let from_storage = site(0, 100);
    assert_eq!(craft_most(&recipes, &plate, &items, &from_storage, 0), 3);
    assert_eq!(
        craft_most(&recipes, &plate, &items, &from_storage, 10_000),
        2
    );
    assert_eq!(
        craft_most(&recipes, &plate, &items, &from_storage, 40_000),
        0
    );
    let from_hold = site(100, 0);
    assert_eq!(craft_most(&recipes, &plate, &items, &from_hold, 0), 50);
}

/// Owner report, 2026-12-09: a full hold that owed 40 kg to a queued
/// research pack read `x0` and refused every craft, though five crafts from
/// the hold free 240 kg and leave it full. The fixture recipe makes Steel, a
/// 40 kg item, as packs now weigh 1 kg. The row reads `x5` and Shift+click
/// queues the five; a command for one, whose output would not fit, is
/// refused and changes nothing.
#[test]
fn a_full_hold_owing_a_heavy_output_offers_and_queues_the_five_crafts_that_fit() {
    #[derive(Resource, Default)]
    struct Written(usize);
    let recipe = RecipeDesign {
        id: RecipeDesignId::from("test/heavy_output"),
        inputs: vec![
            (ItemDesignId::from("IronPlate"), 1),
            (ItemDesignId::from("Ceramic"), 1),
            (ItemDesignId::from("Silicon"), 1),
        ],
        output: (ItemDesignId::from("Steel"), 1),
        duration_secs: 12.0,
        station_fee_cr: 2,
        tier: CraftTierType::T1,
    };
    let mut app = craft_app();
    app.insert_resource(GameRecipes::new([recipe.clone()]));
    app.init_resource::<Written>();
    app.add_systems(
        Update,
        (|mut starts: MessageReader<CraftStartCommand>, mut written: ResMut<Written>| {
            written.0 += starts.read().count();
        })
        .before(apply_craft_start_commands),
    );
    let items = test_items();
    let hold = ShipInventory::new(
        &items,
        288_000,
        recipe.inputs.iter().map(|(item, _)| (item.clone(), 6)),
    );
    let ship = app
        .world_mut()
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            hold,
            ShipCredits(100),
        ))
        .id();
    let one = CraftStartCommand {
        ask: CraftAskType::Recipe {
            recipe: recipe.id.clone(),
            batches: 1,
        },
    };
    app.update();
    app.world_mut().write_message(one.clone());
    app.update();
    app.world_mut().get_mut::<ShipInventory>(ship).unwrap().add(
        &items,
        &ItemDesignId::from(ItemRoleType::Rations),
        24,
    );
    app.update();
    let load = |world: &World| {
        let hold = world.get::<ShipInventory>(ship).unwrap();
        (hold.used_g(&items), hold.capacity_g())
    };
    assert_eq!(load(app.world()), (288_000, 288_000));
    let row = named(app.world_mut(), &craft_row_name(&recipe.id));
    assert_eq!(texts_of(app.world_mut(), row), ["Steel", "x5"]);

    let before = (steps(app.world(), ship), load(app.world()));
    app.world_mut().write_message(one);
    app.update();
    assert_eq!(
        app.world().resource::<CraftRuntime>().cue,
        Some(ActionOutcomeType::Refused)
    );
    assert_eq!((steps(app.world(), ship), load(app.world())), before);

    let written = app.world().resource::<Written>().0;
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::ShiftLeft);
    app.world_mut().trigger(Activate { entity: row });
    app.world_mut()
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::ShiftLeft);
    app.update();
    app.update();
    assert_eq!(app.world().resource::<Written>().0, written + 1);
    let queued: Vec<u32> = steps(app.world(), ship).iter().map(|step| step.1).collect();
    assert_eq!(queued, [1, 5]);
    assert_eq!(load(app.world()), (48_000, 288_000));
}

/// Each step chain row reads its recipe's inputs and output times the
/// batches of that step, and the step's own time, in run order: 23 hull
/// plates with 2 iron plates aboard read `Iron ore x42 -> 126 s -> Iron
/// plate x21`, then `Iron plate x23 -> 92 s -> Hull plate x23`. The Raw table's ore row reads
/// the 12 aboard and the 30 bought, and its last row the 23 hull plates
/// asked for.
#[test]
fn a_chain_step_uses_its_recipe_inputs_times_its_batches() {
    let items = test_items();
    let iron = |id: &str, count| (ItemDesignId::from(id), count);
    let hull_plate = RecipeDesign {
        id: RecipeDesignId::from("test/hull_plate"),
        inputs: vec![iron("IronPlate", 1)],
        output: (ItemDesignId::from(ItemRoleType::HullPlate), 1),
        duration_secs: 4.0,
        station_fee_cr: 2,
        tier: CraftTierType::T1,
    };
    let iron_plate = RecipeDesign {
        id: RecipeDesignId::from("test/iron_plate"),
        inputs: vec![iron("IronOre", 2)],
        output: (ItemDesignId::from("IronPlate"), 1),
        duration_secs: 6.0,
        station_fee_cr: 2,
        tier: CraftTierType::T1,
    };
    let recipes = GameRecipes::new([hull_plate.clone(), iron_plate]);
    let ore = ItemDesignId::from("IronOre");
    let site = CraftSite {
        ship: Entity::PLACEHOLDER,
        partner: None,
        sources: vec![CraftSourceType::Ship],
        stocks: CraftStocks {
            ship: aboard(&recipes),
            station: Some(CraftStationAt::new(
                &craft_tree(),
                &test_spine_research(CraftTierType::T1),
                StationAdvancement(0.0),
                false,
                None,
            )),
            stocks: vec![[iron("IronPlate", 2), iron("IronOre", 12)]
                .into_iter()
                .collect()],
            market: [(
                ore.clone(),
                CraftOffer {
                    price: items.get(&ore).unwrap().traded_price(),
                    stock: 100,
                },
            )]
            .into_iter()
            .collect(),
            station_cr: Some(0),
            own_cr: 10_000,
        },
        load_g: (0, 10_000_000),
        free_g: 10_000_000,
        trades: true,
    };
    let card = card_view(
        &recipes,
        &hull_plate,
        &items,
        &site,
        (23, true),
        "",
        &InterfaceIcons::blank(),
    );
    let step = |input: &str, category, used, out: &str, out_category, made, secs| ChainStepView {
        ins: vec![(input.to_string(), category, used)],
        out: (out.to_string(), out_category, made),
        secs,
    };
    use ItemCategoryType::{Material, Raw, Repair};
    assert_eq!(
        card.chain,
        [
            step("Iron ore", Raw, 42, "Iron plate", Material, 21, 126),
            step("Iron plate", Material, 23, "Hull plate", Repair, 23, 92),
        ]
    );
    // The Recipe box shows the recipe as authored, one batch, at any count.
    assert_eq!(
        card.recipe,
        step("Iron plate", Material, 1, "Hull plate", Repair, 1, 4)
    );
    assert_eq!(card.secs, Some(218.0));
    let Some(RawView { rows, .. }) = card.raw else {
        panic!("the market covers the ore");
    };
    let asked = rows.last().expect("the Raw table has rows");
    assert_eq!((asked.name.as_str(), asked.made), ("Hull plate", 23));
    let ore_row = rows.iter().find(|row| row.name == "Iron ore").unwrap();
    assert_eq!((ore_row.storage, ore_row.bought), (12, 30));
}

/// The Cost names each non-zero part of its split, fees then buy, even when
/// only one part is non-zero (owner, 2026-11-30), and skips a zero part.
#[test]
fn the_cost_lists_each_non_zero_part_and_skips_zero_parts() {
    assert_eq!(cost_unit(2, 0), "cr, fees 2");
    assert_eq!(cost_unit(0, 288), "cr, buy 288");
    assert_eq!(cost_unit(210, 288), "cr, fees 210, buy 288");
    assert_eq!(cost_unit(0, 0), "cr");
}

#[test]
fn a_zero_cost_stays_neutral_while_a_gate_other_than_credits_refuses_craft() {
    let mut world = World::new();
    let tone = |world: &mut World, cost, actionable| {
        let entity = world.spawn(cost_value(cost, actionable)).id();
        world.get::<ThemedText>(entity).map(|themed| themed.color)
    };
    assert_eq!(
        tone(&mut world, Some((0, 0)), false),
        Some(UiColorType::Text)
    );
    assert_eq!(
        tone(&mut world, Some((2, 0)), false),
        Some(UiColorType::Danger)
    );
    assert_eq!(
        tone(&mut world, Some((2, 0)), true),
        Some(UiColorType::Text)
    );
}

/// A ship recipe: 1 iron plate makes 1 hull plate in 4 s.
fn ship_hull_from_plate() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/hull_plate_from_plate"),
        inputs: vec![(ItemDesignId::from("IronPlate"), 1)],
        output: (ItemDesignId::from(ItemRoleType::HullPlate), 1),
        duration_secs: 4.0,
        station_fee_cr: 2,
        tier: CraftTierType::T1,
    }
}

/// A ship recipe: 2 iron ore make 1 iron plate in 6 s.
fn ship_iron_plate() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/iron_plate"),
        inputs: vec![(ItemDesignId::from(ItemRoleType::IronOre), 2)],
        output: (ItemDesignId::from("IronPlate"), 1),
        duration_secs: 6.0,
        station_fee_cr: 2,
        tier: CraftTierType::T1,
    }
}

/// An undocked site whose hold holds `hold`, that runs every ship recipe
/// of `recipes` on board.
fn hold_site(recipes: &GameRecipes, hold: &[(ItemDesignId, u32)]) -> CraftSite {
    CraftSite {
        ship: Entity::PLACEHOLDER,
        partner: None,
        sources: vec![CraftSourceType::Ship],
        stocks: CraftStocks {
            ship: aboard(recipes),
            stocks: vec![hold.iter().cloned().collect()],
            own_cr: 100,
            ..default()
        },
        load_g: (0, 400_000),
        free_g: 400_000,
        trades: false,
    }
}

/// Owner, 2026-12-01: the Raw rows run from the base items to the crafted
/// item, last. A hull plate from ore reads Iron ore, Iron plate, Hull
/// plate; two raw inputs keep the order their recipe lists them.
#[test]
fn the_raw_rows_run_from_the_base_items_to_the_crafted_item_last() {
    let items = test_items();
    let names = |recipes: &GameRecipes, recipe: &RecipeDesign, site: &CraftSite| -> Vec<String> {
        let Some(RawView { rows, .. }) = card_view(
            recipes,
            recipe,
            &items,
            site,
            (1, true),
            "",
            &InterfaceIcons::blank(),
        )
        .raw
        else {
            panic!("the hold covers one craft");
        };
        rows.into_iter().map(|row| row.name).collect()
    };
    let ore = ItemDesignId::from(ItemRoleType::IronOre);
    let stone = ItemDesignId::from(ItemRoleType::StoneOre);
    let recipes = GameRecipes::new([ship_hull_from_plate(), ship_iron_plate()]);
    assert_eq!(
        names(
            &recipes,
            &ship_hull_from_plate(),
            &hold_site(&recipes, &[(ore.clone(), 2)])
        ),
        ["Iron ore", "Iron plate", "Hull plate"]
    );
    let rounds = RecipeDesign {
        inputs: vec![(stone.clone(), 1), (ore.clone(), 1)],
        ..ship_rounds()
    };
    let only = GameRecipes::new([rounds.clone()]);
    assert_eq!(
        names(&only, &rounds, &hold_site(&only, &[(ore, 1), (stone, 1)])),
        ["Stone ore", "Iron ore", "PDC round"]
    );
}

/// Owner, 2026-12-01: at 0 / 0 the Raw table still shows what one craft
/// takes, in craft order, and the chain shows every step of it. Owner,
/// 2026-12-12: a chain that cannot run is not shown as one that can, so it
/// has no Total time, as it has no Cost. One iron ore aboard covers half the
/// plate's ore: the ore row needs 2, reads 1 from Storage and the 1 nothing
/// covers under Missing, in the danger tone.
#[test]
fn at_zero_of_zero_the_raw_table_shows_one_craft_with_the_short_counts_in_danger() {
    let mut app = craft_app();
    app.insert_resource(GameRecipes::new([
        ship_hull_from_plate(),
        ship_iron_plate(),
    ]));
    let ship = spawn_player(app.world_mut());
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [(ItemDesignId::from(ItemRoleType::IronOre), 1)],
    ));
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(ship_hull_from_plate().id));
    app.update();
    app.update();
    assert_eq!(app.world().resource::<CraftRuntime>().batches(), 0);
    let raw = named(app.world_mut(), CRAFT_RAW);
    let mut rows = Vec::new();
    for row in app.world().get::<Children>(raw).unwrap().to_vec() {
        if app.world().get::<TableRow>(row).is_none() {
            continue;
        }
        let texts = texts_of(app.world_mut(), row);
        let mut stack = vec![row];
        let mut danger = false;
        while let Some(entity) = stack.pop() {
            danger |= app
                .world()
                .get::<ThemedText>(entity)
                .is_some_and(|themed| themed.color == UiColorType::Danger);
            if let Some(children) = app.world().get::<Children>(entity) {
                stack.extend(children.iter());
            }
        }
        rows.push((texts, danger));
    }
    let row = |texts: [&str; 5], danger| (texts.map(String::from).to_vec(), danger);
    assert_eq!(
        rows,
        [
            row(["Iron ore", "2", "1", "-", "1"], true),
            row(["Iron plate", "1", "-", "1", "-"], false),
            row(["Hull plate", "1", "-", "1", "-"], false),
        ]
    );
    // Every step stays, but a chain that cannot run has no Total time.
    let card = app.world().resource::<CraftRuntime>().view.card.clone();
    assert_eq!(
        card.flatten().map(|card| (card.chain.len(), card.secs)),
        Some((2, None))
    );
}
