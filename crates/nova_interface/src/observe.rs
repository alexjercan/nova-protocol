//! What the shown TAB pane says, as plain public structs: the export the
//! process channel's player view reads.
//!
//! [`observe_pane`] answers only while the player has the interface open
//! (`PauseStates::Interface`) and only for a pane the run shows
//! ([`InterfaceFeatures`]). Each pane's block is read off the view model the
//! pane itself last built and drew from, never off the world: the rows, the
//! picks, the gates, the hovers and the figures are the ones on screen, and
//! a source the pane does not list cannot appear. A text figure reads as
//! the pane prints it (`1,200 cr`, `3 / 10`, `x12`).
//!
//! Each control carries the handle a player uses on it: the `Name` of the
//! button the pointer lane clicks (as it appears in `ui.targets`), or the
//! wire name of the bound input (as it appears in `input.live`). No block
//! names an entity.
//!
//! Mirrored panes: Jobs, Inventory (with its Craft list and plan), Hull,
//! Ships, Stations, Production, Research, Factions, Comms and Map (its
//! view, overlay controls, pick detail and foot). Every other pane reports only
//! that it is shown, with its tabs and inputs.

use bevy::prelude::*;
use nova_gameplay::{
    prelude::{InterfaceFeatureType, InterfaceFeatures},
    PauseStates,
};
use nova_input::prelude::{wire_name, ActionContext, InputBindings};
use nova_ui::{
    prelude::{
        ItemFact, RecipeNeed, RecipePlanCredit, RecipePlanOutputType, RecipePlanStep, VerbGate,
    },
    theme::UiColorType,
};
use serde::Serialize;

use crate::pane::{tab_name, InterfacePaneType};

/// Glob-import surface: `use nova_interface::observe::prelude::*`.
pub mod prelude {
    pub use super::{
        observe_pane, ChoiceView, CommsLineView, CommsPaneView, CraftCardView, CraftListView,
        CraftRowView, CraftStepView, DistressView, DockedStationView, DraftFigureView, DraftView,
        FactView, FactionCeasefireView, FactionDetailView, FactionNeighbourView, FactionRowView,
        FactionsPaneView, GoalSectionView, GoalStepPhaseType, GoalStepView, HeldJobView,
        HireOfferView, HoldCategoryView, HoldSummaryView, HullCataloguePageView, HullPaneView,
        HullSectionsPageView, HullSummaryView, InputHandleView, InventoryDetailView,
        InventoryPaneView, ItemListView, ItemRowView, JobOfferView, JobsPaneView, KeybindView,
        MapCellJobView, MapDetailView, MapHeldJobView, MapLayerView, MapPaneView,
        MapStationRowView, OptionView, OwnedStationView, PaneTabView, PaneView, PartDetailView,
        PartRowView, PickedItemView, PlanLineView, PlanStepView, ProductionAddView,
        ProductionCardView, ProductionDetailView, ProductionNeedView, ProductionPaneView,
        ProductionRecipeRowView, ProductionRowView, RepairFormView, ResearchChipView,
        ResearchEffectView, ResearchNodeDetailView, ResearchNodeView, ResearchPaneView,
        ResearchPlayerView, ResearchQueueView, ResearchTierView, SectionBadgeView,
        SectionPanelView, SectionWorkView, SelectView, ShipDetailView, ShipRowView, ShipsPaneView,
        SlotBuyView, StationInventoryView, StationListRowView, StationProductionView,
        StationShipsView, StationSlotView, StationStockView, StationWorkerView, StationsPaneView,
        TradeTargetRowView, TradeTargetsView, VerbStateType, VerbView,
    };
}

/// The shown pane.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PaneView {
    /// The shown pane's tab label: `Jobs`.
    pub shown: &'static str,
    /// Every tab the run shows, in title-row order.
    pub tabs: Vec<PaneTabView>,
    /// The bound inputs that act on the interface and the shown pane.
    pub inputs: Vec<InputHandleView>,
    /// The Jobs pane, while it is shown and built.
    pub jobs: Option<JobsPaneView>,
    /// The Inventory pane, while it is shown and built.
    pub inventory: Option<InventoryPaneView>,
    /// The Hull pane, while it is shown.
    pub hull: Option<HullPaneView>,
    /// The Ships pane, while it is shown and built.
    pub ships: Option<ShipsPaneView>,
    /// The Stations pane, while it is shown and built.
    pub stations: Option<StationsPaneView>,
    /// The Production pane, while it is shown and built.
    pub production: Option<ProductionPaneView>,
    /// The Research pane, while it is shown and built.
    pub research: Option<ResearchPaneView>,
    /// The Factions pane, while it is shown and built.
    pub factions: Option<FactionsPaneView>,
    /// The Comms pane, while it is shown and built.
    pub comms: Option<CommsPaneView>,
    /// The Map pane's view, overlay controls, detail panel and foot, while
    /// it is shown and built.
    pub map: Option<MapPaneView>,
}

/// One title-row tab.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PaneTabView {
    /// The tab's label: `Jobs`.
    pub pane: &'static str,
    /// The tab button's `Name`.
    pub button: String,
    /// The tab of the shown pane.
    pub selected: bool,
}

/// A bound input a pane answers to.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InputHandleView {
    /// What the input does, as the settings row names it: `Next Pane`.
    pub action: &'static str,
    /// The wire name the channel's input lane presses: `interface.interface_next_tab`.
    pub input: String,
    /// The context it fires in, as `input.contexts` writes it.
    pub context: String,
}

/// Whether a verb works now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum VerbStateType {
    /// The verb works.
    Ready,
    /// The verb is shown and does nothing: a short resource.
    Disabled,
    /// The verb is shown, disabled, with a cause word before it (`tag`).
    Tagged,
    /// No button: the refusal's word stands in the verb's place (`tag`).
    Refused,
}

/// One verb as the pane shows it. A verb the pane hides is not listed.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct VerbView {
    /// The verb's word: `Accept`, `Buy`.
    pub verb: &'static str,
    /// The button's `Name`; `None` for a refusal, which is no button.
    pub button: Option<String>,
    /// Whether it works.
    pub state: VerbStateType,
    /// The cause word a tagged verb or a refusal shows: `GONE`, `FULL`.
    pub tag: Option<&'static str>,
    /// The hover: why it refuses, or what it costs; empty for none.
    pub hint: String,
}

