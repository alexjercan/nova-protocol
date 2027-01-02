//! The faceted asteroid: its flat facets, their paint, and the paint of the
//! holes cut into it.
//!
//! # One surface, two samplings
//!
//! [`AsteroidBody`] puts its icosphere vertices on the rock's meshed pristine
//! field, the mesh the pristine hull is taken from, and not on the analytic
//! `RockHeight` the grid samples: on a big rock a grid cell is several metres,
//! and the analytic surface stands that far off the field the hull, extent and
//! ore come from. Every facet is therefore a chord of that mesh and lies
//! inside the hull. The body only chooses how finely the one surface is
//! faceted; it never moves it.
//!
//! What damage does to the shape is `asteroid_solid`'s: it cuts holes out of
//! the volume under these facets. This module paints the result. Skin keeps
//! the colour of the facet it is part of, darkened round a crater, and a
//! hole's wall wears the kind's fresh interior colour, darker with depth.
//!
//! # Units
//!
//! Everything here is in the rock node's UNIT space: the node carries
//! `Transform::from_scale(radius)`, like the field. The facet size is a world
//! length, so the constructor takes the node's scale.

use avian3d::prelude::Collider;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use noise::{NoiseFn, Perlin};
use nova_gameplay::prelude::{unit_sphere_point, DamageMark, SeedStream, SignedField};

use super::{
    asteroid_kind::prelude::{AsteroidKindId, KIND_CARBON, KIND_ICE, KIND_METAL, KIND_ROCK},
    asteroid_solid::{bands, face_towards, topology, Band, CutSurface, FACET_LEVEL_MAX},
    asteroid_surface::ROCK_BASE,
};

/// The rock body and the kind styles.
pub mod prelude {
    pub use super::{paint_chunk_mesh, AsteroidBody, RockStyle};
}

/// Target facet edge, WORLD units (8.5 m), near the hull's own triangle size.
/// Sets the icosphere subdivision.
const FACET: f32 = 0.85;

/// Native icosphere subdivision level (`2..=FACET_LEVEL_MAX`) for a rock with
/// nominal engine-unit radius `scale`.
pub(super) fn asteroid_native_level(scale: f32) -> usize {
    let base_world = ROCK_BASE * scale;
    ((1.05 * base_world / FACET).log2().round() as usize).clamp(2, FACET_LEVEL_MAX)
}

/// How far into the rock a hole's wall keeps the full fresh colour, and where
/// it has lost all the light it loses, WORLD units.
const FRESH_TO: f32 = 0.5;
const DARK_FROM: f32 = 4.0;

/// Everything that makes one kind look and break like itself.
#[derive(Debug)]
pub struct RockStyle {
    /// Four tones, dark to light, picked per face. sRGB hex.
    tones: [u32; 4],
    /// Patch colour (iron stain, rust, dirty ice, dust) and its share.
    accent: u32,
    accent_amount: f32,
    /// Thin vein colour (quartz, bright metal, deep cracks) and its share.
    vein: u32,
    vein_amount: f32,
    /// How much strata banding drives the tone choice over patches.
    strata: f32,
    /// Freshly exposed interior: a crater floor and the chips.
    fresh: u32,

    roughness: f32,
    metallic: f32,
    reflectance: f32,
}

const ROCK_STYLE: RockStyle = RockStyle {
    tones: [0x5e4e40, 0x685646, 0x735f4d, 0x7e6953],
    accent: 0x7a5238,
    accent_amount: 0.5,
    vein: 0xa89679,
    vein_amount: 0.45,
    strata: 0.25,
    fresh: 0xd5a676,
    roughness: 0.92,
    metallic: 0.0,
    reflectance: 0.35,
};

const METAL_STYLE: RockStyle = RockStyle {
    tones: [0x45474a, 0x4c4e51, 0x545658, 0x5c5d5d],
    accent: 0x6e4630,
    accent_amount: 0.55,
    vein: 0xc4ccd4,
    vein_amount: 0.85,
    strata: 0.15,
    fresh: 0xd8e0e8,
    roughness: 0.62,
    metallic: 0.35,
    reflectance: 0.5,
};

