//! The point-defense mounts: one gun, four prototypes.
//!
//! The shipped PDCs share the mount box, the magazine and the ballistics, and
//! differ in exactly two authored things - the art assembly with its per-muzzle
//! cadence, and the round's damage type and per-hit damage. One builder
//! ([`pdc_turret_prototype`]) is what keeps the comparison honest.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use crate::base_content::{
    assets::BaseContentAssets,
    items::PDC_ROUND,
    sections::{PDC_KINETIC_TURRET_SECTION_ID, PDC_PIERCE_TURRET_SECTION_ID},
};

/// Armoured weapon mount: shrugs off more than the mid baseline. The HEALTH
/// half of "variable damage by section type"; the other half is
/// `nova_gameplay::damage`'s resistance table.
pub(super) const TURRET_BASE_HEALTH: f32 = 130.0;

// Authored per-hit Kinetic damage of the shared PDC. A point-defense profile:
// LOW per-hit, HIGH rate (100 rounds/s). At 4.0 the PDC does ~400 DPS, and a
// 60-HP light section takes 15 rounds (~0.15 s of fire), so a burst visibly
// chips it down rather than destroying it in one hit. The low per-hit is also
// what keeps ship TTK long enough to read as point defense.
//
// Rock is NOT priced here. An asteroid has no health pool since the carve pass:
// its durability is the material left in it, priced at `DAMAGE_PER_UNIT_VOLUME`
// (nova_gameplay::integrity::carve), which is calibrated AGAINST this number.
// Moving this moves every rock's time-to-kill with it.
//
// Every craft mounts this one gun, so this number is the whole gunnery curve:
// a lighter craft is made weaker by its HULL and its mount's health, not by a
// second, softer turret prototype.
const KINETIC_PDC_BULLET_DAMAGE: f32 = 4.0;

/// The joint the `StowLift` track drives, and the node prefix the `StowDoors`
/// track drives. Builder and test read the same names, so a renamed joint or
/// lid fails loudly.
const STOW_LIFT_JOINT_NAME: &str = "stow_lift";
const STOW_LID_NODE_PREFIX: &str = "stow_lid_";

/// The two authoring-owned mount ids. Both single mounts are named by the
/// generator, so their ids come from `nova_ship` instead. The waystation
/// builds the twin kinetic mount, so the stations builder names it.
pub(crate) const PDC_TWIN_KINETIC_TURRET_SECTION_ID: &str = "base/pdc_twin_kinetic_turret_section";
const PDC_TWIN_PIERCE_TURRET_SECTION_ID: &str = "base/pdc_twin_pierce_turret_section";

/// Authored per-hit damage of the Pierce PDC: HALF the Kinetic one.
///
/// The trade the two guns exist to show. A penetrator deals this to every layer
/// it rakes through and its damage never depletes, so against one thin target it
/// is strictly worse (2 vs 4, and it cannot ride the Kinetic speed curve to 8),
/// while a rake through three sections puts 6 into a ship the slug could only
/// put 4 into. Half is a round number, not a measured one - the first knob to
/// turn once the two are flown side by side.
const PIERCE_PDC_BULLET_DAMAGE: f32 = KINETIC_PDC_BULLET_DAMAGE * 0.5;

/// The gatling PDC's cadence, rounds per second out of its one muzzle. The
/// whole gunnery curve prices itself against this number (see
/// `KINETIC_PDC_BULLET_DAMAGE`).
const GATLING_FIRE_RATE: f32 = 100.0;

/// The twin PDC's cadence PER MUZZLE: half the gatling's, so its two streams
/// spend the shared magazine at the same total rate and the two mounts stay
/// the same gun in DPS terms. What the twin buys is coverage - two offset
/// streams walking onto a target - not more damage.
/// `the_twin_mount_splits_the_same_total_rate_across_two_muzzles` pins the
/// relation so a retune of one mount cannot silently outgun the other.
const TWIN_FIRE_RATE: f32 = GATLING_FIRE_RATE * 0.5;

