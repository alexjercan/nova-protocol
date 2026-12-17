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
    /// Mod ID (e.g. `"base"`, `"frontier"`).
    pub id: String,
    /// The ID namespace the mod owns: a declaration `<namespace>/<name>`
    /// defines, any other namespace overrides. The loader sets it from
    /// install metadata the mod does not author, never from its content.
    pub namespace: String,
    /// Direct dependencies (e.g. `["base"]`).
    pub dependencies: Vec<String>,
    /// Parsed `.nova` files belonging to this mod, in manifest order.
    pub files: Vec<NovaFile>,
    /// Declarations this mod makes outside `.nova` (transitional RON content).
    /// They are override targets only: the compiler does not merge them.
    pub external: Vec<ExternalDeclaration>,
}

/// A `.nova` declaration kind that owns an ID in its mod namespace.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DeclarationType {
    /// `item`.
    Item,
    /// `section`.
    Section,
    /// `recipe`.
    Recipe,
    /// `research`.
    Research,
    /// `cargo`.
    Cargo,
    /// `asteroid`.
    Asteroid,
    /// `style`, declared in RON only.
    Style,
    /// `faction_profile`.
    FactionProfile,
    /// `ship`.
    Ship,
    /// `station`.
    Station,
    /// `job`.
    Job,
    /// `start_role`.
    StartRole,
    /// `encounter`.
    Encounter,
    /// `scenario`.
    Scenario,
}

impl DeclarationType {
    /// The `.nova` keyword that declares this kind.
    pub fn keyword(self) -> &'static str {
        match self {
            Self::Item => "item",
            Self::Section => "section",
            Self::Recipe => "recipe",
            Self::Research => "research",
            Self::Cargo => "cargo",
            Self::Asteroid => "asteroid",
            Self::Style => "style",
            Self::FactionProfile => "faction_profile",
            Self::Ship => "ship",
            Self::Station => "station",
            Self::Job => "job",
            Self::StartRole => "start_role",
            Self::Encounter => "encounter",
            Self::Scenario => "scenario",
        }
    }
}

/// One ID a mod declares in another content format.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExternalDeclaration {
    /// Matching `.nova` declaration kind.
    pub kind: DeclarationType,
    /// Declared ID, as authored.
    pub id: String,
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
    /// Machine-readable error code (e.g. `"id_collision"`, `"unpriced_item"`).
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

/// The repair executed by a successful engine `OnItemUsed` handler.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RepairOnUse {
    /// Total health restored.
    pub health: f32,
    /// Duration on the game clock.
    pub duration_secs: f32,
}

/// The longest an authored item-use repair may run, in game seconds.
pub const MAX_ITEM_USE_SECS: f32 = 60.0;

