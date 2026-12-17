//! The agreed refurbishment work shared by the world transaction and HUD.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;

use crate::prelude::ItemDesignId;

/// The saved work record and its quote.
pub mod prelude {
    pub use super::{
        RefurbishmentDock, RefurbishmentFit, RefurbishmentJob, RefurbishmentSectionType,
        REFURBISHMENT_SECONDS_PER_UNIT,
    };
}

/// The pending work of the player at a specific physical pair of ports.
/// The save keeps this record beside the normal player dock record.
#[derive(Component, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct RefurbishmentJob {
    /// Stable identities of the two hulls and their ports.
    pub dock: RefurbishmentDock,
    /// The work and parts accepted at the start. Completion debits these
    /// parts; a later quote for the same hull does not change them.
    pub fit: RefurbishmentFit,
    /// Game seconds of work accepted at the start. A later work rate does
    /// not change it.
    pub total: f64,
    /// Remaining game seconds, with no elapsed time while unloaded.
    pub remaining: f64,
}

impl RefurbishmentJob {
    /// Share of the accepted work complete, using the same remainder as Save/Load.
    pub fn progress(&self) -> f32 {
        (1.0 - self.remaining / self.total).clamp(0.0, 1.0) as f32
    }
}

/// A refurbishment dock by hull and section identity, never by display name.
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct RefurbishmentDock {
    /// Paying hull.
    pub payer: String,
    /// Hull that will receive title.
    pub target: String,
    /// Section ID of the payer's live dock port.
    pub payer_port: String,
    /// Section ID of the target's live dock port.
    pub target_port: String,
}

/// The exact section work and hold debit agreed when refurbishment starts.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct RefurbishmentFit {
    /// A missing section by design ID and a surviving section by design ID and plate count.
    pub work: BTreeMap<String, RefurbishmentSectionType>,
    /// The minimum fit selected, including sound systems with no replacement work.
    pub systems: BTreeSet<String>,
    /// The complete debit, without any credits.
    pub parts: BTreeMap<ItemDesignId, u32>,
}

/// The work a selected section needs.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum RefurbishmentSectionType {
    /// Rebuild the missing section at its authored socket for its item recipe.
    Replace,
    /// Fit this many plates on a surviving required system.
    Patch(u32),
}

/// Game seconds of work per required item unit.
pub const REFURBISHMENT_SECONDS_PER_UNIT: f64 = 3.0;

impl RefurbishmentFit {
    /// The item units the debit takes: the sum of every required count.
    pub fn units(&self) -> u32 {
        self.parts.values().sum()
    }

    /// Game seconds of new work for this fit at the current rate. A valid
    /// plan always debits at least one unit. Running work keeps
    /// [`RefurbishmentJob::total`].
    pub fn seconds(&self) -> f64 {
        REFURBISHMENT_SECONDS_PER_UNIT * f64::from(self.units())
    }
}
