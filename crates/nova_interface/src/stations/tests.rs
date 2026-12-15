//! The Stations list read off a world: the docked station and the owned
//! ones, never another station the chart holds.

use bevy::prelude::*;
use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_gameplay::test_support::test_items;
use nova_ship::prelude::*;
use nova_world_base::prelude::{StationLedger, StationLedgers};

use super::*;

/// What the read system saw on the last update.
#[derive(Resource, Default)]
struct Seen {
    rows: Vec<StationRowView>,
}

/// Read the list as the pane does.
fn read_stations(reads: StationsReads, mut seen: ResMut<Seen>) {
    seen.rows = reads.rows();
}

fn body(name: &str) -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::new(1, 0, 0), name, 0)
}

fn civilization() -> CivilizationId {
    CivilizationId {
        world_seed: 1,
        node: [0, 0, 0],
    }
}

/// The player docked at DOCK, owning HOME, with a chart that also found
/// ZULU, live 1.5 km out, and ALPHA, seen docked and not live.
fn stations_app() -> App {
    let mut app = App::new();
    let items = test_items();
    app.insert_resource(items.clone());
    app.init_resource::<Seen>();
    app.init_resource::<nova_scenario::prelude::OwnedHullIdAllocator>();
    app.add_systems(Update, read_stations);
    let mut ledgers = StationLedgers::default();
    ledgers.open(body("home"), StationLedger::open(0.0));
    app.insert_resource(ledgers);
    let mut chart = Chart::default();
    chart.find_station(&body("zulu"), false, false, Some(civilization()), 10.0);
    chart.find_station(&body("dock"), false, false, Some(civilization()), 20.0);
    chart.find_station(&body("alpha"), false, false, Some(civilization()), 30.0);
    chart.find_station(&body("home"), false, true, Some(civilization()), 40.0);
    app.insert_resource(chart);

    let world = app.world_mut();
    let player = world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            ShipCredits(1_000),
            GlobalTransform::default(),
        ))
        .id();
    let dock = world
        .spawn((
            StationMarker,
            body("dock"),
            Name::new("DOCK"),
            ShipInventory::new(&items, 100_000, []),
            GlobalTransform::default(),
        ))
        .id();
    world.spawn((
        StationMarker,
        OwnedStationMarker,
        body("home"),
        Name::new("HOME"),
        StationResearch::default(),
        StationAdvancement(0.0),
        ShipCredits(500),
        ShipInventory::new(&items, 100_000, []),
        GlobalTransform::from_translation(Vec3::new(400.0, 0.0, 0.0)),
    ));
    world.spawn((
        StationMarker,
        body("zulu"),
        Name::new("ZULU"),
        ShipInventory::new(&items, 1_000_000, []),
        // 150 engine units: 1.5 km.
        GlobalTransform::from_translation(Vec3::new(150.0, 0.0, 0.0)),
    ));
    let connection = world
        .spawn(DockingConnection {
            first_ship: player,
            first_section: Entity::PLACEHOLDER,
            second_ship: dock,
            second_section: Entity::PLACEHOLDER,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    world.entity_mut(player).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
    app
}

#[test]
fn the_list_holds_only_the_docked_and_the_owned_stations() {
    let mut app = stations_app();
    app.update();
    let listed: Vec<(String, StationPickType)> = app
        .world()
        .resource::<Seen>()
        .rows
        .iter()
        .map(|row| (row.name.clone(), row.pick.clone()))
        .collect();
    assert_eq!(
        listed,
        vec![
            ("DOCK".to_string(), StationPickType::Docked),
            ("HOME".to_string(), StationPickType::Owned(body("home"))),
        ],
        "ZULU and ALPHA are charted but neither docked at nor owned"
    );
}

/// HOME's hub, with 50 000 cr on its books and 100 000 cr on the player's.
fn home_view() -> OwnedView {
    OwnedView {
        id: body("home"),
        name: "HOME".to_string(),
        docked: false,
        credits_cr: 50_000,
        player_cr: 100_000,
        hold_g: (0, 100_000),
        heaviest: Vec::new(),
        ships: Vec::new(),
        slots: Vec::new(),
        production_bonuses: Vec::new(),
        add_slot: None,
        slot_armed: false,
        switch: None,
    }
}

#[test]
fn the_credits_slider_ticks_and_in_clicks() {
    use bevy::{
        ecs::system::RunSystemOnce,
        ui_widgets::{Activate, SliderValue},
    };
    use nova_sound::prelude::UiSfx;
    use nova_ui::{
        theme::{base::base_ui_themes, GameUiThemes, SelectedUiTheme, PHOSPHOR_THEME_ID},
        NovaUiPlugin,
    };
    use nova_world_base::prelude::StationLedgerCommand;

    use crate::{
        icons::InterfaceIcons,
        pointer_rig::{hear_ui_cues, take_cues},
    };

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), NovaUiPlugin));
    app.insert_resource(GameUiThemes(base_ui_themes()));
    app.insert_resource(SelectedUiTheme(PHOSPHOR_THEME_ID.to_string()));
    hear_ui_cues(&mut app);
    app.init_resource::<StationsRuntime>();
    app.add_message::<StationLedgerCommand>();
    let root = app.world_mut().spawn(Node::default()).id();
    app.world_mut()
        .run_system_once(move |mut commands: Commands| {
            commands.entity(root).with_children(|panel| {
                let view = DetailView::Owned(Box::new(home_view()));
                spawn_detail(panel, &view, 1_000, &InterfaceIcons::blank());
            });
        })
        .expect("the detail spawns");
    for _ in 0..3 {
        app.update();
    }
    let _ = take_cues(&mut app);
    let named = |app: &mut App, name: String| {
        let world = app.world_mut();
        world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
            .unwrap_or_else(|| panic!("{name} is up"))
    };

    // A drag commits the slider's value, as bevy's slider does.
    let slider = named(&mut app, format!("{STATIONS_CREDITS}Slider"));
    app.world_mut()
        .entity_mut(slider)
        .insert(SliderValue(60_000.0));
    app.update();
    assert_eq!(take_cues(&mut app), [UiSfx::UiTick], "a slider move ticks");
    assert_eq!(app.world().resource::<StationsRuntime>().amount, 60_000);

    let inward = named(&mut app, STATIONS_IN.to_string());
    app.world_mut().trigger(Activate { entity: inward });
    app.update();
    assert_eq!(take_cues(&mut app), [UiSfx::MenuSelect], "In clicks");
}

