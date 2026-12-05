//! The Hull page's Catalogue view: the parts the docked station builds, as
//! a kit table beside the part detail. A view of the page, not an overlay;
//! it opens only while the ship is docked at a living station that refits.
//!
//! The list panel's head holds the view switch, the Parts title and the type
//! filter. Each row is one part the station builds: its family icon and
//! name, its type, size, mass, armor, price and Preparation. Preparation
//! says what stands between the player and Place ([`PartPreparationType`]):
//! Ready (every recipe part is in the ship's hold), Buy (Place buys the rest
//! from the station's stock), Queued (the craft queue already makes every
//! part the hold and the station lack), Craft (Craft can make them now) and
//! Unavailable (no valid plan makes them now, or Place can never pay for the
//! parts the holds cover; the row is muted). A hover on a chip says in a few
//! words what it means for the part: the parts Buy buys with the price, or
//! why a part is Unavailable, such as `Iron ore: need 12, have 4`. A price
//! the ship cannot pay paints Danger. The table sorts by a head press; the
//! filter only filters rows. A legend at the panel's foot shows the five
//! chips; a hover on one says what it means.
//!
//! The side column holds the detail panel over the In progress panel. The
//! detail panel shows the picked part: its name and type, its turning 3D
//! preview, its Size, Mass, Armor and Sockets, when the part can replace the
//! selected section a table of the two against each other, Swap and Place,
//! then the Craft block. The preview turns on its own until the player drags
//! it with the right button over it; the part's sockets draw on it.
//!
//! The Craft block's head carries the part's Preparation chip. Under it is
//! the recipe card (each recipe part as `xN`, in the danger tone while the
//! hold and the station's stock together fall short, and Place's price),
//! then while Place buys parts, Buys: each part it buys and its count. While
//! a part is missing that the queue does not already make, the Total time
//! and Cost (fees and purchases, red past the balance) of what Craft queues
//! sit beside Craft, then Materials needed: the step chain and the Raw table
//! of that plan alone ([`PartsBuild::rows`]). Nothing the hold has, Place
//! buys or the queue owes is in them. While no valid plan exists, the chain
//! and the Raw table show what the planner would take, with the units
//! nothing covers as Missing, and Craft is disabled; the Preparation chip's
//! hover gives the reason.
//!
//! The In progress panel is the Craft view's ([`spawn_job_panel`]): the
//! player ship's whole craft queue with its bar, Done in and Cancel, at most
//! half the column, its rows scrolling, shown only while the queue holds a
//! step. Craft queues the section's parts as items; the section itself is
//! never queued, only Place makes it.
//!
//! What counts and what pays, unchanged by this view: Place pays from the
//! controlled hull's hold, then buys the rest from the station's stock at
//! its ask ([`plan_recipe_payment`]), and checks its price against the
//! balance. A part in the station's Storage or an own docked ship does not
//! count for Place. Craft takes inputs from the hold less what repairs hold
//! back, Storage, an owned station's hold and own docked ships, then the
//! market, and checks the balance against its own fees and buys only;
//! nothing checks Craft and Place together. Queued output is the queue's
//! estimate and only keeps a part from being queued twice.
//!
//! Craft writes a [`CraftStartCommand`] for the missing parts
//! ([`section_parts_build`]); it never builds the section. Place puts the
//! part in hand ([`HeldPart`]) and returns to the Sections view, where the
//! placement ghost (`super::ghost`) shows where a click adds it. Swap raises
//! a [`SectionSwapCommand`] for the selected section. Place is disabled
//! unless the parts are ready or bought and the balance covers the price.
//!
//! The rows' Preparation is planned again only when a planning input
//! changes ([`CatalogueRowsKey`]); the picked part's detail plans every
//! frame.
//!
//! Touch this module when changing what the catalogue lists or shows.
//!
//! [`PartsBuild::rows`]: crate::craft::PartsBuild::rows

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
        cost_unit, over_job_panel, parts_build, player_site, queue_pending_g, queue_view,
        section_parts_build, side_column, side_panel, spawn_job_head, spawn_job_panel, spawn_steps,
        spawn_steps_and_raw, CraftAskType, CraftSite, CraftStartCommand, PartsPlanKey,
        PartsRefusalType, PartsRowsView, PlayerCraftQuery, QueueView,
    },
    icons::{InterfaceIcons, SectionIconType},
    inventory::{category_color, duration_text, InventoryShips},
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
/// The name of the detail panel's Craft block, for driven runs.
pub const HULL_CRAFT_CARD: &str = "HullCraftCard";
/// The name of the detail panel's Craft, for driven runs.
pub const HULL_CRAFT: &str = "HullCraft";
/// The name of the side column's In progress panel, for driven runs.
pub const HULL_PROGRESS_PANEL: &str = "HullProgressPanel";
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
    TableColumn::new("Preparation", ColumnWidthType::Px(140.0)).sortable(),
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