/// Side of the shared PDC turret's mount box - and the scale its art is
/// assembled at, which is the point of having one number: the collider, the
/// sockets and the gun agree, instead of a unit-cube turret balanced on a small
/// box. Turret art is drawn against the unit cube, so the scale IS the size.
///
/// Half a section: a weapon mount SITS ON a hull face and leaves room to aim at
/// the rest of it, where a unit-cube turret replaces the face outright.
const PDC_TURRET_SIZE: f32 = 0.5;

/// How far a shipped turret's pitch hinge may DEPRESS below level (10 deg).
/// Every shipped mount sits ON a hull, so a deeper floor only swings the barrel
/// back across its own ship.
const TURRET_DEPRESSION_LIMIT: f32 = std::f32::consts::PI / 18.0;

/// The size the turret art was drawn at: one whole section cube. A tree
/// assembled at this scale needs no art transform on its unit-drawn parts
/// (the stow elevator's platform placement is authored at every scale, and
/// the housing is final-size art - see `TurretArt`).
const UNIT_TURRET_SCALE: f32 = 1.0;

/// One mount's authored geometry: the meshed parts and where each joint
/// stands, in unit-turret space. Turret parts are generated around their own
/// joint origins (`scripts/gen-section-parts.py`), so these offsets ARE the
/// assembly - the section gallery example poses candidates with the same
/// numbers, which is how they were read off in the first place.
struct TurretArt<'a> {
    /// The stow housing the assembly sinks into, worn by the fixed base
    /// joint. Sized to the host hull CELL it bolts onto (a 1x1 footprint,
    /// 0.5 tall, base on the joint origin), not to the mount, so unlike the
    /// unit-drawn parts it never takes the tree's scale transform; a
    /// differently sized mount authors its own housing.
    housing_mesh: &'a AssetRef<WorldAsset>,
    yaw_mesh: &'a AssetRef<WorldAsset>,
    pitch_mesh: &'a AssetRef<WorldAsset>,
    barrel_mesh: &'a AssetRef<WorldAsset>,
    /// The yaw turntable, raised so the pitch hinge clears the housing deck
    /// and the barrel sweeps above the lids (deployed pose).
    yaw_at: Vec3,
    /// The pitch hinge, above the turntable.
    pitch_at: Vec3,
    /// The barrel root, off the hinge.
    barrel_at: Vec3,
    /// One fire point per barrel, each just past its own tip. Every muzzle
    /// fires: the engine keeps a cadence timer and a bearing gate per muzzle
    /// over the section's one magazine, so a second entry here IS the
    /// double stream.
    muzzles_at: &'a [Vec3],
}

/// The barrel id a single-barrel mount answers to.
pub const MUZZLE_MAIN: &str = "main";
/// The port barrel of a multi-barrel mount.
pub const MUZZLE_LEFT: &str = "left";
/// The starboard barrel of a multi-barrel mount.
pub const MUZZLE_RIGHT: &str = "right";

/// The gatling's one fire point, just past its barrel tip (the barrel part
/// reaches z -0.9 from its root).
const GATLING_MUZZLES: [Vec3; 1] = [Vec3::new(0.0, 0.0, -0.95)];

/// The twin's two fire points, one past each tube of the barrel block.
const TWIN_MUZZLES: [Vec3; 2] = [Vec3::new(0.12, 0.0, -0.95), Vec3::new(-0.12, 0.0, -0.95)];

/// The gatling mount, the default PDC: one rotary barrel cluster, one muzzle.
fn gatling_art(meshes: &BaseContentAssets) -> TurretArt<'_> {
    TurretArt {
        housing_mesh: &meshes.turret_housing,
        yaw_mesh: &meshes.turret_yaw,
        pitch_mesh: &meshes.turret_pitch,
        barrel_mesh: &meshes.turret_barrel,
        // Raised for the stow housing: the turntable head sits proud of the
        // deck (hole half-width 0.24 clears the 0.21 assembly radius) and
        // the pitch hinge lands 0.10 above the deck, so the level barrel
        // sweeps over the shut-lid plane and the -10 deg depression clears
        // the housing rim.
        yaw_at: Vec3::new(0.0, 0.8, 0.0),
        pitch_at: Vec3::new(0.0, 0.4, 0.0),
        barrel_at: Vec3::new(0.0, 0.02, -0.1),
        muzzles_at: &GATLING_MUZZLES,
    }
}

