//! Semantic linker, validator, derived indexes, and runtime math for `.nova` worlds.

use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};

use crate::{
    ast::*,
    expr::{eval_expr, EvalError},
    lexer::Span,
};

/// A single mod package consisting of its mod ID, declared dependencies, and parsed `.nova` files.
#[derive(Clone, Debug)]
pub struct ModPackage {
    /// Mod namespace ID (e.g. `"base"`, `"frontier"`).
    pub id: String,
    /// Direct dependencies (e.g. `["base"]`).
    pub dependencies: Vec<String>,
    /// Parsed `.nova` files belonging to this mod, in manifest order.
    pub files: Vec<NovaFile>,
}

/// Source that unlocks a recipe via `unlock_recipe(<recipe>)`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UnlockerSource {
    /// Research node ID.
    Research(SlashId),
    /// Scenario ID.
    Scenario(SlashId),
    /// Start role grant ID.
    StartRole(SlashId),
    /// Global event handler (by event name).
    GlobalEvent(String),
}

/// One visual band derived automatically for the Research UI from item crafting complexity.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResearchBand {
    /// 1-based visual band number (Band 1, Band 2, ...).
    pub band: usize,
    /// Maximum item crafting complexity consumed by nodes in this band.
    pub item_complexity: usize,
    /// Research node IDs in this band, ordered by topological `needs` DAG depth then ID.
    pub nodes: Vec<SlashId>,
}

/// A unit price quote at a station for one item at current stock `q` and baseline `target`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PriceQuote {
    /// Anchor price at equilibrium (`q == target`).
    pub anchor_cr: u64,
    /// Clamped scarcity multiplier `M(q, T)`.
    pub multiplier: f64,
    /// Player buys from station (strictly >= bid when anchor > 0).
    pub ask_cr: u64,
    /// Player sells to station.
    pub bid_cr: u64,
}

/// Location of a declaration in one of the input mod packages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeclarationSource {
    /// ID of the package that supplied the declaration.
    pub package: String,
    /// Index into that package's parsed files, in manifest order.
    pub file: usize,
    /// Declaration span within that file.
    pub span: Span,
}

type NamedSources = BTreeMap<(&'static str, String), DeclarationSource>;

fn locate_errors(errors: &mut [CompileError], source: &DeclarationSource) {
    for error in errors {
        error.source = Some(source.clone());
    }
}

/// Semantic compilation / lint error.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CompileError {
    /// Machine-readable error code (e.g. `"id_collision"`, `"unpriced_stock"`).
    pub code: &'static str,
    /// Human-readable diagnostic message.
    pub message: String,
    source: Option<DeclarationSource>,
}

impl CompileError {
    fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            source: None,
        }
    }
    /// The declaration that produced this error.
    pub fn location(&self) -> &DeclarationSource {
        self.source
            .as_ref()
            .expect("compiler error must have a source")
    }
}

impl fmt::Display for CompileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ERR[{}]: {}", self.code, self.message)
    }
}

impl std::error::Error for CompileError {}

/// Fully validated, merged `.nova` world with all derived indexes precomputed.
#[derive(Clone, Debug)]
pub struct CompiledWorld {
    named_sources: NamedSources,
    global_event_sources: Vec<DeclarationSource>,
    /// Pricing & scarcity constants.
    pub pricing: PricingConsts,
    /// Salvage constants.
    pub salvage: SalvageConsts,
    /// Cargo capacity & advancement scaling constants.
    pub cargo_consts: CargoConsts,
    /// Wildcard-capable hull repair rules.
    pub hull_repairs: BTreeMap<IdPattern, HullRepairDecl>,
    /// Merged items by ID.
    pub items: BTreeMap<SlashId, ItemDecl>,
    /// Merged 3D sections by ID.
    pub sections: BTreeMap<SlashId, SectionDecl>,
    /// Merged standalone recipes by ID.
    pub recipes: BTreeMap<SlashId, RecipeDecl>,
    /// Merged research nodes by ID.
    pub research: BTreeMap<SlashId, ResearchDecl>,
    /// Merged unified cargo tables (`items + credits`) by ID.
    pub cargo_tables: BTreeMap<SlashId, CargoDecl>,
    /// Merged asteroids by ID.
    pub asteroids: BTreeMap<SlashId, AsteroidDecl>,
    /// Global mod event handlers (in load order).
    pub global_events: Vec<EventHandler>,
    /// Merged hull cladding styles by ID.
    pub styles: BTreeMap<SlashId, StyleDecl>,
    /// Merged faction generator profiles by ID.
    pub faction_profiles: BTreeMap<SlashId, FactionProfileDecl>,
    /// Pure 3D ship blueprints by ID.
    pub ships: BTreeMap<SlashId, HullBlueprintDecl>,
    /// Pure 3D station blueprints by ID.
    pub stations: BTreeMap<SlashId, HullBlueprintDecl>,
    /// Merged station board / milestone jobs by ID.
    pub jobs: BTreeMap<SlashId, JobDecl>,
    /// Merged New Game starter roles by ID.
    pub start_roles: BTreeMap<SlashId, StartRoleDecl>,
    /// Merged open-world encounters by ID.
    pub encounters: BTreeMap<SlashId, EncounterDecl>,
    /// Merged scenarios by ID.
    pub scenarios: BTreeMap<SlashId, ScenarioDecl>,

    // ---- Derived read-only indexes ----
    /// Recipes unlocked by at least one source (`unlock_recipe`). Empty => open at start.
    pub lock_index: BTreeMap<SlashId, BTreeSet<UnlockerSource>>,
    /// Derived crafting complexity per item (`0` = raw, `1 + max(input)` = crafted).
    pub item_complexity: BTreeMap<SlashId, usize>,
    /// Topological `needs` depth per research node (`0` = root).
    pub research_depth: BTreeMap<SlashId, usize>,
    /// Normalized civilization advancement threshold (`0.0..=1.0`) per research node.
    pub research_advancement: BTreeMap<SlashId, f64>,
    /// Derived visual bands for the Research UI, ordered from lowest to highest complexity.
    pub research_bands: Vec<ResearchBand>,
    /// Resolved equilibrium anchor prices (explicit `target_price_cr` or unambiguous single-recipe derivation).
    pub anchor_prices: BTreeMap<SlashId, u64>,
    /// Items that automatically display an Inventory "Use" button (matched by global `on OnItemUsed`).
    pub usable_items: BTreeSet<SlashId>,
}

impl CompiledWorld {
    /// Source of a surviving named declaration, keyed by its `.nova` kind and ID.
    pub fn named_source(&self, kind: &'static str, id: &str) -> &DeclarationSource {
        &self.named_sources[&(kind, id.to_owned())]
    }

