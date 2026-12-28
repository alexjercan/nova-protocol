// The corridor scope's walk against what the game measured, and the unit
// contract the rest of the widgets rest on. Every expected number in the
// corridor block is examples/systems/system_railgun_lance.rs's stand bank:
// 200 hp reinforced cells on the build lattice, one 1800-power slug at
// 15 000 m/s down the centre, and the cells-per-layer profile the probe
// recorded for each stand. Run with `npm test`.
import { strict as assert } from "node:assert";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import {
    ADVANCEMENT_GATES,
    CRAFT_ITEMS,
    CRAFT_RECIPES,
    FREE_MATERIALS,
    materialSteps,
    craftChain,
    craftModeAt,
    craftQueue,
    hullPriceCr,
    nextSlotPriceCr,
    PART_TARGET_CR,
    RESEARCH_NODES,
    runFeeCr,
    SECTION_RECIPES,
    sectionPlan,
    START_HULLS,
    startRuns,
    type CraftRecipe,
    ADVANCEMENT_SATURATION_KM,
    ADVANCEMENT_VARIATION,
    advancementBand,
    advancementCurve,
    advancementRadiusKm,
    CIVILIZATION_JITTER_KM,
    CIVILIZATION_LATTICE_KM,
    gateReach,
    INFLUENCE_REACH_KM,
    KEY_ROW_LAYOUT,
    KEY_ROW_VERBS,
    keyRowChips,
    V0180_REFINE_ADVANCEMENT,
    START_BLOCK_KM,
    ARRIVAL_STANDOFF,
    CHIPS_PER_WIDE_CRATER,
    CHUNK_ACTIVATIONS_PER_FRAME,
    engineKilometers,
    engineMeters,
    engineMetersPerSec,
    engineMetersPerSec2,
    INTERCEPTOR_ARM_U,
    INTERCEPTOR_CELLS,
    INTERCEPTOR_COMPUTERS,
    INTERCEPTOR_MATES,
    hudElements,
    hullState,
    kilometers,
    kineticDamageMultiplier,
    KINETIC_DAMAGE_CEILING,
    KINETIC_DAMAGE_FLOOR,
    lanceCorridor,
    LOCK_DWELL_BASE,
    LOCK_DWELL_MAX,
    LOCK_DWELL_MIN,
    LOCK_DWELL_RANGE_FACTOR,
    LOCK_DWELL_REFERENCE_RANGE,
    LANCE_RAKE_RADIUS_CELLS,
    meters,
    metersPerSec,
    metersPerSec2,
    METERS_PER_UNIT,
    PIERCE_BASE_POWER,
    PIERCE_POWER_CEILING,
    PIERCE_POWER_FLOOR,
    pierceWalk,
    RADAR_PICK_TOLERANCE,
    RADAR_TAP_SECS,
    reachLadder,
    REFERENCE_CLOSING_SPEED,
    severedParts,
    structuralCeiling,
    wavePath,
    wavePeaks,
    weaveFade,
    arrivalPark,
    ASTEROID_KINDS,
    asteroidKindFromMix,
    budgetedRcsDeltaV,
    collapseBudget,
    COMMAND_ROWS,
    commandAllowed,
    PICKET_CELLS,
    distanceAttenuation,
    GRAMMAR_HALF_WIDTH,
    GRAMMAR_HEIGHT,
    GRAMMAR_LENGTH,
    GRAMMAR_ZONES,
    halfColumn,
    hullRadiusMeters,
    LANCE_RECOIL_IMPULSE,
    OCCLUSION_CONTACT_RANGE,
    panCompensation,
    panGains,
    railgunRecoil,
    RCS_ACCEL,
    RCS_HANDOFF_SPEED,
    rcsPush,
    seededDraws,
    segmentClearance,
    SFX_AUDIBLE_THRESHOLD,
    SHARD_EMITTERS,
    soundAtEars,
    soundCueUrl,
    SOUND_FAMILIES,
    SPATIAL_EAR_GAP,
    SPATIAL_EMITTER_RADIUS,
    V0110_PIERCE_LAYER_CAP,
    V0130_COMMAND_ROWS,
    zoneAllows,
    ZONE_PARTS,
    zonePlacements,
    cargoIntakeTake,
    dockingGates,
    miningBeamChecks,
    effectiveRelation,
    ENEMY_DECAY_SECONDS,
    MERIT_STEP,
    OFFENCE_STEP,
    OFFENCE_WINDOW_SECONDS,
    PRICE_ITEMS,
    PRICE_SCARCITY,
    priceFactors,
    PROVOKED_WINDOW_SECONDS,
    SOUND_FADE_OUT_SHARE,
    SOUND_LOUDNESS_TARGET_LUFS,
    SOUND_ROWS,
    soundFade,
    soundLevelDb,
    relationStep,
    RelationEvent,
    RelationType,
    RelationWorld,
} from "../src/widgets";

const HP = 200;

// ---- reading the game's own sources ---------------------------------------
//
// A scope that quotes a game constant is only as good as the constant. Pinning
// a RATIO or a SIGN passes for ever after the figure it was drawn from moves,
// so the blocks below read the declaration out of `crates/` and compare. An
// edit on the Rust side breaks this file by name, which is the whole point:
// nothing else on the web side is watching.

/** The repository root, from wherever `tsc` dropped this file. */
function repoRoot(): string {
    let at = __dirname;
    while (!existsSync(join(at, "crates", "nova_wfc", "Cargo.toml"))) {
        const up = dirname(at);
        assert.notEqual(up, at, `no repository root above ${__dirname}`);
        at = up;
    }
    return at;
}

const REPO = repoRoot();

/**
 * The bodies of the top-level `<keyword> <id> { ... }` declarations of the
 * generated base `.nova` file at `rel`, by id, in file order.
 */
function novaDecls(rel: string, keyword: string): Map<string, string> {
    const text = readFileSync(join(REPO, rel), "utf8");
    return new Map(
        [
            ...text.matchAll(
                new RegExp(`^${keyword} ([\\w/]+) \\{\\n([\\s\\S]*?)^\\}`, "gm")
            ),
        ].map((hit) => [hit[1], hit[2]])
    );
}

/** The one text `pattern` captures in the game source at `rel`. */
function rustSays(rel: string, pattern: RegExp): string {
    const text = readFileSync(join(REPO, rel), "utf8");
    const flags = pattern.flags.includes("g")
        ? pattern.flags
        : pattern.flags + "g";
    const hits = [...text.matchAll(new RegExp(pattern.source, flags))];
    assert.equal(
        hits.length,
        1,
        `${rel}: ${String(pattern)} matched ${hits.length} declarations, not ` +
            "one - it moved, was renamed, or changed shape"
    );
    return hits[0][1];
}

/** The one number `pattern` captures in the game source at `rel`. */
function rustNumber(rel: string, pattern: RegExp): number {
    return Number(rustSays(rel, pattern));
}

/** The UI kit's spacing scale: `nova_ui::widget::metrics`. */
const UI_METRICS = "crates/nova_ui/src/widget/layout.rs";

/**
 * The px value of `const <name>: f32 = ...;` at `rel`: a number literal, or a
 * token of the UI kit's spacing scale (`metrics::GAP`) read from its source.
 */
function rustPx(rel: string, name: string): number {
    const value = rustSays(rel, new RegExp(`const ${name}: f32 = ([\\w.:]+);`));
    const token = /^metrics::(\w+)$/.exec(value);
    if (token === null) return Number(value);
    return rustNumber(
        UI_METRICS,
        new RegExp(`pub const ${token[1]}: f32 = ([\\d.]+);`)
    );
}

// ---- units ----------------------------------------------------------------

// The plain formatters take SI, because the catalog is authored in SI. They
// must NOT apply the engine scale to what they are handed.
{
    assert.equal(meters(300), "300 m");
    assert.equal(meters(999), "999 m");
    assert.equal(meters(1000), "1 km", "a kilometer up, the reading is km");
    assert.equal(meters(2000), "2 km");
    assert.equal(kilometers(18000), "18 km");
    assert.equal(metersPerSec(1000), "1,000 m/s");
    assert.equal(metersPerSec2(78.48, 0), "78 m/s^2");
}

// The engine formatters are the only place the world-unit scale is applied,
// and one world unit is ten meters.
{
    assert.equal(METERS_PER_UNIT, 10);
    assert.equal(engineMeters(30), "300 m", "30 u is a 300 m blast radius");
    assert.equal(engineMeters(4.419, 1), "44.2 m", "the interceptor's arm");
    assert.equal(engineKilometers(328.6, 1), "3.3 km", "a planetoid SOI");
    assert.equal(engineMetersPerSec(100), "1,000 m/s", "the reference speed");
    assert.equal(engineMetersPerSec2(64, 0), "640 m/s^2", "one bare drive");
}

// The attitude model's one crossing: the arm arrives in world units off the
// collider boxes and the 8 G limit is SI, so 4.419 u is 44.19 m and the ceiling
// is 78.48 / 44.19 - the same rad/s^2 the game reads.
{
    const ceiling = structuralCeiling(INTERCEPTOR_ARM_U);
    assert.ok(
        Math.abs(ceiling - (8 * 9.81) / 44.19) < 1e-9,
        `the interceptor's structural ceiling, got ${ceiling}`
    );
    assert.ok(
        Math.abs(ceiling - 1.78) < 5e-3,
        `~1.78 rad/s^2 as the widget prints it, got ${ceiling}`
    );
    assert.equal(structuralCeiling(0), Infinity, "a point mass has no arm");
}

// ---- the Interceptor ------------------------------------------------------

// `INTERCEPTOR_ARM_U` is a constant because the GOTO scope needs it before the cell
// table exists. It has to be the arm that table derives, or the two widgets
// fly different ships.
{
    const state = hullState(INTERCEPTOR_CELLS);
    assert.ok(
        Math.abs(state.arm - INTERCEPTOR_ARM_U) < 5e-3,
        `the constant against the derived arm, got ${state.arm}`
    );
    // assets/base/ships/base.nova, interceptor: 38 sections and the
    // volume of their boxes, with nothing anywhere authoring a mass.
    assert.equal(
        INTERCEPTOR_CELLS.length,
        38,
        "the interceptor's section count"
    );
    assert.ok(
        Math.abs(state.mass - 41.25) < 1e-9,
        `the interceptor's mass, got ${state.mass}`
    );
}

