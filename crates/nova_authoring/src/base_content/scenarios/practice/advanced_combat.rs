//! The practice levels of ADVANCED COMBAT: parts, cover, torpedoes, the railgun and the end of
//! a ship.

use nova_ship::prelude::*;

use super::*;
use crate::base_content::{
    items,
    scenarios::{
        marks::Mark,
        staging::{level::void, stage::*},
        tutorial::range::{trainer_at, TRAINER_GUN},
        HINT_RADAR, HINT_STOP,
    },
    sections::{
        torpedo_bay::LANCE_TORPEDO_SECTION_ID, BASIC_CONTROLLER_SECTION_ID,
        BASIC_THRUSTER_SECTION_ID, LIGHT_HULL_SECTION_ID, REINFORCED_HULL_SECTION_ID,
        TORPEDO_SECTION_ID,
    },
    ships::{self, *},
    BaseContentAssets,
};

/// Break a thin plate with Kinetic, then reach a core with Pierce.
pub(crate) const PRACTICE_DAMAGE_ID: &str = "base/practice_damage";
/// Shoot the gun off a hijacked ship and leave the ship whole.
pub(crate) const PRACTICE_PARTS_ID: &str = "base/practice_parts";
/// Cross the fire of a gun platform from rock to rock.
pub(crate) const PRACTICE_COVER_ID: &str = "base/practice_cover";
/// Back off from a wreck until a torpedo can arm, then launch.
pub(crate) const PRACTICE_TORPEDO_ID: &str = "base/practice_torpedo";
/// Lances for a ship that runs, Serpents for one that shoots back.
pub(crate) const PRACTICE_WARHEADS_ID: &str = "base/practice_warheads";
/// Six torpedoes are coming. Let your turrets do the work.
pub(crate) const PRACTICE_HANDS_OFF_ID: &str = "base/practice_hands_off";
/// Aim a railgun with the whole ship, then hit two targets with one slug.
pub(crate) const PRACTICE_RAILGUN_ID: &str = "base/practice_railgun";
/// Take an empty raider out of the fight, then shoot it to pieces.
pub(crate) const PRACTICE_COLLAPSE_ID: &str = "base/practice_collapse";

pub(super) fn levels(assets: &BaseContentAssets) -> Vec<Practice> {
    vec![
        damage(),
        parts(),
        cover(assets),
        torpedo(assets),
        warheads(assets),
        hands_off(),
        railgun(assets),
        collapse(assets),
    ]
}

/// "Kinetic and Pierce": one gun of each, on a hull built for the lesson.
fn damage() -> Practice {
    let mut stage = vec![
        Pilot::new(INTERCEPTOR_SHIP_ID, GUNNER)
            .key("pdc_port", guns())
            .patch(
                "pdc_starboard",
                SpaceshipSectionConfigPatch {
                    config: SectionConfigPatch {
                        kind: Some(SectionKindPatch::Turret(TurretSectionConfigPatch {
                            bullet_kind: Some(DamageType::Pierce),
                            ..Default::default()
                        })),
                        ..Default::default()
                    },
                    ..Default::default()
                },
            )
            .key("pdc_starboard", rail_key())
            .carry(items::PDC_ROUND, 4_000)
            .spawn(),
        target("thin_target", "Thin Plate", at(-160.0, 30.0, -620.0)).spawn(),
        casket(
            "deep_target",
            "Armoured Core",
            IVec3::new(3, 3, 5),
            at(170.0, -20.0, -640.0),
        )
        .spawn(),
        world(
            "damage_world",
            "Anvil",
            PlanetType::BarrenRock,
            13,
            1_600.0,
            100.0,
            at(-900.0, -2_600.0, -5_400.0),
        ),
    ];
    stage.extend(light("practice_damage", at(0.0, 0.0, -600.0), -20.0, NOON));

    Practice {
        id: PRACTICE_DAMAGE_ID,
        name: "Kinetic and Pierce",
        description: "Compare Kinetic and Pierce rounds on two targets.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Kinetic and Pierce lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_RADAR, HINT_AIM, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "deep_target",
                radius: 1_250.0,
                height: 125.0,
                from: -6.0,
                sweep: 12.0,
            },
            says: vec![
                "Welcome, Cadet. The left turret fires Kinetic rounds. The right turret fires \
                 Pierce rounds.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Break the thin plate with the Kinetic gun.")
                .say(
                    "Lock the Thin Plate and fire the Kinetic turret with {key:fire}. Kinetic \
                     rounds lose damage as they break through sections. A round stops if the \
                     section survives.",
                )
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .hint(HINT_FIRE)
                .at("thin_target", "THIN PLATE")
                .on(EventConfig::OnDefeated, [entity("thin_target")]),
            Step::new("Destroy the engine inside the block with the Pierce gun.")
                .say(
                    "Lock the Armoured Core and fire the Pierce turret with {key:railgun}. \
                     Pierce rounds can pass through several sections. Keep firing until you \
                     destroy the engine inside.",
                )
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .at("deep_target", "ARMORED CORE")
                .remember_outcome(EventConfig::OnDefeated, "deep_target"),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some("Good work, Cadet. Pierce rounds pass through armor to hit internal sections."),
        ),
    }
}