const ICE_STYLE: RockStyle = RockStyle {
    tones: [0x7b9db1, 0x88aabd, 0x95b6c8, 0xa3c2d2],
    accent: 0x6f7f88,
    accent_amount: 0.45,
    vein: 0x2f6a91,
    vein_amount: 0.8,
    strata: 0.35,
    fresh: 0x7fe3ff,
    roughness: 0.45,
    metallic: 0.0,
    reflectance: 0.5,
};

const CARBON_STYLE: RockStyle = RockStyle {
    tones: [0x1b1a19, 0x201e1c, 0x252320, 0x2a2724],
    accent: 0x3b3026,
    accent_amount: 0.45,
    vein: 0x4a4540,
    vein_amount: 0.3,
    strata: 0.15,
    fresh: 0x7a5d44,
    roughness: 0.97,
    metallic: 0.0,
    reflectance: 0.3,
};

impl RockStyle {
    /// The style a kind is painted and cratered by. The four stock kinds have
    /// their own; any other kind is cratered as rock.
    pub fn of(kind: &AsteroidKindId) -> &'static Self {
        Self::stock(kind).unwrap_or(&ROCK_STYLE)
    }

    /// The style of a stock painted kind, or `None` for any other kind.
    pub fn stock(kind: &AsteroidKindId) -> Option<&'static Self> {
        match kind.as_str() {
            KIND_ROCK => Some(&ROCK_STYLE),
            KIND_METAL => Some(&METAL_STYLE),
            KIND_ICE => Some(&ICE_STYLE),
            KIND_CARBON => Some(&CARBON_STYLE),
            _ => None,
        }
    }

    /// The PBR response a painted rock of this style is drawn with. Colour
    /// comes from the mesh's vertex colours.
    pub fn surface_material(&self) -> StandardMaterial {
        StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: self.roughness,
            metallic: self.metallic,
            reflectance: self.reflectance,
            ..default()
        }
    }

    /// The material for chips knocked off a rock of this style: the fresh
    /// interior colour, so debris matches the crater it came out of.
    pub fn chip_material(&self) -> StandardMaterial {
        StandardMaterial {
            base_color: Color::LinearRgba(LinearRgba::from_vec3(linear(self.fresh))),
            perceptual_roughness: self.roughness,
            metallic: self.metallic,
            ..default()
        }
    }

    /// The mid tone, for a schematic swatch without the seeded paint.
    pub fn swatch(&self) -> Color {
        Color::LinearRgba(LinearRgba::from_vec3(linear(self.tones[1])))
    }
}

/// One rock's facets, their paint, and the frame its solid is cut in.
///
/// PURE: the seed, kind, scale and pristine field decide all of it. A cache
/// beside the carve field, rebuilt at a thaw and never saved.
#[derive(Debug)]
pub struct AsteroidBody {
    /// The icosphere level of the facets.
    pub(super) level: usize,
    /// World units per unit.
    pub(super) scale: f32,
    /// Mean edge of the lattice's surface cells: half a facet's.
    pub(super) cell: f32,
    /// How far the outermost facet corner is from the centre.
    pub(super) reach: f32,
    /// The surface points of the level past `level`: the facets' corners, then
    /// the middles of their edges, which lie ON those edges.
    pub(super) surface: Vec<Vec3>,
    /// The layers of the solid under the facets.
    pub(super) bands: Vec<Band>,
    /// The rock's pristine carve field, whose mesh the facets sit on.
    pristine: SignedField,
    /// Colour per facet, linear RGB. `None` for a kind that keeps its image.
    base_color: Option<Vec<Vec3>>,
    fresh: Vec3,
}

