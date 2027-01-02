//! The pickup sight: a face plate on each of the player's cargo intakes with
//! a canister in its reach, and a line from that face to every such
//! canister, drawn in world space the way
//! [`docking_sight`](super::docking_sight) draws its own pair - alignment you
//! fly INTO rather than a number you read.
//!
//! # Where the numbers come from
//!
//! [`CargoPickupReadiness`], the same fixed pass that decides a take and the
//! pull (`run_cargo_intakes` in `nova_ship::sections::cargo_intake_section`).
//! It publishes every live intake/canister pair with its `in_reach` flag:
//! the canister is in front of the intake's face and within its
//! `pull_range`. The sight draws exactly the pairs in reach instead of
//! computing a separate gate, so a line shows for every canister the intake
//! reaches. A pair is trusted only while both ends still validate live (the
//! canister with positive [`Health::current`], the intake with
//! [`CargoIntakeSectionMarker`], without [`SectionInactiveMarker`], and still
//! parented to the same ship the pair names): `CargoPickupReadiness` is a
//! snapshot from the last fixed pass and `Update` runs between fixed ticks. A
//! take that empties the canister despawns it in the same fixed pass that
//! marks it ready, so its line clears with it. A take the hold's room cuts
//! short leaves the rest in the same canister, which keeps its line while it
//! is in reach. The take sound, not the sight, confirms the take.
//!
//! Every pose the sight draws or measures is the interpolated
//! `GlobalTransform` of the ship, the intake and the canister, never the raw
//! fixed-tick pose: the sight is drawn over the rendered models, so the face
//! comes from [`cargo_intake_face`] on the intake's rendered pose.
//!
//! # Which intake a line runs to
//!
//! A canister in the reach of two of the player's intakes draws one line, to
//! the nearer rendered face, then the lower intake entity: the pull's own
//! choice. A plate marks each intake with at least one line.

use bevy::{light::NotShadowCaster, prelude::*};
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use super::holo_instruments::segment_transform;

/// `PickupSightPlugin` and the component its parts carry.
pub mod prelude {
    pub use super::{PickupSightPart, PickupSightPlugin};
}

/// Arm span of the intake face plate, world units. The canister's own
/// footprint sets the scale: [`CargoPickupReadiness`] does not publish the
/// aperture, so the plate is sized to the thing being aligned, not the slot
/// it goes through.
const PLATE_SPAN: f32 = CARGO_CANISTER_SIZE.x * 1.5;

/// How far off the intake face a plate floats, world units - clear of the
/// hull plating it is drawn on, the docking sight's own plate lift.
const PLATE_LIFT: f32 = 0.05;

/// Line and plate tube radius, world units.
const LINE_RADIUS: f32 = 0.03;

/// Opacity of every part of the sight.
const SIGHT_ALPHA: f32 = 0.85;

/// One drawn part of the sight, and its IDENTITY for the reconcile pass: a
/// part is spawned when it starts being drawn, despawned when it stops, and
/// only re-posed in between.
#[derive(Component, Clone, Copy, Debug, PartialEq, Eq, Reflect)]
#[reflect(Component)]
pub enum PickupSightPart {
    /// One arm of the cross drawn across an intake's face.
    Plate {
        /// The intake whose face it marks.
        intake: Entity,
        /// Which arm of the cross.
        arm: u8,
    },
    /// The line from an intake face to one canister in its reach.
    Line {
        /// The canister it reaches.
        canister: Entity,
    },
}

/// Shared mesh and material, built on the first frame a sight is drawn. A
/// `Resource` rather than a `Local`, so an app that never draws a sight
/// never allocates them.
#[derive(Resource, Default)]
struct PickupSightAssets {
    line_mesh: Option<Handle<Mesh>>,
    line_material: Option<Handle<StandardMaterial>>,
}

impl PickupSightAssets {
    fn line_mesh(&mut self, meshes: &mut Assets<Mesh>) -> Handle<Mesh> {
        self.line_mesh
            .get_or_insert_with(|| meshes.add(Cylinder::new(LINE_RADIUS, 1.0)))
            .clone()
    }

    /// Nav cyan throughout: the sight never reads a pair's `ready` flag, so
    /// it does not mark the pass that takes from a canister.
    fn line_material(
        &mut self,
        materials: &mut Assets<StandardMaterial>,
    ) -> Handle<StandardMaterial> {
        self.line_material
            .get_or_insert_with(|| {
                materials.add(StandardMaterial {
                    base_color: crate::NAV_CYAN.with_alpha(SIGHT_ALPHA),
                    alpha_mode: AlphaMode::Blend,
                    unlit: true,
                    fog_enabled: false,
                    ..default()
                })
            })
            .clone()
    }
}

/// The two in-plane directions of a plate: `reference` flattened onto the
/// face and the axis crossed with it.
///
/// `None` when the reference lies along the axis and leaves nothing to
/// flatten - the caller tries the other reference rather than drawing a
/// cross with an arbitrary clocking.
fn plate_arms(axis: Vec3, reference: Vec3) -> Option<(Vec3, Vec3)> {
    let flattened = (reference - axis * reference.dot(axis)).try_normalize()?;
    Some((flattened, axis.cross(flattened)))
}

/// One part to draw this frame.
struct Drawn {
    part: PickupSightPart,
    pose: Transform,
}

/// One canister's line this frame, from rendered poses.
struct SightLine {
    intake: Entity,
    canister: Entity,
    face: Vec3,
    normal: Vec3,
    canister_position: Vec3,
}

