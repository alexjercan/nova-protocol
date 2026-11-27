//! The Inventory pane's Craft view: the recipes the player ship can run, the
//! job it runs, and the card of the picked recipe.
//!
//! The view sits behind the Items and Craft switch of the Inventory pane's
//! head (`crate::inventory`); Esc returns to the Items view. The page splits
//! into the recipe panel and a side column:
//!
//! - The recipe panel's head holds the switch and the category filter (All,
//!   then each category a shown recipe's output is in). A filter changes
//!   the rows, never the columns.
//! - The Recipes table lists only the recipes that run where the ship is
//!   ([`runs_here`]): every ship recipe, and a station recipe only while the
//!   ship is docked at a living station that offers Craft and reaches the
//!   recipe's floor. Columns: Makes, Needs, Time (of one batch), Cost (the
//!   fee of a batch, dim `-` for a ship recipe or at a station the player
//!   owns), and Can make: the batches the hold and the balance cover, red
//!   at zero.
//! - In progress, on top of the side column: the player ship's craft job,
//!   its batches done of queued, its bar and the time left, and Done in.
//! - The Craft panel under it: the picked recipe's card for the batch count
//!   (the same card the Production page shows), the amount row (field,
//!   "/ most", meter, Max) with Make, and Weight after. A recipe the ship
//!   can make none of reads `0 / 0`: a short row with an empty meter, Max
//!   and Make disabled. Make is disabled while [`plan_craft_start`] would
//!   refuse the start, and while a job runs: the ship runs one craft job at
//!   a time.
//!
//! The view writes no result line: the job row, the rows and the hold show
//! a start and a refusal. Make and a refused start play the outcome cue.
//!
//! Make writes a [`CraftStartCommand`]; [`apply_craft_start_commands`]
//! checks it again by [`plan_craft_start`] and inserts the
//! [`ShipCraftJob`]. The job runs in `nova_ship` on the game clock, which
//! the interface holds, so a job moves only while the player flies. Recipe
//! inputs are counted from the hold less what running repair jobs hold back,
//! as the job's batch end counts them.
//!
//! Touch this module when changing what the Craft view shows or how it
//! starts a craft.

use std::collections::BTreeSet;

use bevy::{input::mouse::MouseWheel, picking::hover::Hovered, prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::*,
    screen::drive_wheel_scroll,
    theme::UiColorType,
    widget::{TextFieldFocused, ThemedRadius},
};

use crate::{
    icons::InterfaceIcons,
    inventory::{category_color, category_label, head_row, spawn_view_switch, FILTER_ORDER},
    pane::{gated_verb, play_outcome_cue, ActionOutcomeType},
    ships::mass_pair,
};

/// Glob-import surface: `use nova_interface::craft::prelude::*`.
pub mod prelude {
    pub use super::{
        craft_row_name, CraftRuntime, CraftStartCommand, CRAFT_BATCHES, CRAFT_BUTTON,
        CRAFT_DONE_IN, CRAFT_FILTER_PREFIX, CRAFT_JOB_ROW, CRAFT_MAX, CRAFT_PAGE, CRAFT_RECIPES,
        CRAFT_SLIDER, CRAFT_WEIGHT_AFTER,
    };
}

/// The name of the Craft view's page.
pub const CRAFT_PAGE: &str = "CraftPage";
/// The name of the Recipes table.
pub const CRAFT_RECIPES: &str = "CraftRecipes";
/// The name of the In progress row of the running job.
pub const CRAFT_JOB_ROW: &str = "CraftJobRow";
/// The name of the In progress head's Done in figure.
pub const CRAFT_DONE_IN: &str = "CraftDoneIn";
/// The name of the Craft panel's Make verb.
pub const CRAFT_BUTTON: &str = "CraftMake";
/// The name of the batch amount row's field.
pub const CRAFT_BATCHES: &str = "CraftField";
/// The name of the batch amount row's slider.
pub const CRAFT_SLIDER: &str = "CraftSlider";
/// The name of the batch amount row's Max verb.
pub const CRAFT_MAX: &str = "CraftMax";
/// The name of the Craft panel's Weight after figure.
pub const CRAFT_WEIGHT_AFTER: &str = "CraftWeightAfter";
/// The name prefix of a category filter option; `All` or the category's
/// word follows.
pub const CRAFT_FILTER_PREFIX: &str = "CraftFilter-";
/// The name prefix of the batch amount row's parts.
const CRAFT_AMOUNT: &str = "Craft";

/// The name of the Recipes row of `recipe`.
pub fn craft_row_name(recipe: &RecipeDesignId) -> String {
    format!("CraftRow-{recipe}")
}

/// The Recipes table: the same columns under every filter.
const RECIPE_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Makes", ColumnWidthType::Share(1.0)).sortable(),
    TableColumn::new("Needs", ColumnWidthType::Share(1.5)),
    TableColumn::new("Time", ColumnWidthType::Px(64.0))
        .sortable()
        .end(),
    TableColumn::new("Cost", ColumnWidthType::Px(64.0))
        .sortable()
        .end(),
    TableColumn::new("Can make", ColumnWidthType::Px(80.0))
        .sortable()
        .end(),
];

/// The In progress row: place, output, batches, bar, time left.
const JOB_COLUMNS: &[TableColumn] = &[
    TableColumn::new("#", ColumnWidthType::Px(22.0)),
    TableColumn::new("Item", ColumnWidthType::Share(1.0)),
    TableColumn::new("Batches", ColumnWidthType::Px(58.0)).end(),
    TableColumn::new("Run", ColumnWidthType::Px(80.0)),
    TableColumn::new("Left", ColumnWidthType::Px(48.0)).end(),
];

