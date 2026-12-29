//! RESEARCH, STATIONS AND FLEET, and FACTIONS: what a pilot can own, and who
//! likes it.

use nova_training::prelude::{Lesson, LessonCategory};

use super::{drill, slide, still};
use crate::base_content::scenarios::practice::{
    PRACTICE_HIRE_ID, PRACTICE_ORDERS_ID, PRACTICE_OWNER_ID, PRACTICE_PEACE_ID,
    PRACTICE_PRODUCTION_ID, PRACTICE_REFURBISH_ID, PRACTICE_RESEARCH_ID,
};

pub(super) fn lessons() -> Vec<Lesson> {
    let mut lessons = research();
    lessons.extend(stations());
    lessons.extend(factions());
    lessons
}

fn research() -> Vec<Lesson> {
    vec![
        slide(
            "research_tree",
            LessonCategory::Research,
            10,
            "The big tree",
            still("research_tree", "the Research pane with its tree of nodes"),
            "Use research to unlock ship sections, crafting recipes, and bonuses.\n\n\
             **Locked** research requires other research first. If you queue locked research, \
             the game adds its prerequisites to the queue automatically.",
            "wiki/research#the-base-tree",
            &["Use research to unlock ship sections, crafting recipes, and bonuses."],
        ),
        slide(
            "research_packs",
            LessonCategory::Research,
            20,
            "Science needs snacks",
            still(
                "research_packs",
                "a research pack in Craft, with the plates and silicon it needs",
            ),
            "Research requires **research packs**. Station markets do not sell research packs, \
             so craft them from the **Craft** list in **Inventory**. Later research requires \
             advanced or expert research packs, whose recipes are unlocked through research.",
            "wiki/research#research-packs",
            &["To craft the basic research pack, you need iron plate, ceramic, and silicon."],
        ),
        drill(
            "research_run",
            LessonCategory::Research,
            30,
            "Your first research",
            still(
                "research_run",
                "Point Defence in the Research pane, half done",
            ),
            "Open the **Research** tab, select research marked **Ready**, and press \
             **Research** to start it.\n\n\
             Research runs automatically while you fly, trade, or fight. It uses the research \
             packs on your ships and stations one by one. If you run out of packs, research \
             pauses until you have more.",
            "wiki/research#the-research-queue",
            PRACTICE_RESEARCH_ID,
            &["Research runs automatically while you fly, trade, or fight."],
        ),
        slide(
            "research_queue",
            LessonCategory::Research,
            40,
            "What's next?",
            still(
                "research_queue",
                "three nodes in the research queue, one under the other",
            ),
            "The research queue has no size limit and runs from top to bottom. Use **First**, \
             **Up**, **Down**, and **Cancel** to manage queued research. Cancelled research \
             keeps its progress.",
            "wiki/research#the-research-queue",
            &["Add more research to the queue before starting a long flight."],
        ),
        slide(
            "research_repeat",
            LessonCategory::Research,
            50,
            "Again and again",
            still(
                "research_repeat",
                "a node with III+ in its name and its level",
            ),
            "Research marked **III+** has no final level and can be researched repeatedly. Each \
             level increases the bonus and adds 50% of the first-level pack cost.",
            "wiki/research#repeating-nodes",
            &["You can spend spare research packs on additional levels of infinite research."],
        ),
    ]
}

