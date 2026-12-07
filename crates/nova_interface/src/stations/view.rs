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
use nova_world_base::prelude::{standing, StationLedger, StationLedgers};

use crate::{
    deals::{station_gate, StationDock, StationSale},
    production::{slot_rows, SlotRow, StationSlots},
    research::{station_research, NodeRow},
    ships::{ShipJobType, ShipRow, ShipRowKindType, ShipsReads},
};

/// What a list row stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StationPickType {
    /// The station the player ship is docked at, not owned.
    Docked,
    /// A station the player owns, docked at it or not.
    Owned(GeneratedBodyId),
}

/// One list row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StationRowView {
    pub(crate) pick: StationPickType,
    pub(crate) name: String,
    pub(crate) docked: bool,
    /// The second line: groups of `(text, tone)` spans.
    pub(crate) line: Vec<Vec<(String, UiColorType)>>,
}

/// The Totals block under the list.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TotalsView {
    pub(crate) stations: usize,
    pub(crate) working: usize,
    pub(crate) ships: usize,
    pub(crate) credits_cr: u64,
}

/// One item of an owned station's Inventory summary.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StockRow {
    pub(crate) name: String,
    pub(crate) category: ItemCategoryType,
    pub(crate) count: u32,
    pub(crate) grams: u64,
}

/// An owned station's Research section: its tier and its queue. The work
/// times move every frame, so they are written in place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HubResearchView {
    /// The station's own tier: the player's research never moves it.
    pub(crate) tier: CraftTierType,
    /// The player's queued nodes, head first, while the station is the
    /// research site; else empty.
    pub(crate) queued: Vec<NodeRow>,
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
    /// The price of its next slot; `None` once it does not fit in a `u32`
    /// of credits.
    pub(crate) next_slot_cr: Option<u32>,
    /// Its research; none before the tree loads.
    pub(crate) research: Option<HubResearchView>,
}

/// The docked station the player does not own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct DockedView {
    pub(crate) name: String,
    pub(crate) civilization: String,
    pub(crate) stance: Option<StanceType>,
    pub(crate) services: String,
    /// The price while a civilization sells it.
    pub(crate) price_cr: Option<u64>,
    pub(crate) buy: VerbGate,
    pub(crate) short: bool,
    pub(crate) confirming: bool,
    pub(crate) stock_g: u64,
    pub(crate) player_cr: u32,
    pub(crate) market: usize,
    pub(crate) jobs: usize,
    pub(crate) for_hire: usize,
    pub(crate) yours: usize,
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
    stances: Option<Res<'w, CivilizationStances>>,
    jobs: Option<Res<'w, Jobs>>,
    postings: Option<Res<'w, JobPostings>>,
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
            Option<&'static StationServices>,
            &'static ShipInventory,
            Option<&'static JobBoard>,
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

/// A standing's word and tone, as the Map's Standing block tones it.
pub(crate) const fn stance_tag(stance: StanceType) -> (&'static str, UiColorType) {
    match stance {
        StanceType::Ally => ("Ally", UiColorType::Info),
        StanceType::Neutral => ("Neutral", UiColorType::TextSecondary),
        StanceType::Enemy => ("Enemy", UiColorType::Danger),
    }
}