// The structural graph is derived off the grid rather than authored, so every
// cell has to reach a flight computer on the intact hull - a cell that mates
// to nothing would silently sever the moment the widget is touched.
{
    const whole = severedParts(
        INTERCEPTOR_CELLS,
        INTERCEPTOR_MATES,
        new Set<string>(),
        INTERCEPTOR_COMPUTERS
    );
    assert.equal(whole.held.length, 38, "the intact hull is one body");
    assert.equal(whole.adrift.length, 0, "and nothing is adrift on it");
}

// The interceptor flies on one computer, so losing the bridge ends it, and
// every section left is a wreck rather than a hull with a long arm.
{
    const none = severedParts(
        INTERCEPTOR_CELLS,
        INTERCEPTOR_MATES,
        new Set(INTERCEPTOR_COMPUTERS),
        INTERCEPTOR_COMPUTERS
    );
    assert.deepEqual(INTERCEPTOR_COMPUTERS, ["bridge"], "one computer");
    assert.equal(none.held.length, 0, "no computer, no ship");
    assert.equal(none.adrift.length, 37, "all of it is adrift");
}

// Shooting the nose off shortens the arm and RAISES the turn ceiling,
// which is the whole claim the controller-arm widget makes.
{
    const nose = INTERCEPTOR_CELLS.filter((part) => part.group === "nose");
    assert.equal(nose.length, 4, "the nose is the tip and the step behind it");
    const cut = severedParts(
        INTERCEPTOR_CELLS,
        INTERCEPTOR_MATES,
        new Set(nose.map((part) => part.id)),
        INTERCEPTOR_COMPUTERS
    );
    assert.equal(cut.adrift.length, 0, "nothing hangs off the nose");
    assert.ok(
        hullState(cut.held).arm < INTERCEPTOR_ARM_U,
        "the arm shortens without the nose"
    );
}

// The damage curves stay in world units per second, because damage.rs does:
// the reference speed reads exactly 1.0, and it is the same speed as the PDC's
// authored 1 000 m/s muzzle.
{
    assert.equal(kineticDamageMultiplier(100), 1);
    assert.equal(engineMetersPerSec(100), metersPerSec(1000));
    assert.equal(kineticDamageMultiplier(200), 2, "the head-on ceiling");
    assert.equal(kineticDamageMultiplier(10), 0.25, "the stern-chase floor");
}

// The travel constants the round scope and the combat pages quote, against
// their declarations in damage.rs.
{
    const DAMAGE = "crates/nova_gameplay/src/damage.rs";
    const decl = (name: string): number =>
        rustNumber(DAMAGE, new RegExp(`const ${name}: f32 = ([0-9.]+);`));
    assert.equal(REFERENCE_CLOSING_SPEED, decl("REFERENCE_CLOSING_SPEED"));
    assert.equal(KINETIC_DAMAGE_FLOOR, decl("KINETIC_DAMAGE_FLOOR"));
    assert.equal(KINETIC_DAMAGE_CEILING, decl("KINETIC_DAMAGE_CEILING"));
    assert.equal(PIERCE_POWER_FLOOR, decl("PIERCE_POWER_FLOOR"));
    assert.equal(PIERCE_POWER_CEILING, decl("PIERCE_POWER_CEILING"));
    assert.equal(PIERCE_BASE_POWER, decl("PIERCE_BASE_POWER"));
}

// Power is the only bound on a Pierce round today; v0.11.0 also stopped it
// after six layers. A 60 hp stack at three times the reference closing speed
// costs 20 power a layer, so the current rules rake 15 sections and the
// v0.11.0 news scope stops at the cap.
{
    const head = 3 * REFERENCE_CLOSING_SPEED;
    assert.equal(pierceWalk(2, head, 20, 60, null).raked, 15);
    assert.equal(
        pierceWalk(2, head, 20, 60, V0110_PIERCE_LAYER_CAP).raked,
        6,
        "the v0.11.0 rule stops the rake at its layer cap"
    );
    assert.equal(
        pierceWalk(2, REFERENCE_CLOSING_SPEED, 20, 60, null).raked,
        5,
        "at the reference speed the same stack costs 60 a layer"
    );
    assert.equal(
        pierceWalk(2, head, 20, 0, null).raked,
        1,
        "a free layer stops the rake (damage.rs pierce_remainder)"
    );
    assert.equal(
        pierceWalk(2, head, 20, 0, V0110_PIERCE_LAYER_CAP).raked,
        6,
        "v0.11.0 priced a free layer at zero and stopped only at the cap"
    );
}

// A combat lock heats the weapons without raising them (nova_ship
// input/targeting/safety.rs), so the ammo gauges and bore sight come up
// with the lock alone.
{
    const idle = {
        autopilot: false,
        combatLock: false,
        travelLock: false,
        weaponsRaised: false,
        lowAmmo: false,
        reloading: false,
        cinematic: false,
    };
    const on = (combatLock: boolean, name: string): boolean | undefined =>
        hudElements({ ...idle, combatLock }).find((e) => e.name === name)?.on;
    for (const name of ["Ammo gauges", "Bore sight (a hull with a railgun)"]) {
        assert.equal(on(false, name), false, `${name} stays down with no lock`);
        assert.equal(on(true, name), true, `${name} comes up with a lock`);
        assert.equal(
            hudElements({ ...idle, travelLock: true }).find(
                (e) => e.name === name
            )?.on,
            false,
            `${name} stays down with a travel lock alone`
        );
    }
    // A low or reloading magazine paints a shown gauge; it never raises one.
    for (const magazine of [{ lowAmmo: true }, { reloading: true }]) {
        assert.equal(
            hudElements({ ...idle, travelLock: true, ...magazine }).find(
                (e) => e.name === "Ammo gauges"
            )?.on,
            false,
            "the ammo gauges stay down in normal flight whatever the magazine holds"
        );
    }
    for (const [combatLock, travelLock, expected] of [
        [false, false, false],
        [false, true, true],
        [true, false, true],
        [true, true, true],
    ] as const) {
        const viewfinder = hudElements({
            ...idle,
            combatLock,
            travelLock,
        }).find((e) => e.name === "Target viewfinder");
        assert.equal(viewfinder?.on, expected);
        if (combatLock && travelLock) {
            assert.match(viewfinder?.detail ?? "", /combat target/);
        }
    }
}

// The radar trainer's lock clocks, against TargetingSettings::default and the
// gesture and cone constants.
{
    const STATE = "crates/nova_ship/src/input/targeting/state.rs";
    const setting = (name: string): number =>
        rustNumber(STATE, new RegExp(`\\n {12}${name}: ([0-9.]+),`));
    assert.equal(LOCK_DWELL_BASE, setting("lock_dwell_base"));
    assert.equal(LOCK_DWELL_RANGE_FACTOR, setting("lock_dwell_range_factor"));
    assert.equal(
        LOCK_DWELL_REFERENCE_RANGE,
        setting("lock_dwell_reference_range")
    );
    assert.equal(LOCK_DWELL_MIN, setting("lock_dwell_min"));
    assert.equal(LOCK_DWELL_MAX, setting("lock_dwell_max"));
    assert.equal(
        RADAR_TAP_SECS,
        rustNumber(
            "crates/nova_ship/src/input/targeting/gesture.rs",
            /pub const RADAR_TAP_SECS: f32 = ([0-9.]+);/
        )
    );
    assert.equal(
        RADAR_PICK_TOLERANCE,
        rustNumber(
            "crates/nova_ship/src/input/targeting/radar.rs",
            /pub const RADAR_PICK_TOLERANCE: f32 = ([0-9.]+);/
        )
    );
}

// The weave taper is a ratio of blast radii, so it moves with the authored
// 300 m warhead: full three radii out, gone half a radius out.
{
    assert.equal(weaveFade(1000, 300), 1, "full weave at range");
    assert.equal(weaveFade(900, 300), 1, "full weave at three radii");
    assert.equal(weaveFade(150, 300), 0, "none at the terminal band");
    assert.equal(weaveFade(525, 300), 0.5, "half way between the two");
}

// ---- corridor -------------------------------------------------------------

// The rake is authored as 10 m and the lattice counts cells, so the shipped
// radius is exactly one cell.
assert.equal(LANCE_RAKE_RADIUS_CELLS, 1, "10 m of rake is one build cell");

// The shipped radius against the 5 x 5 x 4 wall: nine cells a layer, and a
// 28th crossing on the far side because the f32 budget walk lands it.
{
    const wall = lanceCorridor(LANCE_RAKE_RADIUS_CELLS, HP, 5, 5, 4);
    assert.deepEqual(wall.profile, [9, 9, 9, 1], "raked_wall profile");
    assert.equal(wall.taken, 28, "raked_wall cells");
    assert.equal(wall.removed, 5600, "raked_wall removed");
}

// A four-cell (40 m) blast seed against the same wall spends the same budget
// on the entry face and stops one layer in.
{
    const wide = lanceCorridor(4.0, HP, 5, 5, 4);
    assert.deepEqual(wide.profile, [25, 3, 0, 0], "wide_wall profile");
    assert.equal(wide.taken, 28, "wide_wall cells");
    assert.equal(wide.removed, 5600, "wider is not more");
}

// A hull line three across and one tall: the needle takes the column,
// the shipped rake takes the pods beside it, and neither binds the budget.
{
    const needle = lanceCorridor(0, HP, 3, 1, 4);
    assert.deepEqual(needle.profile, [1, 1, 1, 1], "narrow_line profile");
    assert.equal(needle.taken, 4);
    const raked = lanceCorridor(LANCE_RAKE_RADIUS_CELLS, HP, 3, 1, 4);
    assert.deepEqual(raked.profile, [3, 3, 3, 3], "raked_line profile");
    assert.equal(raked.removed, 3 * needle.removed, "three times the needle");
    assert.ok(raked.spent < 1800, "the line never binds the budget");
}

// A needle against the wall is the same four cells: the width is the rake's.
assert.deepEqual(lanceCorridor(0, HP, 5, 5, 4).profile, [1, 1, 1, 1]);

// The sphere never reaches ahead of the tip: nothing beside the bore is
// reached before the tip has entered that cell's layer, and the second ring
// of the build lattice sits outside the shipped radius.
{
    const wall = lanceCorridor(LANCE_RAKE_RADIUS_CELLS, HP, 5, 5, 4);
    for (const cell of wall.cells) {
        if (cell.offset === 0 || cell.reach === Infinity) continue;
        assert.ok(cell.reach > cell.layer, "reached from behind the tip");
        assert.ok(cell.offset <= LANCE_RAKE_RADIUS_CELLS, "inside the radius");
    }
    assert.equal(
        wall.cells.filter((c) => c.reach !== Infinity).length,
        36,
        "the nine-cell footprint over four layers"
    );
}

