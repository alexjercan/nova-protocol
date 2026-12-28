//! Deterministic .nova serialization for the private built-in content inventory.
//! The builders under `base_content` are the single definition of each
//! built-in; production loads their generated .nova files. This module rebuilds them
//! with path-based asset refs and serializes them deterministically for two
//! consumers that must agree byte for byte: the `content` CLI's `gen`
//! subcommand WRITES the committed files (`cargo run content gen`) and the
//! `content_parity` integration test ASSERTS them. Not part of the game's
//! public API.
//!
//! The `ScenarioConfig` serde derives are already present in this crate's
//! build - `nova_modding` (a dependency) turns on `nova_scenario/serde`, and
//! Cargo feature unification carries it here.

use nova_gameplay::prelude::{
    CargoDesign, EncounterDesign, ItemDesign, RecipeDesign, ResearchNodeDesign,
};
use nova_modding::prelude::ContentDeclarationType;
use nova_scenario::prelude::{
    CampaignConfig, MusicTrackDesign, ScenarioConfig, ScenarioRole, ShipDesignPrototype,
    ShipDesignSource, ShipPresentation, SpaceshipConfig, SpaceshipSectionConfig, StartRole,
};
use nova_ship::prelude::{
    FactionPaletteConfig, SectionConfig, SectionPresentation, ShipStyleConfig,
};
use nova_training::prelude::Lesson;
use nova_ui::theme::UiThemeConfig;

use crate::base_content;

/// The built-in builders, the deterministic .nova serializer they are written
/// through, and [`content_files`] - the file-by-file view `gen` writes and the
/// parity test asserts.
pub mod prelude {
    pub use super::{
        build_asteroid_content, build_asteroid_nova, build_asteroid_ore_tables,
        build_campaign_content, build_campaigns, build_cargo, build_cargo_nova,
        build_encounter_nova, build_encounters, build_event_nova, build_item_nova, build_items,
        build_jobs, build_lesson_content, build_lessons, build_palette_nova, build_palettes,
        build_recipe_nova, build_recipes, build_repair_nova, build_research_nodes,
        build_research_nova, build_scenario_nova, build_scenarios, build_section_catalog,
        build_section_content, build_section_nova, build_ship_content, build_ship_nova,
        build_ships, build_start_role_nova, build_start_roles, build_station_content,
        build_station_nova, build_stations, build_style_content, build_styles, content_files,
        serialize_content, spawned_ship_sections,
    };
}

/// The section-prototype catalog built from PATH-based mesh refs. Generation
/// splits it into `assets/base/sections/base.nova` (gameplay) and
/// `assets/base/sections/base.content.nova` (presentation); the load composes
/// them back into `GameSections`.
pub fn build_section_catalog() -> Vec<SectionConfig> {
    base_content::build().sections
}

/// Build the built-in configs with path-based asset refs, in a stable
/// order. This is the source the parity test serializes and compares. The
/// ships now reference the section catalog by prototype id, so the scenario
/// generators no longer need the resolved `GameSections`.
pub fn build_scenarios() -> Vec<ScenarioConfig> {
    base_content::build().scenarios
}

/// The base game's campaigns, in a stable order - the groups the Scenarios
/// board lists its chapters under.
pub fn build_campaigns() -> Vec<CampaignConfig> {
    base_content::build().campaigns
}

/// The campaign catalog wrapped as one `Vec<ContentDeclarationType>` of `ContentDeclarationType::Campaign`
/// items - the shape the committed `assets/base/campaigns/base.content.nova`
/// file carries.
///
/// ONE file for every campaign, like the styles: a campaign is a short list of
/// scenario ids, and the set is read as a whole.
pub fn build_campaign_content() -> Vec<ContentDeclarationType> {
    build_campaigns()
        .into_iter()
        .map(ContentDeclarationType::Campaign)
        .collect()
}

/// The base game's items, in the order the file carries them.
pub fn build_items() -> Vec<ItemDesign> {
    base_content::build().items
}

