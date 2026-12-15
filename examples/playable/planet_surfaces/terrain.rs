//! Rocky and icy candidates use flat-shaded relief over the game's biome
//! field. The gas candidate uses the separate cloud deck builder.
//!
//! Pure data: no ECS, no assets, no clock. One [`Recipe`] (body type, seed,
//! authored radius) gives the same bits on every run and thread.
//!
//! # What is kept from the game
//!
//! The biome field is the game's: [`PlanetSurface::generate`] draws the
//! palette and the shape seed, [`PlanetShapeNoise`] gives the continent and
//! ridge height, and the band warp is a bit-for-bit port of
//! `assets/shaders/planet_surface.wesl` (`hash_cell`, `value_noise`, `fbm`).
//! Bands are chosen from that field with the shader's thresholds, so a seed
//! keeps its continents, coasts and caps.
//!
//! # What is new
//!
//! - Geometry is a monotone remap of that field plus landforms (ridged ranges,
//!   valleys, terraces, lava channels, seeded craters), so a coast or a lava
//!   shore is one height line of the field and the band edges follow the
//!   terrain.
//! - Every vertex stays inside the authored relief, `[1 - relief, 1 + relief]`
//!   in mean radii, which is inside the game's sphere collider of
//!   `1 + relief`. Nothing here is solid: the collider is unchanged.
//! - Faces are flat-shaded with one colour each, like the approved asteroid
//!   prototype. Colour changes in broad stepped areas, not per face.
//! - Water and lava are a separate shell at the level, so they are flat, lower
//!   than the land, and continuous along the coast.

use std::collections::HashMap;

use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use noise::{NoiseFn, Perlin};
use nova_protocol::prelude::*;

/// Target facet edge on the planet. Between the asteroid prototype's 8.5 m
/// and the production planet's 20 m (`PLANET_FACET_TARGET`): a 900 m world
/// at 8.5 m would be 300 k faces.
pub const FACET: Meters = Meters(12.0);

/// The arc one icosahedron edge subtends, radians. The same constant the
/// production mesher uses (`planet_surface.rs` `ICOSAHEDRON_EDGE_ARC`).
const ICOSAHEDRON_EDGE_ARC: f32 = 1.107_148_7;

/// Most segments per icosahedron edge: 20 n^2 faces. 128 is 328 k faces, the
/// cap for a 1.4 km world at 12 m.
const SEGMENTS_MAX: u32 = 128;

/// The shader's band-warp noise: octaves, gain, lacunarity, and the extra
/// seed for the warp field (`planet_surface.wesl`).
const WARP_OCTAVES: u32 = 3;
const WARP_GAIN: f32 = 0.5;
const WARP_LACUNARITY: f32 = 2.17;
const WARP_SEED_OFFSET: u32 = 97;
/// How far under the game's lava band top the lava level sits, in height
/// units. The ring between reads as cooled crust.
const LAVA_CRUST_RING: f32 = 0.05;

/// The band at each end of the height range where [`soft_clamp`] eases.
const SOFT_EDGE: f32 = 0.1;

/// The shader's cap warp (`CAP_WARP`).
const CAP_WARP: f32 = 0.06;

/// Example-local art recipes, not production planet types.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BodyType {
    /// Temperate: ocean, coasts, mountains, ice caps, a thin atmosphere.
    Ocean,
    /// Volcanic: crust and basalt over lava lakes and channels. No air.
    Volcanic,
    /// Barren rock: terraced highlands, maria, seeded craters. No air.
    Barren,
    /// Airless ice plates, crevasses, and raised glacier shelves.
    Ice,
    /// Ochre wind fields with steep, layered mesas.
    Arid,
    /// Tilted cloud belts and storms, without terrain.
    Gas,
}

impl BodyType {
    /// The scenario planet supplies flight and targeting. Gas only uses a proxy.
    pub fn fixture_type(self) -> PlanetType {
        match self {
            Self::Ocean => PlanetType::Temperate,
            Self::Volcanic => PlanetType::Volcanic,
            Self::Barren => PlanetType::BarrenRock,
            Self::Ice => PlanetType::IceWorld,
            Self::Arid => PlanetType::DustWorld,
            Self::Gas => PlanetType::Greenhouse,
        }
    }

    pub fn has_comparison(self) -> bool {
        !matches!(self, Self::Gas)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ocean => "OCEAN (temperate)",
            Self::Volcanic => "VOLCANIC",
            Self::Barren => "BARREN ROCK",
            Self::Ice => "ICE (ice world)",
            Self::Arid => "ARID (dust world)",
            Self::Gas => "GAS GIANT (example scale)",
        }
    }

    /// Only a world with air gets the atmosphere shell.
    pub fn has_atmosphere(self) -> bool {
        matches!(self, Self::Ocean)
    }
}

/// What a candidate planet IS: the same three numbers a `PlanetConfig`
/// draws its surface from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Recipe {
    pub body: BodyType,
    pub seed: u32,
    /// Authored mean radius.
    pub radius: Meters,
}

impl Recipe {
    /// The game config for this recipe. `mass` only feeds the well.
    pub fn config(&self, mass: f32) -> PlanetConfig {
        PlanetConfig::new(self.body.fixture_type(), self.radius, self.seed, mass)
    }
}

/// Which seeded landforms to draw. Only craters can be switched, for the
/// matched with/without frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub craters: bool,
}

/// What the liquid shell is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Liquid {
    Water,
    Lava,
}