/// "Pick a part": a hijacked picket whose crew is still on board.
fn parts() -> Practice {
    const EARLY_NEUTRALIZED: &str = "early_neutralized";
    const PICKET_DESTROYED: &str = "picket_destroyed";
    let mut stage = vec![
        set_number(EARLY_NEUTRALIZED, 0.0),
        set_number(PICKET_DESTROYED, 0.0),
        Pilot::new(INTERCEPTOR_SHIP_ID, GUNNER)
            .key("pdc_port", guns())
            .key("pdc_starboard", guns())
            .carry(items::PDC_ROUND, 4_000)
            .spawn(),
        Hull::new(
            "hijacked",
            "Small Mercy",
            TRAINING_PICKET_SHIP_ID,
            at(140.0, 60.0, -720.0),
        )
        // A thruster would keep it in the fight after the gun is gone.
        .built(ships::picket_without_drives())
        .side(Allegiance::Enemy)
        // The nose to the player: from any other side the hull is in the way.
        .turned(Quat::from_rotation_y(2.8))
        .spawn(),
        world(
            "components_world",
            "Ember",
            PlanetType::Volcanic,
            77,
            1_500.0,
            100.0,
            at(-2_700.0, 1_000.0, -5_600.0),
        ),
    ];
    stage.extend(light("practice_parts", at(0.0, 0.0, -700.0), 25.0, DUSK));

    Practice {
        id: PRACTICE_PARTS_ID,
        name: "Pick a part",
        description: "Lock and destroy a turret on a hijacked ship.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Pick a part lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_RADAR, HINT_AIM, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "hijacked",
                radius: 1_400.0,
                height: 120.0,
                from: -6.0,
                sweep: 15.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to target specific parts with your turrets.",
                "Raiders took the Small Mercy. Its crew is still aboard. The ship has already \
                 lost its thrusters. Destroy its gun so the crew can recover the ship.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Raise your weapons and lock the Small Mercy.")
                .say("Hold {key:combat_stance} and use {key:radar_hold} to lock the Small Mercy.")
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .at("hijacked", "SMALL MERCY")
                .on(EventConfig::OnCombatLockStart, [trainer_at("hijacked")]),
            Step::new("Move the lock onto its gun.")
                .say(
                    "Keep your weapons raised and use the scroll wheel to cycle the section \
                     lock. Select the turret on the nose.",
                )
                .hint(HINT_AIM)
                .on(
                    EventConfig::OnComponentLock,
                    [trainer_at("hijacked"), field_is("section", TRAINER_GUN)],
                ),
            Step::new("Destroy the turret.")
                .say("Fire short bursts and release the trigger as soon as the turret breaks.")
                .hint(HINT_FIRE)
                .remember_outcome(EventConfig::OnNeutralized, "hijacked"),
        ],
        asides: vec![
            always(
                EventConfig::OnNeutralized,
                vec![entity("hijacked"), number_less_than(VAR_STEP, 2.5)],
                vec![set_number(EARLY_NEUTRALIZED, 1.0)],
            ),
            always(
                EventConfig::OnDestroyed,
                vec![entity("hijacked")],
                vec![set_number(PICKET_DESTROYED, 1.0)],
            ),
        ],
        fails: vec![
            // Give destruction in the same update priority over early neutralization.
            (
                "gun_gone_before_lock",
                (
                    EventConfig::OnUpdate,
                    vec![
                        number_equals(EARLY_NEUTRALIZED, 1.0),
                        number_equals(PICKET_DESTROYED, 0.0),
                    ],
                ),
                "The turret is already destroyed. Move the lock onto it before you fire. Starting again.",
            ),
            (
                "broke_the_picket",
                (EventConfig::OnDestroyed, vec![entity("hijacked")]),
                "The Small Mercy was destroyed. Lock the turret and use short bursts on the next attempt.",
            ),
        ],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some("You destroyed the turret and left the Small Mercy intact."),
        ),
    }
}