// A drive is hit, not deleted: 300 into a 480 hp cell removes 300 of it.
{
    const drive = lanceCorridor(LANCE_RAKE_RADIUS_CELLS, 480, 1, 1, 1);
    assert.equal(drive.taken, 1);
    assert.equal(drive.removed, 300);
}

// ---- the engagement ladder ------------------------------------------------

// Every reach is a METER figure derived from authored speeds and lifetimes:
// 1 000 m/s over 2 s of PDC round, 15 000 m/s over 1.2 s of slug, and the
// harness's along-the-line torpedo speeds over the bay's 100 s.
{
    const rungs = reachLadder(0);
    assert.equal(rungs[0].reach, 2000, "PDC reach, 1 000 m/s x 2 s");
    assert.equal(rungs[1].reach, 18000, "lance reach, 15 000 m/s x 1.2 s");
    assert.equal(rungs[2].reach, 28920, "Serpent reach");
    assert.equal(rungs[3].reach, 30570, "Lance torpedo reach");
}

// The ladder: a target at 10 km is inside the lance and outside the PDC, and
// the slug's flight there is under a second.
{
    const rungs = reachLadder(10000);
    assert.equal(rungs[0].flightSecs, Infinity, "PDC out of reach");
    assert.ok(rungs[1].flightSecs < 1, "lance arrives inside a second");
    assert.ok(rungs[2].flightSecs > 30, "a Serpent takes half a minute");
    assert.equal(reachLadder(2000)[0].flightSecs, 2, "PDC at its reach");
    assert.equal(reachLadder(18001)[1].flightSecs, Infinity, "past the lance");
}

// eslint-disable-next-line no-console
console.log("widgets: the corridor scope reproduces the stand bank");

// ---- sound board ----------------------------------------------------------

// The waveform is a peak envelope normalised to the cue's loudest sample, so
// a quiet cue still fills its row and a silent one draws a hairline.
{
    const samples = new Float32Array([0, 0.5, -0.25, 0, 0, -1, 0.125, 0]);
    assert.deepEqual(
        wavePeaks(samples, 4),
        [0.5, 0.25, 1, 0.125],
        "each bin is the loudest absolute sample in it, over the loudest overall"
    );
    assert.deepEqual(wavePeaks(new Float32Array(0), 4), []);
    assert.deepEqual(
        wavePeaks(new Float32Array([0, 0, 0, 0]), 2),
        [0, 0],
        "silence does not divide by zero"
    );
    assert.equal(
        wavePath([], 240, 36),
        "M0,18 L240,18",
        "an undecoded cue is a hairline"
    );
    const d = wavePath([1, 0], 20, 10);
    assert.ok(
        d.startsWith("M0,5 L0.0,0.0"),
        `full peak reaches the top edge: ${d}`
    );
    assert.ok(d.endsWith("Z"), "the envelope is closed");
    assert.ok(
        d.includes("L10.0,4.4"),
        `a zero peak keeps a 0.6 hairline: ${d}`
    );
}

// A cue's v0.12.0 recording lives beside the board's copy, under one
// subdirectory, so the two keys on a row differ by path alone.
{
    assert.equal(
        soundCueUrl("/", "impact", false),
        "/assets/sounds/impact.wav"
    );
    assert.equal(
        soundCueUrl("/nova/", "impact", true),
        "/nova/assets/sounds/v0120/impact.wav"
    );
}

// ---- v0.13.0: the news post's scopes --------------------------------------

// Every game constant the v0.13.0 scopes quote, against the declaration it was
// copied from. Engine constants are compared in world units and the authored
// ones in meters, because that is the register each is written in.
{
    const RAILGUN =
        "crates/nova_authoring/src/base_content/sections/railgun.rs";
    const FLIGHT = "crates/nova_ship/src/flight/state.rs";
    const MIXING = "crates/nova_sound/src/mixing.rs";
    const SPATIAL = "crates/nova_sound/src/spatial.rs";
    const SPEW = "crates/nova_gameplay/src/integrity/spew.rs";
    const CHUNK = "crates/nova_gameplay/src/integrity/chunk.rs";
    const WFC_PLAN = "crates/nova_wfc/src/plan.rs";
    const OCCLUSION = "crates/nova_ship/src/input/targeting/occlusion.rs";

    // The lance's recoil, hardcoded in `railgun_lance_prototype` rather than
    // taken from the lance's spec.
    assert.equal(
        LANCE_RECOIL_IMPULSE,
        rustNumber(RAILGUN, /\n {12}recoil_impulse: ([0-9.]+),/),
        "railgun_lance_prototype's recoil_impulse"
    );

    // `FlightSettings` is engine tuning, so its defaults are authored in SI and
    // converted; the scopes model in world units and print in meters.
    assert.equal(
        ARRIVAL_STANDOFF * METERS_PER_UNIT,
        rustNumber(FLIGHT, /arrival_standoff: Meters\(([0-9_.]+)\)\.to_engine/),
        "FlightSettings::arrival_standoff, in meters"
    );
    assert.equal(
        RCS_HANDOFF_SPEED * METERS_PER_UNIT,
        rustNumber(
            FLIGHT,
            /rcs_handoff_speed: MetersPerSecond\(([0-9_.]+)\)\.to_engine/
        ),
        "FlightSettings::rcs_handoff_speed, in m/s"
    );
    assert.equal(
        RCS_ACCEL * METERS_PER_UNIT,
        5 * 9.81,
        "the RCS ceiling is 5 G"
    );
    assert.equal(
        rustSays(
            FLIGHT,
            /\n {12}rcs_accel: MetersPerSecondSquared\(([^)]+)\)\.to_engine/
        ),
        "5.0 * 9.81",
        "FlightSettings::rcs_accel is still authored as 5 G"
    );

    // The mixing and pan laws, both in world units. The sound map keeps the
    // v0.13.0 rolloff band (near, far, floor) its post documents; the game
    // replaced it with the category table, so those three have no live
    // source (`git show v0.13.0:crates/nova_gameplay/src/audio/mixing.rs`).
    assert.equal(
        SFX_AUDIBLE_THRESHOLD,
        rustNumber(MIXING, /const SFX_AUDIBLE_THRESHOLD: f32 = ([0-9.]+);/)
    );
    assert.equal(
        SPATIAL_EAR_GAP,
        rustNumber(SPATIAL, /const SPATIAL_EAR_GAP: f32 = ([0-9.]+);/)
    );
    assert.equal(
        SPATIAL_EMITTER_RADIUS,
        rustNumber(SPATIAL, /const SPATIAL_EMITTER_RADIUS: f32 = ([0-9.]+);/)
    );

    // The frame ceilings the collapse scope prices.
    assert.equal(
        SHARD_EMITTERS,
        rustNumber(SPEW, /const SHARD_EMITTERS: usize = ([0-9]+);/)
    );
    assert.equal(
        CHUNK_ACTIVATIONS_PER_FRAME,
        rustNumber(
            CHUNK,
            /const CHUNK_ACTIVATIONS_PER_FRAME: usize = ([0-9]+);/
        )
    );
    // Kinetic and Pierce are deliberately two entries holding the same numbers,
    // so the ceiling is read off the kinetic look by name.
    assert.equal(
        CHIPS_PER_WIDE_CRATER,
        rustNumber(
            SPEW,
            /const KINETIC_SHARDS: ShardLook = [^;]*?most: ([0-9]+),/s
        ),
        "KINETIC_SHARDS.most, the widest carve a hit may throw"
    );

    // The shipped plan's grid, the block the zone scope collapses. The plan
    // moved into nova_wfc in v0.14.0 - it is code, not content - so the scope's
    // numbers are pinned to WfcPlan::standard_hull rather than to a builder.
    const grid = rustSays(WFC_PLAN, /grid: WfcGrid \{([\s\S]*?)\n {12}\},/);
    for (const [name, want] of [
        ["half_width", GRAMMAR_HALF_WIDTH],
        ["height", GRAMMAR_HEIGHT],
        ["length", GRAMMAR_LENGTH],
    ] as [string, number][]) {
        const found = new RegExp(`${name}: ([0-9]+),`).exec(grid);
        assert.ok(found, `standard_hull's grid declares no ${name}`);
        assert.equal(Number(found[1]), want, `standard_hull's ${name}`);
    }

    // The occlusion scene has no constant of its own to pin: the ray is exactly
    // as long as the gap it is asked about, so the 4 km / 2 km / 500 m scene is
    // the game's own fixture read in meters. That fixture IS pinnable.
    const fixture = rustSays(
        OCCLUSION,
        /fn a_rock_between_the_ship_and_a_contact_stops_the_radar\(\) \{([\s\S]*?)\n {4}\}/
    );
    assert.ok(
        fixture.includes(
            "spawn_contact(&mut app, Vec3::new(0.0, 0.0, -400.0))"
        ),
        `the fixture's contact is no longer 400 u out: ${fixture}`
    );
    assert.ok(
        fixture.includes(
            "spawn_rock(&mut app, Vec3::new(0.0, 0.0, -200.0), 50.0)"
        ),
        `the fixture's rock is no longer a 50 u body at 200 u: ${fixture}`
    );
    assert.equal(
        OCCLUSION_CONTACT_RANGE,
        400 * METERS_PER_UNIT,
        "the scope's contact stands where the fixture's does, in meters"
    );
}

