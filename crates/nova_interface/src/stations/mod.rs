//! The TAB interface's Stations pane: the docked station and every station
//! the player owns, from anywhere, and with the Known switch every station
//! the player's chart holds.
//!
//! The page splits into the list panel and the detail of its picked row.
//! The list holds the docked station first, owned or not, with a `Docked`
//! tag, then every other owned station with an `Owned` tag: its ships, its
//! hold fill and its balance, red while it is short of a fee it owes. The
//! Known box in the list's head ([`StationsRuntime::known`]) adds every
//! other station the [`Chart`] holds, by name, each with its civilization,
//! its standing and its range while live. Under the list, Totals sum the
//! owned stations. A click picks a row ([`StationsRuntime::picked`]); a row
//! no longer listed hands the pick to the first.
//!
//! An owned station's detail is a hub (`detail`):
//!
//! - Credits: both balances, one amount and In / Out
//!   ([`StationLedgerCommand::Transfer`]), which works from anywhere. The
//!   amount's top is the larger balance; a side that cannot pay turns red
//!   and its verb disables (`credits`).
//! - Production: the one recipe its line runs, picked in place
//!   ([`StationLedgerCommand::Make`]), and its state.
//! - Inventory: the hold fill and the heaviest stacks; Show in Inventory
//!   opens the Inventory pane while docked there.
//! - Ships: how many work and idle; Show in Ships opens the Ships pane with
//!   the station picked.
//! - Jobs, docked there: how many jobs its board offers; Show in Jobs opens
//!   the Jobs pane.
//!
//! The docked station the player does not own shows its civilization and
//! services, Buy station while a civilization sells it, and Open in: its
//! market, its jobs, its offers and the player's ships there, each opening
//! the pane that owns it.
//!
//! A Known station shows what the chart holds of it: its standing, Sector,
//! range, the services seen on the last dock, Prices seen (each item of the
//! stock seen there, with the ask and bid its market quotes at that stock)
//! and what the player stored there. It has no verbs.
//!
//! The books of every owned station settle on read: each time the pane
//! opens and each time the pick changes.
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `view` | The list rows and the picked row's detail, read live or frozen. |
//! | `detail` | The detail panel and its verbs. |
//! | `credits` | The Credits picker's rules. |

mod credits;
mod detail;
#[cfg(test)]
mod tests;
mod view;

use bevy::{
    input::mouse::MouseWheel,
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button},
};
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, screen::drive_wheel_scroll};
use nova_world_base::prelude::StationLedgerCommand;

pub use self::view::StationPickType;
pub(crate) use self::{credits::*, detail::*, view::*};
use crate::{
    deals::DealsRuntime,
    icons::InterfaceIcons,
    pane::{interface_shown, InterfacePaneType},
    ships::close_pane_popups,
    terminal::NovaOsCloseTransition,
};

/// Glob-import surface: `use nova_interface::stations::prelude::*`.
pub mod prelude {
    pub use super::{
        detail::{
            STATIONS_CREDITS, STATIONS_IN, STATIONS_MAKE, STATIONS_OPEN_FOR_HIRE,
            STATIONS_OPEN_JOBS, STATIONS_OPEN_MARKET, STATIONS_OPEN_YOURS, STATIONS_OUT,
            STATIONS_SHOW_INVENTORY, STATIONS_SHOW_JOBS, STATIONS_SHOW_SHIPS,
        },
        view::StationPickType,
        StationsRuntime, STATIONS_DETAIL, STATIONS_KNOWN, STATIONS_PANE, STATIONS_ROW_PREFIX,
    };
}

/// The name of the Stations pane's body.
pub const STATIONS_PANE: &str = "StationsPane";

/// The name of the Stations detail panel.
pub const STATIONS_DETAIL: &str = "StationsDetail";

/// The name prefix of a list row; the station's name follows.
pub const STATIONS_ROW_PREFIX: &str = "StationsRow-";

/// The name of the list head's Known box.
pub const STATIONS_KNOWN: &str = "StationsKnown";

/// The Stations pane's state that outlives its body.
#[derive(Resource, Default, Debug)]
pub struct StationsRuntime {
    /// The picked row. `None`, or a row no longer listed, picks the first.
    pub picked: Option<StationPickType>,
    /// The Known box: the list also holds every other station the chart
    /// holds. Session state, off on a new session and never saved.
    pub known: bool,
    /// The Credits amount.
    pub(crate) amount: u32,
    /// The parts last built.
    pub(crate) view: StationsView,
}

/// The list, the totals and the detail, as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StationsView {
    /// The body the parts were built into: a body rebuilt in one frame
    /// (a pane set again) holds none of them.
    pub(crate) body: Option<Entity>,
    /// The rows, the pick and the Known box.
    pub(crate) rows: Option<(Vec<StationRowView>, Option<StationPickType>, bool)>,
    pub(crate) totals: Option<TotalsView>,
    pub(crate) detail: Option<DetailView>,
}

