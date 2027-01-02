//! Structural checks over a scenario's ships and their section configs.

use std::collections::BTreeSet;

use bevy::prelude::Vec3;
use nova_events::units::prelude::*;
use nova_gameplay::prelude::{
    kg_text, plan_recipe_requirements, section_parts_value_cr, section_strip_value_cr,
    ship_recipes, AssetRef, CraftStationAt, GameItems, GameRecipes, GameResearchTree,
    GameSalvageConsts, ItemCategoryType, RecipeDesign, ShipInventoryStock, StationResearch,
};
use nova_ship::prelude::{
    derive_link_point_graph, derive_link_point_topology, duplicate_muzzle_id, muzzle_ids,
    unmated_overlaps, AmmoCapacity, CargoIntakeSectionConfig, ControllerSectionConfig,
    DockingSectionConfig, GameStyles, HullSection, LinkPointGraphError, LinkPointRef,
    MiningSectionConfig, PlacedSectionCollider, PlacedSectionLinkPoints, RailgunSectionConfig,
    ReloadConfig, SectionAnimationCue, SectionCollider, SectionConfig, SectionKind,
    TorpedoSectionConfig, TurretJoint, TurretSectionConfig, DEFAULT_STRUCTURAL_COLLAPSE_THRESHOLD,
};

use super::{KnownSections, KnownShipDesigns, KnownStationDesigns, LintIssue};
use crate::prelude::*;

/// The launch a ship hull is judged for.
///
/// Each lane names its own: the content lint, the installed bundle merge,
/// Package, a loose or installed load and New Game are [`Self::Strict`]. Only
/// the Mod Editor's Play launch, and a retry or switch inside it, is
/// [`Self::EditorPlay`]. A station hull is strict in every lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HullAdmissionType {
    /// Every unmated collider overlap is an error.
    Strict,
    /// Overlap and inferred topology faults are warnings in the Void preview.
    EditorPlay,
}

/// Which hull a design check is about. Findings are labelled by it, and it
/// picks the overlap rule ([`check_section_overlaps`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DesignOwnerType {
    /// A ship design, inline or in the catalog, judged for one launch.
    Ship(HullAdmissionType),
    /// A station's hull: strict in every lane.
    Station,
}

impl DesignOwnerType {
    /// The word a finding names the owner with.
    fn label(self) -> &'static str {
        match self {
            Self::Ship(_) => "ship",
            Self::Station => "station",
        }
    }
}

const EDITOR_PLAY_ONLY: &str = "Package and standalone loads refuse this; Editor Play allows it";

impl DesignOwnerType {
    fn editor_play(self) -> bool {
        self == Self::Ship(HullAdmissionType::EditorPlay)
    }
}

/// Every reference a spawned (or scatter-template) ship makes must resolve:
/// the design it names, the section prototypes that design is built from, and
/// the sections its spawn-time patches aim at. Its inventory stock must name
/// only items `items` holds and fit the resolved design's hold. A station
/// spawn must name a design `stations` holds, or write one inline that
/// passes [`lint_station_design`](super::lint_station_design).
///
/// A `Prototype` design's own geometry is NOT re-checked here - it is linted
/// where the design catalog is walked ([`lint_ship_design_config`]), the same
/// rule a `Prototype` section follows. A station design is linted the same
/// way where its catalog is walked (`lint_station_design`).
pub(super) fn check_object_prototypes(
    config: &ScenarioObjectConfig,
    admission: HullAdmissionType,
    scenario: &str,
    sections: &KnownSections,
    designs: &KnownShipDesigns,
    stations: &KnownStationDesigns,
    items: &GameItems,
    styles: &GameStyles,
    issues: &mut Vec<LintIssue>,
) {
    match &config.kind {
        ScenarioObjectKind::Spaceship(SpaceshipConfig { look, .. })
        | ScenarioObjectKind::Station(StationConfig { look, .. }) => {
            check_look(config.base.id.as_str(), look, scenario, styles, issues);
        }
        _ => {}
    }
    if let ScenarioObjectKind::Station(station) = &config.kind {
        issues.extend(super::lint_station_spawn(
            config.base.id.as_str(),
            station,
            stations.resolve(&station.design),
            sections,
            items,
            scenario,
        ));
        match &station.design {
            StationDesignSource::Prototype(id) => {
                if stations.get(id).is_none() {
                    issues.push(LintIssue::error(
                        scenario,
                        format!(
                            "station '{}': unknown station design '{id}'",
                            config.base.id
                        ),
                    ));
                }
            }
            StationDesignSource::Inline(design) => issues.extend(super::lint_station_design(
                config.base.id.as_str(),
                design,
                sections,
                items,
                stations.research(),
                scenario,
            )),
        }
        return;
    }
    let ScenarioObjectKind::Spaceship(ship) = &config.kind else {
        return;
    };
    let catalog = GameShipDesigns(
        ship.design
            .prototype_id()
            .and_then(|id| {
                designs.get(id).map(|design| {
                    vec![ShipDesignPrototype {
                        id: id.clone(),
                        name: String::new(),
                        design: design.clone(),
                    }]
                })
            })
            .unwrap_or_default(),
    );
    let (resolved, errors) = resolve_ship_design(&ship.design, &catalog, sections.catalog());
    // The spawn fills the hold from this stock and panics when it does not fit.
    // An unknown design already reports its own error and has no hold.
    let known_design = !errors
        .iter()
        .any(|error| matches!(error, ShipDesignError::UnknownDesign(_)));
    check_stock(
        "ship",
        config.base.id.as_str(),
        &ship.inventory,
        known_design.then(|| resolved.cargo_capacity_g()),
        items,
        scenario,
        issues,
    );
    if resolved.prop {
        check_prop_spawn(config.base.id.as_str(), ship, scenario, issues);
    }
    if errors.is_empty() {
        check_section_damage(config.base.id.as_str(), ship, &resolved, scenario, issues);
    }
    // An INLINE design is authored right here, so it is resolved and its
    // structure linted in one place below. It has no spawn layer to check
    // separately - it IS the design - and resolving it twice would report
    // every broken reference twice.
    if let ShipDesignSource::Inline(design) = &ship.design {
        check_design_sections(
            DesignOwnerType::Ship(admission),
            config.base.id.as_str(),
            design,
            scenario,
            sections,
            items,
            issues,
        );
        return;
    }

    // The SPAWN's own layer: resolve exactly the way the spawn will, so a
    // patch that names nothing, disagrees with a section's kind or misspells a
    // muzzle is caught here rather than at the first playthrough. The design's
    // OWN section references and section ids are dropped: they belong to the
    // design, which the catalog walk lints once however many scenarios spawn
    // it (`lint_ship_design_config` -> `check_design_sections`).
    if admission == HullAdmissionType::EditorPlay && errors.is_empty() {
        // Play can register project designs that never passed the catalog gate.
        // Check the final configs and poses, including the spawn's own patches.
        let design = ShipDesign {
            prop: resolved.prop,
            sections: resolved
                .sections
                .into_iter()
                .map(|section| SpaceshipSectionConfig {
                    id: section.id,
                    position: section.position,
                    rotation: section.rotation,
                    source: SectionSource::Inline(section.config),
                })
                .collect(),
            ..Default::default()
        };
        check_design_structure(
            DesignOwnerType::Ship(admission),
            config.base.id.as_str(),
            &design,
            scenario,
            sections,
            issues,
        );
        // The catalog walk held each catalog section to its recipe. Unpacked
        // here, such a section would read as an inline one without a recipe.
        if let Some(authored) = ship.design.prototype_id().and_then(|id| designs.get(id)) {
            check_inline_recipes(authored, scenario, items, issues);
        }
    }
    for error in errors {
        if admission == HullAdmissionType::Strict
            && matches!(
                error,
                ShipDesignError::UnknownSectionPrototype { .. }
                    | ShipDesignError::ReservedSectionId(_)
                    | ShipDesignError::DuplicateSectionId(_)
            )
        {
            continue;
        }
        issues.push(LintIssue::error(
            scenario,
            format!("ship '{}': {error}", config.base.id),
        ));
    }
}