/// The item catalog as the `.nova` source of the committed
/// `assets/base/items/base.nova` file.
///
/// ONE file for every item: an item is a few numbers, and a price or a mass
/// is read against the others.
pub fn build_item_nova() -> String {
    nova_lang::format::format_nova(&nova_lang::ast::NovaFile {
        mod_header: None,
        decls: build_items()
            .iter()
            .map(|item| nova_lang::ast::Decl::Item(nova_assets::nova_item_decl(item)))
            .collect(),
    })
}

/// The base game's world event handlers as the `.nova` source of the
/// committed `assets/base/events/base.nova` file.
pub fn build_event_nova() -> String {
    nova_lang::format::format_nova(&nova_lang::ast::NovaFile {
        mod_header: None,
        decls: vec![nova_lang::ast::Decl::World(
            base_content::events::global_handlers(),
        )],
    })
}

/// The base game's skin styles, in a stable order - the look a ship's derived
/// cladding wears, named by id from its config.
pub fn build_styles() -> Vec<ShipStyleConfig> {
    base_content::build().styles
}

/// The base game's faction palettes, in a stable order - the hull colours the
/// world generator deals to its civilizations.
pub fn build_palettes() -> Vec<FactionPaletteConfig> {
    base_content::build().palettes
}

/// The base game's ships, in a stable order - the whole hulls the scenarios
/// spawn by id.
pub fn build_ships() -> Vec<ShipDesignPrototype> {
    base_content::build().ships
}

/// Each catalog section split into its `.nova` gameplay and its RON
/// presentation.
///
/// # Panics
/// A builder section `.nova` cannot state: the builders must author only what
/// a `.nova` section declares.
fn split_section_catalog() -> Vec<(nova_lang::ast::SectionDecl, SectionPresentation)> {
    build_section_catalog()
        .iter()
        .map(|section| {
            nova_assets::split_section(section).unwrap_or_else(|fault| {
                panic!(
                    "base section {} has no .nova form: {fault}",
                    section.base.id
                )
            })
        })
        .collect()
}

/// The section catalog's gameplay as the `.nova` source of the committed
/// `assets/base/sections/base.nova` file.
pub fn build_section_nova() -> String {
    nova_lang::format::format_nova(&nova_lang::ast::NovaFile {
        mod_header: None,
        decls: split_section_catalog()
            .into_iter()
            .map(|(decl, _)| nova_lang::ast::Decl::Section(decl))
            .collect(),
    })
}

/// The section catalog's presentations as one `Vec<ContentDeclarationType>` - the shape the
/// committed `assets/base/sections/base.content.nova` file carries.
pub fn build_section_content() -> Vec<ContentDeclarationType> {
    split_section_catalog()
        .into_iter()
        .map(|(_, presentation)| {
            ContentDeclarationType::SectionPresentation(Box::new(presentation))
        })
        .collect()
}

/// The style catalog wrapped as one `Vec<ContentDeclarationType>` of `ContentDeclarationType::Style` items -
/// the shape the committed `assets/base/styles/base.content.nova` file carries.
///
/// ONE file for every style rather than one file each, like the sections: a
/// style is small, the set is short, and a look is read against the others.
pub fn build_style_content() -> Vec<ContentDeclarationType> {
    build_styles()
        .into_iter()
        .map(ContentDeclarationType::Style)
        .collect()
}

/// The palette catalog as the `faction_profile` source of the committed
/// `assets/base/palettes/base.nova` file. One file for every palette. Each
/// profile's roles name the base cargo pools: the world generator stocks a
/// generated ship or station only from its faction role's pool.
pub fn build_palette_nova() -> String {
    nova_lang::format::format_nova(&nova_lang::ast::NovaFile {
        mod_header: None,
        decls: build_palettes()
            .iter()
            .map(|palette| {
                nova_lang::ast::Decl::FactionProfile(nova_assets::nova_faction_profile_decl(
                    &nova_assets::draft::prelude::PaletteDraft {
                        palette: palette.clone(),
                        cargo: base_content::cargo::faction_role_cargo(),
                    },
                ))
            })
            .collect(),
    })
}

