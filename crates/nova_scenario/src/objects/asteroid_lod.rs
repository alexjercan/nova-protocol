//! Angular-size (radius-scaled surface-distance) level of detail, lazy
//! multi-tier meshing, and shared Far pool for asteroids.
//!
//! A 125-sector streamed world (`active_radius = 2`) holds 1,500+ asteroids
//! across a 160 km cube, and authored scenes like *Spare Parts* place dozens
//! of large framing boulders (`level 4..5`, `15,360..61,440` verts each) at
//! `16..80` radii from the flight corridor. Stepping pristine asteroids across
//! four radius-scaled tiers keeps every transition at or below ~4 px/facet at
//! 1080p / 45° FOV while cutting framing vertex load by ~45–60% and bounding
//! 125-sector VRAM:
//! - **Near (`<= 16` radii, exit `19` radii, or `LodNearPin`, or carved inside
//!   `80` radii)**: full native `level 2..5` mesh (or carved surface from
//!   `AsteroidRenderMesh`).
//! - **MidHigh (`16..33` radii, exit `38` radii)**: exact seeded silhouette
//!   capped at `level 4` (`5,120` tris / `15,360` verts — 4× fewer than
//!   `level 5`). Rocks whose native level is already `<= 4` skip rebuilding.
//! - **Mid (`33..80` radii, exit `92` radii)**: exact seeded silhouette capped
//!   at `level 3` (`1,280` tris / `3,840` verts — 16× fewer than `level 5`).
//!   Rocks whose native level is already `<= 3` skip rebuilding.
//! - **Far (`> 80` radii)**: shared deterministic low-poly pool (`16`
//!   `level 2` 320-tri variants per kind = ~2.4 MiB total) + shared
//!   per-(kind, texture) material, retained all the way to the sector horizon
//!   so large rocks never pop out at zero extra mesh VRAM.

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
    asteroid_body::{asteroid_native_level, with_render_world_usage, AsteroidBody},
    asteroid_carve::{pristine_field, AsteroidField, AsteroidFieldSeeding},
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
/// its full native mesh (~4.0 px avg facet for `level 4` at 1080p, 45° FOV).
pub const ASTEROID_LOD_NEAR_ENTER_RADII: f32 = 16.0;
/// Surface-distance / body-radius ratio past which a Near asteroid steps down.
pub const ASTEROID_LOD_NEAR_EXIT_RADII: f32 = 19.0;
/// Surface-distance / body-radius ratio at or below which a Mid asteroid
/// upgrades to MidHigh (`level <= 4`, ~4.0 px avg facet for `level 3` at 33 R).
pub const ASTEROID_LOD_MID_HIGH_ENTER_RADII: f32 = 33.0;
/// Surface-distance / body-radius ratio past which a MidHigh asteroid steps down.
pub const ASTEROID_LOD_MID_HIGH_EXIT_RADII: f32 = 38.0;
/// Surface-distance / body-radius ratio at or below which a Far asteroid
/// upgrades to a unique-silhouette mesh (~32 px diameter, ~3.4 px/facet at 1080p).
pub const ASTEROID_LOD_MID_ENTER_RADII: f32 = 80.0;
/// Surface-distance / body-radius ratio past which a Mid asteroid drops to the
/// shared low-poly Far pool mesh.
pub const ASTEROID_LOD_MID_EXIT_RADII: f32 = 92.0;

/// Maximum icosphere subdivision level for [`AsteroidLodTier::MidHigh`] (`5,120` tris).
pub const ASTEROID_LOD_MID_HIGH_MAX_LEVEL: usize = 4;
/// Maximum icosphere subdivision level for [`AsteroidLodTier::Mid`] (`1,280` tris).
pub const ASTEROID_LOD_MID_MAX_LEVEL: usize = 3;

/// Maximum vertex bytes uploaded from ready Near rock meshes in one frame.
const ROCK_UPLOAD_BYTES: usize = 4 * 1024 * 1024;
/// Maximum concurrent async asteroid LOD mesh tasks on `AsyncComputeTaskPool`.
const MAX_IN_FLIGHT_ROCK_MESH_TASKS: usize = 8;

