//! The TAB interface's Stations pane: the docked station and every station
//! the player owns, from anywhere.
//!
//! The page splits into the list panel and the detail of its picked row.
//! The list holds the docked station first, owned or not, with a `Docked`
//! tag, then every other owned station with an `Owned` tag: the name and its
//! tags only. A click picks a row ([`StationsRuntime::picked`]); a row no
//! longer listed hands the pick to the first.
//!
//! An owned station's detail is a hub (`detail`):
//!
//! - Head: its name with the pen that renames it in place
//!   ([`rename_title`](crate::rename::rename_title)), and Show on map at the
//!   right end, which opens the Map's Sectors view on the station's mark.
//!   Beside it, Switch, while the station lives and is together with the
//!   hull the player controls: the control moves to it
//!   ([`ShipSwitchCommand`](crate::deals::ShipSwitchCommand)) and the ship
//!   left parks in place at it.
//! - Credits: the station's balance, one amount and In / Out
//!   ([`StationLedgerCommand::Transfer`]), which works from anywhere. The
//!   player's balance is the title row's only. The amount's top is the
//!   larger balance; the verb of a side that cannot pay disables, and the
//!   station's balance turns red while it cannot (`credits`).
//! - Production: the Production pane's `#`, `Recipe` and `State` columns,
//!   with a Blocked slot's missing input in red as an unlabeled
//!   continuation of its State, as there. The header counts the running slots, and its tooltip names
//!   each research bonus that changes a slot's batch time. Show in
//!   Production opens the Production pane on the station's slots, where a slot's recipe is picked. The `+` row
//!   under the slots buys one more at the price table's next price from the
//!   player ship's balance, from anywhere, with no limit on the count: one
//!   press arms the buy and a second buys, as in the Production pane
//!   ([`slot_buy`](crate::slot_buy)). It disables with its price red while
//!   the player is short and hides once the price does not fit in a `u32` of
//!   credits.
//! - Inventory: the cargo fill and the heaviest stacks; Show in Inventory
//!   opens the Inventory pane while docked there.
//! - Ships: each of its workers with its state and fee per run; Show in
//!   Ships opens the Ships pane with the station picked.
//!
//! The docked station the player does not own shows its name, Docked, its
//! civilization and relation, and while a civilization sells it, its price,
//! red while the player is short, and Buy station. Buy station asks in
//! place: Confirm, green, takes its box and Cancel, red, opens at its left,
//! with the price kept (`crate::deals::station_buy`). Every
//! living station offers every service, so the detail lists none.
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
//! | `observe` | The pane's block of the channel player view, read off what the pane built. |

mod detail;
mod observe;
mod view;

use bevy::{
    input::mouse::MouseWheel,
    picking::hover::Hovered,
    prelude::*,
    ui_widgets::{Activate, Button},
};
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, screen::drive_wheel_scroll, widget::TextFieldFocused};
use nova_world_base::prelude::StationLedgerCommand;

pub use self::view::StationPickType;
pub(crate) use self::{detail::*, observe::observe_stations, view::*};
use crate::{
    credits::sync_credits,
    deals::DealsRuntime,
    icons::InterfaceIcons,
    pane::{interface_shown, no_button_held, InterfacePaneType},
    rename::{editing, RenameEdits, RenamePlaceType},
    ships::close_pane_popups,
    slot_buy::SlotBuyRuntime,
    terminal::NovaOsCloseTransition,
};

/// Glob-import surface: `use nova_interface::stations::prelude::*`.
pub mod prelude {
    pub use super::{
        detail::{
            STATIONS_BUY_SLOT, STATIONS_CREDITS, STATIONS_IN, STATIONS_OUT,
            STATIONS_SHOW_INVENTORY, STATIONS_SHOW_ON_MAP, STATIONS_SHOW_PRODUCTION,
            STATIONS_SHOW_SHIPS, STATIONS_SWITCH,
        },
        view::StationPickType,
        StationsRuntime, STATIONS_DETAIL, STATIONS_PANE, STATIONS_ROW_PREFIX,
    };
}

/// The name of the Stations pane's body.
pub const STATIONS_PANE: &str = "StationsPane";

/// The name of the Stations detail panel.
pub const STATIONS_DETAIL: &str = "StationsDetail";

