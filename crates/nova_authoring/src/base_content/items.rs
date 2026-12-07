//! Built-in ITEM content: every item the base game's holds, trades, reloads,
//! repairs and mining use.
//!
//! An item is content like a section is content, so this file is a builder -
//! `content gen` serializes it into `assets/base/items/base.content.ron`. A
//! mod adds items under its own ids, and a mod that depends on another pack
//! may replace that pack's whole item.
//!
//! The ids of [`ItemRoleType`](nova_gameplay::prelude::ItemRoleType) are the
//! ones the game itself uses - weapons reload from them, repair spends one,
//! a supply job that asks for medkits reads as a rescue, mining yields
//! them, generated sector ship holds draw them - so the base game must
//! define each under its role's category. A dependent mod may replace one of them whole, with new mass and
//! prices, under the same category.
//! Prices are provisional values, not a balance decision; each bid is below
//! its ask, so buying and selling back loses credits. A PDC round prices by
//! the lot of 100: one round is worth less than a credit.
//!
//! The materials and parts below have no role: no system spends them by
//! id. A ship or a station refines ore into materials (`super::recipes`), a
//! ship assembles materials into parts, and section build recipes name the
//! parts, so a lost section is rebuilt from them and the recipe lint holds
//! each recipe above its strip value. A material's or a part's price is
//! derived from its recipe ([`derived_price`]), so a retune of an ore moves
//! every price above it.
//!
//! The repair kit is usable from the Inventory pane: it has a consumable
//! (`super::consumables`) and a ship recipe.
//!
//! The unmarked cores are the one contraband item: a lawful station's
//! market neither buys nor sells them (`nova_gameplay`'s `market_deals_in`).
//!
//! The three research packs are craft-only: no market buys or sells them and
//! no station stocks them. Each has a research pack design
//! (`super::research`) and a recipe.

use nova_gameplay::prelude::{
    ItemCategoryType, ItemDesign, ItemDesignId, ItemMarketType, ItemRoleType, RecipeDesign,
};

