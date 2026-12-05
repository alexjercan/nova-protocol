//! The Map's detail panel body: what the pick is, in either view.
//!
//! A pick reads a head (the icon the map draws it with, its code, its name,
//! a kind tag and a Living or Dead chip), an image well under it (a still of
//! the picked body, or the pick's icon at the mask's own size when it has no
//! live body to film, [`picture_body`]), a few key values (Sector,
//! Distance, Route, Standing, Found or Visited, a contact's Bearing), a job
//! mark's jobs (kind icon, `JOB-n` and job, Assigned, Done or Available, and
//! a Jobs verb that picks the job), then Open in rows that switch to the
//! page that owns the thing with it already picked: one row per held job
//! that marks the body ([`body_jobs`]), Stations for the docked or an owned
//! station only, Research for an owned station with its nodes done, Jobs
//! for the jobs about it, Ships for the ships kept there, Factions for the
//! civilization that keeps a living station. The Map holds
//! no diplomacy verb.
//!
//! A body a held job marks heads with the job, the first by accept order:
//! `JOB-n`, its title, its kind and Assigned or Done; the body moves to a
//! Target row with its stance tag. A station keeps its own head and wears a
//! `JOB-n` tag per job. With nothing picked the body is empty in the Local
//! view. In the Sectors view it reads Objectives, whose job rows pick the job
//! mark of the job's cell, and Standing ([`standing_rows`]), read only.
//!
//! The sim is paused while the interface shows, so every value is static:
//! the body is respawned only when what it reads differs
//! ([`MapDetailView`]).
//!
//! Touch this module when changing what the detail panel shows for a pick.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_gameplay::prelude::*;
use nova_hud::prelude::chart_station_color;
use nova_ship::prelude::{DockedShip, DockingConnection};
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{
    prelude::{
        block, block_header, cell_icon, cell_text, cell_title, detail_head, detail_sub, dim_line,
        image_well, metrics, spawn_kv, state_chip, table_cell, table_row, tag, text, value_unit,
        value_unit_toned, ButtonCueType, ButtonSpec, CellInkType, ColumnWidthType, ImageWellType,
        Selected, StateChipType, TableColumn, TableRow, TextRole, VerbGate,
    },
    theme::UiColorType,
};
use nova_world_base::prelude::{standing, StationLedgers};

use super::{app::*, contacts::*, *};
use crate::{
    factions::FactionsRuntime,
    icons::{icon_node, BodyIconType, ChartIconType, InterfaceIcons, JobIconType},
    jobs::{hand_in_name, JobsPickType, JobsRuntime},
    pane::{gated_verb, InterfacePaneType},
    research::ResearchRuntime,
    ships::{ShipJobFilterType, ShipsRuntime},
    stations::{stance_tag, StationPickType, StationsReads, StationsRuntime},
};

/// The Open in table's columns: what, how many or a job's state, the verb.
const OPEN_COLUMNS: [TableColumn; 3] = [
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(88.0)).end(),
    TableColumn::new("", ColumnWidthType::Px(96.0)).end(),
];

/// The job table's columns of a job mark: the kind icon and the job, the
/// state, the verb.
const STACK_COLUMNS: [TableColumn; 3] = [
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(88.0)),
    TableColumn::new("", ColumnWidthType::Px(64.0)).end(),
];

/// Side of the icon that leads a pick's head, in logical px.
const MAP_HEAD_ICON_PX: f32 = 16.0;

/// The Objectives table's columns: the job, its count.
const OBJECTIVE_COLUMNS: [TableColumn; 2] = [
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(72.0)).end(),
];

/// The `Name` of the Objectives section, for tests and walks.
pub const MAP_OBJECTIVES: &str = "MapObjectives";
/// The `Name` of the Objectives row of the goal's current step.
pub const MAP_OBJECTIVE_MILESTONE: &str = "MapObjectiveMilestone";
/// The `Name` of the Objectives row of a met goal.
pub const MAP_OBJECTIVE_MET: &str = "MapObjectiveMet";
/// The `Name` of the Standing section.
pub const MAP_STANDING: &str = "MapStanding";
/// The `Name` of the Open in row's Stations button.
pub const MAP_OPEN_STATIONS: &str = "MapOpenStations";
/// The `Name` of the Open in row's Research button of an owned station.
pub const MAP_OPEN_RESEARCH: &str = "MapOpenResearch";
/// The `Name` of the Open in row's Jobs button of a station.
pub const MAP_OPEN_JOBS: &str = "MapOpenJobs";
/// The `Name` prefix of the Jobs button of an Open in row of one held job:
/// `MapOpenJob-JOB-1`.
pub const MAP_OPEN_JOB_PREFIX: &str = "MapOpenJob-";
/// The `Name` prefix of the Jobs verb of a job mark's row:
/// `MapMarkJobOpen-0`.
pub const MAP_MARK_JOB_OPEN_PREFIX: &str = "MapMarkJobOpen-";
/// The `Name` prefix of a job mark's row: `MapMarkJob-0`.
pub const MAP_MARK_JOB_PREFIX: &str = "MapMarkJob-";
/// The `Name` of the Open in row's Ships button.
pub const MAP_OPEN_SHIPS: &str = "MapOpenShips";
/// The `Name` of the Open in row's Factions button.
pub const MAP_OPEN_FACTIONS: &str = "MapOpenFactions";
/// The `Name` of a job mark's job table.
pub const MAP_MARK_JOBS: &str = "MapMarkJobs";
/// The `Name` prefix of the icon that leads a pick's head:
/// `MapDetailIcon<kind>`, `MapDetailIconAsteroid`.
pub const MAP_DETAIL_ICON_PREFIX: &str = "MapDetailIcon";
/// The `Name` of a pick's image well, under its head.
pub const MAP_DETAIL_WELL: &str = "MapDetailWell";

