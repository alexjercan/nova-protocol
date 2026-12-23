//! The one door an unlock goes through: the gate, the record, the
//! [`AchievementUnlocked`] message and the HUD notice.

use bevy::{ecs::system::SystemParam, prelude::*};
use nova_gameplay::prelude::GameMode;
use nova_hud::prelude::HudNotice;

use crate::{
    catalog::AchievementType,
    progress::{AchievementProgress, CareerCounters},
    store::AchievementStoreAccess,
};

/// An achievement went from locked to unlocked in play. Written once per
/// achievement, ever: a repeat trigger and a platform sync write none.
#[derive(Message, Clone, Copy, Debug, PartialEq, Eq)]
pub struct AchievementUnlocked(pub AchievementType);

/// The award side of the record, for a trigger.
///
/// Awards only in a played game ([`GameMode::NewGame`]: New Game, Load, the
/// Scenarios menu, Lessons) of an app that awards
/// ([`AchievementStoreAccess::awards`]). The Sandbox editor and a scripted run
/// award nothing and count nothing.
#[derive(SystemParam)]
pub struct Achievements<'w> {
    progress: ResMut<'w, AchievementProgress>,
    access: Res<'w, AchievementStoreAccess>,
    mode: Option<Res<'w, GameMode>>,
    unlocked: MessageWriter<'w, AchievementUnlocked>,
}

impl Achievements<'_> {
    /// Whether this frame's play awards.
    pub fn live(&self) -> bool {
        self.access.awards() && self.mode.as_deref() == Some(&GameMode::NewGame)
    }

    /// Unlock `achievement` if play awards and it is locked.
    pub fn unlock(&mut self, achievement: AchievementType) {
        if !self.live() || self.progress.is_unlocked(achievement) {
            return;
        }
        self.progress.unlock(achievement);
        info!("achievements: '{}' unlocked", achievement.id());
        self.unlocked.write(AchievementUnlocked(achievement));
    }

    /// Change the career counts with `change` if play awards, then unlock
    /// every counted achievement the new counts reach.
    pub fn count(&mut self, change: impl FnOnce(&mut CareerCounters)) {
        if !self.live() {
            return;
        }
        let before = self.progress.career.clone();
        change(&mut self.progress.bypass_change_detection().career);
        if self.progress.career != before {
            self.progress.set_changed();
        }
        for achievement in self.progress.counters_met() {
            self.unlock(achievement);
        }
    }

    /// The record, to read.
    pub fn progress(&self) -> &AchievementProgress {
        &self.progress
    }
}

/// Post one amber notice line per unlock.
pub(crate) fn post_unlock_notices(
    mut unlocked: MessageReader<AchievementUnlocked>,
    mut notices: MessageWriter<HudNotice>,
) {
    for AchievementUnlocked(achievement) in unlocked.read() {
        notices.write(
            HudNotice::new(format!(
                "ACHIEVEMENT UNLOCKED: {}",
                achievement.title().to_uppercase()
            ))
            .job(),
        );
    }
}
