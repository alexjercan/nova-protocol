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
//! Recipes, consumables and research packs are judged here too, against the
//! item catalog the merge keeps, since a pack that replaces an item can
//! break a recipe, a consumable or a research pack another pack owns. A station recipe of ammo is judged
//! against the sections the merge keeps, since a pack that raises a weapon's
//! advancement can put a recipe's floor below it. A recipe is judged
//! against the other recipes the merge keeps, since a station that crafts it
//! must reach the tier of every input's recipe, and a section against them
//! too, since a station that builds it must reach the tier of every part's
//! recipe. Encounters and music tracks are judged here as well, each on its own, so one walk refuses a
//! pack for every catalog fault it carries.
//!
//! The runtime merge (`register_bundles`) and the `content lint` walk both
//! call [`item_pack_faults`], so a pack lint passes is a pack the game loads.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use nova_gameplay::prelude::{
    build_part_tier_fault, consumable_faults, encounter_faults, recipe_floor_fault,
    recipe_output_faults, recipe_shape_faults, recipe_tier_faults, recipe_value_faults,
    research_pack_faults, ConsumableDesign, EncounterDesign, GameItems, ItemCategoryType,
    ItemDesign, ItemMarketType, ItemRoleType, RecipeDesign, RecipeDesignId, ResearchPackDesign,
    CARGO_CANISTER_MAX_MASS_G,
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
    /// Every research pack it defines, in authored order.
    pub research_packs: Vec<&'a ResearchPackDesign>,
    /// Every encounter it defines, in authored order, repeats included.
    pub encounters: Vec<&'a EncounterDesign>,
    /// Every music track it defines, in authored order, repeats included.
    pub music_tracks: Vec<&'a MusicTrackDesign>,
    /// Every section it defines, in authored order: what fires the ammo a
    /// station recipe makes.
    pub sections: Vec<&'a SectionConfig>,
}

