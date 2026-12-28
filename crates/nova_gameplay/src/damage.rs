//! Nova's typed-damage layer: authored weapon damage, and the rule that decides
//! how far a round TRAVELS through what it hits.
//!
//! [`crate::integrity::health`] owns the HP store: one `on_damage` observer
//! subtracts `HealthApplyDamage.amount`, marks the node at zero, and propagates
//! up `ChildOf`. Damage reaching it is final - [`apply_damage`] is the single
//! place a weapon enters that store.
//!
//! A damage TYPE is not a set of multipliers. It is a way of travelling, which
//! is the thing a player can watch happen: a Kinetic slug punches (high per-hit,
//! and it carries on only through what it destroys), a Pierce round rakes (lower
//! per-hit, dealt in full to every layer it crosses, alive or dead). Closing
//! speed feeds each type's own resource - damage for Kinetic, power for Pierce.
//!
//! This module is the shared vocabulary every hit goes through - the turret, the
//! torpedo, a torpedo's blast, and a ram: [`DamageType`], the
//! [`ProjectileDamage`] a projectile carries, the [`SectionClass`] label a hit
//! lands on, the closing-speed curves, and the travel rule
//! ([`spend_piercing_damage`]) that decides whether a round survives what it
//! just hit.
//!
//! Closing speed here is an ENGINE quantity: it comes off an avian
//! `LinearVelocity`, so it is world units per second and a world unit is 10 m.
//! Where a curve is anchored on an AUTHORED field the doc quotes that field in
//! meters, because meters is what a creator reads in the content file.

use avian3d::prelude::*;
use bevy::prelude::*;

use crate::{
    impact_sound::prelude::{ImpactSounds, ImpactSurface},
    integrity::{
        carve::prelude::{record_blast_marks, record_damage_mark, HitPlace},
        health::prelude::{Health, HealthApplyDamage, HealthZeroMarker},
    },
    markers::SectionMarker,
};

/// The damage types and colours, blast spawning, the closing-speed curves, the
/// travel rule and `NovaDamagePlugin`.
pub mod prelude {
    pub use super::{
        apply_blast_damage, apply_damage, closing_speed, damage_type_color, hit_bite,
        kinetic_damage_multiplier, nova_blast, pierce_power_multiplier, pierce_remainder,
        representative_kinetic_damage, spend_piercing_damage, DamageType, NovaBlast,
        NovaDamagePlugin, NovaDamageSystems, ProjectileDamage, SectionClass, SurfaceImpact,
        NEUTRALIZED_BULLET_MASS, PIERCE_BASE_POWER, REFERENCE_CLOSING_SPEED,
    };
}

/// How a projectile hurts: two bullet types that differ in how they TRAVEL, plus
/// the torpedo's blast.
///
/// Neither bullet type is a multiplier on the other. A slug and a penetrator do
/// different things to a stack of sections, and that difference is visible from
/// the cockpit - which is the whole reason the resistance table it replaced is
/// gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum DamageType {
    /// The punch. High per-hit damage, and closing speed makes it HARDER. It
    /// carries on only through what it DESTROYS, spending its damage as the
    /// budget - so it is the answer to one thin target, and it stops dead at
    /// anything it cannot kill.
    Kinetic,
    /// The rake. Lower per-hit damage, NOT scaled by speed, dealt in full to
    /// every layer it crosses whether that layer died or not. Closing speed
    /// feeds its POWER instead - how much thickness it gets through - so it is
    /// the answer to something deep.
    Pierce,
    /// Concussive area damage: the torpedo's blast. Not a bullet type, so it
    /// has no closing-speed term. Radial falloff sets its pressure; structural
    /// sections stop or attenuate that pressure along centre rays.
    Explosive,
}

/// What a projectile deals per hit, and what it has left to keep going with.
///
/// Making weapon damage AUTHORED (not emergent from bullet mass x velocity) is
/// the point of the typed pass: "a slug does X, a penetrator does Y" cannot come
/// out of one kinetic formula.
///
/// `amount` means the same thing to both types - the damage ONE hit deals,
/// before the Kinetic speed curve - but only Kinetic spends it: a slug's damage
/// IS its budget, and it shrinks as the round kills its way forward. A
/// penetrator's `amount` never changes; it pays for travel out of [`power`],
/// a wholly separate resource in HIT POINT units of section thickness.
///
/// [`power`]: ProjectileDamage::power
#[derive(Component, Clone, Copy, Debug, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProjectileDamage {
    /// Damage one hit deals, before the Kinetic speed curve. For a Kinetic round
    /// this doubles as the budget and decays; for a Pierce round it is flat.
    pub amount: f32,
    /// PIERCE ONLY: thickness the round can still get through, priced in the
    /// MAX health of each layer it crosses. Unused by the other types.
    pub power: f32,
    /// Which travel rule and which speed curve this projectile uses.
    pub kind: DamageType,
}

impl ProjectileDamage {
    /// A freshly fired round: full [`PIERCE_BASE_POWER`], which only a Pierce
    /// round reads.
    pub fn new(amount: f32, kind: DamageType) -> Self {
        Self {
            amount,
            power: PIERCE_BASE_POWER,
            kind,
        }
    }
}

/// Which section kind a collider belongs to: the ship computer's label for it.
///
/// A discriminant-only mirror of `nova_ship`'s `SectionKind` (which carries
/// per-kind config), inserted alongside each section's kind marker (see the
/// `*_section` bundles) so one query resolves what a section IS. `nova_interface`
/// reads it for section codes, glyphs and descriptions. Colliders without it
/// (asteroids, debris) are simply not sections; nothing in the
/// damage path branches on it.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum SectionClass {
    /// Hull section: armored structure.
    Hull,
    /// Thruster section: propulsion.
    Thruster,
    /// Controller section: the command core.
    Controller,
    /// Turret section: the kinetic weapon mount.
    Turret,
    /// Torpedo section: the explosive weapon mount.
    Torpedo,
    /// Railgun section: the spinal kinetic lance the HULL aims.
    Railgun,
    /// Docking section: the telescoping port two hulls lock together with.
    Docking,
    /// Cargo intake section: the accordion-doored mouth canisters enter by.
    CargoIntake,
    /// Mining section: the emitter that cuts ore out of a locked rock.
    Mining,
}

impl SectionClass {
    /// Whether this kind of section is a WEAPON: it carries a magazine, so it
    /// can run dry and it can be reloaded.
    ///
    /// One method rather than the same three-variant match written out
    /// wherever the question is asked. A kind enumerated by hand in several
    /// places is the shape that produced most of the railgun review's
    /// findings: a fourth weapon needs every copy edited, and nothing catches
    /// the one that was missed.
    pub fn is_weapon(self) -> bool {
        matches!(self, Self::Turret | Self::Torpedo | Self::Railgun)
    }
}

/// Physical mass given to a turret bullet so the emergent kinetic term rounds
/// to nothing.
///
/// [`on_impact_collision_deal_damage`](crate::integrity::core) computes damage
/// from `effective_mass = m_bullet * m_ship / (m_bullet + m_ship)` (~ `m_bullet`
/// since a ship is far heavier), so a near-zero bullet mass makes the impact
/// contribution negligible
/// next to nova's authored [`ProjectileDamage`], leaving the typed amount as
/// the only weapon damage. Gravity is unaffected: `gravity_well_system` applies
/// a mass-INDEPENDENT acceleration (`forces.apply_linear_acceleration`), and
/// Sensor bullets take no contact forces, so a tiny mass changes neither flight
/// nor knockback. Kept small but non-zero to avoid a zero-mass dynamic body.
pub const NEUTRALIZED_BULLET_MASS: f32 = 1.0e-6;

/// The closing speed both bullet curves read exactly 1.0 at, in world units
/// per second - the curves are graded against an avian `LinearVelocity`, and a
/// world unit is 10 m.
///
/// Chosen as the shipped PDC's `muzzle_speed`, which a creator reads in the
/// content file as 1000 m/s on both PDC prototypes, and which is also the speed
/// [`representative_kinetic_damage`] authored the historical per-hit against.
/// A round fired from a station-keeping ship at a station-keeping target closes
/// at exactly its muzzle speed, so the normal engagement multiplier is 1.0 and
/// every authored `bullet_damage` keeps the feel it was tuned for. Everything
/// speed adds or removes is therefore a deliberate departure from a
/// station-keeping duel, not a silent rebalance of the catalog.
pub const REFERENCE_CLOSING_SPEED: f32 = 100.0;

/// Floor on the Kinetic damage curve: a stern chase HURTS a slug, but a round
/// that catches its target from behind must still land a hit worth firing (and
/// a round overtaken by a faster ship, whose closing speed is negative, must
/// not deal zero or negative damage).
const KINETIC_DAMAGE_FLOOR: f32 = 0.25;

