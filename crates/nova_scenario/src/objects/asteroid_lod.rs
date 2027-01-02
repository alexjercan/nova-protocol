//! Angular-size (radius-scaled surface-distance) level of detail, lazy Near
//! meshing, and shared Far pool for asteroids.
//!
//! A 125-sector streamed world (`active_radius = 2`) holds 1,500+ asteroids
//! across a 160 km cube. Building and uploading a unique `level 4..5` mesh
//! (`0.6..2.46 MiB` each) for every rock consumes >2.2 GiB of VRAM and >4 GiB
//! of CPU RAM. This module bounds asteroid VRAM to ~40 MiB across all 125
//! sectors while keeping even the largest distant rocks visible to the sector
//! horizon:
//! - **Near (`<= 80` radii, exit `92` radii)**: unique full-detail
//!   `AsteroidBody` mesh (`RENDER_WORLD`), built lazily on
//!   `AsyncComputeTaskPool` for streamed pristine rocks or uploaded directly
//!   from `AsteroidRenderMesh` for authored and carved rocks (preserving
//!   craters and scorch across eviction/re-entry). At 80 radii a rock spans
//!   ~32 px (~3.2 px per `level 2` facet) at 1080p, 45° FOV regardless of size.
//! - **Far (`> 80` radii)**: shared deterministic low-poly pool (`16`
//!   `level 2` 320-tri variants per kind = ~2.4 MiB total) + shared
//!   per-(kind, texture) material, retained all the way to the sector horizon
//!   so large rocks (up to ~672 m geometric radius, ~35 px wide at 50 km)
//!   never pop out at zero extra mesh VRAM.

use std::collections::HashMap;

use bevy::{
    camera::RenderTarget,
    prelude::*,
    tasks::{block_on, poll_once, AsyncComputeTaskPool, Task},
};
use nova_events::units::prelude::*;
use nova_gameplay::prelude::AssetRef;
use nova_ship::prelude::BodyRadius;

use super::{
    asteroid::{
        rock_identity, AsteroidMarker, AsteroidRadius, AsteroidRenderMesh, AsteroidSeed,
        AsteroidTexture,
    },
    asteroid_body::{with_render_world_usage, AsteroidBody},
    asteroid_carve::pristine_field,
    asteroid_kind::prelude::{AsteroidKind, AsteroidKindId, ASTEROID_KINDS},
    asteroid_surface::{
        asteroid_surface_material,
        prelude::{asteroid_painted, AsteroidSurfaceMaterial},
    },
    planet_lod::{active_world_camera_positions, LodNearPins},
};
use crate::loader::prelude::ScenarioCameraMarker;

/// Public surface for asteroid distance LOD.
pub mod prelude {
    pub use super::{AsteroidFarMeshPool, AsteroidLod, AsteroidLodTier};
}

/// Surface-distance / body-radius ratio at or below which an asteroid uses
/// its unique full-detail Near mesh (~32 px diameter, ~3.2 px/facet at 1080p).
pub const ASTEROID_LOD_NEAR_ENTER_RADII: f32 = 80.0;
/// Surface-distance / body-radius ratio past which a Near asteroid drops to
/// the shared low-poly Far pool mesh.
pub const ASTEROID_LOD_NEAR_EXIT_RADII: f32 = 92.0;

/// Maximum vertex bytes uploaded from ready Near rock meshes in one frame.
const ROCK_UPLOAD_BYTES: usize = 4 * 1024 * 1024;
/// Maximum concurrent lazy Near `AsteroidBody` mesh tasks on `AsyncComputeTaskPool`.
const MAX_IN_FLIGHT_ROCK_MESH_TASKS: usize = 6;

/// Extent buckets (in nominal-radius unit space) matching
/// `[ASTEROID_GEOMETRIC_FACTOR_MIN, ASTEROID_GEOMETRIC_FACTOR_MAX]`.
const POOL_EXTENT_BUCKETS: [f32; 4] = [3.8, 4.4, 5.0, 5.6];
/// Distinct deterministic rock silhouettes baked per extent bucket.
const POOL_SHAPES_PER_BUCKET: usize = 4;