/// A built candidate: meshes in mean-radius units, plus what was measured.
pub struct Built {
    pub land: Mesh,
    pub liquid: Option<(Liquid, Mesh)>,
    pub stats: Stats,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub segments: u32,
    pub faces: usize,
    pub land_vertices: usize,
    pub liquid_faces: usize,
    /// Mean facet edge, meters.
    pub facet_m: f32,
    /// Share of the surface area under the liquid level.
    pub liquid_share: f32,
    pub craters: usize,
    /// Share of land faces painted as exposed rock or cliff.
    pub steep_share: f32,
    /// Lowest and highest vertex, mean radii.
    pub radius_min: f32,
    pub radius_max: f32,
    /// The game's collider radius (`1 + relief`), mean radii.
    pub collider: f32,
    /// Vertex buffer bytes (positions, normals, colours) for the visual meshes.
    pub bytes: usize,
    pub digest: u64,
}

/// One seeded pre-existing crater.
#[derive(Clone, Copy, Debug)]
struct Crater {
    centre: Vec3,
    /// Angular radius, radians.
    reach: f32,
    /// Bowl depth, height-range units.
    depth: f32,
    /// Height under the centre before the crater, height-range units.
    base: f32,
    /// Where the floor flattens, in bowl radii.
    flat: f32,
}

/// One sample of the field along a unit direction.
#[derive(Clone, Copy, Debug, Default)]
struct Sample {
    /// Geometry height, 0..1 of the relief range.
    height: f32,
    /// The game's band field (height + shader warp), 0..1.
    biome: f32,
    /// The shader's warped latitude, 0..1.
    latitude: f32,
    crater_floor: f32,
    crater_rim: f32,
}

/// The terrain height and paint functions. Gas dispatches to its cloud builder.
pub struct Field {
    recipe: Recipe,
    surface: PlanetSurface,
    base: PlanetShapeNoise,
    warp_seed: u32,
    /// Liquid level in height-range units, if the body has one.
    level: Option<f32>,
    ridge: Perlin,
    valley: Perlin,
    tone: Perlin,
    region: Perlin,
    /// Frequencies in cycles per unit of direction, from meter scales.
    ridge_frequency: f32,
    valley_frequency: f32,
    tone_frequency: f32,
    /// Half width of a valley or channel line, in noise units.
    line_width: f32,
    craters: Vec<Crater>,
    /// The relief range in meters (`2 * relief * radius`).
    span_m: f32,
}

impl Field {
    pub fn new(recipe: Recipe, options: Options) -> Self {
        let config = recipe.config(1.0);
        let surface = PlanetSurface::generate(&config);
        // The game's height field without the sea flattening: the candidate
        // keeps the ground under the water.
        let base = PlanetShapeNoise::new(&PlanetShape {
            seed: surface.shape_seed,
            relief: surface.relief,
            sea_level: None,
        });
        let level = match recipe.body {
            BodyType::Ocean => Some(
                surface
                    .sea_level
                    .expect("a temperate world draws a sea level"),
            ),
            // Below the game's lava band top (the first crust band's floor),
            // so the band's outer ring reads as cooled crust round each lake
            // and the glow stays an accent.
            BodyType::Volcanic => Some(surface.bands[1].floor - LAVA_CRUST_RING),
            BodyType::Barren | BodyType::Ice | BodyType::Arid | BodyType::Gas => None,
        };
        let radius_m = recipe.radius.get();
        let landform_seed = surface.shape_seed ^ 0x51a7_e0f1;
        // Ranges about 260 m apart, valleys and channels about 420 m, tone
        // patches about 300 m: scales on the ground, not on the ball.
        let valley_frequency = radius_m / 420.0;
        let mut field = Self {
            recipe,
            warp_seed: (surface.shape_seed % 4096) + WARP_SEED_OFFSET,
            base,
            level,
            ridge: Perlin::new(landform_seed),
            valley: Perlin::new(landform_seed ^ 0x0bad_5eed),
            tone: Perlin::new(landform_seed ^ 0x7013_c0de),
            region: Perlin::new(landform_seed ^ 0x2e61_0a11),
            ridge_frequency: radius_m / 260.0,
            valley_frequency,
            tone_frequency: radius_m / 300.0,
            // A 50 m wide line: half width over the noise wavelength, times
            // the typical Perlin slope.
            line_width: 25.0 / (radius_m / valley_frequency) * 1.3,
            craters: Vec::new(),
            span_m: 2.0 * surface.relief * radius_m,
            surface,
        };
        if recipe.body == BodyType::Barren && options.craters {
            field.craters = field.seed_craters();
        }
        field
    }

    pub fn surface(&self) -> &PlanetSurface {
        &self.surface
    }

    pub fn relief(&self) -> f32 {
        self.surface.relief
    }

    /// Mean-radius distance for a height-range value.
    fn radius(&self, height: f32) -> f32 {
        1.0 - self.surface.relief + 2.0 * self.surface.relief * height
    }

    /// The liquid shell radius, mean radii.
    pub fn level_radius(&self) -> Option<f32> {
        self.level.map(|level| self.radius(level))
    }

    fn sample(&self, direction: Vec3) -> Sample {
        let warp = shader_fbm(
            direction * self.surface.detail.warp_frequency,
            self.warp_seed,
        );
        let biome = (self.base.height01(direction) + self.surface.detail.warp * (warp * 2.0 - 1.0))
            .clamp(0.0, 1.0);
        let latitude = (direction.y.abs() + CAP_WARP * (warp * 2.0 - 1.0)).clamp(0.0, 1.0);
        let mut sample = Sample {
            height: self.landform(direction, biome),
            biome,
            latitude,
            ..default()
        };
        for crater in &self.craters {
            crater.apply(direction, &mut sample);
        }
        sample.height = soft_clamp(sample.height);
        sample
    }