impl VerbView {
    /// The verb `verb` on button `button` under `gate`; `None` while the gate
    /// hides it.
    pub(crate) fn gated(
        verb: &'static str,
        button: String,
        gate: &VerbGate,
        hint: String,
    ) -> Option<Self> {
        let (state, tag) = match gate {
            VerbGate::Hidden => return None,
            VerbGate::Ready => (VerbStateType::Ready, None),
            VerbGate::Disabled => (VerbStateType::Disabled, None),
            VerbGate::Tagged(word) => (VerbStateType::Tagged, Some(*word)),
        };
        Some(Self {
            verb,
            button: Some(button),
            state,
            tag,
            hint,
        })
    }

    /// A refusal's word in the verb's place: no button.
    pub(crate) fn refused(verb: &'static str, word: &'static str, hint: String) -> Self {
        Self {
            verb,
            button: None,
            state: VerbStateType::Refused,
            tag: Some(word),
            hint,
        }
    }
}

/// A select: the control's `Name` and its options. Open it with a click on
/// `select`, then click the option's `button`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SelectView {
    /// The select's `Name`.
    pub select: String,
    /// Its options, in drop order.
    pub options: Vec<OptionView>,
}

/// One option of a select, a filter or a switch.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OptionView {
    /// The option's label.
    pub label: String,
    /// The option's `Name`.
    pub button: String,
    /// The option that reads selected.
    pub selected: bool,
}

/// One labelled figure: `Price 128 cr (120 cr +6.85%)`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FactView {
    /// What the figure is: `Weight`, `Price`.
    pub label: String,
    /// The figure.
    pub value: String,
    /// Its unit; empty for none.
    pub unit: String,
    /// The small words after it, such as a quote's reference and change;
    /// empty for none.
    pub note: String,
}

impl FactView {
    /// `fact` as its row prints it.
    pub(crate) fn of(fact: &ItemFact) -> Self {
        Self {
            label: fact.label.clone(),
            value: fact.value.clone(),
            unit: fact.unit.clone(),
            note: fact.note.text(),
        }
    }
}

/// The Jobs pane.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct JobsPaneView {
    /// The docked board's station, as the Available head names it; `None`
    /// away from a board.
    pub board: Option<String>,
    /// The Available rows: the standing hail offer, then the board's.
    pub available: Vec<JobOfferView>,
    /// The Assigned rows: every held job.
    pub assigned: Vec<HeldJobView>,
    /// The Goal section; `None` for a role with no goal.
    pub goal: Option<GoalSectionView>,
}

/// One Available row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct JobOfferView {
    /// The row's `Name`; a click picks it.
    pub row: String,
    /// The kind's name: `Delivery`.
    pub kind: &'static str,
    /// The Job cell.
    pub title: String,
    /// The Time left figure: `12 min`, or `open` for a posting with no window.
    pub time_left: String,
    /// The Reward cell: `1,200 cr`.
    pub reward: String,
    /// The standing hail offer.
    pub hail: bool,
    /// The lit row.
    pub picked: bool,
    /// Its paid Drop asks Confirm or Back.
    pub asking: bool,
    /// The verbs column, left to right.
    pub verbs: Vec<VerbView>,
}

/// One Assigned row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HeldJobView {
    /// The row's `Name`; a click picks it.
    pub row: String,
    /// Its `JOB-n`, as the Map and the HUD call it.
    pub code: String,
    /// The kind's name.
    pub kind: &'static str,
    /// The job's title.
    pub title: String,
    /// The Progress cell: `3 / 10`, or `Done` once only the hand-in is left.
    pub progress: String,
    /// The count reads red: an item job short of its stack.
    pub short: bool,
    /// Where to get a short item, one line each: the Progress hover.
    pub sources: Vec<String>,
    /// The Reward cell.
    pub reward: String,
    /// The lit row.
    pub picked: bool,
    /// Its Drop asks Confirm or Back.
    pub asking: bool,
    /// The verbs column, left to right.
    pub verbs: Vec<VerbView>,
}

/// The Goal section.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GoalSectionView {
    /// The goal's title: the section's head.
    pub title: String,
    /// The steps in chain order.
    pub steps: Vec<GoalStepView>,
}

/// Where a goal step stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GoalStepPhaseType {
    /// Handed in.
    Paid,
    /// The first step not paid.
    Current,
    /// After the current step.
    Later,
}

/// One Goal row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GoalStepView {
    /// The row's `Name`.
    pub row: String,
    /// `GOAL-n`.
    pub code: String,
    /// The step's line.
    pub line: String,
    /// The Progress cell: `1 / 3`.
    pub progress: String,
    /// The Reward cell.
    pub reward: String,
    /// Where it stands.
    pub phase: GoalStepPhaseType,
    /// A paid step's verb text: `Paid 3 min ago`.
    pub paid: Option<String>,
    /// The lit row.
    pub picked: bool,
    /// The verbs column.
    pub verbs: Vec<VerbView>,
}

/// The Inventory pane.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InventoryPaneView {
    /// The category filter, one for every list: `All` first.
    pub filter: Vec<OptionView>,
    /// How the pane fits its width: `lists`, `one_list` or `one_column`.
    pub layout: &'static str,
    /// The Ship / Target / Craft switch, shown only below the full fit;
    /// empty while every list shows.
    pub switch: Vec<OptionView>,
    /// Your ship's list.
    pub ship: ItemListView,
    /// The Target list; `None` reads `No target.`.
    pub target: Option<ItemListView>,
    /// The loot verbs at a wreck the player may loot: Take credits, Take
    /// all. Empty elsewhere.
    pub loot: Vec<VerbView>,
    /// The Craft list; `None` while the run hides Craft.
    pub craft: Option<CraftListView>,
    /// The detail column.
    pub detail: InventoryDetailView,
}

/// An item list.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ItemListView {
    /// The head's title.
    pub title: String,
    /// The list is on screen in the current layout.
    pub shown: bool,
    /// The hold meter's figure: `120 / 400 kg`.
    pub load: Option<String>,
    /// The shown source's balance: `1,000 cr`; `None` where the head shows
    /// none.
    pub balance: Option<String>,
    /// The partner's civilization refuses the player: the `Refused` chip.
    pub refused: bool,
    /// The Target select; `None` for Your ship.
    pub source: Option<SelectView>,
    /// The rows, in the order they show.
    pub rows: Vec<ItemRowView>,
}

/// One item row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ItemRowView {
    /// The row's `Name`; a click picks it.
    pub row: String,
    /// The item's name.
    pub item: String,
    /// Its category: `Parts`.
    pub category: &'static str,
    /// The count: `x12`.
    pub count: String,
    /// The picked row.
    pub picked: bool,
    /// The row's hover facts: Weight, then Price as this view deals it.
    pub facts: Vec<FactView>,
}

