//! The docking sight: two plates and the line between them, drawn in world
//! space across the pair of ports `DOCK` would actually take.
//!
//! # What a pilot is solving
//!
//! A capture asks for three things at once - the two faces near enough, the
//! two axes opposed enough, and the two hulls calm enough - and the hull is
//! flown with a mouse that steers and an RCS that translates. Numbers answer
//! none of that in time. What answers it is a shape you fly INTO alignment:
//!
//! - a cross drawn flat across each port's retracted face, so a face reads as
//!   a PLATE rather than a point. Two plates that look parallel are two axes
//!   that are opposed;
//! - the line joining the two faces. Fly until it stands PERPENDICULAR to both
//!   plates and the pair is lined up; then close it and the pair is docked.
//!
//! So the whole approach is one sentence: square the plates, stand the line
//! up, close the gap.
//!
//! # Roll is not drawn
//!
//! Each plate's cross is built from a reference direction shared by both ends
//! (the player hull's own up), NOT from the port's own clocking. A cylindrical
//! port has no keyed feature, the capture envelope ignores roll, and a cross
//! that turned with its hull would show a misalignment that does not exist and
//! cannot be corrected - the pilot has no roll control to correct it with.
//!
//! # The ticks
//!
//! The gap line carries a tick every `capture_distance` out from the target
//! face. They are fixed-length in world units, so perspective shrinks them
//! with range: that is the depth cue. The count is the read - one tick left
//! means the next capture distance is the last one.
//!
//! # Where the numbers come from
//!
//! [`DockingPorts::nearest_pair`], which is the mechanic's own search with the
//! eligibility gate off. The sight therefore draws the pair `DOCK` would pick
//! and grades it against the same envelope, and it appears while the pair is
//! still far out of reach - which is the whole of an approach. An instrument
//! with its own copy of the pose math would eventually disagree with the verb
//! it is drawing.
//!
//! Those poses are avian's, one fixed step behind the eased hull this runs
//! beside. At the metre-per-second speeds a capture happens at, that is well
//! under a centimetre of lag, and it buys a sight that cannot lie about the
//! gate.

use bevy::{light::NotShadowCaster, prelude::*};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use super::holo_instruments::segment_transform;

/// `DockingSightPlugin` and the component its segments carry.
pub mod prelude {
    pub use super::{DockingSightPart, DockingSightPlugin};
}

/// How far out the sight starts drawing, engine units. Eight capture
/// distances: far enough that the plates are already square by the time the
/// gap matters, near enough that it is not scenery.
const DRAW_RANGE: f32 = 8.0;

/// Line radius, world units. The bore sight's, because the two instruments
/// are the same kind of thing - a line you look PAST, not at.
const LINE_RADIUS: f32 = 0.03;

/// Arm span of a face plate, world units.
///
/// Sized against the HULL, not against the port. Your own plate stands on your
/// own bow, and a chase camera looks at that bow THROUGH your ship: a cross
/// that fits inside the hull's silhouette is a cross you never see. At two and
/// a half cells the arms clear a small hull's shoulders, which is what makes
/// the near plate readable at all.
const PLATE_SPAN: f32 = 2.5;

/// How far off its own face a plate floats, world units. Enough that the cross
/// is not coplanar with the hatch it is drawn on - the measurement is the gap
/// line's, and it still runs face to face.
const PLATE_LIFT: f32 = 0.05;

/// Length of a range tick across the gap line, world units.
const TICK_SPAN: f32 = 0.4;

/// How much thinner a tick is than the lines it measures.
const TICK_THINNING: f32 = 0.6;

/// Most ticks drawn on one gap line. [`DRAW_RANGE`] over the smallest useful
/// capture distance; past this the ruler is noise.
const MAX_TICKS: u8 = 12;

/// Opacity of every part of the sight.
const SIGHT_ALPHA: f32 = 0.7;

/// One drawn part of the sight, and its IDENTITY for the reconcile pass: a
/// part is spawned when it starts being drawn, despawned when it stops, and
/// only re-posed in between.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub enum DockingSightPart {
    /// One arm of the cross drawn across a port's face. `port` is `0` for the
    /// player's own port and `1` for the locked ship's; `arm` is the two
    /// directions of the cross.
    Plate {
        /// Which end of the pair this plate sits on.
        port: u8,
        /// Which arm of that plate's cross.
        arm: u8,
    },
    /// The line joining the two faces: the angle read and the distance read.
    Gap,
    /// One range tick across the gap line, `step` capture distances out from
    /// the target face.
    Tick {
        /// How many capture distances out this tick stands.
        step: u8,
    },
}

