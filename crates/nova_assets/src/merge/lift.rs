//! Lifts runtime designs back into `.nova` declarations.
//!
//! The projection (`super::nova`) turns compiled `.nova` declarations into
//! runtime designs. This module is its inverse for the authoring tools: the
//! base content builders and the editor hold runtime designs and write them
//! as `.nova` source. A lift keeps only what a declaration authors; derived
//! values (an anchor price) are not lifted.

use bevy::prelude::*;
use nova_gameplay::prelude::*;
use nova_lang::{
    ast::{self, Decl, ItemDecl, NovaFile, SlashId},
    lexer::Span,
};
use nova_modding::prelude::ContentDeclarationType;
use nova_ship::prelude::*;

use crate::draft::prelude::{AssetDraft, PaletteDraft, RoleCargoPools};

/// The `.nova` category of a runtime item category.
pub fn nova_item_category(category: ItemCategoryType) -> ast::ItemCategoryType {
    match category {
        ItemCategoryType::Raw => ast::ItemCategoryType::Raw,
        ItemCategoryType::Material => ast::ItemCategoryType::Material,
        ItemCategoryType::Repair => ast::ItemCategoryType::Repair,
        ItemCategoryType::Ammo => ast::ItemCategoryType::Ammo,
        ItemCategoryType::Medical => ast::ItemCategoryType::Medical,
        ItemCategoryType::Food => ast::ItemCategoryType::Food,
        ItemCategoryType::Parts => ast::ItemCategoryType::Parts,
        ItemCategoryType::Contraband => ast::ItemCategoryType::Contraband,
        ItemCategoryType::Research => ast::ItemCategoryType::Research,
    }
}

/// The `.nova` declaration of an item design, with its price stated.
pub fn nova_item_decl(item: &ItemDesign) -> ItemDecl {
    ItemDecl {
        id: SlashId::new(item.id.as_str()),
        name: item.name.clone(),
        description: item.about.clone(),
        category: nova_item_category(item.category),
        mass_g: u64::from(item.mass_g),
        target_price_cr: Some(u64::from(item.target_price_cr)),
        span: Span::default(),
    }
}

/// The item design a `.nova` declaration authors, or `None` when it states
/// no `target_price_cr`: the load derives that price from a recipe, and an
/// editor must not write the derived value back as authored.
pub fn authored_item_design(decl: &ItemDecl) -> Option<ItemDesign> {
    decl.target_price_cr
        .map(|price_cr| super::nova_item_design(decl, price_cr))
}

/// The `.nova` declaration of a cargo table.
pub fn nova_cargo_decl(cargo: &CargoDesign) -> ast::CargoDecl {
    ast::CargoDecl {
        id: SlashId::new(cargo.id.as_str()),
        body: cargo_body(cargo),
        span: Span::default(),
    }
}

/// The `.nova` `items + credits` body of a cargo table.
fn cargo_body(cargo: &CargoDesign) -> ast::CargoBody {
    let range = |(min, max): (u32, u32)| ast::IntRange {
        min: u64::from(min),
        max: u64::from(max),
    };
    ast::CargoBody {
        credits: cargo.credits.map(range),
        rolls: cargo.rolls,
        items: cargo
            .items
            .iter()
            .map(|entry| ast::CargoItemEntry {
                item: SlashId::new(entry.item.as_str()),
                qty: range(entry.qty),
                weight: entry.weight,
            })
            .collect(),
    }
}

/// The `.nova` declaration of a job design.
pub fn nova_job_decl(job: &JobDesign) -> ast::JobDecl {
    ast::JobDecl {
        id: SlashId::new(job.id.as_str()),
        name: job.name.clone(),
        kind: job.kind,
        weight: job.weight,
        player_filter: job.player_filter.clone(),
        items: job
            .items
            .iter()
            .map(|item| SlashId::new(item.as_str()))
            .collect(),
        category: job.item_category.map(nova_item_category),
        qty: job.qty,
        targets: job.targets.iter().map(SlashId::new).collect(),
        reward_cr: job.reward_cr.clone(),
        span: Span::default(),
    }
}

/// The `.nova` declaration of a start role, with its cargo inline, or why
/// `.nova` cannot declare it. A role with a cargo table previews the table's
/// guaranteed part as its kit, so a kit that differs from it is refused.
pub fn nova_start_role_decl(
    role: &nova_scenario::prelude::StartRole,
) -> Result<ast::StartRoleDecl, String> {
    let exact = |count: u32| ast::IntRange {
        min: u64::from(count),
        max: u64::from(count),
    };
    let body = match &role.cargo {
        Some(table) => {
            let body = cargo_body(table);
            let preview = super::nova::start_role_kit_preview(&body, role.id.as_str())?;
            if preview != role.kit {
                return Err(format!(
                    "start role '{}': its kit is not the guaranteed part of its cargo table",
                    role.id
                ));
            }
            body
        }
        None => ast::CargoBody {
            credits: (role.kit.credits > 0).then(|| exact(role.kit.credits)),
            rolls: 0,
            items: role
                .kit
                .stock
                .stacks()
                .map(|(item, count)| ast::CargoItemEntry {
                    item: SlashId::new(item.as_str()),
                    qty: exact(count),
                    weight: None,
                })
                .collect(),
        },
    };
    Ok(ast::StartRoleDecl {
        id: SlashId::new(role.id.as_str()),
        name: role.name.clone(),
        icon: role.icon.keyword().to_owned(),
        difficulty: role.difficulty.stars(),
        description: role.about.clone(),
        lore: role.lore.clone(),
        ship: SlashId::new(role.hull.as_str()),
        style: SlashId::new(&role.style),
        cargo: ast::CargoSpec::Inline(body),
        goal: ast::RoleGoal {
            title: role.goal.title.clone(),
            steps: role
                .goal
                .steps
                .iter()
                .map(|step| ast::GoalStep {
                    id: step.id.as_str().to_owned(),
                    count: u64::from(step.count),
                    job: SlashId::new(step.job.as_str()),
                })
                .collect(),
        },
        grants: role
            .research_grants
            .iter()
            .map(|node| {
                call(
                    "grant_research",
                    [ast::CallArgValue::SlashId(SlashId::new(node.as_str()))],
                )
            })
            .collect(),
        span: Span::default(),
    })
}