/// The Craft list and its In progress queue.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CraftListView {
    /// The list is on screen in the current layout.
    pub shown: bool,
    /// The recipes that run here, in the order they show.
    pub rows: Vec<CraftRowView>,
    /// The In progress queue, in run order.
    pub queue: Vec<CraftStepView>,
}

/// One Craft row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CraftRowView {
    /// The row's `Name`; a click picks it.
    pub row: String,
    /// The output's name.
    pub item: String,
    /// The output's category.
    pub category: &'static str,
    /// The output units of the most batches the ship covers now: `x4`.
    pub count: String,
    /// The picked row.
    pub picked: bool,
    /// The row's hover facts: Weight, then Price as the Craft panel
    /// prices the output.
    pub facts: Vec<FactView>,
}

/// One In progress row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CraftStepView {
    /// The row's `Name`.
    pub row: String,
    /// The output's name.
    pub item: String,
    /// The batches done of all: `1 / 3`.
    pub progress: String,
    /// `run`, `waiting` or `dock`.
    pub state: &'static str,
    /// Cancel, on a step the player asked for.
    pub cancel: Option<VerbView>,
}

/// The detail column: the hold summary with nothing picked, an item's
/// detail, or the Craft panel of a picked recipe.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct InventoryDetailView {
    /// The detail column is on screen in the current layout.
    pub shown: bool,
    /// Nothing picked: the player ship's hold.
    pub hold: Option<HoldSummaryView>,
    /// An item row picked.
    pub item: Option<PickedItemView>,
    /// A recipe row picked: the Craft panel.
    pub recipe: Option<CraftCardView>,
}

/// The hold summary.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HoldSummaryView {
    /// The ship's name.
    pub name: String,
    /// The hull's class; empty for none.
    pub class: String,
    /// One row per filter category.
    pub categories: Vec<HoldCategoryView>,
}

/// One category row of the hold summary.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HoldCategoryView {
    /// The category.
    pub category: &'static str,
    /// The Items cell.
    pub items: String,
    /// The Weight cell: `40 kg`.
    pub weight: String,
    /// The Value cell: `1,200 cr`.
    pub value: String,
}

/// The picked item's detail.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PickedItemView {
    /// The item's name.
    pub item: String,
    /// Its category.
    pub category: String,
    /// The ship or place that holds it.
    pub place: String,
    /// Its description.
    pub about: String,
    /// Weight, then Price as this view deals it.
    pub facts: Vec<FactView>,
    /// The action box, while the row offers a move.
    pub action: Option<DraftView>,
    /// Use, for a consumable of your ship.
    pub use_item: Option<VerbView>,
}

/// The action box: the amount row, the figures and the verb.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DraftView {
    /// The verb at the end of the amount line, gated as the move's plan.
    pub verb: VerbView,
    /// The amount the row shows.
    pub quantity: u32,
    /// The `/ stock` the amount runs to: what the source holds.
    pub stock: u32,
    /// The stock is short of the amount: `/ stock` reads red.
    pub stock_short: bool,
    /// The amount field's `Name`: click it, then type.
    pub field: String,
    /// The Max verb's `Name`.
    pub max: String,
    /// Total weight.
    pub weight: DraftFigureView,
    /// Total cost or Total income, for a trade.
    pub price: Option<DraftFigureView>,
}

/// One figure of the action box.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DraftFigureView {
    /// `Total weight`, `Total cost`, `Total income`.
    pub label: &'static str,
    /// The figure: `120`, or `-` with no price.
    pub value: String,
    /// The unit, with the limit a refusal adds: `cr, balance 0`.
    pub unit: String,
    /// The figure blocks the move: it reads red.
    pub danger: bool,
}

/// The Craft panel of the picked recipe.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CraftCardView {
    /// The output's name.
    pub item: String,
    /// Craft, gated as the asked batches fit.
    pub verb: VerbView,
    /// The batches the amount row shows.
    pub batches: u32,
    /// The most batches the ship covers now.
    pub max_batches: u32,
    /// The amount field's `Name`.
    pub field: String,
    /// The Max verb's `Name`.
    pub max: String,
    /// The Recipe section: the asked recipe for the asked batches. While
    /// the plan cannot run, a short input reads `have/need` in red.
    pub recipe: Vec<PlanStepView>,
    /// The CRAFTING PLAN: the steps that feed the recipe, nearest first,
    /// then the purchases; empty while the plan cannot run.
    pub plan: Vec<PlanStepView>,
    /// Total time and Total cost as printed: `-` while the plan cannot run.
    pub totals: Vec<FactView>,
    /// Why the plan cannot run, as the totals' hover says; `None` while it
    /// runs.
    pub blocked: Option<String>,
}

/// One row of a recipe plan as printed: the inputs, the credits, the time
/// on the arrow and what the row makes.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PlanStepView {
    /// The inputs, each a line.
    pub needs: Vec<PlanLineView>,
    /// The credits the row pays: `24 cr`.
    pub credit: Option<String>,
    /// The batch time on the arrow: `16 s`; empty for a purchase.
    pub time: String,
    /// What the row makes or buys.
    pub makes: Vec<PlanLineView>,
}

impl PlanStepView {
    /// `step` as [`recipe_plan`](nova_ui::prelude::recipe_plan) prints it.
    pub(crate) fn of(step: &RecipePlanStep) -> Self {
        Self {
            needs: step.needs.iter().map(PlanLineView::of).collect(),
            credit: step.credit.as_ref().map(RecipePlanCredit::text),
            time: step.over.clone(),
            makes: match &step.out {
                RecipePlanOutputType::Count(out) => vec![PlanLineView::of(out)],
                RecipePlanOutputType::Refund(parts) => parts.iter().map(PlanLineView::of).collect(),
                RecipePlanOutputType::Repair(out) => vec![PlanLineView {
                    item: out.plan_label(),
                    count: String::new(),
                    short: false,
                    sourced: false,
                }],
            },
        }
    }
}

/// One line of a recipe plan: `1/2 × Iron ore`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PlanLineView {
    /// The item's name.
    pub item: String,
    /// The count as printed: the need, or `have/need` while the stocks are
    /// short of it; empty for a repair.
    pub count: String,
    /// The count reads red: nothing covers the shortage.
    pub short: bool,
    /// The count reads amber: a buy or an earlier step covers it.
    pub sourced: bool,
}

impl PlanLineView {
    /// `need` as its plan line prints it ([`RecipeNeed::plan_count`]).
    fn of(need: &RecipeNeed) -> Self {
        let count = need.plan_count();
        Self {
            item: need.name.clone(),
            short: count.tone == UiColorType::Danger,
            sourced: count.tone == UiColorType::Accent,
            count: count.text,
        }
    }
}

