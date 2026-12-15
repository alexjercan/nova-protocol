//! The Production rows read off owned stations' books: one row per slot,
//! the state and the missing input, the filter and the slot's run.

use std::collections::{BTreeMap, BTreeSet};

use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_gameplay::{prelude::*, test_support::test_items};
use nova_world_base::prelude::{ProductionSlot, StationLedger};

use super::*;

fn body(name: &str) -> GeneratedBodyId {
    GeneratedBodyId::new(SectorCoord::new(1, 0, 0), name, 0)
}

fn iron() -> ItemDesignId {
    ItemRoleType::IronOre.into()
}

fn stone() -> ItemDesignId {
    ItemRoleType::StoneOre.into()
}

fn rounds() -> ItemDesignId {
    ItemRoleType::PdcRound.into()
}

/// One iron ore and one stone ore make 100 PDC rounds in 90 s.
fn rounds_recipe() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/pdc_round"),
        inputs: vec![(iron(), 1), (stone(), 1)],
        output: (rounds(), 100),
        duration_secs: 90.0,
        station_fee_cr: 2,
        tier: CraftTierType::T1,
    }
}

/// One stone ore makes 100 PDC rounds in 60 s.
fn stone_rounds_recipe() -> RecipeDesign {
    RecipeDesign {
        id: RecipeDesignId::from("test/stone_rounds"),
        inputs: vec![(stone(), 1)],
        output: (rounds(), 100),
        duration_secs: 60.0,
        station_fee_cr: 2,
        tier: CraftTierType::T1,
    }
}

fn hold(capacity_g: u32, stacks: &[(ItemDesignId, u32)]) -> ShipInventory {
    ShipInventory::new(&test_items(), capacity_g, stacks.iter().cloned())
}

/// Books whose slots run `makes` in order, settled at 0 s.
fn ledger(makes: &[Option<&RecipeDesign>]) -> StationLedger {
    let mut ledger = StationLedger::open(0.0);
    ledger.slots = makes
        .iter()
        .map(|make| ProductionSlot {
            make: make.map(|recipe| recipe.id.clone()),
            banked_seconds: 0.0,
        })
        .collect();
    ledger
}

/// The rows of HOME (rounds from a hold with no stone, stone rounds, an
/// empty slot) and OUTPOST (rounds from a hold that covers a batch).
struct Fixture {
    items: GameItems,
    recipes: GameRecipes,
    home: (GeneratedBodyId, ShipInventory, StationLedger),
    outpost: (GeneratedBodyId, ShipInventory, StationLedger),
}

impl Fixture {
    fn new() -> Self {
        let rounds = rounds_recipe();
        let stone_rounds = stone_rounds_recipe();
        Self {
            items: test_items(),
            recipes: GameRecipes::new([rounds.clone(), stone_rounds.clone()]),
            home: (
                body("home"),
                hold(1_000_000, &[(iron(), 5)]),
                ledger(&[Some(&rounds), Some(&stone_rounds), None]),
            ),
            outpost: (
                body("outpost"),
                hold(1_000_000, &[(iron(), 1), (stone(), 1)]),
                ledger(&[Some(&rounds)]),
            ),
        }
    }

    fn stations(&self) -> Vec<StationSlots<'_>> {
        [("HOME", &self.home), ("OUTPOST", &self.outpost)]
            .into_iter()
            .map(|(name, (id, hold, ledger))| StationSlots {
                id,
                name: name.to_string(),
                hold,
                set: BTreeSet::new(),
                levels: BTreeMap::new(),
                ledger,
            })
            .collect()
    }

    fn rows(&self) -> Vec<SlotRow> {
        slot_rows(&self.stations(), &self.recipes, &self.items)
    }
}

/// Each row as `(station, slot from 1, recipe, state, missing)`.
fn summary(rows: &[&SlotRow]) -> Vec<(String, usize, String, SlotStateType, Option<String>)> {
    rows.iter()
        .map(|row| {
            (
                row.station.clone(),
                row.key.slot + 1,
                row.recipe
                    .as_ref()
                    .map_or(String::new(), |recipe| recipe.name.clone()),
                row.state,
                row.missing.clone(),
            )
        })
        .collect()
}

