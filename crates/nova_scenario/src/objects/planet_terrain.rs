//! Seeded landforms and face paint for the six planet types with ground.

use bevy::{asset::RenderAssetUsages, mesh::PrimitiveTopology, prelude::*};
use noise::{NoiseFn, Perlin};
use nova_gameplay::prelude::{unit_sphere_point, SeedStream};

use super::{planet_surface::prelude::*, planet_type::prelude::*};

const LAVA_CRUST_RING: f32 = 0.05;

pub(super) struct Terrain<'a> {
    surface: &'a PlanetSurface,
    base: PlanetShapeNoise,
    radius_m: f32,
    liquid: Option<f32>,
    floor: f32,
    ridge: Perlin,
    valley: Perlin,
    tone: Perlin,
    region: Perlin,
    craters: Vec<Crater>,
}

#[derive(Clone, Copy)]
struct Sample {
    height: f32,
    biome: f32,
    latitude: f32,
    crater_floor: f32,
    crater_rim: f32,
}

struct Crater {
    centre: Vec3,
    reach: f32,
    outer_cos: f32,
    depth: f32,
    base: f32,
    flat: f32,
}

impl Terrain<'_> {
    pub(super) fn mesh(config: &PlanetConfig, surface: &PlanetSurface, subdivisions: u32) -> Mesh {
        let level = match config.planet_type {
            PlanetType::Temperate => surface.sea_level,
            PlanetType::Volcanic => Some(
                config
                    .sea_level
                    .unwrap_or_else(|| surface.bands[1].floor - LAVA_CRUST_RING),
            ),
            PlanetType::BarrenRock
            | PlanetType::DustWorld
            | PlanetType::IceWorld
            | PlanetType::Greenhouse => None,
            PlanetType::GasGiant => unreachable!("a gas giant draws clouds, not terrain"),
        };
        let liquid = level.filter(|level| *level > 0.0);
        let seed = surface.shape_seed ^ 0x51a7_e0f1;
        let mut terrain = Terrain {
            surface,
            base: PlanetShapeNoise::new(surface.shape_seed),
            radius_m: config.radius.get(),
            liquid,
            // Dry types retain the authored spherical floor without gaining a
            // new liquid. Water and lava draw that floor as a visible surface.
            floor: if liquid.is_none() {
                surface.sea_level.unwrap_or(0.0)
            } else {
                0.0
            },
            ridge: Perlin::new(seed),
            valley: Perlin::new(seed ^ 0x0bad_5eed),
            tone: Perlin::new(seed ^ 0x7013_c0de),
            region: Perlin::new(seed ^ 0x2e61_0a11),
            craters: Vec::new(),
        };
        if config.planet_type == PlanetType::BarrenRock {
            terrain.craters = terrain.seed_craters();
        }
        terrain.build(subdivisions)
    }

    fn radius(&self, height: f32) -> f32 {
        1.0 - self.surface.relief + 2.0 * self.surface.relief * height
    }

    fn biome(&self, direction: Vec3) -> (f32, f32) {
        let warp = warp_field(
            direction * self.surface.detail.warp_frequency,
            self.surface.shape_seed % 4096 + 97,
        );
        (
            (self.base.height01(direction) + self.surface.detail.warp * warp).clamp(0.0, 1.0),
            (direction.y.abs() + 0.06 * warp).clamp(0.0, 1.0),
        )
    }

    fn sample(&self, direction: Vec3) -> Sample {
        let (biome, latitude) = self.biome(direction);
        let mut point = Sample {
            height: self.landform(direction, biome),
            biome,
            latitude,
            crater_floor: 0.0,
            crater_rim: 0.0,
        };
        for crater in &self.craters {
            crater.apply(direction, &mut point);
        }
        let softened = soft_clamp(point.height);
        // Easing the relief bounds must not move ground across an authored
        // sea. This matters for shallow seas and levels near the top.
        point.height = if self
            .liquid
            .is_some_and(|level| (point.height < level) != (softened < level))
        {
            point.height.clamp(0.0, 1.0)
        } else {
            softened.max(self.floor)
        };
        // A flat basin belongs to the band at its exposed height, not to the
        // buried terrain. In particular a level of 1 covers the whole body.
        point.biome = point.biome.max(self.floor);
        point
    }

    fn landform(&self, direction: Vec3, biome: f32) -> f32 {
        match self.surface.planet_type {
            PlanetType::Temperate => {
                let level = self.liquid.unwrap_or(0.0);
                if biome < level || level == 1.0 {
                    let depth = (level - biome) / level;
                    let shelf =
                        0.22 * (depth / 0.12).min(1.0) + 0.78 * smoothstep(0.1, 0.55, depth);
                    return level * (1.0 - 0.92 * shelf);
                }
                let t = (biome - level) / (1.0 - level);
                let base = 0.55 * (0.25 * t + 0.75 * t.powf(1.35));
                let mountains = smoothstep(0.2, 0.65, t);
                let ridge = self.ridged(direction);
                let high = base + 0.5 * ridge * ridge * mountains;
                let valley =
                    0.22 * self.line(direction, 0.0) * smoothstep(0.06, 0.2, t) * (1.0 - mountains);
                level + (1.0 - level) * (high - valley).clamp(0.6 * base, 1.0)
            }
            PlanetType::Volcanic => {
                let level = self.liquid.unwrap_or(0.0);
                if biome < level || level == 1.0 {
                    let depth = (level - biome) / level;
                    return level - level * (0.08 * (depth / 0.1).min(1.0) + 0.5 * depth);
                }
                let t = (biome - level) / (1.0 - level);
                let base = 0.6 * (0.3 * t + 0.7 * t.powf(1.2));
                let mountains = smoothstep(0.3, 0.75, t);
                let ridge = self.ridged(direction);
                let high = terrace(base + 0.4 * ridge * ridge * mountains, 7.0, 0.45);
                let region = smoothstep(-0.15, 0.2, noise(&self.region, direction * 1.6));
                let reach = 1.0 - smoothstep(0.1, 0.38, t);
                let cut = smoothstep(0.45, 0.75, self.line(direction, 31.0) * reach * region);
                level + (1.0 - level) * lerp(high, -0.06, cut).min(1.0)
            }
            PlanetType::BarrenRock => {
                let highland = smoothstep(0.5, 0.85, biome);
                let ridge = self.ridged(direction);
                let height = biome.powf(1.1) + (0.18 * ridge * ridge - 0.09) * highland;
                terrace(height, 6.0, 0.4 * smoothstep(0.45, 0.7, biome))
            }
            PlanetType::IceWorld => {
                let glacier = smoothstep(0.43, 0.68, biome);
                let shelves = terrace(0.42 + 0.49 * glacier, 6.0, 0.68);
                shelves - (0.32 + glacier * 0.13) * self.glacial_rift(direction)
                    + 0.055 * self.ridged(direction) * glacier
            }
            PlanetType::DustWorld => {
                let mesa = smoothstep(0.51, 0.70, biome);
                let warp = noise(&self.region, direction * 2.6);
                let wind = Vec3::new(0.73, 0.54, 0.42).normalize();
                let phase = (direction.dot(wind) * 13.0 + warp * 1.65).rem_euclid(1.0);
                let dune = smoothstep(0.03, 0.79, phase) * (1.0 - smoothstep(0.79, 1.0, phase));
                let field = smoothstep(-0.4, 0.2, noise(&self.tone, direction * 2.1));
                let sand = 0.23 + 0.21 * dune * field + 0.14 * biome;
                lerp(sand, terrace(0.56 + 0.42 * biome, 7.0, 0.72), mesa)
            }
            PlanetType::Greenhouse => biome,
            PlanetType::GasGiant => unreachable!("a gas giant draws clouds, not terrain"),
        }
    }

    fn glacial_rift(&self, direction: Vec3) -> f32 {
        let main = self.line(direction, 22.0);
        let tributaries = self.line(direction * 1.5, 39.0);
        let reach = smoothstep(-0.1, 0.36, noise(&self.region, direction * 1.9));
        main.max(0.85 * reach * tributaries)
    }

    fn ridged(&self, direction: Vec3) -> f32 {
        let p = direction * (self.radius_m / 260.0);
        let bend = offsets(&self.ridge, p * 0.5) * 0.7;
        let a = p + bend;
        let ridge = |frequency| (1.0 - noise(&self.ridge, a * frequency).abs()).powi(2);
        (ridge(1.0) + 0.45 * ridge(2.07) + 0.2025 * ridge(2.07 * 2.07)) / 1.6525
    }

    fn line(&self, direction: Vec3, offset: f32) -> f32 {
        let p = direction * (self.radius_m / 420.0) + Vec3::splat(offset);
        let bend = offsets(&self.valley, p * 0.6) * 0.55;
        let width = 25.0 / 420.0 * 1.3;
        1.0 - smoothstep(0.35 * width, width, noise(&self.valley, p + bend).abs())
    }

    fn seed_craters(&self) -> Vec<Crater> {
        let mut stream = SeedStream::new(self.surface.shape_seed ^ 0xc4a7_e125);
        // A bowl smaller than three production facets reads as a star. Do
        // not grow the crater budget once the sphere stops gaining facets.
        let smallest = 3.4 * PLANET_FACET_TARGET.get();
        let largest = 0.3 * self.radius_m;
        if largest <= smallest {
            return Vec::new();
        }
        let wanted = (55.0 * self.radius_m / 600.0).round().min(132.0) as usize;
        let span_m = 2.0 * self.surface.relief * self.radius_m;
        let mut craters = Vec::with_capacity(wanted);
        for _ in 0..wanted * 12 {
            if craters.len() == wanted {
                break;
            }
            let centre = unit_sphere_point(stream.next_u32());
            let size = stream.unit().powf(2.4);
            let roll = stream.unit();
            let flat = stream.unit();
            let depth = stream.unit();
            let (biome, _) = self.biome(centre);
            let cluster = 0.5 + 0.5 * noise(&self.region, centre * 1.7);
            if roll > 0.15 + 0.85 * smoothstep(0.2, 0.55, biome) * cluster {
                continue;
            }
            let reach_m = smallest * (largest / smallest).powf(size);
            let reach = reach_m / self.radius_m;
            craters.push(Crater {
                centre,
                reach,
                outer_cos: (reach * 1.7).cos(),
                depth: (reach_m * (0.22 - 0.09 * size) * (0.8 + 0.4 * depth) / span_m).min(1.0),
                base: self.landform(centre, biome),
                flat: 0.25 + 0.3 * size + 0.1 * flat,
            });
        }
        craters
    }

    fn band(&self, biome: f32, latitude: f32) -> usize {
        self.surface
            .bands
            .iter()
            .rposition(|band| biome >= band.floor && latitude >= band.latitude_floor)
            .expect("every planet type starts with a ground band")
    }

    fn band_color(&self, band: usize) -> Vec3 {
        self.surface.bands[band].color.to_vec3()
    }

    fn build(&self, subdivisions: u32) -> Mesh {
        let sphere = Sphere::new(1.0)
            .mesh()
            .ico(subdivisions.clamp(1, PLANET_SUBDIVISIONS_MAX))
            .expect("a planet sphere at the production cap fits Bevy's vertex limit");
        let directions: Vec<_> = sphere
            .attribute(Mesh::ATTRIBUTE_POSITION)
            .and_then(|values| values.as_float3())
            .expect("planet sphere positions")
            .iter()
            .map(|&p| Vec3::from_array(p).normalize())
            .collect();
        let indices: Vec<_> = sphere
            .indices()
            .expect("indexed planet sphere")
            .iter()
            .collect();
        let samples: Vec<_> = directions.iter().map(|&d| self.sample(d)).collect();
        let points: Vec<_> = directions
            .iter()
            .zip(&samples)
            .map(|(&d, sample)| d * self.radius(sample.height))
            .collect();

        let (triangles, _) = indices.as_chunks::<3>();
        let coast_vertices = self.liquid.map_or(0, |level| {
            triangles
                .iter()
                .filter(|face| {
                    face.iter().any(|&i| samples[i].height < level)
                        && face.iter().any(|&i| samples[i].height > level)
                })
                .count()
                * 3
        });
        let mut vertices = Facets::new(indices.len() + coast_vertices);
        for &indices in triangles {
            let [a, b, c] = indices.map(|i| points[i]);
            let dirs = indices.map(|i| directions[i]);
            let [sa, sb, sc] = indices.map(|i| samples[i]);
            let height = (sa.height + sb.height + sc.height) / 3.0;
            let low = sa.height.min(sb.height).min(sc.height);
            let high = sa.height.max(sb.height).max(sc.height);
            let biome = (sa.biome + sb.biome + sc.biome) / 3.0;
            let latitude = (sa.latitude + sb.latitude + sc.latitude) / 3.0;
            let band = self.band(biome, latitude);
            if let Some(level) = self.liquid.filter(|level| low < *level || *level == 1.0) {
                let depth = (level - height).max(0.0) * (2.0 * self.surface.relief * self.radius_m);
                let color = self.liquid_color(depth, band);
                vertices.push(dirs.map(|d| d * self.radius(level)), dirs, color);
                // Only coast triangles need both faces. Skip buried terrain.
                if high <= level {
                    continue;
                }
            }
            let centre = (dirs[0] + dirs[1] + dirs[2]).normalize();
            let normal = (b - a).cross(c - a).normalize_or(centre);
            let face = Face {
                centre,
                steep: normal.dot(centre) < 0.94,
                height,
                low,
                biome,
                latitude,
                band,
                crater_floor: (sa.crater_floor + sb.crater_floor + sc.crater_floor) / 3.0,
                crater_rim: (sa.crater_rim + sb.crater_rim + sc.crater_rim) / 3.0,
            };
            vertices.push([a, b, c], [normal; 3], self.paint(&face));
        }
        vertices.mesh()
    }

    fn paint(&self, face: &Face) -> Vec4 {
        let cap = self.surface.bands.len() - 1;
        let steep = face.steep;
        let mut band = face.band;
        let mut color = self.band_color(band);
        match self.surface.planet_type {
            PlanetType::Temperate => {
                if let Some(level) = self.liquid.filter(|_| band != cap) {
                    if face.height < level {
                        color *= 0.8;
                    } else if face.low < level + 0.025 {
                        band = 1;
                        color = self.band_color(band);
                    } else if face.height > level + (1.0 - level) * 0.74 {
                        band = cap;
                        color = self.band_color(band);
                    } else if steep && face.height > level + 0.06 {
                        band = 4;
                        color = self.band_color(band) * 0.95;
                    }
                }
            }
            PlanetType::Volcanic => {
                // Below the liquid only crust can show, not a second lava layer.
                if band == 0 {
                    band = 1;
                    color = self.band_color(band) * 0.55;
                } else if steep {
                    color *= 0.82;
                }
            }
            PlanetType::BarrenRock => {
                color *= 1.0 - 0.28 * face.crater_floor;
                color = color.lerp(self.band_color(cap), 0.5 * face.crater_rim);
                if steep {
                    color *= 0.9;
                }
            }
            PlanetType::IceWorld => {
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
            }
            PlanetType::DustWorld => {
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
                // The authored dust palette still supplies the seeded frost cap.
                if band == cap {
                    color = self.band_color(cap);
                }
            }
            PlanetType::Greenhouse => {}
            PlanetType::GasGiant => unreachable!("a gas giant draws clouds, not terrain"),
        }
        if matches!(
            self.surface.planet_type,
            PlanetType::Temperate | PlanetType::Volcanic | PlanetType::BarrenRock
        ) {
            let p = face.centre * (self.radius_m / 300.0);
            let tone =
                noise(&self.tone, p) + 0.5 * noise(&self.tone, p * 2.3 + Vec3::new(3.1, 0.0, 0.0));
            color *= if tone < -0.28 {
                0.9
            } else if tone > 0.20 {
                1.07
            } else {
                1.0
            };
        }
        // Negative alpha is terrain roughness; the shader restores opaque alpha.
        color.extend(-self.surface.bands[band].roughness)
    }

    fn liquid_color(&self, depth_m: f32, band: usize) -> Vec4 {
        // The shader reads water depth at 0..1, ice at 2, and lava at 3..4.
        let tint = self.band_color(0);
        let (steps, colors, tag) = if self.surface.planet_type == PlanetType::Temperate {
            if band == self.surface.bands.len() - 1 {
                return self.band_color(band).extend(2.0);
            }
            (
                [0.6, 2.5, 8.0],
                [
                    srgb(0.52, 0.76, 0.74),
                    srgb(0.18, 0.50, 0.56),
                    tint.lerp(srgb(0.10, 0.36, 0.46), 0.5),
                    tint,
                ],
                0.0,
            )
        } else {
            (
                [1.0, 3.0, 7.0],
                [
                    srgb(0.40, 0.06, 0.03),
                    tint * 0.7,
                    tint,
                    srgb(1.0, 0.66, 0.20),
                ],
                3.0,
            )
        };
        let step = steps
            .iter()
            .filter(|&&threshold| depth_m >= threshold)
            .count();
        colors[step].extend(tag + step as f32 / 3.0)
    }
}