/// Distance-gated mesh tier for an asteroid node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum AsteroidLodTier {
    /// Unique full-detail `AsteroidBody` mesh (or carved surface).
    Near,
    /// Shared low-poly `level 2` pool mesh + shared per-kind material,
    /// retained all the way to the sector horizon.
    Far,
}

impl AsteroidLodTier {
    /// Select target LOD tier from `current`, `surface_distance`, and
    /// `body_radius` (using `surface_distance / body_radius`) with hysteresis.
    pub fn select(current: Option<Self>, surface_distance: Meters, body_radius: Meters) -> Self {
        let radius = body_radius.get();
        let ratio = if radius > 0.0 {
            surface_distance.get() / radius
        } else {
            f32::INFINITY
        };
        match current {
            None | Some(Self::Far) => {
                if ratio <= ASTEROID_LOD_NEAR_ENTER_RADII {
                    Self::Near
                } else {
                    Self::Far
                }
            }
            Some(Self::Near) => {
                if ratio <= ASTEROID_LOD_NEAR_EXIT_RADII {
                    Self::Near
                } else {
                    Self::Far
                }
            }
        }
    }
}

/// Live LOD and lazy-mesh state on an asteroid's collider child node.
#[derive(Component, Default)]
pub struct AsteroidLod {
    active: Option<AsteroidLodTier>,
    pending: Option<Task<Mesh>>,
}

impl AsteroidLod {
    /// The LOD tier currently mounted on this asteroid node, if any.
    pub fn active_tier(&self) -> Option<AsteroidLodTier> {
        self.active
    }
}

/// Hashable key for caching shared Far-tier materials by `(kind, texture)`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum TextureCacheKey {
    Path(String),
    Handle(AssetId<Image>),
}

impl TextureCacheKey {
    fn of(texture: &AssetRef<Image>) -> Self {
        match texture {
            AssetRef::Path(path) => Self::Path(path.clone()),
            AssetRef::Handle(handle) => Self::Handle(handle.id()),
        }
    }
}

/// Shared pool of low-poly `level 2` asteroid meshes (`16` variants per kind,
/// ~38 KiB each) and per-(kind, texture) materials for Far-tier asteroids.
#[derive(Resource, Default)]
pub struct AsteroidFarMeshPool {
    /// Keyed by `(kind_str, painted)` ->
    /// `POOL_EXTENT_BUCKETS.len() * POOL_SHAPES_PER_BUCKET` handles.
    meshes: HashMap<(String, bool), Vec<Handle<Mesh>>>,
    /// Shared Far-tier material keyed by `(kind, texture)`.
    materials: HashMap<(AsteroidKindId, TextureCacheKey), Handle<AsteroidSurfaceMaterial>>,
}

impl AsteroidFarMeshPool {
    /// Pick a deterministic shared low-poly mesh handle matching `kind`, `seed`,
    /// and nearest geometric `unit_extent` bucket.
    pub fn pick_mesh(
        &mut self,
        seed: u32,
        kind: &AsteroidKindId,
        painted: bool,
        unit_extent: f32,
        meshes: &mut Assets<Mesh>,
    ) -> Handle<Mesh> {
        let key = (kind.as_str().to_string(), painted);
        let variants = self.meshes.entry(key).or_insert_with(|| {
            let kind_hash = kind.as_str().bytes().fold(0x811c_9dc5_u32, |h, b| {
                (h ^ u32::from(b)).wrapping_mul(16_777_619)
            });
            let mut handles =
                Vec::with_capacity(POOL_EXTENT_BUCKETS.len() * POOL_SHAPES_PER_BUCKET);
            for (b_idx, &extent) in POOL_EXTENT_BUCKETS.iter().enumerate() {
                for s_idx in 0..POOL_SHAPES_PER_BUCKET {
                    let variant_seed = kind_hash
                        .wrapping_add((b_idx as u32).wrapping_mul(1_009))
                        .wrapping_add((s_idx as u32).wrapping_mul(9_973))
                        ^ 0x517c_c1b7;
                    let pristine = pristine_field(variant_seed, 2.0);
                    let mesh =
                        AsteroidBody::far_pool_mesh(variant_seed, kind, painted, pristine, extent);
                    handles.push(meshes.add(mesh));
                }
            }
            handles
        });

        let bucket = nearest_extent_bucket(unit_extent);
        let shape = (seed as usize) % POOL_SHAPES_PER_BUCKET;
        variants[bucket * POOL_SHAPES_PER_BUCKET + shape].clone()
    }