/// The section list one authored spawn flies: its inline design's, or that of
/// the built-in design it names. The join every scenario pin needs now that a
/// scenario REFERENCES a design instead of carrying one; an unknown id
/// resolves to nothing (the content lint is what errors on it).
pub fn spawned_ship_sections(ship: &SpaceshipConfig) -> Vec<SpaceshipSectionConfig> {
    match &ship.design {
        ShipDesignSource::Inline(design) => design.sections.clone(),
        ShipDesignSource::Prototype { id, .. } => build_ships()
            .into_iter()
            .find(|entry| entry.id == *id)
            .map(|entry| entry.design.sections)
            .unwrap_or_default(),
    }
}

/// Each hull split into its `.nova` blueprint and its voice presentation.
///
/// # Panics
/// A builder hull `.nova` cannot state: the builders must place catalog
/// sections only.
fn split_hulls(
    hulls: Vec<ShipDesignPrototype>,
) -> Vec<(nova_lang::ast::HullBlueprintDecl, ShipPresentation)> {
    hulls
        .into_iter()
        .map(|hull| {
            nova_assets::split_hull(hull.id.as_str(), &hull.name, &hull.design)
                .unwrap_or_else(|fault| panic!("base hull {} has no .nova form: {fault}", hull.id))
        })
        .collect()
}

/// The `.nova` source of hull blueprints, each declared by `decl`.
fn hull_nova(
    hulls: Vec<ShipDesignPrototype>,
    decl: fn(nova_lang::ast::HullBlueprintDecl) -> nova_lang::ast::Decl,
) -> String {
    nova_lang::format::format_nova(&nova_lang::ast::NovaFile {
        mod_header: None,
        decls: split_hulls(hulls)
            .into_iter()
            .map(|(blueprint, _)| decl(blueprint))
            .collect(),
    })
}

/// The voices of hull blueprints as `ContentDeclarationType::ShipPresentation` items.
fn hull_content(hulls: Vec<ShipDesignPrototype>) -> Vec<ContentDeclarationType> {
    split_hulls(hulls)
        .into_iter()
        .map(|(_, presentation)| ContentDeclarationType::ShipPresentation(Box::new(presentation)))
        .collect()
}

/// The ship catalog as the `.nova` source of the committed
/// `assets/base/ships/base.nova` file.
pub fn build_ship_nova() -> String {
    hull_nova(build_ships(), nova_lang::ast::Decl::Ship)
}

/// The ship voices - the shape the committed `assets/base/ships/base.content.nova`
/// file carries.
pub fn build_ship_content() -> Vec<ContentDeclarationType> {
    hull_content(build_ships())
}

/// The base game's station blueprints (an id, a name and a hull each), in the
/// order the file carries them.
pub fn build_stations() -> Vec<ShipDesignPrototype> {
    base_content::build().stations
}

/// The station catalog as the `.nova` source of the committed
/// `assets/base/stations/base.nova` file.
pub fn build_station_nova() -> String {
    hull_nova(build_stations(), nova_lang::ast::Decl::Station)
}

/// The station voices - the shape the committed
/// `assets/base/stations/base.content.nova` file carries.
pub fn build_station_content() -> Vec<ContentDeclarationType> {
    split_hulls(build_stations())
        .into_iter()
        .map(|(_, presentation)| {
            ContentDeclarationType::StationPresentation(Box::new(presentation))
        })
        .collect()
}

/// The base game's start roles, in the order the file carries them.
pub fn build_start_roles() -> Vec<StartRole> {
    base_content::build().start_roles
}

/// Build the authored catalog used by station boards and charters.
pub fn build_jobs() -> nova_gameplay::prelude::GameJobDesigns {
    nova_gameplay::prelude::GameJobDesigns(
        base_content::jobs::job_catalog()
            .into_iter()
            .map(|job| (job.id.clone(), job))
            .collect(),
    )
}