/// A price table whose second production slot costs 10,000 cr; every other
/// figure is unused.
fn price_table() -> GamePriceTable {
    GamePriceTable(PriceTable {
        clamp: PriceClamp {
            min: 0.25,
            max: 3.0,
        },
        scarcity: ScarcityRule {
            starved: PriceFactor::ONE,
            glut: PriceFactor::ONE,
            glut_share: 3.0,
            unkept: PriceFactor::ONE,
        },
        restock: RestockRule {
            recovery_seconds: 1_200.0,
        },
        jobs: JobOfferRule {
            offer_seconds: 1_200.0,
            escort_offer_seconds: 3_600.0,
        },
        stations: StationEconomyRule {
            fee_share_per_run: 0.02,
            patrol_shift_seconds: 3_600.0,
            settle_step_seconds: 60.0,
            mine_seconds: 600.0,
            unload_seconds: 60.0,
            worker_cruise_mps: 100.0,
            unkept_target: 1_000_000,
            slot_prices_cr: vec![10_000],
        },
        clusters: Vec::new(),
        roles: Vec::new(),
    })
}

/// The entities of [`pane_app`].
struct PaneFixture {
    player: Entity,
    dock: Entity,
    home: Entity,
    zulu: Entity,
}

/// The Stations pane's own view systems and body, open, with 800 cr in its
/// Credits amount: the player ship, with 20,000 cr, docked at DOCK, an
/// allied station of a Neutral civilization that is for sale; HOME, owned,
/// 4 km out, with 500 cr, four iron ore and one empty slot, and its patrol
/// Hauler; and ZULU, live 1.5 km out, neither owned nor docked at.
fn pane_app() -> (App, PaneFixture) {
    use bevy::{ecs::system::RunSystemOnce, state::app::StatesPlugin};
    use nova_ship::prelude::AISpaceshipMarker;
    use nova_world_base::prelude::StationLedgerCommand;

    use crate::{
        deals::DealsRuntime, icons::InterfaceIcons, slot_buy::SlotBuyPlugin,
        terminal::NovaOsCloseTransition,
    };

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, SlotBuyPlugin));
    app.insert_state(PauseStates::Interface);
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Stations);
    app.insert_resource(InterfaceIcons::blank());
    let items = test_items();
    app.insert_resource(items.clone());
    app.insert_resource(GameRecipes::new([]));
    app.insert_resource(price_table());
    app.init_resource::<GameResearchTree>();
    app.init_resource::<PlayerResearch>();
    app.init_resource::<DealsRuntime>();
    app.init_resource::<nova_scenario::prelude::OwnedHullIdAllocator>();
    app.insert_resource(StationsRuntime {
        amount: 800,
        ..default()
    });
    let mut relations = CivilizationRelations::default();
    relations.meet(civilization());
    relations.provoke(civilization(), RelationType::Neutral, 0.0);
    app.insert_resource(relations);
    let mut ledgers = StationLedgers::default();
    ledgers.open(body("home"), StationLedger::open(0.0));
    ledgers.enlist(&body("home"), body("home_hauler"));
    app.insert_resource(ledgers);
    nova_gameplay::test_support::show_every_interface_feature(&mut app);
    app.add_message::<StationLedgerCommand>();
    app.add_systems(Update, (update_stations_view, sync_station_credits).chain());
    app.world_mut()
        .run_system_once(|mut commands: Commands| {
            commands.spawn(Node::default()).with_children(stations_body);
        })
        .expect("the body spawns");

    let at = |x: f32| GlobalTransform::from_translation(Vec3::new(x, 0.0, 0.0));
    let world = app.world_mut();
    let player = world
        .spawn((
            SpaceshipRootMarker,
            PlayerSpaceshipMarker,
            Name::new("Player ship"),
            ShipCredits(20_000),
            at(0.0),
        ))
        .id();
    let dock = world
        .spawn((
            StationMarker,
            body("dock"),
            Name::new("DOCK"),
            ShipInventory::new(&items, 100_000, []),
            ShipCredits(1_000),
            Allegiance::Player,
            TraderMarket {
                profile: None,
                cluster: ClusterType::RockOnly,
                civilization: civilization(),
                role_preference: [1.0; 4],
                target: std::collections::BTreeMap::new(),
            },
            at(0.0),
        ))
        .id();
    let home = world
        .spawn((
            StationMarker,
            OwnedStationMarker,
            body("home"),
            Name::new("HOME"),
            StationResearch::default(),
            StationAdvancement(0.0),
            ShipCredits(500),
            ShipInventory::new(&items, 100_000, [(ItemRoleType::IronOre.into(), 4)]),
            // 400 engine units: 4 km.
            at(400.0),
        ))
        .id();
    world.spawn((
        SpaceshipRootMarker,
        AISpaceshipMarker,
        body("home_hauler"),
        StationAssignment {
            station: body("home"),
            run: WorkerRunType::Patrol,
        },
        Name::new("Hauler"),
        nova_ship::prelude::ShipDesignSections(Vec::new()),
        at(400.0),
    ));
    let zulu = world
        .spawn((
            StationMarker,
            body("zulu"),
            Name::new("ZULU"),
            ShipInventory::new(&items, 1_000_000, []),
            at(150.0),
        ))
        .id();
    let connection = world
        .spawn(DockingConnection {
            first_ship: player,
            first_section: Entity::PLACEHOLDER,
            second_ship: dock,
            second_section: Entity::PLACEHOLDER,
            helm: DockedHelmType::Neutral,
            measurement_fault: false,
        })
        .id();
    world.entity_mut(player).insert(DockedShip {
        connection,
        helm: Quat::IDENTITY,
        drives: false,
    });
    app.update();
    app.update();
    (
        app,
        PaneFixture {
            player,
            dock,
            home,
            zulu,
        },
    )
}

