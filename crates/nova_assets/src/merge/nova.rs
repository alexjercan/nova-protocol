//! Project compiled `.nova` declarations into the live content registries.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use nova_events::units::prelude::{Meters, Meters3, MetersPerSecond, MetersPerSecondSquared};
use nova_gameplay::{asset_ref::AssetRef, prelude::*};
use nova_lang::{
    ast,
    compile::{
        global_handler_runner, hp_fraction_comparison, CompiledWorld, DeclarationSource,
        GlobalHandlerRunnerType,
    },
};
use nova_scenario::prelude::*;
use nova_ship::prelude::*;

use super::{
    overrides::{NovaDressable, Presentations},
    MergeOutcome,
};
use crate::mod_refs::{find_ref_faults, resolve_serialized_refs, RefScope};

mod scenario;

pub(crate) use scenario::SCENARIO_SURFACE;

/// A runtime registry entry produced from compiled `.nova` gameplay. This
/// is not a wire format and cannot carry a presentation-only asset.
#[derive(Clone, Debug)]
pub enum GameplayAssetType {
    /// Section prototype and its composed presentation.
    Section(Box<SectionConfig>),
    /// Launchable scenario or menu backdrop.
    Scenario(ScenarioConfig),
    /// Faction palette and role styles.
    Palette(FactionPaletteConfig),
    /// Ship blueprint and its presentation.
    Ship(ShipDesignPrototype),
    /// Item design.
    Item(ItemDesign),
    /// Station blueprint, presentation and initial research.
    Station(StationDesignPrototype),
    /// New Game start role.
    StartRole(StartRole),
    /// Station board job or charter milestone.
    Job(JobDesign),
    /// Named cargo table.
    Cargo(CargoDesign),
    /// Craft or assembly recipe.
    Recipe(RecipeDesign),
    /// Research node.
    ResearchNode(ResearchNodeDesign),
    /// Open-world encounter.
    Encounter(EncounterDesign),
}

impl GameplayAssetType {
    pub(crate) fn resolve_refs(self, scope: &RefScope) -> (Self, Vec<String>) {
        macro_rules! resolve {
            ($kind:ident, $value:expr) => {{
                let (asset, issues) = resolve_serialized_refs(&$value, scope);
                (Self::$kind(asset), issues)
            }};
        }
        match self {
            Self::Section(value) => resolve!(Section, value),
            Self::Scenario(value) => resolve!(Scenario, value),
            Self::Palette(value) => resolve!(Palette, value),
            Self::Ship(value) => resolve!(Ship, value),
            Self::Item(value) => resolve!(Item, value),
            Self::Station(value) => resolve!(Station, value),
            Self::StartRole(value) => resolve!(StartRole, value),
            Self::Job(value) => resolve!(Job, value),
            Self::Cargo(value) => resolve!(Cargo, value),
            Self::Recipe(value) => resolve!(Recipe, value),
            Self::ResearchNode(value) => resolve!(ResearchNode, value),
            Self::Encounter(value) => resolve!(Encounter, value),
        }
    }

    /// The entry's authored ID.
    pub fn id(&self) -> &str {
        match self {
            Self::Section(value) => value.base.id.as_str(),
            Self::Scenario(value) => value.id.as_str(),
            Self::Palette(value) => value.id.as_str(),
            Self::Ship(value) => value.id.as_str(),
            Self::Item(value) => value.id.as_str(),
            Self::Station(value) => value.id.as_str(),
            Self::StartRole(value) => value.id.as_str(),
            Self::Job(value) => value.id.as_str(),
            Self::Cargo(value) => value.id.as_str(),
            Self::Recipe(value) => value.id.as_str(),
            Self::ResearchNode(value) => value.id.as_str(),
            Self::Encounter(value) => value.id.as_str(),
        }
    }

    /// The kind label used in authoring diagnostics.
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Section(_) => "section",
            Self::Scenario(_) => "scenario",
            Self::Palette(_) => "palette",
            Self::Ship(_) => "ship",
            Self::Item(_) => "item",
            Self::Station(_) => "station",
            Self::StartRole(_) => "start role",
            Self::Job(_) => "job",
            Self::Cargo(_) => "cargo",
            Self::Recipe(_) => "recipe",
            Self::ResearchNode(_) => "research node",
            Self::Encounter(_) => "encounter",
        }
    }

    /// Invalid resource references and bare asset paths in this entry, respectively.
    pub fn resource_ref_findings(&self, scope: &RefScope) -> (Vec<String>, Vec<String>) {
        let payload = match self {
            Self::Section(value) => serde_json::to_value(value),
            Self::Scenario(value) => serde_json::to_value(value),
            Self::Palette(value) => serde_json::to_value(value),
            Self::Ship(value) => serde_json::to_value(value),
            Self::Item(value) => serde_json::to_value(value),
            Self::Station(value) => serde_json::to_value(value),
            Self::StartRole(value) => serde_json::to_value(value),
            Self::Job(value) => serde_json::to_value(value),
            Self::Cargo(value) => serde_json::to_value(value),
            Self::Recipe(value) => serde_json::to_value(value),
            Self::ResearchNode(value) => serde_json::to_value(value),
            Self::Encounter(value) => serde_json::to_value(value),
        };
        find_ref_faults(payload.as_ref().ok(), scope)
    }

    pub(crate) fn register(self, into: &mut MergeOutcome) {
        // The compiler has already selected one declaration per kind and ID.
        match self {
            Self::Section(value) => into.sections.push(*value),
            Self::Scenario(value) => {
                into.scenarios.insert(value.id.clone(), value);
            }
            Self::Palette(value) => into.palettes.push(value),
            Self::Ship(value) => into.ships.push(value),
            Self::Item(value) => into.items.push(value),
            Self::Station(value) => into.stations.push(value),
            Self::StartRole(value) => into.start_roles.push(value),
            Self::Job(value) => {
                into.job_designs.insert(value.id.clone(), value);
            }
            Self::Cargo(value) => into.cargo_tables.push(value),
            Self::Recipe(value) => into.recipes.push(value),
            Self::ResearchNode(value) => into.research_nodes.push(value),
            Self::Encounter(value) => into.encounters.push(value),
        }
    }
}

/// A live registry entry paired with the declaration that authored it.
pub struct ProjectedAsset<'a> {
    /// Registry entry.
    pub content: GameplayAssetType,
    /// Declaration that produced the entry.
    pub source: &'a DeclarationSource,
}

