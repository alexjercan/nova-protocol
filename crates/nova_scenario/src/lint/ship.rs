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
    TorpedoSectionConfig, TurretJoint, TurretSectionConfig,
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
/// every patch applies, the sections do not interpenetrate, the link-point
/// graph is sound, and every inline section config is well-formed.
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
    let (_, errors) = resolve_ship_design(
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

#[cfg(test)]
mod tests {

    use bevy::prelude::*;
    use nova_ship::prelude::{SectionConfigPatch, SectionReloadConfig, ShipStyleConfig};

    use super::*;
    use crate::lint::fixtures::*;

    /// Every section authors its generated-part tier and its density: an
    /// advancement outside `[0, 1]`, non-positive health or density, or a
    /// collider with a mass that is not finite and positive is an error.
    #[test]
    fn a_section_requires_positive_health_and_density() {
        use nova_ship::prelude::{
            BaseSectionConfig, HullSectionConfig, SectionCollider, SectionConfig, SectionKind,
        };

        let tiered = |health: f32, density: f32| SectionConfig {
            base: BaseSectionConfig {
                id: "plate".to_string(),

                health,
                density,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        assert!(errors(&lint_section_config(&tiered(1.0, 1.0), "plate")).is_empty());
        assert!(errors(&lint_section_config(&tiered(0.5, 1.5), "plate")).is_empty());
        for (health, density, needle) in [
            (0.0, 1.0, "integrity"),
            (-5.0, 1.0, "integrity"),
            (f32::NAN, 1.0, "integrity"),
            (1.0, 0.0, "density"),
            (1.0, -1.0, "density"),
            (1.0, f32::NAN, "density"),
            (1.0, f32::INFINITY, "density"),
        ] {
            let issues = lint_section_config(&tiered(health, density), "plate");
            let errs = errors(&issues);
            assert_eq!(errs.len(), 1, "{health} / {density}: {issues:?}");
            assert!(errs[0].message.contains(needle), "{issues:?}");
        }

        // A finite density on a collider too large to weigh.
        let mut huge = tiered(2.0, 1.0);
        huge.base.collider = Some(SectionCollider::Cuboid {
            size: Vec3::splat(1e20),
        });
        let issues = lint_section_config(&huge, "plate");
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(errs[0].message.contains("collider mass"), "{issues:?}");
    }

    #[test]
    fn unknown_prototype_is_an_error() {
        let s = scenario(vec![spawn_ship("player", "no_such_proto")], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&["known_proto"]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(errs[0].message.contains("no_such_proto"));
    }

    /// A spawn naming a ship no bundle authored is an Error, exactly like a
    /// section prototype that resolves to nothing - the reference class this
    /// lint exists for. A known id is clean, and its geometry is NOT re-linted
    /// here (it is checked where the ship catalog is walked).
    #[test]
    fn an_unknown_ship_reference_is_an_error() {
        let by_id = |ship: &str| {
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "raider".to_string(),
                    name: "Raider".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                    design: ShipDesignSource::prototype(ship),
                    ..default()
                }),
            })
        };

        let s = scenario(vec![by_id("no_such_ship")], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&["hull"]),
            &ships(&["interceptor"]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(errs[0].message.contains("no_such_ship"));

        let s = scenario(vec![by_id("interceptor")], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&["hull"]),
            &ships(&["interceptor"]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(issues.is_empty(), "a known ship lints clean: {issues:?}");
    }

    /// A spawn override aimed at a section the hull does not carry is a silent
    /// no-op at runtime, so it is an Error here.
    #[test]
    fn a_modification_naming_no_section_of_the_hull_is_an_error() {
        let with_override = |section: &str| {
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "duelist".to_string(),
                    name: "Duelist".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                    design: ShipDesignSource::Prototype {
                        id: "interceptor".into(),
                        section_patches: [(
                            section.to_string(),
                            SpaceshipSectionConfigPatch {
                                config: SectionConfigPatch {
                                    health: Some(500.0),
                                    ..default()
                                },
                                ..default()
                            },
                        )]
                        .into_iter()
                        .collect(),
                    },
                    ..default()
                }),
            })
        };

        let s = scenario(vec![with_override("no_such_section")], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&["hull"]),
            &ships(&["interceptor"]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(errs[0].message.contains("no_such_section"));

        // The fixture hull's one section is named `hull`.
        let s = scenario(vec![with_override("hull")], vec![]);
        assert!(lint_scenario(
            &s,
            &sections(&["hull"]),
            &ships(&["interceptor"]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        )
        .is_empty());
    }

    /// A mount rotation is a DIRECTION before it is a pose.
    ///
    /// A thruster pushes along its own local -Z turned by this quaternion, so
    /// a zero or non-finite one names no direction at all and every runtime
    /// reader of an engine's line of thrust skips the section (see
    /// `nova_ship`'s `engine_direction`). The link-point graph already rejects
    /// both, for its own reasons; this pins that rule in the terms the flight
    /// layer depends on it, so nobody relaxes it into a warning.
    #[test]
    fn a_section_mounted_on_a_degenerate_rotation_is_an_error() {
        let ship = |rotation: Quat| ShipDesignPrototype {
            id: "interceptor".into(),
            name: "Gunship".to_string(),
            design: ShipDesign {
                sections: vec![SpaceshipSectionConfig {
                    id: "fuselage".to_string(),
                    position: Vec3::ZERO,
                    rotation,
                    source: SectionSource::prototype("hull"),
                }],
                ..default()
            },
        };

        assert!(
            lint_ship_design_config(
                &ship(Quat::IDENTITY),
                &sections(&["hull"]),
                &GameItems::default(),
                "base"
            )
            .is_empty(),
            "fixture guard: an ordinary mount lints clean"
        );

        for rotation in [
            Quat::from_xyzw(0.0, 0.0, 0.0, 0.0),
            Quat::from_xyzw(f32::NAN, 0.0, 0.0, 1.0),
        ] {
            let issues = lint_ship_design_config(
                &ship(rotation),
                &sections(&["hull"]),
                &GameItems::default(),
                "base",
            );
            assert!(
                errors(&issues)
                    .iter()
                    .any(|issue| issue.message.contains("rotation")),
                "rotation {rotation:?} must be a lint error: {issues:?}"
            );
        }
    }

    /// A bay's cadence is the one number its whole launcher is built from.
    ///
    /// `1.0 / fire_rate` has no usable answer off the positive finite line, and
    /// the runtime withholds the launcher outright rather than inventing one -
    /// so a bay authored this way never fires, and the author hears it here.
    #[test]
    fn a_torpedo_bay_without_a_usable_fire_rate_is_an_error() {
        use nova_ship::prelude::BaseSectionConfig;

        let bay = |fire_rate: f32| SectionConfig {
            base: BaseSectionConfig {
                id: "bay".to_string(),

                health: 1.0,
                ..default()
            },
            kind: SectionKind::Torpedo(TorpedoSectionConfig {
                fire_rate,
                ..default()
            }),
        };

        assert!(
            errors(&lint_section_config(&bay(1.0), "s")).is_empty(),
            "fixture guard: a real cadence lints clean"
        );

        for rate in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let issues = lint_section_config(&bay(rate), "s");
            assert!(
                errors(&issues)
                    .iter()
                    .any(|issue| issue.message.contains("fire_rate")),
                "fire_rate {rate} must be a lint error: {issues:?}"
            );
        }
    }

    /// A CATALOG ship is linted where it is authored: its own section
    /// prototypes must resolve. This is what keeps a hull checked once eleven
    /// scenarios have stopped inlining it.
    #[test]
    fn a_catalog_ship_is_linted_where_it_is_authored() {
        let ship = |proto: &str| ShipDesignPrototype {
            id: "interceptor".into(),
            name: "Gunship".to_string(),
            design: ShipDesign {
                sections: vec![SpaceshipSectionConfig {
                    id: "fuselage".to_string(),
                    position: Vec3::ZERO,
                    rotation: Quat::IDENTITY,
                    source: SectionSource::prototype(proto),
                }],
                ..default()
            },
        };

        let issues = lint_ship_design_config(
            &ship("no_such_proto"),
            &sections(&["hull"]),
            &GameItems::default(),
            "base",
        );
        assert_eq!(issues.len(), 1, "{issues:?}");
        assert!(issues[0].message.contains("no_such_proto"));

        assert!(lint_ship_design_config(
            &ship("hull"),
            &sections(&["hull"]),
            &GameItems::default(),
            "base"
        )
        .is_empty());
    }

    /// A spawn may name a style, and the style has to be one the merged
    /// catalog actually holds - the same rule as a section prototype. A bare
    /// look is the undressed hull and passes.
    #[test]
    fn a_spawn_naming_an_unknown_style_is_refused() {
        let styles = GameStyles::new(
            vec![ShipStyleConfig {
                id: "armoured".into(),
                ..default()
            }],
            Vec::new(),
        );
        let lint = |look: ShipLook| {
            let mut issues = Vec::new();
            check_look("duelist", &look, "base", &styles, &mut issues);
            issues
        };

        let issues = lint(ShipLook::styled("nothing_authored"));
        assert!(
            errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("unknown style 'nothing_authored'")),
            "{issues:?}"
        );
        assert!(lint(ShipLook::styled("armoured")).is_empty());
        assert!(lint(ShipLook::default()).is_empty());
    }

    /// A spawn naming a palette the catalog lacks is refused, so the spawn
    /// never resolves a look that panics; a known palette over a style passes.
    #[test]
    fn a_spawn_naming_an_unknown_palette_is_refused() {
        use nova_ship::prelude::{FactionPaletteConfig, PaletteRoleType, ShipPaletteConfig};
        let styles = GameStyles::new(
            vec![ShipStyleConfig {
                id: "armoured".into(),
                ..default()
            }],
            vec![FactionPaletteConfig {
                id: "teal".into(),
                ..default()
            }],
        );
        let lint = |palette: &str| {
            let look = ShipLook {
                style: Some("armoured".into()),
                palette: Some(ShipPaletteConfig {
                    id: palette.into(),
                    role: PaletteRoleType::Armored,
                }),
            };
            let mut issues = Vec::new();
            check_look("duelist", &look, "base", &styles, &mut issues);
            issues
        };
        let issues = lint("nowhere");
        assert!(
            errors(&issues)
                .iter()
                .any(|issue| issue.message.contains("unknown palette 'nowhere'")),
            "{issues:?}"
        );
        let issues = lint("teal");
        assert!(
            !issues.iter().any(|issue| issue.message.contains("palette")),
            "{issues:?}"
        );
    }

    #[test]
    fn controller_steering_lag_must_be_positive_finite_and_computable() {
        use nova_ship::prelude::BaseSectionConfig;

        let controller = |steering_lag| SectionConfig {
            base: BaseSectionConfig {
                id: "computer".to_string(),

                health: 1.0,
                ..default()
            },
            kind: SectionKind::Controller(ControllerSectionConfig {
                steering_lag,
                ..default()
            }),
        };

        for invalid in [0.0, -0.5, f32::NAN, f32::INFINITY, f32::MIN_POSITIVE] {
            let issues = lint_section_config(&controller(invalid), "mod");
            assert_eq!(errors(&issues).len(), 1, "{invalid}: {issues:?}");
            assert!(issues[0].message.contains("steering_lag"));
        }
        assert!(lint_section_config(&controller(0.0001), "mod").is_empty());
        assert!(lint_section_config(&controller(0.5), "mod").is_empty());
    }

    #[test]
    fn reload_requires_a_valid_magazine_delay_and_amount() {
        let reload = |delay, amount| ReloadConfig::Batch(SectionReloadConfig { delay, amount });
        let check = |capacity, reload| {
            let mut issues = Vec::new();
            check_reload_config("weapon", capacity, reload, "mod", &mut issues);
            issues
        };
        let rounds = AmmoCapacity::Limited;

        assert!(check(rounds(500), reload(3.0, 200)).is_empty());
        for issues in [
            check(AmmoCapacity::Unlimited, reload(3.0, 200)),
            check(rounds(0), reload(3.0, 200)),
            check(rounds(500), reload(0.0, 200)),
            check(rounds(500), reload(f32::NAN, 200)),
            check(rounds(500), reload(3.0, 0)),
        ] {
            assert_eq!(errors(&issues).len(), 1, "{issues:?}");
        }
    }

    #[test]
    fn malformed_link_points_and_disconnected_ships_are_errors() {
        use nova_ship::prelude::{BaseSectionConfig, HullSectionConfig, LinkPoint};

        let malformed = SectionConfig {
            base: BaseSectionConfig {
                id: "bad".to_string(),
                link_points: vec![
                    LinkPoint {
                        id: "dup".to_string(),
                        position: Vec3::ZERO,
                        normal: Vec3::X,
                    },
                    LinkPoint {
                        id: "dup".to_string(),
                        position: Vec3::X,
                        normal: Vec3::ZERO,
                    },
                ],

                health: 1.0,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        let issues = lint_section_config(&malformed, "mod");
        assert!(
            issues
                .iter()
                .any(|issue| issue.message.contains("duplicate id")),
            "{issues:?}"
        );
        assert!(
            issues
                .iter()
                .any(|issue| issue.message.contains("zero normal")),
            "{issues:?}"
        );

        let no_points = SectionConfig {
            base: BaseSectionConfig {
                id: "empty".to_string(),

                health: 1.0,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        let catalog = KnownSections::from_configs([&no_points]);
        let mut action = spawn_ship("ship", "empty");
        let EventActionConfig::SpawnScenarioObject(object) = &mut action else {
            unreachable!()
        };
        let ScenarioObjectKind::Spaceship(ship) = &mut object.kind else {
            unreachable!()
        };
        let ShipDesignSource::Inline(design) = &mut ship.design else {
            unreachable!()
        };
        design.sections.push(SpaceshipSectionConfig {
            id: "second".to_string(),
            position: Vec3::X,
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype("empty"),
        });
        let scenario = scenario(vec![action], vec![]);
        let issues = lint_scenario(
            &scenario,
            &catalog,
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues
                .iter()
                .any(|issue| issue.message.contains("disconnected")),
            "{issues:?}"
        );
    }

    /// A scatter TEMPLATE ship with a bad prototype must flag like a directly
    /// spawned one.
    #[test]
    fn unknown_prototype_in_a_scatter_template_is_an_error() {
        let template = match spawn_ship("swarm_", "no_such_proto") {
            EventActionConfig::SpawnScenarioObject(config) => config,
            _ => unreachable!(),
        };
        let s = scenario(
            vec![EventActionConfig::ScatterObjects(ScatterObjectsConfig {
                id_prefix: "swarm_".to_string(),
                count: 2,
                seed: 1,
                region: ScatterRegion::Ring {
                    center: Meters3::ZERO,
                    inner: Meters(100.0),
                    outer: Meters(200.0),
                    y_min: Meters(-10.0),
                    y_max: Meters(10.0),
                },
                template,
                asteroid_radius: None,
                asteroid_designs: vec![],
                min_separation: None,
            })],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&["known_proto"]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(errs[0].message.contains("no_such_proto"));
    }
    /// Section overlaps: strictly-inside-the-cube errors; flush spine/side
    /// mounts pass (the fail-first is a half-embedded spine tube at z 0.5,
    /// the shape this check was born from).
    #[test]
    fn overlapping_sections_error_and_flush_sections_pass() {
        let ship_with = |tube_pos: Vec3| {
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "ship".to_string(),
                    name: "ship".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                    design: ShipDesignSource::Inline(ShipDesign {
                        sections: vec![
                            SpaceshipSectionConfig {
                                id: "a".to_string(),
                                position: Vec3::ZERO,
                                rotation: Quat::IDENTITY,
                                source: SectionSource::prototype("known"),
                            },
                            SpaceshipSectionConfig {
                                id: "b".to_string(),
                                position: tube_pos,
                                rotation: Quat::IDENTITY,
                                source: SectionSource::prototype("known"),
                            },
                        ],
                        ..default()
                    }),
                    ..default()
                }),
            })
        };

        // The failing shape: half-embedded on the spine.
        let s = scenario(vec![ship_with(Vec3::new(0.0, 0.0, 0.5))], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&["known"]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(
            issues
                .iter()
                .filter(|issue| issue.message.contains("overlap"))
                .count(),
            1,
            "{issues:?}"
        );

        // Flush side mount: legal.
        let s = scenario(vec![ship_with(Vec3::new(1.0, 0.0, 0.0))], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&["known"]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(issues.is_empty(), "{issues:?}");
    }

    /// Authorable colliders move the overlap threshold: two sections 0.8 apart
    /// clip as default unit cubes but sit flush once both tighten to a 0.8
    /// cube, and oversized colliders clip where unit cubes would not. Only
    /// INLINE colliders are resolved; prototypes fall back to the unit cube.
    #[test]
    fn overlap_uses_authored_collider_half_extents() {
        use nova_ship::prelude::{BaseSectionConfig, HullSectionConfig};

        // An inline hull section at `pos` with the given collider.
        let inline =
            |id: &str, pos: Vec3, collider: Option<SectionCollider>| SpaceshipSectionConfig {
                id: id.to_string(),
                position: pos,
                rotation: Quat::IDENTITY,
                source: SectionSource::Inline(SectionConfig {
                    base: BaseSectionConfig {
                        collider,
                        link_points: nova_ship::prelude::unit_cube_link_points(),

                        health: 1.0,
                        ..Default::default()
                    },
                    kind: SectionKind::Hull(HullSectionConfig {
                        render_mesh: None,
                        render_mesh_transform: None,
                    }),
                }),
            };

        let ship = |a: SpaceshipSectionConfig, b: SpaceshipSectionConfig| {
            EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
                base: BaseScenarioObjectConfig {
                    id: "ship".to_string(),
                    name: "ship".to_string(),
                    position: Meters3::ZERO,
                    rotation: Quat::IDENTITY,
                },
                kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                    design: ShipDesignSource::Inline(ShipDesign {
                        sections: vec![a, b],
                        ..default()
                    }),
                    ..default()
                }),
            })
        };

        let cube = |n: f32| {
            Some(SectionCollider::Cuboid {
                size: Vec3::splat(n),
            })
        };
        let x = |n: f32| Vec3::new(n, 0.0, 0.0);

        // 0.8 apart, default unit cubes: half-extents sum to 1.0 > 0.8 -> overlap.
        let s = scenario(
            vec![ship(
                inline("a", Vec3::ZERO, None),
                inline("b", x(0.8), None),
            )],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(
            issues
                .iter()
                .filter(|issue| issue.message.contains("overlap"))
                .count(),
            1,
            "unit cubes should clip: {issues:?}"
        );

        // Same spacing, both tightened to 0.8 cubes: sum 0.8 == distance -> flush.
        let s = scenario(
            vec![ship(
                inline("a", Vec3::ZERO, cube(0.8)),
                inline("b", x(0.8), cube(0.8)),
            )],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues
                .iter()
                .all(|issue| !issue.message.contains("overlap")),
            "tightened cubes are flush: {issues:?}"
        );

        // 1.5 apart, oversized 2.0 cubes: sum 2.0 > 1.5 -> overlap where unit
        // cubes (sum 1.0) would pass.
        let s = scenario(
            vec![ship(
                inline("a", Vec3::ZERO, cube(2.0)),
                inline("b", x(1.5), cube(2.0)),
            )],
            vec![],
        );
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(
            issues
                .iter()
                .filter(|issue| issue.message.contains("overlap"))
                .count(),
            1,
            "oversized cubes clip: {issues:?}"
        );

        // Capital-like 5x5x3 boxes mounted along Y are only three units deep
        // on that axis. Four units between their centres leaves one hull cell
        // between them; using unrotated extents falsely treated them as five
        // units deep and rejected this sandwich.
        let capital = Some(SectionCollider::Cuboid {
            size: Vec3::new(5.0, 5.0, 3.0),
        });
        let mut a = inline("a", Vec3::Y * 2.0, capital);
        let mut b = inline("b", Vec3::NEG_Y * 2.0, capital);
        a.rotation = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        b.rotation = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let s = scenario(vec![ship(a, b)], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues
                .iter()
                .all(|issue| !issue.message.contains("overlap")),
            "rotated capital boxes leave room for the middle hull: {issues:?}"
        );

        // Quarter-turned unit cubes can produce extents just over 0.5 due to
        // quaternion arithmetic. Grid neighbours that meet at an edge remain
        // flush rather than becoming a microscopic overlap.
        let mut a = inline("a", Vec3::ZERO, cube(1.0));
        let mut b = inline("b", Vec3::new(1.0, 1.0, 0.0), cube(1.0));
        a.rotation = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        b.rotation = Quat::from_rotation_y(std::f32::consts::FRAC_PI_2);
        let s = scenario(vec![ship(a, b)], vec![]);
        let issues = lint_scenario(
            &s,
            &sections(&[]),
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(
            issues
                .iter()
                .all(|issue| !issue.message.contains("overlap")),
            "rotated grid neighbours are flush within epsilon: {issues:?}"
        );
    }

    /// A two-section fixture used to prove that a direct mate authorizes an
    /// intentional collider overlap.
    fn ship_with_mated_overlap() -> (EventActionConfig, KnownSections) {
        use nova_ship::prelude::{BaseSectionConfig, HullSectionConfig, LinkPoint};

        let section = |id: &str, normal: Vec3| SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                collider: Some(SectionCollider::Cuboid {
                    size: Vec3::splat(2.0),
                }),
                link_points: vec![LinkPoint {
                    id: "mate".to_string(),
                    position: normal * 0.25,
                    normal,
                }],

                health: 1.0,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        let configs = [section("left", Vec3::X), section("right", Vec3::NEG_X)];
        let action = EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: "ship".to_string(),
                name: "ship".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                design: ShipDesignSource::Inline(ShipDesign {
                    sections: vec![
                        SpaceshipSectionConfig {
                            id: "left".to_string(),
                            position: Vec3::ZERO,
                            rotation: Quat::IDENTITY,
                            source: SectionSource::prototype("left"),
                        },
                        SpaceshipSectionConfig {
                            id: "right".to_string(),
                            position: Vec3::X * 0.5,
                            rotation: Quat::IDENTITY,
                            source: SectionSource::prototype("right"),
                        },
                    ],
                    ..default()
                }),
                ..default()
            }),
        });
        (action, KnownSections::from_configs(&configs))
    }

    #[test]
    fn directly_mated_sections_may_overlap() {
        let (action, catalog) = ship_with_mated_overlap();
        let s = scenario(vec![action], vec![]);
        let issues = lint_scenario(
            &s,
            &catalog,
            &ships(&[]),
            &stations(&[]),
            &known(&["test_scenario"]),
            &GameItems::default(),
            &GameStyles::default(),
            &asteroids(),
        );
        assert!(issues.is_empty(), "{issues:?}");
    }

    /// One partial unmated overlap on a sound hull: an error, naming editor
    /// Play, in every strict lane (catalog, inline spawn); a warning only when
    /// the hull is judged for an editor Play launch; an error on a station's
    /// hull either way. The pod reaches 0.2 cells into `arm` and shares no
    /// socket with it.
    #[test]
    fn only_editor_play_admits_one_partial_overlap_and_a_station_never() {
        use nova_ship::prelude::{
            unit_cube_link_points, BaseSectionConfig, HullSectionConfig, LinkPoint,
        };

        use super::super::{
            fixtures::{asteroids, known, scenario, ships, stations},
            lint_scenario, lint_scenario_for_launch, lint_station_design, LintSeverity,
        };

        let prototype = |id: &str, size: Vec3, link_points: Vec<LinkPoint>| SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                collider: Some(SectionCollider::Cuboid { size }),
                link_points,
                health: 1.0,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        let pod_socket = vec![LinkPoint {
            id: "negative_x".to_string(),
            position: Vec3::NEG_X * 0.5,
            normal: Vec3::NEG_X,
        }];
        let catalog = KnownSections::from_configs(&[
            prototype("cube", Vec3::ONE, unit_cube_link_points()),
            prototype("pod", Vec3::new(1.0, 1.0, 1.4), pod_socket),
        ]);
        let placed = |id: &str, position: Vec3, source: &str| SpaceshipSectionConfig {
            id: id.to_string(),
            position,
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype(source),
        };
        let hull = ShipDesign {
            sections: vec![
                placed("core", Vec3::ZERO, "cube"),
                placed("aft", Vec3::Z, "cube"),
                placed("pod", Vec3::X, "pod"),
                placed("arm", Vec3::new(1.0, 0.0, 1.0), "cube"),
            ],
            ..default()
        };
        let overlaps = |issues: &[LintIssue]| -> Vec<(LintSeverity, bool)> {
            issues
                .iter()
                .filter(|issue| issue.message.contains("'pod'") && issue.message.contains("'arm'"))
                .map(|issue| (issue.severity, issue.message.contains(EDITOR_PLAY_ONLY)))
                .collect()
        };

        let ship = ShipDesignPrototype {
            id: "pod_ship".into(),
            name: "Pod Ship".to_string(),
            design: hull.clone(),
        };
        let items = GameItems::default();
        let strict = lint_ship_design_config(&ship, &catalog, &items, "pod_ship");
        assert_eq!(strict.len(), 1, "{strict:?}");
        assert_eq!(overlaps(&strict), vec![(LintSeverity::Error, true)]);
        let play = lint_ship_design_for_launch(
            &ship,
            HullAdmissionType::EditorPlay,
            &catalog,
            &items,
            "pod_ship",
        );
        assert_eq!(play.len(), 1, "{play:?}");
        assert_eq!(overlaps(&play), vec![(LintSeverity::Warn, false)]);

        // The same hull spawned inline: the scenario lint is strict unless
        // the launch is named.
        let range = scenario(
            vec![EventActionConfig::SpawnScenarioObject(
                ScenarioObjectConfig {
                    base: BaseScenarioObjectConfig {
                        id: "pod_ship".to_string(),
                        name: "Pod Ship".to_string(),
                        position: Meters3::ZERO,
                        rotation: Quat::IDENTITY,
                    },
                    kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                        design: ShipDesignSource::Inline(hull.clone()),
                        ..default()
                    }),
                },
            )],
            vec![],
        );
        let lint_range = |admission| {
            lint_scenario_for_launch(
                &range,
                admission,
                &catalog,
                &ships(&[]),
                &stations(&[]),
                &known(&[]),
                &items,
                &GameStyles::default(),
                &asteroids(),
            )
        };
        let default = lint_scenario(
            &range,
            &catalog,
            &ships(&[]),
            &stations(&[]),
            &known(&[]),
            &items,
            &GameStyles::default(),
            &asteroids(),
        );
        assert_eq!(overlaps(&default), vec![(LintSeverity::Error, true)]);
        assert_eq!(
            overlaps(&lint_range(HullAdmissionType::Strict)),
            overlaps(&default)
        );
        assert_eq!(
            overlaps(&lint_range(HullAdmissionType::EditorPlay)),
            vec![(LintSeverity::Warn, false)]
        );

        let station = StationDesign {
            hull,
            research: vec![],
        };
        let issues = lint_station_design(
            "pod_station",
            &station,
            &catalog,
            &items,
            &GameResearchTree::default(),
            "pod_station",
        );
        assert_eq!(overlaps(&issues), vec![(LintSeverity::Error, false)]);
    }

    /// Play checks a ready-made design by its resolved sections. A catalog
    /// section that keeps a part still has its recipe in the catalog, so only a
    /// section the design itself writes inline is held to the recipe rule.
    #[test]
    fn play_takes_a_design_whose_catalog_section_keeps_a_part() {
        use nova_ship::prelude::{unit_cube_link_points, BaseSectionConfig, HullSectionConfig};

        let mut plate = SectionConfig {
            base: BaseSectionConfig {
                id: "plate".to_string(),
                health: 1.0,
                link_points: unit_cube_link_points(),
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        plate.base.strip_keep = Some("base/Panel".into());
        let catalog = KnownSections::from_configs(std::slice::from_ref(&plate));
        let refusals = |source: SectionSource| -> Vec<String> {
            let design = ShipDesignPrototype {
                id: "hauler".into(),
                name: "Hauler".to_string(),
                design: ShipDesign {
                    sections: vec![SpaceshipSectionConfig {
                        id: "core".to_string(),
                        position: Vec3::ZERO,
                        rotation: Quat::IDENTITY,
                        source,
                    }],
                    ..default()
                },
            };
            let range = scenario(
                vec![EventActionConfig::SpawnScenarioObject(
                    ScenarioObjectConfig {
                        base: BaseScenarioObjectConfig {
                            id: "hauler_1".to_string(),
                            name: "Hauler".to_string(),
                            position: Meters3::ZERO,
                            rotation: Quat::IDENTITY,
                        },
                        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                            design: ShipDesignSource::prototype("hauler"),
                            ..default()
                        }),
                    },
                )],
                vec![],
            );
            lint_scenario_for_launch(
                &range,
                HullAdmissionType::EditorPlay,
                &catalog,
                &KnownShipDesigns::from_configs([&design]),
                &stations(&[]),
                &known(&[]),
                &nova_gameplay::test_support::test_items(),
                &GameStyles::default(),
                &asteroids(),
            )
            .into_iter()
            .filter(|issue| issue.message.contains("strip_keep"))
            .map(|issue| issue.message)
            .collect()
        };

        assert_eq!(refusals(SectionSource::prototype("plate")), [""; 0]);
        assert_eq!(refusals(SectionSource::Inline(plate.clone())).len(), 1);
    }

    /// A hull whose link-point graph does not derive still has AUTHORED mates,
    /// and a seam the author mated is not an overlap.
    ///
    /// The fault such a hull HAS - here a disconnected component - is reported
    /// once, in the words that name it. Reading the mate set of a hull that
    /// fails to derive as EMPTY instead reported every intentional interface as
    /// interpenetration, which is both wrong and the loudest thing the author
    /// would have seen. What genuinely mates with nothing and is buried anyway
    /// is still reported.
    #[test]
    fn a_hull_that_fails_the_graph_still_exempts_its_authored_mates() {
        use nova_ship::prelude::{BaseSectionConfig, HullSectionConfig, LinkPoint};

        let box_collider = Some(SectionCollider::Cuboid {
            size: Vec3::splat(2.0),
        });
        let mating = |id: &str, normal: Vec3| SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                collider: box_collider,
                link_points: vec![LinkPoint {
                    id: "mate".to_string(),
                    position: normal * 0.25,
                    normal,
                }],

                health: 1.0,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        // No sockets at all: it can mate with nothing, so it stands in a
        // component of its own and the graph never derives.
        let loose = SectionConfig {
            base: BaseSectionConfig {
                id: "loose".to_string(),
                collider: box_collider,

                health: 1.0,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        let configs = [mating("left", Vec3::X), mating("right", Vec3::NEG_X), loose];

        let section = |id: &str, prototype: &str, position: Vec3| SpaceshipSectionConfig {
            id: id.to_string(),
            position,
            rotation: Quat::IDENTITY,
            source: SectionSource::prototype(prototype),
        };
        let ship = ShipDesignPrototype {
            id: "drifter".into(),
            name: "Drifter".to_string(),
            design: ShipDesign {
                sections: vec![
                    // Mated, and deliberately interlocking: half a cell apart
                    // with two-cell boxes.
                    section("left", "left", Vec3::ZERO),
                    section("right", "right", Vec3::X * 0.5),
                    // Mated with nothing, and buried in each other.
                    section("loose_a", "loose", Vec3::X * 50.0),
                    section("loose_b", "loose", Vec3::X * 50.25),
                ],
                ..default()
            },
        };

        let issues = lint_ship_design_config(
            &ship,
            &KnownSections::from_configs(&configs),
            &GameItems::default(),
            "base",
        );
        let overlaps: Vec<_> = issues
            .iter()
            .filter(|issue| issue.message.contains("overlap"))
            .collect();
        assert_eq!(overlaps.len(), 1, "{issues:?}");
        assert!(
            overlaps[0].message.contains("'loose_a'") && overlaps[0].message.contains("'loose_b'"),
            "the mated seam is exempt, the buried pair is not: {issues:?}"
        );
        assert!(
            issues
                .iter()
                .any(|issue| issue.message.contains("disconnected")),
            "the hull still hears the fault it has: {issues:?}"
        );
    }

    #[test]
    fn turret_joint_tree_wellformedness_is_linted() {
        use nova_ship::prelude::{
            BaseSectionConfig, MuzzleConfig, TurretJoint, TurretSectionConfig,
        };

        fn joint(
            axis: Option<Vec3>,
            min: Option<f32>,
            max: Option<f32>,
            muzzle: bool,
            children: Vec<TurretJoint>,
        ) -> TurretJoint {
            TurretJoint {
                name: None,
                offset: Vec3::ZERO,
                axis,
                speed: std::f32::consts::PI,
                min,
                max,
                render_mesh: None,
                render_mesh_transform: None,
                muzzle: muzzle.then(|| MuzzleConfig {
                    id: "main".to_string(),
                    fire_rate: 10.0,
                    muzzle_effect: None,
                }),
                children,
            }
        }
        let turret = |root: TurretJoint| SectionConfig {
            base: BaseSectionConfig {
                id: "t".to_string(),

                health: 1.0,
                ..Default::default()
            },
            kind: SectionKind::Turret(TurretSectionConfig {
                root,
                ..Default::default()
            }),
        };

        // Valid: a hinge over a muzzle leaf, and the shipped default, pass clean.
        let ok = joint(
            Some(Vec3::Y),
            None,
            None,
            false,
            vec![joint(None, None, None, true, vec![])],
        );
        assert!(lint_section_config(&turret(ok), "s").is_empty());
        assert!(
            lint_section_config(&turret(TurretSectionConfig::default().root), "s").is_empty(),
            "the shipped default turret must lint clean"
        );

        // No muzzle anywhere -> error (can never fire).
        let none = joint(Some(Vec3::Y), None, None, false, vec![]);
        assert!(errors(&lint_section_config(&turret(none), "s"))
            .iter()
            .any(|i| i.message.contains("no muzzle")));

        // Degenerate hinge axis -> error.
        let zero = joint(
            Some(Vec3::ZERO),
            None,
            None,
            false,
            vec![joint(None, None, None, true, vec![])],
        );
        assert!(errors(&lint_section_config(&turret(zero), "s"))
            .iter()
            .any(|i| i.message.contains("degenerate hinge axis")));

        // min > max -> error (locked shut).
        let inverted = joint(
            Some(Vec3::X),
            Some(1.0),
            Some(-1.0),
            false,
            vec![joint(None, None, None, true, vec![])],
        );
        assert!(errors(&lint_section_config(&turret(inverted), "s"))
            .iter()
            .any(|i| i.message.contains("exceeds max")));

        // Rotation limits on a FIXED node -> warning, not error.
        let limits_no_axis = joint(None, Some(-1.0), Some(1.0), true, vec![]);
        let issues = lint_section_config(&turret(limits_no_axis), "s");
        assert!(errors(&issues).is_empty(), "{issues:?}");
        assert!(
            issues.iter().any(|i| i.message.contains("no `axis`")),
            "{issues:?}"
        );

        // F10: a non-positive fire_rate used to panic the ship spawn outright
        // (`1.0 / 0.0` into `Duration::from_secs_f32`). The runtime clamps it
        // now, so authoring it must fail HERE, with the field named, rather
        // than silently firing at the clamp's absurd rate.
        for rate in [0.0, -1.0, f32::NAN] {
            let mut leaf = joint(None, None, None, true, vec![]);
            leaf.muzzle.as_mut().unwrap().fire_rate = rate;
            let bad = joint(Some(Vec3::Y), None, None, false, vec![leaf]);
            let issues = lint_section_config(&turret(bad), "s");
            assert!(
                errors(&issues)
                    .iter()
                    .any(|i| i.message.contains("fire_rate")),
                "fire_rate {rate} must be a lint error: {issues:?}"
            );
        }

        // A muzzle id is the handle a patch and an editor row hold a barrel
        // by. Two barrels answering to one name is a turret no patch can
        // address, and an unnamed one is a barrel nothing can reach.
        let mut left = joint(None, None, None, true, vec![]);
        left.muzzle.as_mut().unwrap().id = "left".to_string();
        let mut right = joint(None, None, None, true, vec![]);
        right.muzzle.as_mut().unwrap().id = "left".to_string();
        let twin = joint(Some(Vec3::Y), None, None, false, vec![left, right.clone()]);
        assert!(
            errors(&lint_section_config(&turret(twin), "s"))
                .iter()
                .any(|i| i.message.contains("share the id 'left'")),
            "a duplicated muzzle id is an error"
        );

        let mut nameless = joint(None, None, None, true, vec![]);
        nameless.muzzle.as_mut().unwrap().id = "  ".to_string();
        let bad = joint(Some(Vec3::Y), None, None, false, vec![nameless]);
        assert!(
            errors(&lint_section_config(&turret(bad), "s"))
                .iter()
                .any(|i| i.message.contains("empty id")),
            "and so is a barrel with no name at all"
        );

        // The twin that IS authorable: two barrels, two ids.
        let mut port = joint(None, None, None, true, vec![]);
        port.muzzle.as_mut().unwrap().id = "left".to_string();
        let named = joint(Some(Vec3::Y), None, None, false, vec![port, right]);
        let mut named = turret(named);
        let SectionKind::Turret(config) = &mut named.kind else {
            panic!("a turret");
        };
        config.root.children[1].muzzle.as_mut().unwrap().id = "right".to_string();
        assert!(lint_section_config(&named, "s").is_empty());
    }

    #[test]
    fn section_catalog_keeps_last_wins_collider_data() {
        use nova_ship::prelude::{BaseSectionConfig, HullSectionConfig};

        let section = |size: f32| SectionConfig {
            base: BaseSectionConfig {
                id: "contested".to_string(),
                collider: Some(SectionCollider::Cuboid {
                    size: Vec3::splat(size),
                }),

                health: 1.0,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        let configs = [section(1.0), section(2.0)];
        let catalog = KnownSections::from_configs(&configs);
        assert_eq!(
            catalog.get("contested").unwrap().base.collider,
            Some(SectionCollider::Cuboid {
                size: Vec3::splat(2.0)
            })
        );
    }

    #[test]
    fn cargo_intake_lint_rejects_bad_volumes_bad_speeds_a_gap_past_the_reach_a_missing_door_track_and_an_empty_file(
    ) {
        use nova_ship::prelude::{BaseSectionConfig, SectionAnimation, SectionAnimationMotion};

        let door = SectionAnimation {
            cue: SectionAnimationCue::IntakeDoor,
            node_prefix: "intake_slat_".to_string(),
            motion: SectionAnimationMotion::Fold {
                degrees: 80.0,
                slat_width: 0.1458,
                slat_thickness: 0.02,
            },
            open_seconds: 1.2,
            close_seconds: 1.2,
        };
        let good = CargoIntakeSectionConfig {
            render_mesh: "intake.glb#Scene0".into(),
            render_mesh_transform: None,
            canister_mesh: "canister.glb#Scene0".into(),
            door_sound: "door.wav".into(),
            eject_sound: "eject.wav".into(),
            take_sound: "take.wav".into(),
            capture_gap: Meters(1.0),
            aperture_width: Meters(14.1),
            aperture_height: Meters(16.0),
            eject_speed: MetersPerSecond(3.0),
            pull_range: Meters(40.0),
            pull_speed: MetersPerSecond(5.0),
        };
        let section = |collider, animations: Vec<SectionAnimation>, intake| SectionConfig {
            base: BaseSectionConfig {
                id: "intake".to_string(),
                collider,
                animations,

                health: 1.0,
                ..default()
            },
            kind: SectionKind::CargoIntake(intake),
        };
        let cuboid = Some(SectionCollider::Cuboid {
            size: Vec3::new(2.0, 2.0, 1.0),
        });
        let lint = |collider, animations, intake| {
            lint_section_config(&section(collider, animations, intake), "s")
        };

        assert!(lint(cuboid, vec![door.clone()], good.clone()).is_empty());

        let refused = |issues: Vec<LintIssue>, needle: &str| {
            let errs = errors(&issues);
            assert_eq!(errs.len(), 1, "{needle}: {issues:?}");
            assert!(errs[0].message.contains(needle), "{needle}: {issues:?}");
        };
        refused(
            lint(None, vec![door.clone()], good.clone()),
            "Cuboid collider",
        );
        refused(
            lint(
                Some(SectionCollider::Sphere { radius: 1.0 }),
                vec![door.clone()],
                good.clone(),
            ),
            "Cuboid collider",
        );
        refused(lint(cuboid, vec![], good.clone()), "IntakeDoor");
        for bad in [0.0, -1.0, f32::NAN, f32::INFINITY] {
            let mut intake = good.clone();
            intake.capture_gap = Meters(bad);
            refused(lint(cuboid, vec![door.clone()], intake), "capture_gap");
            let mut intake = good.clone();
            intake.aperture_width = Meters(bad);
            refused(lint(cuboid, vec![door.clone()], intake), "aperture_width");
            let mut intake = good.clone();
            intake.aperture_height = Meters(bad);
            refused(lint(cuboid, vec![door.clone()], intake), "aperture_height");
            let mut intake = good.clone();
            intake.eject_speed = MetersPerSecond(bad);
            refused(lint(cuboid, vec![door.clone()], intake), "eject_speed");
            let mut intake = good.clone();
            intake.pull_range = Meters(bad);
            refused(lint(cuboid, vec![door.clone()], intake), "pull_range");
            let mut intake = good.clone();
            intake.pull_speed = MetersPerSecond(bad);
            refused(lint(cuboid, vec![door.clone()], intake), "pull_speed");
        }
        let mut short = good.clone();
        short.pull_range = good.capture_gap;
        refused(
            lint(cuboid, vec![door.clone()], short),
            "capture_gap 1 m must be less than pull_range 1 m",
        );
        let mut unnamed = good.clone();
        unnamed.take_sound = String::new().into();
        refused(
            lint(cuboid, vec![door.clone()], unnamed),
            "take_sound names no file",
        );
        let docking = |docking| SectionConfig {
            base: BaseSectionConfig {
                id: "port".to_string(),
                collider: None,
                animations: vec![SectionAnimation {
                    cue: SectionAnimationCue::DockTube,
                    node_prefix: "dock_tube".to_string(),
                    motion: SectionAnimationMotion::Translate {
                        offset: Vec3::NEG_Z * 0.5,
                    },
                    open_seconds: 1.2,
                    close_seconds: 0.8,
                }],

                health: 1.0,
                ..default()
            },
            kind: SectionKind::Docking(docking),
        };
        assert!(
            lint_section_config(&docking(DockingSectionConfig::default()), "s").is_empty(),
            "a port with no sounds is silent, not wrong"
        );
        let unnamed = DockingSectionConfig {
            clamp_sound: Some(String::new().into()),
            ..default()
        };
        let issues = lint_section_config(&docking(unnamed), "s");
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(
            errs[0].message.contains("clamp_sound names no file"),
            "{issues:?}"
        );
        let lance = |railgun| SectionConfig {
            base: BaseSectionConfig {
                id: "lance".to_string(),

                health: 1.0,
                ..default()
            },
            kind: SectionKind::Railgun(railgun),
        };
        assert!(
            errors(&lint_section_config(
                &lance(RailgunSectionConfig::default()),
                "s"
            ))
            .is_empty(),
            "a lance with no sounds falls back, it is not wrong"
        );
        let unnamed = RailgunSectionConfig {
            ammo: "base/RailSlug".into(),
            impact_sound: Some(String::new().into()),
            ..default()
        };
        let issues = lint_section_config(&lance(unnamed), "s");
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(
            errs[0].message.contains("impact_sound names no file"),
            "{issues:?}"
        );
        let mut deep = good.clone();
        deep.capture_gap = Meters(40.0);
        refused(
            lint(cuboid, vec![door.clone()], deep),
            "must be less than pull_range",
        );
        let mut wide = good;
        wide.aperture_width = Meters(20.1);
        refused(
            lint(cuboid, vec![door], wide),
            "wider than the collider face",
        );
    }

    /// A section whose recipe names `parts` and `strip_yield`.
    fn recipe_section(parts: &[(&str, u32)], strip_yield: f32) -> (SectionConfig, RecipeDesign) {
        use nova_ship::prelude::{BaseSectionConfig, HullSectionConfig, SectionKind};
        let config = SectionConfig {
            base: BaseSectionConfig {
                id: "pdc".to_string(),
                strip_yield: Some(strip_yield),
                health: 1.0,
                ..default()
            },
            kind: SectionKind::Hull(HullSectionConfig::default()),
        };
        (
            config,
            nova_gameplay::test_support::test_section_recipe("pdc", parts),
        )
    }

    fn recipe_issues(
        (config, recipe): &(SectionConfig, RecipeDesign),
        items: &GameItems,
    ) -> Vec<LintIssue> {
        lint_section_recipe(config, Some(recipe), items, 0.5, "pdc")
    }

    /// The single recipe error must contain `needle`.
    fn recipe_refused(config: &(SectionConfig, RecipeDesign), items: &GameItems, needle: &str) {
        let issues = recipe_issues(config, items);
        let errs = errors(&issues);
        assert_eq!(errs.len(), 1, "{issues:?}");
        assert!(errs[0].message.contains(needle), "{issues:?}");
    }

    #[test]
    fn a_buildable_recipe_that_strips_below_its_price_is_clean() {
        let items = nova_gameplay::test_support::test_items();
        let pdc = recipe_section(
            &[
                ("base/Composite", 1),
                ("base/Capacitor", 1),
                ("base/Mechanism", 1),
                ("base/Panel", 2),
            ],
            0.5,
        );
        assert!(recipe_issues(&pdc, &items).is_empty());
    }

    #[test]
    fn a_recipe_part_no_catalog_holds_is_an_error() {
        let items = nova_gameplay::test_support::test_items();
        recipe_refused(
            &recipe_section(&[("NoSuchPart", 1)], 0.5),
            &items,
            "unknown item 'NoSuchPart'",
        );
    }

    #[test]
    fn a_recipe_part_outside_the_parts_category_is_an_error() {
        let items = nova_gameplay::test_support::test_items();
        recipe_refused(
            &recipe_section(&[("base/Rations", 1)], 0.5),
            &items,
            "not Parts",
        );
    }

    #[test]
    fn a_recipe_part_counted_zero_is_an_error() {
        let items = nova_gameplay::test_support::test_items();
        recipe_refused(
            &recipe_section(&[("base/Panel", 0)], 0.5),
            &items,
            "count 0",
        );
    }

    #[test]
    fn a_strip_yield_outside_zero_to_one_is_an_error() {
        let items = nova_gameplay::test_support::test_items();
        for bad in [0.0, -0.5, 1.01, f32::NAN] {
            recipe_refused(
                &recipe_section(&[("base/Panel", 2)], bad),
                &items,
                "outside (0, 1]",
            );
        }
        let full = recipe_section(&[("base/Panel", 2)], 1.0);
        assert!(recipe_issues(&full, &items).is_empty());
    }

    #[test]
    fn a_recipe_that_keeps_a_part_it_does_not_name_is_an_error() {
        let items = nova_gameplay::test_support::test_items();
        let mut config = recipe_section(&[("base/Panel", 2)], 0.5);
        config.0.base.strip_keep = Some("base/Panel".into());
        assert!(recipe_issues(&config, &items).is_empty());
        assert!(lint_strip_keep(&config.0, None, "pdc").is_some());
        config.0.base.strip_keep = Some("base/Frame".into());
        recipe_refused(&config, &items, "strip_keep 'base/Frame'");
    }

    /// A part with a one-credit ask can round to the same bid.
    #[test]
    fn a_recipe_that_strips_for_its_price_or_more_is_an_error() {
        use nova_gameplay::prelude::{ItemCategoryType, ItemDesign};
        let items = GameItems::new([ItemDesign {
            id: "Gold".into(),
            name: "Gold".to_string(),
            about: "Sells at what it costs.".to_string(),
            category: ItemCategoryType::Parts,
            mass_g: 1_000,
            target_price_cr: 1,
        }]);
        let partial = recipe_section(&[("Gold", 2)], 0.5);
        assert!(recipe_issues(&partial, &items).is_empty());
        let full = recipe_section(&[("Gold", 2)], 1.0);
        recipe_refused(&full, &items, "not below");
    }
}