/// Refuse a prop spawn with a pilot or a side: nothing shows or senses a prop,
/// so neither could be seen in play.
fn check_prop_spawn(
    object_id: &str,
    ship: &SpaceshipConfig,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    let mut refuse = |what: &str| {
        issues.push(LintIssue::error(
            source,
            format!("ship '{object_id}' spawns a prop design with {what}; a prop is an object"),
        ));
    };
    if !matches!(ship.controller, SpaceshipController::None) {
        refuse("a controller");
    }
    if ship.allegiance.is_some() {
        refuse("an allegiance");
    }
}

/// Refuse a spawn whose `section_damage` cannot be flown: an id the design
/// lacks, a health share out of bounds, a crewed ship with no flight computer
/// left, or a wreck that would come apart in its first frame because its rest
/// is in pieces or under the collapse threshold.
fn check_section_damage(
    object_id: &str,
    ship: &SpaceshipConfig,
    design: &ResolvedShipDesign,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    if ship.section_damage.is_empty() {
        return;
    }
    let mut refuse = |fault: String| {
        issues.push(LintIssue::error(
            source,
            format!("ship '{object_id}' section_damage {fault}"),
        ));
    };
    for (id, damage) in &ship.section_damage {
        if !design.sections.iter().any(|section| &section.id == id) {
            refuse(format!("names section '{id}', which its design lacks"));
        }
        if let SectionDamageType::Damaged { health } = damage {
            if !(*health > 0.0 && *health < 1.0) {
                refuse(format!(
                    "gives section '{id}' health {health}; it must be more than 0 and less than 1"
                ));
            }
        }
    }
    let left: Vec<_> = design
        .sections
        .iter()
        .filter(|section| {
            ship.section_damage.get(&section.id) != Some(&SectionDamageType::Destroyed)
        })
        .collect();
    let steers =
        |section: &ResolvedSection| matches!(section.config.kind, SectionKind::Controller(_));
    if !matches!(ship.controller, SpaceshipController::None)
        && design.sections.iter().any(steers)
        && !left.iter().any(|section| steers(section))
    {
        refuse("destroys every flight computer of a ship with a controller".to_string());
    }
    let one_piece = |sections: &[&ResolvedSection]| {
        let placed: Vec<_> = sections
            .iter()
            .map(|section| PlacedSectionLinkPoints {
                position: section.position,
                rotation: section.rotation,
                link_points: &section.config.base.link_points,
            })
            .collect();
        derive_link_point_graph(&placed).is_ok()
    };
    // A design that does not hold together whole has its own error.
    if one_piece(&design.sections.iter().collect::<Vec<_>>()) && !one_piece(&left) {
        refuse("leaves the ship in more than one piece".to_string());
    }
    let full: f32 = design
        .sections
        .iter()
        .map(|section| section.config.base.health)
        .sum();
    let standing: f32 = left
        .iter()
        .map(|section| {
            let share = match ship.section_damage.get(&section.id) {
                Some(SectionDamageType::Damaged { health }) => *health,
                _ => 1.0,
            };
            section.config.base.health * share
        })
        .sum();
    if standing <= full * DEFAULT_STRUCTURAL_COLLAPSE_THRESHOLD {
        refuse(format!(
            "leaves {standing} of {full} health, at which the ship falls apart: it needs more \
             than {} %",
            DEFAULT_STRUCTURAL_COLLAPSE_THRESHOLD * 100.0
        ));
    }
}

/// Refuse a spawn `look` that names a style or palette `styles` lacks, or a
/// palette with no style: `ShipStyle::resolve` panics on an unknown id, and a
/// palette with no style dresses nothing. A bare look is the undressed hull.
pub(super) fn check_look(
    object_id: &str,
    look: &ShipLook,
    source: &str,
    styles: &GameStyles,
    issues: &mut Vec<LintIssue>,
) {
    if let Some(style) = &look.style {
        if styles.get_style(style).is_none() {
            issues.push(LintIssue::error(
                source,
                format!("'{object_id}': unknown style '{style}'"),
            ));
        }
    }
    if let Some(palette) = &look.palette {
        if styles.get_palette(&palette.id).is_none() {
            issues.push(LintIssue::error(
                source,
                format!("'{object_id}': unknown palette '{}'", palette.id),
            ));
        }
        if look.style.is_none() {
            issues.push(LintIssue::error(
                source,
                format!(
                    "'{object_id}': names palette '{}' but no style for it to dress",
                    palette.id
                ),
            ));
        }
    }
}

/// Refuse a `stock` that names an item `items` does not hold, or that weighs
/// more than `capacity_g`. `what` and `owner_id` name the owner in each
/// finding: `ship` for a spawned ship, `start role` for a role's kit.
///
/// `capacity_g` is `None` when the owner's hull did not resolve: that reports
/// its own error and has no hold, so only the items are checked. An unknown
/// item has no mass, so the weight is checked only when every item is known.
pub(super) fn check_stock(
    what: &str,
    owner_id: &str,
    stock: &ShipInventoryStock,
    capacity_g: Option<u32>,
    items: &GameItems,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    let mut known_stock = true;
    for (item, _) in stock.stacks() {
        if items.get(item).is_none() {
            known_stock = false;
            issues.push(LintIssue::error(
                source,
                format!("{what} '{owner_id}': unknown item '{item}'"),
            ));
        }
    }
    let Some(capacity_g) = capacity_g.filter(|_| known_stock) else {
        return;
    };
    let stock_g = stock.mass_g(items);
    if stock_g > u64::from(capacity_g) {
        issues.push(LintIssue::error(
            source,
            format!(
                "{what} '{owner_id}': inventory stock of {} exceeds its {} cargo capacity",
                kg_text(stock_g),
                kg_text(u64::from(capacity_g)),
            ),
        ));
    }
}

