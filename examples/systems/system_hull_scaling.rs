//! system_hull_scaling: the two reference hulls of the derived-figure sweep,
//! measured side by side.
//!
//! Every flight, AI, weapon and destruction figure which is fixed in world
//! units, seconds or counts really depends on the hull, the target or the
//! round. Each item of that sweep is a BALANCE change as well as a fix, so
//! each one is measured on the salvage skiff fixture (the smallest reference
//! hull) and on the industrial carrier fixture (the largest) before and after.
//! This range is where those measurements are taken, so a "before" figure in
//! the ledger is a reading rather than a recollection.
//!
//! | # | marker | claim |
//! | - | - | - |
//! | 1 | `outcome: the reference hulls span the size the sweep assumes` | the carrier's structural arm and live section count are each an order of magnitude over the skiff's, so a constant that works on one is not evidence about the other |
//! | 2 | `outcome: both hulls publish a live attitude envelope` | each hull publishes both ceilings off its own live geometry, which is the input every derived figure in the sweep reads |
//! | 3 | `outcome: the computer is pinned to the largest shipped hull` | the intact carrier clears its structural ceiling by a small margin and the skiff clears its own by a wide one, so the controller's torque is visible on the big hull and invisible on the small one |
//! | 4 | `outcome: a bigger hull is seen from further away` | each hull publishes a radar signature derived from its own structure, and the carrier is lockable from several times the distance the skiff is |
//! | 5 | `outcome: the hull inputs are recorded` | RECORD: arm, envelope, cells, mass, inertia, summed computer torque, both ceilings, the live section census and the lock range, per hull |
//! | 6 | `outcome: a hull burns at the size of the hull` | each hull is killed where it is parked, and the fireball its death lights is scaled by its own containment radius against the gunship the look was cut on |
//!
//! Claim 6 is the last beat because it ENDS both hulls: the death is read one
//! frame after the kill, and nothing is measured on either hull afterwards.
//!
//! Claim 5 asserts NOTHING. It is the balance table, read against a named
//! before/after reference and never against a threshold.
//!
//! The hulls are parked far apart and given no controller demand and no AI, so
//! nothing here is a statement about flying: the subject is the geometry every
//! other range's constant is supposed to be derived from - and, at the end,
//! the one derived figure a player reads straight off that geometry.
//!
//! Headless smoke test (needs a display, e.g. `Xvfb :99 & DISPLAY=:99`):
//! ```text
//! NOVA_AUTOPILOT=1 cargo run --example system_hull_scaling --features debug
//! # look for: `hull scaling: fixture_skiff: ...`,
//! #           `hull scaling: fixture_carrier: ...`,
//! #           `hull scaling: fixture_skiff burns at ...`,
//! #           `autopilot: cycle complete, no panic`
//! ```

#[path = "../shared/dev_fixtures/mod.rs"]
mod dev_fixtures;

#[cfg(feature = "debug")]
use std::sync::Arc;

use bevy::prelude::*;
use clap::Parser;
use nova_protocol::prelude::*;

#[derive(Parser)]
#[command(name = "system_hull_scaling")]
#[command(version = "1.0.0")]
#[command(
    about = "The two reference hulls of the derived-figure sweep, measured side by side. Autopilot-only correctness range",
    long_about = None
)]
struct Cli;

/// What the readings call the small reference hull: the unarmed needle.
#[cfg(feature = "debug")]
const SKIFF: &str = "fixture_skiff";

/// What the readings call the large reference hull, the largest one built here.
#[cfg(feature = "debug")]
const CARRIER: &str = "fixture_carrier";

/// The skiff's scenario id.
const SKIFF_ID: &str = "hull_scaling_skiff";

/// The carrier's scenario id.
const CARRIER_ID: &str = "hull_scaling_carrier";

/// How far apart the two hulls are parked, m. Well over the sum of their
/// envelopes, so neither is inside the other's collider set and the reading of
/// one is not a reading of a collision.
const SEPARATION: Meters = Meters(4_000.0);

