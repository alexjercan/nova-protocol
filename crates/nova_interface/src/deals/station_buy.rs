//! Buy station: the docked station's price and the two-press buy.
//!
//! While the player ship is docked at a living station a civilization keeps
//! (generated with the world, so it wears a [`GeneratedBodyId`]), the
//! Stations pane shows its price ([`station_price_cr`]) and a Buy station
//! button, disabled with the price painted Danger while the balance is
//! short. A station a civilization sells to its allies only shows a
//! disabled Buy station beside an `ALLIES ONLY` tag. A click raises a
//! [`StationBuyCommand`] on the second press: the first arms the buy, a green
//! Confirm takes Buy's box and a red Cancel opens at its left (see
//! [`DealsRuntime::confirm_buy`]).
//! [`apply_station_buy_commands`] plans it with [`plan_station_buy`],
//! charges the price as a `StationBuy` credit change, queues one
//! `StationBought` report and makes the station the player's
//! ([`owned_station`]). A ship, a dead station and a station a scenario
//! placed by hand are not for sale: no civilization sells them.
//!
//! Touch this module when changing what Buy station does.

use bevy::{ecs::system::SystemParam, prelude::*, ui_widgets::Activate};
use nova_events::prelude::{CreditChangeCauseType, EntityId, GeneratedBodyId};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;
use nova_sound::prelude::*;
use nova_ui::prelude::*;

use super::DealsRuntime;
use crate::pane::{ActionOutcomeType, InterfacePaneType};

/// The name of the Buy station button, and of the Confirm that takes its box
/// while the buy is armed.
pub const STATION_BUY_BUTTON: &str = "StationBuy";

/// The name of the Cancel button at the armed Confirm's left.
pub const STATION_BUY_CANCEL_BUTTON: &str = "StationBuyCancel";

/// The width of the box Buy station stands in; Confirm fills it while the
/// buy is armed, so both presses of the buy are at one point.
pub(crate) const BUY_BOX_PX: f32 = 96.0;

/// The width of the armed buy's Cancel, and the narrowest its verbs get: in
/// a pane narrower still they reach left, into the gap beside the pane, so
/// the window's edge cuts none of them.
pub(crate) const BUY_CANCEL_PX: f32 = 64.0;

/// The width of the armed buy's verbs: [`BUY_CANCEL_PX`], the gap and
/// [`BUY_BOX_PX`]. Both states of the line take it, or the whole of a
/// narrower pane, so the line wraps the same way in both and Confirm stands
/// where Buy station was pressed.
pub(crate) const BUY_VERBS_PX: f32 = BUY_CANCEL_PX + metrics::GAP + BUY_BOX_PX;

/// A request to buy the docked station, raised by the Stations pane's Buy
/// station button.
#[derive(Message, Clone, Debug)]
pub struct StationBuyCommand;

/// The docked station a buy reads: the player ship, the station, whether it
/// is for sale, its price and its name.
pub(crate) struct DockedStation {
    pub(crate) player: Entity,
    pub(crate) station: Entity,
    pub(crate) sale: StationSaleType,
    pub(crate) price_cr: u64,
    pub(crate) name: String,
}

