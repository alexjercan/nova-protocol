//! The chart scene the Map's Sectors view, the New Game seed preview and the
//! Load preview all draw: a grid of cells at cell scale round one centre
//! cell, with the marks found in them.
//!
//! Every cell is a flat square ([`ChartPainter`]): a cell never entered is a
//! faint edge; a visited cell with no cluster body is a faint fill; a cell
//! with a cluster body is filled and edged in its cluster type's tone
//! ([`chart_cell_look`]). The selected cell wears a bright outline with a
//! glow, the own ship's cell a nav outline. A station, a wreck or a held job
//! stands as a mark in its cell: a living station in the ink, a dead one
//! faint in the danger colour, the player's own in the nav colour, with a
//! ring under one that refuses a dock. Chart space is its own frame: the
//! centre cell's middle sits at the origin and one cell is [`CHART_CELL`]
//! units across.
//!
//! The builder spawns meshes only and hands back where each mark stands, so
//! each host projects its own labels over its own viewport. Touch this module
//! when changing what a cell's contents or a mark look like on any chart.

use bevy::{
    asset::RenderAssetUsages,
    camera::visibility::RenderLayers,
    mesh::{Indices, PrimitiveTopology},
    platform::collections::HashMap,
    prelude::*,
};
use nova_events::prelude::SectorCoord;
use nova_gameplay::prelude::ClusterType;
use nova_ui::theme::{ActiveUiTheme, UiColorType};

/// Glob-import surface: `use nova_hud::preview::chart::prelude::*`.
pub mod prelude {
    pub use super::{
        chart_cell_look, chart_cell_position, chart_cell_tone, chart_cluster_color,
        chart_frame_mesh, chart_radius, chart_station_color, spawn_chart_scene, ChartCellLook,
        ChartMarkPlacement, ChartPainter, ChartSceneCell, ChartSceneMark, ChartSceneMarkType,
        ChartSceneView, CHART_CELL, CHART_JOB_COLOR, CHART_LABEL_STACK, CHART_MARK_LIFT,
        CHART_PHI, CHART_RADIUS_MAX, CHART_RADIUS_MIN, CHART_THETA, CHART_WRECK_COLOR,
        CHART_YOU_COLOR,
    };
}

/// Width of one cell in chart space, in chart units.
pub const CHART_CELL: f32 = 60.0;
/// The orbit radius that frames a grid reaching `reach` cells out from its
/// centre, with `margin` of room round it in the default fov.
pub fn chart_radius(reach: i32, margin: f32) -> f32 {
    CHART_CELL * (reach as f32 + 0.5) * margin
}
/// How close the wheel may come to a chart: one cell fills the view.
pub const CHART_RADIUS_MIN: f32 = 40.0;
/// How far the wheel may pull back from a chart. A chart camera keeps the
/// default 1000 unit far plane, and the far grid corner must stay inside it.
pub const CHART_RADIUS_MAX: f32 = 680.0;
/// The bearing a chart opens at, radians: the Map's opening view.
pub const CHART_THETA: f32 = 0.8;
/// The height a chart opens at, radians above the floor.
pub const CHART_PHI: f32 = 0.62;
/// Spacing of two marks found in one cell, in chart units.
pub const CHART_MARK_SPACING: f32 = 14.0;
/// Height of a mark over its cell's floor, in chart units.
pub const CHART_MARK_LIFT: f32 = 8.0;
/// Vertical step between the labels of marks that share a cell: a 14 unit
/// sideways shift is narrower than a label, so stacked labels never overlap.
pub const CHART_LABEL_STACK: f32 = 16.0;
/// Width of a cell's edge, in chart units.
const CHART_EDGE_W: f32 = 0.8;
/// Width of the selected cell's outline, in chart units.
const CHART_OUTLINE_W: f32 = 1.6;
/// Width of the glow round the selected cell's outline, in chart units.
const CHART_GLOW_W: f32 = 4.0;
/// The glow's alpha: a soft halo, not a second outline.
const CHART_GLOW_ALPHA: f32 = 0.22;
/// A cell never entered: a faint edge, no fill.
const CHART_UNVISITED_EDGE: (UiColorType, f32) = (UiColorType::Text, 0.12);
/// A visited cell with no cluster body.
const CHART_VISITED_FILL: (UiColorType, f32) = (UiColorType::Text, 0.03);
const CHART_VISITED_EDGE: (UiColorType, f32) = (UiColorType::Text, 0.2);
/// A cell with a cluster body, in its tone.
const CHART_CLUSTER_FILL_ALPHA: f32 = 0.12;
const CHART_CLUSTER_EDGE_ALPHA: f32 = 0.35;
/// The alpha a dead station's mark fades to.
const CHART_DEAD_STATION_ALPHA: f32 = 0.3;
/// The colour of a wreck mark.
pub const CHART_WRECK_COLOR: UiColorType = UiColorType::TextSecondary;
/// The colour of a held job's mark.
pub const CHART_JOB_COLOR: UiColorType = UiColorType::Accent;
/// The colour of the own ship and its cell's outline.
pub const CHART_YOU_COLOR: UiColorType = UiColorType::Nav;

