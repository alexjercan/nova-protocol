//! Cutting a rock: the layered solid under its facets, and the surface a carve
//! leaves of it.
//!
//! A rock is drawn as flat facets ([`AsteroidBody`]). This module fills the
//! volume under those facets with tetrahedra and cuts holes out of them, so a
//! carved rock is the SAME faceted rock with holes in it: a facet no crater
//! touches keeps its exact corners, and a hole may be a dent, a tunnel, an
//! undercut or a cut through the middle.
//!
//! # The lattice
//!
//! Every surface point is a COLUMN that runs from the facet to the centre. The
//! columns are cut into layers, so a face makes a stack of prisms and each
//! prism makes three tetrahedra. Columns converge, so once the cells shrink to
//! about half the size they had at the surface, a band of layers ends and the
//! next one uses the columns of the next coarser icosphere. The surface itself
//! starts one level FINER than the facets, each facet split in four in its own
//! plane, so a round's crater has corners to be cut from.
//!
//! The lattice is never stored. A node is a band, a layer and a column, and
//! its place is the column's surface point times the layer's factor.
//!
//! # The cut
//!
//! A node is void when the hollow of a [`DamageMark`] or of a mining pulse
//! holds it, or when the carve field lost it to anything else: a piece that
//! came off, or what a v0.19.0 save had mined. The hole's wall is the zero
//! of that measure in each tetrahedron. A node close to the wall is moved onto
//! it, which is what keeps slivers out of the drawn facets.
//!
//! [`AsteroidBody::cut`] is PURE: the same body, marks and field give the same
//! triangles in the same order on any thread. A Load depends on it.

use std::sync::OnceLock;

use bevy::{platform::collections::HashMap, prelude::*};
use nova_gameplay::prelude::{DamageMark, SignedField};

use super::asteroid_body::{hash_signed, AsteroidBody, Grid};

/// The finest facet level a rock is drawn at. The lattice starts one finer.
pub(super) const FACET_LEVEL_MAX: usize = 5;

/// Mean edge of the unit icosahedron, and twice the mean edge of every level's
/// next finer one.
const BASE_EDGE: f32 = 1.1;

/// Layer thickness in cell edges.
const LAYER_DEPTH: f32 = 0.8;

/// The most of its depth one layer may span. It binds only near the centre,
/// where the cells are as wide as they are deep.
const LAYER_MAX: f32 = 0.5;

/// A band ends when the next coarser level's cells are at most this many
/// surface cells wide.
const COARSEN_AT: f32 = 1.25;

/// A node this close to the wall, as a fraction of the lattice edge that
/// crosses it, is moved onto the wall.
const SNAP: f32 = 0.3;

/// A hollow's planes and corners, in its mark's radius: an icosahedron with the
/// volume of the mark's sphere.
const HOLLOW_DEPTH: f32 = 0.939;
const HOLLOW_REACH: f32 = 1.182;

/// The unit normals of an icosahedron's planes, up to sign and turn.
const PLANE_CUBE: f32 = 0.577_350_3;
const PLANE_LONG: f32 = 0.934_172_4;
const PLANE_SHORT: f32 = 0.356_822_1;

/// How far past a crater's edge its raised rim reaches, in crater radii.
const RIM_REACH: f32 = 1.75;

/// Rim height as a fraction of the crater's depth, and where and how wide it
/// sits in crater radii.
const RIM_HEIGHT: f32 = 0.24;
const RIM_AT: f32 = 1.02;
const RIM_WIDTH: f32 = 0.26;

/// The tallest rim, WORLD units.
const RIM_MAX: f32 = 0.35;

/// Where the burnt ring round a crater sits and how wide it is, in crater
/// radii.
const SCORCH_AT: f32 = 1.15;
const SCORCH_WIDTH: f32 = 0.22;

/// One icosphere level: its unit points, its faces and what refining it made.
///
/// The points of every coarser level come first and keep their index, and the
/// four children of face `i` are faces `4 * i ..`, the middle one last.
pub(super) struct Topology {
    pub(super) points: Vec<Vec3>,
    pub(super) faces: Vec<[u32; 3]>,
    /// How many points the next coarser level has. Zero at level 0.
    coarse: usize,
    /// The two coarser points each point past `coarse` sits between.
    pub(super) parents: Vec<[u32; 2]>,
    /// Every edge once, low index first.
    edges: Vec<[u32; 2]>,
    grid: Grid,
}

/// The icosphere of `level`, built once per process.
pub(super) fn topology(level: usize) -> &'static Topology {
    static LEVELS: [OnceLock<Topology>; FACET_LEVEL_MAX + 2] =
        [const { OnceLock::new() }; FACET_LEVEL_MAX + 2];
    LEVELS[level].get_or_init(|| {
        let (points, faces, parents, coarse) = if level == 0 {
            let (points, faces) = icosahedron();
            (points, faces, Vec::new(), 0)
        } else {
            refine(topology(level - 1))
        };
        let edges = faces
            .iter()
            .flat_map(|&[a, b, c]| [[a, b], [b, c], [c, a]])
            // Two faces share an edge and walk it in opposite directions.
            .filter(|[a, b]| a < b)
            .collect();
        let grid = Grid::new(&points, (2.0 * edge_of(level)).max(0.05));
        Topology {
            points,
            faces,
            coarse,
            parents,
            edges,
            grid,
        }
    })
}

/// Mean edge of a level on the unit sphere.
fn edge_of(level: usize) -> f32 {
    BASE_EDGE / (1u32 << level) as f32
}