/// The Unavailable chip's word and state, which the legend shows with no
/// reason.
const UNAVAILABLE_CHIP: (&str, StateChipType) = ("Unavailable", StateChipType::Fault);
/// What the legend's hover says Unavailable means.
const UNAVAILABLE_MEANING: &str = "Parts cannot be made or paid now";

/// What stands between the player and Place for a part, by
/// [`plan_recipe_payment`] over the hold and the station's stock, then for a
/// missing part by the craft queue and [`PartsBuild::plan`].
///
/// [`PartsBuild::plan`]: crate::craft::PartsBuild::plan
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PartPreparationType {
    /// Every recipe part is in the ship's hold.
    Ready,
    /// Place buys the parts the hold lacks from the station's stock.
    Buy,
    /// The craft queue already makes every part the hold and the station's
    /// stock lack.
    Queued,
    /// Craft can make the parts the hold, the station's stock and the queue
    /// lack.
    Craft,
    /// No valid plan makes the parts ready now, or Place can never pay for
    /// the parts the holds cover, for this reason.
    Unavailable(PartsRefusalType),
}

impl PartPreparationType {
    /// The chip word and state.
    fn chip(&self) -> (&'static str, StateChipType) {
        match self {
            Self::Ready => ("Ready", StateChipType::Working),
            Self::Buy => ("Buy", StateChipType::Waiting),
            Self::Queued => ("Queued", StateChipType::Waiting),
            Self::Craft => ("Craft", StateChipType::Waiting),
            Self::Unavailable(_) => UNAVAILABLE_CHIP,
        }
    }

    /// What the legend's hover says the chip means.
    fn meaning(&self) -> &'static str {
        match self {
            Self::Ready => "All parts in hold",
            Self::Buy => "Place buys missing parts",
            Self::Queued => "Missing parts queued",
            Self::Craft => "Missing parts craftable",
            Self::Unavailable(_) => UNAVAILABLE_MEANING,
        }
    }

    /// The order the Preparation column sorts by, readiest first.
    fn rank(&self) -> u64 {
        match self {
            Self::Ready => 0,
            Self::Buy => 1,
            Self::Queued => 2,
            Self::Craft => 3,
            Self::Unavailable(_) => 4,
        }
    }

    /// Place can pay the parts, balance aside.
    fn placeable(&self) -> bool {
        matches!(self, Self::Ready | Self::Buy)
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
    /// The price with every bought item at the station's ask, past any ship
    /// balance too; `None` while the hold and the station's stock miss a
    /// part, or while the station's balance cannot take the payment, as
    /// that refusal carries no price.
    pub(crate) price_cr: Option<u64>,
    /// The ship's balance does not cover the price.
    pub(crate) short: bool,
    pub(crate) preparation: PartPreparationType,
    /// Each recipe item: its name, category, count, and whether the hold
    /// and the station's stock together have fewer.
    pub(crate) needs: Vec<(String, ItemCategoryType, u32, bool)>,
    /// Each part Place buys from the station's stock, by name, and its
    /// count: [`RecipePayment::bought`]; empty unless the Preparation is
    /// Buy.
    pub(crate) bought: Vec<(String, u32)>,
}

impl PartRow {
    /// Place works: the parts are there and the balance covers the price.
    pub(crate) fn ready(&self) -> bool {
        self.preparation.placeable() && !self.short
    }
}