/// In-step seconds a beat gets to reach its world condition.
///
/// Over the fleet's usual step deadline for the reason `system_hud_shell`
/// gives: CI runs the correctness pass on a software rasterizer, where one
/// frame of 2 081 sections costs seconds, and the settle beat here waits on a
/// mass solve that needs several of them. A backstop that names a hung beat,
/// not a budget the range is held to.
#[cfg(feature = "debug")]
const STEP_DEADLINE_SECS: f32 = 120.0;

/// In-step seconds both hulls are given to link their colliders and publish
/// their first envelope.
#[cfg(feature = "debug")]
const SETTLE_SECS: f32 = 4.0;

/// The size ratio the sweep's premise needs the two hulls to actually have.
///
/// A DELIVERY GUARD against the catalog, not an authored number: every item in
/// the sweep argues that a constant tuned on one of these hulls is wrong on the
/// other, and that argument is only worth making while the two really are this
/// far apart. Re-tune the fleet so the carrier is four times the skiff rather
/// than an order of magnitude over it, and this fails and says so.
#[cfg(feature = "debug")]
const ARM_RATIO_FLOOR: f32 = 4.0;

/// The live-section ratio the same premise needs. The carrier is 2 081 sections
/// against the skiff's 21.
#[cfg(feature = "debug")]
const CELL_RATIO_FLOOR: f32 = 20.0;

/// The torque headroom the INTACT carrier must keep over its structural
/// ceiling, as a fraction of that ceiling.
///
/// `DEFAULT_MAX_TORQUE` is pinned here and nowhere else. Below the floor the
/// largest shipped hull is torque-bound with every computer alive, which is the
/// regime the constant used to declare unreachable; above the ceiling the
/// margin is wide enough that losing computers costs the hull nothing, and the
/// number goes back to being invisible on everything that ships. Re-tune the
/// controller, or the carrier, and this says which way it moved.
#[cfg(feature = "debug")]
const CARRIER_HEADROOM_FLOOR: f32 = 0.05;

/// The other side of that band.
#[cfg(feature = "debug")]
const CARRIER_HEADROOM_CEILING: f32 = 0.20;

/// The headroom the skiff must keep, over the same ceiling.
///
/// The same constant has to be invisible on a small hull: a needle is
/// structure-bound on one computer and stays sharp however much of it is shot
/// away, so its margin is a different order of magnitude, not a nearby number.
#[cfg(feature = "debug")]
const SKIFF_HEADROOM_FLOOR: f32 = 10.0;

/// The hull [`HULK_PYRE`] was cut against, m.
///
/// Mirrored from `nova_gameplay::integrity::pyre`, which keeps it private: the
/// range states the rule independently and fails if the shipped one is moved
/// without this being moved with it.
#[cfg(feature = "debug")]
const PYRE_REFERENCE_RADIUS: Meters = Meters(55.2);

/// How close a lit fireball has to be to the scale its hull asks for.
///
/// The scale is a division, so the only slack wanted is the float's.
#[cfg(feature = "debug")]
const PYRE_SCALE_TOLERANCE: f32 = 1.0e-3;

/// How much bigger the carrier's death must be than the skiff's.
///
/// The same argument the arm ratio makes, on the one number a player sees: one
/// fixed fireball for every hull put a firecracker over a carrier and swallowed
/// a skiff whole. Flatten the scale back to a constant and this fails.
#[cfg(feature = "debug")]
const PYRE_SCALE_RATIO_FLOOR: f32 = 2.0;

/// How much further the carrier must be lockable from than the skiff.
///
/// A ship's radar signature is derived from its live structure and the
/// machinery on it, so the fleet's two extremes must not answer a scanner with
/// the same figure: the skiff is a contact a picket finds late and the carrier
/// one it finds from across the volume. The shipped hulls sit near 3x. Flatten
/// the model back toward one range for every ship and this fails and says so.
#[cfg(feature = "debug")]
const LOCK_RANGE_RATIO_FLOOR: f32 = 2.0;

/// The script type, named once so the step list and its helpers agree.
#[cfg(feature = "debug")]
type Script = nova_protocol::nova_debug::harness::AutopilotPlugin<GameStates>;

fn main() -> bevy::app::AppExit {
    let _ = Cli::parse();
    let mut app = AppBuilder::new().with_game_plugins(range_plugin).build();

    #[cfg(feature = "debug")]
    {
        app.add_plugins(nova_probe::NovaProbePlugin::default().without_frametime());
        app.add_plugins(scaling_script());
    }

    app.run()
}