    /// Height before craters.
    fn landform(&self, direction: Vec3, biome: f32) -> f32 {
        match self.recipe.body {
            BodyType::Ocean => {
                let level = self.level.expect("an ocean has a level");
                if biome < level {
                    // A shallow shelf, then the drop. Linear from the coast so
                    // the sea floor leaves the water shell at a slope instead of
                    // grazing it.
                    let depth = (level - biome) / level;
                    let shelf =
                        0.22 * (depth / 0.12).min(1.0) + 0.78 * smoothstep(0.1, 0.55, depth);
                    return level * (1.0 - 0.92 * shelf);
                }
                let t = (biome - level) / (1.0 - level);
                let base = 0.55 * (0.25 * t + 0.75 * t.powf(1.35));
                let mountains = smoothstep(0.2, 0.65, t);
                let ridge = self.ridged(direction);
                let mut e = base + 0.5 * ridge * ridge * mountains;
                let valley = self.line(direction, 0.0);
                e -= 0.22 * valley * smoothstep(0.06, 0.2, t) * (1.0 - mountains);
                // A valley never floods: no inland puddles one facet wide.
                e = e.max(0.6 * base);
                level + (1.0 - level) * e.min(1.0)
            }
            BodyType::Volcanic => {
                let level = self.level.expect("a volcanic world has a level");
                if biome < level {
                    let depth = (level - biome) / level;
                    return level - level * (0.08 * (depth / 0.1).min(1.0) + 0.5 * depth);
                }
                let t = (biome - level) / (1.0 - level);
                let base = 0.6 * (0.3 * t + 0.7 * t.powf(1.2));
                let mountains = smoothstep(0.3, 0.75, t);
                let ridge = self.ridged(direction);
                let mut e = terrace(base + 0.4 * ridge * ridge * mountains, 7.0, 0.45);
                // Channels run through the low plains into the lakes, and only
                // in some regions, so the lava stays an accent.
                let region = smoothstep(-0.15, 0.2, sample(&self.region, direction * 1.6));
                let reach = 1.0 - smoothstep(0.1, 0.38, t);
                let cut = smoothstep(0.45, 0.75, self.line(direction, 31.0) * reach * region);
                e = e + (-0.06 - e) * cut;
                level + (1.0 - level) * e.min(1.0)
            }
            BodyType::Barren => {
                let mut height = biome.powf(1.1);
                let highland = smoothstep(0.5, 0.85, biome);
                let ridge = self.ridged(direction);
                height += 0.18 * ridge * ridge * highland - 0.09 * highland;
                terrace(height, 6.0, 0.4 * smoothstep(0.45, 0.7, biome))
            }
            BodyType::Ice => {
                let glacier = smoothstep(0.43, 0.68, biome);
                let shelves = terrace(0.42 + 0.49 * glacier, 6.0, 0.68);
                let rift = self.glacial_rift(direction);
                shelves - (0.32 + glacier * 0.13) * rift + 0.055 * self.ridged(direction) * glacier
            }
            BodyType::Arid => {
                let mesa = smoothstep(0.51, 0.70, biome);
                let warp = sample(&self.region, direction * 2.6);
                let wind = Vec3::new(0.73, 0.54, 0.42).normalize();
                // The crest rises slowly windward and drops on the lee side.
                let phase = (direction.dot(wind) * 13.0 + warp * 1.65).rem_euclid(1.0);
                let dune = smoothstep(0.03, 0.79, phase) * (1.0 - smoothstep(0.79, 1.0, phase));
                let field = smoothstep(-0.4, 0.20, sample(&self.tone, direction * 2.1));
                let sand = 0.23 + 0.21 * dune * field + 0.14 * biome;
                lerp(sand, terrace(0.56 + 0.42 * biome, 7.0, 0.72), mesa)
            }
            BodyType::Gas => unreachable!("gas builds cloud tops, not terrain"),
        }
    }

    fn glacial_rift(&self, direction: Vec3) -> f32 {
        let main = self.line(direction, 22.0);
        let tributaries = self.line(direction * 1.5, 39.0);
        let reach = smoothstep(-0.10, 0.36, sample(&self.region, direction * 1.9));
        main.max(0.85 * reach * tributaries)
    }

    /// Sharp crests where noise crosses zero, about 0..1, on a warped domain
    /// so ranges bend.
    fn ridged(&self, direction: Vec3) -> f32 {
        let p = direction * self.ridge_frequency;
        let bend = Vec3::new(
            sample(&self.ridge, p * 0.5 + Vec3::new(17.0, 0.0, 0.0)),
            sample(&self.ridge, p * 0.5 + Vec3::new(0.0, 29.0, 0.0)),
            sample(&self.ridge, p * 0.5 + Vec3::new(0.0, 0.0, 41.0)),
        ) * 0.7;
        let (mut sum, mut amplitude, mut frequency, mut total) = (0.0, 0.6, 1.0, 0.0);
        for _ in 0..3 {
            sum += amplitude * (1.0 - sample(&self.ridge, (p + bend) * frequency).abs()).powi(2);
            total += amplitude;
            amplitude *= 0.45;
            frequency *= 2.07;
        }
        sum / total
    }

    /// A meandering line network, 1 on the line, 0 off it: valleys and lava
    /// channels.
    fn line(&self, direction: Vec3, offset: f32) -> f32 {
        let p = direction * self.valley_frequency + Vec3::splat(offset);
        let bend = Vec3::new(
            sample(&self.valley, p * 0.6 + Vec3::new(5.0, 0.0, 0.0)),
            sample(&self.valley, p * 0.6 + Vec3::new(0.0, 9.0, 0.0)),
            sample(&self.valley, p * 0.6 + Vec3::new(0.0, 0.0, 13.0)),
        ) * 0.55;
        let n = sample(&self.valley, p + bend).abs();
        1.0 - smoothstep(0.35 * self.line_width, self.line_width, n)
    }

