//! The drawn asteroid: the faceted body, its flat per-face paint, and the
//! craters its damage marks draw on it, ported from the
//! `asteroid_surface_craters` example.
//!
//! # One surface, two samplings
//!
//! A rock is drawn as an [`AsteroidBody`] and collided as its carve field
//! (`asteroid_carve`). The body puts its icosphere vertices on that field's
//! pristine mesh, the mesh the pristine hull is taken from, and not on the
//! analytic `RockHeight` the grid samples: on a big rock a grid cell is tens
//! of metres, and the analytic surface stands that far off the field the
//! collider, mass and ore come from. Every vertex is on that mesh, so every
//! facet is a chord of it and lies inside the hull. The body only chooses
//! how finely the one surface is faceted; it never moves it. The example's own silhouette
//! (ellipsoid, lobe, cleaves, old craters) is not used: it is a different
//! rock, and drawing it would show a shape the collider does not have.
//!
//! The field stays the gameplay authority: mining counts its corners, a
//! remesh of it is the trimesh rounds and ships meet, and a rock whose field
//! runs out dies. A hit reaches it only as a [`DamageMark`], which
//! `nova_gameplay` prices, merges and caps. The body is what the player sees,
//! and it reads the same marks:
//!
//! - Each mark draws a bowl with a raised rim, anchored on the REST surface
//!   where the mark's sphere breaks it: as wide as the sphere's cut there and
//!   as deep as the sphere reaches below it ([`AsteroidBody::rebuild`]). The
//!   bowl lies inside the sphere, so it never shows rock the field kept.
//!   Where bowls overlap, the deepest one is drawn: the field carves the
//!   union of the spheres, and a sum of bowls would dig past it.
//! - Wherever the field is emptier than the drawn surface - inside a mark's
//!   sphere, a mining pit, a severed island - the vertices are pulled in to
//!   the field's surface. The drawn rock never shows material the collider
//!   has lost.
//!
//! A held burst digs one crater because the marks merge it into one.
//!
//! The crater shape is therefore the field's, not the example's. The example
//! stamps a wide, shallow bowl of the hit's volume and carves that; here the
//! carve is the mark's sphere, unchanged, and the bowl follows it. Only the
//! rim stands proud of the collider, by under a quarter of the bowl's depth.
//!
//! # Units
//!
//! Everything here is in the rock node's UNIT space: the node carries
//! `Transform::from_scale(radius)`, like the field. The facet size is a world
//! length, so the constructor takes the node's scale.

use std::collections::HashMap;

use avian3d::prelude::Collider;
use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use noise::{NoiseFn, Perlin};
use nova_gameplay::prelude::{unit_sphere_point, DamageMark, DamageMarks, SeedStream, SignedField};

use super::{
    asteroid_kind::prelude::{AsteroidKindId, KIND_CARBON, KIND_ICE, KIND_METAL, KIND_ROCK},
    asteroid_surface::ROCK_BASE,
};

/// The rock body and the kind styles.
pub mod prelude {
    pub use super::{paint_chunk_mesh, AsteroidBody, RockContact, RockStyle};
}

/// Target facet edge, WORLD units (8.5 m), near the hull's own triangle size.
/// Sets the icosphere subdivision.
const FACET: f32 = 0.85;

/// How far past its bowl radius a stamp moves vertices (the rim and the
/// scorch ring).
const SUPPORT: f32 = 1.75;

/// Rim height as a fraction of bowl depth, and where and how wide it sits in
/// bowl radii.
const RIM_HEIGHT: f32 = 0.24;
const RIM_AT: f32 = 1.02;
const RIM_WIDTH: f32 = 0.26;

/// No vertex moves inside this fraction of its rest radius, however many
/// stamps overlap. Keeps the shell from inverting through the centre.
const FLOOR: f32 = 0.35;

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
    /// their own; every other kind (`plain`, a mod's) is cratered as rock and
    /// keeps its own image for colour.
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

/// One crater as drawn, in the body's unit space: a mark's sphere where it
/// breaks the rest surface.
#[derive(Clone, Copy, Debug, PartialEq)]
struct RockStamp {
    /// Where the bowl is centred, ON THE REST SURFACE.
    anchor: Vec3,
    /// Unit direction the bowl pushes vertices (inward).
    axis: Vec3,
    /// Bowl radius: the sphere's cut through the rest surface.
    radius: f32,
    /// Bowl depth: how far the sphere reaches below the rest surface.
    depth: f32,
}