/// Static checks over one authored design: [`check_design_structure`] and
/// [`check_inline_recipes`].
///
/// Run on an inline design where the scenario spawns it, and on a catalog
/// design where the design catalog is walked - so a design is checked exactly
/// once, wherever it is authored. `owner` names the owner in each finding and
/// picks the overlap rule ([`check_section_overlaps`]).
pub(super) fn check_design_sections(
    owner: DesignOwnerType,
    ship_id: &str,
    design: &ShipDesign,
    source: &str,
    sections: &KnownSections,
    items: &GameItems,
    issues: &mut Vec<LintIssue>,
) {
    check_design_structure(owner, ship_id, design, source, sections, issues);
    check_inline_recipes(design, source, items, issues);
}

/// Hold every section `design` writes inline to the recipe rules. Such a
/// section has no build recipe of its own.
fn check_inline_recipes(
    design: &ShipDesign,
    source: &str,
    items: &GameItems,
    issues: &mut Vec<LintIssue>,
) {
    for section in &design.sections {
        if let SectionSource::Inline(inline) = &section.source {
            issues.extend(lint_section_recipe(
                inline,
                None,
                items,
                GameSalvageConsts::default().0.default_strip_yield as f32,
                source,
            ));
        }
    }
}

/// Whether one design's section list holds together: every prototype resolves,
/// every patch applies, a prop holds only hull sections, the sections do not
/// interpenetrate, the link-point graph is sound, and every inline section
/// config is well-formed.
fn check_design_structure(
    owner: DesignOwnerType,
    ship_id: &str,
    design: &ShipDesign,
    source: &str,
    sections: &KnownSections,
    issues: &mut Vec<LintIssue>,
) {
    // The design's OWN layer: each section reference resolved and patched, by
    // the one resolver the spawn uses.
    let (resolved, errors) = resolve_ship_design(
        &ShipDesignSource::Inline(design.clone()),
        &GameShipDesigns::default(),
        sections.catalog(),
    );
    for error in errors {
        issues.push(LintIssue::error(
            source,
            format!("{} '{ship_id}': {error}", owner.label()),
        ));
    }
    if design.prop {
        for section in &resolved.sections {
            if !matches!(section.config.kind, SectionKind::Hull(_)) {
                issues.push(LintIssue::error(
                    source,
                    format!(
                        "{} '{ship_id}': section '{}' is not a hull section; a prop holds only \
                         hull sections",
                        owner.label(),
                        section.id
                    ),
                ));
            }
        }
    }
    check_link_point_graph(owner, ship_id, &design.sections, source, sections, issues);
    check_section_overlaps(owner, ship_id, &design.sections, source, sections, issues);
    // Inline section configs authored directly (a Prototype ref resolves to a
    // catalog section, which is linted where the catalog is walked -
    // lint_bundle - so it is not re-linted here).
    for section in &design.sections {
        if let SectionSource::Inline(inline) = &section.source {
            issues.extend(lint_section_config(inline, source));
        }
    }
}

/// Static well-formedness of one CATALOG design: the same structural checks a
/// scenario's inline design gets, run where the design is authored so a build
/// referenced by eleven scenarios is checked once. Pure over the config, like
/// [`lint_section_config`] beside it.
///
/// Strict ([`HullAdmissionType::Strict`]): the rule every content gate,
/// Package and catalog check applies. [`lint_ship_design_for_launch`] judges a
/// design for one named launch.
pub fn lint_ship_design_config(
    design: &ShipDesignPrototype,
    sections: &KnownSections,
    items: &GameItems,
    source: &str,
) -> Vec<LintIssue> {
    lint_ship_design_for_launch(design, HullAdmissionType::Strict, sections, items, source)
}

/// [`lint_ship_design_config`], judged for the launch `admission` names.
pub fn lint_ship_design_for_launch(
    design: &ShipDesignPrototype,
    admission: HullAdmissionType,
    sections: &KnownSections,
    items: &GameItems,
    source: &str,
) -> Vec<LintIssue> {
    let mut issues = Vec::new();
    check_design_sections(
        DesignOwnerType::Ship(admission),
        design.id.as_str(),
        &design.design,
        source,
        sections,
        items,
        &mut issues,
    );
    issues
}

/// Whether one section's build recipe can be built and never pays: every part
/// is a known [`ItemCategoryType::Parts`] item with a count above zero, `strip_yield` is in `(0, 1]`, and a nonempty recipe has a strip value at
/// bid below the recipe value at ask (`R = sum(n * ask)`,
/// `S = sum(floor(yield * n) * bid)`, with `max(yield * n, 1)` for the
/// `strip_keep` part). Every finding is an Error.
///
/// Reads `items` for the parts, so it runs where the effective item catalog
/// is known: after the merge, in the authoring walk, and on every inline
/// section a design carries.
pub fn lint_section_recipe(
    config: &SectionConfig,
    recipe: Option<&RecipeDesign>,
    items: &GameItems,
    default_strip_yield: f32,
    source: &str,
) -> Vec<LintIssue> {
    let id = config.base.id.as_str();
    let inputs = recipe.map_or(&[][..], |recipe| recipe.inputs.as_slice());
    let mut issues = Vec::new();
    if let Some(ammo) = config.kind.reload_item() {
        if items.get(ammo).is_none() {
            issues.push(LintIssue::error(
                source,
                format!("section '{id}': unknown ammo item '{ammo}'"),
            ));
        }
    }
    issues.extend(lint_strip_keep(config, recipe, source));
    let mut priced = true;
    for &(ref item, count) in inputs {
        match items.get(item) {
            None => {
                priced = false;
                issues.push(LintIssue::error(
                    source,
                    format!("section '{id}': build recipe names unknown item '{item}'"),
                ));
            }
            Some(design) if design.category != ItemCategoryType::Parts => {
                priced = false;
                issues.push(LintIssue::error(
                    source,
                    format!(
                        "section '{id}': build recipe part '{item}' is {:?}, not Parts",
                        design.category
                    ),
                ));
            }
            Some(_) => {}
        }
        if count == 0 {
            priced = false;
            issues.push(LintIssue::error(
                source,
                format!("section '{id}': build recipe part '{item}' has count 0"),
            ));
        }
    }
    let strip_yield = config.base.strip_yield.unwrap_or(default_strip_yield);
    let yield_valid = strip_yield > 0.0 && strip_yield <= 1.0;
    if !yield_valid {
        issues.push(LintIssue::error(
            source,
            format!("section '{id}': strip_yield {strip_yield} is outside (0, 1]"),
        ));
    }
    if priced && yield_valid && recipe.is_some() && issues.is_empty() {
        let value = section_parts_value_cr(inputs, items);
        let strip =
            section_strip_value_cr(inputs, strip_yield, config.base.strip_keep.as_ref(), items);
        if strip >= value {
            issues.push(LintIssue::error(
                source,
                format!(
                    "section '{id}': build recipe strips for {strip} cr at bid, not below \
                     its {value} cr at ask"
                ),
            ));
        }
    }
    issues
}