fn icosahedron() -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let t = (1.0 + 5f32.sqrt()) / 2.0;
    let points = [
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
    let faces = vec![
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
    (points, faces)
}

#[expect(clippy::type_complexity, reason = "the parts of one Topology")]
fn refine(coarse: &Topology) -> (Vec<Vec3>, Vec<[u32; 3]>, Vec<[u32; 2]>, usize) {
    let mut points = coarse.points.clone();
    let mut parents = Vec::new();
    let mut faces = Vec::with_capacity(coarse.faces.len() * 4);
    // Lookups only, never iterated: the face order alone fixes the indices.
    let mut middles: HashMap<(u32, u32), u32> = HashMap::default();
    let mut split = |a: u32, b: u32, points: &mut Vec<Vec3>| -> u32 {
        *middles.entry((a.min(b), a.max(b))).or_insert_with(|| {
            points.push((points[a as usize] + points[b as usize]).normalize());
            parents.push([a.min(b), a.max(b)]);
            points.len() as u32 - 1
        })
    };
    for &[a, b, c] in &coarse.faces {
        let ab = split(a, b, &mut points);
        let bc = split(b, c, &mut points);
        let ca = split(c, a, &mut points);
        faces.extend([[a, ab, ca], [b, bc, ab], [c, ca, bc], [ab, bc, ca]]);
    }
    (points, faces, parents, coarse.points.len())
}

/// The face of `level` the unit-sphere `direction` passes through.
pub(super) fn face_towards(level: usize, direction: Vec3) -> usize {
    let base = topology(0);
    let mut face = (0..base.faces.len())
        .max_by(|&i, &j| {
            let along = |face: usize| -> f32 {
                base.faces[face]
                    .iter()
                    .map(|&v| base.points[v as usize].dot(direction))
                    .sum()
            };
            along(i).total_cmp(&along(j))
        })
        .expect("an icosahedron has faces");
    for finer in 1..=level {
        let topology = topology(finer);
        let [ab, bc, ca] = topology.faces[4 * face + 3].map(|v| topology.points[v as usize]);
        // The middle child's walls are the corner children's: a direction past
        // one of them is in that corner.
        let child = if ca.cross(ab).dot(direction) < 0.0 {
            0
        } else if ab.cross(bc).dot(direction) < 0.0 {
            1
        } else if bc.cross(ca).dot(direction) < 0.0 {
            2
        } else {
            3
        };
        face = 4 * face + child;
    }
    face
}

/// A run of layers that share one icosphere level.
#[derive(Debug)]
pub(super) struct Band {
    level: usize,
    /// The band's first node.
    offset: usize,
    /// How far out each layer sits, as a fraction of its column. Descending.
    factors: Vec<f32>,
}

/// The bands under a rock whose facets are `facet_level`, outermost first.
pub(super) fn bands(facet_level: usize) -> Vec<Band> {
    let surface_cell = edge_of(facet_level + 1);
    let mut bands = Vec::new();
    let mut offset = 0;
    let mut factor = 1.0;
    for level in (0..=facet_level + 1).rev() {
        let step = 1.0 - (LAYER_DEPTH * edge_of(level)).min(LAYER_MAX);
        // A coarser level's cells are twice as wide; the last band runs until
        // its own cells are as small as the ones the others stopped at.
        let stop = COARSEN_AT * surface_cell / if level > 0 { 2.0 } else { 1.0 } / edge_of(level);
        let mut factors = vec![factor];
        while factor > stop {
            factor *= step;
            factors.push(factor);
        }
        factor *= step;
        let nodes = factors.len() * topology(level).points.len();
        bands.push(Band {
            level,
            offset,
            factors,
        });
        offset += nodes;
    }
    bands
}

/// A closed triangle surface, in the rock's unit space.
///
/// Every vertex is a place of its own, and they stand in the order the
/// triangles first use them: the form a trimesh collider keeps, so a surface
/// read back from one is the same surface.
#[derive(Clone, Debug, Default)]
pub(super) struct CutSurface {
    pub(super) vertices: Vec<Vec3>,
    pub(super) triangles: Vec<[u32; 3]>,
    /// How many of the triangles are the rock's skin. They come first; the
    /// rest are the walls of holes.
    pub(super) skin: usize,
}

impl CutSurface {
    /// The volume the surface encloses.
    pub(super) fn volume(&self) -> f32 {
        let sum: f64 = self
            .triangles
            .iter()
            .map(|triangle| {
                let [a, b, c] = triangle.map(|v| self.vertices[v as usize].as_dvec3());
                a.dot(b.cross(c))
            })
            .sum();
        (sum / 6.0) as f32
    }

    /// The mean of its vertices.
    pub(super) fn centre(&self) -> Vec3 {
        self.vertices.iter().sum::<Vec3>() / self.vertices.len().max(1) as f32
    }

    /// How far it reaches from the origin.
    pub(super) fn reach(&self) -> f32 {
        self.vertices
            .iter()
            .map(|vertex| vertex.length())
            .fold(0.0, f32::max)
    }
}

/// What a carve leaves of a rock.
#[derive(Debug, Default)]
pub(super) struct CutRock {
    /// The rock itself. No triangles when nothing is left of it.
    pub(super) rock: CutSurface,
    /// The pieces this cut freed.
    pub(super) pieces: Vec<CutSurface>,
}

/// What takes material: the hollows, and what the field lost to anything else.
struct Removed<'a> {
    hollows: Vec<Hollow>,
    /// The field with every corner a hollow explains put back, beside the
    /// pristine one. `None` when the hollows explain everything.
    lost: Option<(SignedField, &'a SignedField)>,
}

impl Removed<'_> {
    /// How deep in the void no hollow explains `at` is; negative in rock.
    ///
    /// The pristine field itself is empty past the rock's surface, so a point
    /// counts as lost only when the field is emptier there than it was.
    fn lost_at(&self, at: Vec3) -> f32 {
        self.lost
            .as_ref()
            .map_or(f32::NEG_INFINITY, |(lost, pristine)| {
                let now = lost.value_at(at);
                now.min(now - pristine.value_at(at) - 0.25 * lost.cell_size())
            })
    }

    /// How deep in a hole `at` is; negative in rock.
    fn at(&self, at: Vec3) -> f32 {
        self.hollows
            .iter()
            .map(|hollow| hollow.at(at))
            .fold(self.lost_at(at), f32::max)
    }
}

/// The hole one mark or pulse leaves: a many-sided hollow of its sphere's
/// volume.
///
/// Broken rock breaks in planes, like the rock's own facets; a ball reads as
/// drilled. Each mark's planes are turned its own way.
struct Hollow {
    at: Vec3,
    /// From the middle to each plane.
    depth: f32,
    /// From the middle to the furthest corner.
    reach: f32,
    turn: Quat,
}

impl Hollow {
    fn of(mark: &DamageMark) -> Self {
        let seed = mark.at.to_array().into_iter().fold(0, |hash: u32, x| {
            (hash ^ x.to_bits()).wrapping_mul(0x0100_0193)
        });
        let roll = |index| hash_signed(seed, index);
        Self {
            at: mark.at,
            depth: HOLLOW_DEPTH * mark.radius,
            reach: HOLLOW_REACH * mark.radius,
            turn: Quat::from_xyzw(roll(0), roll(1), roll(2), roll(3) + 1e-3).normalize(),
        }
    }

    /// How deep in the hole a point is.
    fn at(&self, at: Vec3) -> f32 {
        let from = self.turn * (at - self.at);
        // An icosahedron's planes come in pairs, along a dodecahedron's
        // corners: the cube's, and three rectangles'.
        let from = from.abs();
        let (long, short) = (PLANE_LONG, PLANE_SHORT);
        let along = ((from.x + from.y + from.z) * PLANE_CUBE)
            .max(from.y * short + from.z * long)
            .max(from.x * short + from.y * long)
            .max(from.z * short + from.x * long);
        self.depth - along
    }
}

/// A stretch of solid layers in one column.
#[derive(Clone, Copy)]
struct Run {
    first: u16,
    last: u16,
}

/// What craters do to the skin, per surface column.
pub(super) struct Rims {
    /// How far it is raised, unit space.
    pub(super) lift: Vec<f32>,
    /// How burnt it is, 0 to 1.
    pub(super) scorch: Vec<f32>,
}

/// The state of one cut.
struct Cutter<'a> {
    body: &'a AsteroidBody,
    removed: Removed<'a>,
    /// Depth in a hole per node, `-inf` where nothing asked.
    depth: Vec<f32>,
    void: Vec<bool>,
    /// First and last layer asked about, per band and column.
    asked: Vec<Vec<(u16, u16)>>,
    /// How far each surface column is raised by a crater's rim, unit space.
    lift: Vec<f32>,
    /// Per node moved onto the wall: how far, towards which node. The others
    /// are infinitely far.
    snapped: Vec<(f32, u32)>,
}

impl AsteroidBody {
    /// Cut `marks`, the mining spheres `dug`, and whatever else `field` lost
    /// against the pristine one, out of the rock.
    ///
    /// A piece the cut frees leaves `field` too, so the next cut does not free
    /// it again. One too small for the field's grid to forget is dropped
    /// without being reported.
    pub(super) fn cut(
        &self,
        marks: &[DamageMark],
        dug: &[DamageMark],
        field: &mut SignedField,
    ) -> CutRock {
        let mut cutter = Cutter::new(self, marks, dug, field);
        cutter.carve(field);
        cutter.snap();
        cutter.assemble(field)
    }