fn range_plugin(app: &mut App) {
    app.add_systems(OnEnter(GameAssetsStates::Loaded), setup_range);
}

fn setup_range(mut commands: Commands, game_assets: Res<GameAssets>) {
    commands.trigger(LoadScenario::strict(scaling_range(&game_assets)));
}

/// The range: the two reference hulls parked far apart in flat space, neither
/// flown, neither steered.
fn scaling_range(game_assets: &GameAssets) -> ScenarioConfig {
    let hull = |id: &str, name: &str, design: ShipDesign, look: ShipLook, x: Meters| {
        EventActionConfig::SpawnScenarioObject(ScenarioObjectConfig {
            base: BaseScenarioObjectConfig {
                id: id.to_string(),
                name: name.to_string(),
                position: Meters3::new(x.get(), 0.0, 0.0),
                rotation: Quat::IDENTITY,
            },
            kind: ScenarioObjectKind::Spaceship(SpaceshipConfig {
                controller: SpaceshipController::None,
                allegiance: None,
                design: ShipDesignSource::Inline(design),
                look,
                ..default()
            }),
        })
    };

    ScenarioConfig {
        description: "The two reference hulls of the derived-figure sweep, parked and measured."
            .to_string(),
        events: vec![ScenarioEventConfig {
            label: None,
            position: None,
            name: EventConfig::OnStart,
            once: None,
            filters: vec![],
            actions: [
                vec![
                    hull(
                        SKIFF_ID,
                        "Skiff",
                        dev_fixtures::skiff(),
                        ShipLook::styled("base/salvage"),
                        -SEPARATION / 2.0,
                    ),
                    hull(
                        CARRIER_ID,
                        "Carrier",
                        dev_fixtures::carrier(),
                        ShipLook::styled("base/industrial"),
                        SEPARATION / 2.0,
                    ),
                ],
                ThreePointRig::around("hull scaling", Meters3::ZERO, 40.0).actions(),
            ]
            .concat(),
        }],
        ..ScenarioConfig::new(
            "hull_scaling_range".to_string(),
            "Hull Scaling Range".to_string(),
            game_assets.cubemap.clone().into(),
            ScenarioWorldType::void(&InterfaceFeatureType::VOID_WORLD),
        )
    }
}

/// The scripted run: load both hulls, let avian link and weigh them, read them.
#[cfg(feature = "debug")]
fn scaling_script() -> Script {
    Script::new()
        .step("load both reference hulls")
        .enter(GameStates::Loading)
        .until(both_hulls_measured())
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("let both hulls settle")
        .until(elapsed(SETTLE_SECS))
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("measure both reference hulls")
        .on_enter(measure_both_hulls)
        .add()
        .step("kill both reference hulls")
        .on_enter(kill_both_hulls)
        .until(both_deaths_burning())
        .deadline(STEP_DEADLINE_SECS)
        .add()
        .step("read both fireballs")
        .on_enter(measure_both_pyres)
        .add()
}

/// The containment radius each hull had the frame before it died, kept because
/// the hull itself is gone by the time its fireball is read.
#[cfg(feature = "debug")]
#[derive(Resource, Clone, Copy, Debug)]
struct HullsKilled {
    /// The skiff's, m.
    skiff: Meters,
    /// The carrier's, m.
    carrier: Meters,
}

/// End both hulls where they are parked, recording what each was first.
#[cfg(feature = "debug")]
fn kill_both_hulls(world: &mut World) {
    let killed = HullsKilled {
        skiff: read_hull(world, SKIFF_ID).envelope,
        carrier: read_hull(world, CARRIER_ID).envelope,
    };
    world.insert_resource(killed);
    for id in [SKIFF_ID, CARRIER_ID] {
        let root = weighed_hull(world, id)
            .unwrap_or_else(|| panic!("hull scaling: hull '{id}' is present"));
        world.entity_mut(root).insert(IntegrityDestroyMarker);
    }
}

/// Both deaths have thrown both of their halves.
#[cfg(feature = "debug")]
fn both_deaths_burning() -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    Arc::new(|world: &World| hulk_pyres(world).len() >= 4)
}

