//! The shape a start role's icon is drawn as.
//!
//! A start role is content (`StartRole` in `nova_scenario`) and the masks are
//! drawn by the interface, which cannot depend on the scenario crate; the
//! enum lives here so both consumers can share the same visual identity.

use bevy::prelude::*;

/// Glob-import surface: `use nova_gameplay::role_icon::prelude::*`.
pub mod prelude {
    pub use super::RoleIconType;
}

/// The shapes a role's icon may be. Closed: the interface draws each one, so
/// a mod role picks a shape and cannot add one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RoleIconType {
    /// A drill bit.
    Drill,
    /// A three-pronged grabber.
    Claw,
    /// A ribbed freight container.
    Container,
    /// A bounty star.
    Star,
    /// A shield with a rank chevron.
    Shield,
    /// Two crossed blades.
    Blades,
}

impl RoleIconType {
    /// Every shape, in authoring order.
    pub const ALL: [Self; 6] = [
        Self::Drill,
        Self::Claw,
        Self::Container,
        Self::Star,
        Self::Shield,
        Self::Blades,
    ];

    /// The `.nova` keyword of the shape (`icon = drill`).
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Drill => "drill",
            Self::Claw => "claw",
            Self::Container => "container",
            Self::Star => "star",
            Self::Shield => "shield",
            Self::Blades => "blades",
        }
    }

    /// The shape a `.nova` keyword names.
    pub fn from_keyword(keyword: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|icon| icon.keyword() == keyword)
    }
}
