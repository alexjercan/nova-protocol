//! Shared GPU-batched non-physics decorative scatter primitive.
//!
//! Renders thousands of small faceted shards (ice fields, planet ring close-up
//! debris) without colliders, rigid bodies, damage, radar signatures, shadows,
//! or per-piece ECS entities.
//!
//! # Architecture
//! - **Spatial chunk merging:** Deterministically generates 3–5 Chunky Facet
//!   low-poly shard variants from `seed`, groups them into spatial cells, and
//!   merges each non-empty cell into one static `Mesh` child with
//!   `Transform::IDENTITY` (scatter-local coordinates).
//! - **Zero-overdraw distance shrink/cull:** Each vertex carries its shard's
//!   local center in `UV_0` + `UV_1.x` and a per-piece fade stagger in `UV_1.y`.
//!   `assets/shaders/decorative_scatter.wesl` shrinks distant shards toward
//!   their own center across `[fade_start, fade_end]` until they collapse into
//!   zero-area degenerate triangles in the opaque pass.
//! - **Tilt & floating origin:** Chunks live in the owning entity's
//!   `GlobalTransform` frame, so attaching a `Ring` scatter to a tilted planet
//!   tilts the entire ring automatically.
//! - **Analytical planet shadow:** `DecorativeScatterMaterialExt` accepts an
//!   optional `shadow_sphere_local: Option<(Vec3, f32)>` (engine units) so
//!   close-up ring pieces share the same planet shadow as a far ring disc with
//!   zero per-frame CPU uniform updates.
//! - **Two streaming modes:**
//!   - `windowed: false` (bounded fields like ice fields): builds all spatial
//!     chunks once on spawn — `0.00 ms` per-frame CPU cost.
//!   - `windowed: true` (huge planet rings): lazily materializes only the
//!     deterministic spatial cells overlapping `[0, fade_end]` around the active
//!     camera in scatter-local space, evicting cells outside range. Exact same
//!     pieces at exact same coordinates across save & load.

use std::collections::{HashMap, HashSet};

use bevy::{
    asset::RenderAssetUsages,
    camera::RenderTarget,
    light::NotShadowCaster,
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};
use nova_events::units::prelude::*;

use crate::loader::prelude::ScenarioCameraMarker;

/// Public surface for the shared decorative scatter primitive.
pub mod prelude {
    pub use super::{
        build_static_scatter_chunks, build_windowed_cell_mesh, spawn_decorative_scatter,
        DecorativeScatter, DecorativeScatterMaterial, DecorativeScatterMaterialExt,
        DecorativeScatterPlugin, DecorativeScatterSpec, ScatterChunkMesh, ScatterColoring,
        ScatterVolume, MAX_SCATTER_PIECE_COUNT, MAX_WINDOWED_SCATTER_PIECE_COUNT,
    };
}

/// Hard safety cap on authored piece count for non-windowed static scatter
/// fields so a typo cannot OOM a weak PC during mesh construction.
pub const MAX_SCATTER_PIECE_COUNT: u32 = 25_000;

/// Hard safety cap on total-volume piece count for camera-windowed scatter
/// volumes (e.g. kilometer-wide gas-giant planet rings where only cells near
/// the camera are materialized).
pub const MAX_WINDOWED_SCATTER_PIECE_COUNT: u32 = 5_000_000;

/// Per-cell materialized draw cap for windowed scatter so even extreme density
/// configurations stay bounded on weak PCs.
const MAX_WINDOWED_DRAWS_PER_CELL: f32 = 600.0;

/// Maximum spatial chunks per axis for bounded static scatter fields.
const STATIC_MAX_GRID_AXIS: usize = 6;

/// Target average pieces per spatial chunk (balances draw-call count vs
/// per-chunk frustum culling granularity).
const TARGET_PIECES_PER_CHUNK: f32 = 160.0;

/// Fraction of the `[fade_start, fade_end]` span by which individual pieces
/// stagger their fade start so the far edge dissolves organically.
const DEFAULT_FADE_STAGGER: f32 = 0.25;

/// Default analytical planet shadow penumbra (as a fraction of planet radius).
const DEFAULT_SHADOW_PENUMBRA: f32 = 0.035;

/// Default ambient light floor inside deep planet umbra.
const DEFAULT_SHADOW_FLOOR: f32 = 0.07;

/// Shape and dimensions (in meters) of a decorative scatter volume in the
/// owning entity's local frame.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum ScatterVolume {
    /// Axis-aligned box spanning `[-half_extents, +half_extents]` in local space.
    Box {
        /// Half-size along local X, Y, Z in meters.
        half_extents: Meters3,
    },
    /// Ellipsoid centered at local origin with semi-axes `radii`.
    Ellipsoid {
        /// Semi-axes along local X, Y, Z in meters.
        radii: Meters3,
    },
    /// Flat circular ring in the local XZ plane (`|y| <= thickness * 0.5`).
    /// Tilts automatically with the owning entity's `Transform`.
    Ring {
        /// Inner ring radius in meters.
        inner_radius: Meters,
        /// Outer ring radius in meters (strictly greater than `inner_radius`).
        outer_radius: Meters,
        /// Full vertical thickness in meters along local Y.
        thickness: Meters,
    },
}

impl ScatterVolume {
    /// Validate finite positive dimensions.
    pub fn validate(&self) -> Result<(), String> {
        match self {
            Self::Box { half_extents } => {
                let v = half_extents.get();
                if !v.is_finite() || v.x <= 0.0 || v.y <= 0.0 || v.z <= 0.0 {
                    return Err(format!(
                        "Box half_extents must be finite and positive, got {v:?}"
                    ));
                }
            }
            Self::Ellipsoid { radii } => {
                let v = radii.get();
                if !v.is_finite() || v.x <= 0.0 || v.y <= 0.0 || v.z <= 0.0 {
                    return Err(format!(
                        "Ellipsoid radii must be finite and positive, got {v:?}"
                    ));
                }
            }
            Self::Ring {
                inner_radius,
                outer_radius,
                thickness,
            } => {
                let inner = inner_radius.get();
                let outer = outer_radius.get();
                let thick = thickness.get();
                if !inner.is_finite() || inner <= 0.0 {
                    return Err(format!(
                        "Ring inner_radius must be finite and positive, got {inner}"
                    ));
                }
                if !outer.is_finite() || outer <= inner {
                    return Err(format!(
                        "Ring outer_radius ({outer}) must be finite and greater than inner_radius ({inner})"
                    ));
                }
                if !thick.is_finite() || thick <= 0.0 {
                    return Err(format!(
                        "Ring thickness must be finite and positive, got {thick}"
                    ));
                }
            }
        }
        Ok(())
    }

    /// Axis-aligned half-extents of the volume in engine units.
    pub fn local_half_extents_engine(&self) -> Vec3 {
        match self {
            Self::Box { half_extents } => half_extents.to_engine(),
            Self::Ellipsoid { radii } => radii.to_engine(),
            Self::Ring {
                outer_radius,
                thickness,
                ..
            } => Vec3::new(
                outer_radius.to_engine(),
                thickness.to_engine() * 0.5,
                outer_radius.to_engine(),
            ),
        }
    }

