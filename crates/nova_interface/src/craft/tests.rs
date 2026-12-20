use bevy::ecs::system::RunSystemOnce;
use nova_gameplay::test_support::{test_items, test_spine_research, test_spine_tree};

use super::*;
use crate::{
    icons::InterfaceIcons,
    observe::{FactView, PlanLineView, PlanStepView},
};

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
            (ItemDesignId::from("base/IronOre"), 1),
            (ItemDesignId::from("base/StoneOre"), 1),
        ],
        output: RecipeOutput::Item(ItemDesignId::from("base/PdcRound"), 100),
        duration_secs: Some(8.0),
    }
}

/// A T3 station recipe: 2 iron ore make 1 rail slug in 10 s for a 10 cr
/// fee, at a station whose research holds the T3 spine node. The
/// [`craft_tree`] node `test/railgun` opens it on board.
fn station_slug() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/rail_slug"),
        inputs: vec![(ItemDesignId::from("base/IronOre"), 2)],
        output: RecipeOutput::Item(ItemDesignId::from("base/RailSlug"), 1),
        duration_secs: Some(10.0),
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
    let site = |station: Option<bool>| CraftSite {
        ship: Entity::PLACEHOLDER,
        partner: None,
        prices: Default::default(),
        sources: vec![CraftSourceType::Ship],
        stocks: CraftStocks {
            ship: ship_recipes(&recipes, &craft_tree(), &BTreeSet::new()),
            station: station.map(|open| {
                CraftStationAt::new(
                    &craft_tree(),
                    &StationResearch(if open {
                        ["test/railgun".into()].into()
                    } else {
                        Default::default()
                    }),
                    false,
                    None,
                )
            }),
            stocks: vec![Default::default()],
            own_cr: 100,
            ..default()
        },
        speed: CraftSpeed::default(),
        load_g: (0, 400_000),
        free_g: 400_000,
    };
    let ids = |site: &CraftSite| -> Vec<RecipeDesignId> {
        shown_recipes(&recipes, &items, site, None)
            .into_iter()
            .map(|recipe| recipe.id.clone())
            .collect()
    };
    let (rounds, slug) = (ship_rounds().id, station_slug().id);
    assert_eq!(ids(&site(Some(false))), std::slice::from_ref(&rounds));
    assert_eq!(ids(&site(Some(true))), [rounds.clone(), slug]);
    assert_eq!(ids(&site(None)), [rounds]);
}

/// An undocked player ship with 4 iron ore, 2 stone ore and 100 cr.
fn spawn_player(world: &mut World) -> Entity {
    let hold = ShipInventory::new(
        &test_items(),
        400_000,
        [
            (ItemDesignId::from("base/IronOre"), 4),
            (ItemDesignId::from("base/StoneOre"), 2),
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
        inputs: vec![(ItemDesignId::from("base/IronOre"), 2)],
        output: RecipeOutput::Item(ItemDesignId::from("base/HullPlate"), 1),
        duration_secs: Some(8.0),
    }
}

/// A ship recipe: 2 hull plates make 1 section panel in 6 s.
fn ship_panel() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/section_panel"),
        inputs: vec![(ItemDesignId::from("base/HullPlate"), 2)],
        output: RecipeOutput::Item(ItemDesignId::from("base/Panel"), 1),
        duration_secs: Some(6.0),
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
fn hovered_recipe(world: &World, row: Entity) -> RecipePlanStep {
    let card = world
        .get::<TooltipCard>(row)
        .expect("a Craft row has a hover");
    card.recipes
        .first()
        .expect("a Craft row's hover shows its authored recipe")
        .clone()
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
            (ItemDesignId::from("base/IronPlate"), 2),
            (ItemDesignId::from("base/Graphite"), 1),
        ],
        output: RecipeOutput::Item(ItemDesignId::from("base/Steel"), 1),
        duration_secs: Some(12.0),
    }
}