    /// Return a shared Far-tier material handle for `(kind, texture)`.
    pub fn pick_material(
        &mut self,
        kind: &AsteroidKindId,
        texture: &AssetRef<Image>,
        asset_server: &AssetServer,
        materials: &mut Assets<AsteroidSurfaceMaterial>,
    ) -> Option<Handle<AsteroidSurfaceMaterial>> {
        let key = (kind.clone(), TextureCacheKey::of(texture));
        if let Some(handle) = self.materials.get(&key) {
            return Some(handle.clone());
        }
        let mat = asteroid_surface_material(texture, kind, 0, asset_server)?;
        let handle = materials.add(mat);
        self.materials.insert(key, handle.clone());
        Some(handle)
    }

    /// Total number of pooled meshes allocated across all kinds.
    #[cfg(test)]
    pub(super) fn mesh_count(&self) -> usize {
        self.meshes.values().map(Vec::len).sum()
    }
}

fn nearest_extent_bucket(unit_extent: f32) -> usize {
    POOL_EXTENT_BUCKETS
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            (unit_extent - **a)
                .abs()
                .total_cmp(&(unit_extent - **b).abs())
        })
        .map_or(0, |(idx, _)| idx)
}

/// Manage asteroid `Mesh3d` / `MeshMaterial3d` lifecycle across Near and Far
/// surface-distance tiers, streaming Near uploads under [`ROCK_UPLOAD_BYTES`]
/// per frame and lazily building streamed pristine Near meshes on
/// `AsyncComputeTaskPool`.
#[expect(
    clippy::too_many_arguments,
    reason = "ECS system coordinates meshes, materials, pool, cameras and asteroid queries"
)]
pub(super) fn sync_asteroid_lod(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<AsteroidSurfaceMaterial>>,
    mut pool: ResMut<AsteroidFarMeshPool>,
    asset_server: Res<AssetServer>,
    mut q_nodes: Query<(
        Entity,
        &ChildOf,
        &GlobalTransform,
        &mut AsteroidLod,
        Option<&AsteroidRenderMesh>,
    )>,
    q_asteroids: Query<
        (
            &AsteroidTexture,
            &AsteroidKind,
            &AsteroidSeed,
            &AsteroidRadius,
            &BodyRadius,
        ),
        With<AsteroidMarker>,
    >,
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
    if q_nodes.is_empty() {
        return;
    }
    let eyes = active_world_camera_positions(&q_cameras);
    let pinned = pins.collect();
    if eyes.is_empty() && pinned.is_empty() {
        return;
    }

    // 1. Poll any completed async Near mesh tasks first.
    let mut in_flight = 0usize;
    let mut upload_bytes = 0usize;
    for (node, parent, gt, mut lod, _) in &mut q_nodes {
        let Some(mut task) = lod.pending.take() else {
            continue;
        };
        if let Some(mesh) = block_on(poll_once(&mut task)) {
            let root = parent.parent();
            let Ok((texture, kind, seed, _, body_radius)) = q_asteroids.get(root) else {
                continue;
            };
            let surface_dist = min_surface_distance(&eyes, gt.translation(), body_radius.0);
            let body_radius_m = Meters::from_engine(body_radius.0);
            if pinned.contains(&root)
                || AsteroidLodTier::select(Some(AsteroidLodTier::Near), surface_dist, body_radius_m)
                    == AsteroidLodTier::Near
            {
                if let Some(material) =
                    asteroid_surface_material(texture, kind, **seed, &asset_server)
                {
                    upload_bytes += mesh.get_vertex_buffer_size();
                    commands.entity(node).insert((
                        Mesh3d(meshes.add(with_render_world_usage(mesh))),
                        MeshMaterial3d(materials.add(material)),
                    ));
                    lod.active = Some(AsteroidLodTier::Near);
                } else {
                    error!(
                        "sync_asteroid_lod: asteroid {:?} has unknown kind '{}' (author one of {:?})",
                        root,
                        kind.as_str(),
                        ASTEROID_KINDS
                    );
                }
            }
        } else {
            lod.pending = Some(task);
            in_flight += 1;
        }
    }

    // 2. Classify every node into Far (shared pool) / Near and collect prioritized Near work.
    let mut ready_uploads: Vec<(f32, Entity, Entity)> = Vec::new();
    let mut lazy_builds: Vec<(f32, Entity, Entity)> = Vec::new();

    for (node, parent, gt, mut lod, render_mesh) in &mut q_nodes {
        let root = parent.parent();
        let Ok((texture, kind, seed, nominal_radius, body_radius)) = q_asteroids.get(root) else {
            continue;
        };
        let is_pinned = pinned.contains(&root);
        let surface_dist = min_surface_distance(&eyes, gt.translation(), body_radius.0);
        let body_radius_m = Meters::from_engine(body_radius.0);
        let desired = if is_pinned {
            AsteroidLodTier::Near
        } else {
            AsteroidLodTier::select(lod.active, surface_dist, body_radius_m)
        };
        let priority = if is_pinned { -1.0 } else { surface_dist.get() };

        match desired {
            AsteroidLodTier::Far => {
                if lod.pending.take().is_some() {
                    in_flight = in_flight.saturating_sub(1);
                }
                if lod.active != Some(AsteroidLodTier::Far) {
                    mount_far_pool(
                        node,
                        root,
                        texture,
                        kind,
                        **seed,
                        **nominal_radius,
                        body_radius.0,
                        &mut commands,
                        &mut meshes,
                        &mut materials,
                        &mut pool,
                        &asset_server,
                    );
                    lod.active = Some(AsteroidLodTier::Far);
                }
            }
            AsteroidLodTier::Near => {
                if lod.active == Some(AsteroidLodTier::Near) {
                    continue;
                }
                if render_mesh.is_some() {
                    ready_uploads.push((priority, node, root));
                } else {
                    // Show shared Far pool proxy immediately while the async Near mesh builds.
                    if lod.active != Some(AsteroidLodTier::Far) {
                        mount_far_pool(
                            node,
                            root,
                            texture,
                            kind,
                            **seed,
                            **nominal_radius,
                            body_radius.0,
                            &mut commands,
                            &mut meshes,
                            &mut materials,
                            &mut pool,
                            &asset_server,
                        );
                        lod.active = Some(AsteroidLodTier::Far);
                    }
                    if lod.pending.is_none() {
                        lazy_builds.push((priority, node, root));
                    }
                }
            }
        }
    }

    // 3. Upload ready Near meshes (authored or carved) nearest-first under ROCK_UPLOAD_BYTES.
    ready_uploads.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut uploaded_any = upload_bytes > 0;
    for (_, node, root) in ready_uploads {
        let Ok((_, _, _, mut lod, Some(render_mesh))) = q_nodes.get_mut(node) else {
            continue;
        };
        let bytes = render_mesh.get_vertex_buffer_size();
        if uploaded_any && upload_bytes + bytes > ROCK_UPLOAD_BYTES {
            break;
        }
        let Ok((texture, kind, seed, _, _)) = q_asteroids.get(root) else {
            continue;
        };
        let Some(material) = asteroid_surface_material(texture, kind, **seed, &asset_server) else {
            error!(
                "sync_asteroid_lod: asteroid {root:?} is made of '{}', which is not a kind. \
                 Author one of {:?}.",
                kind.as_str(),
                ASTEROID_KINDS
            );
            lod.active = Some(AsteroidLodTier::Far);
            continue;
        };
        upload_bytes += bytes;
        uploaded_any = true;
        commands.entity(node).insert((
            Mesh3d(meshes.add(with_render_world_usage(render_mesh.0.clone()))),
            MeshMaterial3d(materials.add(material)),
        ));
        lod.active = Some(AsteroidLodTier::Near);
    }

    // 4. Spawn bounded async Near builds for streamed pristine rocks, nearest-first.
    if !lazy_builds.is_empty() && in_flight < MAX_IN_FLIGHT_ROCK_MESH_TASKS {
        lazy_builds.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let task_pool = AsyncComputeTaskPool::get();
        for (_, node, root) in lazy_builds {
            if in_flight >= MAX_IN_FLIGHT_ROCK_MESH_TASKS {
                break;
            }
            let Ok((texture, kind, seed, nominal_radius, _)) = q_asteroids.get(root) else {
                continue;
            };
            let Ok((_, _, _, mut lod, _)) = q_nodes.get_mut(node) else {
                continue;
            };
            if lod.pending.is_some() {
                continue;
            }
            let identity =
                rock_identity(**seed, Meters::from_engine(**nominal_radius), kind, texture);
            let task = task_pool.spawn(async move { identity.body().mesh() });
            lod.pending = Some(task);
            in_flight += 1;
        }
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "helper mounts a shared Far pool mesh and material onto one asteroid node"
)]
fn mount_far_pool(
    node: Entity,
    root: Entity,
    texture: &AsteroidTexture,
    kind: &AsteroidKind,
    seed: u32,
    nominal_radius: f32,
    body_radius: f32,
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<AsteroidSurfaceMaterial>,
    pool: &mut AsteroidFarMeshPool,
    asset_server: &AssetServer,
) {
    let Some(material) = pool.pick_material(kind, texture, asset_server, materials) else {
        error!(
            "sync_asteroid_lod: asteroid {root:?} has unknown kind '{}' (author one of {:?})",
            kind.as_str(),
            ASTEROID_KINDS
        );
        return;
    };
    let painted = asteroid_painted(kind, texture);
    let unit_extent = (body_radius / nominal_radius.max(1e-3)).max(1.0);
    let mesh = pool.pick_mesh(seed, kind, painted, unit_extent, meshes);
    commands
        .entity(node)
        .insert((Mesh3d(mesh), MeshMaterial3d(material)));
}

