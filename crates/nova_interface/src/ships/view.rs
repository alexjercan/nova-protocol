//! The Ships pane's rows: every ship the player owns or hires, read live or
//! frozen, and the docked station's offers, with the filter and the pick
//! over them.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_events::prelude::{GeneratedBodyId, Meters};
use nova_gameplay::prelude::*;
use nova_scenario::prelude::{FrozenShip, ShipDesignSource, SwitchTargets};
use nova_ship::prelude::*;
use nova_ui::{
    prelude::{StateChipType, TableSort, VerbGate},
    theme::UiColorType,
};
use nova_world::prelude::{FrozenBodyType, FrozenSectors};
use nova_world_base::prelude::{
    FleetOrderCommand, FleetOrderType, HullRenameTargetType, StationLedger, StationLedgerCommand,
    StationLedgers, StationSites, FLEET_DOCK_KEY, FLEET_HOLD_KEY,
};

use super::targets::{targets_view, TargetsView};
use crate::{
    deals::{
        deal_gate, held_sides, hull_length_text, plan_worker_offer, FleetQuery, WorkerQuery,
        ALLIES_ONLY_TAG,
    },
    hull::StationSite,
    inventory::category_color,
    jobs::range_text,
};

/// What a Ships row stands for, kept across rebuilds so the pick holds.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ShipKeyType {
    /// A live ship root: a fleet ship, a live station worker, a parked hull
    /// or an offer.
    Ship(Entity),
    /// A station worker frozen with its sector, by its generated id.
    Body(GeneratedBodyId),
    /// An owned hull parked at a frozen station: the station's name and the
    /// hull's.
    Parked {
        /// The station's name.
        station: String,
        /// The hull's name.
        name: String,
    },
}

/// The Job filter of the Ships table.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ShipJobFilterType {
    /// Every ship the player owns or hires, then the docked station's offers.
    #[default]
    All,
    /// Station ships on a Mine run.
    Mine,
    /// Station ships on a Trade run.
    Trade,
    /// Station ships on a Patrol run.
    Patrol,
    /// Station ships on no run.
    Idle,
    /// The player's fleet.
    Fleet,
    /// Only the docked station's ships for hire.
    ForHire,
}

impl ShipJobFilterType {
    /// Every filter, in segment order, with its label.
    pub const ALL: [(Self, &'static str); 7] = [
        (Self::All, "All"),
        (Self::Mine, "Mine"),
        (Self::Trade, "Trade"),
        (Self::Patrol, "Patrol"),
        (Self::Idle, "Idle"),
        (Self::Fleet, "Fleet"),
        (Self::ForHire, "For hire"),
    ];
}

/// What a row's ship does, as the Job column reads it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ShipJobType {
    Mine,
    Trade,
    Patrol,
    Idle,
    Fleet,
    ForHire,
    /// No job: the ship the player controls off the books, or an owned hull
    /// parked at a station.
    None,
}

impl ShipJobType {
    /// The Job column's word.
    pub(crate) fn word(self) -> &'static str {
        match self {
            Self::Mine => "Mine",
            Self::Trade => "Trade",
            Self::Patrol => "Patrol",
            Self::Idle => "Idle",
            Self::Fleet => "Fleet",
            Self::ForHire => "For hire",
            Self::None => "None",
        }
    }

    /// The job of a station run.
    pub(crate) fn of_run(run: &WorkerRunType) -> Self {
        match run {
            WorkerRunType::Mine { .. } => Self::Mine,
            WorkerRunType::Trade => Self::Trade,
            WorkerRunType::Patrol => Self::Patrol,
            WorkerRunType::Idle => Self::Idle,
        }
    }

    /// An offer of the docked station, not a ship the player has.
    pub(crate) fn is_offer(self) -> bool {
        self == Self::ForHire
    }
}

/// The Station column: the station's name and, for one the player owns, its
/// id. A station's ship names its home, a parked hull the station it is
/// parked at, and an offer the docked station with no id.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StationTag {
    pub(crate) name: String,
    pub(crate) owned: Option<GeneratedBodyId>,
}

/// Where a ship is homed, as the Assignment choice reads it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ShipHomeType {
    /// The player's fleet: it follows the player's ship.
    Follow,
    /// The owned station whose books it is on.
    Station(GeneratedBodyId),
}

/// One option of a ship's Assignment choice.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HomeOption {
    pub(crate) home: ShipHomeType,
    pub(crate) label: String,
    /// The ship can go there now: Follow is off for a station ship frozen
    /// with its sector or while the fleet is full.
    pub(crate) open: bool,
}

/// The Assignment choice: Follow first, then each owned station by name.
/// `follow_open` gates Follow; a station is always open.
pub(crate) fn home_options(
    stations: &[(GeneratedBodyId, String)],
    follow_open: bool,
) -> Vec<HomeOption> {
    let mut by_name = stations.to_vec();
    by_name.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    std::iter::once(HomeOption {
        home: ShipHomeType::Follow,
        label: "Follow".to_string(),
        open: follow_open,
    })
    .chain(by_name.into_iter().map(|(id, name)| HomeOption {
        home: ShipHomeType::Station(id),
        label: name,
        open: true,
    }))
    .collect()
}

/// The Job choice of a station ship: Mine, Trade, Patrol and Idle, each
/// with the run it puts the ship on, `None` while the station cannot run
/// it (Mine with no ore-bearing rock in reach). Idle is always open.
pub(crate) fn job_choices(
    mine: Option<WorkerRunType>,
    trade: Option<WorkerRunType>,
    patrol: Option<WorkerRunType>,
) -> Vec<(ShipJobType, Option<WorkerRunType>)> {
    vec![
        (ShipJobType::Mine, mine),
        (ShipJobType::Trade, trade),
        (ShipJobType::Patrol, patrol),
        (ShipJobType::Idle, Some(WorkerRunType::Idle)),
    ]
}

/// One option of a station miner's Ore select.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OreOption {
    /// `Nearest`, or the ore's item name.
    pub(crate) label: String,
    /// The ore's item category, for its glyph, and the tone that tells the
    /// ore from the others ([`ore_color`]); `None` for Nearest.
    pub(crate) icon: Option<(ItemCategoryType, UiColorType)>,
    /// The ore the option picks.
    pub(crate) ore: MineOreType,
    /// A rock of the ore stands in reach of the station, so the pick can
    /// change the miner's target ([`StationLedgerCommand::Ore`]).
    pub(crate) open: bool,
}