/// The start roles as the `.nova` source of the committed
/// `assets/base/roles/base.nova` file, each role's kit inline.
pub fn build_start_role_nova() -> String {
    nova_file(build_start_roles().iter().map(|role| {
        nova_lang::ast::Decl::StartRole(
            nova_assets::nova_start_role_decl(role).expect("a base start role lifts to .nova"),
        )
    }))
}

/// The station offers and charter milestones as the `.nova` source of the
/// committed `assets/base/jobs/base.nova` file.
pub fn build_job_nova() -> String {
    nova_file(
        base_content::jobs::job_catalog()
            .iter()
            .map(|job| nova_lang::ast::Decl::Job(nova_assets::nova_job_decl(job))),
    )
}

/// The `.nova` source of `decls`, with no `mod` header: the bundle names it.
fn nova_file(decls: impl Iterator<Item = nova_lang::ast::Decl>) -> String {
    nova_lang::format::format_nova(&nova_lang::ast::NovaFile {
        mod_header: None,
        decls: decls.collect(),
    })
}

/// The base game's recipes, in the order the file carries them.
pub fn build_recipes() -> Vec<RecipeDesign> {
    base_content::build().recipes
}

/// The recipe catalog as the `.nova` source of the committed
/// `assets/base/recipes/base.nova` file.
pub fn build_recipe_nova() -> String {
    nova_lang::format::format_nova(&nova_lang::ast::NovaFile {
        mod_header: None,
        decls: build_recipes()
            .iter()
            .map(|recipe| nova_lang::ast::Decl::Recipe(nova_assets::nova_recipe_decl(recipe)))
            .collect(),
    })
}

/// The base game's research tree, in row order.
pub fn build_research_nodes() -> Vec<ResearchNodeDesign> {
    base_content::build().research_nodes
}

/// The research tree as the `.nova` source of the committed
/// `assets/base/research/base.nova` file.
pub fn build_research_nova() -> String {
    nova_lang::format::format_nova(&nova_lang::ast::NovaFile {
        mod_header: None,
        decls: build_research_nodes()
            .iter()
            .map(|node| nova_lang::ast::Decl::Research(nova_assets::nova_research_decl(node)))
            .collect(),
    })
}

/// The base game's encounters, in the order the file carries them.
pub fn build_encounters() -> Vec<EncounterDesign> {
    base_content::build().encounters
}

/// The encounter catalog as the `.nova` source of the committed
/// `assets/base/encounters/base.nova` file.
pub fn build_encounter_nova() -> String {
    nova_file(build_encounters().iter().map(|encounter| {
        nova_lang::ast::Decl::Encounter(nova_assets::nova_encounter_decl(encounter))
    }))
}

/// The base game's music tracks, in the order the file carries them.
pub fn build_music_tracks() -> Vec<MusicTrackDesign> {
    base_content::build().music_tracks
}

/// The music catalog wrapped as `ContentDeclarationType::MusicTrack` items - the shape the
/// committed `assets/base/music/base.content.nova` file carries.
pub fn build_music_track_content() -> Vec<ContentDeclarationType> {
    build_music_tracks()
        .into_iter()
        .map(ContentDeclarationType::MusicTrack)
        .collect()
}

/// The base game's cargo tables, in the order the file carries them.
pub fn build_cargo() -> Vec<CargoDesign> {
    base_content::build().cargo
}

/// The base rock designs `base.bundle.nova` names, for a rig that arms the
/// open world from these builders rather than through the merge.
pub fn build_rock_designs() -> nova_scenario::prelude::RockDesigns {
    base_content::asteroids::rock_designs()
}

/// The ship and station cargo tables as the `.nova` source of the committed
/// `assets/base/cargo/base.nova` file.
pub fn build_cargo_nova() -> String {
    nova_lang::format::format_nova(&nova_lang::ast::NovaFile {
        mod_header: None,
        decls: build_cargo()
            .iter()
            .map(|cargo| nova_lang::ast::Decl::Cargo(nova_assets::nova_cargo_decl(cargo)))
            .collect(),
    })
}

