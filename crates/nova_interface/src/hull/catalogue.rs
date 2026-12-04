//! The Hull page's Catalogue view: the parts the docked station builds, as
//! a kit table beside the part detail. A view of the page, not an overlay;
//! it opens only while the ship is docked at a living station that refits.
//!
//! The list panel's head holds the view switch, the Parts title and the type
//! filter. Each row is one part the station builds: its family icon and
//! name, its type, size, mass, armor, price and Source. Source says where
//! the parts come from: In hold (all from the ship's hold), Buy (some bought
//! from the station on Place), Out of stock (neither hold covers a recipe
//! item; the row is muted). A price the ship cannot pay paints Danger. The
//! table sorts by a head press; the filter only filters rows. A legend at
//! the panel's foot shows the three Source chips; a hover on one says what
//! it means.
//!
//! The detail panel shows the picked part: its name and type, its turning 3D
//! preview, its Size, Mass, Armor and Sockets, the Craft block and, when the
//! part can replace the selected section, a table of the two against each
//! other. The preview turns on its own until the player drags it with the
//! right button over it; the part's sockets draw on it.
//!
//! The Craft block is the Craft button, on top as the Craft view's is, then
//! the recipe card (each recipe part as `xN`, in the danger tone while the
//! hold and the station's stock together fall short, and the price), then the part's whole Recipe at the craft site: the step
//! chain and the Raw table of every part, as if nothing were held
//! ([`recipe_rows`]). It reads the same before and after a Craft and with
//! every part held; it lists requirements, not missing items. A recipe the
//! planner refuses shows Unavailable with the reason, and no chain or Raw.
//!
//! Craft queues only the short parts the craft queue does not already make
//! ([`section_parts_build`]),
//! into the craft queue, with a [`CraftStartCommand`]; it never builds the
//! section. It is disabled while nothing is short, while the queue makes
//! every short part, or while the plan is refused. Place puts the part in
//! hand ([`HeldPart`]) and returns to the Sections view, where the placement
//! ghost (`super::ghost`) shows where a click adds it. Swap raises a
//! [`SectionSwapCommand`] for the selected section. Place is disabled for a
//! part out of stock or past the balance.
//!
//! Touch this module when changing what the catalogue lists or shows.

use bevy::{
    app::Propagate, camera::visibility::RenderLayers, picking::hover::Hovered, prelude::*,
    ui_widgets::Activate, window::WindowFocused,
};
use nova_gameplay::prelude::*;
use nova_hud::prelude::{
    spawn_hull_preview_scene, sync_hull_preview_lights, HullPreviewCamera, HullPreviewLight,
    HullPreviewOwnerType, HullPreviewScene, HullPreviewTurntable,
};
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    input_mode::prelude::InputMode,
    prelude::*,
    theme::{ActiveUiTheme, UiColorType, BORDER_W},
};

use super::{
    app::{spawn_hull_view_switch, HullCataloguePage, HullScrollMarker},
    panel::{mass_text, size_text, MASS_UNIT},
    rebuild::{ResolvedSite, StationSite},
    refit::{swap_refusal_gate, SectionSwapCommand},
    scene::{HullCameraMarker, HullRuntime, HullViewType},
    sections::design_section_code,
};
use crate::{
    craft::{
        player_site, queue_pending_g, recipe_rows, section_parts_build, spawn_steps_and_raw,
        ChainStepView, CraftAskType, CraftStartCommand, PlayerCraftQuery, RawView,
    },
    icons::{InterfaceIcons, SectionIconType},
    inventory::{category_color, InventoryShips},
    pane::{gated_verb, InterfacePaneType},
    terminal::NovaOsAppInput,
    viewer::{orbit_eye, OrbitGesture},
};

/// The render layer of the part preview: above the interface's own layers
/// (20 to 22) and the menu's (23), below the hull cards' (26 on).
const PART_PREVIEW_LAYER: usize = 24;

/// The part preview camera's order: before the interface's render-to-texture
/// pass (-20), and apart from the ship camera (-31) and the map's (-30).
const PART_PREVIEW_ORDER: isize = -32;

/// The height of the part preview in the detail panel, in logical px.
const PART_PREVIEW_H: f32 = 180.0;

/// The socket marks' line width (px), the editor's and the Parts gallery's:
/// under Bevy's 2 px default, so the marks do not outweigh the part.
const SOCKET_LINE_WIDTH: f32 = 1.0;

/// The Price column's index: the table opens sorted by it.
const PRICE_COLUMN: usize = 5;

/// The prefix of a part row's name: `ShipPart-<id>`.
pub const HULL_PART_PREFIX: &str = "HullPart-";
/// The prefix of a filter option's name: `ShipPartFilter-<label>`.
pub const HULL_PART_FILTER_PREFIX: &str = "HullPartFilter-";
/// The name of the detail panel's Craft card, for driven runs.
pub const HULL_BUILD_CARD: &str = "HullBuildCard";
/// The name of the detail panel's Craft, for driven runs.
pub const HULL_BUILD: &str = "HullBuild";
/// The name of the part preview's scene root, for driven runs: one while the
/// Catalogue view shows a part, none once the view or the pane goes.
pub const HULL_PART_PREVIEW_SCENE: &str = "HullPartPreviewScene";

/// The parts table's columns.
const PART_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Part", ColumnWidthType::Share(2.7)).sortable(),
    TableColumn::new("Type", ColumnWidthType::Share(1.2)).sortable(),
    TableColumn::new("Size", ColumnWidthType::Share(1.0)),
    TableColumn::new("Mass", ColumnWidthType::Share(1.0))
        .end()
        .sortable(),
    TableColumn::new("Armor", ColumnWidthType::Share(1.0))
        .end()
        .sortable(),
    TableColumn::new("Price", ColumnWidthType::Share(1.0))
        .end()
        .sortable(),
    TableColumn::new("Source", ColumnWidthType::Px(120.0)).sortable(),
];

/// The Against table's columns: the value's name, the selected section's
/// value and the part's. The block's head names the section's code.
const AGAINST_COLUMNS: [TableColumn; 3] = [
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("Fitted", ColumnWidthType::Px(80.0)).end(),
    TableColumn::new("This", ColumnWidthType::Px(80.0)).end(),
];

/// The Catalogue view's filter, sort and picked part. Kept while the pane
/// is open; the pick is dropped when it closes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CatalogueState {
    pub(crate) filter: GalleryCategory,
    pub(crate) sort: Option<TableSort>,
    pub(crate) picked: Option<String>,
}