/// One key value of a pick.
#[derive(Clone, Debug, PartialEq)]
enum FactValueType {
    /// A figure and its unit.
    Figure(String, &'static str),
    /// A tag word in its tone.
    Tag(&'static str, UiColorType),
    /// A job's target: the body's name and its stance tag.
    Target(String, &'static str, UiColorType),
}

/// Where an Open in row's button goes.
#[derive(Clone, Debug, PartialEq)]
enum OpenLinkType {
    /// Stations, with the station picked.
    Stations(StationPickType),
    /// Research, on the owned station with nothing picked.
    Research(GeneratedBodyId),
    /// Jobs, with the job picked, or the first row.
    Jobs(Option<JobId>),
    /// Ships, filtered to the station.
    Ships(Option<GeneratedBodyId>),
    /// Factions, with the civilization picked.
    Factions(CivilizationId),
}

/// The icon that leads a pick's head: the one its Local blip or its
/// Sectors label draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PickIconType {
    Body(BodyIconType),
    Chart(ChartIconType),
}

impl PickIconType {
    /// The word its node's `Name` ends in.
    fn word(self) -> &'static str {
        match self {
            Self::Body(BodyIconType::Ship) => "Ship",
            Self::Body(BodyIconType::Station) => "Station",
            Self::Body(BodyIconType::Asteroid) => "Asteroid",
            Self::Body(BodyIconType::Planet) => "Planet",
            Self::Body(BodyIconType::Objective) => "Objective",
            Self::Chart(icon) => icon.label(),
        }
    }
}

/// One job of a job mark.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MarkJobRowView {
    id: JobId,
    icon: JobIconType,
    /// `JOB-n  title` for a held job, the title of a posted offer.
    title: String,
    state: (&'static str, StateChipType),
    /// Its Jobs verb opens the page with the job picked: a held job, or an
    /// offer of the board the player is docked at, the rows the page lists.
    ready: bool,
    /// The row Show on map lit ([`MapRuntime::chart_job`]).
    lit: bool,
}

/// What an Open in row reads between its label and its verb.
#[derive(Clone, Debug, PartialEq)]
enum OpenValueType {
    /// How many, or `-`.
    Count(String),
    /// A held job's state.
    State(&'static str, StateChipType),
}

/// One Open in row.
#[derive(Clone, Debug, PartialEq)]
struct OpenRowView {
    /// A held job's kind icon before the label.
    icon: Option<JobIconType>,
    label: String,
    value: OpenValueType,
    verb: &'static str,
    name: String,
    link: OpenLinkType,
    ready: bool,
}

/// What a pick shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PickView {
    icon: (PickIconType, UiColorType),
    code: String,
    name: String,
    kind: (&'static str, UiColorType),
    owned: bool,
    chip: Option<(&'static str, StateChipType)>,
    /// A station's `JOB-n` tag per held job that marks it.
    tags: Vec<String>,
    facts: Vec<(&'static str, FactValueType)>,
    /// A job mark's jobs; empty for any other pick.
    jobs: Vec<MarkJobRowView>,
    open: Vec<OpenRowView>,
    /// The live body the image well films; none: the well shows the icon.
    picture: Option<Entity>,
}

/// One Objectives row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ObjectiveRowView {
    /// A held job: it picks the job mark of its cell. `met` once its work
    /// is done.
    Job {
        cell: SectorCoord,
        code: String,
        title: String,
        count: String,
        met: bool,
    },
    /// The role goal's current step. `met` once its line is met.
    Milestone {
        label: String,
        count: String,
        met: bool,
    },
    /// A met goal, with its stamp.
    Met(String),
}

/// What the detail body last showed.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum MapDetailView {
    /// The Sectors view with nothing picked: Objectives while the run shows
    /// Jobs, and Standing while it shows Factions.
    Overview {
        goal: Option<String>,
        objectives: Option<Vec<ObjectiveRowView>>,
        standing: Option<Vec<StandingRowView>>,
    },
    /// A contact or a mark picked.
    Pick(PickView),
}

/// What the body was last computed for, so it is computed again only on a
/// difference. The stance table is held by value: `expire_stances` writes it
/// every frame it holds a record, so its change tick says nothing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MapDetailBuild {
    chart_view: bool,
    selected: Option<Entity>,
    chart_selected: Option<MapChartMarkType>,
    stances: CivilizationStances,
    docked_at: Option<GeneratedBodyId>,
    second: u64,
    /// The body the well films: a body that despawns or leaves the stream
    /// rebuilds the body onto its icon.
    picture: Option<Entity>,
    /// The run's features: a block or a row for a hidden one is not built.
    features: Option<InterfaceFeatures>,
    /// Each owned station's nodes done of the tree's nodes.
    research: Vec<(GeneratedBodyId, (usize, usize))>,
}

/// The facts the body reads beyond the selection.
struct DetailFacts<'a> {
    chart: &'a Chart,
    jobs: &'a Jobs,
    encounters: &'a Encounters,
    stances: &'a CivilizationStances,
    ledgers: Option<&'a StationLedgers>,
    items: Option<&'a GameItems>,
    live: &'a [(GeneratedBodyId, ChartStationLive)],
    /// The jobs of each cell under its job mark.
    stacks: &'a [ChartJobStack],
    now: f64,
    /// The player's position, in engine units, and its cell.
    from: Option<(Vec3, SectorCoord)>,
    edge: Option<Meters>,
    docked_at: Option<&'a GeneratedBodyId>,
    /// The player's hold, which makes a procurement or a recovery ready
    /// ([`Jobs::is_ready`]).
    hold: Option<&'a ShipInventory>,
    /// The job row Show on map lit.
    lit: Option<&'a JobId>,
    features: Option<&'a InterfaceFeatures>,
    research: &'a [(GeneratedBodyId, (usize, usize))],
}