/// Dock `ship` at a living station at the advancement floor of `tier` that
/// holds the research spine to it.
fn dock_at_craft_station(world: &mut World, ship: Entity, knows_steel: bool) -> Entity {
    let station = world
        .spawn((
            SpaceshipRootMarker,
            StationMarker,
            StationResearch(if knows_steel {
                craft_tree().closure(&"test/steel_smelting".into())
            } else {
                test_spine_research(0).0
            }),
            StationAdvancement(0.0),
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
fn steel_is_listed_only_at_a_station_that_holds_its_unlocker() {
    let mut app = craft_app();
    app.insert_resource(GameRecipes::new([ship_plate(), station_steel()]));
    let ship = spawn_player(app.world_mut());
    let world = app.world_mut();
    world.entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [
            (ItemDesignId::from("base/IronPlate"), 2),
            (ItemDesignId::from("base/Graphite"), 1),
        ],
    ));
    let station = dock_at_craft_station(world, ship, false);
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
        .insert(test_spine_research(1));
    app.update();
    app.update();
    let world = app.world_mut();
    assert!(!listed(world, &station_steel().id));

    app.world_mut().entity_mut(station).insert(StationResearch(
        craft_tree().closure(&"test/steel_smelting".into()),
    ));
    app.update();
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(station_steel().id));
    app.update();
    app.update();
    let world = app.world_mut();
    let row = named(world, &craft_row_name(&station_steel().id));
    assert_eq!(texts_of(world, row), ["Steel", "x1"]);
    let hover = world.get::<TooltipCard>(row).expect("a Craft row hovers");
    assert!(hover.blocks.is_empty());
    let step = hovered_recipe(world, row);
    let card = world
        .resource::<CraftRuntime>()
        .view
        .card
        .as_ref()
        .and_then(Option::as_ref)
        .unwrap();
    let needs: Vec<(&str, u32)> = step
        .needs
        .iter()
        .map(|need| (need.name.as_str(), need.need))
        .collect();
    assert_eq!(needs, [("Iron plate", 2), ("Graphite", 1)]);
    let selected = &card.presentation.recipes[0];
    let detail_needs: Vec<(&str, u32)> = selected
        .needs
        .iter()
        .map(|need| (need.name.as_str(), need.need))
        .collect();
    assert_eq!(detail_needs, needs);
    assert_eq!(selected.over, step.over);
    let counted = |output: &RecipePlanOutputType| match output {
        RecipePlanOutputType::Count(need) => (need.name.clone(), need.need),
        _ => panic!("a craft has a counted output"),
    };
    assert_eq!(counted(&selected.out), counted(&step.out));
    assert_eq!(
        selected.credit, None,
        "a station craft with held inputs charges nothing"
    );
    assert_eq!(step.credit, None, "the authored hover recipe has no fee");
    assert_eq!(hover.item.about, card.presentation.item.about);
    assert_eq!(hover.item.facts, card.presentation.item.facts);
    assert!(step
        .needs
        .iter()
        .all(|need| need.tally == RecipeTallyType::Count));
    let tallies: Vec<&RecipeTallyType> = selected.needs.iter().map(|need| &need.tally).collect();
    assert_eq!(
        tallies,
        [
            &RecipeTallyType::Availability {
                total: 2,
                have: 2,
                buy: 0,
                craft: 0
            },
            &RecipeTallyType::Availability {
                total: 1,
                have: 1,
                buy: 0,
                craft: 0
            },
        ],
        "the card's live recipe draws every input from held stock"
    );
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
        needs: vec![ResearchNodeDesignId::from("base/t2")],
        costs: vec![ResearchCostLine {
            item: "base/ResearchPack".into(),
            count: 1,
            duration_secs: 1.0,
        }],
        effects: vec![ResearchEffectType::UnlockRecipe(recipe)],
        repeats: false,
        repeat_scale: None,
    };
    GameResearchTree::new(test_spine_tree().iter().cloned().chain([
        opener("test/steel_smelting", "Steel smelting", station_steel().id),
        opener("test/railgun", "Railgun", station_slug().id),
    ]))
}

/// Research moves a craft on board. Neither mode charges when the ship supplies the inputs.
#[test]
fn a_held_opener_moves_a_free_station_craft_on_board() {
    let mut app = craft_app();
    app.insert_resource(GameRecipes::new([ship_plate(), station_steel()]));
    app.init_resource::<PlayerResearch>();
    let ship = spawn_player(app.world_mut());
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [
            (ItemDesignId::from("base/IronPlate"), 4),
            (ItemDesignId::from("base/Graphite"), 2),
        ],
    ));
    let station = dock_at_craft_station(app.world_mut(), ship, true);
    let craft = |app: &mut App| {
        app.world_mut().resource_mut::<InventoryRuntime>().selected =
            Some(InventoryPickType::Recipe(station_steel().id));
        app.update();
        app.update();
        let total = shown_cost(app.world_mut());
        app.world_mut().write_message(CraftStartCommand {
            ask: CraftAskType::Recipe {
                recipe: station_steel().id,
                batches: 1,
            },
        });
        app.update();
        total
    };
    let credits = |app: &App| {
        (
            app.world().get::<ShipCredits>(ship).map(|cr| cr.0),
            app.world().get::<ShipCredits>(station).map(|cr| cr.0),
        )
    };

    assert_eq!(craft(&mut app), "0 cr");
    assert_eq!(credits(&app), (Some(100), Some(0)));

    app.world_mut()
        .resource_mut::<PlayerResearch>()
        .done
        .insert(ResearchNodeDesignId::from("test/steel_smelting"));
    assert_eq!(craft(&mut app), "0 cr");
    assert_eq!(credits(&app), (Some(100), Some(0)));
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