/// "Hide behind a rock": three rocks between the player and a gun that cannot
/// move. The gun stands ahead and the rocks go left, right, left, so the pilot
/// sees the next rock and the gun while the ship crosses.
fn cover(assets: &BaseContentAssets) -> Practice {
    const GUN: Meters3 = at(0.0, 0.0, -2_900.0);
    const SHADOWS: [Mark; 3] = [
        Mark {
            id: "shadow_1",
            label: "SHADOW 1",
            position: at(-500.0, 0.0, -900.0),
            area: Meters(110.0),
        },
        Mark {
            id: "shadow_2",
            label: "SHADOW 2",
            position: at(500.0, 0.0, -1_350.0),
            area: Meters(110.0),
        },
        Mark {
            id: "shadow_3",
            label: "SHADOW 3",
            position: at(-500.0, 0.0, -1_650.0),
            area: Meters(110.0),
        },
    ];

    let mut stage = vec![
        Pilot::new(LIGHT_FREIGHTER_SHIP_ID, GUNNER).spawn(),
        Block::new(
            "watch_gun",
            "Watch Gun",
            REINFORCED_HULL_SECTION_ID,
            IVec3::new(5, 1, 5),
            GUN,
        )
        .part("bridge", IVec3::new(2, 0, 2), BASIC_CONTROLLER_SECTION_ID)
        // Give the player time to brake at a mark after crossing open space.
        .patched_gun("gun", IVec3::new(1, 0, 1), turret_damage(1.5))
        .side(Allegiance::Enemy)
        .flown_by(AIControllerConfig {
            leash: Some(Meters(200.0)),
            ..Default::default()
        })
        .spawn(),
    ];
    // Each rock stands on the line from the gun to its mark, far enough from
    // the mark that the straight way to the next one passes beside the rock.
    for (index, shadow) in SHADOWS.iter().enumerate() {
        let way = (GUN - shadow.position).get().normalize();
        stage.push(rock(
            &assets.asteroid_texture,
            ["cover_1", "cover_2", "cover_3"][index],
            RockType::Metal,
            230.0,
            60 + index as u32,
            shadow.position + Meters3(way * 420.0),
        ));
    }
    stage.extend(light("practice_cover", at(0.0, 0.0, -1_400.0), 80.0, DUSK));

    let [one, two, three] = &SHADOWS;

    Practice {
        id: PRACTICE_COVER_ID,
        name: "Hide behind a rock",
        description: "Use rocks as cover while crossing the platform's firing line.",
        lost: "The platform destroyed your ship. Use the rocks as cover on the next attempt.",
        won: "Hide behind a rock lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_STOP],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "cover_2",
                radius: 3_000.0,
                height: 310.0,
                from: -14.0,
                sweep: 7.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to take cover behind terrain when under fire.",
                "Use the rocks to block fire from the Watch Gun platform.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("STOP behind the first rock.")
                .say("Go to the first mark and {key:autopilot_stop} there, behind the rock.")
                .hint(HINT_DRIVE)
                .hint(HINT_STOP)
                .stop_in(one)
                .then("The rock blocks fire while you stay behind it."),
            Step::new("STOP behind the second rock.")
                .say("Accelerate across the open space. Brake when you approach the next mark.")
                .hint(HINT_DRIVE)
                .hint(HINT_STOP)
                .stop_in(two),
            Step::new("STOP behind the last rock.")
                .say("Cross to the last mark and use {key:autopilot_stop} behind the rock.")
                .hint(HINT_DRIVE)
                .hint(HINT_STOP)
                .stop_in(three),
        ],
        asides: SHADOWS
            .iter()
            .flat_map(|shadow| parking(&shadow.gate_id()))
            .collect(),
        fails: vec![],
        endings: Ending::plain(Some("Well done, Cadet. Use asteroids to block incoming fire.")),
    }
}