    /// Seeded pre-existing craters: few large, many small, fewer on the low
    /// maria, clustered rather than spread evenly.
    fn seed_craters(&self) -> Vec<Crater> {
        let radius_m = self.recipe.radius.get();
        let mut stream = SeedStream::new(self.surface.shape_seed ^ 0xc4a7_e125);
        let wanted = (55.0 * radius_m / 600.0).round() as usize;
        // Below about three facets a bowl is a star-shaped patch.
        let smallest = 3.4 * FACET.get();
        let largest = 0.3 * radius_m;
        let mut craters = Vec::with_capacity(wanted);
        let mut attempts = 0;
        while craters.len() < wanted && attempts < wanted * 12 {
            attempts += 1;
            let centre = unit_sphere_point(stream.next_u32());
            let size = stream.unit().powf(2.4);
            let roll = stream.unit();
            let flat_roll = stream.unit();
            let depth_roll = stream.unit();
            let biome = self.sample_before_craters(centre).biome;
            let cluster = 0.5 + 0.5 * sample(&self.region, centre * 1.7);
            let accept = 0.15 + 0.85 * smoothstep(0.2, 0.55, biome) * cluster;
            if roll > accept {
                continue;
            }
            let reach_m = smallest * (largest / smallest).powf(size);
            let depth_m = reach_m * (0.22 - 0.09 * size) * (0.8 + 0.4 * depth_roll);
            craters.push(Crater {
                centre,
                reach: reach_m / radius_m,
                depth: depth_m / self.span_m,
                base: self.landform(centre, biome),
                flat: 0.25 + 0.3 * size + 0.1 * flat_roll,
            });
        }
        craters
    }

    fn sample_before_craters(&self, direction: Vec3) -> Sample {
        let warp = shader_fbm(
            direction * self.surface.detail.warp_frequency,
            self.warp_seed,
        );
        Sample {
            biome: (self.base.height01(direction) + self.surface.detail.warp * (warp * 2.0 - 1.0))
                .clamp(0.0, 1.0),
            ..default()
        }
    }

    /// The band a face is painted from: the shader's last-match rule on the
    /// same field.
    fn band(&self, biome: f32, latitude: f32) -> usize {
        let mut chosen = 0;
        for (index, band) in self.surface.bands.iter().enumerate().skip(1) {
            if biome >= band.floor && latitude >= band.latitude_floor {
                chosen = index;
            }
        }
        chosen
    }

    fn band_color(&self, index: usize) -> Vec3 {
        let color = self.surface.bands[index].color;
        Vec3::new(color.red, color.green, color.blue)
    }

    /// Stepped tone areas: broad noise in three steps, so neighbouring faces
    /// share a tone or change it outright.
    fn tone(&self, direction: Vec3) -> f32 {
        let n = sample(&self.tone, direction * self.tone_frequency)
            + 0.5
                * sample(
                    &self.tone,
                    direction * self.tone_frequency * 2.3 + Vec3::splat(3.1),
                );
        if n < -0.28 {
            0.9
        } else if n > 0.32 {
            1.07
        } else {
            1.0
        }
    }

    /// Build the primary mesh and, where present, its liquid shell.
    pub fn build(&self) -> Built {
        if self.recipe.body == BodyType::Gas {
            return crate::gas::build(self.recipe);
        }
        let body_radius_m = self.recipe.radius.get() * (1.0 + self.surface.relief);
        let segments = ((body_radius_m * ICOSAHEDRON_EDGE_ARC / FACET.get()).round() as u32)
            .clamp(8, SEGMENTS_MAX);
        let (directions, faces) = icosphere(segments);
        let samples: Vec<Sample> = directions.iter().map(|&d| self.sample(d)).collect();
        let points: Vec<Vec3> = directions
            .iter()
            .zip(&samples)
            .map(|(&d, s)| d * self.radius(s.height))
            .collect();

        // Concavity: a vertex against the mean of its neighbours.
        let mut neighbour_sum = vec![0.0f32; points.len()];
        let mut neighbour_count = vec![0u32; points.len()];
        for &[a, b, c] in &faces {
            for (v, others) in [(a, [b, c]), (b, [c, a]), (c, [a, b])] {
                for other in others {
                    neighbour_sum[v as usize] += samples[other as usize].height;
                    neighbour_count[v as usize] += 1;
                }
            }
        }
        let concavity: Vec<f32> = samples
            .iter()
            .enumerate()
            .map(|(v, s)| s.height - neighbour_sum[v] / neighbour_count[v].max(1) as f32)
            .collect();

        let mut positions = Vec::with_capacity(faces.len() * 3);
        let mut normals = Vec::with_capacity(faces.len() * 3);
        let mut colors = Vec::with_capacity(faces.len() * 3);
        let (mut land_faces, mut steep_faces) = (0usize, 0usize);
        let (mut area_total, mut area_liquid, mut edge_total) = (0.0f32, 0.0f32, 0.0f32);
        for &[a, b, c] in &faces {
            let [pa, pb, pc] = [points[a as usize], points[b as usize], points[c as usize]];
            let cross = (pb - pa).cross(pc - pa);
            let normal = cross.normalize_or(pa.normalize());
            let area = 0.5 * cross.length();
            area_total += area;
            edge_total += (pb - pa).length() + (pc - pb).length() + (pa - pc).length();
            let [sa, sb, sc] = [
                samples[a as usize],
                samples[b as usize],
                samples[c as usize],
            ];
            let low = sa.height.min(sb.height).min(sc.height);
            if self
                .level
                .is_some_and(|level| (sa.height + sb.height + sc.height) / 3.0 < level)
            {
                area_liquid += area;
            }
            let face = FaceInput {
                centre: (pa + pb + pc).normalize(),
                normal,
                height: (sa.height + sb.height + sc.height) / 3.0,
                low,
                biome: (sa.biome + sb.biome + sc.biome) / 3.0,
                latitude: (sa.latitude + sb.latitude + sc.latitude) / 3.0,
                crater_floor: (sa.crater_floor + sb.crater_floor + sc.crater_floor) / 3.0,
                crater_rim: (sa.crater_rim + sb.crater_rim + sc.crater_rim) / 3.0,
                concavity: (concavity[a as usize] + concavity[b as usize] + concavity[c as usize])
                    / 3.0,
            };
            let (color, land, steep) = self.paint(&face);
            land_faces += usize::from(land);
            steep_faces += usize::from(steep);
            let color = [color.x, color.y, color.z, 1.0];
            for p in [pa, pb, pc] {
                positions.push(p.to_array());
                normals.push(normal.to_array());
                colors.push(color);
            }
        }

        let mut land = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        let bytes_land = positions.len() * (12 + 12 + 16);
        let mut digest = Digest::default();
        digest.floats(positions.iter().flatten());
        digest.floats(colors.iter().flatten());
        land.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        land.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        land.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);