/// The Hull pane.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HullPaneView {
    /// The view shown: `sections` or `catalogue`.
    pub view: &'static str,
    /// The Sections | Catalogue switch; empty while it hides, away from a
    /// station that refits or while the view shows a hull read-only.
    pub switch: Vec<OptionView>,
    /// The view shows a hull read-only (an Info of the Ships pane): it
    /// selects and turns, and offers no edit.
    pub read_only: bool,
    /// The Sections view, while it shows.
    pub sections: Option<HullSectionsPageView>,
    /// The Catalogue view, while it shows.
    pub catalogue: Option<HullCataloguePageView>,
}

/// The Sections view: the badges over the 3D view and the side column.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HullSectionsPageView {
    /// The Hull panel's summary.
    pub summary: Option<HullSummaryView>,
    /// The Distress block, while it shows.
    pub distress: Option<DistressView>,
    /// The section badges on screen, live then lost, each by code. A badge
    /// off the view or under the part in hand is not listed.
    pub badges: Vec<SectionBadgeView>,
    /// The Section panel of the picked section; `None` with no pick or
    /// while a part is in hand.
    pub section: Option<SectionPanelView>,
    /// The In progress rows, in run order.
    pub queue: Vec<CraftStepView>,
}

/// The Hull panel's summary.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HullSummaryView {
    /// The head tag: `Ship` or `Station`.
    pub kind: &'static str,
    /// The hull's name.
    pub name: String,
    /// The Integrity row: `87%`.
    pub integrity: String,
    /// The title renames the hull: the controlled hull the player owns.
    pub renamable: bool,
}

/// The Distress block.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DistressView {
    /// `offer` while the ship is stranded, `running` while the call runs.
    pub state: &'static str,
    /// Why the ship is stranded: `NO DRIVE`, `NO CONTROLLER`, `NO PORT`.
    pub reasons: Vec<&'static str>,
    /// The offer's Total: `1,200 cr`.
    pub total: Option<String>,
    /// The Total's hover: the bill, one line each.
    pub bill: String,
    /// The running call's time left: `45 s`.
    pub left: Option<String>,
    /// Call SOS for the offer, Cancel for the running call.
    pub verb: VerbView,
}

/// One section badge over the 3D view; a click picks the section.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SectionBadgeView {
    /// The badge's `Name`.
    pub button: String,
    /// The section's code: `HULL-3`.
    pub code: String,
    /// The family, as the legend names it: `Weapon`.
    pub family: &'static str,
    /// The pip: `nominal`, `degraded`, `critical`, `neutralized` or `lost`.
    pub status: &'static str,
    /// The picked section: its code label shows.
    pub picked: bool,
}

/// The Section panel of the picked section.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SectionPanelView {
    /// The head's code.
    pub code: String,
    /// The head's name.
    pub name: String,
    /// The description; empty for none.
    pub about: String,
    /// A lost section: its Status reads `Destroyed`.
    pub lost: bool,
    /// The facts top to bottom: Integrity (a live section's), Status, Type,
    /// Size, Weight.
    pub facts: Vec<FactView>,
    /// The section's running Repair or pending Rebuild.
    pub job: Option<SectionWorkView>,
    /// The Keybind block, while the section takes a binding.
    pub keybind: Option<KeybindView>,
    /// The Repair block, while the section has damage Repair can mend.
    pub repair: Option<RepairFormView>,
    /// Rebuild, while a lost section is picked docked at a station that
    /// rebuilds.
    pub rebuild: Option<VerbView>,
    /// Remove, while it shows.
    pub remove: Option<VerbView>,
}

/// The picked section's running Repair or pending Rebuild.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SectionWorkView {
    /// `Repair in progress` or `Rebuild pending`.
    pub title: &'static str,
    /// The plates fitted of those queued: `2 / 5 plates`; empty for a
    /// Rebuild.
    pub count: String,
    /// The Repair bar's time left: `45 s`, or `-` while the clock holds;
    /// `None` for a Rebuild.
    pub left: Option<String>,
    /// Cancel.
    pub cancel: VerbView,
}

/// The Keybind block.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct KeybindView {
    /// One entry per key: `K`, `Left Mouse`; empty reads unbound.
    pub keys: Vec<String>,
    /// Rebind.
    pub rebind: Option<VerbView>,
    /// Rebind waits for the key or click it binds.
    pub armed: bool,
}

/// The Repair block's amount line and verb.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RepairFormView {
    /// The plates the amount line shows; `0` with no free plate.
    pub quantity: u32,
    /// The `/ max` it runs to: what the free plates and the damage allow.
    pub limit: u32,
    /// The amount field's `Name`: click it, then type.
    pub field: String,
    /// The Max verb's `Name`.
    pub max: String,
    /// Repair.
    pub verb: VerbView,
}

/// The Catalogue view: the parts table and the picked part's detail.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HullCataloguePageView {
    /// The type filter.
    pub filter: Vec<OptionView>,
    /// The parts the player holds blueprints of that the filter takes, in
    /// the table's order.
    pub rows: Vec<PartRowView>,
    /// The picked part's detail.
    pub detail: Option<PartDetailView>,
    /// The In progress rows, in run order.
    pub queue: Vec<CraftStepView>,
}

/// One parts table row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PartRowView {
    /// The row's `Name`; a click picks it.
    pub row: String,
    /// The Part cell.
    pub part: String,
    /// The Type cell: `Structure`.
    pub kind: &'static str,
    /// The Size cell: `3 × 2 × 1`.
    pub size: String,
    /// The Mass cell: `9 t`.
    pub mass: String,
    /// The Integrity cell: `100`.
    pub integrity: String,
    /// The Price cell: `1,200 cr`, or `-` while a part is missing.
    pub price: String,
    /// The price reads red: the balance is short of it.
    pub short: bool,
    /// The Status chip: `Ready`, `Buy`, `Queued`, `Craft`, `Unavailable`.
    pub status: &'static str,
    /// The picked row.
    pub picked: bool,
}

/// The picked part's detail.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PartDetailView {
    /// The part's name.
    pub part: String,
    /// Its type tag.
    pub kind: &'static str,
    /// Its description.
    pub about: String,
    /// Status, Size, Weight, Integrity, Sockets.
    pub facts: Vec<FactView>,
    /// Place: puts the part in hand and returns to Sections.
    pub place: VerbView,
    /// Craft, while the plan of the missing parts runs.
    pub craft: Option<VerbView>,
}