impl AsteroidBody {
    /// The pristine body of a `kind` rock with this `seed` at `scale` world
    /// units per unit, drawn on `pristine`, the rock's pristine carve field.
    /// `painted` writes per-face colour; a kind drawn from an image gets
    /// none.
    pub fn new(
        seed: u32,
        kind: &AsteroidKindId,
        scale: f32,
        painted: bool,
        pristine: SignedField,
    ) -> Self {
        assert!(
            scale.is_finite() && scale > 0.0,
            "rock scale {scale} is not a positive length"
        );
        let style = RockStyle::of(kind);
        let level = asteroid_native_level(scale);
        let facets = topology(level);

        let meshed = Collider::trimesh_from_mesh(&pristine.surface().build())
            .expect("a pristine rock field meshes to a closed surface");
        let mut surface: Vec<Vec3> = facets
            .points
            .iter()
            .map(|&direction| direction * outer_surface(&meshed, &pristine, direction))
            .collect();
        let middles: Vec<Vec3> = topology(level + 1)
            .parents
            .iter()
            .map(|&[a, b]| surface[a as usize].midpoint(surface[b as usize]))
            .collect();

        let edge = facets
            .faces
            .iter()
            .map(|&[a, b, _]| surface[a as usize].distance(surface[b as usize]))
            .sum::<f32>()
            / facets.faces.len() as f32;
        let base_color = painted.then(|| base_colors(seed, style, &surface, edge, level));
        let reach = surface.iter().map(|at| at.length()).fold(0.0, f32::max);
        surface.extend(middles);
        Self {
            level,
            scale,
            cell: 0.5 * edge,
            reach,
            surface,
            bands: bands(level),
            pristine,
            base_color,
            fresh: linear(style.fresh),
        }
    }

    /// How many triangles the rock is drawn with before any carve.
    pub(super) fn facets(&self) -> usize {
        topology(self.level).faces.len()
    }

    /// The rock's carve field before any carve, in unit space.
    pub fn pristine(&self) -> &SignedField {
        &self.pristine
    }

    /// The mesh of the rock before any carve: one flat triangle per facet.
    pub fn mesh(&self) -> Mesh {
        let faces = &topology(self.level).faces;
        flat_mesh(
            faces
                .iter()
                .map(|face| face.map(|v| self.surface[v as usize])),
            self.base_color
                .as_ref()
                .map(|colors| colors.iter().copied()),
        )
    }

    /// Build a pristine GPU-only render mesh capped at `max_level` (`2..=5`),
    /// preserving the rock's exact seeded silhouette and face paint without
    /// allocating carve-only subdivision tables.
    pub(super) fn pristine_mesh_capped(
        seed: u32,
        kind: &AsteroidKindId,
        scale: f32,
        painted: bool,
        pristine: SignedField,
        max_level: usize,
    ) -> Mesh {
        assert!(
            scale.is_finite() && scale > 0.0,
            "rock scale {scale} is not a positive length"
        );
        let level = asteroid_native_level(scale).min(max_level.clamp(2, FACET_LEVEL_MAX));
        let style = RockStyle::of(kind);
        let facets = topology(level);
        let meshed = Collider::trimesh_from_mesh(&pristine.surface().build())
            .expect("a pristine rock field meshes to a closed surface");
        let surface: Vec<Vec3> = facets
            .points
            .iter()
            .map(|&direction| direction * outer_surface(&meshed, &pristine, direction))
            .collect();
        let edge = facets
            .faces
            .iter()
            .map(|&[a, b, _]| surface[a as usize].distance(surface[b as usize]))
            .sum::<f32>()
            / facets.faces.len() as f32;
        let colors = painted.then(|| base_colors(seed, style, &surface, edge, level));
        let mesh = flat_mesh(
            facets
                .faces
                .iter()
                .map(|face| face.map(|v| surface[v as usize])),
            colors.as_ref().map(|c| c.iter().copied()),
        );
        with_render_world_usage(mesh)
    }

