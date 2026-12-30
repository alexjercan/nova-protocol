//! The practice levels of COMBAT: first shots, locks, and a first fight.

use super::*;
use crate::base_content::{
    items,
    scenarios::{
        staging::{level::void, stage::*},
        tutorial::range::{trainer_at, wake_drone, TRAINER_GUN},
        HINT_RADAR, HINT_STOP,
    },
    sections::LIGHT_HULL_SECTION_ID,
    ships::*,
    BaseContentAssets,
};

/// Enter combat mode and destroy three drones.
pub(crate) const PRACTICE_FIRE_ID: &str = "base/practice_fire";
/// Get a combat lock on a moving barge and let the turrets lead it.
pub(crate) const PRACTICE_LOCK_ID: &str = "base/practice_lock";
/// Lock a warship from far away, then a small buoy beside it from closer.
pub(crate) const PRACTICE_RADAR_ID: &str = "base/practice_radar";
/// Destroy two raider drones and leave the freighter between them alone.
pub(crate) const PRACTICE_NEUTRAL_ID: &str = "base/practice_neutral";
/// One gun on the back of a hauler, and a target it cannot see.
pub(crate) const PRACTICE_TURRETS_ID: &str = "base/practice_turrets";
/// A gun with a short magazine: shoot, wait, shoot again.
pub(crate) const PRACTICE_RELOAD_ID: &str = "base/practice_reload";
/// Fight one light raider that shoots back.
pub(crate) const PRACTICE_DUEL_ID: &str = "base/practice_duel";

pub(super) fn levels(assets: &BaseContentAssets) -> Vec<Practice> {
    vec![
        fire(assets),
        lock(assets),
        radar(assets),
        neutral(assets),
        turrets(assets),
        reload(assets),
        duel(assets),
    ]
}

/// "First shots": three drones close by, and no lock to help.
fn fire(assets: &BaseContentAssets) -> Practice {
    let mut stage = vec![
        Pilot::new(
            PATROL_PICKET_SHIP_ID,
            ShipCapabilities {
                lock_enabled: false,
                ..GUNNER
            },
        )
        .key("pdc", guns())
        .key("pdc_dorsal", guns())
        .carry(items::PDC_ROUND, 6_000)
        .spawn(),
        target("plate_ahead", "Practice Drone", at(30.0, 20.0, -480.0)).spawn(),
        rock(
            &assets.asteroid_texture,
            "backstop",
            RockType::Stone,
            420.0,
            35,
            at(80.0, -120.0, -1_500.0),
        ),
        world(
            "fire_world",
            "Rampart",
            PlanetType::DustWorld,
            18,
            1_700.0,
            100.0,
            at(3_400.0, 900.0, -5_000.0),
        ),
    ];
    stage.extend(light("practice_fire", at(0.0, 0.0, -400.0), -35.0, NOON));

    Practice {
        id: PRACTICE_FIRE_ID,
        name: "First shots",
        description: "Enter combat mode and destroy three drones.",
        lost: "Your ship was destroyed. Starting again.",
        won: "First shots lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_AIM, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 360.0,
                height: 85.0,
                from: 16.0,
                sweep: 16.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to use weapons.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Enter combat mode.")
                .say(
                    "Hold {key:combat_stance} to enter combat mode. You can only fire manually and aim \
                     your turrets in combat mode.",
                )
                .hint(HINT_AIM)
                .held(1.0, "scenario.view == \"combat\"")
                .then("Your turrets now follow your {look}."),
            Step::new("Destroy the drone ahead.")
                .say("Stay in combat mode. Aim at the drone and hold {key:fire}.")
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .at("plate_ahead", "DRONE 1")
                .remember_outcome(EventConfig::OnDefeated, "plate_ahead")
                .then("Nice shooting. Let's get the other two."),
            Step::new("Destroy the drone on the left.")
                .say("Aim at the drone on the left and fire.")
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .open([target("plate_left", "Practice Drone", at(-430.0, 90.0, -420.0))
                    .turned(Quat::from_rotation_y(0.8))
                    .spawn()])
                .at("plate_left", "DRONE 2")
                .on(EventConfig::OnDefeated, [entity("plate_left")]),
            Step::new("Destroy the drone on the right.")
                .say("Now the last one. It is on the right.")
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .open([target("plate_right", "Practice Drone", at(460.0, -60.0, -380.0))
                    .turned(Quat::from_rotation_y(-0.9))
                    .spawn()])
                .at("plate_right", "DRONE 3")
                .on(EventConfig::OnDefeated, [entity("plate_right")]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some("Nice shooting, Cadet. You're a natural. You got all the drones."),
        ),
    }
}

