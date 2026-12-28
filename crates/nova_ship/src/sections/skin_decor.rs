//! DECORATION: the greebles a style places on a derived skin.
//!
//! A decoration is a [`SectionFixture`] in the full sense - health, mass, a
//! collider, shot off and gone - and it is a child of the PLATE it stands on,
//! so a plate coming off takes its greebles and a destroyed section takes both.
//! Nothing here is behaviour: if shooting a thing off should cost the ship a
//! capability it is a section, not decoration.
//!
//! # Placement is a seeded solve
//!
//! [`solve_decor`] builds the [`skin_surface`] graph of the plates, runs
//! [`solve_greebles`] with the style's compiled rules and a seed hashed from
//! the style id alone, and turns each placed greeble into a plate index, a
//! fixture index and a quarter turn in the plate's own frame. There is no random
//! stream: every draw hashes the seed and the plate's key, so the same hull
//! wearing the same style always wears the same greebles, and the editor can
//! re-solve on every structure change without a flicker.
//!
//! # The plate fits the piece
//!
//! The solve runs BEFORE the plates are meshed. A plate that takes a piece is
//! reshaped so its plateau covers the piece's turned footprint
//! ([`ShellShape::seated`]): its chamfers, ramp ends and corner caps steepen,
//! and its feet stay put, so its seams with the neighbours keep their heights.
//! A piece no slope can seat on a plate is not a candidate for that plate: the
//! solve never draws it there. A piece wider than a cell seats nowhere, and
//! content lint refuses the style that names it.
//!
//! # Decoration never costs a dock
//!
//! A piece is cosmetic, so it gives way wherever it would change what a
//! docking port can take ([`DecorKeepOut`]). It never stands, nor reshapes
//! its plate to stand, in a port's DOCK corridor for a hull whose port is its
//! foremost point, and it never reaches past the room the bare hull takes
//! about any of its own ports. So a station's ports stay clear for the hulls
//! its layout planned for, and a docking hull measures live as its design
//! measures: every design check (the station layout, parking, the kept port)
//! reads the same hull the corridor planner later casts.
//!
//! [`ShellShape::seated`]: super::shell_shape::ShellShape::seated

use std::f32::consts::FRAC_PI_2;

use avian3d::prelude::{Collider, ColliderDensity};
use bevy::{prelude::*, world_serialization::WorldInstanceReady};
use nova_gameplay::prelude::{destructible_body, AssetRef, Health};

use crate::sections::{
    base_section::{PlacedSectionCollider, SectionCollider, SectionConfig},
    docking_section::{box_corners, CorridorSweep, DesignPort, PortExtent, PortPose, BERTH_GAP},
    faction_palette::DECOR_KEY_COLOR,
    fixture::prelude::SectionFixture,
    greeble_solver::{greeble_seed, solve_greebles, GreebleSolution},
    shell_shape::{ShellShape, ShellSurface, REACH},
    shell_skin::{plate_box, worn_style, SkinAssets, SkinPlate, SkinStructure},
    skin_style::{
        DecorTintType, GameStyles, ShipStyle, ShipStyleConfig, StyleFixtureConfig, StyleGreebles,
        DECOR_DENSITY,
    },
    skin_surface::{skin_surface, slot_direction, SkinSurface},
};

/// The solve, the placement it answers with, the decoration bundle, and the
/// per-fixture tally a style author tunes against.
pub mod prelude {
    pub use super::{
        decor_body, decor_footprint, decor_pose, decor_tally, solve_decor, solve_seated_greebles,
        DecorKeepOut, DecorPlacement, DecorTint, ShipDecorMarker,
    };
}

/// The smallest a decoration's collider box may be on any axis, in cells.
///
/// A zero-volume collider has no mass and nothing to hit, so a fixture authored
/// without one would be art a round passes through. Clamped rather than refused:
/// a style is data, and bad data must not stop a ship spawning.
const MIN_COLLIDER: f32 = 0.02;

/// One decoration the solve placed, as INDICES into the plates and the style's
/// fixtures.
///
/// Indices rather than entities or clones, because the same answer has to serve
/// a live ship (which spawns fixtures) and the editor's preview (which spawns
/// pictures of them), and neither should have to hand the solve its world.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DecorPlacement {
    /// Which plate takes the piece, indexing the plates passed in.
    pub plate: usize,
    /// Which of the style's fixtures it is, indexing
    /// [`ShipStyleConfig::fixtures`].
    pub fixture: usize,
    /// Quarter turns about the plate's own outward axis that point the
    /// model's `+Z` at the cell slot holding the greeble's `up` link point.
    pub turns: u8,
}

