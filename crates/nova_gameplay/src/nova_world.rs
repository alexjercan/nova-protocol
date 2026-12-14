//! Runtime resource carrying the compiled `.nova` modding world.
//!
//! Published by `nova_assets`'s content merge once every enabled bundle's
//! `.nova` files have been parsed and compiled through
//! [`nova_lang::compile::compile_world`]. Gameplay, economy, crafting,
//! research, and UI systems read [`GameNovaWorld`] directly instead of
//! re-parsing or re-deriving world indexes.

use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Deref,
};

use bevy::prelude::*;
use nova_lang::{
    ast::{
        CallArgValue, CallExpr, CargoConsts, CargoDecl, HullRepairDecl, IdPattern, SalvageConsts,
        SlashId,
    },
    compile::{
        global_handler_runner, CompiledWorld, GlobalHandlerRunnerType, PriceQuote, ResearchBand,
        UnlockerSource,
    },
    expr::{eval_expr, eval_predicate, EvalError, ExprValue},
};

use crate::inventory::ItemDesignId;

/// Glob-import surface: `use nova_gameplay::nova_world::prelude::*` brings
/// [`GameNovaWorld`] into scope.
pub mod prelude {
    pub use super::{
        GameCargoConsts, GameHullRepairs, GameNovaWorld, GameSalvageConsts, SpentGlobalHandlers,
    };
}

/// The compiled, validated `.nova` world for the active mod set.
///
/// Inserted as a Bevy [`Resource`] by `nova_assets`'s `register_bundles`
/// whenever enabled bundles provide `.nova` content that compiles without
/// errors. Removed when compilation fails or no enabled bundle provides `.nova`
/// files so downstream systems never read a stale world.
#[derive(Resource, Clone, Debug)]
pub struct GameNovaWorld(pub CompiledWorld);

/// The global `once` handlers that fired in the current scenario run, by
/// index into [`CompiledWorld::global_events`].
///
/// One set for both runtimes: the engine `OnDamage` collapse in `nova_ship`
/// and the scenario dispatcher in `nova_scenario` insert into it, and the
/// dispatcher skips a spent handler when it builds a run. The scenario loader
/// owns its lifetime: it is emptied when a run opens fresh and at teardown,
/// and set from the save when a run resumes. The catalog digest pins the
/// ordered handler list, so a saved index names the same handler on Load.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct SpentGlobalHandlers(pub BTreeSet<usize>);

/// Salvage constants for the enabled world.
#[derive(Resource, Clone, Debug, Default)]
pub struct GameSalvageConsts(pub SalvageConsts);

/// Cargo constants for the enabled world.
#[derive(Resource, Clone, Debug, Default)]
pub struct GameCargoConsts(pub CargoConsts);

/// Hull repair rules from the enabled content packages.
#[derive(Resource, Clone, Debug, Default)]
pub struct GameHullRepairs(pub BTreeMap<IdPattern, HullRepairDecl>);

impl GameHullRepairs {
    /// Finds the rule for a section prototype ID: exact, then namespace, then global.
    pub fn resolve(&self, section_id: &str) -> Option<&HullRepairDecl> {
        let id = SlashId::new(section_id);
        self.0
            .iter()
            .filter(|(pattern, _)| pattern.matches(&id))
            .max_by_key(|(pattern, _)| pattern.specificity())
            .map(|(_, rule)| rule)
    }
}

impl GameNovaWorld {
    /// Returns the underlying [`CompiledWorld`].
    pub fn world(&self) -> &CompiledWorld {
        &self.0
    }

    /// Returns the derived equilibrium anchor price in credits for `item_id`, if priced.
    pub fn anchor_price(&self, item_id: &SlashId) -> Option<u64> {
        self.0.anchor_prices.get(item_id).copied()
    }

    /// Returns cargo tables spawned by matching engine `OnAsteroidMined`
    /// handlers. A matching handler with no cargo actions returns `Some` of an
    /// empty vector. A dispatched handler never matches: it runs after a pulse
    /// and decides nothing about its yield.
    pub fn asteroid_mined_tables(&self, asteroid_id: &str) -> Option<Vec<&CargoDecl>> {
        let mut matched = false;
        let tables = self.0.global_events.iter()
            .filter(|handler| handler.event == "OnAsteroidMined")
            .filter(|handler| global_handler_runner(handler) == GlobalHandlerRunnerType::Engine)
            .filter(|handler| handler.filters.iter().all(|filter| {
                filter.name == "asteroid"
                    && matches!(filter.arg("id", 0), Some(CallArgValue::SlashId(id)) if id.as_str() == asteroid_id)
            }))
            .inspect(|_| matched = true)
            .flat_map(|handler| &handler.actions)
            .filter(|action| action.name == "spawn_canister")
            .filter_map(|action| match action.arg("cargo", 0) {
                Some(CallArgValue::SlashId(id)) => Some(&self.0.cargo_tables[id]),
                _ => None,
            })
            .collect();
        matched.then_some(tables)
    }