/// "Torpedoes": the target stands so close that the first job is to leave.
fn torpedo(assets: &BaseContentAssets) -> Practice {
    const STANDOFF: Mark = Mark {
        id: "standoff",
        label: "STANDOFF",
        position: at(0.0, 0.0, 1_300.0),
        area: Meters(260.0),
    };

    let mut stage = vec![
        Pilot::new(PATROL_PICKET_SHIP_ID, GUNNER)
            .key("torpedo_keel", tube_key())
            .carry(items::TORPEDO, 12)
            .spawn(),
        Hull::new(
            "condemned",
            "Hollow Crown",
            FREIGHTER_DERELICT_SHIP_ID,
            at(60.0, 20.0, -260.0),
        )
        .side(Allegiance::Enemy)
        .turned(Quat::from_rotation_y(1.1))
        .spawn(),
        world(
            "torpedo_world",
            "Tarn",
            PlanetType::IceWorld,
            29,
            1_700.0,
            100.0,
            at(3_000.0, 700.0, -5_200.0),
        ),
        field(
            &assets.asteroid_texture,
            "torpedo_rock_",
            RockType::Ice,
            24,
            (14.0, 44.0),
            at(-2_600.0, -1_300.0, -4_200.0),
            at(1_200.0, 1_300.0, -2_200.0),
        ),
    ];
    stage.extend(light("practice_torpedo", Meters3::ZERO, -60.0, COLD));

    Practice {
        id: PRACTICE_TORPEDO_ID,
        name: "Torpedoes",
        description: "Give a torpedo room to arm before it reaches a wreck.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Torpedoes lesson complete.",
        world: void(&[]),
        keys: &[
            HINT_LOOK,
            HINT_DRIVE,
            HINT_STOP,
            HINT_RADAR,
            HINT_AIM,
            HINT_TORPEDO,
        ],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "condemned",
                radius: 690.0,
                height: 90.0,
                from: 18.0,
                sweep: 18.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to use torpedoes.",
                "Your target is the Hollow Crown. Move away from the wreck before you launch.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Back off to the mark behind you.")
                .say("A torpedo needs room to arm. Turn around and fly to the mark.")
                .hint(HINT_DRIVE)
                .reach(&STANDOFF),
            Step::new("Raise your weapons and lock the wreck.")
                .say(
                    "Turn back toward the wreck. Hold {key:combat_stance} and use \
                     {key:radar_hold} to get a red target lock.",
                )
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .at("condemned", "HOLLOW CROWN")
                .on(EventConfig::OnCombatLockStart, [trainer_at("condemned")]),
            Step::new("Launch until the wreck is gone.")
                .say(
                    "Hold {key:torpedo} until the bay opens and the torpedo leaves. Launch \
                     again if the wreck survives.",
                )
                .hint(HINT_TORPEDO)
                .at("condemned", "HOLLOW CROWN")
                .remember_outcome(EventConfig::OnDestroyed, "condemned"),
        ],
        asides: vec![],
        fails: vec![(
            "target_gone_before_lock",
            (
                EventConfig::OnDestroyed,
                vec![entity("condemned"), number_less_than(VAR_STEP, 2.5)],
            ),
            "The Hollow Crown was destroyed before you locked it. Starting again.",
        )],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some("Direct hit. Good work, Cadet."),
        ),
    }
}

