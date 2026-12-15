//! The item catalog rule: which packs may define which item, and what a valid
//! item is.
//!
//! An item id may be defined by several packs only along a dependency chain:
//! a pack that depends on another, directly or through others, may replace
//! that pack's whole item, and the merge order puts it last. Two packs that
//! define one id with no such chain between them, or with a chain both ways
//! (a dependency cycle), have no order the rule can trust, so BOTH are refused,
//! whatever order they load in. The merge then refuses every pack that
//! depends on a refused one. The base game is a dependency of every other pack.
//!
//! Recipes, consumables and research nodes are judged against the merged item
//! catalog. Sections must name known ammo items. Encounters and music tracks
//! are judged on their own.
//!
//! The runtime merge (`register_bundles`) and the `content lint` walk both
//! call [`item_pack_faults`], so a pack lint passes is a pack the game loads.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use nova_gameplay::prelude::{
    consumable_faults, encounter_faults, recipe_output_faults, recipe_shape_faults,
    recipe_value_faults, research_tree_faults, section_parts_value_cr, section_strip_value_cr,
    ConsumableDesign, EncounterDesign, GameItems, GameRecipes, GameResearchTree, GameSalvageConsts,
    ItemDesign, RecipeDesign, RecipeOutput, ResearchNodeDesign, CARGO_CANISTER_MAX_MASS_G,
};
use nova_mod_format::deps::{transitive_deps, DepGraph};
use nova_modding::prelude::BASE_MOD_ID;
use nova_scenario::prelude::{music_track_faults, MusicTrackDesign};
use nova_ship::prelude::SectionConfig;

/// Glob-import surface: `use nova_assets::items::prelude::*` re-exports the
/// public API of this module.
pub mod prelude {
    pub use super::{item_pack_faults, ItemPack};
}

/// One pack's item definitions, as the rule reads them.
#[derive(Clone, Debug)]
pub struct ItemPack<'a> {
    /// The mod id.
    pub id: &'a str,
    /// The mod ids it declares as dependencies. The base game is implicit.
    pub dependencies: &'a [String],
    /// Every item it defines, in authored order, repeats included.
    pub items: Vec<&'a ItemDesign>,
    /// Every recipe it defines, in authored order.
    pub recipes: Vec<&'a RecipeDesign>,
    /// Every consumable it defines, in authored order.
    pub consumables: Vec<&'a ConsumableDesign>,
    /// Every research node it defines, in authored order, repeats included.
    pub research_nodes: Vec<&'a ResearchNodeDesign>,
    /// Every encounter it defines, in authored order, repeats included.
    pub encounters: Vec<&'a EncounterDesign>,
    /// Every music track it defines, in authored order, repeats included.
    pub music_tracks: Vec<&'a MusicTrackDesign>,
    /// Every section it defines, in authored order: what fires the ammo a
    /// recipe makes.
    pub sections: Vec<&'a SectionConfig>,
}

/// Every fault the item rule finds, by the pack it refuses, in pack id order.
/// Empty when every pack may load. Independent of the order of `packs`.
///
/// A pack is refused for an invalid item it defines, an item id it defines
/// twice, an item id it shares with a pack it has no one-way dependency
/// chain with, and a dependency chain too deep to walk.
///
/// A recipe is judged against the catalog the merge keeps: its pack is
/// refused for each [`recipe_shape_faults`] finding, such as an unknown
/// item or a bad duration. For each [`recipe_value_faults`] finding (a
/// batch that pays, an output heavier than its inputs), the last pack that
/// set the recipe or the price or mass of one of its items is refused: a
/// pack that cheapens a base input is refused, and the base game stays.
///
/// Each output has one recipe: of the recipes the merge keeps, the pack
/// that set one making an output an earlier one makes is refused
/// ([`recipe_output_faults`]).
///
/// A consumable is judged against the same catalog: the pack that set the
/// consumable the merge keeps is refused for each [`consumable_faults`]
/// finding, and a pack is refused for a second consumable of one item.
///
/// A craft-only item a kept section takes as a build
/// part refuses the last pack that set the section or the item, since a
/// build pays its missing parts at their market price.
///
/// An encounter reads no other content, so each pack is refused for every
/// [`encounter_faults`] finding of an encounter it defines, kept by the
/// merge or not, and for an encounter id it defines twice. A pack with no
/// encounter is valid.
///
/// A research node follows the item rule: two packs define one node id
/// only along a dependency chain, else both are refused, and a pack is
/// refused for a node id it defines twice. The tree the merge keeps, in
/// `packs` order with an override in the place of the node it replaces, is
/// judged by [`research_tree_faults`]; each fault refuses the last pack
/// that set one of the nodes or recipes it names.
pub fn item_pack_faults(packs: &[ItemPack<'_>]) -> BTreeMap<String, Vec<String>> {
    let mut faults = catalog_faults(packs);
    for (pack, messages) in research_faults(packs) {
        faults.entry(pack).or_default().extend(messages);
    }
    faults
}

/// The pack ids each pack in `packs` depends on, directly or through
/// others, the base game included; and the fault of each pack whose
/// dependency walk fails.
fn reaches<'p>(
    packs: &[ItemPack<'p>],
) -> (HashMap<&'p str, HashSet<String>>, Vec<(&'p str, String)>) {
    let graph: DepGraph = packs
        .iter()
        .map(|pack| (pack.id.to_string(), pack.dependencies.to_vec()))
        .collect();
    let mut reaches = HashMap::new();
    let mut faults = Vec::new();
    for pack in packs {
        match transitive_deps(&graph, pack.id) {
            Ok(deps) => {
                let mut deps: HashSet<String> = deps.into_iter().collect();
                if pack.id != BASE_MOD_ID {
                    deps.insert(BASE_MOD_ID.to_string());
                }
                reaches.insert(pack.id, deps);
            }
            Err(error) => faults.push((pack.id, error.to_string())),
        }
    }
    (reaches, faults)
}