impl Default for CatalogueState {
    fn default() -> Self {
        Self {
            filter: GalleryCategory::All,
            sort: Some(TableSort::ascending(PRICE_COLUMN)),
            picked: None,
        }
    }
}

/// Where a part's recipe items come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PartSourceType {
    /// Every item is in the ship's hold.
    InHold,
    /// Some items are bought from the station on Place.
    Buy,
    /// The hold and the station's stock together miss an item.
    OutOfStock,
}

impl PartSourceType {
    /// The chip word and state.
    fn chip(self) -> (&'static str, StateChipType) {
        match self {
            Self::InHold => ("In hold", StateChipType::Working),
            Self::Buy => ("Buy", StateChipType::Waiting),
            Self::OutOfStock => ("Out of stock", StateChipType::Fault),
        }
    }

    /// What the legend's hover says the chip means.
    fn meaning(self) -> &'static str {
        match self {
            Self::InHold => "Parts you own",
            Self::Buy => "Bought from the station when you place",
            Self::OutOfStock => "None in your hold or at the station",
        }
    }
}

/// One part the station builds, as the table and the detail show it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PartRow {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) family: SectionIconType,
    pub(crate) category: GalleryCategory,
    pub(crate) size: String,
    pub(crate) mass: f32,
    pub(crate) armor: f32,
    pub(crate) sockets: usize,
    /// The price with every bought item at the station's ask; `None` while
    /// it is out of stock.
    pub(crate) price_cr: Option<u32>,
    /// The ship's balance does not cover the price.
    pub(crate) short: bool,
    pub(crate) source: PartSourceType,
    /// Each recipe item: its name, category, count, and whether the hold
    /// and the station's stock together have fewer.
    pub(crate) needs: Vec<(String, ItemCategoryType, u32, bool)>,
}

impl PartRow {
    /// Place works: the parts are there and the balance covers the price.
    pub(crate) fn ready(&self) -> bool {
        self.source != PartSourceType::OutOfStock && !self.short
    }
}

/// The row for `offered` against the station's `stock`/`stock_cr` and the
/// ship's `own`/`own_cr`, by [`plan_recipe_payment`]'s split, the ship's
/// hold first, with the station's `refit_percent` research bonus. The split
/// is planned against an unbounded balance, so a part the ship cannot pay
/// for still shows its price and its source.
pub(crate) fn part_row(
    items: &GameItems,
    (offered, refit_percent): (&SectionConfig, i32),
    stock: &ShipInventory,
    stock_cr: u32,
    own: &ShipInventory,
    own_cr: u32,
) -> PartRow {
    let recipe = &offered.base.build;
    let (price_cr, source) = match plan_recipe_payment(
        items,
        (recipe, refit_percent),
        stock,
        stock_cr,
        own,
        u32::MAX,
    ) {
        Ok(payment) if payment.bought.is_empty() => {
            (Some(payment.price_cr), PartSourceType::InHold)
        }
        Ok(payment) => (Some(payment.price_cr), PartSourceType::Buy),
        Err(_) => (None, PartSourceType::OutOfStock),
    };
    let collider = offered.base.collider.unwrap_or_default();
    PartRow {
        id: offered.base.id.clone(),
        name: offered.base.name.clone(),
        family: SectionIconType::of(offered.kind.class()),
        category: GalleryCategory::of(&offered.kind),
        size: size_text(collider.aabb_half_extents() * 2.0),
        mass: section_mass(offered),
        armor: offered.base.health,
        sockets: offered.base.link_points.len(),
        price_cr,
        short: price_cr.is_some_and(|price| price > own_cr),
        source,
        needs: recipe
            .parts
            .iter()
            .map(|(item, &count)| {
                let design = items.design(item);
                (
                    design.name.clone(),
                    design.category,
                    count,
                    own.count(item) + stock.count(item) < count,
                )
            })
            .collect(),
    }
}

/// The sort key of `row` in `column`: a figure column sorts by its figure,
/// a word column by its word.
fn sort_key(row: &PartRow, column: usize) -> (u64, String) {
    match column {
        0 => (0, row.name.clone()),
        1 => (0, row.category.label().to_string()),
        2 => (0, row.size.clone()),
        3 => ((row.mass * 1000.0) as u64, String::new()),
        4 => (row.armor as u64, String::new()),
        // Out of stock has no price: it sorts after every priced part.
        5 => (row.price_cr.map_or(u64::MAX, u64::from), String::new()),
        _ => (row.source as u64, String::new()),
    }
}

/// The rows the table shows: those `filter` takes, in `sort`'s order.
pub(crate) fn shown_rows(
    rows: &[PartRow],
    filter: GalleryCategory,
    sort: Option<TableSort>,
) -> Vec<PartRow> {
    let kept: Vec<&PartRow> = rows
        .iter()
        .filter(|row| filter == GalleryCategory::All || row.category == filter)
        .collect();
    match sort {
        Some(sort) => {
            let keys: Vec<(u64, String)> =
                kept.iter().map(|row| sort_key(row, sort.column)).collect();
            sort.order(&keys)
                .into_iter()
                .map(|index| kept[index].clone())
                .collect()
        }
        None => kept.into_iter().cloned().collect(),
    }
}

/// The station's parts, one row each in its builds order, or `None` while
/// the ship is not docked at a living station that refits.
fn station_rows(
    items: &GameItems,
    sections: &GameSections,
    site: &StationSite,
    ships: &InventoryShips,
) -> Option<Vec<PartRow>> {
    if !site.gate(StationServiceType::Refit) {
        return None;
    }
    let resolved = site.resolve(StationServiceType::Refit)?;
    let (_, own, _, own_cr) = ships.ship(resolved.player);
    let (_, _, builds) = resolved.partner?;
    let (stock, stock_cr) = resolved.site_stock(|site| {
        let (_, stock, _, credits) = ships.ship(site);
        Some((stock, credits))
    })?;
    Some(
        builds
            .iter()
            .map(|id| {
                // Station lint refuses an unknown id; a record that skipped
                // lint fails here rather than listing nothing for it.
                sections.get_section(id).unwrap_or_else(|| {
                    panic!("station builds '{id}', which GameSections lacks; station lint refuses this")
                })
            })
            .filter(|offered| !offered.base.hide_in_editor)
            .map(|offered| {
                part_row(
                    items,
                    (offered, resolved.refit_percent),
                    stock,
                    stock_cr,
                    own,
                    own_cr,
                )
            })
            .collect(),
    )
}