/// Extent buckets (in nominal-radius unit space) matching
/// `[ASTEROID_GEOMETRIC_FACTOR_MIN, ASTEROID_GEOMETRIC_FACTOR_MAX]`.
const POOL_EXTENT_BUCKETS: [f32; 4] = [3.8, 4.4, 5.0, 5.6];
/// Distinct deterministic rock silhouettes baked per extent bucket.
const POOL_SHAPES_PER_BUCKET: usize = 4;

/// Angular-size mesh tier for an asteroid node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Reflect)]
pub enum AsteroidLodTier {
    /// Full native `AsteroidBody` mesh (or carved surface).
    Near,
    /// Exact seeded silhouette capped at `level 4` (`5,120` tris / `15,360` verts).
    MidHigh,
    /// Exact seeded silhouette capped at `level 3` (`1,280` tris / `3,840` verts).
    Mid,
    /// Shared low-poly `level 2` pool mesh + shared per-kind material,
    /// retained all the way to the sector horizon.
    Far,
}

impl AsteroidLodTier {
    /// Effective icosphere subdivision level for a rock whose native level is
    /// `native_level`.
    pub fn effective_level(self, native_level: usize) -> usize {
        match self {
            Self::Near => native_level,
            Self::MidHigh => native_level.min(ASTEROID_LOD_MID_HIGH_MAX_LEVEL),
            Self::Mid => native_level.min(ASTEROID_LOD_MID_MAX_LEVEL),
            Self::Far => 2,
        }
    }

    /// Select target LOD tier from `current`, `surface_distance`, and
    /// `body_radius` (using `surface_distance / body_radius`) with hysteresis
    /// on every boundary.
    pub fn select(current: Option<Self>, surface_distance: Meters, body_radius: Meters) -> Self {
        let radius = body_radius.get();
        let ratio = if radius > 0.0 {
            surface_distance.get() / radius
        } else {
            f32::INFINITY
        };
        let from_enter = || {
            if ratio <= ASTEROID_LOD_NEAR_ENTER_RADII {
                Self::Near
            } else if ratio <= ASTEROID_LOD_MID_HIGH_ENTER_RADII {
                Self::MidHigh
            } else if ratio <= ASTEROID_LOD_MID_ENTER_RADII {
                Self::Mid
            } else {
                Self::Far
            }
        };
        match current {
            None | Some(Self::Far) => from_enter(),
            Some(Self::Near) => {
                if ratio <= ASTEROID_LOD_NEAR_EXIT_RADII {
                    Self::Near
                } else if ratio <= ASTEROID_LOD_MID_HIGH_ENTER_RADII {
                    Self::MidHigh
                } else if ratio <= ASTEROID_LOD_MID_ENTER_RADII {
                    Self::Mid
                } else {
                    Self::Far
                }
            }
            Some(Self::MidHigh) => {
                if ratio <= ASTEROID_LOD_NEAR_ENTER_RADII {
                    Self::Near
                } else if ratio <= ASTEROID_LOD_MID_HIGH_EXIT_RADII {
                    Self::MidHigh
                } else if ratio <= ASTEROID_LOD_MID_ENTER_RADII {
                    Self::Mid
                } else {
                    Self::Far
                }
            }
            Some(Self::Mid) => {
                if ratio <= ASTEROID_LOD_NEAR_ENTER_RADII {
                    Self::Near
                } else if ratio <= ASTEROID_LOD_MID_HIGH_ENTER_RADII {
                    Self::MidHigh
                } else if ratio <= ASTEROID_LOD_MID_EXIT_RADII {
                    Self::Mid
                } else {
                    Self::Far
                }
            }
        }
    }
}

/// Resolve desired LOD tier accounting for close-up pins and carved rocks.
///
/// Pinned rocks (viewfinder / Map preview) always promote to `Near`. Carved
/// rocks retain their exact carved `AsteroidRenderMesh` (`Near`) anywhere
/// inside `80 R` and only pool past `92 R`.
fn desired_tier(
    current: Option<AsteroidLodTier>,
    surface_dist: Meters,
    body_radius: Meters,
    is_pinned: bool,
    is_carved: bool,
) -> AsteroidLodTier {
    if is_pinned {
        return AsteroidLodTier::Near;
    }
    let tier = AsteroidLodTier::select(current, surface_dist, body_radius);
    if is_carved && tier != AsteroidLodTier::Far {
        AsteroidLodTier::Near
    } else {
        tier
    }
}

