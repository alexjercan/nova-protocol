//! The TAB interface's Factions pane: every civilization the player has met,
//! where it stands, what moves it next, and the Ceasefire that ends a war.
//!
//! The page splits into the table panel and the detail panel of the picked
//! row. The table lists one row per met civilization
//! ([`CivilizationStances::met`]: one that ever held a stance record, or the
//! keeper of a living station the player found; met stays met) under the
//! columns Name, Standing, Clears, Offences, Merits, Stations, Adv and
//! Ceasefire. The Standing filter in the section head changes rows only. One
//! row is picked at a time ([`FactionsRuntime::picked`]); a row no longer
//! shown hands the pick to the first.
//!
//! The detail reads the head (name, standing tags, advancement), the key
//! values, the Neighbours with their seeded edges, and for a table Enemy the
//! Ceasefire section and Open in Ceasefire at, which opens the Map's Sectors
//! view on the nearest station that takes it. Ceasefire is the pane's one
//! verb ([`CeasefireCommand`]): disabled, not hidden, unless the player is
//! docked at a station that takes it with the price in hand. Its result plays
//! one cue and shows as the changed row; the press is silent.
//!
//! Each frame [`update_factions_view`] reads the rows and rebuilds the head,
//! the table or the detail only where its part changed.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `view` | The rows, the filter, the sort, the pick and the detail values. |
//! | `detail` | The picked civilization's detail panel and its verb. |
//! | `ceasefire` | The Ceasefire action, at the docked station. |

mod ceasefire;
mod detail;
#[cfg(test)]
mod tests;
mod view;

use bevy::{
    ecs::system::SystemParam, input::mouse::MouseWheel, picking::hover::Hovered, prelude::*,
    ui_widgets::Activate,
};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_ship::prelude::{DockedShip, DockingConnection};
use nova_sound::prelude::*;
use nova_ui::{prelude::*, screen::drive_wheel_scroll, theme::UiColorType};

pub use self::ceasefire::CeasefireCommand;
pub(crate) use self::{ceasefire::*, detail::*, view::*};
use crate::pane::ActionCue;

/// Glob-import surface: `use nova_interface::factions::prelude::*`.
pub mod prelude {
    pub use super::{
        ceasefire::CeasefireCommand,
        detail::{
            FACTIONS_CEASEFIRE, FACTIONS_CEASEFIRE_AT, FACTIONS_CEASEFIRE_BUTTON,
            FACTIONS_CEASEFIRE_PRICE, FACTIONS_NEIGHBOURS, FACTIONS_OPEN_MAP,
        },
        FactionsRuntime, FACTIONS_DETAIL, FACTIONS_PANE, FACTIONS_ROW_PREFIX,
        FACTIONS_STANDING_PREFIX, FACTIONS_TABLE,
    };
}

/// The name of the Factions pane's body.
pub const FACTIONS_PANE: &str = "FactionsPane";

/// The name of the Factions table.
pub const FACTIONS_TABLE: &str = "FactionsTable";

/// The name of the Factions detail panel.
pub const FACTIONS_DETAIL: &str = "FactionsDetail";

/// The name prefix of a table row; the civilization's name follows.
pub const FACTIONS_ROW_PREFIX: &str = "FactionsRow-";

/// The name prefix of a Standing filter option; its word follows.
pub const FACTIONS_STANDING_PREFIX: &str = "FactionsStanding-";

/// The Factions table's columns.
pub(crate) const FACTION_COLUMNS: &[TableColumn] = &[
    TableColumn::new("Name", ColumnWidthType::Share(1.0)).sortable(),
    TableColumn::new("Standing", ColumnWidthType::Px(170.0)).sortable(),
    TableColumn::new("Clears", ColumnWidthType::Px(110.0)).end(),
    TableColumn::new("Offences", ColumnWidthType::Px(90.0)).end(),
    TableColumn::new("Merits", ColumnWidthType::Px(90.0)).end(),
    TableColumn::new("Stations", ColumnWidthType::Px(90.0)).end(),
    TableColumn::new("Adv", ColumnWidthType::Px(80.0))
        .end()
        .sortable(),
    TableColumn::new("Ceasefire", ColumnWidthType::Px(150.0)).end(),
];

/// The Factions pane's state that outlives its body.
#[derive(Resource, Debug)]
pub struct FactionsRuntime {
    /// The picked row. `None`, or a row no longer shown, picks the first.
    pub picked: Option<CivilizationId>,
    /// The Standing filter.
    pub(crate) filter: FactionsFilter,
    /// The table's sort.
    pub(crate) sort: Option<TableSort>,
    /// The parts last built.
    pub(crate) view: FactionsView,
    /// The last Ceasefire result's cue.
    pub(crate) cue: ActionCue,
}