/// Of the packs that define one id, the pack whose definition the merge
/// keeps: the one that depends on every other, or the first when none does
/// (a fight the item rule refuses).
fn kept_owner<'p>(owners: &BTreeSet<&'p str>, depends: impl Fn(&str, &str) -> bool) -> &'p str {
    owners
        .iter()
        .copied()
        .find(|owner| {
            owners
                .iter()
                .all(|other| other == owner || (depends(owner, other) && !depends(other, owner)))
        })
        .or_else(|| owners.first().copied())
        .expect("an id has at least one owner")
}

/// The faults of the item rule pairs over `definers`: two packs that define
/// one `kind` id with no one-way dependency chain between them.
fn fight_faults<'p>(
    kind: &str,
    definers: &BTreeMap<&str, BTreeSet<&'p str>>,
    depends: impl Fn(&str, &str) -> bool,
) -> Vec<(&'p str, String)> {
    let mut faults = Vec::new();
    for (id, owners) in definers {
        let owners: Vec<&str> = owners.iter().copied().collect();
        for (at, a) in owners.iter().enumerate() {
            for b in &owners[at + 1..] {
                let reason = match (depends(a, b), depends(b, a)) {
                    (true, false) | (false, true) => continue,
                    (true, true) => "they depend on each other",
                    (false, false) => "neither depends on the other",
                };
                let message = format!("{kind} '{id}' is defined by '{a}' and '{b}', and {reason}");
                faults.push((*a, message.clone()));
                faults.push((*b, message));
            }
        }
    }
    faults
}

/// The recipes the merge keeps, in the order each id first loads, with the
/// pack that set each last.
fn kept_recipes<'p>(packs: &[ItemPack<'p>]) -> Vec<(&'p str, &'p RecipeDesign)> {
    let mut kept: Vec<(&str, &RecipeDesign)> = Vec::new();
    for pack in packs {
        for recipe in &pack.recipes {
            match kept.iter_mut().find(|(_, kept)| kept.id == recipe.id) {
                Some(slot) => *slot = (pack.id, *recipe),
                None => kept.push((pack.id, *recipe)),
            }
        }
    }
    kept
}

/// The sections the merge keeps, by id, with the pack that set each last.
fn kept_sections<'p>(packs: &[ItemPack<'p>]) -> BTreeMap<&'p str, (&'p str, &'p SectionConfig)> {
    let mut sections = BTreeMap::new();
    for pack in packs {
        for section in &pack.sections {
            sections.insert(section.base.id.as_str(), (pack.id, *section));
        }
    }
    sections
}