    /// Source of the global handler at this index in [`Self::global_events`].
    pub fn global_event_source(&self, index: usize) -> &DeclarationSource {
        &self.global_event_sources[index]
    }

    /// Returns true if `recipe_id` is locked at New Game (at least one unlocker targets it).
    pub fn is_recipe_locked_at_start(&self, recipe_id: &SlashId) -> bool {
        self.lock_index
            .get(recipe_id)
            .is_some_and(|u| !u.is_empty())
    }

    /// Returns true if `recipe_id` is unlocked given `completed` unlockers (`any` / OR rule).
    pub fn is_recipe_unlocked(
        &self,
        recipe_id: &SlashId,
        completed: &BTreeSet<UnlockerSource>,
    ) -> bool {
        match self.lock_index.get(recipe_id) {
            None => true,
            Some(unlockers) if unlockers.is_empty() => true,
            Some(unlockers) => unlockers.iter().any(|src| completed.contains(src)),
        }
    }

    /// Resolves the most specific `hull_repair` rule for `section_id` (`exact > mod/* > *`).
    pub fn resolve_hull_repair(&self, section_id: &SlashId) -> Option<&HullRepairDecl> {
        self.hull_repairs
            .values()
            .filter(|rule| rule.target.matches(section_id))
            .max_by_key(|rule| rule.target.specificity())
    }

    /// Computes required units for a repeating (or non-repeating) research node at 0-based `level`.
    pub fn research_cost_at_level(
        &self,
        node_id: &SlashId,
        level: u64,
    ) -> Result<Vec<(SlashId, u64, f64)>, EvalError> {
        let node = &self.research[node_id];
        let scale = if node.repeats {
            if let Some(formula) = &node.repeat_scale {
                let mut vars = BTreeMap::new();
                vars.insert("level", level as f64);
                eval_expr(formula, &vars)?
            } else {
                1.0
            }
        } else {
            1.0
        };
        Ok(node
            .cost
            .iter()
            .map(|line| {
                let qty = ((line.count as f64) * scale).ceil().max(1.0) as u64;
                (line.item.clone(), qty, line.duration_secs)
            })
            .collect())
    }

    /// Computes total parallel wall-clock duration for a research node at `level` when fully supplied.
    pub fn research_parallel_duration_secs(
        &self,
        node_id: &SlashId,
        level: u64,
    ) -> Result<f64, EvalError> {
        let lines = self.research_cost_at_level(node_id, level)?;
        Ok(lines
            .into_iter()
            .map(|(_, qty, dur)| (qty as f64) * dur)
            .fold(0.0_f64, f64::max))
    }

    /// Evaluates the credit and item quantity advancement multipliers at `adv` (`0.0..=1.0`).
    pub fn cargo_adv_multipliers(&self, adv: f64) -> Result<(f64, f64), EvalError> {
        let mut vars = BTreeMap::new();
        vars.insert("adv", adv.clamp(0.0, 1.0));
        let cr_scale = eval_expr(&self.cargo_consts.credits_adv_scale, &vars)?;
        let qty_scale = eval_expr(&self.cargo_consts.item_qty_adv_scale, &vars)?;
        Ok((cr_scale.max(0.0), qty_scale.max(0.0)))
    }

    /// Computes a single-unit station price quote for `item_id` at live stock `q` and target `target`.
    pub fn quote_station_price(
        &self,
        item_id: &SlashId,
        q: f64,
        target: f64,
    ) -> Option<PriceQuote> {
        let anchor = *self.anchor_prices.get(item_id)?;
        Some(quote_price_with_consts(anchor, q, target, &self.pricing))
    }

    /// Computes total credits paid by a player buying `count` units from a station starting at stock `q_start`.
    /// Steps `q` downward unit-by-unit along the scarcity curve.
    pub fn quote_bulk_buy(
        &self,
        item_id: &SlashId,
        q_start: u64,
        target: f64,
        count: u64,
    ) -> Option<u64> {
        let anchor = *self.anchor_prices.get(item_id)?;
        let mut total = 0u64;
        for step in 0..count {
            let q = q_start.saturating_sub(step) as f64;
            total = total
                .saturating_add(quote_price_with_consts(anchor, q, target, &self.pricing).ask_cr);
        }
        Some(total)
    }

    /// Computes total credits received by a player selling `count` units to a station starting at stock `q_start`.
    /// Steps `q` upward unit-by-unit along the scarcity curve.
    pub fn quote_bulk_sell(
        &self,
        item_id: &SlashId,
        q_start: u64,
        target: f64,
        count: u64,
    ) -> Option<u64> {
        let anchor = *self.anchor_prices.get(item_id)?;
        let mut total = 0u64;
        for step in 0..count {
            let q = q_start.saturating_add(step) as f64;
            total = total
                .saturating_add(quote_price_with_consts(anchor, q, target, &self.pricing).bid_cr);
        }
        Some(total)
    }
}

/// Computes a bounded scarcity price quote from an anchor price, live stock `q`, target `T`, and [`PricingConsts`].
pub fn quote_price_with_consts(
    anchor_cr: u64,
    q: f64,
    target: f64,
    pricing: &PricingConsts,
) -> PriceQuote {
    let t = target.max(1.0);
    let q_clamped = q.max(0.0);
    let k = pricing.empty_stock_buffer * t;
    let raw = ((t + k) / (q_clamped + k)).powf(pricing.scarcity_curve);
    let multiplier = raw.clamp(pricing.price_mult_range.min, pricing.price_mult_range.max);
    let mid = (anchor_cr as f64) * multiplier;
    let half_spread = pricing.bid_ask_spread * 0.5;
    let ask_cr = (mid * (1.0 + half_spread)).round().max(1.0) as u64;
    let mut bid_cr = (mid * (1.0 - half_spread)).round().max(0.0) as u64;
    if bid_cr >= ask_cr && ask_cr > 1 {
        bid_cr = ask_cr - 1;
    }
    PriceQuote {
        anchor_cr,
        multiplier,
        ask_cr,
        bid_cr,
    }
}

