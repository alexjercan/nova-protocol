//! The TAB interface's Management pane: the player's stations, from
//! anywhere, and what the docked station sells.
//!
//! The tab always shows, after Jobs. The body splits into a station list
//! and the detail of its picked row (`detail`): the docked station first
//! with a `DOCKED` tag, owned or not, then the other stations the player
//! owns. An owned station's detail keeps its books from anywhere: Credits
//! with In and Out by a picked step, a Ships table with each ship's job,
//! state, cargo, fee and Repeat, Production with its one recipe, and a Stock
//! table with keep targets and what traders sell and buy. The player's
//! fleet takes its orders in the Ship pane (`crate::ship`).
//!
//! While the picked row is the docked station, its blocks follow the
//! detail, each under its own rule:
//!
//! - "This station": a card with the station's name, its price and a Buy
//!   button that raises a `StationBuyCommand`, while a civilization keeps it.
//!   Once bought the block hides and the same row turns into the owned
//!   station's detail.
//! - "Your ships": a card per ship the player owns parked at the station,
//!   with its 3D view, its name and length, a Board button that raises a
//!   `HullBuyCommand`, and Info (`hull_info`). Shown only while it has a card.
//! - "Ships for sale": a card per hull the station sells, with its 3D view,
//!   its name, length and price, a Buy button that raises a `HullBuyCommand`,
//!   and Info.
//! - "Workers": a card per worker the station offers, with its 3D view,
//!   its name, length and hull price, Buy, Hire with one shift's fee, both
//!   raising a `WorkerDealCommand`, and Info.
//!
//! Cards fill a grid: as many columns as fit, sharing the width evenly. A
//! card's price is a credit figure, painted Danger with its verb disabled
//! while the balance is short. A verb that cannot work is hidden or
//! disabled by its [`VerbGate`](nova_ui::prelude::VerbGate), with one tag
//! word for a cause the pane does not show (`ALLIES ONLY`).
//!
//! Every action's result (bought, boarded, hired, or refused) plays one
//! cue: the interface click for a result, the deny buzz for a refusal
//! ([`ActionCue`]); the balance, the lists and the fleet show the change.
//! The action buttons do not click on press: the outcome is the one sound.
//!
//! Refit (rebuild, swap, add) stays in the Ship pane, beside the ship it
//! changes; the wreck strip and the market are in the Inventory pane, which
//! Trade switches to; the station's job board is in the Jobs pane
//! (`crate::jobs`).
//!
//! # Module layout
//!
//! | Module | Concern |
//! | --- | --- |
//! | `detail` | The list, the picked row's detail and their verbs. |
//! | `station_buy` | The "This station" block and the station buy action handler. |
//! | `shipyard` | The "Your ships" and "Ships for sale" lists and the buy and board action handler. |
//! | `hull_preview` | The 3D view of each hull on a "Ships for sale" or "Workers" card. |
//! | `escorts` | The "Workers" block and the buy and hire actions. |
//! | `hull_info` | A card's Info: the hull in the Ship pane's view, read-only. |
//! | `settle` | The Settle action: the fine the Map chart's stance block pays at the docked station, its cue played by the Map pane. |

mod detail;
mod escorts;
mod hull_info;
mod hull_preview;
mod settle;
mod shipyard;
mod station_buy;
#[cfg(test)]
mod tests;

use bevy::{
    ecs::system::SystemParam, input::mouse::MouseWheel, picking::hover::Hovered, prelude::*,
};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{
    prelude::{
        card, close_popups, control_row, metrics, text, verb_row, PopupRoot, RowAlign, TextRole,
    },
    screen::drive_wheel_scroll,
    theme::UiColorType,
};

pub(crate) use self::{
    detail::*, escorts::*, hull_info::*, hull_preview::*, settle::*, shipyard::*, station_buy::*,
};
pub use self::{
    detail::{
        ManagementPickType, KEEP_ADD_LABEL, MAKE_NONE, MANAGEMENT_KEEP_ADD,
        MANAGEMENT_KEEP_LESS_PREFIX, MANAGEMENT_KEEP_MORE_PREFIX, MANAGEMENT_LINE_BAR,
        MANAGEMENT_MAKE, MANAGEMENT_REPEAT_PREFIX, MANAGEMENT_ROW_PREFIX, MANAGEMENT_STEP_PREFIX,
        MANAGEMENT_TRADE, MANAGEMENT_TRANSFER_IN, MANAGEMENT_TRANSFER_OUT,
    },
    escorts::WorkerDealCommand,
    hull_info::HULL_INFO_CLOSE,
    settle::StanceSettleCommand,
    shipyard::HullBuyCommand,
    station_buy::{StationBuyCommand, STATION_BUY_ASK, STATION_BUY_BUTTON},
};
use crate::{
    icons::InterfaceIcons,
    pane::{spawn_credit_figure, ActionCue},
};