/// The twin mount: one barrel block carrying two tubes at x +-0.12, so two
/// muzzles - and two independent fire streams over the shared magazine.
fn twin_art(meshes: &BaseContentAssets) -> TurretArt<'_> {
    TurretArt {
        housing_mesh: &meshes.turret_housing,
        yaw_mesh: &meshes.turret_twin_yaw,
        pitch_mesh: &meshes.turret_twin_pitch,
        barrel_mesh: &meshes.turret_twin_barrel,
        // 0.05 unit lower than the gatling's raise: the twin's pitch sits
        // 0.45 up its pedestal, so both mounts land their pitch hinge at the
        // same 0.35 above the section origin - one housing, one deck
        // clearance, one stow sink for the pair.
        yaw_at: Vec3::new(0.0, 0.75, 0.0),
        pitch_at: Vec3::new(0.0, 0.45, 0.0),
        barrel_at: Vec3::new(0.0, 0.0, -0.2),
        muzzles_at: &TWIN_MUZZLES,
    }
}

/// Build a turret's kinematic joint tree: base(fixed, on the mount face) ->
/// yaw(Y, meshed) -> pitch(X, meshed, -10..90 deg) -> barrel(fixed, meshed) ->
/// one muzzle leaf (fixed, fire point) per entry in `art.muzzles_at`.
/// `fire_rate` is per-muzzle.
///
/// `mount` is the section's own half-height, and it is a PARAMETER because the
/// base offset is where the turret STANDS: hardcoded at the unit cube's -0.5, a
/// turret on a shorter mount planted its base below its own bottom face and
/// sank into whatever it was bolted to.
///
/// `scale` resizes the WHOLE assembly. It multiplies every joint offset AND
/// rides on every joint's render-mesh transform, because those are two halves
/// of one answer: scaling the meshes alone leaves the parts spaced for the
/// unscaled size, and scaling the offsets alone leaves full-size art in a
/// smaller arrangement. It reaches the base plate too - that plate is a default
/// primitive a full unit across (see `insert_turret_joint_render`), so a turret
/// mounted on anything but a unit cube wore a hull-sized dinner plate.
///
/// Every shipped caller is a PDC, which passes its own half-size and its own
/// size: the mount, the sockets and the gun agree by construction.
/// The id one barrel answers to in a patch: a single-barrel mount is `main`,
/// and a multi-barrel mount names its tubes by the side they sit on. The id is
/// what content aims a [`MuzzleConfigPatch`] at, so it has to read like the
/// gun and stay put when the art moves.
fn muzzle_id(muzzles_at: &[Vec3], muzzle_at: Vec3) -> String {
    if muzzles_at.len() == 1 {
        return MUZZLE_MAIN.to_string();
    }
    if muzzle_at.x < 0.0 {
        MUZZLE_LEFT.to_string()
    } else {
        MUZZLE_RIGHT.to_string()
    }
}

