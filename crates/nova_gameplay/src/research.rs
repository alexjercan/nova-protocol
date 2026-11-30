//! Research packs: craft-only items a station's research spends.
//!
//! A [`ResearchPackDesign`] is authored content keyed by the item it makes a
//! pack. It names the pack's [`CraftTierType`]: the tier of research the pack
//! serves. The mod merge publishes the effective packs as
//! [`GameResearchPacks`]; [`research_pack_faults`] is the rule the merge and
//! content lint share.
//!
//! A pack item is filed under [`ItemCategoryType::Research`] and is
//! [`ItemMarketType::CraftOnly`](crate::inventory::prelude::ItemMarketType): no market buys or sells it and no station
//! stock lists it. Item lint refuses a Research item without a pack design,
//! a craft-only item outside Research and a Research item that is not
//! craft-only.

use std::collections::BTreeMap;

use bevy::prelude::*;

use crate::{
    crafting::prelude::CraftTierType,
    inventory::prelude::{GameItems, ItemCategoryType, ItemDesignId},
};

/// Glob-import surface: `use nova_gameplay::research::prelude::*`.
pub mod prelude {
    pub use super::{research_pack_faults, GameResearchPacks, ResearchPackDesign};
}

/// One authored research pack: the item a station's research spends and the
/// tier it serves. Every field is required.
#[derive(Clone, Debug, PartialEq, Eq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct ResearchPackDesign {
    /// The pack item; also the pack's id. An [`ItemCategoryType::Research`]
    /// item.
    pub item: ItemDesignId,
    /// The research tier the pack serves.
    pub tier: CraftTierType,
}

/// The merged research packs, by item. Inserted by the mod merge.
#[derive(Resource, Clone, Debug, Default, PartialEq, Eq)]
pub struct GameResearchPacks(BTreeMap<ItemDesignId, ResearchPackDesign>);

impl GameResearchPacks {
    /// The catalog of `packs`; a later pack for an item replaces an earlier
    /// one.
    pub fn new(packs: impl IntoIterator<Item = ResearchPackDesign>) -> Self {
        Self(
            packs
                .into_iter()
                .map(|pack| (pack.item.clone(), pack))
                .collect(),
        )
    }

    /// The pack design of `item`, if the item is a pack.
    pub fn get(&self, item: &ItemDesignId) -> Option<&ResearchPackDesign> {
        self.0.get(item)
    }

    /// Every pack, in item id order.
    pub fn iter(&self) -> impl Iterator<Item = &ResearchPackDesign> {
        self.0.values()
    }
}

/// Every fault of `pack` on its own against `items`, keyed in the message by
/// its item: an unknown item, and an item outside
/// [`ItemCategoryType::Research`].
pub fn research_pack_faults(pack: &ResearchPackDesign, items: &GameItems) -> Vec<String> {
    let item = &pack.item;
    match items.get(item) {
        None => vec![format!("the research pack '{item}' names no item")],
        Some(design) if design.category != ItemCategoryType::Research => vec![format!(
            "the research pack '{item}' names an item filed under {:?}; a research pack must \
             be a Research item",
            design.category
        )],
        Some(_) => Vec::new(),
    }
}