    /// What every crater that breaks the surface does to the skin round it.
    pub(super) fn rims(&self, marks: &[DamageMark]) -> Rims {
        let mut rims = Rims {
            lift: vec![0.0; self.surface.len()],
            scorch: vec![0.0; self.surface.len()],
        };
        let tallest = RIM_MAX / self.scale;
        for mark in marks {
            let Some(direction) = mark.at.try_normalize() else {
                continue;
            };
            let (_, surface) = self.surface_towards(direction);
            // How far the sphere's middle sits under the surface.
            let below = surface - mark.at.length();
            if below.abs() >= mark.radius {
                continue;
            }
            let radius = (mark.radius * mark.radius - below * below).sqrt();
            let height = (RIM_HEIGHT * radius.min(mark.radius + below)).min(tallest);
            let anchor = direction * surface;
            Cutter::walk(
                self,
                anchor,
                radius * RIM_REACH,
                true,
                |_, _, column, at| {
                    let x = at.distance(anchor) / radius;
                    let ring = |at: f32, width: f32| (-((x - at) / width).powi(2)).exp();
                    let raised = ring(RIM_AT, RIM_WIDTH);
                    if raised > 0.05 {
                        // Never past the rock's own reach: what is placed near
                        // a rock is placed by it.
                        let room = self.reach - at.length();
                        rims.lift[column] = rims.lift[column].max((height * raised).min(room));
                    }
                    rims.scorch[column] = rims.scorch[column].max(ring(SCORCH_AT, SCORCH_WIDTH));
                },
            );
        }
        rims
    }

    /// The facet along `direction` and how far out it is there.
    pub(super) fn surface_towards(&self, direction: Vec3) -> (usize, f32) {
        let face = face_towards(self.level, direction);
        let [a, b, c] = topology(self.level).faces[face].map(|v| self.surface[v as usize]);
        let normal = (b - a).cross(c - a);
        (face, normal.dot(a) / normal.dot(direction))
    }
}

impl<'a> Cutter<'a> {
    fn new(
        body: &'a AsteroidBody,
        marks: &[DamageMark],
        dug: &[DamageMark],
        field: &SignedField,
    ) -> Self {
        let pristine = body.pristine();
        let mut explained = pristine.clone();
        for hole in marks.iter().chain(dug) {
            explained.subtract_sphere(hole.at, hole.radius);
        }
        let slack = 1e-3 * field.cell_size();
        let mut lost = field.clone();
        let mut unexplained = false;
        lost.map_corners(|index, _, value| {
            if value > explained.corner(index) + slack {
                unexplained = true;
                value
            } else {
                pristine.corner(index)
            }
        });
        let nodes = body
            .bands
            .last()
            .map(|band| band.offset + band.factors.len() * topology(band.level).points.len())
            .expect("a rock has bands")
            + 1;
        Self {
            body,
            removed: Removed {
                hollows: marks.iter().chain(dug).map(Hollow::of).collect(),
                lost: unexplained.then_some((lost, pristine)),
            },
            depth: vec![f32::NEG_INFINITY; nodes],
            void: vec![false; nodes],
            asked: body
                .bands
                .iter()
                .map(|band| vec![(u16::MAX, 0); topology(band.level).points.len()])
                .collect(),
            lift: body.rims(marks).lift,
            snapped: vec![(f32::INFINITY, 0); nodes],
        }
    }

    /// The node at the rock's centre, past every band.
    fn centre(&self) -> u32 {
        self.depth.len() as u32 - 1
    }

    fn node(&self, band: usize, layer: usize, column: u32) -> u32 {
        let band = &self.body.bands[band];
        (band.offset + layer * topology(band.level).points.len()) as u32 + column
    }

    /// The band, layer and column of a node; `None` for the centre.
    fn place(&self, node: u32) -> Option<(usize, usize, usize)> {
        if node == self.centre() {
            return None;
        }
        let node = node as usize;
        let band = self.body.bands.partition_point(|band| band.offset <= node) - 1;
        let columns = topology(self.body.bands[band].level).points.len();
        let inside = node - self.body.bands[band].offset;
        Some((band, inside / columns, inside % columns))
    }

    /// Whether a node is on the rock's surface: the first layer of the first
    /// band.
    fn on_surface(&self, node: u32) -> bool {
        (node as usize) < self.body.surface.len()
    }

    /// Where a node rests.
    fn rest(&self, node: u32) -> Vec3 {
        self.place(node)
            .map_or(Vec3::ZERO, |(band, layer, column)| {
                self.body.surface[column] * self.body.bands[band].factors[layer]
            })
    }

    /// Where a node would rest in a rock that is a unit ball.
    fn on_ball(&self, node: u32) -> Vec3 {
        self.place(node)
            .map_or(Vec3::ZERO, |(band, layer, column)| {
                let band = &self.body.bands[band];
                topology(band.level).points[column] * band.factors[layer]
            })
    }

    /// Where a node is drawn from: at rest, or raised by a rim.
    fn at(&self, node: u32) -> Vec3 {
        let rest = self.rest(node);
        if self.on_surface(node) {
            rest + rest.normalize_or_zero() * self.lift[node as usize]
        } else {
            rest
        }
    }

    /// Visit every node within `reach` of `centre`, or only the surface ones.
    fn walk(
        body: &AsteroidBody,
        centre: Vec3,
        reach: f32,
        surface_only: bool,
        mut visit: impl FnMut(usize, usize, usize, Vec3),
    ) {
        let distance = centre.length();
        let mut columns = Vec::new();
        for (index, band) in body.bands.iter().enumerate() {
            if surface_only && index > 0 {
                break;
            }
            let topology = topology(band.level);
            columns.clear();
            if distance <= reach {
                columns.extend(0..topology.points.len() as u32);
            } else {
                // The sphere's cone from the rock's centre. The surface points
                // of a split facet sit a little off their unit directions.
                let half = (reach / distance).asin();
                topology.grid.query(
                    centre / distance,
                    2.0 * (0.5 * half).sin() + 0.6 * edge_of(band.level),
                    &mut columns,
                );
            }
            for &column in &columns {
                let column = column as usize;
                let spoke = body.surface[column];
                let square = spoke.length_squared();
                let along = spoke.dot(centre);
                let inside = along * along - square * (distance * distance - reach * reach);
                if inside < 0.0 {
                    continue;
                }
                let near = (along - inside.sqrt()) / square;
                let far = (along + inside.sqrt()) / square;
                let first = band.factors.partition_point(|&factor| factor > far);
                for (layer, &factor) in band.factors.iter().enumerate().skip(first) {
                    if factor < near || (surface_only && layer > 0) {
                        break;
                    }
                    visit(index, layer, column, spoke * factor);
                }
            }
        }
    }