/// What decoration on one hull keeps clear of, per docking port of the hull:
/// the port's DOCK corridor for a hull whose port is its foremost point and
/// that is as wide as this whole hull, and the room the bare hull (sections
/// and underived plates, as [`design_envelope`] reads it) takes about the
/// port ([`PortExtent`]). Root frame, the frame the skin's lattice stands in.
///
/// The corridor keeps a station's ports clear for any visitor the layout
/// planned for ([`DesignPort::meets_own_hull`] checks the bare hull the same
/// way); the room keeps a docking hull's live extent, which the corridor
/// planner measures over every collider, equal to its design extent.
///
/// [`design_envelope`]: super::parked_hull::design_envelope
pub struct DecorKeepOut {
    /// The lattice phase the plates stand on.
    phase: Vec3,
    /// What each docking port keeps.
    ports: Vec<PortKeepOut>,
}

/// How near the corridor's surface, engine units, a box is left to the shape
/// cast: more than the cast's own rounding.
const CAST_SLACK: f32 = 0.01;

/// One docking port's half of a [`DecorKeepOut`].
struct PortKeepOut {
    corridor: CorridorSweep,
    /// [`CorridorSweep::bound`]: the corridor's axis segment and the distance
    /// from it past which nothing meets the corridor.
    bound: (Vec3, Vec3, f32),
    pose: PortPose,
    /// The bare hull's room about the port.
    room: PortExtent,
}

impl PortKeepOut {
    /// Whether `boxed` (root frame) stays inside the bare hull's room and
    /// clear of the corridor.
    fn admits(&self, boxed: PlacedSectionCollider) -> bool {
        let corners = box_corners(boxed);
        PortExtent::measure(self.pose, corners).is_some_and(|piece| self.room.holds(&piece))
            && self.clears_corridor(boxed, &corners)
    }

    /// Whether `boxed`, whose corners are `corners`, stands clear of the
    /// corridor. The shape cast is the slow half, so it runs only for a box
    /// that no plain measure settles: the corridor is a cylinder with flat
    /// ends, and nearly every piece stands wholly behind the near one.
    fn clears_corridor(&self, boxed: PlacedSectionCollider, corners: &[Vec3; 8]) -> bool {
        let (from, to, radius) = self.bound;
        let run = to - from;
        let length = run.length();
        let axis = run / length;
        let skin = self.corridor.config.target_distance + CAST_SLACK;
        let along = |point: Vec3| (point - from).dot(axis);
        if corners.iter().all(|corner| along(*corner) < -skin)
            || corners.iter().all(|corner| along(*corner) > length + skin)
        {
            return true;
        }
        let depth = along(boxed.position);
        let off_axis = boxed.position.distance(from + axis * depth);
        if off_axis > radius + boxed.collider.aabb_half_extents().length() + CAST_SLACK {
            return true;
        }
        if (0.0..=length).contains(&depth) && off_axis < radius - skin {
            return false;
        }
        !self.corridor.meets(
            &boxed.collider.to_collider(),
            boxed.position,
            boxed.rotation,
        )
    }
}

impl DecorKeepOut {
    /// The keep-out of a hull with no docking port: decoration stands
    /// anywhere its plate can seat it.
    pub fn portless() -> Self {
        Self {
            phase: Vec3::ZERO,
            ports: Vec::new(),
        }
    }

    /// The keep-out of the hull whose `sections` (position, rotation and
    /// config, root frame) derive `plates` on the lattice `phase` places.
    ///
    /// # Panics
    ///
    /// When a docking port's axis cannot be turned into a corridor: a port
    /// section's rotation is a unit quaternion.
    pub fn of<'a>(
        sections: impl IntoIterator<Item = (Vec3, Quat, &'a SectionConfig)>,
        plates: &[SkinPlate],
        phase: Vec3,
    ) -> Self {
        let sections: Vec<(Vec3, Quat, &SectionConfig)> = sections.into_iter().collect();
        let mut bare: Vec<PlacedSectionCollider> = sections
            .iter()
            .map(|(position, rotation, config)| PlacedSectionCollider {
                position: *position,
                rotation: *rotation,
                collider: config.base.collider.unwrap_or_default(),
            })
            .collect();
        bare.extend(plates.iter().map(|plate| plate_box(plate, phase)));
        let corners: Vec<Vec3> = bare.iter().flat_map(|boxed| box_corners(*boxed)).collect();
        let room = corners
            .iter()
            .map(|corner| corner.length())
            .fold(0.0, f32::max);
        // Any hull, its port foremost, wide enough that every corner of this
        // hull stands inside its swept radius about any port.
        let any_hull = PortExtent {
            radius: room * 2.0,
            front: 0.0,
            back: BERTH_GAP,
            reach: 0.0,
        };
        let ports = sections
            .iter()
            .enumerate()
            .filter_map(|(index, (position, rotation, config))| {
                DesignPort::of(index, *position, *rotation, config)
            })
            .map(|port| {
                let corridor = port
                    .corridor(&any_hull, (Vec3::ZERO, room))
                    .expect("DecorKeepOut::of: a docking port has an axis");
                let extent = PortExtent::measure(port.pose, corners.iter().copied())
                    .expect("a hull with a docking port has a box");
                PortKeepOut {
                    bound: corridor.bound(),
                    corridor,
                    pose: port.pose,
                    room: extent,
                }
            })
            .collect();
        Self { phase, ports }
    }