/// "Serpent and Lance": a boat with one tube of each.
fn warheads(assets: &BaseContentAssets) -> Practice {
    let section = |id: &str, position: Vec3, prototype: &str| SpaceshipSectionConfig {
        id: id.to_string(),
        position,
        rotation: Quat::IDENTITY,
        source: SectionSource::prototype(prototype),
    };
    let boat = ships::inline_design(vec![
        section("bridge", Vec3::ZERO, BASIC_CONTROLLER_SECTION_ID),
        section("bow", Vec3::NEG_Z, LIGHT_HULL_SECTION_ID),
        section("stern", Vec3::Z, LIGHT_HULL_SECTION_ID),
        section(
            "tube_lance",
            Vec3::new(-1.0, 0.0, -0.5),
            LANCE_TORPEDO_SECTION_ID,
        ),
        section(
            "tube_serpent",
            Vec3::new(1.0, 0.0, -0.5),
            TORPEDO_SECTION_ID,
        ),
        section(
            "drive_port",
            Vec3::new(-1.0, 0.0, 1.0),
            BASIC_THRUSTER_SECTION_ID,
        ),
        section(
            "drive_starboard",
            Vec3::new(1.0, 0.0, 1.0),
            BASIC_THRUSTER_SECTION_ID,
        ),
    ]);
    let mut stage = vec![
        Pilot::new(PATROL_PICKET_SHIP_ID, GUNNER)
            .built(boat)
            .key("tube_lance", rail_key())
            .key("tube_serpent", tube_key())
            .spawn(),
        Hull::new(
            "runner",
            "Quick Silver",
            LIGHT_FREIGHTER_SHIP_ID,
            at(-300.0, 100.0, -1_800.0),
        )
        .side(Allegiance::Enemy)
        .under_way(110.0)
        .spawn(),
        field(
            &assets.asteroid_texture,
            "types_rock_",
            RockType::Carbon,
            26,
            (16.0, 48.0),
            at(-3_000.0, -1_900.0, -8_000.0),
            at(3_000.0, -700.0, -3_000.0),
        ),
    ];
    stage.extend(light(
        "practice_warheads",
        at(0.0, 0.0, -2_000.0),
        95.0,
        NOON,
    ));

    Practice {
        id: PRACTICE_WARHEADS_ID,
        name: "Serpent and Lance",
        description: "Use a Lance for a direct strike and Serpents against point defense.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Serpent and Lance lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_RADAR, HINT_AIM, HINT_TORPEDO],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 130.0,
                height: 50.0,
                from: 150.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome, Cadet. Your ship carries two types of torpedo. The Lance flies \
                 directly at its target. The Serpent weaves to evade point defense.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Catch the runner with a Lance.")
                .say(
                    "The Quick Silver is moving away and has no guns. Lock it and hold \
                     {key:railgun} to launch a Lance for a fast, direct strike.",
                )
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .at("runner", "QUICK SILVER")
                .on(EventConfig::OnDefeated, [entity("runner")]),
            Step::new("Break the platform with Serpents.")
                .say(
                    "The Stone Hand has point defense. Lock it and hold {key:torpedo} to launch \
                     several Serpents. The gun spends ammunition on the first torpedoes, which \
                     gives later ones a chance to hit.",
                )
                .hint(HINT_RADAR)
                .hint(HINT_TORPEDO)
                .open([Block::new(
                    "defender",
                    "Stone Hand",
                    REINFORCED_HULL_SECTION_ID,
                    IVec3::new(5, 1, 5),
                    at(900.0, -200.0, -4_400.0),
                )
                .part("bridge", IVec3::new(2, 0, 2), BASIC_CONTROLLER_SECTION_ID)
                // Let the PDC spend its magazine on the first torpedoes in a salvo.
                .patched_gun("gun_a", IVec3::new(2, 0, 4), turret_magazine(180))
                .side(Allegiance::Enemy)
                .flown_by(AIControllerConfig {
                    leash: Some(Meters(200.0)),
                    ..Default::default()
                })
                .spawn()])
                .at("defender", "STONE HAND")
                .on(EventConfig::OnDefeated, [entity("defender")]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some(
                "Use the Lance for a fast, direct strike. Use Serpents to draw point-defense fire \
                 and drain its ammunition.",
            ),
        ),
    }
}

