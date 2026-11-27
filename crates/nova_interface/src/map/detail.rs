//! The Map's detail panel body: what the pick is, in either view.
//!
//! A pick reads a head (its code, its name, a kind tag and a Living or Dead
//! chip), a few key values (Sector, Distance, Route, Standing, Found or
//! Visited, a job's Reward, a contact's Bearing and Objective), then Open in
//! rows that switch to the page that owns the thing with it already picked:
//! Stations for the docked or an owned station only, Jobs for the jobs about
//! it, Ships for the ships kept there. A living station a civilization keeps
//! adds a Fines section with Pay fine ([`fine_rows`]). With nothing picked
//! the body reads Objectives, whose job rows pick the job's mark in the
//! Sectors view, and Standing ([`standing_rows`]).
//!
//! The sim is paused while the interface shows, so every value is static:
//! the body is respawned only when what it reads differs
//! ([`MapDetailView`]).
//!
//! Touch this module when changing what the detail panel shows for a pick.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_gameplay::prelude::*;
use nova_ship::prelude::{DockedShip, DockingConnection};
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{
    prelude::{
        block, block_header, button, cell_text, detail_head, detail_sub, dim_line, metrics,
        spawn_kv, state_chip, table_cell, table_row, tag, text, value_unit, value_unit_toned,
        ButtonCueType, ButtonSpec, CellInkType, ColumnWidthType, Short, StateChipType, TableColumn,
        TableRow, TextRole, VerbGate,
    },
    theme::UiColorType,
};
use nova_world_base::prelude::{standing, StationLedgers};

use super::{app::*, contacts::*, *};
use crate::{
    icons::ChartIconType,
    jobs::{JobsPickType, JobsRuntime},
    pane::{gated_verb, InterfacePaneType},
    ships::{ShipJobFilterType, ShipsRuntime},
    stations::{stance_tag, StationPickType, StationsRuntime},
};

/// The Open in table's columns: what, how many, the verb.
const OPEN_COLUMNS: [TableColumn; 3] = [
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(48.0)).end(),
    TableColumn::new("", ColumnWidthType::Px(96.0)).end(),
];

/// The Objectives table's columns: the job, its count.
const OBJECTIVE_COLUMNS: [TableColumn; 2] = [
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(72.0)).end(),
];

/// The Fines table's columns: the civilization, the fine, Pay fine.
const FINE_COLUMNS: [TableColumn; 3] = [
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(88.0)).end(),
    TableColumn::new("", ColumnWidthType::Px(96.0)).end(),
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
/// The `Name` of the Open in row's Jobs button.
pub const MAP_OPEN_JOBS: &str = "MapOpenJobs";
/// The `Name` of the Open in row's Ships button.
pub const MAP_OPEN_SHIPS: &str = "MapOpenShips";