        let liquid = self.liquid_mesh(&directions, &faces, &samples);
        let (liquid_faces, bytes_liquid) = liquid.as_ref().map_or((0, 0), |(_, mesh, faces)| {
            (*faces, mesh.count_vertices() * (12 + 12 + 16))
        });
        if let Some((_, mesh, _)) = &liquid {
            for attribute in [Mesh::ATTRIBUTE_POSITION, Mesh::ATTRIBUTE_COLOR] {
                if let Some(values) = mesh.attribute(attribute) {
                    match values {
                        bevy::mesh::VertexAttributeValues::Float32x3(v) => {
                            digest.floats(v.iter().flatten());
                        }
                        bevy::mesh::VertexAttributeValues::Float32x4(v) => {
                            digest.floats(v.iter().flatten());
                        }
                        _ => unreachable!("the liquid mesh writes only f32x3 and f32x4"),
                    }
                }
            }
        }

        let (radius_min, radius_max) = points.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| {
            let r = p.length();
            (lo.min(r), hi.max(r))
        });
        Built {
            land,
            liquid: liquid.map(|(kind, mesh, _)| (kind, mesh)),
            stats: Stats {
                segments,
                faces: faces.len(),
                land_vertices: faces.len() * 3,
                liquid_faces,
                facet_m: edge_total / (3.0 * faces.len() as f32) * self.recipe.radius.get(),
                liquid_share: area_liquid / area_total,
                craters: self.craters.len(),
                steep_share: steep_faces as f32 / land_faces.max(1) as f32,
                radius_min,
                radius_max,
                collider: 1.0 + self.surface.relief,
                bytes: bytes_land + bytes_liquid,
                digest: digest.0,
            },
        }
    }

    /// One face's colour, whether it is land, and whether it was painted as
    /// steep rock.
    fn paint(&self, face: &FaceInput) -> (Vec3, bool, bool) {
        let band = self.band(face.biome, face.latitude);
        let mut color = self.band_color(band);
        let up = face.normal.dot(face.centre);
        // The relief is a few percent of the radius, so "steep" is measured
        // against what the field actually produces: about one land face in
        // eight on the ocean world.
        let steep = up < 0.94;
        let mut land = true;
        let mut painted_steep = false;
        match self.recipe.body {
            BodyType::Ocean => {
                let level = self.level.expect("an ocean has a level");
                let cap = band == self.surface.bands.len() - 1;
                let rock = self.band_color(4);
                let snow = self.band_color(self.surface.bands.len() - 1);
                if face.height < level {
                    land = false;
                    color = self.band_color(0) * 0.8;
                } else if face.low < level + 0.025 && !cap {
                    // Every coast gets a sand line, lakes and shelves alike.
                    color = self.band_color(1);
                } else if !cap && face.height > level + (1.0 - level) * 0.74 {
                    // Snow only on the high peaks.
                    color = snow;
                } else if !cap && steep && face.height > level + 0.06 {
                    color = rock * 0.95;
                    painted_steep = true;
                }
            }
            BodyType::Volcanic => {
                let level = self.level.expect("a volcanic world has a level");
                if face.height < level {
                    // The crust lip at the lava's edge, mostly under the shell.
                    land = false;
                    color = self.band_color(1) * 0.55;
                } else if steep {
                    color *= 0.82;
                    painted_steep = true;
                }
            }
            BodyType::Barren => {
                let rim = self.band_color(self.surface.bands.len() - 1);
                color *= 1.0 - 0.28 * face.crater_floor;
                color = color.lerp(rim, 0.5 * face.crater_rim);
                if steep {
                    color *= 0.9;
                    painted_steep = true;
                }
            }
            BodyType::Ice => {
                let rift = self.glacial_rift(face.centre);
                color = if rift > 0.83 && face.height < 0.53 {
                    srgb(0.22, 0.40, 0.53)
                } else if rift > 0.54 {
                    srgb(0.43, 0.65, 0.76)
                } else if face.biome > 0.62 || face.latitude > 0.70 {
                    srgb(0.85, 0.91, 0.92)
                } else {
                    srgb(0.69, 0.83, 0.86)
                };
                return (color, true, steep);
            }
            BodyType::Arid => {
                color = if face.height > 0.78 {
                    srgb(0.58, 0.33, 0.19)
                } else if face.height > 0.65 {
                    srgb(0.67, 0.41, 0.24)
                } else if face.height > 0.48 {
                    srgb(0.76, 0.53, 0.30)
                } else if face.biome > 0.38 {
                    srgb(0.83, 0.65, 0.40)
                } else {
                    srgb(0.91, 0.75, 0.51)
                };
                return (color, true, steep);
            }
            BodyType::Gas => unreachable!("gas builds cloud tops, not terrain"),
        }
        color *= self.tone(face.centre);
        // Hollows darker, crests a touch lighter, against the facet scale.
        let scale = 0.012;
        let hollow = (-face.concavity / scale).clamp(0.0, 1.0);
        let crest = (face.concavity / scale).clamp(0.0, 1.0);
        color *= 1.0 - 0.16 * hollow + 0.05 * crest;
        (color, land, painted_steep)
    }

    /// The water or lava shell: every face whose ground reaches below the
    /// level, at the level. One flat colour per face, stepped by the depth
    /// under it, like the land; the normals stay radial so the shell shades
    /// as one smooth surface.
    fn liquid_mesh(
        &self,
        directions: &[Vec3],
        faces: &[[u32; 3]],
        samples: &[Sample],
    ) -> Option<(Liquid, Mesh, usize)> {
        let level = self.level?;
        let kind = match self.recipe.body {
            BodyType::Ocean => Liquid::Water,
            BodyType::Volcanic => Liquid::Lava,
            BodyType::Barren | BodyType::Ice | BodyType::Arid | BodyType::Gas => return None,
        };
        let radius = self.radius(level);
        let cap = self.surface.bands.len() - 1;
        let mut positions = Vec::new();
        let mut normals = Vec::new();
        let mut colors = Vec::new();
        let mut count = 0;
        for face in faces {
            let [sa, sb, sc] = face.map(|v| samples[v as usize]);
            let low = sa.height.min(sb.height).min(sc.height);
            if low >= level + 0.01 {
                continue;
            }
            count += 1;
            let depth_m =
                (level - (sa.height + sb.height + sc.height) / 3.0).max(0.0) * self.span_m;
            // Sea ice where the game's cap band claims the latitude.
            let frozen = kind == Liquid::Water
                && self.band(
                    (sa.biome + sb.biome + sc.biome) / 3.0,
                    (sa.latitude + sb.latitude + sc.latitude) / 3.0,
                ) == cap;
            let color = if frozen {
                let ice = self.band_color(cap);
                [ice.x, ice.y, ice.z, SEA_ICE]
            } else {
                self.liquid_color(kind, depth_m)
            };
            for &v in face {
                let direction = directions[v as usize];
                positions.push((direction * radius).to_array());
                normals.push(direction.to_array());
                colors.push(color);
            }
        }
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::default(),
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        Some((kind, mesh, count))
    }

    /// Stepped colour by depth under the shell. Alpha carries the depth step
    /// (0 at the edge, 1 deep) for the shader.
    fn liquid_color(&self, kind: Liquid, depth_m: f32) -> [f32; 4] {
        let (steps, colors): ([f32; 3], [Vec3; 4]) = match kind {
            Liquid::Water => {
                let ocean = self.band_color(0);
                (
                    [0.6, 2.5, 8.0],
                    [
                        srgb(0.52, 0.76, 0.74),
                        srgb(0.18, 0.50, 0.56),
                        ocean.lerp(srgb(0.10, 0.36, 0.46), 0.5),
                        ocean,
                    ],
                )
            }
            Liquid::Lava => {
                let lava = self.band_color(0);
                (
                    [1.0, 3.0, 7.0],
                    [
                        srgb(0.40, 0.06, 0.03),
                        lava * 0.7,
                        lava,
                        srgb(1.0, 0.66, 0.20),
                    ],
                )
            }
        };
        let step = steps.iter().filter(|&&s| depth_m >= s).count();
        let color = colors[step];
        [color.x, color.y, color.z, step as f32 / 3.0]
    }

    /// A deterministic point for a close-up frame: the best match for
    /// `feature` within about 37 degrees of `around`.
    pub fn feature(&self, feature: Feature, around: Vec3) -> Vec3 {
        if feature == Feature::Crater {
            return self
                .craters
                .iter()
                .filter(|crater| crater.centre.dot(around) > 0.8)
                .max_by(|a, b| a.reach.total_cmp(&b.reach))
                .map(|crater| crater.centre)
                .expect("a barren world seeds a crater on its lit side");
        }
        let level = self.level.unwrap_or(0.0);
        let (directions, _) = icosphere(40);
        directions
            .into_iter()
            .filter(|direction| direction.dot(around) > 0.8)
            .map(|direction| {
                let s = self.sample(direction);
                let height = s.height;
                let score = match feature {
                    Feature::Peak => height,
                    // Land just above the level: a coast or a lava shore.
                    Feature::Shore if height > level => -(height - level - 0.02).abs(),
                    Feature::Shore => f32::MIN,
                    Feature::Fissure => self.glacial_rift(direction) * 0.8 + s.biome * 0.2,
                    Feature::Mesa => -(height - 0.61).abs(),
                    Feature::Crater => unreachable!("handled above"),
                };
                (direction, score)
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(direction, _)| direction)
            .expect("the cone holds sample points")
    }
}

