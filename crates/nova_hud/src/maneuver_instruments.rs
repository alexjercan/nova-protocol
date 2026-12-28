//! The maneuver instruments: the engaged ORBIT made visible in a hybrid
//! language - a projected chip for the number, world-space holo geometry for
//! the spatial facts. A GOTO's range and ETA live on the target inset's lock
//! lines, its flip point on the holo flip gate.
//!
//! - **ORBIT holo ring**: a world-space torus at the engaged orbit plan's
//!   ring (velocity-sphere visual family).
//! - **Radius spoke**: while ORBIT is engaged, a thin holo line from the well
//!   center to the ship with the current radius as a chip at its midpoint -
//!   the in-world home of the old status line's `r` readout.

use avian3d::prelude::*;
use bevy::{light::NotShadowCaster, prelude::*};
use nova_events::units::prelude::*;
use nova_gameplay::{gravity::prelude::*, markers::prelude::*};
use nova_ship::flight::prelude::*;
use nova_ui::{
    hud::{chip_node, chip_paint, ChipText, ChipTone, CHIP_FONT},
    widget::UiText,
};

use super::{
    holo_instruments::{segment_transform, HoloAssets},
    screen_indicator::prelude::*,
};

/// The `maneuver_instruments_hud` spawner, its config, the orbit-ring and radius-spoke markers, and
/// `ManeuverInstrumentsPlugin`.
pub mod prelude {
    pub use super::{
        maneuver_instruments_hud, ManeuverInstrumentsHudConfig, ManeuverInstrumentsHudMarker,
        ManeuverInstrumentsPlugin, OrbitRingMarker, RadiusSpokeMarker,
    };
}

/// The ring holo's tube thickness, world units - thin, an instrument line,
/// not a solid.
const RING_MINOR_RADIUS: f32 = 0.15;

/// Marker for the maneuver-instruments chip layer (the radius-spoke chip);
/// spawned by [`maneuver_instruments_hud`]. The
/// world-space holo ring and spoke are separate entities, not children here.
#[derive(Component, Debug, Clone, Reflect)]
pub struct ManeuverInstrumentsHudMarker;

/// The ship whose maneuver these instruments show.
#[derive(Component, Debug, Clone, Deref, DerefMut, Reflect)]
pub(crate) struct ManeuverInstrumentsShipEntity(Entity);

/// Marker for the radius-spoke chip.
#[derive(Component, Debug, Clone, Reflect)]
struct RadiusSpokeChipUIMarker;

/// The world-space holo spoke from the orbited well's center to the ship.
/// Public so the HUD teardown sweep (and tests) can find it.
#[derive(Component, Debug, Clone, Reflect)]
pub struct RadiusSpokeMarker {
    /// The ship whose orbit radius this spoke renders.
    pub ship: Entity,
}

/// The world-space holo ring of an engaged ORBIT plan. Public so tests and a
/// future holo expansion can find it.
#[derive(Component, Debug, Clone, Reflect)]
pub struct OrbitRingMarker {
    /// The ship whose plan this ring renders.
    pub ship: Entity,
    /// The plan radius the mesh was built at, to detect replans.
    pub radius: f32,
}

/// Spawn-time settings for a [`maneuver_instruments_hud`] layer: the ship
/// whose engaged maneuver the instruments show. Not a component - consumed by
/// [`maneuver_instruments_hud`].
#[derive(Clone, Debug)]
pub struct ManeuverInstrumentsHudConfig {
    /// The ship whose engaged maneuver the instruments show.
    pub ship: Entity,
}

