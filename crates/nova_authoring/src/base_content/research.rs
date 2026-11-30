//! Built-in RESEARCH content: the base game's three tier packs.
//!
//! `content gen` serializes this builder into
//! `assets/base/research/base.content.ron`. Each pack is a craft-only
//! Research item (`super::items`) with a recipe (`super::recipes`); this
//! design names the research tier it serves.

use nova_gameplay::prelude::{CraftTierType, ItemDesignId, ResearchPackDesign};

use super::items::{ADVANCED_RESEARCH_PACK, EXPERT_RESEARCH_PACK, RESEARCH_PACK};

/// The base game's research packs, lowest tier first.
pub(crate) fn research_pack_catalog() -> Vec<ResearchPackDesign> {
    [
        (RESEARCH_PACK, CraftTierType::T1),
        (ADVANCED_RESEARCH_PACK, CraftTierType::T2),
        (EXPERT_RESEARCH_PACK, CraftTierType::T3),
    ]
    .into_iter()
    .map(|(item, tier)| ResearchPackDesign {
        item: ItemDesignId::from(item),
        tier,
    })
    .collect()
}