/// The Ships pane.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ShipsPaneView {
    /// The head's Station select: `All`, then each owned station.
    pub station: SelectView,
    /// The head's Job select; `For hire` only while the docked station
    /// offers a worker.
    pub job: SelectView,
    /// The head's State select: `All`, then each state a ship of the
    /// player's reads.
    pub state: SelectView,
    /// The rows the table shows under the filter, in table order: the
    /// player's ships by the sort, then the docked station's offers by name.
    pub rows: Vec<ShipRowView>,
    /// The picked row's detail panel; `None` with no row.
    pub detail: Option<ShipDetailView>,
}

/// One Ships table row, its cells as printed.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ShipRowView {
    /// The row's `Name`; a click picks it.
    pub row: String,
    /// The Ship cell.
    pub ship: String,
    /// The tags after the name: `Hired`, `Allies`.
    pub tags: Vec<&'static str>,
    /// The Station cell: a station's name, `Fleet` or `None`.
    pub station: String,
    /// The Job cell: `Mine`, `Fleet`, `For hire`, `None`.
    pub job: &'static str,
    /// The State chip: `Docked`, `Following`, `PLAYER`.
    pub state: &'static str,
    /// The State chip's hover; empty for none.
    pub state_hint: String,
    /// The Where cell: `Home 1.2 km`, `You`, `-`.
    pub place: String,
    /// The Cargo cell: `1350/3000 kg`, or `-` with no hold.
    pub cargo: String,
    /// The Integrity cell: `87%`, or `-` for a ship frozen with its sector.
    pub integrity: String,
    /// The Fee cell: `1,200 cr`, or `-`.
    pub fee: String,
    /// The fee reads red: the payer is short of it.
    pub short: bool,
    /// An offer of the docked station, muted: not the player's ship.
    pub offer: bool,
    /// The picked row.
    pub picked: bool,
}

/// The Ships detail panel of the picked row: its head, then each verb the
/// row has, top to bottom.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ShipDetailView {
    /// The head's name.
    pub name: String,
    /// The title's pen `Name`, while the title renames the ship: a ship of
    /// the player's own, never a hire or an offer.
    pub rename: Option<String>,
    /// The head's `Hired` tag.
    pub hired: bool,
    /// The head's State chip.
    pub state: &'static str,
    /// The State chip's hover; empty for none.
    pub state_hint: String,
    /// Info: the hull in the Hull pane's view. Off with `Out of sector` for
    /// a ship frozen with its sector.
    pub info: VerbView,
    /// Switch, while the player may move to the hull.
    pub switch: Option<VerbView>,
    /// The Job segment; empty for a row with no Job. A press on the
    /// selected option sends nothing.
    pub jobs: Vec<ChoiceView>,
    /// The Station select of a station ship, while the player owns two
    /// stations or more.
    pub station: Option<SelectView>,
    /// The Order segment of a fleet ship: `Follow`, `Hold`; empty for
    /// another row.
    pub order: Vec<ChoiceView>,
    /// The Ore list of a station miner; empty for another row.
    pub ores: Vec<ChoiceView>,
    /// The Credits block, for a ship the player can move credits with now.
    pub credits: Option<CreditsBlockView>,
    /// The Trade targets of a station trader.
    pub targets: Option<TradeTargetsView>,
    /// Dismiss, for a hire.
    pub dismiss: Option<VerbView>,
    /// The Hire block, for an offer.
    pub hire: Option<HireOfferView>,
}

/// One option of a segment or list: a Job, an Order or an Ore.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ChoiceView {
    /// The option's word.
    pub label: String,
    /// The option's `Name`.
    pub button: String,
    /// The lit option.
    pub selected: bool,
    /// `ready`, or `disabled` while off.
    pub state: VerbStateType,
    /// The hover: why it is off, or what it does; empty for none.
    pub hint: String,
}

/// A trader's Trade targets.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TradeTargetsView {
    /// One row per item on the list, by item name.
    pub rows: Vec<TradeTargetRowView>,
    /// Add item's `Name`, the table's last row: a click opens the items off
    /// the list.
    pub add: String,
}

/// One Trade targets row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TradeTargetRowView {
    /// The Item cell.
    pub item: String,
    /// The Have cell.
    pub have: u32,
    /// The Target field's value.
    pub target: u32,
    /// The Next run cell: `Sell 3`, `Buy 36`, `-`.
    pub next: String,
    /// The Target field's `Name`: click it, type, then submit.
    pub field: String,
    /// The row's Remove `Name`.
    pub remove: String,
}

/// An offer's Hire block.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct HireOfferView {
    /// The shift fee: `1,200 cr`.
    pub fee: String,
    /// The fee reads red: the balance is short of it.
    pub short: bool,
    /// The shift it pays for: `1 h shift`.
    pub shift: String,
    /// Hire asks: its confirm stands in its place, the cancel at its left.
    pub asking: bool,
    /// Hire, or while it asks the confirm (`ShipsHireConfirm`), which hires.
    pub hire: Option<VerbView>,
    /// The cancel's `Name`, while Hire asks.
    pub cancel: Option<String>,
}

/// The Stations pane: the list, then the picked row's detail. Only a
/// station the list holds appears: the docked one and those the player owns.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StationsPaneView {
    /// The list rows: the docked station first, then every other owned one.
    pub rows: Vec<StationListRowView>,
    /// The picked owned station's hub.
    pub owned: Option<OwnedStationView>,
    /// The picked docked station the player does not own.
    pub docked: Option<DockedStationView>,
}

/// One Stations list row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StationListRowView {
    /// The row's `Name`; a click picks it.
    pub row: String,
    /// The station's name.
    pub name: String,
    /// The tags after the name: `Docked`, `Owned`.
    pub tags: Vec<&'static str>,
    /// The picked row.
    pub picked: bool,
}

/// An owned station's hub: the head, then Credits, Production, Inventory
/// and Ships.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OwnedStationView {
    /// The head's name.
    pub name: String,
    /// The title's pen `Name`, which renames the station.
    pub rename: String,
    /// Show on map: the Map's Sectors view on the station's mark.
    pub show_on_map: VerbView,
    /// Switch, while the station lives together with the controlled hull.
    pub switch: Option<VerbView>,
    /// The Credits block.
    pub credits: CreditsBlockView,
    /// The Production block.
    pub production: StationProductionView,
    /// The Inventory block.
    pub inventory: StationInventoryView,
    /// The Ships block.
    pub ships: StationShipsView,
}

/// The Credits block of a station or a ship: its balance and one amount
/// moved In or Out.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CreditsBlockView {
    /// The station's or the ship's balance: `50,000 cr`.
    pub balance: String,
    /// The balance reads red: that hull cannot pay the amount Out.
    pub short: bool,
    /// The amount the row shows.
    pub amount: u32,
    /// The amount field's `Name`: click it, then type.
    pub field: String,
    /// The Max verb's `Name`: the larger balance.
    pub max: String,
    /// In (from the player), then Out (to the player).
    pub verbs: Vec<VerbView>,
}