/// The `.nova` declaration of an encounter design.
pub fn nova_encounter_decl(encounter: &EncounterDesign) -> ast::EncounterDecl {
    let player = match encounter.player {
        EncounterPlayerType::Any => "any",
        EncounterPlayerType::Armed => "armed",
    };
    let spawn = |name: &str, overrides: &EncounterSpawnOverrides| {
        let EncounterSpawnOverrides { ship, style, cargo } = overrides;
        let named = |key: &str, id: Option<&str>| {
            id.map(|id| ast::CallArg {
                name: Some(key.to_owned()),
                value: ast::CallArgValue::SlashId(SlashId::new(id)),
            })
        };
        ast::CallExpr {
            name: name.to_owned(),
            args: [
                named("ship", ship.as_deref()),
                named("style", style.as_deref()),
                named("cargo", cargo.as_ref().map(CargoDesignId::as_str)),
            ]
            .into_iter()
            .flatten()
            .collect(),
            span: Span::default(),
        }
    };
    let kind = match &encounter.kind {
        EncounterType::Hail { job, line } => call(
            "hail",
            [
                ast::CallArgValue::Ident(
                    match job {
                        HailJobType::Distress => "distress",
                        HailJobType::Supply => "supply",
                    }
                    .to_owned(),
                ),
                ast::CallArgValue::Str(line.clone()),
            ],
        ),
        EncounterType::Ambush(overrides) => spawn("ambush", overrides),
        EncounterType::Derelict(overrides) => spawn("derelict", overrides),
    };
    ast::EncounterDecl {
        id: SlashId::new(encounter.id.as_str()),
        weight: encounter.weight,
        player_filter: ast::CallArgValue::Ident(player.to_owned()),
        kind,
        span: Span::default(),
    }
}

/// The `.nova` declaration of a palette draft: a profile whose roles name no
/// blueprints and name the draft's cargo pools. A colour lifts as its 8-bit
/// sRGB hex, the precision the projection reads.
pub fn nova_faction_profile_decl(draft: &PaletteDraft) -> ast::FactionProfileDecl {
    let surface = |finish: &SurfaceFinish| ast::SurfaceFinish {
        color: Srgba::from(finish.color).to_hex(),
        roughness: num(finish.roughness),
        metallic: num(finish.metallic),
    };
    let role =
        |colors: &StylePalette, style: &str, cargo: &[CargoDesignId]| ast::FactionRoleProfile {
            top: surface(&colors.top),
            wall: surface(&colors.wall),
            style: SlashId::new(style),
            blueprints: Vec::new(),
            cargo: cargo.iter().map(|id| SlashId::new(id.as_str())).collect(),
        };
    let PaletteDraft {
        palette:
            FactionPaletteConfig {
                id,
                name,
                roles,
                styles,
            },
        cargo,
    } = draft;
    ast::FactionProfileDecl {
        id: SlashId::new(id.as_str()),
        name: name.clone(),
        name_variants: Vec::new(),
        roles: [
            (
                "civilian",
                role(&roles.civilian, &styles.civilian, &cargo.civilian),
            ),
            (
                "industrial",
                role(&roles.industrial, &styles.industrial, &cargo.industrial),
            ),
            (
                "scavenger",
                role(&roles.scavenger, &styles.scavenger, &cargo.scavenger),
            ),
            (
                "armored",
                role(&roles.armored, &styles.armored, &cargo.armored),
            ),
            (
                "station",
                role(&roles.station, &styles.station, &cargo.station),
            ),
        ]
        .into_iter()
        .map(|(name, role)| (name.to_string(), role))
        .collect(),
        span: Span::default(),
    }
}

/// The `.nova` declaration of a recipe design.
pub fn nova_recipe_decl(recipe: &RecipeDesign) -> ast::RecipeDecl {
    let output = match &recipe.output {
        RecipeOutput::Item(item, count) => ast::RecipeOutput {
            kind: ast::RecipeOutputKind::Item,
            id: SlashId::new(item.as_str()),
            count: u64::from(*count),
        },
        RecipeOutput::Section(section) => ast::RecipeOutput {
            kind: ast::RecipeOutputKind::Section,
            id: SlashId::new(section.as_str()),
            count: 1,
        },
    };
    ast::RecipeDecl {
        id: SlashId::new(recipe.id.as_str()),
        inputs: recipe
            .inputs
            .iter()
            .map(|(item, count)| (SlashId::new(item.as_str()), u64::from(*count)))
            .collect(),
        outputs: vec![output],
        duration_secs: recipe.duration_secs.map(num),
        span: Span::default(),
    }
}

