//! Angular-size (radius-scaled surface-distance) level of detail for spawned
//! planet meshes.
//!
//! A 125-sector streamed world (`active_radius = 2`) holds ~220 planetoids
//! across a 160 km cube. Meshing every one of them at production 20 m facets
//! (`sub = 34..69`, `3..12 MiB` each) consumes ~1.5 GiB of vertex VRAM for
//! distant dots tens of kilometers away. This module keeps nearby worlds at
//! full [`PLANET_FACET_TARGET`] fidelity while stepping distant worlds down to
//! Mid (`sub <= 22`, ~1.27 MiB) and Far (`sub <= 10`, ~290 KiB), measured by
//! **surface distance divided by body radius** so large campaign backdrops and
//! gas giants (whose storms are vertex-painted) never lose detail while filling
//! the screen, and every transition occurs below ~4 px per facet at 1080p.

use bevy::{
    camera::RenderTarget,
    ecs::system::SystemParam,
    prelude::*,
    tasks::{block_on, poll_once, AsyncComputeTaskPool, Task},
};
use nova_events::units::prelude::*;
use nova_gameplay::prelude::PlayerSpaceshipMarker;
use nova_hud::prelude::TargetInsetLastFramed;
use nova_ship::prelude::{BodyRadius, CombatLock, TravelLock};

use super::{
    planet::PlanetMarker,
    planet_surface::prelude::{planet_subdivisions, PlanetVisual},
    planet_type::prelude::{PlanetConfig, PlanetSurface},
};
use crate::loader::prelude::ScenarioCameraMarker;

/// Public surface for planet distance LOD.
pub mod prelude {
    pub use super::{LodNearPin, PlanetLod, PlanetLodTier};
}

/// Pins one world-root entity (planet or asteroid) to full `Near` detail while
/// an offscreen zoom camera (such as the Map preview) is filming it.
#[derive(Component, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LodNearPin(pub Option<Entity>);

/// World-root entities currently scoped close up by the target viewfinder or
/// Map preview so they upgrade to `Near` regardless of main-camera distance.
#[derive(SystemParam)]
pub(super) struct LodNearPins<'w, 's> {
    pins: Query<'w, 's, &'static LodNearPin>,
    locks: Query<
        'w,
        's,
        (Option<&'static CombatLock>, Option<&'static TravelLock>),
        With<PlayerSpaceshipMarker>,
    >,
    inset: Query<'w, 's, &'static TargetInsetLastFramed>,
}

impl LodNearPins<'_, '_> {
    /// Collect the distinct root entities pinned to `Near` this frame.
    pub(super) fn collect(&self) -> Vec<Entity> {
        let mut out = Vec::new();
        let mut push = |entity: Entity| {
            if !out.contains(&entity) {
                out.push(entity);
            }
        };
        for pin in &self.pins {
            if let Some(entity) = pin.0 {
                push(entity);
            }
        }
        for (combat, travel) in &self.locks {
            if let Some(entity) = combat.and_then(|lock| lock.0) {
                push(entity);
            }
            if let Some(entity) = travel.and_then(|lock| lock.0) {
                push(entity);
            }
        }
        for framed in &self.inset {
            push(framed.target);
        }
        out
    }
}

/// Surface-distance / body-radius ratio at or below which a planet upgrades
/// to full [`PLANET_FACET_TARGET`] detail (~3.7 px/facet at 1080p, 45° FOV).
pub const PLANET_LOD_NEAR_ENTER_RADII: f32 = 16.0;
/// Surface-distance / body-radius ratio past which a full-detail planet steps down.
pub const PLANET_LOD_NEAR_EXIT_RADII: f32 = 19.0;
/// Surface-distance / body-radius ratio at or below which a Far planet upgrades
/// to Mid (~3.9 px/facet at 1080p, 45° FOV).
pub const PLANET_LOD_MID_ENTER_RADII: f32 = 33.0;
/// Surface-distance / body-radius ratio past which a Mid planet steps down to Far.
pub const PLANET_LOD_MID_EXIT_RADII: f32 = 38.0;

/// Maximum icosphere subdivisions at the Mid tier (~1.27 MiB unindexed).
pub const PLANET_LOD_MID_SUBDIVISIONS: u32 = 22;
/// Maximum icosphere subdivisions at the Far tier (~290 KiB unindexed).
pub const PLANET_LOD_FAR_SUBDIVISIONS: u32 = 10;