/// The tone the icon of item `id` of `category` takes where one ore stands
/// beside another, as on a miner's Ore select. Every ore shares the Raw
/// category glyph and no item carries art of its own, so each rock ore
/// takes the theme colour nearest the look of the rock that yields it
/// (`asteroid_kind_look`): stone the warm amber, metal the bright text, ice
/// the pale cyan, carbon the dim text. Any other item takes its category's
/// tone ([`category_color`]).
pub(crate) fn ore_color(id: &ItemDesignId, category: ItemCategoryType) -> UiColorType {
    let role = ItemRoleType::ALL
        .into_iter()
        .find(|role| role.id() == id.as_str());
    match role {
        Some(ItemRoleType::StoneOre) => UiColorType::AccentDark,
        Some(ItemRoleType::IronOre) => UiColorType::Text,
        Some(ItemRoleType::WaterIce) => UiColorType::Nav,
        Some(ItemRoleType::CarbonOre) => UiColorType::TextSecondary,
        _ => category_color(category),
    }
}

/// The Ore select of a station miner: its options and the one it cuts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct OreChoice {
    pub(crate) options: Vec<OreOption>,
    /// The index of the option the miner cuts.
    pub(crate) chosen: usize,
}

/// An ore of the Ore select: its id, item name and category, and whether a
/// rock of it stands in reach.
pub(crate) type OreEntry = (ItemDesignId, String, ItemCategoryType, bool);

/// The Ore choice of a miner that keeps `current`: Nearest, open while any
/// rock stands in reach, first, then each ore of `ores` by item name,
/// `current` picked.
pub(crate) fn ore_choice(
    nearest: bool,
    mut ores: Vec<OreEntry>,
    current: &MineOreType,
) -> OreChoice {
    ores.sort_by(|a, b| a.1.cmp(&b.1).then_with(|| a.0.cmp(&b.0)));
    let options: Vec<OreOption> = std::iter::once(OreOption {
        label: "Nearest".to_string(),
        icon: None,
        ore: MineOreType::Nearest,
        open: nearest,
    })
    .chain(
        ores.into_iter()
            .map(|(id, label, category, open)| OreOption {
                label,
                icon: Some((category, ore_color(&id, category))),
                ore: MineOreType::Ore(id),
                open,
            }),
    )
    .collect();
    let chosen = options
        .iter()
        .position(|option| option.ore == *current)
        .unwrap_or(0);
    OreChoice { options, chosen }
}

/// What picking `home` on a row's Assignment asks for.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum AssignmentCommandType {
    /// A change of books: Release to the fleet, Move to another station or
    /// Assign a fleet ship to one.
    Ledger(StationLedgerCommand),
    /// A fleet ship on Hold or Dock follows again.
    Fleet(FleetOrderCommand),
}

/// The command picking `home` raises for the ship of `kind`: a station
/// ship Releases to Follow or Moves to another station; a fleet ship
/// Assigns to a station, or follows again from a Hold or Dock. `None` for
/// the home it has and for a row with no Assignment.
pub(crate) fn assignment_command(
    kind: &ShipRowKindType,
    home: &ShipHomeType,
) -> Option<AssignmentCommandType> {
    match (kind, home) {
        (
            ShipRowKindType::Worker {
                station, worker, ..
            },
            ShipHomeType::Follow,
        ) => Some(AssignmentCommandType::Ledger(
            StationLedgerCommand::Release {
                station: station.clone(),
                worker: worker.clone(),
            },
        )),
        (
            ShipRowKindType::Worker {
                station, worker, ..
            },
            ShipHomeType::Station(to),
        ) => (to != station).then(|| {
            AssignmentCommandType::Ledger(StationLedgerCommand::Move {
                station: station.clone(),
                worker: worker.clone(),
                to: to.clone(),
            })
        }),
        (ShipRowKindType::Fleet { ship, order, .. }, ShipHomeType::Follow) => (*order
            != FleetOrderType::Follow)
            .then_some(AssignmentCommandType::Fleet(FleetOrderCommand {
                ship: *ship,
                order: FleetOrderType::Follow,
            })),
        (ShipRowKindType::Fleet { ship, .. }, ShipHomeType::Station(to)) => Some(
            AssignmentCommandType::Ledger(StationLedgerCommand::Assign {
                station: to.clone(),
                ship: *ship,
            }),
        ),
        _ => None,
    }
}

/// A hired escort's shift.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct HireRead {
    /// The station it works for.
    pub(crate) from: String,
    /// What is left of the paid shift.
    pub(crate) left: String,
    pub(crate) fee_cr: u32,
    pub(crate) repeat: bool,
}

/// What a row's detail shows and its verbs raise.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ShipRowKindType {
    /// A ship on an owned station's books, the player's own or hired.
    Worker {
        station: GeneratedBodyId,
        worker: GeneratedBodyId,
        repeat: bool,
        /// Its hire while it works for the station under a contract.
        hire: Option<HireRead>,
        /// The Assignment choice ([`home_options`]): its station picked,
        /// Follow off while it is frozen with its sector or the player's
        /// fleet is full.
        homes: Vec<HomeOption>,
        /// The Job choice ([`job_choices`]) its station can run.
        jobs: Vec<(ShipJobType, Option<WorkerRunType>)>,
        /// Its Ore choice ([`ore_choice`]) of the ore its books keep, while
        /// its job is Mine.
        ores: Option<OreChoice>,
        /// Its station's Trade targets, while it flies a Trade run.
        targets: Option<TargetsView>,
        /// Its live root, if any, and whether Switch shows
        /// ([`SwitchTargets`]).
        hull: Option<Entity>,
        switch: VerbGate,
    },
    /// A ship in the player's fleet, own or hired.
    Fleet {
        ship: Entity,
        order: FleetOrderType,
        hire: Option<HireRead>,
        /// The live owned stations it can dock at.
        docks: Vec<(GeneratedBodyId, String)>,
        /// The Assignment choice ([`home_options`]): Follow picked, each
        /// owned station to home it at.
        homes: Vec<HomeOption>,
        /// Shown while the player may switch to it ([`SwitchTargets`]).
        switch: VerbGate,
    },
    /// An owned hull parked at a station: its live root, if any, the hull
    /// Rename names, and whether Switch shows ([`SwitchTargets`]).
    Parked {
        hull: Option<Entity>,
        rename: Option<HullRenameTargetType>,
        switch: VerbGate,
    },
    /// A worker the docked station offers for hire.
    Hire {
        worker: Entity,
        fee_cr: u32,
        shift: String,
        run: ShipJobType,
        hire: VerbGate,
        /// The balance is short of the shift fee.
        short: bool,
    },
}