/// "Point defense": survive six incoming torpedoes with automatic turret fire.
fn hands_off() -> Practice {
    const SALVO: &str = "salvo_over";
    const TUBES: [(&str, Meters3); 3] = [
        ("tube_1", at(-3_600.0, 500.0, -3_600.0)),
        ("tube_2", at(200.0, 900.0, -5_200.0)),
        ("tube_3", at(4_000.0, -300.0, -3_000.0)),
    ];

    let mut pilot = Pilot::new(
        LINE_WARSHIP_SHIP_ID,
        ShipCapabilities {
            point_defense_enabled: true,
            ..GUNNER
        },
    )
    .carry(items::PDC_ROUND, 9_000);
    for mount in LINE_WARSHIP_PDC_IDS {
        pilot = pilot.key(mount, guns());
    }
    let mut stage = vec![
        pilot.spawn(),
        world(
            "defense_world",
            "Shield",
            PlanetType::Temperate,
            61,
            1_800.0,
            100.0,
            at(-1_800.0, -2_600.0, -6_200.0),
        ),
    ];
    stage.extend(TUBES.map(|(id, position)| {
        Block::new(
            id,
            "Raider Tube",
            LANCE_TORPEDO_SECTION_ID,
            IVec3::ONE,
            position,
        )
        .side(Allegiance::Enemy)
        .spawn()
    }));
    stage.extend(light("practice_hands_off", Meters3::ZERO, 5.0, NOON));

    let launch = |tube: &str| {
        EventActionConfig::ForceTorpedoFire(ForceTorpedoFireActionConfig {
            ship: tube.to_string(),
            section: "cell_0_0_0".to_string(),
            target: ID_TRAINER.to_string(),
        })
    };
    // Two torpedoes from each tube, and time for the last to arrive.
    let mut salvo: Vec<SequenceStepConfig> = [
        (11.0, "tube_2"),
        (3.0, "tube_1"),
        (3.0, "tube_3"),
        (4.0, "tube_1"),
        (2.0, "tube_2"),
        (2.0, "tube_3"),
    ]
    .into_iter()
    .map(|(after, tube)| step(after, vec![launch(tube)]))
    .collect();
    salvo.push(step(1.0, vec![start_timer(SALVO, 26.0)]));

    Practice {
        id: PRACTICE_HANDS_OFF_ID,
        name: "Point defense",
        description: "Use point defense to stop incoming torpedoes.",
        lost: "A torpedo got through. Leave combat mode and clear your target lock on the next attempt.",
        won: "Point defense lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_FREE_LOOK, HINT_AIM],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 260.0,
                height: 90.0,
                from: 200.0,
                sweep: 140.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to use your point defense systems.",
                "Six torpedoes are heading toward your ship.",
            ],
            during: vec![],
        },
        steps: vec![Step::new("Survive the torpedo salvo.")
            .say(
                "You can still fly and maneuver. Keep your weapons lowered and clear any red \
                 target lock so your turrets can shoot down incoming torpedoes automatically.",
            )
            .open([sequence("salvo", salvo)])
            .on(EventConfig::OnTimerEnd, [timer(SALVO)])],
        asides: vec![nudge(
            "took_the_guns",
            1,
            (EventConfig::OnCombatLockStart, vec![]),
            "Tap {key:radar_hold} to clear the target lock and lower your weapons to resume point defense.",
        )],
        fails: vec![],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some("Point defense uses your turrets' ammunition."),
        ),
    }
}