/// The row for `offered` against the station's `stock`/`stock_cr` and the
/// ship's `own`/`own_cr`, by [`plan_recipe_payment`]'s split, the ship's
/// hold first, with the station's `refit_percent` research bonus. The split
/// is planned against an unbounded balance, so a part the ship cannot pay
/// for still shows its price and its Preparation. While the holds miss a
/// part, `missing` gives the Preparation: queued, craftable or unavailable.
pub(crate) fn part_row(
    items: &GameItems,
    (offered, refit_percent): (&SectionConfig, i32),
    (stock, stock_cr): (&ShipInventory, u32),
    (own, own_cr): (&ShipInventory, u32),
    missing: impl FnOnce() -> PartPreparationType,
) -> PartRow {
    let recipe = &offered.base.build;
    let mut bought = Vec::new();
    let (price_cr, preparation) = match plan_recipe_payment(
        items,
        (recipe, refit_percent),
        stock,
        stock_cr,
        own,
        u32::MAX,
    ) {
        Ok(payment) if payment.bought.is_empty() => (
            Some(u64::from(payment.price_cr)),
            PartPreparationType::Ready,
        ),
        Ok(payment) => {
            bought = payment
                .bought
                .iter()
                .map(|(item, &count)| (items.design(item).name.clone(), count))
                .collect();
            (Some(u64::from(payment.price_cr)), PartPreparationType::Buy)
        }
        Err(RecipePaymentRefusalType::MissingParts { .. }) => (None, missing()),
        // The price is past any balance: no buy can make Place pay it.
        Err(refusal @ RecipePaymentRefusalType::InsufficientCredits { need, .. }) => (
            Some(need),
            PartPreparationType::Unavailable(PartsRefusalType::Payment(refusal)),
        ),
        Err(refusal @ RecipePaymentRefusalType::CreditOverflow) => (
            None,
            PartPreparationType::Unavailable(PartsRefusalType::Payment(refusal)),
        ),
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
        short: price_cr.is_some_and(|price| price > u64::from(own_cr)),
        preparation,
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
        bought,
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
        // A part missing from the holds has no price: it sorts after every
        // priced part.
        5 => (row.price_cr.unwrap_or(u64::MAX), String::new()),
        _ => (row.preparation.rank(), String::new()),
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

/// Every value the parts table's rows read besides the item, section and
/// recipe catalogs: the player hull and the site it refits at, the site's
/// build list and research bonus, the hull's hold and balance and the
/// site's stock and balance as Place reads them, and the craft site and
/// queue as [`PartsPlanKey`] holds them. Two equal keys under unchanged
/// catalogs plan the same rows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CatalogueRowsKey {
    player: Entity,
    partner: Entity,
    builds: Vec<String>,
    refit_percent: i32,
    own: ShipInventory,
    own_cr: u32,
    stock: ShipInventory,
    stock_cr: u32,
    craft: PartsPlanKey,
}

/// The rows [`station_rows`] last planned and the key it planned them
/// under. [`update_hull_catalogue`] drops them when a catalog changes.
#[derive(Default)]
pub(crate) struct CatalogueRowsCache(Option<(CatalogueRowsKey, Vec<PartRow>)>);

/// The station's parts, one row each in its builds order, or `None` while
/// the ship is not docked at a living station that refits. A part the holds
/// miss is Queued while the queue makes every missing unit, else Craft or
/// Unavailable by [`PartsBuild::plan`] at the `craft`
/// site with its `queue`. The rows are planned again only when their
/// [`CatalogueRowsKey`] differs from the one `cache` holds.
///
/// [`PartsBuild::plan`]: crate::craft::PartsBuild::plan
fn station_rows(
    items: &GameItems,
    (sections, recipes): (&GameSections, &GameRecipes),
    site: &StationSite,
    ships: &InventoryShips,
    craft: &CraftSite,
    queue: Option<&ShipCraftQueue>,
    cache: &mut CatalogueRowsCache,
) -> Option<Vec<PartRow>> {
    if !site.gate(StationServiceType::Refit) {
        return None;
    }
    let resolved = site.resolve(StationServiceType::Refit)?;
    let (_, own, _, own_cr) = ships.ship(resolved.player);
    let (partner, _, builds) = resolved.partner?;
    let (stock, stock_cr) = resolved.site_stock(|site| {
        let (_, stock, _, credits) = ships.ship(site);
        Some((stock, credits))
    })?;
    let key = CatalogueRowsKey {
        player: resolved.player,
        partner,
        builds: builds.to_vec(),
        refit_percent: resolved.refit_percent,
        own: own.clone(),
        own_cr,
        stock: stock.clone(),
        stock_cr,
        craft: craft.parts_key(queue),
    };
    if let Some((cached, rows)) = &cache.0 {
        if *cached == key {
            return Some(rows.clone());
        }
    }
    let pending_g = queue.map_or(0, |queue| queue_pending_g(queue, recipes, items));
    let rows: Vec<PartRow> = builds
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
                (stock, stock_cr),
                (own, own_cr),
                || {
                    let build = parts_build(
                        recipes,
                        &offered.base.build.parts,
                        (own, stock),
                        queue,
                        craft,
                    );
                    if !build.wants() {
                        return PartPreparationType::Queued;
                    }
                    match build.plan(recipes, items, craft, pending_g) {
                        Ok(_) => PartPreparationType::Craft,
                        Err(refusal) => PartPreparationType::Unavailable(refusal),
                    }
                },
            )
        })
        .collect();
    cache.0 = Some((key, rows.clone()));
    Some(rows)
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