#[test]
fn every_slot_of_every_owned_station_is_one_row_and_a_blocked_slot_names_its_short_input() {
    let fixture = Fixture::new();
    let rows = fixture.rows();
    let all: Vec<&SlotRow> = rows.iter().collect();
    assert_eq!(
        summary(&all),
        vec![
            (
                "HOME".into(),
                1,
                "PDC round".into(),
                SlotStateType::Blocked,
                Some("Stone ore".into())
            ),
            (
                "HOME".into(),
                2,
                "PDC round".into(),
                SlotStateType::Blocked,
                Some("Stone ore".into())
            ),
            ("HOME".into(), 3, String::new(), SlotStateType::Idle, None),
            (
                "OUTPOST".into(),
                1,
                "PDC round".into(),
                SlotStateType::Running,
                None
            ),
        ]
    );
}

#[test]
fn a_slot_whose_batch_does_not_fit_the_hold_is_blocked_on_a_full_hold() {
    let items = test_items();
    let recipe = stone_rounds_recipe();
    let recipes = GameRecipes::new([recipe.clone()]);
    let id = body("home");
    // Two stone ore fill the 20 kg hold: one batch trades 10 kg of stone
    // for 20 kg of rounds.
    let full = hold(20_000, &[(stone(), 2)]);
    let books = ledger(&[Some(&recipe)]);
    let rows = slot_rows(
        &[StationSlots {
            id: &id,
            name: "HOME".into(),
            hold: &full,
            set: BTreeSet::new(),
            levels: BTreeMap::new(),
            ledger: &books,
        }],
        &recipes,
        &items,
    );
    assert_eq!(rows[0].state, SlotStateType::Blocked);
    assert_eq!(rows[0].missing.as_deref(), Some(HOLD_FULL));
}

#[test]
fn the_station_and_state_filters_change_the_rows_and_hand_the_pick_to_the_first_shown() {
    let fixture = Fixture::new();
    let rows = fixture.rows();
    let sort = Some(TableSort::ascending(0));

    let home = ProductionFilter {
        station: Some(fixture.home.0.clone()),
        state: None,
    };
    let shown = shown_rows(&rows, &home, sort);
    assert_eq!(
        shown.iter().map(|row| row.key.slot).collect::<Vec<_>>(),
        vec![0, 1, 2],
        "HOME's slots in slot order"
    );

    let blocked = ProductionFilter {
        station: None,
        state: Some(SlotStateType::Blocked),
    };
    let shown = shown_rows(&rows, &blocked, sort);
    assert!(shown
        .iter()
        .all(|row| row.state == SlotStateType::Blocked && row.station == "HOME"));
    assert_eq!(shown.len(), 2);

    let outpost = SlotKey {
        station: fixture.outpost.0.clone(),
        slot: 0,
    };
    assert_eq!(
        picked_row(&shown, Some(&outpost)),
        Some(shown[0].key.clone()),
        "a pick the filter hides goes to the first row shown"
    );
    let idle = ProductionFilter {
        station: Some(fixture.outpost.0.clone()),
        state: Some(SlotStateType::Idle),
    };
    assert_eq!(
        picked_row(&shown_rows(&rows, &idle, sort), Some(&outpost)),
        None
    );
}