/// Iron ore refined on a ship or at a station: the base of frames, plates
/// and steel.
pub(crate) const IRON_PLATE: &str = "IronPlate";
/// Carbon ore refined on a ship or at a station.
pub(crate) const GRAPHITE: &str = "Graphite";
/// Water ice melted on a ship or at a station.
pub(crate) const WATER: &str = "Water";
/// Stone ore fired with water on a ship or at a station.
pub(crate) const CERAMIC: &str = "Ceramic";
/// Stone ore reduced with graphite on a ship or at a station.
pub(crate) const SILICON: &str = "Silicon";
/// Iron plate alloyed with graphite at a T2 station.
pub(crate) const STEEL: &str = "Steel";
/// Graphite spun at a T3 station.
pub(crate) const CARBON_FIBRE: &str = "CarbonFibre";
/// Structure: every large section spends some.
pub(crate) const FRAME: &str = "Frame";
/// Skin: nearly every section and the repair kit spend some.
pub(crate) const PANEL: &str = "Panel";
/// Moving parts: turrets, bays, ports, intakes, beams and torpedoes.
pub(crate) const MECHANISM: &str = "Mechanism";
/// Control electronics: controllers, bays, solar panels and torpedoes.
pub(crate) const CIRCUIT: &str = "Circuit";
/// Thrust chambers: thrusters and torpedoes.
pub(crate) const NOZZLE: &str = "Nozzle";
/// Energy store: mining beams and railguns.
pub(crate) const CAPACITOR: &str = "Capacitor";
/// The T2 mark: every second-tier section spends one.
pub(crate) const ARMOR_PLATE: &str = "ArmorPlate";
/// The T3 mark: every third-tier section spends some.
pub(crate) const COMPOSITE: &str = "Composite";
/// Flight cores with no registry marks: the base game's one contraband item.
pub(crate) const UNMARKED_CORES: &str = "UnmarkedCores";
/// The repair consumable (`super::consumables`).
pub(crate) const REPAIR_KIT: &str = "RepairKit";
/// The T1 research pack, crafted on any ship.
pub(crate) const RESEARCH_PACK: &str = "ResearchPack";
/// The T2 research pack, crafted at a T2 station.
pub(crate) const ADVANCED_RESEARCH_PACK: &str = "AdvancedResearchPack";
/// The T3 research pack, crafted at a T3 station.
pub(crate) const EXPERT_RESEARCH_PACK: &str = "ExpertResearchPack";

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
    use ItemCategoryType::{Ammo, Contraband, Food, Material, Parts, Raw, Repair, Research};
    let authored = |(id, name, about, category, mass_g, price_lot, ask_cr, bid_cr): (
        &str,
        &str,
        &str,
        ItemCategoryType,
        u32,
        u32,
        u32,
        u32,
    )| ItemDesign {
        id: ItemDesignId::from(id),
        name: name.to_string(),
        about: about.to_string(),
        category,
        mass_g,
        market: ItemMarketType::Traded {
            lot: price_lot,
            ask_cr,
            bid_cr,
        },
    };
    let mut catalog: Vec<ItemDesign> = [
        (
            ItemRoleType::HullPlate.id(),
            "Hull plate",
            "Structural plating. A Hull pane repair fits one at a time on a damaged section. Lost sections rebuild at a station or in the field from parts.",
            Repair,
            10_000,
            1,
            40,
            30,
        ),
        (
            ItemRoleType::PdcRound.id(),
            "PDC round",
            "Point-defense round. Kinetic and Pierce mounts reload from it.",
            Ammo,
            200,
            100,
            10,
            7,
        ),
        (
            ItemRoleType::RailSlug.id(),
            "Rail slug",
            "Railgun slug. Railgun mounts reload from it.",
            Ammo,
            20_000,
            1,
            40,
            30,
        ),
        (
            ItemRoleType::Torpedo.id(),
            "Torpedo",
            "Torpedo. Every torpedo bay reloads from it.",
            Ammo,
            150_000,
            1,
            400,
            300,
        ),
        (
            ItemRoleType::StoneOre.id(),
            "Stone ore",
            "Silicate rock, mined from rock asteroids.",
            Raw,
            10_000,
            1,
            4,
            3,
        ),
        (
            ItemRoleType::IronOre.id(),
            "Iron ore",
            "Metal-rich ore, mined from metal asteroids.",
            Raw,
            10_000,
            1,
            16,
            12,
        ),
        (
            ItemRoleType::WaterIce.id(),
            "Water ice",
            "Frozen volatiles, mined from ice asteroids.",
            Raw,
            10_000,
            1,
            12,
            9,
        ),
        (
            ItemRoleType::CarbonOre.id(),
            "Carbon ore",
            "Carbon-rich ore, mined from carbon asteroids.",
            Raw,
            10_000,
            1,
            8,
            6,
        ),
        (
            ItemRoleType::Rations.id(),
            "Rations",
            "Packed crew food. Traders buy and sell it.",
            Food,
            2_000,
            1,
            8,
            6,
        ),
        (
            ItemRoleType::SalvagedParts.id(),
            "Salvaged parts",
            "Reusable ship components. Traders buy and sell them.",
            Parts,
            25_000,
            1,
            120,
            90,
        ),
        (
            ItemRoleType::Medkit.id(),
            "Medkit",
            "Emergency medical supplies. A stranded crew that asks for them is a rescue: dock with its caller with the medkits aboard.",
            Repair,
            2_000,
            1,
            60,
            45,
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
        let (ask_cr, bid_cr) = derived_price(id, &catalog, &recipes);
        catalog.push(ItemDesign {
            id: ItemDesignId::from(id),
            name: name.to_string(),
            about: about.to_string(),
            category,
            mass_g,
            market: ItemMarketType::Traded {
                lot: 1,
                ask_cr,
                bid_cr,
            },
        });
    }
    catalog.extend(
        [
        (
            UNMARKED_CORES,
            "Unmarked cores",
            "Flight cores with the registry marks ground off. Lawful stations do not buy or sell them.",
            Contraband,
            10_000,
            1,
            300,
            240,
        ),
        (
            REPAIR_KIT,
            "Repair kit",
            "Patch foam and plate cut to size. Heals the most damaged sections over 10 s.",
            Repair,
            20_000,
            1,
            120,
            90,
        ),
        ]
        .into_iter()
        .map(authored),
    );
    catalog.extend(
        [
            (
                RESEARCH_PACK,
                "Research pack",
                "Plate, ceramic and silicon packed for a station's research. Crafted, never \
                 traded.",
                40_000,
            ),
            (
                ADVANCED_RESEARCH_PACK,
                "Advanced research pack",
                "Steel, circuit and panel packed for a station's research. Crafted at a T2 \
                 station, never traded.",
                70_000,
            ),
            (
                EXPERT_RESEARCH_PACK,
                "Expert research pack",
                "Composite, circuit and capacitor packed for a station's research. Crafted at a \
                 T3 station, never traded.",
                90_000,
            ),
        ]
        .into_iter()
        .map(|(id, name, about, mass_g)| ItemDesign {
            id: ItemDesignId::from(id),
            name: name.to_string(),
            about: about.to_string(),
            category: Research,
            mass_g,
            market: ItemMarketType::CraftOnly,
        }),
    );
    catalog
}

/// The `(ask, bid)` of the crafted item `id`, from the recipe that makes it
/// and the bids of its inputs in `priced`: the bid is 1.25 times the summed
/// bids of one batch's inputs per unit made, rounded down, and the ask 4/3 of
/// the bid, rounded up. Each craft step adds a quarter at bid, so crafting
/// one's own ore pays and buying inputs to craft and sell loses, and a
/// recipe's inputs at ask always cover its output at bid.
///
/// # Panics
///
/// When no recipe makes `id`, or an input is not yet in `priced` or is not
/// priced by the unit: a builder bug, since the catalog lists the crafted
/// items in tree order.
fn derived_price(id: &str, priced: &[ItemDesign], recipes: &[RecipeDesign]) -> (u32, u32) {
    let recipe = recipes
        .iter()
        .find(|recipe| recipe.output_item().as_str() == id)
        .unwrap_or_else(|| panic!("no base recipe makes '{id}'"));
    let inputs_bid: u32 = recipe
        .inputs
        .iter()
        .map(|(input, count)| {
            let design = priced
                .iter()
                .find(|design| design.id == *input)
                .unwrap_or_else(|| panic!("'{id}' takes '{input}', which is not priced before it"));
            let price = design.traded_price();
            assert_eq!(price.lot, 1, "'{input}' is not priced by the unit");
            price.bid_cr * count
        })
        .sum();
    let bid_cr = inputs_bid * 5 / (4 * recipe.output_count());
    ((bid_cr * 4).div_ceil(3), bid_cr)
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
            let row =
                |item: &ItemDesign| (item.name.clone(), item.category, item.mass_g, item.market);
            let mirrored = fixture
                .get(&design.id)
                .unwrap_or_else(|| panic!("test_items lacks '{}'", design.id));
            assert_eq!(row(mirrored), row(design), "'{}'", design.id);
        }
    }
}
