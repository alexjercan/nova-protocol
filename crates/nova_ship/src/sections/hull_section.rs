//! Module for defining hull sections in a 3D environment using Bevy and Avian3D.

use bevy::prelude::*;
use nova_gameplay::prelude::{AssetRef, SectionClass};

use crate::prelude::{
    PlaceholderArt, PlaceholderArtType, RenderMeshTransform, SectionRenderMeshTransform,
    SectionRenderOf,
};

/// The `hull_section` spawners, its config, marker and `HullSectionPlugin`.
pub mod prelude {
    pub use super::{
        hull_section, preview_hull_section, HullSectionConfig, HullSectionMarker, HullSectionPlugin,
    };
}

/// Configuration for a hull section.
#[derive(Clone, Debug, Default, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct HullSectionConfig {
    /// The render mesh of the hull section, defaults to a cuboid of size 1x1x1.
    #[reflect(ignore)]
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub render_mesh: Option<AssetRef<WorldAsset>>,
    /// Optional transform (position + rotation) applied to the hull's render
    /// mesh only. None = the mesh sits at the section origin (unchanged).
    #[cfg_attr(
        feature = "serde",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub render_mesh_transform: Option<RenderMeshTransform>,
}

/// Helper function to create a hull section entity bundle.
pub fn hull_section(config: HullSectionConfig) -> impl Bundle {
    trace!("hull_section: config {:?}", config);

    preview_hull_section(config)
}

/// The render-only half of a hull section: what an editor view needs to LOOK
/// like a hull, and nothing that simulates.
///
/// A hull has no live state to leave out, so today this IS the whole bundle.
/// It exists anyway so the editor's view spawner names one function per kind,
/// and so a hull that grows live state later cannot leak it into the editor
/// just by being added to [`hull_section`].
pub fn preview_hull_section(config: HullSectionConfig) -> impl Bundle {
    trace!("preview_hull_section: config {:?}", config);

    (
        HullSectionMarker,
        SectionClass::Hull,
        HullSectionRenderMesh(config.render_mesh),
        SectionRenderMeshTransform(config.render_mesh_transform),
    )
}

/// Marker component for hull sections.
#[derive(Component, Clone, Debug, Reflect)]
pub struct HullSectionMarker;

#[derive(Component, Clone, Debug, Deref, DerefMut, Reflect)]
struct HullSectionRenderMesh(#[reflect(ignore)] Option<AssetRef<WorldAsset>>);

/// A plugin that enables the HullSection component and its related systems.
#[derive(Default)]
pub struct HullSectionPlugin {
    /// Whether to spawn the section's render mesh (false on headless servers).
    pub render: bool,
}

impl Plugin for HullSectionPlugin {
    fn build(&self, app: &mut App) {
        trace!("HullSectionPlugin: build");

        if self.render {
            app.init_resource::<PlaceholderArt>();
            app.add_observer(insert_hull_section_render);
        }
    }
}

fn insert_hull_section_render(
    add: On<Add<HullSectionMarker>>,
    mut commands: Commands,
    placeholder: Res<PlaceholderArt>,
    asset_server: Res<AssetServer>,
    q_hull: Query<(&HullSectionRenderMesh, &SectionRenderMeshTransform), With<HullSectionMarker>>,
) {
    let entity = add.entity;
    trace!("insert_hull_section_render: entity {:?}", entity);

    let Ok((render_mesh, render_mesh_transform)) = q_hull.get(entity) else {
        error!(
            "insert_hull_section_render: entity {:?} not found in q_hull",
            entity
        );
        return;
    };

    match &**render_mesh {
        Some(asset_ref) => {
            let scene = asset_ref.resolve(&asset_server);
            // Authored render-mesh transform (identity when unset). Applied to
            // the mesh CHILD, so it moves the art only, never the collider.
            let transform = render_mesh_transform
                .map(RenderMeshTransform::to_transform)
                .unwrap_or_default();
            commands.entity(entity).insert((children![(
                Name::new("Hull Section Body"),
                transform,
                SectionRenderOf(entity),
                WorldAssetRoot(scene),
            ),],));
        }
        None => {
            commands.entity(entity).insert((children![(
                Name::new("Hull Section Body"),
                SectionRenderOf(entity),
                placeholder.bundle(PlaceholderArtType::Body),
            ),],));
        }
    }
}
