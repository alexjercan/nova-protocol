//! The Production pane's detail panel: the picked slot's head on three
//! fixed tracks (recipe, station, state), then its
//! Recipe block: the recipe select on an empty slot, or the recipe's name
//! and Stop on a slot that runs one, above the slot's recipe card.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::StationLedgerCommand;

use super::{SlotDetail, SlotKey, SlotRun};
use crate::{icons::InterfaceIcons, inventory::category_color, pane::gated_verb};

/// The name of the detail's recipe select.
pub const PRODUCTION_RECIPE: &str = "ProductionRecipe";
/// The name of the detail's recipe name, shown in place of the select while
/// the slot runs a recipe.
pub const PRODUCTION_RECIPE_NAME: &str = "ProductionRecipeName";
/// The name of the detail's Stop.
pub const PRODUCTION_STOP: &str = "ProductionStop";
/// The name of the detail head's station cell.
pub const PRODUCTION_HEAD_STATION: &str = "ProductionHeadStation";
/// The name of the detail head's state cell.
pub const PRODUCTION_HEAD_STATE: &str = "ProductionHeadState";

/// The head's state track: wider than the widest state chip, its pip and
/// `Running` or `Blocked`, so no chip sizes its track.
const STATE_TRACK_W: f32 = 80.0;

/// The recipe select's first option on an empty slot: it picks nothing.
const PICK_RECIPE: &str = "Pick recipe";

/// The word an empty slot's head and row read.
pub(crate) const EMPTY: &str = "Empty";

/// The over and under words of a recipe arrow for `run`: the time left
/// over `of` the batch while it runs, else the batch time alone.
pub(crate) fn arrow_words(run: &SlotRun) -> (String, String) {
    let duration = run.duration_secs.unwrap_or(0.0);
    match run.left_secs {
        Some(left) => (format!("{left} s"), format!("of {} s", secs(duration))),
        None => (format!("{} s", secs(duration)), String::new()),
    }
}

/// A duration as the card writes it: whole seconds.
fn secs(duration: f32) -> u32 {
    duration.round().max(0.0) as u32
}

/// The detail's head: three tracks on one line, sized by the panel only.
/// The recipe takes three parts and the station two of what the state
/// track leaves, so the station and the state stand at the same place
/// whatever the recipe, the station or the state is.
fn head_tracks() -> Node {
    Node {
        display: Display::Grid,
        grid_template_columns: vec![
            RepeatedGridTrack::flex(1, 3.0),
            RepeatedGridTrack::flex(1, 2.0),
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
        // The tag keeps its look and is cut at its track, so its hover
        // reads the whole station name.
        head.spawn((
            Name::new(PRODUCTION_HEAD_STATION),
            head_cell(Some(row.station.clone())),
        ))
        .with_child(tag(&row.station, UiColorType::Nav));
        head.spawn((Name::new(PRODUCTION_HEAD_STATE), head_cell(None)))
            .with_child(state_chip(row.state.word(), row.state.chip()));
    });
    spawn_recipe(panel, view, run, icons);
}

/// Recipe: on an empty slot the recipe select alone; on a slot that runs a
/// recipe, Running or Blocked, its name and Stop, which empties the slot
/// ([`StationLedgerCommand::Make`] with no recipe). Then the recipe card.
fn spawn_recipe(
    panel: &mut ChildSpawnerCommands,
    view: &SlotDetail,
    run: &SlotRun,
    icons: &InterfaceIcons,
) {
    let key = view.row.key.clone();
    panel.spawn(block()).with_children(|block| {
        block.spawn(block_header("Recipe", ""));
        block
            .spawn(Node {
                flex_direction: FlexDirection::Row,
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP),
                flex_shrink: 0.0,
                ..default()
            })
            .with_children(|line| match &view.row.recipe {
                None => spawn_recipe_select(line, view, key),
                Some(recipe) => {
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
                              mut writer: MessageWriter<StationLedgerCommand>| {
                            writer.write(make(&key, None));
                        },
                    );
                }
            });
        let Some((out, category, count)) = &view.makes else {
            return;
        };
        let (over, under) = arrow_words(run);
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
                })
                .collect(),
            over,
            under,
            progress: run.left_secs.map(|_| run.progress),
            out_label: "Makes",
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

/// The recipe select of empty slot `key`: Pick recipe, then every recipe
/// for its station, a locked one dim with its tier; a pick raises the
/// [`StationLedgerCommand::Make`] that runs it.
fn spawn_recipe_select(line: &mut ChildSpawnerCommands, view: &SlotDetail, key: SlotKey) {
    let mut options = vec![PICK_RECIPE.to_string()];
    let mut picks: Vec<Option<RecipeDesignId>> = vec![None];
    let mut dimmed = vec![None];
    for (id, label, locked) in &view.recipes {
        options.push(label.clone());
        picks.push(Some(id.clone()));
        dimmed.push(locked.map(|tier| tier.tag().to_string()));
    }
    line.spawn((
        Name::new(PRODUCTION_RECIPE),
        select(options, 0, MENU_POPUP_Z),
        SelectDimmed(dimmed),
    ))
    .entry::<Node>()
    .and_modify(|mut node| node.flex_grow = 1.0)
    .entity()
    .observe(
        move |change: On<SelectChanged>, mut writer: MessageWriter<StationLedgerCommand>| {
            if let Some(Some(recipe)) = picks.get(change.chosen) {
                writer.write(make(&key, Some(recipe.clone())));
            }
        },
    );
}