    /// Whether `boxed` (root frame) stands clear of every port's corridor
    /// and inside the bare hull's room about every port.
    fn admits(&self, boxed: PlacedSectionCollider) -> bool {
        self.ports.iter().all(|port| port.admits(boxed))
    }

    /// Whether `fixture`, turned `turns` quarter turns on `plate` reshaped
    /// to `seated`, keeps clear: the piece and the reshaped plate both.
    fn admits_piece(
        &self,
        plate: &SkinPlate,
        seated: ShellShape,
        fixture: &StyleFixtureConfig,
        turns: u8,
    ) -> bool {
        if self.ports.is_empty() {
            return true;
        }
        let seated = SkinPlate {
            shape: seated,
            ..*plate
        };
        let pose = decor_pose(&seated, turns);
        let size = fixture.collider.max(Vec3::splat(MIN_COLLIDER));
        let piece = PlacedSectionCollider {
            position: plate.cell.as_vec3()
                + self.phase
                + plate.rotation * (pose.translation + pose.rotation * Vec3::Y * size.y * 0.5),
            rotation: plate.rotation * pose.rotation,
            collider: SectionCollider::Cuboid { size },
        };
        self.admits(piece) && self.admits(plate_box(&seated, self.phase))
    }
}

/// Every decoration `style` places on the skin `plates` of `structure`, with
/// each plate that takes a piece reshaped to seat it, and none where
/// `keep_out` refuses it.
///
/// Run it before the plates are meshed or spawned: a plate's shape is only
/// final once this has seated its piece. Empty, and no plate changed, when
/// the style has no greebles. A style whose rules do not compile places
/// nothing and logs an error: content lint and the mod merge refuse such a
/// style first, so this is reached only by a style built in code.
pub fn solve_decor(
    structure: &SkinStructure,
    plates: &mut [SkinPlate],
    style: &ShipStyleConfig,
    keep_out: &DecorKeepOut,
) -> Vec<DecorPlacement> {
    let greebles = match style.compile_greebles() {
        Ok(Some(greebles)) => greebles,
        Ok(None) => return Vec::new(),
        Err(faults) => {
            for fault in faults {
                error!("solve_decor: style '{}': {fault}", style.id);
            }
            return Vec::new();
        }
    };
    let surface = skin_surface(structure, plates);
    let solution = solve_seated_greebles(plates, &surface, style, &greebles, keep_out);
    let placements = decor_placements(plates, &surface, &greebles, &solution);
    for placement in &placements {
        let half = decor_footprint(&style.fixtures[placement.fixture], placement.turns);
        let plate = &mut plates[placement.plate];
        plate.shape = plate
            .shape
            .seated(half)
            .expect("the solve places a piece only on a plate that can seat it");
    }
    placements
}

/// The greeble solve of `surface` under `style`'s rules, drawing each piece
/// only on a plate of `plates` that can seat its turned footprint, and only
/// where `keep_out` admits the piece and its reshaped plate.
///
/// The solve [`solve_decor`] runs, for a caller that wants the solution itself
/// - a diagnostic drawing of the cells and links.
pub fn solve_seated_greebles(
    plates: &[SkinPlate],
    surface: &SkinSurface,
    style: &ShipStyleConfig,
    greebles: &StyleGreebles,
    keep_out: &DecorKeepOut,
) -> GreebleSolution {
    // Many variants put the same piece on the same plate, and a box turned
    // half round is the same box: one answer per plate, fixture and odd or
    // even turn.
    let mut asked: Vec<Option<bool>> = vec![None; plates.len() * style.fixtures.len() * 2];
    let slot_turns: Vec<[u8; 4]> = plates
        .iter()
        .map(|plate| std::array::from_fn(|slot| plate_turns(plate, slot)))
        .collect();
    solve_greebles(
        surface,
        &greebles.rules,
        greeble_seed(&style.id),
        |cell, placed| {
            greebles.fixture(placed.greeble).is_none_or(|fixture| {
                let turns = slot_turns[cell][usize::from(placed.turns)];
                let question = (cell * style.fixtures.len() + fixture) * 2 + usize::from(turns % 2);
                *asked[question].get_or_insert_with(|| {
                    let plate = &plates[cell];
                    let config = &style.fixtures[fixture];
                    plate
                        .shape
                        .seated(decor_footprint(config, turns))
                        .is_some_and(|seated| keep_out.admits_piece(plate, seated, config, turns))
                })
            })
        },
    )
}