/// The craft sites a section recipe's full expansion is judged at: no
/// station, each station design in `stations` at its advancement, and per
/// research band every node of that band or below at the band's floor: the
/// most research a station of that tier can hold.
/// Each band set is a research state a station can hold: the research tree
/// refuses a node whose band is below a need's. Sites that
/// open the same recipes at the same tier are one site. A station naming a
/// node `tree` does not hold is skipped; its own lint refuses it.
///
/// The set is bounded, not every research state: a station that holds part
/// of a band can end a chain at another item. The Catalogue shows such a
/// refusal as Unavailable.
pub fn section_craft_sites<'a>(
    tree: &GameResearchTree,
    stations: impl IntoIterator<Item = &'a StationDesign>,
) -> Vec<Option<CraftStationAt>> {
    let authored = stations
        .into_iter()
        .map(|design| design.research.iter().cloned().collect::<BTreeSet<_>>())
        .filter(|set| tree.set_fault(set).is_none());
    let generated = tree
        .iter()
        .filter_map(|node| tree.node_advancement(&node.id))
        .map(|adv| tree.generated(adv));
    let mut sites = vec![None];
    for set in authored.chain(generated) {
        let site = Some(CraftStationAt::new(
            tree,
            &StationResearch(set),
            false,
            None,
        ));
        if !sites.contains(&site) {
            sites.push(site);
        }
    }
    sites
}

/// One Error when the full expansion of `config`'s build recipe at one of
/// `sites` ([`section_craft_sites`]) is refused, for the first such site: a
/// step past the batch limit of one Make, which the Catalogue's Recipe and
/// Craft plan with [`plan_recipe_requirements`]. Every recipe runs on board
/// here, as for a player who holds every node that opens one: the longest
/// expansion. A part count of zero is [`lint_section_recipe`]'s
/// finding and is not judged here.
pub fn lint_section_requirements(
    config: &SectionConfig,
    recipes: &GameRecipes,
    sites: &[Option<CraftStationAt>],
    source: &str,
) -> Vec<LintIssue> {
    let id = config.base.id.as_str();
    let Some(recipe) = recipes.section_recipe(id) else {
        return Vec::new();
    };
    let parts = recipe
        .inputs
        .iter()
        .cloned()
        .collect::<std::collections::BTreeMap<_, _>>();
    if parts.values().any(|count| *count == 0) {
        return Vec::new();
    }
    let aboard = ship_recipes(recipes, &GameResearchTree::default(), &BTreeSet::new());
    sites
        .iter()
        .find_map(|site| {
            let refusal =
                plan_recipe_requirements(recipes, &parts, &aboard, site.as_ref()).err()?;
            let at = match site {
                None => "with no station".to_string(),
                Some(at) => format!(
                    "at a station with {} locked recipes",
                    at.locked_recipes.len()
                ),
            };
            Some(LintIssue::error(
                source,
                format!("section '{id}': build recipe cannot be planned {at}: {refusal:?}"),
            ))
        })
        .into_iter()
        .collect()
}

/// Reject a kept strip part that does not occur in the section's assembly recipe.
pub fn lint_strip_keep(
    config: &SectionConfig,
    recipe: Option<&RecipeDesign>,
    source: &str,
) -> Option<LintIssue> {
    let kept = config.base.strip_keep.as_ref()?;
    (!recipe.is_some_and(|recipe| recipe.inputs.iter().any(|(item, _)| item == kept))).then(|| {
        LintIssue::error(
            source,
            format!(
                "section '{}': build recipe strip_keep '{kept}' is not one of its parts",
                config.base.id
            ),
        )
    })
}

/// Static well-formedness of one section's config that the RON parser cannot
/// catch (a well-typed field can still be nonsense). Checks the generated-part
/// tier, the recipe's kept strip part, controller response, weapon reload, and
/// the turret joint tree. Pure
/// over the config, so every consumer - the author CLI's `lint`, the CI gate,
/// the runtime merge - runs the SAME check on base + mod section catalogs, and
/// `lint_scenario` runs it on inline turret sections.
pub fn lint_section_config(config: &SectionConfig, source: &str) -> Vec<LintIssue> {
    let mut issues = Vec::new();
    check_section_stats(config, source, &mut issues);
    match &config.kind {
        SectionKind::Controller(controller) => {
            check_controller_config(config.base.id.as_str(), controller, source, &mut issues);
        }
        SectionKind::Turret(turret) => {
            check_reload_config(
                config.base.id.as_str(),
                turret.ammunition,
                turret.reload,
                source,
                &mut issues,
            );
            check_turret_tree(config.base.id.as_str(), turret, source, &mut issues);
        }
        SectionKind::Torpedo(torpedo) => {
            check_reload_config(
                config.base.id.as_str(),
                torpedo.ammunition,
                torpedo.reload,
                source,
                &mut issues,
            );
            check_torpedo_numbers(config.base.id.as_str(), torpedo, source, &mut issues);
        }
        SectionKind::Railgun(railgun) => {
            check_reload_config(
                config.base.id.as_str(),
                railgun.ammunition,
                railgun.reload,
                source,
                &mut issues,
            );
            check_railgun_numbers(config.base.id.as_str(), railgun, source, &mut issues);
            check_railgun_sounds(config.base.id.as_str(), railgun, source, &mut issues);
        }
        SectionKind::Docking(docking) => {
            check_docking_config(config, docking, source, &mut issues);
        }
        SectionKind::CargoIntake(intake) => {
            check_cargo_intake_config(config, intake, source, &mut issues);
        }
        SectionKind::Mining(mining) => {
            check_mining_config(config, mining, source, &mut issues);
        }
        _ => {}
    }
    check_link_point_config(config, source, &mut issues);
    issues
}