/// One key value of a pick.
#[derive(Clone, Debug, PartialEq)]
enum FactValueType {
    /// A figure and its unit.
    Figure(String, &'static str),
    /// A tag word in its tone.
    Tag(&'static str, UiColorType),
}

/// Where an Open in row's button goes.
#[derive(Clone, Debug, PartialEq)]
enum OpenLinkType {
    /// Stations, with the station picked.
    Stations(StationPickType),
    /// Jobs, with the job picked, or the first row.
    Jobs(Option<JobId>),
    /// Ships, filtered to the station.
    Ships(Option<GeneratedBodyId>),
}

/// One Open in row.
#[derive(Clone, Debug, PartialEq)]
struct OpenRowView {
    label: &'static str,
    count: String,
    verb: &'static str,
    name: &'static str,
    link: OpenLinkType,
    ready: bool,
}

/// What a pick shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PickView {
    code: String,
    name: String,
    kind: (&'static str, UiColorType),
    owned: bool,
    chip: Option<(&'static str, StateChipType)>,
    facts: Vec<(&'static str, FactValueType)>,
    open: Vec<OpenRowView>,
    fines: Vec<FineRowView>,
}

/// One Objectives row.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ObjectiveRowView {
    /// A held job: it picks the job's mark. `met` once its work is done.
    Job {
        id: JobId,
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
    /// Nothing picked: Objectives and Standing.
    Overview {
        goal: Option<String>,
        objectives: Vec<ObjectiveRowView>,
        standing: Vec<StandingRowView>,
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
    own_credits: u32,
    second: u64,
}

/// The facts the body reads beyond the selection.
struct DetailFacts<'a> {
    chart: &'a Chart,
    jobs: &'a Jobs,
    stances: &'a CivilizationStances,
    ledgers: Option<&'a StationLedgers>,
    items: Option<&'a GameItems>,
    live: &'a [(GeneratedBodyId, ChartStationLive)],
    now: f64,
    /// The player's position, in engine units, and its cell.
    from: Option<(Vec3, SectorCoord)>,
    edge: Option<Meters>,
    docked_at: Option<&'a GeneratedBodyId>,
    own_credits: u32,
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
        let posting = live_of(self.live, station).posting;
        (
            held.len() as u32 + posting,
            held.first().map(|job| job.id.clone()),
        )
    }

    /// A station's pick: Living or Dead, Owned, its place, Standing and
    /// Found, the Open in rows and, living and kept by a civilization, its
    /// Fines.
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
        let mut open = Vec::new();
        if let Some(pick) = station_link(id, owned, self.docked_at) {
            open.push(OpenRowView {
                label: "Station",
                count: "-".to_string(),
                verb: "Stations",
                name: MAP_OPEN_STATIONS,
                link: OpenLinkType::Stations(pick),
                ready: true,
            });
        }
        let (jobs, first) = self.jobs_about(id);
        open.push(OpenRowView {
            label: "Jobs here",
            count: jobs.to_string(),
            verb: "Jobs",
            name: MAP_OPEN_JOBS,
            link: OpenLinkType::Jobs(first),
            ready: jobs > 0,
        });
        let ships = if owned {
            self.ledgers
                .and_then(|ledgers| ledgers.get(id))
                .map_or(0, |ledger| ledger.workers.len())
        } else {
            0
        };
        open.push(OpenRowView {
            label: "Your ships here",
            count: ships.to_string(),
            verb: "Ships",
            name: MAP_OPEN_SHIPS,
            link: OpenLinkType::Ships(Some(id.clone())),
            ready: ships > 0,
        });
        let fines = civilization.map_or_else(Vec::new, |civilization| {
            fine_rows(
                self.stances,
                civilization,
                self.docked_at == Some(id),
                self.own_credits,
            )
        });
        PickView {
            code,
            name,
            kind: ("Station", UiColorType::Text),
            owned,
            chip: Some(if derelict {
                ("Dead", StateChipType::Off)
            } else {
                ("Living", StateChipType::Working)
            }),
            facts,
            open,
            fines,
        }
    }

    /// A Sectors mark's pick.
    fn mark(&self, mark: &MapChartMarkType) -> Option<PickView> {
        let code = chart_mark_code(self.chart, self.jobs, mark)?;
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
                PickView {
                    code: sector_text(*cell),
                    name,
                    kind: ("Sector", UiColorType::Text),
                    owned: false,
                    chip: visited
                        .is_none()
                        .then_some(("Not visited", StateChipType::Off)),
                    facts,
                    open: Vec::new(),
                    fines: Vec::new(),
                }
            }
            MapChartMarkType::Wreck(id) => {
                let mut facts = self.place(id.origin, None);
                if let Some(wreck) = self.chart.wreck(id) {
                    facts.push((
                        "Found",
                        FactValueType::Figure(play_time_text(wreck.found_at), ""),
                    ));
                }
                PickView {
                    code,
                    name: String::new(),
                    kind: ("Wreck", ChartIconType::Wreck.color()),
                    owned: false,
                    chip: None,
                    facts,
                    open: Vec::new(),
                    fines: Vec::new(),
                }
            }
            MapChartMarkType::Job(id) => {
                let job = self.jobs.job(id)?;
                let mut facts = self.place(job_cell(job), None);
                facts.push((
                    "Reward",
                    FactValueType::Figure(cr_digits(job.reward.total_cr().into()), "cr"),
                ));
                PickView {
                    code,
                    name: job_title(job, self.items),
                    kind: ("Job", ChartIconType::Job.color()),
                    owned: false,
                    chip: self
                        .jobs
                        .is_done(id)
                        .then_some(("Done", StateChipType::Working)),
                    facts,
                    open: vec![OpenRowView {
                        label: "Job",
                        count: "-".to_string(),
                        verb: "Jobs",
                        name: MAP_OPEN_JOBS,
                        link: OpenLinkType::Jobs(Some(id.clone())),
                        ready: true,
                    }],
                    fines: Vec::new(),
                }
            }
        })
    }

    /// A Local contact's pick: a charted station reads its station pick with
    /// its live range and bearing; anything else its kind, range and
    /// bearing, and the objective it wears.
    fn contact(&self, contact: &MapContact, body: Option<&GeneratedBodyId>) -> PickView {
        let bearing = contact.bearing_text();
        let mut view = match body.filter(|id| self.chart.station(id).is_some()) {
            Some(id) => self.station(id, contact.code.clone(), Some(contact.world_pos)),
            None => PickView {
                code: contact.code.clone(),
                name: contact.name.clone(),
                kind: (contact.kind.label(), contact.kind.color()),
                owned: false,
                chip: None,
                facts: vec![("Distance", distance_fact(contact.range_text()))],
                open: Vec::new(),
                fines: Vec::new(),
            },
        };
        if view.name.is_empty() {
            view.name.clone_from(&contact.name);
        }
        if let Some(bearing) = bearing {
            view.facts
                .push(("Bearing", FactValueType::Figure(bearing, "")));
        }
        if let Some(label) = &contact.marker {
            view.facts
                .push(("Objective", FactValueType::Figure(label.clone(), "")));
        }
        view
    }

    /// The overview: the open objectives and every civilization's standing.
    fn overview(
        &self,
        hold: Option<&ShipInventory>,
        progress: &GoalProgress,
        record: &GoalRecord,
    ) -> MapDetailView {
        let objectives = open_objectives(self.chart, self.jobs, self.items, hold, progress, record);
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
                    id: id.clone(),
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
        MapDetailView::Overview {
            goal,
            objectives: rows,
            standing: standing_rows(self.chart, self.jobs, self.stances, self.now),
        }
    }
}