/// The placements a solved surface holds: one per cell whose greeble has a
/// fixture, turned into the plate frame.
pub(crate) fn decor_placements(
    plates: &[SkinPlate],
    surface: &SkinSurface,
    greebles: &StyleGreebles,
    solution: &GreebleSolution,
) -> Vec<DecorPlacement> {
    debug_assert_eq!(surface.len(), plates.len());
    solution
        .cells
        .iter()
        .enumerate()
        .filter_map(|(plate, placed)| {
            let placed = (*placed)?;
            let fixture = greebles.fixture(placed.greeble)?;
            Some(DecorPlacement {
                plate,
                fixture,
                turns: plate_turns(&plates[plate], usize::from(placed.turns)),
            })
        })
        .collect()
}

/// The quarter turns, in `plate`'s own frame, that point a model's `+Z` at
/// cell slot `slot` of the surface graph.
///
/// The plate frame and the cell frame share the out axis, so one of the four
/// turns lies on the slot direction. The best aligned turn is taken, which is
/// that one.
fn plate_turns(plate: &SkinPlate, slot: usize) -> u8 {
    let target = slot_direction(plate.cell - plate.anchor, slot).as_vec3();
    (0..4u8)
        .max_by(|a, b| {
            let lean = |turns: u8| {
                (plate.rotation * (Quat::from_rotation_y(quarter(turns)) * Vec3::Z)).dot(target)
            };
            lean(*a).total_cmp(&lean(*b))
        })
        .unwrap_or_default()
}