fn shown_cost(world: &mut World) -> String {
    let entity = named(world, CRAFT_COST);
    world.get::<Text>(entity).unwrap().0.clone()
}

#[test]
fn total_cost_uses_the_craft_mode_and_charges_no_station_fee() {
    let mut app = craft_app();
    app.insert_resource(GameRecipes::new([ship_rounds(), station_steel()]));
    app.init_resource::<PlayerResearch>();
    let ship = spawn_player(app.world_mut());
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [
            (ItemDesignId::from("base/IronOre"), 4),
            (ItemDesignId::from("base/StoneOre"), 2),
            (ItemDesignId::from("base/IronPlate"), 2),
            (ItemDesignId::from("base/Graphite"), 1),
        ],
    ));
    let shown = |app: &mut App, recipe: &RecipeDesign| {
        app.world_mut().resource_mut::<InventoryRuntime>().selected =
            Some(InventoryPickType::Recipe(recipe.id.clone()));
        app.update();
        app.update();
        shown_cost(app.world_mut())
    };

    assert_eq!(
        shown(&mut app, &ship_rounds()),
        "0 cr",
        "free ship mode, undocked"
    );
    let station = dock_at_craft_station(app.world_mut(), ship, true);
    assert_eq!(
        shown(&mut app, &ship_rounds()),
        "0 cr",
        "free ship mode, docked"
    );
    assert_eq!(
        shown(&mut app, &station_steel()),
        "0 cr",
        "station mode with all inputs supplied"
    );
    app.world_mut()
        .entity_mut(station)
        .insert(OwnedStationMarker);
    assert_eq!(
        shown(&mut app, &station_steel()),
        "0 cr",
        "station mode at an owned station"
    );
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [(ItemDesignId::from("base/IronPlate"), 2)],
    ));
    assert_eq!(
        shown(&mut app, &station_steel()),
        "-",
        "missing input with no market to buy from"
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
    assert_eq!(count(app.world(), ship, "base/IronOre"), 4);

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
            vec![
                ("base/IronOre".to_string(), 2),
                ("base/StoneOre".to_string(), 2)
            ]
        )]
    );
    assert_eq!(count(app.world(), ship, "base/IronOre"), 2);
    assert_eq!(count(app.world(), ship, "base/StoneOre"), 0);
}

/// One craft of a panel with only ore aboard queues the plates first.
#[test]
fn one_craft_queues_the_craftable_prerequisites_first() {
    let mut app = craft_app();
    let ship = spawn_player(app.world_mut());
    app.update();
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(ship_panel().id));
    app.update();
    app.update();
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
                vec![("base/IronOre".to_string(), 4)]
            ),
            (ship_panel().id, 1, vec![], vec![]),
        ]
    );
    assert_eq!(count(app.world(), ship, "base/IronOre"), 0);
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
            (ItemDesignId::from("base/HullPlate"), 2),
            (ItemDesignId::from("base/Panel"), 1),
        ],
        output: RecipeOutput::Item(ItemDesignId::from("base/RepairKit"), 1),
        duration_secs: Some(12.0),
    }
}

