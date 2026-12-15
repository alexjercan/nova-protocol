//! The Hull page's Catalogue view: the sections the player holds blueprints
//! of ([`SectionFitting`]), as a kit table beside the part detail. A view of
//! the page, not an overlay; it opens only while the ship is docked at a
//! living station that refits.
//!
//! The list panel's head holds the view switch, the Parts title and the type
//! filter. Each row is one part: its family icon and
//! name, its type, size, mass, integrity, price and Status. Status
//! says what stands between the player and Place ([`PartStatusType`]):
//! Ready (owned cargo and Storage cover the recipe), Buy (Place buys the rest
//! from a public station), Queued (the craft queue already makes every
//! part the hold and the station lack), Craft (Craft can make them now) and
//! Unavailable (no valid plan makes them now, Place can never pay for the
//! parts the holds cover, or the part's tier is above what the site fits;
//! the row is muted). A price the ship cannot pay
//! paints Danger. The table sorts by a head press; the filter only filters
//! rows. A legend at the panel's foot shows the five chips. No Status
//! chip has a hover.
//!
//! The side column holds the detail panel over the In progress panel. The
//! detail panel shows the picked part, top to bottom:
//!
//! 1. its name and type;
//! 2. its turning 3D preview and description;
//! 3. Status (the chip's word, toned, hovering what it means), Size,
//!    Weight, Integrity and Sockets, each hovering what it means;
//! 4. ASSEMBLY: the recipe, Total time and Total cost hovering their
//!    calculation, and a full-width Place;
//! 5. when parts can be queued, the CRAFTING PLAN: each prerequisite and
//!    purchase on its own row, and one Craft button that queues them all.
//!
//! The preview turns on its own until the player drags it with the right
//! button over it; the part's sockets draw on it.
//!
//! The In progress panel is the Inventory pane's ([`spawn_job_panel`]): the
//! player ship's whole craft queue with its bar, Done in and Cancel, at most
//! half the column, its rows scrolling, shown only while the queue holds a
//! step. Craft queues the section's parts as items; the section itself is
//! never queued, only Place makes it.
//!
//! Place takes from the controlled hull's cargo, then owned Storage, then
//! station cargo. Only the public station's cargo is bought at the reference
//! ask ([`plan_place_payment`]). Other docked ships cannot supply Place.
//! Craft takes inputs from the hold
//! less what repairs hold back, Storage, an owned station's hold and own
//! docked ships, then the market, and checks the balance against its own
//! fees and buys only; nothing checks Craft and Place together. Queued
//! output is the queue's estimate and only keeps a part from being queued
//! twice.
//!
//! Craft writes a [`CraftStartCommand`] for the missing parts
//! ([`section_parts_build`]); it never builds the section. Place puts the
//! part in hand ([`HeldPart`]) and returns to the Sections view, where the
//! placement ghost (`super::ghost`) shows where a click adds it. Place is
//! disabled unless the parts are ready or bought and the balance covers the
//! price.
//!
//! The rows' Status is planned again only when a planning input
//! changes ([`CatalogueRowsKey`]); the picked part's detail plans every
//! frame.
//!
//! Touch this module when changing what the catalogue lists or shows.
//!

use std::collections::BTreeMap;

