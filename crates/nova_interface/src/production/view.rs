//! The Production pane's rows and the picked slot's detail, read live or
//! frozen.

use std::collections::{BTreeMap, BTreeSet};

use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ui::prelude::StateChipType;
use nova_world_base::prelude::{
    batch_seconds, slot_block, SlotBlockType, StationLedger, StationLedgers,
};

use crate::stations::StationsReads;

/// One slot: its station and its place there, from 0.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SlotKey {
    /// The owned station.
    pub station: GeneratedBodyId,
    /// The slot, from 0.
    pub slot: usize,
}

/// What a slot does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SlotStateType {
    /// It runs a recipe and the hold covers a batch.
    Running,
    /// It runs a recipe the hold does not cover: an input is short or the
    /// output has no room.
    Blocked,
    /// It runs nothing.
    Idle,
}

impl SlotStateType {
    /// The State filter's options, in order, with their words.
    pub const ALL: [(Self, &'static str); 3] = [
        (Self::Running, "Running"),
        (Self::Blocked, "Blocked"),
        (Self::Idle, "Idle"),
    ];

    /// The state chip's word.
    pub const fn word(self) -> &'static str {
        match self {
            Self::Running => "Running",
            Self::Blocked => "Blocked",
            Self::Idle => "Idle",
        }
    }

    /// The state chip's look.
    pub const fn chip(self) -> StateChipType {
        match self {
            Self::Running => StateChipType::Working,
            Self::Blocked => StateChipType::Fault,
            Self::Idle => StateChipType::Off,
        }
    }
}

/// The item a slot's recipe makes, as a row names it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SlotRecipe {
    pub(crate) id: RecipeDesignId,
    pub(crate) name: String,
    pub(crate) category: ItemCategoryType,
}

/// One table row: one slot of one owned station.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SlotRow {
    pub(crate) key: SlotKey,
    /// The station's name.
    pub(crate) station: String,
    /// `None` for an empty slot.
    pub(crate) recipe: Option<SlotRecipe>,
    pub(crate) state: SlotStateType,
    /// A Blocked slot's cause: the first input the hold is short of, or
    /// `Cargo full`.
    pub(crate) missing: Option<String>,
}

/// A slot's run between settles: it moves each frame, so the table and the
/// detail write it in place rather than rebuild.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SlotRun {
    /// The share of the batch done, 0 to 1.
    pub(crate) progress: f32,
    /// Whole seconds to the batch's end, while it runs.
    pub(crate) left_secs: Option<u32>,
    /// The batch's duration, while a recipe is set.
    pub(crate) duration_secs: Option<f32>,
}

/// The word a Blocked slot's Missing cell reads when every input is on
/// hand and the output has no room.
pub(crate) const HOLD_FULL: &str = "Cargo full";

/// The table's add-slot row of one owned station: the slot it buys next at
/// the price [`StationLedgerCommand::BuySlot`] charges, and whether the
/// player's balance covers that price.
///
/// [`StationLedgerCommand::BuySlot`]: nova_world_base::prelude::StationLedgerCommand::BuySlot
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AddSlotRow {
    pub(crate) station: GeneratedBodyId,
    /// The station's name.
    pub(crate) name: String,
    /// The slot it buys, from 0.
    pub(crate) slot: usize,
    pub(crate) price_cr: u32,
    pub(crate) affordable: bool,
}

/// One owned station as the rows read it.
pub(crate) struct StationSlots<'a> {
    pub(crate) id: &'a GeneratedBodyId,
    pub(crate) name: String,
    pub(crate) hold: &'a ShipInventory,
    /// The station's research set, its own nodes and the player's held
    /// ones, read for its batch time.
    pub(crate) set: BTreeSet<ResearchNodeDesignId>,
    /// The player's levels of the nodes in `set`.
    pub(crate) levels: BTreeMap<ResearchNodeDesignId, u32>,
    pub(crate) ledger: &'a StationLedger,
}