/// "Railgun": two shots, the last through two targets.
fn railgun(assets: &BaseContentAssets) -> Practice {
    const LINE_UP: Mark = Mark {
        id: "line_up",
        label: "LINE UP",
        position: at(1_100.0, 0.0, 0.0),
        area: Meters(80.0),
    };
    let paired_plate = |id: &'static str, position: Meters3| {
        // A wide rake can hit several cells per layer. Light hull leaves power
        // for the second plate's engine. The front layer mounts the engine.
        Block::new(
            id,
            "Siege Plate",
            LIGHT_HULL_SECTION_ID,
            IVec3::new(5, 5, 2),
            position,
        )
        .part("engine", IVec3::new(2, 2, 1), BASIC_THRUSTER_SECTION_ID)
        .side(Allegiance::Enemy)
        .spawn()
    };
    let mut stage = vec![
        Pilot::new(LINE_WARSHIP_SHIP_ID, GUNNER)
            .key("railgun_spinal", rail_key())
            .carry(items::RAIL_SLUG, 30)
            .spawn(),
        casket(
            "plate_ahead",
            "Siege Plate",
            IVec3::new(5, 5, 2),
            at(260.0, 0.0, -1_500.0),
        )
        .spawn(),
        field(
            &assets.asteroid_texture,
            "rail_rock_",
            RockType::Metal,
            30,
            (18.0, 60.0),
            at(-2_800.0, -1_700.0, -6_000.0),
            at(2_800.0, 1_700.0, -3_500.0),
        ),
    ];
    stage.extend(light(
        "practice_railgun",
        at(500.0, 0.0, -1_000.0),
        -100.0,
        DUSK,
    ));

    Practice {
        id: PRACTICE_RAILGUN_ID,
        name: "Railgun",
        description: "Aim a railgun with the whole ship, then hit two targets with one slug.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Railgun lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_STOP, HINT_AIM, HINT_RAILGUN],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 300.0,
                height: 80.0,
                from: 30.0,
                sweep: 130.0,
            },
            says: vec!["Welcome, Cadet. In this lesson, you will learn how to use the railgun."],
            during: vec![],
        },
        steps: vec![
            Step::new("Hit the plate ahead.")
                .say(
                    "The railgun is fixed to the bow. Point the ship at the plate and hold \
                     {key:combat_stance} to see the sight line. Press {key:railgun} to start \
                     charging and hold your aim until the slug fires.",
                )
                .hint(HINT_AIM)
                .hint(HINT_RAILGUN)
                .at("plate_ahead", "PLATE")
                .on(EventConfig::OnDefeated, [entity("plate_ahead")])
                .then(
                    "The rings on the sight line mark the sections a shot would destroy. \
                     Lower your weapons to turn the ship, then raise them to check the line again.",
                ),
            Step::new("Fly to the mark and STOP.")
                .say(
                    "Two more plates are coming, one behind the other. Fly to the mark and \
                     press {key:autopilot_stop} there.",
                )
                .hint(HINT_DRIVE)
                .hint(HINT_STOP)
                .stop_in(&LINE_UP),
            Step::new("Destroy both plates.")
                .say(
                    "Aim through the center of both plates. Check the rings on the sight line so \
                      you can hit both targets with one slug.",
                )
                .hint(HINT_AIM)
                .hint(HINT_RAILGUN)
                // The pair stands on one line through the mark, and on no line
                // through the start. It stands close together, so that a shot from
                // the rim of the mark still goes through both engines.
                .open([
                    paired_plate("pair_front", at(1_100.0, 0.0, -700.0)),
                    paired_plate("pair_back", at(1_100.0, 0.0, -740.0)),
                ])
                .at("pair_back", "BACK PLATE")
                .on(EventConfig::OnDefeated, [entity("pair_front")])
                .on(EventConfig::OnDefeated, [entity("pair_back")])
                .times(2),
        ],
        asides: parking(&LINE_UP.gate_id()).into(),
        fails: vec![],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some("Clean shot. Good work, Cadet."),
        ),
    }
}

