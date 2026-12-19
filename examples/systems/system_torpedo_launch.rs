//! system_torpedo_launch: the torpedo launch chain - fired, armed, guided, detonated.
//!
//! One player ship carrying a single torpedo bay fires across two scenes. In the
//! GATE scene it sits at the origin facing a spread of asteroid "gates" - near,
//! mid and far straight ahead, one off to the side, and one that drifts slowly
//! across the range - and you watch torpedoes arm, home and detonate. In the
//! CROSSING scene a single target crosses laterally while closing fast, which
//! is the case proportional navigation has to solve by LEADING it and the
//! proximity fuze must beat to contact; the range measures how far ahead of the
//! line of sight the torpedo steers and asserts that the warhead detonates.
//! This is the interactive harness for the torpedo work: arming, target loss,
//! PN guidance and blast tuning.
//!
//! What it shows:
//! - Guidance gizmos: each torpedo draws a red line to the point it is steering
//!   toward, a red sphere at that target point, a sphere on the torpedo that is
//!   yellow while un-armed and green once armed (so you can see the arming
//!   delay directly), and a blue TRAIL of the path it has flown - the only way
//!   to see the terminal weave, a corkscrew being invisible in any single
//!   frame.
//! - Lifecycle logging: `range: torpedo fired`, `range: torpedo ... armed`, and
//!   `range: torpedo detonated` trace one shot from launch to blast. The fired
//!   line also reports the SAFETY DISTANCE the shot launched under - the hull
//!   it left plus its own blast - which is what sets the shortest shot the
//!   ordnance can take, and why the near gate stands where it does.
//! - `guidance: lead angle N.N deg` - how far ahead of the line of sight the
//!   torpedo is steering, which is what separates a lead solution from a stern
//!   chase - plus `guidance: closest approach N.N` and `guidance: torpedo speed
//!   N.N` (throttled) as the readable quality readouts alongside it.
//!
//! Targeting: for the range each fresh torpedo is auto-assigned the nearest gate
//! (so homing is always exercised, even hands-off); in the full game you aim with
//! the mouse and the player targeting picks the target instead.
//!
//! Controls:
//! - Right mouse (held): raise weapons - the safety keeps a lowered ship cold.
//! - Space (or right trigger): fire a torpedo. Held, it fires at the bay's rate.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_torpedo_launch --features debug
//! # look for: `nova harness: reached Playing`, `range: torpedo fired`,
//! #           `range: torpedo ... armed`, `guidance: lead angle ...`,
//! #           `range: the switch took all N transient(s) ...`,
//! #           `autopilot: cycle complete, no panic`
//! ```

use std::collections::BTreeMap;
#[cfg(feature = "debug")]
use std::sync::Arc;

use avian3d::prelude::*;
use bevy::{color::palettes::tailwind, prelude::*};
use clap::Parser;
use nova_probe::fixtures::{self, prelude::*};
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "system_torpedo_launch")]
#[command(version = "1.0.0")]
#[command(about = "A test range for the torpedo bay section in nova_protocol. Autopilot-only correctness range - the hand-held trigger is a debug aid, not the subject", long_about = None)]
struct Cli;

/// Id of the one gate that drifts, so the range can single it out and drive it.
const MOVING_GATE_ID: &str = "gate_moving";

/// Id of the crossing target in the second scene.
const CROSSER_ID: &str = "crosser";

/// The scenario id the gate scene loads under.
const RANGE_ID: &str = "torpedo_range";

/// The v0.11.0 post's ordnance-comparison loop: two trails, one straight and
/// one weaving, held side by side.
#[cfg(feature = "debug")]
const TYPES_LOOP: &str = "news-0110-torpedo-types";

/// The torpedo-bay section page's loop: the iris at the muzzle, opening for a
/// launch and shutting behind it.
///
/// A page about the BAY needs the bay in the picture. This used to be a second
/// name for [`TYPES_LOOP`] - two trails on black, a kilometre from any hull -
/// which is a fine picture of guidance and no picture at all of the section
/// that fired.
#[cfg(feature = "debug")]
const BAY_LOOP: &str = "loop-section-torpedo-bay";

#[cfg(feature = "debug")]
/// The scenario id the crossing scene loads under. DISTINCT from [`RANGE_ID`]
/// so the script's scene-change gate can observe WHICH scene is live rather
/// than guessing from world contents.
const CROSSING_ID: &str = "torpedo_crossing";

/// Lateral speed of the crossing target. Fast enough that pointing straight at
/// it misses: a torpedo capping at 350 m/s covering ~900 m takes long enough for
/// a 150 m/s crosser to move most of a target width off the line of sight, so
/// only a lead solution intercepts.
const TARGET_CROSS_SPEED: MetersPerSecond = MetersPerSecond(150.0);

/// Closing speed toward an approaching torpedo. Together with the torpedo's
/// own cruise, this moves more than the old 10 m contact-fuze standoff in one
/// fixed step. The physical torpedo then touches first and dies as a dud unless
/// the proximity fuze leaves enough margin for both bodies' motion.
const TARGET_CLOSE_SPEED: MetersPerSecond = MetersPerSecond(600.0);

/// Start the head-on closing beat only on the terminal leg. The target otherwise
/// stays in its corridor, so repeated shots and the diagnostic trail remain
/// useful after the first intercept.
const TARGET_CLOSE_TRIGGER: Meters = Meters(80.0);

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(custom_plugin).build();

    // Headless smoke-test harness: inert in a normal run. Under NOVA_AUTOPILOT
    // it walks the two scenes and asserts the range's PURPOSE rather than its
    // survival (reach-Playing alone let a silently dud torpedo pass): a torpedo
    // fired, armed, detonated and damaged a gate, the scene switch took every
    // transient the first scene left in the air, the guidance LED a fast
    // crosser, and the whole launch chain repeated in the second scene. Under
    // NOVA_CAPTURE it captures a PNG. The scene is built on
    // `GameAssetsStates::Loaded` (below) so the screenshot's forced Playing
    // does not re-run setup.
    #[cfg(feature = "debug")]
    {
        app.init_resource::<RangeOutcome>();
        app.init_resource::<ArmingSafety>();
        app.init_resource::<BestCruiseFraction>();
        app.init_resource::<HeldInput>();
        app.init_resource::<RangeGizmos>();
        app.init_resource::<TransientsAtSwitch>();
        app.add_observer(
            |_: On<Add<TorpedoProjectileMarker>>, mut outcome: ResMut<RangeOutcome>| {
                outcome.fired = true;
            },
        );
        app.add_observer(|_: On<Add<NovaBlast>>, mut outcome: ResMut<RangeOutcome>| {
            outcome.detonated = true;
        });
        app.add_observer(
            |collision: On<CollisionStart>,
             q_torpedo: Query<(), With<TorpedoProjectileMarker>>,
             q_crosser: Query<(), With<RangeCrosser>>,
             mut outcome: ResMut<RangeOutcome>| {
                let bodies = collision.body1.zip(collision.body2);
                let torpedo_hit_crosser = bodies.is_some_and(|(a, b)| {
                    (q_torpedo.contains(a) && q_crosser.contains(b))
                        || (q_torpedo.contains(b) && q_crosser.contains(a))
                });
                if torpedo_hit_crosser {
                    outcome.contact_duds += 1;
                }
            },
        );
        app.add_observer(
            |damage: On<HealthApplyDamage>,
             q_gate: Query<(), With<RangeGateMarker>>,
             mut outcome: ResMut<RangeOutcome>| {
                if q_gate.contains(damage.entity) {
                    outcome.gate_damaged = true;
                }
            },
        );
        app.add_systems(
            Update,
            |q_armed: Query<&TorpedoArming, With<TorpedoProjectileMarker>>,
             mut outcome: ResMut<RangeOutcome>| {
                outcome.armed |= q_armed.iter().any(|arming| arming.is_armed());
            },
        );
        app.add_systems(
            Update,
            (watch_arming_safety, watch_cruise_fraction).after(SpaceshipSectionSystems),
        );
        // Probe wiring (each plugin is inert without its NOVA_PROBE_* env):
        // run timeline + engine-bound invariants + frame-time capture, so
        // `probe run` can measure this example.
        app.add_plugins(nova_probe::NovaProbePlugin::default());
        app.add_plugins(nova_protocol::nova_debug::harness::LoopCapturePlugin::default());
        app.add_plugins(nova_screenshot(torpedo_script()));
    }

    app.run()
}

/// What the current round has observed so far. Reset when the script changes
/// scene, so the crossing round's assertions are claims about THAT scene rather
/// than leftovers from the gate round.
#[cfg(feature = "debug")]
#[derive(Resource, Default)]
struct RangeOutcome {
    fired: bool,
    armed: bool,
    detonated: bool,
    gate_damaged: bool,
    contact_duds: usize,
}

/// What the launch safety measured this round: the arm of the hull the salvo
/// left, the clearance snapshotted into those torpedoes, and the TIGHTEST
/// separation any of them actually had from that hull on the tick it armed.
///
/// The authored fuze is 50 m from the muzzle and every hull here is wider than
/// that, so without the structural rule a bay amidships arms with its own ship
/// still alongside.
#[cfg(feature = "debug")]
#[derive(Resource)]
struct ArmingSafety {
    hull_radius: f32,
    clearance: f32,
    tightest_arming_separation: f32,
    armings: usize,
}

#[cfg(feature = "debug")]
impl Default for ArmingSafety {
    fn default() -> Self {
        Self {
            hull_radius: 0.0,
            clearance: 0.0,
            tightest_arming_separation: f32::INFINITY,
            armings: 0,
        }
    }
}