/// Whether the gate a part is drawn for is satisfied.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SightTone {
    /// This part of the capture is satisfied right now.
    Holds,
    /// It is not yet.
    Wanting,
}

impl SightTone {
    fn of(holds: bool) -> Self {
        if holds {
            Self::Holds
        } else {
            Self::Wanting
        }
    }

    fn index(self) -> usize {
        match self {
            Self::Holds => 0,
            Self::Wanting => 1,
        }
    }

    /// The hue: nav cyan while a gate is still open, own-green once it is
    /// met. Same two meanings the rest of the HUD gives those hues.
    fn color(self) -> Color {
        match self {
            Self::Holds => nova_ui::theme::semantic::ALLY,
            Self::Wanting => crate::NAV_CYAN,
        }
    }
}

/// Shared mesh and materials, built on the first frame a sight is drawn. A
/// `Resource` rather than a `Local`, so an app that never docks never
/// allocates them.
#[derive(Resource, Default)]
struct DockingSightAssets {
    line_mesh: Option<Handle<Mesh>>,
    /// Indexed by [`SightTone`].
    line_material: [Option<Handle<StandardMaterial>>; 2],
}

impl DockingSightAssets {
    fn line_mesh(&mut self, meshes: &mut Assets<Mesh>) -> Handle<Mesh> {
        self.line_mesh
            .get_or_insert_with(|| meshes.add(Cylinder::new(LINE_RADIUS, 1.0)))
            .clone()
    }

    fn line_material(
        &mut self,
        materials: &mut Assets<StandardMaterial>,
        tone: SightTone,
    ) -> Handle<StandardMaterial> {
        self.line_material[tone.index()]
            .get_or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: tone.color().with_alpha(SIGHT_ALPHA),
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    fog_enabled: false,
                    ..default()
                })
            })
            .clone()
    }
}

/// The two in-plane directions of a plate: `reference` flattened onto the face
/// and the axis crossed with it.
///
/// `None` when the reference lies along the axis and leaves nothing to
/// flatten - the caller tries the other reference rather than drawing a cross
/// with an arbitrary clocking.
fn plate_arms(axis: Vec3, reference: Vec3) -> Option<(Vec3, Vec3)> {
    let flattened = (reference - axis * reference.dot(axis)).try_normalize()?;
    Some((flattened, axis.cross(flattened)))
}

/// One part to draw this frame.
struct Drawn {
    part: DockingSightPart,
    pose: Transform,
    tone: SightTone,
}

/// Lay out the whole sight for one pair.
fn draw_pair(pair: &DockingPair, up: Vec3, forward: Vec3) -> Vec<Drawn> {
    let mut drawn = Vec::new();

    let facing = SightTone::of(pair.facing_holds());
    // Both plates take the SAME reference, which is what makes "these two
    // look parallel" mean "these two axes are opposed" and nothing else.
    for (port, pose) in [(0_u8, pair.first), (1, pair.second)] {
        let Some((first_arm, second_arm)) =
            plate_arms(pose.axis, up).or_else(|| plate_arms(pose.axis, forward))
        else {
            continue;
        };
        let centre = pose.face + pose.axis * PLATE_LIFT;
        for (arm, direction) in [(0_u8, first_arm), (1, second_arm)] {
            let reach = direction * PLATE_SPAN * 0.5;
            drawn.push(Drawn {
                part: DockingSightPart::Plate { port, arm },
                pose: segment_transform(centre - reach, centre + reach),
                tone: facing,
            });
        }
    }

    // Docked-close, the gap line has no direction left to point in and the
    // plates already sit on top of each other. Nothing to draw and nothing
    // left to fly.
    let Some(closing) = (pair.first.face - pair.second.face).try_normalize() else {
        return drawn;
    };
    // The gap line answers one question - may I close - and both halves of
    // that answer live on it: near enough, and calm enough to be allowed to.
    let approach = SightTone::of(pair.gap_holds() && pair.motion_holds());
    drawn.push(Drawn {
        part: DockingSightPart::Gap,
        pose: segment_transform(pair.second.face, pair.first.face),
        tone: approach,
    });

    let Some((tick_arm, _)) = plate_arms(closing, up).or_else(|| plate_arms(closing, forward))
    else {
        return drawn;
    };
    let spacing = pair.envelope.capture_distance;
    for step in 1..=MAX_TICKS {
        let out = f32::from(step) * spacing;
        if out >= pair.gap {
            break;
        }
        let centre = pair.second.face + closing * out;
        let reach = tick_arm * TICK_SPAN * 0.5;
        let mut pose = segment_transform(centre - reach, centre + reach);
        pose.scale.x *= TICK_THINNING;
        pose.scale.z *= TICK_THINNING;
        drawn.push(Drawn {
            part: DockingSightPart::Tick { step },
            pose,
            tone: approach,
        });
    }
    drawn
}

