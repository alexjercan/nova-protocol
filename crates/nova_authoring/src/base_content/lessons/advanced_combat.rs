//! ADVANCED COMBAT: reach, parts, cover, torpedoes, the railgun, and how a ship ends.

use nova_training::prelude::{Lesson, LessonCategory};

use super::{drill, looping, slide, still};
use crate::base_content::scenarios::practice::{
    PRACTICE_COLLAPSE_ID, PRACTICE_COVER_ID, PRACTICE_DAMAGE_ID, PRACTICE_HANDS_OFF_ID,
    PRACTICE_PARTS_ID, PRACTICE_RAILGUN_ID, PRACTICE_TORPEDO_ID, PRACTICE_WARHEADS_ID,
};

pub(super) fn lessons() -> Vec<Lesson> {
    vec![
        slide(
            "combat_reaches",
            LessonCategory::AdvancedCombat,
            10,
            "How far they reach",
            still(
                "combat_reaches",
                "a ship whose bullets stop halfway to the target, and whose torpedoes go all the way",
            ),
            "Three weapons, three distances. Guns reach 2 kilometers, the railgun 18, and a \
             torpedo about 30. Far also means slow: a torpedo needs half a minute for 10 \
             kilometers.",
            "wiki/combat-weapons#three-reaches",
            &["Guns reach 2 kilometers, the railgun 18, torpedoes about 30."],
        ),
        slide(
            "combat_enemies",
            LessonCategory::AdvancedCombat,
            20,
            "How an enemy fights",
            looping(
                "combat_enemies",
                "an enemy ship that comes close and circles its target",
            ),
            "An enemy comes at you until it's about a kilometer away, then it circles and shoots. \
             If it can't see you, it gives up and goes back to what it was doing.",
            "wiki/combat-weapons#how-enemy-ships-use-the-reaches",
            &["An enemy that can't see you gives up."],
        ),
        drill(
            "combat_damage",
            LessonCategory::AdvancedCombat,
            30,
            "Kinetic and Pierce",
            looping(
                "combat_damage",
                "amber bullets that stop at a plate and blue ones that go \
                                  through",
            ),
            "Kinetic bullets are amber and stop at the first thing they can't break. Pierce \
             bullets are blue, go through and hurt every part on the way. Same punch, different \
             path.",
            "wiki/combat-weapons#damage-types",
            PRACTICE_DAMAGE_ID,
            &["Amber bullets stop at the first part. Blue ones go through."],
        ),
        drill(
            "combat_parts",
            LessonCategory::AdvancedCombat,
            40,
            "Pick a part",
            looping(
                "combat_parts",
                "a short burst that takes the gun off a ship",
            ),
            "With a red lock, press {key:component_next} or turn the mouse wheel. The lock jumps \
             from part to part, and all your guns aim there. Take out the gun, the engine, or \
             whatever annoys you most.",
            "wiki/targeting-radar#per-section-fine-lock",
            PRACTICE_PARTS_ID,
            &["With a red lock, the mouse wheel picks the part you shoot at."],
        ),
        drill(
            "combat_cover",
            LessonCategory::AdvancedCombat,
            50,
            "Hide behind a rock",
            looping(
                "combat_cover",
                "a ship that crosses from rock to rock under fire",
            ),
            "Bullets don't go through rocks, and neither does radar. Put one between you and the \
             enemy: it loses its lock and stops shooting. Don't stay forever, rocks break too.",
            "wiki/combat-weapons#cover-line-of-fire",
            PRACTICE_COVER_ID,
            &["A rock stops bullets and breaks locks."],
        ),
        drill(
            "combat_torpedo",
            LessonCategory::AdvancedCombat,
            60,
            "Torpedoes",
            looping(
                "combat_torpedo",
                "a torpedo that leaves its tube and turns to its target",
            ),
            "Get a red lock, then hold {key:torpedo} until the tube opens and the torpedo leaves. \
             It finds its own way. Too close to the target and it won't explode, so keep half a \
             kilometer.",
            "wiki/sections/torpedo-bay",
            PRACTICE_TORPEDO_ID,
            &["A torpedo that hits too close to you does not explode."],
        ),
        drill(
            "combat_warheads",
            LessonCategory::AdvancedCombat,
            70,
            "Serpent and Lance",
            looping(
                "combat_warheads",
                "one torpedo that flies straight and one that weaves",
            ),
            "A Lance flies straight and fast. Great against ships that run, easy to shoot down. A \
             Serpent is slower but weaves around, so it gets past guns. Send a few at once.",
            "wiki/sections/torpedo-bay#the-two-run-ins",
            PRACTICE_WARHEADS_ID,
            &["Lance for ships that run, Serpent for ships that shoot."],
        ),
        drill(
            "combat_hands_off",
            LessonCategory::AdvancedCombat,
            80,
            "Hands off",
            looping(
                "combat_hands_off",
                "turrets that shoot down torpedoes on their own",
            ),
            "Torpedoes coming? Keep your weapons down. Your turrets shoot them down by \
             themselves, but only when you have no red lock and don't use the guns. Hard to \
             believe, but it works.",
            "wiki/combat-weapons#your-own-battery",
            PRACTICE_HANDS_OFF_ID,
            &["Weapons down and no red lock: your turrets shoot torpedoes by themselves."],
        ),
        drill(
            "combat_railgun",
            LessonCategory::AdvancedCombat,
            90,
            "Railgun",
            looping(
                "combat_railgun",
                "a long thin shot that goes through a ship",
            ),
            "The railgun can't turn, so point the whole ship at the target. Then raise your \
             weapons, press {key:railgun} and hold still while it charges. The thin line shows \
             where the shot goes, and the rings what breaks.",
            "wiki/sections/railgun#the-hull-is-the-aim",
            PRACTICE_RAILGUN_ID,
            &["You aim a railgun with the whole ship."],
        ),
        drill(
            "combat_collapse",
            LessonCategory::AdvancedCombat,
            100,
            "When a ship comes apart",
            looping(
                "combat_collapse",
                "a wreck that breaks into a cloud of plates",
            ),
            "A ship without working weapons and without working thrusters is neutralized: out of \
             the fight, and yours to loot. Keep shooting and the rest falls apart, and then \
             there's not much left to take.",
            "wiki/ships#taking-a-ship-apart",
            PRACTICE_COLLAPSE_ID,
            &["Want the loot? Stop shooting when the ship is neutralized."],
        ),
    ]
}