/// The per-fixture tally a debug line prints: `id taken` pairs in the style's
/// own order, `taken` index-aligned with [`ShipStyleConfig::fixtures`].
pub fn decor_tally(style: &ShipStyleConfig, taken: &[usize]) -> String {
    style
        .fixtures
        .iter()
        .zip(taken)
        .map(|(fixture, taken)| format!("{} {taken}", fixture.id))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The half extents, in cells along the plate's own `x` and `z`, of the
/// footprint `fixture` covers at `turns` quarter turns: its collider box,
/// turned as [`decor_pose`] turns the piece. An odd turn swaps the two.
///
/// The plate's own axes and not the bedded piece's: on a raked plate the
/// piece's footprint seen from the plate's out axis is shorter than this,
/// never longer, so a plateau that covers this covers the piece.
pub fn decor_footprint(fixture: &StyleFixtureConfig, turns: u8) -> Vec2 {
    let size = fixture.collider.max(Vec3::splat(MIN_COLLIDER));
    let half = Vec2::new(size.x, size.z) * 0.5;
    match turns % 2 {
        0 => half,
        _ => half.yx(),
    }
}

/// `turns` quarter turns as an angle.
fn quarter(turns: u8) -> f32 {
    f32::from(turns) * FRAC_PI_2
}

/// Where a decoration stands on the plate it is bolted to, and which way it is
/// stood up.
///
/// In the PLATE's frame, which is already the frame a greeble is authored in:
/// `+Y` is out of the plate and `y = 0` is the mounting face. The lift is the
/// height of the top under the plate's middle
/// ([`ShellShape::centre_height`]), so the piece stands ON the surface rather
/// than near it.
///
/// The piece is turned onto [`ShellShape::seat_normal`] first and yawed
/// second. Bedding it is what keeps a piece on a raked plate from standing on
/// one edge. Composed in that order because the yaw is a turn ACROSS THE
/// SURFACE - the quarter turn [`plate_turns`] chose against the plate's in-plane
/// axes - and turning first then bedding keeps that choice meaning what it
/// said.
///
/// [`ShellShape::centre_height`]: super::shell_shape::ShellShape::centre_height
/// [`ShellShape::seat_normal`]: super::shell_shape::ShellShape::seat_normal
pub fn decor_pose(plate: &SkinPlate, turns: u8) -> Transform {
    Transform::from_translation(Vec3::Y * (-REACH + plate.shape.centre_height())).with_rotation(
        Quat::from_rotation_arc(Vec3::Y, plate.shape.seat_normal())
            * Quat::from_rotation_y(quarter(turns)),
    )
}

/// Marks a decoration and carries the model that draws it and what its key
/// slots are painted with.
///
/// The model rides on the marker so the render half can be an observer with
/// nothing but this component to read, exactly as a plate's shape rides on
/// `ShipSkinMarker`. A headless server spawns the marker and stops there.
#[derive(Component, Clone, Debug, Reflect)]
#[reflect(Component)]
pub struct ShipDecorMarker {
    /// The model.
    #[reflect(ignore)]
    pub model: AssetRef<WorldAsset>,
    /// What the model's key-coloured slots take.
    pub tint: DecorTintType,
}

/// The material a [`DecorTintType::Hull`] decoration's key slots wear: the top
/// finish of the look its ship wears. Set when the piece is dressed; a piece
/// that found no look carries none and keeps the key magenta.
#[derive(Component, Clone, Debug)]
pub struct DecorTint(pub Handle<StandardMaterial>);

/// The authored collider size a decoration's [`decor_collider`] was built
/// from. Carried alongside [`ShipDecorMarker`] so a freeze can rebuild the
/// collider at thaw instead of storing the un-serializable avian `Collider`
/// itself.
#[derive(Component, Clone, Copy, Debug, PartialEq, Reflect)]
pub struct DecorColliderSize(pub Vec3);

/// The whole of a decoration that is not a look: what takes damage, weighs
/// something and stops a round.
///
/// A [`SectionFixture`], so it is never structure, never in the integrity
/// graph, never in the ship's health and - through the ancestor walk in
/// `damage_cracks` - never graded by the damage of the hull under it. Its damage
/// read is that it comes off.
///
/// GAMEPLAY, all of it: a headless server builds this and never loads a mesh.
pub fn decor_body(fixture: &StyleFixtureConfig, pose: Transform) -> impl Bundle {
    (
        Name::new(format!("Skin Decor {}", fixture.id)),
        SectionFixture,
        ShipDecorMarker {
            model: fixture.model.clone(),
            tint: fixture.tint,
        },
        DecorColliderSize(fixture.collider),
        pose,
        // Health, density and `Visibility::Inherited` in one bundle.
        destructible_body(fixture.health, DECOR_DENSITY),
        decor_collider(fixture.collider),
    )
}

/// A decoration rebuilt from a frozen record rather than placed fresh: the
/// exact `name`, `model`, `pose` and `health` [`frozen::freeze_section`](super::frozen::freeze_section)
/// captured, in place of the full-health piece [`decor_body`] would hand a
/// freshly placed one. The collider is rebuilt from `collider_size`, the
/// same way a fresh decoration's is, rather than carried in the frozen record.
///
/// `ShipDecorMarker` still lands on it, so [`dress_skin_decor`] resolves its
/// model exactly as it resolves a freshly placed one.
pub(crate) fn frozen_decor_body(
    name: String,
    marker: ShipDecorMarker,
    pose: Transform,
    health: Health,
    collider_size: Vec3,
) -> impl Bundle {
    (
        Name::new(name),
        SectionFixture,
        marker,
        DecorColliderSize(collider_size),
        pose,
        health,
        ColliderDensity(DECOR_DENSITY),
        Visibility::Inherited,
        decor_collider(collider_size),
    )
}

/// The box a decoration stops rounds with: the authored size, standing ON the
/// mount face rather than centred on the entity.
///
/// A CUBOID and not the model. A greeble is a handful of small solids with gaps
/// between them, a convex hull of one would swallow the gaps anyway, and the
/// difference at this size is centimeters. A COMPOUND of one box because that
/// is the only way to offset a collider from the entity carrying it, and a
/// piece is authored with its foot at `y = 0`.
fn decor_collider(size: Vec3) -> Collider {
    let size = size.max(Vec3::splat(MIN_COLLIDER));
    Collider::compound(vec![(
        Vec3::Y * size.y * 0.5,
        Quat::IDENTITY,
        Collider::cuboid(size.x, size.y, size.z),
    )])
}

/// Give a decoration the model that draws it, the moment one appears, and a
/// [`DecorTintType::Hull`] piece the material its key slots take.
///
/// The RENDER half, and the whole of it. The model goes on the decoration's OWN
/// entity rather than on a child: a greeble is authored in exactly the frame the
/// fixture stands in, so a child would carry an identity transform and cost an
/// entity per piece over a hull that has hundreds.
///
/// The tint is the top material of the look the nearest ancestor wears, found
/// by the same walk a plate dresses by, so the key slots share the plate's
/// material. A piece with no look above it gets no tint and stays magenta.
#[expect(
    clippy::too_many_arguments,
    reason = "an observer: the marker, the ancestor walk, the catalog and the material cache"
)]
pub(crate) fn dress_skin_decor(
    add: On<Add<ShipDecorMarker>>,
    mut commands: Commands,
    q_decor: Query<&ShipDecorMarker>,
    q_child_of: Query<&ChildOf>,
    q_style: Query<&ShipStyle>,
    styles: Option<Res<GameStyles>>,
    mut assets: ResMut<SkinAssets>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    asset_server: Res<AssetServer>,
) {
    let decor = add.entity;
    let Ok(ShipDecorMarker { model, tint }) = q_decor.get(decor) else {
        return;
    };
    commands
        .entity(decor)
        .insert(WorldAssetRoot(model.resolve(&asset_server)));
    if *tint != DecorTintType::Hull {
        return;
    }
    let look = styles
        .as_ref()
        .zip(worn_style(decor, &q_child_of, &q_style))
        .and_then(|(styles, worn)| worn.resolve(styles));
    if let Some(look) = look {
        let top = assets.material(Some(look), ShellSurface::Top, &mut materials);
        commands.entity(decor).insert(DecorTint(top));
    }
}