/// A held job's state chip: Assigned, or Done once only the hand-in is
/// left ([`Jobs::is_ready`] against the player's `hold`).
fn held_state(
    jobs: &Jobs,
    job: &Job,
    hold: Option<&ShipInventory>,
) -> (&'static str, StateChipType) {
    if jobs.is_ready(job, hold) {
        ("Done", StateChipType::Working)
    } else {
        ("Assigned", StateChipType::Nav)
    }
}

/// The Route figure: `3 sectors`, `1 sector`.
fn route_fact(from: SectorCoord, to: SectorCoord) -> FactValueType {
    let route = route_sectors(from, to);
    FactValueType::Figure(
        route.to_string(),
        if route == 1 { "sector" } else { "sectors" },
    )
}

/// A cell as the Sector value reads it: `4, -2, 0`.
fn sector_text(cell: SectorCoord) -> String {
    format!("{}, {}, {}", cell.x, cell.y, cell.z)
}

/// A distance as the Distance value reads it, split into the figure and
/// its unit: `shown` is the shared distance policy's `128.40 km`.
fn distance_fact(shown: String) -> FactValueType {
    match shown.split_once(' ') {
        Some((figure, "km")) => FactValueType::Figure(figure.to_string(), "km"),
        Some((figure, "m")) => FactValueType::Figure(figure.to_string(), "m"),
        _ => FactValueType::Figure(shown, ""),
    }
}

/// Should the Stations row link a station: only the docked one and the
/// player's own, which the Stations page lists.
pub(crate) fn station_link(
    id: &GeneratedBodyId,
    owned: bool,
    docked_at: Option<&GeneratedBodyId>,
) -> Option<StationPickType> {
    if owned {
        Some(StationPickType::Owned(id.clone()))
    } else if docked_at == Some(id) {
        Some(StationPickType::Docked)
    } else {
        None
    }
}