/// The `.nova` name of a research stat.
fn research_stat_name(stat: ResearchStatType) -> &'static str {
    match stat {
        ResearchStatType::CraftTime => "craft_time",
        ResearchStatType::AmmoTime => "ammo_time",
        ResearchStatType::ResearchTime => "research_time",
        ResearchStatType::StorageCap => "storage_cap",
        ResearchStatType::RailRecoil => "rail_recoil",
        ResearchStatType::RailReload => "rail_reload",
    }
}

/// A call with positional arguments.
fn call(name: &str, args: impl IntoIterator<Item = ast::CallArgValue>) -> ast::CallExpr {
    ast::CallExpr {
        name: name.to_owned(),
        args: args
            .into_iter()
            .map(|value| ast::CallArg { name: None, value })
            .collect(),
        span: Span::default(),
    }
}

/// The `.nova` effect call of a research effect.
fn research_effect_call(effect: &ResearchEffectType) -> ast::CallExpr {
    use ast::CallArgValue::{Ident, Percent};
    let stat = |stat| Ident(research_stat_name(stat).to_owned());
    match effect {
        ResearchEffectType::UnlockRecipe(recipe) => call(
            "unlock_recipe",
            [ast::CallArgValue::SlashId(SlashId::new(recipe.as_str()))],
        ),
        ResearchEffectType::Bonus { stat: s, percent } => {
            call("mod_stat", [stat(*s), Percent(f64::from(*percent))])
        }
        ResearchEffectType::Approach { stat: s, percent } => {
            call("approach_stat", [stat(*s), Percent(f64::from(*percent))])
        }
        ResearchEffectType::SalvageRecovery { percent } => {
            call("salvage_recovery", [Percent(f64::from(*percent))])
        }
    }
}

/// The `.nova` declaration of a research node.
pub fn nova_research_decl(node: &ResearchNodeDesign) -> ast::ResearchDecl {
    ast::ResearchDecl {
        id: SlashId::new(node.id.as_str()),
        name: node.name.clone(),
        description: node.about.clone(),
        needs: node
            .needs
            .iter()
            .map(|need| SlashId::new(need.as_str()))
            .collect(),
        repeats: node.repeats,
        repeat_scale: node.repeat_scale.clone(),
        cost: node
            .costs
            .iter()
            .map(|line| ast::ResearchCostLine {
                count: u64::from(line.count),
                item: SlashId::new(line.item.as_str()),
                duration_secs: num(line.duration_secs),
            })
            .collect(),
        effects: node.effects.iter().map(research_effect_call).collect(),
        span: Span::default(),
    }
}

/// A `.nova` file as an authoring tool holds it: the declarations it edits as
/// content, and every other declaration, kept as parsed.
#[derive(Clone, Debug, Default)]
pub struct LiftedNovaFile {
    /// The lifted declarations, in file order.
    pub content: Vec<AssetDraft>,
    /// The declarations no lift covers, in file order: a section (it needs
    /// its presentation, [`lift_nova_sections`]), a declaration the live game
    /// does not run as written, and every kind no lift covers yet.
    pub kept: Vec<Decl>,
}

/// Splits `file` into what an authoring tool edits and what it keeps. The
/// `mod` header is dropped: the package that loads the file names it.
///
/// A recipe, research node, faction profile, start role or encounter lifts
/// only as the projection reads it, so one the load refuses stays kept as
/// written. An item with a derived price stays kept as written. A profile with a name pool or role blueprints stays kept; a
/// palette carries its role cargo pools in its draft. A start
/// role that names a cargo table stays kept: the lift holds no other file. Global handlers stay in the AST.
pub fn lift_nova_file(file: &NovaFile) -> LiftedNovaFile {
    let mut lifted = LiftedNovaFile::default();
    for decl in &file.decls {
        let content = match decl {
            Decl::Item(item) => authored_item_design(item).map(AssetDraft::Item),
            Decl::Recipe(recipe) => super::nova::recipe_design(recipe)
                .ok()
                .map(AssetDraft::Recipe),
            Decl::Cargo(cargo) => super::nova::cargo_design(cargo).ok().map(AssetDraft::Cargo),
            Decl::Research(node) => super::nova::research(node)
                .ok()
                .map(AssetDraft::ResearchNode),
            Decl::FactionProfile(profile) if is_palette(profile) => {
                palette_draft(profile).ok().map(AssetDraft::Palette)
            }
            Decl::Job(job) => Some(AssetDraft::Job(super::nova::job_design(job))),
            Decl::StartRole(role) => match &role.cargo {
                ast::CargoSpec::Inline(body) => super::nova::start_role_of(role, body)
                    .ok()
                    .map(AssetDraft::StartRole),
                ast::CargoSpec::Ref(_) => None,
            },
            Decl::Encounter(encounter) => super::nova::encounter(encounter)
                .ok()
                .map(AssetDraft::Encounter),
            Decl::Scenario(scenario) => super::nova::scenario(None, scenario)
                .ok()
                .map(AssetDraft::Scenario),
            _ => None,
        };
        match content {
            Some(content) => lifted.content.push(content),
            None => lifted.kept.push(decl.clone()),
        }
    }
    lifted
}

/// Whether `profile` is a palette: no name pool and no role blueprints, so
/// [`nova_faction_profile_decl`] lowers its [`palette_draft`] back to it.
fn is_palette(profile: &ast::FactionProfileDecl) -> bool {
    profile.name_variants.is_empty()
        && profile
            .roles
            .values()
            .all(|role| role.blueprints.is_empty())
}