use bevy::{
    app::Propagate, camera::visibility::RenderLayers, ecs::change_detection::Tick,
    picking::hover::Hovered, prelude::*, ui_widgets::Activate, window::WindowFocused,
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
    panel::{mass_text, size_fact, size_text, weight_fact, MASS_UNIT},
    rebuild::{parts_refusal_reason, StationSite, StationSiteType},
    scene::{HullCameraMarker, HullRuntime, HullViewType},
};
use crate::{
    craft::{
        over_job_panel, parts_build, player_site, queue_output_units, queue_pending_g, queue_view,
        recipe_ingredient, refusal_text, section_parts_build, side_column, side_panel,
        spawn_job_head, spawn_job_panel, spawn_parts_plan, spawn_plan_totals, spawn_steps,
        CraftAskType, CraftSite, CraftStartCommand, LivePlan, PartsPlanKey, PartsPlanView,
        PartsRefusalType, PlanPayment, PlanTotals, PlayerCraftQuery, QueueView, NO_MATERIALS,
    },
    icons::{InterfaceIcons, SectionIconType},
    inventory::{catalog_item_card, InventoryShips},
    observe::{CraftStepView, FactView, OptionView, PartDetailView, PartRowView, VerbView},
    pane::{full_width, gated_verb, InterfacePaneType},
    price::ItemPriceType,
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
/// The name of the detail panel's recipe and craft area, for driven runs.
pub const HULL_CRAFT_CARD: &str = "HullCraftCard";
/// The name of the detail panel's price, for driven runs: Place's, or what
/// Craft charges.
pub const HULL_PART_PRICE: &str = "HullPartPrice";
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
    TableColumn::new("Integrity", ColumnWidthType::Share(1.0))
        .end()
        .sortable(),
    TableColumn::new("Price", ColumnWidthType::Share(1.0))
        .end()
        .sortable(),
    TableColumn::new("Status", ColumnWidthType::Px(140.0)).sortable(),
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

/// What stands between the player and Place for a part, by
/// [`plan_place_payment`] over cargo and owned Storage, then for a
/// missing part by the craft queue and [`PartsBuild::plan`].
///
/// [`PartsBuild::plan`]: crate::craft::PartsBuild::plan
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PartStatusType {
    /// Owned cargo and Storage cover every recipe part.
    Ready,
    /// Place buys some or all of the parts from a public station.
    Buy,
    /// The craft queue already makes every part the hold and the station's
    /// stock lack.
    Queued,
    /// Craft can make the parts the hold, the station's stock and the queue
    /// lack.
    Craft,
    /// No valid plan makes the parts ready now, Place can never pay for the
    /// parts the holds cover, or the part's tier is above what the site fits
    /// ([`PartRow::above_tier`]).
    Unavailable,
}

impl PartStatusType {
    /// The chip word and state.
    fn chip(&self) -> (&'static str, StateChipType) {
        match self {
            Self::Ready => ("Ready", StateChipType::Off),
            Self::Buy => ("Buy", StateChipType::Waiting),
            Self::Queued => ("Queued", StateChipType::Waiting),
            Self::Craft => ("Craft", StateChipType::Waiting),
            Self::Unavailable => ("Unavailable", StateChipType::Fault),
        }
    }

    /// The detail's Status word, the chip's word, with its tone and what it
    /// means.
    fn status(&self) -> (&'static str, UiColorType, &'static str) {
        let (word, _) = self.chip();
        let (tone, about) = match self {
            Self::Ready => (
                UiColorType::Nominal,
                "All assembly materials are available.",
            ),
            Self::Buy => (
                UiColorType::Accent,
                "Place buys the missing materials from the station.",
            ),
            Self::Queued => (
                UiColorType::Accent,
                "The craft queue is making the missing materials.",
            ),
            Self::Craft => (
                UiColorType::Accent,
                "Missing materials can be crafted here.",
            ),
            Self::Unavailable => (UiColorType::Danger, NO_MATERIALS),
        };
        (word, tone, about)
    }

    /// The order the Status column sorts by, readiest first.
    fn rank(&self) -> u64 {
        match self {
            Self::Ready => 0,
            Self::Buy => 1,
            Self::Queued => 2,
            Self::Craft => 3,
            Self::Unavailable => 4,
        }
    }

    /// Place can pay the parts, balance aside.
    fn placeable(&self) -> bool {
        matches!(self, Self::Ready | Self::Buy)
    }
}

/// One part the player holds a blueprint of, as the table and the detail
/// show it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PartRow {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) family: SectionIconType,
    pub(crate) category: GalleryCategory,
    /// The part's description.
    pub(crate) about: String,
    /// The collider's full extent, in cells.
    pub(crate) extent: Vec3,
    pub(crate) size: String,
    pub(crate) mass: f32,
    /// The part's integrity when new: its authored hit points.
    pub(crate) integrity: f32,
    pub(crate) sockets: usize,
    /// The recipe's credits, which Place pays with the parts.
    pub(crate) fee_cr: u32,
    /// The price with every bought item at the station's ask, past any ship
    /// balance too; `None` while the hold and the station's stock miss a
    /// part, or while the station's balance cannot take the payment, as
    /// that refusal carries no price.
    pub(crate) price_cr: Option<u64>,
    /// The ship's balance does not cover the price.
    pub(crate) short: bool,
    pub(crate) status: PartStatusType,
    /// The part's tier, while it is above what the site fits: the row is
    /// then Unavailable and Place is tagged with it.
    pub(crate) above_tier: Option<CraftTierType>,
    /// Recipe item id, name, category, count, own and station stock.
    needs: Vec<(ItemDesignId, String, ItemCategoryType, u32, u32, u32)>,
    /// What Place takes from the hold and buys from the station's stock;
    /// `None` while [`plan_place_payment`] refuses even an unbounded
    /// balance, or the part is above the site's tier. Only Buy buys any
    /// part.
    pub(crate) payment: Option<RecipePayment>,
    /// What Place deals a part at: the reference ask a public station sells
    /// it for, or no price where an owned station gives it.
    pub(crate) part_price: ItemPriceType,
}

impl PartRow {
    /// Place works: the parts are there and the balance covers the price.
    pub(crate) fn ready(&self) -> bool {
        self.status.placeable() && !self.short
    }
}