/// The rows of every slot of `stations`, station then slot order.
pub(crate) fn slot_rows(
    stations: &[StationSlots<'_>],
    recipes: &GameRecipes,
    items: &GameItems,
) -> Vec<SlotRow> {
    let mut rows = Vec::new();
    for station in stations {
        for (at, slot) in station.ledger.slots.iter().enumerate() {
            let recipe = slot.make.as_ref().and_then(|id| recipes.get(id));
            let (state, missing) =
                match recipe.map(|recipe| slot_block(recipe, station.hold, items)) {
                    None => (SlotStateType::Idle, None),
                    Some(None) => (SlotStateType::Running, None),
                    Some(Some(SlotBlockType::Short { item })) => {
                        (SlotStateType::Blocked, Some(item_name(items, &item)))
                    }
                    Some(Some(SlotBlockType::Full)) => {
                        (SlotStateType::Blocked, Some(HOLD_FULL.to_string()))
                    }
                };
            rows.push(SlotRow {
                key: SlotKey {
                    station: station.id.clone(),
                    slot: at,
                },
                station: station.name.clone(),
                recipe: recipe.map(|recipe| SlotRecipe {
                    id: recipe.id.clone(),
                    name: item_name(items, recipe.output_item()),
                    category: items
                        .get(recipe.output_item())
                        .map_or(ItemCategoryType::Raw, |design| design.category),
                }),
                state,
                missing,
            });
        }
    }
    rows
}

/// The run of slot `slot` of `station` at play second `now`, its batch
/// time moved by the station's research in `tree`.
pub(crate) fn slot_run(
    station: &StationSlots<'_>,
    slot: usize,
    now: f64,
    (recipes, items, tree): (&GameRecipes, &GameItems, &GameResearchTree),
) -> SlotRun {
    let Some(recipe) = station
        .ledger
        .slots
        .get(slot)
        .and_then(|each| each.make.as_ref())
        .and_then(|id| recipes.get(id))
    else {
        return SlotRun::default();
    };
    let duration = batch_seconds(recipe, &station.set, &station.levels, items, tree) as f32;
    let running = slot_block(recipe, station.hold, items).is_none();
    let progress = station.ledger.slot_progress(
        slot,
        (station.hold, &station.set, &station.levels),
        now,
        (recipes, items, tree),
    );
    SlotRun {
        progress,
        left_secs: running.then(|| (duration * (1.0 - progress)).ceil().max(0.0) as u32),
        duration_secs: Some(duration),
    }
}

/// The name of `item`, or its id when the catalog lacks it.
fn item_name(items: &GameItems, item: &ItemDesignId) -> String {
    items
        .get(item)
        .map_or_else(|| item.to_string(), |design| design.name.clone())
}

/// The filter over the rows: a filter changes the rows, never the columns.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ProductionFilter {
    /// Only this station's slots; `None` for every station.
    pub(crate) station: Option<GeneratedBodyId>,
    /// Only slots in this state; `None` for every state.
    pub(crate) state: Option<SlotStateType>,
}

impl ProductionFilter {
    /// Whether `row` shows under the filter.
    pub(crate) fn shows(&self, row: &SlotRow) -> bool {
        self.station
            .as_ref()
            .is_none_or(|station| row.key.station == *station)
            && self.state.is_none_or(|state| row.state == state)
    }
}

/// The rows the filter shows, in the sort's order: Station, then `#`,
/// unsorted columns keep station then slot order.
pub(crate) fn shown_rows<'a>(
    rows: &'a [SlotRow],
    filter: &ProductionFilter,
    sort: Option<nova_ui::prelude::TableSort>,
) -> Vec<&'a SlotRow> {
    let shown: Vec<&SlotRow> = rows.iter().filter(|row| filter.shows(row)).collect();
    match sort {
        Some(sort) => {
            let keys: Vec<(String, usize)> =
                shown.iter().map(|row| sort_key(row, sort.column)).collect();
            sort.order(&keys).into_iter().map(|at| shown[at]).collect()
        }
        None => shown,
    }
}

/// A row's sort key in `column`, with its slot to keep a station's slots in
/// order.
fn sort_key(row: &SlotRow, column: usize) -> (String, usize) {
    let text = match column {
        1 => String::new(),
        2 => row
            .recipe
            .as_ref()
            .map_or(String::new(), |recipe| recipe.name.clone()),
        3 => row.state.word().to_string(),
        _ => row.station.clone(),
    };
    (text, row.key.slot)
}

/// The row picked among `shown`: `picked` while it shows, else the first.
pub(crate) fn picked_row(shown: &[&SlotRow], picked: Option<&SlotKey>) -> Option<SlotKey> {
    picked
        .filter(|key| shown.iter().any(|row| row.key == **key))
        .cloned()
        .or_else(|| shown.first().map(|row| row.key.clone()))
}

/// One input of the picked slot's recipe, with what the station holds.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct NeedView {
    pub(crate) name: String,
    pub(crate) category: ItemCategoryType,
    pub(crate) need: u32,
    pub(crate) have: u32,
}

/// The picked slot's detail.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct SlotDetail {
    pub(crate) row: SlotRow,
    /// Every recipe, by output name and output category: the ones the
    /// station runs first, then the ones above its tier that its research
    /// does not open, each with its tier.
    pub(crate) recipes: Vec<(
        RecipeDesignId,
        String,
        ItemCategoryType,
        Option<CraftTierType>,
    )>,
    pub(crate) needs: Vec<NeedView>,
    /// What one batch makes.
    pub(crate) makes: Option<(String, ItemCategoryType, u32)>,
}