/// The Production block.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StationProductionView {
    /// The header's count: `1 / 2 running`.
    pub running: String,
    /// The count's hover: each research bonus to batch time, one line
    /// each; empty for none.
    pub bonuses: String,
    /// Show in Production.
    pub show: VerbView,
    /// The slots, in order.
    pub slots: Vec<StationSlotView>,
    /// The `+` row, while its price fits in a `u32` of credits.
    pub add: Option<SlotBuyView>,
}

/// One Production row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StationSlotView {
    /// The `#` cell: `1`.
    pub slot: String,
    /// The Recipe cell: the recipe's name, or `Empty`.
    pub recipe: String,
    /// The State chip: `Running`, `Blocked`, `Idle`.
    pub state: &'static str,
    /// A Blocked slot's cause in red: the short input or `Cargo full`.
    pub missing: Option<String>,
}

/// A `+` row, which buys a station's next production slot. The first press
/// arms the buy; a second press, or the check, buys.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct SlotBuyView {
    /// The Recipe cell: `Buy slot 3`.
    pub label: String,
    /// The State cell: the price, `10,000 cr`.
    pub price: String,
    /// The price reads red: the balance is short of it.
    pub short: bool,
    /// The row itself: its `Name`, disabled while short.
    pub verb: VerbView,
    /// The buy is armed: the check and the X show.
    pub armed: bool,
    /// The check's `Name`, while armed: it buys.
    pub confirm: Option<String>,
    /// The X's `Name`, while armed: it disarms.
    pub cancel: Option<String>,
}

/// The Inventory block: the fill and the heaviest stacks.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StationInventoryView {
    /// The fill: `1.2 / 40 t`.
    pub fill: String,
    /// The heaviest stacks, heaviest first.
    pub stacks: Vec<StationStockView>,
    /// Show in Inventory, ready only while docked at the station.
    pub show: VerbView,
}

/// One Inventory row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StationStockView {
    /// The Item cell.
    pub item: String,
    /// The item's category, as its icon shows it.
    pub category: &'static str,
    /// The Have cell.
    pub have: u32,
    /// The Weight cell: `40 kg`.
    pub weight: String,
}

/// The Ships block: the station's workers.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StationShipsView {
    /// Show in Ships: the Ships pane with the station picked.
    pub show: VerbView,
    /// One row per worker, in the Ships table's order.
    pub workers: Vec<StationWorkerView>,
}

/// One Ships row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StationWorkerView {
    /// The Ship cell.
    pub ship: String,
    /// The State chip.
    pub state: &'static str,
    /// The Fee cell, per run: `1,200`, or `-` with no job.
    pub fee: String,
    /// The fee reads red: the station is short of it.
    pub short: bool,
}

/// The docked station the player does not own.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DockedStationView {
    /// The head's name.
    pub name: String,
    /// Its civilization; empty for none.
    pub civilization: String,
    /// Its relation tag: `Ally`, `Neutral`, `Enemy`.
    pub relation: Option<&'static str>,
    /// The price, while a civilization sells it: `120,000 cr`.
    pub price: Option<String>,
    /// The price reads red: the balance is short of it.
    pub short: bool,
    /// Buy station asks: Confirm stands in its place, Cancel at its left.
    pub asking: bool,
    /// Buy station, or while it asks Confirm (`StationBuy`), which buys.
    pub buy: Option<VerbView>,
    /// Cancel's `Name`, while Buy station asks.
    pub cancel: Option<String>,
}

/// The Production pane: the head's filters, the table, then the picked
/// slot's detail. Only an owned station's slots appear.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProductionPaneView {
    /// The head's Station select: `All`, then each owned station.
    pub station: SelectView,
    /// The head's State filter: `All`, `Running`, `Blocked`, `Idle`.
    pub state: Vec<OptionView>,
    /// The slot rows the filters show, in table order.
    pub rows: Vec<ProductionRowView>,
    /// The `+` rows after them, one per station the Station select shows.
    pub adds: Vec<ProductionAddView>,
    /// The picked slot's detail; `None` with no row.
    pub detail: Option<ProductionDetailView>,
}

/// One Production table row, its cells as printed.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProductionRowView {
    /// The row's `Name`; a click picks it.
    pub row: String,
    /// The Station cell.
    pub station: String,
    /// The `#`, Recipe and State cells, and the red cell after State.
    #[serde(flatten)]
    pub cells: StationSlotView,
    /// The Time left cell: `45 s`, `6:15`, or `-` while it holds or is
    /// empty.
    pub time_left: String,
    /// The picked row.
    pub picked: bool,
}

/// One `+` row of the Production table.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProductionAddView {
    /// The Station cell.
    pub station: String,
    /// The slot it buys, its price, and its press.
    #[serde(flatten)]
    pub buy: SlotBuyView,
}

/// The picked slot's detail panel.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProductionDetailView {
    /// The head's recipe: its name, or `Empty`.
    pub recipe: String,
    /// The head's State chip.
    pub state: &'static str,
    /// An empty slot: every recipe its station runs, by name. A click on a
    /// row runs it in the slot.
    pub recipes: Option<Vec<ProductionRecipeRowView>>,
    /// A configured slot: Stop and the recipe card.
    pub running: Option<ProductionCardView>,
}

/// One row of an empty slot's recipe table.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProductionRecipeRowView {
    /// The row's `Name`; a click runs the recipe in the slot.
    pub row: String,
    /// The output's name.
    pub item: String,
    /// The output's category.
    pub category: &'static str,
}

/// A configured slot's Recipe block: Stop, then the card.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProductionCardView {
    /// Stop: the slot runs nothing.
    pub stop: VerbView,
    /// The inputs of one batch.
    pub needs: Vec<ProductionNeedView>,
    /// The words over the arrow: the time left while the batch runs
    /// (`45 s`), else the batch time.
    pub time: String,
    /// The output's name.
    pub makes: String,
    /// What one batch makes.
    pub count: u32,
}

/// One input line of a recipe card, or one research pack row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ProductionNeedView {
    /// The item's name.
    pub item: String,
    /// What one batch takes, or what the research still spends.
    pub need: u32,
    /// What the station holds, or for a research pack the controlled
    /// hull's hold, while it is short of `need` (and the batch does not
    /// run): the line reads `have/need` in red.
    pub have: Option<u32>,
}

