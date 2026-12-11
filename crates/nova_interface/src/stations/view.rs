//! The Stations pane's list rows and the detail of the picked row, read
//! live or frozen.

use std::collections::{BTreeMap, BTreeSet};

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::{
    prelude::{StateChipType, VerbGate},
    theme::UiColorType,
};
use nova_world::prelude::FrozenSectors;
use nova_world_base::prelude::{civilization_relation, StationLedger, StationLedgers};

use crate::{
    deals::{station_gate, StationDock, StationSale},
    production::{slot_rows, SlotRow, StationSlots},
    ships::{ShipRow, ShipRowKindType, ShipsReads},
    slot_buy::AddSlotRow,
};

/// What a list row stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StationPickType {
    /// The station the player ship is docked at, not owned.
    Docked,
    /// A station the player owns, docked at it or not.
    Owned(GeneratedBodyId),
}

/// One list row: the name, with Docked or Owned.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StationRowView {
    pub(crate) pick: StationPickType,
    pub(crate) name: String,
    pub(crate) docked: bool,
}

/// One item of an owned station's Inventory summary.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StockRow {
    pub(crate) name: String,
    pub(crate) category: ItemCategoryType,
    pub(crate) count: u32,
    pub(crate) grams: u64,
}

/// An owned station's detail.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OwnedView {
    pub(crate) id: GeneratedBodyId,
    pub(crate) name: String,
    pub(crate) docked: bool,
    /// Its root while Switch to it shows
    /// ([`SwitchTargets`](nova_scenario::prelude::SwitchTargets)): it lives, and
    /// is together with the hull the player controls.
    pub(crate) switch: Option<Entity>,
    pub(crate) credits_cr: u32,
    pub(crate) player_cr: u32,
    pub(crate) hold_g: (u64, u64),
    /// The heaviest stacks, heaviest first.
    pub(crate) heaviest: Vec<StockRow>,
    /// Its workers as the Ships table names them: name, state word, state
    /// chip and fee. Only these, so a worker's live range moving does not
    /// rebuild the detail.
    pub(crate) ships: Vec<(String, &'static str, StateChipType, Option<(u64, bool)>)>,
    /// Its production slots, in order.
    pub(crate) slots: Vec<SlotRow>,
    /// The effective change in percent of a slot's batch time under the
    /// research at it, its own and the player's, non-zero only:
    /// [`ResearchStatType::CraftTime`], then [`ResearchStatType::AmmoTime`].
    pub(crate) production_bonuses: Vec<(ResearchStatType, i32)>,
    /// Its `+` row; `None` once its next price does not fit in a `u32` of
    /// credits.
    pub(crate) add_slot: Option<AddSlotRow>,
    /// The `+` row was pressed once and asks.
    pub(crate) slot_armed: bool,
}

/// The docked station the player does not own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DockedView {
    pub(crate) name: String,
    pub(crate) civilization: String,
    pub(crate) relation: Option<RelationType>,
    /// The price while a civilization sells it.
    pub(crate) price_cr: Option<u64>,
    pub(crate) buy: VerbGate,
    /// The player is short of the price: it shows red.
    pub(crate) short: bool,
    /// Buy station was pressed once: Cancel and Confirm stand in its place.
    pub(crate) confirming: bool,
}

/// What the detail shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DetailView {
    /// No row: the player owns nothing and is docked nowhere.
    Empty,
    Owned(Box<OwnedView>),
    Docked(Box<DockedView>),
}

/// The heaviest stacks an Inventory summary shows.
const HEAVIEST: usize = 3;

/// Everything the Stations pane reads.
#[derive(SystemParam)]
pub(crate) struct StationsReads<'w, 's> {
    pub(crate) ships: ShipsReads<'w, 's>,
    pub(crate) items: Option<Res<'w, GameItems>>,
    pub(crate) recipes: Option<Res<'w, GameRecipes>>,
    /// The merged tree; a rig that merged no content has none.
    pub(crate) research: Option<Res<'w, GameResearchTree>>,
    pub(crate) table: Option<Res<'w, GamePriceTable>>,
    pub(crate) ledgers: Option<Res<'w, StationLedgers>>,
    /// The player's research; a rig with no station ledger has none.
    pub(crate) player_research: Option<Res<'w, PlayerResearch>>,
    sectors: Option<Res<'w, FrozenSectors>>,
    clock: Option<Res<'w, WorldClock>>,
    relations: Option<Res<'w, CivilizationRelations>>,
    dock: StationDock<'w, 's>,
    sale: StationSale<'w, 's>,
    player: Query<'w, 's, &'static ShipCredits, With<PlayerSpaceshipMarker>>,
    owned: Query<
        'w,
        's,
        (
            Entity,
            &'static GeneratedBodyId,
            Option<&'static Name>,
            &'static ShipCredits,
            &'static ShipInventory,
            &'static StationResearch,
            &'static StationAdvancement,
        ),
        (With<StationMarker>, With<OwnedStationMarker>),
    >,
    facts: Query<
        'w,
        's,
        (
            Option<&'static Name>,
            Option<&'static GeneratedBodyId>,
            Option<&'static TraderMarket>,
        ),
        With<StationMarker>,
    >,
}

