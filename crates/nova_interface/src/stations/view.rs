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
    items: Option<Res<'w, GameItems>>,
    recipes: Option<Res<'w, GameRecipes>>,
    table: Option<Res<'w, GamePriceTable>>,
    pub(crate) ledgers: Option<Res<'w, StationLedgers>>,
    sectors: Option<Res<'w, FrozenSectors>>,
    clock: Option<Res<'w, WorldClock>>,
    stances: Option<Res<'w, CivilizationStances>>,
    jobs: Option<Res<'w, Jobs>>,
    postings: Option<Res<'w, JobPostings>>,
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
        let now = self
            .clock
            .as_deref()
            .map_or(0.0, |clock| clock.play_seconds);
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
        let (range, player_cr) = match self.player.single() {
            Ok((credits, player_at)) => (
                station.at.map_or_else(String::new, |at| {
                    range_text(
                        Meters::from_engine(at.distance(player_at.translation()))
                            .0
                            .max(0.0)
                            .round() as u32,
                    )
                }),
                credits.0,
            ),
            Err(_) => (String::new(), 0),
        };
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
        let now = self
            .clock
            .as_deref()
            .map_or(0.0, |clock| clock.play_seconds);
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
            services: services.map_or_else(String::new, |services| {
                services
                    .0
                    .iter()
                    .map(|each| service_word(*each))
                    .collect::<Vec<_>>()
                    .join(", ")
            }),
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