struct Face {
    centre: Vec3,
    steep: bool,
    height: f32,
    low: f32,
    biome: f32,
    latitude: f32,
    band: usize,
    crater_floor: f32,
    crater_rim: f32,
}

struct Facets {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
}

impl Facets {
    fn new(vertices: usize) -> Self {
        Self {
            positions: Vec::with_capacity(vertices),
            normals: Vec::with_capacity(vertices),
            colors: Vec::with_capacity(vertices),
        }
    }

    fn push(&mut self, positions: [Vec3; 3], normals: [Vec3; 3], color: Vec4) {
        self.positions.extend(positions.map(|p| p.to_array()));
        self.normals.extend(normals.map(|n| n.to_array()));
        self.colors.extend([color.to_array(); 3]);
    }

    fn mesh(self) -> Mesh {
        let mut mesh = Mesh::new(
            PrimitiveTopology::TriangleList,
            RenderAssetUsages::RENDER_WORLD,
        );
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, self.positions);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, self.normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, self.colors);
        mesh
    }
}

impl Crater {
    fn apply(&self, direction: Vec3, point: &mut Sample) {
        let cosine = direction.dot(self.centre);
        if cosine < self.outer_cos {
            return;
        }
        let x = cosine.clamp(-1.0, 1.0).acos() / self.reach;
        let bowl = if x < 1.0 {
            x.max(self.flat).powi(2) - 1.0
        } else {
            0.0
        };
        let rim = 0.3 * (-((x - 1.0) / 0.22).powi(2)).exp();
        point.height = lerp(
            point.height + self.depth * rim,
            self.base + self.depth * (bowl + rim),
            smoothstep(1.05, 0.8, x),
        );
        if x < 1.15 {
            point.crater_floor = smoothstep(0.9, 0.6, x);
            point.crater_rim = (-((x - 1.02) / 0.13).powi(2)).exp();
        }
    }
}