// Every cue on the sound board is a file the game ships AND a file the site
// copied, under the same name. A rename on the game side breaks the board's
// audio silently in a browser; here it breaks loudly.
{
    const GAME_SOUNDS = ["assets/sounds", "assets/base/sounds"];
    const files = Object.values(SOUND_FAMILIES).flatMap((family) =>
        family.cues.map((cue) => cue.file)
    );
    assert.equal(new Set(files).size, files.length, "a cue is listed twice");
    assert.equal(files.length, 43, "the five boards carry 43 cues");
    for (const file of files) {
        assert.ok(
            GAME_SOUNDS.some((dir) =>
                existsSync(join(REPO, dir, `${file}.wav`))
            ),
            `${file}.wav is on the board and in neither ${GAME_SOUNDS.join(" nor ")}`
        );
        assert.ok(
            existsSync(join(REPO, "web/src/assets/sounds", `${file}.wav`)),
            `${file}.wav is on the board and was never copied into the site`
        );
    }
    // The amber second key: only cues whose file existed at v0.12.0 carry one,
    // and the site ships that recording beside the new one. The post says
    // sixteen rows, so sixteen is pinned in both directions.
    const amber = Object.values(SOUND_FAMILIES).flatMap((family) =>
        family.cues.filter((cue) => cue.before).map((cue) => cue.file)
    );
    assert.equal(amber.length, 16, "sixteen rows carry a v0.12.0 key");
    for (const file of amber) {
        assert.ok(
            existsSync(
                join(REPO, "web/src/assets/sounds/v0120", `${file}.wav`)
            ),
            `${file} offers a v0.12.0 key with no v0.12.0 file`
        );
    }
    assert.deepEqual(
        readdirSync(join(REPO, "web/src/assets/sounds/v0120")).sort(),
        amber.map((file) => `${file}.wav`).sort(),
        "a v0.12.0 recording ships that no row plays"
    );
}

// Recoil: the impulse lands at the muzzle, so a lance on the axis only
// pushes, and one off the axis yaws the bow toward its own side.
{
    const onAxis = railgunRecoil(0);
    assert.ok(Math.abs(onAxis.yaw) < 1e-9, `no yaw on the axis: ${onAxis.yaw}`);
    assert.ok(onAxis.push > 0, "the shove is aft");
    assert.ok(railgunRecoil(2).yaw > 0, "a starboard mount yaws to starboard");
    assert.ok(railgunRecoil(-2).yaw < 0, "a port mount yaws to port");
    assert.ok(
        Math.abs(railgunRecoil(3).yaw) > Math.abs(railgunRecoil(1).yaw),
        "a wider offset yaws harder"
    );
    const heavy = railgunRecoil(2, 2);
    const light = railgunRecoil(2, 1);
    assert.ok(
        Math.abs(heavy.push * 2 - light.push) < 1e-9,
        "twice the mass halves the push"
    );
    assert.ok(
        Math.abs(heavy.yaw * 2 - light.yaw) < 1e-9,
        "twice the mass halves the yaw"
    );
    assert.equal(
        heavy.leverArm,
        light.leverArm,
        "the arm is geometry, not mass"
    );
}

// Occlusion: one solid ray from the scanner to the contact, blocked by a
// rock whose surface the SEGMENT crosses.
{
    assert.ok(
        segmentClearance(0, 0, 4000, 0, 2000, 0, 500) <= 0,
        "a rock on the line blocks"
    );
    assert.ok(
        segmentClearance(0, 0, 4000, 0, 2000, 3000, 500) > 0,
        "a rock well across does not"
    );
    assert.ok(
        segmentClearance(0, 0, 4000, 0, 6000, 0, 500) > 0,
        "a rock beyond the contact does not"
    );
    assert.ok(
        segmentClearance(0, 0, 4000, 0, 0, 0, 500) <= 0,
        "a scanner inside a rock sees nothing"
    );
    assert.equal(
        segmentClearance(0, 0, 4000, 0, 2000, 700, 500),
        200,
        "clearance is distance minus radius"
    );
}

// Zones: thirds along the hull, above or below the keel row, the outboard
// half across; a placement is legal only if every cell passes.
{
    assert.equal(GRAMMAR_ZONES.length, 6);
    assert.ok(
        zoneAllows("Bow", 0, 0, 3) && !zoneAllows("Bow", 0, 0, 4),
        "Bow is z 0..3"
    );
    assert.ok(
        zoneAllows("Amidships", 0, 0, 4) &&
            zoneAllows("Amidships", 0, 0, 7) &&
            !zoneAllows("Amidships", 0, 0, 8),
        "Amidships is z 4..7"
    );
    assert.ok(
        zoneAllows("Stern", 0, 0, 8) && !zoneAllows("Stern", 0, 0, 7),
        "Stern is z 8..10"
    );
    assert.ok(
        zoneAllows("Dorsal", 0, 3, 0) && !zoneAllows("Dorsal", 0, 2, 0),
        "Dorsal is above the keel row"
    );
    assert.ok(
        zoneAllows("Ventral", 0, 1, 0) && !zoneAllows("Ventral", 0, 2, 0),
        "Ventral is below the keel row"
    );
    assert.ok(
        zoneAllows("Flank", 2, 0, 0) && !zoneAllows("Flank", 1, 0, 0),
        "Flank is the outboard two columns"
    );
    assert.deepEqual(
        [0, 3, 4, 7].map(halfColumn),
        [3, 0, 0, 3],
        "columns mirror about the centreline"
    );
    assert.equal(ZONE_PARTS.length, 5);
    // `GrammarPart::zone` is one `Option<GrammarZone>`, so `null` is the whole
    // of the "no zone" case and there is no intersection to model.
    const free = zonePlacements(null, [1, 1, 1]);
    assert.equal(free.cells, 220, "the STARBOARD HALF is 4 x 5 x 11 cells");
    assert.equal(free.placements, 220);
    // The headline the widget used to get wrong: the collapse runs on the
    // half, so a part wider than the half has nowhere to stand at ALL - not
    // 36 places on an 8-wide ship it is never judged against.
    assert.equal(
        zonePlacements(null, [5, 5, 3]).placements,
        0,
        "a 5-wide capital drive does not fit the 4-wide half, zone or none"
    );
    assert.equal(
        zonePlacements("Dorsal", [3, 3, 2]).placements,
        0,
        "a vector drive does not fit in the two rows above the keel"
    );
    assert.equal(
        zonePlacements(null, [3, 3, 2]).placements,
        60,
        "a vector drive has 2 x 3 x 10 places on the unzoned half"
    );
    const lance = zonePlacements("Bow", [1, 1, 3]);
    assert.equal(
        lance.placements,
        40,
        "a lance has 4 x 5 x 2 places in the bow of the half"
    );
    assert.ok(
        lance.lit[0][0][3] && !lance.lit[0][0][4],
        "lit cells stop at the third"
    );
}

// Kinds: the weighted draw, exactly as the scatter does it.
{
    assert.equal(ASTEROID_KINDS.length, 5);
    const mix: [string, number][] = [
        ["rock", 6],
        ["ice", 3],
        ["metal", 1],
    ];
    assert.equal(asteroidKindFromMix(mix, 0), "rock");
    assert.equal(asteroidKindFromMix(mix, 0.59), "rock");
    assert.equal(asteroidKindFromMix(mix, 0.61), "ice");
    assert.equal(asteroidKindFromMix(mix, 0.89), "ice");
    assert.equal(asteroidKindFromMix(mix, 0.91), "metal");
    assert.equal(
        asteroidKindFromMix(mix, 1),
        "metal",
        "a draw of 1 is the last ticket"
    );
    assert.equal(asteroidKindFromMix(mix, 2), "metal", "the draw is clamped");
    assert.equal(asteroidKindFromMix(mix, -1), "rock");
    assert.equal(
        asteroidKindFromMix([["rock", 0]], 0.5),
        null,
        "no weight picks nothing"
    );
    const a = seededDraws(7, 5);
    assert.deepEqual(a, seededDraws(7, 5), "a seed is a belt");
    assert.ok(
        a.every((d) => d >= 0 && d < 1),
        "draws lie in [0, 1)"
    );
    assert.notDeepEqual(a, seededDraws(8, 5));
}

// Sound: the rolloff band, the pan law and its compensation, the routes.
{
    assert.equal(distanceAttenuation(0), 1);
    assert.equal(distanceAttenuation(20), 1, "full inside NEAR");
    assert.equal(distanceAttenuation(320), 0, "silent at FAR");
    assert.equal(distanceAttenuation(420), 0);
    assert.ok(
        distanceAttenuation(100) > distanceAttenuation(200),
        "monotone between"
    );
    assert.ok(
        distanceAttenuation(319) > 0 && distanceAttenuation(319) < 0.01,
        "reaches zero, not the floor"
    );
    const [l, r] = panGains(-1, 0, 0);
    assert.ok(l > 2 * r, `hard to port favours the left ear: ${l} vs ${r}`);
    const ahead = panGains(0, 0, -1);
    assert.ok(Math.abs(ahead[0] - ahead[1]) < 1e-9, "dead ahead is centred");
    const c = panCompensation(-1, 0, 0);
    const rms = Math.sqrt(((l * c) ** 2 + (r * c) ** 2) / 2);
    assert.ok(
        Math.abs(rms - 1) < 1e-9,
        `compensation restores unit RMS: ${rms}`
    );
    assert.deepEqual(
        soundAtEars("Hull", 5000, 90),
        { left: 1, right: 1, level: 1 },
        "Hull is never attenuated or panned"
    );
    assert.deepEqual(soundAtEars("Interface", 5000, 90), {
        left: 1,
        right: 1,
        level: 1,
    });
    const world = soundAtEars("Exterior", 3500, 0);
    assert.equal(world.level, 0, "past the far ring the world is silent");
    const abeam = soundAtEars("Exterior", 0, 90);
    assert.ok(abeam.right > abeam.left, "a source to starboard leans right");
}

// RCS: free braking, full push inside the sphere, a turn on its surface.
{
    assert.deepEqual(
        budgetedRcsDeltaV([0, 0], [1, 0], 100, 20),
        [1, 0],
        "inside the sphere the push lands whole"
    );
    assert.deepEqual(
        budgetedRcsDeltaV([100, 0], [-1, 0], 100, 20),
        [-1, 0],
        "braking is free at the cap"
    );
    const turn = budgetedRcsDeltaV([100, 0], [0, 1], 100, 20);
    const held = Math.hypot(100 + turn[0], turn[1]);
    assert.ok(
        Math.abs(held - 100) < 1e-6,
        `the sphere holds the speed: ${held}`
    );
    assert.ok(turn[1] > 0.9, "and the push turns the vector");
    const rest = rcsPush(0, 0, 0, 1);
    assert.ok(
        Math.abs(Math.hypot(...rest.after) - 49.05) < 1e-6,
        "one second from rest is 49.05 m/s"
    );
    assert.ok(!rest.clamped && !rest.tapered && !rest.free);
    const capped = rcsPush(100, 0, 90, 1);
    assert.ok(capped.clamped, "pushing across at the cap is clamped");
    assert.ok(
        Math.abs(Math.hypot(...capped.after) - 100) < 1e-6,
        "and stays at the cap"
    );
    const braking = rcsPush(100, 0, 180, 1);
    assert.ok(braking.free, "pushing back is free");
    assert.ok(Math.abs(Math.hypot(...braking.after) - 50.95) < 1e-6);
}