/// A hull as a row reads it: its class, the name of the look its skin
/// wears (`Civilian`, `Industrial`), and its length (`38 m`). Each is
/// empty when its data is not on hand.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct HullText {
    pub(crate) class: String,
    pub(crate) length: String,
}

impl HullText {
    /// `Civilian, 38 m`, or whichever part is known.
    pub(crate) fn full(&self) -> String {
        [self.class.as_str(), self.length.as_str()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(", ")
    }
}

/// One row of the Ships table.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShipRow {
    pub(crate) key: ShipKeyType,
    pub(crate) name: String,
    /// The hull's class and length, for the line over Info's Hull view.
    pub(crate) hull: HullText,
    pub(crate) station: Option<StationTag>,
    pub(crate) job: ShipJobType,
    pub(crate) hired: bool,
    pub(crate) state: &'static str,
    pub(crate) chip: StateChipType,
    /// Where it is: a place's name and how far from it, empty when at it.
    pub(crate) place: String,
    pub(crate) range: String,
    /// How far the live ship is from the player's ship; empty for a frozen
    /// one, the player's own, or with no player ship.
    pub(crate) from_you: String,
    pub(crate) cargo_g: u64,
    pub(crate) capacity_g: u64,
    /// Its hull's health over its built maximum; `None` while frozen.
    pub(crate) condition: Option<f32>,
    /// The Fee column: credits and whether the payer is short of them.
    pub(crate) fee: Option<(u64, bool)>,
    pub(crate) repeat: Option<bool>,
    pub(crate) kind: ShipRowKindType,
}

/// The filter over the rows.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShipFilter {
    pub(crate) job: ShipJobFilterType,
    pub(crate) station: Option<GeneratedBodyId>,
    pub(crate) state: Option<String>,
}

impl ShipRow {
    /// The live root Info shows; `None` for a ship frozen with its sector or
    /// a hull parked at a frozen station.
    pub(crate) fn live_hull(&self) -> Option<Entity> {
        match &self.kind {
            ShipRowKindType::Worker { hull, .. } | ShipRowKindType::Parked { hull, .. } => *hull,
            ShipRowKindType::Fleet { ship, .. } => Some(*ship),
            ShipRowKindType::Hire { worker, .. } => Some(*worker),
        }
    }

    /// The ship the player controls.
    pub(crate) fn controlled(&self) -> bool {
        self.state == PLAYER_STATE
    }

    /// An offer whose deals the station keeps for its allies.
    pub(crate) fn allies_only(&self) -> bool {
        matches!(
            &self.kind,
            ShipRowKindType::Hire {
                hire: VerbGate::Tagged(ALLIES_ONLY_TAG),
                ..
            }
        )
    }
}

impl ShipFilter {
    /// Whether `row` shows under the filter. The docked station's offers show
    /// under All and For hire only, and under no Station or State pick.
    pub(crate) fn shows(&self, row: &ShipRow) -> bool {
        let job = match self.job {
            ShipJobFilterType::All => true,
            ShipJobFilterType::Mine => row.job == ShipJobType::Mine,
            ShipJobFilterType::Trade => row.job == ShipJobType::Trade,
            ShipJobFilterType::Patrol => row.job == ShipJobType::Patrol,
            ShipJobFilterType::Idle => row.job == ShipJobType::Idle,
            ShipJobFilterType::Fleet => row.job == ShipJobType::Fleet,
            ShipJobFilterType::ForHire => row.job.is_offer(),
        };
        let station = self.station.as_ref().is_none_or(|id| {
            row.station
                .as_ref()
                .and_then(|tag| tag.owned.as_ref())
                .is_some_and(|owned| owned == id)
        });
        let state = self.state.as_ref().is_none_or(|word| row.state == word);
        job && station && state
    }
}

/// The rows the table shows, in order: the player's ships under `filter` by
/// `sort`, then the offers that show, by name.
pub(crate) fn shown_rows<'a>(
    rows: &'a [ShipRow],
    filter: &ShipFilter,
    sort: Option<TableSort>,
) -> Vec<&'a ShipRow> {
    let (offers, own): (Vec<&ShipRow>, Vec<&ShipRow>) = rows
        .iter()
        .filter(|row| filter.shows(row))
        .partition(|row| row.job.is_offer());
    let own = match sort {
        Some(sort) => {
            let keys: Vec<(u64, String)> =
                own.iter().map(|row| sort_key(row, sort.column)).collect();
            sort.order(&keys).into_iter().map(|at| own[at]).collect()
        }
        None => own,
    };
    let mut offers = offers;
    offers.sort_by(|a, b| a.name.cmp(&b.name));
    own.into_iter().chain(offers).collect()
}

/// The row picked among `shown`: `picked` while it shows, else the first.
pub(crate) fn picked_row(shown: &[&ShipRow], picked: Option<&ShipKeyType>) -> Option<ShipKeyType> {
    picked
        .filter(|key| shown.iter().any(|row| row.key == **key))
        .cloned()
        .or_else(|| shown.first().map(|row| row.key.clone()))
}

/// A row's sort key in `column` of [`SHIP_COLUMNS`](super::SHIP_COLUMNS):
/// a figure for a figure column, the text otherwise.
fn sort_key(row: &ShipRow, column: usize) -> (u64, String) {
    match column {
        1 => (
            0,
            row.station
                .as_ref()
                .map_or(String::new(), |tag| tag.name.clone()),
        ),
        2 => (0, row.job.word().to_string()),
        3 => (0, row.state.to_string()),
        4 => (0, format!("{} {}", row.place, row.range)),
        5 => (row.cargo_g, String::new()),
        6 => (
            row.condition.map_or(0, |at| (at * 1000.0) as u64),
            String::new(),
        ),
        7 => (row.fee.map_or(0, |(cr, _)| cr), String::new()),
        _ => (0, row.name.clone()),
    }
}

/// `grams` as a table writes a mass: whole kilograms under a tonne
/// (`420 kg`), tonnes to the tenth from there (`1.2 t`), with the unit.
pub(crate) fn mass_text(grams: u64) -> (String, &'static str) {
    if grams < 1_000_000 {
        ((grams / 1_000).to_string(), "kg")
    } else {
        (tonnes(grams), "t")
    }
}

/// A Cargo cell's figure: the load over the capacity in whole kilograms,
/// `1350/3000`, its unit `kg`.
pub(crate) fn cargo_text(used: u64, capacity: u64) -> String {
    format!("{}/{}", used / 1_000, capacity / 1_000)
}

