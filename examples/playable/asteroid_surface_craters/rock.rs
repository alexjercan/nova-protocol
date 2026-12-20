//! The candidate rock: silhouette, flat palette colour and impact stamps.
//!
//! Pure data: no ECS, no assets, no clock. One [`Recipe`] plus one ordered
//! stamp list gives the same bits on every run. That is the whole save
//! contract: a save stores the recipe and the stamps, never the mesh.
//!
//! # Surface
//!
//! The body is an icosphere pushed out along each vertex direction, so every
//! triangle stays well formed and every vertex has a fixed identity. Facet
//! size is a world constant ([`FACET`]), like the hull cell, so a 30 m rock and
//! a 140 m rock read at the same grain instead of the big one looking smooth.
//!
//! Colour is one flat value per face from a small per-type palette. Nothing is
//! sampled from an image, so nothing repeats: every field that picks a colour
//! is seeded noise over the body's own rest surface. The fields are broad on
//! purpose. The ships' hull is one calm colour and the light does the facet
//! work; per-face colour noise on top of that reads as confetti, not rock.
//!
//! # Damage
//!
//! A hit becomes a [`Stamp`]: a bowl with a raised rim, anchored on the REST
//! surface, pushed along a fixed axis. The live surface is always
//! `rest + sum(stamps)`, recomputed from the stamp list, so merging two stamps
//! or reloading a save cannot drift from what the player saw. Repeated hits on
//! one spot merge into one growing crater, which also bounds the list.

use std::{collections::HashMap, f32::consts::PI};

use bevy::{
    asset::RenderAssetUsages,
    mesh::{PrimitiveTopology, VertexAttributeValues},
    prelude::*,
};
use noise::{NoiseFn, Perlin};
use nova_protocol::prelude::{unit_sphere_point, SeedStream};

/// Target facet edge, engine units (8.5 m), near the hull's own triangle
/// size. Sets the icosphere subdivision.
pub const FACET: f32 = 0.85;

/// Most stamps one rock keeps. Past this the smallest folds into its nearest
/// neighbour, so sustained fire costs a bounded save and a bounded rebuild.
pub const MAX_STAMPS: usize = 64;

/// A new stamp merges into an older one closer than this many facet edges,
/// so a held PDC burst digs one crater instead of a field of pinholes.
const MERGE_EDGES: f32 = 2.5;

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

/// How much a crater axis leans from the surface normal toward the incoming
/// shot. Zero digs straight down; one follows the shot and folds the shell on
/// a grazing hit.
const COURSE_LEAN: f32 = 0.4;

/// Save format tag. Bump when the stamp layout or the generator changes,
/// because the stamps are only meaningful against the rest surface that
/// produced them.
const MAGIC: [u8; 4] = *b"NAS1";
const HEADER_BYTES: usize = 15;
const STAMP_BYTES: usize = 32;

/// The four surface types the example draws. Each maps to a shipped asteroid
/// kind ID so a port to the game keeps the existing content.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RockType {
    Rock,
    Metal,
    Ice,
    Carbon,
}

impl RockType {
    pub const ALL: [Self; 4] = [Self::Rock, Self::Metal, Self::Ice, Self::Carbon];

    pub fn label(self) -> &'static str {
        match self {
            Self::Rock => "ROCK",
            Self::Metal => "NICKEL-IRON",
            Self::Ice => "ICE",
            Self::Carbon => "CARBON",
        }
    }

    /// Position in [`Self::ALL`], for per-type asset arrays.
    pub fn index(self) -> usize {
        self.code() as usize
    }

    fn code(self) -> u8 {
        match self {
            Self::Rock => 0,
            Self::Metal => 1,
            Self::Ice => 2,
            Self::Carbon => 3,
        }
    }

    fn from_code(code: u8) -> Result<Self, String> {
        Self::ALL
            .into_iter()
            .find(|rock| rock.code() == code)
            .ok_or_else(|| format!("unknown rock type code {code}"))
    }

    fn style(self) -> &'static Style {
        match self {
            Self::Rock => &ROCK_STYLE,
            Self::Metal => &METAL_STYLE,
            Self::Ice => &ICE_STYLE,
            Self::Carbon => &CARBON_STYLE,
        }
    }

    /// The one shared surface material for every rock of this type. All
    /// per-rock variation is in vertex colour, so a field of N rocks draws
    /// with four materials and no textures.
    pub fn material(self) -> StandardMaterial {
        let style = self.style();
        StandardMaterial {
            base_color: Color::WHITE,
            perceptual_roughness: style.roughness,
            metallic: style.metallic,
            reflectance: style.reflectance,
            ..default()
        }
    }

    /// The material for chips knocked off this type: the fresh interior
    /// colour, so debris matches the crater it came out of.
    pub fn chip_material(self) -> StandardMaterial {
        let style = self.style();
        StandardMaterial {
            base_color: Color::LinearRgba(LinearRgba::from_vec3(linear(style.fresh))),
            perceptual_roughness: style.roughness,
            metallic: style.metallic,
            ..default()
        }
    }
}

/// Everything that makes one type look and break like itself.
struct Style {
    /// Shortest ellipsoid semi-axis against the longest.
    min_axis: f32,
    /// Chance of a second lobe (a contact binary).
    lobe_chance: f32,
    /// Broad lumps and sharp ridges, as fractions of the radius.
    lump: f32,
    ridge: f32,
    /// Inclusive range of flat cleavage faces.
    planes: (u32, u32),
    /// Inclusive range of pre-existing craters, and their relative depth.
    craters: (u32, u32),
    crater_depth: f32,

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
    /// Old crater floors, ejecta rims and freshly exposed interior.
    dust: u32,
    rim: u32,
    fresh: u32,