    /// Bounding sphere radius of the volume in meters.
    pub fn bounding_radius(&self) -> Meters {
        match self {
            Self::Box { half_extents } => Meters(half_extents.get().length()),
            Self::Ellipsoid { radii } => {
                let v = radii.get();
                Meters(v.x.max(v.y).max(v.z))
            }
            Self::Ring {
                outer_radius,
                thickness,
                ..
            } => Meters(outer_radius.get().hypot(thickness.get() * 0.5)),
        }
    }

    /// Whether a local-space point (engine units) lies inside this volume.
    pub fn contains_engine(&self, p: Vec3) -> bool {
        match self {
            Self::Box { half_extents } => {
                let h = half_extents.to_engine();
                p.x.abs() <= h.x && p.y.abs() <= h.y && p.z.abs() <= h.z
            }
            Self::Ellipsoid { radii } => {
                let r = radii.to_engine();
                if r.x <= 0.0 || r.y <= 0.0 || r.z <= 0.0 {
                    return false;
                }
                let q = p / r;
                q.length_squared() <= 1.0
            }
            Self::Ring {
                inner_radius,
                outer_radius,
                thickness,
            } => {
                let inner = inner_radius.to_engine();
                let outer = outer_radius.to_engine();
                let half_h = thickness.to_engine() * 0.5;
                if p.y.abs() > half_h {
                    return false;
                }
                let r_sq = p.x * p.x + p.z * p.z;
                r_sq >= inner * inner && r_sq <= outer * outer
            }
        }
    }

    /// Sample one uniformly distributed point inside this volume in engine units.
    fn sample_engine(&self, rng: &mut SplitMix64) -> Vec3 {
        match self {
            Self::Box { half_extents } => {
                let h = half_extents.to_engine();
                Vec3::new(
                    rng.next_signed() * h.x,
                    rng.next_signed() * h.y,
                    rng.next_signed() * h.z,
                )
            }
            Self::Ellipsoid { radii } => {
                // Uniform volume sampling via cube-root radial scaling on a
                // uniformly distributed unit direction.
                let r = radii.to_engine();
                let dir = rng.next_unit_vec3();
                let rad = rng.next_f32().cbrt();
                dir * rad * r
            }
            Self::Ring {
                inner_radius,
                outer_radius,
                thickness,
            } => {
                let inner = inner_radius.to_engine();
                let outer = outer_radius.to_engine();
                let half_h = thickness.to_engine() * 0.5;
                let u = rng.next_f32();
                let rad = (inner * inner + u * (outer * outer - inner * inner)).sqrt();
                let angle = rng.next_f32() * std::f32::consts::TAU;
                // Slightly denser near the ring midplane using triangular draw.
                let y = (rng.next_signed() + rng.next_signed()) * 0.5 * half_h;
                Vec3::new(rad * angle.cos(), y, rad * angle.sin())
            }
        }
    }

    /// Normalized radial coordinate `[0.0, 1.0]` for radial-band coloring.
    fn radial_t_engine(&self, p: Vec3) -> f32 {
        match self {
            Self::Ring {
                inner_radius,
                outer_radius,
                ..
            } => {
                let inner = inner_radius.to_engine();
                let outer = outer_radius.to_engine();
                let span = (outer - inner).max(1e-4);
                ((p.x.hypot(p.z) - inner) / span).clamp(0.0, 1.0)
            }
            Self::Ellipsoid { radii } => {
                let r = radii.to_engine().max(Vec3::splat(1e-4));
                (p / r).length().clamp(0.0, 1.0)
            }
            Self::Box { half_extents } => {
                let h = half_extents.to_engine().max(Vec3::splat(1e-4));
                (p.abs() / h).max_element().clamp(0.0, 1.0)
            }
        }
    }
}

/// Per-piece color (and optional band density) rule shared across ice fields
/// and planet rings.
#[derive(Clone, Debug, PartialEq)]
pub enum ScatterColoring {
    /// Pick a color deterministically from a linear RGBA palette (with subtle
    /// per-piece brightness jitter).
    Palette(Vec<LinearRgba>),
    /// Equal-width radial bands across `[0, 1]` with hard boundaries (no
    /// blending between neighbors), matching a far planet-ring flat disc.
    ///
    /// Each band's `alpha` (`0.0..=1.0`) controls local piece density:
    /// `1.0` = full density, `0.3` = thin band, `0.0` = empty gap (no pieces).
    RadialBands(Vec<LinearRgba>),
}

impl ScatterColoring {
    /// Sample a piece color at normalized radial coordinate `radial_t`, or
    /// return `None` when a `RadialBands` gap/thin band rejects this sample.
    fn sample(&self, radial_t: f32, rng: &mut SplitMix64) -> Option<LinearRgba> {
        let base = match self {
            Self::Palette(colors) => {
                if colors.is_empty() {
                    LinearRgba::WHITE
                } else {
                    let idx = (rng.next_u32() as usize) % colors.len();
                    colors[idx]
                }
            }
            Self::RadialBands(bands) => {
                if bands.is_empty() {
                    LinearRgba::WHITE
                } else {
                    let idx = ((radial_t.clamp(0.0, 1.0) * bands.len() as f32).floor() as usize)
                        .min(bands.len() - 1);
                    let band = bands[idx];
                    let density = band.alpha.clamp(0.0, 1.0);
                    if density <= 0.0 {
                        return None;
                    }
                    if density < 1.0 && rng.next_f32() >= density {
                        return None;
                    }
                    band
                }
            }
        };
        let jitter = 0.90 + 0.20 * rng.next_f32();
        Some(LinearRgba::new(
            (base.red * jitter).clamp(0.0, 1.5),
            (base.green * jitter).clamp(0.0, 1.5),
            (base.blue * jitter).clamp(0.0, 1.5),
            1.0,
        ))
    }
}

/// Complete specification for one decorative scatter emitter (ice field or
/// planet ring close-up debris).
#[derive(Clone, Debug)]
pub struct DecorativeScatterSpec {
    /// Deterministic RNG seed (same pieces at the same poses across save/load).
    pub seed: u32,
    /// Local-space volume containing the shards.
    pub volume: ScatterVolume,
    /// Total base piece count across the **entire volume** (in both static and
    /// windowed modes). When [`ScatterColoring::RadialBands`] specifies bands
    /// with `alpha < 1.0`, those bands thin out or leave empty gaps
    /// proportionally relative to this base volume density.
    pub count: u32,
    /// `(min_radius, max_radius)` of individual shards in meters.
    pub piece_radius: (Meters, Meters),
    /// `(fade_start, fade_end)` camera distances in meters: shards stay full
    /// size at `fade_start` and collapse to zero by `fade_end` (matching a far
    /// planet-ring disc handover).
    pub fade: (Meters, Meters),
    /// Per-piece coloring (palette or hard-edged radial bands with density).
    pub coloring: ScatterColoring,
    /// PBR perceptual roughness (`0.25` glossy ice .. `0.90` matte rock).
    pub roughness: f32,
    /// PBR metallic factor.
    pub metallic: f32,
    /// PBR dielectric reflectance.
    pub reflectance: f32,
    /// Optional analytical planet shadow sphere `(center_local, radius)` in
    /// **meters** (converted to engine units when building the material).
    /// `None` disables planet shadow math in the shader.
    pub shadow_sphere_local: Option<(Meters3, Meters)>,
    /// When `true`, only spatial cells overlapping `fade.1` around the active
    /// camera are materialized (ideal for kilometer-wide planet rings).
    /// When `false`, all chunks are built once on spawn (`0.00 ms` CPU/frame).
    pub windowed: bool,
}

