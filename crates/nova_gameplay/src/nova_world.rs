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
        CallArgValue, CallExpr, CargoConsts, CargoDecl, EventHandler, HullRepairDecl, IdPattern,
        SalvageConsts, SlashId,
    },
    compile::{global_handler_runner, CompiledWorld, GlobalHandlerRunnerType},
};

use crate::inventory::ItemDesignId;

/// Glob-import surface: `use nova_gameplay::nova_world::prelude::*` brings
/// [`GameNovaWorld`] into scope.
pub mod prelude {
    pub use nova_lang::compile::{ItemUseRules, RepairOnUse};

    pub use super::{
        GameCargoConsts, GameHullRepairs, GameNovaWorld, GameSalvageConsts, HandlerDesignId,
        SpentGlobalHandlers,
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

/// The authored id of a `once` event handler (`once <id>`): what a save
/// records a spent handler by. A global handler's id is `<mod>/<name>`,
/// unique across the loaded mods; a scenario handler's is a local name,
/// unique in its scenario. Inserting, removing or reordering other handlers
/// does not change which handler an id names.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(transparent))]
pub struct HandlerDesignId(pub String);

impl HandlerDesignId {
    /// The authored id.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&str> for HandlerDesignId {
    fn from(id: &str) -> Self {
        Self(id.to_owned())
    }
}

impl From<String> for HandlerDesignId {
    fn from(id: String) -> Self {
        Self(id)
    }
}

impl std::fmt::Display for HandlerDesignId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The global `once` handlers that fired in the current scenario run, by
/// their authored [`HandlerDesignId`] in [`CompiledWorld::global_events`].
///
/// Only the scenario dispatcher in `nova_scenario` runs a global `once`
/// handler: it inserts into this set when one fires and skips a spent handler
/// when it builds a run. The scenario loader
/// owns its lifetime: it is emptied when a run opens fresh and at teardown,
/// and set from the save when a run resumes. A Load refuses a saved id that
/// names no loaded global `once` handler.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct SpentGlobalHandlers(pub BTreeSet<HandlerDesignId>);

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

    fn asteroid_mined_handlers<'a, 'b>(
        &'a self,
        asteroid_id: &'b str,
    ) -> impl Iterator<Item = &'a EventHandler> + use<'a, 'b> {
        self.0
            .global_events
            .iter()
            .filter(|handler| handler.event == "OnAsteroidMined")
            .filter(|handler| global_handler_runner(handler) == GlobalHandlerRunnerType::Engine)
            .filter(move |handler| {
                handler.filters.iter().all(|filter| {
                    filter.name == "asteroid"
                        && matches!(
                            filter.arg("id", 0),
                            Some(CallArgValue::SlashId(id)) if id.as_str() == asteroid_id
                        )
                })
            })
    }