/// Services as the detail lists them: `Trade, Refit, Jobs`.
fn services_text(services: &[StationServiceType]) -> String {
    services
        .iter()
        .map(|each| service_word(*each))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A station service's word.
fn service_word(service: StationServiceType) -> &'static str {
    match service {
        StationServiceType::Rebuild => "Rebuild",
        StationServiceType::Refit => "Refit",
        StationServiceType::Trade => "Trade",
        StationServiceType::Storage => "Storage",
        StationServiceType::Craft => "Craft",
        StationServiceType::Jobs => "Jobs",
        StationServiceType::Roster => "Ships",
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

    /// The player's nodes held, done or granted, of the tree's nodes; none
    /// before the tree loads or in a rig with no station ledger.
    pub(crate) fn research_done(&self) -> Option<(usize, usize)> {
        let tree = self.research.as_deref()?;
        let player = self.player_research.as_deref()?;
        Some((player.held().len(), tree.iter().count()))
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

    /// The jobs `board` offers the player: posted now, not held, completed
    /// or dropped.
    fn open_jobs(&self, board: Option<&JobBoard>) -> usize {
        let now = self.now();
        match (
            board,
            self.jobs.as_deref(),
            self.postings.as_deref(),
            self.table.as_deref(),
        ) {
            (Some(board), Some(jobs), Some(postings), Some(table)) => board
                .0
                .iter()
                .filter(|job| {
                    !jobs.holds(&job.id) && !jobs.is_completed(&job.id) && !jobs.is_dropped(&job.id)
                })
                .filter(|job| postings.offers(&job.id, table.0.jobs, now))
                .count(),
            _ => 0,
        }
    }

    /// The owned station `id`'s rows on the Ships table: its workers.
    fn workers<'r>(&self, rows: &'r [ShipRow], id: &GeneratedBodyId) -> Vec<&'r ShipRow> {
        rows.iter()
            .filter(
                |row| matches!(&row.kind, ShipRowKindType::Worker { station, .. } if station == id),
            )
            .collect()
    }

    /// Whether a ship row's ship is out on its work.
    fn at_work(row: &ShipRow) -> bool {
        !matches!(row.state, "Docked" | "Waiting" | "Gone")
    }

    /// Whether a station's balance is short of a fee its books owe.
    fn short(ledger: &StationLedger, credits_cr: u32) -> bool {
        ledger
            .workers
            .values()
            .any(|record| record.repeat && (record.short || credits_cr < record.fee_cr))
    }

    /// The list rows, in order: the docked station, then every other owned
    /// one.
    pub(crate) fn rows(&self) -> Vec<StationRowView> {
        let mut rows = Vec::new();
        let docked = self.docked();
        if let Some((station, None)) = &docked {
            if let Ok((name, _, market, services, ..)) = self.facts.get(*station) {
                let mut line = Vec::new();
                if let Some(market) = market {
                    line.push(vec![(
                        market.civilization.name(),
                        UiColorType::TextSecondary,
                    )]);
                }
                if let Some(services) = services {
                    let words: Vec<&str> =
                        services.0.iter().map(|each| service_word(*each)).collect();
                    line.push(vec![(words.join(" "), UiColorType::TextSecondary)]);
                }
                rows.push(StationRowView {
                    pick: StationPickType::Docked,
                    name: name.map_or_else(|| "Station".to_string(), ToString::to_string),
                    docked: true,
                    line,
                });
            }
        }
        let docked_id = docked.and_then(|(_, id)| id);
        let mut owned: Vec<StationRowView> = Vec::new();
        for (id, ledger) in self
            .ledgers
            .as_deref()
            .into_iter()
            .flat_map(StationLedgers::iter)
        {
            let Some(station) = self.owned_station(id) else {
                continue;
            };
            let count = ledger.workers.len();
            let fill = self.items.as_deref().map_or(0, |items| {
                let capacity = u64::from(station.hold.capacity_g()).max(1);
                u64::from(station.hold.used_g(items)) * 100 / capacity
            });
            let credits_tone = if Self::short(ledger, station.credits_cr) {
                UiColorType::Danger
            } else {
                UiColorType::TextBody
            };
            let word_tone = if credits_tone == UiColorType::Danger {
                UiColorType::Danger
            } else {
                UiColorType::TextSecondary
            };
            let row = StationRowView {
                pick: StationPickType::Owned(id.clone()),
                name: station.name,
                docked: docked_id.as_ref() == Some(id),
                line: vec![
                    vec![
                        (count.to_string(), UiColorType::TextBody),
                        (
                            if count == 1 { " ship" } else { " ships" }.to_string(),
                            UiColorType::TextSecondary,
                        ),
                    ],
                    vec![
                        ("hold ".to_string(), UiColorType::TextSecondary),
                        (format!("{fill}%"), UiColorType::TextBody),
                    ],
                    vec![
                        (cr_digits(u64::from(station.credits_cr)), credits_tone),
                        (" cr".to_string(), word_tone),
                    ],
                ],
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

    /// The Totals block: owned stations, their ships at work and their
    /// credits.
    pub(crate) fn totals(&self, ships: &[ShipRow]) -> TotalsView {
        let mut totals = TotalsView::default();
        for (id, _) in self
            .ledgers
            .as_deref()
            .into_iter()
            .flat_map(StationLedgers::iter)
        {
            let Some(station) = self.owned_station(id) else {
                continue;
            };
            totals.stations += 1;
            totals.credits_cr += u64::from(station.credits_cr);
            let workers = self.workers(ships, id);
            totals.ships += workers.len();
            totals.working += workers.iter().filter(|row| Self::at_work(row)).count();
        }
        totals
    }

    /// The detail of `pick`.
    pub(crate) fn detail(
        &self,
        pick: Option<&StationPickType>,
        ships: &[ShipRow],
        confirming: bool,
    ) -> DetailView {
        match pick {
            None => DetailView::Empty,
            Some(StationPickType::Docked) => self
                .docked_view(ships, confirming)
                .map_or(DetailView::Empty, |view| DetailView::Docked(Box::new(view))),
            Some(StationPickType::Owned(id)) => self
                .owned_view(id, ships)
                .map_or(DetailView::Empty, |view| DetailView::Owned(Box::new(view))),
        }
    }

    /// The detail of the owned station `id`.
    fn owned_view(&self, id: &GeneratedBodyId, ships: &[ShipRow]) -> Option<OwnedView> {
        let items = self.items.as_deref()?;
        let station = self.owned_station(id)?;
        let unopened;
        let ledger = match self.ledgers.as_deref().and_then(|ledgers| ledgers.get(id)) {
            Some(ledger) => ledger,
            None => {
                unopened = StationLedger::open(0.0, Default::default());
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
        let research = self
            .research
            .as_deref()
            .zip(self.player_research.as_deref())
            .map(|(tree, player)| {
                let view = station_research(
                    (tree, items),
                    (id, station.name.clone()),
                    (station.research, station.advancement, station.hold),
                    player,
                );
                let site = player.site.as_ref() == Some(id);
                HubResearchView {
                    tier: view.tier,
                    queued: if site {
                        view.queued().cloned().collect()
                    } else {
                        Vec::new()
                    },
                }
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
        let next_slot_cr = self
            .table
            .as_deref()
            .and_then(|table| table.0.stations.next_slot_price_cr(ledger.slots.len()));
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
            next_slot_cr,
            research,
        })
    }

    /// The detail of the docked station the player does not own.
    fn docked_view(&self, ships: &[ShipRow], confirming: bool) -> Option<DockedView> {
        let (station, _) = self.docked()?;
        let (name, _, market, services, stock, board) = self.facts.get(station).ok()?;
        let name = name.map_or_else(|| "Station".to_string(), ToString::to_string);
        let now = self.now();
        let stance = match (market, self.stances.as_deref()) {
            (Some(market), Some(stances)) => {
                Some(standing(stances, &market.civilization, now).table)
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
        let jobs = self.open_jobs(board);
        let yours = ships
            .iter()
            .filter(|row| {
                row.job == ShipJobType::Fleet && row.place == name && row.range.is_empty()
            })
            .count();
        Some(DockedView {
            civilization: market.map_or_else(String::new, |market| market.civilization.name()),
            stance,
            services: services.map_or_else(String::new, |services| services_text(&services.0)),
            price_cr,
            buy: buy.clone(),
            short,
            confirming: confirming && buy == VerbGate::Ready,
            stock_g: self
                .items
                .as_deref()
                .map_or(0, |items| u64::from(stock.used_g(items))),
            player_cr,
            market: stock.stacks().count(),
            jobs,
            for_hire: ships.iter().filter(|row| row.job.is_offer()).count(),
            yours,
            name,
        })
    }
}