impl DecorativeScatterSpec {
    /// Validate every numeric parameter before building geometry.
    pub fn validate(&self) -> Result<(), String> {
        self.volume.validate()?;
        let max_count = if self.windowed {
            MAX_WINDOWED_SCATTER_PIECE_COUNT
        } else {
            MAX_SCATTER_PIECE_COUNT
        };
        if self.count == 0 || self.count > max_count {
            return Err(format!(
                "scatter count must be in 1..={max_count}, got {}",
                self.count
            ));
        }
        let (r_min, r_max) = (self.piece_radius.0.get(), self.piece_radius.1.get());
        if !r_min.is_finite() || !r_max.is_finite() || r_min <= 0.0 || r_max < r_min {
            return Err(format!(
                "piece_radius must be finite positive with min <= max, got ({r_min}, {r_max})"
            ));
        }
        let (f_start, f_end) = (self.fade.0.get(), self.fade.1.get());
        if !f_start.is_finite() || !f_end.is_finite() || f_start < 0.0 || f_end <= f_start {
            return Err(format!(
                "fade distances must be finite with 0 <= fade_start < fade_end, got ({f_start}, {f_end})"
            ));
        }
        if let Some((center, radius)) = self.shadow_sphere_local {
            if !center.get().is_finite() || !radius.get().is_finite() || radius.get() <= 0.0 {
                return Err(format!(
                    "shadow_sphere_local must have finite center and positive radius, got ({center:?}, {radius:?})"
                ));
            }
        }
        Ok(())
    }

    /// Build the shared [`DecorativeScatterMaterial`] for this spec.
    pub fn build_material(&self) -> DecorativeScatterMaterial {
        let (shadow_center, shadow_radius) = self
            .shadow_sphere_local
            .map(|(center, radius)| (center.to_engine(), radius.to_engine()))
            .unwrap_or((Vec3::ZERO, 0.0));
        ExtendedMaterial {
            base: StandardMaterial {
                base_color: Color::WHITE,
                perceptual_roughness: self.roughness.clamp(0.05, 1.0),
                metallic: self.metallic.clamp(0.0, 1.0),
                reflectance: self.reflectance.clamp(0.0, 1.0),
                ..default()
            },
            extension: DecorativeScatterMaterialExt {
                uniform: DecorativeScatterUniform {
                    fade: Vec4::new(
                        self.fade.0.to_engine(),
                        self.fade.1.to_engine(),
                        DEFAULT_FADE_STAGGER,
                        0.0,
                    ),
                    shadow_sphere_local: shadow_center.extend(shadow_radius.max(0.0)),
                    shadow_params: Vec4::new(
                        DEFAULT_SHADOW_PENUMBRA,
                        DEFAULT_SHADOW_FLOOR,
                        0.0,
                        0.0,
                    ),
                },
            },
        }
    }
}

/// Uniform payload bound at `@binding(100)` in `assets/shaders/decorative_scatter.wesl`.
#[derive(Clone, Copy, Debug, ShaderType)]
pub struct DecorativeScatterUniform {
    /// `(fade_start, fade_end, stagger_fraction, 0.0)` in engine units.
    pub fade: Vec4,
    /// `(center_local.xyz, radius)` in engine units (`w <= 0` disables shadow).
    pub shadow_sphere_local: Vec4,
    /// `(penumbra_fraction, shadow_floor, 0.0, 0.0)`.
    pub shadow_params: Vec4,
}

/// Extended PBR material for GPU-batched decorative scatter chunks.
pub type DecorativeScatterMaterial =
    ExtendedMaterial<StandardMaterial, DecorativeScatterMaterialExt>;

/// Material extension carrying distance-shrink and analytical planet shadow
/// parameters for [`DecorativeScatterMaterial`].
#[derive(Asset, AsBindGroup, Clone, Debug, TypePath)]
pub struct DecorativeScatterMaterialExt {
    /// Shader uniform parameters.
    #[uniform(100)]
    pub uniform: DecorativeScatterUniform,
}

impl MaterialExtension for DecorativeScatterMaterialExt {
    fn vertex_shader() -> ShaderRef {
        "shaders/decorative_scatter.wesl".into()
    }

    fn prepass_vertex_shader() -> ShaderRef {
        Self::vertex_shader()
    }

    fn fragment_shader() -> ShaderRef {
        "shaders/decorative_scatter.wesl".into()
    }

    fn deferred_fragment_shader() -> ShaderRef {
        Self::fragment_shader()
    }
}

/// Component placed on a scatter root entity; [`DecorativeScatterPlugin`]
/// builds its chunk meshes (static or camera-windowed) when `render` is enabled.
#[derive(Component, Clone, Debug)]
pub struct DecorativeScatter(pub DecorativeScatterSpec);

/// Internal state attached once a static or windowed scatter root is initialized.
#[derive(Component)]
struct ScatterRenderState {
    material: Handle<DecorativeScatterMaterial>,
    windowed: Option<WindowedScatterState>,
}

/// Tracks active spatial cells for a camera-windowed scatter root (such as a
/// planet ring).
struct WindowedScatterState {
    cell_size: f32,
    expected_per_cell: f32,
    last_camera_cell: Option<IVec3>,
    loaded_cells: HashMap<IVec3, Entity>,
}

/// Marker on each generated child chunk entity owned by a [`DecorativeScatter`].
#[derive(Component, Debug)]
pub struct ScatterChunkMesh;

/// Insert [`DecorativeScatter`] onto `entity`.
///
/// The owning entity provides the world `Transform` / `GlobalTransform` (so
/// tilting a planet entity tilts a child `Ring` scatter automatically).
pub fn spawn_decorative_scatter(entity: &mut EntityCommands, spec: DecorativeScatterSpec) {
    entity.insert(DecorativeScatter(spec));
}

/// Registers [`DecorativeScatterMaterial`] and builds/streams chunk meshes for
/// [`DecorativeScatter`] entities when `render` is enabled.
pub struct DecorativeScatterPlugin {
    /// When `false` (headless tests/tools), skips GPU material and mesh spawns.
    pub render: bool,
}

impl Plugin for DecorativeScatterPlugin {
    fn build(&self, app: &mut App) {
        if !self.render {
            return;
        }
        app.add_plugins(MaterialPlugin::<DecorativeScatterMaterial>::default());
        app.add_systems(
            Update,
            (init_decorative_scatter, sync_windowed_scatter_chunks).chain(),
        );
    }
}