/// Ceiling on the Kinetic damage curve. A PDC compounds per-hit damage by fire
/// rate, so the head-on case is the one that can run away: 2.0 doubles a
/// charging pass and no more, which at the shipped 4.0/hit x 100 rounds/s is
/// ~800 DPS - punchy, still not a delete button.
const KINETIC_DAMAGE_CEILING: f32 = 2.0;

/// Floor on the Pierce power curve: a stern-chase penetrator arrives with half
/// its rated power and rakes half as deep, but it never becomes inert.
const PIERCE_POWER_FLOOR: f32 = 0.5;

/// Ceiling on the Pierce power curve: treble power, which is the difference
/// between raking a corvette's flank and raking it end to end. Above that a
/// rake is crossing more ship than anything shipped is deep.
const PIERCE_POWER_CEILING: f32 = 3.0;

/// Thickness a Pierce round spawns able to cross, in hit points of section MAX
/// health, at the reference closing speed.
///
/// Priced against the shipped catalog: a light hull is 60, a thruster 70, a
/// controller or torpedo bay 100, a turret 130 and a reinforced hull 200. 300
/// therefore rakes three or four light sections, or barely gets past ONE
/// reinforced hull block - which is the spaced-armour intuition the max-health
/// pricing exists for. The first playtest knob to turn if pierce feels weak or
/// oppressive.
pub const PIERCE_BASE_POWER: f32 = 300.0;

/// Closing speed of a round against what it is about to hit: the component of
/// their relative velocity along the round's own line of flight, in
/// units/second.
///
/// Positive means the two are converging. Projecting onto the ROUND's line (not
/// onto the line between the two bodies) is what makes this stable at the
/// impact site: at contact the two bodies are touching, so the vector between
/// them is near zero and its direction is noise, while a bullet's velocity is
/// never zero. It also gives the term the intended meaning - a target sliding
/// sideways is not fleeing, and does not change the round's arrival energy.
pub fn closing_speed(round_velocity: Vec3, target_velocity: Vec3) -> f32 {
    let Some(line) = round_velocity.try_normalize() else {
        return 0.0;
    };
    (round_velocity - target_velocity).dot(line)
}

/// How much harder a Kinetic round hits at `closing_speed`: the speed ratio
/// against [`REFERENCE_CLOSING_SPEED`], clamped to
/// `[KINETIC_DAMAGE_FLOOR, KINETIC_DAMAGE_CEILING]`.
///
/// LINEAR in closing speed on purpose. The engine's own ram model
/// ([`impact_damage`](crate::integrity::core::impact_damage)) is an impulse
/// term (linear in speed) plus an absorbed-energy term (quadratic), and at
/// bullet speeds the quadratic half dominates so hard that the full curve reads
/// ~3.9x at twice the reference - which would turn the ~400 DPS PDC into ~1600
/// on a head-on pass. The impulse half keeps the same direction and the same
/// anchor with a magnitude a point-defense weapon can carry.
pub fn kinetic_damage_multiplier(closing_speed: f32) -> f32 {
    (closing_speed / REFERENCE_CLOSING_SPEED).clamp(KINETIC_DAMAGE_FLOOR, KINETIC_DAMAGE_CEILING)
}

/// How much deeper a Pierce round rakes at `closing_speed`: the same speed
/// ratio, clamped to `[PIERCE_POWER_FLOOR, PIERCE_POWER_CEILING]`.
///
/// Same linear shape as the Kinetic curve - the depth a rigid penetrator
/// reaches scales with the momentum it arrives with - but it buys an entirely
/// different resource. It prices what crossing a layer COSTS, never what the
/// layer takes, so a penetrator's per-hit damage is the number the weapon
/// authored no matter how the two ships are moving.
pub fn pierce_power_multiplier(closing_speed: f32) -> f32 {
    (closing_speed / REFERENCE_CLOSING_SPEED).clamp(PIERCE_POWER_FLOOR, PIERCE_POWER_CEILING)
}

/// The identifying color of a damage type, for HUD conveyance (the ammo readout
/// colors its pips by the loaded round's type). Opaque hue - callers apply
/// their own alpha (lit vs dim). Kinetic is the readout's historical amber so a
/// Kinetic weapon looks unchanged; the others are distinct hues (steel blue,
/// red-orange) that read on the dark HUD behind the pip outline.
pub fn damage_type_color(kind: DamageType) -> Color {
    match kind {
        // The original ammo-readout amber (LIT_COLOR's hue) - unchanged look.
        DamageType::Kinetic => Color::srgb(1.0, 0.75, 0.2),
        // Hardened penetrator: cold steel blue.
        DamageType::Pierce => Color::srgb(0.6, 0.75, 1.0),
        // Concussive: red-orange fire.
        DamageType::Explosive => Color::srgb(1.0, 0.4, 0.15),
    }
}

/// A round meeting a SURFACE: where it landed, and which weapon class paid.
///
/// The report seam the hit voice reads, and deliberately not
/// [`HealthApplyDamage`]. Health is a store, and a scripted `destroy` or a test
/// rig spends hit points through it without anything having struck anything;
/// this fires only where a weapon knew the point of contact, which is the same
/// condition that earns a crater.
///
/// It does NOT propagate. The hit belongs to the collider that was struck and
/// to no ancestor of it, so a cue reading this needs no "am I the original
/// target" guard, and `at` is the contact point rather than the target's
/// origin.
#[derive(EntityEvent, Clone, Copy, Debug)]
pub struct SurfaceImpact {
    /// The collider that was struck.
    pub entity: Entity,
    /// The round or blast that struck, the same entity
    /// [`HealthApplyDamage::source`] names, so a cue can read what the round
    /// carries (its marker, its authored sound). `None` when nothing struck:
    /// a scripted blast with no body behind it.
    pub source: Option<Entity>,
    /// Which weapon class paid for the hit - the round-side half of "what hit
    /// what". The target-side half is the struck body's
    /// [`ImpactSurface`](crate::impact_sound::ImpactSurface).
    pub kind: DamageType,
    /// Where it landed, in world space.
    pub at: Vec3,
}

/// Spend `amount` hit points on `target`, attributed to `source`, landing at
/// `place`.
///
/// The single point at which a weapon enters the health store, so every
/// weapon - turret, torpedo blast, ram - lands identically. It is a plain
/// trigger: damage is still one number, and nothing between the weapon and
/// [`on_damage`](crate::integrity::health) reinterprets it.
///
/// `place` goes to a different store, and that split is the point: health
/// remembers how MUCH was spent, [`DamageMarks`] remembers WHERE, and a body
/// that changes shape needs both. `None` is for damage that genuinely happened
/// nowhere - a scripted `destroy`, a test rig - and costs the target nothing
/// but its shape staying whole.
///
/// `kind` rides along for the same store. Health does not read it - damage is
/// still one number - but what a hit LOOKS like is a property of the weapon
/// class, so the carve has to know which one paid.
///
/// [`DamageMarks`]: crate::integrity::carve::DamageMarks
pub fn apply_damage(
    commands: &mut Commands,
    target: Entity,
    source: Option<Entity>,
    amount: f32,
    kind: DamageType,
    place: Option<HitPlace>,
) {
    if let Some(place) = place {
        record_damage_mark(commands, target, place, amount, kind);
        commands.trigger(SurfaceImpact {
            entity: target,
            source,
            kind,
            at: place.at,
        });
    }
    commands.trigger(HealthApplyDamage {
        entity: target,
        source,
        amount,
    });
}

/// Deal a blast's pressure to everything it reached: health PER COLLIDER, one
/// crater PER BODY.
///
/// `hits` is `(collider, pressure)` for every collider the blast reached, `at`
/// is its centre in WORLD space, `max_radius` its own reach and `kind` the
/// blast's own damage type, which the carve passes on to whatever draws the
/// debris.
///
/// The split is the whole point of a separate entry. A blast that reaches forty
/// sections has to damage forty sections, so health stays per collider and
/// nothing about it is coalesced. What it may NOT do is grow the same body's
/// crater forty times and throw forty piles of debris - which is what a hull
/// built out of hundreds of colliders used to cost, once per warhead.
///
/// Ordering is load-bearing: the carve is queued before the health triggers, so
/// [`record_blast_marks`] prices every body against one pre-damage snapshot -
/// the same contract [`NovaBlast`] states for its pressure pass.
pub fn apply_blast_damage(
    commands: &mut Commands,
    at: Vec3,
    max_radius: f32,
    source: Option<Entity>,
    hits: &[(Entity, f32)],
    kind: DamageType,
) {
    record_blast_marks(commands, at, max_radius, hits.to_vec(), kind);
    for &(target, amount) in hits {
        // The blast centre, not each collider's own position: a warhead goes
        // off in ONE place, and the impact cue is throttled per area cell, so
        // forty colliders under one detonation are one Explosive hit heard
        // against whichever material the pressure reached first.
        commands.trigger(SurfaceImpact {
            entity: target,
            source,
            kind,
            at,
        });
        commands.trigger(HealthApplyDamage {
            entity: target,
            source,
            amount,
        });
    }
}