/// The row for `offered` against the station's `stock`/`stock_cr` and the
/// ship's `own`/`own_cr`, by [`plan_place_payment`]'s split, the ship's
/// hold first. The split is planned against an unbounded balance, so a part
/// the ship cannot pay for still shows its price and its Status. While
/// the holds miss a part, `missing` gives the Status: queued, craftable
/// or unavailable.
pub(crate) fn part_row(
    items: &GameItems,
    offered: &SectionConfig,
    (stock, stock_cr, owned, storage): (&ShipInventory, u32, bool, Option<&StationStorage>),
    (own, own_cr): (&ShipInventory, u32),
    missing: impl FnOnce() -> PartStatusType,
) -> PartRow {
    let recipe = &offered.base.build;
    let (price_cr, status, payment) = match plan_place_payment(
        items,
        recipe,
        (stock, stock_cr),
        (own, u32::MAX),
        owned,
        storage,
    ) {
        Ok(payment) => {
            let status = if payment.bought.is_empty() {
                PartStatusType::Ready
            } else {
                PartStatusType::Buy
            };
            (Some(u64::from(payment.price_cr)), status, Some(payment))
        }
        Err(RecipePaymentRefusalType::MissingParts { .. }) => (None, missing(), None),
        // The price is past any balance: no buy can make Place pay it.
        Err(RecipePaymentRefusalType::InsufficientCredits { need, .. }) => {
            (Some(need), PartStatusType::Unavailable, None)
        }
        Err(RecipePaymentRefusalType::CreditOverflow) => (None, PartStatusType::Unavailable, None),
    };
    let collider = offered.base.collider.unwrap_or_default();
    PartRow {
        id: offered.base.id.clone(),
        name: offered.base.name.clone(),
        family: SectionIconType::of(offered.kind.class()),
        category: GalleryCategory::of(&offered.kind),
        about: offered.base.description.clone(),
        extent: collider.aabb_half_extents() * 2.0,
        size: size_text(collider.aabb_half_extents() * 2.0),
        mass: section_mass(offered),
        integrity: offered.base.health,
        sockets: offered.base.link_points.len(),
        fee_cr: recipe.credits,
        price_cr,
        short: price_cr.is_some_and(|price| price > u64::from(own_cr)),
        status,
        part_price: if owned {
            ItemPriceType::Owned
        } else {
            ItemPriceType::AtReference(ItemTradeType::Buy)
        },
        above_tier: None,
        needs: recipe
            .parts
            .iter()
            .map(|(item, &count)| {
                let design = items.design(item);
                (
                    item.clone(),
                    design.name.clone(),
                    design.category,
                    count,
                    own.count(item),
                    stock
                        .count(item)
                        .saturating_add(storage.map_or(0, |storage| storage.count(item))),
                )
            })
            .collect(),
        payment,
    }
}

/// The hover of `section`: its icon, type and facts as the part detail shows
/// them and its description, over the parts its build takes.
pub(crate) fn section_card(
    section: &SectionConfig,
    items: &GameItems,
    icons: &InterfaceIcons,
) -> TooltipCard {
    let base = &section.base;
    let family = SectionIconType::of(section.kind.class());
    let collider = base.collider.unwrap_or_default();
    let fact = |label: &str, figure: String, unit: &str| ItemFact::new(label, figure, unit);
    TooltipCard {
        item: ItemHeadSpec {
            icon: icons.section(family),
            tone: family.color(),
            name: base.name.clone(),
            category: GalleryCategory::of(&section.kind).label().to_string(),
            facts: vec![
                fact("Size", size_text(collider.aabb_half_extents() * 2.0), ""),
                fact("Weight", mass_text(section_mass(section)), MASS_UNIT),
                fact("Integrity", format!("{:.0}", base.health), ""),
                fact("Sockets", base.link_points.len().to_string(), ""),
            ],
            place: String::new(),
            about: base.description.clone(),
        },
        recipes: vec![section_recipe(
            &base.name,
            family,
            base.build
                .parts
                .iter()
                .map(|(item, &count)| {
                    let design = items.design(item);
                    icons.recipe_need(&design.name, design.category, count, RecipeTallyType::Count)
                })
                .collect(),
            (icons, None),
        )],
        blocks: Vec::new(),
    }
}

/// A section conversion. Fees belong to the live quote, not the blueprint.
/// The section line hovers `card`, the section's own card; `None` inside
/// that card, which hovers nothing.
pub(super) fn section_recipe(
    name: &str,
    family: SectionIconType,
    needs: Vec<RecipeNeed>,
    (icons, card): (&InterfaceIcons, Option<TooltipCard>),
) -> RecipePlanStep {
    let mut out = RecipeNeed::count(name, icons.section(family), family.color(), 1);
    out.card = card;
    RecipePlanStep::counted(needs, String::new(), out)
}

/// What a Place or a Rebuild pays, as Total cost lists it: the recipe's
/// `credits` as `fee`, then each part `bought` at the reference ask
/// ([`plan_place_payment`](nova_gameplay::prelude::plan_place_payment)),
/// with its unit price. With no split known (`bought` is `None`) the rest
/// of `price_cr` reads as one bought-parts row.
pub(super) fn assembly_payments(
    items: &GameItems,
    fee: &str,
    credits: u32,
    bought: Option<&BTreeMap<ItemDesignId, u32>>,
    price_cr: u64,
) -> Vec<PlanPayment> {
    let mut rows = Vec::new();
    if credits > 0 {
        rows.push(PlanPayment::fee(fee, u64::from(credits)));
    }
    match bought {
        Some(bought) => rows.extend(bought.iter().map(|(item, &count)| {
            let design = items.design(item);
            PlanPayment::buy(
                design,
                count,
                &ItemPriceType::AtReference(ItemTradeType::Buy),
                design.traded_price().buy_cr(count),
            )
        })),
        None => {
            let rest = price_cr.saturating_sub(u64::from(credits));
            if rest > 0 {
                rows.push(PlanPayment::fee("Bought parts", rest));
            }
        }
    }
    rows
}