fn init_decorative_scatter(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<DecorativeScatterMaterial>>,
    q_new: Query<(Entity, &DecorativeScatter), Without<ScatterRenderState>>,
) {
    for (entity, scatter) in &q_new {
        let spec = &scatter.0;
        if let Err(err) = spec.validate() {
            error!("DecorativeScatter on {entity} invalid ({err}); skipping visuals");
            continue;
        }
        let material = materials.add(spec.build_material());
        if spec.windowed {
            let fade_end = spec.fade.1.to_engine();
            // Cell edge roughly half of fade_end -> ~12-13 XZ columns overlap
            // the fade disc around the camera. `expected_per_cell` derives
            // directly from `spec.count` across the whole volume (no rounding
            // down — fractional expectations use deterministic stochastic
            // rounding per cell so sparse bands never vanish).
            let cell_size = (fade_end * 0.5).max(2.0);
            let expected_per_cell = expected_windowed_draws_per_cell(spec, cell_size);
            commands.entity(entity).insert(ScatterRenderState {
                material,
                windowed: Some(WindowedScatterState {
                    cell_size,
                    expected_per_cell,
                    last_camera_cell: None,
                    loaded_cells: HashMap::new(),
                }),
            });
        } else {
            let chunk_meshes = build_static_scatter_chunks(spec);
            commands
                .entity(entity)
                .insert(ScatterRenderState {
                    material: material.clone(),
                    windowed: None,
                })
                .with_children(|parent| {
                    for mesh in chunk_meshes {
                        parent.spawn((
                            ScatterChunkMesh,
                            Mesh3d(meshes.add(mesh)),
                            MeshMaterial3d(material.clone()),
                            Transform::IDENTITY,
                            Visibility::Inherited,
                            NotShadowCaster,
                        ));
                    }
                });
        }
    }
}

fn sync_windowed_scatter_chunks(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    q_scenario_camera: Query<
        (&GlobalTransform, Option<&Camera>),
        (With<Camera3d>, With<ScenarioCameraMarker>),
    >,
    q_fallback_camera: Query<
        (&GlobalTransform, Option<&Camera>, Option<&RenderTarget>),
        (With<Camera3d>, Without<ScenarioCameraMarker>),
    >,
    mut q_scatters: Query<(
        Entity,
        &DecorativeScatter,
        &GlobalTransform,
        &mut ScatterRenderState,
    )>,
) {
    // Prefer the main gameplay scenario camera (`ScenarioCameraMarker`, which
    // may render to an offscreen render-scale image) so HUD target insets,
    // map cameras, and hull preview RTT cameras never steal the windowed ring.
    // Fall back to an active window-targeted `Camera3d` only when no scenario
    // camera exists (e.g. Mod Editor's `EditorCamera`).
    let camera_gt = q_scenario_camera
        .iter()
        .find(|(_, cam)| cam.is_none_or(|c| c.is_active))
        .or_else(|| q_scenario_camera.iter().next())
        .map(|(gt, _)| gt)
        .or_else(|| {
            q_fallback_camera
                .iter()
                .find(|(_, cam, target)| {
                    cam.is_none_or(|c| c.is_active)
                        && target.is_none_or(|t| matches!(t, RenderTarget::Window(_)))
                })
                .map(|(gt, _, _)| gt)
        });
    let Some(camera_gt) = camera_gt else {
        return;
    };
    let camera_world = camera_gt.translation();

    for (root, scatter, root_gt, mut state) in &mut q_scatters {
        let ScatterRenderState { material, windowed } = &mut *state;
        let Some(windowed) = windowed.as_mut() else {
            continue;
        };
        let local_cam = root_gt.affine().inverse().transform_point3(camera_world);
        let cell_size = windowed.cell_size;
        let cam_cell = (local_cam / cell_size).floor().as_ivec3();
        if windowed.last_camera_cell == Some(cam_cell) {
            continue;
        }
        windowed.last_camera_cell = Some(cam_cell);

        let fade_end = scatter.0.fade.1.to_engine();
        let half_ext = scatter.0.volume.local_half_extents_engine();
        let desired = desired_windowed_cells(cam_cell, cell_size, fade_end, half_ext);

        // Evict out-of-range cells.
        let to_remove: Vec<IVec3> = windowed
            .loaded_cells
            .keys()
            .copied()
            .filter(|cell| !desired.contains(cell))
            .collect();
        for cell in to_remove {
            if let Some(chunk_entity) = windowed.loaded_cells.remove(&cell) {
                commands.entity(chunk_entity).despawn();
            }
        }

        // Materialize newly entered cells deterministically.
        for cell in desired {
            if windowed.loaded_cells.contains_key(&cell) {
                continue;
            }
            if let Some(mesh) =
                build_windowed_cell_mesh(&scatter.0, cell, cell_size, windowed.expected_per_cell)
            {
                let chunk_entity = commands
                    .spawn((
                        ChildOf(root),
                        ScatterChunkMesh,
                        Mesh3d(meshes.add(mesh)),
                        MeshMaterial3d(material.clone()),
                        Transform::IDENTITY,
                        Visibility::Inherited,
                        NotShadowCaster,
                    ))
                    .id();
                windowed.loaded_cells.insert(cell, chunk_entity);
            }
        }
    }
}

/// Compute all volume-bounded spatial cells that can hold a piece within
/// `fade_end` (engine units) of *any* camera position inside `cam_cell`.
///
/// Because [`sync_windowed_scatter_chunks`] only refreshes when `cam_cell`
/// changes, measuring the cell-to-cell AABB gap guarantees pieces ahead of a
/// moving camera are loaded before they enter `fade_end` and never pop in at
/// cell borders.
fn desired_windowed_cells(
    cam_cell: IVec3,
    cell_size: f32,
    fade_end: f32,
    half_ext: Vec3,
) -> HashSet<IVec3> {
    let range = (fade_end / cell_size).ceil() as i32 + 1;
    let min_bound = ((-half_ext) / cell_size).floor().as_ivec3();
    let max_bound = (half_ext / cell_size).floor().as_ivec3();

    let min_c = (cam_cell - IVec3::splat(range)).max(min_bound);
    let max_c = (cam_cell + IVec3::splat(range)).min(max_bound);

    let mut desired = HashSet::new();
    let fade_sq = fade_end * fade_end;
    if min_c.x <= max_c.x && min_c.y <= max_c.y && min_c.z <= max_c.z {
        for cz in min_c.z..=max_c.z {
            for cy in min_c.y..=max_c.y {
                for cx in min_c.x..=max_c.x {
                    let cell = IVec3::new(cx, cy, cz);
                    let gap = ((cell - cam_cell).abs() - IVec3::ONE)
                        .max(IVec3::ZERO)
                        .as_vec3()
                        * cell_size;
                    if gap.length_squared() < fade_sq {
                        desired.insert(cell);
                    }
                }
            }
        }
    }
    desired
}

/// Deterministic shard instance before mesh baking.
#[derive(Clone, Copy, Debug)]
struct PlacedShard {
    center: Vec3,
    rotation: Quat,
    scale: Vec3,
    variant: usize,
    color: LinearRgba,
    stagger: f32,
}