fn turret_joint_tree(
    art_spec: &TurretArt<'_>,
    fire_rate: f32,
    mount: f32,
    scale: f32,
) -> TurretJoint {
    // Authored at unit size and multiplied through, so the numbers stay the
    // ones the art was drawn against and `TurretArt` is the one place to read
    // them.
    let at = |offset: Vec3| offset * scale;
    let art = (scale != UNIT_TURRET_SCALE).then(|| RenderMeshTransform {
        scale: Vec3::splat(scale),
        ..default()
    });
    let muzzles = art_spec
        .muzzles_at
        .iter()
        .map(|&muzzle_at| TurretJoint {
            name: None,
            offset: at(muzzle_at),
            axis: None,
            speed: std::f32::consts::PI,
            min: None,
            max: None,
            render_mesh: None,
            render_mesh_transform: None,
            muzzle: Some(MuzzleConfig {
                id: muzzle_id(art_spec.muzzles_at, muzzle_at),
                fire_rate,
                muzzle_effect: None,
            }),
            children: vec![],
        })
        .collect();

    // The elevator platform is the default joint primitive (a wide flat
    // disc) pressed into service: sized to ride inside the housing's 0.48
    // shaft mouth and lifted to sit just under the turntable, it reads as
    // the floor the assembly stands on and sinks with it.
    let platform = Some(RenderMeshTransform {
        position: Vec3::new(0.0, at(art_spec.yaw_at).y - 0.14 * scale, 0.0),
        scale: Vec3::splat(0.88 * scale),
        ..default()
    });

    TurretJoint {
        name: None,
        offset: Vec3::new(0.0, -mount, 0.0),
        axis: None,
        speed: std::f32::consts::PI,
        min: None,
        max: None,
        // The stow housing replaces the old default base plate. Authored at
        // the shipped mount size (see `TurretArt::housing_mesh`), so no art
        // transform rides it.
        render_mesh: Some(art_spec.housing_mesh.clone()),
        render_mesh_transform: None,
        muzzle: None,
        children: vec![TurretJoint {
            // The stow elevator: a fixed joint the `StowLift` track drives
            // by NAME (`SectionAnimation.node_prefix` resolves named joints
            // exactly like named scene nodes). Everything above it - yaw,
            // pitch, barrels, muzzles - rides it down into the housing.
            name: Some(STOW_LIFT_JOINT_NAME.to_string()),
            offset: Vec3::ZERO,
            axis: None,
            speed: std::f32::consts::PI,
            min: None,
            max: None,
            render_mesh: None,
            render_mesh_transform: platform,
            muzzle: None,
            children: vec![TurretJoint {
                name: None,
                offset: at(art_spec.yaw_at),
                axis: Some(Vec3::Y),
                speed: std::f32::consts::PI, // 180 degrees per second
                min: None,
                max: None,
                render_mesh: Some(art_spec.yaw_mesh.clone()),
                render_mesh_transform: art,
                muzzle: None,
                children: vec![TurretJoint {
                    name: None,
                    offset: at(art_spec.pitch_at),
                    axis: Some(Vec3::X),
                    speed: std::f32::consts::PI, // 180 degrees per second
                    // Depression floor: every shipped turret is HULL-MOUNTED, so a
                    // deep depression just aims the barrel into its own ship.
                    // 10 degrees is enough to reach a target slightly below the
                    // mount without the muzzle sweeping back across the
                    // bodywork. Elevation stays at 90: straight up is the
                    // point-defense arc.
                    min: Some(-TURRET_DEPRESSION_LIMIT),
                    max: Some(std::f32::consts::FRAC_PI_2),
                    render_mesh: Some(art_spec.pitch_mesh.clone()),
                    render_mesh_transform: art,
                    muzzle: None,
                    children: vec![TurretJoint {
                        name: None,
                        offset: at(art_spec.barrel_at),
                        axis: None,
                        speed: std::f32::consts::PI,
                        min: None,
                        max: None,
                        render_mesh: Some(art_spec.barrel_mesh.clone()),
                        render_mesh_transform: art,
                        muzzle: None,
                        children: muzzles,
                    }],
                }],
            }],
        }],
    }
}

/// How deep the stow lift sinks the assembly, in section units. Derived from
/// the tallest stowed column rather than from the art: the twin's straight-up
/// barrel tops out 0.925 above the section origin (pitch hinge +0.35, barrel
/// block and muzzle points 0.575 above it), and the shut lids' underside sits
/// at +0.21, so 0.8 parks the tallest tip at +0.125 with clearance. The
/// excess column length rides below the mount's base plate INTO the hull the
/// mount is bolted to - which is what stowing into the ship means.
const PDC_STOW_SINK: f32 = 0.8;

/// How far each lid half slides to seal the deck: from its parked centre at
/// +-0.37 to +-0.13, where the two 0.26-wide slabs meet over the 0.48 shaft
/// mouth. The left lid is authored mirror-rotated, so ONE signed travel
/// serves both (`SectionAnimationMotion::Translate` slides in each node's
/// own rest frame).
const PDC_STOW_LID_TRAVEL: f32 = 0.24;

