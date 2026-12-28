//! Post each stack the player's intake takes to the HUD notice column.
//!
//! A take already has a sound (the intake's `take_sound`) and a light (the
//! intake's warm blink); the tick is the part that says WHAT came aboard,
//! which neither of those can. It reads the moved count and post-take hold
//! total from [`CargoCanisterTaken`], the event the sound plays on. The
//! notice column merges repeats while they show. The hold's contents are
//! news on every graphics tier.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use super::hud_notice::HudNotice;

/// `PickupTickPlugin`.
pub mod prelude {
    pub use super::PickupTickPlugin;
}

/// Posts a notice line per stack the player's intake takes; the column is
/// `HudNoticePlugin`'s.
#[derive(Default)]
pub struct PickupTickPlugin;

impl Plugin for PickupTickPlugin {
    fn build(&self, app: &mut App) {
        // Owned by `HudNoticePlugin`; registered here as well so the tick
        // stands alone. A second registration is a no-op.
        app.add_message::<HudNotice>();
        app.add_observer(post_pickup_tick);
    }
}

/// One line per stack the player's intake took, in the take's order; a take
/// on any other hull is not the player's news.
fn post_pickup_tick(
    taken: On<CargoCanisterTaken>,
    items: Res<GameItems>,
    q_child_of: Query<&ChildOf>,
    q_player: Query<(), With<PlayerSpaceshipMarker>>,
    mut notices: MessageWriter<HudNotice>,
) {
    if !q_child_of
        .iter_ancestors(taken.entity)
        .any(|hull| q_player.contains(hull))
    {
        return;
    }
    for stack in &taken.stacks {
        let item = items.design(&stack.item);
        debug!(
            "pickup_tick: +{} {} ({})",
            stack.count, item.name, stack.hold_total
        );
        notices.write(HudNotice::pickup(stack));
    }
}