/// The pane's block of the player view.
fn stations_export(app: &mut App) -> crate::observe::StationsPaneView {
    crate::observe::observe_pane(app.world_mut())
        .expect("the Stations pane is shown")
        .stations
        .expect("the Stations block")
}

/// The node named `name`, if the pane drew one.
fn drawn(app: &mut App, name: &str) -> Option<Entity> {
    app.world_mut()
        .query::<(Entity, &Name)>()
        .iter(app.world())
        .find_map(|(entity, each)| (each.as_str() == name).then_some(entity))
}

/// The verb `word` as the node named `name` draws it: its gate; `None` with
/// no node.
fn drawn_verb(app: &mut App, word: &'static str, name: &str) -> Option<crate::observe::VerbView> {
    let node = drawn(app, name)?;
    let gate = app
        .world()
        .get::<VerbGate>(node)
        .cloned()
        .unwrap_or(VerbGate::Ready);
    crate::observe::VerbView::gated(word, name.to_string(), &gate, String::new())
}

/// The block names no entity of `entities` and no station id.
fn assert_unnamed(view: &crate::observe::StationsPaneView, entities: &[Entity]) {
    let text = format!("{view:?}");
    for entity in entities {
        assert!(!text.contains(&format!("{entity:?}")), "no entity: {text}");
        assert!(
            !text.contains(&entity.to_bits().to_string()),
            "no entity: {text}"
        );
    }
    for id in ["dock", "home", "zulu"] {
        assert!(!text.contains(&body(id).to_string()), "no id: {text}");
    }
}

