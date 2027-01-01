//! The keybind ribbon for the current scenario beat.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_hud::prelude::RibbonKeys;

use crate::world::NovaEventWorld;

/// Set the exact list of keys to show in the ribbon. An empty list hides it.
#[derive(Clone, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SetRibbonKeysActionConfig {
    /// Keys from the same vocabulary as the scenario's starting list.
    pub keys: Vec<String>,
}

impl EventAction<NovaEventWorld> for SetRibbonKeysActionConfig {
    fn action(&self, world: &mut NovaEventWorld, _: &GameEventInfo) {
        let keys = self.keys.clone();
        debug!("SetRibbonKeys: {keys:?}");
        world.push_command(move |commands| {
            commands.insert_resource(RibbonKeys(Some(keys)));
        });
    }
}