/// Lay out the whole sight: a plate on each intake with a line, and every
/// line. World up (falling back to world forward) is a plate's reference,
/// not the player hull's own: unlike the docking sight a plate has only one
/// end, so there is no shared clocking for it to agree with.
fn draw_sight(lines: &[SightLine]) -> Vec<Drawn> {
    let mut drawn = Vec::new();
    let mut plated: Vec<Entity> = Vec::new();
    for line in lines {
        drawn.push(Drawn {
            part: PickupSightPart::Line {
                canister: line.canister,
            },
            pose: segment_transform(line.face, line.canister_position),
        });
        if plated.contains(&line.intake) {
            continue;
        }
        plated.push(line.intake);
        let Some((first_arm, second_arm)) =
            plate_arms(line.normal, Vec3::Y).or_else(|| plate_arms(line.normal, Vec3::Z))
        else {
            continue;
        };
        let centre = line.face + line.normal * PLATE_LIFT;
        for (arm, direction) in [(0_u8, first_arm), (1, second_arm)] {
            let reach = direction * PLATE_SPAN * 0.5;
            drawn.push(Drawn {
                part: PickupSightPart::Plate {
                    intake: line.intake,
                    arm,
                },
                pose: segment_transform(centre - reach, centre + reach),
            });
        }
    }
    drawn
}

/// One line for every canister in the reach of an intake on `ship`, from
/// rendered poses: among published pairs in reach whose ends still validate
/// live, each canister's nearest rendered intake face, then the lower intake
/// entity. `pairs` is a snapshot from the last fixed pass and can still name
/// a canister that has died or an intake that has gone inactive, been
/// despawned, or been reparented off `ship`.
fn select_lines(
    pairs: &[CargoPickupPair],
    ship: Entity,
    q_live_canisters: &Query<
        (&Health, &GlobalTransform),
        (With<CargoCanister>, Without<HealthZeroMarker>),
    >,
    q_live_intakes: &Query<
        (&ChildOf, &GlobalTransform, &SectionCollider),
        (
            With<CargoIntakeSectionMarker>,
            Without<SectionInactiveMarker>,
        ),
    >,
) -> Vec<SightLine> {
    let mut lines: Vec<SightLine> = Vec::new();
    for pair in pairs {
        if pair.ship != ship || !pair.in_reach {
            continue;
        }
        let Ok((health, canister_pose)) = q_live_canisters.get(pair.canister) else {
            continue;
        };
        let Ok((&ChildOf(parent), intake_pose, &collider)) = q_live_intakes.get(pair.intake) else {
            continue;
        };
        if health.current <= 0.0 || parent != ship {
            continue;
        }
        let (face, normal) =
            cargo_intake_face(intake_pose.translation(), intake_pose.rotation(), collider);
        let line = SightLine {
            intake: pair.intake,
            canister: pair.canister,
            face,
            normal,
            canister_position: canister_pose.translation(),
        };
        let distance = face.distance_squared(line.canister_position);
        match lines.iter_mut().find(|kept| kept.canister == pair.canister) {
            Some(kept) => {
                let kept_distance = kept.face.distance_squared(kept.canister_position);
                if distance
                    .total_cmp(&kept_distance)
                    .then(pair.intake.cmp(&kept.intake))
                    .is_lt()
                {
                    *kept = line;
                }
            }
            None => lines.push(line),
        }
    }
    lines
}

/// Reconcile live readiness against the player's ship.
fn sync_pickup_sight(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut assets: ResMut<PickupSightAssets>,
    readiness: Res<CargoPickupReadiness>,
    q_player: Query<Entity, (With<SpaceshipRootMarker>, With<PlayerSpaceshipMarker>)>,
    q_live_canisters: Query<
        (&Health, &GlobalTransform),
        (With<CargoCanister>, Without<HealthZeroMarker>),
    >,
    q_live_intakes: Query<
        (&ChildOf, &GlobalTransform, &SectionCollider),
        (
            With<CargoIntakeSectionMarker>,
            Without<SectionInactiveMarker>,
        ),
    >,
    mut q_parts: Query<(Entity, &PickupSightPart, &mut Transform)>,
) {
    let drawn = q_player
        .single()
        .ok()
        .map(|ship| {
            draw_sight(&select_lines(
                &readiness.pairs,
                ship,
                &q_live_canisters,
                &q_live_intakes,
            ))
        })
        .unwrap_or_default();

    for (entity, part, mut transform) in &mut q_parts {
        match drawn.iter().find(|d| d.part == *part) {
            Some(d) => *transform = d.pose,
            None => commands.entity(entity).despawn(),
        }
    }

    for d in &drawn {
        if q_parts.iter().any(|(_, part, ..)| *part == d.part) {
            continue;
        }
        let mesh = assets.line_mesh(&mut meshes);
        let material = assets.line_material(&mut materials);
        commands.spawn((
            Name::new("Pickup Sight"),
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

/// Draws the world-space pickup sight for every canister in the reach of the
/// player's intakes from [`CargoPickupReadiness`]. Inits
/// `PickupSightAssets`, registers [`PickupSightPart`], and runs
/// `sync_pickup_sight` in `Update` within [`super::NovaHudSystems`].
#[derive(Default)]
pub struct PickupSightPlugin;

impl Plugin for PickupSightPlugin {
    fn build(&self, app: &mut App) {
        trace!("PickupSightPlugin: build");

        app.init_resource::<PickupSightAssets>();
        app.register_type::<PickupSightPart>();
        app.add_systems(Update, sync_pickup_sight.in_set(super::NovaHudSystems));
    }
}