/// `used` over `capacity` in the capacity's unit: `100`, `/ 400 kg`.
pub(crate) fn mass_pair(used: u64, capacity: u64) -> (String, String) {
    if capacity < 1_000_000 {
        (
            (used / 1_000).to_string(),
            format!("/ {} kg", capacity / 1_000),
        )
    } else {
        (tonnes(used), format!("/ {} t", tonnes(capacity)))
    }
}

/// Grams as tonnes to the tenth, a whole tonne bare: `1.2`, `2`.
pub(crate) fn tonnes(grams: u64) -> String {
    let tenths = (grams + 50_000) / 100_000;
    match tenths % 10 {
        0 => (tenths / 10).to_string(),
        tenth => format!("{}.{tenth}", tenths / 10),
    }
}

/// Play seconds as a shift writes them: `1 h`, `1 h 20 min`, `12 min`, and
/// `0 min` under a minute.
pub(crate) fn shift_text(seconds: f64) -> String {
    let minutes = (seconds.max(0.0) / 60.0).floor() as u64;
    match (minutes / 60, minutes % 60) {
        (0, minutes) => format!("{minutes} min"),
        (hours, 0) => format!("{hours} h"),
        (hours, minutes) => format!("{hours} h {minutes} min"),
    }
}

/// A distance in engine units as the Where column writes it.
fn range_of(engine: f32) -> String {
    range_text(Meters::from_engine(engine).0.max(0.0).round() as u32)
}

/// A fleet ship's state word and chip, read off its helm order.
fn fleet_state(order: Option<&ShipHelmOrder>, docked: bool) -> (&'static str, StateChipType) {
    match order.map(|order| order.key.as_str()) {
        Some(FLEET_HOLD_KEY) => ("Holding", StateChipType::Waiting),
        Some(FLEET_DOCK_KEY) if docked => ("Docked", StateChipType::Off),
        Some(FLEET_DOCK_KEY) => ("Docking", StateChipType::Working),
        _ => ("Following", StateChipType::Nav),
    }
}

/// The state word of the ship the player controls.
pub(crate) const PLAYER_STATE: &str = "PLAYER";

/// A worker state word's chip.
fn worker_chip(state: &str) -> StateChipType {
    match state {
        "Docked" => StateChipType::Off,
        "Waiting" => StateChipType::Waiting,
        "Gone" => StateChipType::Fault,
        _ => StateChipType::Working,
    }
}

/// A live ship root as the rows read it.
type LiveShip<'a> = (
    Entity,
    Option<&'a Name>,
    Option<&'a DockedShip>,
    Option<&'a ShipHelmOrder>,
    Option<&'a ShipInventory>,
    Option<&'a ShipDesignSections>,
    Option<&'a Health>,
    &'a GlobalTransform,
    Option<&'a ShipStyle>,
);

/// The live ship roots the rows read: what a row shows of any ship.
#[derive(SystemParam)]
pub(crate) struct ShipHulls<'w, 's> {
    ships: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static Name>,
            Option<&'static DockedShip>,
            Option<&'static ShipHelmOrder>,
            Option<&'static ShipInventory>,
            Option<&'static ShipDesignSections>,
            Option<&'static Health>,
            &'static GlobalTransform,
            Option<&'static ShipStyle>,
        ),
        (With<SpaceshipRootMarker>, Without<StationMarker>),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
}

impl ShipHulls<'_, '_> {
    fn get(&self, ship: Entity) -> Option<LiveShip<'_>> {
        self.ships.get(ship).ok()
    }

    /// The partner `ship` is docked with through `dock`.
    fn docked_at(&self, ship: Entity, dock: Option<&DockedShip>) -> Option<Entity> {
        let connection = self.connections.get(dock?.connection).ok()?;
        Some(if connection.first_ship == ship {
            connection.second_ship
        } else {
            connection.first_ship
        })
    }
}

/// Everything the rows read.
#[derive(SystemParam)]
pub(crate) struct ShipsReads<'w, 's> {
    items: Option<Res<'w, GameItems>>,
    styles: Option<Res<'w, GameStyles>>,
    table: Option<Res<'w, GamePriceTable>>,
    ledgers: Option<Res<'w, StationLedgers>>,
    sectors: Option<Res<'w, FrozenSectors>>,
    clock: Option<Res<'w, WorldClock>>,
    hulls: ShipHulls<'w, 's>,
    player: Query<'w, 's, (Entity, &'static GlobalTransform), With<PlayerSpaceshipMarker>>,
    fleet: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static HireContract>,
            Option<&'static StationAssignment>,
        ),
        With<PlayerFleetMarker>,
    >,
    workers: Query<
        'w,
        's,
        (Entity, &'static GeneratedBodyId, &'static StationAssignment),
        (Without<StationMarker>, Without<PlayerFleetMarker>),
    >,
    parked: Query<
        'w,
        's,
        (Entity, Option<&'static ParkedHull>),
        (
            With<OwnedShipMarker>,
            Without<PlayerFleetMarker>,
            Without<PlayerSpaceshipMarker>,
            Without<StationAssignment>,
            Without<StationMarker>,
        ),
    >,
    stations: Query<
        'w,
        's,
        (
            Entity,
            Option<&'static GeneratedBodyId>,
            Option<&'static Name>,
            &'static ShipCredits,
            &'static GlobalTransform,
        ),
        With<StationMarker>,
    >,
    station_holds: Query<'w, 's, &'static ShipInventory, With<StationMarker>>,
    offers: OfferReads<'w, 's>,
    pub(crate) switch: SwitchReads<'w, 's>,
    sites: StationSites<'w, 's>,
}

/// What a Switch reads: the rule.
#[derive(SystemParam)]
pub(crate) struct SwitchReads<'w, 's> {
    targets: SwitchTargets<'w, 's>,
}

impl SwitchReads<'_, '_> {
    /// Switch to the hull `target` from the controlled hull `player`: shown
    /// while [`SwitchTargets::plan`] allows it.
    fn hull(&self, player: Entity, target: Entity) -> VerbGate {
        if self.targets.plan(player, target).is_ok() {
            VerbGate::Ready
        } else {
            VerbGate::Hidden
        }
    }
}

/// What the docked station's offers read.
#[derive(SystemParam)]
pub(crate) struct OfferReads<'w, 's> {
    site: StationSite<'w, 's>,
    on_offer: StationWorkersOnOffer<'w, 's>,
    q_workers: WorkerQuery<'w, 's>,
    q_credits: Query<'w, 's, &'static ShipCredits>,
    q_sides: Query<'w, 's, &'static Allegiance>,
    q_fleet: FleetQuery<'w, 's>,
}

impl ShipsReads<'_, '_> {
    /// The name of the live station `station`.
    fn station_name(&self, station: Entity) -> String {
        self.stations
            .get(station)
            .ok()
            .and_then(|(_, _, name, ..)| name)
            .map_or_else(|| "Station".to_string(), ToString::to_string)
    }