fn min_surface_distance(eyes: &[Vec3], world_pos: Vec3, body_radius_engine: f32) -> Meters {
    let center_dist = eyes
        .iter()
        .map(|eye| eye.distance(world_pos))
        .fold(f32::INFINITY, f32::min);
    Meters::from_engine((center_dist - body_radius_engine).max(0.0))
}

#[cfg(test)]
mod tests {
    use avian3d::prelude::Collider;
    use bevy::asset::RenderAssetUsages;
    use nova_ship::prelude::{LockSignature, RadarOccluder};

    use super::*;
    use crate::objects::{
        asteroid::{prepare_asteroid_geometry, prepare_streamed_asteroid_geometry},
        asteroid_kind::prelude::{KIND_ICE, KIND_ROCK},
    };

    #[test]
    fn asteroid_lod_tier_uses_radius_scaled_surface_distance_with_hysteresis() {
        let r = Meters(200.0);
        // Initial selection uses enter threshold (80 radii = 16 km for R = 200 m).
        assert_eq!(
            AsteroidLodTier::select(None, Meters(15_000.0), r),
            AsteroidLodTier::Near
        );
        assert_eq!(
            AsteroidLodTier::select(None, Meters(17_000.0), r),
            AsteroidLodTier::Far
        );

        // Near holds across 80..92 radii hysteresis band (16.0..18.4 km).
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Near), Meters(18_000.0), r),
            AsteroidLodTier::Near
        );
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Near), Meters(19_000.0), r),
            AsteroidLodTier::Far
        );

        // Far holds above 80 radii and upgrades at <= 80 radii.
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Far), Meters(17_000.0), r),
            AsteroidLodTier::Far
        );
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Far), Meters(15_500.0), r),
            AsteroidLodTier::Near
        );

        // Large open-world rock (672 m geometric radius) stays Near out to ~53.8 km.
        assert_eq!(
            AsteroidLodTier::select(None, Meters(50_000.0), Meters(672.0)),
            AsteroidLodTier::Near
        );
    }

    #[test]
    fn far_pool_reuses_fixed_16_handles_per_kind_with_render_world_usage() {
        let mut meshes = Assets::<Mesh>::default();
        let mut pool = AsteroidFarMeshPool::default();
        let rock_kind: AsteroidKindId = KIND_ROCK.into();
        let ice_kind: AsteroidKindId = KIND_ICE.into();

        // 200 distinct seeds & extents still allocate only 16 meshes per kind.
        for seed in 0..200u32 {
            let extent = 3.5 + (seed % 25) as f32 * 0.1;
            let h1 = pool.pick_mesh(seed, &rock_kind, true, extent, &mut meshes);
            let h2 = pool.pick_mesh(seed, &rock_kind, true, extent, &mut meshes);
            assert_eq!(h1, h2, "pool pick must be deterministic for a seed");
            let m = meshes.get(&h1).expect("pooled mesh exists");
            assert_eq!(m.asset_usage, RenderAssetUsages::RENDER_WORLD);
            assert_eq!(
                m.count_vertices(),
                320 * 3,
                "level 2 mesh has 320 flat tris"
            );
        }
        assert_eq!(pool.mesh_count(), 16);

        let _ = pool.pick_mesh(7, &ice_kind, true, 4.5, &mut meshes);
        assert_eq!(pool.mesh_count(), 32);
    }

    #[test]
    fn streamed_asteroid_prep_omits_render_mesh_while_matching_collider_extent() {
        let kind: AsteroidKindId = KIND_ROCK.into();
        let tex: AssetRef<Image> = "base/textures/asteroid.png".into();
        let full = prepare_asteroid_geometry(123, Meters(45.0), &kind, &tex);
        let streamed = prepare_streamed_asteroid_geometry(123, Meters(45.0), &kind, &tex);

        assert!(full.has_mesh());
        assert!(!streamed.has_mesh());
        assert!(
            (full.unit_extent() - streamed.unit_extent()).abs() < 1e-4,
            "streamed prep must derive identical geometric extent"
        );
    }

    #[test]
    fn sync_asteroid_lod_pools_far_mesh_preserving_physics_and_restores_carved_mesh() {
        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()));
        app.init_asset::<Mesh>();
        app.init_asset::<Image>();
        app.init_asset::<AsteroidSurfaceMaterial>();
        app.init_resource::<AsteroidFarMeshPool>();
        app.add_systems(Update, sync_asteroid_lod);

        let cam = app
            .world_mut()
            .spawn((
                ScenarioCameraMarker,
                Camera3d::default(),
                Camera::default(),
                GlobalTransform::from_translation(Vec3::ZERO),
            ))
            .id();

        let kind: AsteroidKindId = KIND_ROCK.into();
        let tex: AssetRef<Image> = AssetRef::default();
        let carved_mesh =
            prepare_asteroid_geometry(77, Meters(20.0), &kind, &tex).take_mesh_for_test();
        let expected_verts = carved_mesh.count_vertices();

        let root = app
            .world_mut()
            .spawn((
                AsteroidMarker,
                AsteroidTexture(tex),
                AsteroidKind(kind),
                AsteroidSeed(77),
                AsteroidRadius(2.0),
                BodyRadius(9.0), // 90 m geometric radius -> Near exit at 8.28 km
                LockSignature(10.0),
            ))
            .id();
        let node = app
            .world_mut()
            .spawn((
                ChildOf(root),
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, 500.0)), // 5 km (~55 R) -> Near
                AsteroidLod::default(),
                AsteroidRenderMesh(carved_mesh),
                Collider::sphere(1.0),
                RadarOccluder,
            ))
            .id();

        // Step 1: Near (5 km) mounts unique carved mesh as RENDER_WORLD.
        app.update();
        assert_eq!(
            app.world().get::<AsteroidLod>(node).unwrap().active_tier(),
            Some(AsteroidLodTier::Near)
        );
        let near_handle = app
            .world()
            .get::<Mesh3d>(node)
            .expect("Near mesh mounted")
            .0
            .clone();
        {
            let meshes = app.world().resource::<Assets<Mesh>>();
            let m = meshes.get(&near_handle).expect("uploaded mesh asset");
            assert_eq!(m.count_vertices(), expected_verts);
            assert_eq!(m.asset_usage, RenderAssetUsages::RENDER_WORLD);
        }

        // Step 2: Move camera 60 km away -> Far mounts shared 320-tri pool mesh
        // (never pops out) while preserving physics/radar & AsteroidRenderMesh.
        app.world_mut()
            .entity_mut(cam)
            .insert(GlobalTransform::from_translation(Vec3::new(
                0.0, 0.0, -5_500.0,
            )));
        app.update();
        assert_eq!(
            app.world().get::<AsteroidLod>(node).unwrap().active_tier(),
            Some(AsteroidLodTier::Far)
        );
        let far_handle = app
            .world()
            .get::<Mesh3d>(node)
            .expect("Far keeps shared pool Mesh3d so distant rocks never pop out")
            .0
            .clone();
        assert_ne!(far_handle, near_handle);
        {
            let meshes = app.world().resource::<Assets<Mesh>>();
            let m = meshes.get(&far_handle).expect("shared pool mesh asset");
            assert_eq!(m.count_vertices(), 320 * 3);
            assert_eq!(m.asset_usage, RenderAssetUsages::RENDER_WORLD);
        }
        assert!(
            app.world().get::<Collider>(node).is_some(),
            "Collider must remain live"
        );
        assert!(
            app.world().get::<RadarOccluder>(node).is_some(),
            "RadarOccluder must remain live"
        );
        assert!(
            app.world().get::<LockSignature>(root).is_some(),
            "LockSignature must remain live"
        );
        assert!(
            app.world().get::<AsteroidRenderMesh>(node).is_some(),
            "carved AsteroidRenderMesh must be retained for Near re-entry"
        );

        // Step 3: Return within 5 km -> restores exact carved mesh from AsteroidRenderMesh.
        app.world_mut()
            .entity_mut(cam)
            .insert(GlobalTransform::from_translation(Vec3::ZERO));
        app.update();
        assert_eq!(
            app.world().get::<AsteroidLod>(node).unwrap().active_tier(),
            Some(AsteroidLodTier::Near)
        );
        let restored = app
            .world()
            .get::<Mesh3d>(node)
            .expect("re-entered Near mesh")
            .0
            .clone();
        let meshes = app.world().resource::<Assets<Mesh>>();
        assert_eq!(
            meshes.get(&restored).unwrap().count_vertices(),
            expected_verts
        );
    }

    #[test]
    fn sync_asteroid_lod_pins_far_rock_to_near_for_map_or_lock_and_returns_to_pool() {
        use crate::objects::planet_lod::LodNearPin;

        let mut app = App::new();
        app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()));
        app.init_asset::<Mesh>();
        app.init_asset::<Image>();
        app.init_asset::<AsteroidSurfaceMaterial>();
        app.init_resource::<AsteroidFarMeshPool>();
        app.add_systems(Update, sync_asteroid_lod);

        app.world_mut().spawn((
            ScenarioCameraMarker,
            Camera3d::default(),
            Camera::default(),
            GlobalTransform::from_translation(Vec3::ZERO),
        ));

        let kind: AsteroidKindId = KIND_ROCK.into();
        let tex: AssetRef<Image> = AssetRef::default();
        let unique_mesh =
            prepare_asteroid_geometry(91, Meters(20.0), &kind, &tex).take_mesh_for_test();
        let unique_verts = unique_mesh.count_vertices();

        // 60 km away (~666 R for a 90 m rock) -> Far pool normally.
        let root = app
            .world_mut()
            .spawn((
                AsteroidMarker,
                AsteroidTexture(tex),
                AsteroidKind(kind),
                AsteroidSeed(91),
                AsteroidRadius(2.0),
                BodyRadius(9.0),
            ))
            .id();
        let node = app
            .world_mut()
            .spawn((
                ChildOf(root),
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, 6_000.0)),
                AsteroidLod::default(),
                AsteroidRenderMesh(unique_mesh),
            ))
            .id();

        app.update();
        assert_eq!(
            app.world().get::<AsteroidLod>(node).unwrap().active_tier(),
            Some(AsteroidLodTier::Far)
        );

        // Pinning upgrades the distant rock to its unique Near silhouette.
        let pin = app.world_mut().spawn(LodNearPin(Some(root))).id();
        app.update();
        assert_eq!(
            app.world().get::<AsteroidLod>(node).unwrap().active_tier(),
            Some(AsteroidLodTier::Near)
        );
        let near_handle = app.world().get::<Mesh3d>(node).unwrap().0.clone();
        assert_eq!(
            app.world()
                .resource::<Assets<Mesh>>()
                .get(&near_handle)
                .unwrap()
                .count_vertices(),
            unique_verts
        );

        // Clearing the pin returns the distant rock to the shared Far pool.
        app.world_mut().entity_mut(pin).insert(LodNearPin(None));
        app.update();
        assert_eq!(
            app.world().get::<AsteroidLod>(node).unwrap().active_tier(),
            Some(AsteroidLodTier::Far)
        );
    }
}