    /// Rolls guaranteed items and weighted draws from the given cargo table.
    pub fn roll_cargo_items<R: rand::Rng>(
        table: &CargoDecl,
        rng: &mut R,
    ) -> BTreeMap<ItemDesignId, u32> {
        use rand::RngExt as _;
        let items = &table.body.items;
        let weight: u64 = items
            .iter()
            .filter_map(|entry| entry.weight.map(u64::from))
            .sum();
        let mut stacks = BTreeMap::<ItemDesignId, u32>::new();
        let mut add = |entry: &nova_lang::ast::CargoItemEntry, rng: &mut R| {
            let count = u32::try_from(rng.random_range(entry.qty.min..=entry.qty.max))
                .expect("cargo quantity exceeds runtime capacity");
            let stack = stacks.entry(entry.item.as_str().into()).or_default();
            *stack = stack
                .checked_add(count)
                .expect("cargo roll exceeds runtime capacity");
        };
        for entry in items.iter().filter(|entry| entry.weight.is_none()) {
            add(entry, rng);
        }
        if weight > 0 {
            for _ in 0..table.body.rolls {
                let mut draw = rng.random_range(0..weight);
                for entry in items.iter().filter(|entry| entry.weight.is_some()) {
                    let weight = u64::from(entry.weight.expect("weighted entry"));
                    if draw < weight {
                        add(entry, rng);
                        break;
                    }
                    draw -= weight;
                }
            }
        }
        stacks.retain(|_, count| *count != 0);
        stacks
    }

    /// Reports whether a global `OnDestroyed` handler ejects this ship's inventory.
    pub fn ejects_ship_cargo_on_destroy(&self, id: Option<&str>) -> bool {
        self.global_events.iter().any(|handler| {
            handler.event == "OnDestroyed"
                && handler.filters.iter().all(|filter| ship_filter(filter, id))
                && handler.actions.iter().any(|action| {
                    action.name == "spawn_canister"
                        && matches!(action.arg("cargo", 0), Some(CallArgValue::Ident(value)) if value == "entity.cargo")
                })
        })
    }

    /// Finds matching global hull damage handlers that destroy the damaged ship.
    pub fn ship_destruction_handlers_on_damage(
        &self,
        id: Option<&str>,
        hp_fraction: f32,
    ) -> impl Iterator<Item = (usize, bool)> + '_ {
        let vars = BTreeMap::from([("hp_fraction", ExprValue::Number(f64::from(hp_fraction)))]);
        let id = id.map(str::to_owned);
        self.global_events.iter().enumerate().filter_map(move |(index, handler)| {
            (handler.event == "OnDamage"
                && handler.filters.iter().all(|filter| {
                    if filter.name == "expr" {
                        matches!(filter.arg("expr", 0), Some(CallArgValue::Expr(expr))
                            if eval_predicate(expr, &vars).unwrap_or_else(|error| {
                                error!("OnDamage filter at {}: {error}", filter.span);
                                false
                            }))
                    } else {
                        ship_filter(filter, id.as_deref())
                    }
                })
                && handler.actions.iter().any(|action| {
                    action.name == "destroy_ship"
                        && matches!(action.arg("id", 0), Some(CallArgValue::Str(target)) if Some(target.as_str()) == id.as_deref())
                })).then_some((index, handler.once))
        })
    }

    /// Evaluates a job's credit reward, clamps it to zero and rounds to credits.
    ///
    /// # Errors
    /// Returns an error for an unknown job, an invalid formula or missing bindings.
    pub fn eval_job_reward(
        &self,
        job_id: &SlashId,
        vars: &BTreeMap<&str, f64>,
    ) -> Result<u64, EvalError> {
        let job = self
            .0
            .jobs
            .get(job_id)
            .ok_or_else(|| EvalError::UnknownJob(job_id.clone()))?;
        Ok(eval_expr(&job.reward_cr, vars)?.max(0.0).round() as u64)
    }

    /// Returns true if `item_id` is matched by a global `on OnItemUsed` handler.
    pub fn is_usable_item(&self, item_id: &SlashId) -> bool {
        self.0.usable_items.contains(item_id)
    }

    /// Returns true if `recipe_id` is locked at New Game (at least one unlocker targets it).
    pub fn is_recipe_locked_at_start(&self, recipe_id: &SlashId) -> bool {
        self.0.is_recipe_locked_at_start(recipe_id)
    }

    /// Returns true if `recipe_id` is unlocked given `completed` unlockers (`any` / OR rule).
    pub fn is_recipe_unlocked(
        &self,
        recipe_id: &SlashId,
        completed: &BTreeSet<UnlockerSource>,
    ) -> bool {
        self.0.is_recipe_unlocked(recipe_id, completed)
    }

    /// Resolves the most specific `hull_repair` rule for `section_id` (`exact > mod/* > *`).
    pub fn resolve_hull_repair(&self, section_id: &SlashId) -> Option<&HullRepairDecl> {
        self.0.resolve_hull_repair(section_id)
    }

    /// Returns the derived visual bands for the Research UI, ordered from lowest to highest complexity.
    pub fn research_bands(&self) -> &[ResearchBand] {
        &self.0.research_bands
    }

    /// Computes required units for a repeating (or non-repeating) research node at 0-based `level`.
    pub fn research_cost_at_level(
        &self,
        node_id: &SlashId,
        level: u64,
    ) -> Result<Vec<(SlashId, u64, f64)>, EvalError> {
        self.0.research_cost_at_level(node_id, level)
    }

    /// Computes total parallel wall-clock duration for a research node at `level` when fully supplied.
    pub fn research_parallel_duration_secs(
        &self,
        node_id: &SlashId,
        level: u64,
    ) -> Result<f64, EvalError> {
        self.0.research_parallel_duration_secs(node_id, level)
    }

    /// Evaluates the credit and item quantity advancement multipliers at `adv` (`0.0..=1.0`).
    pub fn cargo_adv_multipliers(&self, adv: f64) -> Result<(f64, f64), EvalError> {
        self.0.cargo_adv_multipliers(adv)
    }

    /// Computes a single-unit station price quote for `item_id` at live stock `q` and target `target`.
    pub fn quote_station_price(
        &self,
        item_id: &SlashId,
        q: f64,
        target: f64,
    ) -> Option<PriceQuote> {
        self.0.quote_station_price(item_id, q, target)
    }

    /// Computes total credits paid by a player buying `count` units from a station starting at stock `q_start`.
    pub fn quote_bulk_buy(
        &self,
        item_id: &SlashId,
        q_start: u64,
        target: f64,
        count: u64,
    ) -> Option<u64> {
        self.0.quote_bulk_buy(item_id, q_start, target, count)
    }

    /// Computes total credits received by a player selling `count` units to a station starting at stock `q_start`.
    pub fn quote_bulk_sell(
        &self,
        item_id: &SlashId,
        q_start: u64,
        target: f64,
        count: u64,
    ) -> Option<u64> {
        self.0.quote_bulk_sell(item_id, q_start, target, count)
    }
}