    /// Crater volume per point of damage (engine units cubed), and bowl depth
    /// over bowl radius. Ice is soft and deep; metal is hard and shallow.
    volume_per_damage: f32,
    depth_ratio: f32,

    roughness: f32,
    metallic: f32,
    reflectance: f32,
}

const ROCK_STYLE: Style = Style {
    min_axis: 0.55,
    lobe_chance: 0.3,
    lump: 0.15,
    ridge: 0.06,
    planes: (2, 5),
    craters: (6, 11),
    crater_depth: 0.12,
    tones: [0x5e4e40, 0x685646, 0x735f4d, 0x7e6953],
    accent: 0x7a5238,
    accent_amount: 0.5,
    vein: 0xa89679,
    vein_amount: 0.45,
    strata: 0.25,
    dust: 0x483d33,
    rim: 0xb09a7d,
    fresh: 0xd5a676,
    volume_per_damage: 0.008,
    depth_ratio: 0.38,
    roughness: 0.92,
    metallic: 0.0,
    reflectance: 0.35,
};

const METAL_STYLE: Style = Style {
    min_axis: 0.6,
    lobe_chance: 0.15,
    lump: 0.09,
    ridge: 0.07,
    planes: (3, 6),
    craters: (3, 6),
    crater_depth: 0.09,
    tones: [0x45474a, 0x4c4e51, 0x545658, 0x5c5d5d],
    accent: 0x6e4630,
    accent_amount: 0.55,
    vein: 0xc4ccd4,
    vein_amount: 0.85,
    strata: 0.15,
    dust: 0x303336,
    rim: 0x80858b,
    fresh: 0xd8e0e8,
    volume_per_damage: 0.004,
    depth_ratio: 0.3,
    roughness: 0.62,
    metallic: 0.35,
    reflectance: 0.5,
};

const ICE_STYLE: Style = Style {
    min_axis: 0.5,
    lobe_chance: 0.35,
    lump: 0.17,
    ridge: 0.03,
    planes: (1, 3),
    craters: (2, 5),
    crater_depth: 0.08,
    tones: [0x7b9db1, 0x88aabd, 0x95b6c8, 0xa3c2d2],
    accent: 0x6f7f88,
    accent_amount: 0.45,
    vein: 0x2f6a91,
    vein_amount: 0.8,
    strata: 0.35,
    dust: 0x7593a5,
    rim: 0xeaf5fa,
    fresh: 0x7fe3ff,
    volume_per_damage: 0.014,
    depth_ratio: 0.45,
    roughness: 0.45,
    metallic: 0.0,
    reflectance: 0.5,
};

const CARBON_STYLE: Style = Style {
    min_axis: 0.6,
    lobe_chance: 0.4,
    lump: 0.15,
    ridge: 0.03,
    planes: (0, 2),
    craters: (10, 17),
    crater_depth: 0.1,
    tones: [0x1b1a19, 0x201e1c, 0x252320, 0x2a2724],
    accent: 0x3b3026,
    accent_amount: 0.45,
    vein: 0x4a4540,
    vein_amount: 0.3,
    strata: 0.15,
    dust: 0x141312,
    rim: 0x4a443d,
    fresh: 0x7a5d44,
    volume_per_damage: 0.011,
    depth_ratio: 0.4,
    roughness: 0.97,
    metallic: 0.0,
    reflectance: 0.3,
};

/// What a rock IS. A save stores this plus the stamps.
///
/// `seed` must come from a stable identity (the game's generated body ID:
/// sector, stem, index), never from position. Position moves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    pub seed: u32,
    pub rock: RockType,
    /// Nominal radius, engine units. Lobes and noise reach past it.
    pub radius: f32,
}

/// One impact, in the body's own frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stamp {
    /// Where the bowl is centred, ON THE REST SURFACE. A hit on a crater
    /// floor maps back through the hit triangle's barycentrics, so a second
    /// hit in the same bowl finds the same vertices the first one moved.
    pub anchor: Vec3,
    /// Unit direction the bowl pushes vertices (inward).
    pub axis: Vec3,
    /// Bowl radius and depth, engine units.
    pub radius: f32,
    pub depth: f32,
}

impl Stamp {
    /// Paraboloid bowl volume.
    fn volume(&self) -> f32 {
        0.5 * PI * self.radius * self.radius * self.depth
    }

    fn with_volume(anchor: Vec3, axis: Vec3, volume: f32, ratio: f32) -> Self {
        let radius = (2.0 * volume / (PI * ratio)).cbrt();
        Self {
            anchor,
            axis,
            radius,
            depth: ratio * radius,
        }
    }

    /// One crater holding both volumes, centred by volume.
    fn merged(self, other: Self) -> Self {
        let (a, b) = (self.volume(), other.volume());
        let total = a + b;
        Self::with_volume(
            (self.anchor * a + other.anchor * b) / total,
            (self.axis * a + other.axis * b).normalize(),
            total,
            self.depth / self.radius,
        )
    }
}

/// Where a ray met the live surface, body frame.
#[derive(Clone, Copy, Debug)]
pub struct Contact {
    pub point: Vec3,
    /// Outward surface normal around the contact.
    pub normal: Vec3,
}