/// The parts list panel's head, with what it last drew.
#[derive(Component, Default)]
pub(crate) struct HullCatalogueList(Option<ListView>);

/// The parts table's scroll node, with what it last drew.
#[derive(Component, Default)]
pub(crate) struct HullCatalogueTable(Option<ListView>);

/// What the list panel shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ListView {
    rows: Vec<PartRow>,
    filter: GalleryCategory,
    sort: Option<TableSort>,
    picked: Option<String>,
}

/// The detail panel, with what it last drew.
#[derive(Component, Default)]
pub(crate) struct HullCatalogueDetail(Option<DetailView>);

/// What the detail panel shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DetailView {
    row: PartRow,
    against: Option<AgainstView>,
    /// `None` with no craft site or no recipe catalog.
    build: Option<BuildView>,
}

/// The Craft block's whole Recipe for the picked part and Craft's gate.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BuildView {
    /// The step chain and the Raw table of every recipe part at the craft
    /// site, or why the planner refuses them.
    recipe: Result<(Vec<ChainStepView>, RawView), CraftRefusalType>,
    gate: VerbGate,
}

/// The selected section the picked part can replace, against the part.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AgainstView {
    section: String,
    code: String,
    mass: f32,
    armor: f32,
    gate: VerbGate,
}

/// Marks the detail panel's preview, which shows [`HullPartPreview`]'s image.
#[derive(Component)]
pub(crate) struct HullPartPreviewImage;

/// The picked part's 3D preview scene, the part it shows, and the right
/// button drag that turns it. A new pick builds a new scene, so the turn the
/// player gave the last part goes with it.
#[derive(Resource, Default)]
pub(crate) struct HullPartPreview {
    part: Option<String>,
    scene: Option<HullPreviewScene>,
    /// The part's entity in the scene, whose sockets draw.
    shown: Option<Entity>,
    drag: PartDragType,
}

impl HullPartPreview {
    /// The right button belongs to the preview: a drag turns it, or a
    /// cancelled drag's button is still down. The Sections view's orbit
    /// ignores the button until it is released.
    pub(crate) fn owns_pointer(&self) -> bool {
        self.drag != PartDragType::Idle
    }
}

/// The right button drag on the part preview.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PartDragType {
    /// No drag: the right button is not the preview's.
    #[default]
    Idle,
    /// A right press began over the preview: the motion turns it.
    Turning,
    /// The drag was cancelled with the button still down: the view or the
    /// pane changed, or the pick did. The press stays the preview's until
    /// release, so it never turns the Sections view instead.
    Spent,
}

/// The group the part preview's socket marks draw in, on
/// [`PART_PREVIEW_LAYER`] only, so the preview camera draws them and no other.
#[derive(Clone, Default, Reflect, GizmoConfigGroup)]
pub(crate) struct HullPartGizmos;

/// The config of [`HullPartGizmos`].
pub(crate) fn hull_part_gizmo_config() -> GizmoConfig {
    GizmoConfig {
        render_layers: RenderLayers::layer(PART_PREVIEW_LAYER),
        line: GizmoLineConfig {
            width: SOCKET_LINE_WIDTH,
            ..default()
        },
        ..default()
    }
}

/// Build the Catalogue view's page into the pane body, hidden until the
/// view shows: the list panel beside the detail panel.
pub(crate) fn spawn_hull_catalogue(body: &mut ChildSpawnerCommands) {
    body.spawn((
        HullCataloguePage,
        Name::new("HullCataloguePage"),
        Node {
            display: Display::None,
            ..page_split()
        },
    ))
    .with_children(|page| {
        page.spawn((
            Name::new("HullCatalogueList"),
            page_panel(Val::Auto, Overflow::clip()),
        ))
        .with_children(|panel| {
            panel.spawn((
                HullCatalogueList::default(),
                Node {
                    flex_direction: FlexDirection::Column,
                    flex_shrink: 0.0,
                    ..default()
                },
            ));
            panel.spawn((
                HullCatalogueTable::default(),
                HullScrollMarker,
                Name::new("HullPartTable"),
                Node {
                    flex_grow: 1.0,
                    min_height: Val::Px(0.0),
                    flex_direction: FlexDirection::Column,
                    overflow: Overflow::scroll_y(),
                    ..default()
                },
                ScrollPosition::default(),
                Hovered::default(),
            ));
            spawn_source_legend(panel);
        });
        page.spawn((
            HullCatalogueDetail::default(),
            HullScrollMarker,
            Name::new("HullCatalogueDetail"),
            detail_panel(Overflow::scroll_y()),
            ScrollPosition::default(),
            Hovered::default(),
        ));
    });
}

/// The list panel's foot: each Source chip, its meaning on hover.
fn spawn_source_legend(panel: &mut ChildSpawnerCommands) {
    panel
        .spawn((
            Node {
                padding: UiRect::top(Val::Px(metrics::GAP)),
                border: UiRect::top(Val::Px(BORDER_W)),
                flex_direction: FlexDirection::Row,
                flex_wrap: FlexWrap::Wrap,
                align_items: AlignItems::Center,
                // Wider than a chip's own mark-to-word gap, so each word
                // reads with its own mark.
                column_gap: Val::Px(metrics::GAP_L),
                row_gap: Val::Px(metrics::GAP_S),
                flex_shrink: 0.0,
                ..default()
            },
            BorderColor::all(Color::NONE),
            ThemedRoleBorder(UiPaintType::BlockRule),
        ))
        .with_children(|legend| {
            for source in [
                PartSourceType::InHold,
                PartSourceType::Buy,
                PartSourceType::OutOfStock,
            ] {
                let (word, state) = source.chip();
                legend
                    .spawn((
                        Node::default(),
                        Tooltip(source.meaning().to_string()),
                        Pickable {
                            should_block_lower: false,
                            is_hoverable: true,
                        },
                    ))
                    .with_child(state_chip(word, state));
            }
        });
}