/// Every live whole-hull fireball: where it burns, and the scale it was lit at.
#[cfg(feature = "debug")]
fn hulk_pyres(world: &World) -> Vec<(Vec3, f32)> {
    let Some(mut lit) = world.try_query::<(&GlobalTransform, &PyreEffectMarker)>() else {
        return vec![];
    };
    lit.iter(world)
        .filter(|(_, pyre)| pyre.hulk)
        .map(|(at, pyre)| (at.translation(), pyre.scale))
        .collect()
}

/// The scale one death was lit at, from the two halves it threw.
#[cfg(feature = "debug")]
fn death_scale(halves: &[(Vec3, f32)], label: &str) -> f32 {
    assert_eq!(
        halves.len(),
        2,
        "hull scaling: {label} threw {} whole-hull instances, not the flash AND the pieces",
        halves.len(),
    );
    assert!(
        (halves[0].1 - halves[1].1).abs() < PYRE_SCALE_TOLERANCE,
        "hull scaling: {label} lit its two halves at different sizes, {} and {}",
        halves[0].1,
        halves[1].1,
    );
    halves[0].1
}

/// The last beat: read the two deaths, and hold each against the hull it came
/// out of.
#[cfg(feature = "debug")]
fn measure_both_pyres(world: &mut World) {
    let killed = *world.resource::<HullsKilled>();
    let lit = hulk_pyres(world);
    // The hulls are parked either side of the origin, so which wreck a
    // fireball came out of is its own position.
    let (skiff_lit, carrier_lit): (Vec<_>, Vec<_>) = lit.iter().partition(|(at, _)| at.x < 0.0);
    let skiff = death_scale(&skiff_lit, SKIFF);
    let carrier = death_scale(&carrier_lit, CARRIER);

    for (label, scale, envelope) in [
        (SKIFF, skiff, killed.skiff),
        (CARRIER, carrier, killed.carrier),
    ] {
        let expected = envelope.get() / PYRE_REFERENCE_RADIUS.get();
        assert!(
            (scale - expected).abs() < PYRE_SCALE_TOLERANCE,
            "hull scaling: {label} reaches {:.1} m and should burn at {expected:.2}x the              {:.1} m hull the look was cut on, but its death was lit at {scale:.2}x",
            envelope.get(),
            PYRE_REFERENCE_RADIUS.get(),
        );
    }
    let ratio = carrier / skiff.max(f32::EPSILON);
    assert!(
        ratio >= PYRE_SCALE_RATIO_FLOOR,
        "hull scaling: the carrier's death is only {ratio:.1}x the skiff's ({carrier:.2}x          against {skiff:.2}x) - one fireball for every hull is the thing this range is here          to catch",
    );
    info!(
        "hull scaling: {SKIFF} burns at {skiff:.2}x, {CARRIER} at {carrier:.2}x, ratio {ratio:.1}x"
    );
    nova_probe::probe_marker(
        world,
        "outcome: a hull burns at the size of the hull",
        serde_json::json!({
            "skiff_scale": skiff,
            "carrier_scale": carrier,
            "skiff_envelope_m": killed.skiff.get(),
            "carrier_envelope_m": killed.carrier.get(),
            "reference_m": PYRE_REFERENCE_RADIUS.get(),
            "ratio": ratio,
        }),
    );
}

/// Both hulls are present AND have been weighed: a root avian has not measured
/// yet publishes an infinite torque ceiling, which is the honest answer while
/// its colliders are still being linked and a useless one to record.
#[cfg(feature = "debug")]
fn both_hulls_measured() -> Arc<nova_protocol::nova_debug::harness::Predicate> {
    Arc::new(|world: &World| {
        [SKIFF_ID, CARRIER_ID].iter().all(|id| {
            weighed_hull(world, id).is_some_and(|root| {
                world
                    .get::<avian3d::prelude::ComputedAngularInertia>(root)
                    .is_some_and(|inertia| {
                        inertia
                            .principal_angular_inertia_with_local_frame()
                            .0
                            .max_element()
                            > 0.0
                    })
                    && world.get::<HullRadius>(root).is_some()
            })
        })
    })
}