/// Checks that integrity, density and collider mass permit a live physics body.
fn check_section_stats(config: &SectionConfig, source: &str, issues: &mut Vec<LintIssue>) {
    let id = config.base.id.as_str();
    // Zero health spawns a part already destroyed.
    let health = config.base.health;
    if !(health.is_finite() && health > 0.0) {
        issues.push(LintIssue::error(
            source,
            format!("section '{id}': integrity must be a finite positive number, got {health}"),
        ));
    }
    let density = config.base.density;
    if !(density.is_finite() && density > 0.0) {
        issues.push(LintIssue::error(
            source,
            format!("section '{id}': density must be a finite positive number, got {density}"),
        ));
        return;
    }
    let mass = config.base.mass();
    if !(mass.is_finite() && mass > 0.0) {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{id}': collider mass at density {density} must be a finite positive \
                 number of tonnes, got {mass}"
            ),
        ));
    }
}

fn check_controller_config(
    section_id: &str,
    controller: &ControllerSectionConfig,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    if !controller.has_valid_steering_lag() {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{section_id}': controller steering_lag must be a positive, finite, \
                 computable number of seconds, got {}",
                controller.steering_lag
            ),
        ));
    }
}

fn check_reload_config(
    section_id: &str,
    ammunition: AmmoCapacity,
    reload: ReloadConfig,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    let ReloadConfig::Batch(reload) = reload else {
        return;
    };
    if ammunition.rounds().is_none_or(|rounds| rounds == 0) {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{section_id}': reload requires a Limited ammunition of at least one round"
            ),
        ));
    }
    if reload.delay <= 0.0 || !reload.delay.is_finite() {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{section_id}': reload delay must be positive and finite, got {}",
                reload.delay
            ),
        ));
    }
    if reload.amount == 0 {
        issues.push(LintIssue::error(
            source,
            format!("section '{section_id}': reload amount must be greater than zero"),
        ));
    }
}

/// Flag a bay whose cadence is not one.
///
/// `1.0 / fire_rate` is the launch interval, and the value has no usable answer
/// off the positive finite line: `0.0` gives an infinite cooldown that fires
/// once and never again, a negative or non-finite one gives a cooldown that is
/// ready every tick. The runtime withholds the bay's launcher outright rather
/// than substituting a cadence nobody authored, so this is the early, named
/// report of a bay that will not shoot.
fn check_torpedo_numbers(
    section_id: &str,
    config: &TorpedoSectionConfig,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    if !config.fire_rate.is_finite() || config.fire_rate <= 0.0 {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{section_id}': torpedo fire_rate must be a positive, finite number \
                 of launches/s, got {}",
                config.fire_rate
            ),
        ));
    }
}

/// Flag a lance whose clock or whose corridor cannot be built.
///
/// A non-finite or negative `charge_seconds` divides the cue's progress by
/// nonsense; zero is legal and means an instant commit, which is a design
/// choice rather than a mistake. A non-finite or negative `rake_radius` is a
/// sphere with no size to sweep; zero is legal there too and means the narrow
/// gun, which is also what omitting the field means.
fn check_railgun_numbers(
    section_id: &str,
    config: &RailgunSectionConfig,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    if config.charge_seconds < 0.0 || !config.charge_seconds.is_finite() {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{section_id}': railgun charge_seconds must be a finite, non-negative \
                 number of seconds, got {}",
                config.charge_seconds
            ),
        ));
    }
    let bad_rake = config
        .rake_radius
        .filter(|radius| *radius < Meters::ZERO || !radius.is_finite());
    if let Some(radius) = bad_rake {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{section_id}': railgun rake_radius must be a finite, non-negative \
                 number of meters, got {}",
                radius.get()
            ),
        ));
    }
}

/// Flag a lance sound authored as an empty path. Omitting a sound is legal
/// (the shot and the charge go silent, the hit falls back to the impact
/// table); naming no file is the editor's blank field left in.
fn check_railgun_sounds(
    section_id: &str,
    config: &RailgunSectionConfig,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    for field in unnamed_files([
        (
            "fire_sound",
            config.fire_sound.as_ref().and_then(AssetRef::path),
        ),
        (
            "charge_sound",
            config.charge_sound.as_ref().and_then(AssetRef::path),
        ),
        (
            "reload_sound",
            config.reload_sound.as_ref().and_then(AssetRef::path),
        ),
        (
            "impact_sound",
            config.impact_sound.as_ref().and_then(AssetRef::path),
        ),
    ]) {
        issues.push(LintIssue::error(
            source,
            format!("section '{section_id}': railgun {field} names no file"),
        ));
    }
}

/// A docking port's capture envelope, and the two shape facts the mechanic
/// assumes about the section it is authored on.
///
/// The port face is HALF A CELL along local -Z, so a port authored bigger than
/// one cell measures its gap from a face that is not where its mouth is - the
/// capture would fire early on one side of the hull and late on the other.
/// That is a content error, not a tuning choice, which is why it is graded
/// here rather than clamped at spawn.
///
/// The missing sleeve track is a WARNING: a port with no authored animation
/// docks correctly and simply never moves, which is exactly what a headless
/// fixture wants and almost never what a shipped section does.
fn check_docking_config(
    config: &SectionConfig,
    docking: &DockingSectionConfig,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    let section_id = config.base.id.as_str();
    for field in unnamed_files([
        (
            "clamp_sound",
            docking.clamp_sound.as_ref().and_then(AssetRef::path),
        ),
        (
            "release_sound",
            docking.release_sound.as_ref().and_then(AssetRef::path),
        ),
    ]) {
        issues.push(LintIssue::error(
            source,
            format!("section '{section_id}': docking port {field} names no file"),
        ));
    }
    if docking.capture_distance <= Meters::ZERO || !docking.capture_distance.is_finite() {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{section_id}': docking capture_distance must be a finite, positive \
                 number of meters, got {}",
                docking.capture_distance.get()
            ),
        ));
    }
    if !(0.0..90.0).contains(&docking.capture_angle) || !docking.capture_angle.is_finite() {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{section_id}': docking capture_angle must be at least 0 and under 90 \
                 degrees, got {}",
                docking.capture_angle
            ),
        ));
    }
    if docking.maximum_relative_speed < MetersPerSecond::ZERO
        || !docking.maximum_relative_speed.is_finite()
    {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{section_id}': docking maximum_relative_speed must be a finite, \
                 non-negative speed, got {}",
                docking.maximum_relative_speed.get()
            ),
        ));
    }
    if docking.maximum_relative_angular_speed < 0.0
        || !docking.maximum_relative_angular_speed.is_finite()
    {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{section_id}': docking maximum_relative_angular_speed must be a \
                 finite, non-negative rate in degrees per second, got {}",
                docking.maximum_relative_angular_speed
            ),
        ));
    }
    if let Some(SectionCollider::Cuboid { size }) = config.base.collider {
        if size.x > 1.0 || size.y > 1.0 || size.z > 1.0 {
            issues.push(LintIssue::error(
                source,
                format!(
                    "section '{section_id}': a docking port must fit one cell - its face is half \
                     a cell along -Z - got a collider of {size:?}"
                ),
            ));
        }
    }
    if !config
        .base
        .animations
        .iter()
        .any(|track| track.cue == SectionAnimationCue::DockTube)
    {
        issues.push(LintIssue::warn(
            source,
            format!(
                "section '{section_id}': docking port authors no DockTube animation track, so \
                 its sleeve never moves"
            ),
        ));
    }
}