/// The tone a cluster type's cell fill, icon and word read in.
pub const fn chart_cluster_color(cluster: ClusterType) -> UiColorType {
    match cluster {
        ClusterType::AsteroidRich => UiColorType::Accent,
        ClusterType::RockOnly => UiColorType::TextSecondary,
        ClusterType::PlanetHeavy => UiColorType::Info,
        ClusterType::DerelictField => UiColorType::TextBody,
    }
}

/// The colour a station mark reads in: dead in the danger colour, the
/// player's own in the nav colour, any other living station in the ink.
pub const fn chart_station_color(dead: bool, owned: bool) -> UiColorType {
    if dead {
        UiColorType::Danger
    } else if owned {
        UiColorType::Nav
    } else {
        UiColorType::Text
    }
}

/// The cluster type a cell's fill takes the tone of: the first of `clusters`
/// in [`ClusterType::ALL`] order, so a cell with several types reads one
/// tone whatever order the chart recorded them in. `None` for a cell with no
/// cluster body.
pub fn chart_cell_tone(clusters: &[ClusterType]) -> Option<ClusterType> {
    ClusterType::ALL
        .into_iter()
        .find(|cluster| clusters.contains(cluster))
}

/// How one cell reads: its fill and its edge, each a colour and an alpha.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChartCellLook {
    /// The flat fill; `None` for a cell never entered.
    pub fill: Option<(UiColorType, f32)>,
    /// The edge.
    pub edge: (UiColorType, f32),
}

/// The look of a cell: `None` for a cell never entered, else the cluster
/// types with a body in it. One tone per type ([`chart_cell_tone`]).
pub fn chart_cell_look(visited: Option<&[ClusterType]>) -> ChartCellLook {
    match visited.map(chart_cell_tone) {
        None => ChartCellLook {
            fill: None,
            edge: CHART_UNVISITED_EDGE,
        },
        Some(None) => ChartCellLook {
            fill: Some(CHART_VISITED_FILL),
            edge: CHART_VISITED_EDGE,
        },
        Some(Some(cluster)) => {
            let tone = chart_cluster_color(cluster);
            ChartCellLook {
                fill: Some((tone, CHART_CLUSTER_FILL_ALPHA)),
                edge: (tone, CHART_CLUSTER_EDGE_ALPHA),
            }
        }
    }
}

/// A flat square ring on the floor, facing up: `side` across its outer edge,
/// `width` wide, centred on the origin.
pub fn chart_frame_mesh(side: f32, width: f32) -> Mesh {
    let outer = side * 0.5;
    let inner = (outer - width).max(0.0);
    let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let positions: Vec<[f32; 3]> = corners
        .iter()
        .map(|(x, z)| [x * outer, 0.0, z * outer])
        .chain(corners.iter().map(|(x, z)| [x * inner, 0.0, z * inner]))
        .collect();
    let mut indices = Vec::with_capacity(24);
    for side in 0..4u32 {
        let next = (side + 1) % 4;
        // Counter-clockwise seen from above, so the ring faces +Y.
        indices.extend_from_slice(&[side, side + 4, next, next, side + 4, next + 4]);
    }
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::default())
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; 8])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; 8])
        .with_inserted_indices(Indices::U32(indices))
}

