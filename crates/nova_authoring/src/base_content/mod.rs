//! The base game's authored content inventory.
//!
//! The base game is a built-in mod. This domain owns its scenarios, the
//! campaign that groups chapter scenarios, items, recipes, consumables,
//! research packs, encounters, music tracks, start roles, the
//! price table, trade profiles,
//! section prototypes,
//! semantic craft assemblies, and path-based asset refs. Generic authoring
//! helpers, lint, and serialization tooling stay outside it.

use nova_gameplay::prelude::{
    ConsumableDesign, EncounterDesign, ItemDesign, PriceTable, RecipeDesign, ResearchNodeDesign,
    ResearchPackDesign, TradeProfileDesign,
};
use nova_scenario::prelude::{
    CampaignConfig, MusicTrackDesign, ScenarioConfig, ShipDesignPrototype, StartRole,
    StationDesignPrototype,
};
use nova_ship::prelude::{FactionPaletteConfig, SectionConfig, ShipStyleConfig};
use nova_training::prelude::Lesson;

pub(crate) mod assets;
pub(crate) mod campaigns;
pub(crate) mod consumables;
pub(crate) mod encounters;
pub(crate) mod items;
pub(crate) mod lessons;
pub(crate) mod market;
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
pub(crate) mod trade_profiles;

use assets::BaseContentAssets;

/// Complete built-in content before it is wrapped and serialized as mod items.
pub(crate) struct BaseContent {
    pub(crate) items: Vec<ItemDesign>,
    pub(crate) recipes: Vec<RecipeDesign>,
    pub(crate) consumables: Vec<ConsumableDesign>,
    pub(crate) research_packs: Vec<ResearchPackDesign>,
    pub(crate) research_nodes: Vec<ResearchNodeDesign>,
    pub(crate) encounters: Vec<EncounterDesign>,
    pub(crate) music_tracks: Vec<MusicTrackDesign>,
    pub(crate) sections: Vec<SectionConfig>,
    pub(crate) ships: Vec<ShipDesignPrototype>,
    pub(crate) stations: Vec<StationDesignPrototype>,
    pub(crate) start_roles: Vec<StartRole>,
    pub(crate) price_table: PriceTable,
    pub(crate) trade_profiles: Vec<TradeProfileDesign>,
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
        research_packs: research::research_pack_catalog(),
        research_nodes: research::research_node_catalog(),
        encounters: encounters::encounter_catalog(),
        music_tracks: music::music_catalog(),
        sections: sections::section_catalog(&assets),
        ships: ships::ship_catalog(&assets),
        stations: stations::station_catalog(&assets),
        start_roles: start_roles::start_role_catalog(),
        price_table: market::price_table(),
        trade_profiles: trade_profiles::trade_profile_catalog(),
        scenarios: scenarios::catalog(&assets),
        campaigns: campaigns::campaign_catalog(),
        styles: styles::style_catalog(&assets),
        palettes: palettes::palette_catalog(),
        lessons: lessons::lesson_catalog(),
    }
}