/// Sample how far each torpedo was from its launcher on the tick it armed.
///
/// Only the TRANSITION is sampled. Arming latches, so a later frame with the
/// hull manoeuvring back onto its own torpedo says nothing about the rule,
/// which is a claim about the instant the warhead went live.
#[cfg(feature = "debug")]
fn watch_arming_safety(
    q_torpedo: Query<
        (Entity, &Transform, &ProjectileOwner, &TorpedoArming),
        With<TorpedoProjectileMarker>,
    >,
    q_launcher: Query<(
        &Transform,
        Option<&ComputedCenterOfMass>,
        Option<&HullRadius>,
    )>,
    mut armed_before: Local<bevy::ecs::entity::EntityHashMap<bool>>,
    mut safety: ResMut<ArmingSafety>,
) {
    for (torpedo, transform, owner, arming) in &q_torpedo {
        let was_armed = armed_before
            .insert(torpedo, arming.is_armed())
            .unwrap_or(false);
        if was_armed || !arming.is_armed() {
            continue;
        }
        let Ok((launcher_transform, center, hull_radius)) = q_launcher.get(**owner) else {
            continue;
        };
        let anchor = live_structure_anchor(launcher_transform, center);
        safety.hull_radius = hull_radius.map_or(0.0, |radius| **radius);
        safety.clearance = arming.launcher_clearance();
        safety.tightest_arming_separation = safety
            .tightest_arming_separation
            .min(anchor.distance(transform.translation));
        safety.armings += 1;
    }
    armed_before.retain(|torpedo, _| q_torpedo.contains(*torpedo));
}

/// The largest share of its own authored cruise any torpedo reached this round.
#[cfg(feature = "debug")]
#[derive(Resource, Default)]
struct BestCruiseFraction(f32);

/// How much of its authored cruise a torpedo has to actually make.
///
/// Thrust eases off over the last 15 percent of the authored speed, so a type
/// that drives into that band is a type the taper is not stranding. The floor
/// is the width of the band itself: reach the band, and the only thing left
/// between the torpedo and its cap is the cap.
///
/// The live margin is thin on purpose. The gate round reads 88 percent and the
/// crossing round 90, because neither run-in is long enough to settle at the
/// cap - the shots are 450 m and 980 m. A slack floor would pass a taper that
/// had taken a whole type's top end away, which is the defect this guards.
#[cfg(feature = "debug")]
const CRUISE_FRACTION_FLOOR: f32 = 0.85;

/// Every transient alive at the instant the range switch was ordered - torpedoes
/// in flight, detonation blasts and their cosmetics, gate debris. Recorded by
/// [`load_crossing_range`] so [`assert_the_switch_took_the_ordnance`] can check
/// the teardown against a real list rather than a hopeful query.
#[cfg(feature = "debug")]
#[derive(Resource, Default)]
struct TransientsAtSwitch(Vec<Entity>);

fn custom_plugin(app: &mut App) {
    app.insert_resource(BestApproach(f32::INFINITY));
    app.init_resource::<BestLeadDeg>();
    app.insert_resource(SpeedReportTimer(Timer::from_seconds(
        0.5,
        TimerMode::Repeating,
    )));
    app.add_systems(OnEnter(GameAssetsStates::Loaded), setup_range);
    app.add_systems(
        Update,
        (
            range_autotarget,
            drive_moving_gate,
            drive_crosser,
            track_closest_approach,
            track_lead_angle,
            report_torpedo_speed,
            log_torpedo_armed,
            // Chained: the trail must be sampled before it is drawn, or the
            // gizmo lags a frame behind the torpedo it belongs to.
            record_flight_paths,
            draw_guidance_gizmos,
        )
            .chain(),
    );
    app.add_observer(tag_gate);
    app.add_observer(log_torpedo_fired);
    app.add_observer(log_torpedo_detonated);
    app.add_observer(assert_no_owner_pair_damage);
}

/// Marks an asteroid the range treats as a target gate.
#[derive(Component)]
struct RangeGateMarker;

/// Marks the single drifting gate in the gate scene.
#[derive(Component)]
struct RangeMovingTarget;

/// Marks the laterally crossing target in the crossing scene.
#[derive(Component)]
struct RangeCrosser;

/// Marks a torpedo whose "armed" transition has already been logged.
#[derive(Component)]
struct RangeArmLogged;

/// Smallest torpedo-to-target distance seen so far, the readable PN readout.
#[derive(Resource)]
struct BestApproach(f32);

/// How much of the range's own diagnostic drawing is on.
///
/// Ungated: only the capture script ever changes it, but
/// [`draw_guidance_gizmos`] reads it and that system is registered
/// unconditionally. It takes the resource as `Option<Res<_>>`, so a build that
/// never inserts it is fine.
#[derive(Resource, Default, Clone, Copy, PartialEq, Eq)]
enum RangeGizmos {
    /// Everything: the line of sight, the arming sphere, the aim point and the
    /// flown path. What a hand-run of the range wants to see.
    #[default]
    Diagnostic,
    /// The two type-coloured flight paths and nothing else, for the release
    /// figure that compares a straight run against a weave.
    TrailsOnly,
    /// Nothing at all. The wiki's bay loop is a close-up of the iris, and a red
    /// aim line drawn across it is a developer's instrument in a player's
    /// figure.
    Off,
}

/// The midcourse lead readout. See [`track_lead_angle`].
#[derive(Resource, Default)]
struct BestLeadDeg {
    /// Largest LEAD angle a torpedo has held in late midcourse, in degrees -
    /// how far ahead of the line of sight it is steering, measured along the
    /// direction the target is drifting across that line.
    deg: f32,
    /// Run time of the FIRST midcourse sample this round, or `None` while no
    /// torpedo has reached [`LEAD_SAMPLE_RANGE`] yet.
    ///
    /// Recorded whatever the angle was: it is what separates "the guidance is
    /// chasing" (samples taken, all near 0) from "no torpedo got close enough
    /// to sample", which [`deg`](Self::deg) alone cannot tell apart. The lead
    /// beat waits on this so the assertion decides the ANGLE.
    first_sample_at: Option<f32>,
}

/// The range window the lead angle is sampled over, in ENGINE world units (160 m
/// to 300 m): it is tested against a live `Transform` separation.
///
/// Both ends are load-bearing. The FAR end excludes the launch transient: a
/// torpedo leaves the bay pointing down the ship's nose, which for this scene's
/// geometry already sits ~24 deg off the line of sight and on the same side as
/// the lead, so a sample taken early cannot tell "has not turned yet" from
/// "is leading". The NEAR end sits just outside the proximity fuze (150 m), so
/// the sample is taken while the torpedo is still steering rather than in the
/// frame it detonates.
const LEAD_SAMPLE_RANGE: std::ops::RangeInclusive<f32> = 16.0..=30.0;

/// Throttle for the torpedo-speed readout.
#[derive(Resource)]
struct SpeedReportTimer(Timer);

fn setup_range(mut commands: Commands, game_assets: Res<GameAssets>, sections: Res<GameSections>) {
    commands.trigger(LoadScenario::strict(torpedo_range(&game_assets, &sections)));
}

/// The player ship both scenes fly: a controller (so it holds attitude and is
/// aimable) and BOTH shipped torpedo bays, side by side on one trigger.
///
/// Two bays and not one, because what is worth looking at on this range is the
/// DIFFERENCE. A Serpent and a Lance launched at the same target in the same
/// frame draw their paths in the same picture, each in its type's own colour,
/// and a corkscrew is only legible next to the straight line it departs from.
/// Both bays fire on the same key: the range is a comparison, not a loadout.
fn torpedo_ship(sections: &GameSections) -> SpaceshipConfig {
    let trigger = || vec![KeyCode::Space.into(), GamepadButton::RightTrigger.into()];
    fixtures::ship(
        sections,
        SpaceshipController::Player(PlayerControllerConfig {
            input_mapping: BTreeMap::from([
                ("torpedo".to_string(), trigger()),
                ("lance".to_string(), trigger()),
            ]),
        }),
        &[
            SectionSpec::new("controller", "base/basic_controller_section", Vec3::ZERO),
            SectionSpec::new(
                "hull",
                "base/reinforced_hull_section",
                Vec3::new(0.0, 0.0, 1.0),
            ),
            // The bays are 1x1x2: centred at -1.5 their two cells sit on the
            // grid, the serpent tube's aft socket mates the controller and the
            // lance tube mates the serpent's flank.
            // Dev/tuning harness: both tubes fire freely.
            SectionSpec::new("torpedo", "base/torpedo_section", Vec3::new(0.0, 0.0, -1.5))
                .unlimited(),
            SectionSpec::new(
                "lance",
                "base/lance_torpedo_section",
                Vec3::new(1.0, 0.0, -1.5),
            )
            .unlimited(),
        ],
    )
}

/// A geometry-authoritative asteroid target. The legacy health argument stays
/// only to keep the range's gate table readable while size owns survival.
fn gate(
    game_assets: &GameAssets,
    id: &str,
    name: &str,
    pos: Meters3,
    radius: Meters,
    _health: f32,
) -> ScenarioObjectConfig {
    // Unsigned: the gates are shot at over open sights, never radar-locked.
    fixtures::asteroid(game_assets, id, name, pos, radius, None)
}

fn player_ship_object(sections: &GameSections) -> ScenarioObjectConfig {
    ScenarioObjectConfig {
        base: BaseScenarioObjectConfig {
            id: "player_ship".to_string(),
            name: "Torpedo Ship".to_string(),
            position: Meters3::ZERO,
            rotation: Quat::IDENTITY,
        },
        kind: ScenarioObjectKind::Spaceship(torpedo_ship(sections)),
    }
}

