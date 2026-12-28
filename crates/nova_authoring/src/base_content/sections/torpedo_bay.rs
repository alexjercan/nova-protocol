//! The Serpent, Lance and Dart torpedo bays.

use bevy::prelude::*;
use nova_events::prelude::*;
use nova_ship::prelude::*;

use crate::base_content::{
    assets::BaseContentAssets, items::TORPEDO, sections::TORPEDO_SECTION_ID,
};

/// Torpedo bay: the mid durability baseline (`nova_gameplay::damage` scales a
/// hit by section class, and Kinetic is 1.0 against every class, so this is
/// what a generalist round meets).
pub(super) const TORPEDO_BASE_HEALTH: f32 = 100.0;

/// The Lance bay's id. The Serpent bay is named by the generator, so its id
/// comes from `nova_ship` instead.
pub(crate) const LANCE_TORPEDO_SECTION_ID: &str = "base/lance_torpedo_section";

/// The Dart bay's id: the second-tier bay.
const DART_TORPEDO_SECTION_ID: &str = "base/dart_torpedo_section";

/// The node prefix of the iris petals inside `bay_tube.glb`. Producer and test
/// read the same name, so a renamed node fails loudly.
const DOOR_PETAL_NODE_PREFIX: &str = "door_petal_";

/// The bay's footprint: one cell across, two cells long down the firing axis.
/// The promoted tube art (`bay_tube.glb`) is drawn at this size, muzzle
/// toward -Z.
const BAY_CELLS: Vec3 = Vec3::new(1.0, 1.0, 2.0);

/// The bay's sockets: the back plate, and one per cell on each flank - nine
/// in all, every closed face flush with the unit grid.
///
/// The muzzle face (-Z) carries NONE. A hole in the art is not a mating
/// surface: the face a bay fires through has no structure to bolt to, and
/// leaving it socketed let a builder plate over the muzzle - the section
/// mated, the salvo then launched inside its own ship. Dropping the socket is
/// what makes that placement impossible rather than merely unwise.
/// `no_bay_sockets_the_face_it_fires_through` holds every bay to it.
fn bay_link_points() -> Vec<LinkPoint> {
    let mut points = vec![LinkPoint {
        id: "positive_z".to_string(),
        position: Vec3::Z * (BAY_CELLS.z * 0.5),
        normal: Vec3::Z,
    }];
    let flanks = [
        ("positive_x", Vec3::X),
        ("negative_x", Vec3::NEG_X),
        ("positive_y", Vec3::Y),
        ("negative_y", Vec3::NEG_Y),
    ];
    // Fore is the muzzle cell; a socket per cell is what lets a neighbouring
    // unit section mate against either half of the tube.
    for (face, normal) in flanks {
        for (cell, z) in [("fore", -0.5), ("aft", 0.5)] {
            points.push(LinkPoint {
                id: format!("{face}_{cell}"),
                position: normal * 0.5 + Vec3::Z * z,
                normal,
            });
        }
    }
    points
}

/// The bay's muzzle-door track: the six iris petals modelled into
/// `bay_tube.glb` as the named nodes `door_petal_0..5`, folded outward on
/// their authored hinges. One authored fact shared by every bay that uses
/// the tube art, which is all of them.
///
/// The bay's fire path steers the `MuzzleDoor` cue across the cold-coast
/// window (`ignition_delay`, 0.6 s): the iris must be fully open well
/// before the drive lights, so it opens fast, and it closes at an
/// unhurried service pace once the torpedo is away.
fn bay_muzzle_door() -> Vec<SectionAnimation> {
    vec![SectionAnimation {
        cue: SectionAnimationCue::MuzzleDoor,
        node_prefix: DOOR_PETAL_NODE_PREFIX.to_string(),
        // Past vertical, so the open petals read as a flared crown around
        // the dark throat rather than six posts.
        motion: SectionAnimationMotion::RotateX { degrees: 105.0 },
        open_seconds: 0.25,
        close_seconds: 0.7,
    }]
}

/// What one bay is: the ordnance it loads and where it sits on the
/// advancement curve. Everything else - the tube art, the cadence, the
/// warhead, the rack and its idle reload - is the BAY, shared by construction
/// below.
struct BaySpec<'a> {
    id: &'a str,
    name: &'a str,
    description: &'a str,

    torpedo_type: TorpedoTypeConfig,
}