impl DetailFacts<'_> {
    /// Sector, Distance and Route of a thing in `cell`, at `at` when it is
    /// known live, else at the cell's centre.
    fn place(&self, cell: SectorCoord, at: Option<Vec3>) -> Vec<(&'static str, FactValueType)> {
        let mut facts = vec![("Sector", FactValueType::Figure(sector_text(cell), ""))];
        if let (Some((from, from_cell)), Some(edge)) = (self.from, self.edge) {
            let to = at.unwrap_or_else(|| cell.centre(edge).to_engine());
            facts.push((
                "Distance",
                distance_fact(nova_ui::units::distance(Meters::from_engine(
                    from.distance(to),
                ))),
            ));
            facts.push(("Route", route_fact(from_cell, cell)));
        }
        facts
    }

    /// The held jobs about `station`, posted by it or sent to it, then the
    /// jobs its board posts that the player does not hold.
    fn jobs_about(&self, station: &GeneratedBodyId) -> (u32, Option<JobId>) {
        let held: Vec<&Job> = self
            .jobs
            .held()
            .iter()
            .filter(|job| job.posted_by() == station || job.target == *station)
            .collect();
        let posting = live_of(self.live, station).posted.len() as u32;
        (
            held.len() as u32 + posting,
            held.first().map(|job| job.id.clone()),
        )
    }

    /// The `JOB-n` of the held job `id`.
    fn code(&self, id: &JobId) -> String {
        self.jobs.mark_code(id).expect("a held job has a mark code")
    }

    /// One Open in row per held job in `held`: its kind icon, `JOB-n` and
    /// title, its state and a Jobs verb that picks it. None while the run
    /// hides Jobs.
    fn job_rows(&self, held: &[&Job]) -> Vec<OpenRowView> {
        if !InterfaceFeatures::shown(self.features, InterfaceFeatureType::Jobs) {
            return Vec::new();
        }
        held.iter()
            .map(|job| {
                let code = self.code(&job.id);
                let (word, state) = held_state(self.jobs, job, self.hold);
                OpenRowView {
                    icon: Some(JobIconType::of(&job.kind)),
                    label: format!("{code}  {}", job_title(job, self.items)),
                    value: OpenValueType::State(word, state),
                    verb: "Jobs",
                    name: format!("{MAP_OPEN_JOB_PREFIX}{code}"),
                    link: OpenLinkType::Jobs(Some(job.id.clone())),
                    ready: true,
                }
            })
            .collect()
    }

    /// A station's pick: Living or Dead, Owned, a `JOB-n` tag per held job
    /// that marks it, its place, Standing and Found, and the Open in rows:
    /// its jobs first, then Faction last while living and kept by a
    /// civilization.
    fn station(&self, id: &GeneratedBodyId, code: String, at: Option<Vec3>) -> PickView {
        let station = self.chart.station(id);
        let derelict = station.is_some_and(|station| station.derelict);
        let owned = station.is_some_and(|station| station.owned);
        let name = station
            .and_then(|station| station.summary.as_ref())
            .map_or_else(String::new, |summary| summary.name.clone());
        let mut facts = self.place(id.origin, at);
        let civilization = station
            .filter(|station| !station.derelict && !station.owned)
            .and_then(|station| station.civilization);
        if let Some(civilization) = civilization {
            let (word, tone) =
                stance_tag(standing(self.stances, &civilization, self.now).effective);
            facts.push(("Standing", FactValueType::Tag(word, tone)));
        }
        if let Some(station) = station {
            facts.push((
                "Found",
                FactValueType::Figure(play_time_text(station.found_at), ""),
            ));
        }
        let shows = |feature| InterfaceFeatures::shown(self.features, feature);
        let held = body_jobs(self.jobs, self.hold, id);
        let tags = held.iter().map(|job| self.code(&job.id)).collect();
        let mut open = self.job_rows(&held);
        if let Some(pick) = station_link(id, owned, self.docked_at)
            .filter(|_| shows(InterfaceFeatureType::Stations))
        {
            open.push(OpenRowView {
                icon: None,
                label: "Station".to_string(),
                value: OpenValueType::Count("-".to_string()),
                verb: "Stations",
                name: MAP_OPEN_STATIONS.to_string(),
                link: OpenLinkType::Stations(pick),
                ready: true,
            });
        }
        if let Some((_, (done, total))) = self
            .research
            .iter()
            .find(|(station, _)| station == id)
            .filter(|_| owned && !derelict && shows(InterfaceFeatureType::Research))
        {
            open.push(OpenRowView {
                icon: None,
                label: "Research".to_string(),
                value: OpenValueType::Count(format!("{done} / {total}")),
                verb: "Research",
                name: MAP_OPEN_RESEARCH.to_string(),
                link: OpenLinkType::Research(id.clone()),
                ready: true,
            });
        }
        let (jobs, first) = self.jobs_about(id);
        if shows(InterfaceFeatureType::Jobs) {
            open.push(OpenRowView {
                icon: None,
                label: "Jobs here".to_string(),
                value: OpenValueType::Count(jobs.to_string()),
                verb: "Jobs",
                name: MAP_OPEN_JOBS.to_string(),
                link: OpenLinkType::Jobs(first),
                ready: jobs > 0,
            });
        }
        let ships = if owned {
            self.ledgers
                .and_then(|ledgers| ledgers.get(id))
                .map_or(0, |ledger| ledger.workers.len())
        } else {
            0
        };
        if shows(InterfaceFeatureType::Ships) {
            open.push(OpenRowView {
                icon: None,
                label: "Your ships here".to_string(),
                value: OpenValueType::Count(ships.to_string()),
                verb: "Ships",
                name: MAP_OPEN_SHIPS.to_string(),
                link: OpenLinkType::Ships(Some(id.clone())),
                ready: ships > 0,
            });
        }
        if let Some(civilization) = civilization.filter(|_| shows(InterfaceFeatureType::Factions)) {
            open.push(OpenRowView {
                icon: None,
                label: "Faction".to_string(),
                value: OpenValueType::Count("-".to_string()),
                verb: "Factions",
                name: MAP_OPEN_FACTIONS.to_string(),
                link: OpenLinkType::Factions(civilization),
                ready: true,
            });
        }
        PickView {
            icon: (
                PickIconType::Chart(ChartIconType::Station),
                chart_station_color(derelict, owned),
            ),
            code,
            name,
            kind: ("Station", UiColorType::Text),
            owned,
            chip: Some(if derelict {
                ("Dead", StateChipType::Off)
            } else {
                ("Living", StateChipType::Working)
            }),
            tags,
            facts,
            jobs: Vec::new(),
            open,
            picture: None,
        }
    }

    /// A Sectors mark's pick.
    fn mark(&self, mark: &MapChartMarkType) -> Option<PickView> {
        let code = chart_mark_code(self.chart, mark)?;
        Some(match mark {
            MapChartMarkType::Station(id) => self.station(id, code, None),
            MapChartMarkType::Cell(cell) => {
                let visited = self.chart.cell(*cell);
                let name = visited.map_or_else(String::new, |visited| {
                    visited
                        .clusters
                        .iter()
                        .map(|cluster| ChartIconType::of(*cluster).label())
                        .collect::<Vec<_>>()
                        .join(", ")
                });
                let mut facts: Vec<_> = self
                    .place(*cell, None)
                    .into_iter()
                    .filter(|(label, _)| *label != "Sector")
                    .collect();
                if let Some(visited) = visited {
                    facts.push((
                        "Visited",
                        FactValueType::Figure(play_time_text(visited.entered_at), ""),
                    ));
                }
                let icon = visited
                    .and_then(|visited| visited.clusters.first())
                    .map_or(ChartIconType::Sector, |cluster| ChartIconType::of(*cluster));
                PickView {
                    icon: (PickIconType::Chart(icon), icon.color()),
                    code: sector_text(*cell),
                    name,
                    kind: ("Sector", UiColorType::Text),
                    owned: false,
                    chip: visited
                        .is_none()
                        .then_some(("Not visited", StateChipType::Off)),
                    tags: Vec::new(),
                    facts,
                    jobs: Vec::new(),
                    open: Vec::new(),
                    picture: None,
                }
            }
            MapChartMarkType::Jobs(cell) => self.job_mark(*cell)?,
        })
    }

    /// A job mark's pick: Distance and Route of its cell and every job
    /// under it, each with a Jobs verb that picks it: a held job's row reads
    /// its `JOB-n`, a posted offer none and Available, its verb ready only
    /// docked at its board, the offers the Jobs page lists. `None` when the
    /// cell holds no job.
    fn job_mark(&self, cell: SectorCoord) -> Option<PickView> {
        let stack = self.stacks.iter().find(|stack| stack.cell == cell)?;
        let facts = self
            .place(cell, None)
            .into_iter()
            .filter(|(label, _)| *label != "Sector")
            .collect();
        let jobs = stack
            .jobs
            .iter()
            .map(|entry| {
                let title = job_title(&entry.job, self.items);
                let held = entry.state != ChartJobStateType::Available;
                MarkJobRowView {
                    id: entry.job.id.clone(),
                    icon: JobIconType::of(&entry.job.kind),
                    title: if held {
                        format!("{}  {title}", self.code(&entry.job.id))
                    } else {
                        title
                    },
                    state: match entry.state {
                        ChartJobStateType::Assigned => ("Assigned", StateChipType::Nav),
                        ChartJobStateType::Done => ("Done", StateChipType::Working),
                        ChartJobStateType::Available => ("Available", StateChipType::Off),
                    },
                    ready: held || self.docked_at == Some(entry.job.posted_by()),
                    lit: self.lit == Some(&entry.job.id),
                }
            })
            .collect();
        Some(PickView {
            icon: (
                PickIconType::Chart(ChartIconType::Job),
                ChartIconType::Job.color(),
            ),
            code: sector_text(cell),
            name: String::new(),
            kind: ("Jobs", ChartIconType::Job.color()),
            owned: false,
            chip: None,
            tags: Vec::new(),
            facts,
            jobs,
            open: Vec::new(),
            picture: None,
        })
    }

    /// A Local contact's pick: a charted station reads its station pick with
    /// its live range and bearing; a body a held job marks heads with the
    /// first job and reads its Target, range, bearing, the job's Reward and
    /// where it hands in, and one Open in row per job; anything else its
    /// kind, range and bearing.
    fn contact(&self, contact: &MapContact, body: Option<&GeneratedBodyId>) -> PickView {
        let bearing = contact.bearing_text();
        let station = body.filter(|id| self.chart.station(id).is_some());
        let held = match (station, body) {
            (None, Some(id)) => body_jobs(self.jobs, self.hold, id),
            _ => Vec::new(),
        };
        let mut view = match (station, held.first()) {
            (Some(id), _) => self.station(id, contact.code.clone(), Some(contact.world_pos)),
            (None, Some(job)) => PickView {
                icon: (PickIconType::Body(contact.body), contact.kind.color()),
                code: self.code(&job.id),
                name: job_title(job, self.items),
                kind: (job.kind.name(), UiColorType::Accent),
                owned: false,
                chip: Some(held_state(self.jobs, job, self.hold)),
                tags: Vec::new(),
                facts: vec![
                    (
                        "Target",
                        FactValueType::Target(
                            contact.name.clone(),
                            contact.stance.label(),
                            contact.stance.color(),
                        ),
                    ),
                    ("Distance", distance_fact(contact.range_text())),
                ],
                jobs: Vec::new(),
                open: self.job_rows(&held),
                picture: None,
            },
            (None, None) => PickView {
                icon: (PickIconType::Body(contact.body), contact.kind.color()),
                code: contact.code.clone(),
                name: contact.name.clone(),
                kind: (contact.kind.label(), contact.kind.color()),
                owned: false,
                chip: None,
                tags: Vec::new(),
                facts: vec![("Distance", distance_fact(contact.range_text()))],
                jobs: Vec::new(),
                open: Vec::new(),
                picture: None,
            },
        };
        // The head leads with the blip's own icon and tone.
        view.icon = (PickIconType::Body(contact.body), contact.kind.color());
        if view.name.is_empty() {
            view.name.clone_from(&contact.name);
        }
        if let Some(bearing) = bearing {
            view.facts
                .push(("Bearing", FactValueType::Figure(bearing, "")));
        }
        if let Some(job) = held.first() {
            view.facts.push((
                "Reward",
                FactValueType::Figure(cr_digits(job.reward.total_cr().into()), "cr"),
            ));
            view.facts.push((
                "Hand in at",
                FactValueType::Figure(hand_in_name(self.chart, self.encounters, job), ""),
            ));
        }
        view
    }

    /// The Sectors overview: the open objectives while the run shows Jobs, and
    /// every civilization's standing while it shows Factions.
    fn overview(&self, progress: &GoalProgress, record: &GoalRecord) -> MapDetailView {
        let objectives = open_objectives(
            self.chart, self.jobs, self.items, self.hold, progress, record,
        );
        let mut rows: Vec<ObjectiveRowView> = objectives
            .iter()
            .map(|objective| match objective {
                OpenObjectiveType::Job {
                    id,
                    code,
                    title,
                    have,
                    need,
                    done,
                    ..
                } => ObjectiveRowView::Job {
                    cell: job_cell(
                        self.jobs
                            .job(id)
                            .expect("open_objectives lists held jobs only"),
                    ),
                    code: code.clone(),
                    title: title.clone(),
                    count: format!("{have} / {need}"),
                    met: *done,
                },
                OpenObjectiveType::Milestone { line, ready, .. } => ObjectiveRowView::Milestone {
                    label: line.label.clone(),
                    count: format!("{} / {}", line.have, line.need),
                    met: *ready,
                },
            })
            .collect();
        let met_at = record.met_at(progress.steps.len());
        if let Some(at) = met_at {
            rows.push(ObjectiveRowView::Met(play_time_text(at)));
        }
        let goal = rows
            .iter()
            .any(|row| !matches!(row, ObjectiveRowView::Job { .. }))
            .then(|| progress.title.clone());
        let shows = |feature| InterfaceFeatures::shown(self.features, feature);
        MapDetailView::Overview {
            goal,
            objectives: shows(InterfaceFeatureType::Jobs).then_some(rows),
            standing: shows(InterfaceFeatureType::Factions)
                .then(|| standing_rows(self.stances, self.now)),
        }
    }
}