/// The name prefix of a list row; the station's name follows.
pub const STATIONS_ROW_PREFIX: &str = "StationsRow-";

/// The Stations pane's state that outlives its body.
#[derive(Resource, Default, Debug)]
pub struct StationsRuntime {
    /// The picked row. `None`, or a row no longer listed, picks the first.
    pub picked: Option<StationPickType>,
    /// The Credits amount.
    pub(crate) amount: u32,
    /// The parts last built.
    pub(crate) view: StationsView,
}

/// The list and the detail, as last built.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct StationsView {
    /// The body the parts were built into: a body rebuilt in one frame
    /// (a pane set again) holds none of them.
    pub(crate) body: Option<Entity>,
    pub(crate) rows: Option<(Vec<StationRowView>, Option<StationPickType>)>,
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
    body.spawn((
        StationsPaneMarker,
        Name::new(STATIONS_PANE),
        page_split(),
        NarrowFitType::Stack {
            gap: metrics::GAP_XL,
        },
    ))
    .with_children(|split| {
        split
            .spawn((
                Name::new("StationsListPanel"),
                page_panel(px(LIST_PANEL_W), Overflow::clip()),
                NarrowFitType::Detail {
                    width: LIST_PANEL_W,
                },
            ))
            .with_children(|panel| {
                panel
                    .spawn((
                        StationsHead,
                        Node {
                            flex_direction: FlexDirection::Column,
                            flex_shrink: 0.0,
                            ..default()
                        },
                    ))
                    .with_child(block_header("Stations", ""));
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
            });
        split
            .spawn((
                StationsDetail,
                StationsScroll,
                Name::new(STATIONS_DETAIL),
                page_panel(Val::Auto, Overflow::scroll_y()),
                NarrowFitType::TightScroll,
                ScrollPosition::default(),
                Hovered::default(),
            ))
            .with_edge_scroll_bar();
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
    (deals, mut slot_buy): (Res<DealsRuntime>, ResMut<SlotBuyRuntime>),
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
        Query<Entity, With<StationsDetail>>,
    )>,
    mut was_open: Local<bool>,
    (q_rename, q_amount): (
        RenameEdits,
        Query<(), (With<AmountField>, With<TextFieldFocused>)>,
    ),
) {
    let open = interface_shown(&pause, &close) && *pane == InterfacePaneType::Stations;
    let Ok(head) = q_parts.p0().single() else {
        // A pane switch or a close despawns the body before this runs, so
        // an armed slot buy disarms here.
        *was_open = false;
        slot_buy.keep(InterfacePaneType::Stations, &[]);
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
    let rows = reads.rows();
    let picked = runtime
        .picked
        .clone()
        .filter(|pick| rows.iter().any(|row| row.pick == *pick))
        .or_else(|| rows.first().map(|row| row.pick.clone()));
    let picked_changed = runtime
        .view
        .rows
        .as_ref()
        .is_none_or(|(_, last)| *last != picked);
    if open && (!*was_open || picked_changed) {
        for station in reads.ships.ledger_ids() {
            settle.write(StationLedgerCommand::Settle { station });
        }
    }
    *was_open = open;
    runtime.picked.clone_from(&picked);
    // A slot buy armed for a slot, a price or a balance that no longer
    // holds, or for a station no longer picked, disarms.
    let add_slot = match &picked {
        Some(StationPickType::Owned(id)) if open => reads.add_slot_row(id),
        _ => None,
    };
    slot_buy.keep(InterfacePaneType::Stations, add_slot.as_slice());
    let confirming = match &picked {
        Some(StationPickType::Owned(_)) => slot_buy.armed_in(InterfacePaneType::Stations).is_some(),
        _ => deals.confirm_buy,
    };
    let detail = reads.detail(picked.as_ref(), &ships, confirming);
    let listed = (rows, picked);
    if runtime.view.rows.as_ref() != Some(&listed) {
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
    let typing = keeps_typed(
        runtime.view.detail.as_ref(),
        &detail,
        editing(&q_rename, RenamePlaceType::Stations),
        !q_amount.is_empty(),
    );
    if runtime.view.detail.as_ref() != Some(&detail) && !typing {
        if let DetailView::Owned(owned) = &detail {
            runtime.amount = runtime.amount.min(owned.picker().max());
        }
        if let Ok(panel) = q_parts.p2().single() {
            commands.entity(panel).despawn_scrolled();
            let amount = runtime.amount;
            commands
                .entity(panel)
                .with_children(|panel| spawn_detail(panel, &detail, amount, &icons));
        }
        runtime.view.detail = Some(detail);
    }
}

/// Whether the shown detail stays while `next` differs, because a rebuild
/// would drop what the player types into it: a name in the title (`naming`)
/// or an amount in the Credits block (`counting`). A changed balance rebuilds
/// even under a typed amount: the block's verbs read the balances.
fn keeps_typed(
    shown: Option<&DetailView>,
    next: &DetailView,
    naming: bool,
    counting: bool,
) -> bool {
    let (Some(DetailView::Owned(shown)), DetailView::Owned(next)) = (shown, next) else {
        return false;
    };
    shown.id == next.id && (naming || (counting && shown.picker() == next.picker()))
}

/// One list row: the name and its tags.
fn spawn_station_row(list: &mut ChildSpawnerCommands, row: &StationRowView, picked: bool) {
    let tags = row_tags(row)
        .into_iter()
        .map(|(word, tone)| (word.to_string(), tone))
        .collect();
    let mut entity = list.spawn((
        Name::new(row_name(row)),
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
        });
    });
}

