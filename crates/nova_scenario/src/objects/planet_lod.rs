//! Surface-distance level of detail for spawned planet meshes.
//!
//! A 125-sector streamed world (`active_radius = 2`) holds ~220 planetoids
//! across a 160 km cube. Meshing every one of them at production 20 m facets
//! (`sub = 34..69`, `3..12 MiB` each) consumes ~1.5 GiB of vertex VRAM for
//! distant dots tens of kilometers away. This module keeps nearby worlds at
//! full [`PLANET_FACET_TARGET`] fidelity while stepping distant worlds down to
//! Mid (`sub <= 22`, ~1.27 MiB) and Far (`sub <= 10`, ~290 KiB), measured from
//! **surface distance** (`(cam - planet).length() - body_radius`) so large gas
//! giants never drop detail when approached closely.

use bevy::{
    camera::RenderTarget,
    prelude::*,
    tasks::{block_on, poll_once, AsyncComputeTaskPool, Task},
};
use nova_events::units::prelude::*;
use nova_ship::prelude::BodyRadius;

use super::{
    planet::PlanetMarker,
    planet_surface::prelude::{planet_subdivisions, PlanetVisual},
    planet_type::prelude::{PlanetConfig, PlanetSurface},
};
use crate::loader::prelude::ScenarioCameraMarker;

/// Public surface for planet distance LOD.
pub mod prelude {
    pub use super::{PlanetLod, PlanetLodTier};
}

/// Surface distance (meters) at or below which a planet upgrades to full detail.
pub const PLANET_LOD_NEAR_ENTER: Meters = Meters(10_000.0);
/// Surface distance (meters) past which a full-detail planet steps down.
pub const PLANET_LOD_NEAR_EXIT: Meters = Meters(12_000.0);
/// Surface distance (meters) at or below which a Far planet upgrades to Mid.
pub const PLANET_LOD_MID_ENTER: Meters = Meters(28_000.0);
/// Surface distance (meters) past which a Mid planet steps down to Far.
pub const PLANET_LOD_MID_EXIT: Meters = Meters(32_000.0);

/// Maximum icosphere subdivisions at the Mid tier (~1.27 MiB unindexed).
pub const PLANET_LOD_MID_SUBDIVISIONS: u32 = 22;
/// Maximum icosphere subdivisions at the Far tier (~290 KiB unindexed).
pub const PLANET_LOD_FAR_SUBDIVISIONS: u32 = 10;

/// Maximum concurrent planet LOD mesh rebuild tasks on `AsyncComputeTaskPool`.
const MAX_IN_FLIGHT_PLANET_LOD_TASKS: usize = 4;

/// Surface-distance mesh density tier for a planet body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum PlanetLodTier {
    /// Full [`PLANET_FACET_TARGET`] production mesh (`<= 10 km` surface distance).
    Near,
    /// Medium-distance mesh capped at [`PLANET_LOD_MID_SUBDIVISIONS`] (`10..28 km`).
    Mid,
    /// Low-memory distant mesh capped at [`PLANET_LOD_FAR_SUBDIVISIONS`] (`> 28 km`).
    Far,
}

impl PlanetLodTier {
    /// Icosphere subdivision count for a planet with geometric `body_radius`.
    ///
    /// Mid and Far clamp against the Near count so a small body never
    /// subdivides more coarsely at Near than at Far.
    pub fn subdivisions(self, body_radius: Meters) -> u32 {
        let full = planet_subdivisions(body_radius);
        match self {
            Self::Near => full,
            Self::Mid => full.min(PLANET_LOD_MID_SUBDIVISIONS),
            Self::Far => full.min(PLANET_LOD_FAR_SUBDIVISIONS),
        }
    }

    /// Select the target LOD tier from `current` and `surface_distance` with
    /// hysteresis to prevent boundary thrashing.
    pub fn select(current: Self, surface_distance: Meters) -> Self {
        let d = surface_distance.get();
        match current {
            Self::Near => {
                if d <= PLANET_LOD_NEAR_EXIT.get() {
                    Self::Near
                } else if d <= PLANET_LOD_MID_ENTER.get() {
                    Self::Mid
                } else {
                    Self::Far
                }
            }
            Self::Mid => {
                if d <= PLANET_LOD_NEAR_ENTER.get() {
                    Self::Near
                } else if d > PLANET_LOD_MID_EXIT.get() {
                    Self::Far
                } else {
                    Self::Mid
                }
            }
            Self::Far => {
                if d <= PLANET_LOD_NEAR_ENTER.get() {
                    Self::Near
                } else if d <= PLANET_LOD_MID_ENTER.get() {
                    Self::Mid
                } else {
                    Self::Far
                }
            }
        }
    }
}

