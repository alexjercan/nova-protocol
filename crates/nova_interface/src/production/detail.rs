//! The Production pane's detail panel: the picked slot's head on two fixed
//! tracks (recipe, state), then its Recipe block: the recipe table on an
//! empty slot, or the recipe's name and Stop on a slot that runs one, above
//! the slot's recipe card.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::StationLedgerCommand;

use super::{BatchTime, SlotDetail, SlotKey, SlotRun};
use crate::{icons::InterfaceIcons, inventory::catalog_item_card, pane::gated_verb};

/// The name prefix of a row of the detail's recipe table; the recipe id
/// follows.
pub const PRODUCTION_RECIPE_ROW_PREFIX: &str = "ProductionRecipeRow-";
/// The name of the configured slot's recipe title.
pub const PRODUCTION_RECIPE_NAME: &str = "ProductionRecipeName";
/// The name of the detail's Stop.
pub const PRODUCTION_STOP: &str = "ProductionStop";
/// The name of the detail head's state cell.
pub const PRODUCTION_HEAD_STATE: &str = "ProductionHeadState";
/// The head's state track: wider than the widest state chip, its pip and
/// `Running` or `Blocked`, so no chip sizes its track. The chip ends at the
/// track's right edge.
const STATE_TRACK_W: f32 = 80.0;

/// The recipe table's one column: the output.
const RECIPE_COLUMNS: &[TableColumn] = &[TableColumn::new("Item", ColumnWidthType::Share(1.0))];

/// The word an empty slot's head and row read.
pub(crate) const EMPTY: &str = "Empty";

/// The words over a recipe arrow for `run`: the time left while it runs,
/// else the batch time.
pub(crate) fn arrow_words(run: &SlotRun) -> String {
    match run.left_secs {
        Some(left) => format!("{left} s"),
        None => format!(
            "{} s",
            secs(run.timing.map_or(0.0, |time| time.effective_secs))
        ),
    }
}

/// A duration as the card writes it: whole seconds.
fn secs(duration: f64) -> u32 {
    duration.round().max(0.0) as u32
}

/// Explain one live Production batch, not the countdown or the authored recipe.
pub(crate) fn batch_time_tip(time: BatchTime, output: ItemCategoryType) -> String {
    let BatchTime {
        base_secs,
        effective_secs,
    } = time;
    let scale = effective_secs / f64::from(base_secs);
    let source = if output == ItemCategoryType::Ammo {
        "Craft Speed x Ammo time"
    } else {
        "Craft Speed"
    };
    format!("Production time per batch\nBase: {base_secs} s\nDuration scale: {scale:.4}x ({source})\nEffective: {base_secs} s x {scale:.4} = {effective_secs:.2} s")
}

/// The detail's head: two tracks on one line, sized by the panel only. The
/// recipe takes what the state track leaves, so the state stands at the same
/// place whatever the recipe or the state is.
fn head_tracks() -> Node {
    Node {
        display: Display::Grid,
        grid_template_columns: vec![
            RepeatedGridTrack::flex(1, 1.0),
            RepeatedGridTrack::px(1, STATE_TRACK_W),
        ],
        align_items: AlignItems::Center,
        column_gap: px(metrics::GAP),
        min_height: px(metrics::CONTROL_H),
        flex_shrink: 0.0,
        ..default()
    }
}

/// A head cell that cuts its content at its track. With `hint`, a hover
/// shows it, and the cell lets presses through.
fn head_cell(hint: Option<String>) -> impl Bundle {
    (
        Node {
            min_width: px(0),
            align_items: AlignItems::Center,
            column_gap: px(metrics::GAP_S),
            overflow: Overflow::clip(),
            ..default()
        },
        match hint {
            Some(hint) => (
                Tooltip(hint),
                Pickable {
                    should_block_lower: false,
                    is_hoverable: true,
                },
            ),
            None => (Tooltip::default(), Pickable::IGNORE),
        },
    )
}

/// Spawn the detail of `view` into the panel, its card at `run`.
pub(crate) fn spawn_detail(
    panel: &mut ChildSpawnerCommands,
    view: &SlotDetail,
    run: &SlotRun,
    (items, recipes, icons): (&GameItems, &GameRecipes, &InterfaceIcons),
    cards: &impl Fn(&RecipeDesignId) -> Option<TooltipCard>,
) {
    let row = &view.row;
    let name = row
        .recipe
        .as_ref()
        .map_or(EMPTY, |recipe| recipe.name.as_str());
    panel.spawn(head_tracks()).with_children(|head| {
        // A long recipe ends in an ellipsis; its hover reads it whole.
        let hint = row.recipe.as_ref().map(|recipe| recipe.name.clone());
        head.spawn(head_cell(hint)).with_children(|cell| {
            if let Some(recipe) = row.recipe.as_ref() {
                cell.spawn(cell_icon(
                    icons.item_categories.icon(recipe.category),
                    recipe.category.tone(),
                ));
            }
            let mut title = cell.spawn((
                DetailName,
                text_toned(name, TextRole::Title, UiColorType::Text),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
                EllipsisText(name.to_string()),
            ));
            if row.recipe.is_some() {
                title.insert(Name::new(PRODUCTION_RECIPE_NAME));
            }
        });
        head.spawn((Name::new(PRODUCTION_HEAD_STATE), head_cell(None)))
            .with_child(state_chip(row.state.word(), row.state.chip()))
            .entry::<Node>()
            .and_modify(|mut node| node.justify_self = JustifySelf::End);
    });
    spawn_recipe(panel, view, run, (items, recipes, icons), cards);
}

