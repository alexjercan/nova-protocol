//! The detail's `Use` verb: one click on the player's own row of an item
//! that has a `Consumable` uses one, docked or not.
//!
//! The click writes a [`ConsumableUseRequest`], which passes or refuses by
//! `use_consumables`. The verb sits in the detail's verb row, hidden (and
//! taking no space) unless the picked row is the player's own row of a
//! consumable item and no station helm holds, and disabled while that rule would refuse, read off the
//! same facts ([`ConsumableFactsQuery`]), so a press never does nothing. The
//! row's count drops by one on a use. The interface holds the game clock, so
//! a repair started here runs once the interface closes.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::{
    plan_consumable_use, GameConsumables, ItemDesignId, PlayerSpaceshipMarker, ShipInventory,
};
use nova_ship::prelude::{ConsumableFactsQuery, ConsumableUseRequest, StationHelm};
use nova_ui::prelude::{ButtonSpec, VerbGate};

use super::{InventoryRuntime, InventorySideType};
use crate::pane::gated_verb;

/// The name of the detail's Use verb.
pub const INVENTORY_USE_BUTTON: &str = "InventoryUse";

/// Marker for the detail's Use verb.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct InventoryUseButton;

/// Spawn the Use verb into the detail's verb row, hidden until
/// [`update_inventory_use_button`] reads the picked row.
pub(crate) fn spawn_inventory_use_button(verbs: &mut ChildSpawnerCommands) {
    gated_verb(
        verbs,
        INVENTORY_USE_BUTTON.to_string(),
        ButtonSpec::control("Use"),
        VerbGate::Hidden,
    )
    .insert(InventoryUseButton)
    .observe(on_inventory_use_button);
}

/// The consumable item of the selected row, while it is the player's own row
/// and the item has a consumable.
fn selected_consumable<'a>(
    runtime: &'a InventoryRuntime,
    consumables: &GameConsumables,
) -> Option<&'a ItemDesignId> {
    let (side, item) = runtime.selected.as_ref()?;
    (*side == InventorySideType::Own && consumables.get(item).is_some()).then_some(item)
}

/// Show the Use verb while the selected row is the player's own row of a
/// consumable item, and enable it while a use would pass.
pub(crate) fn update_inventory_use_button(
    runtime: Res<InventoryRuntime>,
    consumables: Option<Res<GameConsumables>>,
    player: Option<Single<(Entity, &ShipInventory), With<PlayerSpaceshipMarker>>>,
    q_facts: ConsumableFactsQuery,
    helm: Res<StationHelm>,
    mut q_button: Query<&mut VerbGate, With<InventoryUseButton>>,
) {
    // Under the station helm the own rows are the station's hold, and a
    // consumable acts on a ship.
    let consumables = consumables.filter(|_| helm.0.is_none());
    let usable = consumables.as_deref().and_then(|consumables| {
        let item = selected_consumable(&runtime, consumables)?;
        let design = consumables.design(item);
        let (ship, hold) = *player.as_deref()?;
        let facts = q_facts.facts(ship, design, hold)?;
        Some(plan_consumable_use(design, &facts).is_ok())
    });
    let wanted = match usable {
        None => VerbGate::Hidden,
        Some(false) => VerbGate::Disabled,
        Some(true) => VerbGate::Ready,
    };
    for mut gate in &mut q_button {
        gate.set_if_neq(wanted.clone());
    }
}

/// Ask to use one of the selected consumable item on the player ship. The
/// button widget drops a press on a disabled button, and this guard one on a
/// verb whose gate is not ready; a refusal that slips past both in the same
/// frame keeps the item and plays the deny cue.
fn on_inventory_use_button(
    activate: On<Activate>,
    q_button: Query<&VerbGate, With<InventoryUseButton>>,
    runtime: Res<InventoryRuntime>,
    consumables: Option<Res<GameConsumables>>,
    player: Option<Single<Entity, With<PlayerSpaceshipMarker>>>,
    mut requests: MessageWriter<ConsumableUseRequest>,
) {
    if q_button
        .get(activate.entity)
        .map_or(true, |gate| *gate != VerbGate::Ready)
    {
        return;
    }
    let (Some(player), Some(consumables)) = (player, consumables.as_deref()) else {
        return;
    };
    let Some(item) = selected_consumable(&runtime, consumables) else {
        return;
    };
    requests.write(ConsumableUseRequest {
        ship: *player,
        item: item.clone(),
    });
}