/// The player view's Stations block is what the pane drew: the list rows
/// with their tags and names, and HOME's hub with its head, Credits at 800
/// cr (In ready, Out off, HOME's 500 cr red), its slot, its `+` row armed
/// by a press, its stock, its patrol and its Show verbs, each by its drawn
/// name and gate.
#[test]
fn the_stations_export_reads_the_picked_owned_hub_as_drawn() {
    use nova_ui::prelude::Selected;

    use crate::{
        observe::VerbStateType,
        rename::HULL_RENAME,
        slot_buy::{SLOT_BUY_CANCEL, SLOT_BUY_CONFIRM},
    };

    let (mut app, fixture) = pane_app();
    app.world_mut().resource_mut::<StationsRuntime>().picked =
        Some(StationPickType::Owned(body("home")));
    app.update();

    let stations = stations_export(&mut app);
    let rows: Vec<(&str, &str, Vec<&str>, bool)> = stations
        .rows
        .iter()
        .map(|row| {
            (
                row.row.as_str(),
                row.name.as_str(),
                row.tags.clone(),
                row.picked,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("StationsRow-DOCK", "DOCK", vec!["Docked"], false),
            ("StationsRow-HOME", "HOME", vec!["Owned"], true),
        ]
    );
    for row in &stations.rows {
        let node = drawn(&mut app, &row.row).unwrap_or_else(|| panic!("{} is drawn", row.row));
        assert_eq!(app.world().get::<Selected>(node).is_some(), row.picked);
    }
    assert!(stations.docked.is_none());
    let home = stations.owned.clone().expect("HOME is picked");
    assert_eq!(
        (home.name.as_str(), home.rename.as_str()),
        ("HOME", HULL_RENAME)
    );
    drawn(&mut app, HULL_RENAME).expect("the title's pen is drawn");
    assert_eq!(
        Some(home.show_on_map.clone()),
        drawn_verb(&mut app, "Show on map", STATIONS_SHOW_ON_MAP)
    );
    assert_eq!(home.switch, drawn_verb(&mut app, "Switch", STATIONS_SWITCH));

    let credits = &home.credits;
    assert_eq!(
        (credits.station.as_str(), credits.short, credits.amount),
        ("500 cr", true, 800)
    );
    drawn(&mut app, &credits.field).expect("the amount field is drawn");
    drawn(&mut app, &credits.max).expect("Max is drawn");
    let states: Vec<(&str, VerbStateType)> = credits
        .verbs
        .iter()
        .map(|verb| (verb.verb, verb.state))
        .collect();
    assert_eq!(
        states,
        [
            ("In", VerbStateType::Ready),
            ("Out", VerbStateType::Disabled)
        ]
    );
    for verb in &credits.verbs {
        let name = verb.button.clone().expect("a Credits verb is a button");
        assert_eq!(Some(verb.clone()), drawn_verb(&mut app, verb.verb, &name));
    }

    let production = &home.production;
    assert_eq!(
        (production.running.as_str(), production.bonuses.as_str()),
        ("0 / 1 running", "")
    );
    assert_eq!(
        Some(production.show.clone()),
        drawn_verb(&mut app, "Show in Production", STATIONS_SHOW_PRODUCTION)
    );
    let slots: Vec<(&str, &str, &str, Option<&str>)> = production
        .slots
        .iter()
        .map(|slot| {
            (
                slot.slot.as_str(),
                slot.recipe.as_str(),
                slot.state,
                slot.missing.as_deref(),
            )
        })
        .collect();
    assert_eq!(slots, [("1", "Empty", "Idle", None)]);
    let add = production.add.clone().expect("the + row shows");
    assert_eq!(
        (add.label.as_str(), add.price.as_str(), add.short, add.armed),
        ("Buy slot 2", "10,000 cr", false, false)
    );
    assert_eq!(
        (add.verb.button.as_deref(), add.verb.state),
        (Some(STATIONS_BUY_SLOT), VerbStateType::Ready)
    );
    let row = drawn(&mut app, STATIONS_BUY_SLOT).expect("the + row is drawn");
    assert!(app
        .world()
        .get::<bevy::ui::InteractionDisabled>(row)
        .is_none());
    assert_eq!(drawn(&mut app, SLOT_BUY_CONFIRM), None);

    let inventory = &home.inventory;
    let stacks: Vec<(&str, &str, u32)> = inventory
        .stacks
        .iter()
        .map(|stock| (stock.item.as_str(), stock.category, stock.have))
        .collect();
    let Some(DetailView::Owned(model)) = app
        .world()
        .resource::<StationsRuntime>()
        .view
        .detail
        .clone()
    else {
        panic!("the pane built HOME's hub");
    };
    let want: Vec<(&str, &str, u32)> = model
        .heaviest
        .iter()
        .map(|stock| {
            (
                stock.name.as_str(),
                crate::inventory::category_label(stock.category),
                stock.count,
            )
        })
        .collect();
    assert_eq!(stacks, want);
    assert_eq!(stacks.len(), 1, "the iron ore stack");
    assert_eq!(
        Some(inventory.show.clone()),
        drawn_verb(&mut app, "Show in Inventory", STATIONS_SHOW_INVENTORY)
    );
    assert_eq!(
        inventory.show.state,
        VerbStateType::Disabled,
        "not docked at HOME"
    );
    let workers: Vec<(&str, &str)> = home
        .ships
        .workers
        .iter()
        .map(|worker| (worker.ship.as_str(), worker.state))
        .collect();
    let want: Vec<(&str, &str)> = model
        .ships
        .iter()
        .map(|(ship, state, ..)| (ship.as_str(), *state))
        .collect();
    assert_eq!(workers, want);
    assert_eq!(workers.first().map(|(ship, _)| *ship), Some("Hauler"));
    assert_eq!(
        Some(home.ships.show.clone()),
        drawn_verb(&mut app, "Show in Ships", STATIONS_SHOW_SHIPS)
    );

    let press = drawn(&mut app, STATIONS_BUY_SLOT).expect("the + row is drawn");
    app.world_mut()
        .trigger(bevy::ui_widgets::Activate { entity: press });
    app.update();
    let armed = stations_export(&mut app)
        .owned
        .and_then(|home| home.production.add)
        .expect("the + row shows");
    assert_eq!(
        (
            armed.armed,
            armed.confirm.as_deref(),
            armed.cancel.as_deref()
        ),
        (true, Some(SLOT_BUY_CONFIRM), Some(SLOT_BUY_CANCEL))
    );
    drawn(&mut app, SLOT_BUY_CONFIRM).expect("the check is drawn");
    drawn(&mut app, SLOT_BUY_CANCEL).expect("the X is drawn");
    assert_unnamed(
        &stations,
        &[fixture.player, fixture.dock, fixture.home, fixture.zulu],
    );
}

/// The docked station the player does not own shows only its name, its
/// civilization, its relation, its price and Buy station, which asks in
/// place on a press: Confirm on Buy's name, and Cancel.
#[test]
fn a_docked_station_not_owned_shows_its_civilization_relation_price_and_buy() {
    use crate::{
        deals::{DealsRuntime, STATION_BUY_BUTTON, STATION_BUY_CANCEL_BUTTON},
        observe::VerbStateType,
    };

    let (mut app, fixture) = pane_app();
    let stations = stations_export(&mut app);
    assert!(stations.owned.is_none());
    assert!(stations.rows[0].picked, "the docked row picks first");
    let docked = stations.docked.clone().expect("DOCK is picked");
    let Some(DetailView::Docked(model)) = app
        .world()
        .resource::<StationsRuntime>()
        .view
        .detail
        .clone()
    else {
        panic!("the pane built DOCK's detail");
    };
    let price = model.price_cr.expect("DOCK is for sale");
    assert_eq!(
        (
            docked.name.as_str(),
            docked.civilization.clone(),
            docked.relation,
            docked.price.clone(),
            docked.short,
        ),
        (
            "DOCK",
            civilization().name(),
            Some("Neutral"),
            Some(format!("{} cr", cr_digits(price))),
            false,
        )
    );
    let buy = docked.buy.clone().expect("Buy station shows");
    assert_eq!(
        (buy.verb, buy.state, docked.asking, docked.cancel.clone()),
        ("Buy station", VerbStateType::Ready, false, None)
    );
    assert_eq!(
        Some(buy),
        drawn_verb(&mut app, "Buy station", STATION_BUY_BUTTON)
    );

    app.world_mut().resource_mut::<DealsRuntime>().confirm_buy = true;
    app.update();
    let asking = stations_export(&mut app)
        .docked
        .expect("DOCK is still picked");
    assert_eq!(
        (
            asking.asking,
            asking.buy.as_ref().map(|verb| verb.verb),
            asking.cancel.as_deref()
        ),
        (true, Some("Confirm"), Some(STATION_BUY_CANCEL_BUTTON))
    );
    drawn(&mut app, STATION_BUY_CANCEL_BUTTON).expect("Cancel is drawn");
    assert_unnamed(
        &stations,
        &[fixture.player, fixture.dock, fixture.home, fixture.zulu],
    );
}

/// A station the player neither owns nor is docked at never appears: ZULU,
/// live nearby, at any time, and DOCK once the player undocks.
#[test]
fn a_station_neither_owned_nor_docked_at_does_not_appear() {
    let (mut app, fixture) = pane_app();
    let docked = stations_export(&mut app);
    assert!(!format!("{docked:?}").contains("ZULU"));

    app.world_mut()
        .entity_mut(fixture.player)
        .remove::<DockedShip>();
    app.update();
    let away = stations_export(&mut app);
    let names: Vec<&str> = away.rows.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(names, ["HOME"]);
    assert!(away.docked.is_none());
    let text = format!("{away:?}");
    assert!(
        !text.contains("ZULU") && !text.contains("DOCK"),
        "no unseen station: {text}"
    );
}
