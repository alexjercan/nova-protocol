//! End-to-end proof of `.nova` bundle loading and compilation through Bevy's
//! real `AssetServer` (`CatalogLoader` -> `BundleAssetLoader` ->
//! `NovaAssetLoader`) and `nova_assets`'s production `register_bundles` merge.

use std::collections::BTreeMap;

use bevy::prelude::*;
use fixture::{
    assert_refused, load_catalog_and_merge, refused, write_asset, write_base_and_frontier,
    write_base_nova_bundle,
};
use nova_assets::{prelude::*, test_support as fixture};
use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_gameplay::prelude::{
    ClusterType, EncounterPlayerType, EncounterSpawnOverrides, EncounterType, GameCargoTables,
    GameEncounters, GameHullRepairs, GameItems, GameJobDesigns, GameNovaWorld, GamePricingConsts,
    GameRecipes, GameResearchTree, ItemDesignId, Job, JobId, JobReward, JobType, RecipeOutput,
    RepairOnUse, ResearchCostLine, ResearchEffectType, ResearchStatType, TraderMarket,
};
use nova_lang::prelude::SlashId;
use nova_scenario::prelude::{
    goal_progress, resolve_ship_design, ContentIssues, EventActionConfig, EventConfig,
    GameScenarios, GameShipDesigns, GameStartRoles, GameStationDesigns, GoalFacts,
    ScenarioObjectKind, ShipDesignSource, StationDesignSource,
};
use nova_ship::prelude::{GameSections, GameStyles, SectionKind};
use tempfile::TempDir;

#[test]
fn remerging_refused_or_empty_hull_repairs_clears_the_rules() {
    use bevy::ecs::system::RunSystemOnce;
    use nova_lang::ast::Decl;
    use nova_modding::prelude::NovaFileAsset;

    let tmp = TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    write_base_and_frontier(tmp.path());
    let mut app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    let mut files = app.world_mut().resource_mut::<Assets<NovaFileAsset>>();
    // Leave only the optional mod's rules, so refusing it has nothing to publish.
    let mut frontier = None;
    for (id, asset) in files.iter_mut() {
        if asset.0.decls.iter().any(|decl| {
            matches!(decl, Decl::HullRepair(rule)
            if rule.target.to_string() == "frontier/*")
        }) {
            frontier = Some((id, asset.0.clone()));
        } else {
            asset
                .0
                .decls
                .retain(|decl| !matches!(decl, Decl::HullRepair(_)));
        }
    }
    let (id, good) = frontier.expect("frontier authors repair rules");
    let remerge = |app: &mut App, file| {
        app.world_mut()
            .resource_mut::<Assets<NovaFileAsset>>()
            .get_mut(id)
            .expect("the loaded .nova file")
            .0 = file;
        app.world_mut()
            .run_system_once(nova_assets::register_bundles_for_test)
            .unwrap();
    };
    assert!(app.world().contains_resource::<GameHullRepairs>());
    let mut empty = good.clone();
    empty
        .decls
        .retain(|decl| !matches!(decl, Decl::HullRepair(_)));
    remerge(&mut app, empty);
    assert!(app.world().contains_resource::<GameNovaWorld>());
    assert!(!app.world().contains_resource::<GameHullRepairs>());

    remerge(&mut app, good.clone());
    assert!(app.world().contains_resource::<GameHullRepairs>());
    let mut invalid = good;
    invalid
        .decls
        .iter_mut()
        .find_map(|decl| match decl {
            Decl::HullRepair(rule) => Some(rule),
            _ => None,
        })
        .expect("a frontier rule")
        .item = SlashId::new("base/missing_plate");
    remerge(&mut app, invalid);
    assert_refused(&app, "frontier", "unknown_item");
    assert!(app.world().contains_resource::<GameNovaWorld>());
    assert!(!app.world().contains_resource::<GameHullRepairs>());
}

