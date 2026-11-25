//! The hulls a station holds: every hull it sells, waiting at a sale spot
//! beside it; every ship the player owns and left there, docked at its
//! ports; and every escort it hires out, coasting beside it.
//!
//! A parked hull is a ship root of its own and inert: nobody drives it, it
//! is Neutral, every capability is off and it is not lootable
//! ([`FrozenShip::parked`]). It is no body of any cell: it freezes into the
//! station's record ([`freeze_parked_hulls`]) and despawns with the station
//! ([`ParkedHulls`]).
//!
//! A station's hulls arrive as [`PendingParkedHulls`]: the offers of a
//! generated station's first spawn, or the records of a thaw.
//! [`park_pending_hulls`] spawns them once the station's sections are live:
//! every new hull for sale at its spot ([`sale_spots`]), off every port's
//! DOCK corridor for the largest hull that visits ([`StationVisitorHull`])
//! and clear of the station; a thawed hull for sale at the spot it froze
//! with; a thawed owned hull where it froze relative to the station, moving
//! as the station moves; every new escort for hire on a line through the
//! station past the sale spots ([`hire_offer_offsets`]) and every thawed one
//! where it froze, moving as it froze relative to the station.
//! [`hold_sale_spots`] keeps each hull for sale at its [`SaleSpot`] in the
//! station root's frame every fixed tick, so it follows an orbiting station,
//! and [`dock_parked_hulls`] docks each owned hull with the port it lies on.
//!
//! An escort for hire coasts: in a gravity well the line is the station's
//! orbit, each escort on it ahead or behind with the station's speed, so it
//! keeps its distance; in flat space the line is the station's +Y, which no
//! generated station port faces (`generate_station` opens ports level). A
//! thawed escort, in flat space or in a well, takes the pose and motion it
//! froze with relative to the station, so a hire never moves the escorts it
//! leaves.
//!
//! A hull for sale whose spot the check refuses ([`SaleSpotFailure`]), with
//! no docking port, or whose design does not resolve, is a generator bug
//! and panics: a station sells every hull its catalogue lists.

use avian3d::prelude::*;
use bevy::prelude::*;
use nova_events::prelude::MetersPerSecond3;
use nova_gameplay::prelude::*;
use nova_ship::prelude::*;

use crate::objects::{
    ship_design::prelude::{resolve_ship_design, GameShipDesigns, ShipDesignSource},
    spaceship::{
        freeze_ship, parked_capabilities,
        prelude::{FrozenShip, SpaceshipConfig, SpaceshipController},
        spaceship_scenario_object, thaw_ship,
    },
    station::station_well,
    station_hulls::prelude::StationHullOffer,
};

/// The parked hull records, the pending list and the plugin.
pub mod prelude {
    pub use super::{
        freeze_parked_hulls, parked_envelopes, FrozenParkedHull, ParkedHullsPlugin,
        PendingParkedHull, PendingParkedHulls,
    };
}

/// How many frames a parked hull asks to dock before it gives up and drifts
/// inert, with a warning: a pair the capture gates refuse that long will not
/// pass them by waiting.
const BERTH_FRAMES: u32 = 30;

/// A parked hull frozen with its station: its name, where it lay and how it
/// moved in the station root's frame (a hull for sale: its [`SaleSpot`], at
/// rest in that frame), how it is listed and its ship record, already
/// parked ([`FrozenShip::parked`]).
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenParkedHull {
    name: String,
    pose: Transform,
    /// Linear velocity net of the station's velocity and of its spin
    /// carrying the hull about it, and angular velocity net of the station's
    /// spin, both in the station root's frame, engine units. A thawed escort
    /// for hire takes it back; a docked hull moves with the station.
    motion: (Vec3, Vec3),
    terms: ParkedHullType,
    ship: FrozenShip,
}

impl FrozenParkedHull {
    /// The name the list shows.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Where the hull lay in the station root's frame, engine units: a hull
    /// for sale's [`SaleSpot`].
    pub fn pose(&self) -> Transform {
        self.pose
    }

    /// How the hull moved in the station root's frame: linear and angular
    /// velocity net of the station's motion, engine units.
    pub fn motion(&self) -> (Vec3, Vec3) {
        self.motion
    }