/// The hull with this scenario id, off a borrowed world.
#[cfg(feature = "debug")]
fn weighed_hull(world: &World, id: &str) -> Option<Entity> {
    let mut hulls = world.try_query_filtered::<(Entity, &EntityId), With<SpaceshipRootMarker>>()?;
    hulls
        .iter(world)
        .find(|(_, entity_id)| entity_id.0 == id)
        .map(|(entity, _)| entity)
}

/// Everything about one hull that a derived figure in the sweep reads.
#[cfg(feature = "debug")]
#[derive(Clone, Copy, Debug)]
struct HullInputs {
    /// Live sections.
    cells: usize,
    /// Centre of mass to the furthest live FACE - the arm the attitude ceiling
    /// and the arrival rule read.
    arm: Meters,
    /// Centre of mass to the furthest live collider POINT - the radius the HUD
    /// shells stand outside of.
    envelope: Meters,
    /// What avian weighed the hull at, kg.
    mass: f32,
    /// The largest principal moment of inertia - the axis the attitude ceiling
    /// budgets against.
    inertia: f32,
    /// Summed authored `max_torque` over the live flight computers.
    torque: f32,
    /// Live flight computers.
    controllers: usize,
    /// Live thruster sections.
    thrusters: usize,
    /// Live weapon sections: turrets, torpedo bays and railguns together.
    weapons: usize,
    /// `sum(max_torque) / I`, rad/s2.
    torque_ceiling: f32,
    /// `LOAD_LIMIT / arm`, rad/s2.
    structural_ceiling: f32,
    /// What the hull returns to a scanner, derived from its live structure.
    signature: Meters,
    /// How far that signature is lockable from, under the shipped sensitivity
    /// and before any observer's own cap.
    lock_range: Meters,
}

#[cfg(feature = "debug")]
impl HullInputs {
    /// Which ceiling the hull actually feels.
    fn binds(self) -> &'static str {
        if self.torque_ceiling < self.structural_ceiling {
            "torque"
        } else {
            "structure"
        }
    }

    /// How much torque authority the hull has over its structural ceiling, as a
    /// fraction of that ceiling. Negative on a torque-bound hull.
    fn headroom(self) -> f32 {
        if self.structural_ceiling > 0.0 && self.structural_ceiling.is_finite() {
            self.torque_ceiling / self.structural_ceiling - 1.0
        } else {
            f32::INFINITY
        }
    }
}

#[cfg(feature = "debug")]
fn read_hull(world: &mut World, id: &str) -> HullInputs {
    use avian3d::prelude::{ComputedAngularInertia, ComputedMass};

    let root =
        weighed_hull(world, id).unwrap_or_else(|| panic!("hull scaling: hull '{id}' is present"));
    let arm = world.get::<HullRadius>(root).map_or(0.0, |radius| **radius);
    let envelope = world
        .get::<HullEnvelopeRadius>(root)
        .map_or(0.0, |radius| **radius);
    let mass = world
        .get::<ComputedMass>(root)
        .map_or(0.0, |mass| mass.value());
    let inertia = world
        .get::<ComputedAngularInertia>(root)
        .map_or(0.0, |inertia| {
            inertia
                .principal_angular_inertia_with_local_frame()
                .0
                .max_element()
        });

    let signature = world.get::<LockSignature>(root).map_or(0.0, |sig| **sig);
    let sensitivity = world
        .get_resource::<TargetingSettings>()
        .map_or(0.0, |settings| settings.signature_range_per_unit);

    let cells = world
        .query_filtered::<&ChildOf, (With<SectionMarker>, Without<SectionInactiveMarker>)>()
        .iter(world)
        .filter(|parent| parent.parent() == root)
        .count();
    let torque: f32 = world
        .query_filtered::<(&ControllerSectionTuning, &ChildOf), Without<SectionInactiveMarker>>()
        .iter(world)
        .filter(|(_, parent)| parent.parent() == root)
        .map(|(tuning, _)| tuning.max_torque.max(0.0))
        .sum();
    let controllers = world
        .query_filtered::<&ChildOf, (
            With<ControllerSectionMarker>,
            Without<SectionInactiveMarker>,
        )>()
        .iter(world)
        .filter(|parent| parent.parent() == root)
        .count();
    let thrusters = world
        .query_filtered::<&ChildOf, (With<ThrusterSectionMarker>, Without<SectionInactiveMarker>)>()
        .iter(world)
        .filter(|parent| parent.parent() == root)
        .count();
    let turrets = world
        .query_filtered::<&ChildOf, (With<TurretSectionMarker>, Without<SectionInactiveMarker>)>()
        .iter(world)
        .filter(|parent| parent.parent() == root)
        .count();
    let bays = world
        .query_filtered::<&ChildOf, (With<TorpedoSectionMarker>, Without<SectionInactiveMarker>)>()
        .iter(world)
        .filter(|parent| parent.parent() == root)
        .count();
    let railguns = world
        .query_filtered::<&ChildOf, (With<RailgunSectionMarker>, Without<SectionInactiveMarker>)>()
        .iter(world)
        .filter(|parent| parent.parent() == root)
        .count();

    // Engine boundary: both radii are measured off the sections' avian
    // colliders, so both arrive in world units.
    let envelope_model = AttitudeEnvelope::new(torque, inertia, Meters::from_engine(arm));
    HullInputs {
        cells,
        arm: Meters::from_engine(arm),
        envelope: Meters::from_engine(envelope),
        mass,
        inertia,
        torque,
        controllers,
        thrusters,
        weapons: turrets + bays + railguns,
        torque_ceiling: envelope_model.torque_ceiling,
        structural_ceiling: envelope_model.structural_ceiling,
        signature: Meters::from_engine(signature),
        lock_range: Meters::from_engine(signature * sensitivity),
    }
}