/// The Stations pane's body.
#[derive(Component)]
pub(crate) struct StationsPaneMarker;

/// The list's section head.
#[derive(Component)]
pub(crate) struct StationsHead;

/// The list's rows container.
#[derive(Component)]
pub(crate) struct StationsList;

/// The Totals block's rows.
#[derive(Component)]
pub(crate) struct StationsTotals;

/// The detail panel.
#[derive(Component)]
pub(crate) struct StationsDetail;

/// A scrolling viewport of the pane: the list or the detail.
#[derive(Component)]
pub(crate) struct StationsScroll;

/// A list row: a click picks it.
#[derive(Component, Clone, Debug)]
struct StationsRow(StationPickType);

/// Build the Stations pane body: the list panel and the detail panel.
pub(crate) fn stations_body(body: &mut ChildSpawnerCommands) {
    body.spawn((StationsPaneMarker, Name::new(STATIONS_PANE), page_split()))
        .with_children(|split| {
            split
                .spawn((
                    Name::new("StationsListPanel"),
                    page_panel(px(LIST_PANEL_W), Overflow::clip()),
                ))
                .with_children(|panel| {
                    panel.spawn((
                        StationsHead,
                        Node {
                            flex_direction: FlexDirection::Column,
                            flex_shrink: 0.0,
                            ..default()
                        },
                    ));
                    panel.spawn((
                        StationsList,
                        StationsScroll,
                        Name::new("StationsList"),
                        Node {
                            flex_shrink: 1.0,
                            min_height: px(0),
                            flex_direction: FlexDirection::Column,
                            overflow: Overflow::scroll_y(),
                            ..default()
                        },
                        ScrollPosition::default(),
                        Hovered::default(),
                    ));
                    panel.spawn(block()).with_children(|block| {
                        block.spawn(block_header("Totals", ""));
                        block.spawn((
                            StationsTotals,
                            Node {
                                flex_direction: FlexDirection::Column,
                                ..default()
                            },
                        ));
                    });
                });
            split.spawn((
                StationsDetail,
                StationsScroll,
                Name::new(STATIONS_DETAIL),
                page_panel(Val::Auto, Overflow::scroll_y()),
                ScrollPosition::default(),
                Hovered::default(),
            ));
        });
}

/// Read the world into the list and the detail, settle the books on read,
/// and rebuild each part where it changed.
#[expect(
    clippy::too_many_arguments,
    reason = "one system reading the world, the pane state and the containers it fills"
)]
#[expect(clippy::type_complexity, reason = "the containers in one set")]
pub(crate) fn update_stations_view(
    mut commands: Commands,
    reads: StationsReads,
    mut runtime: ResMut<StationsRuntime>,
    deals: Res<DealsRuntime>,
    icons: Res<InterfaceIcons>,
    (pause, close, pane): (
        Res<State<PauseStates>>,
        Res<NovaOsCloseTransition>,
        Res<InterfacePaneType>,
    ),
    mut settle: MessageWriter<StationLedgerCommand>,
    mut q_parts: ParamSet<(
        Query<Entity, With<StationsHead>>,
        Query<Entity, With<StationsList>>,
        Query<Entity, With<StationsTotals>>,
        Query<Entity, With<StationsDetail>>,
    )>,
    mut was_open: Local<bool>,
) {
    let open = interface_shown(&pause, &close) && *pane == InterfacePaneType::Stations;
    let Ok(head) = q_parts.p0().single() else {
        *was_open = false;
        runtime.view = StationsView::default();
        return;
    };
    if runtime.view.body != Some(head) {
        runtime.view = StationsView {
            body: Some(head),
            ..default()
        };
    }
    let ships = reads.ships.rows();
    let rows = reads.rows(runtime.known);
    let picked = runtime
        .picked
        .clone()
        .filter(|pick| rows.iter().any(|row| row.pick == *pick))
        .or_else(|| rows.first().map(|row| row.pick.clone()));
    let picked_changed = runtime
        .view
        .rows
        .as_ref()
        .is_none_or(|(_, last, _)| *last != picked);
    if open && (!*was_open || picked_changed) {
        for station in reads.ships.ledger_ids() {
            settle.write(StationLedgerCommand::Settle { station });
        }
    }
    *was_open = open;
    runtime.picked.clone_from(&picked);
    let totals = reads.totals(&ships);
    let detail = reads.detail(picked.as_ref(), &ships, deals.confirm_buy);
    let listed = (rows, picked, runtime.known);
    if runtime.view.rows.as_ref() != Some(&listed) {
        commands.entity(head).despawn_children();
        let count = listed.0.len().to_string();
        let known = listed.2;
        commands.entity(head).with_children(|head| {
            spawn_block_header(head, "Stations", count, |slot| spawn_known(slot, known));
        });
        if let Ok(list) = q_parts.p1().single() {
            commands.entity(list).despawn_children();
            commands.entity(list).with_children(|list| {
                for row in &listed.0 {
                    spawn_station_row(list, row, listed.1.as_ref() == Some(&row.pick));
                }
            });
        }
        runtime.view.rows = Some(listed);
    }
    if runtime.view.totals.as_ref() != Some(&totals) {
        if let Ok(container) = q_parts.p2().single() {
            commands.entity(container).despawn_children();
            commands
                .entity(container)
                .with_children(|kv| spawn_totals(kv, &totals));
        }
        runtime.view.totals = Some(totals);
    }
    if runtime.view.detail.as_ref() != Some(&detail) {
        if let DetailView::Owned(owned) = &detail {
            let picker = CreditPicker {
                station_cr: owned.credits_cr,
                player_cr: owned.player_cr,
            };
            runtime.amount = runtime.amount.min(picker.max());
        }
        if let Ok(panel) = q_parts.p3().single() {
            commands.entity(panel).despawn_children();
            let amount = runtime.amount;
            commands
                .entity(panel)
                .with_children(|panel| spawn_detail(panel, &detail, amount, &icons));
        }
        runtime.view.detail = Some(detail);
    }
}