/// Reconcile the sight against the world, the way every other world-space
/// instrument does: a lock drops, a port is destroyed and a dock completes
/// between frames, and none of those are events this can subscribe to.
fn sync_docking_sight(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut assets: ResMut<DockingSightAssets>,
    ports: DockingPorts,
    q_player: Query<
        (
            Entity,
            &GlobalTransform,
            Option<&TravelLock>,
            Option<&ShipCapabilities>,
            Has<DockedShip>,
        ),
        (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>),
    >,
    // `Without<ChildOf>` is what keeps this disjoint from the mount chain
    // [`DockingPorts`] walks, which reads `Transform` on every parented
    // entity in the world. A sight part is spawned at the world root and has
    // no mount, so the two can never name the same entity - but Bevy grades
    // access by filter, not by archetype, and needs to be told.
    mut q_parts: Query<
        (
            Entity,
            &DockingSightPart,
            &mut Transform,
            &mut MeshMaterial3d<StandardMaterial>,
        ),
        Without<ChildOf>,
    >,
) {
    let drawn = q_player
        .single()
        .ok()
        .and_then(|(ship, global, travel, capabilities, docked)| {
            // A held hull has nothing to line up: the joint is already the
            // alignment, and the one key that still does anything undocks.
            if docked || !capabilities.copied().unwrap_or_default().dock_enabled {
                return None;
            }
            // The lock is the target selector. Without one there is no pair
            // to draw, which is also why `DOCK` needs one.
            let target = travel.and_then(|travel| travel.0)?;
            let pair = ports.nearest_pair(ship, target)?;
            (pair.gap <= DRAW_RANGE).then(|| {
                let (_, rotation, _) = global.to_scale_rotation_translation();
                draw_pair(&pair, rotation * Vec3::Y, rotation * Vec3::NEG_Z)
            })
        })
        .unwrap_or_default();

    // Re-pose what is already there; drop what stopped being drawn. The
    // material is written only when the tone actually changes, so a sight
    // holding one state does not flag itself dirty every frame.
    for (entity, part, mut transform, mut material) in &mut q_parts {
        match drawn.iter().find(|d| d.part == *part) {
            Some(d) => {
                *transform = d.pose;
                let wanted = assets.line_material(&mut materials, d.tone);
                if material.0 != wanted {
                    material.0 = wanted;
                }
            }
            None => commands.entity(entity).despawn(),
        }
    }

    for d in &drawn {
        if q_parts.iter().any(|(_, part, ..)| *part == d.part) {
            continue;
        }
        let mesh = assets.line_mesh(&mut meshes);
        let material = assets.line_material(&mut materials, d.tone);
        commands.spawn((
            Name::new("Docking Sight"),
            // HUD-managed like every other world-space instrument, so the
            // hide-HUD toggle and a cinematic take it away with the rest.
            crate::HudTier::Instrument,
            d.part,
            Mesh3d(mesh),
            MeshMaterial3d(material),
            d.pose,
            NotShadowCaster,
        ));
    }
}

/// Draws the world-space docking sight across the port pair `DOCK` would take
/// between the player ship and its lock. Inits `DockingSightAssets`, registers
/// [`DockingSightPart`], and runs `sync_docking_sight` in `Update` within
/// [`super::NovaHudSystems`].
#[derive(Default)]
pub struct DockingSightPlugin;

impl Plugin for DockingSightPlugin {
    fn build(&self, app: &mut App) {
        trace!("DockingSightPlugin: build");

        app.init_resource::<DockingSightAssets>();
        app.register_type::<DockingSightPart>();
        app.add_systems(Update, sync_docking_sight.in_set(super::NovaHudSystems));
    }
}
