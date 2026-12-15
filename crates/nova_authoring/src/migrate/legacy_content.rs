//! The RON content file as a mod from before `.nova` wrote it: every kind,
//! gameplay too, under the variant names it used.
//!
//! Only `content migrate` reads this format. The installed loader and lint
//! decode [`nova_modding::prelude::RonAssetType`], which has no gameplay kind,
//! so this enum stays private to the offline tool.

use nova_gameplay::prelude::{
    CargoDesign, EncounterDesign, ItemDesign, ItemDesignId, JobDesign, RecipeDesign,
    ResearchNodeDesign,
};
use nova_lang::ast::{EventHandler, SlashId};
use nova_modding::prelude::Content;
use nova_scenario::prelude::{
    AsteroidPresentation, CampaignConfig, MusicTrackDesign, ScenarioConfig, ShipDesignPrototype,
    ShipPresentation, StartRole, StationDesignPrototype,
};
use nova_ship::prelude::{
    FactionPaletteConfig, SectionConfig, SectionPresentation, ShipStyleConfig,
};
use nova_training::prelude::Lesson;
use nova_ui::theme::UiThemeConfig;
use serde::Deserialize;

use super::MigrationItem;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LegacyConsumable {
    item: ItemDesignId,
    effect: LegacyEffect,
}

#[derive(Deserialize)]
enum LegacyEffect {
    Repair { health: f32, duration_secs: f32 },
}

/// One item of an old RON content file. The variant names are the file's
/// tags. Repair rules and item uses go directly to `.nova` declarations.
#[derive(Deserialize)]
enum LegacyContent {
    Section(Box<SectionConfig>),
    SectionPresentation(Box<SectionPresentation>),
    AsteroidPresentation(AsteroidPresentation),
    ShipPresentation(Box<ShipPresentation>),
    Scenario(ScenarioConfig),
    Campaign(CampaignConfig),
    Style(ShipStyleConfig),
    Palette(FactionPaletteConfig),
    Ship(ShipDesignPrototype),
    Lesson(Lesson),
    UiTheme(Box<UiThemeConfig>),
    Item(ItemDesign),
    Station(StationDesignPrototype),
    StartRole(StartRole),
    Job(JobDesign),
    Cargo(CargoDesign),
    HullRepair(nova_lang::ast::HullRepairDecl),
    Recipe(RecipeDesign),
    Consumable(LegacyConsumable),
    ResearchNode(ResearchNodeDesign),
    Encounter(EncounterDesign),
    MusicTrack(MusicTrackDesign),
}

impl From<LegacyContent> for MigrationItem {
    fn from(item: LegacyContent) -> Self {
        Self::Content(match item {
            LegacyContent::Section(payload) => Content::Section(payload),
            LegacyContent::SectionPresentation(payload) => Content::SectionPresentation(payload),
            LegacyContent::AsteroidPresentation(payload) => Content::AsteroidPresentation(payload),
            LegacyContent::ShipPresentation(payload) => Content::ShipPresentation(payload),
            LegacyContent::Scenario(payload) => Content::Scenario(payload),
            LegacyContent::Campaign(payload) => Content::Campaign(payload),
            LegacyContent::Style(payload) => Content::Style(payload),
            LegacyContent::Palette(payload) => Content::Palette(payload),
            LegacyContent::Ship(payload) => Content::Ship(payload),
            LegacyContent::Lesson(payload) => Content::Lesson(payload),
            LegacyContent::UiTheme(payload) => Content::UiTheme(payload),
            LegacyContent::Item(payload) => Content::Item(payload),
            LegacyContent::Station(payload) => Content::Station(payload),
            LegacyContent::StartRole(payload) => Content::StartRole(payload),
            LegacyContent::Job(payload) => Content::Job(payload),
            LegacyContent::Cargo(payload) => Content::Cargo(payload),
            LegacyContent::HullRepair(payload) => return Self::HullRepair(payload),
            LegacyContent::Recipe(payload) => Content::Recipe(payload),
            LegacyContent::Consumable(payload) => {
                let LegacyEffect::Repair {
                    health,
                    duration_secs,
                } = payload.effect;
                let num = |value: f32| value.to_string().parse().unwrap_or(f64::from(value));
                return Self::ItemUse(EventHandler::repair_item_use(
                    SlashId::new(payload.item.as_str()),
                    num(health),
                    num(duration_secs),
                ));
            }
            LegacyContent::ResearchNode(payload) => Content::ResearchNode(payload),
            LegacyContent::Encounter(payload) => Content::Encounter(payload),
            LegacyContent::MusicTrack(payload) => Content::MusicTrack(payload),
        })
    }
}

/// Decode an old RON content file.
pub(super) fn read(source: &str) -> Result<Vec<MigrationItem>, ron::error::SpannedError> {
    let items: Vec<LegacyContent> = ron::de::from_str(source)?;
    Ok(items.into_iter().map(MigrationItem::from).collect())
}