/// Live LOD state on a planet's rendered body child entity.
#[derive(Component)]
pub struct PlanetLod {
    config: PlanetConfig,
    surface: PlanetSurface,
    active: PlanetLodTier,
    pending: Option<(PlanetLodTier, Task<Mesh>)>,
}

impl PlanetLod {
    /// Initialize LOD tracking for a freshly inserted planet body.
    pub(super) fn new(config: PlanetConfig, surface: PlanetSurface, active: PlanetLodTier) -> Self {
        Self {
            config,
            surface,
            active,
            pending: None,
        }
    }

    /// The mesh density tier currently mounted on this planet's `Mesh3d`.
    pub fn active_tier(&self) -> PlanetLodTier {
        self.active
    }
}

/// Collect active main-world camera positions (world space).
///
/// Prefers active [`ScenarioCameraMarker`] cameras (which may render into an
/// offscreen render-scale image) and falls back to active window `Camera3d`s
/// for examples and editor viewports, excluding offscreen map/preview cameras
/// that live in unrelated coordinate frames.
pub(super) fn active_world_camera_positions(
    q_cameras: &Query<
        (
            &Camera,
            &GlobalTransform,
            Has<ScenarioCameraMarker>,
            Option<&RenderTarget>,
        ),
        With<Camera3d>,
    >,
) -> Vec<Vec3> {
    let mut scenario_eyes = Vec::new();
    let mut window_eyes = Vec::new();
    for (camera, gt, is_scenario, target) in q_cameras.iter() {
        if !camera.is_active {
            continue;
        }
        if is_scenario {
            scenario_eyes.push(gt.translation());
        } else if !matches!(target, Some(RenderTarget::Image(_))) {
            window_eyes.push(gt.translation());
        }
    }
    if !scenario_eyes.is_empty() {
        scenario_eyes
    } else {
        window_eyes
    }
}

/// Asynchronously upgrade or downgrade planet body meshes based on surface
/// distance to the active camera, dropping replaced handles so Bevy reclaims
/// vertex slab VRAM immediately.
pub(super) fn sync_planet_lod(
    mut meshes: ResMut<Assets<Mesh>>,
    mut q_bodies: Query<(
        Entity,
        &ChildOf,
        &GlobalTransform,
        &mut PlanetLod,
        &mut Mesh3d,
    )>,
    q_planets: Query<&BodyRadius, With<PlanetMarker>>,
    q_cameras: Query<
        (
            &Camera,
            &GlobalTransform,
            Has<ScenarioCameraMarker>,
            Option<&RenderTarget>,
        ),
        With<Camera3d>,
    >,
) {
    if q_bodies.is_empty() {
        return;
    }

    // 1. Land any completed async mesh rebuilds first so VRAM swaps promptly.
    let mut in_flight = 0usize;
    for (_, _, _, mut lod, mut mesh3d) in &mut q_bodies {
        let Some((target_tier, mut task)) = lod.pending.take() else {
            continue;
        };
        if let Some(new_mesh) = block_on(poll_once(&mut task)) {
            mesh3d.0 = meshes.add(new_mesh);
            lod.active = target_tier;
        } else {
            lod.pending = Some((target_tier, task));
            in_flight += 1;
        }
    }

    let eyes = active_world_camera_positions(&q_cameras);
    if eyes.is_empty() {
        return;
    }

    // 2. Evaluate surface distance and collect transitions nearest-first.
    let mut candidates: Vec<(f32, Entity, PlanetLodTier)> = Vec::new();
    for (entity, parent, gt, mut lod, _) in &mut q_bodies {
        let Ok(body_radius) = q_planets.get(parent.parent()) else {
            continue;
        };
        let pos = gt.translation();
        let center_dist = eyes
            .iter()
            .map(|eye| eye.distance(pos))
            .fold(f32::INFINITY, f32::min);
        let surface_dist = Meters::from_engine((center_dist - body_radius.0).max(0.0));
        let desired = PlanetLodTier::select(lod.active, surface_dist);

        if desired == lod.active {
            if lod.pending.take().is_some() {
                in_flight = in_flight.saturating_sub(1);
            }
            continue;
        }

        // Skip rebuild if the target tier already resolves to the same subdivision count.
        let body_radius_m = lod.config.body_radius();
        if desired.subdivisions(body_radius_m) == lod.active.subdivisions(body_radius_m) {
            lod.active = desired;
            if lod.pending.take().is_some() {
                in_flight = in_flight.saturating_sub(1);
            }
            continue;
        }

        if lod
            .pending
            .as_ref()
            .is_some_and(|(pending_tier, _)| *pending_tier == desired)
        {
            continue;
        }

        candidates.push((surface_dist.get(), entity, desired));
    }

    if candidates.is_empty() || in_flight >= MAX_IN_FLIGHT_PLANET_LOD_TASKS {
        return;
    }

    candidates.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let pool = AsyncComputeTaskPool::get();
    for (_, entity, desired) in candidates {
        if in_flight >= MAX_IN_FLIGHT_PLANET_LOD_TASKS {
            break;
        }
        let Ok((_, _, _, mut lod, _)) = q_bodies.get_mut(entity) else {
            continue;
        };
        if lod.pending.is_some() {
            in_flight = in_flight.saturating_sub(1);
        }
        let config = lod.config.clone();
        let surface = lod.surface.clone();
        let subs = desired.subdivisions(config.body_radius());
        let task = pool.spawn(async move { PlanetVisual::build_mesh(&config, &surface, subs) });
        lod.pending = Some((desired, task));
        in_flight += 1;
    }
}

