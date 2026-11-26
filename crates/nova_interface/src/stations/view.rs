//! The Stations pane's list rows and the detail of the picked row, read
//! live or frozen.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::{GeneratedBodyId, Meters};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_ui::{prelude::VerbGate, theme::UiColorType};
use nova_world::prelude::FrozenSectors;
use nova_world_base::prelude::{standing, StationLedger, StationLedgers};

use crate::{
    deals::{station_gate, StationDock, StationSale},
    jobs::range_text,
    ships::{ShipJobType, ShipRow, ShipRowKindType, ShipsReads},
};

/// What a list row stands for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StationPickType {
    /// The station the player ship is docked at, not owned.
    Docked,
    /// A station the player owns, docked at it or not.
    Owned(GeneratedBodyId),
    /// A station the player's chart holds that is neither docked at nor
    /// owned: listed while the Known switch is on.
    Known(GeneratedBodyId),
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

/// The recipe an owned station's line runs, as the Production block shows
/// it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct LineView {
    pub(crate) recipe: RecipeDesignId,
    pub(crate) category: ItemCategoryType,
    /// The hold has every input of a batch.
    pub(crate) running: bool,
}

/// An owned station's detail.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OwnedView {
    pub(crate) id: GeneratedBodyId,
    pub(crate) name: String,
    pub(crate) sector: String,
    /// How far the player ship is from it; empty while frozen.
    pub(crate) range: String,
    pub(crate) docked: bool,
    pub(crate) credits_cr: u32,
    pub(crate) player_cr: u32,
    pub(crate) hold_g: (u64, u64),
    pub(crate) items: usize,
    /// The heaviest stacks, heaviest first.
    pub(crate) heaviest: Vec<StockRow>,
    pub(crate) ships: usize,
    pub(crate) working: usize,
    /// The run fees of its ships on Repeat.
    pub(crate) fees_cr: u64,
    /// The recipes its line can run, by output name.
    pub(crate) recipes: Vec<(RecipeDesignId, String)>,
    pub(crate) line: Option<LineView>,
    /// The jobs its board offers the player while docked there; none
    /// while undocked, as the Jobs pane lists only the docked board.
    pub(crate) jobs: Option<usize>,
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

/// One row of a found station's Prices seen: an item of the stock seen on
/// the last dock there.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PriceSeenRow {
    pub(crate) name: String,
    pub(crate) category: ItemCategoryType,
    /// How many the station held.
    pub(crate) seen: u32,
    /// The ask and bid at that stock. `None` at a station with no market:
    /// a derelict one trades nothing.
    pub(crate) price: Option<ItemPrice>,
}

/// A found station the player is not docked at and does not own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct KnownView {
    pub(crate) name: String,
    /// Empty on a station dead when found: no civilization keeps it.
    pub(crate) civilization: String,
    pub(crate) stance: Option<StanceType>,
    pub(crate) derelict: bool,
    pub(crate) sector: String,
    /// How far the player ship is from it; empty while it is not live.
    pub(crate) range: String,
    /// Its services as seen on the last dock; `None` while never docked.
    pub(crate) services: Option<String>,
    /// The stock seen on the last dock, by item name.
    pub(crate) prices: Vec<PriceSeenRow>,
    /// What the player stored there, as seen on the last dock, by item
    /// name.
    pub(crate) stored: Vec<StockRow>,
}

/// What the detail shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum DetailView {
    /// No row: the player owns nothing and is docked nowhere.
    Empty,
    Owned(Box<OwnedView>),
    Docked(Box<DockedView>),
    Known(Box<KnownView>),
}

/// The heaviest stacks an Inventory summary shows.
const HEAVIEST: usize = 3;

/// Everything the Stations pane reads.
#[derive(SystemParam)]
pub(crate) struct StationsReads<'w, 's> {
    pub(crate) ships: ShipsReads<'w, 's>,
    items: Option<Res<'w, GameItems>>,
    recipes: Option<Res<'w, GameRecipes>>,
    table: Option<Res<'w, GamePriceTable>>,
    pub(crate) ledgers: Option<Res<'w, StationLedgers>>,
    sectors: Option<Res<'w, FrozenSectors>>,
    clock: Option<Res<'w, WorldClock>>,
    stances: Option<Res<'w, CivilizationStances>>,
    jobs: Option<Res<'w, Jobs>>,
    postings: Option<Res<'w, JobPostings>>,
    chart: Option<Res<'w, Chart>>,
    dock: StationDock<'w, 's>,
    sale: StationSale<'w, 's>,
    player: Query<
        'w,
        's,
        (&'static ShipCredits, &'static GlobalTransform),
        With<PlayerSpaceshipMarker>,
    >,
    owned: Query<
        'w,
        's,
        (
            Entity,
            &'static GeneratedBodyId,
            Option<&'static Name>,
            &'static ShipCredits,
            &'static ShipInventory,
            Option<&'static StationAdvancement>,
            &'static GlobalTransform,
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
    live: Query<
        'w,
        's,
        (
            &'static GeneratedBodyId,
            Option<&'static Name>,
            Option<&'static TraderMarket>,
            &'static GlobalTransform,
        ),
        With<StationMarker>,
    >,
}

/// A found station's name, market and place, live or frozen.
struct KnownRead<'a> {
    name: String,
    market: Option<&'a TraderMarket>,
    at: Option<Vec3>,
}

