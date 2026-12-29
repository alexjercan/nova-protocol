//! The Map's detail panel body: what the pick is, in either view.
//!
//! A pick reads a head (the icon the map draws it with, its name and its
//! code), an image well under it (a still of the picked body, or the pick's
//! icon at the mask's own size when it has no live body to film,
//! [`picture_body`]) and a few key values. A body heads with its
//! [`ContactName`], `Faction / Ship` with the faction dim, and its map code
//! dim at the right end. No pick reads a relation: the icon's tone does.
//!
//! A hull, a ship or a station in the stream, reads its Status, `Live` or
//! `Wreck` (neutralized or derelict). Every Local pick reads its Distance,
//! then `Closing` or `Opening` with the signed speed the lock HUD shows
//! ([`sight_closing_speed`]) while it and the player's ship both have a
//! physics velocity: a wreck, a rock and a station too. A speed that prints
//! as zero reads `Closing +0.0`. A Sectors station pick, from its label or
//! its cell's row, reads the same Status and motion as its Local pick while
//! the stream holds the station ([`LiveReading`]), and its Distance to its
//! cell's centre. A charted station the stream does not hold reads only
//! that Distance: no Status and no motion, as the chart holds no live state
//! and no velocity. A Sectors cell heads with its coordinates and its class
//! ([`SectorVisitType`]), or Not visited, reads its Distance, lists the
//! stations the player charted there (icon in the map's station tone,
//! `STN-n` and the name the chart knows, or the code alone), then the jobs
//! the player holds there (kind icon, `JOB-n` and job, Assigned or Done).
//! A station row selects its station as its map label does
//! ([`press_chart_mark`]); it sets no flight. The body holds no other verb
//! and no link to another page.
//!
//! A body a held job marks keeps its own head without a code, and shows the
//! job, the first by accept order ([`body_jobs`]), in a block under its key
//! values: a `Job` row (`JOB-n`, its kind and Assigned or Done), the job's
//! objective on its own line, its Reward and where it hands in. With
//! nothing picked the body is empty in either view.
//!
//! The sim is paused while the interface shows, so every value is static:
//! the body is respawned only when what it reads differs ([`PickView`]), and
//! [`MapRuntime`]'s `built` keeps the pick it drew, which the player view
//! reads ([`PickView::observe`]).
//!
//! Touch this module when changing what the detail panel shows for a pick.

use avian3d::prelude::LinearVelocity;
use bevy::{prelude::*, ui_widgets::Activate};
use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_gameplay::prelude::*;
use nova_hud::prelude::{sight_closing_speed, SectorVisitType, CLOSING_ZERO_MPS};
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{
    prelude::{
        block, block_header, cell_icon, cell_text, cell_title, detail_head, detail_sub, image_well,
        metrics, spawn_kv, state_chip, table_cell, table_row, tag, text, value_unit, CellInkType,
        ColumnWidthType, ImageWellType, Selected, StateChipType, TableColumn, TextRole,
    },
    screen::EdgeScrollCommands,
    theme::UiColorType,
    widget::ButtonCueType,
};

use super::{app::*, contacts::*, *};
use crate::{
    icons::{icon_node, BodyIconType, ChartIconType, InterfaceIcons, JobIconType},
    jobs::hand_in_name,
    observe::{FactView, MapCellJobView, MapDetailView, MapHeldJobView, MapStationRowView},
};

/// The job table's columns of a Sectors cell: the kind icon and the job,
/// the state.
const STACK_COLUMNS: [TableColumn; 2] = [
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(88.0)).end(),
];

/// The station table's columns of a Sectors cell: the icon, the code and
/// the name, then the row's `>`.
const STATION_COLUMNS: [TableColumn; 2] = [
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(24.0)).end(),
];

/// Side of the icon that leads a pick's head, in logical px.
const MAP_HEAD_ICON_PX: f32 = 16.0;