/// The damage ONE hit delivers, before the health store clamps it to what the
/// target has left.
///
/// The whole per-hit difference between the two bullet types:
///
/// - Kinetic bites with its remaining budget scaled by
///   [`kinetic_damage_multiplier`] - hard on arrival, softer once it has spent
///   some of itself killing;
/// - Pierce bites its authored `amount`, flat. Not scaled by speed, and not
///   decayed by depth: the fifth layer takes exactly what the first did. A
///   decay curve would be more realistic and much harder to aim with.
pub fn hit_bite(damage: ProjectileDamage, closing_speed: f32) -> f32 {
    match damage.kind {
        DamageType::Kinetic => damage.amount * kinetic_damage_multiplier(closing_speed),
        DamageType::Pierce | DamageType::Explosive => damage.amount,
    }
}

/// What the round is after meeting `target` at `closing_speed`, or `None` when
/// it is expended there.
///
/// The travel rule, as pure arithmetic, one branch per type:
///
/// - KINETIC spends its damage. A hit that fails to destroy the target has by
///   definition put the whole bite into it, so the round dies; a hit that
///   destroys it costs only the health that was actually there, priced back
///   through the speed curve that scaled the bite, and the rest flies on. A
///   slug therefore can never deal more than it was fired with.
/// - PIERCE spends POWER, never damage. Crossing a layer costs that layer's MAX
///   health divided by [`pierce_power_multiplier`] - MAX, not remaining, for two
///   reasons: thin plating stays nearly free while a hull block is expensive
///   (the spaced-armour intuition), and softening a section with other fire
///   cannot make it cheaper to rake through. It crosses whether or not the layer
///   died, so its TOTAL damage legitimately exceeds what it was fired with.
///   POWER IS THE ONLY BOUND: a rake ends where its budget does, and a hull
///   faced with cheap plating really does let one round chain through a lot of
///   them. That is the weapon, priced by the thickness a creator authored.
///
/// A target with no [`Health`] - an asteroid, a planetoid, a collider whose pool
/// lives on an ancestor - has no thickness this rule can price and nothing it
/// can prove destroyed, so it is a wall to both types at any speed.
pub fn pierce_remainder(
    damage: ProjectileDamage,
    target: Option<&Health>,
    closing_speed: f32,
) -> Option<ProjectileDamage> {
    let health = target?;
    match damage.kind {
        DamageType::Kinetic => {
            let scale = kinetic_damage_multiplier(closing_speed);
            if damage.amount * scale <= health.current {
                // Absorbed whole - including the exact kill, which leaves
                // nothing to carry on with anyway.
                return None;
            }
            let left = damage.amount - health.current / scale;
            (left > 0.0).then_some(ProjectileDamage {
                amount: left,
                ..damage
            })
        }
        DamageType::Pierce => {
            // A crossing has to COST something. A layer authored with no max
            // health prices one at zero, and a round that pays nothing can
            // cross an unbounded number of them inside one flush - so a free
            // layer stops the rake instead of letting it chain forever.
            let cost = health.max / pierce_power_multiplier(closing_speed);
            let power = damage.power - cost;
            (cost > 0.0 && power > 0.0).then_some(ProjectileDamage { power, ..damage })
        }
        // A blast does not travel; a round somehow carrying one is spent where
        // it lands.
        DamageType::Explosive => None,
    }
}

/// Deal a round's bite to `target` and report what the round has left: `Some` =
/// it flies on, `None` = it is expended here.
///
/// The generic travel seam for every projectile that wants it. Damage goes
/// through [`apply_damage`] whichever way it goes, so this adds no second health
/// pipeline - it only decides what happens to the ROUND. A Kinetic round leaves
/// real geometry behind it (it only continues through what it destroyed); a
/// Pierce round needs no geometry at all, because a sensor round was never
/// stopped by the section it crossed - only by this rule.
///
/// `target_health` is read at the callsite, one flush before the health store
/// actually subtracts. Two rounds landing on the same section inside one flush
/// therefore both see it alive; that is a frame of optimism about who gets the
/// kill, not a way for a slug to exceed its budget.
pub fn spend_piercing_damage(
    commands: &mut Commands,
    target: Entity,
    source: Option<Entity>,
    target_health: Option<&Health>,
    damage: ProjectileDamage,
    closing_speed: f32,
    place: Option<HitPlace>,
) -> Option<ProjectileDamage> {
    apply_damage(
        commands,
        target,
        source,
        hit_bite(damage, closing_speed),
        damage.kind,
        place,
    );
    pierce_remainder(damage, target_health, closing_speed)
}

/// The per-hit kinetic damage the emergent impact model deals for a bullet of `mass`
/// striking at relative speed `speed`, approximating `effective_mass ~ mass`
/// (a target ship is far heavier than a bullet, so the effective mass is within
/// a few percent of the bullet mass across every ship).
///
/// Authors the turret's fixed Kinetic `amount`, so the typed system reads the
/// same at a representative engagement speed (which is also
/// [`REFERENCE_CLOSING_SPEED`], where the Kinetic curve reads 1.0).
///
/// It IS the ram formula - [`impact_damage`](crate::integrity::core::impact_damage),
/// which nova owns - so the two cannot drift. Never a hand copy of the same
/// constants.
pub fn representative_kinetic_damage(mass: f32, speed: f32) -> f32 {
    use crate::integrity::core::{contact_bite, contact_impulse, impact_damage};

    // No section, so nothing absorbs: this prices a round, it does not hit
    // anything.
    let (impulse, energy) = contact_bite(contact_impulse(mass, speed), speed);
    impact_damage(impulse, energy, 0.0)
}

/// How close the ray entries of a blocker and its target may be, in engine
/// units, and still count as one shared entry surface for
/// [`pressure_at_target`].
///
/// Two colliders that interpenetrate (a mated seam the hull lint exempts, or a
/// sandbox overlap) can be entered at the same point. Their ray distances then
/// differ only by float error, so the comparison needs a margin; 1e-3 is one
/// centimetre against a ten-metre cell. Damage-local on purpose: it decides
/// blast shielding, not authoring overlap.
const BLAST_SHARED_ENTRY_TOLERANCE: f32 = 1.0e-3;

/// Fraction of explosive pressure left after it destroys one structural layer.
///
/// Explosive owns one global travel rule for now. Warhead composition can expose
/// this later without binding it to torpedo guidance.
const EXPLOSIVE_SECTION_TRANSMISSION: f32 = 0.65;

/// A radial blast volume: a static sensor sphere that damages everything it
/// overlaps, falling off linearly to zero at `radius`.
///
/// Pressure follows the centre ray from the blast to every target, stops at the
/// first ship section it cannot destroy, and retains
/// [`EXPLOSIVE_SECTION_TRANSMISSION`] through each section it does destroy.
/// A section that occupies the point where the ray enters the target is not in
/// front of it and does not shield it.
/// Cladding and fixtures can be shielded but never consume penetration.
/// Pair the volume with a short `TempEntity`; its collision shell supplies the
/// overlap set while the resolver applies all hits from one fixed tick against
/// one pre-damage health snapshot.
#[derive(Component, Clone, Copy, Debug, Reflect)]
pub struct NovaBlast {
    /// Bodies beyond this take no damage.
    pub radius: f32,
    /// Damage at the blast centre (distance 0).
    pub max_damage: f32,
    /// The blast's damage type (Explosive for torpedoes).
    pub kind: DamageType,
}

/// Bundle for a nova typed blast volume: a Static sensor sphere that owns its
/// collision events. Spawn it with a `Transform` at the centre and nothing
/// else: the bundle carries both of its own lifetimes - [`BLAST_TICKS`], the
/// fixed-tick window its overlap set is resolved in, and
/// [`BLAST_BACKSTOP_SECS`], the wall-clock backstop nova_scenario also scopes
/// it by.
pub fn nova_blast(radius: f32, max_damage: f32, kind: DamageType) -> impl Bundle {
    (
        Name::new("NovaBlastArea"),
        NovaBlast {
            radius,
            max_damage,
            kind,
        },
        RigidBody::Static,
        Collider::sphere(radius),
        Sensor,
        CollisionEventsEnabled,
        Visibility::Visible,
        BlastTicksLeft(BLAST_TICKS),
        crate::lifetime::prelude::TempEntity(BLAST_BACKSTOP_SECS),
    )
}