/// The base asteroids, their one-ore tables and the engine handlers that
/// pay a cut from them, as the `.nova` source of the committed
/// `assets/base/asteroids/base.nova` file.
pub fn build_asteroid_nova() -> String {
    use nova_lang::ast::Decl;
    let asteroids = base_content::asteroids::asteroid_decls()
        .into_iter()
        .map(Decl::Asteroid);
    let tables = build_asteroid_ore_tables()
        .into_iter()
        .map(|table| Decl::Cargo(nova_assets::nova_cargo_decl(&table)));
    let world = Decl::World(base_content::asteroids::mined_handlers());
    nova_lang::format::format_nova(&nova_lang::ast::NovaFile {
        mod_header: None,
        decls: asteroids.chain(tables).chain([world]).collect(),
    })
}

/// The asteroid ore tables the base `OnAsteroidMined` handlers roll, part
/// of `assets/base/asteroids/base.nova`.
pub fn build_asteroid_ore_tables() -> Vec<CargoDesign> {
    base_content::asteroids::ore_tables()
}

/// The look of each base asteroid wrapped as `ContentDeclarationType::AsteroidPresentation`
/// items - the shape the committed `assets/base/asteroids/base.content.nova`
/// file carries.
pub fn build_asteroid_content() -> Vec<ContentDeclarationType> {
    base_content::asteroids::presentations()
        .into_iter()
        .map(ContentDeclarationType::AsteroidPresentation)
        .collect()
}

/// The Hull pane repair rule, the consumables and the refurbishment
/// commissioning parts as the `.nova` source of the committed
/// `assets/base/repairs/base.nova` file: every way the base game mends a
/// section or a hull.
pub fn build_repair_nova() -> String {
    use nova_lang::ast::{
        ConstsDecl, Decl, EventHandler, HullRepairDecl, IdPattern, RefurbishmentConsts, SlashId,
    };
    let hull = Decl::HullRepair(HullRepairDecl {
        target: IdPattern::Any,
        item: SlashId::new(base_content::items::HULL_PLATE),
        health: 45.0,
        duration_secs: 4.0,
        span: Default::default(),
    });
    // A ship's refurbishment tops up to ten units of T1 parts, one each in
    // turn; each comes from carried ore on any ship.
    let refurbishment_basket = {
        use base_content::items::{FRAME, MECHANISM, NOZZLE, PANEL};
        [FRAME, PANEL, MECHANISM, NOZZLE]
    };
    nova_lang::format::format_nova(&nova_lang::ast::NovaFile {
        mod_header: None,
        decls: vec![
            hull,
            Decl::World(vec![EventHandler::repair_item_use(
                SlashId::new(base_content::items::REPAIR_KIT),
                80.0,
                10.0,
            )]),
            Decl::Consts(ConstsDecl::Refurbishment(RefurbishmentConsts {
                ship_min_units: 10,
                ship_basket: refurbishment_basket.map(SlashId::new).to_vec(),
                station_part: SlashId::new(base_content::items::FRAME),
                span: Default::default(),
            })),
        ],
    })
}

/// The base game's training lessons, in the order the file carries them.
pub fn build_lessons() -> Vec<Lesson> {
    base_content::build().lessons
}

/// The lesson catalog wrapped as one `Vec<ContentDeclarationType>` of `ContentDeclarationType::Lesson`
/// items - the shape the committed `assets/base/training/base.content.nova`
/// file carries.
///
/// ONE file for the whole handbook: a lesson is read against its neighbours -
/// what the category holds, where `order` puts it - and a file per lesson
/// would hide the running order the screen actually draws.
pub fn build_lesson_content() -> Vec<ContentDeclarationType> {
    build_lessons()
        .into_iter()
        .map(ContentDeclarationType::Lesson)
        .collect()
}

/// The base mod's UI themes, in the order the file carries them - the default
/// first, so the Settings picker lists it first.
pub fn build_ui_themes() -> Vec<UiThemeConfig> {
    nova_ui::theme::base::base_ui_themes()
}

