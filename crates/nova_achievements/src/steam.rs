//! The Steam mirror, in a native build with the `steam` feature.
//!
//! The Steam client must run and the app id must resolve (launched by Steam,
//! or a `steam_appid.txt` beside the working directory). When it does not,
//! [`install_steam_remote`] logs why and installs nothing: the game runs on
//! the local record.

use bevy::prelude::*;
use steamworks::Client;

use crate::remote::{AchievementRemote, RemoteAchievements};

/// Steam's user stats, through one client.
struct SteamRemote {
    client: Client,
}

impl RemoteAchievements for SteamRemote {
    fn is_achieved(&self, id: &str) -> Option<bool> {
        self.client.user_stats().achievement(id).get().ok()
    }

    fn achieve(&self, id: &str) -> bool {
        self.client.user_stats().achievement(id).set().is_ok()
    }

    fn commit(&self) {
        if self.client.user_stats().store_stats().is_err() {
            warn!("achievements: Steam refused to store stats; the next startup retries");
        }
    }

    fn pump(&self) {
        self.client.run_callbacks();
    }
}

/// Start the Steam client and install it as the mirror, or log why not.
pub(crate) fn install_steam_remote(mut commands: Commands) {
    match Client::init() {
        Ok(client) => {
            info!("achievements: Steam mirror on");
            commands.insert_resource(AchievementRemote(Box::new(SteamRemote { client })));
        }
        Err(error) => {
            info!("achievements: Steam unavailable ({error}); local record only");
        }
    }
}