    /// Measure every node a hole or its edge can reach.
    fn carve(&mut self, field: &SignedField) {
        let body = self.body;
        let bands = &body.bands;
        let columns: Vec<usize> = bands
            .iter()
            .map(|band| topology(band.level).points.len())
            .collect();
        let node = |band: usize, layer: usize, column: usize| {
            bands[band].offset + layer * columns[band] + column
        };
        // One cell past the wall, so both ends of an edge the wall crosses are
        // known.
        let margin = 1.5 * body.cell;
        let (depth, asked) = (&mut self.depth, &mut self.asked);
        for hollow in &self.removed.hollows {
            Self::walk(
                body,
                hollow.at,
                hollow.reach + margin,
                false,
                |band, layer, column, at| {
                    let known = &mut depth[node(band, layer, column)];
                    *known = known.max(hollow.at(at));
                    ask(&mut asked[band][column], layer);
                },
            );
        }
        if let Some((lost, pristine)) = &self.removed.lost {
            let mut corners = Vec::new();
            lost.each_corner(|index, at, value| {
                if value > pristine.corner(index) {
                    corners.push(at);
                }
            });
            let mut seen = vec![false; depth.len()];
            let reach = 1.8 * field.cell_size() + margin;
            for corner in corners {
                Self::walk(body, corner, reach, false, |band, layer, column, at| {
                    let node = node(band, layer, column);
                    if !std::mem::replace(&mut seen[node], true) {
                        depth[node] = depth[node].max(self.removed.lost_at(at));
                        ask(&mut asked[band][column], layer);
                    }
                });
            }
        }
        let centre = self.centre() as usize;
        self.depth[centre] = self.removed.at(Vec3::ZERO);
        for (void, depth) in self.void.iter_mut().zip(&self.depth) {
            *void = *depth > 0.0;
        }
    }

    /// Visit the four corners of every tetrahedron the wall passes through,
    /// or that a node moved onto the wall touches.
    fn cut_cells(&self, mut visit: impl FnMut([u32; 4])) {
        let mixed = |nodes: &[u32]| {
            let first = self.void[nodes[0] as usize];
            nodes.iter().any(|&node| self.void[node as usize] != first)
        };
        for (index, band) in self.body.bands.iter().enumerate() {
            let here = topology(band.level);
            for face in &here.faces {
                let (first, last) = face.iter().fold((u16::MAX, 0), |(first, last), &v| {
                    let asked = self.asked[index][v as usize];
                    (first.min(asked.0), last.max(asked.1))
                });
                if first > last {
                    continue;
                }
                // Lowest index first: neighbours then split the wall between
                // two prisms along the same diagonal.
                let mut sorted = *face;
                sorted.sort_unstable();
                let end = (last as usize + 1).min(band.factors.len() - 1);
                for layer in (first as usize).saturating_sub(1)..end {
                    let [a, b, c] = sorted.map(|v| self.node(index, layer, v));
                    let [d, e, f] = sorted.map(|v| self.node(index, layer + 1, v));
                    if !mixed(&[a, b, c, d, e, f]) {
                        continue;
                    }
                    for cell in [[a, b, c, f], [a, b, e, f], [a, d, e, f]] {
                        if mixed(&cell) {
                            visit(cell);
                        }
                    }
                }
            }

            let last = band.factors.len() - 1;
            if band.level == 0 {
                for face in &here.faces {
                    let [a, b, c] = face.map(|v| self.node(index, last, v));
                    let cell = [a, b, c, self.centre()];
                    if mixed(&cell) {
                        visit(cell);
                    }
                }
                continue;
            }
            // Four fine faces over each coarse one.
            for (coarse, face) in topology(band.level - 1).faces.iter().enumerate() {
                let [a, b, c] = face.map(|v| self.node(index, last, v));
                let [ab, bc, ca] = here.faces[4 * coarse + 3].map(|v| self.node(index, last, v));
                let [d, e, f] = face.map(|v| self.node(index + 1, 0, v));
                if !mixed(&[a, b, c, ab, bc, ca, d, e, f]) {
                    continue;
                }
                for cell in [
                    [a, ab, ca, d],
                    [b, bc, ab, e],
                    [c, ca, bc, f],
                    [ab, f, d, e],
                    [ab, f, e, bc],
                    [ab, f, bc, ca],
                    [ab, f, ca, d],
                ] {
                    if mixed(&cell) {
                        visit(cell);
                    }
                }
            }
        }
    }

    /// Move every node the wall passes close to onto the wall.
    fn snap(&mut self) {
        let mut edges = Vec::new();
        self.cut_cells(|cell| {
            for i in 0..4 {
                for j in i + 1..4 {
                    let (a, b) = (cell[i], cell[j]);
                    match (self.void[a as usize], self.void[b as usize]) {
                        (false, true) => edges.push(u64::from(a) << 32 | u64::from(b)),
                        (true, false) => edges.push(u64::from(b) << 32 | u64::from(a)),
                        _ => {}
                    }
                }
            }
        });
        edges.sort_unstable();
        edges.dedup();
        for edge in edges {
            let (solid, void) = ((edge >> 32) as u32, edge as u32);
            if self.depth[solid as usize] == f32::NEG_INFINITY {
                self.depth[solid as usize] = self.removed.at(self.rest(solid)).min(0.0);
                if let Some((band, layer, column)) = self.place(solid) {
                    ask(&mut self.asked[band][column], layer);
                }
            }
            let along = self.crossing(solid, void);
            for (node, other, far) in [(solid, void, along), (void, solid, 1.0 - along)] {
                // A surface node stays on the surface, or the silhouette would
                // dent where no crater is.
                if far > SNAP || (self.on_surface(node) && !self.on_surface(other)) {
                    continue;
                }
                let nearest = &mut self.snapped[node as usize];
                if far < nearest.0 {
                    *nearest = (far, other);
                }
            }
        }
        for (void, snapped) in self.void.iter_mut().zip(&self.snapped) {
            *void |= snapped.0.is_finite();
        }
    }

    /// How far from `solid` to `void` the wall is, as a fraction.
    fn crossing(&self, solid: u32, void: u32) -> f32 {
        let inside = self.depth[solid as usize];
        let outside = self.depth[void as usize];
        (inside / (inside - outside)).clamp(0.0, 1.0)
    }

    /// Collect the surfaces of what is left.
    fn assemble(&self, field: &mut SignedField) -> CutRock {
        let parts = Parts::new(self);
        let (rock, mut freed) = parts.sort(self, field);
        if !freed.is_empty() {
            let cell = field.cell_size();
            field.map_corners(|_, at, value| {
                let gone = value.is_sign_negative()
                    && parts
                        .part_near(self, at)
                        .is_some_and(|part| Some(part) != rock);
                if gone {
                    0.5 * cell
                } else {
                    value
                }
            });
            freed.retain(|&part| parts.is_gone(self, part, field));
        }

        let mut outputs: Vec<Output> = std::iter::repeat_with(Output::default)
            .take(1 + freed.len())
            .collect();
        outputs[0].nodes = vec![UNSEEN; self.depth.len()];
        let slot = |node: u32| -> Option<usize> {
            let part = parts.part_of(self, node);
            if Some(part) == rock {
                return Some(0);
            }
            freed.iter().position(|&freed| freed == part).map(|i| i + 1)
        };
        self.outer_faces(&slot, &mut outputs);
        for output in &mut outputs {
            output.surface.skin = output.surface.triangles.len();
        }
        self.cut_cells(|cell| self.wall(cell, &slot, &mut outputs));

        let mut surfaces = outputs.into_iter().map(|output| output.surface);
        CutRock {
            rock: surfaces.next().unwrap_or_default(),
            pieces: surfaces.collect(),
        }
    }