/// Build all static spatial chunk meshes for a bounded [`DecorativeScatterSpec`].
///
/// Pure and deterministic: the same `spec` produces identical meshes on any
/// thread and across save/load.
pub fn build_static_scatter_chunks(spec: &DecorativeScatterSpec) -> Vec<Mesh> {
    let shards = generate_static_shards(spec);
    if shards.is_empty() {
        return Vec::new();
    }

    let half_ext = spec
        .volume
        .local_half_extents_engine()
        .max(Vec3::splat(1e-3));
    let target_chunks = ((shards.len() as f32 / TARGET_PIECES_PER_CHUNK).ceil() as usize).max(1);
    let grid = choose_chunk_grid(half_ext, target_chunks);
    let span = (half_ext * 2.0).max(Vec3::splat(1e-3));

    let mut buckets: HashMap<(usize, usize, usize), Vec<PlacedShard>> = HashMap::new();
    for shard in shards {
        let norm = ((shard.center + half_ext) / span).clamp(Vec3::ZERO, Vec3::splat(0.9999));
        let bx = (norm.x * grid.0 as f32) as usize;
        let by = (norm.y * grid.1 as f32) as usize;
        let bz = (norm.z * grid.2 as f32) as usize;
        buckets.entry((bx, by, bz)).or_default().push(shard);
    }

    let mut keys: Vec<(usize, usize, usize)> = buckets.keys().copied().collect();
    keys.sort_unstable();
    keys.into_iter()
        .filter_map(|k| buckets.remove(&k))
        .map(|bucket| bake_shards_to_mesh(&bucket))
        .collect()
}

/// Compute the expected number of base piece draws per spatial cell (or per XZ
/// ring column for [`ScatterVolume::Ring`]) from `spec.count` (total pieces
/// across the whole volume).
fn expected_windowed_draws_per_cell(spec: &DecorativeScatterSpec, cell_size: f32) -> f32 {
    let total = f64::from(spec.count);
    let cell = f64::from(cell_size);
    let expected = match spec.volume {
        ScatterVolume::Ring {
            inner_radius,
            outer_radius,
            ..
        } => {
            let inner = f64::from(inner_radius.to_engine());
            let outer = f64::from(outer_radius.to_engine());
            let ring_area = (std::f64::consts::PI * (outer * outer - inner * inner)).max(1e-4);
            total * ((cell * cell) / ring_area)
        }
        ScatterVolume::Box { half_extents } => {
            let h = half_extents.to_engine();
            let vol = (8.0 * f64::from(h.x) * f64::from(h.y) * f64::from(h.z)).max(1e-4);
            total * ((cell * cell * cell) / vol)
        }
        ScatterVolume::Ellipsoid { radii } => {
            let r = radii.to_engine();
            let vol = ((4.0 / 3.0)
                * std::f64::consts::PI
                * f64::from(r.x)
                * f64::from(r.y)
                * f64::from(r.z))
            .max(1e-4);
            total * ((cell * cell * cell) / vol)
        }
    };
    (expected as f32).clamp(0.0, MAX_WINDOWED_DRAWS_PER_CELL)
}

/// Build one deterministic chunk mesh for spatial cell `cell` of a windowed
/// scatter volume (returns `None` if no shards in this cell fall inside the
/// volume or survive band density).
///
/// Uses deterministic stochastic rounding on `expected_per_cell` so fractional
/// cell expectations never round down to zero in sparse rings or thin bands.
pub fn build_windowed_cell_mesh(
    spec: &DecorativeScatterSpec,
    cell: IVec3,
    cell_size: f32,
    expected_per_cell: f32,
) -> Option<Mesh> {
    let cell_min = cell.as_vec3() * cell_size;
    let cell_max = cell_min + Vec3::splat(cell_size);
    let half_ext = spec.volume.local_half_extents_engine();

    // Clamp Y sampling into the volume's actual vertical span so thin rings do
    // not lose 90% of samples to vertical rejection.
    let y_min = cell_min.y.max(-half_ext.y);
    let y_max = cell_max.y.min(half_ext.y);
    if y_max <= y_min {
        return None;
    }
    let y_span = y_max - y_min;
    let expected = match spec.volume {
        ScatterVolume::Ring { thickness, .. } => {
            let full_h = thickness.to_engine().max(1e-4);
            expected_per_cell * (y_span / full_h)
        }
        _ => expected_per_cell * (y_span / cell_size),
    };
    if expected <= 0.0 {
        return None;
    }

    let cell_seed = hash_cell_seed(spec.seed, cell);
    let mut rng = SplitMix64::new(cell_seed);
    // Stochastic rounding preserves exact expected piece density across cells
    // even when `expected < 1.0`.
    let whole = expected.floor() as u32;
    let frac = expected - whole as f32;
    let draws = whole + u32::from(rng.next_f32() < frac);
    if draws == 0 {
        return None;
    }

    let r_min = spec.piece_radius.0.to_engine();
    let r_max = spec.piece_radius.1.to_engine();

    let mut shards = Vec::with_capacity(draws as usize);
    for _ in 0..draws {
        let pos = Vec3::new(
            cell_min.x + rng.next_f32() * cell_size,
            y_min + rng.next_f32() * y_span,
            cell_min.z + rng.next_f32() * cell_size,
        );
        if !spec.volume.contains_engine(pos) {
            continue;
        }
        if let Some(shard) = make_shard(spec, pos, r_min, r_max, &mut rng) {
            shards.push(shard);
        }
    }
    (!shards.is_empty()).then(|| bake_shards_to_mesh(&shards))
}

fn generate_static_shards(spec: &DecorativeScatterSpec) -> Vec<PlacedShard> {
    let mut rng = SplitMix64::new(u64::from(spec.seed) ^ 0x517c_c1b7_2722_0a95);
    let r_min = spec.piece_radius.0.to_engine();
    let r_max = spec.piece_radius.1.to_engine();
    let mut shards = Vec::with_capacity(spec.count as usize);
    for _ in 0..spec.count {
        let pos = spec.volume.sample_engine(&mut rng);
        if let Some(shard) = make_shard(spec, pos, r_min, r_max, &mut rng) {
            shards.push(shard);
        }
    }
    shards
}

fn make_shard(
    spec: &DecorativeScatterSpec,
    center: Vec3,
    r_min: f32,
    r_max: f32,
    rng: &mut SplitMix64,
) -> Option<PlacedShard> {
    let radial_t = spec.volume.radial_t_engine(center);
    let color = spec.coloring.sample(radial_t, rng)?;
    // Power-law bias toward smaller shards so dense fields read naturally with
    // occasional medium chunks and abundant fine crystal chips.
    let size_t = rng.next_f32().powf(1.65);
    let radius = r_min + (r_max - r_min) * size_t;
    let aspect = Vec3::new(
        0.72 + 0.56 * rng.next_f32(),
        0.55 + 0.65 * rng.next_f32(),
        0.72 + 0.56 * rng.next_f32(),
    );
    let rotation = rng.next_rotation();
    let variant = (rng.next_u32() as usize) % SHARD_TEMPLATES.len();
    let stagger = rng.next_f32();
    Some(PlacedShard {
        center,
        rotation,
        scale: aspect * radius,
        variant,
        color,
        stagger,
    })
}