/// The shared PDC stow tracks: the `stow_lift` elevator JOINT (code-built,
/// named in `turret_joint_tree`) and the `stow_lid_*` nodes modelled into
/// `pdc_housing.glb`. The turret's stow state machine sequences the two
/// cues; these author only WHAT moves and how fast.
///
/// Deploy fast, stow lazy - the close times are the combat-relevant ones
/// (1 = stowed is these tracks' travelled pose): a threat pops the lids in
/// 0.25 s and raises the gun in 0.35 s, while the fold-away runs at an
/// unhurried service pace nobody is waiting on.
fn pdc_stow_tracks() -> Vec<SectionAnimation> {
    vec![
        SectionAnimation {
            cue: SectionAnimationCue::StowLift,
            node_prefix: STOW_LIFT_JOINT_NAME.to_string(),
            motion: SectionAnimationMotion::Translate {
                offset: Vec3::new(0.0, -PDC_STOW_SINK, 0.0),
            },
            open_seconds: 0.9,
            close_seconds: 0.35,
        },
        SectionAnimation {
            cue: SectionAnimationCue::StowDoors,
            node_prefix: STOW_LID_NODE_PREFIX.to_string(),
            motion: SectionAnimationMotion::Translate {
                offset: Vec3::new(-PDC_STOW_LID_TRAVEL, 0.0, 0.0),
            },
            open_seconds: 0.5,
            close_seconds: 0.25,
        },
    ]
}

/// One compact PDC prototype, parameterised on the MOUNT it wears and the
/// ROUND it loads.
///
/// The shipped PDCs share the mount box, the magazine and the ballistics, and
/// differ in exactly two authored things: the art assembly with its per-muzzle
/// cadence (gatling: one muzzle at full rate; twin: two muzzles at half), and
/// the round's type and per-hit damage. Sharing one builder is what keeps the
/// side-by-side comparison honest - a mount or cadence retune cannot drift one
/// copy against the other, so what the player feels is the punch-versus-rake
/// (or single-versus-twin-stream) difference and nothing else.
fn pdc_turret_prototype(
    meshes: &BaseContentAssets,
    art: &TurretArt<'_>,
    fire_rate: f32,
    // Per MOUNT and not per damage type: a kinetic and a pierce twin are the
    // same gun firing different ammunition.
    fire_sound: &AssetRef<AudioSource>,
    id: &str,
    name: &str,
    description: &str,
    bullet_kind: DamageType,
    bullet_damage: f32,
    // The lowest civilization advancement, in `[0, 1]`, that builds this
    // mount as a generated-ship part.
) -> SectionConfig {
    SectionConfig {
        base: BaseSectionConfig {
            id: id.to_string(),
            name: name.to_string(),
            description: description.to_string(),
            health: TURRET_BASE_HEALTH,
            density: 1.0,

            strip_yield: None,
            strip_keep: None,
            destroy_sound: Some(meshes.section_destroy_sound.clone()),
            // A turret is all function - the barrel has to point and the mount
            // has to turn - so it fails by sparking and never by losing a
            // piece of itself.
            damage_effects: DamageEffects(vec![DamageEffect::Cracks, DamageEffect::Sparks]),
            // A small box that sits ON a hull face instead of replacing one.
            // One prototype can therefore serve every mounting orientation.
            collider: Some(SectionCollider::Cuboid {
                size: Vec3::splat(PDC_TURRET_SIZE),
            }),
            // ONE socket, on the base plate. A turret is bolted down, not
            // stacked: the other five faces of the mount box are gun, and a
            // full `box_link_points` set offered them all as mating surfaces -
            // so the editor would stand a second turret on the first one's
            // barrel, or bolt a hull slab across its traverse. The base is
            // where `turret_joint_tree` plants the assembly (`-mount` on Y), so
            // it is the one face that is structure.
            link_points: vec![LinkPoint {
                id: "base".to_string(),
                position: Vec3::NEG_Y * (PDC_TURRET_SIZE * 0.5),
                normal: Vec3::NEG_Y,
            }],
            hide_in_editor: false,
            animations: pdc_stow_tracks(),
        },
        kind: SectionKind::Turret(TurretSectionConfig {
            ammo: PDC_ROUND.into(),
            root: turret_joint_tree(
                art,
                fire_rate,
                // The turret stands on THIS mount's face, not on a unit cube's,
                // and is assembled at THIS mount's size.
                PDC_TURRET_SIZE * 0.5,
                PDC_TURRET_SIZE,
            ),
            // Also the closing speed both curves read 1.0 at
            // (REFERENCE_CLOSING_SPEED), so a station-keeping duel with either
            // PDC lands exactly the authored per-hit below. Muzzle speed is
            // therefore NOT a range knob - moving it rebalances every weapon's
            // damage. Reach is bought with lifetime alone.
            muzzle_speed: MetersPerSecond(1_000.0),
            // 1,000 m/s x 2.0 s = 2.0 km of reach, the top of the intended
            // 1-2 km PDC band. Lifetime is the ONLY reach knob a
            // turret has, and it is read back by the AI fire gate and by the
            // balance audit's threat envelope: see AI_FIRE_RANGE_FACTOR
            // (nova_ship/src/input/ai/guns.rs) for the constants that move
            // with it.
            projectile_lifetime: 2.0,
            bullet_damage,
            bullet_kind,
            projectile_render_mesh: None,
            fire_sound: Some(fire_sound.clone()),
            dry_fire_sound: Some(meshes.turret_dry_fire_sound.clone()),
            // The housing uses `pdc_stow_tracks`, so every folding mount also
            // carries open and close audio.
            stow_open_sound: Some(meshes.turret_stow_open_sound.clone()),
            stow_close_sound: Some(meshes.turret_stow_close_sound.clone()),
            ammunition: AmmoCapacity::Limited(500),
            reload: ReloadConfig::Batch(SectionReloadConfig {
                delay: 3.0,
                amount: 200,
            }),
        }),
    }
}

