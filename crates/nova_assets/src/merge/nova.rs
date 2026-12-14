//! Project compiled `.nova` declarations into the live content registries.

use std::collections::{BTreeMap, BTreeSet};

use bevy::prelude::*;
use nova_events::units::prelude::{Meters, Meters3, MetersPerSecond};
use nova_gameplay::{asset_ref::AssetRef, prelude::*};
use nova_lang::{
    ast,
    compile::{
        global_handler_runner, hp_fraction_comparison, CompiledWorld, DeclarationSource,
        GlobalHandlerRunnerType,
    },
};
use nova_modding::prelude::Content;
use nova_scenario::prelude::*;
use nova_ship::prelude::*;

use super::overrides::{NovaDressable, Presentations};

mod scenario;
#[cfg(test)]
mod tests;

/// A live registry entry paired with the declaration that authored it.
pub struct ProjectedContent<'a> {
    /// Registry entry.
    pub content: Content,
    /// Declaration that produced the entry.
    pub source: &'a DeclarationSource,
}

/// Everything a compiled `.nova` world projects into the live game.
pub struct Projection<'a> {
    /// Registry entries, each with its declaration.
    pub content: Vec<ProjectedContent<'a>>,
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
/// RON presentation may dress.
pub fn dressable(world: &CompiledWorld) -> NovaDressable<'_> {
    NovaDressable {
        sections: world.sections.keys().map(|id| id.as_str()).collect(),
        asteroids: world.asteroids.keys().map(|id| id.as_str()).collect(),
        ships: world
            .ships
            .keys()
            .chain(world.stations.keys())
            .map(|id| id.as_str())
            .collect(),
    }
}