    /// How the hull is listed.
    pub fn terms(&self) -> ParkedHullType {
        self.terms
    }

    /// The hull's ship record.
    pub fn ship(&self) -> &FrozenShip {
        &self.ship
    }
}

/// One hull a station has yet to park.
#[derive(Clone, Debug)]
pub enum PendingParkedHull {
    /// A new offer: a hull for sale, at its sale spot ([`sale_spots`]), or
    /// an escort for hire, coasting beside the station.
    Offer(Box<StationHullOffer>),
    /// A hull thawed with its station, where it froze relative to the
    /// station: a hull for sale held at that spot and an owned one docked,
    /// each moving with the station, an escort for hire moving as it froze
    /// relative to it.
    Frozen(Box<FrozenParkedHull>),
}

/// The hulls a station root has yet to park, inserted by the world's spawn
/// and by a thaw. [`park_pending_hulls`] takes it once the station's ports
/// are live.
#[derive(Component, Clone, Debug)]
pub struct PendingParkedHulls(pub Vec<PendingParkedHull>);

/// An owned parked hull that has yet to dock, and how many frames it has
/// asked.
#[derive(Component, Clone, Copy, Debug, Default)]
pub(crate) struct ParkedHullBerth {
    frames: u32,
}

/// Parks, holds and docks the hulls a station holds.
pub struct ParkedHullsPlugin;

impl Plugin for ParkedHullsPlugin {
    fn build(&self, app: &mut App) {
        // The well match reads the gravity tunables; the gravity plugin owns
        // the same resource and init_resource is idempotent.
        app.init_resource::<GravitySettings>();
        app.add_systems(Update, (park_pending_hulls, dock_parked_hulls).chain());
        // In FixedUpdate, so avian's step in FixedPostUpdate carries each
        // hull for sale from its spot with its station.
        app.add_systems(FixedUpdate, hold_sale_spots);
    }
}

/// A body's pose as avian holds it, or its `Transform` before avian has
/// seen it.
fn body_pose(world: &World, entity: Entity) -> (Vec3, Quat) {
    let body = world.entity(entity);
    match (body.get::<Position>(), body.get::<Rotation>()) {
        (Some(position), Some(rotation)) => (position.0, rotation.0),
        _ => {
            let transform = body
                .get::<Transform>()
                .unwrap_or_else(|| panic!("parked hulls: {entity} has no pose"));
            (transform.translation, transform.rotation)
        }
    }
}

/// A body's linear and angular velocity, zero before avian has seen it.
fn body_motion(world: &World, entity: Entity) -> (Vec3, Vec3) {
    let body = world.entity(entity);
    (
        body.get::<LinearVelocity>().copied().unwrap_or_default().0,
        body.get::<AngularVelocity>().copied().unwrap_or_default().0,
    )
}

/// Freeze every hull parked at `station`, each where it lies and how it
/// moves in the station root's frame; a hull for sale at its [`SaleSpot`],
/// at rest in that frame.
///
/// # Errors
///
/// [`UnsettledBody`] while the station still has hulls to park, or while a
/// parked hull is mid-process ([`freeze_ship`]).
///
/// # Panics
///
/// On a parked hull with no name or no [`ParkedHullType`], or a hull for
/// sale with no [`SaleSpot`]: the park spawns all three.
pub fn freeze_parked_hulls(
    world: &World,
    station: Entity,
) -> Result<Vec<FrozenParkedHull>, UnsettledBody> {
    let root = world.entity(station);
    if root.contains::<PendingParkedHulls>() {
        return Err(UnsettledBody {
            reason: "the station has hulls still to park",
        });
    }
    let Some(hulls) = root.get::<ParkedHulls>() else {
        return Ok(Vec::new());
    };
    let (at, turn) = body_pose(world, station);
    let inverse = turn.inverse();
    let (velocity, spin) = body_motion(world, station);
    hulls
        .iter()
        .map(|hull| {
            let body = world.entity(hull);
            let terms = *body.get::<ParkedHullType>().unwrap_or_else(|| {
                panic!("freeze_parked_hulls: hull {hull} has no ParkedHullType")
            });
            let (pose, motion) = if terms == ParkedHullType::Sale {
                let SaleSpot(spot) = *body.get::<SaleSpot>().unwrap_or_else(|| {
                    panic!("freeze_parked_hulls: hull for sale {hull} has no SaleSpot")
                });
                (spot, (Vec3::ZERO, Vec3::ZERO))
            } else {
                let (position, rotation) = body_pose(world, hull);
                let (hull_velocity, hull_spin) = body_motion(world, hull);
                let arm = position - at;
                (
                    Transform::from_translation(inverse * arm)
                        .with_rotation((inverse * rotation).normalize()),
                    (
                        inverse * (hull_velocity - (velocity + spin.cross(arm))),
                        inverse * (hull_spin - spin),
                    ),
                )
            };
            Ok(FrozenParkedHull {
                name: body
                    .get::<Name>()
                    .unwrap_or_else(|| panic!("freeze_parked_hulls: hull {hull} has no name"))
                    .to_string(),
                pose,
                motion,
                terms,
                ship: freeze_ship(world, hull)?.parked(),
            })
        })
        .collect()
}