#[cfg(feature = "debug")]
fn log_hull(label: &str, hull: HullInputs) {
    info!(
        "hull scaling: {label}: cells={} arm={:.1} m envelope={:.1} m mass={:.0} kg \
         inertia={:.3e} torque={:.0} controllers={} thrusters={} weapons={} \
         torque_ceiling={:.4} rad/s2 structural_ceiling={:.4} rad/s2 binds={} headroom={:+.1}% \
         signature={:.0} m lock_range={:.1} km",
        hull.cells,
        hull.arm.get(),
        hull.envelope.get(),
        hull.mass,
        hull.inertia,
        hull.torque,
        hull.controllers,
        hull.thrusters,
        hull.weapons,
        hull.torque_ceiling,
        hull.structural_ceiling,
        hull.binds(),
        hull.headroom() * 100.0,
        hull.signature.get(),
        hull.lock_range.get() / 1_000.0,
    );
}

#[cfg(feature = "debug")]
fn hull_payload(hull: HullInputs) -> serde_json::Value {
    serde_json::json!({
        "cells": hull.cells,
        "arm_m": hull.arm.get(),
        "envelope_m": hull.envelope.get(),
        "mass_kg": hull.mass,
        "inertia": hull.inertia,
        "torque": hull.torque,
        "controllers": hull.controllers,
        "thrusters": hull.thrusters,
        "weapons": hull.weapons,
        "torque_ceiling": hull.torque_ceiling,
        "structural_ceiling": hull.structural_ceiling,
        "binds": hull.binds(),
        "headroom": hull.headroom(),
        "signature_m": hull.signature.get(),
        "lock_range_m": hull.lock_range.get(),
    })
}