#[test]
fn a_refused_item_use_does_not_replace_the_base_repair() {
    let tmp = TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    write_base_and_frontier(tmp.path());
    let path = "mods/frontier/frontier.nova";
    let mut source = std::fs::read_to_string(tmp.path().join(path)).unwrap();
    source.push_str(
        r#"
world {
  on OnItemUsed {
    filter item(id = base/repair_kit)
    repair_section(target = most_damaged, health = 50, duration = 61s)
  }
}
"#,
    );
    write_asset(tmp.path(), path, &source);
    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    assert_refused(&app, "frontier", "unsupported_global_action");
    let world = app.world().resource::<GameNovaWorld>();
    assert_eq!(
        world
            .rules_for("", true)
            .item_use(&"base/repair_kit".into()),
        Some(&RepairOnUse {
            health: 40.0,
            duration_secs: 1.0,
        })
    );
}

#[test]
fn scope_overlap_refuses_the_bundle_that_authors_the_local_rule() {
    let tmp = TempDir::new_in(env!("CARGO_MANIFEST_DIR")).unwrap();
    write_base_and_frontier(tmp.path());
    let path = "mods/frontier/frontier.nova";
    let mut source = std::fs::read_to_string(tmp.path().join(path)).unwrap();
    source.push_str(
        r#"
scenario frontier/overlap {
  name = "Overlap"
  description = "The same repair in both scopes."
  role = chapter
  cubemap = "skyboxes/test.ktx2"
  world = generated(seed = none, bounds = none, extent = unbounded)
  on OnItemUsed {
    filter item(id = base/repair_kit)
    repair_section(target = most_damaged, health = 50, duration = 1s)
  }
}
"#,
    );
    write_asset(tmp.path(), path, &source);
    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    assert_refused(&app, "frontier", "scope_overlap");
    assert!(!app
        .world()
        .resource::<GameScenarios>()
        .contains_key("frontier/overlap"));
    let nova = app.world().resource::<GameNovaWorld>();
    assert!(nova
        .rules_for("", true)
        .item_use(&"base/repair_kit".into())
        .is_some());
}

