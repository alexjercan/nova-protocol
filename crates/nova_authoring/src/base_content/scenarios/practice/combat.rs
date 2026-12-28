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

/// Raise your weapons and break three plates.
pub(crate) const PRACTICE_FIRE_ID: &str = "base/practice_fire";
/// Take a red lock on a moving barge and let the guns lead it.
pub(crate) const PRACTICE_LOCK_ID: &str = "base/practice_lock";
/// Lock a warship from far away, then a small buoy from closer.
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

/// "First shots": three plates close by, and no lock to help.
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
        target("plate_ahead", "Old Door", at(30.0, 20.0, -480.0)).spawn(),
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
        description: "Raise your weapons and break three plates.",
        lost: "Your ship was destroyed. Starting again.",
        won: "First shots lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_AIM, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "plate_ahead",
                radius: 260.0,
                height: 60.0,
                from: 150.0,
                sweep: 90.0,
            },
            says: vec![
                "Welcome Cadet, somebody left you guns today. In this drill you will learn \
                        how to use them. On doors. Nobody lives there.",
            ],
        },
        steps: vec![
            Step::new("Raise your weapons.")
                .say(
                    "Hold {key:combat_stance} to raise your weapons. Lowered guns don't shoot, \
                      no matter how hard you press.",
                )
                .hint(HINT_AIM)
                .held(1.0, "scenario.view == \"combat\"")
                .then("See the guns come out? Now they follow your {look}."),
            Step::new("Destroy the door ahead.")
                .say("Keep holding it, put the door ahead in the middle of your screen and hold {key:fire}")
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .at("plate_ahead", "DOOR 1")
                .remember_outcome(EventConfig::OnDefeated, "plate_ahead")
                .then("Knock knock! Two more, one on each side."),
            Step::new("Destroy the door on the left.")
                .say("The left one. You don't have to turn the ship, the guns turn for you.")
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .open([target("plate_left", "Old Door", at(-430.0, 90.0, -420.0))
                    .turned(Quat::from_rotation_y(0.8))
                    .spawn()])
                .at("plate_left", "DOOR 2")
                .on(EventConfig::OnDefeated, [entity("plate_left")]),
            Step::new("Destroy the door on the right.")
                .say("And the right one.")
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .open([target("plate_right", "Old Door", at(460.0, -60.0, -380.0))
                    .turned(Quat::from_rotation_y(-0.9))
                    .spawn()])
                .at("plate_right", "DOOR 3")
                .on(EventConfig::OnDefeated, [entity("plate_right")]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some("No doors left. Not bad for day one, Cadet.")),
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
        description: "Take a red lock on a moving barge and let the guns lead it.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Lock and shoot lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_RADAR, HINT_AIM, HINT_FIRE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: "barge",
                radius: 240.0,
                height: 70.0,
                from: 20.0,
                sweep: 100.0,
            },
            says: vec![
                "Welcome Cadet, that's the Rusty Duck. Nobody on board, all on autopilot. \
                        In this drill you will learn how to hit something that moves.",
            ],
        },
        steps: vec![
            Step::new("Raise your weapons and lock the Rusty Duck.")
                .say(
                    "Hold {key:combat_stance}, point at the Duck and hold {key:radar_hold} until \
                      the red lock closes.",
                )
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .at("barge", "RUSTY DUCK")
                .on(EventConfig::OnCombatLockStart, [trainer_at("barge")])
                .then(
                    "Locked. Now your guns know how fast it goes and they aim ahead of it. You \
                       don't have to.",
                ),
            Step::new("Shoot the Rusty Duck out of the fight.")
                .say("Now just hold {key:fire} and enjoy.")
                .hint(HINT_AIM)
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
            "Too early! Lock the Rusty Duck first, then shoot. Starting again.",
        )],
        endings: Ending::plain(Some(
            "Duck season is over. Lock first, then shoot, and you save a \
                                     lot of ammo.",
        )),
    }
}

