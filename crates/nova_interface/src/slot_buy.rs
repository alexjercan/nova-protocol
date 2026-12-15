//! The buy of a station's next production slot, from the `+` row of the
//! Production pane's table and of the Stations pane's Production block.
//!
//! The first press on a row arms the buy ([`SlotBuyRuntime`]) and spends
//! nothing: the end of the row then holds a check and an X. The check, or a
//! second press on the armed row, buys the slot
//! ([`StationLedgerCommand::BuySlot`] at the armed price, which the ledger
//! refuses if the price has changed), after it reads the station's next
//! slot, its price and the balance again and finds them as armed. Esc, the
//! X, any other button, a pane switch, closing the interface, a change of
//! the slot or the price and a balance short of it disarm the buy.

use bevy::{ecs::system::SystemParam, prelude::*, ui::InteractionDisabled, ui_widgets::Activate};
use nova_events::prelude::GeneratedBodyId;
use nova_gameplay::prelude::*;
use nova_sound::prelude::*;
use nova_ui::{prelude::*, theme::UiColorType};
use nova_world_base::prelude::StationLedgerCommand;

use crate::{
    observe::{SlotBuyView, VerbView},
    pane::InterfacePaneType,
    stations::StationsReads,
};

/// Glob-import surface: `use nova_interface::slot_buy::prelude::*`.
pub mod prelude {
    pub use super::{SLOT_BUY_CANCEL, SLOT_BUY_CONFIRM};
}

/// The name of the check in an armed `+` row, which buys the slot.
pub const SLOT_BUY_CONFIRM: &str = "SlotBuyConfirm";
/// The name of the X in an armed `+` row, which disarms the buy.
pub const SLOT_BUY_CANCEL: &str = "SlotBuyCancel";

/// The `+` row of one owned station: the slot it buys next at the price
/// [`StationLedgerCommand::BuySlot`] charges, and whether the player's
/// balance covers that price.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct AddSlotRow {
    pub(crate) station: GeneratedBodyId,
    /// The station's name.
    pub(crate) name: String,
    /// The slot it buys, from 0.
    pub(crate) slot: usize,
    pub(crate) price_cr: u32,
    pub(crate) affordable: bool,
}

impl StationsReads<'_, '_> {
    /// The `+` row of every owned station, in station order. A station whose
    /// next price does not fit in a `u32` of credits has none; so does every
    /// station without the price table.
    pub(crate) fn add_slot_rows(&self) -> Vec<AddSlotRow> {
        let Some(table) = self.table.as_deref() else {
            return Vec::new();
        };
        let player_cr = self.player_cr();
        self.station_slots()
            .into_iter()
            .filter_map(|station| {
                let slot = station.ledger.slots.len();
                let price_cr = table.0.stations.next_slot_price_cr(slot)?;
                Some(AddSlotRow {
                    station: station.id.clone(),
                    name: station.name,
                    slot,
                    price_cr,
                    affordable: player_cr >= price_cr,
                })
            })
            .collect()
    }

    /// The `+` row of the owned station `id`.
    pub(crate) fn add_slot_row(&self, id: &GeneratedBodyId) -> Option<AddSlotRow> {
        self.add_slot_rows()
            .into_iter()
            .find(|add| add.station == *id)
    }
}

/// A buy the first press on a `+` row armed.
#[derive(Clone, Debug, PartialEq)]
struct ArmedSlotBuy {
    /// The pane of the row.
    pane: InterfacePaneType,
    /// The row as it read: the buy runs only while the live row still reads
    /// the same.
    add: AddSlotRow,
}

/// The armed slot buy, at most one.
#[derive(Resource, Default, Debug)]
pub(crate) struct SlotBuyRuntime(Option<ArmedSlotBuy>);

impl SlotBuyRuntime {
    /// The station whose `+` row is armed in `pane`.
    pub(crate) fn armed_in(&self, pane: InterfacePaneType) -> Option<&GeneratedBodyId> {
        self.0
            .as_ref()
            .filter(|armed| armed.pane == pane)
            .map(|armed| &armed.add.station)
    }

    /// Disarm a buy armed in `pane` unless its row is still one of `shown`,
    /// the `+` rows the pane shows now.
    pub(crate) fn keep(&mut self, pane: InterfacePaneType, shown: &[AddSlotRow]) {
        if self
            .0
            .as_ref()
            .is_some_and(|armed| armed.pane == pane && !shown.contains(&armed.add))
        {
            self.0 = None;
        }
    }

    /// Disarm a buy armed in `pane`. Returns whether one was.
    pub(crate) fn disarm(&mut self, pane: InterfacePaneType) -> bool {
        self.0.take_if(|armed| armed.pane == pane).is_some()
    }
}

/// A press that arms or buys: a `+` row, or the check of an armed one. Any
/// other press disarms.
#[derive(Component)]
struct SlotBuyPress;

/// What a slot-buy press reads and raises.
#[derive(SystemParam)]
struct SlotBuyer<'w, 's> {
    reads: StationsReads<'w, 's>,
    runtime: ResMut<'w, SlotBuyRuntime>,
    writer: MessageWriter<'w, StationLedgerCommand>,
    bank: Option<Res<'w, SoundBank<UiSfx>>>,
    commands: Commands<'w, 's>,
}

impl SlotBuyer<'_, '_> {
    /// Arm the buy of `add`, the row as `pane` shows it.
    fn arm(&mut self, pane: InterfacePaneType, add: &AddSlotRow) {
        self.runtime.0 = Some(ArmedSlotBuy {
            pane,
            add: add.clone(),
        });
        play_menu_select(&mut self.commands, self.bank.as_deref());
    }

