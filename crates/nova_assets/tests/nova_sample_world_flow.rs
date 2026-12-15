//! Player-flow planners against a world loaded solely from `.nova` declarations.

use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::Path,
};

use bevy::prelude::*;
use nova_assets::prelude::NOVA_WORLD_ISSUES_KEY;
use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_gameplay::{
    market::{price, quote_bulk_buy_cr, quote_bulk_sell_cr},
    prelude::*,
};
use nova_lang::prelude::SlashId;
use nova_scenario::prelude::*;
use nova_ship::prelude::*;

#[path = "support/nova.rs"]
mod fixture;

const PLAYER_FLOW: &str = r#"
section base/cargo_scoop {
  name = "Cargo Intake"
  description = "Canister scoop."
  health = 75
  density = 0.9
  collider = cuboid(1, 1, 1)
  link_points = [socket(id = "negative_y", pos = (0, -0.5, 0), normal = (0, -1, 0))]
  kind = cargo_intake(reach_m = 90, pull_speed_mps = 30, capture_gap_m = 2, aperture_width_m = 8, aperture_height_m = 6, eject_speed_mps = 15)
}

asteroid base/iron_rock {
  kind = metal
}

cargo base/ore_drop {
  items = [{ item = base/iron_ore, qty = 4 }]
}

on OnAsteroidMined {
  filter asteroid(id = base/iron_rock)
  spawn_canister(cargo = base/ore_drop)
}

job base/ore_delivery {
  name = "Ore Delivery"
  kind = delivery
  weight = 10
  items = [base/iron_ore]
  qty = 10..25
  reward_cr = round(qty * item_ask_cr * 1.35)
}

job base/first_station {
  name = "Claim First Station"
  kind = own_station
  weight = 0
  count = 1
  reward_cr = 5000
}

job base/outlaw_raid {
  name = "Hulls taken"
  kind = raid_ships
  weight = 0
  reward_cr = count * 1000
}

start_role base/prospector {
  name = "Prospector"
  icon = drill
  description = "Mine ore and establish a station."
  lore = "Independent belt driller."
  ship = base/courier
  style = base/industrial
  cargo {
    credits = 1800
    items = [
      { item = base/iron_plate, qty = 8 },
      { item = base/repair_kit, qty = 2 },
    ]
  }
  goal {
    title = "Establish Operations"
    steps = [2 x base/ore_delivery, 3 x base/outlaw_raid, 1 x base/first_station]
  }
  grants = [grant_research(base/metallurgy)]
}

cargo base/scout_kit {
  credits = 250
  items = [{ item = base/repair_kit, qty = 1 }]
}

start_role base/scout {
  name = "Scout"
  icon = star
  description = "Survey the belt."
  lore = "A courier on the first survey."
  ship = base/courier
  style = base/industrial
  cargo = base/scout_kit
  goal {
    title = "Establish Operations"
    steps = [1 x base/first_station]
  }
}

scenario base/skirmish {
  name = "Belt Skirmish"
  description = "A void test range."
  role = chapter
  cubemap = "skyboxes/belt.ktx2"
  world = void(interface = [map, inventory, hull])
}
"#;