/// The `Name` prefix of a Sectors cell's job row: `MapMarkJob-0`.
pub const MAP_MARK_JOB_PREFIX: &str = "MapMarkJob-";
/// The `Name` of a Sectors cell's job table.
pub const MAP_MARK_JOBS: &str = "MapMarkJobs";
/// The `Name` prefix of a Sectors cell's station row:
/// `MapMarkStationSTN-2`.
pub const MAP_MARK_STATION_PREFIX: &str = "MapMarkStation";
/// The `Name` of a Sectors cell's station table.
pub const MAP_MARK_STATIONS: &str = "MapMarkStations";
/// The `Name` of the held-job block of a body a held job marks.
pub const MAP_HELD_JOB: &str = "MapHeldJob";
/// The `Name` prefix of the icon that leads a pick's head:
/// `MapDetailIcon<kind>`, `MapDetailIconAsteroid`.
pub const MAP_DETAIL_ICON_PREFIX: &str = "MapDetailIcon";
/// The `Name` of a pick's image well, under its head.
pub const MAP_DETAIL_WELL: &str = "MapDetailWell";

/// One key value of a pick: its label, its figure and the figure's unit.
type Fact = (&'static str, String, &'static str);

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

/// One held job of a Sectors cell.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MarkJobRowView {
    icon: JobIconType,
    /// `JOB-n  title`.
    title: String,
    state: (&'static str, StateChipType),
    /// The row Show on map lit ([`MapRuntime::chart_job`]).
    lit: bool,
}

/// One charted station of a Sectors cell.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MarkStationRowView {
    id: GeneratedBodyId,
    /// `STN-n`.
    code: String,
    /// The name the chart knows ([`chart_station_name`]); none: the row
    /// reads its code alone.
    name: Option<ContactName>,
    /// Its Sectors label's tone ([`map_station_color`]).
    tone: UiColorType,
}

/// A station row of a Sectors cell's detail: the station it selects.
#[derive(Component)]
pub(crate) struct MapMarkStationRow(GeneratedBodyId);

/// A pick's head after its icon.
#[derive(Clone, Debug, PartialEq)]
enum PickHeadType {
    /// A body: its name at title size, the faction dim before it, then its
    /// map code dim at the right end. A body a held job marks reads no code
    /// there: its Job row does. A charted station the chart knows no name
    /// for reads its code as its title.
    Body {
        name: Option<ContactName>,
        code: Option<String>,
    },
    /// A Sectors cell: its coordinates, its class dim, and Not visited.
    Cell {
        coords: String,
        class: String,
        chip: Option<(&'static str, StateChipType)>,
    },
}

/// The held job a body pick shows under its key values.
#[derive(Clone, Debug, PartialEq)]
struct HeldJobView {
    /// `JOB-n`.
    code: String,
    /// The job's kind word.
    kind: &'static str,
    /// Assigned or Done.
    state: (&'static str, StateChipType),
    /// The job's objective ([`job_title`]).
    objective: String,
    /// Reward and where it hands in.
    facts: Vec<Fact>,
}

/// What a pick shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PickView {
    icon: (PickIconType, UiColorType),
    head: PickHeadType,
    facts: Vec<Fact>,
    /// The held job of a body a job marks; none for any other pick.
    job: Option<HeldJobView>,
    /// A Sectors cell's charted stations, in found order; empty for any
    /// other pick.
    stations: Vec<MarkStationRowView>,
    /// A Sectors cell's held jobs; empty for any other pick.
    jobs: Vec<MarkJobRowView>,
    /// The live body the image well films; none: the well shows the icon.
    picture: Option<Entity>,
}

/// A pick's head words as drawn after its icon.
struct PickHeadWords<'a> {
    /// The title: a body's name, a charted station's code when the chart
    /// knows no name, or a cell's coordinates.
    title: &'a str,
    /// The dim words before the title: a body's `Faction /`.
    before: Option<String>,
    /// The dim words after the title: a body's map code or a cell's class.
    after: Option<String>,
    /// A cell's Not visited chip.
    chip: Option<(&'static str, StateChipType)>,
}

impl PickView {
    /// The head's words as [`spawn_pick`] draws them.
    fn head_words(&self) -> PickHeadWords<'_> {
        match &self.head {
            PickHeadType::Body { name, code } => match name {
                Some(name) => PickHeadWords {
                    title: name.body.as_str(),
                    before: name.faction.as_ref().map(|faction| format!("{faction} /")),
                    after: code.clone(),
                    chip: None,
                },
                None => PickHeadWords {
                    title: code.as_deref().unwrap_or_default(),
                    before: None,
                    after: None,
                    chip: None,
                },
            },
            PickHeadType::Cell {
                coords,
                class,
                chip,
            } => PickHeadWords {
                title: coords.as_str(),
                before: None,
                after: (!class.is_empty()).then(|| class.clone()),
                chip: *chip,
            },
        }
    }