/// A cargo intake's volumes and eject speed, and the two shape facts the
/// runtime builds them from.
///
/// The reach and the trigger stand on the local -Z face of the authored box,
/// so an intake must author a `Cuboid` collider: the unit-cube fallback of an
/// omitted one would place them on a face the art does not have. A capture
/// gap at or past the pull range would let the trigger take a canister the
/// intake neither pulls nor opens its door for. The aperture must
/// fit the face, or the trigger would take a canister off the frame. The runtime drops only
/// through a fully open door, so an intake without an `IntakeDoor` track is
/// an error, not a warning: its canisters would leave through shut slats.
fn check_cargo_intake_config(
    config: &SectionConfig,
    intake: &CargoIntakeSectionConfig,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    let section_id = config.base.id.as_str();
    let mut error = |message: String| {
        issues.push(LintIssue::error(
            source,
            format!("section '{section_id}': {message}"),
        ));
    };
    let face = match config.base.collider {
        Some(SectionCollider::Cuboid { size }) => {
            Some((Meters::from_engine(size.x), Meters::from_engine(size.y)))
        }
        _ => {
            error(format!(
                "a cargo intake must author a Cuboid collider - its door is the box's -Z face - got {:?}",
                config.base.collider
            ));
            None
        }
    };
    for field in unnamed_files([
        ("render_mesh", intake.render_mesh.path()),
        ("canister_mesh", intake.canister_mesh.path()),
        ("door_sound", intake.door_sound.path()),
        ("eject_sound", intake.eject_sound.path()),
        ("take_sound", intake.take_sound.path()),
    ]) {
        error(format!("cargo intake {field} names no file"));
    }
    let pull_range = intake.pull_range;
    let reach_valid = pull_range > Meters::ZERO && pull_range.is_finite();
    if !reach_valid {
        error(format!(
            "cargo intake pull_range must be a finite, positive number of meters, got {}",
            pull_range.get()
        ));
    }
    let capture_gap = intake.capture_gap;
    if capture_gap <= Meters::ZERO || !capture_gap.is_finite() {
        error(format!(
            "cargo intake capture_gap must be a finite, positive number of meters, got {}",
            capture_gap.get()
        ));
    } else if reach_valid && capture_gap >= pull_range {
        // Bounded only by a reach that passed its own check, so one bad field
        // is one error.
        error(format!(
            "cargo intake capture_gap {} m must be less than pull_range {} m",
            capture_gap.get(),
            pull_range.get()
        ));
    }
    for (field, aperture, face) in [
        (
            "aperture_width",
            intake.aperture_width,
            face.map(|face| face.0),
        ),
        (
            "aperture_height",
            intake.aperture_height,
            face.map(|face| face.1),
        ),
    ] {
        if aperture <= Meters::ZERO || !aperture.is_finite() {
            error(format!(
                "cargo intake {field} must be a finite, positive number of meters, got {}",
                aperture.get()
            ));
        } else if let Some(face) = face.filter(|face| aperture > *face) {
            error(format!(
                "cargo intake {field} {} m is wider than the collider face's {} m",
                aperture.get(),
                face.get()
            ));
        }
    }
    let eject_speed = intake.eject_speed;
    if eject_speed <= MetersPerSecond::ZERO || !eject_speed.is_finite() {
        error(format!(
            "cargo intake eject_speed must be a finite, positive speed, got {}",
            eject_speed.get()
        ));
    }
    let pull_speed = intake.pull_speed;
    if pull_speed <= MetersPerSecond::ZERO || !pull_speed.is_finite() {
        error(format!(
            "cargo intake pull_speed must be a finite, positive speed, got {}",
            pull_speed.get()
        ));
    }
    if !config
        .base
        .animations
        .iter()
        .any(|track| track.cue == SectionAnimationCue::IntakeDoor)
    {
        error(
            "cargo intake authors no IntakeDoor animation track, so its door never opens"
                .to_string(),
        );
    }
}

/// The fields of `refs` whose path is empty. The editor's blank section holds
/// an empty path until a file is picked, and a load of it finds no file. A ref
/// built in code from a handle has no path and is not checked.
fn unnamed_files<'a>(
    refs: impl IntoIterator<Item = (&'a str, Option<&'a str>)>,
) -> impl Iterator<Item = &'a str> {
    refs.into_iter()
        .filter(|(_, path)| path.is_some_and(|path| path.trim().is_empty()))
        .map(|(field, _)| field)
}

/// A mining section needs finite, positive stats, a Cuboid collider whose -Z
/// face is the emitter, and both stow tracks, or its doors and tip never move.
fn check_mining_config(
    config: &SectionConfig,
    mining: &MiningSectionConfig,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    let section_id = config.base.id.as_str();
    let mut error = |message: String| {
        issues.push(LintIssue::error(
            source,
            format!("section '{section_id}': {message}"),
        ));
    };
    if let Err(fault) = mining.validate() {
        error(fault.to_string());
    }
    for field in unnamed_files([
        ("render_mesh", mining.render_mesh.path()),
        ("pulse_sound", mining.pulse_sound.path()),
        ("refusal_sound", mining.refusal_sound.path()),
        ("door_open_sound", mining.door_open_sound.path()),
        ("door_close_sound", mining.door_close_sound.path()),
    ]) {
        error(format!("mining section {field} names no file"));
    }
    if !matches!(config.base.collider, Some(SectionCollider::Cuboid { .. })) {
        error(format!(
            "a mining section must author a Cuboid collider - its emitter is the box's -Z face - got {:?}",
            config.base.collider
        ));
    }
    for (cue, part) in [
        (SectionAnimationCue::StowDoors, "doors"),
        (SectionAnimationCue::StowLift, "tip"),
    ] {
        if !config.base.animations.iter().any(|track| track.cue == cue) {
            error(format!(
                "mining section authors no {cue:?} animation track, so its {part} never move"
            ));
        }
    }
}

