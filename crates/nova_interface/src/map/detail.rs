//! The Map's detail panel body: what the pick is, in either view.
//!
//! A pick reads a head (the icon the map draws it with, its code and its
//! name), an image well under it (a still of the picked body, or the pick's
//! icon at the mask's own size when it has no live body to film,
//! [`picture_body`]) and a few key values: Distance for every pick, and in
//! Local the Relation of a living station, not the player's, that a
//! civilization keeps. Sectors omits that Relation: the station's mark tone
//! and the legend already say it. A neutralized ship's head adds a
//! `Neutralized` tag. A Sectors cell heads with its coordinates and its
//! class ([`SectorVisitType`]), or Not visited, reads its Distance, and
//! lists the jobs the player holds there (kind icon, `JOB-n` and job,
//! Assigned or Done, and a Jobs verb that picks the job). The Map holds no
//! diplomacy verb and no link to another page beyond a job row's Jobs verb.
//!
//! A body a held job marks heads with the job, the first by accept order
//! ([`body_jobs`]): `JOB-n`, its title, its kind and Assigned or Done; the
//! body moves to a Target row with its stance tag, and the job adds its
//! Reward and where it hands in. With nothing picked the body is empty in
//! either view.
//!
//! The sim is paused while the interface shows, so every value is static:
//! the body is respawned only when what it reads differs ([`PickView`]).
//!
//! Touch this module when changing what the detail panel shows for a pick.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_events::prelude::{GeneratedBodyId, SectorCoord};
use nova_gameplay::prelude::*;
use nova_sound::prelude::{SoundBank, UiSfx};
use nova_ui::{
    prelude::{
        block, block_header, cell_icon, cell_title, detail_head, detail_sub, image_well, metrics,
        spawn_kv, state_chip, table_cell, table_row, tag, text, value_unit, ButtonSpec,
        CellInkType, ColumnWidthType, ImageWellType, Selected, StateChipType, TableColumn,
        TextRole, VerbGate,
    },
    theme::UiColorType,
};
use nova_world_base::prelude::standing;

use super::{app::*, contacts::*, *};
use crate::{
    icons::{icon_node, BodyIconType, ChartIconType, InterfaceIcons, JobIconType},
    jobs::{hand_in_name, JobsPickType, JobsRuntime},
    pane::{gated_verb, InterfacePaneType},
    stations::stance_tag,
};

/// The job table's columns of a Sectors cell: the kind icon and the job,
/// the state, the verb.
const STACK_COLUMNS: [TableColumn; 3] = [
    TableColumn::new("", ColumnWidthType::Share(1.0)),
    TableColumn::new("", ColumnWidthType::Px(88.0)),
    TableColumn::new("", ColumnWidthType::Px(64.0)).end(),
];

/// Side of the icon that leads a pick's head, in logical px.
const MAP_HEAD_ICON_PX: f32 = 16.0;

/// The `Name` prefix of the Jobs verb of a Sectors cell's job row:
/// `MapMarkJobOpen-0`.
pub const MAP_MARK_JOB_OPEN_PREFIX: &str = "MapMarkJobOpen-";
/// The `Name` prefix of a Sectors cell's job row: `MapMarkJob-0`.
pub const MAP_MARK_JOB_PREFIX: &str = "MapMarkJob-";
/// The `Name` of a Sectors cell's job table.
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
    id: JobId,
    icon: JobIconType,
    /// `JOB-n  title`.
    title: String,
    state: (&'static str, StateChipType),
    /// The row Show on map lit ([`MapRuntime::chart_job`]).
    lit: bool,
}