/// Linear falloff to zero at `radius`.
fn blast_falloff(distance: f32, radius: f32, max_damage: f32) -> f32 {
    if distance >= radius {
        0.0
    } else {
        max_damage * (1.0 - distance / radius)
    }
}

/// Pressure left after `destroyed_layers` structural sections.
fn transmitted_pressure(free_pressure: f32, destroyed_layers: i32) -> f32 {
    free_pressure * EXPLOSIVE_SECTION_TRANSMISSION.powi(destroyed_layers)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PendingBlastHit {
    blast: Entity,
    blast_collider: Entity,
    target_collider: Entity,
}

#[derive(Resource, Clone, Debug, Default, Reflect)]
#[reflect(opaque, Debug)]
struct PendingBlastHits(Vec<PendingBlastHit>);

/// Collect a blast overlap without applying it. Resolution waits until every
/// collision from this physics tick is known, so same-tick blasts cannot use a
/// hole another blast has only queued. A sensor target is skipped: trigger
/// volumes (scenario areas, cargo intake triggers) are transparent to a blast
/// as they are to a round.
fn collect_nova_blast_collision(
    collision: On<CollisionStart>,
    q_blast: Query<(), With<NovaBlast>>,
    q_sensors: Query<(), With<Sensor>>,
    mut pending: ResMut<PendingBlastHits>,
) {
    let Some(blast) = collision.body1 else {
        return;
    };
    if !q_blast.contains(blast) || q_sensors.contains(collision.collider2) {
        return;
    }
    pending.0.push(PendingBlastHit {
        blast,
        blast_collider: collision.collider1,
        target_collider: collision.collider2,
    });
}

/// World-space centre, rotation and shape of one collider from Avian's
/// current physics pose.
fn collider_pose<'a>(
    collider: Entity,
    q_collider: &'a Query<(&ColliderOf, &ColliderTransform, &Collider)>,
    q_body: &Query<(&Position, &Rotation), With<RigidBody>>,
) -> Option<(Vec3, Quat, &'a Collider)> {
    let (collider_of, local, shape) = q_collider.get(collider).ok()?;
    let (position, rotation) = q_body.get(collider_of.body).ok()?;
    Some((
        position.0 + rotation.0 * local.translation,
        rotation.0 * local.rotation,
        shape,
    ))
}

/// Pressure reaching one target through the live sections on its centre ray.
/// Health is read-only: every call in the resolver sees the same pre-damage
/// snapshot. The target need not itself be structural.
///
/// A live section shields the target unless BOTH hold: the ray enters it no
/// earlier than it enters the target (within [`BLAST_SHARED_ENTRY_TOLERANCE`]),
/// and it contains the point just past the target's entry. Only colliders that
/// interpenetrate the target meet both. Either test alone also changes flush
/// hulls: entry order alone drops a section the ray only grazes at the
/// target's edge, and containment alone drops a section that lies in front of
/// the target and also reaches into it.
fn pressure_at_target(
    spatial: &SpatialQuery,
    blast_collider: Entity,
    blast_position: Vec3,
    blast: NovaBlast,
    target: Entity,
    target_position: Vec3,
    q_collider: &Query<(&ColliderOf, &ColliderTransform, &Collider)>,
    q_body: &Query<(&Position, &Rotation), With<RigidBody>>,
    q_section: &Query<(&Health, Has<HealthZeroMarker>), With<SectionMarker>>,
) -> f32 {
    let to_target = target_position - blast_position;
    let distance = to_target.length();
    let Ok(direction) = Dir3::new(to_target) else {
        return blast.max_damage;
    };

    let filter = SpatialQueryFilter::from_excluded_entities([blast_collider]);
    let mut hits = spatial.ray_hits(blast_position, direction, distance, u32::MAX, true, &filter);
    hits.sort_by(|left, right| {
        left.distance
            .total_cmp(&right.distance)
            .then_with(|| left.entity.to_bits().cmp(&right.entity.to_bits()))
    });
    // A convex target is always on the ray to its own centre; a target the ray
    // misses keeps every blocker up to its centre.
    let target_entry = hits
        .iter()
        .find(|hit| hit.entity == target)
        .map_or(distance, |hit| hit.distance);
    let inside_target = blast_position + direction * (target_entry + BLAST_SHARED_ENTRY_TOLERANCE);

    let mut destroyed_layers = 0i32;
    let mut last = None;
    for hit in hits {
        if last == Some(hit.entity) || hit.entity == target {
            continue;
        }
        last = Some(hit.entity);
        let Ok((health, zero)) = q_section.get(hit.entity) else {
            continue;
        };
        if zero || health.current <= 0.0 {
            continue;
        }
        let Some((blocker_position, blocker_rotation, blocker_shape)) =
            collider_pose(hit.entity, q_collider, q_body)
        else {
            continue;
        };
        if hit.distance + BLAST_SHARED_ENTRY_TOLERANCE >= target_entry
            && blocker_shape.contains_point(blocker_position, blocker_rotation, inside_target)
        {
            continue;
        }
        let free_pressure = blast_falloff(
            blast_position.distance(blocker_position),
            blast.radius,
            blast.max_damage,
        );
        let incoming = transmitted_pressure(free_pressure, destroyed_layers);
        if incoming < health.current {
            return 0.0;
        }
        destroyed_layers += 1;
    }

    transmitted_pressure(
        blast_falloff(distance, blast.radius, blast.max_damage),
        destroyed_layers,
    )
}

/// One blast's whole overlap set, resolved together.
struct BlastGroup {
    blast: Entity,
    collider: Entity,
    at: Vec3,
    radius: f32,
    kind: DamageType,
    hits: Vec<(Entity, f32)>,
}

/// Resolve every blast overlap collected in this fixed tick.
///
/// Grouped BY BLAST rather than applied hit by hit. Pressure is still computed
/// per collider - a section only takes what reached it - but the material a
/// warhead removes is one sphere, so the whole overlap set goes to
/// [`apply_blast_damage`] together and a body is carved once however many of
/// its colliders were inside.
fn resolve_nova_blast_hits(
    mut commands: Commands,
    mut pending: ResMut<PendingBlastHits>,
    spatial: SpatialQuery,
    q_blast: Query<(&Position, &NovaBlast)>,
    q_collider: Query<(&ColliderOf, &ColliderTransform, &Collider)>,
    q_body: Query<(&Position, &Rotation), With<RigidBody>>,
    q_section: Query<(&Health, Has<HealthZeroMarker>), With<SectionMarker>>,
) {
    let mut hits = std::mem::take(&mut pending.0);
    hits.sort_by_key(|hit| (hit.blast.to_bits(), hit.target_collider.to_bits()));
    hits.dedup();

    // A linear scan: a tick resolves a handful of blasts, however many
    // colliders each of them found.
    let mut groups: Vec<BlastGroup> = Vec::new();
    for hit in hits {
        let Ok((blast_position, blast)) = q_blast.get(hit.blast) else {
            continue;
        };
        let Some((target_position, ..)) = collider_pose(hit.target_collider, &q_collider, &q_body)
        else {
            continue;
        };

        let amount = if blast.kind == DamageType::Explosive {
            pressure_at_target(
                &spatial,
                hit.blast_collider,
                blast_position.0,
                *blast,
                hit.target_collider,
                target_position,
                &q_collider,
                &q_body,
                &q_section,
            )
        } else {
            blast_falloff(
                blast_position.0.distance(target_position),
                blast.radius,
                blast.max_damage,
            )
        };
        if amount <= f32::EPSILON {
            continue;
        }

        match groups.iter_mut().find(|group| group.blast == hit.blast) {
            Some(group) => group.hits.push((hit.target_collider, amount)),
            None => groups.push(BlastGroup {
                blast: hit.blast,
                collider: hit.blast_collider,
                at: blast_position.0,
                radius: blast.radius,
                kind: blast.kind,
                hits: vec![(hit.target_collider, amount)],
            }),
        }
    }

    for group in groups {
        // Carved at the BLAST's own centre rather than at each target: a blast
        // is a sphere of material removed, and every body caught in one is
        // carved by that same sphere, so the bite a warhead takes out of a hull
        // is one crater and not a target's worth of unrelated dents.
        apply_blast_damage(
            &mut commands,
            group.at,
            group.radius,
            Some(group.collider),
            &group.hits,
            group.kind,
        );
    }
}