/// What a close-up frame is aimed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Feature {
    Peak,
    Shore,
    Crater,
    Fissure,
    Mesa,
}

/// Vertex alpha that marks a sea-ice face for the liquid shader.
const SEA_ICE: f32 = 2.0;

impl Crater {
    /// Young craters replace what is under their bowl, so overlap reads as
    /// age; outside the rim they only add the raised lip.
    fn apply(&self, direction: Vec3, sample: &mut Sample) {
        let cos = direction.dot(self.centre);
        if cos < (self.reach * 1.7).min(std::f32::consts::PI).cos() {
            return;
        }
        let x = cos.clamp(-1.0, 1.0).acos() / self.reach;
        let bowl = if x < 1.0 {
            x.max(self.flat).powi(2) - 1.0
        } else {
            0.0
        };
        let rim = 0.3 * (-((x - 1.0) / 0.22).powi(2)).exp();
        let inner = self.base + self.depth * (bowl + rim);
        let outer = sample.height + self.depth * rim;
        let weight = smoothstep(1.05, 0.8, x);
        sample.height = outer + (inner - outer) * weight;
        if x < 1.15 {
            sample.crater_floor = smoothstep(0.9, 0.6, x);
            sample.crater_rim = (-((x - 1.02) / 0.13).powi(2)).exp();
        }
    }
}

struct FaceInput {
    centre: Vec3,
    normal: Vec3,
    height: f32,
    low: f32,
    biome: f32,
    latitude: f32,
    crater_floor: f32,
    crater_rim: f32,
    concavity: f32,
}