/// The one beat: read both hulls, assert the premise the sweep rests on, and
/// record the table the ledger quotes.
#[cfg(feature = "debug")]
fn measure_both_hulls(world: &mut World) {
    let skiff = read_hull(world, SKIFF_ID);
    let carrier = read_hull(world, CARRIER_ID);
    log_hull(SKIFF, skiff);
    log_hull(CARRIER, carrier);

    let arm_ratio = carrier.arm.get() / skiff.arm.get().max(f32::EPSILON);
    let cell_ratio = carrier.cells as f32 / skiff.cells.max(1) as f32;
    assert!(
        arm_ratio >= ARM_RATIO_FLOOR && cell_ratio >= CELL_RATIO_FLOOR,
        "hull scaling: the sweep's premise is that a figure tuned on one reference hull is \
         not evidence about the other, but the carrier is only {arm_ratio:.1}x the skiff's \
         arm ({:.1} m against {:.1} m) over {cell_ratio:.1}x its sections ({} against {})",
        carrier.arm.get(),
        skiff.arm.get(),
        carrier.cells,
        skiff.cells,
    );
    nova_probe::probe_marker(
        world,
        "outcome: the reference hulls span the size the sweep assumes",
        serde_json::json!({
            "arm_ratio": arm_ratio,
            "cell_ratio": cell_ratio,
        }),
    );

    for (label, hull) in [(SKIFF, skiff), (CARRIER, carrier)] {
        assert!(
            hull.arm > Meters::ZERO
                && hull.inertia > 0.0
                && hull.structural_ceiling.is_finite()
                && hull.torque_ceiling.is_finite(),
            "hull scaling: {label} publishes no live attitude envelope (arm {:.2} m, \
             inertia {:.3e}, ceilings {:.4} / {:.4} rad/s2); every derived figure in the \
             sweep reads these and would fall back to a constant",
            hull.arm.get(),
            hull.inertia,
            hull.torque_ceiling,
            hull.structural_ceiling,
        );
    }
    nova_probe::probe_marker(
        world,
        "outcome: both hulls publish a live attitude envelope",
        serde_json::json!({
            "skiff_binds": skiff.binds(),
            "carrier_binds": carrier.binds(),
        }),
    );

    assert!(
        carrier.headroom() >= CARRIER_HEADROOM_FLOOR
            && carrier.headroom() <= CARRIER_HEADROOM_CEILING,
        "hull scaling: the shipped flight computer is pinned to this hull - ten of them are \
         supposed to put the intact carrier just over its structural ceiling - but it sits at \
         {:+.1}% ({:.4} rad/s2 of torque against {:.4} rad/s2 of structure, {:.0} of torque \
         over {:.3e} of inertia on a {:.1} m arm)",
        carrier.headroom() * 100.0,
        carrier.torque_ceiling,
        carrier.structural_ceiling,
        carrier.torque,
        carrier.inertia,
        carrier.arm.get(),
    );
    assert!(
        skiff.headroom() >= SKIFF_HEADROOM_FLOOR,
        "hull scaling: the same computer has to be invisible on a small hull, but the skiff \
         keeps only {:+.1}% over its structural ceiling ({:.4} against {:.4} rad/s2) - a \
         needle that can be made blunt by losing torque is a retune that went too far",
        skiff.headroom() * 100.0,
        skiff.torque_ceiling,
        skiff.structural_ceiling,
    );
    nova_probe::probe_marker(
        world,
        "outcome: the computer is pinned to the largest shipped hull",
        serde_json::json!({
            "carrier_headroom": carrier.headroom(),
            "skiff_headroom": skiff.headroom(),
            "carrier_torque": carrier.torque,
            "carrier_controllers": carrier.controllers,
        }),
    );

    let lock_ratio = carrier.lock_range.get() / skiff.lock_range.get().max(f32::EPSILON);
    assert!(
        skiff.signature > Meters::ZERO
            && carrier.signature > Meters::ZERO
            && lock_ratio >= LOCK_RANGE_RATIO_FLOOR,
        "hull scaling: a ship's radar return is supposed to come from its own structure, but \
         the carrier is lockable from only {lock_ratio:.1}x the skiff's range \
         ({:.1} km against {:.1} km, signatures {:.0} m against {:.0} m)",
        carrier.lock_range.get() / 1_000.0,
        skiff.lock_range.get() / 1_000.0,
        carrier.signature.get(),
        skiff.signature.get(),
    );
    nova_probe::probe_marker(
        world,
        "outcome: a bigger hull is seen from further away",
        serde_json::json!({
            "lock_range_ratio": lock_ratio,
            "skiff_lock_range_m": skiff.lock_range.get(),
            "carrier_lock_range_m": carrier.lock_range.get(),
        }),
    );

    nova_probe::probe_marker(
        world,
        "outcome: the hull inputs are recorded",
        serde_json::json!({
            SKIFF: hull_payload(skiff),
            CARRIER: hull_payload(carrier),
        }),
    );
    info!("hull scaling: both reference hulls measured");
}