    /// The pick as the player view reads it ([`crate::observe`]): the
    /// panel's printed words, never the well's picture, a station's id or
    /// an entity.
    pub(crate) fn observe(&self) -> MapDetailView {
        let PickHeadWords {
            title,
            before,
            after,
            chip,
        } = self.head_words();
        MapDetailView {
            icon: self.icon.0.word(),
            title: title.to_string(),
            faction: before,
            sub: after,
            chip: chip.map(|(word, _)| word),
            facts: self.facts.iter().map(fact_view).collect(),
            job: self.job.as_ref().map(|job| MapHeldJobView {
                code: job.code.clone(),
                kind: job.kind,
                state: job.state.0,
                objective: job.objective.clone(),
                facts: job.facts.iter().map(fact_view).collect(),
            }),
            stations: self
                .stations
                .iter()
                .map(|row| MapStationRowView {
                    row: mark_station_row_name(&row.code),
                    code: row.code.clone(),
                    name: row.name.as_ref().map(ToString::to_string),
                })
                .collect(),
            jobs: self
                .jobs
                .iter()
                .map(|row| MapCellJobView {
                    title: row.title.clone(),
                    state: row.state.0,
                    lit: row.lit,
                })
                .collect(),
        }
    }
}

/// A key value as its row prints it: the label, the figure and the unit.
fn fact_view((label, figure, unit): &Fact) -> FactView {
    FactView {
        label: (*label).to_string(),
        value: figure.clone(),
        unit: (*unit).to_string(),
        note: String::new(),
    }
}

/// The `Name` of a Sectors cell's station row: `MapMarkStationSTN-2`.
pub(crate) fn mark_station_row_name(code: &str) -> String {
    format!("{MAP_MARK_STATION_PREFIX}{code}")
}

/// What the body was last computed for, so it is computed again only on a
/// difference. The relation table is held by value: `expire_relations` writes it
/// every frame it holds a record, so its change tick says nothing.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct MapDetailBuild {
    chart_view: bool,
    selected: Option<Entity>,
    chart_selected: Option<MapChartMarkType>,
    relations: CivilizationRelations,
    second: u64,
    /// The body the well films: a body that despawns or leaves the stream
    /// rebuilds the body onto its icon.
    picture: Option<Entity>,
}

/// The facts the body reads beyond the selection.
struct DetailFacts<'a> {
    chart: &'a Chart,
    jobs: &'a Jobs,
    encounters: &'a Encounters,
    relations: &'a CivilizationRelations,
    items: Option<&'a GameItems>,
    /// The held jobs of each cell that holds one.
    stacks: &'a [ChartJobStack],
    now: f64,
    /// The player's position, in engine units.
    from: Option<Vec3>,
    edge: Option<Meters>,
    /// The player's hold, which makes a procurement or a recovery ready
    /// ([`Jobs::is_ready`]).
    hold: Option<&'a ShipInventory>,
    /// The job row Show on map lit.
    lit: Option<&'a JobId>,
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

/// A cell as a cell pick's head reads it: `4, -2, 0`.
fn sector_text(cell: SectorCoord) -> String {
    format!("{}, {}, {}", cell.x, cell.y, cell.z)
}

/// A live hull's Status key value: `Wreck` for a `dead` hull, else `Live`.
fn status_fact(dead: bool) -> Fact {
    (
        "Status",
        if dead { "Wreck" } else { "Live" }.to_string(),
        "",
    )
}

/// What the stream measures of a live body, which its Local pick and, for a
/// station, its Sectors pick read alike.
#[derive(Clone, Copy, Debug)]
struct LiveReading {
    /// A hull's wreck state ([`MapContact::wreck`]); none for a body that is
    /// no hull: it reads no Status.
    wreck: Option<bool>,
    /// Its closing speed in world units per second
    /// ([`sight_closing_speed`]); none while it or the player's ship has no
    /// measured velocity: it reads no motion.
    closing: Option<f32>,
}

impl LiveReading {
    /// A live body's key values: its Status, then `distance`, then its
    /// Closing or Opening.
    fn facts(self, distance: Vec<Fact>) -> Vec<Fact> {
        let mut facts: Vec<Fact> = self.wreck.map(status_fact).into_iter().collect();
        facts.extend(distance);
        facts.extend(self.closing.map(motion_fact));
        facts
    }
}