/// One assault torpedo bay, named for the ORDNANCE it loads.
///
/// Everything a bay is - the tube art, the cadence, the warhead, the rack and
/// its idle reload - is identical across every shipped bay, so the only
/// argument between them is `torpedo_type` and the tier that type opens at.
/// Keeping them one builder is what makes that true by construction rather
/// than by review: a balance edit here lands on every type at once and cannot
/// quietly become a second, unmeasured difference.
fn torpedo_bay_prototype(meshes: &BaseContentAssets, spec: BaySpec<'_>) -> SectionConfig {
    SectionConfig {
        base: BaseSectionConfig {
            id: spec.id.to_string(),
            name: spec.name.to_string(),
            description: spec.description.to_string(),
            // Torpedo bay: mid durability baseline.
            health: TORPEDO_BASE_HEALTH,
            density: 1.0,

            strip_yield: None,
            strip_keep: None,
            destroy_sound: Some(meshes.section_destroy_sound.clone()),
            // Two cells long: the tube art earns its length, and the collider
            // has to claim it or half the bay would be a ghost.
            collider: Some(SectionCollider::Cuboid { size: BAY_CELLS }),
            // Back and flanks only: the tube fires out of -Z
            // (`spawn_offset`), so the bow face is the open muzzle.
            link_points: bay_link_points(),
            hide_in_editor: false,
            // A launcher is loading machinery: it arcs and sparks as it fails,
            // and the tube it fires down stays a tube.
            damage_effects: DamageEffects(vec![DamageEffect::Cracks, DamageEffect::Sparks]),
            // The iris petals modelled into the tube art: see `bay_muzzle_door`.
            animations: bay_muzzle_door(),
        },
        kind: SectionKind::Torpedo(TorpedoSectionConfig {
            ammo: TORPEDO.into(),
            render_mesh: Some(meshes.torpedo_bay.clone()),
            render_mesh_transform: None,
            projectile_render_mesh: None,
            // The muzzle point, ON the door plane at -1: the launch flash and
            // the spatial launch sound belong at the iris, not out in space.
            spawn_offset: Vec3::NEG_Z * BAY_CELLS.z * 0.5,
            // Aim the tube out of the open face. The launch axis is
            // the spawner's +Y and this turns it onto the section's -Z,
            // the one face `link_points` leaves unlinkable so it can be
            // a muzzle. Without it the tube ejected through its own roof.
            spawn_rotation: Quat::from_rotation_x(-std::f32::consts::FRAC_PI_2),
            // Born at the tube's centre: the 20 m torpedo exactly fills the
            // 20 m tube - nose on the door plane, tail at the back wall - and
            // slides its whole length out through the open iris.
            spawn_recess: BAY_CELLS.z * 0.5,
            fire_rate: 1.0,
            spawner_speed: MetersPerSecond(80.0),
            projectile_lifetime: 100.0,
            arm_time: 0.5,
            arm_distance: Meters(50.0),
            // Dropped, then lit: the bay ejects it on a cold charge and the
            // motor catches once it is clear. See `ignition_delay`.
            ignition_delay: 0.6,
            nav_constant: 3.0,
            blast_radius: Meters(300.0),
            // A direct hit can decide a small-craft fight, while structural
            // depth stops it from deleting a capital. Each destroyed section
            // transmits 65% of the remaining pressure; a surviving section
            // shields everything behind it.
            //
            // EQUAL ACROSS TYPES: a torpedo type decides how the ordnance
            // flies, never how hard it lands.
            blast_damage: 750.0,
            blast_effect: None,
            launch_effect: None,
            launch_sound: Some(meshes.torpedo_launch_sound.clone()),
            door_sound: Some(meshes.torpedo_door_sound.clone()),
            detonation_sound: Some(meshes.torpedo_detonation_sound.clone()),
            // Recorded, not generated: a broken casing and a small pop. Both
            // stay far under the warhead so neither reads as a detonation.
            dud_sound: Some(meshes.torpedo_dud_sound.clone()),
            intercept_sound: Some(meshes.torpedo_intercept_sound.clone()),
            // Recorded too: the drive catching, and the rack clunk once per
            // torpedo the reload below returns.
            ignition_sound: Some(meshes.torpedo_ignition_sound.clone()),
            reload_sound: Some(meshes.torpedo_rack_sound.clone()),
            // Above the hardest single PDC round (4.0 authored x the 2.0
            // Kinetic speed ceiling), so an intercept costs two or three
            // rounds instead of one lucky tap.
            projectile_health: 10.0,
            // The whole flight difference between the shipped bays: see this
            // module's header for what each type costs and buys.
            torpedo_type: spec.torpedo_type,
            // The rack, and the alpha strike it buys: six away in six
            // seconds at the fire rate above. Saturation is what beats
            // point defense - attrition never does - so the burst is the
            // attacker's weapon and the reload below is only its floor.
            ammunition: AmmoCapacity::Limited(6),
            // Idle batch reload, not a hard magazine. Every launch resets the
            // delay; ten quiet seconds return one torpedo. A six-round rack is
            // therefore the alpha strike, followed by visible rearm cadence.
            //
            // One shipped PDC sustains 200 / (3 + 200/100) = 40 rounds/s when
            // each returned batch is fired immediately. At 369 rounds per
            // weaving intercept it answers 0.108 torpedoes/s, narrowly above
            // this bay's 0.1/s idle supply. The attacker wins by mounting more
            // bays than the defender has PDCs, never by waiting one mount out.
            // `no_torpedo_bay_out_sustains_a_point_defense_mount` pins it.
            reload: ReloadConfig::Batch(SectionReloadConfig {
                delay: 10.0,
                amount: 1,
            }),
        }),
    }
}