/// Spawn one parked hull of `station` at `pose`, with the berth that docks
/// it when it is owned. The caller builds the ship and sets its motion on
/// the returned commands; a hull for sale takes its spot from
/// [`spawn_sale_hull`].
pub(crate) fn spawn_parked_hull<'a>(
    commands: &'a mut Commands,
    station: Entity,
    name: &str,
    terms: ParkedHullType,
    pose: Transform,
) -> EntityCommands<'a> {
    let mut hull = commands.spawn((
        Name::new(name.to_string()),
        pose,
        GlobalTransform::from(pose),
        Visibility::Visible,
        ParkedHull(station),
        terms,
    ));
    if terms == ParkedHullType::Owned {
        hull.insert((ParkedHullBerth::default(), OwnedShipMarker));
    }
    hull
}

/// Spawn the hull for sale `name` of `station`, standing at `station_pose`
/// and moving at `velocity` and `spin`, at its spot `spot` in the station
/// root's frame, moving with the station there. `ship` builds the ship on
/// the hull before the motion lands: a ship bundle holds a zero velocity.
fn spawn_sale_hull(
    commands: &mut Commands,
    station: Entity,
    (station_pose, velocity, spin): (&Transform, Vec3, Vec3),
    name: &str,
    spot: Transform,
    ship: impl FnOnce(&mut EntityCommands),
) {
    let pose = *station_pose * spot;
    let arm = pose.translation - station_pose.translation;
    let mut hull = spawn_parked_hull(commands, station, name, ParkedHullType::Sale, pose);
    hull.insert(SaleSpot(spot));
    ship(&mut hull);
    hull.insert((
        LinearVelocity(velocity + spin.cross(arm)),
        AngularVelocity(spin),
    ));
}

/// The ship a new offer spawns as: its design, inline, with no driver,
/// Neutral, every capability off, an empty hold and no credits.
fn offer_hull(offer: &StationHullOffer) -> impl Bundle {
    spaceship_scenario_object(SpaceshipConfig {
        design: ShipDesignSource::Inline(offer.design.clone()),
        controller: SpaceshipController::None,
        initial_velocity: MetersPerSecond3::ZERO,
        allegiance: Some(Allegiance::Neutral),
        capabilities: parked_capabilities(),
        inventory: ShipInventoryStock::default(),
        lootable: false,
        credits: 0,
    })
}

/// The resolved sections of the design `source`, for the hull `name`.
///
/// # Panics
///
/// On a design that does not resolve: the manifest check and the catalog
/// digest refuse one before a station carries it.
/// The sections of hull `name`'s design `source`, and whether the design
/// wears the derived skin (its `presentation.skin`, the root's [`ShipSkin`]).
///
/// # Panics
///
/// When the design does not resolve.
fn resolve_hull(
    source: &ShipDesignSource,
    name: &str,
    game_designs: &GameShipDesigns,
    game_sections: &GameSections,
) -> (Vec<DesignSection>, bool) {
    let (resolved, errors) = resolve_ship_design(source, game_designs, game_sections);
    assert!(
        errors.is_empty(),
        "park_pending_hulls: hull '{name}' does not resolve: {errors:?}"
    );
    let sections = resolved
        .sections
        .into_iter()
        .map(|section| DesignSection {
            id: section.id,
            position: section.position,
            rotation: section.rotation,
            config: section.config,
        })
        .collect();
    (sections, resolved.presentation.skin)
}