/// The `Closing` or `Opening` key value of a body closing at `closing`
/// world units per second, signed as the lock HUD prints it. A speed that
/// prints as zero, from either sign, reads `Closing +0.0`, never
/// `Opening -0.0`.
fn motion_fact(closing: f32) -> Fact {
    let closing = MetersPerSecond::from_engine(closing);
    let closing = if closing.get().abs() < CLOSING_ZERO_MPS {
        MetersPerSecond(0.0)
    } else {
        closing
    };
    let label = if closing.get() >= 0.0 {
        "Closing"
    } else {
        "Opening"
    };
    let shown = nova_ui::units::closing_speed(closing);
    let figure = shown.strip_suffix(" m/s").unwrap_or(&shown).to_string();
    (label, figure, "m/s")
}

/// The Distance key value of every pick, split into the figure and its
/// unit: `shown` is the shared distance policy's `128.40 km`.
fn distance_fact(shown: String) -> Fact {
    let (figure, unit) = match shown.split_once(' ') {
        Some((figure, "km")) => (figure.to_string(), "km"),
        Some((figure, "m")) => (figure.to_string(), "m"),
        _ => (shown, ""),
    };
    ("Distance", figure, unit)
}

impl DetailFacts<'_> {
    /// The Distance of a Sectors pick in `cell`, to the cell's centre;
    /// none while the player or the cell edge is unknown.
    fn distance(&self, cell: SectorCoord) -> Vec<Fact> {
        let (Some(from), Some(edge)) = (self.from, self.edge) else {
            return Vec::new();
        };
        let to = cell.centre(edge).to_engine();
        vec![distance_fact(nova_ui::units::distance(
            Meters::from_engine(from.distance(to)),
        ))]
    }

    /// The `JOB-n` of the held job `id`.
    fn code(&self, id: &JobId) -> String {
        self.jobs.mark_code(id).expect("a held job has a mark code")
    }

    /// A charted station's pick: its name as the chart knows it, its code,
    /// its Distance to its cell's centre and, while the stream holds it,
    /// its `live` Status and motion.
    fn station(&self, id: &GeneratedBodyId, code: String, live: Option<LiveReading>) -> PickView {
        let station = self.chart.station(id);
        PickView {
            icon: (
                PickIconType::Chart(ChartIconType::Station),
                station.map_or(UiColorType::TextSecondary, |station| {
                    map_station_color(station, self.relations, self.now)
                }),
            ),
            head: PickHeadType::Body {
                name: station.and_then(chart_station_name),
                code: Some(code),
            },
            facts: match live {
                Some(live) => live.facts(self.distance(id.origin)),
                None => self.distance(id.origin),
            },
            job: None,
            stations: Vec::new(),
            jobs: Vec::new(),
            picture: None,
        }
    }

    /// A Sectors mark's pick; `live` reads a station the stream holds.
    fn mark(
        &self,
        mark: &MapChartMarkType,
        live: impl FnOnce(&GeneratedBodyId) -> Option<LiveReading>,
    ) -> Option<PickView> {
        let code = chart_mark_code(self.chart, mark)?;
        Some(match mark {
            MapChartMarkType::Station(id) => self.station(id, code, live(id)),
            MapChartMarkType::Cell(cell) => self.cell(*cell),
        })
    }

    /// A Sectors cell's pick: its coordinates, its class or Not visited, its
    /// Distance, every station the player charted there, each reading its
    /// `STN-n`, and every job the player holds there, each reading its
    /// `JOB-n`. Only the chart's records list: no live body, no ship and no
    /// station the player has not found.
    fn cell(&self, cell: SectorCoord) -> PickView {
        let class = self
            .chart
            .cell(cell)
            .map(|visited| SectorVisitType::of(visited.planetoids, &visited.clusters));
        let jobs = self
            .stacks
            .iter()
            .find(|stack| stack.cell == cell)
            .map_or(&[][..], |stack| &stack.jobs)
            .iter()
            .map(|job| MarkJobRowView {
                icon: JobIconType::of(&job.kind),
                title: format!("{}  {}", self.code(&job.id), job_title(job, self.items)),
                state: held_state(self.jobs, job, self.hold),
                lit: self.lit == Some(&job.id),
            })
            .collect();
        let stations = self
            .chart
            .stations()
            .iter()
            .filter(|station| station.id.origin == cell)
            .map(|station| MarkStationRowView {
                id: station.id.clone(),
                code: self
                    .chart
                    .station_code(&station.id)
                    .expect("a charted station has a code"),
                name: chart_station_name(station),
                tone: map_station_color(station, self.relations, self.now),
            })
            .collect();
        PickView {
            icon: (
                PickIconType::Chart(ChartIconType::Sector),
                class.map_or(ChartIconType::Sector.color(), SectorVisitType::tone),
            ),
            head: PickHeadType::Cell {
                coords: sector_text(cell),
                class: class.map_or_else(String::new, |class| class.label().to_string()),
                chip: class
                    .is_none()
                    .then_some(("Not visited", StateChipType::Off)),
            },
            facts: self.distance(cell),
            job: None,
            stations,
            jobs,
            picture: None,
        }
    }

    /// A Local contact's pick: its live name and code, its `live` Status,
    /// its Distance and its `live` Closing or Opening. A body a held job
    /// marks reads no code in its head and shows the first job in its own
    /// block; a charted station lists no job.
    fn contact(
        &self,
        contact: &MapContact,
        body: Option<&GeneratedBodyId>,
        live: LiveReading,
    ) -> PickView {
        let station = body.filter(|id| self.chart.station(id).is_some());
        let held = match (station, body) {
            (None, Some(id)) => body_jobs(self.jobs, self.hold, id),
            _ => Vec::new(),
        };
        let facts = live.facts(vec![distance_fact(contact.range_text())]);
        let job = held.first().map(|job| HeldJobView {
            code: self.code(&job.id),
            kind: job.kind.name(),
            state: held_state(self.jobs, job, self.hold),
            objective: job_title(job, self.items),
            facts: vec![
                ("Reward", cr_digits(job.reward.total_cr().into()), "cr"),
                (
                    "Hand in at",
                    hand_in_name(self.chart, self.encounters, job),
                    "",
                ),
            ],
        });
        PickView {
            // The head leads with the blip's own icon and tone.
            icon: (PickIconType::Body(contact.body), contact.kind.color()),
            head: PickHeadType::Body {
                name: Some(contact.name.clone()),
                code: job.is_none().then(|| contact.code.clone()),
            },
            facts,
            job,
            stations: Vec::new(),
            jobs: Vec::new(),
            picture: None,
        }
    }
}