#[test]
fn research_effects_and_scenario_handlers_reach_the_live_catalogs() {
    let tmp = tempfile::tempdir_in(env!("CARGO_MANIFEST_DIR")).expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    let research_path = "base/research.nova";
    let research = std::fs::read_to_string(tmp.path().join(research_path)).unwrap();
    write_asset(
        tmp.path(),
        research_path,
        &research.replace(
            "unlock_recipe(base/steel),",
            "unlock_recipe(base/steel), mod_stat(storage_cap, 15%), salvage_recovery(25%),",
        ),
    );
    let scenario_path = "mods/frontier/frontier.nova";
    let frontier = std::fs::read_to_string(tmp.path().join(scenario_path)).unwrap();
    write_asset(
        tmp.path(),
        scenario_path,
        &(frontier
            + r#"

cargo frontier/test_stock {
  credits = 250
  items = [{ item = base/iron_plate, qty = 4 }]
}

scenario frontier/belt_convoy {
  name = "Belt Convoy"
  description = "Patrol the station approach."
  role = chapter
  cubemap = "skyboxes/belt.ktx2"
  world = void(interface = [map, hull, inventory])
  on OnStart once start {
    spawn_light(id = "sun", dir = (-0.4, -0.8, -0.4))
    spawn_ship(id = "player", ship = base/courier, style = base/industrial, controller = player, pos = (0, 0, 0))
    spawn_station(id = "outpost", station = base/outpost, style = base/industrial, cargo = frontier/test_stock, pos = (0, 0, -2400))
    spawn_ship(id = "raider", ship = base/courier, controller = ai(engage_delay = 6s), pos = (600, 150, -3200))
    spawn_station(id = "bare_outpost", station = base/outpost, pos = (2400, 0, -2400))
  }
  on OnDamage once raider_collapse {
    filter entity(id = "raider"), expr(hp_fraction <= 0.15)
    destroy_ship(id = "raider")
  }
  on OnDestroyed once raider_down {
    filter id("raider")
    outcome(victory, message = "Approach clear.")
  }
}
"#),
    );
    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    let world = app.world();
    let issues = world.resource::<ContentIssues>();
    for id in [NOVA_WORLD_ISSUES_KEY, "frontier/belt_convoy"] {
        assert!(
            issues.errors(id).is_empty(),
            "{id}: {:?}",
            issues.errors(id)
        );
    }
    let research = world
        .resource::<GameResearchTree>()
        .get(&"base/metallurgy".into())
        .unwrap();
    assert!(research.effects.contains(&ResearchEffectType::Bonus {
        stat: ResearchStatType::StorageCap,
        percent: 15
    }));
    assert!(research
        .effects
        .contains(&ResearchEffectType::SalvageRecovery { percent: 25 }));
    let scenario = &world.resource::<GameScenarios>().0["frontier/belt_convoy"];
    let [start, damage, destroyed] = scenario.events.as_slice() else {
        panic!("expected three ordered handlers")
    };
    assert_eq!(start.name, EventConfig::OnStart);
    assert_eq!(start.once, Some("start".into()));
    assert_eq!(damage.name, EventConfig::OnDamage);
    assert_eq!(damage.filters.len(), 2);
    assert!(matches!(
        damage.actions.as_slice(),
        [EventActionConfig::DestroyShip(_)]
    ));
    assert_eq!(destroyed.name, EventConfig::OnDestroyed);
    let [_, EventActionConfig::SpawnScenarioObject(player), EventActionConfig::SpawnScenarioObject(station), EventActionConfig::SpawnScenarioObject(raider), EventActionConfig::SpawnScenarioObject(bare_outpost)] =
        start.actions.as_slice()
    else {
        panic!("expected five ordered spawn actions")
    };
    let ScenarioObjectKind::Spaceship(player) = &player.kind else {
        panic!("expected player ship")
    };
    assert!(matches!(player.design, ShipDesignSource::Inline(_)));
    assert_eq!(player.look.style.as_deref(), Some("base/industrial"));
    let ScenarioObjectKind::Station(station) = &station.kind else {
        panic!("expected station")
    };
    assert!(matches!(station.design, StationDesignSource::Inline(_)));
    assert_eq!(station.look.style.as_deref(), Some("base/industrial"));
    let ScenarioObjectKind::Spaceship(raider) = &raider.kind else {
        panic!("expected raider ship")
    };
    assert!(raider.look.is_bare());
    let ScenarioObjectKind::Station(bare_outpost) = &bare_outpost.kind else {
        panic!("expected bare station")
    };
    assert!(bare_outpost.look.is_bare());
    assert_eq!(station.credits, 250);
    let plate = ItemDesignId::from("base/iron_plate");
    assert_eq!(
        station.inventory.stacks().collect::<Vec<_>>(),
        [(&plate, 4)]
    );
}

#[test]
fn a_shorthand_ship_or_station_with_an_unknown_style_refuses_its_mod() {
    for (kind, design) in [("ship", "base/courier"), ("station", "base/outpost")] {
        let tmp = TempDir::new().expect("create temp asset dir");
        write_base_and_frontier(tmp.path());
        let controller = if kind == "ship" {
            ", controller = ai()"
        } else {
            ""
        };
        let path = "mods/frontier/frontier.nova";
        let frontier = std::fs::read_to_string(tmp.path().join(path)).unwrap();
        write_asset(
            tmp.path(),
            path,
            &format!(
                r#"{frontier}
scenario frontier/bad_look {{
  name = "Bad Look"
  description = "The named style is not installed."
  cubemap = "skyboxes/belt.ktx2"
  world = void(interface = [map, hull])
  on OnStart {{
    spawn_{kind}(id = "bad", {kind} = {design}, style = base/missing{controller}, pos = (0, 0, 0))
  }}
}}
"#
            ),
        );
        let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
        assert_refused(&app, "frontier", "unknown style 'base/missing'");
        assert!(!app
            .world()
            .resource::<GameScenarios>()
            .0
            .contains_key("frontier/bad_look"));
    }
}

#[test]
fn a_timed_section_recipe_refuses_its_mod() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    let path = "mods/frontier/frontier.nova";
    let authored = std::fs::read_to_string(tmp.path().join(path)).unwrap();
    write_asset(
        tmp.path(),
        path,
        &authored.replace(
            "recipe frontier/assemble_ion_thruster {",
            "recipe frontier/assemble_ion_thruster {\n  duration = 1s",
        ),
    );

    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    assert_refused(&app, "frontier", "timed_section_recipe");
    let world = app.world().resource::<GameNovaWorld>();
    assert!(world
        .sections
        .keys()
        .all(|id| id.as_str().starts_with("base/")));
}