/// The hover of a build's fee: what the station takes for the work.
pub(super) fn build_fee_sheet(title: &str, credits: u32) -> TooltipSheet {
    TooltipSheet {
        title: title.to_string(),
        about: "Credits the station takes for the work, on top of any parts bought.".to_string(),
        rows: vec![TooltipRow::new(
            "Fee",
            format!("{} cr", cr_digits(credits.into())),
        )],
        total: None,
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
        4 => (row.integrity as u64, String::new()),
        // A part missing from the holds has no price: it sorts after every
        // priced part.
        5 => (row.price_cr.unwrap_or(u64::MAX), String::new()),
        _ => (row.status.rank(), String::new()),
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
/// recipe catalogs: the player hull and the site it refits at, the tier the
/// site fits and whether the player owns it, the change ticks of the research
/// tree and of the player's research, which stand for the blueprints, the
/// hull's hold and balance and the site's stock and balance as Place reads
/// them, and the craft site and queue as [`PartsPlanKey`] holds them. Two
/// equal keys under unchanged catalogs plan the same rows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct CatalogueRowsKey {
    player: Entity,
    partner: Entity,
    tier: CraftTierType,
    owned: bool,
    tree_changed: Tick,
    research_changed: Tick,
    own: ShipInventory,
    own_cr: u32,
    stock: ShipInventory,
    stock_cr: u32,
    storage: Option<StationStorage>,
    craft: PartsPlanKey,
}

/// The rows [`station_rows`] last planned and the key it planned them
/// under. [`update_hull_catalogue`] drops them when a catalog changes.
#[derive(Default)]
pub(crate) struct CatalogueRowsCache(Option<(CatalogueRowsKey, Vec<PartRow>)>);

/// One row for each blueprint of the player at the site, in tree order, or
/// `None` while the ship is not docked at a living station that refits. A
/// part above the site's tier is Unavailable. A part the holds miss is Queued while the queue makes every missing unit, else Craft or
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
    if !site.gate(StationSiteType::Refit) {
        return None;
    }
    let resolved = site.resolve(StationSiteType::Refit)?;
    let (_, own, _, own_cr) = ships.ship(resolved.player);
    let (partner, ..) = resolved.partner?;
    let fitting = resolved
        .fitting
        .as_deref()
        .expect("a site past the Refit gate has a fitting");
    let (_, _, owned, tree_changed, research_changed) = site
        .fitting
        .borrow()
        .as_ref()
        .expect("resolve keys the fitting it returns")
        .0;
    let (stock, stock_cr) = resolved.site_stock(|site| {
        let (_, stock, _, credits) = ships.ship(site);
        Some((stock, credits))
    })?;
    let storage = ships.place_storage(partner);
    let key = CatalogueRowsKey {
        player: resolved.player,
        partner,
        tier: fitting.tier,
        owned,
        tree_changed,
        research_changed,
        own: own.clone(),
        own_cr,
        stock: stock.clone(),
        stock_cr,
        storage: storage.cloned(),
        craft: craft.parts_key(queue),
    };
    if let Some((cached, rows)) = &cache.0 {
        if *cached == key {
            return Some(rows.clone());
        }
    }
    let pending_g = queue.map_or(0, |queue| queue_pending_g(queue, recipes, items));
    let rows: Vec<PartRow> = fitting
        .blueprints
        .iter()
        .map(|(id, tier)| {
            // Research lint refuses an unknown id; a tree that skipped lint
            // fails here rather than listing nothing for it.
            let offered = sections.get_section(id).unwrap_or_else(|| {
                panic!(
                    "research opens '{id}', which GameSections lacks; research lint refuses this"
                )
            });
            (offered, *tier)
        })
        .filter(|(offered, _)| !offered.base.hide_in_editor)
        .map(|(offered, tier)| {
            let above_tier = fitting.allows(&offered.base.id).is_err().then_some(tier);
            let row = part_row(
                items,
                offered,
                (stock, stock_cr, resolved.owned, storage),
                (own, own_cr),
                || {
                    if above_tier.is_some() {
                        return PartStatusType::Unavailable;
                    }
                    let build = parts_build(
                        recipes,
                        &offered.base.build.parts,
                        (own, stock, storage),
                        queue,
                        craft,
                    );
                    if !build.wants() {
                        return PartStatusType::Queued;
                    }
                    match build.plan(recipes, items, craft, pending_g) {
                        Ok(_) => PartStatusType::Craft,
                        Err(_) => PartStatusType::Unavailable,
                    }
                },
            );
            match above_tier {
                Some(tier) => PartRow {
                    status: PartStatusType::Unavailable,
                    above_tier: Some(tier),
                    payment: None,
                    ..row
                },
                None => row,
            }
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
    /// Queued and craftable units for each missing part.
    cover: BTreeMap<ItemDesignId, (u32, u32)>,
    /// `None` with no craft site or while the part may not be fitted at the
    /// Refit site.
    build: Option<BuildView>,
    /// The part's own hover, for its Assembly output.
    card: TooltipCard,
}

/// The plan of the picked part's missing parts, why Craft is refused, and
/// its gate.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BuildView {
    plan: PartsPlanView,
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
            spawn_status_legend(panel);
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
                // A zero basis keeps a tall detail from squeezing the queue:
                // the detail takes what the queue leaves, at least half, and
                // scrolls the rest.
                .and_modify(|mut node| {
                    node.flex_basis = px(0);
                    node.overflow = Overflow::scroll_y();
                });
            spawn_job_panel(
                column,
                (HullJobPanel, Name::new(HULL_PROGRESS_PANEL)),
                HullJobHead,
                (HullJobRows::default(), HullScrollMarker),
            );
        });
    });
}