/// The research node rules of [`item_pack_faults`]: the item rule on node
/// ids, then the kept tree against the merged items, recipes and sections.
fn research_faults(packs: &[ItemPack<'_>]) -> BTreeMap<String, Vec<String>> {
    let mut faults: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut fault = |pack: &str, message: String| {
        faults.entry(pack.to_string()).or_default().push(message);
    };
    let (reaches, _) = reaches(packs);
    let depends = |a: &str, b: &str| reaches.get(a).is_some_and(|deps| deps.contains(b));

    let mut definers: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    // Each id in the order it first loads: the tree's row order.
    let mut order: Vec<&str> = Vec::new();
    for pack in packs {
        let mut seen = HashSet::new();
        for node in &pack.research_nodes {
            let id = node.id.as_str();
            if !seen.insert(id) {
                fault(
                    pack.id,
                    format!("the research node '{id}' is defined more than once"),
                );
            }
            if !definers.contains_key(id) {
                order.push(id);
            }
            definers.entry(id).or_default().insert(pack.id);
        }
    }
    for (pack, message) in fight_faults("research node", &definers, depends) {
        fault(pack, message);
    }
    let mut owners: HashMap<&str, &str> = HashMap::new();
    let mut nodes: Vec<ResearchNodeDesign> = Vec::new();
    for id in order {
        let owner = kept_owner(&definers[id], depends);
        let node = packs
            .iter()
            .find(|pack| pack.id == owner)
            .and_then(|pack| {
                pack.research_nodes
                    .iter()
                    .rev()
                    .find(|node| node.id.as_str() == id)
            })
            .expect("the kept owner defines the node");
        owners.insert(id, owner);
        nodes.push((*node).clone());
    }
    let tree = GameResearchTree::new(nodes);

    let recipes = kept_recipes(packs);
    let catalog_recipes = GameRecipes::new(recipes.iter().map(|(_, recipe)| (*recipe).clone()));
    let judged = research_tree_faults(
        &tree,
        &GameItems::new(
            packs
                .iter()
                .flat_map(|pack| pack.items.iter().map(|item| (*item).clone())),
        ),
        &catalog_recipes,
    );
    for judged in judged {
        let set_by: BTreeSet<&str> = judged
            .nodes
            .iter()
            .filter_map(|node| owners.get(node.as_str()).copied())
            .chain(judged.recipe.as_ref().and_then(|recipe| {
                recipes
                    .iter()
                    .find(|(_, kept)| kept.id == *recipe)
                    .map(|(owner, _)| *owner)
            }))
            .collect();
        if set_by.is_empty() {
            fault(BASE_MOD_ID, judged.message);
            continue;
        }
        for owner in &set_by {
            if !set_by.iter().any(|later| depends(later, owner)) {
                fault(owner, judged.message.clone());
            }
        }
    }
    faults
}

/// The item, recipe, consumable, research pack, section part, encounter and
/// music rules of [`item_pack_faults`]: every rule but the research tree.
fn catalog_faults(packs: &[ItemPack<'_>]) -> BTreeMap<String, Vec<String>> {
    let mut faults: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut fault = |pack: &str, message: String| {
        faults.entry(pack.to_string()).or_default().push(message);
    };

    let (reaches, walk_faults) = reaches(packs);
    for (pack, message) in walk_faults {
        fault(pack, message);
    }

    let mut definers: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for pack in packs {
        let mut seen = HashSet::new();
        for item in &pack.items {
            for message in item_faults(item) {
                fault(pack.id, message);
            }
            let id = item.id.as_str();
            if !seen.insert(id) {
                fault(pack.id, format!("item '{id}' is defined more than once"));
            }
            definers.entry(id).or_default().insert(pack.id);
        }
    }

    // Only a walked pack can be judged; a pack whose walk failed is refused
    // above already.
    let depends = |a: &str, b: &str| reaches.get(a).is_some_and(|deps| deps.contains(b));
    for (pack, message) in fight_faults("item", &definers, depends) {
        fault(pack, message);
    }

    // The catalog the merge keeps: the one definition of each id, or the
    // one whose pack depends on every other pack that defines it. An id two
    // packs fight over is refused above; its first definition stands in, so
    // a recipe that uses it is not also refused for an unknown item.
    let effective: BTreeMap<&str, (&str, &ItemDesign)> = definers
        .iter()
        .filter_map(|(id, owners)| {
            let owner = kept_owner(owners, depends);
            let pack = packs.iter().find(|pack| pack.id == owner)?;
            let item = pack
                .items
                .iter()
                .rev()
                .find(|item| item.id.as_str() == *id)?;
            Some((*id, (owner, *item)))
        })
        .collect();
    let catalog = GameItems::new(effective.values().map(|(_, item)| (*item).clone()));
    let sections = kept_sections(packs);
    for (owner, section) in sections.values() {
        if let Some(ammo) = section.kind.reload_item() {
            if catalog.get(ammo).is_none() {
                fault(
                    owner,
                    format!("section '{}': unknown ammo item '{ammo}'", section.base.id),
                );
            }
        }
    }
    for pack in packs {
        for recipe in &pack.recipes {
            for message in recipe_shape_faults(recipe, &catalog) {
                fault(pack.id, message);
            }
            if let RecipeOutput::Section(section) = &recipe.output {
                if !sections.contains_key(section.as_str()) {
                    fault(
                        pack.id,
                        format!("recipe '{}': unknown section '{section}'", recipe.id),
                    );
                }
                continue;
            }
            let value = recipe_value_faults(recipe, &catalog);
            if value.is_empty() {
                continue;
            }
            // The packs whose definitions set the two sides of the rules.
            let priced_by: BTreeSet<&str> = recipe
                .inputs
                .iter()
                .map(|(input, _)| input)
                .chain(std::iter::once(recipe.output_item()))
                .filter_map(|item| effective.get(item.as_str()).map(|(owner, _)| *owner))
                .chain(std::iter::once(pack.id))
                .collect();
            // A pack that replaced an item or the recipe last is the one
            // that broke the rule; a pack it depends on stays loadable.
            for owner in &priced_by {
                if !priced_by.iter().any(|later| depends(later, owner)) {
                    for message in &value {
                        fault(owner, message.clone());
                    }
                }
            }
        }
    }

    // The recipes the merge keeps, in the order each id first loads: a
    // later recipe that makes an earlier one's output refuses the pack that
    // set it, since a Make picks its sub-craft by output.
    let kept_recipes = kept_recipes(packs);
    for (owner, recipe) in &kept_recipes {
        if !matches!(recipe.output, RecipeOutput::Section(_)) {
            continue;
        }
        for (input, _) in &recipe.inputs {
            let Some((item_owner, item)) = effective.get(input.as_str()) else {
                continue;
            };
            if item.is_traded() {
                continue;
            }
            let setters: BTreeSet<&str> = [*owner, *item_owner].into_iter().collect();
            for setter in &setters {
                if !setters.iter().any(|later| depends(later, setter)) {
                    fault(
                        setter,
                        format!(
                            "section recipe '{}': input '{input}' has no resolved target price",
                            recipe.id
                        ),
                    );
                }
            }
        }
    }
    for (id, message) in recipe_output_faults(kept_recipes.iter().map(|(_, recipe)| *recipe)) {
        if let Some((owner, _)) = kept_recipes.iter().find(|(_, recipe)| recipe.id == id) {
            fault(owner, message);
        }
    }

    // The consumables the merge keeps: the last definition of each item in
    // load order, as a recipe overlay.
    let mut kept: BTreeMap<&str, (&str, &ConsumableDesign)> = BTreeMap::new();
    for pack in packs {
        let mut seen = HashSet::new();
        for consumable in &pack.consumables {
            let item = consumable.item.as_str();
            if !seen.insert(item) {
                fault(
                    pack.id,
                    format!("the consumable '{item}' is defined more than once"),
                );
            }
            kept.insert(item, (pack.id, consumable));
        }
    }
    for (owner, consumable) in kept.values() {
        for message in consumable_faults(consumable, &catalog) {
            fault(owner, message);
        }
    }

    let default_yield = GameSalvageConsts::default().0.default_strip_yield as f32;
    for (owner, section) in sections.values() {
        let id = section.base.id.as_str();
        let assembly = kept_recipes.iter().find(
            |(_, recipe)| matches!(&recipe.output, RecipeOutput::Section(output) if output == id),
        );
        let yield_ = section.base.strip_yield.unwrap_or(default_yield);
        let valid_yield = yield_ > 0.0 && yield_ <= 1.0;
        if !valid_yield {
            fault(
                owner,
                format!("section '{id}': strip_yield {yield_} is outside (0, 1]"),
            );
        }
        let keep = section.base.strip_keep.as_ref();
        if let Some(keep) = keep {
            if !effective.contains_key(keep.as_str()) {
                fault(
                    owner,
                    format!("section '{id}': strip_keep '{keep}' is not a known item"),
                );
            } else if !assembly
                .is_some_and(|(_, recipe)| recipe.inputs.iter().any(|(item, _)| item == keep))
            {
                fault(
                    owner,
                    format!("section '{id}': strip_keep '{keep}' is not a section recipe input"),
                );
            }
        }
        let Some((recipe_owner, recipe)) = assembly else {
            continue;
        };
        if !valid_yield
            || recipe.inputs.iter().any(|(item, count)| {
                *count == 0 || !catalog.get(item).is_some_and(ItemDesign::is_traded)
            })
        {
            continue;
        }
        let value = section_parts_value_cr(&recipe.inputs, &catalog);
        let strip = section_strip_value_cr(&recipe.inputs, yield_, keep, &catalog);
        if strip >= value {
            let set_by: BTreeSet<_> = [*owner, *recipe_owner]
                .into_iter()
                .chain(
                    recipe
                        .inputs
                        .iter()
                        .filter_map(|(id, _)| effective.get(id.as_str()).map(|(owner, _)| *owner)),
                )
                .collect();
            for setter in &set_by {
                if !set_by.iter().any(|later| depends(later, setter)) {
                    fault(setter, format!("section '{id}': build recipe strips for {strip} cr at bid, not below its {value} cr at ask"));
                }
            }
        }
    }

    for pack in packs {
        let mut seen = HashSet::new();
        for encounter in &pack.encounters {
            for message in encounter_faults(encounter) {
                fault(pack.id, message);
            }
            let id = encounter.id.as_str();
            if !seen.insert(id) {
                fault(
                    pack.id,
                    format!("the encounter '{id}' is defined more than once"),
                );
            }
        }
        let mut seen = HashSet::new();
        for track in &pack.music_tracks {
            for message in music_track_faults(track) {
                fault(pack.id, message);
            }
            let id = track.id.as_str();
            if !seen.insert(id) {
                fault(
                    pack.id,
                    format!("the music track '{id}' is defined more than once"),
                );
            }
        }
    }

    faults
}

/// What is wrong with one item definition on its own.
fn item_faults(item: &ItemDesign) -> Vec<String> {
    let id = item.id.as_str();
    let mut faults = Vec::new();
    if id.trim().is_empty() {
        faults.push("an item has an empty id".to_string());
    }
    if item.name.trim().is_empty() {
        faults.push(format!("item '{id}' has an empty name"));
    }
    if item.about.trim().is_empty() {
        faults.push(format!("item '{id}' has an empty about"));
    }
    if item.mass_g == 0 {
        faults.push(format!("item '{id}' has a mass_g of 0"));
    }
    if item.mass_g > CARGO_CANISTER_MAX_MASS_G {
        faults.push(format!(
            "item '{id}' has a mass_g of {}; an item must fit one {CARGO_CANISTER_MAX_MASS_G} g canister",
            item.mass_g
        ));
    }
    if item.target_price_cr == Some(0) {
        faults.push(format!("item '{id}' has a target_price_cr of 0"));
    }
    if item.craft_only && item.target_price_cr.is_some() {
        faults.push(format!(
            "item '{id}' is craft_only and has a target_price_cr; a craft-only item has no market price"
        ));
    }
    faults
}

#[cfg(test)]
mod tests {
    use nova_gameplay::prelude::{
        ConsumableType, ItemCategoryType, ItemDesignId, RecipeDesignId, ResearchEffectType,
        ResearchNodeDesignId, ResearchStatType,
    };

    use super::*;

    #[test]
    fn cargo_rejects_unknown_items_and_invalid_draw_bounds() {
        use nova_gameplay::prelude::{CargoDesign, CargoItemEntry};
        let table = CargoDesign {
            id: "test/cargo".into(),
            items: vec![CargoItemEntry {
                item: "missing".into(),
                qty: (2, 0),
                weight: Some(0),
            }],
            credits: Some((8, 2)),
            rolls: 1,
        };
        let faults = cargo_faults(&table, &GameItems::default());
        for fault in [
            "unknown item missing",
            "invalid quantity",
            "zero weight",
            "invalid credit",
        ] {
            assert!(
                faults.iter().any(|message| message.contains(fault)),
                "{faults:?}"
            );
        }
    }

    fn item(id: &str, mass_g: u32) -> ItemDesign {
        let category = ItemCategoryType::Parts;
        ItemDesign {
            id: ItemDesignId::from(id),
            name: id.to_string(),
            about: format!("{id} for tests."),
            category,
            mass_g,
            target_price_cr: Some(7),
            craft_only: false,
        }
    }

    /// `item` at equilibrium `target_price_cr`.
    fn priced(mut item: ItemDesign, target_price_cr: u32) -> ItemDesign {
        item.target_price_cr = Some(target_price_cr);
        item
    }

    fn base_items() -> Vec<ItemDesign> {
        [
            "base/HullPlate",
            "base/PdcRound",
            "base/RailSlug",
            "base/Torpedo",
            "base/StoneOre",
            "base/IronOre",
            "base/WaterIce",
            "base/CarbonOre",
            "base/Rations",
            "base/SalvagedParts",
            "base/Medkit",
        ]
        .into_iter()
        .map(|id| item(id, 1_000))
        .collect()
    }

    fn pack<'a>(id: &'a str, deps: &'a [String], items: &'a [ItemDesign]) -> ItemPack<'a> {
        ItemPack {
            id,
            dependencies: deps,
            items: items.iter().collect(),
            recipes: Vec::new(),
            consumables: Vec::new(),
            research_nodes: Vec::new(),
            encounters: Vec::new(),
            music_tracks: Vec::new(),
            sections: Vec::new(),
        }
    }

    /// A T1 recipe that makes one `output` from `inputs`.
    fn recipe(id: &str, inputs: &[(&str, u32)], output: &str) -> RecipeDesign {
        RecipeDesign {
            id: RecipeDesignId::from(id),
            inputs: inputs
                .iter()
                .map(|(input, count)| (ItemDesignId::from(*input), *count))
                .collect(),
            output: RecipeOutput::Item(ItemDesignId::from(output), 1),
            duration_secs: Some(10.0),
        }
    }

    /// The base game with an `Alloy` whose bid is covered by two iron ore at
    /// ask.
    fn base_with_alloy() -> (Vec<ItemDesign>, RecipeDesign) {
        let mut base = base_items();
        base.push(priced(item("Alloy", 1_000), 14));
        let alloy_recipe = recipe("base/alloy", &[("base/IronOre", 2)], "Alloy");
        (base, alloy_recipe)
    }

    /// Two unrelated packs that define one id are both refused, and the
    /// verdict is the same in either load order.
    #[test]
    fn unrelated_packs_defining_one_item_are_both_refused_in_any_order() {
        let base = base_items();
        let core = [item("deep-salvage/reactor_core", 80_000)];
        let rival = [item("deep-salvage/reactor_core", 1_000)];
        let none: [String; 0] = [];
        let forward = catalog_faults(&[
            pack(BASE_MOD_ID, &none, &base),
            pack("deep-salvage", &none, &core),
            pack("ore-rush", &none, &rival),
        ]);
        let backward = catalog_faults(&[
            pack("ore-rush", &none, &rival),
            pack("deep-salvage", &none, &core),
            pack(BASE_MOD_ID, &none, &base),
        ]);
        assert_eq!(forward, backward);
        let message = "item 'deep-salvage/reactor_core' is defined by 'deep-salvage' and \
                       'ore-rush', and neither depends on the other";
        assert_eq!(
            forward,
            BTreeMap::from([
                ("deep-salvage".to_string(), vec![message.to_string()]),
                ("ore-rush".to_string(), vec![message.to_string()]),
            ])
        );
    }

    /// A pack may replace an item of a pack it depends on, the base game
    /// included, with its own mass and price; a
    /// pack the item's owner depends on back may not.
    #[test]
    fn a_dependent_pack_may_replace_an_item_and_a_cycle_may_not() {
        let base = base_items();
        let rations = priced(item("base/Rations", 3_000), 17);
        let plate = [
            item("base/HullPlate", 12_000),
            item("base/SalvagedParts", 30_000),
            rations,
        ];
        let core = [item("deep-salvage/reactor_core", 80_000)];
        let none: [String; 0] = [];
        let on_salvage = ["deep-salvage".to_string()];
        assert!(catalog_faults(&[
            pack(BASE_MOD_ID, &none, &base),
            pack("heavy-plates", &none, &plate),
            pack("deep-salvage", &none, &core),
            pack("salvage-plus", &on_salvage, &core),
        ])
        .is_empty());

        let on_plus = ["salvage-plus".to_string()];
        let faults = catalog_faults(&[
            pack(BASE_MOD_ID, &none, &base),
            pack("deep-salvage", &on_plus, &core),
            pack("salvage-plus", &on_salvage, &core),
        ]);
        assert_eq!(
            faults.keys().collect::<Vec<_>>(),
            ["deep-salvage", "salvage-plus"]
        );
        assert!(faults["deep-salvage"][0].ends_with("they depend on each other"));
    }

    #[test]
    fn invalid_item_mass_and_duplicate_ids_are_refused() {
        let base = [
            item("Oversize", CARGO_CANISTER_MAX_MASS_G + 1),
            item("Scrap", 0),
            item("Scrap", 2_000),
        ];
        let faults = catalog_faults(&[pack(BASE_MOD_ID, &[], &base)]);
        assert_eq!(
            faults[BASE_MOD_ID],
            [
                "item 'Oversize' has a mass_g of 1000001; an item must fit one 1000000 g canister",
                "item 'Scrap' has a mass_g of 0",
                "item 'Scrap' is defined more than once",
            ]
        );
    }

    /// The recipe is priced by the catalog the merge keeps. A dependent
    /// pack that cheapens an input until the base recipe pays is the pack
    /// refused; the base game it replaced an item of still loads.
    #[test]
    fn a_pack_that_cheapens_a_recipe_input_is_the_one_refused() {
        let (base_items, alloy_recipe) = base_with_alloy();
        let cheap = [priced(item("base/IronOre", 1_000), 1)];
        let none: [String; 0] = [];
        let mut base = pack(BASE_MOD_ID, &none, &base_items);
        base.recipes = vec![&alloy_recipe];
        assert!(catalog_faults(std::slice::from_ref(&base)).is_empty());
        let faults = catalog_faults(&[base, pack("cheap-ore", &none, &cheap)]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["cheap-ore"]);
        assert!(
            faults["cheap-ore"][0].starts_with("the recipe 'base/alloy'"),
            "{faults:?}"
        );
    }

    /// A mod recipe that takes an item no pack defines refuses the mod, not
    /// the base game.
    #[test]
    fn a_mod_recipe_with_an_unknown_input_refuses_its_pack() {
        let (base_items, _) = base_with_alloy();
        let broken = recipe("odd/core", &[("Unobtainium", 1)], "Alloy");
        let none: [String; 0] = [];
        let mut odd = pack("odd", &none, &[]);
        odd.recipes = vec![&broken];
        let faults = catalog_faults(&[pack(BASE_MOD_ID, &none, &base_items), odd]);
        assert_eq!(
            faults,
            BTreeMap::from([(
                "odd".to_string(),
                vec!["the recipe 'odd/core' takes 'Unobtainium', which is no item".to_string()]
            )])
        );
    }

    /// A mod recipe for an output a base recipe makes refuses the mod; a
    /// mod that replaces the base recipe by its id loads.
    #[test]
    fn a_second_recipe_for_one_output_refuses_its_pack() {
        let (base_items, alloy_recipe) = base_with_alloy();
        let none: [String; 0] = [];
        let mut base = pack(BASE_MOD_ID, &none, &base_items);
        base.recipes = vec![&alloy_recipe];
        let twin = recipe("twin/alloy", &[("base/IronOre", 2)], "Alloy");
        let mut twin_pack = pack("twin", &none, &[]);
        twin_pack.recipes = vec![&twin];
        let faults = catalog_faults(&[base.clone(), twin_pack]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["twin"]);
        assert!(
            faults["twin"][0].contains("one recipe per output"),
            "{faults:?}"
        );
        let mut replace = pack("replace", &none, &[]);
        replace.recipes = vec![&alloy_recipe];
        assert!(catalog_faults(&[base, replace]).is_empty());
    }

    #[test]
    fn a_pack_that_removes_a_section_input_price_is_refused() {
        let mut items = base_items();
        let spar = item("Spar", 1_000);
        items.push(spar.clone());
        let lance = railgun("base/lance");
        let assembly = RecipeDesign {
            output: RecipeOutput::Section(lance.base.id.clone()),
            duration_secs: None,
            ..recipe("base/assemble_lance", &[("Spar", 2)], "unused")
        };
        let mut base = pack(BASE_MOD_ID, &[], &items);
        base.sections = vec![&lance];
        base.recipes = vec![&assembly];
        let deps = [BASE_MOD_ID.to_string()];
        let unpriced = [ItemDesign {
            target_price_cr: None,
            craft_only: false,
            ..spar
        }];
        let faults = catalog_faults(&[base, pack("no-price", &deps, &unpriced)]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["no-price"]);
        assert!(faults["no-price"].iter().any(|message| message
            == "section recipe 'base/assemble_lance': input 'Spar' has no resolved target price"));
    }

    #[test]
    fn a_section_cannot_strip_for_its_assembly_cost() {
        let mut items = base_items();
        items.push(ItemDesign {
            target_price_cr: Some(1),
            craft_only: false,
            ..item("Spar", 1_000)
        });
        let mut lance = railgun("base/lance");
        lance.base.strip_yield = Some(1.0);
        let assembly = RecipeDesign {
            output: RecipeOutput::Section(lance.base.id.clone()),
            duration_secs: None,
            ..recipe("base/assemble_lance", &[("Spar", 2)], "unused")
        };
        let mut base = pack(BASE_MOD_ID, &[], &items);
        base.sections = vec![&lance];
        base.recipes = vec![&assembly];
        let faults = catalog_faults(&[base]);
        assert!(
            faults[BASE_MOD_ID]
                .iter()
                .any(|message| message.contains("not below")),
            "{faults:?}"
        );
    }

    #[test]
    fn timed_and_duplicate_section_recipes_fail_catalog_validation() {
        let items = base_items();
        let lance = railgun("base/lance");
        let assembly = RecipeDesign {
            output: RecipeOutput::Section(lance.base.id.clone()),
            duration_secs: None,
            ..recipe("base/assemble_lance", &[("base/IronOre", 2)], "unused")
        };
        let timed = RecipeDesign {
            id: "base/duplicate_lance".into(),
            duration_secs: Some(1.0),
            ..assembly.clone()
        };
        let mut base = pack(BASE_MOD_ID, &[], &items);
        base.sections = vec![&lance];
        base.recipes = vec![&assembly];
        assert!(catalog_faults(&[base.clone()]).is_empty());

        base.recipes.push(&timed);
        let faults = catalog_faults(&[base]);
        assert!(faults[BASE_MOD_ID]
            .iter()
            .any(|message| message.contains("cannot specify a duration")));
        assert!(faults[BASE_MOD_ID]
            .iter()
            .any(|message| message.contains("one recipe per output")));
    }

    /// A railgun section `id` at `advancement` that reloads rail slugs from
    /// the hold.
    fn railgun(id: &str) -> SectionConfig {
        use nova_ship::prelude::{
            AmmoCapacity, BaseSectionConfig, RailgunSectionConfig, ReloadConfig, SectionKind,
            SectionReloadConfig,
        };
        SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                ..Default::default()
            },
            kind: SectionKind::Railgun(RailgunSectionConfig {
                ammo: "base/RailSlug".into(),
                ammunition: AmmoCapacity::Limited(1),
                reload: ReloadConfig::Batch(SectionReloadConfig {
                    delay: 4.0,
                    amount: 1,
                }),
                ..Default::default()
            }),
        }
    }

    fn kit(item: &str, health: f32) -> ConsumableDesign {
        ConsumableDesign {
            item: ItemDesignId::from(item),
            effect: ConsumableType::Repair {
                health,
                duration_secs: 10.0,
            },
        }
    }

    /// A mod that depends on the base game may replace the base kit by its
    /// item; a pack that defines one consumable twice, or one that heals
    /// nothing, is the pack refused.
    #[test]
    fn a_mod_consumable_replaces_by_item_and_a_bad_one_refuses_its_pack() {
        let mut base_items = base_items();
        base_items.push(item("Kit", 1_000));
        let base_kit = kit("Kit", 80.0);
        let none: [String; 0] = [];
        let mut base = pack(BASE_MOD_ID, &none, &base_items);
        base.consumables = vec![&base_kit];
        assert!(catalog_faults(std::slice::from_ref(&base)).is_empty());

        let bigger = kit("Kit", 120.0);
        let mut replace = pack("bigger", &none, &[]);
        replace.consumables = vec![&bigger];
        assert!(catalog_faults(&[base.clone(), replace]).is_empty());

        let mut twice = pack("twice", &none, &[]);
        twice.consumables = vec![&bigger, &bigger];
        let faults = catalog_faults(&[base.clone(), twice]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["twice"]);
        assert!(
            faults["twice"][0].contains("defined more than once"),
            "{faults:?}"
        );

        let empty = kit("Kit", 0.0);
        let mut broken = pack("broken", &none, &[]);
        broken.consumables = vec![&empty];
        let faults = catalog_faults(&[base, broken]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["broken"]);
        assert!(faults["broken"][0].contains("heals 0"), "{faults:?}");
    }

    /// A pack with no encounter loads. A mod replaces a base encounter by
    /// its id; a pack that defines one id twice, weighs one at zero or hails
    /// with an empty line is refused, and the base game stays.
    #[test]
    fn a_mod_encounter_replaces_by_id_and_a_bad_one_refuses_its_pack() {
        use nova_gameplay::prelude::{EncounterPlayerType, EncounterType, HailJobType};

        let encounter = |id: &str, weight: u32, line: &str| EncounterDesign {
            id: id.into(),
            weight,
            player: EncounterPlayerType::Any,
            kind: EncounterType::Hail {
                job: HailJobType::Distress,
                line: line.to_string(),
            },
        };
        let items = base_items();
        let none: [String; 0] = [];
        let base_call = encounter("base/distress_call", 3, "Mayday.");
        let mut base = pack(BASE_MOD_ID, &none, &items);
        assert!(
            catalog_faults(std::slice::from_ref(&base)).is_empty(),
            "an empty encounter set is valid"
        );
        base.encounters = vec![&base_call];
        assert!(catalog_faults(std::slice::from_ref(&base)).is_empty());

        let rarer = encounter("base/distress_call", 1, "Mayday.");
        let mut replace = pack("rarer", &none, &[]);
        replace.encounters = vec![&rarer];
        assert!(catalog_faults(&[base.clone(), replace]).is_empty());

        let mut twice = pack("twice", &none, &[]);
        twice.encounters = vec![&rarer, &rarer];
        let faults = catalog_faults(&[base.clone(), twice]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["twice"]);
        assert_eq!(
            faults["twice"],
            ["the encounter 'base/distress_call' is defined more than once"]
        );

        let never = encounter("broken/never", 0, "");
        let mut broken = pack("broken", &none, &[]);
        broken.encounters = vec![&never];
        let faults = catalog_faults(&[base, broken]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["broken"]);
        assert_eq!(
            faults["broken"],
            [
                "the encounter 'broken/never' has a weight of 0; it must be above 0",
                "the encounter 'broken/never' hails with an empty line",
            ]
        );
    }

    /// A research node: `needs` empty makes it the root, which costs nothing.
    fn node(id: &str, needs: &[&str], effects: Vec<ResearchEffectType>) -> ResearchNodeDesign {
        let root = needs.is_empty();
        ResearchNodeDesign {
            id: ResearchNodeDesignId::from(id),
            name: id.to_string(),
            about: format!("{id} for tests."),
            needs: needs
                .iter()
                .map(|need| ResearchNodeDesignId::from(*need))
                .collect(),
            costs: if root {
                Vec::new()
            } else {
                vec![nova_gameplay::prelude::ResearchCostLine {
                    item: ItemDesignId::from("lab/pack"),
                    count: 1,
                    duration_secs: 1.0,
                }]
            },
            effects,
            repeats: false,
            repeat_scale: None,
        }
    }

    struct BaseResearch {
        items: Vec<ItemDesign>,
        nodes: Vec<ResearchNodeDesign>,
    }

    impl BaseResearch {
        fn new() -> Self {
            let mut items = base_items();
            items.push(item("lab/pack", 1_000));
            Self {
                items,
                nodes: vec![
                    node("base/core", &[], vec![]),
                    node("base/t2", &["base/core"], vec![]),
                    node("base/t3", &["base/t2"], vec![]),
                ],
            }
        }

        fn pack<'a>(&'a self, none: &'a [String]) -> ItemPack<'a> {
            let mut base = pack(BASE_MOD_ID, none, &self.items);
            base.research_nodes = self.nodes.iter().collect();
            base
        }
    }

    fn with_nodes<'a>(
        id: &'a str,
        deps: &'a [String],
        nodes: &'a [ResearchNodeDesign],
    ) -> ItemPack<'a> {
        let mut pack = pack(id, deps, &[]);
        pack.research_nodes = nodes.iter().collect();
        pack
    }

    #[test]
    fn research_costs_accept_ordinary_items_and_refuse_unknown_ids() {
        let mut base = BaseResearch::new();
        let none: [String; 0] = [];
        assert_eq!(item_pack_faults(&[base.pack(&none)]), BTreeMap::new());

        base.nodes[1].costs = vec![nova_gameplay::prelude::ResearchCostLine {
            item: ItemDesignId::from("lab/missing"),
            count: 1,
            duration_secs: 1.0,
        }];
        assert_eq!(
            item_pack_faults(&[base.pack(&none)])[BASE_MOD_ID],
            ["research node 'base/t2' spends unknown item 'lab/missing'"]
        );
    }

    /// Two packs define one research node only along a dependency chain;
    /// two unrelated packs that do are both refused, in any order, and an
    /// override along a chain loads.
    #[test]
    fn two_unrelated_packs_that_define_one_node_are_both_refused() {
        let base = BaseResearch::new();
        let none: [String; 0] = [];
        let plating = [node(
            "lab/plating",
            &["base/core"],
            vec![ResearchEffectType::Bonus {
                stat: ResearchStatType::CraftTime,
                percent: -5,
            }],
        )];
        let message = "research node 'lab/plating' is defined by 'a' and 'b', and neither \
                       depends on the other";
        for order in [["a", "b"], ["b", "a"]] {
            let faults = item_pack_faults(&[
                base.pack(&none),
                with_nodes(order[0], &none, &plating),
                with_nodes(order[1], &none, &plating),
            ]);
            assert_eq!(
                faults,
                BTreeMap::from([
                    ("a".to_string(), vec![message.to_string()]),
                    ("b".to_string(), vec![message.to_string()]),
                ])
            );
        }
        let on_a = ["a".to_string()];
        assert_eq!(
            item_pack_faults(&[
                base.pack(&none),
                with_nodes("a", &none, &plating),
                with_nodes("b", &on_a, &plating),
            ]),
            BTreeMap::new()
        );
    }
}