/// Walk a turret's joint tree and flag authoring mistakes the parser accepts but
/// the runtime cannot use: a hinge with a degenerate (zero or non-finite) axis
/// or a non-positive traverse speed can never aim, min > max locks the hinge
/// shut, a non-positive `fire_rate` used to panic the spawn outright (the
/// runtime now clamps it, so this is the early, named report), and a tree with
/// no muzzle can never fire (the spawn observer rejects it at runtime). Cheap:
/// one DFS. `min`/`max`/a non-default `speed` on a FIXED
/// node (no `axis`) is a soft warning - harmless (the runtime ignores them) but
/// usually a forgotten `axis`.
fn check_turret_tree(
    section_id: &str,
    config: &TurretSectionConfig,
    source: &str,
    issues: &mut Vec<LintIssue>,
) {
    fn walk(
        section_id: &str,
        joint: &TurretJoint,
        source: &str,
        issues: &mut Vec<LintIssue>,
    ) -> usize {
        let mut muzzles = usize::from(joint.muzzle.is_some());
        if let Some(muzzle) = &joint.muzzle {
            if !muzzle.fire_rate.is_finite() || muzzle.fire_rate <= 0.0 {
                issues.push(LintIssue::error(
                    source,
                    format!(
                        "section '{section_id}': turret muzzle fire_rate must be a positive, \
                         finite number of shots/s, got {}",
                        muzzle.fire_rate
                    ),
                ));
            }
        }
        match joint.axis {
            Some(axis) => {
                if !axis.is_finite() || axis.length_squared() < 1e-12 {
                    issues.push(LintIssue::error(
                        source,
                        format!(
                            "section '{section_id}': turret joint has a degenerate hinge axis \
                             {axis:?} - a hinge axis must be a non-zero, finite vector"
                        ),
                    ));
                }
                if !joint.speed.is_finite() || joint.speed <= 0.0 {
                    issues.push(LintIssue::error(
                        source,
                        format!(
                            "section '{section_id}': turret hinge speed must be a positive, \
                             finite number of rad/s, got {}",
                            joint.speed
                        ),
                    ));
                }
                if let (Some(min), Some(max)) = (joint.min, joint.max) {
                    if min > max {
                        issues.push(LintIssue::error(
                            source,
                            format!(
                                "section '{section_id}': turret hinge min {min} exceeds max {max} \
                                 - the hinge is locked shut"
                            ),
                        ));
                    }
                }
            }
            None => {
                if joint.min.is_some() || joint.max.is_some() {
                    issues.push(LintIssue::warn(
                        source,
                        format!(
                            "section '{section_id}': turret joint sets rotation limits but has no \
                             `axis`, so it never rotates - did you forget the hinge axis?"
                        ),
                    ));
                }
            }
        }
        for child in &joint.children {
            muzzles += walk(section_id, child, source, issues);
        }
        muzzles
    }

    let muzzles = walk(section_id, &config.root, source, issues);
    if muzzles == 0 {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{section_id}': turret has no muzzle joint - it can never fire \
                 (add a `muzzle:` to a leaf joint)"
            ),
        ));
    }
    // An id is the handle a patch and an editor row hold a barrel by, so two
    // barrels that answer to one name is a turret no patch can address. Caught
    // HERE rather than where a patch names it: the fault is the section's, and
    // it is a fault whether or not anything has patched it yet.
    if let Some(duplicate) = duplicate_muzzle_id(&config.root) {
        issues.push(LintIssue::error(
            source,
            format!(
                "section '{section_id}': two turret muzzles share the id '{duplicate}' - a patch \
                 and an editor row address a barrel by id, so every one of them must be unique \
                 within the turret"
            ),
        ));
    }
    for (index, id) in muzzle_ids(&config.root).into_iter().enumerate() {
        if id.trim().is_empty() {
            issues.push(LintIssue::error(
                source,
                format!(
                    "section '{section_id}': turret muzzle {index} has an empty id - name it \
                     'main' on a single barrel, 'left' and 'right' on a twin"
                ),
            ));
        }
    }
}

fn check_link_point_config(config: &SectionConfig, source: &str, issues: &mut Vec<LintIssue>) {
    let placed = [PlacedSectionLinkPoints {
        position: Vec3::ZERO,
        rotation: bevy::prelude::Quat::IDENTITY,
        link_points: &config.base.link_points,
    }];
    let Err(errors) = derive_link_point_graph(&placed) else {
        return;
    };
    for error in errors {
        let message = match error {
            LinkPointGraphError::EmptyLinkPointId { link_point } => format!(
                "section '{}': link point {} has an empty id",
                config.base.id, link_point.link_point_index
            ),
            LinkPointGraphError::DuplicateLinkPointId { first, duplicate } => format!(
                "section '{}': link points {} and {} use duplicate id '{}'",
                config.base.id,
                first.link_point_index,
                duplicate.link_point_index,
                config.base.link_points[duplicate.link_point_index].id
            ),
            LinkPointGraphError::NonFiniteLinkPointPosition { link_point } => format!(
                "section '{}': link point '{}' has a non-finite position {:?}",
                config.base.id,
                link_point_name(&config.base.link_points, link_point),
                config.base.link_points[link_point.link_point_index].position
            ),
            LinkPointGraphError::NonFiniteLinkPointNormal { link_point } => format!(
                "section '{}': link point '{}' has a non-finite normal {:?}",
                config.base.id,
                link_point_name(&config.base.link_points, link_point),
                config.base.link_points[link_point.link_point_index].normal
            ),
            LinkPointGraphError::ZeroLinkPointNormal { link_point } => format!(
                "section '{}': link point '{}' has a zero normal",
                config.base.id,
                link_point_name(&config.base.link_points, link_point)
            ),
            LinkPointGraphError::NonUnitLinkPointNormal { link_point } => format!(
                "section '{}': link point '{}' normal {:?} must have unit length",
                config.base.id,
                link_point_name(&config.base.link_points, link_point),
                config.base.link_points[link_point.link_point_index].normal
            ),
            _ => continue,
        };
        issues.push(LintIssue::error(source, message));
    }
}

fn link_point_name(points: &[nova_ship::prelude::LinkPoint], reference: LinkPointRef) -> &str {
    points
        .get(reference.link_point_index)
        .map(|point| point.id.as_str())
        .unwrap_or("<invalid>")
}