/// The Research pane: the tree's band heads and node chips, the Queue
/// overlay, then the detail panel. Only a node the tree draws appears.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResearchPaneView {
    /// The complexity band heads, left to right.
    pub tiers: Vec<ResearchTierView>,
    /// Every node chip on the tree, in tree order.
    pub nodes: Vec<ResearchNodeView>,
    /// The Queue overlay, while the queue holds a node.
    pub queue: Option<ResearchQueueView>,
    /// The detail with nothing picked: the player's research.
    pub player: Option<ResearchPlayerView>,
    /// The detail of the picked node.
    pub picked: Option<ResearchNodeDetailView>,
}

/// One complexity band head over its columns.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResearchTierView {
    /// The band: `Complexity 1`.
    pub tier: String,
}

/// One node chip, on the tree or in the Queue overlay.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResearchChipView {
    /// The chip's `Name`: a click picks the node, a click on the picked
    /// node clears the pick. A double click on a tree chip starts the node
    /// as Research does; on a Queue chip it cancels it.
    pub chip: String,
    /// The node's name.
    pub name: String,
    /// The state chip: `Done`, `Running`, `Blocked`, `Queued 2`, `Ready`,
    /// `Locked`.
    pub state: String,
    /// The chip draws its units bar, which prints no figure.
    pub bar: bool,
    /// The picked node.
    pub picked: bool,
}

/// One node chip on the tree.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResearchNodeView {
    /// The chip.
    #[serde(flatten)]
    pub chip: ResearchChipView,
    /// The band head it stands under: `Complexity 1`.
    pub tier: String,
    /// The nodes whose needs links the tree draws into this one, by name.
    pub needs: Vec<String>,
}

/// The Queue overlay.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResearchQueueView {
    /// The head's Work time: the whole queue's, `3:30`.
    pub work_time: String,
    /// Each queued node's chip, head first.
    pub nodes: Vec<ResearchChipView>,
}

/// The detail with nothing picked: the player's research.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResearchPlayerView {
    /// The Bonuses: each stat and its change, `Crafting time` `-10 %`.
    pub bonuses: Vec<FactView>,
    /// The red line over the Packs while no hull is controlled.
    pub warning: Option<&'static str>,
    /// The Packs: what the queue still spends of each pack against the
    /// controlled hull's hold.
    pub packs: Vec<ProductionNeedView>,
}

/// The detail of the picked node.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResearchNodeDetailView {
    /// The head's name.
    pub name: String,
    /// The head's state chip.
    pub state: String,
    /// The Level fact of a repeating node with a level.
    pub level: Option<u32>,
    /// The Research block's pack rows: what the node still spends, or on a
    /// Done node what it took.
    pub packs: Vec<ProductionNeedView>,
    /// The node's work time on the first pack row: `1:18`; `None` on a
    /// Done node or one with no packs.
    pub work_time: Option<String>,
    /// The progress figure: `40 %`.
    pub progress: String,
    /// Research, or Cancel on a queued node; `None` on a Done node.
    pub verb: Option<VerbView>,
    /// First, Up and Down on a queued node; a move with no place to go is
    /// disabled.
    pub moves: Vec<VerbView>,
    /// The Effects rows.
    pub effects: Vec<ResearchEffectView>,
}

/// One Effects row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResearchEffectView {
    /// What the node gives.
    pub label: String,
    /// The kind word: `Recipe`, `Section`, `Bonus`, `Tier`, `Salvage`.
    pub kind: &'static str,
}

/// The Comms pane: the run's objectives, and every line said to the player in
/// it, oldest first.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CommsPaneView {
    /// The open objectives.
    pub objectives: Vec<String>,
    /// The completed objectives, in completion order.
    pub completed: Vec<String>,
    /// The lines, as the scenario said them.
    pub lines: Vec<CommsLineView>,
}

/// One line of the Comms pane.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CommsLineView {
    /// Who said it.
    pub speaker: String,
    /// The words.
    pub text: String,
}

/// The Factions pane: the Relation filter, the table, then the picked
/// row's detail. Only a civilization the player has met has a row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FactionsPaneView {
    /// The head's Relation filter: `All`, `Ally`, `Neutral`, `Enemy`.
    pub relation: Vec<OptionView>,
    /// The rows the table shows under the filter, in table order.
    pub rows: Vec<FactionRowView>,
    /// The picked row's detail panel; `None` with no row.
    pub detail: Option<FactionDetailView>,
}

/// One Factions table row, its cells as printed.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FactionRowView {
    /// The row's `Name`; a click picks it.
    pub row: String,
    /// The Name cell.
    pub name: String,
    /// The Relation tag: `Ally`, `Neutral`, `Enemy`.
    pub relation: &'static str,
    /// The Clears cell: `1:59:00`, `Never`, or `-`.
    pub clears: String,
    /// The Adv cell: `42 %`.
    pub adv: String,
    /// The Ceasefire cell: the price, `1,200 cr`, or `-` for no table Enemy.
    pub ceasefire: String,
    /// The picked row.
    pub picked: bool,
}

/// The Factions detail panel of the picked row.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FactionDetailView {
    /// The head's name.
    pub name: String,
    /// The head's advancement: `Adv 42 %`.
    pub advancement: String,
    /// The Neighbours rows, in node order; empty while the section is not
    /// drawn.
    pub neighbours: Vec<FactionNeighbourView>,
    /// The Ceasefire section, for a table Enemy.
    pub ceasefire: Option<FactionCeasefireView>,
}

/// One Neighbours row: a living neighbour of the picked civilization, met
/// or not.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FactionNeighbourView {
    /// The Name cell.
    pub name: String,
    /// The Relation tag: the seeded edge between it and the picked
    /// civilization.
    pub edge: &'static str,
}

/// The Ceasefire section: the price and the verb.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct FactionCeasefireView {
    /// The price: `1,200 cr`.
    pub price: String,
    /// The price reads red: the balance is short of it.
    pub short: bool,
    /// Ceasefire: disabled while short, live wherever the ship is.
    pub verb: VerbView,
}

/// The Map pane: the view it shows, its overlay controls, the detail panel
/// for the player's pick and the panel foot. The contacts and their codes
/// are the player view's `contacts`, not this block's.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MapPaneView {
    /// The view that shows: `Local` or `Sectors`.
    pub view: &'static str,
    /// The Local / Sectors switch; empty while it is hidden, in a scene
    /// with no streamed world.
    pub switch: Vec<OptionView>,
    /// The Reframe button's `Name`.
    pub reframe: String,
    /// The layer stepper, shown in the Sectors view of a world with more
    /// than one layer only.
    pub layer: Option<MapLayerView>,
    /// The detail panel for the player's pick; `None` with nothing picked:
    /// the body is empty.
    pub detail: Option<MapDetailView>,
    /// The foot's destination line, `GOTO ENEMY-1  500 m` or `GOTO LOST`;
    /// `None` while no GOTO flies.
    pub destination: Option<String>,
    /// The foot's verbs, left to right: Stop while a GOTO flies, then Go to
    /// while the pick has a place to fly to.
    pub verbs: Vec<VerbView>,
}

