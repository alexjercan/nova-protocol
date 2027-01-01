//! Which tabs and views the TAB interface shows in a run.
//!
//! The scenario's world type sets them: a generated world shows every
//! feature, and a void world shows the list it authors
//! (`ScenarioWorldType` in `nova_scenario`). The scenario loader inserts
//! [`InterfaceFeatures`] at load and removes it at unload. The interface, the
//! flight hints and the HUD read it here, below all three, because
//! `nova_scenario` depends on the HUD and the ship crate.

use bevy::prelude::*;

/// Glob-import surface: `use nova_gameplay::interface_features::prelude::*`.
pub mod prelude {
    pub use super::{InterfaceFeatureType, InterfaceFeatures};
}

/// One tab or view of the TAB interface. Closed: each id names a part the
/// interface draws, and a link or a hint reads the id of the part it opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum InterfaceFeatureType {
    /// The Map tab, Local view.
    Map,
    /// The Map's Sectors view: the chart of a streamed world.
    Sectors,
    /// The Hull tab, Sections view: repair, rebind, and rebuild of a lost
    /// section in its own slot.
    Hull,
    /// The Hull tab's Catalogue view: a different section, or a free slot.
    Refit,
    /// The Inventory tab: the item lists and their detail.
    Inventory,
    /// The Inventory's work on a docked wreck: Strip and Refurbish. Without
    /// it the wreck's cargo is still there to take.
    Strip,
    /// The Inventory's Craft list and Craft panel.
    Craft,
    /// The Jobs tab.
    Jobs,
    /// The Ships tab.
    Ships,
    /// The Stations tab.
    Stations,
    /// The Production tab.
    Production,
    /// The Research tab.
    Research,
    /// The Factions tab.
    Factions,
    /// The Comms tab: every line said to the player in the run.
    Comms,
}

impl InterfaceFeatureType {
    /// Every feature, in the order the interface lays them out.
    pub const ALL: [Self; 14] = [
        Self::Map,
        Self::Sectors,
        Self::Hull,
        Self::Refit,
        Self::Inventory,
        Self::Strip,
        Self::Craft,
        Self::Jobs,
        Self::Ships,
        Self::Stations,
        Self::Production,
        Self::Research,
        Self::Factions,
        Self::Comms,
    ];

    /// Every feature a void world may list. Refit needs only a station that
    /// the scenario spawns. The others read sectors, owned stations, jobs or
    /// civilizations, which only a generated world has.
    pub const VOID_WORLD: [Self; 7] = [
        Self::Map,
        Self::Hull,
        Self::Refit,
        Self::Inventory,
        Self::Strip,
        Self::Craft,
        Self::Comms,
    ];

    /// The id as content writes it: `Map`, `Sectors`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Map => "Map",
            Self::Sectors => "Sectors",
            Self::Hull => "Hull",
            Self::Refit => "Refit",
            Self::Inventory => "Inventory",
            Self::Strip => "Strip",
            Self::Craft => "Craft",
            Self::Jobs => "Jobs",
            Self::Ships => "Ships",
            Self::Stations => "Stations",
            Self::Production => "Production",
            Self::Research => "Research",
            Self::Factions => "Factions",
            Self::Comms => "Comms",
        }
    }

    /// The tab a feature sits in: the Sectors view in Map, the Refit view in
    /// Hull, Strip and the Craft list in Inventory. `None` for a tab.
    pub fn tab(self) -> Option<Self> {
        match self {
            Self::Sectors => Some(Self::Map),
            Self::Refit => Some(Self::Hull),
            Self::Strip | Self::Craft => Some(Self::Inventory),
            Self::Map
            | Self::Hull
            | Self::Inventory
            | Self::Jobs
            | Self::Ships
            | Self::Stations
            | Self::Production
            | Self::Research
            | Self::Factions
            | Self::Comms => None,
        }
    }

    /// Whether only a generated world can show the feature.
    pub fn needs_generated_world(self) -> bool {
        !Self::VOID_WORLD.contains(&self)
    }

    fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// The features the running scenario shows. Present from the scenario load
/// to its unload. Absent means no scenario runs: the interface does not open.
/// An empty set is a scenario that lists none.
#[derive(Resource, Clone, Copy, Debug, PartialEq, Eq)]
pub struct InterfaceFeatures(u16);

impl InterfaceFeatures {
    /// Every feature, as the open world lists them.
    pub fn every() -> Self {
        Self::from_list(&InterfaceFeatureType::ALL)
    }

    /// The features of `list`, in any order.
    pub fn from_list(list: &[InterfaceFeatureType]) -> Self {
        Self(list.iter().fold(0, |bits, feature| bits | feature.bit()))
    }

    /// Whether the run shows `feature`.
    pub fn shows(self, feature: InterfaceFeatureType) -> bool {
        self.0 & feature.bit() != 0
    }

    /// Whether the run shows no feature: the interface does not open.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Whether `features` shows `feature`. Absent features show none.
    pub fn shown(features: Option<&Self>, feature: InterfaceFeatureType) -> bool {
        features.is_some_and(|features| features.shows(feature))
    }
}