/// One rock: rest surface, live surface and the stamps between them.
pub struct Body {
    recipe: Recipe,
    rest: Vec<Vec3>,
    faces: Vec<[u32; 3]>,
    vertex_faces: Vec<Vec<u32>>,
    grid: Grid,
    /// Static colour per face before damage, linear RGB.
    base_color: Vec<Vec3>,
    /// Per-face brightness jitter, also applied to the exposed colour.
    jitter: Vec<f32>,
    fresh: Vec3,
    edge: f32,

    stamps: Vec<Stamp>,
    live: Vec<Vec3>,
    exposure: Vec<f32>,
    scorch: Vec<f32>,
    /// Vertices the current stamps move. Only these are reset on rebuild.
    touched: Vec<u32>,
    /// Faces whose drawn data changed since the last mesh write.
    dirty_faces: Vec<u32>,
    stale: bool,

    displacement: Vec<Vec3>,
    vertex_mark: Vec<u32>,
    face_mark: Vec<u32>,
    generation: u32,
}

impl Body {
    pub fn new(recipe: Recipe) -> Self {
        assert!(
            recipe.radius.is_finite() && recipe.radius > 0.0,
            "rock radius {} is not a positive length",
            recipe.radius
        );
        let style = recipe.rock.style();
        let subdivisions = ((1.05 * recipe.radius / FACET).log2().round() as u32).clamp(2, 5);
        let (directions, faces) = icosphere(subdivisions);

        let shape = Shape::new(recipe, style);
        let paint = Paint::new(recipe.seed, style);
        let mut rest = Vec::with_capacity(directions.len());
        let mut marks = Vec::with_capacity(directions.len());
        for &direction in &directions {
            let (radius, crater) = shape.radius(direction);
            let point = direction * radius * recipe.radius;
            rest.push(point);
            marks.push(crater);
        }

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

        // Positive in hollows, negative on crests, in facet edges. Baked from
        // the rest shape; a damage bowl gets its shading from the light.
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

        let mut base_color = Vec::with_capacity(faces.len());
        let mut jitter = Vec::with_capacity(faces.len());
        for (face, &[a, b, c]) in faces.iter().enumerate() {
            let [a, b, c] = [a, b, c].map(|v| v as usize);
            let centre = (rest[a] + rest[b] + rest[c]) / 3.0;
            let crater = CraterMark::mean([marks[a], marks[b], marks[c]]);
            let hollow = (cavity[a] + cavity[b] + cavity[c]) / 3.0;
            let shade = 1.0 + 0.025 * hash_signed(recipe.seed, face as u32);
            jitter.push(shade);
            base_color.push(paint.face(centre / recipe.radius, crater, hollow) * shade);
        }

        let grid = Grid::new(&rest, (edge * 2.5).max(recipe.radius / 10.0));
        Self {
            recipe,
            live: rest.clone(),
            exposure: vec![0.0; vertex_count],
            scorch: vec![0.0; vertex_count],
            displacement: vec![Vec3::ZERO; vertex_count],
            vertex_mark: vec![0; vertex_count],
            face_mark: vec![0; faces.len()],
            rest,
            faces,
            vertex_faces,
            grid,
            base_color,
            jitter,
            fresh: linear(style.fresh),
            edge,
            stamps: Vec::new(),
            touched: Vec::new(),
            dirty_faces: Vec::new(),
            stale: false,
            generation: 0,
        }
    }

    pub fn recipe(&self) -> Recipe {
        self.recipe
    }

    pub fn stamps(&self) -> &[Stamp] {
        &self.stamps
    }

    pub fn triangles(&self) -> usize {
        self.faces.len()
    }

    /// Mean facet edge, engine units.
    pub fn edge(&self) -> f32 {
        self.edge
    }

    /// Furthest rest vertex from the centre, engine units.
    pub fn reach(&self) -> f32 {
        self.rest.iter().map(|p| p.length()).fold(0.0, f32::max)
    }

    /// The rest surface, for the convex hull. Craters only move vertices
    /// inward or a rim's height outward, so the pristine hull stays a fair
    /// collider until the design decides when a crater must change it.
    pub fn hull_points(&self) -> Vec<Vec3> {
        self.rest.clone()
    }