/// Effective item-use rules, in item ID order. Derived from the ordered handlers.
pub type ItemUseRules = BTreeMap<SlashId, RepairOnUse>;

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
    /// Refurbishment commissioning parts; `None` offers no refurbishment.
    pub refurbishment: Option<RefurbishmentConsts>,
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
    /// RON style IDs of every package. `.nova` declares no styles: its style
    /// references resolve against these.
    pub styles: BTreeSet<SlashId>,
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
    /// Resolved equilibrium anchor price of every item (explicit `target_price_cr` or unambiguous single-recipe derivation).
    pub anchor_prices: BTreeMap<SlashId, u64>,
    /// Repairs that make their items usable from Inventory.
    pub item_uses: ItemUseRules,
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
    // The namespaces each mod's dependencies own. Two mods may not own one.
    let mut namespace_owner: BTreeMap<&str, &str> = BTreeMap::new();
    for pkg in packages {
        if let Some(other) = namespace_owner.insert(&pkg.namespace, &pkg.id) {
            errors.push(CompileError::new(
                "namespace_collision",
                format!(
                    "mods `{other}` and `{}` both own namespace `{}`",
                    pkg.id, pkg.namespace
                ),
            ));
            locate_errors(
                &mut errors[..],
                &DeclarationSource {
                    package: pkg.id.clone(),
                    file: 0,
                    span: Span::default(),
                },
            );
            return Err(errors);
        }
    }
    let namespace_of: BTreeMap<&str, &str> = packages
        .iter()
        .map(|pkg| (pkg.id.as_str(), pkg.namespace.as_str()))
        .collect();
    let dep_namespaces: BTreeMap<String, BTreeSet<String>> = dep_map
        .iter()
        .map(|(id, deps)| {
            let owned = deps
                .iter()
                .map(|dep| {
                    namespace_of
                        .get(dep.as_str())
                        .copied()
                        .unwrap_or(dep)
                        .to_owned()
                })
                .collect();
            (id.clone(), owned)
        })
        .collect();
    let own_namespace = |id: &str| namespace_of.get(id).copied().unwrap_or(id).to_owned();

    let mut pricing = PricingConsts::default();
    let mut salvage = SalvageConsts::default();
    let mut cargo_consts = CargoConsts::default();
    let mut refurbishment: Option<(RefurbishmentConsts, DeclarationSource)> = None;
    let mut hull_repairs: BTreeMap<IdPattern, HullRepairDecl> = BTreeMap::new();
    let mut items: BTreeMap<SlashId, ItemDecl> = BTreeMap::new();
    let mut sections: BTreeMap<SlashId, SectionDecl> = BTreeMap::new();
    let mut recipes: BTreeMap<SlashId, RecipeDecl> = BTreeMap::new();
    let mut research: BTreeMap<SlashId, ResearchDecl> = BTreeMap::new();
    let mut cargo_tables: BTreeMap<SlashId, CargoDecl> = BTreeMap::new();
    let mut asteroids: BTreeMap<SlashId, AsteroidDecl> = BTreeMap::new();
    let mut global_events: Vec<EventHandler> = Vec::new();
    let styles: BTreeSet<SlashId> = packages
        .iter()
        .flat_map(|pkg| &pkg.external)
        .filter(|decl| decl.kind == DeclarationType::Style)
        .map(|decl| SlashId::new(decl.id.as_str()))
        .collect();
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
    // A save records a spent global `once` handler by this id, so it is
    // unique across every loaded mod and owned by its mod's namespace.
    let mut global_once_ids: BTreeSet<SlashId> = BTreeSet::new();

    // Kinds of each id that the mod named by its namespace declares itself, in
    // any format. A declaration in a foreign namespace may only override one
    // of these. `.nova` definitions join as packages compile in dependency
    // order, so a dependency's definitions are present before its dependents.
    let mut defined: BTreeMap<String, BTreeSet<&'static str>> = BTreeMap::new();
    for pkg in packages {
        for decl in &pkg.external {
            if SlashId::new(decl.id.as_str()).namespace() == pkg.namespace {
                defined
                    .entry(decl.id.clone())
                    .or_default()
                    .insert(decl.kind.keyword());
            }
        }
    }

    // `owned` is false only for `hull_repair`, which keys a section pattern,
    // not an id it declares.
    let mut register_id = |kind: &'static str,
                           id: &str,
                           owned: bool,
                           source: DeclarationSource,
                           errs: &mut Vec<CompileError>| {
        let mod_id = &source.package;
        if owned {
            let start = errs.len();
            let namespace = SlashId::new(id).namespace().to_owned();
            let owned = own_namespace(mod_id);
            if namespace == owned {
                defined.entry(id.to_owned()).or_default().insert(kind);
            } else if !dep_namespaces
                .get(mod_id)
                .is_some_and(|deps| deps.contains(&namespace))
            {
                errs.push(CompileError::new(
                    "foreign_namespace",
                    format!(
                        "mod `{mod_id}` declares {kind} `{id}`, but namespace `{namespace}` is neither `{owned}` nor one of its dependencies"
                    ),
                ));
            } else {
                match defined.get(id) {
                    Some(kinds) if kinds.contains(kind) => {}
                    Some(kinds) => errs.push(CompileError::new(
                        "wrong_override_kind",
                        format!(
                            "mod `{mod_id}` overrides {kind} `{id}`, but `{namespace}` declares `{id}` as {}",
                            kinds.iter().copied().collect::<Vec<_>>().join(", ")
                        ),
                    )),
                    None => errs.push(CompileError::new(
                        "missing_override_target",
                        format!(
                            "mod `{mod_id}` overrides {kind} `{id}`, but `{namespace}` declares no {kind} `{id}`"
                        ),
                    )),
                }
            }
            if errs.len() > start {
                locate_errors(&mut errs[start..], &source);
                return false;
            }
        }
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
            if let Some(header) = file.mod_header.as_ref().filter(|h| h.name != pkg.id) {
                let start = errors.len();
                errors.push(CompileError::new(
                    "mod_header_mismatch",
                    format!(
                        "file header names mod `{}`, but the file loads in mod `{}`",
                        header.name, pkg.id
                    ),
                ));
                locate_errors(&mut errors[start..], &source(header.span));
            }
            for decl in &file.decls {
                match decl {
                    Decl::Consts(ConstsDecl::Pricing(c)) => pricing = c.clone(),
                    Decl::Consts(ConstsDecl::Salvage(c)) => salvage = c.clone(),
                    Decl::Consts(ConstsDecl::Cargo(c)) => cargo_consts = c.clone(),
                    Decl::Consts(ConstsDecl::Refurbishment(c)) => {
                        refurbishment = Some((c.clone(), source(c.span)));
                    }
                    Decl::HullRepair(r) => {
                        let key = r.target.to_string();
                        if register_id("hull_repair", &key, false, source(r.span), &mut errors) {
                            hull_repairs.insert(r.target.clone(), r.clone());
                        }
                    }
                    Decl::Item(d) => {
                        if register_id("item", d.id.as_str(), true, source(d.span), &mut errors) {
                            items.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Section(d) => {
                        if register_id("section", d.id.as_str(), true, source(d.span), &mut errors)
                        {
                            sections.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Recipe(d) => {
                        if register_id("recipe", d.id.as_str(), true, source(d.span), &mut errors) {
                            recipes.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Research(d) => {
                        if register_id("research", d.id.as_str(), true, source(d.span), &mut errors)
                        {
                            research.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Cargo(d) => {
                        if register_id("cargo", d.id.as_str(), true, source(d.span), &mut errors) {
                            cargo_tables.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Asteroid(d) => {
                        if register_id("asteroid", d.id.as_str(), true, source(d.span), &mut errors)
                        {
                            asteroids.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::GlobalEvent(h) => {
                        if let Some(id) = &h.once {
                            let start = errors.len();
                            let owned = own_namespace(&pkg.id);
                            if id.namespace() != owned || id.split().is_none() {
                                errors.push(CompileError::new(
                                    "global_once_id_namespace",
                                    format!(
                                        "global `on {}` names `once {id}`; a global handler id is `{owned}/<name>` in its mod's namespace",
                                        h.event
                                    ),
                                ));
                            } else if !global_once_ids.insert(id.clone()) {
                                errors.push(CompileError::new(
                                    "duplicate_handler_id",
                                    format!("global `once` handler id `{id}` is declared twice"),
                                ));
                            }
                            locate_errors(&mut errors[start..], &source(h.span));
                        }
                        global_events.push(h.clone());
                        global_event_sources.push(source(h.span));
                    }
                    Decl::FactionProfile(d) => {
                        if register_id(
                            "faction_profile",
                            d.id.as_str(),
                            true,
                            source(d.span),
                            &mut errors,
                        ) {
                            faction_profiles.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Ship(d) => {
                        if register_id("ship", d.id.as_str(), true, source(d.span), &mut errors) {
                            ships.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Station(d) => {
                        if register_id("station", d.id.as_str(), true, source(d.span), &mut errors)
                        {
                            stations.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Job(d) => {
                        if register_id("job", d.id.as_str(), true, source(d.span), &mut errors) {
                            jobs.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::StartRole(d) => {
                        if register_id(
                            "start_role",
                            d.id.as_str(),
                            true,
                            source(d.span),
                            &mut errors,
                        ) {
                            start_roles.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Encounter(d) => {
                        if register_id(
                            "encounter",
                            d.id.as_str(),
                            true,
                            source(d.span),
                            &mut errors,
                        ) {
                            encounters.insert(d.id.clone(), d.clone());
                        }
                    }
                    Decl::Scenario(d) => {
                        if register_id("scenario", d.id.as_str(), true, source(d.span), &mut errors)
                        {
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
                "invalid_section_integrity",
                format!("section `{}` integrity must be positive and finite", sec.id),
            ));
        }
        if !sec.density.is_finite() || sec.density <= 0.0 {
            errors.push(CompileError::new(
                "invalid_section_density",
                format!("section `{}` density must be positive and finite", sec.id),
            ));
        }
        if let LinkPointsSpec::Sockets(sockets) = &sec.link_points {
            let mut seen = BTreeSet::new();
            for socket in sockets {
                if !seen.insert(socket.id.as_str()) {
                    errors.push(CompileError::new(
                        "duplicate_socket_id",
                        format!(
                            "section `{}` names two sockets `{}`; a socket id is unique in its section",
                            sec.id, socket.id
                        ),
                    ));
                }
            }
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

    // ---- 2b. Validate Refurbishment Parts ----
    // Each commissioning part must be an item a recipe makes, so a player
    // can always obtain what a refurbishment charges.
    if let Some((consts, at)) = &refurbishment {
        let start = errors.len();
        if consts.ship_basket.is_empty() {
            errors.push(CompileError::new(
                "empty_refurbishment_basket",
                "consts refurbishment: `ship_basket` must name at least one item".to_string(),
            ));
        }
        for part in consts.ship_basket.iter().chain([&consts.station_part]) {
            if !items.contains_key(part) {
                errors.push(CompileError::new(
                    "unknown_item",
                    format!("consts refurbishment references unknown item `{part}`"),
                ));
            } else if !recipes.values().any(|recipe| {
                recipe
                    .outputs
                    .iter()
                    .any(|out| out.kind == RecipeOutputKind::Item && out.id == *part)
            }) {
                errors.push(CompileError::new(
                    "uncrafted_refurbishment_part",
                    format!("consts refurbishment part `{part}` has no recipe that makes it"),
                ));
            }
        }
        locate_errors(&mut errors[start..], at);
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

    // ---- 4. Build Derived LockIndex (unlock_recipe across research, start_role, scenarios) ----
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

    // ---- 8. Validate Faction Profiles ----
    for profile in faction_profiles.values() {
        let start = errors.len();
        // The open world names civilizations from the seed and builds their
        // hulls shape first; neither reads a pool yet. Refused, not dropped,
        // until a runtime reads them.
        if !profile.name_variants.is_empty() {
            errors.push(CompileError::new(
                "unsupported_name_variants",
                format!(
                    "faction_profile `{}`: `name_variants` is not supported yet; civilization \
                     names come from the world seed",
                    profile.id
                ),
            ));
        }
        for (role_name, role) in &profile.roles {
            if !role.blueprints.is_empty() {
                errors.push(CompileError::new(
                    "unsupported_blueprints",
                    format!(
                        "faction_profile `{}` role `{role_name}`: `blueprints` is not supported \
                         yet; the open world generates every {role_name} hull",
                        profile.id
                    ),
                ));
            }
            if !styles.contains(&role.style) {
                errors.push(CompileError::new(
                    "unknown_style",
                    format!(
                        "faction_profile `{}` role `{role_name}` references unknown style `{}`",
                        profile.id, role.style
                    ),
                ));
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
                }
            }
        }
        locate_errors(
            &mut errors[start..],
            source("faction_profile", profile.id.as_str()),
        );
    }

    // A scenario's station spawn names a cargo table too.
    for scen in scenarios.values() {
        let start = errors.len();
        for h in &scen.handlers {
            for act in &h.actions {
                if act.name == "spawn_station" {
                    if let Some(CallArgValue::SlashId(c_id)) = act.arg("cargo", 3) {
                        if !cargo_tables.contains_key(c_id) {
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
        if !styles.contains(&role.style) {
            errors.push(CompileError::new(
                "unknown_style",
                format!(
                    "start_role `{}` references unknown style `{}`",
                    role.id, role.style
                ),
            ));
        }
        // A save records a paid step by its id, so it is unique in the goal.
        let mut step_ids = BTreeSet::new();
        for step in &role.goal.steps {
            if !step_ids.insert(step.id.as_str()) {
                errors.push(CompileError::new(
                    "duplicate_goal_step_id",
                    format!(
                        "start_role `{}` goal names the step `{}` twice",
                        role.id, step.id
                    ),
                ));
            }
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
                            if !styles.contains(id) {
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

    // ---- 11. Derive Anchor Prices & Require One for Every Item ----
    // Every quote, stock value, job reward and recipe value rule reads an
    // item's anchor, so an item that resolves none is refused here.
    let anchor_prices = compute_anchor_prices(&items, &recipes, &pricing);
    for item in items.values() {
        if !anchor_prices.contains_key(&item.id) {
            let start = errors.len();
            errors.push(CompileError::new(
                "unpriced_item",
                format!(
                    "item `{}` has no `target_price_cr` and no unambiguous single-output recipe of priced inputs",
                    item.id
                ),
            ));
            locate_errors(&mut errors[start..], source("item", item.id.as_str()));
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

    // ---- 13. Refuse Global Handlers the Runtime Does Not Run; Derive Usable Items ----
    // Only engine forms make an item usable or a rock yield: a dispatched
    // handler runs after a use or a pulse the engine forms committed.
    let mut item_uses = ItemUseRules::new();
    let mut seen_item_uses = BTreeSet::new();
    let mut mined = MinedAsteroids::default();
    // A handler refused on its own gets no reachability refusal on top.
    let mut refused = BTreeSet::new();
    for (index, (handler, location)) in global_events.iter().zip(&global_event_sources).enumerate()
    {
        let start = errors.len();
        let engine = global_handler_runner(handler) == GlobalHandlerRunnerType::Engine;
        if engine && handler.event == "OnItemUsed" {
            match compile_item_use(handler, |item| items.contains_key(item)) {
                Ok((item, repair)) if seen_item_uses.insert((&location.package, item)) => {
                    item_uses.insert(item.clone(), repair);
                }
                Ok((item, _)) => errors.push(CompileError::new(
                    "duplicate_item_use",
                    format!("the consumable '{item}' is defined more than once"),
                )),
                Err(faults) => errors.extend(faults),
            }
        } else {
            errors.extend(global_handler_errors(
                handler,
                &items,
                &asteroids,
                &cargo_tables,
            ));
            if errors.len() == start && engine && handler.event == "OnAsteroidMined" {
                match engine_filter_id(handler, "asteroid") {
                    Some(asteroid) => {
                        mined.ids.insert(asteroid.clone());
                    }
                    None => mined.any = true,
                }
            }
        }
        if errors.len() != start {
            refused.insert(index);
        }
        locate_errors(&mut errors[start..], location);
    }
    for (index, (handler, location)) in global_events.iter().zip(&global_event_sources).enumerate()
    {
        if refused.contains(&index)
            || global_handler_runner(handler) != GlobalHandlerRunnerType::Dispatcher
        {
            continue;
        }
        let start = errors.len();
        let reached = match handler.event.as_str() {
            "OnItemUsed" => engine_filter_id(handler, "item")
                .filter(|item| !item_uses.contains_key(*item))
                .map(|item| format!("no engine `OnItemUsed` handler makes `{item}` usable")),
            "OnAsteroidMined" => engine_filter_id(handler, "asteroid")
                .filter(|asteroid| !mined.any && !mined.ids.contains(*asteroid))
                .map(|asteroid| {
                    format!("no engine `OnAsteroidMined` handler drops cargo for `{asteroid}`")
                }),
            _ => None,
        };
        if let Some(why) = reached {
            errors.push(CompileError::new(
                "unreachable_global_handler",
                format!(
                    "global `on {}`: {why}, so this dispatched handler would never run",
                    handler.event
                ),
            ));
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
        refurbishment: refurbishment.map(|(consts, _)| consts),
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
        item_uses,
    })
}

/// The asteroids the engine `OnAsteroidMined` forms make yield: any rock, or
/// the named designs.
#[derive(Default)]
struct MinedAsteroids {
    any: bool,
    ids: BTreeSet<SlashId>,
}

/// The `id` of `handler`'s `<name>(id = ...)` filter, the one filter an
/// `OnItemUsed` or `OnAsteroidMined` handler may carry.
fn engine_filter_id<'a>(handler: &'a EventHandler, name: &str) -> Option<&'a SlashId> {
    handler
        .filters
        .iter()
        .find(|filter| filter.name == name)
        .and_then(|filter| match filter.arg("id", 0) {
            Some(CallArgValue::SlashId(id)) => Some(id),
            _ => None,
        })
}

/// The global handler events the runtime runs. Every other event, filter,
/// action or signature in a global handler is refused at compile time until
/// the runtime lowers it; nothing is accepted and dropped.
pub const GLOBAL_HANDLER_EVENTS: [&str; 5] = [
    "OnItemUsed",
    "OnAsteroidMined",
    "OnDestroyed",
    "OnNeutralized",
    "OnDamage",
];

/// The actions a dispatched global handler may run. `nova_assets` lowers them
/// with the scenario lowering and the scenario dispatcher runs them in every
/// scenario. Spawns are not here: a handler that fires twice would spawn the
/// same scenario id twice, and a spawned hold is seeded by its scenario id.
const GLOBAL_DISPATCH_ACTIONS: [&str; 7] = [
    "narrative_cue",
    "objective",
    "objective_complete",
    "outcome",
    "set_skybox",
    "start_timer",
    "destroy_ship",
];

/// The variables a global `on OnDamage` `expr(...)` filter may read.
const ON_DAMAGE_VARS: [&str; 1] = ["hp_fraction"];

/// The runtime that runs an accepted global handler.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GlobalHandlerRunnerType {
    /// An engine system runs the compiled repair, mining drop or wreck drop.
    Engine,
    /// `nova_assets` lowers the handler into a scenario event handler, and the
    /// scenario dispatcher runs it in every scenario.
    Dispatcher,
}

/// Which runtime runs `handler`. An `OnItemUsed` or `OnAsteroidMined`
/// handler runs in the engine unless it has actions and every one is a
/// dispatch action; an `OnDestroyed` handler with a `spawn_canister` runs in
/// the engine; every other global handler, `OnDamage` with `destroy_ship`
/// included, runs in the scenario dispatcher. The engine forms repair, drop
/// cargo and eject a hold inside their systems, so a dispatched handler never
/// decides what a use, a pulse or a wreck yields.
pub fn global_handler_runner(handler: &EventHandler) -> GlobalHandlerRunnerType {
    let has = |name: &str| handler.actions.iter().any(|action| action.name == name);
    let dispatches_only = !handler.actions.is_empty()
        && handler
            .actions
            .iter()
            .all(|action| GLOBAL_DISPATCH_ACTIONS.contains(&action.name.as_str()));
    match handler.event.as_str() {
        "OnItemUsed" | "OnAsteroidMined" if !dispatches_only => GlobalHandlerRunnerType::Engine,
        "OnDestroyed" if has("spawn_canister") => GlobalHandlerRunnerType::Engine,
        _ => GlobalHandlerRunnerType::Dispatcher,
    }
}

/// Compile an engine item-use handler with the same checks as package linking.
///
/// # Errors
/// Refuses unsupported filters and actions, unknown items, and numbers the
/// ship clock cannot run. A dispatched handler is not an engine item use.
pub fn compile_item_use(
    handler: &EventHandler,
    known_item: impl Fn(&SlashId) -> bool,
) -> Result<(&SlashId, RepairOnUse), Vec<CompileError>> {
    let mut found = Vec::new();
    let unsupported_filter = |filter: &CallExpr, why: &str| {
        (
            "unsupported_global_filter",
            format!("filter `{}` at {}: {why}", filter.name, filter.span),
        )
    };
    let unsupported_action = |action: &CallExpr, why: &str| {
        (
            "unsupported_global_action",
            format!("action `{}` at {}: {why}", action.name, action.span),
        )
    };
    if handler.event != "OnItemUsed"
        || global_handler_runner(handler) != GlobalHandlerRunnerType::Engine
    {
        return Err(vec![CompileError::new(
            "unsupported_global_event",
            "expected an engine OnItemUsed repair",
        )]);
    }
    if handler.once.is_some() {
        found.push((
            "unsupported_global_once",
            "`once` is only run for dispatched global handlers".to_string(),
        ));
    }
    let item = match handler.filters.as_slice() {
        [filter] if filter.name == "item" => match filter.args.as_slice() {
            [CallArg {
                name: Some(name),
                value: CallArgValue::SlashId(id),
            }] if name == "id" => {
                if !known_item(id) {
                    found.push((
                        "unknown_item",
                        format!("filter `item` at {} names unknown item `{id}`", filter.span),
                    ));
                }
                Some(id)
            }
            _ => {
                found.push(unsupported_filter(
                    filter,
                    "expects exactly `item(id = <item>)`",
                ));
                None
            }
        },
        _ => {
            found.push((
                "unsupported_global_filter",
                "needs exactly one `filter item(id = <item>)`".to_string(),
            ));
            None
        }
    };
    let mut repairs = 0;
    let mut plan = None;
    for action in &handler.actions {
        match action.name.as_str() {
            "repair_section" => {
                repairs += 1;
                match repair_section_signature(action) {
                    Ok(repair) => plan = Some(repair),
                    Err(why) => found.push(unsupported_action(action, &why)),
                }
            }
            "consume_item" => {
                let used = matches!(
                    (action.arg("item", 0), action.arg("count", 1), item),
                    (Some(CallArgValue::SlashId(id)), Some(CallArgValue::Int(1)), Some(item))
                        if id == item
                ) && action.args.len() == 2;
                if !used {
                    found.push(unsupported_action(
                        action,
                        "a use takes exactly one of the filtered item; write \
                         `consume_item(<filtered item>, 1)` or leave it out",
                    ));
                }
            }
            _ => found.push(unsupported_action(
                action,
                "the runtime runs only `repair_section` and `consume_item` for \
                 `OnItemUsed`; a dispatched action runs in its own handler",
            )),
        }
    }
    if repairs != 1 {
        found.push((
            "unsupported_global_action",
            format!("needs exactly one `repair_section(...)`, found {repairs}"),
        ));
    }
    if found.is_empty() {
        Ok((
            item.expect("validated item filter"),
            plan.expect("validated repair action"),
        ))
    } else {
        Err(found
            .into_iter()
            .map(|(code, message)| {
                CompileError::new(code, format!("global `on OnItemUsed`: {message}"))
            })
            .collect())
    }
}

/// Every reason the runtime cannot run `handler` as written. Engine forms
/// (see [`GlobalHandlerRunnerType::Engine`]) accept only the shape their
/// reader reads. Dispatched forms accept the filter and action names the
/// scenario lowering takes for the event; `nova_assets` checks their
/// arguments when it lowers them.
fn global_handler_errors(
    handler: &EventHandler,
    items: &BTreeMap<SlashId, ItemDecl>,
    asteroids: &BTreeMap<SlashId, AsteroidDecl>,
    cargo_tables: &BTreeMap<SlashId, CargoDecl>,
) -> Vec<CompileError> {
    let event = handler.event.as_str();
    let mut errors = Vec::new();
    let mut refuse = |code: &'static str, message: String| {
        errors.push(CompileError::new(
            code,
            format!("global `on {event}`: {message}"),
        ));
    };
    if !GLOBAL_HANDLER_EVENTS.contains(&event) {
        refuse(
            "unsupported_global_event",
            format!(
                "the runtime does not run this event in a global handler yet; global handlers \
                 support {}",
                GLOBAL_HANDLER_EVENTS.join(", ")
            ),
        );
        return errors;
    }
    let runner = global_handler_runner(handler);
    if handler.once.is_some() && runner == GlobalHandlerRunnerType::Engine {
        refuse(
            "unsupported_global_once",
            "`once` is only run for dispatched global handlers".to_string(),
        );
    }
    let unsupported_filter = |filter: &CallExpr, why: &str| {
        (
            "unsupported_global_filter",
            format!("filter `{}` at {}: {why}", filter.name, filter.span),
        )
    };
    let unsupported_action = |action: &CallExpr, why: &str| {
        (
            "unsupported_global_action",
            format!("action `{}` at {}: {why}", action.name, action.span),
        )
    };
    let mut found: Vec<(&'static str, String)> = Vec::new();
    if runner == GlobalHandlerRunnerType::Dispatcher {
        // The one design filter of a dispatched `OnItemUsed` or
        // `OnAsteroidMined`; the scenario lowering matches it on the payload.
        let design = match event {
            "OnItemUsed" => Some(("item", items.keys().collect::<BTreeSet<_>>())),
            "OnAsteroidMined" => Some(("asteroid", asteroids.keys().collect())),
            _ => None,
        };
        let mut designs = 0;
        for filter in &handler.filters {
            match filter.name.as_str() {
                "entity" | "id" => {}
                "expr" if event == "OnDamage" => {
                    if let Err(why) = on_damage_expr_signature(filter) {
                        found.push(unsupported_filter(filter, &why));
                    }
                }
                name if design.as_ref().is_some_and(|(design, _)| *design == name) => {
                    designs += 1;
                    let known = &design.as_ref().expect("matched a design filter").1;
                    match filter.args.as_slice() {
                        [CallArg {
                            name: Some(arg),
                            value: CallArgValue::SlashId(id),
                        }] if arg == "id" => {
                            if !known.contains(id) {
                                found.push((
                                    if name == "item" {
                                        "unknown_item"
                                    } else {
                                        "unknown_asteroid"
                                    },
                                    format!(
                                        "filter `{name}` at {} names unknown {name} `{id}`",
                                        filter.span
                                    ),
                                ));
                            }
                        }
                        _ => found.push(unsupported_filter(
                            filter,
                            &format!("expects exactly `{name}(id = <{name}>)`"),
                        )),
                    }
                    if designs == 2 {
                        found.push(unsupported_filter(
                            filter,
                            &format!("a handler takes at most one `{name}(...)` filter"),
                        ));
                    }
                }
                _ => {
                    let expr = match (event, &design) {
                        ("OnDamage", _) => " or `expr(...)`".to_string(),
                        (_, Some((design, _))) => format!(" or `{design}(id = ...)`"),
                        _ => String::new(),
                    };
                    let why = format!(
                        "a dispatched `{event}` handler filters on `entity(...)` or `id(...)`{expr}"
                    );
                    found.push(unsupported_filter(filter, &why));
                }
            }
        }
        if event == "OnDamage" {
            found.extend(damaged_ship_targets(handler));
        }
        for action in &handler.actions {
            if !GLOBAL_DISPATCH_ACTIONS.contains(&action.name.as_str()) {
                found.push(unsupported_action(
                    action,
                    &format!(
                        "a dispatched global handler runs only {}; an engine action runs in \
                         its own handler",
                        GLOBAL_DISPATCH_ACTIONS
                            .map(|name| format!("`{name}`"))
                            .join(", ")
                    ),
                ));
            }
        }
        for (code, message) in found {
            refuse(code, message);
        }
        return errors;
    }
    match event {
        "OnAsteroidMined" => {
            match handler.filters.as_slice() {
                [] => {}
                [filter] if filter.name == "asteroid" => match filter.args.as_slice() {
                    [CallArg {
                        name: Some(name),
                        value: CallArgValue::SlashId(id),
                    }] if name == "id" => {
                        if !asteroids.contains_key(id) {
                            found.push((
                                "unknown_asteroid",
                                format!(
                                    "filter `asteroid` at {} names unknown asteroid `{id}`",
                                    filter.span
                                ),
                            ));
                        }
                    }
                    _ => found.push(unsupported_filter(
                        filter,
                        "expects exactly `asteroid(id = <asteroid>)`",
                    )),
                },
                _ => found.push((
                    "unsupported_global_filter",
                    "takes no filter or one `filter asteroid(id = <asteroid>)`".to_string(),
                )),
            }
            for action in &handler.actions {
                match (action.name.as_str(), action.args.as_slice()) {
                    (
                        "spawn_canister",
                        [CallArg {
                            name: Some(name),
                            value: CallArgValue::SlashId(table),
                        }],
                    ) if name == "cargo" => {
                        if !cargo_tables.contains_key(table) {
                            found.push((
                                "unknown_cargo",
                                format!(
                                    "action `spawn_canister` at {} names unknown cargo `{table}`",
                                    action.span
                                ),
                            ));
                        }
                    }
                    _ => found.push(unsupported_action(
                        action,
                        "the runtime runs only `spawn_canister(cargo = <cargo table>)` for \
                         `OnAsteroidMined`; a dispatched action runs in its own handler",
                    )),
                }
            }
        }
        "OnDestroyed" => {
            for filter in &handler.filters {
                if !entity_filter_signature(filter) {
                    found.push(unsupported_filter(
                        filter,
                        "expects `entity(type = ship)` and/or `entity(id = \"<ship>\")`",
                    ));
                }
            }
            match handler.actions.as_slice() {
                [action]
                    if action.name == "spawn_canister"
                        && matches!(
                            action.args.as_slice(),
                            [CallArg { name: Some(name), value: CallArgValue::Ident(value) }]
                                if name == "cargo" && value == "entity.cargo"
                        ) => {}
                [action] => found.push(unsupported_action(
                    action,
                    "the runtime runs only `spawn_canister(cargo = entity.cargo)` for \
                     `OnDestroyed`",
                )),
                actions => found.push((
                    "unsupported_global_action",
                    format!(
                        "needs exactly one `spawn_canister(cargo = entity.cargo)`, found {} \
                         actions; put other actions in their own handler",
                        actions.len()
                    ),
                )),
            }
        }
        _ => unreachable!("only the matched events have engine-run forms"),
    }
    for (code, message) in found {
        refuse(code, message);
    }
    errors
}

/// Whether `filter` is an `entity(...)` filter the runtime's ship matcher
/// reads: one or both of `type = ship` and `id = "<ship>"`, nothing else.
fn entity_filter_signature(filter: &CallExpr) -> bool {
    filter.name == "entity"
        && !filter.args.is_empty()
        && filter
            .args
            .iter()
            .all(|arg| match (arg.name.as_deref(), &arg.value) {
                (Some("type"), CallArgValue::Ident(kind)) => kind == "ship",
                (Some("id"), CallArgValue::Str(_)) => true,
                _ => false,
            })
}

/// Checks an `OnDamage` `expr(...)` filter: one positional
/// [`hp_fraction_comparison`].
fn on_damage_expr_signature(filter: &CallExpr) -> Result<(), String> {
    let [CallArg {
        name: None,
        value: CallArgValue::Expr(expr),
    }] = filter.args.as_slice()
    else {
        return Err("expects one predicate expression".to_string());
    };
    hp_fraction_comparison(expr).map(|_| ())
}

/// The comparison an `OnDamage` `expr(...)` filter holds: `hp_fraction`, a
/// comparison operator and a number in `0..=1`, in that order. The scenario
/// lowering in `nova_assets` turns only this shape into a payload filter, so
/// the compiler and the lowering refuse the same predicates.
///
/// # Errors
/// Returns why `expr` reads a variable other than `hp_fraction` or is not
/// that comparison.
pub fn hp_fraction_comparison(expr: &Expr) -> Result<(BinaryOp, f64), String> {
    let mut vars = BTreeSet::new();
    expr_vars(expr, &mut vars);
    if let Some(var) = vars.iter().find(|var| !ON_DAMAGE_VARS.contains(var)) {
        return Err(format!(
            "reads `{var}`; the runtime binds only `hp_fraction` for `OnDamage`"
        ));
    }
    match expr {
        Expr::Binary { lhs, op, rhs }
            if matches!(lhs.as_ref(), Expr::Var(var) if var == "hp_fraction")
                && matches!(
                    op,
                    BinaryOp::Lt
                        | BinaryOp::Le
                        | BinaryOp::Gt
                        | BinaryOp::Ge
                        | BinaryOp::Eq
                        | BinaryOp::Ne
                ) =>
        {
            match rhs.as_ref() {
                Expr::Number(limit) if (0.0..=1.0).contains(limit) => Ok((*op, *limit)),
                _ => Err(
                    "compares `hp_fraction` with something other than a number in 0..=1"
                        .to_string(),
                ),
            }
        }
        _ => Err(
            "expects `hp_fraction <op> <number in 0..=1>` with `<`, `<=`, `>`, `>=`, `==` or `!=`"
                .to_string(),
        ),
    }
}

/// Refusals for the `destroy_ship` actions of a dispatched global `OnDamage`
/// handler. A global handler has no scenario to resolve a ship id in, so the
/// only target known to exist when it fires is the damaged ship: the handler
/// names that ship once, in one `entity(id = ...)` or `id(...)` filter, and
/// every `destroy_ship` targets it. A handler without `destroy_ship` is free.
fn damaged_ship_targets(handler: &EventHandler) -> Vec<(&'static str, String)> {
    let destroys: Vec<&CallExpr> = handler
        .actions
        .iter()
        .filter(|action| action.name == "destroy_ship")
        .collect();
    if destroys.is_empty() {
        return Vec::new();
    }
    let ships: Vec<Option<&str>> = handler
        .filters
        .iter()
        .filter_map(|filter| {
            let id = match filter.name.as_str() {
                "entity" => filter.arg("id", usize::MAX),
                "id" => filter.arg("id", 0),
                _ => return None,
            };
            Some(match id {
                Some(CallArgValue::Str(id)) => Some(id.as_str()),
                _ => None,
            })
        })
        .collect();
    let [Some(ship)] = ships.as_slice() else {
        return vec![(
            "unsupported_global_filter",
            "`destroy_ship` in a global `OnDamage` needs exactly one \
             `entity(id = \"<ship>\")` filter naming the damaged ship it destroys"
                .to_string(),
        )];
    };
    destroys
        .into_iter()
        .filter_map(|action| match action.arg("id", 0) {
            Some(CallArgValue::Str(target)) if target == ship => None,
            Some(CallArgValue::Str(target)) => Some((
                "unsupported_global_action",
                format!(
                    "action `destroy_ship` at {}: a global handler can destroy only the \
                     damaged ship, so its target `{target}` must be the filtered ship `{ship}`",
                    action.span
                ),
            )),
            _ => Some((
                "unsupported_global_action",
                format!(
                    "action `destroy_ship` at {}: expects `destroy_ship(id = \"<ship>\")`",
                    action.span
                ),
            )),
        })
        .collect()
}

/// Every variable `expr` reads.
fn expr_vars<'a>(expr: &'a Expr, out: &mut BTreeSet<&'a str>) {
    match expr {
        Expr::Var(name) => {
            out.insert(name);
        }
        Expr::Neg(inner) => expr_vars(inner, out),
        Expr::Binary { lhs, rhs, .. } => {
            expr_vars(lhs, out);
            expr_vars(rhs, out);
        }
        Expr::Call { args, .. } => args.iter().for_each(|arg| expr_vars(arg, out)),
        Expr::Number(_) | Expr::Bool(_) | Expr::Str(_) => {}
    }
}

/// Checks a global `repair_section` against what the runtime repair reads:
/// `target = most_damaged`, a positive `amount` (or `health`), and an
/// optional positive `duration`, nothing else.
fn repair_section_signature(action: &CallExpr) -> Result<RepairOnUse, String> {
    let mut target = false;
    let mut amount = 0;
    for arg in &action.args {
        match (arg.name.as_deref(), &arg.value) {
            (Some("target"), CallArgValue::Ident(value)) if value == "most_damaged" => {
                target = true;
            }
            (Some("target"), _) => {
                return Err("the runtime repairs only `target = most_damaged`".to_string());
            }
            (Some("amount" | "health"), CallArgValue::Int(value)) if *value > 0 => amount += 1,
            (Some("amount" | "health"), CallArgValue::Float(value))
                if value.is_finite() && *value > 0.0 =>
            {
                amount += 1;
            }
            (Some("amount" | "health"), _) => {
                return Err("`amount` must be a positive number".to_string());
            }
            (Some("duration"), CallArgValue::DurationSecs(value))
                if value.is_finite() && *value > 0.0 => {}
            (Some("duration"), _) => {
                return Err("`duration` must be a positive duration such as `4s`".to_string());
            }
            (name, _) => {
                return Err(format!(
                    "unexpected argument `{}`; expects `target`, `amount` and optional \
                     `duration`",
                    name.unwrap_or("<positional>")
                ));
            }
        }
    }
    match (target, amount) {
        (true, 1) => {
            let health = action
                .args
                .iter()
                .find_map(|arg| {
                    if !matches!(arg.name.as_deref(), Some("amount" | "health")) {
                        return None;
                    }
                    match arg.value {
                        CallArgValue::Int(value) => Some(value as f64 as f32),
                        CallArgValue::Float(value) => Some(value as f32),
                        _ => None,
                    }
                })
                .expect("one validated amount");
            // Omission means one second in the language, not in the runtime.
            let duration_secs = action
                .args
                .iter()
                .find_map(|arg| {
                    if arg.name.as_deref() != Some("duration") {
                        return None;
                    }
                    match arg.value {
                        CallArgValue::DurationSecs(value) => Some(value as f32),
                        _ => None,
                    }
                })
                .unwrap_or(1.0);
            if !health.is_finite() || health <= 0.0 {
                return Err("`amount` must be positive and finite in the engine".into());
            }
            if !(duration_secs > 0.0 && duration_secs <= MAX_ITEM_USE_SECS) {
                return Err(format!(
                    "`duration` must be above 0 and at most {MAX_ITEM_USE_SECS} s"
                ));
            }
            Ok(RepairOnUse {
                health,
                duration_secs,
            })
        }
        (false, _) => Err("needs `target = most_damaged`".to_string()),
        (true, _) => Err("needs exactly one positive `amount`".to_string()),
    }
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