    /// The Station tag of the live station `station`: its name, and its id
    /// while the player owns it. `None` when `station` is no station.
    fn live_station_tag(&self, station: Entity) -> Option<StationTag> {
        let (_, id, name, ..) = self.stations.get(station).ok()?;
        Some(StationTag {
            name: name.map_or_else(|| "Station".to_string(), ToString::to_string),
            owned: id.and_then(|id| self.owned_id(&id.to_string())),
        })
    }

    /// The id of the owned station whose id reads `id`, if the player owns
    /// it.
    fn owned_id(&self, id: &str) -> Option<GeneratedBodyId> {
        self.ledgers()
            .into_iter()
            .map(|(owned, _)| owned)
            .find(|owned| owned.to_string() == id)
            .cloned()
    }

    /// The live root of the station `id`.
    pub(crate) fn live_station(&self, id: &GeneratedBodyId) -> Option<Entity> {
        self.stations
            .iter()
            .find(|(_, each, ..)| *each == Some(id))
            .map(|(entity, ..)| entity)
    }

    /// The name of the station `id`, live or frozen.
    pub(crate) fn station_id_name(&self, id: &GeneratedBodyId) -> String {
        if let Some(station) = self.live_station(id) {
            return self.station_name(station);
        }
        self.sectors
            .as_deref()
            .and_then(|sectors| sectors.station(&id.to_string()))
            .and_then(|(body, _)| body.name().map(str::to_string))
            .unwrap_or_else(|| id.to_string())
    }

    /// The balance of the owned station `id`, live or frozen.
    fn station_credits(&self, id: &GeneratedBodyId) -> u32 {
        if let Some((.., credits, _)) = self.stations.iter().find(|(_, each, ..)| *each == Some(id))
        {
            return credits.0;
        }
        self.sectors
            .as_deref()
            .and_then(|sectors| sectors.station(&id.to_string()))
            .map_or(0, |(_, station)| station.ship().credits())
    }

    /// The run of the worker `id`, live or frozen.
    fn worker_run(&self, id: &GeneratedBodyId) -> Option<WorkerRunType> {
        if let Some((_, _, assignment)) = self.workers.iter().find(|(_, worker, _)| *worker == id) {
            return Some(assignment.run.clone());
        }
        self.sectors
            .as_deref()?
            .ship(&id.to_string())?
            .1
            .assignment()
            .map(|assignment| assignment.run.clone())
    }

