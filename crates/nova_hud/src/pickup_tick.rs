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

#[cfg(test)]
mod tests {
    use nova_gameplay::test_support::test_items;

    use super::*;
    use crate::prelude::{HudNoticeCueType, HudNoticeLineType, HudPickup};

    /// The tick wiring with the fixture item catalog, a player hull with one
    /// intake, and another hull with one intake.
    fn tick_app() -> (App, Entity, Entity) {
        let mut app = App::new();
        app.add_plugins(MinimalPlugins);
        app.insert_resource(GameItems::new(test_items().iter().cloned()));
        app.add_plugins(PickupTickPlugin);
        let player = app
            .world_mut()
            .spawn((SpaceshipRootMarker, PlayerSpaceshipMarker))
            .id();
        let player_intake = app.world_mut().spawn(ChildOf(player)).id();
        let other = app.world_mut().spawn(SpaceshipRootMarker).id();
        let other_intake = app.world_mut().spawn(ChildOf(other)).id();
        app.update();
        (app, player_intake, other_intake)
    }

    fn take(app: &mut App, intake: Entity, stacks: &[(&ItemDesignId, u32, u32)]) {
        app.world_mut().trigger(CargoCanisterTaken {
            entity: intake,
            stacks: stacks
                .iter()
                .map(|(item, count, hold_total)| TakenStack {
                    item: (*item).clone(),
                    count: *count,
                    hold_total: *hold_total,
                })
                .collect(),
        });
    }

    fn posted(app: &mut App) -> Vec<HudNotice> {
        app.world_mut()
            .resource_mut::<Messages<HudNotice>>()
            .drain()
            .collect()
    }

    #[test]
    fn a_take_posts_one_pickup_line_per_stack_in_order_and_another_hulls_take_posts_nothing() {
        let (mut app, intake, other_intake) = tick_app();
        let plate = ItemDesignId::from(ItemRoleType::HullPlate.id());
        let ore = ItemDesignId::from(ItemRoleType::StoneOre.id());
        take(&mut app, intake, &[(&plate, 2, 6), (&ore, 30, 70)]);
        let posted_notices = posted(&mut app);
        let expected = [(&plate, 2, 6), (&ore, 30, 70)];
        assert_eq!(posted_notices.len(), expected.len());
        for (notice, (item, amount, hold_total)) in posted_notices.into_iter().zip(expected) {
            assert_eq!(
                notice.line,
                HudNoticeLineType::Pickup(HudPickup {
                    item: item.clone(),
                    amount,
                    hold_total,
                })
            );
            assert_eq!(notice.cue, HudNoticeCueType::Silent);
        }

        take(&mut app, other_intake, &[(&plate, 1, 1)]);
        assert!(
            posted(&mut app).is_empty(),
            "another hull's take is not the player's news"
        );
    }

    #[test]
    #[should_panic(expected = "item 'unknown_pickup' is not in the loaded item catalog")]
    fn a_player_take_with_an_unknown_item_fails_instead_of_printing_its_id() {
        let (mut app, intake, _) = tick_app();
        take(&mut app, intake, &[(&"unknown_pickup".into(), 1, 1)]);
    }
}