/// The meshes and materials a chart's cells share, so a grid of cells draws
/// one mesh per part and one material per colour.
pub struct ChartPainter {
    fill: Handle<Mesh>,
    edge: Handle<Mesh>,
    outline: Handle<Mesh>,
    glow: Handle<Mesh>,
    you: Handle<Mesh>,
    materials: HashMap<(UiColorType, u32), Handle<StandardMaterial>>,
}

impl ChartPainter {
    /// The shared cell meshes, added to `meshes`.
    pub fn new(meshes: &mut Assets<Mesh>) -> Self {
        Self {
            fill: meshes.add(Plane3d::default().mesh().size(CHART_CELL, CHART_CELL)),
            edge: meshes.add(chart_frame_mesh(CHART_CELL, CHART_EDGE_W)),
            outline: meshes.add(chart_frame_mesh(CHART_CELL, CHART_OUTLINE_W)),
            glow: meshes.add(chart_frame_mesh(
                CHART_CELL + CHART_GLOW_W * 2.0,
                CHART_GLOW_W,
            )),
            you: meshes.add(chart_frame_mesh(
                CHART_CELL - CHART_OUTLINE_W * 2.0,
                CHART_EDGE_W,
            )),
            materials: HashMap::default(),
        }
    }

    /// The unlit material of `color` at `alpha`, one per pair.
    pub fn material(
        &mut self,
        materials: &mut Assets<StandardMaterial>,
        theme: &ActiveUiTheme,
        color: UiColorType,
        alpha: f32,
    ) -> Handle<StandardMaterial> {
        self.materials
            .entry((color, alpha.to_bits()))
            .or_insert_with(|| materials.add(unlit(theme.color_alpha(color, alpha))))
            .clone()
    }

    /// The parts of one cell standing at `at`, bottom first: its fill, its
    /// edge, the own ship's outline and the selection's glow and outline.
    /// Each part stands a little over the one under it, so the blend order
    /// holds from any angle over the floor.
    pub fn cell(
        &mut self,
        materials: &mut Assets<StandardMaterial>,
        theme: &ActiveUiTheme,
        look: ChartCellLook,
        at: Vec3,
        you: bool,
        selected: bool,
    ) -> Vec<(Handle<Mesh>, Handle<StandardMaterial>, Transform)> {
        let mut parts = Vec::with_capacity(5);
        let lifted = |step: f32| Transform::from_translation(at + Vec3::Y * step * 0.05);
        if let Some((color, alpha)) = look.fill {
            let material = self.material(materials, theme, color, alpha);
            parts.push((self.fill.clone(), material, lifted(0.0)));
        }
        let (color, alpha) = look.edge;
        let material = self.material(materials, theme, color, alpha);
        parts.push((self.edge.clone(), material, lifted(1.0)));
        if you {
            let material = self.material(materials, theme, CHART_YOU_COLOR, 1.0);
            parts.push((self.you.clone(), material, lifted(2.0)));
        }
        if selected {
            let glow = self.material(materials, theme, UiColorType::Text, CHART_GLOW_ALPHA);
            parts.push((self.glow.clone(), glow, lifted(3.0)));
            let outline = self.material(materials, theme, UiColorType::Text, 1.0);
            parts.push((self.outline.clone(), outline, lifted(4.0)));
        }
        parts
    }
}

/// Where a cell sits in chart space, from the centre cell.
pub fn chart_cell_position(cell: SectorCoord, centre: SectorCoord) -> Vec3 {
    Vec3::new(
        (cell.x - centre.x) as f32,
        (cell.y - centre.y) as f32,
        (cell.z - centre.z) as f32,
    ) * CHART_CELL
}

/// One visited cell a chart scene draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChartSceneCell {
    /// The cell.
    pub at: SectorCoord,
    /// The type of every cluster with a body in it; the fill takes one
    /// tone ([`chart_cell_tone`]).
    pub clusters: Vec<ClusterType>,
}