fn check_link_point_graph(
    owner: DesignOwnerType,
    ship_id: &str,
    ship_sections: &[SpaceshipSectionConfig],
    scenario: &str,
    sections: &KnownSections,
    issues: &mut Vec<LintIssue>,
) {
    let resolved: Option<Vec<_>> = ship_sections
        .iter()
        .map(|section| match &section.source {
            SectionSource::Inline(config) => Some(config.base.link_points.as_slice()),
            SectionSource::Prototype { id, .. } => sections
                .get(id)
                .map(|known| known.base.link_points.as_slice()),
        })
        .collect();
    let Some(resolved) = resolved else {
        return;
    };
    let placed: Vec<_> = ship_sections
        .iter()
        .zip(resolved)
        .map(|(section, link_points)| PlacedSectionLinkPoints {
            position: section.position,
            rotation: section.rotation,
            link_points,
        })
        .collect();
    let errors = if owner.editor_play() {
        match derive_link_point_topology(&placed) {
            Ok((_, faults)) => faults,
            Err(errors) => errors,
        }
    } else {
        derive_link_point_graph(&placed).err().unwrap_or_default()
    };

    for error in errors {
        let topology = matches!(
            error,
            LinkPointGraphError::AmbiguousMate { .. } | LinkPointGraphError::Disconnected { .. }
        );
        let message = match error {
            LinkPointGraphError::NonFiniteSectionPosition { section_index } => format!(
                "ship '{ship_id}' section '{}': position {:?} must be finite",
                ship_sections[section_index].id, ship_sections[section_index].position
            ),
            LinkPointGraphError::NonFiniteSectionRotation { section_index } => format!(
                "ship '{ship_id}' section '{}': rotation {:?} must be finite",
                ship_sections[section_index].id, ship_sections[section_index].rotation
            ),
            LinkPointGraphError::NonUnitSectionRotation { section_index } => format!(
                "ship '{ship_id}' section '{}': rotation {:?} must have unit length",
                ship_sections[section_index].id, ship_sections[section_index].rotation
            ),
            LinkPointGraphError::AmbiguousMate {
                link_point,
                candidates,
            } => {
                let point = &resolved_link_point(ship_sections, sections, link_point);
                let candidates = candidates
                    .into_iter()
                    .map(|candidate| {
                        let candidate_point =
                            resolved_link_point(ship_sections, sections, candidate);
                        format!(
                            "{}.{}",
                            ship_sections[candidate.section_index].id, candidate_point.id
                        )
                    })
                    .collect::<Vec<_>>()
                    .join(", ");
                format!(
                    "ship '{ship_id}' section '{}' link point '{}': ambiguous mates [{candidates}]",
                    ship_sections[link_point.section_index].id, point.id
                )
            }
            LinkPointGraphError::Disconnected { components } => {
                let components = components
                    .into_iter()
                    .map(|component| {
                        component
                            .into_iter()
                            .map(|index| ship_sections[index].id.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .collect::<Vec<_>>()
                    .join(" | ");
                format!(
                    "ship '{ship_id}': link-point graph is disconnected; components: [{components}]"
                )
            }
            // Section configs are linted independently, except for project
            // prototypes reached directly by the preview.
            fault if owner.editor_play() => {
                format!("ship '{ship_id}': invalid link point: {fault:?}")
            }
            _ => continue,
        };
        issues.push(if owner.editor_play() && topology {
            LintIssue::warn(scenario, message)
        } else {
            LintIssue::error(scenario, message)
        });
    }
}

fn resolved_link_point<'a>(
    ship_sections: &'a [SpaceshipSectionConfig],
    sections: &'a KnownSections,
    reference: LinkPointRef,
) -> &'a nova_ship::prelude::LinkPoint {
    let section = &ship_sections[reference.section_index];
    let points = match &section.source {
        SectionSource::Inline(config) => &config.base.link_points,
        SectionSource::Prototype { id, .. } => {
            &sections
                .get(id)
                .expect("prototype resolved")
                .base
                .link_points
        }
    };
    &points[reference.link_point_index]
}

/// Judge unmated collider AABB interpenetration by the hull's owner.
///
/// The arithmetic and its tolerance are `nova_ship`'s
/// [`section_colliders_overlap`](nova_ship::prelude::section_colliders_overlap),
/// and the pairs it asks about are
/// [`unmated_overlaps`]: pairs that offer each other a socket are exempt.
/// An authored mate is what makes an interface intentional, and it is authored
/// whether or not the hull around it derives: an ambiguous socket, a
/// disconnected hull or a malformed link point is already reported - by
/// `check_link_point_graph` and by [`lint_section_config`].
///
/// Every unmated overlap is a warning in Editor Play and an error otherwise.
fn check_section_overlaps(
    owner: DesignOwnerType,
    ship_id: &str,
    ship_sections: &[SpaceshipSectionConfig],
    scenario: &str,
    sections: &KnownSections,
    issues: &mut Vec<LintIssue>,
) {
    let resolved: Option<Vec<&SectionConfig>> = ship_sections
        .iter()
        .map(|section| match &section.source {
            SectionSource::Inline(config) => Some(config),
            SectionSource::Prototype { id, .. } => sections.get(id),
        })
        .collect();
    let Some(resolved) = resolved else {
        return;
    };
    let hull: Vec<HullSection<'_>> = ship_sections
        .iter()
        .zip(&resolved)
        .map(|(section, config)| HullSection {
            position: section.position,
            rotation: section.rotation,
            link_points: &config.base.link_points,
            collider: config.base.collider.unwrap_or_default(),
        })
        .collect();
    let bounds = |index: usize| PlacedSectionCollider {
        position: hull[index].position,
        rotation: hull[index].rotation,
        collider: hull[index].collider,
    };
    let refusal = |(i, j): (usize, usize)| {
        let (a, b) = (&ship_sections[i], &ship_sections[j]);
        let separation = bounds(i).half_extents() + bounds(j).half_extents();
        format!(
            "ship '{ship_id}': unmated sections '{}' at {:?} and '{}' at {:?} \
             overlap (collider boxes interpenetrate: centers must be >= {:?} apart \
             on some axis, or the sections must directly mate)",
            a.id, a.position, b.id, b.position, separation
        )
    };

    for pair in unmated_overlaps(&hull) {
        let message = refusal(pair);
        issues.push(match owner {
            DesignOwnerType::Ship(HullAdmissionType::EditorPlay) => {
                LintIssue::warn(scenario, message)
            }
            DesignOwnerType::Ship(HullAdmissionType::Strict) => {
                LintIssue::error(scenario, format!("{message}; {EDITOR_PLAY_ONLY}"))
            }
            DesignOwnerType::Station => LintIssue::error(scenario, message),
        });
    }
}
