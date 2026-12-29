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
        description: "Break a thin plate with Kinetic, then reach a core with Pierce.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Kinetic and Pierce lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_RADAR, HINT_AIM, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "deep_target",
                radius: 300.0,
                height: 90.0,
                from: 30.0,
                sweep: 100.0,
            },
            says: vec![
                "Welcome Cadet, two guns, two kinds of bullets. The left one shoots \
                        Kinetic, the right one shoots Pierce. Let's see what they do.",
            ],
        },
        steps: vec![
            Step::new("Break the thin plate with the Kinetic gun.")
                .say(
                    "Lock the thin plate. Kinetic first, that's {key:fire}. It hits the first \
                      thing it meets and stops there. Good for thin stuff.",
                )
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .hint(HINT_FIRE)
                .at("thin_target", "THIN PLATE")
                .on(EventConfig::OnDefeated, [entity("thin_target")]),
            Step::new("Destroy the engine inside the block with the Pierce gun.")
                .say(
                    "Now lock the block and shoot Pierce, that's {key:railgun}. The engine hides \
                      behind armor. These bullets go through and hurt everything on the way.",
                )
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .at("deep_target", "ARMORED CORE")
                .remember_outcome(EventConfig::OnDefeated, "deep_target"),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Amber for thin, blue for deep. The color of the bullets \
                                     tells you what is loaded.",
        )),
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
        description: "Shoot the gun off a hijacked ship and leave the ship whole.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Pick a part lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_RADAR, HINT_AIM, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "hijacked",
                radius: 210.0,
                height: 60.0,
                from: 150.0,
                sweep: 120.0,
            },
            says: vec![
                "Welcome Cadet, raiders took the Small Mercy and the crew is still inside. \
                        Its thrusters are gone. We want the gun gone and the ship in one piece.",
            ],
        },
        steps: vec![
            Step::new("Raise your weapons and lock the Small Mercy.")
                .say("Lock it first: {key:combat_stance} and {key:radar_hold}, same as always.")
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .at("hijacked", "SMALL MERCY")
                .on(EventConfig::OnCombatLockStart, [trainer_at("hijacked")]),
            Step::new("Move the lock onto its gun.")
                .say(
                    "Press {key:component_next} or turn the mouse wheel, and the lock jumps from \
                      part to part. Stop at the gun on the nose.",
                )
                .hint(HINT_AIM)
                .on(
                    EventConfig::OnComponentLock,
                    [trainer_at("hijacked"), field_is("section", TRAINER_GUN)],
                ),
            Step::new("Destroy the gun, not the ship.")
                .say("That's the one! Short bursts, and stop as soon as it's gone.")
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
                "Too early! Move the lock onto the gun first, then shoot. Starting again.",
            ),
            (
                "broke_the_picket",
                (EventConfig::OnDestroyed, vec![entity("hijacked")]),
                "The whole ship is gone, crew and all. Lock the gun first, then short bursts.",
            ),
        ],
        endings: Ending::plain(Some(
            "Like a surgeon! No gun, no fight, and everybody goes home.",
        )),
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
        // Half the damage of a real gun: a crossing costs paint and a plate or
        // two, not the ship.
        .patched_gun("gun", IVec3::new(1, 0, 1), turret_damage(2.0))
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
        description: "Cross the fire of a gun platform from rock to rock.",
        lost: "The gun got you. Stay behind the rocks and try again.",
        won: "Hide behind a rock lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_STOP],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "cover_2",
                radius: 900.0,
                height: 500.0,
                from: -60.0,
                sweep: 80.0,
            },
            says: vec![
                "Welcome Cadet, that platform has a gun and you don't. But you have rocks. \
                        Bullets don't go through rocks.",
            ],
        },
        steps: vec![
            Step::new("STOP behind the first rock.")
                .say("Go to the first mark and {key:autopilot_stop} there, behind the rock.")
                .hint(HINT_DRIVE)
                .hint(HINT_STOP)
                .stop_in(one)
                .then("It can't see you here, so it can't shoot you. Take a breath."),
            Step::new("Cross, and STOP behind the second rock.")
                .say("Now the open part. Get some speed and don't stop in the middle!")
                .hint(HINT_DRIVE)
                .hint(HINT_STOP)
                .stop_in(two),
            Step::new("Cross, and STOP behind the last rock.")
                .say("One more. Hurry a bit, bullets eat rocks too.")
                .hint(HINT_DRIVE)
                .hint(HINT_STOP)
                .stop_in(three),
        ],
        asides: SHADOWS
            .iter()
            .flat_map(|shadow| parking(&shadow.gate_id()))
            .collect(),
        fails: vec![],
        endings: Ending::plain(Some("Made it! When a fight goes bad, find a rock.")),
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
        description: "Back off from a wreck until a torpedo can arm, then launch.",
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
                radius: 330.0,
                height: 110.0,
                from: 30.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome Cadet, big boom today. That wreck has to go, and you have \
                        torpedoes. Only one problem, we are way too close.",
            ],
        },
        steps: vec![
            Step::new("Back off to the mark behind you.")
                .say(
                    "A torpedo needs some room before it is live. Turn around and fly to the \
                      mark.",
                )
                .hint(HINT_DRIVE)
                .reach(&STANDOFF),
            Step::new("Raise your weapons and lock the wreck.")
                .say(
                    "That will do. Turn back, {key:combat_stance} and {key:radar_hold} on the \
                      wreck. No lock, no torpedo.",
                )
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .at("condemned", "HOLLOW CROWN")
                .on(EventConfig::OnCombatLockStart, [trainer_at("condemned")]),
            Step::new("Launch until the wreck is gone.")
                .say(
                    "Hold {key:torpedo} until it leaves. A quick tap does nothing, the door has \
                      to open first.",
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
            "The wreck is gone already. Lock it first, then launch. Starting again.",
        )],
        endings: Ending::plain(Some(
            "BOOM! I never get tired of that. Keep half a kilometer and a \
                                     lock, the torpedo does the rest.",
        )),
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
        description: "Lances for a ship that runs, Serpents for one that shoots back.",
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
                "Welcome Cadet, two tubes, two kinds of torpedo. A Lance flies straight \
                        and fast. A Serpent wiggles. Guess which one is harder to shoot down.",
            ],
        },
        steps: vec![
            Step::new("Catch the runner with a Lance.")
                .say(
                    "The Quick Silver runs and has no guns. Perfect for a Lance: lock it and \
                      hold {key:railgun}, before it's gone!",
                )
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .at("runner", "QUICK SILVER")
                .on(EventConfig::OnDefeated, [entity("runner")])
                .then("Straight and fast. It never had a chance."),
            Step::new("Break the platform with Serpents.")
                .say(
                    "The Stone Hand has a gun and shoots torpedoes down. Lock it, hold \
                      {key:torpedo} and send a few Serpents at once.",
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
        endings: Ending::plain(Some(
            "Lance for the ones who run, Serpent for the ones who shoot. \
                                     Easy to remember.",
        )),
    }
}