    /// Build a low-poly (`level 2`, 320 tris, ~38 KiB) GPU-only mesh for the
    /// shared Far-tier asteroid pool, scaled to `target_extent` in unit space.
    pub(super) fn far_pool_mesh(
        seed: u32,
        kind: &AsteroidKindId,
        painted: bool,
        pristine: SignedField,
        target_extent: f32,
    ) -> Mesh {
        const FAR_LEVEL: usize = 2;
        let style = RockStyle::of(kind);
        let facets = topology(FAR_LEVEL);
        let meshed = Collider::trimesh_from_mesh(&pristine.surface().build())
            .expect("a pristine rock field meshes to a closed surface");
        let mut surface: Vec<Vec3> = facets
            .points
            .iter()
            .map(|&direction| direction * outer_surface(&meshed, &pristine, direction))
            .collect();
        let reach = surface
            .iter()
            .map(|at| at.length())
            .fold(0.0, f32::max)
            .max(1e-3);
        let scale_to_bucket = target_extent / reach;
        for point in &mut surface {
            *point *= scale_to_bucket;
        }
        let edge = facets
            .faces
            .iter()
            .map(|&[a, b, _]| surface[a as usize].distance(surface[b as usize]))
            .sum::<f32>()
            / facets.faces.len() as f32;
        let colors = painted.then(|| base_colors(seed, style, &surface, edge, FAR_LEVEL));
        let mesh = flat_mesh(
            facets
                .faces
                .iter()
                .map(|face| face.map(|v| surface[v as usize])),
            colors.as_ref().map(|c| c.iter().copied()),
        );
        with_render_world_usage(mesh)
    }

    /// The mesh of `rock`, which `marks` were cut out of.
    ///
    /// The paint is a pure function of the two, so a thaw paints the surface
    /// it saved as it was.
    pub(super) fn carved_mesh(&self, rock: &CutSurface, marks: &[DamageMark]) -> Mesh {
        let corners = |triangle: &[u32; 3]| triangle.map(|v| rock.vertices[v as usize]);
        let colors = self.base_color.as_ref().map(|base| {
            let scorch = self.rims(marks).scorch;
            rock.triangles
                .iter()
                .enumerate()
                .map(|(index, triangle)| {
                    let [a, b, c] = corners(triangle);
                    let centre = (a + b + c) / 3.0;
                    let direction = centre.normalize_or(Vec3::Y);
                    if index < rock.skin {
                        let fine = face_towards(self.level + 1, direction);
                        let burnt = topology(self.level + 1).faces[fine]
                            .iter()
                            .map(|&v| scorch[v as usize])
                            .sum::<f32>()
                            / 3.0;
                        return base[fine / 4] * (1.0 - 0.55 * burnt);
                    }
                    let (_, skin) = self.surface_towards(direction);
                    let depth = (skin - centre.length()) * self.scale;
                    self.fresh * (1.0 - 0.5 * smoothstep(FRESH_TO, DARK_FROM, depth))
                })
                .collect::<Vec<_>>()
        });
        flat_mesh(
            rock.triangles.iter().map(corners),
            colors.map(Vec::into_iter),
        )
    }
}

/// The paint of every facet before damage.
fn base_colors(
    seed: u32,
    style: &RockStyle,
    corners: &[Vec3],
    edge: f32,
    level: usize,
) -> Vec<Vec3> {
    let faces = &topology(level).faces;
    let mut neighbours = vec![Vec::new(); corners.len()];
    for &[a, b, c] in faces {
        for (v, others) in [(a, [b, c]), (b, [c, a]), (c, [a, b])] {
            for other in others {
                if !neighbours[v as usize].contains(&other) {
                    neighbours[v as usize].push(other);
                }
            }
        }
    }
    // Positive in hollows, negative on crests, in facet edges. Baked from the
    // rest shape; a hole gets its shading from the light.
    let cavity: Vec<f32> = (0..corners.len())
        .map(|v| {
            let mean = neighbours[v]
                .iter()
                .map(|&n| corners[n as usize].length())
                .sum::<f32>()
                / neighbours[v].len() as f32;
            ((mean - corners[v].length()) / edge).clamp(-1.0, 1.0)
        })
        .collect();
    let paint = Paint::new(seed, style);
    faces
        .iter()
        .enumerate()
        .map(|(face, &[a, b, c])| {
            let [a, b, c] = [a, b, c].map(|v| v as usize);
            let centre = (corners[a] + corners[b] + corners[c]) / 3.0;
            let hollow = (cavity[a] + cavity[b] + cavity[c]) / 3.0;
            paint.face(centre / ROCK_BASE, hollow) * (1.0 + 0.025 * hash_signed(seed, face as u32))
        })
        .collect()
}