/// Scene 1: the gate range - one player torpedo ship plus the target gates.
fn torpedo_range(game_assets: &GameAssets, sections: &GameSections) -> ScenarioConfig {
    // Gates ahead of the ship (forward is -Z). A torpedo blast visibly carves
    // them, so the range gets arm -> home -> hit feedback without a kill gate.
    //
    // NOTHING sits inside the warhead's own safety distance. A Serpent carries
    // a 300 m blast and will not arm until it is that far clear of the hull
    // that fired it, which is about 324 m off this ship - so the old 300 m
    // near gate became a gate this ordnance cannot engage, and every torpedo
    // homing on the nearest gate went to it and died as a dud. The NEAR gate
    // is now the shortest shot a Serpent can actually take.
    let objects = vec![
        player_ship_object(sections),
        gate(
            game_assets,
            "gate_near",
            "Near Gate",
            Meters3::new(0.0, 0.0, -450.0),
            Meters(20.0),
            60.0,
        ),
        gate(
            game_assets,
            "gate_mid",
            "Mid Gate",
            Meters3::new(0.0, 0.0, -700.0),
            Meters(30.0),
            60.0,
        ),
        gate(
            game_assets,
            "gate_far",
            "Far Gate",
            Meters3::new(60.0, 0.0, -1_200.0),
            Meters(30.0),
            60.0,
        ),
        gate(
            game_assets,
            "gate_side",
            "Side Gate",
            Meters3::new(-250.0, 0.0, -600.0),
            Meters(20.0),
            60.0,
        ),
        gate(
            game_assets,
            MOVING_GATE_ID,
            "Moving Gate",
            Meters3::new(250.0, 0.0, -900.0),
            Meters(20.0),
            60.0,
        ),
    ];

    ScenarioConfig {
        description: "A test range for the torpedo bay section.".to_string(),
        // The scene lights itself: the engine spawns no light, so a scenario
        // that authors none renders black.
        events: fixtures::spawn_on_start(
            [
                objects,
                ThreePointRig::around("range", Meters3::ZERO, 5.0).objects(),
            ]
            .concat(),
        ),
        ..ScenarioConfig::new(
            RANGE_ID.to_string(),
            "Torpedo Range".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

#[cfg(feature = "debug")]
/// Scene 2: the crossing range - the same ship against ONE target crossing
/// laterally, fast, some way ahead. This is the scene built to answer one
/// question the gate scene cannot: does the torpedo LEAD a mover?
///
/// The crosser's full rock volume survives long enough for the harness to keep
/// measuring approach across several torpedoes.
fn crossing_range(game_assets: &GameAssets, sections: &GameSections) -> ScenarioConfig {
    let objects = vec![
        player_ship_object(sections),
        gate(
            game_assets,
            CROSSER_ID,
            "Crossing Target",
            Meters3::new(-400.0, 0.0, -900.0),
            Meters(30.0),
            100_000.0,
        ),
    ];

    ScenarioConfig {
        description: "A harness for the torpedo PN guidance.".to_string(),
        // The scene lights itself: the engine spawns no light, so a scenario
        // that authors none renders black.
        events: fixtures::spawn_on_start(
            [
                objects,
                ThreePointRig::around("crossing", Meters3::ZERO, 5.0).objects(),
            ]
            .concat(),
        ),
        ..ScenarioConfig::new(
            CROSSING_ID.to_string(),
            "Torpedo Crossing Range".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// Tag each spawned asteroid as a gate, and single out the two driven ones.
fn tag_gate(add: On<Add<AsteroidMarker>>, mut commands: Commands, q_id: Query<&EntityId>) {
    let entity = add.entity;
    commands.entity(entity).insert(RangeGateMarker);

    let Ok(id) = q_id.get(entity) else {
        return;
    };
    if id.0 == MOVING_GATE_ID {
        commands
            .entity(entity)
            .insert((RangeMovingTarget, LinearVelocity::default()));
    }
    if id.0 == CROSSER_ID {
        commands
            .entity(entity)
            .insert((RangeCrosser, LinearVelocity::default()));
    }
}

/// The gate range's mover drifts across the lane at up to this speed.
const MOVING_GATE_DRIFT: MetersPerSecond = MetersPerSecond(100.0);

/// Drift the moving gate side to side so torpedoes have to lead it.
fn drive_moving_gate(
    time: Res<Time>,
    mut q_gate: Query<&mut LinearVelocity, With<RangeMovingTarget>>,
) {
    let speed = (time.elapsed_secs() * 0.5).sin() * MOVING_GATE_DRIFT.to_engine();
    for mut velocity in &mut q_gate {
        velocity.0 = Vec3::new(speed, 0.0, 0.0);
    }
}

/// Drive the target laterally, then make it close head-on during each torpedo's
/// terminal leg. The lateral component requires a lead; the closing component
/// reproduces the live-fight case where physics contact beats an almost-contact
/// proximity fuze.
fn drive_crosser(
    mut q_target: Query<(&Transform, &mut LinearVelocity), With<RangeCrosser>>,
    q_torpedoes: Query<&Transform, With<TorpedoProjectileMarker>>,
) {
    for (target, mut velocity) in &mut q_target {
        let terminal = q_torpedoes.iter().any(|torpedo| {
            Meters::from_engine(torpedo.translation.distance(target.translation))
                < TARGET_CLOSE_TRIGGER
        });
        let closing = if terminal {
            TARGET_CLOSE_SPEED
        } else {
            MetersPerSecond::ZERO
        };
        velocity.0 = Vec3::new(TARGET_CROSS_SPEED.to_engine(), 0.0, closing.to_engine());
    }
}

/// Range convenience: assign each fresh torpedo the nearest gate so homing is
/// always exercised. In the full game the player's aim picks the target instead.
/// Mirrors the game's commit-at-launch contract: the assignment happens once
/// (`TorpedoTargetChosen`), and a torpedo whose gate dies keeps flying to the
/// frozen position instead of re-targeting another gate.
///
/// In the crossing scene the crosser is the only gate, so this is also that
/// scene's lock-at-launch.
fn range_autotarget(
    mut commands: Commands,
    q_torpedo: Query<
        (Entity, &GlobalTransform),
        (
            With<TorpedoProjectileMarker>,
            Without<TorpedoTargetEntity>,
            Without<TorpedoTargetChosen>,
        ),
    >,
    q_gates: Query<(Entity, &GlobalTransform), With<RangeGateMarker>>,
) {
    for (torpedo, torpedo_transform) in &q_torpedo {
        let origin = torpedo_transform.translation();
        let nearest = q_gates
            .iter()
            .min_by(|(_, a), (_, b)| {
                let da = a.translation().distance_squared(origin);
                let db = b.translation().distance_squared(origin);
                da.total_cmp(&db)
            })
            .map(|(gate, _)| gate);

        if let Some(gate) = nearest {
            commands
                .entity(torpedo)
                .insert((TorpedoTargetEntity(gate), TorpedoTargetChosen));
        }
    }
}

/// Track the closest any torpedo gets to its target - the readable PN quality
/// readout, and a DIAGNOSTIC rather than the invariant: the proximity fuze
/// despawns a torpedo at half the blast radius (150 m,
/// `torpedo_section/projectile.rs:91`), so no torpedo that works is ever
/// observed nearer than that and "closest approach under 15" only restates
/// "it detonated". [`track_lead_angle`] carries the claim instead.
///
/// `TorpedoTargetPosition` is rewritten to the target's live translation every
/// frame while the target is alive (`torpedo_section/projectile.rs:41`), so this
/// is a torpedo-to-TARGET distance, not a distance to a stale aim point.
fn track_closest_approach(
    mut best: ResMut<BestApproach>,
    q_torpedo: Query<(&GlobalTransform, &TorpedoTargetPosition), With<TorpedoProjectileMarker>>,
) {
    for (transform, target) in &q_torpedo {
        let distance = transform.translation().distance(**target);
        if distance < best.0 - 0.1 {
            best.0 = distance;
            info!("guidance: closest approach {:.1}", distance);
        }
    }
}

/// Track how far AHEAD of the line of sight a torpedo is steering - the one
/// observable that separates a lead solution from a stern chase, and the
/// quantity invariant 5 asserts.
///
/// Decompose the torpedo's heading against the line of sight to its target: the
/// component along the direction the TARGET is drifting across that line is the
/// lead. Pure pursuit points straight down the line of sight, so its lead is 0
/// whatever the range; a converged PN solution holds
/// `asin(|target drift| / torpedo speed)` all the way in - about 26 deg for this
/// scene's 150 m/s crosser and 310 m/s torpedo.
///
/// Sampled only inside [`LEAD_SAMPLE_RANGE`]; see that constant for why both
/// ends matter. Measured at 33 deg, 300 m out, on the run this was written
/// against.
fn track_lead_angle(
    time: Res<Time>,
    mut best: ResMut<BestLeadDeg>,
    q_torpedo: Query<
        (
            &GlobalTransform,
            &TorpedoTargetPosition,
            &TorpedoTargetEntity,
            &LinearVelocity,
        ),
        With<TorpedoProjectileMarker>,
    >,
    q_velocity: Query<&LinearVelocity>,
) {
    for (transform, target_position, target, velocity) in &q_torpedo {
        let to_target = **target_position - transform.translation();
        let range = to_target.length();
        if !LEAD_SAMPLE_RANGE.contains(&range) {
            continue;
        }
        let los = to_target / range;
        let Ok(target_velocity) = q_velocity.get(target.0) else {
            continue;
        };
        let across = target_velocity.0 - los * target_velocity.0.dot(los);
        let (Some(across), Some(heading)) = (across.try_normalize(), velocity.0.try_normalize())
        else {
            continue;
        };
        let lead = heading.dot(across).clamp(-1.0, 1.0).asin().to_degrees();
        best.first_sample_at.get_or_insert(time.elapsed_secs());
        if lead > best.deg + 0.5 {
            best.deg = lead;
            info!(
                "guidance: lead angle {lead:.1} deg at {:.1} m",
                Meters::from_engine(range).get()
            );
        }
    }
}

/// Throttled readout of the fastest torpedo in flight, to reveal whether the
/// torpedo is building enough speed to intercept.
fn report_torpedo_speed(
    time: Res<Time>,
    mut timer: ResMut<SpeedReportTimer>,
    q_torpedo: Query<&LinearVelocity, With<TorpedoProjectileMarker>>,
) {
    if !timer.0.tick(time.delta()).just_finished() {
        return;
    }
    if let Some(speed) = q_torpedo.iter().map(|v| v.length()).max_by(f32::total_cmp) {
        info!("guidance: torpedo speed {:.1}", speed);
    }
}

/// Track how close to its OWN authored cruise each torpedo actually drives,
/// as a fraction, taking the best any torpedo reached this round.
///
/// Along the nose, because that is the speed the thrust taper gates on: total
/// speed picks up lateral drift the taper never sees, so grading on it would
/// pass a torpedo the taper had stranded.
#[cfg(feature = "debug")]
fn watch_cruise_fraction(
    q_torpedo: Query<
        (&Transform, &LinearVelocity, &TorpedoGuidance),
        (
            With<TorpedoProjectileMarker>,
            Without<nova_protocol::prelude::TorpedoColdLaunch>,
        ),
    >,
    mut best: ResMut<BestCruiseFraction>,
) {
    for (transform, velocity, guidance) in &q_torpedo {
        if guidance.max_speed <= f32::EPSILON {
            continue;
        }
        let along_nose = velocity.dot(transform.forward().into());
        best.0 = best.0.max(along_nose / guidance.max_speed);
    }
}

/// The path one torpedo has flown, sampled for the range's trail gizmo.
///
/// It exists because the terminal weave is a CORKSCREW, and a corkscrew is
/// invisible in a single frame: the nose sits a couple of degrees off the
/// bearing and nothing else about the picture says "evading". Only the flown
/// path separates evasive ordnance from a drunk one, so the range draws it.
#[derive(Component, Default)]
struct RangeFlightPath(Vec<Vec3>);

/// How far a torpedo must move before the trail takes another sample.
const PATH_SAMPLE_SPACING: Meters = Meters(5.0);

/// Samples one torpedo's trail holds, at [`PATH_SAMPLE_SPACING`] apart: enough
/// for the whole flight of the longest shot on either range.
const PATH_SAMPLE_LIMIT: usize = 600;

/// Trail length the weave frame waits for - more than one full turn of the helix
/// at the Serpent's corkscrew rate.
///
/// A LENGTH and not a sample count: a sample is taken at most once per frame, so
/// a sample count is a frame count on any run whose frames are longer than
/// [`PATH_SAMPLE_SPACING`] of travel - and it silently asks a slow run to fly
/// several times as far.
#[cfg(feature = "debug")]
const WEAVE_TRAIL_LENGTH: Meters = Meters(500.0);

/// Append each live torpedo's position to its trail.
fn record_flight_paths(
    mut commands: Commands,
    mut q_torpedo: Query<
        (Entity, &GlobalTransform, Option<&mut RangeFlightPath>),
        With<TorpedoProjectileMarker>,
    >,
) {
    for (torpedo, transform, path) in &mut q_torpedo {
        let position = transform.translation();
        let Some(mut path) = path else {
            commands
                .entity(torpedo)
                .insert(RangeFlightPath(vec![position]));
            continue;
        };
        if path
            .0
            .last()
            .is_none_or(|last| Meters::from_engine(last.distance(position)) >= PATH_SAMPLE_SPACING)
        {
            path.0.push(position);
            if path.0.len() > PATH_SAMPLE_LIMIT {
                path.0.remove(0);
            }
        }
    }
}

/// Draw the torpedo -> target line-of-sight, an armed/un-armed status sphere,
/// and the flown path behind it.
fn draw_guidance_gizmos(
    mut gizmos: Gizmos,
    mode: Option<Res<RangeGizmos>>,
    q_torpedo: Query<
        (
            Entity,
            &GlobalTransform,
            &TorpedoTargetPosition,
            &TorpedoArming,
            Option<&RangeFlightPath>,
            Option<&TorpedoType>,
            Option<&TorpedoWeave>,
        ),
        With<TorpedoProjectileMarker>,
    >,
) {
    let mode = mode.as_deref().copied().unwrap_or_default();
    if mode == RangeGizmos::Off {
        return;
    }

    if mode == RangeGizmos::TrailsOnly {
        let mut straight: Option<(&RangeFlightPath, Color)> = None;
        let mut weaving: Option<(&RangeFlightPath, Color)> = None;
        for (_, _, _, _, path, torpedo_type, weave) in &q_torpedo {
            let (Some(path), Some(torpedo_type)) = (path, torpedo_type) else {
                continue;
            };
            let slot = if weave.is_some_and(|weave| weave.angle > 0.0) {
                &mut weaving
            } else {
                &mut straight
            };
            if slot.is_none_or(|(longest, _)| trail_extent(path) > trail_extent(longest)) {
                *slot = Some((path, torpedo_type.tint));
            }
        }
        for (path, tint) in straight.into_iter().chain(weaving) {
            gizmos.linestrip(path.0.iter().copied(), tint);
        }
        return;
    }

    for (_, torpedo_transform, target, arming, path, torpedo_type, _) in &q_torpedo {
        let pos = torpedo_transform.translation();
        let status = if arming.is_armed() {
            tailwind::GREEN_400
        } else {
            tailwind::YELLOW_400
        };
        gizmos.sphere(Isometry3d::from_translation(pos), 0.6, status);
        gizmos.line(pos, **target, tailwind::RED_400);
        gizmos.sphere(
            Isometry3d::from_translation(**target),
            1.0,
            tailwind::RED_400,
        );
        if let Some(path) = path {
            // In the TYPE's own colour, so two trails in one frame say which
            // ordnance flew which path without a legend. A torpedo with no
            // type (nothing shipped) keeps the range's old trail blue.
            let trail = torpedo_type
                .map(|torpedo_type| torpedo_type.tint)
                .unwrap_or(tailwind::SKY_400.into());
            gizmos.linestrip(path.0.iter().copied(), trail);
        }
    }
}

fn log_torpedo_fired(add: On<Add<TorpedoProjectileMarker>>, q_arming: Query<&TorpedoArming>) {
    // The clearance rides on the line because it is what decides whether a
    // short shot is a shot at all: a warhead may not arm inside the hull it
    // left plus its own blast, so a gate nearer than this figure is a gate
    // this ordnance cannot engage.
    let clearance = q_arming
        .get(add.entity)
        .map(|arming| Meters::from_engine(arming.launcher_clearance()).get())
        .unwrap_or(0.0);
    info!(
        "range: torpedo fired ({:?}), arms no nearer than {clearance:.0} m to its launcher",
        add.entity
    );
}

/// Log the moment a torpedo arms (once), so the arming delay is visible in logs.
fn log_torpedo_armed(
    mut commands: Commands,
    q_torpedo: Query<
        (Entity, &TorpedoArming),
        (With<TorpedoProjectileMarker>, Without<RangeArmLogged>),
    >,
) {
    for (torpedo, arming) in &q_torpedo {
        if arming.is_armed() {
            info!("range: torpedo {:?} armed", torpedo);
            commands.entity(torpedo).insert(RangeArmLogged);
        }
    }
}

fn log_torpedo_detonated(add: On<Add<NovaBlast>>) {
    info!("range: torpedo detonated ({:?})", add.entity);
}

/// Fail the range loudly if a torpedo section and a ship section ever exchange
/// contact damage - the launch self-damage bug. In this range every torpedo is
/// fired by the only ship, so any such pair is a projectile hitting its owner,
/// which the owner collision filter must prevent.
/// Blast damage does not trip this: its source is the standalone blast entity,
/// not a child of a torpedo or ship root. Under the headless autopilot the
/// panic fails the smoke run, so the filter wiring (the FILTER_PAIRS flag on
/// torpedo sections and the ProjectileHooks registration) stays regression-tested.
fn assert_no_owner_pair_damage(
    damage: On<HealthApplyDamage>,
    q_child_of: Query<&ChildOf>,
    q_torpedo: Query<(), With<TorpedoProjectileMarker>>,
    q_ship: Query<(), With<SpaceshipRootMarker>>,
    q_collider_of: Query<&ColliderOf>,
    q_owner: Query<&ProjectileOwner>,
) {
    let Some(source) = damage.source else {
        return;
    };
    let torpedo_section = |entity: Entity| {
        q_child_of
            .get(entity)
            .is_ok_and(|&ChildOf(root)| q_torpedo.contains(root))
    };
    let ship_section = |entity: Entity| {
        q_child_of
            .get(entity)
            .is_ok_and(|&ChildOf(root)| q_ship.contains(root))
    };
    let entity = damage.entity;
    if (torpedo_section(entity) && ship_section(source))
        || (ship_section(entity) && torpedo_section(source))
    {
        let describe = |e: Entity| {
            let collider_of = q_collider_of.get(e).map(|c| c.body).ok();
            let body_owner = collider_of.and_then(|b| q_owner.get(b).map(|o| o.0).ok());
            format!("{e:?} (ColliderOf {collider_of:?}, body's ProjectileOwner {body_owner:?})")
        };
        panic!(
            "range: owner-pair contact damage, {} <- {} ({:.2}): \
             the projectile owner collision filter is broken",
            describe(entity),
            describe(source),
            damage.amount
        );
    }
}

// --- The scripted run --------------------------------------------------------

/// The inputs the script holds down. A resource re-applied every frame rather
/// than a one-shot press: `ButtonInput` is a live map the game's own systems
/// read every frame, and the weapons safety derives `WeaponsHot` from the HELD
/// combat input - a press applied once on a step's entry would be a press, not
/// a hold.
#[cfg(feature = "debug")]
#[derive(Resource, Default)]
struct HeldInput {
    /// RMB - the combat stance the safety gates firing on.
    combat: bool,
    /// Space - the trigger.
    fire: bool,
}

/// Re-press the held inputs for the frame.
///
/// Wired as the script's [`AutopilotPlugin::input`] hook, NOT as an `Update`
/// system. That slot runs in `PreUpdate` after `InputSystems`
/// (nova_autopilot/src/autopilot.rs:384), which is the only place a synthesized
/// press is still `just_pressed` when the game's `Update` input systems read
/// it. As an unordered `Update` system this raced `SpaceshipInputSystems` and
/// lost: the stance still went hot (the safety reads the HELD button), but the
/// trigger's single `just_pressed` edge was cleared before the weapon saw it,
/// so the range never fired a round.
#[cfg(feature = "debug")]
fn hold_inputs(world: &mut World, _elapsed: f32, _frame: u32) {
    let held = world.resource::<HeldInput>();
    let (combat, fire) = (held.combat, held.fire);
    if combat {
        drive_action(world, "combat_stance", InputPhase::Press);
    }
    if fire {
        world
            .resource_mut::<ButtonInput<KeyCode>>()
            .press(KeyCode::Space);
    }
}

/// The round label the gate scene runs under.
#[cfg(feature = "debug")]
const GATE_ROUND: &str = "gate round";

/// The round label the crossing scene runs under, so invariants 5 and 6 fire on
/// that pass and only there.
#[cfg(feature = "debug")]
const CROSSING_ROUND: &str = "crossing round";

/// How far ahead of the line of sight the torpedo must steer, in degrees, for
/// the guidance to count as LEADING the crosser rather than chasing it.
///
/// Pure pursuit scores 0 by construction, the ideal constant-bearing lead for
/// this scene is ~26 deg, and the live guidance holds ~33 (see
/// [`track_lead_angle`]) - it flies the lead slightly hot on the way in. The
/// bound sits below all of that with margin, so it fails a chase and passes any
/// solution that actually leads.
#[cfg(feature = "debug")]
const LEAD_MIN_DEG: f32 = 12.0;

/// How long the launch beat holds the trigger after a torpedo has ARMED, in
/// seconds of in-step time.
///
/// A settle beat, and deliberately NOT the whole `fired && armed && detonated
/// && gate_damaged` chain - that is exactly what [`assert_launch_chain`] then
/// asserts, and gating on it left four invariants unfailable: a dud torpedo
/// could only surface as a deadline stall on this beat's name, never as the
/// message that names WHICH link broke. The beat delivers the stimulus (an
/// armed torpedo is in flight); whether it DETONATED and DAMAGED the target is
/// the assertion's question.
///
/// Sized off the flight: the gate sits ~900 m out and a torpedo caps at ~350 m/s
/// from a standing start, so a healthy launch chain closes in ~5s. The bay
/// keeps launching while the trigger is down, so this window also covers a
/// second shot.
#[cfg(feature = "debug")]
const LAUNCH_SETTLE_SECS: f32 = 10.0;

/// How long the lead beat holds after the FIRST midcourse sample, in seconds of
/// in-step time.
///
/// A settle beat, for the same reason: gating on the lead ANGLE is the
/// comparison [`assert_leads_the_crosser`] makes, so a pure-pursuit guidance
/// would stall this beat instead of failing invariant 5 with its measured
/// angle. The stimulus is a torpedo flying the midcourse leg; the angle it held
/// is the assertion's question.
///
/// Sized off [`LEAD_SAMPLE_RANGE`]: the window is 140 m wide and a midcourse
/// torpedo crosses it at ~310 m/s, so ~0.5s covers the whole leg. This is three
/// times that, so the running maximum has seen the leg out.
#[cfg(feature = "debug")]
const LEAD_SETTLE_SECS: f32 = 1.5;

/// The script type, named once so the step list and its helpers agree.
#[cfg(feature = "debug")]
type Script = nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates>;

/// The scripted run: raise the stance and hold the trigger through a launch
/// window on the gate range, then load the CROSSING range and do it again
/// against a fast lateral mover, where the guidance also has to hold a lead
/// angle over [`LEAD_MIN_DEG`].
///
/// Not the stock `nova_autopilot()` preset: every beat waits on the value it
/// depends on - `WeaponsHot`, a torpedo arming, a midcourse leg being flown -
/// so a slow load or a slow intercept delays the walk instead of truncating it.
/// No beat reads a quantity an assertion decides; the two settles state their
/// reasons on [`LAUNCH_SETTLE_SECS`] and [`LEAD_SETTLE_SECS`]. The
/// per-step deadlines NAME the beat that stalled. Their sum outgrew
/// `DEFAULT_DEADLINE_SECS` when the loop encode (60s) and the door beats
/// joined the walk, so a stall late in the walk can hit the generic
/// collector deadline first; raise `NOVA_AUTOPILOT_DEADLINE` when
/// diagnosing one to get the stalled beat's name.
///
/// The DOOR beats run as their own short round BEFORE the gate round: shut
/// frame at rest, one trigger pull, a fresh cold-coasting torpedo caught in
/// the open iris, salvo taken back (see [`clear_the_door_salvo`] for why it
/// must not fly on), close watched, shut frame again. They cannot follow the
/// gate round: this range's 300 m blasts out-reach the 300 m near gate, so the
/// round's own ordnance destroys the firing ship ~1.4 s after the first pair
/// launches - which no earlier beat ever noticed, because everything after
/// the launch reads resources and the crossing round loads a fresh ship.
/// Each door beat waits on the muzzle-door progress the driver writes, so a
/// door that never opens or never closes stalls the walk by name instead of
/// shipping a wrong frame.
#[cfg(feature = "debug")]
fn torpedo_script() -> Script {
    let script = Script::new()
        // Every step re-presses whatever the script is holding down; see
        // `hold_inputs` for why this must be the plugin hook and not a system.
        .input(hold_inputs)
        .step("load the range")
        .enter(GameStates::Loading)
        .until(and(scenario_is(RANGE_ID), player_ship_present()))
        .deadline(20.0)
        .add()
        .step("frame the bay muzzle")
        .on_enter(frame_the_bay_muzzle)
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("capture the iris shut")
        .on_enter(|world: &mut World| shoot(world, "bay-doors-shut.png"))
        .until(and(
            the_iris_is_open(false),
            shot_written("bay-doors-shut.png"),
        ))
        .deadline(5.0)
        .add()
        // The stance stays raised from here on; the gate round's own "raise
        // the weapons" then passes on the already-hot safety.
        .step("raise the weapons for the door proof")
        .on_enter(|world: &mut World| world.resource_mut::<HeldInput>().combat = true)
        .until(weapons_are_hot())
        .deadline(6.0)
        .add()
        .step("catch a torpedo in the open iris")
        .on_enter(|world: &mut World| world.resource_mut::<HeldInput>().fire = true)
        .until(and(the_iris_is_open(true), a_torpedo_is_emerging()))
        .deadline(6.0)
        .add()
        .step("capture the iris open")
        .on_enter(|world: &mut World| shoot(world, "bay-doors-open.png"))
        .until(shot_written("bay-doors-open.png"))
        .deadline(5.0)
        .add()
        // EVERY frame, not just the entry one. The bay launches on its own
        // reload clock, and a launch that lands in the same frame as the entry
        // despawn is fired by a system ordered after this one - it survives,
        // arms, and takes the ship down with it ~1.4 s later. The still that
        // follows never noticed, but the loop cycle below needs the bay it
        // just blew up. Keeping the trigger off cannot prevent that round;
        // taking it back on the next frame can.
        .step("let the iris close")
        .on_enter(clear_the_door_salvo)
        .each(|world: &mut World, elapsed: f32, frame: u32| {
            hold_inputs(world, elapsed, frame);
            clear_the_door_salvo(world);
        })
        .until(the_iris_is_open(false))
        .deadline(8.0)
        .add()
        .step("capture the iris shut again")
        .on_enter(|world: &mut World| shoot(world, "bay-doors-shut-again.png"))
        .until(shot_written("bay-doors-shut-again.png"))
        .deadline(5.0)
        .add()
        // The section page's loop: the same door cycle again, at the same
        // framing, recorded this time. It runs as a SECOND cycle rather than
        // around the three stills because nothing may be shot while a loop is
        // open - a screenshot and a loop frame are the same window capture,
        // and the second one asked for in a frame is dropped.
        .step("open the torpedo bay loop")
        .on_enter(|world: &mut World| {
            // The loop is a close-up of the hardware. The range's own
            // instrument - the aim line, the arming sphere, the flown trail -
            // is for a developer watching a guidance run, and drawn across a
            // 43 m bay it is the loudest thing in the frame.
            *world.resource_mut::<RangeGizmos>() = RangeGizmos::Off;
            loop_start(world, BAY_LOOP);
        })
        .until(frames(2))
        .add()
        // The same wait as `catch a torpedo in the open iris`, on a longer
        // clock: a deadline counts REAL seconds and the bay may have just
        // started a reload interval when the trigger goes down. Measured at
        // 1.6 s for the still on the software floor. The extra room is for the
        // UNARMED walk, where `Time<Real>` is wall clock and a slow frame is
        // charged in full; armed, the capture pins that clock to the frame
        // step and the draw costs the budget nothing - see "What a step
        // deadline counts" in `nova_debug::harness`.
        .step("fire through the iris for the loop")
        .on_enter(|world: &mut World| world.resource_mut::<HeldInput>().fire = true)
        .until(and(the_iris_is_open(true), a_torpedo_is_emerging()))
        .deadline(20.0)
        .add()
        // ONE launch. The trigger comes off here rather than at the next
        // beat: a held trigger is a standing order, and the bay was reloading
        // into a second launch that the door beat then cancelled - an iris
        // seen starting to reopen and thinking better of it. Released, the
        // round already in the air flies on and the iris shuts behind it,
        // which is the cycle this loop is of.
        //
        // Long enough for the ordnance to run out of the frame under its own
        // drive, short of the ~1.4 s at which this range's 300 m blast reaches
        // back and takes the ship - and the bay - with it.
        .step("let the ordnance run out")
        .on_enter(release_the_trigger)
        .until(elapsed(0.8))
        .add()
        .step("shut the iris behind it")
        .on_enter(clear_the_door_salvo)
        .until(the_iris_is_open(false))
        .deadline(8.0)
        .add()
        .step("hold the shut iris")
        .until(elapsed(0.6))
        .add()
        .step("close the torpedo bay loop")
        .on_enter(|world: &mut World| {
            loop_end(world, BAY_LOOP);
            *world.resource_mut::<RangeGizmos>() = RangeGizmos::Diagnostic;
        })
        .until(loop_written(BAY_LOOP))
        .deadline(60.0)
        .add();
    let script = fire_round(script, GATE_ROUND);
    let script = script
        // Wait for a scene that is DEMONSTRABLY the crossing one: it carries a
        // DISTINCT scenario id, so `CurrentScenario` naming it can only mean the
        // second load landed. Paired with the ship and the crosser being up,
        // since those are what the round goes on to use.
        //
        // Not "wait for the ship to be gone, then back": there is no such
        // frame. `on_load_scenario` queues the scoped despawns and fires
        // `OnStartEvent` on the SAME `Commands`
        // (nova_scenario/src/loader/lifecycle.rs:162-253), so the teardown and
        // the respawn land in one flush and a gone-then-present pair stalls out
        // its deadline instead.
        .step("load the crossing range")
        .on_enter(load_crossing_range)
        .until(and(
            scenario_is(CROSSING_ID),
            and(player_ship_present(), crosser_present()),
        ))
        .deadline(15.0)
        .add()
        .step("assert the switch took the ordnance")
        .on_enter(assert_the_switch_took_the_ordnance)
        .add();
    fire_round(script, CROSSING_ROUND)
        // Keep the trigger down: the bay keeps launching, and each fresh
        // torpedo gets another run at the intercept while the crosser keeps
        // moving.
        .step("lead the crosser")
        .until(lead_sample_settled())
        .deadline(20.0)
        .add()
        .step("assert the guidance led the crosser")
        .on_enter(assert_leads_the_crosser)
        .add()
        // Drain the correctness salvo, then launch exactly one pair for the
        // comparison loop. Otherwise the held trigger leaves several old paths
        // over the two paths the figure is meant to compare.
        .step("clear the correctness salvo")
        .on_enter(clear_torpedoes)
        .until(frames(2))
        .add()
        .step("launch one comparison pair")
        .on_enter(|world: &mut World| world.resource_mut::<HeldInput>().fire = true)
        .until(torpedo_pair_present())
        .deadline(6.0)
        .add()
        .step("release the comparison pair")
        .on_enter(|world: &mut World| world.resource_mut::<HeldInput>().fire = false)
        .until(frames(2))
        .add()
        // The weave frame, taken LAST and on the CROSSING range: the crosser
        // walks the corridor sideways, so by now a torpedo's leg is several
        // times the gate range's and long enough to draw a turn of the helix.
        // The gate scene cannot show the weave at all - every gate sits inside
        // the terminal fade band, where the weave is deliberately off.
        .step("let a torpedo fly a trail worth framing")
        .until(weave_trail_flown())
        .deadline(8.0)
        .add()
        .step("frame the terminal weave")
        .on_enter(frame_the_weave)
        .until(frames(SETTLE_FRAMES))
        .add()
        .step("open the torpedo type loop")
        .on_enter(|world| loop_start(world, TYPES_LOOP))
        .add()
        .step("hold the straight and weaving trails")
        .until(elapsed(4.0))
        .add()
        .step("close the torpedo type loop")
        .on_enter(|world| loop_end(world, TYPES_LOOP))
        .until(loop_written(TYPES_LOOP))
        .deadline(60.0)
        .add()
        .step("capture the terminal weave")
        .on_enter(|world: &mut World| shoot(world, "variant-torpedo-weave.png"))
        .until(shot_written("variant-torpedo-weave.png"))
        .deadline(5.0)
        .add()
}

#[cfg(feature = "debug")]
fn clear_torpedoes(world: &mut World) {
    world.resource_mut::<HeldInput>().fire = false;
    *world.resource_mut::<RangeGizmos>() = RangeGizmos::TrailsOnly;
    let torpedoes: Vec<Entity> = world
        .query_filtered::<Entity, With<TorpedoProjectileMarker>>()
        .iter(world)
        .collect();
    for torpedo in torpedoes {
        world.despawn(torpedo);
    }
}

/// Take the trigger off the bay: stop re-pressing AND release the key.
///
/// Both halves, because `hold_inputs` re-presses every frame and never
/// releases: dropping the flag alone leaves Space down, and a bay reads a
/// held trigger as a standing order. It reloads, launches again and re-opens
/// the iris it had just started to shut.
#[cfg(feature = "debug")]
fn release_the_trigger(world: &mut World) {
    world.resource_mut::<HeldInput>().fire = false;
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
}

/// End the door proof: release the trigger and take back the salvo it fired.
///
/// The despawn is the load-bearing half. This range's 300 m blasts out-reach
/// the near gate 300 m away, so a torpedo allowed to fly on detonates the
/// whole SHIP out from under the walk ~1.4 s after launch - which the gate
/// round itself never notices (its assertions read resources, and the
/// crossing round loads a fresh ship), but the door proof does: the closing
/// iris it waits on would despawn with the bay. Not [`clear_torpedoes`]:
/// that one also puts the range into its comparison-shot [`RangeGizmos`]
/// dressing, which must stay off here.
///
/// Idempotent, and run every frame of the closing step rather than once: see
/// the step for the same-frame launch that outlives a single sweep.
#[cfg(feature = "debug")]
fn clear_the_door_salvo(world: &mut World) {
    release_the_trigger(world);
    let torpedoes: Vec<Entity> = world
        .query_filtered::<Entity, With<TorpedoProjectileMarker>>()
        .iter(world)
        .collect();
    for torpedo in torpedoes {
        world.despawn(torpedo);
    }
}

#[cfg(feature = "debug")]
fn torpedo_pair_present() -> Arc<nova_debug::harness::Predicate> {
    Arc::new(|world: &World| {
        world
            .try_query_filtered::<Entity, With<TorpedoProjectileMarker>>()
            .is_some_and(|mut query| query.iter(world).take(2).count() == 2)
    })
}

/// Put the camera over ONE torpedo's flown trail for the weave frame: a
/// near-PLAN view, framed to the trail's own extent.
///
/// The framing is the whole point of the shot. Down the chase camera's axis a
/// corkscrew is foreshortened into a smear and reads as nothing; from above,
/// the helix projects onto the flight plane as a wave and the trail says
/// plainly whether the ordnance is evading or staggering.
///
/// It frames the LONGEST trail in the air rather than the whole salvo, and
/// sizes the camera off that trail. Framed to fit every torpedo at once, the
/// corridor is several kilometres wide and an ~110 m swing is a couple of
/// pixels, which is a picture of nothing.
#[cfg(feature = "debug")]
fn frame_the_weave(world: &mut World) {
    // The HUD chrome sits over the corridor at this framing.
    nova_protocol::nova_debug::harness::hide_hud(world);
    // The longest WEAVING trail: the range fires both types off one trigger, so
    // the longest trail outright is as likely to be a Lance running dead
    // straight, and this shot exists to show the corkscrew.
    let trail = world
        .iter_entities()
        .filter(|entity| entity.contains::<TorpedoProjectileMarker>() && is_weaving(entity))
        .filter_map(|entity| entity.get::<RangeFlightPath>())
        .max_by(|a, b| trail_extent(a).total_cmp(&trail_extent(b)))
        .map(|path| path.0.clone())
        .unwrap_or_default();
    // Nothing in the air: frame the corridor the crossing scene uses, so the
    // shot is still a picture of the range rather than of the origin.
    let (centre, extent) = if trail.is_empty() {
        (Vec3::new(0.0, 0.0, -60.0), 120.0)
    } else {
        let first = trail[0];
        let last = trail[trail.len() - 1];
        ((first + last) * 0.5, first.distance(last).max(40.0))
    };
    // Height set off the trail so it fills the frame; tilted ~15 degrees off
    // vertical because looking straight down -Y is a `look_at` singularity
    // against the default up vector.
    let height = extent * 0.8;
    nova_protocol::nova_debug::harness::pose_camera(
        world,
        Meters3::from_engine(centre + Vec3::new(0.0, height, height * 0.27)),
        Meters3::from_engine(centre),
    );
}

/// Put the camera off the ship's bow, looking back at a torpedo bay's muzzle
/// face: the frame all three door captures share.
///
/// Framed on ONE bay - the ship mounts two, and both fire (and so open and
/// close) in lockstep off the same trigger, so either tells the story and a
/// shot sized to catch both head-on puts each iris a few pixels wide. A 3/4
/// view rather than straight down the bore: edge-on, the petals' outward
/// fold vanishes into a line, while from here it reads as depth against the
/// recessed throat.
#[cfg(feature = "debug")]
fn frame_the_bay_muzzle(world: &mut World) {
    // The HUD reticle sits exactly where the muzzle is at this framing.
    nova_protocol::nova_debug::harness::hide_hud(world);
    let Some(section) = world
        .try_query_filtered::<&GlobalTransform, With<TorpedoSectionMarker>>()
        .and_then(|mut query| query.iter(world).next().copied())
    else {
        return;
    };
    // Just off the door face and a little above it, not the muzzle itself:
    // aiming AT the muzzle hangs the housing off the top-left corner, because
    // everything the shot is of lies aft of and below the point the ordnance
    // leaves from. transform_point, not translation + offset: it carries the
    // section's rotation AND any assembly scale into the framing.
    let aim = section.transform_point(Vec3::new(0.0, 0.2, -1.2));
    // 42 m out and ~60 degrees off the bore, ABEAM the pair of bays rather than
    // in front of them: the ship mounts two side by side, 20 m of door face on
    // 20 m of length, and the lens spans 1.47 times its distance, so the
    // housing fills something over a third of the frame width and an iris -
    // the SUBJECT - is readable at the size a docs page draws a 1280-wide
    // loop. It stood at 69 m, where the bay was a sixth of the frame on a
    // field of black and the upscale made a correctly-sized recording look
    // like a badly-sized one.
    //
    // The ANGLE is the second thing this framing has had to fix, and it moves
    // in two directions at once. At 33 degrees the lens stood almost down the
    // bore: the bays' 20 m of length collapsed into their door face, so the
    // housing read as a squat box. Swinging out to a three-quarter fixes that
    // and costs the round, as long as the lens stays IN FRONT of the door -
    // the ordnance leaves along the bore, straight at a camera parked on that
    // side of it, and fills the frame from the near plane instead of flying
    // anywhere. So the lens sits AFT of the door face instead, looking forward
    // along the hull: the length reads, the petals still fold toward the
    // camera rather than edge-on, and the torpedo departs across the frame and
    // away.
    let eye = section.transform_point(Vec3::new(3.3, 1.8, -4.0));
    nova_protocol::nova_debug::harness::pose_camera(
        world,
        Meters3::from_engine(eye),
        Meters3::from_engine(aim),
    );
}

/// One full launch chain - fired, armed, detonated, target damaged - appended to
/// `script`. Called once per scene, which is what makes invariant 6 a claim
/// about the chain holding somewhere other than where it was written.
#[cfg(feature = "debug")]
fn fire_round(script: Script, round: &'static str) -> Script {
    script
        // Raise the combat stance and wait for the safety to actually go hot.
        // Pressing fire before it does latches nothing, forever: the safety
        // DENIES a press that arrives while cold, and a held key produces no
        // fresh Start edge once hot. The outcome assertions below caught
        // exactly that - both ranges fired nothing for a while after the
        // safety landed.
        .step("raise the weapons")
        .on_enter(|world: &mut World| world.resource_mut::<HeldInput>().combat = true)
        .until(weapons_are_hot())
        .deadline(6.0)
        .add()
        .step("hold the trigger")
        .on_enter(|world: &mut World| world.resource_mut::<HeldInput>().fire = true)
        .until(and(torpedo_armed(), elapsed(LAUNCH_SETTLE_SECS)))
        .deadline(22.0)
        .add()
        .step("assert the launch chain")
        .on_enter(move |world: &mut World| assert_launch_chain(world, round))
        .add()
        .step("assert the warhead cleared its own hull")
        .on_enter(move |world: &mut World| {
            assert_the_warhead_clears_the_hull_that_fired_it(world, round);
            assert_the_ordnance_makes_its_authored_cruise(world, round);
        })
        .add()
}

/// Load the crossing range, and clear the per-round state the fresh scene has to
/// re-establish: the observed outcomes, the approach metric (the gate round's
/// torpedoes already drove it down, and invariant 5 is a claim about the
/// CROSSING scene) and the held trigger. The stance stays raised - the fresh
/// ship's safety re-derives it from the held input, and `raise the weapons`
/// waits for that.
#[cfg(feature = "debug")]
fn load_crossing_range(world: &mut World) {
    let config = {
        let game_assets = world.resource::<GameAssets>();
        let sections = world.resource::<GameSections>();
        crossing_range(game_assets, sections)
    };
    *world.resource_mut::<RangeOutcome>() = RangeOutcome::default();
    *world.resource_mut::<ArmingSafety>() = ArmingSafety::default();
    *world.resource_mut::<BestCruiseFraction>() = BestCruiseFraction::default();
    world.resource_mut::<BestApproach>().0 = f32::INFINITY;
    *world.resource_mut::<BestLeadDeg>() = BestLeadDeg::default();
    // RELEASE the trigger, do not merely stop re-pressing it. `ButtonInput`
    // only yields a fresh `just_pressed` on a not-pressed -> pressed edge, and
    // nothing else releases a synthesized key: leaving it latched from the gate
    // round would make the crossing round's press a no-op, so the fresh ship
    // would never fire.
    world.resource_mut::<HeldInput>().fire = false;
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .release(KeyCode::Space);
    // Snapshot what the gate round leaves in the air, for invariant 7 below.
    let in_the_air: Vec<Entity> = world
        .try_query_filtered::<Entity, With<TempEntity>>()
        .map(|mut query| query.iter(world).collect())
        .unwrap_or_default();
    world.resource_mut::<TransientsAtSwitch>().0 = in_the_air;
    info!("range: loading the crossing range");
    world.trigger(LoadScenario::strict(config));
}

/// Invariant 7: a scene switch takes every transient the old scene left in the
/// air.
///
/// Ordnance and its cosmetics are parented to nothing, so scenario scoping is
/// the ONLY thing that can delete them. A torpedo blast that outlives the
/// teardown is a live damage volume in the next scene, and it applies to
/// whatever spawns inside it - the reported Retry bug, where the blast that
/// killed the player destroyed the RELOADED scenario's asteroid. Checked here
/// because this is the only harness that both detonates warheads and switches
/// scenes.
#[cfg(feature = "debug")]
fn assert_the_switch_took_the_ordnance(world: &mut World) {
    let at_switch = std::mem::take(&mut world.resource_mut::<TransientsAtSwitch>().0);
    // Delivery guard: with the trigger held to the last frame there are
    // torpedoes, blasts and gate debris alive at the switch. An empty list
    // means the assert below proves nothing.
    assert!(
        !at_switch.is_empty(),
        "range: the gate round left NOTHING in the air at the switch - the \
         teardown check below would pass vacuously"
    );
    let leaked: Vec<Entity> = at_switch
        .iter()
        .copied()
        .filter(|entity| world.get_entity(*entity).is_ok())
        .collect();
    let names: Vec<String> = leaked
        .iter()
        .map(|entity| {
            world
                .get::<Name>(*entity)
                .map(|name| name.to_string())
                .unwrap_or_else(|| format!("{entity:?}"))
        })
        .collect();
    assert!(
        leaked.is_empty(),
        "range: {} of {} transient(s) survived the range switch ({}) - the old \
         scene's ordnance is loose in the new one",
        leaked.len(),
        at_switch.len(),
        names.join(", ")
    );
    info!(
        "range: the switch took all {} transient(s) the gate round left in the air",
        at_switch.len()
    );
    let elapsed = world.resource::<Time>().elapsed_secs();
    nova_probe::probe_marker(
        world,
        "outcome: the scene switch took the ordnance",
        serde_json::json!({ "t": elapsed, "transients": at_switch.len() }),
    );
}

/// The player ship's weapons safety has gone hot.
#[cfg(feature = "debug")]
fn weapons_are_hot() -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    Arc::new(|world: &World| {
        world
            .try_query_filtered::<&WeaponsHot, With<PlayerSpaceshipMarker>>()
            .is_some_and(|mut query| query.iter(world).any(|hot| hot.0))
    })
}

/// The live scenario is the one named `id`.
#[cfg(feature = "debug")]
fn scenario_is(id: &'static str) -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    resource_where::<CurrentScenario>(move |current| {
        current.0.as_ref().is_some_and(|config| config.id == id)
    })
}

/// The crossing target exists.
///
/// Gated on alongside the ship, not implied by it: the round's approach
/// invariant is measured against this target, and the ship spawning does not
/// imply the scenario's objects have.
#[cfg(feature = "debug")]
fn crosser_present() -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    any_entity::<With<RangeCrosser>>()
}

/// A torpedo has left the bay and ARMED - the strictly weaker prefix of the
/// chain [`assert_launch_chain`] decides.
#[cfg(feature = "debug")]
fn torpedo_armed() -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    resource_where::<RangeOutcome>(|outcome| outcome.fired && outcome.armed)
}

/// Every torpedo bay's muzzle door sits at the asked-for end of its travel.
///
/// ALL bays, not any: the ship mounts two firing in lockstep, and the shut
/// frames must show no cracked-open iris anywhere. False while no bay
/// exists, so a beat waits out a scene load instead of passing vacuously.
/// Reads the same [`SectionAnimations`] progress the driver writes - a door
/// that never opens or never closes stalls its beat by name.
#[cfg(feature = "debug")]
fn the_iris_is_open(open: bool) -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    Arc::new(move |world: &World| {
        world
            .try_query_filtered::<&SectionAnimations, With<TorpedoSectionMarker>>()
            .is_some_and(|mut query| {
                let mut seen = false;
                let all_at_end = query.iter(world).all(|animations| {
                    seen = true;
                    animations
                        .cue_progress(SectionAnimationCue::MuzzleDoor)
                        .is_some_and(|progress| {
                            if open {
                                progress >= 1.0
                            } else {
                                progress <= 0.0
                            }
                        })
                });
                seen && all_at_end
            })
    })
}