/// Live LOD and lazy-mesh state on an asteroid's collider child node.
#[derive(Component, Default)]
pub struct AsteroidLod {
    active: Option<AsteroidLodTier>,
    pending: Option<(AsteroidLodTier, Task<Mesh>)>,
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

/// Manage asteroid `Mesh3d` / `MeshMaterial3d` lifecycle across Near, MidHigh,
/// Mid, and Far angular-size tiers, streaming ready uploads under
/// [`ROCK_UPLOAD_BYTES`] per frame and lazily building capped-level pristine
/// meshes on `AsyncComputeTaskPool`.
#[expect(
    clippy::too_many_arguments,
    reason = "ECS system coordinates meshes, materials, pool, cameras and asteroid queries"
)]
#[expect(
    clippy::type_complexity,
    reason = "asteroid node query inspects LOD state, cached render mesh, and carve markers"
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
        Has<AsteroidField>,
        Has<AsteroidFieldSeeding>,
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

    // 1. Poll any completed async LOD mesh tasks first.
    let mut in_flight = 0usize;
    let mut upload_bytes = 0usize;
    for (node, parent, gt, mut lod, render_mesh, has_field, has_seeding) in &mut q_nodes {
        let Some((target_tier, mut task)) = lod.pending.take() else {
            continue;
        };
        if let Some(mesh) = block_on(poll_once(&mut task)) {
            let root = parent.parent();
            let Ok((texture, kind, seed, nominal_radius, body_radius)) = q_asteroids.get(root)
            else {
                continue;
            };
            let surface_dist = min_surface_distance(&eyes, gt.translation(), body_radius.0);
            let body_radius_m = Meters::from_engine(body_radius.0);
            let is_pinned = pinned.contains(&root);
            let is_carved = has_field || has_seeding;
            let desired = desired_tier(
                Some(target_tier),
                surface_dist,
                body_radius_m,
                is_pinned,
                is_carved,
            );
            let native = asteroid_native_level(**nominal_radius);
            // Never overwrite a ready carved `AsteroidRenderMesh` with a
            // stale pristine async build; dropping it lets step 2 queue the
            // carved mesh into `ready_uploads`.
            let compatible = !(is_carved && render_mesh.is_some())
                && (desired == target_tier
                    || (desired != AsteroidLodTier::Far
                        && target_tier != AsteroidLodTier::Far
                        && !is_carved
                        && desired.effective_level(native) == target_tier.effective_level(native)));
            if compatible {
                if let Some(material) =
                    asteroid_surface_material(texture, kind, **seed, &asset_server)
                {
                    upload_bytes += mesh.get_vertex_buffer_size();
                    commands.entity(node).insert((
                        Mesh3d(meshes.add(with_render_world_usage(mesh))),
                        MeshMaterial3d(materials.add(material)),
                    ));
                    lod.active = Some(desired);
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
            lod.pending = Some((target_tier, task));
            in_flight += 1;
        }
    }

    // 2. Classify every node into Far / Mid / MidHigh / Near and collect prioritized work.
    let mut ready_uploads: Vec<(f32, Entity, Entity, AsteroidLodTier)> = Vec::new();
    let mut lazy_builds: Vec<(f32, Entity, Entity, AsteroidLodTier, usize)> = Vec::new();

    for (node, parent, gt, mut lod, render_mesh, has_field, has_seeding) in &mut q_nodes {
        let root = parent.parent();
        let Ok((texture, kind, seed, nominal_radius, body_radius)) = q_asteroids.get(root) else {
            continue;
        };
        let is_pinned = pinned.contains(&root);
        let is_carved = has_field || has_seeding;
        let surface_dist = min_surface_distance(&eyes, gt.translation(), body_radius.0);
        let body_radius_m = Meters::from_engine(body_radius.0);
        let desired = desired_tier(
            lod.active,
            surface_dist,
            body_radius_m,
            is_pinned,
            is_carved,
        );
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
            AsteroidLodTier::Near | AsteroidLodTier::MidHigh | AsteroidLodTier::Mid => {
                if lod.active == Some(desired) {
                    if lod.pending.take().is_some() {
                        in_flight = in_flight.saturating_sub(1);
                    }
                    continue;
                }

                let native = asteroid_native_level(**nominal_radius);
                let target_level = desired.effective_level(native);

                // Skip GPU upload/rebuild when an already-mounted unique tier
                // resolves to the exact same subdivision level (e.g. small rocks),
                // unless a ready carved `AsteroidRenderMesh` still needs upload.
                if !(is_carved && render_mesh.is_some())
                    && lod.active.is_some_and(|active| {
                        active != AsteroidLodTier::Far
                            && active.effective_level(native) == target_level
                    })
                {
                    lod.active = Some(desired);
                    if lod.pending.take().is_some() {
                        in_flight = in_flight.saturating_sub(1);
                    }
                    continue;
                }

                // Direct upload from `AsteroidRenderMesh` when this rock is
                // carved or the target tier matches its native full-detail mesh.
                if render_mesh.is_some() && (is_carved || target_level == native) {
                    if lod.pending.take().is_some() {
                        in_flight = in_flight.saturating_sub(1);
                    }
                    ready_uploads.push((priority, node, root, desired));
                    continue;
                }

                // On first spawn with no mesh yet, show the shared Far pool
                // proxy immediately while the async tier mesh builds; during
                // live transitions keep the currently mounted mesh intact.
                if lod.active.is_none() {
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

                if lod.pending.as_ref().is_some_and(|(pending_tier, _)| {
                    *pending_tier == desired || pending_tier.effective_level(native) == target_level
                }) {
                    continue;
                }

                if is_pinned && lod.pending.take().is_some() {
                    in_flight = in_flight.saturating_sub(1);
                }

                lazy_builds.push((priority, node, root, desired, target_level));
            }
        }
    }

    // 3. Upload ready meshes (authored or carved) nearest-first under ROCK_UPLOAD_BYTES.
    ready_uploads.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let mut uploaded_any = upload_bytes > 0;
    for (_, node, root, desired) in ready_uploads {
        let Ok((_, _, _, mut lod, Some(render_mesh), _, _)) = q_nodes.get_mut(node) else {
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
        lod.active = Some(desired);
    }

    // 4. Spawn bounded async builds for capped Mid/MidHigh and streamed Near rocks, nearest-first.
    if !lazy_builds.is_empty() && in_flight < MAX_IN_FLIGHT_ROCK_MESH_TASKS {
        lazy_builds.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        let task_pool = AsyncComputeTaskPool::get();
        for (_, node, root, desired, target_level) in lazy_builds {
            if in_flight >= MAX_IN_FLIGHT_ROCK_MESH_TASKS {
                break;
            }
            let Ok((texture, kind, seed, nominal_radius, _)) = q_asteroids.get(root) else {
                continue;
            };
            let Ok((_, _, _, mut lod, _, _, _)) = q_nodes.get_mut(node) else {
                continue;
            };
            if lod.pending.is_some() {
                in_flight = in_flight.saturating_sub(1);
            }
            let identity =
                rock_identity(**seed, Meters::from_engine(**nominal_radius), kind, texture);
            let task = task_pool.spawn(async move { identity.mesh_capped(target_level) });
            lod.pending = Some((desired, task));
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
        planet_lod::LodNearPin,
    };

    #[test]
    fn asteroid_lod_tier_uses_radius_scaled_surface_distance_with_hysteresis() {
        let r = Meters(200.0);
        // Initial selection uses enter thresholds: 16 R (3.2 km), 33 R (6.6 km), 80 R (16 km).
        assert_eq!(
            AsteroidLodTier::select(None, Meters(3_000.0), r),
            AsteroidLodTier::Near
        );
        assert_eq!(
            AsteroidLodTier::select(None, Meters(5_000.0), r),
            AsteroidLodTier::MidHigh
        );
        assert_eq!(
            AsteroidLodTier::select(None, Meters(10_000.0), r),
            AsteroidLodTier::Mid
        );
        assert_eq!(
            AsteroidLodTier::select(None, Meters(17_000.0), r),
            AsteroidLodTier::Far
        );

        // Near holds across 16..19 R (3.2..3.8 km) and exits to MidHigh past 19 R.
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Near), Meters(3_700.0), r),
            AsteroidLodTier::Near
        );
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Near), Meters(3_900.0), r),
            AsteroidLodTier::MidHigh
        );

        // MidHigh holds across 16..19 R and 33..38 R (6.6..7.6 km).
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::MidHigh), Meters(3_400.0), r),
            AsteroidLodTier::MidHigh
        );
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::MidHigh), Meters(3_100.0), r),
            AsteroidLodTier::Near
        );
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::MidHigh), Meters(7_500.0), r),
            AsteroidLodTier::MidHigh
        );
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::MidHigh), Meters(7_700.0), r),
            AsteroidLodTier::Mid
        );

        // Mid holds across 33..38 R and 80..92 R (16.0..18.4 km).
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Mid), Meters(6_800.0), r),
            AsteroidLodTier::Mid
        );
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Mid), Meters(6_500.0), r),
            AsteroidLodTier::MidHigh
        );
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Mid), Meters(18_000.0), r),
            AsteroidLodTier::Mid
        );
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Mid), Meters(19_000.0), r),
            AsteroidLodTier::Far
        );

        // Far upgrades cleanly using enter thresholds (including direct jumps to Near).
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Far), Meters(17_000.0), r),
            AsteroidLodTier::Far
        );
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Far), Meters(15_500.0), r),
            AsteroidLodTier::Mid
        );
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Far), Meters(6_000.0), r),
            AsteroidLodTier::MidHigh
        );
        assert_eq!(
            AsteroidLodTier::select(Some(AsteroidLodTier::Far), Meters(2_000.0), r),
            AsteroidLodTier::Near
        );

        // Large open-world rock (672 m geometric radius) stays unique-silhouette Mid at 50 km (74 R).
        assert_eq!(
            AsteroidLodTier::select(None, Meters(50_000.0), Meters(672.0)),
            AsteroidLodTier::Mid
        );
    }

    #[test]
    fn pristine_mesh_capped_steps_vertex_counts_down_for_large_rock() {
        let kind: AsteroidKindId = KIND_ROCK.into();
        let tex: AssetRef<Image> = AssetRef::default();
        // Nominal 60 m (engine 6.0) -> native level 5 (20,480 tris = 61,440 verts).
        let id = rock_identity(42, Meters(60.0), &kind, &tex);
        assert_eq!(asteroid_native_level(id.radius), 5);

        let near = id.mesh_capped(5);
        let mid_high = id.mesh_capped(ASTEROID_LOD_MID_HIGH_MAX_LEVEL);
        let mid = id.mesh_capped(ASTEROID_LOD_MID_MAX_LEVEL);

        assert_eq!(near.count_vertices(), 20_480 * 3);
        assert_eq!(mid_high.count_vertices(), 5_120 * 3);
        assert_eq!(mid.count_vertices(), 1_280 * 3);
        assert_eq!(near.asset_usage, RenderAssetUsages::RENDER_WORLD);
        assert_eq!(mid_high.asset_usage, RenderAssetUsages::RENDER_WORLD);
        assert_eq!(mid.asset_usage, RenderAssetUsages::RENDER_WORLD);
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

    fn lod_test_app() -> (App, Entity) {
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
        (app, cam)
    }

    fn wait_asteroid_tier(app: &mut App, node: Entity, expected: AsteroidLodTier) {
        for _ in 0..400 {
            app.update();
            if app.world().get::<AsteroidLod>(node).unwrap().active_tier() == Some(expected) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        panic!(
            "asteroid LOD did not reach {:?} (stuck at {:?})",
            expected,
            app.world().get::<AsteroidLod>(node).unwrap().active_tier()
        );
    }

    #[test]
    fn sync_asteroid_lod_steps_large_rock_across_near_mid_high_mid_far_and_promotes_on_pin() {
        let (mut app, cam) = lod_test_app();
        let kind: AsteroidKindId = KIND_ROCK.into();
        let tex: AssetRef<Image> = AssetRef::default();
        // Nominal 60 m (engine 6.0) -> native level 5 (61,440 verts), BodyRadius ~ 300 m (engine 30.0).
        let near_mesh =
            prepare_asteroid_geometry(55, Meters(60.0), &kind, &tex).take_mesh_for_test();
        assert_eq!(near_mesh.count_vertices(), 20_480 * 3);

        let root = app
            .world_mut()
            .spawn((
                AsteroidMarker,
                AsteroidTexture(tex),
                AsteroidKind(kind),
                AsteroidSeed(55),
                AsteroidRadius(6.0),
                BodyRadius(30.0), // 300 m geometric radius
            ))
            .id();
        let node = app
            .world_mut()
            .spawn((
                ChildOf(root),
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, 330.0)), // 10 R surface -> Near
                AsteroidLod::default(),
                AsteroidRenderMesh(near_mesh),
            ))
            .id();

        let verts = |app: &App| -> usize {
            let h = &app.world().get::<Mesh3d>(node).expect("Mesh3d mounted").0;
            app.world()
                .resource::<Assets<Mesh>>()
                .get(h)
                .unwrap()
                .count_vertices()
        };

        // 10 R -> Near (level 5: 61,440 verts).
        app.update();
        assert_eq!(
            app.world().get::<AsteroidLod>(node).unwrap().active_tier(),
            Some(AsteroidLodTier::Near)
        );
        assert_eq!(verts(&app), 20_480 * 3);

        // Move to 25 R surface (center = 330 - (-450) = 780 engine -> surface 750 = 25 R) -> MidHigh (level 4: 15,360 verts).
        app.world_mut()
            .entity_mut(cam)
            .insert(GlobalTransform::from_translation(Vec3::new(
                0.0, 0.0, -450.0,
            )));
        wait_asteroid_tier(&mut app, node, AsteroidLodTier::MidHigh);
        assert_eq!(verts(&app), 5_120 * 3);

        // Move to 50 R surface (center = 1,530 engine) -> Mid (level 3: 3,840 verts).
        app.world_mut()
            .entity_mut(cam)
            .insert(GlobalTransform::from_translation(Vec3::new(
                0.0, 0.0, -1_200.0,
            )));
        wait_asteroid_tier(&mut app, node, AsteroidLodTier::Mid);
        assert_eq!(verts(&app), 1_280 * 3);

        // Pin via LodNearPin at 50 R -> promotes straight to Near (level 5: 61,440 verts).
        let pin = app.world_mut().spawn(LodNearPin(Some(root))).id();
        app.update();
        assert_eq!(
            app.world().get::<AsteroidLod>(node).unwrap().active_tier(),
            Some(AsteroidLodTier::Near)
        );
        assert_eq!(verts(&app), 20_480 * 3);

        // Release pin -> steps back down to Mid (level 3: 3,840 verts).
        app.world_mut().entity_mut(pin).insert(LodNearPin(None));
        wait_asteroid_tier(&mut app, node, AsteroidLodTier::Mid);
        assert_eq!(verts(&app), 1_280 * 3);

        // Move past 92 R (100 R surface = 3,030 engine) -> Far pool (level 2: 960 verts).
        app.world_mut()
            .entity_mut(cam)
            .insert(GlobalTransform::from_translation(Vec3::new(
                0.0, 0.0, -2_700.0,
            )));
        app.update();
        assert_eq!(
            app.world().get::<AsteroidLod>(node).unwrap().active_tier(),
            Some(AsteroidLodTier::Far)
        );
        assert_eq!(verts(&app), 320 * 3);
    }

    #[test]
    fn sync_asteroid_lod_skips_rebuild_when_native_level_already_fits_mid_tier() {
        let (mut app, cam) = lod_test_app();
        let kind: AsteroidKindId = KIND_ROCK.into();
        let tex: AssetRef<Image> = AssetRef::default();
        // Nominal 20 m (engine 2.0) -> native level 3 (already fits Near, MidHigh, and Mid!).
        let mesh = prepare_asteroid_geometry(77, Meters(20.0), &kind, &tex).take_mesh_for_test();
        assert_eq!(asteroid_native_level(2.0), 3);

        let root = app
            .world_mut()
            .spawn((
                AsteroidMarker,
                AsteroidTexture(tex),
                AsteroidKind(kind),
                AsteroidSeed(77),
                AsteroidRadius(2.0),
                BodyRadius(9.0),
            ))
            .id();
        let node = app
            .world_mut()
            .spawn((
                ChildOf(root),
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, 100.0)), // 10 R -> Near
                AsteroidLod::default(),
                AsteroidRenderMesh(mesh),
            ))
            .id();

        app.update();
        let initial_handle = app.world().get::<Mesh3d>(node).unwrap().0.clone();

        // Moving to 25 R (MidHigh) and 55 R (Mid) updates tier without swapping Mesh3d.
        app.world_mut()
            .entity_mut(cam)
            .insert(GlobalTransform::from_translation(Vec3::new(
                0.0, 0.0, -135.0,
            )));
        app.update();
        assert_eq!(
            app.world().get::<AsteroidLod>(node).unwrap().active_tier(),
            Some(AsteroidLodTier::MidHigh)
        );
        assert_eq!(app.world().get::<Mesh3d>(node).unwrap().0, initial_handle);

        app.world_mut()
            .entity_mut(cam)
            .insert(GlobalTransform::from_translation(Vec3::new(
                0.0, 0.0, -400.0,
            )));
        app.update();
        assert_eq!(
            app.world().get::<AsteroidLod>(node).unwrap().active_tier(),
            Some(AsteroidLodTier::Mid)
        );
        assert_eq!(app.world().get::<Mesh3d>(node).unwrap().0, initial_handle);
    }

    #[test]
    fn sync_asteroid_lod_pools_far_mesh_preserving_physics_and_restores_carved_mesh() {
        let (mut app, cam) = lod_test_app();
        let kind: AsteroidKindId = KIND_ROCK.into();
        let tex: AssetRef<Image> = AssetRef::default();
        let carved_body = rock_identity(77, Meters(60.0), &kind, &tex).body();
        let carved_mesh = carved_body.mesh();
        let expected_verts = carved_mesh.count_vertices();
        let carved_field = AsteroidField::pristine_for_test(carved_body);

        let root = app
            .world_mut()
            .spawn((
                AsteroidMarker,
                AsteroidTexture(tex),
                AsteroidKind(kind),
                AsteroidSeed(77),
                AsteroidRadius(6.0),
                BodyRadius(30.0), // 300 m geometric radius -> Far past 92 R (27.6 km)
                LockSignature(10.0),
            ))
            .id();
        let node = app
            .world_mut()
            .spawn((
                ChildOf(root),
                // 50 R surface distance: pristine level-5 rock would be Mid (level 3),
                // but a carved rock with AsteroidField stays Near to preserve craters!
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, 1_530.0)),
                AsteroidLod::default(),
                AsteroidRenderMesh(carved_mesh),
                carved_field,
                Collider::sphere(1.0),
                RadarOccluder::Solid,
            ))
            .id();

        // Step 1: Carved rock at 50 R stays Near with exact carved mesh as RENDER_WORLD.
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

        // Step 2: Move camera past 92 R (~100 R) -> Far mounts shared 320-tri pool mesh
        // while preserving physics/radar & carved AsteroidRenderMesh.
        app.world_mut()
            .entity_mut(cam)
            .insert(GlobalTransform::from_translation(Vec3::new(
                0.0, 0.0, -1_500.0,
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
        assert!(app.world().get::<Collider>(node).is_some());
        assert!(app.world().get::<RadarOccluder>(node).is_some());
        assert!(app.world().get::<LockSignature>(root).is_some());
        assert!(app.world().get::<AsteroidRenderMesh>(node).is_some());

        // Step 3: Return within 50 R -> restores exact carved mesh from AsteroidRenderMesh.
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
        assert_eq!(
            app.world()
                .resource::<Assets<Mesh>>()
                .get(&restored)
                .unwrap()
                .count_vertices(),
            expected_verts
        );
    }

    #[test]
    fn sync_asteroid_lod_pins_far_rock_to_near_for_map_or_lock_and_returns_to_pool() {
        let (mut app, _) = lod_test_app();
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

    #[test]
    fn sync_asteroid_lod_prefers_carved_render_mesh_over_pristine_task_or_fast_path() {
        let (mut app, _) = lod_test_app();
        let kind: AsteroidKindId = KIND_ROCK.into();
        let tex: AssetRef<Image> = AssetRef::default();

        // Case A: A level-5 rock at MidHigh (25 R) has an in-flight pristine Near
        // build when its first carve completes into `AsteroidRenderMesh` before
        // `sync_asteroid_lod` polls the pristine task. Step 1 must drop the stale
        // pristine mesh so step 2 uploads the carved mesh.
        let carved_sentinel = Mesh::from(Cuboid::new(1.0, 1.0, 1.0));
        let sentinel_verts = carved_sentinel.count_vertices();
        let body5 = rock_identity(78, Meters(60.0), &kind, &tex).body();
        let field5 = AsteroidField::pristine_for_test(body5);

        let root5 = app
            .world_mut()
            .spawn((
                AsteroidMarker,
                AsteroidTexture(tex.clone()),
                AsteroidKind(kind.clone()),
                AsteroidSeed(78),
                AsteroidRadius(6.0),
                BodyRadius(30.0),
            ))
            .id();
        let pristine_task = AsyncComputeTaskPool::get().spawn({
            let kind = kind.clone();
            let tex = tex.clone();
            async move { rock_identity(78, Meters(60.0), &kind, &tex).mesh_capped(5) }
        });
        while !pristine_task.is_finished() {
            std::thread::yield_now();
        }
        let node5 = app
            .world_mut()
            .spawn((
                ChildOf(root5),
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, 780.0)), // 25 R
                AsteroidLod {
                    active: Some(AsteroidLodTier::MidHigh),
                    pending: Some((AsteroidLodTier::Near, pristine_task)),
                },
                field5,
                AsteroidRenderMesh(carved_sentinel.clone()),
            ))
            .id();

        app.update();
        let lod5 = app.world().get::<AsteroidLod>(node5).unwrap();
        assert_eq!(lod5.active_tier(), Some(AsteroidLodTier::Near));
        assert!(lod5.pending.is_none());
        let mounted5 = app.world().get::<Mesh3d>(node5).unwrap().0.clone();
        assert_eq!(
            app.world()
                .resource::<Assets<Mesh>>()
                .get(&mounted5)
                .unwrap()
                .count_vertices(),
            sentinel_verts,
            "carved AsteroidRenderMesh must beat a stale pristine Near task"
        );

        // Case B: A level-4 rock active at MidHigh (25 R) gets carved before
        // `sync_asteroid_lod` promotes it to Near. The same-level fast path must
        // not skip uploading the ready carved `AsteroidRenderMesh`.
        let body4 = rock_identity(79, Meters(20.0), &kind, &tex).body();
        let field4 = AsteroidField::pristine_for_test(body4);
        let root4 = app
            .world_mut()
            .spawn((
                AsteroidMarker,
                AsteroidTexture(tex),
                AsteroidKind(kind),
                AsteroidSeed(79),
                AsteroidRadius(2.0), // native level 4 == MidHigh cap
                BodyRadius(10.0),
            ))
            .id();
        let node4 = app
            .world_mut()
            .spawn((
                ChildOf(root4),
                GlobalTransform::from_translation(Vec3::new(0.0, 0.0, 260.0)), // 25 R
                AsteroidLod {
                    active: Some(AsteroidLodTier::MidHigh),
                    pending: None,
                },
                field4,
                AsteroidRenderMesh(carved_sentinel),
            ))
            .id();

        app.update();
        assert_eq!(
            app.world().get::<AsteroidLod>(node4).unwrap().active_tier(),
            Some(AsteroidLodTier::Near)
        );
        let mounted4 = app.world().get::<Mesh3d>(node4).unwrap().0.clone();
        assert_eq!(
            app.world()
                .resource::<Assets<Mesh>>()
                .get(&mounted4)
                .unwrap()
                .count_vertices(),
            sentinel_verts,
            "carved AsteroidRenderMesh must bypass the same-level MidHigh->Near fast path"
        );
    }
}