/// The layer stepper: `-`, the focused layer and `+`.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MapLayerView {
    /// The focused layer as printed: `Layer -2`.
    pub layer: String,
    /// The `-` button's `Name`.
    pub down: String,
    /// The `+` button's `Name`.
    pub up: String,
}

/// The Map detail panel for one pick, as printed.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MapDetailView {
    /// The kind of the icon that leads the head: `Ship`, `Station`,
    /// `Asteroid`, `Sector`.
    pub icon: &'static str,
    /// The head's title: a body's name, a charted station's `STN-n` when
    /// the chart knows no name, or a cell's coordinates `4, -2, 0`.
    pub title: String,
    /// The dim words before the title: a body's faction, `Lux /`.
    pub faction: Option<String>,
    /// The dim words after the title: a body's map code, or a cell's class.
    /// A body a held job marks shows its `JOB-n` in `job` instead.
    pub sub: Option<String>,
    /// A cell's `Not visited` chip.
    pub chip: Option<&'static str>,
    /// The key values: Status, Distance, then Closing or Opening.
    pub facts: Vec<FactView>,
    /// The held job a body pick shows under its key values.
    pub job: Option<MapHeldJobView>,
    /// A Sectors cell's charted stations, in found order.
    pub stations: Vec<MapStationRowView>,
    /// A Sectors cell's held jobs.
    pub jobs: Vec<MapCellJobView>,
}

/// The held job block of a body a held job marks.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MapHeldJobView {
    /// `JOB-n`.
    pub code: String,
    /// The kind word: `Delivery`.
    pub kind: &'static str,
    /// `Assigned`, or `Done` once only the hand-in is left.
    pub state: &'static str,
    /// The job's objective line.
    pub objective: String,
    /// Reward, then Hand in at.
    pub facts: Vec<FactView>,
}

/// One charted station row of a Sectors cell; a click selects the station.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MapStationRowView {
    /// The row's `Name`.
    pub row: String,
    /// `STN-n`.
    pub code: String,
    /// The name the chart knows, as printed; `None`: the row reads its code
    /// alone.
    pub name: Option<String>,
}

/// One held job row of a Sectors cell. The row takes no click.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct MapCellJobView {
    /// `JOB-n  title`.
    pub title: String,
    /// `Assigned`, or `Done` once only the hand-in is left.
    pub state: &'static str,
    /// The row the Jobs pane's Show on map lit.
    pub lit: bool,
}

/// What the shown pane says, while the player has the interface open on a
/// pane the run shows; `None` otherwise.
///
/// A mirrored pane's block is `None` until the pane has built its view.
pub fn observe_pane(world: &mut World) -> Option<PaneView> {
    let open = world
        .get_resource::<State<PauseStates>>()
        .is_some_and(|state| *state.get() == PauseStates::Interface);
    if !open {
        return None;
    }
    let pane = *world.get_resource::<InterfacePaneType>()?;
    let features = world.get_resource::<InterfaceFeatures>();
    if !InterfaceFeatures::shown(features, pane.feature()) {
        return None;
    }
    let tabs = InterfacePaneType::shown(features)
        .map(|(each, label)| PaneTabView {
            pane: label,
            button: tab_name(label),
            selected: each == pane,
        })
        .collect();
    let craft = InterfaceFeatures::shown(features, InterfaceFeatureType::Craft);
    let inputs = pane_inputs(world, pane);
    let jobs = (pane == InterfacePaneType::Jobs)
        .then(|| crate::jobs::observe_jobs(world))
        .flatten();
    let inventory = (pane == InterfacePaneType::Inventory)
        .then(|| crate::inventory::observe_inventory(world, craft))
        .flatten();
    let hull = (pane == InterfacePaneType::Hull)
        .then(|| crate::hull::observe_hull(world))
        .flatten();
    let ships = (pane == InterfacePaneType::Ships)
        .then(|| crate::ships::observe_ships(world))
        .flatten();
    let stations = (pane == InterfacePaneType::Stations)
        .then(|| crate::stations::observe_stations(world))
        .flatten();
    let production = (pane == InterfacePaneType::Production)
        .then(|| crate::production::observe_production(world))
        .flatten();
    let research = (pane == InterfacePaneType::Research)
        .then(|| crate::research::observe_research(world))
        .flatten();
    let factions = (pane == InterfacePaneType::Factions)
        .then(|| crate::factions::observe_factions(world))
        .flatten();
    let comms = (pane == InterfacePaneType::Comms)
        .then(|| crate::comms::observe_comms(world))
        .flatten();
    let map = (pane == InterfacePaneType::Map)
        .then(|| crate::map::observe_map(world))
        .flatten();
    Some(PaneView {
        shown: pane.label(),
        tabs,
        inputs,
        jobs,
        inventory,
        hull,
        ships,
        stations,
        production,
        research,
        factions,
        comms,
        map,
    })
}

/// The bound inputs that act on the interface and on `pane`: the shared
/// interface verbs, then the pane's own context's.
fn pane_inputs(world: &World, pane: InterfacePaneType) -> Vec<InputHandleView> {
    let Some(bindings) = world.get_resource::<InputBindings>() else {
        return Vec::new();
    };
    let own = ActionContext::InterfacePane(pane.context_id());
    let interface = [
        "interface_toggle",
        "interface_next_tab",
        "interface_prev_tab",
    ];
    let selection = match pane {
        InterfacePaneType::Inventory | InterfacePaneType::Hull => {
            &["viewer_next", "viewer_prev"][..]
        }
        _ => &[],
    };
    let named = interface
        .iter()
        .chain(selection)
        .filter_map(|name| bindings.get(name));
    let scoped = bindings.iter().filter(|action| action.context == own);
    named
        .chain(scoped)
        .map(|action| InputHandleView {
            action: action.label,
            input: wire_name(action.group, action.name),
            context: context_word(action.context),
        })
        .collect()
}

/// A context as `input.contexts` writes it.
fn context_word(context: ActionContext) -> String {
    match context {
        ActionContext::Always => "always".to_string(),
        ActionContext::Flight => "flight".to_string(),
        ActionContext::Viewer => "viewer".to_string(),
        ActionContext::InterfacePane(pane) => format!("viewer:{pane}"),
    }
}