// Arrival: hull radii from the cell plans, and the park rule.
{
    const interceptor = hullRadiusMeters(INTERCEPTOR_CELLS);
    assert.ok(
        Math.abs(interceptor - INTERCEPTOR_ARM_U * METERS_PER_UNIT) < 0.1,
        `the interceptor's radius is its pinned structural arm: ${interceptor}`
    );
    // The arrival scope's hull slider runs between the two shipped radii, so
    // they must round to different whole meters or the slider has no travel.
    const picket = hullRadiusMeters(PICKET_CELLS);
    assert.notEqual(
        Math.round(picket),
        Math.round(interceptor),
        `picket ${picket} and interceptor ${interceptor} leave the slider a span`
    );
    assert.equal(PICKET_CELLS.length, 21, "training_picket's 21 sections");
    const park = arrivalPark(950, 100, 500);
    assert.equal(park.centreDistance, 1550);
    assert.equal(park.gap, 500, "the margin is the gap");
    assert.equal(park.oldCentreDistance, 500);
    assert.equal(park.oldGap, -550, "the old rule parked inside the planetoid");
}

// Commands: 44 rows in two groups now, 27 in four in the v0.13.0 snapshot, one
// gate.
{
    const counts = (rows: typeof COMMAND_ROWS, groups: string[]): number[] =>
        groups.map((group) => rows.filter((row) => row.cls === group).length);
    assert.equal(COMMAND_ROWS.length, 45);
    assert.deepEqual(counts(COMMAND_ROWS, ["Normal", "Cheat"]), [30, 15]);
    assert.ok(commandAllowed("status", "Normal", false));
    assert.ok(commandAllowed("graphics", "Normal", false));
    assert.ok(
        !commandAllowed("ammo refill", "Cheat", false),
        "a cheat is refused unarmed"
    );
    assert.ok(
        commandAllowed("cheats enable", "Cheat", false),
        "except the one that arms"
    );
    assert.ok(commandAllowed("ammo refill", "Cheat", true));
    assert.equal(
        COMMAND_ROWS.find((row) => row.name === "give")?.usage,
        "give <target> <item> [count]"
    );
    assert.equal(V0130_COMMAND_ROWS.length, 27);
    assert.deepEqual(
        counts(V0130_COMMAND_ROWS, ["Utility", "ReadOnly", "Setting", "Cheat"]),
        [5, 13, 5, 4]
    );
    assert.equal(
        V0130_COMMAND_ROWS.find((row) => row.name === "ammo refill")?.usage,
        "ammo refill <ship-id>",
        "v0.13.0 keeps the form it shipped"
    );
}

// Ceilings: the walk once, 64 craters chipped, 24 pieces a frame.
{
    const b = collapseBudget(720, 600);
    assert.equal(b.walksOld, 720);
    assert.equal(b.walksNew, 1);
    assert.equal(b.chipsOld, 4200);
    // 64 emitters a material, seven chips to a wide crater. A crater past the
    // pool is refused whole rather than given the remainder, so the count is
    // a clean 64 x 7 and the 536 craters after it throw nothing.
    assert.equal(b.chipsNew, 448);
    assert.equal(b.unchipped, 536);
    assert.equal(b.piecesOld, 720);
    assert.equal(b.piecesNew, 24);
    assert.equal(b.shedFrames, 30, "720 pieces take 30 frames");
    assert.ok(
        b.walkMsOld > 30 && b.walkMsNew < 1,
        `${b.walkMsOld} ms to ${b.walkMsNew} ms`
    );
    const small = collapseBudget(1, 1);
    assert.equal(small.chipsOld, 7);
    assert.equal(small.chipsNew, 7, "one crater is untouched");
    assert.equal(small.unchipped, 0);
    assert.equal(small.piecesNew, 1);
    assert.equal(small.shedFrames, 1);
}

// Intake: the pull reads the centre and cargo room, the take any part in
// the 1 m slab, and full cargo refuses a touching canister.
{
    const endOn = cargoIntakeTake(0.5, 0, 90, true);
    assert.ok(endOn.doorOpens && endOn.touchesSlab && endOn.taken);
    assert.ok(cargoIntakeTake(1, 0, 90, true).taken, "the slab is inclusive");
    assert.ok(!cargoIntakeTake(1.01, 0, 90, true).touchesSlab);
    const full = cargoIntakeTake(0.5, 0, 90, false);
    assert.ok(full.touchesSlab && !full.taken, "full cargo takes nothing");
    assert.ok(!full.doorOpens, "full cargo keeps the door shut");
    // Along the face, 4.7 m half length over a 7.65 m half opening.
    assert.ok(cargoIntakeTake(0, 12.3, 0, true).taken);
    assert.ok(
        !cargoIntakeTake(0, 12.4, 0, true).touchesSlab,
        "against the face beside the opening is not a take"
    );
    // End-on, the centre sits 4.7 m behind the near end.
    assert.ok(cargoIntakeTake(115, 0, 90, true).doorOpens);
    const shut = cargoIntakeTake(115.4, 0, 90, true);
    assert.ok(!shut.doorOpens, "near end inside 120 m, centre past it");
    assert.ok(!shut.touchesSlab);
}

// Docking: four inclusive gates; any one past its edge refuses DOCK.
{
    assert.ok(dockingGates(10, 15, 5, 5).eligible, "every edge is inclusive");
    const far = dockingGates(10.5, 5, 2, 1);
    assert.ok(!far.gap && far.facing && far.speed && far.spin);
    assert.ok(!far.eligible);
    assert.ok(!dockingGates(10, 15.5, 5, 5).facing);
    assert.ok(!dockingGates(10, 15, 5.1, 5).speed);
    assert.ok(!dockingGates(10, 15, 5, 5.1).spin);
}

// Mining: the emitter ray uses the actual hit distance, not the reward.
{
    assert.deepEqual(miningBeamChecks(100, 0), {
        refusal: null,
        hitM: 100,
    });
    assert.deepEqual(miningBeamChecks(50, 0), {
        refusal: null,
        hitM: 50,
    });
    assert.equal(miningBeamChecks(101, 0).refusal, "OffTarget");
    assert.equal(miningBeamChecks(50, 20).refusal, "OffTarget");
    assert.equal(miningBeamChecks(90, 9).refusal, null);
    assert.equal(
        miningBeamChecks(90, 10).refusal,
        "OffTarget",
        "the rock is near but the grazing ray meets it past 100 m"
    );
}

// ---- price-factors --------------------------------------------------------

