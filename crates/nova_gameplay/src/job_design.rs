//! Authored job identities, eligibility, and reward formulas.

use std::collections::BTreeMap;

use bevy::prelude::*;
pub use nova_lang::ast::JobKind;
use nova_lang::{
    ast::{CallArgValue, Expr, IntRange},
    expr::{eval_expr, EvalError},
};

use crate::prelude::{GameItems, ItemCategoryType, ItemDesign, ItemDesignId, JobHullFit};

pub(crate) mod prelude {
    pub use super::{GameJobDesigns, JobDesign, JobDesignId, JobKind};
}

/// The authored definition behind a job offer or milestone.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct JobDesignId(pub String);

impl JobDesignId {
    /// The authored slash ID.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for JobDesignId {
    fn from(id: &str) -> Self {
        Self(id.to_owned())
    }
}

impl std::fmt::Display for JobDesignId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// One station offer template or charter milestone.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct JobDesign {
    /// The stable authored ID written into the save.
    pub id: JobDesignId,
    /// The display name, including in a charter step.
    pub name: String,
    /// The work or milestone this definition represents.
    pub kind: JobKind,
    /// Relative board draw weight. Zero excludes it from board draws.
    pub weight: u32,
    /// The condition on the player hull. Absence means any hull.
    pub player_filter: Option<CallArgValue>,
    /// Allowed requested items. An empty list leaves the item pool open.
    pub items: Vec<ItemDesignId>,
    /// Restrict a delivery to this item category, when specified.
    pub item_category: Option<ItemCategoryType>,
    /// An authored quantity range, or the kind's normal quantity roll.
    pub qty: Option<IntRange>,
    /// Allowed bounty target ship blueprints. An empty list leaves target selection open.
    pub targets: Vec<String>,
    /// Formula that pays on hand-in.
    pub reward_cr: Expr,
}

impl JobDesign {
    pub(crate) fn matches_player(&self, player: JobHullFit) -> bool {
        match &self.player_filter {
            None => true,
            Some(CallArgValue::Ident(name)) if name == "any" => true,
            Some(CallArgValue::Ident(name)) if name == "armed" => player.has_weapon,
            Some(CallArgValue::Call(call)) if call.name == "has_section" => {
                match call.arg("section", 0) {
                    Some(CallArgValue::Ident(section)) if section == "cargo_intake" => {
                        player.has_cargo_intake
                    }
                    Some(CallArgValue::Ident(section)) if section == "docking_port" => {
                        player.has_clamp
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    pub(crate) fn matches_item(&self, item: &ItemDesign) -> bool {
        (self.items.is_empty() || self.items.contains(&item.id))
            && self
                .item_category
                .is_none_or(|category| category == item.category)
    }

    pub(crate) fn quantity(&self, roll: u32, natural: u32) -> u32 {
        self.qty.map_or(natural, |range| {
            let count = range.min + u64::from(roll) % (range.max - range.min + 1);
            u32::try_from(count).expect("job quantity range was validated")
        })
    }

    /// Return the catalog faults that prevent a player from using this definition.
    pub fn faults(&self, items: &GameItems) -> Vec<String> {
        let mut faults = Vec::new();
        if self.kind.is_milestone() && self.weight != 0 {
            faults.push(format!("milestone job '{}' must have weight 0", self.id));
        }
        if self
            .qty
            .is_some_and(|qty| qty.min == 0 || qty.max < qty.min || qty.max > u64::from(u32::MAX))
        {
            faults.push(format!(
                "job '{}' has an invalid positive quantity range",
                self.id
            ));
        }
        let mut variables = Vec::new();
        nova_lang::expr::collect_vars(&self.reward_cr, &mut variables);
        for var in variables {
            if ![
                "qty",
                "item_ask_cr",
                "count",
                "distance_m",
                "threat",
                "target_sections",
                "cargo_cr",
                "raiders",
                "owned_stations",
                "hulls_taken",
            ]
            .contains(&var.as_str())
            {
                faults.push(format!(
                    "job '{}' uses unknown reward variable '{var}'",
                    self.id
                ));
            }
        }
        let valid_filter = match &self.player_filter {
            None => true,
            Some(CallArgValue::Ident(name)) => matches!(name.as_str(), "any" | "armed"),
            Some(CallArgValue::Call(call))
                if call.name == "has_section" && call.args.len() == 1 =>
            {
                matches!(call.arg("section", 0), Some(CallArgValue::Ident(name)) if matches!(name.as_str(), "cargo_intake" | "docking_port"))
            }
            _ => false,
        };
        if !valid_filter {
            faults.push(format!(
                "job '{}' has an unsupported player_filter",
                self.id
            ));
        }
        for item in &self.items {
            if items.get(item).is_none() {
                faults.push(format!("job '{}' names unknown item '{item}'", self.id));
            }
        }
        faults
    }

    /// Evaluate a reward using facts at the call site, rounded to positive credits.
    pub fn reward(&self, facts: &BTreeMap<&str, f64>) -> Result<u32, EvalError> {
        Ok(eval_expr(&self.reward_cr, facts)?
            .round()
            .clamp(1.0, f64::from(u32::MAX)) as u32)
    }
}

/// Merged authored definitions, ordered by ID for deterministic board draws.
#[derive(Clone, Debug, Default, Resource)]
pub struct GameJobDesigns(pub BTreeMap<JobDesignId, JobDesign>);

impl GameJobDesigns {
    /// Look up the exact definition, without a fallback by kind.
    pub fn get(&self, id: &JobDesignId) -> Option<&JobDesign> {
        self.0.get(id)
    }
}
