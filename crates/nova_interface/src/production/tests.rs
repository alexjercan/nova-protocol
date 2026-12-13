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