/// Health of each raider section that is not its gun or a thruster. The pilot's
/// two guns break the whole ship in about two seconds at the catalog health,
/// before the lesson can show a neutralized ship in one piece.
const RAIDER_FRAME_HEALTH: f32 = 600.0;

/// Health of the raider's bridge, the last part of the wreck to go. It gives a
/// player who still holds the trigger time to stop at "Neutralized!".
const RAIDER_BRIDGE_HEALTH: f32 = 2_400.0;

/// "When a ship comes apart": first out of the fight, then out of one piece.
fn collapse(assets: &BaseContentAssets) -> Practice {
    let mut raider = Hull::new(
        "old_raider",
        "Last Word",
        TRAINING_PICKET_SHIP_ID,
        at(-60.0, 30.0, -430.0),
    )
    .side(Allegiance::Enemy)
    // Side on: the gun on the nose and both thrusters aft are in view.
    .turned(Quat::from_rotation_y(std::f32::consts::FRAC_PI_2));
    for section in picket_section_ids() {
        if ![
            TRAINER_GUN,
            DRIVE_PORT_SECTION_ID,
            DRIVE_STARBOARD_SECTION_ID,
        ]
        .contains(&section.as_str())
        {
            let health = if section == BLOCK_BRIDGE_SECTION_ID {
                RAIDER_BRIDGE_HEALTH
            } else {
                RAIDER_FRAME_HEALTH
            };
            raider = raider.patch(&section, section_health(health));
        }
    }
    let mut stage = vec![
        Pilot::new(INTERCEPTOR_SHIP_ID, GUNNER)
            .key("pdc_port", guns())
            .key("pdc_starboard", guns())
            .carry(items::PDC_ROUND, 9_000)
            .spawn(),
        raider.spawn(),
        // Under the line of fire: a rock behind the wreck takes the lock when
        // the wreck gets small.
        field(
            &assets.asteroid_texture,
            "collapse_rock_",
            RockType::Metal,
            30,
            (16.0, 54.0),
            at(-2_300.0, -1_700.0, -3_600.0),
            at(2_300.0, -700.0, -900.0),
        ),
    ];
    stage.extend(light(
        "practice_collapse",
        at(0.0, 0.0, -400.0),
        130.0,
        DUSK,
    ));

    Practice {
        id: PRACTICE_COLLAPSE_ID,
        name: "When a ship comes apart",
        description: "Neutralize an uncrewed ship before destroying its hull.",
        lost: "Your ship was destroyed. Starting again.",
        won: "When a ship comes apart lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_RADAR, HINT_AIM, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "old_raider",
                radius: 900.0,
                height: 100.0,
                from: 16.0,
                sweep: 15.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to neutralize a ship without destroying it.",
                "The Last Word has no crew aboard.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Neutralize the Last Word.")
                .say("Lock the Last Word. Use the scroll wheel to target its turret and both \
                      thrusters one at a time. Destroy those three sections.")
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .at("old_raider", "LAST WORD")
                .on(EventConfig::OnNeutralized, [entity("old_raider")])
                .then(
                    "The Last Word can no longer fire or use its thrusters. Its hull is still \
                     intact and you can salvage it.",
                ),
            Step::new("Destroy the Last Word.")
                .say("Lock the Last Word again if you lost the lock. Keep firing until the hull breaks apart.")
                .hint(HINT_RADAR)
                .hint(HINT_FIRE)
                .at("old_raider", "LAST WORD")
                .on(EventConfig::OnDestroyed, [entity("old_raider")]),
        ],
        asides: vec![],
        // Before the second task: also while the instructor still talks about the
        // wreck.
        fails: vec![(
            "broke_the_raider",
            (
                EventConfig::OnDestroyed,
                vec![entity("old_raider"), number_less_than(VAR_STEP, 2.0)],
            ),
            "You destroyed the Last Word before the neutralization task ended. Target only \
             its turret and thrusters on the next attempt.",
        )],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some(
                "If you want to dock with a ship to salvage it, stop firing once you neutralize it.",
            ),
        ),
    }
}
