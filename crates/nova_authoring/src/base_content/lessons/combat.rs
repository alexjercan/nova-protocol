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
            "Every other ship has a team indicator above it. **Green** marks allies, **red** \
             marks enemies, and **grey** marks neutral ships.",
            "wiki/hud#allegiance-markers",
            &["Green marks allies, red marks enemies, and grey marks neutral ships."],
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
            "Hold {key:combat_stance} to enter **combat mode**. Your turrets turn to aim where \
             you are looking. Release {key:combat_stance} to leave combat mode.",
            "wiki/targeting-radar#stances-and-slots",
            &["Enter combat mode to aim your turrets where you are looking."],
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
            "The color of the target lock shows what it is for. Outside combat mode, you get a \
             **white** lock. The autopilot uses it, and your weapons will not target it. In \
             combat mode, you get a **red** lock, and your weapons will target it.",
            "wiki/hud#locks-and-reticles",
            &["The color of the target lock shows what it is for."],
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
            "Hold {key:combat_stance} to enter **combat mode**, then hold {key:fire} to fire.\n\n\
             A PDC round flies at 1,000 m/s for 2 s and reaches 2 km.",
            "wiki/combat-weapons",
            PRACTICE_FIRE_ID,
            &["A PDC round flies at 1,000 m/s for 2 s and reaches 2 km."],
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
            "Enter combat mode, center the enemy ship on the screen, and hold {key:radar_hold} \
             until the **red target lock** completes. When you lock an enemy ship, your turrets \
             aim at that ship and lead their shots.\n\n\
             Tap {key:radar_hold} to clear a lock.",
            "wiki/sections/turret#aiming-with-lead",
            PRACTICE_LOCK_ID,
            &["When you lock an enemy ship, your turrets aim at that ship and lead their shots."],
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
            "Larger ships have a bigger radar signature, so you can lock them from farther \
             away. It takes longer to lock a target that is far away.\n\n\
             Your radar needs a clear line of sight to the target. You lose the lock if an \
             asteroid or a planet gets between you and the target, or if you move too far away.",
            "wiki/targeting-radar#lock-ranges",
            PRACTICE_RADAR_ID,
            &["Fly closer if your radar cannot lock a target."],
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
            "Your shots can also hit allies and neutral ships. If you hit one, it can become \
             hostile.",
            "wiki/factions#retaliation",
            PRACTICE_NEUTRAL_ID,
            &["Make sure there are no allies or neutral ships in the way before you shoot."],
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
            "Your own hull can block a turret's line of fire. Leave combat mode, then roll your \
             ship so the turret has a clear line of sight to the target.",
            "wiki/sections/turret#what-it-can-bear-on",
            PRACTICE_TURRETS_ID,
            &["Turrets can only turn so far, and they cannot rotate through your ship."],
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
            "Release the fire button to let your turrets reload automatically from ammunition \
             in your **Inventory**. The HUD shows how much ammunition your turrets have left.",
            "wiki/combat-weapons#magazines",
            PRACTICE_RELOAD_ID,
            &["Buy ammunition before combat because turrets require ammunition in your cargo to reload."],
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
            "Enemy gunships typically close to about 1 km to fight inside turret range. Lead \
             moving targets and fire in bursts up to 2 km.",
            "wiki/combat-weapons",
            PRACTICE_DUEL_ID,
            &["Lead moving targets and fire in bursts up to 2 km."],
        ),
    ]
}