/// "Lock and shoot": a barge that crosses in front of the guns, too slow to get away and too
/// fast to hit by eye.
fn lock(assets: &BaseContentAssets) -> Practice {
    let mut stage = vec![
        Pilot::new(INTERCEPTOR_SHIP_ID, GUNNER)
            .key("pdc_port", guns())
            .key("pdc_starboard", guns())
            .carry(items::PDC_ROUND, 9_000)
            .spawn(),
        Hull::new(
            "barge",
            "Rusty Duck",
            TRAINING_PICKET_SHIP_ID,
            at(-420.0, 70.0, -820.0),
        )
        .side(Allegiance::Enemy)
        .turned(Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2))
        .under_way(14.0)
        .spawn(),
        field(
            &assets.asteroid_texture,
            "lock_rock_",
            RockType::Ice,
            30,
            (18.0, 56.0),
            at(-3_000.0, -1_500.0, -5_000.0),
            at(3_000.0, 1_500.0, -2_600.0),
        ),
    ];
    stage.extend(light("practice_lock", at(0.0, 0.0, -800.0), 70.0, COLD));

    Practice {
        id: PRACTICE_LOCK_ID,
        name: "Lock and shoot",
        description: "Get a combat lock on a moving barge and let the turrets lead it.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Lock and shoot lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_RADAR, HINT_AIM, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 500.0,
                height: 110.0,
                from: -2.0,
                sweep: -13.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to use combat lock.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Get a combat lock on the Rusty Duck.")
                .say(
                    "Point at the Rusty Duck. Hold {key:combat_stance} and {key:radar_hold} to get a \
                     combat lock.",
                )
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .at("barge", "RUSTY DUCK")
                .on(EventConfig::OnCombatLockStart, [trainer_at("barge")])
                .then(
                    "Your turrets automatically aim at the locked target. They also aim ahead of it \
                     when it moves.",
                ),
            Step::new("Destroy the Rusty Duck.")
                .say("You can even leave combat mode and give the order to fire. Hold {key:fire}.")
                .hint(HINT_FIRE)
                .at("barge", "RUSTY DUCK")
                .remember_outcome(EventConfig::OnDefeated, "barge"),
        ],
        asides: vec![],
        fails: vec![(
            "target_gone_before_lock",
            (
                EventConfig::OnDefeated,
                vec![entity("barge"), number_less_than(VAR_STEP, 1.5)],
            ),
            "You hit the Rusty Duck before you locked it. Get a combat lock first. Starting again.",
        )],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some("Good job, Cadet. With a combat lock, you miss less and save ammo."),
        ),
    }
}