/// Mark a mesh for GPU-only retention so `Assets<Mesh>` frees its CPU copy
/// immediately after upload while keeping `AsteroidRenderMesh` copies intact.
pub(super) fn with_render_world_usage(mut mesh: Mesh) -> Mesh {
    mesh.asset_usage = RenderAssetUsages::RENDER_WORLD;
    mesh
}

/// A flat-shaded mesh, one colour per triangle when there are any.
fn flat_mesh(
    triangles: impl ExactSizeIterator<Item = [Vec3; 3]>,
    colors: Option<impl Iterator<Item = Vec3>>,
) -> Mesh {
    let mut positions = Vec::with_capacity(triangles.len() * 3);
    let mut normals = Vec::with_capacity(triangles.len() * 3);
    for [a, b, c] in triangles {
        let normal = (b - a).cross(c - a).normalize_or(Vec3::Y).to_array();
        positions.extend([a, b, c].map(|point| point.to_array()));
        normals.extend([normal; 3]);
    }
    let mut mesh = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
    mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    if let Some(colors) = colors {
        let colors: Vec<[f32; 4]> = colors
            .flat_map(|color| [color.extend(1.0).to_array(); 3])
            .collect();
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    }
    mesh
}

/// Give a severed piece's mesh the flat paint of the rock it came off:
/// one colour per face, its vertices split so faces do not blend.
///
/// The piece is in its own space, so its paint is read at its own positions:
/// the same palette and grain as the rock, not the same patch of it.
pub fn paint_chunk_mesh(mesh: &Mesh, seed: u32, kind: &AsteroidKindId) -> Mesh {
    let style = RockStyle::of(kind);
    let paint = Paint::new(seed, style);
    let Some(VertexAttributeValues::Float32x3(positions)) =
        mesh.attribute(Mesh::ATTRIBUTE_POSITION)
    else {
        return mesh.clone();
    };
    let indices: Vec<usize> = match mesh.indices() {
        Some(indices) => indices.iter().collect(),
        None => (0..positions.len()).collect(),
    };
    let source_uvs = match mesh.attribute(Mesh::ATTRIBUTE_UV_0) {
        Some(VertexAttributeValues::Float32x2(uvs)) => Some(uvs),
        _ => None,
    };
    let mut points = Vec::with_capacity(indices.len());
    let mut normals = Vec::with_capacity(indices.len());
    let mut colors = Vec::with_capacity(indices.len());
    let mut uvs = Vec::with_capacity(indices.len());
    for triangle in indices.as_chunks::<3>().0 {
        let [a, b, c] = [0, 1, 2].map(|k| Vec3::from_array(positions[triangle[k]]));
        let normal = (b - a).cross(c - a).normalize_or(Vec3::Y);
        let centre = (a + b + c) / 3.0;
        let color = paint.face(centre / ROCK_BASE, 0.0).extend(1.0).to_array();
        for (k, point) in [a, b, c].into_iter().enumerate() {
            points.push(point.to_array());
            normals.push(normal.to_array());
            colors.push(color);
            uvs.push(source_uvs.map_or([0.0, 0.0], |source| source[triangle[k]]));
        }
    }
    let count = points.len() as u32;
    let mut painted = Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::default(),
    );
    painted.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
    painted.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
    painted.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
    painted.insert_attribute(Mesh::ATTRIBUTE_UV_0, uvs);
    painted.insert_indices(Indices::U32((0..count).collect()));
    painted
}

