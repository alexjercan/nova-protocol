//! The base game's authored content inventory.
//!
//! The base game is a built-in mod. This domain owns its scenarios, the
//! campaign that groups chapter scenarios, items, recipes, consumables,
//! research nodes, encounters, music tracks, start roles, the
//! price table, cargo tables,
//! section prototypes,
//! semantic craft assemblies, and path-based asset refs. Generic authoring
//! helpers, lint, and serialization tooling stay outside it.

use nova_gameplay::prelude::{
    CargoDesign, ConsumableDesign, EncounterDesign, ItemDesign, RecipeDesign, ResearchNodeDesign,
};
use nova_scenario::prelude::{
    CampaignConfig, MusicTrackDesign, ScenarioConfig, ShipDesignPrototype, StartRole,
};
use nova_ship::prelude::{FactionPaletteConfig, SectionConfig, ShipStyleConfig};
use nova_training::prelude::Lesson;

pub(crate) mod assets;
pub(crate) mod asteroids;
pub(crate) mod campaigns;
pub(crate) mod cargo;
pub(crate) mod consumables;
pub(crate) mod encounters;
pub(crate) mod events;
pub(crate) mod items;
pub(crate) mod jobs;
pub(crate) mod lessons;
pub(crate) mod music;
pub(crate) mod palettes;
pub(crate) mod recipes;
pub(crate) mod research;
pub(crate) mod scenarios;
pub(crate) mod sections;
pub(crate) mod ships;
pub(crate) mod start_roles;
pub(crate) mod stations;
pub(crate) mod styles;

use assets::BaseContentAssets;

/// The name of the base id `id` without its `base/` namespace.
///
/// Base content files and scenario object ids derived from a base id keep
/// this local name, so the namespace does not reach them. Panics on an id
/// outside the base namespace: the base builders author every base id.
pub(crate) fn base_local_name(id: &str) -> &str {
    id.strip_prefix("base/")
        .unwrap_or_else(|| panic!("base id '{id}' is outside the base namespace"))
}

/// Complete built-in content before it is wrapped and serialized as mod items.
pub(crate) struct BaseContent {
    pub(crate) items: Vec<ItemDesign>,
    pub(crate) recipes: Vec<RecipeDesign>,
    pub(crate) consumables: Vec<ConsumableDesign>,
    pub(crate) research_nodes: Vec<ResearchNodeDesign>,
    pub(crate) encounters: Vec<EncounterDesign>,
    pub(crate) music_tracks: Vec<MusicTrackDesign>,
    pub(crate) sections: Vec<SectionConfig>,
    pub(crate) ships: Vec<ShipDesignPrototype>,
    /// Station blueprints: an id, a name and a hull each.
    pub(crate) stations: Vec<ShipDesignPrototype>,
    pub(crate) start_roles: Vec<StartRole>,
    pub(crate) cargo: Vec<CargoDesign>,
    pub(crate) scenarios: Vec<ScenarioConfig>,
    pub(crate) campaigns: Vec<CampaignConfig>,
    pub(crate) styles: Vec<ShipStyleConfig>,
    pub(crate) palettes: Vec<FactionPaletteConfig>,
    pub(crate) lessons: Vec<Lesson>,
}

/// Build every built-in content family from one explicit asset inventory.
pub(crate) fn build() -> BaseContent {
    let assets = BaseContentAssets::from_paths();
    BaseContent {
        items: items::item_catalog(),
        recipes: recipes::recipe_catalog(),
        consumables: consumables::consumable_catalog(),
        research_nodes: research::research_node_catalog(),
        encounters: encounters::encounter_catalog(),
        music_tracks: music::music_catalog(),
        sections: sections::section_catalog(&assets),
        ships: ships::ship_catalog(&assets),
        stations: stations::station_catalog(&assets),
        start_roles: start_roles::start_role_catalog(),
        cargo: cargo::cargo_catalog(),
        scenarios: scenarios::catalog(&assets),
        campaigns: campaigns::campaign_catalog(),
        styles: styles::style_catalog(&assets),
        palettes: palettes::palette_catalog(),
        lessons: lessons::lesson_catalog(),
    }
}