/// What the pane reads: the rows, each slot's run, and the picked slot's
/// detail.
impl StationsReads<'_, '_> {
    /// Every owned station's slots, live or frozen, in station order.
    fn station_slots(&self) -> Vec<StationSlots<'_>> {
        self.ledgers
            .as_deref()
            .into_iter()
            .flat_map(StationLedgers::iter)
            .filter_map(|(id, ledger)| {
                let station = self.owned_station(id)?;
                Some(StationSlots {
                    id,
                    name: station.name,
                    hold: station.hold,
                    set: station.set,
                    levels: station.levels,
                    ledger,
                })
            })
            .collect()
    }

    /// The add-slot row of every owned station, in station order. A
    /// station whose next price does not fit in a `u32` of credits has
    /// none, as on the Stations page; so does every station without the
    /// price table.
    pub(crate) fn add_slot_rows(&self) -> Vec<AddSlotRow> {
        let Some(table) = self.table.as_deref() else {
            return Vec::new();
        };
        let player_cr = self.player_cr();
        self.station_slots()
            .into_iter()
            .filter_map(|station| {
                let slot = station.ledger.slots.len();
                let price_cr = table.0.stations.next_slot_price_cr(slot)?;
                Some(AddSlotRow {
                    station: station.id.clone(),
                    name: station.name,
                    slot,
                    price_cr,
                    affordable: player_cr >= price_cr,
                })
            })
            .collect()
    }

    /// Every slot of every owned station.
    pub(crate) fn slot_rows(&self) -> Vec<SlotRow> {
        match (self.recipes.as_deref(), self.items.as_deref()) {
            (Some(recipes), Some(items)) => slot_rows(&self.station_slots(), recipes, items),
            _ => Vec::new(),
        }
    }

    /// The run of each slot now, by key.
    pub(crate) fn slot_runs(&self) -> Vec<(SlotKey, SlotRun)> {
        let (Some(recipes), Some(items)) = (self.recipes.as_deref(), self.items.as_deref()) else {
            return Vec::new();
        };
        let now = self.now();
        let no_tree = GameResearchTree::default();
        let tree = self.research.as_deref().unwrap_or(&no_tree);
        self.station_slots()
            .iter()
            .flat_map(|station| {
                (0..station.ledger.slots.len()).map(move |slot| {
                    (
                        SlotKey {
                            station: station.id.clone(),
                            slot,
                        },
                        slot_run(station, slot, now, (recipes, items, tree)),
                    )
                })
            })
            .collect()
    }

    /// The stations that own a slot, by name, in station order.
    pub(crate) fn slot_stations(&self) -> Vec<(GeneratedBodyId, String)> {
        self.station_slots()
            .into_iter()
            .map(|station| (station.id.clone(), station.name))
            .collect()
    }

    /// Every recipe for an owned station that holds `research` at
    /// `advancement`, by output name: the ones it runs first, then the ones
    /// above its tier that its research and the player's do not open, each
    /// with its tier.
    ///
    /// # Panics
    ///
    /// On a held node the tree lacks, or any held node with no tree loaded:
    /// the station lint and Load refuse both.
    pub(crate) fn station_recipes(
        &self,
        research: &StationResearch,
        advancement: StationAdvancement,
    ) -> Vec<(
        RecipeDesignId,
        String,
        ItemCategoryType,
        Option<CraftTierType>,
    )> {
        let (Some(recipes), Some(items)) = (self.recipes.as_deref(), self.items.as_deref()) else {
            return Vec::new();
        };
        let no_tree = GameResearchTree::default();
        let tree = self.research.as_deref().unwrap_or(&no_tree);
        let no_player = PlayerResearch::default();
        let player = self.player_research.as_deref().unwrap_or(&no_player);
        let station = CraftStationAt::new(tree, research, advancement, true, Some(player));
        let mut list: Vec<(
            RecipeDesignId,
            String,
            ItemCategoryType,
            Option<CraftTierType>,
        )> = recipes
            .iter()
            .map(|recipe| {
                let locked = (!recipe.runs_at(&station)).then_some(recipe.tier);
                let output = recipe.output_item();
                (
                    recipe.id.clone(),
                    item_name(items, output),
                    items
                        .get(output)
                        .map_or(ItemCategoryType::Raw, |design| design.category),
                    locked,
                )
            })
            .collect();
        list.sort_by(|a, b| (a.3.is_some(), &a.1).cmp(&(b.3.is_some(), &b.1)));
        list
    }

    /// The detail of `row`.
    pub(crate) fn slot_detail(&self, row: &SlotRow) -> Option<SlotDetail> {
        let items = self.items.as_deref()?;
        let recipes = self.recipes.as_deref()?;
        let station = self.owned_station(&row.key.station)?;
        let recipe = row.recipe.as_ref().and_then(|each| recipes.get(&each.id));
        let needs = recipe.map_or_else(Vec::new, |recipe| {
            recipe
                .inputs
                .iter()
                .map(|(item, need)| NeedView {
                    name: item_name(items, item),
                    category: items
                        .get(item)
                        .map_or(ItemCategoryType::Raw, |design| design.category),
                    need: *need,
                    have: station.hold.count(item),
                })
                .collect()
        });
        let makes = recipe
            .zip(row.recipe.as_ref())
            .map(|(recipe, each)| (each.name.clone(), each.category, recipe.output.1));
        Some(SlotDetail {
            recipes: self.station_recipes(station.research, station.advancement),
            needs,
            makes,
            row: row.clone(),
        })
    }
}