/// Every fault the item rule finds, by the pack it refuses, in pack id order.
/// Empty when every pack may load. Independent of the order of `packs`.
///
/// A pack is refused for an invalid item it defines, an item id it defines
/// twice, an item id it shares with a pack it has no one-way dependency
/// chain with, and a dependency chain too deep to walk. The base game is
/// also refused when it lacks one of [`ItemRoleType::ALL`].
///
/// A recipe is judged against the catalog the merge keeps: its pack is
/// refused for each [`recipe_shape_faults`] finding, such as an unknown
/// item or a bad duration. For each [`recipe_value_faults`] finding (a
/// batch that pays, an output heavier than its inputs), the last pack that
/// set the recipe or the price or mass of one of its items is refused: a
/// pack that cheapens a base input is refused, and the base game stays.
///
/// A station recipe is judged against the sections the merge keeps, the
/// last definition of each id in `packs` order: for a [`recipe_floor_fault`]
/// (a floor below the lowest advancement of a section that fires its
/// output), the last pack that set the recipe or one of those sections is
/// refused.
///
/// Each output has one recipe: of the recipes the merge keeps, the pack
/// that set one making an output an earlier one makes is refused
/// ([`recipe_output_faults`]).
///
/// Of the recipes the merge keeps, one below the tier of an input's recipe
/// refuses the last pack that set either recipe ([`recipe_tier_faults`]).
/// Of the sections the merge keeps, one that opens below the floor of a
/// part's recipe refuses the last pack that set the section or the recipe
/// ([`build_part_tier_fault`]).
///
/// A consumable is judged against the same catalog: the pack that set the
/// consumable the merge keeps is refused for each [`consumable_faults`]
/// finding, and a pack is refused for a second consumable of one item.
///
/// A research pack follows the item rule: two packs define one item's
/// research pack only along a dependency chain, else both are refused. The
/// kept one is judged by [`research_pack_faults`], and refused when no kept
/// recipe makes its item or that recipe's tier differs from its tier. A
/// Research item of the kept catalog with no kept research pack refuses the
/// pack that set the item. A craft-only item a kept section takes as a build
/// part refuses the last pack that set the section or the item, since a
/// build pays its missing parts at their market price.
///
/// An encounter reads no other content, so each pack is refused for every
/// [`encounter_faults`] finding of an encounter it defines, kept by the
/// merge or not, and for an encounter id it defines twice. A pack with no
/// encounter is valid.
pub fn item_pack_faults(packs: &[ItemPack<'_>]) -> BTreeMap<String, Vec<String>> {
    let mut faults: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut fault = |pack: &str, message: String| {
        faults.entry(pack.to_string()).or_default().push(message);
    };

    let graph: DepGraph = packs
        .iter()
        .map(|pack| (pack.id.to_string(), pack.dependencies.to_vec()))
        .collect();
    let mut reaches: HashMap<&str, HashSet<String>> = HashMap::new();
    for pack in packs {
        match transitive_deps(&graph, pack.id) {
            Ok(deps) => {
                let mut deps: HashSet<String> = deps.into_iter().collect();
                if pack.id != BASE_MOD_ID {
                    deps.insert(BASE_MOD_ID.to_string());
                }
                reaches.insert(pack.id, deps);
            }
            Err(error) => fault(pack.id, error.to_string()),
        }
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
    for (id, owners) in &definers {
        let owners: Vec<&str> = owners.iter().copied().collect();
        for (at, a) in owners.iter().enumerate() {
            for b in &owners[at + 1..] {
                let reason = match (depends(a, b), depends(b, a)) {
                    (true, false) | (false, true) => continue,
                    (true, true) => "they depend on each other",
                    (false, false) => "neither depends on the other",
                };
                let message = format!("item '{id}' is defined by '{a}' and '{b}', and {reason}");
                fault(a, message.clone());
                fault(b, message);
            }
        }
    }

    // The catalog the merge keeps: the one definition of each id, or the
    // one whose pack depends on every other pack that defines it. An id two
    // packs fight over is refused above; its first definition stands in, so
    // a recipe that uses it is not also refused for an unknown item.
    let effective: BTreeMap<&str, (&str, &ItemDesign)> = definers
        .iter()
        .filter_map(|(id, owners)| {
            let owner = owners
                .iter()
                .copied()
                .find(|owner| {
                    owners.iter().all(|other| {
                        other == owner || (depends(owner, other) && !depends(other, owner))
                    })
                })
                .or_else(|| owners.first().copied())?;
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
    // The sections the merge keeps, by id, with the pack that set each.
    let mut sections: BTreeMap<&str, (&str, &SectionConfig)> = BTreeMap::new();
    for pack in packs {
        for section in &pack.sections {
            sections.insert(section.base.id.as_str(), (pack.id, section));
        }
    }
    for pack in packs {
        for recipe in &pack.recipes {
            let firing: Vec<(&str, f32)> = sections
                .values()
                .filter(|(_, section)| {
                    section
                        .kind
                        .reload_item()
                        .is_some_and(|role| role.id() == recipe.output_item().as_str())
                })
                .map(|(owner, section)| (*owner, section.base.advancement))
                .collect();
            let tier = firing.iter().map(|(_, tier)| *tier).reduce(f32::min);
            if let Some(message) = recipe_floor_fault(recipe, tier) {
                let set_by: BTreeSet<&str> = firing
                    .iter()
                    .map(|(owner, _)| *owner)
                    .chain(std::iter::once(pack.id))
                    .collect();
                for owner in &set_by {
                    if !set_by.iter().any(|later| depends(later, owner)) {
                        fault(owner, message.clone());
                    }
                }
            }
            for message in recipe_shape_faults(recipe, &catalog) {
                fault(pack.id, message);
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
                .chain(std::iter::once(&recipe.output.0))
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
    let mut kept_recipes: Vec<(&str, &RecipeDesign)> = Vec::new();
    for pack in packs {
        for recipe in &pack.recipes {
            match kept_recipes
                .iter_mut()
                .find(|(_, kept)| kept.id == recipe.id)
            {
                Some(slot) => *slot = (pack.id, *recipe),
                None => kept_recipes.push((pack.id, *recipe)),
            }
        }
    }
    for (id, message) in recipe_output_faults(kept_recipes.iter().map(|(_, recipe)| *recipe)) {
        if let Some((owner, _)) = kept_recipes.iter().find(|(_, recipe)| recipe.id == id) {
            fault(owner, message);
        }
    }

    // A tier fault spans two definitions: the pack that set either one last
    // broke the rule, and a pack it depends on stays loadable.
    let owner_of = |id: &RecipeDesignId| {
        kept_recipes
            .iter()
            .find(|(_, recipe)| recipe.id == *id)
            .map(|(owner, _)| *owner)
    };
    let mut tier_faults: Vec<(BTreeSet<&str>, String)> = Vec::new();
    for (low, high, message) in recipe_tier_faults(kept_recipes.iter().map(|(_, recipe)| *recipe)) {
        let set_by = [&low, &high].into_iter().filter_map(owner_of).collect();
        tier_faults.push((set_by, message));
    }
    for (owner, section) in sections.values() {
        for part in section.base.build.parts.keys() {
            let Some((recipe_owner, recipe)) = kept_recipes
                .iter()
                .find(|(_, recipe)| recipe.output_item() == part)
            else {
                continue;
            };
            if let Some(message) =
                build_part_tier_fault(&section.base.id, section.base.advancement, recipe)
            {
                tier_faults.push(([*owner, *recipe_owner].into_iter().collect(), message));
            }
        }
    }
    for (set_by, message) in tier_faults {
        for owner in &set_by {
            if !set_by.iter().any(|later| depends(later, owner)) {
                fault(owner, message.clone());
            }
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

    // Research packs follow the item rule: two packs may define one only
    // along a dependency chain, and the pack that depends on the others
    // sets the one the merge keeps.
    let mut research_definers: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for pack in packs {
        let mut seen = HashSet::new();
        for research_pack in &pack.research_packs {
            let item = research_pack.item.as_str();
            if !seen.insert(item) {
                fault(
                    pack.id,
                    format!("the research pack '{item}' is defined more than once"),
                );
            }
            research_definers.entry(item).or_default().insert(pack.id);
        }
    }
    let mut kept: BTreeMap<&str, (&str, &ResearchPackDesign)> = BTreeMap::new();
    for (item, owners) in &research_definers {
        let owners: Vec<&str> = owners.iter().copied().collect();
        for (at, a) in owners.iter().enumerate() {
            for b in &owners[at + 1..] {
                let reason = match (depends(a, b), depends(b, a)) {
                    (true, false) | (false, true) => continue,
                    (true, true) => "they depend on each other",
                    (false, false) => "neither depends on the other",
                };
                let message =
                    format!("research pack '{item}' is defined by '{a}' and '{b}', and {reason}");
                fault(a, message.clone());
                fault(b, message);
            }
        }
        let owner = owners
            .iter()
            .copied()
            .find(|owner| {
                owners.iter().all(|other| {
                    other == owner || (depends(owner, other) && !depends(other, owner))
                })
            })
            .unwrap_or(owners[0]);
        let design = packs.iter().find(|pack| pack.id == owner).and_then(|pack| {
            pack.research_packs
                .iter()
                .rev()
                .find(|design| design.item.as_str() == *item)
        });
        if let Some(design) = design {
            kept.insert(item, (owner, *design));
        }
    }
    for (owner, research_pack) in kept.values() {
        for message in research_pack_faults(research_pack, &catalog) {
            fault(owner, message);
        }
        // Craft is the only source of a pack, and its tier is the tier of
        // the recipe that makes it.
        let item = &research_pack.item;
        let Some((recipe_owner, recipe)) = kept_recipes
            .iter()
            .find(|(_, recipe)| recipe.output_item() == item)
        else {
            fault(
                owner,
                format!("the research pack '{item}' has no recipe that makes it"),
            );
            continue;
        };
        if recipe.tier != research_pack.tier {
            let message = format!(
                "the research pack '{item}' is {:?}, but recipe '{}' makes it at {:?}",
                research_pack.tier, recipe.id, recipe.tier
            );
            let set_by: BTreeSet<&str> = [*owner, *recipe_owner].into_iter().collect();
            for setter in &set_by {
                if !set_by.iter().any(|later| depends(later, setter)) {
                    fault(setter, message.clone());
                }
            }
        }
    }
    for (id, (owner, item)) in &effective {
        if item.category == ItemCategoryType::Research && !kept.contains_key(id) {
            fault(
                owner,
                format!("item '{id}' is a Research item with no research pack"),
            );
        }
    }

    for (owner, section) in sections.values() {
        for part in section.base.build.parts.keys() {
            let Some((item_owner, item)) = effective.get(part.as_str()) else {
                continue;
            };
            if item.market != ItemMarketType::CraftOnly {
                continue;
            }
            let message = format!(
                "section '{}' takes '{part}', a craft-only item, as a build part; a section must \
                 not take an item no market prices",
                section.base.id
            );
            let set_by: BTreeSet<&str> = [*owner, *item_owner].into_iter().collect();
            for setter in &set_by {
                if !set_by.iter().any(|later| depends(later, setter)) {
                    fault(setter, message.clone());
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

    if let Some(base) = packs.iter().find(|pack| pack.id == BASE_MOD_ID) {
        for role in ItemRoleType::ALL {
            if !base.items.iter().any(|item| item.id.as_str() == role.id()) {
                fault(BASE_MOD_ID, format!("item '{}' is not defined", role.id()));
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
    match item.market {
        ItemMarketType::Traded {
            lot,
            ask_cr,
            bid_cr,
        } => {
            if item.category == ItemCategoryType::Research {
                faults.push(format!(
                    "item '{id}' is a Research item with a market price; a Research item must \
                     be CraftOnly"
                ));
            }
            if lot == 0 {
                faults.push(format!("item '{id}' has a price lot of 0"));
            }
            if bid_cr > ask_cr {
                faults.push(format!(
                    "item '{id}' has a bid_cr of {bid_cr} above its ask_cr of {ask_cr}"
                ));
            }
        }
        ItemMarketType::CraftOnly => {
            if item.category != ItemCategoryType::Research {
                faults.push(format!(
                    "item '{id}' is CraftOnly and filed under {:?}; only a Research item may be \
                     CraftOnly",
                    item.category
                ));
            }
        }
    }
    if let Some(role) = ItemRoleType::ALL.iter().find(|role| role.id() == id) {
        if item.category != role.category() {
            faults.push(format!(
                "item '{id}' is filed under {:?}; the game uses it as {:?}",
                item.category,
                role.category()
            ));
        }
    }
    // Mining, a jettison and a destroyed hold all pack items into canisters.
    if item.mass_g > CARGO_CANISTER_MAX_MASS_G {
        faults.push(format!(
            "item '{id}' has a mass_g of {}; an item must fit one {CARGO_CANISTER_MAX_MASS_G} g \
             canister",
            item.mass_g
        ));
    }
    faults
}

#[cfg(test)]
mod tests {
    use nova_gameplay::prelude::{
        ConsumableType, CraftSiteType, CraftTierType, ItemCategoryType, ItemDesignId,
        RecipeDesignId,
    };

    use super::*;

    fn item(id: &str, mass_g: u32) -> ItemDesign {
        let category = ItemRoleType::ALL
            .iter()
            .find(|role| role.id() == id)
            .map_or(ItemCategoryType::Parts, |role| role.category());
        ItemDesign {
            id: ItemDesignId::from(id),
            name: id.to_string(),
            about: format!("{id} for tests."),
            category,
            mass_g,
            market: ItemMarketType::Traded {
                lot: 1,
                ask_cr: 10,
                bid_cr: 5,
            },
        }
    }

    /// `item` at `ask_cr` and `bid_cr` for a lot of one.
    fn priced(mut item: ItemDesign, ask_cr: u32, bid_cr: u32) -> ItemDesign {
        item.market = ItemMarketType::Traded {
            lot: 1,
            ask_cr,
            bid_cr,
        };
        item
    }

    fn base_items() -> Vec<ItemDesign> {
        ItemRoleType::ALL
            .iter()
            .map(|role| item(role.id(), 1_000))
            .collect()
    }

    fn pack<'a>(id: &'a str, deps: &'a [String], items: &'a [ItemDesign]) -> ItemPack<'a> {
        ItemPack {
            id,
            dependencies: deps,
            items: items.iter().collect(),
            recipes: Vec::new(),
            consumables: Vec::new(),
            research_packs: Vec::new(),
            encounters: Vec::new(),
            music_tracks: Vec::new(),
            sections: Vec::new(),
        }
    }

    /// A T1 station recipe that makes one `output` from `inputs` for
    /// `fee_cr`.
    fn recipe(id: &str, inputs: &[(&str, u32)], output: &str, fee_cr: u32) -> RecipeDesign {
        RecipeDesign {
            id: RecipeDesignId::from(id),
            inputs: inputs
                .iter()
                .map(|(input, count)| (ItemDesignId::from(*input), *count))
                .collect(),
            output: (ItemDesignId::from(output), 1),
            duration_secs: 10.0,
            site: CraftSiteType::Station { fee_cr },
            tier: CraftTierType::T1,
        }
    }

    /// The base game with an `Alloy` that sells for 80 cr at bid and the
    /// recipe that makes it from two iron ore (10 cr ask) for a 60 cr fee:
    /// a batch costs exactly what it sells for.
    fn base_with_alloy() -> (Vec<ItemDesign>, RecipeDesign) {
        let mut base = base_items();
        base.push(priced(item("Alloy", 1_000), 80, 80));
        let alloy_recipe = recipe(
            "base/alloy",
            &[(ItemRoleType::IronOre.id(), 2)],
            "Alloy",
            60,
        );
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
        let forward = item_pack_faults(&[
            pack(BASE_MOD_ID, &none, &base),
            pack("deep-salvage", &none, &core),
            pack("ore-rush", &none, &rival),
        ]);
        let backward = item_pack_faults(&[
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
    /// included, with its own mass and prices but a role item's category; a
    /// pack the item's owner depends on back may not.
    #[test]
    fn a_dependent_pack_may_replace_an_item_and_a_cycle_may_not() {
        let base = base_items();
        let mut rations = priced(item(ItemRoleType::Rations.id(), 3_000), 20, 15);
        let plate = [
            item(ItemRoleType::HullPlate.id(), 12_000),
            item(ItemRoleType::SalvagedParts.id(), 30_000),
            rations.clone(),
        ];
        let core = [item("deep-salvage/reactor_core", 80_000)];
        let none: [String; 0] = [];
        let on_salvage = ["deep-salvage".to_string()];
        assert!(item_pack_faults(&[
            pack(BASE_MOD_ID, &none, &base),
            pack("heavy-plates", &none, &plate),
            pack("deep-salvage", &none, &core),
            pack("salvage-plus", &on_salvage, &core),
        ])
        .is_empty());

        rations.category = ItemCategoryType::Parts;
        let refiled = [rations];
        assert_eq!(
            item_pack_faults(&[
                pack(BASE_MOD_ID, &none, &base),
                pack("cheap-rations", &none, &refiled),
            ]),
            BTreeMap::from([(
                "cheap-rations".to_string(),
                vec!["item 'Rations' is filed under Parts; the game uses it as Food".to_string()],
            )])
        );

        let on_plus = ["salvage-plus".to_string()];
        let faults = item_pack_faults(&[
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

    /// The base game must define every role item under its category, an id
    /// may appear once per pack, a mass of zero is refused, and an item must
    /// fit one canister.
    #[test]
    fn the_base_game_keeps_every_role_and_no_pack_repeats_or_weightless_items() {
        let mut base = base_items();
        base.retain(|item| {
            ![ItemRoleType::Torpedo, ItemRoleType::SalvagedParts]
                .iter()
                .any(|role| role.id() == item.id.as_str())
        });
        base[0].category = ItemCategoryType::Food;
        for item in &mut base {
            if item.id.as_str() == ItemRoleType::PdcRound.id() {
                item.mass_g = CARGO_CANISTER_MAX_MASS_G + 1;
            } else if item.id.as_str() == ItemRoleType::Rations.id() {
                item.category = ItemCategoryType::Parts;
            }
        }
        base.push(item("Scrap", 0));
        base.push(item("Scrap", 2_000));
        let none: [String; 0] = [];
        let faults = item_pack_faults(&[pack(BASE_MOD_ID, &none, &base)]);
        assert_eq!(
            faults[BASE_MOD_ID],
            [
                "item 'HullPlate' is filed under Food; the game uses it as Repair",
                "item 'PdcRound' has a mass_g of 1000001; an item must fit one 1000000 g \
                 canister",
                "item 'Rations' is filed under Parts; the game uses it as Food",
                "item 'Scrap' has a mass_g of 0",
                "item 'Scrap' is defined more than once",
                "item 'Torpedo' is not defined",
                "item 'SalvagedParts' is not defined",
            ]
        );
    }

    /// A Research item is craft-only and has a research pack design, and
    /// both hold the other way: a pack design names only a Research item
    /// and only a Research item is craft-only. Each break is a fault of the
    /// pack that makes it.
    #[test]
    fn a_research_item_and_its_pack_design_require_each_other() {
        let research = |id: &str, market| ItemDesign {
            category: ItemCategoryType::Research,
            market,
            ..item(id, 1_000)
        };
        let base = base_items();
        let lab = [
            research("lab/pack", ItemMarketType::CraftOnly),
            research("lab/loose", ItemMarketType::CraftOnly),
            research("lab/priced", item("x", 1).market),
            ItemDesign {
                market: ItemMarketType::CraftOnly,
                ..item("lab/hoard", 1_000)
            },
            item("lab/crate", 1_000),
        ];
        let designs = ["lab/pack", "lab/priced", "lab/crate"].map(|id| ResearchPackDesign {
            item: ItemDesignId::from(id),
            tier: CraftTierType::T1,
        });
        let makes_pack = recipe(
            "lab/pack",
            &[(ItemRoleType::IronOre.id(), 1)],
            "lab/pack",
            5,
        );
        let none: [String; 0] = [];
        let mut mod_pack = pack("lab", &none, &lab);
        mod_pack.research_packs = designs.iter().collect();
        mod_pack.recipes = vec![&makes_pack];
        let faults = item_pack_faults(&[pack(BASE_MOD_ID, &none, &base), mod_pack]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["lab"]);
        assert_eq!(
            faults["lab"]
                .iter()
                .map(String::as_str)
                .collect::<BTreeSet<_>>(),
            BTreeSet::from([
                "item 'lab/priced' is a Research item with a market price; a Research item \
                 must be CraftOnly",
                "item 'lab/hoard' is CraftOnly and filed under Parts; only a Research item may \
                 be CraftOnly",
                "the research pack 'lab/crate' names an item filed under Parts; a research pack \
                 must be a Research item",
                "item 'lab/loose' is a Research item with no research pack",
                "the research pack 'lab/priced' has no recipe that makes it",
                "the research pack 'lab/crate' has no recipe that makes it",
            ])
        );
    }

    /// Two packs define one research pack only along a dependency chain,
    /// as an item, and a pack's tier is the tier of the recipe that makes
    /// it.
    #[test]
    fn a_research_pack_follows_the_item_rule_and_its_recipe_tier() {
        let mut base = base_items();
        base.push(ItemDesign {
            category: ItemCategoryType::Research,
            market: ItemMarketType::CraftOnly,
            ..item("lab/pack", 1_000)
        });
        let mut makes_pack = recipe(
            "lab/pack",
            &[(ItemRoleType::IronOre.id(), 1)],
            "lab/pack",
            5,
        );
        makes_pack.tier = CraftTierType::T2;
        let t1 = ResearchPackDesign {
            item: ItemDesignId::from("lab/pack"),
            tier: CraftTierType::T1,
        };
        let t2 = ResearchPackDesign {
            tier: CraftTierType::T2,
            ..t1.clone()
        };
        let none: [String; 0] = [];
        fn with<'a>(
            id: &'a str,
            deps: &'a [String],
            design: &'a ResearchPackDesign,
        ) -> ItemPack<'a> {
            let mut pack = pack(id, deps, &[]);
            pack.research_packs = vec![design];
            pack
        }
        let mut base_pack = pack(BASE_MOD_ID, &none, &base);
        base_pack.recipes = vec![&makes_pack];
        base_pack.research_packs = vec![&t2];
        assert!(item_pack_faults(std::slice::from_ref(&base_pack)).is_empty());

        base_pack.research_packs = vec![&t1];
        assert_eq!(
            item_pack_faults(std::slice::from_ref(&base_pack)),
            BTreeMap::from([(
                BASE_MOD_ID.to_string(),
                vec![
                    "the research pack 'lab/pack' is T1, but recipe 'lab/pack' makes it at T2"
                        .to_string()
                ],
            )])
        );

        base_pack.research_packs = vec![&t2];
        let on_a = ["a".to_string()];
        assert!(item_pack_faults(&[
            base_pack.clone(),
            with("a", &none, &t2),
            with("b", &on_a, &t2),
        ])
        .is_empty());
        let faults = item_pack_faults(&[base_pack, with("a", &none, &t2), with("b", &none, &t2)]);
        let message = "research pack 'lab/pack' is defined by 'a' and 'b', and neither depends \
                       on the other";
        assert_eq!(
            faults,
            BTreeMap::from([
                ("a".to_string(), vec![message.to_string()]),
                ("b".to_string(), vec![message.to_string()]),
            ])
        );
    }

    /// The recipe is priced by the catalog the merge keeps. A dependent
    /// pack that cheapens an input until the base recipe pays is the pack
    /// refused; the base game it replaced an item of still loads.
    #[test]
    fn a_pack_that_cheapens_a_recipe_input_is_the_one_refused() {
        let (base_items, alloy_recipe) = base_with_alloy();
        let cheap = [priced(item(ItemRoleType::IronOre.id(), 1_000), 1, 1)];
        let none: [String; 0] = [];
        let mut base = pack(BASE_MOD_ID, &none, &base_items);
        base.recipes = vec![&alloy_recipe];
        assert!(item_pack_faults(std::slice::from_ref(&base)).is_empty());
        let faults = item_pack_faults(&[base, pack("cheap-ore", &none, &cheap)]);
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
        let broken = recipe("odd/core", &[("Unobtainium", 1)], "Alloy", 0);
        let none: [String; 0] = [];
        let mut odd = pack("odd", &none, &[]);
        odd.recipes = vec![&broken];
        let faults = item_pack_faults(&[pack(BASE_MOD_ID, &none, &base_items), odd]);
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
        let twin = recipe(
            "twin/alloy",
            &[(ItemRoleType::IronOre.id(), 2)],
            "Alloy",
            60,
        );
        let mut twin_pack = pack("twin", &none, &[]);
        twin_pack.recipes = vec![&twin];
        let faults = item_pack_faults(&[base.clone(), twin_pack]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["twin"]);
        assert!(
            faults["twin"][0].contains("one recipe per output"),
            "{faults:?}"
        );
        let mut replace = pack("replace", &none, &[]);
        replace.recipes = vec![&alloy_recipe];
        assert!(item_pack_faults(&[base, replace]).is_empty());
    }

    /// A railgun section `id` at `advancement` that reloads rail slugs from
    /// the hold.
    fn railgun(id: &str, advancement: f32) -> SectionConfig {
        use nova_ship::prelude::{
            AmmoCapacity, BaseSectionConfig, RailgunSectionConfig, ReloadConfig, SectionKind,
            SectionReloadConfig,
        };
        SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                advancement,
                ..Default::default()
            },
            kind: SectionKind::Railgun(RailgunSectionConfig {
                ammunition: AmmoCapacity::Limited(1),
                reload: ReloadConfig::Batch(SectionReloadConfig {
                    delay: 4.0,
                    amount: 1,
                }),
                ..Default::default()
            }),
        }
    }

    /// A station recipe of rail slugs below the lowest railgun that fires
    /// them refuses its pack; at that floor it loads. A dependent pack that
    /// raises the railgun above a base recipe's floor is the one refused.
    #[test]
    fn a_station_ammo_recipe_below_the_weapons_that_fire_it_refuses_the_pack_that_broke_it() {
        let base_items = base_items();
        let slugs = |tier| RecipeDesign {
            tier,
            ..recipe(
                "base/rail_slug",
                &[(ItemRoleType::IronOre.id(), 2)],
                ItemRoleType::RailSlug.id(),
                60,
            )
        };
        let (lance, heavy) = (railgun("lance", 0.5), railgun("heavy", 0.6));
        let low = slugs(CraftTierType::T2);
        let mut base = pack(BASE_MOD_ID, &[], &base_items);
        base.recipes = vec![&low];
        base.sections = vec![&lance, &heavy];
        let faults = item_pack_faults(&[base.clone()]);
        assert_eq!(faults.len(), 1, "{faults:?}");
        assert!(
            faults[BASE_MOD_ID][0].contains("at T2 (station advancement 0.25), below 0.5"),
            "{faults:?}"
        );

        let floor = slugs(CraftTierType::T3);
        base.recipes = vec![&floor];
        assert!(item_pack_faults(&[base.clone()]).is_empty());

        let raised = railgun("lance", 0.7);
        let mut late = pack("late-lance", &[], &[]);
        late.sections = vec![&raised];
        let faults = item_pack_faults(&[base, late]);
        assert_eq!(
            faults.keys().collect::<Vec<_>>(),
            ["late-lance"],
            "{faults:?}"
        );
    }

    /// A recipe below the tier of an input's recipe refuses the pack that
    /// set it, and a dependent pack that raises a base input's recipe above
    /// a base recipe is the one refused.
    #[test]
    fn a_recipe_below_an_input_recipe_tier_refuses_the_pack_that_broke_it() {
        let mut items = base_items();
        items.extend([item("Plate", 1_000), item("Bolt", 1_000)]);
        let plate = RecipeDesign {
            tier: CraftTierType::T2,
            ..recipe(
                "base/plate",
                &[(ItemRoleType::IronOre.id(), 2)],
                "Plate",
                10,
            )
        };
        let bolt = RecipeDesign {
            tier: CraftTierType::T2,
            ..recipe("base/bolt", &[("Plate", 1)], "Bolt", 10)
        };
        let mut base = pack(BASE_MOD_ID, &[], &items);
        base.recipes = vec![&plate, &bolt];
        assert!(item_pack_faults(&[base.clone()]).is_empty());

        let low_bolt = recipe("base/bolt", &[("Plate", 1)], "Bolt", 10);
        let mut cheap = pack("cheap", &[], &[]);
        cheap.recipes = vec![&low_bolt];
        let faults = item_pack_faults(&[base.clone(), cheap]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["cheap"], "{faults:?}");
        assert!(
            faults["cheap"][0].contains("which the T2 recipe 'base/plate' makes"),
            "{faults:?}"
        );

        let high_plate = RecipeDesign {
            tier: CraftTierType::T3,
            ..plate.clone()
        };
        let mut raise = pack("raise", &[], &[]);
        raise.recipes = vec![&high_plate];
        let faults = item_pack_faults(&[base, raise]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["raise"], "{faults:?}");
    }

    /// A section that opens below the floor of a part's recipe refuses the
    /// pack that set it; at the floor it loads.
    #[test]
    fn a_section_below_a_part_recipe_floor_refuses_the_pack_that_broke_it() {
        let mut items = base_items();
        items.push(item("Mark", 1_000));
        let mark = RecipeDesign {
            tier: CraftTierType::T2,
            ..recipe("base/mark", &[(ItemRoleType::IronOre.id(), 2)], "Mark", 10)
        };
        let hull = |advancement| {
            let mut section = railgun("marked", advancement);
            section.base.build.parts = [(ItemDesignId::from("Mark"), 1)].into();
            section
        };
        let mut base = pack(BASE_MOD_ID, &[], &items);
        base.recipes = vec![&mark];
        let (low, floor) = (hull(0.2), hull(0.25));
        let mut early = pack("early", &[], &[]);
        early.sections = vec![&low];
        let faults = item_pack_faults(&[base.clone(), early]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["early"], "{faults:?}");
        assert!(
            faults["early"][0].contains("section 'marked' opens at advancement 0.2"),
            "{faults:?}"
        );
        let mut level = pack("level", &[], &[]);
        level.sections = vec![&floor];
        assert!(item_pack_faults(&[base, level]).is_empty());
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
        assert!(item_pack_faults(std::slice::from_ref(&base)).is_empty());

        let bigger = kit("Kit", 120.0);
        let mut replace = pack("bigger", &none, &[]);
        replace.consumables = vec![&bigger];
        assert!(item_pack_faults(&[base.clone(), replace]).is_empty());

        let mut twice = pack("twice", &none, &[]);
        twice.consumables = vec![&bigger, &bigger];
        let faults = item_pack_faults(&[base.clone(), twice]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["twice"]);
        assert!(
            faults["twice"][0].contains("defined more than once"),
            "{faults:?}"
        );

        let empty = kit("Kit", 0.0);
        let mut broken = pack("broken", &none, &[]);
        broken.consumables = vec![&empty];
        let faults = item_pack_faults(&[base, broken]);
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
            item_pack_faults(std::slice::from_ref(&base)).is_empty(),
            "an empty encounter set is valid"
        );
        base.encounters = vec![&base_call];
        assert!(item_pack_faults(std::slice::from_ref(&base)).is_empty());

        let rarer = encounter("base/distress_call", 1, "Mayday.");
        let mut replace = pack("rarer", &none, &[]);
        replace.encounters = vec![&rarer];
        assert!(item_pack_faults(&[base.clone(), replace]).is_empty());

        let mut twice = pack("twice", &none, &[]);
        twice.encounters = vec![&rarer, &rarer];
        let faults = item_pack_faults(&[base.clone(), twice]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["twice"]);
        assert_eq!(
            faults["twice"],
            ["the encounter 'base/distress_call' is defined more than once"]
        );

        let never = encounter("broken/never", 0, "");
        let mut broken = pack("broken", &none, &[]);
        broken.encounters = vec![&never];
        let faults = item_pack_faults(&[base, broken]);
        assert_eq!(faults.keys().collect::<Vec<_>>(), ["broken"]);
        assert_eq!(
            faults["broken"],
            [
                "the encounter 'broken/never' has a weight of 0; it must be above 0",
                "the encounter 'broken/never' hails with an empty line",
            ]
        );
    }
}