/// Fixed ticks a blast volume stays in the world, counted down by
/// [`retire_spent_blasts`].
///
/// TICKS, not seconds. The overlap set a blast is spent on is produced by the
/// physics tick AFTER it spawns, so the fixed clock that runs those ticks is
/// the only clock that can promise it lives to see one. A blast used to ride a
/// 0.1 s `TempEntity`, and that sweep spends its timer in `Update` with the
/// FRAME delta: on a software rasterizer a frame carries a quarter second of
/// world, so a warhead that fuzed on the last fixed step of a frame was swept
/// away before the tick that would have resolved it and dealt nothing at all -
/// a torpedo onto a 2 081-section capital that left it untouched (CI run
/// 34950687846, `system_torpedo_capital`).
///
/// Eight is an eighth of a second at the shipped 64 Hz, the window the 0.1 s
/// lifetime it replaces was reaching for: enough for avian to link a freshly
/// spawned sensor and report its overlaps, short enough that a salvo's volumes
/// never pile up.
const BLAST_TICKS: u8 = 8;

/// Wall-clock backstop on a blast volume, and the component nova_scenario
/// scopes it to its own scenario by (`register_scenario_scoping`: a blast that
/// outlived a Retry once destroyed the reloaded scenario's asteroid).
///
/// An order of magnitude above the [`BLAST_TICKS`] window, so the tick counter
/// is always what retires a blast and this only ever catches a volume the fixed
/// loop stopped running under. The sweep behind it spends the FRAME delta,
/// which is exactly why it cannot also BE the window.
const BLAST_BACKSTOP_SECS: f32 = 1.0;

/// Fixed ticks this blast volume has left. Private: the bundle installs it, so
/// no caller can spawn a blast that outlives or undercuts its overlap set.
#[derive(Component)]
struct BlastTicksLeft(u8);

/// Spend one fixed tick of every live blast volume, and take away the spent
/// ones. See [`BLAST_TICKS`] for why the count is in ticks.
fn retire_spent_blasts(mut commands: Commands, mut q_blast: Query<(Entity, &mut BlastTicksLeft)>) {
    for (blast, mut left) in &mut q_blast {
        left.0 = left.0.saturating_sub(1);
        if left.0 == 0 {
            // try_despawn: a scenario teardown can queue the same despawn into
            // this flush, and the loser of that race warns (`crate::test_log`).
            commands.entity(blast).try_despawn();
        }
    }
}

/// Ordering handle for [`resolve_nova_blast_hits`], so work that has to see a
/// blast's casualties can run after it. The sibling of
/// [`NovaRoundSystems`](crate::rounds::prelude::NovaRoundSystems): between them
/// they cover every production path that empties a health pool, and a system
/// after both is guaranteed to see this tick's `HealthZeroMarker`s rather than
/// last tick's.
#[derive(SystemSet, Debug, Clone, PartialEq, Eq, Hash)]
pub struct NovaDamageSystems;

/// Registers typed damage plus atomic blast collection and resolution.
///
/// The application helper ([`apply_damage`]) is called from weapon-hit
/// callsites in their own modules. This plugin owns the nova-blast overlap
/// collector, fixed-tick pressure resolver and type registration.
pub struct NovaDamagePlugin;

impl Plugin for NovaDamagePlugin {
    fn build(&self, app: &mut App) {
        trace!("NovaDamagePlugin: build");
        app.register_type::<DamageType>()
            .register_type::<ProjectileDamage>()
            .register_type::<SectionClass>()
            .register_type::<NovaBlast>()
            .register_type::<ImpactSurface>()
            .init_resource::<PendingBlastHits>()
            .register_type::<PendingBlastHits>()
            // The four fixed impact samples, loaded here because the hit voice
            // is engine policy: there is no catalog to merge and no id to
            // resolve, only four files the engine knows the names of.
            .init_resource::<ImpactSounds>();
        app.add_observer(collect_nova_blast_collision);
        app.add_systems(
            FixedPostUpdate,
            (resolve_nova_blast_hits, retire_spent_blasts)
                .chain()
                .after(PhysicsSystems::Last)
                .in_set(NovaDamageSystems),
        );
    }
}

#[cfg(test)]
mod tests {

    use super::*;
    use crate::{
        integrity::{
            carve::prelude::{mark_radius, CarveSpew, DamageMarks},
            health::prelude::Health,
        },
        test_support::{integrity_physics_app, settle},
    };

    fn health(app: &App, entity: Entity) -> f32 {
        app.world().get::<Health>(entity).unwrap().current
    }

    #[test]
    fn every_section_kind_answers_whether_it_is_a_weapon() {
        // Written out in full so a SEVENTH kind cannot be added without an
        // answer here: the whole point of the method is that "which kinds are
        // weapons" lives in one place.
        for kind in [
            SectionClass::Turret,
            SectionClass::Torpedo,
            SectionClass::Railgun,
        ] {
            assert!(kind.is_weapon(), "{kind:?} carries a magazine");
        }
        for kind in [
            SectionClass::Hull,
            SectionClass::Thruster,
            SectionClass::Controller,
        ] {
            assert!(!kind.is_weapon(), "{kind:?} has no ammo feed");
        }
    }

    /// The blast harness. `integrity_physics_app` brings the health store and
    /// the mark store but not `NovaDamagePlugin`, so a blast test wires the
    /// collector and the resolver itself.
    fn blast_app() -> App {
        let mut app = integrity_physics_app();
        app.init_resource::<PendingBlastHits>();
        app.add_observer(collect_nova_blast_collision);
        app.add_systems(
            FixedPostUpdate,
            (resolve_nova_blast_hits, retire_spent_blasts)
                .chain()
                .after(PhysicsSystems::Last),
        );
        app
    }

    /// How many craters a blast announced.
    #[derive(Resource, Default)]
    struct SpewCount(usize);

    /// Count `CarveSpew` rather than the debris it throws: the headless harness
    /// has no `StandardMaterial` store, so the spew observer draws nothing.
    /// The event count IS the cost - every one of them is up to three rigid
    /// bodies and seven shards.
    fn count_spews(app: &mut App) {
        app.init_resource::<SpewCount>();
        app.add_observer(|_: On<CarveSpew>, mut count: ResMut<SpewCount>| count.0 += 1);
    }

    /// Every travel-rule test that is about the RULE and not about speed runs at
    /// the anchor, where both curves read 1.0.
    const REFERENCE: f32 = REFERENCE_CLOSING_SPEED;

    /// A layer of `max` hit points, `current` of them left.
    fn worn(current: f32, max: f32) -> Health {
        Health { current, max }
    }

    /// A ship-shaped target: a RigidBody parent with a single child collider that
    /// carries the Health (and optional section class), mirroring how nova ships
    /// hold section colliders under a root body. Returns `(body, collider)`; avian
    /// reports the parent as `body*` and the child as `collider*` in a
    /// CollisionStart, and damage lands on (and health lives on) the child.
    fn spawn_target(
        app: &mut App,
        at: Vec3,
        hp: f32,
        class: Option<SectionClass>,
    ) -> (Entity, Entity) {
        let body = app
            .world_mut()
            .spawn((RigidBody::Dynamic, Transform::from_translation(at)))
            .id();
        let mut collider = app.world_mut().spawn((
            ChildOf(body),
            Collider::sphere(1.0),
            ColliderDensity(1.0),
            Health::new(hp),
        ));
        if let Some(class) = class {
            collider.insert(class);
        }
        (body, collider.id())
    }

    #[test]
    fn a_kinetic_round_that_fails_to_destroy_its_target_is_expended_on_it() {
        // The slug's rule, unchanged: it carries on only through what it KILLS,
        // and a dent stops it - including the hit that kills the target outright
        // with nothing to spare.
        let kinetic = ProjectileDamage::new(20.0, DamageType::Kinetic);
        assert!(pierce_remainder(kinetic, Some(&Health::new(100.0)), REFERENCE).is_none());
        assert!(pierce_remainder(kinetic, Some(&Health::new(20.0)), REFERENCE).is_none());
    }

    #[test]
    fn a_kinetic_round_that_destroys_its_target_carries_the_rest_on() {
        // 100 damage into a 20 hp plate leaves 80 for whatever is behind it.
        let kinetic = ProjectileDamage::new(100.0, DamageType::Kinetic);
        let left = pierce_remainder(kinetic, Some(&Health::new(20.0)), REFERENCE)
            .expect("a 100-point slug destroys a 20 hp plate and flies on");
        assert_eq!(left.amount, 80.0);
    }