    /// The facets, clipped where a hole breaks them. A facet nothing touches
    /// is one triangle.
    fn outer_faces(&self, slot: &impl Fn(u32) -> Option<usize>, outputs: &mut [Output]) {
        let facets = topology(self.body.level);
        let fine = topology(self.body.level + 1);
        let moved = |v: u32| self.void[v as usize] || self.lift[v as usize] > 0.0;
        let broken: Vec<bool> = facets
            .faces
            .iter()
            .enumerate()
            .map(|(face, corners)| {
                let middles = fine.faces[4 * face + 3];
                corners.iter().chain(&middles).any(|&v| moved(v))
            })
            .collect();
        // A whole facet beside a split one takes the split edge's middle, so
        // the two still share every corner.
        let mut split = vec![false; fine.points.len()];
        for face in (0..broken.len()).filter(|&face| broken[face]) {
            for v in fine.faces[4 * face + 3] {
                split[v as usize] = true;
            }
        }
        for (face, &[a, b, c]) in facets.faces.iter().enumerate() {
            let [ab, bc, ca] = fine.faces[4 * face + 3];
            if broken[face] || [ab, bc, ca].iter().all(|&v| split[v as usize]) {
                for child in &fine.faces[4 * face..4 * face + 4] {
                    self.clip(*child, slot, outputs);
                }
                continue;
            }
            let Some(slot) = slot(a) else {
                continue;
            };
            let ring: Vec<u32> = [(a, ab), (b, bc), (c, ca)]
                .into_iter()
                .flat_map(|(corner, middle)| {
                    [Some(corner), split[middle as usize].then_some(middle)]
                })
                .flatten()
                .collect();
            // From a middle, so no triangle lies along an edge.
            let start = ring
                .iter()
                .position(|&v| v as usize >= facets.points.len())
                .unwrap_or(0);
            let at = |i: usize| Corner::Node(ring[(start + i) % ring.len()]);
            for i in 1..ring.len() - 1 {
                outputs[slot].push(self, [at(0), at(i), at(i + 1)]);
            }
        }
    }

    /// The solid part of one surface triangle.
    fn clip(
        &self,
        triangle: [u32; 3],
        slot: &impl Fn(u32) -> Option<usize>,
        outputs: &mut [Output],
    ) {
        let Some(slot) = triangle
            .iter()
            .find(|&&v| !self.void[v as usize])
            .and_then(|&v| slot(v))
        else {
            return;
        };
        let mut ring = Vec::with_capacity(4);
        for i in 0..3 {
            let (here, next) = (triangle[i], triangle[(i + 1) % 3]);
            let (here_void, next_void) = (self.void[here as usize], self.void[next as usize]);
            if !here_void {
                ring.push(Corner::Node(here));
            }
            match (here_void, next_void) {
                (false, true) => ring.push(self.wall_corner(here, next)),
                (true, false) => ring.push(self.wall_corner(next, here)),
                _ => {}
            }
        }
        for i in 1..ring.len() - 1 {
            outputs[slot].push(self, [ring[0], ring[i], ring[i + 1]]);
        }
    }

    /// The hole's wall through one tetrahedron.
    fn wall(&self, cell: [u32; 4], slot: &impl Fn(u32) -> Option<usize>, outputs: &mut [Output]) {
        // A rock has up to hundreds of thousands of these cells: no allocation.
        let (mut solid, mut solids) = ([0; 4], 0);
        let (mut void, mut voids) = ([0; 4], 0);
        for node in cell {
            if self.void[node as usize] {
                void[voids] = node;
                voids += 1;
            } else {
                solid[solids] = node;
                solids += 1;
            }
        }
        let (edges, count) = match (&solid[..solids], &void[..voids]) {
            (&[s], &[a, b, c]) => ([(s, a), (s, b), (s, c), (s, c)], 3),
            (&[a, b, c], &[v]) => ([(a, v), (b, v), (c, v), (c, v)], 3),
            (&[s, t], &[v, w]) => ([(s, v), (s, w), (t, w), (t, v)], 4),
            _ => return,
        };
        let Some(slot) = slot(solid[0]) else {
            return;
        };
        let mut ring = edges.map(|(solid, void)| self.wall_corner(solid, void));
        let ring = &mut ring[..count];
        // Which way the wall faces, from the cell on a ball. The rock's own
        // relief can turn a cell where two bands meet inside out, and its wall
        // must still face as its neighbours' do.
        let middle = |(a, b): (u32, u32)| self.on_ball(a).midpoint(self.on_ball(b));
        let [a, b, c] = [middle(edges[0]), middle(edges[1]), middle(edges[2])];
        let outward = self.on_ball(void[0]) - self.on_ball(solid[0]);
        if (b - a).cross(c - a).dot(outward) < 0.0 {
            ring.reverse();
        }
        if ring.len() == 4 {
            let at = |i: usize| self.corner_at(ring[i]);
            if at(1).distance_squared(at(3)) < at(0).distance_squared(at(2)) {
                ring.rotate_left(1);
            }
            outputs[slot].push(self, [ring[0], ring[1], ring[2]]);
            outputs[slot].push(self, [ring[0], ring[2], ring[3]]);
        } else {
            outputs[slot].push(self, [ring[0], ring[1], ring[2]]);
        }
    }

    /// The wall's corner on the lattice edge from `solid` to `void`.
    fn wall_corner(&self, solid: u32, void: u32) -> Corner {
        if self.snapped[void as usize].0.is_finite() {
            Corner::Node(void)
        } else {
            Corner::Edge(solid, void)
        }
    }

    fn corner_at(&self, corner: Corner) -> Vec3 {
        match corner {
            Corner::Node(node) => {
                let at = self.at(node);
                let (along, other) = self.snapped[node as usize];
                if along.is_finite() {
                    at.lerp(self.at(other), along)
                } else {
                    at
                }
            }
            Corner::Edge(solid, void) => self
                .at(solid)
                .lerp(self.at(void), self.crossing(solid, void)),
        }
    }
}

fn ask(asked: &mut (u16, u16), layer: usize) {
    asked.0 = asked.0.min(layer as u16);
    asked.1 = asked.1.max(layer as u16);
}

/// A corner of the cut surface: a lattice node, or where the wall crosses the
/// edge from a solid node to a void one.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
enum Corner {
    Node(u32),
    Edge(u32, u32),
}

/// No place, or no vertex, yet.
const UNSEEN: u32 = u32::MAX;

/// One surface being collected. Corners that share a place are one vertex, and
/// a triangle that folds shut is left out.
#[derive(Default)]
struct Output {
    surface: CutSurface,
    /// The place of every lattice node, for the rock itself. Empty for a piece,
    /// whose few nodes are in `corners`.
    nodes: Vec<u32>,
    /// The place of every other corner.
    corners: HashMap<Corner, u32>,
    /// The places by the bits of their coordinates.
    places: HashMap<[u32; 3], u32>,
    /// Where each place is, and its vertex once a triangle uses it.
    at: Vec<(Vec3, u32)>,
}

impl Output {
    fn push(&mut self, cutter: &Cutter, triangle: [Corner; 3]) {
        let [a, b, c] = triangle.map(|corner| self.place(cutter, corner));
        // Only these fold shut. One with three places in a line stays: it is
        // what joins its two neighbours.
        if a == b || b == c || c == a {
            return;
        }
        let triangle = [a, b, c].map(|place| {
            let (at, vertex) = &mut self.at[place as usize];
            if *vertex == UNSEEN {
                *vertex = self.surface.vertices.len() as u32;
                self.surface.vertices.push(*at);
            }
            *vertex
        });
        self.surface.triangles.push(triangle);
    }