/// Where a cast met the live surface, unit space.
#[derive(Clone, Copy, Debug)]
pub struct RockContact {
    /// The point on the drawn surface.
    pub point: Vec3,
    /// Outward surface normal around it.
    pub normal: Vec3,
}

/// One rock as it is drawn: rest surface, live surface and its paint.
///
/// A cache, rebuilt from the rock's seed, kind, scale, [`DamageMarks`] and
/// carve field whenever one of those changes. Kept on a drawn node once the
/// rock is marked or mined; nothing about it is saved.
#[derive(Component)]
pub struct AsteroidBody {
    rest: Vec<Vec3>,
    faces: Vec<[u32; 3]>,
    vertex_faces: Vec<Vec<u32>>,
    grid: Grid,
    /// Static colour per face before damage, linear RGB. `None` for a kind
    /// that keeps its image.
    base_color: Option<Vec<Vec3>>,
    /// Per-face brightness jitter, also applied to the exposed colour.
    jitter: Vec<f32>,
    fresh: Vec3,
    edge: f32,
    /// The rock's pristine carve field. The live field is read against it
    /// to tell a carve from the grid's own interpolation error.
    pristine: SignedField,
    /// That field meshed, as the pristine hull is: the rest vertices sit on
    /// it and a mark's crater is anchored on it.
    surface: Collider,

    live: Vec<Vec3>,
    exposure: Vec<f32>,
    scorch: Vec<f32>,
    displacement: Vec<Vec3>,
    /// The deepest bowl that reaches each vertex. Marks carve a union of
    /// spheres, so overlapping bowls draw the deepest one, never their sum:
    /// a sum digs past both spheres into rock the field kept.
    bowl: Vec<f32>,
    stale: bool,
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
        let base_world = ROCK_BASE * scale;
        let subdivisions = ((1.05 * base_world / FACET).log2().round() as u32).clamp(2, 5);
        let (directions, faces) = icosphere(subdivisions);

        let surface = Collider::trimesh_from_mesh(&pristine.surface().build())
            .expect("a pristine rock field meshes to a closed surface");
        let rest: Vec<Vec3> = directions
            .iter()
            .map(|&direction| direction * outer_surface(&surface, &pristine, direction))
            .collect();

        let vertex_count = rest.len();
        let mut vertex_faces = vec![Vec::new(); vertex_count];
        let mut neighbours = vec![Vec::new(); vertex_count];
        for (face, &[a, b, c]) in faces.iter().enumerate() {
            for (v, others) in [(a, [b, c]), (b, [c, a]), (c, [a, b])] {
                vertex_faces[v as usize].push(face as u32);
                for other in others {
                    if !neighbours[v as usize].contains(&other) {
                        neighbours[v as usize].push(other);
                    }
                }
            }
        }

        let edge = faces
            .iter()
            .map(|&[a, b, _]| rest[a as usize].distance(rest[b as usize]))
            .sum::<f32>()
            / faces.len() as f32;

        let jitter: Vec<f32> = (0..faces.len())
            .map(|face| 1.0 + 0.025 * hash_signed(seed, face as u32))
            .collect();
        let base_color = painted.then(|| {
            // Positive in hollows, negative on crests, in facet edges. Baked
            // from the rest shape; a damage bowl gets its shading from the
            // light.
            let cavity: Vec<f32> = (0..vertex_count)
                .map(|v| {
                    let mean = neighbours[v]
                        .iter()
                        .map(|&n| rest[n as usize].length())
                        .sum::<f32>()
                        / neighbours[v].len() as f32;
                    ((mean - rest[v].length()) / edge).clamp(-1.0, 1.0)
                })
                .collect();
            let paint = Paint::new(seed, style);
            faces
                .iter()
                .enumerate()
                .map(|(face, &[a, b, c])| {
                    let [a, b, c] = [a, b, c].map(|v| v as usize);
                    let centre = (rest[a] + rest[b] + rest[c]) / 3.0;
                    let hollow = (cavity[a] + cavity[b] + cavity[c]) / 3.0;
                    paint.face(centre / ROCK_BASE, hollow) * jitter[face]
                })
                .collect()
        });