/// A cold-launched torpedo hangs a few tens of metres past the muzzle: far
/// enough out to be IN the iris frame, not yet on top of the camera.
///
/// `remaining` counts down from the bay's 0.6 s `ignition_delay`, so
/// 0.2..0.4 puts the launch 0.2-0.4 s old - 31 to 47 m past the muzzle
/// face on the 80 m/s ejection charge, mid-frame for
/// [`frame_the_bay_muzzle`]'s pose. Sized to OVERLAP the door: the iris
/// finishes opening 0.25 s after the launch that triggered it, so on the
/// proof's single trigger pull the catch lands in the 0.25-0.4 s slice
/// where the door reads fully open and the round is still framed.
#[cfg(feature = "debug")]
fn a_torpedo_is_emerging() -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    Arc::new(|world: &World| {
        world
            .try_query::<&TorpedoColdLaunch>()
            .is_some_and(|mut query| {
                query
                    .iter(world)
                    .any(|cold| (0.2..=0.4).contains(&cold.remaining))
            })
    })
}

/// Some torpedo in the air has flown far enough for its trail to SHOW the
/// weave.
///
/// The weave frame needs a torpedo mid-flight with a path behind it, and the
/// launch beat can perfectly well end on a frame between a detonation and the
/// next launch - which framed an empty corridor. Sized at
/// [`WEAVE_TRAIL_LENGTH`] of flown ground.
#[cfg(feature = "debug")]
fn weave_trail_flown() -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    Arc::new(|world: &World| {
        world
            .iter_entities()
            .filter(|entity| is_weaving(entity))
            .filter_map(|entity| entity.get::<RangeFlightPath>())
            .any(|path| Meters::from_engine(trail_extent(path)) >= WEAVE_TRAIL_LENGTH)
    })
}

