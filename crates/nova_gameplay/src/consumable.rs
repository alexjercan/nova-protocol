//! Runtime rules for item use and timed repair.

use bevy::prelude::*;

/// Shared by the Inventory pane and the ship's item-use system.
pub mod prelude {
    pub use super::{
        plan_consumable_use, plan_repair_split, ConsumableRefusalType, ConsumableUseFacts,
    };
}

/// What a use reads off the ship, gathered by the caller.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConsumableUseFacts {
    /// Units of the item in the hold, less what running repair jobs hold
    /// back.
    pub held: u32,
    /// Whether an effect runs on the ship.
    pub running: bool,
    /// Whether a live, enabled section is below its full health.
    pub damaged: bool,
}

/// Why a use takes nothing, in check order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
pub enum ConsumableRefusalType {
    /// The hold carries none of the item.
    NoneHeld,
    /// An effect runs on the ship.
    Running,
    /// A repair, and no live section is damaged.
    NothingToRepair,
}

/// Check a repair use against `facts`, in
/// [`ConsumableRefusalType`] order. A pass takes one item; a refusal takes
/// nothing.
pub fn plan_consumable_use(facts: &ConsumableUseFacts) -> Result<(), ConsumableRefusalType> {
    if facts.held == 0 {
        return Err(ConsumableRefusalType::NoneHeld);
    }
    if facts.running {
        return Err(ConsumableRefusalType::Running);
    }
    if !facts.damaged {
        return Err(ConsumableRefusalType::NothingToRepair);
    }
    Ok(())
}

/// Share `amount` health over `sections`, each `(current, max)`: the section
/// with the lowest share `current / max` first, filled to its max, then the
/// next, until `amount` runs out. A section at 0 health (lost) or at its max
/// takes nothing. Ties go to the earlier section. Returns `(index, new
/// current)` for each section that took health, in the order they took it.
/// What no section takes is lost.
pub fn plan_repair_split(amount: f32, sections: &[(f32, f32)]) -> Vec<(usize, f32)> {
    let mut order: Vec<usize> = (0..sections.len())
        .filter(|&index| {
            let (current, max) = sections[index];
            current > 0.0 && max > 0.0 && current < max
        })
        .collect();
    let share = |index: usize| sections[index].0 / sections[index].1;
    order.sort_by(|a, b| share(*a).total_cmp(&share(*b)).then(a.cmp(b)));
    let mut left = amount.max(0.0);
    let mut healed = Vec::new();
    for index in order {
        if left <= 0.0 {
            break;
        }
        let (current, max) = sections[index];
        let given = left.min(max - current);
        left -= given;
        healed.push((index, current + given));
    }
    healed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_use_is_refused_in_check_order() {
        let facts = ConsumableUseFacts {
            held: 0,
            running: true,
            ..default()
        };
        assert_eq!(
            plan_consumable_use(&facts),
            Err(ConsumableRefusalType::NoneHeld)
        );
        let facts = ConsumableUseFacts {
            held: 1,
            running: true,
            ..default()
        };
        assert_eq!(
            plan_consumable_use(&facts),
            Err(ConsumableRefusalType::Running)
        );
        let facts = ConsumableUseFacts {
            held: 1,
            ..default()
        };
        assert_eq!(
            plan_consumable_use(&facts),
            Err(ConsumableRefusalType::NothingToRepair)
        );
        let damaged = ConsumableUseFacts {
            held: 1,
            damaged: true,
            ..default()
        };
        assert_eq!(plan_consumable_use(&damaged), Ok(()));
    }

    #[test]
    fn a_repair_heals_the_lowest_share_first_and_carries_at_max() {
        // Shares: 0.5, 0.25, lost, full, 0.9.
        let sections = [
            (50.0, 100.0),
            (50.0, 200.0),
            (0.0, 100.0),
            (100.0, 100.0),
            (90.0, 100.0),
        ];
        assert_eq!(plan_repair_split(10.0, &sections), vec![(1, 60.0)]);
        // 150 fills section 1 and carries 0 to the rest.
        assert_eq!(plan_repair_split(150.0, &sections), vec![(1, 200.0)]);
        // 210 fills 1 (150), then 0 (50), then 10 into 4; nothing reaches the
        // lost or full ones.
        assert_eq!(
            plan_repair_split(210.0, &sections),
            vec![(1, 200.0), (0, 100.0), (4, 100.0)]
        );
        assert!(plan_repair_split(10.0, &[(0.0, 100.0), (100.0, 100.0)]).is_empty());
    }
}