#[test]
fn a_zero_or_missing_item_recipe_duration_refuses_its_mod_while_positive_loads() {
    let alloy_item = r#"
item frontier/alloy_bar {
  name = "Alloy Bar"
  description = "Bar"
  category = material
  mass_g = 200
  target_price_cr = 10
}
"#;
    for (label, recipe_block) in [
        (
            "zero duration",
            r#"recipe frontier/alloy_bar {
  inputs { base/iron_ore = 2 }
  outputs { item frontier/alloy_bar = 1 }
  duration = 0s
}"#,
        ),
        (
            "missing duration",
            r#"recipe frontier/alloy_bar {
  inputs { base/iron_ore = 2 }
  outputs { item frontier/alloy_bar = 1 }
}"#,
        ),
    ] {
        let tmp = TempDir::new().expect("create temp asset dir");
        write_base_and_frontier(tmp.path());
        let path = "mods/frontier/frontier.nova";
        let authored = std::fs::read_to_string(tmp.path().join(path)).unwrap();
        write_asset(
            tmp.path(),
            path,
            &format!("{authored}\n{alloy_item}\n{recipe_block}\n"),
        );

        let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
        assert_refused(&app, "frontier", "invalid_duration");
        assert!(
            !app.world()
                .resource::<GameNovaWorld>()
                .recipes
                .keys()
                .any(|id| id.as_str().starts_with("frontier/")),
            "{label}: refused mod recipes stay out of GameNovaWorld"
        );
    }

    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_and_frontier(tmp.path());
    let path = "mods/frontier/frontier.nova";
    let authored = std::fs::read_to_string(tmp.path().join(path)).unwrap();
    write_asset(
        tmp.path(),
        path,
        &format!(
            "{authored}\n{alloy_item}\nrecipe frontier/alloy_bar {{\n  inputs {{ base/iron_ore = 2 }}\n  outputs {{ item frontier/alloy_bar = 1 }}\n  duration = 2s\n}}\n"
        ),
    );
    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);
    assert!(
        app.world()
            .resource::<GameRecipes>()
            .get(&"frontier/alloy_bar".into())
            .is_some_and(|recipe| recipe.duration_secs == Some(2.0)),
        "positive item recipe duration loads into GameRecipes"
    );
}

