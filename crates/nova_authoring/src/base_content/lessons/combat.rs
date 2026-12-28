//! COMBAT: who to shoot, how to lock, and a first fight.

use nova_training::prelude::{Lesson, LessonCategory};

use super::{drill, looping, slide, still};
use crate::base_content::scenarios::practice::{
    PRACTICE_DUEL_ID, PRACTICE_FIRE_ID, PRACTICE_LOCK_ID, PRACTICE_NEUTRAL_ID, PRACTICE_RADAR_ID,
    PRACTICE_RELOAD_ID, PRACTICE_TURRETS_ID,
};

pub(super) fn lessons() -> Vec<Lesson> {
    vec![
        slide(
            "combat_markers",
            LessonCategory::Combat,
            10,
            "Who is who",
            still(
                "combat_markers",
                "a freighter with a grey triangle next to a drone with a red one",
            ),
            "Every ship has a small triangle above it. Green is a friend, red is an enemy, and \
             grey just wants to be left alone. Your own ship has none, you know who you are.",
            "wiki/hud#allegiance-markers",
            &["Green is a friend, red is an enemy, grey wants to be left alone."],
        ),
        slide(
            "combat_weapons",
            LessonCategory::Combat,
            20,
            "Weapons up, weapons down",
            still(
                "combat_weapons",
                "the turrets of a ship standing out, ready to fire",
            ),
            "Your guns sleep until you raise them. Hold {key:combat_stance} and they come out and \
             follow your {look}. Let go and they rest again. With weapons down you fly, with \
             weapons up you fight.",
            "wiki/targeting-radar#stances-and-slots",
            &["Guns sleep until you raise your weapons."],
        ),
        slide(
            "combat_locks",
            LessonCategory::Combat,
            30,
            "White lock, red lock",
            still(
                "combat_locks",
                "a red bracket around an enemy ship, with its picture in the corner",
            ),
            "There are two locks. With weapons down, {key:radar_hold} gives you a white one: \
             that's for flying, like GOTO and docking. With weapons up you get a red one, and \
             that's for shooting.",
            "wiki/hud#locks-and-reticles",
            &["A white lock is for flying, a red lock is for shooting."],
        ),
        drill(
            "combat_fire",
            LessonCategory::Combat,
            40,
            "First shots",
            looping(
                "combat_fire",
                "two streams of bullets that break a plate into pieces",
            ),
            "Hold {key:combat_stance}, put a target in the middle of your screen and hold {key:fire}. The \
             guns turn on their own, so you don't have to turn the ship. Bullets fly 2 kilometers \
             and then they're gone.",
            "wiki/combat-weapons",
            PRACTICE_FIRE_ID,
            &["Bullets fly 2 kilometers, then they're gone."],
        ),
        drill(
            "combat_lock",
            LessonCategory::Combat,
            50,
            "Lock and shoot",
            looping(
                "combat_lock",
                "a ship under a red lock with bullets that meet it on its way",
            ),
            "Weapons up, point at an enemy and hold {key:radar_hold} until the red lock closes. \
             Now your guns aim ahead of the target, so they hit even when it moves. Tap \
             {key:radar_hold} to let go.",
            "wiki/sections/turret#aiming-with-lead",
            PRACTICE_LOCK_ID,
            &["With a red lock, your guns aim ahead of a moving target."],
        ),
        drill(
            "combat_radar",
            LessonCategory::Combat,
            60,
            "Big and small",
            looping(
                "combat_radar",
                "a radar lock that closes on a warship far away",
            ),
            "Big ships are loud on radar, so you can lock them from very far. Small ones are \
             quiet. If the lock doesn't come, get closer and try again. Rocks block it too.",
            "wiki/targeting-radar#lock-ranges",
            PRACTICE_RADAR_ID,
            &["No lock on a small ship? Get closer."],
        ),
        drill(
            "combat_neutral",
            LessonCategory::Combat,
            70,
            "Watch your fire",
            still(
                "combat_neutral",
                "a freighter with a grey triangle between two red ones",
            ),
            "Bullets don't care about triangles, they hit whatever is in the way. Shoot a neutral \
             ship and it stops being neutral. The good news: you can't hit yourself.",
            "wiki/factions#retaliation",
            PRACTICE_NEUTRAL_ID,
            &["Shoot a neutral ship and it won't stay neutral."],
        ),
        drill(
            "combat_turrets",
            LessonCategory::Combat,
            80,
            "Blind spots",
            looping(
                "combat_turrets",
                "a hauler that rolls over so that the gun on its back can see a \
                                   target",
            ),
            "A gun turns all the way around, but it can't shoot through the floor it stands on. \
             If a target is on the wrong side, roll the ship and show it to the gun.",
            "wiki/sections/turret#what-it-can-bear-on",
            PRACTICE_TURRETS_ID,
            &["A gun can't see through the floor it stands on. Roll the ship."],
        ),
        drill(
            "combat_reload",
            LessonCategory::Combat,
            90,
            "Reloading",
            looping(
                "combat_reload",
                "the ring beside a gun that empties and fills again",
            ),
            "The ring next to a gun shows how many shots are left. Stop shooting for a moment and \
             it reloads from your inventory. No ammo in the inventory means no reload, so buy \
             some before you go.",
            "wiki/combat-weapons#magazines",
            PRACTICE_RELOAD_ID,
            &["Guns reload when you stop shooting, as long as you carry ammo."],
        ),
        drill(
            "combat_duel",
            LessonCategory::Combat,
            100,
            "Your first fight",
            looping(
                "combat_duel",
                "two ships that shoot at each other",
            ),
            "Time to put it all together: lock, shoot, reload, and keep moving. A ship that \
             stands still is easy to hit, and that goes for both of you.",
            "wiki/combat-weapons",
            PRACTICE_DUEL_ID,
            &["Keep moving in a fight. A ship that stands still is easy to hit."],
        ),
    ]
}