/// "Hands off": three tubes against a warship that must keep its hands off its guns.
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
        name: "Hands off",
        description: "Six torpedoes are coming. Let your turrets do the work.",
        lost: "A torpedo got through. Leave the guns alone and try again.",
        won: "Hands off lesson complete.",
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
                "Welcome Cadet, hardest drill of all: do nothing. Six torpedoes are about \
                        to come at you, and your turrets love that.",
            ],
        },
        steps: vec![Step::new("Keep your weapons lowered until it is over.")
            .say(
                "Don't raise your weapons. Your turrets shoot torpedoes down on their own, \
                      but only while you leave them alone. Look around and enjoy the show.",
            )
            .open([sequence("salvo", salvo)])
            .on(EventConfig::OnTimerEnd, [timer(SALVO)])],
        asides: vec![nudge(
            "took_the_guns",
            1,
            (EventConfig::OnCombatLockStart, vec![]),
            "Hey, hands off! With a lock, the guns listen to you and not to the torpedoes. \
                 Tap {key:radar_hold} to drop it.",
        )],
        fails: vec![],
        endings: Ending::plain(Some(
            "Six came in, none got through. And you didn't touch a thing. \
                                     I'm proud.",
        )),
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
    let block = |id: &'static str, position: Meters3| {
        casket(id, "Siege Plate", IVec3::new(5, 5, 2), position).spawn()
    };
    let mut stage = vec![
        Pilot::new(LINE_WARSHIP_SHIP_ID, GUNNER)
            .key("railgun_spinal", rail_key())
            .carry(items::RAIL_SLUG, 30)
            .spawn(),
        block("plate_ahead", at(260.0, 0.0, -1_500.0)),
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
            says: vec![
                "Welcome Cadet, see how long this ship is? That's because it's mostly a \
                        gun. In this drill you will learn how to fire the railgun.",
            ],
        },
        steps: vec![
            Step::new("Hit the plate ahead.")
                .say(
                    "The railgun can't turn, so point the whole ship at the plate. Then hold \
                      {key:combat_stance} to see where the shot goes, and press {key:railgun}",
                )
                .hint(HINT_AIM)
                .hint(HINT_RAILGUN)
                .at("plate_ahead", "PLATE")
                .on(EventConfig::OnDefeated, [entity("plate_ahead")])
                .then(
                    "Wow. The rings on the line show what the shot will destroy. If they miss, \
                       lower your weapons, turn a little and look again.",
                ),
            Step::new("Fly to the mark and STOP.")
                .say(
                    "Two more plates are coming, one behind the other. Go to the mark and \
                      {key:autopilot_stop} there.",
                )
                .hint(HINT_DRIVE)
                .hint(HINT_STOP)
                .stop_in(&LINE_UP),
            Step::new("Destroy both plates. One shot can do it.")
                .say("Line them up and fire. One slug goes through both.")
                .hint(HINT_AIM)
                .hint(HINT_RAILGUN)
                // The pair stands on one line through the mark, and on no line
                // through the start. It stands close together, so that a shot from
                // the rim of the mark still goes through both engines.
                .open([
                    block("pair_front", at(1_100.0, 0.0, -700.0)),
                    block("pair_back", at(1_100.0, 0.0, -740.0)),
                ])
                .at("pair_back", "BACK PLATE")
                .on(EventConfig::OnDefeated, [entity("pair_front")])
                .on(EventConfig::OnDefeated, [entity("pair_back")])
                .times(2),
        ],
        asides: parking(&LINE_UP.gate_id()).into(),
        fails: vec![],
        endings: Ending::plain(Some(
            "Two for the price of one! A slug goes through floating junk too, but \
             every piece takes some of its power.",
        )),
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
        description: "Take an empty raider out of the fight, then shoot it to pieces.",
        lost: "Your ship was destroyed. Starting again.",
        won: "When a ship comes apart lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_RADAR, HINT_AIM, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "old_raider",
                radius: 200.0,
                height: 60.0,
                from: 10.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome Cadet, there are two ways to beat a ship. The Last Word is empty, \
                        so we try both on it.",
            ],
        },
        steps: vec![
            Step::new("Neutralize the Last Word.")
                .say("First the clean way. Shoot off its gun and both thrusters.")
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .at("old_raider", "LAST WORD")
                .on(EventConfig::OnNeutralized, [entity("old_raider")])
                .then(
                    "Neutralized! It can't fight anymore, but the wreck is still there and full \
                       of good stuff.",
                ),
            Step::new("Shoot until it comes apart.")
                .say("And now the messy way. Lock it again if you lost it, and shoot until nothing holds it together.")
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
            "Too messy! The whole ship is gone. Lock its gun and thrusters one by one, and \
             shoot only those. Starting again.",
        )],
        endings: Ending::plain(Some(
            "That's a lot of small pieces. Fun, but you can't dock with a \
                                     cloud. Want the loot? Stop at neutralized.",
        )),
    }
}