/// Keep the Catalogue view current while it shows: rebuild the list when a
/// row, the filter, the sort or the pick changes, and the detail when the
/// picked part, its price or source, its Craft block, or its swap against
/// the selected section changes. With no valid pick the first shown row is
/// picked. Runs only once the item catalog lands, which [`InventoryShips`]
/// reads.
#[expect(
    clippy::too_many_arguments,
    reason = "the listing, both panels, the craft plan and the swap plan"
)]
pub(crate) fn update_hull_catalogue(
    mut commands: Commands,
    mut runtime: ResMut<HullRuntime>,
    (sections, recipes): (Option<Res<GameSections>>, Option<Res<GameRecipes>>),
    icons: Res<InterfaceIcons>,
    site: StationSite,
    (ships, q_player, stations): (InventoryShips, PlayerCraftQuery, CraftStations),
    mut q_list: Query<(Entity, &mut HullCatalogueList)>,
    mut q_table: Query<(Entity, &mut HullCatalogueTable)>,
    mut q_detail: Query<(Entity, &mut HullCatalogueDetail)>,
) {
    if !runtime.active || runtime.view != HullViewType::Catalogue {
        return;
    }
    let Some(sections) = sections else {
        return;
    };
    let items = ships.items();
    let Some(rows) = station_rows(items, &sections, &site, &ships) else {
        return;
    };
    let state = runtime.catalogue.clone();
    let shown = shown_rows(&rows, state.filter, state.sort);
    let picked = state
        .picked
        .filter(|id| shown.iter().any(|row| &row.id == id))
        .or_else(|| shown.first().map(|row| row.id.clone()));
    if runtime.catalogue.picked != picked {
        runtime.catalogue.picked.clone_from(&picked);
    }
    let list = ListView {
        rows: shown,
        filter: state.filter,
        sort: state.sort,
        picked: picked.clone(),
    };
    for (entity, mut drawn) in &mut q_list {
        if drawn.0.as_ref() == Some(&list) {
            continue;
        }
        commands.entity(entity).despawn_children();
        commands
            .entity(entity)
            .with_children(|panel| spawn_part_head(panel, &list));
        drawn.0 = Some(list.clone());
    }
    for (entity, mut drawn) in &mut q_table {
        if drawn.0.as_ref() == Some(&list) {
            continue;
        }
        commands.entity(entity).despawn_children();
        commands
            .entity(entity)
            .with_children(|panel| spawn_part_table(panel, &list, &icons));
        drawn.0 = Some(list.clone());
    }

    let detail = picked
        .and_then(|id| rows.into_iter().find(|row| row.id == id))
        .map(|row| {
            let against = site
                .resolve(StationServiceType::Refit)
                .and_then(|resolved| {
                    against_view(&resolved, &runtime, items, &sections, &row, &ships)
                });
            let build = recipes.as_deref().and_then(|recipes| {
                build_view(
                    recipes, &sections, &row.id, &site, &ships, &q_player, &stations,
                )
            });
            DetailView {
                row,
                against,
                build,
            }
        });
    for (entity, mut drawn) in &mut q_detail {
        if drawn.0 == detail {
            continue;
        }
        commands.entity(entity).despawn_children();
        if let Some(detail) = &detail {
            commands
                .entity(entity)
                .with_children(|panel| spawn_part_detail(panel, detail, &icons));
        }
        drawn.0.clone_from(&detail);
    }
}

/// The Craft block of the part `prototype`: its whole Recipe at the
/// player's craft site, and Craft's gate, Ready while the plan for its
/// short parts would queue. `None` with no craft site or while the Refit site does
/// not build `prototype`.
fn build_view(
    recipes: &GameRecipes,
    sections: &GameSections,
    prototype: &str,
    place: &StationSite,
    ships: &InventoryShips,
    q_player: &PlayerCraftQuery,
    stations: &CraftStations,
) -> Option<BuildView> {
    let items = ships.items();
    let site = player_site(ships, q_player, stations)?;
    let parts = section_parts_build(recipes, sections, prototype, ships, q_player, place, &site)?;
    let recipe = recipe_rows(
        recipes,
        items,
        &sections.get_section(prototype)?.base.build.parts,
        &site,
    );
    let pending_g = q_player
        .get(site.ship)
        .ok()
        .and_then(|(_, queue, _)| queue)
        .map_or(0, |queue| queue_pending_g(queue, recipes, items));
    let gate = if parts.plan(recipes, items, &site, pending_g).is_some() {
        VerbGate::Ready
    } else {
        VerbGate::Disabled
    };
    Some(BuildView { recipe, gate })
}

/// The selected section `row`'s part can replace, with Swap's gate, or
/// `None` when nothing is selected or the part is of another kind or
/// footprint.
fn against_view(
    resolved: &ResolvedSite<'_>,
    runtime: &HullRuntime,
    items: &GameItems,
    sections: &GameSections,
    row: &PartRow,
    ships: &InventoryShips,
) -> Option<AgainstView> {
    let offered = sections.get_section(&row.id)?;
    let section = resolved.selected_section(runtime.selected)?;
    section_swap_family(&section.config, offered).ok()?;
    let code = design_section_code(resolved.design, &section.id)?;
    let (_, own, _, own_cr) = ships.ship(resolved.player);
    let partner = resolved.site_stock(|site| {
        let (_, stock, _, credits) = ships.ship(site);
        Some((stock, credits))
    });
    let gate = match resolved.plan_swap(items, section, offered, own, own_cr, partner) {
        Ok(_) => VerbGate::Ready,
        Err(refusal) => swap_refusal_gate(&refusal),
    };
    Some(AgainstView {
        section: section.id.clone(),
        code,
        mass: section_mass(&section.config),
        armor: section.config.base.health,
        gate,
    })
}

/// Spawn the list panel's head from `list`: the view switch, the Parts
/// title and the type filter.
fn spawn_part_head(panel: &mut ChildSpawnerCommands, list: &ListView) {
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            flex_wrap: FlexWrap::Wrap,
            align_items: AlignItems::Center,
            column_gap: Val::Px(metrics::GAP),
            row_gap: Val::Px(metrics::GAP_S),
            min_height: Val::Px(metrics::ROW_H),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|head| {
            spawn_hull_view_switch(head, HullViewType::Catalogue);
            head.spawn(Node {
                width: Val::Px(metrics::GAP),
                ..default()
            });
            head.spawn((
                text("Parts", TextRole::Heading),
                TextLayout::new(Justify::Left, LineBreak::NoWrap),
            ));
            head.spawn(Node {
                flex_grow: 1.0,
                justify_content: JustifyContent::FlexEnd,
                ..default()
            })
            .with_children(|slot| spawn_part_filter(slot, list.filter));
        });
}

/// Spawn the parts table from `list`.
fn spawn_part_table(panel: &mut ChildSpawnerCommands, list: &ListView, icons: &InterfaceIcons) {
    let cols = PART_COLUMNS;
    panel
        .spawn(data_table(cols, list.sort))
        .observe(
            |changed: On<TableSortChanged>, mut runtime: ResMut<HullRuntime>| {
                runtime.catalogue.sort = Some(changed.sort);
            },
        )
        .with_children(|table| {
            for row in &list.rows {
                spawn_part_row(table, row, list.picked.as_deref() == Some(&row.id), icons);
            }
        });
}

