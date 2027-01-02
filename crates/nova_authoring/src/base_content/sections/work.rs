//! The light, sign and work sections: parts of a building site or a mine, to
//! put together into buoys, signs and rigs, and to mount on ships and stations.
//!
//! All are hull sections. Each mates only at the faces its model stands on, so
//! the derived skin never clads the part itself. The lamps glow by their
//! material: no section here is a light source, so a lane of them costs no
//! lighting. They have no assembly recipe, so no yard fits them and no
//! generated ship carries them.

use bevy::prelude::*;
use nova_ship::prelude::*;

use super::super::assets::BaseContentAssets;

/// The beacon light: one socket, on -Y.
pub(crate) const BEACON_LIGHT_SECTION_ID: &str = "base/beacon_light_section";
/// The work light: one socket, on -Y; its lamps face -Z.
pub(crate) const WORK_LIGHT_SECTION_ID: &str = "base/work_light_section";
/// The light bar: sockets on +-Z, so bars chain.
pub(crate) const LIGHT_BAR_SECTION_ID: &str = "base/light_bar_section";
/// The direction sign: one socket, on +Z; it faces -Z and points to +Y.
pub(crate) const DIRECTION_SIGN_SECTION_ID: &str = "base/direction_sign_section";
/// The mining drill: one socket, on +Z; the bit points to -Z.
pub(crate) const MINING_DRILL_SECTION_ID: &str = "base/mining_drill_section";
/// The robotic arm: one socket, on +Z; the hand points to -Z.
pub(crate) const ROBOTIC_ARM_SECTION_ID: &str = "base/robotic_arm_section";
/// The pump: sockets on +-Z, so pumps chain.
pub(crate) const PUMP_SECTION_ID: &str = "base/pump_section";
/// The work rack: one socket, on -Y.
pub(crate) const WORK_RACK_SECTION_ID: &str = "base/work_rack_section";

/// The light bar's collider box.
const LIGHT_BAR_SIZE: Vec3 = Vec3::new(0.4, 0.4, 1.0);
/// The robotic arm's collider box: two cells long.
const ROBOTIC_ARM_SIZE: Vec3 = Vec3::new(0.5, 0.8, 2.0);

/// The prototypes, in catalog order.
pub(super) fn prototypes(meshes: &BaseContentAssets) -> Vec<SectionConfig> {
    let base = [Vec3::NEG_Y].as_slice();
    let back = [Vec3::Z].as_slice();
    let ends = [Vec3::Z, Vec3::NEG_Z].as_slice();
    [
        (
            BEACON_LIGHT_SECTION_ID,
            "Beacon Light Section",
            "An amber warning light in a cage; it mates at its foot.",
            30.0,
            Vec3::ONE,
            base,
            &meshes.light_beacon,
        ),
        (
            WORK_LIGHT_SECTION_ID,
            "Work Light Section",
            "Two floodlight heads on a mast; it mates at its foot.",
            30.0,
            Vec3::ONE,
            base,
            &meshes.light_work,
        ),
        (
            LIGHT_BAR_SECTION_ID,
            "Light Bar Section",
            "A beam with amber lamps on all sides; it mates at its two ends.",
            30.0,
            LIGHT_BAR_SIZE,
            ends,
            &meshes.light_bar,
        ),
        (
            DIRECTION_SIGN_SECTION_ID,
            "Direction Sign Section",
            "A plate with lit arrows that show the way; it mates at its back.",
            30.0,
            Vec3::ONE,
            back,
            &meshes.sign_direction,
        ),
        (
            MINING_DRILL_SECTION_ID,
            "Mining Drill Section",
            "A heavy rock drill; it does not mine by itself. It mates at its back.",
            120.0,
            Vec3::ONE,
            back,
            &meshes.work_drill,
        ),
        (
            ROBOTIC_ARM_SECTION_ID,
            "Robotic Arm Section",
            "A jointed arm with a three-finger hand for loads; it mates at its back.",
            80.0,
            ROBOTIC_ARM_SIZE,
            back,
            &meshes.work_arm,
        ),
        (
            PUMP_SECTION_ID,
            "Pump Section",
            "A pump on a pipe; it mates at its two ends.",
            80.0,
            Vec3::ONE,
            ends,
            &meshes.work_pump,
        ),
        (
            WORK_RACK_SECTION_ID,
            "Work Rack Section",
            "Shelves with drums, gas bottles and tools, clamped in place; it mates at its foot.",
            40.0,
            Vec3::ONE,
            base,
            &meshes.work_rack,
        ),
    ]
    .into_iter()
    .map(
        |(id, name, description, health, size, sockets, mesh)| SectionConfig {
            base: BaseSectionConfig {
                id: id.to_string(),
                damage_effects: DamageEffects::default(),
                name: name.to_string(),
                description: description.to_string(),
                health,
                density: 1.0,
                strip_yield: None,
                strip_keep: None,
                destroy_sound: Some(meshes.section_destroy_sound.clone()),
                collider: (size != Vec3::ONE).then_some(SectionCollider::Cuboid { size }),
                link_points: box_link_points(size)
                    .into_iter()
                    .filter(|point| sockets.contains(&point.normal))
                    .collect(),
                hide_in_editor: false,
                animations: Vec::new(),
            },
            kind: SectionKind::Hull(HullSectionConfig {
                render_mesh: Some(mesh.clone()),
                render_mesh_transform: None,
            }),
        },
    )
    .collect()
}