// The scope uses per-unit anchors from the base item catalog and engine defaults.
{
    const priced = new Map(
        [...novaDecls("assets/base/items/base.nova", "item")].flatMap(
            ([id, body]) => {
                const name = (body.match(/^ {2}name = "([^"]+)"/m) ?? [])[1];
                const anchor = (body.match(/^ {2}target_price_cr = (\d+)/m) ??
                    [])[1];
                return anchor === undefined
                    ? []
                    : [[id, { id, name, anchorCr: Number(anchor) }] as const];
            }
        )
    );
    for (const item of PRICE_ITEMS) assert.deepEqual(item, priced.get(item.id));
    const pricing = "crates/nova_lang/src/ast.rs";
    assert.deepEqual(PRICE_SCARCITY, {
        min: rustNumber(
            pricing,
            /price_mult_range: FloatRange \{ min: ([\d.]+)/
        ),
        max: rustNumber(
            pricing,
            /price_mult_range: FloatRange \{ min: [\d.]+, max: ([\d.]+)/
        ),
        curve: rustNumber(pricing, /scarcity_curve: ([\d.]+)/),
        buffer: rustNumber(pricing, /empty_stock_buffer: ([\d.]+)/),
        spread: rustNumber(pricing, /bid_ask_spread: ([\d.]+)/),
        unkeptTarget: rustNumber(
            "crates/nova_gameplay/src/market.rs",
            /UNKEPT_TARGET: u32 = (\d+)/
        ),
    });
}

// A higher stock lowers the per-unit quote; the spread and bounds still apply.
{
    assert.deepEqual(priceFactors("base/HullPlate", 100, 100), {
        multiplier: 1,
        clamped: false,
        askCr: 29,
        bidCr: 27,
    });
    assert.deepEqual(priceFactors("base/HullPlate", 0, 100), {
        multiplier: 2.5,
        clamped: true,
        askCr: 73,
        bidCr: 67,
    });
    assert.deepEqual(priceFactors("base/HullPlate", 1000, 100), {
        multiplier: 0.4,
        clamped: true,
        askCr: 12,
        bidCr: 11,
    });
    assert.deepEqual(
        priceFactors("base/Torpedo", 25, 0),
        priceFactors("base/Torpedo", 25, 50)
    );
    assert.ok(
        priceFactors("base/IronOre", 50, 100).askCr >
            priceFactors("base/IronOre", 100, 100).askCr
    );
    for (const item of PRICE_ITEMS) {
        for (const stock of [0, 50, 100, 300]) {
            const quote = priceFactors(item.id, stock, 100);
            assert.ok(quote.askCr >= 1 && quote.bidCr <= quote.askCr);
        }
    }
}

// ---- relation-ledger --------------------------------------------------------

{
    const CIVILIZATION = "crates/nova_gameplay/src/civilization.rs";
    const constant = (name: string): number =>
        Number(
            rustSays(
                CIVILIZATION,
                new RegExp(`pub const ${name}: \\w+ = ([\\d_.]+);`)
            ).replace(/_/g, "")
        );
    assert.equal(OFFENCE_STEP, constant("OFFENCE_STEP"));
    assert.equal(OFFENCE_WINDOW_SECONDS, constant("OFFENCE_WINDOW_SECONDS"));
    assert.equal(MERIT_STEP, constant("MERIT_STEP"));
    assert.equal(PROVOKED_WINDOW_SECONDS, constant("PROVOKED_WINDOW_SECONDS"));
    assert.equal(ENEMY_DECAY_SECONDS, constant("ENEMY_DECAY_SECONDS"));
}

{
    // A, Ally to the player; B on an Ally edge to A; C on an Enemy edge to A
    // and to B; C Enemy by its seed.
    const seed = (): RelationWorld => {
        const civ = (name: string, seeded: RelationType) => ({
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
            civilizations: [
                civ("A", "Ally"),
                civ("B", "Ally"),
                civ("C", "Enemy"),
            ],
            edges: [
                [null, "Ally", "Enemy"],
                ["Ally", null, "Enemy"],
                ["Enemy", "Enemy", null],
            ],
        };
    };
    const run = (events: RelationEvent[], from = seed()) => {
        let world = from;
        let changes: ReturnType<typeof relationStep>["changes"] = [];
        for (const event of events) {
            const result = relationStep(world, event);
            world = result.world;
            changes = result.changes;
        }
        return { world, changes };
    };
    const relations = (world: RelationWorld) =>
        world.civilizations.map((civ) => civ.relation);
    const offence = (civilization: number): RelationEvent => ({
        kind: "offence",
        civilization,
    });
    const hour: RelationEvent = { kind: "hour" };

    // Two offences are a grace count; the third steps A down and the step
    // reaches each neighbour once by its edge, and no further: C warms on
    // the A-C edge and B's own following step does not warm it again.
    const two = run([offence(0), offence(0)]);
    assert.deepEqual(two.changes, []);
    assert.deepEqual(two.world.civilizations[0].offences, [0, 0]);
    const flip = run([offence(0)], two.world);
    assert.deepEqual(flip.changes, [
        { civilization: 0, from: "Ally", to: "Neutral" },
        { civilization: 1, from: "Ally", to: "Neutral" },
        { civilization: 2, from: "Enemy", to: "Neutral" },
    ]);
    assert.deepEqual(flip.world.civilizations[0].offences, []);
    assert.deepEqual(relations(flip.world), ["Neutral", "Neutral", "Neutral"]);
    assert.deepEqual(
        relations(two.world),
        ["Ally", "Ally", "Enemy"],
        "relationStep leaves its input alone"
    );

    // An offence a full hour old is forgotten.
    const stale = run([offence(0), hour, offence(0), offence(0)]);
    assert.deepEqual(stale.changes, []);
    assert.equal(stale.world.civilizations[0].offences.length, 2);

    // Three merits step one up and never propagate; an Ally saturates.
    const merit = (civilization: number): RelationEvent => ({
        kind: "merit",
        civilization,
    });
    const earned = run([merit(0), merit(0), merit(0)], flip.world);
    assert.deepEqual(earned.changes, [
        { civilization: 0, from: "Neutral", to: "Ally" },
    ]);
    assert.deepEqual(run([merit(0), merit(0), merit(0)]).changes, []);

    // A provocation reads Enemy for its window without moving the table.
    const provoked = run([{ kind: "provoke", civilization: 1 }]);
    const b = provoked.world.civilizations[1];
    assert.equal(b.relation, "Ally");
    assert.equal(effectiveRelation(b, 0), "Enemy");
    assert.equal(effectiveRelation(b, PROVOKED_WINDOW_SECONDS), "Ally");
    assert.equal(
        run([hour], provoked.world).world.civilizations[1].provokedAt,
        null
    );

    // An Enemy made by offences thaws to Neutral after two hours with no new
    // offence; a later offence restarts the clock; a seeded Enemy never thaws.
    const six = Array.from({ length: 6 }, () => offence(0));
    const outlaw = run(six);
    assert.equal(outlaw.world.civilizations[0].relation, "Enemy");
    assert.equal(outlaw.world.civilizations[0].enemySince, 0);
    assert.equal(
        run([hour], outlaw.world).world.civilizations[0].relation,
        "Enemy"
    );
    const thawed = run([hour, hour], outlaw.world);
    // B followed A down twice on their Ally edge: a propagated step to Enemy
    // stamps its clock too, so it thaws with A.
    assert.deepEqual(thawed.changes, [
        { civilization: 0, from: "Enemy", to: "Neutral" },
        { civilization: 1, from: "Enemy", to: "Neutral" },
    ]);
    assert.equal(
        run([hour, offence(0), hour], outlaw.world).world.civilizations[0]
            .relation,
        "Enemy",
        "an offence while Enemy by events restarts the decay"
    );
    assert.equal(
        run([hour, hour, hour]).world.civilizations[2].relation,
        "Enemy",
        "a seeded Enemy never decays"
    );

    // A fine returns an Enemy to Neutral, clears its offences and moves no
    // neighbour.
    const fined = run([offence(2), { kind: "settle", civilization: 2 }]);
    assert.deepEqual(fined.changes, [
        { civilization: 2, from: "Enemy", to: "Neutral" },
    ]);
    assert.deepEqual(fined.world.civilizations[2].offences, []);
    assert.deepEqual(relations(fined.world), ["Ally", "Ally", "Neutral"]);
}

// ---- crafting-tree --------------------------------------------------------

// The tree scope's recipes, items and recipe openers are the generated base
// content.
{
    const RECIPES = "assets/base/recipes/base.nova";
    const ITEMS = "assets/base/items/base.nova";
    const RESEARCH = "assets/base/research/base.nova";
    const opened = new Set(
        [
            ...readFileSync(join(REPO, RESEARCH), "utf8").matchAll(
                /unlock_recipe\(([\w/]+)\)/g
            ),
        ].map((hit) => hit[1])
    );
    const lines = (block: string): string[] =>
        (block.match(/\{\n([\s\S]*?)\n {2}\}/) ?? [])[1]
            ?.split("\n")
            .map((line) => line.trim()) ?? [];
    const authored: CraftRecipe[] = [...novaDecls(RECIPES, "recipe")]
        .filter(([, body]) => /^ {4}item /m.test(body))
        .map(([id, body]) => {
            const inputs = lines(body.slice(body.indexOf("inputs {"))).map(
                (line): [string, number] => {
                    const [item, count] = line.split(" = ");
                    return [item, Number(count)];
                }
            );
            const output = body.match(/^ {4}item ([\w/]+) = (\d+)/m);
            return {
                id,
                inputs,
                output: [output[1], Number(output[2])],
                secs: Number(
                    (body.match(/^ {2}duration = ([\d.]+)s/m) ?? [])[1]
                ),
                gated: opened.has(id),
            };
        });
    assert.deepEqual(CRAFT_RECIPES, authored);
    const items = novaDecls(ITEMS, "item");
    const category = (nova: string) => nova[0].toUpperCase() + nova.slice(1);
    for (const [id, item] of Object.entries(CRAFT_ITEMS)) {
        const body = items.get(id);
        assert.ok(body, `${id} is a base item`);
        assert.equal(
            item.name,
            (body.match(/^ {2}name = "([^"]+)"/m) ?? [])[1]
        );
        assert.equal(
            item.category,
            category((body.match(/^ {2}category = (\w+)/m) ?? [])[1] ?? ""),
            `${id} category`
        );
    }
    for (const recipe of CRAFT_RECIPES)
        for (const [item] of [...recipe.inputs, recipe.output])
            assert.ok(CRAFT_ITEMS[item], `${item} is named`);
}

// A torpedo from ore plans 10 merged steps at a T2 station, one per recipe,
// each after the steps that make its inputs; at a T1 station its row is dim.
{
    const torpedo = craftChain("base/Torpedo", 1);
    assert.equal(torpedo.steps.length, 10);
    const ran = new Set<string>();
    for (const step of torpedo.steps) {
        for (const [item] of step.recipe.inputs)
            if (CRAFT_RECIPES.some((recipe) => recipe.output[0] === item))
                assert.ok(
                    ran.has(item),
                    `${item} runs before ${step.recipe.id}`
                );
        ran.add(step.recipe.output[0]);
    }
    const torpedoRecipe = torpedo.steps[torpedo.steps.length - 1].recipe;
    assert.equal(torpedoRecipe.id, "base/torpedo");
    assert.deepEqual(torpedo.raw, [
        ["base/IronOre", 14],
        ["base/CarbonOre", 10],
        ["base/StoneOre", 6],
        ["base/WaterIce", 2],
    ]);
    // Without its node a torpedo runs only at a station of its tier; with
    // it, on board anywhere for no fee.
    assert.equal(
        craftModeAt(torpedoRecipe, "researched_station", false),
        "station"
    );
    assert.equal(craftModeAt(torpedoRecipe, "locked_station", false), null);
    assert.equal(craftModeAt(torpedoRecipe, "ship", false), null);
    assert.equal(craftModeAt(torpedoRecipe, "ship", true), "ship");
    assert.equal(
        craftModeAt(torpedoRecipe, "researched_station", true),
        "ship"
    );
    // Iron plate runs on board with no node; the frame needs its node on
    // board, else a station fee: 3 batches at 2 cr.
    const frame = craftChain("base/Frame", 3);
    assert.deepEqual(
        frame.steps.map((step) => [step.recipe.id, step.batches]),
        [
            ["base/iron_plate", 6],
            ["base/frame", 3],
        ]
    );
    assert.equal(craftModeAt(frame.steps[0].recipe, "ship", false), "ship");
    assert.equal(craftModeAt(frame.steps[1].recipe, "ship", false), null);
    assert.equal(
        craftModeAt(frame.steps[1].recipe, "researched_station", false),
        "station"
    );
    // Rounds come 40 a batch: one batch takes one plate and one graphite.
    assert.deepEqual(craftChain("base/PdcRound", 1).raw, [
        ["base/IronOre", 2],
        ["base/CarbonOre", 2],
    ]);
}

// ---- craft-chain ----------------------------------------------------------

// The section recipes, research nodes, part prices and start hulls are the
// generated base content.
{
    const lines = (body: string, open: string): string[] =>
        (body.slice(body.indexOf(open)).match(/\{\n([\s\S]*?)\n {2}\}/) ??
            [])[1]
            ?.split("\n")
            .map((line) => line.trim()) ?? [];
    const sectionNames = novaDecls("assets/base/sections/base.nova", "section");
    const authored = [...novaDecls("assets/base/recipes/base.nova", "recipe")]
        .filter(([, body]) => /^ {4}section /m.test(body))
        .map(([id, body]) => {
            const section = (body.match(/^ {4}section ([\w/]+) = 1/m) ?? [])[1];
            return {
                id,
                section,
                name: (sectionNames
                    .get(section)
                    ?.match(/^ {2}name = "([^"]+)"/m) ?? [])[1],
                parts: lines(body, "inputs {").map((line): [string, number] => {
                    const [item, count] = line.split(" = ");
                    return [item, Number(count)];
                }),
            };
        });
    assert.deepEqual(SECTION_RECIPES, authored);
    const nodes = [
        ...novaDecls("assets/base/research/base.nova", "research"),
    ].map(([id, body]) => ({
        id,
        name: (body.match(/^ {2}name = "([^"]+)"/m) ?? [])[1],
        needs: ((body.match(/^ {2}needs = \[([^\]]*)\]/m) ?? [])[1] ?? "")
            .split(",")
            .map((need) => need.trim())
            .filter(Boolean),
        cost: [
            ...body.matchAll(/^ {4}(\d+) x ([\w/]+) duration ([\d.]+)s/gm),
        ].map((hit) => ({
            item: hit[2],
            count: Number(hit[1]),
            secs: Number(hit[3]),
        })),
        opens: [...body.matchAll(/unlock_recipe\(([\w/]+)\)/g)].map(
            (hit) => hit[1]
        ),
        repeats: /^ {2}repeats = true/m.test(body),
    }));
    assert.deepEqual(RESEARCH_NODES, nodes);
    const items = novaDecls("assets/base/items/base.nova", "item");
    for (const [item, cr] of Object.entries(PART_TARGET_CR))
        assert.equal(
            cr,
            Number(
                (items.get(item)?.match(/^ {2}target_price_cr = (\d+)/m) ??
                    [])[1]
            ),
            `${item} target price`
        );
    const ships = novaDecls("assets/base/ships/base.nova", "ship");
    for (const hull of START_HULLS) {
        const body = ships.get(hull.id) ?? "";
        const counts = new Map<string, number>();
        for (const hit of body.matchAll(/section = ([\w/]+)/g))
            counts.set(hit[1], (counts.get(hit[1]) ?? 0) + 1);
        assert.deepEqual(hull.sections, [...counts.entries()], hull.id);
    }
}

// A PDC Turret (Kinetic) from rock: the queue the game plans for its parts
// (frame, then mechanisms, then panel, each after the steps that feed it),
// 21 ore and 102 s, behind Point Defence, Structural parts and Gear parts.
{
    const turret = SECTION_RECIPES.find(
        (s) => s.id === "base/assemble_pdc_kinetic_turret_section"
    );
    assert.ok(turret);
    const plan = sectionPlan(turret);
    assert.deepEqual(
        plan.parts.steps.map((step) => [step.recipe.id, step.batches]),
        [
            ["base/iron_plate", 7],
            ["base/frame", 1],
            ["base/graphite", 2],
            ["base/mechanism", 2],
            ["base/water", 1],
            ["base/ceramic", 1],
            ["base/panel", 1],
        ]
    );
    assert.deepEqual(plan.parts.raw, [
        ["base/IronOre", 14],
        ["base/CarbonOre", 4],
        ["base/StoneOre", 2],
        ["base/WaterIce", 1],
    ]);
    assert.equal(plan.parts.secs, 102);
    assert.deepEqual(
        plan.research.map((node) => node.id),
        ["base/pdc_ammo", "base/structural_parts", "base/gear_parts"]
    );
    assert.deepEqual(plan.packs, [["base/ResearchPack", 26]]);
    assert.equal(plan.researchSecs, 520);
    // An asked recipe that also feeds a later ask merges into one step.
    const frame = CRAFT_RECIPES.find((r) => r.id === "base/frame");
    const plate = CRAFT_RECIPES.find((r) => r.id === "base/iron_plate");
    assert.ok(frame && plate);
    assert.deepEqual(
        craftQueue([
            [frame, 1],
            [plate, 3],
        ]).steps.map((step) => [step.recipe.id, step.batches]),
        [
            ["base/iron_plate", 5],
            ["base/frame", 1],
        ]
    );
}

// ---- material-craft -------------------------------------------------------

// The five materials open from the start, and what one Craft queues: a held
// input is taken, a missing one is crafted first, and short ore refuses.
{
    assert.deepEqual(
        FREE_MATERIALS.map((recipe) => recipe.id),
        [
            "base/iron_plate",
            "base/graphite",
            "base/water",
            "base/ceramic",
            "base/silicon",
        ]
    );
    const ceramic = FREE_MATERIALS[3];
    const queued = (hold: [string, number][]) =>
        materialSteps(ceramic, new Map(hold))?.map((step) => [
            step.recipe.id,
            step.batches,
            step.takes,
        ]) ?? null;
    assert.deepEqual(
        queued([
            ["base/StoneOre", 2],
            ["base/Water", 1],
            ["base/WaterIce", 1],
        ]),
        [
            [
                "base/ceramic",
                1,
                [
                    ["base/StoneOre", 2],
                    ["base/Water", 1],
                ],
            ],
        ]
    );
    assert.deepEqual(
        queued([
            ["base/StoneOre", 2],
            ["base/WaterIce", 1],
        ]),
        [
            ["base/water", 1, [["base/WaterIce", 1]]],
            ["base/ceramic", 1, [["base/StoneOre", 2]]],
        ]
    );
    assert.equal(queued([["base/StoneOre", 2]]), null);
    assert.equal(
        queued([
            ["base/StoneOre", 1],
            ["base/Water", 1],
        ]),
        null
    );
}

// ---- station-pane ---------------------------------------------------------

// Slots 2 to 4 cost the authored prices, and each after 10,000 cr more; a
// run costs 2% of the hull price, rounded; a short balance idles the worker
// with one notice and charges it nothing.
{
    assert.deepEqual(
        [1, 2, 3, 4, 5, 6].map(nextSlotPriceCr),
        [10_000, 15_000, 25_000, 35_000, 45_000, 55_000]
    );
    const tug = START_HULLS.find((hull) => hull.id === "base/mining_tug");
    assert.ok(tug);
    assert.equal(hullPriceCr(tug), 3497);
    assert.equal(runFeeCr(3497), 70);
    assert.equal(runFeeCr(5000), 100);
    const result = startRuns(
        150,
        [
            { name: "Tug", fee: 70, pays: true },
            { name: "Hauler", fee: 100, pays: true },
            { name: "Trader", fee: 90, pays: false },
        ],
        "Home"
    );
    assert.equal(result.balance, 80);
    assert.deepEqual(result.idle, [1]);
    assert.deepEqual(result.notices, ["HAULER IDLE: HOME CANNOT PAY 100 CR"]);
}

// ---- advancement-gates ----------------------------------------------------

// The chart shows historical 0.18.0 gates over the civilization curve.
{
    const CIVILIZATIONS = "crates/nova_world_base/src/civilizations.rs";
    const rustKm = (name: string): number =>
        Number(
            rustSays(
                CIVILIZATIONS,
                new RegExp(`const ${name}: Meters = Meters\\(([\\d_.]+)\\);`)
            ).replace(/_/g, "")
        ) / 1000;
    assert.equal(ADVANCEMENT_SATURATION_KM, rustKm("ADVANCEMENT_SATURATION"));
    assert.equal(CIVILIZATION_LATTICE_KM, rustKm("CIVILIZATION_LATTICE"));
    assert.equal(CIVILIZATION_JITTER_KM, rustKm("CIVILIZATION_JITTER"));
    assert.equal(INFLUENCE_REACH_KM, rustKm("INFLUENCE_REACH"));
    assert.equal(
        ADVANCEMENT_VARIATION,
        rustNumber(
            CIVILIZATIONS,
            /const ADVANCEMENT_VARIATION: f32 = ([\d.]+);/
        )
    );
    // The start looks one lattice step out on each axis: start.rs.
    assert.equal(
        rustNumber(
            "crates/nova_world_base/src/start.rs",
            /const START_CIVILIZATION_SEARCH: i32 = (\d+);/
        ),
        1
    );
    assert.equal(Math.round(START_BLOCK_KM), 485);
    assert.equal(ADVANCEMENT_GATES[0].advancement, V0180_REFINE_ADVANCEMENT);
}

// The curve reads the ring table of civilizations.rs
// `advancement_reads_the_ring_table_and_varies_by_a_tenth_of_its_curve`.
{
    const table: [number, number][] = [
        [1 * CIVILIZATION_LATTICE_KM, 0.01],
        [2 * CIVILIZATION_LATTICE_KM, 0.04],
        [3 * CIVILIZATION_LATTICE_KM, 0.09],
        [4 * CIVILIZATION_LATTICE_KM, 0.15],
        [2000, 0.5],
        [3000, 0.84],
        [4000, 1.0],
    ];
    for (const [km, expected] of table) {
        assert.equal(
            Math.round(advancementCurve(km) * 100) / 100,
            expected,
            `${km} km reads ${advancementCurve(km)}`
        );
    }
    assert.equal(advancementCurve(0), 0);
    assert.equal(advancementCurve(9000), 1, "the curve saturates");
    // A civilization varies by a tenth of its own curve value, never past 1.
    const band = advancementBand(2000);
    assert.ok(Math.abs(band.low - 0.45) < 1e-9 && band.high - 0.55 < 1e-9);
    assert.equal(advancementBand(4000).high, 1);
    assert.ok(
        Math.abs(advancementCurve(advancementRadiusKm(0.25)) - 0.25) < 1e-6
    );
    // The start block reads under every v0.18.0 gate, whatever the offset.
    for (const gate of ADVANCEMENT_GATES)
        assert.equal(gateReach(START_BLOCK_KM, gate.advancement), "None");
    // A gate opens to some civilizations first, then to all of them.
    const first = advancementRadiusKm(V0180_REFINE_ADVANCEMENT / 1.1);
    const every = advancementRadiusKm(V0180_REFINE_ADVANCEMENT / 0.9);
    assert.equal(gateReach(first - 1, V0180_REFINE_ADVANCEMENT), "None");
    assert.equal(gateReach(first + 1, V0180_REFINE_ADVANCEMENT), "Some");
    assert.equal(gateReach(every - 1, V0180_REFINE_ADVANCEMENT), "Some");
    assert.equal(gateReach(every + 1, V0180_REFINE_ADVANCEMENT), "All");
    assert.equal(gateReach(4000, 0.6), "All");
}

// ---- key-row --------------------------------------------------------------

// The key row scope's verbs, order, layout and default sources are the
// game's.
{
    const DOCK = "crates/nova_hud/src/keybind_dock.rs";
    const SHIP = "crates/nova_ship/src/input/bindings.rs";
    const INTERFACE = "crates/nova_hud/src/interface_bindings.rs";
    const verbs = rustSays(
        DOCK,
        /pub const DOCK_VERBS: \[&str; \d+\] = \[([\s\S]*?)\];/
    );
    // The camera chips are on the row only while a lesson names them, so the
    // flight row this scope draws has none.
    const HINTS = "crates/nova_ship/src/input/player/hints.rs";
    rustSays(
        HINTS,
        /look: VerbHint \{\s*key: label\("(camera_rotate)"\),\s*available: rig_exists,\s*\.\.default\(\)/
    );
    rustSays(
        HINTS,
        /free_look: VerbHint \{\s*key: label\("(free_look)"\),\s*available: rig_exists,\s*\.\.default\(\)/
    );
    assert.deepEqual(
        KEY_ROW_VERBS.map((entry) => entry.verb),
        [...verbs.matchAll(/"([^"]+)"/g)]
            .map((hit) => hit[1])
            .filter((verb) => verb !== "LOOK" && verb !== "FREE LOOK")
    );
    // One centred row that wraps upward: the dock node's own layout.
    assert.deepEqual(KEY_ROW_LAYOUT, {
        justify: rustSays(DOCK, /justify_content: JustifyContent::(\w+),/),
        wrap: rustSays(DOCK, /flex_wrap: FlexWrap::(\w+),/),
        gapPx: rustPx(DOCK, "DOCK_CHIP_GAP_PX"),
        sidePx: rustPx(DOCK, "DOCK_SIDE_PX"),
    });
    for (const gap of ["column_gap", "row_gap"]) {
        rustSays(DOCK, new RegExp(`(${gap}): Val::Px\\(DOCK_CHIP_GAP_PX\\)`));
    }
    rustSays(DOCK, /(padding): UiRect::horizontal\(Val::Px\(DOCK_SIDE_PX\)\)/);

    // The first desk source and the first pad source an action declares.
    const action = (name: string): { desk: string; pad?: string } => {
        const rel = name === "interface_toggle" ? INTERFACE : SHIP;
        const body = rustSays(
            rel,
            new RegExp(
                `ActionBinding::new\\("${name}",([\\s\\S]*?)(?=ActionBinding::new|\\n    \\])`
            )
        );
        return {
            desk: /(?:KeyCode|MouseButton)::(\w+)/.exec(body)?.[1] ?? "",
            pad: /GamepadButton::(\w+)/.exec(body)?.[1],
        };
    };
    // The desk source and the pad source of a section class's default.
    const section = (name: string): { desk: string; pad?: string } => {
        if (name === "Mining") {
            return {
                desk: rustSays(
                    SHIP,
                    /pub const MINING_KEYS: \[KeyCode; \d+\] = \[KeyCode::(\w+)/
                ),
                pad: rustSays(
                    SHIP,
                    /vec!\[key, GamepadButton::(\w+)\.into\(\)\]/
                ),
            };
        }
        const pair = new RegExp(
            `SectionClass::${name} => vec!\\[\\s*(?:KeyCode|MouseButton)::` +
                "(\\w+)\\.into\\(\\),\\s*GamepadButton::(\\w+)\\.into\\(\\)"
        );
        const at = (index: number): string =>
            rustSays(
                SHIP,
                new RegExp(
                    pair.source.replace(
                        index === 0 ? "GamepadButton::(\\w+)" : "::(\\w+)",
                        index === 0 ? "GamepadButton::\\w+" : "::\\w+"
                    )
                )
            );
        return { desk: at(0), pad: at(1) };
    };
    const rcs = action("rcs_modifier").pad;
    for (const { verb, from, desk, pair, pad } of KEY_ROW_VERBS) {
        const game = /^[a-z]/.test(from) ? action(from) : section(from);
        assert.equal(desk, game.desk, `${verb} desk source`);
        // DOCK and HELM hold no pad button: the chord is RCS plus the
        // button of the verb each rides.
        const rides = { DOCK: "autopilot_goto", HELM: "autopilot_orbit" }[verb];
        if (pair) {
            // A split verb holds no pad button on either key.
            const second = action(pair.from);
            assert.equal(pair.desk, second.desk, `${verb} second desk source`);
            assert.equal(game.pad, undefined, `${verb} has no pad button`);
            assert.equal(second.pad, undefined, `${verb} has no pad button`);
            assert.deepEqual(pad, []);
        } else if (rides) {
            assert.equal(game.pad, undefined, `${verb} has no pad button`);
            assert.deepEqual(pad, [rcs, action(rides).pad]);
        } else {
            assert.deepEqual(pad, [game.pad], `${verb} pad source`);
        }
    }
}

// The row's rules, on the cases the post names.
{
    const cold = {
        pad: false,
        lock: "None" as const,
        well: false,
        armed: true,
        weaponsHot: false,
        mining: false,
    };
    const row = (context: Parameters<typeof keyRowChips>[0]): string =>
        keyRowChips(context)
            .map(
                (chip) =>
                    chip.verb +
                    { Dim: "-", Available: "", Hot: "+" }[chip.state]
            )
            .join(" ");
    assert.equal(row(cold), "INTERFACE DRIVE ROLL STOP RCS RADAR AIM");
    assert.equal(
        row({ ...cold, armed: false }),
        "INTERFACE DRIVE ROLL STOP RCS RADAR"
    );
    // The post's fullest row: a lock with a port out of reach, a gravity
    // well, a mining beam and hot weapons.
    assert.equal(
        row({
            ...cold,
            lock: "PortFar",
            well: true,
            mining: true,
            weaponsHot: true,
        }),
        "INTERFACE DRIVE ROLL STOP RCS RADAR GOTO ORBIT DOCK- MINE AIM+ FIRE " +
            "TORPEDO RAILGUN"
    );
    assert.equal(
        row({ ...cold, lock: "PortReady" }),
        "INTERFACE DRIVE ROLL STOP RCS RADAR GOTO DOCK AIM"
    );
    // A held hull flies nothing; HELM takes the pair from a ship, never
    // from a living station.
    assert.equal(
        row({ ...cold, lock: "DockedShip", well: true }),
        "INTERFACE DRIVE- ROLL- STOP- RCS- RADAR ORBIT- DOCK+ HELM AIM"
    );
    assert.equal(
        row({ ...cold, lock: "DockedHeld", well: true }),
        "INTERFACE DRIVE ROLL STOP RCS RADAR ORBIT DOCK+ HELM+ AIM"
    );
    assert.equal(
        row({ ...cold, lock: "DockedStation" }),
        "INTERFACE DRIVE- ROLL- STOP- RCS- RADAR DOCK+ HELM- AIM"
    );
    // On a pad DOCK and HELM draw two caps.
    const pad = keyRowChips({ ...cold, pad: true, lock: "DockedShip" });
    assert.deepEqual(pad.find((chip) => chip.verb === "DOCK")?.caps, [
        "L3",
        "Y",
    ]);
    assert.deepEqual(pad.find((chip) => chip.verb === "HELM")?.caps, [
        "L3",
        "A",
    ]);
    assert.deepEqual(
        keyRowChips(cold).map((chip) => chip.caps[0]),
        ["Tab", "W", "Q", "X", "Shift", "Ctrl", "RMB"]
    );
    // ROLL draws Q then E, and keeps its keys on a pad.
    for (const context of [cold, { ...cold, pad: true }]) {
        assert.deepEqual(
            keyRowChips(context).find((chip) => chip.verb === "ROLL")?.caps,
            ["Q", "E"]
        );
    }
}

// ---- sound-levels ---------------------------------------------------------

// The sound scope's rows are the game's balance table, row for row.
{
    const CATEGORY = "crates/nova_sound/src/category.rs";
    const table = readFileSync(join(REPO, CATEGORY), "utf8");
    const rows = [
        ...table.matchAll(
            /Self::(\w+) => row\((Effect|Ui), (-?[\d.]+), ([\d_.]+), ([\d_.]+), \d+, [\d.]+, \d+, (?:None|Some\(\((-?[\d.]+), (-?[\d.]+)\)\))\)/g
        ),
    ].map((hit) => ({
        category: hit[1],
        bus: hit[2],
        levelDb: Number(hit[3]),
        referenceM: Number(hit[4].replace(/_/g, "")),
        maxM: Number(hit[5].replace(/_/g, "")),
        loopDb: hit[6] === undefined ? null : [Number(hit[6]), Number(hit[7])],
    }));
    assert.equal(rows.length, 30, `${CATEGORY}: the table has 30 rows`);
    assert.deepEqual(
        SOUND_ROWS.map(
            ({ category, bus, levelDb, referenceM, maxM, loopDb }) => ({
                category,
                bus,
                levelDb,
                referenceM,
                maxM,
                loopDb,
            })
        ),
        rows
    );
    assert.equal(
        SOUND_FADE_OUT_SHARE,
        rustNumber(CATEGORY, /const FADE_OUT_SHARE: f32 = ([\d.]+);/)
    );
    assert.equal(
        SOUND_LOUDNESS_TARGET_LUFS,
        rustNumber(
            "crates/nova_sound/src/loudness.rs",
            /pub const LOUDNESS_TARGET_LUFS: f32 = (-?[\d.]+);/
        )
    );
}

// The fade is the game's `distance_fade`: full inside the reference, then
// reference / distance, eased to silence over the last quarter before max.
{
    const weapon = SOUND_ROWS.find((row) => row.category === "Weapon");
    assert.ok(weapon);
    assert.equal(soundFade(weapon, 0), 1);
    assert.equal(soundFade(weapon, 200), 1);
    assert.ok(Math.abs(soundFade(weapon, 400) - 0.5) < 1e-9);
    assert.ok(Math.abs(soundFade(weapon, 800) - 0.25) < 1e-9);
    assert.ok(Math.abs(soundFade(weapon, 2250) - 200 / 2250) < 1e-9);
    assert.ok(soundFade(weapon, 2970) > 0);
    assert.ok(soundFade(weapon, 2970) < 0.01 * soundFade(weapon, 2250));
    assert.equal(soundFade(weapon, 3000), 0);
    assert.equal(soundLevelDb(weapon, 3000), null);
    assert.ok(
        Math.abs((soundLevelDb(weapon, 400) ?? 0) - (-14 - 6.0206)) < 1e-3
    );
    const click = SOUND_ROWS.find((row) => row.category === "UiClick");
    assert.ok(click);
    assert.equal(soundLevelDb(click, 9000), -14, "an interface row is flat");
}

// eslint-disable-next-line no-console
console.log("widgets: the v0.13.0 scopes follow the game's rules");