/// "Big and small": a warship far away locks at once, and a small buoy beside it, at the same
/// distance, does not.
fn radar(assets: &BaseContentAssets) -> Practice {
    let mut stage = vec![
        Pilot::new(INTERCEPTOR_SHIP_ID, GUNNER)
            .key("pdc_port", guns())
            .key("pdc_starboard", guns())
            .spawn(),
        Hull::new(
            "far_warship",
            "Old Bastion",
            LINE_WARSHIP_SHIP_ID,
            at(2_600.0, 700.0, -10_600.0),
        )
        .turned(Quat::from_rotation_y(1.2))
        .spawn(),
        // The start is as far from the buoy as from the warship: 10.9 km. A hull
        // of one cell locks from about 9 km.
        Block::new(
            "spy_buoy",
            "Spy Buoy",
            LIGHT_HULL_SECTION_ID,
            IVec3::ONE,
            at(1_500.0, 500.0, -10_822.0),
        )
        .side(Allegiance::Enemy)
        .spawn(),
        field(
            &assets.asteroid_texture,
            "radar_rock_",
            RockType::Carbon,
            40,
            (20.0, 70.0),
            at(-5_000.0, -2_200.0, -13_500.0),
            at(4_500.0, -900.0, -5_000.0),
        ),
    ];
    stage.extend(light("practice_radar", at(0.0, 0.0, -5_000.0), 30.0, COLD));

    Practice {
        id: PRACTICE_RADAR_ID,
        name: "Big and small",
        description: "Lock a warship from far away, then fly closer to lock a small buoy beside it.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Big and small lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_STOP, HINT_RADAR],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 280.0,
                height: 68.0,
                from: -18.0,
                sweep: 7.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn about target lock ranges and \
                 radar signatures.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Lock the Old Bastion.")
                .say(
                    "The Old Bastion and the Spy Buoy are at the same distance from you. Point at the \
                     Old Bastion and hold {key:radar_hold} to lock it.",
                )
                .hint(HINT_RADAR)
                .at("far_warship", "OLD BASTION")
                .on(EventConfig::OnTravelLockStart, [trainer_at("far_warship")])
                .then(
                    "The radar detects big ships from far away. Each ship has a different radar \
                     signature. It depends on the size of the ship and on its sections, like \
                     thrusters.",
                ),
            Step::new("Fly closer and lock the Spy Buoy.")
                .say(
                    "The Spy Buoy is next to the Old Bastion, but it is too small to lock from here. \
                     Fly closer and try {key:radar_hold} again.",
                )
                .hint(HINT_DRIVE)
                .hint(HINT_RADAR)
                .at("spy_buoy", "SPY BUOY")
                .on(EventConfig::OnTravelLockStart, [trainer_at("spy_buoy")]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Good job, Cadet. If you cannot lock a target, fly closer.",
        )),
    }
}

/// "Watch your fire": a freighter between two raiders.
fn neutral(assets: &BaseContentAssets) -> Practice {
    let raider = |id: &'static str, position: Meters3| {
        plate(id, "Raider", position)
            .side(Allegiance::Enemy)
            .spawn()
    };
    let mut stage = vec![
        Pilot::new(INTERCEPTOR_SHIP_ID, GUNNER)
            .key("pdc_port", guns())
            .key("pdc_starboard", guns())
            .carry(items::PDC_ROUND, 4_000)
            .spawn(),
        Hull::new(
            "bystander",
            "Slow Tide",
            LIGHT_FREIGHTER_SHIP_ID,
            at(0.0, 0.0, -900.0),
        )
        .turned(Quat::from_rotation_y(1.57))
        .spawn(),
        raider("raider_1", at(-190.0, 60.0, -960.0)),
        raider("raider_2", at(210.0, -50.0, -880.0)),
        world(
            "allegiance_world",
            "Harbour",
            PlanetType::Greenhouse,
            51,
            1_700.0,
            100.0,
            at(2_600.0, 900.0, -6_400.0),
        ),
        field(
            &assets.asteroid_texture,
            "allegiance_rock_",
            RockType::Stone,
            24,
            (14.0, 40.0),
            at(-2_200.0, -1_100.0, -3_400.0),
            at(2_200.0, 1_100.0, -1_900.0),
        ),
    ];
    stage.extend(light("practice_neutral", at(0.0, 0.0, -900.0), -45.0, NOON));

    Practice {
        id: PRACTICE_NEUTRAL_ID,
        name: "Watch your fire",
        description: "Destroy two raider drones and leave the freighter between them alone.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Watch your fire lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_RADAR, HINT_AIM, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 520.0,
                height: 135.0,
                from: 14.0,
                sweep: 15.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn target identification.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Destroy both enemy drones. Do not hit the freighter.")
                .say(
                    "A red triangle marks an enemy. A grey triangle marks a neutral ship. Take your \
                     time and destroy only the enemy ships.",
                )
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .on(EventConfig::OnDestroyed, [entity("raider_1")])
                .on(EventConfig::OnDestroyed, [entity("raider_2")])
                .times(2),
        ],
        asides: vec![],
        fails: vec![(
            "hit_the_bystander",
            (EventConfig::OnDamage, vec![entity("bystander")]),
            "You hit the freighter. Check the triangle before you fire.",
        )],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some("Perfect. Both drones are down and the freighter is safe."),
        ),
    }
}

