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

mod scenario;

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

/// Builds live registry content and dispatched global handlers from a
/// compiled `.nova` world.
///
/// # Errors
/// Returns the first declaration that cannot be represented in a live registry
/// or lowered for the scenario dispatcher.
pub fn project(world: &CompiledWorld) -> Result<Projection<'_>, ProjectionError<'_>> {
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
                let config = section(decl);
                let id = config.base.id.as_str();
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
    for decl in world.styles.values() {
        let source = world.named_source("style", decl.id.as_str());
        content.push(wrap(source, style(decl).map(Content::Style))?);
    }
    for decl in world.ships.values() {
        let source = world.named_source("ship", decl.id.as_str());
        content.push(ProjectedContent {
            content: Content::Ship(ShipDesignPrototype {
                id: decl.id.as_str().into(),
                name: decl.name.clone(),
                design: hull(decl),
            }),
            source,
        });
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
                let hull = hull(decl);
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
    for decl in world.scenarios.values() {
        let source = world.named_source("scenario", decl.id.as_str());
        content.push(wrap(
            source,
            scenario(world, &stations, &cargo, decl).map(Content::Scenario),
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
            let config = scenario::global_event(world, &stations, &cargo, handler)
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
    config.events = scenario::events(world, stations, cargo, decl)?;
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

fn section(decl: &ast::SectionDecl) -> SectionConfig {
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
        id: decl.id.to_string(),
        name: decl.name.clone(),
        description: decl.description.clone(),
        health: decl.health as f32,
        density: decl.density as f32,
        collider: Some(collider),
        link_points,
        destroy_sound: decl.destroy_sound.clone().map(AssetRef::from),
        strip_yield: decl.strip_yield.map(|yield_| yield_ as f32),
        strip_keep: decl.strip_keep.as_ref().map(|id| id.as_str().into()),
        ..default()
    };
    let render_mesh = decl.render_mesh.clone().map(AssetRef::from);
    let kind = match &decl.kind {
        ast::SectionKind::Hull => SectionKind::Hull(HullSectionConfig {
            render_mesh,
            ..default()
        }),
        ast::SectionKind::Thruster { magnitude } => SectionKind::Thruster(ThrusterSectionConfig {
            render_mesh,
            magnitude: *magnitude as f32,
            ..default()
        }),
        ast::SectionKind::Controller { torque } => {
            SectionKind::Controller(ControllerSectionConfig {
                render_mesh,
                max_torque: *torque as f32,
                ..default()
            })
        }
        ast::SectionKind::Turret { ammo, rpm, range_m } => {
            let mut cfg = TurretSectionConfig {
                ammo: ammo.as_str().into(),
                ..default()
            };
            cfg.root.render_mesh = render_mesh;
            cfg.projectile_lifetime = *range_m as f32 / cfg.muzzle_speed.0;
            fn rate(joint: &mut TurretJoint, rounds_per_sec: f32) {
                if let Some(muzzle) = &mut joint.muzzle {
                    muzzle.fire_rate = rounds_per_sec;
                }
                for child in &mut joint.children {
                    rate(child, rounds_per_sec);
                }
            }
            rate(&mut cfg.root, *rpm as f32 / 60.0);
            SectionKind::Turret(cfg)
        }
        ast::SectionKind::Torpedo { ammo, range_m } => {
            let mut cfg = TorpedoSectionConfig {
                ammo: ammo.as_str().into(),
                render_mesh,
                ..default()
            };
            cfg.projectile_lifetime = *range_m as f32 / cfg.torpedo_type.max_speed.0;
            SectionKind::Torpedo(cfg)
        }
        ast::SectionKind::Railgun { ammo, speed_mps } => {
            SectionKind::Railgun(RailgunSectionConfig {
                ammo: ammo.as_str().into(),
                render_mesh,
                slug_speed: MetersPerSecond(*speed_mps as f32),
                ..default()
            })
        }
        ast::SectionKind::Docking { capture_radius_m } => {
            SectionKind::Docking(DockingSectionConfig {
                render_mesh,
                capture_distance: Meters(*capture_radius_m as f32),
                ..default()
            })
        }
        ast::SectionKind::CargoIntake { reach_m } => {
            SectionKind::CargoIntake(CargoIntakeSectionConfig {
                render_mesh: render_mesh.unwrap_or_default(),
                render_mesh_transform: None,
                canister_mesh: default(),
                door_sound: default(),
                eject_sound: default(),
                take_sound: default(),
                capture_gap: Meters((*reach_m as f32 * 0.25).min(2.0)),
                aperture_width: Meters(8.0),
                aperture_height: Meters(8.0),
                eject_speed: MetersPerSecond(10.0),
                pull_range: Meters(*reach_m as f32),
                pull_speed: MetersPerSecond(10.0),
            })
        }
        ast::SectionKind::Mining { range_m } => SectionKind::Mining(MiningSectionConfig {
            render_mesh: render_mesh.unwrap_or_default(),
            render_mesh_transform: None,
            pulse_sound: default(),
            refusal_sound: default(),
            door_open_sound: default(),
            door_close_sound: default(),
            reach: Meters(*range_m as f32),
            pulse_interval_seconds: 1.0,
            carve_radius_cells: 1.0,
        }),
    };
    SectionConfig { base, kind }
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

fn style(decl: &ast::StyleDecl) -> Result<ShipStyleConfig, String> {
    let link = || GreebleLinkDesignId::from("plate");
    let greebles = decl
        .greeble_rules
        .iter()
        .map(|(id, rule)| GreebleConfig {
            id: id.as_str().into(),
            fixture: rule.fixture.clone(),
            weight: rule.weight as f32,
            rotate: GreebleRotateType::None,
            max_count: rule.max_count,
            link_points: GreebleLinkPoints {
                up: link(),
                right: link(),
                down: link(),
                left: link(),
            },
            near: rule
                .min_spacing
                .filter(|&spacing| spacing > 1)
                .map(|spacing| GreebleNearConfig {
                    greebles: vec![id.as_str().into()],
                    radius: spacing - 1,
                    factor: 0.0,
                })
                .into_iter()
                .collect(),
        })
        .collect();
    let style = ShipStyleConfig {
        id: decl.id.to_string(),
        name: decl.name.clone(),
        palette: StylePalette {
            top: finish(&decl.id, &decl.top)?,
            wall: finish(&decl.id, &decl.wall)?,
        },
        fixtures: decl
            .fixtures
            .iter()
            .map(|fixture| {
                let tint = match fixture.tint.as_str() {
                    "hull" => DecorTintType::Hull,
                    "baked" => DecorTintType::Baked,
                    _ => {
                        return Err(format!(
                            "style '{}': unknown tint '{}'",
                            decl.id, fixture.tint
                        ))
                    }
                };
                Ok(StyleFixtureConfig {
                    id: fixture.id.clone(),
                    model: fixture.model.as_str().into(),
                    health: fixture.health as f32,
                    collider: vec3(fixture.collider),
                    tint,
                })
            })
            .collect::<Result<_, String>>()?,
        greeble_rules: GreebleRules {
            greebles,
            link_types: vec![GreebleLinkConfig {
                id: link(),
                connects: vec![link()],
            }],
        },
    };
    style
        .compile_greebles()
        .map_err(|errors| format!("style '{}': {errors:?}", decl.id))?;
    Ok(style)
}

fn hull(decl: &ast::HullBlueprintDecl) -> ShipDesign {
    ShipDesign {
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
        ..default()
    }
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