/// The list panel's foot: each Status chip.
fn spawn_status_legend(panel: &mut ChildSpawnerCommands) {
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
            for status in [
                PartStatusType::Ready,
                PartStatusType::Buy,
                PartStatusType::Queued,
                PartStatusType::Craft,
                PartStatusType::Unavailable,
            ] {
                let (word, state) = status.chip();
                legend.spawn(state_chip(word, state));
            }
        });
}

/// Keep the Catalogue view current while it shows: rebuild the list when a
/// row, the filter, the sort or the pick changes, the detail when the
/// picked part, its price or Status or its Craft block changes, and
/// the In progress rows when the queue changes; the panel hides while the
/// queue is empty. With no valid pick the first shown row is picked. Runs
/// only once the recipe catalog lands with the mod merge, as the Craft list
/// does: the item and section catalogs stand as empty defaults from the ship
/// plugin's build until the merge replaces them, and the recipe catalog has
/// no default. Each catalog is a plain `Res`, so a run without one fails
/// system parameter validation.
#[expect(
    clippy::too_many_arguments,
    reason = "the listing, the three panels, the craft plan and the row cache"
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
            .with_children(|panel| spawn_part_table(panel, &list, &icons));
        drawn.0 = Some(list.clone());
    }

    // TODO: the picked part's detail replans every frame while the Catalogue
    // is open: its missing parts' plan and its queue view, though it redraws
    // only on a changed view. No cost is measured. Key it as the rows are
    // ([`CatalogueRowsKey`]) only after a measurement shows a need. Remove
    // this TODO when that key lands or a measurement shows no need.
    let detail = picked
        .and_then(|id| rows.into_iter().find(|row| row.id == id))
        .map(|row| {
            let (cover, build) = build_view(
                (&recipes, &sections),
                &row,
                &site,
                &ships,
                &q_player,
                (&craft, queue),
                &icons,
            );
            let card = section_card(
                sections
                    .get_section(&row.id)
                    .unwrap_or_else(|| panic!("Catalogue row {:?} has no loaded section", row.id)),
                items,
                &icons,
            );
            DetailView {
                row,
                cover,
                build,
                card,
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
                .with_children(|panel| spawn_part_detail(panel, detail, items, &recipes, &icons));
        }
        drawn.0.clone_from(&detail);
    }

    // The Inventory pane's In progress, read the same way: the whole queue.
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

/// Read the same multi-ask plan as the Hull Craft command. If the command
/// cannot queue it, show why, never the steps of a diagnostic plan.
fn build_view(
    (recipes, sections): (&GameRecipes, &GameSections),
    row: &PartRow,
    place: &StationSite,
    ships: &InventoryShips,
    q_player: &PlayerCraftQuery,
    (site, queue): (&CraftSite, Option<&ShipCraftQueue>),
    icons: &InterfaceIcons,
) -> (BTreeMap<ItemDesignId, (u32, u32)>, Option<BuildView>) {
    if row.above_tier.is_some()
        || !row
            .needs
            .iter()
            .any(|need| need.4.saturating_add(need.5) < need.3)
    {
        return (BTreeMap::new(), None);
    }
    let items = ships.items();
    let Some(parts) = section_parts_build(recipes, sections, &row.id, ships, q_player, place, site)
    else {
        return (BTreeMap::new(), None);
    };
    let pending_g = queue.map_or(0, |queue| queue_pending_g(queue, recipes, items));
    let plan = parts
        .wants()
        .then(|| parts.plan(recipes, items, site, pending_g));
    let cover = row
        .needs
        .iter()
        .map(|(item, _, _, need, own, stock)| {
            let short = need.saturating_sub(*own).saturating_sub(*stock);
            let queued = queue
                .map_or(0, |queue| queue_output_units(queue, recipes, item))
                .min(short);
            let craft = if matches!(plan, Some(Ok(_))) {
                parts.units(item).0.min(short - queued)
            } else {
                0
            };
            (item.clone(), (queued, craft))
        })
        .collect();
    let build = plan.map(|plan| match plan {
        Ok(plan) => BuildView {
            plan: PartsPlanView::Ready(LivePlan::of(&plan, recipes, items, site, icons)),
            gate: VerbGate::Ready,
        },
        Err(refusal) => {
            let gate = match &refusal {
                PartsRefusalType::HoldFull { .. } => VerbGate::Tagged("CARGO"),
                PartsRefusalType::Planner(CraftRefusalType::CreditOverflow) => {
                    VerbGate::Tagged("PRICE")
                }
                PartsRefusalType::Planner(CraftRefusalType::BadBatches) => {
                    error!("Craft batch limit for section '{}'", row.id);
                    VerbGate::Disabled
                }
                _ => VerbGate::Disabled,
            };
            BuildView {
                plan: PartsPlanView::Refused(match &refusal {
                    PartsRefusalType::Uncraftable { .. }
                    | PartsRefusalType::Planner(CraftRefusalType::ShortInput { .. }) => {
                        String::new()
                    }
                    _ => parts_refusal_reason(&refusal, items),
                }),
                gate,
            }
        }
    });
    (cover, build)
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
                Name::new(part_filter_name(category)),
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
        Name::new(part_row_name(&row.id)),
        table_row(),
        ButtonCueType::Owned,
    ));
    line.insert(TableRow {
        muted: row.status == PartStatusType::Unavailable,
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
            .with_child(cell_text(integrity_text(row.integrity), CellInkType::Body));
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
        let (word, state) = row.status.chip();
        cells
            .spawn(table_cell(&cols[6]))
            .with_child(state_chip(word, state));
    });
}