        let grid = Grid::new(&rest, (edge * 2.5).max(ROCK_BASE / 10.0));
        Self {
            live: rest.clone(),
            exposure: vec![0.0; vertex_count],
            scorch: vec![0.0; vertex_count],
            displacement: vec![Vec3::ZERO; vertex_count],
            bowl: vec![0.0; vertex_count],
            rest,
            faces,
            vertex_faces,
            grid,
            base_color,
            jitter,
            fresh: linear(style.fresh),
            edge,
            pristine,
            surface,
            stale: false,
        }
    }

    /// How far along `course` from `origin` the live surface is, unit space;
    /// `None` when the ray misses it.
    pub fn surface_distance(&self, origin: Vec3, course: Vec3) -> Option<f32> {
        let course = course.try_normalize()?;
        self.raycast(origin, course).map(|(_, t, ..)| t)
    }

    /// Mean facet edge, unit space.
    pub fn edge(&self) -> f32 {
        self.edge
    }

    /// Whether the live surface changed since the last mesh was taken.
    pub fn is_stale(&self) -> bool {
        self.stale
    }

    /// Cast `course` from `origin` (unit space) at the live surface. `None`
    /// when the ray misses it.
    pub fn contact(&self, origin: Vec3, course: Vec3) -> Option<RockContact> {
        let course = course.try_normalize()?;
        let (face, t, ..) = self.raycast(origin, course)?;
        Some(RockContact {
            point: origin + course * t,
            normal: self.patch_normal(face),
        })
    }

    /// The crater `mark` draws: its sphere where it breaks the rest surface
    /// along the line from the centre. `None` when the sphere does not break
    /// the rest surface there; the field still pulls in whatever it took.
    fn stamp(&self, mark: &DamageMark) -> Option<RockStamp> {
        let direction = mark.at.try_normalize()?;
        let surface = outer_surface(&self.surface, &self.pristine, direction);
        // How far the sphere's centre sits under the rest surface; negative
        // when it stands off it, as a blast's does.
        let below = surface - mark.at.length();
        if below.abs() >= mark.radius {
            return None;
        }
        Some(RockStamp {
            anchor: direction * surface,
            axis: -direction,
            radius: (mark.radius * mark.radius - below * below).sqrt(),
            depth: mark.radius + below,
        })
    }

    /// Recompute the live surface: rest, plus the crater of every mark,
    /// pulled in wherever the carve `field` (unit space) has lost material
    /// the craters do not show. `None` before the carve has run, as for a
    /// frozen rock marked before its field was seeded.
    ///
    /// A crater's bowl is shallower than its mark's sphere everywhere, so
    /// with the field present the bowl only shades and rims the crater and
    /// the field sets its floor.
    pub fn rebuild(&mut self, marks: &DamageMarks, field: Option<&SignedField>) {
        self.live.copy_from_slice(&self.rest);
        self.exposure.fill(0.0);
        self.scorch.fill(0.0);
        self.displacement.fill(Vec3::ZERO);
        self.bowl.fill(0.0);

        let mut reached = Vec::new();
        let mut touched = Vec::new();
        let stamps: Vec<RockStamp> = marks.0.iter().filter_map(|mark| self.stamp(mark)).collect();
        for stamp in &stamps {
            reached.clear();
            self.grid
                .query(stamp.anchor, stamp.radius * SUPPORT, &mut reached);
            for &v in &reached {
                let i = v as usize;
                let x = self.rest[i].distance(stamp.anchor) / stamp.radius;
                if x >= SUPPORT {
                    continue;
                }
                let bowl = if x < 1.0 {
                    stamp.depth * (1.0 - x * x)
                } else {
                    0.0
                };
                let rim = RIM_HEIGHT * stamp.depth * (-((x - RIM_AT) / RIM_WIDTH).powi(2)).exp();
                // A bowl replaces whatever reached this vertex before it
                // unless a deeper bowl already did; a rim lifts only a vertex
                // no bowl reaches.
                if bowl > 0.0 {
                    if bowl > self.bowl[i] {
                        self.bowl[i] = bowl;
                        self.displacement[i] = stamp.axis * (bowl - rim);
                    }
                } else if self.bowl[i] == 0.0 {
                    self.displacement[i] -= stamp.axis * rim;
                }
                self.exposure[i] = self.exposure[i].max(smoothstep(1.0, 0.55, x));
                self.scorch[i] = self.scorch[i].max((-((x - 1.15) / 0.22).powi(2)).exp());
                touched.push(i);
            }
        }
        for &v in &touched {
            let limit = (1.0 - FLOOR) * self.rest[v].length();
            let push = self.displacement[v];
            let push = if push.length() > limit {
                push * (limit / push.length())
            } else {
                push
            };
            self.live[v] = self.rest[v] + push;
        }

        if let Some(field) = field {
            self.clamp_to(field);
        }
        self.stale = true;
    }

    /// Pull every vertex the field has carved out from under in to the
    /// field's surface, along its own direction from the centre.
    ///
    /// Carved means the field reads emptier there than it did pristine, which
    /// leaves a rim the bowls raise past the pristine surface alone.
    fn clamp_to(&mut self, field: &SignedField) {
        let cell = field.cell_size();
        let step = 0.5 * cell;
        for v in 0..self.live.len() {
            let point = self.live[v];
            let carved = field.value_at(point) - self.pristine.value_at(point);
            if carved <= 0.25 * cell {
                continue;
            }
            let Some(direction) = point.try_normalize() else {
                continue;
            };
            let floor = FLOOR * self.rest[v].length();
            let mut outside = point.length();
            let mut inside = None;
            let mut radius = outside - step;
            while radius > floor {
                if field.value_at(direction * radius) <= 0.0 {
                    inside = Some(radius);
                    break;
                }
                outside = radius;
                radius -= step;
            }
            let mut inside = inside.unwrap_or(floor);
            for _ in 0..5 {
                let middle = 0.5 * (inside + outside);
                if field.value_at(direction * middle) <= 0.0 {
                    inside = middle;
                } else {
                    outside = middle;
                }
            }
            let depth = point.length() - inside;
            self.live[v] = direction * inside;
            self.exposure[v] = self.exposure[v].max(smoothstep(0.2, 0.6, depth / self.edge));
        }
    }

    /// The complete flat-shaded mesh of the live surface.
    pub fn mesh(&mut self) -> Mesh {
        let count = self.faces.len() * 3;
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; count]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32; 3]; count]);
        if self.base_color.is_some() {
            mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; count]);
        }
        self.write_mesh(&mut mesh);
        mesh
    }

    /// Write the live surface into `mesh`, which must be one [`Self::mesh`]
    /// built.
    ///
    /// # Panics
    ///
    /// When `mesh` lost the attributes [`Self::mesh`] gave it.
    pub fn write_mesh(&mut self, mesh: &mut Mesh) {
        self.stale = false;
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("rock mesh lost its Float32x3 positions");
        };
        for (face, corners) in self.faces.iter().enumerate() {
            for (k, v) in corners.iter().enumerate() {
                positions[face * 3 + k] = self.live[*v as usize].to_array();
            }
        }
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("rock mesh lost its Float32x3 normals");
        };
        for face in 0..self.faces.len() {
            let normal = self.face_normal(face).to_array();
            normals[face * 3..face * 3 + 3].fill(normal);
        }
        if self.base_color.is_none() {
            return;
        }
        let colors: Vec<[f32; 4]> = (0..self.faces.len())
            .map(|face| self.face_color(face).extend(1.0).to_array())
            .collect();
        let Some(VertexAttributeValues::Float32x4(attribute)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("rock mesh lost its Float32x4 colours");
        };
        for (face, color) in colors.into_iter().enumerate() {
            attribute[face * 3..face * 3 + 3].fill(color);
        }
    }

    /// First front-facing live triangle along the ray: face, distance and
    /// the two barycentric weights of its second and third corners.
    fn raycast(&self, origin: Vec3, course: Vec3) -> Option<(usize, f32, f32, f32)> {
        let mut best: Option<(usize, f32, f32, f32)> = None;
        for (face, &[a, b, c]) in self.faces.iter().enumerate() {
            let p0 = self.live[a as usize];
            let e1 = self.live[b as usize] - p0;
            let e2 = self.live[c as usize] - p0;
            let p = course.cross(e2);
            let det = e1.dot(p);
            // Counter-clockwise faces seen from outside give a positive
            // determinant; this also skips back faces.
            if det <= 1e-12 {
                continue;
            }
            let inv = 1.0 / det;
            let s = origin - p0;
            let u = s.dot(p) * inv;
            if !(0.0..=1.0).contains(&u) {
                continue;
            }
            let q = s.cross(e1);
            let v = course.dot(q) * inv;
            if v < 0.0 || u + v > 1.0 {
                continue;
            }
            let t = e2.dot(q) * inv;
            if t > 0.0 && best.is_none_or(|(_, nearest, ..)| t < nearest) {
                best = Some((face, t, u, v));
            }
        }
        best
    }

    /// Area-weighted outward normal of the faces around one face's corners.
    /// Smoother than one facet, so a hit on a facet edge digs straight.
    fn patch_normal(&self, face: usize) -> Vec3 {
        let mut sum = Vec3::ZERO;
        for &v in &self.faces[face] {
            for &around in &self.vertex_faces[v as usize] {
                let [a, b, c] = self.faces[around as usize].map(|i| self.live[i as usize]);
                sum += (b - a).cross(c - a);
            }
        }
        sum.normalize_or(self.face_normal(face))
    }

    fn face_normal(&self, face: usize) -> Vec3 {
        let [a, b, c] = self.faces[face].map(|i| self.live[i as usize]);
        // A face squeezed to nothing by the floor clamp keeps its rest normal.
        (b - a).cross(c - a).normalize_or({
            let [a, b, c] = self.faces[face].map(|i| self.rest[i as usize]);
            (b - a).cross(c - a).normalize_or(Vec3::Y)
        })
    }

    fn face_color(&self, face: usize) -> Vec3 {
        let base = self
            .base_color
            .as_ref()
            .map_or(Vec3::ONE, |colors| colors[face]);
        let [a, b, c] = self.faces[face].map(|i| i as usize);
        let exposed = (self.exposure[a] + self.exposure[b] + self.exposure[c]) / 3.0;
        let scorch = (self.scorch[a] + self.scorch[b] + self.scorch[c]) / 3.0;
        let fresh = smoothstep(0.3, 0.7, exposed);
        let color = base.lerp(self.fresh * self.jitter[face], fresh);
        color * (1.0 - 0.55 * scorch * (1.0 - fresh))
    }
}