/// A kit takes hull plates twice, itself and through its panel: one craft
/// with only ore aboard shows and queues one plate step of four batches.
#[test]
fn a_merged_step_shows_once_with_its_summed_output() {
    let mut app = craft_app();
    app.insert_resource(GameRecipes::new([ship_plate(), ship_panel(), ship_kit()]));
    let ship = spawn_player(app.world_mut());
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [(ItemDesignId::from("base/IronOre"), 8)],
    ));
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(ship_kit().id));
    app.update();
    app.update();
    let card = app
        .world()
        .resource::<CraftRuntime>()
        .view
        .card
        .as_ref()
        .and_then(Option::as_ref)
        .unwrap();
    let CardPlanType::Ready(live) = &card.plan else {
        panic!("the kit can run");
    };
    assert_eq!(
        live.totals
            .steps
            .iter()
            .map(|step| (step.label.as_str(), step.timing.seconds()))
            .collect::<Vec<_>>(),
        [
            ("4 × Hull plate", 32.0),
            ("1 × Panel", 6.0),
            ("1 × Repair kit", 12.0),
        ]
    );
    let world = app.world_mut();
    let recipe = named(world, CRAFT_RECIPE);
    let chain = named(world, CRAFT_CHAIN);
    assert_eq!(plan_outputs(world, recipe), ["1 × Repair kit"]);
    assert_eq!(plan_outputs(world, chain), ["1 × Panel", "4 × Hull plate"]);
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
                vec![("base/IronOre".to_string(), 8)]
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
        [(ItemDesignId::from("base/StoneOre"), 2)],
    ));
    let trader = world
        .spawn((
            SpaceshipRootMarker,
            StationMarker,
            test_spine_research(0),
            StationAdvancement(0.0),
            StationStorage::new(0),
            ShipInventory::new(
                &test_items(),
                400_000,
                [(ItemDesignId::from("base/IronOre"), 10)],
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
            vec![
                ("base/IronOre".to_string(), 2),
                ("base/StoneOre".to_string(), 2)
            ]
        )]
    );
    assert_eq!(count(world, trader, "base/IronOre"), 8);
    // The authored trader uses the reference ask: round(14 * 1.04) = 15 cr per unit.
    assert_eq!(world.get::<ShipCredits>(ship), Some(&ShipCredits(70)));
    assert_eq!(world.get::<ShipCredits>(trader), Some(&ShipCredits(30)));
}

/// The entity named `name`.
/// The output lines a recipe plan under `root` reads, top to bottom: each
/// line's text runs and its name, joined.
fn plan_outputs(world: &mut World, root: Entity) -> Vec<String> {
    let mut outputs = Vec::new();
    let mut pending = vec![root];
    while let Some(entity) = pending.pop() {
        let children: Vec<Entity> = world
            .get::<Children>(entity)
            .into_iter()
            .flatten()
            .copied()
            .collect();
        if world
            .get::<RecipePlanLine>(entity)
            .is_some_and(|line| line.output)
        {
            let mut words = String::new();
            let mut under = vec![entity];
            while let Some(node) = under.pop() {
                if let Some(text) = world.get::<Text>(node) {
                    words.push_str(&text.0);
                }
                if let Some(span) = world.get::<TextSpan>(node) {
                    words.push_str(&span.0);
                }
                under.extend(world.get::<Children>(node).into_iter().flatten().rev());
            }
            outputs.push(words);
        } else {
            pending.extend(children.into_iter().rev());
        }
    }
    outputs
}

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
        count(app.world(), ship, "base/IronOre"),
    );
    double_click(&mut app);
    shift_click(&mut app);
    let world = app.world();
    assert_eq!(world.resource::<Written>().0, 2, "x0 writes no command");
    assert_eq!(
        (steps(world, ship), count(world, ship, "base/IronOre")),
        before
    );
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
    let ore = ItemDesignId::from("base/IronOre");
    let site = |hold: u32, storage: u32| CraftSite {
        ship: Entity::PLACEHOLDER,
        partner: None,
        prices: Default::default(),
        sources: vec![CraftSourceType::Ship, CraftSourceType::Storage],
        stocks: CraftStocks {
            ship: aboard(&recipes),
            stocks: vec![
                [(ore.clone(), hold)].into_iter().collect(),
                [(ore.clone(), storage)].into_iter().collect(),
            ],
            ..default()
        },
        speed: CraftSpeed::default(),
        load_g: (u64::from(hold) * 10_000, u64::from(hold) * 10_000 + 35_000),
        free_g: 35_000,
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
            (ItemDesignId::from("base/IronPlate"), 1),
            (ItemDesignId::from("base/Ceramic"), 1),
            (ItemDesignId::from("base/Silicon"), 1),
        ],
        output: RecipeOutput::Item(ItemDesignId::from("base/Steel"), 1),
        duration_secs: Some(12.0),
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
        &ItemDesignId::from("base/Rations"),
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
/// plate x21`, then `Iron plate x23 -> 92 s -> Hull plate x23`. The
/// plan buys the 30 ore the hold lacks.
#[test]
fn a_chain_step_uses_its_recipe_inputs_times_its_batches() {
    let items = test_items();
    let iron = |id: &str, count| (ItemDesignId::from(id), count);
    let hull_plate = RecipeDesign {
        id: RecipeDesignId::from("test/hull_plate"),
        inputs: vec![iron("base/IronPlate", 1)],
        output: RecipeOutput::Item(ItemDesignId::from("base/HullPlate"), 1),
        duration_secs: Some(4.0),
    };
    let iron_plate = RecipeDesign {
        id: RecipeDesignId::from("test/iron_plate"),
        inputs: vec![iron("base/IronOre", 2)],
        output: RecipeOutput::Item(ItemDesignId::from("base/IronPlate"), 1),
        duration_secs: Some(6.0),
    };
    let recipes = GameRecipes::new([hull_plate.clone(), iron_plate]);
    let ore = ItemDesignId::from("base/IronOre");
    let site = CraftSite {
        ship: Entity::PLACEHOLDER,
        partner: None,
        prices: Default::default(),
        sources: vec![CraftSourceType::Ship],
        stocks: CraftStocks {
            ship: aboard(&recipes),
            station: Some(CraftStationAt::new(
                &craft_tree(),
                &test_spine_research(0),
                false,
                None,
            )),
            stocks: vec![[iron("base/IronPlate", 2), iron("base/IronOre", 12)]
                .into_iter()
                .collect()],
            market: [(
                ore.clone(),
                CraftOffer {
                    price: items.get(&ore).unwrap().reference_price(),
                    stock: 100,
                },
            )]
            .into_iter()
            .collect(),
            station_cr: Some(0),
            own_cr: 10_000,
        },
        speed: CraftSpeed::default(),
        load_g: (0, 10_000_000),
        free_g: 10_000_000,
    };
    let availability = ingredient_availability(&recipes, &hull_plate, &items, &site, 23, 0);
    assert_eq!(
        availability,
        [RecipeTallyType::Availability {
            total: 23,
            have: 2,
            buy: 0,
            craft: 21,
        }]
    );
    let card = card_view(
        &recipes,
        &hull_plate,
        &items,
        &site,
        (23, 0, &availability),
        "",
        &InterfaceIcons::blank(),
    );
    let quote = site.stocks.market[&ore].price.buy_cr(30);
    let CardPlanType::Ready(live) = &card.plan else {
        panic!("the plan buys the ore it lacks");
    };
    assert_eq!(
        live.totals
            .steps
            .iter()
            .map(|step| (step.label.as_str(), step.timing.seconds()))
            .collect::<Vec<_>>(),
        [("21 × Iron plate", 126.0), ("23 × Hull plate", 92.0)]
    );
    assert_eq!(
        live.totals
            .payments
            .iter()
            .map(|payment| (payment.label.as_str(), payment.cr))
            .collect::<Vec<_>>(),
        [("Buy 30 × Iron ore", quote)]
    );
    assert_eq!(live.totals.cost_cr, quote);
    let [feeder] = live.steps.as_slice() else {
        panic!("the plate step feeds the asked step");
    };
    assert_eq!(feeder.needs[0].need, 42);
    assert_eq!(live.purchases.len(), 1);
    // The head's one recipe is the asked step for the asked batches.
    let [selected] = card.presentation.recipes.as_slice() else {
        panic!("the head shows one recipe");
    };
    let RecipePlanOutputType::Count(out) = &selected.out else {
        panic!("a craft has a counted output")
    };
    assert_eq!((selected.needs[0].need, out.need), (23, 23));
}