/// What a chart mark stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChartSceneMarkType {
    /// A station: a cube, faint when dead, ringed when it refuses a dock.
    Station {
        /// Dead when found.
        dead: bool,
        /// The player's.
        owned: bool,
        /// Refusing the player a dock right now.
        refusing: bool,
    },
    /// A derelict hull: a tetrahedron.
    Wreck,
    /// A held job: a post in its target's cell.
    Job,
}

impl ChartSceneMarkType {
    /// The colour the mark and its label read in.
    pub const fn color(self) -> UiColorType {
        match self {
            Self::Station { dead, owned, .. } => chart_station_color(dead, owned),
            Self::Wreck => CHART_WRECK_COLOR,
            Self::Job => CHART_JOB_COLOR,
        }
    }
}

/// One mark a chart scene draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChartSceneMark {
    /// The cell it stands in.
    pub at: SectorCoord,
    /// What it is.
    pub kind: ChartSceneMarkType,
    /// Its chart code, `STN-1`, as the Map labels it; empty draws no label.
    pub code: String,
}

/// Everything a chart scene draws.
#[derive(Clone, Debug, PartialEq)]
pub struct ChartSceneView {
    /// The cell at the origin of chart space.
    pub centre: SectorCoord,
    /// How many cells the grid reaches out from the centre on each
    /// horizontal axis.
    pub reach: i32,
    /// Every visited cell, on the grid or off it. A grid cell not listed is
    /// drawn as a faint edge.
    pub cells: Vec<ChartSceneCell>,
    /// Every mark, in draw order: marks sharing a cell stand side by side in
    /// this order.
    pub marks: Vec<ChartSceneMark>,
    /// The cell outlined in the ink, if one is selected.
    pub selected: Option<SectorCoord>,
    /// Where the own ship stands in chart space, if it is drawn.
    pub you: Option<Vec3>,
}

/// Where one mark of a [`ChartSceneView`] stands, in the order of its marks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChartMarkPlacement {
    /// The mark's anchor: its cell, shifted beside the cell's other marks
    /// and lifted over the floor.
    pub at: Vec3,
    /// Its place among the marks of its cell.
    pub slot: usize,
    /// How many marks share its cell.
    pub in_cell: usize,
}

/// An unlit material, so a chart's meshes read at full colour without a
/// light on the layer they live on.
fn unlit(color: Color) -> StandardMaterial {
    StandardMaterial {
        base_color: color,
        unlit: true,
        alpha_mode: AlphaMode::Blend,
        ..default()
    }
}

