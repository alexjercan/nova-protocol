//! The practice levels of HULL AND SHIP: mend it, give a gun a key, bolt a new
//! part on, and call for help when nothing works any more.

use nova_ship::prelude::{SectionConfigPatch, SectionKindPatch, TorpedoSectionConfigPatch};

use super::*;
use crate::base_content::{
    items,
    scenarios::{
        staging::{
            level::void,
            stage::*,
            world::{BREAKDOWN, REFIT},
        },
        tutorial::range::{trainer_at, wake_drone},
        HINT_DOCK, HINT_RADAR, HINT_RCS, HINT_STOP,
    },
    ships::*,
    BaseContentAssets,
};

/// Fit plates on a hull that a sentry shot at.
pub(crate) const PRACTICE_REPAIR_ID: &str = "base/practice_repair";
/// Give a gun without a key a key.
pub(crate) const PRACTICE_REBIND_ID: &str = "base/practice_rebind";
/// Fit a second docking port on a freighter.
pub(crate) const PRACTICE_REFIT_ID: &str = "base/practice_refit";
/// Lose every drive and call a rescue.
pub(crate) const PRACTICE_RESCUE_ID: &str = "base/practice_rescue";

pub(super) fn levels(assets: &BaseContentAssets) -> Vec<Practice> {
    vec![repair(assets), rebind(assets), refit(), rescue()]
}

/// "Fixing your ship": an old sentry makes the marks.
fn repair(assets: &BaseContentAssets) -> Practice {
    const SENTRY: &str = "old_sentry";
    // An AI gun opens fire while it still turns and keeps a fifth of its rounds
    // back, so a short magazine can miss with all of them.
    let mut weak = turret_magazine(120);
    if let Some(SectionKindPatch::Turret(turret)) = &mut weak.config.kind {
        // Enough to mark a plate, too little to break one.
        turret.bullet_damage = Some(1.5);
    }
    let mut stage = vec![
        Pilot::new(LIGHT_FREIGHTER_SHIP_ID, NO_VERBS)
            .carry(items::HULL_PLATE, 20)
            .spawn(),
        Block::new(
            SENTRY,
            "Grumpy",
            REINFORCED_HULL_SECTION_ID,
            IVec3::new(3, 1, 3),
            at(260.0, 90.0, -760.0),
        )
        .part("bridge", IVec3::ONE - IVec3::Y, BASIC_CONTROLLER_SECTION_ID)
        .patched_gun("gun", IVec3::new(1, 0, 2), weak)
        .side(Allegiance::Neutral)
        .flown_by(AIControllerConfig {
            leash: Some(Meters(200.0)),
            ..Default::default()
        })
        .spawn(),
        field(
            &assets.asteroid_texture,
            "repair_rock_",
            RockType::Metal,
            30,
            (16.0, 52.0),
            at(-2_400.0, -1_300.0, -4_200.0),
            at(2_400.0, 1_300.0, -1_600.0),
        ),
    ];
    stage.extend(light("practice_repair", at(0.0, 0.0, -400.0), 65.0, DUSK));
    Practice {
        id: PRACTICE_REPAIR_ID,
        name: "Fixing your ship",
        description: "Let a grumpy old sentry scratch your ship, then fix it.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Repair lesson complete.",
        world: void(&[InterfaceFeatureType::Hull]),
        keys: &[HINT_INTERFACE, HINT_LOOK],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: SENTRY,
                radius: 240.0,
                height: 70.0,
                from: 20.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome Cadet, this is Grumpy, an old sentry. It shoots at everybody. Lucky for \
                 us, it's almost out of bullets.",
            ],
        },
        steps: vec![
            Step::new("Hold still and get scratched.")
                .say("We need something to fix, so just sit there. It won't hurt. Much.")
                // The player reads the line before the first round.
                .open([sequence(
                    "sentry_wakes",
                    vec![step(6.0, vec![wake_drone(SENTRY)])],
                )])
                .on(EventConfig::OnDamage, [entity(ID_TRAINER)])
                .then("Ouch! That'll leave a mark. Good, now we have work."),
            Step::new("In Hull, repair a damaged section.")
                .say(
                    "Open the interface and go to Hull. Yellow parts are damaged. Click one, then \
                     press {key:hull_repair} to fix it.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnRepaired, [entity(ID_TRAINER)]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Good as new! That's what hull plates are for, so always carry a few.",
        )),
    }
}

