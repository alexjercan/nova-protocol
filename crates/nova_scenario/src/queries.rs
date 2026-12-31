//! Typed read-only scenario queries and continuously sampled watches.

/// Glob-import surface for scenario query authoring types.
pub mod prelude {
    pub use super::{
        EntityProperty, EntityQuery, EntityQueryFilter, QueryConfig, ScenarioProperty,
        ScenarioQuery, WatchConfig,
    };
}

use nova_gameplay::prelude::ItemDesignId;

/// A typed read-only query supported by scenario expressions and watches.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum QueryConfig {
    /// Read a property of the running scenario.
    Scenario(ScenarioQuery),
    /// Read a property from exactly one matching entity.
    Entity(EntityQuery),
}

/// A query against the running scenario itself.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ScenarioQuery {
    /// The scenario property to return.
    pub property: ScenarioProperty,
}

/// Properties available on the running scenario.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ScenarioProperty {
    /// Live, unpaused seconds since this scenario started.
    Elapsed,
    /// The slug of the generated-world sector the player stands in, as text
    /// (`sector_0_0_0`, `n` for a minus sign). Unavailable on a `Void` world,
    /// which has no sectors; the lint refuses the read there.
    Sector,
    /// How the player looks out of the ship, as text: `normal`, `free_look`
    /// while Free Look is held, `combat` while the combat stance is held.
    View,
    /// Whether a message is on screen or still to come. A step that waits for
    /// false starts when the player has read what was said, or passed it.
    Talking,
}

/// A strict single-entity query.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EntityQuery {
    /// The selector that must match exactly one entity.
    pub filter: EntityQueryFilter,
    /// The entity property to return.
    pub property: EntityProperty,
}

/// Filters supported by a strict single-entity query.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EntityQueryFilter {
    /// Exact authored entity id.
    pub id: String,
}

/// Properties available on a single entity.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum EntityProperty {
    /// Magnitude of the entity's linear velocity, in meters per second.
    Speed,
    /// The credits a ship or a station holds.
    Credits,
    /// How many units of one item the hold of a ship or a station carries;
    /// zero for an item the hold lacks.
    Items(ItemDesignId),
    /// How far a ship leans over: the angle in degrees between its own right
    /// axis (local +X) and the world's horizontal plane (XZ), from 0 to 90.
    /// Zero is wings level, the right way up or upside down; 90 is a ship on
    /// its side. A turn in pitch and yaw can change it too.
    Bank,
    /// How fast the entity turns, in degrees per second about any axis.
    Spin,
    /// The structure a ship or a station has left, in percent of the
    /// structure it had at its best. A section lost for good stays lost here.
    Hull,
    /// How many torpedoes in flight are aimed at a ship or a station. One that
    /// is shot down, hits or burns out no longer counts.
    IncomingTorpedoes,
    /// How far the AI ships with a detection time have detected a ship or a
    /// station, in percent: the highest share any of them holds, as the
    /// bar over an enemy on the HUD shows it. 100 is detected; it stays above
    /// 0 while a ship that detected this one still searches for it.
    Detection,
}

/// A query sampled each live update and published under a variable name.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct WatchConfig {
    /// Read-only variable name receiving the sampled value.
    pub variable: String,
    /// Typed query sampled for this watch.
    pub query: QueryConfig,
}