/// The In progress panel, shown only while the queue holds a step.
#[derive(Component)]
pub(crate) struct HullJobPanel;

/// The In progress panel's head.
#[derive(Component)]
pub(crate) struct HullJobHead;

/// The In progress panel's rows, with the queue they last drew.
#[derive(Component, Default)]
pub(crate) struct HullJobRows(Option<Option<QueueView>>);

/// What the detail panel shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DetailView {
    row: PartRow,
    against: Option<AgainstView>,
    /// `None` with no craft site or while the Refit site does not build the
    /// part.
    build: Option<BuildView>,
}

/// The Craft block's plan of the picked part's missing parts, why Craft is
/// refused, and its gate.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BuildView {
    /// The step chain, the Raw table and the totals of the parts the hold,
    /// the station's stock and the queue miss; `None` while none is missing.
    missing: Option<PartsRowsView>,
    /// Why Craft is refused; `None` while it is ready or nothing is
    /// missing.
    refusal: Option<PartsRefusalType>,
    gate: VerbGate,
    /// The ship's balance, which the Cost turns red past.
    own_cr: u32,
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
            spawn_preparation_legend(panel);
        });
        page.spawn(side_column()).with_children(|column| {
            column
                .spawn((
                    HullCatalogueDetail::default(),
                    HullScrollMarker,
                    Name::new("HullCatalogueDetail"),
                    side_panel(true),
                    ScrollPosition::default(),
                    Hovered::default(),
                ))
                .entry::<Node>()
                .and_modify(over_job_panel)
                .and_modify(|mut node| node.overflow = Overflow::scroll_y());
            spawn_job_panel(
                column,
                (HullJobPanel, Name::new(HULL_PROGRESS_PANEL)),
                HullJobHead,
                (HullJobRows::default(), HullScrollMarker),
            );
        });
    });
}