/// The UI themes wrapped as one `Vec<ContentDeclarationType>` of `ContentDeclarationType::UiTheme` items -
/// the shape the committed `assets/base/ui_themes/base.content.nova` file
/// carries.
///
/// ONE file for both looks: a theme is read against the other looks it shares a
/// role table with, and the file IS the worked example a mod copies to author
/// its own.
pub fn build_ui_theme_content() -> Vec<ContentDeclarationType> {
    build_ui_themes()
        .into_iter()
        .map(|theme| ContentDeclarationType::UiTheme(Box::new(theme)))
        .collect()
}

/// The built-in scenarios, each as the `.nova` source of its committed
/// `assets/base/scenarios/<local>.nova` file, keyed by scenario id.
///
/// # Panics
/// A scenario holds a value with no `.nova` form.
pub fn build_scenario_nova() -> Vec<(String, String)> {
    build_scenarios()
        .iter()
        .map(|scenario| {
            let mut decl =
                nova_assets::nova_scenario_decl(scenario).unwrap_or_else(|error| panic!("{error}"));
            // A void or fixed-seed run gets none of the `world` rules. A
            // practice level or a tutorial story must pay ore and drop cargo the
            // way the game it teaches does, so each one carries those rules
            // itself. Basic Training has no ore and no cargo, and without the
            // rules the scenario editor can open it.
            if scenario.role == ScenarioRole::Lesson
                || base_content::scenarios::tutorial::mines_and_loots(&scenario.id)
            {
                decl.handlers
                    .extend(base_content::asteroids::mined_handlers());
                decl.handlers
                    .extend(base_content::events::global_handlers());
            }
            (
                scenario.id.clone(),
                nova_file(std::iter::once(nova_lang::ast::Decl::Scenario(decl))),
            )
        })
        .collect()
}

/// Serialize one content `Vec` the way the committed files are authored.
///
/// The formatter itself lives in `nova_modding` beside the format, because the
/// in-game editor writes content files too and two writers with two formatters
/// would produce two dialects of one format. This wrapper is the offline
/// tool's: a failed serialize of code-built content is a bug in the builders,
/// not a condition the CLI recovers from.
pub fn serialize_content(content: &[ContentDeclarationType]) -> String {
    nova_modding::serialize_content(content).expect("serialize content Vec")
}

