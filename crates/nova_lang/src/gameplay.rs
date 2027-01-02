//! The gameplay a compiled `.nova` world plays, without where it was written.
//!
//! A save pins the content catalog it was played on, and `nova_assets` hashes
//! this form into that catalog digest. So it changes with every effective
//! gameplay value and with nothing else: no source position ([`Span`]) and no
//! item or research `description`. Comments and whitespace never reach the
//! AST. A declaration a dependent mod overrides is not here: only the
//! effective one the linker kept is.
//!
//! Every declaration is destructured whole, so a new field on a declaration
//! fails to compile here until it is sorted into gameplay or source.

use std::collections::BTreeMap;

use crate::{ast::*, compile::CompiledWorld, lexer::Span};

/// The effective linked gameplay of a [`CompiledWorld`]: its constants and
/// every surviving declaration, with each source position reset and each item
/// and research description emptied. Maps are keyed by id; the global
/// handlers keep their load order, which decides the order they run in.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize))]
pub struct CompiledGameplay {
    /// Pricing and scarcity constants.
    pub pricing: PricingConsts,
    /// Salvage constants.
    pub salvage: SalvageConsts,
    /// Cargo capacity and advancement scaling constants.
    pub cargo_consts: CargoConsts,
    /// Refurbishment commissioning parts, span cleared.
    pub refurbishment: Option<RefurbishmentConsts>,
    /// Hull repair rules by target pattern.
    pub hull_repairs: BTreeMap<IdPattern, HullRepairDecl>,
    /// Items by id, descriptions emptied.
    pub items: BTreeMap<SlashId, ItemDecl>,
    /// Sections by id.
    pub sections: BTreeMap<SlashId, SectionDecl>,
    /// Recipes by id.
    pub recipes: BTreeMap<SlashId, RecipeDecl>,
    /// Research nodes by id, descriptions emptied.
    pub research: BTreeMap<SlashId, ResearchDecl>,
    /// Cargo tables by id.
    pub cargo_tables: BTreeMap<SlashId, CargoDecl>,
    /// Asteroids by id.
    pub asteroids: BTreeMap<SlashId, AsteroidDecl>,
    /// Global handlers in load order.
    pub global_events: Vec<EventHandler>,
    /// Faction profiles by id.
    pub faction_profiles: BTreeMap<SlashId, FactionProfileDecl>,
    /// Ship blueprints by id.
    pub ships: BTreeMap<SlashId, HullBlueprintDecl>,
    /// Station blueprints by id.
    pub stations: BTreeMap<SlashId, HullBlueprintDecl>,
    /// Jobs by id.
    pub jobs: BTreeMap<SlashId, JobDecl>,
    /// Start roles by id.
    pub start_roles: BTreeMap<SlashId, StartRoleDecl>,
    /// Encounters by id.
    pub encounters: BTreeMap<SlashId, EncounterDecl>,
    /// Scenarios by id.
    pub scenarios: BTreeMap<SlashId, ScenarioDecl>,
}

impl CompiledWorld {
    /// The effective gameplay this world plays, see [`CompiledGameplay`].
    pub fn gameplay(&self) -> CompiledGameplay {
        CompiledGameplay {
            pricing: self.pricing.clone(),
            salvage: self.salvage.clone(),
            cargo_consts: self.cargo_consts.clone(),
            refurbishment: self.refurbishment.as_ref().map(refurbishment),
            hull_repairs: each(&self.hull_repairs, hull_repair),
            items: each(&self.items, item),
            sections: each(&self.sections, section),
            recipes: each(&self.recipes, recipe),
            research: each(&self.research, research),
            cargo_tables: each(&self.cargo_tables, cargo),
            asteroids: each(&self.asteroids, asteroid),
            global_events: self.global_events.iter().map(handler).collect(),
            faction_profiles: each(&self.faction_profiles, faction_profile),
            ships: each(&self.ships, blueprint),
            stations: each(&self.stations, blueprint),
            jobs: each(&self.jobs, job),
            start_roles: each(&self.start_roles, start_role),
            encounters: each(&self.encounters, encounter),
            scenarios: each(&self.scenarios, scenario),
        }
    }
}

fn each<K: Clone + Ord, V>(map: &BTreeMap<K, V>, strip: fn(&V) -> V) -> BTreeMap<K, V> {
    map.iter()
        .map(|(key, value)| (key.clone(), strip(value)))
        .collect()
}

fn call(call: &CallExpr) -> CallExpr {
    let CallExpr {
        name,
        args,
        span: _,
    } = call;
    CallExpr {
        name: name.clone(),
        args: args
            .iter()
            .map(|CallArg { name, value }| CallArg {
                name: name.clone(),
                value: value_of(value),
            })
            .collect(),
        span: Span::default(),
    }
}

fn value_of(value: &CallArgValue) -> CallArgValue {
    match value {
        CallArgValue::List(values) => CallArgValue::List(values.iter().map(value_of).collect()),
        CallArgValue::Tuple(values) => CallArgValue::Tuple(values.iter().map(value_of).collect()),
        CallArgValue::Record(fields) => CallArgValue::Record(
            fields
                .iter()
                .map(|(key, value)| (key.clone(), value_of(value)))
                .collect(),
        ),
        CallArgValue::Call(inner) => CallArgValue::Call(call(inner)),
        CallArgValue::SlashId(_)
        | CallArgValue::Ident(_)
        | CallArgValue::Str(_)
        | CallArgValue::Int(_)
        | CallArgValue::Float(_)
        | CallArgValue::DurationSecs(_)
        | CallArgValue::Percent(_)
        | CallArgValue::Bool(_)
        | CallArgValue::Vec3(_)
        | CallArgValue::Expr(_) => value.clone(),
    }
}

