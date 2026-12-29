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
            "Turrets have the shortest range. The railgun has a longer range than turrets, and \
             torpedoes have the longest range.",
            "wiki/combat-weapons#three-reaches",
            &["Use the railgun or torpedoes before enemy ships reach turret range."],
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
            "Enemy ships approach to about 1 km, then kite and fire. Enemy ships stop pursuing \
             after some time without a clear line of sight.",
            "wiki/combat-weapons#how-enemy-ships-use-the-reaches",
            &["Enemy ships approach to about 1 km, then kite and fire."],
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
            "There are two types of rounds. **Kinetic** rounds are amber and stop at the first \
             section they cannot destroy. **Pierce** rounds are blue and pass through the ship, \
             damaging each section in their path.",
            "wiki/combat-weapons#damage-types",
            PRACTICE_DAMAGE_ID,
            &["Kinetic rounds are amber and Pierce rounds are blue."],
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
            "Get a red target lock on the enemy ship. Use the scroll wheel in combat mode to \
             select a ship section. You can also use {key:component_prev} or {key:component_next}. \
             Your turrets aim at the selected section.",
            "wiki/targeting-radar#per-section-fine-lock",
            PRACTICE_PARTS_ID,
            &["Target weapon sections first if you want to stop an enemy ship from firing."],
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
            "Fly behind an asteroid to block incoming bullets and break the enemy's target \
             lock.",
            "wiki/combat-weapons#cover-line-of-fire",
            PRACTICE_COVER_ID,
            &["Incoming fire can damage an asteroid, so do not rely on the same cover for too long."],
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
            "Get a red target lock and hold {key:torpedo} until the torpedo launches. The \
             torpedo guides itself to the target. Leave enough distance for the torpedo to arm, \
             or it will not explode on impact.",
            "wiki/sections/torpedo-bay",
            PRACTICE_TORPEDO_ID,
            &["Leave enough distance for the torpedo to arm, or it will not explode on impact."],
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
            "A **Lance** torpedo flies straight and fast. A **Serpent** torpedo changes \
             direction in flight to evade countermeasures.",
            "wiki/sections/torpedo-bay#the-two-run-ins",
            PRACTICE_WARHEADS_ID,
            &["Launch several torpedoes at the same time to overwhelm enemy defenses."],
        ),
        drill(
            "combat_hands_off",
            LessonCategory::AdvancedCombat,
            80,
            "Point defense",
            looping(
                "combat_hands_off",
                "turrets that shoot down torpedoes on their own",
            ),
            "The main way to stop torpedoes is **point defense**. Leave combat mode and clear \
             your red target lock so that your turrets are idle. They then fire at incoming \
             enemy torpedoes automatically.\n\n\
             You can also stop torpedoes yourself:\n\n\
             - **Shoot them down**: Enter combat mode, get a red target lock on an incoming \
             torpedo, and fire your turrets at it.\n\
             - **Fire a torpedo at them**: Get a red target lock on an incoming torpedo and \
             launch your own. The explosion can destroy several torpedoes that fly close \
             together, but it costs you a torpedo.",
            "wiki/combat-weapons#your-own-battery",
            PRACTICE_HANDS_OFF_ID,
            &["Point defense uses the ammunition of your turrets."],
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
            "The railgun is fixed and cannot turn, so point your ship at the target first. Then \
             enter combat mode, press {key:railgun}, and hold still while the railgun charges. \
             The line shows the shot path.",
            "wiki/sections/railgun#the-hull-is-the-aim",
            PRACTICE_RAILGUN_ID,
            &["The railgun is fixed and cannot turn, so point your ship at the target first."],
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
            "A ship is **neutralized** when it has no working weapon and no working thruster. \
             An armed ship that loses all of its weapons flees until you also destroy its \
             thrusters. A neutralized ship stops fighting, and you can dock with it to collect \
             its cargo. If you keep firing after it is neutralized, the ship breaks apart and \
             you lose most of its cargo.",
            "wiki/ships#taking-a-ship-apart",
            PRACTICE_COLLAPSE_ID,
            &["Stop firing when a ship is neutralized if you want to salvage its cargo."],
        ),
    ]
}