/// The type filter: one option per [`GalleryCategory::ROW`] entry, `filter`
/// selected.
fn spawn_part_filter(slot: &mut ChildSpawnerCommands, filter: GalleryCategory) {
    slot.spawn(segmented_container()).with_children(|seg| {
        for category in GalleryCategory::ROW {
            let mut option = seg.spawn((
                Name::new(format!("{HULL_PART_FILTER_PREFIX}{}", category.label())),
                segmented_option_fit(category.label()),
                ButtonCueType::Owned,
            ));
            if category == filter {
                option.insert(Selected);
            }
            option.observe(
                move |_activate: On<Activate>,
                      mut runtime: ResMut<HullRuntime>,
                      bank: Option<Res<SoundBank<UiSfx>>>,
                      mut commands: Commands| {
                    runtime.catalogue.filter = category;
                    play_menu_select(&mut commands, bank.as_deref());
                },
            );
        }
    });
}

/// One parts table row; a click picks the part.
fn spawn_part_row(
    table: &mut ChildSpawnerCommands,
    row: &PartRow,
    picked: bool,
    icons: &InterfaceIcons,
) {
    let cols = PART_COLUMNS;
    let mut line = table.spawn((
        Name::new(format!("{HULL_PART_PREFIX}{}", row.id)),
        table_row(),
        ButtonCueType::Owned,
    ));
    line.insert(TableRow {
        muted: row.source == PartSourceType::OutOfStock,
    });
    if picked {
        line.insert(Selected);
    }
    let id = row.id.clone();
    line.observe(
        move |_activate: On<Activate>,
              mut runtime: ResMut<HullRuntime>,
              bank: Option<Res<SoundBank<UiSfx>>>,
              mut commands: Commands| {
            runtime.catalogue.picked = Some(id.clone());
            play_menu_select(&mut commands, bank.as_deref());
        },
    );
    line.with_children(|cells| {
        cells.spawn(table_cell(&cols[0])).with_children(|cell| {
            cell.spawn(cell_icon(icons.section(row.family), row.family.color()));
            cell.spawn(cell_text(row.name.clone(), CellInkType::Body));
        });
        cells
            .spawn(table_cell(&cols[1]))
            .with_child(cell_text(row.category.label(), CellInkType::Body));
        cells
            .spawn(table_cell(&cols[2]))
            .with_child(cell_text(row.size.clone(), CellInkType::Body));
        cells.spawn(table_cell(&cols[3])).with_child((
            value_unit_toned(mass_text(row.mass), MASS_UNIT, UiColorType::TextBody),
            CellInkType::Body,
        ));
        cells
            .spawn(table_cell(&cols[4]))
            .with_child(cell_text(format!("{:.0}", row.armor), CellInkType::Body));
        cells
            .spawn(table_cell(&cols[5]))
            .with_children(|cell| match row.price_cr {
                // A short price takes the danger ink, so it carries no cell
                // ink of its own: the table paints a cell ink over a tone.
                Some(price) if row.short => {
                    cell.spawn(value_unit_toned(
                        cr_digits(u64::from(price)),
                        "cr",
                        UiColorType::Danger,
                    ));
                }
                Some(price) => {
                    cell.spawn((
                        value_unit_toned(cr_digits(u64::from(price)), "cr", UiColorType::TextBody),
                        CellInkType::Body,
                    ));
                }
                None => {
                    cell.spawn(cell_text("-", CellInkType::Dim));
                }
            });
        cells.spawn(table_cell(&cols[6])).with_children(|cell| {
            let (word, state) = row.source.chip();
            cell.spawn(state_chip(word, state));
        });
    });
}

/// What the Recipe head's hover says: the counts are whole batches with
/// nothing held, not what is missing.
const RECIPE_TOOLTIP: &str = "Everything the recipe takes, in whole batches, as if nothing \
     were held. A step can make more than the recipe uses. Requirements, not missing items.";

/// Spawn the Recipe of the part `name` under its card: a head whose hover
/// explains the counts, then its step chain and Raw table, or Unavailable
/// with the planner's refusal on hover and no counts.
fn spawn_recipe(
    block: &mut ChildSpawnerCommands,
    name: &str,
    recipe: &Result<(Vec<ChainStepView>, RawView), CraftRefusalType>,
    icons: &InterfaceIcons,
) {
    let hover = |tooltip: String| {
        (
            Tooltip(tooltip),
            Pickable {
                should_block_lower: false,
                is_hoverable: true,
            },
        )
    };
    match recipe {
        Ok((chain, raw)) => {
            block
                .spawn(block_header("Recipe", ""))
                .insert(hover(RECIPE_TOOLTIP.to_string()));
            spawn_steps_and_raw(block, chain, Some(raw), icons);
        }
        Err(refusal) => {
            // Lint and Load refuse a section recipe past the batch limit at
            // every authored station tier; a station that researched part of
            // a tier can still reach one, and no counts are shown for it.
            error!("spawn_recipe: the planner refuses the recipe of '{name}': {refusal:?}");
            spawn_block_header(block, "Recipe", "", |head| {
                head.spawn(state_chip("Unavailable", StateChipType::Fault))
                    .insert(hover(refusal_reason(refusal)));
            });
        }
    }
}

/// The reason a refused Recipe gives on hover.
fn refusal_reason(refusal: &CraftRefusalType) -> String {
    match refusal {
        CraftRefusalType::BadBatches => {
            format!("A step takes more than {CRAFT_BATCHES_MAX} batches")
        }
        other => format!("The planner refuses it: {other:?}"),
    }
}