    fn place(&mut self, cutter: &Cutter, corner: Corner) -> u32 {
        let known = match corner {
            Corner::Node(node) if !self.nodes.is_empty() => &mut self.nodes[node as usize],
            _ => self.corners.entry(corner).or_insert(UNSEEN),
        };
        if *known == UNSEEN {
            // Adding zero makes the two zeros one.
            let at = cutter.corner_at(corner) + Vec3::ZERO;
            *known = *self
                .places
                .entry(at.to_array().map(f32::to_bits))
                .or_insert_with(|| {
                    self.at.push((at, UNSEEN));
                    self.at.len() as u32 - 1
                });
        }
        *known
    }
}

/// What still hangs together.
///
/// Counted in runs, not nodes: a column a carve never reached is one run, and
/// a rock has thousands of columns but millions of nodes.
struct Parts {
    /// Every column's runs, band by band.
    runs: Vec<Run>,
    /// Where each column's runs start, per band, with one entry past the last.
    starts: Vec<Vec<u32>>,
    /// The part each run belongs to. The centre is the last run.
    part: Vec<u32>,
}

impl Parts {
    fn new(cutter: &Cutter) -> Self {
        let mut runs = Vec::new();
        let mut starts = Vec::new();
        for (index, band) in cutter.body.bands.iter().enumerate() {
            let columns = topology(band.level).points.len();
            let last = band.factors.len() as u16 - 1;
            let mut band_starts = Vec::with_capacity(columns + 1);
            for column in 0..columns {
                band_starts.push(runs.len() as u32);
                if cutter.asked[index][column].0 == u16::MAX {
                    runs.push(Run { first: 0, last });
                    continue;
                }
                let mut open = None;
                for layer in 0..=last {
                    let node = cutter.node(index, layer as usize, column as u32);
                    match (cutter.void[node as usize], open) {
                        (false, None) => open = Some(layer),
                        (true, Some(first)) => {
                            runs.push(Run {
                                first,
                                last: layer - 1,
                            });
                            open = None;
                        }
                        _ => {}
                    }
                }
                if let Some(first) = open {
                    runs.push(Run { first, last });
                }
            }
            band_starts.push(runs.len() as u32);
            starts.push(band_starts);
        }
        // The centre, a run of its own.
        runs.push(Run { first: 0, last: 0 });

        let mut parts = Self {
            part: (0..runs.len() as u32).collect(),
            runs,
            starts,
        };
        parts.join_all(cutter);
        for run in 0..parts.part.len() {
            parts.part[run] = parts.root(run as u32);
        }
        parts
    }

    fn root(&mut self, mut run: u32) -> u32 {
        while self.part[run as usize] != run {
            let above = self.part[self.part[run as usize] as usize];
            self.part[run as usize] = above;
            run = above;
        }
        run
    }

    fn join(&mut self, a: u32, b: u32) {
        let (a, b) = (self.root(a), self.root(b));
        self.part[a.max(b) as usize] = a.min(b);
    }

    fn column(&self, band: usize, column: u32) -> std::ops::Range<u32> {
        let starts = &self.starts[band];
        starts[column as usize]..starts[column as usize + 1]
    }

    /// Join every two runs a lattice edge connects. The edges are the ones
    /// [`Cutter::cut_cells`] makes its tetrahedra from.
    fn join_all(&mut self, cutter: &Cutter) {
        let bands = &cutter.body.bands;
        for (index, band) in bands.iter().enumerate() {
            let here = topology(band.level);
            for &[low, high] in &here.edges {
                for a in self.column(index, low) {
                    for b in self.column(index, high) {
                        let (x, y) = (self.runs[a as usize], self.runs[b as usize]);
                        // Level, or down one layer from the low column.
                        let level = x.first.max(y.first) <= x.last.min(y.last);
                        let down = x.first.max(y.first.max(1) - 1) < y.last.min(x.last + 1);
                        if level || down {
                            self.join(a, b);
                        }
                    }
                }
            }

            let last = band.factors.len() as u16 - 1;
            let bottom = |parts: &Self, column: u32| {
                parts
                    .column(index, column)
                    .last()
                    .filter(|&run| parts.runs[run as usize].last == last)
            };
            if band.level == 0 {
                let centre = self.runs.len() as u32 - 1;
                if !cutter.void[cutter.centre() as usize] {
                    for column in 0..here.points.len() as u32 {
                        if let Some(run) = bottom(self, column) {
                            self.join(run, centre);
                        }
                    }
                }
                continue;
            }
            let top = |parts: &Self, column: u32| {
                parts
                    .column(index + 1, column)
                    .next()
                    .filter(|&run| parts.runs[run as usize].first == 0)
            };
            let link = |parts: &mut Self, fine: u32, coarse: u32| {
                if let (Some(a), Some(b)) = (bottom(parts, fine), top(parts, coarse)) {
                    parts.join(a, b);
                }
            };
            for column in 0..here.coarse as u32 {
                link(self, column, column);
            }
            for (middle, ends) in here.parents.iter().enumerate() {
                for &end in ends {
                    link(self, (here.coarse + middle) as u32, end);
                }
            }
            for (face, corners) in topology(band.level - 1).faces.iter().enumerate() {
                link(self, here.faces[4 * face + 3][0], corners[2]);
            }
        }
    }

    /// The part a solid node belongs to.
    fn part_of(&self, cutter: &Cutter, node: u32) -> u32 {
        let Some((band, layer, column)) = cutter.place(node) else {
            return self.part[self.part.len() - 1];
        };
        let run = self
            .column(band, column as u32)
            .find(|&run| self.runs[run as usize].last as usize >= layer)
            .expect("a solid node is in a run of its column");
        self.part[run as usize]
    }

    /// The part the lattice node nearest `at` belongs to; `None` in a hole.
    fn part_near(&self, cutter: &Cutter, at: Vec3) -> Option<u32> {
        let node = at.try_normalize().map_or(cutter.centre(), |direction| {
            let body = cutter.body;
            let (_, surface) = body.surface_towards(direction);
            let factor = at.length() / surface;
            let band = body
                .bands
                .iter()
                .position(|band| band.factors.last().is_some_and(|&last| factor >= last))
                .unwrap_or(body.bands.len() - 1);
            let factors = &body.bands[band].factors;
            let below = factors.partition_point(|&each| each > factor);
            let layer = if below > 0
                && (below == factors.len() || factors[below - 1] - factor < factor - factors[below])
            {
                below - 1
            } else {
                below
            };
            let level = body.bands[band].level;
            let topology = topology(level);
            let column = topology.faces[face_towards(level, direction)]
                .into_iter()
                .max_by(|&a, &b| {
                    let along = |v: u32| topology.points[v as usize].dot(direction);
                    along(a).total_cmp(&along(b))
                })
                .expect("a face has corners");
            cutter.node(band, layer, column)
        });
        (!cutter.void[node as usize]).then(|| self.part_of(cutter, node))
    }