/// Lance flies a straight intercept and accelerates faster than Serpent.
fn lance() -> TorpedoTypeConfig {
    TorpedoTypeConfig {
        name: "Lance".to_string(),
        // Pale steel: cold, plain, unmistakably not the hot ordnance below.
        tint: Color::srgb(0.7, 0.78, 0.86),
        acceleration: MetersPerSecondSquared(125.0),
        burn_time: 4.5,
        // The bare intercept. The rate is unread at zero amplitude and is
        // authored zero so the config says "no weave" rather than "a weave
        // nobody spins".
        weave_angle: 0.0,
        weave_rate: 0.0,
    }
}

/// Dart fires a straight intercept with the strongest main drive.
fn dart() -> TorpedoTypeConfig {
    TorpedoTypeConfig {
        name: "Dart".to_string(),
        // Violet: not the Lance's steel, not the Serpent's orange, and not a
        // damage-type hue of the ammo readout.
        tint: Color::srgb(0.72, 0.5, 1.0),
        acceleration: MetersPerSecondSquared(140.0),
        burn_time: 4.5,
        // The bare intercept, authored as the Lance authors it.
        weave_angle: 0.0,
        weave_rate: 0.0,
    }
}

/// The bay prototypes, in catalog order.
pub(super) fn prototypes(meshes: &BaseContentAssets) -> Vec<SectionConfig> {
    vec![
        torpedo_bay_prototype(
            meshes,
            BaySpec {
                id: TORPEDO_SECTION_ID,
                name: "Torpedo Bay (Serpent)",
                description: "The standard bay, loaded with Serpent assault \
                              torpedoes. They run in on a terminal weave, so \
                              point defense spends roughly three times the \
                              rounds to stop one and only kills it on the \
                              doorstep. The corkscrew is a longer path: a \
                              Serpent arrives later than a Lance and gains \
                              less on a target that is running.",
                // The approved NPC minimum: T2.
                torpedo_type: TorpedoTypeConfig::default(),
            },
        ),
        torpedo_bay_prototype(
            meshes,
            BaySpec {
                id: LANCE_TORPEDO_SECTION_ID,
                name: "Torpedo Bay (Lance)",
                description: "The same bay and the same warhead, loaded with \
                              Lance torpedoes. The Lance flies a straight intercept \
                              and accelerates faster than the Serpent.",

                torpedo_type: lance(),
            },
        ),
        torpedo_bay_prototype(
            meshes,
            BaySpec {
                id: DART_TORPEDO_SECTION_ID,
                name: "Torpedo Bay (Dart)",
                description: "The same bay and the same warhead, loaded with \
                              Dart torpedoes. The Dart flies a straight intercept \
                              and accelerates faster than the Lance.",
                // Level with the two bays it upgrades: its T3 gate is the
                // Torpedo Bays II research, Drawn at 0.5.
                // Three times a bay's draw: a hull that knows the Dart
                // mounts it more often than the bays it replaces, and a bay
                // stays rarer than a turret.
                torpedo_type: dart(),
            },
        ),
    ]
}