/// An empty slot has a recipe table. A configured slot has Stop on Recipe's
/// title row and a compact batch with the station's input availability.
/// The table is the panel's last part, so a long one scrolls with the
/// detail panel and pushes no control out of view.
fn spawn_recipe(
    panel: &mut ChildSpawnerCommands,
    view: &SlotDetail,
    run: &SlotRun,
    (items, recipes, icons): (&GameItems, &GameRecipes, &InterfaceIcons),
    cards: &impl Fn(&RecipeDesignId) -> Option<TooltipCard>,
) {
    let key = view.row.key.clone();
    panel.spawn(block()).with_children(|block| {
        let Some((_, _, count)) = &view.makes else {
            block.spawn(block_header("Recipe", ""));
            spawn_recipe_table(block, view, &key, icons, cards);
            return;
        };
        spawn_block_header(block, "Recipe", "", |slot| {
            gated_verb(
                slot,
                PRODUCTION_STOP.to_string(),
                ButtonSpec::control("Stop"),
                VerbGate::Ready,
            )
            .observe(
                move |_activate: On<Activate>,
                      mut writer: MessageWriter<StationLedgerCommand>,
                      bank: Option<Res<SoundBank<UiSfx>>>,
                      mut commands: Commands| {
                    writer.write(make(&key, None));
                    play_menu_select(&mut commands, bank.as_deref());
                },
            );
        });
        let mut row = RecipePlanStep::counted(
            view.needs
                .iter()
                .map(|need| {
                    let tally = if run.left_secs.is_some() {
                        RecipeTallyType::Count
                    } else {
                        RecipeTallyType::Have(need.have)
                    };
                    RecipeNeed::carded(
                        catalog_item_card(items.design(&need.item), items, Some(recipes), icons),
                        need.need,
                        tally,
                    )
                })
                .collect(),
            arrow_words(run),
            RecipeNeed::carded(
                cards(
                    &view
                        .row
                        .recipe
                        .as_ref()
                        .expect("a configured slot has a recipe")
                        .id,
                )
                .expect("a configured slot can describe its recipe"),
                *count,
                RecipeTallyType::Count,
            ),
        );
        row.progress = run.left_secs.map(|_| run.progress);
        let time = run.timing.expect("a configured slot has batch timing");
        let output = view
            .row
            .recipe
            .as_ref()
            .expect("a configured slot has a recipe")
            .category;
        row.time_tip = Some(batch_time_tip(time, output));
        if row.progress.is_some() {
            row.under = format!("of {} s", secs(time.effective_secs));
        }
        block.spawn(recipe_plan(vec![row]));
    });
}

/// The Make that sets slot `key` to `recipe`.
fn make(key: &SlotKey, recipe: Option<RecipeDesignId>) -> StationLedgerCommand {
    StationLedgerCommand::Make {
        station: key.station.clone(),
        slot: key.slot,
        recipe,
    }
}

/// The recipe table of empty slot `key`, in the Inventory row look: every
/// recipe its station runs, each with its output's category icon. A click on
/// one raises the [`StationLedgerCommand::Make`] that runs it.
fn spawn_recipe_table(
    block: &mut ChildSpawnerCommands,
    view: &SlotDetail,
    key: &SlotKey,
    icons: &InterfaceIcons,
    cards: &impl Fn(&RecipeDesignId) -> Option<TooltipCard>,
) {
    block
        .spawn(data_table(RECIPE_COLUMNS, None))
        .with_children(|table| {
            for (id, label, category) in &view.recipes {
                let mut row = table.spawn((
                    Name::new(format!("{PRODUCTION_RECIPE_ROW_PREFIX}{id}")),
                    table_row(),
                ));
                if let Some(card) = cards(id) {
                    row.insert(card);
                }
                row.with_children(|cells| {
                    cells
                        .spawn(table_cell(&RECIPE_COLUMNS[0]))
                        .with_children(|cell| {
                            cell.spawn(cell_icon(
                                icons.item_categories.icon(*category),
                                category.tone(),
                            ));
                            cell.spawn(cell_text(label.clone(), CellInkType::Body));
                        });
                });
                let key = key.clone();
                let recipe = id.clone();
                row.observe(
                    move |_activate: On<Activate>,
                          mut writer: MessageWriter<StationLedgerCommand>| {
                        writer.write(make(&key, Some(recipe.clone())));
                    },
                );
            }
        });
}
