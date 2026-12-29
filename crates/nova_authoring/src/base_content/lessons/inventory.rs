//! INVENTORY, CRAFTING AND TRADING: what is aboard, how it gets there, what it
//! is worth, and what it can be made into.

use nova_training::prelude::{Lesson, LessonCategory};

use super::{drill, slide, still};
use crate::base_content::scenarios::practice::{
    PRACTICE_CRAFT_ID, PRACTICE_JETTISON_ID, PRACTICE_LOOT_ID, PRACTICE_MARKET_ID,
    PRACTICE_STRIP_ID,
};

pub(super) fn lessons() -> Vec<Lesson> {
    vec![
        slide(
            "cargo_look",
            LessonCategory::Inventory,
            10,
            "What's on board?",
            still("cargo_look", "the Inventory pane with the player's cargo"),
            "Open the **Inventory** tab. Use the buttons at the top to filter items by \
             type.\n\n\
             Every item adds its weight to your ship, so a ship with a full hold accelerates a \
             little more slowly.",
            "wiki/interface#the-inventory",
            &["Every item adds its weight to your ship."],
        ),
        drill(
            "cargo_jettison",
            LessonCategory::Inventory,
            20,
            "Throwing things out",
            still(
                "cargo_jettison",
                "forty stone ore picked in Inventory, ready to jettison",
            ),
            "To discard an item, select it and press **Jettison**. Your ship releases the item \
             through the cargo intake.",
            "wiki/interface#jettison-and-pickup",
            PRACTICE_JETTISON_ID,
            &["Check your ammo count before using Jettison."],
        ),
        drill(
            "cargo_loot",
            LessonCategory::Inventory,
            30,
            "Looting a wreck",
            still(
                "cargo_loot",
                "the cargo of a wreck next to the player's own",
            ),
            "Dock with the wreck and open **Inventory**. **Take** moves one item to your cargo. \
             **Take all** moves every item that fits.",
            "wiki/interface#take-and-give",
            PRACTICE_LOOT_ID,
            &["Take all moves every item that fits."],
        ),
        drill(
            "cargo_strip",
            LessonCategory::Inventory,
            40,
            "Taking a wreck apart",
            still(
                "cargo_strip",
                "a freighter docked with a wreck that is about to be stripped",
            ),
            "**Strip** removes the wreck's sections one by one and places salvaged parts into \
             your cargo. Stay docked while **Strip** runs.",
            "wiki/interface#stripping-a-wreck",
            PRACTICE_STRIP_ID,
            &["Make sure you have enough space before using Strip because salvage stops when your cargo is full."],
        ),
        drill(
            "cargo_market",
            LessonCategory::Inventory,
            50,
            "Buying and selling",
            still(
                "cargo_market",
                "a station's cargo with its prices, next to the player's",
            ),
            "Dock at a trading station or ship and open **Inventory**. Select an item in your \
             cargo and press **Sell**, or select an item in their inventory and press **Buy**.",
            "wiki/interface#buy-and-sell",
            PRACTICE_MARKET_ID,
            &["Dock at a trading station or ship and open Inventory."],
        ),
        slide(
            "cargo_prices",
            LessonCategory::Inventory,
            60,
            "What's a good price?",
            still(
                "cargo_prices",
                "the price of an item with its change in percent",
            ),
            "The percentage beside a price compares it with the item's base price. Stations pay \
             more for items they have in short supply.",
            "wiki/interface#buy-and-sell",
            &["Stations pay more for items they have in short supply."],
        ),
        slide(
            "cargo_storage",
            LessonCategory::Inventory,
            70,
            "Leave it here",
            still(
                "cargo_storage",
                "SHOP Storage picked as the other side of the Inventory pane",
            ),
            "Dock at a station and open **Inventory**. Select **Storage** at the top of the \
             station side. Use **Give** to store items and **Take** to retrieve them. Station \
             storage is free.",
            "wiki/interface#storage-and-your-ships",
            &["Stored items remain at that station until you return to retrieve them."],
        ),
        drill(
            "cargo_craft",
            LessonCategory::Inventory,
            80,
            "Making things",
            still(
                "cargo_craft",
                "a medkit picked in the Craft list, ready to be made",
            ),
            "Select a recipe in the **Craft** list in **Inventory** to start crafting. You can \
             craft while docked or in flight.\n\n\
             You craft materials from ore, craft parts from materials, and use parts to craft \
             ammunition, repair kits, and ship sections.",
            "wiki/interface#crafting",
            PRACTICE_CRAFT_ID,
            &["You can craft while docked or in flight."],
        ),
        slide(
            "cargo_plan",
            LessonCategory::Inventory,
            90,
            "What does it need?",
            still(
                "cargo_plan",
                "a recipe with yellow numbers and its crafting plan",
            ),
            "A **red** ingredient count means you do not have enough of that item. A **yellow** \
             count means your ship can craft the ingredient or buy it.",
            "wiki/interface#crafting",
            &["Crafting automatically queues any required intermediate materials and parts."],
        ),
        slide(
            "cargo_ammo",
            LessonCategory::Inventory,
            100,
            "Pack enough bullets",
            still(
                "cargo_ammo",
                "PDC rounds and torpedoes under the Ammo filter",
            ),
            "Your turrets reload from ammunition in your cargo. Buy ammunition before combat \
             because turrets require ammunition in your cargo to reload.",
            "wiki/sections/turret",
            &["Your turrets reload from ammunition in your cargo."],
        ),
        slide(
            "cargo_contraband",
            LessonCategory::Inventory,
            110,
            "Nobody saw this",
            still(
                "cargo_contraband",
                "Unmarked cores under the Contraband filter",
            ),
            "**Contraband** is illegal cargo. Lawful stations do not buy or sell contraband, \
             but other stations trade it.",
            "wiki/interface#buy-and-sell",
            &["Lawful stations do not buy or sell contraband, but other stations trade it."],
        ),
    ]
}