#[test]
fn a_running_slot_counts_down_its_batch_and_a_blocked_slot_has_no_time_left() {
    let fixture = Fixture::new();
    let mut outpost = fixture.outpost.2.clone();
    outpost.slots[0].banked_seconds = 30.0;
    let station = StationSlots {
        id: &fixture.outpost.0,
        name: "OUTPOST".into(),
        hold: &fixture.outpost.1,
        set: BTreeSet::new(),
        levels: BTreeMap::new(),
        ledger: &outpost,
    };
    let run = slot_run(
        &station,
        0,
        15.0,
        (
            &fixture.recipes,
            &fixture.items,
            &GameResearchTree::default(),
        ),
    )
    .expect("a configured slot has a run");
    assert!((run.progress - 0.5).abs() < 1e-6, "45 of 90 s");
    assert_eq!(run.left_secs, Some(45));
    assert_eq!(
        run.timing,
        CraftTiming {
            base_secs: 90.0,
            scale: 1.0,
        }
    );
    assert_eq!(arrow_words(&run), "45 s");

    let stations = fixture.stations();
    let blocked = slot_run(
        &stations[0],
        0,
        15.0,
        (
            &fixture.recipes,
            &fixture.items,
            &GameResearchTree::default(),
        ),
    )
    .expect("a blocked slot still has a configured run");
    assert_eq!(blocked.left_secs, None);
    assert_eq!(blocked.progress, 0.0);
    assert_eq!(arrow_words(&blocked), "90 s");
    assert!(
        slot_run(
            &stations[0],
            2,
            15.0,
            (
                &fixture.recipes,
                &fixture.items,
                &GameResearchTree::default()
            )
        )
        .is_none(),
        "an empty slot has no run"
    );
}

#[test]
fn a_production_ammo_hover_uses_both_researched_duration_modifiers() {
    let fixture = Fixture::new();
    let id = ResearchNodeDesignId::from("test/speed");
    let tree = GameResearchTree::new([ResearchNodeDesign {
        id: id.clone(),
        name: "Speed".into(),
        about: "Faster Production batches.".into(),
        tier: CraftTierType::T1,
        needs: Vec::new(),
        units: 0,
        unit_secs: 0.0,
        packs: BTreeMap::new(),
        effects: vec![
            ResearchEffectType::Bonus {
                stat: ResearchStatType::CraftTime,
                percent: -10,
            },
            ResearchEffectType::Bonus {
                stat: ResearchStatType::AmmoTime,
                percent: -20,
            },
        ],
        repeats: false,
        generation: ResearchGenerationType::Always { threshold: 0.0 },
    }]);
    let mut stations = fixture.stations();
    let station = &mut stations[1];
    station.set.insert(id);
    let run = slot_run(station, 0, 0.0, (&fixture.recipes, &fixture.items, &tree))
        .expect("a configured slot has a run");
    assert_eq!(run.left_secs, Some(65));
    let tip = crate::craft::craft_time_tip(run.timing, true);
    assert_eq!(
        tip.rows,
        [
            TooltipRow::new("Base time", "90 s"),
            TooltipRow::new("Ammo craft time", "−28%").toned(UiColorType::Nominal),
        ]
    );
    assert_eq!(tip.total, Some(TooltipRow::new("72% × 90 s", "64.8 s")));
}