/// Rebuild the detail body from the pick whenever what it reads changes:
/// the Local contact or the Sectors mark, the chart, the jobs, the stances,
/// the dock, the balance or the play second. Respawns the body only on a
/// difference.
#[expect(
    clippy::too_many_arguments,
    reason = "the records the body reads, the dock and the balance its verbs read"
)]
pub(crate) fn update_map_detail(
    mut commands: Commands,
    runtime: Res<MapRuntime>,
    contacts: MapContacts,
    (chart, jobs, clock, stances): (
        Res<Chart>,
        Res<Jobs>,
        Res<WorldClock>,
        Res<CivilizationStances>,
    ),
    (progress, record): (Res<GoalProgress>, Res<GoalRecord>),
    (edge, ledgers, items): (
        Option<Res<ChartSectorEdge>>,
        Option<Res<StationLedgers>>,
        Option<Res<GameItems>>,
    ),
    q_player: Query<
        (
            Option<&DockedShip>,
            Option<&ShipCredits>,
            Option<&ShipInventory>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_connections: Query<&DockingConnection>,
    q_body_id: Query<&GeneratedBodyId>,
    q_body: Query<Entity, With<MapPanelBodyMarker>>,
    mut built: Local<Option<(MapDetailBuild, MapDetailView)>>,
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
            .zip(docked.and_then(|(docked, ..)| docked))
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
        own_credits: docked
            .and_then(|(_, credits, _)| credits)
            .map_or(0, |credits| credits.0),
        second: clock.play_seconds.max(0.0).floor() as u64,
    };
    if built.as_ref().is_some_and(|(last, _)| *last == build)
        && !chart.is_changed()
        && !jobs.is_changed()
        && !runtime.is_changed()
        && !ledgers.as_ref().is_some_and(Res::is_changed)
    {
        return;
    }
    let edge = edge.map(|edge| edge.0);
    let facts = DetailFacts {
        chart: &chart,
        jobs: &jobs,
        stances: &stances,
        ledgers: ledgers.as_deref(),
        items: items.as_deref(),
        live: &runtime.chart_live,
        now: clock.play_seconds,
        from: player.zip(edge).map(|((_, from, _), edge)| {
            (
                from,
                SectorCoord::containing(Meters3::from_engine(from), edge),
            )
        }),
        edge,
        docked_at: build.docked_at.as_ref(),
        own_credits: build.own_credits,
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
        Some(pick) => MapDetailView::Pick(pick),
        None => facts.overview(docked.and_then(|(.., hold)| hold), &progress, &record),
    };
    if built.as_ref().is_some_and(|(_, last)| *last == view) {
        *built = Some((build, view));
        return;
    }
    commands
        .entity(body)
        .despawn_related::<Children>()
        .with_children(|panel| match &view {
            MapDetailView::Pick(pick) => spawn_pick(panel, pick),
            MapDetailView::Overview {
                goal,
                objectives,
                standing,
            } => spawn_overview(panel, goal.as_deref(), objectives, standing),
        });
    *built = Some((build, view));
}