/// FNV-1a over f32 bits.
#[derive(Clone, Copy)]
pub(crate) struct Digest(pub(crate) u64);

impl Default for Digest {
    fn default() -> Self {
        Self(0xcbf2_9ce4_8422_2325)
    }
}

impl Digest {
    pub(crate) fn floats<'a>(&mut self, values: impl Iterator<Item = &'a f32>) {
        for value in values {
            self.0 = (self.0 ^ u64::from(value.to_bits())).wrapping_mul(0x100_0000_01b3);
        }
    }
}

/// A geodesic sphere with `segments` facets per icosahedron edge:
/// `10 n^2 + 2` shared vertices and `20 n^2` faces, wound outward.
///
/// A vertex is keyed by its integer barycentric weights on the icosahedron
/// corners, so edge and corner vertices shared by two faces are found exactly
/// with no float comparison.
pub fn icosphere(segments: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let phi = (1.0 + 5.0f32.sqrt()) * 0.5;
    let corners = [
        Vec3::new(-1.0, phi, 0.0),
        Vec3::new(1.0, phi, 0.0),
        Vec3::new(-1.0, -phi, 0.0),
        Vec3::new(1.0, -phi, 0.0),
        Vec3::new(0.0, -1.0, phi),
        Vec3::new(0.0, 1.0, phi),
        Vec3::new(0.0, -1.0, -phi),
        Vec3::new(0.0, 1.0, -phi),
        Vec3::new(phi, 0.0, -1.0),
        Vec3::new(phi, 0.0, 1.0),
        Vec3::new(-phi, 0.0, -1.0),
        Vec3::new(-phi, 0.0, 1.0),
    ]
    .map(Vec3::normalize);
    let base: [[u32; 3]; 20] = [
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
    let n = segments.max(1);
    let mut lookup: HashMap<[u32; 6], u32> = HashMap::new();
    let mut points = Vec::with_capacity((10 * n * n + 2) as usize);
    let mut faces = Vec::with_capacity((20 * n * n) as usize);
    let mut vertex = |weights: [(u32, u32); 3], points: &mut Vec<Vec3>| -> u32 {
        let mut parts: Vec<(u32, u32)> = weights.into_iter().filter(|&(_, w)| w > 0).collect();
        parts.sort_unstable();
        let mut key = [u32::MAX; 6];
        for (slot, &(corner, weight)) in parts.iter().enumerate() {
            key[2 * slot] = corner;
            key[2 * slot + 1] = weight;
        }
        *lookup.entry(key).or_insert_with(|| {
            let point = parts.iter().fold(Vec3::ZERO, |sum, &(corner, weight)| {
                sum + corners[corner as usize] * weight as f32
            });
            points.push(point.normalize());
            (points.len() - 1) as u32
        })
    };
    for [a, b, c] in base {
        // Row i runs from corner a (i = 0) to edge b-c (i = n); column j
        // runs from b toward c.
        let mut rows: Vec<Vec<u32>> = Vec::with_capacity(n as usize + 1);
        for i in 0..=n {
            let row = (0..=i)
                .map(|j| vertex([(a, n - i), (b, i - j), (c, j)], &mut points))
                .collect();
            rows.push(row);
        }
        for i in 0..n as usize {
            for j in 0..=i {
                faces.push([rows[i][j], rows[i + 1][j], rows[i + 1][j + 1]]);
                if j < i {
                    faces.push([rows[i][j], rows[i + 1][j + 1], rows[i][j + 1]]);
                }
            }
        }
    }
    for face in &mut faces {
        let [a, b, c] = face.map(|v| points[v as usize]);
        if (b - a).cross(c - a).dot(a + b + c) < 0.0 {
            face.swap(1, 2);
        }
    }
    (points, faces)
}

/// The production shader's lattice hash (`planet_surface.wesl` `hash_cell`),
/// ported bit for bit so the candidate reads the same band warp.
fn hash_cell(cell: IVec3, seed: u32) -> f32 {
    let mut hash: u32 = 2_166_136_261 ^ seed;
    for component in [cell.x, cell.y, cell.z] {
        hash = (hash ^ (component.wrapping_add(65_536) as u32)).wrapping_mul(16_777_619);
        hash ^= hash >> 13;
    }
    hash = hash.wrapping_mul(2_654_435_761);
    hash ^= hash >> 16;
    (hash >> 8) as f32 * (1.0 / 16_777_216.0)
}

fn value_noise(point: Vec3, seed: u32) -> f32 {
    let base = point.floor();
    let cell = base.as_ivec3();
    let offset = point - base;
    let w = offset * offset * (Vec3::splat(3.0) - 2.0 * offset);
    let c = |dx, dy, dz| hash_cell(cell + IVec3::new(dx, dy, dz), seed);
    let x00 = lerp(c(0, 0, 0), c(1, 0, 0), w.x);
    let x10 = lerp(c(0, 1, 0), c(1, 1, 0), w.x);
    let x01 = lerp(c(0, 0, 1), c(1, 0, 1), w.x);
    let x11 = lerp(c(0, 1, 1), c(1, 1, 1), w.x);
    lerp(lerp(x00, x10, w.y), lerp(x01, x11, w.y), w.z)
}

fn shader_fbm(point: Vec3, seed: u32) -> f32 {
    let (mut total, mut amplitude, mut range, mut at) = (0.0, 1.0, 0.0, point);
    for octave in 0..WARP_OCTAVES {
        total += value_noise(at, seed.wrapping_add(octave)) * amplitude;
        range += amplitude;
        amplitude *= WARP_GAIN;
        at *= WARP_LACUNARITY;
    }
    total / range
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn sample(noise: &Perlin, p: Vec3) -> f32 {
    noise.get([f64::from(p.x), f64::from(p.y), f64::from(p.z)]) as f32
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Keep a height inside the relief band without the flat shelves a hard
/// clamp cuts: the last [`SOFT_EDGE`] at each end eases toward the bound.
fn soft_clamp(height: f32) -> f32 {
    let ease = |x: f32| {
        if x >= SOFT_EDGE {
            x
        } else {
            SOFT_EDGE * ((x - SOFT_EDGE) / SOFT_EDGE).exp()
        }
    };
    1.0 - ease(1.0 - ease(height))
}

/// Soft steps: flat treads with short risers, blended by `amount`.
fn terrace(x: f32, steps: f32, amount: f32) -> f32 {
    let s = x * steps;
    let k = s.floor();
    let stepped = (k + smoothstep(0.6, 1.0, s - k)) / steps;
    x + (stepped - x) * amount
}

fn srgb(r: f32, g: f32, b: f32) -> Vec3 {
    Color::srgb(r, g, b).to_linear().to_vec3()
}

/// Check bounds and determinism at each candidate's two seeds.
pub fn audit(recipes: &[(Recipe, u32)]) {
    for &(recipe, alternate) in recipes {
        let first = Field::new(recipe, Options { craters: true }).build();
        let again = Field::new(recipe, Options { craters: true }).build();
        assert_eq!(
            first.stats.digest,
            again.stats.digest,
            "{} seed {}: the same recipe built two different meshes",
            recipe.body.label(),
            recipe.seed
        );
        let other = Field::new(
            Recipe {
                seed: alternate,
                ..recipe
            },
            Options { craters: true },
        )
        .build();
        assert_ne!(
            first.stats.digest,
            other.stats.digest,
            "{}: seeds {} and {alternate} built the same mesh",
            recipe.body.label(),
            recipe.seed
        );
        for built in [&first, &other] {
            let s = built.stats;
            assert!(
                s.radius_max <= s.collider + 1e-4,
                "{}: a vertex at {} stands outside the collider at {}",
                recipe.body.label(),
                s.radius_max,
                s.collider
            );
            assert!(
                s.radius_min >= 2.0 - s.collider - 1e-4,
                "{}: a vertex at {} is below the relief floor",
                recipe.body.label(),
                s.radius_min
            );
            assert_eq!(s.faces, 20 * (s.segments * s.segments) as usize);
        }
        if recipe.body == BodyType::Barren {
            let bare = Field::new(recipe, Options { craters: false }).build();
            assert!(first.stats.craters > 0, "the barren world drew no craters");
            assert_ne!(bare.stats.digest, first.stats.digest);
        }
        let r_m = recipe.radius.get();
        for (label, built) in [("seed", &first), ("alternate", &other)] {
            let s = built.stats;
            println!(
                "{} {label} {}: {} segments, {} faces, facet {:.1} m, liquid {} faces {:.1}% of area, \
                 craters {}, steep {:.1}% of land, radius {:.4}..{:.4} (collider {:.4}; \
                 {:.1} m..{:.1} m from mean, collider +{:.1} m), {:.1} MB, digest {:016x}",
                recipe.body.label(),
                if label == "seed" {
                    recipe.seed
                } else {
                    alternate
                },
                s.segments,
                s.faces,
                s.facet_m,
                s.liquid_faces,
                100.0 * s.liquid_share,
                s.craters,
                100.0 * s.steep_share,
                s.radius_min,
                s.radius_max,
                s.collider,
                (s.radius_min - 1.0) * r_m,
                (s.radius_max - 1.0) * r_m,
                (s.collider - 1.0) * r_m,
                s.bytes as f32 / 1e6,
                s.digest
            );
        }
        if recipe.body.has_comparison() {
            println!(
                "  bands {}; repeat digest identical",
                Field::new(recipe, Options { craters: true })
                    .surface()
                    .summary()
            );
        } else {
            println!("  no current equivalent; flight proxy only; repeat digest identical");
        }
    }
}

/// Median and spread of building each candidate against the production
/// `PlanetVisual::build` at the subdivisions the game uses.
pub fn measure(recipes: &[(Recipe, u32)]) {
    use std::{hint::black_box, time::Instant};
    const SETS: usize = 7;
    let micros = |samples: &mut Vec<f64>| {
        samples.sort_by(f64::total_cmp);
        format!(
            "{:.0} [{:.0}..{:.0}]",
            samples[samples.len() / 2],
            samples[0],
            samples[samples.len() - 1]
        )
    };
    println!("median [min..max] milliseconds over {SETS} matched sets, one thread");
    for &(recipe, _) in recipes {
        let config = recipe.config(1.0);
        let subdivisions = planet_subdivisions(config.body_radius());
        let reference = if recipe.body.has_comparison() {
            recipe.body.fixture_type().name()
        } else {
            "Greenhouse size-matched proxy, cost only; no visual equivalent"
        };
        let (mut current, mut candidate) = (Vec::new(), Vec::new());
        let mut current_vertices = 0;
        let mut stats = Stats::default();
        for _ in 0..SETS {
            let start = Instant::now();
            let visual = black_box(PlanetVisual::build(&config, subdivisions));
            current.push(start.elapsed().as_secs_f64() * 1e3);
            current_vertices = visual.mesh.count_vertices();
            let start = Instant::now();
            let built = black_box(Field::new(recipe, Options { craters: true }).build());
            candidate.push(start.elapsed().as_secs_f64() * 1e3);
            stats = built.stats;
        }
        println!(
            "{} r {} m: PlanetVisual::build [{reference}] {} ms ({} subdivisions, {} vertices, {} faces) \
             | candidate {} ms ({} faces, {} primary vertices, {} liquid faces, {:.1} MB vertex data)",
            recipe.body.label(),
            recipe.radius.get(),
            micros(&mut current),
            subdivisions,
            current_vertices,
            20 * (subdivisions + 1) * (subdivisions + 1),
            micros(&mut candidate),
            stats.faces,
            stats.land_vertices,
            stats.liquid_faces,
            stats.bytes as f32 / 1e6
        );
    }
}