/// Park every station's pending hulls once its sections are live: every new
/// hull for sale at its spot ([`sale_spots`], in catalogue order) and every
/// thawed one at the spot it froze with, each held there by
/// [`hold_sale_spots`]; a thawed owned hull where it froze relative to the
/// station, moving as the station moves, to dock there. A thawed escort for
/// hire coasts where it froze relative to the station, moving as it froze
/// relative to it; a new escort for hire coasts where [`hire_offer_place`]
/// puts it, past the station and its sale spots.
///
/// The station's pose is its `Transform`: a station spawned this frame has
/// no avian pose yet, and the spawn and the thaw both set the `Transform`.
///
/// # Panics
///
/// On new offers beside thawed hulls (a thawed station carries no new
/// offers), on an offer whose design does not resolve, on new hulls for sale
/// at a station with no [`StationVisitorHull`], and on new hulls for sale
/// whose spots the check refuses ([`SaleSpotFailure`]).
#[expect(
    clippy::type_complexity,
    reason = "the station's pending list, pose, motion, design, skin and visitor"
)]
fn park_pending_hulls(
    mut commands: Commands,
    game_designs: Res<GameShipDesigns>,
    game_sections: Res<GameSections>,
    q_stations: Query<(
        Entity,
        &PendingParkedHulls,
        &Transform,
        Option<&LinearVelocity>,
        Option<&AngularVelocity>,
        Option<&ShipDesignSections>,
        Option<&ShipSkin>,
        Option<&StationVisitorHull>,
    )>,
    q_wells: Query<(&Transform, &GravityWell)>,
    gravity: Res<GravitySettings>,
) {
    // The well a station is held by, by the rule its post uses, so a hull
    // parked beside it rides the same orbit.
    let wells: Vec<(Vec3, GravityWell)> = q_wells
        .iter()
        .map(|(transform, well)| (transform.translation, well.clone()))
        .collect();
    for (station, pending, transform, velocity, spin, design, skin, visitor) in &q_stations {
        // The section spawn has yet to run.
        let Some(design) = design else {
            continue;
        };
        let ShipSkin(station_skin) = *skin.unwrap_or_else(|| {
            panic!(
                "park_pending_hulls: station {station:?} has its sections but no ShipSkin; the \
                 section spawn inserts both"
            )
        });
        let velocity = velocity.copied().unwrap_or_default();
        let spin = spin.copied().unwrap_or_default();
        let offers = pending
            .0
            .iter()
            .filter(|hull| matches!(hull, PendingParkedHull::Offer(_)))
            .count();
        assert!(
            offers == 0 || offers == pending.0.len(),
            "park_pending_hulls: station {station:?} parks new offers beside thawed hulls"
        );
        let sales: Vec<&StationHullOffer> = pending
            .0
            .iter()
            .filter_map(|hull| match hull {
                PendingParkedHull::Offer(offer) if offer.terms == HullOfferType::Sale => {
                    Some(offer.as_ref())
                }
                _ => None,
            })
            .collect();
        let spots: Vec<(Vec3, f32)> = if sales.is_empty() {
            Vec::new()
        } else {
            let visitor = visitor.unwrap_or_else(|| {
                panic!(
                    "park_pending_hulls: station {station:?} sells hulls but names no visiting \
                     hull; the world's spawn inserts StationVisitorHull"
                )
            });
            let envelopes: Vec<Vec<PlacedSectionCollider>> = sales
                .iter()
                .map(|offer| {
                    let (sections, hull_skin) = resolve_hull(
                        &ShipDesignSource::Inline(offer.design.clone()),
                        &offer.name,
                        &game_designs,
                        &game_sections,
                    );
                    design_envelope(&sections, hull_skin, (Vec3::ZERO, Quat::IDENTITY))
                })
                .collect();
            let spots = sale_spots(&design.0, station_skin, &visitor.0, &envelopes).unwrap_or_else(
                |failure| {
                    panic!("park_pending_hulls: station {station:?} has no sale spots: {failure}")
                },
            );
            spots
                .into_iter()
                .zip(&envelopes)
                .map(|(spot, envelope)| {
                    let reach = envelope
                        .iter()
                        .flat_map(|boxed| box_corners(*boxed))
                        .map(|corner| (spot + corner).length())
                        .fold(0.0, f32::max);
                    (spot, reach)
                })
                .collect()
        };
        // New escorts coast past the station and every sale spot.
        let past = spots
            .iter()
            .map(|&(_, reach)| reach)
            .fold(design_reach(&design.0), f32::max);
        let mut places = hire_places(
            pending,
            transform,
            velocity.0,
            spin.0,
            station_well(transform.translation, &wells, &gravity).map(|(centre, _)| centre),
            past,
            (&game_designs, &game_sections),
        )
        .into_iter();
        let mut spots = spots.into_iter();
        for hull in &pending.0 {
            match hull {
                PendingParkedHull::Offer(offer) => match offer.terms {
                    HullOfferType::Sale => {
                        let (spot, _) = spots.next().expect("one spot per hull for sale");
                        debug!(
                            "park_pending_hulls: station {station:?} holds '{}' for sale at \
                             {spot}",
                            offer.name
                        );
                        spawn_sale_hull(
                            &mut commands,
                            station,
                            (transform, velocity.0, spin.0),
                            &offer.name,
                            Transform::from_translation(spot),
                            |hull| {
                                hull.insert(offer_hull(offer));
                            },
                        );
                    }
                    HullOfferType::Hire { slot } => {
                        let (pose, motion) = places.next().expect("one place per escort for hire");
                        spawn_parked_hull(
                            &mut commands,
                            station,
                            &offer.name,
                            ParkedHullType::Hire { slot },
                            pose,
                        )
                        .insert(offer_hull(offer))
                        .insert((LinearVelocity(motion), AngularVelocity::ZERO));
                    }
                },
                PendingParkedHull::Frozen(frozen) => match frozen.terms {
                    ParkedHullType::Sale => spawn_sale_hull(
                        &mut commands,
                        station,
                        (transform, velocity.0, spin.0),
                        &frozen.name,
                        frozen.pose,
                        |hull| thaw_ship(hull, frozen.ship.clone()),
                    ),
                    ParkedHullType::Hire { .. } => {
                        let pose = *transform * frozen.pose;
                        let arm = pose.translation - transform.translation;
                        let (linear, angular) = frozen.motion;
                        let mut hull = spawn_parked_hull(
                            &mut commands,
                            station,
                            &frozen.name,
                            frozen.terms,
                            pose,
                        );
                        thaw_ship(&mut hull, frozen.ship.clone());
                        hull.insert((
                            LinearVelocity(
                                velocity.0 + spin.0.cross(arm) + transform.rotation * linear,
                            ),
                            AngularVelocity(spin.0 + transform.rotation * angular),
                        ));
                    }
                    ParkedHullType::Owned => {
                        let pose = *transform * frozen.pose;
                        let mut hull = spawn_parked_hull(
                            &mut commands,
                            station,
                            &frozen.name,
                            frozen.terms,
                            pose,
                        );
                        thaw_ship(&mut hull, frozen.ship.clone());
                        hull.insert((velocity, spin));
                    }
                },
            }
        }
        commands.entity(station).remove::<PendingParkedHulls>();
    }
}

