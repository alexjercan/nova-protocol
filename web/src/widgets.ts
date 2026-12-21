// Interactive doc widgets: small in-page simulators for the wiki pages.
//
// Authoring model: a doc .md carries a tight raw-HTML block like
//
//   <div class="widget" data-widget="round-travel">
//   <p>...static fallback prose for no-JS readers and search engines...</p>
//   </div>
//
// and this module hydrates it by `data-widget` key: the fallback is replaced
// with live controls built from the DOM, no dependencies. A key nobody
// registered (or JS disabled) leaves the fallback prose in place, styled by
// the .widget panel rules in style.css.
//
// Every game number in here is lifted from the Rust source, not tuned for the
// page - the file:line each constant was verified against is on its comment.
// The widgets simulate the same rules the game runs; where a fixture is
// invented for legibility (a stack of identical sections) it uses real
// catalog values and says so in its caption.
//
// UNITS. Nova authors and reasons in METERS (crates/nova_events/src/units.rs),
// so every constant lifted from a typed quantity (`Meters`, `MetersPerSecond`,
// `MetersPerSecondSquared`) or from authored content is a metric number here
// and needs no conversion to print. Engine world units survive where Nova
// meets Bevy, avian, a mesh or the build grid - gravity's `mu` and cutoffs,
// `FlightSettings`, the attitude arm, thruster impulse, the damage curves'
// reference closing speed, ship part boxes - and those constants keep the
// engine number with a comment saying so. One world unit is METERS_PER_UNIT
// meters, and the `engine*` formatters below are the ONLY place a world-unit
// figure crosses into a player-facing reading.

// ---- constants verified against the game source ---------------------------

// Turret aim servo (crates/nova_ship/src/sections/turret_section/aim.rs).
// The servo closes `1 - exp(-rate * dt)` of the aim error per frame - the
// same fraction per unit TIME at any frame rate (aim.rs:400). The rate is
// derived from the old flat 0.35-of-the-error-per-frame gain at 60 fps
// (aim.rs:402-406), which is the "old servo" curve shown for contrast.
const AIM_CORRECTION_RATE = 25.847; // aim.rs:407
const OLD_PER_FRAME_GAIN = 0.35; // aim.rs:403 (historical, documented)

// The fire gate: a round fired `e` radians off misses laterally by
// `range * sin(e)`, so the widest usable error is hull half-beam over range.
// Both sides are engine geometry and stay in world units (aim.rs:25,30) - a
// 1.6 u half-beam over a 100 u range, which is 16 m over 1 km - and the
// RATIO they make is the dimensionless gate: 0.016 rad = 0.92 deg (aim.rs:53).
const FIRE_GATE_RAD = 1.6 / 100;
const FIRE_GATE_DEG = FIRE_GATE_RAD * (180 / Math.PI);

// Damage travel rules (crates/nova_gameplay/src/damage.rs). Both bullet curves
// are ratios against a reference closing speed, and that speed is still an
// engine `f32` in WORLD UNITS per second: 100 u/s, which is the same speed as
// the PDC's authored 1 000 m/s muzzle speed. Everything the widget feeds it is
// therefore in world units too, and only the readout converts.
export const REFERENCE_CLOSING_SPEED = 100; // damage.rs:180 (world units/s)
export const KINETIC_DAMAGE_FLOOR = 0.25; // damage.rs:186
export const KINETIC_DAMAGE_CEILING = 2.0; // damage.rs:192
export const PIERCE_POWER_FLOOR = 0.5; // damage.rs:196
export const PIERCE_POWER_CEILING = 3.0; // damage.rs:201
export const PIERCE_BASE_POWER = 300; // damage.rs:212
// No current Pierce round has a layer-count cap: power bounds the rake and a
// free layer stops it (damage.rs `pierce_remainder`). v0.11.0 also stopped
// every Pierce round after six layers (damage.rs:199 at tag v0.11.0); only the
// v0.11.0 news scope, which shows the rule that release shipped, still applies
// it.
export const V0110_PIERCE_LAYER_CAP = 6;
const EXPLOSIVE_SECTION_TRANSMISSION = 0.65; // damage.rs:519
// Blast free pressure falls off linearly to zero at the radius; each
// destroyed structural layer transmits 65%, a surviving layer stops the wave
// (damage.rs `nova_blast` docs :521-530, ray walk `pressure_at_target` :624).

// Gravity wells (crates/nova_gameplay/src/gravity.rs). Mass (`mu`) is the ONLY
// authored gravity quantity: both the pull `a = mu / r^2` and the reach (the
// SOI, where that pull decays to the cutoff) fall out of it (gravity.rs:96-108).
// The whole well model is ENGINE UNITS and stays that way: `mu` is u^3/s^2, so
// an SI one would be a thousand times this, and the cutoff below is u/s^2.
const SOI_CUTOFF_ACCEL = 0.25; // gravity.rs:211 (world units/s^2)
const GRAVITY_FADE_FRACTION = 0.15; // gravity.rs:212
const GRAVITY_SURFACE_MARGIN = 1.0; // gravity.rs:213 (world units)
const WELL_SWITCH_HYSTERESIS = 1.1; // gravity.rs:214
// ORBIT's trusted band (crates/nova_ship/src/flight/state.rs).
const ORBIT_CLEARANCE_FACTOR = 1.5; // state.rs:392
const ORBIT_BAND_SAFETY = 0.9; // state.rs:393
// Two authored wells of mission scale, from the belt bench
// (examples/playable/shared/first_shift_stage.rs). A scenario's `mass`
// is still an `Option<f32>` in u^3/s^2 (nova_scenario/src/objects/asteroid.rs:92).
const INSPECTION_PLANETOID_MU = 27000; // first_shift_stage.rs:32 (u^3/s^2)
const CONCEALMENT_PLANETOID_MU = 20000; // first_shift_stage.rs:50 (u^3/s^2)

// Radar locking (crates/nova_ship/src/input/targeting/). The dwell curve's
// reference range is still an engine `f32` in world units (state.rs:63-66), so
// the trainer's contact distances are world units too.
export const RADAR_TAP_SECS = 0.25; // gesture.rs:20
export const RADAR_PICK_TOLERANCE = 0.045; // radar.rs:20 (share of the viewport half-height)
// Bevy's default PerspectiveProjection fov (PI / 4, vertical): the view the
// pick tolerance is turned into degrees against.
const DEFAULT_VERTICAL_FOV_DEG = 45;
// The radar pick's half-angle at the default view, about one degree.
export const RADAR_PICK_HALF_ANGLE_DEG =
    (Math.atan(
        RADAR_PICK_TOLERANCE *
            Math.tan(((DEFAULT_VERTICAL_FOV_DEG / 2) * Math.PI) / 180)
    ) *
        180) /
    Math.PI;
export const LOCK_DWELL_BASE = 0.6; // state.rs:81
export const LOCK_DWELL_RANGE_FACTOR = 1.5; // state.rs:82
export const LOCK_DWELL_REFERENCE_RANGE = 2000; // state.rs:83 (world units)
export const LOCK_DWELL_MIN = 0.25; // state.rs:84
export const LOCK_DWELL_MAX = 2.5; // state.rs:85

// GOTO flight controller (crates/nova_ship/src/flight/state.rs defaults;
// the speed-envelope and flip rules are ported from flight/guidance.rs).
// `FlightSettings` is engine tuning and every length and speed on it is still
// WORLD UNITS - the doc comments on the fields say so - so the GOTO scope
// models in world units and converts only where it prints.
// Cited by FIELD, not by line: the file moves and a stale line number reads
// like a checked fact.
export const ARRIVAL_STANDOFF = 50; // FlightSettings::arrival_standoff (world units)
const DECEL_MARGIN = 0.85; // FlightSettings::decel_margin
const MIN_APPROACH_SPEED = 1.5; // FlightSettings::min_approach_speed (u/s)
const ARRIVAL_SPOOL_PAD = 0.5; // FlightSettings::arrival_spool_pad
const STOP_SPEED_EPSILON = 0.2; // FlightSettings::stop_speed_epsilon (u/s)
const TURN_RATE_SCALE = 0.9; // FlightSettings::turn_rate_scale
const TURN_RATE_MIN_DEG = 10; // FlightSettings::turn_rate_min_deg
const TURN_RATE_MAX_DEG = 240; // FlightSettings::turn_rate_max_deg
export const RCS_ACCEL = 4.905; // FlightSettings::rcs_accel (world units/s^2)
export const RCS_HANDOFF_SPEED = 10.0; // FlightSettings::rcs_handoff_speed (world units/s)

// ---- units -----------------------------------------------------------------
//
// Readings follow the HUD's policy: whole meters below a kilometer, kilometers
// above it, speeds in m/s. The four plain formatters take SI, because that is
// what the authored catalog now holds. The four `engine*` ones take a world-
// unit figure and are the ONLY place the engine scale is applied - they exist
// for the scopes that model an engine quantity (gravity, the flight settings,
// the attitude arm, the damage curves' closing speed, the build lattice).

/**
 * Meters in one engine world unit (crates/nova_events/src/units.rs:32).
 *
 * Still needed because several scopes model engine quantities directly: the
 * gravity well (`mu` in u^3/s^2 and its u/s^2 cutoff), `FlightSettings`
 * (standoff, approach floor, RCS), the structural arm read off collider
 * boxes, the damage curves' reference closing speed, and the build lattice a
 * railgun corridor is counted in - a cell is one world unit, so 10 m.
 */
export const METERS_PER_UNIT = 10;

function numText(n: number, decimals: number): string {
    return n.toLocaleString("en-US", { maximumFractionDigits: decimals });
}

/** A length in meters, or in kilometers from one kilometer up. */
export function meters(m: number, decimals = 0): string {
    if (Math.abs(m) >= 1000) return `${numText(m / 1000, 2)} km`;
    return `${numText(m, decimals)} m`;
}

/** A length in meters, always as kilometers. */
export function kilometers(m: number, decimals = 2): string {
    return `${numText(m / 1000, decimals)} km`;
}

/** A speed in meters per second. */
export function metersPerSec(mps: number, decimals = 0): string {
    return `${numText(mps, decimals)} m/s`;
}

/** An acceleration in meters per second squared. */
export function metersPerSec2(mps2: number, decimals = 1): string {
    return `${numText(mps2, decimals)} m/s^2`;
}

/** An engine world-unit length, read out in meters. */
export function engineMeters(units: number, decimals = 0): string {
    return meters(units * METERS_PER_UNIT, decimals);
}

/** An engine world-unit length, read out in kilometers. */
export function engineKilometers(units: number, decimals = 2): string {
    return kilometers(units * METERS_PER_UNIT, decimals);
}

/** An engine world-unit speed, read out in meters per second. */
export function engineMetersPerSec(unitsPerSec: number, decimals = 0): string {
    return metersPerSec(unitsPerSec * METERS_PER_UNIT, decimals);
}

/** An engine world-unit acceleration, read out in m/s^2. */
export function engineMetersPerSec2(
    unitsPerSec2: number,
    decimals = 1
): string {
    return metersPerSec2(unitsPerSec2 * METERS_PER_UNIT, decimals);
}

// The attitude envelope (crates/nova_ship/src/physics/attitude.rs, `AttitudeEnvelope::new`): a
// hull's turn ceiling is the lower of its computers' torque over its inertia
// and the structural load limit over its arm. Nothing authors the ceiling.
// The load limit is SI (`MetersPerSecondSquared`); the arm arrives from
// collider geometry in world units and crosses in `structuralCeiling` below,
// exactly as `AttitudeEnvelope::new` takes `Meters::from_engine(arm)`
// (controller_section.rs:487-489).
const LOAD_LIMIT = 8 * 9.81; // m/s^2, scale.rs:17 (MetersPerSecondSquared)
const CONTROLLER_MAX_TORQUE = 9760; // controller.rs
// The Interceptor: its structural arm, centre of mass to the outer FACE of
// its furthest section (attitude.rs, `structural_arm`). WORLD UNITS - it is measured off
// avian collider boxes, and the cell tables below are the same geometry.
// The GOTO widget flies this hull. `hullState(INTERCEPTOR_CELLS)` re-derives it
// from the ship's own cells and agrees, which is the check that the assembly
// model below is the game's; `web/tests/widgets.test.ts` holds them together.
export const INTERCEPTOR_ARM_U = 4.419;

// Thrust is authored as an IMPULSE PER FIXED TICK and handed to avian with no
// `dt` factor, so a hull's acceleration is its summed magnitude times the tick
// RATE over its mass (thruster_section.rs:474-481,:569-575) - and that
// acceleration comes out in WORLD UNITS per second squared. Nothing configures
// `Time<Fixed>`, so the rate is Bevy's own.
const FIXED_TICK_HZ = 64; // thruster_section.rs:489
const THRUSTER_MAGNITUDE = 1.0; // thruster.rs, and the ledger's own drives

// Catalog fixtures (crates/nova_authoring/src/base_content/sections/).
// Authored content is METERS now, so the blast radius is the metric number.
const LIGHT_HULL_HP = 60; // hull.rs (light_hull_section)
const TORPEDO_BLAST_DAMAGE = 750; // the tube bay's `blast_damage` (Serpent/Lance warhead)
const TORPEDO_BLAST_RADIUS = 300; // the tube bay's `blast_radius` (Meters)

// The shared turret mount (turret.rs `turret_joint_tree`). Traverse is
// unbounded (the yaw joint's `min`/`max` are None) and elevation runs from the
// depression floor to straight up (the pitch joint's `min`/`max`), so what a
// mount cannot see is a cone under its own keel and nothing else. Every hinge
// slews at the same rate (every joint's `speed`).
//
// Cited by FIELD, not by line: the six line numbers this block used to carry
// had all drifted off their values.
const TURRET_DEPRESSION_DEG = -10; // turret.rs `TURRET_DEPRESSION_LIMIT` (PI / 18)
const TURRET_ELEVATION_DEG = 90; // the pitch joint's `max` (FRAC_PI_2)
const TURRET_SLEW_DEG_S = 180; // every joint's `speed` (PI rad/s)
// A turret has no range field: muzzle speed times projectile lifetime IS its
// reach (config.rs:135-144), 1 000 m/s over 2.0 s.
const PDC_REACH = 2000; // meters; the PDC's `muzzle_speed` x `projectile_lifetime`

// Magazines and the quiet interval that refills them
// (crates/nova_ship/src/sections/ammo.rs). One reload rule serves every
// section kind (ammo.rs:189, sections/mod.rs:223): a SUCCESSFUL shot resets
// the clock (ammo.rs:136), a whole batch lands the moment the clock passes
// the delay (ammo.rs:171-174), and the total is clamped at capacity
// (ammo.rs:156). An EMPTY trigger pull never resets it (ammo.rs:134), so a
// dry weapon reloads while the trigger is still held down.
const PDC_CAPACITY = 500; // turret.rs
const PDC_RELOAD_DELAY = 3.0; // turret.rs
const PDC_RELOAD_AMOUNT = 200; // turret.rs
const PDC_FIRE_RATE = 100; // turret.rs (rounds per second)
const BAY_CAPACITY = 6; // the tube bay's `ammo_capacity`
const BAY_RELOAD_DELAY = 10.0; // the tube bay's `reload.delay`
const BAY_RELOAD_AMOUNT = 1; // the tube bay's `reload.amount`
const BAY_FIRE_RATE = 1.0; // the tube bay's `fire_rate` (launches per second)

// The terminal weave (crates/nova_ship/src/sections/torpedo_section/). The
// corkscrew rides at full amplitude beyond three blast radii and tapers to
// nothing half a radius out, so the torpedo arrives dead on the aim point
// (projectile.rs:435-439).
const WEAVE_FULL_RADII = 3.0; // projectile.rs:437
const WEAVE_ZERO_RADII = 0.5; // projectile.rs:436
const SERPENT_WEAVE_ANGLE = 0.44; // mod.rs:414 (rad, the balance knob)
const SERPENT_WEAVE_RATE = 1.4; // mod.rs:415 (rad/s)

// The spinal lance (railgun.rs, `railgun_lance_section`). Its slug is a
// Pierce round, and no Pierce round has a layer cap (damage.rs
// `pierce_remainder`), so `slug_power` alone bounds what one shot takes, and
// at 15 000 m/s the pierce curve sits at its 3.0 ceiling whatever the ships are
// doing. The shot's cycle is the charge plus the one-shell reload.
const LANCE_CHARGE_SECONDS = 1.5; // railgun.rs
const LANCE_SLUG_SPEED = 15000; // railgun.rs (MetersPerSecond)
const LANCE_SLUG_DAMAGE = 300; // railgun.rs
const LANCE_SLUG_POWER = 1800; // railgun.rs
const LANCE_RAKE_RADIUS = 10; // railgun.rs (Meters)
const LANCE_SLUG_LIFETIME = 1.2; // railgun.rs
const LANCE_RELOAD_DELAY = 12; // railgun.rs
const LANCE_CYCLE_SECS = LANCE_CHARGE_SECONDS + LANCE_RELOAD_DELAY;
const LANCE_REACH = LANCE_SLUG_SPEED * LANCE_SLUG_LIFETIME; // meters
// The corridor scope counts BUILD CELLS, and a cell is one world unit - the
// same crossing the gun makes when it hands the rake to the sweep as
// `radius.to_engine()` (railgun_section/firing.rs:215-218). This is the one
// place the authored corridor meets the lattice.
export const LANCE_RAKE_RADIUS_CELLS = LANCE_RAKE_RADIUS / METERS_PER_UNIT;
const REINFORCED_HULL_HP = 200; // hull.rs

// The kinetic PDC round (turret.rs; the pierce round is half of it) and the
// torpedoes' reach at the bay's 100 s lifetime (torpedo_bay.rs), from the
// measured along-the-line table at the head of torpedo_bay.rs -
// that table is still quoted in world units, so the reaches and cruise caps
// below are its numbers stated in meters. A torpedo's cruise cap is authored:
// torpedo_bay.rs (Lance) and torpedo_section/mod.rs:413 (Serpent).
const KINETIC_PDC_BULLET_DAMAGE = 4.0; // turret.rs
const PDC_MUZZLE_SPEED = 1000; // turret.rs (MetersPerSecond)
const SERPENT_REACH = 28920; // meters; torpedo_bay.rs (2 892 u)
const LANCE_TORPEDO_REACH = 30570; // meters; torpedo_bay.rs (3 057 u)
const SERPENT_CRUISE = 320; // torpedo_section/mod.rs:413 (MetersPerSecond)
const LANCE_TORPEDO_CRUISE = 350; // torpedo_bay.rs (MetersPerSecond)
// Rounds one stock PDC spends to stop each type (torpedo_bay.rs).
const ROUNDS_PER_LANCE_TORPEDO = 116;
const ROUNDS_PER_SERPENT = 390;
// The reference runner speed this closing comparison is quoted against - what
// a torpedo has to catch when the target is running, not a limit the game puts
// on a ship (base_content/sections/torpedo_bay.rs:25-28).
const RUNNER_SPEED = 150;

// ---- pure models (mirror the Rust rules) ----------------------------------

const clamp = (v: number, lo: number, hi: number): number =>
    Math.min(hi, Math.max(lo, v));

// Steady-state tracking lag against a target crossing at `crossDegS`: lag is
// where the per-frame correction equals the per-frame target motion
// (simplified model - the course of the real servo between frames).
export function aimLagOldDeg(fps: number, crossDegS: number): number {
    return crossDegS / (OLD_PER_FRAME_GAIN * fps);
}
export function aimLagNowDeg(fps: number, crossDegS: number): number {
    const gain = 1 - Math.exp(-AIM_CORRECTION_RATE / fps);
    return crossDegS / fps / gain;
}

// damage.rs:242-244. Closing speed is world units per second, the same
// system as REFERENCE_CLOSING_SPEED.
export function kineticDamageMultiplier(closingSpeed: number): number {
    return clamp(
        closingSpeed / REFERENCE_CLOSING_SPEED,
        KINETIC_DAMAGE_FLOOR,
        KINETIC_DAMAGE_CEILING
    );
}
// damage.rs:254-256, on the same world-unit closing speed.
export function piercePowerMultiplier(closingSpeed: number): number {
    return clamp(
        closingSpeed / REFERENCE_CLOSING_SPEED,
        PIERCE_POWER_FLOOR,
        PIERCE_POWER_CEILING
    );
}

interface SectionResult {
    state: "dead" | "hit" | "intact";
    dealt: number;
}

// Kinetic walk (damage.rs:432-444 rule): the round spends its damage budget;
// it carries on only through sections it destroys, and a section it fails to
// destroy absorbs it whole.
export function kineticWalk(
    damage: number,
    closingSpeed: number,
    sections: number,
    hp: number
): { results: SectionResult[]; leftover: number } {
    const scale = kineticDamageMultiplier(closingSpeed);
    const results: SectionResult[] = [];
    let remaining = damage;
    for (let i = 0; i < sections; i++) {
        if (remaining <= 0) {
            results.push({ state: "intact", dealt: 0 });
            continue;
        }
        const punch = remaining * scale;
        if (punch <= hp) {
            results.push({ state: punch >= hp ? "dead" : "hit", dealt: punch });
            remaining = 0;
        } else {
            results.push({ state: "dead", dealt: hp });
            remaining -= hp / scale;
        }
    }
    return { results, leftover: Math.max(0, remaining) };
}

// Pierce walk (damage.rs `pierce_remainder` rule): full authored damage to
// every section crossed; crossing costs the section's MAX health (not
// remaining) out of the round's power budget, and a free crossing stops the
// rake. `layerCap` is null under the current rules; the v0.11.0 news scope
// passes V0110_PIERCE_LAYER_CAP, and that release bounded a free layer only
// by the cap.
export function pierceWalk(
    damage: number,
    closingSpeed: number,
    sections: number,
    hp: number,
    layerCap: number | null
): { results: SectionResult[]; cost: number; raked: number } {
    const cost = hp / piercePowerMultiplier(closingSpeed);
    const results: SectionResult[] = [];
    let power = PIERCE_BASE_POWER;
    let raked = 0;
    for (let i = 0; i < sections; i++) {
        if (power <= 0 || (layerCap !== null && raked >= layerCap)) {
            results.push({ state: "intact", dealt: 0 });
            continue;
        }
        results.push({ state: damage >= hp ? "dead" : "hit", dealt: damage });
        raked += 1;
        power = layerCap === null && cost <= 0 ? 0 : power - cost;
    }
    return { results, cost, raked };
}

interface BlastLayer {
    incoming: number;
    state: "dead" | "holds" | "shielded";
}

// Blast ray walk (damage.rs `pressure_at_target` :624 rule) over structural layers at fixed
// distances: linear falloff, 0.65x per destroyed layer, a surviving layer
// zeroes everything behind it.
export function blastWalk(
    maxDamage: number,
    radius: number,
    layerDistances: number[],
    hp: number,
    targetDistance: number
): { layers: BlastLayer[]; target: number } {
    const falloff = (d: number): number =>
        d >= radius ? 0 : maxDamage * (1 - d / radius);
    const layers: BlastLayer[] = [];
    let destroyed = 0;
    let stopped = false;
    for (const d of layerDistances) {
        if (stopped) {
            layers.push({ incoming: 0, state: "shielded" });
            continue;
        }
        const incoming =
            falloff(d) * Math.pow(EXPLOSIVE_SECTION_TRANSMISSION, destroyed);
        if (incoming >= hp) {
            layers.push({ incoming, state: "dead" });
            destroyed += 1;
        } else {
            layers.push({ incoming, state: "holds" });
            stopped = true;
        }
    }
    const target = stopped
        ? 0
        : falloff(targetDistance) *
          Math.pow(EXPLOSIVE_SECTION_TRANSMISSION, destroyed);
    return { layers, target };
}

// The pressure the wave still carries at travel distance `d` along the centre
// ray: the same rules as blastWalk, sampled mid-flight. Zero once a surviving
// layer stopped the wave or past the radius. The blast scope derives every
// frame of its sweep from this; the game itself resolves a blast in one tick.
export function blastFront(
    maxDamage: number,
    radius: number,
    layerDistances: number[],
    hp: number,
    d: number
): { pressure: number; destroyed: number; stopped: boolean } {
    const falloff = (x: number): number =>
        x >= radius ? 0 : maxDamage * (1 - x / radius);
    let destroyed = 0;
    for (const dist of layerDistances) {
        if (dist > d) break;
        const incoming =
            falloff(dist) * Math.pow(EXPLOSIVE_SECTION_TRANSMISSION, destroyed);
        if (incoming >= hp) destroyed += 1;
        else return { pressure: 0, destroyed, stopped: true };
    }
    return {
        pressure:
            falloff(d) * Math.pow(EXPLOSIVE_SECTION_TRANSMISSION, destroyed),
        destroyed,
        stopped: false,
    };
}

// The two ceilings and the lower one (attitude.rs, `AttitudeEnvelope::new`). Inertia is the
// hull's largest principal moment; the arm runs from the centre of mass to the
// outer face of the furthest live section, in world units.
export function torqueCeiling(torque: number, inertia: number): number {
    return inertia > 0 ? Math.max(torque, 0) / inertia : Infinity;
}
// The one crossing in the attitude model: the arm is measured off collider
// boxes in world units, the load limit is `MetersPerSecondSquared`, so the arm
// becomes meters before the division - exactly what the game does when it
// calls `AttitudeEnvelope::new(.., Meters::from_engine(arm))`
// (controller_section.rs:487-489). The result is rad/s^2 either way.
export function structuralCeiling(armUnits: number): number {
    const arm = Math.max(armUnits, 0) * METERS_PER_UNIT;
    return arm > 0 ? LOAD_LIMIT / arm : Infinity;
}
export function attitudeCeiling(
    torque: number,
    inertia: number,
    armUnits: number
): number {
    return Math.min(
        torqueCeiling(torque, inertia),
        structuralCeiling(armUnits)
    );
}

// The rate at which the centripetal load alone spends the whole structural
// budget: hold it and nothing is left to turn harder with (attitude.rs, `AttitudeEnvelope::sustained_turn_rate`).
export function sustainedTurnRate(armUnits: number): number {
    return Math.sqrt(structuralCeiling(armUnits));
}

// A bang-bang 180 at `alpha` takes `2 * sqrt(pi / alpha)` (guidance.rs:307-308).
export function flipSeconds(alpha: number): number {
    return alpha > 0 ? 2 * Math.sqrt(Math.PI / alpha) : Infinity;
}

// SOI from mass alone: the distance where the raw inverse-square pull decays
// to the cutoff, floored at the body radius (gravity.rs:96-108).
export function soiRadius(mu: number, bodyRadius: number): number {
    return Math.max(Math.sqrt(mu / SOI_CUTOFF_ACCEL), bodyRadius);
}

// The pull at distance r (gravity.rs:301-333): inverse square off `mu`,
// clamped at the surface margin (no singularity slingshots), smoothstepped to
// exactly zero across the outer 15% of the SOI.
export function wellAccel(
    mu: number,
    r: number,
    bodyRadius: number,
    soi: number
): number {
    if (mu <= 0 || soi <= 0 || r >= soi) return 0; // gravity.rs:314-316
    const rEff = Math.max(r, bodyRadius + GRAVITY_SURFACE_MARGIN); // gravity.rs:319
    const base = mu / (rEff * rEff); // gravity.rs:320
    const fadeStart = soi * (1 - GRAVITY_FADE_FRACTION); // gravity.rs:324
    let fade = 1;
    if (r > fadeStart) {
        const t = clamp((soi - r) / Math.max(soi - fadeStart, 1e-12), 0, 1);
        fade = t * t * (3 - 2 * t); // gravity.rs:325-330
    }
    return base * fade; // gravity.rs:332
}

// gravity.rs:335-342. The ORBIT verb burns to this tangentially.
export function circularOrbitSpeed(mu: number, r: number): number {
    if (mu <= 0 || r <= 0) return 0;
    return Math.sqrt(mu / r);
}

// The band ORBIT will accept a ring in (guidance.rs:216-236): clear of the
// surface by the clearance factor, safely inside the fade band. Null when the
// band is empty (ORBIT refuses the well).
export function orbitBand(
    bodyRadius: number,
    soi: number
): { min: number; max: number } | null {
    const min = ORBIT_CLEARANCE_FACTOR * (bodyRadius + GRAVITY_SURFACE_MARGIN);
    const max = ORBIT_BAND_SAFETY * soi * (1 - GRAVITY_FADE_FRACTION);
    return min > max ? null : { min, max };
}

// Dominant-well pick over (id, pull) candidates (gravity.rs:344-372): the
// strongest wins, but an incumbent holds until a challenger clearly beats it
// - strictly more than `hysteresis x` the incumbent's pull (gravity.rs:365).
export function dominantWell(
    current: number | null,
    pulls: number[]
): number | null {
    let strongest = -1;
    let strongestPull = 0;
    pulls.forEach((p, i) => {
        if (p > 0 && (strongest < 0 || p > strongestPull)) {
            strongest = i;
            strongestPull = p;
        }
    });
    if (strongest < 0) return null;
    if (current !== null) {
        const incumbent = pulls[current] ?? 0;
        if (
            incumbent > 0 &&
            strongestPull <= incumbent * WELL_SWITCH_HYSTERESIS
        )
            return current;
    }
    return strongest;
}

// Lock-on dwell before a radar lock commits (radar.rs:239-252): base time
// stretched by range up to the reference, hard-clamped either side.
export function lockDwellSecs(distance: number): number {
    const reach = clamp(distance / LOCK_DWELL_REFERENCE_RANGE, 0, 1);
    const raw = LOCK_DWELL_BASE * (1 + LOCK_DWELL_RANGE_FACTOR * reach);
    return clamp(raw, LOCK_DWELL_MIN, LOCK_DWELL_MAX);
}

// Staged clearing on a tap (gesture.rs:125-175): one lock per tap, combat
// first; the travel branch is gated on weapons LOWERED.
export function clearStep(
    raised: boolean,
    combat: boolean,
    travel: boolean
): "combat" | "travel" | "none" {
    if (combat) return "combat";
    if (!raised && travel) return "travel";
    return "none";
}

// The contextual HUD model (crates/nova_hud/src/): which elements are up in
// a given situation. Cinematic clears every tier (lib.rs:152-162); the ammo
// layer opens on hot weapons OR a combat lock and on nothing else
// (situation.rs ammo_relevant, ammo_readout.rs sync_ammo_gate) - a low or
// reloading magazine only changes how a shown gauge is painted; the speed
// chip's AP mark and the destination marker follow the autopilot
// (flight_status.rs speed_chip_look, drive_destination_anchor); the
// reticle follows the combat lock (torpedo_target.rs drive_reticle_anchor);
// the viewfinder shows the combat lock, else the travel lock
// (target_inset.rs inset_subject).
// Weapons are hot while raised OR combat-locked (nova_ship
// input/targeting/safety.rs:30), so a lock is never shown safe.
export interface HudSituationsModel {
    autopilot: boolean;
    combatLock: boolean;
    travelLock: boolean;
    weaponsRaised: boolean;
    lowAmmo: boolean;
    reloading: boolean;
    cinematic: boolean;
}
export interface HudElementState {
    name: string;
    kind: "instrument" | "chrome" | "status";
    on: boolean;
    detail: string;
}
export function hudElements(s: HudSituationsModel): HudElementState[] {
    const e = (
        name: string,
        kind: HudElementState["kind"],
        on: boolean,
        detail: string
    ): HudElementState => ({
        name,
        kind,
        on: on && !s.cinematic,
        detail: s.cinematic ? "cleared at Cinematic" : detail,
    });
    const weaponsHot = s.weaponsRaised || s.combatLock;
    return [
        e(
            "Velocity sphere",
            "instrument",
            true,
            s.autopilot ? "cyan - the autopilot palette" : "white and blue"
        ),
        e(
            "Speed chip",
            "instrument",
            true,
            s.autopilot ? "grown 1.14x - it is the number you fly by" : "steady"
        ),
        e(
            "Mode chip",
            "instrument",
            s.autopilot,
            s.autopilot
                ? "verb and phase, e.g. AP GOTO - BURN"
                : "arrives with the autopilot"
        ),
        e(
            "Destination marker",
            "instrument",
            s.autopilot,
            s.autopilot
                ? "GOTO and ORBIT only - STOP flies without one"
                : "arrives with GOTO or ORBIT"
        ),
        e(
            "Combat reticle + DST/CLS",
            "instrument",
            s.combatLock,
            s.combatLock
                ? "readout grown; pulses while firing"
                : "arrives with a combat lock"
        ),
        e(
            "Target viewfinder",
            "chrome",
            s.combatLock || s.travelLock,
            s.combatLock
                ? "combat target: frame hot-red, corner ticks out"
                : s.travelLock
                  ? "travel target: neutral frame and closing speed"
                  : "arrives with a lock"
        ),
        e(
            "Ammo gauges",
            "instrument",
            weaponsHot,
            !weaponsHot
                ? "arrive with raised weapons or a combat lock"
                : s.reloading
                  ? "reload pulse on the incoming batch"
                  : s.lowAmmo
                    ? "amber warn breath at a quarter magazine"
                    : "lit while weapons are hot"
        ),
        e(
            "Bore sight (a hull with a railgun)",
            "instrument",
            weaponsHot,
            weaponsHot
                ? "the line of fire, a ring on each section it would gut"
                : "arrives with hot weapons; dimmed through a reload"
        ),
        e(
            "Allegiance markers",
            "instrument",
            true,
            "deliberately not contextual - a brawl stays legible"
        ),
        e(
            "Keybind dock",
            "chrome",
            true,
            s.combatLock
                ? "RADAR chip inverted - the lock is what you would change"
                : "only the verbs that would do something right now"
        ),
        e("Status bar", "status", true, "fps and version"),
    ];
}

// The three-state hostility model (crates/nova_gameplay/src/hostility.rs `hostility`).
// "none" = a body with no allegiance at all (asteroids, debris).
export type Side = "player" | "enemy" | "neutral" | "none";
export function hostility(a: Side, b: Side): "own" | "hostile" | "neutral" {
    const combatant = (s: Side): boolean => s === "player" || s === "enemy";
    if (!combatant(a) || !combatant(b)) return "neutral";
    return a === b ? "own" : "hostile";
}

// The hull's average turn rate from its DERIVED attitude ceiling
// (guidance.rs:307-318): a bang-bang 180 at `alpha` averages
// `sqrt(pi * alpha) / 2`, scaled and clamped by the flight settings.
export function hullTurnRate(alpha: number): number {
    const optimum = Math.sqrt(Math.PI * Math.max(alpha, 0)) * 0.5;
    const lo = (TURN_RATE_MIN_DEG * Math.PI) / 180;
    const hi = (TURN_RATE_MAX_DEG * Math.PI) / 180;
    return clamp(optimum * TURN_RATE_SCALE, lo, hi);
}

// The arrival speed envelope (guidance.rs:25-60), gravity-free form: the
// fastest closing speed from which a flip taking `lead` seconds still stops
// in `distance`. With lead 0 this is exactly sqrt(2 * a * margin * d).
export function arrivalSpeedLimit(
    distance: number,
    accel: number,
    lead: number
): number {
    const braking = Math.max(accel, 0) * DECEL_MARGIN;
    const d = Math.max(distance, 0);
    if (braking <= 0 || d <= 0) return 0;
    const l = Math.max(lead, 0);
    return (
        -braking * l + Math.sqrt(braking * braking * l * l + 2 * braking * d)
    );
}

// The flip line (guidance.rs:86-118), gravity-free: GOTO swings retrograde
// once `distance <= standoff + v * lead + v^2 / (2 * a * margin)`.
export function gotoFlipDistance(
    v: number,
    standoff: number,
    accel: number,
    lead: number
): number {
    const braking = Math.max(accel, 0) * DECEL_MARGIN;
    return standoff + v * lead + (v * v) / (2 * braking);
}

export interface GotoSample {
    t: number;
    x: number; // travelled, world units from the start point
    v: number; // closing speed, world units per second
    phase: "burn" | "flip" | "brake" | "settle";
}

// A 1D replay of a GOTO leg: burn on the envelope, coast through the flip,
// brake at margin, ease the last stretch to rest on RCS. Simplified
// presentation (no gravity, one forward drive group so the brake angle is a
// full 180); the envelope, flip and standoff rules are the game's own.
export function gotoSim(
    targetDistance: number,
    targetRadius: number,
    accel: number
): {
    samples: GotoSample[];
    standoff: number;
    flipT: number;
    flipX: number;
    peakV: number;
    duration: number;
} {
    // The whole arrival model: target radius + mover radius + margin. The
    // interceptor this scope flies contributes its own structural arm, so the
    // leg parks its HULL FACE one margin off the target's surface.
    const standoff =
        ARRIVAL_STANDOFF + Math.max(targetRadius, 0) + INTERCEPTOR_ARM_U;
    const park = targetDistance - standoff;
    const turnRate = hullTurnRate(structuralCeiling(INTERCEPTOR_ARM_U));
    const lead = Math.PI / turnRate + ARRIVAL_SPOOL_PAD; // autopilot.rs:209
    const braking = accel * DECEL_MARGIN;
    const dt = 1 / 60;
    const samples: GotoSample[] = [];
    let t = 0;
    let x = 0;
    let v = 0;
    let phase: GotoSample["phase"] = "burn";
    let flipUntil = 0;
    let flipT = 0;
    let flipX = 0;
    let peakV = 0;
    samples.push({ t, x, v, phase });
    // Hard cap the sim at 20 scope minutes; every legal slider setting
    // resolves far earlier.
    while (t < 1200) {
        t += dt;
        if (phase === "burn") {
            v += accel * dt;
            const remaining = park - x;
            if (v * lead + (v * v) / (2 * braking) >= remaining) {
                phase = "flip";
                flipUntil = t + lead;
                flipT = t;
                flipX = x;
            }
        } else if (phase === "flip") {
            if (t >= flipUntil) phase = "brake";
        } else if (phase === "brake") {
            // Outside the standoff the envelope floors the approach at
            // 1.5 world units per second; inside it the drive brakes for zero,
            // and only under the RCS hand-off speed do the fine jets take over.
            v = Math.max(v - braking * dt, x < park ? MIN_APPROACH_SPEED : 0);
            if (x >= park && v <= RCS_HANDOFF_SPEED) phase = "settle";
        } else {
            // RCS settle (autopilot.rs:568-602): main drive cut, the fine
            // jets brake the last stretch.
            v = Math.max(v - RCS_ACCEL * dt, 0);
        }
        x += v * dt;
        peakV = Math.max(peakV, v);
        samples.push({ t, x, v, phase });
        if (phase === "settle" && v <= STOP_SPEED_EPSILON) break;
    }
    return { samples, standoff, flipT, flipX, peakV, duration: t };
}

// A weapon's whole ammunition rule: what it holds, how fast it spends it, and
// the quiet batch that brings it back.
export interface AmmoRule {
    capacity: number;
    rate: number; // shots per second
    delay: number; // quiet seconds one batch costs
    amount: number; // shots one batch returns
}

// The rate a weapon holds forever by firing each batch the moment it lands:
// `amount / (delay + amount / rate)`. turret.rs works the shipped PDC
// through it - 200 / (3 + 200/100) = 40 rounds/s against a 100/s cyclic rate.
export function sustainedRate(w: AmmoRule): number {
    return w.amount / (w.delay + w.amount / w.rate);
}

// Quiet seconds from empty back to full: whole batches, since a partial one
// never lands (ammo.rs:172-174).
export function refillSecs(w: AmmoRule): number {
    return Math.ceil(w.capacity / w.amount) * w.delay;
}

export interface AmmoSample {
    t: number;
    rounds: number;
    firing: boolean;
}

// Replay a burst-and-quiet trigger pattern against the reload rule. Mirrors
// `SectionReload::advance` (ammo.rs:161-180): while shots are landing the
// clock is pinned at zero, and it only accumulates through a quiet stretch -
// or through a stretch where the trigger is down on an EMPTY weapon, which
// reloads exactly like silence does.
export function ammoTrace(
    w: AmmoRule,
    burst: number,
    quiet: number,
    span: number,
    step = 0.02
): AmmoSample[] {
    const cycle = burst + quiet;
    let rounds = w.capacity;
    let clock = 0;
    const out: AmmoSample[] = [{ t: 0, rounds, firing: burst > 0 }];
    for (let t = 0; t < span - 1e-9; t += step) {
        const firing = cycle > 0 && t % cycle < burst;
        if (firing && rounds > 0) {
            rounds = Math.max(0, rounds - w.rate * step);
            clock = 0;
        } else {
            clock += step;
            while (w.delay > 0 && clock >= w.delay) {
                clock -= w.delay;
                rounds = Math.min(w.capacity, rounds + w.amount);
                if (rounds >= w.capacity) {
                    clock = 0;
                    break;
                }
            }
        }
        out.push({ t: t + step, rounds, firing });
    }
    return out;
}

// Whether the mount can put its barrel on a target at this elevation. The
// reachable band is derived from the elevation hinge's own limits, never from
// a separate occlusion test (arc.rs:46-102).
export function turretBears(elevationDeg: number): boolean {
    return (
        elevationDeg >= TURRET_DEPRESSION_DEG &&
        elevationDeg <= TURRET_ELEVATION_DEG
    );
}

// The fraction of the whole sky one mount can bear on. Traverse is unbounded,
// so the blind volume is exactly the cap below the depression floor and the
// covered fraction is `(1 - sin(floor)) / 2`.
export function turretSkyFraction(): number {
    return (1 - Math.sin((TURRET_DEPRESSION_DEG * Math.PI) / 180)) / 2;
}

// Seconds to bring the barrel round. Traverse and elevation are separate
// hinges turning at the same rate at the same time, so the swing costs the
// LARGER of the two, not their sum.
export function turretSlewSecs(
    traverseDeg: number,
    elevationDeg: number
): number {
    return (
        Math.max(Math.abs(traverseDeg), Math.abs(elevationDeg)) /
        TURRET_SLEW_DEG_S
    );
}

// How much of the authored weave amplitude survives at `distance` from the
// target (projectile.rs:435-439): full beyond three blast radii, linear to
// zero half a radius out, so the run-in ends on the aim point.
export function weaveFade(distance: number, blastRadius: number): number {
    const terminal = blastRadius * WEAVE_ZERO_RADII;
    const full = blastRadius * WEAVE_FULL_RADII;
    return clamp((distance - terminal) / (full - terminal), 0, 1);
}

// ---- DOM helpers ----------------------------------------------------------

// ---- lance corridor -------------------------------------------------------

// The block the corridor scope shoots: BUILD CELLS on a lattice, `x` across,
// `y` up, `layer` deep along the bore, with the bore through (0, 0). A cell is
// one world unit, so 10 m on a side, and every length in this model - the rake
// radius, the offsets, the tip's travel - is counted in cells. It is the stand
// bank of examples/systems/system_railgun_lance.rs in miniature - the same
// 200 hp cells on the same lattice - so the walk below is checked against what
// the game measured there (tests/widgets.test.ts).
export interface CorridorCell {
    x: number;
    y: number;
    layer: number;
    /** Lateral distance from the bore to the cell's nearest point. */
    offset: number;
    /**
     * How far past the entry face the slug's TIP is when the shot first
     * reaches this cell: the tip's own contact down the bore column, the
     * trailing sphere's for everything beside it. Infinity means never.
     */
    reach: number;
    charged: boolean;
}

export interface CorridorResult {
    /** Every cell in charge order; the charged ones lead. */
    cells: CorridorCell[];
    taken: number;
    /** Power one crossing costs at the slug's speed. */
    cost: number;
    spent: number;
    /** Cells taken per layer, entry face first. */
    profile: number[];
    /** Hull health the shot destroyed. */
    removed: number;
}

// The rake rule (crates/nova_gameplay/src/rounds.rs:714, `sweep_raking`). A
// sphere of the authored radius trails the tip by exactly that radius, so
// its front is tangent to the tip and what it sweeps is a cylinder BEHIND
// the tip. A cell `offset` off the bore is inside that cylinder - and so is
// charged - once the tip is `radius - sqrt(radius^2 - offset^2)` past the
// cell's near face; the bore column is the tip's own contact, and a needle
// (radius 0) reaches the bore column and nothing else. Contacts are charged
// by travel depth, then from the axis outward (pass three), each paying
// `max health / pierce multiplier` out of the one budget (damage.rs
// `pierce_remainder`), and the bite that empties the budget still lands. A
// slug at 15 000 m/s pins that multiplier at its 3.0 ceiling. The budget is
// walked in f32 exactly as the game walks it, because 27 x (200 / 3) IS 1800
// and only the rounding decides whether a 28th crossing lands - it does.
//
// `radius` is in CELLS, not meters: the sweep casts the authored corridor in
// world units (railgun_section/firing.rs:215-218), and the lattice counts the
// same units. LANCE_RAKE_RADIUS_CELLS is the shipped 10 m stated that way.
export function lanceCorridor(
    radius: number,
    hp: number,
    width: number,
    height: number,
    depth: number,
    power = LANCE_SLUG_POWER
): CorridorResult {
    const cost = Math.fround(hp / PIERCE_POWER_CEILING);
    const half = (n: number): number => Math.floor(n / 2);
    const cells: CorridorCell[] = [];
    for (let layer = 0; layer < depth; layer++) {
        for (let y = -half(height); y <= half(height); y++) {
            for (let x = -half(width); x <= half(width); x++) {
                const offset = Math.hypot(
                    Math.max(Math.abs(x) - 0.5, 0),
                    Math.max(Math.abs(y) - 0.5, 0)
                );
                let reach = Infinity;
                if (offset === 0) {
                    reach = layer;
                } else if (offset <= radius) {
                    reach =
                        layer +
                        radius -
                        Math.sqrt(radius * radius - offset * offset);
                }
                cells.push({ x, y, layer, offset, reach, charged: false });
            }
        }
    }
    cells.sort(
        (a, b) =>
            a.reach - b.reach ||
            a.offset - b.offset ||
            a.layer - b.layer ||
            a.y - b.y ||
            a.x - b.x
    );
    const profile = new Array<number>(depth).fill(0);
    let remaining = Math.fround(power);
    let taken = 0;
    for (const cell of cells) {
        if (cell.reach === Infinity || remaining <= 0) break;
        cell.charged = true;
        taken += 1;
        profile[cell.layer] += 1;
        remaining = Math.fround(remaining - cost);
    }
    return {
        cells,
        taken,
        cost,
        spent: taken * cost,
        profile,
        removed: taken * Math.min(hp, LANCE_SLUG_DAMAGE),
    };
}

// The three weapon families' reach and time of flight to a target `range`
// METERS out. Reach is never authored: a round's is muzzle speed times its
// lifetime (config.rs:135-144), the slug's the same (railgun.rs),
// and a torpedo's is the along-the-line speed it settles at over the bay's
// lifetime. Every speed and reach here is SI, so the flight time is seconds
// with no conversion anywhere. Infinity: the shot never arrives.
export interface ReachRung {
    name: string;
    reach: number;
    flightSecs: number;
}
export function reachLadder(range: number): ReachRung[] {
    const tof = (reach: number, speed: number): number =>
        range <= reach ? range / speed : Infinity;
    return [
        {
            name: "PDC",
            reach: PDC_REACH,
            flightSecs: tof(PDC_REACH, PDC_MUZZLE_SPEED),
        },
        {
            name: "Lance",
            reach: LANCE_REACH,
            flightSecs: tof(LANCE_REACH, LANCE_SLUG_SPEED),
        },
        {
            name: "Serpent",
            reach: SERPENT_REACH,
            flightSecs: tof(SERPENT_REACH, SERPENT_CRUISE),
        },
        {
            name: "Lance torpedo",
            reach: LANCE_TORPEDO_REACH,
            flightSecs: tof(LANCE_TORPEDO_REACH, LANCE_TORPEDO_CRUISE),
        },
    ];
}

function el<K extends keyof HTMLElementTagNameMap>(
    tag: K,
    className?: string,
    text?: string
): HTMLElementTagNameMap[K] {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
}

const SVG_NS = "http://www.w3.org/2000/svg";
function svgEl<K extends keyof SVGElementTagNameMap>(
    tag: K,
    attrs: Record<string, string>,
    text?: string
): SVGElementTagNameMap[K] {
    const node = document.createElementNS(SVG_NS, tag);
    for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, v);
    if (text !== undefined) node.textContent = text;
    return node;
}

interface Control {
    row: HTMLElement;
    input: HTMLInputElement;
}

// One labeled fader row. `format` renders the live value readout.
function control(
    label: string,
    min: number,
    max: number,
    step: number,
    value: number,
    format: (v: number) => string,
    onInput: () => void
): Control {
    const row = el("label", "widget__control");
    const name = el("span", undefined, `${label}: `);
    const val = el("span", "widget__value", format(value));
    // The label column is sized to its content, so a reading that changes
    // length mid-drag ("10 m (shipped)" to "15 m") would resize the fader
    // under the pointer and the thumb would jump. The widest reading the
    // fader can show sits hidden under the live one, so the column holds.
    let widest = format(value);
    const steps = Math.min(4000, Math.round((max - min) / step));
    for (let i = 0; i <= steps; i++) {
        const reading = format(min + i * step);
        if (reading.length > widest.length) widest = reading;
    }
    const ghost = el("span", "widget__value widget__value--ghost", widest);
    ghost.setAttribute("aria-hidden", "true");
    const reading = el("span", "widget__reading");
    reading.appendChild(val);
    reading.appendChild(ghost);
    name.appendChild(reading);
    const input = el("input", "widget__slider");
    input.type = "range";
    input.min = String(min);
    input.max = String(max);
    input.step = String(step);
    input.value = String(value);
    input.addEventListener("input", () => {
        val.textContent = format(Number(input.value));
        onInput();
    });
    row.appendChild(name);
    row.appendChild(input);
    return { row, input };
}

function header(host: HTMLElement, title: string, hint: string): void {
    host.appendChild(el("p", "widget__tag", "interactive"));
    host.appendChild(el("p", "widget__title", title));
    host.appendChild(el("p", "widget__hint", hint));
}

function stat(row: HTMLElement, label: string): HTMLElement {
    const cell = el("span", undefined, `${label} `);
    const value = el("b");
    cell.appendChild(value);
    row.appendChild(cell);
    return value;
}

function sectionCell(word: string, detail: string, state: string): HTMLElement {
    const cell = el("div", "widget__cell");
    if (state) cell.classList.add(state);
    cell.appendChild(el("b", undefined, word));
    cell.appendChild(document.createTextNode(detail));
    return cell;
}

function numAttr(host: HTMLElement, name: string, fallback: number): number {
    const raw = host.dataset[name];
    const parsed = raw === undefined ? NaN : Number(raw);
    return Number.isFinite(parsed) && parsed > 0 ? parsed : fallback;
}

// ---- scope transport ------------------------------------------------------

// The animated scope widgets replay a resolved outcome in "scope time"; this
// deck owns the clock: a PLAY/REPLAY key, a scrub fader and a T+ readout.
// Under prefers-reduced-motion nothing autoplays and PLAY cuts straight to
// the resolved end state - the scrub still steps every frame by hand.
function reducedMotion(): boolean {
    return (
        typeof window.matchMedia === "function" &&
        window.matchMedia("(prefers-reduced-motion: reduce)").matches
    );
}

interface Transport {
    row: HTMLElement;
    play: () => void;
    seekEnd: () => void;
}

function makeTransport(
    duration: () => number,
    render: (t: number) => void
): Transport {
    let t = 0;
    let raf = 0;
    let last = 0;
    const btn = el("button", "widget__btn", "PLAY");
    btn.type = "button";
    const scrub = el("input", "widget__slider widget__scrub");
    scrub.type = "range";
    scrub.min = "0";
    scrub.max = "1000";
    scrub.step = "1";
    scrub.value = "0";
    scrub.setAttribute("aria-label", "Scrub the scope timeline");
    const clock = el("span", "widget__value widget__clock", "T+0.00s");

    const apply = (): void => {
        render(t);
        scrub.value = String(
            Math.round((t / Math.max(duration(), 1e-6)) * 1000)
        );
        clock.textContent = `T+${t.toFixed(2)}s`;
    };
    const stop = (): void => {
        if (raf) cancelAnimationFrame(raf);
        raf = 0;
    };
    const tick = (now: number): void => {
        t = Math.min(duration(), t + (now - last) / 1000);
        last = now;
        apply();
        if (t >= duration()) {
            raf = 0;
            return;
        }
        raf = requestAnimationFrame(tick);
    };
    const play = (): void => {
        stop();
        btn.textContent = "REPLAY";
        if (reducedMotion()) {
            t = duration();
            apply();
            return;
        }
        t = 0;
        last = performance.now();
        apply();
        raf = requestAnimationFrame(tick);
    };
    const seekEnd = (): void => {
        stop();
        btn.textContent = "REPLAY";
        t = duration();
        apply();
    };
    btn.addEventListener("click", play);
    scrub.addEventListener("input", () => {
        stop();
        btn.textContent = "REPLAY";
        t = (Number(scrub.value) / 1000) * duration();
        render(t);
        clock.textContent = `T+${t.toFixed(2)}s`;
    });

    const row = el("div", "widget__transport");
    row.appendChild(btn);
    row.appendChild(scrub);
    row.appendChild(clock);
    return { row, play, seekEnd };
}

// ---- aim-decay ------------------------------------------------------------

// Tracking lag vs frame rate for the old per-frame servo and the current
// per-second one, against the fire gate. data-cross overrides the crossing
// rate (deg/s).
function initAimDecay(host: HTMLElement): void {
    const cross = numAttr(host, "cross", 9);
    header(
        host,
        "Tracking lag vs frame rate",
        `A target crossing your gun's line of sight at ${cross} deg/s. The servo ` +
            "used to catch up by a fixed fraction of the error per FRAME, so " +
            "slow frames meant more lag - and the guns went quiet exactly " +
            "when the machine struggled. It now corrects per SECOND: the " +
            "same tracking at any frame rate."
    );

    // Plot geometry: fps 10..120 across, lag 0..2.8 deg up.
    const X0 = 44;
    const X1 = 550;
    const Y0 = 204;
    const Y1 = 12;
    const FPS_MIN = 10;
    const FPS_MAX = 120;
    const LAG_MAX = 2.8;
    const x = (fps: number): number =>
        X0 + ((fps - FPS_MIN) / (FPS_MAX - FPS_MIN)) * (X1 - X0);
    const y = (lag: number): number =>
        Y0 - (Math.min(lag, LAG_MAX) / LAG_MAX) * (Y0 - Y1);

    const svg = svgEl("svg", {
        viewBox: "0 0 560 230",
        role: "img",
        "aria-label":
            "Tracking lag in degrees against frame rate, for the old " +
            "per-frame servo and the current per-second servo, with the " +
            "fire gate marked.",
    });
    // Quiet grid + axis text.
    for (const lag of [0, 1, 2]) {
        svg.appendChild(
            svgEl("line", {
                x1: String(X0),
                y1: String(y(lag)),
                x2: String(X1),
                y2: String(y(lag)),
                class: "widget-mark--grid",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(X0 - 6),
                    y: String(y(lag) + 3),
                    "text-anchor": "end",
                    class: "widget-mark--axis",
                },
                lag === 2 ? "2 deg" : String(lag)
            )
        );
    }
    for (const fps of [30, 60, 90, 120]) {
        // The last tick label carries the unit and is end-anchored so it
        // stays inside the viewBox instead of clipping at the right edge.
        const last = fps === 120;
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(last ? X1 + 6 : x(fps)),
                    y: String(Y0 + 16),
                    "text-anchor": last ? "end" : "middle",
                    class: "widget-mark--axis",
                },
                last ? "120 fps" : String(fps)
            )
        );
    }
    const path = (lag: (fps: number) => number): string => {
        const points: string[] = [];
        for (let fps = FPS_MIN; fps <= FPS_MAX; fps += 2) {
            points.push(`${x(fps).toFixed(1)},${y(lag(fps)).toFixed(1)}`);
        }
        return `M${points.join(" L")}`;
    };
    const lagOld = (fps: number): number => aimLagOldDeg(fps, cross);
    const lagNow = (fps: number): number => aimLagNowDeg(fps, cross);
    // The fire gate is the fault line: over it, the gun holds.
    svg.appendChild(
        svgEl("line", {
            x1: String(X0),
            y1: String(y(FIRE_GATE_DEG)),
            x2: String(X1),
            y2: String(y(FIRE_GATE_DEG)),
            class: "widget-mark--gate",
        })
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(X1 - 2),
                y: String(y(FIRE_GATE_DEG) - 5),
                "text-anchor": "end",
                class: "widget-mark--label-gate",
            },
            "fire gate 0.92 deg - over it the gun holds"
        )
    );
    svg.appendChild(
        svgEl("path", { d: path(lagOld), class: "widget-mark--old" })
    );
    svg.appendChild(
        svgEl("path", { d: path(lagNow), class: "widget-mark--now" })
    );
    // Direct labels beat a legend box at this size.
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(x(18) + 6),
                y: String(y(lagOld(18)) - 8),
                class: "widget-mark--label-old",
            },
            "per-frame servo (old)"
        )
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(x(78)),
                y: String(y(lagNow(78)) - 10),
                class: "widget-mark--label-now",
            },
            "per-second servo (current)"
        )
    );
    const cursor = svgEl("line", {
        x1: "0",
        y1: String(Y1),
        x2: "0",
        y2: String(Y0),
        class: "widget-mark--cursor",
    });
    const dotOld = svgEl("circle", { r: "4", class: "widget-mark--dot-old" });
    const dotNow = svgEl("circle", { r: "4", class: "widget-mark--dot-now" });
    svg.appendChild(cursor);
    svg.appendChild(dotOld);
    svg.appendChild(dotNow);

    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    const stats = el("div", "widget__stats");
    const oldStat = stat(stats, "per-frame lag");
    const nowStat = stat(stats, "per-second lag");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const fps = Number(fpsControl.input.value);
        const o = lagOld(fps);
        const n = lagNow(fps);
        cursor.setAttribute("x1", String(x(fps)));
        cursor.setAttribute("x2", String(x(fps)));
        dotOld.setAttribute("cx", String(x(fps)));
        dotOld.setAttribute("cy", String(y(o)));
        dotNow.setAttribute("cx", String(x(fps)));
        dotNow.setAttribute("cy", String(y(n)));
        oldStat.textContent = `${o.toFixed(2)} deg`;
        nowStat.textContent = `${n.toFixed(2)} deg`;
        readout.classList.remove("is-fault");
        if (o > FIRE_GATE_DEG && n <= FIRE_GATE_DEG) {
            readout.textContent =
                "Old servo: over the gate - the gun refuses to fire. " +
                "Current servo: on target and shooting.";
        } else if (o > FIRE_GATE_DEG) {
            readout.textContent =
                "Both servos over the gate at this crossing rate - guns hold.";
            readout.classList.add("is-fault");
        } else {
            readout.textContent =
                "Both inside the gate - the difference only shows when " +
                "frames get slow.";
        }
    };
    const fpsControl = control(
        "Frame rate",
        10,
        120,
        1,
        60,
        (v) => `${v} fps`,
        update
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(fpsControl.row);

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    update();
}

// ---- round-travel ---------------------------------------------------------

// A side-profile firing-range scope: the same stack of sections in two lanes,
// a kinetic slug and a pierce dart replayed crossing it in scope time while
// each round's budget drains by its own rule. data-sections / data-hp
// override the fixture. data-ruleset="0.11.0" replays the six-layer Pierce
// cap that release shipped; without it the scope runs the current rules.
function initRoundTravel(host: HTMLElement): void {
    const sections = numAttr(host, "sections", 5);
    const hp = numAttr(host, "hp", LIGHT_HULL_HP);
    const ruleset = host.dataset.ruleset;
    if (ruleset !== undefined && ruleset !== "0.11.0") {
        host.appendChild(
            el("p", "widget__note", `No round ruleset named "${ruleset}".`)
        );
        return;
    }
    const layerCap = ruleset === "0.11.0" ? V0110_PIERCE_LAYER_CAP : null;
    // Presentation only: impacts resolve instantly in game; the scope replays
    // the walk at a legible speed.
    const ROUND_SPEED = 260; // px of round travel per scope second
    header(
        host,
        "Round scope: one round vs a section stack",
        `${sections} light hull sections, ${hp} hp each (the catalog value), ` +
            "at full integrity. Kinetic spends its damage and stops at the " +
            "first section it cannot destroy; Pierce deals its full damage " +
            "to every section it crosses and spends a separate " +
            `${PIERCE_BASE_POWER}-point power budget on thickness` +
            (layerCap === null
                ? ". "
                : `, at most ${layerCap} sections deep (the v0.11.0 rule). `) +
            "Play the tape and watch both rounds spend their budgets."
    );

    // Scope geometry.
    const X_START = 108;
    const X0S = 150;
    const XEND = 548;
    const GAP = 8;
    const w = (XEND - X0S - (sections - 1) * GAP) / sections;
    const secLeft = (i: number): number => X0S + i * (w + GAP);
    const LANES = [
        { label: "KINETIC / SLUG", top: 34, cy: 62 },
        { label: "PIERCE / DART", top: 146, cy: 174 },
    ];
    const BAR = { x: 12, w: 120, h: 8 };

    const svg = svgEl("svg", {
        viewBox: "0 0 560 240",
        role: "img",
        "aria-label":
            "Round scope: a kinetic slug and a pierce dart each crossing " +
            "the same stack of sections in a side profile, with each " +
            "round's budget draining as it travels.",
    });
    interface LaneCell {
        rect: SVGRectElement;
        word: SVGTextElement;
        detail: SVGTextElement;
    }
    interface Lane {
        cells: LaneCell[];
        round: SVGRectElement;
        impact: SVGCircleElement;
        barFill: SVGRectElement;
        barText: SVGTextElement;
        endText: SVGTextElement;
    }
    const buildLane = (which: 0 | 1): Lane => {
        const geo = LANES[which];
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(BAR.x),
                    y: String(geo.top - 8),
                    class: "widget-mark--word",
                },
                geo.label
            )
        );
        svg.appendChild(
            svgEl("rect", {
                x: String(BAR.x),
                y: String(geo.top + 6),
                width: String(BAR.w),
                height: String(BAR.h),
                rx: "2",
                class: "widget-mark--barframe",
            })
        );
        const barFill = svgEl("rect", {
            x: String(BAR.x),
            y: String(geo.top + 6),
            width: String(BAR.w),
            height: String(BAR.h),
            rx: "2",
            class: "widget-mark--barfill",
        });
        svg.appendChild(barFill);
        const barText = svgEl(
            "text",
            {
                x: String(BAR.x),
                y: String(geo.top + 30),
                class: "widget-mark--detail",
            },
            ""
        );
        svg.appendChild(barText);
        const cells: LaneCell[] = [];
        for (let i = 0; i < sections; i++) {
            const rect = svgEl("rect", {
                x: String(secLeft(i)),
                y: String(geo.top),
                width: String(w),
                height: "52",
                rx: "2",
                class: "widget-mark--section",
            });
            svg.appendChild(rect);
            const word = svgEl(
                "text",
                {
                    x: String(secLeft(i) + w / 2),
                    y: String(geo.cy - 2),
                    "text-anchor": "middle",
                    class: "widget-mark--word",
                },
                ""
            );
            const detail = svgEl(
                "text",
                {
                    x: String(secLeft(i) + w / 2),
                    y: String(geo.cy + 14),
                    "text-anchor": "middle",
                    class: "widget-mark--detail",
                },
                ""
            );
            svg.appendChild(word);
            svg.appendChild(detail);
            cells.push({ rect, word, detail });
        }
        const round = svgEl("rect", {
            x: "0",
            y: String(which === 0 ? geo.cy - 3 : geo.cy - 1.5),
            width: String(which === 0 ? 16 : 26),
            height: String(which === 0 ? 6 : 3),
            rx: "1.5",
            class: which === 0 ? "widget-mark--slug" : "widget-mark--dart",
        });
        svg.appendChild(round);
        const impact = svgEl("circle", {
            cy: String(geo.cy),
            r: "0",
            class: "widget-mark--impact",
            visibility: "hidden",
        });
        svg.appendChild(impact);
        const endText = svgEl(
            "text",
            {
                x: String(XEND),
                y: String(geo.top + 66),
                "text-anchor": "end",
                class: "widget-mark--detail",
            },
            ""
        );
        svg.appendChild(endText);
        return { cells, round, impact, barFill, barText, endText };
    };
    const laneK = buildLane(0);
    const laneP = buildLane(1);
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    // Inset: the two closing-speed clamp curves (damage.rs:242 and :254).
    // The axis is WORLD UNITS per second, because that is what the curves in
    // damage.rs read; every tick prints the same speed in m/s.
    const IX0 = 44;
    const IX1 = 548;
    const IY0 = 118;
    const IY1 = 16;
    const M_MAX = 3.2;
    const ix = (v: number): number =>
        IX0 + ((v - 10) / (400 - 10)) * (IX1 - IX0);
    const iy = (m: number): number => IY0 - (m / M_MAX) * (IY0 - IY1);
    const inset = svgEl("svg", {
        viewBox: "0 0 560 145",
        role: "img",
        "aria-label":
            "Closing-speed clamps: kinetic damage multiplier clamped " +
            "0.25 to 2.0 and pierce power multiplier clamped 0.5 to 3.0, " +
            "with a cursor at the selected closing speed.",
    });
    for (const m of [1, 2, 3]) {
        inset.appendChild(
            svgEl("line", {
                x1: String(IX0),
                y1: String(iy(m)),
                x2: String(IX1),
                y2: String(iy(m)),
                class: "widget-mark--grid",
            })
        );
        inset.appendChild(
            svgEl(
                "text",
                {
                    x: String(IX0 - 6),
                    y: String(iy(m) + 3),
                    "text-anchor": "end",
                    class: "widget-mark--axis",
                },
                `x${m}`
            )
        );
    }
    for (const v of [100, 200, 300, 400]) {
        const lastTick = v === 400;
        inset.appendChild(
            svgEl(
                "text",
                {
                    x: String(lastTick ? IX1 + 6 : ix(v)),
                    y: String(IY0 + 14),
                    "text-anchor": lastTick ? "end" : "middle",
                    class: "widget-mark--axis",
                },
                lastTick
                    ? engineMetersPerSec(v)
                    : numText(v * METERS_PER_UNIT, 0)
            )
        );
    }
    const insetPath = (mult: (v: number) => number): string => {
        const pts: string[] = [];
        for (let v = 10; v <= 400; v += 5) {
            pts.push(`${ix(v).toFixed(1)},${iy(mult(v)).toFixed(1)}`);
        }
        return `M${pts.join(" L")}`;
    };
    inset.appendChild(
        svgEl("path", {
            d: insetPath(kineticDamageMultiplier),
            class: "widget-mark--now",
        })
    );
    inset.appendChild(
        svgEl("path", {
            d: insetPath(piercePowerMultiplier),
            class: "widget-mark--old",
        })
    );
    inset.appendChild(
        svgEl(
            "text",
            {
                x: String(ix(280)),
                y: String(iy(kineticDamageMultiplier(280)) + 16),
                class: "widget-mark--label-now",
            },
            "kinetic damage x"
        )
    );
    inset.appendChild(
        svgEl(
            "text",
            {
                x: String(ix(238)),
                y: String(iy(piercePowerMultiplier(238)) - 10),
                class: "widget-mark--label-old",
            },
            "pierce power x"
        )
    );
    const insetCursor = svgEl("line", {
        y1: String(IY1),
        y2: String(IY0),
        class: "widget-mark--cursor",
    });
    const insetDotK = svgEl("circle", {
        r: "4",
        class: "widget-mark--dot-now",
    });
    const insetDotP = svgEl("circle", {
        r: "4",
        class: "widget-mark--dot-old",
    });
    inset.appendChild(insetCursor);
    inset.appendChild(insetDotK);
    inset.appendChild(insetDotP);
    const insetPlot = el("div", "widget__plot");
    insetPlot.appendChild(inset);

    const kinStats = el("div", "widget__stats");
    const kinScale = stat(kinStats, "kinetic punch");
    const kinDead = stat(kinStats, "destroyed");
    const kinLeft = stat(kinStats, "carries on with");
    const prcStats = el("div", "widget__stats");
    const prcCost = stat(prcStats, "pierce crossing cost");
    const prcRaked = stat(prcStats, "sections raked");
    const prcTotal = stat(prcStats, "total dealt");
    const note = el(
        "p",
        "widget__note",
        "For scale: the shipped PDCs author 4.0 damage per kinetic round " +
            "and 2.0 per pierce round, and chip a section down over a " +
            "burst - the sliders span heavier single rounds so the travel " +
            "rules are visible in one hit."
    );

    // The resolved outcome and the replay schedule, rebuilt per parameter
    // change. All states come from the exported pure walks.
    let kin = kineticWalk(100, REFERENCE_CLOSING_SPEED, sections, hp);
    let prc = pierceWalk(100, REFERENCE_CLOSING_SPEED, sections, hp, layerCap);
    let kinResolveT: (number | undefined)[] = [];
    let kinRemAfter: number[] = [];
    let kinEndX = XEND;
    let kinStopIdx = -1;
    let prcResolveT: (number | undefined)[] = [];
    let prcEndX = XEND;
    let prcReason = "";
    let damageNow = 100;
    const timeAt = (x: number): number => (x - X_START) / ROUND_SPEED;
    const duration = (): number =>
        Math.max(timeAt(kinEndX), timeAt(prcEndX)) + 0.4;

    const recompute = (): void => {
        const speed = Number(speedControl.input.value);
        damageNow = Number(damageControl.input.value);
        kin = kineticWalk(damageNow, speed, sections, hp);
        prc = pierceWalk(damageNow, speed, sections, hp, layerCap);
        const scale = kineticDamageMultiplier(speed);
        // Kinetic: the round stops inside the first section it fails to
        // destroy, or dies spending its last point in a destroyed one.
        kinStopIdx = -1;
        if (kin.leftover <= 0) {
            for (let i = sections - 1; i >= 0; i--) {
                if (kin.results[i].dealt > 0) {
                    kinStopIdx = i;
                    break;
                }
            }
        }
        kinResolveT = [];
        kinRemAfter = [];
        let rem = damageNow;
        for (let i = 0; i < sections; i++) {
            const r = kin.results[i];
            if (r.state === "intact") {
                kinResolveT.push(undefined);
            } else if (i === kinStopIdx) {
                const stopX = secLeft(i) + w * (r.state === "hit" ? 0.4 : 0.7);
                kinResolveT.push(timeAt(stopX));
                rem = 0;
            } else {
                kinResolveT.push(timeAt(secLeft(i) + w * 0.55));
                rem = Math.max(0, rem - hp / scale);
            }
            kinRemAfter.push(rem);
        }
        kinEndX =
            kinStopIdx >= 0
                ? secLeft(kinStopIdx) +
                  w * (kin.results[kinStopIdx].state === "hit" ? 0.4 : 0.7)
                : XEND + 30;
        // Pierce: crossings resolve at each section's far edge.
        prcResolveT = [];
        for (let i = 0; i < sections; i++) {
            prcResolveT.push(
                i < prc.raked ? timeAt(secLeft(i) + w) : undefined
            );
        }
        prcEndX =
            prc.raked < sections ? secLeft(prc.raked - 1) + w + 10 : XEND + 30;
        prcReason =
            prc.raked < sections
                ? prc.raked === layerCap &&
                  PIERCE_BASE_POWER - prc.cost * prc.raked > 0
                    ? "LAYER CAP"
                    : "POWER SPENT"
                : "";
        // Resolved-outcome stats (the scope replays them).
        kinScale.textContent = `x${scale.toFixed(2)}`;
        kinDead.textContent = String(
            kin.results.filter((r) => r.state === "dead").length
        );
        kinLeft.textContent =
            kin.leftover > 0 ? `${Math.round(kin.leftover)} dmg` : "nothing";
        prcCost.textContent = `${Math.round(prc.cost)} of ${PIERCE_BASE_POWER} power`;
        prcRaked.textContent = String(prc.raked);
        prcTotal.textContent = `${Math.round(prc.raked * damageNow)} dmg`;
        insetCursor.setAttribute("x1", String(ix(speed)));
        insetCursor.setAttribute("x2", String(ix(speed)));
        insetDotK.setAttribute("cx", String(ix(speed)));
        insetDotK.setAttribute(
            "cy",
            String(iy(kineticDamageMultiplier(speed)))
        );
        insetDotP.setAttribute("cx", String(ix(speed)));
        insetDotP.setAttribute("cy", String(iy(piercePowerMultiplier(speed))));
    };

    const setCell = (
        cell: LaneCell,
        word: string,
        detail: string,
        state: string,
        flash: boolean
    ): void => {
        cell.word.textContent = word;
        cell.detail.textContent = detail;
        cell.rect.setAttribute(
            "class",
            `widget-mark--section${state ? ` ${state}` : ""}${flash ? " is-flash" : ""}`
        );
        cell.word.setAttribute(
            "class",
            `widget-mark--word${state ? ` ${state}` : ""}`
        );
    };
    const placeRound = (
        lane: Lane,
        x: number,
        endX: number,
        t: number,
        stops: boolean,
        width: number
    ): void => {
        const tEnd = timeAt(endX);
        if (t >= tEnd && (stops || x > XEND + 20)) {
            lane.round.setAttribute("visibility", "hidden");
        } else {
            lane.round.setAttribute("visibility", "visible");
            lane.round.setAttribute("x", String(Math.min(x, endX) - width));
        }
        if (stops && t >= tEnd && t <= tEnd + 0.45) {
            const k = (t - tEnd) / 0.45;
            lane.impact.setAttribute("visibility", "visible");
            lane.impact.setAttribute("cx", String(endX));
            lane.impact.setAttribute("r", (3 + k * 9).toFixed(1));
            lane.impact.setAttribute("opacity", (1 - k).toFixed(2));
        } else {
            lane.impact.setAttribute("visibility", "hidden");
        }
    };
    const renderFrame = (t: number): void => {
        const x = X_START + t * ROUND_SPEED;
        // Kinetic lane.
        placeRound(laneK, x, kinEndX, t, kinStopIdx >= 0, 16);
        let kinRem = damageNow;
        for (let i = 0; i < sections; i++) {
            const rt = kinResolveT[i];
            const r = kin.results[i];
            if (rt !== undefined && t >= rt) {
                kinRem = kinRemAfter[i];
                setCell(
                    laneK.cells[i],
                    r.state === "dead" ? "DEAD" : "HIT",
                    `-${Math.round(r.dealt)} hp`,
                    r.state === "dead" ? "is-dead" : "is-hit",
                    t - rt < 0.18
                );
            } else if (r.state === "intact" && t >= duration() - 0.05) {
                setCell(laneK.cells[i], "CLEAR", `${hp} hp`, "", false);
            } else {
                setCell(laneK.cells[i], `S${i + 1}`, `${hp} hp`, "", false);
            }
        }
        laneK.barFill.setAttribute(
            "width",
            String((Math.max(0, kinRem) / damageNow) * BAR.w)
        );
        laneK.barText.textContent = `budget ${Math.round(kinRem)} dmg`;
        laneK.endText.textContent =
            kinStopIdx < 0 && t >= timeAt(kinEndX)
                ? `exits with ${Math.round(kin.leftover)} dmg`
                : "";
        // Pierce lane.
        placeRound(laneP, x, prcEndX, t, prc.raked < sections, 26);
        let crossed = 0;
        for (let i = 0; i < sections; i++) {
            const rt = prcResolveT[i];
            const r = prc.results[i];
            if (rt !== undefined && t >= rt) {
                crossed = i + 1;
                setCell(
                    laneP.cells[i],
                    r.state === "dead" ? "DEAD" : "HIT",
                    `-${Math.round(r.dealt)} hp`,
                    r.state === "dead" ? "is-dead" : "is-hit",
                    t - rt < 0.18
                );
            } else if (r.state === "intact" && t >= duration() - 0.05) {
                setCell(laneP.cells[i], "CLEAR", `${hp} hp`, "", false);
            } else {
                setCell(laneP.cells[i], `S${i + 1}`, `${hp} hp`, "", false);
            }
        }
        const power = PIERCE_BASE_POWER - prc.cost * crossed;
        laneP.barFill.setAttribute(
            "width",
            String((Math.max(0, power) / PIERCE_BASE_POWER) * BAR.w)
        );
        laneP.barText.textContent = `power ${Math.round(Math.max(0, power))}`;
        laneP.endText.textContent =
            t >= timeAt(prcEndX)
                ? prcReason ||
                  `exits with ${Math.round(Math.max(0, power))} power`
                : "";
    };

    const transport = makeTransport(duration, renderFrame);
    const onParam = (): void => {
        recompute();
        transport.seekEnd();
    };
    const speedControl = control(
        "Closing speed",
        10,
        400,
        10,
        REFERENCE_CLOSING_SPEED,
        (v) => engineMetersPerSec(v),
        onParam
    );
    const damageControl = control(
        "Authored damage",
        20,
        300,
        10,
        100,
        (v) => `${v} hp`,
        onParam
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(speedControl.row);
    controls.appendChild(damageControl.row);

    host.appendChild(controls);
    host.appendChild(transport.row);
    host.appendChild(plot);
    host.appendChild(kinStats);
    host.appendChild(prcStats);
    host.appendChild(insetPlot);
    host.appendChild(note);
    recompute();
    if (reducedMotion()) transport.seekEnd();
    else transport.play();
}

// ---- blast-layers ---------------------------------------------------------

// A PPI blast scope: detonation at the origin, range rings in meters, the
// structural layers as arcs on one bearing, the shock front replayed in
// scope time, and a pressure-vs-distance profile of the centre ray. Every
// distance in here is METERS, the system the warhead is authored in. The
// slider defaults are the shipped Serpent/Lance warhead.
function initBlastLayers(host: HTMLElement): void {
    const hp = numAttr(host, "hp", LIGHT_HULL_HP);
    const LAYER_DISTANCES = [100, 120, 140];
    const TARGET_DISTANCE = 160;
    // Presentation only: the game resolves a blast in one fixed tick; the
    // scope replays it at a legible sweep speed.
    const WAVE_SPEED = 120; // meters of front travel per scope second
    const RING_STEP = 100;
    header(
        host,
        "Blast scope: pressure through a hull",
        `Detonation at the scope origin; three light hull layers (${hp} hp, ` +
            `the catalog value) at 100, 120 and 140 m on the bearing; the ` +
            `section you care about at ${meters(TARGET_DISTANCE)}. Pressure falls ` +
            "off linearly to zero at the radius, every destroyed layer " +
            "passes 65% on, and a layer that survives stops the wave dead. " +
            "Defaults are the shipped torpedo warhead."
    );

    // Scope geometry: PPI on the left, ray profile inset on the right.
    const CX = 170;
    const CY = 172;
    const R_PX = 148;
    const BEARING = -Math.PI * 0.25;
    const HALF_ARC = (26 * Math.PI) / 180;
    const PX0 = 352;
    const PX1 = 548;
    const PY0 = 300;
    const PY1 = 60;
    const pt = (r: number, a: number): [number, number] => [
        CX + r * Math.cos(a),
        CY + r * Math.sin(a),
    ];
    const arcPath = (rPx: number, half: number): string => {
        const [x0, y0] = pt(rPx, BEARING - half);
        const [x1, y1] = pt(rPx, BEARING + half);
        return (
            `M${x0.toFixed(1)} ${y0.toFixed(1)} ` +
            `A${rPx.toFixed(1)} ${rPx.toFixed(1)} 0 0 1 ` +
            `${x1.toFixed(1)} ${y1.toFixed(1)}`
        );
    };

    const svg = svgEl("svg", {
        viewBox: "0 0 560 336",
        role: "img",
        "aria-label":
            "Blast scope: range rings around the detonation point, three " +
            "hull layers and the target section as arcs on one bearing, an " +
            "expanding shock ring, and a pressure-versus-distance profile " +
            "of the centre ray.",
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    const stack = el("div", "widget__stack");
    const stats = el("div", "widget__stats");
    const frontStat = stat(stats, "front");
    const pressureStat = stat(stats, "pressure on the ray");
    const deadStat = stat(stats, "layers destroyed");
    const targetStat = stat(stats, "target section");
    const readout = el("p", "widget__readout");

    // Everything scale-dependent is rebuilt per parameter change (the unit-to-px
    // scale follows the scope range); the sweep then only mutates it.
    let damage = TORPEDO_BLAST_DAMAGE;
    let radius = TORPEDO_BLAST_RADIUS;
    let scopeR = TORPEDO_BLAST_RADIUS;
    let ppu = R_PX / TORPEDO_BLAST_RADIUS;
    let blast = blastWalk(damage, radius, LAYER_DISTANCES, hp, TARGET_DISTANCE);
    let holdDist = Infinity;
    let wave: SVGCircleElement;
    let det: SVGGElement;
    let shadow: SVGPathElement;
    let layerArcs: SVGPathElement[] = [];
    let targetArc: SVGPathElement;
    let profCursor: SVGLineElement;
    let profDot: SVGCircleElement;
    let cells: HTMLElement[] = [];
    const duration = (): number => radius / WAVE_SPEED;

    const rebuild = (): void => {
        blast = blastWalk(damage, radius, LAYER_DISTANCES, hp, TARGET_DISTANCE);
        const holdIdx = blast.layers.findIndex((l) => l.state === "holds");
        holdDist = holdIdx < 0 ? Infinity : LAYER_DISTANCES[holdIdx];
        scopeR =
            Math.ceil(Math.max(radius, TARGET_DISTANCE + 40) / RING_STEP) *
            RING_STEP;
        ppu = R_PX / scopeR;
        svg.replaceChildren();
        // Range rings, labeled in meters along the vertical.
        for (let r = RING_STEP; r <= scopeR; r += RING_STEP) {
            svg.appendChild(
                svgEl("circle", {
                    cx: String(CX),
                    cy: String(CY),
                    r: String(r * ppu),
                    class: "widget-mark--ring",
                })
            );
            svg.appendChild(
                svgEl(
                    "text",
                    {
                        x: String(CX + 4),
                        y: String(CY - r * ppu - 3),
                        class: "widget-mark--axis",
                    },
                    r === scopeR ? meters(r) : numText(r, 0)
                )
            );
        }
        // The authored blast radius: where free pressure reaches zero.
        svg.appendChild(
            svgEl("circle", {
                cx: String(CX),
                cy: String(CY),
                r: String(radius * ppu),
                class: "widget-mark--old",
            })
        );
        const [rlx, rly] = pt(radius * ppu + 4, Math.PI * 0.75);
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(rlx),
                    y: String(rly),
                    "text-anchor": "end",
                    class: "widget-mark--label-old",
                },
                `r ${meters(radius)}`
            )
        );
        // The bearing ray the layers sit on.
        const [rx, ry] = pt(scopeR * ppu, BEARING);
        svg.appendChild(
            svgEl("line", {
                x1: String(CX),
                y1: String(CY),
                x2: String(rx),
                y2: String(ry),
                class: "widget-mark--ray",
            })
        );
        // Blast shadow behind a holding layer (hidden until the front is
        // there): the wedge of the sector the wave never reaches.
        shadow = svgEl("path", {
            d: (() => {
                const r1 = (holdIdx < 0 ? scopeR : holdDist) * ppu;
                const r2 = scopeR * ppu;
                const [ax, ay] = pt(r1, BEARING - HALF_ARC);
                const [bx, by] = pt(r1, BEARING + HALF_ARC);
                const [cx2, cy2] = pt(r2, BEARING + HALF_ARC);
                const [dx, dy] = pt(r2, BEARING - HALF_ARC);
                return (
                    `M${ax.toFixed(1)} ${ay.toFixed(1)} ` +
                    `A${r1.toFixed(1)} ${r1.toFixed(1)} 0 0 1 ` +
                    `${bx.toFixed(1)} ${by.toFixed(1)} ` +
                    `L${cx2.toFixed(1)} ${cy2.toFixed(1)} ` +
                    `A${r2.toFixed(1)} ${r2.toFixed(1)} 0 0 0 ` +
                    `${dx.toFixed(1)} ${dy.toFixed(1)} Z`
                );
            })(),
            class: "widget-mark--shadow",
            visibility: "hidden",
        });
        svg.appendChild(shadow);
        // Layer arcs and the target arc on the bearing.
        layerArcs = LAYER_DISTANCES.map((d) => {
            const arc = svgEl("path", {
                d: arcPath(d * ppu, HALF_ARC),
                class: "widget-mark--layer",
            });
            svg.appendChild(arc);
            return arc;
        });
        targetArc = svgEl("path", {
            d: arcPath(TARGET_DISTANCE * ppu, HALF_ARC * 0.85),
            class: "widget-mark--target-arc",
        });
        svg.appendChild(targetArc);
        const [llx, lly] = pt(
            (LAYER_DISTANCES[2] + 40) * ppu,
            BEARING - HALF_ARC - 0.3
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(llx),
                    y: String(lly),
                    class: "widget-mark--axis",
                },
                "hull layers"
            )
        );
        const [tlx, tly] = pt(
            TARGET_DISTANCE * ppu + 8,
            BEARING + HALF_ARC + 0.16
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(tlx),
                    y: String(tly),
                    class: "widget-mark--axis",
                },
                "target"
            )
        );
        // Detonation point: a small red cross that flashes as the tape starts.
        det = svgEl("g", { class: "widget-mark--det" });
        det.appendChild(
            svgEl("line", {
                x1: String(CX - 5),
                y1: String(CY),
                x2: String(CX + 5),
                y2: String(CY),
            })
        );
        det.appendChild(
            svgEl("line", {
                x1: String(CX),
                y1: String(CY - 5),
                x2: String(CX),
                y2: String(CY + 5),
            })
        );
        svg.appendChild(det);
        // The shock front.
        wave = svgEl("circle", {
            cx: String(CX),
            cy: String(CY),
            r: "0",
            class: "widget-mark--wave",
        });
        svg.appendChild(wave);
        // Ray profile inset: free falloff (dashed) vs transmitted pressure
        // (solid) against distance, with the layer and target positions.
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(PX0),
                    y: String(PY1 - 12),
                    class: "widget-mark--axis",
                },
                "pressure on the ray"
            )
        );
        const xd = (d: number): number => PX0 + (d / scopeR) * (PX1 - PX0);
        const yp = (p: number): number =>
            PY0 - (Math.min(p, damage) / damage) * (PY0 - PY1);
        svg.appendChild(
            svgEl("line", {
                x1: String(PX0),
                y1: String(PY0),
                x2: String(PX1),
                y2: String(PY0),
                class: "widget-mark--grid",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(PX0 - 6),
                    y: String(PY1 + 4),
                    "text-anchor": "end",
                    class: "widget-mark--axis",
                },
                String(damage)
            )
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(PX0 - 6),
                    y: String(PY0 + 4),
                    "text-anchor": "end",
                    class: "widget-mark--axis",
                },
                "0"
            )
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(PX1),
                    y: String(PY0 + 14),
                    "text-anchor": "end",
                    class: "widget-mark--axis",
                },
                meters(scopeR)
            )
        );
        svg.appendChild(
            svgEl("path", {
                d:
                    `M${xd(0).toFixed(1)} ${yp(damage).toFixed(1)} ` +
                    `L${xd(radius).toFixed(1)} ${yp(0).toFixed(1)}`,
                class: "widget-mark--old",
            })
        );
        let prof = `M${xd(0).toFixed(1)} ${yp(damage).toFixed(1)}`;
        let destroyed = 0;
        let stopped = false;
        const fall = (x: number): number =>
            x >= radius ? 0 : damage * (1 - x / radius);
        for (let i = 0; i < LAYER_DISTANCES.length && !stopped; i++) {
            const d = LAYER_DISTANCES[i];
            const before =
                fall(d) * Math.pow(EXPLOSIVE_SECTION_TRANSMISSION, destroyed);
            prof += ` L${xd(d).toFixed(1)} ${yp(before).toFixed(1)}`;
            if (before >= hp) {
                destroyed += 1;
                const after =
                    fall(d) *
                    Math.pow(EXPLOSIVE_SECTION_TRANSMISSION, destroyed);
                prof += ` L${xd(d).toFixed(1)} ${yp(after).toFixed(1)}`;
            } else {
                prof += ` L${xd(d).toFixed(1)} ${yp(0).toFixed(1)}`;
                stopped = true;
            }
        }
        if (!stopped) {
            prof += ` L${xd(radius).toFixed(1)} ${yp(0).toFixed(1)}`;
        }
        svg.appendChild(svgEl("path", { d: prof, class: "widget-mark--now" }));
        for (const d of LAYER_DISTANCES) {
            svg.appendChild(
                svgEl("line", {
                    x1: String(xd(d)),
                    y1: String(PY0),
                    x2: String(xd(d)),
                    y2: String(PY0 + 6),
                    class: "widget-mark--cursor",
                })
            );
        }
        svg.appendChild(
            svgEl("line", {
                x1: String(xd(TARGET_DISTANCE)),
                y1: String(PY0),
                x2: String(xd(TARGET_DISTANCE)),
                y2: String(PY0 + 6),
                class: "widget-mark--gate",
            })
        );
        profCursor = svgEl("line", {
            y1: String(PY1),
            y2: String(PY0),
            class: "widget-mark--cursor",
        });
        profDot = svgEl("circle", { r: "4", class: "widget-mark--dot-now" });
        svg.appendChild(profCursor);
        svg.appendChild(profDot);
        // The per-layer cells restart blank; the sweep fills them.
        stack.replaceChildren();
        cells = LAYER_DISTANCES.map((d) => {
            const cell = sectionCell("STANDBY", `@ ${meters(d)}: ${hp} hp`, "");
            stack.appendChild(cell);
            return cell;
        });
    };

    const setCellState = (
        i: number,
        word: string,
        detail: string,
        state: string
    ): void => {
        if (cells[i].querySelector("b")?.textContent === word) return;
        const cell = sectionCell(word, detail, state);
        cells[i].replaceWith(cell);
        cells[i] = cell;
    };
    const renderFrame = (t: number): void => {
        const front = Math.min(t * WAVE_SPEED, radius);
        const frontInfo = blastFront(
            damage,
            radius,
            LAYER_DISTANCES,
            hp,
            front
        );
        wave.setAttribute("r", String(front * ppu));
        wave.setAttribute("opacity", front >= radius ? "0.35" : "1");
        det.setAttribute("opacity", front < 25 ? "1" : "0.45");
        blast.layers.forEach((layer, i) => {
            const d = LAYER_DISTANCES[i];
            const crossed = front >= d;
            const flash = crossed && front < d + 22;
            let cls = "widget-mark--layer";
            if (crossed) {
                if (layer.state === "dead") cls += " is-dead";
                else if (layer.state === "holds") cls += " is-hold";
                else cls += " is-shielded";
                if (flash) cls += " is-flash";
            }
            layerArcs[i].setAttribute("class", cls);
            const at = `@ ${meters(d)}`;
            if (!crossed) {
                setCellState(i, "STANDBY", `${at}: ${hp} hp`, "");
            } else if (layer.state === "dead") {
                setCellState(
                    i,
                    "DEAD",
                    `${at}: in ${Math.round(layer.incoming)}, passes 65%`,
                    "is-dead"
                );
            } else if (layer.state === "holds") {
                setCellState(
                    i,
                    "HOLDS",
                    `${at}: in ${Math.round(layer.incoming)} vs ${hp} hp`,
                    "is-hit"
                );
            } else {
                setCellState(i, "SHIELDED", `${at}: 0`, "is-clear");
            }
        });
        shadow.setAttribute(
            "visibility",
            front >= holdDist ? "visible" : "hidden"
        );
        const targetReached = front >= TARGET_DISTANCE;
        let tCls = "widget-mark--target-arc";
        if (targetReached) {
            tCls += blast.target > 0 ? " is-hit" : " is-shielded";
            if (front < TARGET_DISTANCE + 22) tCls += " is-flash";
        }
        targetArc.setAttribute("class", tCls);
        // Ray-profile cursor.
        const xd = (d: number): number => PX0 + (d / scopeR) * (PX1 - PX0);
        const yp = (p: number): number =>
            PY0 - (Math.min(p, damage) / damage) * (PY0 - PY1);
        profCursor.setAttribute("x1", String(xd(front)));
        profCursor.setAttribute("x2", String(xd(front)));
        profDot.setAttribute("cx", String(xd(front)));
        profDot.setAttribute("cy", String(yp(frontInfo.pressure)));
        // Readouts tick with the front.
        frontStat.textContent = meters(front);
        pressureStat.textContent = frontInfo.stopped
            ? "0 (stopped)"
            : `${Math.round(frontInfo.pressure)} hp`;
        deadStat.textContent = String(frontInfo.destroyed);
        const destroyed = blast.layers.filter((l) => l.state === "dead").length;
        targetStat.textContent = targetReached
            ? blast.target > 0
                ? `${Math.round(blast.target)} hp`
                : "0 (shielded)"
            : "--";
        readout.classList.remove("is-warn");
        if (t >= duration()) {
            if (blast.target > 0) {
                readout.textContent =
                    `Target section at ${meters(TARGET_DISTANCE)} takes ` +
                    `${Math.round(blast.target)} hp, through ${destroyed} ` +
                    `destroyed layer${destroyed === 1 ? "" : "s"}.`;
            } else {
                readout.textContent =
                    `Target section at ${meters(TARGET_DISTANCE)} takes 0 - a ` +
                    "surviving layer stopped the wave.";
                readout.classList.add("is-warn");
            }
        } else if (frontInfo.stopped) {
            readout.textContent =
                `Wave stopped at the layer holding at ${meters(holdDist)} - ` +
                "everything behind it on the bearing is shielded.";
            readout.classList.add("is-warn");
        } else {
            readout.textContent =
                `Shock front at ${meters(front)} - carrying ` +
                `${Math.round(frontInfo.pressure)} hp along the bearing.`;
        }
    };

    const transport = makeTransport(duration, renderFrame);
    const onParam = (): void => {
        damage = Number(damageControl.input.value);
        radius = Number(radiusControl.input.value);
        rebuild();
        transport.seekEnd();
    };
    const damageControl = control(
        "Blast damage",
        100,
        900,
        25,
        TORPEDO_BLAST_DAMAGE,
        (v) => `${v} hp`,
        onParam
    );
    const radiusControl = control(
        "Blast radius",
        160,
        600,
        20,
        TORPEDO_BLAST_RADIUS,
        (v) => meters(v),
        onParam
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(damageControl.row);
    controls.appendChild(radiusControl.row);

    host.appendChild(controls);
    host.appendChild(transport.row);
    host.appendChild(plot);
    host.appendChild(stack);
    host.appendChild(stats);
    host.appendChild(readout);
    rebuild();
    if (reducedMotion()) transport.seekEnd();
    else transport.play();
}

// ---- built hulls (base) ---------------------------------------------------

type Vec3T = [number, number, number];

interface ShipPart {
    id: string;
    label: string;
    health: number;
    center: Vec3T;
    size: Vec3T;
    /// Which named structure of the ship this cell belongs to. A built hull is
    /// dozens of identical cells, so the widgets shoot GROUPS - the bow, the
    /// ridge, a gun - the way a reader would name them.
    group: string;
}

// The base section prototypes a built hull is assembled from
// (crates/nova_authoring/src/base_content/sections/). `cells` is the
// authored collider box in build-grid cells. A section's mass is that volume
// times its authored density (`BaseSectionConfig::mass`), 1 for every
// prototype listed here. A prototype with no authored collider falls back to
// the unit cube.
interface SectionProto {
    label: string;
    health: number;
    cells: Vec3T;
}
const HULL_CELL: SectionProto = {
    // reinforced_hull_section, hull.rs (no collider: the unit cube)
    label: "HULL",
    health: 200,
    cells: [1, 1, 1],
};
const CONTROLLER_CELL: SectionProto = {
    // basic_controller_section, controller.rs (no collider)
    label: "CTRL",
    health: 100,
    cells: [1, 1, 1],
};
const VECTOR_DRIVE: SectionProto = {
    // vector_thruster_section, thruster.rs, collider 3x3x2
    label: "DRIVE",
    health: 480,
    cells: [3, 3, 2],
};
const LIGHT_HULL: SectionProto = {
    // light_hull_section, hull.rs (no collider) - scavenger grade,
    // a third of a reinforced plate's health for the same box.
    label: "LIGHT",
    health: 60,
    cells: [1, 1, 1],
};
const CAPITAL_DRIVE: SectionProto = {
    // capital_thruster_section, thruster.rs, collider 5x5x3 - the
    // heaviest thing the base catalog offers, and the least health per mass.
    label: "CAPITAL",
    health: 1250,
    cells: [5, 5, 3],
};
const RAILGUN_LANCE: SectionProto = {
    // railgun_lance_section, built by `railgun_lance_prototype` in railgun.rs:
    // RAILGUN_BASE_HEALTH and the LANCE_CELLS collider, 1x1x3.
    label: "LANCE",
    health: 180,
    cells: [1, 1, 3],
};
const TORPEDO_BAY: SectionProto = {
    // torpedo_section, torpedo_bay.rs, collider BAY_CELLS 1x1x2.
    label: "BAY",
    health: 100,
    cells: [1, 1, 2],
};
const BASIC_DRIVE: SectionProto = {
    // basic_thruster_section, thruster.rs (no collider), magnitude 1.0.
    label: "DRIVE",
    health: 70,
    cells: [1, 1, 1],
};
const DOCK_PORT: SectionProto = {
    // docking_port_section, docking_port.rs (no collider: the unit cube)
    label: "DOCK",
    health: 90,
    cells: [1, 1, 1],
};
const PDC_MOUNT: SectionProto = {
    // The shared PDC mount: a 0.5-cell cube that sits ON a hull face rather
    // than standing in for one (turret.rs).
    label: "PDC",
    health: 130,
    cells: [0.5, 0.5, 0.5],
};
const TRUSS_HULL: SectionProto = {
    // truss_hull_section, hull.rs (no collider: the unit cube)
    label: "TRUSS",
    health: 120,
    cells: [1, 1, 1],
};
const MINING_BEAM: SectionProto = {
    // mining_beam_section, mining_beam.rs, collider 1x1x1
    label: "BEAM",
    health: 90,
    cells: [1, 1, 1],
};
const CARGO_INTAKE: SectionProto = {
    // cargo_intake_section, cargo_intake.rs, collider INTAKE_CELLS 3x2x1
    label: "INTAKE",
    health: 90,
    cells: [3, 2, 1],
};

// One authored cell of a built hull, in the terms `assets/base/ships/base.nova`
// writes it: a build-grid position and the prototype seated there. The box is
// the prototype's box as authored, so the authored rotation is not applied.
// A section turned off its own axes (a door-up cargo intake) is written as an
// inline part with its turned box instead.
function cell(
    id: string,
    x: number,
    y: number,
    z: number,
    proto: SectionProto,
    group: string
): ShipPart {
    return {
        id,
        label: proto.label,
        health: proto.health,
        center: [x, y, z],
        size: [...proto.cells],
        group,
    };
}

// The Interceptor (`interceptor` in assets/base/ships/base.nova), the
// small military boat and the hull the drydock figures pose. A one-deck
// armoured arrowhead: a one-cell tip, a body that steps out to seven cells
// across the wings, a PDC mount on each wing tip, the bridge and a cargo
// intake on the deck, a bell drive on each wing tip, one on each of the two
// stern tails and one raised on the dorsal plate behind the intake, and a
// docking collar on the port wing tip.
// Nothing here is a mesh: every cell is a section on the same build grid a
// player builds on.
export const INTERCEPTOR_CELLS: ShipPart[] = [
    cell("plate_0", 0, 0, -4, HULL_CELL, "nose"),
    cell("plate_1", 0, 0, -3, HULL_CELL, "nose"),
    cell("plate_7", -1, 0, -3, HULL_CELL, "nose"),
    cell("plate_13", 1, 0, -3, HULL_CELL, "nose"),
    cell("plate_2", 0, 0, -2, HULL_CELL, "hull"),
    cell("plate_3", 0, 0, -1, HULL_CELL, "hull"),
    cell("plate_4", 0, 0, 0, HULL_CELL, "hull"),
    cell("plate_5", 0, 0, 1, HULL_CELL, "hull"),
    // The dorsal plate: it stands on the deck behind the intake and the
    // raised drive bolts to its aft face.
    cell("plate_6", 0, 1, 1, HULL_CELL, "hull"),
    cell("plate_8", -1, 0, -2, HULL_CELL, "hull"),
    cell("plate_9", -1, 0, -1, HULL_CELL, "hull"),
    cell("plate_10", -1, 0, 0, HULL_CELL, "hull"),
    cell("plate_11", -1, 0, 1, HULL_CELL, "hull"),
    cell("plate_12", -1, 0, 2, HULL_CELL, "hull"),
    cell("plate_14", 1, 0, -2, HULL_CELL, "hull"),
    cell("plate_15", 1, 0, -1, HULL_CELL, "hull"),
    cell("plate_16", 1, 0, 0, HULL_CELL, "hull"),
    cell("plate_17", 1, 0, 1, HULL_CELL, "hull"),
    cell("plate_18", 1, 0, 2, HULL_CELL, "hull"),
    // Each wing carries its tip mount and its tip drive: the mount stands on
    // the tip plate and the drive bolts to it, so neither outlives the wing.
    cell("plate_19", -2, 0, -1, HULL_CELL, "port wing"),
    cell("plate_20", -2, 0, 0, HULL_CELL, "port wing"),
    cell("plate_21", -2, 0, 1, HULL_CELL, "port wing"),
    cell("plate_25", -3, 0, 1, HULL_CELL, "port wing"),
    cell("pdc_port", -3, 0.75, 1, PDC_MOUNT, "port wing"),
    cell("drive_wing_port", -3, 0, 2, BASIC_DRIVE, "port wing"),
    cell("plate_22", 2, 0, -1, HULL_CELL, "starboard wing"),
    cell("plate_23", 2, 0, 0, HULL_CELL, "starboard wing"),
    cell("plate_24", 2, 0, 1, HULL_CELL, "starboard wing"),
    cell("plate_26", 3, 0, 0, HULL_CELL, "starboard wing"),
    cell("plate_27", 3, 0, 1, HULL_CELL, "starboard wing"),
    cell("pdc_starboard", 3, 0.75, 1, PDC_MOUNT, "starboard wing"),
    cell("drive_wing_starboard", 3, 0, 2, BASIC_DRIVE, "starboard wing"),
    cell("bridge", 0, 1, -2, CONTROLLER_CELL, "bridge"),
    // Door up: the 3x2x1 box turned a quarter about x, so it lies 3 wide,
    // 1 tall and 2 long on the deck behind the bridge.
    {
        id: "cargo_intake",
        label: CARGO_INTAKE.label,
        health: CARGO_INTAKE.health,
        center: [0, 1, -0.5],
        size: [3, 1, 2],
        group: "intake",
    },
    cell("drive_port", -1, 0, 3, BASIC_DRIVE, "drives"),
    cell("drive_centre", 0, 1, 2, BASIC_DRIVE, "drives"),
    cell("drive_starboard", 1, 0, 3, BASIC_DRIVE, "drives"),
    cell("port_collar", -3, 0, 0, DOCK_PORT, "collar"),
];

// The one flight computer. A built hull carries its computers as cells like
// anything else, and losing all of them is what ends the ship
// (nova_ship/src/sections/integrity.rs:231-349).
export const INTERCEPTOR_COMPUTERS = ["bridge"];

// The structural graph, DERIVED rather than authored. A built hull mates
// through the link points on the faces its cells press together
// (`derive_link_point_graph`), so two sections are joined exactly when their
// authored boxes share a face - which is what this computes. A modelled craft
// has to author its mates one by one; a built hull cannot, because the grid
// already says.
function gridMates(parts: ShipPart[]): [string, string][] {
    const mates: [string, string][] = [];
    const span = (part: ShipPart, axis: number): [number, number] => [
        part.center[axis] - part.size[axis] * 0.5,
        part.center[axis] + part.size[axis] * 0.5,
    ];
    for (let i = 0; i < parts.length; i++) {
        for (let j = i + 1; j < parts.length; j++) {
            let touching = 0;
            let overlapping = 0;
            for (let axis = 0; axis < 3; axis++) {
                const [aMin, aMax] = span(parts[i], axis);
                const [bMin, bMax] = span(parts[j], axis);
                // A shared face: flush on one axis, overlapping on the other
                // two. Exact equality is right here - every base box lands on
                // the build grid or on a grid face.
                if (aMax === bMin || bMax === aMin) touching++;
                else if (aMax > bMin && bMax > aMin) overlapping++;
            }
            if (touching === 1 && overlapping === 2)
                mates.push([parts[i].id, parts[j].id]);
        }
    }
    return mates;
}

export const INTERCEPTOR_MATES = gridMates(INTERCEPTOR_CELLS);

// A hull the widgets only need the STRUCTURE weight of, written as the bill of
// materials `assets/base/ships/base.nova` assembles it from. A section
// weighs the volume of its own box times its density, 1 for each one here. This
// is NOT the flying mass: every base hull is clad (ships/mod.rs:303) and each
// skin plate adds its own volume at SKIN_DENSITY 0.25 (shell_skin.rs:96),
// which avian folds into the ComputedMass flight divides by (authority.rs:153).
interface SectionCount {
    proto: SectionProto;
    count: number;
}
function bomMass(bom: SectionCount[]): number {
    return bom.reduce(
        (mass, entry) =>
            mass +
            entry.count *
                entry.proto.cells[0] *
                entry.proto.cells[1] *
                entry.proto.cells[2],
        0
    );
}

// The largest eigenvalue of a symmetric 3x3, closed form. This is the
// "conservative axis" the attitude budget is taken against
// (attitude.rs, `AttitudeEnvelope::torque_ceiling`): one scalar has to cover a hull that rolls far more
// easily than it yaws, so it is the WORST of the three.
function largestPrincipal(m: number[][]): number {
    const offDiagonal = m[0][1] ** 2 + m[0][2] ** 2 + m[1][2] ** 2;
    if (offDiagonal < 1e-12) return Math.max(m[0][0], m[1][1], m[2][2]);
    const q = (m[0][0] + m[1][1] + m[2][2]) / 3;
    const p2 =
        (m[0][0] - q) ** 2 +
        (m[1][1] - q) ** 2 +
        (m[2][2] - q) ** 2 +
        2 * offDiagonal;
    const p = Math.sqrt(p2 / 6);
    const b = m.map((row, i) => row.map((v, j) => (v - (i === j ? q : 0)) / p));
    const determinant =
        b[0][0] * (b[1][1] * b[2][2] - b[1][2] * b[2][1]) -
        b[0][1] * (b[1][0] * b[2][2] - b[1][2] * b[2][0]) +
        b[0][2] * (b[1][0] * b[2][1] - b[1][1] * b[2][0]);
    const phi = Math.acos(clamp(determinant / 2, -1, 1)) / 3;
    return q + 2 * p * Math.cos(phi);
}

interface HullState {
    mass: number;
    centerOfMass: Vec3T;
    inertia: number;
    arm: number;
    armSetBy: string;
}

// What avian would measure for a hull assembled from these sections, plus the
// structural arm derived off it (attitude.rs, `structural_arm`). Every part
// here has density 1, so a section's mass is exactly its box volume
// (`BaseSectionConfig::mass`) - which is why NOTHING in this function reads an
// authored mass. Every cell of a base hull sits axis-aligned on the build
// grid, and the ones that carry an authored rotation (the PDC mounts) are
// cubes, the same box under any of them; that is what lets the arm drop the
// rotation term the Rust carries.
export function hullState(parts: ShipPart[]): HullState {
    let mass = 0;
    const com: Vec3T = [0, 0, 0];
    for (const part of parts) {
        const m = part.size[0] * part.size[1] * part.size[2];
        mass += m;
        for (let i = 0; i < 3; i++) com[i] += m * part.center[i];
    }
    if (mass <= 0) {
        return {
            mass: 0,
            centerOfMass: [0, 0, 0],
            inertia: 0,
            arm: 0,
            armSetBy: "",
        };
    }
    for (let i = 0; i < 3; i++) com[i] /= mass;

    const tensor = [
        [0, 0, 0],
        [0, 0, 0],
        [0, 0, 0],
    ];
    for (const part of parts) {
        const [a, b, c] = part.size;
        const m = a * b * c;
        const own = [
            (m * (b * b + c * c)) / 12,
            (m * (a * a + c * c)) / 12,
            (m * (a * a + b * b)) / 12,
        ];
        const d = part.center.map((v, i) => v - com[i]);
        const r2 = d[0] ** 2 + d[1] ** 2 + d[2] ** 2;
        for (let i = 0; i < 3; i++) {
            for (let j = 0; j < 3; j++) {
                tensor[i][j] +=
                    i === j
                        ? own[i] + m * (r2 - d[i] * d[i])
                        : -m * d[i] * d[j];
            }
        }
    }

    let arm = 0;
    let armSetBy = "";
    for (const part of parts) {
        const d = part.center.map((v, i) => v - com[i]);
        const distance = Math.hypot(d[0], d[1], d[2]);
        const half = part.size.map((s) => s * 0.5);
        // A section sitting ON the balance point has no radial ray of its own:
        // its own furthest face is the whole arm it offers (attitude.rs, `structural_arm`).
        const reach =
            distance <= 1e-6
                ? Math.max(half[0], half[1], half[2])
                : distance +
                  half.reduce(
                      (sum, h, i) => sum + (h * Math.abs(d[i])) / distance,
                      0
                  );
        if (reach > arm) {
            arm = reach;
            armSetBy = part.id;
        }
    }
    return {
        mass,
        centerOfMass: com,
        inertia: largestPrincipal(tensor),
        arm,
        armSetBy,
    };
}

// Which sections are still THE SHIP after `destroyed` have been shot off.
//
// A cut that disconnects the structural graph severs it: the body carrying a
// live flight computer keeps ship identity and every other piece drifts away
// as an inert wreck (nova_ship/src/sections/integrity.rs:231-349). `computers`
// names the sections that confer it, so a hull with two of them survives
// losing one - and losing both leaves no ship at all.
export function severedParts(
    parts: ShipPart[],
    mates: [string, string][],
    destroyed: Set<string>,
    computers: string[]
): { held: ShipPart[]; adrift: ShipPart[] } {
    const live = parts.filter((part) => !destroyed.has(part.id));
    if (!computers.some((id) => !destroyed.has(id)))
        return { held: [], adrift: live };

    const neighbours = new Map<string, string[]>();
    for (const part of live) neighbours.set(part.id, []);
    for (const [a, b] of mates) {
        if (!neighbours.has(a) || !neighbours.has(b)) continue;
        neighbours.get(a)?.push(b);
        neighbours.get(b)?.push(a);
    }

    const seen = new Set<string>();
    const components: ShipPart[][] = [];
    for (const part of live) {
        if (seen.has(part.id)) continue;
        const stack = [part.id];
        const ids = new Set<string>([part.id]);
        seen.add(part.id);
        while (stack.length) {
            for (const next of neighbours.get(String(stack.pop())) ?? []) {
                if (seen.has(next)) continue;
                seen.add(next);
                ids.add(next);
                stack.push(next);
            }
        }
        components.push(live.filter((one) => ids.has(one.id)));
    }

    // The retained body, ranked the way the game ranks it: most live flight
    // computers first, then the most BUILT health - the sum of every section's
    // max, not what is left in them (integrity.rs:349-359). Every other
    // component drifts away as a wreck.
    const rank = (component: ShipPart[]): [number, number] => [
        component.filter((one) => computers.includes(one.id)).length,
        component.reduce((sum, one) => sum + one.health, 0),
    ];
    let held = components[0];
    for (const component of components.slice(1)) {
        const [seats, health] = rank(component);
        const [bestSeats, bestHealth] = rank(held);
        if (seats > bestSeats || (seats === bestSeats && health > bestHealth))
            held = component;
    }
    if (!rank(held)[0]) return { held: [], adrift: live };
    return {
        held,
        adrift: live.filter((part) => !held.includes(part)),
    };
}

// ---- controller-arm -------------------------------------------------------

// The interceptor in plan view, with the balance point, the structural arm as a
// ring, and the ceiling that arm buys read off the 8 G curve beside it. Shoot
// structures off and both move - which is the whole model: the ceiling is not
// authored anywhere, it falls out of where the metal ended up.
function initControllerArm(host: HTMLElement): void {
    header(
        host,
        "The arm: what the metal allows",
        "Hull metal takes 8 G at any point on it, so the turn ceiling is " +
            "that limit over the arm from the ship's balance point to its " +
            "furthest face. Shoot structures off the interceptor and watch the " +
            "balance point move, the arm shorten and the ceiling climb."
    );

    // Plan view, drawn in the INTACT ship's frame so the hull stays put and
    // the balance point is the thing seen to move. A ship faces -Z with
    // starboard at +X, so a view from ABOVE with the nose at screen left puts
    // starboard at the TOP - `py` runs against +X, or the caption is lying and
    // every port/starboard label is on the wrong side.
    // Sized so the arm RING fits the panel: the interceptor's arm is over
    // four cells, so the circle it draws is what sets the scale, not the hull.
    const SCALE = 20;
    const AX = 150;
    const AY = 148;
    const px = (z: number): number => AX + z * SCALE;
    const py = (x: number): number => AY - x * SCALE;

    // The 8 G curve beside it. Linear on both axes: the two ceilings are a
    // factor of over twenty-five apart on this hull, so drawing them as two lines
    // would need a log scale that flattens the only curve worth seeing.
    const BX0 = 336;
    const BX1 = 548;
    const BY0 = 210;
    const BY1 = 40;
    const ARM_MIN = 3.0;
    const ARM_MAX = 6.0;
    const CEIL_MAX = 3;
    const bx = (a: number): number =>
        BX0 +
        ((clamp(a, ARM_MIN, ARM_MAX) - ARM_MIN) / (ARM_MAX - ARM_MIN)) *
            (BX1 - BX0);
    const by = (c: number): number =>
        BY0 - (clamp(c, 0, CEIL_MAX) / CEIL_MAX) * (BY0 - BY1);

    const svg = svgEl("svg", {
        viewBox: "0 0 560 280",
        role: "img",
        "aria-label":
            "Left: the interceptor from above, with its balance point, a ring " +
            "at its structural arm, and any sections shot off or set adrift " +
            "marked. Right: turn ceiling against structural arm, with the " +
            "intact ship and the current wreck marked on the curve.",
    });

    svg.appendChild(
        svgEl(
            "text",
            { x: "8", y: "16", class: "widget-mark--axis" },
            "interceptor, from above - nose to the left"
        )
    );
    svg.appendChild(
        svgEl(
            "text",
            { x: String(BX0), y: "16", class: "widget-mark--axis" },
            "ceiling (rad/s^2) against arm (m)"
        )
    );

    // --- panel B furniture, drawn once ---
    for (const c of [1, 2, 3]) {
        svg.appendChild(
            svgEl("line", {
                x1: String(BX0),
                y1: String(by(c)),
                x2: String(BX1),
                y2: String(by(c)),
                class: "widget-mark--grid",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(BX0 - 5),
                    y: String(by(c) + 3),
                    "text-anchor": "end",
                    class: "widget-mark--axis",
                },
                String(c)
            )
        );
    }
    for (const a of [3, 4, 5, 6]) {
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(bx(a)),
                    y: String(BY0 + 14),
                    "text-anchor": "middle",
                    class: "widget-mark--axis",
                },
                a.toFixed(1)
            )
        );
    }
    const curve: string[] = [];
    for (let a = ARM_MIN; a <= ARM_MAX + 1e-9; a += 0.05) {
        curve.push(
            `${bx(a).toFixed(1)},${by(structuralCeiling(a)).toFixed(1)}`
        );
    }
    // `fill` has to be said out loud: the gate mark was written for a straight
    // LINE, which has no fill, and an unfilled path would otherwise flood the
    // area under the curve with the default black.
    svg.appendChild(
        svgEl("path", {
            d: `M${curve.join(" L")}`,
            fill: "none",
            class: "widget-mark--gate",
        })
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(bx(ARM_MIN) + 6),
                y: String(by(structuralCeiling(ARM_MIN)) - 6),
                class: "widget-mark--label-gate",
            },
            "8 G / arm"
        )
    );

    const intact = hullState(INTERCEPTOR_CELLS);
    // Only drawn once there is damage to compare against: on the intact hull
    // this dot sits exactly under the live one.
    const intactDot = svgEl("circle", {
        cx: String(bx(intact.arm)),
        cy: String(by(structuralCeiling(intact.arm))),
        r: "4",
        class: "widget-mark--dot-old",
    });
    const intactLabel = svgEl(
        "text",
        {
            x: String(bx(intact.arm)),
            y: String(by(structuralCeiling(intact.arm)) + 16),
            "text-anchor": "middle",
            class: "widget-mark--label-old",
        },
        "intact"
    );
    svg.appendChild(intactDot);
    svg.appendChild(intactLabel);
    const nowDot = svgEl("circle", { r: "6", class: "widget-mark--dot-now" });

    // --- panel A furniture ---
    const ring = svgEl("circle", { r: "0", class: "widget-mark--ring" });
    const ray = svgEl("line", { class: "widget-mark--ray" });
    const comDot = svgEl("circle", { r: "3.5", class: "widget-mark--dot-now" });
    // The live reading sits in the empty quarter under the curve rather than
    // on the ray, which runs straight through the hull it is measuring.
    const armLabel = svgEl(
        "text",
        { x: String(BX0 - 16), y: "248", class: "widget-mark--label-now" },
        ""
    );
    const adriftWord = svgEl(
        "text",
        { x: "8", y: "272", class: "widget-mark--word is-dead" },
        ""
    );
    const hullGroup = svgEl("g", {});
    svg.appendChild(ring);
    svg.appendChild(hullGroup);
    svg.appendChild(ray);
    svg.appendChild(comDot);
    svg.appendChild(armLabel);
    svg.appendChild(adriftWord);
    svg.appendChild(nowDot);

    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    const stats = el("div", "widget__stats");
    const armStat = stat(stats, "structural arm");
    const ceilingStat = stat(stats, "turn ceiling");
    const bindsStat = stat(stats, "what binds");
    const torqueStat = stat(stats, "the computer offers");
    const flipStat = stat(stats, "180 flip");
    const readout = el("p", "widget__readout");

    const destroyed = new Set<string>();
    const keys = el("div", "widget__keys");
    const keyButtons = new Map<string, HTMLButtonElement>();

    const update = (): void => {
        const { held, adrift } = severedParts(
            INTERCEPTOR_CELLS,
            INTERCEPTOR_MATES,
            destroyed,
            INTERCEPTOR_COMPUTERS
        );
        const state = hullState(held);
        const structural = structuralCeiling(state.arm);
        // Torque sums over computers with no curve and no cap
        // (controller_section.rs:385-388); the interceptor has one, so it
        // offers one cell's twist. Only the seats still ON the retained body count: a
        // computer that severed away is steering a wreck, not this ship.
        const seats = held.filter((part) =>
            INTERCEPTOR_COMPUTERS.includes(part.id)
        ).length;
        const torque = torqueCeiling(
            seats * CONTROLLER_MAX_TORQUE,
            state.inertia
        );
        const ceiling = Math.min(structural, torque);

        hullGroup.replaceChildren();
        // Every live cell as a plate, then ONE label per named structure at
        // its centroid. A built hull is dozens of identical cells, so
        // labelling each rect would print the same word across the whole plan.
        const labelled = new Map<
            string,
            { x: number; y: number; n: number; dead: boolean }
        >();
        for (const part of INTERCEPTOR_CELLS) {
            if (destroyed.has(part.id)) continue;
            const gone = adrift.includes(part);
            hullGroup.appendChild(
                svgEl("rect", {
                    x: String(px(part.center[2] - part.size[2] * 0.5)),
                    y: String(py(part.center[0] + part.size[0] * 0.5)),
                    width: String(part.size[2] * SCALE),
                    height: String(part.size[0] * SCALE),
                    rx: "2",
                    class: `widget-mark--section${gone ? " is-dead" : ""}`,
                })
            );
            const seen = labelled.get(part.group) ?? {
                x: 0,
                y: 0,
                n: 0,
                dead: true,
            };
            seen.x += part.center[2];
            seen.y += part.center[0];
            seen.n += 1;
            seen.dead = seen.dead && gone;
            labelled.set(part.group, seen);
        }
        // The structures along the centreline have centroids a cell or two
        // apart, so a word that would land on one already placed steps one
        // line below it, then one above. The balance dot counts as placed:
        // it sits in the middle of the same structures and hides a word.
        const placed: { x: number; y: number; half: number }[] = held.length
            ? [
                  {
                      x: px(state.centerOfMass[2]),
                      y: py(state.centerOfMass[0]) + 4,
                      half: 6,
                  },
              ]
            : [];
        for (const [group, seen] of labelled) {
            const x = px(seen.x / seen.n);
            const half = group.length * 2.75 + 2;
            const base = py(seen.y / seen.n) + 4;
            const y =
                [0, 11, -11, 22, -22]
                    .map((step) => base + step)
                    .find((line) =>
                        placed.every(
                            (word) =>
                                Math.abs(word.y - line) >= 11 ||
                                Math.abs(word.x - x) >= word.half + half
                        )
                    ) ?? base;
            placed.push({ x, y, half });
            hullGroup.appendChild(
                svgEl(
                    "text",
                    {
                        x: String(x),
                        y: String(y),
                        "text-anchor": "middle",
                        class: seen.dead
                            ? "widget-mark--word is-dead"
                            : "widget-mark--detail",
                    },
                    group
                )
            );
        }

        // Named while the list is short enough to read, counted after that:
        // the plan view already marks them, and one line of glass cannot
        // carry eight part names.
        const adriftNames = adrift.map((part) => part.id.replace(/_/g, " "));
        adriftWord.textContent = !adrift.length
            ? ""
            : adrift.length <= 3
              ? `severed: ${adriftNames.join(", ")} - no longer this ship`
              : `${adrift.length} sections severed - no longer this ship`;

        if (!held.length) {
            ring.setAttribute("r", "0");
            ray.setAttribute("x1", "0");
            ray.setAttribute("y1", "0");
            ray.setAttribute("x2", "0");
            ray.setAttribute("y2", "0");
            comDot.setAttribute("cx", "-20");
            comDot.setAttribute("cy", "-20");
            armLabel.textContent = "";
            nowDot.setAttribute("cx", "-20");
            nowDot.setAttribute("cy", "-20");
            intactDot.setAttribute("opacity", "1");
            intactLabel.setAttribute("opacity", "1");
            armStat.textContent = "-";
            ceilingStat.textContent = "-";
            bindsStat.textContent = "nothing steers";
            torqueStat.textContent = "0 rad/s^2";
            flipStat.textContent = "-";
            readout.classList.add("is-fault");
            readout.textContent = INTERCEPTOR_CELLS.some(
                (part) => !destroyed.has(part.id)
            )
                ? "The flight computer is gone, so nothing is steering: " +
                  "every section still out there is a drifting, tumbling " +
                  "derelict rather than a ship."
                : "Nothing left of the ship at all.";
            return;
        }
        readout.classList.remove("is-fault");

        const cx = px(state.centerOfMass[2]);
        const cy = py(state.centerOfMass[0]);
        comDot.setAttribute("cx", String(cx));
        comDot.setAttribute("cy", String(cy));
        ring.setAttribute("cx", String(cx));
        ring.setAttribute("cy", String(cy));
        ring.setAttribute("r", String(state.arm * SCALE));

        const setter =
            held.find((part) => part.id === state.armSetBy) ?? held[0];
        const dz = setter.center[2] - state.centerOfMass[2];
        const dx = setter.center[0] - state.centerOfMass[0];
        const length = Math.hypot(dz, dx) || 1;
        const tipX = cx + (dz / length) * state.arm * SCALE;
        const tipY = cy - (dx / length) * state.arm * SCALE;
        ray.setAttribute("x1", String(cx));
        ray.setAttribute("y1", String(cy));
        ray.setAttribute("x2", String(tipX));
        ray.setAttribute("y2", String(tipY));
        armLabel.textContent = `arm ${engineMeters(state.arm, 1)}, ceiling ${structural.toFixed(2)} rad/s^2`;

        nowDot.setAttribute("cx", String(bx(state.arm)));
        nowDot.setAttribute("cy", String(by(structural)));
        const damaged = destroyed.size > 0;
        intactDot.setAttribute("opacity", damaged ? "1" : "0");
        intactLabel.setAttribute("opacity", damaged ? "1" : "0");

        armStat.textContent = `${engineMeters(state.arm, 1)}`;
        ceilingStat.textContent = `${ceiling.toFixed(2)} rad/s^2`;
        bindsStat.textContent =
            torque < structural ? "torque-limited" : "structure-limited";
        torqueStat.textContent = `${torque.toFixed(1)} rad/s^2`;
        flipStat.textContent = `${flipSeconds(ceiling).toFixed(2)} s`;

        const gain = (structural / structuralCeiling(intact.arm) - 1) * 100;
        if (!destroyed.size) {
            readout.textContent =
                `${INTERCEPTOR_CELLS.length} sections, ` +
                `${engineMeters(state.arm, 1)} of arm. The metal gives up at ` +
                `${structural.toFixed(2)} rad/s^2, and the one flight ` +
                `computer could push ${torque.toFixed(1)} - ` +
                `${(torque / structural).toFixed(0)} times as hard. This hull ` +
                "is structure-limited while whole, so adding more computers " +
                "would buy no turn rate.";
        } else if (gain <= -0.5) {
            readout.textContent =
                `${destroyed.size} section${destroyed.size === 1 ? "" : "s"} ` +
                `gone${adrift.length ? ` and ${adrift.length} adrift` : ""}, ` +
                `and the arm has grown to ${engineMeters(state.arm, 1)} - so the ` +
                `wreck turns ${Math.abs(gain).toFixed(0)}% SOFTER than the ` +
                "whole ship did. Losing weight off one end drags the balance " +
                "point toward the other, and the reach to whatever is left " +
                "out there gets longer.";
        } else if (gain >= 0.5) {
            readout.textContent =
                `${destroyed.size} section${destroyed.size === 1 ? "" : "s"} ` +
                `gone${adrift.length ? ` and ${adrift.length} adrift` : ""}. ` +
                `The arm is down to ${engineMeters(state.arm, 1)} and the wreck ` +
                `turns ${gain.toFixed(0)}% harder than the whole ship did - ` +
                `a 180 in ${flipSeconds(ceiling).toFixed(2)} s against ` +
                `${flipSeconds(structuralCeiling(intact.arm)).toFixed(2)} s.`;
        } else {
            readout.textContent =
                `${destroyed.size} section${destroyed.size === 1 ? "" : "s"} ` +
                `gone${adrift.length ? ` and ${adrift.length} adrift` : ""}, ` +
                `and the arm is still ${engineMeters(state.arm, 1)}. Damage only ` +
                "buys a turn when it takes weight off ONE end: cut the same " +
                "amount off both and the balance point stays where it was.";
        }
    };

    // One button per named structure rather than one per cell: thirty-eight
    // toggles would not fit under the plot, and a reader shoots the named
    // structure, not the individual cell id.
    const groups: string[] = [];
    for (const part of INTERCEPTOR_CELLS)
        if (!groups.includes(part.group)) groups.push(part.group);
    const groupCells = new Map<string, ShipPart[]>(
        groups.map((group) => [
            group,
            INTERCEPTOR_CELLS.filter((part) => part.group === group),
        ])
    );
    for (const group of groups) {
        const name = group.toUpperCase();
        const btn = el("button", "widget__btn", name);
        btn.type = "button";
        btn.setAttribute("aria-pressed", "false");
        btn.addEventListener("click", () => {
            const cells = groupCells.get(group) ?? [];
            const out = !cells.every((part) => destroyed.has(part.id));
            for (const part of cells) {
                if (out) destroyed.add(part.id);
                else destroyed.delete(part.id);
            }
            btn.textContent = out ? `${name} OUT` : name;
            btn.classList.toggle("is-hot", out);
            btn.setAttribute("aria-pressed", String(out));
            update();
        });
        keyButtons.set(group, btn);
        keys.appendChild(btn);
    }
    const rebuild = el("button", "widget__btn", "REBUILD");
    rebuild.type = "button";
    rebuild.addEventListener("click", () => {
        destroyed.clear();
        for (const [group, btn] of keyButtons) {
            btn.textContent = group.toUpperCase();
            btn.classList.remove("is-hot");
            btn.setAttribute("aria-pressed", "false");
        }
        update();
    });
    keys.appendChild(rebuild);

    const note = el(
        "p",
        "widget__note",
        "The lit dot is the ship's balance point and the ring is its arm: " +
            "the reach to the outer FACE of the furthest section, not to its " +
            "centre. A section weighs its own box times its density, 1 for " +
            "every part here, so both the balance point and the arm are " +
            "read off the interceptor's own cells and nothing else. The " +
            "nose sets the arm, so that button shortens it and the rest " +
            "stays one ship. Cut the hull and the " +
            "structures beyond it are no longer attached to a flight " +
            "computer, so they stop being this ship."
    );

    host.appendChild(keys);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(note);
    update();
}

// ---- controller-margin ----------------------------------------------------

// The 8 G budget as ONE acceleration at the hull's furthest point, split
// between the sideways load a turn already carries and what is left to turn
// harder with. The two add as a vector (attitude.rs, `AttitudeEnvelope::available`), so authority
// does not fall off gently - it holds, then collapses.
function initControllerMargin(host: HTMLElement): void {
    header(
        host,
        "A hard turn spends the margin",
        "The 8 G limit is one acceleration at the ship's furthest point, " +
            "and a turn already spends part of it just holding the curve. " +
            "Roll the interceptor's turn rate up and watch what is left to " +
            "turn HARDER with."
    );

    const arm = hullState(INTERCEPTOR_CELLS).arm;
    const structural = structuralCeiling(arm);
    const sustained = sustainedTurnRate(arm);
    const sustainedDeg = (sustained * 180) / Math.PI;
    const MAX_DEG = sustainedDeg * 1.18;

    const X0 = 46;
    const X1 = 548;
    const Y0 = 168;
    const Y1 = 16;
    const x = (deg: number): number =>
        X0 + (clamp(deg, 0, MAX_DEG) / MAX_DEG) * (X1 - X0);
    const y = (a: number): number =>
        Y0 - (clamp(a, 0, structural) / structural) * (Y0 - Y1);
    // attitude.rs `AttitudeEnvelope::available`, in the widget's units: the two loads are
    // perpendicular components of one acceleration, so the tangential half is
    // what is left of the budget after the centripetal half. Past the corner
    // the hull is already over the limit and the whole budget comes back, to
    // shed rate with.
    const available = (deg: number): number => {
        const spin = (deg * Math.PI) / 180;
        const centripetal = spin * spin;
        return centripetal <= structural
            ? Math.sqrt(structural * structural - centripetal * centripetal)
            : structural;
    };

    const svg = svgEl("svg", {
        viewBox: "0 0 560 200",
        role: "img",
        "aria-label":
            "Turn authority left against the rate the hull is already " +
            "turning at: flat at first, collapsing to nothing at the " +
            "sustained rate, and coming back beyond it so an over-spun hull " +
            "can brake.",
    });
    for (const frac of [0, 0.25, 0.5, 0.75, 1]) {
        const a = structural * frac;
        svg.appendChild(
            svgEl("line", {
                x1: String(X0),
                y1: String(y(a)),
                x2: String(X1),
                y2: String(y(a)),
                class: "widget-mark--grid",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(X0 - 5),
                    y: String(y(a) + 3),
                    "text-anchor": "end",
                    class: "widget-mark--axis",
                },
                a.toFixed(1)
            )
        );
    }
    for (const deg of [0, 25, 50, 75]) {
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(x(deg)),
                    y: String(Y0 + 15),
                    "text-anchor": "middle",
                    class: "widget-mark--axis",
                },
                `${deg}`
            )
        );
    }
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(X1),
                y: String(Y0 + 15),
                "text-anchor": "end",
                class: "widget-mark--axis",
            },
            "turn rate, deg/s"
        )
    );
    // The over-spun band: reachable only when something else put the rate
    // there, so it is marked as ground the ship does not steer into.
    svg.appendChild(
        svgEl("rect", {
            x: String(x(sustainedDeg)),
            y: String(Y1),
            width: String(x(MAX_DEG) - x(sustainedDeg)),
            height: String(Y0 - Y1),
            class: "widget-mark--band",
        })
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String((x(sustainedDeg) + x(MAX_DEG)) / 2),
                y: String(Y1 + 12),
                "text-anchor": "middle",
                class: "widget-mark--detail",
            },
            "over-spun"
        )
    );
    const climb: string[] = [];
    for (let deg = 0; deg <= sustainedDeg; deg += sustainedDeg / 160) {
        climb.push(`${x(deg).toFixed(1)},${y(available(deg)).toFixed(1)}`);
    }
    svg.appendChild(
        svgEl("path", { d: `M${climb.join(" L")}`, class: "widget-mark--now" })
    );
    svg.appendChild(
        svgEl("path", {
            d: `M${x(sustainedDeg).toFixed(1)},${y(structural).toFixed(1)} L${x(MAX_DEG).toFixed(1)},${y(structural).toFixed(1)}`,
            class: "widget-mark--now",
        })
    );
    svg.appendChild(
        svgEl("line", {
            x1: String(x(sustainedDeg)),
            y1: String(Y1),
            x2: String(x(sustainedDeg)),
            y2: String(Y0),
            class: "widget-mark--gate",
        })
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(x(sustainedDeg) - 5),
                y: String(Y1 + 12),
                "text-anchor": "end",
                class: "widget-mark--label-gate",
            },
            `committed at ${sustainedDeg.toFixed(0)} deg/s`
        )
    );
    const cursor = svgEl("line", {
        y1: String(Y1),
        y2: String(Y0),
        class: "widget-mark--cursor",
    });
    svg.appendChild(cursor);
    const dot = svgEl("circle", { r: "5", class: "widget-mark--dot-now" });
    svg.appendChild(dot);
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    const stats = el("div", "widget__stats");
    const rateStat = stat(stats, "turn rate");
    const leftStat = stat(stats, "authority left");
    const spentStat = stat(stats, "budget spent holding it");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const deg = Number(rateControl.input.value);
        const left = available(deg);
        cursor.setAttribute("x1", String(x(deg)));
        cursor.setAttribute("x2", String(x(deg)));
        dot.setAttribute("cx", String(x(deg)));
        dot.setAttribute("cy", String(y(left)));

        rateStat.textContent = `${deg.toFixed(0)} deg/s`;
        leftStat.textContent = `${left.toFixed(2)} rad/s^2`;
        spentStat.textContent = `${Math.round(100 - (100 * left) / structural)}%`;
        if (deg < sustainedDeg * 0.5) {
            readout.classList.remove("is-warn");
            readout.textContent =
                `At ${deg.toFixed(0)} deg/s the interceptor has ` +
                `${Math.round((100 * left) / structural)}% of its budget ` +
                "still in hand. Below about half the committed rate the " +
                "sideways load is a rounding error and the ship tightens " +
                "as fast as it did from rest.";
        } else if (deg < sustainedDeg) {
            readout.classList.add("is-warn");
            readout.textContent =
                `At ${deg.toFixed(0)} deg/s holding the curve already costs ` +
                `${Math.round(100 - (100 * left) / structural)}% of the ` +
                "budget, and the last of it goes fast: the two loads add as " +
                "a vector, so authority does not taper - it holds, then " +
                "falls off a cliff.";
        } else {
            readout.classList.add("is-warn");
            readout.textContent =
                `Past ${sustainedDeg.toFixed(0)} deg/s the turn alone is over ` +
                "the limit. Nothing a player does gets here - a ram or a " +
                "blast does - and the ship gets its whole budget back to " +
                "SHED the rate with, rather than being trapped in a spin it " +
                "can never stop.";
        }
    };
    const rateControl = control(
        "Turn rate",
        0,
        Math.round(MAX_DEG),
        1,
        Math.round(sustainedDeg * 0.75),
        (v) => `${v} deg/s`,
        update
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(rateControl.row);

    const note = el(
        "p",
        "widget__note",
        "The interceptor's own numbers: a " +
            `${engineMeters(arm, 1)} arm, so ${structural.toFixed(2)} rad/s^2 ` +
            `of budget and ${sustainedDeg.toFixed(0)} deg/s of committed ` +
            "turn. A longer ship commits earlier and a shorter one later, " +
            "but the shape of this curve is the same on every hull, because " +
            "the arm divides out of it."
    );

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(note);
    update();
}

// ---- gravity-well ---------------------------------------------------------

// A pull-vs-distance profile of one well: the surface clamp plateau, the
// inverse-square slope, the smoothstep fade band, the SOI edge where the pull
// is exactly zero, and ORBIT's trusted band. Mass is the only authored
// quantity - reach and strength both fall out of the mu slider.
function initGravityWell(host: HTMLElement): void {
    header(
        host,
        "Well scope: the pull profile",
        "One gravity well, read along a ray from its center. The pull is " +
            "a = mu / r^2 off the authored mass alone - held at its surface " +
            "value below the rock (no slingshots), smoothstepped to exactly " +
            "zero across the outer 15% of the sphere of influence. Drag the " +
            "ship out and watch the zones hand over."
    );

    // A wider left gutter than the sibling plots: the top axis label carries
    // a unit ("33 m/s^2") and must not clip at the viewBox edge.
    const X0 = 68;
    const X1 = 548;
    const Y0 = 196;
    const Y1 = 16;
    const svg = svgEl("svg", {
        viewBox: "0 0 560 250",
        role: "img",
        "aria-label":
            "Pull against distance for one gravity well: a flat surface " +
            "clamp, an inverse-square falloff, a shaded fade band, the " +
            "sphere-of-influence edge at zero, and the ORBIT band marked " +
            "along the axis.",
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    const stats = el("div", "widget__stats");
    const pullStat = stat(stats, "pull");
    const zoneStat = stat(stats, "zone");
    const soiStat = stat(stats, "SOI radius");
    const orbitStat = stat(stats, "orbit speed here");
    const readout = el("p", "widget__readout");

    let mu = INSPECTION_PLANETOID_MU;
    let bodyR = 90;
    let soi = soiRadius(mu, bodyR);
    let xMax = 600;
    let aMax = 1;
    let cursor: SVGLineElement;
    let dot: SVGCircleElement;
    const x = (r: number): number => X0 + (r / xMax) * (X1 - X0);
    const y = (a: number): number =>
        Y0 - (Math.min(a, aMax) / aMax) * (Y0 - Y1);

    const rebuild = (): void => {
        soi = soiRadius(mu, bodyR);
        xMax = Math.ceil((soi + 40) / 50) * 50;
        aMax = wellAccel(mu, 0, bodyR, soi) * 1.12;
        svg.replaceChildren();
        // Axis grid: quarter steps of the clamp value.
        const surface = wellAccel(mu, 0, bodyR, soi);
        for (const a of [surface * 0.5, surface]) {
            svg.appendChild(
                svgEl("line", {
                    x1: String(X0),
                    y1: String(y(a)),
                    x2: String(X1),
                    y2: String(y(a)),
                    class: "widget-mark--grid",
                })
            );
            svg.appendChild(
                svgEl(
                    "text",
                    {
                        x: String(X0 - 6),
                        y: String(y(a) + 3),
                        "text-anchor": "end",
                        class: "widget-mark--axis",
                    },
                    a === surface
                        ? engineMetersPerSec2(a, 0)
                        : numText(a * METERS_PER_UNIT, 0)
                )
            );
        }
        for (const r of [100, 200, 300, 400, 500, 600]) {
            if (r > xMax) break;
            const last = r + 100 > xMax;
            svg.appendChild(
                svgEl(
                    "text",
                    {
                        x: String(last ? x(r) + 6 : x(r)),
                        y: String(Y0 + 16),
                        "text-anchor": last ? "end" : "middle",
                        class: "widget-mark--axis",
                    },
                    last
                        ? engineKilometers(r, 1)
                        : numText((r * METERS_PER_UNIT) / 1000, 1)
                )
            );
        }
        // The rock itself, and the fade band on the glass.
        svg.appendChild(
            svgEl("rect", {
                x: String(X0),
                y: String(Y1),
                width: String(x(bodyR) - X0),
                height: String(Y0 - Y1),
                class: "widget-mark--shadow",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(X0 + 4),
                    y: String(Y1 + 12),
                    class: "widget-mark--axis",
                },
                "rock"
            )
        );
        const fadeStart = soi * (1 - GRAVITY_FADE_FRACTION);
        svg.appendChild(
            svgEl("rect", {
                x: String(x(fadeStart)),
                y: String(Y1),
                width: String(x(soi) - x(fadeStart)),
                height: String(Y0 - Y1),
                class: "widget-mark--band",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(x(fadeStart) - 4),
                    y: String(Y1 + 12),
                    "text-anchor": "end",
                    class: "widget-mark--axis",
                },
                "fade band"
            )
        );
        // SOI edge: past it the well does not exist.
        svg.appendChild(
            svgEl("line", {
                x1: String(x(soi)),
                y1: String(Y1),
                x2: String(x(soi)),
                y2: String(Y0),
                class: "widget-mark--old",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(x(soi) + 4),
                    y: String(Y1 + 26),
                    class: "widget-mark--label-old",
                },
                `SOI ${engineMeters(soi)}`
            )
        );
        // ORBIT's trusted band, as a strip on the axis.
        const band = orbitBand(bodyR, soi);
        if (band) {
            svg.appendChild(
                svgEl("line", {
                    x1: String(x(band.min)),
                    y1: String(Y0 + 24),
                    x2: String(x(band.max)),
                    y2: String(Y0 + 24),
                    class: "widget-mark--now",
                })
            );
            svg.appendChild(
                svgEl(
                    "text",
                    {
                        x: String(x((band.min + band.max) / 2)),
                        y: String(Y0 + 38),
                        "text-anchor": "middle",
                        class: "widget-mark--label-now",
                    },
                    "ORBIT band"
                )
            );
        }
        // The pull profile itself.
        const pts: string[] = [];
        for (let r = 0; r <= xMax; r += xMax / 260) {
            pts.push(
                `${x(r).toFixed(1)},${y(wellAccel(mu, r, bodyR, soi)).toFixed(1)}`
            );
        }
        svg.appendChild(
            svgEl("path", {
                d: `M${pts.join(" L")}`,
                class: "widget-mark--now",
            })
        );
        cursor = svgEl("line", {
            y1: String(Y1),
            y2: String(Y0),
            class: "widget-mark--cursor",
        });
        dot = svgEl("circle", { r: "4", class: "widget-mark--dot-now" });
        svg.appendChild(cursor);
        svg.appendChild(dot);
    };

    const update = (): void => {
        const r = (Number(rControl.input.value) / 100) * xMax;
        const a = wellAccel(mu, r, bodyR, soi);
        cursor.setAttribute("x1", String(x(r)));
        cursor.setAttribute("x2", String(x(r)));
        dot.setAttribute("cx", String(x(r)));
        dot.setAttribute("cy", String(y(a)));
        pullStat.textContent = engineMetersPerSec2(a, 1);
        const fadeStart = soi * (1 - GRAVITY_FADE_FRACTION);
        const zone =
            r >= soi
                ? "OUTSIDE THE SOI"
                : r > fadeStart
                  ? "FADE BAND"
                  : r <= bodyR + GRAVITY_SURFACE_MARGIN
                    ? "ON THE CLAMP"
                    : "INVERSE SQUARE";
        zoneStat.textContent = zone;
        soiStat.textContent = engineMeters(soi);
        const band = orbitBand(bodyR, soi);
        const inBand = band !== null && r >= band.min && r <= band.max;
        orbitStat.textContent =
            r >= soi || r <= bodyR
                ? "--"
                : `${engineMetersPerSec(circularOrbitSpeed(mu, r))}` +
                  (inBand ? "" : " (outside the ORBIT band)");
        readout.classList.remove("is-warn");
        if (r >= soi) {
            readout.textContent =
                "Outside the sphere of influence the well does not exist " +
                "as far as your ship is concerned - the pull is exactly zero.";
        } else if (r > fadeStart) {
            readout.textContent =
                "Inside the fade band: the pull smoothsteps to zero at the " +
                "edge, so there is no force discontinuity to bump across.";
        } else if (r <= bodyR + GRAVITY_SURFACE_MARGIN) {
            readout.textContent =
                "Below the surface margin the pull is held at its surface " +
                "value - grazing the rock is a bump, not a slingshot.";
            readout.classList.add("is-warn");
        } else if (inBand) {
            readout.textContent =
                `Clean inverse square. ORBIT would accept a ring here, at ` +
                `${engineMetersPerSec(circularOrbitSpeed(mu, r))} tangential.`;
        } else {
            readout.textContent =
                "Clean inverse square - but outside ORBIT's trusted band " +
                "(1.5x clearance off the rock, safely inside the fade).";
        }
    };
    const onParam = (): void => {
        mu = Number(muControl.input.value);
        bodyR = Number(radiusControl.input.value);
        rebuild();
        update();
    };
    const muControl = control(
        "Body mass (mu)",
        4000,
        48000,
        1000,
        INSPECTION_PLANETOID_MU,
        (v) => String(v),
        onParam
    );
    const radiusControl = control(
        "Body radius",
        20,
        120,
        5,
        90,
        (v) => engineMeters(v),
        onParam
    );
    const rControl = control(
        "Ship distance",
        0,
        100,
        1,
        40,
        (v) => engineMeters(Math.round((v / 100) * xMax)),
        update
    );
    // The distance fader spans the live scope range, so its readout re-labels
    // when mass changes the SOI.
    const relabel = (): void => {
        const val = rControl.row.querySelector(".widget__value");
        if (val)
            val.textContent = engineMeters(
                Math.round((Number(rControl.input.value) / 100) * xMax)
            );
    };
    muControl.input.addEventListener("input", relabel);
    radiusControl.input.addEventListener("input", relabel);
    const controls = el("div", "widget__controls");
    controls.appendChild(muControl.row);
    controls.appendChild(radiusControl.row);
    controls.appendChild(rControl.row);

    const note = el(
        "p",
        "widget__note",
        "Defaults are the campaign inspection planetoid (mass 27000, drawn rock " +
            "~900 m): a 3.29 km sphere of influence. The concealment planetoid " +
            "authors 20000. The drawn rock is bigger than the body's " +
            "authored nominal radius; the surface clamp bites at the drawn " +
            "surface."
    );

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(note);
    rebuild();
    update();
}

// ---- dominant-well --------------------------------------------------------

// Two overlapping wells on one line: the strongest pull owns the ship, but
// the incumbent keeps ownership until a challenger clearly beats it (a 1.1x
// margin), so dragging the ship back and forth shows the sticky handoff.
function initDominantWell(host: HTMLElement): void {
    const D = 600; // separation of the two well centers, world units
    const RADIUS_A = 60;
    const RADIUS_B = 60;
    header(
        host,
        "Handoff scope: the dominant well",
        `Two wells ${engineMeters(D)} apart. Where their spheres of influence overlap ` +
            "the pulls do not blend - you feel only the DOMINANT well, and " +
            "it keeps ownership until a challenger pulls more than 1.10x " +
            "harder. Drag the ship across the boundary both ways: the " +
            "handoff point depends on where you came from."
    );

    const X0 = 44;
    const X1 = 548;
    const Y0 = 168;
    const Y1 = 16;
    const svg = svgEl("svg", {
        viewBox: "0 0 560 224",
        role: "img",
        "aria-label":
            "Pull curves of two overlapping gravity wells against position " +
            "on the line between them, with the hysteresis window shaded " +
            "and a cursor at the ship position.",
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    const stats = el("div", "widget__stats");
    const pullAStat = stat(stats, "pull from A");
    const pullBStat = stat(stats, "pull from B");
    const ownerStat = stat(stats, "dominant well");
    const readout = el("p", "widget__readout");

    const muA = INSPECTION_PLANETOID_MU;
    const muB = CONCEALMENT_PLANETOID_MU;
    let owner: number | null = null;
    let cursor: SVGLineElement;
    let dotA: SVGCircleElement;
    let dotB: SVGCircleElement;
    let window0 = 0;
    let window1 = 0;
    const x = (p: number): number => X0 + (p / D) * (X1 - X0);
    const pulls = (p: number): [number, number] => [
        wellAccel(muA, p, RADIUS_A, soiRadius(muA, RADIUS_A)),
        wellAccel(muB, D - p, RADIUS_B, soiRadius(muB, RADIUS_B)),
    ];

    const rebuild = (): void => {
        // The hysteresis window: between the point where A can no longer be
        // taken from (moving right) and where B can (scanned numerically).
        window0 = D;
        window1 = 0;
        for (let p = 0; p <= D; p += 1) {
            const [a, b] = pulls(p);
            const aHolds = a > 0 && b <= a * WELL_SWITCH_HYSTERESIS;
            const bHolds = b > 0 && a <= b * WELL_SWITCH_HYSTERESIS;
            if (aHolds && bHolds) {
                window0 = Math.min(window0, p);
                window1 = Math.max(window1, p);
            }
        }
        const aMax =
            Math.max(
                wellAccel(
                    muA,
                    RADIUS_A + 40,
                    RADIUS_A,
                    soiRadius(muA, RADIUS_A)
                ),
                wellAccel(
                    muB,
                    RADIUS_B + 40,
                    RADIUS_B,
                    soiRadius(muB, RADIUS_B)
                )
            ) * 1.1;
        const y = (a: number): number =>
            Y0 - (Math.min(a, aMax) / aMax) * (Y0 - Y1);
        svg.replaceChildren();
        for (const p of [0, 150, 300, 450, 600]) {
            svg.appendChild(
                svgEl(
                    "text",
                    {
                        x: String(x(p)),
                        y: String(Y0 + 16),
                        "text-anchor": p === D ? "end" : "middle",
                        class: "widget-mark--axis",
                    },
                    p === 0 ? "WELL A" : p === D ? "WELL B" : engineMeters(p)
                )
            );
        }
        if (window1 > window0) {
            svg.appendChild(
                svgEl("rect", {
                    x: String(x(window0)),
                    y: String(Y1),
                    width: String(x(window1) - x(window0)),
                    height: String(Y0 - Y1),
                    class: "widget-mark--band",
                })
            );
            svg.appendChild(
                svgEl(
                    "text",
                    {
                        x: String(x((window0 + window1) / 2)),
                        y: String(Y1 + 12),
                        "text-anchor": "middle",
                        class: "widget-mark--axis",
                    },
                    "hysteresis window"
                )
            );
        }
        // Off-scale samples (the surface clamps near each rock dwarf the
        // crossover the scope is scaled for) leave a gap instead of drawing
        // a false plateau along the top edge.
        const pathOf = (which: 0 | 1): string => {
            let d = "";
            let pen = false;
            for (let p = 0; p <= D; p += 2) {
                const a = pulls(p)[which];
                if (a > aMax) {
                    pen = false;
                    continue;
                }
                d += `${pen ? " L" : " M"}${x(p).toFixed(1)} ${y(a).toFixed(1)}`;
                pen = true;
            }
            return d.trim();
        };
        svg.appendChild(
            svgEl("path", { d: pathOf(0), class: "widget-mark--now" })
        );
        svg.appendChild(
            svgEl("path", { d: pathOf(1), class: "widget-mark--old" })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(x(90)),
                    y: String(y(pulls(90)[0]) - 8),
                    class: "widget-mark--label-now",
                },
                "pull from A"
            )
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(x(D - 130)),
                    y: String(y(pulls(D - 130)[1]) - 8),
                    "text-anchor": "start",
                    class: "widget-mark--label-old",
                },
                "pull from B"
            )
        );
        cursor = svgEl("line", {
            y1: String(Y1),
            y2: String(Y0),
            class: "widget-mark--cursor",
        });
        dotA = svgEl("circle", { r: "4", class: "widget-mark--dot-now" });
        dotB = svgEl("circle", { r: "4", class: "widget-mark--dot-old" });
        svg.appendChild(cursor);
        svg.appendChild(dotA);
        svg.appendChild(dotB);
        const aMaxRef = aMax;
        yRef = (a: number): number =>
            Y0 - (Math.min(a, aMaxRef) / aMaxRef) * (Y0 - Y1);
    };
    let yRef: (a: number) => number = () => Y0;

    const update = (): void => {
        const p = Number(posControl.input.value);
        const [a, b] = pulls(p);
        owner = dominantWell(owner, [a, b]);
        cursor.setAttribute("x1", String(x(p)));
        cursor.setAttribute("x2", String(x(p)));
        dotA.setAttribute("cx", String(x(p)));
        dotA.setAttribute("cy", String(yRef(a)));
        dotB.setAttribute("cx", String(x(p)));
        dotB.setAttribute("cy", String(yRef(b)));
        pullAStat.textContent = engineMetersPerSec2(a, 1);
        pullBStat.textContent = engineMetersPerSec2(b, 1);
        ownerStat.textContent =
            owner === null ? "NONE" : owner === 0 ? "WELL A" : "WELL B";
        readout.classList.remove("is-warn");
        if (owner === null) {
            readout.textContent =
                "Outside both spheres of influence - no well owns the ship.";
        } else {
            const incumbent = owner === 0 ? a : b;
            const challenger = owner === 0 ? b : a;
            const ratio = incumbent > 0 ? challenger / incumbent : 0;
            if (p >= window0 && p <= window1) {
                readout.textContent =
                    `Inside the hysteresis window: the challenger pulls ` +
                    `${ratio.toFixed(2)}x the incumbent - it needs more than ` +
                    "1.10x to take over, so ownership keeps whichever well " +
                    "had you last. ORBIT flies the owner.";
                readout.classList.add("is-warn");
            } else {
                readout.textContent =
                    `${owner === 0 ? "Well A" : "Well B"} owns the ship ` +
                    "outright - its pull is what your hull and the ORBIT " +
                    "verb feel; the other well might as well not exist.";
            }
        }
    };
    const posControl = control(
        "Ship position",
        0,
        D,
        2,
        120,
        (v) => engineMeters(v),
        update
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(posControl.row);

    const note = el(
        "p",
        "widget__note",
        "Well A is the campaign inspection planetoid (mass 27000), well B " +
            "the concealment planetoid (mass 20000); both drawn at 600 m here so " +
            "the curves stay legible. The pick and the 1.10x margin are the " +
            "game's own dominant_well rule."
    );

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(note);
    rebuild();
    update();
}

// ---- goto-verb ------------------------------------------------------------

// A GOTO leg on the range: burn out on the speed envelope, swing retrograde
// at the flip line, brake at margin, ease onto the standoff with RCS. The
// scope replays the resolved 1D leg in scope time with the real phase chip.
function initGotoVerb(host: HTMLElement): void {
    const TARGET_RADIUS = 20; // the widget's fixture body, world units
    header(
        host,
        "Autopilot scope: one GOTO leg",
        "GOTO flies the real hull: it burns toward the lock while the " +
            "arrival envelope allows, swings retrograde one flip early, " +
            "brakes at 85% of what the drive can do, and eases the last " +
            "stretch onto a standoff 500 m off the surface with the fine " +
            "jets. Play the tape; the plot shows speed against the envelope."
    );

    // Lane geometry (top): start at left, body at right.
    const LX0 = 24;
    const LX1 = 548;
    const LY = 46;
    // Plot geometry (below): speed vs travelled distance.
    const X0 = 44;
    const X1 = 548;
    const Y0 = 240;
    const Y1 = 106;
    const svg = svgEl("svg", {
        viewBox: "0 0 560 268",
        role: "img",
        "aria-label":
            "A GOTO leg: a ship glyph crossing a lane toward a target body " +
            "with a standoff mark, above a plot of speed against distance " +
            "with the arrival envelope, the flip point and the brake ramp.",
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    const stats = el("div", "widget__stats");
    const peakStat = stat(stats, "peak speed");
    const flipStat = stat(stats, "flip at");
    const etaStat = stat(stats, "leg time");
    const standoffStat = stat(stats, "standoff");
    const readout = el("p", "widget__readout");

    let sim = gotoSim(1200, TARGET_RADIUS, 8);
    let targetDistance = 1200;
    let xMaxV = 1;
    let ship: SVGPathElement;
    let plume: SVGLineElement;
    let phaseText: SVGTextElement;
    let traceEl: SVGPathElement;
    let tracePts: string[] = [];
    let cursorDot: SVGCircleElement;
    const lx = (p: number): number => LX0 + (p / targetDistance) * (LX1 - LX0);
    const px = (p: number): number => X0 + (p / targetDistance) * (X1 - X0);
    const py = (v: number): number =>
        Y0 - (Math.min(v, xMaxV) / xMaxV) * (Y0 - Y1);

    const rebuild = (): void => {
        targetDistance = Number(distControl.input.value);
        const accel = Number(accelControl.input.value);
        sim = gotoSim(targetDistance, TARGET_RADIUS, accel);
        xMaxV = sim.peakV * 1.18;
        svg.replaceChildren();
        // Lane: track, body, standoff tick, park point.
        svg.appendChild(
            svgEl("line", {
                x1: String(LX0),
                y1: String(LY),
                x2: String(LX1),
                y2: String(LY),
                class: "widget-mark--grid",
            })
        );
        const park = targetDistance - sim.standoff;
        // Body radius 11 keeps the disc inside the 560 viewBox at LX1 548.
        svg.appendChild(
            svgEl("circle", {
                cx: String(LX1),
                cy: String(LY),
                r: "11",
                class: "widget-mark--shadow-stroke",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(LX1),
                    y: String(LY + 30),
                    "text-anchor": "end",
                    class: "widget-mark--axis",
                },
                "target"
            )
        );
        svg.appendChild(
            svgEl("line", {
                x1: String(lx(park)),
                y1: String(LY - 12),
                x2: String(lx(park)),
                y2: String(LY + 12),
                class: "widget-mark--gate",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(lx(park)),
                    y: String(LY - 18),
                    "text-anchor": "middle",
                    class: "widget-mark--label-gate",
                },
                "standoff"
            )
        );
        phaseText = svgEl(
            "text",
            {
                x: String(LX0),
                y: String(LY - 18),
                class: "widget-mark--word",
            },
            "AP GOTO - ALIGN"
        );
        svg.appendChild(phaseText);
        plume = svgEl("line", {
            y1: String(LY),
            y2: String(LY),
            class: "widget-mark--plume",
            visibility: "hidden",
        });
        svg.appendChild(plume);
        ship = svgEl("path", { d: "", class: "widget-mark--ship" });
        svg.appendChild(ship);
        // Plot: axes, envelope, flip and park gates, then the live trace.
        for (const v of [Math.round(sim.peakV / 2), Math.round(sim.peakV)]) {
            if (v <= 0) continue;
            svg.appendChild(
                svgEl("line", {
                    x1: String(X0),
                    y1: String(py(v)),
                    x2: String(X1),
                    y2: String(py(v)),
                    class: "widget-mark--grid",
                })
            );
            svg.appendChild(
                svgEl(
                    "text",
                    {
                        x: String(X0 - 6),
                        y: String(py(v) + 3),
                        "text-anchor": "end",
                        class: "widget-mark--axis",
                    },
                    engineMetersPerSec(v)
                )
            );
        }
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(X1),
                    y: String(Y0 + 14),
                    "text-anchor": "end",
                    class: "widget-mark--axis",
                },
                engineMeters(targetDistance)
            )
        );
        // The arrival envelope: the fastest speed the flip still recovers
        // from, drawn against distance travelled.
        const turnRate = hullTurnRate(structuralCeiling(INTERCEPTOR_ARM_U));
        const lead = Math.PI / turnRate + ARRIVAL_SPOOL_PAD;
        const env: string[] = [];
        for (let p = 0; p <= park; p += targetDistance / 200) {
            const v = arrivalSpeedLimit(
                park - p,
                Number(accelControl.input.value),
                lead
            );
            env.push(`${px(p).toFixed(1)},${py(v).toFixed(1)}`);
        }
        svg.appendChild(
            svgEl("path", {
                d: `M${env.join(" L")}`,
                class: "widget-mark--old",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(px(park * 0.62)),
                    y: String(
                        py(
                            arrivalSpeedLimit(
                                park * 0.38,
                                Number(accelControl.input.value),
                                lead
                            )
                        ) - 8
                    ),
                    "text-anchor": "middle",
                    class: "widget-mark--label-old",
                },
                "arrival envelope"
            )
        );
        svg.appendChild(
            svgEl("line", {
                x1: String(px(sim.flipX)),
                y1: String(Y1),
                x2: String(px(sim.flipX)),
                y2: String(Y0),
                class: "widget-mark--cursor",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(px(sim.flipX)),
                    y: String(Y1 - 4),
                    "text-anchor": "middle",
                    class: "widget-mark--axis",
                },
                "flip"
            )
        );
        svg.appendChild(
            svgEl("line", {
                x1: String(px(park)),
                y1: String(Y1),
                x2: String(px(park)),
                y2: String(Y0),
                class: "widget-mark--gate",
            })
        );
        tracePts = sim.samples.map(
            (s) => `${px(s.x).toFixed(1)},${py(s.v).toFixed(1)}`
        );
        traceEl = svgEl("path", { d: "", class: "widget-mark--now" });
        svg.appendChild(traceEl);
        cursorDot = svgEl("circle", { r: "4", class: "widget-mark--dot-now" });
        svg.appendChild(cursorDot);
        // Resolved stats.
        peakStat.textContent = `${engineMetersPerSec(sim.peakV)}`;
        flipStat.textContent = `${engineMeters(sim.flipX)} out, T+${sim.flipT.toFixed(1)}s`;
        etaStat.textContent = `${sim.duration.toFixed(1)} s`;
        standoffStat.textContent =
            `${engineMeters(sim.standoff)} off the center ` +
            `(${engineMeters(ARRIVAL_STANDOFF)} + the body + this hull)`;
    };

    const PHASE_LABEL: Record<GotoSample["phase"], string> = {
        // The HUD chip only knows ALIGN (engines cold) and BURN; the scope
        // annotates what the leg is doing inside them.
        burn: "AP GOTO - BURN",
        flip: "AP GOTO - ALIGN (flip)",
        brake: "AP GOTO - BURN (brake)",
        settle: "AP GOTO - ALIGN (RCS settle)",
    };
    const renderFrame = (t: number): void => {
        const idx = Math.min(
            sim.samples.length - 1,
            Math.round(t * 60) // samples at the sim's fixed 60 Hz
        );
        const s = sim.samples[idx];
        const sx = lx(s.x);
        const forward = s.phase === "burn";
        // A small side-profile dart, nose toward or away from the target.
        const nose = forward ? 12 : -12;
        ship.setAttribute(
            "d",
            `M${(sx + nose).toFixed(1)} ${LY} L${(sx - nose * 0.7).toFixed(1)} ` +
                `${LY - 5} L${(sx - nose * 0.7).toFixed(1)} ${LY + 5} Z`
        );
        const burning = s.phase === "burn" || s.phase === "brake";
        plume.setAttribute(
            "visibility",
            burning && s.v > 0 ? "visible" : "hidden"
        );
        const tail = -nose * 0.7;
        plume.setAttribute("x1", String(sx + tail));
        plume.setAttribute("x2", String(sx + tail + (forward ? -14 : 14)));
        phaseText.textContent = PHASE_LABEL[s.phase];
        traceEl.setAttribute(
            "d",
            idx > 0 ? `M${tracePts.slice(0, idx + 1).join(" L")}` : ""
        );
        cursorDot.setAttribute("cx", String(px(s.x)));
        cursorDot.setAttribute("cy", String(py(s.v)));
        if (s.phase === "burn") {
            readout.textContent =
                `Burning out at ${engineMetersPerSec(s.v)} - under the envelope, ` +
                "so the flip still recovers all of it.";
        } else if (s.phase === "flip") {
            readout.textContent =
                "On the flip line: engines cold while the hull swings " +
                "retrograde - the envelope already budgeted this coast.";
        } else if (s.phase === "brake") {
            readout.textContent =
                `Braking at 85% authority, riding the envelope down - the ` +
                "floor is the 15 m/s minimum approach.";
        } else {
            readout.textContent =
                "Inside the standoff: main drive cut, RCS eases the last " +
                "stretch to rest - arrivals settle, they do not pulse.";
        }
    };

    const transport = makeTransport(() => sim.duration, renderFrame);
    const onParam = (): void => {
        rebuild();
        transport.seekEnd();
    };
    const distControl = control(
        "Leg distance",
        300,
        3000,
        50,
        1200,
        (v) => engineMeters(v),
        onParam
    );
    const accelControl = control(
        "Drive acceleration",
        2,
        20,
        1,
        8,
        (v) => engineMetersPerSec2(v, 0),
        onParam
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(distControl.row);
    controls.appendChild(accelControl.row);

    const note = el(
        "p",
        "widget__note",
        "Simplified to one dimension: no gravity, one forward drive group " +
            "(so the brake angle is a full 180), a stationary target. The " +
            "hull is the base Interceptor, held by its own structure to " +
            `${structuralCeiling(INTERCEPTOR_ARM_U).toFixed(2)} rad/s^2. The ` +
            "envelope, flip line, 85% brake margin, 15 m/s approach floor, " +
            "standoff and RCS settle are the game's own rules."
    );

    host.appendChild(controls);
    host.appendChild(transport.row);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(note);
    rebuild();
    if (reducedMotion()) transport.seekEnd();
    else transport.play();
}

// ---- lock-sweep -----------------------------------------------------------

// A hands-on radar trainer: hold the RADAR key to sweep, watch the slot
// latch at the tap threshold from your stance, hold the aim through the
// range-scaled dwell, tap to clear in stages. All timing constants are the
// game's own; the trainer is driven entirely by the reader's own hold.
function initLockSweep(host: HTMLElement): void {
    interface Contact {
        name: string;
        dist: number; // world units
        bearing: number; // deg from straight up
    }
    const CONTACTS: Contact[] = [
        { name: "TORPEDO", dist: 300, bearing: -34 },
        { name: "PICKET", dist: 900, bearing: 4 },
        { name: "FREIGHTER", dist: 1800, bearing: 38 },
    ];
    header(
        host,
        "Radar trainer: earn a lock",
        "Hold the RADAR key to sweep: it picks the body under the centre " +
            `of your screen, within about ${RADAR_PICK_HALF_ANGLE_DEG.toFixed(0)} ` +
            "degree of it. Past the " +
            `${RADAR_TAP_SECS}-second tap threshold the slot latches from ` +
            "your stance - lowered writes the white TRAVEL lock, raised " +
            "the red COMBAT lock - then a range-scaled dwell must fill " +
            "while you hold the aim. A release under the threshold is a " +
            "TAP: staged clearing."
    );

    // Scope geometry.
    const CX = 280;
    const CY = 224;
    const R_EDGE = 205;
    const rPx = (dist: number): number => 40 + (dist / 1800) * 160;
    const pos = (c: Contact): [number, number] => {
        const a = (c.bearing * Math.PI) / 180;
        return [CX + rPx(c.dist) * Math.sin(a), CY - rPx(c.dist) * Math.cos(a)];
    };

    const svg = svgEl("svg", {
        viewBox: "0 0 560 244",
        role: "img",
        "aria-label":
            "Radar scope: your ship at the bottom, three contacts at " +
            "different ranges, the narrow pick around the screen centre, a dwell " +
            "ring filling on the candidate, and committed locks drawn as " +
            "a white box or a red diamond.",
    });
    const cone = svgEl("path", { d: "", class: "widget-mark--cone" });
    svg.appendChild(cone);
    const ray = svgEl("line", { class: "widget-mark--ray" });
    svg.appendChild(ray);
    // Ship glyph at the scope origin.
    svg.appendChild(
        svgEl("path", {
            d: `M${CX} ${CY - 8} L${CX - 7} ${CY + 8} L${CX + 7} ${CY + 8} Z`,
            class: "widget-mark--ship",
        })
    );
    interface Blip {
        travelBox: SVGRectElement;
        combatBox: SVGRectElement;
        dwellRing: SVGCircleElement;
    }
    const blips: Blip[] = CONTACTS.map((c) => {
        const [bx, by] = pos(c);
        svg.appendChild(
            svgEl("circle", {
                cx: String(bx),
                cy: String(by),
                r: "4",
                class: "widget-mark--blip",
            })
        );
        const anchor = c.bearing < 0 ? "end" : "start";
        const tx = c.bearing < 0 ? bx - 10 : bx + 10;
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(tx),
                    y: String(by),
                    "text-anchor": anchor,
                    class: "widget-mark--word",
                },
                c.name
            )
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(tx),
                    y: String(by + 13),
                    "text-anchor": anchor,
                    class: "widget-mark--detail",
                },
                `${engineMeters(c.dist)} - dwell ${lockDwellSecs(c.dist).toFixed(2)} s`
            )
        );
        const travelBox = svgEl("rect", {
            x: String(bx - 11),
            y: String(by - 11),
            width: "22",
            height: "22",
            class: "widget-mark--navlock",
            visibility: "hidden",
        });
        svg.appendChild(travelBox);
        const combatBox = svgEl("rect", {
            x: String(bx - 10),
            y: String(by - 10),
            width: "20",
            height: "20",
            transform: `rotate(45 ${bx} ${by})`,
            class: "widget-mark--combatlock",
            visibility: "hidden",
        });
        svg.appendChild(combatBox);
        const dwellRing = svgEl("circle", {
            cx: String(bx),
            cy: String(by),
            r: "15",
            transform: `rotate(-90 ${bx} ${by})`,
            class: "widget-mark--dwell",
            visibility: "hidden",
        });
        svg.appendChild(dwellRing);
        return { travelBox, combatBox, dwellRing };
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    // State.
    let raised = false;
    let aimed = 1;
    let held = false;
    let heldSecs = 0;
    let slot: "travel" | "combat" | null = null;
    let dwellOn: number | null = null;
    let dwellSecs = 0;
    let travelLock: number | null = null;
    let combatLock: number | null = null;
    let raf = 0;
    let last = 0;

    const stats = el("div", "widget__stats");
    const holdStat = stat(stats, "hold");
    const slotStat = stat(stats, "slot");
    const dwellStat = stat(stats, "dwell");
    const readout = el("p", "widget__readout");
    readout.textContent =
        "Pick an aim, set your stance, then press and hold RADAR. " +
        "Release early for a tap - that is the staged CLEAR gesture.";

    const paint = (): void => {
        // The pick and the centre ray follow the aimed contact.
        const c = CONTACTS[aimed];
        const a = (c.bearing * Math.PI) / 180;
        const half = (RADAR_PICK_HALF_ANGLE_DEG * Math.PI) / 180;
        const pt = (ang: number, r: number): string =>
            `${(CX + r * Math.sin(ang)).toFixed(1)} ${(CY - r * Math.cos(ang)).toFixed(1)}`;
        cone.setAttribute(
            "d",
            `M${CX} ${CY} L${pt(a - half, R_EDGE)} ` +
                `A${R_EDGE} ${R_EDGE} 0 0 1 ${pt(a + half, R_EDGE)} Z`
        );
        ray.setAttribute("x1", String(CX));
        ray.setAttribute("y1", String(CY));
        const [rx, ry] = [CX + R_EDGE * Math.sin(a), CY - R_EDGE * Math.cos(a)];
        ray.setAttribute("x2", String(rx));
        ray.setAttribute("y2", String(ry));
        blips.forEach((blip, i) => {
            blip.travelBox.setAttribute(
                "visibility",
                travelLock === i ? "visible" : "hidden"
            );
            blip.combatBox.setAttribute(
                "visibility",
                combatLock === i ? "visible" : "hidden"
            );
            const charging =
                held && slot !== null && dwellOn === i && dwellSecs > 0;
            if (charging) {
                const needed = lockDwellSecs(CONTACTS[i].dist);
                const frac = clamp(dwellSecs / needed, 0, 1);
                const circ = 2 * Math.PI * 15;
                blip.dwellRing.setAttribute("visibility", "visible");
                blip.dwellRing.setAttribute(
                    "stroke-dasharray",
                    `${(frac * circ).toFixed(1)} ${circ.toFixed(1)}`
                );
                blip.dwellRing.setAttribute(
                    "class",
                    `widget-mark--dwell${slot === "combat" ? " is-combat" : ""}`
                );
            } else {
                blip.dwellRing.setAttribute("visibility", "hidden");
            }
        });
        holdStat.textContent = held ? `${heldSecs.toFixed(2)} s` : "--";
        slotStat.textContent =
            slot === null
                ? held
                    ? "tap window"
                    : "--"
                : slot === "combat"
                  ? "COMBAT (red)"
                  : "TRAVEL (white)";
        if (held && slot !== null && dwellOn !== null) {
            const needed = lockDwellSecs(CONTACTS[dwellOn].dist);
            dwellStat.textContent = `${Math.min(dwellSecs, needed).toFixed(2)} / ${needed.toFixed(2)} s`;
        } else {
            dwellStat.textContent = "--";
        }
    };

    const tick = (now: number): void => {
        const dt = Math.min((now - last) / 1000, 0.1);
        last = now;
        heldSecs += dt;
        if (heldSecs >= RADAR_TAP_SECS && slot === null) {
            // The slot latches at the threshold from the stance at that
            // moment (radar.rs:108-114).
            slot = raised ? "combat" : "travel";
            readout.textContent =
                `Slot latched: ${slot === "combat" ? "COMBAT - weapons were raised" : "TRAVEL - weapons were lowered"} ` +
                "at the threshold. Now hold the aim while the dwell fills.";
        }
        if (slot !== null) {
            if (dwellOn !== aimed) {
                // Re-designating restarts the dwell from zero; the committed
                // lock keeps-last underneath (radar.rs:135-138).
                dwellOn = aimed;
                dwellSecs = 0;
            }
            dwellSecs += dt;
            const needed = lockDwellSecs(CONTACTS[aimed].dist);
            const already =
                (slot === "combat" ? combatLock : travelLock) === aimed;
            if (dwellSecs >= needed && !already) {
                if (slot === "combat") combatLock = aimed;
                else travelLock = aimed;
                readout.textContent =
                    `Lock committed: ${CONTACTS[aimed].name} in the ` +
                    `${slot.toUpperCase()} slot after ${needed.toFixed(2)} s. ` +
                    "It sticks - releasing just ends the sweep.";
            }
        } else if (held) {
            readout.textContent = `${heldSecs.toFixed(2)} s held - still inside the ${RADAR_TAP_SECS} s tap window; releasing now would CLEAR, not sweep.`;
        }
        paint();
        if (held) raf = requestAnimationFrame(tick);
    };
    const startHold = (): void => {
        if (held) return;
        held = true;
        heldSecs = 0;
        slot = null;
        dwellOn = null;
        dwellSecs = 0;
        last = performance.now();
        raf = requestAnimationFrame(tick);
    };
    const endHold = (): void => {
        if (!held) return;
        held = false;
        cancelAnimationFrame(raf);
        if (heldSecs < RADAR_TAP_SECS) {
            // A tap: staged clearing (gesture.rs:125-175).
            const step = clearStep(
                raised,
                combatLock !== null,
                travelLock !== null
            );
            if (step === "combat") {
                combatLock = null;
                readout.textContent =
                    "Tap: the COMBAT lock clears first. Tap again with " +
                    "weapons lowered to drop the travel lock too (that also " +
                    "disengages an engaged GOTO).";
            } else if (step === "travel") {
                travelLock = null;
                readout.textContent =
                    "Tap: the TRAVEL lock clears - and clearing the " +
                    "designation disengages an engaged GOTO.";
            } else if (raised && travelLock !== null) {
                readout.textContent =
                    "Tap with weapons RAISED never touches the travel lock " +
                    "- lower them and tap again.";
            } else {
                readout.textContent = "Tap: nothing left to clear.";
            }
        } else if (slot !== null) {
            const locked = slot === "combat" ? combatLock : travelLock;
            if (locked !== aimed) {
                readout.textContent =
                    "Released before the dwell filled - no lock. The dwell " +
                    "is earned by holding steady, not granted by pointing.";
            }
        }
        slot = null;
        dwellOn = null;
        dwellSecs = 0;
        paint();
    };

    // Controls: aim keys, the stance key, the radar key.
    const keys = el("div", "widget__keys");
    const aimBtns = CONTACTS.map((c, i) => {
        const b = el("button", "widget__btn", `AIM: ${c.name}`);
        b.type = "button";
        b.addEventListener("click", () => {
            aimed = i;
            aimBtns.forEach((btn, j) => btn.classList.toggle("is-on", j === i));
            paint();
        });
        keys.appendChild(b);
        return b;
    });
    aimBtns[aimed].classList.add("is-on");
    const stanceBtn = el("button", "widget__btn", "STANCE: LOWERED");
    stanceBtn.type = "button";
    stanceBtn.addEventListener("click", () => {
        raised = !raised;
        stanceBtn.textContent = raised ? "STANCE: RAISED" : "STANCE: LOWERED";
        stanceBtn.classList.toggle("is-hot", raised);
        paint();
    });
    keys.appendChild(stanceBtn);
    const radarBtn = el(
        "button",
        "widget__btn widget__btn--wide",
        "RADAR - HOLD TO SWEEP / TAP TO CLEAR"
    );
    radarBtn.type = "button";
    radarBtn.setAttribute(
        "aria-label",
        "Radar key: press and hold to sweep, release under a quarter " +
            "second to clear"
    );
    radarBtn.addEventListener("pointerdown", (e) => {
        e.preventDefault();
        radarBtn.setPointerCapture(e.pointerId);
        startHold();
    });
    radarBtn.addEventListener("pointerup", endHold);
    radarBtn.addEventListener("pointercancel", endHold);
    radarBtn.addEventListener("keydown", (e) => {
        if ((e.key === " " || e.key === "Enter") && !e.repeat) {
            e.preventDefault();
            startHold();
        }
    });
    radarBtn.addEventListener("keyup", (e) => {
        if (e.key === " " || e.key === "Enter") endHold();
    });
    radarBtn.addEventListener("blur", endHold);
    keys.appendChild(radarBtn);

    const note = el(
        "p",
        "widget__note",
        "Constants are the shipped ones: a pick about one degree round the " +
            "screen centre, 0.25 s tap threshold, dwell 0.6 s point-blank " +
            "stretching to 1.5 s at 20 km, staged clearing. " +
            "Candidate picking is simplified to the aim keys; in game the " +
            "sweep picks the nearest body under the screen centre - the " +
            "first hull the centre ray meets, or a body within the pick - " +
            "and holds a candidate in a circle twice as wide. A lock never times out; in game it also drops " +
            "when the target dies, leaves range, stops being an Enemy or goes " +
            "behind cover, which the trainer leaves out."
    );

    host.appendChild(keys);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(note);
    paint();
}

// ---- allegiance-matrix ----------------------------------------------------

// The whole faction model in one grid: pick any pair of sides and read the
// relation, the marker tint and what combat does with it.
interface AllegianceMatrixWords {
    title: string;
    hostile: string;
    hostiles: string;
}

const CURRENT_MATRIX_WORDS: AllegianceMatrixWords = {
    title: "Allegiance matrix",
    hostile: "ENEMY",
    hostiles: "enemies",
};

// ARCHIVE ONLY: the words the v0.16.0 news page shipped with. No current page
// mounts them.
const RELATION_MATRIX_0160_WORDS: AllegianceMatrixWords = {
    title: "Relation matrix",
    hostile: "HOSTILE",
    hostiles: "hostiles",
};

function initAllegianceMatrix(
    host: HTMLElement,
    words: AllegianceMatrixWords
): void {
    const SIDES: { key: Side; label: string }[] = [
        { key: "player", label: "PLAYER" },
        { key: "enemy", label: "ENEMY" },
        { key: "neutral", label: "NEUTRAL" },
        { key: "none", label: "UNMARKED" },
    ];
    header(
        host,
        words.title,
        `Any two things resolve to one of three relations: OWN, ${words.hostile} ` +
            "or NEUTRAL. Only the combatant sides relate strongly - " +
            "anything Neutral or unmarked (asteroids, debris, salvage) " +
            "resolves NEUTRAL, even against itself. Pick a pair."
    );

    const matrix = el("div", "widget__matrix");
    matrix.appendChild(el("span", "widget__mhead", ""));
    for (const s of SIDES)
        matrix.appendChild(el("span", "widget__mhead", s.label));
    const readout = el("p", "widget__readout");
    let selected: [number, number] = [0, 1];
    const cells: HTMLButtonElement[][] = [];
    SIDES.forEach((rowSide, r) => {
        matrix.appendChild(el("span", "widget__mhead", rowSide.label));
        const row: HTMLButtonElement[] = [];
        SIDES.forEach((colSide, c) => {
            const rel = hostility(rowSide.key, colSide.key);
            const cell = el("button", `widget__mcell is-${rel}`);
            cell.type = "button";
            cell.textContent =
                rel === "hostile" ? words.hostile : rel.toUpperCase();
            cell.addEventListener("click", () => {
                selected = [r, c];
                update();
            });
            matrix.appendChild(cell);
            row.push(cell);
        });
        cells.push(row);
    });

    const update = (): void => {
        const [r, c] = selected;
        cells.forEach((row, ri) =>
            row.forEach((cell, ci) =>
                cell.classList.toggle("is-sel", ri === r && ci === c)
            )
        );
        const a = SIDES[r];
        const b = SIDES[c];
        const rel = hostility(a.key, b.key);
        if (rel === "own") {
            readout.textContent =
                `${a.label} vs ${b.label}: OWN - the same combatant side. ` +
                "Your projectiles copy your side at launch and keep it even " +
                "if you die, so your own torpedo never reads as a target " +
                "and never tempts your point defense.";
        } else if (rel === "hostile") {
            readout.textContent =
                `${a.label} vs ${b.label}: ${words.hostile} - valid targets for each ` +
                "other. This is what AI acquisition hunts, what raises an " +
                "enemy's weapons, and what the HUD paints threat-red.";
        } else {
            readout.textContent =
                `${a.label} vs ${b.label}: NEUTRAL - out of the fight. ` +
                "Neutral never relates strongly, not even to another " +
                "neutral; the AI ignores it and the HUD marks it steel-grey " +
                "until a scenario re-aligns it mid-flight.";
        }
    };
    update();

    const note = el(
        "p",
        "widget__note",
        "The marker triangle over a ship wears the relation palette: ally " +
            "green for your side (AI wingmen included), threat red for " +
            `${words.hostiles}, light steel for neutral or unmarked. The viewfinder ` +
            "caption carries the same relation as text."
    );

    host.appendChild(matrix);
    host.appendChild(readout);
    host.appendChild(note);
}

// ---- hud-context ----------------------------------------------------------

// The contextual HUD as a switchboard: flip the situation keys and watch
// which elements are up. The rules are the hudElements model above, lifted
// from the nova_hud drivers.
function initHudContext(host: HTMLElement): void {
    header(
        host,
        "HUD switchboard: what shows when",
        "The HUD is contextual: elements surface while their situation is " +
            "live and settle back when it passes. Flip the situation keys " +
            "- the board shows every element with the state it would be " +
            "in. Grave/tilde toggles the whole display; Cinematic clears " +
            "every tier."
    );

    const state: HudSituationsModel = {
        autopilot: false,
        combatLock: false,
        travelLock: false,
        weaponsRaised: false,
        lowAmmo: false,
        reloading: false,
        cinematic: false,
    };
    const KEYS: { key: keyof HudSituationsModel; label: string }[] = [
        { key: "autopilot", label: "AUTOPILOT ENGAGED" },
        { key: "combatLock", label: "COMBAT LOCK" },
        { key: "travelLock", label: "TRAVEL LOCK" },
        { key: "weaponsRaised", label: "WEAPONS RAISED" },
        { key: "lowAmmo", label: "LOW AMMO" },
        { key: "reloading", label: "RELOADING" },
        { key: "cinematic", label: "CINEMATIC" },
    ];
    const keysRow = el("div", "widget__keys");
    const board = el("div", "widget__stack widget__stack--board");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const elements = hudElements(state);
        board.replaceChildren();
        for (const item of elements) {
            const cell = el("div", "widget__cell widget__cell--board");
            cell.classList.add(item.on ? "is-live" : "is-off");
            cell.appendChild(el("b", undefined, item.name));
            cell.appendChild(
                el(
                    "span",
                    "widget__kind",
                    `${item.kind.toUpperCase()} - ${item.on ? "ON" : "OFF"}`
                )
            );
            cell.appendChild(document.createTextNode(item.detail));
            board.appendChild(cell);
        }
        const upCount = elements.filter((i) => i.on).length;
        if (state.cinematic) {
            readout.textContent =
                "Cinematic: a clean screen for captures and quiet flying - " +
                "every tier clears, Instrument, Chrome and Status alike.";
        } else if (upCount <= 6) {
            readout.textContent =
                "Idle cruise: the sphere, your speed, the dock's few live " +
                "verbs, the always-on markers - a quiet screen without you " +
                "managing it.";
        } else {
            readout.textContent = `${upCount} of ${elements.length} elements up - each arrived with its situation and will settle back when it passes.`;
        }
    };
    for (const { key, label } of KEYS) {
        const btn = el("button", "widget__btn", label);
        btn.type = "button";
        btn.setAttribute("aria-pressed", "false");
        btn.addEventListener("click", () => {
            state[key] = !state[key];
            btn.classList.toggle("is-on", state[key]);
            btn.setAttribute("aria-pressed", String(state[key]));
            update();
        });
        keysRow.appendChild(btn);
    }

    const note = el(
        "p",
        "widget__note",
        "Weapons are hot while raised or while a combat lock is held, so " +
            "a lock on the board also counts as hot. " +
            "Firing, RCS (a violet sphere palette that wins over cyan) and the " +
            "in-well gravity sphere are extra states the board folds away; " +
            "the objective and comms stacks arrive event-driven with their " +
            "own dwells. Only the ammo layer uses the central context gate " +
            "- the rest drive their own anchors."
    );

    host.appendChild(keysRow);
    host.appendChild(board);
    host.appendChild(readout);
    host.appendChild(note);
    update();
}

// ---- ammo-rhythm ----------------------------------------------------------

interface AmmoWeapon extends AmmoRule {
    name: string;
    unit: string;
    short: string;
}

const AMMO_WEAPONS: AmmoWeapon[] = [
    {
        name: "PDC turret",
        unit: "rounds",
        short: "rd",
        capacity: PDC_CAPACITY,
        rate: PDC_FIRE_RATE,
        delay: PDC_RELOAD_DELAY,
        amount: PDC_RELOAD_AMOUNT,
    },
    {
        name: "torpedo bay",
        unit: "torpedoes",
        short: "tp",
        capacity: BAY_CAPACITY,
        rate: BAY_FIRE_RATE,
        delay: BAY_RELOAD_DELAY,
        amount: BAY_RELOAD_AMOUNT,
    },
];

// A magazine as a RATE LIMIT rather than a budget: hold a trigger pattern
// against the reload rule and watch the level. The point the plot makes that
// prose cannot is that a batch arrives only after a whole quiet interval,
// so a pause one tick short of the delay returns nothing. The plot
// assumes cargo has enough matching reserve for full batches and does
// not model it: crates/nova_ship/src/sections/ammo.rs `batch_rounds` caps a
// batch at that reserve, and an empty reserve stops the reload.
function initAmmoRhythm(host: HTMLElement): void {
    header(
        host,
        "Trigger discipline: what a magazine is worth",
        "While cargo has matching ammunition, a weapon is never left " +
            "with nothing - it refills. What it imposes is a RHYTHM: a " +
            "batch only lands after a whole quiet interval, and every shot " +
            "that lands restarts that interval. Set a burst and a pause and " +
            "read what the weapon holds, assuming that reserve never runs " +
            "short."
    );

    const X0 = 46;
    const X1 = 546;
    const Y0 = 176;
    const Y1 = 14;

    const svg = svgEl("svg", {
        viewBox: "0 0 560 200",
        role: "img",
        "aria-label":
            "Ammunition remaining over time under a repeating burst and " +
            "pause, against the weapon's capacity and its sustained rate.",
    });
    const bands = svgEl("g", {});
    svg.appendChild(bands);
    for (const frac of [0, 0.5, 1]) {
        const y = Y0 - frac * (Y0 - Y1);
        svg.appendChild(
            svgEl("line", {
                x1: String(X0),
                y1: String(y),
                x2: String(X1),
                y2: String(y),
                class: "widget-mark--grid",
            })
        );
    }
    const capLabel = svgEl(
        "text",
        {
            x: String(X0 - 6),
            y: String(Y1 + 3),
            "text-anchor": "end",
            class: "widget-mark--axis",
        },
        ""
    );
    svg.appendChild(capLabel);
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(X0 - 6),
                y: String(Y0 + 3),
                "text-anchor": "end",
                class: "widget-mark--axis",
            },
            "0"
        )
    );
    // The dry line is the fault threshold, so it wears the gate colour and
    // ships with a label rather than relying on the red alone. Bottom LEFT:
    // every trace opens at capacity, so that corner is the one the curve is
    // guaranteed to be nowhere near.
    const dryLabel = svgEl(
        "text",
        {
            x: String(X0 + 4),
            y: String(Y0 - 6),
            "text-anchor": "start",
            class: "widget-mark--label-gate",
        },
        ""
    );
    svg.appendChild(dryLabel);
    const level = svgEl("path", { d: "", class: "widget-mark--now" });
    svg.appendChild(level);
    const spanLabel = svgEl(
        "text",
        {
            x: String(X1),
            y: String(Y0 + 16),
            "text-anchor": "end",
            class: "widget-mark--axis",
        },
        ""
    );
    svg.appendChild(spanLabel);
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    const stats = el("div", "widget__stats");
    const sustainedStat = stat(stats, "sustained");
    const emptyStat = stat(stats, "held trigger empties in");
    const refillStat = stat(stats, "quiet from empty to full");
    const floorStat = stat(stats, "this pattern settles at");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const w = AMMO_WEAPONS[Number(weaponControl.input.value)];
        const burst = Number(burstControl.input.value);
        const quiet = Number(quietControl.input.value);
        const span = clamp(3 * (burst + quiet), 24, 96);
        const trace = ammoTrace(w, burst, quiet, span, span / 900);

        const x = (t: number): number => X0 + (t / span) * (X1 - X0);
        const y = (r: number): number => Y0 - (r / w.capacity) * (Y0 - Y1);
        level.setAttribute(
            "d",
            `M${trace
                .map((s) => `${x(s.t).toFixed(1)},${y(s.rounds).toFixed(1)}`)
                .join(" L")}`
        );
        // One shaded block per firing stretch, so the burst reads off the
        // glass without a legend.
        bands.replaceChildren();
        const cycle = burst + quiet;
        if (cycle > 0 && burst > 0)
            for (let start = 0; start < span; start += cycle)
                bands.appendChild(
                    svgEl("rect", {
                        x: String(x(start)),
                        y: String(Y1),
                        width: String(
                            x(Math.min(start + burst, span)) - x(start)
                        ),
                        height: String(Y0 - Y1),
                        class: "widget-mark--band",
                    })
                );
        capLabel.textContent = `${w.capacity}`;
        spanLabel.textContent = `${span.toFixed(0)} s`;

        const tail = trace.filter((s) => s.t >= span - Math.max(cycle, 1e-6));
        const floor = Math.min(...tail.map((s) => s.rounds));
        const ranDry = trace.some((s) => s.firing && s.rounds <= 0.001);
        dryLabel.textContent = ranDry ? "ran dry" : "";
        sustainedStat.textContent = `${sustainedRate(w).toFixed(2)} ${w.unit}/s`;
        emptyStat.textContent = `${(w.capacity / w.rate).toFixed(2)} s`;
        refillStat.textContent = `${refillSecs(w).toFixed(0)} s`;
        floorStat.textContent = `${floor.toFixed(0)} ${w.short}`;

        const batches = Math.floor(quiet / w.delay);
        readout.classList.remove("is-fault", "is-warn");
        if (batches === 0) {
            readout.classList.add("is-fault");
            readout.textContent =
                `A ${quiet.toFixed(2)}-second pause returns NOTHING. The ` +
                `batch is worth ${w.amount} ${w.unit} or nothing at all, ` +
                `and it needs the full ${w.delay.toFixed(0)} quiet seconds ` +
                "to land - a pause a tick short of that is the same as no " +
                "pause. This pattern is spending a magazine it is not " +
                "refilling.";
            return;
        }
        const spent = Math.min(w.rate * burst, w.capacity);
        const back = batches * w.amount;
        if (back >= spent) {
            readout.textContent =
                `${quiet.toFixed(2)} quiet seconds buy ${batches} batch` +
                `${batches === 1 ? "" : "es"} - ${back} ${w.unit} against ` +
                `the ${spent.toFixed(0)} the burst spends. The weapon holds ` +
                "this pattern while cargo has a matching reserve; the " +
                "magazine is never the thing you run out of.";
        } else {
            readout.classList.add("is-warn");
            readout.textContent =
                `The burst spends ${spent.toFixed(0)} ${w.unit} and the ` +
                `pause returns ${back}, so this pattern loses ` +
                `${(spent - back).toFixed(0)} a cycle. It works until the ` +
                `weapon reaches its floor, and from there you are firing at ` +
                `the refill rate whatever the trigger is doing.`;
        }
    };

    const weaponControl = control(
        "Weapon",
        0,
        AMMO_WEAPONS.length - 1,
        1,
        0,
        (v) => AMMO_WEAPONS[v].name,
        update
    );
    const burstControl = control(
        "Burst",
        0.25,
        10,
        0.25,
        3,
        (v) => `${v.toFixed(2)} s`,
        update
    );
    const quietControl = control(
        "Pause",
        0,
        20,
        0.25,
        3,
        (v) => `${v.toFixed(2)} s`,
        update
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(weaponControl.row);
    controls.appendChild(burstControl.row);
    controls.appendChild(quietControl.row);

    const note = el(
        "p",
        "widget__note",
        "Sustained is the rate a weapon holds, while cargo has a " +
            "matching reserve, by firing each batch the moment it lands. " +
            "An EMPTY trigger pull does not restart " +
            "the interval, so a dry weapon reloads while you are still " +
            "holding the trigger down - the shaded stretches keep running " +
            "the clock once the level hits zero."
    );

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(note);
    update();
}

// ---- turret-arc -----------------------------------------------------------

// What one mount can and cannot bear on. Traverse is unbounded, so the whole
// blind volume is the cap under the keel - and the reader can see that it is
// the ship's own hull in the way, not an authored arc.
function initTurretArc(host: HTMLElement): void {
    header(
        host,
        "Where a mount can bear",
        `A turret swings all the way round, but its barrel stops ` +
            `${Math.abs(TURRET_DEPRESSION_DEG)} degrees below level - it ` +
            "cannot depress back through its own ship. Put a target " +
            "somewhere and see whether this mount is one of the ones that " +
            "answers."
    );

    const CX = 280;
    const CY = 152;
    const R = 126;
    const rad = (deg: number): number => (deg * Math.PI) / 180;
    const pt = (deg: number, r: number): [number, number] => [
        CX + r * Math.cos(rad(deg)),
        CY - r * Math.sin(rad(deg)),
    ];
    // Screen y runs down, so an increasing elevation sweeps counter-clockwise
    // on the glass: sweep-flag 0.
    const sector = (a0: number, a1: number, r: number): string => {
        const [x0, y0] = pt(a0, r);
        const [x1, y1] = pt(a1, r);
        const large = Math.abs(a1 - a0) > 180 ? 1 : 0;
        return `M${CX} ${CY} L${x0.toFixed(1)} ${y0.toFixed(1)} A${r} ${r} 0 ${large} 0 ${x1.toFixed(1)} ${y1.toFixed(1)} Z`;
    };

    const svg = svgEl("svg", {
        viewBox: "0 0 560 300",
        role: "img",
        "aria-label":
            "A turret seen from the side: the elevation band it covers " +
            "sweeps from ten degrees below level up over the top and down " +
            "the far side, and the remaining cone under the mount is blind " +
            "because the ship's own hull is there.",
    });
    // Covered first, blind over it, so the wedge edge reads as a cut.
    svg.appendChild(
        svgEl("path", {
            d: sector(TURRET_DEPRESSION_DEG, 180 - TURRET_DEPRESSION_DEG, R),
            class: "widget-mark--cone",
        })
    );
    svg.appendChild(
        svgEl("path", {
            d: sector(
                180 - TURRET_DEPRESSION_DEG,
                360 + TURRET_DEPRESSION_DEG,
                R
            ),
            class: "widget-mark--band",
        })
    );
    for (const side of [1, -1]) {
        const [fx, fy] = pt(
            side > 0 ? TURRET_DEPRESSION_DEG : 180 - TURRET_DEPRESSION_DEG,
            R
        );
        svg.appendChild(
            svgEl("line", {
                x1: String(CX),
                y1: String(CY),
                x2: fx.toFixed(1),
                y2: fy.toFixed(1),
                class: "widget-mark--gate",
            })
        );
    }
    // The hull the mount is bolted to, filling the wedge it cannot shoot into.
    svg.appendChild(
        svgEl("rect", {
            x: String(CX - 96),
            y: String(CY + 6),
            width: "192",
            height: "34",
            rx: "3",
            class: "widget-mark--shadow-stroke",
        })
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(CX),
                y: String(CY + 27),
                "text-anchor": "middle",
                class: "widget-mark--word",
            },
            "OWN HULL"
        )
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(CX),
                y: String(CY + 68),
                "text-anchor": "middle",
                class: "widget-mark--label-gate",
            },
            "blind - no mount covers this"
        )
    );
    for (const [deg, label] of [
        [TURRET_ELEVATION_DEG, "+90 straight up"],
        [0, "0 level"],
    ] as [number, string][]) {
        const [lx, ly] = pt(deg, R + 8);
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(deg === 0 ? lx + 4 : lx),
                    y: String(deg === 0 ? ly + 3 : ly - 4),
                    "text-anchor": deg === 0 ? "start" : "middle",
                    class: "widget-mark--axis",
                },
                label
            )
        );
    }
    // Named off the PORT end of the floor and pushed into the left margin: the
    // starboard end of the same line runs straight through the hull block, and
    // two red words over that block is exactly where the reader stops reading.
    const floorLabel = pt(180 - TURRET_DEPRESSION_DEG, R + 10);
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(floorLabel[0].toFixed(1)),
                y: String((floorLabel[1] + 14).toFixed(1)),
                "text-anchor": "end",
                class: "widget-mark--label-gate",
            },
            `${TURRET_DEPRESSION_DEG} depression floor`
        )
    );
    const ray = svgEl("line", {
        x1: String(CX),
        y1: String(CY),
        class: "widget-mark--now",
    });
    svg.appendChild(ray);
    const blip = svgEl("circle", { r: "5", class: "widget-mark--blip" });
    svg.appendChild(blip);
    svg.appendChild(
        svgEl("circle", {
            cx: String(CX),
            cy: String(CY),
            r: "6",
            class: "widget-mark--ship",
        })
    );
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    const stats = el("div", "widget__stats");
    const bearsStat = stat(stats, "this mount");
    const slewStat = stat(stats, "swing takes");
    const skyStat = stat(stats, "one mount covers");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const elevation = Number(elevControl.input.value);
        const traverse = Number(traverseControl.input.value);
        const bears = turretBears(elevation);
        // Traverse is drawn as foreshortening: a target swung round behind
        // the mount reads as one closer to the scope centre, which keeps the
        // single elevation plane honest about what decides the bearing.
        const reach = R * (0.34 + 0.66 * Math.cos(rad(traverse / 2)));
        const [tx, ty] = pt(elevation, reach);
        ray.setAttribute("x2", tx.toFixed(1));
        ray.setAttribute("y2", ty.toFixed(1));
        ray.setAttribute(
            "class",
            bears ? "widget-mark--now" : "widget-mark--det"
        );
        blip.setAttribute("cx", tx.toFixed(1));
        blip.setAttribute("cy", ty.toFixed(1));

        const slew = turretSlewSecs(traverse, elevation);
        bearsStat.textContent = bears ? "bears" : "cannot bear";
        slewStat.textContent = `${slew.toFixed(2)} s`;
        skyStat.textContent = `${(turretSkyFraction() * 100).toFixed(1)}% of the sky`;

        readout.classList.remove("is-fault", "is-warn");
        if (!bears) {
            readout.classList.add("is-fault");
            readout.textContent =
                `${elevation} degrees is under the depression floor, so this ` +
                "mount holds and contributes nothing - however far round it " +
                "swings, the barrel would be pointing back through the hull. " +
                "The mounts on the other side of the ship take this one; " +
                "that is why a torpedo run under the keel meets less fire " +
                "than one across the beam.";
            return;
        }
        readout.textContent =
            `The mount can put its barrel there, and takes ${slew.toFixed(2)} ` +
            "seconds to do it. Locked and Flight Computer fire wait for " +
            "alignment. Unlocked manual fire follows the actual barrel " +
            "as it turns.";
    };

    const elevControl = control(
        "Target elevation",
        -90,
        90,
        1,
        24,
        (v) => `${v} deg`,
        update
    );
    const traverseControl = control(
        "Traverse to swing",
        0,
        180,
        5,
        60,
        (v) => `${v} deg`,
        update
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(elevControl.row);
    controls.appendChild(traverseControl.row);

    const note = el(
        "p",
        "widget__note",
        `Both hinges turn at ${TURRET_SLEW_DEG_S} deg/s at the same time, so ` +
            "a swing costs the larger of the two angles rather than their " +
            "sum; the timings above assume the barrel starts level and on " +
            `the old bearing. Reach is ${meters(PDC_REACH)} - muzzle speed times ` +
            "how long a round lives, not an authored range."
    );

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(note);
    update();
}

// ---- torpedo-run ----------------------------------------------------------

interface TorpedoType {
    name: string;
    weaveAngle: number;
    cruise: number; // authored cap, meters per second
    lineSpeed: number; // measured speed along the direct line, m/s
    runSecs: number; // measured time over the 3 km run-in
    rounds: number; // rounds one stock PDC spends to stop it
    killedAt: number; // where that PDC finally kills it, meters out
    lane: number;
}

// The run-in the harness measured: 3 km, one stock PDC. Every number in the
// table is the module header of
// crates/nova_authoring/src/base_content/sections/torpedo_bay.rs - a
// measurement, not a derivation, so nothing here is interpolated. That table
// is still quoted in world units, so each figure below is its number stated
// in meters (300 u = 3 000 m, 35 u/s = 350 m/s, and so on).
const TORPEDO_RUN_IN = 3000;
const TORPEDO_TYPES: TorpedoType[] = [
    {
        name: "LANCE",
        weaveAngle: 0,
        cruise: LANCE_TORPEDO_CRUISE,
        lineSpeed: 306,
        runSecs: 9.32,
        rounds: ROUNDS_PER_LANCE_TORPEDO,
        killedAt: 1140,
        lane: 86,
    },
    {
        name: "SERPENT",
        weaveAngle: SERPENT_WEAVE_ANGLE,
        cruise: SERPENT_CRUISE,
        lineSpeed: 289,
        runSecs: 9.85,
        rounds: ROUNDS_PER_SERPENT,
        killedAt: 400,
        lane: 178,
    },
];

// Both torpedoes race one run-in under one clock, because the whole trade is
// a comparison: the Lance arrives first, the Serpent survives longer.
function initTorpedoRun(host: HTMLElement): void {
    header(
        host,
        "The run-in: Lance against Serpent",
        "Same warhead, same rack, same blast - the only difference is how " +
            "they cross the last three kilometres. Press PLAY and watch " +
            "both go in. Arm the defender and watch where each one dies."
    );

    const X0 = 48;
    const X1 = 512;
    const dx = (d: number): number => X1 - (d / TORPEDO_RUN_IN) * (X1 - X0);
    // The one measured amplitude: at the shipped 0.44 rad and 1.4 rad/s the
    // torpedo swings 111 m off the direct line (the harness measured 11.1 u).
    // The drawn swing scales off that anchor with sin(angle), never off a
    // number nobody measured.
    const MEASURED_SWING = 111;
    const pxPerMeter = (X1 - X0) / TORPEDO_RUN_IN;
    const swingPx = (angle: number): number =>
        (MEASURED_SWING * pxPerMeter * Math.sin(angle)) /
        Math.sin(SERPENT_WEAVE_ANGLE);

    const svg = svgEl("svg", {
        viewBox: "0 0 560 236",
        role: "img",
        "aria-label":
            "Two torpedo run-ins over three kilometres: a Lance flying " +
            "the bare intercept and a Serpent corkscrewing off it, the " +
            "corkscrew tapering to nothing in the terminal band, with the " +
            "point where one point-defense mount kills each of them.",
    });
    // The band where the weave tapers out, drawn once behind both lanes.
    svg.appendChild(
        svgEl("rect", {
            x: String(dx(TORPEDO_BLAST_RADIUS * WEAVE_FULL_RADII)),
            y: "40",
            width: String(
                dx(TORPEDO_BLAST_RADIUS * WEAVE_ZERO_RADII) -
                    dx(TORPEDO_BLAST_RADIUS * WEAVE_FULL_RADII)
            ),
            height: "168",
            class: "widget-mark--band",
        })
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(dx(TORPEDO_BLAST_RADIUS * WEAVE_FULL_RADII) + 4),
                y: "34",
                class: "widget-mark--axis",
            },
            "weave tapers out"
        )
    );
    svg.appendChild(
        svgEl("rect", {
            x: String(X1),
            y: "70",
            width: "26",
            height: "124",
            rx: "3",
            class: "widget-mark--shadow-stroke",
        })
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(X1 + 13),
                y: "210",
                "text-anchor": "middle",
                class: "widget-mark--axis",
            },
            "target"
        )
    );
    for (const d of [3000, 2000, 1000, 0])
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(dx(d)),
                    y: "228",
                    "text-anchor": "middle",
                    class: "widget-mark--axis",
                },
                d === TORPEDO_RUN_IN ? `${meters(d)} out` : numText(d / 1000, 1)
            )
        );

    interface Lane {
        path: SVGPathElement;
        dart: SVGPathElement;
        kill: SVGCircleElement;
        killLabel: SVGTextElement;
        state: SVGTextElement;
    }
    const lanes: Lane[] = TORPEDO_TYPES.map((type) => {
        svg.appendChild(
            svgEl("line", {
                x1: String(X0),
                y1: String(type.lane),
                x2: String(X1),
                y2: String(type.lane),
                class: "widget-mark--ray",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(X0),
                    y: String(type.lane - 38),
                    class: "widget-mark--word",
                },
                type.name
            )
        );
        // Clear of the weave: the corkscrew reaches its full amplitude at the
        // launch end, which is exactly where these labels sit.
        const detail = svgEl(
            "text",
            {
                x: String(X0),
                y: String(type.lane - 26),
                class: "widget-mark--detail",
            },
            `${metersPerSec(type.cruise)} cap, weave ${type.weaveAngle.toFixed(2)} rad`
        );
        svg.appendChild(detail);
        const path = svgEl("path", { d: "", class: "widget-mark--now" });
        svg.appendChild(path);
        const kill = svgEl("circle", {
            cx: String(dx(type.killedAt)),
            cy: String(type.lane),
            r: "7",
            class: "widget-mark--impact",
            visibility: "hidden",
        });
        svg.appendChild(kill);
        const killLabel = svgEl(
            "text",
            {
                x: String(dx(type.killedAt)),
                y: String(type.lane + 22),
                "text-anchor": "middle",
                class: "widget-mark--label-gate",
                visibility: "hidden",
            },
            `killed ${meters(type.killedAt)} out`
        );
        svg.appendChild(killLabel);
        const dart = svgEl("path", { d: "", class: "widget-mark--dart" });
        svg.appendChild(dart);
        // Rides the torpedo rather than the lane end, so STOPPED names the
        // place it actually died instead of the target it never reached.
        const state = svgEl(
            "text",
            {
                x: String(X1),
                y: String(type.lane),
                "text-anchor": "middle",
                class: "widget-mark--word",
            },
            ""
        );
        svg.appendChild(state);
        return { path, dart, kill, killLabel, state };
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    const stats = el("div", "widget__stats");
    const arrivalStat = stat(stats, "arrives");
    const runnerStat = stat(stats, `closes on a ${RUNNER_SPEED} m/s runner`);
    const costStat = stat(stats, "rounds one PDC spends");
    const readout = el("p", "widget__readout");

    let defended = false;
    // Position on the direct line at scope time `t`, and the lateral offset
    // the corkscrew has put on it there. The run is anchored on the arrival
    // time measured for THIS run-in, not on the cruise cap or on the speed
    // along the line: those are separate measurements of separate questions,
    // and dividing one by the other lands the torpedo somewhere the harness
    // never put it. `lineSpeed` is only ever read for the runner stat, which
    // is the question it was measured to answer.
    const distanceAt = (type: TorpedoType, t: number): number =>
        Math.max(0, TORPEDO_RUN_IN * (1 - t / type.runSecs));
    const offsetAt = (type: TorpedoType, t: number): number =>
        swingPx(type.weaveAngle) *
        Math.sin(SERPENT_WEAVE_RATE * t) *
        weaveFade(distanceAt(type, t), TORPEDO_BLAST_RADIUS);

    const duration = (): number =>
        Math.max(...TORPEDO_TYPES.map((t) => t.runSecs));

    const render = (t: number): void => {
        TORPEDO_TYPES.forEach((type, index) => {
            const lane = lanes[index];
            const dead = defended && distanceAt(type, t) <= type.killedAt;
            const stopT = dead
                ? type.runSecs * (1 - type.killedAt / TORPEDO_RUN_IN)
                : t;
            const points: string[] = [];
            for (let s = 0; s <= stopT; s += 0.04)
                points.push(
                    `${dx(distanceAt(type, s)).toFixed(1)},${(type.lane + offsetAt(type, s)).toFixed(1)}`
                );
            points.push(
                `${dx(distanceAt(type, stopT)).toFixed(1)},${(type.lane + offsetAt(type, stopT)).toFixed(1)}`
            );
            lane.path.setAttribute("d", `M${points.join(" L")}`);
            const hx = dx(distanceAt(type, stopT));
            const hy = type.lane + offsetAt(type, stopT);
            lane.dart.setAttribute(
                "d",
                dead
                    ? ""
                    : `M${(hx + 7).toFixed(1)} ${hy.toFixed(1)} L${(hx - 5).toFixed(1)} ${(hy - 4).toFixed(1)} L${(hx - 5).toFixed(1)} ${(hy + 4).toFixed(1)} Z`
            );
            lane.kill.setAttribute("visibility", dead ? "visible" : "hidden");
            lane.killLabel.setAttribute(
                "visibility",
                defended ? "visible" : "hidden"
            );
            lane.state.textContent = dead
                ? "STOPPED"
                : distanceAt(type, t) <= 0
                  ? "HIT"
                  : "";
            // Centred on the torpedo but held clear of the frame edges, so a
            // word never runs out of the viewBox at either end of the run.
            lane.state.setAttribute("x", String(clamp(hx, X0 + 34, X1 - 20)));
            lane.state.setAttribute("y", String((hy - 14).toFixed(1)));
        });
    };

    const transport = makeTransport(duration, render);

    const setDefended = (on: boolean): void => {
        defended = on;
        defenderKey.classList.toggle("is-on", on);
        defenderKey.setAttribute("aria-pressed", String(on));
        arrivalStat.textContent = TORPEDO_TYPES.map(
            (t) => `${t.name.toLowerCase()} ${t.runSecs.toFixed(2)} s`
        ).join(", ");
        runnerStat.textContent = TORPEDO_TYPES.map(
            (t) => `${metersPerSec(t.lineSpeed - RUNNER_SPEED)}`
        ).join(" / ");
        costStat.textContent = on
            ? TORPEDO_TYPES.map((t) => `${t.rounds}`).join(" / ")
            : "not defended";
        readout.classList.toggle("is-warn", on);
        readout.textContent = on
            ? "One stock PDC stops both, and that is the whole point: it " +
              `spends ${TORPEDO_TYPES[0].rounds} rounds on the Lance and ` +
              `kills it ${meters(TORPEDO_TYPES[0].killedAt)} out, then spends ` +
              `${TORPEDO_TYPES[1].rounds} on the Serpent and only catches ` +
              `it ${meters(TORPEDO_TYPES[1].killedAt)} out - on its own doorstep. ` +
              "Saturation is what beats point defense; one torpedo at a " +
              "time never does."
            : "Nothing shooting back, and the Lance simply wins: it holds " +
              `the faster cap and arrives ${(TORPEDO_TYPES[1].runSecs - TORPEDO_TYPES[0].runSecs).toFixed(2)} ` +
              "seconds sooner over the same 3 km. That is what the weave " +
              "costs, and it is why the type you load depends entirely on " +
              "whether the target can answer.";
        transport.seekEnd();
    };
    const defenderKey = el(
        "button",
        "widget__btn widget__btn--wide",
        "ONE STOCK PDC"
    );
    defenderKey.type = "button";
    defenderKey.addEventListener("click", () => setDefended(!defended));
    const keys = el("div", "widget__keys");
    keys.appendChild(defenderKey);

    const note = el(
        "p",
        "widget__note",
        "Arrival times, kill ranges and round counts are the harness " +
            "measurement over this exact 3 km run-in against one stock " +
            "mount - not a formula run on the cruise caps. The drawn " +
            "corkscrew is scaled from the one swing the harness measured: " +
            `${meters(MEASURED_SWING)} off the direct line at the shipped ` +
            `${SERPENT_WEAVE_ANGLE} rad and ${SERPENT_WEAVE_RATE} rad/s.`
    );

    host.appendChild(keys);
    host.appendChild(plot);
    host.appendChild(transport.row);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(note);
    setDefended(false);
}

// ---- thruster-mass --------------------------------------------------------

// Thrust is authored per drive. A section weighs its own box times its
// density (`BaseSectionConfig::mass`), 1 for every part here, so the same drives move different hulls
// at different rates. The model counts structure only: the skin plates
// every base hull carries are heavier still (see bomMass), so each curve is an
// upper bound on what the clad ship does.
// The tug flies three basic thrusters and the interceptor five, in
// assets/base/ships/base.nova, so the heavier hull out-accelerates
// the lighter one by drive count alone. The training picket carries two
// basic thrusters on a light-plate frame.
interface DriveRig {
    name: string;
    detail: string;
    bom: SectionCount[];
    drives: number;
}
const DRIVE_RIGS: DriveRig[] = [
    {
        name: "picket",
        detail: "training_picket, 21 sections",
        bom: [
            { proto: LIGHT_HULL, count: 16 },
            { proto: CONTROLLER_CELL, count: 1 },
            { proto: BASIC_DRIVE, count: 2 },
            { proto: PDC_MOUNT, count: 1 },
            { proto: DOCK_PORT, count: 1 },
        ],
        drives: 2,
    },
    {
        name: "tug",
        detail: "mining_tug, 28 sections",
        bom: [
            { proto: HULL_CELL, count: 19 },
            { proto: TRUSS_HULL, count: 2 },
            { proto: CONTROLLER_CELL, count: 1 },
            { proto: MINING_BEAM, count: 1 },
            { proto: CARGO_INTAKE, count: 1 },
            { proto: BASIC_DRIVE, count: 3 },
            { proto: DOCK_PORT, count: 1 },
        ],
        drives: 3,
    },
    {
        name: "interceptor",
        detail: "interceptor, 38 sections",
        bom: [
            { proto: HULL_CELL, count: 28 },
            { proto: CONTROLLER_CELL, count: 1 },
            { proto: PDC_MOUNT, count: 2 },
            { proto: CARGO_INTAKE, count: 1 },
            { proto: BASIC_DRIVE, count: 5 },
            { proto: DOCK_PORT, count: 1 },
        ],
        drives: 5,
    },
];

function initThrusterMass(host: HTMLElement): void {
    header(
        host,
        "What the drive has to move",
        "Every drive here is a basic drive pushing the same 1.0. The tug " +
            "carries three, the interceptor five, the picket two. What " +
            "differs beside the count is the MASS on the other " +
            "side of it - a section weighs its own box times its density, " +
            "1 for every part here. Structure only: the hull's skin plates add " +
            "mass the scope leaves out, so every figure is an upper bound. " +
            "Bolt basic drives on and watch it out."
    );

    const EXTRA_MAX = 20;
    const ACCEL_MAX = 700; // m/s^2
    const X0 = 48;
    const X1 = 484;
    const Y0 = 196;
    const Y1 = 22;
    const x = (k: number): number => X0 + (k / EXTRA_MAX) * (X1 - X0);
    const y = (a: number): number =>
        Y0 - (clamp(a, 0, ACCEL_MAX) / ACCEL_MAX) * (Y0 - Y1);
    // A basic drive is a unit cube (base_section.rs:79-85) pushing 1.0
    // (thruster.rs), so each one added is +1 of impulse over +1 of mass.
    // The impulse, the tick rate and the box masses are all ENGINE figures, so
    // the quotient is world units per second squared - and this is the one
    // place it crosses into the m/s^2 every reading below is in.
    const accel = (rig: DriveRig, extra: number): number =>
        (((rig.drives + extra) * THRUSTER_MAGNITUDE * FIXED_TICK_HZ) /
            (bomMass(rig.bom) + extra)) *
        METERS_PER_UNIT;
    // What one drive carrying only itself would do: the hard ceiling every
    // curve climbs toward, in the same m/s^2.
    const DRIVE_CEILING = THRUSTER_MAGNITUDE * FIXED_TICK_HZ * METERS_PER_UNIT;

    const svg = svgEl("svg", {
        viewBox: "0 0 560 230",
        role: "img",
        "aria-label":
            "Upper-bound acceleration against drives added, one curve per " +
            "base hull, structure mass only. " +
            "All three climb toward the same hard ceiling; the interceptor " +
            "starts highest on five drives, the light picket next on two, " +
            "and the tug last on three.",
    });
    for (const a of [0, 200, 400, 600]) {
        svg.appendChild(
            svgEl("line", {
                x1: String(X0),
                y1: String(y(a)),
                x2: String(X1),
                y2: String(y(a)),
                class: "widget-mark--grid",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(X0 - 5),
                    y: String(y(a) + 3),
                    "text-anchor": "end",
                    class: "widget-mark--axis",
                },
                String(a)
            )
        );
    }
    for (let k = 0; k <= EXTRA_MAX; k += 4) {
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(x(k)),
                    y: String(Y0 + 15),
                    "text-anchor": "middle",
                    class: "widget-mark--axis",
                },
                `+${k}`
            )
        );
    }
    svg.appendChild(
        svgEl(
            "text",
            { x: String(X0 - 5), y: "14", class: "widget-mark--axis" },
            "m/s^2 against basic drives added"
        )
    );
    svg.appendChild(
        svgEl("line", {
            x1: String(X0),
            y1: String(y(DRIVE_CEILING)),
            x2: String(X1),
            y2: String(y(DRIVE_CEILING)),
            class: "widget-mark--gate",
        })
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(X1),
                y: String(y(DRIVE_CEILING) - 5),
                "text-anchor": "end",
                class: "widget-mark--label-gate",
            },
            `${metersPerSec2(DRIVE_CEILING, 0)} - a hull built of nothing but drives`
        )
    );

    // The tug and the interceptor end within 30 m/s^2 of each other, which
    // is seven pixels: the end labels are pushed apart to a readable gap
    // rather than left to sit on the curve heights exactly.
    const ends = DRIVE_RIGS.map((rig, index) => ({
        index,
        endY: y(accel(rig, EXTRA_MAX)),
    })).sort((a, b) => a.endY - b.endY);
    const labelY = new Array<number>(DRIVE_RIGS.length).fill(0);
    let floor = -Infinity;
    for (const end of ends) {
        const placed = Math.max(end.endY, floor + 13);
        labelY[end.index] = placed;
        floor = placed;
    }
    const curves = DRIVE_RIGS.map((rig, index) => {
        const points: string[] = [];
        for (let k = 0; k <= EXTRA_MAX; k += 0.25) {
            points.push(`${x(k).toFixed(1)},${y(accel(rig, k)).toFixed(1)}`);
        }
        const path = svgEl("path", { d: `M${points.join(" L")}`, class: "" });
        svg.appendChild(path);
        const label = svgEl(
            "text",
            { x: String(X1 + 6), y: String(labelY[index] + 3), class: "" },
            rig.name
        );
        svg.appendChild(label);
        return { path, label };
    });
    const cursor = svgEl("circle", { r: "5", class: "widget-mark--dot-now" });
    svg.appendChild(cursor);
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    const stats = el("div", "widget__stats");
    const massStat = stat(stats, "structure mass");
    const drivesStat = stat(stats, "drives");
    const accelStat = stat(stats, "acceleration, at most");
    const gStat = stat(stats, "in G, at most");
    const sprintStat = stat(stats, "0 to 1,000 m/s, at least");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const rig = DRIVE_RIGS[Number(rigControl.input.value)];
        const extra = Number(extraControl.input.value);
        const mass = bomMass(rig.bom) + extra;
        const a = accel(rig, extra);

        curves.forEach((curve, index) => {
            const lit = DRIVE_RIGS[index] === rig;
            curve.path.setAttribute(
                "class",
                lit ? "widget-mark--now" : "widget-mark--old"
            );
            curve.label.setAttribute(
                "class",
                lit ? "widget-mark--label-now" : "widget-mark--label-old"
            );
        });
        cursor.setAttribute("cx", String(x(extra)));
        cursor.setAttribute("cy", String(y(a)));

        massStat.textContent = mass.toFixed(2);
        drivesStat.textContent = String(rig.drives + extra);
        accelStat.textContent = metersPerSec2(a, 1);
        gStat.textContent = `${(a / 9.81).toFixed(1)} G`;
        sprintStat.textContent = `${(1000 / a).toFixed(1)} s`;

        const stock = DRIVE_RIGS.map((r) => accel(r, 0));
        if (extra === 0) {
            const [picket, tug, interceptor] = DRIVE_RIGS;
            readout.textContent =
                "Stock, every basic drive pushes 1.0 and the hulls differ in " +
                `how many they carry. The tug flies ${tug.drives} on a ` +
                `structure that weighs ${bomMass(tug.bom).toFixed(2)}, good ` +
                `for at most ${metersPerSec2(stock[1], 0)}; the interceptor ` +
                `flies ${interceptor.drives} on ` +
                `${bomMass(interceptor.bom).toFixed(2)}, good for at most ` +
                `${metersPerSec2(stock[2], 0)}. Nothing authored the mass ` +
                "under those drives - it is the volume of the boxes each " +
                `hull is built from. The picket has ${picket.drives} on a ` +
                `${bomMass(picket.bom).toFixed(2)} frame: ` +
                `${metersPerSec2(stock[0], 0)}. The skin plates on top ` +
                "make the real figures lower.";
        } else {
            const gain = ((a / accel(rig, 0) - 1) * 100).toFixed(0);
            readout.textContent =
                `${extra} basic drive${extra === 1 ? "" : "s"} on the ` +
                `${rig.name}: at most ${metersPerSec2(a, 0)}, ${gain}% up on ` +
                "stock. " +
                "Each one is a unit of mass as well as a unit of push, so " +
                `the return tapers - and no stack of them passes ` +
                `${metersPerSec2(DRIVE_CEILING, 0)}, which is what one drive would do ` +
                "carrying only itself.";
        }
    };
    const rigControl = control(
        "Hull",
        0,
        DRIVE_RIGS.length - 1,
        1,
        1,
        (v) => `${DRIVE_RIGS[v].name} (${DRIVE_RIGS[v].detail})`,
        update
    );
    const extraControl = control(
        "Basic drives added",
        0,
        EXTRA_MAX,
        1,
        0,
        (v) => `+${v}`,
        update
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(rigControl.row);
    controls.appendChild(extraControl.row);

    const note = el(
        "p",
        "widget__note",
        "Thrust is authored as an impulse per physics tick rather than a " +
            `force, and the game runs ${FIXED_TICK_HZ} of them a second, so ` +
            "a hull's acceleration is its summed magnitude times that rate " +
            "over its mass. The G and sprint figures are bounds too: the " +
            "curves count structure only, not the skin " +
            "plates a base hull wears, and assume every drive is aimed along " +
            "the ship's nose and balanced about its centre of mass; a " +
            "lopsided set spends part of itself cancelling its own torque."
    );

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(note);
    update();
}

// ---- hull-armour ----------------------------------------------------------

// Health is authored per section; the mass that carries it is NOT. So the
// catalog's health column and the cost of bolting a section on rank the base
// prototypes in OPPOSITE orders, and only one of those is a build decision.
interface ArmourPart {
    name: string;
    health: number;
    mass: number;
}

// One catalog prototype, weighed. Mass is the authored collider box and
// nothing else, so this reads it straight off the same `SectionProto` the
// hulls above are assembled from - there is no second source for it.
function armourPart(proto: SectionProto, name: string): ArmourPart {
    return {
        name,
        health: proto.health,
        mass: proto.cells[0] * proto.cells[1] * proto.cells[2],
    };
}

// The base catalog, one row per distinct health-and-box pairing. The two ends
// of it are the argument: the capital drive tops the health column and sits
// LAST per mass, and the PDC mount is the other way round.
const CAPITAL_ROW = armourPart(CAPITAL_DRIVE, "Capital Thruster Section");
const PDC_ROW = armourPart(PDC_MOUNT, "PDC Turret Section");
const ARMOUR_PARTS: ArmourPart[] = [
    CAPITAL_ROW,
    armourPart(VECTOR_DRIVE, "Vector Thruster Section"),
    armourPart(HULL_CELL, "Reinforced Hull Section"),
    armourPart(RAILGUN_LANCE, "Railgun Lance"),
    PDC_ROW,
    armourPart(TORPEDO_BAY, "Torpedo Bay Section"),
    armourPart(CONTROLLER_CELL, "Basic Controller Section"),
    armourPart(BASIC_DRIVE, "Basic Thruster Section"),
    armourPart(LIGHT_HULL, "Light Hull Section"),
];

function initHullArmour(host: HTMLElement): void {
    header(
        host,
        "Integrity, and what it costs to carry",
        "A section's mass is its box times its density, 1 for every " +
            "part ranked here. So the integrity column is not the " +
            "order you want when you are picking what to bolt on. Switch " +
            "the ranking and watch it turn over."
    );

    const rows = el("div");
    const stats = el("div", "widget__stats");
    const bestStat = stat(stats, "best per mass");
    const worstStat = stat(stats, "worst per mass");
    const spreadStat = stat(stats, "spread");
    const readout = el("p", "widget__readout");
    // Opens on the CATALOG's order, which is the order the reader arrived
    // with and the one the fallback prose states. The switch is the argument.
    let perMass = false;

    const value = (part: ArmourPart): number =>
        perMass ? part.health / part.mass : part.health;

    const update = (): void => {
        const ranked = [...ARMOUR_PARTS].sort((a, b) => value(b) - value(a));
        const top = value(ranked[0]);
        rows.replaceChildren();
        for (const part of ranked) {
            const label = el(
                "p",
                "widget__rowlabel",
                `${part.name} - ${part.health} hp, ${part.mass.toFixed(2)} mass, ` +
                    `${(part.health / part.mass).toFixed(0)} per mass`
            );
            const bar = el("div", "widget__bar");
            const fill = el("div", "widget__bar-fill");
            fill.style.width = `${((value(part) / top) * 100).toFixed(1)}%`;
            bar.appendChild(fill);
            rows.appendChild(label);
            rows.appendChild(bar);
        }

        const byMass = [...ARMOUR_PARTS].sort(
            (a, b) => b.health / b.mass - a.health / a.mass
        );
        const best = byMass[0];
        const worst = byMass[byMass.length - 1];
        bestStat.textContent = `${best.name}, ${(best.health / best.mass).toFixed(0)}`;
        worstStat.textContent = `${worst.name}, ${(worst.health / worst.mass).toFixed(0)}`;
        spreadStat.textContent = `x${(best.health / best.mass / (worst.health / worst.mass)).toFixed(1)}`;

        readout.textContent = perMass
            ? `Ranked by what it costs to carry, the order INVERTS: the ` +
              `${PDC_ROW.name} tops it at ` +
              `${(PDC_ROW.health / PDC_ROW.mass).toFixed(0)} per mass and the ` +
              `${CAPITAL_ROW.name} is last at ` +
              `${(CAPITAL_ROW.health / CAPITAL_ROW.mass).toFixed(0)}. The ` +
              `drive is ${CAPITAL_ROW.mass.toFixed(2)} of mass against the ` +
              `mount's ${PDC_ROW.mass.toFixed(2)}, and every bit of that mass ` +
              "is acceleration you do not get."
            : `Ranked by integrity alone the ${CAPITAL_ROW.name} (` +
              `${CAPITAL_ROW.health}) looks like the toughest part in the ` +
              `catalog and the ${PDC_ROW.name} (${PDC_ROW.health}) like the ` +
              "worst. It is six hundred times the box, so per unit of mass " +
              "that ranking is exactly backwards. This is the order the " +
              "catalog table gives you.";
    };

    const keys = el("div", "widget__keys");
    const buttons: HTMLButtonElement[] = [];
    for (const [label, wanted] of [
        ["BY HEALTH", false],
        ["PER MASS", true],
    ] as [string, boolean][]) {
        const btn = el("button", "widget__btn", label);
        btn.type = "button";
        btn.addEventListener("click", () => {
            perMass = wanted;
            for (const other of buttons) {
                const on = other === btn;
                other.classList.toggle("is-on", on);
                other.setAttribute("aria-pressed", String(on));
            }
            update();
        });
        buttons.push(btn);
        keys.appendChild(btn);
    }
    buttons[0].classList.add("is-on");
    buttons[0].setAttribute("aria-pressed", "true");
    buttons[1].setAttribute("aria-pressed", "false");

    const note = el(
        "p",
        "widget__note",
        "Mass here is the volume of the authored collider box at density " +
            "1 - the shape the part is hit on, never its art. It is the whole of " +
            "what a hull cell costs you in a straight line; what it costs " +
            "you in a turn depends on WHERE you bolt it, because the turn " +
            "ceiling is set by the reach to the ship's furthest face."
    );

    host.appendChild(keys);
    host.appendChild(rows);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(note);
    update();
}

// The release post uses four small comparisons that do not need a scope or a
// simulation clock. They still hydrate through the same fallback-first contract
// as the reference widgets above.

function initDamageLevels(host: HTMLElement): void {
    // damage_cracks.rs:102-127 - eight nearest-value buckets, pristine included.
    const buckets = 8;
    header(
        host,
        "A section wears eight damage levels",
        "Move missing integrity. The surface snaps to a shared level; pristine keeps the ordinary material."
    );

    const cells = el("div", "widget__stack");
    const levelCells: HTMLElement[] = [];
    for (let i = 0; i < buckets; i++) {
        const cell = sectionCell(
            String(i),
            i === 0
                ? "pristine"
                : i === buckets - 1
                  ? "burnt"
                  : `${Math.round((i / (buckets - 1)) * 100)}%`,
            ""
        );
        levelCells.push(cell);
        cells.appendChild(cell);
    }
    const stats = el("div", "widget__stats");
    const bucketStat = stat(stats, "visible level");
    const materialStat = stat(stats, "render material");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const damage = Number(damageControl.input.value) / 100;
        const bucket = Math.round(damage * (buckets - 1));
        for (const [index, cell] of levelCells.entries()) {
            cell.classList.remove("is-hit", "is-dead", "is-clear");
            if (index === bucket)
                cell.classList.add(
                    bucket === buckets - 1 ? "is-dead" : "is-hit"
                );
            else cell.classList.add("is-clear");
        }
        bucketStat.textContent = `${bucket} / ${buckets - 1}`;
        materialStat.textContent =
            bucket === 0 ? "source / no cracks" : "shared crack bucket";
        readout.textContent =
            bucket === 0
                ? "Pristine means no effect pipeline at all. The section draws with the material it already owned."
                : `This section shares level ${bucket} with every section using the same source material. Fleet size does not mint another copy.`;
    };
    const damageControl = control(
        "Integrity missing",
        0,
        100,
        1,
        0,
        (v) => `${v.toFixed(0)}%`,
        update
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(damageControl.row);
    host.appendChild(controls);
    host.appendChild(cells);
    host.appendChild(stats);
    host.appendChild(readout);
    update();
}

function initPointDefense(host: HTMLElement): void {
    // assignment.rs:245-303 - idle mounts prefer an unclaimed reachable threat.
    header(
        host,
        "One battery, four independent answers",
        "Switch between the old ship-wide pick and v0.11.0's per-mount assignment."
    );
    const mounts = el("div");
    const readout = el("p", "widget__readout");
    const buttons: HTMLButtonElement[] = [];
    let perMount = true;

    const update = (): void => {
        mounts.replaceChildren();
        mounts.appendChild(
            el(
                "p",
                "widget__rowlabel",
                perMount ? "v0.11.0 - per mount" : "v0.10.0 - ship pick"
            )
        );
        const row = el("div", "widget__stack");
        for (let i = 0; i < 4; i++) {
            const target = perMount ? i + 1 : 1;
            row.appendChild(
                sectionCell(
                    `MOUNT ${i + 1}`,
                    `THREAT ${target}`,
                    perMount ? "is-hit" : i === 0 ? "is-dead" : "is-clear"
                )
            );
        }
        mounts.appendChild(row);
        readout.textContent = perMount
            ? "Four mounts cover four threats. Reachability is still local: a gun with nothing in its arc returns to the primary target."
            : "Every mount inherits THREAT 1. The first torpedo is over-served while three equally reachable threats fly on.";
        readout.classList.toggle("is-fault", !perMount);
    };

    for (const [label, wanted] of [
        ["SHIP-WIDE", false],
        ["PER MOUNT", true],
    ] as [string, boolean][]) {
        const button = el("button", "widget__btn", label);
        button.type = "button";
        button.setAttribute("aria-pressed", String(wanted === perMount));
        button.classList.toggle("is-on", wanted === perMount);
        button.addEventListener("click", () => {
            perMount = wanted;
            for (const other of buttons) {
                const on = other === button;
                other.classList.toggle("is-on", on);
                other.setAttribute("aria-pressed", String(on));
            }
            update();
        });
        buttons.push(button);
    }
    const keys = el("div", "widget__keys");
    for (const button of buttons) keys.appendChild(button);
    host.appendChild(keys);
    host.appendChild(mounts);
    host.appendChild(readout);
    update();
}

function initStyleExplorer(host: HTMLElement): void {
    // styles.rs:1-83 - four authored styles and their stable ids.
    const styles = [
        ["INDUSTRIAL", "services outside", "ducts / radiators / hazard bands"],
        ["ARMOURED", "an unbroken belt", "applique / hatches / sensors"],
        ["CIVILIAN", "a finished vehicle", "windows / fairings / livery"],
        ["SALVAGE", "repair is the finish", "patches / welds / drums"],
    ] as const;
    header(
        host,
        "Four styles, four ideas about a hull",
        "Choose a kit. A style changes materials, fixtures, and where those fixtures may stand."
    );
    const keys = el("div", "widget__keys");
    const cards = el("div", "widget__stack");
    const readout = el("p", "widget__readout");
    const buttons: HTMLButtonElement[] = [];
    let selected = 0;
    const update = (): void => {
        cards.replaceChildren();
        const [name, thesis, fixtures] = styles[selected];
        cards.appendChild(sectionCell(name, thesis, "is-hit"));
        for (const fixture of fixtures.split(" / "))
            cards.appendChild(
                sectionCell(fixture.toUpperCase(), "fixture", "")
            );
        readout.textContent = `${name}: ${thesis}. Its ${fixtures.split(" / ").join(", ")} are deterministic parts of the ship, not a texture pass.`;
    };
    styles.forEach(([name], index) => {
        const button = el("button", "widget__btn", name);
        button.type = "button";
        button.classList.toggle("is-on", index === selected);
        button.setAttribute("aria-pressed", String(index === selected));
        button.addEventListener("click", () => {
            selected = index;
            for (const [i, other] of buttons.entries()) {
                other.classList.toggle("is-on", i === selected);
                other.setAttribute("aria-pressed", String(i === selected));
            }
            update();
        });
        buttons.push(button);
        keys.appendChild(button);
    });
    host.appendChild(keys);
    host.appendChild(cards);
    host.appendChild(readout);
    update();
}

function initBattlefieldLoad(host: HTMLElement): void {
    // Paired census of the same battlefield, before and after.
    const oldScene = { rounds: 1000, bodies: 1035, colliders: 1046 };
    const newScene = { rounds: 400, bodies: 35, colliders: 46 };
    header(
        host,
        "A round left the physics world",
        "Compare scene totals, then isolate what one gun round adds. The fight sizes differ; the per-round invariant does not."
    );
    const rows = el("div");
    const readout = el("p", "widget__readout");
    const keys = el("div", "widget__keys");
    const buttons: HTMLButtonElement[] = [];
    let perRound = false;

    const meter = (label: string, value: number, max: number): HTMLElement => {
        const wrap = el("div");
        wrap.appendChild(el("p", "widget__rowlabel", `${label}: ${value}`));
        const bar = el("div", "widget__bar");
        const fill = el("div", "widget__bar-fill");
        fill.style.width = `${max === 0 ? 0 : (value / max) * 100}%`;
        bar.appendChild(fill);
        wrap.appendChild(bar);
        return wrap;
    };
    const update = (): void => {
        rows.replaceChildren();
        if (perRound) {
            rows.appendChild(meter("v0.10 body / round", 1, 1));
            rows.appendChild(meter("v0.11 body / round", 0, 1));
            rows.appendChild(meter("v0.10 collider / round", 1, 1));
            rows.appendChild(meter("v0.11 collider / round", 0, 1));
            readout.textContent =
                "The swept round keeps gameplay state and a render entity, but contributes zero rigid bodies and zero colliders.";
        } else {
            const max = oldScene.colliders;
            rows.appendChild(meter("v0.10 rounds", oldScene.rounds, max));
            rows.appendChild(meter("v0.10 rigid bodies", oldScene.bodies, max));
            rows.appendChild(meter("v0.10 colliders", oldScene.colliders, max));
            rows.appendChild(meter("v0.11 rounds", newScene.rounds, max));
            rows.appendChild(meter("v0.11 rigid bodies", newScene.bodies, max));
            rows.appendChild(meter("v0.11 colliders", newScene.colliders, max));
            readout.textContent =
                "Scene totals include ships and torpedoes. Shorter reach also leaves fewer rounds alive, so these totals are evidence of shape, not a universal speed ratio.";
        }
    };
    for (const [label, wanted] of [
        ["SCENE TOTALS", false],
        ["PER ROUND", true],
    ] as [string, boolean][]) {
        const button = el("button", "widget__btn", label);
        button.type = "button";
        button.classList.toggle("is-on", wanted === perRound);
        button.setAttribute("aria-pressed", String(wanted === perRound));
        button.addEventListener("click", () => {
            perRound = wanted;
            for (const other of buttons) {
                const on = other === button;
                other.classList.toggle("is-on", on);
                other.setAttribute("aria-pressed", String(on));
            }
            update();
        });
        buttons.push(button);
        keys.appendChild(button);
    }
    host.appendChild(keys);
    host.appendChild(rows);
    host.appendChild(readout);
    update();
}

// ---- v0.12.0: the cold torpedo launch ------------------------------------

// A bay ejects its torpedo inert and lights the drive `ignition_delay` seconds
// later. Damping is avian's per-substep `v /= 1 + dt*k`, which at the fixed
// step is exponential decay to within a rounding error, so the widget models
// the coast as `v(t) = v0 * exp(-k t)`.
const TORPEDO_LINEAR_DAMPING = 0.8; // torpedo_section/mod.rs:265 (1/s)
const TORPEDO_EJECT_SPEED = 80; // torpedo_bay.rs (MetersPerSecond)
const TORPEDO_IGNITION_DELAY = 0.6; // torpedo_section/mod.rs:451
// The shipped warhead mesh is `nose_cone_mesh(0.16, 0.65, 0.35)` - a 0.65 body
// under a 0.35 nose, so one world unit end to end, which is 10 m
// (torpedo_section/render.rs:131-134).
const TORPEDO_BODY_LENGTH = 10;

function coastDistance(speed: number, seconds: number): number {
    const k = TORPEDO_LINEAR_DAMPING;
    return (speed / k) * (1 - Math.exp(-k * seconds));
}

function initIgnitionDelay(host: HTMLElement): void {
    header(
        host,
        "Dropped, then lit",
        "The bay kicks the torpedo clear inert and the motor catches out in the open. Move the coast and the ejection charge to see how far the warhead gets before the drive has it."
    );

    const controls = el("div", "widget__controls");
    const delay = control(
        "ignition delay",
        0,
        2,
        0.05,
        TORPEDO_IGNITION_DELAY,
        (v) => `${v.toFixed(2)} s`,
        () => update()
    );
    const charge = control(
        "ejection charge",
        10,
        200,
        5,
        TORPEDO_EJECT_SPEED,
        (v) => metersPerSec(v),
        () => update()
    );
    controls.appendChild(delay.row);
    controls.appendChild(charge.row);
    host.appendChild(controls);

    // A side elevation: the firing hull at the left, the tube's axis running
    // right, and the drive lighting wherever the coast ends.
    const W = 640;
    const H = 150;
    const X0 = 70;
    const X1 = 610;
    const AXIS = 84;
    const FULL_SCALE = 120; // meters of travel across the drawn axis
    const svg = svgEl("svg", { viewBox: `0 0 ${W} ${H}` });
    const px = (m: number): number =>
        X0 + Math.min(m / FULL_SCALE, 1) * (X1 - X0);

    svg.appendChild(
        svgEl("line", {
            x1: String(X0),
            y1: String(AXIS),
            x2: String(X1),
            y2: String(AXIS),
            class: "widget-mark--axis",
        })
    );
    for (let m = 0; m <= FULL_SCALE; m += 20) {
        svg.appendChild(
            svgEl("line", {
                x1: String(px(m)),
                y1: String(AXIS - 5),
                x2: String(px(m)),
                y2: String(AXIS + 5),
                class: "widget-mark--grid",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(px(m)),
                    y: String(AXIS + 20),
                    "text-anchor": "middle",
                    class: "widget-mark--detail",
                },
                meters(m)
            )
        );
    }
    // The hull the bay is mounted in.
    svg.appendChild(
        svgEl("rect", {
            x: String(X0 - 54),
            y: String(AXIS - 26),
            width: "48",
            height: "52",
            rx: "4",
            class: "widget-mark--ship",
        })
    );
    const coastBand = svgEl("rect", {
        y: String(AXIS - 10),
        height: "20",
        class: "widget-mark--band",
    });
    svg.appendChild(coastBand);
    const burn = svgEl("line", {
        y1: String(AXIS),
        y2: String(AXIS),
        class: "widget-mark--plume",
    });
    svg.appendChild(burn);
    const gate = svgEl("line", {
        y1: String(AXIS - 34),
        y2: String(AXIS + 34),
        class: "widget-mark--gate",
    });
    svg.appendChild(gate);
    const gateLabel = svgEl(
        "text",
        {
            y: String(AXIS - 42),
            "text-anchor": "middle",
            class: "widget-mark--label-gate",
        },
        "IGNITION"
    );
    svg.appendChild(gateLabel);
    const dart = svgEl("polygon", { class: "widget-mark--dart" });
    svg.appendChild(dart);

    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    host.appendChild(plot);

    const stats = el("div", "widget__stats");
    const coastStat = stat(stats, "coast");
    const lengthStat = stat(stats, "body lengths");
    const catchStat = stat(stats, "speed at ignition");
    host.appendChild(stats);
    const readout = el("p", "widget__readout");
    host.appendChild(readout);

    const update = (): void => {
        const seconds = Number(delay.input.value);
        const speed = Number(charge.input.value);
        const distance = coastDistance(speed, seconds);
        const catchSpeed = speed * Math.exp(-TORPEDO_LINEAR_DAMPING * seconds);
        const x = px(distance);

        coastBand.setAttribute("x", String(X0));
        coastBand.setAttribute("width", String(Math.max(0, x - X0)));
        burn.setAttribute("x1", String(x));
        burn.setAttribute("x2", String(X1));
        gate.setAttribute("x1", String(x));
        gate.setAttribute("x2", String(x));
        gateLabel.setAttribute("x", String(x));
        dart.setAttribute(
            "points",
            `${x + 14},${AXIS} ${x - 10},${AXIS - 7} ${x - 10},${AXIS + 7}`
        );

        coastStat.textContent = `${meters(distance, 1)}`;
        lengthStat.textContent = (distance / TORPEDO_BODY_LENGTH).toFixed(1);
        catchStat.textContent = `${metersPerSec(catchSpeed, 1)}`;

        readout.classList.remove("is-warn", "is-fault");
        if (seconds === 0) {
            readout.classList.add("is-warn");
            readout.textContent =
                "Zero is the old behaviour: the drive is already lit when the torpedo leaves the tube, so there is no inert phase to see or to shoot at.";
        } else if (distance < TORPEDO_BODY_LENGTH * 1.5) {
            readout.classList.add("is-fault");
            readout.textContent =
                "The warhead is still alongside its own hull when the motor catches. The coast has to clear the ship to read as a launch rather than as a muzzle.";
        } else {
            readout.textContent =
                "Through the shaded coast the torpedo is inert: it cannot be shot down and it cannot damage anything. The drive picks it up already moving.";
        }
    };
    update();
}

// ---- v0.12.0: the sleeping OnUpdate pulse --------------------------------

function initPulseSleep(host: HTMLElement): void {
    header(
        host,
        "A pulse that sleeps",
        "An OnUpdate handler used to evaluate its filters on every frame. It now wakes only when a variable it reads is written, or when the clock crosses a threshold it compares against."
    );

    const controls = el("div", "widget__controls");
    const writes = control(
        "variable writes",
        0,
        60,
        1,
        1,
        (v) => `${v} / s`,
        () => update()
    );
    const gates = control(
        "clock thresholds",
        0,
        6,
        1,
        0,
        (v) => `${v} / s`,
        () => update()
    );
    controls.appendChild(writes.row);
    controls.appendChild(gates.row);
    host.appendChild(controls);

    const keys = el("div", "widget__keys");
    const buttons: HTMLButtonElement[] = [];
    let sleeping = true;

    // One second of frames at 60 fps, one tick each.
    const FRAMES = 60;
    const W = 640;
    const H = 56;
    const svg = svgEl("svg", { viewBox: `0 0 ${W} ${H}` });
    svg.appendChild(
        svgEl("rect", {
            x: "1",
            y: "1",
            width: String(W - 2),
            height: String(H - 2),
            rx: "3",
            class: "widget-mark--barframe",
        })
    );
    const ticks: SVGRectElement[] = [];
    const slotWidth = (W - 12) / FRAMES;
    for (let i = 0; i < FRAMES; i += 1) {
        const tick = svgEl("rect", {
            x: String(6 + i * slotWidth + 1),
            y: "8",
            width: String(Math.max(2, slotWidth - 2)),
            height: String(H - 16),
            class: "widget-mark--old",
        });
        ticks.push(tick);
        svg.appendChild(tick);
    }
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    const stats = el("div", "widget__stats");
    const wokeStat = stat(stats, "frames woken");
    const shareStat = stat(stats, "share of the second");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const perSecond = sleeping
            ? Math.min(
                  FRAMES,
                  Number(writes.input.value) + Number(gates.input.value)
              )
            : FRAMES;
        // Spread the wakes evenly through the second so the strip reads as a
        // rate rather than as a burst at the front.
        const lit = new Set<number>();
        for (let i = 0; i < perSecond; i += 1) {
            lit.add(Math.floor((i * FRAMES) / Math.max(1, perSecond)));
        }
        ticks.forEach((tick, i) => {
            tick.setAttribute(
                "class",
                lit.has(i) ? "widget-mark--now" : "widget-mark--old"
            );
        });
        wokeStat.textContent = `${lit.size} / ${FRAMES}`;
        shareStat.textContent = `${((lit.size / FRAMES) * 100).toFixed(1)}%`;
        readout.classList.remove("is-warn");
        if (!sleeping) {
            readout.classList.add("is-warn");
            readout.textContent =
                "Every frame: the handler's filters run 60 times a second whether or not anything they read has changed. This is what the pulse used to cost.";
        } else if (lit.size === 0) {
            readout.textContent =
                "Nothing writes and no threshold is crossed, so the handler costs nothing at all this second. It is still armed.";
        } else {
            readout.textContent =
                "The handler evaluates only on the frames something it reads actually moved. A value-gated scenario lands near the bottom of this range.";
        }
    };

    for (const [label, wanted] of [
        ["SLEEPING PULSE", true],
        ["EVERY FRAME", false],
    ] as [string, boolean][]) {
        const button = el("button", "widget__btn", label);
        button.type = "button";
        button.classList.toggle("is-on", wanted === sleeping);
        button.setAttribute("aria-pressed", String(wanted === sleeping));
        button.addEventListener("click", () => {
            sleeping = wanted;
            for (const other of buttons) {
                const on = other === button;
                other.classList.toggle("is-on", on);
                other.setAttribute("aria-pressed", String(on));
            }
            update();
        });
        buttons.push(button);
        keys.appendChild(button);
    }
    host.appendChild(keys);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    update();
}

// ---- v0.12.0: the transient-light budget ---------------------------------

// GraphicsBudget::transient_lights per quality tier
// (crates/nova_gameplay/src/settings.rs:251,260,273).
const TRANSIENT_LIGHT_BUDGET: [string, number][] = [
    ["HIGH", 6],
    ["MEDIUM", 3],
    ["LOW", 0],
];

function initTransientLights(host: HTMLElement): void {
    header(
        host,
        "Six lights, then no more",
        "A detonation lights the hulls around it, and brief lights are capped per graphics tier. Ask for more than the tier allows and the extra requests are refused outright rather than dimmed."
    );

    const keys = el("div", "widget__keys");
    const buttons: HTMLButtonElement[] = [];
    let tier = 0;

    const controls = el("div", "widget__controls");
    const salvo = control(
        "detonations at once",
        1,
        12,
        1,
        8,
        (v) => String(v),
        () => update()
    );
    controls.appendChild(salvo.row);

    const stack = el("div", "widget__stack");
    const stats = el("div", "widget__stats");
    const capStat = stat(stats, "tier cap");
    const litStat = stat(stats, "lit");
    const refusedStat = stat(stats, "refused");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const [name, cap] = TRANSIENT_LIGHT_BUDGET[tier];
        const asked = Number(salvo.input.value);
        const lit = Math.min(asked, cap);
        stack.replaceChildren();
        for (let i = 0; i < asked; i += 1) {
            const granted = i < lit;
            stack.appendChild(
                sectionCell(
                    granted ? "LIT" : "OFF",
                    granted ? " burning" : " refused",
                    granted ? "is-live" : "is-dead"
                )
            );
        }
        capStat.textContent = cap === 0 ? "none" : String(cap);
        litStat.textContent = String(lit);
        refusedStat.textContent = String(asked - lit);
        readout.classList.remove("is-warn", "is-fault");
        if (cap === 0) {
            readout.classList.add("is-fault");
            readout.textContent = `${name} draws no brief lights at all. The fireball still reads; the hulls around it simply do not catch it.`;
        } else if (asked > cap) {
            readout.classList.add("is-warn");
            readout.textContent = `${name} burns ${cap} and refuses the rest. A light that faded in as the tier filled would make the tier visible, and the point of a budget is that you do not see it.`;
        } else {
            readout.textContent = `${name} has room for all ${asked}. The cap only bites once a salvo lands together.`;
        }
    };

    for (const [index, [label]] of TRANSIENT_LIGHT_BUDGET.entries()) {
        const button = el("button", "widget__btn", label);
        button.type = "button";
        button.classList.toggle("is-on", index === tier);
        button.setAttribute("aria-pressed", String(index === tier));
        button.addEventListener("click", () => {
            tier = index;
            for (const [other, otherButton] of buttons.entries()) {
                const on = other === index;
                otherButton.classList.toggle("is-on", on);
                otherButton.setAttribute("aria-pressed", String(on));
            }
            update();
        });
        buttons.push(button);
        keys.appendChild(button);
    }
    host.appendChild(keys);
    host.appendChild(controls);
    host.appendChild(stack);
    host.appendChild(stats);
    host.appendChild(readout);
    update();
}

// ---- activation -----------------------------------------------------------

// ---- lance-corridor -------------------------------------------------------

// The corridor scope: one lance shot into a block of hull cells, replayed in
// scope time. A slice through the bore on the left shows the tip, the sphere
// trailing it and the cylinder it has swept; the entry face on the right
// counts the layers each column lost. data-radius, data-hp, data-width,
// data-height and data-depth seed the faders.
function initLanceCorridor(host: HTMLElement): void {
    // The faders and the lattice count CELLS; `data-radius` seeds cells too.
    const seedRadius = Number(host.dataset.radius);
    const radius0 =
        Number.isFinite(seedRadius) && seedRadius >= 0
            ? seedRadius
            : LANCE_RAKE_RADIUS_CELLS;
    const hp0 = numAttr(host, "hp", REINFORCED_HULL_HP);
    const width0 = numAttr(host, "width", 5);
    const height0 = numAttr(host, "height", 5);
    const depth0 = numAttr(host, "depth", 4);
    const power0 = numAttr(host, "power", LANCE_SLUG_POWER);
    header(
        host,
        "Corridor scope: one railgun shot into a hull block",
        "A block of hull cells on the build lattice - a cell is 10 m on a " +
            `side - shot down its centre at ${metersPerSec(LANCE_SLUG_SPEED)}. ` +
            "The tip cuts the bore column; the " +
            "sphere trailing it widens that cut into a corridor, and every " +
            `cell in the corridor takes the flat ${LANCE_SLUG_DAMAGE} and ` +
            `pays a third of its max integrity out of the one ${LANCE_SLUG_POWER}` +
            "-point budget. Play the tape, then drag the radius: wider is " +
            "not more, it is elsewhere."
    );

    // Scope geometry. The slice is drawn cell for cell; the face grid is the
    // same cell size, so a column's count reads against the cut beside it.
    const S = 22;
    const CY = 150;
    const X0 = 110;
    const Z_START = -1.6;
    const TIP_SPEED = 1.5;
    const FX = 460;
    const FY = 150;
    const BAR = { x: 16, y: 14, w: 140, h: 8 };
    const HP_NAMES: Record<number, string> = {
        60: "light hull",
        100: "controller / bay",
        130: "PDC turret",
        180: "railgun",
        200: "reinforced hull",
        480: "vector drive",
    };

    const svg = svgEl("svg", {
        viewBox: "0 0 560 270",
        role: "img",
        "aria-label":
            "Corridor scope: a railgun slug entering a block of hull cells in " +
            "side profile with a sphere trailing its tip, cells lighting as " +
            "the corridor takes them, and the block's entry face beside it " +
            "counting the layers each column lost.",
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    // Static furniture: the budget bar and the two panel labels.
    svg.appendChild(
        svgEl("rect", {
            x: String(BAR.x),
            y: String(BAR.y),
            width: String(BAR.w),
            height: String(BAR.h),
            rx: "2",
            class: "widget-mark--barframe",
        })
    );
    const barFill = svgEl("rect", {
        x: String(BAR.x),
        y: String(BAR.y),
        width: String(BAR.w),
        height: String(BAR.h),
        rx: "2",
        class: "widget-mark--barfill",
    });
    svg.appendChild(barFill);
    const barText = svgEl(
        "text",
        {
            x: String(BAR.x),
            y: String(BAR.y + 22),
            class: "widget-mark--detail",
        },
        ""
    );
    svg.appendChild(barText);
    svg.appendChild(
        svgEl(
            "text",
            { x: String(X0), y: "58", class: "widget-mark--word" },
            "SLICE THROUGH THE BORE"
        )
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(FX),
                y: "58",
                "text-anchor": "middle",
                class: "widget-mark--word",
            },
            "ENTRY FACE"
        )
    );
    const verdict = svgEl(
        "text",
        {
            x: String(X0),
            y: "262",
            class: "widget-mark--detail",
        },
        ""
    );
    svg.appendChild(verdict);

    // Everything the block's shape decides is rebuilt per parameter change.
    const dynamic = svgEl("g", {});
    svg.appendChild(dynamic);

    interface SliceCell {
        cell: CorridorCell;
        rect: SVGRectElement;
    }
    interface FaceCell {
        x: number;
        y: number;
        rect: SVGRectElement;
        cut: SVGRectElement;
        count: SVGTextElement;
    }
    let result = lanceCorridor(radius0, hp0, width0, height0, depth0, power0);
    let radius = radius0;
    let hp = hp0;
    let depth = depth0;
    let power = power0;
    let slice: SliceCell[] = [];
    let face: FaceCell[] = [];
    let profileText: SVGTextElement[] = [];
    let corridor = svgEl("rect", {});
    let sphere = svgEl("circle", {});
    let dart = svgEl("rect", {});
    const reachT = (cell: CorridorCell): number =>
        (cell.reach - Z_START) / TIP_SPEED;
    const duration = (): number =>
        (depth + radius + 0.8 - Z_START) / TIP_SPEED + 0.3;

    const rebuild = (): void => {
        radius = Number(radiusControl.input.value);
        hp = Number(hpControl.input.value);
        const width = Number(widthControl.input.value);
        const height = Number(heightControl.input.value);
        depth = Number(depthControl.input.value);
        power = Number(powerControl.input.value);
        result = lanceCorridor(radius, hp, width, height, depth, power);
        dynamic.replaceChildren();
        slice = [];
        face = [];
        profileText = [];
        // The cylinder the sphere has swept so far, drawn under the cells.
        corridor = svgEl("rect", {
            y: String(CY - radius * S),
            height: String(2 * radius * S),
            class: "widget-mark--corridor",
        });
        dynamic.appendChild(corridor);
        // The bore line, so the axis reads even before the slug arrives.
        const sight = svgEl("line", {
            x1: "0",
            y1: String(CY),
            x2: String(X0 + (depth + 3) * S),
            y2: String(CY),
            class: "widget-mark--ray",
        });
        dynamic.appendChild(sight);
        // The slice: the row of cells through the bore, one column per
        // layer, `x` running down the screen.
        for (const cell of result.cells) {
            if (cell.y !== 0) continue;
            const rect = svgEl("rect", {
                x: String(X0 + cell.layer * S + 1),
                y: String(CY + cell.x * S - S / 2 + 1),
                width: String(S - 2),
                height: String(S - 2),
                rx: "2",
                class: "widget-mark--section",
            });
            dynamic.appendChild(rect);
            slice.push({ cell, rect });
        }
        // Per-layer counts under the slice.
        const bottom = CY + (Math.floor(width / 2) + 0.5) * S + 16;
        for (let layer = 0; layer < depth; layer++) {
            const text = svgEl(
                "text",
                {
                    x: String(X0 + layer * S + S / 2),
                    y: String(bottom),
                    "text-anchor": "middle",
                    class: "widget-mark--count",
                },
                "0"
            );
            dynamic.appendChild(text);
            profileText.push(text);
        }
        // The entry face: every column once, counting the layers it lost.
        for (const cell of result.cells) {
            if (cell.layer !== 0) continue;
            const px = FX + cell.x * S - S / 2 + 1;
            const py = FY - cell.y * S - S / 2 + 1;
            const rect = svgEl("rect", {
                x: String(px),
                y: String(py),
                width: String(S - 2),
                height: String(S - 2),
                rx: "2",
                class: "widget-mark--section",
            });
            const cut = svgEl("rect", {
                x: String(px),
                y: String(py),
                width: String(S - 2),
                height: String(S - 2),
                rx: "2",
                class: "widget-mark--cut",
                "fill-opacity": "0",
            });
            const count = svgEl(
                "text",
                {
                    x: String(px + S / 2 - 1),
                    y: String(py + S / 2 + 3),
                    class: "widget-mark--count",
                },
                ""
            );
            dynamic.appendChild(rect);
            dynamic.appendChild(cut);
            dynamic.appendChild(count);
            face.push({ x: cell.x, y: cell.y, rect, cut, count });
        }
        // The rake's footprint on the face, and the bore itself.
        if (radius > 0) {
            dynamic.appendChild(
                svgEl("circle", {
                    cx: String(FX),
                    cy: String(FY),
                    r: String(radius * S),
                    class: "widget-mark--rake",
                })
            );
        }
        dynamic.appendChild(
            svgEl("circle", {
                cx: String(FX),
                cy: String(FY),
                r: "2.5",
                class: "widget-mark--bore",
            })
        );
        // The sphere and the slug, over everything.
        sphere = svgEl("circle", {
            cy: String(CY),
            r: String(radius * S),
            class: "widget-mark--rake",
            visibility: radius > 0 ? "visible" : "hidden",
        });
        dynamic.appendChild(sphere);
        dart = svgEl("rect", {
            y: String(CY - 1.5),
            width: "18",
            height: "3",
            rx: "1.5",
            class: "widget-mark--dart",
        });
        dynamic.appendChild(dart);

        taken.textContent = `${result.taken} cells`;
        spent.textContent = `${Math.round(result.spent)} of ${power}`;
        removed.textContent = `${Math.round(result.removed)} hp`;
        perCycle.textContent = `${(result.removed / LANCE_CYCLE_SECS).toFixed(0)} hp/s`;
        profile.textContent = result.profile.join(" / ");
    };

    const setState = (
        rect: SVGRectElement,
        state: string,
        flash: boolean
    ): void => {
        rect.setAttribute(
            "class",
            `widget-mark--section${state ? ` ${state}` : ""}${flash ? " is-flash" : ""}`
        );
    };
    const renderFrame = (t: number): void => {
        const z = Z_START + t * TIP_SPEED;
        const tipX = X0 + z * S;
        const centreX = tipX - radius * S;
        const gone = z > depth + radius + 1.2;
        dart.setAttribute("x", String(tipX - 18));
        dart.setAttribute("visibility", gone ? "hidden" : "visible");
        sphere.setAttribute("cx", String(centreX));
        sphere.setAttribute(
            "visibility",
            radius > 0 && !gone ? "visible" : "hidden"
        );
        const sweptFrom = X0 + (Z_START - radius) * S;
        corridor.setAttribute("x", String(sweptFrom));
        corridor.setAttribute(
            "width",
            String(
                Math.max(0, Math.min(centreX, X0 + (depth + 2) * S) - sweptFrom)
            )
        );
        const dead = LANCE_SLUG_DAMAGE >= hp;
        for (const { cell, rect } of slice) {
            const at = reachT(cell);
            if (cell.charged && t >= at) {
                setState(rect, dead ? "is-dead" : "is-hit", t - at < 0.18);
            } else if (!cell.charged && cell.reach !== Infinity && t >= at) {
                setState(rect, "is-spared", false);
            } else {
                setState(rect, "", false);
            }
        }
        // Counts so far: per layer for the slice's footer, per column for the
        // face, and the budget the charged crossings have spent.
        const perLayer = new Array<number>(depth).fill(0);
        const perColumn = new Map<string, number>();
        let charged = 0;
        for (const cell of result.cells) {
            if (!cell.charged || t < reachT(cell)) continue;
            charged += 1;
            perLayer[cell.layer] += 1;
            const key = `${cell.x},${cell.y}`;
            perColumn.set(key, (perColumn.get(key) ?? 0) + 1);
        }
        perLayer.forEach((n, layer) => {
            profileText[layer].textContent = String(n);
        });
        for (const column of face) {
            const n = perColumn.get(`${column.x},${column.y}`) ?? 0;
            column.count.textContent = n > 0 ? String(n) : "";
            column.cut.setAttribute(
                "fill-opacity",
                (n > 0 ? 0.18 + 0.62 * (n / depth) : 0).toFixed(2)
            );
            column.cut.setAttribute(
                "class",
                `widget-mark--cut${dead ? "" : " is-hit"}`
            );
        }
        const left = Math.max(0, power - charged * result.cost);
        barFill.setAttribute("width", String((left / power) * BAR.w));
        barText.textContent = `power ${Math.round(left)}`;
        const done = t >= duration() - 0.05;
        verdict.textContent = !done
            ? ""
            : result.taken <
                result.cells.filter((c) => c.reach !== Infinity).length
              ? "POWER SPENT - the corridor stops here"
              : "CLEAN THROUGH - power to spare";
    };

    const transport = makeTransport(duration, renderFrame);
    const onParam = (): void => {
        rebuild();
        transport.seekEnd();
    };
    const radiusControl = control(
        "Rake radius",
        0,
        4,
        0.5,
        radius0,
        (v) =>
            engineMeters(v) +
            (v === 0
                ? " (needle)"
                : v === LANCE_RAKE_RADIUS_CELLS
                  ? " (shipped)"
                  : ""),
        onParam
    );
    const hpControl = control(
        "Cell integrity",
        60,
        480,
        10,
        hp0,
        (v) => `${v} hp${HP_NAMES[v] ? ` (${HP_NAMES[v]})` : ""}`,
        onParam
    );
    const widthControl = control(
        "Block width",
        1,
        7,
        2,
        width0,
        (v) => `${v} across`,
        onParam
    );
    const heightControl = control(
        "Block height",
        1,
        7,
        2,
        height0,
        (v) => `${v} tall`,
        onParam
    );
    const depthControl = control(
        "Block depth",
        1,
        8,
        1,
        depth0,
        (v) => `${v} deep`,
        onParam
    );
    const powerControl = control(
        "Slug power",
        300,
        4800,
        100,
        power0,
        (v) => `${v}${v === LANCE_SLUG_POWER ? " (shipped)" : ""}`,
        onParam
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(radiusControl.row);
    controls.appendChild(powerControl.row);
    controls.appendChild(hpControl.row);
    controls.appendChild(widthControl.row);
    controls.appendChild(heightControl.row);
    controls.appendChild(depthControl.row);

    const stats = el("div", "widget__stats");
    const taken = stat(stats, "cells taken");
    const spent = stat(stats, "power spent");
    const removed = stat(stats, "hull removed");
    const perCycle = stat(stats, `per ${LANCE_CYCLE_SECS} s cycle`);
    const profileRow = el("div", "widget__stats");
    const profile = stat(profileRow, "corridor profile, entry face first");
    const note = el(
        "p",
        "widget__note",
        "The block is the range the game measures this on: the shipped " +
            `${meters(LANCE_RAKE_RADIUS)} rake against a 5 x 5 x 4 wall of ` +
            `${REINFORCED_HULL_HP} hp cells took 28 cells as 9 / 9 / 9 / 1, ` +
            "and the scope replays that exact walk. For scale, a kinetic " +
            `PDC sustains 40 rounds/s x ${KINETIC_PDC_BULLET_DAMAGE} = ` +
            `${Math.round(40 * KINETIC_PDC_BULLET_DAMAGE)} hp/s at ` +
            "1,000 m/s closing, and only at a ninth of the reach."
    );

    host.appendChild(controls);
    host.appendChild(transport.row);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(profileRow);
    host.appendChild(note);
    rebuild();
    if (reducedMotion()) transport.seekEnd();
    else transport.play();
}

// ---- weapon-reach ---------------------------------------------------------

// The engagement ladder: the three weapon families' reaches on one range
// axis with a target cursor, and what each of them can do about a target
// that far out. data-range seeds the cursor; the default is a hostile still
// burning in, past the guns and inside the slug.
function initWeaponReach(host: HTMLElement): void {
    const range0 = numAttr(host, "range", 6000);
    header(
        host,
        "Engagement ladder: who reaches whom",
        "Three weapons on one range axis. Drag the target out and read " +
            "which of them can still touch it, how long the shot takes to " +
            "arrive, and what the other side can do about it while it does."
    );

    const AXIS_MAX = 34000; // meters
    const X0 = 96;
    const X1 = 540;
    const AXIS_Y = 156;
    const px = (m: number): number => X0 + (m / AXIS_MAX) * (X1 - X0);
    const LANES = [
        { name: "PDC", y: 40, reach: PDC_REACH, ext: 0 },
        { name: "RAILGUN", y: 78, reach: LANCE_REACH, ext: 0 },
        {
            name: "TORPEDO",
            y: 116,
            reach: SERPENT_REACH,
            ext: LANCE_TORPEDO_REACH,
        },
    ];

    const svg = svgEl("svg", {
        viewBox: "0 0 560 180",
        role: "img",
        "aria-label":
            "Engagement ladder: three horizontal reach bands on one range " +
            "axis - the PDC's short one, the railgun's long one and the " +
            "torpedoes' longer still - with a cursor at the chosen target " +
            "range showing which of them can touch it.",
    });
    for (const m of [0, 5000, 10000, 15000, 20000, 25000, 30000]) {
        svg.appendChild(
            svgEl("line", {
                x1: String(px(m)),
                y1: "28",
                x2: String(px(m)),
                y2: String(AXIS_Y),
                class: "widget-mark--grid",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(px(m)),
                    y: String(AXIS_Y + 14),
                    "text-anchor": "middle",
                    class: "widget-mark--axis",
                },
                m === 0 ? "0 km" : numText(m / 1000, 0)
            )
        );
    }
    interface LaneMarks {
        band: SVGRectElement;
        dot: SVGCircleElement;
        reach: number;
    }
    const lanes: LaneMarks[] = [];
    for (const lane of LANES) {
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(X0 - 10),
                    y: String(lane.y + 15),
                    "text-anchor": "end",
                    class: "widget-mark--word",
                },
                lane.name
            )
        );
        const band = svgEl("rect", {
            x: String(px(0)),
            y: String(lane.y),
            width: String(px(lane.reach) - px(0)),
            height: "22",
            rx: "2",
            class: "widget-mark--reach",
        });
        svg.appendChild(band);
        if (lane.ext > lane.reach) {
            svg.appendChild(
                svgEl("rect", {
                    x: String(px(lane.reach)),
                    y: String(lane.y),
                    width: String(px(lane.ext) - px(lane.reach)),
                    height: "22",
                    rx: "2",
                    class: "widget-mark--reach is-ext",
                })
            );
        }
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(px(lane.ext || lane.reach) + 6),
                    y: String(lane.y + 15),
                    class: "widget-mark--detail",
                },
                `${meters(lane.ext || lane.reach)}`
            )
        );
        if (lane.ext) {
            svg.appendChild(
                svgEl(
                    "text",
                    {
                        x: String(px(lane.ext)),
                        y: String(lane.y + 33),
                        "text-anchor": "end",
                        class: "widget-mark--detail",
                    },
                    `Serpent ${meters(lane.reach)}, Lance ${meters(lane.ext)}`
                )
            );
        }
        const dot = svgEl("circle", {
            cy: String(lane.y + 11),
            r: "4",
            class: "widget-mark--dot-now",
        });
        svg.appendChild(dot);
        lanes.push({ band, dot, reach: lane.reach });
    }
    const cursor = svgEl("line", {
        y1: "24",
        y2: String(AXIS_Y),
        class: "widget-mark--cursor",
    });
    svg.appendChild(cursor);
    const contact = svgEl("path", {
        class: "widget-mark--contact",
    });
    svg.appendChild(contact);
    const cursorText = svgEl(
        "text",
        { y: "18", "text-anchor": "middle", class: "widget-mark--label-now" },
        ""
    );
    svg.appendChild(cursorText);
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    const stats = el("div", "widget__stack");
    const rows: {
        name: HTMLElement;
        flight: HTMLElement;
        answer: HTMLElement;
    }[] = [];
    const ANSWERS = [
        `nothing: a round cannot be shot down. ${PDC_FIRE_RATE}/s cyclic, ` +
            `${Math.round(sustainedRate({ capacity: PDC_CAPACITY, rate: PDC_FIRE_RATE, delay: PDC_RELOAD_DELAY, amount: PDC_RELOAD_AMOUNT }))}/s sustained`,
        `nothing in flight: the ${LANCE_CHARGE_SECONDS} s charge is the ` +
            `only tell. One corridor per ${LANCE_CYCLE_SECS} s`,
        `point defense: about ${ROUNDS_PER_SERPENT} rounds a Serpent, ` +
            `${ROUNDS_PER_LANCE_TORPEDO} a Lance. Six in the rack`,
    ];
    for (const lane of LANES) {
        const row = el("div", "widget__cell");
        const name = el("b", undefined, lane.name);
        const flight = el("span", "widget__value", "");
        const answer = el("span", undefined, "");
        row.appendChild(name);
        row.appendChild(document.createTextNode(" "));
        row.appendChild(flight);
        row.appendChild(document.createTextNode(" - "));
        row.appendChild(answer);
        stats.appendChild(row);
        rows.push({ name, flight, answer });
    }

    const render = (): void => {
        const range = Number(rangeControl.input.value);
        const ladder = reachLadder(range);
        const x = px(range);
        cursor.setAttribute("x1", String(x));
        cursor.setAttribute("x2", String(x));
        contact.setAttribute(
            "d",
            `M${x - 6},${AXIS_Y + 1} L${x + 6},${AXIS_Y + 1} L${x},${AXIS_Y - 7} Z`
        );
        cursorText.setAttribute("x", String(x));
        cursorText.textContent = `target ${meters(range)}`;
        const flight = (secs: number): string =>
            secs === Infinity
                ? "out of reach"
                : secs < 10
                  ? `${secs.toFixed(2)} s of flight`
                  : `${secs.toFixed(0)} s of flight`;
        // PDC and lance rungs, then the two torpedo types on one row.
        lanes.forEach((lane, i) => {
            const live = range <= lane.reach;
            lane.band.setAttribute(
                "class",
                `widget-mark--reach${live ? " is-live" : ""}`
            );
            lane.dot.setAttribute("cx", String(x));
            lane.dot.setAttribute(
                "class",
                live ? "widget-mark--dot-now" : "widget-mark--dot-old"
            );
            rows[i].answer.textContent = ANSWERS[i];
        });
        rows[0].flight.textContent = flight(ladder[0].flightSecs);
        rows[1].flight.textContent = flight(ladder[1].flightSecs);
        rows[2].flight.textContent =
            ladder[2].flightSecs === Infinity &&
            ladder[3].flightSecs === Infinity
                ? "out of reach"
                : `${flight(ladder[3].flightSecs).replace(" of flight", "")} Lance, ` +
                  `${flight(ladder[2].flightSecs).replace(" of flight", "")} Serpent`;
    };
    const rangeControl = control(
        "Target range",
        500,
        34000,
        500,
        range0,
        (v) => meters(v),
        render
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(rangeControl.row);
    const note = el(
        "p",
        "widget__note",
        "Reach is never an authored number: it is muzzle speed times how " +
            "long the round lives, and a torpedo's is the speed it settles " +
            "at along the line over the bay's lifetime. Enemy ships " +
            "close to about 1 km and fight there, inside everyone's " +
            "guns; between a gun's 2 km and the slug's 18 km only the " +
            "railgun and a torpedo reach, and the slug gets there in " +
            "about a second where the torpedo takes tens of them."
    );
    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(note);
    render();
}

// ---- v0.13.0: the sound board --------------------------------------------

// One cue of the re-recorded set, as `assets/base/sounds/README.md` and
// `assets/sounds/README.md` describe it: the file, and the event it is
// authored on. The files are copied verbatim from the game's asset tree into
// `web/src/assets/sounds/` (mono 44.1 kHz PCM, peak -3 dBFS), so what the
// board plays is byte-for-byte what the game plays.
interface SoundCue {
    file: string;
    on: string;
    loop?: boolean;
    // The v0.12.0 recording of the same event ships beside the new one under
    // `assets/sounds/v0120/`, for the ear to compare. Only cues whose file
    // existed at that tag, and every one of those was re-recorded.
    before?: boolean;
}

interface SoundFamily {
    title: string;
    hint: string;
    cues: SoundCue[];
}

// A loop cue is auditioned for a few seconds rather than forever.
const SOUND_LOOP_AUDITION_SECS = 4;

export const SOUND_FAMILIES: Record<string, SoundFamily> = {
    guns: {
        title: "The guns and their machinery",
        hint: "World cues on another ship, hull cues on your own: your guns never attenuate or pan. Heavy to light, the guns are separated by pitch, not decoration.",
        cues: [
            {
                file: "turret_fire",
                before: true,
                on: "PDC gatling - one muzzle at 100 rounds a second; the cue holds twenty, the rate a round is shaped against",
            },
            {
                file: "pdc_twin_fire",
                on: "twin PDC - two muzzles at half the rate each",
            },
            {
                file: "dry_fire",
                before: true,
                on: "a turret with an empty magazine: the gun's own click",
            },
            {
                file: "pdc_stow_open",
                on: "the PDC housing rising out of its pit",
            },
            {
                file: "pdc_stow_close",
                on: "the lids sliding shut over it",
            },
            { file: "bay_door", on: "the bay's muzzle iris, either direction" },
            {
                file: "railgun_charge",
                on: "the capacitor bank filling - driven up in gain and rate as the charge fills",
                loop: true,
            },
            { file: "railgun_fire", on: "the discharge" },
            {
                file: "railgun_reload",
                on: "the shell re-chambered, twelve seconds after",
            },
        ],
    },
    ordnance: {
        title: "Ordnance, impacts and destruction",
        hint: "A hit is named by the round AND by what it struck. The impact table looks up (damage type, material) and falls back once to the type's default row.",
        cues: [
            {
                file: "torpedo_launch",
                before: true,
                on: "a torpedo kicked out of its tube",
            },
            { file: "torpedo_detonate", on: "the warhead going off" },
            {
                file: "impact",
                before: true,
                on: "a Kinetic round on a hull - the default row",
            },
            {
                file: "impact_rock",
                on: "a Kinetic round on stone - one row per asteroid kind",
            },
            { file: "impact_pierce", on: "a penetrator through plate" },
            {
                file: "impact_explosive",
                on: "a warhead's pressure on a surface",
            },
            { file: "explosion", before: true, on: "a section going up" },
            { file: "destroy_rock", on: "an asteroid breaking" },
            {
                file: "destroy_ship",
                on: "a hull letting go, on the structural-collapse edge",
            },
        ],
    },
    drives: {
        title: "The drives, told apart by pitch",
        hint: "Three drives, three fundamentals: 34, 52 and 78 Hz from capital to basic to vector. Pitch is what survives a firefight, so it is the one thing that separates them.",
        cues: [
            {
                file: "thruster_capital_loop",
                on: "the 5x5x3 capital drive at 34 Hz",
                loop: true,
            },
            {
                file: "thruster_loop",
                before: true,
                on: "the basic thruster at 52 Hz",
                loop: true,
            },
            {
                file: "thruster_vector_loop",
                on: "the 3x3x2 vector drive at 78 Hz",
                loop: true,
            },
            {
                file: "rcs_loop",
                before: true,
                on: "the controller's RCS jets",
                loop: true,
            },
        ],
    },
    avionics: {
        title: "The cockpit, talking",
        hint: "Every one of these is authored on the flight computer, because knowing any of it is a sensor capability. A ship built without a controller flies blind and gets no warnings at all.",
        cues: [
            { file: "lock_on", before: true, on: "a lock taken" },
            {
                file: "lock_off",
                before: true,
                on: "a lock lost - the log says why",
            },
            { file: "radar_deny", before: true, on: "a radar pick refused" },
            {
                file: "radar_retarget",
                before: true,
                on: "the radar moved to another contact",
            },
            { file: "safety_on", before: true, on: "weapons safe" },
            {
                file: "ammo_dry",
                on: "a magazine run dry - the gauge behind the gun's own click",
            },
            { file: "warn_lock", on: "a hostile's lock arriving on you" },
            { file: "warn_hull", on: "the hull dropping past thirty percent" },
        ],
    },
    interface: {
        title: "The menus and the editor answer",
        hint: "Engine chrome on the Interface route: never positional, never attenuated. Written to join the command terminal's ten cues, which are the one family this release left alone.",
        cues: [
            { file: "menu_focus", on: "the cursor arriving on an item" },
            { file: "menu_select", before: true, on: "a button pressed" },
            { file: "menu_back", on: "a menu dismissed" },
            { file: "ui_toggle", before: true, on: "a setting changing state" },
            { file: "ui_tick", on: "a slider passing a detent" },
            { file: "objective_new", before: true, on: "an objective posted" },
            {
                file: "objective_complete",
                before: true,
                on: "an objective completed",
            },
            { file: "objective_fail", on: "a scenario lost" },
            { file: "comms_line", on: "a comms line opening" },
            { file: "editor_place", on: "a part placed" },
            { file: "editor_remove", on: "a part removed" },
            { file: "editor_rotate", on: "the ghost's pose moved" },
            {
                file: "editor_deny",
                on: "an illegal placement refused - rhymes with radar_deny on purpose",
            },
        ],
    },
};

// The site root the brand link points at (basePath with a trailing slash),
// derived the way site.ts derives it for the figures, so a widget can name
// an asset under `assets/` from any page depth or deploy subpath.
function siteBase(): string {
    const brand = document.querySelector<HTMLAnchorElement>(
        ".site-header__brand"
    );
    if (!brand) return "/";
    const root = new URL(brand.href, window.location.origin).pathname.replace(
        /\/+$/,
        ""
    );
    return root === "" ? "/" : root + "/";
}

// Peak envelope of a decoded cue in `bins` columns, each 0..1 of the cue's
// loudest sample, so a quiet tail still shows its shape.
export function wavePeaks(samples: Float32Array, bins: number): number[] {
    const peaks: number[] = [];
    if (samples.length === 0 || bins <= 0) return peaks;
    const width = samples.length / bins;
    let loudest = 0;
    for (let i = 0; i < bins; i += 1) {
        const start = Math.floor(i * width);
        const end = Math.min(samples.length, Math.floor((i + 1) * width));
        let peak = 0;
        for (let j = start; j < end; j += 1) {
            const v = Math.abs(samples[j]);
            if (v > peak) peak = v;
        }
        peaks.push(peak);
        if (peak > loudest) loudest = peak;
    }
    return loudest > 0 ? peaks.map((p) => p / loudest) : peaks;
}

// The mirrored envelope as one SVG path over a `w` x `h` box: the top edge
// left to right, the bottom edge back, closed. A flat cue draws a hairline
// rather than nothing.
export function wavePath(peaks: number[], w: number, h: number): string {
    if (peaks.length === 0) return `M0,${h / 2} L${w},${h / 2}`;
    const mid = h / 2;
    const dx = w / peaks.length;
    const top = peaks.map(
        (p, i) =>
            `L${(i * dx).toFixed(1)},${(mid - Math.max(0.6, p * mid)).toFixed(1)}`
    );
    const bottom = peaks
        .map(
            (p, i) =>
                `L${((i + 1) * dx).toFixed(1)},${(mid + Math.max(0.6, p * mid)).toFixed(1)}`
        )
        .reverse();
    return `M0,${mid} ${top.join(" ")} L${w},${mid} ${bottom.join(" ")} Z`;
}

// One AudioContext for every board on the page. Created lazily and left
// suspended until a key is pressed: decoding works on a suspended context,
// and a browser refuses to start one before a gesture anyway.
let soundContext: AudioContext | null = null;
function audioContext(): AudioContext | null {
    if (soundContext) return soundContext;
    const Ctor = window.AudioContext;
    if (typeof Ctor !== "function") return null;
    soundContext = new Ctor();
    return soundContext;
}

const WAVE_W = 240;
const WAVE_H = 36;
const WAVE_BINS = 120;

interface SoundRow {
    cue: SoundCue;
    row: HTMLElement;
    key: HTMLButtonElement;
    beforeKey: HTMLButtonElement | null;
    hot: SVGRectElement;
    cursor: SVGLineElement;
    base: SVGPathElement;
    played: SVGPathElement;
    duration: HTMLElement;
    buffer: AudioBuffer | null;
    beforeBuffer: AudioBuffer | null;
    // The drawn envelopes, so a row can swap to the old cue's while it plays
    // and back to the new one's when it stops.
    path: string;
    beforePath: string;
}

// Where a cue's file is served from: the board's copy of the game's own
// file, or the v0.12.0 recording of the same event beside it.
export function soundCueUrl(
    base: string,
    file: string,
    before: boolean
): string {
    return `${base}assets/sounds/${before ? "v0120/" : ""}${file}.wav`;
}

function initSoundBoard(host: HTMLElement): void {
    const familyKey = host.dataset.family ?? "";
    const family = SOUND_FAMILIES[familyKey];
    if (!family) {
        host.appendChild(
            el("p", "widget__note", `No sound family named "${familyKey}".`)
        );
        return;
    }
    header(host, family.title, family.hint);

    const ctx = audioContext();
    const base = siteBase();
    const list = el("div", "widget__sounds");
    const rows: SoundRow[] = [];
    let playing: {
        row: SoundRow;
        source: AudioBufferSourceNode;
        startedAt: number;
        raf: number;
    } | null = null;

    const stop = (): void => {
        if (!playing) return;
        const { row, source, raf } = playing;
        playing = null;
        if (raf) cancelAnimationFrame(raf);
        try {
            source.stop();
        } catch {
            // Already ended.
        }
        row.row.classList.remove("is-playing", "is-before");
        row.key.textContent = "PLAY";
        row.key.setAttribute("aria-pressed", "false");
        if (row.beforeKey) {
            row.beforeKey.textContent = "v0.12.0";
            row.beforeKey.setAttribute("aria-pressed", "false");
        }
        row.base.setAttribute("d", row.path);
        row.played.setAttribute("d", row.path);
        row.hot.setAttribute("width", "0");
        row.cursor.setAttribute("x1", "0");
        row.cursor.setAttribute("x2", "0");
        row.cursor.classList.remove("is-live");
    };

    const play = (row: SoundRow, before: boolean): void => {
        const buffer = before ? row.beforeBuffer : row.buffer;
        if (!ctx || !buffer) return;
        stop();
        void ctx.resume();
        const source = ctx.createBufferSource();
        source.buffer = buffer;
        source.loop = Boolean(row.cue.loop);
        source.connect(ctx.destination);
        const length = buffer.duration;
        const audition = row.cue.loop ? SOUND_LOOP_AUDITION_SECS : length;
        source.start();
        if (row.cue.loop) source.stop(ctx.currentTime + audition);
        const startedAt = ctx.currentTime;
        row.row.classList.add("is-playing");
        if (before && row.beforeKey) {
            row.row.classList.add("is-before");
            row.base.setAttribute("d", row.beforePath);
            row.played.setAttribute("d", row.beforePath);
            row.beforeKey.textContent = "STOP";
            row.beforeKey.setAttribute("aria-pressed", "true");
        } else {
            row.key.textContent = "STOP";
            row.key.setAttribute("aria-pressed", "true");
        }
        row.cursor.classList.add("is-live");
        const sweep = (): void => {
            if (!playing || playing.row !== row) return;
            const elapsed = ctx.currentTime - startedAt;
            if (elapsed >= audition) {
                stop();
                return;
            }
            // A loop's cursor laps the wave; a one-shot's crosses it once.
            const t = (elapsed % length) / length;
            const x = (t * WAVE_W).toFixed(1);
            row.hot.setAttribute("width", x);
            row.cursor.setAttribute("x1", x);
            row.cursor.setAttribute("x2", x);
            playing.raf = requestAnimationFrame(sweep);
        };
        playing = { row, source, startedAt, raf: 0 };
        source.addEventListener("ended", () => {
            if (playing && playing.source === source) stop();
        });
        if (reducedMotion()) {
            row.hot.setAttribute("width", String(WAVE_W));
        } else {
            playing.raf = requestAnimationFrame(sweep);
        }
    };

    for (const cue of family.cues) {
        const row = el("div", "widget__sound");
        const keys = el("div", "widget__sound-keys");
        const key = el("button", "widget__btn widget__sound-key", "PLAY");
        key.type = "button";
        key.setAttribute("aria-pressed", "false");
        key.setAttribute("aria-label", `Play ${cue.file}`);
        keys.appendChild(key);
        let beforeKey: HTMLButtonElement | null = null;
        if (cue.before) {
            beforeKey = el(
                "button",
                "widget__btn widget__sound-key widget__sound-key--before",
                "v0.12.0"
            );
            beforeKey.type = "button";
            beforeKey.setAttribute("aria-pressed", "false");
            beforeKey.setAttribute(
                "aria-label",
                `Play the v0.12.0 recording of ${cue.file}`
            );
            beforeKey.title = "The same event's recording in v0.12.0";
            keys.appendChild(beforeKey);
        }
        const text = el("div", "widget__sound-text");
        const name = el("span", "widget__sound-name", cue.file);
        if (cue.loop) {
            name.appendChild(el("span", "widget__sound-loop", "loop"));
        }
        text.appendChild(name);
        text.appendChild(el("span", "widget__sound-on", cue.on));
        const svg = svgEl("svg", {
            class: "widget__sound-wave",
            viewBox: `0 0 ${WAVE_W} ${WAVE_H}`,
            preserveAspectRatio: "none",
            "aria-hidden": "true",
        });
        const clipId = `wave-${familyKey}-${cue.file}`;
        const clip = svgEl("clipPath", { id: clipId });
        const hot = svgEl("rect", {
            x: "0",
            y: "0",
            width: "0",
            height: String(WAVE_H),
        });
        clip.appendChild(hot);
        const defs = svgEl("defs", {});
        defs.appendChild(clip);
        svg.appendChild(defs);
        const flat = wavePath([], WAVE_W, WAVE_H);
        const basePath = svgEl("path", { class: "wave-base", d: flat });
        const playedPath = svgEl("path", {
            class: "wave-hot",
            d: flat,
            "clip-path": `url(#${clipId})`,
        });
        const cursor = svgEl("line", {
            class: "wave-cursor",
            x1: "0",
            x2: "0",
            y1: "0",
            y2: String(WAVE_H),
        });
        svg.appendChild(basePath);
        svg.appendChild(playedPath);
        svg.appendChild(cursor);
        const duration = el("span", "widget__sound-dur", "--");
        row.appendChild(keys);
        row.appendChild(svg);
        row.appendChild(duration);
        row.appendChild(text);
        list.appendChild(row);
        const entry: SoundRow = {
            cue,
            row,
            key,
            beforeKey,
            hot,
            cursor,
            base: basePath,
            played: playedPath,
            duration,
            buffer: null,
            beforeBuffer: null,
            path: flat,
            beforePath: flat,
        };
        rows.push(entry);
        const isPlaying = (before: boolean): boolean =>
            playing?.row === entry &&
            entry.row.classList.contains("is-before") === before;
        key.addEventListener("click", () => {
            if (isPlaying(false)) stop();
            else play(entry, false);
        });
        beforeKey?.addEventListener("click", () => {
            if (isPlaying(true)) stop();
            else play(entry, true);
        });
    }
    host.appendChild(list);

    if (!ctx) {
        host.appendChild(
            el(
                "p",
                "widget__note",
                "This browser has no Web Audio, so the board cannot play. The files are the game's own: assets/base/sounds/ and assets/sounds/ in the repository."
            )
        );
        for (const row of rows) {
            row.key.disabled = true;
            if (row.beforeKey) row.beforeKey.disabled = true;
        }
        return;
    }

    // Decode a family's cues only once the board is on screen: ~400 KB of
    // PCM per family is not a cost every reader of the post should pay.
    let loaded = false;
    const load = (): void => {
        if (loaded) return;
        loaded = true;
        const decode = (url: string): Promise<AudioBuffer> =>
            fetch(url)
                .then((res) => {
                    if (!res.ok) throw new Error(`${res.status} ${url}`);
                    return res.arrayBuffer();
                })
                .then((bytes) => ctx.decodeAudioData(bytes));
        const envelope = (buffer: AudioBuffer): string =>
            wavePath(
                wavePeaks(buffer.getChannelData(0), WAVE_BINS),
                WAVE_W,
                WAVE_H
            );
        for (const row of rows) {
            decode(soundCueUrl(base, row.cue.file, false))
                .then((buffer) => {
                    row.buffer = buffer;
                    row.path = envelope(buffer);
                    row.base.setAttribute("d", row.path);
                    row.played.setAttribute("d", row.path);
                    row.duration.textContent = `${buffer.duration.toFixed(2)} s`;
                    row.row.classList.add("is-ready");
                })
                .catch(() => {
                    row.duration.textContent = "missing";
                    row.key.disabled = true;
                    row.row.classList.add("is-missing");
                });
            const beforeKey = row.beforeKey;
            if (!beforeKey) continue;
            decode(soundCueUrl(base, row.cue.file, true))
                .then((buffer) => {
                    row.beforeBuffer = buffer;
                    row.beforePath = envelope(buffer);
                    beforeKey.title = `The same event in v0.12.0: ${buffer.duration.toFixed(2)} s`;
                })
                .catch(() => {
                    beforeKey.disabled = true;
                });
        }
    };
    if ("IntersectionObserver" in window) {
        const observer = new IntersectionObserver(
            (entries) => {
                if (entries.some((entry) => entry.isIntersecting)) {
                    load();
                    observer.disconnect();
                }
            },
            { rootMargin: "200px 0px" }
        );
        observer.observe(host);
    } else {
        load();
    }
}

// ---- v0.13.0: shared key row ----------------------------------------------

// A row of radio keys: one lit at a time, and the word on the face carries
// the state (the class only tints).
function keyRow(
    labels: string[],
    initial: number,
    onPick: (index: number) => void
): { row: HTMLElement; set: (index: number) => void } {
    const row = el("div", "widget__keys");
    const buttons: HTMLButtonElement[] = [];
    const set = (index: number): void => {
        for (const [other, button] of buttons.entries()) {
            const on = other === index;
            button.classList.toggle("is-on", on);
            button.setAttribute("aria-pressed", String(on));
        }
    };
    for (const [index, label] of labels.entries()) {
        const button = el("button", "widget__btn", label);
        button.type = "button";
        button.addEventListener("click", () => {
            set(index);
            onPick(index);
        });
        buttons.push(button);
        row.appendChild(button);
    }
    set(initial);
    return { row, set };
}

// The `points` of a small arrowhead at `(x, y)` pointing along `(dx, dy)`.
function arrowPoints(x: number, y: number, dx: number, dy: number): string {
    const length = Math.hypot(dx, dy) || 1;
    const ux = dx / length;
    const uy = dy / length;
    return [
        [x, y],
        [x - ux * 9 + uy * 4, y - uy * 9 - ux * 4],
        [x - ux * 9 - uy * 4, y - uy * 9 + ux * 4],
    ]
        .map(([px, py]) => `${px.toFixed(1)},${py.toFixed(1)}`)
        .join(" ");
}

// ---- v0.13.0: the gun shoves the ship -------------------------------------

// The lance's recoil is one raw impulse per shot, in the register a thruster's
// per-tick magnitude uses (railgun.rs; the shipped lance is
// built by `railgun_lance_prototype` and the impulse is hardcoded in it rather
// than taken from the spec, railgun.rs), applied at the MUZZLE
// along minus the bore direction with `apply_linear_impulse_at_point`
// (railgun_section/firing.rs:222-232), so the lever arm from the balance point
// to the muzzle is what turns the hull. The muzzle is the lance's brake face,
// half the part forward of its centre (railgun.rs, `muzzle_offset =
// NEG_Z * LANCE_CELLS.z / 2`), and the lance is a 1x1x3 box (railgun.rs).
// Engine register throughout: mass is box volume (every part here has
// density 1), the impulse is mass x world units per second, and only the
// readout converts.
export const LANCE_RECOIL_IMPULSE = 45; // railgun.rs
// The mount slides across the interceptor's BALANCE line, which is read off
// the cells and not assumed to be the centreline: "on the axis" has to mean
// a muzzle with no lever arm at all.
const LANCE_BALANCE_X = hullState(INTERCEPTOR_CELLS).centerOfMass[0];
// Where the widget's lance stands on the interceptor: its centre, with the
// part bolted to the forward face of the foremost deck cell in the column
// `x` falls in. The hull is a dart, so that face steps aft as the mount
// slides out along the leading edge; a fixed station would leave an off-axis
// lance hanging in space beside the nose.
function lanceMountZ(x: number): number {
    let face = Infinity;
    for (const part of INTERCEPTOR_CELLS) {
        if (part.center[1] !== 0) continue;
        if (Math.abs(part.center[0] - x) > part.size[0] / 2) continue;
        face = Math.min(face, part.center[2] - part.size[2] / 2);
    }
    return face - RAILGUN_LANCE.cells[2] / 2;
}

export interface RecoilKick {
    /** Hull mass, engine units (box volume), lance included. */
    mass: number;
    /** The balance point, build-grid cells from the interceptor's origin. */
    balance: Vec3T;
    /** Yaw inertia about the vertical axis through the balance point. */
    yawInertia: number;
    /** Lateral lever arm from the balance point to the muzzle, meters. */
    leverArm: number;
    /** The straight-back kick, m/s. */
    push: number;
    /** The yaw the lever arm adds, deg/s; positive swings the bow to the
     * side the gun is on. */
    yaw: number;
}

// One shot from a lance mounted `offsetCells` off the interceptor's
// centreline, on a hull `massScale` times the interceptor's mass with the same shape (so its
// inertia scales with it). Pure, so the test can pin it.
export function railgunRecoil(offsetCells: number, massScale = 1): RecoilKick {
    const lance = cell(
        "lance",
        LANCE_BALANCE_X + offsetCells,
        0,
        lanceMountZ(LANCE_BALANCE_X + offsetCells),
        RAILGUN_LANCE,
        "lance"
    );
    const parts = [...INTERCEPTOR_CELLS, lance];
    const state = hullState(parts);
    const com = state.centerOfMass;
    // Only the yaw component of the tensor `hullState` builds: each box's own
    // moment about its vertical axis plus its offset from the balance point.
    let yawInertia = 0;
    for (const part of parts) {
        const [a, b, c] = part.size;
        const m = a * b * c;
        const dx = part.center[0] - com[0];
        const dz = part.center[2] - com[2];
        yawInertia += (m * (a * a + c * c)) / 12 + m * (dx * dx + dz * dz);
    }
    const mass = state.mass * massScale;
    yawInertia *= massScale;
    // The impulse points aft, so only the muzzle's lateral offset from the
    // balance point makes a moment about the yaw axis: |tau| = r_x * J.
    const armU = lance.center[0] - com[0];
    return {
        mass,
        balance: com,
        yawInertia,
        leverArm: armU * METERS_PER_UNIT,
        push: (LANCE_RECOIL_IMPULSE / mass) * METERS_PER_UNIT,
        yaw: ((LANCE_RECOIL_IMPULSE * armU) / yawInertia) * (180 / Math.PI),
    };
}

function initRailgunRecoil(host: HTMLElement): void {
    header(
        host,
        "Recoil scope: where the shove lands",
        `One shot is ${LANCE_RECOIL_IMPULSE} of impulse at the muzzle, aft ` +
            "along the bore. On the axis that is a straight kick; off it, " +
            "the lever arm from the balance point to the muzzle turns the " +
            "hull as well. Slide the mount out along the Interceptor's " +
            "leading edge."
    );

    const controls = el("div", "widget__controls");
    const offset = control(
        "lance mount",
        -3,
        3,
        1,
        0,
        (v) =>
            v === 0
                ? "on the axis"
                : `${meters(Math.abs(v) * METERS_PER_UNIT)} to ${v > 0 ? "starboard" : "port"}`,
        () => update()
    );
    const massScale = control(
        "hull mass",
        1,
        8,
        0.5,
        1,
        (v) => `x${v} the interceptor`,
        () => update()
    );
    controls.appendChild(offset.row);
    controls.appendChild(massScale.row);

    // Top-down: x across, z down the screen with the bow up.
    const S = 20;
    const CX = 190;
    // The on-axis lance reaches 7.5 cells ahead of the origin, so the origin
    // sits low enough to keep its muzzle on the glass.
    const CY = 204;
    const svg = svgEl("svg", {
        viewBox: "0 0 560 300",
        role: "img",
        "aria-label":
            "Top-down outline of the interceptor with a lance on its bow, the " +
            "recoil arrow at the muzzle and the yaw arc it makes about the " +
            "balance point.",
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    svg.appendChild(
        svgEl(
            "text",
            { x: "16", y: "22", class: "widget-mark--word" },
            "TOP VIEW, BOW UP"
        )
    );
    svg.appendChild(
        svgEl("line", {
            x1: String(CX),
            y1: "30",
            x2: String(CX),
            y2: "290",
            class: "widget-mark--ray",
        })
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(CX + 6),
                y: "288",
                class: "widget-mark--detail",
            },
            "centreline"
        )
    );
    const hullGroup = svgEl("g", {});
    svg.appendChild(hullGroup);
    // Draw the hull once: the deck footprint is the same under every offset.
    const drawn = [...INTERCEPTOR_CELLS].sort(
        (a, b) => a.center[1] - b.center[1]
    );
    for (const part of drawn) {
        hullGroup.appendChild(
            svgEl("rect", {
                x: String(CX + (part.center[0] - part.size[0] / 2) * S + 0.5),
                y: String(CY + (part.center[2] - part.size[2] / 2) * S + 0.5),
                width: String(part.size[0] * S - 1),
                height: String(part.size[2] * S - 1),
                class: "widget-mark--section",
            })
        );
    }
    const lanceRect = svgEl("rect", {
        width: String(S - 1),
        height: String(3 * S - 1),
        class: "widget-mark--section is-hit",
    });
    svg.appendChild(lanceRect);
    const comDot = svgEl("circle", { r: "4", class: "widget-mark--dot-now" });
    const kickLine = svgEl("line", { class: "widget-mark--plume" });
    const kickHead = svgEl("polygon", { class: "widget-mark--slug" });
    const yawArc = svgEl("path", { class: "widget-mark--now" });
    const yawHead = svgEl("polygon", { class: "widget-mark--ship" });
    const armLine = svgEl("line", { class: "widget-mark--gate" });
    svg.appendChild(armLine);
    svg.appendChild(kickLine);
    svg.appendChild(kickHead);
    svg.appendChild(yawArc);
    svg.appendChild(yawHead);
    svg.appendChild(comDot);
    const kickLabel = svgEl(
        "text",
        { x: "400", y: "120", class: "widget-mark--label-now" },
        ""
    );
    const yawLabel = svgEl(
        "text",
        { x: "400", y: "140", class: "widget-mark--label-now" },
        ""
    );
    const armLabel = svgEl(
        "text",
        { x: "400", y: "160", class: "widget-mark--label-gate" },
        ""
    );
    svg.appendChild(kickLabel);
    svg.appendChild(yawLabel);
    svg.appendChild(armLabel);

    const stats = el("div", "widget__stats");
    const pushStat = stat(stats, "push");
    const yawStat = stat(stats, "yaw");
    const armStat = stat(stats, "lever arm");
    const massStat = stat(stats, "hull mass");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const cells = Number(offset.input.value);
        const scale = Number(massScale.input.value);
        const kick = railgunRecoil(cells, scale);
        const comX = CX + kick.balance[0] * S;
        const comY = CY + kick.balance[2] * S;
        const muzzleX = CX + (LANCE_BALANCE_X + cells) * S;
        const muzzleY = CY + (lanceMountZ(LANCE_BALANCE_X + cells) - 1.5) * S;
        lanceRect.setAttribute("x", String(muzzleX - 0.5 * S + 0.5));
        lanceRect.setAttribute("y", String(muzzleY + 0.5));
        comDot.setAttribute("cx", comX.toFixed(1));
        comDot.setAttribute("cy", comY.toFixed(1));
        // The kick: aft from the muzzle, 6 px per m/s, capped on the glass.
        const kickPx = Math.min(120, kick.push * 6);
        kickLine.setAttribute("x1", String(muzzleX));
        kickLine.setAttribute("y1", String(muzzleY));
        kickLine.setAttribute("x2", String(muzzleX));
        kickLine.setAttribute("y2", (muzzleY + kickPx).toFixed(1));
        kickHead.setAttribute(
            "points",
            arrowPoints(muzzleX, muzzleY + kickPx, 0, 1)
        );
        // The lever arm: from the balance point straight across to the bore.
        armLine.setAttribute("x1", comX.toFixed(1));
        armLine.setAttribute("y1", comY.toFixed(1));
        armLine.setAttribute("x2", String(muzzleX));
        armLine.setAttribute("y2", comY.toFixed(1));
        // The yaw arc about the balance point: one degree of sweep per deg/s,
        // starting from the bow and swinging toward the gun's side.
        const sweep = Math.max(-150, Math.min(150, kick.yaw));
        const R = 70;
        const a0 = -Math.PI / 2;
        const a1 = a0 + (sweep * Math.PI) / 180;
        const x0 = comX + R * Math.cos(a0);
        const y0 = comY + R * Math.sin(a0);
        const x1 = comX + R * Math.cos(a1);
        const y1 = comY + R * Math.sin(a1);
        if (Math.abs(sweep) < 0.5) {
            yawArc.setAttribute("d", "");
            yawHead.setAttribute("points", "");
        } else {
            yawArc.setAttribute(
                "d",
                `M${x0.toFixed(1)},${y0.toFixed(1)} A${R},${R} 0 0 ${sweep > 0 ? 1 : 0} ${x1.toFixed(1)},${y1.toFixed(1)}`
            );
            const dir = sweep > 0 ? 1 : -1;
            yawHead.setAttribute(
                "points",
                arrowPoints(x1, y1, -Math.sin(a1) * dir, Math.cos(a1) * dir)
            );
        }
        const side = cells > 0 ? "starboard" : "port";
        kickLabel.textContent = `push ${metersPerSec(kick.push, 1)} aft`;
        yawLabel.textContent =
            Math.abs(kick.yaw) < 0.05
                ? "yaw none"
                : `yaw ${Math.abs(kick.yaw).toFixed(1)} deg/s to ${side}`;
        armLabel.textContent =
            cells === 0
                ? "lever arm 0 m"
                : `lever arm ${meters(Math.abs(kick.leverArm), 1)}`;
        pushStat.textContent = metersPerSec(kick.push, 1);
        yawStat.textContent =
            Math.abs(kick.yaw) < 0.05
                ? "0 deg/s"
                : `${Math.abs(kick.yaw).toFixed(1)} deg/s ${side}`;
        armStat.textContent = meters(Math.abs(kick.leverArm), 1);
        massStat.textContent = kick.mass.toFixed(2);
        readout.classList.remove("is-warn", "is-fault");
        if (cells === 0) {
            readout.textContent =
                `ON THE AXIS. ${LANCE_RECOIL_IMPULSE} of impulse into a hull of ` +
                `mass ${kick.mass.toFixed(2)}: ${metersPerSec(kick.push, 1)} straight ` +
                "back and no yaw at all, because the muzzle sits on the line " +
                "through the balance point. This is why a generated ship seats " +
                "its bow gun on the keel.";
        } else {
            readout.classList.add("is-warn");
            readout.textContent =
                `OFF THE AXIS by ${meters(Math.abs(kick.leverArm), 1)}. The same ` +
                `shove, ${metersPerSec(kick.push, 1)} back - plus ` +
                `${Math.abs(kick.yaw).toFixed(1)} deg/s of yaw to ${side}, because ` +
                "the impulse lands at the muzzle and the muzzle is that far " +
                "off the balance point. A hand-built hull that bolts a lance " +
                "to a flank gets this every shot.";
        }
        // A heavier hull of the same shape scales mass and inertia together,
        // so the push and the yaw fall by the same factor.
        readout.textContent +=
            scale === 1
                ? ""
                : ` At x${scale} the mass both figures are a ${(1 / scale).toFixed(2)} of the interceptor's.`;
    };

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "The hull is the Interceptor of the drydock figures with a " +
                "1x1x3 lance bolted ahead of its bow. Mass is box volume at " +
                "density 1, as avian measures it, and the yaw inertia sums each box's own " +
                "moment and its offset from the balance point - the same " +
                "tensor the turn scopes use, taken about the vertical axis " +
                "only. The mass fader keeps the shape and scales both."
        )
    );
    update();
}

// ---- v0.13.0: cover breaks a lock -----------------------------------------

// The lock's line of sight is ONE ray, cast from the scanner to the body it
// would hold, exactly as long as the gap between them, and solid: a ray that
// starts inside cover is inside cover (input/targeting/occlusion.rs:47-71).
// Anything wearing `RadarOccluder` on the line stops it, except the two ends
// themselves (`stops_radar_between`, occlusion.rs:79-87). The AI's acquisition
// asks the same question of the same world (module docs), which is why the
// hostile's lock on you breaks under the same rock.
//
// The scene is the game file's own fixture, in meters: a contact 400 u out
// behind a 50 u rock at 200 u
// (`a_rock_between_the_ship_and_a_contact_stops_the_radar`,
// occlusion.rs:179-187 - a TEST, and named as one, because the ray itself
// carries no distance of its own).
export const OCCLUSION_CONTACT_RANGE = 4000;

// How far the segment a-b passes from the surface of a circle of radius `r`
// at `c`, meters: negative once the rock stands on the line. The closest
// point is taken on the SEGMENT, so a rock beyond the contact is no cover and
// a scanner standing inside a rock is blind.
export function segmentClearance(
    ax: number,
    ay: number,
    bx: number,
    by: number,
    cx: number,
    cy: number,
    r: number
): number {
    const dx = bx - ax;
    const dy = by - ay;
    const len2 = dx * dx + dy * dy;
    const t =
        len2 > 0 ? clamp(((cx - ax) * dx + (cy - ay) * dy) / len2, 0, 1) : 0;
    return Math.hypot(ax + t * dx - cx, ay + t * dy - cy) - r;
}

function initLockOcclusion(host: HTMLElement): void {
    header(
        host,
        "Sightline scope: one ray, both ways",
        `A contact ${kilometers(OCCLUSION_CONTACT_RANGE, 0)} out, a rock you can ` +
            "drag across the line. The lock is a radio link and rock stops " +
            "radio: the moment the ray from the scanner to the contact touches " +
            "the rock, the lock breaks. Their ray to you is the same line."
    );

    const controls = el("div", "widget__controls");
    const along = control(
        "rock along the line",
        0,
        4800,
        50,
        2000,
        (v) => meters(v),
        () => update()
    );
    const across = control(
        "rock across the line",
        -1000,
        1000,
        25,
        650,
        (v) =>
            v === 0
                ? "on the line"
                : `${meters(Math.abs(v))} ${v > 0 ? "below" : "above"}`,
        () => update()
    );
    const radius = control(
        "rock radius",
        50,
        1000,
        10,
        500,
        (v) => meters(v),
        () => update()
    );
    controls.appendChild(along.row);
    controls.appendChild(across.row);
    controls.appendChild(radius.row);

    // 0.1 px per meter: the scanner at x = 40, the contact 400 px out.
    const PX = 0.1;
    const SX = 40;
    const CY = 130;
    const TX = SX + OCCLUSION_CONTACT_RANGE * PX;
    const svg = svgEl("svg", {
        viewBox: "0 0 560 260",
        role: "img",
        "aria-label":
            "A scanner on the left, a contact on the right, the ray between " +
            "them and a rock that can be dragged across it; the ray turns red " +
            "and dashed when the rock stands on it.",
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    for (let km = 1; km <= 5; km += 1) {
        const x = SX + km * 1000 * PX;
        svg.appendChild(
            svgEl("line", {
                x1: String(x),
                y1: "20",
                x2: String(x),
                y2: "240",
                class: "widget-mark--grid",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(km === 5 ? x - 3 : x + 3),
                    y: "250",
                    "text-anchor": km === 5 ? "end" : "start",
                    class: "widget-mark--axis",
                },
                `${km} km`
            )
        );
    }
    const rock = svgEl("circle", { class: "widget-mark--shadow-stroke" });
    const ray = svgEl("line", {
        x1: String(SX),
        y1: String(CY),
        x2: String(TX),
        y2: String(CY),
    });
    const scanner = svgEl("path", {
        d: `M${SX + 9} ${CY} L${SX - 7} ${CY - 7} L${SX - 3} ${CY} L${SX - 7} ${CY + 7} Z`,
        class: "widget-mark--ship",
    });
    const contact = svgEl("circle", {
        cx: String(TX),
        cy: String(CY),
        r: "5",
        class: "widget-mark--blip",
    });
    const bracket = svgEl("rect", {
        x: String(TX - 11),
        y: String(CY - 11),
        width: "22",
        height: "22",
        class: "widget-mark--navlock",
    });
    const theirBracket = svgEl("rect", {
        x: String(SX - 12),
        y: String(CY - 12),
        width: "24",
        height: "24",
        class: "widget-mark--combatlock",
    });
    svg.appendChild(rock);
    svg.appendChild(ray);
    svg.appendChild(scanner);
    svg.appendChild(contact);
    svg.appendChild(bracket);
    svg.appendChild(theirBracket);
    const yourWord = svgEl(
        "text",
        { x: String(SX - 24), y: "36", class: "widget-mark--word" },
        ""
    );
    const theirWord = svgEl(
        "text",
        {
            x: String(TX + 24),
            y: "36",
            "text-anchor": "end",
            class: "widget-mark--word",
        },
        ""
    );
    svg.appendChild(yourWord);
    svg.appendChild(theirWord);

    const stats = el("div", "widget__stats");
    const approachStat = stat(stats, "closest approach");
    const clearanceStat = stat(stats, "clearance");
    const readout = el("p", "widget__readout");
    const theirs = el("p", "widget__readout");

    const update = (): void => {
        const rx = Number(along.input.value);
        const ry = Number(across.input.value);
        const r = Number(radius.input.value);
        const clearance = segmentClearance(
            0,
            0,
            OCCLUSION_CONTACT_RANGE,
            0,
            rx,
            ry,
            r
        );
        const held = clearance > 0;
        rock.setAttribute("cx", (SX + rx * PX).toFixed(1));
        rock.setAttribute("cy", (CY + ry * PX).toFixed(1));
        rock.setAttribute("r", (r * PX).toFixed(1));
        ray.setAttribute(
            "class",
            held ? "widget-mark--now" : "widget-mark--gate"
        );
        bracket.setAttribute("visibility", held ? "visible" : "hidden");
        theirBracket.setAttribute("visibility", held ? "visible" : "hidden");
        yourWord.textContent = held ? "YOUR LOCK: HELD" : "YOUR LOCK: NO LINE";
        theirWord.textContent = held
            ? "THEIR LOCK: HELD"
            : "THEIR LOCK: NO LINE";
        yourWord.setAttribute(
            "class",
            held ? "widget-mark--word" : "widget-mark--word is-dead"
        );
        theirWord.setAttribute(
            "class",
            held ? "widget-mark--word" : "widget-mark--word is-dead"
        );
        approachStat.textContent = meters(clearance + r);
        clearanceStat.textContent = held
            ? meters(clearance)
            : `${meters(-clearance)} inside`;
        readout.classList.remove("is-fault");
        theirs.classList.remove("is-fault");
        if (held) {
            const beyond = rx > OCCLUSION_CONTACT_RANGE && ry === 0;
            readout.textContent = beyond
                ? "LOCK HELD. The rock is beyond the contact, and the ray is " +
                  "cast only as far as the body it is asked about: cover " +
                  "behind a contact is no cover."
                : `LOCK HELD. The ray passes ${meters(clearance)} clear of the ` +
                  "rock's surface, so the radio link stands.";
            theirs.textContent =
                "The hostile's acquisition asks the same function of the same " +
                "world, so it holds you too.";
        } else {
            readout.classList.add("is-fault");
            theirs.classList.add("is-fault");
            readout.textContent =
                rx - r <= 0 && Math.abs(ry) <= r
                    ? "NO LINE. The ray starts inside the rock. The cast is " +
                      "solid, so inside cover is inside cover, not looking out " +
                      "of a hollow shell."
                    : `NO LINE. The rock stands ${meters(-clearance)} onto the ` +
                      "ray. The lock lets go, and the log says why.";
            theirs.textContent =
                "Their lock on you breaks the same way: the hostile's ray is " +
                "this line reversed, and it meets the same rock.";
        }
    };

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(theirs);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "The scope is a plane through the ray; the game casts the same " +
                "ray in three dimensions against every collider marked as " +
                "radar cover, a rock's own hull included. The two ends never " +
                "block themselves: the ray to a rock goes through that rock's " +
                "own hull to reach its centre, which is what makes a rock " +
                "lockable at all."
        )
    );
    update();
}

// ---- v0.13.0: where a part may stand --------------------------------------

// The shipped grammar's block: four cells across the starboard half, five
// tall, eleven long (base_content/grammars.rs:44-53), collapsed on the half
// and mirrored into the whole ship (nova_wfc/src/collapse.rs:581). The keel
// runs along row `height / 2` (nova_wfc/src/lib.rs:304), and z = 0 is the
// bow: the spinal gun seeds into cell (0, keel, 0) (collapse.rs:208). The
// zone test is ruled on ONE cell (collapse.rs:86-93), which is what gives a
// multi-cell part its "every cell inside" reading.
export const GRAMMAR_HALF_WIDTH = 4; // grammars.rs:48
export const GRAMMAR_HEIGHT = 5; // grammars.rs:49
export const GRAMMAR_LENGTH = 11; // grammars.rs:52
const GRAMMAR_KEEL_ROW = Math.floor(GRAMMAR_HEIGHT / 2); // lib.rs:304

export type GrammarZone =
    "Bow" | "Amidships" | "Stern" | "Dorsal" | "Ventral" | "Flank";

/** The six zones, in the order `GrammarZone` declares them
 * (sections/ship_grammar.rs:105-118). */
export const GRAMMAR_ZONES: GrammarZone[] = [
    "Bow",
    "Amidships",
    "Stern",
    "Dorsal",
    "Ventral",
    "Flank",
];

// The zone test on one cell of the starboard half, exactly as the collapse
// rules on it (collapse.rs:104-111): thirds along the hull, above or below
// the keel row - the row itself is neither - and the outboard half across.
export function zoneAllows(
    zone: GrammarZone,
    x: number,
    y: number,
    z: number
): boolean {
    switch (zone) {
        case "Bow":
            return z * 3 < GRAMMAR_LENGTH;
        case "Amidships":
            return z * 3 >= GRAMMAR_LENGTH && z * 3 < GRAMMAR_LENGTH * 2;
        case "Stern":
            return z * 3 >= GRAMMAR_LENGTH * 2;
        case "Dorsal":
            return y > GRAMMAR_KEEL_ROW;
        case "Ventral":
            return y < GRAMMAR_KEEL_ROW;
        case "Flank":
            return x * 2 >= GRAMMAR_HALF_WIDTH;
    }
}

interface ZonePart {
    label: string;
    /** The box the part stands in, cells across, tall, long. */
    cells: Vec3T;
}

/** The parts on offer, with the box each stands in. */
export const ZONE_PARTS: ZonePart[] = [
    // reinforced_hull_section: no authored collider, so the unit cube
    // (hull.rs).
    { label: "HULL CELL", cells: [1, 1, 1] },
    // BAY_CELLS, torpedo_bay.rs.
    { label: "TORPEDO BAY", cells: [1, 1, 2] },
    // LANCE_CELLS, railgun.rs.
    { label: "LANCE", cells: [1, 1, 3] },
    // vector_thruster_section, thruster.rs.
    { label: "VECTOR DRIVE", cells: [3, 3, 2] },
    // capital_thruster_section, thruster.rs.
    { label: "CAPITAL DRIVE", cells: [5, 5, 3] },
];

// Column `c` of the whole mirrored ship (port to starboard) as its distance
// from the centreline in the starboard half's coordinates.
export function halfColumn(c: number): number {
    return c >= GRAMMAR_HALF_WIDTH
        ? c - GRAMMAR_HALF_WIDTH
        : GRAMMAR_HALF_WIDTH - 1 - c;
}

export interface ZonePlacements {
    /** `lit[x][y][z]` on the STARBOARD HALF, `x = 0` at the centreline: a cell
     * some legal placement of the part covers. */
    lit: boolean[][][];
    /** Legal anchor positions of the part on the starboard half. */
    placements: number;
    /** Cells of the half that pass the zone on their own. */
    cells: number;
}

// Every place the part may stand, counted on the HALF GRID the collapse runs
// in - `Grid::starboard_half` is `(half_width, height, length)`, four cells
// across (grid.rs:43-52, nova_wfc/src/lib.rs:246-250) - not on the mirrored
// ship. An anchor is legal when every cell of the block is inside the half and
// passes the part's zone. So a 5-wide capital drive has nowhere to stand at
// all, which is the same answer `runnable` gives a grammar too narrow for its
// own seeded stern drive (lib.rs:138-140).
//
// ONE zone, or none: `GrammarPart::zone` is an `Option<GrammarZone>` - "the
// only region of the hull this part may stand in, or `None` for a part free to
// stand anywhere the mating rule allows" (ship_grammar.rs:146-155). There is
// no authoring path that intersects two.
export function zonePlacements(
    zone: GrammarZone | null,
    part: Vec3T
): ZonePlacements {
    const W = GRAMMAR_HALF_WIDTH;
    const H = GRAMMAR_HEIGHT;
    const L = GRAMMAR_LENGTH;
    const pass = (x: number, y: number, z: number): boolean =>
        zone === null || zoneAllows(zone, x, y, z);
    const lit: boolean[][][] = [];
    let cells = 0;
    for (let x = 0; x < W; x += 1) {
        lit.push([]);
        for (let y = 0; y < H; y += 1) {
            lit[x].push([]);
            for (let z = 0; z < L; z += 1) {
                lit[x][y].push(false);
                if (pass(x, y, z)) cells += 1;
            }
        }
    }
    const [w, h, d] = part;
    let placements = 0;
    for (let x0 = 0; x0 + w <= W; x0 += 1) {
        for (let y0 = 0; y0 + h <= H; y0 += 1) {
            for (let z0 = 0; z0 + d <= L; z0 += 1) {
                let legal = true;
                for (let x = x0; legal && x < x0 + w; x += 1) {
                    for (let y = y0; legal && y < y0 + h; y += 1) {
                        for (let z = z0; z < z0 + d; z += 1) {
                            if (!pass(x, y, z)) {
                                legal = false;
                                break;
                            }
                        }
                    }
                }
                if (!legal) continue;
                placements += 1;
                for (let x = x0; x < x0 + w; x += 1) {
                    for (let y = y0; y < y0 + h; y += 1) {
                        for (let z = z0; z < z0 + d; z += 1) {
                            lit[x][y][z] = true;
                        }
                    }
                }
            }
        }
    }
    return { lit, placements, cells };
}

function initHullZones(host: HTMLElement): void {
    header(
        host,
        "Zone scope: the standard hull's grid",
        `The shipped grammar collapses a ${GRAMMAR_HALF_WIDTH} x ` +
            `${GRAMMAR_HEIGHT} x ${GRAMMAR_LENGTH} STARBOARD HALF and mirrors ` +
            `it into a ${2 * GRAMMAR_HALF_WIDTH}-wide ship, keel along the ` +
            "middle row. Every placement is decided on that half, so the " +
            "widest part the hull can take is four cells across. A part " +
            "carries ONE zone or none, and it may stand only where EVERY cell " +
            "of it is inside that zone. Pick a part, pick its zone."
    );

    let partIndex = 0;
    // `None` is the first key, because it is `GrammarPart::zone`'s default and
    // what most of the shipped grammar's parts carry.
    let zone: GrammarZone | null = null;
    const partKeys = keyRow(
        ZONE_PARTS.map((part) => part.label),
        partIndex,
        (index) => {
            partIndex = index;
            update();
        }
    );
    const zoneKeys = keyRow(
        ["NO ZONE", ...GRAMMAR_ZONES.map((one) => one.toUpperCase())],
        0,
        (index) => {
            zone = index === 0 ? null : GRAMMAR_ZONES[index - 1];
            update();
        }
    );

    // Two views sharing the length axis: the side (rows) above, the top
    // (columns) below, bow at the left. Both draw the MIRRORED ship, because
    // that is the hull a builder sees; the half the collapse decided on is the
    // starboard four columns, and the port four are its reflection.
    const S = 22;
    const X0 = 150;
    const SIDE_Y = 36;
    const TOP_Y = SIDE_Y + GRAMMAR_HEIGHT * S + 40;
    const W = 2 * GRAMMAR_HALF_WIDTH;
    const svg = svgEl("svg", {
        viewBox: `0 0 560 ${TOP_Y + W * S + 24}`,
        role: "img",
        "aria-label":
            "Two views of the hull grid, a side view and a top view, with " +
            "the cells a part may stand in lit.",
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    const label = (
        x: number,
        y: number,
        text: string,
        cls = "widget-mark--word"
    ): void => {
        svg.appendChild(
            svgEl("text", { x: String(x), y: String(y), class: cls }, text)
        );
    };
    label(16, SIDE_Y + 14, "SIDE");
    label(16, SIDE_Y + 30, "5 rows", "widget-mark--detail");
    label(16, TOP_Y + 14, "TOP");
    label(
        16,
        TOP_Y + 30,
        `${W} columns, ${GRAMMAR_HALF_WIDTH} a side`,
        "widget-mark--detail"
    );
    label(X0, SIDE_Y - 10, "BOW", "widget-mark--axis");
    label(
        X0 + GRAMMAR_LENGTH * S - 36,
        SIDE_Y - 10,
        "STERN",
        "widget-mark--axis"
    );
    const sideCells: SVGRectElement[][] = [];
    for (let y = 0; y < GRAMMAR_HEIGHT; y += 1) {
        sideCells.push([]);
        for (let z = 0; z < GRAMMAR_LENGTH; z += 1) {
            // Row 0 is the bottom of the hull, so it draws lowest.
            const rect = svgEl("rect", {
                x: String(X0 + z * S + 1),
                y: String(SIDE_Y + (GRAMMAR_HEIGHT - 1 - y) * S + 1),
                width: String(S - 2),
                height: String(S - 2),
                class: "widget-mark--zone",
            });
            sideCells[y].push(rect);
            svg.appendChild(rect);
        }
    }
    const keelY = SIDE_Y + (GRAMMAR_HEIGHT - 1 - GRAMMAR_KEEL_ROW) * S + S / 2;
    svg.appendChild(
        svgEl("line", {
            x1: String(X0 - 6),
            y1: String(keelY),
            x2: String(X0 + GRAMMAR_LENGTH * S + 6),
            y2: String(keelY),
            class: "widget-mark--keel",
        })
    );
    label(
        X0 + GRAMMAR_LENGTH * S + 10,
        keelY + 4,
        "keel row",
        "widget-mark--axis"
    );
    const topCells: SVGRectElement[][] = [];
    for (let c = 0; c < W; c += 1) {
        topCells.push([]);
        for (let z = 0; z < GRAMMAR_LENGTH; z += 1) {
            const rect = svgEl("rect", {
                x: String(X0 + z * S + 1),
                y: String(TOP_Y + c * S + 1),
                width: String(S - 2),
                height: String(S - 2),
                class: "widget-mark--zone",
            });
            topCells[c].push(rect);
            svg.appendChild(rect);
        }
    }
    const seamY = TOP_Y + GRAMMAR_HALF_WIDTH * S;
    svg.appendChild(
        svgEl("line", {
            x1: String(X0 - 6),
            y1: String(seamY),
            x2: String(X0 + GRAMMAR_LENGTH * S + 6),
            y2: String(seamY),
            class: "widget-mark--keel",
        })
    );
    label(
        X0 + GRAMMAR_LENGTH * S + 10,
        seamY + 4,
        "centreline",
        "widget-mark--axis"
    );
    label(
        X0 + GRAMMAR_LENGTH * S + 10,
        TOP_Y + 12,
        "port",
        "widget-mark--axis"
    );
    label(
        X0 + GRAMMAR_LENGTH * S + 10,
        TOP_Y + W * S - 4,
        "starboard",
        "widget-mark--axis"
    );

    const stats = el("div", "widget__stats");
    const cellStat = stat(stats, "half cells in the zone");
    const placeStat = stat(stats, "places on the half");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const part = ZONE_PARTS[partIndex];
        const result = zonePlacements(zone, part.cells);
        for (let y = 0; y < GRAMMAR_HEIGHT; y += 1) {
            for (let z = 0; z < GRAMMAR_LENGTH; z += 1) {
                const lit = result.lit.some((column) => column[y][z]);
                sideCells[y][z].classList.toggle("is-lit", lit);
            }
        }
        // Both halves of the top view read the SAME half-grid column: what the
        // collapse lit to starboard is mirrored to port.
        for (let c = 0; c < W; c += 1) {
            for (let z = 0; z < GRAMMAR_LENGTH; z += 1) {
                const lit = result.lit[halfColumn(c)].some((row) => row[z]);
                topCells[c][z].classList.toggle("is-lit", lit);
            }
        }
        cellStat.textContent = String(result.cells);
        placeStat.textContent = String(result.placements);
        const [w, h, d] = part.cells;
        const box = `${w}x${h}x${d}`;
        const where =
            zone === null
                ? "anywhere the mating rule allows"
                : `inside ${zone}`;
        readout.classList.remove("is-fault", "is-warn");
        if (result.placements > 0) {
            readout.textContent =
                `${result.placements} places on the half for a ${box} ` +
                `${part.label.toLowerCase()}, every cell of it ${where}. Lit ` +
                "cells are the ones some legal placement covers, drawn on both " +
                "sides because the half is mirrored.";
            return;
        }
        readout.classList.add("is-fault");
        if (w > GRAMMAR_HALF_WIDTH) {
            readout.textContent =
                `Nowhere at all. A ${box} ${part.label.toLowerCase()} is ${w} ` +
                `cells across and the collapse runs on a ${GRAMMAR_HALF_WIDTH}` +
                "-cell half, so no zone can help it: the grammar has to be " +
                "widened before this part can stand anywhere on the hull.";
        } else {
            readout.textContent =
                `No place for a ${box} ${part.label.toLowerCase()} ${where}: ` +
                "a zone holds a part only if EVERY cell of it is inside, and " +
                "no run of that zone is big enough to take all of this one.";
        }
    };

    host.appendChild(partKeys.row);
    host.appendChild(zoneKeys.row);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "Counted on the starboard half, which is where the collapse " +
                "decides: nothing straddles the centreline, because the port " +
                "half is the starboard half reflected. The collapse also asks " +
                "the mating rule, the aim and the clearance of every " +
                "placement; this scope shows the zone test alone. Flank is " +
                "the outboard half of the grid: two columns of the four, " +
                "clear of the centreline."
        )
    );
    update();
}

// ---- v0.13.0: rock is a material -----------------------------------------

// The five kind ids the base game ships, in pick-list order (`ASTEROID_KINDS`,
// nova_scenario/src/objects/asteroid_kind.rs:233), with the one-line summary
// the picker teaches them by (`ASTEROID_KIND_SUMMARIES`, :241-250) and the
// sRGB palette each look is authored in: the shade (low ground), the tint
// (high ground) and the vein the Worley walls are painted (:282-404). `plain`
// is the control, every knob off, the texture wearing StandardMaterial's white
// (:383-404); it is drawn here at the texture's own mean luminance, linear
// 0.095 (`ROCK_TEXTURE_LINEAR_MID`, :224), which is sRGB 0.34.
interface AsteroidKindSwatch {
    id: string;
    summary: string;
    shade: string;
    tint: string;
    vein: string;
    /** `vein_strength`: how hard the seam network is painted. */
    veins: number;
    /** `roughness_low`: the glossy end of the surface. */
    gloss: number;
}

function srgb(r: number, g: number, b: number): string {
    return `rgb(${Math.round(r * 255)}, ${Math.round(g * 255)}, ${Math.round(b * 255)})`;
}

export const ASTEROID_KINDS: AsteroidKindSwatch[] = [
    {
        id: "rock",
        summary: "Ordinary stone: warm tan banded with cool slate",
        shade: srgb(0.28, 0.3, 0.34),
        tint: srgb(0.52, 0.45, 0.34),
        vein: srgb(0.6, 0.56, 0.5),
        veins: 0.06,
        gloss: 0.7,
    },
    {
        id: "metal",
        summary: "Nickel-iron: cold, metallic, bright seams",
        shade: srgb(0.21, 0.24, 0.3),
        tint: srgb(0.5, 0.48, 0.44),
        vein: srgb(0.76, 0.72, 0.64),
        veins: 0.16,
        gloss: 0.28,
    },
    {
        id: "ice",
        summary: "Water ice: pale blue, glossy, crackled through",
        shade: srgb(0.42, 0.56, 0.72),
        tint: srgb(0.84, 0.88, 0.91),
        vein: srgb(0.93, 0.97, 1.0),
        veins: 0.24,
        gloss: 0.08,
    },
    {
        id: "carbon",
        summary: "Carbonaceous: near-black and matte",
        shade: srgb(0.055, 0.062, 0.075),
        tint: srgb(0.14, 0.13, 0.115),
        vein: srgb(0.19, 0.18, 0.16),
        veins: 0.06,
        gloss: 0.88,
    },
    {
        id: "plain",
        summary: "The control: the texture with nothing done to it",
        shade: srgb(0.34, 0.34, 0.34),
        tint: srgb(0.34, 0.34, 0.34),
        vein: srgb(0.34, 0.34, 0.34),
        veins: 0,
        gloss: 0.5,
    },
];

// The kind a `draw` in 0..1 picks out of a WEIGHTED mix, exactly as
// `asteroid_kind_from_mix` does (asteroid_kind.rs:100-119): the weights are
// relative counts laid out in authored order, the draw is clamped, the
// ticket is one below the total at most, and no weight at all picks nothing.
export function asteroidKindFromMix(
    mix: [string, number][],
    draw: number
): string | null {
    const total = mix.reduce((sum, [, weight]) => sum + weight, 0);
    if (total === 0) return null;
    let ticket = Math.floor(clamp(draw, 0, 1) * total);
    ticket = Math.min(ticket, total - 1);
    let run = 0;
    for (const [id, weight] of mix) {
        run += weight;
        if (ticket < run) return id;
    }
    return null;
}

// A small seeded generator (mulberry32) standing in for the scatter's own
// seeded RNG, so a belt is the same belt for the same seed.
export function seededDraws(seed: number, count: number): number[] {
    let a = seed >>> 0;
    const draws: number[] = [];
    for (let i = 0; i < count; i += 1) {
        a = (a + 0x6d2b79f5) | 0;
        let t = a;
        t = Math.imul(t ^ (t >>> 15), t | 1);
        t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
        draws.push(((t ^ (t >>> 14)) >>> 0) / 4294967296);
    }
    return draws;
}

const BELT_BODIES = 24;

// One body drawn as the kind's palette: a gradient from tint to shade, a
// seam or crackle stroke where the look paints veins, and a highlight where
// the surface has a glossy end.
function asteroidGlyph(
    kind: AsteroidKindSwatch,
    x: number,
    y: number,
    r: number,
    spin: number
): SVGGElement {
    const g = svgEl("g", {
        transform: `translate(${x.toFixed(1)} ${y.toFixed(1)}) rotate(${(spin * 360).toFixed(0)})`,
    });
    g.appendChild(
        svgEl("circle", {
            r: r.toFixed(1),
            fill: `url(#asteroid-kind-${kind.id})`,
            stroke: kind.shade,
            "stroke-width": "1",
        })
    );
    if (kind.veins > 0.1) {
        g.appendChild(
            svgEl("path", {
                d: `M${(-r * 0.7).toFixed(1)},${(-r * 0.2).toFixed(1)} L${(-r * 0.15).toFixed(1)},${(r * 0.15).toFixed(1)} L${(r * 0.25).toFixed(1)},${(-r * 0.25).toFixed(1)} L${(r * 0.65).toFixed(1)},${(r * 0.3).toFixed(1)}`,
                fill: "none",
                stroke: kind.vein,
                "stroke-width": (r * 0.08).toFixed(2),
                "stroke-opacity": Math.min(1, kind.veins * 3).toFixed(2),
            })
        );
    }
    if (kind.gloss < 0.3) {
        g.appendChild(
            svgEl("ellipse", {
                cx: (-r * 0.35).toFixed(1),
                cy: (-r * 0.4).toFixed(1),
                rx: (r * 0.28).toFixed(1),
                ry: (r * 0.16).toFixed(1),
                fill: "white",
                "fill-opacity": (0.5 - kind.gloss).toFixed(2),
            })
        );
    }
    return g;
}

function asteroidGradients(): SVGDefsElement {
    const defs = svgEl("defs", {});
    for (const kind of ASTEROID_KINDS) {
        const gradient = svgEl("radialGradient", {
            id: `asteroid-kind-${kind.id}`,
            cx: "0.38",
            cy: "0.35",
            r: "0.75",
        });
        gradient.appendChild(
            svgEl("stop", { offset: "0", "stop-color": kind.tint })
        );
        gradient.appendChild(
            svgEl("stop", { offset: "1", "stop-color": kind.shade })
        );
        defs.appendChild(gradient);
    }
    return defs;
}

function initAsteroidKinds(host: HTMLElement): void {
    header(
        host,
        "Belt scope: a weighted mix of kinds",
        "Four kinds and a control. A scatter's mix is relative counts, not " +
            "percentages - `[rock 24, carbon 5, metal 1]` is mostly rock, some " +
            "carbon, rare metal, and stays that when a fourth entry is " +
            `added. Set the weights and draw ${BELT_BODIES} bodies from them.`
    );

    // The swatch row: the five kinds at one size under one light.
    const swatches = svgEl("svg", {
        viewBox: "0 0 560 96",
        role: "img",
        "aria-label": "The five asteroid kinds as swatches, named.",
    });
    swatches.appendChild(asteroidGradients());
    for (const [index, kind] of ASTEROID_KINDS.entries()) {
        const x = 56 + index * 112;
        swatches.appendChild(asteroidGlyph(kind, x, 38, 26, 0.1 * index));
        swatches.appendChild(
            svgEl(
                "text",
                {
                    x: String(x),
                    y: "84",
                    "text-anchor": "middle",
                    class: "widget-mark--word",
                },
                kind.id.toUpperCase()
            )
        );
    }
    const swatchPlot = el("div", "widget__plot");
    swatchPlot.appendChild(swatches);
    const legend = el("div", "widget__stack");
    for (const kind of ASTEROID_KINDS) {
        legend.appendChild(sectionCell(kind.id, ` ${kind.summary}`, ""));
    }

    const controls = el("div", "widget__controls");
    const weightOf = (id: string, value: number): Control =>
        control(
            `${id} weight`,
            0,
            30,
            1,
            value,
            (v) => String(v),
            () => update()
        );
    // The documented example mix, in pick-list order.
    const weights: [string, Control][] = [
        ["rock", weightOf("rock", 24)],
        ["metal", weightOf("metal", 1)],
        ["ice", weightOf("ice", 0)],
        ["carbon", weightOf("carbon", 5)],
    ];
    for (const [, fader] of weights) controls.appendChild(fader.row);

    let seed = 7;
    const keys = el("div", "widget__keys");
    const reseed = el("button", "widget__btn", "RESEED");
    reseed.type = "button";
    reseed.addEventListener("click", () => {
        seed += 1;
        update();
    });
    keys.appendChild(reseed);

    const belt = svgEl("svg", {
        viewBox: "0 0 560 150",
        role: "img",
        "aria-label":
            "A belt of asteroids drawn from the mix, each in its kind's palette.",
    });
    belt.appendChild(asteroidGradients());
    const bodies = svgEl("g", {});
    belt.appendChild(bodies);
    const beltPlot = el("div", "widget__plot");
    beltPlot.appendChild(belt);

    const stats = el("div", "widget__stats");
    const drawnStats = new Map<string, HTMLElement>();
    for (const kind of ASTEROID_KINDS) {
        drawnStats.set(kind.id, stat(stats, kind.id));
    }
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const mix: [string, number][] = weights.map(([id, fader]) => [
            id,
            Number(fader.input.value),
        ]);
        const draws = seededDraws(seed, BELT_BODIES * 4);
        const counts = new Map<string, number>();
        bodies.replaceChildren();
        for (let i = 0; i < BELT_BODIES; i += 1) {
            const picked = asteroidKindFromMix(mix, draws[i * 4]);
            // A mix with no weight picks nothing, and the scatter keeps the
            // kind its template authored; the control stands in for that.
            const id = picked ?? "plain";
            counts.set(id, (counts.get(id) ?? 0) + 1);
            const kind =
                ASTEROID_KINDS.find((k) => k.id === id) ?? ASTEROID_KINDS[4];
            const x =
                24 +
                ((i + 0.5) / BELT_BODIES) * 512 +
                (draws[i * 4 + 1] - 0.5) * 16;
            const y = 40 + draws[i * 4 + 2] * 70;
            const r = 8 + draws[i * 4 + 3] * 12;
            bodies.appendChild(asteroidGlyph(kind, x, y, r, draws[i * 4 + 1]));
        }
        for (const kind of ASTEROID_KINDS) {
            const value = drawnStats.get(kind.id);
            if (value) value.textContent = String(counts.get(kind.id) ?? 0);
        }
        const total = mix.reduce((sum, [, weight]) => sum + weight, 0);
        readout.classList.remove("is-warn");
        if (total === 0) {
            readout.classList.add("is-warn");
            readout.textContent =
                "A mix with no weight picks nothing. The scatter keeps " +
                "whatever kind its template authored; the control stands in " +
                "for it here.";
            return;
        }
        const ratio = mix.map(([, weight]) => weight).join(":");
        const summary = ASTEROID_KINDS.filter((kind) => kind.id !== "plain")
            .map((kind) => `${counts.get(kind.id) ?? 0} ${kind.id}`)
            .join(", ");
        readout.textContent =
            `${BELT_BODIES} bodies from a ${ratio} mix (rock:metal:ice:carbon), ` +
            `seed ${seed}: ${summary}. Each draw is one ticket out of ${total}, ` +
            "walked through the weights in authored order.";
    };

    host.appendChild(swatchPlot);
    host.appendChild(legend);
    host.appendChild(controls);
    host.appendChild(keys);
    host.appendChild(beltPlot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "Swatches are the authored palettes - shade, tint and vein in " +
                "sRGB - not captures: the game shades each kind over a " +
                "triplanar texture with its own strata, seams and specular. " +
                "The draw rule is the game's; the seed here is the scope's " +
                "own, standing in for the scatter's."
        )
    );
    update();
}

// ---- v0.13.0: where a sound is --------------------------------------------

// Three of the four routes `AudioRoute` declares - Music is reserved and
// nothing routes to it yet (audio/bus.rs:48-66). Interface is never
// positional, Hull is the pilot's own ship heard through its structure and is
// never attenuated or panned, and Exterior - the post's "World" - is the one
// route that is either (`is_positional`, bus.rs:80-82). An Exterior voice's
// sink gain is its level times `distance_attenuation` times
// `pan_compensation` (audio/voice.rs:190-201), and rodio splits that between
// the ears by the mirrored `pan_gains`. Below `SFX_AUDIBLE_THRESHOLD` a
// one-shot is not started at all (mixing.rs:33).
//
// Engine units: the rolloff band and the ear rig are world units
// (mixing.rs:18-20, spatial.rs:31-38), so the faders' meters cross here.
export const SFX_NEAR_DISTANCE = 20; // mixing.rs:18 (world units)
export const SFX_FAR_DISTANCE = 320; // mixing.rs:20 (world units)
export const SFX_ROLLOFF_FLOOR = 0.05; // mixing.rs:29
export const SFX_AUDIBLE_THRESHOLD = 0.01; // mixing.rs:33
export const SPATIAL_EAR_GAP = 2; // spatial.rs:31 (world units)
export const SPATIAL_EMITTER_RADIUS = 2.5; // spatial.rs:38 (world units)

// Distance rolloff in 0..1: full inside NEAR, silent past FAR, a geometric
// decay toward the floor between, remapped to reach exactly zero
// (mixing.rs:116-126).
export function distanceAttenuation(distanceU: number): number {
    if (distanceU <= SFX_NEAR_DISTANCE) return 1;
    if (distanceU >= SFX_FAR_DISTANCE) return 0;
    const t =
        (distanceU - SFX_NEAR_DISTANCE) /
        (SFX_FAR_DISTANCE - SFX_NEAR_DISTANCE);
    const decayed = Math.pow(SFX_ROLLOFF_FLOOR, t);
    return (decayed - SFX_ROLLOFF_FLOOR) / (1 - SFX_ROLLOFF_FLOOR);
}

// The (left, right) gains rodio applies to an emitter parked on the fixed
// sphere in the bearing direction, listener-local: +X right, -Z ahead
// (`pan_gains`, spatial.rs:70-84).
export function panGains(bx: number, by: number, bz: number): [number, number] {
    const ex = bx * SPATIAL_EMITTER_RADIUS;
    const ey = by * SPATIAL_EMITTER_RADIUS;
    const ez = bz * SPATIAL_EMITTER_RADIUS;
    const halfGap = SPATIAL_EAR_GAP / 2;
    const leftDistance = Math.hypot(ex + halfGap, ey, ez);
    const rightDistance = Math.hypot(ex - halfGap, ey, ez);
    const lean = (leftDistance - rightDistance) / SPATIAL_EAR_GAP;
    const leftLean = Math.min(1, (lean + 1) / 4 + 0.5);
    const rightLean = Math.min(1, (-lean + 1) / 4 + 0.5);
    return [
        leftLean * Math.min(1, 1 / (leftDistance * leftDistance)),
        rightLean * Math.min(1, 1 / (rightDistance * rightDistance)),
    ];
}

// The sink factor that cancels the pan's own loudness and leaves its ratio:
// the two ears end up at RMS 1 (`pan_compensation`, spatial.rs:92-100).
export function panCompensation(bx: number, by: number, bz: number): number {
    const [left, right] = panGains(bx, by, bz);
    const power = Math.sqrt((left * left + right * right) / 2);
    return power > Number.EPSILON ? 1 / power : 1;
}

export type SoundRoute = "Interface" | "Hull" | "Exterior";

export interface EarLevels {
    /** Linear gain written to the left channel. */
    left: number;
    /** Linear gain written to the right channel. */
    right: number;
    /** The distance-attenuated level before the pan, 0..1. */
    level: number;
}

// A source `distanceM` out on `bearingDeg` (0 dead ahead, +90 to starboard),
// as the two ears receive it on `route`.
export function soundAtEars(
    route: SoundRoute,
    distanceM: number,
    bearingDeg: number
): EarLevels {
    if (route !== "Exterior") return { left: 1, right: 1, level: 1 };
    const rad = (bearingDeg * Math.PI) / 180;
    const bx = Math.sin(rad);
    const bz = -Math.cos(rad);
    const level = distanceAttenuation(distanceM / METERS_PER_UNIT);
    const gain = level * panCompensation(bx, 0, bz);
    const [left, right] = panGains(bx, 0, bz);
    return { left: left * gain, right: right * gain, level };
}

function decibels(gain: number): string {
    if (gain <= 0) return "silent";
    return `${(20 * Math.log10(gain)).toFixed(1)} dB`;
}

function initSoundMap(host: HTMLElement): void {
    const NEAR_M = SFX_NEAR_DISTANCE * METERS_PER_UNIT;
    const FAR_M = SFX_FAR_DISTANCE * METERS_PER_UNIT;
    header(
        host,
        "Listening scope: three routes, one world",
        "Interface cues have no position. Hull cues are your own ship heard " +
            "through its structure: never attenuated, never panned. World " +
            `cues are full inside ${meters(NEAR_M)}, silent past ${meters(FAR_M)}, ` +
            "and pan with their bearing. Move a source around the ship."
    );

    const routes: SoundRoute[] = ["Interface", "Hull", "Exterior"];
    let route: SoundRoute = "Exterior";
    const keys = keyRow(["INTERFACE", "HULL", "WORLD"], 2, (index) => {
        route = routes[index];
        update();
    });

    const controls = el("div", "widget__controls");
    const bearing = control(
        "bearing",
        -180,
        180,
        5,
        45,
        (v) =>
            v === 0
                ? "dead ahead"
                : Math.abs(v) === 180
                  ? "dead astern"
                  : `${Math.abs(v)} deg to ${v > 0 ? "starboard" : "port"}`,
        () => update()
    );
    const distance = control(
        "distance",
        0,
        3500,
        10,
        800,
        (v) => meters(v),
        () => update()
    );
    controls.appendChild(bearing.row);
    controls.appendChild(distance.row);

    // Top-down scope, the ship at the centre and the far ring at the frame.
    const CX = 280;
    const CY = 150;
    const PX = 136 / FAR_M;
    const svg = svgEl("svg", {
        viewBox: "0 0 560 300",
        role: "img",
        "aria-label":
            "Top-down scope with the ship at the centre, the full-volume " +
            "ring and the silence ring, and the source placed by bearing and " +
            "distance.",
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    for (const [radiusM, word] of [
        [NEAR_M, "full inside"],
        [FAR_M, "silent past"],
    ] as [number, string][]) {
        svg.appendChild(
            svgEl("circle", {
                cx: String(CX),
                cy: String(CY),
                r: (radiusM * PX).toFixed(1),
                class: "widget-mark--ring",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(CX + radiusM * PX + 4),
                    y: String(CY - 4),
                    class: "widget-mark--axis",
                },
                `${word} ${meters(radiusM)}`
            )
        );
    }
    const bearingRay = svgEl("line", {
        x1: String(CX),
        y1: String(CY),
        class: "widget-mark--ray",
    });
    svg.appendChild(bearingRay);
    svg.appendChild(
        svgEl("path", {
            d: `M${CX} ${CY - 9} L${CX - 7} ${CY + 8} L${CX + 7} ${CY + 8} Z`,
            class: "widget-mark--ship",
        })
    );
    const source = svgEl("circle", { r: "6", class: "widget-mark--slug" });
    svg.appendChild(source);
    const sourceWord = svgEl("text", { class: "widget-mark--label-now" }, "");
    svg.appendChild(sourceWord);
    const chip = svgEl(
        "text",
        { x: "16", y: "24", class: "widget-mark--word" },
        ""
    );
    svg.appendChild(chip);

    const bars = el("div");
    const barRow = (name: string): { fill: HTMLElement; word: HTMLElement } => {
        bars.appendChild(el("p", "widget__rowlabel", name));
        const bar = el("div", "widget__bar");
        const fill = el("div", "widget__bar-fill");
        bar.appendChild(fill);
        bars.appendChild(bar);
        const word = el("p", "widget__note", "");
        bars.appendChild(word);
        return { fill, word };
    };
    const leftBar = barRow("LEFT EAR");
    const rightBar = barRow("RIGHT EAR");

    const stats = el("div", "widget__stats");
    const levelStat = stat(stats, "level");
    const leftStat = stat(stats, "left");
    const rightStat = stat(stats, "right");
    const readout = el("p", "widget__readout");

    // The loudest one ear reaches: hard abeam, where the compensation puts
    // most of unit RMS on the near side.
    const loudest = Math.max(...panGains(1, 0, 0)) * panCompensation(1, 0, 0);
    const update = (): void => {
        const deg = Number(bearing.input.value);
        const m = Number(distance.input.value);
        const ears = soundAtEars(route, m, deg);
        const rad = (deg * Math.PI) / 180;
        const sx = CX + Math.sin(rad) * m * PX;
        const sy = CY - Math.cos(rad) * m * PX;
        const positional = route === "Exterior";
        source.setAttribute("cx", positional ? sx.toFixed(1) : String(CX));
        source.setAttribute("cy", positional ? sy.toFixed(1) : String(CY));
        source.setAttribute(
            "visibility",
            route === "Interface" ? "hidden" : "visible"
        );
        bearingRay.setAttribute("x2", positional ? sx.toFixed(1) : String(CX));
        bearingRay.setAttribute("y2", positional ? sy.toFixed(1) : String(CY));
        sourceWord.setAttribute("x", (positional ? sx : CX) + 10 + "");
        sourceWord.setAttribute("y", (positional ? sy : CY) + 4 + "");
        sourceWord.textContent =
            route === "Interface"
                ? ""
                : route === "Hull"
                  ? "your own hull"
                  : "source";
        chip.textContent =
            route === "Interface"
                ? "INTERFACE: NO POSITION"
                : route === "Hull"
                  ? "HULL: STRUCTURE-BORNE"
                  : "WORLD: PLACED";
        leftBar.fill.style.width = `${Math.min(100, (ears.left / loudest) * 100).toFixed(1)}%`;
        rightBar.fill.style.width = `${Math.min(100, (ears.right / loudest) * 100).toFixed(1)}%`;
        leftBar.word.textContent = `${(ears.left * 100).toFixed(0)}% (${decibels(ears.left)})`;
        rightBar.word.textContent = `${(ears.right * 100).toFixed(0)}% (${decibels(ears.right)})`;
        levelStat.textContent = `${(ears.level * 100).toFixed(0)}%`;
        leftStat.textContent = decibels(ears.left);
        rightStat.textContent = decibels(ears.right);
        readout.classList.remove("is-warn", "is-fault");
        if (route === "Interface") {
            readout.textContent =
                "Engine chrome: menu keys, objective chimes, the command " +
                "terminal. The cue has no position at all - full level in " +
                "both ears wherever anything is.";
            return;
        }
        if (route === "Hull") {
            readout.textContent =
                "Your own guns, your own drives, damage landing on your hull: " +
                "the room the pilot is sitting in, not a place out in the " +
                "world. Full level, both ears, at any range and bearing - by " +
                "routing, not by a special case.";
            return;
        }
        const side =
            Math.abs(ears.left - ears.right) < 1e-3
                ? "centred"
                : ears.left > ears.right
                  ? "leaning left"
                  : "leaning right";
        if (ears.level <= 0) {
            readout.classList.add("is-fault");
            readout.textContent =
                `${meters(m)} out is past the ${meters(FAR_M)} ring: silent. ` +
                "Nothing out there is heard, whatever it is.";
        } else if (ears.level < SFX_AUDIBLE_THRESHOLD) {
            readout.classList.add("is-warn");
            readout.textContent =
                `${meters(m)} out on the ${bearing.input.value} deg bearing: ` +
                `${(ears.level * 100).toFixed(1)}% of full, under the 1% floor a ` +
                "one-shot is not even started at.";
        } else {
            readout.textContent =
                `${meters(m)} out, ${side}: ${(ears.level * 100).toFixed(0)}% of ` +
                `full (${decibels(ears.level)}) before the pan. The pan only ` +
                "places it - the two ears together hold the same loudness a " +
                "cue with no position has.";
        }
    };

    host.appendChild(keys.row);
    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(bars);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "Bearing is relative to where the camera looks, not to world " +
                "axes: turn the ship and a fixed source crosses the stereo " +
                "field. The falloff is geometric between the two rings, so " +
                "it fades evenly to the ear instead of staying flat and then " +
                "cliffing. The bars are scaled so a source hard abeam fills " +
                "its near ear."
        )
    );
    update();
}

// ---- v0.13.0: RCS is a speed budget --------------------------------------

// The v0.13.0 release post's model of the RCS speed cap as it shipped then:
// 100 m/s at 5 G whatever the ship weighs. A push that slows the hull is
// free, a push that grows the speed is tapered over the last fifth of the
// cap, and a push that would leave the sphere is clamped to its surface - so
// at the cap the stick TURNS the velocity instead of adding to it. The game
// replaced the cap with a delta-v magazine; this widget only illustrates
// that release.
const RCS_CAP_M = 100;
const RCS_ACCEL_M = RCS_ACCEL * METERS_PER_UNIT;
const RCS_TAPER_FRACTION = 0.2;

/** The delta-v the budget allows out of `push`, in the plane. Meters or
 * world units alike: the rule has no scale of its own. */
export function budgetedRcsDeltaV(
    residual: [number, number],
    push: [number, number],
    cap: number,
    taperBand: number
): [number, number] {
    const step = Math.hypot(push[0], push[1]);
    if (step <= 0) return [0, 0];
    const speed = Math.hypot(residual[0], residual[1]);
    const grown = Math.hypot(residual[0] + push[0], residual[1] + push[1]);
    if (grown <= speed) return push;
    const growth = clamp((grown - speed) / step, 0, 1);
    const taper = clamp(
        (cap - speed) / Math.max(taperBand, Number.EPSILON),
        0,
        1
    );
    const scale = 1 - growth * (1 - taper);
    const tapered: [number, number] = [push[0] * scale, push[1] * scale];
    const radius = Math.max(speed, cap);
    const result: [number, number] = [
        residual[0] + tapered[0],
        residual[1] + tapered[1],
    ];
    const length = Math.hypot(result[0], result[1]);
    if (length <= radius) return tapered;
    const held = radius / length;
    return [result[0] * held - residual[0], result[1] * held - residual[1]];
}

export interface RcsPush {
    /** Velocity before the burn, m/s in the plane. */
    before: [number, number];
    /** Velocity after `seconds` of holding the stick. */
    after: [number, number];
    /** The sphere held the vector on its surface at some tick. */
    clamped: boolean;
    /** The taper band took part of some tick. */
    tapered: boolean;
    /** Every tick was free: the push only ever slowed the hull. */
    free: boolean;
}

/** `seconds` of holding the RCS stick toward `pushDeg` while moving at
 * `speed` along `headingDeg`, integrated at the fixed tick. Bearings are
 * compass-style: 0 up the plot, positive clockwise. */
export function rcsPush(
    speed: number,
    headingDeg: number,
    pushDeg: number,
    seconds = 1
): RcsPush {
    const dir = (deg: number): [number, number] => {
        const rad = (deg * Math.PI) / 180;
        return [Math.sin(rad), Math.cos(rad)];
    };
    const heading = dir(headingDeg);
    const before: [number, number] = [speed * heading[0], speed * heading[1]];
    const stepLength = RCS_ACCEL_M / FIXED_TICK_HZ;
    const pushDir = dir(pushDeg);
    const push: [number, number] = [
        pushDir[0] * stepLength,
        pushDir[1] * stepLength,
    ];
    const taperBand = Math.max(RCS_CAP_M * RCS_TAPER_FRACTION, 1e-3);
    let velocity: [number, number] = [before[0], before[1]];
    let clamped = false;
    let tapered = false;
    let free = true;
    const ticks = Math.round(seconds * FIXED_TICK_HZ);
    for (let i = 0; i < ticks; i += 1) {
        const delta = budgetedRcsDeltaV(velocity, push, RCS_CAP_M, taperBand);
        const size = Math.hypot(delta[0], delta[1]);
        const grownSpeed = Math.hypot(
            velocity[0] + push[0],
            velocity[1] + push[1]
        );
        if (grownSpeed > Math.hypot(velocity[0], velocity[1])) {
            free = false;
            if (size < stepLength - 1e-9) {
                const next = Math.hypot(
                    velocity[0] + delta[0],
                    velocity[1] + delta[1]
                );
                if (
                    next >=
                    Math.max(Math.hypot(velocity[0], velocity[1]), RCS_CAP_M) -
                        1e-6
                ) {
                    clamped = true;
                } else {
                    tapered = true;
                }
            }
        }
        velocity = [velocity[0] + delta[0], velocity[1] + delta[1]];
    }
    return { before, after: velocity, clamped, tapered, free };
}

function initRcsBudget(host: HTMLElement): void {
    header(
        host,
        "Thrust scope: the RCS sphere",
        `RCS holds every ship inside one sphere: ${metersPerSec(RCS_CAP_M)} ` +
            `at ${metersPerSec2(RCS_ACCEL_M)}, whatever it weighs. Inside the ` +
            "sphere the stick adds speed. On its surface the stick turns " +
            "the velocity. Slowing down is always free. Set a speed and hold " +
            "the stick for one second."
    );

    const controls = el("div", "widget__controls");
    const speed = control(
        "speed now",
        0,
        120,
        1,
        RCS_CAP_M,
        (v) =>
            v === RCS_CAP_M ? `${metersPerSec(v)} (the cap)` : metersPerSec(v),
        () => update()
    );
    const heading = control(
        "moving toward",
        -180,
        180,
        5,
        0,
        (v) => `${v} deg`,
        () => update()
    );
    const push = control(
        "stick held toward",
        -180,
        180,
        5,
        90,
        (v) => `${v} deg`,
        () => update()
    );
    const mass = control(
        "hull mass",
        1,
        8,
        0.5,
        1,
        (v) => `x${v} the interceptor`,
        () => update()
    );
    controls.appendChild(speed.row);
    controls.appendChild(heading.row);
    controls.appendChild(push.row);
    controls.appendChild(mass.row);

    const CX = 280;
    const CY = 150;
    const PX = 110 / RCS_CAP_M;
    const svg = svgEl("svg", {
        viewBox: "0 0 560 300",
        role: "img",
        "aria-label":
            "The RCS speed sphere as a ring, the velocity before and after " +
            "one second on the stick, and the direction the stick pushes.",
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    svg.appendChild(
        svgEl("circle", {
            cx: String(CX),
            cy: String(CY),
            r: (RCS_CAP_M * (1 - RCS_TAPER_FRACTION) * PX).toFixed(1),
            fill: "none",
            class: "widget-mark--ray",
        })
    );
    svg.appendChild(
        svgEl("circle", {
            cx: String(CX),
            cy: String(CY),
            r: (RCS_CAP_M * PX).toFixed(1),
            class: "widget-mark--now",
        })
    ).setAttribute("fill", "none");
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(CX + RCS_CAP_M * PX + 6),
                y: String(CY - 4),
                class: "widget-mark--axis",
            },
            `cap ${metersPerSec(RCS_CAP_M)}`
        )
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(CX + RCS_CAP_M * (1 - RCS_TAPER_FRACTION) * PX + 6),
                y: String(CY + 14),
                class: "widget-mark--axis",
            },
            `taper from ${metersPerSec(RCS_CAP_M * (1 - RCS_TAPER_FRACTION))}`
        )
    );
    svg.appendChild(
        svgEl("circle", {
            cx: String(CX),
            cy: String(CY),
            r: "3",
            class: "widget-mark--dot-old",
        })
    );
    const beforeLine = svgEl("line", {
        x1: String(CX),
        y1: String(CY),
        class: "widget-mark--old",
    });
    const beforeDot = svgEl("circle", {
        r: "4",
        class: "widget-mark--dot-old",
    });
    const afterLine = svgEl("line", {
        x1: String(CX),
        y1: String(CY),
        class: "widget-mark--now",
    });
    const afterDot = svgEl("circle", { r: "4", class: "widget-mark--dot-now" });
    const pushLine = svgEl("line", { class: "widget-mark--plume" });
    const pushHead = svgEl("polygon", { class: "widget-mark--slug" });
    const beforeWord = svgEl(
        "text",
        { "text-anchor": "end", class: "widget-mark--label-old" },
        ""
    );
    const afterWord = svgEl("text", { class: "widget-mark--label-now" }, "");
    for (const node of [
        beforeLine,
        afterLine,
        pushLine,
        pushHead,
        beforeDot,
        afterDot,
        beforeWord,
        afterWord,
    ]) {
        svg.appendChild(node);
    }

    const stats = el("div", "widget__stats");
    const afterStat = stat(stats, "speed after 1 s");
    const gainedStat = stat(stats, "speed gained");
    const turnedStat = stat(stats, "velocity turned");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const v0 = Number(speed.input.value);
        const h = Number(heading.input.value);
        const p = Number(push.input.value);
        const result = rcsPush(v0, h, p, 1);
        const at = (v: [number, number]): [number, number] => [
            CX + v[0] * PX,
            CY - v[1] * PX,
        ];
        const [bx, by] = at(result.before);
        const [ax, ay] = at(result.after);
        beforeLine.setAttribute("x2", bx.toFixed(1));
        beforeLine.setAttribute("y2", by.toFixed(1));
        beforeDot.setAttribute("cx", bx.toFixed(1));
        beforeDot.setAttribute("cy", by.toFixed(1));
        afterLine.setAttribute("x2", ax.toFixed(1));
        afterLine.setAttribute("y2", ay.toFixed(1));
        afterDot.setAttribute("cx", ax.toFixed(1));
        afterDot.setAttribute("cy", ay.toFixed(1));
        // The stick's direction drawn from the velocity's tip, one second's
        // unbudgeted delta-v long.
        const rad = (p * Math.PI) / 180;
        const reach = RCS_ACCEL_M * PX;
        const px = bx + Math.sin(rad) * reach;
        const py = by - Math.cos(rad) * reach;
        pushLine.setAttribute("x1", bx.toFixed(1));
        pushLine.setAttribute("y1", by.toFixed(1));
        pushLine.setAttribute("x2", px.toFixed(1));
        pushLine.setAttribute("y2", py.toFixed(1));
        pushHead.setAttribute(
            "points",
            arrowPoints(px, py, Math.sin(rad), -Math.cos(rad))
        );
        beforeWord.setAttribute("x", (bx - 8).toFixed(1));
        beforeWord.setAttribute("y", (by - 8).toFixed(1));
        beforeWord.textContent = "before";
        afterWord.setAttribute("x", (ax + 8).toFixed(1));
        afterWord.setAttribute("y", (ay + 14).toFixed(1));
        afterWord.textContent = "after 1 s";
        const speedAfter = Math.hypot(result.after[0], result.after[1]);
        const gained = speedAfter - v0;
        const angle = (a: [number, number], b: [number, number]): number => {
            const la = Math.hypot(a[0], a[1]);
            const lb = Math.hypot(b[0], b[1]);
            if (la < 1e-6 || lb < 1e-6) return 0;
            const cos = clamp((a[0] * b[0] + a[1] * b[1]) / (la * lb), -1, 1);
            return (Math.acos(cos) * 180) / Math.PI;
        };
        const turned = angle(result.before, result.after);
        afterStat.textContent = metersPerSec(Math.round(speedAfter));
        gainedStat.textContent = `${gained >= 0 ? "+" : ""}${gained.toFixed(1)} m/s`;
        turnedStat.textContent = `${turned.toFixed(0)} deg`;
        const massWord = ` Hull mass x${mass.input.value}: same answer - the impulse is scaled by mass so every hull gets exactly this delta-v.`;
        readout.classList.remove("is-warn", "is-fault");
        if (result.free) {
            readout.textContent =
                `Free. The stick only slows the hull: ${metersPerSec(v0)} to ` +
                `${metersPerSec(Math.round(speedAfter))} in a second, the full ` +
                `${metersPerSec2(RCS_ACCEL_M)}, at the cap and past it.` +
                massWord;
        } else if (result.clamped) {
            readout.classList.add("is-warn");
            readout.textContent =
                `CLAMPED TO THE SPHERE. The push would leave the ${metersPerSec(RCS_CAP_M)} ` +
                `sphere, so it is held on the surface: the velocity TURNS ${turned.toFixed(0)} deg ` +
                `and gains ${gained.toFixed(1)} m/s. Reshuffle inside one sphere, never accumulate.` +
                massWord;
        } else if (result.tapered) {
            readout.textContent =
                `In the taper band. Inside the last ${metersPerSec(RCS_CAP_M * RCS_TAPER_FRACTION)} ` +
                `below the cap the push fades toward zero, so it feels like drag rather than a wall: ` +
                `+${gained.toFixed(1)} m/s this second, ${metersPerSec(Math.round(speedAfter))} after it.` +
                massWord;
        } else {
            readout.textContent =
                `Inside the sphere. The full ${metersPerSec2(RCS_ACCEL_M)} lands: ` +
                `+${gained.toFixed(1)} m/s this second, ${metersPerSec(Math.round(speedAfter))} after it.` +
                massWord;
        }
    };

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "A slice of the sphere through the two directions. The budget is " +
                "measured against a reference velocity - zero here, the orbital " +
                "velocity when the autopilot trims an orbit - and the sphere " +
                "never shrinks below where the ship already is: an overspeed " +
                "hull is held at its speed and may still turn."
        )
    );
    update();
}

// ---- v0.13.0: GOTO parks off the surface ---------------------------------

// The arrival leg GOTO and GotoPos share (`arrival_desired`,
// nova_ship/src/flight/autopilot.rs:374-387): centre distance = target radius
// + mover radius + margin, the margin being the GAP between the two surfaces.
// The mover's radius is its
// structural arm, the furthest live section face from the centre of mass
// (nova_ship/src/sections/hull_radius.rs:58-68), the same reach `hullState`
// computes. The margin defaults to FlightSettings::arrival_standoff
// (nova_ship/src/flight/state.rs:427), which used to be the whole distance
// from the target's CENTRE.
const ARRIVAL_STANDOFF_M = ARRIVAL_STANDOFF * METERS_PER_UNIT;

// Targets GOTO can size, in meters of radius, every one of them authored in
// meters: the menu gauntlet's foreground rock (base_content/scenarios/
// main_menu/gauntlet.rs:183, 10 m), a range beacon's orb (base_content/
// scenarios/tutorial/range.rs:481, 20 m), and the first shift's two planetoids
// (examples/playable/shared/first_shift_stage.rs:23,:40 - 950 m and 2 250 m).
const STANDOFF_TARGETS: [number, string][] = [
    [10, "menu rock"],
    [20, "range beacon"],
    [950, "small planetoid"],
    [2250, "large planetoid"],
];

// The Training Picket (`training_picket` in assets/base/ships/base.nova),
// the smallest crewed hull and the one the tutorial and drills fly: a slim
// dart of light plate with a dorsal spine, a PDC on the nose face, two bell
// drives and a port collar.
export const PICKET_CELLS: ShipPart[] = [
    cell("plate_0", -1, 0, -2, LIGHT_HULL, "hull"),
    cell("plate_1", -1, 0, -1, LIGHT_HULL, "hull"),
    cell("plate_2", -1, 0, 0, LIGHT_HULL, "hull"),
    cell("plate_3", -1, 0, 1, LIGHT_HULL, "hull"),
    cell("plate_4", 0, 0, -2, LIGHT_HULL, "hull"),
    cell("plate_5", 0, 0, -1, LIGHT_HULL, "hull"),
    cell("plate_6", 0, 0, 0, LIGHT_HULL, "hull"),
    cell("plate_7", 0, 0, 1, LIGHT_HULL, "hull"),
    cell("plate_8", 0, 0, 2, LIGHT_HULL, "hull"),
    cell("plate_9", 1, 0, -2, LIGHT_HULL, "hull"),
    cell("plate_10", 1, 0, -1, LIGHT_HULL, "hull"),
    cell("plate_11", 1, 0, 0, LIGHT_HULL, "hull"),
    cell("plate_12", 1, 0, 1, LIGHT_HULL, "hull"),
    cell("plate_13", 0, 1, 0, LIGHT_HULL, "spine"),
    cell("plate_14", 0, 1, 1, LIGHT_HULL, "spine"),
    cell("plate_15", 0, 0, -3, LIGHT_HULL, "nose"),
    cell("bridge", 0, 1, -1, CONTROLLER_CELL, "bridge"),
    cell("pdc", 0, 0, -3.75, PDC_MOUNT, "gun"),
    cell("drive_port", -1, 0, 2, BASIC_DRIVE, "drives"),
    cell("drive_starboard", 1, 0, 2, BASIC_DRIVE, "drives"),
    cell("port_collar", -2, 0, 0, DOCK_PORT, "collar"),
];

/** A hull's radius as GOTO measures it: the structural arm, in meters. */
export function hullRadiusMeters(parts: ShipPart[]): number {
    return hullState(parts).arm * METERS_PER_UNIT;
}

export interface ArrivalPark {
    /** Where the mover's centre stops, from the target's centre. */
    centreDistance: number;
    /** Surface to surface. */
    gap: number;
    /** The old rule: the margin alone, from the target's centre. */
    oldCentreDistance: number;
    /** The old rule's surface-to-surface gap; negative is inside the target. */
    oldGap: number;
}

export function arrivalPark(
    targetRadius: number,
    moverRadius: number,
    margin: number
): ArrivalPark {
    const centreDistance = Math.max(targetRadius, 0) + moverRadius + margin;
    return {
        centreDistance,
        gap: centreDistance - targetRadius - moverRadius,
        oldCentreDistance: margin,
        oldGap: margin - targetRadius - moverRadius,
    };
}

function initArrivalStandoff(host: HTMLElement): void {
    const picketRadius = hullRadiusMeters(PICKET_CELLS);
    const interceptorRadius = hullRadiusMeters(INTERCEPTOR_CELLS);
    header(
        host,
        "Arrival scope: the park point",
        "GOTO stops the ship's centre at the target's radius, plus the ship's " +
            "own radius, plus the margin - so the margin is the gap between " +
            "the two surfaces. The picket on the top row and the hull you " +
            "size on the bottom row are sent to the same mark."
    );

    const controls = el("div", "widget__controls");
    const targetName = (r: number): string => {
        const stop = STANDOFF_TARGETS.find(([radius]) => radius === r);
        return stop ? `${meters(r)} (${stop[1]})` : meters(r);
    };
    const target = control("target radius", 10, 2250, 10, 950, targetName, () =>
        update()
    );
    // The slider spans the two shipped hulls, whichever is the larger.
    const [[lo, loName], [hi, hiName]] = [
        [Math.round(picketRadius), "training picket"] as const,
        [Math.round(interceptorRadius), "interceptor"] as const,
    ].sort((a, b) => a[0] - b[0]);
    const hullName = (r: number): string =>
        r <= lo
            ? `${meters(r)} (${loName})`
            : r >= hi
              ? `${meters(r)} (${hiName})`
              : meters(r);
    const hull = control(
        "your hull radius",
        lo,
        hi,
        1,
        Math.round(interceptorRadius),
        hullName,
        () => update()
    );
    const margin = control(
        "arrival margin",
        0,
        1000,
        10,
        ARRIVAL_STANDOFF_M,
        (v) =>
            v === ARRIVAL_STANDOFF_M ? `${meters(v)} (shipped)` : meters(v),
        () => update()
    );
    controls.appendChild(target.row);
    controls.appendChild(hull.row);
    controls.appendChild(margin.row);

    // The target's limb is pinned at the left; its centre may lie off the
    // frame for a planetoid. Two rows share it.
    const PX = 0.14;
    const LIMB_X = 150;
    const ROW_Y = [66, 156];
    const TARGET_Y = (ROW_Y[0] + ROW_Y[1]) / 2;
    const svg = svgEl("svg", {
        viewBox: "0 0 560 220",
        role: "img",
        "aria-label":
            "The target's limb at the left; the picket and the sized hull " +
            "parked off it on two rows, with the old rule's park point " +
            "ghosted.",
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    const targetDisc = svgEl("circle", {
        cy: String(TARGET_Y),
        class: "widget-mark--shadow-stroke",
    });
    svg.appendChild(targetDisc);
    const limb = svgEl("line", {
        x1: String(LIMB_X),
        y1: "18",
        x2: String(LIMB_X),
        y2: "200",
        class: "widget-mark--gate",
    });
    svg.appendChild(limb);
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(LIMB_X - 6),
                y: "30",
                "text-anchor": "end",
                class: "widget-mark--axis",
            },
            "target surface"
        )
    );
    interface HullRow {
        ghost: SVGCircleElement;
        disc: SVGCircleElement;
        name: SVGTextElement;
        dim: SVGLineElement;
        dimWord: SVGTextElement;
    }
    const rows: HullRow[] = ROW_Y.map((y) => {
        const ghost = svgEl("circle", {
            cy: String(y),
            class: "widget-mark--old",
        });
        ghost.setAttribute("fill", "none");
        ghost.setAttribute("stroke-dasharray", "3 3");
        const disc = svgEl("circle", {
            cy: String(y),
            class: "widget-mark--ship",
        });
        const name = svgEl(
            "text",
            { y: String(y - 4), class: "widget-mark--label-now" },
            ""
        );
        const dim = svgEl("line", {
            y1: String(y + 24),
            y2: String(y + 24),
            class: "widget-mark--now",
        });
        const dimWord = svgEl(
            "text",
            {
                y: String(y + 38),
                "text-anchor": "middle",
                class: "widget-mark--label-now",
            },
            ""
        );
        for (const node of [ghost, disc, name, dim, dimWord])
            svg.appendChild(node);
        return { ghost, disc, name, dim, dimWord };
    });

    const stats = el("div", "widget__stats");
    const picketGap = stat(stats, "picket gap");
    const hullGap = stat(stats, "your gap");
    const centreStat = stat(stats, "your centre from theirs");
    const readout = el("p", "widget__readout");

    const place = (
        row: HullRow,
        radius: number,
        park: ArrivalPark,
        word: string
    ): void => {
        const targetR = Number(target.input.value);
        const cx = LIMB_X + (park.centreDistance - targetR) * PX;
        const r = Math.max(3, radius * PX);
        row.disc.setAttribute("cx", cx.toFixed(1));
        row.disc.setAttribute("r", r.toFixed(1));
        row.name.setAttribute("x", (cx + r + 6).toFixed(1));
        row.name.textContent = `${word}, ${meters(Math.round(radius))} radius`;
        const oldCx = LIMB_X + (park.oldCentreDistance - targetR) * PX;
        row.ghost.setAttribute("cx", oldCx.toFixed(1));
        row.ghost.setAttribute("r", r.toFixed(1));
        row.dim.setAttribute("x1", String(LIMB_X));
        row.dim.setAttribute("x2", (cx - r).toFixed(1));
        row.dimWord.setAttribute("x", ((LIMB_X + cx - r) / 2).toFixed(1));
        row.dimWord.textContent = `gap ${meters(park.gap)}`;
    };

    const update = (): void => {
        const targetR = Number(target.input.value);
        const mine = Number(hull.input.value);
        const m = Number(margin.input.value);
        targetDisc.setAttribute("cx", (LIMB_X - targetR * PX).toFixed(1));
        targetDisc.setAttribute("r", (targetR * PX).toFixed(1));
        const picketPark = arrivalPark(targetR, picketRadius, m);
        const minePark = arrivalPark(targetR, mine, m);
        place(rows[0], picketRadius, picketPark, "picket");
        place(rows[1], mine, minePark, "your hull");
        picketGap.textContent = meters(picketPark.gap);
        hullGap.textContent = meters(minePark.gap);
        centreStat.textContent = kilometers(minePark.centreDistance);
        readout.classList.remove("is-warn", "is-fault");
        const oldWord =
            minePark.oldGap < 0
                ? `${meters(-minePark.oldGap)} INSIDE the target`
                : `${meters(minePark.oldGap)} clear`;
        if (minePark.oldGap < 0) readout.classList.add("is-warn");
        readout.textContent =
            `Both hulls stop ${meters(m)} off the surface. Your ${meters(mine)} ` +
            `hull parks its centre ${kilometers(minePark.centreDistance)} from ` +
            `the target's; the picket's ${kilometers(picketPark.centreDistance)}. ` +
            `The old rule stopped every ship ${meters(m)} from the CENTRE, ` +
            `which would put your hull ${oldWord} - the dashed ghost.`;
    };

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "Hull radii are the structural arm of each block hull's cell plan " +
                `(picket ${meters(Math.round(picketRadius))}, interceptor ` +
                `${meters(Math.round(interceptorRadius))}), the furthest section ` +
                "face from the centre of mass - the same figure the flight " +
                "envelope reads. A GOTO that ends at a planetoid also lifts " +
                "the park point to the ORBIT band's floor; that lift is not " +
                "drawn here."
        )
    );
    update();
}

// ---- command-catalog: 45 commands in two groups --------------------------

// The two groups a player reads the catalog in (nova_command/src/commands.rs,
// `CommandGroupType`), and the four classes the v0.13.0 snapshot lists. The
// arming gate is one check in the dispatcher (nova_console/src/dispatch.rs): a
// Cheat other than `cheats enable` is refused while cheats are not armed. The
// live rows are COMMAND_CATALOG (nova_command/src/commands.rs).
export type CommandClass =
    "Normal" | "Utility" | "ReadOnly" | "Setting" | "Cheat";

export interface CommandRow {
    name: string;
    usage: string;
    cls: CommandClass;
    what: string;
}

export const COMMAND_ROWS: CommandRow[] = [
    {
        name: "help",
        usage: "help [command]",
        cls: "Normal",
        what: "show every command, or explain one",
    },
    {
        name: "commands",
        usage: "commands [normal|cheat]",
        cls: "Normal",
        what: "list every command, or one group",
    },
    {
        name: "clear",
        usage: "clear",
        cls: "Normal",
        what: "restore this shell's introduction",
    },
    {
        name: "close",
        usage: "close",
        cls: "Normal",
        what: "close the terminal and return to what was underneath",
    },
    {
        name: "version",
        usage: "version",
        cls: "Normal",
        what: "show the game version",
    },
    {
        name: "status",
        usage: "status",
        cls: "Normal",
        what: "show a compact run and world summary",
    },
    {
        name: "scenario",
        usage: "scenario",
        cls: "Normal",
        what: "show the current scenario, state and outcome",
    },
    {
        name: "scenario load",
        usage: "scenario load <id>",
        cls: "Normal",
        what: "abandon this attempt and load a fresh scenario",
    },
    {
        name: "ships",
        usage: "ships",
        cls: "Normal",
        what: "list live hulls, stations included",
    },
    {
        name: "ship",
        usage: "ship <ship>",
        cls: "Normal",
        what: "inspect one hull",
    },
    {
        name: "stations",
        usage: "stations",
        cls: "Normal",
        what: "list live stations",
    },
    {
        name: "station",
        usage: "station <station>",
        cls: "Normal",
        what: "inspect one station",
    },
    {
        name: "sections",
        usage: "sections [ship]",
        cls: "Normal",
        what: "list a hull's sections",
    },
    {
        name: "section",
        usage: "section <ship> <section>",
        cls: "Normal",
        what: "inspect one section of one hull",
    },
    {
        name: "inventory",
        usage: "inventory [target]",
        cls: "Normal",
        what: "list a hull's items and load",
    },
    {
        name: "credits",
        usage: "credits [target]",
        cls: "Normal",
        what: "show a hull's credits",
    },
    {
        name: "research",
        usage: "research [node]",
        cls: "Normal",
        what: "show the research tree, or inspect one node",
    },
    {
        name: "where",
        usage: "where [target]",
        cls: "Normal",
        what: "show the sector and position of a hull",
    },
    {
        name: "objectives",
        usage: "objectives",
        cls: "Normal",
        what: "list the open objectives",
    },
    {
        name: "log",
        usage: "log",
        cls: "Normal",
        what: "print comms, objective updates and ship events",
    },
    {
        name: "variables",
        usage: "variables [name]",
        cls: "Normal",
        what: "list scenario variables, or read one",
    },
    {
        name: "bindings",
        usage: "bindings [action]",
        cls: "Normal",
        what: "list input actions, or inspect one",
    },
    {
        name: "settings",
        usage: "settings",
        cls: "Normal",
        what: "show all current settings",
    },
    {
        name: "graphics",
        usage: "graphics [preset]",
        cls: "Normal",
        what: "print or change the graphics quality preset",
    },
    {
        name: "volume",
        usage: "volume [channel [value]]",
        cls: "Normal",
        what: "print or change a mixer channel's volume",
    },
    {
        name: "window",
        usage: "window [mode]",
        cls: "Normal",
        what: "print or change the window mode",
    },
    {
        name: "bind",
        usage: "bind <action> <input>",
        cls: "Normal",
        what: "rebind one input action",
    },
    {
        name: "bind reset",
        usage: "bind reset <action>",
        cls: "Normal",
        what: "restore one action's registered default",
    },
    {
        name: "encounters",
        usage: "encounters",
        cls: "Normal",
        what: "list the loaded encounters and the live one",
    },
    {
        name: "cheats status",
        usage: "cheats status",
        cls: "Normal",
        what: "report arming and run-mark state",
    },
    {
        name: "cheats enable",
        usage: "cheats enable",
        cls: "Cheat",
        what: "arm cheats and mark this run, one way",
    },
    {
        name: "give",
        usage: "give <target> <item> [count]",
        cls: "Cheat",
        what: "add items to a hull's hold",
    },
    {
        name: "take",
        usage: "take <target> <item> [count]",
        cls: "Cheat",
        what: "remove items from a hull's hold",
    },
    {
        name: "credits add",
        usage: "credits <target> add <amount>",
        cls: "Cheat",
        what: "add a signed amount to a hull's credits",
    },
    {
        name: "credits set",
        usage: "credits <target> set <amount>",
        cls: "Cheat",
        what: "set a hull's credits",
    },
    {
        name: "ammo refill",
        usage: "ammo <ship> refill [section]",
        cls: "Cheat",
        what: "refill every finite magazine, or one",
    },
    {
        name: "ammo infinite",
        usage: "ammo <ship> infinite <on|off>",
        cls: "Cheat",
        what: "turn unlimited ammunition on or off",
    },
    {
        name: "rcs refill",
        usage: "rcs <target> refill",
        cls: "Cheat",
        what: "refill a hull's RCS budget",
    },
    {
        name: "repair",
        usage: "repair <target> [section]",
        cls: "Cheat",
        what: "restore a hull's surviving sections, or one",
    },
    {
        name: "research unlock",
        usage: "research unlock <node|T2|T3>",
        cls: "Cheat",
        what: "finish one level of a node and its missing prerequisites",
    },
    {
        name: "encounter start",
        usage: "encounter start <id>",
        cls: "Cheat",
        what: "fire one encounter ahead of the player ship",
    },
    {
        name: "teleport near",
        usage: "teleport <ship> near <target>",
        cls: "Cheat",
        what: "put a ship beside another hull",
    },
    {
        name: "teleport to",
        usage: "teleport <ship> to <sector> <x> <y> <z>",
        cls: "Cheat",
        what: "put a ship meters off a sector's centre",
    },
    {
        name: "dock",
        usage: "dock <ship> <target> [port]",
        cls: "Cheat",
        what: "dock a ship at a hull's free port",
    },
    {
        name: "undock",
        usage: "undock <ship>",
        cls: "Cheat",
        what: "let a docked ship go",
    },
];

// The rows the v0.13.0 news page displayed before the command replacement, kept
// as that snapshot. They are not the exact catalog of the v0.13.0 tag.
export const V0130_COMMAND_ROWS: CommandRow[] = [
    {
        name: "help",
        usage: "help [command]",
        cls: "Utility",
        what: "this text, or one command's usage, class, arguments and examples",
    },
    {
        name: "commands",
        usage: "commands [class]",
        cls: "Utility",
        what: "the whole catalog, or one class of it",
    },
    {
        name: "clear",
        usage: "clear",
        cls: "Utility",
        what: "restore this shell's introduction",
    },
    {
        name: "close",
        usage: "close",
        cls: "Utility",
        what: "close the terminal and return to what was underneath",
    },
    {
        name: "scenario load",
        usage: "scenario load <id>",
        cls: "Utility",
        what: "abandon this attempt and load a fresh scenario",
    },
    {
        name: "status",
        usage: "status",
        cls: "ReadOnly",
        what: "a compact run and world summary",
    },
    {
        name: "scenario",
        usage: "scenario",
        cls: "ReadOnly",
        what: "the current scenario, its state and its outcome",
    },
    {
        name: "ships",
        usage: "ships",
        cls: "ReadOnly",
        what: "live ships by id",
    },
    {
        name: "ship",
        usage: "ship <id>",
        cls: "ReadOnly",
        what: "one ship: side, integrity, sections, magazines",
    },
    {
        name: "sections",
        usage: "sections <ship-id>",
        cls: "ReadOnly",
        what: "that ship's sections, with integrity and ammunition",
    },
    {
        name: "section",
        usage: "section <ship-id> <section-id>",
        cls: "ReadOnly",
        what: "one section of one ship",
    },
    {
        name: "objectives",
        usage: "objectives",
        cls: "ReadOnly",
        what: "the open objectives",
    },
    {
        name: "log",
        usage: "log",
        cls: "ReadOnly",
        what: "the flight log: comms, objective updates and ship events",
    },
    {
        name: "variables",
        usage: "variables",
        cls: "ReadOnly",
        what: "the scenario's variables",
    },
    {
        name: "variable",
        usage: "variable <name>",
        cls: "ReadOnly",
        what: "one of them",
    },
    {
        name: "bindings",
        usage: "bindings [action]",
        cls: "ReadOnly",
        what: "every input action and what it is bound to, or one of them",
    },
    {
        name: "settings",
        usage: "settings",
        cls: "ReadOnly",
        what: "every current setting",
    },
    {
        name: "cheats status",
        usage: "cheats status",
        cls: "ReadOnly",
        what: "whether cheats are armed, and whether the run is marked",
    },
    {
        name: "graphics",
        usage: "graphics [low|medium|high]",
        cls: "Setting",
        what: "the graphics-quality preset",
    },
    {
        name: "volume",
        usage: "volume [master|effects|interface [0..1]]",
        cls: "Setting",
        what: "one mixer channel",
    },
    {
        name: "window",
        usage: "window [windowed|borderless]",
        cls: "Setting",
        what: "the window mode",
    },
    {
        name: "bind",
        usage: "bind <action> <source>",
        cls: "Setting",
        what: "rebind one action",
    },
    {
        name: "bind reset",
        usage: "bind reset <action>",
        cls: "Setting",
        what: "put an action back on its default",
    },
    {
        name: "cheats enable",
        usage: "cheats enable",
        cls: "Cheat",
        what: "arm cheats and mark this run, one way",
    },
    {
        name: "ammo infinite",
        usage: "ammo infinite <ship-id> <on|off>",
        cls: "Cheat",
        what: "unlimited ammunition on one ship's weapons",
    },
    {
        name: "ammo refill",
        usage: "ammo refill <ship-id>",
        cls: "Cheat",
        what: "top up every finite magazine on a ship",
    },
    {
        name: "ammo refill section",
        usage: "ammo refill section <ship-id> <section-id>",
        cls: "Cheat",
        what: "top up one magazine",
    },
];

// Whether the dispatcher runs the command: every class but Cheat always,
// `cheats enable` always, any other cheat only once armed.
export function commandAllowed(
    name: string,
    cls: CommandClass,
    armed: boolean
): boolean {
    return cls !== "Cheat" || name === "cheats enable" || armed;
}

// data-release="0.13.0" shows the archived v0.13.0 snapshot in its own words;
// without it the widget shows the current catalog.
function initCommandCatalog(host: HTMLElement): void {
    const release = host.dataset.release;
    if (release !== undefined && release !== "0.13.0") {
        host.appendChild(
            el("p", "widget__note", `No command release named "${release}".`)
        );
        return;
    }
    const archived = release === "0.13.0";
    const rows = archived ? V0130_COMMAND_ROWS : COMMAND_ROWS;
    const groups = [...new Set(rows.map((row) => row.cls))];
    header(
        host,
        "Command shell: the catalog",
        `${rows.length} commands in ${archived ? "four classes. Filter by class" : "two groups. Filter by group"}, ` +
            "then arm cheats and see what changes: the refused rows, the " +
            "header, and the mark on the run."
    );

    let armed = false;
    let filter: CommandClass | null = null;
    const shell = el("div", "widget__shell");
    const shellTitle = el(
        "span",
        "widget__shell-title",
        "NOVA OS v0.13.0 // COMMANDS"
    );
    const shellState = el("span", "widget__shell-state", "CHEATS: OFF");
    shell.appendChild(shellTitle);
    shell.appendChild(shellState);

    const filterKeys = keyRow(
        ["ALL", ...groups.map((group) => group.toUpperCase())],
        0,
        (index) => {
            filter = index === 0 ? null : groups[index - 1];
            update();
        }
    );
    const actions = el("div", "widget__keys");
    const enable = el("button", "widget__btn", "cheats enable");
    enable.type = "button";
    const fresh = el("button", "widget__btn", "scenario load <id>");
    fresh.type = "button";
    let last = "";
    enable.addEventListener("click", () => {
        last = armed ? "already" : "armed";
        armed = true;
        update();
    });
    fresh.addEventListener("click", () => {
        last = armed ? "cleared" : "fresh";
        armed = false;
        update();
    });
    actions.appendChild(enable);
    actions.appendChild(fresh);

    const list = el("div", "widget__cmds");
    const rowNodes = rows.map((row) => {
        const node = el("div", "widget__cmd");
        if (row.cls === "Cheat") node.classList.add("is-cheat");
        node.appendChild(el("code", undefined, row.usage));
        node.appendChild(
            el("span", "widget__cmd-class", row.cls.toLowerCase())
        );
        node.appendChild(el("span", "widget__cmd-what", row.what));
        list.appendChild(node);
        return node;
    });

    const stats = el("div", "widget__stats");
    const shownStat = stat(stats, "shown");
    const runStat = stat(stats, "would run");
    const refusedStat = stat(stats, "refused");
    const markStat = stat(stats, "run");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        shell.classList.toggle("is-armed", armed);
        shellState.textContent = armed
            ? "CHEATS: ON - RUN MARKED"
            : "CHEATS: OFF";
        enable.classList.toggle("is-hot", armed);
        enable.setAttribute("aria-pressed", String(armed));
        let shown = 0;
        let refused = 0;
        for (const [index, row] of rows.entries()) {
            const visible = filter === null || row.cls === filter;
            const allowed = commandAllowed(row.name, row.cls, armed);
            rowNodes[index].hidden = !visible;
            rowNodes[index].classList.toggle("is-refused", !allowed);
            if (!visible) continue;
            shown += 1;
            if (!allowed) refused += 1;
        }
        shownStat.textContent = String(shown);
        runStat.textContent = String(shown - refused);
        refusedStat.textContent = String(refused);
        markStat.textContent = armed ? "MARKED" : "clean";
        readout.classList.remove("is-warn", "is-fault");
        const cheats = rows.filter((row) => row.cls === "Cheat").length;
        if (!armed) {
            if (last === "cleared") {
                readout.textContent =
                    "A fresh scenario is a fresh run: cheats disarmed, mark " +
                    `cleared. ${cheats - 1} cheats refused again until the next ` +
                    "`cheats enable`.";
            } else {
                readout.textContent =
                    `Run clean. ${cheats - 1} cheats are refused - cheats are not ` +
                    "armed; run `cheats enable` first. Everything else runs, " +
                    "and none of it marks the run.";
            }
            return;
        }
        readout.classList.add("is-warn");
        readout.textContent =
            last === "already"
                ? "Already armed. Arming is one way: the second `cheats enable` " +
                  "changes nothing, and the mark is already on the run."
                : "Cheats armed. THIS RUN IS MARKED. Every cheat now runs, and " +
                  "the mark stays until a fresh scenario is loaded - " +
                  "`scenario load <id>` clears it.";
    };

    host.appendChild(shell);
    host.appendChild(filterKeys.row);
    host.appendChild(actions);
    host.appendChild(list);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "The gate is one check in the dispatcher, not one in each cheat: " +
                `${archived ? "a class" : "the group"} is the permission model. ` +
                "`cheats status` reads the " +
                "two flags without touching either. Tab completion draws " +
                "ship and section ids from the live world, so a cheat names " +
                "a section that exists."
        )
    );
    update();
}

// ---- v0.13.0: three ceilings on one impact --------------------------------

// The per-frame ceilings: 64 craters of a material chipped a frame
// (nova_gameplay/src/integrity/spew.rs `SHARD_EMITTERS`), 24 wreck-piece
// activations a frame (integrity/chunk.rs), and the pre-cut centre-of-mass
// walk once per root per frame (nova_ship/src/sections/integrity.rs). A wide
// crater throws the kinetic and pierce looks' ceiling of seven chips
// (spew.rs `KINETIC_SHARDS`/`PIERCE_SHARDS`, clamped in `count`).
//
// The chip ceiling counts CRATERS, not chips. Chips are GPU particles now, so
// a crater is a burst out of one pooled emitter, and the pool of a material
// grows to `SHARD_EMITTERS` and no further - the 65th crater of that material
// in one frame finds every emitter fired and throws nothing at all. Seven
// chips to a wide crater puts the frame's metal ceiling at 448.
//
// The walk's cost is the stress_hull_collapse range's record: 55.18 ms for
// the 1088 sections of one siege salvo before, 0.87 ms for 1063 after, scaled
// here per section. The stress hull is 1296 cells, and its 720-piece collapse
// is the activation queue's record.
export const SHARD_EMITTERS = 64;
export const CHUNK_ACTIVATIONS_PER_FRAME = 24;
export const CHIPS_PER_WIDE_CRATER = 7;
const STRESS_HULL_CELLS = 1296;
const WALK_MS_PER_SECTION_OLD = 55.18 / 1088;
const WALK_MS_PER_SECTION_NEW = 0.87 / 1063;

export interface CollapseBudget {
    walksOld: number;
    walksNew: number;
    walkMsOld: number;
    walkMsNew: number;
    chipsOld: number;
    chipsNew: number;
    /** Craters that arrive after the frame's emitters are all spent and
     * throw nothing at all. */
    unchipped: number;
    piecesOld: number;
    piecesNew: number;
    /** Frames the activation queue takes to make every piece solid. */
    shedFrames: number;
}

export function collapseBudget(
    sections: number,
    craters: number
): CollapseBudget {
    const chipsOld = craters * CHIPS_PER_WIDE_CRATER;
    const chipped = Math.min(craters, SHARD_EMITTERS);
    return {
        walksOld: sections,
        walksNew: 1,
        walkMsOld: sections * WALK_MS_PER_SECTION_OLD,
        walkMsNew: sections * WALK_MS_PER_SECTION_NEW,
        chipsOld,
        chipsNew: chipped * CHIPS_PER_WIDE_CRATER,
        // The budget is spent in CRATERS, one pooled emitter each: a crater
        // that finds every emitter of its material already fired this frame
        // is refused whole (spew.rs, the `else` past `SHARD_EMITTERS`), so
        // there is no short carve at the end. 64 craters chip in full and the
        // 65th on throws nothing.
        unchipped: craters - chipped,
        piecesOld: sections,
        piecesNew: Math.min(sections, CHUNK_ACTIVATIONS_PER_FRAME),
        shedFrames: Math.ceil(sections / CHUNK_ACTIVATIONS_PER_FRAME),
    };
}

function initCollapseBudget(host: HTMLElement): void {
    header(
        host,
        "Frame scope: one impact, three ceilings",
        "A shot destroys some sections and opens some craters in one frame. " +
            "Drag both and compare what that frame used to cost with what it " +
            "may cost now: the centre-of-mass walks, the carve chips, and " +
            "the wreck pieces going solid."
    );

    const controls = el("div", "widget__controls");
    const sections = control(
        "sections destroyed",
        1,
        STRESS_HULL_CELLS,
        1,
        720,
        (v) =>
            v === STRESS_HULL_CELLS
                ? `${v} (the whole stress hull)`
                : String(v),
        () => update()
    );
    const craters = control(
        "craters opened",
        1,
        STRESS_HULL_CELLS,
        1,
        600,
        (v) => String(v),
        () => update()
    );
    controls.appendChild(sections.row);
    controls.appendChild(craters.row);

    // Three before/after pairs, each on its own scale: the frame before is
    // the full bar, the frame now is the fill.
    const ROWS: [string, string][] = [
        ["CENTRE-OF-MASS WALKS", "per frame"],
        ["CARVE CHIPS", "per frame"],
        ["WRECK PIECES MADE SOLID", "per frame"],
    ];
    const BAR_X = 210;
    const BAR_W = 320;
    const svg = svgEl("svg", {
        viewBox: "0 0 560 180",
        role: "img",
        "aria-label":
            "Three bars, one per ceiling, the frame's cost before as the full " +
            "bar and now as the fill.",
    });
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    interface BarRow {
        fill: SVGRectElement;
        before: SVGTextElement;
        now: SVGTextElement;
    }
    const bars: BarRow[] = ROWS.map(([word, detail], index) => {
        const y = 28 + index * 52;
        svg.appendChild(
            svgEl(
                "text",
                { x: "16", y: String(y + 4), class: "widget-mark--word" },
                word
            )
        );
        svg.appendChild(
            svgEl(
                "text",
                { x: "16", y: String(y + 18), class: "widget-mark--detail" },
                detail
            )
        );
        svg.appendChild(
            svgEl("rect", {
                x: String(BAR_X),
                y: String(y - 8),
                width: String(BAR_W),
                height: "16",
                class: "widget-mark--barframe",
            })
        );
        const fill = svgEl("rect", {
            x: String(BAR_X),
            y: String(y - 8),
            width: "0",
            height: "16",
            class: "widget-mark--barfill",
        });
        svg.appendChild(fill);
        const before = svgEl(
            "text",
            {
                x: String(BAR_X + BAR_W),
                y: String(y + 24),
                "text-anchor": "end",
                class: "widget-mark--label-old",
            },
            ""
        );
        const now = svgEl(
            "text",
            {
                x: String(BAR_X),
                y: String(y + 24),
                class: "widget-mark--label-now",
            },
            ""
        );
        svg.appendChild(before);
        svg.appendChild(now);
        return { fill, before, now };
    });

    const stats = el("div", "widget__stats");
    const walkStat = stat(stats, "walk, before to now");
    const chipStat = stat(stats, "chips this frame");
    const pieceStat = stat(stats, "pieces solid over");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        const s = Number(sections.input.value);
        const c = Number(craters.input.value);
        const b = collapseBudget(s, c);
        const pairs: [number, number, string, string][] = [
            [
                b.walksOld,
                b.walksNew,
                `${b.walksOld} walks, ${b.walkMsOld.toFixed(1)} ms`,
                `1 walk, ${b.walkMsNew.toFixed(2)} ms`,
            ],
            [
                b.chipsOld,
                b.chipsNew,
                `${b.chipsOld} chips`,
                `${b.chipsNew} chips`,
            ],
            [
                b.piecesOld,
                b.piecesNew,
                `${b.piecesOld} pieces at once`,
                `${b.piecesNew} a frame`,
            ],
        ];
        for (const [
            index,
            [before, now, beforeWord, nowWord],
        ] of pairs.entries()) {
            const share = before > 0 ? now / before : 0;
            bars[index].fill.setAttribute("width", (share * BAR_W).toFixed(1));
            bars[index].before.textContent = `before: ${beforeWord}`;
            bars[index].now.textContent = `now: ${nowWord}`;
        }
        walkStat.textContent = `${b.walkMsOld.toFixed(1)} ms to ${b.walkMsNew.toFixed(2)} ms`;
        chipStat.textContent = `${b.chipsNew} of ${b.chipsOld}`;
        pieceStat.textContent = `${b.shedFrames} frame${b.shedFrames === 1 ? "" : "s"}`;
        readout.classList.remove("is-warn");
        const underEvery =
            s <= CHUNK_ACTIVATIONS_PER_FRAME && c <= SHARD_EMITTERS;
        if (underEvery) {
            readout.textContent =
                `Under every ceiling. ${s} section${s === 1 ? "" : "s"} and ${c} ` +
                `crater${c === 1 ? "" : "s"} fit in one frame's budget: every ` +
                "chip is thrown, every piece goes solid at once, and the walk " +
                "only ran once anyway. The ceilings cost a small hit nothing.";
            return;
        }
        readout.classList.add("is-warn");
        readout.textContent =
            `Before, this frame walked the hull ${b.walksOld} times ` +
            `(${b.walkMsOld.toFixed(1)} ms), threw ${b.chipsOld} chips and grew ` +
            `${b.piecesOld} colliders at once. Now it walks once ` +
            `(${b.walkMsNew.toFixed(2)} ms), throws ${b.chipsNew} chips` +
            (b.unchipped > 0
                ? ` - the ${b.unchipped} craters that arrive late go unchipped, ` +
                  "in a frame already throwing real severed geometry -"
                : "") +
            ` and makes ${b.piecesNew} pieces solid a frame, the last of ` +
            `${b.piecesOld} on frame ${b.shedFrames}` +
            (b.shedFrames >= 30 ? " (about half a second at 60)." : ".");
    };

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "The walk's milliseconds are the stress range's measured salvo " +
                "(55 ms for 1,088 sections before, 0.87 ms for 1,063 after) " +
                "scaled per section; a real frame's cost depends on the hull. " +
                "A pending wreck piece is drawn and moves with its hull " +
                "before it goes solid; it cannot be flown into yet."
        )
    );
    update();
}

// The cargo intake, from crates/nova_authoring/src/base_content/sections/
// cargo_intake.rs: INTAKE_CELLS 3 x 2 x 1, capture_gap 1 m, aperture
// 22.2 x 15.3 m, eject_speed 3 m/s, pull_range 120 m, pull_speed 8 m/s. The
// runtime is crates/nova_ship/src/sections/cargo_intake_section.rs:
// CARGO_CANISTER_SIZE 0.94 x 0.58 x 0.58 units; a canister whose centre is in
// front of the face and within pull_range of the face centre is in reach
// (in_pull_reach); with cargo room for one whole item
// (CargoCanister::fits_any in crates/nova_gameplay/src/inventory.rs) it opens
// the door (run_cargo_intakes) and moves straight at the trigger at
// pull_speed, door open or not (pull_canisters_to_intakes); the take is a
// contact with nonnegative penetration into the trigger box, whatever the
// door does, and moves every whole item that fits, leaving the rest
// (take_fitting); a drop is born half a canister deep + capture_gap +
// CARGO_CANISTER_CLEARANCE 0.05 units off the face.
const INTAKE_HEIGHT_M = 20;
const INTAKE_DEPTH_M = 10;
const INTAKE_APERTURE_WIDTH_M = 22.2;
const INTAKE_APERTURE_HEIGHT_M = 15.3;
const INTAKE_CAPTURE_GAP_M = 1;
const INTAKE_EJECT_MPS = 3;
const INTAKE_PULL_M = 120;
const INTAKE_PULL_MPS = 8;
const CANISTER_LENGTH_M = 9.4;
const CANISTER_SIDE_M = 5.8;
const INTAKE_BIRTH_M = CANISTER_SIDE_M / 2 + INTAKE_CAPTURE_GAP_M + 0.5;

/** What one intake does with one canister in the widget's side view. */
export interface IntakeTake {
    /** The canister's centre is in front of the face, within 120 m of it, and cargo has room for an item: it is pulled in and the door opens. */
    doorOpens: boolean;
    /** The canister's outline meets the 1 m slab in front of the opening. */
    touchesSlab: boolean;
    /** The slab is touched and cargo has room: every whole item that fits goes in. */
    taken: boolean;
}

/**
 * The intake verdict in the side plane: the canister's nearest point sits
 * `gapM` out from the face, its centre `upM` up the face, and its long axis
 * turns `tiltDeg` from the face's up axis (90 is end-on). The slab test is an
 * inclusive separating-axis test of two outlines, an illustration of the
 * game's 3D contact, which alone decides a take.
 */
export function cargoIntakeTake(
    gapM: number,
    upM: number,
    tiltDeg: number,
    holdHasRoom: boolean
): IntakeTake {
    const tilt = (tiltDeg * Math.PI) / 180;
    // Unit axes in (out, up) coordinates.
    const long: [number, number] = [Math.sin(tilt), Math.cos(tilt)];
    const side: [number, number] = [Math.cos(tilt), -Math.sin(tilt)];
    const halfLong = CANISTER_LENGTH_M / 2;
    const halfSide = CANISTER_SIDE_M / 2;
    const halfOut = halfLong * Math.abs(long[0]) + halfSide * Math.abs(side[0]);
    const halfUp = halfLong * Math.abs(long[1]) + halfSide * Math.abs(side[1]);
    const out = gapM + halfOut;
    const slabOut = INTAKE_CAPTURE_GAP_M / 2;
    const slabUp = INTAKE_APERTURE_HEIGHT_M / 2;
    const overlapsOn = (axis: [number, number], canisterHalf: number) =>
        Math.abs((out - slabOut) * axis[0] + upM * axis[1]) <=
        canisterHalf + slabOut * Math.abs(axis[0]) + slabUp * Math.abs(axis[1]);
    const touchesSlab =
        gapM <= INTAKE_CAPTURE_GAP_M &&
        Math.abs(upM) <= halfUp + slabUp &&
        overlapsOn(long, halfLong) &&
        overlapsOn(side, halfSide);
    return {
        doorOpens: holdHasRoom && Math.hypot(out, upM) <= INTAKE_PULL_M,
        touchesSlab,
        taken: touchesSlab && holdHasRoom,
    };
}

function initCargoIntakeTake(host: HTMLElement): void {
    header(
        host,
        "Intake scope: pull and take",
        "A side view, door looking right, to scale. Move and turn a canister. " +
            "The pull and the door go by the canister's centre; the take goes " +
            "by any part of it in the thin slab in front of the opening."
    );

    const controls = el("div", "widget__controls");
    const gap = control(
        "gap to the face",
        0,
        120,
        0.5,
        6,
        (v) => meters(v, 1),
        () => update()
    );
    const up = control(
        "centre up the face",
        -30,
        30,
        0.5,
        0,
        (v) => (v > 0 ? `+${meters(v, 1)}` : meters(v, 1)),
        () => update()
    );
    const tilt = control(
        "long axis",
        0,
        90,
        5,
        90,
        (v) =>
            v === 90
                ? "90 deg (end-on)"
                : v === 0
                  ? "0 deg (along the face)"
                  : `${v} deg`,
        () => update()
    );
    controls.appendChild(gap.row);
    controls.appendChild(up.row);
    controls.appendChild(tilt.row);
    let room = true;
    const keys = el("div", "widget__keys");
    const roomKey = el("button", "widget__btn is-on", "CARGO HAS ROOM");
    roomKey.type = "button";
    roomKey.setAttribute("aria-pressed", "true");
    roomKey.addEventListener("click", () => {
        room = !room;
        roomKey.textContent = room ? "CARGO HAS ROOM" : "CARGO FULL";
        roomKey.classList.toggle("is-on", room);
        roomKey.setAttribute("aria-pressed", String(room));
        update();
    });
    keys.appendChild(roomKey);

    // 2.5 px to the meter. The intake's box at the left, its door face at FX
    // looking right, the pull range half-disc in front of the face centre;
    // the plot clips the disc above and below the face.
    const S = 2.5;
    const FX = 50;
    const FY = 126;
    const reach = INTAKE_PULL_M * S;
    const slabH = INTAKE_APERTURE_HEIGHT_M * S;
    const svg = svgEl("svg", {
        viewBox: "0 0 380 252",
        role: "img",
        "aria-label":
            "Side view of the intake: the door face, the 120 m pull range in " +
            "front of it, the 1 m slab across the opening, and the canister " +
            "you place.",
    });
    const add = <
        K extends "circle" | "line" | "path" | "polygon" | "rect" | "text",
    >(
        tag: K,
        attrs: Record<string, number | string>,
        words?: string
    ): SVGElementTagNameMap[K] => {
        const strings: Record<string, string> = {};
        for (const [k, v] of Object.entries(attrs)) strings[k] = String(v);
        return svg.appendChild(svgEl(tag, strings, words));
    };
    add("text", { x: 10, y: 18, class: "widget-mark--axis" }, "SIDE VIEW");
    const range = add("path", {
        d: `M ${FX} ${FY - reach} A ${reach} ${reach} 0 0 1 ${FX} ${FY + reach} Z`,
        class: "widget-mark--reach",
    });
    add(
        "text",
        {
            x: FX + reach - 6,
            y: 18,
            "text-anchor": "end",
            class: "widget-mark--axis",
        },
        `pull range ${INTAKE_PULL_M} m`
    );
    add("rect", {
        x: FX - INTAKE_DEPTH_M * S,
        y: FY - (INTAKE_HEIGHT_M * S) / 2,
        width: INTAKE_DEPTH_M * S,
        height: INTAKE_HEIGHT_M * S,
        class: "widget-mark--section",
    });
    add(
        "text",
        {
            x: FX - (INTAKE_DEPTH_M * S) / 2,
            y: FY + (INTAKE_HEIGHT_M * S) / 2 + 14,
            "text-anchor": "middle",
            class: "widget-mark--axis",
        },
        "intake"
    );
    const slab = add("rect", {
        x: FX,
        y: FY - slabH / 2,
        width: INTAKE_CAPTURE_GAP_M * S,
        height: slabH,
    });
    add(
        "text",
        {
            x: FX + 6,
            y: FY - slabH / 2 - 4,
            class: "widget-mark--label-now",
        },
        `${INTAKE_CAPTURE_GAP_M} m slab`
    );
    const centreLine = add("line", {
        x1: FX,
        y1: FY,
        class: "widget-mark--ray",
    });
    const canister = add("polygon", { points: "" });
    const centreDot = add("circle", { r: 2.5, class: "widget-mark--dot-now" });

    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    const stack = el("div", "widget__stack");
    const readout = el("p", "widget__readout");
    readout.setAttribute("aria-live", "polite");

    const update = (): void => {
        const g = Number(gap.input.value);
        const u = Number(up.input.value);
        const t = Number(tilt.input.value);
        const verdict = cargoIntakeTake(g, u, t, room);
        const rad = (t * Math.PI) / 180;
        const halfOut =
            (CANISTER_LENGTH_M / 2) * Math.sin(rad) +
            (CANISTER_SIDE_M / 2) * Math.cos(rad);
        const out = g + halfOut;
        const centreM = Math.hypot(out, u);
        // Screen y grows down; the face's up axis is screen up.
        const cx = FX + out * S;
        const cy = FY - u * S;
        const corners = [
            [1, 1],
            [1, -1],
            [-1, -1],
            [-1, 1],
        ].map(([a, b]) => {
            const o =
                a * (CANISTER_LENGTH_M / 2) * Math.sin(rad) +
                b * (CANISTER_SIDE_M / 2) * Math.cos(rad);
            const v =
                a * (CANISTER_LENGTH_M / 2) * Math.cos(rad) -
                b * (CANISTER_SIDE_M / 2) * Math.sin(rad);
            return `${(cx + o * S).toFixed(1)},${(cy - v * S).toFixed(1)}`;
        });
        canister.setAttribute("points", corners.join(" "));
        canister.setAttribute(
            "class",
            "widget-mark--section" +
                (verdict.taken
                    ? " is-hit"
                    : verdict.touchesSlab
                      ? " is-dead"
                      : "")
        );
        centreDot.setAttribute("cx", cx.toFixed(1));
        centreDot.setAttribute("cy", cy.toFixed(1));
        centreLine.setAttribute("x2", cx.toFixed(1));
        centreLine.setAttribute("y2", cy.toFixed(1));
        range.classList.toggle("is-live", verdict.doorOpens);
        slab.setAttribute(
            "class",
            verdict.touchesSlab ? "widget-mark--bore" : "widget-mark--reach"
        );

        stack.replaceChildren(
            sectionCell(
                verdict.doorOpens ? "DOOR OPEN" : "DOOR SHUT",
                `centre ${meters(centreM, 1)} out`,
                verdict.doorOpens ? "is-live" : "is-off"
            ),
            sectionCell(
                verdict.touchesSlab ? "IN SLAB" : "CLEAR",
                `near point ${meters(g, 1)} out`,
                verdict.touchesSlab ? "is-live" : "is-off"
            ),
            sectionCell(
                room ? "ROOM" : "FULL",
                "free cargo mass",
                room ? "is-live" : "is-dead"
            ),
            sectionCell(
                verdict.taken ? "TAKEN" : "NOT TAKEN",
                "whole items that fit",
                verdict.taken ? "is-hit" : "is-off"
            )
        );
        readout.classList.remove("is-warn", "is-fault");
        if (verdict.taken) {
            readout.textContent =
                "TAKEN. Part of the canister is in the slab and cargo has " +
                "room, so every whole item that fits goes into cargo at " +
                "once and the rest stays in the canister. The door, speed " +
                "and angle play no part.";
        } else if (verdict.touchesSlab) {
            readout.classList.add("is-fault");
            readout.textContent =
                "NOT TAKEN: cargo is full. The canister touches the slab " +
                "but no item in it fits the free cargo mass, so it stays out.";
        } else if (verdict.doorOpens) {
            readout.classList.add("is-warn");
            readout.textContent =
                `DOOR OPEN, pulling. The centre is ` +
                `${meters(centreM, 1)} from the face centre, inside ` +
                `${INTAKE_PULL_M} m, so the intake pulls the canister ` +
                `straight at the opening at ${INTAKE_PULL_MPS} m/s while ` +
                "the door opens.";
        } else if (!room && centreM <= INTAKE_PULL_M) {
            readout.classList.add("is-warn");
            readout.textContent =
                `DOOR SHUT: cargo is full. The centre is ` +
                `${meters(centreM, 1)} from the face centre, inside ` +
                `${INTAKE_PULL_M} m, but the intake pulls and opens only ` +
                "for a canister with an item that fits in cargo.";
        } else {
            readout.classList.add("is-warn");
            readout.textContent =
                `DOOR SHUT. The pull reads only the centre, ` +
                `${meters(centreM, 1)} from the face centre, past ` +
                `${INTAKE_PULL_M} m` +
                (g <= INTAKE_PULL_M
                    ? `, even with the near end ${meters(g, 1)} out.`
                    : ".");
        }
    };

    host.appendChild(controls);
    host.appendChild(keys);
    host.appendChild(plot);
    host.appendChild(stack);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "An illustrative side-plane projection: the canister's long axis " +
                "turns in the plane of the drawing, and the opening is " +
                `${INTAKE_APERTURE_WIDTH_M} m across, wider than the ` +
                `${CANISTER_LENGTH_M} m canister. In the game a physics ` +
                "contact into the 3D trigger box, with room for an item, " +
                "decides the take, so a canister drawn just touching is not " +
                `a promise. A drop is born ${meters(INTAKE_BIRTH_M, 1)} out ` +
                `and leaves at ${INTAKE_EJECT_MPS} m/s.`
        )
    );
    if (host.closest(".news__body") !== null) {
        host.appendChild(
            el(
                "p",
                "widget__note",
                "This scope shows the current rules, not this release's: the " +
                    "intake now takes the whole items that fit in cargo and " +
                    "leaves the rest in the canister."
            )
        );
    }
    update();
}

// The docking envelope, from crates/nova_authoring/src/base_content/sections/
// docking_port.rs: DOCK_TUBE_TRAVEL 0.5 cells (:23) out in 1.2 s (:54),
// capture_distance 10 m (:89), capture_angle 15 deg (:92),
// maximum_relative_speed 5 m/s (:96), maximum_relative_angular_speed 5 deg/s
// (:97). Every gate is inclusive and graded against the stricter of the two
// ports, with the gap between the retracted faces and speed and spin as
// relative magnitudes (crates/nova_ship/src/sections/docking_section/
// port.rs:80-104, :218-219). A refused DOCK writes only a debug log
// (connection.rs:193).
const DOCK_CELL_M = 10;
const DOCK_GAP_M = 10;
const DOCK_SLEEVE_M = 5;
const DOCK_FACING_DEG = 15;
const DOCK_SPEED_MPS = 5;
const DOCK_SPIN_DEG = 5;
// The widget's fixed approach: every gate but the gap passes.
const DOCK_SHOWN_FACING_DEG = 5;
const DOCK_SHOWN_SPEED_MPS = 2;
const DOCK_SHOWN_SPIN_DEG = 1;

/** Each docking gate for one pair of base ports, and DOCK's verdict. */
export interface DockingGates {
    /** The retracted faces are 10 m apart or less. */
    gap: boolean;
    /** The two axes are within 15 degrees of opposed. */
    facing: boolean;
    /** The relative speed is 5 m/s or less. */
    speed: boolean;
    /** The relative spin is 5 degrees a second or less. */
    spin: boolean;
    /** All four hold: DOCK is offered. */
    eligible: boolean;
}

/**
 * The capture envelope of a pair of base docking ports. `facingDeg` is how
 * far the two outward axes are from opposed; the facing gate compares
 * cosines as the game does.
 */
export function dockingGates(
    gapM: number,
    facingDeg: number,
    speedMps: number,
    spinDegS: number
): DockingGates {
    const opposition = -Math.cos((facingDeg * Math.PI) / 180);
    const gap = gapM <= DOCK_GAP_M;
    const facing = opposition <= -Math.cos((DOCK_FACING_DEG * Math.PI) / 180);
    const speed = speedMps <= DOCK_SPEED_MPS;
    const spin = spinDegS <= DOCK_SPIN_DEG;
    return {
        gap,
        facing,
        speed,
        spin,
        eligible: gap && facing && speed && spin,
    };
}

function initDockingEnvelope(host: HTMLElement): void {
    header(
        host,
        "Docking scope: the capture gap",
        "Two ports from the side, to scale. Facing, speed and spin are held " +
            "at passing values; slide the gap across the 10 m line."
    );

    const controls = el("div", "widget__controls");
    const gap = control(
        "face gap",
        0,
        20,
        0.5,
        14,
        (v) => meters(v, 1),
        () => update()
    );
    controls.appendChild(gap.row);

    // 6 px to the meter: one 10 m cell per port, the gap between them, and
    // their port tilted by the fixed facing error.
    const P = 6;
    const AX = 30;
    const FACE_A = AX + DOCK_CELL_M * P;
    const TOP = 50;
    const CELL = DOCK_CELL_M * P;
    const CY = TOP + CELL / 2;
    const svg = svgEl("svg", {
        viewBox: "0 0 360 170",
        role: "img",
        "aria-label":
            "Two docking ports from the side with the face gap you set, the " +
            "10 m capture line, and their port turned 5 degrees.",
    });
    const add = <K extends "g" | "line" | "rect" | "text">(
        tag: K,
        attrs: Record<string, number | string>,
        words?: string,
        parent: SVGElement = svg
    ): SVGElementTagNameMap[K] => {
        const strings: Record<string, string> = {};
        for (const [k, v] of Object.entries(attrs)) strings[k] = String(v);
        return parent.appendChild(svgEl(tag, strings, words));
    };
    add(
        "text",
        { x: AX, y: 18, class: "widget-mark--axis" },
        "SIDE VIEW, 1 CELL = 10 M"
    );
    add("rect", {
        x: AX,
        y: TOP,
        width: CELL,
        height: CELL,
        class: "widget-mark--section",
    });
    add(
        "text",
        {
            x: AX + CELL / 2,
            y: TOP + 26,
            "text-anchor": "middle",
            class: "widget-mark--label-now",
        },
        "YOURS"
    );
    const capture = FACE_A + DOCK_GAP_M * P;
    add("line", {
        x1: capture,
        y1: TOP - 14,
        x2: capture,
        y2: TOP + CELL + 14,
        class: "widget-mark--gate",
    });
    add(
        "text",
        {
            x: capture,
            y: TOP - 18,
            "text-anchor": "middle",
            class: "widget-mark--label-gate",
        },
        `${DOCK_GAP_M} m`
    );
    const theirs = add("g", {});
    add(
        "rect",
        {
            x: 0,
            y: -CELL / 2,
            width: CELL,
            height: CELL,
            class: "widget-mark--section",
        },
        undefined,
        theirs
    );
    add(
        "text",
        {
            x: CELL / 2,
            y: -CELL / 2 + 26,
            "text-anchor": "middle",
            class: "widget-mark--label-now",
        },
        "THEIRS",
        theirs
    );
    const DIM = TOP + CELL + 26;
    const dim = add("line", {
        x1: FACE_A,
        y1: DIM,
        y2: DIM,
        class: "widget-mark--now",
    });
    const dimWord = add(
        "text",
        {
            y: DIM + 16,
            "text-anchor": "middle",
            class: "widget-mark--label-now",
        },
        ""
    );

    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    const stack = el("div", "widget__stack");
    const readout = el("p", "widget__readout");
    readout.setAttribute("aria-live", "polite");

    const update = (): void => {
        const g = Number(gap.input.value);
        const gates = dockingGates(
            g,
            DOCK_SHOWN_FACING_DEG,
            DOCK_SHOWN_SPEED_MPS,
            DOCK_SHOWN_SPIN_DEG
        );
        const faceB = FACE_A + g * P;
        theirs.setAttribute(
            "transform",
            `translate(${faceB.toFixed(1)} ${CY}) rotate(${DOCK_SHOWN_FACING_DEG})`
        );
        dim.setAttribute("x2", faceB.toFixed(1));
        dimWord.setAttribute(
            "x",
            ((FACE_A + Math.max(faceB, FACE_A + 30)) / 2).toFixed(1)
        );
        dimWord.textContent = meters(g, 1);
        const cell = (word: string, holds: boolean, detail: string) =>
            sectionCell(
                `${word} ${holds ? "PASS" : "FAIL"}`,
                detail,
                holds ? "is-live" : "is-dead"
            );
        stack.replaceChildren(
            cell("GAP", gates.gap, `${meters(g, 1)} of ${DOCK_GAP_M} m`),
            cell(
                "FACING",
                gates.facing,
                `fixed ${DOCK_SHOWN_FACING_DEG} of ${DOCK_FACING_DEG} deg`
            ),
            cell(
                "SPEED",
                gates.speed,
                `fixed ${DOCK_SHOWN_SPEED_MPS} of ${DOCK_SPEED_MPS} m/s`
            ),
            cell(
                "SPIN",
                gates.spin,
                `fixed ${DOCK_SHOWN_SPIN_DEG} of ${DOCK_SPIN_DEG} deg/s`
            )
        );
        readout.classList.toggle("is-fault", !gates.eligible);
        readout.textContent = gates.eligible
            ? `DOCK OFFERED. The faces are ${meters(g, 1)} apart, at or ` +
              `inside ${DOCK_GAP_M} m, and the other three gates hold.`
            : `NO DOCK. The faces are ${meters(g, 1)} apart, past ` +
              `${DOCK_GAP_M} m. The chip stays dark.`;
    };

    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stack);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "A teaching breakdown, not the in-game HUD. The game shows the " +
                "DOCK chip and the sight colours: the crosses for facing, the " +
                "line for gap and motion together. A refused DOCK only writes " +
                "a debug log. Every gate is inclusive, measured between the " +
                "retracted faces, with speed and spin relative to the other " +
                "ship, against the stricter of the two ports. Roll is " +
                `ignored. After the clamp each ${DOCK_SLEEVE_M} m sleeve runs ` +
                "out and the two meet across the gap."
        )
    );
    update();
}

// The mining beam, from crates/nova_authoring/src/base_content/sections/
// mining_beam.rs: reach 100 m (:101), pulse_interval_seconds 1.0 (:102),
// carve_radius_cells 1.5 (:103) of a field cell of FIELD_CELL_WORLD 0.5 units
// (crates/nova_scenario/src/objects/asteroid_carve.rs:108), so about 7.5 m.
// The ray out of the emitter face takes the nearest asteroid collision within
// reach (crates/nova_scenario/src/mining.rs: MiningRefusalType, aim_beam).
// The diagram uses a round stand-in for that collider. A refusal draws nothing.
// A reward rule pays for corners a pulse flips, after the rock's remesh lands
// (release_mined_ore). A mined canister holds at most CARGO_CANISTER_MAX_MASS_G
// 1,000 kg (crates/nova_gameplay/src/inventory.rs), is born
// MINED_CANISTER_OFFSET 1 unit off the cut and drifts off it at
// MINED_CANISTER_SPEED 0.2 units/s (mining.rs:93,97,895-925).
const MINING_REACH_M = 100;
const MINING_CARVE_M = 7.5;
const MINED_CANISTER_KG = 1000;
const MINED_BIRTH_M = 10;
const MINED_DRIFT_MPS = 2;
// The widget's stand-in for a rock's mesh collider.
const MINING_ROCK_M = 20;

/**
 * The mining checks against a round rock of 20 m radius whose surface is `surfaceM`
 * from the emitter face, with the beam `aimDeg` off the line to its centre.
 * `hitM` is where the beam meets the rock, or null on a refusal.
 */
export function miningBeamChecks(
    surfaceM: number,
    aimDeg: number
): { refusal: "OffTarget" | null; hitM: number | null } {
    const miss = { refusal: "OffTarget", hitM: null } as const;
    const centre = surfaceM + MINING_ROCK_M;
    const aim = (aimDeg * Math.PI) / 180;
    const off = centre * Math.sin(aim);
    if (Math.abs(off) > MINING_ROCK_M) return miss;
    const along =
        centre * Math.cos(aim) - Math.sqrt(MINING_ROCK_M ** 2 - off ** 2);
    if (along > MINING_REACH_M) return miss;
    // An emitter face on the surface meets it at once.
    return { refusal: null, hitM: Math.max(0, along) };
}

function initMiningBeamChecks(host: HTMLElement): void {
    header(
        host,
        "Mining scope: the pulse checks",
        "Move the rock and turn the beam. The ray must hit the rock within " +
            "reach. The reward rule changes the payout, not the hit."
    );

    let reward = true;
    const keys = el("div", "widget__keys");
    const rockKeys: [boolean, string][] = [
        [true, "ORE REWARD"],
        [false, "NO REWARD"],
    ];
    const buttons: HTMLButtonElement[] = [];
    for (const [value, label] of rockKeys) {
        const btn = el("button", "widget__btn", label);
        btn.type = "button";
        btn.addEventListener("click", () => {
            reward = value;
            for (const [index, other] of buttons.entries()) {
                const on = rockKeys[index][0] === value;
                other.classList.toggle("is-on", on);
                other.setAttribute("aria-pressed", String(on));
            }
            update();
        });
        const on = value === reward;
        btn.classList.toggle("is-on", on);
        btn.setAttribute("aria-pressed", String(on));
        buttons.push(btn);
        keys.appendChild(btn);
    }
    const controls = el("div", "widget__controls");
    const surface = control(
        "rock surface",
        0,
        140,
        1,
        60,
        (v) => meters(v),
        () => update()
    );
    const aim = control(
        "beam off centre",
        0,
        30,
        1,
        0,
        (v) => `${v} deg`,
        () => update()
    );
    controls.appendChild(surface.row);
    controls.appendChild(aim.row);

    // 1.8 px to the meter: the emitter face at EX, the rock's centre on the
    // CY line, the beam turned up by the aim.
    const M = 1.8;
    const EX = 30;
    const CY = 120;
    const GATE = EX + MINING_REACH_M * M;
    const svg = svgEl("svg", {
        viewBox: "0 0 360 200",
        role: "img",
        "aria-label":
            "A mining emitter at the left, the 100 m reach line, the rock you " +
            "place, and the beam's line out of the emitter face.",
    });
    const add = <K extends "circle" | "line" | "rect" | "text">(
        tag: K,
        attrs: Record<string, number | string>,
        words?: string
    ): SVGElementTagNameMap[K] => {
        const strings: Record<string, string> = {};
        for (const [k, v] of Object.entries(attrs)) strings[k] = String(v);
        return svg.appendChild(svgEl(tag, strings, words));
    };
    add(
        "text",
        { x: 10, y: 18, class: "widget-mark--axis" },
        "SIDE VIEW, ALONG THE BEAM"
    );
    add("line", {
        x1: GATE,
        y1: 30,
        x2: GATE,
        y2: 190,
        class: "widget-mark--gate",
    });
    add(
        "text",
        { x: GATE + 4, y: 40, class: "widget-mark--label-gate" },
        `REACH ${MINING_REACH_M} m`
    );
    const rock = add("circle", {
        cy: CY,
        r: MINING_ROCK_M * M,
        class: "widget-mark--section",
    });
    const rockWord = add(
        "text",
        {
            y: CY + MINING_ROCK_M * M + 14,
            "text-anchor": "middle",
            class: "widget-mark--axis",
        },
        ""
    );
    add("rect", {
        x: EX - 10 * M,
        y: CY - 9,
        width: 10 * M,
        height: 18,
        class: "widget-mark--section",
    });
    add(
        "text",
        { x: EX - 10 * M, y: CY + 24, class: "widget-mark--axis" },
        "emitter"
    );
    const aimLine = add("line", { x1: EX, y1: CY, class: "widget-mark--ray" });
    const beam = add("line", { x1: EX, y1: CY, class: "widget-mark--now" });
    const cut = add("circle", {
        r: MINING_CARVE_M * M,
        class: "widget-mark--rake",
    });

    const plot = el("div", "widget__plot");
    plot.appendChild(svg);
    const stack = el("div", "widget__stack");
    const readout = el("p", "widget__readout");
    readout.setAttribute("aria-live", "polite");

    const update = (): void => {
        const s = Number(surface.input.value);
        const a = Number(aim.input.value);
        const { hitM: hit } = miningBeamChecks(s, a);
        const rad = (a * Math.PI) / 180;
        const rockX = EX + (s + MINING_ROCK_M) * M;
        rock.setAttribute("cx", rockX.toFixed(1));
        rock.setAttribute(
            "class",
            "widget-mark--section" + (hit !== null ? " is-hit" : "")
        );
        rockWord.setAttribute("x", rockX.toFixed(1));
        rockWord.textContent = reward ? "ORE REWARD" : "NO REWARD";
        const lineEnd = MINING_REACH_M * M;
        aimLine.setAttribute("x2", (EX + lineEnd * Math.cos(rad)).toFixed(1));
        aimLine.setAttribute("y2", (CY - lineEnd * Math.sin(rad)).toFixed(1));
        const shown = hit === null ? "hidden" : "visible";
        beam.setAttribute("visibility", shown);
        cut.setAttribute("visibility", shown);
        if (hit !== null) {
            const hx = EX + hit * M * Math.cos(rad);
            const hy = CY - hit * M * Math.sin(rad);
            beam.setAttribute("x2", hx.toFixed(1));
            beam.setAttribute("y2", hy.toFixed(1));
            cut.setAttribute("cx", hx.toFixed(1));
            cut.setAttribute("cy", hy.toFixed(1));
        }

        stack.replaceChildren(
            hit === null
                ? sectionCell("RAY HIT FAIL", "no rock within reach", "is-dead")
                : sectionCell(
                      "RAY HIT PASS",
                      `rock met at ${meters(hit)}`,
                      "is-live"
                  )
        );
        readout.classList.toggle("is-fault", hit === null);
        readout.textContent =
            hit === null
                ? `REFUSED. No rock on the ray within ${MINING_REACH_M} m. ` +
                  "No beam, only a refusal sound at the emitter."
                : `The beam meets the rock ${meters(hit)} out and cuts where ` +
                  "it finds solid material. " +
                  (reward
                      ? "Ore canisters leave after the rock remeshes."
                      : "With no reward rule, the cut pays no ore.");
    };

    host.appendChild(keys);
    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(stack);
    host.appendChild(readout);
    const stats = el("div", "widget__stats");
    stat(stats, "pulse").textContent = "at once, then 1 a second";
    stat(stats, "cut").textContent = `~${MINING_CARVE_M} m radius`;
    stat(stats, "canister").textContent =
        `up to ${numText(MINED_CANISTER_KG, 0)} kg`;
    stat(stats, "born").textContent = `${MINED_BIRTH_M} m off the cut`;
    stat(stats, "drift").textContent = `${MINED_DRIFT_MPS} m/s`;
    host.appendChild(stats);
    const note = el(
        "p",
        "widget__note",
        `This one-rock diagram uses a round stand-in of ${MINING_ROCK_M} m radius ` +
            "for the mesh collider. Reach is along the ray from the face, " +
            `inclusive at ${MINING_REACH_M} m. The dashed line is the aim; ` +
            "the game draws the beam only while both checks pass. With " +
            "multiple rocks, the nearest hit decides the pulse: "
    );
    const explanation = el("a", "", "how mining chooses a rock");
    explanation.href = "/wiki/sections/mining-beam/#cutting-ore";
    note.appendChild(explanation);
    note.append(".");
    host.appendChild(note);
    if (host.closest(".news__body") !== null) {
        host.appendChild(
            el(
                "p",
                "widget__note",
                "This scope shows the current rules, not this release's: a " +
                    `canister now holds up to ${numText(MINED_CANISTER_KG, 0)} kg.`
            )
        );
    }
    update();
}

// ---- generated-ship-roles: role and civilization status, apart ------------

// The four roles (nova_world/src/generation.rs:163 `ShipRoleType`, `label`)
// and the base style each wears (nova_world_base/src/civilizations.rs:91
// `role_style_id`, ids at nova_world_base/src/lib.rs:101-110). The outline is
// the role's spine at advancement 1 (nova_world_base/src/ship_layout.rs
// `role_shape`): `length` stations by `2 * half_width + 1` cells, before
// `plan` resizes it by seed and lengthens it to the role's least aspect.
// Weapon slots are `1 + round(advancement * k)` for the armed roles
// (ship_layout.rs `weapon_slots`); every role carries a controller and a drive, and an
// industrial a cargo intake (nova_world_base/src/ship_parts.rs:112
// `required_by`).
const GENERATED_SHIP_ROLES = [
    {
        label: "civilian",
        style: "base/civilian",
        build: "unarmed, narrow",
        length: 40,
        width: 5,
        weapon: false,
        intake: false,
    },
    {
        label: "industrial",
        style: "base/industrial",
        build: "unarmed, cargo intake, optional 1-2 mining beams",
        length: 44,
        width: 5,
        weapon: false,
        intake: true,
    },
    {
        label: "scavenger",
        style: "base/salvage",
        build: "1 weapon slot, up to 4",
        length: 24,
        width: 5,
        weapon: true,
        intake: false,
    },
    {
        label: "armored",
        style: "base/armoured",
        build: "1 weapon slot, up to 9",
        length: 52,
        width: 5,
        weapon: true,
        intake: false,
    },
];
// Every ship's cargo and credits (nova_world_base/src/sector_ships.rs
// `ship_stock`, `ship_credits`): a role-specific item mix and a balance,
// both scaled by the civilization's advancement; a wreck's of each are
// drawn apart from the intact ship's, roughly half the goods and a
// fraction of the credits.
// A wreck digs toward a fifth of its structural cubes, split into three
// breaches (ship_layout.rs:112 `WRECK_OMISSION_SHARE`, ship_layout.rs:121
// `WRECK_BREACHES`).
const WRECK_OMISSION_SHARE = 0.2;
const WRECK_BREACHES = 3;

// Role and status are picked apart. Status is the civilization's own draw
// (civilizations.rs:186 `civilization`), so the two status keys show two
// kinds of civilization, never two stages of one ship. Living gives an intact
// ship and extinct a wreck (sector_ships.rs:121 `plan_ship`); a wreck keeps
// its hull and docking ports live and spawns every other section, the
// controller too, inactive (nova_scenario/src/objects/spaceship.rs:632).
// Names, the empty controller and Neutral allegiance:
// nova_world/src/streaming.rs:345-361.
function initGeneratedShipRoles(host: HTMLElement): void {
    header(
        host,
        "Generated ships: role by civilization",
        "Two seeded draws, apart: the hull's role and its civilization's " +
            "status. Pick each one. Any role can come from either kind of " +
            "civilization. LIVING and EXTINCT are two kinds of civilization, " +
            "not stages: a ship never moves from one to the other."
    );

    let roleIndex = 0;
    let extinct = false;
    const roleKeys = keyRow(
        GENERATED_SHIP_ROLES.map((role) => role.label.toUpperCase()),
        roleIndex,
        (index) => {
            roleIndex = index;
            update();
        }
    );
    const statusKeys = keyRow(["LIVING", "EXTINCT"], 0, (index) => {
        extinct = index === 1;
        update();
    });

    // One cell scale for every role, so the outlines compare. The drive sits
    // aft (left), a weapon at the nose (right), the docking port on the top
    // flank at mid-length and an intake on the bottom flank. A wreck tilts by
    // TILT, so the box is sized for the widest role tilted.
    const CELL = 18;
    const DRIVE = 1.6;
    const NOSE = 2;
    const PORT = 1;
    const INTAKE = 1.4;
    const TILT = 12;
    const PAD = 16;
    const extent = (
        role: (typeof GENERATED_SHIP_ROLES)[number]
    ): { w: number; h: number } => ({
        w: (DRIVE + role.length + (role.weapon ? NOSE : 0)) * CELL,
        h: (PORT + role.width + (role.intake ? INTAKE : 0)) * CELL,
    });
    const cos = Math.cos((TILT * Math.PI) / 180);
    const sin = Math.sin((TILT * Math.PI) / 180);
    let viewW = 0;
    let viewH = 0;
    for (const role of GENERATED_SHIP_ROLES) {
        const { w, h } = extent(role);
        viewW = Math.max(viewW, w, w * cos + h * sin);
        viewH = Math.max(viewH, h, w * sin + h * cos);
    }
    viewW = Math.ceil(viewW + 2 * PAD);
    viewH = Math.ceil(viewH + 2 * PAD);
    const cx = viewW / 2;
    const cy = viewH / 2;

    const svg = svgEl("svg", {
        viewBox: `0 0 ${viewW} ${viewH}`,
        role: "img",
    });
    const plot = el("div", "widget__plot");
    const caption = el("p");
    const roleWord = el("b");
    const styleWord = el("span", "widget__kind widget__kind--generated");
    caption.appendChild(roleWord);
    caption.appendChild(document.createTextNode(" "));
    caption.appendChild(styleWord);
    plot.appendChild(caption);
    plot.appendChild(svg);

    const stats = el("div", "widget__stats");
    const buildStat = stat(stats, "build");
    const liveStat = stat(stats, "live");
    const offStat = stat(stats, "off");
    const holdStat = stat(stats, "cargo");
    const allegianceStat = stat(stats, "allegiance");
    const readout = el("p", "widget__readout");

    const draw = (
        role: (typeof GENERATED_SHIP_ROLES)[number],
        wreck: boolean
    ): void => {
        svg.replaceChildren();
        const { w, h } = extent(role);
        // The drawing's box, centred, so the tilt turns it about its middle.
        const left = cx - w / 2;
        const top = cy - h / 2;
        const x0 = left + DRIVE * CELL;
        const y0 = top + PORT * CELL;
        const hullW = role.length * CELL;
        const hullH = role.width * CELL;
        const g = svgEl(
            "g",
            wreck ? { transform: `rotate(${-TILT} ${cx} ${cy})` } : {}
        );
        // Three illustrative breaches bitten into the flanks, each a half
        // disc of a third of a fifth of the hull, clear of the docking port's
        // back and of the intake.
        const bites: [number, number][] = [
            [role.length * 0.2, 0],
            [role.length * 0.35, role.width],
            [role.length * 0.8, 0],
        ];
        const radius = Math.sqrt(
            (2 * WRECK_OMISSION_SHARE * role.length * role.width) /
                (WRECK_BREACHES * Math.PI)
        );
        for (let i = 0; i < role.length; i++) {
            for (let j = 0; j < role.width; j++) {
                const breached =
                    wreck &&
                    bites.some(
                        ([bx, by]) =>
                            Math.hypot(i + 0.5 - bx, j + 0.5 - by) < radius
                    );
                if (breached) continue;
                g.appendChild(
                    svgEl("rect", {
                        x: (x0 + i * CELL + 1).toFixed(1),
                        y: (y0 + j * CELL + 1).toFixed(1),
                        width: String(CELL - 2),
                        height: String(CELL - 2),
                        class: "widget-mark--zone is-lit",
                    })
                );
            }
        }
        const midY = y0 + hullH / 2;
        const system = wreck ? "widget-mark--rake" : "widget-mark--contact";
        // The docking port stays live on both: it is how a wreck is looted.
        g.appendChild(
            svgEl("rect", {
                x: (x0 + hullW / 2 - CELL).toFixed(1),
                y: (y0 - PORT * CELL).toFixed(1),
                width: String(2 * CELL),
                height: String(PORT * CELL),
                class: "widget-mark--ship",
            })
        );
        g.appendChild(
            svgEl("rect", {
                x: left.toFixed(1),
                y: (midY - CELL).toFixed(1),
                width: (DRIVE * CELL).toFixed(1),
                height: String(2 * CELL),
                class: system,
            })
        );
        if (role.weapon) {
            const nose = x0 + hullW;
            g.appendChild(
                svgEl("polygon", {
                    points:
                        `${nose.toFixed(1)},${(midY - CELL).toFixed(1)} ` +
                        `${(nose + NOSE * CELL).toFixed(1)},${midY.toFixed(1)} ` +
                        `${nose.toFixed(1)},${(midY + CELL).toFixed(1)}`,
                    class: system,
                })
            );
        }
        if (role.intake) {
            g.appendChild(
                svgEl("rect", {
                    x: (x0 + hullW * 0.7 - CELL).toFixed(1),
                    y: (y0 + hullH).toFixed(1),
                    width: String(2 * CELL),
                    height: (INTAKE * CELL).toFixed(1),
                    class: system,
                })
            );
        }
        svg.appendChild(g);
        svg.setAttribute(
            "aria-label",
            wreck
                ? `Top view of a wreck, former ${role.label}, tilted: hull broken by ` +
                      "three breaches, docking port lit, every drawn system dashed off."
                : `Top view of an intact ${role.label}, level: hull, docking ` +
                      "port and every drawn system lit."
        );
    };

    const update = (): void => {
        const role = GENERATED_SHIP_ROLES[roleIndex];
        draw(role, extinct);
        roleWord.textContent = role.label.toUpperCase();
        styleWord.textContent = `style ${role.style}`;
        const systems = [
            "controller",
            "drive",
            ...(role.weapon ? ["weapons"] : []),
            ...(role.intake ? ["intake"] : []),
        ];
        const listed =
            systems.length > 1
                ? `${systems.slice(0, -1).join(", ")} and ${systems[systems.length - 1]}`
                : systems[0];
        buildStat.textContent = role.build;
        liveStat.textContent = extinct
            ? "hull, docking ports"
            : "every section";
        offStat.textContent = extinct ? listed : "none";
        holdStat.textContent = extinct
            ? "mixed goods, about half its cargo space, and a share of its credits"
            : "its own goods and credits";
        allegianceStat.textContent = "Neutral, nobody flies it";
        if (extinct) {
            readout.textContent =
                `A derelict ${role.label} ship of an extinct civilization. It lies ` +
                `at any orientation with ${WRECK_BREACHES} breaches dug into ` +
                "its hull. The hull and docking ports stay live, so it can be " +
                `hit, carved and docked with; the ${listed} spawned off. It still ` +
                "carries its own mixed goods, which may include no hull plates " +
                "at all, and a share of its credits. On lock it reads " +
                `<civilization> derelict, former ${role.label}.`;
        } else {
            readout.textContent =
                `An intact ${role.label} ship of a living civilization. It is ` +
                `level with every section live, the ${listed} included, and ` +
                "it carries its own seeded goods and credits. On lock it " +
                `reads <civilization> ${role.label}.`;
        }
    };

    host.appendChild(roleKeys.row);
    host.appendChild(statusKeys.row);
    host.appendChild(plot);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "Lit: hull and docking port. Amber: a system (drive, weapon, " +
                "intake). Dashed: a system spawned off. The controller is not " +
                "drawn. The outlines are " +
                "illustrative: each role's base body at full advancement, " +
                "before the seed resizes it, top view, cells to scale, and the breaches only placed. The " +
                "real layout comes from the loaded section catalog, which " +
                "places the docks, drive, weapons and intake where they fit. " +
                "A ship's stock and credits are seeded, scaled to what its " +
                "hull holds and its civilization's advancement, and whole " +
                "again when its sector streams back in."
        )
    );
    update();
}

// ---- price-factors --------------------------------------------------------

// PricingConsts::default and quote_price_with_consts in nova_lang, with
// the nominal unkept target from nova_gameplay's market.rs.
export const PRICE_SCARCITY = {
    min: 0.4,
    max: 2.5,
    curve: 0.8,
    buffer: 0.25,
    spread: 0.08,
    unkeptTarget: 50,
};

/** A selection of priced base items and their per-unit catalog anchors. */
export const PRICE_ITEMS = [
    { id: "base/HullPlate", name: "Hull plate", anchorCr: 28 },
    { id: "base/PdcRound", name: "PDC round", anchorCr: 1 },
    { id: "base/RailSlug", name: "Rail slug", anchorCr: 35 },
    { id: "base/Torpedo", name: "Torpedo", anchorCr: 304 },
    { id: "base/StoneOre", name: "Stone ore", anchorCr: 3 },
    { id: "base/IronOre", name: "Iron ore", anchorCr: 14 },
    { id: "base/WaterIce", name: "Water ice", anchorCr: 10 },
    { id: "base/CarbonOre", name: "Carbon ore", anchorCr: 7 },
    { id: "base/Rations", name: "Rations", anchorCr: 7 },
];

/** Quote one unit at a station holding `stock` units against its `target`. */
export function priceFactors(itemId: string, stock: number, target: number) {
    const item = PRICE_ITEMS.find((candidate) => candidate.id === itemId);
    if (!item) throw new Error(`priceFactors: unknown item ${itemId}`);
    const t = Math.max(1, target === 0 ? PRICE_SCARCITY.unkeptTarget : target);
    const k = PRICE_SCARCITY.buffer * t;
    const raw = ((t + k) / (Math.max(0, stock) + k)) ** PRICE_SCARCITY.curve;
    const multiplier = Math.min(
        PRICE_SCARCITY.max,
        Math.max(PRICE_SCARCITY.min, raw)
    );
    const mid = item.anchorCr * multiplier;
    const halfSpread = PRICE_SCARCITY.spread / 2;
    const askCr = Math.max(1, Math.round(mid * (1 + halfSpread)));
    let bidCr = Math.max(0, Math.round(mid * (1 - halfSpread)));
    if (bidCr >= askCr && askCr > 1) bidCr = askCr - 1;
    return { multiplier, clamped: multiplier !== raw, askCr, bidCr };
}

function initPriceFactors(host: HTMLElement): void {
    header(
        host,
        "Market scope: current scarcity pricing",
        "Move the stock to see the current per-unit quote. A station charges the ask and pays the bid."
    );
    let itemIndex = PRICE_ITEMS.findIndex((item) => item.id === "base/IronOre");
    let unkept = false;
    const itemKeys = keyRow(
        PRICE_ITEMS.map((item) => item.name.toUpperCase()),
        itemIndex,
        (index) => {
            itemIndex = index;
            update();
        }
    );
    const stock = control(
        "stock",
        0,
        300,
        1,
        100,
        (v) => `${v} units`,
        () => update()
    );
    const unkeptKey = el("button", "widget__btn", "UNKEPT");
    unkeptKey.type = "button";
    unkeptKey.setAttribute("aria-pressed", "false");
    unkeptKey.addEventListener("click", () => {
        unkept = !unkept;
        unkeptKey.classList.toggle("is-on", unkept);
        unkeptKey.setAttribute("aria-pressed", String(unkept));
        update();
    });
    const unkeptRow = el("div", "widget__keys");
    unkeptRow.appendChild(unkeptKey);
    const stats = el("div", "widget__stats");
    const anchor = stat(stats, "anchor");
    const scarcity = stat(stats, "scarcity");
    const asks = stat(stats, "asks");
    const pays = stat(stats, "pays");
    const readout = el("p", "widget__readout");
    readout.setAttribute("aria-live", "polite");
    const update = (): void => {
        const item = PRICE_ITEMS[itemIndex];
        const quantity = Number(stock.input.value);
        const quote = priceFactors(item.id, quantity, unkept ? 0 : 100);
        anchor.textContent = `${item.anchorCr} cr`;
        scarcity.textContent = `x${numText(quote.multiplier, 3)}${quote.clamped ? " clamped" : ""}`;
        asks.textContent = `${quote.askCr} cr`;
        pays.textContent = `${quote.bidCr} cr`;
        const target = unkept
            ? `${PRICE_SCARCITY.unkeptTarget} (nominal)`
            : "100";
        readout.textContent = `${item.name}: ${quantity} units in stock, target ${target}.`;
    };
    host.append(itemKeys.row, stock.row, unkeptRow, stats, readout);
    update();
}

// ---- relation-ledger: how deeds move a civilization's relation ----------------

// The table rules, from crates/nova_gameplay/src/civilization.rs:
// OFFENCE_STEP :128, OFFENCE_WINDOW_SECONDS :133, MERIT_STEP :136,
// PROVOKED_WINDOW_SECONDS :143, ENEMY_DECAY_SECONDS :147, and
// `CivilizationRelations::{offence, merit, provoke, settle, expire, effective}`.
// One-hop propagation of an offence's step down by the seeded edge is
// crates/nova_world_base/src/relation.rs `apply_offence`.
export const OFFENCE_STEP = 3;
export const OFFENCE_WINDOW_SECONDS = 3600;
export const MERIT_STEP = 3;
export const PROVOKED_WINDOW_SECONDS = 900;
export const ENEMY_DECAY_SECONDS = 7200;
/** The play seconds one "+1 h" press lets pass. */
const RELATION_HOUR_SECONDS = 3600;

/** A relation toward the player or along an edge. Never a number. */
export type RelationType = "Ally" | "Neutral" | "Enemy";

/** One civilization's relation with the player (`RelationRecord`). */
export interface RelationCivilization {
    name: string;
    /** The relation the seed drew. */
    seeded: RelationType;
    /** The table relation: the seed's, moved by events. */
    relation: RelationType;
    /** Play-time stamps of the offences inside the window, oldest first. */
    offences: number[];
    merits: number;
    provokedAt: number | null;
    /** When events made it Enemy; null for not Enemy or Enemy by seed. */
    enemySince: number | null;
}

/** Civilizations, their seeded edges and the play clock. */
export interface RelationWorld {
    now: number;
    civilizations: RelationCivilization[];
    /** `edges[a][b]`: the seeded edge, null for not neighbours. */
    edges: (RelationType | null)[][];
}

/** A deed against one civilization, or an hour of play. */
export type RelationEvent =
    | { kind: "offence" | "merit" | "provoke" | "settle"; civilization: number }
    | { kind: "hour" };

/** One change of a table relation. */
export interface RelationChange {
    civilization: number;
    from: RelationType;
    to: RelationType;
}

const RELATION_RANK: RelationType[] = ["Enemy", "Neutral", "Ally"];

function relationStepped(relation: RelationType, by: number): RelationType {
    const rank = Math.min(2, Math.max(0, RELATION_RANK.indexOf(relation) + by));
    return RELATION_RANK[rank];
}

/** The relation a civilization's bodies act on: Enemy while provoked. */
export function effectiveRelation(
    civ: RelationCivilization,
    now: number
): RelationType {
    return civ.provokedAt !== null &&
        now - civ.provokedAt < PROVOKED_WINDOW_SECONDS
        ? "Enemy"
        : civ.relation;
}

/**
 * Apply one event to `world`, as the game's relation table does, and return
 * the new world with every table relation it moved, the target's own first.
 */
export function relationStep(
    world: RelationWorld,
    event: RelationEvent
): { world: RelationWorld; changes: RelationChange[] } {
    const next: RelationWorld = {
        now: world.now,
        civilizations: world.civilizations.map((civ) => ({
            ...civ,
            offences: [...civ.offences],
        })),
        edges: world.edges,
    };
    const now = next.now;
    const changes: RelationChange[] = [];
    const step = (index: number, by: number): boolean => {
        const civ = next.civilizations[index];
        const from = civ.relation;
        const to = relationStepped(from, by);
        if (to === from) return false;
        civ.relation = to;
        if (to === "Enemy") civ.enemySince = now;
        else if (from === "Enemy") civ.enemySince = null;
        changes.push({ civilization: index, from, to });
        return true;
    };
    if (event.kind === "hour") {
        next.now = now + RELATION_HOUR_SECONDS;
        for (const [index, civ] of next.civilizations.entries()) {
            civ.offences = civ.offences.filter(
                (at) => next.now - at < OFFENCE_WINDOW_SECONDS
            );
            if (
                civ.provokedAt !== null &&
                next.now - civ.provokedAt >= PROVOKED_WINDOW_SECONDS
            )
                civ.provokedAt = null;
            if (
                civ.relation === "Enemy" &&
                civ.enemySince !== null &&
                next.now - civ.enemySince >= ENEMY_DECAY_SECONDS
            ) {
                const from = civ.relation;
                civ.relation = relationStepped(from, 1);
                civ.enemySince = null;
                changes.push({ civilization: index, from, to: civ.relation });
            }
        }
        return { world: next, changes };
    }
    const target = event.civilization;
    const civ = next.civilizations[target];
    switch (event.kind) {
        case "offence": {
            civ.offences = civ.offences.filter(
                (at) => now - at < OFFENCE_WINDOW_SECONDS
            );
            civ.offences.push(now);
            if (civ.enemySince !== null) civ.enemySince = now;
            if (civ.offences.length < OFFENCE_STEP) break;
            civ.offences = [];
            // Only an offence's step down reaches the neighbours, once.
            if (!step(target, -1)) break;
            for (const [other, edge] of next.edges[target].entries()) {
                if (other === target || edge === null || edge === "Neutral")
                    continue;
                step(other, edge === "Ally" ? -1 : 1);
            }
            break;
        }
        case "merit":
            civ.merits += 1;
            if (civ.merits < MERIT_STEP) break;
            civ.merits = 0;
            step(target, 1);
            break;
        case "provoke":
            civ.provokedAt = now;
            break;
        case "settle":
            civ.offences = [];
            civ.provokedAt = null;
            if (civ.relation === "Enemy") step(target, 1);
            break;
    }
    return { world: next, changes };
}

// The scope's three civilizations: A starts Ally to the player, B sits on an
// Ally edge to A and C on an Enemy edge to it. All three are neighbours, and
// B-C is an Enemy edge because a civilization with no Enemy edge designates
// a rival (crates/nova_world_base/src/civilizations.rs `edge`, `rival`).
function relationSeedWorld(): RelationWorld {
    const civ = (name: string, seeded: RelationType): RelationCivilization => ({
        name,
        seeded,
        relation: seeded,
        offences: [],
        merits: 0,
        provokedAt: null,
        enemySince: null,
    });
    return {
        now: 0,
        civilizations: [civ("A", "Ally"), civ("B", "Ally"), civ("C", "Enemy")],
        edges: [
            [null, "Ally", "Enemy"],
            ["Ally", null, "Enemy"],
            ["Enemy", "Enemy", null],
        ],
    };
}

const RELATION_SEED_WORDS =
    "0:00 A is Ally to you, B Ally, C Enemy by its seed.";

function playClock(seconds: number): string {
    const minutes = Math.round(seconds / 60);
    return `${Math.floor(minutes / 60)}:${String(minutes % 60).padStart(2, "0")}`;
}

interface RelationLedgerWords {
    title: string;
    subject: string;
    provoked: string;
}

const RELATION_LEDGER_WORDS: RelationLedgerWords = {
    title: "Relation ledger: three neighbours",
    subject: "relation",
    provoked: "provoked",
};

// ARCHIVE ONLY: the words the v0.16.0 news page shipped with. No current page
// mounts them.
const STANCE_LEDGER_0160_WORDS: RelationLedgerWords = {
    title: "Stance ledger: three neighbours",
    subject: "stance",
    provoked: "hostile",
};

function initRelationLedger(
    host: HTMLElement,
    words: RelationLedgerWords
): void {
    header(
        host,
        words.title,
        "Three civilizations that are each other's neighbours, with seeded " +
            "edges. Neutralize their hulls, hand in their jobs, provoke " +
            "them, pay a fine or let an hour of play pass, and read every " +
            `${words.subject} that moves.`
    );

    let world = relationSeedWorld();
    let lines: string[] = [];
    const board = el("div", "widget__stack widget__stack--board");
    const edges = el("div", "widget__stats");
    const readout = el("p", "widget__readout");
    readout.setAttribute("aria-live", "polite");
    const ledger = el("ol", "widget__note");

    const edgeWords: [number, number][] = [
        [0, 1],
        [0, 2],
        [1, 2],
    ];
    for (const [a, b] of edgeWords) {
        const names = world.civilizations;
        stat(edges, `${names[a].name}-${names[b].name} edge`).textContent =
            world.edges[a][b] ?? "none";
    }

    const apply = (event: RelationEvent): void => {
        const before = world;
        const at = playClock(before.now);
        let line: string;
        if (event.kind === "hour") {
            const result = relationStep(before, event);
            world = result.world;
            line = `${playClock(world.now)} an hour of play passes`;
            for (const change of result.changes)
                line += `; ${world.civilizations[change.civilization].name} thaws ${change.from} to ${change.to}`;
        } else {
            const civ = before.civilizations[event.civilization];
            const effective = effectiveRelation(civ, before.now);
            if (event.kind === "merit" && effective === "Enemy") {
                line = `${at} ${civ.name} refuses your dock: no job hands in`;
            } else if (event.kind === "provoke" && effective === "Enemy") {
                line = `${at} ${civ.name}'s crews already fight you: nothing to provoke`;
            } else if (event.kind === "settle" && civ.relation !== "Enemy") {
                line = `${at} ${civ.name} is not Enemy: no fine is asked`;
            } else {
                const result = relationStep(before, event);
                world = result.world;
                const after = world.civilizations[event.civilization];
                const own = result.changes.find(
                    (change) => change.civilization === event.civilization
                );
                const others = result.changes.filter(
                    (change) => change !== own
                );
                const deed: Record<typeof event.kind, string> = {
                    offence: `you neutralize one of ${civ.name}'s hulls`,
                    merit: `you hand in one of ${civ.name}'s jobs`,
                    provoke: `you fire on one of ${civ.name}'s hulls past its patience`,
                    settle: `you pay ${civ.name}'s fine`,
                };
                line = `${at} ${deed[event.kind]}`;
                if (own) line += `: ${civ.name} ${own.from} to ${own.to}`;
                else if (event.kind === "offence")
                    line +=
                        after.offences.length === 0
                            ? `: ${civ.name} is already Enemy`
                            : `: offences ${after.offences.length}/${OFFENCE_STEP}`;
                else if (event.kind === "merit")
                    line +=
                        after.merits === 0
                            ? `: ${civ.name} is already Ally`
                            : `: merits ${after.merits}/${MERIT_STEP}`;
                else if (event.kind === "provoke")
                    line += `: ${civ.name} reads Enemy for ${PROVOKED_WINDOW_SECONDS / 60} min`;
                for (const change of others) {
                    const other = world.civilizations[change.civilization].name;
                    const edge =
                        world.edges[event.civilization][change.civilization];
                    line += `; ${other} on the ${edge} edge ${change.from} to ${change.to}`;
                }
            }
        }
        lines = [line, ...lines].slice(0, 8);
        readout.textContent = line;
        update();
    };

    const update = (): void => {
        const now = world.now;
        board.replaceChildren(
            ...world.civilizations.map((civ, index) => {
                const effective = effectiveRelation(civ, now);
                const cell = el("div", "widget__cell widget__cell--board");
                cell.classList.add(
                    effective === "Enemy"
                        ? "is-dead"
                        : effective === "Ally"
                          ? "is-live"
                          : "is-clear"
                );
                if (civ.provokedAt !== null && effective === "Enemy")
                    cell.classList.replace("is-dead", "is-hit");
                cell.appendChild(
                    el("b", undefined, `${civ.name} ${effective.toUpperCase()}`)
                );
                cell.appendChild(
                    el(
                        "span",
                        "widget__kind",
                        `SEEDED ${civ.seeded.toUpperCase()}`
                    )
                );
                const facts = [
                    `offences ${civ.offences.length}/${OFFENCE_STEP}`,
                    `merits ${civ.merits}/${MERIT_STEP}`,
                ];
                if (civ.provokedAt !== null && effective === "Enemy")
                    facts.push(
                        `${words.provoked} ${playClock(PROVOKED_WINDOW_SECONDS - (now - civ.provokedAt))} left`
                    );
                if (civ.relation === "Enemy")
                    facts.push(
                        civ.enemySince === null
                            ? "seeded Enemy: only a fine thaws it"
                            : `thaws in ${playClock(ENEMY_DECAY_SECONDS - (now - civ.enemySince))}`
                    );
                cell.appendChild(document.createTextNode(facts.join(", ")));
                const keys = el("div", "widget__keys");
                const deeds: [
                    Exclude<RelationEvent["kind"], "hour">,
                    string,
                ][] = [
                    ["offence", "OFFENCE"],
                    ["merit", "MERIT"],
                    ["provoke", "PROVOKE"],
                    ["settle", "SETTLE"],
                ];
                for (const [slot, [kind, word]] of deeds.entries()) {
                    const button = el("button", "widget__btn", word);
                    button.type = "button";
                    button.setAttribute("aria-label", `${word} ${civ.name}`);
                    button.addEventListener("click", () => {
                        const focused = document.activeElement === button;
                        apply({ kind, civilization: index });
                        // apply() rebuilds the board and drops the focused
                        // key to BODY; focus resumes on the rebuilt twin.
                        if (focused)
                            board.children[index]
                                .querySelectorAll<HTMLButtonElement>("button")
                                .item(slot)
                                .focus();
                    });
                    keys.appendChild(button);
                }
                cell.appendChild(keys);
                return cell;
            })
        );
        ledger.replaceChildren(
            ...lines.map((line) => el("li", undefined, line))
        );
    };

    const clockKeys = el("div", "widget__keys");
    const hour = el("button", "widget__btn", "+1 H PLAY");
    hour.type = "button";
    hour.addEventListener("click", () => apply({ kind: "hour" }));
    const reset = el("button", "widget__btn", "RESET");
    reset.type = "button";
    reset.addEventListener("click", () => {
        world = relationSeedWorld();
        lines = [];
        readout.textContent = RELATION_SEED_WORDS;
        update();
    });
    clockKeys.appendChild(hour);
    clockKeys.appendChild(reset);

    host.appendChild(board);
    host.appendChild(edges);
    host.appendChild(clockKeys);
    host.appendChild(readout);
    host.appendChild(ledger);
    host.appendChild(
        el(
            "p",
            "widget__note",
            `${OFFENCE_STEP} offences inside ${OFFENCE_WINDOW_SECONDS / 3600} h of play ` +
                `step a civilization down; ${MERIT_STEP} merits step it up. ` +
                "Only an offence's step down travels, one hop along an Ally " +
                "or Enemy edge. A provocation reads Enemy for " +
                `${PROVOKED_WINDOW_SECONDS / 60} min of play, and an Enemy ` +
                `your deeds made thaws after ${ENEMY_DECAY_SECONDS / 3600} h ` +
                "with no new offence. In the game a fine is paid while docked " +
                "at a neighbour's station that admits you."
        )
    );
    readout.textContent = RELATION_SEED_WORDS;
    update();
}

// ---- v0.18.0: where it opens ----------------------------------------------

// A civilization's advancement by the distance of its centre from the world
// origin, and what that advancement opens. From
// crates/nova_world_base/src/civilizations.rs: CIVILIZATION_LATTICE :42,
// CIVILIZATION_JITTER :45, INFLUENCE_REACH :51, ADVANCEMENT_SATURATION :61,
// ADVANCEMENT_VARIATION :67, the draw `curve * (1 + offset)` :257-259 and
// `advancement_curve` :460, a smoothstep (`ramp`, clusters.rs:1207). A New
// Game starts at a station of the 3x3x3 block of civilizations round the
// origin (start.rs:48 START_CIVILIZATION_SEARCH). A station offered Refine
// from REFINE_ADVANCEMENT (station_layout.rs:143 at tag v0.18.0; every
// living station crafts since) and builds the parts
// its civilization knows: the parts its generated research set opens, each
// `Drawn` node on one KNOWN_CHANCE draw (nova_gameplay research.rs
// `GameResearchTree::generated`).
export const ADVANCEMENT_SATURATION_KM = 4000; // civilizations.rs:61
export const ADVANCEMENT_VARIATION = 0.1; // civilizations.rs:67
export const CIVILIZATION_LATTICE_KM = 240; // civilizations.rs:42
export const CIVILIZATION_JITTER_KM = 40; // civilizations.rs:45
export const INFLUENCE_REACH_KM = 320; // civilizations.rs:51
export const V0180_REFINE_ADVANCEMENT = 0.25; // station_layout.rs:143 at v0.18.0
/**
 * The farthest a civilization of the New Game start block can have its
 * centre: one lattice step and the whole jitter on each of the three axes.
 */
export const START_BLOCK_KM =
    Math.sqrt(3) * (CIVILIZATION_LATTICE_KM + CIVILIZATION_JITTER_KM);

/** One thing v0.18.0 added that a civilization's advancement opens. */
export interface AdvancementGate {
    /** The section id, or `Refine` for the station service. */
    id: string;
    name: string;
    kind: "service" | "section";
    /** The lowest civilization advancement that opens it. */
    advancement: number;
}
/** In gate order. Each section gate is its builder's `advancement` field. */
export const ADVANCEMENT_GATES: AdvancementGate[] = [
    {
        id: "Refine",
        name: "Refine service",
        kind: "service",
        advancement: V0180_REFINE_ADVANCEMENT,
    },
    {
        id: "dart_torpedo_section", // sections/torpedo_bay.rs:398
        name: "Dart torpedo bay",
        kind: "section",
        advancement: 0.25,
    },
    {
        id: "wide_intake_section", // sections/cargo_intake.rs:186
        name: "Wide Intake",
        kind: "section",
        advancement: 0.3,
    },
    {
        id: "long_mining_beam_section", // sections/mining_beam.rs:166
        name: "Long Mining Beam",
        kind: "section",
        advancement: 0.3,
    },
    {
        id: "armoured_controller_section", // sections/controller.rs:107
        name: "Armoured Controller",
        kind: "section",
        advancement: 0.3,
    },
    {
        id: "wide_docking_port_section", // sections/docking_port.rs:157
        name: "Wide-Gate Docking Port",
        kind: "section",
        advancement: 0.3,
    },
    {
        id: "heavy_railgun_section", // sections/railgun.rs:237
        name: "Heavy Lance",
        kind: "section",
        advancement: 0.6,
    },
];

/**
 * The advancement a civilization whose centre lies `km` from the world
 * origin reads before its seeded offset: `advancement_curve`.
 */
export function advancementCurve(km: number): number {
    const t = Math.min(Math.max(km / ADVANCEMENT_SATURATION_KM, 0), 1);
    return t * t * (3 - 2 * t);
}

/**
 * The advancements the civilizations at `km` read: the curve less a tenth
 * of itself, up to the curve plus a tenth, never past one. The low end is
 * reached and the high end is not: the offset is drawn in `[-0.1, 0.1)`.
 */
export function advancementBand(km: number): { low: number; high: number } {
    const curve = advancementCurve(km);
    return {
        low: curve * (1 - ADVANCEMENT_VARIATION),
        high: Math.min(curve * (1 + ADVANCEMENT_VARIATION), 1),
    };
}

/** The distance in km at which the curve first reads `advancement`. */
export function advancementRadiusKm(advancement: number): number {
    let low = 0;
    let high = ADVANCEMENT_SATURATION_KM;
    for (let i = 0; i < 48; i++) {
        const mid = (low + high) / 2;
        if (advancementCurve(mid) < advancement) low = mid;
        else high = mid;
    }
    return high;
}

/** Which of the civilizations at one distance a gate is open to. */
export type GateReachType = "None" | "Some" | "All";

/**
 * Whether a gate at `advancement` is open to none, some or all of the
 * civilizations whose centres lie `km` from the origin.
 */
export function gateReach(km: number, advancement: number): GateReachType {
    const curve = advancementCurve(km);
    if (curve * (1 - ADVANCEMENT_VARIATION) >= advancement) return "All";
    // The offset stays under a tenth, so the high end itself is not read.
    if (Math.min(curve * (1 + ADVANCEMENT_VARIATION), 1) > advancement)
        return "Some";
    return "None";
}

function initAdvancementGates(host: HTMLElement): void {
    header(
        host,
        "Chart scope: where v0.18.0 opens",
        "Move the fader out from the world origin. The line is the " +
            "advancement of a civilization whose centre lies that far out, " +
            "and the band is the tenth each civilization varies by. The " +
            "ticks under the axis are the rings of civilizations, " +
            `${CIVILIZATION_LATTICE_KM} km apart.`
    );

    // Text on this glass is placed by its edge, not its baseline, so the
    // phone-width style can enlarge it without moving it over a line.
    const X0 = 40;
    const X1 = 548;
    const Y0 = 204;
    const Y1 = 14;
    const x = (km: number): number =>
        X0 + (km / ADVANCEMENT_SATURATION_KM) * (X1 - X0);
    const y = (advancement: number): number => Y0 - advancement * (Y0 - Y1);
    const km = (value: number): string => `${numText(value, 0)} km`;

    const svg = svgEl("svg", {
        viewBox: "0 0 560 232",
        role: "img",
        "aria-label":
            "Civilization advancement against distance from the world " +
            "origin, with the band each civilization varies in and the " +
            "advancements that open Refine, the Dart, the second-tier " +
            "sections and the Heavy Lance.",
    });
    // The block a New Game starts in.
    svg.appendChild(
        svgEl("rect", {
            x: String(x(0)),
            y: String(Y1),
            width: String(x(START_BLOCK_KM) - x(0)),
            height: String(Y0 - Y1),
            class: "widget-mark--band",
        })
    );
    svg.appendChild(
        svgEl(
            "text",
            {
                x: String(x(0) + 4),
                y: String(Y1 + 4),
                "dominant-baseline": "hanging",
                class: "widget-mark--axis",
            },
            "START"
        )
    );
    for (const mark of [0, 0.5, 1]) {
        svg.appendChild(
            svgEl("line", {
                x1: String(X0),
                y1: String(y(mark)),
                x2: String(X1),
                y2: String(y(mark)),
                class: "widget-mark--grid",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(X0 - 6),
                    y: String(y(mark)),
                    "text-anchor": "end",
                    "dominant-baseline": "middle",
                    class: "widget-mark--axis",
                },
                mark.toFixed(1)
            )
        );
    }
    for (let ring = 1; ring * CIVILIZATION_LATTICE_KM <= 4000; ring++) {
        const at = x(ring * CIVILIZATION_LATTICE_KM);
        svg.appendChild(
            svgEl("line", {
                x1: String(at),
                y1: String(Y0),
                x2: String(at),
                y2: String(Y0 + 5),
                class: "widget-mark--cursor",
            })
        );
    }
    for (const mark of [0, 1000, 2000, 3000, 4000]) {
        const last = mark === 4000;
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(last ? X1 : x(mark)),
                    y: String(Y0 + 9),
                    "text-anchor": last ? "end" : mark ? "middle" : "start",
                    "dominant-baseline": "hanging",
                    class: "widget-mark--axis",
                },
                last ? km(mark) : numText(mark, 0)
            )
        );
    }
    // One dashed line per gate value, named at the right end where the
    // curve is far above it. The two lowest lines are close, so one name
    // hangs under its line and the other stands on its own.
    const gateWords: [number, string, boolean][] = [
        [0.25, "0.25 Refine, Dart", true],
        [0.3, "0.30 second tier", false],
        [0.6, "0.60 Heavy Lance", false],
    ];
    for (const [advancement, words, under] of gateWords) {
        svg.appendChild(
            svgEl("line", {
                x1: String(X0),
                y1: String(y(advancement)),
                x2: String(X1),
                y2: String(y(advancement)),
                class: "widget-mark--tier",
            })
        );
        svg.appendChild(
            svgEl(
                "text",
                {
                    x: String(X1 - 2),
                    y: String(y(advancement) + (under ? 4 : -4)),
                    "text-anchor": "end",
                    "dominant-baseline": under ? "hanging" : "auto",
                    class: "widget-mark--label-tier",
                },
                words
            )
        );
    }
    const trace = (reads: (at: number) => number): string[] => {
        const points: string[] = [];
        for (let at = 0; at <= ADVANCEMENT_SATURATION_KM; at += 40) {
            points.push(`${x(at).toFixed(1)},${y(reads(at)).toFixed(1)}`);
        }
        return points;
    };
    svg.appendChild(
        svgEl("polygon", {
            points: [
                ...trace((at) => advancementBand(at).high),
                ...trace((at) => advancementBand(at).low).reverse(),
            ].join(" "),
            class: "widget-mark--spread",
        })
    );
    svg.appendChild(
        svgEl("path", {
            d: `M${trace(advancementCurve).join(" L")}`,
            class: "widget-mark--now",
        })
    );
    const cursor = svgEl("line", {
        y1: String(Y1),
        y2: String(Y0),
        class: "widget-mark--cursor",
    });
    const whisker = svgEl("line", { class: "widget-mark--dwell" });
    const dot = svgEl("circle", { r: "4", class: "widget-mark--dot-now" });
    svg.appendChild(cursor);
    svg.appendChild(whisker);
    svg.appendChild(dot);
    const plot = el("div", "widget__plot");
    plot.appendChild(svg);

    const board = el("div", "widget__stack widget__stack--board");
    const stats = el("div", "widget__stats");
    const distanceStat = stat(stats, "distance");
    const ringStat = stat(stats, "rings out");
    const readsStat = stat(stats, "civilizations read");
    const readout = el("p", "widget__readout");
    readout.setAttribute("aria-live", "polite");

    const fader = control(
        "civilization centre",
        0,
        ADVANCEMENT_SATURATION_KM,
        20,
        2 * CIVILIZATION_LATTICE_KM,
        (value) => `${km(value)} from the origin`,
        () => update()
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(fader.row);

    const fixed = (value: number): string => value.toFixed(2);
    // The first distance a gate is open to some and to all, to the 10 km.
    const opensAt = (gate: AdvancementGate, share: number): string =>
        km(Math.round(advancementRadiusKm(gate.advancement / share) / 10) * 10);
    const update = (): void => {
        const at = Number(fader.input.value);
        const band = advancementBand(at);
        const curve = advancementCurve(at);
        for (const mark of [cursor, whisker]) {
            mark.setAttribute("x1", String(x(at)));
            mark.setAttribute("x2", String(x(at)));
        }
        whisker.setAttribute("y1", String(y(band.low)));
        whisker.setAttribute("y2", String(y(band.high)));
        dot.setAttribute("cx", String(x(at)));
        dot.setAttribute("cy", String(y(curve)));

        board.replaceChildren();
        const open: Record<GateReachType, string[]> = {
            None: [],
            Some: [],
            All: [],
        };
        for (const gate of ADVANCEMENT_GATES) {
            const reach = gateReach(at, gate.advancement);
            open[reach].push(gate.name);
            const service = gate.kind === "service";
            const cell = el("div", "widget__cell widget__cell--board");
            cell.classList.add(
                reach === "All"
                    ? "is-live"
                    : reach === "Some"
                      ? "is-hit"
                      : "is-off"
            );
            cell.appendChild(el("b", undefined, gate.name));
            cell.appendChild(
                el(
                    "span",
                    "widget__kind widget__kind--generated",
                    `${gate.kind.toUpperCase()} AT ${fixed(gate.advancement)} - ` +
                        (reach === "All"
                            ? "OPEN"
                            : reach === "Some"
                              ? "OPEN TO SOME"
                              : "CLOSED")
                )
            );
            cell.appendChild(
                document.createTextNode(
                    reach === "All"
                        ? service
                            ? "every living station this far out refines"
                            : "open to every civilization this far out; half of them know it"
                        : reach === "Some"
                          ? `only where the civilization reads high; all of them from ${opensAt(gate, 1 - ADVANCEMENT_VARIATION)}`
                          : `first from about ${opensAt(gate, 1 + ADVANCEMENT_VARIATION)}`
                )
            );
            board.appendChild(cell);
        }
        distanceStat.textContent = km(at);
        ringStat.textContent = (at / CIVILIZATION_LATTICE_KM).toFixed(1);
        // Near the origin the band is narrower than a hundredth.
        const reads =
            fixed(band.low) === fixed(band.high)
                ? `about ${fixed(curve)}`
                : `${fixed(band.low)} to ${fixed(band.high)}`;
        readsStat.textContent = reads;
        const list = (names: string[]): string =>
            names.length > 2
                ? `${names.length} of the ${ADVANCEMENT_GATES.length}`
                : names.join(" and ");
        const words = [`${km(at)} out a civilization reads ${reads}.`];
        if (at <= START_BLOCK_KM)
            words.push(
                "A New Game starts in this block, so the start station " +
                    "neither refines nor builds any of these."
            );
        if (open.All.length === ADVANCEMENT_GATES.length)
            words.push("Everything here is open.");
        else if (open.All.length || open.Some.length)
            words.push(
                [
                    open.All.length ? `Open: ${list(open.All)}.` : "",
                    open.Some.length ? `Open to some: ${list(open.Some)}.` : "",
                ]
                    .filter(Boolean)
                    .join(" ")
            );
        else if (at > START_BLOCK_KM)
            words.push(
                "Nothing new opens yet: the first refinery is about " +
                    `${opensAt(ADVANCEMENT_GATES[0], 1 + ADVANCEMENT_VARIATION)} out.`
            );
        readout.textContent = words.join(" ");
    };
    host.appendChild(controls);
    host.appendChild(plot);
    host.appendChild(board);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "The distance is the civilization's centre, not the station: a " +
                `civilization keeps stations up to ${INFLUENCE_REACH_KM} km from its ` +
                "centre, and each one reads its civilization's advancement. " +
                "A New Game starts at a station of a civilization whose " +
                `centre is within ${km(Math.round(START_BLOCK_KM))} of the origin. ` +
                "An open section is not a known one: each civilization " +
                "knows an open section on one even draw, so about half of " +
                "them build it. Refine has no draw."
        )
    );
    update();
}

// ---- v0.18.0: the key row -------------------------------------------------

// The flight key row, mirrored from the game as data. The verbs and their
// order: crates/nova_hud/src/keybind_dock.rs DOCK_VERBS :137. `from` names
// the action or the section class whose default sources the chip draws, in
// Rust spelling: flight_bindings :30, camera_bindings :133 and
// section_default_bindings :193 of
// crates/nova_ship/src/input/bindings.rs, and interface_toggle at
// crates/nova_interface/src/bindings.rs :50. DOCK and HELM hold no pad button:
// on a pad each is the RCS button plus the GOTO or ORBIT button
// (crates/nova_ship/src/input/player/hints.rs `chord` :335). ROLL is one chip
// over two actions: `from` is roll_left and `pair` roll_right. Neither holds a
// pad button, so on a pad the chip keeps its keys (crates/nova_input/src/
// device.rs `hint_source` :36).
export const KEY_ROW_VERBS: {
    verb: string;
    from: string;
    desk: string;
    pair?: { from: string; desk: string };
    pad: string[];
}[] = [
    {
        verb: "INTERFACE",
        from: "interface_toggle",
        desk: "Tab",
        pad: ["RightThumb"],
    },
    { verb: "DRIVE", from: "main_drive", desk: "KeyW", pad: ["RightTrigger"] },
    {
        verb: "ROLL",
        from: "roll_left",
        desk: "KeyQ",
        pair: { from: "roll_right", desk: "KeyE" },
        pad: [],
    },
    { verb: "STOP", from: "autopilot_stop", desk: "KeyX", pad: ["East"] },
    {
        verb: "RCS",
        from: "rcs_modifier",
        desk: "ShiftLeft",
        pad: ["LeftThumb"],
    },
    { verb: "RADAR", from: "radar_hold", desk: "ControlLeft", pad: ["DPadUp"] },
    { verb: "GOTO", from: "autopilot_goto", desk: "KeyG", pad: ["North"] },
    { verb: "ORBIT", from: "autopilot_orbit", desk: "KeyO", pad: ["South"] },
    { verb: "CANCEL", from: "autopilot_off", desk: "KeyZ", pad: ["West"] },
    { verb: "DOCK", from: "dock", desk: "KeyD", pad: ["LeftThumb", "North"] },
    {
        verb: "HELM",
        from: "dock_helm",
        desk: "KeyH",
        pad: ["LeftThumb", "South"],
    },
    { verb: "MINE", from: "Mining", desk: "KeyV", pad: ["RightTrigger2"] },
    {
        verb: "AIM",
        from: "combat_stance",
        desk: "Right",
        pad: ["LeftTrigger2"],
    },
    { verb: "FIRE", from: "Turret", desk: "Left", pad: ["RightTrigger2"] },
    { verb: "TORPEDO", from: "Torpedo", desk: "KeyF", pad: ["LeftTrigger"] },
    { verb: "RAILGUN", from: "Railgun", desk: "KeyR", pad: ["Select"] },
];

// The cap a player reads for a Rust source name. Any other key is its name
// less the `Key` prefix.
const KEY_ROW_CAPS: Record<string, string> = {
    ShiftLeft: "Shift",
    ControlLeft: "Ctrl",
    Right: "RMB",
    Left: "LMB",
    RightThumb: "R3",
    LeftThumb: "L3",
    RightTrigger: "RB",
    LeftTrigger: "LB",
    RightTrigger2: "RT",
    LeftTrigger2: "LT",
    North: "Y",
    South: "A",
    East: "B",
    West: "X",
    DPadUp: "D-Pad Up",
    Select: "View",
};

/**
 * How the game lays the row out, in Rust spelling: the dock node of
 * keybind_dock.rs `keybind_dock_hud`, with DOCK_CHIP_GAP_PX between chips and
 * between wrapped lines, and DOCK_SIDE_PX at each side. Both are UI kit
 * spacing tokens (crates/nova_ui/src/widget/layout.rs `metrics`): GAP_S 4 and
 * GAP_XL 16. One centred row; a row too wide wraps its last chips
 * onto lines above it, and each line is centred.
 */
export const KEY_ROW_LAYOUT = {
    justify: "Center",
    wrap: "WrapReverse",
    gapPx: 4,
    sidePx: 16,
};

/** The CSS keyword for a Bevy layout variant: `WrapReverse`, `wrap-reverse`. */
function cssKeyword(variant: string): string {
    return variant.replace(/(?!^)[A-Z]/g, "-$&").toLowerCase();
}

/**
 * What the travel lock is, or what holds the ship. A docked ship keeps its
 * lock on the partner. `DockedShip` is a new dock on a living ship, which
 * flies the pair; `DockedHeld` is that dock after HELM; `DockedStation` is a
 * living station, which owns the helm.
 */
export type KeyRowLockType =
    | "None"
    | "NoPort"
    | "PortFar"
    | "PortReady"
    | "DockedShip"
    | "DockedHeld"
    | "DockedStation";

/** The flight context the key row reads. */
export interface KeyRowContext {
    pad: boolean;
    lock: KeyRowLockType;
    /** A gravity well dominates the ship. */
    well: boolean;
    /** The hull carries a turret, a torpedo bay and a railgun. */
    armed: boolean;
    weaponsHot: boolean;
    /** The hull carries a mining beam. */
    mining: boolean;
}

/** How the row paints a chip: dark, lit, or inverted for a live state. */
export type KeyChipStateType = "Dim" | "Available" | "Hot";

/** One chip on the row. */
export interface KeyChip {
    verb: string;
    caps: string[];
    state: KeyChipStateType;
}

/**
 * The chips the key row draws in `context`, in row order, for a flyable hull
 * that grants every maneuver, has RCS propellant, holds no key down and flies
 * no autopilot maneuver. Each rule cites its line in
 * crates/nova_ship/src/input/player/hints.rs `update_flight_verb_hints`; the
 * hot states are keybind_dock.rs `chip_state` :668.
 */
export function keyRowChips(context: KeyRowContext): KeyChip[] {
    const { lock } = context;
    const docked = lock.startsWith("Docked");
    // :358 `docked_without_helm`: a hull that does not drive its pair.
    const flies = !docked || lock === "DockedHeld";
    const lit = (ready: boolean): KeyChipStateType =>
        ready ? "Available" : "Dim";
    // :455 a weapon chip shows while the weapons are hot and it has a key.
    const weapon = context.armed && context.weaponsHot ? "Available" : null;
    // A verb that maps to null is off the row.
    const states: Record<string, KeyChipStateType | null> = {
        // :466 and :528: on the row and lit while the flight rig exists.
        INTERFACE: "Available",
        RADAR: "Available",
        // :472, :478, :553 and the gate :414: dark on a hull that is held.
        DRIVE: lit(flies),
        STOP: lit(flies),
        RCS: lit(flies),
        // :496 ROLL is dark on a held hull too; the scope holds no RCS key
        // and flies no autopilot, which also dim it.
        ROLL: lit(flies),
        // :494 on the row while a lock is not the docked partner.
        GOTO: lock !== "None" && !docked ? "Available" : null,
        // :508 on the row near a dominant well; :414 dark on a held hull.
        ORBIT: context.well ? lit(flies) : null,
        // :521 on the row only while the autopilot is engaged.
        CANCEL: null,
        // :539 on the row while docked or while the lock carries a port
        // (:447), lit when the hull admits you and a port pair is in reach,
        // hot while docked.
        DOCK: docked
            ? "Hot"
            : lock === "PortFar" || lock === "PortReady"
              ? lit(lock === "PortReady")
              : null,
        // :560 on the row while docked; a living station refuses it; hot
        // while you hold the helm.
        HELM: !docked
            ? null
            : lock === "DockedHeld"
              ? "Hot"
              : lit(lock === "DockedShip"),
        // :573 on the row while the first mining beam holds a key.
        MINE: context.mining ? "Available" : null,
        // :583 on the row of an armed hull; hot while the weapons are hot.
        AIM: !context.armed ? null : context.weaponsHot ? "Hot" : "Available",
        // :589 to :591.
        FIRE: weapon,
        TORPEDO: weapon,
        RAILGUN: weapon,
    };
    return KEY_ROW_VERBS.flatMap(({ verb, desk, pair, pad }) => {
        const state = states[verb];
        if (!state) return [];
        const keys = pair ? [desk, pair.desk] : [desk];
        const caps = (context.pad && pad.length > 0 ? pad : keys).map(
            (name) => KEY_ROW_CAPS[name] ?? name.replace(/^Key/, "")
        );
        return [{ verb, caps, state }];
    });
}

function initKeyRow(host: HTMLElement): void {
    header(
        host,
        "Key row scope: the chips that apply",
        "Set the flight context. The row draws the chips the game draws, " +
            "in the game's order, centred as on the HUD. A row too wide " +
            "for the screen puts its last chips on a line above. " +
            "A dark chip is on the row but the press does nothing now; an " +
            "inverted chip names a state the ship is in."
    );

    const context: KeyRowContext = {
        pad: false,
        lock: "None",
        well: false,
        armed: true,
        weaponsHot: false,
        mining: false,
    };
    const locks: [KeyRowLockType, string][] = [
        ["None", "no lock"],
        ["NoPort", "lock, no port"],
        ["PortFar", "port, far"],
        ["PortReady", "port, in reach"],
        ["DockedShip", "docked: ship"],
        ["DockedHeld", "docked: helm taken"],
        ["DockedStation", "docked: station"],
    ];
    const lockKeys = keyRow(
        locks.map(([, label]) => label),
        0,
        (index) => {
            context.lock = locks[index][0];
            update();
        }
    );
    lockKeys.row.prepend(el("span", "widget__keys-label", "lock"));

    const flags = el("div", "widget__keys");
    flags.appendChild(el("span", "widget__keys-label", "ship"));
    const toggles: [
        "well" | "armed" | "weaponsHot" | "mining" | "pad",
        string,
    ][] = [
        ["well", "gravity well"],
        ["armed", "weapons aboard"],
        ["weaponsHot", "weapons hot"],
        ["mining", "mining beam"],
        ["pad", "gamepad"],
    ];
    for (const [key, label] of toggles) {
        const button = el("button", "widget__btn", label);
        button.type = "button";
        const paint = (): void => {
            button.classList.toggle("is-on", context[key]);
            button.setAttribute("aria-pressed", String(context[key]));
        };
        button.addEventListener("click", () => {
            context[key] = !context[key];
            paint();
            update();
        });
        paint();
        flags.appendChild(button);
    }

    const dock = el("div", "widget__dock");
    dock.style.justifyContent = cssKeyword(KEY_ROW_LAYOUT.justify);
    dock.style.flexWrap = cssKeyword(KEY_ROW_LAYOUT.wrap);
    dock.style.gap = `${KEY_ROW_LAYOUT.gapPx}px`;
    dock.style.padding = `12px ${KEY_ROW_LAYOUT.sidePx}px`;
    const readout = el("p", "widget__readout");
    readout.setAttribute("aria-live", "polite");

    const update = (): void => {
        const chips = keyRowChips(context);
        dock.replaceChildren(
            ...chips.map((chip) => {
                const node = el("span", "widget__chip");
                node.classList.add(`is-${chip.state.toLowerCase()}`);
                for (const cap of chip.caps) {
                    node.appendChild(el("kbd", "widget__cap", cap));
                }
                node.appendChild(el("b", undefined, chip.verb));
                return node;
            })
        );

        const words = (state: KeyChipStateType): string =>
            chips
                .filter((chip) => chip.state === state)
                .map((chip) => chip.verb)
                .join(", ");
        const dim = words("Dim");
        const hot = words("Hot");
        readout.textContent =
            `${chips.length} of ${KEY_ROW_VERBS.length} chips. ` +
            (dim ? `Dark: ${dim}. ` : "No chip is dark. ") +
            (hot ? `Inverted: ${hot}.` : "");
    };

    host.appendChild(lockKeys.row);
    host.appendChild(flags);
    host.appendChild(dock);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "The scope assumes a hull that can fly, with RCS propellant, no " +
                "key held and no autopilot maneuver. It draws the default " +
                "keys; the game draws the keys you bound. Not shown: CANCEL " +
                "joins the row while the autopilot is engaged, and RADAR, " +
                "DRIVE, ROLL, RCS, STOP, GOTO, ORBIT and FIRE invert while their " +
                "state is live. A new dock on a living ship leaves the " +
                "partner flying the pair, so your flight chips go dark " +
                "until you take the helm."
        )
    );
    update();
}

// ---- v0.18.0: how loud at what range ---------------------------------------

/** The track that scales a sound category: crates/nova_sound `SoundBus`. */
export type SoundBusType = "Effect" | "Ui";

/** One row of the game's sound balance table. */
export interface SoundLevelRow {
    /** The `SoundCategoryType` variant, as a scenario `PlaySound` names it. */
    category: string;
    /** What kind of sound plays in the row. */
    what: string;
    bus: SoundBusType;
    /** The level relative to the loudness every clip is measured to, in dB. */
    levelDb: number;
    /** Full level inside this distance, in meters. 0 for an interface row. */
    referenceM: number;
    /** Silent at and past this distance, in meters. 0 for an interface row. */
    maxM: number;
    /** A loop's `(at zero, at full)` intensity offsets in dB, or null. */
    loopDb: [number, number] | null;
}

/** One balance row, in the table's column order. */
function soundLevelRow(
    category: string,
    what: string,
    bus: SoundBusType,
    levelDb: number,
    referenceM: number,
    maxM: number,
    loopDb: [number, number] | null = null
): SoundLevelRow {
    return { category, what, bus, levelDb, referenceM, maxM, loopDb };
}

// The balance table, row for row and in its order, from
// crates/nova_sound/src/category.rs `SoundCategoryType::spec` :200-230 (bus,
// dB, reference m, max m and loop dB columns; the `what` words follow each
// variant's doc comment). The widget test reads the rows back from that file.
export const SOUND_ROWS: SoundLevelRow[] = [
    soundLevelRow("Collapse", "a ship coming apart", "Effect", -6, 600, 10000),
    soundLevelRow(
        "Explosion",
        "a section, rock or warhead",
        "Effect",
        -12,
        400,
        8000
    ),
    soundLevelRow("HeavyWeapon", "the railgun report", "Effect", -6, 400, 8000),
    soundLevelRow(
        "Launch",
        "a torpedo leaving its tube",
        "Effect",
        -9,
        250,
        5000
    ),
    soundLevelRow(
        "Ignition",
        "a torpedo drive lighting",
        "Effect",
        -12,
        250,
        5000
    ),
    soundLevelRow("Weapon", "a point-defense gun", "Effect", -14, 200, 3000),
    soundLevelRow(
        "Impact",
        "a round on plate or stone",
        "Effect",
        -13,
        150,
        2500
    ),
    soundLevelRow(
        "HeavyImpact",
        "a railgun slug landing",
        "Effect",
        -8,
        250,
        5000
    ),
    soundLevelRow(
        "TorpedoDeath",
        "a dud or an intercept",
        "Effect",
        -10,
        200,
        3000
    ),
    soundLevelRow("Reload", "a weapon reloading", "Effect", -16, 40, 800),
    soundLevelRow("Machinery", "doors, stows, clamps", "Effect", -22, 30, 600),
    soundLevelRow(
        "Pickup",
        "the intake taking a canister",
        "Effect",
        -16,
        30,
        600
    ),
    soundLevelRow("Mining", "a mining beam pulse", "Effect", -14, 60, 1500),
    soundLevelRow(
        "DryFire",
        "a gun on an empty magazine",
        "Effect",
        -20,
        20,
        300
    ),
    soundLevelRow(
        "Drive",
        "a main drive hum",
        "Effect",
        -8,
        250,
        6000,
        [-18, 0]
    ),
    soundLevelRow("Rcs", "the RCS hiss", "Effect", -24, 200, 1500, [-8, 0]),
    soundLevelRow(
        "Charge",
        "a railgun charging",
        "Effect",
        -6,
        100,
        3000,
        [-9, 0]
    ),
    soundLevelRow("Alarm", "incoming lock, hull warning", "Ui", -5, 0, 0),
    soundLevelRow("Cockpit", "lock, safety, kill confirm", "Ui", -6, 0, 0),
    soundLevelRow("CockpitTick", "retarget, ammo dry", "Ui", -12, 0, 0),
    soundLevelRow("UiClick", "a button press", "Ui", -14, 0, 0),
    soundLevelRow("UiTick", "pointer, detent, keystroke", "Ui", -15, 0, 0),
    soundLevelRow("UiConfirm", "a command that worked", "Ui", -9, 0, 0),
    soundLevelRow("UiError", "the deny buzz", "Ui", -9, 0, 0),
    soundLevelRow("Notice", "a HUD notice line", "Ui", -8, 0, 0),
    soundLevelRow("Objective", "an objective posted or ended", "Ui", -5, 0, 0),
    soundLevelRow("Comms", "a comms line", "Ui", -11, 0, 0),
    soundLevelRow("Editor", "a part seated in the editor", "Ui", -9, 0, 0),
    soundLevelRow(
        "Preview",
        "a sound file played in the editor",
        "Ui",
        -6,
        0,
        0
    ),
    soundLevelRow(
        "TerminalBed",
        "the terminal's ambient bed",
        "Ui",
        -24,
        0,
        0,
        [0, 0]
    ),
];

/**
 * The share of a row's max distance over which the fade to silence runs:
 * crates/nova_sound/src/category.rs `FADE_OUT_SHARE` :128.
 */
export const SOUND_FADE_OUT_SHARE = 0.25;

/** The loudness every clip is brought to when it loads, in LUFS:
 * crates/nova_sound/src/loudness.rs `LOUDNESS_TARGET_LUFS` :29. */
export const SOUND_LOUDNESS_TARGET_LUFS = -23;

/**
 * The distance fade of an Effect row `distanceM` from the listener, as
 * crates/nova_sound/src/category.rs `SoundCategory::distance_fade` :282:
 * 1 inside the reference distance, then reference / distance, times
 * (1 - smoothstep) over the last quarter before max, and 0 at max.
 */
export function soundFade(row: SoundLevelRow, distanceM: number): number {
    const distance = Math.max(0, distanceM);
    if (distance >= row.maxM) return 0;
    const reference = Math.max(row.referenceM, Number.MIN_VALUE);
    const inverse = distance <= reference ? 1 : reference / distance;
    const fadeStart = row.maxM * (1 - SOUND_FADE_OUT_SHARE);
    if (distance <= fadeStart) return inverse;
    const t = (distance - fadeStart) / (row.maxM - fadeStart);
    return inverse * (1 - t * t * (3 - 2 * t));
}

/**
 * The level a row plays at `distanceM` away, in dB, or null when it is
 * silent there. An interface row plays flat at its level.
 */
export function soundLevelDb(
    row: SoundLevelRow,
    distanceM: number
): number | null {
    if (row.bus === "Ui") return row.levelDb;
    const fade = soundFade(row, distanceM);
    return fade > 0 ? row.levelDb + 20 * Math.log10(fade) : null;
}

// The fader is logarithmic: the near rows change over tens of meters and
// the far ones over kilometers. Step 0 is 10 m and the last step 10 km.
const SOUND_FADER_STEPS = 120;
function soundFaderMeters(step: number): number {
    const raw = 10 * Math.pow(1000, step / SOUND_FADER_STEPS);
    const grain = raw < 100 ? 1 : raw < 1000 ? 10 : 100;
    return Math.round(raw / grain) * grain;
}

function initSoundLevels(host: HTMLElement): void {
    header(
        host,
        "Sound scope: how loud at what range",
        "Move the listener away from the sound. Each world row keeps its " +
            "full level out to its first distance, then falls, and is " +
            "silent at its second. The interface rows play flat."
    );

    // The bar spans 48 dB: a sound 48 dB under the loudness target reads
    // as an empty bar, and its number still shows.
    const FLOOR_DB = -48;
    const width = (db: number): string =>
        `${(Math.min(1, Math.max(0, (db - FLOOR_DB) / -FLOOR_DB)) * 100).toFixed(1)}%`;
    const dbText = (db: number): string =>
        `${db < -0.5 ? "-" : ""}${numText(Math.abs(db), 0)} dB`;

    const fader = control(
        "distance",
        0,
        SOUND_FADER_STEPS,
        1,
        59,
        (step) => meters(soundFaderMeters(step)),
        () => update()
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(fader.row);

    interface Line {
        row: SoundLevelRow;
        line: HTMLElement;
        live: HTMLElement;
        value: HTMLElement;
    }
    const lines: Line[] = [];
    const block = (bus: SoundBusType, label: string): HTMLElement => {
        const list = el("div", "widget__levels");
        for (const row of SOUND_ROWS.filter((r) => r.bus === bus)) {
            const line = el("div", "widget__level");
            const name = el("span", "widget__level-name");
            name.appendChild(el("b", undefined, row.category));
            name.appendChild(
                el(
                    "span",
                    undefined,
                    bus === "Effect"
                        ? `${row.what}, ${meters(row.referenceM)} / ${meters(row.maxM)}`
                        : row.what
                )
            );
            const bar = el("span", "widget__level-bar");
            const full = el("span", "widget__level-full");
            full.style.width = width(row.levelDb);
            const live = el("span", "widget__level-live");
            bar.appendChild(full);
            bar.appendChild(live);
            const value = el("span", "widget__level-db");
            line.appendChild(name);
            line.appendChild(bar);
            line.appendChild(value);
            list.appendChild(line);
            lines.push({ row, line, live, value });
        }
        const wrap = el("div");
        wrap.appendChild(el("p", "widget__rowlabel", label));
        wrap.appendChild(list);
        return wrap;
    };
    const effects = block(
        "Effect",
        "World sounds, Effects slider: full to / silent at"
    );
    const interfaceRows = block(
        "Ui",
        "Interface sounds, Interface slider: flat"
    );

    const stats = el("div", "widget__stats");
    const distanceStat = stat(stats, "distance");
    const heardStat = stat(stats, "world rows heard");
    const loudestStat = stat(stats, "loudest");
    const readout = el("p", "widget__readout");
    readout.setAttribute("aria-live", "polite");

    const update = (): void => {
        const distance = soundFaderMeters(Number(fader.input.value));
        for (const { row, line, live, value } of lines) {
            const db = soundLevelDb(row, distance);
            live.style.width = db === null ? "0%" : width(db);
            value.textContent = db === null ? "silent" : dbText(db);
            line.classList.toggle("is-off", db === null);
        }
        const world = SOUND_ROWS.filter((row) => row.bus === "Effect");
        const heard = world
            .map((row) => ({ row, db: soundLevelDb(row, distance) }))
            .filter(
                (hit): hit is { row: SoundLevelRow; db: number } =>
                    hit.db !== null
            );
        const silent = world.filter(
            (row) => soundLevelDb(row, distance) === null
        );
        heard.sort((a, b) => b.db - a.db);
        distanceStat.textContent = meters(distance);
        heardStat.textContent = `${heard.length} of ${world.length}`;
        loudestStat.textContent = heard.length
            ? `${heard[0].row.category} ${dbText(heard[0].db)}`
            : "none";
        const click = SOUND_ROWS.find((row) => row.category === "UiClick");
        const over = click
            ? heard.filter((hit) => hit.db > click.levelDb).length
            : 0;
        readout.textContent =
            `At ${meters(distance)} ` +
            (heard.length
                ? `the loudest world sound is ${heard[0].row.category} at ` +
                  `${dbText(heard[0].db)}, and ${over} of the ${heard.length} ` +
                  `world rows heard sit over a button click (${dbText(click?.levelDb ?? 0)}).`
                : "every world sound is silent.") +
            (silent.length
                ? ` Out of reach: ${silent.map((row) => row.category).join(", ")}.`
                : "");
    };

    host.appendChild(controls);
    host.appendChild(effects);
    host.appendChild(interfaceRows);
    host.appendChild(stats);
    host.appendChild(readout);
    host.appendChild(
        el(
            "p",
            "widget__note",
            "A level is relative to the loudness every clip is measured to " +
                `when it loads (${SOUND_LOUDNESS_TARGET_LUFS} LUFS), before ` +
                "the sliders. The dim bar is the row's full level. A world " +
                "sound fades from the player's ship and pans by its " +
                "direction, your own ship's included. A loop also follows " +
                "its intensity: a drive at low throttle plays up to 18 dB " +
                "under its row, the RCS up to 8 and a railgun charge up to 9."
        )
    );
    update();
}

// ---- crafting-tree --------------------------------------------------------

// The base crafting tree as content generation writes it: the recipes of
// assets/base/recipes/base.nova (from
// crates/nova_authoring/src/base_content/recipes.rs `recipe_catalog`) and the
// names and categories of their items in assets/base/items/base.nova,
// and whether an `unlock_recipe` of assets/base/research/base.nova opens
// the recipe. tests/widgets.test.ts reads the three files and checks every
// field. A Craft plans
// one step per recipe of its chain, each step after the steps that make its
// inputs (`plan_craft`); the queue has no cap.

/** One base recipe. */
export interface CraftRecipe {
    id: string;
    /** `[item, count]` one batch takes, in authored order. */
    inputs: [string, number][];
    /** `[item, count]` one batch makes. */
    output: [string, number];
    /** Game seconds one batch runs. */
    secs: number;
    /**
     * Whether a research node opens the recipe: it then runs on board only
     * while the player holds an unlocker, or at a station that holds one.
     */
    gated: boolean;
}

/** The base recipes, in the builder's tree order. */
export const CRAFT_RECIPES: CraftRecipe[] = [
    {
        id: "base/iron_plate",
        inputs: [["base/IronOre", 2]],
        output: ["base/IronPlate", 1],
        secs: 6,
        gated: false,
    },
    {
        id: "base/graphite",
        inputs: [["base/CarbonOre", 2]],
        output: ["base/Graphite", 1],
        secs: 6,
        gated: false,
    },
    {
        id: "base/water",
        inputs: [["base/WaterIce", 1]],
        output: ["base/Water", 1],
        secs: 4,
        gated: false,
    },
    {
        id: "base/ceramic",
        inputs: [
            ["base/StoneOre", 2],
            ["base/Water", 1],
        ],
        output: ["base/Ceramic", 1],
        secs: 8,
        gated: false,
    },
    {
        id: "base/silicon",
        inputs: [
            ["base/StoneOre", 2],
            ["base/Graphite", 1],
        ],
        output: ["base/Silicon", 1],
        secs: 8,
        gated: false,
    },
    {
        id: "base/steel",
        inputs: [
            ["base/IronPlate", 2],
            ["base/Graphite", 1],
        ],
        output: ["base/Steel", 1],
        secs: 12,
        gated: true,
    },
    {
        id: "base/carbon_fibre",
        inputs: [["base/Graphite", 3]],
        output: ["base/CarbonFibre", 1],
        secs: 16,
        gated: true,
    },
    {
        id: "base/frame",
        inputs: [["base/IronPlate", 2]],
        output: ["base/Frame", 1],
        secs: 8,
        gated: true,
    },
    {
        id: "base/panel",
        inputs: [
            ["base/IronPlate", 1],
            ["base/Ceramic", 1],
        ],
        output: ["base/Panel", 1],
        secs: 8,
        gated: true,
    },
    {
        id: "base/mechanism",
        inputs: [
            ["base/IronPlate", 2],
            ["base/Graphite", 1],
        ],
        output: ["base/Mechanism", 1],
        secs: 10,
        gated: true,
    },
    {
        id: "base/circuit",
        inputs: [
            ["base/Silicon", 1],
            ["base/IronPlate", 1],
        ],
        output: ["base/Circuit", 1],
        secs: 10,
        gated: true,
    },
    {
        id: "base/nozzle",
        inputs: [
            ["base/Ceramic", 2],
            ["base/Graphite", 1],
        ],
        output: ["base/Nozzle", 1],
        secs: 10,
        gated: true,
    },
    {
        id: "base/capacitor",
        inputs: [
            ["base/Graphite", 2],
            ["base/Ceramic", 1],
        ],
        output: ["base/Capacitor", 1],
        secs: 10,
        gated: true,
    },
    {
        id: "base/armor_plate",
        inputs: [
            ["base/Steel", 1],
            ["base/Ceramic", 1],
        ],
        output: ["base/ArmorPlate", 1],
        secs: 15,
        gated: true,
    },
    {
        id: "base/composite",
        inputs: [
            ["base/CarbonFibre", 2],
            ["base/Steel", 1],
        ],
        output: ["base/Composite", 1],
        secs: 20,
        gated: true,
    },
    {
        id: "base/hull_plate",
        inputs: [["base/IronPlate", 1]],
        output: ["base/HullPlate", 1],
        secs: 4,
        gated: true,
    },
    {
        id: "base/pdc_round",
        inputs: [
            ["base/IronPlate", 1],
            ["base/Graphite", 1],
        ],
        output: ["base/PdcRound", 40],
        secs: 8,
        gated: true,
    },
    {
        id: "base/repair_kit",
        inputs: [
            ["base/HullPlate", 2],
            ["base/Panel", 1],
        ],
        output: ["base/RepairKit", 1],
        secs: 12,
        gated: true,
    },
    {
        id: "base/medkit",
        inputs: [
            ["base/Water", 2],
            ["base/Graphite", 1],
        ],
        output: ["base/Medkit", 1],
        secs: 8,
        gated: false,
    },
    {
        id: "base/torpedo",
        inputs: [
            ["base/Steel", 2],
            ["base/Nozzle", 1],
            ["base/Circuit", 1],
            ["base/Mechanism", 1],
        ],
        output: ["base/Torpedo", 1],
        secs: 30,
        gated: true,
    },
    {
        id: "base/rail_slug",
        inputs: [["base/Steel", 1]],
        output: ["base/RailSlug", 2],
        secs: 10,
        gated: true,
    },
    {
        id: "base/research_pack",
        inputs: [
            ["base/IronPlate", 1],
            ["base/Ceramic", 1],
            ["base/Silicon", 1],
        ],
        output: ["base/ResearchPack", 1],
        secs: 12,
        gated: false,
    },
    {
        id: "base/advanced_research_pack",
        inputs: [
            ["base/Steel", 1],
            ["base/Circuit", 1],
            ["base/Panel", 1],
        ],
        output: ["base/AdvancedResearchPack", 1],
        secs: 20,
        gated: true,
    },
    {
        id: "base/expert_research_pack",
        inputs: [
            ["base/Composite", 1],
            ["base/Circuit", 1],
            ["base/Capacitor", 1],
        ],
        output: ["base/ExpertResearchPack", 1],
        secs: 30,
        gated: true,
    },
];

/** The name and category of every item a base recipe names. */
export const CRAFT_ITEMS: Record<string, { name: string; category: string }> = {
    "base/IronOre": { name: "Iron ore", category: "Raw" },
    "base/CarbonOre": { name: "Carbon ore", category: "Raw" },
    "base/StoneOre": { name: "Stone ore", category: "Raw" },
    "base/WaterIce": { name: "Water ice", category: "Raw" },
    "base/IronPlate": { name: "Iron plate", category: "Material" },
    "base/Graphite": { name: "Graphite", category: "Material" },
    "base/Water": { name: "Water", category: "Material" },
    "base/Ceramic": { name: "Ceramic", category: "Material" },
    "base/Silicon": { name: "Silicon", category: "Material" },
    "base/Steel": { name: "Steel", category: "Material" },
    "base/CarbonFibre": { name: "Carbon fibre", category: "Material" },
    "base/Frame": { name: "Frame", category: "Parts" },
    "base/Panel": { name: "Panel", category: "Parts" },
    "base/Mechanism": { name: "Mechanism", category: "Parts" },
    "base/Circuit": { name: "Circuit", category: "Parts" },
    "base/Nozzle": { name: "Nozzle", category: "Parts" },
    "base/Capacitor": { name: "Capacitor", category: "Parts" },
    "base/ArmorPlate": { name: "Armor plate", category: "Parts" },
    "base/Composite": { name: "Composite", category: "Parts" },
    "base/HullPlate": { name: "Hull plate", category: "Repair" },
    "base/PdcRound": { name: "PDC round", category: "Ammo" },
    "base/Medkit": { name: "Medkit", category: "Medical" },
    "base/RepairKit": { name: "Repair kit", category: "Repair" },
    "base/Torpedo": { name: "Torpedo", category: "Ammo" },
    "base/RailSlug": { name: "Rail slug", category: "Ammo" },
    "base/ResearchPack": { name: "Research pack", category: "Research" },
    "base/AdvancedResearchPack": {
        name: "Advanced research pack",
        category: "Research",
    },
    "base/ExpertResearchPack": {
        name: "Expert research pack",
        category: "Research",
    },
};

/** Whether the ship is docked, and whether that station holds every unlocker. */
export type CraftSite = "ship" | "locked_station" | "researched_station";

/** Where a step runs. */
export type CraftMode = "ship" | "station";

/** Selects the ship first, then the station if it holds an unlocker. */
export function craftModeAt(
    recipe: CraftRecipe,
    site: CraftSite,
    held: boolean
): CraftMode | null {
    if (!recipe.gated || held) return "ship";
    return site === "researched_station" ? "station" : null;
}

/** One step of a planned chain: a recipe and the batches it runs. */
export interface CraftStep {
    recipe: CraftRecipe;
    batches: number;
}

/** What one Craft of a recipe queues when cargo is only ore. */
export interface CraftChain {
    /** One step per recipe, in run order: a step runs after its inputs. */
    steps: CraftStep[];
    /** The items no recipe makes that the chain takes, `[item, count]`. */
    raw: [string, number][];
    /** Game seconds the steps run, one at a time. */
    secs: number;
}

/** The recipe that makes `item`, if one does: each output has one. */
function craftMaker(item: string): CraftRecipe | undefined {
    return CRAFT_RECIPES.find((recipe) => recipe.output[0] === item);
}

/**
 * The chain one Craft of `batches` of the recipe that makes `output` queues
 * from ore alone: every recipe under it once, with the batches its parents
 * need, rounded up to whole batches.
 */
export function craftChain(output: string, batches: number): CraftChain {
    const top = craftMaker(output);
    if (!top) throw new Error(`craftChain: no recipe makes ${output}`);
    // The longest path from the top: every recipe that takes an output is
    // planned before the recipe that makes it.
    const depth = new Map<CraftRecipe, number>();
    const walk = (recipe: CraftRecipe, at: number): void => {
        if ((depth.get(recipe) ?? -1) >= at) return;
        depth.set(recipe, at);
        for (const [item] of recipe.inputs) {
            const maker = craftMaker(item);
            if (maker) walk(maker, at + 1);
        }
    };
    walk(top, 0);
    const index = (recipe: CraftRecipe): number =>
        CRAFT_RECIPES.indexOf(recipe);
    const planned = [...depth.keys()].sort(
        (a, b) =>
            (depth.get(a) ?? 0) - (depth.get(b) ?? 0) || index(a) - index(b)
    );
    const units = new Map<string, number>();
    const raw = new Map<string, number>();
    const steps: CraftStep[] = [];
    for (const recipe of planned) {
        const count =
            recipe === top
                ? batches
                : Math.ceil(
                      (units.get(recipe.output[0]) ?? 0) / recipe.output[1]
                  );
        steps.push({ recipe, batches: count });
        for (const [item, each] of recipe.inputs) {
            const into = craftMaker(item) ? units : raw;
            into.set(item, (into.get(item) ?? 0) + each * count);
        }
    }
    steps.sort(
        (a, b) =>
            (depth.get(b.recipe) ?? 0) - (depth.get(a.recipe) ?? 0) ||
            index(a.recipe) - index(b.recipe)
    );
    return {
        steps,
        raw: [...raw.entries()].sort(
            (a, b) =>
                Object.keys(CRAFT_ITEMS).indexOf(a[0]) -
                Object.keys(CRAFT_ITEMS).indexOf(b[0])
        ),
        secs: steps.reduce((sum, s) => sum + s.recipe.secs * s.batches, 0),
    };
}

function craftItemName(item: string): string {
    return CRAFT_ITEMS[item]?.name ?? item;
}

function craftSecsText(secs: number): string {
    const whole = Math.round(secs);
    if (whole < 60) return `${whole} s`;
    const rest = whole % 60;
    return rest
        ? `${Math.floor(whole / 60)} min ${rest} s`
        : `${whole / 60} min`;
}

function initCraftingTree(host: HTMLElement): void {
    header(
        host,
        "Craft list: the tree from ore",
        "Pick where the ship is and the research you hold, then a recipe. " +
            "A recipe no node opens, or one whose node you hold, runs on " +
            "board, docked too. Else it runs only at a station " +
            "with an unlocker. A recipe that does not run " +
            "there is dim here, after the live rows, and Craft is disabled; " +
            "the game's Craft list does not list it. The chain is what one " +
            "Craft queues when cargo is only ore."
    );

    const sites: CraftSite[] = ["ship", "locked_station", "researched_station"];
    const siteWords = ["UNDOCKED", "STATION: NO NODES", "STATION: EVERY NODE"];
    const categories = [
        "Material",
        "Parts",
        "Repair",
        "Ammo",
        "Medical",
        "Research",
    ];
    let site: CraftSite = "researched_station";
    let held = false;
    let category: string | null = null;
    let picked =
        CRAFT_RECIPES.find((recipe) => recipe.output[0] === "base/Torpedo") ??
        CRAFT_RECIPES[0];
    let batches = 1;

    const siteKeys = keyRow(siteWords, sites.indexOf(site), (at) => {
        site = sites[at];
        update();
    });
    siteKeys.row.prepend(el("span", "widget__keys-label", "ship"));
    const researchKeys = keyRow(["NO NODES", "EVERY NODE"], 0, (at) => {
        held = at === 1;
        update();
    });
    researchKeys.row.prepend(el("span", "widget__keys-label", "research"));
    const filterKeys = keyRow(
        ["ALL", ...categories.map((word) => word.toUpperCase())],
        0,
        (at) => {
            category = at === 0 ? null : categories[at - 1];
            update();
        }
    );
    filterKeys.row.prepend(el("span", "widget__keys-label", "show"));
    const batchControl = control(
        "Batches",
        1,
        10,
        1,
        batches,
        (value) => String(value),
        () => {
            batches = Number(batchControl.input.value);
            update();
        }
    );
    const controls = el("div", "widget__controls");
    controls.appendChild(batchControl.row);

    // The game's Craft column has no such chip; it lists what runs there.
    const siteChip = el("span", "widget__recipe-site");
    const table = el("div", "widget__recipes");
    const head = el("div", "widget__recipe widget__recipe--head");
    for (const [word, cls] of [
        ["Craft", "widget__recipe-makes"],
        ["Needs", "widget__recipe-needs"],
        ["Time", ""],
        ["Research", ""],
        ["Site", ""],
    ]) {
        head.appendChild(el("span", cls || undefined, word));
    }
    table.appendChild(head);
    const costs: HTMLElement[] = [];
    const rows = CRAFT_RECIPES.map((recipe) => {
        const row = el("button", "widget__recipe");
        row.type = "button";
        const [item, count] = recipe.output;
        row.appendChild(
            el(
                "span",
                "widget__recipe-makes",
                count > 1
                    ? `${count} ${craftItemName(item)}`
                    : craftItemName(item)
            )
        );
        row.appendChild(
            el(
                "span",
                "widget__recipe-needs",
                recipe.inputs
                    .map(([input, n]) => `${n} ${craftItemName(input)}`)
                    .join(", ")
            )
        );
        row.appendChild(el("span", undefined, `${recipe.secs} s`));
        row.appendChild(
            el(
                "span",
                "widget__recipe-tier",
                recipe.gated ? "Required" : "None"
            )
        );
        const cost = el("span");
        costs.push(cost);
        row.appendChild(cost);
        row.addEventListener("click", () => {
            picked = recipe;
            update();
        });
        table.appendChild(row);
        return row;
    });

    const chain = el("div", "widget__chain");
    const stats = el("div", "widget__stats");
    const stepsStat = stat(stats, "steps");
    const timeStat = stat(stats, "time");
    const oreStat = stat(stats, "ore");
    const craftStat = stat(stats, "Craft");
    const readout = el("p", "widget__readout");

    const update = (): void => {
        siteChip.textContent = siteWords[sites.indexOf(site)];
        // The live rows first, then the dim ones, as the game sorts them;
        // the game orders each group by id, the widget keeps tree order.
        const live: HTMLElement[] = [];
        const dim: HTMLElement[] = [];
        for (const [at, recipe] of CRAFT_RECIPES.entries()) {
            const row = rows[at];
            const mode = craftModeAt(recipe, site, held);
            const runs = mode !== null;
            costs[at].textContent = mode?.toUpperCase() ?? "LOCKED";
            row.hidden =
                category !== null &&
                CRAFT_ITEMS[recipe.output[0]]?.category !== category;
            row.classList.toggle("is-dim", !runs);
            row.classList.toggle("is-on", recipe === picked);
            row.setAttribute("aria-pressed", String(recipe === picked));
            (runs ? live : dim).push(row);
        }
        table.replaceChildren(head, ...live, ...dim);

        const plan = craftChain(picked.output[0], batches);
        chain.replaceChildren();
        for (const step of plan.steps) {
            const line = el("div", "widget__chain-step");
            const mode = craftModeAt(step.recipe, site, held);
            line.classList.toggle("is-dim", mode === null);
            const [item, count] = step.recipe.output;
            line.appendChild(
                el(
                    "span",
                    "widget__chain-make",
                    `${step.batches * count} ${craftItemName(item)}`
                )
            );
            line.appendChild(
                el(
                    "span",
                    "widget__recipe-tier",
                    mode?.toUpperCase() ?? "LOCKED"
                )
            );
            line.appendChild(
                el(
                    "span",
                    undefined,
                    craftSecsText(step.recipe.secs * step.batches)
                )
            );
            chain.appendChild(line);
        }

        const topRuns = craftModeAt(picked, site, held) !== null;
        const blocked = plan.steps.filter(
            (step) => craftModeAt(step.recipe, site, held) === null
        );
        stepsStat.textContent = `${plan.steps.length}`;
        timeStat.textContent = craftSecsText(plan.secs);
        oreStat.textContent = plan.raw
            .map(([item, n]) => `${n} ${craftItemName(item)}`)
            .join(", ");
        const enabled = topRuns && blocked.length === 0;
        craftStat.textContent = enabled ? "enabled" : "disabled";

        readout.classList.remove("is-warn", "is-fault");
        const name = craftItemName(picked.output[0]);
        if (!topRuns) {
            readout.classList.add("is-warn");
            readout.textContent =
                site === "ship"
                    ? `A research node opens ${name}. Undocked, without the ` +
                      "node, its row is dim and its Craft is disabled."
                    : `${name} requires a research node. This station does not ` +
                      "hold it, so the row is dim " +
                      "and Craft is disabled.";
            return;
        }
        if (blocked.length) {
            readout.classList.add("is-warn");
            const names = [
                ...new Set(
                    blocked.map((step) => craftItemName(step.recipe.output[0]))
                ),
            ].join(", ");
            readout.textContent =
                `With only ore aboard, ${name} needs ${names} first, and ` +
                (site === "ship"
                    ? "undocked no station crafts it. "
                    : "this station has not researched it. ") +
                "Carry it, buy it, or research its node.";
            return;
        }
        readout.textContent =
            `One Craft queues ${plan.steps.length} steps, inputs first, and ` +
            `runs them one at a time in ${craftSecsText(plan.secs)} of game ` +
            "time. Craft takes the inputs when you queue it.";
    };

    host.appendChild(siteKeys.row);
    host.appendChild(researchKeys.row);
    host.appendChild(filterKeys.row);
    host.appendChild(siteChip);
    host.appendChild(table);
    host.appendChild(controls);
    host.appendChild(chain);
    host.appendChild(stats);
    host.appendChild(readout);
    update();
}

// ---- v0.19.0: craft-chain -------------------------------------------------

// From rock to a section, as the game plans it. The section recipes and the
// research tree are the generated base content: assets/base/recipes/base.nova
// (each `recipe` whose output is a `section`), the section names of
// assets/base/sections/base.nova and the `research` nodes of
// assets/base/research/base.nova. tests/widgets.test.ts reads the files and
// checks every field. A section takes no time to assemble: the recipe has no
// duration, and the Hull pane's Catalogue fits it at a Refit
// (crates/nova_gameplay/src/research.rs:1338-1350 `SectionFitting`, the
// player's held research).

/** One base section recipe: the parts one assembly takes. */
export interface SectionRecipe {
    id: string;
    section: string;
    name: string;
    /** `[item, count]` in authored order. */
    parts: [string, number][];
}

/** One base research node. */
export interface ResearchNode {
    id: string;
    name: string;
    needs: string[];
    /** Parallel cost lines: `count` units of `item`, `secs` game seconds a unit. */
    cost: { item: string; count: number; secs: number }[];
    /** The recipes its `unlock_recipe` effects open. */
    opens: string[];
    repeats: boolean;
}

/** One start hull, its sections counted by id. */
export interface WorkerHull {
    id: string;
    name: string;
    sections: [string, number][];
}

export const SECTION_RECIPES: SectionRecipe[] = [
    {
        id: "base/assemble_reinforced_hull_section",
        section: "base/reinforced_hull_section",
        name: "Reinforced Hull Section",
        parts: [
            ["base/ArmorPlate", 1],
            ["base/Frame", 1],
            ["base/Panel", 2],
        ],
    },
    {
        id: "base/assemble_light_hull_section",
        section: "base/light_hull_section",
        name: "Light Hull Section",
        parts: [
            ["base/Frame", 1],
            ["base/Panel", 1],
        ],
    },
    {
        id: "base/assemble_cargo_hull_section",
        section: "base/cargo_hull_section",
        name: "Cargo Hull Section",
        parts: [
            ["base/ArmorPlate", 1],
            ["base/Frame", 1],
            ["base/Panel", 2],
        ],
    },
    {
        id: "base/assemble_tank_hull_section",
        section: "base/tank_hull_section",
        name: "Tank Hull Section",
        parts: [
            ["base/ArmorPlate", 1],
            ["base/Frame", 1],
            ["base/Panel", 2],
        ],
    },
    {
        id: "base/assemble_truss_hull_section",
        section: "base/truss_hull_section",
        name: "Truss Section",
        parts: [["base/Frame", 2]],
    },
    {
        id: "base/assemble_solar_panel_section",
        section: "base/solar_panel_section",
        name: "Solar Panel Section",
        parts: [
            ["base/Circuit", 2],
            ["base/Composite", 1],
            ["base/Frame", 1],
        ],
    },
    {
        id: "base/assemble_capital_bulkhead_section",
        section: "base/capital_bulkhead_section",
        name: "Capital Bulkhead",
        parts: [
            ["base/ArmorPlate", 2],
            ["base/Frame", 2],
            ["base/Panel", 3],
        ],
    },
    {
        id: "base/assemble_basic_thruster_section",
        section: "base/basic_thruster_section",
        name: "Basic Thruster Section",
        parts: [
            ["base/Frame", 1],
            ["base/Nozzle", 1],
            ["base/Panel", 1],
        ],
    },
    {
        id: "base/assemble_vector_thruster_section",
        section: "base/vector_thruster_section",
        name: "Vector Thruster Section",
        parts: [
            ["base/ArmorPlate", 1],
            ["base/Frame", 2],
            ["base/Nozzle", 4],
            ["base/Panel", 2],
        ],
    },
    {
        id: "base/assemble_capital_thruster_section",
        section: "base/capital_thruster_section",
        name: "Capital Thruster Section",
        parts: [
            ["base/Composite", 2],
            ["base/Frame", 6],
            ["base/Nozzle", 10],
            ["base/Panel", 4],
        ],
    },
    {
        id: "base/assemble_basic_controller_section",
        section: "base/basic_controller_section",
        name: "Basic Controller Section",
        parts: [
            ["base/Circuit", 2],
            ["base/Panel", 1],
        ],
    },
    {
        id: "base/assemble_armoured_controller_section",
        section: "base/armoured_controller_section",
        name: "Armoured Controller Section",
        parts: [
            ["base/ArmorPlate", 1],
            ["base/Circuit", 2],
            ["base/Panel", 1],
        ],
    },
    {
        id: "base/assemble_pdc_kinetic_turret_section",
        section: "base/pdc_kinetic_turret_section",
        name: "PDC Turret (Kinetic)",
        parts: [
            ["base/Frame", 1],
            ["base/Mechanism", 2],
            ["base/Panel", 1],
        ],
    },
    {
        id: "base/assemble_pdc_pierce_turret_section",
        section: "base/pdc_pierce_turret_section",
        name: "PDC Turret (Pierce)",
        parts: [
            ["base/ArmorPlate", 1],
            ["base/Frame", 1],
            ["base/Mechanism", 2],
            ["base/Panel", 1],
        ],
    },
    {
        id: "base/assemble_pdc_twin_kinetic_turret_section",
        section: "base/pdc_twin_kinetic_turret_section",
        name: "Twin PDC Turret (Kinetic)",
        parts: [
            ["base/Frame", 1],
            ["base/Mechanism", 3],
            ["base/Panel", 1],
        ],
    },
    {
        id: "base/assemble_pdc_twin_pierce_turret_section",
        section: "base/pdc_twin_pierce_turret_section",
        name: "Twin PDC Turret (Pierce)",
        parts: [
            ["base/ArmorPlate", 1],
            ["base/Frame", 1],
            ["base/Mechanism", 3],
            ["base/Panel", 1],
        ],
    },
    {
        id: "base/assemble_torpedo_section",
        section: "base/torpedo_section",
        name: "Torpedo Bay (Serpent)",
        parts: [
            ["base/Circuit", 1],
            ["base/Frame", 2],
            ["base/Mechanism", 1],
            ["base/Panel", 2],
        ],
    },
    {
        id: "base/assemble_lance_torpedo_section",
        section: "base/lance_torpedo_section",
        name: "Torpedo Bay (Lance)",
        parts: [
            ["base/Circuit", 1],
            ["base/Frame", 2],
            ["base/Mechanism", 1],
            ["base/Panel", 2],
        ],
    },
    {
        id: "base/assemble_dart_torpedo_section",
        section: "base/dart_torpedo_section",
        name: "Torpedo Bay (Dart)",
        parts: [
            ["base/ArmorPlate", 1],
            ["base/Circuit", 1],
            ["base/Frame", 2],
            ["base/Mechanism", 1],
            ["base/Panel", 2],
        ],
    },
    {
        id: "base/assemble_railgun_lance_section",
        section: "base/railgun_lance_section",
        name: "Railgun Lance",
        parts: [
            ["base/Capacitor", 3],
            ["base/Composite", 1],
            ["base/Frame", 2],
            ["base/Panel", 2],
        ],
    },
    {
        id: "base/assemble_heavy_railgun_section",
        section: "base/heavy_railgun_section",
        name: "Heavy Lance",
        parts: [
            ["base/Capacitor", 3],
            ["base/Composite", 2],
            ["base/Frame", 2],
            ["base/Panel", 2],
        ],
    },
    {
        id: "base/assemble_docking_port_section",
        section: "base/docking_port_section",
        name: "Docking Port Section",
        parts: [
            ["base/Frame", 1],
            ["base/Mechanism", 2],
            ["base/Panel", 1],
        ],
    },
    {
        id: "base/assemble_wide_docking_port_section",
        section: "base/wide_docking_port_section",
        name: "Wide-Gate Docking Port Section",
        parts: [
            ["base/ArmorPlate", 1],
            ["base/Frame", 1],
            ["base/Mechanism", 2],
            ["base/Panel", 1],
        ],
    },
    {
        id: "base/assemble_cargo_intake_section",
        section: "base/cargo_intake_section",
        name: "Cargo Intake Section",
        parts: [
            ["base/Frame", 1],
            ["base/Mechanism", 2],
            ["base/Panel", 2],
        ],
    },
    {
        id: "base/assemble_wide_intake_section",
        section: "base/wide_intake_section",
        name: "Wide Intake Section",
        parts: [
            ["base/ArmorPlate", 1],
            ["base/Frame", 1],
            ["base/Mechanism", 2],
            ["base/Panel", 2],
        ],
    },
    {
        id: "base/assemble_mining_beam_section",
        section: "base/mining_beam_section",
        name: "Mining Beam Section",
        parts: [
            ["base/Capacitor", 1],
            ["base/Mechanism", 1],
            ["base/Panel", 1],
        ],
    },
    {
        id: "base/assemble_long_mining_beam_section",
        section: "base/long_mining_beam_section",
        name: "Long Mining Beam Section",
        parts: [
            ["base/ArmorPlate", 1],
            ["base/Capacitor", 1],
            ["base/Mechanism", 1],
            ["base/Panel", 1],
        ],
    },
];
export const RESEARCH_NODES: ResearchNode[] = [
    {
        id: "base/t1_core",
        name: "Core engineering",
        needs: [],
        cost: [],
        opens: [
            "base/assemble_light_hull_section",
            "base/assemble_basic_thruster_section",
            "base/assemble_basic_controller_section",
            "base/assemble_docking_port_section",
            "base/assemble_cargo_intake_section",
        ],
        repeats: false,
    },
    {
        id: "base/pdc_ammo",
        name: "Point Defence",
        needs: [],
        cost: [{ item: "base/ResearchPack", count: 8, secs: 20 }],
        opens: ["base/pdc_round", "base/assemble_pdc_kinetic_turret_section"],
        repeats: false,
    },
    {
        id: "base/structural_parts",
        name: "Structural parts",
        needs: [],
        cost: [{ item: "base/ResearchPack", count: 8, secs: 20 }],
        opens: ["base/frame", "base/panel"],
        repeats: false,
    },
    {
        id: "base/gear_parts",
        name: "Gear parts",
        needs: [],
        cost: [{ item: "base/ResearchPack", count: 10, secs: 20 }],
        opens: ["base/mechanism", "base/nozzle"],
        repeats: false,
    },
    {
        id: "base/electronics",
        name: "Electronics",
        needs: ["base/structural_parts", "base/gear_parts"],
        cost: [{ item: "base/ResearchPack", count: 12, secs: 20 }],
        opens: ["base/circuit", "base/capacitor"],
        repeats: false,
    },
    {
        id: "base/mining_beam",
        name: "Mining Beam",
        needs: ["base/electronics"],
        cost: [{ item: "base/ResearchPack", count: 10, secs: 25 }],
        opens: ["base/assemble_mining_beam_section"],
        repeats: false,
    },
    {
        id: "base/hull_repair",
        name: "Hull Repair",
        needs: ["base/structural_parts"],
        cost: [{ item: "base/ResearchPack", count: 10, secs: 20 }],
        opens: ["base/hull_plate", "base/repair_kit"],
        repeats: false,
    },
    {
        id: "base/twin_pdc",
        name: "Twin PDC",
        needs: ["base/pdc_ammo"],
        cost: [{ item: "base/ResearchPack", count: 10, secs: 20 }],
        opens: ["base/assemble_pdc_twin_kinetic_turret_section"],
        repeats: false,
    },
    {
        id: "base/line_speed_1",
        name: "Craft Speed I",
        needs: ["base/t1_core"],
        cost: [{ item: "base/ResearchPack", count: 20, secs: 20 }],
        opens: [],
        repeats: false,
    },
    {
        id: "base/research_speed_1",
        name: "Research Speed I",
        needs: ["base/t1_core"],
        cost: [{ item: "base/ResearchPack", count: 20, secs: 20 }],
        opens: [],
        repeats: false,
    },
    {
        id: "base/ammo_time_1",
        name: "Ammo Craft Speed I",
        needs: ["base/pdc_ammo"],
        cost: [{ item: "base/ResearchPack", count: 15, secs: 20 }],
        opens: [],
        repeats: false,
    },
    {
        id: "base/truss_frames",
        name: "Truss frames",
        needs: ["base/structural_parts"],
        cost: [{ item: "base/ResearchPack", count: 20, secs: 20 }],
        opens: ["base/assemble_truss_hull_section"],
        repeats: false,
    },
    {
        id: "base/steel_smelting",
        name: "Steel",
        needs: [],
        cost: [{ item: "base/ResearchPack", count: 15, secs: 25 }],
        opens: ["base/steel"],
        repeats: false,
    },
    {
        id: "base/t2_metallurgy",
        name: "Advanced metallurgy",
        needs: ["base/steel_smelting", "base/electronics"],
        cost: [{ item: "base/ResearchPack", count: 40, secs: 30 }],
        opens: ["base/advanced_research_pack"],
        repeats: false,
    },
    {
        id: "base/armor_plating",
        name: "Armor plate",
        needs: ["base/t2_metallurgy"],
        cost: [{ item: "base/ResearchPack", count: 15, secs: 25 }],
        opens: ["base/armor_plate"],
        repeats: false,
    },
    {
        id: "base/pierce_pdc",
        name: "Pierce PDC",
        needs: ["base/t2_metallurgy", "base/pdc_ammo"],
        cost: [
            { item: "base/ResearchPack", count: 20, secs: 30 },
            { item: "base/AdvancedResearchPack", count: 10, secs: 30 },
        ],
        opens: ["base/assemble_pdc_pierce_turret_section"],
        repeats: false,
    },
    {
        id: "base/twin_pierce_pdc",
        name: "Twin Pierce PDC",
        needs: ["base/pierce_pdc", "base/twin_pdc"],
        cost: [
            { item: "base/ResearchPack", count: 16, secs: 30 },
            { item: "base/AdvancedResearchPack", count: 8, secs: 30 },
        ],
        opens: ["base/assemble_pdc_twin_pierce_turret_section"],
        repeats: false,
    },
    {
        id: "base/vector_thrust",
        name: "Vector thrust",
        needs: ["base/t2_metallurgy"],
        cost: [
            { item: "base/ResearchPack", count: 20, secs: 30 },
            { item: "base/AdvancedResearchPack", count: 10, secs: 30 },
        ],
        opens: ["base/assemble_vector_thruster_section"],
        repeats: false,
    },
    {
        id: "base/torpedo_bays",
        name: "Torpedo bays",
        needs: ["base/t2_metallurgy"],
        cost: [
            { item: "base/ResearchPack", count: 20, secs: 35 },
            { item: "base/AdvancedResearchPack", count: 20, secs: 35 },
        ],
        opens: [
            "base/assemble_torpedo_section",
            "base/assemble_lance_torpedo_section",
            "base/torpedo",
        ],
        repeats: false,
    },
    {
        id: "base/carbon_fibre_making",
        name: "Carbon fibre",
        needs: ["base/t2_metallurgy"],
        cost: [
            { item: "base/ResearchPack", count: 15, secs: 30 },
            { item: "base/AdvancedResearchPack", count: 15, secs: 30 },
        ],
        opens: ["base/carbon_fibre"],
        repeats: false,
    },
    {
        id: "base/composite_making",
        name: "Composite",
        needs: ["base/carbon_fibre_making"],
        cost: [
            { item: "base/ResearchPack", count: 20, secs: 30 },
            { item: "base/AdvancedResearchPack", count: 20, secs: 30 },
        ],
        opens: ["base/composite"],
        repeats: false,
    },
    {
        id: "base/armored_hulls",
        name: "Armored hulls",
        needs: ["base/armor_plating"],
        cost: [
            { item: "base/ResearchPack", count: 20, secs: 30 },
            { item: "base/AdvancedResearchPack", count: 20, secs: 30 },
        ],
        opens: [
            "base/assemble_reinforced_hull_section",
            "base/assemble_armoured_controller_section",
        ],
        repeats: false,
    },
    {
        id: "base/freight_hulls",
        name: "Freight hulls",
        needs: ["base/t2_metallurgy"],
        cost: [
            { item: "base/ResearchPack", count: 20, secs: 30 },
            { item: "base/AdvancedResearchPack", count: 20, secs: 30 },
        ],
        opens: [
            "base/assemble_cargo_hull_section",
            "base/assemble_tank_hull_section",
            "base/assemble_wide_docking_port_section",
        ],
        repeats: false,
    },
    {
        id: "base/deep_mining",
        name: "Deep mining",
        needs: ["base/t2_metallurgy", "base/mining_beam"],
        cost: [
            { item: "base/ResearchPack", count: 15, secs: 30 },
            { item: "base/AdvancedResearchPack", count: 15, secs: 30 },
        ],
        opens: [
            "base/assemble_wide_intake_section",
            "base/assemble_long_mining_beam_section",
        ],
        repeats: false,
    },
    {
        id: "base/line_speed_2",
        name: "Craft Speed II",
        needs: ["base/t2_metallurgy", "base/line_speed_1"],
        cost: [
            { item: "base/ResearchPack", count: 30, secs: 30 },
            { item: "base/AdvancedResearchPack", count: 30, secs: 30 },
        ],
        opens: [],
        repeats: false,
    },
    {
        id: "base/research_speed_2",
        name: "Research Speed II",
        needs: ["base/t2_metallurgy", "base/research_speed_1"],
        cost: [{ item: "base/AdvancedResearchPack", count: 25, secs: 30 }],
        opens: [],
        repeats: false,
    },
    {
        id: "base/refit_cost_1",
        name: "Salvage Recovery I",
        needs: ["base/t2_metallurgy"],
        cost: [{ item: "base/AdvancedResearchPack", count: 25, secs: 30 }],
        opens: [],
        repeats: false,
    },
    {
        id: "base/storage_1",
        name: "Storage I",
        needs: ["base/t2_metallurgy"],
        cost: [{ item: "base/AdvancedResearchPack", count: 25, secs: 30 }],
        opens: [],
        repeats: false,
    },
    {
        id: "base/t3_composites",
        name: "Expert composites",
        needs: ["base/composite_making"],
        cost: [
            { item: "base/ResearchPack", count: 40, secs: 45 },
            { item: "base/AdvancedResearchPack", count: 40, secs: 45 },
        ],
        opens: ["base/expert_research_pack"],
        repeats: false,
    },
    {
        id: "base/railgun",
        name: "Railgun",
        needs: ["base/t3_composites", "base/pierce_pdc"],
        cost: [
            { item: "base/AdvancedResearchPack", count: 20, secs: 45 },
            { item: "base/ExpertResearchPack", count: 20, secs: 45 },
        ],
        opens: ["base/rail_slug", "base/assemble_railgun_lance_section"],
        repeats: false,
    },
    {
        id: "base/capital_thrust",
        name: "Capital thrust",
        needs: ["base/t3_composites", "base/vector_thrust"],
        cost: [
            { item: "base/AdvancedResearchPack", count: 20, secs: 45 },
            { item: "base/ExpertResearchPack", count: 20, secs: 45 },
        ],
        opens: ["base/assemble_capital_thruster_section"],
        repeats: false,
    },
    {
        id: "base/capital_hulls",
        name: "Capital hulls",
        needs: ["base/capital_thrust"],
        cost: [
            { item: "base/AdvancedResearchPack", count: 25, secs: 48 },
            { item: "base/ExpertResearchPack", count: 25, secs: 48 },
        ],
        opens: ["base/assemble_capital_bulkhead_section"],
        repeats: false,
    },
    {
        id: "base/solar_panels",
        name: "Solar panels",
        needs: ["base/t3_composites"],
        cost: [
            { item: "base/AdvancedResearchPack", count: 15, secs: 45 },
            { item: "base/ExpertResearchPack", count: 15, secs: 45 },
        ],
        opens: ["base/assemble_solar_panel_section"],
        repeats: false,
    },
    {
        id: "base/ammo_time_2",
        name: "Ammo Craft Speed II",
        needs: ["base/t3_composites", "base/ammo_time_1"],
        cost: [{ item: "base/ExpertResearchPack", count: 25, secs: 45 }],
        opens: [],
        repeats: false,
    },
    {
        id: "base/line_speed_3",
        name: "Craft Speed III+",
        needs: ["base/t3_composites", "base/line_speed_2"],
        cost: [
            { item: "base/ResearchPack", count: 30, secs: 60 },
            { item: "base/AdvancedResearchPack", count: 30, secs: 60 },
            { item: "base/ExpertResearchPack", count: 30, secs: 60 },
        ],
        opens: [],
        repeats: true,
    },
    {
        id: "base/refit_cost_2",
        name: "Salvage Recovery II",
        needs: ["base/t3_composites", "base/refit_cost_1"],
        cost: [{ item: "base/ExpertResearchPack", count: 30, secs: 45 }],
        opens: [],
        repeats: false,
    },
    {
        id: "base/research_speed_3",
        name: "Research Speed III+",
        needs: ["base/t3_composites", "base/research_speed_2"],
        cost: [{ item: "base/ExpertResearchPack", count: 30, secs: 60 }],
        opens: [],
        repeats: true,
    },
    {
        id: "base/salvage_recovery_3",
        name: "Salvage Recovery III+",
        needs: ["base/refit_cost_2"],
        cost: [{ item: "base/ExpertResearchPack", count: 30, secs: 60 }],
        opens: [],
        repeats: true,
    },
    {
        id: "base/ammo_time_3",
        name: "Ammo Craft Speed III+",
        needs: ["base/ammo_time_2"],
        cost: [{ item: "base/ExpertResearchPack", count: 30, secs: 60 }],
        opens: [],
        repeats: true,
    },
    {
        id: "base/storage_2",
        name: "Storage II",
        needs: ["base/t3_composites", "base/storage_1"],
        cost: [{ item: "base/ExpertResearchPack", count: 25, secs: 45 }],
        opens: [],
        repeats: false,
    },
    {
        id: "base/storage_3",
        name: "Storage III+",
        needs: ["base/storage_2"],
        cost: [{ item: "base/ExpertResearchPack", count: 30, secs: 60 }],
        opens: [],
        repeats: true,
    },
    {
        id: "base/torpedo_bays_2",
        name: "Torpedo Bays II",
        needs: ["base/torpedo_bays", "base/t3_composites"],
        cost: [{ item: "base/ExpertResearchPack", count: 25, secs: 48 }],
        opens: ["base/assemble_dart_torpedo_section"],
        repeats: false,
    },
    {
        id: "base/rail_focus",
        name: "Rail focus",
        needs: ["base/railgun"],
        cost: [{ item: "base/ExpertResearchPack", count: 15, secs: 40 }],
        opens: [],
        repeats: false,
    },
    {
        id: "base/rail_battery",
        name: "Rail battery",
        needs: ["base/railgun"],
        cost: [{ item: "base/ExpertResearchPack", count: 20, secs: 45 }],
        opens: [],
        repeats: false,
    },
    {
        id: "base/heavy_railgun",
        name: "Heavy railgun",
        needs: ["base/railgun"],
        cost: [
            { item: "base/AdvancedResearchPack", count: 30, secs: 60 },
            { item: "base/ExpertResearchPack", count: 30, secs: 60 },
        ],
        opens: ["base/assemble_heavy_railgun_section"],
        repeats: false,
    },
];
export const PART_TARGET_CR: Record<string, number> = {
    "base/ArmorPlate": 86,
    "base/Capacitor": 44,
    "base/Circuit": 48,
    "base/Composite": 154,
    "base/Frame": 56,
    "base/Mechanism": 70,
    "base/Nozzle": 46,
    "base/Panel": 44,
};
export const START_HULLS: WorkerHull[] = [
    {
        id: "base/mining_tug",
        name: "Mining Tug",
        sections: [
            ["base/light_hull_section", 21],
            ["base/basic_controller_section", 1],
            ["base/mining_beam_section", 1],
            ["base/cargo_intake_section", 1],
            ["base/basic_thruster_section", 3],
            ["base/docking_port_section", 1],
        ],
    },
    {
        id: "base/salvage_hauler",
        name: "Salvage Hauler",
        sections: [
            ["base/light_hull_section", 54],
            ["base/basic_controller_section", 2],
            ["base/mining_beam_section", 1],
            ["base/cargo_intake_section", 1],
            ["base/pdc_kinetic_turret_section", 1],
            ["base/basic_thruster_section", 5],
            ["base/docking_port_section", 1],
        ],
    },
    {
        id: "base/light_freighter",
        name: "Light Freighter",
        sections: [
            ["base/light_hull_section", 37],
            ["base/basic_controller_section", 2],
            ["base/docking_port_section", 1],
            ["base/cargo_intake_section", 1],
            ["base/basic_thruster_section", 5],
        ],
    },
    {
        id: "base/interceptor",
        name: "Interceptor",
        sections: [
            ["base/light_hull_section", 28],
            ["base/basic_controller_section", 1],
            ["base/pdc_kinetic_turret_section", 2],
            ["base/cargo_intake_section", 1],
            ["base/basic_thruster_section", 5],
            ["base/docking_port_section", 1],
        ],
    },
    {
        id: "base/raider",
        name: "Raider",
        sections: [
            ["base/light_hull_section", 29],
            ["base/basic_controller_section", 1],
            ["base/pdc_kinetic_turret_section", 2],
            ["base/cargo_intake_section", 1],
            ["base/basic_thruster_section", 4],
            ["base/docking_port_section", 1],
        ],
    },
    {
        id: "base/patrol_picket",
        name: "Patrol Picket",
        sections: [
            ["base/light_hull_section", 23],
            ["base/basic_controller_section", 1],
            ["base/pdc_kinetic_turret_section", 2],
            ["base/torpedo_section", 1],
            ["base/cargo_intake_section", 1],
            ["base/basic_thruster_section", 3],
            ["base/docking_port_section", 2],
        ],
    },
];

function researchNode(id: string): ResearchNode {
    const node = RESEARCH_NODES.find((n) => n.id === id);
    if (!node) throw new Error(`no research node ${id}`);
    return node;
}

/** The node that opens `recipe`, or null when no node does. */
export function recipeOpener(recipe: string): ResearchNode | null {
    return RESEARCH_NODES.find((node) => node.opens.includes(recipe)) ?? null;
}

/**
 * Nodes every player holds from the start: no needs and no cost
 * (research.rs:403-408 `starting_nodes`).
 */
function isStartingNode(node: ResearchNode): boolean {
    return node.needs.length === 0 && node.cost.length === 0;
}

/**
 * Game seconds one level-0 node takes: its cost lines run side by side, so
 * the longest line (research.rs:930-960, the `fold(0.0, f64::max)` over the
 * lines).
 */
export function researchSecs(node: ResearchNode): number {
    return node.cost.reduce(
        (most, line) => Math.max(most, line.count * line.secs),
        0
    );
}

/**
 * The queue one Craft plans for `asks` from an empty hold with no market, as
 * crates/nova_gameplay/src/crafting.rs plans it: each ask sources its inputs
 * in authored order, depth first, a sub-craft for each input a recipe makes
 * (`CraftPlanner::source`, whole batches per input), and a step lands after
 * the steps that feed it. Then one step per recipe in the order the recipes
 * were first sourced, each after every step that feeds it (`merge_steps`).
 * The base recipes feed each other in no loop, so the planner's loop guard
 * never fires here.
 */
export function craftQueue(asks: [CraftRecipe, number][]): CraftChain {
    const sourced: {
        recipe: CraftRecipe;
        batches: number;
        parent: number | null;
    }[] = [];
    const raw = new Map<string, number>();
    const step = (recipe: CraftRecipe, batches: number): number => {
        const children: number[] = [];
        for (const [item, each] of recipe.inputs) {
            const need = each * batches;
            const maker = craftMaker(item);
            if (maker)
                children.push(step(maker, Math.ceil(need / maker.output[1])));
            else raw.set(item, (raw.get(item) ?? 0) + need);
        }
        sourced.push({ recipe, batches, parent: null });
        const index = sourced.length - 1;
        for (const child of children) sourced[child].parent = index;
        return index;
    };
    for (const [recipe, batches] of asks) step(recipe, batches);
    const groups: CraftRecipe[] = [];
    const group = sourced.map((s) => {
        if (!groups.includes(s.recipe)) groups.push(s.recipe);
        return groups.indexOf(s.recipe);
    });
    const batches = groups.map(() => 0);
    const feeds = groups.map(() => new Set<number>());
    for (const [at, s] of sourced.entries()) {
        batches[group[at]] += s.batches;
        if (s.parent !== null) feeds[group[at]].add(group[s.parent]);
    }
    const order: number[] = [];
    while (order.length < groups.length) {
        const next = groups.findIndex(
            (_, candidate) =>
                !order.includes(candidate) &&
                feeds.every(
                    (into, feeder) =>
                        order.includes(feeder) || !into.has(candidate)
                )
        );
        order.push(next);
    }
    const steps = order.map((g) => ({
        recipe: groups[g],
        batches: batches[g],
    }));
    const items = Object.keys(CRAFT_ITEMS);
    return {
        steps,
        raw: [...raw.entries()].sort(
            (a, b) => items.indexOf(a[0]) - items.indexOf(b[0])
        ),
        secs: steps.reduce((sum, s) => sum + s.recipe.secs * s.batches, 0),
    };
}

/** Everything one section takes from rock, at base times. */
export interface SectionPlan {
    /** The parts plan: one ask per part, in id order (`plan_recipe_requirements`). */
    parts: CraftChain;
    /** Research to hold first, prerequisites before the nodes that need them. */
    research: ResearchNode[];
    /** Packs those nodes spend, `[item, count]`. */
    packs: [string, number][];
    /** Game seconds those nodes take, one after another. */
    researchSecs: number;
    /** The plan that crafts those packs from rock. */
    packCraft: CraftChain;
}

/**
 * The research one section needs before you craft every step on board and
 * fit it: the node that opens the section recipe, the node of each gated
 * step, the nodes that open the packs those nodes spend and the steps that
 * craft the packs, each with every node it needs, less the starting nodes.
 */
export function sectionPlan(section: SectionRecipe): SectionPlan {
    const asks = [...section.parts]
        .sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0))
        .map(([item, count]): [CraftRecipe, number] => {
            const maker = craftMaker(item);
            if (!maker) throw new Error(`sectionPlan: no recipe makes ${item}`);
            return [maker, Math.ceil(count / maker.output[1])];
        });
    const parts = craftQueue(asks);
    const held = new Set<string>();
    const hold = (id: string): void => {
        if (held.has(id)) return;
        const node = researchNode(id);
        if (isStartingNode(node)) return;
        held.add(id);
        for (const need of node.needs) hold(need);
    };
    const openWith = (recipes: string[]): void => {
        for (const recipe of recipes) {
            const opener = recipeOpener(recipe);
            if (opener) hold(opener.id);
        }
    };
    openWith([section.id, ...parts.steps.map((s) => s.recipe.id)]);
    let packs: [string, number][];
    let packCraft: CraftChain;
    for (;;) {
        const before = held.size;
        const counts = new Map<string, number>();
        for (const id of held)
            for (const line of researchNode(id).cost)
                counts.set(
                    line.item,
                    (counts.get(line.item) ?? 0) + line.count
                );
        packs = [...counts.entries()];
        packCraft = craftQueue(
            packs.map(([item, count]): [CraftRecipe, number] => {
                const maker = craftMaker(item);
                if (!maker)
                    throw new Error(`sectionPlan: no recipe makes ${item}`);
                return [maker, Math.ceil(count / maker.output[1])];
            })
        );
        openWith(packCraft.steps.map((s) => s.recipe.id));
        if (held.size === before) break;
    }
    // Prerequisites first; ties in file order.
    const research: ResearchNode[] = [];
    const place = (node: ResearchNode): void => {
        if (research.includes(node) || !held.has(node.id)) return;
        for (const need of node.needs) place(researchNode(need));
        research.push(node);
    };
    for (const node of RESEARCH_NODES) place(node);
    return {
        parts,
        research,
        packs,
        researchSecs: research.reduce(
            (sum, node) => sum + researchSecs(node),
            0
        ),
        packCraft,
    };
}

function rawText(raw: [string, number][]): string {
    return raw.map(([item, n]) => `${n} ${craftItemName(item)}`).join(", ");
}

// The v0.19.0 widgets draw as the game's own panes: the Phosphor theme's
// colors (crates/nova_ui/src/theme/base.rs `phosphor_theme`), amber block
// heads, `have/need x Item` recipe lines and the `12 s --->` arrow of the
// Inventory pane's Craft detail (crates/nova_interface/src/craft.rs), and
// the Credits, Production and Ships blocks of the Stations pane
// (crates/nova_interface/src/stations/detail.rs).

/** A small item mark per item category, as the panes draw one per kind. */
function itemMark(item: string): SVGSVGElement {
    const category =
        item === "section"
            ? "Section"
            : (CRAFT_ITEMS[item]?.category ?? "Parts");
    const svg = svgEl("svg", {
        class: `gp-icon gp-icon--${category.toLowerCase()}`,
        viewBox: "0 0 12 12",
        "aria-hidden": "true",
    });
    const shapes: Record<string, string> = {
        Raw: "M2 9 L4 5 L6 6 L7 3 L10 6 L10 9 Z",
        Material: "M1 9 L3 5 L9 5 L11 9 Z",
        Parts: "M5 1 H7 V3 L9 4 L10 3 L11 5 L9 6 V7 L11 8 L10 10 L8 9 L7 9 V11 H5 V9 L3 8 L2 10 L1 8 L3 7 V5 L1 4 L2 2 L4 4 L5 3 Z",
        Repair: "M2 10 L7 5 M6 2 A3 3 0 1 0 10 6",
        Ammo: "M2 2 V10 M6 2 V10 M10 2 V10",
        Medical: "M5 1 H7 V5 H11 V7 H7 V11 H5 V7 H1 V5 H5 Z",
        Research: "M4 1 H8 M5 1 V5 L2 10 H10 L7 5 V1",
        Section: "M1 3 L6 1 L11 3 V9 L6 11 L1 9 Z",
    };
    const stroked =
        category === "Repair" || category === "Ammo" || category === "Research";
    svg.appendChild(
        svgEl("path", {
            d: shapes[category] ?? shapes.Section,
            fill: stroked ? "none" : "currentColor",
            stroke: stroked ? "currentColor" : "none",
            "stroke-width": "1.6",
        })
    );
    return svg;
}

/** A provenance chip: AUTHORED, CALCULATED or LIVE. */
function sourceChip(kind: "AUTHORED" | "CALCULATED" | "LIVE"): HTMLElement {
    return el("span", `gp-src gp-src--${kind.toLowerCase()}`, kind);
}

/** An amber block head with an optional right-hand slot. */
function blockHead(
    title: string,
    ...right: (HTMLElement | string)[]
): HTMLElement {
    const head = el("div", "gp-head");
    head.appendChild(el("span", "gp-head__title", title));
    const slot = el("span", "gp-head__right");
    for (const part of right)
        slot.appendChild(
            typeof part === "string" ? el("span", undefined, part) : part
        );
    head.appendChild(slot);
    return head;
}

/** `n x Item` with the item's mark; `have` turns it into `have/n x Item`. */
function itemLine(item: string, n: number, have?: number): HTMLElement {
    const line = el("span", "gp-item");
    line.appendChild(itemMark(item));
    const short = have !== undefined && have < n;
    const count = el(
        "span",
        short ? "gp-item__count is-short" : "gp-item__count",
        have === undefined ? `${n}` : `${have}/${n}`
    );
    line.appendChild(count);
    line.appendChild(el("span", "gp-item__x", " × "));
    line.appendChild(
        el(
            "span",
            short ? "gp-item__name is-short" : "gp-item__name",
            craftItemName(item)
        )
    );
    return line;
}

/** The craft arrow: a time over a line that fills as the step runs. */
function craftArrow(label: string): { root: HTMLElement; fill: HTMLElement } {
    const root = el("span", "gp-arrow");
    const track = el("span", "gp-arrow__track");
    const fill = el("span", "gp-arrow__fill");
    track.appendChild(fill);
    root.appendChild(track);
    root.appendChild(el("span", "gp-arrow__time", label));
    root.appendChild(el("span", "gp-arrow__head"));
    return { root, fill };
}

/** One key/value line of a detail: `Total time   44 s`. */
function detailLine(
    parent: HTMLElement,
    label: string,
    chip?: HTMLElement
): HTMLElement {
    const line = el("div", "gp-kv");
    const key = el("span", "gp-kv__key", label);
    if (chip) key.appendChild(chip);
    line.appendChild(key);
    const value = el("span", "gp-kv__value");
    line.appendChild(value);
    parent.appendChild(line);
    return value;
}

function initCraftChain(host: HTMLElement): void {
    header(
        host,
        "Craft a section from rock",
        "Pick a section from the list, as you pick it in the Hull pane's " +
            "Catalogue. Its RECIPE, the RESEARCH it needs and the CRAFTING " +
            "PLAN from ore are the game's own: AUTHORED values come from the " +
            "content files, CALCULATED totals are summed here at base times. " +
            "Craft runs the plan; Step jumps to the next step."
    );
    const pane = el("div", "gp gp--craft");
    const list = el("div", "gp-list");
    list.setAttribute("role", "listbox");
    list.setAttribute("aria-label", "Sections");
    list.appendChild(blockHead("SECTIONS"));
    const detail = el("div", "gp-detail");
    pane.appendChild(list);
    pane.appendChild(detail);

    let picked =
        SECTION_RECIPES.find(
            (s) => s.id === "base/assemble_pdc_kinetic_turret_section"
        ) ?? SECTION_RECIPES[0];
    const rowsBySection = new Map<SectionRecipe, HTMLButtonElement>();
    for (const section of SECTION_RECIPES) {
        const row = el("button", "gp-row");
        row.type = "button";
        row.setAttribute("role", "option");
        row.appendChild(itemMark("section"));
        row.appendChild(el("span", undefined, section.name));
        const opener = recipeOpener(section.id);
        if (opener) row.appendChild(el("span", "gp-row__gate", opener.name));
        row.addEventListener("click", () => {
            picked = section;
            update();
        });
        row.addEventListener("keydown", (event) => {
            const at = SECTION_RECIPES.indexOf(section);
            const to =
                event.key === "ArrowDown"
                    ? at + 1
                    : event.key === "ArrowUp"
                      ? at - 1
                      : -1;
            if (to < 0 || to >= SECTION_RECIPES.length) return;
            event.preventDefault();
            picked = SECTION_RECIPES[to];
            update();
            rowsBySection.get(picked)?.focus();
        });
        rowsBySection.set(section, row);
        list.appendChild(row);
    }

    const title = el("div", "gp-title");
    const sub = el("p", "gp-sub");
    const recipe = el("div", "gp-recipe");
    const research = el("div", "gp-research");
    const researchNote = el("p", "gp-note");
    const totals = el("div", "gp-kvs");
    const timeValue = detailLine(
        totals,
        "Total time",
        sourceChip("CALCULATED")
    );
    const oreValue = detailLine(
        totals,
        "Ore from rock",
        sourceChip("CALCULATED")
    );
    const packValue = detailLine(
        totals,
        "Research packs",
        sourceChip("CALCULATED")
    );
    const studyValue = detailLine(
        totals,
        "Research time",
        sourceChip("CALCULATED")
    );
    const plan = el("ol", "gp-plan");
    plan.setAttribute("aria-label", "Crafting plan, in queue order");
    const readout = el("p", "gp-readout");
    readout.setAttribute("aria-live", "polite");

    let state = sectionPlan(picked);
    let haves: {
        item: string;
        need: number;
        count: HTMLElement;
        name: HTMLElement;
    }[] = [];
    let rows: {
        line: HTMLElement;
        fill: HTMLElement;
        from: number;
        to: number;
        made: [string, number];
    }[] = [];
    let current = -2;
    // The whole queue plays in about eight seconds, never slower than game time.
    const speed = (): number => Math.max(1, state.parts.secs / 8);
    const say = (at: number): void => {
        if (at === current) return;
        current = at;
        if (at < 0) {
            readout.textContent = `The plan holds ${state.parts.steps.length} steps. Press Craft or Step.`;
        } else if (at >= state.parts.steps.length) {
            readout.textContent =
                `Every part is aboard after ${craftSecsText(state.parts.secs)} of game time. ` +
                `Fit the ${picked.name} at a Refit from the Hull pane's Catalogue: ` +
                "the fit takes no time.";
        } else {
            const s = state.parts.steps[at];
            const [item, count] = s.recipe.output;
            readout.textContent =
                `Step ${at + 1} of ${state.parts.steps.length}: ` +
                `${s.batches * count} × ${craftItemName(item)} in ` +
                `${craftSecsText(s.recipe.secs * s.batches)}.`;
        }
    };
    const render = (t: number): void => {
        const game = t * speed();
        let at = rows.findIndex((row) => game < row.to);
        if (at < 0) at = rows.length;
        if (game <= 0) at = -1;
        const made = new Map<string, number>();
        for (const [index, row] of rows.entries()) {
            const share = Math.min(
                1,
                Math.max(0, (game - row.from) / (row.to - row.from))
            );
            row.fill.style.width = `${(share * 100).toFixed(1)}%`;
            row.line.classList.toggle("is-on", index === at);
            row.line.classList.toggle("is-done", share >= 1);
            if (share >= 1)
                made.set(
                    row.made[0],
                    (made.get(row.made[0]) ?? 0) + row.made[1]
                );
        }
        for (const have of haves) {
            const n = Math.min(have.need, made.get(have.item) ?? 0);
            have.count.textContent = `${n}/${have.need}`;
            const short = n < have.need;
            have.count.classList.toggle("is-short", short);
            have.name.classList.toggle("is-short", short);
        }
        say(at);
    };
    const transport = makeTransport(() => state.parts.secs / speed(), render);
    transport.row.classList.add("gp-transport");
    transport.row.querySelector(".widget__clock")?.setAttribute("hidden", "");
    const play = transport.row.querySelector<HTMLButtonElement>(".widget__btn");
    if (play) {
        play.classList.add("gp-btn", "gp-btn--primary");
        play.textContent = "Craft";
        play.addEventListener("click", () => (play.textContent = "Craft"));
    }
    const scrub =
        transport.row.querySelector<HTMLInputElement>(".widget__scrub");
    scrub?.setAttribute("aria-label", "Scrub the crafting plan");
    const stepButton = el("button", "widget__btn gp-btn", "Step");
    stepButton.type = "button";
    stepButton.addEventListener("click", () => {
        const next = Math.min(rows.length - 1, current + 1);
        const t = rows.length ? rows[next].to / speed() : 0;
        if (scrub)
            scrub.value = String(
                Math.round((t / (state.parts.secs / speed())) * 1000)
            );
        render(t);
    });
    transport.row.insertBefore(stepButton, scrub ?? null);

    const update = (): void => {
        state = sectionPlan(picked);
        for (const [section, row] of rowsBySection) {
            const on = section === picked;
            row.classList.toggle("is-picked", on);
            row.setAttribute("aria-selected", String(on));
            row.tabIndex = on ? 0 : -1;
        }
        title.replaceChildren(
            itemMark("section"),
            el("span", "gp-title__name", picked.name),
            el("span", "gp-title__where", "| Section"),
            el("span", "gp-title__tag", "SECTION")
        );
        const opener = recipeOpener(picked.id);
        sub.textContent = opener
            ? `Opened by ${opener.name}. Fitted at a Refit from the Hull pane's Catalogue.`
            : "Open from the start. Fitted at a Refit from the Hull pane's Catalogue.";

        recipe.replaceChildren();
        haves = [];
        const ins = el("div", "gp-step__ins");
        for (const [item, n] of picked.parts) {
            const line = itemLine(item, n, 0);
            haves.push({
                item,
                need: n,
                count: line.querySelector(".gp-item__count"),
                name: line.querySelector(".gp-item__name"),
            });
            ins.appendChild(line);
        }
        const step = el("div", "gp-step");
        step.appendChild(ins);
        step.appendChild(craftArrow("fit").root);
        const out = el("div", "gp-step__out");
        const made = el("span", "gp-item");
        made.appendChild(itemMark("section"));
        made.appendChild(el("span", "gp-item__count", "1"));
        made.appendChild(el("span", "gp-item__x", " × "));
        made.appendChild(el("span", "gp-item__name", picked.name));
        out.appendChild(made);
        step.appendChild(out);
        recipe.appendChild(step);

        research.replaceChildren();
        if (state.research.length === 0) {
            research.appendChild(
                el(
                    "p",
                    "gp-empty",
                    "No research: every step and the fit are open from the start."
                )
            );
        }
        for (const node of state.research) {
            const line = el("div", "gp-node");
            line.appendChild(itemMark("base/ResearchPack"));
            line.appendChild(el("span", "gp-node__name", node.name));
            const cost = el("span", "gp-node__cost");
            for (const c of node.cost)
                cost.appendChild(itemLine(c.item, c.count));
            line.appendChild(cost);
            line.appendChild(
                el("span", "gp-node__time", craftSecsText(researchSecs(node)))
            );
            research.appendChild(line);
        }
        researchNote.textContent =
            `The packs take ${rawText(state.packCraft.raw) || "no ore"} and ` +
            `${craftSecsText(state.packCraft.secs)} to craft from rock. The ` +
            "Industrial role starts with Mining Beam and the Bounty Hunter with " +
            "Point Defence. Docked at a station that holds a node, its steps " +
            "run there as Station steps instead.";

        plan.replaceChildren();
        rows = [];
        let from = 0;
        for (const s of state.parts.steps) {
            const line = el("li", "gp-step gp-step--plan");
            const ins = el("div", "gp-step__ins");
            for (const [input, n] of s.recipe.inputs)
                ins.appendChild(itemLine(input, n * s.batches));
            const secs = s.recipe.secs * s.batches;
            const arrow = craftArrow(craftSecsText(secs));
            const [item, count] = s.recipe.output;
            const out = el("div", "gp-step__out");
            out.appendChild(itemLine(item, s.batches * count));
            const gate = recipeOpener(s.recipe.id);
            if (gate) out.appendChild(el("span", "gp-step__gate", gate.name));
            line.appendChild(ins);
            line.appendChild(arrow.root);
            line.appendChild(out);
            plan.appendChild(line);
            const to = from + secs;
            rows.push({
                line,
                fill: arrow.fill,
                from,
                to,
                made: [item, s.batches * count],
            });
            from = to;
        }
        timeValue.textContent = craftSecsText(state.parts.secs);
        oreValue.textContent = rawText(state.parts.raw);
        packValue.textContent = state.packs.length
            ? state.packs
                  .map(([i, n]) => `${n} × ${craftItemName(i)}`)
                  .join(", ")
            : "none";
        studyValue.textContent = craftSecsText(state.researchSecs);
        current = -2;
        transport.seekEnd();
        render(0);
        if (scrub) scrub.value = "0";
        if (play) play.textContent = "Craft";
    };

    detail.appendChild(title);
    detail.appendChild(sub);
    detail.appendChild(blockHead("RECIPE", sourceChip("AUTHORED")));
    detail.appendChild(recipe);
    detail.appendChild(blockHead("RESEARCH", sourceChip("AUTHORED")));
    detail.appendChild(research);
    detail.appendChild(researchNote);
    detail.appendChild(totals);
    detail.appendChild(transport.row);
    detail.appendChild(
        blockHead(
            "CRAFTING PLAN",
            sourceChip("AUTHORED"),
            "recipes, in queue order"
        )
    );
    detail.appendChild(plan);
    detail.appendChild(readout);
    host.appendChild(pane);
    update();
}

// ---- v0.19.0: material-craft ----------------------------------------------

// The recipes a ship runs with no research, as the Inventory pane's Craft list
// runs them. One Craft takes what the hold has first and queues the recipe of
// each input it lacks ahead of it (crates/nova_gameplay/src/crafting.rs
// `plan_chain`). The inputs leave the hold at Craft, a feeding step gives its
// output to the step it feeds, and Cancel on the asked step gives back what
// its steps hold (crates/nova_ship/src/sections/craft_job.rs:1-45).

/** The materials no research node gates, in the builder's order. */
export const FREE_MATERIALS: CraftRecipe[] = CRAFT_RECIPES.filter(
    (recipe) =>
        !recipe.gated && CRAFT_ITEMS[recipe.output[0]]?.category === "Material"
);

/** One queued step: what it holds from the hold, before its feeders add to it. */
export interface MaterialStep {
    recipe: CraftRecipe;
    batches: number;
    takes: [string, number][];
}

/**
 * The steps one batch of `recipe` queues over `hold`, the asked step last, or
 * null when the hold is short of an input that no recipe makes.
 */
export function materialSteps(
    recipe: CraftRecipe,
    hold: ReadonlyMap<string, number>
): MaterialStep[] | null {
    const left = new Map(hold);
    const steps: MaterialStep[] = [];
    const plan = (at: CraftRecipe, batches: number): boolean => {
        const takes: [string, number][] = [];
        for (const [item, each] of at.inputs) {
            const need = each * batches;
            const held = Math.min(need, left.get(item) ?? 0);
            if (held > 0) {
                left.set(item, (left.get(item) ?? 0) - held);
                takes.push([item, held]);
            }
            if (held === need) continue;
            const maker = craftMaker(item);
            if (!maker) return false;
            if (!plan(maker, Math.ceil((need - held) / maker.output[1])))
                return false;
        }
        steps.push({ recipe: at, batches, takes });
        return true;
    };
    return plan(recipe, 1) ? steps : null;
}

// The ore the widget's hold starts with: a page fixture, not a game value.
const MATERIAL_CRAFT_ORE: [string, number][] = [
    ["base/IronOre", 8],
    ["base/CarbonOre", 6],
    ["base/StoneOre", 6],
    ["base/WaterIce", 3],
];
// Game seconds the queue runs per second on the page.
const MATERIAL_CRAFT_SPEED = 4;

function initMaterialCraft(host: HTMLElement): void {
    header(
        host,
        "Refine ore on board",
        "Press Craft on a recipe. It takes the ore from your hold and runs on " +
            `the ship, here at ${MATERIAL_CRAFT_SPEED} times game speed. If an ` +
            "input is missing, the ship crafts it first. Cancel gives the ore back."
    );

    interface Job {
        recipe: CraftRecipe;
        secs: number;
        held: Map<string, number>;
        /** The Craft press this step belongs to; its last step is the asked one. */
        ask: number;
        line: HTMLElement;
        fill: HTMLElement;
        time: HTMLElement;
        wait: HTMLElement;
        bar: HTMLElement;
    }

    const hold = new Map<string, number>();
    const queue: Job[] = [];
    let ran = 0;
    let asks = 0;
    let raf = 0;
    let last = 0;

    const pane = el("div", "gp");
    const refill = el("button", "gp-rowbtn", "Refill ore");
    refill.type = "button";
    pane.appendChild(blockHead("YOUR SHIP", refill));
    const cargo = el("div", "gp-cargo");
    const cargoCounts = new Map<
        string,
        { cell: HTMLElement; n: HTMLElement }
    >();
    for (const item of [
        ...MATERIAL_CRAFT_ORE.map(([ore]) => ore),
        ...FREE_MATERIALS.map((recipe) => recipe.output[0]),
    ]) {
        const cell = el("span", "gp-item gp-cargo__item");
        cell.appendChild(itemMark(item));
        cell.appendChild(el("span", undefined, craftItemName(item)));
        const n = el("span", "gp-cargo__n");
        cell.appendChild(n);
        cargo.appendChild(cell);
        cargoCounts.set(item, { cell, n });
    }
    pane.appendChild(cargo);

    pane.appendChild(blockHead("CRAFT", sourceChip("AUTHORED"), "one batch"));
    const list = el("ul", "gp-plan");
    const rows = FREE_MATERIALS.map((recipe) => {
        const line = el("li", "gp-step gp-step--plan gp-step--craft");
        const ins = el("div", "gp-step__ins");
        const needs = recipe.inputs.map(([item, need]) => {
            const input = itemLine(item, need, 0);
            ins.appendChild(input);
            return {
                item,
                need,
                count: input.querySelector<HTMLElement>(".gp-item__count"),
                name: input.querySelector<HTMLElement>(".gp-item__name"),
            };
        });
        const arrow = craftArrow(craftSecsText(recipe.secs));
        const out = el("div", "gp-step__out");
        out.appendChild(itemLine(recipe.output[0], recipe.output[1]));
        const craft = el("button", "gp-rowbtn", "Craft");
        craft.type = "button";
        craft.setAttribute(
            "aria-label",
            `Craft ${craftItemName(recipe.output[0])}`
        );
        craft.addEventListener("click", () => ask(recipe));
        line.appendChild(ins);
        line.appendChild(arrow.root);
        line.appendChild(out);
        line.appendChild(craft);
        list.appendChild(line);
        return { recipe, line, needs, fill: arrow.fill, craft };
    });
    pane.appendChild(list);

    const doneIn = el("span");
    pane.appendChild(blockHead("IN PROGRESS", doneIn));
    const jobs = el("ol", "gp-plan gp-jobs");
    jobs.setAttribute("aria-label", "Craft queue, in run order");
    jobs.tabIndex = 0;
    pane.appendChild(jobs);
    const readout = el("p", "gp-readout");
    readout.setAttribute("aria-live", "polite");
    pane.appendChild(readout);

    const add = (into: Map<string, number>, item: string, n: number): void => {
        into.set(item, (into.get(item) ?? 0) + n);
    };
    // The running step's bars and the time left, once a frame.
    const drawTime = (): void => {
        const front = queue[0];
        const share = front ? Math.min(1, ran / front.secs) : 0;
        for (const row of rows) {
            const on = front?.recipe === row.recipe;
            row.line.classList.toggle("is-on", on);
            row.fill.style.width = on ? `${(share * 100).toFixed(1)}%` : "0";
        }
        const left = queue.reduce((sum, job) => sum + job.secs, 0) - ran;
        doneIn.textContent = front
            ? `Done in ${craftSecsText(Math.ceil(left))}`
            : "";
        if (!front) return;
        front.fill.style.width = `${(share * 100).toFixed(1)}%`;
        front.time.textContent = craftSecsText(Math.ceil(front.secs - ran));
    };
    // The hold, the recipes' counts and the queue's rows, on each change.
    const draw = (): void => {
        for (const [item, { cell, n }] of cargoCounts) {
            const count = hold.get(item) ?? 0;
            n.textContent = `x${count}`;
            cell.classList.toggle("is-none", count === 0);
        }
        for (const row of rows) {
            for (const { item, need, count, name } of row.needs) {
                const have = hold.get(item) ?? 0;
                if (count) count.textContent = `${have}/${need}`;
                count?.classList.toggle("is-short", have < need);
                name?.classList.toggle("is-short", have < need);
            }
            row.craft.disabled = materialSteps(row.recipe, hold) === null;
        }
        for (const [at, job] of queue.entries()) {
            job.wait.hidden = at === 0;
            job.bar.hidden = at !== 0;
        }
        jobs.classList.toggle("is-empty", queue.length === 0);
        drawTime();
    };
    // Drop a job's row; a focused Cancel hands the focus to its recipe.
    const drop = (job: Job): void => {
        const focused = job.line.contains(document.activeElement);
        job.line.remove();
        if (focused)
            rows.find((row) => row.recipe === job.recipe)?.craft.focus({
                preventScroll: true,
            });
    };
    const finishFront = (): void => {
        const job = queue.shift();
        if (!job) return;
        const [item, n] = job.recipe.output;
        // A step still queued for the same press is the one this step feeds.
        const fed = queue.find(
            (next) =>
                next.ask === job.ask &&
                next.recipe.inputs.some(([input]) => input === item)
        );
        add(fed ? fed.held : hold, item, n);
        readout.textContent = fed
            ? `${craftItemName(item)} is done and goes into the ${craftItemName(fed.recipe.output[0])}.`
            : `${n} × ${craftItemName(item)} is in the hold.`;
        draw();
        drop(job);
    };
    const tick = (now: number): void => {
        // A page back from the background goes on from where it stopped.
        ran += Math.min(0.1, (now - last) / 1000) * MATERIAL_CRAFT_SPEED;
        last = now;
        if (queue[0] && ran >= queue[0].secs) {
            ran -= queue[0].secs;
            finishFront();
        }
        if (queue.length === 0) {
            ran = 0;
            raf = 0;
            drawTime();
            return;
        }
        drawTime();
        raf = requestAnimationFrame(tick);
    };
    const cancel = (id: number): void => {
        const gone = queue.filter((job) => job.ask === id);
        if (gone[0] === queue[0]) ran = 0;
        for (const job of gone) {
            for (const [item, n] of job.held) add(hold, item, n);
            queue.splice(queue.indexOf(job), 1);
        }
        const asked = gone[gone.length - 1];
        readout.textContent = `${craftItemName(asked.recipe.output[0])} cancelled. What it held is back in the hold.`;
        draw();
        gone.forEach(drop);
    };
    const ask = (recipe: CraftRecipe): void => {
        const steps = materialSteps(recipe, hold);
        if (!steps) return;
        const id = ++asks;
        for (const step of steps) {
            const top = step === steps[steps.length - 1];
            const name = craftItemName(step.recipe.output[0]);
            const line = el("li", "gp-job");
            const what = el("span", "gp-item");
            if (!top) what.classList.add("gp-job__feeds");
            what.appendChild(itemMark(step.recipe.output[0]));
            what.appendChild(el("span", undefined, name));
            line.appendChild(what);
            const bar = el("span", "gp-job__bar");
            const track = el("span", "gp-job__track");
            const fill = el("span", "gp-job__fill");
            const time = el("span", "gp-job__time");
            track.appendChild(fill);
            bar.appendChild(track);
            bar.appendChild(time);
            const wait = el("span", "gp-state");
            wait.appendChild(el("span", "gp-state__lamp is-waiting"));
            wait.appendChild(el("span", undefined, "Waiting"));
            line.appendChild(bar);
            line.appendChild(wait);
            if (top) {
                const stop = el("button", "gp-rowbtn", "Cancel");
                stop.type = "button";
                stop.setAttribute("aria-label", `Cancel ${name}`);
                stop.addEventListener("click", () => cancel(id));
                line.appendChild(stop);
            }
            jobs.appendChild(line);
            for (const [item, n] of step.takes) add(hold, item, -n);
            queue.push({
                recipe: step.recipe,
                secs: step.recipe.secs * step.batches,
                held: new Map(step.takes),
                ask: id,
                line,
                fill,
                time,
                wait,
                bar,
            });
        }
        const name = craftItemName(recipe.output[0]);
        const first = steps
            .slice(0, -1)
            .map((step) => craftItemName(step.recipe.output[0]))
            .join(", ");
        draw();
        if (reducedMotion()) {
            while (queue.length > 0) finishFront();
            ran = 0;
        } else if (!raf) {
            last = performance.now();
            raf = requestAnimationFrame(tick);
        }
        if (first)
            readout.textContent = `No ${first} in the hold, so the ship crafts it first, then the ${name}.`;
        else if (!reducedMotion())
            readout.textContent = `${name} is in the queue. Its inputs have left the hold.`;
    };
    refill.addEventListener("click", () => {
        for (const [item, n] of MATERIAL_CRAFT_ORE) hold.set(item, n);
        readout.textContent = "The hold has fresh ore.";
        draw();
    });
    for (const [item, n] of MATERIAL_CRAFT_ORE) hold.set(item, n);
    readout.textContent =
        "No research, no station and no fee: all five are open from the start.";
    host.appendChild(pane);
    draw();
}

// ---- v0.19.0: station-pane ------------------------------------------------

// The Stations pane of a station you own. Slot prices: crates/nova_gameplay/src/
// market.rs:149 (`slot_prices_cr`), :158-168 (`next_slot_price_cr`), paid
// from the player's balance (crates/nova_world_base/src/station_ledger.rs
// `buy_slot`). A worker's run: market.rs:185 (`fee_share_per_run`, 0.02),
// :578-586 (`job_fee_cr`, rounded), charged from the station's balance as
// each run starts (crates/nova_world_base/src/station_fleet.rs:46-60,
// `start_run`); short, the worker goes Idle at home with one notice
// (station_ledger.rs:662, `<WORKER> IDLE: <STATION> CANNOT PAY <N> CR`). A
// trader with no trip and an Idle worker pay nothing. Hull price:
// crates/nova_ship/src/sections/parked_hull.rs:52-62 (`hull_price_cr`, each
// section's recipe parts at reference ask), the ask
// crates/nova_lang/src/compile.rs:251-275 at stock = target, so
// round(target_price_cr x 1.04) with the default 0.08 spread
// (crates/nova_lang/src/ast.rs:340-349).

/** The rule's authored slot prices, in credits. */
export const SLOT_PRICES_CR: [number, number, number] = [
    10_000, 15_000, 25_000,
];
/** A run's fee as a share of the hull price. */
export const RUN_FEE_SHARE = 0.02;

/** The price of the next slot of a station that runs `slots` (at least one). */
export function nextSlotPriceCr(slots: number): number {
    const bought = slots - 1;
    if (bought < SLOT_PRICES_CR.length) return SLOT_PRICES_CR[bought];
    const [, before, last] = SLOT_PRICES_CR;
    return last + (bought - SLOT_PRICES_CR.length + 1) * (last - before);
}

/** One part's reference ask: its authored price with half the 8% spread. */
export function partAskCr(item: string): number {
    return Math.max(1, Math.round(PART_TARGET_CR[item] * 1.04));
}

/** A hull's price: each section's assembly parts at reference ask. */
export function hullPriceCr(hull: WorkerHull): number {
    return hull.sections.reduce((sum, [section, count]) => {
        const recipe = SECTION_RECIPES.find((r) => r.section === section);
        if (!recipe) return sum;
        return (
            sum +
            count *
                recipe.parts.reduce(
                    (s, [item, n]) => s + n * partAskCr(item),
                    0
                )
        );
    }, 0);
}

/** One run's fee for a hull worth `hullCr`. */
export function runFeeCr(hullCr: number): number {
    return Math.round(hullCr * RUN_FEE_SHARE);
}

type WorkerJob = "Mine" | "Patrol" | "Trade" | "Idle";

/** Whether a run of `job` pays a fee: Idle never does, a trade only with a trip. */
function jobPays(job: WorkerJob, tradeTrip: boolean): boolean {
    return job === "Mine" || job === "Patrol" || (job === "Trade" && tradeTrip);
}

/**
 * Start one round of runs: each paying worker, in order, takes its fee from
 * `balance` or goes Idle. Returns the balance after and the notices posted.
 */
export function startRuns(
    balance: number,
    workers: { name: string; fee: number; pays: boolean }[],
    station: string
): { balance: number; idle: number[]; notices: string[] } {
    const idle: number[] = [];
    const notices: string[] = [];
    for (const [at, worker] of workers.entries()) {
        if (!worker.pays) continue;
        if (balance >= worker.fee) {
            balance -= worker.fee;
        } else {
            idle.push(at);
            notices.push(
                `${worker.name} IDLE: ${station} CANNOT PAY ${worker.fee} CR`.toUpperCase()
            );
        }
    }
    return { balance, idle, notices };
}

function crText(cr: number): string {
    return `${cr.toLocaleString("en-US")} cr`;
}

/** The State column of a station ship on `job` (ships/view.rs:1036-1066). */
function runState(job: WorkerJob, tradeTrip: boolean): string {
    if (job === "Mine") return "Mining";
    if (job === "Patrol") return "Patrolling";
    if (job === "Trade") return tradeTrip ? "Selling" : "Waiting";
    return "Docked";
}

function stateChip(word: string): HTMLElement {
    const chip = el("span", "gp-state");
    const lamp = el("span", "gp-state__lamp");
    if (word === "Waiting") lamp.classList.add("is-waiting");
    if (word === "Docked" || word === "Idle") lamp.classList.add("is-idle");
    chip.appendChild(lamp);
    chip.appendChild(el("span", undefined, word));
    return chip;
}

/** One pane table: a head row and a body to fill. */
function paneTable(
    columns: { label: string; end?: boolean }[],
    label: string
): { root: HTMLTableElement; body: HTMLTableSectionElement } {
    const root = el("table", "gp-table");
    root.setAttribute("aria-label", label);
    const head = el("thead");
    const row = el("tr");
    for (const column of columns)
        row.appendChild(
            el("th", column.end ? "is-end" : undefined, column.label)
        );
    head.appendChild(row);
    const body = el("tbody");
    root.appendChild(head);
    root.appendChild(body);
    return { root, body };
}

function initStationPane(host: HTMLElement): void {
    header(
        host,
        "Your station's pane",
        "The Stations pane of a station you own. Buy slots from your ship's " +
            "balance, move credits In and Out, give each ship a Job, then " +
            "press Next runs: each ship on a paid run takes its Fee from the " +
            "station's balance as the run starts. AUTHORED: slot prices and " +
            "the 2% fee share. CALCULATED: each Fee, from the hull's section " +
            "parts at reference price. A market's LIVE prices do not move a Fee."
    );
    const pane = el("div", "gp gp--station");

    // ---- title
    const title = el("div", "gp-title");
    title.appendChild(el("span", "gp-title__name", "Owned station"));
    title.appendChild(el("span", "gp-title__tag gp-title__tag--dim", "Docked"));
    pane.appendChild(title);

    // ---- Credits
    let you = 20_000;
    let station = 600;
    const stationCr = el("b");
    const youCr = el("b");
    const balances = el("span", "gp-balances");
    balances.appendChild(el("span", "gp-muted", "Station "));
    balances.appendChild(stationCr);
    balances.appendChild(el("span", "gp-muted", "  You "));
    balances.appendChild(youCr);
    pane.appendChild(blockHead("CREDITS", balances));
    const creditRow = el("div", "gp-credits");
    const amount = el("input", "gp-amount");
    amount.type = "number";
    amount.min = "0";
    amount.step = "100";
    amount.value = "500";
    amount.setAttribute("aria-label", "Credits to move");
    const slider = el("input", "widget__slider gp-slider");
    slider.type = "range";
    slider.min = "0";
    slider.step = "10";
    slider.setAttribute("aria-label", "Credits to move");
    const maxButton = el("button", "gp-btn", "Max");
    const inButton = el("button", "gp-btn", "In");
    const outButton = el("button", "gp-btn", "Out");
    for (const b of [maxButton, inButton, outButton]) b.type = "button";
    creditRow.append(amount, slider, maxButton, inButton, outButton);
    pane.appendChild(creditRow);

    // ---- Production
    let slots = 1;
    let armed = false;
    const running = el("span", "gp-muted");
    pane.appendChild(blockHead("PRODUCTION", running, sourceChip("AUTHORED")));
    const production = paneTable(
        [{ label: "#" }, { label: "Recipe" }, { label: "State", end: true }],
        "Production slots"
    );
    pane.appendChild(production.root);

    // ---- Ships
    const jobs: WorkerJob[] = ["Mine", "Trade", "Patrol", "Idle"];
    const crew = [
        { hull: START_HULLS[0], job: "Mine" as WorkerJob, unpaid: false },
        { hull: START_HULLS[2], job: "Trade" as WorkerJob, unpaid: false },
        { hull: START_HULLS[5], job: "Patrol" as WorkerJob, unpaid: false },
    ];
    let tradeTrip = true;
    let round = 0;
    pane.appendChild(blockHead("SHIPS", sourceChip("CALCULATED"), "Fee"));
    const ships = paneTable(
        [
            { label: "Ship" },
            { label: "Job" },
            { label: "State" },
            { label: "Fee", end: true },
        ],
        "Station ships"
    );
    pane.appendChild(ships.root);
    const tripKeys = keyRow(["TRADER HAS A TRIP", "NO TRIP"], 0, (at) => {
        tradeTrip = at === 0;
        draw();
    });
    tripKeys.row.classList.add("gp-keys");
    const runButton = el("button", "gp-btn gp-btn--primary", "Next runs");
    runButton.type = "button";
    const resetButton = el("button", "gp-btn", "Reset");
    resetButton.type = "button";
    const actions = el("div", "gp-actions");
    actions.append(runButton, resetButton);
    pane.appendChild(tripKeys.row);
    pane.appendChild(actions);
    const notices = el("ul", "gp-notices");
    notices.setAttribute("aria-live", "polite");
    notices.setAttribute("aria-label", "HUD notices");
    pane.appendChild(notices);
    const readout = el("p", "gp-readout");
    readout.setAttribute("aria-live", "polite");
    pane.appendChild(readout);

    const clampAmount = (): number => {
        const top = Math.max(station, you);
        slider.max = String(top);
        const value = Math.max(
            0,
            Math.min(top, Math.round(Number(amount.value) || 0))
        );
        amount.value = String(value);
        slider.value = String(value);
        return value;
    };
    const draw = (): void => {
        stationCr.textContent = crText(station);
        youCr.textContent = crText(you);
        const value = clampAmount();
        inButton.disabled = value > you || value === 0;
        outButton.disabled = value > station || value === 0;
        stationCr.classList.toggle(
            "is-short",
            crew.some((w) => w.unpaid)
        );

        production.body.replaceChildren();
        for (let slot = 1; slot <= slots; slot++) {
            const row = el("tr");
            row.appendChild(el("td", "gp-muted", String(slot)));
            row.appendChild(el("td", "gp-muted", "Empty"));
            const state = el("td", "is-end");
            state.appendChild(stateChip("Idle"));
            row.appendChild(state);
            production.body.appendChild(row);
        }
        const price = nextSlotPriceCr(slots);
        const buy = el("tr", "gp-buy");
        buy.appendChild(el("td", undefined, "+"));
        const buyCell = el("td");
        const buyButton = el("button", "gp-rowbtn", `Buy slot ${slots + 1}`);
        buyButton.type = "button";
        buyButton.disabled = price > you;
        buyButton.setAttribute(
            "aria-label",
            armed
                ? `Buy slot ${slots + 1} is armed: confirm or cancel`
                : `Buy slot ${slots + 1} for ${crText(price)}`
        );
        buyButton.addEventListener("click", () => {
            if (armed) buySlot();
            else {
                armed = true;
                draw();
                production.body
                    .querySelector<HTMLElement>(".gp-confirm")
                    ?.focus();
            }
        });
        buyCell.appendChild(buyButton);
        buy.appendChild(buyCell);
        const priceCell = el("td", "is-end");
        priceCell.appendChild(
            el(
                "span",
                price > you ? "gp-price is-short" : "gp-price",
                crText(price)
            )
        );
        if (armed) {
            const confirm = el("button", "gp-rowbtn gp-confirm", "✓");
            confirm.type = "button";
            confirm.setAttribute(
                "aria-label",
                `Confirm: buy slot ${slots + 1}`
            );
            confirm.addEventListener("click", buySlot);
            const cancel = el("button", "gp-rowbtn gp-cancel", "✕");
            cancel.type = "button";
            cancel.setAttribute("aria-label", "Cancel the buy");
            cancel.addEventListener("click", () => {
                armed = false;
                draw();
                buyButtonFocus();
            });
            priceCell.append(confirm, cancel);
        }
        buy.appendChild(priceCell);
        production.body.appendChild(buy);
        running.textContent = `0 / ${slots} running`;

        ships.body.replaceChildren();
        for (const [at, worker] of crew.entries()) {
            const row = el("tr");
            row.appendChild(el("td", undefined, worker.hull.name));
            const jobCell = el("td");
            const jobPick = el("select", "gp-select");
            jobPick.setAttribute("aria-label", `${worker.hull.name} job`);
            for (const job of jobs) {
                const option = el("option", undefined, job);
                option.value = job;
                jobPick.appendChild(option);
            }
            const job = worker.unpaid ? "Idle" : worker.job;
            jobPick.value = job;
            jobPick.addEventListener("change", () => {
                crew[at].job = jobPick.value as WorkerJob;
                crew[at].unpaid = false;
                draw();
            });
            jobCell.appendChild(jobPick);
            row.appendChild(jobCell);
            const stateCell = el("td");
            stateCell.appendChild(stateChip(runState(job, tradeTrip)));
            row.appendChild(stateCell);
            const pays = jobPays(job, tradeTrip);
            row.appendChild(
                el(
                    "td",
                    pays ? "is-end" : "is-end gp-muted",
                    pays ? String(runFeeCr(hullPriceCr(worker.hull))) : "0"
                )
            );
            row.classList.toggle("is-dim", worker.unpaid);
            ships.body.appendChild(row);
        }
        readout.textContent =
            round === 0
                ? `No run started yet. Slot ${slots + 1} costs ${crText(price)}.`
                : `Round ${round} started. Station balance ${crText(station)}.`;
    };
    const buyButtonFocus = (): void => {
        production.body
            .querySelector<HTMLElement>(".gp-buy .gp-rowbtn")
            ?.focus();
    };
    const buySlot = (): void => {
        const price = nextSlotPriceCr(slots);
        armed = false;
        if (price > you) {
            draw();
            return;
        }
        you -= price;
        slots += 1;
        draw();
        buyButtonFocus();
    };
    amount.addEventListener("input", () => {
        armed = false;
        draw();
    });
    slider.addEventListener("input", () => {
        amount.value = slider.value;
        armed = false;
        draw();
    });
    maxButton.addEventListener("click", () => {
        amount.value = String(Math.max(station, you));
        draw();
    });
    inButton.addEventListener("click", () => {
        const value = clampAmount();
        if (value > you) return;
        you -= value;
        station += value;
        draw();
    });
    outButton.addEventListener("click", () => {
        const value = clampAmount();
        if (value > station) return;
        station -= value;
        you += value;
        draw();
    });
    runButton.addEventListener("click", () => {
        round += 1;
        const result = startRuns(
            station,
            crew.map((w) => ({
                name: w.hull.name,
                fee: runFeeCr(hullPriceCr(w.hull)),
                pays: !w.unpaid && jobPays(w.job, tradeTrip),
            })),
            "Owned station"
        );
        station = result.balance;
        for (const at of result.idle) crew[at].unpaid = true;
        for (const text of result.notices) {
            const item = el("li", "gp-notice", text);
            notices.prepend(item);
        }
        draw();
    });
    resetButton.addEventListener("click", () => {
        you = 20_000;
        station = 600;
        slots = 1;
        round = 0;
        armed = false;
        for (const worker of crew) worker.unpaid = false;
        notices.replaceChildren();
        draw();
    });
    pane.addEventListener("keydown", (event) => {
        if (event.key === "Escape" && armed) {
            armed = false;
            draw();
            buyButtonFocus();
        }
    });
    host.appendChild(pane);
    draw();
}

const WIDGETS: Record<string, (host: HTMLElement) => void> = {
    "aim-decay": initAimDecay,
    "round-travel": initRoundTravel,
    "blast-layers": initBlastLayers,
    "ammo-rhythm": initAmmoRhythm,
    "turret-arc": initTurretArc,
    "torpedo-run": initTorpedoRun,
    "lance-corridor": initLanceCorridor,
    "weapon-reach": initWeaponReach,
    "controller-arm": initControllerArm,
    "controller-margin": initControllerMargin,
    "thruster-mass": initThrusterMass,
    "hull-armour": initHullArmour,
    "damage-levels": initDamageLevels,
    "point-defense": initPointDefense,
    "style-explorer": initStyleExplorer,
    "battlefield-load": initBattlefieldLoad,
    "gravity-well": initGravityWell,
    "dominant-well": initDominantWell,
    "goto-verb": initGotoVerb,
    "lock-sweep": initLockSweep,
    "allegiance-matrix": (host) =>
        initAllegianceMatrix(host, CURRENT_MATRIX_WORDS),
    "relation-matrix": (host) =>
        initAllegianceMatrix(host, RELATION_MATRIX_0160_WORDS),
    "hud-context": initHudContext,
    "ignition-delay": initIgnitionDelay,
    "pulse-sleep": initPulseSleep,
    "transient-lights": initTransientLights,
    "sound-board": initSoundBoard,
    "railgun-recoil": initRailgunRecoil,
    "lock-occlusion": initLockOcclusion,
    "hull-zones": initHullZones,
    "asteroid-kinds": initAsteroidKinds,
    "sound-map": initSoundMap,
    "rcs-budget": initRcsBudget,
    "arrival-standoff": initArrivalStandoff,
    "command-catalog": initCommandCatalog,
    "collapse-budget": initCollapseBudget,
    "cargo-intake-take": initCargoIntakeTake,
    "docking-envelope": initDockingEnvelope,
    "mining-beam-checks": initMiningBeamChecks,
    "generated-ship-roles": initGeneratedShipRoles,
    "price-factors": initPriceFactors,
    "relation-ledger": (host) =>
        initRelationLedger(host, RELATION_LEDGER_WORDS),
    "stance-ledger": (host) =>
        initRelationLedger(host, STANCE_LEDGER_0160_WORDS),
    "advancement-gates": initAdvancementGates,
    "key-row": initKeyRow,
    "sound-levels": initSoundLevels,
    "crafting-tree": initCraftingTree,
    "craft-chain": initCraftChain,
    "material-craft": initMaterialCraft,
    "station-pane": initStationPane,
};

// Hydrate every declared widget on the page. The static fallback content is
// dropped only once a registered initializer is about to replace it, so an
// unknown key (or a future widget on an old bundle) degrades to the prose.
export function initWidgets(root: ParentNode = document): void {
    root.querySelectorAll<HTMLElement>("[data-widget]").forEach((host) => {
        const key = host.dataset.widget ?? "";
        const init = WIDGETS[key];
        if (!init) return;
        host.replaceChildren();
        host.classList.add("widget");
        init(host);
    });
}