/// A ship recipe: 1 iron plate makes 1 hull plate in 4 s.
fn ship_hull_from_plate() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/hull_plate_from_plate"),
        inputs: vec![(ItemDesignId::from("base/IronPlate"), 1)],
        output: RecipeOutput::Item(ItemDesignId::from("base/HullPlate"), 1),
        duration_secs: Some(4.0),
    }
}

/// A ship recipe: 2 iron ore make 1 iron plate in 6 s.
fn ship_iron_plate() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/iron_plate"),
        inputs: vec![(ItemDesignId::from("base/IronOre"), 2)],
        output: RecipeOutput::Item(ItemDesignId::from("base/IronPlate"), 1),
        duration_secs: Some(6.0),
    }
}

/// An undocked site whose hold holds `hold`, that runs every ship recipe
/// of `recipes` on board.
fn hold_site(recipes: &GameRecipes, hold: &[(ItemDesignId, u32)]) -> CraftSite {
    CraftSite {
        ship: Entity::PLACEHOLDER,
        partner: None,
        prices: Default::default(),
        sources: vec![CraftSourceType::Ship],
        stocks: CraftStocks {
            ship: aboard(recipes),
            stocks: vec![hold.iter().cloned().collect()],
            own_cr: 100,
            ..default()
        },
        speed: CraftSpeed::default(),
        load_g: (0, 400_000),
        free_g: 400_000,
    }
}