fn choose_chunk_grid(half_ext: Vec3, target_chunks: usize) -> (usize, usize, usize) {
    let max_axis = half_ext.max_element().max(1e-3);
    let ratios = half_ext / max_axis;
    let cube = (target_chunks as f32).cbrt().max(1.0);
    let gx = (ratios.x * cube)
        .round()
        .clamp(1.0, STATIC_MAX_GRID_AXIS as f32) as usize;
    let gy = (ratios.y * cube)
        .round()
        .clamp(1.0, STATIC_MAX_GRID_AXIS as f32) as usize;
    let gz = (ratios.z * cube)
        .round()
        .clamp(1.0, STATIC_MAX_GRID_AXIS as f32) as usize;
    (gx, gy, gz)
}

/// Bake a slice of shards into one flat-shaded Chunky Facet Bevy [`Mesh`].
fn bake_shards_to_mesh(shards: &[PlacedShard]) -> Mesh {
    let total_tris: usize = shards
        .iter()
        .map(|s| SHARD_TEMPLATES[s.variant].tris.len())
        .sum();
    let vert_count = total_tris * 3;
    let mut positions: Vec<[f32; 3]> = Vec::with_capacity(vert_count);
    let mut normals: Vec<[f32; 3]> = Vec::with_capacity(vert_count);
    let mut uv0: Vec<[f32; 2]> = Vec::with_capacity(vert_count);
    let mut uv1: Vec<[f32; 2]> = Vec::with_capacity(vert_count);
    let mut colors: Vec<[f32; 4]> = Vec::with_capacity(vert_count);
    let mut indices: Vec<u32> = Vec::with_capacity(vert_count);

    for shard in shards {
        let tpl = &SHARD_TEMPLATES[shard.variant];
        let c = shard.center;
        let uv_a = [c.x, c.y];
        let uv_b = [c.z, shard.stagger];
        for (tri_idx, &[i0, i1, i2]) in tpl.tris.iter().enumerate() {
            let p0 = c + shard.rotation * (tpl.verts[i0] * shard.scale);
            let p1 = c + shard.rotation * (tpl.verts[i1] * shard.scale);
            let p2 = c + shard.rotation * (tpl.verts[i2] * shard.scale);
            let normal = (p1 - p0).cross(p2 - p0).normalize_or(Vec3::Y);

            // Subtle per-facet value step (Chunky Facet art direction: crisp
            // planes catch light distinctly without smooth shading).
            let facet_step = 0.94 + 0.12 * (((tri_idx * 7 + shard.variant * 3) % 5) as f32 / 4.0);
            let col = [
                shard.color.red * facet_step,
                shard.color.green * facet_step,
                shard.color.blue * facet_step,
                1.0,
            ];

            let base = positions.len() as u32;
            positions.extend_from_slice(&[p0.to_array(), p1.to_array(), p2.to_array()]);
            normals.extend_from_slice(&[normal.to_array(); 3]);
            uv0.extend_from_slice(&[uv_a; 3]);
            uv1.extend_from_slice(&[uv_b; 3]);
            colors.extend_from_slice(&[col; 3]);
            indices.extend_from_slice(&[base, base + 1, base + 2]);
        }
    }

    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv0);
    mesh.insert_attribute(Mesh::ATTRIBUTE_UV_1, uv1);
    mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    mesh.insert_indices(Indices::U32(indices));
    mesh
}

// ---------------------------------------------------------------------------
// 5 Chunky Facet low-poly shard mesh templates (8..16 tris each, unit radius)
// ---------------------------------------------------------------------------

struct ShardTemplate {
    verts: &'static [Vec3],
    tris: &'static [[usize; 3]],
}

// Variant 0: Angular crystal octahedron-shard (8 tris)
const V0_VERTS: &[Vec3] = &[
    Vec3::new(0.0, 1.15, 0.05),
    Vec3::new(0.95, 0.10, 0.20),
    Vec3::new(0.10, -0.05, 0.92),
    Vec3::new(-0.90, 0.15, -0.15),
    Vec3::new(-0.12, -0.10, -0.95),
    Vec3::new(0.08, -1.05, -0.06),
];
const V0_TRIS: &[[usize; 3]] = &[
    [0, 2, 1],
    [0, 3, 2],
    [0, 4, 3],
    [0, 1, 4],
    [5, 1, 2],
    [5, 2, 3],
    [5, 3, 4],
    [5, 4, 1],
];

// Variant 1: Faceted hexagonal ice prism (12 tris — capped chunky slab)
const V1_VERTS: &[Vec3] = &[
    Vec3::new(0.0, 0.55, 0.0),
    Vec3::new(0.95, 0.36, 0.0),
    Vec3::new(0.45, 0.42, 0.84),
    Vec3::new(-0.52, 0.34, 0.78),
    Vec3::new(-0.92, 0.40, -0.08),
    Vec3::new(-0.40, 0.35, -0.86),
    Vec3::new(0.50, 0.44, -0.76),
    Vec3::new(0.0, -0.52, 0.0),
];
const V1_TRIS: &[[usize; 3]] = &[
    [0, 2, 1],
    [0, 3, 2],
    [0, 4, 3],
    [0, 5, 4],
    [0, 6, 5],
    [0, 1, 6],
    [7, 1, 2],
    [7, 2, 3],
    [7, 3, 4],
    [7, 4, 5],
    [7, 5, 6],
    [7, 6, 1],
];

// Variant 2: Tapered crystalline splinter / wedge (10 tris)
const V2_VERTS: &[Vec3] = &[
    Vec3::new(0.0, 1.35, 0.0),
    Vec3::new(0.68, 0.15, 0.42),
    Vec3::new(-0.22, 0.22, 0.74),
    Vec3::new(-0.74, 0.08, -0.28),
    Vec3::new(0.24, 0.18, -0.70),
    Vec3::new(0.42, -0.75, 0.22),
    Vec3::new(-0.48, -0.82, 0.12),
    Vec3::new(-0.05, -0.78, -0.52),
];
const V2_TRIS: &[[usize; 3]] = &[
    [0, 2, 1],
    [0, 3, 2],
    [0, 4, 3],
    [0, 1, 4],
    [1, 2, 5],
    [2, 6, 5],
    [2, 3, 6],
    [3, 7, 6],
    [3, 4, 7],
    [4, 1, 5],
    [4, 5, 7],
    [5, 6, 7],
];

// Variant 3: Chamfered asymmetric fracture block (16 tris — sheared corner
// breaks up any box/crate silhouette when viewed head-on)
const V3_VERTS: &[Vec3] = &[
    Vec3::new(-0.56, -0.72, -0.42),
    Vec3::new(0.86, -0.52, -0.54),
    Vec3::new(0.74, -0.64, 0.68),
    Vec3::new(-0.82, -0.50, 0.58),
    Vec3::new(-0.54, 0.74, -0.48),
    Vec3::new(0.72, 0.58, -0.44),
    Vec3::new(0.68, 0.56, 0.14),
    Vec3::new(-0.70, 0.54, 0.64),
    Vec3::new(0.70, -0.02, 0.68),
    Vec3::new(0.04, 0.58, 0.68),
];
const V3_TRIS: &[[usize; 3]] = &[
    // Sheared +X/+Y/+Z corner bevel
    [6, 9, 8],
    // Top pentagon (4, 7, 9, 6, 5)
    [4, 7, 9],
    [4, 9, 6],
    [4, 6, 5],
    // Bottom quad (0, 1, 2, 3)
    [0, 1, 2],
    [0, 2, 3],
    // Back quad (0, 4, 5, 1)
    [0, 4, 5],
    [0, 5, 1],
    // Right pentagon (1, 5, 6, 8, 2)
    [1, 5, 6],
    [1, 6, 8],
    [1, 8, 2],
    // Front pentagon (3, 2, 8, 9, 7)
    [3, 2, 8],
    [3, 8, 9],
    [3, 9, 7],
    // Left quad (3, 7, 4, 0)
    [3, 7, 4],
    [3, 4, 0],
];