/// "A key for your gun": the yard forgot one.
fn rebind(assets: &BaseContentAssets) -> Practice {
    const TARGET: &str = "scrap_target";
    let mut stage = vec![
        Pilot::new(
            SALVAGE_HAULER_SHIP_ID,
            ShipCapabilities {
                stop_enabled: true,
                lock_enabled: true,
                ..NO_VERBS
            },
        )
        .carry(items::PDC_ROUND, 2_000)
        .spawn(),
        training_station(STATION, "Training Station", at(620.0, 80.0, -700.0)),
        field(
            &assets.asteroid_texture,
            "rebind_rock_",
            RockType::Carbon,
            26,
            (14.0, 44.0),
            at(-2_200.0, -1_300.0, -3_800.0),
            at(2_200.0, 1_300.0, -1_500.0),
        ),
    ];
    stage.extend(light("practice_rebind", at(0.0, 0.0, -400.0), 150.0, DUSK));
    Practice {
        id: PRACTICE_REBIND_ID,
        name: "A key for your gun",
        description: "The new gun has no key. Give it one and try it out.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Key lesson complete.",
        world: void(&[InterfaceFeatureType::Hull]),
        keys: &[
            HINT_INTERFACE,
            HINT_LOOK,
            HINT_DRIVE,
            HINT_STOP,
            HINT_RADAR,
            HINT_AIM,
        ],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 200.0,
                height: 90.0,
                from: 200.0,
                sweep: 100.0,
            },
            says: vec![
                "Welcome Cadet, the guys at the yard put a brand new gun on your ship. And then \
                 they forgot to connect it.",
            ],
        },
        steps: vec![
            Step::new("In Hull, give PDC-1 a key.")
                .say(
                    "In Hull, click the gun, it's called PDC-1. Press Rebind, then press any key \
                     you like. That's its trigger from now on.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnSectionBound, [entity(ID_TRAINER)])
                .then("Connected. That was easy, wasn't it? Somebody at the yard owes me a drink."),
            Step::new("Destroy the scrap plate with your new key.")
                .say(
                    "Now try it on that plate. Hold {key:combat_stance} to raise the gun, lock the \
                     plate with {key:radar_hold}, and use YOUR key.",
                )
                .hint(HINT_AIM)
                .hint(HINT_RADAR)
                .open([target(TARGET, "Scrap Plate", at(-60.0, 130.0, -650.0)).spawn()])
                .at(TARGET, "SCRAP PLATE")
                .on(EventConfig::OnDefeated, [entity(TARGET)]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "It works! You can give every gun its own key, or put them all on one.",
        )),
    }
}

/// "Adding a part to your ship": a second door for a freighter.
fn refit() -> Practice {
    const PORT: &str = "base/docking_port_section";
    let mut pilot = Pilot::new(
        LIGHT_FREIGHTER_SHIP_ID,
        ShipCapabilities {
            stop_enabled: true,
            lock_enabled: true,
            rcs_enabled: true,
            dock_enabled: true,
            ..NO_VERBS
        },
    );
    pilot.credits = 80_000;
    let mut stage = vec![REFIT.moored(pilot).spawn()];
    stage.extend(REFIT.light("practice_refit", 75.0, NOON));
    Practice {
        id: PRACTICE_REFIT_ID,
        name: "Adding a part",
        description: "Put a second docking port on your ship at a station.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Refit lesson complete.",
        world: REFIT.world(&[InterfaceFeatureType::Hull, InterfaceFeatureType::Refit]),
        keys: &[
            HINT_INTERFACE,
            HINT_LOOK,
            HINT_DRIVE,
            HINT_ROLL,
            HINT_STOP,
            HINT_RCS,
            HINT_RADAR,
            HINT_DOCK,
        ],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 190.0,
                height: 70.0,
                from: 10.0,
                sweep: 120.0,
            },
            says: vec![
                "Welcome Cadet, your ship has one door. One! Today we put in a second one, and \
                 I'm paying.",
            ],
        },
        steps: vec![
            Step::new("DOCK with the station.")
                .say("Big parts need a station. That one's fine, so dock with it.")
                .hint(HINT_RADAR)
                .hint(HINT_RCS)
                .hint(HINT_DOCK)
                .at(REFIT.station, "STATION")
                .on(EventConfig::OnDocked, [trainer_at(REFIT.station)]),
            Step::new("In Hull, open Catalogue and place a docking port.")
                .say("Go to Hull, then Catalogue. Pick the docking port and press Place.")
                .hint(HINT_INTERFACE)
                .on(
                    EventConfig::OnAdded,
                    [entity(ID_TRAINER), field_is("part", PORT)],
                )
                .then("Look at that, a second door! It works right away."),
        ],
        asides: vec![nudge(
            "how_it_fits",
            2,
            (EventConfig::OnInterfaceOpened, vec![]),
            "Got the part? Move it over your ship. Green fits, red doesn't. \
             {key:hull_part_socket} turns it, because a door has to look outside.",
        )],
        fails: vec![REFIT.edge()],
        endings: Ending::plain(Some(
            "Now you can have two visitors at once. Look at you, so popular!",
        )),
    }
}