/// Builds live registry content and dispatched global handlers from a
/// compiled `.nova` world and the RON presentation of each of its sections,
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
    let wrap = |source, entry: Result<Content, String>| {
        entry
            .map(|content| ProjectedContent { content, source })
            .map_err(|message| ProjectionError { source, message })
    };
    for decl in world.cargo_tables.values() {
        let source = world.named_source("cargo", decl.id.as_str());
        content.push(wrap(
            source,
            (|| {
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
                Ok(Content::Cargo(CargoDesign {
                    id: decl.id.as_str().into(),
                    items,
                    credits: decl.body.credits.map(bounds).transpose()?,
                    rolls: decl.body.rolls,
                }))
            })(),
        )?);
    }
    let mut assembly = BTreeSet::new();
    let mut parts = BTreeSet::new();
    for recipe in world.recipes.values() {
        let source = world.named_source("recipe", recipe.id.as_str());
        content.push(wrap(
            source,
            (|| {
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
                let entry = match output.kind {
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
                        Content::Recipe(RecipeDesign {
                            id: recipe.id.as_str().into(),
                            inputs,
                            output: RecipeOutput::Item(
                                output.id.as_str().into(),
                                quantity(output.count, output.id.as_str())?,
                            ),
                            duration_secs: Some(duration),
                        })
                    }
                    ast::RecipeOutputKind::Section => {
                        if output.count != 1 || !assembly.insert(&output.id) {
                            return Err(format!(
                        "section '{}': live assembly requires one recipe producing one section",
                        output.id
                    ));
                        }
                        parts.extend(recipe.inputs.iter().map(|(item, _)| item));
                        Content::Recipe(RecipeDesign {
                            id: recipe.id.as_str().into(),
                            inputs,
                            output: RecipeOutput::Section(output.id.as_str().into()),
                            duration_secs: recipe.duration_secs.map(|secs| secs as f32),
                        })
                    }
                };
                Ok(entry)
            })(),
        )?);
    }

    let ammo: BTreeSet<_> = world
        .sections
        .values()
        .filter_map(|decl| match &decl.kind {
            ast::SectionKind::Turret { ammo, .. }
            | ast::SectionKind::Torpedo { ammo, .. }
            | ast::SectionKind::Railgun { ammo, .. } => Some(ammo),
            _ => None,
        })
        .collect();
    for item in world.items.values() {
        let mut design = super::nova_item_design(item, &world.anchor_prices);
        design.category = if parts.contains(&item.id) {
            ItemCategoryType::Parts
        } else if ammo.contains(&item.id) {
            ItemCategoryType::Ammo
        } else {
            ItemCategoryType::Material
        };
        let source = world.named_source("item", item.id.as_str());
        content.push(ProjectedContent {
            content: Content::Item(design),
            source,
        });
    }
    let items = GameItems::new(content.iter().filter_map(|entry| match &entry.content {
        Content::Item(item) => Some(item.clone()),
        _ => None,
    }));
    let recipes = GameRecipes::new(content.iter().filter_map(|entry| match &entry.content {
        Content::Recipe(recipe) => Some(recipe.clone()),
        _ => None,
    }));
    for decl in world.sections.values() {
        let source = world.named_source("section", decl.id.as_str());
        content.push(wrap(
            source,
            (|| {
                let presentation =
                    presentations
                        .sections
                        .get(decl.id.as_str())
                        .ok_or_else(|| {
                            format!(
                                "ERR[missing_section_presentation]: section '{}' has no RON \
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
                Ok(Content::Section(Box::new(config)))
            })(),
        )?);
    }
    for node in world.research.values() {
        let source = world.named_source("research", node.id.as_str());
        content.push(wrap(source, research(node).map(Content::ResearchNode))?);
    }
    for decl in world.ships.values() {
        let source = world.named_source("ship", decl.id.as_str());
        content.push(wrap(
            source,
            hull(decl, "ship", &presentations.ships).map(|design| {
                Content::Ship(ShipDesignPrototype {
                    id: decl.id.as_str().into(),
                    name: decl.name.clone(),
                    design,
                })
            }),
        )?);
    }
    let research = world
        .research
        .values()
        .filter(|node| world.research_advancement[&node.id] == 0.0)
        .map(|node| ResearchNodeDesignId::from(node.id.as_str()))
        .collect::<Vec<_>>();
    for decl in world.stations.values() {
        let source = world.named_source("station", decl.id.as_str());
        content.push(wrap(
            source,
            (|| {
                let hull = hull(decl, "station", &presentations.ships)?;
                Ok(Content::Station(StationDesignPrototype {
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
    for decl in world.jobs.values() {
        let source = world.named_source("job", decl.id.as_str());
        content.push(ProjectedContent {
            content: Content::Job(JobDesign {
                id: decl.id.as_str().into(),
                name: decl.name.clone(),
                kind: decl.kind,
                weight: decl.weight,
                player_filter: decl.player_filter.clone(),
                items: decl.items.iter().map(|id| id.as_str().into()).collect(),
                item_category: None,
                qty: decl.qty,
                targets: decl.targets.iter().map(ToString::to_string).collect(),
                reward_cr: decl.reward_cr.clone(),
            }),
            source,
        });
    }
    for decl in world.start_roles.values() {
        let source = world.named_source("start_role", decl.id.as_str());
        content.push(wrap(
            source,
            start_role(world, decl).map(Content::StartRole),
        )?);
    }
    for decl in world.faction_profiles.values() {
        let source = world.named_source("faction_profile", decl.id.as_str());
        content.push(wrap(source, palette(decl).map(Content::Palette))?);
    }
    let stations = GameStationDesigns(
        content
            .iter()
            .filter_map(|entry| match &entry.content {
                Content::Station(station) => Some(station.clone()),
                _ => None,
            })
            .collect(),
    );
    let mut cargo = GameCargoTables::new(content.iter().filter_map(|entry| match &entry.content {
        Content::Cargo(cargo) => Some(cargo.clone()),
        _ => None,
    }));
    cargo.constants = GameCargoConsts(world.cargo_consts.clone());
    for id in world.asteroids.keys() {
        if !presentations.asteroids.contains_key(id.as_str()) {
            return Err(ProjectionError {
                source: world.named_source("asteroid", id.as_str()),
                message: format!(
                    "ERR[missing_asteroid_presentation]: asteroid '{id}' has no RON \
                     `AsteroidPresentation` with its id"
                ),
            });
        }
    }
    for decl in world.scenarios.values() {
        let source = world.named_source("scenario", decl.id.as_str());
        content.push(wrap(
            source,
            scenario(world, &stations, &cargo, presentations, decl).map(Content::Scenario),
        )?);
    }
    for decl in world.encounters.values() {
        let source = world.named_source("encounter", decl.id.as_str());
        content.push(wrap(source, encounter(decl).map(Content::Encounter))?);
    }
    let mut consumables = BTreeSet::new();
    let mut global_events = Vec::new();
    for (index, handler) in world.global_events.iter().enumerate() {
        let source = world.global_event_source(index);
        if global_handler_runner(handler) == GlobalHandlerRunnerType::Dispatcher {
            let config = scenario::global_event(world, &stations, &cargo, presentations, handler)
                .map_err(|message| ProjectionError { source, message })?;
            global_events.push(GlobalEventHandler { index, config });
            continue;
        }
        if handler.event != "OnItemUsed" {
            continue;
        }
        // The compiler refuses every `OnItemUsed` handler this cannot
        // project (`global_handler_errors`), so a miss here is a compiler
        // and projection mismatch, never authoring to drop.
        let Some(design) = super::repair_consumable(handler) else {
            return Err(ProjectionError {
                source,
                message: "global `on OnItemUsed` is not a repair the runtime runs".to_string(),
            });
        };
        if !consumables.insert((&source.package, design.item.clone())) {
            return Err(ProjectionError {
                source,
                message: format!("the consumable '{}' is defined more than once", design.item),
            });
        }
        if let Some(message) = consumable_faults(&design, &items).into_iter().next() {
            return Err(ProjectionError { source, message });
        }
        content.push(ProjectedContent {
            content: Content::Consumable(design),
            source,
        });
    }
    for (target, rule) in &world.hull_repairs {
        content.push(ProjectedContent {
            content: Content::HullRepair(rule.clone()),
            source: world.named_source("hull_repair", &target.to_string()),
        });
    }
    Ok(Projection {
        content,
        global_events,
    })
}

fn start_role(world: &CompiledWorld, decl: &ast::StartRoleDecl) -> Result<StartRole, String> {
    let id = decl.id.as_str();
    let icon = match decl.icon.as_str() {
        "drill" => RoleIconType::Drill,
        "claw" => RoleIconType::Claw,
        "container" => RoleIconType::Container,
        "star" => RoleIconType::Star,
        "shield" => RoleIconType::Shield,
        "blades" => RoleIconType::Blades,
        icon => return Err(format!("start role '{id}': unknown icon '{icon}'")),
    };
    let cargo_body = match &decl.cargo {
        ast::CargoSpec::Ref(table) => &world.cargo_tables[table].body,
        ast::CargoSpec::Inline(body) => body,
    };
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
        let preview_stock = cargo_body
            .items
            .iter()
            .filter(|entry| entry.weight.is_none() && entry.qty.min > 0)
            .map(|entry| Ok((entry.item.as_str().into(), quantity(entry.qty.min, id)?)))
            .collect::<Result<Vec<_>, String>>()?;
        let preview_stock = ShipInventoryStock::checked(preview_stock)
            .map_err(|error| format!("start role '{id}': {error}"))?;
        let preview_credits = cargo_body
            .credits
            .map(|range| quantity(range.min, id))
            .transpose()?
            .unwrap_or(0);
        (
            StartKit {
                credits: preview_credits,
                stock: preview_stock,
            },
            Some(table),
        )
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
                job: step.job.as_str().into(),
                count: quantity(step.count, id)?,
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(StartRole {
        id: id.into(),
        name: decl.name.clone(),
        icon,
        about: decl.description.clone(),
        hull: decl.ship.as_str().into(),
        style: Some(decl.style.to_string()),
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

fn palette(decl: &ast::FactionProfileDecl) -> Result<FactionPaletteConfig, String> {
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
            station: Some(style("station")?),
        },
    })
}

fn scenario(
    world: &CompiledWorld,
    stations: &GameStationDesigns,
    cargo: &GameCargoTables,
    presentations: &Presentations<'_>,
    decl: &ast::ScenarioDecl,
) -> Result<ScenarioConfig, String> {
    use ast::CallArgValue::{Ident, Int, List};
    let bad_world = || {
        format!(
            "scenario '{}': unsupported world parameters in '{}'",
            decl.id, decl.world.name
        )
    };
    let world_config = match decl.world.name.as_str() {
        "void" if decl.world.args.len() == 1 => {
            let Some(List(features)) = decl.world.arg("interface", 0) else {
                return Err(bad_world());
            };
            let features = features
                .iter()
                .map(|feature| {
                    let Ident(name) = feature else {
                        return Err(bad_world());
                    };
                    match name.as_str() {
                        "map" => Ok(InterfaceFeatureType::Map),
                        "hull" => Ok(InterfaceFeatureType::Hull),
                        "inventory" => Ok(InterfaceFeatureType::Inventory),
                        "craft" => Ok(InterfaceFeatureType::Craft),
                        _ => Err(format!(
                            "scenario '{}': unsupported void feature '{name}'",
                            decl.id
                        )),
                    }
                })
                .collect::<Result<Vec<_>, String>>()?;
            ScenarioWorldType::Void(VoidWorldConfig {
                interface: features,
            })
        }
        "generated" if decl.world.args.len() <= 1 => {
            let seed = match decl.world.arg("seed", 0) {
                None if decl.world.args.is_empty() => None,
                Some(Int(seed)) => Some(u32::try_from(*seed).map_err(|_| bad_world())?),
                _ => return Err(bad_world()),
            };
            ScenarioWorldType::Generated(GeneratedWorldConfig {
                seed,
                bounds: None,
                extent: WorldExtentType::Unbounded,
            })
        }
        _ => return Err(bad_world()),
    };
    let mut config = ScenarioConfig::new(
        decl.id.to_string(),
        decl.name.clone(),
        AssetRef::from(decl.cubemap.clone()),
        world_config,
    );
    config.events = scenario::events(world, stations, cargo, presentations, decl)?;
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
fn section(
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
            .enumerate()
            .map(|(i, socket)| LinkPoint {
                id: format!("socket_{i}"),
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
                range_m,
                max_speed_mps,
                arm_secs,
                arm_distance_m,
                ignition_delay_secs,
                nav_constant,
                linear_damping,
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
                projectile_lifetime: (range_m / max_speed_mps) as f32,
                arm_time: *arm_secs as f32,
                arm_distance: Meters(*arm_distance_m as f32),
                ignition_delay: *ignition_delay_secs as f32,
                nav_constant: *nav_constant as f32,
                linear_damping: *linear_damping as f32,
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
                    max_speed: MetersPerSecond(*max_speed_mps as f32),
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

fn research(node: &ast::ResearchDecl) -> Result<ResearchNodeDesign, String> {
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

/// The design of a `.nova` ship or station (`kind`), voiced by the RON
/// presentation of its id.
fn hull(
    decl: &ast::HullBlueprintDecl,
    kind: &str,
    presentations: &BTreeMap<&str, &ShipPresentation>,
) -> Result<ShipDesign, String> {
    let presentation = presentations.get(decl.id.as_str()).ok_or_else(|| {
        format!(
            "ERR[missing_ship_presentation]: {kind} '{}' has no RON `ShipPresentation` with its \
             id",
            decl.id
        )
    })?;
    Ok(ShipDesign {
        sections: decl
            .sections
            .iter()
            .map(|placed| {
                let [x, y, z] = placed.rot.map(|axis| (axis as f32).to_radians());
                SpaceshipSectionConfig {
                    id: placed.id.clone().into(),
                    position: vec3(placed.pos),
                    rotation: Quat::from_euler(EulerRot::YXZ, y, x, z),
                    source: SectionSource::prototype(placed.section.as_str()),
                }
            })
            .collect(),
        presentation: presentation.config(),
    })
}

fn encounter(decl: &ast::EncounterDecl) -> Result<EncounterDesign, String> {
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
