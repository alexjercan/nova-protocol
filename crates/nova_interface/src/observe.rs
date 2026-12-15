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
//! Mirrored panes: Jobs and Inventory (with its Craft list). Every other
//! pane reports only that it is shown, with its tabs and inputs.

use bevy::prelude::*;
use nova_gameplay::{
    prelude::{InterfaceFeatureType, InterfaceFeatures},
    PauseStates,
};
use nova_input::prelude::{wire_name, ActionContext, InputBindings};
use nova_ui::prelude::VerbGate;
use serde::Serialize;

use crate::pane::{tab_name, InterfacePaneType};

/// Glob-import surface: `use nova_interface::observe::prelude::*`.
pub mod prelude {
    pub use super::{
        observe_pane, CraftCardView, CraftListView, CraftRowView, CraftStepView, DraftFigureView,
        DraftView, FactView, GoalSectionView, GoalStepPhaseType, GoalStepView, HeldJobView,
        HoldCategoryView, HoldSummaryView, InputHandleView, InventoryDetailView, InventoryPaneView,
        ItemListView, ItemRowView, JobOfferView, JobsPaneView, OptionView, PaneTabView, PaneView,
        PickedItemView, SelectView, VerbStateType, VerbView,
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
    /// The Value cell: `1,200 cr`, or `-` for craft-only items.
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
    Some(PaneView {
        shown: pane.label(),
        tabs,
        inputs,
        jobs,
        inventory,
    })
}

/// The bound inputs that act on the interface and on `pane`: the shared
/// interface verbs, then the pane's own context's.
fn pane_inputs(world: &World, pane: InterfacePaneType) -> Vec<InputHandleView> {
    let Some(bindings) = world.get_resource::<InputBindings>() else {
        return Vec::new();
    };
    let own = ActionContext::InterfacePane(pane.context_id());
    let interface = ["interface_toggle", "interface_next_tab"];
    let selection = match pane {
        InterfacePaneType::Inventory => &["viewer_next", "viewer_prev"][..],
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