/// "Help!": five weak drives and one torpedo tube behind them.
fn rescue() -> Practice {
    const TUBE: &str = "old_grudge";
    // The blast ends the weakened drives and no other section.
    let warhead = SpaceshipSectionConfigPatch {
        config: SectionConfigPatch {
            kind: Some(SectionKindPatch::Torpedo(TorpedoSectionConfigPatch {
                blast_damage: Some(20.0),
                ..Default::default()
            })),
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pilot = BREAKDOWN.inbound(Pilot::new(LIGHT_FREIGHTER_SHIP_ID, NO_VERBS), 6_000.0, 0.0);
    for drive in [
        "main_drive",
        "drive_port_dorsal",
        "drive_starboard_dorsal",
        "drive_port_ventral",
        "drive_starboard_ventral",
    ] {
        pilot = pilot.patch(drive, section_health(1.0));
    }
    pilot.credits = 20_000;
    let mut stage = vec![
        pilot.spawn(),
        // Behind the tail, where the drives are.
        Block::new(
            TUBE,
            "Old Grudge",
            REINFORCED_HULL_SECTION_ID,
            IVec3::new(3, 1, 3),
            BREAKDOWN.off(7_800.0, 150.0),
        )
        .patched_tube("tube", IVec3::new(1, 0, 0), warhead)
        .side(Allegiance::Enemy)
        .spawn(),
    ];
    stage.extend(BREAKDOWN.light("practice_rescue", 0.0, COLD));
    Practice {
        id: PRACTICE_RESCUE_ID,
        name: "Help!",
        description: "All thrusters are gone. Call for help and get towed home.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Rescue lesson complete.",
        world: BREAKDOWN.world(&[InterfaceFeatureType::Hull]),
        keys: &[HINT_INTERFACE, HINT_LOOK, HINT_DRIVE],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 210.0,
                height: 60.0,
                from: 340.0,
                sweep: 110.0,
            },
            says: vec![
                "Welcome Cadet, today we break your ship. On purpose. You'll thank me later, I \
                 promise.",
            ],
        },
        steps: vec![
            Step::new("Wait for the torpedo.")
                .say("Somebody behind you has an old torpedo with your name on it. Just wait.")
                .open([sequence(
                    "tube_wakes",
                    vec![step(
                        6.0,
                        vec![EventActionConfig::ForceTorpedoFire(
                            ForceTorpedoFireActionConfig {
                                ship: TUBE.to_string(),
                                section: "tube".to_string(),
                                target: ID_TRAINER.to_string(),
                            },
                        )],
                    )],
                )])
                .on(EventConfig::OnDamage, [entity(ID_TRAINER)])
                .then("Boom. All your thrusters are gone. Try to fly, I dare you."),
            Step::new("In Hull, press Call SOS. Then wait.")
                .say(
                    "Don't panic. Press {key:interface_toggle}, it opens right on Hull, and press \
                     Call SOS. Somebody will come in 20 seconds.",
                )
                .hint(HINT_INTERFACE)
                .on(
                    EventConfig::OnCreditsChanged,
                    [entity(ID_TRAINER), field_is("cause", "Rescue")],
                ),
        ],
        asides: vec![],
        fails: vec![BREAKDOWN.edge()],
        endings: Ending::plain(Some(
            "They got you to a station and fixed one thruster. Not for free, but better than \
             walking.",
        )),
    }
}