/// The list panel's foot: each Preparation chip, its meaning on hover.
fn spawn_preparation_legend(panel: &mut ChildSpawnerCommands) {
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
            let known = [
                PartPreparationType::Ready,
                PartPreparationType::Buy,
                PartPreparationType::Queued,
                PartPreparationType::Craft,
            ]
            .map(|preparation| (preparation.chip(), preparation.meaning()));
            for ((word, state), meaning) in known
                .into_iter()
                .chain([(UNAVAILABLE_CHIP, UNAVAILABLE_MEANING)])
            {
                legend
                    .spawn((
                        Node::default(),
                        Tooltip(meaning.to_string()),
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
/// row, the filter, the sort or the pick changes, the detail when the
/// picked part, its price or Preparation, its Craft block, or its swap
/// against the selected section changes, and the In progress rows when the
/// queue changes; the panel hides while the queue is empty. With no valid pick the first shown
/// row is picked. Runs only once the recipe catalog lands with the mod
/// merge, as the Craft view does: the item and section catalogs stand as
/// empty defaults from the ship plugin's build until the merge replaces
/// them, and the recipe catalog has no default. Each catalog is a plain
/// `Res`, so a run without one fails system parameter validation.
#[expect(
    clippy::too_many_arguments,
    reason = "the listing, the three panels, the craft plan, the swap plan and the row cache"
)]
pub(crate) fn update_hull_catalogue(
    mut commands: Commands,
    mut runtime: ResMut<HullRuntime>,
    (catalog, sections, recipes): (Res<GameItems>, Res<GameSections>, Res<GameRecipes>),
    icons: Res<InterfaceIcons>,
    site: StationSite,
    (ships, q_player, stations): (InventoryShips, PlayerCraftQuery, CraftStations),
    mut cache: Local<CatalogueRowsCache>,
    mut q_list: Query<(Entity, &mut HullCatalogueList)>,
    mut q_table: Query<(Entity, &mut HullCatalogueTable)>,
    mut q_detail: Query<(Entity, &mut HullCatalogueDetail)>,
    mut q_jobs: Query<(Entity, &mut HullJobRows)>,
    mut q_job_panel: Query<&mut Node, With<HullJobPanel>>,
    q_job_head: Query<Entity, With<HullJobHead>>,
) {
    // A catalog change drops the planned rows before any early return: a
    // change this system sees while the view is shut reads unchanged on the
    // next run.
    if catalog.is_changed() || sections.is_changed() || recipes.is_changed() {
        cache.0 = None;
    }
    if !runtime.active || runtime.view != HullViewType::Catalogue {
        return;
    }
    let items = ships.items();
    // The Refit site and the craft site resolve the same single player hull,
    // so a valid world has both or neither.
    let Some(craft) = player_site(&ships, &q_player, &stations) else {
        return;
    };
    let queue = q_player
        .get(craft.ship)
        .ok()
        .and_then(|(_, queue, _)| queue);
    let Some(rows) = station_rows(
        items,
        (&sections, &recipes),
        &site,
        &ships,
        &craft,
        queue,
        &mut cache,
    ) else {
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
            .with_children(|panel| spawn_part_table(panel, &list, &icons, items));
        drawn.0 = Some(list.clone());
    }

    // TODO: the picked part's detail replans every frame while the Catalogue
    // is open: its missing parts' plan, its queue view and the swap check,
    // though it redraws only on a changed view. No cost is measured. Key it
    // as the rows are ([`CatalogueRowsKey`], plus the selection and
    // placement the swap reads) only after a measurement shows a need.
    // Remove this TODO when that key lands or a measurement shows no need.
    let detail = picked
        .and_then(|id| rows.into_iter().find(|row| row.id == id))
        .map(|row| {
            let against = site
                .resolve(StationServiceType::Refit)
                .and_then(|resolved| {
                    against_view(&resolved, &runtime, items, &sections, &row, &ships)
                });
            let build = build_view(
                (&recipes, &sections),
                &row.id,
                &site,
                &ships,
                &q_player,
                (&craft, queue),
            );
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
                .with_children(|panel| spawn_part_detail(panel, detail, &icons, items));
        }
        drawn.0.clone_from(&detail);
    }

    // The Craft view's In progress, read the same way: the whole queue.
    let jobs = queue
        .map(|queue| queue_view(queue, &recipes, items, &craft))
        .filter(|jobs| !jobs.steps.is_empty());
    for (entity, mut drawn) in &mut q_jobs {
        if drawn.0.as_ref() == Some(&jobs) {
            continue;
        }
        commands.entity(entity).despawn_children();
        if let Some(jobs) = &jobs {
            commands
                .entity(entity)
                .with_children(|rows| spawn_steps(rows, jobs, &icons));
        }
        for head in &q_job_head {
            commands.entity(head).despawn_children();
            if jobs.is_some() {
                commands.entity(head).with_children(spawn_job_head);
            }
        }
        let display = if jobs.is_some() {
            Display::Flex
        } else {
            Display::None
        };
        for mut node in &mut q_job_panel {
            node.display = display;
        }
        drawn.0 = Some(jobs.clone());
    }
}

/// The Craft block of the part `prototype` at the player's craft site: the
/// plan of its missing parts alone ([`PartsBuild::rows`]), Craft's refusal
/// and gate, Ready while [`PartsBuild::plan`] would queue, at the player's
/// craft `site` with its `queue`. `None` while the Refit site does not build
/// `prototype`.
///
/// [`PartsBuild::rows`]: crate::craft::PartsBuild::rows
/// [`PartsBuild::plan`]: crate::craft::PartsBuild::plan
fn build_view(
    (recipes, sections): (&GameRecipes, &GameSections),
    prototype: &str,
    place: &StationSite,
    ships: &InventoryShips,
    q_player: &PlayerCraftQuery,
    (site, queue): (&CraftSite, Option<&ShipCraftQueue>),
) -> Option<BuildView> {
    let items = ships.items();
    let parts = section_parts_build(recipes, sections, prototype, ships, q_player, place, site)?;
    let pending_g = queue.map_or(0, |queue| queue_pending_g(queue, recipes, items));
    let refusal = parts
        .wants()
        .then(|| parts.plan(recipes, items, site, pending_g).err())
        .flatten();
    let gate = if parts.wants() && refusal.is_none() {
        VerbGate::Ready
    } else {
        VerbGate::Disabled
    };
    Some(BuildView {
        missing: parts.rows(recipes, items, site),
        refusal,
        gate,
        own_cr: ships.ship(site.ship).3,
    })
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
fn spawn_part_table(
    panel: &mut ChildSpawnerCommands,
    list: &ListView,
    icons: &InterfaceIcons,
    items: &GameItems,
) {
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
                spawn_part_row(
                    table,
                    row,
                    list.picked.as_deref() == Some(&row.id),
                    icons,
                    items,
                );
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
    items: &GameItems,
) {
    let cols = PART_COLUMNS;
    let mut line = table.spawn((
        Name::new(format!("{HULL_PART_PREFIX}{}", row.id)),
        table_row(),
        ButtonCueType::Owned,
    ));
    line.insert(TableRow {
        muted: matches!(row.preparation, PartPreparationType::Unavailable(_)),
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
                        cr_digits(price),
                        "cr",
                        UiColorType::Danger,
                    ));
                }
                Some(price) => {
                    cell.spawn((
                        value_unit_toned(cr_digits(price), "cr", UiColorType::TextBody),
                        CellInkType::Body,
                    ));
                }
                None => {
                    cell.spawn(cell_text("-", CellInkType::Dim));
                }
            });
        cells.spawn(table_cell(&cols[6])).with_children(|cell| {
            spawn_preparation_chip(cell, row, items);
        });
    });
}