/// "Blind spots": the one gun of a hauler stands on its back.
fn turrets(assets: &BaseContentAssets) -> Practice {
    let mut stage = vec![
        Pilot::new(SALVAGE_HAULER_SHIP_ID, GUNNER)
            .key("pdc_dorsal", guns())
            .carry(items::PDC_ROUND, 4_000)
            .spawn(),
        target("above", "Target Above", at(150.0, 620.0, -310.0))
            .turned(Quat::from_rotation_x(1.2))
            .spawn(),
        field(
            &assets.asteroid_texture,
            "turret_ice_",
            RockType::Ice,
            30,
            (16.0, 50.0),
            at(-3_200.0, -1_600.0, -4_200.0),
            at(3_200.0, 1_600.0, -2_000.0),
        ),
    ];
    stage.extend(light("practice_turrets", Meters3::ZERO, 60.0, COLD));

    Practice {
        id: PRACTICE_TURRETS_ID,
        name: "Blind spots",
        description: "One gun on the back of a hauler, and a target it cannot see.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Blind spots lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_ROLL, HINT_AIM, HINT_RADAR, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 190.0,
                height: 120.0,
                from: 30.0,
                sweep: 150.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn about turret firing arcs.",
                "This ship has one turret. It is on top of the ship.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Destroy the target above.")
                .say(
                    "Enter combat mode with {key:combat_stance} and look up. Lock the target with \
                     {key:radar_hold} and hold {key:fire}.",
                )
                .hint(HINT_RADAR)
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .at("above", "ABOVE")
                .on(EventConfig::OnDefeated, [entity("above")]),
            Step::new("Destroy the target on the left.")
                .say(
                    "The turret can turn all the way around. Lock the target on the left and hold \
                     {key:fire}.",
                )
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .open([
                    target("beside", "Target Beside", at(-680.0, 70.0, 40.0))
                        .turned(Quat::from_rotation_y(1.5))
                        .spawn(),
                ])
                .at("beside", "LEFT")
                .on(EventConfig::OnDefeated, [entity("beside")])
                .then(
                    "The turret only fires when it points at the target. It needs time to turn.",
                ),
            Step::new("Roll the ship and destroy the target below.")
                .say(
                    "The last target is below you, and your own ship blocks the turret. Leave combat \
                     mode, roll the ship with {key:roll_left}, then lock the target and fire.",
                )
                .hint(HINT_ROLL)
                .hint(HINT_AIM)
                .open([
                    target("below", "Target Below", at(50.0, -680.0, -140.0))
                        .turned(Quat::from_rotation_x(1.4))
                        .spawn(),
                ])
                .at("below", "BELOW")
                .on(EventConfig::OnDefeated, [entity("below")]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some(
                "Good job, Cadet. Turrets have a limited arc and cannot fire in every direction. \
                 Turn or roll your ship to help them.",
            ),
        ),
    }
}