    /// Split the parts into the rock and what this cut freed from it. A part
    /// the field has already lost came off in an earlier cut and is neither.
    fn sort(&self, cutter: &Cutter, field: &SignedField) -> (Option<u32>, Vec<u32>) {
        let mut weight: HashMap<u32, f32> = HashMap::default();
        let mut order = Vec::new();
        for (index, band) in cutter.body.bands.iter().enumerate() {
            // A node stands for its share of the shell round it.
            let share = 0.125f32.powi(band.level as i32);
            for column in 0..topology(band.level).points.len() {
                let reach = cutter.body.surface[column].length();
                for run in self.column(index, column as u32) {
                    let Run { first, last } = self.runs[run as usize];
                    let sum: f32 = band.factors[first as usize..=last as usize]
                        .iter()
                        .map(|factor| (factor * reach).powi(3))
                        .sum();
                    *weight.entry(self.part[run as usize]).or_insert_with(|| {
                        order.push(self.part[run as usize]);
                        0.0
                    }) += sum * share;
                }
            }
        }
        order.retain(|&part| !self.is_gone(cutter, part, field));
        order.sort_by(|a, b| weight[b].total_cmp(&weight[a]).then(a.cmp(b)));
        let mut parts = order.into_iter();
        (parts.next(), parts.collect())
    }