/// Everything a compiled `.nova` world projects into the live game.
pub struct Projection<'a> {
    /// Registry entries, each with its declaration.
    pub content: Vec<ProjectedAsset<'a>>,
    /// Dispatched global handlers, lowered for [`GlobalEventHandlers`] in
    /// declaration order, each with its compiled global handler index.
    pub global_events: Vec<GlobalEventHandler>,
}

/// A declaration that cannot be represented in a live registry.
pub struct ProjectionError<'a> {
    /// Declaration that failed projection.
    pub source: &'a DeclarationSource,
    /// Reason it cannot be projected.
    pub message: String,
}

/// The `.nova` sections, asteroids, ships and stations of `world`, the ids a
/// presentation may dress.
pub fn dressable(world: &CompiledWorld) -> NovaDressable<'_> {
    NovaDressable {
        sections: world.sections.keys().map(|id| id.as_str()).collect(),
        asteroids: world.asteroids.keys().map(|id| id.as_str()).collect(),
        ships: world.ships.keys().map(|id| id.as_str()).collect(),
        stations: world.stations.keys().map(|id| id.as_str()).collect(),
    }
}

/// The live cargo table of a `.nova` `cargo` declaration.
pub(crate) fn cargo_design(decl: &ast::CargoDecl) -> Result<CargoDesign, String> {
    let bounds = |range: ast::IntRange| -> Result<(u32, u32), String> {
        let overflow = |_| format!("cargo '{}': range exceeds u32", decl.id);
        Ok((
            u32::try_from(range.min).map_err(overflow)?,
            u32::try_from(range.max).map_err(overflow)?,
        ))
    };
    let items = decl
        .body
        .items
        .iter()
        .map(|entry| {
            Ok(CargoItemEntry {
                item: entry.item.as_str().into(),
                qty: bounds(entry.qty)?,
                weight: entry.weight,
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(CargoDesign {
        id: decl.id.as_str().into(),
        items,
        credits: decl.body.credits.map(bounds).transpose()?,
        rolls: decl.body.rolls,
    })
}

/// The declarations of one `kind` in authored order: by declaring package,
/// then manifest file, then place in the file. A registry keeps the order its
/// content arrives in (the research tree, the start roles), and panes list by
/// it, so projection must not reorder by id.
fn authored<'w, T>(
    world: &'w CompiledWorld,
    kind: &'static str,
    decls: &'w BTreeMap<ast::SlashId, T>,
) -> Vec<(&'w T, &'w DeclarationSource)> {
    let mut ordered: Vec<_> = decls
        .iter()
        .map(|(id, decl)| (decl, world.named_source(kind, id.as_str())))
        .collect();
    ordered.sort_by(|(_, a), (_, b)| {
        (&a.package, a.file, a.span.offset).cmp(&(&b.package, b.file, b.span.offset))
    });
    ordered
}

/// Builds live registry content and dispatched global handlers from a
/// compiled `.nova` world and the presentation of each of its sections,
/// asteroids, ships and stations (see
/// [`presentations`](super::overrides::presentations)).
///
/// # Errors
/// Returns the first declaration that cannot be represented in a live registry
/// or lowered for the scenario dispatcher. A section, asteroid, ship or
/// station with no presentation, or a section its presentation does not fit,
/// is one.
pub fn project<'w>(
    world: &'w CompiledWorld,
    presentations: &Presentations<'_>,
) -> Result<Projection<'w>, ProjectionError<'w>> {
    let mut content = Vec::new();
    let wrap = |source, entry: Result<GameplayAssetType, String>| {
        entry
            .map(|content| ProjectedAsset { content, source })
            .map_err(|message| ProjectionError { source, message })
    };
    for (decl, source) in authored(world, "cargo", &world.cargo_tables) {
        content.push(wrap(
            source,
            cargo_design(decl).map(GameplayAssetType::Cargo),
        )?);
    }
    let mut assembly = BTreeSet::new();
    for (recipe, source) in authored(world, "recipe", &world.recipes) {
        content.push(wrap(
            source,
            recipe_design(recipe).and_then(|design| match &design.output {
                RecipeOutput::Section(section) if !assembly.insert(section.clone()) => Err(
                    format!("section '{section}': live assembly requires one recipe producing one section"),
                ),
                _ => Ok(GameplayAssetType::Recipe(design)),
            }),
        )?);
    }

    for (item, source) in authored(world, "item", &world.items) {
        // Compile refuses an item that resolves no anchor (`unpriced_item`).
        let design = super::nova_item_design(item, world.anchor_prices[&item.id]);
        content.push(ProjectedAsset {
            content: GameplayAssetType::Item(design),
            source,
        });
    }
    let items = GameItems::new(content.iter().filter_map(|entry| match &entry.content {
        GameplayAssetType::Item(item) => Some(item.clone()),
        _ => None,
    }));
    let recipes = GameRecipes::new(content.iter().filter_map(|entry| match &entry.content {
        GameplayAssetType::Recipe(recipe) => Some(recipe.clone()),
        _ => None,
    }));
    for (decl, source) in authored(world, "section", &world.sections) {
        content.push(wrap(
            source,
            (|| {
                let presentation =
                    presentations
                        .sections
                        .get(decl.id.as_str())
                        .ok_or_else(|| {
                            format!(
                                "ERR[missing_section_presentation]: section '{}' has no \
                         `SectionPresentation` with its id",
                                decl.id
                            )
                        })?;
                let config = section(decl, presentation)?;
                let id = config.base.id.as_str();
                if let Some(issue) = lint_section_config(&config, &source.package)
                    .into_iter()
                    .find(|issue| issue.severity == LintSeverity::Error)
                {
                    return Err(issue.message);
                }
                let faults = lint_section_recipe(
                    &config,
                    recipes.section_recipe(id),
                    &items,
                    world.salvage.default_strip_yield as f32,
                    id,
                );
                if let Some(fault) = faults.into_iter().next() {
                    return Err(fault.message);
                }
                // The open-world snapshot refuses to arm over these two, so
                // refuse them here, at load, against their declaration. The
                // other grid faults only keep a part out of generated ships.
                match cell_grid_fit(&config) {
                    Err(fault @ CellGridFault::SocketOnExitFace) => {
                        return Err(format!(
                            "section '{id}' {fault}; move its link points off the face it fires \
                             through"
                        ));
                    }
                    Err(fault @ CellGridFault::ObliqueExit) => {
                        return Err(format!(
                            "section '{id}' {fault}; point its exit down a cardinal axis"
                        ));
                    }
                    Ok(()) | Err(_) => {}
                }
                Ok(GameplayAssetType::Section(Box::new(config)))
            })(),
        )?);
    }
    for (node, source) in authored(world, "research", &world.research) {
        content.push(wrap(
            source,
            research(node).map(GameplayAssetType::ResearchNode),
        )?);
    }
    for (decl, source) in authored(world, "ship", &world.ships) {
        content.push(wrap(
            source,
            hull(decl, "ship", &presentations.ships).map(|design| {
                GameplayAssetType::Ship(ShipDesignPrototype {
                    id: decl.id.as_str().into(),
                    name: decl.name.clone(),
                    design,
                })
            }),
        )?);
    }
    let research = authored(world, "research", &world.research)
        .into_iter()
        .map(|(node, _)| node)
        .filter(|node| world.research_advancement[&node.id] == 0.0)
        .map(|node| ResearchNodeDesignId::from(node.id.as_str()))
        .collect::<Vec<_>>();
    for (decl, source) in authored(world, "station", &world.stations) {
        content.push(wrap(
            source,
            (|| {
                let hull = hull(decl, "station", &presentations.stations)?;
                Ok(GameplayAssetType::Station(StationDesignPrototype {
                    id: decl.id.as_str().into(),
                    name: decl.name.clone(),
                    about: String::new(),
                    design: StationDesign {
                        hull,
                        research: research.clone(),
                    },
                }))
            })(),
        )?);
    }
    for (decl, source) in authored(world, "job", &world.jobs) {
        content.push(ProjectedAsset {
            content: GameplayAssetType::Job(job_design(decl)),
            source,
        });
    }
    for (decl, source) in authored(world, "start_role", &world.start_roles) {
        content.push(wrap(
            source,
            start_role(world, decl).map(GameplayAssetType::StartRole),
        )?);
    }
    for (decl, source) in authored(world, "faction_profile", &world.faction_profiles) {
        content.push(wrap(source, palette(decl).map(GameplayAssetType::Palette))?);
    }
    let stations = GameStationDesigns(
        content
            .iter()
            .filter_map(|entry| match &entry.content {
                GameplayAssetType::Station(station) => Some(station.clone()),
                _ => None,
            })
            .collect(),
    );
    let mut cargo = GameCargoTables::new(content.iter().filter_map(|entry| match &entry.content {
        GameplayAssetType::Cargo(cargo) => Some(cargo.clone()),
        _ => None,
    }));
    cargo.constants = GameCargoConsts(world.cargo_consts.clone());
    for id in world.asteroids.keys() {
        if !presentations.asteroids.contains_key(id.as_str()) {
            return Err(ProjectionError {
                source: world.named_source("asteroid", id.as_str()),
                message: format!(
                    "ERR[missing_asteroid_presentation]: asteroid '{id}' has no \
                     `AsteroidPresentation` with its id"
                ),
            });
        }
    }
    let designs = scenario::Designs {
        world,
        stations: &stations,
        cargo: &cargo,
        items: &items,
        presentations,
    };
    for (decl, source) in authored(world, "scenario", &world.scenarios) {
        content.push(wrap(
            source,
            scenario(Some(&designs), decl).map(GameplayAssetType::Scenario),
        )?);
    }
    for (decl, source) in authored(world, "encounter", &world.encounters) {
        content.push(wrap(
            source,
            encounter(decl).map(GameplayAssetType::Encounter),
        )?);
    }
    let mut global_events = Vec::new();
    for (index, handler) in world.global_events.iter().enumerate() {
        let source = world.global_event_source(index);
        if global_handler_runner(handler) == GlobalHandlerRunnerType::Dispatcher {
            let config = scenario::global_event(&designs, handler)
                .map_err(|message| ProjectionError { source, message })?;
            global_events.push(GlobalEventHandler { config });
        }
    }
    Ok(Projection {
        content,
        global_events,
    })
}

/// The runtime design of a `.nova` job.
pub(crate) fn job_design(decl: &ast::JobDecl) -> JobDesign {
    JobDesign {
        id: decl.id.as_str().into(),
        name: decl.name.clone(),
        kind: decl.kind,
        weight: decl.weight,
        player_filter: decl.player_filter.clone(),
        items: decl.items.iter().map(|id| id.as_str().into()).collect(),
        item_category: decl.category.map(super::item_category),
        qty: decl.qty,
        targets: decl.targets.iter().map(ToString::to_string).collect(),
        reward_cr: decl.reward_cr.clone(),
    }
}

fn start_role(world: &CompiledWorld, decl: &ast::StartRoleDecl) -> Result<StartRole, String> {
    let cargo_body = match &decl.cargo {
        ast::CargoSpec::Ref(table) => &world.cargo_tables[table].body,
        ast::CargoSpec::Inline(body) => body,
    };
    start_role_of(decl, cargo_body)
}

/// The kit a start role of ranged or weighted cargo `body` previews: every
/// guaranteed entry and the credits at their least.
pub(crate) fn start_role_kit_preview(body: &ast::CargoBody, id: &str) -> Result<StartKit, String> {
    let stock = body
        .items
        .iter()
        .filter(|entry| entry.weight.is_none() && entry.qty.min > 0)
        .map(|entry| Ok((entry.item.as_str().into(), quantity(entry.qty.min, id)?)))
        .collect::<Result<Vec<_>, String>>()?;
    let stock = ShipInventoryStock::checked(stock)
        .map_err(|error| format!("start role '{id}': {error}"))?;
    let credits = body
        .credits
        .map(|range| quantity(range.min, id))
        .transpose()?
        .unwrap_or(0);
    Ok(StartKit { credits, stock })
}

/// The start role of `decl`, whose cargo is `cargo_body`. Exact cargo is the
/// kit; ranged or weighted cargo is a table rolled at New Game, and the kit
/// previews its guaranteed part.
pub(crate) fn start_role_of(
    decl: &ast::StartRoleDecl,
    cargo_body: &ast::CargoBody,
) -> Result<StartRole, String> {
    let id = decl.id.as_str();
    let icon = RoleIconType::from_keyword(&decl.icon)
        .ok_or_else(|| format!("start role '{id}': unknown icon '{}'", decl.icon))?;
    let difficulty = StartRoleDifficultyType::from_stars(decl.difficulty).ok_or_else(|| {
        format!(
            "start role '{id}': difficulty {} is not 1, 2 or 3",
            decl.difficulty
        )
    })?;
    let bounds = |range: ast::IntRange| -> Result<(u32, u32), String> {
        Ok((quantity(range.min, id)?, quantity(range.max, id)?))
    };
    let is_exact = cargo_body
        .credits
        .is_none_or(|range| range.min == range.max)
        && cargo_body
            .items
            .iter()
            .all(|entry| entry.weight.is_none() && entry.qty.min == entry.qty.max);
    let (kit, cargo) = if is_exact {
        let stock = cargo_body
            .items
            .iter()
            .map(|entry| Ok((entry.item.as_str().into(), quantity(entry.qty.min, id)?)))
            .collect::<Result<Vec<_>, String>>()?;
        let stock = ShipInventoryStock::checked(stock)
            .map_err(|error| format!("start role '{id}': {error}"))?;
        let credits = cargo_body
            .credits
            .map(|range| quantity(range.min, id))
            .transpose()?
            .unwrap_or(0);
        (StartKit { credits, stock }, None)
    } else {
        let items = cargo_body
            .items
            .iter()
            .map(|entry| {
                Ok(CargoItemEntry {
                    item: entry.item.as_str().into(),
                    qty: bounds(entry.qty)?,
                    weight: entry.weight,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let table = CargoDesign {
            id: CargoDesignId::from(format!("{id}/cargo").as_str()),
            items,
            credits: cargo_body.credits.map(bounds).transpose()?,
            rolls: cargo_body.rolls,
        };
        (start_role_kit_preview(cargo_body, id)?, Some(table))
    };
    let mut research_grants = Vec::new();
    for grant in &decl.grants {
        match (grant.name.as_str(), grant.arg("research", 0)) {
            ("grant_research", Some(ast::CallArgValue::SlashId(node))) => {
                research_grants.push(node.as_str().into())
            }
            _ => {
                return Err(format!(
                    "start role '{id}': unsupported grant '{}'",
                    grant.name
                ))
            }
        }
    }
    let steps = decl
        .goal
        .steps
        .iter()
        .map(|step| {
            Ok(RoleGoalStep {
                id: step.id.as_str().into(),
                job: step.job.as_str().into(),
                count: quantity(step.count, id)?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(StartRole {
        id: id.into(),
        name: decl.name.clone(),
        icon,
        difficulty,
        about: decl.description.clone(),
        hull: decl.ship.as_str().into(),
        style: decl.style.to_string(),
        kit,
        cargo,
        goal: RoleGoal {
            title: decl.goal.title.clone(),
            steps,
        },
        research_grants,
        lore: decl.lore.clone(),
    })
}

pub(crate) fn palette(decl: &ast::FactionProfileDecl) -> Result<FactionPaletteConfig, String> {
    let spec = |name| {
        decl.roles
            .get(name)
            .ok_or_else(|| format!("faction profile '{}': missing {name} role", decl.id))
    };
    let role = |name| {
        let spec = spec(name)?;
        Ok::<_, String>(StylePalette {
            top: finish(&decl.id, &spec.top)?,
            wall: finish(&decl.id, &spec.wall)?,
        })
    };
    let style = |name| spec(name).map(|spec| spec.style.to_string());
    Ok(FactionPaletteConfig {
        id: decl.id.as_str().into(),
        name: decl.name.clone(),
        roles: PaletteRolesConfig {
            civilian: role("civilian")?,
            industrial: role("industrial")?,
            scavenger: role("scavenger")?,
            armored: role("armored")?,
            station: role("station")?,
        },
        styles: PaletteRoleStylesConfig {
            civilian: style("civilian")?,
            industrial: style("industrial")?,
            scavenger: style("scavenger")?,
            armored: style("armored")?,
            station: style("station")?,
        },
    })
}

/// The runtime scenario of a `.nova` scenario. Without `designs`, rules
/// and actions that need a linked catalog cannot be lowered.
pub(crate) fn scenario(
    designs: Option<&scenario::Designs<'_>>,
    decl: &ast::ScenarioDecl,
) -> Result<ScenarioConfig, String> {
    let fail = |what: &'static str| {
        move |error: String| format!("scenario '{}': {what}: {error}", decl.id)
    };
    if designs.is_none() {
        if let Some(handler) = decl
            .handlers
            .iter()
            .find(|handler| nova_lang::compile::is_scenario_engine_handler(handler))
        {
            return Err(fail("handler")(format!(
                "engine `on {}` at {} requires a compiled bundle",
                handler.event, handler.span
            )));
        }
    }
    let world = scenario::bridged::<ScenarioWorldType>(&decl.world).map_err(fail("world"))?;
    if let (Some(designs), ScenarioWorldType::Generated(config)) = (designs, &world) {
        if let Some(id) = &config.loot_table {
            designs
                .cargo
                .canister_loot(id, designs.items)
                .map_err(fail("world"))?;
        }
    }
    let mut config = ScenarioConfig::new(
        decl.id.to_string(),
        decl.name.clone(),
        AssetRef::from(decl.cubemap.clone()),
        world,
    );
    if let Some(brightness) = decl.skybox_brightness {
        config.skybox_brightness = brightness as f32;
    }
    config.thumbnail = decl.thumbnail.clone().map(AssetRef::from);
    config.keys.clone_from(&decl.keys);
    config.music = decl
        .music
        .as_ref()
        .map(scenario::bridged)
        .transpose()
        .map_err(fail("music"))?;
    config.watches = decl
        .watches
        .iter()
        .map(|watch| {
            nova_lang::value::from_value(watch, scenario::SCENARIO_SURFACE)
                .map_err(|error| fail("watch")(error.to_string()))
        })
        .collect::<Result<_, String>>()?;
    config.events = scenario::events(designs, decl)?;
    config.description.clone_from(&decl.description);
    config.role = match decl.role.as_str() {
        "chapter" => ScenarioRole::Chapter,
        "backdrop" => ScenarioRole::Backdrop,
        "lesson" => ScenarioRole::Lesson,
        role => return Err(format!("scenario '{}': unknown role '{role}'", decl.id)),
    };
    Ok(config)
}

fn quantity(count: u64, id: &str) -> Result<u32, String> {
    u32::try_from(count)
        .map_err(|_| format!("'{id}': quantity {count} exceeds the live registry limit"))
}

fn vec3(v: [f64; 3]) -> Vec3 {
    Vec3::from_array(v.map(|axis| axis as f32))
}

/// The live section config of a `.nova` section dressed by its RON
/// presentation.
///
/// # Errors
/// Refuses a presentation of another kind, a rig pivot role or muzzle id the
/// `.nova` section does not tune, and a `.nova` pivot role or muzzle id the
/// rig does not have.
pub(crate) fn section(
    decl: &ast::SectionDecl,
    presentation: &SectionPresentation,
) -> Result<SectionConfig, String> {
    let id = &decl.id;
    let collider = match decl.collider {
        ast::ColliderShape::Cuboid(size) => SectionCollider::Cuboid { size: vec3(size) },
        ast::ColliderShape::Sphere(radius) => SectionCollider::Sphere {
            radius: radius as f32,
        },
        ast::ColliderShape::Capsule { radius, length } => SectionCollider::Capsule {
            radius: radius as f32,
            length: length as f32,
        },
        ast::ColliderShape::Cylinder { radius, height } => SectionCollider::Cylinder {
            radius: radius as f32,
            height: height as f32,
        },
    };
    let link_points = match &decl.link_points {
        ast::LinkPointsSpec::Sockets(sockets) => sockets
            .iter()
            .map(|socket| LinkPoint {
                id: socket.id.clone(),
                position: vec3(socket.pos),
                normal: vec3(socket.normal),
            })
            .collect(),
        ast::LinkPointsSpec::AllSixFaces => unit_cube_link_points(),
    };
    let base = BaseSectionConfig {
        id: id.to_string(),
        name: decl.name.clone(),
        description: decl.description.clone(),
        health: decl.health as f32,
        density: decl.density as f32,
        collider: Some(collider),
        link_points,
        destroy_sound: presentation.destroy_sound.clone(),
        strip_yield: decl.strip_yield.map(|yield_| yield_ as f32),
        strip_keep: decl.strip_keep.as_ref().map(|id| id.as_str().into()),
        hide_in_editor: presentation.hide_in_editor,
        damage_effects: presentation.damage_effects.clone(),
        animations: presentation.animations.clone(),
    };
    let wrong_kind = || {
        format!(
            "section '{id}' is a `{}` but its presentation is a `{}`",
            decl.kind.keyword(),
            presentation.kind.keyword()
        )
    };
    let kind = match (&decl.kind, &presentation.kind) {
        (ast::SectionKind::Hull, SectionPresentationType::Hull(mesh)) => {
            SectionKind::Hull(HullSectionConfig {
                render_mesh: mesh.render_mesh.clone(),
                render_mesh_transform: mesh.render_mesh_transform,
            })
        }
        (ast::SectionKind::Thruster { magnitude }, SectionPresentationType::Thruster(art)) => {
            SectionKind::Thruster(ThrusterSectionConfig {
                magnitude: *magnitude as f32,
                render_mesh: art.mesh.render_mesh.clone(),
                render_mesh_transform: art.mesh.render_mesh_transform,
                loop_sound: art.loop_sound.clone(),
                exhaust: art.exhaust.clone(),
            })
        }
        (
            ast::SectionKind::Controller {
                torque,
                steering_lag_secs,
            },
            SectionPresentationType::Controller(mesh),
        ) => SectionKind::Controller(ControllerSectionConfig {
            steering_lag: *steering_lag_secs as f32,
            max_torque: *torque as f32,
            render_mesh: mesh.render_mesh.clone(),
            render_mesh_transform: mesh.render_mesh_transform,
        }),
        (
            ast::SectionKind::Turret {
                ammo,
                muzzle_speed_mps,
                range_m,
                damage,
                damage_type,
                magazine,
                pivots,
                muzzles,
            },
            SectionPresentationType::Turret(art),
        ) => {
            let (ammunition, reload) = magazine_config(magazine);
            SectionKind::Turret(TurretSectionConfig {
                ammo: ammo.as_str().into(),
                root: turret_rig(id, &art.rig, pivots, muzzles)?,
                muzzle_speed: MetersPerSecond(*muzzle_speed_mps as f32),
                projectile_lifetime: (range_m / muzzle_speed_mps) as f32,
                bullet_damage: *damage as f32,
                bullet_kind: match damage_type {
                    ast::BulletDamageType::Kinetic => DamageType::Kinetic,
                    ast::BulletDamageType::Pierce => DamageType::Pierce,
                },
                projectile_render_mesh: art.projectile_render_mesh.clone(),
                fire_sound: art.fire_sound.clone(),
                dry_fire_sound: art.dry_fire_sound.clone(),
                stow_open_sound: art.stow_open_sound.clone(),
                stow_close_sound: art.stow_close_sound.clone(),
                ammunition,
                reload,
            })
        }
        (
            ast::SectionKind::Torpedo {
                ammo,
                rpm,
                launch_speed_mps,
                lifetime_secs,
                acceleration_mps2,
                burn_secs,
                arm_secs,
                arm_distance_m,
                ignition_delay_secs,
                nav_constant,
                blast_radius_m,
                blast_damage,
                health,
                weave_angle_deg,
                weave_rate_deg_s,
                magazine,
            },
            SectionPresentationType::Torpedo(art),
        ) => {
            let (ammunition, reload) = magazine_config(magazine);
            SectionKind::Torpedo(TorpedoSectionConfig {
                ammo: ammo.as_str().into(),
                render_mesh: art.mesh.render_mesh.clone(),
                render_mesh_transform: art.mesh.render_mesh_transform,
                projectile_render_mesh: art.projectile_render_mesh.clone(),
                spawn_offset: art.spawn_offset,
                spawn_rotation: art.spawn_rotation,
                spawn_recess: art.spawn_recess,
                fire_rate: (rpm / 60.0) as f32,
                spawner_speed: MetersPerSecond(*launch_speed_mps as f32),
                projectile_lifetime: *lifetime_secs as f32,
                arm_time: *arm_secs as f32,
                arm_distance: Meters(*arm_distance_m as f32),
                ignition_delay: *ignition_delay_secs as f32,
                nav_constant: *nav_constant as f32,
                blast_radius: Meters(*blast_radius_m as f32),
                blast_damage: *blast_damage as f32,
                blast_effect: art.blast_effect.clone(),
                launch_effect: art.launch_effect.clone(),
                launch_sound: art.launch_sound.clone(),
                door_sound: art.door_sound.clone(),
                detonation_sound: art.detonation_sound.clone(),
                dud_sound: art.dud_sound.clone(),
                intercept_sound: art.intercept_sound.clone(),
                ignition_sound: art.ignition_sound.clone(),
                reload_sound: art.reload_sound.clone(),
                projectile_health: *health as f32,
                torpedo_type: TorpedoTypeConfig {
                    name: art.torpedo_name.clone(),
                    tint: art.torpedo_tint,
                    acceleration: MetersPerSecondSquared(*acceleration_mps2 as f32),
                    burn_time: *burn_secs as f32,
                    weave_angle: weave_angle_deg.to_radians() as f32,
                    weave_rate: weave_rate_deg_s.to_radians() as f32,
                },
                ammunition,
                reload,
            })
        }
        (
            ast::SectionKind::Railgun {
                ammo,
                charge_secs,
                speed_mps,
                range_m,
                damage,
                power,
                rake_radius_m,
                recoil,
                magazine,
            },
            SectionPresentationType::Railgun(art),
        ) => {
            let (ammunition, reload) = magazine_config(magazine);
            SectionKind::Railgun(RailgunSectionConfig {
                ammo: ammo.as_str().into(),
                render_mesh: art.mesh.render_mesh.clone(),
                render_mesh_transform: art.mesh.render_mesh_transform,
                muzzle_offset: art.muzzle_offset,
                charge_seconds: *charge_secs as f32,
                slug_speed: MetersPerSecond(*speed_mps as f32),
                slug_damage: *damage as f32,
                slug_power: *power as f32,
                rake_radius: rake_radius_m.map(|radius| Meters(radius as f32)),
                slug_lifetime: (range_m / speed_mps) as f32,
                recoil_impulse: *recoil as f32,
                fire_sound: art.fire_sound.clone(),
                charge_sound: art.charge_sound.clone(),
                reload_sound: art.reload_sound.clone(),
                impact_sound: art.impact_sound.clone(),
                ammunition,
                reload,
            })
        }
        (
            ast::SectionKind::Docking {
                capture_radius_m,
                capture_angle_deg,
                max_speed_mps,
                max_angular_speed_deg_s,
            },
            SectionPresentationType::Docking(art),
        ) => SectionKind::Docking(DockingSectionConfig {
            render_mesh: art.mesh.render_mesh.clone(),
            render_mesh_transform: art.mesh.render_mesh_transform,
            clamp_sound: art.clamp_sound.clone(),
            release_sound: art.release_sound.clone(),
            capture_distance: Meters(*capture_radius_m as f32),
            capture_angle: *capture_angle_deg as f32,
            maximum_relative_speed: MetersPerSecond(*max_speed_mps as f32),
            maximum_relative_angular_speed: *max_angular_speed_deg_s as f32,
        }),
        (
            ast::SectionKind::CargoIntake {
                reach_m,
                pull_speed_mps,
                capture_gap_m,
                aperture_width_m,
                aperture_height_m,
                eject_speed_mps,
            },
            SectionPresentationType::CargoIntake(art),
        ) => SectionKind::CargoIntake(CargoIntakeSectionConfig {
            render_mesh: art.render_mesh.clone(),
            render_mesh_transform: art.render_mesh_transform,
            canister_mesh: art.canister_mesh.clone(),
            door_sound: art.door_sound.clone(),
            eject_sound: art.eject_sound.clone(),
            take_sound: art.take_sound.clone(),
            capture_gap: Meters(*capture_gap_m as f32),
            aperture_width: Meters(*aperture_width_m as f32),
            aperture_height: Meters(*aperture_height_m as f32),
            eject_speed: MetersPerSecond(*eject_speed_mps as f32),
            pull_range: Meters(*reach_m as f32),
            pull_speed: MetersPerSecond(*pull_speed_mps as f32),
        }),
        (
            ast::SectionKind::Mining {
                range_m,
                pulse_interval_secs,
                carve_radius_cells,
            },
            SectionPresentationType::Mining(art),
        ) => SectionKind::Mining(MiningSectionConfig {
            render_mesh: art.render_mesh.clone(),
            render_mesh_transform: art.render_mesh_transform,
            pulse_sound: art.pulse_sound.clone(),
            refusal_sound: art.refusal_sound.clone(),
            door_open_sound: art.door_open_sound.clone(),
            door_close_sound: art.door_close_sound.clone(),
            reach: Meters(*range_m as f32),
            pulse_interval_seconds: *pulse_interval_secs as f32,
            carve_radius_cells: *carve_radius_cells as f32,
        }),
        _ => return Err(wrong_kind()),
    };
    Ok(SectionConfig { base, kind })
}

/// The input class of a `.nova` section kind, which picks its default
/// player bindings.
fn section_class(kind: &ast::SectionKind) -> SectionClass {
    match kind {
        ast::SectionKind::Hull => SectionClass::Hull,
        ast::SectionKind::Thruster { .. } => SectionClass::Thruster,
        ast::SectionKind::Controller { .. } => SectionClass::Controller,
        ast::SectionKind::Turret { .. } => SectionClass::Turret,
        ast::SectionKind::Torpedo { .. } => SectionClass::Torpedo,
        ast::SectionKind::Railgun { .. } => SectionClass::Railgun,
        ast::SectionKind::Docking { .. } => SectionClass::Docking,
        ast::SectionKind::CargoIntake { .. } => SectionClass::CargoIntake,
        ast::SectionKind::Mining { .. } => SectionClass::Mining,
    }
}

fn magazine_config(magazine: &ast::Magazine) -> (AmmoCapacity, ReloadConfig) {
    match magazine {
        ast::Magazine::Unlimited => (AmmoCapacity::Unlimited, ReloadConfig::Disabled),
        ast::Magazine::Limited { capacity, reload } => (
            AmmoCapacity::Limited(*capacity),
            reload.as_ref().map_or(ReloadConfig::Disabled, |batch| {
                ReloadConfig::Batch(SectionReloadConfig {
                    delay: batch.delay_secs as f32,
                    amount: batch.amount,
                })
            }),
        ),
    }
}

/// The live turret joint tree: the rig's geometry with each pivot tuned by
/// its `.nova` role and each muzzle by its `.nova` id. Every role and id on
/// either side must meet exactly one on the other.
fn turret_rig(
    id: &ast::SlashId,
    rig: &TurretRigJoint,
    pivots: &[ast::TurretPivotDecl],
    muzzles: &[ast::TurretMuzzleDecl],
) -> Result<TurretJoint, String> {
    fn unique<'a>(
        id: &ast::SlashId,
        what: &str,
        keys: impl Iterator<Item = &'a str>,
    ) -> Result<BTreeMap<&'a str, bool>, String> {
        let mut seen = BTreeMap::new();
        for key in keys {
            if seen.insert(key, false).is_some() {
                return Err(format!("section '{id}' tunes {what} `{key}` twice"));
            }
        }
        Ok(seen)
    }
    fn joint<'a>(
        id: &ast::SlashId,
        rig: &TurretRigJoint,
        pivots: &'a [ast::TurretPivotDecl],
        muzzles: &'a [ast::TurretMuzzleDecl],
        used_pivots: &mut BTreeMap<&'a str, bool>,
        used_muzzles: &mut BTreeMap<&'a str, bool>,
    ) -> Result<TurretJoint, String> {
        let (axis, speed, min, max) = match &rig.pivot {
            None => (None, default_joint_speed(), None, None),
            Some(pivot) => {
                let tuned = pivots
                    .iter()
                    .find(|decl| decl.role == pivot.role)
                    .ok_or_else(|| {
                        format!(
                            "section '{id}': the rig pivot role `{}` has no `.nova` \
                             `pivot(role = \"{}\", ...)`",
                            pivot.role, pivot.role
                        )
                    })?;
                if used_pivots.insert(tuned.role.as_str(), true) == Some(true) {
                    return Err(format!(
                        "section '{id}': the rig has pivot role `{}` twice",
                        pivot.role
                    ));
                }
                let radians = |degrees: f64| degrees.to_radians() as f32;
                (
                    Some(pivot.axis),
                    radians(tuned.speed_deg_s),
                    tuned.min_deg.map(radians),
                    tuned.max_deg.map(radians),
                )
            }
        };
        let muzzle = rig
            .muzzle
            .as_ref()
            .map(|muzzle| {
                let tuned = muzzles
                    .iter()
                    .find(|decl| decl.id == muzzle.id)
                    .ok_or_else(|| {
                        format!(
                            "section '{id}': the rig muzzle `{}` has no `.nova` \
                             `muzzle(id = \"{}\", ...)`",
                            muzzle.id, muzzle.id
                        )
                    })?;
                if used_muzzles.insert(tuned.id.as_str(), true) == Some(true) {
                    return Err(format!(
                        "section '{id}': the rig has muzzle `{}` twice",
                        muzzle.id
                    ));
                }
                Ok(MuzzleConfig {
                    id: muzzle.id.clone(),
                    fire_rate: (tuned.rpm / 60.0) as f32,
                    muzzle_effect: muzzle.muzzle_effect.clone(),
                })
            })
            .transpose()?;
        let children = rig
            .children
            .iter()
            .map(|child| joint(id, child, pivots, muzzles, used_pivots, used_muzzles))
            .collect::<Result<_, _>>()?;
        Ok(TurretJoint {
            offset: rig.offset,
            axis,
            speed,
            min,
            max,
            render_mesh: rig.render_mesh.clone(),
            render_mesh_transform: rig.render_mesh_transform,
            muzzle,
            name: rig.name.clone(),
            children,
        })
    }
    let mut used_pivots = unique(id, "pivot role", pivots.iter().map(|p| p.role.as_str()))?;
    let mut used_muzzles = unique(id, "muzzle", muzzles.iter().map(|m| m.id.as_str()))?;
    let root = joint(
        id,
        rig,
        pivots,
        muzzles,
        &mut used_pivots,
        &mut used_muzzles,
    )?;
    for (what, used) in [("pivot role", &used_pivots), ("muzzle", &used_muzzles)] {
        if let Some((key, _)) = used.iter().find(|(_, used)| !**used) {
            return Err(format!(
                "section '{id}' tunes {what} `{key}` that its presentation rig does not have"
            ));
        }
    }
    Ok(root)
}

/// The recipe a `.nova` declaration authors, as live crafting runs it: one
/// output; an item output takes a finite, positive duration, a section output
/// makes one section.
pub(crate) fn recipe_design(recipe: &ast::RecipeDecl) -> Result<RecipeDesign, String> {
    let [output] = recipe.outputs.as_slice() else {
        return Err(format!(
            "recipe '{}': live crafting requires one output",
            recipe.id
        ));
    };
    let inputs = recipe
        .inputs
        .iter()
        .map(|(id, count)| {
            Ok((
                ItemDesignId::from(id.as_str()),
                quantity(*count, id.as_str())?,
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let (output, duration_secs) = match output.kind {
        ast::RecipeOutputKind::Item => {
            let duration = recipe
                .duration_secs
                .map(|secs| secs as f32)
                .filter(|secs| secs.is_finite() && *secs > 0.0)
                .ok_or_else(|| {
                    format!(
                        "recipe '{}': live item crafting requires a finite, positive duration",
                        recipe.id
                    )
                })?;
            (
                RecipeOutput::Item(
                    output.id.as_str().into(),
                    quantity(output.count, output.id.as_str())?,
                ),
                Some(duration),
            )
        }
        ast::RecipeOutputKind::Section => {
            if output.count != 1 {
                return Err(format!(
                    "section '{}': live assembly requires one recipe producing one section",
                    output.id
                ));
            }
            (
                RecipeOutput::Section(output.id.as_str().into()),
                recipe.duration_secs.map(|secs| secs as f32),
            )
        }
    };
    Ok(RecipeDesign {
        id: recipe.id.as_str().into(),
        inputs,
        output,
        duration_secs,
    })
}

pub(crate) fn research(node: &ast::ResearchDecl) -> Result<ResearchNodeDesign, String> {
    let costs = node
        .cost
        .iter()
        .map(|line| {
            Ok(ResearchCostLine {
                item: ItemDesignId::from(line.item.as_str()),
                count: quantity(line.count, line.item.as_str())?,
                duration_secs: line.duration_secs as f32,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    let effects = node
        .effects
        .iter()
        .map(research_effect)
        .collect::<Result<_, _>>()?;
    Ok(ResearchNodeDesign {
        id: node.id.as_str().into(),
        name: node.name.clone(),
        about: node.description.clone(),
        needs: node.needs.iter().map(|id| id.as_str().into()).collect(),
        costs,
        effects,
        repeats: node.repeats,
        repeat_scale: node.repeat_scale.clone(),
    })
}

fn research_effect(call: &ast::CallExpr) -> Result<ResearchEffectType, String> {
    use ast::CallArgValue::{Ident, Percent, SlashId};
    let bad = |expected| format!("{} at {}: expected {expected}", call.name, call.span);
    let percent = |arg: Option<&ast::CallArgValue>| match arg {
        Some(Percent(value))
            if value.fract() == 0.0
                && *value >= f64::from(i32::MIN)
                && *value <= f64::from(i32::MAX) =>
        {
            Ok(*value as i32)
        }
        _ => Err(bad("a whole percentage")),
    };
    match call.name.as_str() {
        "unlock_recipe" if call.args.len() == 1 => match call.arg("recipe", 0) {
            Some(SlashId(recipe)) => Ok(ResearchEffectType::UnlockRecipe(recipe.as_str().into())),
            _ => Err(bad("a recipe ID")),
        },
        "mod_stat" | "approach_stat" if call.args.len() == 2 => {
            let Some(Ident(name)) = call.arg("stat", 0) else {
                return Err(bad("a research stat name"));
            };
            let stat = match name.as_str() {
                "craft_time" => ResearchStatType::CraftTime,
                "ammo_time" => ResearchStatType::AmmoTime,
                "research_time" => ResearchStatType::ResearchTime,
                "storage_cap" => ResearchStatType::StorageCap,
                "rail_recoil" => ResearchStatType::RailRecoil,
                "rail_reload" => ResearchStatType::RailReload,
                _ => return Err(format!("unknown research stat '{name}' at {}", call.span)),
            };
            let percent = percent(call.arg("percent", 1))?;
            if call.name == "mod_stat" {
                Ok(ResearchEffectType::Bonus { stat, percent })
            } else if (1..=99).contains(&percent) {
                Ok(ResearchEffectType::Approach {
                    stat,
                    percent: percent as u32,
                })
            } else {
                Err(bad("an approach percentage in 1..=99"))
            }
        }
        "salvage_recovery" if call.args.len() == 1 => {
            let percent = percent(call.arg("percent", 0))?;
            if !(1..=100).contains(&percent) {
                return Err(bad("a salvage recovery percentage in 1..=100"));
            }
            Ok(ResearchEffectType::SalvageRecovery {
                percent: percent as u32,
            })
        }
        "unlock_recipe" | "mod_stat" | "approach_stat" | "salvage_recovery" => {
            Err(bad("the correct number of research effect arguments"))
        }
        name => Err(format!("unknown research effect '{name}' at {}", call.span)),
    }
}

fn finish(id: &ast::SlashId, surface: &ast::SurfaceFinish) -> Result<SurfaceFinish, String> {
    let color = Srgba::hex(&surface.color).map_err(|error| format!("'{id}': {error}"))?;
    Ok(SurfaceFinish {
        color: Color::LinearRgba(color.into()),
        roughness: surface.roughness as f32,
        metallic: surface.metallic as f32,
    })
}

/// The design of a `.nova` ship or station (`kind`), with a voice from the
/// presentation of its id.
fn hull(
    decl: &ast::HullBlueprintDecl,
    kind: &str,
    presentations: &BTreeMap<&str, &ShipPresentation>,
) -> Result<ShipDesign, String> {
    let presentation = presentations.get(decl.id.as_str()).ok_or_else(|| {
        format!(
            "ERR[missing_ship_presentation]: {kind} '{}' has no `ShipPresentation` with its \
             id",
            decl.id
        )
    })?;
    Ok(hull_design(decl, presentation))
}

/// The design a `.nova` hull blueprint and its voice presentation compose to. A
/// rotation reads as YXZ Euler degrees.
pub(crate) fn hull_design(
    decl: &ast::HullBlueprintDecl,
    presentation: &ShipPresentation,
) -> ShipDesign {
    ShipDesign {
        sections: decl
            .sections
            .iter()
            .map(|placed| {
                let [x, y, z] = placed.rot.map(|axis| (axis as f32).to_radians());
                SpaceshipSectionConfig {
                    id: placed.id.clone(),
                    position: vec3(placed.pos),
                    rotation: Quat::from_euler(EulerRot::YXZ, y, x, z),
                    source: SectionSource::prototype(placed.section.as_str()),
                }
            })
            .collect(),
        voice: presentation.voice(),
        prop: decl.prop,
    }
}

pub(crate) fn encounter(decl: &ast::EncounterDecl) -> Result<EncounterDesign, String> {
    use ast::CallArgValue::{Ident, SlashId, Str};
    let player = match &decl.player_filter {
        Ident(id) if id == "any" => EncounterPlayerType::Any,
        Ident(id) if id == "armed" => EncounterPlayerType::Armed,
        _ => {
            return Err(format!(
                "encounter '{}': expected 'any' or 'armed' player_filter",
                decl.id
            ))
        }
    };
    let parse_overrides = || -> Result<EncounterSpawnOverrides, String> {
        let mut overrides = EncounterSpawnOverrides::default();
        for arg in &decl.kind.args {
            match (arg.name.as_deref(), &arg.value) {
                (Some("ship"), SlashId(id)) => overrides.ship = Some(id.to_string()),
                (Some("style"), SlashId(id)) => overrides.style = Some(id.to_string()),
                (Some("cargo"), SlashId(id)) => overrides.cargo = Some(id.as_str().into()),
                (name, _) => {
                    return Err(format!(
                        "encounter '{}': unsupported {} argument '{}'",
                        decl.id,
                        decl.kind.name,
                        name.unwrap_or("<positional>")
                    ));
                }
            }
        }
        Ok(overrides)
    };
    let kind = match decl.kind.name.as_str() {
        "ambush" => EncounterType::Ambush(parse_overrides()?),
        "derelict" => EncounterType::Derelict(parse_overrides()?),
        "hail" => {
            let job = match decl.kind.arg("job", 0) {
                Some(Ident(id)) if id == "distress" => HailJobType::Distress,
                Some(Ident(id)) if id == "supply" => HailJobType::Supply,
                _ => {
                    return Err(format!(
                        "encounter '{}': expected 'distress' or 'supply' hail job",
                        decl.id
                    ))
                }
            };
            let Some(Str(line)) = decl.kind.arg("line", 1) else {
                return Err(format!("encounter '{}': expected a hail line", decl.id));
            };
            EncounterType::Hail {
                job,
                line: line.clone(),
            }
        }
        name => return Err(format!("encounter '{}': unknown kind '{name}'", decl.id)),
    };
    Ok(EncounterDesign {
        id: decl.id.as_str().into(),
        weight: decl.weight,
        player,
        kind,
    })
}