    /// The complete flat-shaded mesh of the live surface.
    pub fn mesh(&mut self) -> Mesh {
        self.rebuild();
        let count = self.faces.len() * 3;
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, vec![[0.0f32; 3]; count]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0f32; 3]; count]);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, vec![[0.0f32; 4]; count]);
        self.dirty_faces = (0..self.faces.len() as u32).collect();
        self.write_mesh(&mut mesh);
        mesh
    }

    /// The first live surface along a ray from `origin` (body frame), or
    /// `None` when the ray misses it.
    #[cfg_attr(
        not(feature = "debug"),
        expect(dead_code, reason = "only the debug autopilot places charges by ray")
    )]
    pub fn contact(&self, origin: Vec3, course: Vec3) -> Option<Contact> {
        let course = course.normalize();
        let (face, t, ..) = self.raycast(origin, course)?;
        Some(Contact {
            point: origin + course * t,
            normal: self.patch_normal(face),
        })
    }

    /// Cast `course` from `origin` (body frame) and turn the first live
    /// surface it meets into a stamp of `damage`. `None` when the ray misses
    /// the drawn surface: the shot met the convex hull over a hollow.
    pub fn impact(&mut self, origin: Vec3, course: Vec3, damage: f32) -> Option<Contact> {
        assert!(
            damage.is_finite() && damage > 0.0,
            "impact damage {damage} is not a positive amount"
        );
        let course = course.normalize();
        let (face, t, u, v) = self.raycast(origin, course)?;
        let [a, b, c] = self.faces[face].map(|i| i as usize);
        let anchor = self.rest[a] * (1.0 - u - v) + self.rest[b] * u + self.rest[c] * v;
        let normal = self.patch_normal(face);
        let axis = (-normal * (1.0 - COURSE_LEAN) + course * COURSE_LEAN).normalize();
        let style = self.recipe.rock.style();
        self.add_stamp(Stamp::with_volume(
            anchor,
            axis,
            damage * style.volume_per_damage,
            style.depth_ratio,
        ));
        Some(Contact {
            point: origin + course * t,
            normal,
        })
    }

    /// Drop every stamp. The next rebuild restores the rest surface.
    pub fn clear(&mut self) {
        self.stamps.clear();
        self.stale = true;
    }

    /// Whether stamps changed since the last [`Self::rebuild`].
    pub fn is_stale(&self) -> bool {
        self.stale
    }

    /// Whether a rebuild left faces the mesh has not received yet.
    pub fn has_dirty_faces(&self) -> bool {
        !self.dirty_faces.is_empty()
    }

    /// Recompute the live surface from rest plus every stamp. Cost scales
    /// with the vertices the stamps reach, not with the rock.
    pub fn rebuild(&mut self) {
        if !self.stale {
            return;
        }
        self.stale = false;
        self.generation += 1;
        let generation = self.generation;

        let previous = std::mem::take(&mut self.touched);
        for &v in &previous {
            let v = v as usize;
            self.live[v] = self.rest[v];
            self.exposure[v] = 0.0;
            self.scorch[v] = 0.0;
            self.displacement[v] = Vec3::ZERO;
        }

        let mut reached = Vec::new();
        let mut touched = Vec::new();
        for stamp in &self.stamps {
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
                self.displacement[i] += stamp.axis * (bowl - rim);
                self.exposure[i] = self.exposure[i].max(smoothstep(1.0, 0.55, x));
                self.scorch[i] = self.scorch[i].max((-((x - 1.15) / 0.22).powi(2)).exp());
                if self.vertex_mark[i] != generation {
                    self.vertex_mark[i] = generation;
                    touched.push(v);
                }
            }
        }
        for &v in &touched {
            let v = v as usize;
            let limit = (1.0 - FLOOR) * self.rest[v].length();
            let push = self.displacement[v];
            let push = if push.length() > limit {
                push * (limit / push.length())
            } else {
                push
            };
            self.live[v] = self.rest[v] + push;
        }

        for &v in previous.iter().chain(&touched) {
            for &face in &self.vertex_faces[v as usize] {
                if self.face_mark[face as usize] != generation {
                    self.face_mark[face as usize] = generation;
                    self.dirty_faces.push(face);
                }
            }
        }
        self.touched = touched;
    }

    /// Write the faces that changed into `mesh`, which must be the one
    /// [`Self::mesh`] built. Returns how many faces were written.
    pub fn write_mesh(&mut self, mesh: &mut Mesh) -> usize {
        let faces = std::mem::take(&mut self.dirty_faces);
        let Some(VertexAttributeValues::Float32x3(positions)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_POSITION)
        else {
            panic!("rock mesh lost its Float32x3 positions");
        };
        for &face in &faces {
            for (k, v) in self.faces[face as usize].iter().enumerate() {
                positions[face as usize * 3 + k] = self.live[*v as usize].to_array();
            }
        }
        let Some(VertexAttributeValues::Float32x3(normals)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_NORMAL)
        else {
            panic!("rock mesh lost its Float32x3 normals");
        };
        for &face in &faces {
            let normal = self.face_normal(face as usize).to_array();
            for k in 0..3 {
                normals[face as usize * 3 + k] = normal;
            }
        }
        let Some(VertexAttributeValues::Float32x4(colors)) =
            mesh.attribute_mut(Mesh::ATTRIBUTE_COLOR)
        else {
            panic!("rock mesh lost its Float32x4 colours");
        };
        for &face in &faces {
            let color = self.face_color(face as usize).extend(1.0).to_array();
            for k in 0..3 {
                colors[face as usize * 3 + k] = color;
            }
        }
        faces.len()
    }

    /// The save: recipe plus ordered stamps, little-endian.
    pub fn encode(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(HEADER_BYTES + STAMP_BYTES * self.stamps.len());
        bytes.extend(MAGIC);
        bytes.extend(self.recipe.seed.to_le_bytes());
        bytes.push(self.recipe.rock.code());
        bytes.extend(self.recipe.radius.to_le_bytes());
        bytes.extend((self.stamps.len() as u16).to_le_bytes());
        for stamp in &self.stamps {
            for value in [
                stamp.anchor.x,
                stamp.anchor.y,
                stamp.anchor.z,
                stamp.axis.x,
                stamp.axis.y,
                stamp.axis.z,
                stamp.radius,
                stamp.depth,
            ] {
                bytes.extend(value.to_le_bytes());
            }
        }
        bytes
    }

    /// Rebuild a rock from [`Self::encode`] output.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < HEADER_BYTES || bytes[..4] != MAGIC {
            return Err("not a rock save".to_string());
        }
        let word = |at: usize| [bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]];
        let recipe = Recipe {
            seed: u32::from_le_bytes(word(4)),
            rock: RockType::from_code(bytes[8])?,
            radius: f32::from_le_bytes(word(9)),
        };
        let count = u16::from_le_bytes([bytes[13], bytes[14]]) as usize;
        if count > MAX_STAMPS || bytes.len() != HEADER_BYTES + count * STAMP_BYTES {
            return Err(format!("{count} stamps in {} bytes", bytes.len()));
        }
        let mut body = Self::new(recipe);
        for stamp in bytes[HEADER_BYTES..].as_chunks::<STAMP_BYTES>().0 {
            let f = |k: usize| {
                let at = k * 4;
                f32::from_le_bytes([stamp[at], stamp[at + 1], stamp[at + 2], stamp[at + 3]])
            };
            let stamp = Stamp {
                anchor: Vec3::new(f(0), f(1), f(2)),
                axis: Vec3::new(f(3), f(4), f(5)),
                radius: f(6),
                depth: f(7),
            };
            if !stamp.anchor.is_finite()
                || !stamp.axis.is_normalized()
                || !(stamp.radius > 0.0
                    && stamp.depth >= 0.0
                    && stamp.radius.is_finite()
                    && stamp.depth.is_finite())
            {
                return Err(format!("invalid stamp {stamp:?}"));
            }
            body.stamps.push(stamp);
        }
        body.stale = true;
        body.rebuild();
        Ok(body)
    }

    /// FNV-1a over every drawn attribute of `mesh`: what the GPU receives.
    pub fn mesh_digest(mesh: &Mesh) -> u64 {
        let mut words: Vec<u32> = Vec::new();
        for attribute in [
            Mesh::ATTRIBUTE_POSITION,
            Mesh::ATTRIBUTE_NORMAL,
            Mesh::ATTRIBUTE_COLOR,
        ] {
            match mesh.attribute(attribute) {
                Some(VertexAttributeValues::Float32x3(values)) => {
                    words.extend(values.iter().flatten().map(|v| v.to_bits()));
                }
                Some(VertexAttributeValues::Float32x4(values)) => {
                    words.extend(values.iter().flatten().map(|v| v.to_bits()));
                }
                _ => panic!("rock mesh lost {attribute:?}"),
            }
        }
        fnv(words.into_iter())
    }

    /// FNV-1a over the live surface and its exposure. Same build, same
    /// stamps, same digest; not a cross-platform format.
    pub fn digest(&self) -> u64 {
        let words = self
            .live
            .iter()
            .flat_map(|p| p.to_array())
            .chain(self.exposure.iter().copied())
            .chain(self.scorch.iter().copied());
        fnv(words.map(f32::to_bits))
    }

    fn add_stamp(&mut self, stamp: Stamp) {
        self.stale = true;
        let reach = MERGE_EDGES * self.edge;
        let nearest = self
            .stamps
            .iter()
            .enumerate()
            .filter(|(_, old)| old.axis.dot(stamp.axis) > 0.5)
            .map(|(i, old)| (i, old.anchor.distance(stamp.anchor), old.radius))
            .filter(|&(_, distance, radius)| distance < (0.6 * radius).max(reach))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((i, ..)) = nearest {
            self.stamps[i] = self.stamps[i].merged(stamp);
            return;
        }
        self.stamps.push(stamp);
        if self.stamps.len() > MAX_STAMPS {
            let smallest = (0..self.stamps.len())
                .min_by(|&a, &b| self.stamps[a].volume().total_cmp(&self.stamps[b].volume()))
                .expect("over the cap, so not empty");
            let folded = self.stamps.remove(smallest);
            let host = (0..self.stamps.len())
                .min_by(|&a, &b| {
                    let da = self.stamps[a].anchor.distance(folded.anchor);
                    let db = self.stamps[b].anchor.distance(folded.anchor);
                    da.total_cmp(&db)
                })
                .expect("the cap is above one");
            self.stamps[host] = self.stamps[host].merged(folded);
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
            if det <= 1e-9 {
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
            (b - a).cross(c - a).normalize()
        })
    }

    fn face_color(&self, face: usize) -> Vec3 {
        let [a, b, c] = self.faces[face].map(|i| i as usize);
        let exposed = (self.exposure[a] + self.exposure[b] + self.exposure[c]) / 3.0;
        let scorch = (self.scorch[a] + self.scorch[b] + self.scorch[c]) / 3.0;
        let fresh = smoothstep(0.3, 0.7, exposed);
        let color = self.base_color[face].lerp(self.fresh * self.jitter[face], fresh);
        color * (1.0 - 0.55 * scorch * (1.0 - fresh))
    }
}