fn stations() -> Vec<Lesson> {
    vec![
        drill(
            "fleet_refurbish",
            LessonCategory::Stations,
            10,
            "A ship for free",
            still(
                "fleet_refurbish",
                "a working freighter next to a dead one of the same kind",
            ),
            "**Refurbish** a wreck. Dock with the wreck, open **Inventory**, and press \
             **Refurbish**. This uses parts from your cargo, and the ship becomes yours.",
            "wiki/interface#refurbishing-a-wreck",
            PRACTICE_REFURBISH_ID,
            &["To rename a ship you own, select it in Ships and click the pen beside its name."],
        ),
        slide(
            "fleet_switch",
            LessonCategory::Stations,
            20,
            "Changing seats",
            still(
                "fleet_switch",
                "an owned ship picked in Ships, with its Switch button",
            ),
            "Dock the two ships together, or dock both ships at the same station. Select the \
             other ship in **Ships** and press **Switch**.",
            "wiki/interface#ships",
            &["Each ship keeps its own cargo and credits, so transfer what you need before switching ships."],
        ),
        drill(
            "fleet_hire",
            LessonCategory::Stations,
            30,
            "Hiring a ship",
            still(
                "fleet_hire",
                "a ship for hire at the end of the Ships table",
            ),
            "**Hire** a ship. Dock at an allied faction's station and open **Ships**. Select a \
             ship marked **For hire** and press **Hire**. You pay credits each hour until you \
             press **Dismiss** or run out of credits.",
            "wiki/interface#ships",
            PRACTICE_HIRE_ID,
            &["You can only hire ships from allied factions."],
        ),
        drill(
            "fleet_orders",
            LessonCategory::Stations,
            40,
            "Stay! Come here!",
            still(
                "fleet_orders",
                "a hired ship in Ships with its Follow and Hold orders",
            ),
            "Select a ship in the **Ships** tab. Press **Follow** to have the ship fly with \
             you, or press **Hold** to keep it at its current position.",
            "wiki/interface#ships",
            PRACTICE_ORDERS_ID,
            &["Use Hold to leave a slow ship in a safe spot before flying into danger."],
        ),
        drill(
            "station_buy",
            LessonCategory::Stations,
            50,
            "Buying a station",
            still("station_buy", "a docked station in Stations with its price"),
            "To buy a station, dock at it, open **Stations**, and press **Buy station**. Buying \
             a station costs credits and includes its cargo and ships.",
            "wiki/interface#buying-a-station",
            PRACTICE_OWNER_ID,
            &["A faction sells its stations only to an Ally."],
        ),
        slide(
            "station_money",
            LessonCategory::Stations,
            60,
            "The station's wallet",
            still(
                "station_money",
                "the Credits block of an owned station with In and Out",
            ),
            "Each station has its own credits and uses them to pay its ships. Open \
             **Stations**, select your station, and enter an amount under **Credits**. Press \
             **In** to give credits to the station, or press **Out** to take credits from it. \
             You can do this from anywhere.",
            "wiki/interface#stations",
            &["If a station ship stops working, the station may be out of credits."],
        ),
        slide(
            "station_jobs",
            LessonCategory::Stations,
            70,
            "Ships that work for you",
            still("station_jobs", "a station's ship in Ships with its Job"),
            "Open **Ships** and select a ship that belongs to your station. Choose its job \
             under **Job**:\n\n\
             - **Mine**: Mines asteroids near the station and brings the ore back.\n\
             - **Trade**: Buys and sells items for the station at other stations.\n\
             - **Patrol**: Flies around the station and fights enemies.\n\
             - **Idle**: Waits at the station.\n\n\
             The ship repeats its job until you choose another one. Station ships cost credits \
             for their work, and the **Fee** column shows how much. An idle ship costs nothing.",
            "wiki/interface#ships",
            &["The ship repeats its job until you choose another one."],
        ),
        drill(
            "station_production",
            LessonCategory::Stations,
            80,
            "Putting a station to work",
            still(
                "station_production",
                "the Production pane with a slot of a station and what it can make",
            ),
            "Open the **Production** tab, select an empty slot, and choose a recipe. The \
             station repeats the recipe while it has enough materials. To change the recipe, \
             press **Stop** and choose another one.\n\n\
             It takes materials from the station's cargo, crafts an item, and puts the finished \
             item back into the station's cargo.",
            "wiki/interface#production",
            PRACTICE_PRODUCTION_ID,
            &["Production continues while you are far away from the station."],
        ),
        slide(
            "station_control",
            LessonCategory::Stations,
            90,
            "You are the station",
            still(
                "station_control",
                "a station under the player's control",
            ),
            "Dock at a station you own, open **Stations**, and press **Switch**. You can turn \
             the station, move it slowly with RCS, fire its turrets, and add sections to it. \
             Stations cannot mount main thrusters.",
            "wiki/interface#controlling-a-station",
            &["To leave the station, open Ships, select a docked ship, and press Switch."],
        ),
    ]
}

fn factions() -> Vec<Lesson> {
    vec![
        slide(
            "faction_sides",
            LessonCategory::Factions,
            10,
            "Who likes you?",
            still(
                "faction_sides",
                "the Factions pane with every civilization and its relation",
            ),
            "Open the **Factions** tab to see whether each faction is an **Ally**, **Neutral**, \
             or an **Enemy**.\n\n\
             - **Ally**: You can dock, trade, accept jobs, hire ships, and buy stations.\n\
             - **Neutral**: You can dock, trade, and accept jobs.\n\
             - **Enemy**: Stations refuse docking, and faction ships and stations attack you.",
            "wiki/interface#factions",
            &["Check faction relations before flying to a station to dock."],
        ),
        slide(
            "faction_enemies",
            LessonCategory::Factions,
            20,
            "Making enemies",
            still(
                "faction_enemies",
                "a station's guns turning on the player's ship",
            ),
            "If you hit an armed neutral ship several times, it fires back. If you continue \
             neutralizing ships from that faction, the entire faction becomes your enemy.\n\n\
             That faction's allies become less friendly to you, and its enemies become more \
             friendly to you.",
            "wiki/factions#retaliation",
            &["Check the team indicator above a ship before you fire."],
        ),
        drill(
            "faction_peace",
            LessonCategory::Factions,
            30,
            "Saying sorry",
            still(
                "faction_peace",
                "an Enemy in Factions with the price of a ceasefire",
            ),
            "Most enemy relations return to Neutral after some time if you avoid further \
             attacks. To make peace immediately, open **Factions** and pay credits for a \
             **Ceasefire**. You can pay for a ceasefire from anywhere, even during a pursuit.",
            "wiki/interface#factions",
            PRACTICE_PEACE_ID,
            &["You can pay for a ceasefire from anywhere, even during a pursuit."],
        ),
        slide(
            "faction_friends",
            LessonCategory::Factions,
            40,
            "Making friends",
            still(
                "faction_friends",
                "an Ally in Factions after three jobs handed in",
            ),
            "Hand in jobs at a faction's stations. Completing jobs for a neutral faction \
             improves your relation with them until they become your ally.",
            "wiki/interface#jobs",
            &["Hand in jobs for the same faction if you want to reach Ally status faster."],
        ),
        slide(
            "faction_rivals",
            LessonCategory::Factions,
            50,
            "They don't like each other",
            still(
                "faction_rivals",
                "two patrols of rival civilizations firing at each other",
            ),
            "Factions also have relations with each other. When ships from opposing factions \
             meet, they fight regardless of their relation to you.",
            "wiki/factions#rival-civilizations",
            &["Stay clear of the line of fire when ships from two factions fight."],
        ),
    ]
}
