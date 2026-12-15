//! Built-in ITEM content: every item the base game's holds, trades, reloads,
//! repairs and mining use.
//!
//! An item is content like a section is content, so this file is a builder -
//! `content gen` writes it as `.nova` into `assets/base/items/base.nova`. A
//! mod adds items under its own ids, and a mod that depends on another pack
//! may replace that pack's whole item.
//!
//! Base item IDs are authored here.
//!
//! A ship or a station refines ore into materials (`super::recipes`), a
//! ship assembles materials into parts, and section build recipes name the
//! parts, so a lost section is rebuilt from them and the recipe lint holds
//! each recipe above its strip value. A material's or a part's price is
//! derived from its recipe ([`derived_price`]), so a retune of an ore moves
//! every price above it.
//!
//! The repair kit is usable from the Inventory pane: it has a consumable
//! (`super::consumables`) and a recipe no node opens.
//!
//! The unmarked cores are the one contraband item: a lawful station's
//! market neither buys nor sells them (`nova_gameplay`'s `market_deals_in`).
//!
//! The three research packs are `craft_only`: no market buys or sells them,
//! no station stocks them, and `.nova` derives no price from their recipes.
//! Recipes make them.

pub(crate) const HULL_PLATE: &str = "base/HullPlate";
pub(crate) const PDC_ROUND: &str = "base/PdcRound";
pub(crate) const RAIL_SLUG: &str = "base/RailSlug";
pub(crate) const TORPEDO: &str = "base/Torpedo";
pub(crate) const STONE_ORE: &str = "base/StoneOre";
pub(crate) const IRON_ORE: &str = "base/IronOre";
pub(crate) const WATER_ICE: &str = "base/WaterIce";
pub(crate) const CARBON_ORE: &str = "base/CarbonOre";
pub(crate) const RATIONS: &str = "base/Rations";
pub(crate) const SALVAGED_PARTS: &str = "base/SalvagedParts";
pub(crate) const MEDKIT: &str = "base/Medkit";

use nova_gameplay::prelude::{ItemCategoryType, ItemDesign, ItemDesignId, RecipeDesign};

/// Iron ore refined on a ship or at a station: the base of frames, plates
/// and steel.
pub(crate) const IRON_PLATE: &str = "base/IronPlate";
/// Carbon ore refined on a ship or at a station.
pub(crate) const GRAPHITE: &str = "base/Graphite";
/// Water ice melted on a ship or at a station.
pub(crate) const WATER: &str = "base/Water";
/// Stone ore fired with water on a ship or at a station.
pub(crate) const CERAMIC: &str = "base/Ceramic";
/// Stone ore reduced with graphite on a ship or at a station.
pub(crate) const SILICON: &str = "base/Silicon";
/// Iron plate alloyed with graphite at a T2 station.
pub(crate) const STEEL: &str = "base/Steel";
/// Graphite spun at a T3 station.
pub(crate) const CARBON_FIBRE: &str = "base/CarbonFibre";
/// Structure: every large section spends some.
pub(crate) const FRAME: &str = "base/Frame";
/// Skin: nearly every section and the repair kit spend some.
pub(crate) const PANEL: &str = "base/Panel";
/// Moving parts: turrets, bays, ports, intakes, beams and torpedoes.
pub(crate) const MECHANISM: &str = "base/Mechanism";
/// Control electronics: controllers, bays, solar panels and torpedoes.
pub(crate) const CIRCUIT: &str = "base/Circuit";
/// Thrust chambers: thrusters and torpedoes.
pub(crate) const NOZZLE: &str = "base/Nozzle";
/// Energy store: mining beams and railguns.
pub(crate) const CAPACITOR: &str = "base/Capacitor";
/// The T2 mark: every second-tier section spends one.
pub(crate) const ARMOR_PLATE: &str = "base/ArmorPlate";
/// The T3 mark: every third-tier section spends some.
pub(crate) const COMPOSITE: &str = "base/Composite";
/// Flight cores with no registry marks: the base game's one contraband item.
pub(crate) const UNMARKED_CORES: &str = "base/UnmarkedCores";
/// The repair consumable (`super::consumables`).
pub(crate) const REPAIR_KIT: &str = "base/RepairKit";
/// The T1 research pack, crafted on any ship.
pub(crate) const RESEARCH_PACK: &str = "base/ResearchPack";
/// The T2 research pack, crafted at a T2 station.
pub(crate) const ADVANCED_RESEARCH_PACK: &str = "base/AdvancedResearchPack";
/// The T3 research pack, crafted at a T3 station.
pub(crate) const EXPERT_RESEARCH_PACK: &str = "base/ExpertResearchPack";