    fn handler_cargo_tables<'a>(
        &'a self,
        handler: &'a EventHandler,
    ) -> impl Iterator<Item = &'a CargoDecl> {
        handler
            .actions
            .iter()
            .filter(|action| action.name == "spawn_canister")
            .filter_map(|action| match action.arg("cargo", 0) {
                Some(CallArgValue::SlashId(id)) => Some(&self.0.cargo_tables[id]),
                _ => None,
            })
    }

    /// Returns cargo tables spawned by matching engine `OnAsteroidMined`
    /// handlers. A matching handler with no cargo actions returns `Some` of an
    /// empty vector. A dispatched handler never matches: it runs after a pulse
    /// and decides nothing about its yield.
    pub fn asteroid_mined_tables(&self, asteroid_id: &str) -> Option<Vec<&CargoDecl>> {
        let mut matched = false;
        let tables = self
            .asteroid_mined_handlers(asteroid_id)
            .inspect(|_| matched = true)
            .flat_map(|handler| self.handler_cargo_tables(handler))
            .collect();
        matched.then_some(tables)
    }

    /// The item id a rock of `asteroid_id` yields per cut corner, without
    /// allocating an [`ItemDesignId`]: the first item of the first table its
    /// engine `OnAsteroidMined` handlers roll. `None` for a barren rock.
    pub fn asteroid_ore_id(&self, asteroid_id: &str) -> Option<&str> {
        self.asteroid_mined_handlers(asteroid_id)
            .flat_map(|handler| self.handler_cargo_tables(handler))
            .find_map(|table| table.body.items.first())
            .map(|entry| entry.item.as_str())
    }

    /// The item a rock of `asteroid_id` yields per cut corner, for a planner
    /// that values rocks: the first item of the first table its engine
    /// `OnAsteroidMined` handlers roll. `None` for a barren rock: no engine
    /// handler names it, or its tables list no item.
    pub fn asteroid_ore(&self, asteroid_id: &str) -> Option<ItemDesignId> {
        self.asteroid_ore_id(asteroid_id).map(ItemDesignId::from)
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

    /// The effective repair rule that makes `item` usable from Inventory.
    pub fn item_use(&self, item: &ItemDesignId) -> Option<&nova_lang::compile::RepairOnUse> {
        self.0.item_uses.get(item.as_str())
    }

    /// The rules used by Load to validate a frozen effect before thaw.
    pub fn item_use_rules(&self) -> &nova_lang::compile::ItemUseRules {
        &self.0.item_uses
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
    fn global_handlers_match_mined_asteroids_and_destroyed_ships() {
        let file = parse_nova(
            r#"
item demo/ore { name = "Ore", description = "Ore", category = material, mass_g = 600, target_price_cr = 10 }
item demo/gem { name = "Gem", description = "Gem", category = material, mass_g = 300, target_price_cr = 20 }
asteroid demo/rock { kind = metal }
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
"#,
        )
        .unwrap();
        let world = GameNovaWorld(
            compile_world(&[ModPackage {
                id: "demo".into(),
                namespace: "demo".into(),
                dependencies: vec![],
                external: Vec::new(),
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
        assert_eq!(
            world.asteroid_ore("demo/rock"),
            Some(ItemDesignId::from("demo/ore"))
        );
        assert_eq!(world.asteroid_ore_id("demo/rock"), Some("demo/ore"));
        assert!(world.asteroid_ore("demo/other").is_none());
        assert!(world.ejects_ship_cargo_on_destroy(Some("raider")));
        assert!(!world.ejects_ship_cargo_on_destroy(Some("merchant")));
    }

    #[test]
    fn asteroid_ore_skips_empty_tables_and_returns_none_for_barren_handlers() {
        let file = parse_nova(
            r#"
item demo/ore { name = "Ore", description = "Ore", category = material, mass_g = 600, target_price_cr = 10 }
asteroid demo/mixed { kind = metal }
asteroid demo/empty_handler { kind = rock }
cargo demo/empty {
  rolls = 0
  items = []
}
cargo demo/drop {
  rolls = 0
  items = [{ item = demo/ore, qty = 2 }]
}
on OnAsteroidMined {
  filter asteroid(id = demo/mixed)
  spawn_canister(cargo = demo/empty)
}
on OnAsteroidMined {
  filter asteroid(id = demo/mixed)
  spawn_canister(cargo = demo/drop)
}
on OnAsteroidMined {
  filter asteroid(id = demo/empty_handler)
}
"#,
        )
        .unwrap();
        let world = GameNovaWorld(
            compile_world(&[ModPackage {
                id: "demo".into(),
                namespace: "demo".into(),
                dependencies: vec![],
                external: Vec::new(),
                files: vec![file],
            }])
            .unwrap(),
        );
        assert_eq!(world.asteroid_mined_tables("demo/mixed").unwrap().len(), 2);
        assert_eq!(world.asteroid_ore_id("demo/mixed"), Some("demo/ore"));
        assert_eq!(
            world.asteroid_ore("demo/mixed"),
            Some(ItemDesignId::from("demo/ore"))
        );
        assert_eq!(
            world.asteroid_mined_tables("demo/empty_handler"),
            Some(Vec::new())
        );
        assert_eq!(world.asteroid_ore_id("demo/empty_handler"), None);
        assert_eq!(world.asteroid_ore("demo/empty_handler"), None);
    }
}