/// A charted station's name as the chart knows it: `Faction / Station`
/// while its civilization keeps it, else the name the player last saw
/// docked there; none for a station known by neither.
pub fn chart_station_name(station: &ChartStation) -> Option<ContactName> {
    // The chart finds only generated stations, and only the player renames
    // one, after a buy: an unowned one still carries its generated name.
    match station.civilization.filter(|_| !station.owned) {
        Some(civilization) => Some(ContactName::generated(
            civilization,
            HullIdentityType::Station,
        )),
        None => station.summary.as_ref().map(|summary| ContactName {
            faction: None,
            body: summary.name.clone(),
        }),
    }
}

/// Rebuild the detail body from the pick whenever what it reads changes:
/// the Local contact or the Sectors mark, the chart, the jobs, the player's
/// hold, the relations, the body the well films or the play second. A
/// Local pick and a Sectors station the stream holds read their Status and
/// their Closing or Opening off the same contact and velocities.
/// With no pick the body is empty (`None`). Respawns the body only on a
/// difference.
#[expect(
    clippy::too_many_arguments,
    reason = "the records the body reads, the player's hold and the body the well films"
)]
pub(crate) fn update_map_detail(
    mut commands: Commands,
    mut runtime: ResMut<MapRuntime>,
    contacts: MapContacts,
    (chart, jobs, encounters, clock, relations): (
        Res<Chart>,
        Res<Jobs>,
        Res<Encounters>,
        Res<WorldClock>,
        Res<CivilizationRelations>,
    ),
    (edge, items): (Option<Res<ChartSectorEdge>>, Option<Res<GameItems>>),
    q_player: Query<
        Option<&ShipInventory>,
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_hold: Query<Ref<ShipInventory>, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    q_body: Query<Entity, With<MapPanelBodyMarker>>,
    q_motion: Query<(&GlobalTransform, &LinearVelocity)>,
    icons: Res<InterfaceIcons>,
    bodies: PictureBodies,
) {
    let Ok(body) = q_body.single() else {
        if runtime.built.is_some() {
            runtime.built = None;
        }
        return;
    };
    if !runtime.active {
        return;
    }
    let player = contacts.player_frame();
    let hold = player.and_then(|(entity, _)| q_player.get(entity).ok().flatten());
    let build = MapDetailBuild {
        chart_view: runtime.chart,
        selected: runtime.selected,
        chart_selected: runtime.chart_selected.clone(),
        relations: relations.clone(),
        second: clock.play_seconds.max(0.0).floor() as u64,
        // A rig with no render assets has no picture to show.
        picture: runtime.picture.as_ref().and_then(|_| bodies.of(&runtime)),
    };
    if runtime
        .built
        .as_ref()
        .is_some_and(|(last, _)| *last == build)
        && !chart.is_changed()
        && !jobs.is_changed()
        && !encounters.is_changed()
        && !runtime.is_changed()
        && !q_hold.iter().any(|hold| hold.is_changed())
    {
        return;
    }
    let edge = edge.map(|edge| edge.0);
    let facts = DetailFacts {
        chart: &chart,
        jobs: &jobs,
        encounters: &encounters,
        relations: &relations,
        items: items.as_deref(),
        stacks: &runtime.chart_jobs,
        now: clock.play_seconds,
        from: player.map(|(_, from)| from),
        edge,
        hold,
        lit: runtime.chart_job.as_ref(),
    };
    let read = |contact: &MapContact| LiveReading {
        wreck: matches!(contact.body, BodyIconType::Ship | BodyIconType::Station)
            .then_some(contact.wreck),
        closing: player.and_then(|(player, _)| {
            let (ship_at, ship_vel) = q_motion.get(player).ok()?;
            let (target_at, target_vel) = q_motion.get(contact.entity).ok()?;
            sight_closing_speed(
                ship_at.translation(),
                **ship_vel,
                target_at.translation(),
                **target_vel,
            )
        }),
    };
    let pick = if runtime.chart {
        runtime.chart_selected.as_ref().and_then(|mark| {
            facts.mark(mark, |id| {
                contacts
                    .collect()
                    .iter()
                    .find(|contact| {
                        contact.body == BodyIconType::Station
                            && contacts
                                .generated
                                .get(contact.entity)
                                .is_ok_and(|each| each == id)
                    })
                    .map(read)
            })
        })
    } else {
        runtime.selected.and_then(|selected| {
            let contact = contacts
                .collect()
                .into_iter()
                .find(|contact| contact.entity == selected)?;
            let body = contacts.generated.get(selected).ok();
            Some(facts.contact(&contact, body, read(&contact)))
        })
    };
    let view = pick.map(|pick| PickView {
        picture: build.picture,
        ..pick
    });
    if runtime
        .built
        .as_ref()
        .is_some_and(|(_, last)| *last == view)
    {
        runtime.built = Some((build, view));
        return;
    }
    commands
        .entity(body)
        .despawn_scrolled()
        .with_children(|panel| {
            if let Some(pick) = &view {
                spawn_pick(panel, pick, &icons, runtime.picture.as_ref());
            }
        });
    runtime.built = Some((build, view));
}