/// The silhouette function: rest radius (in nominal radii) along a unit
/// direction, plus which pre-existing crater it falls in.
struct Shape {
    frame: Quat,
    axes: Vec3,
    lobe: Option<(Vec3, Quat, Vec3)>,
    planes: Vec<(Vec3, f32)>,
    craters: Vec<Crater>,
    noise: Perlin,
    lump: f32,
    ridge: f32,
}

#[derive(Clone, Copy)]
struct Crater {
    centre: Vec3,
    /// Angular radius, radians.
    reach: f32,
    depth: f32,
}

#[derive(Clone, Copy, Default)]
struct CraterMark {
    floor: f32,
    rim: f32,
}

impl CraterMark {
    fn mean(marks: [Self; 3]) -> Self {
        Self {
            floor: marks.iter().map(|m| m.floor).sum::<f32>() / 3.0,
            rim: marks.iter().map(|m| m.rim).sum::<f32>() / 3.0,
        }
    }
}

impl Shape {
    fn new(recipe: Recipe, style: &Style) -> Self {
        // One stream for every shape decision, in a fixed order. Adding a
        // draw anywhere but the end reshapes every rock: bump the save tag.
        let mut stream = SeedStream::new(recipe.seed ^ 0x5eed_0a57);
        let mut draw = |low: f32, high: f32| low + (high - low) * stream.unit();

        let frame = Quat::from_euler(
            EulerRot::YXZ,
            draw(0.0, 2.0 * PI),
            draw(-PI, PI),
            draw(0.0, 2.0 * PI),
        );
        let mid = draw(style.min_axis, 1.0);
        let short = draw(style.min_axis, mid);
        let axes = Vec3::new(1.0, mid, short);

        let lobe = (draw(0.0, 1.0) < style.lobe_chance).then(|| {
            let size = draw(0.62, 0.82);
            // Off-centre by less than its own shortest semi-axis, so the
            // origin stays inside it and the union stays star-shaped.
            let lobe_axes = Vec3::new(size, size * draw(0.78, 1.0), size * draw(0.7, 0.95));
            let offset = draw(0.5, 0.88) * lobe_axes.min_element();
            let along = frame * Vec3::new(1.0, draw(-0.3, 0.3), draw(-0.3, 0.3)).normalize();
            let lobe_frame = Quat::from_euler(EulerRot::YXZ, draw(0.0, PI), draw(0.0, PI), 0.0);
            (along * offset, lobe_frame, lobe_axes)
        });

        let plane_count = draw(style.planes.0 as f32, style.planes.1 as f32 + 0.999) as u32;
        let mut planes = Vec::new();
        for _ in 0..plane_count {
            let normal = sphere_direction(&mut stream);
            let depth = 0.74 + 0.16 * stream.unit();
            planes.push((normal, depth));
        }

        let crater_count = {
            let (low, high) = style.craters;
            low + (stream.unit() * (high - low + 1) as f32) as u32
        };
        // Below about two facets a bowl cannot be drawn.
        let smallest = (2.2 * FACET / recipe.radius).min(0.3);
        let craters = (0..crater_count)
            .map(|_| {
                let centre = sphere_direction(&mut stream);
                let size = stream.unit().powf(2.2);
                let reach = smallest + (0.5 - smallest) * size;
                let depth = style.crater_depth
                    * (0.6 + 0.6 * stream.unit())
                    * (0.25 / reach).powf(0.3).min(1.5);
                Crater {
                    centre,
                    reach,
                    depth,
                }
            })
            .collect();

        let mut shape = Self {
            frame,
            axes,
            lobe,
            planes: Vec::new(),
            craters,
            noise: Perlin::new(recipe.seed),
            lump: style.lump,
            ridge: style.ridge,
        };
        // A cleave plane sits a fraction of the way out along its own
        // normal, so it bites every rock by the same share.
        shape.planes = planes
            .into_iter()
            .map(|(normal, depth)| (normal, depth * shape.body(normal)))
            .collect();
        shape
    }