/// Every builder-backed content file as (assets-root-relative path,
/// serialized body), in a stable order, all of it under `base/`. The single
/// file map both the `content` CLI's `gen` subcommand (writes) and the parity
/// test (asserts) walk, so the two can never disagree about what exists or
/// what it contains.
pub fn content_files() -> Vec<(String, String)> {
    let mut files = vec![
        ("base/items/base.nova".to_string(), build_item_nova()),
        ("base/events/base.nova".to_string(), build_event_nova()),
        ("base/sections/base.nova".to_string(), build_section_nova()),
        ("base/recipes/base.nova".to_string(), build_recipe_nova()),
        ("base/research/base.nova".to_string(), build_research_nova()),
        ("base/repairs/base.nova".to_string(), build_repair_nova()),
        ("base/ships/base.nova".to_string(), build_ship_nova()),
        ("base/stations/base.nova".to_string(), build_station_nova()),
        ("base/palettes/base.nova".to_string(), build_palette_nova()),
        (
            "base/music/base.content.nova".to_string(),
            serialize_content(&build_music_track_content()),
        ),
        (
            "base/sections/base.content.nova".to_string(),
            serialize_content(&build_section_content()),
        ),
        (
            "base/styles/base.content.nova".to_string(),
            serialize_content(&build_style_content()),
        ),
        (
            "base/ships/base.content.nova".to_string(),
            serialize_content(&build_ship_content()),
        ),
        (
            "base/stations/base.content.nova".to_string(),
            serialize_content(&build_station_content()),
        ),
        ("base/jobs/base.nova".to_string(), build_job_nova()),
        ("base/roles/base.nova".to_string(), build_start_role_nova()),
        (
            "base/encounters/base.nova".to_string(),
            build_encounter_nova(),
        ),
        ("base/cargo/base.nova".to_string(), build_cargo_nova()),
        (
            "base/asteroids/base.nova".to_string(),
            build_asteroid_nova(),
        ),
        (
            "base/asteroids/base.content.nova".to_string(),
            serialize_content(&build_asteroid_content()),
        ),
        (
            "base/training/base.content.nova".to_string(),
            serialize_content(&build_lesson_content()),
        ),
        (
            "base/ui_themes/base.content.nova".to_string(),
            serialize_content(&build_ui_theme_content()),
        ),
    ];
    files.extend(build_scenario_nova().into_iter().map(|(id, nova)| {
        // `base/tutorial` is `scenarios/tutorial.nova`, the path
        // `base.bundle.nova` lists.
        (
            format!(
                "base/scenarios/{}.nova",
                crate::base_content::base_local_name(&id)
            ),
            nova,
        )
    }));
    // After the scenarios: a campaign is a list of ids that must already exist,
    // so this is the reading order as well as the writing one.
    files.push((
        "base/campaigns/base.content.nova".to_string(),
        serialize_content(&build_campaign_content()),
    ));
    files
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use nova_scenario::prelude::{
        EventActionConfig, ScenarioObjectConfig, ScenarioObjectKind, SectionSource,
    };
    use nova_ship::prelude::{derive_link_point_graph, PlacedSectionLinkPoints};

    use super::*;

    fn ship_objects(action: &EventActionConfig) -> Vec<&ScenarioObjectConfig> {
        match action {
            EventActionConfig::SpawnScenarioObject(object) => vec![object],
            EventActionConfig::ScatterObjects(scatter) => vec![&scatter.template],
            _ => Vec::new(),
        }
    }

    /// Every hull the base game ships - the ship CATALOG entries and the
    /// one-off hulls a scenario still authors inline - resolves, mates, and
    /// carries no cube-era section id.
    #[test]
    fn every_built_in_parts_ship_has_a_valid_link_point_graph() {
        let catalog: HashMap<_, _> = build_section_catalog()
            .into_iter()
            .map(|section| (section.base.id.clone(), section))
            .collect();

        let check = |label: &str, sections: &[SpaceshipSectionConfig]| {
            let resolved: Vec<_> = sections
                .iter()
                .map(|section| match &section.source {
                    SectionSource::Inline(config) => config,
                    SectionSource::Prototype { id, .. } => catalog
                        .get(id.as_str())
                        .unwrap_or_else(|| panic!("missing prototype '{id}'")),
                })
                .collect();
            let placed: Vec<_> = sections
                .iter()
                .zip(&resolved)
                .map(|(section, config)| PlacedSectionLinkPoints {
                    position: section.position,
                    rotation: section.rotation,
                    link_points: &config.base.link_points,
                })
                .collect();
            let mates = derive_link_point_graph(&placed)
                .unwrap_or_else(|errors| panic!("{label} has invalid points: {errors:?}"));
            assert!(
                sections.len() <= 1 || !mates.is_empty(),
                "{label} has no structural mates"
            );
            assert!(
                sections
                    .iter()
                    .all(|section| !section.id.starts_with("cube_")),
                "{label} retains a cube section id"
            );
        };

        for ship in build_ships() {
            check(&format!("ship '{}'", ship.id), &ship.design.sections);
        }

        for scenario in build_scenarios() {
            for event in &scenario.events {
                for action in &event.actions {
                    for object in ship_objects(action) {
                        let ScenarioObjectKind::Spaceship(ship) = &object.kind else {
                            continue;
                        };
                        // A Prototype design is checked once above, where it
                        // is authored - the same rule a Prototype section
                        // follows.
                        let ShipDesignSource::Inline(design) = &ship.design else {
                            continue;
                        };
                        check(
                            &format!("scenario '{}' ship '{}'", scenario.id, object.base.id),
                            &design.sections,
                        );
                    }
                }
            }
        }
    }
}