    /// Whether `field` has lost most of `part`.
    fn is_gone(&self, cutter: &Cutter, part: u32, field: &SignedField) -> bool {
        /// Runs asked per part. The rock itself has tens of thousands.
        const SAMPLES: usize = 64;
        let of_part = |&run: &u32| self.part[run as usize] == part;
        let count = (0..self.runs.len() as u32).filter(of_part).count();
        let (mut asked, mut gone) = (0, 0);
        let mut seen = 0usize;
        for (index, band) in cutter.body.bands.iter().enumerate() {
            for column in 0..topology(band.level).points.len() as u32 {
                for run in self.column(index, column).filter(of_part) {
                    seen += 1;
                    if !seen.is_multiple_of(count.div_ceil(SAMPLES)) {
                        continue;
                    }
                    let Run { first, last } = self.runs[run as usize];
                    let at =
                        cutter.rest(cutter.node(index, usize::from(first.midpoint(last)), column));
                    asked += 1;
                    gone += usize::from(field.value_at(at) > 0.0);
                }
            }
        }
        2 * gone > asked
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::objects::{
        asteroid_carve::RockIdentity,
        asteroid_kind::prelude::{KIND_ICE, KIND_METAL, KIND_ROCK},
    };

    fn body(seed: u32, radius: f32, kind: &str) -> AsteroidBody {
        RockIdentity {
            seed,
            radius,
            kind: kind.into(),
            painted: true,
        }
        .body()
    }

    fn cut(body: &AsteroidBody, marks: &[DamageMark]) -> CutRock {
        let mut field = body.pristine().clone();
        for mark in marks {
            field.subtract_sphere(mark.at, mark.radius);
        }
        body.cut(marks, &[], &mut field)
    }

    /// `count` directions spread evenly over a sphere.
    fn spread(count: usize) -> impl Iterator<Item = Vec3> {
        (0..count).map(move |i| {
            let y = 1.0 - (2.0 * i as f32 + 1.0) / count as f32;
            let ring = (1.0 - y * y).sqrt();
            let (sin, cos) = (i as f32 * 2.399_963).sin_cos();
            Vec3::new(ring * cos, y, ring * sin)
        })
    }

    /// A crater of `world` radius with its middle on the surface.
    fn crater(body: &AsteroidBody, direction: Vec3, world: f32) -> DamageMark {
        let (_, surface) = body.surface_towards(direction);
        DamageMark {
            at: direction * surface,
            radius: world / body.scale,
        }
    }

    /// Every edge is walked once each way, so the surface has an inside.
    fn assert_closed(surface: &CutSurface, what: &str) {
        let mut edges: HashMap<(u32, u32), i32> = HashMap::default();
        for &[a, b, c] in &surface.triangles {
            for (from, to) in [(a, b), (b, c), (c, a)] {
                *edges.entry((from.min(to), from.max(to))).or_default() +=
                    if from < to { 1 } else { -1 };
            }
        }
        let open = edges.values().filter(|&&sum| sum != 0).count();
        assert_eq!(open, 0, "{what}: {open} of {} edges are open", edges.len());
        assert!(
            surface.vertices.iter().all(|vertex| vertex.is_finite()),
            "{what}: a corner has no place"
        );
    }

    fn corners(surface: &CutSurface) -> Vec<[Vec3; 3]> {
        surface
            .triangles
            .iter()
            .map(|triangle| triangle.map(|v| surface.vertices[v as usize]))
            .collect()
    }

    /// How far out along `direction` the surface is first met from outside.
    fn outermost(surface: &CutSurface, direction: Vec3) -> f32 {
        corners(surface)
            .into_iter()
            .filter_map(|[a, b, c]| {
                let normal = (b - a).cross(c - a);
                let out = normal.dot(a) / normal.dot(direction);
                let at = direction * out;
                let inside = [(a, b), (b, c), (c, a)]
                    .iter()
                    .all(|&(p, q)| (q - p).cross(at - p).dot(normal) >= -1e-9);
                (out.is_finite() && out > 0.0 && inside).then_some(out)
            })
            .fold(0.0, f32::max)
    }

    /// An untouched rock comes back as its own facets.
    #[test]
    fn a_rock_with_no_marks_is_its_facets() {
        let body = body(7, 3.0, KIND_ROCK);
        let whole = cut(&body, &[]);
        assert!(whole.pieces.is_empty());
        assert_eq!(whole.rock.triangles.len(), topology(body.level).faces.len());
        assert_eq!(whole.rock.skin, whole.rock.triangles.len());
        assert_closed(&whole.rock, "whole");
    }

    /// Rock no crater reaches keeps its exact facets, however much is dug
    /// elsewhere: a tunnel must not redraw the far side.
    #[test]
    fn rock_a_crater_does_not_reach_keeps_its_exact_facets() {
        let body = body(7, 3.0, KIND_ROCK);
        let key = |[a, b, c]: [Vec3; 3]| {
            let mut key = [a, b, c].map(|v| v.to_array().map(|x| (x + 0.0).to_bits()));
            key.sort_unstable();
            key
        };
        let whole: Vec<_> = corners(&cut(&body, &[]).rock);
        let (_, reach) = body.surface_towards(Vec3::X);
        // A tunnel from +X to past the middle, undercut and all.
        let marks: Vec<DamageMark> = (0..12)
            .map(|i| DamageMark {
                at: Vec3::X * (reach - i as f32 * 0.1 * reach),
                radius: 0.5,
            })
            .collect();
        let dug = cut(&body, &marks).rock;
        assert_closed(&dug, "tunnel");
        let kept: std::collections::HashSet<_> = corners(&dug).into_iter().map(key).collect();
        let far: Vec<_> = whole
            .into_iter()
            .filter(|facet| facet.iter().all(|v| v.x < 0.0))
            .collect();
        assert!(far.len() > 100, "delivery guard: the far side has facets");
        assert!(far.into_iter().all(|facet| kept.contains(&key(facet))));
    }

    /// The hole is where the marks are and as deep as they dug, in every kind
    /// and size of rock.
    #[test]
    fn a_hole_is_as_deep_as_it_was_dug() {
        for (kind, radius) in [(KIND_ROCK, 1.0), (KIND_METAL, 3.0), (KIND_ICE, 12.0)] {
            let body = body(11, radius, kind);
            for direction in spread(9) {
                let mark = crater(&body, direction, 2.0);
                let cut = cut(&body, &[mark]).rock;
                assert_closed(&cut, kind);
                let dug = (mark.at.length() - outermost(&cut, direction)) * body.scale;
                assert!(
                    (dug - 2.0).abs() < 0.45,
                    "{kind} radius {radius} towards {direction}: dug {dug} of 2"
                );
            }
        }
    }

    /// The Swiss cheese: many holes stay many holes, with rock standing
    /// between them, and the rock is still one closed solid.
    #[test]
    fn many_holes_stay_apart() {
        let body = body(20_260_724, 3.0, KIND_ROCK);
        let holes: Vec<Vec3> = spread(48).collect();
        let marks: Vec<DamageMark> = holes
            .iter()
            .flat_map(|&hole| {
                let top = crater(&body, hole, 0.8);
                (0..5).map(move |step| DamageMark {
                    at: top.at - hole * step as f32 * 0.5 * top.radius,
                    ..top
                })
            })
            .collect();
        let cut = cut(&body, &marks);
        assert_closed(&cut.rock, "cheese");
        assert!(cut.pieces.is_empty());
        let depth = |direction: Vec3| {
            let (_, surface) = body.surface_towards(direction);
            (surface - outermost(&cut.rock, direction)) * body.scale
        };
        let shallow = holes.iter().filter(|&&hole| depth(hole) < 1.8).count();
        assert_eq!(shallow, 0, "holes that are not holes");
        let standing = holes
            .iter()
            .filter(|&&hole| {
                let near = holes
                    .iter()
                    .filter(|&&other| other != hole)
                    .max_by(|a, b| a.dot(hole).total_cmp(&b.dot(hole)))
                    .expect("there are other holes");
                depth((hole + *near).normalize()) < 0.5
            })
            .count();
        assert_eq!(standing, 48, "walls that still stand");
    }

    /// A cut through the middle leaves two closed bodies, neither lost nor
    /// counted twice, and the smaller one comes off once.
    #[test]
    fn a_cut_through_the_middle_frees_the_smaller_half_once() {
        let body = body(3, 3.0, KIND_ROCK);
        let reach = body.reach;
        let marks: Vec<DamageMark> = (-14..=14)
            .flat_map(|x| {
                (-14..=14).map(move |z| DamageMark {
                    at: Vec3::new(x as f32, 0.15 * 14.0, z as f32) / 14.0 * reach,
                    radius: 0.6,
                })
            })
            .collect();
        let mut field = body.pristine().clone();
        for mark in &marks {
            field.subtract_sphere(mark.at, mark.radius);
        }
        let first = body.cut(&marks, &[], &mut field);
        assert_closed(&first.rock, "rock");
        assert!(!first.pieces.is_empty(), "the cut frees a half");
        let biggest = first
            .pieces
            .iter()
            .map(CutSurface::volume)
            .fold(0.0, f32::max);
        for piece in &first.pieces {
            assert_closed(piece, "piece");
            assert!(piece.volume() > 0.0);
        }
        let whole = cut(&body, &[]).rock.volume();
        assert!(biggest > 0.1 * whole, "{biggest} of {whole}");
        assert!(first.rock.volume() >= biggest);
        assert!(first.rock.volume() + biggest < whole);

        let again = body.cut(&marks, &[], &mut field);
        assert!(again.pieces.is_empty(), "a piece came off twice");
        assert_eq!(again.rock.triangles, first.rock.triangles);
    }

    /// A mining pulse breaks rock as a round does: the same flat-sided hole,
    /// with no raised or burnt skin round it.
    #[test]
    fn a_mining_pulse_cuts_the_hole_a_round_does() {
        let body = body(5, 3.0, KIND_ROCK);
        let (_, surface) = body.surface_towards(Vec3::Z);
        let hole = DamageMark {
            at: Vec3::Z * surface,
            radius: 0.9,
        };
        let shot = cut(&body, &[hole]).rock;
        let mut field = body.pristine().clone();
        field.subtract_sphere(hole.at, hole.radius);
        let mined = body.cut(&[], &[hole], &mut field).rock;
        assert_closed(&mined, "mined");
        // Below the rim, which only the round raises and which moves the edge.
        let floor = |rock: &CutSurface| {
            let mut corners: Vec<[u32; 3]> = rock.triangles[rock.skin..]
                .iter()
                .flatten()
                .map(|&corner| rock.vertices[corner as usize])
                .filter(|corner| corner.z < surface - 0.5 * hole.radius)
                .map(|corner| corner.to_array().map(f32::to_bits))
                .collect();
            corners.sort_unstable();
            corners
        };
        assert!(!floor(&mined).is_empty(), "the pulse dug a floor");
        assert_eq!(floor(&mined), floor(&shot));
        assert!(mined.reach() <= cut(&body, &[]).rock.reach());
    }

    /// What the field lost to nothing on record is a hole all the same: a
    /// v0.19.0 save kept no mining spheres.
    #[test]
    fn a_pocket_nothing_explains_is_cut_by_the_grid() {
        let body = body(5, 3.0, KIND_ROCK);
        let (_, surface) = body.surface_towards(Vec3::Z);
        let mut field = body.pristine().clone();
        field.subtract_sphere(Vec3::Z * surface, 0.9);
        let mined = body.cut(&[], &[], &mut field).rock;
        assert_closed(&mined, "mined");
        let dug = surface - outermost(&mined, Vec3::Z);
        assert!((dug - 0.9).abs() < 0.35, "mined {dug} of 0.9");
    }

    /// Random fire, piled and scattered, never opens the surface or grows the
    /// rock.
    #[test]
    fn no_pattern_of_fire_opens_the_surface() {
        for seed in 0..12u32 {
            let radius = [0.8, 2.0, 5.0, 9.0][seed as usize % 4];
            let body = body(seed, radius, KIND_ROCK);
            let mut state = seed.wrapping_mul(0x9E37_79B9) | 1;
            let mut roll = || {
                state ^= state << 13;
                state ^= state >> 17;
                state ^= state << 5;
                state as f32 / u32::MAX as f32
            };
            let marks: Vec<DamageMark> = (0..90)
                .map(|_| {
                    let direction =
                        Vec3::new(roll() - 0.5, roll() - 0.5, roll() - 0.5).normalize_or(Vec3::Y);
                    let (_, surface) = body.surface_towards(direction);
                    DamageMark {
                        at: direction * surface * (0.3 + 0.8 * roll()),
                        radius: (0.3 + 1.6 * roll() * roll()) / radius,
                    }
                })
                .collect();
            let cut = cut(&body, &marks);
            assert_closed(&cut.rock, &format!("seed {seed}"));
            for piece in &cut.pieces {
                assert_closed(piece, &format!("seed {seed} piece"));
            }
            assert!(cut.rock.reach() <= body.reach * 1.0001, "seed {seed} grew");
        }
    }

    /// A direction finds the face it passes through, at every level.
    #[test]
    fn a_direction_finds_its_face() {
        for level in 0..=FACET_LEVEL_MAX + 1 {
            let topology = topology(level);
            for direction in spread(500) {
                let [a, b, c] = topology.faces[face_towards(level, direction)]
                    .map(|v| topology.points[v as usize]);
                for (p, q) in [(a, b), (b, c), (c, a)] {
                    assert!(p.cross(q).dot(direction) > -1e-5);
                }
            }
        }
    }
}
