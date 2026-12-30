//! Static content lint: the identifier-level checks no load or publish gate
//! can make, because these references resolve at SPAWN time (a scenario naming
//! a section prototype that does not exist loads green and ships a
//! half-spawning ship).
//!
//! Pure functions over parsed config - no assets, no ECS - so one core serves
//! every consumer: the `content` author CLI's `lint` subcommand (nova_assets
//! bin), the CI gate test, and the runtime merge sweep.
//!
//! Static approximations, documented: a reference matching a `ScatterObjects`
//! id prefix counts as satisfiable (the actual `<prefix><n>` ids exist only at
//! runtime); variable set/use is checked scenario-wide, not in firing order.

use std::collections::HashMap;

use nova_gameplay::{nova_lang::compile::CompiledWorld, prelude::GameResearchTree};
use nova_ship::prelude::{GameSections, SectionConfig};

use crate::prelude::*;

#[cfg(test)]
mod fixtures;
mod interface;
mod keys;
mod scenario;
mod ship;
mod start_role;
mod station;

pub use keys::is_message_key;
pub use scenario::{lint_campaign, lint_scenario, lint_scenario_for_launch, lint_scenario_music};
pub use ship::{
    lint_section_config, lint_section_recipe, lint_section_requirements, lint_ship_design_config,
    lint_ship_design_for_launch, lint_strip_keep, section_craft_sites, HullAdmissionType,
};
pub use start_role::lint_start_role;
pub use station::{lint_station_design, lint_station_spawn};

/// Glob-import surface: `use nova_scenario::lint::prelude::*` brings the
/// content-lint entry points and result types into scope.
pub mod prelude {
    pub use super::{
        lint_campaign, lint_scenario, lint_scenario_for_launch, lint_scenario_music,
        lint_section_config, lint_section_recipe, lint_section_requirements,
        lint_ship_design_config, lint_ship_design_for_launch, lint_start_role, lint_station_design,
        lint_station_spawn, lint_strip_keep, section_craft_sites, HullAdmissionType,
        KnownAsteroidDesigns, KnownSections, KnownShipDesigns, KnownStationDesigns, LintIssue,
        LintSeverity,
    };
}

/// Last-wins section-prototype view used by scenario lint: the whole resolved
/// config for each visible id, in the shape
/// [`resolve_ship_design`](crate::objects::ship_design::prelude::resolve_ship_design)
/// takes - so the lint resolves a design exactly the way the spawn does and
/// the two can never disagree about what a patch did.
#[derive(Clone, Debug, Default)]
pub struct KnownSections {
    catalog: GameSections,
    index: HashMap<String, usize>,
}

impl KnownSections {
    /// Resolve full section configs in iterator order; later duplicate IDs
    /// replace earlier ones.
    pub fn from_configs<'a>(configs: impl IntoIterator<Item = &'a SectionConfig>) -> Self {
        let mut known = Self::default();
        for config in configs {
            match known.index.get(&config.base.id) {
                Some(&at) => known.catalog.0[at] = config.clone(),
                None => {
                    known
                        .index
                        .insert(config.base.id.clone(), known.catalog.0.len());
                    known.catalog.0.push(config.clone());
                }
            }
        }
        known
    }

    /// Look up one resolved prototype by content ID.
    pub fn get(&self, id: &str) -> Option<&SectionConfig> {
        self.index.get(id).map(|&at| &self.catalog.0[at])
    }

    /// Whether one prototype ID resolves in this catalog.
    pub fn contains(&self, id: &str) -> bool {
        self.index.contains_key(id)
    }

    /// The same prototypes as the catalog resource the resolver reads.
    pub fn catalog(&self) -> &GameSections {
        &self.catalog
    }
}

/// Whether `id` is a `.nova` local name: a letter or `_`, then letters,
/// digits or `_`. A goal step id and a scenario handler's `once` id are
/// local names, unique in their goal or scenario.
pub(crate) fn is_local_id(id: &str) -> bool {
    let mut chars = id.chars();
    chars
        .next()
        .is_some_and(|first| first.is_ascii_alphabetic() || first == '_')
        && chars.all(|rest| rest.is_ascii_alphanumeric() || rest == '_')
}

/// The `.nova` asteroids a scenario's rocks may name, each with the kind it
/// shades as.
#[derive(Clone, Debug, Default)]
pub struct KnownAsteroidDesigns {
    entries: HashMap<AsteroidDesignId, AsteroidKindId>,
}

impl KnownAsteroidDesigns {
    /// Every `.nova` asteroid `world` declares.
    pub fn from_world(world: &CompiledWorld) -> Self {
        Self::new(
            world
                .asteroids
                .values()
                .map(|asteroid| (asteroid.id.as_str().into(), asteroid.kind.as_str().into())),
        )
    }