/// UI bundle: one indicator layer with the radius-spoke chip. The holo ring and
/// the radius spoke are not part of this layer - they are world-space
/// entities owned by `sync_orbit_ring` and `sync_radius_spoke`.
pub fn maneuver_instruments_hud(config: ManeuverInstrumentsHudConfig) -> impl Bundle {
    trace!("maneuver_instruments_hud: config {:?}", config);

    (
        Name::new("ManeuverInstrumentsHUD"),
        ManeuverInstrumentsHudMarker,
        ManeuverInstrumentsShipEntity(config.ship),
        screen_indicator_layer(),
        children![(
            Name::new("RadiusSpokeChipUI"),
            RadiusSpokeChipUIMarker,
            ScreenLabelType::Maneuver,
            // Content-sized: a bordered chip must hug its text.
            screen_indicator_node(
                ScreenIndicatorConfig {
                    anchor: None,
                    size: ScreenIndicatorSize::Content,
                    offset: Vec2::ZERO,
                    offscreen: ScreenIndicatorOffscreen::Hide,
                },
                chip_node(),
            ),
            chip_paint(ChipTone::Readout),
            Text::new(""),
            TextFont::from_font_size(CHIP_FONT),
            UiText,
            ChipText::value(ChipTone::Readout),
            TextColor(Color::NONE),
        )],
    )
}

/// Drives the maneuver instruments: the radius chip plus the world-space
/// ORBIT holo ring and radius spoke.
/// Inits `HoloAssets`, registers [`OrbitRingMarker`]/[`RadiusSpokeMarker`],
/// and runs `drive_radius_spoke_chip`, `sync_orbit_ring` and
/// `sync_radius_spoke` in Update within [`super::NovaHudSystems`].
#[derive(Default)]
pub struct ManeuverInstrumentsPlugin;

impl Plugin for ManeuverInstrumentsPlugin {
    fn build(&self, app: &mut App) {
        trace!("ManeuverInstrumentsPlugin: build");

        // Shared with the holo-instruments family (one material per style
        // batches the whole set); idempotent with HoloInstrumentsPlugin's
        // init.
        app.init_resource::<HoloAssets>();

        app.register_type::<OrbitRingMarker>()
            .register_type::<RadiusSpokeMarker>();

        app.add_systems(
            Update,
            (
                // The driver runs in Update; the projection consumes its
                // anchor in PostUpdate by schedule order.
                drive_radius_spoke_chip,
                sync_orbit_ring,
                sync_radius_spoke,
            )
                .in_set(super::NovaHudSystems),
        );
    }
}

/// Own the world-space holo ring: spawn it when the player's ORBIT plan
/// appears, keep it on the well and on the plan (rebuild on replan),
/// despawn it when the maneuver or the well ends. Asset access is plain
/// `Assets<_>` so the lifecycle runs headless in tests.
fn sync_orbit_ring(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut assets: ResMut<HoloAssets>,
    q_ship: Query<(Entity, &Autopilot), With<PlayerSpaceshipMarker>>,
    q_well: Query<&Position, With<GravityWell>>,
    mut q_ring: Query<(Entity, &OrbitRingMarker, &mut Transform)>,
) {
    // The player's engaged plan, if any (one player, at most one ring).
    let engaged = q_ship.iter().find_map(|(ship, autopilot)| {
        let AutopilotAction::Orbit {
            well,
            plan: Some(plan),
        } = autopilot.action
        else {
            return None;
        };
        let well_position = q_well.get(well).ok()?;
        Some((ship, plan, **well_position))
    });

    match engaged {
        Some((ship, plan, well_position)) => {
            let rotation = Quat::from_rotation_arc(Vec3::Y, plan.normal);
            let mut found = false;
            for (entity, marker, mut transform) in &mut q_ring {
                if marker.ship != ship || (marker.radius - plan.radius).abs() > f32::EPSILON {
                    // A stale ring (other ship, or a replanned radius):
                    // rebuild from scratch.
                    commands.entity(entity).despawn();
                    continue;
                }
                found = true;
                // Guard the write: an unconditional Mut deref would dirty
                // change detection and re-propagate the ring every frame.
                if transform.translation != well_position || transform.rotation != rotation {
                    transform.translation = well_position;
                    transform.rotation = rotation;
                }
            }
            if !found {
                commands.spawn((
                    Name::new("OrbitRingHolo"),
                    crate::HudTier::Instrument,
                    OrbitRingMarker {
                        ship,
                        radius: plan.radius,
                    },
                    Mesh3d(meshes.add(Torus::new(
                        plan.radius - RING_MINOR_RADIUS,
                        plan.radius + RING_MINOR_RADIUS,
                    ))),
                    NotShadowCaster,
                    MeshMaterial3d(assets.material(&mut materials)),
                    Transform::from_translation(well_position).with_rotation(rotation),
                    // Inherited, as the HUD's visibility pass writes on a
                    // shown root.
                    Visibility::Inherited,
                ));
            }
        }
        None => {
            for (entity, _, _) in &q_ring {
                commands.entity(entity).despawn();
            }
        }
    }
}