/// Owner report 2026-11-27: the Production selects made no sound when they
/// opened. The Station select of the head clicks as it opens, as every kit
/// select does, and a recipe row of the detail clicks as it is picked.
#[test]
fn the_station_select_and_a_recipe_row_click() {
    use bevy::{ecs::system::RunSystemOnce, ui_widgets::Activate};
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

    let fixture = Fixture::new();
    // The recipe table shows on an empty slot only.
    let row = fixture
        .rows()
        .into_iter()
        .find(|row| row.recipe.is_none())
        .expect("HOME has an empty slot");
    let mut app = App::new();
    app.add_plugins((MinimalPlugins, AssetPlugin::default(), NovaUiPlugin));
    app.insert_resource(GameUiThemes(base_ui_themes()));
    app.insert_resource(SelectedUiTheme(PHOSPHOR_THEME_ID.to_string()));
    hear_ui_cues(&mut app);
    app.init_resource::<ProductionRuntime>();
    app.add_message::<StationLedgerCommand>();
    let head = HeadView {
        stations: vec![
            (None, "All".to_string()),
            (Some(body("home")), "HOME".to_string()),
        ],
        station_at: 0,
        state: None,
    };
    let detail = SlotDetail {
        row,
        recipes: vec![(
            rounds_recipe().id,
            "PDC round".to_string(),
            ItemCategoryType::Ammo,
        )],
        needs: Vec::new(),
        makes: None,
    };
    let root = app.world_mut().spawn(Node::default()).id();
    app.world_mut()
        .run_system_once(move |mut commands: Commands| {
            commands.entity(root).with_children(|panel| {
                spawn_head_slot(panel, &head);
                detail::spawn_detail(
                    panel,
                    &detail,
                    None,
                    (
                        &test_items(),
                        &GameRecipes::new([rounds_recipe()]),
                        &InterfaceIcons::blank(),
                    ),
                    &|_| None,
                );
            });
        })
        .expect("the head slot and the detail spawn");
    for _ in 0..3 {
        app.update();
    }
    let _ = take_cues(&mut app);
    let recipe_row = format!("{PRODUCTION_RECIPE_ROW_PREFIX}{}", rounds_recipe().id);
    for name in [PRODUCTION_STATION_FILTER, recipe_row.as_str()] {
        let world = app.world_mut();
        let select = world
            .query::<(Entity, &Name)>()
            .iter(world)
            .find(|(_, each)| each.as_str() == name)
            .map(|(entity, _)| entity)
            .unwrap_or_else(|| panic!("{name} is up"));
        app.world_mut().trigger(Activate { entity: select });
        app.update();
        assert_eq!(take_cues(&mut app), [UiSfx::MenuSelect], "{name} clicks");
    }
}

/// A price table whose third production slot costs 20,000 cr; every other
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
            slot_prices_cr: vec![10_000, 20_000],
        },
        clusters: Vec::new(),
        roles: Vec::new(),
    })
}

/// The Production pane's own view systems and body, open: the player ship
/// with 25,000 cr; HOME, owned, whose hold covers a batch of rounds, its
/// first slot running rounds and its second empty; and ZULU, a station the
/// player does not own, whose books run rounds too.
fn pane_app() -> App {
    use bevy::{ecs::system::RunSystemOnce, state::app::StatesPlugin};
    use nova_world_base::prelude::{StationLedgerCommand, StationLedgers};

    use crate::{icons::InterfaceIcons, slot_buy::SlotBuyPlugin, terminal::NovaOsCloseTransition};

    let mut app = App::new();
    app.add_plugins((MinimalPlugins, StatesPlugin, SlotBuyPlugin));
    app.insert_state(PauseStates::Interface);
    app.init_resource::<NovaOsCloseTransition>();
    app.insert_resource(InterfacePaneType::Production);
    app.insert_resource(InterfaceIcons::blank());
    let items = test_items();
    app.insert_resource(items.clone());
    app.insert_resource(GameRecipes::new([rounds_recipe()]));
    app.insert_resource(price_table());
    app.init_resource::<GameResearchTree>();
    app.init_resource::<PlayerResearch>();
    app.init_resource::<nova_scenario::prelude::OwnedHullIdAllocator>();
    app.init_resource::<ProductionRuntime>();
    let mut ledgers = StationLedgers::default();
    ledgers.open(body("home"), ledger(&[Some(&rounds_recipe()), None]));
    ledgers.open(body("zulu"), ledger(&[Some(&rounds_recipe())]));
    app.insert_resource(ledgers);
    nova_gameplay::test_support::show_every_interface_feature(&mut app);
    app.add_message::<StationLedgerCommand>();
    app.add_systems(Update, (update_production_view, sync_slot_runs).chain());
    app.world_mut()
        .run_system_once(|mut commands: Commands| {
            commands
                .spawn(Node::default())
                .with_children(production_body);
        })
        .expect("the body spawns");
    let world = app.world_mut();
    world.spawn((
        SpaceshipRootMarker,
        PlayerSpaceshipMarker,
        ShipCredits(25_000),
        GlobalTransform::default(),
    ));
    world.spawn((
        StationMarker,
        OwnedStationMarker,
        body("home"),
        Name::new("HOME"),
        StationResearch::default(),
        StationAdvancement(0.0),
        ShipCredits(0),
        hold(1_000_000, &[(iron(), 5), (stone(), 5)]),
        GlobalTransform::default(),
    ));
    world.spawn((
        StationMarker,
        body("zulu"),
        Name::new("ZULU"),
        StationResearch::default(),
        StationAdvancement(0.0),
        ShipCredits(0),
        hold(1_000_000, &[(iron(), 5), (stone(), 5)]),
        GlobalTransform::default(),
    ));
    app.update();
    app.update();
    app
}