// Variant 4: Twin-bevel pentagonal shard (10 tris)
const V4_VERTS: &[Vec3] = &[
    Vec3::new(0.05, 0.92, -0.05),
    Vec3::new(0.98, 0.04, 0.12),
    Vec3::new(0.28, -0.08, 0.94),
    Vec3::new(-0.80, 0.06, 0.56),
    Vec3::new(-0.78, -0.04, -0.60),
    Vec3::new(0.32, 0.08, -0.88),
    Vec3::new(-0.04, -0.88, 0.06),
];
const V4_TRIS: &[[usize; 3]] = &[
    [0, 2, 1],
    [0, 3, 2],
    [0, 4, 3],
    [0, 5, 4],
    [0, 1, 5],
    [6, 1, 2],
    [6, 2, 3],
    [6, 3, 4],
    [6, 4, 5],
    [6, 5, 1],
];

const SHARD_TEMPLATES: &[ShardTemplate] = &[
    ShardTemplate {
        verts: V0_VERTS,
        tris: V0_TRIS,
    },
    ShardTemplate {
        verts: V1_VERTS,
        tris: V1_TRIS,
    },
    ShardTemplate {
        verts: V2_VERTS,
        tris: V2_TRIS,
    },
    ShardTemplate {
        verts: V3_VERTS,
        tris: V3_TRIS,
    },
    ShardTemplate {
        verts: V4_VERTS,
        tris: V4_TRIS,
    },
];

// ---------------------------------------------------------------------------
// Fast deterministic SplitMix64 PRNG (save/load bit-exact across platforms)
// ---------------------------------------------------------------------------

struct SplitMix64(u64);

impl SplitMix64 {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) * (1.0 / 16_777_216.0)
    }

    fn next_signed(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }

    fn next_unit_vec3(&mut self) -> Vec3 {
        let z = self.next_signed();
        let phi = self.next_f32() * std::f32::consts::TAU;
        let r = (1.0 - z * z).max(0.0).sqrt();
        Vec3::new(r * phi.cos(), z, r * phi.sin())
    }

    /// Shoemake's uniform random quaternion.
    fn next_rotation(&mut self) -> Quat {
        let u1 = self.next_f32();
        let u2 = self.next_f32() * std::f32::consts::TAU;
        let u3 = self.next_f32() * std::f32::consts::TAU;
        let s1 = (1.0 - u1).sqrt();
        let s2 = u1.sqrt();
        Quat::from_xyzw(s1 * u2.sin(), s1 * u2.cos(), s2 * u3.sin(), s2 * u3.cos()).normalize()
    }
}