/// An owned station's books, live or frozen.
struct OwnedRead<'a> {
    name: String,
    credits_cr: u32,
    hold: &'a ShipInventory,
    advancement: f32,
    at: Option<Vec3>,
}

/// `Sector x, y, z`.
fn sector_text(id: &GeneratedBodyId) -> String {
    let origin = id.origin;
    format!("Sector {}, {}, {}", origin.x, origin.y, origin.z)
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
        StationServiceType::Roster => "Roster",
    }
}

impl StationsReads<'_, '_> {
    /// The player's balance.
    pub(crate) fn player_cr(&self) -> u32 {
        self.player.single().map_or(0, |(credits, _)| credits.0)
    }

    /// The live or frozen record of the owned station `id`.
    fn owned_station(&self, id: &GeneratedBodyId) -> Option<OwnedRead<'_>> {
        if let Some((_, _, name, credits, hold, advancement, at)) =
            self.owned.iter().find(|(_, station, ..)| *station == id)
        {
            return Some(OwnedRead {
                name: name.map_or_else(|| id.to_string(), ToString::to_string),
                credits_cr: credits.0,
                hold,
                advancement: advancement.map_or(0.0, |advancement| advancement.0),
                at: Some(at.translation()),
            });
        }
        let (body, station) = self.sectors.as_deref()?.station(&id.to_string())?;
        Some(OwnedRead {
            name: body.name().map_or_else(|| id.to_string(), str::to_string),
            credits_cr: station.ship().credits(),
            hold: station.ship().inventory(),
            advancement: station.advancement(),
            at: None,
        })
    }

    /// The docked station: its entity, and its id when the player owns it.
    fn docked(&self) -> Option<(Entity, Option<GeneratedBodyId>)> {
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
    /// one, then, with `known`, every other station the chart holds by
    /// name.
    pub(crate) fn rows(&self, known: bool) -> Vec<StationRowView> {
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
        if known {
            let docked_at = self.dock.station().and_then(|station| {
                self.facts
                    .get(station)
                    .ok()
                    .and_then(|(_, id, ..)| id.cloned())
            });
            let mut found: Vec<StationRowView> = self
                .chart
                .as_deref()
                .into_iter()
                .flat_map(Chart::stations)
                .filter(|station| docked_at.as_ref() != Some(&station.id))
                .filter(|station| {
                    !rows
                        .iter()
                        .any(|row| row.pick == StationPickType::Owned(station.id.clone()))
                })
                .map(|station| self.known_row(station))
                .collect();
            found.sort_by(|a, b| a.name.cmp(&b.name));
            rows.extend(found);
        }
        rows
    }

    /// The play time now, or zero before a world clock runs.
    fn now(&self) -> f64 {
        self.clock
            .as_deref()
            .map_or(0.0, |clock| clock.play_seconds)
    }

    /// How far the player ship is from `at`, or empty while either is not
    /// live.
    fn range_from_player(&self, at: Option<Vec3>) -> String {
        match (at, self.player.single()) {
            (Some(at), Ok((_, player_at))) => range_text(
                Meters::from_engine(at.distance(player_at.translation()))
                    .0
                    .max(0.0)
                    .round() as u32,
            ),
            _ => String::new(),
        }
    }

    /// The found station's name, market and place: its name as last seen
    /// docked, else as its live or frozen body names it, else its chart
    /// code.
    fn known_station<'a>(&'a self, station: &ChartStation) -> KnownRead<'a> {
        let live = self.live.iter().find(|(id, ..)| **id == station.id);
        let frozen = self
            .sectors
            .as_deref()
            .and_then(|sectors| sectors.station(&station.id.to_string()));
        let name = station
            .summary
            .as_ref()
            .map(|summary| summary.name.clone())
            .or_else(|| live.and_then(|(_, name, ..)| name.map(ToString::to_string)))
            .or_else(|| frozen.and_then(|(body, _)| body.name().map(str::to_string)))
            .or_else(|| {
                self.chart
                    .as_deref()
                    .and_then(|chart| chart.station_code(&station.id))
            })
            .unwrap_or_else(|| station.id.to_string());
        KnownRead {
            name,
            market: live
                .and_then(|(_, _, market, _)| market)
                .or_else(|| frozen.and_then(|(_, frozen)| frozen.ship().market())),
            at: live.map(|(.., at)| at.translation()),
        }
    }

    /// The found station's standing with the player, while a civilization
    /// keeps it.
    fn known_stance(&self, station: &ChartStation) -> Option<StanceType> {
        let civilization = station.civilization.as_ref()?;
        Some(standing(self.stances.as_deref()?, civilization, self.now()).table)
    }

    /// The list row of the found station `station`: its civilization, its
    /// standing and its range while live.
    fn known_row(&self, station: &ChartStation) -> StationRowView {
        let read = self.known_station(station);
        let mut line = Vec::new();
        match &station.civilization {
            Some(civilization) => {
                line.push(vec![(civilization.name(), UiColorType::TextSecondary)]);
            }
            None if station.derelict => {
                line.push(vec![("Derelict".to_string(), UiColorType::TextSecondary)]);
            }
            None => {}
        }
        if let Some(stance) = self.known_stance(station) {
            let (word, tone) = stance_tag(stance);
            line.push(vec![(word.to_string(), tone)]);
        }
        let range = self.range_from_player(read.at);
        if !range.is_empty() {
            line.push(vec![(range, UiColorType::TextBody)]);
        }
        StationRowView {
            pick: StationPickType::Known(station.id.clone()),
            name: read.name,
            docked: false,
            line,
        }
    }

    /// The detail of the found station `id`: what the chart holds of it,
    /// with the prices of the stock seen on the last dock.
    fn known_view(&self, id: &GeneratedBodyId) -> Option<KnownView> {
        let station = self.chart.as_deref()?.station(id)?;
        let read = self.known_station(station);
        let items = self.items.as_deref();
        let table = self.table.as_deref();
        let summary = station.summary.as_ref();
        let mut prices: Vec<PriceSeenRow> = summary
            .into_iter()
            .flat_map(|summary| summary.stock.iter())
            .filter_map(|(item, count)| {
                let design = items?.get(item)?;
                Some(PriceSeenRow {
                    name: design.name.clone(),
                    category: design.category,
                    seen: *count,
                    price: match (read.market, table) {
                        (Some(market), Some(table)) => Some(
                            nova_gameplay::prelude::price(&table.0, design, market, *count).price,
                        ),
                        _ => None,
                    },
                })
            })
            .collect();
        prices.sort_by(|a, b| a.name.cmp(&b.name));
        let mut stored: Vec<StockRow> = summary
            .into_iter()
            .flat_map(|summary| summary.stored.iter())
            .filter_map(|(item, count)| {
                let design = items?.get(item)?;
                Some(StockRow {
                    name: design.name.clone(),
                    category: design.category,
                    count: *count,
                    grams: u64::from(design.mass_g) * u64::from(*count),
                })
            })
            .collect();
        stored.sort_by(|a, b| a.name.cmp(&b.name));
        Some(KnownView {
            civilization: station
                .civilization
                .map_or_else(String::new, CivilizationId::name),
            stance: self.known_stance(station),
            derelict: station.derelict,
            sector: sector_text(id),
            range: self.range_from_player(read.at),
            services: summary.map(|summary| services_text(&summary.services)),
            prices,
            stored,
            name: read.name,
        })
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
            Some(StationPickType::Known(id)) => self
                .known_view(id)
                .map_or(DetailView::Empty, |view| DetailView::Known(Box::new(view))),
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
        let label = |item: &ItemDesignId| {
            items
                .get(item)
                .map_or_else(|| item.to_string(), |design| design.name.clone())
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
        let item_count = heaviest.len();
        heaviest.sort_by(|a, b| b.grams.cmp(&a.grams).then_with(|| a.name.cmp(&b.name)));
        heaviest.truncate(HEAVIEST);
        let workers = self.workers(ships, id);
        let mut recipes: Vec<(RecipeDesignId, String)> = self
            .recipes
            .as_deref()
            .into_iter()
            .flat_map(GameRecipes::iter)
            .filter(|recipe| recipe.site.runs_at(Some(station.advancement)))
            .map(|recipe| (recipe.id.clone(), label(recipe.output_item())))
            .collect();
        recipes.sort_by(|a, b| a.1.cmp(&b.1));
        let line = ledger
            .make
            .as_ref()
            .and_then(|id| self.recipes.as_deref()?.get(id))
            .map(|recipe| LineView {
                recipe: recipe.id.clone(),
                category: items
                    .get(recipe.output_item())
                    .map_or(ItemCategoryType::Raw, |design| design.category),
                running: recipe
                    .inputs
                    .iter()
                    .all(|(item, count)| station.hold.count(item) >= *count),
            });
        let range = self.range_from_player(station.at);
        let player_cr = self.player_cr();
        let docked = self
            .docked()
            .filter(|(_, owned)| owned.as_ref() == Some(id))
            .map(|(station, _)| station);
        let jobs = docked.map(|station| {
            self.open_jobs(self.facts.get(station).ok().and_then(|(.., board)| board))
        });
        Some(OwnedView {
            id: id.clone(),
            name: station.name,
            sector: sector_text(id),
            range,
            docked: docked.is_some(),
            credits_cr: station.credits_cr,
            player_cr,
            hold_g: (
                u64::from(station.hold.used_g(items)),
                u64::from(station.hold.capacity_g()),
            ),
            items: item_count,
            heaviest,
            ships: workers.len(),
            working: workers.iter().filter(|row| Self::at_work(row)).count(),
            fees_cr: workers
                .iter()
                .filter(|row| row.repeat == Some(true) && row.job != ShipJobType::Idle)
                .filter_map(|row| row.fee.map(|(fee, _)| fee))
                .sum(),
            recipes,
            line,
            jobs,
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