/// Rebuild the detail body from the pick whenever what it reads changes:
/// the Local contact or the Sectors mark, the chart, the jobs, the player's
/// hold, the stances, the dock, the body the well films or the play second.
/// With no pick the body is empty (`None`) in the Local view and holds the
/// overview in the Sectors view. Respawns the body only on a difference.
#[expect(
    clippy::too_many_arguments,
    reason = "the records the body reads and the dock its Station row reads"
)]
pub(crate) fn update_map_detail(
    mut commands: Commands,
    runtime: Res<MapRuntime>,
    contacts: MapContacts,
    (chart, jobs, encounters, clock, stances): (
        Res<Chart>,
        Res<Jobs>,
        Res<Encounters>,
        Res<WorldClock>,
        Res<CivilizationStances>,
    ),
    (progress, record): (Res<GoalProgress>, Res<GoalRecord>),
    (edge, ledgers, items, features, stations): (
        Option<Res<ChartSectorEdge>>,
        Option<Res<StationLedgers>>,
        Option<Res<GameItems>>,
        Option<Res<InterfaceFeatures>>,
        StationsReads,
    ),
    q_player: Query<
        (Option<&DockedShip>, Option<&ShipInventory>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_hold: Query<Ref<ShipInventory>, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    q_connections: Query<&DockingConnection>,
    q_body_id: Query<&GeneratedBodyId>,
    q_body: Query<Entity, With<MapPanelBodyMarker>>,
    icons: Res<InterfaceIcons>,
    bodies: PictureBodies,
    mut built: Local<Option<(MapDetailBuild, Option<MapDetailView>)>>,
) {
    let Ok(body) = q_body.single() else {
        *built = None;
        return;
    };
    if !runtime.active {
        return;
    }
    let player = contacts.player_frame();
    let docked = player.and_then(|(entity, _, _)| q_player.get(entity).ok());
    let docked_at =
        player
            .zip(docked.and_then(|(docked, _)| docked))
            .and_then(|((entity, _, _), docked)| {
                let connection = q_connections.get(docked.connection).ok()?;
                let station = if connection.first_ship == entity {
                    connection.second_ship
                } else {
                    connection.first_ship
                };
                q_body_id.get(station).ok().cloned()
            });
    let build = MapDetailBuild {
        chart_view: runtime.chart,
        selected: runtime.selected,
        chart_selected: runtime.chart_selected.clone(),
        stances: stances.clone(),
        docked_at,
        second: clock.play_seconds.max(0.0).floor() as u64,
        // A rig with no render assets has no picture to show.
        picture: runtime.picture.as_ref().and_then(|_| bodies.of(&runtime)),
        features: features.as_deref().copied(),
        research: stations.research_done(),
    };
    if built.as_ref().is_some_and(|(last, _)| *last == build)
        && !chart.is_changed()
        && !jobs.is_changed()
        && !encounters.is_changed()
        && !runtime.is_changed()
        && !ledgers.as_ref().is_some_and(Res::is_changed)
        && !q_hold.iter().any(|hold| hold.is_changed())
    {
        return;
    }
    let edge = edge.map(|edge| edge.0);
    let facts = DetailFacts {
        chart: &chart,
        jobs: &jobs,
        encounters: &encounters,
        stances: &stances,
        ledgers: ledgers.as_deref(),
        items: items.as_deref(),
        live: &runtime.chart_live,
        stacks: &runtime.chart_jobs,
        now: clock.play_seconds,
        from: player.zip(edge).map(|((_, from, _), edge)| {
            (
                from,
                SectorCoord::containing(Meters3::from_engine(from), edge),
            )
        }),
        edge,
        docked_at: build.docked_at.as_ref(),
        hold: docked.and_then(|(_, hold)| hold),
        lit: runtime.chart_job.as_ref(),
        features: build.features.as_ref(),
        research: &build.research,
    };
    let pick = if runtime.chart {
        runtime
            .chart_selected
            .as_ref()
            .and_then(|mark| facts.mark(mark))
    } else {
        runtime.selected.and_then(|selected| {
            let contact = contacts
                .collect()
                .into_iter()
                .find(|contact| contact.entity == selected)?;
            let body = contacts.generated.get(selected).ok();
            Some(facts.contact(&contact, body))
        })
    };
    let view = match pick {
        Some(pick) => Some(MapDetailView::Pick(PickView {
            picture: build.picture,
            ..pick
        })),
        None => runtime.chart.then(|| facts.overview(&progress, &record)),
    };
    if built.as_ref().is_some_and(|(_, last)| *last == view) {
        *built = Some((build, view));
        return;
    }
    commands
        .entity(body)
        .despawn_related::<Children>()
        .with_children(|panel| match &view {
            None => {}
            Some(MapDetailView::Pick(pick)) => {
                spawn_pick(panel, pick, &icons, runtime.picture.as_ref());
            }
            Some(MapDetailView::Overview {
                goal,
                objectives,
                standing,
            }) => spawn_overview(
                panel,
                goal.as_deref(),
                objectives.as_deref(),
                standing.as_deref(),
            ),
        });
    *built = Some((build, view));
}

/// A pick's head, image well, key values, a job mark's jobs and Open in
/// rows. The head leads with the pick's icon, named `MapDetailIcon<kind>`.
/// The well, [`MAP_DETAIL_WELL`], shows the pick camera's `picture` while
/// the pick has a body to film, else the same icon at the well's size.
fn spawn_pick(
    panel: &mut ChildSpawnerCommands,
    pick: &PickView,
    icons: &InterfaceIcons,
    picture: Option<&Handle<Image>>,
) {
    let mut head = panel.spawn(detail_head(&pick.code, ""));
    let (icon, tone) = pick.icon;
    let image = match icon {
        PickIconType::Body(body) => icons.body(body),
        PickIconType::Chart(chart) => icons.chart(chart),
    };
    let well = match picture.filter(|_| pick.picture.is_some()) {
        Some(picture) => ImageWellType::Picture(picture.clone()),
        None => ImageWellType::Icon(image.clone(), tone),
    };
    let glyph = head
        .commands()
        .spawn((
            Name::new(format!("{MAP_DETAIL_ICON_PREFIX}{}", icon.word())),
            icon_node(image, tone, MAP_HEAD_ICON_PX),
        ))
        .id();
    head.insert_children(0, &[glyph]);
    head.with_children(|head| {
        if !pick.name.is_empty() {
            head.spawn(detail_sub(pick.name.clone()));
        }
        head.spawn(tag(pick.kind.0, pick.kind.1));
        if pick.owned {
            head.spawn(tag("Owned", UiColorType::Nav));
        }
        if let Some((word, state)) = pick.chip {
            head.spawn(state_chip(word, state));
        }
        for code in &pick.tags {
            head.spawn(tag(code, UiColorType::Accent));
        }
    });
    panel.spawn((Name::new(MAP_DETAIL_WELL), image_well(well)));
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|list| {
            for (label, value) in &pick.facts {
                match value {
                    FactValueType::Figure(figure, unit) => {
                        spawn_kv(list, label, value_unit(figure.clone(), unit));
                    }
                    FactValueType::Tag(word, tone) => {
                        spawn_kv(list, label, tag(word, *tone));
                    }
                    FactValueType::Target(name, word, tone) => {
                        spawn_kv(
                            list,
                            label,
                            (
                                Node {
                                    flex_direction: FlexDirection::Row,
                                    align_items: AlignItems::Center,
                                    column_gap: px(metrics::GAP),
                                    ..default()
                                },
                                children![text(name, TextRole::Value), tag(word, *tone),],
                            ),
                        );
                    }
                }
            }
        });
    if !pick.jobs.is_empty() {
        panel
            .spawn((Name::new(MAP_MARK_JOBS), block()))
            .with_children(|block| {
                block.spawn(block_header("Jobs", ""));
                for (index, row) in pick.jobs.iter().enumerate() {
                    spawn_mark_job_row(block, index, row, icons);
                }
            });
    }
    if !pick.open.is_empty() {
        panel.spawn(block()).with_children(|block| {
            block.spawn(block_header("Open in", ""));
            for row in &pick.open {
                spawn_open_row(block, row, icons);
            }
        });
    }
}