    /// The ids of the owned stations, in id order.
    pub(crate) fn ledger_ids(&self) -> Vec<GeneratedBodyId> {
        self.ledgers()
            .into_iter()
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// The owned stations' books, in id order.
    fn ledgers(&self) -> Vec<(&GeneratedBodyId, &StationLedger)> {
        self.ledgers
            .as_deref()
            .into_iter()
            .flat_map(StationLedgers::iter)
            .collect()
    }

    /// Switch shows on the hull `target` while the player may move to it
    /// ([`SwitchTargets`]): yours, and together with the controlled hull.
    pub(crate) fn switch_gate(&self, target: Entity) -> VerbGate {
        self.player
            .single()
            .map_or(VerbGate::Hidden, |(player, _)| {
                self.switch.hull(player, target)
            })
    }

    /// Every row: the player's ships, then the docked station's offers.
    pub(crate) fn rows(&self) -> Vec<ShipRow> {
        let mut rows = Vec::new();
        self.worker_rows(&mut rows);
        self.fleet_rows(&mut rows);
        self.parked_rows(&mut rows);
        self.offer_rows(&mut rows);
        let Ok((player, player_at)) = self.player.single() else {
            return rows;
        };
        self.player_row(player, &mut rows);
        for row in &mut rows {
            let ShipKeyType::Ship(ship) = row.key else {
                continue;
            };
            if ship == player {
                continue;
            }
            if let Some(ship) = self.hulls.get(ship) {
                row.from_you = range_of(ship.7.translation().distance(player_at.translation()));
            }
        }
        rows
    }

    /// The controlled ship `player` shows once, its state [`PLAYER_STATE`].
    /// A worker on an owned station's books keeps its row, its assignment
    /// and its verbs; any other ship gets its own row, first. A controlled
    /// station is no ship and gets no row.
    fn player_row(&self, player: Entity, rows: &mut Vec<ShipRow>) {
        if let Some(row) = rows
            .iter_mut()
            .find(|row| row.key == ShipKeyType::Ship(player))
        {
            row.state = PLAYER_STATE;
            row.chip = StateChipType::Nav;
            return;
        }
        let Some(ship) = self.hulls.get(player) else {
            return;
        };
        let docked_at = self.hulls.docked_at(player, ship.2);
        let (hull, cargo_g, capacity_g, condition) = self.hull_of(&ship);
        rows.insert(
            0,
            ShipRow {
                key: ShipKeyType::Ship(player),
                name: ship
                    .1
                    .map_or_else(|| "Ship".to_string(), ToString::to_string),
                hull,
                station: None,
                job: ShipJobType::None,
                hired: false,
                state: PLAYER_STATE,
                chip: StateChipType::Nav,
                place: docked_at.map_or_else(String::new, |partner| self.partner_name(partner)),
                range: String::new(),
                from_you: String::new(),
                cargo_g,
                capacity_g,
                condition,
                fee: None,
                repeat: None,
                kind: ShipRowKindType::Parked {
                    hull: Some(player),
                    rename: Some(HullRenameTargetType::Live(player)),
                    switch: VerbGate::Hidden,
                },
            },
        );
    }

    /// The name of the look `style` names, the hull's class; empty for no
    /// style or one the catalog lacks.
    fn class_of(&self, style: Option<&str>) -> String {
        style
            .and_then(|id| self.styles.as_deref()?.get_style(id))
            .map_or_else(String::new, |style| style.name.clone())
    }

    /// A frozen ship's hull text, read off its design.
    fn frozen_hull(&self, ship: &FrozenShip) -> HullText {
        match ship.design() {
            ShipDesignSource::Inline(design) => HullText {
                class: self.class_of(design.presentation.style.as_deref()),
                length: String::new(),
            },
            ShipDesignSource::Prototype { .. } => HullText::default(),
        }
    }

    /// A live ship's hull, cargo and condition.
    fn hull_of(&self, ship: &LiveShip<'_>) -> (HullText, u64, u64, Option<f32>) {
        let (_, _, _, _, hold, design, health, _, style) = ship;
        let (cargo_g, capacity_g) = match (hold, self.items.as_deref()) {
            (Some(hold), Some(items)) => {
                (u64::from(hold.used_g(items)), u64::from(hold.capacity_g()))
            }
            (Some(hold), None) => (0, u64::from(hold.capacity_g())),
            _ => (0, 0),
        };
        (
            HullText {
                class: self.class_of(style.and_then(|style| style.style.as_deref())),
                length: design.map_or_else(String::new, |design| hull_length_text(&design.0)),
            },
            cargo_g,
            capacity_g,
            health
                .filter(|health| health.max > 0.0)
                .map(|health| (health.current / health.max).clamp(0.0, 1.0)),
        )
    }

    /// One row per ship on an owned station's books.
    fn worker_rows(&self, rows: &mut Vec<ShipRow>) {
        let fleet_open = self.player.single().is_ok_and(|(player, _)| {
            held_sides(player, &self.offers.q_fleet).len() < FLEET_SIDES.len()
        });
        let stations = self.owned_stations();
        let now = self.now();
        for (station_id, ledger) in self.ledgers() {
            let home = self.live_station(station_id);
            let station = StationTag {
                name: self.station_id_name(station_id),
                owned: Some(station_id.clone()),
            };
            let credits = self.station_credits(station_id);
            for (worker_id, record) in &ledger.workers {
                let busy = record
                    .busy_until
                    .is_some_and(|until| until > ledger.settled_at);
                let live = self
                    .workers
                    .iter()
                    .find(|(_, id, _)| *id == worker_id)
                    .and_then(|(entity, _, assignment)| {
                        Some((self.hulls.get(entity)?, assignment))
                    });
                let mut row = match live {
                    Some((ship, assignment)) => self.live_worker(&ship, assignment, home),
                    None => self.frozen_worker(worker_id, busy, &station.name),
                };
                let idle = row.job == ShipJobType::Idle;
                let fee_cr = Some(record.fee_cr).filter(|fee| *fee > 0).or(
                    match (live, self.items.as_deref(), self.table.as_deref()) {
                        (Some((ship, _)), Some(items), Some(table)) => ship
                            .5
                            .map(|design| worker_hire_fee_cr(&table.0.stations, items, &design.0)),
                        _ => None,
                    },
                );
                row.fee = fee_cr
                    .filter(|_| !idle)
                    .map(|fee| (u64::from(fee), record.short || credits < fee));
                row.repeat = (!idle).then_some(record.repeat);
                row.station = Some(station.clone());
                row.hired = record.hire.is_some();
                let targets = (row.job == ShipJobType::Trade)
                    .then(|| self.targets(station_id, &station.name, ledger))
                    .flatten();
                let jobs = self.job_options(station_id);
                let ores = (row.job == ShipJobType::Mine)
                    .then(|| self.ore_options(station_id, &record.ore))
                    .flatten();
                row.kind = ShipRowKindType::Worker {
                    station: station_id.clone(),
                    worker: worker_id.clone(),
                    repeat: record.repeat,
                    hire: record
                        .hire
                        .as_ref()
                        .map(|hire| self.hire_read(&hire.contract, Some(&hire.from.station), now)),
                    homes: home_options(&stations, live.is_some() && fleet_open),
                    jobs,
                    ores,
                    targets,
                    hull: live.map(|(ship, _)| ship.0),
                    switch: live.map_or(VerbGate::Hidden, |(ship, _)| self.switch_gate(ship.0)),
                };
                rows.push(row);
            }
        }
    }

    /// The runs Job can put a worker of the owned station `station` on,
    /// each from the station's own data: Mine cuts at the station's nearest
    /// ore-bearing rock ([`StationSites::mine_run`]) and is off while none
    /// stands in reach.
    fn job_options(&self, station: &GeneratedBodyId) -> Vec<(ShipJobType, Option<WorkerRunType>)> {
        job_choices(
            self.sites
                .mine_run(station, &MineOreType::Nearest, self.sectors.as_deref()),
            Some(WorkerRunType::Trade),
            Some(WorkerRunType::Patrol),
        )
    }

    /// The Ore choice of a worker of the owned station `station` that keeps
    /// `current`: each ore a rock in reach of the station yields
    /// ([`StationSites::mine_ores`]), and the kept ore while no rock in reach
    /// yields it, so the select never shows another ore than the books keep.
    /// `None` while the item catalog is not on hand.
    fn ore_options(&self, station: &GeneratedBodyId, current: &MineOreType) -> Option<OreChoice> {
        let items = self.items.as_deref()?;
        let frozen = self.sectors.as_deref();
        let mut ores = self.sites.mine_ores(station, frozen);
        if let MineOreType::Ore(ore) = current {
            ores.insert(ore.clone());
        }
        let ores = ores
            .into_iter()
            .map(|ore| {
                let design = items.design(&ore);
                let (name, category) = (design.name.clone(), design.category);
                let open = self
                    .sites
                    .mine_site(station, &MineOreType::Ore(ore.clone()), frozen)
                    .is_some();
                (ore, name, category, open)
            })
            .collect();
        Some(ore_choice(
            self.sites
                .mine_site(station, &MineOreType::Nearest, frozen)
                .is_some(),
            ores,
            current,
        ))
    }

    /// The owned stations, live or frozen, by id and name.
    fn owned_stations(&self) -> Vec<(GeneratedBodyId, String)> {
        self.ledgers()
            .into_iter()
            .map(|(id, _)| (id.clone(), self.station_id_name(id)))
            .collect()
    }

    /// The play seconds now.
    fn now(&self) -> f64 {
        self.clock
            .as_deref()
            .map_or(0.0, |clock| clock.play_seconds)
    }

    /// A hire under `contract` from the station `from`, if known, at
    /// `now`.
    fn hire_read(
        &self,
        contract: &HireContract,
        from: Option<&GeneratedBodyId>,
        now: f64,
    ) -> HireRead {
        HireRead {
            from: from.map_or_else(String::new, |id| self.station_id_name(id)),
            left: shift_text(contract.ends_at - now),
            fee_cr: contract.fee_cr,
            repeat: contract.repeat,
        }
    }

    /// The Trade targets of the owned station `id` named `name`: its hold,
    /// live or frozen, against its target list. `None` while its hold or
    /// the item catalogue is not on hand.
    fn targets(
        &self,
        id: &GeneratedBodyId,
        name: &str,
        ledger: &StationLedger,
    ) -> Option<TargetsView> {
        let items = self.items.as_deref()?;
        let hold = match self.live_station(id) {
            Some(station) => self.station_holds.get(station).ok()?,
            None => self
                .sectors
                .as_deref()?
                .station(&id.to_string())?
                .1
                .ship()
                .inventory(),
        };
        let traders = ledger
            .workers
            .keys()
            .filter(|worker| matches!(self.worker_run(worker), Some(WorkerRunType::Trade)))
            .count();
        Some(targets_view(
            (id.clone(), name.to_string(), traders),
            hold,
            &ledger.keep,
            items,
        ))
    }

    /// A live worker's row: its state from its dock and its helm order.
    fn live_worker(
        &self,
        ship: &LiveShip<'_>,
        assignment: &StationAssignment,
        home: Option<Entity>,
    ) -> ShipRow {
        let (worker, name, dock, helm, _, _, _, at, _) = *ship;
        let docked_at = self.hulls.docked_at(worker, dock);
        let state = match (docked_at, helm.map(|helm| &helm.directive)) {
            (Some(at), _) if Some(at) == home => "Docked",
            (Some(_), _) => "Selling",
            (None, Some(ShipOrderDirective::Dock { station })) if Some(*station) == home => {
                "Returning"
            }
            (None, Some(ShipOrderDirective::Dock { .. })) => "Flying out",
            (None, Some(ShipOrderDirective::Mine { .. })) => "Mining",
            (None, _) => match assignment.run {
                WorkerRunType::Patrol => "Patrolling",
                _ => "Waiting",
            },
        };
        let (place, range) = match (docked_at, helm.map(|helm| &helm.directive)) {
            (Some(partner), _) => (self.station_name(partner), String::new()),
            (None, Some(ShipOrderDirective::Dock { station })) => self.place_from(*station, at),
            _ => match home {
                Some(home) => self.place_from(home, at),
                None => (self.station_id_name(&assignment.station), String::new()),
            },
        };
        let (hull, cargo_g, capacity_g, condition) = self.hull_of(ship);
        ShipRow {
            key: ShipKeyType::Ship(worker),
            name: name.map_or_else(|| "Ship".to_string(), ToString::to_string),
            hull,
            station: None,
            job: ShipJobType::of_run(&assignment.run),
            hired: false,
            state,
            chip: worker_chip(state),
            place,
            range,
            from_you: String::new(),
            cargo_g,
            capacity_g,
            condition,
            fee: None,
            repeat: None,
            kind: ShipRowKindType::Parked {
                hull: None,
                rename: None,
                switch: VerbGate::Hidden,
            },
        }
    }

    /// The name of the dock partner `partner`: a station or a ship docked
    /// to the controlled one.
    fn partner_name(&self, partner: Entity) -> String {
        if self.stations.contains(partner) {
            return self.station_name(partner);
        }
        self.hulls
            .get(partner)
            .and_then(|ship| ship.1)
            .map_or_else(String::new, ToString::to_string)
    }

    /// The name of the live station `station` and how far `at` stands from
    /// it.
    fn place_from(&self, station: Entity, at: &GlobalTransform) -> (String, String) {
        let range = self.stations.get(station).map_or_else(
            |_| String::new(),
            |(.., station_at)| range_of(station_at.translation().distance(at.translation())),
        );
        (self.station_name(station), range)
    }

    /// A frozen worker's row: on its run or docked at its station.
    fn frozen_worker(&self, id: &GeneratedBodyId, busy: bool, home: &str) -> ShipRow {
        let frozen = self
            .sectors
            .as_deref()
            .and_then(|sectors| sectors.ship(&id.to_string()));
        let hull = frozen.map_or_else(HullText::default, |(_, ship)| self.frozen_hull(ship));
        let (name, run, cargo_g, capacity_g, state) = match frozen {
            Some((body, ship)) => (
                body.name().map_or_else(|| id.to_string(), str::to_string),
                ship.assignment().map(|assignment| assignment.run.clone()),
                self.items
                    .as_deref()
                    .map_or(0, |items| u64::from(ship.inventory().used_g(items))),
                u64::from(ship.inventory().capacity_g()),
                if busy { "On run" } else { "Docked" },
            ),
            None => (id.to_string(), None, 0, 0, "Gone"),
        };
        ShipRow {
            key: ShipKeyType::Body(id.clone()),
            name,
            hull,
            station: None,
            job: run.as_ref().map_or(ShipJobType::Idle, ShipJobType::of_run),
            hired: false,
            state,
            chip: worker_chip(state),
            place: home.to_string(),
            range: String::new(),
            from_you: String::new(),
            cargo_g,
            capacity_g,
            condition: None,
            fee: None,
            repeat: None,
            kind: ShipRowKindType::Parked {
                hull: None,
                rename: None,
                switch: VerbGate::Hidden,
            },
        }
    }

    /// The live owned stations a fleet ship can dock at, by name.
    fn docks(&self) -> Vec<(GeneratedBodyId, String)> {
        let mut docks: Vec<(GeneratedBodyId, String)> = self
            .ledgers()
            .into_iter()
            .filter(|(id, _)| self.live_station(id).is_some())
            .map(|(id, _)| (id.clone(), self.station_id_name(id)))
            .collect();
        docks.sort_by(|a, b| a.1.cmp(&b.1));
        docks
    }

    /// One row per ship in the player's fleet.
    fn fleet_rows(&self, rows: &mut Vec<ShipRow>) {
        let player = self.player.single().ok();
        let docks = self.docks();
        let homes = home_options(&self.owned_stations(), true);
        let now = self.now();
        for (entity, contract, assignment) in &self.fleet {
            let Some(ship) = self.hulls.get(entity) else {
                continue;
            };
            let (_, name, dock, helm, _, _, _, at, _) = ship;
            let docked_at = self.hulls.docked_at(entity, dock);
            let (state, chip) = fleet_state(helm, docked_at.is_some());
            let (place, range) = match (docked_at, player) {
                (Some(partner), Some((player, _))) if partner == player => {
                    ("You".to_string(), String::new())
                }
                (Some(partner), _) => (self.station_name(partner), String::new()),
                (None, Some((_, player_at))) => (
                    "You".to_string(),
                    range_of(player_at.translation().distance(at.translation())),
                ),
                (None, None) => (String::new(), String::new()),
            };
            let order = match helm.map(|helm| (helm.key.as_str(), &helm.directive)) {
                Some((FLEET_HOLD_KEY, _)) => FleetOrderType::Hold,
                Some((FLEET_DOCK_KEY, ShipOrderDirective::Dock { station })) => self
                    .stations
                    .get(*station)
                    .ok()
                    .and_then(|(_, id, ..)| id)
                    .map_or(FleetOrderType::Follow, |id| FleetOrderType::Dock {
                        station: id.clone(),
                    }),
                _ => FleetOrderType::Follow,
            };
            let hire = contract.map(|contract| {
                self.hire_read(
                    contract,
                    assignment.map(|assignment| &assignment.station),
                    now,
                )
            });
            let (hull, cargo_g, capacity_g, condition) = self.hull_of(&ship);
            rows.push(ShipRow {
                key: ShipKeyType::Ship(entity),
                name: name.map_or_else(|| "Escort".to_string(), ToString::to_string),
                hull,
                station: None,
                job: ShipJobType::Fleet,
                hired: contract.is_some(),
                state,
                chip,
                place,
                range,
                from_you: String::new(),
                cargo_g,
                capacity_g,
                condition,
                fee: contract.map(|contract| (u64::from(contract.fee_cr), false)),
                repeat: contract.map(|contract| contract.repeat),
                kind: ShipRowKindType::Fleet {
                    ship: entity,
                    order,
                    hire,
                    docks: docks.clone(),
                    homes: homes.clone(),
                    switch: self.switch_gate(entity),
                },
            });
        }
    }

    /// One row per owned hull parked at a station, live or frozen.
    fn parked_rows(&self, rows: &mut Vec<ShipRow>) {
        for (entity, parked) in &self.parked {
            let Some(ship) = self.hulls.get(entity) else {
                continue;
            };
            let station = parked.map(|parked| parked.0);
            let (hull, cargo_g, capacity_g, condition) = self.hull_of(&ship);
            rows.push(ShipRow {
                key: ShipKeyType::Ship(entity),
                name: ship
                    .1
                    .map_or_else(|| "Hull".to_string(), ToString::to_string),
                hull,
                station: station.and_then(|station| self.live_station_tag(station)),
                job: ShipJobType::None,
                hired: false,
                state: "Docked",
                chip: StateChipType::Off,
                place: station.map_or_else(String::new, |station| self.station_name(station)),
                range: String::new(),
                from_you: String::new(),
                cargo_g,
                capacity_g,
                condition,
                fee: None,
                repeat: None,
                kind: ShipRowKindType::Parked {
                    hull: Some(entity),
                    rename: Some(HullRenameTargetType::Live(entity)),
                    switch: self.switch_gate(entity),
                },
            });
        }
        let Some(sectors) = self.sectors.as_deref() else {
            return;
        };
        for body in sectors.iter().flat_map(|(_, sector)| sector.bodies()) {
            let FrozenBodyType::Station(station, _) = body.body() else {
                continue;
            };
            let station_name = body.name().unwrap_or_default().to_string();
            let station_id = body.id();
            for (at, hull) in station.parked().iter().enumerate() {
                rows.push(ShipRow {
                    key: ShipKeyType::Parked {
                        station: station_name.clone(),
                        name: hull.name().to_string(),
                    },
                    name: hull.name().to_string(),
                    hull: HullText::default(),
                    station: Some(StationTag {
                        name: station_name.clone(),
                        owned: station_id.and_then(|id| self.owned_id(id)),
                    }),
                    job: ShipJobType::None,
                    hired: false,
                    state: "Docked",
                    chip: StateChipType::Off,
                    place: station_name.clone(),
                    range: String::new(),
                    from_you: String::new(),
                    cargo_g: 0,
                    capacity_g: 0,
                    condition: None,
                    fee: None,
                    repeat: None,
                    kind: ShipRowKindType::Parked {
                        hull: None,
                        rename: station_id.map(|station| HullRenameTargetType::Parked {
                            station: station.to_string(),
                            at,
                        }),
                        switch: VerbGate::Hidden,
                    },
                });
            }
        }
    }

    /// One row per worker the docked station offers.
    fn offer_rows(&self, rows: &mut Vec<ShipRow>) {
        let offers = &self.offers;
        let (Some(resolved), Some(items), Some(table)) = (
            offers.resolved(),
            self.items.as_deref(),
            self.table.as_deref(),
        ) else {
            return;
        };
        let Some((partner, ..)) = resolved.partner else {
            return;
        };
        let shop = StationTag {
            name: self.station_name(partner),
            owned: None,
        };
        let shift = shift_text(f64::from(table.0.stations.patrol_shift_seconds));
        let offer_row = |entity: Entity, job: ShipJobType, price: u64, kind: ShipRowKindType| {
            let ship = self.hulls.get(entity)?;
            let (hull, cargo_g, capacity_g, condition) = self.hull_of(&ship);
            let docked = self.hulls.docked_at(entity, ship.2).is_some();
            Some(ShipRow {
                key: ShipKeyType::Ship(entity),
                name: ship
                    .1
                    .map_or_else(|| "Hull".to_string(), ToString::to_string),
                hull,
                station: Some(shop.clone()),
                job,
                hired: false,
                state: if docked { "Docked" } else { "Waiting" },
                chip: StateChipType::Off,
                place: shop.name.clone(),
                range: String::new(),
                from_you: String::new(),
                cargo_g,
                capacity_g,
                condition,
                fee: Some((price, false)),
                repeat: None,
                kind,
            })
        };
        let held = held_sides(resolved.player, &offers.q_fleet);
        for worker in offers.on_offer.of(partner) {
            let Ok((_, design)) = offers.q_workers.get(worker) else {
                continue;
            };
            let fee_cr = worker_hire_fee_cr(&table.0.stations, items, &design.0);
            let hire = plan_worker_offer(
                &resolved,
                u64::from(fee_cr),
                &held,
                &offers.q_credits,
                &offers.q_sides,
            )
            .err();
            let run = self
                .workers
                .get(worker)
                .map_or(ShipJobType::Idle, |(_, _, assignment)| {
                    ShipJobType::of_run(&assignment.run)
                });
            let short = matches!(
                hire,
                Some(WorkerDealRefusalType::InsufficientCredits { .. })
            );
            let kind = ShipRowKindType::Hire {
                short,
                worker,
                fee_cr,
                shift: shift.clone(),
                run,
                hire: deal_gate(hire.as_ref()),
            };
            if let Some(mut row) = offer_row(worker, ShipJobType::ForHire, u64::from(fee_cr), kind)
            {
                row.fee = Some((u64::from(fee_cr), short));
                rows.push(row);
            }
        }
    }
}

impl OfferReads<'_, '_> {
    /// The player ship docked at a living station that refits, resolved.
    fn resolved(&self) -> Option<crate::hull::ResolvedSite<'_>> {
        if !self.site.gate(StationServiceType::Refit) {
            return None;
        }
        self.site.resolve(StationServiceType::Refit)
    }
}