/// The Craft view's state.
#[derive(Resource, Debug)]
pub struct CraftRuntime {
    /// The Craft view shows in place of the Items view. Set by the switch;
    /// cleared by the switch and Esc.
    open: bool,
    /// The cue the last start owes: Done for a job inserted, Refused for a
    /// start [`plan_craft_start`] refused. Taken by [`play_craft_cue`] once
    /// the sound bank lands.
    cue: Option<ActionOutcomeType>,
    /// The picked recipe; the first shown row while none is.
    selected: Option<RecipeDesignId>,
    /// The batch count the amount row shows, from 1 to `max_batches`; 0
    /// while `max_batches` is.
    batches: u32,
    /// The category the rows show; `None` shows every one.
    filter: Option<ItemCategoryType>,
    /// The Recipes table's sort.
    sort: Option<TableSort>,
    /// The amount row's top: the batches the hold and the balance cover for
    /// the picked recipe, at most [`CRAFT_BATCHES_MAX`]; 0 when they cover
    /// none.
    /// Written each frame the view draws.
    max_batches: u32,
    /// The parts last built.
    view: CraftView,
}

impl Default for CraftRuntime {
    fn default() -> Self {
        Self {
            open: false,
            cue: None,
            selected: None,
            batches: 1,
            filter: None,
            sort: Some(TableSort::ascending(0)),
            max_batches: 0,
            view: CraftView::default(),
        }
    }
}

impl CraftRuntime {
    /// Whether the Craft view shows.
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Show the Craft view.
    pub(crate) fn open(&mut self) {
        self.open = true;
    }

    /// Show the Items view. Returns whether the Craft view showed.
    pub(crate) fn close(&mut self) -> bool {
        std::mem::take(&mut self.open)
    }

    /// The picked recipe.
    pub fn selected(&self) -> Option<&RecipeDesignId> {
        self.selected.as_ref()
    }

    /// The batch count the amount row shows: 0 when the ship can make none.
    pub fn batches(&self) -> u32 {
        self.batches
    }
}

/// Start `batches` batches of `recipe` on the player ship, written by the
/// Craft panel's Make and applied by [`apply_craft_start_commands`].
#[derive(Message, Clone, Debug, PartialEq, Eq)]
pub struct CraftStartCommand {
    /// The recipe.
    pub recipe: RecipeDesignId,
    /// Batches to run.
    pub batches: u32,
}

/// What the view's checks read off the player ship.
pub(crate) struct CraftSite {
    /// The hold less what running repair jobs hold back.
    hold: ShipInventory,
    /// The hold's load and capacity, in grams.
    load_g: (u64, u64),
    /// The ship's balance.
    own_cr: u32,
    /// The living station that offers Craft the ship is docked at; `None`
    /// when it is docked at none.
    station: Option<CraftStationAt>,
    /// A craft job runs.
    running: bool,
}

impl CraftSite {
    /// The ship is docked at a station the player owns: its recipes take no
    /// fee.
    fn owned(&self) -> bool {
        self.station.is_some_and(|at| at.owned)
    }
}

/// The head as built.
#[derive(Clone, Debug, PartialEq)]
struct HeadView {
    categories: Vec<ItemCategoryType>,
    filter: Option<ItemCategoryType>,
}

/// One Recipes row as drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct RecipeRow {
    recipe: RecipeDesignId,
    /// The output, with the count one batch makes past one: `PDC round x100`.
    makes: String,
    category: ItemCategoryType,
    /// `1 Alloy plate, 5 Iron ore`.
    needs: String,
    /// The game seconds of one batch.
    secs: u32,
    /// The fee of one batch here; `None` for none.
    fee_cr: Option<u32>,
    /// The batches the hold and the balance cover here.
    can_make: u32,
}

/// The Recipes table as drawn.
#[derive(Clone, Debug, PartialEq)]
struct TableView {
    rows: Vec<RecipeRow>,
    picked: Option<RecipeDesignId>,
    sort: Option<TableSort>,
}

/// The running job's row as drawn; its bar and time are written in place.
#[derive(Clone, Debug, PartialEq)]
struct JobView {
    name: String,
    category: ItemCategoryType,
    done: u32,
    queued: u32,
}

/// The Craft panel as drawn; its amount and gate are written in place.
#[derive(Clone, Debug, PartialEq)]
struct CardView {
    name: String,
    /// The site's tag: `SHIP` or `STATION`.
    site: &'static str,
    needs: Vec<(String, ItemCategoryType, u32, u32)>,
    out: (String, ItemCategoryType, u32),
    batch_secs: u32,
    batches: u32,
    fee_cr: u64,
    own_cr: u32,
    /// The hold's load after the batches, and its capacity, in grams.
    after_g: (u64, u64),
}

/// The parts of the Craft view as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CraftView {
    /// The head the parts were built into.
    body: Option<Entity>,
    head: Option<HeadView>,
    table: Option<TableView>,
    job: Option<Option<JobView>>,
    card: Option<Option<CardView>>,
}

/// The Craft view's page, shown while the view is open.
#[derive(Component)]
pub(crate) struct CraftPage;

/// The Craft view's head.
#[derive(Component)]
pub(crate) struct CraftHead;

/// The Recipes block's head.
#[derive(Component)]
pub(crate) struct RecipesHead;