#[test]
fn nova_bundles_load_through_asset_server_and_compile_game_nova_world() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_and_frontier(tmp.path());

    let app = load_catalog_and_merge(tmp.path(), &["base", "frontier"]);

    let issues = app.world().resource::<ContentIssues>();
    assert!(
        issues.errors(NOVA_WORLD_ISSUES_KEY).is_empty(),
        "expected no .nova world errors, got {:?}",
        issues.errors(NOVA_WORLD_ISSUES_KEY)
    );

    for id in ["base/courier", "base/outpost", "frontier/ion_thruster"] {
        assert!(
            issues.errors(id).is_empty(),
            "{id}: {:?}",
            issues.errors(id)
        );
    }
    let cargo = app.world().resource::<GameCargoTables>();
    let station = cargo
        .get(&"base/station_trade".into())
        .expect("base station cargo was projected");
    assert!(!station.items.is_empty());
    let roles = app.world().resource::<GameStartRoles>();
    let role = roles.get_role(&"frontier/hunter".into()).unwrap();
    assert_eq!(role.goal.steps[0].job.as_str(), "frontier/raider_bounty");
    assert_eq!(role.goal.steps[0].count, 3);
    assert!(
        issues.errors("frontier/hunter").is_empty(),
        "{:?}",
        issues.errors("frontier/hunter")
    );
    let poster = GeneratedBodyId::new(SectorCoord::ORIGIN, "station", 0);
    let completed = [0, 1, 2].map(|slot| Job {
        id: JobId::slot(poster.clone(), slot, 0),
        job_id: Some("frontier/raider_bounty".into()),
        kind: JobType::Bounty {
            hull: GeneratedBodyId::new(SectorCoord::ORIGIN, "target", slot),
            hull_name: "Frontier Raider".into(),
        },
        target: poster.clone(),
        leg_m: 8000,
        threat: 2,
        item_ask_cr: 0,
        target_sections: 12,
        reward: JobReward::flat(4200),
    });
    let progress = goal_progress(
        &role.name,
        &role.goal,
        &GoalFacts {
            completed: &completed,
            owned_stations: 0,
            designs: app.world().resource::<GameJobDesigns>(),
            hulls_taken: 0,
        },
    );
    assert!(progress.steps[0].line.is_met());
    assert_eq!(progress.steps[0].reward_cr, 4200);
    let sections = app.world().resource::<GameSections>();
    let ion = sections.get_section("frontier/ion_thruster").unwrap();
    assert!(matches!(&ion.kind, SectionKind::Thruster(cfg) if cfg.magnitude == 42.0));
    assert_eq!(ion.base.strip_yield, None);
    assert_eq!(ion.base.strip_keep, None);
    let thruster = sections.get_section("base/thruster").unwrap();
    assert_eq!(thruster.base.strip_yield, Some(0.6));
    assert_eq!(
        thruster.base.strip_keep,
        Some(ItemDesignId::from("base/thruster_nozzle"))
    );
    let turret = sections.get_section("base/turret").unwrap();
    assert_eq!(turret.kind.reload_item(), Some(&"base/ammo_slug".into()));
    assert!(matches!(&turret.kind, SectionKind::Turret(cfg) if cfg.projectile_lifetime == 0.6));
    let recipes = app.world().resource::<GameRecipes>();
    let ion_recipe = recipes.section_recipe("frontier/ion_thruster").unwrap();
    assert_eq!(
        ion_recipe.inputs,
        [("frontier/ion_core".into(), 1), ("base/steel".into(), 2)]
    );
    assert_eq!(ion_recipe.duration_secs, None);
    assert_eq!(
        ion_recipe.output,
        RecipeOutput::Section("frontier/ion_thruster".into())
    );
    for (id, duration) in [("base/iron_plate", 6.0), ("base/steel", 12.0)] {
        let recipe = recipes.get(&id.into()).unwrap();
        assert_eq!(recipe.output, RecipeOutput::Item(id.into(), 1));
        assert_eq!(recipe.duration_secs, Some(duration));
    }
    let research = app.world().resource::<GameResearchTree>();
    assert!(research
        .get(&"base/metallurgy".into())
        .unwrap()
        .effects
        .contains(&ResearchEffectType::UnlockRecipe("base/steel".into()),));
    assert!(research
        .get(&"base/propulsion".into())
        .unwrap()
        .effects
        .contains(&ResearchEffectType::UnlockRecipe(
            "base/assemble_thruster".into()
        ),));
    let ion_drives = research.get(&"frontier/ion_drives".into()).unwrap();
    assert_eq!(ion_drives.needs, vec!["base/propulsion".into()]);
    assert_eq!(
        ion_drives.costs,
        vec![
            ResearchCostLine {
                item: ItemDesignId::from("base/research_pack"),
                count: 10,
                duration_secs: 20.0,
            },
            ResearchCostLine {
                item: ItemDesignId::from("frontier/ion_core"),
                count: 4,
                duration_secs: 30.0,
            },
        ]
    );
    let places = research.layout(recipes);
    assert_eq!(
        places
            .iter()
            .map(|p| (p.node.as_str(), p.band, p.depth))
            .collect::<Vec<_>>(),
        [
            ("base/metallurgy", 1, 0),
            ("base/propulsion", 3, 1),
            ("frontier/ion_drives", 3, 2),
        ]
    );
    assert_eq!(
        research.node_advancement(&"base/propulsion".into()),
        Some(0.5)
    );
    assert_eq!(research.node_advancement(&ion_drives.id), Some(1.0));
    assert_eq!(
        research.section_advancement(recipes, "base/thruster"),
        Some(0.5)
    );
    assert_eq!(
        research.section_advancement(recipes, "frontier/ion_thruster"),
        Some(1.0)
    );
    assert!(!research.recipe_unlocked(&"base/assemble_thruster".into(), &Default::default()));
    for opener in ["base/propulsion", "frontier/ion_drives"] {
        let held = [opener.into()].into();
        assert!(research
            .sections(recipes, &held)
            .iter()
            .any(|id| id == "base/thruster"));
        assert!(research.recipe_unlocked(&"base/thruster_nozzle".into(), &held));
    }

    let styles = app.world().resource::<GameStyles>();
    let style = styles.get_style("base/industrial").unwrap();
    assert_eq!(
        style.palette.top.color,
        Color::LinearRgba(LinearRgba::new(0.2, 0.15, 0.05, 1.0))
    );
    assert_eq!(style.fixtures[0].id, "antenna");
    assert_eq!(style.greeble_rules.greebles[0].max_count, Some(3));
    let ships = app.world().resource::<GameShipDesigns>();
    let ship = ships.get_design(&"base/courier".into()).unwrap();
    let gun = &ship.design.sections[2];
    assert_eq!(gun.position, Vec3::Y);
    assert!((gun.rotation * Vec3::Z).abs_diff_eq(Vec3::X, 1e-6));
    let stations = app.world().resource::<GameStationDesigns>();
    let station = stations.get_design(&"base/outpost".into()).unwrap();
    let (resolved_station, station_errors) = resolve_ship_design(
        &ShipDesignSource::Inline(station.design.hull.clone()),
        &GameShipDesigns::default(),
        app.world().resource::<GameSections>(),
    );
    assert!(station_errors.is_empty(), "{station_errors:?}");
    assert_eq!(resolved_station.cargo_capacity_g(), 100_000);
    assert_eq!(station.design.research, vec!["base/metallurgy".into()]);
    let encounters = app.world().resource::<GameEncounters>();
    let ambush = &encounters.0[&"base/ambush".into()];
    assert_eq!(
        (ambush.weight, ambush.player, &ambush.kind),
        (
            5,
            EncounterPlayerType::Armed,
            &EncounterType::Ambush(EncounterSpawnOverrides {
                ship: Some("base/courier".into()),
                style: Some("base/industrial".into()),
                cargo: Some("base/station_trade".into()),
            })
        )
    );
    let roles = app.world().resource::<GameStartRoles>();
    let hunter = roles.get_role(&"frontier/hunter".into()).unwrap();
    assert_eq!(hunter.style, "base/industrial");
    assert!(hunter.cargo.is_none());

    let nova_world = app
        .world()
        .get_resource::<GameNovaWorld>()
        .expect("GameNovaWorld should be inserted after compiling .nova bundles");

    // Derived anchor price: 2 * 18 (iron_ore) + 6s * 0.5 (labor) = 39.
    assert_eq!(
        nova_world.anchor_price(&SlashId::new("base/iron_plate")),
        Some(39),
        "base/iron_plate anchor price should be derived as 39 cr"
    );
    assert_eq!(
        nova_world.anchor_price(&SlashId::new("frontier/ion_core")),
        Some(420),
        "frontier/ion_core explicit anchor price should survive compilation"
    );

    let pricing_consts = app.world().resource::<GamePricingConsts>();
    let pricing = &pricing_consts.0;
    assert_eq!(pricing.labor_rate_per_sec, 0.5);
    assert_eq!(pricing.bid_ask_spread, 0.08);
    assert_eq!(pricing.scarcity_curve, 0.8);
    assert_eq!(pricing.empty_stock_buffer, 0.3);

    // Compiled `.nova` items project into `GameItems` with their resolved anchor prices.
    let game_items = app.world().resource::<GameItems>();
    let iron_plate = game_items
        .get(&ItemDesignId::from("base/iron_plate"))
        .expect("base/iron_plate should be projected into GameItems");
    assert_eq!(iron_plate.target_price_cr, 39);
    assert_eq!(iron_plate.mass_g, 900);
    let steel = game_items
        .get(&ItemDesignId::from("base/steel"))
        .expect("base/steel should be projected into GameItems");
    assert_eq!(steel.target_price_cr, 67);
    assert_eq!(steel.mass_g, 1100);

    // Live scarcity Bid/Ask quotes for projected `.nova` items via `nova_gameplay::market::price`.
    let market = TraderMarket {
        cluster: ClusterType::AsteroidRich,
        civilization: nova_gameplay::prelude::CivilizationId {
            world_seed: 1,
            node: [0, 0, 0],
        },
        role_preference: [1.0, 0.0, 0.0, 0.0],
        target: BTreeMap::from([(iron_plate.id.clone(), 20)]),
    };
    let eq = nova_gameplay::market::price(pricing_consts, iron_plate, &market.target, 20);
    let scarce = nova_gameplay::market::price(pricing_consts, iron_plate, &market.target, 5);
    let glut = nova_gameplay::market::price(pricing_consts, iron_plate, &market.target, 40);
    assert!(
        eq.price.bid_cr < eq.price.ask_cr,
        "equilibrium spread: {eq:?}"
    );
    assert!(
        scarce.price.ask_cr > eq.price.ask_cr && scarce.price.bid_cr > eq.price.bid_cr,
        "low stock raises prices: scarce={scarce:?} eq={eq:?}"
    );
    assert!(
        glut.price.ask_cr < eq.price.ask_cr && glut.price.bid_cr < eq.price.bid_cr,
        "excess stock lowers prices: glut={glut:?} eq={eq:?}"
    );
    assert_eq!(
        nova_world
            .rules_for("", true)
            .item_use(&"base/repair_kit".into()),
        Some(&RepairOnUse {
            health: 40.0,
            duration_secs: 1.0
        })
    );
    assert!(nova_world
        .rules_for("", true)
        .item_use(&"base/iron_ore".into())
        .is_none());

    let repairs = app.world().resource::<GameHullRepairs>();
    // Wildcard hull_repair specificity: exact > mod/* > *.
    assert_eq!(
        repairs
            .resolve("base/hull")
            .expect("global wildcard matches base/hull")
            .item,
        SlashId::new("base/iron_plate")
    );
    assert_eq!(
        repairs
            .resolve("frontier/other_part")
            .expect("frontier/* matches other frontier sections")
            .item,
        SlashId::new("base/steel")
    );
    assert_eq!(
        repairs
            .resolve("frontier/ion_thruster")
            .expect("exact rule matches frontier/ion_thruster")
            .item,
        SlashId::new("frontier/ion_core")
    );
}