impl Deref for GameNovaWorld {
    type Target = CompiledWorld;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

fn ship_filter(filter: &CallExpr, id: Option<&str>) -> bool {
    filter.name == "entity"
        && !filter.args.is_empty()
        && filter
            .args
            .iter()
            .all(|arg| match (arg.name.as_deref(), &arg.value) {
                (Some("type"), CallArgValue::Ident(kind)) => kind == "ship",
                (Some("id"), CallArgValue::Str(target)) => id == Some(target.as_str()),
                _ => false,
            })
}

#[cfg(test)]
mod tests {
    use nova_lang::{
        compile::{compile_world, ModPackage},
        parser::parse_nova,
    };
    use rand::SeedableRng as _;

    use super::*;

    #[test]
    fn global_handlers_match_mined_asteroids_destroyed_ships_and_damaged_hulls() {
        let file = parse_nova(
            r#"
item demo/ore { name = "Ore", description = "Ore", mass_g = 600 }
item demo/gem { name = "Gem", description = "Gem", mass_g = 300 }
asteroid demo/rock { kind = metal, texture = "rock.png" }
cargo demo/drop {
  rolls = 2
  items = [{ item = demo/ore, qty = 4 }, { item = demo/gem, qty = 3, weight = 1 }]
}
on OnAsteroidMined {
  filter asteroid(id = demo/rock)
  spawn_canister(cargo = demo/drop)
}
on OnDestroyed {
  filter entity(type = ship, id = "raider")
  spawn_canister(cargo = entity.cargo)
}
on OnDamage once {
  filter entity(type = ship, id = "raider"), expr(hp_fraction < 0.5)
  destroy_ship(id = "raider")
}
"#,
        )
        .unwrap();
        let world = GameNovaWorld(
            compile_world(&[ModPackage {
                id: "demo".into(),
                dependencies: vec![],
                files: vec![file],
            }])
            .unwrap(),
        );
        let [table] = world
            .asteroid_mined_tables("demo/rock")
            .unwrap()
            .try_into()
            .unwrap();
        let mut rng = rand::rngs::StdRng::seed_from_u64(42);
        assert_eq!(
            GameNovaWorld::roll_cargo_items(table, &mut rng),
            BTreeMap::from([
                (ItemDesignId::from("demo/ore"), 4),
                (ItemDesignId::from("demo/gem"), 6),
            ])
        );
        assert!(world.asteroid_mined_tables("demo/other").is_none());
        assert!(world.ejects_ship_cargo_on_destroy(Some("raider")));
        assert!(!world.ejects_ship_cargo_on_destroy(Some("merchant")));
        assert_eq!(
            world
                .ship_destruction_handlers_on_damage(Some("raider"), 0.5)
                .count(),
            0
        );
        assert_eq!(
            world
                .ship_destruction_handlers_on_damage(Some("merchant"), 0.25)
                .count(),
            0
        );
        assert_eq!(
            world
                .ship_destruction_handlers_on_damage(Some("raider"), 0.25)
                .collect::<Vec<_>>(),
            [(2, true)]
        );
    }
}