/// The Jobs page, with `job` picked when it names one.
fn open_jobs(job: Option<&JobId>, pane: &mut InterfacePaneType, jobs: &mut JobsRuntime) {
    if let Some(job) = job {
        jobs.picked = Some(JobsPickType::Job(job.clone()));
    }
    *pane = InterfacePaneType::Jobs;
}

/// One job of a job mark, [`MAP_MARK_JOB_PREFIX`]`<index>`: its kind icon
/// and title, its state and a Jobs verb that picks it,
/// [`MAP_MARK_JOB_OPEN_PREFIX`]`<index>`. The row itself takes no press;
/// Show on map's row is lit.
fn spawn_mark_job_row(
    block: &mut ChildSpawnerCommands,
    index: usize,
    row: &MarkJobRowView,
    icons: &InterfaceIcons,
) {
    let mut line = block.spawn((
        Name::new(format!("{MAP_MARK_JOB_PREFIX}{index}")),
        table_row(),
        Pickable::IGNORE,
    ));
    if row.lit {
        line.insert(Selected);
    }
    line.with_children(|cells| {
        cells
            .spawn(table_cell(&STACK_COLUMNS[0]))
            .with_children(|cell| {
                cell.spawn(cell_icon(icons.job(row.icon), row.icon.color()));
                cell.spawn(cell_title(row.title.clone(), CellInkType::Body));
            });
        cells
            .spawn(table_cell(&STACK_COLUMNS[1]))
            .with_child(state_chip(row.state.0, row.state.1));
        cells
            .spawn(table_cell(&STACK_COLUMNS[2]))
            .with_children(|cell| {
                let gate = if row.ready {
                    VerbGate::Ready
                } else {
                    VerbGate::Disabled
                };
                let job = row.id.clone();
                gated_verb(
                    cell,
                    format!("{MAP_MARK_JOB_OPEN_PREFIX}{index}"),
                    ButtonSpec::row("Jobs"),
                    gate,
                )
                .observe(
                    move |_activate: On<Activate>,
                          mut pane: ResMut<InterfacePaneType>,
                          mut jobs: ResMut<JobsRuntime>,
                          bank: Option<Res<SoundBank<UiSfx>>>,
                          mut commands: Commands| {
                        open_jobs(Some(&job), &mut pane, &mut jobs);
                        play_menu_select(&mut commands, bank.as_deref());
                    },
                );
            });
    });
}

