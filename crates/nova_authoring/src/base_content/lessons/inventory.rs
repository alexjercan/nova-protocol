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
            "Inventory shows everything you carry. Lost something in there? The buttons on top \
             show one kind at a time, like ammo or food. And watch the weight, a full ship flies \
             like a brick.",
            "wiki/interface#the-inventory",
            &["Everything you carry has a weight."],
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
            "Too much junk? Click it in Inventory, choose how much, and press Jettison. When you \
             close the screen, it leaves through your cargo door. Changed your mind? You can pick \
             it up again.",
            "wiki/interface#jettison-and-pickup",
            PRACTICE_JETTISON_ID,
            &["What you jettison leaves when you close the interface."],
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
            "Dead ships don't need their cargo. Dock with one, open Inventory, and you see its \
             stuff next to yours. Take what you like, or Take all.",
            "wiki/interface#take-and-give",
            PRACTICE_LOOT_ID,
            &["Dock with a wreck to take its cargo."],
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
            "Even an empty wreck is made of parts. Press Strip and your crew takes it apart, one \
             piece after the other. Bring some time, and stay docked.",
            "wiki/interface#stripping-a-wreck",
            PRACTICE_STRIP_ID,
            &["Strip turns a wreck into parts. Stay docked while it runs."],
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
            "Docked at a station? Then your cargo gets a Sell button, and theirs a Buy button. \
             That's the whole secret.",
            "wiki/interface#buy-and-sell",
            PRACTICE_MARKET_ID,
            &["Dock with a station to buy and sell."],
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
            "Look at the percent next to a price. A station with too much of something sells it \
             cheap. One that has almost none pays you extra. Buy here, sell there, and smile.",
            "wiki/interface#buy-and-sell",
            &["Stations pay more for what they are short of."],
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
            "Don't want to carry it all around? Stations with people can keep your things for \
             free. Pick SHOP Storage at the top of their side, then Give and Take. It's all still \
             there when you come back.",
            "wiki/interface#storage-and-your-ships",
            &["A station's Storage keeps your things for free."],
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
            "Can't buy it? Make it. Craft is in Inventory, it works anywhere, and your ship keeps \
             working on it while you fly.",
            "wiki/interface#crafting",
            PRACTICE_CRAFT_ID,
            &["You can craft in flight, far from any station."],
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
            "A red number means you don't have enough. Yellow means you don't, but it's no \
             problem: the ship makes that part first, or buys it from the station you're docked \
             with.",
            "wiki/interface#crafting",
            &["In a recipe, red is what is missing."],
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
            "Guns load themselves from your cargo, so ammo is cargo too. No rounds in there, no \
             more shooting. Buy some or craft some, and do it before the fight, not after.",
            "wiki/sections/turret",
            &["Your guns reload from your cargo."],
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
            "Some goods have no papers, like unmarked cores. Honest stations won't buy those. \
             Others don't ask questions and pay very well. I'm not telling you to do it. I'm just \
             saying.",
            "wiki/interface#buy-and-sell",
            &["Lawful stations don't buy contraband."],
        ),
    ]
}
