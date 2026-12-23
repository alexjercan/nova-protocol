//! The player's achievement record: what is unlocked and the career counts
//! the counted achievements wait on. One record for the whole profile, across
//! every save.

use std::collections::BTreeSet;

use bevy::prelude::*;
use serde::{Deserialize, Serialize};

use crate::catalog::{AchievementType, CareerCounterType};

/// Career counts kept across every save.
///
/// Every field carries a serde default, so a record written before a field
/// existed still loads.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CareerCounters {
    /// The most credits the player's controlled hull has held.
    #[serde(default)]
    pub best_credits: u32,
    /// Job board contracts handed in.
    #[serde(default)]
    pub contracts_handed_in: u32,
    /// Ships the player destroyed or neutralized.
    #[serde(default)]
    pub ships_defeated: u32,
    /// The start role ids whose charter the player completed.
    #[serde(default)]
    pub chartered_roles: BTreeSet<String>,
}

impl CareerCounters {
    /// The value of `counter`.
    pub fn get(&self, counter: CareerCounterType) -> u64 {
        match counter {
            CareerCounterType::BestCredits => u64::from(self.best_credits),
            CareerCounterType::ContractsHandedIn => u64::from(self.contracts_handed_in),
            CareerCounterType::ShipsDefeated => u64::from(self.ships_defeated),
        }
    }
}

/// What the player has unlocked, and the career counts.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct AchievementProgress {
    unlocked: BTreeSet<AchievementType>,
    /// Ids a record carried that this build does not award. Kept, so a
    /// player who runs an older build for one session does not lose what a
    /// newer one unlocked.
    retired: BTreeSet<String>,
    /// The career counts.
    pub career: CareerCounters,
}

impl AchievementProgress {
    /// A record of `unlocked` ids and `career` counts. An id this build does
    /// not award is kept as retired.
    pub fn seeded(unlocked: impl IntoIterator<Item = String>, career: CareerCounters) -> Self {
        let mut progress = Self {
            career,
            ..Self::default()
        };
        for id in unlocked {
            match AchievementType::from_id(&id) {
                Some(achievement) => {
                    progress.unlocked.insert(achievement);
                }
                None => {
                    progress.retired.insert(id);
                }
            }
        }
        progress
    }

    /// Every unlocked id, retired ones included, in id order.
    pub fn unlocked_ids(&self) -> BTreeSet<String> {
        self.unlocked
            .iter()
            .map(|achievement| achievement.id().to_string())
            .chain(self.retired.iter().cloned())
            .collect()
    }

    /// Whether `achievement` is unlocked.
    pub fn is_unlocked(&self, achievement: AchievementType) -> bool {
        self.unlocked.contains(&achievement)
    }

    /// Unlock `achievement`. Returns whether it was locked before: a second
    /// unlock changes nothing and returns `false`.
    pub fn unlock(&mut self, achievement: AchievementType) -> bool {
        self.unlocked.insert(achievement)
    }

    /// How many achievements this build awards are unlocked.
    pub fn unlocked_count(&self) -> usize {
        self.unlocked.len()
    }

    /// The counted achievements whose count is met and which are still
    /// locked, in catalog order.
    pub fn counters_met(&self) -> Vec<AchievementType> {
        AchievementType::ALL
            .into_iter()
            .filter(|achievement| !self.is_unlocked(*achievement))
            .filter(|achievement| {
                achievement
                    .counter()
                    .is_some_and(|(counter, need)| self.career.get(counter) >= need)
            })
            .collect()
    }

    /// `(have, need)` of a counted achievement; `None` for a one-shot.
    /// `have` stops at `need`.
    pub fn counter_progress(&self, achievement: AchievementType) -> Option<(u64, u64)> {
        let (counter, need) = achievement.counter()?;
        Some((self.career.get(counter).min(need), need))
    }

    /// How many of `roles`, the start role ids the content ships, have a
    /// completed charter.
    pub fn roles_chartered<'a>(&self, roles: impl IntoIterator<Item = &'a str>) -> (u64, u64) {
        let mut have = 0;
        let mut need = 0;
        for role in roles {
            need += 1;
            if self.career.chartered_roles.contains(role) {
                have += 1;
            }
        }
        (have, need)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_second_unlock_is_not_a_new_one() {
        let mut progress = AchievementProgress::default();
        assert!(progress.unlock(AchievementType::FirstDock));
        assert!(!progress.unlock(AchievementType::FirstDock));
        assert_eq!(progress.unlocked_count(), 1);
    }

    /// A newer build's achievement survives a session in this one.
    #[test]
    fn an_id_this_build_does_not_award_survives_a_round_trip() {
        let progress = AchievementProgress::seeded(
            ["first_dock".to_string(), "from_a_newer_build".to_string()],
            CareerCounters::default(),
        );
        assert!(progress.is_unlocked(AchievementType::FirstDock));
        assert_eq!(progress.unlocked_count(), 1);
        assert_eq!(
            progress.unlocked_ids().into_iter().collect::<Vec<_>>(),
            ["first_dock", "from_a_newer_build"]
        );
    }

    #[test]
    fn a_met_count_names_every_tier_it_reaches_and_no_unlocked_one() {
        let mut progress = AchievementProgress::default();
        progress.career.contracts_handed_in = 5;
        progress.unlock(AchievementType::FirstContract);
        assert_eq!(progress.counters_met(), [AchievementType::Contractor5]);
        assert_eq!(
            progress.counter_progress(AchievementType::Contractor10),
            Some((5, 10))
        );
    }
}