/// One Open in row: a held job's kind icon, its label, its count or a held
/// job's state, and the verb that opens the page.
fn spawn_open_row(block: &mut ChildSpawnerCommands, row: &OpenRowView, icons: &InterfaceIcons) {
    let mut line = block.spawn(table_row());
    if !row.ready {
        line.insert(TableRow { muted: true });
    }
    line.with_children(|cells| {
        cells
            .spawn(table_cell(&OPEN_COLUMNS[0]))
            .with_children(|cell| {
                if let Some(icon) = row.icon {
                    cell.spawn(cell_icon(icons.job(icon), icon.color()));
                }
                cell.spawn(cell_title(row.label.clone(), CellInkType::Body));
            });
        let mut value = cells.spawn(table_cell(&OPEN_COLUMNS[1]));
        match &row.value {
            OpenValueType::Count(count) => {
                let ink = if count == "-" {
                    CellInkType::Dim
                } else {
                    CellInkType::Body
                };
                value.with_child(cell_text(count.clone(), ink));
            }
            OpenValueType::State(word, state) => {
                value.with_child(state_chip(word, *state));
            }
        }
        cells
            .spawn(table_cell(&OPEN_COLUMNS[2]))
            .with_children(|cell| {
                let gate = if row.ready {
                    VerbGate::Ready
                } else {
                    VerbGate::Disabled
                };
                let link = row.link.clone();
                gated_verb(cell, row.name.clone(), ButtonSpec::row(row.verb), gate).observe(
                    move |_activate: On<Activate>,
                          mut pane: ResMut<InterfacePaneType>,
                          mut stations: ResMut<StationsRuntime>,
                          mut jobs: ResMut<JobsRuntime>,
                          mut ships: ResMut<ShipsRuntime>,
                          mut factions: ResMut<FactionsRuntime>,
                          mut research: ResMut<ResearchRuntime>,
                          bank: Option<Res<SoundBank<UiSfx>>>,
                          mut commands: Commands| {
                        match &link {
                            OpenLinkType::Stations(pick) => {
                                stations.picked = Some(pick.clone());
                                *pane = InterfacePaneType::Stations;
                            }
                            OpenLinkType::Research(station) => {
                                research.show(station.clone());
                                *pane = InterfacePaneType::Research;
                            }
                            OpenLinkType::Jobs(job) => {
                                open_jobs(job.as_ref(), &mut pane, &mut jobs);
                            }
                            OpenLinkType::Ships(station) => {
                                ships.show(ShipJobFilterType::All, station.clone());
                                *pane = InterfacePaneType::Ships;
                            }
                            OpenLinkType::Factions(civilization) => {
                                factions.show(*civilization);
                                *pane = InterfacePaneType::Factions;
                            }
                        }
                        play_menu_select(&mut commands, bank.as_deref());
                    },
                );
            });
    });
}