/// Compiles, merges, validates, and derives all indexes for a list of [`ModPackage`]s.
///
/// Packages must be provided in topological dependency order (dependencies before dependents).
pub fn compile_world(packages: &[ModPackage]) -> Result<CompiledWorld, Vec<CompileError>> {
    let mut errors = Vec::new();

    // Build transitive dependency lookup per mod for override checking.
    let mut dep_map: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for pkg in packages {
        let mut transitive = BTreeSet::new();
        for dep in &pkg.dependencies {
            transitive.insert(dep.clone());
            if let Some(sub) = dep_map.get(dep) {
                transitive.extend(sub.iter().cloned());
            }
        }
        dep_map.insert(pkg.id.clone(), transitive);
    }

    let mut pricing = PricingConsts::default();
    let mut salvage = SalvageConsts::default();
    let mut cargo_consts = CargoConsts::default();
    let mut hull_repairs: BTreeMap<IdPattern, HullRepairDecl> = BTreeMap::new();
    let mut items: BTreeMap<SlashId, ItemDecl> = BTreeMap::new();
    let mut sections: BTreeMap<SlashId, SectionDecl> = BTreeMap::new();
    let mut recipes: BTreeMap<SlashId, RecipeDecl> = BTreeMap::new();
    let mut research: BTreeMap<SlashId, ResearchDecl> = BTreeMap::new();
    let mut cargo_tables: BTreeMap<SlashId, CargoDecl> = BTreeMap::new();
    let mut asteroids: BTreeMap<SlashId, AsteroidDecl> = BTreeMap::new();
    let mut global_events: Vec<EventHandler> = Vec::new();
    let mut styles: BTreeMap<SlashId, StyleDecl> = BTreeMap::new();
    let mut faction_profiles: BTreeMap<SlashId, FactionProfileDecl> = BTreeMap::new();
    let mut ships: BTreeMap<SlashId, HullBlueprintDecl> = BTreeMap::new();
    let mut stations: BTreeMap<SlashId, HullBlueprintDecl> = BTreeMap::new();
    let mut jobs: BTreeMap<SlashId, JobDecl> = BTreeMap::new();
    let mut start_roles: BTreeMap<SlashId, StartRoleDecl> = BTreeMap::new();
    let mut encounters: BTreeMap<SlashId, EncounterDecl> = BTreeMap::new();
    let mut scenarios: BTreeMap<SlashId, ScenarioDecl> = BTreeMap::new();

    // Track owner mod per (kind, id) to detect unrelated collisions loudly.
    let mut owners = NamedSources::new();
    let mut global_event_sources = Vec::new();

    let mut register_id = |kind: &'static str,
                           id: &str,
                           source: DeclarationSource,
                           errs: &mut Vec<CompileError>| {
        let mod_id = &source.package;
        let key = (kind, id.to_string());
        if let Some(previous) = owners.get(&key) {
            let prev_mod = &previous.package;
            let start = errs.len();
            if prev_mod == mod_id {
                errs.push(CompileError::new(
                    "duplicate_id",
                    format!("mod `{mod_id}` defines {kind} `{id}` twice"),
                ));
                locate_errors(&mut errs[start..], &source);
                return false;
            }
            let depends = dep_map
                .get(mod_id)
                .is_some_and(|deps| deps.contains(prev_mod));
            if !depends {
                errs.push(CompileError::new(
                    "id_collision",
                    format!(
                        "{kind} `{id}` defined by unrelated mods `{prev_mod}` and `{mod_id}` (add a dependency to override)"
                    ),
                ));
                locate_errors(&mut errs[start..], &source);
                return false;
            }
        }
        owners.insert(key, source);
        true
    };

    for pkg in packages {
        for (file_index, file) in pkg.files.iter().enumerate() {
            let source = |span| DeclarationSource {
                package: pkg.id.clone(),
                file: file_index,
                span,
            };
            for decl in &file.decls {
                match decl {
                    Decl::Consts(ConstsDecl::Pricing(c)) => pricing = c.clone(),
                    Decl::Consts(ConstsDecl::Salvage(c)) => salvage = c.clone(),
                    Decl::Consts(ConstsDecl::Cargo(c)) => cargo_consts = c.clone(),
                    Decl::HullRepair(r) => {
                        let key = r.target.to_string();
                        if register_id("hull_repair", &key, source(r.span), &mut errors) {
                            hull_repairs.insert(r.target.clone(), r.clone());
                        }
                    }
                    Decl::Item(d) => {
                        if register_id("item", d.id.as_str(), source(d.span), &mut errors) {
                            items.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Section(d) => {
                        if register_id("section", d.id.as_str(), source(d.span), &mut errors) {
                            sections.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Recipe(d) => {
                        if register_id("recipe", d.id.as_str(), source(d.span), &mut errors) {
                            recipes.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Research(d) => {
                        if register_id("research", d.id.as_str(), source(d.span), &mut errors) {
                            research.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Cargo(d) => {
                        if register_id("cargo", d.id.as_str(), source(d.span), &mut errors) {
                            cargo_tables.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Asteroid(d) => {
                        if register_id("asteroid", d.id.as_str(), source(d.span), &mut errors) {
                            asteroids.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::GlobalEvent(h) => {
                        global_events.push(h.clone());
                        global_event_sources.push(source(h.span));
                    }
                    Decl::Style(d) => {
                        if register_id("style", d.id.as_str(), source(d.span), &mut errors) {
                            styles.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::FactionProfile(d) => {
                        if register_id(
                            "faction_profile",
                            d.id.as_str(),
                            source(d.span),
                            &mut errors,
                        ) {
                            faction_profiles.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Ship(d) => {
                        if register_id("ship", d.id.as_str(), source(d.span), &mut errors) {
                            ships.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Station(d) => {
                        if register_id("station", d.id.as_str(), source(d.span), &mut errors) {
                            stations.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Job(d) => {
                        if register_id("job", d.id.as_str(), source(d.span), &mut errors) {
                            jobs.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::StartRole(d) => {
                        if register_id("start_role", d.id.as_str(), source(d.span), &mut errors) {
                            start_roles.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Encounter(d) => {
                        if register_id("encounter", d.id.as_str(), source(d.span), &mut errors) {
                            encounters.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Scenario(d) => {
                        if register_id("scenario", d.id.as_str(), source(d.span), &mut errors) {
                            scenarios.insert(d.id.clone(), d.clone());
                        }
                    }
                }
            }
        }
    }

    let source = |kind, id: &str| &owners[&(kind, id.to_owned())];

    // ---- 1. Validate Items & Sections ----
    for item in items.values() {
        let start = errors.len();
        if item.mass_g == 0 || item.mass_g > cargo_consts.canister_max_mass_g {
            errors.push(CompileError::new(
                "invalid_item_mass",
                format!(
                    "item `{}` mass_g ({}) must be in 1..={}",
                    item.id, item.mass_g, cargo_consts.canister_max_mass_g
                ),
            ));
        }
        locate_errors(&mut errors[start..], source("item", item.id.as_str()));
    }
    for sec in sections.values() {
        let start = errors.len();
        if !sec.health.is_finite() || sec.health <= 0.0 {
            errors.push(CompileError::new(
                "invalid_section_health",
                format!("section `{}` health must be positive and finite", sec.id),
            ));
        }
        if !sec.density.is_finite() || sec.density <= 0.0 {
            errors.push(CompileError::new(
                "invalid_section_density",
                format!("section `{}` density must be positive and finite", sec.id),
            ));
        }
        if let Some(keep) = &sec.strip_keep {
            if !items.contains_key(keep) {
                errors.push(CompileError::new(
                    "unknown_item",
                    format!(
                        "section `{}` strip_keep references unknown item `{keep}`",
                        sec.id
                    ),
                ));
            }
        }
        match &sec.kind {
            SectionKind::Turret { ammo, .. }
            | SectionKind::Torpedo { ammo, .. }
            | SectionKind::Railgun { ammo, .. } => {
                if !items.contains_key(ammo) {
                    errors.push(CompileError::new(
                        "unknown_item",
                        format!(
                            "section `{}` weapon ammo references unknown item `{ammo}`",
                            sec.id
                        ),
                    ));
                }
            }
            _ => {}
        }
        locate_errors(&mut errors[start..], source("section", sec.id.as_str()));
    }

    // ---- 2. Validate Hull Repair Bindings ----
    for repair in hull_repairs.values() {
        let start = errors.len();
        for (field, value) in [
            ("health", repair.health),
            ("duration", repair.duration_secs),
        ] {
            let runtime = value as f32;
            if !runtime.is_finite() || runtime <= 0.0 {
                errors.push(CompileError::new(
                    "invalid_hull_repair",
                    format!(
                        "hull_repair `{}`: {field} must be finite and positive in the engine",
                        repair.target
                    ),
                ));
            }
        }
        if !items.contains_key(&repair.item) {
            errors.push(CompileError::new(
                "unknown_item",
                format!(
                    "hull_repair `{}` references unknown item `{}`",
                    repair.target, repair.item
                ),
            ));
        }
        if let IdPattern::Exact(sec_id) = &repair.target {
            if !sections.contains_key(sec_id) {
                errors.push(CompileError::new(
                    "unknown_section",
                    format!("hull_repair `{sec_id}` references unknown section"),
                ));
            }
        }
        locate_errors(
            &mut errors[start..],
            source("hull_repair", &repair.target.to_string()),
        );
    }

    // ---- 3. Validate Recipes ----
    for recipe in recipes.values() {
        let start = errors.len();
        if recipe.inputs.is_empty() {
            errors.push(CompileError::new(
                "empty_recipe_inputs",
                format!("recipe `{}` must declare at least one input", recipe.id),
            ));
        }
        if recipe.outputs.is_empty() {
            errors.push(CompileError::new(
                "empty_recipe_outputs",
                format!("recipe `{}` must declare at least one output", recipe.id),
            ));
        }
        if let Some(dur) = recipe.duration_secs {
            if !dur.is_finite() || dur < 0.0 {
                errors.push(CompileError::new(
                    "invalid_duration",
                    format!("recipe `{}` duration must be finite and >= 0s", recipe.id),
                ));
            }
        }
        for (in_id, qty) in &recipe.inputs {
            if *qty == 0 {
                errors.push(CompileError::new(
                    "zero_quantity",
                    format!("recipe `{}` input `{in_id}` has count 0", recipe.id),
                ));
            }
            if !items.contains_key(in_id) {
                errors.push(CompileError::new(
                    "unknown_item",
                    format!(
                        "recipe `{}` input references unknown item `{in_id}`",
                        recipe.id
                    ),
                ));
            }
        }
        for out in &recipe.outputs {
            if out.count == 0 {
                errors.push(CompileError::new(
                    "zero_quantity",
                    format!("recipe `{}` output `{}` has count 0", recipe.id, out.id),
                ));
            }
            match out.kind {
                RecipeOutputKind::Item => {
                    if !items.contains_key(&out.id) {
                        errors.push(CompileError::new(
                            "unknown_item",
                            format!("recipe `{}` outputs unknown item `{}`", recipe.id, out.id),
                        ));
                    }
                }
                RecipeOutputKind::Section => {
                    // TODO(20261212-090057): Timed Hull assembly jobs are not implemented.
                    // Remove this rejection once timed Hull assembly jobs exist.
                    if recipe.duration_secs.is_some() {
                        errors.push(CompileError::new(
                            "timed_section_recipe",
                            format!("section recipe `{}` cannot specify a duration", recipe.id),
                        ));
                    }
                    if !sections.contains_key(&out.id) {
                        errors.push(CompileError::new(
                            "unknown_section",
                            format!(
                                "recipe `{}` outputs unknown section `{}`",
                                recipe.id, out.id
                            ),
                        ));
                    }
                }
            }
        }
        locate_errors(&mut errors[start..], source("recipe", recipe.id.as_str()));
    }

    // ---- 4. Build Derived LockIndex (unlock_recipe across research, start_role, global events, scenarios) ----
    let mut lock_index: BTreeMap<SlashId, BTreeSet<UnlockerSource>> = BTreeMap::new();
    let mut record_unlock = |call: &CallExpr, src: UnlockerSource, errs: &mut Vec<CompileError>| {
        if call.name == "unlock_recipe" {
            match call.arg("recipe", 0) {
                Some(CallArgValue::SlashId(recipe_id)) => {
                    if !recipes.contains_key(recipe_id) {
                        errs.push(CompileError::new(
                            "unknown_recipe",
                            format!("unlock_recipe references unknown recipe `{recipe_id}`"),
                        ));
                    } else {
                        lock_index.entry(recipe_id.clone()).or_default().insert(src);
                    }
                }
                _ => errs.push(CompileError::new(
                    "invalid_unlock_recipe",
                    format!("unlock_recipe at {} expects a slash recipe id", call.span),
                )),
            }
        }
    };

    for node in research.values() {
        let start = errors.len();
        for eff in &node.effects {
            record_unlock(eff, UnlockerSource::Research(node.id.clone()), &mut errors);
        }
        locate_errors(&mut errors[start..], source("research", node.id.as_str()));
    }
    for role in start_roles.values() {
        let start = errors.len();
        for grant in &role.grants {
            record_unlock(
                grant,
                UnlockerSource::StartRole(role.id.clone()),
                &mut errors,
            );
            if grant.name == "grant_research" {
                match grant.arg("research", 0) {
                    Some(CallArgValue::SlashId(res_id)) => {
                        if !research.contains_key(res_id) {
                            errors.push(CompileError::new(
                                "unknown_research",
                                format!(
                                    "start_role `{}` grant_research references unknown research `{res_id}`",
                                    role.id
                                ),
                            ));
                        }
                    }
                    _ => errors.push(CompileError::new(
                        "invalid_grant",
                        format!(
                            "start_role `{}` grant_research expects a research id",
                            role.id
                        ),
                    )),
                }
            }
        }
        locate_errors(&mut errors[start..], source("start_role", role.id.as_str()));
    }
    for (handler, location) in global_events.iter().zip(&global_event_sources) {
        let start = errors.len();
        for act in &handler.actions {
            record_unlock(
                act,
                UnlockerSource::GlobalEvent(handler.event.clone()),
                &mut errors,
            );
        }
        locate_errors(&mut errors[start..], location);
    }
    for scen in scenarios.values() {
        let start = errors.len();
        for handler in &scen.handlers {
            for act in &handler.actions {
                record_unlock(act, UnlockerSource::Scenario(scen.id.clone()), &mut errors);
            }
        }
        locate_errors(&mut errors[start..], source("scenario", scen.id.as_str()));
    }

    // ---- 5. Validate Research DAG, Costs, Repeat Formula & Circular Locks ----
    for node in research.values() {
        let start = errors.len();
        for req in &node.needs {
            if req == &node.id {
                errors.push(CompileError::new(
                    "research_cycle",
                    format!("research `{}` cannot depend on itself", node.id),
                ));
            } else if !research.contains_key(req) {
                errors.push(CompileError::new(
                    "unknown_research",
                    format!("research `{}` needs unknown node `{req}`", node.id),
                ));
            }
        }
        for line in &node.cost {
            if line.count == 0 || line.duration_secs <= 0.0 || !line.duration_secs.is_finite() {
                errors.push(CompileError::new(
                    "invalid_research_cost",
                    format!("research `{}` has non-positive cost or duration", node.id),
                ));
            }
            if !items.contains_key(&line.item) {
                errors.push(CompileError::new(
                    "unknown_item",
                    format!(
                        "research `{}` cost references unknown item `{}`",
                        node.id, line.item
                    ),
                ));
            }
        }
        if let Some(scale) = &node.repeat_scale {
            let mut vars = BTreeMap::new();
            vars.insert("level", 1.0);
            if let Err(e) = eval_expr(scale, &vars) {
                errors.push(CompileError::new(
                    "invalid_repeat_scale",
                    format!(
                        "research `{}` repeat_scale failed to evaluate: {e}",
                        node.id
                    ),
                ));
            }
        }
        locate_errors(&mut errors[start..], source("research", node.id.as_str()));
    }

    // Topological depth & cycle detection on research DAG
    let research_depth = compute_research_depths(&research, &owners, &mut errors);
    let max_depth = research_depth.values().copied().max().unwrap_or(0);
    let research_advancement: BTreeMap<SlashId, f64> = research_depth
        .iter()
        .map(|(id, &d)| {
            let norm = if max_depth == 0 {
                0.0
            } else {
                d as f64 / max_depth as f64
            };
            (id.clone(), norm)
        })
        .collect();

    // ---- 6. Validate Cargo Tables & Collect Station-Stocked Items ----
    for table in cargo_tables.values() {
        let start = errors.len();
        validate_cargo_body(
            &table.body,
            &format!("cargo `{}`", table.id),
            &items,
            &mut errors,
        );
        locate_errors(&mut errors[start..], source("cargo", table.id.as_str()));
    }

    // ---- 7. Validate Pure Ship & Station Blueprints ----
    for ship in ships.values() {
        let start = errors.len();
        validate_blueprint(ship, false, &sections, &mut errors);
        locate_errors(&mut errors[start..], source("ship", ship.id.as_str()));
    }
    for station in stations.values() {
        let start = errors.len();
        validate_blueprint(station, true, &sections, &mut errors);
        locate_errors(&mut errors[start..], source("station", station.id.as_str()));
    }

    // ---- 8. Validate Styles & Faction Profiles ----
    let mut station_cargo_ids: BTreeSet<SlashId> = BTreeSet::new();
    for profile in faction_profiles.values() {
        let start = errors.len();
        for (role_name, role) in &profile.roles {
            if !styles.contains_key(&role.style) {
                errors.push(CompileError::new(
                    "unknown_style",
                    format!(
                        "faction_profile `{}` role `{role_name}` references unknown style `{}`",
                        profile.id, role.style
                    ),
                ));
            }
            for bp in &role.blueprints {
                let exists = if role_name == "station" {
                    stations.contains_key(bp)
                } else {
                    ships.contains_key(bp)
                };
                if !exists {
                    errors.push(CompileError::new(
                        "unknown_blueprint",
                        format!(
                            "faction_profile `{}` role `{role_name}` references unknown blueprint `{bp}`",
                            profile.id
                        ),
                    ));
                }
            }
            for c_id in &role.cargo {
                if !cargo_tables.contains_key(c_id) {
                    errors.push(CompileError::new(
                        "unknown_cargo",
                        format!(
                            "faction_profile `{}` role `{role_name}` references unknown cargo `{c_id}`",
                            profile.id
                        ),
                    ));
                } else if role_name == "station" {
                    station_cargo_ids.insert(c_id.clone());
                }
            }
        }
        locate_errors(
            &mut errors[start..],
            source("faction_profile", profile.id.as_str()),
        );
    }

    // Also include station spawns in scenarios when checking stocked items
    for scen in scenarios.values() {
        let start = errors.len();
        for h in &scen.handlers {
            for act in &h.actions {
                if act.name == "spawn_station" {
                    if let Some(CallArgValue::SlashId(c_id)) = act.arg("cargo", 3) {
                        if cargo_tables.contains_key(c_id) {
                            station_cargo_ids.insert(c_id.clone());
                        } else {
                            errors.push(CompileError::new(
                                "unknown_cargo",
                                format!(
                                    "scenario `{}` spawn_station references unknown cargo `{c_id}`",
                                    scen.id
                                ),
                            ));
                        }
                    }
                }
            }
        }
        locate_errors(&mut errors[start..], source("scenario", scen.id.as_str()));
    }

    // ---- 9. Validate Jobs & Start Roles ----
    for job in jobs.values() {
        let start = errors.len();
        if job.kind.is_milestone() && job.weight != 0 {
            errors.push(CompileError::new(
                "milestone_job_weight",
                format!("milestone job `{}` must have weight 0", job.id),
            ));
        }
        for item_id in &job.items {
            if !items.contains_key(item_id) {
                errors.push(CompileError::new(
                    "unknown_item",
                    format!("job `{}` references unknown item `{item_id}`", job.id),
                ));
            }
        }
        for target_id in &job.targets {
            if !ships.contains_key(target_id) {
                errors.push(CompileError::new(
                    "unknown_ship",
                    format!(
                        "job `{}` references unknown target ship `{target_id}`",
                        job.id
                    ),
                ));
            }
        }
        locate_errors(&mut errors[start..], source("job", job.id.as_str()));
    }

    for role in start_roles.values() {
        let start = errors.len();
        if !styles.contains_key(&role.style) {
            errors.push(CompileError::new(
                "unknown_style",
                format!(
                    "start_role `{}` references unknown style `{}`",
                    role.id, role.style
                ),
            ));
        }
        for step in &role.goal.steps {
            if step.count == 0 || step.count > u64::from(u32::MAX) {
                errors.push(CompileError::new(
                    "invalid_goal_count",
                    format!(
                        "start_role `{}` goal for `{}` requires a positive u32 count",
                        role.id, step.job
                    ),
                ));
            }
            if !jobs.contains_key(&step.job) {
                errors.push(CompileError::new(
                    "unknown_job",
                    format!(
                        "start_role `{}` goal references unknown job `{}`",
                        role.id, step.job
                    ),
                ));
            }
        }
        let resolved_cargo = match &role.cargo {
            CargoSpec::Ref(c_id) => {
                if let Some(tbl) = cargo_tables.get(c_id) {
                    Some(&tbl.body)
                } else {
                    errors.push(CompileError::new(
                        "unknown_cargo",
                        format!("start_role `{}` references unknown cargo `{c_id}`", role.id),
                    ));
                    None
                }
            }
            CargoSpec::Inline(body) => {
                validate_cargo_body(
                    body,
                    &format!("start_role `{}` cargo", role.id),
                    &items,
                    &mut errors,
                );
                Some(body)
            }
        };
        if let Some(ship) = ships.get(&role.ship) {
            let hull_count = ship
                .sections
                .iter()
                .filter(|ps| {
                    sections
                        .get(&ps.section)
                        .is_some_and(|s| matches!(s.kind, SectionKind::Hull))
                })
                .count() as u64;
            let capacity_g = hull_count.saturating_mul(cargo_consts.hull_section_cargo_g);
            if let Some(body) = resolved_cargo {
                let mut guaranteed_mass_g = 0u64;
                let mut max_weighted_mass_g = 0u64;
                for entry in &body.items {
                    if let Some(item) = items.get(&entry.item) {
                        let entry_mass = item.mass_g.saturating_mul(entry.qty.max);
                        if entry.weight.is_some() {
                            max_weighted_mass_g = max_weighted_mass_g.max(entry_mass);
                        } else {
                            guaranteed_mass_g = guaranteed_mass_g.saturating_add(entry_mass);
                        }
                    }
                }
                let weighted_mass_g = max_weighted_mass_g.saturating_mul(u64::from(body.rolls));
                let total_mass_g = guaranteed_mass_g.saturating_add(weighted_mass_g);
                if total_mass_g > capacity_g {
                    errors.push(CompileError::new(
                        "start_cargo_over_capacity",
                        format!(
                            "start_role `{}` cargo ({total_mass_g} g) exceeds ship `{}` hull capacity ({capacity_g} g)",
                            role.id, ship.id
                        ),
                    ));
                }
            }
        } else {
            errors.push(CompileError::new(
                "unknown_ship",
                format!(
                    "start_role `{}` references unknown ship `{}`",
                    role.id, role.ship
                ),
            ));
        }
        locate_errors(&mut errors[start..], source("start_role", role.id.as_str()));
    }

    // ---- 9b. Validate Encounters ----
    for enc in encounters.values() {
        let start = errors.len();
        match enc.kind.name.as_str() {
            "ambush" | "derelict" => {
                for arg in &enc.kind.args {
                    match (arg.name.as_deref(), &arg.value) {
                        (Some("ship"), CallArgValue::SlashId(id)) => {
                            if !ships.contains_key(id) {
                                errors.push(CompileError::new(
                                    "unknown_ship",
                                    format!(
                                        "encounter `{}` references unknown ship `{id}`",
                                        enc.id
                                    ),
                                ));
                            }
                        }
                        (Some("style"), CallArgValue::SlashId(id)) => {
                            if !styles.contains_key(id) {
                                errors.push(CompileError::new(
                                    "unknown_style",
                                    format!(
                                        "encounter `{}` references unknown style `{id}`",
                                        enc.id
                                    ),
                                ));
                            }
                        }
                        (Some("cargo"), CallArgValue::SlashId(id)) => {
                            if !cargo_tables.contains_key(id) {
                                errors.push(CompileError::new(
                                    "unknown_cargo",
                                    format!(
                                        "encounter `{}` references unknown cargo `{id}`",
                                        enc.id
                                    ),
                                ));
                            }
                        }
                        (name, _) => {
                            let label = name.unwrap_or("<positional>");
                            errors.push(CompileError::new(
                                "invalid_encounter_arg",
                                format!(
                                    "encounter `{}` {} has unsupported argument `{label}`",
                                    enc.id, enc.kind.name
                                ),
                            ));
                        }
                    }
                }
            }
            "hail" => {}
            other => {
                errors.push(CompileError::new(
                    "unknown_encounter_kind",
                    format!("encounter `{}` has unknown kind `{other}`", enc.id),
                ));
            }
        }
        locate_errors(&mut errors[start..], source("encounter", enc.id.as_str()));
    }

    // ---- 10. Compute Item Crafting Complexity & Research UI Bands ----
    let item_complexity = compute_item_complexity(&items, &recipes);
    let research_bands = compute_research_bands(&research, &item_complexity, &research_depth);

    // ---- 11. Derive Anchor Prices & Require Prices for Station Stock and Section Inputs ----
    let anchor_prices = compute_anchor_prices(&items, &recipes, &pricing);
    for recipe in recipes.values().filter(|recipe| {
        recipe
            .outputs
            .iter()
            .any(|output| output.kind == RecipeOutputKind::Section)
    }) {
        let start = errors.len();
        for (item, _) in &recipe.inputs {
            if items.contains_key(item) && !anchor_prices.contains_key(item) {
                errors.push(CompileError::new(
                    "unpriced_section_input",
                    format!(
                        "section recipe `{}` uses `{item}`, which has no resolved target price",
                        recipe.id
                    ),
                ));
            }
        }
        locate_errors(&mut errors[start..], source("recipe", recipe.id.as_str()));
    }
    for c_id in &station_cargo_ids {
        let start = errors.len();
        if let Some(tbl) = cargo_tables.get(c_id) {
            for entry in &tbl.body.items {
                if !anchor_prices.contains_key(&entry.item) {
                    errors.push(CompileError::new(
                        "unpriced_stock",
                        format!(
                            "station cargo `{c_id}` lists `{}`, which has no `target_price_cr` and no unambiguous single-output recipe",
                            entry.item
                        ),
                    ));
                }
            }
            locate_errors(&mut errors[start..], source("cargo", c_id.as_str()));
        }
    }

    // ---- 12. Circular Lock Reachability Check ----
    // If a research node's cost requires an item whose ONLY producer recipe is locked exclusively by that same node
    // (and the item does not appear in any cargo table), fail loudly as a deadlock.
    let mut items_in_cargo: BTreeSet<SlashId> = BTreeSet::new();
    for tbl in cargo_tables.values() {
        for e in &tbl.body.items {
            items_in_cargo.insert(e.item.clone());
        }
    }
    for node in research.values() {
        let start = errors.len();
        let this_unlocker = UnlockerSource::Research(node.id.clone());
        for cost_line in &node.cost {
            if items_in_cargo.contains(&cost_line.item) {
                continue;
            }
            let producers: Vec<&RecipeDecl> = recipes
                .values()
                .filter(|r| {
                    r.outputs
                        .iter()
                        .any(|o| o.kind == RecipeOutputKind::Item && o.id == cost_line.item)
                })
                .collect();
            if !producers.is_empty()
                && producers.iter().all(|r| {
                    lock_index
                        .get(&r.id)
                        .is_some_and(|u| u.len() == 1 && u.contains(&this_unlocker))
                })
            {
                errors.push(CompileError::new(
                    "unreachable_lock",
                    format!(
                        "research `{}` requires `{}`, whose only source recipe is locked solely by `{}`",
                        node.id, cost_line.item, node.id
                    ),
                ));
            }
        }
        locate_errors(&mut errors[start..], source("research", node.id.as_str()));
    }

    // ---- 13. Derive Usable Items from Global `on OnItemUsed` Handlers ----
    let mut usable_items = BTreeSet::new();
    for (handler, location) in global_events.iter().zip(&global_event_sources) {
        let start = errors.len();
        if handler.event == "OnItemUsed" {
            for filter in &handler.filters {
                if filter.name == "item" {
                    if let Some(CallArgValue::SlashId(item_id)) = filter.arg("id", 0) {
                        if items.contains_key(item_id) {
                            usable_items.insert(item_id.clone());
                        } else {
                            errors.push(CompileError::new(
                                "unknown_item",
                                format!(
                                    "global `on OnItemUsed` references unknown item `{item_id}`"
                                ),
                            ));
                        }
                    }
                }
            }
        }
        locate_errors(&mut errors[start..], location);
    }

    if !errors.is_empty() {
        debug_assert!(errors.iter().all(|error| error.source.is_some()));
        return Err(errors);
    }

    Ok(CompiledWorld {
        named_sources: owners,
        global_event_sources,
        pricing,
        salvage,
        cargo_consts,
        hull_repairs,
        items,
        sections,
        recipes,
        research,
        cargo_tables,
        asteroids,
        global_events,
        styles,
        faction_profiles,
        ships,
        stations,
        jobs,
        start_roles,
        encounters,
        scenarios,
        lock_index,
        item_complexity,
        research_depth,
        research_advancement,
        research_bands,
        anchor_prices,
        usable_items,
    })
}

fn validate_cargo_body(
    body: &CargoBody,
    label: &str,
    items: &BTreeMap<SlashId, ItemDecl>,
    errors: &mut Vec<CompileError>,
) {
    if let Some(cr) = body.credits {
        if cr.min > cr.max {
            errors.push(CompileError::new(
                "invalid_range",
                format!("{label} credits range {}..{} has min > max", cr.min, cr.max),
            ));
        }
    }
    let mut has_weighted = false;
    for entry in &body.items {
        if !items.contains_key(&entry.item) {
            errors.push(CompileError::new(
                "unknown_item",
                format!("{label} references unknown item `{}`", entry.item),
            ));
        }
        if entry.qty.min == 0 || entry.qty.min > entry.qty.max {
            errors.push(CompileError::new(
                "invalid_range",
                format!(
                    "{label} item `{}` qty {}..{} is invalid",
                    entry.item, entry.qty.min, entry.qty.max
                ),
            ));
        }
        if let Some(w) = entry.weight {
            has_weighted = true;
            if w == 0 {
                errors.push(CompileError::new(
                    "zero_weight",
                    format!("{label} item `{}` has weight 0", entry.item),
                ));
            }
        }
    }
    if body.rolls > 0 && !has_weighted {
        errors.push(CompileError::new(
            "rolls_without_weighted_items",
            format!(
                "{label} sets rolls = {} but has no weighted items",
                body.rolls
            ),
        ));
    }
}

fn validate_blueprint(
    bp: &HullBlueprintDecl,
    is_station: bool,
    sections: &BTreeMap<SlashId, SectionDecl>,
    errors: &mut Vec<CompileError>,
) {
    let kind_label = if is_station { "station" } else { "ship" };
    if bp.sections.is_empty() {
        errors.push(CompileError::new(
            "empty_blueprint",
            format!("{kind_label} `{}` must contain at least one section", bp.id),
        ));
        return;
    }
    let mut local_ids = BTreeSet::new();
    let mut has_docking = false;
    let mut has_controller = false;
    for ps in &bp.sections {
        if !local_ids.insert(ps.id.as_str()) {
            errors.push(CompileError::new(
                "duplicate_section_id",
                format!(
                    "{kind_label} `{}` defines local section id `{}` twice",
                    bp.id, ps.id
                ),
            ));
        }
        match sections.get(&ps.section) {
            None => errors.push(CompileError::new(
                "unknown_section",
                format!(
                    "{kind_label} `{}` places unknown section `{}`",
                    bp.id, ps.section
                ),
            )),
            Some(sec) => match sec.kind {
                SectionKind::Thruster { .. } if is_station => {
                    errors.push(CompileError::new(
                        "station_thruster",
                        format!(
                            "station `{}` cannot mount thruster section `{}`",
                            bp.id, sec.id
                        ),
                    ));
                }
                SectionKind::Docking { .. } => has_docking = true,
                SectionKind::Controller { .. } => has_controller = true,
                _ => {}
            },
        }
    }
    if is_station {
        if !has_docking {
            errors.push(CompileError::new(
                "station_missing_docking",
                format!("station `{}` must include a docking section", bp.id),
            ));
        }
        if !has_controller {
            errors.push(CompileError::new(
                "station_missing_controller",
                format!("station `{}` must include a controller section", bp.id),
            ));
        }
    }
}

fn compute_research_depths(
    research: &BTreeMap<SlashId, ResearchDecl>,
    sources: &NamedSources,
    errors: &mut Vec<CompileError>,
) -> BTreeMap<SlashId, usize> {
    let mut depths: BTreeMap<SlashId, usize> = BTreeMap::new();
    let mut state: BTreeMap<SlashId, u8> = BTreeMap::new(); // 0=unvisited, 1=visiting, 2=done

    fn dfs(
        id: &SlashId,
        research: &BTreeMap<SlashId, ResearchDecl>,
        state: &mut BTreeMap<SlashId, u8>,
        depths: &mut BTreeMap<SlashId, usize>,
        sources: &NamedSources,
        errors: &mut Vec<CompileError>,
    ) -> usize {
        if let Some(&d) = depths.get(id) {
            return d;
        }
        if state.get(id).copied() == Some(1) {
            errors.push(CompileError::new(
                "research_cycle",
                format!("cycle detected in research prerequisites involving `{id}`"),
            ));
            locate_errors(
                std::slice::from_mut(errors.last_mut().unwrap()),
                &sources[&("research", id.to_string())],
            );
            return 0;
        }
        state.insert(id.clone(), 1);
        let mut max_need = 0usize;
        let mut has_need = false;
        if let Some(node) = research.get(id) {
            for req in &node.needs {
                if research.contains_key(req) {
                    has_need = true;
                    let req_d = dfs(req, research, state, depths, sources, errors);
                    max_need = max_need.max(req_d);
                }
            }
        }
        let d = if has_need { max_need + 1 } else { 0 };
        state.insert(id.clone(), 2);
        depths.insert(id.clone(), d);
        d
    }

    for id in research.keys() {
        dfs(id, research, &mut state, &mut depths, sources, errors);
    }
    depths
}

fn compute_item_complexity(
    items: &BTreeMap<SlashId, ItemDecl>,
    recipes: &BTreeMap<SlashId, RecipeDecl>,
) -> BTreeMap<SlashId, usize> {
    // Group recipes producing each item.
    let mut producers: BTreeMap<&SlashId, Vec<&RecipeDecl>> = BTreeMap::new();
    for recipe in recipes.values() {
        for out in &recipe.outputs {
            if out.kind == RecipeOutputKind::Item {
                producers.entry(&out.id).or_default().push(recipe);
            }
        }
    }

    // Fixed-point relaxation (safe even if recycling cycles exist): raw items = 0.
    let mut comp: BTreeMap<SlashId, Option<usize>> = items
        .keys()
        .map(|id| {
            let init = if producers.contains_key(id) {
                None
            } else {
                Some(0)
            };
            (id.clone(), init)
        })
        .collect();

    for _ in 0..=items.len() {
        let mut changed = false;
        for id in items.keys() {
            if let Some(recs) = producers.get(id) {
                let mut best: Option<usize> = comp[id];
                for r in recs {
                    let mut all_known = true;
                    let mut max_in = 0usize;
                    for (in_id, _) in &r.inputs {
                        if let Some(Some(c)) = comp.get(in_id) {
                            max_in = max_in.max(*c);
                        } else {
                            all_known = false;
                            break;
                        }
                    }
                    if all_known {
                        let cand = max_in + 1;
                        if best.is_none_or(|b| cand < b) {
                            best = Some(cand);
                        }
                    }
                }
                if best != comp[id] {
                    comp.insert(id.clone(), best);
                    changed = true;
                }
            }
        }
        if !changed {
            break;
        }
    }

    comp.into_iter()
        .map(|(id, c)| (id, c.unwrap_or(0)))
        .collect()
}

fn compute_research_bands(
    research: &BTreeMap<SlashId, ResearchDecl>,
    item_complexity: &BTreeMap<SlashId, usize>,
    research_depth: &BTreeMap<SlashId, usize>,
) -> Vec<ResearchBand> {
    let mut grouped: BTreeMap<usize, Vec<SlashId>> = BTreeMap::new();
    for node in research.values() {
        let max_c = node
            .cost
            .iter()
            .filter_map(|line| item_complexity.get(&line.item).copied())
            .max()
            .unwrap_or(0);
        grouped.entry(max_c).or_default().push(node.id.clone());
    }
    grouped
        .into_iter()
        .enumerate()
        .map(|(idx, (item_complexity, mut nodes))| {
            nodes.sort_by(|a, b| {
                let da = research_depth.get(a).copied().unwrap_or(0);
                let db = research_depth.get(b).copied().unwrap_or(0);
                da.cmp(&db).then_with(|| a.cmp(b))
            });
            ResearchBand {
                band: idx + 1,
                item_complexity,
                nodes,
            }
        })
        .collect()
}

fn compute_anchor_prices(
    items: &BTreeMap<SlashId, ItemDecl>,
    recipes: &BTreeMap<SlashId, RecipeDecl>,
    pricing: &PricingConsts,
) -> BTreeMap<SlashId, u64> {
    let mut prices: BTreeMap<SlashId, u64> = BTreeMap::new();
    for item in items.values() {
        if let Some(p) = item.target_price_cr {
            prices.insert(item.id.clone(), p);
        }
    }

    // Collect recipes producing each item; only unambiguous single-recipe, single-output recipes auto-derive.
    let mut producers: BTreeMap<&SlashId, Vec<&RecipeDecl>> = BTreeMap::new();
    for recipe in recipes.values() {
        for out in &recipe.outputs {
            if out.kind == RecipeOutputKind::Item {
                producers.entry(&out.id).or_default().push(recipe);
            }
        }
    }

    for _ in 0..=items.len() {
        let mut changed = false;
        for item in items.values() {
            if prices.contains_key(&item.id) {
                continue;
            }
            let Some(recs) = producers.get(&item.id) else {
                continue;
            };
            // Q2 rule: multi-recipe items do NOT auto-derive; require explicit target_price_cr if stocked.
            if recs.len() != 1 {
                continue;
            }
            let recipe = recs[0];
            if recipe.outputs.len() != 1 || recipe.outputs[0].count == 0 {
                continue;
            }
            let mut input_cost = 0.0;
            let mut all_priced = true;
            for (in_id, qty) in &recipe.inputs {
                if let Some(&p) = prices.get(in_id) {
                    input_cost += (*qty as f64) * (p as f64);
                } else {
                    all_priced = false;
                    break;
                }
            }
            if !all_priced {
                continue;
            }
            let labor = recipe.duration_secs.unwrap_or(0.0) * pricing.labor_rate_per_sec;
            let derived = ((input_cost + labor) / (recipe.outputs[0].count as f64))
                .round()
                .max(1.0) as u64;
            prices.insert(item.id.clone(), derived);
            changed = true;
        }
        if !changed {
            break;
        }
    }

    prices
}