/// Spawn the detail panel from `detail`, top to bottom: the name and its
/// type, the preview, the description and the facts, then ASSEMBLY and any
/// CRAFTING PLAN.
fn spawn_part_detail(
    panel: &mut ChildSpawnerCommands,
    detail: &DetailView,
    items: &GameItems,
    recipes: &GameRecipes,
    icons: &InterfaceIcons,
) {
    let row = &detail.row;
    panel
        .spawn((
            Node {
                align_items: AlignItems::Center,
                column_gap: px(metrics::GAP),
                min_height: px(metrics::CONTROL_H),
                flex_shrink: 0.0,
                ..default()
            },
            Pickable::IGNORE,
        ))
        .with_children(|head| {
            head.spawn(ellipsis_cell(&row.name, TextRole::Title, Node::default()));
            head.spawn(tag(row.category.label(), UiColorType::TextSecondary))
                .entry::<Node>()
                .and_modify(|mut node| node.margin.left = Val::Auto);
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
    if !row.about.is_empty() {
        panel.spawn((
            text(&row.about, TextRole::Label),
            TextLayout::new(Justify::Left, LineBreak::WordBoundary),
        ));
    }
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|facts| {
            for fact in detail.facts() {
                spawn_fact(facts, &fact, ());
            }
        });
    panel
        .spawn((Name::new(HULL_CRAFT_CARD), block()))
        .with_children(|area| spawn_part_plan(area, detail, (items, recipes), icons));
}

/// ASSEMBLY: the recipe, Total time and Total cost of the selected action,
/// payable now (a later Place is priced again), and Place; then the
/// CRAFTING PLAN and Craft while parts can be queued.
fn spawn_part_plan(
    area: &mut ChildSpawnerCommands,
    detail: &DetailView,
    (items, recipes): (&GameItems, &GameRecipes),
    icons: &InterfaceIcons,
) {
    let row = &detail.row;
    area.spawn(section_heading("Assembly"));
    let needs = row
        .needs
        .iter()
        .map(|(item, _, _, need, own, stock)| {
            let tally = match &row.payment {
                Some(payment) => RecipeTallyType::Availability {
                    total: *need,
                    have: [
                        &payment.from_hold,
                        &payment.from_storage,
                        &payment.from_station,
                    ]
                    .into_iter()
                    .filter_map(|source| source.get(item))
                    .sum(),
                    buy: payment.bought.get(item).copied().unwrap_or(0),
                    craft: 0,
                },
                None => {
                    let (queued, craft) = detail.cover.get(item).copied().unwrap_or_default();
                    RecipeTallyType::CountPending {
                        have: own.saturating_add(*stock),
                        queued,
                        craft,
                    }
                }
            };
            let card = catalog_item_card(
                items.design(item),
                items,
                Some(recipes),
                icons,
                &row.part_price,
            );
            // The Status fact and the amber count say how Place sources a
            // part; its hover is the item alone.
            recipe_ingredient(card, *need, tally, false)
        })
        .collect();
    area.spawn(recipe_plan(
        vec![section_recipe(
            &row.name,
            row.family,
            needs,
            (icons, Some(detail.card.clone())),
        )],
        RecipePlanColumns::PANEL,
    ));
    let place = |bought, price_cr| {
        PlanTotals::lead(
            &row.name,
            0.0,
            assembly_payments(items, "Assembly fee", row.fee_cr, bought, price_cr),
        )
    };
    let reason = place_reason(row, detail.build.as_ref());
    let totals = match (&detail.build, &row.payment, row.price_cr) {
        (Some(build), ..) => build.plan.totals(place(None, u64::from(row.fee_cr))),
        (None, Some(payment), _) => Ok(place(Some(&payment.bought), u64::from(payment.price_cr))),
        // The price is past the balance: it reads, red, with no split.
        (None, None, Some(price)) if row.short => Ok(place(None, price)),
        (None, None, _) => Err(refusal_text(&reason)),
    };
    spawn_plan_totals(
        area,
        totals.as_ref().map_err(|reason| *reason),
        (Name::new(HULL_PART_PRICE), Short(row.short)),
    );
    // Place spans the row; a gate tag takes its own width before it.
    area.spawn(Node {
        width: percent(100),
        align_items: AlignItems::Center,
        column_gap: px(metrics::GAP),
        flex_shrink: 0.0,
        ..default()
    })
    .with_children(|line| spawn_place(line, row, detail.build.as_ref(), reason));
    if let Some(plan) = detail.craft_plan() {
        spawn_parts_plan(area, plan);
        spawn_craft(area, &row.id);
    }
}

impl DetailView {
    /// The CRAFTING PLAN, which shows with Craft while the plan of the
    /// missing parts runs.
    fn craft_plan(&self) -> Option<&PartsPlanView> {
        match &self.build {
            Some(BuildView {
                plan: plan @ PartsPlanView::Ready(_),
                gate: VerbGate::Ready,
            }) => Some(plan),
            _ => None,
        }
    }

    /// The facts top to bottom: Status, hovering what it means or why the
    /// part is Unavailable, then Size, Weight, Integrity and Sockets.
    fn facts(&self) -> Vec<ItemFact> {
        let row = &self.row;
        let (word, tone, about) = row.status.status();
        let reason = place_reason(row, self.build.as_ref());
        let about = if row.status == PartStatusType::Unavailable && !reason.is_empty() {
            reason.as_str()
        } else {
            about
        };
        vec![
            ItemFact::new("Status", format!("● {word}"), "")
                .toned(tone)
                .tip(TooltipSheet::note("Status", about)),
            size_fact(row.extent),
            weight_fact(row.mass),
            ItemFact::new("Integrity", integrity_text(row.integrity), "").tip(TooltipSheet::note(
                "Integrity",
                "Hit points this section has when new.",
            )),
            ItemFact::new("Sockets", row.sockets.to_string(), "").tip(TooltipSheet::note(
                "Sockets",
                "Number of attachment points for connecting other sections.",
            )),
        ]
    }
}

/// A part's new integrity as the table and the detail print it: `100`.
fn integrity_text(integrity: f32) -> String {
    format!("{integrity:.0}")
}

/// The name of Place.
pub(super) const HULL_PLACE: &str = "HullPlace";

/// Craft's hover.
const CRAFT_NOTE: &str = "Queue parts only. Place is paid separately.";

impl HullCatalogueTable {
    /// The type filter and the parts table as drawn; `None` before they
    /// are built.
    pub(super) fn observe(&self) -> Option<(Vec<OptionView>, Vec<PartRowView>)> {
        let list = self.0.as_ref()?;
        let filter = GalleryCategory::ROW
            .into_iter()
            .map(|category| OptionView {
                label: category.label().to_string(),
                button: part_filter_name(category),
                selected: category == list.filter,
            })
            .collect();
        let rows = list
            .rows
            .iter()
            .map(|row| PartRowView {
                row: part_row_name(&row.id),
                part: row.name.clone(),
                kind: row.category.label(),
                size: row.size.clone(),
                mass: format!("{} {MASS_UNIT}", mass_text(row.mass)),
                integrity: integrity_text(row.integrity),
                price: row.price_cr.map_or_else(
                    || "-".to_string(),
                    |price| format!("{} cr", cr_digits(price)),
                ),
                short: row.short,
                status: row.status.chip().0,
                picked: list.picked.as_deref() == Some(&row.id),
            })
            .collect();
        Some((filter, rows))
    }
}

impl HullCatalogueDetail {
    /// The picked part's detail as drawn; `None` with no part picked.
    pub(super) fn observe(&self) -> Option<PartDetailView> {
        let detail = self.0.as_ref()?;
        let row = &detail.row;
        let place = VerbView::gated(
            "Place",
            HULL_PLACE.to_string(),
            &place_gate(row, detail.build.as_ref()),
            place_reason(row, detail.build.as_ref()),
        )?;
        let craft = detail.craft_plan().and_then(|_| {
            VerbView::gated(
                "Craft",
                HULL_CRAFT.to_string(),
                &VerbGate::Ready,
                CRAFT_NOTE.to_string(),
            )
        });
        Some(PartDetailView {
            part: row.name.clone(),
            kind: row.category.label(),
            about: row.about.clone(),
            facts: detail.facts().iter().map(FactView::of).collect(),
            place,
            craft,
        })
    }
}

impl HullJobRows {
    /// The In progress rows as drawn.
    pub(super) fn observe(&self) -> Vec<CraftStepView> {
        self.0
            .iter()
            .flatten()
            .flat_map(QueueView::observe)
            .collect()
    }
}

/// The name of the parts table row of part `id`.
fn part_row_name(id: &str) -> String {
    format!("{HULL_PART_PREFIX}{id}")
}

/// The name of the type filter's `category` option.
fn part_filter_name(category: GalleryCategory) -> String {
    format!("{HULL_PART_FILTER_PREFIX}{}", category.label())
}

/// Why Place is not ready for `row`, as its hover says; empty while
/// nothing names a cause.
fn place_reason(row: &PartRow, build: Option<&BuildView>) -> String {
    if row.above_tier.is_some() {
        "The station's Refit tier is too low".to_string()
    } else if row.short {
        "Not enough credits".to_string()
    } else if row.status == PartStatusType::Queued {
        "Waiting for queued parts".to_string()
    } else if row.payment.is_none()
        && row
            .needs
            .iter()
            .all(|need| need.4.saturating_add(need.5) >= need.3)
    {
        "Station credit balance limit".to_string()
    } else {
        match build.map(|build| &build.plan) {
            Some(PartsPlanView::Refused(reason)) => reason.clone(),
            Some(PartsPlanView::Ready { .. }) => "Craft the missing parts first".to_string(),
            None => String::new(),
        }
    }
}

/// Place's gate for `row`: ready while [`PartRow::ready`]. Above the site's
/// tier it is tagged with the tier it needs. On any other Unavailable row
/// whose parts the holds cover, whose price cannot be paid, it is tagged
/// `PRICE`. Otherwise it takes the gate of a refused craft of the missing
/// parts, else it is disabled.
fn place_gate(row: &PartRow, build: Option<&BuildView>) -> VerbGate {
    if let Some(needs) = row.above_tier {
        VerbGate::Tagged(match needs {
            CraftTierType::T1 => unreachable!("every Refit site fits T1"),
            CraftTierType::T2 => "NEEDS T2 REFIT",
            CraftTierType::T3 => "NEEDS T3 REFIT",
        })
    } else if row.ready() {
        VerbGate::Ready
    } else if matches!(row.status, PartStatusType::Unavailable)
        && row
            .needs
            .iter()
            .all(|need| need.4.saturating_add(need.5) >= need.3)
    {
        VerbGate::Tagged("PRICE")
    } else {
        build
            .filter(|build| build.gate != VerbGate::Ready)
            .map_or(VerbGate::Disabled, |build| build.gate.clone())
    }
}

/// Spawn Place, gated by [`place_gate`], which puts the part in hand and
/// returns to the Sections view.
fn spawn_place(
    line: &mut ChildSpawnerCommands,
    row: &PartRow,
    build: Option<&BuildView>,
    reason: String,
) {
    let id = row.id.clone();
    gated_verb(
        line,
        HULL_PLACE.to_string(),
        ButtonSpec::control("Place").primary(),
        place_gate(row, build),
    )
    .insert(Tooltip(reason))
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
    )
    .entry::<Node>()
    .and_modify(|mut node| node.flex_grow = 1.0);
}