/// Hold every hull for sale at its [`SaleSpot`] in its station root's
/// frame: the station's pose carries the spot, and the hull takes the
/// station's velocity, its spin carrying the hull about it, and its spin.
/// Runs each fixed tick before avian's step, so the step moves hull and
/// station alike, and what gravity or a contact moved the hull off its spot
/// in that step is taken up the next tick. A hull whose station has no body
/// yet waits.
#[expect(
    clippy::type_complexity,
    reason = "the hull's station, spot, pose and motion"
)]
fn hold_sale_spots(
    q_stations: Query<(&Position, &Rotation, &LinearVelocity, &AngularVelocity), Without<SaleSpot>>,
    mut q_hulls: Query<(
        &ParkedHull,
        &SaleSpot,
        &mut Position,
        &mut Rotation,
        &mut LinearVelocity,
        &mut AngularVelocity,
    )>,
) {
    for (parked, SaleSpot(spot), mut position, mut rotation, mut velocity, mut spin) in &mut q_hulls
    {
        let Ok((at, turn, station_velocity, station_spin)) = q_stations.get(parked.0) else {
            continue;
        };
        let arm = turn.0 * spot.translation;
        position.0 = at.0 + arm;
        rotation.0 = (turn.0 * spot.rotation).normalize();
        velocity.0 = station_velocity.0 + station_spin.0.cross(arm);
        spin.0 = station_spin.0;
    }
}

