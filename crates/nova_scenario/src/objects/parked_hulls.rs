//! The hulls a station holds: every hull it sells, waiting at a sale spot
//! beside it, and every ship the player owns and left there, docked at its
//! ports.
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
//! as the station moves.
//! [`hold_sale_spots`] steers each hull for sale to its [`SaleSpot`] in the
//! station root's frame every fixed tick, so it follows an orbiting station,
//! and [`dock_parked_hulls`] docks each owned hull with the port it lies on.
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

/// A parked hull frozen with its station: its name, where it lay in the
/// station root's frame (a hull for sale: its [`SaleSpot`]), how it is
/// listed and its ship record, already parked ([`FrozenShip::parked`]). It
/// moves with the station, so it keeps no motion of its own.
#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
#[cfg_attr(feature = "serde", serde(deny_unknown_fields))]
pub struct FrozenParkedHull {
    name: String,
    pose: Transform,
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
    /// A new hull for sale, at its sale spot ([`sale_spots`]).
    Offer(Box<StationHullOffer>),
    /// A hull thawed with its station, where it froze relative to the
    /// station: a hull for sale held at that spot and an owned one docked,
    /// each moving with the station.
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

/// Freeze every hull parked at `station`, each where it lies in the station
/// root's frame; a hull for sale at its [`SaleSpot`].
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
    hulls
        .iter()
        .map(|hull| {
            let body = world.entity(hull);
            let terms = *body.get::<ParkedHullType>().unwrap_or_else(|| {
                panic!("freeze_parked_hulls: hull {hull} has no ParkedHullType")
            });
            let pose = if terms == ParkedHullType::Sale {
                let SaleSpot(spot) = *body.get::<SaleSpot>().unwrap_or_else(|| {
                    panic!("freeze_parked_hulls: hull for sale {hull} has no SaleSpot")
                });
                spot
            } else {
                let (position, rotation) = body_pose(world, hull);
                Transform::from_translation(inverse * (position - at))
                    .with_rotation((inverse * rotation).normalize())
            };
            Ok(FrozenParkedHull {
                name: body
                    .get::<Name>()
                    .unwrap_or_else(|| panic!("freeze_parked_hulls: hull {hull} has no name"))
                    .to_string(),
                pose,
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
/// station, moving as the station moves, to dock there.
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
) {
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
                PendingParkedHull::Offer(offer) => Some(offer.as_ref()),
                PendingParkedHull::Frozen(_) => None,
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
        let mut spots = spots.into_iter();
        for hull in &pending.0 {
            match hull {
                PendingParkedHull::Offer(offer) => {
                    let (spot, _) = spots.next().expect("one spot per hull for sale");
                    debug!(
                        "park_pending_hulls: station {station:?} holds '{}' for sale at {spot}",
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
                PendingParkedHull::Frozen(frozen) => match frozen.terms {
                    ParkedHullType::Sale => spawn_sale_hull(
                        &mut commands,
                        station,
                        (transform, velocity.0, spin.0),
                        &frozen.name,
                        frozen.pose,
                        |hull| thaw_ship(hull, frozen.ship.clone()),
                    ),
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
                        // The hull rides the station's spin about its root,
                        // as a hull for sale does: a port at an arm's tip
                        // moves at `spin x arm` on top of the station's
                        // velocity, and the dock's motion gate measures it.
                        let arm = pose.translation - transform.translation;
                        hull.insert((LinearVelocity(velocity.0 + spin.0.cross(arm)), spin));
                    }
                },
            }
        }
        commands.entity(station).remove::<PendingParkedHulls>();
    }
}

/// How fast the hold closes a hull for sale's offset from its spot, per
/// second: a 0.5 u offset closes at 1 u/s, a 0.05 rad one at 0.1 rad/s.
const SALE_HOLD_GAIN: f32 = 2.0;

/// The fastest the hold moves a hull for sale back to its spot relative to
/// the spot, engine units per second: the 10 m/s safe contact speed, so a
/// hull pushed off its spot never comes back hard enough to damage what it
/// meets.
const SALE_HOLD_RETURN_SPEED: f32 = 1.0;

/// The fastest the hold turns a hull for sale back to its spot's facing
/// relative to the spot, radians per second.
const SALE_HOLD_RETURN_TURN: f32 = 0.1;

/// The most the hold changes a hull for sale's velocity in one second,
/// engine units per second squared (10 g). A station that a hit throws to
/// 10 u/s takes its hulls along in a second, and a body in the way of a
/// hull meets this force, not a pose written through it.
const SALE_HOLD_ACCEL: f32 = 10.0;

/// The most the hold changes a hull for sale's spin in one second, radians
/// per second squared.
const SALE_HOLD_TURN_ACCEL: f32 = 1.0;

/// Hold every hull for sale at its [`SaleSpot`] in its station root's
/// frame. The hold steers the hull's motion, never its pose: it wants the
/// spot's velocity (the station's, and its spin carrying the hull about it)
/// and spin, plus a return to the spot at up to [`SALE_HOLD_RETURN_SPEED`],
/// and changes the hull's motion by at most [`SALE_HOLD_ACCEL`] a second.
/// A contact moves a hull off its spot as it moves any body. A pose written
/// each tick moved the hull through a body in its way by the station's whole
/// motion; the solver then pushed it out with an impulse no hull survives
/// (8,483 damage in one tick on a hull swung into a rock, live). Runs each
/// fixed tick before avian's step. A hull whose station has no body yet
/// waits.
#[expect(
    clippy::type_complexity,
    reason = "the hull's station, spot, pose and motion"
)]
fn hold_sale_spots(
    time: Res<Time>,
    q_stations: Query<(&Position, &Rotation, &LinearVelocity, &AngularVelocity), Without<SaleSpot>>,
    mut q_hulls: Query<(
        &ParkedHull,
        &SaleSpot,
        &Position,
        &Rotation,
        &mut LinearVelocity,
        &mut AngularVelocity,
    )>,
) {
    let dt = time.delta_secs();
    for (parked, SaleSpot(spot), position, rotation, mut velocity, mut spin) in &mut q_hulls {
        let Ok((at, turn, station_velocity, station_spin)) = q_stations.get(parked.0) else {
            continue;
        };
        let arm = turn.0 * spot.translation;
        let off = at.0 + arm - position.0;
        let want = station_velocity.0
            + station_spin.0.cross(position.0 - at.0)
            + (off * SALE_HOLD_GAIN).clamp_length_max(SALE_HOLD_RETURN_SPEED);
        let change = (want - velocity.0).clamp_length_max(SALE_HOLD_ACCEL * dt);
        velocity.0 += change;
        let (axis, angle) = ((turn.0 * spot.rotation) * rotation.0.inverse()).to_axis_angle();
        let angle = if angle > std::f32::consts::PI {
            angle - std::f32::consts::TAU
        } else {
            angle
        };
        let want_spin = station_spin.0
            + (axis * angle * SALE_HOLD_GAIN).clamp_length_max(SALE_HOLD_RETURN_TURN);
        let change = (want_spin - spin.0).clamp_length_max(SALE_HOLD_TURN_ACCEL * dt);
        spin.0 += change;
    }
}

/// The envelope ([`design_envelope`]) of every hull docked at a port of
/// `station`, the player's owned hulls, in the station root's frame: what a
/// ship berthed at a free port must stand clear of. A hull for sale waits
/// at its spot off every port's DOCK corridor and is left out.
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

/// Dock every owned parked hull that has yet to with its station, once its
/// port is live, for at most [`BERTH_FRAMES`] frames. A hull that gives up
/// reports the nearest port pair's measurements, the gates that refused it.
fn dock_parked_hulls(
    mut commands: Commands,
    ports: DockingPorts,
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
            let nearest = ports.nearest_pair(hull, parked.0).map(|pair| {
                (
                    pair.gap,
                    pair.opposition,
                    pair.relative_speed,
                    pair.relative_spin,
                )
            });
            warn!(
                "dock_parked_hulls: hull {hull:?} could not dock with station {:?}; it drifts \
                 inert (nearest pair gap, opposition, relative speed, relative spin: \
                 {nearest:?})",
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