impl Default for FactionsRuntime {
    fn default() -> Self {
        Self {
            picked: None,
            filter: FactionsFilter::default(),
            sort: Some(TableSort::ascending(1)),
            view: FactionsView::default(),
            cue: ActionCue::default(),
        }
    }
}

impl FactionsRuntime {
    /// Show every row and pick `civilization`.
    pub fn show(&mut self, civilization: CivilizationId) {
        self.filter = FactionsFilter::default();
        self.picked = Some(civilization);
    }
}

/// The head, the table and the detail, as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct FactionsView {
    /// The body the parts were built into: a body rebuilt in one frame
    /// (a pane set again) holds none of them.
    pub(crate) body: Option<Entity>,
    pub(crate) head: Option<(usize, FactionsFilter)>,
    pub(crate) table: Option<(Vec<FactionRow>, Option<CivilizationId>, Option<TableSort>)>,
    pub(crate) detail: Option<FactionDetail>,
}

/// The Factions pane's body.
#[derive(Component)]
pub(crate) struct FactionsPaneMarker;

/// The table panel's section head.
#[derive(Component)]
pub(crate) struct FactionsHead;

/// The scrolling container the table rebuilds into.
#[derive(Component)]
pub(crate) struct FactionsTableScroll;

/// The detail panel.
#[derive(Component)]
pub(crate) struct FactionsDetailPanel;

/// A scrolling viewport of the pane: the table or the detail.
#[derive(Component)]
pub(crate) struct FactionsScroll;

/// A table row: a click picks it.
#[derive(Component, Clone, Copy, Debug)]
struct FactionsRow(CivilizationId);

/// Build the Factions pane body: the table panel and the detail panel.
pub(crate) fn factions_body(body: &mut ChildSpawnerCommands) {
    body.spawn((FactionsPaneMarker, Name::new(FACTIONS_PANE), page_split()))
        .with_children(|split| {
            split
                .spawn((
                    Name::new("FactionsTablePanel"),
                    page_panel(Val::Auto, Overflow::clip()),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        FactionsHead,
                        Node {
                            flex_direction: FlexDirection::Column,
                            flex_shrink: 0.0,
                            ..default()
                        },
                    ));
                    panel.spawn((
                        FactionsTableScroll,
                        FactionsScroll,
                        Node {
                            flex_grow: 1.0,
                            min_height: px(0),
                            flex_direction: FlexDirection::Column,
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                        ScrollPosition::default(),
                        Hovered::default(),
                    ));
                });
            split.spawn((
                FactionsDetailPanel,
                FactionsScroll,
                Name::new(FACTIONS_DETAIL),
                detail_panel(Overflow::scroll_y()),
                ScrollPosition::default(),
                Hovered::default(),
            ));
        });
}