    /// Buy the armed slot while the station's live `+` row reads as armed and
    /// the balance covers it; else buy nothing and buzz. Either way the buy
    /// disarms.
    fn buy(&mut self) {
        let Some(ArmedSlotBuy { add, .. }) = self.runtime.0.take() else {
            return;
        };
        let live = self.reads.add_slot_row(&add.station);
        if add.affordable && live.as_ref() == Some(&add) {
            self.writer.write(StationLedgerCommand::BuySlot {
                station: add.station,
                price_cr: add.price_cr,
            });
            play_menu_select(&mut self.commands, self.bank.as_deref());
        } else {
            play_menu_deny(&mut self.commands, self.bank.as_deref());
        }
    }
}

/// Spawn the `+` row `add` of `pane`'s table under the name `name`: `+`, Buy
/// slot, and its price under State, red while the balance is short. While
/// `armed`, the last column ends in a check, lit at rest, and an X. A row the
/// balance does not cover is dim and takes no press. `cols` are the table's
/// columns: `#`, Recipe and State, behind one for the station's tag while
/// `tagged`, and at least one more.
pub(crate) fn spawn_add_slot_row(
    table: &mut ChildSpawnerCommands,
    (pane, name): (InterfacePaneType, String),
    (cols, tagged): (&[TableColumn], bool),
    add: &AddSlotRow,
    armed: bool,
) {
    let mut entity = table.spawn((
        Name::new(name),
        table_row(),
        ButtonCueType::Owned,
        SlotBuyPress,
    ));
    entity.with_children(|cells| {
        let cols = if tagged {
            cells
                .spawn(table_cell(&cols[0]))
                .with_child(tag(&add.name, UiColorType::Nav));
            &cols[1..]
        } else {
            cols
        };
        cells
            .spawn(table_cell(&cols[0]))
            .with_child(cell_text("+", CellInkType::Body));
        cells
            .spawn(table_cell(&cols[1]))
            .with_child(cell_text(buy_slot_label(add), CellInkType::Body));
        cells
            .spawn(table_cell(&cols[2]))
            .with_child(value_unit_toned(
                cr_digits(u64::from(add.price_cr)),
                "cr",
                if add.affordable {
                    UiColorType::TextBody
                } else {
                    UiColorType::Danger
                },
            ));
        let last = cols.len() - 1;
        for col in &cols[3..last] {
            cells.spawn(table_cell(col));
        }
        cells.spawn(table_cell(&cols[last])).with_children(|cell| {
            if armed {
                spawn_ask(cell);
            }
        });
    });
    if !add.affordable {
        entity.insert((TableRow { muted: true }, InteractionDisabled));
        return;
    }
    let add = add.clone();
    entity.observe(move |_activate: On<Activate>, mut buyer: SlotBuyer| {
        // The second press confirms here, not only through the check: a
        // quick double press can land before the check spawns.
        if buyer.runtime.armed_in(pane) == Some(&add.station) {
            buyer.buy();
        } else {
            buyer.arm(pane, &add);
        }
    });
}

/// The Recipe cell of the `+` row `add`: `Buy slot 3`.
pub(crate) fn buy_slot_label(add: &AddSlotRow) -> String {
    format!("Buy slot {}", add.slot + 1)
}

/// The `+` row `add`, named `name`, as [`spawn_add_slot_row`] draws it:
/// disabled while the balance is short, and the check and the X while
/// `armed`.
pub(crate) fn slot_buy_view(name: String, add: &AddSlotRow, armed: bool) -> SlotBuyView {
    let gate = if add.affordable {
        VerbGate::Ready
    } else {
        VerbGate::Disabled
    };
    SlotBuyView {
        label: buy_slot_label(add),
        price: format!("{} cr", cr_digits(u64::from(add.price_cr))),
        short: !add.affordable,
        verb: VerbView::gated("Buy slot", name, &gate, String::new())
            .expect("the + row shows while its price fits"),
        armed,
        confirm: armed.then(|| SLOT_BUY_CONFIRM.to_string()),
        cancel: armed.then(|| SLOT_BUY_CANCEL.to_string()),
    }
}

/// The check and the X at the end of an armed row's last cell.
fn spawn_ask(cell: &mut ChildSpawnerCommands) {
    cell.spawn((
        Name::new(SLOT_BUY_CONFIRM),
        icon_button(IconButtonType::Confirm, CHECK_GLYPH, "Confirm"),
        ButtonCueType::Owned,
        IconButtonArmed,
        SlotBuyPress,
    ))
    .observe(|_activate: On<Activate>, mut buyer: SlotBuyer| buyer.buy())
    .entry::<Node>()
    .and_modify(|mut node| node.margin = UiRect::left(Val::Auto));
    // Any press but a SlotBuyPress disarms, so the X needs no handler of its
    // own.
    cell.spawn((
        Name::new(SLOT_BUY_CANCEL),
        icon_button(IconButtonType::Dismiss, CLOSE_GLYPH, "Cancel"),
        ButtonCueType::Back,
    ));
}

/// Disarm the slot buy when the player presses any button but the check or a
/// `+` row, which arms its own station's buy.
fn disarm_on_other_press(
    activate: On<Activate>,
    q_presses: Query<(), With<SlotBuyPress>>,
    mut runtime: ResMut<SlotBuyRuntime>,
) {
    if runtime.0.is_some() && !q_presses.contains(activate.entity) {
        runtime.0 = None;
    }
}

/// Drives the slot buy of the Production and Stations panes.
pub(crate) struct SlotBuyPlugin;

impl Plugin for SlotBuyPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<SlotBuyRuntime>();
        app.add_observer(disarm_on_other_press);
    }
}