/// A pick's head, key values, Open in rows and Fines.
fn spawn_pick(panel: &mut ChildSpawnerCommands, pick: &PickView) {
    panel
        .spawn(detail_head(&pick.code, ""))
        .with_children(|head| {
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
        });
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
                }
            }
        });
    if !pick.open.is_empty() {
        panel.spawn(block()).with_children(|block| {
            block.spawn(block_header("Open in", ""));
            for row in &pick.open {
                spawn_open_row(block, row);
            }
        });
    }
    if !pick.fines.is_empty() {
        panel.spawn(block()).with_children(|block| {
            block.spawn(block_header("Fines", ""));
            for (index, row) in pick.fines.iter().enumerate() {
                spawn_fine_row(block, index, row);
            }
        });
    }
}

/// One Open in row: its label, its count and the verb that opens the page.
fn spawn_open_row(block: &mut ChildSpawnerCommands, row: &OpenRowView) {
    let mut line = block.spawn(table_row());
    if !row.ready {
        line.insert(TableRow { muted: true });
    }
    line.with_children(|cells| {
        cells
            .spawn(table_cell(&OPEN_COLUMNS[0]))
            .with_child(cell_text(row.label, CellInkType::Body));
        let ink = if row.count == "-" {
            CellInkType::Dim
        } else {
            CellInkType::Body
        };
        cells
            .spawn(table_cell(&OPEN_COLUMNS[1]))
            .with_child(cell_text(row.count.clone(), ink));
        cells
            .spawn(table_cell(&OPEN_COLUMNS[2]))
            .with_children(|cell| {
                let gate = if row.ready {
                    VerbGate::Ready
                } else {
                    VerbGate::Disabled
                };
                let link = row.link.clone();
                gated_verb(cell, row.name.to_string(), ButtonSpec::row(row.verb), gate).observe(
                    move |_activate: On<Activate>,
                          mut pane: ResMut<InterfacePaneType>,
                          mut stations: ResMut<StationsRuntime>,
                          mut jobs: ResMut<JobsRuntime>,
                          mut ships: ResMut<ShipsRuntime>,
                          bank: Option<Res<SoundBank<UiSfx>>>,
                          mut commands: Commands| {
                        match &link {
                            OpenLinkType::Stations(pick) => {
                                stations.picked = Some(pick.clone());
                                *pane = InterfacePaneType::Stations;
                            }
                            OpenLinkType::Jobs(job) => {
                                if let Some(job) = job {
                                    jobs.picked = Some(JobsPickType::Job(job.clone()));
                                }
                                *pane = InterfacePaneType::Jobs;
                            }
                            OpenLinkType::Ships(station) => {
                                ships.show(ShipJobFilterType::All, station.clone());
                                *pane = InterfacePaneType::Ships;
                            }
                        }
                        play_menu_select(&mut commands, bank.as_deref());
                    },
                );
            });
    });
}

/// One Fines row: the civilization, its fine, red while short, and Pay fine.
fn spawn_fine_row(block: &mut ChildSpawnerCommands, index: usize, row: &FineRowView) {
    block
        .spawn((Name::new(format!("MapStanceRow-{index}")), table_row()))
        .with_children(|cells| {
            cells
                .spawn(table_cell(&FINE_COLUMNS[0]))
                .with_child(cell_text(row.civilization.name(), CellInkType::Body));
            cells.spawn(table_cell(&FINE_COLUMNS[1])).with_child((
                value_unit_toned(cr_digits(u64::from(row.fine)), "cr", UiColorType::TextBody),
                Short(row.short),
            ));
            cells
                .spawn(table_cell(&FINE_COLUMNS[2]))
                .with_children(|cell| {
                    cell.spawn((
                        Name::new(format!("MapStancePayFine-{index}")),
                        button(ButtonSpec::row("Pay fine")),
                        ButtonCueType::Owned,
                        row.gate.clone(),
                    ))
                    .observe(on_pay_fine_button(row.civilization));
                });
        });
}

/// Nothing picked: Objectives, then Standing.
fn spawn_overview(
    panel: &mut ChildSpawnerCommands,
    goal: Option<&str>,
    objectives: &[ObjectiveRowView],
    standing: &[StandingRowView],
) {
    panel
        .spawn((Name::new(MAP_OBJECTIVES), block()))
        .with_children(|block| {
            block.spawn(block_header("Objectives", objectives.len().to_string()));
            for row in objectives {
                match row {
                    ObjectiveRowView::Job {
                        id,
                        code,
                        title,
                        count,
                        met,
                    } => {
                        let mark = MapChartMarkType::Job(id.clone());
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
    if standing.is_empty() {
        return;
    }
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
                for detail in &row.details {
                    block.spawn(dim_line(detail));
                }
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