/// "Reloading": a gun with a short magazine, and two plates.
fn reload(assets: &BaseContentAssets) -> Practice {
    let mut stage = vec![
        Pilot::new(TRAINING_PICKET_SHIP_ID, GUNNER)
            .key(TRAINER_GUN, guns())
            .patch(TRAINER_GUN, turret_magazine(120))
            .carry(items::PDC_ROUND, 1_200)
            .spawn(),
        target("first_plate", "Practice Plate", at(-90.0, 20.0, -520.0)).spawn(),
        field(
            &assets.asteroid_texture,
            "magazine_rock_",
            RockType::Stone,
            30,
            (14.0, 46.0),
            at(-2_000.0, -1_200.0, -3_200.0),
            at(2_000.0, 1_200.0, -1_400.0),
        ),
    ];
    stage.extend(light("practice_reload", at(0.0, 0.0, -500.0), 110.0, DUSK));

    Practice {
        id: PRACTICE_RELOAD_ID,
        name: "Reloading",
        description: "A gun with a short magazine: shoot, wait, shoot again.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Reloading lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_AIM, HINT_RADAR, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 150.0,
                height: 60.0,
                from: 160.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn about reloading.",
                "This gun holds 120 rounds. Sounds like a lot? It's two seconds.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Destroy the first plate.")
                .say("Lock the first plate, shoot it and watch the ammo next to your gun.")
                .hint(HINT_RADAR)
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .at("first_plate", "PLATE 1")
                .on(EventConfig::OnDefeated, [entity("first_plate")])
                .then("Did you see the ammo? It shows what is left in the gun."),
            // The gun can be full again before this task is up, so the task
            // empties it first.
            Step::new("Empty the gun, then let it reload.")
                .say(
                    "Hold {key:combat_stance} and {key:fire} until the gun is empty. Then release \
                     {key:fire} and wait. The gun only reloads when you stop firing.",
                )
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .on(EventConfig::OnReloaded, [entity(ID_TRAINER)])
                .then("The rounds come from your inventory. Buy more before you run out."),
            Step::new("Destroy the second plate.")
                .say("Now lock the second plate and destroy it.")
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .open([target("second_plate", "Practice Plate", at(150.0, 40.0, -560.0)).spawn()])
                .at("second_plate", "PLATE 2")
                .on(EventConfig::OnDefeated, [entity("second_plate")]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some("Good job, Cadet. Stop firing when you can, so your gun has time to reload."),
        ),
    }
}