/// Give a severed piece's mesh the flat paint of the rock it came off:
/// one colour per face, its vertices split so faces do not blend.
///
/// The piece is in its own space, so its paint is read at its own positions:
/// the same palette and grain as the rock, not the same patch of it.
pub fn paint_chunk_mesh(mesh: &Mesh, seed: u32, kind: &AsteroidKindId) -> Mesh {
    paint_rock_mesh(mesh, seed, kind, None)
}

/// Paint the landed mesh in place of the radial body. Read exposure from the
/// pristine field so the same triangles have the same paint after loading.
pub(super) fn paint_carved_mesh(
    mesh: &Mesh,
    seed: u32,
    kind: &AsteroidKindId,
    pristine: &SignedField,
) -> Mesh {
    paint_rock_mesh(mesh, seed, kind, Some(pristine))
}

fn paint_rock_mesh(
    mesh: &Mesh,
    seed: u32,
    kind: &AsteroidKindId,
    pristine: Option<&SignedField>,
) -> Mesh {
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
        let base = paint.face(centre / ROCK_BASE, 0.0);
        let color = pristine.map_or(base, |field| {
            let depth = -field.value_at(centre) / field.cell_size();
            // Surface nets sit slightly inside the grid even before a cut.
            let fresh = smoothstep(0.75, 1.5, depth);
            let scorch = smoothstep(0.4, 0.8, depth) * (1.0 - fresh);
            base.lerp(linear(style.fresh), fresh) * (1.0 - 0.45 * scorch)
        });
        let color = color.extend(1.0).to_array();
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

/// Spatial buckets over the rest positions, which never move.
struct Grid {
    min: Vec3,
    cell: f32,
    dims: UVec3,
    start: Vec<u32>,
    items: Vec<u32>,
}

impl Grid {
    fn new(points: &[Vec3], cell: f32) -> Self {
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
    fn query(&self, centre: Vec3, radius: f32, out: &mut Vec<u32>) {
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

/// Unit directions and counter-clockwise faces of a subdivided icosahedron.
fn icosphere(subdivisions: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let mut points: Vec<Vec3> = [
        (-1.0, t, 0.0),
        (1.0, t, 0.0),
        (-1.0, -t, 0.0),
        (1.0, -t, 0.0),
        (0.0, -1.0, t),
        (0.0, 1.0, t),
        (0.0, -1.0, -t),
        (0.0, 1.0, -t),
        (t, 0.0, -1.0),
        (t, 0.0, 1.0),
        (-t, 0.0, -1.0),
        (-t, 0.0, 1.0),
    ]
    .into_iter()
    .map(|(x, y, z)| Vec3::new(x, y, z).normalize())
    .collect();
    let mut faces: Vec<[u32; 3]> = vec![
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    for _ in 0..subdivisions {
        // Lookups only, never iterated, so the index order is fixed by the
        // face order alone.
        let mut midpoints: HashMap<(u32, u32), u32> = HashMap::new();
        let mut split = |a: u32, b: u32, points: &mut Vec<Vec3>| -> u32 {
            *midpoints.entry((a.min(b), a.max(b))).or_insert_with(|| {
                points.push((points[a as usize] + points[b as usize]).normalize());
                points.len() as u32 - 1
            })
        };
        let mut next = Vec::with_capacity(faces.len() * 4);
        for [a, b, c] in faces {
            let ab = split(a, b, &mut points);
            let bc = split(b, c, &mut points);
            let ca = split(c, a, &mut points);
            next.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
        }
        faces = next;
    }
    (points, faces)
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

fn hash_signed(seed: u32, index: u32) -> f32 {
    let mut stream = SeedStream::new(seed ^ index.wrapping_mul(0x9e37_79b9));
    stream.signed()
}

fn linear(hex: u32) -> Vec3 {
    let srgb = Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    srgb.to_linear().to_vec3()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parity rule: a drawn crater never shows rock the carve kept.
    /// Before the field is seeded every bowl stays inside the marks'
    /// spheres; once it is, the bowls stay out of the solid. Two marks that
    /// overlap, as two bursts a few metres apart leave them, carve one union
    /// of spheres and must draw inside it too.
    #[test]
    fn marks_draw_their_craters_inside_the_hole_they_carve() {
        let kind = AsteroidKindId::from(KIND_ROCK);
        let (seed, scale) = (20_261_215, 2.0);
        let pristine = super::super::asteroid_carve::pristine_field(seed, scale);
        let mark = |direction: Vec3, radius: f32| {
            let direction = direction.normalize();
            DamageMark {
                at: direction * (field_crossing(&pristine, direction) - 0.1),
                radius,
            }
        };
        let one = vec![mark(Vec3::Z, 0.8)];
        let two = vec![mark(Vec3::Z, 0.8), mark(Vec3::new(0.15, 0.0, 1.0), 0.65)];
        for marks in [one, two] {
            let count = marks.len();
            let marks = DamageMarks(marks);
            let mut body = AsteroidBody::new(seed, &kind, scale, true, pristine.clone());
            let mut solid = pristine.clone();
            for mark in &marks.0 {
                solid.subtract_sphere(mark.at, mark.radius);
            }
            let cell = solid.cell_size();

            body.rebuild(&marks, None);
            let sunk: Vec<Vec3> = (0..body.rest.len())
                .filter(|&v| body.live[v].length() < body.rest[v].length() - 1e-4)
                .map(|v| body.live[v])
                .collect();
            assert!(!sunk.is_empty(), "{count} mark(s) draw a crater");
            for point in &sunk {
                assert!(
                    marks
                        .0
                        .iter()
                        .any(|mark| point.distance(mark.at) <= mark.radius + 1e-3),
                    "{count} mark(s): {point} sinks outside every mark's sphere"
                );
            }

            body.rebuild(&marks, Some(&solid));
            let floor = body
                .live
                .iter()
                .map(|point| point.length())
                .zip(body.rest.iter().map(|point| point.length()))
                .map(|(live, rest)| rest - live)
                .fold(0.0, f32::max);
            assert!(
                floor > 0.5 * marks.0[0].radius,
                "{count} mark(s): the crater is {floor} deep for a {} sphere",
                marks.0[0].radius
            );
            for (v, point) in body.live.iter().enumerate() {
                if point.length() < body.rest[v].length() - 1e-4 {
                    assert!(
                        solid.value_at(*point) > -cell,
                        "{count} mark(s): {point} is drawn inside rock the field kept"
                    );
                }
            }
        }
    }
}