    #[test]
    fn an_indestructible_target_stops_every_round_however_fast_it_closes() {
        // No health pool (an asteroid, a planetoid, a collider whose health
        // lives on an ancestor) means no thickness to price and nothing this
        // rule can prove destroyed, so it is a wall to both types.
        let kinetic = ProjectileDamage::new(1000.0, DamageType::Kinetic);
        let pierce = ProjectileDamage::new(1000.0, DamageType::Pierce);
        assert!(pierce_remainder(kinetic, None, REFERENCE).is_none());
        assert!(pierce_remainder(pierce, None, 10.0 * REFERENCE).is_none());
    }

    #[test]
    fn a_spent_target_costs_a_slug_nothing_and_a_penetrator_its_thickness() {
        // A section already at zero (dead, not yet swept away) absorbs nothing,
        // so a slug must not be charged for it either. A penetrator still pays:
        // the wreck is as thick as it ever was, which is exactly why power is
        // priced on MAX health - softening a section first must not open a
        // cheaper hole through it.
        let kinetic = ProjectileDamage::new(100.0, DamageType::Kinetic);
        let left = pierce_remainder(kinetic, Some(&worn(0.0, 100.0)), REFERENCE)
            .expect("a corpse absorbs nothing, so the slug is undiminished");
        assert_eq!(left.amount, 100.0);

        let pierce = ProjectileDamage::new(2.0, DamageType::Pierce);
        let raked = pierce_remainder(pierce, Some(&worn(0.0, 100.0)), REFERENCE)
            .expect("the penetrator still gets through");
        assert_eq!(
            raked.power,
            PIERCE_BASE_POWER - 100.0,
            "a spent layer costs its FULL max health in power"
        );
    }

    #[test]
    fn pierce_power_is_priced_on_max_health_not_on_what_is_left() {
        // The degenerate loop this rule exists to close: soften a section with
        // other fire and it must NOT become cheaper to rake through.
        let pierce = ProjectileDamage::new(2.0, DamageType::Pierce);
        let fresh = pierce_remainder(pierce, Some(&Health::new(120.0)), REFERENCE).unwrap();
        let softened = pierce_remainder(pierce, Some(&worn(5.0, 120.0)), REFERENCE).unwrap();
        assert_eq!(fresh.power, softened.power);
    }

    #[test]
    fn a_slug_conserves_its_damage_down_a_row_of_plates() {
        // The conservation property the Kinetic budget exists for, and which is
        // now KINETIC-ONLY: whatever the plates are worth, the sum of what they
        // absorb is exactly what the round carried.
        let (absorbed, _) = spend_down_plates(
            ProjectileDamage::new(100.0, DamageType::Kinetic),
            REFERENCE,
            &[20.0, 30.0, 25.0, 40.0],
        );
        assert!((absorbed - 100.0).abs() < 1e-3, "absorbed {absorbed}");
    }

    /// Walk a round down a row of plates of `plate_hp` each (full health), and
    /// report `(total absorbed, layers hit)`.
    fn spend_down_plates(
        mut damage: ProjectileDamage,
        closing: f32,
        plates: &[f32],
    ) -> (f32, usize) {
        let mut absorbed = 0.0;
        let mut hits = 0;
        for &plate_hp in plates {
            absorbed += hit_bite(damage, closing).min(plate_hp);
            hits += 1;
            match pierce_remainder(damage, Some(&Health::new(plate_hp)), closing) {
                Some(left) => damage = left,
                None => break,
            }
        }
        (absorbed, hits)
    }

    #[test]
    fn a_penetrators_total_deliberately_exceeds_what_it_was_fired_with() {
        // The opposite of the slug invariant, and the point of the rake: a
        // Pierce round pays for travel out of POWER, so its damage does not
        // deplete. 300 power buys exactly six 50 hp layers, and every one of
        // them takes the authored 2.
        let pierce = ProjectileDamage::new(2.0, DamageType::Pierce);
        let (absorbed, hits) = spend_down_plates(pierce, REFERENCE, &[50.0; 8]);
        assert_eq!(hits, 6, "300 power is exactly six 50 hp layers");
        assert!(
            absorbed > pierce.amount,
            "a rake's total must exceed its authored per-hit, got {absorbed}"
        );
        assert_eq!(
            absorbed, 12.0,
            "six layers x 2 damage, undiminished by depth"
        );
    }

    #[test]
    fn pierce_power_is_what_stops_a_rake_through_thick_armour() {
        // At 200 hp a reinforced hull block costs two thirds of a fresh
        // round's power, so it gets through one and dies in the second.
        let pierce = ProjectileDamage::new(2.0, DamageType::Pierce);
        let (_, hits) = spend_down_plates(pierce, REFERENCE, &[200.0; 6]);
        assert_eq!(
            hits, 2,
            "300 power buys one 200 hp block and stops inside the next"
        );
    }

    #[test]
    fn near_free_plating_really_does_let_a_rake_chain() {
        // No layer counter sits under the budget any more: a hull faced with
        // 1 hp panels costs 20 of 300 power over twenty of them and the round
        // is still going. That IS the weapon - the price is the thickness a
        // creator authored, and cheap plating is cheap to cross.
        let pierce = ProjectileDamage::new(2.0, DamageType::Pierce);
        let (_, hits) = spend_down_plates(pierce, REFERENCE, &[1.0; 20]);
        assert_eq!(hits, 20, "twenty 1 hp panels cost 20 of 300 power");
    }

    #[test]
    fn a_layer_that_costs_nothing_stops_the_rake_instead_of_being_free() {
        // The degenerate authoring case: a section with no max health prices a
        // crossing at zero, so a budget rule alone would never end the round.
        // The round stops there rather than chaining without limit.
        let pierce = ProjectileDamage::new(2.0, DamageType::Pierce);
        assert!(
            pierce_remainder(pierce, Some(&Health::new(0.0)), REFERENCE).is_none(),
            "a free layer must stop the rake"
        );
    }

    #[test]
    fn both_speed_curves_read_exactly_one_at_the_reference_closing_speed() {
        // The anchor the whole pass is built on: at a station-keeping
        // engagement every authored bullet_damage lands exactly as authored, and
        // a penetrator gets exactly its rated thickness.
        assert_eq!(kinetic_damage_multiplier(REFERENCE_CLOSING_SPEED), 1.0);
        assert_eq!(pierce_power_multiplier(REFERENCE_CLOSING_SPEED), 1.0);
        for kind in [DamageType::Kinetic, DamageType::Pierce] {
            let round = ProjectileDamage::new(20.0, kind);
            assert!(
                (hit_bite(round, REFERENCE_CLOSING_SPEED) - 20.0).abs() < 1e-4,
                "{kind:?} must bite its authored 20.0 at the reference speed"
            );
        }
        // And the anchored power cost of a layer is that layer's max health.
        let pierce = ProjectileDamage::new(2.0, DamageType::Pierce);
        let left = pierce_remainder(pierce, Some(&Health::new(100.0)), REFERENCE).unwrap();
        assert_eq!(left.power, PIERCE_BASE_POWER - 100.0);
    }

    #[test]
    fn closing_speed_rises_on_a_charge_and_falls_on_a_flight() {
        // The term the curves read. A round flying -Z at 100 into a target at
        // rest closes at 100; a target running away closes slower, one charging
        // in closes faster, and one sliding sideways is neither.
        let round = Vec3::NEG_Z * 100.0;
        assert!((closing_speed(round, Vec3::ZERO) - 100.0).abs() < 1e-4);
        assert!((closing_speed(round, Vec3::NEG_Z * 40.0) - 60.0).abs() < 1e-4);
        assert!((closing_speed(round, Vec3::Z * 40.0) - 140.0).abs() < 1e-4);
        assert!((closing_speed(round, Vec3::X * 40.0) - 100.0).abs() < 1e-4);
        // A round with no velocity has no line of flight to project onto.
        assert_eq!(closing_speed(Vec3::ZERO, Vec3::X), 0.0);
    }

    #[test]
    fn a_kinetic_round_closing_fast_bites_harder_than_one_closing_slow() {
        // Kinetic's identity: the same authored round is a different weapon on
        // a charge than on a run.
        let round = ProjectileDamage::new(20.0, DamageType::Kinetic);
        let charging = hit_bite(round, 1.5 * REFERENCE);
        let anchored = hit_bite(round, REFERENCE);
        let fleeing = hit_bite(round, 0.5 * REFERENCE);
        assert!(
            fleeing < anchored && anchored < charging,
            "kinetic bite must rise with closing speed: {fleeing} / {anchored} / {charging}"
        );
        assert!((charging - 30.0).abs() < 1e-4, "1.5x closing = 1.5x damage");
    }