#[test]
fn a_priced_plan_that_cannot_queue_keeps_its_blocker_and_unpriced_buys() {
    let items = test_items();
    let rounds = ship_rounds();
    let recipes = GameRecipes::new([rounds.clone()]);
    let ore = ItemDesignId::from("base/IronOre");
    let stone = ItemDesignId::from("base/StoneOre");
    let mut site = hold_site(&recipes, &[(stone.clone(), 1)]);
    let offer = CraftOffer {
        price: items.design(&ore).reference_price(),
        stock: 1,
    };
    site.stocks.market.insert(ore.clone(), offer);
    let price = offer.price.buy_cr(1);
    assert_eq!(
        ingredient_availability(&recipes, &rounds, &items, &site, 1, 0),
        [
            RecipeTallyType::Availability {
                total: 1,
                have: 0,
                buy: 1,
                craft: 0
            },
            RecipeTallyType::Availability {
                total: 1,
                have: 1,
                buy: 0,
                craft: 0
            },
        ]
    );
    let availability = ingredient_availability(&recipes, &rounds, &items, &site, 1, 0);
    let card = card_view(
        &recipes,
        &rounds,
        &items,
        &site,
        (1, 0, &availability),
        "",
        &InterfaceIcons::blank(),
    );
    // The bought ore's hover is its item card alone: the row's tally and
    // the plan carry the counts, so no source split and no market block.
    assert_eq!(
        card.presentation.recipes[0].needs[0]
            .card
            .as_ref()
            .unwrap()
            .blocks,
        []
    );

    let assert_blocked = |site: &CraftSite, pending_g, reason| {
        assert!(!craft_fits(&recipes, &rounds, &items, site, pending_g, 1));
        assert_eq!(
            card_plan(
                &recipes,
                (&rounds, 1),
                &items,
                site,
                (pending_g, &InterfaceIcons::blank())
            ),
            (CardPlanType::Blocked(reason), None)
        );
    };

    site.stocks.own_cr = 1;
    assert_blocked(&site, 0, CraftBlockerType::Credits(price - 1));
    site.stocks.own_cr = 100;
    site.stocks.station_cr = Some(u32::MAX);
    assert_blocked(&site, 0, CraftBlockerType::CreditOverflow);
    site.stocks.station_cr = Some(0);
    assert_blocked(&site, site.load_g.1, CraftBlockerType::CargoRoom);

    site.stocks.stocks[0].remove(&stone);
    assert_blocked(&site, 0, CraftBlockerType::Inputs);
}

#[test]
fn an_ingredient_hovers_the_same_authored_recipe_in_live_and_authored_rows() {
    let mut app = craft_app();
    app.insert_resource(GameRecipes::new([
        ship_hull_from_plate(),
        ship_iron_plate(),
    ]));
    let ship = spawn_player(app.world_mut());
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [(ItemDesignId::from("base/IronOre"), 1)],
    ));
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(ship_hull_from_plate().id));
    app.update();
    app.update();
    assert_eq!(app.world().resource::<CraftRuntime>().batches(), 0);
    let card = app
        .world()
        .resource::<CraftRuntime>()
        .view
        .card
        .as_ref()
        .and_then(Option::as_ref)
        .unwrap();
    let items = test_items();
    assert_eq!(card.plan, CardPlanType::Blocked(CraftBlockerType::Inputs));
    let [requested] = card.presentation.recipes.as_slice() else {
        panic!("only the requested batch is shown");
    };
    assert_eq!(requested.over, "4 s");
    let need = &requested.needs[0];
    assert_eq!(need.name, "Iron plate");
    assert!(need.is_short());
    let hover = need.card.as_ref().expect("the input has an item hover");
    assert_eq!(
        hover.item.about,
        items.design(&ItemDesignId::from("base/IronPlate")).about
    );
    let RecipePlanOutputType::Count(out) = &requested.out else {
        panic!("the requested row has a counted output");
    };
    assert_eq!(out.need, 1);
    assert!(matches!(
        requested.needs[0].tally,
        RecipeTallyType::Availability { have: 0, .. }
    ));
    assert!(hover.blocks.is_empty());
    let [recipe] = hover.recipes.as_slice() else {
        panic!("the hover shows one original batch");
    };
    assert!(recipe.credit.is_none());
    assert_eq!(recipe.over, "6 s");
    let [ore] = recipe.needs.as_slice() else {
        panic!("only iron ore makes iron plate");
    };
    assert_eq!(ore.name, "Iron ore");
    assert_eq!(ore.need, 2);
    assert_eq!(ore.tally, RecipeTallyType::Count);
    assert_eq!(
        ore.card.as_ref().map(|card| card.item.name.as_str()),
        Some("Iron ore")
    );
    assert!(
        matches!(&recipe.out, RecipePlanOutputType::Count(out) if out.name == "Iron plate" && out.need == 1)
    );

    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &items,
        400_000,
        [(ItemDesignId::from("base/IronOre"), 2)],
    ));
    app.update();
    let world = app.world_mut();
    let chain = named(world, CRAFT_CHAIN);
    let mut stack = vec![chain];
    let mut hovers = BTreeMap::new();
    while let Some(node) = stack.pop() {
        if let Some(card) = world.get::<TooltipCard>(node) {
            hovers.insert(card.item.name.as_str(), &card.recipes);
        }
        if let Some(children) = world.get::<Children>(node) {
            stack.extend(children.iter());
        }
    }
    assert!(hovers["Iron ore"].is_empty());
    let now = &hovers["Iron plate"][0];
    assert_eq!(now.over, "6 s");
    assert!(!now.needs[0].is_short());
}