    /// The given `(design, kind)` pairs; a later duplicate design replaces an
    /// earlier one.
    pub fn new(entries: impl IntoIterator<Item = (AsteroidDesignId, AsteroidKindId)>) -> Self {
        Self {
            entries: entries.into_iter().collect(),
        }
    }

    /// The kind `design` shades as, or `None` if no `.nova` asteroid
    /// declares it.
    pub fn kind(&self, design: &AsteroidDesignId) -> Option<&AsteroidKindId> {
        self.entries.get(design)
    }

    /// Whether no `.nova` asteroid is known.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The manifest's asteroid pool and default checked against these designs.
    ///
    /// # Errors
    ///
    /// Every fault [`RockDesigns::checked`] reports.
    pub fn rock_designs(
        &self,
        ids: &nova_mod_format::RockDesignIds,
    ) -> Result<RockDesigns, Vec<String>> {
        RockDesigns::checked(ids, |design| self.kind(design).map(AsteroidKindId::as_str))
    }
}

/// Last-wins design view used by scenario lint: the design each visible id
/// resolves to, so a spawn's `Prototype` reference and its per-section patches
/// can both be checked against a real section list.
#[derive(Clone, Debug, Default)]
pub struct KnownShipDesigns {
    entries: HashMap<ShipDesignId, ShipDesign>,
}

impl KnownShipDesigns {
    /// Resolve full design prototypes in iterator order; later duplicate ids
    /// replace earlier ones.
    pub fn from_configs<'a>(configs: impl IntoIterator<Item = &'a ShipDesignPrototype>) -> Self {
        let mut entries = HashMap::new();
        for config in configs {
            entries.insert(config.id.clone(), config.design.clone());
        }
        Self { entries }
    }

    /// The design one id resolves to, or `None` if nothing authored it.
    pub fn get(&self, id: &ShipDesignId) -> Option<&ShipDesign> {
        self.entries.get(id)
    }
}

/// Last-wins station-design view for scenario lint: what each visible station
/// id resolves to, so a `Station` spawn's design reference can be checked,
/// and the merged research tree an inline design's research set is judged
/// against.
#[derive(Clone, Debug, Default)]
pub struct KnownStationDesigns {
    entries: HashMap<StationDesignId, StationDesign>,
    research: GameResearchTree,
}

impl KnownStationDesigns {
    /// Resolve full station designs in iterator order; later duplicate ids
    /// replace earlier ones. `research` is the merged tree the same
    /// content loads.
    pub fn from_configs<'a>(
        configs: impl IntoIterator<Item = &'a StationDesignPrototype>,
        research: &GameResearchTree,
    ) -> Self {
        let mut entries = HashMap::new();
        for config in configs {
            entries.insert(config.id.clone(), config.design.clone());
        }
        Self {
            entries,
            research: research.clone(),
        }
    }

    /// The merged research tree a station's research set is judged against.
    pub fn research(&self) -> &GameResearchTree {
        &self.research
    }

    /// The design one id resolves to, or `None` if nothing authored it.
    pub fn get(&self, id: &StationDesignId) -> Option<&StationDesign> {
        self.entries.get(id)
    }

    /// The design `source` spawns: the catalog design it names, or its
    /// inline design. `None` when it names an id nothing authored.
    pub fn resolve<'a>(&'a self, source: &'a StationDesignSource) -> Option<&'a StationDesign> {
        match source {
            StationDesignSource::Prototype(id) => self.get(id),
            StationDesignSource::Inline(design) => Some(design),
        }
    }
}

/// How bad a finding is: `Error` fails gates (the content WILL misbehave),
/// `Warn` is reported but does not fail (almost certainly an authoring bug,
/// but the scenario still runs - e.g. a fails-closed unset variable).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LintSeverity {
    /// Fails gates: the content will misbehave at runtime.
    Error,
    /// Reported but non-fatal: almost certainly an authoring bug, but the
    /// scenario still runs.
    Warn,
}

/// One finding, human-readable and self-contained ("scenario 'x': unknown
/// section prototype 'y'").
#[derive(Clone, Debug)]
pub struct LintIssue {
    /// How bad the finding is.
    pub severity: LintSeverity,
    /// The scenario the finding is about.
    pub scenario: ScenarioId,
    /// The human-readable, self-contained description of the finding.
    pub message: String,
}

impl LintIssue {
    /// An [`LintSeverity::Error`] finding about `scenario`.
    pub fn error(scenario: &str, message: String) -> Self {
        Self {
            severity: LintSeverity::Error,
            scenario: scenario.to_string(),
            message,
        }
    }

    /// A [`LintSeverity::Warn`] finding about `scenario`.
    pub fn warn(scenario: &str, message: String) -> Self {
        Self {
            severity: LintSeverity::Warn,
            scenario: scenario.to_string(),
            message,
        }
    }
}