/// The envelope ([`design_envelope`]) of every hull docked at a port of
/// `station`, the player's owned hulls, in the station root's frame: what a
/// ship berthed at a free port must stand clear of. A hull for sale waits
/// at its spot off every port's DOCK corridor and an escort for hire coasts
/// away from the ports; both are left out.
///
/// # Panics
///
/// On a station or a parked hull at a port with no pose, no design sections
/// or no [`ShipSkin`]: a parked hull's spawn and its section spawn give it
/// all three.
pub fn parked_envelopes(world: &World, station: Entity) -> Vec<PlacedSectionCollider> {
    let pose = |entity: Entity| -> (Vec3, Quat) {
        match (world.get::<Position>(entity), world.get::<Rotation>(entity)) {
            (Some(position), Some(rotation)) => (position.0, rotation.0),
            _ => panic!("parked_envelopes: {entity:?} has no pose"),
        }
    };
    let (station_at, station_turn) = pose(station);
    let into_station = station_turn.inverse();
    world
        .get::<ParkedHulls>(station)
        .into_iter()
        .flat_map(|parked| parked.iter())
        .filter(|&hull| world.get::<ParkedHullType>(hull) == Some(&ParkedHullType::Owned))
        .flat_map(|hull| {
            let (Some(design), Some(&ShipSkin(skin))) = (
                world.get::<ShipDesignSections>(hull),
                world.get::<ShipSkin>(hull),
            ) else {
                panic!("parked_envelopes: parked hull {hull:?} has no design sections or skin");
            };
            let (at, turn) = pose(hull);
            design_envelope(
                &design.0,
                skin,
                (into_station * (at - station_at), into_station * turn),
            )
        })
        .collect()
}

/// Where each new escort for hire of `pending` coasts, in list order, and
/// its velocity: the station at `station` moving at `velocity` and `spin`,
/// in the well centred on `well` if any, the escorts starting `past` out
/// from it. Each stands at its [`hire_offer_offsets`] place on the line
/// ([`hire_offer_place`]).
fn hire_places(
    pending: &PendingParkedHulls,
    station: &Transform,
    velocity: Vec3,
    spin: Vec3,
    well: Option<Vec3>,
    past: f32,
    (game_designs, game_sections): (&GameShipDesigns, &GameSections),
) -> Vec<(Transform, Vec3)> {
    let reaches: Vec<f32> = pending
        .0
        .iter()
        .filter_map(|hull| match hull {
            PendingParkedHull::Offer(offer) if offer.terms != HullOfferType::Sale => {
                Some((ShipDesignSource::Inline(offer.design.clone()), &offer.name))
            }
            _ => None,
        })
        .map(|(source, name)| {
            design_reach(&resolve_hull(&source, name, game_designs, game_sections).0)
        })
        .collect();
    hire_offer_offsets(past, &reaches)
        .into_iter()
        .map(|offset| hire_offer_place(station, velocity, spin, well, offset))
        .collect()
}