/// The head's Known box and its word: a click flips
/// [`StationsRuntime::known`].
fn spawn_known(slot: &mut ChildSpawnerCommands, on: bool) {
    slot.spawn(Node {
        align_items: AlignItems::Center,
        column_gap: px(metrics::GAP_S + 2.0),
        ..default()
    })
    .with_children(|line| {
        line.spawn((
            Name::new(STATIONS_KNOWN),
            checkbox(on),
            Button,
            Hovered::default(),
            ButtonCueType::Owned,
        ))
        .observe(
            |_activate: On<Activate>, mut runtime: ResMut<StationsRuntime>| {
                runtime.known = !runtime.known;
            },
        );
        line.spawn((
            text("Known", TextRole::Value),
            TextLayout::new(Justify::Left, LineBreak::NoWrap),
            Pickable::IGNORE,
        ));
    });
}

/// One list row: the name and its tags, then its figures.
fn spawn_station_row(list: &mut ChildSpawnerCommands, row: &StationRowView, picked: bool) {
    let mut tags = Vec::new();
    if row.docked {
        tags.push((
            "Docked".to_string(),
            nova_ui::theme::UiColorType::TextSecondary,
        ));
    }
    if matches!(row.pick, StationPickType::Owned(_)) {
        tags.push(("Owned".to_string(), nova_ui::theme::UiColorType::Nav));
    }
    let mut entity = list.spawn((
        Name::new(format!("{STATIONS_ROW_PREFIX}{}", row.name)),
        StationsRow(row.pick.clone()),
        list_row(),
        Button,
        Hovered::default(),
        ButtonCueType::Owned,
    ));
    if picked {
        entity.insert(Selected);
    }
    entity.observe(on_stations_row);
    entity.with_children(|cells| {
        cells.spawn(list_row_lines()).with_children(|lines| {
            lines.spawn(list_row_title(&row.name, tags));
            lines.spawn(list_row_figures(row.line.clone()));
        });
    });
}

/// The Totals rows.
fn spawn_totals(kv: &mut ChildSpawnerCommands, totals: &TotalsView) {
    spawn_kv(
        kv,
        "Stations",
        text(totals.stations.to_string(), TextRole::Value),
    );
    spawn_kv(
        kv,
        "Ships at work",
        value_unit(totals.working.to_string(), &format!("/ {}", totals.ships)),
    );
    spawn_kv(
        kv,
        "Station credits",
        value_unit(cr_digits(totals.credits_cr), "cr"),
    );
}

/// Pick the clicked row.
fn on_stations_row(
    activate: On<Activate>,
    q_row: Query<&StationsRow>,
    mut runtime: ResMut<StationsRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    let Ok(StationsRow(pick)) = q_row.get(activate.entity) else {
        return;
    };
    if runtime.picked.as_ref() != Some(pick) {
        runtime.picked = Some(pick.clone());
        play_menu_select(&mut commands, bank.as_deref());
    }
}

/// Wheel-scroll the list or the detail while the pointer is over it.
pub(crate) fn scroll_stations_pane(
    mut wheel: MessageReader<MouseWheel>,
    q_panel: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, Option<&Hovered>),
        With<StationsScroll>,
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

/// Drives the Stations pane's list, detail and verbs.
pub(crate) struct StationsPanePlugin;

impl Plugin for StationsPanePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<StationsRuntime>();
        app.add_message::<StationLedgerCommand>();
        app.add_systems(
            Update,
            (
                scroll_stations_pane,
                update_stations_view,
                sync_station_credits,
                close_pane_popups(InterfacePaneType::Stations),
            )
                .chain()
                .in_set(StationsPaneSystems),
        );
    }
}

/// System set for the Stations pane's per-frame work.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct StationsPaneSystems;