/// The mount prototypes, in catalog order.
pub(super) fn prototypes(meshes: &BaseContentAssets) -> Vec<SectionConfig> {
    vec![
        pdc_turret_prototype(
            meshes,
            &gatling_art(meshes),
            GATLING_FIRE_RATE,
            &meshes.turret_fire_sound,
            PDC_KINETIC_TURRET_SECTION_ID,
            "PDC Turret (Kinetic)",
            "A compact point-defense mount that fits any hull face. Slugs: the \
             hardest single hit, harder still on a charge, and they stop at \
             anything they cannot destroy.",
            DamageType::Kinetic,
            KINETIC_PDC_BULLET_DAMAGE,
        ),
        pdc_turret_prototype(
            meshes,
            &gatling_art(meshes),
            GATLING_FIRE_RATE,
            &meshes.turret_fire_sound,
            PDC_PIERCE_TURRET_SECTION_ID,
            "PDC Turret (Pierce)",
            "The same mount firing penetrators. Half the damage per hit, dealt \
             to EVERY section the round rakes through - closing fast buys depth, \
             not damage. Worse against one thin target, better against a deep \
             one.",
            DamageType::Pierce,
            PIERCE_PDC_BULLET_DAMAGE,
        ),
        pdc_turret_prototype(
            meshes,
            &twin_art(meshes),
            TWIN_FIRE_RATE,
            &meshes.turret_twin_fire_sound,
            PDC_TWIN_KINETIC_TURRET_SECTION_ID,
            "Twin PDC Turret (Kinetic)",
            "The same slugs from a two-barrel mount. Each tube fires at half \
             the gatling's cadence, so the magazine drains no faster - the \
             trade is two offset streams instead of one dense one.",
            DamageType::Kinetic,
            KINETIC_PDC_BULLET_DAMAGE,
        ),
        pdc_turret_prototype(
            meshes,
            &twin_art(meshes),
            TWIN_FIRE_RATE,
            &meshes.turret_twin_fire_sound,
            PDC_TWIN_PIERCE_TURRET_SECTION_ID,
            "Twin PDC Turret (Pierce)",
            "Penetrators from the two-barrel mount: half per-hit damage dealt \
             through every layer, split across two offset streams at the same \
             total rate.",
            DamageType::Pierce,
            PIERCE_PDC_BULLET_DAMAGE,
        ),
    ]
}