/// Spawn the detail panel from `detail`: the head, the preview, the facts,
/// the Craft block with Craft on top, the Against table and the foot verbs,
/// Swap and Place.
fn spawn_part_detail(
    panel: &mut ChildSpawnerCommands,
    detail: &DetailView,
    icons: &InterfaceIcons,
) {
    let row = &detail.row;
    panel
        .spawn(detail_head(&row.name, ""))
        .with_children(|head| {
            head.spawn(tag(row.category.label(), UiColorType::TextSecondary));
        });
    panel.spawn((
        HullPartPreviewImage,
        Name::new("HullPartPreview"),
        Node {
            width: Val::Percent(100.0),
            height: Val::Px(PART_PREVIEW_H),
            border: UiRect::all(Val::Px(BORDER_W)),
            flex_shrink: 0.0,
            ..default()
        },
        BorderColor::all(Color::NONE),
        ThemedRoleBorder(UiPaintType::BlockRule),
        ImageNode::default(),
        // A right press over it starts the drag that turns the part.
        Hovered::default(),
    ));
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|facts| {
            spawn_kv(facts, "Size", text(row.size.clone(), TextRole::Value));
            spawn_kv(facts, "Mass", value_unit(mass_text(row.mass), MASS_UNIT));
            spawn_kv(
                facts,
                "Armor",
                text(format!("{:.0}", row.armor), TextRole::Value),
            );
            spawn_kv(
                facts,
                "Sockets",
                text(row.sockets.to_string(), TextRole::Value),
            );
        });
    spawn_block(panel, "Craft", Name::new(HULL_BUILD_CARD)).with_children(|block| {
        // Craft heads its block, as the Craft view's amount row heads its
        // panel, so the button stays put over a chain of any length.
        if let Some(build) = &detail.build {
            let prototype = row.id.clone();
            block.spawn(verb_row(RowAlign::End)).with_children(|verbs| {
                // The craft start plays the outcome cue; a press on a gate
                // that is not ready buzzes here.
                gated_verb(
                    verbs,
                    HULL_BUILD.to_string(),
                    ButtonSpec::control("Craft"),
                    build.gate.clone(),
                )
                .observe(
                    move |activate: On<Activate>,
                          q_gate: Query<&VerbGate>,
                          mut starts: MessageWriter<CraftStartCommand>,
                          bank: Option<Res<SoundBank<UiSfx>>>,
                          mut commands: Commands| {
                        if q_gate
                            .get(activate.entity)
                            .is_ok_and(|gate| *gate != VerbGate::Ready)
                        {
                            play_menu_deny(&mut commands, bank.as_deref());
                            return;
                        }
                        starts.write(CraftStartCommand {
                            ask: CraftAskType::SectionParts {
                                prototype: prototype.clone(),
                            },
                        });
                    },
                );
            });
        }
        block.spawn(recipe_card(RecipeSpec {
            needs: row
                .needs
                .iter()
                .map(|(name, category, need, short)| RecipeNeed {
                    name: name.clone(),
                    icon: icons.category(*category),
                    tone: category_color(*category),
                    need: *need,
                    tally: if *short {
                        RecipeTallyType::CountShort
                    } else {
                        RecipeTallyType::Count
                    },
                })
                .collect(),
            over: row.price_cr.map_or_else(|| "-".to_string(), cr_text),
            under: String::new(),
            progress: None,
            out_label: "Makes",
            outs: vec![RecipeOut::count(
                &row.name,
                icons.section(row.family),
                row.family.color(),
                1,
            )],
        }));
        if let Some(build) = &detail.build {
            spawn_recipe(block, &row.name, &build.recipe, icons);
        }
    });
    if let Some(against) = &detail.against {
        spawn_against(panel, against, row);
    }
    let place = if row.ready() {
        VerbGate::Ready
    } else {
        VerbGate::Disabled
    };
    panel.spawn(detail_verbs()).with_children(|verbs| {
        if let Some(against) = &detail.against {
            let (section, prototype) = (against.section.clone(), row.id.clone());
            // The swap's apply plays the cue.
            gated_verb(
                verbs,
                "HullSwap".to_string(),
                ButtonSpec::control(format!("Swap {}", against.code)),
                against.gate.clone(),
            )
            .observe(
                move |_activate: On<Activate>, mut swaps: MessageWriter<SectionSwapCommand>| {
                    swaps.write(SectionSwapCommand {
                        section: section.clone(),
                        prototype: prototype.clone(),
                    });
                },
            );
        }
        let id = row.id.clone();
        gated_verb(
            verbs,
            "HullPlace".to_string(),
            ButtonSpec::control("Place").primary(),
            place,
        )
        .observe(
            move |activate: On<Activate>,
                  q_gate: Query<&VerbGate>,
                  mut held: ResMut<HeldPart>,
                  mut runtime: ResMut<HullRuntime>,
                  bank: Option<Res<SoundBank<UiSfx>>>,
                  mut commands: Commands| {
                if q_gate
                    .get(activate.entity)
                    .is_ok_and(|gate| *gate != VerbGate::Ready)
                {
                    play_menu_deny(&mut commands, bank.as_deref());
                    return;
                }
                held.0 = Some(id.clone());
                runtime.view = HullViewType::Sections;
                play_menu_select(&mut commands, bank.as_deref());
            },
        );
    });
}

/// The Against block: the selected section's Mass and Armor beside the
/// part's.
fn spawn_against(panel: &mut ChildSpawnerCommands, against: &AgainstView, row: &PartRow) {
    let cols = &AGAINST_COLUMNS;
    spawn_block(panel, &format!("Against {}", against.code), ()).with_children(|block| {
        block.spawn(data_table(cols, None)).with_children(|table| {
            for (label, this, that) in [
                (
                    "Mass",
                    (mass_text(against.mass), MASS_UNIT),
                    (mass_text(row.mass), MASS_UNIT),
                ),
                (
                    "Armor",
                    (format!("{:.0}", against.armor), ""),
                    (format!("{:.0}", row.armor), ""),
                ),
            ] {
                table.spawn(table_row()).with_children(|cells| {
                    cells
                        .spawn(table_cell(&cols[0]))
                        .with_child(cell_text(label, CellInkType::Body));
                    for (index, (value, unit)) in [(1, this), (2, that)] {
                        cells.spawn(table_cell(&cols[index])).with_child((
                            value_unit_toned(value, unit, UiColorType::TextBody),
                            CellInkType::Body,
                        ));
                    }
                });
            }
        });
    });
}