/// Per-face colour choice from seeded noise on the rest surface.
struct Paint {
    noise: Perlin,
    strata_axis: Vec3,
    strata_frequency: f32,
    tones: [Vec3; 4],
    accent: Vec3,
    accent_amount: f32,
    vein: Vec3,
    vein_amount: f32,
    strata: f32,
}

impl Paint {
    fn new(seed: u32, style: &RockStyle) -> Self {
        let mut stream = SeedStream::new(seed ^ 0xc010_75ed);
        Self {
            noise: Perlin::new(seed ^ 0x9e37_79b9),
            strata_axis: unit_sphere_point(stream.next_u32()),
            strata_frequency: 1.5 + 1.5 * stream.unit(),
            tones: style.tones.map(linear),
            accent: linear(style.accent),
            accent_amount: style.accent_amount,
            vein: linear(style.vein),
            vein_amount: style.vein_amount,
            strata: style.strata,
        }
    }

    /// `unit` is the face centre in base radii, so every field scales with
    /// the rock: a vein or a stain spans several facets on any size.
    fn face(&self, unit: Vec3, hollow: f32) -> Vec3 {
        let patch = fbm(&self.noise, unit * 0.9, 2);
        let wobble = fbm(&self.noise, unit * 1.1 + Vec3::splat(7.7), 2);
        let band =
            (unit.dot(self.strata_axis) * self.strata_frequency + wobble * 0.8).rem_euclid(1.0);
        let pick = ((0.5 + 0.9 * patch).clamp(0.0, 1.0) * (1.0 - self.strata) + band * self.strata)
            .clamp(0.0, 0.999);
        // Stepped, not blended: neighbouring faces share a tone or change it
        // outright, which is what reads as low-poly rather than as a blur.
        let mut color = self.tones[(pick * 4.0) as usize];

        let stain = fbm(&self.noise, unit * 1.3 + Vec3::splat(31.0), 2);
        color = color.lerp(
            self.accent,
            smoothstep(0.2, 0.32, stain) * self.accent_amount,
        );
        let vein = ridged(&self.noise, unit * 1.25 + Vec3::splat(57.0), 1);
        color = color.lerp(self.vein, smoothstep(0.8, 0.86, vein) * self.vein_amount);

        color * (1.0 - 0.38 * hollow.max(0.0) + 0.12 * (-hollow).max(0.0))
    }
}

/// Spatial buckets over points that never move.
#[derive(Debug)]
pub(super) struct Grid {
    min: Vec3,
    cell: f32,
    dims: UVec3,
    start: Vec<u32>,
    items: Vec<u32>,
}

impl Grid {
    pub(super) fn new(points: &[Vec3], cell: f32) -> Self {
        let min = points.iter().copied().fold(Vec3::MAX, Vec3::min);
        let max = points.iter().copied().fold(Vec3::MIN, Vec3::max);
        let dims = (((max - min) / cell).floor().as_uvec3() + UVec3::ONE).max(UVec3::ONE);
        let index = |p: Vec3| -> usize {
            let c = ((p - min) / cell).floor().as_uvec3().min(dims - UVec3::ONE);
            (c.x + dims.x * (c.y + dims.y * c.z)) as usize
        };
        let mut counts = vec![0u32; (dims.x * dims.y * dims.z) as usize + 1];
        for &p in points {
            counts[index(p) + 1] += 1;
        }
        for i in 1..counts.len() {
            counts[i] += counts[i - 1];
        }
        let mut fill = counts.clone();
        let mut items = vec![0u32; points.len()];
        for (i, &p) in points.iter().enumerate() {
            let slot = &mut fill[index(p)];
            items[*slot as usize] = i as u32;
            *slot += 1;
        }
        Self {
            min,
            cell,
            dims,
            start: counts,
            items,
        }
    }