    #[test]
    fn a_pierce_round_closing_fast_rakes_deeper_without_biting_harder() {
        // Pierce's identity, the exact contrast with the test above: speed buys
        // POWER, never damage. Same bite, more layers crossed.
        let round = ProjectileDamage::new(20.0, DamageType::Pierce);
        assert_eq!(
            hit_bite(round, 3.0 * REFERENCE),
            hit_bite(round, REFERENCE),
            "a pierce round must not deal more per hit for closing faster"
        );
        // 200 hp blocks: 300 power buys one at the anchor and three at treble.
        let (_, anchored) = spend_down_plates(round, REFERENCE, &[200.0; 6]);
        let (_, fast) = spend_down_plates(round, 3.0 * REFERENCE, &[200.0; 6]);
        assert!(
            fast > anchored,
            "a fast rake must cross more layers: {fast} vs {anchored}"
        );
    }

    #[test]
    fn both_speed_curves_are_clamped_at_absurd_and_near_zero_closing_speeds() {
        // Neither end may run away: a head-on charge is bounded, and a stern
        // chase (or a round the shooter has overtaken, whose closing speed goes
        // NEGATIVE) still lands something rather than nothing.
        for absurd in [50.0 * REFERENCE, f32::MAX] {
            assert_eq!(kinetic_damage_multiplier(absurd), KINETIC_DAMAGE_CEILING);
            assert_eq!(pierce_power_multiplier(absurd), PIERCE_POWER_CEILING);
        }
        for crawling in [0.0, 1.0, -200.0] {
            assert_eq!(kinetic_damage_multiplier(crawling), KINETIC_DAMAGE_FLOOR);
            assert_eq!(pierce_power_multiplier(crawling), PIERCE_POWER_FLOOR);
        }
        // The floors are what keep a tail chase from being free: a slug still
        // bites, and a penetrator still gets through something.
        assert!(hit_bite(ProjectileDamage::new(20.0, DamageType::Kinetic), -200.0) > 0.0);
        let crawling = ProjectileDamage::new(2.0, DamageType::Pierce);
        assert!(pierce_remainder(crawling, Some(&Health::new(50.0)), -200.0).is_some());
    }

    #[test]
    fn damage_type_color_is_distinct_per_type_and_kinetic_is_the_readout_amber() {
        let colors = [
            damage_type_color(DamageType::Kinetic),
            damage_type_color(DamageType::Pierce),
            damage_type_color(DamageType::Explosive),
        ];
        // Every pair distinct, so the ammo readout reads a different color per
        // loaded type (would fail if two types shared a hue).
        for i in 0..colors.len() {
            for j in (i + 1)..colors.len() {
                assert_ne!(colors[i], colors[j], "types {i} and {j} share a color");
            }
        }
        // Kinetic keeps the historical readout amber, so a Kinetic weapon looks
        // exactly as it did before typed ammo.
        assert_eq!(
            damage_type_color(DamageType::Kinetic),
            Color::srgb(1.0, 0.75, 0.2)
        );
    }

    #[test]
    fn authored_turret_amounts_reproduce_the_old_emergent_kinetic() {
        // Pins the anchor the shipped `bullet_damage` values were authored
        // against: the historical emergent per-hit (better turret mass 0.1 @
        // 100 u/s; light turret mass 0.05 @ 60 u/s). If these move, the
        // authored amounts must be re-read against them.
        //
        // A hair under the old 20.25 / 3.825 because the ram model spends only
        // the approach ABOVE the safe contact speed, and 10 m/s of 1,000 is
        // one percent of the shot.
        assert!((representative_kinetic_damage(0.1, 100.0) - 19.862).abs() < 1e-3);
        assert!((representative_kinetic_damage(0.05, 60.0) - 3.706).abs() < 1e-3);
    }

    #[test]
    fn neutralized_bullet_mass_makes_the_emergent_kinetic_negligible() {
        // Drive the REAL ram system against a neutralized-mass round and
        // confirm the emergent kinetic it deals is negligible, then A/B the
        // same rig at the old 0.1 mass to prove the test can fail. This is the
        // neutralization the typed path depends on.
        //
        // The round is SOLID here, not a Sensor. A sensor is solved by nothing
        // and exchanges no impulse, so it would read zero at any mass and
        // prove nothing about the mass. Production carries both guards.
        fn emergent_impact_damage(bullet_mass: f32) -> f32 {
            let mut app = integrity_physics_app();
            // A section a round cannot cross in one step: at 100 u/s a tick
            // carries 1.7 u, and a round that passes a target's CENTRE is
            // leaving it, not hitting it.
            let target_body = app.world_mut().spawn(RigidBody::Dynamic).id();
            let target_collider = app
                .world_mut()
                .spawn((
                    ChildOf(target_body),
                    Collider::sphere(3.0),
                    ColliderDensity(1.0),
                    Health::new(1000.0),
                ))
                .id();
            let bullet = app
                .world_mut()
                .spawn((
                    RigidBody::Dynamic,
                    Collider::sphere(0.05),
                    Mass(bullet_mass),
                    Transform::from_xyz(3.2, 0.0, 0.0),
                ))
                .id();
            settle(&mut app);
            // Round closing at 100 u/s head-on; target at rest.
            app.world_mut().get_mut::<LinearVelocity>(bullet).unwrap().0 =
                Vec3::new(-100.0, 0.0, 0.0);
            app.world_mut()
                .get_mut::<LinearVelocity>(target_body)
                .unwrap()
                .0 = Vec3::ZERO;
            for _ in 0..4 {
                app.update();
            }
            1000.0 - health(&app, target_collider)
        }

        let neutralized = emergent_impact_damage(NEUTRALIZED_BULLET_MASS);
        let old = emergent_impact_damage(0.1);
        assert!(
            neutralized < 1.0e-2,
            "neutralized round must deal ~0 emergent kinetic, got {neutralized}"
        );
        // ~19, within a few percent of the 20.06 the anchor prices the same
        // round at: the solver settles on the same impulse the closed form
        // predicts.
        assert!(
            old > 15.0,
            "A/B guard: the old 0.1 mass must deal real emergent kinetic (got {old}), \
             else this test proves nothing"
        );
    }

    #[test]
    fn the_health_store_subtracts_exactly_what_the_weapon_decided() {
        // The one-application-point contract end to end: a weapon triggers
        // HealthApplyDamage through `apply_damage` and on_damage subtracts
        // exactly that - nothing in between reinterprets the number.
        let mut app = integrity_physics_app();
        let (_body, target) = spawn_target(&mut app, Vec3::ZERO, 100.0, Some(SectionClass::Turret));
        settle(&mut app);
        app.world_mut().trigger(HealthApplyDamage {
            entity: target,
            source: None,
            amount: 17.5,
        });
        app.update();
        assert!(
            (health(&app, target) - 82.5).abs() < 1e-3,
            "health should drop by exactly 17.5, got {}",
            health(&app, target)
        );
    }

    #[test]
    fn destroyed_sections_multiply_explosive_pressure() {
        assert!((transmitted_pressure(500.0, 1) - 325.0).abs() < 1e-6);
        assert!((transmitted_pressure(500.0, 2) - 211.25).abs() < 1e-3);
    }

    #[test]
    fn siege_pressure_stays_lethal_through_more_reinforced_layers() {
        let standard = blast_falloff(5.0, 30.0, 750.0);
        let siege = blast_falloff(5.0, 45.0, 2000.0);
        assert!(transmitted_pressure(standard, 3) < 200.0);
        assert!(transmitted_pressure(siege, 5) >= 200.0);
        assert!(transmitted_pressure(siege, 6) < 200.0);
    }

    /// Fixed ticks a blast volume was alive for, and what its target paid, at
    /// one frame length.
    fn blast_life_at(frame_secs: f32) -> (usize, f32) {
        #[derive(Resource, Default)]
        struct TicksAlive(usize);

        let mut app = blast_app();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(
            std::time::Duration::from_secs_f32(frame_secs),
        ));
        app.init_resource::<TicksAlive>();
        app.add_systems(
            FixedPostUpdate,
            (|q: Query<(), With<NovaBlast>>, mut ticks: ResMut<TicksAlive>| {
                if !q.is_empty() {
                    ticks.0 += 1;
                }
            })
            .after(PhysicsSystems::Last)
            .before(resolve_nova_blast_hits),
        );

        let body = app
            .world_mut()
            .spawn((RigidBody::Dynamic, Transform::default()))
            .id();
        let target = app
            .world_mut()
            .spawn((
                ChildOf(body),
                Transform::from_xyz(15.0, 0.0, 0.0),
                Collider::sphere(1.0),
                ColliderDensity(1.0),
                Health::new(1000.0),
                SectionClass::Turret,
            ))
            .id();
        app.world_mut().spawn((
            nova_blast(30.0, 100.0, DamageType::Explosive),
            Transform::default(),
        ));