/// The player ship, the partner it is docked with, and every station fact
/// the buy rule reads.
#[derive(SystemParam)]
pub(crate) struct StationSale<'w, 's> {
    items: Option<Res<'w, GameItems>>,
    recipes: Option<Res<'w, GameRecipes>>,
    player: Query<
        'w,
        's,
        (Entity, Option<&'static DockedShip>),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    connections: Query<'w, 's, &'static DockingConnection>,
    stations: Query<
        'w,
        's,
        (
            Option<&'static Name>,
            &'static ShipInventory,
            &'static ShipCredits,
            Option<&'static Children>,
            Has<DerelictShipMarker>,
            Has<OwnedStationMarker>,
            Has<GeneratedBodyId>,
            &'static Allegiance,
        ),
        With<StationMarker>,
    >,
    sections: Query<'w, 's, &'static SectionBuildConfig, With<SectionMarker>>,
}

impl StationSale<'_, '_> {
    /// The station the player ship is docked with, or `None` while it is not
    /// docked, docked with a ship, or the item catalog is missing.
    pub(crate) fn docked(&self) -> Option<DockedStation> {
        let items = self.items.as_deref()?;
        let (player, docked) = self.player.single().ok()?;
        let connection = self.connections.get(docked?.connection).ok()?;
        let station = if connection.first_ship == player {
            connection.second_ship
        } else {
            connection.first_ship
        };
        let (name, stock, credits, children, derelict, owned, generated, side) =
            self.stations.get(station).ok()?;
        let sale = if owned {
            StationSaleType::Owned
        } else if !generated || derelict {
            StationSaleType::NotForSale
        } else if *side == Allegiance::Player {
            StationSaleType::ForSale
        } else {
            StationSaleType::NotAllied
        };
        let sections = children
            .into_iter()
            .flatten()
            .filter_map(|child| self.sections.get(*child).ok())
            .map(|config| config.0.base.id.as_str());
        Some(DockedStation {
            player,
            station,
            sale,
            price_cr: station_price_cr(items, self.recipes.as_deref()?, sections, stock, credits.0),
            name: name.map_or_else(|| "This station".to_string(), ToString::to_string),
        })
    }
}

/// How Buy station answers a refused buy: hidden where no buy can happen,
/// tagged when the civilization sells to allies only, disabled while the
/// balance is short (the price shows red).
pub(crate) fn station_gate(refusal: Option<&StationBuyRefusalType>) -> VerbGate {
    match refusal {
        None => VerbGate::Ready,
        Some(
            StationBuyRefusalType::NotDocked
            | StationBuyRefusalType::NotForSale
            | StationBuyRefusalType::AlreadyOwned,
        ) => VerbGate::Hidden,
        Some(StationBuyRefusalType::NotAllied) => VerbGate::Tagged("ALLIES ONLY"),
        Some(StationBuyRefusalType::InsufficientCredits { .. }) => VerbGate::Disabled,
    }
}

/// Take the Buy button's step: the first press arms the buy, the second
/// raises a [`StationBuyCommand`]. The arming press plays the select cue; the
/// buy is silent, as its outcome plays the one cue.
pub(crate) fn on_station_buy_button(
    _activate: On<Activate>,
    mut runtime: ResMut<DealsRuntime>,
    mut buys: MessageWriter<StationBuyCommand>,
    bank: Option<Res<SoundBank<UiSfx>>>,
    mut commands: Commands,
) {
    if runtime.confirm_buy {
        runtime.confirm_buy = false;
        buys.write(StationBuyCommand);
    } else {
        runtime.confirm_buy = true;
        play_menu_select(&mut commands, bank.as_deref());
    }
}

/// Disarm the buy when the player presses any other button.
pub(crate) fn disarm_station_buy_on_other_press(
    activate: On<Activate>,
    q_names: Query<&Name>,
    mut runtime: ResMut<DealsRuntime>,
) {
    if !runtime.confirm_buy {
        return;
    }
    let is_buy = q_names
        .get(activate.entity)
        .is_ok_and(|name| name.as_str() == STATION_BUY_BUTTON);
    if !is_buy {
        runtime.confirm_buy = false;
    }
}

/// Disarm the buy once the Stations pane is not the open pane, or the buy is
/// refused: not docked at a station for sale, or short of its price.
pub(crate) fn disarm_station_buy(
    mut runtime: ResMut<DealsRuntime>,
    pause: Res<State<PauseStates>>,
    pane: Res<InterfacePaneType>,
    sale: StationSale,
    q_credits: Query<&ShipCredits>,
) {
    if !runtime.confirm_buy {
        return;
    }
    let open = *pause.get() == PauseStates::Interface && *pane == InterfacePaneType::Stations;
    let allowed = sale.docked().is_some_and(|docked| {
        let own_cr = q_credits.get(docked.player).map_or(0, |credits| credits.0);
        plan_station_buy(docked.price_cr, Some(docked.sale), own_cr).is_ok()
    });
    if !(open && allowed) {
        runtime.confirm_buy = false;
    }
}

/// Apply [`StationBuyCommand`]s by the [`plan_station_buy`] rule: charge the
/// price with a `StationBuy` credit change on the player ship, queue one
/// `StationBought` report and make the station the player's
/// ([`owned_station`]: owned, on the Player side, no longer named for its
/// civilization). The price goes to the civilization, so the station's
/// balance does not move.
/// A refusal changes nothing and plays the deny cue.
///
/// # Panics
///
/// On a station for sale with no scenario id: every generated station wears
/// one.
pub(crate) fn apply_station_buy_commands(
    mut messages: MessageReader<StationBuyCommand>,
    mut runtime: ResMut<DealsRuntime>,
    mut commands: Commands,
    sale: StationSale,
    q_ids: Query<&EntityId>,
    // The player ship; a station's balance is not touched, and the sale
    // reads every station's.
    mut q_credits: Query<(&mut ShipCredits, &mut ShipInventoryReports), Without<StationMarker>>,
) {
    if messages.is_empty() {
        return;
    }
    // One buy per frame: the marker lands with the commands, so a second
    // command this frame would plan against a station not yet owned.
    messages.clear();
    let Some(docked) = sale.docked() else {
        runtime.cue.raise(ActionOutcomeType::Refused);
        return;
    };
    let Ok((mut own_cr, mut reports)) = q_credits.get_mut(docked.player) else {
        panic!("station buy: the player ship carries credits and reports");
    };
    let plan = match plan_station_buy(docked.price_cr, Some(docked.sale), own_cr.0) {
        Ok(plan) => plan,
        Err(refusal) => {
            debug!("nova_interface: refused: {refusal:?}");
            runtime.cue.raise(ActionOutcomeType::Refused);
            return;
        }
    };
    let station_id = q_ids.get(docked.station).unwrap_or_else(|_| {
        panic!(
            "station buy: station {:?} is for sale but has no scenario id",
            docked.station
        )
    });
    reports.change_credits(&mut own_cr, plan.own_cr, CreditChangeCauseType::StationBuy);
    reports.0.push(ShipInventoryReport::StationBought {
        station: station_id.0.clone(),
        price_cr: plan.price_cr,
    });
    // A bought station drops its civilization's name, so its generated
    // identity goes with it.
    commands
        .entity(docked.station)
        .insert(owned_station())
        .remove::<HullIdentity>();
    runtime.cue.raise(ActionOutcomeType::Done);
    info!(
        "station buy: {} ({:?}) is the player's for {} cr",
        docked.name, docked.station, plan.price_cr
    );
}