/// How much ground a trail covers, end to end. Both types run essentially
/// straight over this distance, so the end-to-end span is a fair stand-in for
/// the flown length and costs nothing to take.
///
/// Ungated: `draw_guidance_gizmos` picks the longest trail with it, and that
/// system is registered unconditionally.
fn trail_extent(path: &RangeFlightPath) -> f32 {
    match (path.0.first(), path.0.last()) {
        (Some(first), Some(last)) => first.distance(*last),
        _ => 0.0,
    }
}

/// Whether this entity is a torpedo that actually WEAVES.
///
/// The range flies both shipped types off one trigger, so "the longest trail in
/// the air" is a coin flip between a corkscrew and a straight run - and the
/// weave shot is worthless framed on the straight one. Everything about the
/// picture that has to be a weave asks here first.
#[cfg(feature = "debug")]
fn is_weaving(entity: &bevy::ecs::world::EntityRef) -> bool {
    entity
        .get::<TorpedoWeave>()
        .is_some_and(|weave| weave.angle > 0.0)
}

/// A torpedo has flown the midcourse leg [`track_lead_angle`] samples over.
#[cfg(feature = "debug")]
fn lead_sample_settled() -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    Arc::new(|world: &World| {
        let Some(first) = world
            .get_resource::<BestLeadDeg>()
            .and_then(|best| best.first_sample_at)
        else {
            return false;
        };
        world
            .get_resource::<Time>()
            .is_some_and(|time| time.elapsed_secs() - first >= LEAD_SETTLE_SECS)
    })
}