    /// Ellipsoid, plus the second lobe, before noise.
    fn body(&self, direction: Vec3) -> f32 {
        let main = ellipsoid_far(direction, Vec3::ZERO, self.frame, self.axes);
        match self.lobe {
            Some((centre, frame, axes)) => {
                smooth_max(main, ellipsoid_far(direction, centre, frame, axes), 0.18)
            }
            None => main,
        }
    }

    fn radius(&self, direction: Vec3) -> (f32, CraterMark) {
        let base = self.body(direction);
        let at = direction * base;
        let warp = Vec3::new(
            fbm(&self.noise, at * 0.9 + Vec3::new(11.3, 0.0, 0.0), 2),
            fbm(&self.noise, at * 0.9 + Vec3::new(0.0, 17.9, 0.0), 2),
            fbm(&self.noise, at * 0.9 + Vec3::new(0.0, 0.0, 23.1), 2),
        );
        let lumps = fbm(&self.noise, at * 1.7 + warp * 0.45, 4);
        let ridges = ridged(&self.noise, at * 3.4 + Vec3::splat(41.0), 3);
        let mut radius = base * (1.0 + self.lump * lumps + self.ridge * (ridges - 0.45));

        for &(normal, distance) in &self.planes {
            let facing = direction.dot(normal);
            if facing > 0.05 {
                radius = smooth_min(radius, distance / facing, 0.035);
            }
        }

        let mut mark = CraterMark::default();
        for crater in &self.craters {
            let angle = direction.dot(crater.centre).clamp(-1.0, 1.0).acos();
            let x = angle / crater.reach;
            if x > 1.8 {
                continue;
            }
            let bowl = if x < 1.0 {
                x.max(0.3).powi(2) - 1.0
            } else {
                0.0
            };
            let rim = 0.38 * (-((x - 1.0) / 0.3).powi(2)).exp();
            radius *= 1.0 + crater.depth * (bowl + rim);
            mark.floor = mark.floor.max(smoothstep(1.0, 0.6, x));
            mark.rim = mark.rim.max((-((x - 1.05) / 0.22).powi(2)).exp());
        }
        (radius.max(0.2), mark)
    }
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
    dust: Vec3,
    rim: Vec3,
}

impl Paint {
    fn new(seed: u32, style: &Style) -> Self {
        let mut stream = SeedStream::new(seed ^ 0xc010_75ed);
        Self {
            noise: Perlin::new(seed ^ 0x9e37_79b9),
            strata_axis: sphere_direction(&mut stream),
            strata_frequency: 1.5 + 1.5 * stream.unit(),
            tones: style.tones.map(linear),
            accent: linear(style.accent),
            accent_amount: style.accent_amount,
            vein: linear(style.vein),
            vein_amount: style.vein_amount,
            strata: style.strata,
            dust: linear(style.dust),
            rim: linear(style.rim),
        }
    }