fn handler(handler: &EventHandler) -> EventHandler {
    let EventHandler {
        event,
        once,
        label: _,
        at: _,
        filters,
        actions,
        span: _,
    } = handler;
    // A label and a canvas point are authoring notes the runtime never acts on.
    EventHandler {
        event: event.clone(),
        once: once.clone(),
        label: None,
        at: None,
        filters: filters.iter().map(call).collect(),
        actions: actions.iter().map(call).collect(),
        span: Span::default(),
    }
}

fn refurbishment(consts: &RefurbishmentConsts) -> RefurbishmentConsts {
    RefurbishmentConsts {
        span: Span::default(),
        ..consts.clone()
    }
}

fn hull_repair(decl: &HullRepairDecl) -> HullRepairDecl {
    let mut decl = decl.clone();
    let HullRepairDecl {
        target: _,
        item: _,
        health: _,
        duration_secs: _,
        span,
    } = &mut decl;
    *span = Span::default();
    decl
}

fn item(decl: &ItemDecl) -> ItemDecl {
    let mut decl = decl.clone();
    let ItemDecl {
        id: _,
        name: _,
        description,
        category: _,
        mass_g: _,
        target_price_cr: _,
        span,
    } = &mut decl;
    description.clear();
    *span = Span::default();
    decl
}

fn section(decl: &SectionDecl) -> SectionDecl {
    let mut decl = decl.clone();
    let SectionDecl {
        id: _,
        name: _,
        description: _,
        health: _,
        density: _,
        collider: _,
        link_points: _,
        strip_yield: _,
        strip_keep: _,
        kind: _,
        span,
    } = &mut decl;
    *span = Span::default();
    decl
}

fn recipe(decl: &RecipeDecl) -> RecipeDecl {
    let mut decl = decl.clone();
    let RecipeDecl {
        id: _,
        inputs: _,
        outputs: _,
        duration_secs: _,
        span,
    } = &mut decl;
    *span = Span::default();
    decl
}

fn research(decl: &ResearchDecl) -> ResearchDecl {
    let mut decl = decl.clone();
    let ResearchDecl {
        id: _,
        name: _,
        description,
        needs: _,
        repeats: _,
        repeat_scale: _,
        cost: _,
        effects,
        span,
    } = &mut decl;
    description.clear();
    *effects = effects.iter().map(call).collect();
    *span = Span::default();
    decl
}

fn cargo(decl: &CargoDecl) -> CargoDecl {
    let mut decl = decl.clone();
    let CargoDecl {
        id: _,
        body: _,
        span,
    } = &mut decl;
    *span = Span::default();
    decl
}

fn asteroid(decl: &AsteroidDecl) -> AsteroidDecl {
    let mut decl = decl.clone();
    let AsteroidDecl {
        id: _,
        kind: _,
        span,
    } = &mut decl;
    *span = Span::default();
    decl
}

fn faction_profile(decl: &FactionProfileDecl) -> FactionProfileDecl {
    let mut decl = decl.clone();
    let FactionProfileDecl {
        id: _,
        name: _,
        name_variants: _,
        roles: _,
        span,
    } = &mut decl;
    *span = Span::default();
    decl
}

fn blueprint(decl: &HullBlueprintDecl) -> HullBlueprintDecl {
    let mut decl = decl.clone();
    let HullBlueprintDecl {
        id: _,
        name: _,
        prop: _,
        sections: _,
        span,
    } = &mut decl;
    *span = Span::default();
    decl
}

fn job(decl: &JobDecl) -> JobDecl {
    let mut decl = decl.clone();
    let JobDecl {
        id: _,
        name: _,
        kind: _,
        weight: _,
        player_filter,
        items: _,
        category: _,
        qty: _,
        targets: _,
        reward_cr: _,
        span,
    } = &mut decl;
    *player_filter = player_filter.as_ref().map(value_of);
    *span = Span::default();
    decl
}

fn start_role(decl: &StartRoleDecl) -> StartRoleDecl {
    let mut decl = decl.clone();
    let StartRoleDecl {
        id: _,
        name: _,
        icon: _,
        difficulty: _,
        description: _,
        lore: _,
        ship: _,
        style: _,
        cargo: _,
        goal: _,
        grants,
        span,
    } = &mut decl;
    *grants = grants.iter().map(call).collect();
    *span = Span::default();
    decl
}

fn encounter(decl: &EncounterDecl) -> EncounterDecl {
    let mut decl = decl.clone();
    let EncounterDecl {
        id: _,
        weight: _,
        player_filter,
        kind,
        span,
    } = &mut decl;
    *player_filter = value_of(player_filter);
    *kind = call(kind);
    *span = Span::default();
    decl
}

fn scenario(decl: &ScenarioDecl) -> ScenarioDecl {
    let mut decl = decl.clone();
    let ScenarioDecl {
        id: _,
        name: _,
        description: _,
        role: _,
        cubemap: _,
        world,
        skybox_brightness: _,
        thumbnail: _,
        keys: _,
        music,
        watches,
        handlers,
        span,
    } = &mut decl;
    *world = call(world);
    *music = music.as_ref().map(call);
    *watches = watches.iter().map(value_of).collect();
    *handlers = handlers.iter().map(handler).collect();
    *span = Span::default();
    decl
}