#[cfg(test)]
mod tests {
    use bevy::asset::RenderAssetUsages;

    use super::*;
    use crate::objects::{
        planet::prepare_planet_lod,
        planet_surface::SharedPlanetAtmosphereMeshes,
        planet_type::prelude::{PlanetConfig, PlanetType},
    };

    #[test]
    fn planet_lod_tier_uses_surface_distance_with_hysteresis() {
        // Near stays Near through the 10..12 km hysteresis band.
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Near, Meters(7_000.0)),
            PlanetLodTier::Near
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Near, Meters(11_500.0)),
            PlanetLodTier::Near
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Near, Meters(12_500.0)),
            PlanetLodTier::Mid
        );

        // Mid stays Mid through both 10..12 km and 28..32 km hysteresis bands.
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Mid, Meters(11_000.0)),
            PlanetLodTier::Mid
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Mid, Meters(9_500.0)),
            PlanetLodTier::Near
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Mid, Meters(31_000.0)),
            PlanetLodTier::Mid
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Mid, Meters(33_000.0)),
            PlanetLodTier::Far
        );

        // Far jumps straight to Near when a camera teleports close (e.g. framing).
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Far, Meters(7_000.0)),
            PlanetLodTier::Near
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Far, Meters(25_000.0)),
            PlanetLodTier::Mid
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Far, Meters(40_000.0)),
            PlanetLodTier::Far
        );
    }

    #[test]
    fn planet_lod_subdivisions_shrink_monotonically_and_never_exceed_near() {
        for r in [200.0, 600.0, 1_200.0, 6_000.0] {
            let near = PlanetLodTier::Near.subdivisions(Meters(r));
            let mid = PlanetLodTier::Mid.subdivisions(Meters(r));
            let far = PlanetLodTier::Far.subdivisions(Meters(r));
            assert!(far <= mid && mid <= near);
        }
        // A 1,200 m planetoid drops dramatically from Near -> Mid -> Far.
        assert!(PlanetLodTier::Near.subdivisions(Meters(1_200.0)) >= 60);
        assert_eq!(
            PlanetLodTier::Mid.subdivisions(Meters(1_200.0)),
            PLANET_LOD_MID_SUBDIVISIONS
        );
        assert_eq!(
            PlanetLodTier::Far.subdivisions(Meters(1_200.0)),
            PLANET_LOD_FAR_SUBDIVISIONS
        );
    }

    #[test]
    fn prepare_planet_lod_far_dramatically_reduces_vertices_and_uses_render_world() {
        let cfg = PlanetConfig::new(PlanetType::Temperate, Meters(1_000.0), 42, 50_000.0);
        let near = prepare_planet_lod(cfg.clone(), PlanetLodTier::Near);
        let far = prepare_planet_lod(cfg, PlanetLodTier::Far);

        let near_verts = near.visual().mesh.count_vertices();
        let far_verts = far.visual().mesh.count_vertices();
        assert!(
            near_verts > far_verts * 15,
            "expected Far planet mesh to cut vertex count >15x (near={near_verts}, far={far_verts})"
        );
        assert_eq!(
            near.visual().mesh.asset_usage,
            RenderAssetUsages::RENDER_WORLD
        );
        assert_eq!(
            far.visual().mesh.asset_usage,
            RenderAssetUsages::RENDER_WORLD
        );
    }

    #[test]
    fn shared_atmosphere_cache_reuses_handle_for_same_top_radius() {
        let mut meshes = Assets::<Mesh>::default();
        let mut cache = SharedPlanetAtmosphereMeshes::default();
        let a = cache.mesh_for_top(1.075, &mut meshes);
        let b = cache.mesh_for_top(1.075, &mut meshes);
        let c = cache.mesh_for_top(1.095, &mut meshes);
        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_eq!(cache.len(), 2);
    }
}