    /// `unit` is the face centre in nominal radii, so every field scales with
    /// the rock: a vein or a stain spans several facets on any size.
    fn face(&self, unit: Vec3, crater: CraterMark, hollow: f32) -> Vec3 {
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

        color = color.lerp(self.dust, crater.floor * 0.65);
        color = color.lerp(self.rim, crater.rim * 0.5);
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

/// Far intersection of a ray from the origin with an ellipsoid that
/// contains the origin.
fn ellipsoid_far(direction: Vec3, centre: Vec3, frame: Quat, axes: Vec3) -> f32 {
    let inverse = frame.inverse();
    let o = (inverse * -centre) / axes;
    let d = (inverse * direction) / axes;
    let a = d.dot(d);
    let b = 2.0 * o.dot(d);
    let c = o.dot(o) - 1.0;
    let root = (b * b - 4.0 * a * c).max(0.0).sqrt();
    ((-b + root) / (2.0 * a)).max(0.0)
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

fn smooth_min(a: f32, b: f32, k: f32) -> f32 {
    let h = (0.5 + 0.5 * (b - a) / k).clamp(0.0, 1.0);
    b + (a - b) * h - k * h * (1.0 - h)
}

fn smooth_max(a: f32, b: f32, k: f32) -> f32 {
    -smooth_min(-a, -b, k)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn sphere_direction(stream: &mut SeedStream) -> Vec3 {
    unit_sphere_point(stream.next_u32())
}

fn hash_signed(seed: u32, index: u32) -> f32 {
    let mut stream = SeedStream::new(seed ^ index.wrapping_mul(0x9e37_79b9));
    stream.signed()
}

fn fnv(words: impl Iterator<Item = u32>) -> u64 {
    words.fold(0xcbf2_9ce4_8422_2325u64, |hash, word| {
        (hash ^ u64::from(word)).wrapping_mul(0x100_0000_01b3)
    })
}

fn linear(hex: u32) -> Vec3 {
    let srgb = Color::srgb_u8((hex >> 16) as u8, (hex >> 8) as u8, hex as u8);
    srgb.to_linear().to_vec3()
}

/// The headless audit `--verify` runs. Panics on the first broken
/// invariant; prints one line per rock otherwise.
pub fn audit() {
    let seeds = [0x1d2c_3b4a, 0x0bad_f00d];
    for rock in RockType::ALL {
        for (index, &seed) in seeds.iter().enumerate() {
            let recipe = Recipe {
                seed,
                rock,
                radius: [5.0, 12.0][index],
            };
            let mut body = Body::new(recipe);
            let pristine = {
                body.rebuild();
                body.digest()
            };
            assert_eq!(
                pristine,
                Body::new(recipe).digest(),
                "{rock:?} seed {seed:08x} did not rebuild the same"
            );
            assert_ne!(
                pristine,
                Body::new(Recipe {
                    seed: seed ^ 1,
                    ..recipe
                })
                .digest(),
                "{rock:?}: a different seed drew the same rock"
            );
            for (face, &[a, b, c]) in body.faces.iter().enumerate() {
                let [a, b, c] = [a, b, c].map(|v| body.rest[v as usize]);
                let area = (b - a).cross(c - a).length();
                assert!(
                    area.is_finite() && area > 1e-6,
                    "{rock:?}: face {face} is degenerate"
                );
                assert!(
                    (b - a).cross(c - a).dot(a + b + c) > 0.0,
                    "{rock:?}: face {face} faces inward"
                );
            }

            // The drawn mesh, kept across the whole walk and written only in
            // the faces each rebuild dirtied, as the example does at runtime.
            let mut mesh = body.mesh();
            let pristine_mesh = Body::mesh_digest(&mesh);
            let mut writes = Vec::new();
            fn write(body: &mut Body, mesh: &mut Mesh, writes: &mut Vec<usize>) {
                body.rebuild();
                writes.push(body.write_mesh(mesh));
            }

            // Sustained fire on one spot, written every 20 rounds (a tenth of
            // a second of two turrets), then a scatter, then one charge.
            let course = Vec3::new(0.2, -0.1, -1.0).normalize();
            let origin = -course * body.reach() * 2.0;
            let mut landed = 0;
            for round in 0..240 {
                let jitter = Vec3::new((round % 7) as f32 - 3.0, (round % 5) as f32 - 2.0, 0.0)
                    * 0.02
                    * recipe.radius;
                landed += usize::from(body.impact(origin + jitter, course, 4.0).is_some());
                if round % 20 == 19 {
                    write(&mut body, &mut mesh, &mut writes);
                }
            }
            let merged = body.stamps().len();
            for k in 0..90 {
                let direction = unit_sphere_point(0x51ed_270b_u32.wrapping_mul(k + 1));
                body.impact(direction * body.reach() * 2.0, -direction, 4.0);
                if k % 20 == 19 {
                    write(&mut body, &mut mesh, &mut writes);
                }
            }
            body.impact(Vec3::Y * body.reach() * 2.0, Vec3::NEG_Y, 1500.0)
                .expect("a charge straight down must land");
            write(&mut body, &mut mesh, &mut writes);
            assert!(
                landed > 200,
                "{rock:?}: only {landed} of 240 aimed rounds met the surface"
            );
            assert!(body.stamps().len() <= MAX_STAMPS, "stamp cap broken");

            let support = body
                .stamps()
                .iter()
                .map(|s| s.radius * SUPPORT)
                .fold(0.0, f32::max);
            let mut moved = 0;
            for (v, (&rest, &live)) in body.rest.iter().zip(&body.live).enumerate() {
                assert!(live.is_finite(), "{rock:?}: vertex {v} is not finite");
                assert!(
                    live.length() + 1e-4 >= FLOOR * rest.length(),
                    "{rock:?}: vertex {v} crossed the floor"
                );
                if rest != live {
                    moved += 1;
                    assert!(
                        body.stamps()
                            .iter()
                            .any(|s| rest.distance(s.anchor) < s.radius * SUPPORT),
                        "{rock:?}: vertex {v} moved outside every stamp"
                    );
                }
            }

            let bytes = body.encode();
            let mut loaded = Body::decode(&bytes).expect("own save decodes");
            assert_eq!(
                loaded.digest(),
                body.digest(),
                "{rock:?}: save and reload drifted"
            );
            assert_eq!(loaded.stamps(), body.stamps());
            // The partial writes must leave exactly the mesh a load builds
            // from scratch, or a crater drawn in play differs from the saved one.
            let damaged_mesh = Body::mesh_digest(&mesh);
            assert_eq!(
                damaged_mesh,
                Body::mesh_digest(&loaded.mesh()),
                "{rock:?}: partial mesh writes drifted from a full rebuild"
            );
            // One crater rewrites its own patch. Later writes also restore
            // every vertex the previous stamps reached, so they grow with the
            // stamped area, not with the newest hit.
            let first_write = writes[0];
            let widest_write = writes.iter().copied().max().unwrap_or(0);
            assert!(
                first_write * 4 < body.triangles(),
                "{rock:?}: one crater rewrote {first_write} of {} faces; the update is not local",
                body.triangles()
            );
            body.clear();
            write(&mut body, &mut mesh, &mut writes);
            assert_eq!(
                Body::mesh_digest(&mesh),
                pristine_mesh,
                "{rock:?}: clearing every crater did not restore the pristine mesh"
            );

            println!(
                "{:<11} seed {seed:08x} r {:>4.1} m x10: {:>5} tris, edge {:.2}, {landed}/240 aimed rounds -> {merged} crater(s), \
                 then {} stamps, {moved} vertices moved, widest support {support:.2}, save {} B, \
                 {} writes, first {first_write} widest {widest_write} faces, mesh {pristine_mesh:016x} -> {damaged_mesh:016x}",
                rock.label(),
                recipe.radius,
                body.triangles(),
                body.edge,
                loaded.stamps().len(),
                bytes.len(),
                writes.len() - 1,
            );
        }
    }
}

/// The `--measure` report: wall time of each update path over matched
/// repeat sets, against the full rebuild a load (or a new mesh per hit) pays.
/// Printed, never asserted: it is a measurement of this machine and build.
pub fn measure() {
    use std::{hint::black_box, time::Instant};

    const SETS: usize = 7;
    const ROUNDS: u32 = 20;
    let micros = |samples: &mut Vec<f64>| {
        samples.sort_by(f64::total_cmp);
        format!(
            "{:>8.1} [{:.1}..{:.1}]",
            samples[samples.len() / 2],
            samples[0],
            samples[samples.len() - 1]
        )
    };
    println!("median [min..max] microseconds over {SETS} matched sets; one set = one fresh rock");
    for radius in [5.0, 12.0, 30.0] {
        let recipe = Recipe {
            seed: 0x1d2c_3b4a,
            rock: RockType::Rock,
            radius,
        };
        let [mut spawn, mut round, mut local, mut capped, mut full] = [(); 5].map(|()| Vec::new());
        let (mut triangles, mut local_faces, mut capped_faces, mut stamps) = (0, 0, 0, 0);
        for _ in 0..SETS {
            let start = Instant::now();
            let mut body = Body::new(recipe);
            let mut mesh = body.mesh();
            spawn.push(start.elapsed().as_secs_f64() * 1e6);
            triangles = body.triangles();

            let course = Vec3::new(0.2, -0.1, -1.0).normalize();
            let origin = -course * body.reach() * 2.0;
            let start = Instant::now();
            for _ in 0..ROUNDS {
                black_box(body.impact(origin, course, 4.0));
            }
            round.push(start.elapsed().as_secs_f64() * 1e6 / f64::from(ROUNDS));

            let start = Instant::now();
            body.rebuild();
            local_faces = body.write_mesh(&mut mesh);
            local.push(start.elapsed().as_secs_f64() * 1e6);

            // Scatter 200 rounds (the cap, or as many stamps as merging leaves
            // on a small rock), write them, then time one more round's rebuild
            // and write: the worst steady-state update.
            for k in 0..200u32 {
                let direction = unit_sphere_point(0x51ed_270b_u32.wrapping_mul(k + 1));
                body.impact(direction * body.reach() * 2.0, -direction, 4.0);
            }
            body.rebuild();
            body.write_mesh(&mut mesh);
            body.impact(origin, course, 4.0);
            let start = Instant::now();
            body.rebuild();
            capped_faces = body.write_mesh(&mut mesh);
            capped.push(start.elapsed().as_secs_f64() * 1e6);
            stamps = body.stamps().len();

            let bytes = body.encode();
            let start = Instant::now();
            let mut loaded = Body::decode(&bytes).expect("own save decodes");
            black_box(loaded.mesh());
            full.push(start.elapsed().as_secs_f64() * 1e6);
        }
        println!(
            "r {:>4.1} m x10, {triangles:>5} tris | spawn+mesh {} | one round {} | one-crater write ({local_faces} faces) {} \
             | {stamps}-stamp write ({capped_faces} faces) {} | reference full decode+mesh {}",
            radius,
            micros(&mut spawn),
            micros(&mut round),
            micros(&mut local),
            micros(&mut capped),
            micros(&mut full),
        );
    }
}