        // Enough frames for the shortest of them to spend every tick the
        // volume has, whichever length is under test.
        for _ in 0..24 {
            app.update();
        }
        assert!(
            app.world_mut()
                .query_filtered::<(), With<NovaBlast>>()
                .iter(app.world())
                .next()
                .is_none(),
            "a spent blast volume must be taken away"
        );
        (app.world().resource::<TicksAlive>().0, health(&app, target))
    }

    /// A blast is spent on the FIXED clock, so the length of the frame it was
    /// spawned in cannot decide whether it goes off.
    ///
    /// The volume used to ride a 0.1 s `TempEntity`, whose sweep spends its
    /// timer in `Update` with the frame delta. On a software rasterizer a frame
    /// carries a quarter second of world - more than the whole lifetime - so a
    /// warhead that fuzed on the last fixed step of a frame was swept away
    /// before the physics tick that would have resolved it, and a torpedo onto
    /// a 2 081-section capital left it untouched (CI run 34950687846,
    /// `system_torpedo_capital`).
    #[test]
    fn a_blast_lives_the_same_fixed_ticks_however_long_the_frame_is() {
        let (quick_ticks, quick_paid) = blast_life_at(1.0 / 60.0);
        let (slow_ticks, slow_paid) = blast_life_at(0.25);

        assert_eq!(
            quick_ticks,
            slow_ticks,
            "a blast volume must be spent in fixed ticks, not in frames; a \
             {:.3}s frame gave it {slow_ticks} and a {:.3}s frame {quick_ticks}",
            0.25,
            1.0 / 60.0
        );
        assert!(
            quick_paid < 1000.0 && (quick_paid - slow_paid).abs() < 1e-1,
            "the same warhead must deal the same damage at either frame length; \
             got {quick_paid} and {slow_paid} of 1000"
        );
    }

    #[test]
    fn nova_blast_uses_the_collider_centre_and_deals_its_falloff_once() {
        // The rigid body stays at the blast centre while its child collider is
        // 15 units away. Root-relative falloff deals 100; collider-relative
        // falloff deals the intended 50 exactly once.
        let mut app = blast_app();
        let radius = 30.0;
        let max_damage = 100.0;
        let body = app
            .world_mut()
            .spawn((RigidBody::Dynamic, Transform::default()))
            .id();
        let target = app
            .world_mut()
            .spawn((
                ChildOf(body),
                Transform::from_xyz(15.0, 0.0, 0.0),
                Collider::sphere(1.0),
                ColliderDensity(1.0),
                Health::new(1000.0),
                SectionClass::Turret,
            ))
            .id();
        app.world_mut().spawn((
            nova_blast(radius, max_damage, DamageType::Explosive),
            Transform::default(),
        ));
        settle(&mut app);
        assert!(
            (health(&app, target) - 950.0).abs() < 1e-1,
            "nova blast should deal a single 50.0, got drop {}",
            1000.0 - health(&app, target)
        );
    }

    /// Sensors are transparent to a blast as they are to a round: a trigger
    /// volume inside the sphere takes no hit and makes no impact.
    #[test]
    fn a_blast_does_not_strike_a_sensor() {
        let mut app = blast_app();
        #[derive(Resource, Default)]
        struct SensorImpacts(usize);
        app.init_resource::<SensorImpacts>();
        let sensor = app
            .world_mut()
            .spawn((
                RigidBody::Static,
                Collider::cuboid(2.0, 2.0, 0.1),
                Sensor,
                Transform::from_xyz(5.0, 0.0, 0.0),
            ))
            .id();
        app.add_observer(
            move |impact: On<SurfaceImpact>, mut count: ResMut<SensorImpacts>| {
                if impact.entity == sensor {
                    count.0 += 1;
                }
            },
        );
        app.world_mut().spawn((
            nova_blast(30.0, 100.0, DamageType::Explosive),
            Transform::default(),
        ));
        settle(&mut app);
        assert_eq!(app.world().resource::<SensorImpacts>().0, 0);
    }

    /// A body of `count` colliders on a ring of `at_range` about the origin,
    /// each with its own pool. Returns `(root, colliders)`.
    fn spawn_clad_body(
        app: &mut App,
        count: usize,
        at_range: f32,
        hp: &[f32],
    ) -> (Entity, Vec<Entity>) {
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                DamageMarks::default(),
            ))
            .id();
        let colliders = (0..count)
            .map(|nth| {
                let turn = nth as f32 / count as f32 * std::f32::consts::TAU;
                app.world_mut()
                    .spawn((
                        ChildOf(root),
                        Transform::from_xyz(turn.cos() * at_range, 0.0, turn.sin() * at_range),
                        Collider::sphere(0.5),
                        ColliderDensity(1.0),
                        Health::new(hp[nth % hp.len()]),
                    ))
                    .id()
            })
            .collect();
        (root, colliders)
    }

    /// THE blast invariant. One warhead is one sphere of material removed, so
    /// it cuts ONE crater and announces it ONCE however many colliders the body
    /// it caught happens to be built out of. A WFC hull carries hundreds, and
    /// the announcement count is what a torpedo's frame cost is made of - every
    /// one of them is up to three rigid bodies living half a minute.
    ///
    /// Health is deliberately NOT coalesced: all twelve still take their hit.
    #[test]
    fn one_blast_cuts_one_crater_however_many_colliders_the_body_has() {
        let mut app = blast_app();
        count_spews(&mut app);
        let (root, colliders) = spawn_clad_body(&mut app, 12, 5.0, &[1000.0]);
        app.world_mut().spawn((
            nova_blast(30.0, 500.0, DamageType::Explosive),
            Transform::default(),
        ));
        settle(&mut app);

        for (nth, collider) in colliders.iter().enumerate() {
            assert!(
                health(&app, *collider) < 1000.0,
                "collider {nth} took no damage - the blast never reached the body"
            );
        }
        assert_eq!(
            app.world().resource::<SpewCount>().0,
            1,
            "one blast, one announcement"
        );
        let marks = &app.world().get::<DamageMarks>(root).unwrap().0;
        assert_eq!(marks.len(), 1, "one blast, one crater");

        // And the crater is worth what the blast really destroyed: twelve
        // colliders' pressure, summed.
        let each = blast_falloff(5.0, 30.0, 500.0);
        let want = mark_radius(12.0 * each);
        assert!(
            (marks[0].radius - want).abs() < 1e-2,
            "crater priced at {} want {want}",
            marks[0].radius
        );
    }

    /// The absorbed clamp, inside the blast path: a nearly-dead plate can only
    /// pay what it has left, so a warhead that overkills a hull of scrap does
    /// not carve as though it had destroyed a fresh one.
    #[test]
    fn a_blast_carves_what_it_destroyed_and_not_what_it_asked_for() {
        let mut app = blast_app();
        let (root, _) = spawn_clad_body(&mut app, 2, 5.0, &[20.0, 1000.0]);
        app.world_mut().spawn((
            nova_blast(30.0, 500.0, DamageType::Explosive),
            Transform::default(),
        ));
        settle(&mut app);

        let each = blast_falloff(5.0, 30.0, 500.0);
        let want = mark_radius(20.0 + each);
        let marks = &app.world().get::<DamageMarks>(root).unwrap().0;
        assert_eq!(marks.len(), 1);
        assert!(
            (marks[0].radius - want).abs() < 1e-2,
            "the 20 hp plate paid 20, not {each}: crater {} want {want}",
            marks[0].radius
        );
    }

    /// Coalescing is per BLAST, not per body: two warheads into opposite ends
    /// of one hull are two craters and two piles of debris, which is the whole
    /// reason a body remembers a list of marks rather than one.
    #[test]
    fn two_blasts_on_one_body_stay_two_craters() {
        let mut app = blast_app();
        count_spews(&mut app);
        let root = app
            .world_mut()
            .spawn((
                RigidBody::Dynamic,
                Transform::default(),
                DamageMarks::default(),
            ))
            .id();
        for end in [-20.0f32, 20.0] {
            app.world_mut().spawn((
                ChildOf(root),
                Transform::from_xyz(end, 0.0, 0.0),
                Collider::sphere(0.5),
                ColliderDensity(1.0),
                Health::new(1000.0),
            ));
            // Reaches its own end of the hull and nothing else.
            app.world_mut().spawn((
                nova_blast(10.0, 500.0, DamageType::Explosive),
                Transform::from_xyz(end, 0.0, 0.0),
            ));
        }
        settle(&mut app);

        assert_eq!(app.world().resource::<SpewCount>().0, 2);
        assert_eq!(
            app.world().get::<DamageMarks>(root).unwrap().0.len(),
            2,
            "two warheads, two holes"
        );
    }
}