/// The palette draft of `profile`: the palette the load projects, and each
/// role's cargo pool as written.
fn palette_draft(profile: &ast::FactionProfileDecl) -> Result<PaletteDraft, String> {
    let pool = |name: &str| -> Result<Vec<CargoDesignId>, String> {
        let role = profile
            .roles
            .get(name)
            .ok_or_else(|| format!("faction profile '{}': missing {name} role", profile.id))?;
        Ok(role.cargo.iter().map(|id| id.as_str().into()).collect())
    };
    Ok(PaletteDraft {
        palette: super::nova::palette(profile)?,
        cargo: RoleCargoPools {
            civilian: pool("civilian")?,
            industrial: pool("industrial")?,
            scavenger: pool("scavenger")?,
            armored: pool("armored")?,
            station: pool("station")?,
        },
    })
}

/// Lifts the kept section declarations of `lifted` that `presentation` dresses
/// and that compose. A section with no presentation, or one that does not fit
/// it, stays kept as written.
pub fn lift_nova_sections<'a>(
    lifted: &mut LiftedNovaFile,
    presentation: impl Fn(&str) -> Option<&'a SectionPresentation>,
) {
    let mut kept = Vec::new();
    for decl in std::mem::take(&mut lifted.kept) {
        let composed = match &decl {
            Decl::Section(section) => presentation(section.id.as_str())
                .and_then(|presentation| compose_section(section, presentation).ok()),
            _ => None,
        };
        match composed {
            Some(config) => lifted.content.push(AssetDraft::Section(Box::new(config))),
            None => kept.push(decl),
        }
    }
    lifted.kept = kept;
}

/// Lifts the kept ship declarations of `lifted` that `presentation` voices.
/// A ship with no presentation stays kept as written. A station stays kept:
/// its research is the load's, and only a scenario makes one in the editor.
pub fn lift_nova_ships<'a>(
    lifted: &mut LiftedNovaFile,
    presentation: impl Fn(&str) -> Option<&'a nova_scenario::prelude::ShipPresentation>,
) {
    let mut kept = Vec::new();
    for decl in std::mem::take(&mut lifted.kept) {
        let composed = match &decl {
            Decl::Ship(ship) => presentation(ship.id.as_str()).map(|presentation| {
                AssetDraft::Ship(nova_scenario::prelude::ShipDesignPrototype {
                    id: ship.id.as_str().into(),
                    name: ship.name.clone(),
                    design: super::nova::hull_design(ship, presentation),
                })
            }),
            _ => None,
        };
        match composed {
            Some(content) => lifted.content.push(content),
            None => kept.push(decl),
        }
    }
    lifted.kept = kept;
}

/// The `.nova` declaration of `item`, or why `.nova` does not declare it. A
/// section or ship lowers to its gameplay only; its presentation is
/// [`split_section`]'s or [`split_hull`]'s other half.
pub fn nova_decl(item: &AssetDraft) -> Result<Decl, String> {
    Ok(match item {
        AssetDraft::Item(design) => Decl::Item(nova_item_decl(design)),
        AssetDraft::Recipe(recipe) => Decl::Recipe(nova_recipe_decl(recipe)),
        AssetDraft::Cargo(cargo) => Decl::Cargo(nova_cargo_decl(cargo)),
        AssetDraft::ResearchNode(node) => Decl::Research(nova_research_decl(node)),
        AssetDraft::Palette(palette) => Decl::FactionProfile(nova_faction_profile_decl(palette)),
        AssetDraft::Job(job) => Decl::Job(nova_job_decl(job)),
        AssetDraft::StartRole(role) => Decl::StartRole(nova_start_role_decl(role)?),
        AssetDraft::Encounter(encounter) => Decl::Encounter(nova_encounter_decl(encounter)),
        AssetDraft::Scenario(scenario) => Decl::Scenario(nova_scenario_decl(scenario)?),
        AssetDraft::Section(config) => Decl::Section(split_section(config)?.0),
        AssetDraft::Ship(ship) => {
            Decl::Ship(split_hull(ship.id.as_str(), &ship.name, &ship.design)?.0)
        }
        other => {
            return Err(format!(
                "{} '{}' cannot be written to a .nova file",
                other.kind(),
                other.id()
            ))
        }
    })
}

/// The `.nova` file of `content`, then `kept`, with no `mod` header. Fails on
/// the first item [`nova_decl`] refuses.
pub fn lower_nova_file<'a>(
    content: impl IntoIterator<Item = &'a AssetDraft>,
    kept: &[Decl],
) -> Result<NovaFile, String> {
    let mut decls = content
        .into_iter()
        .map(nova_decl)
        .collect::<Result<Vec<_>, _>>()?;
    decls.extend(kept.iter().cloned());
    Ok(NovaFile {
        mod_header: None,
        decls,
    })
}

/// Split a bundle into gameplay declarations and presentation assets.
///
/// # Errors
/// An item [`nova_decl`] refuses.
pub fn split_bundle_content(
    items: impl IntoIterator<Item = AssetDraft>,
) -> Result<(NovaFile, Vec<ContentDeclarationType>), String> {
    let mut decls = Vec::new();
    let mut content = Vec::new();
    for item in items {
        let item = match item.into_content_declaration() {
            Ok(asset) => {
                content.push(asset);
                continue;
            }
            Err(gameplay) => gameplay,
        };
        match item.as_ref() {
            AssetDraft::Section(config) => {
                let (decl, presentation) = split_section(config)?;
                decls.push(Decl::Section(decl));
                content.push(ContentDeclarationType::SectionPresentation(Box::new(
                    presentation,
                )));
            }
            AssetDraft::Ship(ship) => {
                let (decl, presentation) = split_hull(ship.id.as_str(), &ship.name, &ship.design)?;
                decls.push(Decl::Ship(decl));
                content.push(ContentDeclarationType::ShipPresentation(Box::new(
                    presentation,
                )));
            }
            other => decls.push(nova_decl(other)?),
        }
    }
    Ok((
        NovaFile {
            mod_header: None,
            decls,
        },
        content,
    ))
}