/// Keep the picked part's 3D preview while the Catalogue view shows: a
/// scene of the part alone on [`PART_PREVIEW_LAYER`], made when the pick
/// changes and taken away when the view or the pane goes; its image fills
/// the detail panel's preview at the node's size.
#[expect(
    clippy::too_many_arguments,
    reason = "the scene, its lights, its image and the preview node"
)]
pub(crate) fn manage_hull_part_preview(
    mut commands: Commands,
    runtime: Res<HullRuntime>,
    sections: Option<Res<GameSections>>,
    theme: Res<ActiveUiTheme>,
    images: Option<ResMut<Assets<Image>>>,
    mut preview: ResMut<HullPartPreview>,
    mut q_lights: Query<(Entity, &HullPreviewLight, &mut RenderLayers)>,
    mut q_node: Query<(&ComputedNode, &mut ImageNode), With<HullPartPreviewImage>>,
    mut q_projection: Query<&mut Projection, With<HullPreviewCamera>>,
) {
    let want = runtime
        .catalogue
        .picked
        .clone()
        .filter(|_| runtime.active && runtime.view == HullViewType::Catalogue);
    // A host with no render assets builds no scene and draws nothing.
    let Some(mut images) = images else {
        return;
    };
    if preview.part != want {
        if let Some(scene) = preview.scene.take() {
            commands.entity(scene.root).despawn();
        }
        preview.shown = None;
        if preview.drag == PartDragType::Turning {
            preview.drag = PartDragType::Spent;
        }
        let offered = want
            .as_ref()
            .zip(sections.as_deref())
            .and_then(|(id, sections)| sections.get_section(id));
        if let Some(offered) = offered {
            let layer = RenderLayers::layer(PART_PREVIEW_LAYER);
            let part = [DesignSection {
                id: offered.base.id.clone(),
                position: Vec3::ZERO,
                rotation: Quat::IDENTITY,
                config: offered.clone(),
            }];
            let scene = spawn_hull_preview_scene(
                &mut commands,
                &mut images,
                &theme,
                &part,
                layer.clone(),
                PART_PREVIEW_ORDER,
                true,
            );
            commands
                .entity(scene.root)
                .insert(Name::new(HULL_PART_PREVIEW_SCENE));
            // The part's meshes arrive as children over the next frames;
            // the propagated layer reaches them when they do.
            commands.entity(scene.model).insert(Propagate(layer));
            let mut entity = commands.spawn((
                Name::new(format!("Hull Part Preview {}", offered.base.id)),
                Transform::default(),
                Visibility::Inherited,
                ChildOf(scene.model),
            ));
            insert_preview_section(&mut entity, offered, PreviewRole::Display);
            preview.shown = Some(entity.id());
            preview.scene = Some(scene);
        }
        preview.part = want;
    }
    let layers = if preview.scene.is_some() {
        RenderLayers::layer(PART_PREVIEW_LAYER)
    } else {
        RenderLayers::none()
    };
    sync_hull_preview_lights(
        &mut commands,
        HullPreviewOwnerType::ShipCatalogue,
        &layers,
        &mut q_lights,
    );
    let Some(scene) = &preview.scene else {
        return;
    };
    for (computed, mut node) in &mut q_node {
        if node.image != scene.image {
            node.image = scene.image.clone();
        }
        // A node not laid out yet measures zero; the image keeps its size.
        let desired = computed.size().round().as_uvec2();
        if desired.cmpeq(UVec2::ZERO).any() {
            continue;
        }
        resize_render_target(
            &mut images,
            &scene.image,
            desired,
            q_projection.get_mut(scene.camera).ok(),
        );
    }
}

/// Turn the part preview while a right drag that began over it holds: the
/// preview camera orbits the part as the Sections view's camera orbits the
/// ship, at its rates and limits. The first drag stops the turntable, and
/// the part keeps the player's angle until the pick changes. The wheel
/// stays the detail panel's scroll.
///
/// The drag owns the right button ([`HullPartPreview::owns_pointer`]) from
/// the press to the release. A view change, a pane close or a new pick
/// cancels it; the button stays the preview's until release. Window focus
/// loss ends it at once: Bevy releases no mouse button on focus loss, so a
/// release outside the window may never arrive. Flight and weapons read no
/// input under the interface. No cursor grab.
pub(crate) fn drag_hull_part_preview(
    mut input: NovaOsAppInput,
    runtime: Res<HullRuntime>,
    mode: Option<Res<InputMode>>,
    mut focus: MessageReader<WindowFocused>,
    mut preview: ResMut<HullPartPreview>,
    q_image: Query<&Hovered, With<HullPartPreviewImage>>,
    mut q_camera: Query<&mut Transform, With<HullPreviewCamera>>,
    mut commands: Commands,
) {
    // Read every frame, so travel made before a press never turns the part.
    let pointer = input.active_pointer(InterfacePaneType::Hull);
    let focus_lost = focus.read().any(|event| !event.focused);
    let held = input.mouse_pressed(MouseButton::Right);
    let showing = pointer.is_some()
        && runtime.active
        && runtime.view == HullViewType::Catalogue
        && mode.is_none_or(|mode| *mode == InputMode::Normal)
        && preview.scene.is_some();
    let next = match preview.drag {
        _ if focus_lost || !held => PartDragType::Idle,
        PartDragType::Idle
            if showing
                && input.mouse_just_pressed(MouseButton::Right)
                && q_image.iter().any(Hovered::get) =>
        {
            if let Some(scene) = &preview.scene {
                commands
                    .entity(scene.turntable)
                    .remove::<HullPreviewTurntable>();
            }
            PartDragType::Turning
        }
        PartDragType::Turning if !showing => PartDragType::Spent,
        drag => drag,
    };
    if preview.drag != next {
        preview.drag = next;
    }
    let (Some((motion, _)), PartDragType::Turning, Some(scene)) =
        (pointer, preview.drag, &preview.scene)
    else {
        return;
    };
    if motion == Vec2::ZERO {
        return;
    }
    let Ok(mut camera) = q_camera.get_mut(scene.camera) else {
        return;
    };
    // The camera looks at the root's origin from its framing radius.
    let radius = camera.translation.length();
    if radius <= 0.0 {
        return;
    }
    let eye = camera.translation / radius;
    let gesture = OrbitGesture {
        turn_left: false,
        turn_right: false,
        tilt_up: false,
        tilt_down: false,
        drag: Some(motion),
    };
    let (theta, phi) = gesture.apply_ship(input.dt(), eye.x.atan2(eye.z), eye.y.asin());
    *camera =
        Transform::from_translation(orbit_eye(radius, theta, phi)).looking_at(Vec3::ZERO, Vec3::Y);
}