/// A pick's head, image well, key values, a body's held job and a Sectors
/// cell's charted stations, then its held jobs. The head leads with the pick's icon, named
/// `MapDetailIcon<kind>`. The well, [`MAP_DETAIL_WELL`], shows the pick
/// camera's `picture` while the pick has a body to film, else the same icon
/// at the well's size.
fn spawn_pick(
    panel: &mut ChildSpawnerCommands,
    pick: &PickView,
    icons: &InterfaceIcons,
    picture: Option<&Handle<Image>>,
) {
    let PickHeadWords {
        title,
        before,
        after,
        chip,
    } = pick.head_words();
    let mut head = panel.spawn(detail_head(title, ""));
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
    let mut lead = vec![glyph];
    if let Some(faction) = before {
        lead.push(head.commands().spawn(detail_sub(faction)).id());
    }
    head.insert_children(0, &lead);
    let body = matches!(pick.head, PickHeadType::Body { .. });
    head.with_children(|head| {
        if let Some(after) = after {
            let mut sub = head.spawn(detail_sub(after));
            // A body's code stands at the right end, apart from its name.
            if body {
                sub.insert(Node {
                    margin: UiRect::left(Val::Auto),
                    ..default()
                });
            }
        }
        if let Some((word, state)) = chip {
            head.spawn(state_chip(word, state));
        }
    });
    panel.spawn((
        MapPartType::Well,
        Name::new(MAP_DETAIL_WELL),
        image_well(well),
    ));
    panel
        .spawn(Node {
            flex_direction: FlexDirection::Column,
            flex_shrink: 0.0,
            ..default()
        })
        .with_children(|list| {
            for (label, figure, unit) in &pick.facts {
                spawn_kv(list, label, value_unit(figure.clone(), unit));
            }
        });
    if let Some(job) = &pick.job {
        spawn_held_job(panel, job);
    }
    if !pick.stations.is_empty() {
        panel
            .spawn((Name::new(MAP_MARK_STATIONS), block()))
            .with_children(|block| {
                block.spawn(block_header("Stations", ""));
                for row in &pick.stations {
                    spawn_mark_station_row(block, row, icons);
                }
            });
    }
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
}