/// A hover that names `tooltip` and lets the press through.
fn hover(tooltip: String) -> impl Bundle {
    (
        Tooltip(tooltip),
        Pickable {
            should_block_lower: false,
            is_hoverable: true,
        },
    )
}

/// The reason Unavailable gives on hover: the item and its counts, or the
/// figures that refuse it, in a few words.
fn refusal_reason(refusal: &PartsRefusalType, items: &GameItems) -> String {
    let name = |item: &ItemDesignId| items.design(item).name.clone();
    let overflow = "Station cannot take the payment".to_string();
    match refusal {
        PartsRefusalType::Payment(RecipePaymentRefusalType::MissingParts { item, short }) => {
            format!("{}: {short} missing", name(item))
        }
        // `part_row` checks against the largest balance, so `have` is that
        // cap: no balance pays this price.
        PartsRefusalType::Payment(RecipePaymentRefusalType::InsufficientCredits {
            need, ..
        }) => {
            format!("Price {} cr is past any balance", cr_digits(*need))
        }
        PartsRefusalType::Payment(RecipePaymentRefusalType::CreditOverflow)
        | PartsRefusalType::Planner(CraftRefusalType::CreditOverflow) => overflow,
        PartsRefusalType::Uncraftable { item, count } => {
            format!("{}: need {count}, no recipe here", name(item))
        }
        PartsRefusalType::Planner(CraftRefusalType::BadBatches) => {
            format!("A step is past {CRAFT_BATCHES_MAX} batches")
        }
        PartsRefusalType::Planner(CraftRefusalType::NotAtCraftStation) => {
            "Needs a Craft station".to_string()
        }
        PartsRefusalType::Planner(CraftRefusalType::ShortInput { item, need, have }) => {
            format!("{}: need {need}, have {have}", name(item))
        }
        PartsRefusalType::Planner(CraftRefusalType::ShortCredits { need, have }) => format!(
            "Credits: need {} cr, have {} cr",
            cr_digits(*need),
            cr_digits(u64::from(*have))
        ),
        PartsRefusalType::HoldFull { need_g, capacity_g } => format!(
            "Hold full: needs {} of {}",
            kg_text(*need_g),
            kg_text(*capacity_g)
        ),
    }
}

