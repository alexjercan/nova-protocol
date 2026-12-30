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
            "Old Sentry",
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
        description: "Take damage from an old sentry, then repair your ship.",
        lost: "Your ship was destroyed. Starting again.",
        won: "Repair lesson complete.",
        world: void(&[InterfaceFeatureType::Hull]),
        keys: &[HINT_INTERFACE, HINT_LOOK],
        watches: vec![],
        stage,
        opening: Opening {
            shot: Shot::Orbit {
                around: ID_TRAINER,
                radius: 410.0,
                height: 105.0,
                from: -7.0,
                sweep: 13.0,
            },
            says: vec!["Welcome, Cadet. In this lesson, you will learn how to repair your ship."],
            during: vec![],
        },
        steps: vec![
            Step::new("Wait until the sentry hits your ship.")
                .say(
                    "The old sentry ahead will fire weak rounds at your ship. Wait until it hits \
                     you.",
                )
                // The player reads the line before the first round.
                .open([sequence(
                    "sentry_wakes",
                    vec![step(6.0, vec![wake_drone(SENTRY)])],
                )])
                .on(EventConfig::OnDamage, [entity(ID_TRAINER)])
                .then("Your ship is damaged. Now you can repair it."),
            Step::new("In Hull, repair a damaged section.")
                .say(
                    "Open Hull with {key:interface_toggle}. Yellow sections are damaged. Select one and \
                     press {key:hull_repair} to repair it. Repairs use hull plates.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnRepaired, [entity(ID_TRAINER)]),
        ],
        asides: vec![],
        fails: vec![],
        endings: Ending::plain(Some(
            "Good job, Cadet. Keep hull plates in your cargo, so you can repair your ship during \
             flight.",
        )),
    }
}

/// "A key for your gun": a gun that has no key.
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
        description: "Give a gun a key, then fire it with that key.",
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
                "Welcome, Cadet. In this lesson, you will learn how to rebind sections.",
                "This ship has a new gun, but the gun has no key.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("In Hull, give PDC-1 a key.")
                .say(
                    "Open Hull with {key:interface_toggle} and select the gun, PDC-1. Press Rebind, \
                     then press the key you want to use.",
                )
                .hint(HINT_INTERFACE)
                .on(EventConfig::OnSectionBound, [entity(ID_TRAINER)])
                .then("That key now fires the gun."),
            Step::new("Destroy the scrap plate with your new key.")
                .say(
                    "Now try it on the scrap plate. Hold {key:combat_stance} to aim, lock the plate \
                     with {key:radar_hold}, and hold your new key.",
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
            "Good job, Cadet. You can give each gun its own key, or use one key for all of them.",
        )),
    }
}

/// "Adding a part at a station": a second docking port for a freighter.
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
        name: "Adding a part at a station",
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
                radius: 620.0,
                height: 165.0,
                from: -124.0,
                sweep: 14.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to add sections at a station.",
                "Your ship has one docking port. You will add a second one.",
            ],
            during: vec![],
        },
        steps: vec![
            Step::new("DOCK with the station.")
                .say("You need a station to add a section, so dock with it first.")
                .hint(HINT_RADAR)
                .hint(HINT_RCS)
                .hint(HINT_DOCK)
                .at(REFIT.station, "STATION")
                .on(EventConfig::OnDocked, [trainer_at(REFIT.station)]),
            Step::new("In Hull, open Catalogue and place a docking port.")
                .say("Open Hull with {key:interface_toggle} and select Catalogue. Choose the docking \
                     port and press Place.")
                .hint(HINT_INTERFACE)
                .on(
                    EventConfig::OnAdded,
                    [entity(ID_TRAINER), field_is("part", PORT)],
                )
                .then("Your ship now has a second docking port. You can use it right away."),
        ],
        asides: vec![nudge(
            "how_it_fits",
            2,
            (EventConfig::OnInterfaceOpened, vec![]),
            "Move the docking port over your ship. Green fits, red does not. Press \
             {key:hull_part_socket} to turn it. The port must point away from the ship. \
             Click to place it.",
        )],
        fails: vec![REFIT.edge()],
        endings: Ending::plain(Some(
            "Good job, Cadet. Dock at a station when you want to add more sections.",
        )),
    }
}

/// "Call SOS": five weak drives and one torpedo that hits them in the opening
/// scene.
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
            BREAKDOWN.off(7_000.0, 150.0),
        )
        .patched_tube("tube", IVec3::new(1, 0, 0), warhead)
        .side(Allegiance::Enemy)
        .spawn(),
    ];
    stage.extend(BREAKDOWN.light("practice_rescue", 0.0, COLD));
    Practice {
        id: PRACTICE_RESCUE_ID,
        name: "Call SOS",
        description: "A torpedo destroys all your thrusters. Call for rescue.",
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
                // From the bow round to the side, so the torpedo that comes in
                // at the tail is in the picture.
                from: 140.0,
                sweep: -70.0,
            },
            says: vec![
                "Welcome, Cadet. In this lesson, you will learn how to call for rescue.",
                "You need it when your ship has no working thrusters and cannot fly.",
            ],
            // In the scene, so the controls come back after the hit.
            during: vec![(
                2.0,
                EventActionConfig::ForceTorpedoFire(ForceTorpedoFireActionConfig {
                    ship: TUBE.to_string(),
                    section: "tube".to_string(),
                    target: ID_TRAINER.to_string(),
                }),
            )],
        },
        steps: vec![Step::new("In Hull, press Call SOS. Then wait.")
            .say(
                "A torpedo destroyed all your thrusters. Press {key:interface_toggle}, open Hull, \
                     and press Call SOS. Help comes after 20 seconds.",
            )
            .hint(HINT_INTERFACE)
            .on(
                EventConfig::OnCreditsChanged,
                [entity(ID_TRAINER), field_is("cause", "Rescue")],
            )],
        asides: vec![],
        fails: vec![BREAKDOWN.edge()],
        endings: Ending::plain(Some(
            "A station brought your ship in and repaired it, so you can fly again. A rescue costs \
             credits.",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The torpedo of Call SOS leaves in the opening scene, and the player
    /// cannot skip that scene: a skip would give the thrusters back, and say
    /// they are gone, before the hit.
    #[test]
    fn the_torpedo_of_call_sos_flies_in_a_scene_the_player_cannot_skip() {
        let scenario = rescue().build("self://unused.ktx2".to_string().into());
        let fires = |action: &EventActionConfig| {
            let mut found = false;
            action.walk(&mut |action| {
                found |= matches!(action, EventActionConfig::ForceTorpedoFire(_));
            });
            found
        };
        let firing: Vec<_> = scenario
            .events
            .iter()
            .flat_map(|event| &event.actions)
            .filter(|action| fires(action))
            .collect();
        let [EventActionConfig::Cinematic(opening)] = firing[..] else {
            panic!("one scene fires the torpedo: {firing:?}");
        };
        assert!(!opening.skippable);
    }
}
