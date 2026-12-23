//! A platform mirror of the record: Steam, in a build with the `steam`
//! feature.
//!
//! The local record is the source of truth and is always written first. A
//! platform only mirrors it:
//!
//! - at startup, after the local load, the two sets are unioned both ways: a
//!   platform unlock the record lacks joins it with no notice (it was earned
//!   and shown before), and a local unlock the platform lacks is pushed;
//! - in play, each [`AchievementUnlocked`] is pushed once. The message is
//!   written only on a locked -> unlocked change, so a repeat trigger never
//!   reaches the platform.
//!
//! A platform that is unavailable at startup (no client, offline, no app id)
//! installs no mirror and the game runs on the local record alone; the next
//! startup with the platform reachable pushes what was earned meanwhile.

use bevy::prelude::*;

use crate::{award::AchievementUnlocked, catalog::AchievementType, progress::AchievementProgress};

/// A platform's achievement store.
pub trait RemoteAchievements: Send + Sync + 'static {
    /// Whether the platform holds `id` as achieved; `None` when it cannot say
    /// (an id it does not define, a stats read that failed).
    fn is_achieved(&self, id: &str) -> Option<bool>;

    /// Mark `id` achieved. Returns whether the platform took it.
    fn achieve(&self, id: &str) -> bool;

    /// Send what [`Self::achieve`] marked, once per frame that marked any.
    fn commit(&self);

    /// Run the platform's pending callbacks. Called every frame.
    fn pump(&self) {}
}

/// The installed platform mirror. Absent in a build or a run with none.
#[derive(Resource)]
pub struct AchievementRemote(pub Box<dyn RemoteAchievements>);

/// Union the record with the platform's, both ways, once after the local
/// load. Pulled unlocks write no [`AchievementUnlocked`], so they post no
/// notice and are not pushed back.
pub(crate) fn sync_remote_on_startup(
    remote: Option<Res<AchievementRemote>>,
    mut progress: ResMut<AchievementProgress>,
) {
    let Some(remote) = remote else {
        return;
    };
    let mut pulled = 0;
    let mut pushed = 0;
    for achievement in AchievementType::ALL {
        let local = progress.is_unlocked(achievement);
        match remote.0.is_achieved(achievement.id()) {
            Some(true) if !local => {
                progress.unlock(achievement);
                pulled += 1;
            }
            Some(false) if local => {
                if remote.0.achieve(achievement.id()) {
                    pushed += 1;
                }
            }
            Some(_) => {}
            None => warn!(
                "achievements: the platform does not define '{}'",
                achievement.id()
            ),
        }
    }
    if pushed > 0 {
        remote.0.commit();
    }
    info!("achievements: platform sync pulled {pulled}, pushed {pushed}");
}

/// Push each unlock of this frame to the platform.
pub(crate) fn push_unlocks_to_remote(
    remote: Option<Res<AchievementRemote>>,
    mut unlocked: MessageReader<AchievementUnlocked>,
) {
    let Some(remote) = remote else {
        unlocked.clear();
        return;
    };
    let mut pushed = false;
    for AchievementUnlocked(achievement) in unlocked.read() {
        if remote.0.achieve(achievement.id()) {
            pushed = true;
        } else {
            warn!(
                "achievements: the platform refused '{}'; the next startup retries",
                achievement.id()
            );
        }
    }
    if pushed {
        remote.0.commit();
    }
}

/// Run the platform's callbacks.
pub(crate) fn pump_remote(remote: Option<Res<AchievementRemote>>) {
    if let Some(remote) = remote {
        remote.0.pump();
    }
}