/// Checks a cargo table against the item catalog visible to its bundle.
pub fn cargo_faults(
    table: &nova_gameplay::prelude::CargoDesign,
    items: &nova_gameplay::prelude::GameItems,
) -> Vec<String> {
    let mut faults = Vec::new();
    if table.id.as_str().is_empty() {
        faults.push("cargo table has an empty ID".into());
    }
    if table.id.as_str().starts_with("asteroid/")
        && (table.credits.is_some()
            || table.rolls != 0
            || table.items.len() > 1
            || table
                .items
                .iter()
                .any(|entry| entry.qty != (1, 1) || entry.weight.is_some()))
    {
        faults.push(format!(
            "{} must contain no drops or one guaranteed item per corner",
            table.id
        ));
    }
    for entry in &table.items {
        if items.get(&entry.item).is_none() {
            faults.push(format!("cargo names unknown item {}", entry.item));
        }
        if entry.qty.0 > entry.qty.1 || entry.qty.1 == 0 {
            faults.push(format!(
                "cargo item {} has invalid quantity bounds {:?}",
                entry.item, entry.qty
            ));
        }
        if entry.weight == Some(0) {
            faults.push(format!("cargo item {} has zero weight", entry.item));
        }
    }
    if table.credits.is_some_and(|(lo, hi)| lo > hi) {
        faults.push("cargo has invalid credit bounds".into());
    }
    faults
}

/// Checks item and positive finite engine values for an authored repair rule.
pub fn hull_repair_faults(rule: &nova_lang::ast::HullRepairDecl, items: &GameItems) -> Vec<String> {
    let mut faults = Vec::new();
    if items.get(&rule.item.as_str().into()).is_none() {
        faults.push(format!("hull repair names unknown item {}", rule.item));
    }
    for (field, value) in [("health", rule.health), ("duration", rule.duration_secs)] {
        let value = value as f32;
        if !value.is_finite() || value <= 0.0 {
            faults.push(format!(
                "hull repair for {} needs positive finite {field}",
                rule.item
            ));
        }
    }
    faults
}
