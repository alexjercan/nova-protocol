//! The Production pane's detail panel: the picked slot's head on two fixed
//! tracks (recipe, state), then its Recipe block: the recipe table on an
//! empty slot, or the recipe's name and Stop on a slot that runs one, above
//! the slot's recipe card. Also the buy of a station's next slot, which the
//! accept of an armed `+` row runs.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::StationLedgerCommand;

use super::{ProductionRuntime, SlotDetail, SlotKey, SlotRun};
use crate::{
    icons::InterfaceIcons, inventory::category_color, pane::gated_verb, stations::StationsReads,
};

/// The name prefix of a row of the detail's recipe table; the recipe id
/// follows.
pub const PRODUCTION_RECIPE_ROW_PREFIX: &str = "ProductionRecipeRow-";
/// The name of the detail's recipe name, shown in place of the recipe table
/// while the slot runs a recipe.
pub const PRODUCTION_RECIPE_NAME: &str = "ProductionRecipeName";
/// The name of the detail's Stop.
pub const PRODUCTION_STOP: &str = "ProductionStop";
/// The name of the detail head's state cell.
pub const PRODUCTION_HEAD_STATE: &str = "ProductionHeadState";
/// The name of the accept in an armed `+` row, the press that buys.
pub const PRODUCTION_BUY_CONFIRM: &str = "ProductionBuyConfirm";
/// The name of the X in an armed `+` row, which disarms the buy.
pub const PRODUCTION_BUY_CANCEL: &str = "ProductionBuyCancel";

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
        None => format!("{} s", secs(run.duration_secs.unwrap_or(0.0))),
    }
}

/// A duration as the card writes it: whole seconds.
fn secs(duration: f32) -> u32 {
    duration.round().max(0.0) as u32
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
    icons: &InterfaceIcons,
) {
    let row = &view.row;
    let name = row
        .recipe
        .as_ref()
        .map_or(EMPTY, |recipe| recipe.name.as_str());
    panel.spawn(head_tracks()).with_children(|head| {
        // A long recipe ends in an ellipsis; its hover reads it whole.
        let hint = row.recipe.as_ref().map(|recipe| recipe.name.clone());
        head.spawn(head_cell(hint)).with_child((
            DetailName,
            text_toned(name, TextRole::Title, UiColorType::Text),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            EllipsisText(name.to_string()),
        ));
        head.spawn((Name::new(PRODUCTION_HEAD_STATE), head_cell(None)))
            .with_child(state_chip(row.state.word(), row.state.chip()))
            .entry::<Node>()
            .and_modify(|mut node| node.justify_self = JustifySelf::End);
    });
    spawn_recipe(panel, view, run, icons);
}

/// Confirm buys the armed slot ([`buy_armed_slot`]).
pub(crate) fn on_buy_slot_confirm(
    _activate: On<Activate>,
    reads: StationsReads,
    mut runtime: ResMut<ProductionRuntime>,
    mut writer: MessageWriter<StationLedgerCommand>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    buy_armed_slot(
        &reads,
        &mut runtime,
        &mut writer,
        bank.as_deref(),
        &mut commands,
    );
}

/// Buy the armed slot, for Confirm and for a second press on the armed `+`
/// row alike: read the station's `+` row again and raise
/// [`StationLedgerCommand::BuySlot`] at the armed price only while it reads
/// as armed, the same slot at the same price that the balance covers; else
/// buy nothing and buzz. Either way the buy disarms. The ledger refuses the
/// buy if the price changes before it applies.
pub(crate) fn buy_armed_slot(
    reads: &StationsReads,
    runtime: &mut ProductionRuntime,
    writer: &mut MessageWriter<StationLedgerCommand>,
    bank: Option<&SoundBank<UiSfx>>,
    commands: &mut Commands,
) {
    let Some(armed) = runtime.armed.take() else {
        return;
    };
    let live = reads
        .add_slot_rows()
        .into_iter()
        .find(|add| add.station == armed.station);
    if armed.affordable && live.as_ref() == Some(&armed) {
        writer.write(StationLedgerCommand::BuySlot {
            station: armed.station,
            price_cr: armed.price_cr,
        });
        play_menu_select(commands, bank);
    } else {
        play_menu_deny(commands, bank);
    }
}

/// Recipe: on an empty slot the recipe table alone; on a slot that runs a
/// recipe, Running or Blocked, its name and Stop, which empties the slot
/// ([`StationLedgerCommand::Make`] with no recipe). Then the recipe card,
/// its sides unlabeled as in Inventory Craft.
/// The table is the panel's last part, so a long one scrolls with the
/// detail panel and pushes no control out of view.
fn spawn_recipe(
    panel: &mut ChildSpawnerCommands,
    view: &SlotDetail,
    run: &SlotRun,
    icons: &InterfaceIcons,
) {
    let key = view.row.key.clone();
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Recipe", ""));
        let Some(recipe) = &view.row.recipe else {
            spawn_recipe_table(block, view, &key, icons);
            return;
        };
        block
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|line| {
                line.spawn((
                    Name::new(PRODUCTION_RECIPE_NAME),
                    text(recipe.name.clone(), TextRole::Value),
                    // Grow from a zero basis: a shrink-only Text beside a
                    // button can lay out at no size.
                    Node {
                        flex_grow: 1.0,
                        flex_basis: px(0.0),
                        ..default()
                    },
                ));
                gated_verb(
                    line,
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
        let Some((out, category, count)) = &view.makes else {
            return;
        };
        block.spawn(recipe_card(RecipeSpec {
            needs: view
                .needs
                .iter()
                .map(|need| RecipeNeed {
                    name: need.name.clone(),
                    icon: icons.category(need.category),
                    tone: category_color(need.category),
                    need: need.need,
                    tally: RecipeTallyType::Have(need.have),
                    bought: false,
                })
                .collect(),
            over: arrow_words(run),
            under: String::new(),
            progress: run.left_secs.map(|_| run.progress),
            out_label: None,
            outs: vec![RecipeOut::count(
                out,
                icons.category(*category),
                category_color(*category),
                *count,
            )],
        }));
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
) {
    block
        .spawn(data_table(RECIPE_COLUMNS, None))
        .with_children(|table| {
            for (id, label, category) in &view.recipes {
                let mut row = table.spawn((
                    Name::new(format!("{PRODUCTION_RECIPE_ROW_PREFIX}{id}")),
                    table_row(),
                ));
                row.with_children(|cells| {
                    cells
                        .spawn(table_cell(&RECIPE_COLUMNS[0]))
                        .with_children(|cell| {
                            cell.spawn(cell_icon(
                                icons.category(*category),
                                category_color(*category),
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