/// Spawn the meshes of `view` under `root` on `layer`: a flat cell per grid
/// cell and per visited cell, a mark per find and the own ship. Answers where
/// each mark stands, in the order of `view.marks`, so the host can label
/// them.
#[expect(
    clippy::too_many_arguments,
    reason = "one builder taking the scene assets, the theme, the view and its place"
)]
pub fn spawn_chart_scene(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    materials: &mut Assets<StandardMaterial>,
    theme: &ActiveUiTheme,
    view: &ChartSceneView,
    layer: RenderLayers,
    root: Entity,
) -> Vec<ChartMarkPlacement> {
    let mut spawn_mesh = |mesh: Handle<Mesh>, material: Handle<StandardMaterial>, at: Transform| {
        commands.spawn((
            Mesh3d(mesh),
            MeshMaterial3d(material),
            at,
            layer.clone(),
            ChildOf(root),
        ));
    };
    let centre = view.centre;
    let reach = view.reach;

    // The cells: every cell of the grid, plus every visited cell off it.
    let mut painter = ChartPainter::new(meshes);
    let mut coords: Vec<SectorCoord> = view.cells.iter().map(|cell| cell.at).collect();
    for dx in -reach..=reach {
        for dz in -reach..=reach {
            let coord = SectorCoord::new(centre.x + dx, centre.y, centre.z + dz);
            if !coords.contains(&coord) {
                coords.push(coord);
            }
        }
    }
    let you_cell = view.you.map(|you| {
        SectorCoord::new(
            centre.x + (you.x / CHART_CELL).round() as i32,
            centre.y + (you.y / CHART_CELL).round() as i32,
            centre.z + (you.z / CHART_CELL).round() as i32,
        )
    });
    for coord in coords {
        let visited = view
            .cells
            .iter()
            .find(|cell| cell.at == coord)
            .map(|cell| cell.clusters.as_slice());
        let parts = painter.cell(
            materials,
            theme,
            chart_cell_look(visited),
            chart_cell_position(coord, centre),
            you_cell == Some(coord),
            view.selected == Some(coord),
        );
        for (mesh, material, at) in parts {
            spawn_mesh(mesh, material, at);
        }
    }

    // The marks, side by side in their cell.
    let station_mesh = meshes.add(Cuboid::new(9.0, 9.0, 9.0));
    let refusal_ring = meshes.add(Torus::new(8.0, 9.5));
    let wreck_mesh = meshes.add(Tetrahedron::default());
    let job_mesh = meshes.add(Cuboid::new(4.0, 14.0, 4.0));
    let mut placements = Vec::with_capacity(view.marks.len());
    for (index, mark) in view.marks.iter().enumerate() {
        let in_cell = view
            .marks
            .iter()
            .filter(|other| other.at == mark.at)
            .count();
        let slot = view.marks[..index]
            .iter()
            .filter(|other| other.at == mark.at)
            .count();
        let shift = (slot as f32 - (in_cell - 1) as f32 * 0.5) * CHART_MARK_SPACING;
        let at = chart_cell_position(mark.at, centre) + Vec3::new(shift, CHART_MARK_LIFT, 0.0);
        let color = mark.kind.color();
        match mark.kind {
            ChartSceneMarkType::Station { dead, refusing, .. } => {
                let alpha = if dead { CHART_DEAD_STATION_ALPHA } else { 1.0 };
                spawn_mesh(
                    station_mesh.clone(),
                    materials.add(unlit(theme.color_alpha(color, alpha))),
                    Transform::from_translation(at),
                );
                if refusing {
                    spawn_mesh(
                        refusal_ring.clone(),
                        materials.add(unlit(theme.color(UiColorType::Danger))),
                        Transform::from_translation(at - Vec3::Y * 4.0),
                    );
                }
            }
            ChartSceneMarkType::Wreck => {
                spawn_mesh(
                    wreck_mesh.clone(),
                    materials.add(unlit(theme.color(color))),
                    Transform::from_translation(at).with_scale(Vec3::splat(10.0)),
                );
            }
            ChartSceneMarkType::Job => {
                spawn_mesh(
                    job_mesh.clone(),
                    materials.add(unlit(theme.color(color))),
                    Transform::from_translation(at + Vec3::Y * 3.0),
                );
            }
        }
        placements.push(ChartMarkPlacement { at, slot, in_cell });
    }

    // The own ship, where it stands in its cell.
    if let Some(you) = view.you {
        spawn_mesh(
            meshes.add(Sphere::new(3.5)),
            materials.add(unlit(theme.color(CHART_YOU_COLOR))),
            Transform::from_translation(you + Vec3::Y * CHART_MARK_LIFT * 0.5),
        );
    }
    placements
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cell reads one look by what the player knows of it: never entered
    /// is a faint edge with no fill, visited and empty a faint fill, and a
    /// cluster body the fill and edge in its type's tone, the first type in
    /// `ClusterType::ALL` order winning in a cell with several.
    #[test]
    fn a_cell_reads_one_flat_tone_by_what_it_holds() {
        assert_eq!(chart_cell_look(None).fill, None);
        assert_eq!(chart_cell_look(None).edge, CHART_UNVISITED_EDGE);
        assert_eq!(chart_cell_look(Some(&[])).fill, Some(CHART_VISITED_FILL));
        let planet = chart_cell_look(Some(&[ClusterType::PlanetHeavy]));
        assert_eq!(
            planet.fill,
            Some((UiColorType::Info, CHART_CLUSTER_FILL_ALPHA))
        );
        assert_eq!(planet.edge, (UiColorType::Info, CHART_CLUSTER_EDGE_ALPHA));
        assert_eq!(
            chart_cell_tone(&[ClusterType::DerelictField, ClusterType::RockOnly]),
            Some(ClusterType::RockOnly)
        );
    }
}
