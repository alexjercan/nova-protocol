//! The asteroid-weave main-menu backdrop: an AI ship threads a dense rock
//! band on patrol waypoints, steering around whatever the scatter placed.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_scenario::prelude::*;

use super::shared::{backdrop_beacon, backdrop_camera, backdrop_rig, planetoid_glow};
use crate::base_content::{scenarios::SCATTER_SEED, ships};

/// The flying hull, and the scatter prefix the rock band takes.
const RUNNER_ID: &str = "weave_runner";
const ROCK_ID_PREFIX: &str = "weave_rock_";
/// The timer keys: the rotation limit this endless scene carries, and the
/// aftermath drift when the runner is lost.
const TIMER_ROTATE: &str = "weave_rotate";
const TIMER_RESET: &str = "weave_reset";

/// The circuit's center, nudged left of the frame center: the menu panel
/// owns the right half of the shot, so the loop leans into the open side.
const LOOP_CENTER: Meters3 = Meters3::new(-400.0, 0.0, 0.0);

/// The patrol circuit: TEN waypoints on a 1.4 km ring around [`LOOP_CENTER`],
/// over the rock band (radius band 1,000-1,900 m, centres y -600..-280 m).
/// The marks sit alternately above and below the band, so every ~1.44 km leg
/// dives through it and the pilot, not the author, does the dodging.
///
/// No mark may sit inside a rock's GOTO clearance: the meshed rock radius
/// (47-141 m here, well past the authored 10-30 m) plus about 360 m of tug
/// radius, avoidance margin and hysteresis. The planner moves such a goal to
/// the clearance edge, but the patrol measures arrival at the authored mark,
/// so the tug parks at the edge and never takes the next leg. Mid-band, every
/// point is inside some clearance. With the seeded scatter, a high mark at
/// +100 m and a low mark at -1,050 m each clear every rock by at least 77 m.
/// Recheck both heights when the scatter, its seed, or the rock sizes change.
const WEAVE_LOOP: [Meters3; 10] = [
    Meters3::new(1_000.0, WEAVE_HIGH, 0.0),
    Meters3::new(733.0, WEAVE_LOW, 823.0),
    Meters3::new(33.0, WEAVE_HIGH, 1_331.0),
    Meters3::new(-833.0, WEAVE_LOW, 1_331.0),
    Meters3::new(-1_533.0, WEAVE_HIGH, 823.0),
    Meters3::new(-1_800.0, WEAVE_LOW, 0.0),
    Meters3::new(-1_533.0, WEAVE_HIGH, -823.0),
    Meters3::new(-833.0, WEAVE_LOW, -1_331.0),
    Meters3::new(33.0, WEAVE_HIGH, -1_331.0),
    Meters3::new(733.0, WEAVE_LOW, -823.0),
];
/// The heights of the marks over and under the band, metres.
const WEAVE_HIGH: f32 = 100.0;
const WEAVE_LOW: f32 = -1_050.0;