/// The section a `.nova` declaration and its presentation compose to,
/// as the load projects it.
///
/// # Errors
/// The presentation does not fit the declaration: another kind, or a rig role
/// or muzzle id with no match on the other side.
pub fn compose_section(
    decl: &ast::SectionDecl,
    presentation: &SectionPresentation,
) -> Result<SectionConfig, String> {
    super::nova::section(decl, presentation)
}

/// `v` as the shortest decimal that reads back as `v`, so a lifted `0.1`
/// prints as `0.1` and projects back to the same `f32`.
fn num(v: f32) -> f64 {
    v.to_string().parse().unwrap_or(f64::from(v))
}

fn arr(v: Vec3) -> [f64; 3] {
    [num(v.x), num(v.y), num(v.z)]
}

fn magazine(ammo: AmmoCapacity, reload: ReloadConfig) -> Result<ast::Magazine, String> {
    match (ammo, reload) {
        (AmmoCapacity::Unlimited, ReloadConfig::Disabled) => Ok(ast::Magazine::Unlimited),
        (AmmoCapacity::Limited(capacity), reload) => Ok(ast::Magazine::Limited {
            capacity,
            reload: match reload {
                ReloadConfig::Disabled => None,
                ReloadConfig::Batch(SectionReloadConfig { delay, amount }) => {
                    Some(ast::BatchReload {
                        delay_secs: num(delay),
                        amount,
                    })
                }
            },
        }),
        (ammo, reload) => Err(format!(
            "magazine {ammo:?} with {reload:?} has no .nova form"
        )),
    }
}

/// The rig of `joint` and the `.nova` pivots and muzzles that tune it. A
/// pivot role is its axis name; a second pivot on one axis is numbered.
fn split_rig(
    joint: &TurretJoint,
    pivots: &mut Vec<ast::TurretPivotDecl>,
    muzzles: &mut Vec<ast::TurretMuzzleDecl>,
) -> Result<TurretRigJoint, String> {
    let TurretJoint {
        offset,
        axis,
        speed,
        min,
        max,
        render_mesh,
        render_mesh_transform,
        muzzle,
        name,
        children,
    } = joint;
    let pivot = match axis {
        None => {
            if *speed != default_joint_speed() || min.is_some() || max.is_some() {
                return Err(format!(
                    "a fixed joint carries speed {speed} or an arc; .nova tunes pivots only"
                ));
            }
            None
        }
        Some(axis) => {
            let stem = if *axis == Vec3::Y {
                "yaw"
            } else if *axis == Vec3::X {
                "pitch"
            } else {
                "pivot"
            };
            let taken = pivots
                .iter()
                .filter(|pivot| pivot.role.starts_with(stem))
                .count();
            let role = if taken == 0 {
                stem.to_owned()
            } else {
                format!("{stem}_{}", taken + 1)
            };
            let degrees = |radians: f32| num(radians.to_degrees());
            pivots.push(ast::TurretPivotDecl {
                role: role.clone(),
                speed_deg_s: degrees(*speed),
                min_deg: min.map(degrees),
                max_deg: max.map(degrees),
            });
            Some(TurretPivot { role, axis: *axis })
        }
    };
    let muzzle = muzzle.as_ref().map(|muzzle| {
        let MuzzleConfig {
            id,
            fire_rate,
            muzzle_effect,
        } = muzzle;
        muzzles.push(ast::TurretMuzzleDecl {
            id: id.clone(),
            rpm: num(*fire_rate * 60.0),
        });
        MuzzlePresentation {
            id: id.clone(),
            muzzle_effect: muzzle_effect.clone(),
        }
    });
    Ok(TurretRigJoint {
        offset: *offset,
        pivot,
        render_mesh: render_mesh.clone(),
        render_mesh_transform: *render_mesh_transform,
        muzzle,
        name: name.clone(),
        children: children
            .iter()
            .map(|child| split_rig(child, pivots, muzzles))
            .collect::<Result<_, _>>()?,
    })
}