/// Whether `color` is the greeble key colour.
fn is_key_color(color: Color) -> bool {
    let key = DECOR_KEY_COLOR.to_linear();
    let color = color.to_linear();
    (color.red - key.red).abs() < 1e-3
        && (color.green - key.green).abs() < 1e-3
        && (color.blue - key.blue).abs() < 1e-3
}

/// Paint a tinted decoration's key slots once its model has spawned: every
/// mesh under it whose material is the key colour takes the [`DecorTint`]
/// material instead. The tint REPLACES the key outright, since a recipe slot
/// is a flat colour with no shading to keep.
pub(crate) fn tint_decor_keys(
    ready: On<WorldInstanceReady>,
    q_tint: Query<&DecorTint>,
    q_children: Query<&Children>,
    q_mesh: Query<&MeshMaterial3d<StandardMaterial>>,
    materials: Res<Assets<StandardMaterial>>,
    mut commands: Commands,
) {
    let Ok(DecorTint(tint)) = q_tint.get(ready.entity) else {
        return;
    };
    for node in q_children.iter_descendants(ready.entity) {
        let Ok(MeshMaterial3d(material)) = q_mesh.get(node) else {
            continue;
        };
        if materials
            .get(material)
            .is_some_and(|material| is_key_color(material.base_color))
        {
            commands.entity(node).insert(MeshMaterial3d(tint.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sections::{
        shell_skin::derive_skin, skin_style::block_style, skin_surface::SURFACE_SLOTS,
    };

    /// A section that mates on every face, like a hull cube.
    const OPEN: [bool; 6] = [true; 6];

    /// A slab of hull `size` cells on a side, one cell thick.
    fn slab(size: i32) -> SkinStructure {
        let mut structure = SkinStructure::default();
        for x in 0..size {
            for z in 0..size {
                structure.insert(IVec3::new(x, 0, z), OPEN);
            }
        }
        structure
    }

    /// The plain measures that spare a piece the shape cast answer as the cast
    /// does, for boxes all round a corridor and across its surfaces.
    #[test]
    fn a_piece_is_kept_out_of_a_corridor_exactly_where_the_cast_meets_it() {
        let pose = PortPose {
            face: Vec3::new(0.5, -1.0, 2.0),
            axis: Vec3::new(1.0, 2.0, -0.5).normalize(),
        };
        let hull = PortExtent {
            radius: 3.0,
            front: 0.0,
            back: BERTH_GAP,
            reach: 0.0,
        };
        let corridor = CorridorSweep::new(pose, &hull, BERTH_GAP, 9.0).expect("the port's axis");
        let keep = PortKeepOut {
            bound: corridor.bound(),
            corridor,
            pose,
            room: hull,
        };
        let side = pose.axis.any_orthonormal_vector();
        let (mut clear, mut met) = (0, 0);
        for along in -40..=140 {
            for out in 0..60 {
                let (along, out) = (along as f32 * 0.093, out as f32 * 0.097);
                let boxed = PlacedSectionCollider {
                    position: pose.face + pose.axis * along + side * out,
                    rotation: Quat::from_rotation_y(along * 1.7) * Quat::from_rotation_x(out * 2.3),
                    collider: SectionCollider::Cuboid {
                        size: Vec3::new(1.0, 0.3, 0.6),
                    },
                };
                let cast = !keep.corridor.meets(
                    &boxed.collider.to_collider(),
                    boxed.position,
                    boxed.rotation,
                );
                assert_eq!(
                    keep.clears_corridor(boxed, &box_corners(boxed)),
                    cast,
                    "a box {along} along and {out} off the axis"
                );
                *(if cast { &mut clear } else { &mut met }) += 1;
            }
        }
        assert!(clear > 1000 && met > 1000, "{clear} clear, {met} met");
    }

    /// A keyed slot under a decoration that carries a tint takes that tint
    /// the moment its model is ready, while a baked slot keeps its colour; the
    /// same keyed slot under a decoration with no tint stays the key magenta,
    /// so a missed tint shows instead of passing as paint.
    #[test]
    fn a_keyed_greeble_takes_its_tint_and_an_untinted_one_stays_magenta() {
        use bevy::world_serialization::WorldInstanceSpawner;

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default()));
        app.init_asset::<StandardMaterial>();
        app.add_observer(tint_decor_keys);
        let (key, baked, tint) = {
            let mut materials = app.world_mut().resource_mut::<Assets<StandardMaterial>>();
            let mut add = |color| {
                materials.add(StandardMaterial {
                    base_color: color,
                    ..default()
                })
            };
            (
                add(DECOR_KEY_COLOR),
                add(Color::linear_rgb(0.01, 0.1, 0.38)),
                add(Color::linear_rgb(0.05, 0.3, 0.3)),
            )
        };
        let world = app.world_mut();
        let mut piece = |tinted: bool| {
            let root = world.spawn_empty().id();
            if tinted {
                world.entity_mut(root).insert(DecorTint(tint.clone()));
            }
            // The model's own root node sits between the decoration and its
            // meshes, as a spawned glTF scene does.
            let node = world.spawn(ChildOf(root)).id();
            let keyed = world
                .spawn((MeshMaterial3d(key.clone()), ChildOf(node)))
                .id();
            let painted = world
                .spawn((MeshMaterial3d(baked.clone()), ChildOf(node)))
                .id();
            (root, keyed, painted)
        };
        let tinted = piece(true);
        let plain = piece(false);
        let instance_id = WorldInstanceSpawner::default().spawn(Handle::<WorldAsset>::default());
        for (root, _, _) in [tinted, plain] {
            world.trigger(WorldInstanceReady {
                entity: root,
                instance_id,
            });
        }
        world.flush();

        let material = |entity: Entity| {
            world
                .get::<MeshMaterial3d<StandardMaterial>>(entity)
                .expect("a mesh keeps a material")
                .0
                .clone()
        };
        assert_eq!(material(tinted.1), tint, "the keyed slot took no tint");
        assert_eq!(material(tinted.2), baked, "a baked slot was repainted");
        assert_eq!(material(plain.1), key, "an untinted keyed slot was painted");
        assert!(is_key_color(
            world
                .resource::<Assets<StandardMaterial>>()
                .get(&material(plain.1))
                .expect("the key material exists")
                .base_color
        ));
    }

    /// The same hull wearing the same style is solved to the same pieces on
    /// the same plates, and the block style dresses nearly every plate.
    #[test]
    fn the_same_hull_always_wears_the_same_decoration() {
        let mut structure = slab(6);
        structure.insert(IVec3::new(2, 1, 2), OPEN);
        let plates = derive_skin(&structure);
        let style = block_style(Vec3::splat(0.2));
        let keep_out = DecorKeepOut::portless();
        let first = solve_decor(&structure, &mut plates.clone(), &style, &keep_out);
        assert_eq!(
            first,
            solve_decor(&structure, &mut plates.clone(), &style, &keep_out)
        );
        assert!(
            first.len() * 10 >= plates.len() * 9,
            "{} of {} plates dressed",
            first.len(),
            plates.len(),
        );
    }

    /// A docking port standing on a hull keeps decoration out of the room in
    /// front of its face: a piece tall enough to stand past the port face
    /// is placed on no plate, while the same hull with no port wears it.
    /// Decoration never makes a hull reach past its own port, so it never
    /// costs a dock.
    #[test]
    fn decoration_never_stands_past_a_docking_port_face() {
        use crate::sections::{
            base_section::{BaseSectionConfig, SectionKind},
            docking_section::{DockingSectionConfig, PortPose},
        };

        let mut structure = slab(6);
        let port_cell = IVec3::new(2, 1, 2);
        structure.insert(port_cell, OPEN);
        let plates = derive_skin(&structure);
        // Taller than the port stands proud of the slab.
        let style = block_style(Vec3::new(0.4, 1.5, 0.4));
        let port = SectionConfig {
            base: BaseSectionConfig::default(),
            kind: SectionKind::Docking(DockingSectionConfig::default()),
        };
        // The port faces +Y, away from the slab.
        let turn = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
        let face = PortPose::of_section(port_cell.as_vec3(), turn);
        assert!(face.axis.abs_diff_eq(Vec3::Y, 1e-5));

        let bare = solve_decor(
            &structure,
            &mut plates.clone(),
            &style,
            &DecorKeepOut::portless(),
        );
        let keep_out = DecorKeepOut::of([(port_cell.as_vec3(), turn, &port)], &plates, Vec3::ZERO);
        let mut seated = plates.clone();
        let ported = solve_decor(&structure, &mut seated, &style, &keep_out);
        assert!(
            ported.len() < bare.len(),
            "the port refuses some piece: {} with it, {} without",
            ported.len(),
            bare.len()
        );
        let size = style.fixtures[0].collider;
        for piece in &ported {
            let plate = &seated[piece.plate];
            let pose = decor_pose(plate, piece.turns);
            let boxed = PlacedSectionCollider {
                position: plate.cell.as_vec3()
                    + plate.rotation * (pose.translation + pose.rotation * Vec3::Y * size.y * 0.5),
                rotation: plate.rotation * pose.rotation,
                collider: SectionCollider::Cuboid { size },
            };
            for corner in box_corners(boxed) {
                assert!(
                    corner.y <= face.face.y + 1e-3,
                    "a piece on plate {:?} reaches y {} past the port face at y {}",
                    plate.cell,
                    corner.y,
                    face.face.y
                );
            }
        }
    }

    /// A placed model's `+Z` lies on the cell slot its turn names, on every
    /// plate of a hull with walls, steps and corners. This is the link between
    /// the solve's cell frame and the model's own frame.
    #[test]
    fn a_turn_points_the_model_at_its_slot_on_every_plate() {
        let mut structure = slab(4);
        structure.insert(IVec3::new(1, 1, 1), OPEN);
        structure.insert(IVec3::new(1, 2, 1), OPEN);
        for plate in derive_skin(&structure) {
            for slot in 0..SURFACE_SLOTS {
                let facing = plate.rotation
                    * (Quat::from_rotation_y(quarter(plate_turns(&plate, slot))) * Vec3::Z);
                let target = slot_direction(plate.cell - plate.anchor, slot).as_vec3();
                assert!(
                    facing.abs_diff_eq(target, 1e-4),
                    "plate {} slot {slot}: model +Z {facing}, slot {target}",
                    plate.cell,
                );
            }
        }
    }

    /// A piece is BEDDED on the plate it stands on: its own `+Y` comes out along
    /// the plane under the plate's middle, so it lies on a raked surface rather
    /// than standing upright in the cell.
    #[test]
    fn a_piece_is_bedded_on_the_surface_it_stands_on() {
        // A deck with a block on it: a level middle, and plates climbing the
        // block whose middle is their level plateau.
        let mut structure = slab(6);
        structure.insert(IVec3::new(2, 1, 2), OPEN);
        let plates = derive_skin(&structure);
        let at = |cell: IVec3| {
            plates
                .iter()
                .find(|plate| plate.cell == cell)
                .expect("a plate stands here")
        };
        for cell in [IVec3::new(4, 1, 4), IVec3::new(1, 1, 2)] {
            let plate = at(cell);
            let up = plate.rotation * decor_pose(plate, 0).rotation * Vec3::Y;
            assert!(
                up.abs_diff_eq(Vec3::Y, 1e-4),
                "a piece on the level middle of `{}` was turned to {up}",
                plate.shape.id(),
            );
        }

        // The low side of a diagonal stair is one raked surface, and a piece
        // on it leans exactly as far as the plate does.
        use crate::sections::shell_shape::{ShellEdgeType, ShellShape, FULL};
        let ramp = SkinPlate {
            cell: IVec3::ZERO,
            anchor: IVec3::NEG_Y,
            shape: ShellShape::new(
                FULL,
                [FULL, FULL, 0, FULL],
                [
                    ShellEdgeType::Wall,
                    ShellEdgeType::Plain,
                    ShellEdgeType::Ramp,
                    ShellEdgeType::Plain,
                ],
                [FULL; 4],
            )
            .expect("a legal shape"),
            rotation: Quat::IDENTITY,
        };
        assert!(ramp.shape.is_coplanar() && ramp.shape.tilt() > 0.7);
        let pose = decor_pose(&ramp, 0);
        assert!(
            (pose.rotation * Vec3::Y).abs_diff_eq(ramp.shape.top_normal(), 1e-4),
            "a piece on a ramp stands up {} against a surface facing {}",
            pose.rotation * Vec3::Y,
            ramp.shape.top_normal(),
        );
        let leaned = (pose.rotation * Vec3::Y)
            .dot(Vec3::Y)
            .clamp(-1.0, 1.0)
            .acos();
        assert!(
            (leaned - ramp.shape.tilt()).abs() < 1e-4,
            "the piece turned {leaned} rad on a plate leaning {} rad",
            ramp.shape.tilt(),
        );
    }

    /// A decoration stands ON the plate's surface, not inside it and not
    /// floating above it.
    #[test]
    fn a_piece_sits_on_the_surface_of_its_plate() {
        let structure = slab(5);
        let plates = derive_skin(&structure);
        let flat = plates
            .iter()
            .find(|plate| plate.cell == IVec3::new(2, 1, 2))
            .expect("a 5x5 deck has flat plate on its roof");
        let pose = decor_pose(flat, 0);
        assert!(
            (pose.translation.y - (-REACH + 0.5)).abs() < 1e-5,
            "a piece at {} is not on the plate's own top",
            pose.translation,
        );
    }
}