/// A navigation drill behind the menu: a mining tug flies a ten-waypoint loop
/// straight through the backdrop's rock band. There is nothing hostile
/// anywhere; the scene is the passive pilot itself - GOTO legs, waypoint
/// turns, and the avoidance detours around every rock the seeded scatter
/// put on the line.
pub(crate) fn menu_weave(
    cubemap: AssetRef<Image>,
    asteroid_texture: AssetRef<Image>,
) -> ScenarioConfig {
    let mut objects = Vec::new();

    objects.extend(backdrop_rig("weave").objects());
    objects.push(planetoid_glow("weave_lamp"));

    // Nav beacons at every other corner: the circuit, made visible without
    // ten blinking orbs of clutter. Intangible dressing - beacon volumes
    // stop nothing, so the ship can fly through its own markers.
    for (index, corner) in WEAVE_LOOP.iter().enumerate().step_by(2) {
        objects.push(backdrop_beacon(
            &format!("weave_nav_{index}"),
            &format!("NAV-{}", index / 2 + 1),
            *corner,
            Color::srgb(0.55, 0.85, 1.0),
        ));
    }

    // The ship: the unarmed mining tug on the patrol loop. No hostiles exist
    // here, so it never leaves Patrol; the autopilot's own detour rounds
    // whatever rock blocks the current leg. Three bell drives keep it slow,
    // which is the point - the thread reads as deliberate rather than as a
    // fly-through.
    objects.push(ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: RUNNER_ID.to_string(),
            name: "Weave Runner".to_string(),
            position: WEAVE_LOOP[0],
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
            allegiance: None,
            controller: SpaceshipController::AI(AIControllerConfig {
                patrol: WEAVE_LOOP.to_vec(),
                // Press in close to each mark: the DEFAULTS turn 750 m plus
                // the tug's own hull radius out (500 m margin + 250 m slack) -
                // most of an 870 m leg. A 100 m margin parks the tug's FACE
                // that far off the beacon, and 50 m of slack turns 50 m past
                // that, so the runner visibly REACHES each mark before
                // rolling onto the next.
                waypoint_slack: Some(Meters(50.0)),
                arrival_standoff: Some(Meters(100.0)),
                ..Default::default()
            }),
            design: ShipDesignSource::prototype(ships::MINING_TUG_SHIP_ID),
            look: ships::look(ships::MINING_TUG_SHIP_ID),
            lootable: false,
            inventory: ShipInventoryStock::new([]),
            credits: 2_000,
            ..Default::default()
        }),
    });

    // The band itself: a tight, genuinely dense shell between the loop's high
    // and low marks - every leg runs through it, not above it.
    // min_separation keeps spawned dynamic bodies from being
    // penetration-shoved into each other (worst-case geometric extent is
    // radius * 6, so 30 m nominal rocks need ~360 m plus ship room).
    let band = EventActionConfig::ScatterObjects(ScatterObjectsConfig {
        id_prefix: ROCK_ID_PREFIX.to_string(),
        count: 40,
        seed: SCATTER_SEED ^ 0x4,
        region: ScatterRegion::Ring {
            center: LOOP_CENTER,
            inner: Meters(1_000.0),
            outer: Meters(1_900.0),
            y_min: Meters(-600.0),
            y_max: Meters(-280.0),
        },
        template: ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: ROCK_ID_PREFIX.to_string(),
                name: "Weave Rock".to_string(),
                position: Meters3::ZERO,
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Asteroid(AsteroidConfig {
                design: "base/rock".into(),
                kind: KIND_ROCK.into(),
                destroy_sound: Some(AssetRef::from("self://sounds/destroy_rock.wav")),
                radius: Meters(10.0),
                texture: asteroid_texture,
                // This backdrop has no planetoid: an intentional stationary
                // start, not a well interaction.
                initial_velocity: MetersPerSecond3::ZERO,
                seed: None,
                lock_signature: None,
            }),
        },
        asteroid_radius: Some((Meters(10.0), Meters(30.0))),
        // The widest mix in the game, because this backdrop's whole job is to
        // prove a belt is not one rock: the band fills the frame, the ship
        // threads THROUGH it, and the camera is close enough to read a
        // surface. Metal at one part in twenty puts one or two nickel-iron
        // bodies in a 40-rock band - findable, never common.
        asteroid_designs: vec![
            ("base/rock".into(), KIND_ROCK.into(), 12),
            ("base/carbon".into(), KIND_CARBON.into(), 4),
            ("base/ice".into(), KIND_ICE.into(), 3),
            ("base/metal".into(), KIND_METAL.into(), 1),
        ],
        min_separation: Some(Meters(450.0)),
    });

    let events = vec![
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: false,
            filters: vec![],
            actions: objects
                .into_iter()
                .map(EventActionConfig::SpawnScenarioObject)
                // Pulled further back than the reference shot: the loop's
                // far rim plus its avoidance detours kept escaping the
                // default frame. From (0, 1,270, 4,250) m a 4:3 window sees
                // ~+-2.45 km at origin depth; the loop's worst case is ~2.25 km.
                .chain([
                    backdrop_camera(Meters3::new(0.0, 1_010.0, 3_380.0)),
                    band,
                    // The rotation limit: the weave has no natural
                    // ending, so the menu turns to the next backdrop. A leg
                    // takes about 30 s, so one visit shows about half the
                    // loop, not a whole lap.
                    EventActionConfig::TimerStart(TimerStartActionConfig {
                        key: TIMER_ROTATE.to_string(),
                        seconds: crate::scenario_helpers::number(150.0),
                    }),
                ])
                .collect(),
        },
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnTimerEnd,
            once: false,
            filters: vec![EventFilterConfig::Timer(TimerFilterConfig {
                key: TIMER_ROTATE.to_string(),
            })],
            actions: vec![EventActionConfig::BackdropDone(BackdropDoneActionConfig)],
        },
        // Failsafe: the runner ramming a rock must not leave the menu
        // staring at a pilotless band - a short aftermath linger, then the
        // menu turns early.
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnDefeated,
            once: false,
            filters: vec![crate::scenario_helpers::entity(RUNNER_ID)],
            actions: vec![EventActionConfig::TimerStart(TimerStartActionConfig {
                key: TIMER_RESET.to_string(),
                seconds: crate::scenario_helpers::number(6.0),
            })],
        },
        ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnTimerEnd,
            once: false,
            filters: vec![EventFilterConfig::Timer(TimerFilterConfig {
                key: TIMER_RESET.to_string(),
            })],
            actions: vec![EventActionConfig::BackdropDone(BackdropDoneActionConfig)],
        },
    ];

    ScenarioConfig {
        description: "An AI ship weaves a waypoint circuit through a dense rock band.".to_string(),
        role: ScenarioRole::Backdrop,
        events,
        ..ScenarioConfig::new(
            super::MENU_WEAVE_SCENARIO_ID.to_string(),
            "Asteroid Weave".to_string(),
            cubemap,
            ScenarioWorldType::void(&[]),
        )
    }
}