    /// Every point in the cells a sphere overlaps. The caller tests distance.
    pub(super) fn query(&self, centre: Vec3, radius: f32, out: &mut Vec<u32>) {
        let low = ((centre - radius - self.min) / self.cell).floor();
        let high = ((centre + radius - self.min) / self.cell).floor();
        let top = (self.dims - UVec3::ONE).as_vec3();
        if high.cmplt(Vec3::ZERO).any() || low.cmpgt(top).any() {
            return;
        }
        let low = low.max(Vec3::ZERO).as_uvec3();
        let high = high.min(top).as_uvec3();
        for z in low.z..=high.z {
            for y in low.y..=high.y {
                for x in low.x..=high.x {
                    let cell = (x + self.dims.x * (y + self.dims.y * z)) as usize;
                    out.extend(
                        &self.items[self.start[cell] as usize..self.start[cell + 1] as usize],
                    );
                }
            }
        }
    }
}

/// How far out along `direction` (unit) the rock's pristine `surface` is:
/// the first hit of a ray coming in from outside `field`, whose mesh it is.
/// The field samples a radius per direction, so it is star-shaped from its
/// centre and the first hit is the only one.
fn outer_surface(surface: &Collider, field: &SignedField, direction: Vec3) -> f32 {
    // Past the grid's corners, so outside everything the field can mesh.
    let start = 2.0 * field.half_extent();
    let hit = surface.cast_ray(
        Vec3::ZERO,
        Quat::IDENTITY,
        direction * start,
        -direction,
        start,
        false,
    );
    // A ray can slip through the seam between two triangles at float
    // precision. The field's own zero crossing is the same surface to within
    // a fraction of a cell there.
    hit.map_or_else(|| field_crossing(field, direction), |(toi, _)| start - toi)
}

/// Where `field` first crosses zero along `direction` coming in from the
/// grid wall, refined to well under a hundredth of a cell.
fn field_crossing(field: &SignedField, direction: Vec3) -> f32 {
    let step = 0.5 * field.cell_size();
    let mut outside = field.half_extent();
    let mut radius = outside - step;
    while radius > 0.0 && field.value_at(direction * radius) > 0.0 {
        outside = radius;
        radius -= step;
    }
    let mut inside = radius.max(0.0);
    for _ in 0..8 {
        let middle = 0.5 * (inside + outside);
        if field.value_at(direction * middle) <= 0.0 {
            inside = middle;
        } else {
            outside = middle;
        }
    }
    0.5 * (inside + outside)
}

fn fbm(noise: &Perlin, p: Vec3, octaves: u32) -> f32 {
    let (mut sum, mut amplitude, mut frequency) = (0.0, 0.5, 1.0);
    for _ in 0..octaves {
        sum += amplitude * sample(noise, p * frequency);
        amplitude *= 0.5;
        frequency *= 2.03;
    }
    sum
}

/// Sharp creases where the noise crosses zero, in about `[0, 1]`.
fn ridged(noise: &Perlin, p: Vec3, octaves: u32) -> f32 {
    let (mut sum, mut amplitude, mut frequency, mut total) = (0.0, 0.5, 1.0, 0.0);
    for _ in 0..octaves {
        sum += amplitude * (1.0 - sample(noise, p * frequency).abs()).powi(2);
        total += amplitude;
        amplitude *= 0.5;
        frequency *= 2.11;
    }
    sum / total
}

fn sample(noise: &Perlin, p: Vec3) -> f32 {
    noise.get([f64::from(p.x), f64::from(p.y), f64::from(p.z)]) as f32
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn hash_signed(seed: u32, index: u32) -> f32 {
    let mut stream = SeedStream::new(seed ^ index.wrapping_mul(0x9e37_79b9));
    stream.signed()
}

fn linear(hex: u32) -> Vec3 {
    let srgb = Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    srgb.to_linear().to_vec3()
}