/// Glob-import surface: `use nova_interface::management::prelude::*`.
pub mod prelude {
    // Named by module path, as in `ship::prelude`.
    pub use super::{
        detail::{
            ManagementPickType, KEEP_ADD_LABEL, MAKE_NONE, MANAGEMENT_KEEP_ADD,
            MANAGEMENT_KEEP_LESS_PREFIX, MANAGEMENT_KEEP_MORE_PREFIX, MANAGEMENT_LINE_BAR,
            MANAGEMENT_MAKE, MANAGEMENT_REPEAT_PREFIX, MANAGEMENT_ROW_PREFIX,
            MANAGEMENT_STEP_PREFIX, MANAGEMENT_TRADE, MANAGEMENT_TRANSFER_IN,
            MANAGEMENT_TRANSFER_OUT,
        },
        escorts::WorkerDealCommand,
        hull_info::HULL_INFO_CLOSE,
        settle::StanceSettleCommand,
        shipyard::HullBuyCommand,
        station_buy::{StationBuyCommand, STATION_BUY_ASK, STATION_BUY_BUTTON},
        ManagementRuntime, MANAGEMENT_PANE, MANAGEMENT_PANEL,
    };
}

/// The name of the Management pane's scrolling detail panel.
pub const MANAGEMENT_PANEL: &str = "ManagementPanel";

/// The Management pane's state that outlives its body: the result cue, the
/// armed station buy, the picked row, the Credits step and the view last
/// built.
#[derive(Resource, Default, Debug)]
pub struct ManagementRuntime {
    /// The picked list row. `None`, or a row no longer listed, picks the
    /// first row.
    pub picked: Option<ManagementPickType>,
    /// The picked Credits step, an index into the step amounts.
    pub transfer_step: usize,
    /// The list and detail last built.
    pub(crate) view: ManagementView,
    /// The last Buy, Board or Hire result's cue.
    pub cue: ActionCue,
    /// The first press of the station Buy armed it: the button reads
    /// Confirm and the next press buys. Escape, another button, a pane switch,
    /// closing the interface and a refused buy disarm it.
    pub(crate) confirm_buy: bool,
}

/// The living station the player ship is docked with, if any.
#[derive(SystemParam)]
pub(crate) struct StationDock<'w, 's> {
    player: Query<
        'w,
        's,
        &'static DockedShip,
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
    stations: Query<'w, 's, (), (With<StationMarker>, Without<DerelictShipMarker>)>,
}

impl StationDock<'_, '_> {
    /// The living station the player ship is docked with.
    pub(crate) fn station(&self) -> Option<Entity> {
        let docked = self.player.single().ok()?;
        let connection = self.connections.get(docked.connection).ok()?;
        [connection.first_ship, connection.second_ship]
            .into_iter()
            .find(|ship| self.stations.contains(*ship))
    }
}

/// The Management pane's body.
#[derive(Component)]
pub(crate) struct ManagementPaneMarker;

/// The Management pane's scrolling detail panel.
#[derive(Component)]
pub(crate) struct ManagementPanelMarker;

/// A scrolling viewport of the Management pane: the list or the detail.
#[derive(Component)]
pub(crate) struct ManagementScroll;

/// The name of the Management pane's body.
pub const MANAGEMENT_PANE: &str = "ManagementPane";

/// Build the Management pane body: the list and the detail side by side,
/// the docked station's blocks under the detail.
pub(crate) fn management_body(body: &mut ChildSpawnerCommands) {
    body.spawn((
        ManagementPaneMarker,
        Name::new(MANAGEMENT_PANE),
        crate::pane::view_split(),
    ))
    .with_children(|split| {
        spawn_management_split(split, |docked| {
            spawn_station_sale_block(docked);
            spawn_station_hull_list(docked);
            spawn_station_escort_list(docked);
        });
    });
}

/// The grid of offer cards inside a list: as many [`OFFER_CELL_PX`] columns
/// as fit, sharing the rest of the width evenly.
pub(crate) fn offer_rows() -> Node {
    Node {
        display: Display::Grid,
        grid_template_columns: vec![RepeatedGridTrack::minmax(
            GridTrackRepetition::AutoFill,
            MinTrackSizingFunction::Px(OFFER_CELL_PX),
            MaxTrackSizingFunction::Fraction(1.0),
        )],
        grid_auto_rows: vec![GridTrack::auto()],
        column_gap: px(metrics::GAP_L),
        row_gap: px(metrics::GAP_L),
        ..default()
    }
}

/// One offer card in [`offer_rows`]: it fills its grid cell.
pub(crate) fn offer_cell() -> impl Bundle {
    card()
}