/// Invariants 1-4: a torpedo fired, armed, detonated, and its blast damaged a
/// target. On the crossing round this is also invariant 6 - the same chain held
/// in a second scene - since reaching it means every earlier beat resolved.
#[cfg(feature = "debug")]
fn assert_launch_chain(world: &mut World, round: &str) {
    let outcome = world.resource::<RangeOutcome>();
    assert!(
        outcome.fired,
        "range ({round}): no torpedo fired in the window"
    );
    assert!(
        outcome.armed,
        "range ({round}): no torpedo armed in the window"
    );
    assert!(
        outcome.detonated,
        "range ({round}): no torpedo detonated in the window"
    );
    assert!(
        outcome.gate_damaged,
        "range ({round}): no gate took blast damage in the window"
    );
    if round == CROSSING_ROUND {
        assert_eq!(
            outcome.contact_duds, 0,
            "range ({round}): {} torpedo(s) hit the sole target and died before detonating",
            outcome.contact_duds
        );
    }
    info!("range: {round} - fired -> armed -> detonated -> gate damaged, all observed");
    let elapsed = world.resource::<Time>().elapsed_secs();
    let beat = serde_json::json!({ "t": elapsed, "round": round });
    nova_probe::probe_marker(world, "outcome: torpedo fired", beat.clone());
    nova_probe::probe_marker(world, "outcome: torpedo armed", beat.clone());
    nova_probe::probe_marker(world, "outcome: torpedo detonated", beat.clone());
    nova_probe::probe_marker(world, "outcome: gate damaged", beat);
    if round == CROSSING_ROUND {
        let crossing = serde_json::json!({ "t": elapsed });
        nova_probe::probe_marker(
            world,
            "outcome: torpedoes detonate before contact",
            crossing.clone(),
        );
        nova_probe::probe_marker(
            world,
            "outcome: launch chain holds in the crossing scene",
            crossing,
        );
    }
}