fn write_sample_world(root: &Path) {
    fixture::write_base_and_frontier(root);
    let mut source = fs::read_to_string(root.join("base/world.nova")).unwrap();
    let gun = source.find(r#"    { id = "gun""#).unwrap();
    source.insert_str(
        gun,
        "    { id = \"scoop\", section = base/cargo_scoop, pos = (0, 1, 1), rot = (0, 180, 0) },\n",
    );
    source.push_str(PLAYER_FLOW);
    source.push_str("\nfaction_profile base/guild {\n  name = \"Miners Guild\"\n  roles {\n");
    for (role, color) in [
        ("civilian", "#7a663d"),
        ("industrial", "#5c6d7a"),
        ("scavenger", "#553f2c"),
        ("armored", "#364155"),
        ("station", "#2c535a"),
    ] {
        source.push_str(&format!(
            r##"
    {role} = {{
      colors = {{ top = ("{color}", 0.65, 0.35), wall = ("#3a352c", 0.8, 0.25) }}
      style = base/industrial
      cargo = [base/station_trade]
    }}"##,
        ));
    }
    source.push_str("\n  }\n}\n");
    fixture::write_asset(root, "base/world.nova", &source);
    fixture::add_base_art(
        root,
        &(fixture::intake_art("base/cargo_scoop") + &fixture::asteroid_art("base/iron_rock")),
    );
    let research = fs::read_to_string(root.join("base/research.nova")).unwrap().replace(
        "research base/metallurgy {",
        "research base/foundation { name = \"Foundation\", description = \"Starting knowledge.\" }\nresearch base/metallurgy {\n  needs = [base/foundation]",
    );
    fixture::write_asset(root, "base/research.nova", &research);
}

#[test]
fn a_pure_nova_world_supplies_live_player_flow_planners() {
    let root = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    write_sample_world(root.path());
    let mut app = fixture::load_catalog_and_merge(root.path(), &["base", "frontier"]);
    let target = app.world_mut().spawn_empty().id();
    let plate_id = ItemDesignId::from("base/iron_plate");
    let ore_id = ItemDesignId::from("base/iron_ore");
    let outpost = app
        .world()
        .resource::<GameStationDesigns>()
        .get_design(&"base/outpost".into())
        .unwrap()
        .design
        .hull
        .clone();
    let (resolved_outpost, outpost_errors) = resolve_ship_design(
        &ShipDesignSource::Inline(outpost),
        &GameShipDesigns::default(),
        app.world().resource::<GameSections>(),
    );
    assert!(outpost_errors.is_empty(), "{outpost_errors:?}");
    let capacity = resolved_outpost.cargo_capacity_g();
    let inventory = ShipInventory::new(
        app.world().resource::<GameItems>(),
        capacity,
        [(plate_id.clone(), 20), (ore_id.clone(), 13)],
    );
    let station = app
        .world_mut()
        .spawn((
            inventory,
            TraderMarket {
                cluster: ClusterType::AsteroidRich,
                civilization: CivilizationId {
                    world_seed: 1,
                    node: [0; 3],
                },
                role_preference: [1.0, 0.0, 0.0, 0.0],
                target: BTreeMap::from([(plate_id.clone(), 20), (ore_id.clone(), 40)]),
            },
        ))
        .id();
    let world = app.world();
    let issues = world.resource::<ContentIssues>();
    for id in [
        NOVA_WORLD_ISSUES_KEY,
        "base/prospector",
        "base/scout",
        "base/courier",
        "base/skirmish",
    ] {
        assert!(
            issues.errors(id).is_empty(),
            "{id}: {:?}",
            issues.errors(id)
        );
    }

    let cargo = world.resource::<GameCargoTables>();
    let kit = cargo
        .get(&"base/scout_kit".into())
        .expect("named cargo was projected");
    assert_eq!(kit.credits, Some((250, 250)));
    assert_eq!(kit.items[0].qty, (1, 1));
    assert_eq!(kit.items.len(), 1);
    assert!(kit.items.iter().all(|entry| entry.weight.is_none()));
    let nova = world.resource::<GameNovaWorld>();
    let role = world
        .resource::<GameStartRoles>()
        .get_role(&"base/prospector".into())
        .unwrap();
    assert_eq!(role.hull.as_str(), "base/courier");
    assert_eq!(role.icon, RoleIconType::Drill);
    assert_eq!(role.kit.credits, 1800);
    let kit = ItemDesignId::from("base/repair_kit");
    assert_eq!(
        role.kit.stock.stacks().collect::<Vec<_>>(),
        [(&plate_id, 8), (&kit, 2)]
    );
    assert_eq!(role.research_grants, ["base/metallurgy".into()]);
    assert_eq!(
        role.goal
            .steps
            .iter()
            .map(|step| (step.job.as_str(), step.count))
            .collect::<Vec<_>>(),
        [
            ("base/ore_delivery", 2),
            ("base/outlaw_raid", 3),
            ("base/first_station", 1),
        ]
    );
    let poster = GeneratedBodyId::new(SectorCoord::ORIGIN, "station", 0);
    let completed = |job_id, slot| Job {
        job_id,
        id: JobId::slot(poster.clone(), slot, 0),
        kind: JobType::Delivery {
            item: "base/iron_ore".into(),
            count: 10,
        },
        target: poster.clone(),
        leg_m: 0,
        threat: 0,
        item_ask_cr: 20,
        target_sections: 0,
        reward: JobReward::flat(270),
    };
    let jobs = [
        completed(None, 0),
        completed(Some("base/ore_delivery".into()), 1),
        completed(Some("base/ore_delivery".into()), 2),
    ];
    let evaluate = |completed| {
        goal_progress(
            &role.name,
            &role.goal,
            &GoalFacts {
                completed,
                owned_stations: 1,
                designs: world.resource::<GameJobDesigns>(),
                hulls_taken: 3,
            },
        )
    };
    let unpaid = evaluate(&jobs[..2]);
    assert_eq!(
        unpaid.steps[0].line.have, 1,
        "scripted delivery did not count"
    );
    assert!(!unpaid.steps[0].line.is_met());
    let progress = evaluate(&jobs);
    assert_eq!(
        progress
            .steps
            .iter()
            .map(|step| (step.line.have, step.reward_cr))
            .collect::<Vec<_>>(),
        [(2, 270), (3, 3000), (1, 5000)]
    );
    let scout = world
        .resource::<GameStartRoles>()
        .get_role(&"base/scout".into())
        .unwrap();
    assert_eq!(scout.kit.credits, 250);
    assert_eq!(scout.kit.stock.stacks().collect::<Vec<_>>(), [(&kit, 1)]);
    assert_eq!(
        world.resource::<GameCargoConsts>().0.hull_section_cargo_g,
        100_000
    );
    assert_eq!(
        world.resource::<GameSalvageConsts>().0.default_strip_yield,
        0.5
    );
    let scenario = &world.resource::<GameScenarios>().0["base/skirmish"];
    assert_eq!(
        scenario.world,
        ScenarioWorldType::void(&[
            InterfaceFeatureType::Map,
            InterfaceFeatureType::Inventory,
            InterfaceFeatureType::Hull
        ])
    );
    assert_eq!(scenario.cubemap.path(), Some("skyboxes/belt.ktx2"));
    let guild_id = "base/guild".into();
    let guild = world
        .resource::<GameStyles>()
        .get_palette(&guild_id)
        .unwrap();
    assert_eq!(
        guild.roles.industrial.top.color,
        Color::LinearRgba(Srgba::hex("#5c6d7a").unwrap().into())
    );
    assert_eq!(
        guild.styles.station.as_deref(),
        Some("base/industrial"),
        "a profile's station role style dresses its generated stations"
    );

    let tables = nova.asteroid_mined_tables("base/iron_rock").unwrap();
    assert_eq!(
        tables
            .iter()
            .map(|table| table.id.as_str())
            .collect::<Vec<_>>(),
        ["base/ore_drop"]
    );
    assert!(nova.asteroid_mined_tables("base/other_rock").is_none());

    let recipes = world.resource::<GameRecipes>();
    let research = world.resource::<GameResearchTree>();
    let thruster = recipes.section_recipe("base/thruster").unwrap();
    assert_eq!(research.node_depth(&"base/propulsion".into()), Some(2));
    assert_eq!(
        research.section_advancement(recipes, "base/thruster"),
        Some(2.0 / 3.0)
    );
    assert_eq!(
        research
            .layout(recipes)
            .iter()
            .find(|p| p.node.as_str() == "base/propulsion")
            .unwrap()
            .band,
        3
    );
    assert!(!research.recipe_unlocked(&thruster.id, &BTreeSet::new()));
    for unlocker in ["base/propulsion", "frontier/ion_drives"] {
        assert!(research.recipe_unlocked(&thruster.id, &[unlocker.into()].into()));
    }
    let steel = recipes.get(&"base/steel".into()).unwrap();
    let nozzle = "base/thruster_nozzle".into();
    assert!(nova.is_recipe_locked_at_start(&SlashId::new("base/steel")));
    let initial = ship_recipes(recipes, research, &BTreeSet::new());
    assert!(!initial.contains(&steel.id) && !initial.contains(&nozzle));
    let known = ship_recipes(
        recipes,
        research,
        &role.research_grants.iter().cloned().collect(),
    );
    assert!(known.contains(&steel.id));
    for opener in ["base/propulsion", "frontier/ion_drives"] {
        assert!(
            ship_recipes(recipes, research, &BTreeSet::from([opener.into()])).contains(&nozzle)
        );
    }
    let plan = plan_craft(
        recipes,
        &[(steel, 1)],
        &CraftStocks {
            ship: known,
            station: None,
            stocks: vec![BTreeMap::from([
                ("base/iron_ore".into(), 2),
                ("base/carbon".into(), 1),
            ])],
            market: BTreeMap::new(),
            station_cr: None,
            own_cr: 0,
        },
    )
    .expect("mine and refine ore into steel without a station");
    assert_eq!(plan.cost_cr(), 0);
    assert_eq!(
        plan.steps
            .iter()
            .map(|step| (step.recipe.as_str(), &step.mode))
            .collect::<Vec<_>>(),
        [
            ("base/iron_plate", &CraftModeType::Ship),
            ("base/steel", &CraftModeType::Ship)
        ]
    );
    assert_eq!(plan.steps[0].held[&ore_id], 2);
    assert_eq!(plan.steps[0].feeds, BTreeMap::from([(1, 1)]));

    let items = world.resource::<GameItems>();
    let pricing = world.resource::<GamePricingConsts>();
    let plate = items.design(&plate_id);
    let ore = items.design(&ore_id);
    assert_eq!(plate.target_price_cr, Some(39));
    let market = world.get::<TraderMarket>(station).unwrap();
    let inventory = world.get::<ShipInventory>(station).unwrap();
    let stock = inventory.count(&plate_id);
    let [scarce, equilibrium, glut] =
        [5, stock, 40].map(|stock| price(pricing, plate, &market.target, stock).unwrap().price);
    assert!(scarce.ask_cr > equilibrium.ask_cr && equilibrium.ask_cr > glut.ask_cr);
    assert!(scarce.bid_cr > equilibrium.bid_cr && equilibrium.bid_cr > glut.bid_cr);
    for quote in [scarce, equilibrium, glut] {
        assert!(quote.bid_cr < quote.ask_cr);
    }
    let buy = quote_bulk_buy_cr(pricing, plate, &market.target, stock, 4).unwrap();
    let sell = quote_bulk_sell_cr(pricing, plate, &market.target, stock - 4, 4).unwrap();
    assert!(
        sell < buy,
        "round trip sold for {sell} after buying for {buy}"
    );

    let consumables = world.resource::<GameConsumables>();
    assert!(consumables.get(&ore.id).is_none());
    let hold = ShipInventory::new(
        items,
        capacity,
        role.kit
            .stock
            .stacks()
            .map(|(id, count)| (id.clone(), count)),
    );
    let mut use_facts = ConsumableUseFacts {
        held: hold.count(&kit),
        damaged: true,
        running: false,
    };
    assert_eq!(
        plan_consumable_use(consumables.design(&kit), &use_facts),
        Ok(())
    );
    use_facts.damaged = false;
    assert_eq!(
        plan_consumable_use(consumables.design(&kit), &use_facts),
        Err(ConsumableRefusalType::NothingToRepair)
    );

    let rules = world.resource::<GameHullRepairs>();
    for (id, item, health, seconds) in [
        ("base/hull", "base/iron_plate", 35.0, 2.0),
        ("frontier/other", "base/steel", 30.0, 3.0),
        ("frontier/ion_thruster", "frontier/ion_core", 70.0, 4.0),
    ] {
        let rule = resolve_repair_rule(id, Some(rules));
        assert_eq!(rule, (item.into(), health, seconds));
        let job = RepairJob::plates(id.to_owned(), target, "HULL-1".to_owned(), 2, rule);
        assert_eq!(
            job.work,
            RepairWorkType::Plates {
                entity: target,
                item: item.into(),
                health,
                duration_secs: seconds,
                queued: 2,
                spent: 0,
                elapsed_secs: 0.0
            }
        );
    }
    let sections = world.resource::<GameSections>();
    assert_eq!(
        sections
            .get_section("base/turret")
            .unwrap()
            .kind
            .reload_item(),
        Some(&ItemDesignId::from("base/ammo_slug"))
    );
    let hull_recipe = recipes.section_recipe("base/hull").unwrap();
    assert_eq!(hull_recipe.inputs, [("base/iron_plate".into(), 4)]);
    assert_eq!(hull_recipe.duration_secs, None);
    assert_eq!(
        hull_recipe.output,
        RecipeOutput::Section("base/hull".into())
    );
    let hull = &sections.get_section("base/hull").unwrap().base;
    assert_eq!(hull.strip_yield, None);
    assert_eq!(hull.strip_keep, None);
    assert_eq!(
        section_parts_value_cr(&hull_recipe.inputs, items),
        plate.traded_price().buy_cr(4)
    );

    let quote = price(pricing, ore, &market.target, inventory.count(&ore_id)).unwrap();
    let ask = f64::from(quote.price.ask_cr);
    let designs = app.world().resource::<GameJobDesigns>();
    let raid = designs.get(&JobDesignId::from("base/outlaw_raid")).unwrap();
    assert_eq!(raid.kind, nova_lang::ast::JobKind::RaidShips);
    assert_eq!(raid.weight, 0);
    assert_eq!(
        raid.reward(&BTreeMap::from([("count", 3.0)])).unwrap(),
        3000
    );
    let delivery = designs
        .get(&JobDesignId::from("base/ore_delivery"))
        .unwrap();
    assert_eq!(delivery.kind, nova_lang::ast::JobKind::Delivery);
    assert_eq!(delivery.items, [ore_id]);
    let facts = BTreeMap::from([("qty", 17.0), ("item_ask_cr", ask)]);
    assert_eq!(
        delivery.reward(&facts).unwrap(),
        (17.0 * ask * 1.35).round() as u32
    );
    assert_eq!(
        nova.eval_job_reward(&SlashId::new("base/ore_delivery"), &facts)
            .unwrap(),
        u64::from(delivery.reward(&facts).unwrap())
    );
}