/// Spawn the head of a hull card in `cell`: the 3D view of `hull`, the
/// hull's `name` line and its `length` line.
pub(crate) fn spawn_hull_card_head(
    cell: &mut ChildSpawnerCommands,
    hull: Entity,
    name: &str,
    length: &str,
) {
    // `sync_hull_previews` hands the image its hull's view. The frame takes
    // the card's width and the render target's aspect. The image is
    // absolute so its measure cannot size the card.
    cell.spawn(Node {
        width: percent(100),
        aspect_ratio: Some(HULL_PREVIEW_PX.x as f32 / HULL_PREVIEW_PX.y as f32),
        flex_shrink: 0.0,
        ..default()
    })
    .with_child((
        HullPreviewSlot { hull },
        ImageNode::default(),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            ..default()
        },
    ));
    cell.spawn(text(name, TextRole::Value));
    cell.spawn(text(length, TextRole::Body));
}

/// A card's foot: the price at its start, painted Danger while the balance
/// is `short` of it, and the verbs `verbs` spawns at its end. `price` `None`
/// leaves the start blank. The foot sits at the card's bottom, so feet line
/// up across a grid row.
pub(crate) fn spawn_card_foot(
    cell: &mut ChildSpawnerCommands,
    icons: &InterfaceIcons,
    price: Option<(u64, bool)>,
    verbs: impl FnOnce(&mut ChildSpawnerCommands),
) {
    cell.spawn(Node {
        width: percent(100),
        margin: UiRect::top(auto()),
        flex_wrap: FlexWrap::Wrap,
        row_gap: px(metrics::GAP_S),
        ..control_row(JustifyContent::SpaceBetween)
    })
    .with_children(|foot| {
        match price {
            Some((price_cr, short)) => {
                let tone = if short {
                    UiColorType::Danger
                } else {
                    UiColorType::Accent
                };
                spawn_credit_figure(foot, icons, price_cr, TextRole::Value, tone, ());
            }
            None => {
                foot.spawn(Node::default());
            }
        }
        foot.spawn(verb_row(RowAlign::End)).with_children(verbs);
    });
}

/// Least width of one offer card, in logical px: three fit a 1024 px window.
const OFFER_CELL_PX: f32 = 280.0;

/// Wheel-scroll the list or the detail while the pointer is over it.
pub(crate) fn scroll_management_pane(
    mut wheel: MessageReader<MouseWheel>,
    q_panel: Query<
        (&mut ScrollPosition, Option<&ComputedNode>, Option<&Hovered>),
        With<ManagementScroll>,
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

/// Close the open option lists when the Management pane leaves the screen:
/// a list is its own root, so the pane's despawn does not take it.
pub(crate) fn close_management_popups(
    mut commands: Commands,
    pause: Res<State<PauseStates>>,
    close: Res<crate::terminal::NovaOsCloseTransition>,
    pane: Res<crate::pane::InterfacePaneType>,
    roots: Query<Entity, With<PopupRoot>>,
    mut was_open: Local<bool>,
) {
    let open = crate::pane::interface_shown(&pause, &close)
        && *pane == crate::pane::InterfacePaneType::Management;
    if *was_open && !open {
        close_popups(&mut commands, &roots);
    }
    *was_open = open;
}

/// Play the cue a result queued.
pub(crate) fn play_management_cue(
    mut runtime: ResMut<ManagementRuntime>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    runtime.cue.tick(bank.as_deref(), &mut commands);
}

/// Drives the Management pane's list, detail, docked blocks and actions.
pub(crate) struct ManagementPanePlugin;

impl Plugin for ManagementPanePlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<ManagementRuntime>();
        app.init_resource::<HullPreviews>();
        app.init_resource::<HullInfoLine>();
        app.add_message::<HullBuyCommand>();
        app.add_message::<WorkerDealCommand>();
        app.add_message::<HireContractCommand>();
        app.add_message::<StationBuyCommand>();
        app.add_message::<StanceSettleCommand>();
        app.add_observer(disarm_station_buy_on_other_press);
        app.add_systems(
            Update,
            (
                end_hull_info,
                disarm_station_buy,
                sync_hull_info_header,
                apply_station_buy_commands,
                apply_station_hull_buy_commands,
                apply_station_worker_deal_commands,
                apply_station_settle_commands,
                scroll_management_pane,
                update_management_view,
                close_management_popups,
                update_station_sale_block,
                update_station_hull_list,
                update_station_escort_list,
                sync_hull_previews,
                mirror_hull_previews,
                play_management_cue,
            )
                .chain()
                .in_set(ManagementPaneSystems),
        );
    }
}

/// System set for the Management pane's per-frame work. It runs before
/// `ShipPaneSystems`: a hull buy clears the Ship pane's selection, so the
/// Ship pane does not read it back the same frame from sections queued to go.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct ManagementPaneSystems;