/// Craft writes the existing request for the missing parts, not the section.
fn spawn_craft(line: &mut ChildSpawnerCommands, prototype: &str) {
    let prototype = prototype.to_string();
    gated_verb(
        line,
        HULL_CRAFT.to_string(),
        ButtonSpec::control("Craft"),
        VerbGate::Ready,
    )
    .insert(Tooltip(CRAFT_NOTE.to_string()))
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
    )
    .entry::<Node>()
    .and_modify(full_width);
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
                    strip_keep: None,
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

    /// The Status of a part the holds cover, which never asks the
    /// missing-parts path.
    fn covered() -> PartStatusType {
        panic!("the holds cover every part, so nothing is missing")
    }

    /// A part whose every recipe item is in the ship's hold is Ready, and
    /// its price is the work alone.
    #[test]
    fn a_part_the_hold_covers_is_ready() {
        let items = test_items();
        let own = hold(&items, &[("Composite", 1), ("Capacitor", 1), ("Panel", 2)]);
        let stock = hold(&items, &[]);
        let row = part_row(
            &items,
            &pdc(),
            (&stock, 0, false, None),
            (&own, 10_000),
            covered,
        );

        assert_eq!(row.status, PartStatusType::Ready);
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
        let row = part_row(
            &items,
            &pdc(),
            (&stock, 0, false, None),
            (&own, 10_000),
            covered,
        );

        assert_eq!(row.status, PartStatusType::Buy);
        assert_eq!(row.price_cr, Some(100 + 342));
        assert!(row.ready());
        let payment = row.payment.expect("a Buy row carries its payment");
        assert_eq!(payment.bought, [("Composite".into(), 1)].into());
        assert_eq!(
            row.needs,
            [
                (
                    "Capacitor".into(),
                    "Capacitor".to_string(),
                    items.design(&"Capacitor".into()).category,
                    1,
                    1,
                    0
                ),
                (
                    "Composite".into(),
                    "Composite".to_string(),
                    items.design(&"Composite".into()).category,
                    1,
                    0,
                    3
                ),
                (
                    "Panel".into(),
                    "Panel".to_string(),
                    items.design(&"Panel".into()).category,
                    2,
                    2,
                    0
                ),
            ]
        );
    }

    /// A part neither hold covers takes the missing parts' Status and
    /// has no price; Place is refused.
    #[test]
    fn a_part_neither_hold_covers_takes_the_missing_status() {
        let items = test_items();
        let own = hold(&items, &[("Panel", 1)]);
        let stock = hold(&items, &[("Composite", 1), ("Capacitor", 1)]);
        let row = part_row(
            &items,
            &pdc(),
            (&stock, 0, false, None),
            (&own, 10_000),
            || PartStatusType::Queued,
        );

        assert_eq!(row.status, PartStatusType::Queued);
        assert_eq!(row.price_cr, None);
        assert!(!row.ready());
    }

    /// A part past the balance keeps its price and Status, marked short
    /// so it paints Danger and Place is refused.
    #[test]
    fn a_part_past_the_balance_shows_its_price_and_is_not_ready() {
        let items = test_items();
        let own = hold(&items, &[("Panel", 2), ("Capacitor", 1)]);
        let stock = hold(&items, &[("Composite", 1)]);
        let row = part_row(
            &items,
            &pdc(),
            (&stock, 0, false, None),
            (&own, 50),
            covered,
        );

        assert_eq!(row.status, PartStatusType::Buy);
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
                &pdc(),
                (&stock, 0, false, None),
                (&hold(&items, &[]), 10_000),
                || PartStatusType::Queued,
            ),
            part_row(
                &items,
                &hull,
                (&stock, 0, false, None),
                (&full, 10_000),
                covered,
            ),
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