/// A material or a part with no role, as the catalog authors it: id, name,
/// about, category and mass in grams. Its price comes from its recipe
/// ([`derived_price`]).
type CraftedRow = (
    &'static str,
    &'static str,
    &'static str,
    ItemCategoryType,
    u32,
);

/// The base game's items, in the order the file carries them: the role
/// items, the materials and parts in tree order, the contraband, the repair
/// kit, then the research packs.
pub(crate) fn item_catalog() -> Vec<ItemDesign> {
    use ItemCategoryType::{Ammo, Contraband, Food, Material, Medical, Parts, Raw, Repair};
    let authored = |(id, name, about, category, mass_g, target_price_cr): (
        &str,
        &str,
        &str,
        ItemCategoryType,
        u32,
        u32,
    )| ItemDesign {
        id: ItemDesignId::from(id),
        name: name.to_string(),
        about: about.to_string(),
        category,
        mass_g,
        target_price_cr: Some(target_price_cr),
        craft_only: false,
    };
    let mut catalog: Vec<ItemDesign> = [
        (
            HULL_PLATE,
            "Hull plate",
            "Structural plating. A Hull pane repair fits one at a time on a damaged section. A lost section needs a station to rebuild it.",
            Repair,
            10_000, 28,
        ),
        (
            PDC_ROUND,
            "PDC round",
            "Point-defense round. Kinetic and Pierce mounts reload from it.",
            Ammo,
            200, 1,
        ),
        (
            RAIL_SLUG,
            "Rail slug",
            "Railgun slug. Railgun mounts reload from it.",
            Ammo,
            20_000, 35,
        ),
        (
            TORPEDO,
            "Torpedo",
            "Torpedo. Every torpedo bay reloads from it.",
            Ammo,
            150_000, 304,
        ),
        (
            STONE_ORE,
            "Stone ore",
            "Silicate rock, mined from rock asteroids.",
            Raw,
            10_000, 3,
        ),
        (
            IRON_ORE,
            "Iron ore",
            "Metal-rich ore, mined from metal asteroids.",
            Raw,
            10_000, 14,
        ),
        (
            WATER_ICE,
            "Water ice",
            "Frozen volatiles, mined from ice asteroids.",
            Raw,
            10_000, 10,
        ),
        (
            CARBON_ORE,
            "Carbon ore",
            "Carbon-rich ore, mined from carbon asteroids.",
            Raw,
            10_000, 7,
        ),
        (
            RATIONS,
            "Rations",
            "Packed crew food. Traders buy and sell it.",
            Food,
            2_000, 7,
        ),
        (
            SALVAGED_PARTS,
            "Salvaged parts",
            "Reusable ship components. Traders buy and sell them.",
            Parts,
            25_000, 105,
        ),
        (
            MEDKIT,
            "Medkit",
            "Emergency medical supplies. A stranded crew that asks for them is a rescue: dock with its caller with the medkits aboard.",
            Medical,
            2_000, 34,
        ),
    ]
    .into_iter()
    .map(authored)
    .collect();
    let crafted: [CraftedRow; 15] = [
        (
            IRON_PLATE,
            "Iron plate",
            "Rolled iron, refined from iron ore on your ship or at a station. Frames, panels, mechanisms and hull plates take it.",
            Material,
            16_000,
        ),
        (
            GRAPHITE,
            "Graphite",
            "Pure carbon, refined from carbon ore on your ship or at a station.",
            Material,
            16_000,
        ),
        (
            WATER,
            "Water",
            "Melted and filtered water ice, from your ship or a station.",
            Material,
            10_000,
        ),
        (
            CERAMIC,
            "Ceramic",
            "Stone ore fired with water on your ship or at a station. Panels, nozzles and capacitors take it.",
            Material,
            20_000,
        ),
        (
            SILICON,
            "Silicon",
            "Stone ore reduced with graphite on your ship or at a station. Circuits take it.",
            Material,
            12_000,
        ),
        (
            STEEL,
            "Steel",
            "Iron plate alloyed with graphite at a T2 station.",
            Material,
            40_000,
        ),
        (
            CARBON_FIBRE,
            "Carbon fibre",
            "Graphite spun into fibre at a T3 station.",
            Material,
            20_000,
        ),
        (
            FRAME,
            "Frame",
            "Structural members. Most sections take some.",
            Parts,
            30_000,
        ),
        (
            PANEL,
            "Panel",
            "Skin plating. Nearly every section and the repair kit take it.",
            Parts,
            30_000,
        ),
        (
            MECHANISM,
            "Mechanism",
            "Motors and gearing for turrets, bays, ports, intakes and beams.",
            Parts,
            40_000,
        ),
        (
            CIRCUIT,
            "Circuit",
            "Control electronics for controllers, bays and solar panels.",
            Parts,
            10_000,
        ),
        (
            NOZZLE,
            "Nozzle",
            "Thrust chamber and bell for thrusters and torpedoes.",
            Parts,
            50_000,
        ),
        (
            CAPACITOR,
            "Capacitor",
            "Energy store for mining beams and railguns.",
            Parts,
            40_000,
        ),
        (
            ARMOR_PLATE,
            "Armor plate",
            "Steel and ceramic plate from a T2 station. Every second-tier section takes one.",
            Parts,
            50_000,
        ),
        (
            COMPOSITE,
            "Composite",
            "Carbon fibre over steel from a T3 station. Every third-tier section takes some.",
            Parts,
            60_000,
        ),
    ];
    let recipes = super::recipes::recipe_catalog();
    for (id, name, about, category, mass_g) in crafted {
        let target_price_cr = derived_price(id, &catalog, &recipes);
        catalog.push(ItemDesign {
            id: ItemDesignId::from(id),
            name: name.to_string(),
            about: about.to_string(),
            category,
            mass_g,
            target_price_cr: Some(target_price_cr),
            craft_only: false,
        });
    }
    catalog.extend(
        [
        (
            UNMARKED_CORES,
            "Unmarked cores",
            "Flight cores with the registry marks ground off. Lawful stations do not buy or sell them.",
            Contraband,
            10_000, 270,
        ),
        (
            REPAIR_KIT,
            "Repair kit",
            "Patch foam and plate cut to size. Heals the most damaged sections over 10 s.",
            Repair,
            20_000, 100,
        ),
        ]
        .into_iter()
        .map(authored),
    );
    catalog.extend(
        [
            (RESEARCH_PACK, "Research pack", "Basic research pack", 1_000),
            (
                ADVANCED_RESEARCH_PACK,
                "Advanced research pack",
                "Advanced research pack",
                1_000,
            ),
            (
                EXPERT_RESEARCH_PACK,
                "Expert research pack",
                "Expert research pack",
                1_000,
            ),
        ]
        .into_iter()
        .map(|(id, name, about, mass_g)| ItemDesign {
            id: ItemDesignId::from(id),
            name: name.to_string(),
            about: about.to_string(),
            category: Material,
            mass_g,
            target_price_cr: None,
            craft_only: true,
        }),
    );
    catalog
}