#[test]
fn a_nova_mod_with_an_unpriced_item_is_refused_and_the_base_world_loads() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_nova_bundle(tmp.path());
    write_asset(
        tmp.path(),
        "mods/broken/broken.bundle.nova",
        r#"bundle {
            content = ["broken.nova"],
            meta = {name = "Broken Mod", version = "0.1.0"},
        }"#,
    );
    write_asset(
        tmp.path(),
        "mods/broken/broken.nova",
        r##"
mod "broken"

item broken/mystery_orb {
  name = "Mystery Orb"
  description = "No explicit price and no crafting recipe."
  category = material
  mass_g = 250
}

cargo broken/broken_stock {
  credits = 100..200
  items = [
    { item = broken/mystery_orb, qty = 1..2 },
  ]
}

section broken/port {
  name = "Port"
  description = "Docking port."
  integrity = 100
  density = 1.0
  collider = cuboid(1, 1, 1)
  link_points = all_six_faces()
  kind = docking(capture_radius_m = 40, capture_angle_deg = 30, max_speed_mps = 5, max_angular_speed_deg_s = 20)
}

station broken/outpost {
  name = "Outpost"
  sections = [
    { id = "core", section = base/controller, pos = (0, 0, 0) },
    { id = "port", section = broken/port, pos = (1, 0, 0) },
  ]
}

faction_profile broken/market {
  name = "Market"
  roles {
    station = {
      colors = { top = ("#aaaaaa", 0.5, 0.5), wall = ("#444444", 0.7, 0.2) }
      style = base/industrial
      cargo = [broken/broken_stock]
    }
  }
}
"##,
    );
    write_asset(
        tmp.path(),
        "mods.catalog.nova",
        r#"catalog {mods = [
            {id = "base", bundle = "base/base.bundle.nova", base = true},
            {id = "broken", bundle = "mods/broken/broken.bundle.nova"},
        ]}"#,
    );

    let app = load_catalog_and_merge(tmp.path(), &["base", "broken"]);

    assert_refused(&app, "broken", "unpriced_item");
    let world = app.world().resource::<GameNovaWorld>();
    assert!(world
        .items
        .keys()
        .all(|id| id.as_str().starts_with("base/")));
    assert!(app
        .world()
        .resource::<GameCargoTables>()
        .get(&"broken/broken_stock".into())
        .is_none());
    assert!(app
        .world()
        .resource::<ContentIssues>()
        .errors(NOVA_WORLD_ISSUES_KEY)
        .is_empty());
}