/// "Big and small": a warship far away answers at once, and a small buoy at the same range does
/// not.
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
        Block::new(
            "spy_buoy",
            "Spy Buoy",
            LIGHT_HULL_SECTION_ID,
            IVec3::ONE,
            at(-3_400.0, -500.0, -11_600.0),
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
        description: "Lock a warship from far away, then a small buoy from closer.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Big and small lesson complete.",
        world: void(&[]),
        keys: &[HINT_LOOK, HINT_DRIVE, HINT_STOP, HINT_RADAR],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 170.0,
                height: 50.0,
                from: 160.0,
                sweep: 90.0,
            },
            says: vec![
                "Welcome Cadet, two things float around out there, more than ten \
                        kilometers away. One is big, one is tiny. Let's find them.",
            ],
        },
        steps: vec![
            Step::new("Lock the Old Bastion.")
                .say("The Old Bastion is a dead warship. Point at it and hold {key:radar_hold}")
                .hint(HINT_RADAR)
                .at("far_warship", "OLD BASTION")
                .on(EventConfig::OnTravelLockStart, [trainer_at("far_warship")])
                .then("Easy, right? Big ships are loud. Your radar hears them from very far away."),
            Step::new("Get closer and lock the spy buoy.")
                .say(
                    "Now the spy buoy. It's tiny, so you won't get it from here. Fly to it and \
                      try {key:radar_hold} again on the way.",
                )
                .hint(HINT_DRIVE)
                .hint(HINT_RADAR)
                .at("spy_buoy", "SPY BUOY")
                .on(EventConfig::OnTravelLockStart, [trainer_at("spy_buoy")]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Got it! No lock? Get closer. And remember, small ships hide \
                                     the same way from you.",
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
                around: "bystander",
                radius: 420.0,
                height: 120.0,
                from: -30.0,
                sweep: 70.0,
            },
            says: vec![
                "Welcome Cadet, two raider drones hide next to a freighter that did \
                        nothing wrong. You know where this is going.",
            ],
        },
        steps: vec![
            Step::new("Destroy both red drones. Do not hit the freighter.")
                .say(
                    "Red triangle, shoot. Grey triangle, don't. Take your time, your bullets hit \
                      whatever is in the way.",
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
            "You hit the freighter! They only wanted to go home. Look at the triangle first.",
        )],
        endings: Ending::plain(Some(
            "Both drones gone, and the freighter didn't even notice. \
                                     Perfect.",
        )),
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
                "Welcome Cadet, this old hauler has one gun, up there on its back. You get \
                        three targets, one after the other. Let's see what it can reach.",
            ],
        },
        steps: vec![
            Step::new("Destroy the target above.")
                .say("Start with the one above you. Raise the gun, look up, lock it and hold {key:fire}")
                .hint(HINT_RADAR)
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .at("above", "ABOVE")
                .on(EventConfig::OnDefeated, [entity("above")]),
            Step::new("Destroy the target on the left.")
                .say(
                    "Now the one on your left. The gun turns all the way around, let it do the \
                      work.",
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
                    "A gun waits until it really points at the target. No shots yet? It's still \
                       turning.",
                ),
            Step::new("Roll the ship and destroy the target below.")
                .say(
                    "The last one is under your belly, and the gun can't see through the floor. \
                      Roll the ship over with {key:roll_left}, then shoot.",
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
        endings: Ending::plain(Some("There you go. If a gun is quiet, show it the target.")),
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
                "Welcome Cadet, this gun holds only 120 rounds. Sounds like a lot? It's \
                        two seconds.",
            ],
        },
        steps: vec![
            Step::new("Destroy the first plate.")
                .say("Lock the first plate, shoot it and watch the ring next to your gun.")
                .hint(HINT_RADAR)
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .at("first_plate", "PLATE 1")
                .on(EventConfig::OnDefeated, [entity("first_plate")])
                .then("Did you see the ring? It shows what is left in the gun."),
            // The gun can be full again before this task is up, so the task
            // empties it first.
            Step::new("Empty the gun, then let it reload.")
                .say(
                    "Raise it again and hold {key:fire} until nothing comes out. Then let go and \
                      wait. The gun only reloads when you leave it alone.",
                )
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .on(EventConfig::OnReloaded, [entity(ID_TRAINER)])
                .then(
                    "Reloaded! Those rounds came out of your inventory, so don't forget to buy \
                       more.",
                ),
            Step::new("Destroy the second plate.")
                .say("Now the second plate. Short bursts!")
                .hint(HINT_AIM)
                .hint(HINT_FIRE)
                .open([target("second_plate", "Practice Plate", at(150.0, 40.0, -560.0)).spawn()])
                .at("second_plate", "PLATE 2")
                .on(EventConfig::OnDefeated, [entity("second_plate")]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Shoot a little, wait a little. The ones who never let go are \
                                     the first to run dry.",
        )),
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
            at(500.0, 150.0, -1_700.0),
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
                around: RIVAL,
                radius: 260.0,
                height: 70.0,
                from: 200.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome Cadet, no more doors and ducks. The pilot of the Sour Grace \
                        shoots back. Breathe, you know everything you need.",
            ],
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
        endings: Ending::plain(Some(
            "You did it! Your hands are shaking, aren't they? That's \
                                     normal. Good fight, Cadet.",
        )),
    }
}
