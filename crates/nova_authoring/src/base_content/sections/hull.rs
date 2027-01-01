//! The plate families: the structural cubes a hull is built out of.
//!
//! Four are the same unit cube with sockets on every face. What separates
//! them is the health pool and the art. Reinforced plate is the structural
//! baseline every other section's durability is quoted against; light plate is
//! a third of it. The capital bulkhead is a fifth unit cube in the reinforced
//! art at half again its health and density, so half again its mass.
//!
//! Two are station structure with sockets on two opposite faces only, so the
//! derived skin, which clads only socketed faces, leaves their flanks bare:
//! the truss (sockets on +-Z) runs a spoke or a ring, and the solar panel
//! (sockets on +-X, a tenth of a cell thick) chains into a wing.
//!
//! Four more are the same two parts broken, for derelict structures. They have
//! no assembly recipe, so no yard fits them.

use bevy::prelude::*;
use nova_ship::prelude::*;

use crate::base_content::{
    assets::BaseContentAssets,
    sections::{LIGHT_HULL_SECTION_ID, REINFORCED_HULL_SECTION_ID},
};

/// The freight cube: reinforced plate stats in caged-freight art.
pub(crate) const CARGO_HULL_SECTION_ID: &str = "base/cargo_hull_section";

/// The tank cube: reinforced plate stats around a pressure vessel.
pub(crate) const TANK_HULL_SECTION_ID: &str = "base/tank_hull_section";

/// The open station truss: a girder cell whose two sockets face +-Z.
pub(crate) const TRUSS_HULL_SECTION_ID: &str = "base/truss_hull_section";

/// The station solar panel: a thin cell whose two sockets face +-X.
pub(crate) const SOLAR_PANEL_SECTION_ID: &str = "base/solar_panel_section";

/// A buckled truss: sockets like the truss.
pub(crate) const BENT_TRUSS_SECTION_ID: &str = "base/bent_truss_section";

/// The cut end of a truss: one socket, on +Z.
pub(crate) const CUT_TRUSS_SECTION_ID: &str = "base/cut_truss_section";

/// A torn solar panel: sockets like the solar panel.
pub(crate) const TORN_SOLAR_PANEL_SECTION_ID: &str = "base/torn_solar_panel_section";

/// The broken end of a solar wing: one socket, on -X.
pub(crate) const CUT_SOLAR_PANEL_SECTION_ID: &str = "base/cut_solar_panel_section";

/// The capital bulkhead: reinforced plate at half again its health and mass.
pub(crate) const CAPITAL_BULKHEAD_SECTION_ID: &str = "base/capital_bulkhead_section";

/// How thick the solar panel's collider is, as a share of a cell.
const SOLAR_PANEL_THICKNESS: f32 = 0.1;

/// The solar panel's collider box.
const SOLAR_PANEL_SIZE: Vec3 = Vec3::new(1.0, SOLAR_PANEL_THICKNESS, 1.0);

/// The two sockets on `axis` that a station structure part offers.
fn axis_link_points(size: Vec3, axis: Vec3) -> Vec<LinkPoint> {
    box_link_points(size)
        .into_iter()
        .filter(|point| point.normal.dot(axis).abs() > 0.5)
        .collect()
}

/// The one socket of a broken end, on the face `normal` points out of.
fn end_link_point(size: Vec3, normal: Vec3) -> Vec<LinkPoint> {
    box_link_points(size)
        .into_iter()
        .filter(|point| point.normal.dot(normal) > 0.5)
        .collect()
}

/// The hull prototypes, in catalog order.
pub(super) fn prototypes(meshes: &BaseContentAssets) -> Vec<SectionConfig> {
    [plates(meshes), broken_structure(meshes)].concat()
}