#[test]
fn unrelated_nova_mods_that_override_one_item_are_both_refused() {
    let tmp = TempDir::new().expect("create temp asset dir");
    write_base_nova_bundle(tmp.path());
    write_asset(
        tmp.path(),
        "mods/mod_a/mod_a.bundle.nova",
        r#"bundle {
            content = ["mod_a.nova"],
            meta = {name = "Mod A", version = "0.1.0"},
        }"#,
    );
    write_asset(
        tmp.path(),
        "mods/mod_a/mod_a.nova",
        r#"
mod "mod_a"

item base/iron_ore {
  name = "Mod A Iron Ore"
  description = "Overrides base/iron_ore without coordinating with mod_b."
  category = material
  mass_g = 500
  target_price_cr = 20
}
"#,
    );
    write_asset(
        tmp.path(),
        "mods/mod_b/mod_b.bundle.nova",
        r#"bundle {
            content = ["mod_b.nova"],
            meta = {name = "Mod B", version = "0.1.0"},
        }"#,
    );
    write_asset(
        tmp.path(),
        "mods/mod_b/mod_b.nova",
        r#"
mod "mod_b"

item base/iron_ore {
  name = "Mod B Iron Ore"
  description = "Also overrides base/iron_ore with no dependency on mod_a."
  category = material
  mass_g = 500
  target_price_cr = 25
}
"#,
    );
    write_asset(
        tmp.path(),
        "mods.catalog.nova",
        r#"catalog {mods = [
            {id = "base", bundle = "base/base.bundle.nova", base = true},
            {id = "mod_a", bundle = "mods/mod_a/mod_a.bundle.nova"},
            {id = "mod_b", bundle = "mods/mod_b/mod_b.bundle.nova"},
        ]}"#,
    );

    let app = load_catalog_and_merge(tmp.path(), &["base", "mod_a", "mod_b"]);

    let refused: Vec<String> = refused(&app).into_iter().map(|(id, _)| id).collect();
    assert_eq!(refused, ["mod_a", "mod_b"]);
    let ore = app
        .world()
        .resource::<GameItems>()
        .design(&ItemDesignId::from("base/iron_ore"))
        .clone();
    assert_eq!(ore.target_price_cr, 18, "the base item stays");
}