/// The Recipes table's scrolling viewport.
#[derive(Component)]
pub(crate) struct RecipesScroll;

/// The In progress block's rows.
#[derive(Component)]
pub(crate) struct JobRows;

/// The In progress block's head.
#[derive(Component)]
pub(crate) struct JobHead;

/// A part of the running job written in place.
#[derive(Component, Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum JobFieldType {
    /// The time the job has left, in the row and the head.
    Left,
    /// The run bar.
    Run,
}

/// The Craft panel's rebuilt part: its head and the recipe card.
#[derive(Component)]
pub(crate) struct CardHead;

/// The Craft panel's rebuilt foot: Weight after.
#[derive(Component)]
pub(crate) struct CardFoot;

/// The Craft panel's amount line, shown while a recipe is picked.
#[derive(Component)]
pub(crate) struct CraftAmountLine;

/// The batch amount row.
#[derive(Component)]
pub(crate) struct CraftBatchAmount;

/// The Make verb.
#[derive(Component)]
pub(crate) struct CraftStartButton;

/// Whether `recipe` runs where the ship is, so the view lists it: a ship
/// recipe always; a station recipe only while the ship is docked at a living
/// station that offers Craft and whose advancement reaches the recipe's
/// floor. A missing capability hides a recipe; a missing input shows it at
/// Can make 0.
pub(crate) fn runs_here(recipe: &RecipeDesign, site: &CraftSite) -> bool {
    recipe.site.runs_at(site.station.map(|at| at.advancement))
}

/// The categories, in filter order, the outputs of the `recipes` shown at
/// `site` are in.
fn craft_categories(
    recipes: &GameRecipes,
    items: &GameItems,
    site: &CraftSite,
) -> Vec<ItemCategoryType> {
    let present: BTreeSet<usize> = recipes
        .iter()
        .filter(|recipe| runs_here(recipe, site))
        .filter_map(|recipe| {
            let category = items.design(recipe.output_item()).category;
            FILTER_ORDER.iter().position(|each| *each == category)
        })
        .collect();
    present
        .into_iter()
        .map(|index| FILTER_ORDER[index])
        .collect()
}

/// The recipes the rows show at `site`, ship recipes first, each by id:
/// those that run here and whose output is in `filter`.
fn shown_recipes<'a>(
    recipes: &'a GameRecipes,
    items: &GameItems,
    site: &CraftSite,
    filter: Option<ItemCategoryType>,
) -> Vec<&'a RecipeDesign> {
    let mut shown: Vec<&RecipeDesign> = recipes
        .iter()
        .filter(|recipe| runs_here(recipe, site))
        .filter(|recipe| {
            filter.is_none_or(|category| items.design(recipe.output_item()).category == category)
        })
        .collect();
    shown.sort_by_key(|recipe| (recipe.site.fee_cr() > 0, recipe.id.clone()));
    shown
}

/// The batches of `recipe` the ship can start at `site` now, a running job
/// aside: zero while one batch would be refused.
fn can_make(recipe: &RecipeDesign, site: &CraftSite) -> u32 {
    if plan_craft_start(recipe, 1, false, site.station, &site.hold, site.own_cr).is_err() {
        return 0;
    }
    craft_batches_max(recipe, site.owned(), &site.hold, site.own_cr)
}

/// The output's name, with the count one batch makes past one.
fn makes_name(recipe: &RecipeDesign, items: &GameItems) -> String {
    let name = &items.design(recipe.output_item()).name;
    match recipe.output_count() {
        1 => name.clone(),
        count => format!("{name} x{count}"),
    }
}

/// The Recipes row of `recipe` at `site`.
fn recipe_row(recipe: &RecipeDesign, items: &GameItems, site: &CraftSite) -> RecipeRow {
    let needs = recipe
        .inputs
        .iter()
        .map(|(item, count)| format!("{count} {}", items.design(item).name))
        .collect::<Vec<_>>()
        .join(", ");
    let fee = recipe.site.fee_at(site.owned());
    RecipeRow {
        recipe: recipe.id.clone(),
        makes: makes_name(recipe, items),
        category: items.design(recipe.output_item()).category,
        needs,
        secs: recipe.duration_secs.ceil() as u32,
        fee_cr: (fee > 0).then_some(fee),
        can_make: can_make(recipe, site),
    }
}

/// The rows in `sort` order.
fn sorted_rows(rows: Vec<RecipeRow>, sort: Option<TableSort>) -> Vec<RecipeRow> {
    let Some(sort) = sort else {
        return rows;
    };
    let keys: Vec<(i64, String)> = rows
        .iter()
        .map(|row| {
            let key = match sort.column {
                2 => i64::from(row.secs),
                3 => row.fee_cr.map_or(-1, i64::from),
                4 => i64::from(row.can_make),
                _ => 0,
            };
            (key, row.makes.clone())
        })
        .collect();
    let mut taken: Vec<Option<RecipeRow>> = rows.into_iter().map(Some).collect();
    sort.order(&keys)
        .into_iter()
        .filter_map(|index| taken[index].take())
        .collect()
}