/// The Sectors overview: Objectives, then Standing, each only while the run
/// shows its feature.
fn spawn_overview(
    panel: &mut ChildSpawnerCommands,
    goal: Option<&str>,
    objectives: Option<&[ObjectiveRowView]>,
    standing: Option<&[StandingRowView]>,
) {
    if let Some(objectives) = objectives {
        spawn_objectives(panel, goal, objectives);
    }
    let Some(standing) = standing.filter(|standing| !standing.is_empty()) else {
        return;
    };
    spawn_standing(panel, standing);
}

/// The Objectives block: the held jobs, the goal's steps and its met stamp.
fn spawn_objectives(
    panel: &mut ChildSpawnerCommands,
    goal: Option<&str>,
    objectives: &[ObjectiveRowView],
) {
    panel
        .spawn((Name::new(MAP_OBJECTIVES), block()))
        .with_children(|block| {
            block.spawn(block_header("Objectives", ""));
            for row in objectives {
                match row {
                    ObjectiveRowView::Job {
                        cell,
                        code,
                        title,
                        count,
                        met,
                    } => {
                        let mark = MapChartMarkType::Jobs(*cell);
                        block
                            .spawn((
                                Name::new(format!("MapObjective{code}")),
                                table_row(),
                                ButtonCueType::Owned,
                            ))
                            .with_children(|cells| {
                                objective_cells(cells, &format!("{code}  {title}"), count, *met);
                            })
                            .observe(
                                move |_activate: On<Activate>,
                                      mut runtime: ResMut<MapRuntime>,
                                      bank: Option<Res<SoundBank<UiSfx>>>,
                                      mut commands: Commands| {
                                    runtime.chart_show = Some(mark.clone());
                                    runtime.view_requested = Some(true);
                                    play_menu_select(&mut commands, bank.as_deref());
                                },
                            );
                    }
                    ObjectiveRowView::Milestone { label, count, met } => {
                        if let Some(goal) = goal {
                            block.spawn(dim_line(goal));
                        }
                        block
                            .spawn((
                                Name::new(MAP_OBJECTIVE_MILESTONE),
                                table_row(),
                                Pickable::IGNORE,
                            ))
                            .with_children(|cells| objective_cells(cells, label, count, *met));
                    }
                    ObjectiveRowView::Met(at) => {
                        block
                            .spawn((Name::new(MAP_OBJECTIVE_MET), table_row(), Pickable::IGNORE))
                            .with_children(|cells| objective_cells(cells, at, "", true));
                    }
                }
            }
        });
}

/// The Standing block: every civilization's standing.
fn spawn_standing(panel: &mut ChildSpawnerCommands, standing: &[StandingRowView]) {
    panel
        .spawn((Name::new(MAP_STANDING), block()))
        .with_children(|block| {
            block.spawn(block_header("Standing", ""));
            for row in standing {
                block
                    .spawn(Node {
                        flex_direction: FlexDirection::Row,
                        align_items: AlignItems::Center,
                        column_gap: px(metrics::GAP),
                        min_height: px(metrics::ROW_H),
                        ..default()
                    })
                    .with_children(|line| {
                        line.spawn((
                            Node {
                                flex_grow: 1.0,
                                flex_basis: px(0),
                                min_width: px(0),
                                overflow: Overflow::clip(),
                                ..default()
                            },
                            children![(
                                text(&row.name, TextRole::Value),
                                TextLayout::new(Justify::Left, LineBreak::NoWrap)
                            )],
                        ));
                        line.spawn(value_unit_toned(
                            row.advancement.to_string(),
                            "% adv",
                            UiColorType::TextBody,
                        ));
                        let (word, tone) = stance_tag(row.table);
                        line.spawn(tag(word, tone));
                    });
            }
        });
}

/// An Objectives row's two cells: what, and its `have / need`, or a Done
/// chip once only the hand-in is left, as the Jobs page reads it.
fn objective_cells(cells: &mut ChildSpawnerCommands, what: &str, count: &str, done: bool) {
    cells
        .spawn(table_cell(&OBJECTIVE_COLUMNS[0]))
        .with_child(cell_text(what, CellInkType::Body));
    let mut cell = cells.spawn(table_cell(&OBJECTIVE_COLUMNS[1]));
    if done {
        cell.with_child(state_chip("Done", StateChipType::Working));
    } else {
        cell.with_child(cell_text(count, CellInkType::Body));
    }
}