/// An owned station's books, live or frozen.
pub(crate) struct OwnedRead<'a> {
    pub(crate) name: String,
    pub(crate) credits_cr: u32,
    pub(crate) hold: &'a ShipInventory,
    /// Its own nodes.
    pub(crate) research: &'a StationResearch,
    /// What its craft tier comes from.
    pub(crate) advancement: StationAdvancement,
    /// Its own nodes and the player's held ones: its recipes, sections
    /// and bonuses.
    pub(crate) set: BTreeSet<ResearchNodeDesignId>,
    /// The player's levels of the nodes in `set`.
    pub(crate) levels: BTreeMap<ResearchNodeDesignId, u32>,
}

/// A relation's word and tone, as the Map's station marks tone it.
pub(crate) const fn relation_tag(relation: RelationType) -> (&'static str, UiColorType) {
    match relation {
        RelationType::Ally => ("Ally", UiColorType::Info),
        RelationType::Neutral => ("Neutral", UiColorType::TextSecondary),
        RelationType::Enemy => ("Enemy", UiColorType::Danger),
    }
}

impl StationsReads<'_, '_> {
    /// The player's balance.
    pub(crate) fn player_cr(&self) -> u32 {
        self.player.single().map_or(0, |credits| credits.0)
    }

    /// The live or frozen record of the owned station `id`.
    pub(crate) fn owned_station(&self, id: &GeneratedBodyId) -> Option<OwnedRead<'_>> {
        if let Some((_, _, name, credits, hold, research, advancement)) =
            self.owned.iter().find(|(_, station, ..)| *station == id)
        {
            return Some(OwnedRead {
                name: name.map_or_else(|| id.to_string(), ToString::to_string),
                credits_cr: credits.0,
                hold,
                research,
                advancement: *advancement,
                set: self.owned_set(research),
                levels: self
                    .player_research
                    .as_deref()
                    .map_or_else(BTreeMap::new, |player| player.levels.clone()),
            });
        }
        let (body, station) = self.sectors.as_deref()?.station(&id.to_string())?;
        Some(OwnedRead {
            name: body.name().map_or_else(|| id.to_string(), str::to_string),
            credits_cr: station.ship().credits(),
            hold: station.ship().inventory(),
            research: station.research(),
            advancement: StationAdvancement(station.advancement()),
            set: self.owned_set(station.research()),
            levels: self
                .player_research
                .as_deref()
                .map_or_else(BTreeMap::new, |player| player.levels.clone()),
        })
    }

    /// An owned station's research set: its own nodes and the player's
    /// held ones.
    fn owned_set(&self, own: &StationResearch) -> BTreeSet<ResearchNodeDesignId> {
        self.player_research
            .as_deref()
            .map_or_else(|| own.0.clone(), |player| player.at_station(own))
    }

    /// The docked station: its entity, and its id when the player owns it.
    pub(crate) fn docked(&self) -> Option<(Entity, Option<GeneratedBodyId>)> {
        let station = self.dock.station()?;
        let (_, id, ..) = self.facts.get(station).ok()?;
        let owned = id
            .filter(|id| self.owned.iter().any(|(_, owned, ..)| owned == *id))
            .cloned();
        Some((station, owned))
    }

    /// The owned station `id`'s rows on the Ships table: its workers.
    fn workers<'r>(&self, rows: &'r [ShipRow], id: &GeneratedBodyId) -> Vec<&'r ShipRow> {
        rows.iter()
            .filter(
                |row| matches!(&row.kind, ShipRowKindType::Worker { station, .. } if station == id),
            )
            .collect()
    }

    /// The list rows, in order: the docked station, then every other owned
    /// one.
    pub(crate) fn rows(&self) -> Vec<StationRowView> {
        let mut rows = Vec::new();
        let docked = self.docked();
        if let Some((station, None)) = &docked {
            if let Ok((name, ..)) = self.facts.get(*station) {
                rows.push(StationRowView {
                    pick: StationPickType::Docked,
                    name: name.map_or_else(|| "Station".to_string(), ToString::to_string),
                    docked: true,
                });
            }
        }
        let docked_id = docked.and_then(|(_, id)| id);
        let mut owned: Vec<StationRowView> = Vec::new();
        for (id, _) in self
            .ledgers
            .as_deref()
            .into_iter()
            .flat_map(StationLedgers::iter)
        {
            let Some(station) = self.owned_station(id) else {
                continue;
            };
            let row = StationRowView {
                pick: StationPickType::Owned(id.clone()),
                name: station.name,
                docked: docked_id.as_ref() == Some(id),
            };
            if row.docked {
                rows.insert(0, row);
            } else {
                owned.push(row);
            }
        }
        rows.extend(owned);
        rows
    }

    /// The play time now, or zero before a world clock runs.
    pub(crate) fn now(&self) -> f64 {
        self.clock
            .as_deref()
            .map_or(0.0, |clock| clock.play_seconds)
    }

    /// The detail of `pick`, its Buy station or its `+` row asking while
    /// `confirming`.
    pub(crate) fn detail(
        &self,
        pick: Option<&StationPickType>,
        ships: &[ShipRow],
        confirming: bool,
    ) -> DetailView {
        match pick {
            None => DetailView::Empty,
            Some(StationPickType::Docked) => self
                .docked_view(confirming)
                .map_or(DetailView::Empty, |view| DetailView::Docked(Box::new(view))),
            Some(StationPickType::Owned(id)) => self
                .owned_view(id, ships, confirming)
                .map_or(DetailView::Empty, |view| DetailView::Owned(Box::new(view))),
        }
    }

    /// The detail of the owned station `id`.
    fn owned_view(
        &self,
        id: &GeneratedBodyId,
        ships: &[ShipRow],
        confirming: bool,
    ) -> Option<OwnedView> {
        let items = self.items.as_deref()?;
        let station = self.owned_station(id)?;
        let unopened;
        let ledger = match self.ledgers.as_deref().and_then(|ledgers| ledgers.get(id)) {
            Some(ledger) => ledger,
            None => {
                unopened = StationLedger::open(0.0);
                &unopened
            }
        };
        let mut heaviest: Vec<StockRow> = station
            .hold
            .stacks()
            .filter_map(|(item, count)| {
                let design = items.get(item)?;
                Some(StockRow {
                    name: design.name.clone(),
                    category: design.category,
                    count,
                    grams: u64::from(design.mass_g) * u64::from(count),
                })
            })
            .collect();
        heaviest.sort_by(|a, b| b.grams.cmp(&a.grams).then_with(|| a.name.cmp(&b.name)));
        heaviest.truncate(HEAVIEST);
        let workers = self.workers(ships, id);
        let slots = self.recipes.as_deref().map_or_else(Vec::new, |recipes| {
            slot_rows(
                &[StationSlots {
                    id,
                    name: station.name.clone(),
                    hold: station.hold,
                    set: station.set.clone(),
                    levels: station.levels.clone(),
                    ledger,
                }],
                recipes,
                items,
            )
        });
        let production_bonuses = self.research.as_deref().map_or_else(Vec::new, |tree| {
            [ResearchStatType::CraftTime, ResearchStatType::AmmoTime]
                .into_iter()
                .map(|stat| {
                    let scale = tree.scale(&station.set, &station.levels, stat);
                    (stat, ((scale - 1.0) * 100.0).round() as i32)
                })
                .filter(|(_, percent)| *percent != 0)
                .collect()
        });
        let player_cr = self.player_cr();
        let docked = self
            .docked()
            .is_some_and(|(_, owned)| owned.as_ref() == Some(id));
        Some(OwnedView {
            id: id.clone(),
            name: station.name,
            docked,
            switch: self
                .ships
                .live_station(id)
                .filter(|station| self.ships.switch_gate(*station) == VerbGate::Ready),
            credits_cr: station.credits_cr,
            player_cr,
            hold_g: (
                u64::from(station.hold.used_g(items)),
                u64::from(station.hold.capacity_g()),
            ),
            heaviest,
            ships: workers
                .into_iter()
                .map(|row| (row.name.clone(), row.state, row.chip, row.fee))
                .collect(),
            slots,
            production_bonuses,
            add_slot: self.add_slot_row(id),
            slot_armed: confirming,
        })
    }

    /// The detail of the docked station the player does not own.
    fn docked_view(&self, confirming: bool) -> Option<DockedView> {
        let (station, _) = self.docked()?;
        let (name, _, market) = self.facts.get(station).ok()?;
        let name = name.map_or_else(|| "Station".to_string(), ToString::to_string);
        let now = self.now();
        let relation = match (market, self.relations.as_deref()) {
            (Some(market), Some(relations)) => {
                Some(civilization_relation(relations, &market.civilization, now).table)
            }
            _ => None,
        };
        let player_cr = self.player_cr();
        let sale = self.sale.docked();
        let (price_cr, buy, short) = match &sale {
            Some(docked) => match docked.sale {
                StationSaleType::ForSale => {
                    let refusal =
                        plan_station_buy(docked.price_cr, Some(docked.sale), player_cr).err();
                    (
                        Some(docked.price_cr),
                        station_gate(refusal.as_ref()),
                        matches!(
                            refusal,
                            Some(StationBuyRefusalType::InsufficientCredits { .. })
                        ),
                    )
                }
                StationSaleType::NotAllied => (
                    Some(docked.price_cr),
                    station_gate(Some(&StationBuyRefusalType::NotAllied)),
                    false,
                ),
                StationSaleType::NotForSale | StationSaleType::Owned => {
                    (None, VerbGate::Hidden, false)
                }
            },
            None => (None, VerbGate::Hidden, false),
        };
        Some(DockedView {
            civilization: market.map_or_else(String::new, |market| market.civilization.name()),
            relation,
            price_cr,
            buy: buy.clone(),
            short,
            confirming: confirming && buy == VerbGate::Ready,
            name,
        })
    }
}