fn offsets(field: &Perlin, p: Vec3) -> Vec3 {
    Vec3::new(
        noise(field, p + Vec3::X * 17.0),
        noise(field, p + Vec3::Y * 5.0),
        noise(field, p + Vec3::Z * 41.0),
    )
}

fn noise(field: &Perlin, p: Vec3) -> f32 {
    field.get(p.to_array().map(f64::from)) as f32
}

fn hash_cell(cell: IVec3, seed: u32) -> f32 {
    let mut hash = 2_166_136_261_u32 ^ seed;
    for component in cell.to_array() {
        hash = (hash ^ component.wrapping_add(65_536) as u32).wrapping_mul(16_777_619);
        hash ^= hash >> 13;
    }
    hash = hash.wrapping_mul(2_654_435_761);
    hash ^= hash >> 16;
    (hash >> 8) as f32 / 16_777_216.0
}

fn value_noise(p: Vec3, seed: u32) -> f32 {
    let base = p.floor();
    let cell = base.as_ivec3();
    let f = p - base;
    let w = f * f * (Vec3::splat(3.0) - 2.0 * f);
    let edge = |y, z| {
        let c = cell + IVec3::new(0, y, z);
        lerp(hash_cell(c, seed), hash_cell(c + IVec3::X, seed), w.x)
    };
    lerp(
        lerp(edge(0, 0), edge(1, 0), w.y),
        lerp(edge(0, 1), edge(1, 1), w.y),
        w.z,
    )
}

fn warp_field(p: Vec3, seed: u32) -> f32 {
    let sum = value_noise(p, seed)
        + 0.5 * value_noise(p * 2.17, seed + 1)
        + 0.25 * value_noise(p * (2.17 * 2.17), seed + 2);
    2.0 * sum / 1.75 - 1.0
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn soft_clamp(height: f32) -> f32 {
    const EDGE: f32 = 0.1;
    if height < EDGE {
        EDGE * (height / EDGE - 1.0).exp()
    } else if height > 1.0 - EDGE {
        1.0 - EDGE * ((1.0 - height) / EDGE - 1.0).exp()
    } else {
        height
    }
}

fn terrace(height: f32, steps: f32, amount: f32) -> f32 {
    let step = height * steps;
    let floor = step.floor();
    lerp(
        height,
        (floor + smoothstep(0.6, 1.0, step - floor)) / steps,
        amount,
    )
}

fn srgb(r: f32, g: f32, b: f32) -> Vec3 {
    Color::srgb(r, g, b).to_linear().to_vec3()
}
