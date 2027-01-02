//! Decorative ice field scenario object: dense GPU-batched small ice shards
//! rendered without physics bodies, colliders, damage, or radar signatures.
//!
//! Built directly on [`super::scatter`] (the shared non-physics scatter
//! primitive also used by planet rings). Pair an [`IceFieldConfig`] with a few
//! large real physics `AsteroidConfig` (`kind: "ice"`) rocks when a sector
//! needs both lush crystalline atmosphere and solid mineable/hazardous icebergs.

use bevy::prelude::*;
use nova_events::prelude::*;

use super::scatter::prelude::*;

/// Public surface for the decorative ice field scenario object.
pub mod prelude {
    pub use super::{ice_field_palette, ice_field_scenario_object, IceFieldConfig, IceFieldMarker};
}

/// Marker on the root entity of a spawned decorative ice field.
#[derive(Component, Clone, Copy, Debug, Default, Reflect)]
#[reflect(Component)]
pub struct IceFieldMarker;

/// Authored configuration for a decorative non-physics ice field.
///
/// Every field is explicit (no silent defaults hiding broken authoring) and
/// validated at both `content lint` and spawn time.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IceFieldConfig {
    /// Deterministic placement seed (identical shards across save and load).
    pub seed: u32,
    /// Shape and dimensions in meters in the object's local frame.
    pub volume: ScatterVolume,
    /// Number of decorative ice shards across the volume.
    pub count: u32,
    /// Minimum individual shard radius in meters.
    pub min_piece_radius: Meters,
    /// Maximum individual shard radius in meters.
    pub max_piece_radius: Meters,
    /// Camera distance in meters where shards start shrinking smoothly.
    pub fade_start: Meters,
    /// Camera distance in meters where shards shrink to zero and cull.
    pub fade_end: Meters,
}

impl IceFieldConfig {
    /// A sensible starter ice field for the Mod Editor and new scenarios.
    pub fn starter(seed: u32) -> Self {
        Self {
            seed,
            volume: ScatterVolume::Ellipsoid {
                radii: Meters3::new(420.0, 140.0, 420.0),
            },
            count: 1_800,
            min_piece_radius: Meters(1.8),
            max_piece_radius: Meters(8.5),
            fade_start: Meters(900.0),
            fade_end: Meters(1_700.0),
        }
    }

    /// Validate all authored fields; called by `content lint` and spawn.
    pub fn validate(&self) -> Result<(), String> {
        self.to_scatter_spec().validate()
    }

    /// Convert this authored ice field into the shared [`DecorativeScatterSpec`].
    ///
    /// Automatically switches to camera-windowed cell streaming when the volume
    /// is larger than `2.5 * fade_end` (such as an expansive ice ring), keeping
    /// bounded fields at zero per-frame CPU cost.
    pub fn to_scatter_spec(&self) -> DecorativeScatterSpec {
        let windowed = self.volume.bounding_radius().get() > self.fade_end.get() * 2.5;
        DecorativeScatterSpec {
            seed: self.seed,
            volume: self.volume.clone(),
            count: self.count,
            piece_radius: (self.min_piece_radius, self.max_piece_radius),
            fade: (self.fade_start, self.fade_end),
            coloring: ScatterColoring::Palette(ice_field_palette()),
            // Glossy glacial sheen matching `asteroid_kind::KIND_ICE` so small
            // shards sparkle beside large solid ice asteroids under the sun.
            roughness: 0.28,
            metallic: 0.0,
            reflectance: 0.62,
            shadow_sphere_local: None,
            windowed,
        }
    }
}

/// Chunky Facet water-ice palette matching [`super::asteroid_kind::KIND_ICE`]:
/// deep glacial blue through pale frost white with bright crystalline highlights.
pub fn ice_field_palette() -> Vec<LinearRgba> {
    vec![
        Srgba::rgb(0.42, 0.56, 0.72).into(),
        Srgba::rgb(0.56, 0.70, 0.84).into(),
        Srgba::rgb(0.72, 0.82, 0.90).into(),
        Srgba::rgb(0.84, 0.88, 0.91).into(),
        Srgba::rgb(0.93, 0.97, 1.00).into(),
    ]
}

/// Attach the decorative ice field components onto `entity`.
///
/// Spawns NO `RigidBody`, NO `Collider`, NO `LockSignature`, and NO health —
/// strictly decorative visuals managed by [`DecorativeScatterPlugin`].
pub fn ice_field_scenario_object(entity: &mut EntityCommands, config: IceFieldConfig) {
    entity.insert((IceFieldMarker, EntityTypeName::new(ICE_FIELD_TYPE_NAME)));
    spawn_decorative_scatter(entity, config.to_scatter_spec());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_ice_field_is_valid_and_bounded_static() {
        let cfg = IceFieldConfig::starter(7);
        assert!(cfg.validate().is_ok());
        let spec = cfg.to_scatter_spec();
        assert!(!spec.windowed);
        assert_eq!(spec.count, 1_800);
        assert!(spec.shadow_sphere_local.is_none());
    }

    #[test]
    fn huge_ice_ring_enables_windowed_streaming_automatically() {
        let cfg = IceFieldConfig {
            seed: 9,
            volume: ScatterVolume::Ring {
                inner_radius: Meters(3_500.0),
                outer_radius: Meters(5_500.0),
                thickness: Meters(180.0),
            },
            count: 2_000,
            min_piece_radius: Meters(2.0),
            max_piece_radius: Meters(8.0),
            fade_start: Meters(700.0),
            fade_end: Meters(1_400.0),
        };
        assert!(cfg.validate().is_ok());
        assert!(cfg.to_scatter_spec().windowed);
    }
}