/// Every text and text span under `root` as drawn, depth first, with no
/// empty runs, hover panels or hidden copies.
fn printed(world: &World, root: Entity) -> Vec<String> {
    let mut runs = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        if world.get::<Visibility>(entity) == Some(&Visibility::Hidden)
            || world.get::<nova_ui::widget::TooltipPanel>(entity).is_some()
        {
            continue;
        }
        let run = world
            .get::<Text>(entity)
            .map(|text| &text.0)
            .or_else(|| world.get::<TextSpan>(entity).map(|span| &span.0));
        if let Some(run) = run.filter(|run| !run.is_empty()) {
            runs.push(run.clone());
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter().rev());
        }
    }
    runs
}

/// The count spans under `root` drawn in the danger tone, depth first.
fn red_counts(world: &World, root: Entity) -> Vec<String> {
    let mut counts = Vec::new();
    let mut stack = vec![root];
    while let Some(entity) = stack.pop() {
        let span = world.get::<TextSpan>(entity);
        let tone = world.get::<nova_ui::widget::ThemedText>(entity);
        if let (Some(span), Some(tone)) = (span, tone) {
            if tone.color == UiColorType::Danger && span.0 != " × " {
                counts.push(span.0.clone());
            }
        }
        if let Some(children) = world.get::<Children>(entity) {
            stack.extend(children.iter().rev());
        }
    }
    counts
}

/// The runs a recipe plan prints for `steps`, as [`printed`] reads them.
fn plan_runs(steps: &[PlanStepView]) -> Vec<String> {
    let line = |line: &PlanLineView| [line.count.clone(), " × ".to_string(), line.item.clone()];
    steps
        .iter()
        .flat_map(|step| {
            step.needs
                .iter()
                .flat_map(line)
                .chain(step.credit.clone())
                .chain(Some(step.time.clone()).filter(|time| !time.is_empty()))
                .chain(step.makes.iter().flat_map(line))
        })
        .collect()
}

/// The Craft panel's export as the channel reads it.
fn observed_card(world: &World) -> CraftCardView {
    world
        .resource::<CraftRuntime>()
        .observe(true)
        .1
        .expect("a recipe is picked")
}