/// `r <radius>` at the spoke's midpoint, while ORBIT is engaged and the
/// well exists. The current radius, unlike the ring chip's planned one -
/// the pair converges as the insertion settles.
fn drive_radius_spoke_chip(
    q_hud: Query<&ManeuverInstrumentsShipEntity, With<ManeuverInstrumentsHudMarker>>,
    mut q_ui: Query<
        (&mut ScreenIndicatorAnchor, &mut Text, &ChildOf),
        With<RadiusSpokeChipUIMarker>,
    >,
    // Ship pose on the RENDER clock (eased root Transform), not raw avian
    // Position: the chip rides the midpoint of a line whose ship end the
    // player SEES, and at speed the raw pose leads the rendered hull by up
    // to a tick. Wells are static, so their raw
    // Position is identical either way.
    q_ship: Query<(&Transform, &Autopilot)>,
    q_well: Query<&Position, With<GravityWell>>,
) {
    for (mut anchor, mut text, &ChildOf(parent)) in &mut q_ui {
        let Ok(ship) = q_hud.get(parent) else {
            continue;
        };

        let spoke = q_ship.get(**ship).ok().and_then(|(transform, autopilot)| {
            let AutopilotAction::Orbit { well, .. } = autopilot.action else {
                return None;
            };
            let well_position = q_well.get(well).ok()?;
            Some((**well_position, transform.translation))
        });

        match spoke {
            Some((well_position, ship_position)) => {
                **anchor = Some(ScreenIndicatorAnchorKind::Point(
                    (well_position + ship_position) * 0.5,
                ));
                **text = format!(
                    "r {}",
                    nova_ui::units::distance(Meters::from_engine(
                        well_position.distance(ship_position),
                    ))
                );
            }
            None => {
                **anchor = None;
                text.clear();
            }
        }
    }
}

/// Own the radius spoke: a thin holo line from the well center to the ship
/// while the player's ORBIT is engaged (with or without a plan - the
/// current radius exists the moment the verb does), stretched every frame
/// (both ends move), despawned when the maneuver or the well ends.
fn sync_radius_spoke(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<StandardMaterial>>,
    mut assets: ResMut<HoloAssets>,
    // The spoke's ship end must meet the RENDERED hull: eased root
    // Transform, not raw Position (see drive_radius_spoke_chip).
    q_ship: Query<
        (Entity, &Transform, &Autopilot),
        (With<PlayerSpaceshipMarker>, Without<RadiusSpokeMarker>),
    >,
    q_well: Query<&Position, With<GravityWell>>,
    mut q_spoke: Query<(Entity, &RadiusSpokeMarker, &mut Transform)>,
) {
    let engaged = q_ship.iter().find_map(|(ship, transform, autopilot)| {
        let AutopilotAction::Orbit { well, .. } = autopilot.action else {
            return None;
        };
        let well_position = q_well.get(well).ok()?;
        Some((ship, **well_position, transform.translation))
    });

    let Some((ship, well_position, ship_position)) = engaged else {
        for (entity, _, _) in &q_spoke {
            commands.entity(entity).despawn();
        }
        return;
    };

    let transform = segment_transform(well_position, ship_position);
    let mut found = false;
    for (entity, spoke, mut spoke_transform) in &mut q_spoke {
        if spoke.ship != ship {
            commands.entity(entity).despawn();
            continue;
        }
        found = true;
        *spoke_transform = transform;
    }
    if !found {
        commands.spawn((
            Name::new("RadiusSpokeHolo"),
            crate::HudTier::Instrument,
            RadiusSpokeMarker { ship },
            Mesh3d(assets.segment_mesh(&mut meshes)),
            NotShadowCaster,
            MeshMaterial3d(assets.material(&mut materials)),
            transform,
            // As the orbit ring.
            Visibility::Inherited,
        ));
    }
}