/// The pane's block of the player view.
fn production_export(app: &mut App) -> crate::observe::ProductionPaneView {
    crate::observe::observe_pane(app.world_mut())
        .expect("the Production pane is shown")
        .production
        .expect("the Production block")
}

/// The node named `name`, if the pane drew one.
fn drawn(app: &mut App, name: &str) -> Option<Entity> {
    app.world_mut()
        .query::<(Entity, &Name)>()
        .iter(app.world())
        .find_map(|(entity, each)| (each.as_str() == name).then_some(entity))
}

/// The node named `name` is drawn and reads selected as `selected`.
fn assert_drawn(app: &mut App, name: &str, selected: bool) {
    let node = drawn(app, name).unwrap_or_else(|| panic!("{name} is drawn"));
    assert_eq!(
        app.world().get::<Selected>(node).is_some(),
        selected,
        "{name} selected"
    );
}

/// The player view's Production block is what the pane drew: the Station
/// select and the State filter, HOME's running and empty slots with their
/// cells and Time left, its `+` row, and the picked empty slot's recipe
/// table; then, with the running slot picked, its Stop and recipe card.
#[test]
fn the_production_export_reads_the_table_and_the_picked_slot_as_drawn() {
    use nova_ui::prelude::{select_option_name, RecipeArrowOver};

    use crate::observe::{
        OptionView, ProductionAddView, ProductionCardView, ProductionDetailView,
        ProductionNeedView, ProductionRecipeRowView, ProductionRowView, StationSlotView, VerbView,
    };

    let mut app = pane_app();
    app.world_mut().resource_mut::<ProductionRuntime>().picked = Some(SlotKey {
        station: body("home"),
        slot: 1,
    });
    app.update();

    let production = production_export(&mut app);
    assert_eq!(production.station.select, PRODUCTION_STATION_FILTER);
    assert_eq!(
        production.station.options,
        ["All", "HOME"].map(|label| OptionView {
            label: label.to_string(),
            button: select_option_name(label),
            selected: label == "All",
        })
    );
    drawn(&mut app, PRODUCTION_STATION_FILTER).expect("the Station select is drawn");
    assert_eq!(
        production
            .state
            .iter()
            .map(|option| (option.label.as_str(), option.selected))
            .collect::<Vec<_>>(),
        [
            ("All", true),
            ("Running", false),
            ("Blocked", false),
            ("Idle", false)
        ]
    );
    for option in &production.state {
        assert_drawn(&mut app, &option.button, option.selected);
    }

    let cells = |slot: &str, recipe: &str, state| StationSlotView {
        slot: slot.to_string(),
        recipe: recipe.to_string(),
        state,
        missing: None,
    };
    assert_eq!(
        production.rows,
        [
            ProductionRowView {
                row: "ProductionRow-HOME-1".to_string(),
                station: "HOME".to_string(),
                cells: cells("1", "PDC round", "Running"),
                time_left: "1:30".to_string(),
                picked: false,
            },
            ProductionRowView {
                row: "ProductionRow-HOME-2".to_string(),
                station: "HOME".to_string(),
                cells: cells("2", "Empty", "Idle"),
                time_left: "-".to_string(),
                picked: true,
            },
        ]
    );
    for row in &production.rows {
        assert_drawn(&mut app, &row.row, row.picked);
    }
    let bars: Vec<String> = app
        .world_mut()
        .query::<&TimeBar>()
        .iter(app.world())
        .map(|bar| bar.left_text())
        .collect();
    assert_eq!(bars, ["1:30"], "the running slot's bar prints its cell");

    let add = &production.adds[..];
    let [ProductionAddView { station, buy }] = add else {
        panic!("one + row: {add:?}");
    };
    assert_eq!(station, "HOME");
    assert_eq!(
        (buy.label.as_str(), buy.price.as_str(), buy.short, buy.armed),
        ("Buy slot 3", "20,000 cr", false, false)
    );
    assert_eq!(
        buy.verb,
        VerbView::gated(
            "Buy slot",
            "ProductionAddSlot-HOME".to_string(),
            &VerbGate::Ready,
            String::new()
        )
        .expect("the + row shows")
    );
    drawn(&mut app, "ProductionAddSlot-HOME").expect("the + row is drawn");

    let recipe_row = format!("{PRODUCTION_RECIPE_ROW_PREFIX}{}", rounds_recipe().id);
    assert_eq!(
        production.detail,
        Some(ProductionDetailView {
            recipe: "Empty".to_string(),
            state: "Idle",
            recipes: Some(vec![ProductionRecipeRowView {
                row: recipe_row.clone(),
                item: "PDC round".to_string(),
                category: "Ammo",
            }]),
            running: None,
        })
    );
    drawn(&mut app, &recipe_row).expect("the recipe row is drawn");
    assert!(drawn(&mut app, PRODUCTION_STOP).is_none());

    app.world_mut().resource_mut::<ProductionRuntime>().picked = Some(SlotKey {
        station: body("home"),
        slot: 0,
    });
    app.update();
    let production = production_export(&mut app);
    assert_eq!(
        production
            .rows
            .iter()
            .map(|row| row.picked)
            .collect::<Vec<_>>(),
        [true, false]
    );
    let need = |item: &str| ProductionNeedView {
        item: item.to_string(),
        need: 1,
        have: None,
    };
    assert_eq!(
        production.detail,
        Some(ProductionDetailView {
            recipe: "PDC round".to_string(),
            state: "Running",
            recipes: None,
            running: Some(ProductionCardView {
                stop: VerbView::gated(
                    "Stop",
                    PRODUCTION_STOP.to_string(),
                    &VerbGate::Ready,
                    String::new()
                )
                .expect("Stop shows"),
                needs: vec![need("Iron ore"), need("Stone ore")],
                time: "90 s".to_string(),
                makes: "PDC round".to_string(),
                count: 100,
            }),
        })
    );
    drawn(&mut app, PRODUCTION_STOP).expect("Stop is drawn");
    assert!(drawn(&mut app, &recipe_row).is_none());
    let over: Vec<String> = app
        .world_mut()
        .query_filtered::<&Text, With<RecipeArrowOver>>()
        .iter(app.world())
        .map(|text| text.0.clone())
        .collect();
    assert_eq!(over, ["90 s"], "the card's arrow prints its time");
}

/// ZULU's books run a slot, but the player does not own ZULU: it has no
/// row, no Station option and no `+` row, and no station id appears.
#[test]
fn a_station_the_player_does_not_own_has_no_production_row() {
    let mut app = pane_app();
    let production = production_export(&mut app);
    assert_eq!(
        production
            .rows
            .iter()
            .map(|row| row.station.as_str())
            .collect::<Vec<_>>(),
        ["HOME", "HOME"]
    );
    assert_eq!(
        production
            .station
            .options
            .iter()
            .map(|option| option.label.as_str())
            .collect::<Vec<_>>(),
        ["All", "HOME"]
    );
    assert_eq!(
        production
            .adds
            .iter()
            .map(|add| add.station.as_str())
            .collect::<Vec<_>>(),
        ["HOME"]
    );
    let text = format!("{production:?}");
    assert!(!text.contains("ZULU"), "no ZULU: {text}");
    for id in ["home", "zulu"] {
        assert!(!text.contains(&body(id).to_string()), "no id: {text}");
    }
}