/// `config` as a `.nova` section and its presentation: the inverse of
/// [`compose_section`]. A missing collider is written as the unit cube, and
/// a socket list other than the unit cube's six faces is numbered on parse.
///
/// # Errors
/// A value `.nova` has no form for: a fixed rig joint with a speed or arc, a
/// bullet kind other than kinetic or pierce, or a magazine shape `.nova`
/// cannot state.
pub fn split_section(
    config: &SectionConfig,
) -> Result<(ast::SectionDecl, SectionPresentation), String> {
    let BaseSectionConfig {
        id,
        name,
        description,
        health,
        density,
        collider,
        link_points,
        destroy_sound,
        strip_yield,
        strip_keep,
        hide_in_editor,
        damage_effects,
        animations,
    } = &config.base;
    let collider = match collider.unwrap_or(SectionCollider::Cuboid { size: Vec3::ONE }) {
        SectionCollider::Cuboid { size } => ast::ColliderShape::Cuboid(arr(size)),
        SectionCollider::Sphere { radius } => ast::ColliderShape::Sphere(num(radius)),
        SectionCollider::Capsule { radius, length } => ast::ColliderShape::Capsule {
            radius: num(radius),
            length: num(length),
        },
        SectionCollider::Cylinder { radius, height } => ast::ColliderShape::Cylinder {
            radius: num(radius),
            height: num(height),
        },
    };
    let link_points = if *link_points == unit_cube_link_points() {
        ast::LinkPointsSpec::AllSixFaces
    } else {
        ast::LinkPointsSpec::Sockets(
            link_points
                .iter()
                .map(|point| ast::LinkSocket {
                    id: point.id.clone(),
                    pos: arr(point.position),
                    normal: arr(point.normal),
                })
                .collect(),
        )
    };
    let (kind, art) = match &config.kind {
        SectionKind::Hull(HullSectionConfig {
            render_mesh,
            render_mesh_transform,
        }) => (
            ast::SectionKind::Hull,
            SectionPresentationType::Hull(MeshPresentation {
                render_mesh: render_mesh.clone(),
                render_mesh_transform: *render_mesh_transform,
            }),
        ),
        SectionKind::Thruster(ThrusterSectionConfig {
            magnitude,
            render_mesh,
            render_mesh_transform,
            loop_sound,
            exhaust,
        }) => (
            ast::SectionKind::Thruster {
                magnitude: num(*magnitude),
            },
            SectionPresentationType::Thruster(ThrusterPresentation {
                mesh: MeshPresentation {
                    render_mesh: render_mesh.clone(),
                    render_mesh_transform: *render_mesh_transform,
                },
                loop_sound: loop_sound.clone(),
                exhaust: exhaust.clone(),
            }),
        ),
        SectionKind::Controller(ControllerSectionConfig {
            steering_lag,
            max_torque,
            render_mesh,
            render_mesh_transform,
        }) => (
            ast::SectionKind::Controller {
                torque: num(*max_torque),
                steering_lag_secs: num(*steering_lag),
            },
            SectionPresentationType::Controller(MeshPresentation {
                render_mesh: render_mesh.clone(),
                render_mesh_transform: *render_mesh_transform,
            }),
        ),
        SectionKind::Turret(TurretSectionConfig {
            ammo,
            root,
            muzzle_speed,
            projectile_lifetime,
            bullet_damage,
            bullet_kind,
            projectile_render_mesh,
            fire_sound,
            dry_fire_sound,
            stow_open_sound,
            stow_close_sound,
            ammunition,
            reload,
        }) => {
            let (mut pivots, mut muzzles) = (Vec::new(), Vec::new());
            let rig = split_rig(root, &mut pivots, &mut muzzles)?;
            (
                ast::SectionKind::Turret {
                    ammo: ast::SlashId::new(ammo.as_str()),
                    muzzle_speed_mps: num(muzzle_speed.0),
                    range_m: num(*projectile_lifetime * muzzle_speed.0),
                    damage: num(*bullet_damage),
                    damage_type: match bullet_kind {
                        DamageType::Kinetic => ast::BulletDamageType::Kinetic,
                        DamageType::Pierce => ast::BulletDamageType::Pierce,
                        other => return Err(format!("bullet kind {other:?} has no .nova form")),
                    },
                    magazine: magazine(*ammunition, *reload)?,
                    pivots,
                    muzzles,
                },
                SectionPresentationType::Turret(TurretPresentation {
                    rig,
                    projectile_render_mesh: projectile_render_mesh.clone(),
                    fire_sound: fire_sound.clone(),
                    dry_fire_sound: dry_fire_sound.clone(),
                    stow_open_sound: stow_open_sound.clone(),
                    stow_close_sound: stow_close_sound.clone(),
                }),
            )
        }
        SectionKind::Torpedo(TorpedoSectionConfig {
            ammo,
            render_mesh,
            render_mesh_transform,
            projectile_render_mesh,
            spawn_offset,
            spawn_rotation,
            spawn_recess,
            fire_rate,
            spawner_speed,
            projectile_lifetime,
            arm_time,
            arm_distance,
            ignition_delay,
            nav_constant,
            blast_radius,
            blast_damage,
            blast_effect,
            launch_effect,
            launch_sound,
            door_sound,
            detonation_sound,
            dud_sound,
            intercept_sound,
            ignition_sound,
            reload_sound,
            projectile_health,
            torpedo_type:
                TorpedoTypeConfig {
                    name: torpedo_name,
                    tint,
                    acceleration,
                    burn_time,
                    weave_angle,
                    weave_rate,
                },
            ammunition,
            reload,
        }) => (
            ast::SectionKind::Torpedo {
                ammo: ast::SlashId::new(ammo.as_str()),
                rpm: num(*fire_rate * 60.0),
                launch_speed_mps: num(spawner_speed.0),
                lifetime_secs: num(*projectile_lifetime),
                acceleration_mps2: num(acceleration.0),
                burn_secs: num(*burn_time),
                arm_secs: num(*arm_time),
                arm_distance_m: num(arm_distance.0),
                ignition_delay_secs: num(*ignition_delay),
                nav_constant: num(*nav_constant),
                blast_radius_m: num(blast_radius.0),
                blast_damage: num(*blast_damage),
                health: num(*projectile_health),
                weave_angle_deg: num(weave_angle.to_degrees()),
                weave_rate_deg_s: num(weave_rate.to_degrees()),
                magazine: magazine(*ammunition, *reload)?,
            },
            SectionPresentationType::Torpedo(TorpedoPresentation {
                mesh: MeshPresentation {
                    render_mesh: render_mesh.clone(),
                    render_mesh_transform: *render_mesh_transform,
                },
                projectile_render_mesh: projectile_render_mesh.clone(),
                spawn_offset: *spawn_offset,
                spawn_rotation: *spawn_rotation,
                spawn_recess: *spawn_recess,
                torpedo_name: torpedo_name.clone(),
                torpedo_tint: *tint,
                blast_effect: blast_effect.clone(),
                launch_effect: launch_effect.clone(),
                launch_sound: launch_sound.clone(),
                door_sound: door_sound.clone(),
                detonation_sound: detonation_sound.clone(),
                dud_sound: dud_sound.clone(),
                intercept_sound: intercept_sound.clone(),
                ignition_sound: ignition_sound.clone(),
                reload_sound: reload_sound.clone(),
            }),
        ),
        SectionKind::Railgun(RailgunSectionConfig {
            ammo,
            render_mesh,
            render_mesh_transform,
            muzzle_offset,
            charge_seconds,
            slug_speed,
            slug_damage,
            slug_power,
            rake_radius,
            slug_lifetime,
            recoil_impulse,
            fire_sound,
            charge_sound,
            reload_sound,
            impact_sound,
            ammunition,
            reload,
        }) => (
            ast::SectionKind::Railgun {
                ammo: ast::SlashId::new(ammo.as_str()),
                charge_secs: num(*charge_seconds),
                speed_mps: num(slug_speed.0),
                range_m: num(*slug_lifetime * slug_speed.0),
                damage: num(*slug_damage),
                power: num(*slug_power),
                rake_radius_m: rake_radius.map(|radius| num(radius.0)),
                recoil: num(*recoil_impulse),
                magazine: magazine(*ammunition, *reload)?,
            },
            SectionPresentationType::Railgun(RailgunPresentation {
                mesh: MeshPresentation {
                    render_mesh: render_mesh.clone(),
                    render_mesh_transform: *render_mesh_transform,
                },
                muzzle_offset: *muzzle_offset,
                fire_sound: fire_sound.clone(),
                charge_sound: charge_sound.clone(),
                reload_sound: reload_sound.clone(),
                impact_sound: impact_sound.clone(),
            }),
        ),
        SectionKind::Docking(DockingSectionConfig {
            render_mesh,
            render_mesh_transform,
            clamp_sound,
            release_sound,
            capture_distance,
            capture_angle,
            maximum_relative_speed,
            maximum_relative_angular_speed,
        }) => (
            ast::SectionKind::Docking {
                capture_radius_m: num(capture_distance.0),
                capture_angle_deg: num(*capture_angle),
                max_speed_mps: num(maximum_relative_speed.0),
                max_angular_speed_deg_s: num(*maximum_relative_angular_speed),
            },
            SectionPresentationType::Docking(DockingPresentation {
                mesh: MeshPresentation {
                    render_mesh: render_mesh.clone(),
                    render_mesh_transform: *render_mesh_transform,
                },
                clamp_sound: clamp_sound.clone(),
                release_sound: release_sound.clone(),
            }),
        ),
        SectionKind::CargoIntake(CargoIntakeSectionConfig {
            render_mesh,
            render_mesh_transform,
            canister_mesh,
            door_sound,
            eject_sound,
            take_sound,
            capture_gap,
            aperture_width,
            aperture_height,
            eject_speed,
            pull_range,
            pull_speed,
        }) => (
            ast::SectionKind::CargoIntake {
                reach_m: num(pull_range.0),
                pull_speed_mps: num(pull_speed.0),
                capture_gap_m: num(capture_gap.0),
                aperture_width_m: num(aperture_width.0),
                aperture_height_m: num(aperture_height.0),
                eject_speed_mps: num(eject_speed.0),
            },
            SectionPresentationType::CargoIntake(CargoIntakePresentation {
                render_mesh: render_mesh.clone(),
                render_mesh_transform: *render_mesh_transform,
                canister_mesh: canister_mesh.clone(),
                door_sound: door_sound.clone(),
                eject_sound: eject_sound.clone(),
                take_sound: take_sound.clone(),
            }),
        ),
        SectionKind::Mining(MiningSectionConfig {
            render_mesh,
            render_mesh_transform,
            pulse_sound,
            refusal_sound,
            door_open_sound,
            door_close_sound,
            reach,
            pulse_interval_seconds,
            carve_radius_cells,
        }) => (
            ast::SectionKind::Mining {
                range_m: num(reach.0),
                pulse_interval_secs: num(*pulse_interval_seconds),
                carve_radius_cells: num(*carve_radius_cells),
            },
            SectionPresentationType::Mining(MiningPresentation {
                render_mesh: render_mesh.clone(),
                render_mesh_transform: *render_mesh_transform,
                pulse_sound: pulse_sound.clone(),
                refusal_sound: refusal_sound.clone(),
                door_open_sound: door_open_sound.clone(),
                door_close_sound: door_close_sound.clone(),
            }),
        ),
    };
    Ok((
        ast::SectionDecl {
            id: ast::SlashId::new(id.as_str()),
            name: name.clone(),
            description: description.clone(),
            health: num(*health),
            density: num(*density),
            collider,
            link_points,
            strip_yield: strip_yield.map(num),
            strip_keep: strip_keep.as_ref().map(|id| ast::SlashId::new(id.as_str())),
            kind,
            span: Span::default(),
        },
        SectionPresentation {
            id: id.clone(),
            destroy_sound: destroy_sound.clone(),
            hide_in_editor: *hide_in_editor,
            damage_effects: damage_effects.clone(),
            animations: animations.clone(),
            kind: art,
        },
    ))
}