/// What the Buy chip's hover says: each part Place buys and its count, then
/// the price, the recipe's work and the buys together.
fn buy_reason(row: &PartRow) -> String {
    let parts = bought_text(&row.bought);
    match row.price_cr {
        Some(price) => format!("Buys {parts}; {} cr", cr_digits(price)),
        None => format!("Buys {parts}"),
    }
}

/// Each part Place buys and its count: `Composite x1, Panel x2`.
fn bought_text(bought: &[(String, u32)]) -> String {
    bought
        .iter()
        .map(|(name, count)| format!("{name} x{count}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// Spawn the detail panel from `detail`: the head, the preview, the facts,
/// the Against table, the verbs Swap and Place, then the Craft block.
fn spawn_part_detail(
    panel: &mut ChildSpawnerCommands,
    detail: &DetailView,
    icons: &InterfaceIcons,
    items: &GameItems,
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
    if let Some(against) = &detail.against {
        spawn_against(panel, against, row);
    }
    let place = if row.ready() {
        VerbGate::Ready
    } else {
        VerbGate::Disabled
    };
    panel.spawn(verb_row(RowAlign::End)).with_children(|verbs| {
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
    // The Craft block: the head's Preparation chip, the Place recipe card,
    // what Place buys, then while parts are missing that the queue does not
    // make, what Craft queues beside it and Materials needed: the chain and
    // the Raw table of that plan alone. The action sits over the chain, so a
    // long chain never pushes it down.
    let refusal = detail
        .build
        .as_ref()
        .and_then(|build| build.refusal.as_ref());
    if let Some(PartsRefusalType::Planner(CraftRefusalType::BadBatches)) = refusal {
        // Lint and Load refuse a section recipe past the batch limit at
        // every authored station tier; a station that researched part of a
        // tier can still reach one.
        error!(
            "spawn_part_detail: the planner refuses the missing parts of '{}': {refusal:?}",
            row.name
        );
    }
    panel
        .spawn((Name::new(HULL_CRAFT_CARD), block()))
        .with_children(|block| {
            spawn_block_header(block, "Craft", "", |head| {
                spawn_preparation_chip(head, row, items);
            });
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
                out_label: Some("Makes"),
                outs: vec![RecipeOut::count(
                    &row.name,
                    icons.section(row.family),
                    row.family.color(),
                    1,
                )],
            }));
            if !row.bought.is_empty() {
                spawn_kv(
                    block,
                    "Buys",
                    text(bought_text(&row.bought), TextRole::Value),
                );
            }
            let Some(build) = &detail.build else {
                return;
            };
            if let Some(missing) = &build.missing {
                spawn_craft_missing(block, build, missing, &row.id);
                block.spawn(block_header("Materials needed", ""));
                spawn_steps_and_raw(block, &missing.chain, Some(&missing.raw), icons);
            }
        });
}

/// Spawn the Preparation chip of `row`, its hover in a few words: what Buy
/// buys and the price, why Unavailable, else what the chip means.
fn spawn_preparation_chip(slot: &mut ChildSpawnerCommands, row: &PartRow, items: &GameItems) {
    let (word, state) = row.preparation.chip();
    let reason = match &row.preparation {
        PartPreparationType::Buy => buy_reason(row),
        PartPreparationType::Unavailable(refusal) => refusal_reason(refusal, items),
        other => other.meaning().to_string(),
    };
    slot.spawn(state_chip(word, state)).insert(hover(reason));
}

/// Spawn the Total time and Cost of the missing parts' plan, the Cost red
/// past the balance, beside Craft, the Craft view's button, which writes a
/// [`CraftStartCommand`] for the parts of `prototype`.
fn spawn_craft_missing(
    block: &mut ChildSpawnerCommands,
    build: &BuildView,
    missing: &PartsRowsView,
    prototype: &str,
) {
    let prototype = prototype.to_string();
    block
        .spawn(Node {
            flex_direction: FlexDirection::Row,
            align_items: AlignItems::End,
            column_gap: Val::Px(metrics::GAP),
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|line| {
            line.spawn(Node {
                flex_direction: FlexDirection::Column,
                flex_grow: 1.0,
                min_width: Val::Px(0.0),
                ..default()
            })
            .with_children(|now| {
                let Some((secs, fee_cr, buy_cr)) = missing.totals else {
                    return;
                };
                spawn_kv(
                    now,
                    "Total time",
                    text(duration_text(secs), TextRole::Value),
                );
                let cost = fee_cr + buy_cr;
                let tone = if u64::from(build.own_cr) < cost {
                    UiColorType::Danger
                } else {
                    UiColorType::Text
                };
                spawn_kv(
                    now,
                    "Cost",
                    value_unit_toned(cr_digits(cost), &cost_unit(fee_cr, buy_cr), tone),
                );
            });
            // The craft start plays the outcome cue; a press on a gate that
            // is not ready buzzes here.
            gated_verb(
                line,
                HULL_CRAFT.to_string(),
                ButtonSpec::control("Craft").primary(),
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

    /// The Preparation of a part the holds cover, which never asks the
    /// missing-parts path.
    fn covered() -> PartPreparationType {
        panic!("the holds cover every part, so nothing is missing")
    }

    /// A part whose every recipe item is in the ship's hold is Ready, and
    /// its price is the work alone.
    #[test]
    fn a_part_the_hold_covers_is_ready() {
        let items = test_items();
        let own = hold(&items, &[("Composite", 1), ("Capacitor", 1), ("Panel", 2)]);
        let stock = hold(&items, &[]);
        let row = part_row(&items, (&pdc(), 0), (&stock, 0), (&own, 10_000), covered);

        assert_eq!(row.preparation, PartPreparationType::Ready);
        assert_eq!(row.price_cr, Some(100));
        assert!(row.ready());
    }

    /// A part the station's stock completes reads Buy, its price adds the
    /// bought items at the station's ask, and it lists only what it buys.
    #[test]
    fn a_part_the_station_completes_reads_buy_and_lists_only_its_buys() {
        let items = test_items();
        let own = hold(&items, &[("Panel", 2), ("Capacitor", 1)]);
        let stock = hold(&items, &[("Composite", 3)]);
        let row = part_row(&items, (&pdc(), 0), (&stock, 0), (&own, 10_000), covered);

        assert_eq!(row.preparation, PartPreparationType::Buy);
        assert_eq!(row.price_cr, Some(100 + 342));
        assert!(row.ready());
        assert_eq!(row.bought, [("Composite".to_string(), 1)]);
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

    /// A part neither hold covers takes the missing parts' Preparation and
    /// has no price; Place is refused.
    #[test]
    fn a_part_neither_hold_covers_takes_the_missing_preparation() {
        let items = test_items();
        let own = hold(&items, &[("Panel", 1)]);
        let stock = hold(&items, &[("Composite", 1), ("Capacitor", 1)]);
        let row = part_row(&items, (&pdc(), 0), (&stock, 0), (&own, 10_000), || {
            PartPreparationType::Queued
        });

        assert_eq!(row.preparation, PartPreparationType::Queued);
        assert_eq!(row.price_cr, None);
        assert!(!row.ready());
    }

    /// A part past the balance keeps its price and Preparation, marked short
    /// so it paints Danger and Place is refused.
    #[test]
    fn a_part_past_the_balance_shows_its_price_and_is_not_ready() {
        let items = test_items();
        let own = hold(&items, &[("Panel", 2), ("Capacitor", 1)]);
        let stock = hold(&items, &[("Composite", 1)]);
        let row = part_row(&items, (&pdc(), 0), (&stock, 0), (&own, 50), covered);

        assert_eq!(row.preparation, PartPreparationType::Buy);
        assert_eq!(row.price_cr, Some(100 + 342));
        assert!(row.short);
        assert!(!row.ready());
    }

    /// The filter keeps one type's rows; the Price sort puts a part missing
    /// from the holds, which has no price, last.
    #[test]
    fn the_filter_only_filters_and_price_sorts_missing_parts_last() {
        let items = test_items();
        let stock = hold(&items, &[]);
        let full = hold(&items, &[("Composite", 1), ("Capacitor", 1), ("Panel", 2)]);
        let mut hull = pdc();
        hull.base.id = "hull".to_string();
        hull.kind = SectionKind::Hull(default());
        let rows = [
            part_row(
                &items,
                (&pdc(), 0),
                (&stock, 0),
                (&hold(&items, &[]), 10_000),
                || PartPreparationType::Queued,
            ),
            part_row(&items, (&hull, 0), (&stock, 0), (&full, 10_000), covered),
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