/// What a pick shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct PickView {
    icon: (PickIconType, UiColorType),
    code: String,
    name: String,
    /// The head's tag: a held job's kind, or `Neutralized` for a neutralized
    /// ship.
    tag: Option<(&'static str, UiColorType)>,
    chip: Option<(&'static str, StateChipType)>,
    facts: Vec<(&'static str, FactValueType)>,
    /// A Sectors cell's held jobs; empty for any other pick.
    jobs: Vec<MarkJobRowView>,
    /// The live body the image well films; none: the well shows the icon.
    picture: Option<Entity>,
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
    stances: &'a CivilizationStances,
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

/// A distance as the Distance value reads it, split into the figure and
/// its unit: `shown` is the shared distance policy's `128.40 km`.
fn distance_fact(shown: String) -> FactValueType {
    match shown.split_once(' ') {
        Some((figure, "km")) => FactValueType::Figure(figure.to_string(), "km"),
        Some((figure, "m")) => FactValueType::Figure(figure.to_string(), "m"),
        _ => FactValueType::Figure(shown, ""),
    }
}

impl DetailFacts<'_> {
    /// The Distance of a thing in `cell`, at `at` when it is known live,
    /// else at the cell's centre; none while the player or the cell edge is
    /// unknown.
    fn distance(&self, cell: SectorCoord, at: Option<Vec3>) -> Vec<(&'static str, FactValueType)> {
        let (Some(from), Some(edge)) = (self.from, self.edge) else {
            return Vec::new();
        };
        let to = at.unwrap_or_else(|| cell.centre(edge).to_engine());
        vec![(
            "Distance",
            distance_fact(nova_ui::units::distance(Meters::from_engine(
                from.distance(to),
            ))),
        )]
    }

    /// The `JOB-n` of the held job `id`.
    fn code(&self, id: &JobId) -> String {
        self.jobs.mark_code(id).expect("a held job has a mark code")
    }

    /// A station's pick: its code and name and its Distance.
    fn station(&self, id: &GeneratedBodyId, code: String, at: Option<Vec3>) -> PickView {
        let station = self.chart.station(id);
        let name = station
            .and_then(|station| station.summary.as_ref())
            .map_or_else(String::new, |summary| summary.name.clone());
        PickView {
            icon: (
                PickIconType::Chart(ChartIconType::Station),
                station.map_or(UiColorType::TextSecondary, |station| {
                    map_station_color(station, self.stances, self.now)
                }),
            ),
            code,
            name,
            tag: None,
            chip: None,
            facts: self.distance(id.origin, at),
            jobs: Vec::new(),
            picture: None,
        }
    }

    /// A Sectors mark's pick.
    fn mark(&self, mark: &MapChartMarkType) -> Option<PickView> {
        let code = chart_mark_code(self.chart, mark)?;
        Some(match mark {
            MapChartMarkType::Station(id) => self.station(id, code, None),
            MapChartMarkType::Cell(cell) => self.cell(*cell),
        })
    }

    /// A Sectors cell's pick: its coordinates, its class or Not visited, its
    /// Distance, and every job the player holds there, each reading its
    /// `JOB-n` with a Jobs verb that picks it.
    fn cell(&self, cell: SectorCoord) -> PickView {
        let class = self
            .chart
            .cell(cell)
            .map(|visited| SectorVisitType::of(&visited.clusters));
        let jobs = self
            .stacks
            .iter()
            .find(|stack| stack.cell == cell)
            .map_or(&[][..], |stack| &stack.jobs)
            .iter()
            .map(|entry| MarkJobRowView {
                id: entry.job.id.clone(),
                icon: JobIconType::of(&entry.job.kind),
                title: format!(
                    "{}  {}",
                    self.code(&entry.job.id),
                    job_title(&entry.job, self.items)
                ),
                state: match entry.state {
                    ChartJobStateType::Assigned => ("Assigned", StateChipType::Nav),
                    ChartJobStateType::Done => ("Done", StateChipType::Working),
                },
                lit: self.lit == Some(&entry.job.id),
            })
            .collect();
        PickView {
            icon: (
                PickIconType::Chart(ChartIconType::Sector),
                class.map_or(ChartIconType::Sector.color(), SectorVisitType::tone),
            ),
            code: sector_text(cell),
            name: class.map_or_else(String::new, |class| class.label().to_string()),
            tag: None,
            chip: class
                .is_none()
                .then_some(("Not visited", StateChipType::Off)),
            facts: self.distance(cell, None),
            jobs,
            picture: None,
        }
    }

    /// A Local contact's pick: a charted station reads its station pick at
    /// its live range, then its Relation while it is living, not the
    /// player's, and a civilization keeps it; a body a held job marks heads
    /// with the first job and reads its Target, range, the job's Reward and
    /// where it hands in; anything else its range, with a `Neutralized` tag
    /// on a neutralized ship.
    fn contact(&self, contact: &MapContact, body: Option<&GeneratedBodyId>) -> PickView {
        let station = body.filter(|id| self.chart.station(id).is_some());
        let held = match (station, body) {
            (None, Some(id)) => body_jobs(self.jobs, self.hold, id),
            _ => Vec::new(),
        };
        let mut view = match (station, held.first()) {
            (Some(id), _) => {
                let mut view = self.station(id, contact.code.clone(), Some(contact.world_pos));
                let civilization = self
                    .chart
                    .station(id)
                    .filter(|station| !station.derelict && !station.owned)
                    .and_then(|station| station.civilization);
                if let Some(civilization) = civilization {
                    let (word, tone) =
                        stance_tag(standing(self.stances, &civilization, self.now).effective);
                    view.facts
                        .push(("Relation", FactValueType::Tag(word, tone)));
                }
                view
            }
            (None, Some(job)) => PickView {
                icon: (PickIconType::Body(contact.body), contact.kind.color()),
                code: self.code(&job.id),
                name: job_title(job, self.items),
                tag: Some((job.kind.display_name(), UiColorType::Accent)),
                chip: Some(held_state(self.jobs, job, self.hold)),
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
                picture: None,
            },
            (None, None) => PickView {
                icon: (PickIconType::Body(contact.body), contact.kind.color()),
                code: contact.code.clone(),
                name: contact.name.clone(),
                tag: contact
                    .neutralized
                    .then_some(("Neutralized", contact.stance.color())),
                chip: None,
                facts: vec![("Distance", distance_fact(contact.range_text()))],
                jobs: Vec::new(),
                picture: None,
            },
        };
        // The head leads with the blip's own icon and tone.
        view.icon = (PickIconType::Body(contact.body), contact.kind.color());
        if view.name.is_empty() {
            view.name.clone_from(&contact.name);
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
}

/// Rebuild the detail body from the pick whenever what it reads changes:
/// the Local contact or the Sectors mark, the chart, the jobs, the player's
/// hold, the stances, the body the well films or the play second.
/// With no pick the body is empty (`None`). Respawns the body only on a
/// difference.
#[expect(
    clippy::too_many_arguments,
    reason = "the records the body reads, the player's hold and the body the well films"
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
    (edge, items): (Option<Res<ChartSectorEdge>>, Option<Res<GameItems>>),
    q_player: Query<
        Option<&ShipInventory>,
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    q_hold: Query<Ref<ShipInventory>, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    q_body: Query<Entity, With<MapPanelBodyMarker>>,
    icons: Res<InterfaceIcons>,
    bodies: PictureBodies,
    mut built: Local<Option<(MapDetailBuild, Option<PickView>)>>,
) {
    let Ok(body) = q_body.single() else {
        *built = None;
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
        stances: stances.clone(),
        second: clock.play_seconds.max(0.0).floor() as u64,
        // A rig with no render assets has no picture to show.
        picture: runtime.picture.as_ref().and_then(|_| bodies.of(&runtime)),
    };
    if built.as_ref().is_some_and(|(last, _)| *last == build)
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
        stances: &stances,
        items: items.as_deref(),
        stacks: &runtime.chart_jobs,
        now: clock.play_seconds,
        from: player.map(|(_, from)| from),
        edge,
        hold,
        lit: runtime.chart_job.as_ref(),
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
    let view = pick.map(|pick| PickView {
        picture: build.picture,
        ..pick
    });
    if built.as_ref().is_some_and(|(_, last)| *last == view) {
        *built = Some((build, view));
        return;
    }
    commands
        .entity(body)
        .despawn_related::<Children>()
        .with_children(|panel| {
            if let Some(pick) = &view {
                spawn_pick(panel, pick, &icons, runtime.picture.as_ref());
            }
        });
    *built = Some((build, view));
}

/// A pick's head, image well, key values and a Sectors cell's held jobs.
/// The head leads with the pick's icon, named `MapDetailIcon<kind>`.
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
        if let Some((word, tone)) = pick.tag {
            head.spawn(tag(word, tone));
        }
        if let Some((word, state)) = pick.chip {
            head.spawn(state_chip(word, state));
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
}

/// The Jobs page, with `job` picked when it names one.
fn open_jobs(job: Option<&JobId>, pane: &mut InterfacePaneType, jobs: &mut JobsRuntime) {
    if let Some(job) = job {
        jobs.picked = Some(JobsPickType::Job(job.clone()));
    }
    *pane = InterfacePaneType::Jobs;
}

/// One held job of a Sectors cell, [`MAP_MARK_JOB_PREFIX`]`<index>`: its kind icon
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
                let job = row.id.clone();
                gated_verb(
                    cell,
                    format!("{MAP_MARK_JOB_OPEN_PREFIX}{index}"),
                    ButtonSpec::row("Jobs"),
                    VerbGate::Ready,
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