/// A whole degree when `degrees` is within a thousandth of one, else
/// `degrees` itself. A cell-built hull turns by whole degrees, and its
/// quaternion reads back a few millionths off them.
fn whole_degrees(degrees: f32) -> f64 {
    let rounded = degrees.round();
    if (degrees - rounded).abs() < 1e-3 {
        f64::from(rounded)
    } else {
        num(degrees)
    }
}

/// A catalog hull split into its `.nova` blueprint and its voice presentation, keyed
/// by `id`. The blueprint lowers as `ship` or `station`: the two share one
/// form. A rotation lifts as the YXZ Euler degrees the projection reads.
///
/// # Errors
/// A section is inline or patched, which a blueprint cannot state.
pub fn split_hull(
    id: &str,
    name: &str,
    design: &nova_scenario::prelude::ShipDesign,
) -> Result<
    (
        ast::HullBlueprintDecl,
        nova_scenario::prelude::ShipPresentation,
    ),
    String,
> {
    use nova_scenario::prelude::{SectionSource, ShipPresentation};
    let presentation = ShipPresentation::of(id, &design.voice);
    let sections = design
        .sections
        .iter()
        .map(|placed| {
            let SectionSource::Prototype { id: section, patch } = &placed.source else {
                return Err(format!(
                    "hull '{id}' section '{}' is inline; a blueprint places catalog sections",
                    placed.id
                ));
            };
            if !patch.is_empty() {
                return Err(format!(
                    "hull '{id}' section '{}' is patched; a blueprint places sections as they are",
                    placed.id
                ));
            }
            let (y, x, z) = placed.rotation.to_euler(EulerRot::YXZ);
            Ok(ast::PlacedSection {
                id: placed.id.clone(),
                section: SlashId::new(section.as_str()),
                pos: arr(placed.position),
                rot: [x, y, z].map(|radians| whole_degrees(radians.to_degrees())),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok((
        ast::HullBlueprintDecl {
            id: SlashId::new(id),
            name: name.to_string(),
            prop: design.prop,
            sections,
            span: Span::default(),
        },
        presentation,
    ))
}

/// The `.nova` declaration of a scenario. The world, every watch, filter and
/// action are written as the call or record their runtime value serializes
/// to ([`nova_lang::value`]), so the declaration lowers back to `config`.
///
/// # Errors
/// An asset reference that names no path, or a value with no `.nova` form.
pub fn nova_scenario_decl(
    config: &nova_scenario::prelude::ScenarioConfig,
) -> Result<ast::ScenarioDecl, String> {
    use nova_lang::value::{to_value, to_variant_call, ValueError};
    let surface = super::nova::SCENARIO_SURFACE;
    use nova_ship::prelude::DEFAULT_SKYBOX_BRIGHTNESS;
    let id = &config.id;
    let failed =
        |what: &'static str| move |error: ValueError| format!("scenario '{id}': {what}: {error}");
    let path = |what: &'static str, asset: Option<&str>| {
        asset
            .map(str::to_owned)
            .ok_or_else(|| format!("scenario '{id}': {what} names no asset path"))
    };
    let role = match to_value(&config.role, surface).map_err(failed("role"))? {
        ast::CallArgValue::Ident(role) => role,
        other => return Err(format!("scenario '{id}': role wrote {other:?}")),
    };
    let handlers = config
        .events
        .iter()
        .map(|event| {
            Ok(ast::EventHandler {
                event: event.name.name().to_owned(),
                once: event.once.as_ref().map(|id| SlashId::new(id.as_str())),
                label: event.label.clone(),
                at: event.position.map(|at| [shortest(at.x), shortest(at.y)]),
                filters: event
                    .filters
                    .iter()
                    .map(|filter| to_variant_call(filter, surface).map_err(failed("filter")))
                    .collect::<Result<_, String>>()?,
                actions: event
                    .actions
                    .iter()
                    .map(|action| to_variant_call(action, surface).map_err(failed("action")))
                    .collect::<Result<_, String>>()?,
                span: Span::default(),
            })
        })
        .collect::<Result<_, String>>()?;
    Ok(ast::ScenarioDecl {
        id: SlashId::new(id.as_str()),
        name: config.name.clone(),
        description: config.description.clone(),
        role,
        cubemap: path("cubemap", config.cubemap.path())?,
        world: to_variant_call(&config.world, surface).map_err(failed("world"))?,
        skybox_brightness: (config.skybox_brightness != DEFAULT_SKYBOX_BRIGHTNESS)
            .then(|| shortest(config.skybox_brightness)),
        thumbnail: config
            .thumbnail
            .as_ref()
            .map(|thumbnail| path("thumbnail", thumbnail.path()))
            .transpose()?,
        keys: config.keys.clone(),
        music: config
            .music
            .as_ref()
            .map(|music| to_variant_call(music, surface))
            .transpose()
            .map_err(failed("music"))?,
        watches: config
            .watches
            .iter()
            .map(|watch| to_value(watch, surface).map_err(failed("watch")))
            .collect::<Result<_, String>>()?,
        handlers,
        span: Span::default(),
    })
}

/// The shortest `f64` that reads back as `value`, so a lifted `f32` writes
/// `0.1` and not `0.10000000149011612`.
fn shortest(value: f32) -> f64 {
    value.to_string().parse().unwrap_or(f64::from(value))
}