/// The Craft panel of `batches` batches of `recipe` at `site`.
fn card_view(recipe: &RecipeDesign, items: &GameItems, site: &CraftSite, batches: u32) -> CardView {
    let output = items.design(recipe.output_item());
    let times = u64::from(batches);
    let needs = recipe
        .inputs
        .iter()
        .map(|(item, count)| {
            let design = items.design(item);
            (
                design.name.clone(),
                design.category,
                count.saturating_mul(batches),
                site.hold.count(item),
            )
        })
        .collect();
    let made = recipe.output_count().saturating_mul(batches);
    let taken_g: u64 = recipe
        .inputs
        .iter()
        .map(|(item, count)| items.design(item).stack_mass_g(*count) * times)
        .sum();
    let (load, capacity) = site.load_g;
    CardView {
        name: makes_name(recipe, items),
        site: recipe.site.tag(),
        needs,
        out: (output.name.clone(), output.category, made),
        batch_secs: recipe.duration_secs.ceil() as u32,
        batches,
        fee_cr: u64::from(recipe.site.fee_at(site.owned())) * times,
        own_cr: site.own_cr,
        after_g: (
            (load + output.stack_mass_g(made)).saturating_sub(taken_g),
            capacity,
        ),
    }
}

/// The player ship and what the view reads off it.
type PlayerCraftQuery<'w, 's> = Query<
    'w,
    's,
    (
        Entity,
        &'static ShipInventory,
        &'static ShipCredits,
        Option<&'static ShipRepairJobs>,
        Option<&'static ShipCraftJob>,
        Option<&'static DockedShip>,
    ),
    (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
>;

/// The player ship's [`CraftSite`], with the ship, or `None` with no player
/// ship or more than one.
fn player_site(
    q_player: &PlayerCraftQuery,
    stations: &CraftStations,
    items: &GameItems,
) -> Option<(Entity, CraftSite)> {
    let (ship, hold, credits, repairs, craft, docked) = q_player.single().ok()?;
    Some((
        ship,
        CraftSite {
            load_g: (u64::from(hold.used_g(items)), u64::from(hold.capacity_g())),
            hold: repairs.map_or_else(|| hold.clone(), |repairs| repairs.free_hold(hold)),
            own_cr: credits.0,
            station: stations.docked_at(ship, docked).map(|(_, at)| at),
            running: craft.is_some(),
        },
    ))
}

/// A panel of the side column: the panel surface, [`metrics::GAP_L`]
/// padding and gaps; `grow` takes the column's height the others leave.
fn side_panel(grow: bool) -> impl Bundle {
    (
        Node {
            flex_grow: if grow { 1.0 } else { 0.0 },
            flex_shrink: 0.0,
            min_height: px(0),
            flex_direction: FlexDirection::Column,
            row_gap: px(metrics::GAP_L),
            padding: UiRect::all(px(metrics::GAP_L)),
            border: UiRect::all(px(nova_ui::theme::BORDER_W)),
            overflow: Overflow::clip(),
            ..default()
        },
        panel(),
        ThemedRadius::panel(),
    )
}

/// Build the Craft view's page into the Inventory pane: the recipe panel
/// beside the side column of In progress over the Craft panel. The
/// reconcilers fill them.
pub(crate) fn craft_body(pane: &mut ChildSpawnerCommands, icons: &InterfaceIcons) {
    let _ = icons;
    pane.spawn((
        CraftPage,
        Name::new(CRAFT_PAGE),
        Node {
            display: Display::None,
            ..page_split()
        },
    ))
    .with_children(|split| {
        split
            .spawn((
                Name::new("CraftRecipePanel"),
                page_panel(Val::Auto, Overflow::clip()),
            ))
            .with_children(|panel| {
                panel.spawn((
                    CraftHead,
                    Node {
                        flex_direction: FlexDirection::Column,
                        flex_shrink: 0.0,
                        ..default()
                    },
                ));
                panel
                    .spawn(Node {
                        flex_grow: 1.0,
                        min_height: px(0),
                        flex_direction: FlexDirection::Column,
                        row_gap: px(metrics::GAP),
                        ..default()
                    })
                    .with_children(|section| {
                        section.spawn((
                            RecipesHead,
                            Node {
                                flex_direction: FlexDirection::Column,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                        section.spawn((
                            RecipesScroll,
                            Node {
                                flex_grow: 1.0,
                                min_height: px(0),
                                flex_direction: FlexDirection::Column,
                                overflow: Overflow::scroll_y(),
                                ..default()
                            },
                            ScrollPosition::default(),
                            Hovered::default(),
                        ));
                    });
            });
        split
            .spawn(Node {
                width: px(metrics::SIDE_PANEL_W),
                flex_shrink: 0.0,
                min_height: px(0),
                flex_direction: FlexDirection::Column,
                row_gap: px(metrics::GAP_L),
                ..default()
            })
            .with_children(|column| {
                column
                    .spawn((Name::new("CraftProgressPanel"), side_panel(false)))
                    .with_children(|panel| {
                        panel.spawn((
                            JobHead,
                            Node {
                                flex_direction: FlexDirection::Column,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                        panel.spawn((
                            JobRows,
                            Node {
                                flex_direction: FlexDirection::Column,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                    });
                column
                    .spawn((Name::new("CraftCardPanel"), side_panel(true)))
                    .with_children(|panel| {
                        panel.spawn((
                            CardHead,
                            Node {
                                flex_direction: FlexDirection::Column,
                                row_gap: px(metrics::GAP),
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                        panel
                            .spawn((
                                CraftAmountLine,
                                Node {
                                    display: Display::None,
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: px(metrics::GAP),
                                    flex_shrink: 0.0,
                                    ..default()
                                },
                            ))
                            .with_children(|line| {
                                line.spawn((
                                    CraftBatchAmount,
                                    amount_row(AmountSpec::new(CRAFT_AMOUNT)),
                                ))
                                .observe(on_craft_amount)
                                .entry::<Node>()
                                .and_modify(|mut node| {
                                    node.flex_grow = 1.0;
                                    node.min_width = px(0);
                                });
                                gated_verb(
                                    line,
                                    CRAFT_BUTTON.to_string(),
                                    ButtonSpec::control("Make").primary(),
                                    VerbGate::Disabled,
                                )
                                .insert(CraftStartButton)
                                .observe(on_craft_start);
                            });
                        panel.spawn((
                            CardFoot,
                            Node {
                                flex_direction: FlexDirection::Column,
                                flex_shrink: 0.0,
                                ..default()
                            },
                        ));
                    });
            });
    });
}

/// Spawn the head: the switch, the category filter and the Where filter.
fn spawn_head(head: &mut ChildSpawnerCommands, view: &HeadView) {
    head.spawn(head_row()).with_children(|row| {
        spawn_view_switch(row, true);
        row.spawn(Node {
            width: px(metrics::GAP_L),
            ..default()
        });
        row.spawn(segmented_container()).with_children(|seg| {
            let options = std::iter::once((None, "All")).chain(
                view.categories
                    .iter()
                    .map(|category| (Some(*category), category_label(*category))),
            );
            for (category, label) in options {
                let mut option = seg.spawn((
                    Name::new(format!("{CRAFT_FILTER_PREFIX}{label}")),
                    segmented_option_fit(label),
                    ButtonCueType::Owned,
                ));
                if category == view.filter {
                    option.insert(Selected);
                }
                option.observe(
                    move |_activate: On<Activate>,
                          mut runtime: ResMut<CraftRuntime>,
                          bank: Option<Res<SoundBank<UiSfx>>>,
                          mut commands: Commands| {
                        if runtime.filter != category {
                            runtime.filter = category;
                            play_menu_select(&mut commands, bank.as_deref());
                        }
                    },
                );
            }
        });
    });
}

/// Spawn the Recipes table.
fn spawn_table(scroll: &mut ChildSpawnerCommands, view: &TableView, icons: &InterfaceIcons) {
    let cols = RECIPE_COLUMNS;
    scroll
        .spawn((Name::new(CRAFT_RECIPES), data_table(cols, view.sort)))
        .observe(
            |change: On<TableSortChanged>, mut runtime: ResMut<CraftRuntime>| {
                runtime.sort = Some(change.sort);
            },
        )
        .with_children(|table| {
            for row in &view.rows {
                let mut entity = table.spawn((
                    Name::new(craft_row_name(&row.recipe)),
                    table_row(),
                    ButtonCueType::Owned,
                ));
                if view.picked.as_ref() == Some(&row.recipe) {
                    entity.insert(Selected);
                }
                let recipe = row.recipe.clone();
                entity.observe(
                    move |_activate: On<Activate>,
                          mut runtime: ResMut<CraftRuntime>,
                          bank: Option<Res<SoundBank<UiSfx>>>,
                          mut commands: Commands| {
                        if runtime.selected.as_ref() != Some(&recipe) {
                            runtime.selected = Some(recipe.clone());
                            runtime.batches = 1;
                            play_menu_select(&mut commands, bank.as_deref());
                        }
                    },
                );
                entity.with_children(|cells| {
                    cells.spawn(table_cell(&cols[0])).with_children(|cell| {
                        cell.spawn(cell_icon(
                            icons.category(row.category),
                            category_color(row.category),
                        ));
                        cell.spawn(cell_text(row.makes.clone(), CellInkType::Body));
                    });
                    cells
                        .spawn(table_cell(&cols[1]))
                        .with_child(cell_text(row.needs.clone(), CellInkType::Body));
                    cells.spawn(table_cell(&cols[2])).with_child((
                        value_unit_toned(row.secs.to_string(), "s", UiColorType::TextBody),
                        CellInkType::Body,
                    ));
                    cells
                        .spawn(table_cell(&cols[3]))
                        .with_children(|cell| match row.fee_cr {
                            Some(fee) => {
                                cell.spawn((
                                    value_unit_toned(
                                        cr_digits(u64::from(fee)),
                                        "cr",
                                        UiColorType::TextBody,
                                    ),
                                    CellInkType::Body,
                                ));
                            }
                            None => {
                                cell.spawn(cell_text("-", CellInkType::Dim));
                            }
                        });
                    cells.spawn(table_cell(&cols[4])).with_children(|cell| {
                        if row.can_make == 0 {
                            cell.spawn(text_toned("0", TextRole::Value, UiColorType::Danger));
                        } else {
                            cell.spawn(cell_text(
                                cr_digits(u64::from(row.can_make)),
                                CellInkType::Body,
                            ));
                        }
                    });
                });
            }
        });
}

/// Spawn the running job's row.
fn spawn_job(rows: &mut ChildSpawnerCommands, job: &JobView, icons: &InterfaceIcons) {
    let cols = JOB_COLUMNS;
    rows.spawn((Name::new(CRAFT_JOB_ROW), table_row()))
        .with_children(|cells| {
            cells
                .spawn(table_cell(&cols[0]))
                .with_child(cell_text("1", CellInkType::Dim));
            cells.spawn(table_cell(&cols[1])).with_children(|cell| {
                cell.spawn(cell_icon(
                    icons.category(job.category),
                    category_color(job.category),
                ));
                cell.spawn(cell_text(job.name.clone(), CellInkType::Body));
            });
            cells.spawn(table_cell(&cols[2])).with_child((
                value_unit_toned(
                    job.done.to_string(),
                    &format!("/ {}", job.queued),
                    UiColorType::TextBody,
                ),
                CellInkType::Body,
            ));
            cells
                .spawn(table_cell(&cols[3]))
                .with_child((JobFieldType::Run, bar(0.0, UiColorType::Accent)));
            cells
                .spawn(table_cell(&cols[4]))
                .with_child((JobFieldType::Left, cell_text("", CellInkType::Body)));
        });
}

/// Spawn the Craft panel's head and recipe card.
fn spawn_card(head: &mut ChildSpawnerCommands, card: &CardView, icons: &InterfaceIcons) {
    spawn_block_header(head, "Craft", card.name.clone(), |slot| {
        slot.spawn(tag(card.site, UiColorType::TextSecondary));
    });
    let total = card.batch_secs.saturating_mul(card.batches);
    head.spawn(recipe_card(RecipeSpec {
        needs: card
            .needs
            .iter()
            .map(|(name, category, need, have)| RecipeNeed {
                name: name.clone(),
                icon: icons.category(*category),
                tone: category_color(*category),
                need: *need,
                have: *have,
            })
            .collect(),
        over: format!("{total} s"),
        under: if card.batches > 1 {
            format!("{} s each", card.batch_secs)
        } else {
            String::new()
        },
        progress: None,
        out_label: "Makes",
        outs: vec![RecipeOut::make(
            &card.out.0,
            icons.category(card.out.1),
            category_color(card.out.1),
            card.out.2,
        )],
    }));
}

/// Spawn the Craft panel's foot: the fee of a station recipe and Weight
/// after.
fn spawn_card_foot(foot: &mut ChildSpawnerCommands, card: &CardView) {
    if card.fee_cr > 0 {
        let tone = if u64::from(card.own_cr) < card.fee_cr {
            UiColorType::Danger
        } else {
            UiColorType::Text
        };
        spawn_kv(
            foot,
            "Fee",
            value_unit_toned(cr_digits(card.fee_cr), "cr", tone),
        );
    }
    let (after, capacity) = card.after_g;
    let (value, unit) = mass_pair(after, capacity);
    let tone = if after > capacity {
        UiColorType::Danger
    } else {
        UiColorType::Text
    };
    spawn_kv(
        foot,
        "Weight after",
        (
            Name::new(CRAFT_WEIGHT_AFTER),
            value_unit_toned(value, &unit, tone),
        ),
    );
}

/// The containers the view fills, in one set.
#[derive(bevy::ecs::system::SystemParam)]
pub(crate) struct CraftParts<'w, 's> {
    page: Query<'w, 's, &'static mut Node, With<CraftPage>>,
    head: Query<'w, 's, Entity, With<CraftHead>>,
    recipes_head: Query<'w, 's, Entity, With<RecipesHead>>,
    scroll: Query<'w, 's, Entity, With<RecipesScroll>>,
    jobs: Query<'w, 's, Entity, With<JobRows>>,
    job_head: Query<'w, 's, Entity, With<JobHead>>,
    card: Query<'w, 's, Entity, With<CardHead>>,
    foot: Query<'w, 's, Entity, With<CardFoot>>,
    line: Query<'w, 's, &'static mut Node, (With<CraftAmountLine>, Without<CraftPage>)>,
}

/// Fill the head, the Recipes table, the job row and the Craft panel from
/// the recipes and the player ship, rebuilding each only when what it shows
/// changes. A page a new body spawned starts with nothing drawn, so it
/// fills on its first frame.
#[expect(
    clippy::too_many_arguments,
    reason = "the catalogs, the ship, the stations and the containers"
)]
pub(crate) fn update_craft_view(
    mut commands: Commands,
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    icons: Res<InterfaceIcons>,
    mut runtime: ResMut<CraftRuntime>,
    q_player: PlayerCraftQuery,
    stations: CraftStations,
    mut parts: CraftParts,
) {
    let Ok(head) = parts.head.single() else {
        runtime.view = CraftView::default();
        return;
    };
    let display = if runtime.open {
        Display::Flex
    } else {
        Display::None
    };
    for mut node in &mut parts.page {
        if node.display != display {
            node.display = display;
        }
    }
    if runtime.view.body != Some(head) {
        runtime.view = CraftView {
            body: Some(head),
            ..default()
        };
    }
    let (Some(items), Some(recipes)) = (items.as_deref(), recipes.as_deref()) else {
        return;
    };
    let Some((ship, site)) = player_site(&q_player, &stations, items) else {
        return;
    };
    let runtime = &mut *runtime;
    let categories = craft_categories(recipes, items, &site);
    if runtime
        .filter
        .is_some_and(|filter| !categories.contains(&filter))
    {
        runtime.filter = None;
    }
    let shown = shown_recipes(recipes, items, &site, runtime.filter);
    let rows = sorted_rows(
        shown
            .iter()
            .map(|recipe| recipe_row(recipe, items, &site))
            .collect(),
        runtime.sort,
    );
    if !runtime
        .selected
        .as_ref()
        .is_some_and(|selected| rows.iter().any(|row| row.recipe == *selected))
    {
        runtime.selected = rows.first().map(|row| row.recipe.clone());
        runtime.batches = 1;
    }
    let picked = runtime
        .selected
        .as_ref()
        .map(|selected| recipes.design(selected));
    runtime.max_batches = picked.map_or(0, |recipe| {
        craft_batches_max(recipe, site.owned(), &site.hold, site.own_cr)
    });
    runtime.batches = craft_amount(runtime.batches.max(1), runtime.max_batches).value;

    let head_view = HeadView {
        categories,
        filter: runtime.filter,
    };
    if runtime.view.head.as_ref() != Some(&head_view) {
        commands.entity(head).despawn_children();
        commands
            .entity(head)
            .with_children(|head| spawn_head(head, &head_view));
        runtime.view.head = Some(head_view);
    }

    let table = TableView {
        rows,
        picked: runtime.selected.clone(),
        sort: runtime.sort,
    };
    if runtime.view.table.as_ref() != Some(&table) {
        for entity in &parts.recipes_head {
            commands.entity(entity).despawn_children();
            let count = table.rows.len().to_string();
            commands.entity(entity).with_children(|head| {
                head.spawn(block_header("Recipes", count));
            });
        }
        for entity in &parts.scroll {
            commands.entity(entity).despawn_children();
            commands
                .entity(entity)
                .with_children(|scroll| spawn_table(scroll, &table, &icons));
        }
        runtime.view.table = Some(table);
    }

    let job = q_player
        .get(ship)
        .ok()
        .and_then(|(.., job, _)| job)
        .and_then(|job| {
            let recipe = recipes.get(&job.recipe)?;
            let output = items.design(recipe.output_item());
            Some(JobView {
                name: makes_name(recipe, items),
                category: output.category,
                done: job.done,
                queued: job.queued,
            })
        });
    if runtime.view.job.as_ref() != Some(&job) {
        for entity in &parts.jobs {
            commands.entity(entity).despawn_children();
            if let Some(job) = &job {
                commands
                    .entity(entity)
                    .with_children(|rows| spawn_job(rows, job, &icons));
            }
        }
        let count = usize::from(job.is_some()).to_string();
        for entity in &parts.job_head {
            commands.entity(entity).despawn_children();
            let count = count.clone();
            commands.entity(entity).with_children(|head| {
                spawn_block_header(head, "In progress", count, |slot| {
                    slot.spawn(head_label("Done in"));
                    slot.spawn((
                        Name::new(CRAFT_DONE_IN),
                        JobFieldType::Left,
                        text("-", TextRole::Value),
                    ));
                });
            });
        }
        runtime.view.job = Some(job);
    }

    // At `0 / 0` the card shows one batch, so it reads what one takes and
    // the hold is short of, never `need 0`.
    let card = picked.map(|recipe| card_view(recipe, items, &site, runtime.batches.max(1)));
    if runtime.view.card.as_ref() != Some(&card) {
        for entity in &parts.card {
            commands.entity(entity).despawn_children();
            if let Some(card) = &card {
                commands
                    .entity(entity)
                    .with_children(|head| spawn_card(head, card, &icons));
            }
        }
        for entity in &parts.foot {
            commands.entity(entity).despawn_children();
            if let Some(card) = &card {
                commands
                    .entity(entity)
                    .with_children(|foot| spawn_card_foot(foot, card));
            }
        }
        let display = if card.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        for mut node in &mut parts.line {
            if node.display != display {
                node.display = display;
            }
        }
        runtime.view.card = Some(card);
    }
}

/// Write the running job's bar and time left, the amount row and the Make
/// gate in place, so a drag keeps its slider. The amount is written only
/// on a difference, so it does not fight a drag.
#[expect(
    clippy::too_many_arguments,
    reason = "the catalogs, the ship, the stations and the parts written in place"
)]
#[expect(clippy::type_complexity, reason = "the parts written in place")]
pub(crate) fn sync_craft_view(
    mut commands: Commands,
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    runtime: Res<CraftRuntime>,
    q_player: PlayerCraftQuery,
    stations: CraftStations,
    mut q_field: Query<(&JobFieldType, Option<&mut Text>, Option<&mut Bar>)>,
    mut q_amount: Query<(Entity, &mut Amount), With<CraftBatchAmount>>,
    q_children: Query<&Children>,
    q_focused: Query<(), (With<AmountField>, With<TextFieldFocused>)>,
    mut q_make: Query<&mut VerbGate, With<CraftStartButton>>,
) {
    let (Some(items), Some(recipes)) = (items.as_deref(), recipes.as_deref()) else {
        return;
    };
    let Some((ship, site)) = player_site(&q_player, &stations, items) else {
        return;
    };
    let job = q_player
        .get(ship)
        .ok()
        .and_then(|(.., job, _)| job)
        .and_then(|job| Some((job, recipes.get(&job.recipe)?)));
    let left = job.map_or_else(
        || "-".to_string(),
        |(job, recipe)| format!("{:.0} s", job.remaining_secs(recipe).ceil()),
    );
    let run = job.map_or(0.0, |(job, recipe)| job.progress(recipe).clamp(0.0, 1.0));
    for (field, text, bar) in &mut q_field {
        match (field, text, bar) {
            (JobFieldType::Left, Some(mut text), _) if text.0 != left => text.0.clone_from(&left),
            (JobFieldType::Run, _, Some(mut bar)) => {
                bar.set_if_neq(Bar(run));
            }
            _ => {}
        }
    }
    let picked = runtime
        .selected
        .as_ref()
        .and_then(|selected| recipes.get(selected));
    for (row, mut amount) in &mut q_amount {
        if picked.is_some() {
            let wanted = craft_amount(runtime.batches, runtime.max_batches);
            if *amount != wanted {
                *amount = wanted;
            }
        } else {
            for part in q_children.iter_descendants(row) {
                if q_focused.contains(part) {
                    commands.entity(part).remove::<TextFieldFocused>();
                }
            }
        }
    }
    let gate = match picked {
        Some(recipe)
            if plan_craft_start(
                recipe,
                runtime.batches(),
                site.running,
                site.station,
                &site.hold,
                site.own_cr,
            )
            .is_ok() =>
        {
            VerbGate::Ready
        }
        _ => VerbGate::Disabled,
    };
    for mut make in &mut q_make {
        make.set_if_neq(gate.clone());
    }
}

/// The batch amount row for `batches` of the `max` the hold and the balance
/// cover: from 1 to `max`, or `0 / 0`, a short row, when `max` is 0.
pub(crate) fn craft_amount(batches: u32, max: u32) -> Amount {
    if max == 0 {
        Amount {
            value: 0,
            min: 1,
            max: 0,
        }
    } else {
        Amount {
            value: batches.clamp(1, max),
            min: 1,
            max,
        }
    }
}

/// Take a move of the amount row as the batch count. The row clamps it from
/// 1 to the most the hold and the balance cover, and the kit row ticks.
fn on_craft_amount(changed: On<AmountChanged>, mut runtime: ResMut<CraftRuntime>) {
    let batches = craft_amount(changed.value, runtime.max_batches).value;
    if runtime.batches != batches {
        runtime.batches = batches;
    }
}

/// Start the amount row's count of the picked recipe. A disabled Make
/// starts nothing; the button widget drops a press on it, and this guard
/// reads the gate, so it also drops an `Activate` triggered directly.
fn on_craft_start(
    activate: On<Activate>,
    q_gate: Query<&VerbGate>,
    runtime: Res<CraftRuntime>,
    mut starts: MessageWriter<CraftStartCommand>,
) {
    if q_gate
        .get(activate.entity)
        .is_ok_and(|gate| *gate != VerbGate::Ready)
    {
        return;
    }
    if let Some(recipe) = runtime.selected.clone() {
        starts.write(CraftStartCommand {
            recipe,
            batches: runtime.batches(),
        });
    }
}

/// Apply each [`CraftStartCommand`]: check it again against the live ship
/// by [`plan_craft_start`] and insert the [`ShipCraftJob`], or refuse it with
/// the deny cue.
/// Make is disabled on the same check, so a refusal here means the ship
/// changed between the draw and the press.
pub(crate) fn apply_craft_start_commands(
    mut starts: MessageReader<CraftStartCommand>,
    items: Option<Res<GameItems>>,
    recipes: Option<Res<GameRecipes>>,
    q_player: PlayerCraftQuery,
    stations: CraftStations,
    mut runtime: ResMut<CraftRuntime>,
    mut commands: Commands,
) {
    let (Some(items), Some(recipes)) = (items.as_deref(), recipes.as_deref()) else {
        starts.clear();
        return;
    };
    for start in starts.read() {
        let Some((ship, site)) = player_site(&q_player, &stations, items) else {
            continue;
        };
        let Some(recipe) = recipes.get(&start.recipe) else {
            continue;
        };
        match plan_craft_start(
            recipe,
            start.batches,
            site.running,
            site.station,
            &site.hold,
            site.own_cr,
        ) {
            Ok(()) => {
                commands
                    .entity(ship)
                    .insert(ShipCraftJob::new(recipe.id.clone(), start.batches));
                runtime.batches = 1;
                runtime.cue = Some(ActionOutcomeType::Done);
                // One start a pass: the query does not see the job inserted
                // above, so a second start would pass the running check.
                starts.clear();
                return;
            }
            Err(refusal) => {
                info!(
                    "apply_craft_start_commands: {} refused: {refusal:?}",
                    recipe.id
                );
                runtime.cue = Some(ActionOutcomeType::Refused);
            }
        }
    }
}

/// Wheel-scroll the Recipes table while the pointer is over it.
pub(crate) fn scroll_craft_recipes(
    mut wheel: MessageReader<MouseWheel>,
    q_scroll: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, Option<&Hovered>),
        With<RecipesScroll>,
    >,
) {
    if !q_scroll
        .iter()
        .any(|(_, _, hovered)| hovered.is_some_and(Hovered::get))
    {
        wheel.clear();
        return;
    }
    drive_wheel_scroll(wheel, q_scroll);
}

/// Play the cue the last start owes once the sound bank lands.
pub(crate) fn play_craft_cue(
    mut runtime: ResMut<CraftRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if bank.is_none() {
        return;
    }
    if let Some(outcome) = runtime.cue.take() {
        play_outcome_cue(&mut commands, bank.as_deref(), outcome);
    }
}

/// Drives the Craft view.
pub(crate) struct CraftViewPlugin;

impl Plugin for CraftViewPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<CraftRuntime>();
        app.add_message::<CraftStartCommand>();
        // Every view system reads the item and recipe catalogs, which land
        // only at the mod merge.
        app.configure_sets(
            Update,
            CraftViewSystems
                .run_if(resource_exists::<GameItems>)
                .run_if(resource_exists::<GameRecipes>),
        );
        app.add_systems(
            Update,
            (
                apply_craft_start_commands,
                scroll_craft_recipes,
                update_craft_view,
                sync_craft_view,
                play_craft_cue,
            )
                .chain()
                .in_set(CraftViewSystems),
        );
    }
}

/// System set for the Craft view's per-frame work. Runs after the interface
/// builds its pane body (`InterfaceSystems`).
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct CraftViewSystems;

#[cfg(test)]
mod tests;
