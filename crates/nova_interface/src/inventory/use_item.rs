//! The detail's `Use` verb: one click on the player's own row of an item
//! that has a `Consumable` uses one, docked or not.
//!
//! The click writes a [`ConsumableUseRequest`], which passes or refuses by
//! `use_consumables`. The verb sits in the detail's action box, only while the
//! picked row is the player's own row of a consumable item, and is disabled
//! while that rule would refuse, read off the same facts
//! ([`ConsumableFactsQuery`]), so a press never does nothing. The row's count drops by one on a use. The interface holds the game clock, so
//! a repair started here runs once the interface closes.

use bevy::{prelude::*, ui_widgets::Activate};
use nova_gameplay::prelude::{
    plan_consumable_use, GameConsumables, ItemDesignId, PlayerSpaceshipMarker, ShipInventory,
};
use nova_ship::prelude::{ConsumableFactsQuery, ConsumableUseRequest};
use nova_ui::prelude::{ButtonSpec, VerbGate};

use super::{InventoryRuntime, InventorySideType};
use crate::pane::gated_verb;

/// The name of the detail's Use verb.
pub const INVENTORY_USE_BUTTON: &str = "InventoryUse";

/// Marker for the detail's Use verb.
#[derive(Component, Clone, Copy, Debug)]
pub(crate) struct InventoryUseButton;

/// Spawn the Use verb into the verb row of a [`selected_consumable`]'s
/// detail, hidden until [`update_inventory_use_button`] writes [`read_use_gate`].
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
pub(crate) fn selected_consumable<'a>(
    runtime: &'a InventoryRuntime,
    consumables: &GameConsumables,
) -> Option<&'a ItemDesignId> {
    let (side, item) = runtime.picked_item()?;
    (*side == InventorySideType::Own && consumables.get(item).is_some()).then_some(item)
}

/// Show the Use verb while the selected row is the player's own row of a
/// consumable item, and enable it while a use would pass.
pub(crate) fn update_inventory_use_button(
    In(wanted): In<VerbGate>,
    mut q_button: Query<&mut VerbGate, With<InventoryUseButton>>,
) {
    for mut gate in &mut q_button {
        gate.set_if_neq(wanted.clone());
    }
}

/// The Use verb's gate as [`use_gate`] reads it now: the button's and the
/// player view's.
pub(crate) fn read_use_gate(
    runtime: Res<InventoryRuntime>,
    consumables: Option<Res<GameConsumables>>,
    player: Option<Single<(Entity, &ShipInventory), With<PlayerSpaceshipMarker>>>,
    q_facts: ConsumableFactsQuery,
) -> VerbGate {
    use_gate(
        &runtime,
        consumables.as_deref(),
        player.as_deref().copied(),
        &q_facts,
    )
}

/// The Use verb's gate: hidden unless the selected row is the player's own
/// row of a consumable item, then ready while a use would pass.
pub(crate) fn use_gate(
    runtime: &InventoryRuntime,
    consumables: Option<&GameConsumables>,
    player: Option<(Entity, &ShipInventory)>,
    q_facts: &ConsumableFactsQuery,
) -> VerbGate {
    let usable = consumables.and_then(|consumables| {
        let item = selected_consumable(runtime, consumables)?;
        let design = consumables.design(item);
        let (ship, hold) = player?;
        let facts = q_facts.facts(ship, design, hold)?;
        Some(plan_consumable_use(design, &facts).is_ok())
    });
    match usable {
        None => VerbGate::Hidden,
        Some(false) => VerbGate::Disabled,
        Some(true) => VerbGate::Ready,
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