/// The broken truss and solar parts of a derelict structure. Each holds about
/// half the integrity of the whole part.
fn broken_structure(meshes: &BaseContentAssets) -> Vec<SectionConfig> {
    let panel = Some(SectionCollider::Cuboid {
        size: SOLAR_PANEL_SIZE,
    });
    [
        (
            BENT_TRUSS_SECTION_ID,
            "Bent Truss Section",
            "A buckled girder cell of a derelict structure; it mates at its two ends.",
            60.0,
            None,
            axis_link_points(Vec3::ONE, Vec3::Z),
            &meshes.hull_truss_bent,
        ),
        (
            CUT_TRUSS_SECTION_ID,
            "Cut Truss Section",
            "The cut end of a girder; it mates only at its whole end.",
            50.0,
            None,
            end_link_point(Vec3::ONE, Vec3::Z),
            &meshes.hull_truss_cut,
        ),
        (
            TORN_SOLAR_PANEL_SECTION_ID,
            "Torn Solar Panel Section",
            "A dead solar panel with torn sheets; it mates side to side.",
            20.0,
            panel,
            axis_link_points(SOLAR_PANEL_SIZE, Vec3::X),
            &meshes.hull_solar_panel_torn,
        ),
        (
            CUT_SOLAR_PANEL_SECTION_ID,
            "Cut Solar Panel Section",
            "The broken end of a solar wing; it mates only at its whole side.",
            15.0,
            panel,
            end_link_point(SOLAR_PANEL_SIZE, Vec3::NEG_X),
            &meshes.hull_solar_panel_cut,
        ),
    ]
    .into_iter()
    .map(
        |(id, name, description, health, collider, link_points, mesh)| SectionConfig {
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
                collider,
                link_points,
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

/// The whole plates and station parts.
fn plates(meshes: &BaseContentAssets) -> Vec<SectionConfig> {
    vec![
        SectionConfig {
            base: BaseSectionConfig {
                id: REINFORCED_HULL_SECTION_ID.to_string(),
                // Material and nothing else, so the damage reads in the
                // surface: it cracks, and its cladding leaves plate by plate.
                damage_effects: DamageEffects(vec![DamageEffect::Cracks]),
                name: "Reinforced Hull Section".to_string(),
                description: "A reinforced hull section for spaceships.".to_string(),
                health: 200.0,
                density: 1.0,

                strip_yield: None,
                strip_keep: None,
                destroy_sound: Some(meshes.section_destroy_sound.clone()),
                collider: None,
                link_points: unit_cube_link_points(),
                hide_in_editor: false,
                animations: Vec::new(),
            },
            kind: SectionKind::Hull(HullSectionConfig {
                render_mesh: Some(meshes.hull.clone()),
                render_mesh_transform: None,
            }),
        },
        SectionConfig {
            base: BaseSectionConfig {
                id: LIGHT_HULL_SECTION_ID.to_string(),
                damage_effects: DamageEffects::default(),
                name: "Light Hull Section".to_string(),
                description: "A thin-walled hull section; scavenger grade.".to_string(),
                // A third of reinforced, so a hull plated with it comes apart
                // in a short burst rather than in a slugging match.
                health: 60.0,
                density: 1.0,

                strip_yield: None,
                strip_keep: Some("base/Panel".into()),
                destroy_sound: Some(meshes.section_destroy_sound.clone()),
                collider: None,
                link_points: unit_cube_link_points(),
                hide_in_editor: false,
                animations: Vec::new(),
            },
            kind: SectionKind::Hull(HullSectionConfig {
                render_mesh: Some(meshes.hull.clone()),
                render_mesh_transform: None,
            }),
        },
        // The cargo and tank hulls are the reinforced hull in different
        // clothes: same stats on purpose, so today they are a visual choice.
        // The models are the investment - when real hull TYPES arrive
        // (resources, cargo capacity), these two are where the stats land.
        SectionConfig {
            base: BaseSectionConfig {
                id: CARGO_HULL_SECTION_ID.to_string(),
                damage_effects: DamageEffects(vec![DamageEffect::Cracks]),
                name: "Cargo Hull Section".to_string(),
                description: "A hull section packed with caged freight; every \
                              face reads the same."
                    .to_string(),
                health: 200.0,
                density: 1.0,

                strip_yield: None,
                strip_keep: None,
                destroy_sound: Some(meshes.section_destroy_sound.clone()),
                collider: None,
                link_points: unit_cube_link_points(),
                hide_in_editor: false,
                animations: Vec::new(),
            },
            kind: SectionKind::Hull(HullSectionConfig {
                render_mesh: Some(meshes.hull_cargo.clone()),
                render_mesh_transform: None,
            }),
        },
        SectionConfig {
            base: BaseSectionConfig {
                id: TANK_HULL_SECTION_ID.to_string(),
                damage_effects: DamageEffects(vec![DamageEffect::Cracks]),
                name: "Tank Hull Section".to_string(),
                description: "A hull section carrying a pressure vessel in \
                              open frame rails."
                    .to_string(),
                health: 200.0,
                density: 1.0,

                strip_yield: None,
                strip_keep: None,
                destroy_sound: Some(meshes.section_destroy_sound.clone()),
                collider: None,
                link_points: unit_cube_link_points(),
                hide_in_editor: false,
                animations: Vec::new(),
            },
            kind: SectionKind::Hull(HullSectionConfig {
                render_mesh: Some(meshes.hull_tank.clone()),
                render_mesh_transform: None,
            }),
        },
        SectionConfig {
            base: BaseSectionConfig {
                id: TRUSS_HULL_SECTION_ID.to_string(),
                damage_effects: DamageEffects::default(),
                name: "Truss Section".to_string(),
                description: "An open girder cell for station spokes and rings; it \
                              mates only at its two ends."
                    .to_string(),
                // Between light and reinforced plate: a spoke takes a burst
                // to cut, and cutting one is how a ring comes away.
                health: 120.0,
                density: 1.0,

                strip_yield: None,
                strip_keep: None,
                destroy_sound: Some(meshes.section_destroy_sound.clone()),
                collider: None,
                link_points: axis_link_points(Vec3::ONE, Vec3::Z),
                hide_in_editor: false,
                animations: Vec::new(),
            },
            kind: SectionKind::Hull(HullSectionConfig {
                render_mesh: Some(meshes.hull_truss.clone()),
                render_mesh_transform: None,
            }),
        },
        SectionConfig {
            base: BaseSectionConfig {
                id: SOLAR_PANEL_SECTION_ID.to_string(),
                damage_effects: DamageEffects::default(),
                name: "Solar Panel Section".to_string(),
                description: "A thin solar panel one cell wide; panels chain side \
                              to side into a wing."
                    .to_string(),
                health: 40.0,
                density: 1.0,

                strip_yield: None,
                strip_keep: None,
                destroy_sound: Some(meshes.section_destroy_sound.clone()),
                collider: Some(SectionCollider::Cuboid {
                    size: SOLAR_PANEL_SIZE,
                }),
                link_points: axis_link_points(SOLAR_PANEL_SIZE, Vec3::X),
                hide_in_editor: false,
                animations: Vec::new(),
            },
            kind: SectionKind::Hull(HullSectionConfig {
                render_mesh: Some(meshes.hull_solar_panel.clone()),
                render_mesh_transform: None,
            }),
        },
        SectionConfig {
            base: BaseSectionConfig {
                id: CAPITAL_BULKHEAD_SECTION_ID.to_string(),
                damage_effects: DamageEffects(vec![DamageEffect::Cracks]),
                name: "Capital Bulkhead".to_string(),
                description: "A reinforced hull section at half again the integrity and mass."
                    .to_string(),
                health: 300.0,
                density: 1.5,

                strip_yield: None,
                strip_keep: None,
                destroy_sound: Some(meshes.section_destroy_sound.clone()),
                collider: None,
                link_points: unit_cube_link_points(),
                hide_in_editor: false,
                animations: Vec::new(),
            },
            kind: SectionKind::Hull(HullSectionConfig {
                render_mesh: Some(meshes.hull.clone()),
                render_mesh_transform: None,
            }),
        },
    ]
}