/// The per-unit anchor from the anchors of the inputs in recipe order.
fn derived_price(id: &str, priced: &[ItemDesign], recipes: &[RecipeDesign]) -> u32 {
    let recipe = recipes
        .iter()
        .find(|recipe| {
            recipe
                .item_output()
                .is_some_and(|(item, _)| item.as_str() == id)
        })
        .unwrap_or_else(|| panic!("no base recipe makes '{id}'"));
    let input_cr: u32 = recipe
        .inputs
        .iter()
        .map(|(input, count)| {
            let anchor = priced
                .iter()
                .find(|design| design.id == *input)
                .and_then(ItemDesign::anchor_cr)
                .unwrap_or_else(|| panic!("'{id}' takes '{input}', which is not priced before it"));
            anchor * count
        })
        .sum();
    input_cr / recipe.output_count()
}

#[cfg(test)]
mod tests {
    use nova_gameplay::test_support::test_items;

    use super::*;

    /// The gameplay test fixture restates the base rows, so a retune in this
    /// builder that leaves the fixture behind fails here instead of leaving
    /// every price and mass test green on old numbers.
    #[test]
    fn the_test_item_fixture_matches_the_base_catalog() {
        let fixture = test_items();
        let catalog = item_catalog();
        assert_eq!(fixture.iter().count(), catalog.len());
        for design in &catalog {
            let row = |item: &ItemDesign| {
                (
                    item.name.clone(),
                    item.category,
                    item.mass_g,
                    item.target_price_cr,
                )
            };
            let mirrored = fixture
                .get(&design.id)
                .unwrap_or_else(|| panic!("test_items lacks '{}'", design.id));
            assert_eq!(row(mirrored), row(design), "'{}'", design.id);
        }
    }
}
