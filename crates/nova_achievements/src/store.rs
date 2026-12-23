//! The persisted achievement record: `achievements.ron` beside the settings
//! on native, `nova_protocol.achievements` in localStorage on the web.
//!
//! A file of its own and not part of a world save, because achievements are
//! the profile's: a deleted world keeps them, and so does a deleted
//! `settings.ron`. The same best-effort semantics as the training record: a
//! missing or corrupt store reads as "nothing unlocked yet", and a failed
//! write is logged, never fatal.

use std::path::PathBuf;

use bevy::prelude::*;
use nova_assets::{persist, storage::PlatformStorage};
use nova_gameplay::prelude::harness_env_active;
use serde::{Deserialize, Serialize};

use crate::progress::{AchievementProgress, CareerCounters};

/// The store key.
pub const KEY: &str = "achievements";

/// The persisted record: the unlocked ids and the career counts.
///
/// Ids, not [`AchievementType`](crate::catalog::AchievementType) values, so a
/// record a newer build wrote still loads here. Both fields carry a serde
/// default, so a record written before a field existed still loads.
#[derive(Serialize, Deserialize, Clone, Default, PartialEq, Eq, Debug)]
pub struct PersistedAchievements {
    /// Unlocked achievement ids, in id order.
    #[serde(default)]
    pub unlocked: Vec<String>,
    /// The career counts.
    #[serde(default)]
    pub career: CareerCounters,
}

impl PersistedAchievements {
    /// Snapshot a live record. Ordered, so a save with nothing new in it is
    /// byte-identical.
    pub fn from_progress(progress: &AchievementProgress) -> Self {
        Self {
            unlocked: progress.unlocked_ids().into_iter().collect(),
            career: progress.career.clone(),
        }
    }

    /// The live record this file describes.
    pub fn into_progress(self) -> AchievementProgress {
        AchievementProgress::seeded(self.unlocked, self.career)
    }
}

/// Where the record lands. `None` is the player's own profile: the platform
/// config directory (or `$NOVA_CONFIG_ROOT`) on native, the origin's
/// localStorage on the web. A test names a temp directory.
#[derive(Resource, Default, Clone, Debug, PartialEq, Eq)]
pub struct AchievementStoreRoot(pub Option<PathBuf>);

impl AchievementStoreRoot {
    /// The store this root names, or `None` when the platform offers none.
    pub fn store(&self) -> Option<PlatformStorage> {
        nova_assets::storage::platform_at(self.0.as_deref())
    }
}

/// The saved record, or `None` when nothing is saved yet or the store is
/// unreadable or corrupt.
pub fn load_achievements(root: &AchievementStoreRoot) -> Option<PersistedAchievements> {
    persist::load_from(&root.store()?, KEY)
}

/// Persist the record. Best-effort: a failure is logged, not returned.
pub fn save_achievements(root: &AchievementStoreRoot, record: &PersistedAchievements) {
    let Some(store) = root.store() else {
        warn!("persist[{KEY}]: no store available; the record will not persist");
        return;
    };
    persist::save_to(&store, KEY, record);
}

/// How far this app reaches into the achievement record, and whether it
/// awards at all.
///
/// A scripted run is INERT: it awards nothing, reads nothing and talks to no
/// platform, so a probe or a bench cannot unlock a Steam achievement or
/// write into the developer's profile.
#[derive(Resource, Clone, Copy, PartialEq, Eq, Debug)]
pub enum AchievementStoreAccess {
    /// No award, no read, no write. A scripted run.
    Inert,
    /// Award and load the record; never write it back.
    Read,
    /// Award, load the record and save it as it changes.
    ReadWrite,
}

impl AchievementStoreAccess {
    /// Whether gameplay awards achievements in this app.
    pub fn awards(self) -> bool {
        !matches!(self, Self::Inert)
    }

    /// Whether a change reaches the file.
    pub fn writes(self) -> bool {
        matches!(self, Self::ReadWrite)
    }

    /// READ for a human at the keyboard, INERT under a scripted run. A wasm
    /// build has no process environment, so it always reads.
    pub fn from_env() -> Self {
        if harness_env_active() {
            Self::Inert
        } else {
            Self::Read
        }
    }
}

/// Grant this app the write direction. An INERT store stays inert.
///
/// Called by the main menu's plugin: the shipped game is the app that keeps
/// the record.
///
/// # Panics
///
/// If no [`AchievementsPlugin`](crate::AchievementsPlugin) has been added.
pub fn allow_achievement_saves(app: &mut App) {
    let mut access = app.world_mut().resource_mut::<AchievementStoreAccess>();
    if *access == AchievementStoreAccess::Read {
        *access = AchievementStoreAccess::ReadWrite;
    }
}

/// Run condition on the write system.
pub(crate) fn the_store_writes(access: Res<AchievementStoreAccess>) -> bool {
    access.writes()
}

/// Load the record once at startup, over the empty default.
pub(crate) fn load_persisted_achievements(
    mut progress: ResMut<AchievementProgress>,
    root: Res<AchievementStoreRoot>,
) {
    let Some(saved) = load_achievements(&root) else {
        return;
    };
    *progress = saved.into_progress();
}

/// Write the record back whenever it changes.
pub(crate) fn persist_achievements_on_change(
    progress: Res<AchievementProgress>,
    root: Res<AchievementStoreRoot>,
) {
    save_achievements(&root, &PersistedAchievements::from_progress(&progress));
}