/// "Your first fight": one raider with a pilot in it, as strong as the player's ship.
fn duel(assets: &BaseContentAssets) -> Practice {
    const RIVAL: &str = "rival";
    // Twice as far from the start as the armed rival keeps, so the zone does
    // not cut a normal fight short.
    const FIGHT_ZONE: &str = "fight_zone";
    const FIGHT_ZONE_RADIUS: f32 = 3_500.0;
    // 1 while the player is out of the zone.
    const PLAYER_OUT: &str = "player_out";
    // 1 while the rival is out of the zone.
    const RIVAL_OUT: &str = "rival_out";
    let rival_returns = || {
        EventActionConfig::MoveShipTo(MoveShipToActionConfig {
            order: "rival_returns".to_string(),
            ship: RIVAL.to_string(),
            position: at(300.0, 90.0, -800.0),
            arrival_standoff: Some(Meters(100.0)),
        })
    };
    let mut stage = vec![
        Pilot::new(INTERCEPTOR_SHIP_ID, GUNNER)
            .key("pdc_port", guns())
            .key("pdc_starboard", guns())
            .carry(items::PDC_ROUND, 6_000)
            .spawn(),
        Hull::new(
            RIVAL,
            "Sour Grace",
            RAIDER_SHIP_ID,
            // Beyond the reach of its guns, so there is time to read and lock.
            at(680.0, 200.0, -2_300.0),
        )
        // A quarter of the damage of a real gun: a pilot who stands still in
        // a first fight must live long enough to win it.
        .patch("pdc_port", turret_damage(1.0))
        .patch("pdc_starboard", turret_damage(1.0))
        .crewed()
        .carry(items::PDC_ROUND, 1_500)
        .spawn(),
        field(
            &assets.asteroid_texture,
            "duel_rock_",
            RockType::Carbon,
            26,
            (30.0, 80.0),
            at(-3_500.0, -1_800.0, -5_500.0),
            at(3_500.0, -600.0, 1_500.0),
        ),
        world(
            "duel_world",
            "Red Sister",
            PlanetType::DustWorld,
            91,
            1_900.0,
            100.0,
            at(-3_800.0, 1_200.0, -5_400.0),
        ),
        area(FIGHT_ZONE, Meters3::ZERO, FIGHT_ZONE_RADIUS),
        set_number(PLAYER_OUT, 0.0),
        set_number(RIVAL_OUT, 0.0),
    ];
    stage.extend(light("practice_duel", at(0.0, 0.0, -1_500.0), 160.0, DUSK));

    Practice {
        id: PRACTICE_DUEL_ID,
        name: "Your first fight",
        description: "Fight one light raider that shoots back.",
        lost: "Sour Grace got you. Shake it off and try again.",
        won: "Your first fight lesson complete.",
        world: void(&[]),
        keys: &[
            HINT_LOOK, HINT_DRIVE, HINT_ROLL, HINT_STOP, HINT_RADAR, HINT_AIM, HINT_FIRE,
        ],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 540.0,
                height: 130.0,
                from: 2.0,
                sweep: -18.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to fight a drone that fights \
                 back.",
                "Breathe, you know everything you need.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("Lock the Sour Grace.")
                .say("It still sits there. Raise your weapons and get a lock, right now.")
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .at(RIVAL, "SOUR GRACE")
                .on(EventConfig::OnCombatLockStart, [trainer_at(RIVAL)]),
            Step::new("Win the fight.")
                .say("Here it comes! Stay locked, keep moving and don't let go of {key:fire}")
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .open([wake_drone(RIVAL)])
                .remember_outcome(EventConfig::OnDefeated, RIVAL),
        ],
        // A rival that lost its guns runs. A pilot who stands still cannot
        // follow it, so it comes back through the range of the player's guns
        // when it leaves the zone, or when the player returns to the zone
        // before it. A rival that follows the player out keeps fighting.
        asides: vec![
            always(
                EventConfig::OnExit,
                vec![entity_pair(FIGHT_ZONE, ID_TRAINER)],
                vec![set_number(PLAYER_OUT, 1.0)],
            ),
            always(
                EventConfig::OnEnter,
                vec![entity_pair(FIGHT_ZONE, ID_TRAINER)],
                vec![set_number(PLAYER_OUT, 0.0)],
            ),
            always(
                EventConfig::OnExit,
                vec![entity_pair(FIGHT_ZONE, RIVAL)],
                vec![set_number(RIVAL_OUT, 1.0)],
            ),
            always(
                EventConfig::OnEnter,
                vec![entity_pair(FIGHT_ZONE, RIVAL)],
                vec![set_number(RIVAL_OUT, 0.0)],
            ),
            always(
                EventConfig::OnExit,
                vec![
                    entity_pair(FIGHT_ZONE, RIVAL),
                    number_equals(PLAYER_OUT, 0.0),
                ],
                vec![rival_returns()],
            ),
            // The player comes back and the rival is still out.
            always(
                EventConfig::OnEnter,
                vec![
                    entity_pair(FIGHT_ZONE, ID_TRAINER),
                    number_equals(RIVAL_OUT, 1.0),
                ],
                vec![rival_returns()],
            ),
        ],
        fails: vec![(
            "target_gone_before_lock",
            (
                EventConfig::OnDefeated,
                vec![entity(RIVAL), number_less_than(VAR_STEP, 1.5)],
            ),
            "Too early! Lock the Sour Grace first, then shoot. Starting again.",
        )],
        endings: Ending::after(
            VICTORY_EXPLOSION_DELAY_SECS,
            Some(
                "You did it! Your hands are shaking, aren't they? That's \
                 normal. Good fight, Cadet.",
            ),
        ),
    }
}