/// What the Factions pane reads off the world: the chart, the stance table,
/// the clock, the player's dock, balance and place, and the live stations.
#[derive(SystemParam)]
pub(crate) struct FactionsReads<'w, 's> {
    chart: Res<'w, Chart>,
    stances: Res<'w, CivilizationStances>,
    clock: Res<'w, WorldClock>,
    edge: Option<Res<'w, ChartSectorEdge>>,
    player: Query<
        'w,
        's,
        (
            Entity,
            &'static GlobalTransform,
            Option<&'static ShipCredits>,
            Option<&'static DockedShip>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
    stations:
        Query<'w, 's, (&'static GeneratedBodyId, &'static GlobalTransform), With<StationMarker>>,
}

impl FactionsReads<'_, '_> {
    /// The rows and the picked row's detail, filtered, sorted and picked as
    /// `runtime` asks.
    pub(crate) fn read(
        &self,
        runtime: &FactionsRuntime,
    ) -> (
        Vec<FactionRow>,
        Option<CivilizationId>,
        Option<FactionDetail>,
    ) {
        let player = self.player.single().ok();
        let docked_at = player
            .and_then(|(entity, _, _, docked)| {
                let connection = self.connections.get(docked?.connection).ok()?;
                Some(if connection.first_ship == entity {
                    connection.second_ship
                } else {
                    connection.first_ship
                })
            })
            .and_then(|station| self.stations.get(station).ok())
            .map(|(id, _)| id.clone());
        let from = player.map(|(_, at, ..)| at.translation());
        let distance = |id: &GeneratedBodyId| {
            let from = from?;
            let at = self
                .stations
                .iter()
                .find(|(each, _)| *each == id)
                .map(|(_, at)| at.translation())
                .or_else(|| {
                    self.edge
                        .as_ref()
                        .map(|edge| id.origin.centre(edge.0).to_engine())
                })?;
            Some(from.distance(at))
        };
        let facts = FactionsFacts {
            chart: &self.chart,
            stances: &self.stances,
            now: self.clock.play_seconds,
            docked_at: docked_at.as_ref(),
            own_credits: player
                .and_then(|(_, _, credits, _)| credits)
                .map_or(0, |credits| credits.0),
            distance: &distance,
        };
        let rows = facts.rows();
        let shown = shown_rows(&rows, runtime.filter, runtime.sort);
        let picked = picked_row(&shown, runtime.picked);
        let detail = picked
            .and_then(|civilization| shown.iter().find(|row| row.civilization == civilization))
            .map(|row| facts.detail(row));
        (shown, picked, detail)
    }
}

/// Read the rows and rebuild the head, the table and the detail where their
/// part changed.
#[expect(clippy::type_complexity, reason = "the containers in one set")]
pub(crate) fn update_factions_view(
    mut commands: Commands,
    reads: FactionsReads,
    mut runtime: ResMut<FactionsRuntime>,
    mut q_parts: ParamSet<(
        Query<Entity, With<FactionsHead>>,
        Query<Entity, With<FactionsTableScroll>>,
        Query<Entity, With<FactionsDetailPanel>>,
    )>,
) {
    let Ok(head) = q_parts.p0().single() else {
        runtime.view = FactionsView::default();
        return;
    };
    if runtime.view.body != Some(head) {
        runtime.view = FactionsView {
            body: Some(head),
            ..default()
        };
    }
    let (shown, picked, detail) = reads.read(&runtime);
    let runtime = &mut *runtime;
    runtime.picked = picked;
    let head_view = (shown.len(), runtime.filter);
    if runtime.view.head != Some(head_view) {
        commands.entity(head).despawn_children();
        commands.entity(head).with_children(|head| {
            spawn_block_header(head, "Factions", head_view.0.to_string(), |slot| {
                spawn_head_slot(slot, head_view.1);
            });
        });
        runtime.view.head = Some(head_view);
    }
    let table = (shown, picked, runtime.sort);
    if runtime.view.table.as_ref() != Some(&table) {
        if let Ok(scroll) = q_parts.p1().single() {
            commands.entity(scroll).despawn_children();
            commands.entity(scroll).with_children(|scroll| {
                spawn_table(scroll, &table.0, table.1, table.2);
            });
        }
        runtime.view.table = Some(table);
    }
    if runtime.view.detail != detail {
        if let Ok(panel) = q_parts.p2().single() {
            commands.entity(panel).despawn_children();
            if let Some(detail) = &detail {
                commands
                    .entity(panel)
                    .with_children(|panel| spawn_detail(panel, detail));
            }
        }
        runtime.view.detail = detail;
    }
}

/// Fill the head's slot: the Standing filter.
fn spawn_head_slot(slot: &mut ChildSpawnerCommands, filter: FactionsFilter) {
    slot.spawn(head_label("Standing"));
    slot.spawn(segmented_container()).with_children(|seg| {
        for (stance, label) in FactionsFilter::OPTIONS {
            let mut option = seg.spawn((
                Name::new(format!("{FACTIONS_STANDING_PREFIX}{label}")),
                segmented_option_fit(label),
                ButtonCueType::Owned,
            ));
            if filter.0 == stance {
                option.insert(Selected);
            }
            option.observe(
                move |_activate: On<Activate>,
                      mut runtime: ResMut<FactionsRuntime>,
                      bank: Option<Res<SoundBank<UiSfx>>>,
                      mut commands: Commands| {
                    if runtime.filter.0 != stance {
                        runtime.filter.0 = stance;
                        play_menu_select(&mut commands, bank.as_deref());
                    }
                },
            );
        }
    });
}

/// Spawn the table into its scroll container: the head, then `rows`.
fn spawn_table(
    scroll: &mut ChildSpawnerCommands,
    rows: &[FactionRow],
    picked: Option<CivilizationId>,
    sort: Option<TableSort>,
) {
    scroll
        .spawn((Name::new(FACTIONS_TABLE), data_table(FACTION_COLUMNS, sort)))
        .observe(
            |change: On<TableSortChanged>, mut runtime: ResMut<FactionsRuntime>| {
                runtime.sort = Some(change.sort);
            },
        )
        .with_children(|table| {
            for row in rows {
                spawn_table_row(table, row, picked == Some(row.civilization));
            }
        });
}

/// A figure and its unit in a cell, in body ink and lit while picked.
fn cell_figure(value: String, unit: &str) -> impl Bundle {
    (
        value_unit_toned(value, unit, UiColorType::TextBody),
        CellInkType::Body,
    )
}

/// A count toward the next step: `2 / 3`, all dim at zero.
fn spawn_step_cell(cell: &mut ChildSpawnerCommands, count: u32, step: u32) {
    if count == 0 {
        cell.spawn(cell_text(format!("0 / {step}"), CellInkType::Dim));
    } else {
        cell.spawn(cell_figure(count.to_string(), &format!("/ {step}")));
    }
}

/// One table row: a cell per column.
fn spawn_table_row(table: &mut ChildSpawnerCommands, row: &FactionRow, picked: bool) {
    let mut entity = table.spawn((
        Name::new(format!("{FACTIONS_ROW_PREFIX}{}", row.name)),
        FactionsRow(row.civilization),
        table_row(),
        ButtonCueType::Owned,
    ));
    if picked {
        entity.insert(Selected);
    }
    entity.observe(on_factions_row);
    entity.with_children(|cells| {
        let cols = FACTION_COLUMNS;
        cells
            .spawn(table_cell(&cols[0]))
            .with_child(cell_text(row.name.clone(), CellInkType::Body));
        cells
            .spawn(table_cell(&cols[1]))
            .with_children(|cell| spawn_standing_tags(cell, row.table, row.hostile));
        cells
            .spawn(table_cell(&cols[2]))
            .with_children(|cell| match row.clears {
                ClearsType::Nothing => {
                    cell.spawn(cell_text("-", CellInkType::Dim));
                }
                clears => {
                    cell.spawn(cell_text(clears.text(), CellInkType::Body));
                }
            });
        cells
            .spawn(table_cell(&cols[3]))
            .with_children(|cell| spawn_step_cell(cell, row.offences, OFFENCE_STEP));
        cells
            .spawn(table_cell(&cols[4]))
            .with_children(|cell| spawn_step_cell(cell, row.merits, MERIT_STEP));
        cells
            .spawn(table_cell(&cols[5]))
            .with_child(cell_text(row.stations.to_string(), CellInkType::Body));
        cells
            .spawn(table_cell(&cols[6]))
            .with_child(cell_figure(row.advancement.to_string(), "%"));
        cells
            .spawn(table_cell(&cols[7]))
            .with_children(|cell| match &row.ceasefire {
                Some(ceasefire) => {
                    if ceasefire.here {
                        cell.spawn(tag("here", UiColorType::TextSecondary));
                    }
                    cell.spawn(cell_figure(cr_digits(u64::from(ceasefire.price)), "cr"));
                }
                None => {
                    cell.spawn(cell_text("-", CellInkType::Dim));
                }
            });
    });
}

/// Pick the clicked row.
fn on_factions_row(
    activate: On<Activate>,
    q_row: Query<&FactionsRow>,
    mut runtime: ResMut<FactionsRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(FactionsRow(civilization)) = q_row.get(activate.entity) else {
        return;
    };
    if runtime.picked != Some(*civilization) {
        runtime.picked = Some(*civilization);
        play_menu_select(&mut commands, bank.as_deref());
    }
}

/// Wheel-scroll the table or the detail while the pointer is over it.
pub(crate) fn scroll_factions_pane(
    mut wheel: MessageReader<MouseWheel>,
    q_panel: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, Option<&Hovered>),
        With<FactionsScroll>,
    >,
) {
    if !q_panel
        .iter()
        .any(|(_, _, hovered)| hovered.is_some_and(Hovered::get))
    {
        wheel.clear();
        return;
    }
    drive_wheel_scroll(wheel, q_panel);
}

/// Play the cue a Ceasefire result owes once the sound bank is present. It
/// runs whatever pane shows, so a result is heard once.
pub(crate) fn play_factions_cue(
    mut runtime: ResMut<FactionsRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    runtime.cue.tick(bank.as_deref(), &mut commands);
}

/// Drives the Factions pane's table, detail and Ceasefire.
pub(crate) struct FactionsPanePlugin;

impl Plugin for FactionsPanePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<FactionsRuntime>();
        app.init_resource::<Chart>();
        app.init_resource::<WorldClock>();
        app.init_resource::<CivilizationStances>();
        app.add_message::<CeasefireCommand>();
        app.add_systems(
            Update,
            (
                scroll_factions_pane,
                apply_ceasefire_commands,
                update_factions_view,
                play_factions_cue,
            )
                .chain()
                .in_set(FactionsPaneSystems),
        );
    }
}

/// System set for the Factions pane's per-frame work.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct FactionsPaneSystems;