/// The `Name` of the list row of `row`: [`STATIONS_ROW_PREFIX`] and the
/// station's name.
pub(crate) fn row_name(row: &StationRowView) -> String {
    format!("{STATIONS_ROW_PREFIX}{}", row.name)
}

/// The tags after a row's name and their tones: `Docked` for the docked
/// station, then `Owned` for an owned one.
pub(crate) fn row_tags(row: &StationRowView) -> Vec<(&'static str, nova_ui::theme::UiColorType)> {
    [
        (
            row.docked,
            ("Docked", nova_ui::theme::UiColorType::TextSecondary),
        ),
        (
            matches!(row.pick, StationPickType::Owned(_)),
            ("Owned", nova_ui::theme::UiColorType::Nav),
        ),
    ]
    .into_iter()
    .filter_map(|(shows, tag)| shows.then_some(tag))
    .collect()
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
        // Owned by `nova_ship`: the docked station's Switch reads the helm.
        app.add_message::<StationLedgerCommand>();
        app.add_systems(
            Update,
            (
                scroll_stations_pane,
                update_stations_view.run_if(no_button_held),
                sync_credits,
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

#[cfg(test)]
mod tests {
    use nova_events::prelude::{GeneratedBodyId, SectorCoord};

    use super::*;

    #[test]
    fn a_typed_amount_keeps_the_detail_until_a_balance_or_the_station_changes() {
        let shown = view::OwnedView {
            id: GeneratedBodyId::new(SectorCoord::ORIGIN, "station", 0),
            name: "A".to_string(),
            docked: true,
            switch: None,
            credits_cr: 100,
            player_cr: 900,
            hold_g: (0, 1000),
            heaviest: Vec::new(),
            ships: Vec::new(),
            slots: Vec::new(),
            production_bonuses: Vec::new(),
            add_slot: None,
            slot_armed: false,
        };
        let owned = |view: &view::OwnedView| DetailView::Owned(Box::new(view.clone()));
        let keeps =
            |next: DetailView, counting| keeps_typed(Some(&owned(&shown)), &next, false, counting);
        let produced = view::OwnedView {
            hold_g: (40, 1000),
            ..shown.clone()
        };
        assert!(keeps(owned(&produced), true), "an item made");
        assert!(!keeps(owned(&produced), false), "nothing typed");
        assert!(
            !keeps(
                owned(&view::OwnedView {
                    credits_cr: 60,
                    ..shown.clone()
                }),
                true
            ),
            "a changed balance"
        );
        assert!(
            !keeps(
                owned(&view::OwnedView {
                    id: GeneratedBodyId::new(SectorCoord::ORIGIN, "station", 1),
                    ..shown.clone()
                }),
                true
            ),
            "another station"
        );
        assert!(!keeps(DetailView::Empty, true), "no station");
    }
}