/// A body's held job, [`MAP_HELD_JOB`]: a `Job` row with its `JOB-n`, kind
/// and state, the objective on its own line, then its Reward and where it
/// hands in.
fn spawn_held_job(panel: &mut ChildSpawnerCommands, job: &HeldJobView) {
    panel
        .spawn((Name::new(MAP_HELD_JOB), block()))
        .with_children(|block| {
            spawn_kv(
                block,
                "Job",
                Node {
                    flex_direction: FlexDirection::Row,
                    flex_wrap: FlexWrap::Wrap,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::FlexEnd,
                    column_gap: px(metrics::GAP),
                    ..default()
                },
            )
            .with_children(|line| {
                line.spawn(text(job.code.clone(), TextRole::Value));
                line.spawn(tag(job.kind, UiColorType::Accent));
                line.spawn(state_chip(job.state.0, job.state.1));
            });
            block.spawn((
                text(job.objective.clone(), TextRole::Body),
                TextLayout::new(Justify::Left, LineBreak::WordBoundary),
            ));
            for (label, figure, unit) in &job.facts {
                spawn_kv(block, label, value_unit(figure.clone(), unit));
            }
        });
}

/// One held job of a Sectors cell, [`MAP_MARK_JOB_PREFIX`]`<index>`: its kind icon
/// and title, and its state. The row takes no press; Show on map's row is lit.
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
    });
}

/// One charted station of a Sectors cell,
/// [`MAP_MARK_STATION_PREFIX`]`<code>`: its icon in its Sectors label's tone,
/// its `STN-n`, the name the chart knows, then `>`. A press selects the
/// station as its map label does.
fn spawn_mark_station_row(
    block: &mut ChildSpawnerCommands,
    row: &MarkStationRowView,
    icons: &InterfaceIcons,
) {
    block
        .spawn((
            Name::new(mark_station_row_name(&row.code)),
            MapMarkStationRow(row.id.clone()),
            table_row(),
            // The press handler cues the selection, as a label's does.
            ButtonCueType::Owned,
        ))
        .observe(on_map_station_row)
        .with_children(|cells| {
            cells
                .spawn(table_cell(&STATION_COLUMNS[0]))
                .with_children(|cell| {
                    cell.spawn(cell_icon(icons.chart(ChartIconType::Station), row.tone));
                    cell.spawn(cell_text(row.code.clone(), CellInkType::Bright));
                    if let Some(name) = &row.name {
                        cell.spawn(cell_title(name.to_string(), CellInkType::Body));
                    }
                });
            cells
                .spawn(table_cell(&STATION_COLUMNS[1]))
                .with_child(cell_text(">", CellInkType::Dim));
        });
}

/// Select a station row's station through its map label's press
/// ([`press_chart_mark`]).
fn on_map_station_row(
    activate: On<Activate>,
    q_row: Query<&MapMarkStationRow>,
    mut runtime: ResMut<MapRuntime>,
    mut q_camera: Query<&mut MapOrbit, With<MapCameraMarker>>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(MapMarkStationRow(id)) = q_row.get(activate.entity) else {
        return;
    };
    press_chart_mark(
        &mut runtime,
        &mut q_camera,
        &MapChartMarkType::Station(id.clone()),
        &mut commands,
        bank.as_deref(),
    );
}
