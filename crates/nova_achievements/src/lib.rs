//! `nova_achievements` awards the player's achievements and keeps them across
//! every save.
//!
//! - [`catalog`]: the closed set of achievements, their stable ids and words.
//! - [`progress`]: the record, [`AchievementProgress`]: what is unlocked and
//!   the career counts the counted achievements wait on.
//! - [`store`]: `achievements.ron` (native) or localStorage (web), and the
//!   access policy that keeps scripted runs inert.
//! - [`award`]: the one door an unlock goes through ([`Achievements`]), the
//!   [`AchievementUnlocked`] message and the HUD notice it posts.
//! - [`triggers`]: what earns each achievement.
//! - [`remote`]: a platform mirror of the record; Steam in a native build
//!   with the `steam` feature. A build without it links no Steam code.
//!
//! The record is local first: an unlock is written to it before any platform
//! hears of it, so an offline or Steam-less session keeps what it earned.
#![warn(missing_docs)]

use bevy::prelude::*;
use nova_gameplay::prelude::GameStates;
use nova_hud::prelude::HudNotice;

pub mod award;
pub mod catalog;
pub mod progress;
pub mod remote;
#[cfg(all(feature = "steam", not(target_arch = "wasm32")))]
mod steam;
pub mod store;
pub mod triggers;

/// Glob-import surface: `use nova_achievements::prelude::*`.
pub mod prelude {
    pub use super::{
        award::{AchievementUnlocked, Achievements},
        catalog::{AchievementGlyphType, AchievementType, CareerCounterType},
        progress::{AchievementProgress, CareerCounters},
        remote::{AchievementRemote, RemoteAchievements},
        store::{
            allow_achievement_saves, load_achievements, save_achievements, AchievementStoreAccess,
            AchievementStoreRoot, PersistedAchievements,
        },
        triggers::PlayedFromScenarioMenu,
        AchievementsPlugin, AchievementsSystems,
    };
}

use award::{post_unlock_notices, AchievementUnlocked};
use progress::AchievementProgress;
use remote::{pump_remote, push_unlocks_to_remote, sync_remote_on_startup};
use store::{
    load_persisted_achievements, persist_achievements_on_change, the_store_writes,
    AchievementStoreAccess, AchievementStoreRoot,
};
use triggers::{
    forget_run, on_control_taken, on_dock_clamped, on_game_event, on_hull_stripped_whole,
    on_items_transferred, on_player_kill, read_charter, read_consumables_used, read_rescues,
    read_research, read_scenario_menu_plays, read_station_ledgers, read_training_victory,
    PlayedFromScenarioMenu, RunMemory,
};

/// The achievement systems in `Update`: the triggers, then the notice and the
/// platform push, then the save. Runs after the gameplay that raises the
/// signals it reads; nothing orders against it.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub enum AchievementsSystems {
    /// The readers that unlock.
    Award,
    /// The notice, the platform push and the save.
    Publish,
}

/// Owns [`AchievementProgress`], its store, its triggers and its platform
/// mirror.
pub struct AchievementsPlugin {
    /// How far this app reaches; see [`AchievementStoreAccess`].
    pub access: AchievementStoreAccess,
}

impl Default for AchievementsPlugin {
    fn default() -> Self {
        Self {
            access: AchievementStoreAccess::from_env(),
        }
    }
}

impl Plugin for AchievementsPlugin {
    fn build(&self, app: &mut App) {
        app.init_resource::<AchievementProgress>();
        app.init_resource::<RunMemory>();
        app.init_resource::<AchievementStoreRoot>();
        app.insert_resource(self.access);
        app.add_message::<AchievementUnlocked>();
        app.add_message::<PlayedFromScenarioMenu>();
        app.add_message::<HudNotice>();
        app.add_message::<nova_ship::prelude::ConsumableUsed>();
        app.add_message::<nova_ship::prelude::RescueCallEnded>();
        app.configure_sets(
            Update,
            (AchievementsSystems::Award, AchievementsSystems::Publish).chain(),
        );

        app.add_observer(on_game_event);
        app.add_observer(on_player_kill);
        app.add_observer(on_dock_clamped);
        app.add_observer(on_items_transferred);
        app.add_observer(on_hull_stripped_whole);
        app.add_observer(on_control_taken);
        app.add_systems(
            Update,
            (
                read_consumables_used,
                read_rescues,
                read_scenario_menu_plays,
                read_training_victory,
                read_research.run_if(resource_exists::<nova_gameplay::prelude::PlayerResearch>),
                read_station_ledgers
                    .run_if(resource_exists::<nova_world_base::prelude::StationLedgers>),
                read_charter
                    .run_if(resource_exists::<nova_gameplay::prelude::GoalRecord>)
                    .run_if(resource_exists::<nova_gameplay::prelude::GoalProgress>),
            )
                .in_set(AchievementsSystems::Award),
        );
        app.add_systems(OnExit(GameStates::Playing), forget_run);
        app.add_systems(
            Update,
            (post_unlock_notices, push_unlocks_to_remote, pump_remote)
                .in_set(AchievementsSystems::Publish),
        );

        if !self.access.awards() {
            return;
        }
        app.add_systems(
            Startup,
            (load_persisted_achievements, sync_remote_on_startup).chain(),
        );
        #[cfg(all(feature = "steam", not(target_arch = "wasm32")))]
        app.add_systems(
            Startup,
            steam::install_steam_remote.before(load_persisted_achievements),
        );
        app.add_systems(
            Update,
            persist_achievements_on_change
                .in_set(AchievementsSystems::Publish)
                .run_if(the_store_writes)
                .run_if(resource_changed::<AchievementProgress>)
                // The record coming into existence and the startup load are
                // not changes to keep: a boot that earned nothing writes no
                // file.
                .run_if(not(resource_added::<AchievementProgress>)),
        );
    }
}

#[cfg(test)]
mod tests;