/// Where an escort for hire `offset` world units along its station's line
/// coasts, and its velocity.
///
/// In the well centred on `well`, the station's orbit turned about its pole
/// by the angle `offset` spans on it carries the station's pose and
/// velocity to the escort's: the escort flies the station's orbit, shifted
/// along it, and keeps its distance. In flat space, or for a station at rest
/// in the well, the escort stands `offset` along the station's +Y, at the
/// station's velocity plus its spin about the station.
fn hire_offer_place(
    station: &Transform,
    velocity: Vec3,
    spin: Vec3,
    well: Option<Vec3>,
    offset: f32,
) -> (Transform, Vec3) {
    let orbit = well.and_then(|centre| {
        let radius = station.translation - centre;
        let pole = radius.cross(velocity).try_normalize()?;
        Some((centre, radius, pole))
    });
    match orbit {
        Some((centre, radius, pole)) => {
            let turn = Quat::from_axis_angle(pole, offset / radius.length());
            (
                Transform::from_translation(centre + turn * radius)
                    .with_rotation((turn * station.rotation).normalize()),
                turn * velocity,
            )
        }
        None => {
            let arm = station.rotation * Vec3::Y * offset;
            (
                Transform::from_translation(station.translation + arm)
                    .with_rotation(station.rotation),
                velocity + spin.cross(arm),
            )
        }
    }
}

/// Dock every owned parked hull that has yet to with its station, once its
/// port is live, for at most [`BERTH_FRAMES`] frames.
fn dock_parked_hulls(
    mut commands: Commands,
    mut q_hulls: Query<(
        Entity,
        &ParkedHull,
        &mut ParkedHullBerth,
        Has<DockedShip>,
        Option<&Children>,
    )>,
    q_ports: Query<
        (),
        (
            With<DockingSectionMarker>,
            Without<DockedPort>,
            Without<SectionInactiveMarker>,
        ),
    >,
) {
    for (hull, parked, mut berth, docked, children) in &mut q_hulls {
        if docked {
            commands.entity(hull).remove::<ParkedHullBerth>();
            continue;
        }
        if !children
            .into_iter()
            .flatten()
            .any(|child| q_ports.contains(*child))
        {
            continue;
        }
        if berth.frames >= BERTH_FRAMES {
            warn!(
                "dock_parked_hulls: hull {hull:?} could not dock with station {:?}; it drifts \
                 inert",
                parked.0
            );
            commands.entity(hull).remove::<ParkedHullBerth>();
            continue;
        }
        berth.frames += 1;
        commands.trigger(DockingConnectionRequest {
            entity: hull,
            target: parked.0,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_escort_for_hire_shares_the_station_orbit_a_phase_ahead() {
        let centre = Vec3::new(5.0, -3.0, 2.0);
        let station = Transform::from_translation(centre + Vec3::new(400.0, 0.0, 0.0))
            .with_rotation(Quat::from_rotation_y(0.3));
        let velocity = Vec3::new(0.0, 0.0, -2.0);
        let (pose, motion) = hire_offer_place(&station, velocity, Vec3::ZERO, Some(centre), 40.0);
        let radius = pose.translation - centre;
        assert!((radius.length() - 400.0).abs() < 1e-3, "same orbit radius");
        assert!((motion.length() - 2.0).abs() < 1e-5, "same orbit speed");
        assert!(radius.dot(motion).abs() < 1e-3, "still a circular orbit");
        let arc = (station.translation - centre).angle_between(radius) * 400.0;
        assert!(
            (arc - 40.0).abs() < 1e-2,
            "40 units along the orbit, got {arc}"
        );
        assert!(
            (pose.translation - station.translation).dot(velocity) > 0.0,
            "a positive offset stands ahead of the station"
        );
    }

    #[test]
    fn an_escort_for_hire_in_flat_space_stands_on_the_station_y_axis_and_turns_with_it() {
        let station = Transform::from_translation(Vec3::new(1.0, 2.0, 3.0))
            .with_rotation(Quat::from_rotation_z(std::f32::consts::FRAC_PI_2));
        let velocity = Vec3::new(1.0, 0.0, 0.0);
        let spin = Vec3::new(0.0, 0.0, 0.1);
        let (pose, motion) = hire_offer_place(&station, velocity, spin, None, -20.0);
        assert!(pose
            .translation
            .abs_diff_eq(Vec3::new(21.0, 2.0, 3.0), 1e-4));
        assert_eq!(pose.rotation, station.rotation);
        assert!(motion.abs_diff_eq(Vec3::new(1.0, 2.0, 0.0), 1e-4));
    }
}