/// Invariant 9: a warhead arms clear of the hull that fired it.
///
/// The authored fuze is the CREATOR's number and says nothing about the ship
/// carrying the bay. On this hull it is satisfied while the torpedo is still
/// running down its own launcher, so the range grades the arming instant
/// against the launching hull's own arm plus the warhead's blast instead.
#[cfg(feature = "debug")]
fn assert_the_warhead_clears_the_hull_that_fired_it(world: &mut World, round: &str) {
    let safety = world.resource::<ArmingSafety>();
    assert!(
        safety.armings > 0,
        "range ({round}): no torpedo armed, so the launch safety was never measured"
    );
    assert!(
        safety.clearance > safety.hull_radius,
        "range ({round}): the clearance {:.1} m does not even clear the launching \
         hull's own arm of {:.1} m - the snapshot lost the blast radius",
        Meters::from_engine(safety.clearance).get(),
        Meters::from_engine(safety.hull_radius).get(),
    );
    assert!(
        safety.tightest_arming_separation >= safety.clearance,
        "range ({round}): a torpedo armed {:.1} m from the hull that fired it, \
         inside the {:.1} m it was launched under - the carrier is standing in \
         its own blast",
        Meters::from_engine(safety.tightest_arming_separation).get(),
        Meters::from_engine(safety.clearance).get(),
    );
    let hull_radius = Meters::from_engine(safety.hull_radius).get();
    let clearance = Meters::from_engine(safety.clearance).get();
    let tightest = Meters::from_engine(safety.tightest_arming_separation).get();
    info!(
        "range: {round} - {} arming(s), hull arm {hull_radius:.1} m, clearance \
         {clearance:.1} m, tightest arming separation {tightest:.1} m",
        safety.armings
    );
    let elapsed = world.resource::<Time>().elapsed_secs();
    nova_probe::probe_marker(
        world,
        "outcome: a warhead arms clear of the hull that fired it",
        serde_json::json!({
            "t": elapsed,
            "round": round,
            "hull_radius_m": hull_radius,
            "clearance_m": clearance,
            "tightest_arming_separation_m": tightest,
            "armings": safety.armings,
        }),
    );
}