/// The export of a picked recipe is the panel as drawn: with only ore
/// aboard, a repair kit's Recipe reads its plates and panel amber, the
/// CRAFTING PLAN lists the panel then the plate steps with their batch
/// times, and the totals are the drawn ones. With no stone ore aboard, PDC
/// rounds read their stone `0/1` in red, no plan shows and the totals read
/// `-` for the reason their hover gives. Each Craft row's hover facts are
/// the ones its card prints.
#[test]
fn the_craft_export_reads_the_drawn_plan_totals_and_row_hovers() {
    let mut app = craft_app();
    app.insert_resource(GameRecipes::new([
        ship_rounds(),
        ship_plate(),
        ship_panel(),
        ship_kit(),
    ]));
    let ship = spawn_player(app.world_mut());
    app.world_mut().entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [(ItemDesignId::from("base/IronOre"), 8)],
    ));
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(ship_kit().id));
    app.update();
    app.update();

    let world = app.world_mut();
    let card = observed_card(world);
    let recipe = named(world, CRAFT_RECIPE);
    let chain = named(world, CRAFT_CHAIN);
    let world = app.world();
    assert_eq!(printed(world, recipe), plan_runs(&card.recipe));
    assert_eq!(printed(world, chain), plan_runs(&card.plan));
    assert_eq!(
        card.recipe[0]
            .needs
            .iter()
            .map(|line| (line.count.as_str(), line.sourced, line.short))
            .collect::<Vec<_>>(),
        [("0/2", true, false), ("0/1", true, false)]
    );
    assert_eq!(
        card.plan
            .iter()
            .map(|step| (step.makes[0].item.as_str(), step.time.as_str()))
            .collect::<Vec<_>>(),
        [("Panel", "6 s"), ("Hull plate", "32 s")]
    );
    assert_eq!(card.blocked, None);
    let world = app.world_mut();
    let foot = world
        .query_filtered::<Entity, With<CardFoot>>()
        .single(world)
        .expect("the Craft panel has one foot");
    let figures: Vec<String> = card
        .totals
        .iter()
        .flat_map(|fact| match fact.unit.as_str() {
            "" => [fact.label.clone(), fact.value.clone()],
            unit => [fact.label.clone(), format!("{} {unit}", fact.value)],
        })
        .collect();
    assert_eq!(printed(world, foot), figures);

    let (list, _) = world.resource::<CraftRuntime>().observe(true);
    let list = list.expect("the Craft list is built");
    for row in &list.rows {
        let entity = named(world, &row.row);
        let card = world
            .get::<TooltipCard>(entity)
            .expect("a Craft row hovers");
        let drawn: Vec<FactView> = card.item.facts.iter().map(FactView::of).collect();
        assert!(!drawn.is_empty(), "{}", row.row);
        assert_eq!(row.facts, drawn, "{}", row.row);
    }

    world.entity_mut(ship).insert(ShipInventory::new(
        &test_items(),
        400_000,
        [(ItemDesignId::from("base/IronOre"), 4)],
    ));
    world.resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(ship_rounds().id));
    app.update();
    app.update();
    let world = app.world_mut();
    let card = observed_card(world);
    let recipe = named(world, CRAFT_RECIPE);
    let world = app.world();
    assert_eq!(printed(world, recipe), plan_runs(&card.recipe));
    assert_eq!(red_counts(world, recipe), ["0/1"]);
    assert_eq!(
        card.recipe[0]
            .needs
            .iter()
            .map(|line| (line.item.as_str(), line.count.as_str(), line.short))
            .collect::<Vec<_>>(),
        [("Iron ore", "1", false), ("Stone ore", "0/1", true)]
    );
    assert!(card.plan.is_empty());
    assert!(!world.iter_entities().any(|entity| entity
        .get::<Name>()
        .is_some_and(|name| name.as_str() == CRAFT_CHAIN)));
    assert_eq!(
        card.totals
            .iter()
            .map(|fact| (fact.label.as_str(), fact.value.as_str()))
            .collect::<Vec<_>>(),
        [("Total time", "-"), ("Total cost", "-")]
    );
    assert_eq!(
        card.blocked.as_deref(),
        Some("Required materials cannot be obtained.")
    );
}

/// Undocked, a station recipe the Craft list does not show is neither a
/// Craft row of the export nor, picked, its Craft panel.
#[test]
fn the_craft_export_omits_a_recipe_the_list_does_not_show() {
    let mut app = craft_app();
    spawn_player(app.world_mut());
    app.world_mut().resource_mut::<InventoryRuntime>().selected =
        Some(InventoryPickType::Recipe(station_slug().id));
    app.update();
    app.update();
    let world = app.world_mut();
    assert!(!listed(world, &station_slug().id));
    let (list, card) = world.resource::<CraftRuntime>().observe(true);
    let rows: Vec<String> = list
        .expect("the Craft list is built")
        .rows
        .into_iter()
        .map(|row| row.row)
        .collect();
    assert!(!rows.is_empty());
    assert!(
        !rows.contains(&craft_row_name(&station_slug().id)),
        "{rows:?}"
    );
    assert_eq!(card, None);
}

/// With the Craft view closed (no `CraftHead`), `update_craft_view` clears a
/// populated view once and leaves `CraftRuntime` unchanged on subsequent
/// closed frames.
#[test]
fn closed_craft_view_clears_once_without_marking_runtime_changed() {
    let mut app = craft_app();
    spawn_player(app.world_mut());
    app.update();
    assert!(
        app.world().resource::<CraftRuntime>().view.body.is_some(),
        "open Craft view populates the view cache"
    );

    let heads: Vec<Entity> = app
        .world_mut()
        .query_filtered::<Entity, With<CraftHead>>()
        .iter(app.world())
        .collect();
    for head in heads {
        app.world_mut().entity_mut(head).despawn();
    }

    // First closed update clears the cached CraftView.
    app.update();
    assert!(
        app.world().resource::<CraftRuntime>().view.body.is_none(),
        "closing clears the cached CraftView"
    );

    // Subsequent closed frames must not mark CraftRuntime changed.
    let changed_before = app
        .world()
        .get_resource_ref::<CraftRuntime>()
        .unwrap()
        .last_changed();
    app.update();
    app.update();
    let changed_after = app
        .world()
        .get_resource_ref::<CraftRuntime>()
        .unwrap()
        .last_changed();
    assert_eq!(
        changed_after, changed_before,
        "closed frames do not write CraftRuntime::view again"
    );
}