/// Maximum concurrent planet LOD mesh rebuild tasks on `AsyncComputeTaskPool`.
const MAX_IN_FLIGHT_PLANET_LOD_TASKS: usize = 4;

/// Angular-size mesh density tier for a planet body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum PlanetLodTier {
    /// Full [`PLANET_FACET_TARGET`] production mesh (`<= 16` radii surface distance).
    Near,
    /// Medium-distance mesh capped at [`PLANET_LOD_MID_SUBDIVISIONS`] (`16..33` radii).
    Mid,
    /// Low-memory distant mesh capped at [`PLANET_LOD_FAR_SUBDIVISIONS`] (`> 33` radii).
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

    /// Select the target LOD tier from `current`, `surface_distance`, and
    /// `body_radius` (using `surface_distance / body_radius`) with hysteresis
    /// to prevent boundary thrashing.
    pub fn select(current: Self, surface_distance: Meters, body_radius: Meters) -> Self {
        let radius = body_radius.get();
        let ratio = if radius > 0.0 {
            surface_distance.get() / radius
        } else {
            f32::INFINITY
        };
        match current {
            Self::Near => {
                if ratio <= PLANET_LOD_NEAR_EXIT_RADII {
                    Self::Near
                } else if ratio <= PLANET_LOD_MID_ENTER_RADII {
                    Self::Mid
                } else {
                    Self::Far
                }
            }
            Self::Mid => {
                if ratio <= PLANET_LOD_NEAR_ENTER_RADII {
                    Self::Near
                } else if ratio > PLANET_LOD_MID_EXIT_RADII {
                    Self::Far
                } else {
                    Self::Mid
                }
            }
            Self::Far => {
                if ratio <= PLANET_LOD_NEAR_ENTER_RADII {
                    Self::Near
                } else if ratio <= PLANET_LOD_MID_ENTER_RADII {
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
    pins: LodNearPins,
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
    let pinned = pins.collect();
    if eyes.is_empty() && pinned.is_empty() {
        return;
    }

    // 2. Evaluate surface distance (and close-up pins) and collect transitions nearest-first.
    let mut candidates: Vec<(f32, Entity, PlanetLodTier)> = Vec::new();
    for (entity, parent, gt, mut lod, _) in &mut q_bodies {
        let root = parent.parent();
        let Ok(body_radius) = q_planets.get(root) else {
            continue;
        };
        let is_pinned = pinned.contains(&root);
        let pos = gt.translation();
        let center_dist = eyes
            .iter()
            .map(|eye| eye.distance(pos))
            .fold(f32::INFINITY, f32::min);
        let surface_dist = Meters::from_engine((center_dist - body_radius.0).max(0.0));
        let body_radius_m = Meters::from_engine(body_radius.0);
        let desired = if is_pinned {
            PlanetLodTier::Near
        } else {
            PlanetLodTier::select(lod.active, surface_dist, body_radius_m)
        };

        if desired == lod.active {
            if lod.pending.take().is_some() {
                in_flight = in_flight.saturating_sub(1);
            }
            continue;
        }

        // Skip rebuild if the target tier already resolves to the same subdivision count.
        let config_radius = lod.config.body_radius();
        if desired.subdivisions(config_radius) == lod.active.subdivisions(config_radius) {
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

        // Cancel a superseded task on a pinned body right away so it does not
        // block the Near upgrade behind an in-flight downgrade.
        if is_pinned && lod.pending.take().is_some() {
            in_flight = in_flight.saturating_sub(1);
        }

        let priority = if is_pinned { -1.0 } else { surface_dist.get() };
        candidates.push((priority, entity, desired));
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
    fn planet_lod_tier_uses_radius_scaled_surface_distance_with_hysteresis() {
        let r = Meters(1_000.0);
        // Near stays Near through the 16..19 radii hysteresis band.
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Near, Meters(10_000.0), r),
            PlanetLodTier::Near
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Near, Meters(18_500.0), r),
            PlanetLodTier::Near
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Near, Meters(19_500.0), r),
            PlanetLodTier::Mid
        );

        // Mid stays Mid through both 16..19 and 33..38 radii hysteresis bands.
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Mid, Meters(17_000.0), r),
            PlanetLodTier::Mid
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Mid, Meters(15_500.0), r),
            PlanetLodTier::Near
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Mid, Meters(37_000.0), r),
            PlanetLodTier::Mid
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Mid, Meters(39_000.0), r),
            PlanetLodTier::Far
        );

        // Far jumps straight to Near when a camera teleports close (e.g. framing).
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Far, Meters(10_000.0), r),
            PlanetLodTier::Near
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Far, Meters(30_000.0), r),
            PlanetLodTier::Mid
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Far, Meters(40_000.0), r),
            PlanetLodTier::Far
        );

        // Large campaign backdrop planets stay full Near detail from the scenario origin.
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Near, Meters(15_400.0), Meters(4_600.0)),
            PlanetLodTier::Near,
            "Spare Parts 4.6 km ice world at 15.4 km surface dist (3.35 R) stays Near"
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Near, Meters(37_000.0), Meters(8_000.0)),
            PlanetLodTier::Near,
            "Cold Start / Close Call 8 km gas giant at 37 km surface dist (4.63 R) stays Near"
        );
        assert_eq!(
            PlanetLodTier::select(PlanetLodTier::Near, Meters(37_000.0), Meters(4_000.0)),
            PlanetLodTier::Near,
            "Cold Start / Close Call 4 km dust world at 37 km surface dist (9.25 R) stays Near"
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

    #[test]
    fn sync_planet_lod_pins_far_planet_to_near_for_map_or_lock_and_releases() {
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()));
        app.init_asset::<Mesh>();
        app.add_systems(PostUpdate, sync_planet_lod);

        app.world_mut().spawn((
            ScenarioCameraMarker,
            Camera3d::default(),
            Camera::default(),
            GlobalTransform::from_translation(Vec3::ZERO),
        ));

        let cfg = PlanetConfig::new(PlanetType::Temperate, Meters(1_000.0), 17, 50_000.0);
        let prepared = prepare_planet_lod(cfg.clone(), PlanetLodTier::Far);
        let far_mesh = app
            .world_mut()
            .resource_mut::<Assets<Mesh>>()
            .add(prepared.visual().mesh.clone());
        let far_verts = app
            .world()
            .resource::<Assets<Mesh>>()
            .get(&far_mesh)
            .unwrap()
            .count_vertices();
        let surface = prepared.visual().surface.clone();

        // 50 km away (~50 R) -> well past the 38 R Far threshold.
        let root = app
            .world_mut()
            .spawn((PlanetMarker, BodyRadius(cfg.body_radius().to_engine())))
            .id();
        let body = app
            .world_mut()
            .spawn((
                ChildOf(root),
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, 5_000.0)),
                PlanetLod::new(cfg, surface, PlanetLodTier::Far),
                Mesh3d(far_mesh),
            ))
            .id();

        let wait_tier = |app: &mut App, expected: PlanetLodTier| {
            for _ in 0..400 {
                app.update();
                if app.world().get::<PlanetLod>(body).unwrap().active_tier() == expected {
                    return;
                }
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            panic!(
                "planet LOD did not reach {:?} (stuck at {:?})",
                expected,
                app.world().get::<PlanetLod>(body).unwrap().active_tier()
            );
        };

        // Without a pin the distant planet stays Far.
        app.update();
        assert_eq!(
            app.world().get::<PlanetLod>(body).unwrap().active_tier(),
            PlanetLodTier::Far
        );

        // Pinning via LodNearPin (Map preview) upgrades the far planet to Near.
        let pin = app.world_mut().spawn(LodNearPin(Some(root))).id();
        wait_tier(&mut app, PlanetLodTier::Near);
        let near_handle = app.world().get::<Mesh3d>(body).unwrap().0.clone();
        let near_verts = app
            .world()
            .resource::<Assets<Mesh>>()
            .get(&near_handle)
            .unwrap()
            .count_vertices();
        assert!(near_verts > far_verts * 15);

        // Releasing the pin steps it back down to Far.
        app.world_mut().entity_mut(pin).insert(LodNearPin(None));
        wait_tier(&mut app, PlanetLodTier::Far);

        // A player GOTO TravelLock (viewfinder) also pins it to Near.
        let player = app
            .world_mut()
            .spawn((PlayerSpaceshipMarker, TravelLock(Some(root))))
            .id();
        wait_tier(&mut app, PlanetLodTier::Near);

        // Dropping the lock releases it back to Far.
        app.world_mut().entity_mut(player).insert(TravelLock(None));
        wait_tier(&mut app, PlanetLodTier::Far);
    }
}