/// Invariant 10: the ordnance drives up to the cruise it was authored with.
///
/// The thrust taper is what could take this away. It eases thrust off over the
/// last share of the authored speed, and a band written as a FIXED width in
/// u/s is a different share of every type: sensible on a fast one and most of
/// a slow one's whole envelope. A type that never reaches its band is a type
/// whose authored cruise is fiction.
#[cfg(feature = "debug")]
fn assert_the_ordnance_makes_its_authored_cruise(world: &mut World, round: &str) {
    let best = world.resource::<BestCruiseFraction>().0;
    assert!(
        best >= CRUISE_FRACTION_FLOOR,
        "range ({round}): the fastest torpedo made {:.0}% of its authored cruise \
         along the nose (need {:.0}%) - the thrust taper is stranding the \
         ordnance below the speed it was written with",
        best * 100.0,
        CRUISE_FRACTION_FLOOR * 100.0,
    );
    info!(
        "range: {round} - the ordnance made {:.0}% of its authored cruise",
        best * 100.0
    );
    let elapsed = world.resource::<Time>().elapsed_secs();
    nova_probe::probe_marker(
        world,
        "outcome: the ordnance makes its authored cruise",
        serde_json::json!({ "t": elapsed, "round": round, "cruise_fraction": best }),
    );
}

/// Invariant 5: the guidance LED the crossing target rather than chasing it.
///
/// The PN solution was only ever LOGGED before; asserting it is what turns it
/// into a regression-tested claim.
#[cfg(feature = "debug")]
fn assert_leads_the_crosser(world: &mut World) {
    let lead = world.resource::<BestLeadDeg>().deg;
    let approach = world.resource::<BestApproach>().0;
    assert!(
        lead > LEAD_MIN_DEG,
        "range ({CROSSING_ROUND}): the torpedo steered {lead:.1} deg ahead of the \
         line of sight (need more than {LEAD_MIN_DEG}) - the guidance is chasing \
         the crosser, not leading it"
    );
    info!(
        "range: {CROSSING_ROUND} - lead angle {lead:.1} deg, closest approach {:.1} m",
        Meters::from_engine(approach).get()
    );
    let elapsed = world.resource::<Time>().elapsed_secs();
    nova_probe::probe_marker(
        world,
        "outcome: torpedo leads the crosser",
        serde_json::json!({ "t": elapsed, "lead_deg": lead, "closest_approach": approach }),
    );
}