/// Draw the previewed part's sockets: one mark per authored link point,
/// where it sits and the way it faces, as the editor and the Parts gallery
/// draw them ([`draw_socket`]).
pub(crate) fn draw_hull_part_sockets(
    preview: Res<HullPartPreview>,
    sections: Option<Res<GameSections>>,
    theme: Res<ActiveUiTheme>,
    q_pose: Query<&GlobalTransform>,
    mut gizmos: Gizmos<HullPartGizmos>,
) {
    let (Some(scene), Some(shown), Some(part)) =
        (&preview.scene, preview.shown, preview.part.as_ref())
    else {
        return;
    };
    let Some(part) = sections
        .as_deref()
        .and_then(|sections| sections.get_section(part))
    else {
        return;
    };
    let (Ok(eye), Ok(pose)) = (q_pose.get(scene.camera), q_pose.get(shown)) else {
        return;
    };
    let colour = theme.color(UiColorType::Nominal);
    for point in &part.base.link_points {
        draw_socket(
            &mut gizmos,
            eye.translation(),
            pose.transform_point(point.position),
            (pose.rotation() * point.normal).normalize_or(Vec3::Z),
            colour,
            false,
        );
    }
}

/// Repaint the ship camera's and the part preview's ground when the theme
/// changes. Both read the theme only when they spawn, so a switch with the
/// Hull pane open kept the old theme's ground behind the blocks.
pub(crate) fn restyle_hull_cameras(
    theme: Res<ActiveUiTheme>,
    preview: Res<HullPartPreview>,
    mut q_camera: Query<(Entity, &mut Camera, Has<HullCameraMarker>)>,
) {
    if !theme.is_changed() {
        return;
    }
    let ground = ClearColorConfig::Custom(theme.color(UiColorType::Surface));
    let part = preview.scene.as_ref().map(|scene| scene.camera);
    for (entity, mut camera, ship) in &mut q_camera {
        if ship || part == Some(entity) {
            camera.clear_color = ground;
        }
    }
}

#[cfg(test)]
mod tests {
    use nova_gameplay::test_support::test_items;

    use super::*;

    /// A PDC whose recipe is a turret body, a barrel and two section panels,
    /// plus 100 cr of work.
    fn pdc() -> SectionConfig {
        SectionConfig {
            base: BaseSectionConfig {
                id: "pdc".to_string(),
                name: "PDC".to_string(),
                health: 110.0,
                build: BuildRecipe {
                    credits: 100,
                    parts: [
                        ("Composite".into(), 1),
                        ("Capacitor".into(), 1),
                        ("Panel".into(), 2),
                    ]
                    .into(),
                    strip_yield: 0.5,
                },
                ..default()
            },
            kind: SectionKind::Turret(TurretSectionConfig::default()),
        }
    }

    fn hold(items: &GameItems, stacks: &[(&str, u32)]) -> ShipInventory {
        ShipInventory::new(
            items,
            10_000_000,
            stacks
                .iter()
                .map(|(item, count)| (ItemDesignId::from(*item), *count)),
        )
    }

    /// A part whose every recipe item is in the ship's hold is In hold, and
    /// its price is the work alone.
    #[test]
    fn a_part_the_hold_covers_is_in_hold() {
        let items = test_items();
        let own = hold(&items, &[("Composite", 1), ("Capacitor", 1), ("Panel", 2)]);
        let stock = hold(&items, &[]);
        let row = part_row(&items, (&pdc(), 0), &stock, 0, &own, 10_000);

        assert_eq!(row.source, PartSourceType::InHold);
        assert_eq!(row.price_cr, Some(100));
        assert!(row.ready());
    }

    /// A part the station's stock completes is Buy, and its price adds the
    /// bought items at the station's ask.
    #[test]
    fn a_part_the_station_completes_is_bought() {
        let items = test_items();
        let own = hold(&items, &[("Panel", 2), ("Capacitor", 1)]);
        let stock = hold(&items, &[("Composite", 3)]);
        let row = part_row(&items, (&pdc(), 0), &stock, 0, &own, 10_000);

        assert_eq!(row.source, PartSourceType::Buy);
        assert_eq!(row.price_cr, Some(100 + 342));
        assert!(row.ready());
        assert_eq!(
            row.needs,
            [
                (
                    "Capacitor".to_string(),
                    items.design(&"Capacitor".into()).category,
                    1,
                    false
                ),
                (
                    "Composite".to_string(),
                    items.design(&"Composite".into()).category,
                    1,
                    false
                ),
                (
                    "Panel".to_string(),
                    items.design(&"Panel".into()).category,
                    2,
                    false
                ),
            ]
        );
    }

    /// A part neither hold covers is Out of stock: no price, Place refused.
    #[test]
    fn a_part_neither_hold_covers_is_out_of_stock() {
        let items = test_items();
        let own = hold(&items, &[("Panel", 1)]);
        let stock = hold(&items, &[("Composite", 1), ("Capacitor", 1)]);
        let row = part_row(&items, (&pdc(), 0), &stock, 0, &own, 10_000);

        assert_eq!(row.source, PartSourceType::OutOfStock);
        assert_eq!(row.price_cr, None);
        assert!(!row.ready());
    }

    /// A part past the balance keeps its price and source, marked short so
    /// it paints Danger and Place is refused.
    #[test]
    fn a_part_past_the_balance_shows_its_price_and_is_not_ready() {
        let items = test_items();
        let own = hold(&items, &[("Panel", 2), ("Capacitor", 1)]);
        let stock = hold(&items, &[("Composite", 1)]);
        let row = part_row(&items, (&pdc(), 0), &stock, 0, &own, 50);

        assert_eq!(row.source, PartSourceType::Buy);
        assert_eq!(row.price_cr, Some(100 + 342));
        assert!(row.short);
        assert!(!row.ready());
    }

    /// The filter keeps one type's rows; the Price sort puts an out of stock
    /// part, which has no price, last.
    #[test]
    fn the_filter_only_filters_and_price_sorts_out_of_stock_last() {
        let items = test_items();
        let stock = hold(&items, &[]);
        let full = hold(&items, &[("Composite", 1), ("Capacitor", 1), ("Panel", 2)]);
        let mut hull = pdc();
        hull.base.id = "hull".to_string();
        hull.kind = SectionKind::Hull(default());
        let rows = [
            part_row(&items, (&pdc(), 0), &stock, 0, &hold(&items, &[]), 10_000),
            part_row(&items, (&hull, 0), &stock, 0, &full, 10_000),
        ];

        let sorted = shown_rows(
            &rows,
            GalleryCategory::All,
            Some(TableSort::ascending(PRICE_COLUMN)),
        );
        assert_eq!(
            sorted.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            ["hull", "pdc"]
        );
        let weapons = shown_rows(&rows, GalleryCategory::Weapons, None);
        assert_eq!(
            weapons
                .iter()
                .map(|row| row.id.as_str())
                .collect::<Vec<_>>(),
            ["pdc"]
        );
    }
}