fn hash_cell_seed(seed: u32, cell: IVec3) -> u64 {
    let mut h = u64::from(seed) ^ 0x9e37_79b9_7f4a_7c15;
    for coord in [cell.x, cell.y, cell.z] {
        h ^= (coord as u32 as u64).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        h = (h ^ (h >> 30)).wrapping_mul(0x94d0_49bb_1331_11eb);
    }
    h ^ (h >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_box_spec() -> DecorativeScatterSpec {
        DecorativeScatterSpec {
            seed: 42,
            volume: ScatterVolume::Box {
                half_extents: Meters3::new(400.0, 120.0, 400.0),
            },
            count: 600,
            piece_radius: (Meters(2.0), Meters(9.0)),
            fade: (Meters(900.0), Meters(1_600.0)),
            coloring: ScatterColoring::Palette(vec![
                LinearRgba::new(0.4, 0.6, 0.8, 1.0),
                LinearRgba::new(0.8, 0.9, 1.0, 1.0),
            ]),
            roughness: 0.28,
            metallic: 0.0,
            reflectance: 0.55,
            shadow_sphere_local: None,
            windowed: false,
        }
    }

    #[test]
    fn static_scatter_chunks_are_deterministic_and_within_volume() {
        let spec = sample_box_spec();
        let a = build_static_scatter_chunks(&spec);
        let b = build_static_scatter_chunks(&spec);
        assert!(!a.is_empty());
        assert_eq!(a.len(), b.len());
        let total_verts_a: usize = a.iter().map(Mesh::count_vertices).sum();
        let total_verts_b: usize = b.iter().map(Mesh::count_vertices).sum();
        assert_eq!(total_verts_a, total_verts_b);
        assert!(
            a.len() <= 36,
            "chunk count should stay compact for draw-call efficiency, got {}",
            a.len()
        );

        // Every shard center packed in UV_0/UV_1.x must lie inside the box.
        for mesh in &a {
            let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv0)) =
                mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("missing UV_0");
            };
            let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv1)) =
                mesh.attribute(Mesh::ATTRIBUTE_UV_1)
            else {
                panic!("missing UV_1");
            };
            for (u0, u1) in uv0.iter().zip(uv1.iter()) {
                let center = Vec3::new(u0[0], u0[1], u1[0]);
                assert!(
                    spec.volume.contains_engine(center),
                    "piece center {center:?} escaped volume"
                );
                assert!((0.0..=1.0).contains(&u1[1]), "stagger out of range");
            }
        }
    }

    #[test]
    fn ring_volume_and_windowed_cells_are_deterministic_and_bounded() {
        // Large gas-giant-scale ring: total count = 300_000 across whole ring,
        // shadow sphere authored in meters (5_000 m -> 500 u in uniform).
        let spec = DecorativeScatterSpec {
            seed: 1337,
            volume: ScatterVolume::Ring {
                inner_radius: Meters(8_000.0),
                outer_radius: Meters(16_000.0),
                thickness: Meters(90.0),
            },
            count: 300_000,
            piece_radius: (Meters(1.5), Meters(6.0)),
            fade: (Meters(400.0), Meters(900.0)),
            coloring: ScatterColoring::RadialBands(vec![
                LinearRgba::new(0.65, 0.58, 0.48, 1.0),
                LinearRgba::new(0.85, 0.80, 0.72, 0.0), // empty gap
                LinearRgba::new(0.50, 0.48, 0.46, 1.0),
            ]),
            roughness: 0.65,
            metallic: 0.0,
            reflectance: 0.45,
            shadow_sphere_local: Some((Meters3::ZERO, Meters(5_000.0))),
            windowed: true,
        };
        assert!(spec.validate().is_ok());

        let expected = expected_windowed_draws_per_cell(&spec, 45.0);
        assert!(expected > 0.0 && expected <= MAX_WINDOWED_DRAWS_PER_CELL);

        // Cell inside inner solid band: x in [855u, 900u] (8,550m..9,000m,
        // radial_t in [0.068, 0.125] -> band 0, alpha = 1.0).
        let cell = IVec3::new(19, 0, 0);
        let m1 = build_windowed_cell_mesh(&spec, cell, 45.0, 180.0)
            .expect("cell inside solid ring band should yield shards");
        let m2 = build_windowed_cell_mesh(&spec, cell, 45.0, 180.0)
            .expect("cell inside ring must be deterministic");
        assert_eq!(m1.count_vertices(), m2.count_vertices());
        assert!(
            m1.count_vertices() >= 1_500,
            "thin ring cell must keep full Y-clamped density, got {} verts",
            m1.count_vertices()
        );

        // Cell sitting completely inside the middle empty gap (band 1, alpha=0):
        // radial_t in [1/3, 2/3] -> r in [10,667m, 13,333m] -> x in [1170u, 1215u].
        assert!(
            build_windowed_cell_mesh(&spec, IVec3::new(26, 0, 0), 45.0, 180.0).is_none(),
            "alpha=0.0 radial band must leave a clean empty gap"
        );

        // Cell above the ring plane (cy = 1 -> y in [45u, 90u]) must exit early.
        assert!(
            build_windowed_cell_mesh(&spec, IVec3::new(19, 1, 0), 45.0, 180.0).is_none(),
            "cell above thin ring thickness must stay empty"
        );

        // Cell inside the planet hole at origin must yield zero shards.
        assert!(
            build_windowed_cell_mesh(&spec, IVec3::ZERO, 45.0, 180.0).is_none(),
            "cell inside inner ring hole must stay empty"
        );

        // Shadow sphere radius converted from 5,000 m -> 500 engine units.
        let mat = spec.build_material();
        assert!((mat.extension.uniform.shadow_sphere_local.w - 500.0).abs() < 1e-3);
    }

    #[test]
    fn windowed_desired_cells_cover_entire_camera_cell_without_pop_in() {
        let fade_end = 90.0_f32;
        let cell_size = 45.0_f32;
        let half_ext = Vec3::splat(500.0);
        let cam_cell = IVec3::new(3, -1, 2);

        let loaded = desired_windowed_cells(cam_cell, cell_size, fade_end, half_ext);

        let cam_min = cam_cell.as_vec3() * cell_size;
        let offsets = [0.0_f32, 0.25, 0.5, 0.75, 1.0];
        let mut reachable = HashSet::new();
        for oz in offsets {
            for oy in offsets {
                for ox in offsets {
                    let cam_pos = cam_min + Vec3::new(ox, oy, oz) * cell_size;
                    for dz in -5..=5 {
                        for dy in -5..=5 {
                            for dx in -5..=5 {
                                let cell = cam_cell + IVec3::new(dx, dy, dz);
                                let cell_min = cell.as_vec3() * cell_size;
                                let cell_max = cell_min + Vec3::splat(cell_size);
                                let closest = cam_pos.clamp(cell_min, cell_max);
                                if cam_pos.distance(closest) < fade_end - 1e-4 {
                                    assert!(
                                        loaded.contains(&cell),
                                        "cell {cell:?} has a point within fade_end of cam_pos {cam_pos:?} inside {cam_cell:?}"
                                    );
                                    reachable.insert(cell);
                                }
                            }
                        }
                    }
                }
            }
        }
        // Tightness: every loaded cell has pieces strictly inside fade_end from
        // cam_cell (cells at gap == fade_end are already shrunk to zero size).
        assert_eq!(loaded, reachable);
        assert_eq!(loaded.len(), 125);

        // Flat ring (fade_end = 2 * cell_size) loads exactly 25 XZ columns.
        let ring_loaded = desired_windowed_cells(
            IVec3::new(20, 0, 0),
            cell_size,
            fade_end,
            Vec3::new(1_500.0, 10.0, 1_500.0),
        );
        let xz_columns: HashSet<(i32, i32)> = ring_loaded.iter().map(|c| (c.x, c.z)).collect();
        assert_eq!(xz_columns.len(), 25);
    }

    #[test]
    fn radial_bands_have_hard_edges_and_alpha_density() {
        let bands = ScatterColoring::RadialBands(vec![
            LinearRgba::new(1.0, 0.0, 0.0, 1.0), // band 0: full red
            LinearRgba::new(0.0, 1.0, 0.0, 0.0), // band 1: empty gap
            LinearRgba::new(0.0, 0.0, 1.0, 0.3), // band 2: thin blue
        ]);
        let mut rng = SplitMix64::new(99);

        // Right up against the boundary (t = 0.33), band 0 stays pure red (no green bleed).
        let c0 = bands.sample(0.33, &mut rng).expect("full band must emit");
        assert!(c0.red > 0.8 && c0.green == 0.0 && c0.blue == 0.0 && c0.alpha == 1.0);

        // Inside band 1 (alpha = 0.0), never emits.
        for _ in 0..50 {
            assert!(bands.sample(0.5, &mut rng).is_none());
        }

        // Inside band 2 (alpha = 0.3), emits ~30% pure blue with no red/green bleed.
        let mut hits = 0u32;
        for _ in 0..1_000 {
            if let Some(c) = bands.sample(0.85, &mut rng) {
                assert!(c.blue > 0.8 && c.red == 0.0 && c.green == 0.0);
                hits += 1;
            }
        }
        assert!(
            (220..=380).contains(&hits),
            "expected ~300/1000 hits for alpha=0.3, got {hits}"
        );
    }

    #[test]
    fn all_shard_templates_have_outward_ccw_winding() {
        for (variant, tpl) in SHARD_TEMPLATES.iter().enumerate() {
            for (tri_idx, &[i0, i1, i2]) in tpl.tris.iter().enumerate() {
                let p0 = tpl.verts[i0];
                let p1 = tpl.verts[i1];
                let p2 = tpl.verts[i2];
                let normal = (p1 - p0).cross(p2 - p0);
                let centroid = (p0 + p1 + p2) / 3.0;
                assert!(
                    normal.dot(centroid) > 0.0,
                    "shard template {variant} tri {tri_idx} [{i0},{i1},{i2}] has inward winding"
                );
            }
        }
    }

    #[test]
    fn scatter_validation_rejects_invalid_volumes_and_ranges() {
        let mut bad = sample_box_spec();
        bad.count = 0;
        assert!(bad.validate().is_err());

        bad = sample_box_spec();
        bad.count = MAX_SCATTER_PIECE_COUNT + 1;
        assert!(bad.validate().is_err());

        bad = sample_box_spec();
        bad.volume = ScatterVolume::Ring {
            inner_radius: Meters(500.0),
            outer_radius: Meters(400.0),
            thickness: Meters(50.0),
        };
        assert!(bad.validate().is_err());

        bad = sample_box_spec();
        bad.fade = (Meters(1_000.0), Meters(800.0));
        assert!(bad.validate().is_err());

        bad = sample_box_spec();
        bad.piece_radius = (Meters(8.0), Meters(4.0));
        assert!(bad.validate().is_err());
    }
}
