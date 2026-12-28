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
            "Every box in Research is something you can learn: new parts, new recipes, or a small \
             bonus. A box needs the boxes before it. Click one that is too far away and Research \
             adds the missing ones too.",
            "wiki/research#the-base-tree",
            &["Research opens new parts and recipes."],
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
            "Research eats research packs. No shop sells them, so you make them in Craft: one \
             iron plate, one ceramic, one silicon. The big stuff wants better packs, and you \
             learn those later.",
            "wiki/research#research-packs",
            &["No shop sells research packs. Craft them."],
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
            "Pick a box, press Research, done. The packs come out of your ships and stations one \
             by one while you fly, trade or fight. No packs left? Then it just waits for you.",
            "wiki/research#the-research-queue",
            PRACTICE_RESEARCH_ID,
            &["Research runs while you fly."],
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
            "You can line up as much research as you want. It does one thing at a time, from the \
             top. Changed your mind? First, Up, Down and Cancel are right there.",
            "wiki/research#the-research-queue",
            &["Line up as much research as you want."],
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
            "A name with III+ never ends. You can research it again and again, and the bonus gets \
             better each time. The price too, sorry.",
            "wiki/research#repeating-nodes",
            &["III+ research can be done again and again."],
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
            "Dead ships don't have to stay dead. Dock with a wreck and press Refurbish in \
             Inventory. It takes frames, panels, mechanisms and nozzles from your cargo, and \
             then the ship is yours.",
            "wiki/interface#refurbishing-a-wreck",
            PRACTICE_REFURBISH_ID,
            &["Refurbish a wreck and the ship is yours."],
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
            "You have two ships? Dock them together, pick the other one in Ships and press \
             Switch. Now you fly that one, and the old one follows you.",
            "wiki/interface#ships",
            &["Switch works when your ships are docked together."],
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
            "Stations that like you rent out their ships. Dock, open Ships and hire one. You pay \
             for each hour, until you send it home or run out of money.",
            "wiki/interface#ships",
            PRACTICE_HIRE_ID,
            &["Friendly stations have ships for hire."],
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
            "A ship in your fleet knows two orders. Follow keeps it next to you. Hold makes it \
             wait where it is, for example when you go somewhere ugly.",
            "wiki/interface#ships",
            PRACTICE_ORDERS_ID,
            &["Hold makes your fleet wait. Follow calls it back."],
        ),
        drill(
            "station_buy",
            LessonCategory::Stations,
            50,
            "Buying a station",
            still("station_buy", "a docked station in Stations with its price"),
            "Yes, you can buy a whole station. Dock, open Stations, press Buy station. It costs \
             millions, but you get everything inside, its ships too.",
            "wiki/interface#buying-a-station",
            PRACTICE_OWNER_ID,
            &["You can buy a station when you're docked with it."],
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
            "A station has its own money, and it pays its own people. In puts some of yours in, \
             Out takes some back. You can do it from anywhere, but an empty wallet means nobody \
             works.",
            "wiki/interface#stations",
            &["In and Out move money between you and your station."],
        ),
        slide(
            "station_jobs",
            LessonCategory::Stations,
            70,
            "Ships that work for you",
            still("station_jobs", "a station's ship in Ships with its Job"),
            "Your station's ships can earn their keep. Pick one in Ships and give it a job: Mine, \
             Trade or Patrol. What they bring home lands in the station.",
            "wiki/interface#ships",
            &["Give your station's ships a job in Ships."],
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
            "A station can make things, again and again, all by itself. Pick a slot in \
             Production, pick a recipe, and keep its cargo full.",
            "wiki/interface#production",
            PRACTICE_PRODUCTION_ID,
            &["A production slot repeats one recipe."],
        ),
        slide(
            "station_control",
            LessonCategory::Stations,
            90,
            "You are the station",
            still(
                "station_control",
                "a station under the player's control, with its guns",
            ),
            "Docked at your own station, press Switch in Stations. Now you ARE the station: you \
             can turn it, fire its guns and build new parts on it. It just doesn't have \
             thrusters. Obviously.",
            "wiki/interface#controlling-a-station",
            &["Switch lets you take over your own station."],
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
            "Every station belongs to somebody. Factions shows who, and what they think of you: \
             Ally, Neutral or Enemy. Allies do more for you. Enemies shoot at you.",
            "wiki/interface#factions",
            &["Factions shows who likes you."],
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
            "That one is easy: shoot at somebody. They get angry right away, and if you keep \
             doing it, their whole faction does. After about two hours they calm down again.",
            "wiki/factions#retaliation",
            &["Shoot at a ship and its whole faction can turn on you."],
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
            "Two hours is a long time. A ceasefire is faster: pick them in Factions, pay, and \
             they stop. It works from anywhere, even while they chase you.",
            "wiki/interface#factions",
            PRACTICE_PEACE_ID,
            &["A ceasefire works from anywhere."],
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
            "Friends take a bit more work. Do three jobs for the same faction and they like you \
             one step more. As an Ally you can hire their ships.",
            "wiki/interface#jobs",
            &["Three jobs for a faction make it like you more."],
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
            "Factions have their own friends and enemies. Two enemies shoot at each other when \
             they meet, and it's not your fault for once. Just don't fly in between.",
            "wiki/factions#rival-civilizations",
            &["Rival factions fight each other. Stay out of the middle."],
        ),
    ]
}
